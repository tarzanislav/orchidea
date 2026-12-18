//! **H323 (A, 18. 12. 2026) – snímková frekvencia z časov paketov ešte pred voľbou režimu TV** (posudok H320,
//! opatrenie 1).
//!
//! Zmerané na 02 X96 Max Plus [F]:
//! * **17. 12.:** film B (Matroska zo S3, H.264 1920 × 1080) má **25 snímok/s** (9358 dekódovaných za 374 s média), ale
//!   kontajner hlási 24 (`fps=24.000`). Televízor bežal na 24 Hz a každú sekundu jedna snímka vypadla
//!   (`vynechanych=378` – trhanie). Ochrana taktu VDEC_1 (H260) to vyhodnotila ako „dekodér nestíha“
//!   (`FILM_CHLAD … dovod=nestiha vynechanych=10 zobrazenych=240`).
//! * **14. 12.** ten istý film pri 250 MHz: rovnaký poplach s rovnakými číslami (240 + 10 snímok za 10 s = 25/s) –
//!   aj ten bol falošný a zapísal sa do pamäte zlyhaní na karte (`DOMOV/takt-dekodera`).
//!
//! Teraz prehrávač pred voľbou režimu (súbor a S3, nie živá stanica – tá by čakala na vysielanie) prečíta prvých
//! [`VZORIEK`] paketov obrazu, zmeria frekvenciu z ich časov zobrazenia ([`fps_z_casov`]) a všetky prečítané pakety
//! podrží v [`Predcitany`] – jadro prehrávania ich dostane v tom istom poradí, nič sa nečíta dvakrát. Frekvencia
//! kontajnera ostáva, keď s časmi súhlasí do [`TOLERANCIA_KONTAJNERA`] (23,976 alebo 24 rozlíši kontajner – časy
//! Matroska sú zaokrúhlené na ms); inak platí frekvencia z časov prichytená k bežnej hodnote ([`bezna`]).
//! Film 25 snímok/s s kontajnerom 24 tak dostane režim 1080p25, ak ho televízor ponúka, inak 1080p50
//! (`kms::rezim_pre_film`), a druh obsahu pre takt VDEC_1 `h264_1920x1080@25`.
//!
//! Riadok denníka (raz za film, pred riadkom `FILM`):
//! ```text
//! FILM_FPS_START kontajner=<f|?> casy=<f|?> pouzite=<f|?> zdroj=kontajner|casy|nic vzoriek=<n> paketov=<n> cakanie_ms=<n> koniec=vzorky|cas|paketov|bajtov|koniec|chyba (H323)
//! ```
//!
//! Vlastný kód; časy paketov a prevod tikov z balíka `orchidea-media` (vlákno D).

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::kontajner::{FormatKontajnera, Kapitola, Kontajner, PolohaPaketu, Posun};
use orchidea_media::{Paket, Stopa};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Koľko časov paketov obrazu stačí (≈ 2 s filmu): priemer rozdielov má pri časoch v ms chybu pod 0,05 %.
pub const VZORIEK: usize = 50;
/// Najviac paketov všetkých stôp v predstihu (zvuk 192 kHz a viac jazykov má na 2 s obrazu stovky paketov).
pub const NAJVIAC_PAKETOV: usize = 2000;
/// Najviac bajtov v predstihu (4K remux 60 Mb/s má na 50 snímok ≈ 15 MB).
pub const NAJVIAC_BAJTOV: usize = 24 << 20;
/// Najdlhšie čakanie na pakety (sieť) – potom sa rozhodne z toho, čo je.
pub const NAJVIAC_CAKANIA: Duration = Duration::from_millis(1500);
/// Spánok, keď zdroj zo siete ešte nemá ďalší paket ([`Kontajner::caka_na_udaje`]).
const CAKANIE_NA_FRONTU: Duration = Duration::from_millis(5);
/// Kontajner a časy sa zhodujú, keď sa líšia menej ako o 1 % (25 a 24 sa líšia o 4 %, 23,976 a 24 o 0,1 %).
pub const TOLERANCIA_KONTAJNERA: f64 = 0.01;
/// Frekvencia z časov sa prichytí k bežnej hodnote, keď je od nej bližšie ako 0,5 % (výber režimu TV chce 300 ppm).
pub const TOLERANCIA_BEZNEJ: f64 = 0.005;
/// Rozumný rozsah frekvencie z časov – mimo neho sú časy pokazené a platí kontajner.
const ROZSAH: std::ops::RangeInclusive<f64> = 5.0..=300.0;

