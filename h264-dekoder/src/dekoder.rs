//! Vrchná vrstva dekodéra: jednotky NAL → obrazy v poradí zobrazenia. Rozpoznanie prvého rezu obrazu (7.4.1.2.4),
//! správa obrazov z balíka `orchidea-h264` (POC, referencie, výstup C.4.5) a dekódovanie rezov.
//!
//! Dve rozhrania: **prísne** ([`Dekoder::spracuj`], [`Dekoder::dokonci_tok`], [`Dekoder::obraz`]) vracia chyby –
//! pre skúšky bitovej zhody; **prehrávacie** ([`Dekoder::nal`], [`Dekoder::nal_s_id`], [`Dekoder::koniec`],
//! [`Dekoder::reset`], [`Dekoder::preskakuj_nereferencne`]) má rovnaké mená a správanie ako dekodér HEVC
//! (`orchidea_hevc_dekoder::Dekoder`) – chyby sa len počítajú a obrazy sa vydávajú ďalej.
//!
//! **Súbežnosť (krok H5b):** hlavné vlákno číta hlavičky, vedie správu obrazov a zoznamy referencií; každý obraz
//! dekóduje vlastné vlákno ([`Dekoder::s_vlaknami`]), ktoré zverejňuje hotové pásy ([`ZdielanyObraz`]). Obraz, ktorý
//! sa odkazuje na rozpracovaný obraz, čaká len na potrebné pásy. Pri jednom vlákne beží všetko v hlavnom vlákne
//! a chyby rezov sa vracajú priamo (prísne rozhranie).

use crate::makroblok::{DekoderRezu, InfoMb, Referencia, Snimka, StavZverejnenia, Zverejnenie};
use crate::obraz::{Rovina, ZdielanyObraz};
use crate::odblokovanie::{self, ParametreRezu};
use crate::transformacia::Kvantovanie;
use orchidea_h264::nal::typ;
use orchidea_h264::parametre::TypPoc;
use orchidea_h264::rozsah;
use orchidea_h264::{HlavickaNal, HlavickaRezu, Pps, Sady, SpravaObrazov, Sps, TypRezu, Udalost};
use orchidea_hevc::PopisObrazu;
use orchidea_hevc::rbsp;
use orchidea_jadro::{Chyba, Vysledok};
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// Obraz na výstupe (8 bitov, 4:2:0). Rozhranie zhodné s `orchidea_hevc_dekoder::Vystup`; čítanie vzoriek počká,
/// kým sa obraz dodekóduje.
#[derive(Debug, Clone)]
pub struct Obraz {
    pub poc: i32,
    obraz: Arc<ZdielanyObraz>,
    /// orezanie v jednotkách vzoriek jasu: vľavo, vpravo, hore, dole
    pub orezanie: [u32; 4],
    popis: PopisObrazu,
    id_paketu: Option<u64>,
    /// Prekladaný obraz (sekvencia s frame_mbs_only_flag = 0 – obrazy polí, MBAFF): `Some(true)` = horné pole sa
    /// zobrazuje skôr (TopFieldOrderCnt ≤ BottomFieldOrderCnt), `Some(false)` = dolné skôr; `None` = progresívny.
    /// Pre odstránenie prekladania pri zobrazení.
    pub polia: Option<bool>,
}

impl Obraz {
    pub fn poc(&self) -> i32 {
        self.poc
    }

    /// Okno orezania v jase: vľavo, vpravo, hore, dole.
    pub fn okno(&self) -> [usize; 4] {
        self.orezanie.map(|v| v as usize)
    }

    /// Rozmery dekódovaného (neorezaného) obrazu.
    pub fn sirka(&self) -> usize {
        self.obraz.sirka
    }

    pub fn vyska(&self) -> usize {
        self.obraz.vyska
    }

    /// Rozmery orezaného obrazu.
    pub fn sirka_okna(&self) -> usize {
        self.obraz.sirka - (self.orezanie[0] + self.orezanie[1]) as usize
    }

    pub fn vyska_okna(&self) -> usize {
        self.obraz.vyska - (self.orezanie[2] + self.orezanie[3]) as usize
    }

    /// Bitová hĺbka jasu a farby (zatiaľ len 8).
    pub fn bitova_hlbka(&self) -> (u32, u32) {
        (8, 8)
    }

    pub fn bajtov_na_vzorku(&self) -> usize {
        1
    }

    /// Popis obrazu pre zobrazenie z VUI (farby, plný rozsah, pomer strán pixela).
    pub fn popis(&self) -> PopisObrazu {
        self.popis
    }

    /// Značka paketu z [`Dekoder::nal_s_id`] (jednotka NAL s prvým rezom obrazu), inak `None`.
    pub fn id_paketu(&self) -> Option<u64> {
        self.id_paketu
    }

    /// Kópia celého (neorezaného) obrazu.
    pub fn snimka(&self) -> Snimka {
        self.obraz.snimka()
    }

    /// Orezaný obraz ako surové YUV 4:2:0 (Y, potom Cb, Cr).
    pub fn zapis_yuv(&self, ciel: &mut Vec<u8>) {
        self.zapis(ciel, self.okno());
    }

    /// Celý (neorezaný) obraz v tom istom tvare ako [`Obraz::zapis_yuv`].
    pub fn zapis_yuv_cely(&self, ciel: &mut Vec<u8>) {
        self.zapis(ciel, [0; 4]);
    }

    fn zapis(&self, ciel: &mut Vec<u8>, [l, p, h, d]: [usize; 4]) {
        let (w, v) = (self.obraz.sirka - l - p, self.obraz.vyska - h - d);
        let jas = self.obraz.rovina(0);
        for y in 0..v {
            ciel.extend_from_slice(&jas.riadok(h + y)[l..l + w]);
        }
        for k in 1..3 {
            let r = self.obraz.rovina(k);
            for y in 0..v / 2 {
                ciel.extend_from_slice(&r.riadok(h / 2 + y)[l / 2..l / 2 + w / 2]);
            }
        }
    }

