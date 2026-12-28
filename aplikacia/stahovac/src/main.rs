//! **orchidea** – ORCHIDEA pre Windows (H469, H486): klasická aplikácia Windows ovládaná myšou vo vzhľade krabičky
//! ORCHIDEA (Živá TV, filmy a seriály, archív, TV program), návrhom k stiahnutiu, sťahovaním a nastaveniami. Spustenie: dvojklik na `orchidea.exe` –
//! otvorí sa okno (bez čierneho okna konzoly). Prvé spustenie ukáže pridanie zdroja (Xtream Codes: server, meno,
//! heslo). Neskôr pribudne Kinovňa a LÝRA (komplexný prehrávač).
//!
//! Voľby (len pre skúšky, vlastník ich nepotrebuje): `--verzia` (verzia a koniec – skúška v CI), `--pomoc`,
//! `--snimka <súbor.png>` (prvá obrazovka do PNG bez okna – skúška v CI), `--konzola` (pôvodná konzolová verzia
//! sťahovača H468). Mimo Windows (vývoj) sa bez volieb spustí konzolová verzia.

// aplikácia s oknom – vo Windows bez okna konzoly
#![windows_subsystem = "windows"]

use orchidea_stahovac::StavUctu;
use orchidea_stahovac::hostitel::prostredie;
use orchidea_stahovac::katalog::Katalog;
use orchidea_stahovac::nastavenia::Nastavenia;
use orchidea_stahovac::riadenie::Riadenie;
use orchidea_stahovac::rozhranie::{
    Aplikacia, Koniec, Konzola, KonzolaSystemu, VykonavacSiete, text_aktivny, text_chyby, zadaj_ucet,
};
use orchidea_stahovac::system;
use orchidea_stahovac::ucet::{self, Ucet};
use std::path::Path;

const POMOC: &str = "ORCHIDEA pre Windows – IPTV (Xtream Codes), sťahovanie

Spusti bez volieb (dvojklik) – otvorí sa okno (klasická aplikácia Windows, H486).
Myš: klik vyberie, dvojklik otvorí, pravé tlačidlo = ponuka, koliesko roluje.
Klávesnica: Tab, šípky, Enter, Esc = späť, Ctrl+F = hľadať, F5 = obnoviť, F11 = celá obrazovka.
  --verzia            vypíše verziu
  --pomoc             tento text
  --snimka <s.png>    prvá obrazovka do súboru PNG (skúška)
  --samotest <s.png>  okno sa otvorí, klikne a píše samo, snímka do PNG (skúška)
  --konzola           konzolová verzia (skúška)

Súbory: %APPDATA%\\ORCHIDEA\\STAHOVAC (účet zašifrovaný, nastavenia, denník, zoznamy).
Sťahuje sa do priečinka Videá\\ORCHIDEA (vytvorí sa sám; zmeniť v Nastaveniach).
Na Linuxe (vývoj) sa heslo neukladá: ORCHIDEA_STAHOVAC_SERVER, _MENO, _HESLO.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--verzia") {
        println!("orchidea {} (H469)", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--pomoc" || a == "-h" || a == "--help") {
        println!("{POMOC}");
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--oprav") {
        std::process::exit(oprav(&args[i + 1..]));
    }
    if let Some(i) = args.iter().position(|a| a == "--snimka") {
        let Some(cesta) = args.get(i + 1) else {
            eprintln!("--snimka: chýba meno súboru PNG");
            std::process::exit(2);
        };
        std::process::exit(snimka(Path::new(cesta)));
    }
    if let Some(i) = args.iter().position(|a| a == "--samotest") {
        let Some(cesta) = args.get(i + 1) else {
            eprintln!("--samotest: chýba meno súboru PNG");
            std::process::exit(2);
        };
        std::process::exit(samotest(Path::new(cesta)));
    }
    if cfg!(windows) && !args.iter().any(|a| a == "--konzola") {
        std::process::exit(okno());
    }
    if cfg!(windows) {
        system::otvor_konzolu();
    }
    let kod = beh();
    if cfg!(windows) {
        // okno konzoly by sa hneď zavrelo – nech si človek prečíta posledné riadky
        println!();
        println!("Stlač Enter na zatvorenie okna.");
        let _ = system::citaj_riadok();
    }
    std::process::exit(kod);
}

/// `--oprav <súbor.mkv> …`: doplní starším súborom trvanie snímky (rýchle prepnutie zvuku vo VLC).
fn oprav(subory: &[String]) -> i32 {
    use lyra_stiahnutie::oprava::{VysledokOpravy, oprav_trvanie_snimky};
    let mut kod = i32::from(subory.is_empty());
    for s in subory {
        match oprav_trvanie_snimky(Path::new(s)) {
            Ok(VysledokOpravy::Opravene) => println!("Opravené."),
            Ok(VysledokOpravy::Netreba) => println!("Súbor je v poriadku, netreba nič meniť."),
            Err(e) => {
                println!("Nezmenené: {e}.");
                kod = 1;
            }
        }
    }
    kod
}

/// Okno (Windows).
fn okno() -> i32 {
    let Some(p) = prostredie() else { return 1 };
    #[cfg(windows)]
    return orchidea_stahovac::okno_win::spusti(p);
    #[cfg(not(windows))]
    {
        drop(p);
        1
    }
}

