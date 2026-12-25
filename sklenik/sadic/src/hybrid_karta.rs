//! „Pripraviť hybrid“ – súkromné doplnky a `HYBRID.TXT` na kartu ORCHIDEA jedným kliknutím (vlastník 30. 11. 2026
//! 17:38: „všetko sa dá automatizovať … na jeden dva kliky, nech sa to všetko samo vytvorí, skopíruje“; 17:39 „cez
//! zapisovač“).
//!
//! Karta je vo Windows pripojená ako dva disky: **prvý oddiel** (súbory štartu, `SKLENIK.TXT`) a **druhý oddiel
//! ORCHIDEA** s `HYBRID/debian13-arm64.sqfs` (zapísaný zo ZIP-u karty s hybridom, R278). Zapisovač:
//! 1. vezme balíky `.deb` z priečinka `DOPLNKY` vedľa seba (vlastník ich tam skopíruje raz; priečinok sa
//!    nesynchronizuje a nikdy nejde na GitHub – súkromné aplikácie, R416/R419),
//! 2. skopíruje chýbajúce alebo zmenené do `HYBRID/doplnky/` na druhom oddiele,
//! 3. na prvý oddiel zapíše `HYBRID.TXT` s `program=doplnok` (R421 – program sa vezme zo súboru `.desktop` doplnku,
//!    cesta sa nikam nepíše); pri viacerých balíkoch spustí najnovší (`doplnok=` začiatok mena balíka).
//!
//! Mená balíkov sa nevypisujú (ani v okne) – len počet a veľkosť.

use std::path::{Path, PathBuf};

/// Súbor obrazu hybridu na druhom oddiele (znak, že je to druhý oddiel karty s hybridom).
const OBRAZ_HYBRIDU: &str = "HYBRID/debian13-arm64.sqfs";
/// Súbor nastavenia ORCHIDEA OS na prvom oddiele.
const NASTAVENIE: &str = "SKLENIK.TXT";
/// Priečinok so súkromnými doplnkami vedľa Zapisovača.
pub const DOPLNKY: &str = "DOPLNKY";

/// Výsledok prípravy pre okno.
#[derive(Debug, PartialEq)]
pub struct Pripravene {
    pub balikov: usize,
    pub skopirovanych: usize,
    pub bajtov: u64,
    pub prvy_oddiel: PathBuf,
    pub druhy_oddiel: PathBuf,
}

/// Začiatok mena balíka Debianu (`meno_verzia_arch.deb` → `meno`).
fn meno_balika(subor: &Path) -> String {
    let s = subor.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    s.split('_').next().unwrap_or(&s).to_string()
}

/// Pripraví hybrid na karte: `korene` = pripojené disky (vo Windows „E:\“ …), `doplnky` = priečinok s balíkmi.
pub fn priprav(korene: &[PathBuf], doplnky: &Path) -> Result<Pripravene, String> {
    let druhe: Vec<&PathBuf> = korene.iter().filter(|k| k.join(OBRAZ_HYBRIDU).is_file()).collect();
    let prve: Vec<&PathBuf> =
        korene.iter().filter(|k| k.join(NASTAVENIE).is_file() && !k.join(OBRAZ_HYBRIDU).is_file()).collect();
    let prvy = match prve.as_slice() {
        [p] => (*p).clone(),
        [] => return Err("Nenašiel som kartu ORCHIDEA – vlož kartu do čítačky a skús znova.".into()),
        _ => {
            return Err(
                "Pripojených je viac kariet ORCHIDEA – nechaj v počítači len jednu a skús znova.".into()
            );
        }
    };
    let druhy = match druhe.as_slice() {
        [d] => (*d).clone(),
        [] => {
            return Err("Na karte nie je hybridný obraz. Najprv kartu zapíš ZIP-om „orchidea-obraz-hybrid“ \
                        (tlačidlo Zapísať), potom klikni na Pripraviť hybrid."
                .into());
        }
        _ => {
            return Err(
                "Pripojených je viac kariet s hybridom – nechaj v počítači len jednu a skús znova.".into()
            );
        }
    };
    let mut baliky: Vec<(std::time::SystemTime, PathBuf, u64)> = std::fs::read_dir(doplnky)
        .map_err(|_| chyba_doplnkov(doplnky))?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("deb")))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (m.modified().unwrap_or(std::time::UNIX_EPOCH), e.path(), m.len()))
        })
        .collect();
    if baliky.is_empty() {
        return Err(chyba_doplnkov(doplnky));
    }
    baliky.sort();
    let ciel = druhy.join("HYBRID").join("doplnky");
    std::fs::create_dir_all(&ciel)
        .map_err(|e| format!("Na karte sa nedá vytvoriť priečinok doplnkov: {e}"))?;
    let (mut skopirovanych, mut bajtov) = (0, 0);
    for (_, p, dlzka) in &baliky {
        let meno = p.file_name().ok_or("zlé meno balíka")?;
        let c = ciel.join(meno);
        bajtov += dlzka;
        if std::fs::metadata(&c).is_ok_and(|m| m.len() == *dlzka) {
            continue;
        }
        std::fs::copy(p, &c).map_err(|e| format!("Kopírovanie doplnku na kartu zlyhalo: {e}"))?;
        dopis_na_disk(&c).map_err(|e| format!("Zápis na kartu: {e}"))?;
        skopirovanych += 1;
    }
    let mut t = String::from(
        "# ORCHIDEA – hybrid: spustí súkromný doplnok (Zapisovač, Pripraviť hybrid). Vypnutie: zmazať tento súbor.\n\
         program=doplnok\n",
    );
    if baliky.len() > 1
        && let Some((_, najnovsi, _)) = baliky.last()
    {
        t += &format!("doplnok={}\n", meno_balika(najnovsi));
    }
    let subor = prvy.join("HYBRID.TXT");
    std::fs::write(&subor, t)
        .and_then(|()| dopis_na_disk(&subor))
        .map_err(|e| format!("HYBRID.TXT sa nedá zapísať na kartu: {e}"))?;
    Ok(Pripravene { balikov: baliky.len(), skopirovanych, bajtov, prvy_oddiel: prvy, druhy_oddiel: druhy })
}