    /// Orezaný obraz ako **NV12** (rovina Y, potom Cb a Cr striedavo) priamo do pamäte cieľa s krokmi `krok_y`
    /// a `krok_uv`. Chyba (nič sa nezapíše): krok je menší ako šírka alebo pamäť je krátka.
    pub fn zapis_nv12(
        &self,
        y: &mut [u8],
        krok_y: usize,
        uv: &mut [u8],
        krok_uv: usize,
    ) -> Result<(), String> {
        let [l, _, h, _] = self.okno();
        let (w, v) = (self.sirka_okna(), self.vyska_okna());
        let (wc, vc) = (w.div_ceil(2), v.div_ceil(2));
        let treba = |krok: usize, riadkov: usize, sirka: usize| {
            if riadkov == 0 { 0 } else { (riadkov - 1) * krok + sirka }
        };
        if krok_y < w
            || krok_uv < 2 * wc
            || y.len() < treba(krok_y, v, w)
            || uv.len() < treba(krok_uv, vc, 2 * wc)
        {
            return Err(format!("NV12: malá pamäť alebo krok pre {w} × {v} (krok Y {krok_y}, UV {krok_uv})"));
        }
        let jas = self.obraz.rovina(0);
        for j in 0..v {
            y[j * krok_y..][..w].copy_from_slice(&jas.riadok(h + j)[l..l + w]);
        }
        let (lc, hc) = (l / 2, h / 2);
        let (rb, rr) = (self.obraz.rovina(1), self.obraz.rovina(2));
        for j in 0..vc {
            let ciel = &mut uv[j * krok_uv..][..2 * wc];
            let (b, r) = (&rb.riadok(hc + j)[lc..lc + wc], &rr.riadok(hc + j)[lc..lc + wc]);
            for (i, d) in ciel.chunks_exact_mut(2).enumerate() {
                d[0] = b[i];
                d[1] = r[i];
            }
        }
        Ok(())
    }
}

/// Obraz v pamäti obrazov.
struct Ulozeny {
    poc: i32,
    obraz: Arc<ZdielanyObraz>,
    orezanie: [u32; 4],
    popis: PopisObrazu,
    id_paketu: Option<u64>,
    /// nereferenčný obraz preskočený pri prehrávaní alebo náhradná snímka – nevydáva sa
    preskoceny: bool,
    /// prekladaný obraz: horné pole skôr (pozri `Obraz::polia`)
    polia: Option<bool>,
}

impl Ulozeny {
    fn obraz(&self) -> Option<Obraz> {
        (!self.preskoceny).then(|| Obraz {
            poc: self.poc,
            obraz: self.obraz.clone(),
            orezanie: self.orezanie,
            popis: self.popis,
            id_paketu: self.id_paketu,
            polia: self.polia,
        })
    }
}

/// Referenčný obraz v zozname úlohy rezu.
#[derive(Clone)]
struct OdkazObrazu {
    id: u32,
    poc: i32,
    poc_poli: [i32; 2],
    parita: Option<usize>,
    dlhodoby: bool,
    obraz: Arc<ZdielanyObraz>,
}

/// Úloha pre dekodér obrazu: jeden rez s parametrami a zoznamami referencií.
struct UlohaRezu {
    hl: HlavickaRezu,
    rbsp: Vec<u8>,
    sps: Arc<Sps>,
    pps: Arc<Pps>,
    zoznamy: [Vec<Option<OdkazObrazu>>; 2],
    /// TopFieldOrderCnt a BottomFieldOrderCnt aktuálneho obrazu (pri poli obe rovné POC poľa)
    poc: [i32; 2],
}

/// Spoločné počítadlá chýb (aj z vlákien obrazov).
#[derive(Default)]
struct Chyby {
    chyb: u64,
    ukrytych_mb: u64,
    posledna: Option<String>,
}

/// Priebežná štatistika dekodéra (pre prehrávač, ako `Statistika` dekodéra HEVC) – [`Dekoder::statistika_teraz`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Statistika {
    /// začaté obrazy (snímky alebo nespárované polia; druhé pole snímky sa nepočíta zvlášť)
    pub obrazov: usize,
    /// chyby poškodeného toku (aj z vlákien obrazov)
    pub chyb: u64,
    /// posledná chyba
    pub posledna_chyba: Option<String>,
    /// makrobloky nahradené ukrývaním chýb (po dokončení príslušných obrazov)
    pub ukrytych_mb: u64,
    /// obrazy pred vstupným bodom (IDR alebo obraz so samými rezmi I) po štarte prehrávania alebo posune;
    /// pri kódovaní polami sa každé preskočené pole počíta zvlášť
    pub preskocene: usize,
    /// nereferenčné obrazy preskočené pri [`Dekoder::preskakuj_nereferencne`] (polia zvlášť ako pri `preskocene`)
    pub preskocene_nereferencne: usize,
    /// obrazy preskočené v režime [`Dekoder::len_klucove`] (polia zvlášť ako pri `preskocene`)
    pub preskocene_len_klucove: usize,
}

/// Dekódovanie jedného obrazu (v hlavnom vlákne alebo vo vlákne obrazu).
struct DekodovanieObrazu {
    poc: i32,
    poc_poli: [i32; 2],
    sirka_mb: usize,
    rezov: u32,
    rezy: Vec<ParametreRezu>,
    mapa: Vec<InfoMb>,
    snimka: Snimka,
    obraz: Arc<ZdielanyObraz>,
    stav: StavZverejnenia,
    /// predošlý obraz v poradí dekódovania – zdroj ukrývania chýb
    predchodca: Option<Arc<ZdielanyObraz>>,
    chyby: Arc<Mutex<Chyby>>,
    /// snímka kódovaná ako polia: parita práve dekódovaného poľa
    pole: Option<usize>,
    /// kópia snímky po prvom poli (odblokovanom) – referencia druhého poľa na prvé pole tej istej snímky
    prve_pole: Option<Arc<ZdielanyObraz>>,
    /// dekódované parity polí (horné, dolné)
    polia: [bool; 2],
    /// režim len kľúčových obrazov: chýbajúce druhé pole snímky doplniť z prvého ([`dopln_pole`])
    doplnit_pole: bool,
}

