//! **H319 (A, 18. 12. 2026; posudok H314, nález K1): hardvérový dekodér HEVC na skutočnom obsahu.**
//!
//! Vlastný kodek HEVC v jadre (`sklenik_hevc.c`, jadro HEVC čipu S905X3) sa na krabičke doteraz overoval len tokmi
//! z blokov PCM s **vypnutým odblokovaním aj SAO** (`video.rs`). Obvod tak nikdy nedokázal, že správne robí
//! odblokovanie, SAO, transformáciu, vnútornú predikciu, zlomkový pohyb, snímky B, váženú predikciu a matice
//! kvantovania – presne tá slepá škvrna, ktorá pri H.264 skryla pruhy (toky PCM 8/8, skutočné x264 0/24, H310).
//!
//! Tu: toky x265 zo skúšobných médií (`film720`, `film1080`, `film1080_tazky`, `film1080_10b`; MD5 každého obrazu
//! v SEI) idú cez hardvér a každá snímka sa porovná **bod po bode** s vlastným softvérovým dekodérom
//! (`orchidea-hevc-dekoder`, v CI bitovo zhodný so sadou normy aj s MD5 týchto tokov). Softvérový dekodér pri tom
//! overuje MD5 zo SEI – čakaný obraz je teda overený priamo na krabičke a zhoda hardvéru s ním je zhoda s MD5.
//! Softvér dekóduje **priebežne** (obraz až vtedy, keď ho treba na porovnanie) – v pamäti je len niekoľko obrazov,
//! nie celý film.
//!
//! * **8 bitov:** snímka je presná, keď sa zhoduje každý bod jasu aj farby.
//! * **10 bitov:** obvod dáva NV12 s 8 bitmi. Nevieme, či pri 10 → 8 bitov **odreže** (v >> 2) alebo **zaokrúhli**
//!   ((v + 2) >> 2) – toky PCM to nerozlíšia (vzorky sú násobky 4). Porovnajú sa oba tvary a výsledok povie, ktorý
//!   obvod robí.
//! * **Pri nezhode** riadky v rámci CTB (ako H310 pri H.264 riadky makrobloku): počet odlišných bodov po riadkoch
//!   CTB, najväčší a priemerný rozdiel – ukáže hranu radu CTB (odblokovanie, SAO, zreťazenie odblokovania od
//!   šírky 1280), a pri ďalších snímkach, či chyba rastie cez referencie.
//!
//! Vlastný kód; rozbor syntaxe z balíka `orchidea-hevc` (H.265 7.3.1.2 hlavička NAL, 7.4.2.4.4 hranice
//! prístupových jednotiek, 7.3.2.2 SPS).

use crate::video::{chybne_riadky_bloku, rozdiely_po_riadkoch_bloku};
use orchidea_hevc::{Sps, jednotky_annex_b, rbsp};
use orchidea_hevc_dekoder::{Dekoder, Vystup};
use std::collections::VecDeque;
use std::sync::Mutex;

/// Typ jednotky NAL z prvého bajtu hlavičky (H.265 7.3.1.2).
fn typ_nal(nal: &[u8]) -> u8 {
    nal.first().map_or(63, |b| (b >> 1) & 0x3F)
}

/// Rez (VCL) s `first_slice_segment_in_pic_flag` = 1 – prvý rez obrazu (7.3.6.1: prvý bit za hlavičkou NAL).
fn prvy_rez_obrazu(nal: &[u8]) -> bool {
    typ_nal(nal) < 32 && nal.get(2).is_some_and(|b| b & 0x80 != 0)
}