/// Samotest okna vo Windows (CI): skutočné okno, klik a písanie správami Windows, snímka do PNG.
fn samotest(cesta: &Path) -> i32 {
    let Some(p) = prostredie() else { return 1 };
    #[cfg(windows)]
    return orchidea_stahovac::okno_win::samotest(p, cesta);
    #[cfg(not(windows))]
    {
        drop(p);
        eprintln!("--samotest {}: len vo Windows", cesta.display());
        2
    }
}

/// Prvá obrazovka okna PC (bez okna) do PNG 1280 × 720 – skúška v CI (to isté kreslenie ako okno vo Windows).
fn snimka(cesta: &Path) -> i32 {
    let Some(p) = prostredie() else {
        eprintln!("Nepoznám priečinok aplikácie.");
        return 1;
    };
    let mut r = Riadenie::nova(p, std::sync::Arc::new(|| {}));
    r.zapni_pc(None);
    match r.pc_uloz_snimku(cesta, 1280.0, 720.0) {
        Ok(()) => {
            println!("snímka: {} ({})", cesta.display(), r.meno_obrazovky());
            0
        }
        Err(e) => {
            eprintln!("snímka sa nedá uložiť: {e}");
            1
        }
    }
}

/// Overí uložený účet; `Err(true)` = server účet odmietol (treba zadať nový).
fn over_ulozeny(k: &mut dyn Konzola, u: &Ucet, pamat: &Path, pasmo: i32) -> Result<Option<StavUctu>, bool> {
    k.pis("Overujem účet …");
    match Katalog::novy(u, pamat).over_ucet() {
        Ok(st) => {
            k.pis(&text_aktivny(&st, pasmo));
            Ok(Some(st))
        }
        Err(e @ lyra_iptv::Chyba::Prihlasenie(_)) => {
            k.pis(&text_chyby(&e));
            Err(true)
        }
        Err(e) => {
            k.pis(&text_chyby(&e));
            k.pis("Pokračujem – zoznamy, ktoré sú uložené z minula, sa dajú prezerať.");
            Ok(None)
        }
    }
}

fn beh() -> i32 {
    let Some(priecinok) = system::priecinok_aplikacie() else {
        eprintln!("Nepoznám priečinok pre nastavenia (chýba premenná APPDATA).");
        return 1;
    };
    let mut k = KonzolaSystemu;
    k.pis("══════════════════════════════════════════════");
    k.pis(&format!("  ORCHIDEA – sťahovač IPTV  (verzia {})", env!("CARGO_PKG_VERSION")));
    k.pis("══════════════════════════════════════════════");
    let pasmo = system::posun_miestneho_casu_min();
    let pamat = priecinok.join("pamat");
    let cesta_uctu = priecinok.join(ucet::SUBOR_UCTU);
    let mut nanovo = false;
    loop {
        let ulozeny = if nanovo {
            None
        } else if cfg!(windows) {
            match Ucet::nacitaj(&cesta_uctu) {
                Ok(u) => u,
                Err(e) => {
                    k.pis(&format!("Uložený účet sa nedá prečítať ({e}) – zadaj ho znova."));
                    None
                }
            }
        } else {
            Ucet::z_prostredia()
        };
        let (u, stav) = match ulozeny {
            Some(u) => match over_ulozeny(&mut k, &u, &pamat, pasmo) {
                Ok(st) => (u, st),
                Err(_) if !cfg!(windows) => return 1,
                Err(_) => {
                    nanovo = true;
                    continue;
                }
            },
            None if !cfg!(windows) => {
                k.pis("Na Linuxe sa heslo neukladá: nastav ORCHIDEA_STAHOVAC_SERVER, ORCHIDEA_STAHOVAC_MENO");
                k.pis("a ORCHIDEA_STAHOVAC_HESLO a spusti znova.");
                return 1;
            }
            None => {
                let mut over = |u: &Ucet| Katalog::novy(u, &pamat).over_ucet();
                let Some((u, st)) = zadaj_ucet(&mut k, &mut over, pasmo) else { return 0 };
                match u.uloz(&cesta_uctu) {
                    Ok(()) => k.pis("Účet je uložený (zašifrovaný len pre teba)."),
                    Err(e) => k.pis(&format!("Účet sa nepodarilo uložiť ({e}) – nabudúce ho zadáš znova.")),
                }
                (u, Some(st))
            }
        };
        if stav.as_ref().is_some_and(|s| s.obsadeny) {
            k.pis("Pozor: účet sa práve používa inde (napríklad na televízore). Kým tam prehrávanie beží,");
            k.pis("sťahovanie môže zlyhať – služba dovolí len jedno spojenie.");
        }
        let nastavenia = Nastavenia::nacitaj(&priecinok);
        let posun = stav.and_then(|s| s.posun_servera_min).unwrap_or(0);
        let mut vyk = VykonavacSiete::default();
        let mut konzola = KonzolaSystemu;
        let mut app = Aplikacia {
            k: &mut konzola,
            vyk: &mut vyk,
            katalog: Katalog::novy(&u, &pamat),
            nastavenia,
            priecinok: priecinok.clone(),
            hodiny: system::teraz,
            pasmo_min: pasmo,
            posun_servera_min: posun,
        };
        match app.hlavna_ponuka() {
            Koniec::Koniec => return 0,
            Koniec::ZmenaUctu if cfg!(windows) => nanovo = true,
            Koniec::ZmenaUctu => {
                k.pis("Na Linuxe sa účet mení premennými prostredia.");
                return 0;
            }
        }
    }
}