impl DekodovanieObrazu {
    fn rez(&mut self, u: &UlohaRezu) -> Vysledok<()> {
        let pole = u.hl.pole.then_some(usize::from(u.hl.spodne_pole));
        // POC aktuálneho obrazu – pri druhom poli snímky POC druhého poľa (časová priama predikcia, implicitné váhy)
        (self.poc, self.poc_poli) = (u.poc[0].min(u.poc[1]), u.poc);
        if let Some(p) = pole {
            self.polia[p] = true;
        }
        if pole != self.pole {
            if let Some(p) = self.pole {
                // koniec prvého poľa: odblokovanie a kópia pre referencie druhého poľa
                odblokovanie::odblokuj_pole(&mut self.snimka, &self.mapa, &self.rezy, self.sirka_mb, p);
                let mut kopia = ZdielanyObraz::zo_snimky(&self.snimka, &self.mapa);
                kopia.kodovany_polami = true;
                self.prve_pole = Some(Arc::new(kopia));
            }
            self.pole = pole;
            if pole.is_some() {
                // polia sa zverejnia až po celej snímke
                self.stav.suvisle = false;
            }
        }
        let prve = self.prve_pole.clone();
        let vlastny = self.obraz.clone();
        let zoznamy = [0, 1].map(|l| {
            u.zoznamy[l]
                .iter()
                .map(|o| {
                    o.as_ref().and_then(|o| {
                        // prvé pole tej istej snímky: z kópie (zdieľaný obraz ešte nie je zverejnený)
                        let obraz: &ZdielanyObraz =
                            if Arc::ptr_eq(&o.obraz, &vlastny) { prve.as_deref()? } else { &o.obraz };
                        Some(Referencia {
                            id: o.id,
                            poc: o.poc,
                            poc_poli: o.poc_poli,
                            dlhodoby: o.dlhodoby,
                            parita: o.parita,
                            obraz,
                        })
                    })
                })
                .collect()
        });
        let kvant = Kvantovanie::nove(u.pps.matice.as_ref().or(u.sps.matice.as_ref()));
        self.rezy.push(ParametreRezu {
            idc: u.hl.odblokovanie,
            posun_a: u.hl.alfa_div2 * 2,
            posun_b: u.hl.beta_div2 * 2,
            posun_qp_farby: u.pps.posun_qp_farby,
            mbaff: u.sps.mbaff && !u.hl.pole,
        });
        let mut d = DekoderRezu {
            sps: &u.sps,
            pps: &u.pps,
            rez: &u.hl,
            index_rezu: self.rezov,
            mapa: &mut self.mapa,
            snimka: &mut self.snimka,
            zoznamy,
            poc: self.poc,
            poc_poli: self.poc_poli,
            kvant: &kvant,
            cabac_mn: crate::cabac_init::tabulka(),
            prir_qp: 0,
            zverejnenie: Some(Zverejnenie { obraz: &self.obraz, rezy: &self.rezy, stav: &mut self.stav }),
            mbaff: false,
            pole_mb: false,
            okolie: None,
            pole_obrazu: None,
            susedia_pamat: std::cell::Cell::new((usize::MAX, [None; 4])),
            pracovne: None,
        };
        let v = d.dekoduj(&u.rbsp);
        self.rezov += 1;
        v
    }

    /// Dokončenie: odblokovanie zvyšných riadkov, ukrývanie chýb, zverejnenie zvyšných pásov.
    fn dokonci(mut self) {
        let pasov = self.obraz.pasov();
        if let Some(p) = self.pole {
            // snímka z polí: odblokovanie posledného poľa (prvé pole sa odblokovalo pri prechode na druhé)
            odblokovanie::odblokuj_pole(&mut self.snimka, &self.mapa, &self.rezy, self.sirka_mb, p);
            self.stav.odblokovane = pasov;
        }
        while self.stav.odblokovane < pasov {
            odblokovanie::odblokuj_riadok(
                &mut self.snimka,
                &self.mapa,
                &self.rezy,
                self.sirka_mb,
                self.stav.odblokovane,
            );
            self.stav.odblokovane += 1;
        }
        self.ukry_chyby();
        if let Some(p) = self.pole
            && self.doplnit_pole
            && !self.polia[1 - p]
        {
            dopln_pole(&mut self.snimka, p);
        }
        for r in self.stav.zverejnene..pasov {
            self.obraz.zverejni(r, &self.snimka, &self.mapa);
        }
        self.obraz.dokonci();
    }

    /// Ukrývanie chýb (mimo normy): makrobloky, ktoré sa pre poškodený alebo chýbajúci rez nedekódovali, sa
    /// skopírujú z predošlého obrazu v poradí dekódovania (inak ostanú sivé). Platný tok sa tým nemení.
    fn ukry_chyby(&mut self) {
        let chyba_mb = self.mapa.iter().filter(|m| m.rez == u32::MAX).count();
        if chyba_mb == 0 {
            return;
        }
        if let Ok(mut c) = self.chyby.lock() {
            c.ukrytych_mb += chyba_mb as u64;
        }
        let Some(z) =
            self.predchodca.as_ref().filter(|z| z.sirka == self.snimka.sirka && z.vyska == self.snimka.vyska)
        else {
            return;
        };
        let polia = self.pole.is_some();
        let (w, s) = (self.sirka_mb, &mut self.snimka);
        let (sw, swc) = (s.sirka, s.sirka / 2);
        let (jas, cb, cr) = (z.rovina(0), z.rovina(1), z.rovina(2));
        for (i, m) in self.mapa.iter().enumerate() {
            if m.rez != u32::MAX {
                continue;
            }
            // snímka z polí: makroblok poľa zaberá riadky jednej parity páru (ako pole v MBAFF)
            let x = (i % w) * 16;
            let (y, yc, kr) = if polia {
                let r = i / w;
                ((r / 2) * 32 + r % 2, (r / 2) * 16 + r % 2, 2)
            } else {
                ((i / w) * 16, (i / w) * 8, 1)
            };
            for r in 0..16 {
                let ry = y + r * kr;
                s.y[ry * sw + x..][..16].copy_from_slice(&jas.riadok(ry)[x..x + 16]);
            }
            for r in 0..8 {
                let ry = yc + r * kr;
                let o = ry * swc + x / 2;
                s.cb[o..o + 8].copy_from_slice(&cb.riadok(ry)[x / 2..x / 2 + 8]);
                s.cr[o..o + 8].copy_from_slice(&cr.riadok(ry)[x / 2..x / 2 + 8]);
            }
        }
    }
}