/// Bežné snímkové frekvencie (ITU-R BT.709, SMPTE ST 2036; 1000/1001 pre NTSC).
const BEZNE: [f64; 13] = [
    24000.0 / 1001.0,
    24.0,
    25.0,
    30000.0 / 1001.0,
    30.0,
    48000.0 / 1001.0,
    48.0,
    50.0,
    60000.0 / 1001.0,
    60.0,
    100.0,
    120000.0 / 1001.0,
    120.0,
];

/// Relatívna odchýlka `a` od `b`.
fn odchylka(a: f64, b: f64) -> f64 {
    ((a - b) / b).abs()
}

/// **Snímková frekvencia z časov zobrazenia** (ns, v poradí dekódovania): časy sa zoradia, rozdiely susedných sa
/// vezmú len blízko mediánu (±25 % – medzera po posune, chýbajúca snímka, obrazy B na konci okna sa nerátajú)
/// a frekvencia je z ich **priemeru**. Priemer, nie medián: časy Matroska sú v ms, 23,976 snímok/s dáva rozdiely 41
/// a 42 ms a medián by bol 42 ms (23,81/s); súčet susedných rozdielov sa skráti na rozdiel krajných časov, chyba
/// zaokrúhlenia je teda najviac 1 ms na celé okno. `None` – menej ako 8 použiteľných rozdielov.
pub fn fps_z_casov(pts: &[i64]) -> Option<f64> {
    let mut t = pts.to_vec();
    t.sort_unstable();
    t.dedup();
    let d: Vec<i64> = t.windows(2).map(|w| w[1] - w[0]).filter(|&x| x > 0).collect();
    if d.len() < 8 {
        return None;
    }
    let mut zoradene = d.clone();
    zoradene.sort_unstable();
    let m = zoradene[zoradene.len() / 2];
    let (od, po) = (m - m / 4, m + m / 4);
    let dobre: Vec<i64> = d.into_iter().filter(|x| (od..=po).contains(x)).collect();
    if dobre.len() < 8 {
        return None;
    }
    let priemer = dobre.iter().map(|&x| x as f64).sum::<f64>() / dobre.len() as f64;
    (priemer > 0.0).then(|| 1e9 / priemer)
}

/// Frekvencia prichytená k najbližšej bežnej ([`BEZNE`]), ak je bližšie ako [`TOLERANCIA_BEZNEJ`]; inak bez zmeny.
pub fn bezna(f: f64) -> f64 {
    BEZNE
        .iter()
        .copied()
        .min_by(|a, b| odchylka(f, *a).total_cmp(&odchylka(f, *b)))
        .filter(|b| odchylka(f, *b) < TOLERANCIA_BEZNEJ)
        .unwrap_or(f)
}

/// Odkiaľ je frekvencia, podľa ktorej sa volí režim a takt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zdroj {
    /// z kontajnera (časy súhlasia alebo nie sú)
    Kontajner,
    /// z časov paketov (kontajner ju nehlási alebo sa líši o viac ako [`TOLERANCIA_KONTAJNERA`])
    Casy,
    /// neznáma
    Nic,
}

impl Zdroj {
    pub fn slovo(self) -> &'static str {
        match self {
            Zdroj::Kontajner => "kontajner",
            Zdroj::Casy => "casy",
            Zdroj::Nic => "nic",
        }
    }
}

/// **Rozhodnutie:** frekvencia pre režim TV a takt dekodéra z frekvencie kontajnera a z časov paketov.
pub fn rozhodni(kontajner: Option<f64>, casy: Option<f64>) -> (Option<f64>, Zdroj) {
    let kontajner = kontajner.filter(|f| f.is_finite() && *f > 1.0);
    let casy = casy.filter(|f| f.is_finite() && ROZSAH.contains(f));
    match (kontajner, casy) {
        (Some(k), Some(c)) if odchylka(c, k) < TOLERANCIA_KONTAJNERA => (Some(k), Zdroj::Kontajner),
        (_, Some(c)) => (Some(bezna(c)), Zdroj::Casy),
        (Some(k), None) => (Some(k), Zdroj::Kontajner),
        (None, None) => (None, Zdroj::Nic),
    }
}

