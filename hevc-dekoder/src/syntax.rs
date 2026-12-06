//! Dekódovanie dát segmentu rezu (slice_segment_data, H.265 kap. 7.3.8) s rekonštrukciou: CTU, SAO, strom
//! kódovania, kódovacie a predikčné jednotky, strom transformácií, rezíduá (residual_coding) a PCM.
//! Každá jednotka sa rekonštruuje hneď po rozbore (vnútrosnímková predikcia potrebuje susedov).

use super::interpolacia::{self, Vahy};
use super::intra::{self, Susedia};
use super::obraz::{DvaPasy, Obraz, ObrazPasov, Rovina, RovinaPasov, Vzorka};
use super::odblokovanie;
use super::sao::{self, CielSao, SaoCtb};
use super::transformacia::{self, FaktorySkalovania, ParametreTb};
use crate::cabac::{Cabac, Kontexty, k};
use crate::etapy::{self, Etapa};
use crate::filtre::{InfoObrazu, MapyFiltra};
use crate::geometria::Geometria;
use crate::pohyb::{Blok, Okolie, PohybKol, PohybPu, PoleKol, PoleKolPasov, Rozdelenie};
use orchidea_hevc::bity::Citac;
use orchidea_hevc::rez::TypRezu;
use orchidea_hevc::{HlavickaRezu, Pps, Sps};
use orchidea_jadro::{Chyba, Vysledok};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

fn chyba(t: impl Into<String>) -> Chyba {
    Chyba::PoskodeneData(format!("HEVC dekodér: {}", t.into()))
}

/// Dekódovaný obraz v pamäti dekodéra (referencia a výstup). Vzorky aj pohyb sa zverejňujú po pásoch (riadkoch
/// CTB), takže obraz môže byť referenciou (aj výstupom) už počas dekódovania – čítanie nehotového pásu počká.
#[derive(Debug)]
pub struct DekodovanyObraz {
    pub id: u32,
    pub poc: i32,
    pub obraz: ObrazPasov,
    /// pohyb pre časovú predikciu (TMVP)
    pub kol: PoleKolPasov,
    /// okno orezania (conformance window) v jase: vľavo, vpravo, hore, dole
    pub okno: [usize; 4],
    /// popis obrazu z VUI SPS (farby, rozsah, pomer strán pixela) – pre zobrazenie
    pub popis: crate::popis::PopisObrazu,
    /// značka paketu prvého segmentu rezu obrazu ([`super::dekoder::Dekoder::nal_s_id`]); chýbajúci referenčný
    /// obraz a obraz z `nal` bez značky majú `None`
    pub id_paketu: Option<u64>,
}

impl DekodovanyObraz {
    /// Nový rozpracovaný obraz: pásy výšky CTB `1 << log2_ctb`.
    pub fn novy(
        id: u32,
        poc: i32,
        sirka: usize,
        vyska: usize,
        log2_ctb: u32,
        okno: [usize; 4],
        (hlbka, hlbka_farby): (u32, u32),
    ) -> DekodovanyObraz {
        let ctb = 1usize << log2_ctb;
        let mut obraz = ObrazPasov::novy(sirka, vyska, ctb);
        (obraz.bitova_hlbka, obraz.bitova_hlbka_farby) = (hlbka, hlbka_farby);
        DekodovanyObraz {
            id,
            poc,
            obraz,
            kol: PoleKolPasov::nove(sirka.div_ceil(16), vyska.div_ceil(16), ctb / 16, poc),
            okno,
            popis: crate::popis::PopisObrazu::default(),
            id_paketu: None,
        }
    }

    /// Doplní nezverejnené pásy (obraz s chybou), aby naň nikto nečakal naveky.
    pub fn dopln(&self) {
        self.obraz.dopln();
        self.kol.dopln();
    }
}

/// Pás pracovného obrazu (`claude/hevc-riadky.md`): riadky CTB `ra … rb − 1` a nad nimi **okraj** 4 riadkov
/// jasu (2 farby) a 1 riadka blokov 4 × 4 – kópia spodku riadka CTB `ra − 1`. Pri dlaždiciach jeden pás na celý
/// obraz (bez okraja). Hranica pásov r·CTB − 4 nekríži okno žiadnej vodorovnej hrany odblokovania (8k − 4 …
/// 8k + 3), preto odblokovanie úseku riadka CTB aj čítanie riadka nad pre predikciu ostanú v jednom páse.
#[derive(Debug, Clone)]
pub struct Pas {
    /// riadky CTB pásu
    pub ra: usize,
    pub rb: usize,
    /// vzorky (roviny s `y0` = začiatok okraja, `vyska` = výška celej roviny)
    pub obraz: Obraz,
    /// mapy filtrov a dekódovania po blokoch 4 × 4 (`mapy.y4_0` = riadok okraja); po blokoch 4×4: CtDepth,
    /// cu_skip_flag, IntraPredModeY, pcm_flag (pohyb PU je v `mapy.pohyb`)
    pub mapy: MapyFiltra,
    pub hlbka: Vec<u8>,
    pub skip: Vec<bool>,
    pub rezim_y: Vec<u8>,
    pub pcm: Vec<bool>,
    /// údaje CTB riadkov `ctb0 … rb − 1` (`ctb0` = `ra − 1` s okrajom): SliceAddrRs (u32::MAX = ešte
    /// nedekódovaný), index rezu a parametre SAO; index CTB (raster) i je `i − ctb_i0()`
    pub ctb0: usize,
    pub sirka_ctb: usize,
    pub log2_ctb: u32,
    pub adresa_rezu: Vec<u32>,
    pub ctb_rez: Vec<u16>,
    pub sao: Vec<SaoCtb>,
    /// pohyb pre TMVP riadkov CTB pásu (mriežka 16 × 16)
    pub kol: PoleKol,
}

impl Pas {
    /// Index údajov CTB (raster `rs`) v poliach pásu.
    #[inline(always)]
    pub fn ctb_i(&self, rs: usize) -> usize {
        rs - self.ctb_i0()
    }

    /// Raster index prvého uloženého CTB.
    #[inline(always)]
    pub fn ctb_i0(&self) -> usize {
        self.ctb0 * self.sirka_ctb
    }

    /// Prázdny pás (pamäť sa pridelí v [`Pas::priprav`]).
    pub(super) fn prazdny(g: &Geometria) -> Pas {
        let mut mapy = MapyFiltra::nove(0, 0);
        (mapy.sirka4, mapy.vyska4) = (g.sirka.div_ceil(4), g.vyska.div_ceil(4));
        Pas {
            ra: 0,
            rb: 0,
            obraz: Obraz::prazdny(),
            mapy,
            hlbka: Vec::new(),
            skip: Vec::new(),
            rezim_y: Vec::new(),
            pcm: Vec::new(),
            ctb0: 0,
            sirka_ctb: g.sirka_ctb,
            log2_ctb: g.log2_ctb,
            adresa_rezu: Vec::new(),
            ctb_rez: Vec::new(),
            sao: Vec::new(),
            kol: PoleKol { sirka16: 0, vyska16: 0, y16_0: 0, bloky: Vec::new(), poc: 0 },
        }
    }

    /// Pripraví pás pre riadky CTB `ra … rb − 1` obrazu `g` (pamäť sa použije znova, ak stačí): roviny a mapy
    /// s okrajom (ak `ra` > 0), vynulované mapy, ktoré dekódovanie nevyplní celé (hrany, nenulové koeficienty).
    /// S `rb` = `ra` je to len okraj (odovzdávanie medzi súbežnými riadkami CTB).
    pub(super) fn priprav(&mut self, g: &Geometria, ra: usize, rb: usize, (hlbka, hlbka_farby): (u32, u32)) {
        let ctb = 1usize << g.log2_ctb;
        (self.ra, self.rb, self.log2_ctb, self.sirka_ctb) = (ra, rb, g.log2_ctb, g.sirka_ctb);
        let okraj = if ra > 0 { 4 } else { 0 };
        let roviny =
            [(g.sirka, g.vyska, 1usize), (g.sirka / 2, g.vyska / 2, 2), (g.sirka / 2, g.vyska / 2, 2)];
        for (r, (sirka, vyska, delenie)) in self.obraz.roviny.iter_mut().zip(roviny) {
            let y0 = (ra * ctb - okraj) / delenie;
            let y1 = (rb * ctb / delenie).min(vyska);
            let krok = Rovina::nova(sirka, 0, 0).krok;
            (r.sirka, r.vyska, r.krok, r.y0) = (sirka, vyska, krok, y0);
            let n = krok * (y1 - y0);
            // pamäť pásu zverejneného bez kópie (predvolené) prešla do obrazu – nová zo zásoby uvoľnených obrazov
            if r.data.capacity() < n
                && r.data.is_empty()
                && let Some(v) = super::obraz::pamat_zo_zasoby(n)
            {
                r.data = v;
            }
            r.data.resize(n, 0);
        }
        (self.obraz.bitova_hlbka, self.obraz.bitova_hlbka_farby) = (hlbka, hlbka_farby);
        let m = &mut self.mapy;
        (m.sirka4, m.vyska4) = (g.sirka.div_ceil(4), g.vyska.div_ceil(4));
        m.y4_0 = (ra * ctb - okraj) / 4;
        let n = m.sirka4 * ((rb * ctb / 4).min(m.vyska4) - m.y4_0);
        m.hrana_v.clear();
        m.hrana_v.resize(n, 0);
        m.hrana_h.clear();
        m.hrana_h.resize(n, 0);
        m.nenulove.clear();
        m.nenulove.resize(n, false);
        m.intra.resize(n, false);
        m.pohyb.resize(n, PohybPu::ZIADNY);
        m.qp.resize(n, 0);
        m.bez_filtra.resize(n, false);
        self.hlbka.resize(n, 0);
        self.skip.resize(n, false);
        self.rezim_y.resize(n, 1);
        self.pcm.resize(n, false);
        (self.ctb0, self.sirka_ctb) = (ra.saturating_sub(1), g.sirka_ctb);
        let n_ctb = g.sirka_ctb * (rb - self.ctb0);
        self.adresa_rezu.clear();
        self.adresa_rezu.resize(n_ctb, u32::MAX);
        self.ctb_rez.clear();
        self.ctb_rez.resize(n_ctb, 0);
        self.sao.clear();
        self.sao.resize(n_ctb, SaoCtb::default());
        let k = &mut self.kol;
        (k.sirka16, k.vyska16) = (g.sirka.div_ceil(16), g.vyska.div_ceil(16));
        k.y16_0 = ra * ctb / 16;
        k.bloky.clear();
        k.bloky.resize(k.sirka16 * ((rb * ctb).div_ceil(16).min(k.vyska16) - k.y16_0), PohybKol::default());
    }

    /// Okraj pásu (riadky nad `ra`·CTB) v stĺpcoch CTB `stlpce` skopíruje zo spodku pásu `horny` (riadok CTB
    /// `ra` − 1, alebo iný okraj toho istého riadka) – vzorky ešte pred odblokovaním (úsek pásu `horny` ich nemení)
    /// a všetky mapy blokov 4 × 4 nad pásom.
    pub(super) fn okraj_z(&mut self, horny: &Pas, stlpce: std::ops::Range<usize>) {
        let cely = stlpce.start == 0 && stlpce.end >= self.sirka_ctb;
        for (c, (r, h)) in self.obraz.roviny.iter_mut().zip(&horny.obraz.roviny).enumerate() {
            let y1 = h.y0 + h.data.len() / h.krok;
            if cely {
                let n = r.i(0, y1) - r.i(0, r.y0);
                let z = h.i(0, r.y0);
                r.data[..n].copy_from_slice(&h.data[z..z + n]);
                continue;
            }
            let posun = self.log2_ctb - u32::from(c > 0);
            let x0 = (stlpce.start << posun).min(r.sirka);
            let x1 = (stlpce.end << posun).min(r.sirka);
            for y in r.y0..y1 {
                let (a, b) = (r.i(x0, y), h.i(x0, y));
                r.data[a..a + x1 - x0].copy_from_slice(&h.data[b..b + x1 - x0]);
            }
        }
        let (m, hm) = (&mut self.mapy, &horny.mapy);
        let (x0, x1) = if cely {
            (0, m.sirka4)
        } else {
            let posun = self.log2_ctb - 2;
            ((stlpce.start << posun).min(m.sirka4), (stlpce.end << posun).min(m.sirka4))
        };
        let d = m.riadok4(m.y4_0) + x0..m.riadok4(m.y4_0) + x1;
        let z = hm.riadok4(m.y4_0) + x0..hm.riadok4(m.y4_0) + x1;
        m.hrana_v[d.clone()].copy_from_slice(&hm.hrana_v[z.clone()]);
        m.hrana_h[d.clone()].copy_from_slice(&hm.hrana_h[z.clone()]);
        m.intra[d.clone()].copy_from_slice(&hm.intra[z.clone()]);
        m.nenulove[d.clone()].copy_from_slice(&hm.nenulove[z.clone()]);
        m.pohyb[d.clone()].copy_from_slice(&hm.pohyb[z.clone()]);
        m.qp[d.clone()].copy_from_slice(&hm.qp[z.clone()]);
        m.bez_filtra[d.clone()].copy_from_slice(&hm.bez_filtra[z.clone()]);
        self.hlbka[d.clone()].copy_from_slice(&horny.hlbka[z.clone()]);
        self.skip[d.clone()].copy_from_slice(&horny.skip[z.clone()]);
        self.rezim_y[d.clone()].copy_from_slice(&horny.rezim_y[z.clone()]);
        self.pcm[d].copy_from_slice(&horny.pcm[z]);
        // údaje CTB riadka nad (okraj = prvý uložený riadok CTB)
        let s = self.sirka_ctb;
        let (x0, x1) = (stlpce.start.min(s), stlpce.end.min(s));
        let z = horny.ctb_i(self.ctb0 * s);
        self.adresa_rezu[x0..x1].copy_from_slice(&horny.adresa_rezu[z + x0..z + x1]);
        self.ctb_rez[x0..x1].copy_from_slice(&horny.ctb_rez[z + x0..z + x1]);
        self.sao[x0..x1].copy_from_slice(&horny.sao[z + x0..z + x1]);
    }
}