/// Obraz, ktorého rezy sa práve čítajú.
struct Aktivny {
    sps: Arc<Sps>,
    posledny: HlavickaRezu,
    /// obraz poľa, ktorý nie je druhým poľom (snímka môže pokračovať druhým poľom)
    prve_pole: bool,
    /// POC aktuálneho obrazu (snímky alebo poľa) – TopFieldOrderCnt, BottomFieldOrderCnt
    poc: [i32; 2],
    /// pri jednom vlákne dekódovanie priamo, inak kanál do vlákna obrazu
    priamo: Option<DekodovanieObrazu>,
    kanal: Option<Sender<Box<UlohaRezu>>>,
}

/// Dekodér H.264.
pub struct Dekoder {
    sady: Sady,
    sprava: SpravaObrazov,
    /// pamäť obrazov: id → obraz
    obrazy: HashMap<u32, Ulozeny>,
    aktivny: Option<Aktivny>,
    /// snímka po prvom poli, ktorá čaká na druhé pole (dekódovanie pokračuje v tej istej snímke)
    cakajuce_pole: Option<Aktivny>,
    /// vlákna rozpracovaných obrazov (najstaršie prvé)
    bezi: VecDeque<JoinHandle<()>>,
    vlakien: usize,
    /// posledný obraz v poradí dekódovania (ukrývanie chýb)
    posledny: Option<Arc<ZdielanyObraz>>,
    vystup: VecDeque<Obraz>,
    /// prehrávanie: obrazy pred prvým IDR alebo obrazom so samými rezmi I sa preskočia
    cakat_na_vstup: bool,
    /// POC vstupného obrazu I bez IDR: obrazy s menším POC (vedúce, odkazujú na chýbajúce obrazy) sa nevydajú
    vstup_poc: Option<i32>,
    preskakovat_nereferencne: bool,
    /// počty pre [`Dekoder::statistika_teraz`]: začaté obrazy, preskočené pred vstupom, nereferenčné, len kľúčové
    pocty: [usize; 4],
    /// režim len kľúčových obrazov ([`Dekoder::len_klucove`])
    len_klucove: bool,
    /// režim len kľúčových obrazov sa práve vypol: pri ďalšom obraze vydať kľúčový obraz a čakať na vstupný bod
    po_klucovych: bool,
    /// v režime len kľúčových obrazov sa dekóduje (alebo čaká na výstup) kľúčový obraz
    kluc_bezi: bool,
    /// ladiaci výpis štruktúry obrazov a zoznamov referencií na stderr (premenná ORCHIDEA_H264_LADENIE)
    ladenie: bool,
    id_paketu: Option<u64>,
    chyby: Arc<Mutex<Chyby>>,
}

impl Default for Dekoder {
    fn default() -> Dekoder {
        Dekoder::novy()
    }
}

impl std::fmt::Debug for Dekoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dekoder")
            .field("obrazov", &self.obrazy.len())
            .field("vystup", &self.vystup.len())
            .field("vlakien", &self.vlakien)
            .finish()
    }
}

impl Drop for Dekoder {
    fn drop(&mut self) {
        // rozpracované obrazy sa dokončia (vlákna čakajú len na staršie obrazy)
        self.dokonci();
        self.dokonci_cakajuce();
        for v in self.bezi.drain(..) {
            let _ = v.join();
        }
    }
}

/// Je `r` prvý rez nového obrazu oproti predošlému rezu `p`? (7.4.1.2.4)
fn novy_obraz(p: &HlavickaRezu, r: &HlavickaRezu, sps: &Sps) -> bool {
    p.frame_num != r.frame_num
        || p.pps_id != r.pps_id
        || p.pole != r.pole
        || p.spodne_pole != r.spodne_pole
        || (p.nal.ref_idc == 0) != (r.nal.ref_idc == 0)
        || p.nal.je_idr() != r.nal.je_idr()
        || (r.nal.je_idr() && p.idr_id != r.idr_id)
        || match sps.poc {
            TypPoc::Lsb { .. } => p.poc_lsb != r.poc_lsb || p.delta_poc_spodne != r.delta_poc_spodne,
            TypPoc::Cyklus { .. } => p.delta_poc != r.delta_poc,
            _ => false,
        }
}

/// Popis obrazu z VUI SPS H.264.
fn popis(sps: &Sps) -> PopisObrazu {
    sps.vui
        .as_ref()
        .map_or_else(PopisObrazu::default, |v| PopisObrazu::nove(v.farby, v.plny_rozsah, v.pomer_stran))
}

fn zaznamenaj(chyby: &Mutex<Chyby>, e: &Chyba) {
    if let Ok(mut c) = chyby.lock() {
        c.chyb += 1;
        c.posledna = Some(e.to_string());
    }
}