/// Prístupové jednotky toku HEVC (Annex B) – jedna jednotka = jeden buffer dekodéra (meson-vdec páruje časové značky
/// podľa polohy v toku). Nová jednotka začína za rezom predošlej pri (H.265 7.4.2.4.4): oddeľovači (AUD 35), VPS,
/// SPS, PPS (32–34), predponovom SEI (39), vyhradených typoch 41–44 a 48–55, alebo pri prvom reze ďalšieho obrazu.
/// Príponové SEI (40 – x265 doň dáva MD5 obrazu), koniec sekvencie a toku (36, 37) a výplň (38) patria k obrazu
/// pred nimi. Jednotky NAL dostanú štartovací kód 00 00 00 01.
pub fn jednotky_hevc(tok: &[u8]) -> Vec<Vec<u8>> {
    let mut jednotky: Vec<Vec<u8>> = Vec::new();
    let mut teraz: Vec<u8> = Vec::new();
    let mut ma_obraz = false;
    for nal in jednotky_annex_b(tok) {
        let t = typ_nal(nal);
        let zacina = matches!(t, 32..=35 | 39 | 41..=44 | 48..=55) || prvy_rez_obrazu(nal);
        if ma_obraz && zacina {
            jednotky.push(std::mem::take(&mut teraz));
            ma_obraz = false;
        }
        teraz.extend_from_slice(&[0, 0, 0, 1]);
        teraz.extend_from_slice(nal);
        ma_obraz |= t < 32;
    }
    if !teraz.is_empty() {
        jednotky.push(teraz);
    }
    jednotky
}

/// Čo o toku povie prvý SPS: zobrazený rozmer, bity jasu a veľkosť CTB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopisToku {
    pub sirka: usize,
    pub vyska: usize,
    pub bitov: u32,
    pub ctb: usize,
    /// obrazov v toku (rezy s `first_slice_segment_in_pic_flag`)
    pub obrazov: usize,
}

/// Popis toku z prvého platného SPS a počtu obrazov; `None`, keď tok SPS nemá.
pub fn popis_toku(tok: &[u8]) -> Option<PopisToku> {
    let jednotky = jednotky_annex_b(tok);
    let sps = jednotky
        .iter()
        .filter(|n| typ_nal(n) == 33 && n.len() > 2)
        .find_map(|n| Sps::citaj(&rbsp(&n[2..])).ok())?;
    let (w, h) = sps.zobrazene_rozmery();
    Some(PopisToku {
        sirka: w as usize,
        vyska: h as usize,
        bitov: sps.bity_jasu.max(sps.bity_farby),
        ctb: 1usize << sps.log2_ctb,
        obrazov: jednotky.iter().filter(|n| prvy_rez_obrazu(n)).count(),
    })
}

/// Ako obvod zmenší 10 bitov na 8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zmensenie {
    /// v >> (bity − 8)
    Odrezanie,
    /// (v + polovica) >> (bity − 8), najviac 255
    Zaokruhlenie,
}

/// Obraz softvérového dekodéra ako 8-bitové roviny Y, Cb, Cr (orezané oknom SPS).
fn roviny_8(o: &Vystup, z: Zmensenie) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let [l, p, h, d] = o.okno();
    let (w, v) = (o.sirka().saturating_sub(l + p), o.vyska().saturating_sub(h + d));
    let (ny, nc) = (w * v, w.div_ceil(2) * v.div_ceil(2));
    let mut b = Vec::new();
    o.zapis_yuv(&mut b);
    let mut vzorky: Vec<u8> = if o.bajtov_na_vzorku() == 1 {
        b
    } else {
        let (bj, bf) = o.bitova_hlbka();
        b.chunks_exact(2)
            .enumerate()
            .map(|(i, c)| {
                let x = u32::from(u16::from_le_bytes([c[0], c[1]]));
                let posun = if i < ny { bj } else { bf }.saturating_sub(8);
                match z {
                    Zmensenie::Odrezanie => (x >> posun).min(255) as u8,
                    Zmensenie::Zaokruhlenie => ((x + ((1 << posun) >> 1)) >> posun).min(255) as u8,
                }
            })
            .collect()
    };
    vzorky.resize(ny + 2 * nc, 0);
    let cr = vzorky.split_off(ny + nc);
    let cb = vzorky.split_off(ny);
    (vzorky, cb, cr)
}