/// Stav dekódovania riadka CTB (aj segmentu rezu): aktuálny pás a to, čo sa prenáša medzi CTB. Pri súbežných
/// riadkoch má každé vlákno svoj; sekvenčne jeden na obraz vedľa [`StavObrazu`].
#[derive(Debug, Clone)]
pub struct StavRezu {
    /// pás, ktorý sa práve dekóduje (riadok CTB, pri dlaždiciach celý obraz)
    pub pas: Pas,
    pub poc: i32,
    /// kontexty uložené po 2. CTB riadka (WPP) a na konci segmentu (závislé segmenty)
    pub ulozene_wpp: Option<Kontexty>,
    pub ulozene_ds: Option<Kontexty>,
    /// QpY poslednej kódovacej jednotky (qPY_PREV pre ďalšiu skupinu kvantovania)
    pub qp_posledny: i32,
}

impl StavRezu {
    /// Stav rezu s pásom `pas` pre obraz s POC `poc`.
    pub fn novy(pas: Pas, poc: i32) -> StavRezu {
        StavRezu { pas, poc, ulozene_wpp: None, ulozene_ds: None, qp_posledny: 26 }
    }
}

/// Čo sa robí pred a po CTB okrem dekódovania: sekvenčne prechod medzi pásmi a filtre ([`StavObrazu`]),
/// pri súbežných riadkoch čakanie na riadok nad a odovzdanie okraja.
pub trait Koordinator {
    /// Pred CTB (`cx`, `cy`) – aj pred začiatkom podprúdu; chyba = dekódovanie sa preruší.
    fn pred_ctb(&mut self, s: &mut StavRezu, cx: usize, cy: usize) -> Vysledok<()>;
    /// CTB (`cx`, `cy`) je zrekonštruovaný.
    fn po_ctb(&mut self, s: &mut StavRezu, cx: usize, cy: usize);
    /// Riadok CTB `cy` je celý (len [`DekoderRezu::dekoduj_riadok`]).
    fn koniec_riadka(&mut self, _s: &mut StavRezu, _cy: usize) {}
}

/// Stav rozpracovaného obrazu (sekvenčné dekódovanie: pásy, filtre a zverejnenie po riadkoch CTB).
#[derive(Debug, Clone)]
pub struct StavObrazu {
    pub info: InfoObrazu,
    /// parametre SAO všetkých CTB (zbierajú sa z pásov pri odblokovaní riadka)
    pub sao: Vec<SaoCtb>,
    pub poc: i32,
    /// stav rezu na ďalšie použitie (počas dekódovania obrazu je mimo, `vezmi_rez`)
    rez: Option<StavRezu>,
    /// pásy okrajov na odovzdávanie medzi súbežnými riadkami CTB (na ďalšie použitie)
    pub okraje: Vec<Pas>,
    /// zverejňovaný obraz a postup: rekonštruované, odblokované a zverejnené riadky CTB, zverejnený pohyb
    pub ciel: Option<Arc<DekodovanyObraz>>,
    /// dekódovaných CTB v každom riadku CTB a počet úvodných celých riadkov (aj s dlaždicami – riadok je celý,
    /// keď ho dokončí posledný stĺpec dlaždíc)
    hotove_v_riadku: Vec<u16>,
    celych_riadkov: usize,
    odblokovanych: usize,
    zverejnenych: usize,
    pohyb_zverejnenych: usize,
    /// pásy po riadkoch CTB (bez dlaždíc), inak jeden pás na celý obraz
    po_riadkoch: bool,
    /// filtre po CTB (pokus v2, len po riadkoch): odblokovanie a SAO hneď po CTB, nie po celom riadku CTB
    po_ctb: bool,
    /// pri filtroch po CTB SAO po celých riadkoch ako bez nich (pokus v3 – len odblokovanie po CTB)
    sao_po_riadkoch: bool,
    /// SAO po riadkoch priamo v pracovnom páse a zverejnenie pásu bez kópie (predvolené v0 od 5. 12., s
    /// `sao_po_riadkoch`)
    sao_v_pase: bool,
    /// riadky pred SAO (nad a aktuálny) pre SAO v páse
    vyrovnavac_sao: [Vec<Vzorka>; 2],
    /// ďalší krok filtrov po CTB: (riadok CTB, CTB v riadku)
    filter: (usize, usize),
    /// výstup SAO rozpracovaných riadkov CTB (index = riadok CTB); zverejní sa po spodnom pruhu
    vystupy: Vec<Option<[Vec<Vzorka>; 3]>>,
    /// hotové pásy riadkov CTB pred zverejnením (index = riadok CTB) a voľné pásy na ďalšie použitie
    hotove: Vec<Option<Pas>>,
    zasoba: Vec<Pas>,
    /// zrušenie rozpracovaného obrazu (reset dekodéra pri posune, koniec prehrávania): ďalší CTB vráti chybu
    pub zrusene: Option<Arc<AtomicBool>>,
    /// geometria obrazu – zdieľaná (MinTbAddrZs má pri 1080p ≈ 0,5 MB; kópia pre každý obraz stála 0,5 MB
    /// zápisov a novú alokáciu)
    geometria: Arc<Geometria>,
    hlbky: (u32, u32),
}

impl StavObrazu {
    /// Pripraví stav na nový obraz s rovnakými rozmermi a CTB bez novej alokácie: vymažú sa len mapy, ktoré
    /// dekódovanie nevyplní celé (hrany, nenulové koeficienty, pohyb pre TMVP, rezy CTB, SAO). Vráti `false`, ak
    /// sa rozmery líšia (treba nový stav).
    pub fn obnov(&mut self, ga: &Arc<Geometria>, poc: i32) -> bool {
        let g = &**ga;
        let n_ctb = g.sirka_ctb * g.vyska_ctb;
        if self.info.sirka != g.sirka || self.info.vyska != g.vyska || self.sao.len() != n_ctb {
            return false;
        }
        self.sao.fill(SaoCtb::default());
        self.info.log2_ctb = g.log2_ctb;
        self.info.sirka_ctb = g.sirka_ctb;
        self.info.vyska_ctb = g.vyska_ctb;
        self.info.ctb_dlazdica.clone_from(&g.dlazdica_rs);
        self.info.ctb_ts.clone_from(&g.rs_na_ts);
        self.info.rezy.clear();
        self.poc = poc;
        self.ciel = None;
        self.hotove_v_riadku.clear();
        self.hotove_v_riadku.resize(g.vyska_ctb, 0);
        (self.celych_riadkov, self.odblokovanych, self.zverejnenych, self.pohyb_zverejnenych) = (0, 0, 0, 0);
        self.filter = (0, 0);
        self.vystupy.clear();
        self.vystupy.resize_with(g.vyska_ctb, || None);
        // rez CTB sa pri filtroch po CTB číta aj pre susedov, ktorí ešte nie sú (dostupnosť SAO) – nie zo starého
        // obrazu (index mimo zoznamu rezov)
        self.info.ctb_rez.fill(0);
        for p in self.hotove.iter_mut().filter_map(Option::take) {
            self.zasoba.push(p);
        }
        self.hotove.resize_with(g.vyska_ctb, || None);
        if !Arc::ptr_eq(&self.geometria, ga) {
            self.geometria = Arc::clone(ga);
        }
        true
    }

    pub fn novy(ga: &Arc<Geometria>, poc: i32) -> StavObrazu {
        let g = &**ga;
        let n_ctb = g.sirka_ctb * g.vyska_ctb;
        StavObrazu {
            info: InfoObrazu {
                sirka: g.sirka,
                vyska: g.vyska,
                log2_ctb: g.log2_ctb,
                sirka_ctb: g.sirka_ctb,
                vyska_ctb: g.vyska_ctb,
                ctb_rez: vec![0; n_ctb],
                ctb_dlazdica: g.dlazdica_rs.clone(),
                ctb_ts: g.rs_na_ts.clone(),
                bitova_hlbka: 8,
                ..Default::default()
            },
            sao: vec![SaoCtb::default(); n_ctb],
            poc,
            rez: Some(StavRezu::novy(Pas::prazdny(g), poc)),
            okraje: Vec::new(),
            ciel: None,
            hotove_v_riadku: vec![0; g.vyska_ctb],
            celych_riadkov: 0,
            po_ctb: false,
            sao_po_riadkoch: false,
            sao_v_pase: false,
            vyrovnavac_sao: [Vec::new(), Vec::new()],
            filter: (0, 0),
            vystupy: vec![None; g.vyska_ctb],
            odblokovanych: 0,
            zverejnenych: 0,
            pohyb_zverejnenych: 0,
            po_riadkoch: false,
            hotove: (0..g.vyska_ctb).map(|_| None).collect(),
            zasoba: Vec::new(),
            geometria: Arc::clone(ga),
            zrusene: None,
            hlbky: (8, 8),
        }
    }

    /// Začiatok dekódovania obrazu s bitovými hĺbkami `hlbky`: pás prvého riadka CTB (`po_riadkoch`, obraz bez
    /// dlaždíc), inak jeden pás na celý obraz.
    /// `po_ctb`: filtre po CTB (pokus v2), `sao_po_riadkoch`: z nich len odblokovanie, SAO po riadkoch (pokus v3),
    /// `sao_v_pase`: SAO v páse a zverejnenie pásu bez kópie (predvolené v0, len s oboma predošlými).
    pub fn zacni(
        &mut self,
        po_riadkoch: bool,
        hlbky: (u32, u32),
        po_ctb: bool,
        sao_po_riadkoch: bool,
        sao_v_pase: bool,
    ) {
        (self.po_riadkoch, self.hlbky, self.po_ctb) = (po_riadkoch, hlbky, po_ctb && po_riadkoch);
        self.sao_po_riadkoch = sao_po_riadkoch;
        self.sao_v_pase = sao_v_pase && sao_po_riadkoch && self.po_ctb;
    }

    /// Stav rezu na dekódovanie obrazu (s pásom prvého riadka CTB alebo celého obrazu); po obraze ho vráti
    /// [`StavObrazu::dokonci`].
    pub fn vezmi_rez(&mut self) -> StavRezu {
        let g = &self.geometria;
        let mut s = self.rez.take().unwrap_or_else(|| StavRezu::novy(Pas::prazdny(g), self.poc));
        (s.poc, s.ulozene_wpp, s.ulozene_ds, s.qp_posledny) = (self.poc, None, None, 26);
        let rb = if self.po_riadkoch { 1 } else { self.info.vyska_ctb };
        s.pas.priprav(g, 0, rb, self.hlbky);
        s.pas.kol.poc = self.poc;
        s
    }

    /// Pás s riadkom CTB `r` (aktuálny alebo hotový; po chybe v toku nemusí byť).
    fn pas_riadka<'x>(&'x self, akt: Option<&'x Pas>, r: usize) -> Option<&'x Pas> {
        match akt {
            Some(p) if !self.po_riadkoch || r == p.ra => Some(p),
            _ => self.hotove.get(r)?.as_ref(),
        }
    }

    /// Pred CTB v riadku `r`: ak sa dekódujú pásy po riadkoch a aktuálny pás je iného riadka, ide medzi hotové
    /// a nový pás riadka `r` dostane okraj z pásu riadka `r − 1` (ak je – po chybe v toku môže chýbať).
    pub fn na_riadok(&mut self, s: &mut StavRezu, r: usize) {
        if !self.po_riadkoch || r == s.pas.ra || r >= self.info.vyska_ctb {
            return;
        }
        // prepnutie pásu (príprava, okraj) nie je CABAC – v rozpise „ostatne“
        let _m = etapy::meraj(Etapa::Ostatne);
        let mut novy = self.zasoba.pop().unwrap_or_else(|| Pas::prazdny(&self.geometria));
        novy.priprav(&self.geometria, r, r + 1, self.hlbky);
        novy.kol.poc = self.poc;
        let stary = std::mem::replace(&mut s.pas, novy);
        let ra = stary.ra;
        self.hotove[ra] = Some(stary);
        if let Some(horny) = r.checked_sub(1).and_then(|h| self.hotove[h].as_ref()) {
            s.pas.okraj_z(horny, 0..self.info.sirka_ctb);
        }
    }

    /// CTB v riadku `ry` je zrekonštruovaný. Keď je celých prvých `n` riadkov CTB, zverejní sa pohyb týchto
    /// riadkov, odblokujú sa úseky do `n − 1` a po SAO sa zverejnia riadky CTB do `n − 2` – obraz zaostáva za
    /// rekonštrukciou len o jeden riadok CTB (pozri [`StavObrazu::posun`]).
    pub fn ctb_hotovy(&mut self, s: &mut StavRezu, rx: usize, ry: usize) {
        if self.po_ctb {
            self.filtruj_po(Some(&mut s.pas), rx, ry);
            return;
        }
        let Some(h) = self.hotove_v_riadku.get_mut(ry) else { return };
        *h = h.saturating_add(1);
        let sirka = self.info.sirka_ctb;
        let n0 = self.celych_riadkov;
        while self.hotove_v_riadku.get(self.celych_riadkov).is_some_and(|&h| usize::from(h) >= sirka) {
            self.celych_riadkov += 1;
        }
        if self.celych_riadkov > n0 {
            self.posun(Some(&mut s.pas), self.celych_riadkov, false);
        }
    }

    /// Súbežné riadky CTB: pás riadka `r` je celý dekódovaný – filtre a zverejnenie, kam sa dá. Uvoľnené pásy sú
    /// v [`StavObrazu::zasoba`].
    pub fn pas_hotovy(&mut self, r: usize, pas: Pas) {
        let Some(h) = self.hotove_v_riadku.get_mut(r) else { return };
        *h = u16::MAX;
        self.hotove[r] = Some(pas);
        let n0 = self.celych_riadkov;
        while self.hotove_v_riadku.get(self.celych_riadkov).is_some_and(|&h| h == u16::MAX) {
            self.celych_riadkov += 1;
        }
        if self.celych_riadkov > n0 {
            self.posun(None, self.celych_riadkov, false);
        }
    }

    /// Súbežné riadky CTB: koniec obrazu (všetky pásy sú odovzdané alebo po chybe chýbajú).
    pub fn dokonci_po_riadkoch(&mut self) {
        let n = self.info.vyska_ctb;
        self.posun(None, n, true);
        for p in self.hotove.iter_mut().filter_map(Option::take) {
            self.zasoba.push(p);
        }
    }