impl Dekoder {
    /// Dekodér s jedným vláknom (prísne rozhranie vracia aj chyby rezov).
    pub fn novy() -> Dekoder {
        Dekoder {
            sady: Sady::nove(),
            sprava: SpravaObrazov::nova(),
            obrazy: HashMap::new(),
            aktivny: None,
            cakajuce_pole: None,
            bezi: VecDeque::new(),
            vlakien: 1,
            posledny: None,
            vystup: VecDeque::new(),
            cakat_na_vstup: false,
            vstup_poc: None,
            preskakovat_nereferencne: false,
            pocty: [0; 4],
            len_klucove: false,
            po_klucovych: false,
            kluc_bezi: false,
            ladenie: std::env::var_os("ORCHIDEA_H264_LADENIE").is_some(),
            id_paketu: None,
            chyby: Arc::new(Mutex::new(Chyby::default())),
        }
    }

    /// Dekodér na prehrávanie: obrazy pred prvým IDR (alebo obrazom so samými rezmi I) sa preskočia – vstup do
    /// vysielania v strede toku; súbežne najviac toľko obrazov, koľko je jadier (najviac 4).
    pub fn na_prehravanie() -> Dekoder {
        let jadier = std::thread::available_parallelism().map_or(1, |n| n.get());
        let mut d = Dekoder::novy().s_vlaknami(jadier.min(4));
        d.cakat_na_vstup = true;
        d
    }

    /// Počet súbežne dekódovaných obrazov (1 = všetko v hlavnom vlákne). WebAssembly (WASI) vlákna nemá –
    /// tam vždy 1.
    pub fn s_vlaknami(mut self, n: usize) -> Dekoder {
        self.vlakien = if cfg!(target_family = "wasm") { 1 } else { n.clamp(1, 16) };
        self
    }

    // ---------- prehrávacie rozhranie (ako dekodér HEVC) ----------

    /// Spracuje jednotku NAL (bez štartovacieho kódu) a vráti obrazy pripravené na výstup (v poradí zobrazenia).
    /// Chyba poškodeného toku sa len započíta ([`Dekoder::chyb`]); vzorky vydaných obrazov sa pri čítaní počkajú.
    pub fn nal(&mut self, nal: &[u8]) -> Vec<Obraz> {
        if let Err(e) = self.spracuj(nal) {
            zaznamenaj(&self.chyby, &e);
        }
        self.vystup.drain(..).collect()
    }

    /// Ako [`Dekoder::nal`], ale obraz, ktorého prvý rez je v tejto jednotke NAL, dostane značku `id`
    /// ([`Obraz::id_paketu`]).
    pub fn nal_s_id(&mut self, nal: &[u8], id: u64) -> Vec<Obraz> {
        self.id_paketu = Some(id);
        let v = self.nal(nal);
        self.id_paketu = None;
        v
    }

    /// Koniec toku: dokončí a vydá všetky obrazy.
    pub fn koniec(&mut self) -> Vec<Obraz> {
        if let Err(e) = self.dokonci_tok() {
            zaznamenaj(&self.chyby, &e);
        }
        self.vystup.drain(..).collect()
    }

    /// Posun v toku: zahodí pamäť obrazov a rozpracovaný obraz bez výstupu; sady parametrov ostávajú. Ďalšie obrazy
    /// sa preskočia až po vstupný bod (IDR alebo obraz so samými rezmi I).
    pub fn reset(&mut self) {
        self.dokonci();
        self.dokonci_cakajuce();
        self.obrazy.clear();
        self.vystup.clear();
        self.sprava = SpravaObrazov::nova();
        self.cakat_na_vstup = true;
        self.vstup_poc = None;
    }

    /// Najvyšší stupeň chladu: dekódujú sa **len kľúčové obrazy** (vstupné body: IDR alebo obraz, ktorého prvý rez
    /// je I) a každý sa vydá hneď, ako príde začiatok ďalšieho obrazu (pamäť obrazov sa vyprázdni ako na konci
    /// toku a ďalší kľúčový obraz začína ako po [`Dekoder::reset`], no bez straty výstupu). Ostatné obrazy sa
    /// zahodia už po hlavičke rezu; dekódujú sa len rezy I (rezy P a B by nemali referencie – ich makrobloky sa
    /// ukryjú). Pri kódovaní polami sa druhé pole kľúčovej snímky dekóduje, ak je I; pole P alebo B (bežný pár
    /// I + P) sa doplní z poľa I priemerom susedných riadkov (mimo normy, len pre prehrávanie). Po vypnutí sa ďalšie
    /// obrazy preskakujú až po nasledujúci vstupný bod. Zapnúť a vypnúť kedykoľvek (platí od ďalšieho obrazu).
    /// Obdoba `len_irap` dekodéra HEVC.
    pub fn len_klucove(&mut self, ano: bool) {
        if self.len_klucove && !ano {
            self.po_klucovych = true;
        }
        self.len_klucove = ano;
    }

    /// Prehrávač nestíha: nereferenčné obrazy (nal_ref_idc = 0) sa nedekódujú ani nevydajú. Kedykoľvek.
    pub fn preskakuj_nereferencne(&mut self, ano: bool) {
        self.preskakovat_nereferencne = ano;
    }

    /// Kópia štatistiky kedykoľvek počas dekódovania (pre prehrávač – riadok `FILM_SW`).
    pub fn statistika_teraz(&self) -> Statistika {
        let (chyb, posledna_chyba, ukrytych_mb) =
            self.chyby.lock().map_or((0, None, 0), |c| (c.chyb, c.posledna.clone(), c.ukrytych_mb));
        Statistika {
            obrazov: self.pocty[0],
            chyb,
            posledna_chyba,
            ukrytych_mb,
            preskocene: self.pocty[1],
            preskocene_nereferencne: self.pocty[2],
            preskocene_len_klucove: self.pocty[3],
        }
    }

    /// Počet chýb poškodeného toku od začiatku (pri súbežnom dekódovaní aj z vlákien obrazov).
    pub fn chyb(&self) -> u64 {
        self.chyby.lock().map_or(0, |c| c.chyb)
    }

    pub fn posledna_chyba(&self) -> Option<String> {
        self.chyby.lock().ok().and_then(|c| c.posledna.clone())
    }

