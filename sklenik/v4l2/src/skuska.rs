//! Skúška dekodéra bit po bite (R165): presne známe toky do OUTPUT, každá snímka z CAPTURE (pamäť buffra
//! namapovaná do procesu) sa porovná s čakaným výsledkom. Čakaný výsledok dodá volajúci cez `Cakane` – KLÍČ ho má
//! z vlastného generátora tokov s presne známym obrazom alebo z odtlačkov snímok od rozhodcu v CI.

use crate::NV12M;
use crate::dekoder::{Buf, format, mapuj, otvor, prud, vyber, zarad, ziadaj};
use crate::sys;
use crate::uapi::*;
use std::io;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

/// Výsledok skúšky dekodéra.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Vysledok {
    /// dekódovaných snímok
    pub snimok: usize,
    /// z nich presných (bit po bite)
    pub presnych: usize,
    /// prvá odchýlka (snímka, rovina, riadok, stĺpec, čakané → dekódované)
    pub prva_chyba: Option<String>,
    /// čas od spustenia po poslednú snímku
    pub ms: u64,
    /// rozmery hlásené dekodérom
    pub rozmer: (u32, u32),
    /// zmien zdroja (udalosť SOURCE_CHANGE)
    pub zmien: u32,
    /// R225: ku každému výstupu najbližší vzor (index, počet odlišných bodov) – ukáže vynechané, zdvojené alebo
    /// prehodené snímky a posun, nielen „0/8 presne“
    pub poradie: Vec<(usize, usize, i64)>,
    /// R246: výstupné buffre pripravené bez udalosti zmeny zdroja (dekodér ju do 1 s neohlásil)
    pub bez_udalosti: bool,
}

impl Vysledok {
    pub fn popis(&self, cakanych: usize) -> String {
        let mut t = format!(
            "{}/{} snímok presne, {} ms, {}×{}",
            self.presnych, cakanych, self.ms, self.rozmer.0, self.rozmer.1
        );
        if self.snimok != cakanych {
            t += &format!(" (dekódovaných {})", self.snimok);
        }
        if self.bez_udalosti {
            t += " · výstupy bez udalosti zmeny zdroja (po 1 s, R246)";
        }
        if let Some(c) = &self.prva_chyba {
            t += &format!(" – prvá chyba: {c}");
        }
        if self.presnych < self.snimok && !self.poradie.is_empty() {
            let p: Vec<String> = self
                .poradie
                .iter()
                .enumerate()
                .map(|(i, &(vzor, chyb, jednotka))| {
                    let zhoda = if chyb == 0 { "✓".to_string() } else { format!("({chyb})") };
                    format!("{}[tok {jednotka}]→{}{zhoda}", i + 1, vzor + 1)
                })
                .collect();
            t += &format!(" · výstup[časová značka = číslo jednotky toku]→najbližší vzor: {}", p.join(" "));
        }
        t
    }
}

/// Snímky NV12 z dekodéra.
struct Vystupy {
    bufy: Vec<Buf>,
    sirka: u32,
    vyska: u32,
    riadok_y: u32,
    riadok_uv: u32,
    /// H252: posun farby v jednom buffri (NV12) – riadok jasu × výška buffra
    posun_uv: u32,
}

fn priprav_vystupy(fd: i32) -> io::Result<Vystupy> {
    let f = format(fd, VYSTUP)?;
    let mut min = Ovladanie { id: MIN_BUFFROV_VYSTUPU, hodnota: 0 };
    let min = if sys::ioctl_struct(fd, G_CTRL, &mut min).is_ok() { min.hodnota.max(1) as u32 } else { 2 };
    let pocet = ziadaj(fd, VYSTUP, (min + 2).max(4))?;
    let rovin = (f.mp.pocet_rovin as usize).clamp(1, 2);
    let bufy = mapuj(fd, VYSTUP, pocet, rovin)?;
    for (i, b) in bufy.iter().enumerate() {
        zarad(fd, VYSTUP, i as u32, b, &[], 0)?;
    }
    prud(fd, VYSTUP, true)?;
    // H252: NV12 s jednou rovinou má farbu s riadkom jasu (predtým šírka – RPi 400 720×576: „UV 720 B“ pri 736)
    let r = crate::dekoder::rozlozenie_bez_kontroly(
        f.mp.sirka,
        f.mp.vyska,
        rovin,
        [(f.mp.roviny[0].velkost, f.mp.roviny[0].riadok), (f.mp.roviny[1].velkost, f.mp.roviny[1].riadok)],
    );
    Ok(Vystupy {
        bufy,
        sirka: f.mp.sirka,
        vyska: f.mp.vyska,
        riadok_y: r.riadok[0],
        riadok_uv: r.riadok[1],
        posun_uv: r.posun_uv,
    })
}