    /// Uvoľnené pásy na ďalšie použitie.
    pub fn zasoba(&mut self) -> &mut Vec<Pas> {
        &mut self.zasoba
    }

    /// Koniec obrazu: filtre a zverejnenie všetkých zostávajúcich riadkov CTB; stav rezu sa vráti na ďalšie
    /// použitie.
    pub fn dokonci(&mut self, mut s: StavRezu) {
        let n = self.info.vyska_ctb;
        if self.po_ctb {
            let w = self.info.sirka_ctb;
            self.filtruj_po(Some(&mut s.pas), w - 1, n - 1);
        } else {
            self.posun(Some(&mut s.pas), n, true);
        }
        for p in self.hotove.iter_mut().filter_map(Option::take) {
            self.zasoba.push(p);
        }
        self.rez = Some(s);
    }

    /// Filtre po CTB až po CTB (`cx`, `cy`) vrátane – pri dekódovaní v poradí práve jeden krok, po chybe v toku
    /// (vynechané CTB) dobehne aj vynechané.
    ///
    /// Krok CTB k riadka r (úsek odblokovania r = riadky r·CTB − 4 … (r + 1)·CTB − 5, celý v páse r): zvislé hrany
    /// CTB k, vodorovné hrany stĺpcov CTB k − 1 (hrana na x = k·CTB mení 3 stĺpce CTB k − 1) a SAO CTB k − 2
    /// (susedný stĺpec (k − 1)·CTB už je odblokovaný): horný pruh riadka r a dolný pruh riadka r − 1 (jeho riadky
    /// pod (r)·CTB − 5 potrebovali úsek r). Vnútrosnímková predikcia ďalších CTB číta stĺpec k·CTB − 1 a riadok
    /// r·CTB − 1 od (k + 1)·CTB − 1 – ani jedno krok k ešte nezmenil.
    fn filtruj_po(&mut self, mut akt: Option<&mut Pas>, cx: usize, cy: usize) {
        let w = self.info.sirka_ctb;
        while self.filter.0 < self.info.vyska_ctb && self.filter <= (cy, cx) {
            let (r, k) = self.filter;
            self.krok_filtra(akt.as_deref_mut(), r, k);
            if k + 1 == w {
                self.koniec_riadka_filtra(akt.as_deref_mut(), r);
                self.filter = (r + 1, 0);
            } else {
                self.filter.1 = k + 1;
            }
        }
    }

    fn krok_filtra(&mut self, akt: Option<&mut Pas>, r: usize, k: usize) {
        let (ctb, w) = (1usize << self.info.log2_ctb, self.info.sirka_ctb);
        let c4 = ctb / 4;
        let posledny = r + 1 == self.info.vyska_ctb;
        let StavObrazu { info, sao, hotove, vystupy, hlbky, ciel, sao_po_riadkoch, .. } = self;
        let Some(ciel) = ciel.as_deref() else { return };
        let (pred, od_r) = hotove.split_at_mut(r);
        let Some(pas) = (match akt {
            Some(p) if p.ra == r => Some(p),
            _ => od_r.first_mut().and_then(Option::as_mut),
        }) else {
            return;
        };
        // údaje CTB pre filtre (rez CTB, SAO)
        let (z, d) = (pas.ctb_i(r * w + k), r * w + k);
        info.ctb_rez[d] = pas.ctb_rez[z];
        sao[d] = pas.sao[z];
        let y0 = (r * ctb).saturating_sub(4);
        let y1 = if posledny { info.vyska } else { (r + 1) * ctb - 4 };
        {
            let _m = etapy::meraj(Etapa::Odblokovanie);
            let vodorovne = if k > 0 { (k - 1) * c4..k * c4 } else { 0..0 };
            odblokovanie::odblokuj_stlpce(
                &mut pas.obraz,
                &pas.mapy,
                info,
                (y0, y1),
                k * c4..(k + 1) * c4,
                vodorovne,
            );
        }
        if k >= 2 && !*sao_po_riadkoch {
            let horny = pred.last().and_then(Option::as_ref);
            sao_stlpca(ciel, vystupy, info, sao, *hlbky, pas, horny, r, k - 2);
        }
    }

    fn koniec_riadka_filtra(&mut self, mut akt: Option<&mut Pas>, r: usize) {
        let (ctb, w) = (1usize << self.info.log2_ctb, self.info.sirka_ctb);
        let posledny = r + 1 == self.info.vyska_ctb;
        let sao_po_ctb = !self.sao_po_riadkoch;
        {
            let StavObrazu { info, sao, hotove, vystupy, hlbky, ciel, .. } = self;
            let Some(ciel) = ciel.as_deref() else { return };
            let (pred, od_r) = hotove.split_at_mut(r);
            let horny = pred.last().and_then(Option::as_ref);
            let pas = match akt.as_deref_mut() {
                Some(p) if p.ra == r => Some(p),
                _ => od_r.first_mut().and_then(Option::as_mut),
            };
            if let Some(pas) = pas {
                let y0 = (r * ctb).saturating_sub(4);
                let y1 = if posledny { info.vyska } else { (r + 1) * ctb - 4 };
                {
                    let _m = etapy::meraj(Etapa::Odblokovanie);
                    let x4 = (w - 1) * (ctb / 4)..usize::MAX;
                    odblokovanie::odblokuj_stlpce(&mut pas.obraz, &pas.mapy, info, (y0, y1), 0..0, x4);
                }
                for rx in w.saturating_sub(2)..w {
                    if sao_po_ctb {
                        sao_stlpca(ciel, vystupy, info, sao, *hlbky, pas, horny, r, rx);
                    }
                }
                let _m = etapy::meraj(Etapa::Zverejnenie);
                ciel.kol.zverejni_z(r, &pas.kol);
            } else if let Some(horny) = horny
                && sao_po_ctb
            {
                // riadok r chýba (chyba v toku): spodný pruh riadka r − 1 len kópiou
                for rx in 0..w {
                    sao_pruhu(
                        ciel,
                        vystupy,
                        info,
                        sao,
                        *hlbky,
                        [horny; 2],
                        r - 1,
                        rx,
                        sao::Pruh::Dolny,
                        true,
                    );
                }
            }
        }
        self.pohyb_zverejnenych = r + 1;
        self.odblokovanych = r + 1;
        // riadok r − 1 je celý (aj dolný pruh), riadok r len ak je posledný
        let Some(ciel) = self.ciel.clone() else { return };
        for rz in r.saturating_sub(1)..if posledny { r + 1 } else { r } {
            if self.sao_v_pase {
                self.sao_v_pase_a_zverejni(akt.as_deref_mut(), &ciel, rz);
                self.zverejnenych = rz + 1;
                continue;
            }
            if !sao_po_ctb {
                // SAO celého riadka rz ako bez filtrov po CTB (pásy rz a rz + 1 sú odblokované)
                self.zverejni_riadok(akt.as_deref(), &ciel.obraz, rz);
                self.zverejnenych = rz + 1;
                continue;
            }
            let _m = etapy::meraj(Etapa::Zverejnenie);
            if let Some(vystup) = self.vystupy[rz].take() {
                for (i, d) in vystup.into_iter().enumerate() {
                    if rz < ciel.obraz.roviny[i].pocet_pasov() {
                        ciel.obraz.roviny[i].zverejni(rz, d.into_boxed_slice());
                    }
                }
            }
            self.zverejnenych = rz + 1;
        }
        // pás riadka r − 1 už nikto nečíta
        if let Some(p) = r.checked_sub(1).and_then(|h| self.hotove[h].take()) {
            self.zasoba.push(p);
        }
    }

    /// Predvolené (v0, do 5. 12. pokus v4): SAO riadka `rz` priamo v jeho páse (z pásu `rz + 1` sa berú odblokované
    /// spodné riadky) a zverejnenie pamäte pásu bez kópie. Ak pás riadka pod chýba (chyba v toku), pás sa zverejní bez
    /// SAO.
    fn sao_v_pase_a_zverejni(&mut self, akt: Option<&mut Pas>, ciel: &DekodovanyObraz, rz: usize) {
        let ctb = 1usize << self.info.log2_ctb;
        let n = self.info.vyska_ctb;
        let StavObrazu { info, sao, hotove, hlbky, vyrovnavac_sao, .. } = self;
        let (pred, za) = hotove.split_at_mut(rz + 1);
        let (akt_rz, akt_pod) = match akt {
            Some(p) if p.ra == rz => (Some(p), None),
            Some(p) if p.ra == rz + 1 => (None, Some(p)),
            _ => (None, None),
        };
        let Some(pas) = akt_rz.or(pred[rz].as_mut()) else { return };
        let dolny: Option<&Pas> = match akt_pod {
            Some(p) => Some(&*p),
            None if rz + 1 < n => za.first().and_then(Option::as_ref),
            None => None,
        };
        if rz + 1 == n || dolny.is_some() {
            let Pas { obraz, mapy, .. } = &mut *pas;
            let _m = etapy::meraj(Etapa::Sao);
            let dolne = dolny.map(|d| &d.obraz.roviny);
            sao::sao_riadok_v_pase(&mut obraz.roviny, dolne, *hlbky, sao, mapy, info, rz, vyrovnavac_sao);
        }
        let _m = etapy::meraj(Etapa::Zverejnenie);
        for (c, rov) in pas.obraz.roviny.iter_mut().enumerate() {
            let rp = &ciel.obraz.roviny[c];
            if rz >= rp.pocet_pasov() || rov.data.is_empty() {
                continue;
            }
            let od = (rz * (ctb >> usize::from(c > 0)) - rov.y0) * rov.krok;
            rp.zverejni_z_pasu(rz, std::mem::take(&mut rov.data), od, rov.krok);
        }
    }

    fn posun(&mut self, mut akt: Option<&mut Pas>, n: usize, koniec: bool) {
        let Some(ciel) = self.ciel.clone() else { return };
        let vyska_ctb = self.info.vyska_ctb;
        let n = n.min(vyska_ctb);
        while self.pohyb_zverejnenych < n {
            let _m = etapy::meraj(Etapa::Zverejnenie);
            if let Some(p) = self.pas_riadka(akt.as_deref(), self.pohyb_zverejnenych) {
                ciel.kol.zverejni_z(self.pohyb_zverejnenych, &p.kol);
            }
            self.pohyb_zverejnenych += 1;
        }
        // Odblokovanie po úsekoch posunutých o 4 riadky hore: úsek u sú riadky u·CTB − 4 … (u + 1)·CTB − 5 (prvý
        // od 0, posledný po koniec obrazu) – celý v páse riadka u (`Pas`). Úsek u stačí rekonštrukcia riadka CTB
        // u – spodné 4 riadky vzoriek ostávajú nefiltrované, takže vnútrosnímková predikcia riadka u + 1 (číta
        // riadok (u + 1)·CTB − 1) ich vidí pred filtrom. Okno vodorovnej hrany (8k − 4 … 8k + 3) hranicu úsekov
        // nekríži, preto je výsledok rovnaký ako pre celý obraz (odblokuj_pas).
        let ctb = 1usize << self.info.log2_ctb;
        let odblokovat = if koniec { vyska_ctb } else { n };
        while self.odblokovanych < odblokovat {
            let u = self.odblokovanych;
            let y0 = (u * ctb).saturating_sub(4);
            let y1 = if u + 1 == vyska_ctb { self.info.vyska } else { (u + 1) * ctb - 4 };
            let _m = etapy::meraj(Etapa::Odblokovanie);
            let pas = match akt.as_deref_mut() {
                Some(p) if !self.po_riadkoch || u == p.ra => Some(p),
                _ => self.hotove.get_mut(u).and_then(Option::as_mut),
            };
            if let Some(p) = pas {
                // údaje CTB riadka u pre filtre (rez CTB, SAO)
                let s = self.info.sirka_ctb;
                let (z, d) = (p.ctb_i(u * s), u * s);
                self.info.ctb_rez[d..d + s].copy_from_slice(&p.ctb_rez[z..z + s]);
                self.sao[d..d + s].copy_from_slice(&p.sao[z..z + s]);
                odblokovanie::odblokuj_pas(&mut p.obraz, &p.mapy, &self.info, y0, y1);
            }
            self.odblokovanych += 1;
        }
        // SAO riadka CTB r číta odblokované vzorky o riadok nad ním a pod ním: treba úseky do r + 1
        // (teda rekonštrukciu riadka CTB r + 1)
        let zverejnit = if koniec { vyska_ctb } else { self.odblokovanych.saturating_sub(1) };
        while self.zverejnenych < zverejnit {
            let r = self.zverejnenych;
            self.zverejni_riadok(akt.as_deref(), &ciel.obraz, r);
            self.zverejnenych += 1;
            // pás riadka r už nikto nečíta (SAO riadka r − 1 je hotové)
            if self.po_riadkoch
                && akt.as_deref().is_none_or(|p| r != p.ra)
                && let Some(p) = self.hotove[r].take()
            {
                self.zasoba.push(p);
            }
        }
    }

    /// SAO riadka CTB `r` priamo do nového pásu zverejňovaného obrazu (bez SAO len kópia odblokovaných vzoriek).
    /// Odblokované vzorky sú v páse riadka r a spodné 4 riadky (+ riadok pod) v okraji pásu riadka r + 1.
    fn zverejni_riadok(&self, akt: Option<&Pas>, ciel: &ObrazPasov, r: usize) {
        let s = self.info.sirka_ctb;
        let Some(pas_r) = self.pas_riadka(akt, r) else { return };
        let dolny = if r + 1 < self.info.vyska_ctb { self.pas_riadka(akt, r + 1) } else { Some(pas_r) };
        let vstup: [DvaPasy<'_>; 3] = std::array::from_fn(|c| DvaPasy {
            horny: &pas_r.obraz.roviny[c],
            dolny: &dolny.unwrap_or(pas_r).obraz.roviny[c],
        });
        if dolny.is_none() || !self.sao[r * s..(r + 1) * s].iter().any(|p| p.typ != [0; 3]) {
            // bez SAO (alebo po chybe v toku bez pásu pod: riadky len z pásu r)
            let _m = etapy::meraj(Etapa::Zverejnenie);
            for (c, v) in vstup.into_iter().enumerate() {
                ciel.zverejni_z(c, r, v);
            }
            return;
        }
        let pas = |rp: &RovinaPasov| {
            if r < rp.pocet_pasov() { vec![0; rp.riadky_pasu(r).len() * rp.sirka] } else { Vec::new() }
        };
        // nový vynulovaný pás zverejňovaného obrazu (aj zahriatie pamäte pre zápis SAO) – „zverejnenie“
        let m = etapy::meraj(Etapa::Zverejnenie);
        let [mut a, mut b, mut c] = [pas(&ciel.roviny[0]), pas(&ciel.roviny[1]), pas(&ciel.roviny[2])];
        drop(m);
        {
            let ciel_sao =
                |data, rp: &RovinaPasov| CielSao { data, krok: rp.sirka, od_riadka: r * rp.vyska_pasu };
            let mut ciele = [
                ciel_sao(&mut a[..], &ciel.roviny[0]),
                ciel_sao(&mut b[..], &ciel.roviny[1]),
                ciel_sao(&mut c[..], &ciel.roviny[2]),
            ];
            let _m = etapy::meraj(Etapa::Sao);
            sao::sao_riadok(&vstup, self.hlbky, &mut ciele, &self.sao, &pas_r.mapy, &self.info, r);
        }
        for (i, d) in [a, b, c].into_iter().enumerate() {
            if r < ciel.roviny[i].pocet_pasov() {
                ciel.roviny[i].zverejni(r, d.into_boxed_slice());
            }
        }
    }
}

