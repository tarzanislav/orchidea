//! **H504 – vyrovnanie hlasitosti filmov na krabičke** (voľba Vypnuté · Automaticky · Vždy, skupina Zvuk v Nastaveniach
//! a riadok Vyrovnať zvuk v okne prehrávača). Samotnú úpravu robí [`lyra_ladenie::vyrovnanie_filmu`]; tu je voľba,
//! pamäť filmov a poistky.
//!
//! - **Domov** drží voľbu na karte (`DOMOV/`, slot [`SLOT`]) a dáva ju prehrávačom v [`SUBOR`] (tmpfs, ako hlasitosť).
//!   Prehrávač súbor číta dvakrát za sekundu, takže zmena platí hneď aj počas filmu.
//! - **Automaticky, pamäť filmov:** pri prvom veľkom výkyve prehrávač pošle [`RIADOK_VYKYV`] a Domov si po filme uloží
//!   jeho odtlačok. Nabudúce ho spustí s [`PREMENNA`]`=ano` a vyrovnanie je zapnuté od začiatku. Úloha prehrávača nemá
//!   id titulu, preto je kľúčom jednosmerný odtlačok toho, čím sa ten istý film pozná aj inde (názov, podnázov, dĺžka).
//!   Odtlačok je len na karte – nie v denníku ani v hláseniach.
//! - **Teplo:** nad začiatkom brzdenia filmu (strážca, `/run/sklenik/teplo`) sa vyrovnanie aj meranie potichu vypne
//!   ešte o [`PRED_BRZDENIM_C`] °C skôr a vráti sa, keď krabička vychladne o [`NAVRAT_C`] °C. Keby úprava sama brala
//!   viac než [`NAJVIAC_PROMILE`] ‰ času zvuku, vypne sa do konca filmu.
//! - **Priechod** (AC-3 priamo do televízora) krabička nedekóduje, teda ani nevyrovnáva: úprava sa nevloží a okno
//!   prehrávača voľbu neponúkne.
//! - **Vypnuté:** dva razy za sekundu sa prečíta jeden malý súbor v pamäti, zvuk ide ďalej nedotknutý.
//!
//! Záznam raz za film, len keď bolo čo vyrovnávať alebo merať: `FILM_VYROVNANIE rezim=<kód> zaplo_s=<s|->
//! zisk_min=<dB|-> zisk_max=<dB|-> procesor_promile=<n> teplo=<počet zásahov> pretazenie=ano|nie`.

use crate::s3::{MiestoS3, citaj_slot, zapis_slot};
use lyra_ladenie::vyrovnanie_filmu::{Rezim, VyrovnanieFilmu};
use orchidea_media::prehravanie::Prehravanie;
use orchidea_media::zvuk::{BlokZvuku, UpravaZvuku};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Platná voľba pre prehrávače.
const SUBOR: &str = "/run/sklenik/vyrovnanie-filmov";
/// Tepelný rozpočet strážcu (zapisuje ho raz za 30 s a pri zmene výkonu).
const ROZPOCET: &str = "/run/sklenik/teplo";
const SLOT: &str = "vyrovnanie-filmov";
const VERZIA: &str = "v1";
/// Najviac zapamätaných filmov; najstarší vypadne.
const NAJVIAC_FILMOV: usize = 200;
/// Prostredie prehrávača filmu: `ano` = film minule vyrovnanie potreboval; bez premennej si to nikto nepamätá
/// (živá televízia).
pub const PREMENNA: &str = "KLIC_FILM_VYROVNAT";
/// Riadky prehrávača pre Domov. Začínajú `S3_`, do denníka preto nejdú.
pub const RIADOK_VYKYV: &str = "S3_VYKYV";
pub const RIADOK_VOLBA: &str = "S3_VYROVNANIE ";

