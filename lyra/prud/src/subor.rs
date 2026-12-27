//! **H424 – miestny súbor v prehrávači S3** (LÝRA – Moje médiá: video a hudba z USB zariadenia, karty alebo z pamäte
//! krabičky). Úloha prehrávača ([`crate::UlohaS3`]) nesie namiesto adresy servera adresu `subor:<cesta>` – cesta je
//! zakódovaná ako v odkaze (RFC 3986 §2.1), takže prejde riadkom `S3_ADRESA` aj s medzerami a diakritikou.
//! Prehrávač tak súbor hrá s tým istým panelom, pretáčaním, voľbou zvuku a titulkov ako film zo siete; sieť sa
//! neotvára.
//!
//! Kontajner sa otvára vo vlákne ako zo siete ([`crate::Otvaranie`]) – čítanie z pomalého USB kľúča nikdy nezastaví
//! slučku prehrávača. Zvuková stopa sa vyberie podľa poradia jazykov krabičky ([`crate::volba_zvuku::obal_bez_planu`]).
//!
//! Súkromie: cesta ani meno súboru sa nikde nevypíšu – chyba otvorenia hovorí len druh chyby.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::Limity;
use orchidea_media::kontajner::{self, Kontajner};
use orchidea_media::zdroj::SuborovyZdroj;

use crate::vlakno::{Otvaranie, VolbyVlakna};
use crate::volba_zvuku::VolbaZvuku;

/// Predpona adresy miestneho súboru v úlohe prehrávača.
pub const PREDPONA: &str = "subor:";

/// Adresa úlohy pre miestny súbor `cesta` (absolútna cesta v UTF-8; iná = `None`).
pub fn adresa_suboru(cesta: &Path) -> Option<String> {
    let t = cesta.to_str()?;
    (cesta.is_absolute() && !t.chars().any(char::is_control))
        .then(|| format!("{PREDPONA}{}", orchidea_media::odkaz::zakoduj(t)))
}

/// Cesta z adresy `subor:<cesta>`; iná adresa (sieť) alebo neabsolútna cesta = `None`.
pub fn cesta_z_adresy(adresa: &str) -> Option<PathBuf> {
    let t = adresa.trim().strip_prefix(PREDPONA)?;
    let cesta = String::from_utf8(crate::s3::odkoduj_bajty(t)).ok()?;
    let p = PathBuf::from(cesta);
    p.is_absolute().then_some(p)
}

