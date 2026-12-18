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
    /// H319: čo dekodér zapísal do buffrov snímok za koniec obrazu (len NV12 v dvoch rovinách)
    pub za_koncom: Option<ZaKoncom>,
}

/// **H319 (posudok H314 K3): zápis dekodéra za koniec obrazu.** Pred skúškou sa pamäť každého buffra snímky za
/// posledným riadkom obrazu (riadok × výška až po koniec roviny) vyplní vzorom; po skúške sa pozrie, čo sa zmenilo.
/// Obvod, ktorý zapisuje po celých radoch blokov (HEVC: CTB do 64 riadkov), píše aj pod obraz – 3840 × 2160 má rady
/// CTB po riadok 2176. Kým je buffer dosť veľký, nič sa nedeje; inak obvod prepisuje cudziu pamäť.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZaKoncom {
    /// buffrov snímok, ktoré sa sledovali
    pub buffrov: u32,
    /// výška obrazu a dĺžka riadku jasu (bajty) podľa formátu dekodéra
    pub vyska: u32,
    pub riadok: u32,
    /// veľkosť roviny jasu a farby (bajty)
    pub velkost: [u32; 2],
    /// zmenené bajty za koncom obrazu v jase a vo farbe (spolu vo všetkých buffroch)
    pub zmenenych: [u64; 2],
    /// koľko riadkov pod obrazom zasiahol zápis v jase a vo farbe (najviac zo všetkých buffrov; 0 = nič)
    pub riadkov: [u32; 2],
}

impl ZaKoncom {
    /// Riadkov jasu, ktoré sa v buffri za obrazom dali sledovať (celé riadky).
    pub fn sledovanych_riadkov(&self) -> u32 {
        if self.riadok == 0 {
            return 0;
        }
        (self.velkost[0] / self.riadok).saturating_sub(self.vyska)
    }

    /// Veta do záznamu: koľko riadkov pod obrazom obvod zapísal a či sa to do buffra zmestilo. `blok` = výška
    /// radu blokov (HEVC: veľkosť CTB) – povie, koľko riadkov treba na celé rady blokov.
    pub fn popis(&self, blok: u32) -> String {
        let cele_rady = self.vyska.next_multiple_of(blok.max(1)) - self.vyska;
        let sledovanych = self.sledovanych_riadkov();
        let mut t = format!(
            "buffer jasu {} B = {} riadkov po {} B, obraz {} riadkov, za ním sledovaných {sledovanych} riadkov \
             (celé rady blokov {blok} potrebujú {cele_rady}); ",
            self.velkost[0],
            self.velkost[0].checked_div(self.riadok).unwrap_or(0),
            self.riadok,
            self.vyska
        );
        if self.zmenenych == [0, 0] {
            t += "obvod za koniec obrazu nezapísal nič";
        } else {
            t += &format!(
                "obvod zapísal za koniec obrazu {} riadkov jasu ({} B) a {} riadkov farby ({} B)",
                self.riadkov[0], self.zmenenych[0], self.riadkov[1], self.zmenenych[1]
            );
            t += if self.riadkov[0] > cele_rady || self.riadkov[1] > cele_rady.div_ceil(2) {
                " – VIAC ako celé rady blokov"
            } else if self.riadkov[0] >= sledovanych && sledovanych < cele_rady {
                " – až po koniec buffra, ktorý je MENŠÍ ako celé rady blokov (zápis mimo pamäte nevylúčený)"
            } else {
                " – v buffri sa to zmestí"
            };
        }
        format!("{t} ({} buffrov)", self.buffrov)
    }
}

/// H319: bajt vzoru na polohe `i` roviny – mení sa s každým bajtom (nuly ani stála hodnota sa s ním nezhodnú).
fn bajt_vzoru(i: usize) -> u8 {
    ((i as u32).wrapping_mul(0x9E37_79B1) >> 24) as u8 ^ 0x5A
}

/// H319: vyplní rovinu vzorom od bajtu `od` po koniec.
fn vypln_vzor(rovina: &mut [u8], od: usize) {
    for (i, b) in rovina.iter_mut().enumerate().skip(od) {
        *b = bajt_vzoru(i);
    }
}

