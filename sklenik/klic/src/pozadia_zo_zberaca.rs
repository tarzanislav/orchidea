//! **H484 – pozadia šetriča Filmy zo zberača v domácej sieti a pribalené na kľúči (strana krabičky)** – protokol
//! v [`sklenik_korene::pozadia_tmdb`]. Vlastník 27. 12. 2026 17:50: krabička si obrázky šetriča **sama nesťahuje**
//! (nápor na Kinovňu) – pribalí ich Zapisovač na kľúč (súkromný obraz), v domácej sieti ich dopĺňa zberač.
//!
//! - **Priečinok** [`kp::PRIECINOK_KARTY`] na 2. oddiele (`ORCHIDEA/PAMAT/POZADIA-TMDB/` – číta ho šetrič Filmy
//!   H483): obrázky s menom zberača (`tmdb-<f|s>-<id>-<cesta>.jpg`) a ZOZNAM.TXT – to isté pre pribalené aj
//!   skopírované zo zberača (zápis atomicky cez dočasný súbor a premenovanie). V tom istom priečinku je aj vlastný
//!   zber H483 (`stav.txt`) – tento modul maže len obrázky zo svojho ZOZNAM.TXT, nikdy iné.
//! - **Podmienky TMDB (6 mesiacov):** [`uprac`] zmaže obrázky stiahnuté z TMDB pred 120 dňami a viac (deň je
//!   v ZOZNAM.TXT od zberača – aj pribalené na kľúči u kamaráta) a riadky bez súboru; volať raz za deň.
//! - **Zo zberača** ([`Klient::krok`], proces TV): index bez názvov najviac raz za 6 h (odtlačok – rovnaký = nič),
//!   potom **najviac 1 obrázok za 20 s**, len tituly knižnice krabičky (`moje` = id položiek S3), len keď hostiteľ
//!   povie `smie` (nič nehrá, pokoj, chlad – rovnako ako šetriče H240), do [`NAJVIAC_BAJTOV`]. Overí dĺžku, začiatok
//!   JPEG a SHA-256 z indexu. Bez odpovede 3 min (mimo domácej siete) → 15 min nič. **Len domáca sieť** – správy idú
//!   kanálom zberača (kľúč domácnosti) cez proces 1 ([`vybav`]); von nič, kľúč TMDB krabička kvôli tomu nedostane.
//! - **Do denníka len počty.**
//!
//! **Zapojenie (H485):** proces 1 – `domov_zberaca::po_odpovedi_zberaca` ([`treba`], [`DALSIA`], [`vybav`]); proces
//! TV – vlastné vlákno s najnižšou prioritou ([`zapni`] z minútového kroku Domova): raz za minútu [`Klient::krok`],
//! raz za deň [`uprac`]. Kartu otvára len keď ju krok naozaj potrebuje (odpoveď s obrázkom, výber ďalšieho).
//! **Krabička bez zberača** (`rezim=pouzivatel` – [`ma_zberac`]) vlákno nespustí: pozadia na kľúči stačia.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sklenik_korene::pozadia_tmdb as kp;
use sklenik_korene::zber::Sprava;

use crate::setric_filmy::Priecinok;

/// Žiadosť procesu TV pre proces 1 a odpoveď zberača (v pamäti RAM).
pub const PRIECINOK_RUN: &str = "/run/sklenik/pozadia";
pub const SUBOR_ZIADOSTI: &str = "ziadost";
pub const SUBOR_ODPOVEDE: &str = "odpoved";
/// Odpoveď „zberač pozadia nedáva“ (starý zberač) v [`SUBOR_ODPOVEDE`].
pub const STARY_ZBERAC: &[u8] = b"-";
/// Najviac bajtov pozadí na karte (pribalené aj skopírované).
pub const NAJVIAC_BAJTOV: u64 = 3 << 30;
/// Bez odpovede toľko → zberač nie je (mimo domácej siete).
pub const CAKAT_NA_ZBERAC: Duration = Duration::from_secs(180);
/// Po nedostupnom zberači toľko nič.
pub const BEZ_ZBERACA: Duration = Duration::from_secs(15 * 60);
/// Proces 1: ďalšia otázka najskôr o toľko (žiadosť vybaví len pri existujúcej otázke zberača).
pub const PROCES1_KAZDYCH: Duration = Duration::from_secs(20);