/// Porovnanie jednej dekódovanej snímky s čakaným výsledkom.
#[derive(Debug)]
pub struct Porovnanie {
    pub presna: bool,
    /// R225: najbližšia čakaná snímka a miera rozdielu (body alebo rady makroblokov)
    pub najblizsi: (usize, usize),
    /// popis prvej chyby (len pri `podrobne`)
    pub chyba: Option<String>,
}

/// Čakaný výsledok skúšky: presne známe obrazy vlastných tokov alebo odtlačky snímok od rozhodcu (A13, x264).
pub trait Cakane {
    fn rozmer(&self) -> (usize, usize);
    fn pocet(&self) -> usize;
    fn porovnaj(&self, i: usize, y: &[u8], cb: &[u8], cr: &[u8], podrobne: bool) -> Porovnanie;
}

/// Skúška dekodéra s ľubovoľným čakaným výsledkom (vzory alebo odtlačky snímok): pošle prístupové jednotky
/// `jednotky` (formát `fourcc`) a porovná vrátené snímky s `cakane` bit po bite. Najviac `limit` času; dekodér sa
/// vždy zastaví a uvoľní. `po_udalosti` = výstupné buffre až po udalosti zmeny zdroja (R246).
pub fn skus_s<C: Cakane + ?Sized>(
    cesta: &str,
    fourcc: u32,
    jednotky: &[Vec<u8>],
    cakane: &C,
    limit: Duration,
    po_udalosti: bool,
) -> io::Result<Vysledok> {
    let subor = otvor(cesta)?;
    let fd = subor.as_raw_fd();
    let (sirka, vyska) = cakane.rozmer();
    let (sirka, vyska) = (sirka as u32, vyska as u32);
    let najvacsia = jednotky.iter().map(|j| j.len()).max().unwrap_or(0) as u32;

    // vstup: komprimovaný tok, jedna rovina
    let mut f = Format { typ: VSTUP, _vypln: 0, mp: FormatObrazu::default(), zvysok: [0; 8] };
    f.mp.sirka = sirka;
    f.mp.vyska = vyska;
    f.mp.fourcc = fourcc;
    f.mp.pocet_rovin = 1;
    f.mp.roviny[0].velkost = (najvacsia + 4096).max(1 << 20);
    sys::ioctl_struct(fd, S_FMT, &mut f)?;
    // výstup: NV12 v dvoch rovinách
    let mut f = Format { typ: VYSTUP, _vypln: 0, mp: FormatObrazu::default(), zvysok: [0; 8] };
    f.mp.sirka = sirka;
    f.mp.vyska = vyska;
    f.mp.fourcc = NV12M;
    f.mp.pocet_rovin = 2;
    sys::ioctl_struct(fd, S_FMT, &mut f)?;
    for typ in [UDALOST_ZMENA_ZDROJA, UDALOST_EOS] {
        let mut o = Odber { typ, ..Default::default() };
        sys::ioctl_struct(fd, SUBSCRIBE_EVENT, &mut o)?;
    }

    let pocet_vstupov = ziadaj(fd, VSTUP, 2)?;
    let mut vstupy = mapuj(fd, VSTUP, pocet_vstupov, 1)?;
    let mut volne: Vec<u32> = (0..pocet_vstupov).collect();
    // R246: výstupné buffre až po udalosti zmeny zdroja – postup normy V4L2 pre stavový dekodér (najprv tok,
    // dekodér rozoberie hlavičky a ohlási rozmery a počet snímok, potom výstupy). Predtým boli pripravené vopred
    // a pri malých snímkach (Intra 16×16 DC, 0,7–4 KB) dekodér zapísal 1. snímku ešte do starých buffrov, ktoré
    // klient pri zmene zdroja uvoľnil → 1. snímka celá zlá (Odroid C4 27. 11., ostatné presné).
    // `po_udalosti` = false: výstupy vopred ako doteraz (HEVC, kým B nedokončí koniec toku – jedna zmena naraz).
    let mut vystupy: Option<Vystupy> = if po_udalosti { None } else { Some(priprav_vystupy(fd)?) };
    let mut vstup_od: Option<Instant> = None;

    let start = Instant::now();
    let mut v = Vysledok::default();
    let mut dalsia = 0usize;
    let mut zastaveny = false;
    let mut prud_vstupu = false;
    let mut chyba: Option<io::Error> = None;

    'hlavna: while start.elapsed() < limit && v.snimok < cakane.pocet() {
        // tok do dekodéra – kým sú voľné buffre
        while dalsia < jednotky.len() {
            let Some(i) = volne.pop() else { break };
            let tok = &jednotky[dalsia];
            let buf = &mut vstupy[i as usize];
            if tok.len() > buf.dlzky[0] as usize {
                chyba = Some(io::Error::new(io::ErrorKind::InvalidInput, "tok je väčší ako buffer dekodéra"));
                break 'hlavna;
            }
            buf.mapy[0].bajty()[..tok.len()].copy_from_slice(tok);
            if let Err(e) = zarad(fd, VSTUP, i, buf, &[tok.len() as u32], dalsia as i64 + 1) {
                chyba = Some(e);
                break 'hlavna;
            }
            dalsia += 1;
            if !prud_vstupu {
                if let Err(e) = prud(fd, VSTUP, true) {
                    chyba = Some(e);
                    break 'hlavna;
                }
                prud_vstupu = true;
                vstup_od = Some(Instant::now());
            }
        }
        // R246: dekodér zmenu zdroja do 1 s neohlásil – výstupy aj tak (inak by skúška stála)
        if vystupy.is_none() && vstup_od.is_some_and(|t| t.elapsed() >= Duration::from_secs(1)) {
            match priprav_vystupy(fd) {
                Ok(n) => {
                    vystupy = Some(n);
                    v.bez_udalosti = true;
                }
                Err(e) => {
                    chyba = Some(e);
                    break 'hlavna;
                }
            }
        }
        // všetko odoslané → dekodér nech vydá aj zvyšné snímky (R246: až keď beží aj výstup – inak ovládač
        // príkaz STOP ignoruje a zvyšok by nevyprázdnil)
        if dalsia == jednotky.len() && !zastaveny && prud_vstupu && vystupy.is_some() {
            let mut p = PrikazDekodera { prikaz: PRIKAZ_STOP, ..Default::default() };
            let _ = sys::ioctl_struct(fd, DECODER_CMD, &mut p);
            zastaveny = true;
        }
        let zostava = limit.saturating_sub(start.elapsed()).as_millis() as u64;
        let r = match sys::cakaj_na(fd, 1 | 2 | 4, zostava.min(if vystupy.is_none() { 50 } else { 500 })) {
            Ok(r) => r,
            Err(e) => {
                chyba = Some(e);
                break;
            }
        };
        // R246: bez výstupu poll hlási chybu hneď (žiadny buffer v rade) – nečakať naprázdno v slučke
        if vystupy.is_none() && r & 2 == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        // udalosti: zmena zdroja (rozmery / počet snímok, ktoré dekodér potrebuje)
        if r & 2 != 0 {
            let mut u = Udalost {
                typ: 0,
                _vypln: 0,
                data: [0; 8],
                cakajuce: 0,
                poradie: 0,
                cas_s: 0,
                cas_ns: 0,
                id: 0,
                rezerva: [0; 8],
                _vypln2: 0,
            };
            while sys::ioctl_raz(fd, DQEVENT, &mut u).is_ok() {
                if u.typ == UDALOST_ZMENA_ZDROJA {
                    v.zmien += 1;
                    if vystupy.is_some() {
                        let _ = prud(fd, VYSTUP, false);
                        drop(vystupy.take());
                        let _ = ziadaj(fd, VYSTUP, 0);
                    }
                    match priprav_vystupy(fd) {
                        Ok(n) => vystupy = Some(n),
                        Err(e) => {
                            chyba = Some(e);
                            break 'hlavna;
                        }
                    }
                }
                if u.typ == UDALOST_EOS && v.snimok >= cakane.pocet() {
                    break 'hlavna;
                }
            }
        }
        // vrátené buffre toku
        while let Ok(Some((i, _, _, _, _))) = vyber(fd, VSTUP, 1) {
            volne.push(i);
        }
        // hotové snímky
        if let Some(vy) = vystupy.as_mut() {
            loop {
                let (i, priznaky, _, cas, _) = match vyber(fd, VYSTUP, vy.bufy[0].mapy.len()) {
                    Ok(Some(x)) => x,
                    Ok(None) => break,
                    Err(e) => {
                        chyba = Some(e);
                        break 'hlavna;
                    }
                };
                let posledny = priznaky & BUF_POSLEDNY != 0;
                let buf = &mut vy.bufy[i as usize];
                let obsah = buf.dlzky[0] > 0 && priznaky & BUF_CHYBA == 0;
                if obsah && v.snimok < cakane.pocet() {
                    v.rozmer = (vy.sirka, vy.vyska);
                    let (cs, cv) = cakane.rozmer();
                    let (y, cb, cr) = rozbal_nv12(
                        buf,
                        cs,
                        cv,
                        (vy.riadok_y as usize, vy.riadok_uv as usize, vy.posun_uv as usize),
                    );
                    let p = cakane.porovnaj(v.snimok, &y, &cb, &cr, v.prva_chyba.is_none());
                    if v.poradie.len() < 16 {
                        v.poradie.push((p.najblizsi.0, p.najblizsi.1, cas));
                    }
                    if p.presna {
                        v.presnych += 1;
                    } else if v.prva_chyba.is_none() {
                        v.prva_chyba = p
                            .chyba
                            .map(|c| format!("{c}; riadok Y {} B, UV {} B)", vy.riadok_y, vy.riadok_uv));
                    }
                    v.snimok += 1;
                    v.ms = start.elapsed().as_millis() as u64;
                }
                if posledny {
                    break 'hlavna;
                }
                let _ = zarad(fd, VYSTUP, i, buf, &[], 0);
            }
        }
    }
    let _ = prud(fd, VSTUP, false);
    let _ = prud(fd, VYSTUP, false);
    drop(vystupy);
    drop(vstupy);
    drop(subor);
    match chyba {
        Some(e) if v.snimok == 0 => Err(e),
        _ => Ok(v),
    }
}