/// H319: bajty roviny od `od`, ktoré už nie sú vzorom – (počet, koľko riadkov dĺžky `riadok` zápis zasiahol).
fn zmeny_vzoru(rovina: &[u8], od: usize, riadok: usize) -> (u64, u32) {
    let (mut pocet, mut posledny) = (0u64, None);
    for (i, &b) in rovina.iter().enumerate().skip(od) {
        if b != bajt_vzoru(i) {
            pocet += 1;
            posledny = Some(i);
        }
    }
    let riadkov = posledny.map_or(0, |i| ((i - od) / riadok.max(1) + 1) as u32);
    (pocet, riadkov)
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

impl Vystupy {
    /// H319: začiatok pamäte za obrazom v rovine jasu a farby (len dve roviny).
    fn za_obrazom(&self) -> Option<[usize; 2]> {
        (self.bufy.first()?.mapy.len() == 2).then(|| {
            [
                self.riadok_y as usize * self.vyska as usize,
                self.riadok_uv as usize * (self.vyska as usize).div_ceil(2),
            ]
        })
    }

    /// H319: pamäť za obrazom vo všetkých buffroch vyplní vzorom (pred prvým zaradením do dekodéra).
    fn vypln_za_obrazom(&mut self) {
        let Some(od) = self.za_obrazom() else { return };
        for b in &mut self.bufy {
            for (m, od) in b.mapy.iter_mut().zip(od) {
                vypln_vzor(m.bajty(), od);
            }
        }
    }

    /// H319: čo dekodér zapísal za obraz (volať pred uvoľnením buffrov).
    fn zapis_za_obrazom(&mut self) -> Option<ZaKoncom> {
        let od = self.za_obrazom()?;
        let riadky = [self.riadok_y as usize, self.riadok_uv as usize];
        let mut z = ZaKoncom {
            buffrov: self.bufy.len() as u32,
            vyska: self.vyska,
            riadok: self.riadok_y,
            ..Default::default()
        };
        for b in &mut self.bufy {
            for (r, m) in b.mapy.iter_mut().enumerate().take(2) {
                let rovina = m.bajty();
                z.velkost[r] = rovina.len() as u32;
                let (pocet, riadkov) = zmeny_vzoru(rovina, od[r], riadky[r]);
                z.zmenenych[r] += pocet;
                z.riadkov[r] = z.riadkov[r].max(riadkov);
            }
        }
        Some(z)
    }
}

fn priprav_vystupy(fd: i32) -> io::Result<Vystupy> {
    let f = format(fd, VYSTUP)?;
    let mut min = Ovladanie { id: MIN_BUFFROV_VYSTUPU, hodnota: 0 };
    let min = if sys::ioctl_struct(fd, G_CTRL, &mut min).is_ok() { min.hodnota.max(1) as u32 } else { 2 };
    let pocet = ziadaj(fd, VYSTUP, (min + 2).max(4))?;
    let rovin = (f.mp.pocet_rovin as usize).clamp(1, 2);
    let bufy = mapuj(fd, VYSTUP, pocet, rovin)?;
    // H252: NV12 s jednou rovinou má farbu s riadkom jasu (predtým šírka – RPi 400 720×576: „UV 720 B“ pri 736)
    let r = crate::dekoder::rozlozenie_bez_kontroly(
        f.mp.sirka,
        f.mp.vyska,
        rovin,
        [(f.mp.roviny[0].velkost, f.mp.roviny[0].riadok), (f.mp.roviny[1].velkost, f.mp.roviny[1].riadok)],
    );
    let mut v = Vystupy {
        bufy,
        sirka: f.mp.sirka,
        vyska: f.mp.vyska,
        riadok_y: r.riadok[0],
        riadok_uv: r.riadok[1],
        posun_uv: r.posun_uv,
    };
    // H319: vzor za koniec obrazu – skôr, ako dekodér dostane prvý buffer
    v.vypln_za_obrazom();
    for (i, b) in v.bufy.iter().enumerate() {
        zarad(fd, VYSTUP, i as u32, b, &[], 0)?;
    }
    prud(fd, VYSTUP, true)?;
    Ok(v)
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
    // H319: čo dekodér zapísal za koniec obrazu (len z buffrov, v ktorých naozaj dekódoval)
    if v.snimok > 0 {
        v.za_koncom = vystupy.as_mut().and_then(Vystupy::zapis_za_obrazom);
    }
    drop(vystupy);
    drop(vstupy);
    drop(subor);
    match chyba {
        Some(e) if v.snimok == 0 => Err(e),
        _ => Ok(v),
    }
}

/// **H319 (posudok H314 K2 a D4): výsledok skúšky dlhého toku** ([`skus_dlhy`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VysledokDlhy {
    /// bajty toku odoslané dekodéru a počet prístupových jednotiek
    pub bajtov: u64,
    pub jednotiek: u64,
    /// vydané snímky
    pub snimok: u64,
    /// snímky vydané po tom, čo odoslaný tok prekročil 4 GiB (2^32 bajtov – pretečenie 32-bitovej polohy)
    pub snimok_po_4_gib: u64,
    /// snímky bez časovej značky (dekodér k snímke nenašiel značku jej jednotky – vráti 0)
    pub bez_znacky: u64,
    /// snímky so značkou inej jednotky, ako je nasledujúca v poradí
    pub mimo_poradia: u64,
    pub prva_chyba_znacky: Option<String>,
    /// snímky porovnané bod po bode (každá n-tá) a z nich presné
    pub porovnanych: u64,
    pub presnych: u64,
    pub prva_chyba_obrazu: Option<String>,
    /// prívod toku sa zasekol: dlho žiadna snímka, hoci tok ešte nebol celý (odoslané bajty v tej chvíli)
    pub zaseknute_po: Option<u64>,
    /// skúšku prerušil volajúci (kláves, teplota)
    pub prerusene: bool,
    pub ms: u64,
    pub rozmer: (u32, u32),
    /// posledná značka v poradí (číslo jednotky od 1)
    posledna: i64,
}