/// Prípona súboru (malými písmenami, 1 až 8 písmen a číslic) – do riadka denníka o zdroji.
pub(crate) fn pripona(cesta: &Path) -> Option<String> {
    let p = cesta.extension()?.to_str()?;
    ((1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| p.to_ascii_lowercase())
}

/// Spustí otváranie miestneho súboru vo vlákne. `kontajner` dostane meno rozpoznaného kontajnera (hlásenie
/// pomalého otvárania); `volba` = voľba zvukovej stopy (poradie jazykov krabičky).
pub(crate) fn otvor(
    cesta: PathBuf,
    volby: VolbyVlakna,
    volba: Option<Arc<VolbaZvuku>>,
    kontajner: Arc<std::sync::OnceLock<&'static str>>,
) -> Vysledok<Otvaranie> {
    Otvaranie::spusti(
        move || {
            // chyba bez cesty a mena súboru (súkromie) – len druh chyby systému
            let zdroj = SuborovyZdroj::otvor(&cesta)
                .map_err(|_| Chyba::VstupVystup("miestny súbor sa nedá otvoriť".into()))?;
            let mut d = [0u8; 1024];
            if let Ok(n) = orchidea_media::ZdrojBajtov::citaj_na(&zdroj, 0, &mut d) {
                let _ = kontajner.set(kontajner::rozpoznaj(&d[..n]).map_or("?", |f| f.meno()));
            }
            let k: Box<dyn Kontajner> = kontajner::otvor(zdroj, Limity::default())?;
            Ok(match &volba {
                Some(v) => crate::volba_zvuku::obal_bez_planu(k, v),
                None => k,
            })
        },
        volby,
    )
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Úplná cesta platná na každom systéme (na Windows s písmenom jednotky) – súbor nemusí byť; bez dočasného
    /// priečinka systému (WASI ho nemá).
    fn uplna(meno: &str) -> PathBuf {
        let koren = if cfg!(windows) { r"C:\lyra" } else { "/run/lyra" };
        Path::new(koren).join("sda1").join("Dovolenka 2026").join(meno)
    }

    #[test]
    fn adresa_tam_a_spat() {
        let p = uplna("Škôlka – besiedka (1).mkv");
        let p = p.as_path();
        let a = adresa_suboru(p).expect("adresa");
        // oddeľovače priečinkov, medzery aj diakritika sú zakódované – adresa je jedno slovo riadku úlohy
        assert!(a.starts_with("subor:") && !a.contains(' ') && !a[6..].contains(['/', '\\']), "{a}");
        assert!(a.is_ascii(), "{a}");
        assert_eq!(cesta_z_adresy(&a).as_deref(), Some(p));
        assert_eq!(cesta_z_adresy(&format!("  {a}\n")).as_deref(), Some(p), "medzery okolo riadku");
        // sieť, relatívna cesta a riadiace znaky nie sú miestny súbor
        assert_eq!(cesta_z_adresy("http://server/film.mkv"), None);
        assert_eq!(cesta_z_adresy("subor:relativna%2Fcesta.mkv"), None);
        assert_eq!(adresa_suboru(Path::new("relativna/cesta.mkv")), None);
        assert_eq!(adresa_suboru(Path::new("/a/b\nc.mkv")), None);
        assert_eq!(pripona(p).as_deref(), Some("mkv"));
        assert_eq!(pripona(Path::new("/a/b")), None);
    }

    /// Úloha s adresou `subor:` prejde zápisom a čítaním úlohy prehrávača bez zmeny (riadok `S3_ADRESA`).
    #[test]
    fn uloha_s_miestnym_suborom_tam_a_spat() {
        let p = uplna("Rodinná kronika 1998.mp4");
        let p = p.as_path();
        let u = crate::UlohaS3 {
            adresa: adresa_suboru(p).unwrap(),
            hls: false,
            dlzka_ms: Some(5_400_000),
            pokracovat_ms: Some(120_000),
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: crate::PopisUlohy { nazov: Some("Rodinná kronika 1998".into()), ..Default::default() },
            velkost_titulkov: 1,
            inteligentne_titulky: true,
            dalsi_automaticky: true,
            pozeras_este: false,
            predosly_diel: false,
            adresa_suboru: None,
            bez_servera: true,
            vyber: crate::VyberBezServera::default(),
        };
        let mut v = Vec::new();
        u.zapis(&mut v).unwrap();
        let spat = crate::UlohaS3::citaj(&mut std::io::Cursor::new(v)).unwrap();
        assert_eq!(spat, u);
        assert_eq!(cesta_z_adresy(&spat.adresa).as_deref(), Some(p));
        // výpis úlohy cestu neukáže
        let d = format!("{u:?}");
        assert!(!d.contains("kronika") && !d.contains("sda1") && !d.contains("Dovolenka"), "{d}");
    }

    /// Rámec ADTS (AAC LC, 48 kHz, stereo) dĺžky `n` (ISO/IEC 13818-7 §6.2) – stačí na rozpoznanie kontajnera.
    fn ramec_adts(n: usize) -> Vec<u8> {
        let mut r =
            vec![0xFF, 0xF1, 0x4C, 0x80 | (n >> 11) as u8, (n >> 3) as u8, ((n & 7) << 5) as u8 | 0x1F, 0xFC];
        r.resize(n, 0);
        r
    }

    /// Miestny súbor sa otvorí vo vlákne ako kontajner (medzery a diakritika v mene); súbor, ktorý nie je, dá
    /// chybu bez cesty.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn otvorenie_miestneho_suboru() {
        use orchidea_media::DruhStopy;
        let d = std::env::temp_dir().join(format!("lyra-prud-subor-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let je = d.join("Tichá noc (1).aac");
        std::fs::write(&je, (0..40).flat_map(|_| ramec_adts(200)).collect::<Vec<u8>>()).unwrap();
        // otvorenie cez plán úlohy; výsledok vlákna (čaká sa naň ako v slučke prehrávača)
        let otvor = |cesta: &Path| {
            let u = crate::s3::skusobna_uloha_suboru(cesta);
            let mut o =
                crate::otvor_ulohu(&u, None, VolbyVlakna::default(), crate::VolbyHls::default()).unwrap();
            assert!(!o.hls);
            let od = std::time::Instant::now();
            let vysledok = loop {
                if let Some(r) = o.otvaranie.hotove() {
                    break r;
                }
                assert!(od.elapsed() < std::time::Duration::from_secs(60), "otváranie neskončilo");
                std::thread::sleep(std::time::Duration::from_millis(5));
            };
            assert!(o.riadok_zdroja().is_none(), "miestny súbor nemá odpoveď servera");
            vysledok
        };
        let k = otvor(&je).expect("súbor sa otvorí");
        assert_eq!(k.stopy().iter().filter(|s| s.druh == DruhStopy::Zvuk).count(), 1);
        drop(k);
        let chyba = otvor(&d.join("nie je.mkv")).err().map(|e| e.to_string()).expect("súbor nie je – chyba");
        assert!(!chyba.contains("nie je.mkv") && !chyba.contains("lyra-prud-subor"), "{chyba}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