/// Proces 1: čas ďalšej otázky (rytmus ako šetriče H252).
pub static DALSIA: Mutex<Option<Instant>> = Mutex::new(None);
/// Proces 1: posledný riadok záznamu (rovnaký sa neopakuje).
pub static POSLEDNY_RIADOK: Mutex<String> = Mutex::new(String::new());
/// Proces TV: krok klienta raz za toľko.
pub const KROK_KAZDYCH: Duration = Duration::from_secs(60);

/// Otvorenie priečinka pozadí na karte (na krabičke 2. oddiel len na čas volania).
pub type Otvor<'a> = &'a mut dyn FnMut() -> Option<Box<dyn Priecinok>>;

/// **Má krabička zberač?** Krabička používateľa (`rezim=pouzivatel`) ho nemá (`uplatni_rezim_pouzivatela` dá
/// `zberac = None`) – vtedy klient nič nerobí, šetrič berie len pozadia pribalené na kľúči.
pub fn ma_zberac(n: &sklenik_karta::NastavenieZariadenia) -> bool {
    n.zberac.is_some()
}

/// Chce proces TV niečo od zberača? (jeden `stat` v pamäti)
pub fn treba(run: &Path) -> bool {
    run.join(SUBOR_ZIADOSTI).exists()
}

/// **Proces 1:** žiadosť procesu TV zberaču, odpoveď do `run/odpoved`. Vráti čas do ďalšej otázky a riadok
/// záznamu (len chyby, bez obsahu).
pub fn vybav(
    poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    identita: Sprava,
    run: &Path,
) -> (Duration, Option<String>) {
    let subor = run.join(SUBOR_ZIADOSTI);
    let Ok(d) = std::fs::read(&subor) else { return (PROCES1_KAZDYCH, None) };
    let _ = std::fs::remove_file(&subor);
    if kp::ziadost_z_bajtov(&d).is_err() {
        return (PROCES1_KAZDYCH, None);
    }
    match poziadaj(identita.s("ziadost", kp::ZIADOST).s_obsahom(d)) {
        Ok(b) => match crate::s3_krajiny::zapis_run(run, SUBOR_ODPOVEDE, &b) {
            Ok(()) => (PROCES1_KAZDYCH, None),
            Err(e) => (
                BEZ_ZBERACA,
                Some(format!("pozadia šetriča: odpoveď zberača sa nedá odovzdať ({:?})", e.kind())),
            ),
        },
        Err(e) if e.contains(sklenik_korene::zber::BEZ_ZNACKY) || e.contains("neznáma žiadosť") => {
            let _ = crate::s3_krajiny::zapis_run(run, SUBOR_ODPOVEDE, STARY_ZBERAC);
            (BEZ_ZBERACA, Some("pozadia šetriča: zberač pozadia nedáva (starší zberač)".into()))
        }
        Err(_) => (BEZ_ZBERACA, None),
    }
}

/// Obrázky vlastného zberu H483 (`stav.txt`) – ten istý obrázok má rovnaké meno, kopírovať ho netreba; súbor
/// bez riadka v ZOZNAM.TXT aj v `stav.txt` (prerušený zápis) sa prepíše a zapíše.
fn vlastny_zber(dir: &Path) -> HashSet<String> {
    std::fs::read_to_string(dir.join(crate::setric_pozadia_tmdb::SUBOR_STAVU))
        .map(|t| crate::setric_pozadia_tmdb::Stav::z_textu(&t).obrazky().into_keys().collect())
        .unwrap_or_default()
}

/// Bajty pozadí v priečinku podľa ZOZNAM.TXT.
fn bajtov(z: &[kp::Zaznam]) -> u64 {
    z.iter().map(|x| x.bajtov).sum()
}

/// Atomický zápis (dočasný súbor a premenovanie).
fn zapis_atomicky(p: &Path, d: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let docasny = p.with_extension("tmp");
    let r = std::fs::File::create(&docasny)
        .and_then(|mut f| f.write_all(d).and_then(|_| f.sync_all()))
        .and_then(|_| std::fs::rename(&docasny, p));
    if r.is_err() {
        let _ = std::fs::remove_file(&docasny);
    }
    r
}