/// Počet odlišných bodov a prvý rozdiel (riadok, stĺpec, čakané, prišlo) roviny šírky `sirka`.
fn rozdiel(cakane: &[u8], prislo: &[u8], sirka: usize) -> (usize, Option<(usize, usize, u8, u8)>) {
    let mut prvy = None;
    let mut n = cakane.len().abs_diff(prislo.len());
    for (i, (&a, &b)) in cakane.iter().zip(prislo).enumerate() {
        if a != b {
            n += 1;
            prvy.get_or_insert((i / sirka.max(1), i % sirka.max(1), a, b));
        }
    }
    (n, prvy)
}

/// Porovnanie jednej snímky hardvéru s obrazom softvérového dekodéra.
#[derive(Debug, Clone, PartialEq)]
pub struct Zhoda {
    pub presna: bool,
    /// odlišných bodov (jas + farba) voči bližšiemu tvaru
    pub bodov: usize,
    /// popis prvej chyby s riadkami v rámci CTB (len na požiadanie)
    pub chyba: Option<String>,
}

struct Stav {
    dekoder: Option<Dekoder>,
    /// jednotky NAL toku (bez štartovacích kódov), ktoré softvérový dekodér ešte nedostal
    nal: VecDeque<Vec<u8>>,
    /// dekódované obrazy v poradí zobrazenia, ktoré ešte nikto neporovnal
    rad: VecDeque<Vystup>,
    /// index obrazu na čele radu
    dalsi: usize,
    /// 10 bitov: snímky zhodné s odrezaním a so zaokrúhlením
    odrezanych: usize,
    zaokruhlenych: usize,
    porovnanych: usize,
    presnych: usize,
    /// výsledok overenia MD5 softvérového dekodéra (po konci toku)
    md5: Option<(usize, usize, usize, usize)>,
}

/// Čakaný obraz skutočného toku HEVC z vlastného softvérového dekodéra – dekóduje priebežne, ako hardvér vracia
/// snímky. Snímky sa pýtajú v poradí (0, 1, 2 …).
pub struct CakaneSw {
    popis: PopisToku,
    stav: Mutex<Stav>,
}

impl CakaneSw {
    /// `None`, keď tok nemá SPS alebo žiadny obraz. `vlakien` – vlákna softvérového dekodéra (chladný systém:
    /// popri hardvérovom dekodéri stačia 2).
    pub fn novy(tok: &[u8], vlakien: usize) -> Option<CakaneSw> {
        let popis = popis_toku(tok).filter(|p| p.obrazov > 0 && p.sirka > 0 && p.vyska > 0)?;
        Some(CakaneSw {
            popis,
            stav: Mutex::new(Stav {
                dekoder: Some(Dekoder::novy().s_vlaknami(vlakien)),
                nal: jednotky_annex_b(tok).into_iter().map(<[u8]>::to_vec).collect(),
                rad: VecDeque::new(),
                dalsi: 0,
                odrezanych: 0,
                zaokruhlenych: 0,
                porovnanych: 0,
                presnych: 0,
                md5: None,
            }),
        })
    }

    pub fn popis(&self) -> PopisToku {
        self.popis
    }