    /// Počet makroblokov nahradených ukrývaním chýb (po dokončení príslušných obrazov).
    pub fn ukrytych_mb(&self) -> u64 {
        self.chyby.lock().map_or(0, |c| c.ukrytych_mb)
    }

    // ---------- prísne rozhranie ----------

    /// Jedna jednotka NAL (bez úvodného kódu); obrazy na výstup vyberá [`Dekoder::obraz`].
    ///
    /// **H322 – rozsah ITU-T H.264 (03/2005)** (`orchidea_h264::rozsah`, `ROZSAH.md`): jednotky NAL 14–18 a 20–23
    /// (SVC, MVC, 3D) a sekvenčná sada mimo rozsahu (profil, 8 bitov, 4:2:0, hodnoty VUI) vrátia
    /// [`Chyba::MimoRozsahu`]; taká SPS sa neuloží (rezy, ktoré na ňu ukazujú, sa nedekódujú). Zo SEI (typ 6) sa číta
    /// len hlavička NAL – obsah nie.
    pub fn spracuj(&mut self, nal: &[u8]) -> Vysledok<()> {
        let h = HlavickaNal::citaj(nal)?;
        rozsah::nal_v_rozsahu(h.typ)?;
        match h.typ {
            // oddeľovač, SEI a koniec sekvencie či toku začínajú novú prístupovú jednotku (7.4.1.2.3); obsah SEI
            // (príloha D) sa nečíta – nie je potrebný na výpočet vzoriek (D.1)
            typ::AUD | typ::SEI | typ::EOS | typ::EOB => {
                self.dokonci();
                Ok(())
            }
            typ::SPS => {
                self.dokonci();
                let r = rbsp(&nal[1..]);
                rozsah::over_sps(&Sps::citaj(&r)?)?;
                self.sady.pridaj(&h, &r)
            }
            typ::PPS => {
                self.dokonci();
                self.sady.pridaj(&h, &rbsp(&nal[1..]))
            }
            _ if h.je_rez() => self.rez(h, rbsp(&nal[1..])),
            _ => Ok(()),
        }
    }

    /// Koniec toku: dokončí obraz a vydá všetky čakajúce.
    pub fn dokonci_tok(&mut self) -> Vysledok<()> {
        self.dokonci();
        self.dokonci_cakajuce();
        let u = self.sprava.vyprazdni();
        for u in u {
            match u {
                Udalost::Vystup(id) => {
                    if let Some(o) = self.obrazy.get(&id).and_then(Ulozeny::obraz) {
                        self.vystup.push_back(o);
                    }
                }
                Udalost::Uvolni(id) => {
                    self.obrazy.remove(&id);
                }
                Udalost::Vytvor { .. } => {}
            }
        }
        for v in self.bezi.drain(..) {
            let _ = v.join();
        }
        Ok(())
    }

    /// Ďalší obraz v poradí zobrazenia.
    pub fn obraz(&mut self) -> Option<Obraz> {
        self.vystup.pop_front()
    }

