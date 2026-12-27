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
//! **Zapojenie (H483 alebo A):** proces 1 – v `domov_zberaca::po_odpovedi_zberaca` podmienka
//! `je_cas(&pozadia_zo_zberaca::DALSIA) && pozadia_zo_zberaca::treba(Path::new(PRIECINOK_RUN))` a vo vlákne
//! `pozadia_zo_zberaca::vybav(&mut crate::zber::poziadaj, crate::zber::identita_spravy(), Path::new(PRIECINOK_RUN))`
//! (výsledok ako ostatné `Otazka`); proces TV – vo vlákne šetriča Filmy (H483) raz za minútu `Klient::krok` a raz za
//! deň [`uprac`].

// zapojí H483 alebo A (rozhranie hore) – dovtedy časť rozhrania (proces 1, /run) nevolá nik ani v skúškach
#![allow(dead_code)]

use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sklenik_korene::pozadia_tmdb as kp;
use sklenik_korene::zber::Sprava;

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
/// najprv), len existujúce a nie staršie ako 120 dní.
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
    /// **Jeden krok:** odpoveď na čakajúcu žiadosť (index alebo obrázok do `dir`), potom nová žiadosť – len keď
    /// `smie`. `moje` = id položiek S3 knižnice krabičky. Vráti riadok do denníka (len počty) pri novom indexe alebo
    /// chybe zápisu.
    pub fn krok(
        &mut self,
        run: &Path,
        dir: &Path,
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
                    riadok = self.odpoved(c, &d, dir, teraz, dnes);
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
        } else if self.obrazok_az.is_none_or(|t| teraz >= t) {
            let zoznam = kp::citaj_zoznam(dir);
            let mam: HashSet<&str> = zoznam.iter().map(|z| z.subor.as_str()).collect();
            let plne = bajtov(&zoznam) + kp::NAJVIAC_BAJTOV_OBRAZKA as u64 > NAJVIAC_BAJTOV;
            let p = (!plne)
                .then(|| {
                    kp::dalsi_na_kopirovanie(&self.index, moje, &|p| mam.contains(p.subor.as_str()), dnes)
                })
                .flatten()
                .cloned();
            p.map(|p| (Caka::Obrazok(p.clone()), kp::Ziadost::Obrazok { subor: p.subor }))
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

    fn odpoved(&mut self, c: Caka, d: &[u8], dir: &Path, teraz: Instant, dnes: u32) -> Option<String> {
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
                match uloz(dir, &p, &data, dnes) {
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
        assert_eq!(k.krok(&run, &karta, &moje, t0, 1010, false), None);
        assert!(!treba(&run));
        let kolo =
            |k: &mut Klient, t: Instant, poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>| {
                let r = k.krok(&run, &karta, &moje, t, 1010, true);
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
        k2.krok(&run2, &karta, &moje, s(0), 1010, true);
        assert!(treba(&run2));
        k2.krok(&run2, &karta, &moje, s(181), 1010, true);
        assert!(!treba(&run2), "žiadosť preč");
        k2.krok(&run2, &karta, &moje, s(300), 1010, true);
        assert!(!treba(&run2), "15 min nič");
        // starý zberač
        let mut stary = |_s: Sprava| Err::<Vec<u8>, String>(sklenik_korene::zber::BEZ_ZNACKY.to_string());
        let mut k3 = Klient::default();
        let run3 = koren.join("run3");
        k3.krok(&run3, &karta, &moje, s(0), 1010, true);
        let (_, r) = vybav(&mut stary, Sprava::nova(), &run3);
        assert!(r.unwrap().contains("starší zberač"));
        k3.krok(&run3, &karta, &moje, s(1), 1010, true);
        k3.krok(&run3, &karta, &moje, s(30), 1010, true);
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
}