/// Ako sa predčítanie skončilo (do riadku `FILM_FPS_START`, pole `koniec=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Koniec {
    Vzorky,
    Cas,
    Paketov,
    Bajtov,
    /// koniec súboru
    Subor,
    Chyba,
}

impl Koniec {
    fn slovo(self) -> &'static str {
        match self {
            Koniec::Vzorky => "vzorky",
            Koniec::Cas => "cas",
            Koniec::Paketov => "paketov",
            Koniec::Bajtov => "bajtov",
            Koniec::Subor => "koniec",
            Koniec::Chyba => "chyba",
        }
    }
}

/// Výsledok predčítania: časy zobrazenia paketov obrazu (ns) a koľko sa čítalo.
#[derive(Debug, Clone, PartialEq)]
pub struct Predcitanie {
    pub pts_ns: Vec<i64>,
    pub paketov: usize,
    pub cakanie: Duration,
    pub koniec: Koniec,
}

/// **Kontajner s predčítanými paketmi:** najprv vráti pakety (a prípadnú chybu) prečítané pri meraní frekvencie
/// v pôvodnom poradí, potom číta ďalej z pôvodného kontajnera. Posun predčítané pakety zahodí.
#[derive(Debug)]
pub struct Predcitany {
    vnutro: Box<dyn Kontajner>,
    fronta: VecDeque<Paket>,
    /// chyba pri predčítaní – vráti sa na svojom mieste (po predčítaných paketoch)
    chyba: Option<Chyba>,
}

impl Kontajner for Predcitany {
    fn format(&self) -> FormatKontajnera {
        self.vnutro.format()
    }

    fn stopy(&self) -> &[Stopa] {
        self.vnutro.stopy()
    }

    fn trvanie_ns(&self) -> Option<i64> {
        self.vnutro.trvanie_ns()
    }

    fn zaciatok_ns(&self) -> Option<i64> {
        self.vnutro.zaciatok_ns()
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        if let Some(p) = self.fronta.pop_front() {
            return Ok(Some(p));
        }
        if let Some(e) = self.chyba.take() {
            return Err(e);
        }
        self.vnutro.dalsi_paket()
    }

    fn caka_na_udaje(&self) -> bool {
        self.fronta.is_empty() && self.chyba.is_none() && self.vnutro.caka_na_udaje()
    }

    fn posun(&mut self, ciel_ns: i64, sposob: Posun) -> Vysledok<i64> {
        self.fronta.clear();
        self.chyba = None;
        self.vnutro.posun(ciel_ns, sposob)
    }

    fn znacky(&self) -> Option<&orchidea_media::znacky::Znacky> {
        self.vnutro.znacky()
    }

    fn kapitoly(&self) -> &[Kapitola] {
        self.vnutro.kapitoly()
    }

    fn polohy_stopy(&self, stopa: usize) -> Option<Vec<PolohaPaketu>> {
        self.vnutro.polohy_stopy(stopa)
    }

    fn paket_na(&mut self, stopa: usize, poloha: &PolohaPaketu) -> Vysledok<Option<Paket>> {
        self.vnutro.paket_na(stopa, poloha)
    }
}