    fn rez(&mut self, h: HlavickaNal, r: Vec<u8>) -> Vysledok<()> {
        let hl = HlavickaRezu::citaj(&r, h, &self.sady)?;
        if hl.redundantny > 0 {
            return Ok(());
        }
        let (sps, pps) = {
            let (s, p) = self.sady.pre_rez(hl.pps_id)?;
            (Arc::new(s.clone()), Arc::new(p.clone()))
        };
        if self.aktivny.as_ref().is_some_and(|a| novy_obraz(&a.posledny, &hl, &a.sps)) {
            self.dokonci();
        }
        if self.aktivny.is_some() && self.len_klucove && !matches!(hl.typ, TypRezu::I | TypRezu::Si) {
            // ďalší rez kľúčového obrazu, ktorý nie je I: bez referencií – nedekóduje sa (makrobloky sa ukryjú)
            return Ok(());
        }
        if self.aktivny.is_none() {
            // režim len kľúčových obrazov: na začiatku každého obrazu (okrem druhého poľa kľúčovej snímky) sa
            // predošlý kľúčový obraz vydá a pamäť obrazov začne odznova; prejdú len vstupné body
            if (self.len_klucove || self.po_klucovych) && !self.sprava.bude_druhe_pole(&hl) {
                if std::mem::take(&mut self.kluc_bezi) {
                    self.dokonci_tok()?;
                    self.obrazy.clear();
                    self.sprava = SpravaObrazov::nova();
                }
                self.po_klucovych = false;
                self.cakat_na_vstup = true;
            }
            // rezy P a B (aj druhé pole P kľúčovej snímky) by nemali referencie – nedekódujú sa
            if self.len_klucove && !matches!(hl.typ, TypRezu::I | TypRezu::Si) {
                self.pocty[3] += usize::from(hl.prvy_mb == 0);
                return Ok(());
            }
            let vstup = self.cakat_na_vstup;
            if vstup {
                // vstupný bod: IDR alebo obraz, ktorého prvý rez (od začiatku obrazu) je I – otvorená skupina obrazov
                if !(hl.nal.je_idr() || (hl.prvy_mb == 0 && matches!(hl.typ, TypRezu::I | TypRezu::Si))) {
                    // počíta sa obraz (prvý rez), nie každý rez
                    self.pocty[if self.len_klucove { 3 } else { 1 }] += usize::from(hl.prvy_mb == 0);
                    return Ok(());
                }
                self.cakat_na_vstup = false;
            }
            if self.preskakovat_nereferencne && hl.nal.ref_idc == 0 {
                self.pocty[2] += usize::from(hl.prvy_mb == 0);
                return Ok(());
            }
            // MaxFS úrovne 6.2 (tab. A-1): väčší obraz je poškodený tok – ochrana pamäte
            if sps.sirka_mb * sps.vyska_mb() > 139_264 {
                return Err(Chyba::PoskodeneData("H.264: obraz väčší ako dovoľuje úroveň 6.2".into()));
            }
            let z = self.sprava.zacni_obraz(&hl, &sps)?;
            if z.druhe_pole
                && let Some(mut a) = self.cakajuce_pole.take()
            {
                // druhé pole: dekódovanie pokračuje v tej istej snímke
                a.posledny = hl.clone();
                a.prve_pole = false;
                a.sps = sps.clone();
                a.poc = z.poc;
                self.aktivny = Some(a);
                if let Some(u) = self.obrazy.get_mut(&z.id) {
                    // poradie polí podľa POC: prvé pole má POC u.poc, druhé z.poc_snimky()
                    let (prve, druhe) = (u.poc, z.poc_snimky());
                    let (horne, dolne) = if hl.spodne_pole { (prve, druhe) } else { (druhe, prve) };
                    u.polia = Some(horne <= dolne);
                    u.poc = u.poc.min(druhe);
                }
                self.udalosti(&z.udalosti, &sps);
            } else {
                // snímka po nespárovanom prvom poli sa dokončí skôr, ako sa môže vydať
                self.dokonci_cakajuce();
                self.udalosti(&z.udalosti, &sps);
                if hl.nal.je_idr() {
                    self.vstup_poc = None;
                } else if vstup {
                    self.vstup_poc = Some(z.poc_snimky());
                }
                self.pocty[0] += 1;
                self.kluc_bezi = self.len_klucove;
                self.zacni(z.id, z.poc_snimky(), z.poc, &sps, &hl);
            }
        }
        if self.ladenie {
            eprintln!(
                "REZ frame_num={} pole={} spodne={} typ={:?} ref_idc={} idr={} prvy_mb={} poc_lsb={} ref={:?}",
                hl.frame_num,
                u8::from(hl.pole),
                u8::from(hl.spodne_pole),
                hl.typ,
                hl.nal.ref_idc,
                u8::from(hl.nal.je_idr()),
                hl.prvy_mb,
                hl.poc_lsb,
                hl.referencii
            );
        }
        let zoznamy = match hl.typ {
            TypRezu::I | TypRezu::Si => [Vec::new(), Vec::new()],
            _ => {
                let l = self.sprava.zoznamy(&hl, &sps)?;
                if self.ladenie {
                    for (k, z) in l.iter().enumerate() {
                        let t: Vec<String> = z
                            .iter()
                            .map(|o| {
                                o.map_or("-".into(), |o| {
                                    let p = o.parita.map_or("", |p| ["h", "d"][p]);
                                    format!("{}{p}:{}", o.id, o.poc)
                                })
                            })
                            .collect();
                        eprintln!("  L{k} {}", t.join(" "));
                    }
                }
                l.map(|z| {
                    z.iter()
                        .map(|o| {
                            o.and_then(|o| {
                                self.obrazy.get(&o.id).map(|u| OdkazObrazu {
                                    id: o.id,
                                    poc: o.poc,
                                    poc_poli: o.poc_poli,
                                    parita: o.parita,
                                    dlhodoby: o.dlhodoby,
                                    obraz: u.obraz.clone(),
                                })
                            })
                        })
                        .collect()
                })
            }
        };
        let a = self.aktivny.as_mut().expect("aktívny obraz");
        a.posledny = hl.clone();
        let uloha = UlohaRezu { hl, rbsp: r, sps, pps, zoznamy, poc: a.poc };
        if let Some(d) = a.priamo.as_mut() {
            d.rez(&uloha)
        } else {
            if let Some(k) = &a.kanal {
                let _ = k.send(Box::new(uloha));
            }
            Ok(())
        }
    }

    /// Začiatok obrazu: zdieľaný obraz v pamäti obrazov a jeho dekódovanie (priamo alebo vo vlákne).
    fn zacni(&mut self, id: u32, poc: i32, poc_poli: [i32; 2], sps: &Arc<Sps>, hl: &HlavickaRezu) {
        let (w, v) = (sps.sirka() as usize, sps.vyska() as usize);
        let mut obraz = ZdielanyObraz::novy(w, v);
        obraz.kodovany_polami = hl.pole;
        let obraz = Arc::new(obraz);
        let u = Ulozeny {
            poc,
            obraz: obraz.clone(),
            orezanie: sps.orezanie,
            popis: popis(sps),
            id_paketu: self.id_paketu,
            preskoceny: self.vstup_poc.is_some_and(|p| poc < p),
            // obraz poľa: zatiaľ podľa parity prvého poľa, spresní sa po druhom poli
            polia: (!sps.len_snimky)
                .then(|| if hl.pole { !hl.spodne_pole } else { poc_poli[0] <= poc_poli[1] }),
        };
        self.obrazy.insert(id, u);
        let d = DekodovanieObrazu {
            poc,
            poc_poli,
            sirka_mb: sps.sirka_mb as usize,
            rezov: 0,
            rezy: Vec::new(),
            mapa: vec![InfoMb::default(); (sps.sirka_mb * sps.vyska_mb()) as usize],
            snimka: Snimka::nova(w, v),
            obraz: obraz.clone(),
            stav: StavZverejnenia::default(),
            predchodca: self.posledny.replace(obraz),
            chyby: self.chyby.clone(),
            pole: None,
            prve_pole: None,
            polia: [false; 2],
            doplnit_pole: self.len_klucove,
        };
        let mut a = Aktivny {
            sps: sps.clone(),
            posledny: hl.clone(),
            prve_pole: hl.pole,
            poc: poc_poli,
            priamo: None,
            kanal: None,
        };
        if self.vlakien <= 1 {
            a.priamo = Some(d);
        } else {
            // najviac `vlakien` rozpracovaných obrazov: počkať na najstarší
            while self.bezi.len() >= self.vlakien {
                if let Some(v) = self.bezi.pop_front() {
                    let _ = v.join();
                }
            }
            let (tx, rx) = channel();
            let vlakno = std::thread::Builder::new()
                .name("h264-obraz".into())
                .spawn(move || pracuj(d, rx))
                .expect("vlákno obrazu H.264");
            self.bezi.push_back(vlakno);
            a.kanal = Some(tx);
        }
        self.aktivny = Some(a);
    }