impl VysledokDlhy {
    /// Zapíše značku ďalšej vydanej snímky (číslo jej jednotky od 1; 0 = dekodér značku nenašiel) a vráti index
    /// jednotky, z ktorej snímka je. Jednotky sú po jednej snímke a bez preusporiadania – značky idú po jednej.
    fn znacka(&mut self, cas: i64) -> Option<u64> {
        self.snimok += 1;
        if self.bajtov > 1 << 32 {
            self.snimok_po_4_gib += 1;
        }
        let gib = self.bajtov as f64 / (1u64 << 30) as f64;
        if cas <= 0 {
            self.bez_znacky += 1;
            self.prva_chyba_znacky.get_or_insert_with(|| {
                format!(
                    "snímka {} bez značky (po {gib:.2} GiB, predošlá značka {})",
                    self.snimok, self.posledna
                )
            });
            return None;
        }
        if cas != self.posledna + 1 {
            self.mimo_poradia += 1;
            self.prva_chyba_znacky.get_or_insert_with(|| {
                format!(
                    "snímka {} má značku {cas} namiesto {} (po {gib:.2} GiB)",
                    self.snimok,
                    self.posledna + 1
                )
            });
        }
        self.posledna = cas;
        Some(cas as u64 - 1)
    }

    /// Všetko v poriadku: tok celý, každá snímka so svojou značkou, porovnané snímky presné.
    pub fn v_poriadku(&self) -> bool {
        self.zaseknute_po.is_none()
            && !self.prerusene
            && self.snimok == self.jednotiek
            && self.bez_znacky == 0
            && self.mimo_poradia == 0
            && self.presnych == self.porovnanych
    }

    pub fn popis(&self) -> String {
        let gib = |b: u64| b as f64 / (1u64 << 30) as f64;
        let s = self.ms as f64 / 1000.0;
        let mut t = format!(
            "{:.2} GiB toku v {} jednotkách, {} snímok za {s:.0} s ({:.1} snímky/s, {:.1} MB/s), {}×{}; \
             po 4 GiB vydaných {} snímok; časové značky: bez značky {}, mimo poradia {}; obraz presne {}/{} \
             porovnaných",
            gib(self.bajtov),
            self.jednotiek,
            self.snimok,
            if s > 0.0 { self.snimok as f64 / s } else { 0.0 },
            if s > 0.0 { self.bajtov as f64 / 1e6 / s } else { 0.0 },
            self.rozmer.0,
            self.rozmer.1,
            self.snimok_po_4_gib,
            self.bez_znacky,
            self.mimo_poradia,
            self.presnych,
            self.porovnanych
        );
        if let Some(b) = self.zaseknute_po {
            t += &format!(" · PRÍVOD SA ZASEKOL po {:.2} GiB (15 s bez snímky)", gib(b));
        }
        if self.prerusene {
            t += " · prerušené";
        }
        if let Some(c) = &self.prva_chyba_znacky {
            t += &format!(" – prvá chyba značky: {c}");
        }
        if let Some(c) = &self.prva_chyba_obrazu {
            t += &format!(" – prvá chyba obrazu: {c}");
        }
        t
    }
}