/// SAO stĺpca CTB `rx` pri filtroch po CTB v riadku `r`: horný pruh riadka r (posledný riadok obrazu celý) z pásu
/// r a dolný pruh riadka r − 1 z pásov r − 1 a r.
#[allow(clippy::too_many_arguments)]
fn sao_stlpca(
    ciel: &DekodovanyObraz,
    vystupy: &mut [Option<[Vec<Vzorka>; 3]>],
    info: &InfoObrazu,
    sao: &[SaoCtb],
    hlbky: (u32, u32),
    pas: &Pas,
    horny: Option<&Pas>,
    r: usize,
    rx: usize,
) {
    let pruh = if r + 1 == info.vyska_ctb { sao::Pruh::Cely } else { sao::Pruh::Horny };
    sao_pruhu(ciel, vystupy, info, sao, hlbky, [pas; 2], r, rx, pruh, false);
    if let Some(horny) = horny {
        sao_pruhu(ciel, vystupy, info, sao, hlbky, [horny, pas], r - 1, rx, sao::Pruh::Dolny, false);
    }
}

/// SAO pruhu CTB (`rx`, `ry`) do výstupu riadka `ry` (vytvorí ho pri prvom zápise); `pasy` = pás riadka `ry` a pás
/// s riadkami pod ním.
#[allow(clippy::too_many_arguments)]
fn sao_pruhu(
    ciel: &DekodovanyObraz,
    vystupy: &mut [Option<[Vec<Vzorka>; 3]>],
    info: &InfoObrazu,
    sao: &[SaoCtb],
    hlbky: (u32, u32),
    [horny, dolny]: [&Pas; 2],
    ry: usize,
    rx: usize,
    pruh: sao::Pruh,
    kopia: bool,
) {
    let roviny = &ciel.obraz.roviny;
    let vystup = vystupy[ry].get_or_insert_with(|| {
        let _m = etapy::meraj(Etapa::Zverejnenie);
        std::array::from_fn(|c| {
            let rp = &roviny[c];
            if ry < rp.pocet_pasov() { vec![0; rp.riadky_pasu(ry).len() * rp.sirka] } else { Vec::new() }
        })
    });
    let [a, b, c] = vystup;
    let ciel_sao = |data, rp: &RovinaPasov| CielSao { data, krok: rp.sirka, od_riadka: ry * rp.vyska_pasu };
    let mut ciele = [
        ciel_sao(&mut a[..], &roviny[0]),
        ciel_sao(&mut b[..], &roviny[1]),
        ciel_sao(&mut c[..], &roviny[2]),
    ];
    let vstup: [DvaPasy<'_>; 3] =
        std::array::from_fn(|c| DvaPasy { horny: &horny.obraz.roviny[c], dolny: &dolny.obraz.roviny[c] });
    let _m = etapy::meraj(Etapa::Sao);
    sao::sao_ctb(&vstup, hlbky, &mut ciele, sao, &horny.mapy, info, (rx, ry), pruh, kopia);
}

impl Koordinator for StavObrazu {
    #[inline]
    fn pred_ctb(&mut self, s: &mut StavRezu, _cx: usize, cy: usize) -> Vysledok<()> {
        if self.zrusene.as_ref().is_some_and(|z| z.load(Ordering::Relaxed)) {
            return Err(Chyba::PoskodeneData(ZRUSENE.into()));
        }
        self.na_riadok(s, cy);
        Ok(())
    }

    #[inline]
    fn po_ctb(&mut self, s: &mut StavRezu, cx: usize, cy: usize) {
        self.ctb_hotovy(s, cx, cy);
    }
}

/// Text chyby zrušeného obrazu (nezapisuje sa do štatistiky).
pub const ZRUSENE: &str = "HEVC dekodér: obraz zrušený";

/// Referenčné obrazy rezu: RefPicList0/1 ako obrazy, ich POC a dlhodobosť.
#[derive(Debug, Clone, Default)]
pub struct ReferencieRezu {
    pub obrazy: [Vec<Arc<DekodovanyObraz>>; 2],
    pub poc: [Vec<i32>; 2],
    pub lt: [Vec<bool>; 2],
    /// číslo referenčného obrazu v rámci dekódovaného obrazu (rovnaké vo všetkých rezoch; mapa pohybu filtra)
    pub cislo: [Vec<u8>; 2],
}

/// Poradia prechodu (6.5.3–6.5.5): `[log2 veľkosti 0..=3][typ: 0 diagonálne, 1 vodorovne, 2 zvislo][i] → (x, y)`.
const fn prechody() -> [[[(u8, u8); 64]; 3]; 4] {
    let mut t = [[[(0u8, 0u8); 64]; 3]; 4];
    let mut l = 0;
    while l < 4 {
        let s = 1usize << l;
        // diagonálne nahor doprava
        let (mut i, mut x, mut y) = (0usize, 0i32, 0i32);
        while i < s * s {
            while y >= 0 {
                if (x as usize) < s && (y as usize) < s {
                    t[l][0][i] = (x as u8, y as u8);
                    i += 1;
                }
                y -= 1;
                x += 1;
            }
            y = x;
            x = 0;
        }
        let mut j = 0;
        while j < s * s {
            t[l][1][j] = ((j % s) as u8, (j / s) as u8);
            t[l][2][j] = ((j / s) as u8, (j % s) as u8);
            j += 1;
        }
        l += 1;
    }
    t
}
const PRECHOD: [[[(u8, u8); 64]; 3]; 4] = prechody();

/// ctxIdxMap pre sig_coeff_flag bloku 4×4 (9.3.4.2.5).
const MAPA_SIG_4X4: [u8; 16] = [0, 1, 4, 5, 2, 3, 4, 5, 6, 6, 8, 8, 7, 7, 8, 8];

/// ctxInc príznaku sig_coeff_flag (9.3.4.2.5, s posunom 27 pre farbu) vopred pre každý podblok:
/// `SIG_CTX[trieda][farba][prevCsbf][(xS, yS) ≠ (0, 0)][scanIdx][n]` – trieda 0 = blok 4 × 4, 1 = 8 × 8,
/// 2 = 16 × 16 a 32 × 32; `n` = poloha v podbloku v poradí prechodu 4 × 4. Odvodenie po vetvách sa robí raz
/// pri preklade, nie pri každom koeficiente (na Cortex-A53 so vetvením v poradí je to citeľné).
static SIG_CTX: TabulkaSig = tabulka_sig();

/// ctxInc pre 16 polôh podbloku podľa scanIdx a (xS, yS) ≠ (0, 0).
type SigPodblok = [[[u8; 16]; 3]; 2];
/// [trieda veľkosti][farba][prevCsbf] → [`SigPodblok`].
type TabulkaSig = [[[SigPodblok; 4]; 2]; 3];

const fn tabulka_sig() -> TabulkaSig {
    let mut t = [[[[[[0u8; 16]; 3]; 2]; 4]; 2]; 3];
    let mut trieda = 0;
    while trieda < 3 {
        let mut farba = 0;
        while farba < 2 {
            let mut pred = 0;
            while pred < 4 {
                let mut mimo = 0;
                while mimo < 2 {
                    let mut sken = 0;
                    while sken < 3 {
                        let mut np = 0;
                        while np < 16 {
                            let (xp, yp) = (PRECHOD[2][sken][np].0 as usize, PRECHOD[2][sken][np].1 as usize);
                            let s = if trieda == 0 {
                                MAPA_SIG_4X4[(yp << 2) + xp] as usize
                            } else if mimo == 0 && xp + yp == 0 {
                                0
                            } else {
                                let mut s = match pred {
                                    0 => {
                                        if xp + yp == 0 {
                                            2
                                        } else if xp + yp < 3 {
                                            1
                                        } else {
                                            0
                                        }
                                    }
                                    1 => {
                                        if yp == 0 {
                                            2
                                        } else if yp == 1 {
                                            1
                                        } else {
                                            0
                                        }
                                    }
                                    2 => {
                                        if xp == 0 {
                                            2
                                        } else if xp == 1 {
                                            1
                                        } else {
                                            0
                                        }
                                    }
                                    _ => 2,
                                };
                                if farba == 0 {
                                    if mimo == 1 {
                                        s += 3;
                                    }
                                    s += if trieda == 1 { if sken == 0 { 9 } else { 15 } } else { 21 };
                                } else {
                                    s += if trieda == 1 { 9 } else { 12 };
                                }
                                s
                            };
                            t[trieda][farba][pred][mimo][sken][np] =
                                (if farba == 0 { s } else { 27 + s }) as u8;
                            np += 1;
                        }
                        sken += 1;
                    }
                    mimo += 1;
                }
                pred += 1;
            }
            farba += 1;
        }
        trieda += 1;
    }
    t
}

/// QpC podľa qPi pre ChromaArrayType = 1 (tab. 8-10).
fn qp_farby(qpi: i32) -> i32 {
    const T: [i32; 14] = [29, 30, 31, 32, 33, 33, 34, 34, 35, 35, 36, 36, 37, 37];
    if qpi < 30 {
        qpi
    } else if qpi > 43 {
        qpi - 6
    } else {
        T[(qpi - 30) as usize]
    }
}

/// Údaje kódovacej jednotky potrebné v strome transformácií.
#[derive(Debug, Clone, Copy)]
struct Jednotka {
    intra: bool,
    rezim_c: u32,
    /// max_transform_hierarchy_depth + IntraSplitFlag
    max_hlbka: u32,
    intra_split: bool,
}

/// Dekodér jedného segmentu rezu.
#[allow(missing_debug_implementations)]
pub struct DekoderRezu<'a> {
    c: Cabac<'a>,
    kx: Kontexty,
    s: &'a mut StavRezu,
    k: &'a mut dyn Koordinator,
    g: &'a Geometria,
    sps: &'a Sps,
    pps: &'a Pps,
    h: &'a HlavickaRezu,
    refs: &'a ReferencieRezu,
    kol: Option<&'a PoleKolPasov>,
    faktory: Option<&'a FaktorySkalovania>,
    rez_index: u16,
    init_typ: usize,
    // kvantovanie
    qp_y: i32,
    qp_pred: i32,
    qp_delta: i32,
    qp_delta_kodovany: bool,
    log2_min_qg: u32,
    qp_bd: i32,
    // kódovacia jednotka
    obchadzanie: bool,
    koef: [i16; 1024],
    bez_spatnej: bool,
    /// začiatky podprúdov 1, 2, … v RBSP podľa vstupných bodov a počet začatých podprúdov (kontrola pred
    /// súbežnými riadkami CTB – každý riadok začne čítať na svojom vstupnom bode)
    podprudy: &'a [usize],
    podprud: usize,
    nesedi: Vec<String>,
}