const KONTROLA: Duration = Duration::from_millis(500);
const KONTROLA_TEPLA: Duration = Duration::from_secs(5);
/// O koľko skôr než strážca začne film brzdiť.
pub const PRED_BRZDENIM_C: f64 = 1.0;
/// O koľko musí krabička vychladnúť, kým sa vyrovnanie vráti.
pub const NAVRAT_C: f64 = 3.0;
/// Najviac času procesora z času zvuku; meria sa po úsekoch [`USEK_NS`].
pub const NAJVIAC_PROMILE: u64 = 150;
const USEK_NS: u64 = 10_000_000_000;

// ---------------------------------------------------------------------------------------------------------------
// prehrávač
// ---------------------------------------------------------------------------------------------------------------

fn citaj_volbu(subor: &Path) -> Rezim {
    std::fs::read_to_string(subor).ok().and_then(|t| Rezim::z_kodu(&t)).unwrap_or_default()
}

fn zapis_volbu(subor: &Path, r: Rezim) -> io::Result<()> {
    if let Some(p) = subor.parent() {
        std::fs::create_dir_all(p)?;
    }
    let novy = subor.with_extension(format!("novy-{}", std::process::id()));
    std::fs::write(&novy, r.kod())?;
    std::fs::rename(&novy, subor)
}

/// Je na vyrovnanie priteplo? `predtym` = posledná odpoveď (hysteréza); bez údajov nie.
fn horuco(rozpocet: &str, predtym: bool) -> bool {
    let pole = |k: &str| crate::klon::z_rozpoctu(rozpocet, k);
    let (Some(teplota), Some(strop)) = (pole("teplota"), pole("strop")) else { return false };
    let prah = strop - crate::strazca::BRZDENIE_POD_STROPOM - PRED_BRZDENIM_C;
    teplota >= if predtym { prah - NAVRAT_C } else { prah }
}

/// Úprava zvuku vložená do prehrávania filmu.
#[derive(Debug)]
struct Uprava {
    v: VyrovnanieFilmu,
    subor: PathBuf,
    rozpocet: PathBuf,
    kontrola: Option<Instant>,
    kontrola_tepla: Option<Instant>,
    horuco: bool,
    pretazenie: bool,
    /// Domov si film vie zapamätať
    pamata_sa: bool,
    /// posledná voľba okrem Vypnuté (do záznamu)
    rezim: Rezim,
    /// čas procesora a zvuku, ktorý úpravou prešiel: spolu a v rozrobenom úseku (ns)
    spolu: (u64, u64),
    usek: (u64, u64),
}

impl Uprava {
    fn nova(subor: &Path, rozpocet: &Path, pamat: Option<bool>) -> Uprava {
        let rezim = citaj_volbu(subor);
        Uprava {
            v: VyrovnanieFilmu::nove(rezim, pamat == Some(true)),
            subor: subor.into(),
            rozpocet: rozpocet.into(),
            kontrola: None,
            kontrola_tepla: None,
            horuco: false,
            pretazenie: false,
            pamata_sa: pamat.is_some(),
            rezim,
            spolu: (0, 0),
            usek: (0, 0),
        }
    }

    fn skontroluj(&mut self, teraz: Instant) {
        let uplynulo = |od: Option<Instant>, d| od.is_none_or(|t| teraz.saturating_duration_since(t) >= d);
        if !uplynulo(self.kontrola, KONTROLA) {
            return;
        }
        self.kontrola = Some(teraz);
        let r = citaj_volbu(&self.subor);
        if r != self.v.rezim() {
            self.v.nastav(r);
            if r != Rezim::Vypnute {
                self.rezim = r;
            }
        }
        if r != Rezim::Vypnute && uplynulo(self.kontrola_tepla, KONTROLA_TEPLA) {
            self.kontrola_tepla = Some(teraz);
            let t = std::fs::read_to_string(&self.rozpocet).unwrap_or_default();
            self.horuco = horuco(&t, self.horuco);
            self.v.teplo(self.horuco || self.pretazenie);
        }
    }

