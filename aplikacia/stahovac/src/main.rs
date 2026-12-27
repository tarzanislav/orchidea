//! **orchidea-stahovac** – sťahovač IPTV pre Windows (H468), konzolová verzia. Spustenie: dvojklik na
//! `orchidea-stahovac.exe`. Prvé spustenie sa opýta na účet (adresa servera, meno, heslo), potom hlavná ponuka.
//!
//! Voľby: `--verzia` (verzia a koniec – skúška v CI), `--pomoc`.

use orchidea_stahovac::StavUctu;
use orchidea_stahovac::katalog::Katalog;
use orchidea_stahovac::nastavenia::Nastavenia;
use orchidea_stahovac::rozhranie::{
    Aplikacia, Koniec, Konzola, KonzolaSystemu, VykonavacSiete, text_aktivny, text_chyby, zadaj_ucet,
};
use orchidea_stahovac::system;
use orchidea_stahovac::ucet::{self, Ucet};
use std::path::Path;

const POMOC: &str = "ORCHIDEA – sťahovač IPTV (Xtream Codes) pre Windows

Spusti bez volieb (dvojklik). Ovládanie: číslo a Enter.
  --verzia   vypíše verziu
  --pomoc    tento text

Súbory: %APPDATA%\\ORCHIDEA\\STAHOVAC (účet zašifrovaný, nastavenia, denník, zoznamy).
Sťahuje sa do %USERPROFILE%\\Videos\\ORCHIDEA (dá sa zmeniť v Nastaveniach).
Na Linuxe (vývoj) sa heslo neukladá: ORCHIDEA_STAHOVAC_SERVER, _MENO, _HESLO.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--verzia") {
        println!("orchidea-stahovac {} (H468)", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--pomoc" || a == "-h" || a == "--help") {
        println!("{POMOC}");
        return;
    }
    let kod = beh();
    if cfg!(windows) {
        // okno konzoly po dvojkliku by sa hneď zavrelo – nech si človek prečíta posledné riadky
        println!();
        println!("Stlač Enter na zatvorenie okna.");
        let _ = system::citaj_riadok();
    }
    std::process::exit(kod);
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