/// **H319 (posudok H314 K2 a D4): skúška dlhého toku.** Prístupové jednotky `jednotky` (jedna snímka v každej, bez
/// preusporiadania, bez jednotky „koniec toku“) posiela dekodéru dookola, kým neodošle aspoň `ciel_bajtov` – nad
/// 4 GiB pretečie 32-bitová poloha v toku, podľa ktorej ovládač meson-vdec páruje časové značky a brzdí prívod.
/// Každá vydaná snímka musí niesť značku svojej jednotky (číslo od 1, po jednej); každá `porovnat_kazdu`-tá sa
/// porovná s `cakane` bod po bode (index = jednotka modulo počet). Keď 15 s nevyjde žiadna snímka, prívod sa
/// zasekol. `pokracovat` sa pýta raz za kolo (kláves, teplota); najviac `limit` času.
#[allow(clippy::too_many_arguments)]
pub fn skus_dlhy<C: Cakane + ?Sized>(
    cesta: &str,
    fourcc: u32,
    jednotky: &[Vec<u8>],
    cakane: &C,
    ciel_bajtov: u64,
    porovnat_kazdu: u64,
    limit: Duration,
    pokracovat: &dyn Fn() -> bool,
) -> io::Result<VysledokDlhy> {
    const BEZ_SNIMKY: Duration = Duration::from_secs(15);
    if jednotky.is_empty() || cakane.pocet() == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "prázdny tok"));
    }
    let subor = otvor(cesta)?;
    let fd = subor.as_raw_fd();
    let (cs, cv) = cakane.rozmer();
    let najvacsia = jednotky.iter().map(|j| j.len()).max().unwrap_or(0) as u32;

    let mut f = Format { typ: VSTUP, _vypln: 0, mp: FormatObrazu::default(), zvysok: [0; 8] };
    f.mp.sirka = cs as u32;
    f.mp.vyska = cv as u32;
    f.mp.fourcc = fourcc;
    f.mp.pocet_rovin = 1;
    f.mp.roviny[0].velkost = (najvacsia + 4096).max(1 << 20);
    sys::ioctl_struct(fd, S_FMT, &mut f)?;
    let mut f = Format { typ: VYSTUP, _vypln: 0, mp: FormatObrazu::default(), zvysok: [0; 8] };
    f.mp.sirka = cs as u32;
    f.mp.vyska = cv as u32;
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
    let mut vystupy = Some(priprav_vystupy(fd)?);

    let start = Instant::now();
    let mut posledna_snimka = Instant::now();
    let mut v = VysledokDlhy::default();
    let mut vsetko = false;
    let mut zastaveny = false;
    let mut prud_vstupu = false;
    let mut chyba: Option<io::Error> = None;

    'hlavna: while start.elapsed() < limit {
        if !pokracovat() {
            v.prerusene = true;
            break;
        }
        while !vsetko {
            let Some(i) = volne.pop() else { break };
            let tok = &jednotky[(v.jednotiek % jednotky.len() as u64) as usize];
            let buf = &mut vstupy[i as usize];
            if tok.len() > buf.dlzky[0] as usize {
                chyba = Some(io::Error::new(io::ErrorKind::InvalidInput, "tok je väčší ako buffer dekodéra"));
                break 'hlavna;
            }
            buf.mapy[0].bajty()[..tok.len()].copy_from_slice(tok);
            if let Err(e) = zarad(fd, VSTUP, i, buf, &[tok.len() as u32], v.jednotiek as i64 + 1) {
                chyba = Some(e);
                break 'hlavna;
            }
            v.jednotiek += 1;
            v.bajtov += tok.len() as u64;
            // koniec len na hranici celého kola jednotiek (posledná skupina snímok je úplná)
            vsetko = v.bajtov >= ciel_bajtov && v.jednotiek.is_multiple_of(jednotky.len() as u64);
            if !prud_vstupu {
                if let Err(e) = prud(fd, VSTUP, true) {
                    chyba = Some(e);
                    break 'hlavna;
                }
                prud_vstupu = true;
            }
        }
        if vsetko && !zastaveny && vystupy.is_some() {
            let mut p = PrikazDekodera { prikaz: PRIKAZ_STOP, ..Default::default() };
            let _ = sys::ioctl_struct(fd, DECODER_CMD, &mut p);
            zastaveny = true;
        }
        if zastaveny && v.snimok >= v.jednotiek {
            break;
        }
        if posledna_snimka.elapsed() >= BEZ_SNIMKY {
            v.zaseknute_po = Some(v.bajtov);
            break;
        }
        let r = match sys::cakaj_na(fd, 1 | 2 | 4, 500) {
            Ok(r) => r,
            Err(e) => {
                chyba = Some(e);
                break;
            }
        };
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
                if u.typ == UDALOST_EOS && zastaveny && v.snimok >= v.jednotiek {
                    break 'hlavna;
                }
            }
        }
        while let Ok(Some((i, _, _, _, _))) = vyber(fd, VSTUP, 1) {
            volne.push(i);
        }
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
                if buf.dlzky[0] > 0 && priznaky & BUF_CHYBA == 0 && !(posledny && v.snimok >= v.jednotiek) {
                    posledna_snimka = Instant::now();
                    v.rozmer = (vy.sirka, vy.vyska);
                    v.ms = start.elapsed().as_millis() as u64;
                    let jednotka = v.znacka(cas);
                    // každá n-tá snímka a každá s chybou značky bod po bode (index vzoru podľa značky)
                    if let Some(j) = jednotka
                        && (porovnat_kazdu <= 1 || v.snimok.is_multiple_of(porovnat_kazdu))
                    {
                        let (y, cb, cr) = rozbal_nv12(
                            buf,
                            cs,
                            cv,
                            (vy.riadok_y as usize, vy.riadok_uv as usize, vy.posun_uv as usize),
                        );
                        let vzor = (j % cakane.pocet() as u64) as usize;
                        let p = cakane.porovnaj(vzor, &y, &cb, &cr, v.prva_chyba_obrazu.is_none());
                        v.porovnanych += 1;
                        if p.presna {
                            v.presnych += 1;
                        } else if v.prva_chyba_obrazu.is_none() {
                            v.prva_chyba_obrazu = Some(format!(
                                "snímka {} (jednotka {}, po {:.2} GiB): {}",
                                v.snimok,
                                j + 1,
                                v.bajtov as f64 / (1u64 << 30) as f64,
                                p.chyba.unwrap_or_else(|| "obraz sa líši".into())
                            ));
                        }
                    }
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
            za_koncom: None,
        };
        assert_eq!(
            v.popis(3),
            "1/3 snímok presne, 5 ms, 16×16 (dekódovaných 2) · výstupy bez udalosti zmeny zdroja (po 1 s, R246) \
             – prvá chyba: x · výstup[časová značka = číslo jednotky toku]→najbližší vzor: 1[tok 1]→1✓ \
             2[tok 2]→1(3)"
        );
    }

    /// H319: vzor za koncom obrazu – nezmenená pamäť dá nulu, zápis dekodéra sa nájde aj s počtom riadkov.
    #[test]
    fn h319_vzor_za_koncom_obrazu() {
        // rovina 8 riadkov po 16 B, obraz 5 riadkov
        let mut rovina = vec![7u8; 8 * 16];
        vypln_vzor(&mut rovina, 5 * 16);
        assert!(rovina[..80].iter().all(|&b| b == 7), "obraz sa nemení");
        assert_eq!(zmeny_vzoru(&rovina, 80, 16), (0, 0));
        // vzor nie je stála hodnota ani nuly
        assert!(rovina[80..].windows(2).any(|w| w[0] != w[1]));
        // dekodér zapíše 2 celé riadky pod obraz a 3 bajty v treťom
        for b in &mut rovina[80..112] {
            *b = b.wrapping_add(1);
        }
        for b in &mut rovina[112..115] {
            *b = !*b;
        }
        assert_eq!(zmeny_vzoru(&rovina, 80, 16), (35, 3));
        // zápis za koniec roviny sa nedá vidieť – od za koncom je nič
        assert_eq!(zmeny_vzoru(&rovina, 200, 16), (0, 0));
    }

    /// H319: veta do záznamu – 4K (2160 riadkov, CTB 64 → 16 riadkov navyše) vo veľkom aj v malom buffri.
    #[test]
    fn h319_popis_zapisu_za_obraz() {
        let velky = ZaKoncom {
            buffrov: 6,
            vyska: 2160,
            riadok: 3840,
            velkost: [8_388_608, 4_194_304],
            zmenenych: [61_440, 30_720],
            riadkov: [16, 8],
        };
        assert_eq!(velky.sledovanych_riadkov(), 24);
        let t = velky.popis(64);
        assert!(t.contains("zapísal za koniec obrazu 16 riadkov jasu (61440 B) a 8 riadkov farby"), "{t}");
        assert!(t.ends_with("– v buffri sa to zmestí (6 buffrov)"), "{t}");
        // starý buffer 8 323 072 B: za obrazom len 7 riadkov – zápis až po koniec = mimo pamäte nevylúčený
        let maly = ZaKoncom {
            velkost: [8_323_072, 4_161_536],
            zmenenych: [26_880, 13_440],
            riadkov: [7, 4],
            ..velky.clone()
        };
        assert_eq!(maly.sledovanych_riadkov(), 7);
        assert!(maly.popis(64).contains("MENŠÍ ako celé rady blokov"), "{}", maly.popis(64));
        let nic = ZaKoncom { zmenenych: [0, 0], riadkov: [0, 0], ..velky.clone() };
        assert!(nic.popis(64).contains("nezapísal nič"));
        let vela = ZaKoncom { riadkov: [20, 8], ..velky };
        assert!(vela.popis(64).contains("VIAC ako celé rady blokov"));
    }

    /// H319: časové značky dlhého toku – po jednej; chýbajúca (0) a preskočená sa spočítajú aj s polohou v toku.
    #[test]
    fn h319_znacky_dlheho_toku() {
        let mut v = VysledokDlhy { jednotiek: 6, ..Default::default() };
        assert_eq!((1..=3).map(|c| v.znacka(c)).collect::<Vec<_>>(), vec![Some(0), Some(1), Some(2)]);
        assert!(v.prva_chyba_znacky.is_none());
        // po 4 GiB: jedna snímka so značkou z budúcnosti, ďalšia bez značky (správanie pred opravou K2)
        v.bajtov = (1 << 32) + 5;
        assert_eq!(v.znacka(40), Some(39));
        assert_eq!(v.znacka(0), None);
        assert_eq!(v.znacka(41), Some(40));
        assert_eq!((v.snimok, v.snimok_po_4_gib, v.bez_znacky, v.mimo_poradia), (6, 3, 1, 1));
        assert_eq!(v.prva_chyba_znacky.as_deref(), Some("snímka 4 má značku 40 namiesto 4 (po 4.00 GiB)"));
        assert!(!v.v_poriadku());
        v.zaseknute_po = Some(v.bajtov);
        assert!(v.popis().contains("PRÍVOD SA ZASEKOL po 4.00 GiB"), "{}", v.popis());

        let mut dobry = VysledokDlhy { jednotiek: 4, bajtov: 5 << 30, ms: 2000, ..Default::default() };
        (1..=4).for_each(|c| assert!(dobry.znacka(c).is_some()));
        assert!(dobry.v_poriadku());
        assert_eq!(
            dobry.popis(),
            "5.00 GiB toku v 4 jednotkách, 4 snímok za 2 s (2.0 snímky/s, 2684.4 MB/s), 0×0; po 4 GiB vydaných \
             4 snímok; časové značky: bez značky 0, mimo poradia 0; obraz presne 0/0 porovnaných"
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
        let tok = vec![vec![0u8; 8]];
        assert!(
            skus_dlhy(
                "/neexistuje/video99",
                crate::HEVC,
                &tok,
                &Nic,
                1,
                1,
                Duration::from_millis(10),
                &|| true
            )
            .is_err()
        );
    }
}