/// **Podmienky TMDB a poriadok** (bez siete, raz za deň): obrázky zo ZOZNAM.TXT stiahnuté z TMDB pred 120 dňami
/// a viac preč (súbor aj riadok), riadky bez súboru preč. Iné súbory priečinka (vlastný zber H483, vrecko) nikdy.
/// Vráti počet zmazaných obrázkov.
pub fn uprac(dir: &Path, dnes: u32) -> usize {
    let mut zoznam = kp::citaj_zoznam(dir);
    let pred = zoznam.len();
    let stare: HashSet<String> = kp::zastarane(&zoznam, dnes).map(|z| z.subor.clone()).collect();
    let mut zmazane = 0;
    for m in &stare {
        if kp::je_meno_obrazka(m) && std::fs::remove_file(dir.join(m)).is_ok() {
            zmazane += 1;
        }
    }
    zoznam.retain(|z| !stare.contains(&z.subor) && dir.join(&z.subor).is_file());
    if zoznam.len() != pred {
        let _ = zapis_atomicky(&dir.join(kp::ZOZNAM), kp::zoznam_do_textu(&zoznam).as_bytes());
    }
    zmazane
}

/// **Pre šetrič (H483):** pozadia na karte – (cesta k súboru, id položky S3), v poradí ZOZNAM.TXT (najnovšie tituly
/// najprv), len existujúce a nie staršie ako 120 dní. (Šetrič číta priečinok cez
/// [`crate::setric_pozadia_tmdb::obrazky_pre_setric`]; toto je rovnaké pravidlo pre skúšky súladu.)
#[cfg(test)]
pub fn pozadia_pre_setric(dir: &Path, dnes: u32) -> Vec<(std::path::PathBuf, String)> {
    kp::citaj_zoznam(dir)
        .into_iter()
        .filter(|z| dnes < z.den.saturating_add(kp::OBNOVIT_PO_DNOCH))
        .map(|z| (dir.join(&z.subor), z.id_s3))
        .filter(|(p, _)| p.is_file())
        .collect()
}

/// Čo krabička čaká od zberača.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Caka {
    Index,
    Obrazok(kp::Polozka),
}

/// **Klient zberača v procese TV** – index, čakajúca žiadosť, tempo.
#[derive(Debug, Default)]
pub struct Klient {
    index: Vec<kp::Polozka>,
    odtlacok: Option<String>,
    index_az: Option<Instant>,
    obrazok_az: Option<Instant>,
    caka: Option<(Caka, Instant)>,
    bez_zberaca_do: Option<Instant>,
    /// skopírované od štartu (do denníka)
    pub skopirovane: u32,
}

impl Klient {
    /// **Jeden krok:** odpoveď na čakajúcu žiadosť (index alebo obrázok do priečinka karty), potom nová žiadosť –
    /// len keď `smie`. `moje` = id položiek S3 knižnice krabičky. Kartu otvorí (`otvor`) len pri obrázku a pri výbere
    /// ďalšieho. Vráti riadok do denníka (len počty) pri novom indexe alebo chybe zápisu.
    pub fn krok(
        &mut self,
        run: &Path,
        otvor: Otvor<'_>,
        moje: &HashSet<String>,
        teraz: Instant,
        dnes: u32,
        smie: bool,
    ) -> Option<String> {
        let mut riadok = None;
        if let Some((c, od)) = self.caka.clone() {
            let p = run.join(SUBOR_ODPOVEDE);
            match std::fs::read(&p) {
                Ok(d) => {
                    let _ = std::fs::remove_file(&p);
                    self.caka = None;
                    riadok = self.odpoved(c, &d, otvor, teraz, dnes);
                }
                Err(_) if teraz.saturating_duration_since(od) >= CAKAT_NA_ZBERAC => {
                    let _ = std::fs::remove_file(run.join(SUBOR_ZIADOSTI));
                    self.caka = None;
                    self.bez_zberaca_do = Some(teraz + BEZ_ZBERACA);
                    return None;
                }
                Err(_) => return None,
            }
        }
        if !smie || self.bez_zberaca_do.is_some_and(|t| teraz < t) {
            return riadok;
        }
        let ziadost = if self.index_az.is_none_or(|t| teraz >= t) {
            self.index_az = Some(teraz + Duration::from_secs(kp::INDEX_KAZDYCH_S));
            Some((Caka::Index, kp::Ziadost::Zoznam { mam: self.odtlacok.clone(), kniznica: None }))
        } else if self.obrazok_az.is_none_or(|t| teraz >= t) && !self.index.is_empty() {
            self.dalsi_obrazok(otvor, moje, teraz, dnes)
                .map(|p| (Caka::Obrazok(p.clone()), kp::Ziadost::Obrazok { subor: p.subor }))
        } else {
            None
        };
        if let Some((c, z)) = ziadost
            && crate::s3_krajiny::zapis_run(run, SUBOR_ZIADOSTI, &kp::ziadost_do_bajtov(&z)).is_ok()
        {
            self.caka = Some((c, teraz));
        }
        riadok
    }