    /// Ukončí rozpracovaný obraz (pri vlákne len zatvorí kanál – vlákno dokončí), značkovanie, výstup. Prvé pole
    /// sa len označí v pamäti obrazov – snímka čaká na druhé pole.
    fn dokonci(&mut self) {
        let Some(a) = self.aktivny.take() else { return };
        if a.prve_pole {
            let u = self.sprava.ukonci_obraz(&a.sps);
            let sps = a.sps.clone();
            self.dokonci_cakajuce();
            self.cakajuce_pole = Some(a);
            self.udalosti(&u, &sps);
            return;
        }
        if let Some(d) = a.priamo {
            d.dokonci();
        }
        drop(a.kanal);
        let u = self.sprava.ukonci_obraz(&a.sps);
        self.udalosti(&u, &a.sps);
    }

    /// Dokončí snímku, ktorá čakala na druhé pole (nespárované pole alebo koniec toku).
    fn dokonci_cakajuce(&mut self) {
        if let Some(a) = self.cakajuce_pole.take() {
            if let Some(d) = a.priamo {
                d.dokonci();
            }
            drop(a.kanal);
        }
    }

    fn udalosti(&mut self, u: &[Udalost], sps: &Sps) {
        for u in u {
            match *u {
                Udalost::Vytvor { id, poc } => {
                    // náhradná snímka (8.2.5.2): sivá, pohyb nulový „vnútrosnímkový“, nevydáva sa
                    let s = Snimka::nova(sps.sirka() as usize, sps.vyska() as usize);
                    let mapa = vec![InfoMb::default(); (sps.sirka_mb * sps.vyska_mb()) as usize];
                    let u = Ulozeny {
                        poc,
                        obraz: Arc::new(ZdielanyObraz::zo_snimky(&s, &mapa)),
                        orezanie: sps.orezanie,
                        popis: popis(sps),
                        id_paketu: None,
                        preskoceny: true,
                        polia: None,
                    };
                    self.obrazy.insert(id, u);
                }
                Udalost::Vystup(id) => {
                    if let Some(o) = self.obrazy.get(&id).and_then(Ulozeny::obraz) {
                        self.vystup.push_back(o);
                    }
                }
                Udalost::Uvolni(id) => {
                    self.obrazy.remove(&id);
                }
            }
        }
    }
}

/// Strážca vlákna obrazu: pri páde (panic) zverejní zvyšné pásy, aby odkazujúce obrazy a výstup nečakali navždy.
struct Strazca(Arc<ZdielanyObraz>);

impl Drop for Strazca {
    fn drop(&mut self) {
        self.0.dokonci_nudzovo();
    }
}

/// Režim len kľúčových obrazov (mimo normy, len pre prehrávanie): snímka s jediným dekódovaným poľom parity `p`
/// (druhé pole P alebo B sa bez referencií nedá dekódovať) – riadky druhého poľa sa doplnia priemerom susedných
/// riadkov dekódovaného poľa (na okraji kópiou), jas aj farba.
fn dopln_pole(s: &mut Snimka, p: usize) {
    let (w, v) = (s.sirka, s.vyska);
    for (r, w, v) in [(&mut s.y, w, v), (&mut s.cb, w / 2, v / 2), (&mut s.cr, w / 2, v / 2)] {
        for y in (1 - p..v).step_by(2) {
            let (hore, dole) = (y.checked_sub(1), (y + 1 < v).then_some(y + 1));
            match (hore, dole) {
                (Some(a), Some(b)) => {
                    for x in 0..w {
                        r[y * w + x] = ((u16::from(r[a * w + x]) + u16::from(r[b * w + x]) + 1) >> 1) as u8;
                    }
                }
                (Some(a), None) | (None, Some(a)) => r.copy_within(a * w..(a + 1) * w, y * w),
                (None, None) => {}
            }
        }
    }
}

/// Vlákno obrazu: dekóduje rezy z kanála, po jeho zatvorení obraz dokončí.
fn pracuj(mut d: DekodovanieObrazu, rx: Receiver<Box<UlohaRezu>>) {
    let _strazca = Strazca(d.obraz.clone());
    for u in rx {
        if let Err(e) = d.rez(&u) {
            zaznamenaj(&d.chyby, &e);
        }
    }
    d.dokonci();
}

#[cfg(test)]
mod skusky_pola {
    use super::*;

    /// Doplnenie dolného poľa z horného: vnútri priemer susedných riadkov, posledný riadok kópia; horné pole bez
    /// zmeny. A naopak pre horné pole z dolného (prvý riadok kópia).
    #[test]
    fn dopln_pole_priemerom() {
        let mut s = Snimka::nova(16, 16);
        for y in 0..16 {
            s.y[y * 16..(y + 1) * 16].fill((10 * y) as u8);
        }
        for y in 0..8 {
            s.cb[y * 8..(y + 1) * 8].fill((20 * y + 1) as u8);
        }
        let mut h = s.clone();
        dopln_pole(&mut h, 0);
        for y in 0..16 {
            let ocak = if y % 2 == 0 || y == 15 { 10 * y.min(14) } else { 10 * y };
            assert!(h.y[y * 16..(y + 1) * 16].iter().all(|&v| usize::from(v) == ocak), "jas riadok {y}");
        }
        assert_eq!(h.cb[7 * 8], 20 * 6 + 1, "farba: posledný riadok dolného poľa kópia riadka 6");
        assert_eq!(h.cb[3 * 8], 61, "farba: priemer riadkov 2 a 4");
        let mut d = s.clone();
        dopln_pole(&mut d, 1);
        assert_eq!(d.y[0], 10, "prvý riadok horného poľa kópia riadka 1");
        assert_eq!(d.y[2 * 16], 20, "priemer riadkov 1 a 3");
        assert_eq!(&d.y[16..32], &s.y[16..32], "dolné pole bez zmeny");
    }
}