    /// Započíta prácu s jedným blokom a stráži, aby úprava nebrzdila prehrávanie.
    fn zapocitaj(&mut self, praca_ns: u64, zvuk_ns: u64) {
        for s in [&mut self.spolu, &mut self.usek] {
            *s = (s.0 + praca_ns, s.1 + zvuk_ns);
        }
        if self.usek.1 >= USEK_NS {
            if self.usek.0 * 1000 > self.usek.1 * NAJVIAC_PROMILE {
                self.pretazenie = true;
                self.v.teplo(true);
            }
            self.usek = (0, 0);
        }
    }
}

impl UpravaZvuku for Uprava {
    fn treba(&mut self) -> bool {
        self.skontroluj(Instant::now());
        self.v.treba()
    }

    fn uprav(&mut self, blok: &mut BlokZvuku) {
        let od = Instant::now();
        self.v.uprav(blok);
        let zvuk = blok.ramcov as u64 * 1_000_000_000 / u64::from(blok.frekvencia.max(1));
        self.zapocitaj(od.elapsed().as_nanos() as u64, zvuk);
        if self.v.vezmi_vykyv() && self.pamata_sa {
            println!("{RIADOK_VYKYV}");
        }
    }

    fn prerusenie(&mut self) {
        self.v.prerusenie();
    }

    fn oneskorenie_ns(&self) -> i64 {
        self.v.oneskorenie_ns()
    }

    fn zaznam(&self) -> Option<String> {
        if self.spolu.1 == 0 {
            return None;
        }
        let p = self.v.priebeh();
        let db = |z: Option<f64>| z.map_or("-".into(), |z| format!("{z:.1}"));
        Some(format!(
            "FILM_VYROVNANIE rezim={} zaplo_s={} zisk_min={} zisk_max={} procesor_promile={} teplo={} pretazenie={}",
            self.rezim.kod(),
            p.zaplo_ns.map_or("-".into(), |t| (t / 1_000_000_000).to_string()),
            db(p.zisk.map(|z| z.0)),
            db(p.zisk.map(|z| z.1)),
            self.spolu.0 * 1000 / self.spolu.1,
            p.tepla,
            if self.pretazenie { "ano" } else { "nie" },
        ))
    }
}

/// Dekóduje zvuk tohto prehrávania krabička (nejde nedotknutý do televízora)?
fn dekoduje_krabicka(p: &Prehravanie) -> bool {
    p.info().zvuk.as_ref().is_some_and(|z| z.nastavenie.priechod.is_none())
}

/// Vloží vyrovnanie do cesty zvuku filmu alebo stanice; pri priechode nič.
pub fn vloz(p: &mut Prehravanie) {
    if dekoduje_krabicka(p) {
        let pamat = std::env::var(PREMENNA).ok().map(|h| h == "ano");
        p.nastav_upravu_zvuku(Some(Box::new(Uprava::nova(Path::new(SUBOR), Path::new(ROZPOCET), pamat))));
    }
}

/// Voľba pre okno Zvuk a titulky; `None` = tento zvuk sa vyrovnať nedá.
pub fn ponuka(p: &Prehravanie) -> Option<Rezim> {
    dekoduje_krabicka(p).then(|| citaj_volbu(Path::new(SUBOR)))
}

/// Voľba z okna prehrávača: platí hneď, Domov ju uloží.
pub fn zvol_v_prehravaci(r: Rezim) {
    if let Err(e) = zapis_volbu(Path::new(SUBOR), r) {
        println!("FILM_UPOZORNENIE vyrovnanie hlasitosti: {e}");
    }
    println!("{RIADOK_VOLBA}{}", r.kod());
}

// ---------------------------------------------------------------------------------------------------------------
// Domov
// ---------------------------------------------------------------------------------------------------------------

/// Odtlačok filmu; bez názvu alebo dĺžky sa film spoznať nedá.
fn odtlacok(popis: &lyra_prud::s3::PopisUlohy, dlzka_ms: Option<u64>) -> Option<u64> {
    use orchidea_kryptografia::Odtlacok;
    let nazov = popis.nazov.as_deref().filter(|n| !n.trim().is_empty())?;
    let t = format!("{nazov}\n{}\n{}", popis.podnazov.as_deref().unwrap_or(""), dlzka_ms?);
    let o = orchidea_kryptografia::sha2::Sha256::z(t.as_bytes());
    Some(o[..8].iter().fold(0, |a, b| a << 8 | u64::from(*b)))
}