    /// Ďalší obrázok na kopírovanie (karta otvorená len na čas výberu): nie ten, čo už na karte je – zo ZOZNAM.TXT
    /// ani z vlastného zberu H483 (rovnaké meno = rovnaký obrázok, nekopíruje sa); plná karta → nič.
    fn dalsi_obrazok(
        &mut self,
        otvor: Otvor<'_>,
        moje: &HashSet<String>,
        teraz: Instant,
        dnes: u32,
    ) -> Option<kp::Polozka> {
        let Some(o) = otvor() else {
            self.obrazok_az = Some(teraz + BEZ_ZBERACA);
            return None;
        };
        let dir = o.cesta();
        let zoznam = kp::citaj_zoznam(dir);
        if bajtov(&zoznam) + kp::NAJVIAC_BAJTOV_OBRAZKA as u64 > NAJVIAC_BAJTOV {
            self.obrazok_az = Some(teraz + Duration::from_secs(kp::INDEX_KAZDYCH_S));
            return None;
        }
        let mam: HashSet<&str> = zoznam.iter().map(|z| z.subor.as_str()).collect();
        let vlastne = vlastny_zber(dir);
        let uz = |p: &kp::Polozka| mam.contains(p.subor.as_str()) || vlastne.contains(&p.subor);
        let p = kp::dalsi_na_kopirovanie(&self.index, moje, &uz, dnes).cloned();
        if p.is_none() {
            // všetko skopírované – znova až s novým indexom
            self.obrazok_az = self.index_az;
        }
        p
    }

    fn odpoved(&mut self, c: Caka, d: &[u8], otvor: Otvor<'_>, teraz: Instant, dnes: u32) -> Option<String> {
        if d == STARY_ZBERAC {
            self.bez_zberaca_do = Some(teraz + BEZ_ZBERACA);
            return None;
        }
        match (c, kp::odpoved_z_bajtov(d)) {
            (Caka::Index, Ok(kp::Odpoved::Zoznam { odtlacok, polozky })) => {
                let n = polozky.len();
                self.index = polozky;
                self.odtlacok = Some(odtlacok);
                Some(format!("pozadia šetriča: index zberača {n} obrázkov"))
            }
            (Caka::Index, Ok(kp::Odpoved::BezZmeny)) => None,
            (Caka::Obrazok(p), Ok(kp::Odpoved::Obrazok { subor, data })) => {
                self.obrazok_az = Some(teraz + Duration::from_secs(kp::KRABICKA_KAZDYCH_S));
                if kp::over_obrazok(&p, &subor, &data).is_err() {
                    self.index.retain(|x| x.subor != p.subor);
                    return Some("pozadia šetriča: obrázok zo zberača nesedí s indexom – vynechaný".into());
                }
                let r = otvor()
                    .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
                    .and_then(|o| uloz(o.cesta(), &p, &data, dnes));
                match r {
                    Ok(()) => {
                        self.skopirovane += 1;
                        None
                    }
                    Err(e) => {
                        self.obrazok_az = Some(teraz + BEZ_ZBERACA);
                        Some(format!("pozadia šetriča: obrázok sa nezapísal ({:?})", e.kind()))
                    }
                }
            }
            (Caka::Obrazok(p), _) => {
                // zberač obrázok už nemá (120 dní, limit) alebo zlá odpoveď – z indexu preč
                self.obrazok_az = Some(teraz + Duration::from_secs(kp::KRABICKA_KAZDYCH_S));
                self.index.retain(|x| x.subor != p.subor);
                None
            }
            (Caka::Index, _) => {
                self.bez_zberaca_do = Some(teraz + BEZ_ZBERACA);
                None
            }
        }
    }
}