/// Prečíta pakety, kým nemá [`VZORIEK`] časov obrazu stopy `stopa` (alebo kým neprekročí [`NAJVIAC_PAKETOV`],
/// [`NAJVIAC_BAJTOV`], [`NAJVIAC_CAKANIA`]), a vráti kontajner, ktorý ich vydá znova.
pub fn predcitaj(mut vnutro: Box<dyn Kontajner>, stopa: usize) -> (Box<dyn Kontajner>, Predcitanie) {
    let od = Instant::now();
    let zakladna = vnutro.stopy().get(stopa).map(|s| s.zakladna);
    let mut fronta = VecDeque::new();
    let mut pts_ns = Vec::with_capacity(VZORIEK);
    let mut bajtov = 0usize;
    let mut chyba = None;
    let koniec = loop {
        if pts_ns.len() >= VZORIEK {
            break Koniec::Vzorky;
        }
        if fronta.len() >= NAJVIAC_PAKETOV {
            break Koniec::Paketov;
        }
        if bajtov >= NAJVIAC_BAJTOV {
            break Koniec::Bajtov;
        }
        if od.elapsed() >= NAJVIAC_CAKANIA {
            break Koniec::Cas;
        }
        match vnutro.dalsi_paket() {
            Ok(Some(p)) => {
                if p.stopa == stopa
                    && let (Some(t), Some(z)) = (p.pts, zakladna)
                    && let Some(ns) = orchidea_media::cas::na_ns(t, z)
                {
                    pts_ns.push(ns);
                }
                bajtov += p.data.len();
                fronta.push_back(p);
            }
            // zdroj zo siete vo vlákne (film zo S3): prázdna fronta nie je koniec – krátko počkať (lehota vyššie)
            Ok(None) if vnutro.caka_na_udaje() => std::thread::sleep(CAKANIE_NA_FRONTU),
            Ok(None) => break Koniec::Subor,
            Err(e) => {
                chyba = Some(e);
                break Koniec::Chyba;
            }
        }
    };
    let paketov = fronta.len();
    let k: Box<dyn Kontajner> = Box::new(Predcitany { vnutro, fronta, chyba });
    (k, Predcitanie { pts_ns, paketov, cakanie: od.elapsed(), koniec })
}