/// NV12 (Y a striedavé Cb/Cr) s dĺžkou riadkov `riadok_*` → tri roviny bez zarovnania. H252: farba v jednom
/// buffri začína na `posun_uv` (za jasom výšky buffra, nie viditeľnej výšky).
fn rozbal_nv12(
    buf: &mut Buf,
    sirka: usize,
    vyska: usize,
    (riadok_y, riadok_uv, posun_uv): (usize, usize, usize),
) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let mut y = Vec::with_capacity(sirka * vyska);
    let mut cb = Vec::with_capacity(sirka * vyska / 4);
    let mut cr = Vec::with_capacity(sirka * vyska / 4);
    let jedna_rovina = buf.mapy.len() == 1;
    let (rov_y, rov_uv) = if jedna_rovina {
        let vsetko = buf.mapy[0].bajty();
        let (a, b) = vsetko.split_at(posun_uv.max(riadok_y * vyska).min(vsetko.len()));
        (a.to_vec(), b.to_vec())
    } else {
        (buf.mapy[0].bajty().to_vec(), buf.mapy[1].bajty().to_vec())
    };
    for r in 0..vyska {
        if let Some(riadok) = rov_y.get(r * riadok_y..r * riadok_y + sirka) {
            y.extend_from_slice(riadok);
        }
    }
    for r in 0..vyska / 2 {
        if let Some(riadok) = rov_uv.get(r * riadok_uv..r * riadok_uv + sirka) {
            for p in riadok.chunks_exact(2) {
                cb.push(p[0]);
                cr.push(p[1]);
            }
        }
    }
    (y, cb, cr)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn popis_vysledku_sa_nemeni() {
        // riadky „video: …“ v zázname KLÍČA – tvar ostáva rovnaký ako pred presunom do balíka (F8)
        let v = Vysledok { snimok: 8, presnych: 8, ms: 120, rozmer: (320, 240), ..Default::default() };
        assert_eq!(v.popis(8), "8/8 snímok presne, 120 ms, 320×240");
        let v = Vysledok {
            snimok: 2,
            presnych: 1,
            prva_chyba: Some("x".into()),
            ms: 5,
            rozmer: (16, 16),
            zmien: 1,
            poradie: vec![(0, 0, 1), (0, 3, 2)],
            bez_udalosti: true,
        };
        assert_eq!(
            v.popis(3),
            "1/3 snímok presne, 5 ms, 16×16 (dekódovaných 2) · výstupy bez udalosti zmeny zdroja (po 1 s, R246) \
             – prvá chyba: x · výstup[časová značka = číslo jednotky toku]→najbližší vzor: 1[tok 1]→1✓ \
             2[tok 2]→1(3)"
        );
    }

    #[test]
    fn skuska_bez_zariadenia_je_chyba() {
        struct Nic;
        impl Cakane for Nic {
            fn rozmer(&self) -> (usize, usize) {
                (16, 16)
            }
            fn pocet(&self) -> usize {
                1
            }
            fn porovnaj(&self, i: usize, _: &[u8], _: &[u8], _: &[u8], _: bool) -> Porovnanie {
                Porovnanie { presna: false, najblizsi: (i, 0), chyba: None }
            }
        }
        assert!(
            skus_s("/neexistuje/video99", crate::H264, &[], &Nic, Duration::from_millis(10), true).is_err()
        );
    }
}