    fn stav(&self) -> std::sync::MutexGuard<'_, Stav> {
        self.stav.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Porovná snímku `i` hardvéru (roviny bez zarovnania, zobrazený rozmer) s obrazom softvérového dekodéra.
    pub fn porovnaj_snimku(&self, i: usize, y: &[u8], cb: &[u8], cr: &[u8], podrobne: bool) -> Zhoda {
        let mut s = self.stav();
        let Some(obraz) = s.obraz(i) else {
            return Zhoda {
                presna: false,
                bodov: y.len() + cb.len() + cr.len(),
                chyba: podrobne.then(|| format!("snímka {}: softvérový dekodér taký obraz nevydal", i + 1)),
            };
        };
        let (w, ctb) = (self.popis.sirka, self.popis.ctb);
        let desat = obraz.bajtov_na_vzorku() > 1;
        let tvary: &[Zmensenie] =
            if desat { &[Zmensenie::Odrezanie, Zmensenie::Zaokruhlenie] } else { &[Zmensenie::Odrezanie] };
        let mut najlepsi: Option<(usize, String)> = None;
        let mut presna = false;
        for &z in tvary {
            let (sy, scb, scr) = roviny_8(&obraz, z);
            let (ny, prvy_y) = rozdiel(&sy, y, w);
            let (nb, prvy_b) = rozdiel(&scb, cb, w.div_ceil(2));
            let (nr, prvy_r) = rozdiel(&scr, cr, w.div_ceil(2));
            let bodov = ny + nb + nr;
            if bodov == 0 {
                presna = true;
                if desat {
                    match z {
                        Zmensenie::Odrezanie => s.odrezanych += 1,
                        Zmensenie::Zaokruhlenie => s.zaokruhlenych += 1,
                    }
                }
                continue;
            }
            if najlepsi.as_ref().is_some_and(|(n, _)| *n <= bodov) {
                continue;
            }
            let text = if podrobne {
                let (rovina, (r, st, a, b)) = prvy_y
                    .map(|p| ("Y", p))
                    .or(prvy_b.map(|p| ("Cb", p)))
                    .or(prvy_r.map(|p| ("Cr", p)))
                    .unwrap_or(("Y", (0, 0, 0, 0)));
                format!(
                    "snímka {} POC {} {rovina} riadok {r} stĺpec {st}: {a} → {b} (odlišných bodov Y {ny}, Cb {nb}, \
                     Cr {nr}{}; chybné riadky CTB {ctb} Y {}, Cb {}; Y {}; Cb {}",
                    i + 1,
                    obraz.poc(),
                    if desat {
                        match z {
                            Zmensenie::Odrezanie => "; proti odrezaniu 10 → 8",
                            Zmensenie::Zaokruhlenie => "; proti zaokrúhleniu 10 → 8",
                        }
                    } else {
                        ""
                    },
                    chybne_riadky_bloku(&sy, y, w, ctb),
                    chybne_riadky_bloku(&scb, cb, w.div_ceil(2), ctb / 2),
                    rozdiely_po_riadkoch_bloku(&sy, y, w, ctb),
                    rozdiely_po_riadkoch_bloku(&scb, cb, w.div_ceil(2), ctb / 2),
                )
            } else {
                String::new()
            };
            najlepsi = Some((bodov, text));
        }
        s.porovnanych += 1;
        if presna {
            s.presnych += 1;
            return Zhoda { presna: true, bodov: 0, chyba: None };
        }
        let (bodov, text) = najlepsi.unwrap_or_default();
        Zhoda { presna: false, bodov, chyba: podrobne.then_some(text) }
    }

    /// Riadky do záznamu po skúške: overenie čakaného obrazu (MD5 zo SEI) a pri 10 bitoch, ako obvod zmenšuje na
    /// 8 bitov. Softvérový dekodér pri tom dokončí zvyšok toku (MD5 všetkých obrazov).
    pub fn zaver(&self) -> Vec<String> {
        let mut s = self.stav();
        s.dokonci();
        let mut v = Vec::new();
        if let Some((obrazov, zhoda, nezhoda, bez)) = s.md5 {
            v.push(format!(
                "čakaný obraz: softvérový dekodér {obrazov} obrazov, MD5 zo SEI zhodné {zhoda}, nezhodné {nezhoda}, \
                 bez odtlačku {bez}{}",
                if nezhoda == 0 && zhoda == obrazov && obrazov == self.popis.obrazov {
                    " – overený"
                } else {
                    " – NEOVERENÝ (výsledok hardvéru proti nemu neplatí)"
                }
            ));
        }
        if self.popis.bitov > 8 {
            let verdikt = match (s.odrezanych, s.zaokruhlenych, s.porovnanych) {
                (_, _, 0) => "nezistené (žiadna snímka)",
                (o, z, n) if o == n && z < n => "obvod ODREZÁVA (v >> 2)",
                (o, z, n) if z == n && o < n => "obvod ZAOKRÚHĽUJE ((v + 2) >> 2)",
                (o, z, n) if o == n && z == n => "nedá sa rozlíšiť (oba tvary rovnaké)",
                _ => "ani jeden tvar nesedí na všetky snímky",
            };
            v.push(format!(
                "{} → 8 bitov: zhodných s odrezaním {}/{}, so zaokrúhlením {}/{} – {verdikt}",
                self.popis.bitov, s.odrezanych, s.porovnanych, s.zaokruhlenych, s.porovnanych
            ));
        }
        v
    }
}