/// Obsah slotu na karte.
#[derive(Debug, Clone, Default, PartialEq)]
struct Pamat {
    rezim: Rezim,
    /// odtlačky filmov, najnovší prvý
    filmy: Vec<u64>,
}

impl Pamat {
    fn z_textu(t: &str) -> Pamat {
        let mut r = t.lines();
        if r.next() != Some(VERZIA) {
            return Pamat::default();
        }
        let rezim = r.next().and_then(Rezim::z_kodu).unwrap_or_default();
        let filmy = r.filter_map(|x| u64::from_str_radix(x, 16).ok()).take(NAJVIAC_FILMOV).collect();
        Pamat { rezim, filmy }
    }

    fn text(&self) -> String {
        let filmy: String = self.filmy.iter().map(|f| format!("\n{f:016x}")).collect();
        format!("{VERZIA}\n{}{filmy}", self.rezim.kod())
    }

    fn pridaj(&mut self, film: u64) {
        self.filmy.retain(|f| *f != film);
        self.filmy.insert(0, film);
        self.filmy.truncate(NAJVIAC_FILMOV);
    }
}

/// Stav Domova: čo je na karte a čo na ňu ešte len treba zapísať.
#[derive(Debug, Default)]
struct Stav {
    /// `None` = karta sa zatiaľ nedala prečítať
    karta: Option<Pamat>,
    rezim: Option<Rezim>,
    filmy: Vec<u64>,
}

impl Stav {
    fn rezim(&self) -> Rezim {
        self.rezim.or(self.karta.as_ref().map(|k| k.rezim)).unwrap_or_default()
    }

    fn pozna(&self, film: u64) -> bool {
        self.filmy.contains(&film) || self.karta.as_ref().is_some_and(|k| k.filmy.contains(&film))
    }

    /// Treba na kartu siahnuť?
    fn caka(&self) -> bool {
        self.karta.is_none() || self.rezim.is_some() || !self.filmy.is_empty()
    }

    /// Zmeny `rezim` a `filmy` sú na karte (`nova` = jej obsah); čo medzitým pribudlo, ostáva čakať.
    fn zapisane(&mut self, nova: Pamat, rezim: Option<Rezim>, filmy: &[u64]) {
        self.karta = Some(nova);
        self.filmy.retain(|f| !filmy.contains(f));
        if self.rezim == rezim {
            self.rezim = None;
        }
    }
}

/// Prečíta kartu, doplní zmeny a zapíše ju, len keď sa niečo zmenilo. Vráti nový obsah.
fn dopln_kartu(m: &impl MiestoS3, rezim: Option<Rezim>, filmy: &[u64]) -> io::Result<Pamat> {
    let o = m.otvor()?;
    let na_karte = citaj_slot(o.priecinok(), SLOT)?;
    let na_karte = na_karte.map(|b| Pamat::z_textu(&String::from_utf8_lossy(&b))).unwrap_or_default();
    let mut nova = na_karte.clone();
    nova.rezim = rezim.unwrap_or(nova.rezim);
    filmy.iter().for_each(|f| nova.pridaj(*f));
    if nova != na_karte {
        zapis_slot(o.priecinok(), SLOT, nova.text().as_bytes())?;
    }
    Ok(nova)
}

static STAV: Mutex<Option<Stav>> = Mutex::new(None);
/// Kartu zosúlaďuje naraz jedno vlákno; [`STAV`] sa počas toho nedrží, obrazovka na kartu nečaká.
static KARTA: Mutex<()> = Mutex::new(());