/// Id položiek S3 knižnice krabičky (uložená knižnica, inak `nahradny`).
fn moje_tituly(nahradny: fn() -> Vec<crate::setric_pozadia_tmdb::Titul>) -> HashSet<String> {
    let k = crate::setric_pozadia_tmdb::katalog_kniznice();
    let id = |t: &crate::setric_pozadia_tmdb::Titul| t.id.clone();
    if k.is_empty() { nahradny().iter().map(id).collect() } else { k.iter().map(id).collect() }
}

static SPUSTENY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// **Hostiteľ (Domov, minútový krok; proces TV):** raz za proces spustí vlákno klienta – len keď krabička má zberač
/// ([`ma_zberac`] – rozhodne volajúci). `nahradny` – tituly, kým vlákno S3 nezverejní uloženú knižnicu; `smie` – nič
/// nehrá, pokoj, teplo pod stropom (rovnaká brána ako sťahovanie šetričov H240/H483).
pub fn zapni(nahradny: fn() -> Vec<crate::setric_pozadia_tmdb::Titul>, smie: fn() -> bool) {
    use std::sync::atomic::Ordering;
    if SPUSTENY.swap(true, Ordering::SeqCst) {
        return;
    }
    let r = std::thread::Builder::new().name("pozadia-zberac".into()).spawn(move || vlakno(nahradny, smie));
    if r.is_err() {
        SPUSTENY.store(false, Ordering::SeqCst);
    }
}

fn vlakno(nahradny: fn() -> Vec<crate::setric_pozadia_tmdb::Titul>, smie: fn() -> bool) {
    let _ = crate::sys::nizka_priorita();
    let run = Path::new(PRIECINOK_RUN);
    let mut k = Klient::default();
    let mut upratane: Option<u32> = None;
    let mut otvor = || {
        crate::pocasie_domova::karta()
            .and_then(|karta| karta.0.otvor_na_datovom(kp::PRIECINOK_KARTY).ok())
            .map(|o| Box::new(o) as Box<dyn Priecinok>)
    };
    loop {
        std::thread::sleep(KROK_KAZDYCH);
        let Some(dnes) = crate::setric_pozadia_tmdb::den_zo_siete() else { continue };
        if upratane != Some(dnes) {
            upratane = Some(dnes);
            if let Some(o) = otvor() {
                let n = uprac(o.cesta(), dnes);
                if n > 0 {
                    println!("SETRIC_POZADIA_ZBERAC zmazane_120_dni={n}");
                }
            }
        }
        let moze = smie() && !crate::predchladenie::drzi();
        let moje = if moze { moje_tituly(nahradny) } else { HashSet::new() };
        if let Some(r) = k.krok(run, &mut otvor, &moje, Instant::now(), dnes, moze && !moje.is_empty()) {
            println!("{r} (skopírované od štartu {})", k.skopirovane);
        }
    }
}

/// Uloží overený obrázok do `dir` a pridá riadok ZOZNAM.TXT (bez názvov – zberač ich krabičke neposiela; deň
/// stiahnutia z TMDB podľa zberača).
pub fn uloz(dir: &Path, p: &kp::Polozka, data: &[u8], dnes: u32) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut zoznam = kp::citaj_zoznam(dir);
    if zoznam.iter().any(|z| z.subor == p.subor) || !kp::cerstvy(p.den, dnes) {
        return Ok(());
    }
    zapis_atomicky(&dir.join(&p.subor), data)?;
    zoznam.push(kp::Zaznam {
        subor: p.subor.clone(),
        druh: p.druh,
        tmdb: p.tmdb,
        id_s3: p.id_s3.clone(),
        rok: None,
        nazov: String::new(),
        povodny: String::new(),
        den: p.den,
        sha256: p.sha256.clone(),
        cesta: p.cesta.clone(),
        bajtov: p.bajtov,
        kniznica: String::new(),
    });
    zapis_atomicky(&dir.join(kp::ZOZNAM), kp::zoznam_do_textu(&zoznam).as_bytes())
}

#[cfg(test)]
mod skusky {
    use super::*;
    use sklenik_korene::krajiny::Druh;