impl Stav {
    /// Obraz `i` v poradí zobrazenia – softvér dekóduje, kým ho nemá. Obrazy sa pýtajú v poradí.
    fn obraz(&mut self, i: usize) -> Option<Vystup> {
        if i < self.dalsi {
            return None;
        }
        while self.dalsi + self.rad.len() <= i {
            if !self.krok() {
                return None;
            }
        }
        while self.dalsi < i {
            self.rad.pop_front();
            self.dalsi += 1;
        }
        self.dalsi += 1;
        self.rad.pop_front()
    }

    /// Jedna jednotka NAL do softvérového dekodéra (alebo koniec toku); `false`, keď už nič nepríde.
    fn krok(&mut self) -> bool {
        let Some(d) = self.dekoder.as_mut() else { return false };
        match self.nal.pop_front() {
            Some(n) => self.rad.extend(d.nal(&n)),
            None => {
                self.rad.extend(d.koniec());
                let st = &d.statistika;
                self.md5 = Some((st.obrazov, st.zhoda, st.nezhoda.len(), st.bez_odtlacku));
                self.dekoder = None;
            }
        }
        true
    }

    /// Dekóduje zvyšok toku (obrazy sa zahodia) – úplné overenie MD5.
    fn dokonci(&mut self) {
        while self.krok() {
            self.dalsi += self.rad.len();
            self.rad.clear();
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::video::{Obraz, hevc_gop, hevc_gop_10, vzor};

    fn tok_gop(desat: bool) -> (Vec<Vec<u8>>, Vec<Obraz>) {
        let obrazy: Vec<Obraz> = (0..8).map(|n| vzor(320, 240, n)).collect();
        if desat { hevc_gop_10(&obrazy, 4, Some(25)) } else { hevc_gop(&obrazy, 4, Some(25)) }
    }

    /// Prístupové jednotky: spojený tok sa rozdelí späť presne na jednotky generátora (sady parametrov pred IDR,
    /// EOS a EOB pri poslednom obraze); príponové SEI ostáva pri svojom obraze, predponové začína nový.
    #[test]
    fn h319_jednotky_hevc() {
        let (toky, cakane) = tok_gop(false);
        let spolu = toky.concat();
        assert_eq!(jednotky_hevc(&spolu), toky);
        let p = popis_toku(&spolu).unwrap();
        assert_eq!(p, PopisToku { sirka: 320, vyska: 240, bitov: 8, ctb: 16, obrazov: cakane.len() });
        assert_eq!(popis_toku(&tok_gop(true).0.concat()).unwrap().bitov, 10);
        assert!(popis_toku(&[0, 0, 1, 0x02, 0x01, 0x80]).is_none(), "bez SPS");

        // rez, príponové SEI (40), predponové SEI (39), rez, AUD (35), rez s first_slice = 0 a ďalší prvý rez
        let nal = |typ: u8, prvy: u8| vec![0, 0, 0, 1, typ << 1, 1, prvy, 0x55];
        let tok = [
            nal(1, 0x80),
            nal(40, 0),
            nal(39, 0),
            nal(1, 0x80),
            nal(35, 0),
            nal(1, 0x80),
            nal(1, 0),
            nal(1, 0x80),
        ]
        .concat();
        let typy: Vec<Vec<u8>> = jednotky_hevc(&tok)
            .iter()
            .map(|j| jednotky_annex_b(j).iter().map(|n| typ_nal(n)).collect())
            .collect();
        assert_eq!(typy, vec![vec![1, 40], vec![39, 1], vec![35, 1, 1], vec![1]]);
    }

    /// Softvérový dekodér dá presne obraz generátora (8 aj 10 bitov) a chyba v spodných riadkoch radu CTB sa
    /// ukáže s riadkami v rámci CTB.
    #[test]
    fn h319_cakane_zo_softveroveho_dekodera() {
        for desat in [false, true] {
            let (toky, cakane) = tok_gop(desat);
            let sw = CakaneSw::novy(&toky.concat(), 1).unwrap();
            for (i, o) in cakane.iter().enumerate() {
                let z = sw.porovnaj_snimku(i, &o.y, &o.cb, &o.cr, true);
                assert!(z.presna, "{desat} snímka {i}: {:?}", z.chyba);
            }
            // za koncom toku už obraz nie je
            assert!(
                !sw.porovnaj_snimku(cakane.len(), &cakane[0].y, &cakane[0].cb, &cakane[0].cr, false).presna
            );
            let zaver = sw.zaver().join(" | ");
            // vlastné toky PCM odtlačok MD5 v SEI nemajú
            assert!(
                zaver.contains(
                    "softvérový dekodér 8 obrazov, MD5 zo SEI zhodné 0, nezhodné 0, bez odtlačku 8"
                ),
                "{zaver}"
            );
            if desat {
                // PCM 8 b v 10-bitovom toku: násobky 4 – odrezanie a zaokrúhlenie dajú to isté
                assert!(
                    zaver.contains("zhodných s odrezaním 8/8, so zaokrúhlením 8/8 – nedá sa rozlíšiť"),
                    "{zaver}"
                );
            }
        }

        let (toky, cakane) = tok_gop(false);
        let sw = CakaneSw::novy(&toky.concat(), 1).unwrap();
        // „hardvér“ kazí posledné 3 riadky každého radu CTB (16) o 2 – ako odblokovanie hrany pod nimi
        let mut y = cakane[0].y.clone();
        for r in (0..240).filter(|r| r % 16 >= 13) {
            for b in &mut y[r * 320..(r + 1) * 320] {
                *b = b.wrapping_add(2);
            }
        }
        let z = sw.porovnaj_snimku(0, &y, &cakane[0].cb, &cakane[0].cr, true);
        assert!(!z.presna);
        assert_eq!(z.bodov, 15 * 3 * 320);
        let t = z.chyba.unwrap();
        assert!(t.starts_with("snímka 1 POC 0 Y riadok 13 stĺpec 0: "), "{t}");
        assert!(t.contains("chybné riadky CTB 16 Y 13–15, Cb žiadne"), "{t}");
        assert!(
            t.contains("Y body po riadkoch bloku 0/0/0/0/0/0/0/0/0/0/0/0/0/4800/4800/4800; rozdiel najviac"),
            "{t}"
        );
        // preskočená snímka: softvér dekóduje ďalej a pýtaný obraz dá správne
        assert!(sw.porovnaj_snimku(5, &cakane[5].y, &cakane[5].cb, &cakane[5].cr, false).presna);
        // späť sa už nedá
        assert!(!sw.porovnaj_snimku(2, &cakane[2].y, &cakane[2].cb, &cakane[2].cr, false).presna);
    }

    /// 10 → 8 bitov: odrezanie a zaokrúhlenie sa rozlíšia na vzorkách, ktoré nie sú násobkom 4.
    #[test]
    fn h319_odrezanie_alebo_zaokruhlenie() {
        // 10-bitové hodnoty 0, 1, 2, 3, 1022, 1023 → odrezanie 0, 0, 0, 0, 255, 255; zaokrúhlenie 0, 0, 1, 1, 255, 255
        let zmensi = |x: u32, z| match z {
            Zmensenie::Odrezanie => (x >> 2).min(255) as u8,
            Zmensenie::Zaokruhlenie => ((x + 2) >> 2).min(255) as u8,
        };
        let h = [0u32, 1, 2, 3, 1022, 1023];
        assert_eq!(h.map(|x| zmensi(x, Zmensenie::Odrezanie)), [0, 0, 0, 0, 255, 255]);
        assert_eq!(h.map(|x| zmensi(x, Zmensenie::Zaokruhlenie)), [0, 0, 1, 1, 255, 255]);
        assert_eq!(rozdiel(&[1, 2, 3, 4], &[1, 9, 3, 7], 2), (2, Some((0, 1, 2, 9))));
        assert_eq!(rozdiel(&[1, 2, 3], &[1], 2), (2, None));
    }

    /// Skutočné toky x265 s MD5 v SEI z `SKLENIK_HEVC_TOKY` (CI: skúšobné médiá `hevc/*.hevc`): softvérový obraz
    /// má overené MD5 všetkých obrazov, počet prístupových jednotiek sedí s počtom obrazov a pri Main 10 sa
    /// odrezanie od zaokrúhlenia naozaj líši (skúška na krabičke to teda rozlíši).
    #[test]
    #[ignore]
    fn h319_toky_x265_cakany_obraz() {
        let Ok(priecinok) = std::env::var("SKLENIK_HEVC_TOKY") else { return };
        let mut toky: Vec<_> = std::fs::read_dir(&priecinok)
            .unwrap()
            .flatten()
            .map(|z| z.path())
            .filter(|p| p.extension().is_some_and(|e| e == "hevc"))
            .collect();
        toky.sort();
        assert!(!toky.is_empty(), "žiadny tok v {priecinok}");
        for t in toky {
            let meno = t.file_name().unwrap().to_string_lossy().into_owned();
            let tok = std::fs::read(&t).unwrap();
            let p = popis_toku(&tok).unwrap();
            let jednotky = jednotky_hevc(&tok);
            assert_eq!(jednotky.len(), p.obrazov, "{meno}: jedna prístupová jednotka na obraz");
            assert_eq!(
                jednotky.concat().len(),
                tok.len() + jednotky_annex_b(&tok).len() * 4 - tok_start_kody(&tok)
            );
            let sw = CakaneSw::novy(&tok, 2).unwrap();
            // „hardvér“, ktorý odrezáva: prvé 4 obrazy z druhého softvérového dekodéra
            let mut d = Dekoder::novy().s_vlaknami(2);
            let mut obrazy = Vec::new();
            for n in jednotky_annex_b(&tok) {
                obrazy.extend(d.nal(n));
                if obrazy.len() >= 4 {
                    break;
                }
            }
            let mut lisi_sa = false;
            for (i, o) in obrazy.iter().take(4).enumerate() {
                let (y, cb, cr) = roviny_8(o, Zmensenie::Odrezanie);
                lisi_sa |= roviny_8(o, Zmensenie::Zaokruhlenie).0 != y;
                assert_eq!(y.len(), p.sirka * p.vyska, "{meno}");
                assert!(sw.porovnaj_snimku(i, &y, &cb, &cr, true).presna, "{meno}: snímka {i}");
            }
            let zaver = sw.zaver();
            assert!(zaver[0].ends_with("– overený"), "{meno}: {}", zaver[0]);
            if p.bitov > 8 {
                assert!(lisi_sa, "{meno}: odrezanie a zaokrúhlenie sa majú líšiť");
                assert!(
                    zaver[1].contains("zhodných s odrezaním 4/4, so zaokrúhlením 0/4 – obvod ODREZÁVA"),
                    "{meno}: {}",
                    zaver[1]
                );
            }
            println!(
                "H319_X265 tok={meno} {}x{} bitov={} ctb={} obrazov={} | {}",
                p.sirka,
                p.vyska,
                p.bitov,
                p.ctb,
                p.obrazov,
                zaver.join(" | ")
            );
        }
    }

    /// Bajty štartovacích kódov toku (3 alebo 4 na jednotku NAL) a nuly na konci jednotiek.
    fn tok_start_kody(tok: &[u8]) -> usize {
        tok.len() - jednotky_annex_b(tok).iter().map(|n| n.len()).sum::<usize>()
    }
}