impl<'a> DekoderRezu<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn novy(
        data: &'a [u8],
        s: &'a mut StavRezu,
        k: &'a mut dyn Koordinator,
        g: &'a Geometria,
        sps: &'a Sps,
        pps: &'a Pps,
        h: &'a HlavickaRezu,
        refs: &'a ReferencieRezu,
        kol: Option<&'a PoleKolPasov>,
        faktory: Option<&'a FaktorySkalovania>,
        rez_index: u16,
        podprudy: &'a [usize],
    ) -> DekoderRezu<'a> {
        let init_typ = match h.typ {
            TypRezu::I => 0,
            TypRezu::P => {
                if h.cabac_init {
                    2
                } else {
                    1
                }
            }
            TypRezu::B => {
                if h.cabac_init {
                    1
                } else {
                    2
                }
            }
        };
        let poc = s.poc;
        let bez_spatnej = refs.poc.iter().flatten().all(|&p| p <= poc);
        DekoderRezu {
            c: Cabac::novy(data, h.dlzka_rbsp),
            kx: Kontexty::nove(init_typ, h.qp),
            s,
            k,
            g,
            sps,
            pps,
            h,
            refs,
            kol,
            faktory,
            rez_index,
            init_typ,
            qp_y: h.qp,
            qp_pred: h.qp,
            qp_delta: 0,
            qp_delta_kodovany: false,
            log2_min_qg: sps.log2_ctb - pps.cu_qp_delta.unwrap_or(0),
            qp_bd: 6 * (sps.bity_jasu as i32 - 8),
            obchadzanie: false,
            koef: [0; 1024],
            bez_spatnej,
            podprudy,
            podprud: 0,
            nesedi: Vec::new(),
        }
    }

    /// Nezhody vstupných bodov so skutočným začiatkom podprúdu (dekódovanie pokračuje podľa skutočného).
    pub fn upozornenia(&mut self) -> Vec<String> {
        std::mem::take(&mut self.nesedi)
    }

    #[inline]
    fn bin(&mut self, ctx: usize) -> u32 {
        self.c.bin(&mut self.kx.0[ctx])
    }

    #[inline]
    fn i4(&self, x: usize, y: usize) -> usize {
        self.s.pas.mapy.index(x, y)
    }

    #[inline]
    fn dostupny(&self, xc: i32, yc: i32, xn: i32, yn: i32) -> bool {
        self.g.dostupny((&self.s.pas.adresa_rezu, self.s.pas.ctb_i0()), xc, yc, xn, yn)
    }

    /// Inicializácia kontextov na začiatku podprúdu (9.3.1, 9.3.2.?): dlaždica, riadok WPP, závislý segment.
    fn kontexty_podprudu(&mut self, rs: usize, prvy_v_segmente: bool) -> Vysledok<()> {
        // aktuálny CTB patrí rezu už pri určovaní dostupnosti horného pravého CTB
        self.k.pred_ctb(self.s, rs % self.g.sirka_ctb, rs / self.g.sirka_ctb)?;
        let i = self.s.pas.ctb_i(rs);
        self.s.pas.adresa_rezu[i] = self.h.adresa_rezu;
        let (x, y) = (rs % self.g.sirka_ctb, rs / self.g.sirka_ctb);
        let ctb = 1i32 << self.g.log2_ctb;
        let (x0, y0) = ((x as i32) << self.g.log2_ctb, (y as i32) << self.g.log2_ctb);
        let nove = Kontexty::nove(self.init_typ, self.h.qp);
        self.kx = if self.g.prvy_v_dlazdici(rs) {
            nove
        } else if self.pps.wpp && x == self.g.zaciatok_stlpca(x) {
            match self.s.ulozene_wpp {
                Some(u) if self.dostupny(x0, y0, x0 + ctb, y0 - ctb) => u,
                _ => nove,
            }
        } else if prvy_v_segmente && self.h.zavisly {
            self.s.ulozene_ds.unwrap_or(nove)
        } else {
            nove
        };
        Ok(())
    }

    /// Dekóduje riadok CTB `r` – súbežné riadky (WPP, bez dlaždíc, jeden segment rezu na celý obraz): riadok r
    /// začne čítať na svojom vstupnom bode (podprúd r), kontexty a okraj nad ním dodá koordinátor.
    pub fn dekoduj_riadok(&mut self, r: usize) -> Vysledok<()> {
        let _m = etapy::meraj(Etapa::Cabac);
        let g = self.g;
        let w = g.sirka_ctb;
        if r > 0 {
            let Some(&b) = self.podprudy.get(r - 1) else {
                return Err(chyba(format!("chýba vstupný bod podprúdu {r}, POC {}", self.s.poc)));
            };
            self.c.znova(b);
        }
        self.podprud = r;
        self.kontexty_podprudu(r * w, r == 0)?;
        self.s.qp_posledny = self.h.qp;
        for cx in 0..w {
            let rs = r * w + cx;
            self.k.pred_ctb(self.s, cx, r)?;
            let i = self.s.pas.ctb_i(rs);
            self.s.pas.adresa_rezu[i] = self.h.adresa_rezu;
            self.s.pas.ctb_rez[i] = self.rez_index;
            self.ctu(cx << g.log2_ctb, r << g.log2_ctb, rs)
                .map_err(|e| chyba(format!("CTB ({cx}, {r}), POC {}: {e}", self.s.poc)))?;
            let koniec = self.c.ukoncenie();
            if cx == 1 || w == 1 {
                self.s.ulozene_wpp = Some(self.kx);
            }
            if self.c.poskodeny() {
                return Err(chyba(format!(
                    "dáta rezu sa skončili predčasne (CTB {cx}, {r}; {})",
                    self.c.ladenie()
                )));
            }
            self.k.po_ctb(self.s, cx, r);
            let posledny = r + 1 == g.vyska_ctb && cx + 1 == w;
            if (koniec == 1) != posledny {
                return Err(chyba(format!(
                    "end_of_slice_segment_flag = {koniec} po CTB ({cx}, {r}), POC {} (súbežné riadky: jeden rez na obraz)",
                    self.s.poc
                )));
            }
        }
        if r + 1 < g.vyska_ctb && self.c.ukoncenie() != 1 {
            return Err(chyba(format!("end_of_subset_one_bit = 0 po riadku CTB {r}, POC {}", self.s.poc)));
        }
        self.k.koniec_riadka(self.s, r);
        Ok(())
    }

    /// Dekóduje všetky CTU segmentu rezu.
    pub fn dekoduj(&mut self) -> Vysledok<()> {
        let _m = etapy::meraj(Etapa::Cabac);
        let g = self.g;
        let n_ctb = g.sirka_ctb * g.vyska_ctb;
        let mut ts = g.rs_na_ts[self.h.adresa as usize] as usize;
        if !self.h.zavisly {
            self.s.qp_posledny = self.h.qp;
        }
        self.kontexty_podprudu(g.ts_na_rs[ts] as usize, true)?;
        if self.g.prvy_v_dlazdici(g.ts_na_rs[ts] as usize)
            || (self.pps.wpp && {
                let x = g.ts_na_rs[ts] as usize % g.sirka_ctb;
                x == g.zaciatok_stlpca(x)
            })
        {
            self.s.qp_posledny = self.h.qp;
        }
        loop {
            let rs = g.ts_na_rs[ts] as usize;
            let (cx, cy) = (rs % g.sirka_ctb, rs / g.sirka_ctb);
            self.k.pred_ctb(self.s, cx, cy)?;
            let i = self.s.pas.ctb_i(rs);
            self.s.pas.adresa_rezu[i] = self.h.adresa_rezu;
            self.s.pas.ctb_rez[i] = self.rez_index;
            self.ctu(cx << g.log2_ctb, cy << g.log2_ctb, rs)
                .map_err(|e| chyba(format!("CTB ({cx}, {cy}), POC {}: {e}", self.s.poc)))?;
            let koniec = self.c.ukoncenie();
            if self.pps.wpp {
                let od = cx - g.zaciatok_stlpca(cx);
                if od == 1 || (od == 0 && g.sirka_dlazdice(cx) == 1) {
                    self.s.ulozene_wpp = Some(self.kx);
                }
            }
            if self.c.poskodeny() {
                return Err(chyba(format!(
                    "dáta rezu sa skončili predčasne (CTB {cx}, {cy}; {})",
                    self.c.ladenie()
                )));
            }
            // po celom riadku CTB filtre a zverejnenie predošlých riadkov (iné vlákna na ne môžu čakať)
            self.k.po_ctb(self.s, cx, cy);
            if koniec == 1 {
                if self.pps.zavisle_rezy {
                    self.s.ulozene_ds = Some(self.kx);
                }
                return Ok(());
            }
            ts += 1;
            if ts >= n_ctb {
                return Err(chyba("rez pokračuje za posledný CTB"));
            }
            let rs2 = g.ts_na_rs[ts] as usize;
            let x2 = rs2 % g.sirka_ctb;
            let nova_dlazdica = self.pps.dlazdice.is_some() && g.dlazdica_rs[rs2] != g.dlazdica_rs[rs];
            let novy_riadok = self.pps.wpp && x2 == g.zaciatok_stlpca(x2);
            if nova_dlazdica || novy_riadok {
                if self.c.ukoncenie() != 1 {
                    return Err(chyba(format!(
                        "end_of_subset_one_bit = 0 po CTB ({cx}, {cy}), POC {}",
                        self.s.poc
                    )));
                }
                let b = self.c.bajt_po_ukonceni();
                self.podprud += 1;
                if let Some(&ocak) = self.podprudy.get(self.podprud - 1)
                    && ocak != b
                    && self.nesedi.is_empty()
                {
                    self.nesedi.push(
                        chyba(format!(
                            "vstupný bod podprúdu {} nesedí: {ocak} ≠ {b} (CTB {cx}, {cy}, POC {})",
                            self.podprud, self.s.poc
                        ))
                        .to_string(),
                    );
                }
                self.c.znova(b);
                self.kontexty_podprudu(rs2, false)?;
                self.s.qp_posledny = self.h.qp;
            }
        }
    }

    // -----------------------------------------------------------------------------------------------------
    // SAO (7.3.8.3)
    // -----------------------------------------------------------------------------------------------------

    fn sao(&mut self, rs: usize) {
        let g = self.g;
        let (rx, ry) = (rs % g.sirka_ctb, rs / g.sirka_ctb);
        let adr = self.h.adresa_rezu as usize;
        let mut zlucit = None;
        if rx > 0 {
            let vlavo = rs - 1;
            if rs > adr && g.dlazdica_rs[vlavo] == g.dlazdica_rs[rs] && self.bin(k::SAO_MERGE) == 1 {
                zlucit = Some(vlavo);
            }
        }
        if zlucit.is_none() && ry > 0 {
            let hore = rs - g.sirka_ctb;
            if hore >= adr && g.dlazdica_rs[hore] == g.dlazdica_rs[rs] && self.bin(k::SAO_MERGE) == 1 {
                zlucit = Some(hore);
            }
        }
        if let Some(z) = zlucit {
            let (i, j) = (self.s.pas.ctb_i(rs), self.s.pas.ctb_i(z));
            self.s.pas.sao[i] = self.s.pas.sao[j];
            return;
        }
        let mut p = SaoCtb::default();
        for c in 0..3 {
            if !((self.h.sao_jas && c == 0) || (self.h.sao_farba && c > 0)) {
                continue;
            }
            if c < 2 {
                p.typ[c] = if self.bin(k::SAO_TYPE) == 0 {
                    0
                } else if self.c.obchadzanie() == 0 {
                    1
                } else {
                    2
                };
            } else {
                p.typ[2] = p.typ[1];
            }
            if p.typ[c] == 0 {
                continue;
            }
            // cMax sao_offset_abs = (1 << (Min(bitDepth, 10) − 5)) − 1, bitDepth podľa zložky
            let max = (1u32 << (self.hlbka(c).min(10) - 5)) - 1;
            let mut abs = [0i16; 4];
            for a in abs.iter_mut() {
                let mut v = 0;
                while v < max && self.c.obchadzanie() == 1 {
                    v += 1;
                }
                *a = v as i16;
            }
            if p.typ[c] == 1 {
                for a in abs.iter_mut() {
                    if *a != 0 && self.c.obchadzanie() == 1 {
                        *a = -*a;
                    }
                }
                p.pasmo[c] = self.c.obchadzanie_n(5) as u8;
                p.posuny[c] = abs;
            } else {
                if c < 2 {
                    p.trieda[c] = self.c.obchadzanie_n(2) as u8;
                } else {
                    p.trieda[2] = p.trieda[1];
                }
                p.posuny[c] = [abs[0], abs[1], -abs[2], -abs[3]];
            }
        }
        let i = self.s.pas.ctb_i(rs);
        self.s.pas.sao[i] = p;
    }

    fn ctu(&mut self, x0: usize, y0: usize, rs: usize) -> Vysledok<()> {
        if self.h.sao_jas || self.h.sao_farba {
            self.sao(rs);
        }
        self.strom(x0, y0, self.g.log2_ctb, 0)
    }

    // -----------------------------------------------------------------------------------------------------
    // Strom kódovania a kódovacia jednotka (7.3.8.4, 7.3.8.5)
    // -----------------------------------------------------------------------------------------------------

    fn strom(&mut self, x0: usize, y0: usize, log2: u32, hlbka: u32) -> Vysledok<()> {
        let n = 1usize << log2;
        let split = if x0 + n <= self.g.sirka && y0 + n <= self.g.vyska && log2 > self.sps.log2_min_cb {
            let mut ctx = 0;
            if self.dostupny(x0 as i32, y0 as i32, x0 as i32 - 1, y0 as i32)
                && self.s.pas.hlbka[self.i4(x0 - 1, y0)] as u32 > hlbka
            {
                ctx += 1;
            }
            if self.dostupny(x0 as i32, y0 as i32, x0 as i32, y0 as i32 - 1)
                && self.s.pas.hlbka[self.i4(x0, y0 - 1)] as u32 > hlbka
            {
                ctx += 1;
            }
            self.bin(k::SPLIT_CU + ctx) == 1
        } else {
            log2 > self.sps.log2_min_cb
        };
        if log2 >= self.log2_min_qg {
            self.qp_delta_kodovany = false;
            self.qp_delta = 0;
            self.zaciatok_skupiny_qp(x0, y0);
        }
        if split {
            let x1 = x0 + n / 2;
            let y1 = y0 + n / 2;
            self.strom(x0, y0, log2 - 1, hlbka + 1)?;
            if x1 < self.g.sirka {
                self.strom(x1, y0, log2 - 1, hlbka + 1)?;
            }
            if y1 < self.g.vyska {
                self.strom(x0, y1, log2 - 1, hlbka + 1)?;
            }
            if x1 < self.g.sirka && y1 < self.g.vyska {
                self.strom(x1, y1, log2 - 1, hlbka + 1)?;
            }
            Ok(())
        } else {
            self.jednotka(x0, y0, log2, hlbka)
        }
    }

    /// qPY_PRED skupiny kvantovania (8.6.1).
    fn zaciatok_skupiny_qp(&mut self, x: usize, y: usize) {
        let maska = (1usize << self.g.log2_ctb) - 1;
        let pred = self.s.qp_posledny;
        let qa = if x & maska != 0 { self.s.pas.mapy.qp[self.i4(x - 1, y)] as i32 } else { pred };
        let qb = if y & maska != 0 { self.s.pas.mapy.qp[self.i4(x, y - 1)] as i32 } else { pred };
        self.qp_pred = (qa + qb + 1) >> 1;
        self.qp_y = self.qp_pred;
    }

    fn nastav_qp(&mut self) {
        let bd = self.qp_bd;
        self.qp_y = ((self.qp_pred + self.qp_delta + 52 + 2 * bd) % (52 + bd)) - bd;
    }

    /// Vyplní mapu po blokoch 4×4 v obdĺžniku.
    fn vypln<T: Copy>(
        mapa: &mut [T],
        (sirka4, y4_0): (usize, usize),
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        v: T,
    ) {
        for by in (y >> 2)..((y + h) >> 2) {
            let z = (by - y4_0) * sirka4;
            mapa[z + (x >> 2)..z + ((x + w) >> 2)].fill(v);
        }
    }

    fn jednotka(&mut self, x0: usize, y0: usize, log2: u32, hlbka: u32) -> Vysledok<()> {
        let n = 1usize << log2;
        let s4 = (self.s.pas.mapy.sirka4, self.s.pas.mapy.y4_0);
        self.obchadzanie = self.pps.transquant_bypass && self.bin(k::TRANSQUANT_BYPASS) == 1;
        let mut skip = false;
        if self.h.typ != TypRezu::I {
            let mut ctx = 0;
            if self.dostupny(x0 as i32, y0 as i32, x0 as i32 - 1, y0 as i32)
                && self.s.pas.skip[self.i4(x0 - 1, y0)]
            {
                ctx += 1;
            }
            if self.dostupny(x0 as i32, y0 as i32, x0 as i32, y0 as i32 - 1)
                && self.s.pas.skip[self.i4(x0, y0 - 1)]
            {
                ctx += 1;
            }
            skip = self.bin(k::CU_SKIP + ctx) == 1;
        }
        Self::vypln(&mut self.s.pas.hlbka, s4, x0, y0, n, n, hlbka as u8);
        Self::vypln(&mut self.s.pas.skip, s4, x0, y0, n, n, skip);
        let mut pcm = false;
        let mut rozdelenie = Rozdelenie::P2Nx2N;
        if skip {
            Self::vypln(&mut self.s.pas.mapy.intra, s4, x0, y0, n, n, false);
            Self::vypln(&mut self.s.pas.pcm, s4, x0, y0, n, n, false);
            self.predikcna(x0, y0, n, x0, y0, n, n, 0, rozdelenie, true)?;
        } else {
            let intra = self.h.typ == TypRezu::I || self.bin(k::PRED_MODE) == 1;
            Self::vypln(&mut self.s.pas.mapy.intra, s4, x0, y0, n, n, intra);
            if !intra || log2 == self.sps.log2_min_cb {
                rozdelenie = self.part_mode(intra, log2);
            }
            if intra {
                if rozdelenie == Rozdelenie::P2Nx2N
                    && let Some(p) = self.sps.pcm
                    && log2 >= p.log2_min
                    && log2 <= p.log2_max
                {
                    pcm = self.c.ukoncenie() == 1;
                }
                Self::vypln(&mut self.s.pas.pcm, s4, x0, y0, n, n, pcm);
                Self::vypln(&mut self.s.pas.mapy.pohyb, s4, x0, y0, n, n, PohybPu::ZIADNY);
                if pcm {
                    self.pcm(x0, y0, log2)?;
                } else {
                    let rezim_c = self.rezimy_intra(x0, y0, log2, rozdelenie == Rozdelenie::PNxN);
                    let intra_split = rozdelenie == Rozdelenie::PNxN;
                    let ju = Jednotka {
                        intra: true,
                        rezim_c,
                        max_hlbka: self.sps.max_hlbka_intra + intra_split as u32,
                        intra_split,
                    };
                    self.strom_transformacii(&ju, x0, y0, x0, y0, log2, 0, 0, [false, false])?;
                }
            } else {
                Self::vypln(&mut self.s.pas.pcm, s4, x0, y0, n, n, false);
                let (n2, n4) = (n / 2, n / 4);
                let bloky: &[(usize, usize, usize, usize)] = match rozdelenie {
                    Rozdelenie::P2Nx2N => &[(0, 0, n, n)],
                    Rozdelenie::P2NxN => &[(0, 0, n, n2), (0, n2, n, n2)],
                    Rozdelenie::PNx2N => &[(0, 0, n2, n), (n2, 0, n2, n)],
                    Rozdelenie::P2NxnU => &[(0, 0, n, n4), (0, n4, n, n - n4)],
                    Rozdelenie::P2NxnD => &[(0, 0, n, n - n4), (0, n - n4, n, n4)],
                    Rozdelenie::PnLx2N => &[(0, 0, n4, n), (n4, 0, n - n4, n)],
                    Rozdelenie::PnRx2N => &[(0, 0, n - n4, n), (n - n4, 0, n4, n)],
                    Rozdelenie::PNxN => &[(0, 0, n2, n2), (n2, 0, n2, n2), (0, n2, n2, n2), (n2, n2, n2, n2)],
                };
                let bloky = bloky.to_vec();
                let mut zlucenie_2nx2n = false;
                for (i, &(bx, by, bw, bh)) in bloky.iter().enumerate() {
                    let z =
                        self.predikcna(x0, y0, n, x0 + bx, y0 + by, bw, bh, i as u32, rozdelenie, false)?;
                    if i == 0 && rozdelenie == Rozdelenie::P2Nx2N {
                        zlucenie_2nx2n = z;
                    }
                }
                // hrany predikčných blokov vnútri jednotky
                self.hrany_pu(x0, y0, n, rozdelenie);
                let rqt = zlucenie_2nx2n || self.bin(k::RQT_ROOT_CBF) == 1;
                if rqt {
                    let inter_split = self.sps.max_hlbka_inter == 0 && rozdelenie != Rozdelenie::P2Nx2N;
                    let ju = Jednotka {
                        intra: false,
                        rezim_c: 0,
                        max_hlbka: self.sps.max_hlbka_inter,
                        intra_split: inter_split,
                    };
                    self.strom_transformacii(&ju, x0, y0, x0, y0, log2, 0, 0, [false, false])?;
                }
            }
        }
        // hrany kódovacej jednotky sú vždy hranami transformačného bloku (8.7.2.3) – aj bez stromu transformácií
        self.hrany_tu(x0, y0, n);
        self.nastav_qp();
        let qp = self.qp_y as i8;
        Self::vypln(&mut self.s.pas.mapy.qp, s4, x0, y0, n, n, qp);
        let bez = (pcm && self.sps.pcm.is_some_and(|p| p.bez_filtra)) || self.obchadzanie;
        Self::vypln(&mut self.s.pas.mapy.bez_filtra, s4, x0, y0, n, n, bez);
        self.s.qp_posledny = self.qp_y;
        Ok(())
    }

    fn part_mode(&mut self, intra: bool, log2: u32) -> Rozdelenie {
        if self.bin(k::PART_MODE) == 1 {
            return Rozdelenie::P2Nx2N;
        }
        if intra {
            return Rozdelenie::PNxN;
        }
        let min = self.sps.log2_min_cb;
        if log2 == min {
            if self.bin(k::PART_MODE + 1) == 1 {
                return Rozdelenie::P2NxN;
            }
            if log2 == 3 {
                return Rozdelenie::PNx2N;
            }
            return if self.bin(k::PART_MODE + 2) == 1 { Rozdelenie::PNx2N } else { Rozdelenie::PNxN };
        }
        if !self.sps.amp {
            return if self.bin(k::PART_MODE + 1) == 1 { Rozdelenie::P2NxN } else { Rozdelenie::PNx2N };
        }
        if self.bin(k::PART_MODE + 1) == 1 {
            if self.bin(k::PART_MODE + 3) == 1 {
                return Rozdelenie::P2NxN;
            }
            return if self.c.obchadzanie() == 1 { Rozdelenie::P2NxnD } else { Rozdelenie::P2NxnU };
        }
        if self.bin(k::PART_MODE + 3) == 1 {
            return Rozdelenie::PNx2N;
        }
        if self.c.obchadzanie() == 1 { Rozdelenie::PnRx2N } else { Rozdelenie::PnLx2N }
    }

    /// Režimy vnútrosnímkovej predikcie jasu (8.4.2) a farby (8.4.3); vráti IntraPredModeC.
    fn rezimy_intra(&mut self, x0: usize, y0: usize, log2: u32, nxn: bool) -> u32 {
        let n = 1usize << log2;
        let pb = if nxn { n / 2 } else { n };
        let pocet = if nxn { 4 } else { 1 };
        let mut priznak = [false; 4];
        for p in priznak.iter_mut().take(pocet) {
            *p = self.bin(k::PREV_INTRA_LUMA) == 1;
        }
        let mut prvy = 0;
        for (j, &pr) in priznak.iter().enumerate().take(pocet) {
            let (x, y) = (x0 + (j % 2) * pb, y0 + (j / 2) * pb);
            let kand = self.kandidati_mpm(x, y);
            let rezim = if pr {
                let mut idx = 0;
                while idx < 2 && self.c.obchadzanie() == 1 {
                    idx += 1;
                }
                kand[idx]
            } else {
                let mut r = self.c.obchadzanie_n(5);
                let mut z = kand;
                z.sort_unstable();
                for &kz in &z {
                    if r >= kz {
                        r += 1;
                    }
                }
                r
            };
            if j == 0 {
                prvy = rezim;
            }
            let s4 = (self.s.pas.mapy.sirka4, self.s.pas.mapy.y4_0);
            Self::vypln(&mut self.s.pas.rezim_y, s4, x, y, pb, pb, rezim as u8);
        }
        // intra_chroma_pred_mode
        let m = if self.bin(k::INTRA_CHROMA) == 0 { 4 } else { self.c.obchadzanie_n(2) };
        if m == 4 {
            prvy
        } else {
            let r = [0, 26, 10, 1][m as usize];
            if r == prvy { 34 } else { r }
        }
    }

    fn kandidati_mpm(&self, x: usize, y: usize) -> [u32; 3] {
        let kand = |xn: i32, yn: i32, hore: bool| -> u32 {
            if !self.dostupny(x as i32, y as i32, xn, yn) {
                return 1;
            }
            let i = self.i4(xn as usize, yn as usize);
            if !self.s.pas.mapy.intra[i] || self.s.pas.pcm[i] {
                return 1;
            }
            if hore && (yn as usize) < ((y >> self.g.log2_ctb) << self.g.log2_ctb) {
                return 1;
            }
            self.s.pas.rezim_y[i] as u32
        };
        let a = kand(x as i32 - 1, y as i32, false);
        let b = kand(x as i32, y as i32 - 1, true);
        if a == b {
            if a < 2 { [0, 1, 26] } else { [a, 2 + ((a + 29) % 32), 2 + ((a - 2 + 1) % 32)] }
        } else {
            let c = if a != 0 && b != 0 {
                0
            } else if a != 1 && b != 1 {
                1
            } else {
                26
            };
            [a, b, c]
        }
    }

    // -----------------------------------------------------------------------------------------------------
    // PCM (7.3.8.7)
    // -----------------------------------------------------------------------------------------------------

    fn pcm(&mut self, x0: usize, y0: usize, log2: u32) -> Vysledok<()> {
        let p = self.sps.pcm.ok_or_else(|| chyba("PCM bez parametrov v SPS"))?;
        let zaciatok = self.c.bajt_po_ukonceni();
        let data = self.c.data();
        let mut r = Citac::novy(data.get(zaciatok..).ok_or_else(|| chyba("PCM za koncom dát"))?);
        let n = 1usize << log2;
        let posun_y = self.sps.bity_jasu - p.bity_jasu as u32;
        let posun_c = self.sps.bity_farby - p.bity_farby as u32;
        for y in 0..n {
            for x in 0..n {
                let v = r.u(p.bity_jasu as u32)? << posun_y;
                let rov = &mut self.s.pas.obraz.roviny[0];
                let i = rov.i(x0 + x, y0 + y);
                rov.data[i] = v as Vzorka;
            }
        }
        for c in 1..3 {
            for y in 0..n / 2 {
                for x in 0..n / 2 {
                    let v = r.u(p.bity_farby as u32)? << posun_c;
                    let rov = &mut self.s.pas.obraz.roviny[c];
                    let i = rov.i(x0 / 2 + x, y0 / 2 + y);
                    rov.data[i] = v as Vzorka;
                }
            }
        }
        let koniec = zaciatok + r.pozicia().div_ceil(8);
        self.c.znova(koniec);
        Ok(())
    }

    // -----------------------------------------------------------------------------------------------------
    // Predikčná jednotka (7.3.8.6, 8.5)
    // -----------------------------------------------------------------------------------------------------

    /// Rozbor a predikcia jedného PB; vráti merge_flag.
    #[allow(clippy::too_many_arguments)]
    fn predikcna(
        &mut self,
        x_cb: usize,
        y_cb: usize,
        n_cb: usize,
        x: usize,
        y: usize,
        w: usize,
        hh: usize,
        index: u32,
        rozdelenie: Rozdelenie,
        skip: bool,
    ) -> Vysledok<bool> {
        let max_merge = self.h.max_zlucenie;
        let zlucenie = skip || self.bin(k::MERGE_FLAG) == 1;
        let blok = Blok {
            x_cb: x_cb as i32,
            y_cb: y_cb as i32,
            n_cb: n_cb as i32,
            x: x as i32,
            y: y as i32,
            w: w as i32,
            h: hh as i32,
            index,
            rozdelenie,
        };
        let mut p = PohybPu::ZIADNY;
        let mut mvd = [[0i32; 2]; 2];
        let mut mvp_priznak = [0u32; 2];
        let mut merge_idx = 0;
        if zlucenie {
            if max_merge > 1 && self.bin(k::MERGE_IDX) == 1 {
                merge_idx = 1;
                while merge_idx < max_merge - 1 && self.c.obchadzanie() == 1 {
                    merge_idx += 1;
                }
            }
        } else {
            let smer = if self.h.typ == TypRezu::B {
                if w + hh != 12 {
                    let hlbka = self.s.pas.hlbka[self.i4(x_cb, y_cb)] as usize;
                    if self.bin(k::INTER_PRED_IDC + hlbka) == 1 { 2 } else { self.bin(k::INTER_PRED_IDC + 4) }
                } else {
                    self.bin(k::INTER_PRED_IDC + 4)
                }
            } else {
                0
            };
            for lx in 0..2 {
                if (lx == 0 && smer == 1) || (lx == 1 && smer == 0) {
                    continue;
                }
                let aktivne = self.h.aktivne[lx];
                let mut r = 0u32;
                if aktivne > 1 && self.bin(k::REF_IDX) == 1 {
                    r = 1;
                    if aktivne > 2 && self.bin(k::REF_IDX + 1) == 1 {
                        r = 2;
                        while r < aktivne - 1 && self.c.obchadzanie() == 1 {
                            r += 1;
                        }
                    }
                }
                p.ref_idx[lx] = r as i8;
                if lx == 1 && self.h.mvd_l1_nula && smer == 2 {
                    mvd[1] = [0, 0];
                } else {
                    mvd[lx] = self.mvd();
                }
                mvp_priznak[lx] = self.bin(k::MVP_FLAG);
            }
        }
        // odvodenie pohybu
        let pohyb = {
            let g = self.g;
            let adresy = (&self.s.pas.adresa_rezu[..], self.s.pas.ctb_i0());
            let dostupny = |xc: i32, yc: i32, xn: i32, yn: i32| g.dostupny(adresy, xc, yc, xn, yn);
            let ok = Okolie {
                mapa: &self.s.pas.mapy.pohyb,
                sirka4: self.s.pas.mapy.sirka4,
                y4_0: self.s.pas.mapy.y4_0,
                dostupny: &dostupny,
                sirka: g.sirka as i32,
                vyska: g.vyska as i32,
                log2_ctb: g.log2_ctb,
                poc: self.s.poc,
                ref_poc: [&self.refs.poc[0], &self.refs.poc[1]],
                ref_lt: [&self.refs.lt[0], &self.refs.lt[1]],
                kol: if self.h.tmvp { self.kol } else { None },
                b_rez: self.h.typ == TypRezu::B,
                kol_z_l0: self.h.kolokovany_z_l0,
                bez_spatnej: self.bez_spatnej,
                log2_par_mrg: self.pps.log2_parallel_merge_level,
                max_zlucenie: max_merge,
                aktivne: self.h.aktivne,
            };
            let _m = etapy::meraj(Etapa::Pohyb);
            if zlucenie {
                ok.zlucenie(&blok, merge_idx)
            } else {
                for lx in 0..2 {
                    if p.pred(lx) {
                        let mvp = ok.amvp(&blok, lx, p.ref_idx[lx] as usize, mvp_priznak[lx]);
                        p.mv[lx] = [
                            (mvp[0] as i32 + mvd[lx][0]) as u16 as i16,
                            (mvp[1] as i32 + mvd[lx][1]) as u16 as i16,
                        ];
                    }
                }
                p
            }
        };
        for lx in 0..2 {
            if pohyb.pred(lx) && pohyb.ref_idx[lx] as usize >= self.refs.obrazy[lx].len() {
                return Err(chyba("referenčný index mimo zoznamu"));
            }
        }
        self.uloz_pohyb(x, y, w, hh, pohyb);
        self.medzisnimkova(x, y, w, hh, pohyb);
        Ok(zlucenie)
    }

    fn mvd(&mut self) -> [i32; 2] {
        let g0 = [self.bin(k::MVD_GT0), self.bin(k::MVD_GT0)];
        let mut g1 = [0, 0];
        for i in 0..2 {
            if g0[i] == 1 {
                g1[i] = self.bin(k::MVD_GT1);
            }
        }
        let mut v = [0i32; 2];
        for i in 0..2 {
            if g0[i] == 1 {
                let mut abs = 1i64;
                if g1[i] == 1 {
                    abs = 2 + self.exp_golomb(1) as i64;
                }
                let abs = abs.min(1 << 15) as i32;
                v[i] = if self.c.obchadzanie() == 1 { -abs } else { abs };
            }
        }
        v
    }

    /// Exp-Golomb k-tého rádu z binov obchádzania (9.3.3.5).
    fn exp_golomb(&mut self, mut kk: u32) -> u32 {
        let mut v = 0u32;
        while self.c.obchadzanie() == 1 {
            v = v.saturating_add(1 << kk);
            kk += 1;
            if kk > 31 {
                return v;
            }
        }
        v.saturating_add(self.c.obchadzanie_n(kk))
    }

    fn uloz_pohyb(&mut self, x: usize, y: usize, w: usize, h: usize, p: PohybPu) {
        let _m = etapy::meraj(Etapa::Pohyb);
        let s4 = (self.s.pas.mapy.sirka4, self.s.pas.mapy.y4_0);
        // jedna mapa pre predikciu vektorov aj odblokovací filter (ten skladá identitu obrazov z rezu)
        Self::vypln(&mut self.s.pas.mapy.pohyb, s4, x, y, w, h, p);
        let poc_z = |lx: usize| if p.pred(lx) { self.refs.poc[lx][p.ref_idx[lx] as usize] } else { 0 };
        // pohyb pre TMVP na mriežke 16 × 16
        let kol = PohybKol {
            mv: p.mv,
            poc: [poc_z(0), poc_z(1)],
            dlhodoba: [
                p.pred(0) && self.refs.lt[0][p.ref_idx[0] as usize],
                p.pred(1) && self.refs.lt[1][p.ref_idx[1] as usize],
            ],
            pred: [p.pred(0), p.pred(1)],
        };
        let (s16, y16_0) = (self.s.pas.kol.sirka16, self.s.pas.kol.y16_0);
        for by in (y.div_ceil(16) * 16..y + h).step_by(16) {
            for bx in (x.div_ceil(16) * 16..x + w).step_by(16) {
                self.s.pas.kol.bloky[((by >> 4) - y16_0) * s16 + (bx >> 4)] = kol;
            }
        }
    }

    /// Bitová hĺbka zložky `c` (BitDepthY alebo BitDepthC).
    #[inline]
    fn hlbka(&self, c: usize) -> u32 {
        if c == 0 { self.sps.bity_jasu } else { self.sps.bity_farby }
    }

    fn vahy(&self, p: &PohybPu, c: usize) -> Option<Vahy> {
        let t = self.h.vahy.as_ref()?;
        let mut v = Vahy { log2_denom: if c == 0 { t.log2_jas } else { t.log2_farba }, w: [0; 2], o: [0; 2] };
        // o = luma_offset << (BitDepthY − 8), ChromaOffset << (BitDepthC − 8)
        let posun = self.hlbka(c) - 8;
        for lx in 0..2 {
            if p.pred(lx) {
                let (w, o) = if c == 0 {
                    t.jas(lx, p.ref_idx[lx] as usize)
                } else {
                    t.farba(lx, p.ref_idx[lx] as usize, c - 1)
                };
                v.w[lx] = w;
                v.o[lx] = o << posun;
            }
        }
        Some(v)
    }

    /// Medzisnímková predikcia vzoriek PB (8.5.3.3).
    fn medzisnimkova(&mut self, x: usize, y: usize, w: usize, h: usize, p: PohybPu) {
        for c in 0..3 {
            let (sx, sy, sw, sh) = if c == 0 { (x, y, w, h) } else { (x / 2, y / 2, w / 2, h / 2) };
            let vahy = self.vahy(&p, c);
            let ref_z = |lx: usize| -> Option<(&RovinaPasov, [i32; 2])> {
                p.pred(lx).then(|| {
                    (
                        &self.refs.obrazy[lx][p.ref_idx[lx] as usize].obraz.roviny[c],
                        [p.mv[lx][0] as i32, p.mv[lx][1] as i32],
                    )
                })
            };
            let (r0, r1) = (ref_z(0), ref_z(1));
            let hlbka = self.hlbka(c);
            let rov = &mut self.s.pas.obraz.roviny[c];
            let krok = rov.krok;
            let ciel = rov.od(sx, sy);
            let _m = etapy::meraj(if c == 0 { Etapa::Inter } else { Etapa::InterFarba });
            interpolacia::predikuj(
                c == 0,
                r0,
                r1,
                sx as i32,
                sy as i32,
                sw,
                sh,
                vahy.as_ref(),
                hlbka,
                ciel,
                krok,
            );
        }
    }

    // -----------------------------------------------------------------------------------------------------
    // Hrany pre odblokovací filter
    // -----------------------------------------------------------------------------------------------------

    /// Smie sa filtrovať ľavá (zvislá) alebo horná hrana bloku na (x, y)? (filterEdgeFlag, 8.7.2)
    fn filtrovat_hranu(&self, x: usize, y: usize, zvisla: bool) -> bool {
        if self.h.odblokovanie_vypnute {
            return false;
        }
        let (xn, yn) = if zvisla { (x as i32 - 1, y as i32) } else { (x as i32, y as i32 - 1) };
        if xn < 0 || yn < 0 {
            return false;
        }
        let (cn, cc) = (self.g.ctb(xn as usize, yn as usize), self.g.ctb(x, y));
        if cn == cc {
            return true;
        }
        if self.g.dlazdica_rs[cn] != self.g.dlazdica_rs[cc]
            && !self.pps.dlazdice.as_ref().is_some_and(|d| d.filter_cez_dlazdice)
        {
            return false;
        }
        let p = &self.s.pas;
        if p.adresa_rezu[p.ctb_i(cn)] != p.adresa_rezu[p.ctb_i(cc)] && !self.h.filter_cez_rezy {
            return false;
        }
        true
    }

    /// Označí ľavú a hornú hranu bloku n × n ako hranu TU (hodnota 2).
    fn hrany_tu(&mut self, x0: usize, y0: usize, n: usize) {
        let _m = etapy::meraj(Etapa::Odblokovanie);
        if self.h.odblokovanie_vypnute {
            return;
        }
        let s4 = (self.s.pas.mapy.sirka4, self.s.pas.mapy.y4_0);
        if x0.is_multiple_of(8) && self.filtrovat_hranu(x0, y0, true) {
            for y in (y0..(y0 + n).min(self.g.vyska)).step_by(4) {
                self.s.pas.mapy.hrana_v[((y >> 2) - s4.1) * s4.0 + (x0 >> 2)] = 2;
            }
        }
        if y0.is_multiple_of(8) && self.filtrovat_hranu(x0, y0, false) {
            for x in (x0..(x0 + n).min(self.g.sirka)).step_by(4) {
                self.s.pas.mapy.hrana_h[((y0 >> 2) - s4.1) * s4.0 + (x >> 2)] = 2;
            }
        }
    }

    /// Vnútorné hrany predikčných blokov jednotky (hodnota 1, ak tam nie je hrana TU).
    fn hrany_pu(&mut self, x0: usize, y0: usize, n: usize, r: Rozdelenie) {
        let _m = etapy::meraj(Etapa::Odblokovanie);
        if self.h.odblokovanie_vypnute {
            return;
        }
        let s4 = (self.s.pas.mapy.sirka4, self.s.pas.mapy.y4_0);
        let (n2, n4) = (n / 2, n / 4);
        let zvisle: &[usize] = match r {
            Rozdelenie::PNx2N | Rozdelenie::PNxN => &[n2],
            Rozdelenie::PnLx2N => &[n4],
            Rozdelenie::PnRx2N => &[n - n4],
            _ => &[],
        };
        let vodorovne: &[usize] = match r {
            Rozdelenie::P2NxN | Rozdelenie::PNxN => &[n2],
            Rozdelenie::P2NxnU => &[n4],
            Rozdelenie::P2NxnD => &[n - n4],
            _ => &[],
        };
        for &dx in zvisle {
            let x = x0 + dx;
            if x.is_multiple_of(8) {
                for y in (y0..y0 + n).step_by(4) {
                    let i = ((y >> 2) - s4.1) * s4.0 + (x >> 2);
                    if self.s.pas.mapy.hrana_v[i] == 0 {
                        self.s.pas.mapy.hrana_v[i] = 1;
                    }
                }
            }
        }
        for &dy in vodorovne {
            let y = y0 + dy;
            if y.is_multiple_of(8) {
                for x in (x0..x0 + n).step_by(4) {
                    let i = ((y >> 2) - s4.1) * s4.0 + (x >> 2);
                    if self.s.pas.mapy.hrana_h[i] == 0 {
                        self.s.pas.mapy.hrana_h[i] = 1;
                    }
                }
            }
        }
    }

    // -----------------------------------------------------------------------------------------------------
    // Strom transformácií a transformačná jednotka (7.3.8.8, 7.3.8.10)
    // -----------------------------------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn strom_transformacii(
        &mut self,
        ju: &Jednotka,
        x0: usize,
        y0: usize,
        xb: usize,
        yb: usize,
        log2: u32,
        hlbka: u32,
        blk: u32,
        cbf_rodic: [bool; 2],
    ) -> Vysledok<()> {
        let sps = self.sps;
        let split = if log2 <= sps.log2_max_tb
            && log2 > sps.log2_min_tb
            && hlbka < ju.max_hlbka
            && !(ju.intra_split && hlbka == 0)
        {
            self.bin(k::SPLIT_TRANSFORM + 5 - log2 as usize) == 1
        } else {
            log2 > sps.log2_max_tb || (ju.intra_split && hlbka == 0)
        };
        let cbf_c = if log2 > 2 {
            let mut v = [false; 2];
            for (c, vc) in v.iter_mut().enumerate() {
                if hlbka == 0 || cbf_rodic[c] {
                    *vc = self.bin(k::CBF_CHROMA + hlbka as usize) == 1;
                }
            }
            v
        } else {
            cbf_rodic
        };
        if split {
            let h = 1usize << (log2 - 1);
            for (i, (dx, dy)) in [(0, 0), (h, 0), (0, h), (h, h)].into_iter().enumerate() {
                self.strom_transformacii(ju, x0 + dx, y0 + dy, x0, y0, log2 - 1, hlbka + 1, i as u32, cbf_c)?;
            }
            Ok(())
        } else {
            let cbf_y = if ju.intra || hlbka != 0 || cbf_c[0] || cbf_c[1] {
                self.bin(k::CBF_LUMA + (hlbka == 0) as usize) == 1
            } else {
                true
            };
            self.transformacna(ju, x0, y0, xb, yb, log2, blk, cbf_y, cbf_c)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn transformacna(
        &mut self,
        ju: &Jednotka,
        x0: usize,
        y0: usize,
        xb: usize,
        yb: usize,
        log2: u32,
        blk: u32,
        cbf_y: bool,
        cbf_c: [bool; 2],
    ) -> Vysledok<()> {
        let n = 1usize << log2;
        if (cbf_y || cbf_c[0] || cbf_c[1]) && self.pps.cu_qp_delta.is_some() && !self.qp_delta_kodovany {
            let mut pref = 0;
            while pref < 5 && self.bin(k::CU_QP_DELTA + (pref > 0) as usize) == 1 {
                pref += 1;
            }
            let mut abs = pref;
            if pref == 5 {
                abs += self.exp_golomb(0).min(1 << 10) as i32;
            }
            if abs > 0 && self.c.obchadzanie() == 1 {
                abs = -abs;
            }
            let hranica = 26 + self.qp_bd / 2;
            if abs < -hranica || abs > hranica - 1 {
                return Err(chyba(format!("CuQpDeltaVal = {abs} mimo rozsahu")));
            }
            self.qp_delta = abs;
            self.qp_delta_kodovany = true;
            self.nastav_qp();
        }
        // hrana TU (jas)
        self.hrany_tu(x0, y0, n);
        // jas
        let rezim_y = self.s.pas.rezim_y[self.i4(x0, y0)] as u32;
        if ju.intra {
            self.predikcia_intra(0, x0, y0, log2, rezim_y);
        }
        if cbf_y {
            let s4 = (self.s.pas.mapy.sirka4, self.s.pas.mapy.y4_0);
            Self::vypln(&mut self.s.pas.mapy.nenulove, s4, x0, y0, n, n, true);
            self.rezidua_a_rekonstrukcia(0, x0, y0, log2, ju, rezim_y)?;
        }
        // farba 4:2:0
        let (xc, yc, log2c) = if log2 > 2 {
            (x0 / 2, y0 / 2, log2 - 1)
        } else if blk == 3 {
            (xb / 2, yb / 2, 2)
        } else {
            return Ok(());
        };
        for c in 1..3 {
            if ju.intra {
                self.predikcia_intra(c, xc, yc, log2c, ju.rezim_c);
            }
            if cbf_c[c - 1] {
                self.rezidua_a_rekonstrukcia(c, xc, yc, log2c, ju, ju.rezim_c)?;
            }
        }
        Ok(())
    }

    // -----------------------------------------------------------------------------------------------------
    // Vnútrosnímková predikcia – susedia (8.4.4.2.1)
    // -----------------------------------------------------------------------------------------------------

    fn predikcia_intra(&mut self, c: usize, x: usize, y: usize, log2: u32, rezim: u32) {
        let n = 1usize << log2;
        let sx = (c > 0) as usize;
        let (xl, yl) = ((x << sx) as i32, (y << sx) as i32);
        let jednotka = 4 >> sx;
        let mut sus = Susedia::default();
        let rov = &self.s.pas.obraz.roviny[c];
        let (sirka_c, vyska_c) = (rov.sirka, rov.vyska);
        let obmedzena = self.pps.obmedzena_intra;
        let dost = |xn: i32, yn: i32| -> bool {
            if xn < 0 || yn < 0 || xn as usize >= sirka_c || yn as usize >= vyska_c {
                return false;
            }
            let (xnl, ynl) = (xn << sx, yn << sx);
            self.dostupny(xl, yl, xnl, ynl)
                && (!obmedzena || self.s.pas.mapy.intra[self.i4(xnl as usize, ynl as usize)])
        };
        // ľavý stĺpec zdola nahor: index i ↔ p[−1][2n − 1 − i]
        let xn = x as i32 - 1;
        let mut i = 0;
        while i < 2 * n {
            let yn = (y + 2 * n - 1 - i) as i32;
            let d = dost(xn, yn - (yn % jednotka as i32));
            for j in 0..jednotka.min(2 * n - i) {
                let yy = yn - j as i32;
                sus.dostupne[i + j] = d;
                if d {
                    sus.vzorky[i + j] = rov.vzorka(xn as usize, yy as usize) as u16;
                }
            }
            i += jednotka;
        }
        // roh
        let d = dost(x as i32 - 1, y as i32 - 1);
        sus.dostupne[2 * n] = d;
        if d {
            sus.vzorky[2 * n] = rov.vzorka(x - 1, y - 1) as u16;
        }
        // horný riadok zľava doprava
        let yn = y as i32 - 1;
        let mut i = 0;
        while i < 2 * n {
            let xx = (x + i) as i32;
            let d = dost(xx, yn);
            for j in 0..jednotka.min(2 * n - i) {
                sus.dostupne[2 * n + 1 + i + j] = d;
                if d {
                    sus.vzorky[2 * n + 1 + i + j] = rov.vzorka(x + i + j, yn as usize) as u16;
                }
            }
            i += jednotka;
        }
        let silne = self.sps.strong_intra_smoothing;
        let hlbka = self.hlbka(c);
        let rov = &mut self.s.pas.obraz.roviny[c];
        let krok = rov.krok;
        let _m = etapy::meraj(Etapa::Intra);
        intra::predikuj(&sus, log2, rezim, c == 0, hlbka, silne, rov.od(x, y), krok);
    }

    // -----------------------------------------------------------------------------------------------------
    // Rezíduá (7.3.8.11) a rekonštrukcia
    // -----------------------------------------------------------------------------------------------------

    fn rezidua_a_rekonstrukcia(
        &mut self,
        c: usize,
        x: usize,
        y: usize,
        log2: u32,
        ju: &Jednotka,
        rezim: u32,
    ) -> Vysledok<()> {
        let skenovanie = if ju.intra && (log2 == 2 || (log2 == 3 && c == 0)) {
            if (6..=14).contains(&rezim) {
                2
            } else if (22..=30).contains(&rezim) {
                1
            } else {
                0
            }
        } else {
            0
        };
        let (preskocenie, max_x, max_y) = {
            let _m = etapy::meraj(Etapa::Koeficienty);
            self.rezidua(c, log2, skenovanie)?
        };
        let qp = if c == 0 {
            self.qp_y + self.qp_bd
        } else {
            let posun = if c == 1 {
                self.pps.cb_qp_offset + self.h.cb_qp_offset
            } else {
                self.pps.cr_qp_offset + self.h.cr_qp_offset
            };
            // QpBdOffsetC = 6 · (BitDepthC − 8) (8.6.1)
            let bd_c = 6 * (self.sps.bity_farby as i32 - 8);
            let qpi = (self.qp_y + posun).clamp(-bd_c, 57);
            qp_farby(qpi) + bd_c
        };
        let matica = (c + if ju.intra { 0 } else { 3 }).min(5);
        let p = ParametreTb {
            log2_n: log2,
            jas: c == 0,
            intra: ju.intra,
            qp,
            preskocenie,
            obchadzanie: self.obchadzanie,
            faktory: self.faktory.map(|f| f.faktor(log2, matica)),
            bitova_hlbka: self.hlbka(c),
        };
        let n = 1usize << log2;
        let rov = &mut self.s.pas.obraz.roviny[c];
        let krok = rov.krok;
        let _m = etapy::meraj(Etapa::Transformacia);
        transformacia::rekonstruuj(&mut self.koef[..n * n], max_x, max_y, &p, rov.od(x, y), krok);
        for yy in 0..=max_y {
            self.koef[yy * n..yy * n + max_x + 1].fill(0);
        }
        Ok(())
    }

    /// residual_coding(): TransCoeffLevel do `self.koef` (raster n × n); vráti (transform_skip_flag, max_x, max_y).
    fn rezidua(&mut self, c: usize, log2: u32, sken: usize) -> Vysledok<(bool, usize, usize)> {
        let n = 1usize << log2;
        let preskocenie = self.pps.transform_skip
            && !self.obchadzanie
            && log2 <= 2
            && self.bin(k::TRANSFORM_SKIP + (c > 0) as usize) == 1;
        // posledná významná poloha
        let (posun, shift) = if c == 0 {
            (3 * (log2 as usize - 2) + ((log2 as usize - 1) >> 2), (log2 as usize + 1) >> 2)
        } else {
            (15, log2 as usize - 2)
        };
        let max_pref = (log2 as usize) * 2 - 1;
        let mut pref = [0usize; 2];
        for (i, zaklad) in [k::LAST_X, k::LAST_Y].into_iter().enumerate() {
            while pref[i] < max_pref && self.bin(zaklad + posun + (pref[i] >> shift)) == 1 {
                pref[i] += 1;
            }
        }
        let mut posl = [0usize; 2];
        for i in 0..2 {
            let p = pref[i];
            posl[i] = if p > 3 {
                let nb = (p >> 1) - 1;
                (1 << nb) * (2 + (p & 1)) + self.c.obchadzanie_n(nb as u32) as usize
            } else {
                p
            };
        }
        if sken == 2 {
            posl.swap(0, 1);
        }
        let (lx, ly) = (posl[0], posl[1]);
        if lx >= n || ly >= n {
            return Err(chyba("posledná významná poloha mimo bloku"));
        }
        let log2_sb = log2 as usize - 2;
        let nsb = 1usize << log2_sb;
        let prechod_sb = &PRECHOD[log2_sb][sken];
        let prechod_4 = &PRECHOD[2][sken];
        let posledny_sb = (0..nsb * nsb)
            .find(|&i| prechod_sb[i] == ((lx >> 2) as u8, (ly >> 2) as u8))
            .ok_or_else(|| chyba("poloha podbloku"))?;
        let posledna_poz = (0..16).find(|&i| prechod_4[i] == ((lx & 3) as u8, (ly & 3) as u8)).unwrap_or(0);
        let mut csbf = [false; 64];
        let mut c1 = 1u32;
        let (mut max_x, mut max_y) = (0usize, 0usize);
        let skryvanie = self.pps.skryvanie_znamienok && !self.obchadzanie;
        for i in (0..=posledny_sb).rev() {
            let (xs, ys) = (prechod_sb[i].0 as usize, prechod_sb[i].1 as usize);
            let mut odvod_dc = false;
            if i < posledny_sb && i > 0 {
                let mut ctx = 0;
                if xs + 1 < nsb && csbf[ys * 8 + xs + 1] {
                    ctx = 1;
                }
                if ys + 1 < nsb && csbf[(ys + 1) * 8 + xs] {
                    ctx = 1;
                }
                csbf[ys * 8 + xs] = self.bin(k::CODED_SUB_BLOCK + ctx + if c > 0 { 2 } else { 0 }) == 1;
                odvod_dc = true;
            } else {
                csbf[ys * 8 + xs] = true;
            }
            if !csbf[ys * 8 + xs] {
                continue;
            }
            let predosly = (xs + 1 < nsb && csbf[ys * 8 + xs + 1]) as usize
                + 2 * (ys + 1 < nsb && csbf[(ys + 1) * 8 + xs]) as usize;
            let trieda = (log2 as usize - 2).min(2);
            let sig_ctx = &SIG_CTX[trieda][usize::from(c > 0)][predosly][usize::from(xs + ys > 0)][sken];
            // významné koeficienty v poradí n = 15 … 0
            let mut vyznamne = [0u8; 16];
            let mut pocet = 0usize;
            let zaciatok = if i == posledny_sb {
                vyznamne[0] = posledna_poz as u8;
                pocet = 1;
                posledna_poz as i32 - 1
            } else {
                15
            };
            let mut nn = zaciatok;
            while nn >= 0 {
                let np = nn as usize;
                let sig = if np > 0 || !odvod_dc {
                    let v = self.bin(k::SIG_COEFF + usize::from(sig_ctx[np])) == 1;
                    if v {
                        odvod_dc = false;
                    }
                    v
                } else {
                    // DC podbloku sa odvodí
                    true
                };
                if sig {
                    vyznamne[pocet] = np as u8;
                    pocet += 1;
                }
                nn -= 1;
            }
            if pocet == 0 {
                continue;
            }
            // úrovne
            let mut ctx_sada = if i == 0 || c > 0 { 0 } else { 2 };
            if c1 == 0 {
                ctx_sada += 1;
            }
            c1 = 1;
            let mut g1 = [0u8; 16];
            let mut prvy_g1 = usize::MAX;
            for (j, g) in g1.iter_mut().enumerate().take(pocet.min(8)) {
                let ctx = ctx_sada * 4 + c1 as usize + if c > 0 { 16 } else { 0 };
                *g = self.bin(k::GT1 + ctx) as u8;
                if *g == 1 {
                    c1 = 0;
                    if prvy_g1 == usize::MAX {
                        prvy_g1 = j;
                    }
                } else if c1 > 0 && c1 < 3 {
                    c1 += 1;
                }
            }
            let mut g2 = 0u8;
            if prvy_g1 != usize::MAX {
                g2 = self.bin(k::GT2 + ctx_sada + if c > 0 { 4 } else { 0 }) as u8;
            }
            let skryte = skryvanie && (vyznamne[0] as i32 - vyznamne[pocet - 1] as i32) > 3;
            let pocet_znamienok = if skryte { pocet - 1 } else { pocet };
            // coeff_sign_flag – až 16 binov obchádzania naraz
            let mut znamienka = self.c.obchadzanie_n(pocet_znamienok as u32);
            if skryte {
                znamienka <<= 1;
            }
            // coeff_abs_level_remaining
            let mut rice = 0u32;
            let mut suma = 0i32;
            for j in 0..pocet {
                let zaklad = 1 + g1[j] as i32 + if j == prvy_g1 { g2 as i32 } else { 0 };
                let prah = if j < 8 { if j == prvy_g1 { 3 } else { 2 } } else { 1 };
                let mut uroven = zaklad;
                if zaklad == prah {
                    let zv = self.zvysok(rice)? as i32;
                    uroven = zaklad.saturating_add(zv);
                    if uroven > 3 * (1 << rice) {
                        rice = (rice + 1).min(4);
                    }
                }
                let np = vyznamne[j] as usize;
                let (xc, yc) = ((xs << 2) + prechod_4[np].0 as usize, (ys << 2) + prechod_4[np].1 as usize);
                let zaporne = (znamienka >> (pocet - 1 - j)) & 1 == 1;
                let mut v = if zaporne { -uroven } else { uroven };
                if skryte {
                    suma = suma.saturating_add(uroven);
                    if j == pocet - 1 && suma % 2 == 1 {
                        v = -v;
                    }
                }
                self.koef[yc * n + xc] = v.clamp(-32768, 32767) as i16;
                max_x = max_x.max(xc);
                max_y = max_y.max(yc);
            }
        }
        Ok((preskocenie, max_x, max_y))
    }

    /// coeff_abs_level_remaining (9.3.3.11) s parametrom Rice.
    fn zvysok(&mut self, rice: u32) -> Vysledok<u32> {
        let mut pref = 0u32;
        while self.c.obchadzanie() == 1 {
            pref += 1;
            if pref > 32 {
                return Err(chyba("coeff_abs_level_remaining – príliš dlhá predpona"));
            }
        }
        if pref <= 3 {
            Ok((pref << rice) + self.c.obchadzanie_n(rice))
        } else {
            let dlzka = pref - 3 + rice;
            let suffix = if dlzka > 24 {
                let hore = self.c.obchadzanie_n(dlzka - 24);
                (hore << 24) | self.c.obchadzanie_n(24)
            } else {
                self.c.obchadzanie_n(dlzka)
            };
            Ok((((1u32 << (pref - 3)) + 2) << rice).wrapping_add(suffix).min(1 << 16))
        }
    }
}