/// Dopíše súbor z vyrovnávacej pamäte systému na kartu. Vo Windows `FlushFileBuffers` potrebuje rúčku s právom
/// zápisu – rúčka len na čítanie (`File::open`) vráti „Access is denied“ (zmerané v CI Windows, 30. 11., 658a4f1).
fn dopis_na_disk(subor: &Path) -> std::io::Result<()> {
    std::fs::OpenOptions::new().write(true).open(subor)?.sync_all()
}

fn chyba_doplnkov(doplnky: &Path) -> String {
    format!(
        "V priečinku doplnkov nie je žiadny balík .deb.\n\nSkopíruj doň raz inštalačný balík súkromnej aplikácie \
         pre arm64 (súbor .deb) a klikni znova:\n{}",
        doplnky.display()
    )
}

/// Text pre okno po úspechu.
pub fn popis(p: &Pripravene) -> String {
    format!(
        "Hotovo – karta je pripravená na hybrid: {} {} ({} MB{}), spustí sa doplnok. Kartu bezpečne vyber \
         (Vysunúť) a vlož do krabičky; aplikácia sa spustí asi 8 minút po zapnutí.",
        p.balikov,
        if p.balikov == 1 { "súkromný doplnok" } else { "súkromné doplnky" },
        p.bajtov.div_ceil(1 << 20),
        if p.skopirovanych == p.balikov { String::new() } else { format!(", nových {}", p.skopirovanych) }
    )
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-hybrid-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn pripravi_doplnky_a_hybrid_txt() {
        let z = docasny("karta");
        let (p1, p2, ine, dop) = (z.join("E"), z.join("F"), z.join("C"), z.join("DOPLNKY"));
        for d in [&p1, &p2, &ine, &dop] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(p1.join("SKLENIK.TXT"), "meno=x\n").unwrap();
        std::fs::create_dir_all(p2.join("HYBRID")).unwrap();
        std::fs::write(p2.join(OBRAZ_HYBRIDU), "sqfs").unwrap();
        let korene = vec![ine.clone(), p1.clone(), p2.clone()];
        // bez balíka – návod s priečinkom
        assert!(priprav(&korene, &dop).unwrap_err().contains("balík .deb"));
        std::fs::write(dop.join("aplikacia_1.0_arm64.deb"), vec![7u8; 3000]).unwrap();
        let v = priprav(&korene, &dop).unwrap();
        assert_eq!((v.balikov, v.skopirovanych, v.bajtov), (1, 1, 3000));
        assert_eq!(
            std::fs::read(p2.join("HYBRID/doplnky/aplikacia_1.0_arm64.deb")).unwrap(),
            vec![7u8; 3000]
        );
        let h = std::fs::read_to_string(p1.join("HYBRID.TXT")).unwrap();
        assert!(h.contains("\nprogram=doplnok\n") && !h.contains("doplnok="));
        // druhý raz nič nové; druhý balík → spustí najnovší
        assert_eq!(priprav(&korene, &dop).unwrap().skopirovanych, 0);
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(dop.join("druha-apka_2.1_arm64.deb"), b"x").unwrap();
        let v = priprav(&korene, &dop).unwrap();
        assert_eq!((v.balikov, v.skopirovanych), (2, 1));
        assert!(std::fs::read_to_string(p1.join("HYBRID.TXT")).unwrap().contains("doplnok=druha-apka\n"));
        assert!(popis(&v).starts_with("Hotovo – karta je pripravená na hybrid: 2 súkromné doplnky"));
        let _ = std::fs::remove_dir_all(&z);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn chyby_karty() {
        let z = docasny("chyby");
        let (p1, dop) = (z.join("E"), z.join("DOPLNKY"));
        std::fs::create_dir_all(&p1).unwrap();
        std::fs::create_dir_all(&dop).unwrap();
        assert!(priprav(&[z.join("X")], &dop).unwrap_err().starts_with("Nenašiel som kartu"));
        std::fs::write(p1.join("SKLENIK.TXT"), "").unwrap();
        assert!(priprav(std::slice::from_ref(&p1), &dop).unwrap_err().contains("nie je hybridný obraz"));
        let _ = std::fs::remove_dir_all(&z);
    }
}