    fn docasny(meno: &str) -> std::path::PathBuf {
        let tmp =
            if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() };
        let d = tmp.join(format!("h484-klic-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Priečinok karty pre [`Klient::krok`] (v skúškach obyčajný priečinok).
    fn ot(p: &Path) -> impl FnMut() -> Option<Box<dyn Priecinok>> + '_ {
        move || Some(Box::new(p.to_path_buf()) as Box<dyn Priecinok>)
    }

    fn obrazok(i: u8) -> Vec<u8> {
        let mut v = vec![0xFF, 0xD8, 0xFF, 0xE0];
        v.resize(200 + usize::from(i), i);
        v
    }

    /// Zberač (priečinok `_setric-pozadia`) s tromi vymyslenými titulmi v poradí zberu.
    fn zberac(koren: &Path, den: u32) -> std::path::PathBuf {
        let dir = koren.join(kp::PRIECINOK_ZBERACA);
        std::fs::create_dir_all(&dir).unwrap();
        let mut z = Vec::new();
        for i in 1..=3u8 {
            let cesta = format!("/vymysl{i}.jpg");
            let data = obrazok(i);
            let subor = kp::meno_suboru(Druh::Film, u64::from(i), &cesta).unwrap();
            std::fs::write(dir.join(&subor), &data).unwrap();
            z.push(kp::Zaznam {
                subor,
                druh: Druh::Film,
                tmdb: u64::from(i),
                id_s3: format!("t{i}"),
                rok: Some(2020),
                nazov: format!("Vymyslený {i}"),
                povodny: String::new(),
                den,
                sha256: kp::sha256(&data),
                cesta,
                bajtov: data.len() as u64,
                kniznica: "0123456789abcdef".into(),
            });
        }
        std::fs::write(dir.join(kp::ZOZNAM), kp::zoznam_do_textu(&z)).unwrap();
        dir
    }

    /// **H484 – krabička ↔ zberač cez proces 1:** index raz, potom len obrázky titulov jej knižnice, najviac 1 za
    /// 20 s, nič keď nesmie (prehrávanie); overenie SHA-256; ZOZNAM.TXT na karte bez názvov; bez odpovede 3 min →
    /// 15 min nič (mimo domácej siete); starý zberač → nič.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h484_klient_len_moje_tituly_pomaly() {
        let koren = docasny("klient");
        let zdir = zberac(&koren, 1000);
        let (run, karta) = (koren.join("run"), koren.join("karta"));
        let moje: HashSet<String> = ["t3".to_string(), "t1".into()].into();
        let mut otazky = 0;
        // „zberač“ za procesom 1: odpoveď z priečinka zberača (protokol KORENÍ)
        let mut poziadaj = |s: Sprava| {
            otazky += 1;
            assert_eq!(s.pole("ziadost"), Some(kp::ZIADOST));
            kp::odpoved_zberaca(&zdir, &s.obsah).map(|x| x.0)
        };
        let mut k = Klient::default();
        let t0 = Instant::now();
        let s = |sek: u64| t0 + Duration::from_secs(sek);
        // nesmie (film) – žiadna žiadosť
        assert_eq!(k.krok(&run, &mut ot(&karta), &moje, t0, 1010, false), None);
        assert!(!treba(&run));
        let kolo =
            |k: &mut Klient, t: Instant, poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>| {
                let r = k.krok(&run, &mut ot(&karta), &moje, t, 1010, true);
                if treba(&run) {
                    vybav(poziadaj, Sprava::nova(), &run);
                }
                r
            };
        assert_eq!(kolo(&mut k, s(0), &mut poziadaj), None, "žiadosť o index");
        let r = kolo(&mut k, s(1), &mut poziadaj).unwrap();
        assert!(r.contains("index zberača 3 obrázkov") && !r.contains("Vymyslený"), "{r}");
        for i in 2..200 {
            kolo(&mut k, s(i), &mut poziadaj);
        }
        let na_karte = kp::citaj_zoznam(&karta);
        assert_eq!(na_karte.iter().map(|z| z.id_s3.as_str()).collect::<Vec<_>>(), ["t1", "t3"], "len moje");
        assert!(na_karte.iter().all(|z| z.nazov.is_empty()), "bez názvov");
        assert_eq!(na_karte[0].den, 1000, "deň stiahnutia z TMDB podľa zberača");
        assert_eq!(std::fs::read(karta.join(&na_karte[1].subor)).unwrap(), obrazok(3));
        // 1 index + 2 obrázky; nič navyše (najviac 1 obrázok za 20 s, index znova až o 6 h)
        assert_eq!(otazky, 3);
        assert_eq!(k.skopirovane, 2);
        // pre šetrič – v poradí, len existujúce
        assert_eq!(pozadia_pre_setric(&karta, 1010).len(), 2);
        // bez odpovede (mimo domácej siete): 3 min čaká, potom 15 min nič
        let mut k2 = Klient::default();
        let run2 = koren.join("run2");
        k2.krok(&run2, &mut ot(&karta), &moje, s(0), 1010, true);
        assert!(treba(&run2));
        k2.krok(&run2, &mut ot(&karta), &moje, s(181), 1010, true);
        assert!(!treba(&run2), "žiadosť preč");
        k2.krok(&run2, &mut ot(&karta), &moje, s(300), 1010, true);
        assert!(!treba(&run2), "15 min nič");
        // starý zberač
        let mut stary = |_s: Sprava| Err::<Vec<u8>, String>(sklenik_korene::zber::BEZ_ZNACKY.to_string());
        let mut k3 = Klient::default();
        let run3 = koren.join("run3");
        k3.krok(&run3, &mut ot(&karta), &moje, s(0), 1010, true);
        let (_, r) = vybav(&mut stary, Sprava::nova(), &run3);
        assert!(r.unwrap().contains("starší zberač"));
        k3.krok(&run3, &mut ot(&karta), &moje, s(1), 1010, true);
        k3.krok(&run3, &mut ot(&karta), &moje, s(30), 1010, true);
        assert!(!treba(&run3), "po starom zberači 15 min nič");
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// **H484 – podmienky TMDB na krabičke:** pribalené aj skopírované obrázky staršie ako 120 dní od stiahnutia
    /// preč (súbor aj riadok), riadky bez súboru preč; súbory mimo ZOZNAM.TXT (vlastný zber H483) nikdy.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h484_uprac_120_dni_na_karte() {
        let koren = docasny("uprac");
        let dir = zberac(&koren, 1000);
        std::fs::write(dir.join("tmdb-f-9-vlastny-zber-h483.jpg"), b"x").unwrap();
        std::fs::write(dir.join("stav.txt"), b"x").unwrap();
        std::fs::remove_file(dir.join("tmdb-f-2-vymysl2.jpg")).unwrap();
        assert_eq!(uprac(&dir, 1119), 0);
        assert_eq!(kp::citaj_zoznam(&dir).len(), 2, "riadok bez súboru preč");
        assert!(dir.join("tmdb-f-9-vlastny-zber-h483.jpg").exists(), "vlastný zber H483 nikdy");
        assert_eq!(pozadia_pre_setric(&dir, 1119).len(), 2);
        assert_eq!(pozadia_pre_setric(&dir, 1120).len(), 0, "120-dňové sa neukážu ani pred upratovaním");
        assert_eq!(uprac(&dir, 1120), 2);
        assert!(kp::citaj_zoznam(&dir).is_empty());
        assert!(dir.join("tmdb-f-9-vlastny-zber-h483.jpg").exists() && dir.join("stav.txt").exists());
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// **H485 – krabička používateľa bez zberača:** `rezim=pouzivatel` zabudne kľúč zberača → klient sa nespustí
    /// (pribalené pozadia stačia); krabička vlastníka s kľúčom zberača ho spustí.
    #[test]
    fn h485_bez_zberaca_u_pouzivatela_nic() {
        let kluc = "zberac=".to_string() + &"ab".repeat(32) + "\n";
        let (vlastnik, u) = sklenik_karta::NastavenieZariadenia::z_textu(&kluc);
        assert!(u.is_empty(), "{u:?}");
        assert!(ma_zberac(&vlastnik));
        let (pouzivatel, _) = sklenik_karta::NastavenieZariadenia::z_textu(&(kluc + "rezim=pouzivatel\n"));
        assert!(!ma_zberac(&pouzivatel), "u používateľa zberač nie je – klient nič nerobí");
        assert!(!ma_zberac(&sklenik_karta::NastavenieZariadenia::default()));
    }

    /// **H485 – súlad H483 ↔ H484:** obrázok skopírovaný zo zberača aj riadok pribalený Zapisovačom (12 polí,
    /// s názvami) šetrič Filmy prečíta (titul z katalógu Kinovne podľa id položky); obrázok vlastného zberu H483
    /// (`stav.txt`) klient nekopíruje a `uprac` ho nezmaže; dočasné súbory atomického zápisu šetrič neukáže.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h485_sulad_so_setricom_filmy() {
        use crate::setric_pozadia_tmdb as sp;
        let koren = docasny("sulad");
        let zdir = zberac(&koren, 1000);
        let karta = koren.join("karta");
        std::fs::create_dir_all(&karta).unwrap();
        // pribalené Zapisovačom: riadok t1 s názvami (ako `sadic::pribalenie::pozadia`)
        let zoznam = kp::citaj_zoznam(&zdir);
        std::fs::copy(zdir.join(&zoznam[0].subor), karta.join(&zoznam[0].subor)).unwrap();
        std::fs::write(karta.join(kp::ZOZNAM), kp::zoznam_do_textu(&zoznam[..1])).unwrap();
        // vlastný zber H483: ten istý obrázok ako t2 u zberača
        std::fs::copy(zdir.join(&zoznam[1].subor), karta.join(&zoznam[1].subor)).unwrap();
        let mut stav = sp::Stav::default();
        let mut z = sp::ZaznamTitulu::default();
        z.obrazky.push((zoznam[1].subor.clone(), 1005));
        stav.tituly.insert("t2".into(), z);
        std::fs::write(karta.join(sp::SUBOR_STAVU), stav.na_text()).unwrap();
        std::fs::write(karta.join("ZOZNAM.tmp"), b"x").unwrap();
        // klient: t1 (pribalený) ani t2 (vlastný zber) nekopíruje, len t3
        let (run, moje) = (koren.join("run"), ["t1", "t2", "t3"].map(String::from).into());
        let mut poziadaj = |s: Sprava| kp::odpoved_zberaca(&zdir, &s.obsah).map(|x| x.0);
        let mut k = Klient::default();
        let t0 = Instant::now();
        for i in 0..100 {
            k.krok(&run, &mut ot(&karta), &moje, t0 + Duration::from_secs(i), 1010, true);
            if treba(&run) {
                vybav(&mut poziadaj, Sprava::nova(), &run);
            }
        }
        assert_eq!(k.skopirovane, 1, "len t3");
        let na_karte = kp::citaj_zoznam(&karta);
        assert_eq!(na_karte.iter().map(|z| z.id_s3.as_str()).collect::<Vec<_>>(), ["t1", "t3"]);
        assert_eq!(na_karte[0].nazov, "Vymyslený 1", "pribalený riadok s názvom ostal");
        // šetrič Filmy: 12 polí prečíta, titul z katalógu (skopírovaný riadok je bez názvu)
        let text = std::fs::read_to_string(karta.join(kp::ZOZNAM)).unwrap();
        let pribalene = sp::zoznam_pribalenych(&text);
        assert_eq!(pribalene.len(), 2);
        assert_eq!(pribalene[1].1.id, "t3");
        assert_eq!(pribalene[1].2, Some(1000), "deň stiahnutia z TMDB podľa zberača");
        let titul = |id: &str| sp::Titul {
            id: id.into(),
            serial: false,
            nazov: format!("Katalóg {id}"),
            povodny: None,
            rok: None,
            tmdb: None,
        };
        let setric =
            sp::PozadiaPreSetric::v_priecinku(karta.clone(), vec![titul("t1"), titul("t2"), titul("t3")]);
        let obrazky = (setric.zoznam)();
        assert_eq!(obrazky.len(), 3, "pribalený, vlastný zber a zo zberača – každý raz: {obrazky:?}");
        assert!(obrazky.iter().any(|(m, t)| *m == na_karte[1].subor && t.nazov == "Katalóg t3"));
        assert!(obrazky.iter().all(|(m, _)| m.ends_with(".jpg")));
        // 120 dní: pribalený aj skopírovaný preč, vlastný zber H483 a jeho stav nie
        assert_eq!(uprac(&karta, 1120), 2);
        assert!(karta.join(&zoznam[1].subor).exists() && karta.join(sp::SUBOR_STAVU).exists());
        let _ = std::fs::remove_dir_all(&koren);
    }
}
