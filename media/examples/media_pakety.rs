//! Výpis stôp a paketov kontajnera pre nezávislého rozhodcu v CI (`media/nastroje/over_media.py`).
//!
//! Použitie: `media_pakety <súbor> [--zivo]` – na stdout riadky v pevnom tvare (`--zivo`: súbor ide po
//! náhodných kúskoch 1 B … 64 KiB, pevné semienko, cez živý zdroj s oknom 256 KiB ako prúd zo siete – D5):
//! ```text
//! STOPA index=<i> cislo=<n> druh=<Video|Zvuk|Titulky|Ine> kodek=<meno>
//! PAKET stopa=<i> pts=<tiky|-> dts=<tiky|-> trvanie=<tiky|-> kluc=<0|1> velkost=<B> orezat=<vzoriek na konci> blok=<poloha v súbore> zaciatok=<prvé 4 B hex> md5=<32 hex>
//! TOK index=<i> paketov=<n> bajtov=<n> md5=<32 hex>          (MD5 všetkých údajov stopy za sebou)
//! VYSLEDOK paketov=<n>
//! ```
//! `blok` je poloha bloku v súbore – rámce jedného bloku (lacing) ju majú rovnakú. Časy sú v tikoch stopy (pri Matroske `TimestampScale`). Návratový kód 0 ok, 1 chyba čítania, 2 zlé argumenty.

use orchidea_hevc::odtlacok::Md5;
use orchidea_media::zivy::ZivyZdroj;
use orchidea_media::{Kontajner, Limity, SuborovyZdroj, kontajner, otvor};
use std::sync::Arc;

/// Živý prúd: celý súbor v pamäti, do zdroja po kúskoch podľa miesta v okne.
struct Zivo {
    z: Arc<ZivyZdroj>,
    d: Vec<u8>,
    odoslane: usize,
    lcg: u64,
}

impl Zivo {
    fn posli(&mut self) {
        self.lcg = self.lcg.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let k = (1 + ((self.lcg >> 33) % 65536) as usize).min(self.d.len() - self.odoslane);
        self.odoslane += self.z.pridaj(&self.d[self.odoslane..self.odoslane + k]);
        if self.odoslane == self.d.len() {
            self.z.ukonci();
        }
    }
}

fn chyba(e: impl std::fmt::Display) -> ! {
    println!("CHYBA {e}");
    std::process::exit(1);
}

fn main() {
    let Some(cesta) = std::env::args().nth(1) else {
        eprintln!("použitie: media_pakety <súbor> [--zivo]");
        std::process::exit(2);
    };
    let zivo = std::env::args().nth(2).as_deref() == Some("--zivo");
    let (mut m, mut prud): (Box<dyn Kontajner>, Option<Zivo>) = if zivo {
        let d = std::fs::read(&cesta).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(2);
        });
        let mut p = Zivo { z: ZivyZdroj::novy(256 << 10), d, odoslane: 0, lcg: 0x5eed };
        while p.odoslane < p.d.len() && p.z.volne() > 0 {
            p.posli();
        }
        let m = kontajner::otvor_zivy(p.z.clone(), Limity::default()).unwrap_or_else(|e| chyba(e));
        (m, Some(p))
    } else {
        let zdroj = SuborovyZdroj::otvor(&cesta).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(2);
        });
        (otvor(zdroj, Limity::default()).unwrap_or_else(|e| chyba(e)), None)
    };
    for (i, s) in m.stopy().iter().enumerate() {
        println!(
            "STOPA index={i} cislo={} druh={:?} kodek={}",
            s.cislo,
            s.druh,
            s.kodek.meno().replace(' ', "_")
        );
    }
    let cas = |t: Option<i64>| t.map_or("-".to_string(), |t| t.to_string());
    let mut n = 0u64;
    let mut toky: Vec<(Md5, u64, u64)> = (0..m.stopy().len()).map(|_| (Md5::novy(), 0, 0)).collect();
    loop {
        match m.dalsi_paket() {
            Ok(Some(p)) => {
                n += 1;
                let mut h = Md5::novy();
                h.pridaj(&p.data);
                if let Some(t) = toky.get_mut(p.stopa) {
                    t.0.pridaj(&p.data);
                    t.1 += 1;
                    t.2 += p.data.len() as u64;
                }
                let md5: String = h.vysledok().iter().map(|b| format!("{b:02x}")).collect();
                println!(
                    "PAKET stopa={} pts={} dts={} trvanie={} kluc={} velkost={} orezat={} orezat_zaciatok={} blok={} zaciatok={} md5={md5}",
                    p.stopa,
                    cas(p.pts),
                    cas(p.dts),
                    cas(p.trvanie),
                    p.klucovy as u8,
                    p.data.len(),
                    p.orezat_koniec,
                    p.orezat_zaciatok,
                    p.pozicia,
                    p.data.iter().take(4).map(|b| format!("{b:02x}")).collect::<String>()
                );
            }
            Ok(None) => match prud.as_mut() {
                Some(p) if m.caka_na_udaje() => {
                    if p.z.volne() == 0 {
                        chyba("živý prúd: okno plné, hoci čítačka čaká");
                    }
                    p.posli();
                }
                _ => break,
            },
            Err(e) => chyba(e),
        }
    }
    for (i, (h, pakety, bajty)) in toky.into_iter().enumerate() {
        let md5: String = h.vysledok().iter().map(|b| format!("{b:02x}")).collect();
        println!("TOK index={i} paketov={pakety} bajtov={bajty} md5={md5}");
    }
    println!("VYSLEDOK paketov={n}");
}