/// Riadok `FILM_FPS_START` (pred riadkom `FILM`).
pub fn riadok(
    kontajner: Option<f64>,
    casy: Option<f64>,
    pouzite: Option<f64>,
    zdroj: Zdroj,
    p: &Predcitanie,
) -> String {
    let f = |x: Option<f64>| x.map_or("?".into(), |f| format!("{f:.3}"));
    format!(
        "FILM_FPS_START kontajner={} casy={} pouzite={} zdroj={} vzoriek={} paketov={} cakanie_ms={} koniec={} (H323)",
        f(kontajner),
        f(casy),
        f(pouzite),
        zdroj.slovo(),
        p.pts_ns.len(),
        p.paketov,
        p.cakanie.as_millis(),
        p.koniec.slovo()
    )
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_jadro::Zlomok;
    use orchidea_media::{DruhStopy, Kodek};

    /// Časy Matroska: tiky po 1 ms (TimestampScale 1 000 000 ns), zaokrúhlené.
    fn casy_ms(fps: f64, n: usize) -> Vec<i64> {
        (0..n).map(|i| ((i as f64 * 1000.0 / fps).round() as i64) * 1_000_000).collect()
    }

    /// H323: priemer, nie medián – 23,976 v ms (41/42 ms) a 25 s obrazmi B v poradí dekódovania.
    #[test]
    fn h323_fps_z_casov_ms_a_obrazy_b() {
        let f = fps_z_casov(&casy_ms(24000.0 / 1001.0, 50)).unwrap();
        assert!(odchylka(f, 24000.0 / 1001.0) < 0.0006, "{f}");
        // obrazy B prehodené (poradie dekódovania), koniec okna bez posledného B – medzera sa nepočíta
        let mut pts = casy_ms(25.0, 50);
        for k in (1..47).step_by(3) {
            pts.swap(k, k + 1);
        }
        pts.pop();
        let f = fps_z_casov(&pts).unwrap();
        assert!(odchylka(f, 25.0) < 1e-9, "{f}");
        // medzera (posun) uprostred sa nepočíta
        let mut pts = casy_ms(25.0, 30);
        pts.extend(casy_ms(25.0, 30).iter().map(|t| t + 60_000_000_000));
        assert!(odchylka(fps_z_casov(&pts).unwrap(), 25.0) < 1e-9);
        assert_eq!(fps_z_casov(&casy_ms(25.0, 5)), None, "málo časov");
    }

    /// H323: bežné hodnoty – 25,02 → 25, 23,98 → 23,976, 24,01 → 24; ďaleko od bežnej bez zmeny.
    #[test]
    fn h323_bezna_frekvencia() {
        assert_eq!(bezna(25.02), 25.0);
        assert_eq!(bezna(23.98), 24000.0 / 1001.0);
        assert_eq!(bezna(24.01), 24.0);
        assert_eq!(bezna(49.9), 50.0);
        assert_eq!(bezna(59.95), 60000.0 / 1001.0);
        assert_eq!(bezna(15.0), 15.0);
    }

    /// H323: film B – kontajner 24, časy 25 → 25 z časov; zhoda do 1 % → kontajner (23,976 ostáva aj pri časoch
    /// v ms); bez kontajnera z časov; bez časov kontajner; pokazené časy sa nepoužijú.
    #[test]
    fn h323_rozhodnutie_frekvencie() {
        assert_eq!(rozhodni(Some(24.0), Some(25.0)), (Some(25.0), Zdroj::Casy));
        assert_eq!(rozhodni(Some(24.0), Some(25.003)), (Some(25.0), Zdroj::Casy));
        let k = 24000.0 / 1001.0;
        assert_eq!(rozhodni(Some(k), Some(23.99)), (Some(k), Zdroj::Kontajner));
        assert_eq!(rozhodni(Some(24.0), Some(23.98)), (Some(24.0), Zdroj::Kontajner));
        assert_eq!(rozhodni(Some(25.0), Some(50.0)), (Some(50.0), Zdroj::Casy), "50p hlásené ako 25");
        assert_eq!(rozhodni(None, Some(23.98)), (Some(k), Zdroj::Casy), "fMP4 z HLS – fps=?");
        assert_eq!(rozhodni(Some(25.0), None), (Some(25.0), Zdroj::Kontajner));
        assert_eq!(rozhodni(None, None), (None, Zdroj::Nic));
        assert_eq!(rozhodni(Some(25.0), Some(1000.0)), (Some(25.0), Zdroj::Kontajner), "pokazené časy");
        assert_eq!(rozhodni(Some(f64::NAN), Some(25.0)), (Some(25.0), Zdroj::Casy));
    }

    /// Skúšobný kontajner: stopa 0 obraz (tiky ms), stopa 1 zvuk; pakety zo zoznamu, posun na začiatok.
    #[derive(Debug)]
    struct Skusobny {
        stopy: Vec<Stopa>,
        pakety: Vec<Vysledok<Option<Paket>>>,
        i: usize,
        posunov: u32,
        /// koľkokrát ešte vráti „zatiaľ nič“ (zdroj zo siete vo vlákne)
        cakani: std::cell::Cell<u32>,
        /// posledné `None` bolo „zatiaľ nič“
        caka: bool,
    }

    fn stopa(druh: DruhStopy, kodek: Kodek) -> Stopa {
        Stopa {
            cislo: 1,
            druh,
            kodek,
            konfiguracia: Vec::new(),
            zakladna: Zlomok::novy(1, 1000).unwrap(),
            jazyk: None,
            meno: None,
            predvolena: true,
            vynutena: false,
            pre_nepocujucich: false,
            zvuk: None,
            video: None,
            oneskorenie_kodeku_ns: 0,
            predbeh_posunu_ns: 0,
        }
    }

    impl Kontajner for Skusobny {
        fn format(&self) -> FormatKontajnera {
            FormatKontajnera::Matroska
        }
        fn stopy(&self) -> &[Stopa] {
            &self.stopy
        }
        fn trvanie_ns(&self) -> Option<i64> {
            None
        }
        fn caka_na_udaje(&self) -> bool {
            self.caka
        }
        fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
            self.caka = self.cakani.get() > 0;
            if self.caka {
                self.cakani.set(self.cakani.get() - 1);
                return Ok(None);
            }
            let r = match self.pakety.get(self.i) {
                Some(Ok(p)) => Ok(p.clone()),
                Some(Err(e)) => Err(Chyba::PoskodeneData(format!("{e}"))),
                None => Ok(None),
            };
            self.i += 1;
            r
        }
        fn posun(&mut self, _ciel_ns: i64, _sposob: Posun) -> Vysledok<i64> {
            self.i = 0;
            self.posunov += 1;
            Ok(0)
        }
    }

    fn paket(stopa: usize, ms: i64) -> Paket {
        Paket { stopa, data: vec![stopa as u8; 10], pts: Some(ms), ..Paket::default() }
    }

    /// H323: predčítanie – 50 časov obrazu (25 snímok/s, kontajner 24), zvuk medzi nimi; jadro prehrávania dostane
    /// všetky pakety v tom istom poradí aj chybu na jej mieste; posun predčítané zahodí.
    #[test]
    fn h323_predcitanie_vrati_pakety_v_poradi() {
        let mut pakety = Vec::new();
        for i in 0..60i64 {
            pakety.push(Ok(Some(paket(0, i * 40))));
            pakety.push(Ok(Some(paket(1, i * 40 + 5))));
        }
        let vsetky: Vec<Paket> = pakety.iter().map(|p| p.as_ref().unwrap().clone().unwrap()).collect();
        let k = Skusobny {
            stopy: vec![stopa(DruhStopy::Video, Kodek::H264), stopa(DruhStopy::Zvuk, Kodek::Eac3)],
            pakety,
            i: 0,
            posunov: 0,
            cakani: std::cell::Cell::new(0),
            caka: false,
        };
        let (mut k, p) = predcitaj(Box::new(k), 0);
        assert_eq!(p.pts_ns.len(), VZORIEK);
        assert_eq!(p.koniec, Koniec::Vzorky);
        assert_eq!(p.paketov, 2 * VZORIEK - 1, "obraz a zvuk po 50. obraz");
        let casy = fps_z_casov(&p.pts_ns);
        assert!(odchylka(casy.unwrap(), 25.0) < 1e-9);
        let (pouzite, zdroj) = rozhodni(Some(24.0), casy);
        assert_eq!((pouzite, zdroj), (Some(25.0), Zdroj::Casy));
        assert!(
            riadok(Some(24.0), casy, pouzite, zdroj, &p).starts_with(
                "FILM_FPS_START kontajner=24.000 casy=25.000 pouzite=25.000 zdroj=casy vzoriek=50 paketov=99 \
                 cakanie_ms="
            ),
            "{}",
            riadok(Some(24.0), casy, pouzite, zdroj, &p)
        );
        let mut znova = Vec::new();
        while let Ok(Some(p)) = k.dalsi_paket() {
            znova.push(p);
        }
        assert_eq!(znova, vsetky, "nič sa nestratilo ani nezopakovalo");
        assert_eq!(k.stopy().len(), 2);
        assert_eq!(k.format(), FormatKontajnera::Matroska);

        // chyba počas predčítania sa vráti po predčítaných paketoch; posun zahodí predčítané
        let k = Skusobny {
            stopy: vec![stopa(DruhStopy::Video, Kodek::H264)],
            pakety: vec![
                Ok(Some(paket(0, 0))),
                Err(Chyba::PoskodeneData("x".into())),
                Ok(Some(paket(0, 40))),
            ],
            i: 0,
            posunov: 0,
            cakani: std::cell::Cell::new(0),
            caka: false,
        };
        let (mut k, p) = predcitaj(Box::new(k), 0);
        assert_eq!((p.koniec, p.paketov), (Koniec::Chyba, 1));
        assert_eq!(k.dalsi_paket().unwrap().unwrap().pts, Some(0));
        assert!(k.dalsi_paket().is_err());
        assert_eq!(k.dalsi_paket().unwrap().unwrap().pts, Some(40));
        assert_eq!(k.dalsi_paket().unwrap(), None);
        let k2 = Skusobny {
            stopy: vec![stopa(DruhStopy::Video, Kodek::H264)],
            pakety: (0..10).map(|i| Ok(Some(paket(0, i * 40)))).collect(),
            i: 0,
            posunov: 0,
            cakani: std::cell::Cell::new(0),
            caka: false,
        };
        let (mut k, p) = predcitaj(Box::new(k2), 0);
        assert_eq!((p.koniec, p.paketov), (Koniec::Subor, 10));
        assert_eq!(fps_z_casov(&p.pts_ns).map(|f| (f * 1000.0).round()), Some(25000.0));
        k.posun(0, Posun::KlucovyPred).unwrap();
        assert_eq!(k.dalsi_paket().unwrap().unwrap().pts, Some(0), "po posune odznova z pôvodného");

        // film zo S3: fronta vlákna je na začiatku prázdna („zatiaľ nič“) – to nie je koniec súboru
        let k3 = Skusobny {
            stopy: vec![stopa(DruhStopy::Video, Kodek::H264)],
            pakety: (0..60).map(|i| Ok(Some(paket(0, i * 40)))).collect(),
            i: 0,
            posunov: 0,
            cakani: std::cell::Cell::new(3),
            caka: false,
        };
        let (_, p) = predcitaj(Box::new(k3), 0);
        assert_eq!((p.koniec, p.pts_ns.len()), (Koniec::Vzorky, VZORIEK));
    }
}