fn so_stavom<T>(f: impl FnOnce(&mut Stav) -> T) -> T {
    f(STAV.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

/// Dá prehrávačom platnú voľbu. Kým sa karta neprečíta, platí to, čo im dal predošlý Domov.
fn zverejni() {
    let r = so_stavom(|s| (s.karta.is_some() || s.rezim.is_some()).then(|| s.rezim()));
    if let Some(Err(e)) = r.map(|r| zapis_volbu(Path::new(SUBOR), r)) {
        println!("TV vyrovnanie hlasitosti filmov: prehrávač voľbu nedostane ({e})");
    }
}

fn zosulad() {
    let _jeden = KARTA.lock().unwrap_or_else(|e| e.into_inner());
    let Some((rezim, filmy)) = so_stavom(|s| s.caka().then(|| (s.rezim, s.filmy.clone()))) else { return };
    let r = match crate::pocasie_domova::karta() {
        Some(k) => dopln_kartu(&k, rezim, &filmy),
        None => Err(io::Error::other("karta nedostupná")),
    };
    match r {
        Ok(nova) => so_stavom(|s| s.zapisane(nova, rezim, &filmy)),
        // zmeny počkajú na ďalšiu príležitosť (koniec filmu, Nastavenia)
        Err(e) => println!("TV vyrovnanie hlasitosti filmov: karta zatiaľ nie ({e})"),
    }
    zverejni();
}

/// Prečíta voľbu z karty a zapíše čakajúce zmeny mimo vlákna obrazovky – štart Domova a koniec filmu.
pub fn zosulad_na_pozadi() {
    if so_stavom(|s| s.caka())
        && let Err(e) = std::thread::Builder::new().name("vyrovnanie".into()).spawn(zosulad)
    {
        println!("TV vyrovnanie hlasitosti filmov: vlákno sa nespustilo ({e})");
    }
}

/// Platná voľba (Nastavenia).
pub fn volba() -> Rezim {
    so_stavom(|s| s.rezim())
}

/// Nová voľba z Nastavení: platí hneď, na kartu ide na pozadí.
pub fn nastav(r: Rezim) {
    println!("TV nastavenia: vyrovnanie hlasitosti filmov {}", r.kod());
    so_stavom(|s| s.rezim = Some(r));
    zverejni();
    zosulad_na_pozadi();
}

/// Premenná pre prehrávač tohto filmu.
pub fn prostredie(u: &lyra_prud::UlohaS3) -> (&'static str, &'static str) {
    let pozna = odtlacok(&u.popis, u.dlzka_ms).is_some_and(|f| so_stavom(|s| s.pozna(f)));
    (PREMENNA, if pozna { "ano" } else { "nie" })
}

/// Riadok prehrávača filmu `u`: výkyv alebo voľba z jeho okna. Na kartu až po filme ([`zosulad_na_pozadi`]).
pub fn riadok_prehravaca(r: &str, u: &lyra_prud::UlohaS3) {
    if r.starts_with(RIADOK_VYKYV) || r.starts_with(RIADOK_VOLBA) {
        so_stavom(|s| prijmi(s, r, odtlacok(&u.popis, u.dlzka_ms)));
    }
}

fn prijmi(s: &mut Stav, r: &str, film: Option<u64>) {
    if r.trim() == RIADOK_VYKYV {
        if let Some(f) = film.filter(|f| !s.pozna(*f)) {
            s.filmy.push(f);
        }
    } else if let Some(v) = r.strip_prefix(RIADOK_VOLBA).and_then(Rezim::z_kodu) {
        s.rezim = Some(v);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_media::zvuk::{RozlozenieKanalov, VzorkyZvuku};

    struct Priecinok(PathBuf);

    impl Priecinok {
        fn novy(meno: &str) -> Priecinok {
            let p = std::env::temp_dir().join(format!("orchidea-h504-{meno}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Priecinok(p)
        }
    }

    impl Drop for Priecinok {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Blok 20 ms šumu s danou amplitúdou.
    fn blok(amplituda: f32, i: usize) -> BlokZvuku {
        let mut x = 0x9e37_79b9_u32.wrapping_mul(i as u32 + 1) | 1;
        let mut v = Vec::with_capacity(1920);
        for _ in 0..960 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            v.push(amplituda * (x as f32 / u32::MAX as f32 * 2.0 - 1.0));
        }
        v.extend_from_within(..);
        let mut b = BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO);
        (b.ramcov, b.vzorky, b.pts_ns) = (960, VzorkyZvuku::F32(v), Some(i as i64 * 20_000_000));
        b
    }

    /// Zahrá bloky od `od` po `po`; vráti, koľko z nich úprava dostala.
    fn hraj(u: &mut Uprava, amplituda: f32, od: usize, po: usize) -> usize {
        let mut upravenych = 0;
        for i in od..po {
            // kontroly, akoby medzi blokmi ubehol čas zvuku
            (u.kontrola, u.kontrola_tepla) = (None, None);
            if u.treba() {
                u.uprav(&mut blok(amplituda, i));
                upravenych += 1;
            }
        }
        // skúška beží na zdieľanom stroji: o záťaži tu nerozhoduje
        u.pretazenie = false;
        u.usek = (0, 0);
        upravenych
    }

    #[test]
    fn volba_pocas_filmu_a_zaznam() {
        let p = Priecinok::novy("volba");
        let (subor, teplo) = (p.0.join("run/volba"), p.0.join("teplo"));
        let mut u = Uprava::nova(&subor, &teplo, None);
        assert_eq!(hraj(&mut u, 0.02, 0, 100), 0, "bez súboru vypnuté");
        assert_eq!(u.zaznam(), None);
        zapis_volbu(&subor, Rezim::Vzdy).unwrap();
        assert_eq!(hraj(&mut u, 0.02, 100, 400), 300);
        zapis_volbu(&subor, Rezim::Vypnute).unwrap();
        let dobeh = hraj(&mut u, 0.02, 400, 600);
        assert!((1..100).contains(&dobeh), "zisk sa vráti a potom nič: {dobeh}");
        let z = u.zaznam().unwrap();
        println!("{z}");
        assert!(z.starts_with("FILM_VYROVNANIE rezim=vzdy zaplo_s=2 zisk_min="), "{z}");
        assert!(z.ends_with(" teplo=0 pretazenie=nie") && z.contains(" procesor_promile="), "{z}");
    }

    #[test]
    fn teplo_vyrovnanie_vypne_skor_nez_strazca_brzdi() {
        let t = |c: f64| format!("ciel=60\nstrop=72\nteplota={c:.1}\n");
        assert!(!horuco(&t(66.9), false) && horuco(&t(67.0), false), "strážca brzdí od 68 °C");
        assert!(horuco(&t(64.5), true) && !horuco(&t(63.9), true));
        assert!(!horuco("", true) && !horuco("strop=72\nteplota=nezname\n", false));

        let p = Priecinok::novy("teplo");
        let (subor, teplo) = (p.0.join("volba"), p.0.join("teplo"));
        zapis_volbu(&subor, Rezim::Vzdy).unwrap();
        std::fs::write(&teplo, t(60.0)).unwrap();
        let mut u = Uprava::nova(&subor, &teplo, None);
        hraj(&mut u, 0.02, 0, 400);
        assert!(u.v.zisk_db() > 3.0);
        std::fs::write(&teplo, t(68.0)).unwrap();
        hraj(&mut u, 0.02, 400, 800);
        assert!(!u.v.treba() && u.v.zisk_db() == 0.0, "horúco: nula práce");
        std::fs::write(&teplo, t(62.0)).unwrap();
        hraj(&mut u, 0.02, 800, 1200);
        assert!(u.v.zisk_db() > 3.0);
        assert!(u.zaznam().unwrap().contains(" teplo=1 "));
    }

    #[test]
    fn pridraha_uprava_sa_vypne() {
        let p = Priecinok::novy("zataz");
        let subor = p.0.join("volba");
        zapis_volbu(&subor, Rezim::Vzdy).unwrap();
        let mut u = Uprava::nova(&subor, &p.0.join("teplo"), None);
        u.zapocitaj(USEK_NS / 10, USEK_NS);
        assert!(!u.pretazenie && u.v.treba());
        u.zapocitaj(USEK_NS / 5, USEK_NS);
        assert!(u.pretazenie && !u.v.treba());
        u.skontroluj(Instant::now());
        assert!(!u.v.treba(), "do konca filmu");
    }

    #[test]
    fn odtlacok_filmu() {
        let o = |nazov: &str, podnazov: Option<&str>, dlzka_ms| {
            let popis = lyra_prud::s3::PopisUlohy {
                nazov: Some(nazov.into()),
                podnazov: podnazov.map(Into::into),
                ..Default::default()
            };
            odtlacok(&popis, dlzka_ms)
        };
        let a = o("Film", None, Some(5_400_000));
        assert!(a.is_some() && a == o("Film", None, Some(5_400_000)));
        for iny in [
            o("Film 2", None, Some(5_400_000)),
            o("Film", Some("S1"), Some(5_400_000)),
            o("Film", None, Some(5_400_001)),
        ] {
            assert!(iny.is_some() && iny != a);
        }
        assert_eq!((o("Film", None, None), o(" ", None, Some(1))), (None, None));
    }

    #[test]
    fn pamat_na_karte() {
        let mut m = Pamat { rezim: Rezim::Automaticky, filmy: Vec::new() };
        (0..NAJVIAC_FILMOV as u64 + 5).for_each(|f| m.pridaj(f));
        m.pridaj(100);
        assert_eq!((m.filmy.len(), m.filmy[0], m.filmy[1]), (NAJVIAC_FILMOV, 100, NAJVIAC_FILMOV as u64 + 4));
        assert_eq!(Pamat::z_textu(&m.text()), m);
        assert_eq!(Pamat::z_textu("v2\nvzdy"), Pamat::default());
        assert_eq!(Pamat::z_textu("v1\nvzdy\nxyz\n0a"), Pamat { rezim: Rezim::Vzdy, filmy: vec![10] });
    }

    /// Karta je pri štarte aj po filme zaneprázdnená: voľba ani film sa nestratia a neprepíšu, čo na nej je.
    #[test]
    fn zaneprazdnena_karta() {
        let k = crate::karta_pripojenie::skusobne_jadro::Karta::nova("vyrovnanie");
        let karta = crate::pocasie_domova::KartaDomova(k.oddiely());
        let zosulad = |s: &mut Stav| {
            let (rezim, filmy) = (s.rezim, s.filmy.clone());
            dopln_kartu(&karta, rezim, &filmy).map(|n| s.zapisane(n, rezim, &filmy))
        };
        let mut prvy = Stav::default();
        prijmi(&mut prvy, "S3_VYROVNANIE vzdy", None);
        prijmi(&mut prvy, RIADOK_VYKYV, Some(7));
        prijmi(&mut prvy, RIADOK_VYKYV, None);
        prijmi(&mut prvy, "S3_PRIEBEH udalost=stop", Some(9));
        zosulad(&mut prvy).unwrap();
        assert!(!prvy.caka());

        let mut s = Stav::default();
        k.zaneprazdni(u32::MAX);
        assert!(zosulad(&mut s).is_err());
        assert_eq!((s.rezim(), s.pozna(7)), (Rezim::Vypnute, false));
        prijmi(&mut s, RIADOK_VYKYV, Some(8));
        assert!(s.pozna(8), "v tomto behu sa film pozná aj bez karty");
        k.uvolni();
        zosulad(&mut s).unwrap();
        assert_eq!((s.rezim(), s.pozna(7), s.pozna(8), s.pozna(9)), (Rezim::Vzdy, true, true, false));
        assert_eq!(s.karta, Some(Pamat { rezim: Rezim::Vzdy, filmy: vec![8, 7] }));
        // voľba zmenená počas zápisu sa nestratí
        prijmi(&mut s, "S3_VYROVNANIE vypnute", None);
        s.zapisane(Pamat::default(), Some(Rezim::Vzdy), &[]);
        assert!(s.caka() && s.rezim() == Rezim::Vypnute);
    }
}
