//! **Kanál aktualizácií (H350) proti skutočnému GitHubu** (kontrola 25. 12. 2026) – cesta, akou krabička u používateľa
//! aj server zberača sťahujú súbory vydaní: `https://github.com/<vlastník>/<repozitár>/releases/download/<značka>/<súbor>`
//! → **302** na úložisko na inom hostiteľovi (iný certifikát, podpísaná adresa) → **200** s `Content-Length`;
//! chýbajúci súbor aj chýbajúce vydanie **404**. Nastavenie klienta je presne to, ktoré používa kanál
//! (`sklenik/klic/src/aktualizacia_pouzivatel.rs`) aj zberač: spojenie 15 s, nečinnosť 30 s, 3 presmerovania,
//! autority Mozilla.
//!
//! Len s priamym internetom – v CI úloha Internet: `cargo test -p orchidea-siet -- --ignored --nocapture`.
//!
//! Skúška zároveň **stráži rezervu limitov klienta** proti hlavičke presmerovania GitHubu (riadok
//! `Content-Security-Policy` mal 25. 12. 2026 4 204 B, limit riadku je 32 kB): veľkosti vypíše a zlyhá, keď najdlhší
//! riadok prejde polovicu limitu – včas, nie až keď krabičky prestanú vedieť stiahnuť aktualizáciu.

use orchidea_siet::http::{self, Nastavenie, Ramec, Url};
use orchidea_siet::x509::Overenie;
use std::time::Duration;

/// Verejné vydanie projektu, ktoré CI vydáva pri každom zelenom behu na `main` (R264).
const VYDANIE: &str = "https://github.com/tarzanislav/orchidea/releases/download/aktualizacia-klic";
const SUBOR: &str = "aktualizacia-klic-aarch64.tar.gz";

fn nastavenie(overenie: &Overenie, presmerovani: usize) -> Nastavenie<'_> {
    Nastavenie {
        cakanie: Duration::from_secs(15),
        necinnost: Duration::from_secs(30),
        presmerovani,
        overenie: Some(overenie),
    }
}

fn preloz(meno: &str) -> Result<Vec<std::net::IpAddr>, http::Chyba> {
    http::preloz_systemom(meno).map_err(http::Chyba::Spojenie)
}

#[test]
#[ignore = "verejný internet (GitHub) – v CI úloha Internet"]
fn github_subor_vydania_cez_presmerovanie() {
    let teraz = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let (overenie, _) = Overenie::mozilla(teraz);
    let adresa = format!("{VYDANIE}/{SUBOR}");
    // 1) github.com: 302 s podpísanou adresou úložiska na inom hostiteľovi
    let url = Url::rozober(&adresa).unwrap();
    let odp = http::ziadaj_raz(&url, &[], &mut preloz, &nastavenie(&overenie, 0)).unwrap();
    if odp.hlavicka.stav == 404 {
        // vydanie sa práve vymieňa (CI ho zmazalo a vytvára nové) – nie je to chyba sťahovania
        println!("KANAL_GITHUB vydanie zatiaľ nie je (404) – skúška preskočená");
        return;
    }
    assert_eq!(odp.hlavicka.stav, 302, "{:?}", odp.hlavicka);
    let kam = odp.hlavicka.pole("location").expect("presmerovanie bez Location");
    let ciel = url.spoj(kam).unwrap();
    let najdlhsi = odp.hlavicka.polia.iter().map(|(k, v)| k.len() + 2 + v.len()).max().unwrap_or(0);
    let spolu: usize = odp.hlavicka.polia.iter().map(|(k, v)| k.len() + v.len() + 4).sum();
    println!(
        "KANAL_GITHUB presmerovanie=302 ulozisko={} hlavicka: {} polí, {spolu} B, najdlhší riadok {najdlhsi} B, \
         Location {} B",
        ciel.hostitel,
        odp.hlavicka.polia.len(),
        kam.len()
    );
    assert!(ciel.zabezpecene && ciel.hostitel.ends_with(".githubusercontent.com"), "{}", ciel.hostitel);
    assert!(!url.rovnaky_povod(&ciel), "úložisko je iný hostiteľ ako github.com");
    assert!(
        najdlhsi < 16 * 1024,
        "najdlhší riadok hlavičky GitHubu má {najdlhsi} B – polovica limitu klienta (32 kB) je preč, treba ho zvýšiť"
    );
    assert!(
        odp.hlavicka.polia.len() < 64,
        "polí hlavičky {} – limit klienta je 128",
        odp.hlavicka.polia.len()
    );
    // 2) celé sťahovanie s presmerovaním: 200, Content-Length, celé telo (gzip)
    let t = std::time::Instant::now();
    let mut odp = http::stiahni_s(&adresa, &[], &mut preloz, nastavenie(&overenie, 3)).unwrap();
    assert_eq!(odp.hlavicka.stav, 200, "{:?}", odp.hlavicka);
    let dlzka: u64 = odp.hlavicka.pole("content-length").expect("Content-Length").parse().unwrap();
    assert_eq!(odp.telo.ramec(), Ramec::Dlzka(dlzka), "úložisko dáva dĺžku vopred");
    let telo = odp.telo.cele(256 << 20).unwrap();
    println!(
        "KANAL_GITHUB subor={SUBOR} {} B za {:.1} s z {}",
        telo.len(),
        t.elapsed().as_secs_f64(),
        odp.url.hostitel
    );
    assert_eq!(telo.len() as u64, dlzka);
    assert!(telo.starts_with(&[0x1f, 0x8b]), "súbor vydania je gzip");
    assert_ne!(odp.url.hostitel, "github.com");
    // 3) chýbajúci súbor a chýbajúce vydanie: 404 – krabička to číta ako „vydanie zatiaľ nie je“
    for adresa in [
        format!("{VYDANIE}/taky-subor-vo-vydani-nie-je.txt"),
        "https://github.com/tarzanislav/orchidea/releases/download/znacka-ktora-nie-je/stav-pouzivatel.txt"
            .into(),
    ] {
        let odp = http::stiahni_s(&adresa, &[], &mut preloz, nastavenie(&overenie, 3)).unwrap();
        println!("KANAL_GITHUB {adresa} stav={}", odp.hlavicka.stav);
        assert_eq!(odp.hlavicka.stav, 404, "{adresa}");
    }
}
