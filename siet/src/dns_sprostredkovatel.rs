//! Miestny sprostredkovateľ prekladu mien (DNS forwarder) s blokovaním domén – pre cudzie aplikácie v hybridnom
//! obraze (vlákno F, `claude/hybrid-s2.md`).
//!
//! Aplikácie v hybride sa pýtajú na `127.0.0.1:53` (`/etc/resolv.conf` pripraví správca systému (KLÍČ)).
//! Otázku na doménu zo zoznamu (hlásenia pádov a meraní výkonu – [`crate::dns::BLOKOVANE_HLASENIA`]) zodpovie
//! hneď „meno neexistuje“ (NXDOMAIN, RFC 1035 4.1.1) a **nič nepošle von**; ostatné otázky pošle bez zmeny serverom
//! z DHCP a odpoveď vráti klientovi (overí číslo otázky – RFC 5452). Vlastník 28. 11. 2026: „nech nikde neposiela
//! nič – ani pri havárii“.

use crate::dns;
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::time::Duration;

/// Čakanie na odpoveď horného servera.
const CAKANIE: Duration = Duration::from_secs(3);

/// Sprostredkovateľ na jednom sokete UDP.
#[derive(Debug)]
pub struct Sprostredkovatel {
    soket: UdpSocket,
    horne: Vec<SocketAddr>,
    zoznam: Vec<String>,
}

/// Čo sa stalo s jednou otázkou (pre záznam a skúšky).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Udalost {
    Zablokovane(String),
    Preposlane(String),
    BezOdpovede(String),
    ZlaOtazka,
}

impl Sprostredkovatel {
    /// Počúva na `adresa` (napr. `127.0.0.1:53`), pýta sa serverov `horne`, blokuje domény `zoznam`.
    pub fn novy(adresa: SocketAddr, horne: Vec<SocketAddr>, zoznam: &[&str]) -> io::Result<Sprostredkovatel> {
        Ok(Sprostredkovatel {
            soket: UdpSocket::bind(adresa)?,
            horne,
            zoznam: zoznam.iter().map(|d| d.to_string()).collect(),
        })
    }

    /// Skutočná adresa soketu (pri porte 0 ho pridelí systém – skúšky).
    pub fn adresa(&self) -> io::Result<SocketAddr> {
        self.soket.local_addr()
    }

    /// Spracuje jednu otázku (čaká na ňu bez obmedzenia).
    pub fn obsluz_jednu(&self) -> io::Result<Udalost> {
        let mut b = [0u8; 4096];
        let (n, klient) = self.soket.recv_from(&mut b)?;
        let otazka = &b[..n];
        let Ok((id, meno, _)) = dns::otazka_klienta(otazka) else { return Ok(Udalost::ZlaOtazka) };
        let zoznam: Vec<&str> = self.zoznam.iter().map(String::as_str).collect();
        if dns::blokovane(&meno, &zoznam) {
            if let Ok(o) = dns::odpoved_nxdomain(otazka) {
                self.soket.send_to(&o, klient)?;
            }
            return Ok(Udalost::Zablokovane(meno));
        }
        for h in &self.horne {
            let von = UdpSocket::bind(if h.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" })?;
            von.set_read_timeout(Some(CAKANIE))?;
            if von.send_to(otazka, h).is_err() {
                continue;
            }
            let mut o = [0u8; 4096];
            while let Ok((m, od)) = von.recv_from(&mut o) {
                // RFC 5452: len odpoveď od toho servera s tým istým číslom otázky
                if od == *h && m >= 12 && u16::from_be_bytes([o[0], o[1]]) == id && o[2] & 0x80 != 0 {
                    self.soket.send_to(&o[..m], klient)?;
                    return Ok(Udalost::Preposlane(meno));
                }
            }
        }
        Ok(Udalost::BezOdpovede(meno))
    }

    /// Obsluhuje otázky stále (vo vlastnom vlákne volajúceho); `zaznam` dostane každú zablokovanú doménu.
    pub fn obsluhuj(self, zaznam: impl Fn(&Udalost) + Send + 'static) -> ! {
        loop {
            match self.obsluz_jednu() {
                Ok(u @ Udalost::Zablokovane(_)) => zaznam(&u),
                Ok(_) => {}
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::dns::{BLOKOVANE_HLASENIA, Typ, blokovane, odpoved_nxdomain, otazka, otazka_klienta};

    #[test]
    fn zoznam_blokovanych_domen() {
        assert!(blokovane("o4511.ingest.de.sentry.io", BLOKOVANE_HLASENIA));
        assert!(blokovane("SENTRY.IO.", BLOKOVANE_HLASENIA));
        assert!(blokovane("browser.sentry-cdn.com", BLOKOVANE_HLASENIA));
        assert!(!blokovane("notsentry.io", BLOKOVANE_HLASENIA));
        assert!(!blokovane("sentry.io.example.com", BLOKOVANE_HLASENIA));
        assert!(!blokovane("example.com", BLOKOVANE_HLASENIA));
    }

    #[test]
    fn nxdomain_s_tou_istou_otazkou() {
        let q = otazka(0xBEEF, "o1.ingest.sentry.io", Typ::Aaaa, true).unwrap();
        assert_eq!(otazka_klienta(&q).unwrap(), (0xBEEF, "o1.ingest.sentry.io".into(), Typ::Aaaa as u16));
        let o = odpoved_nxdomain(&q).unwrap();
        assert_eq!(&o[..2], &[0xBE, 0xEF]);
        assert_eq!((o[2], o[3]), (0x81, 0x83), "QR, RD, RA, NXDOMAIN");
        assert_eq!(&o[4..12], &[0, 1, 0, 0, 0, 0, 0, 0], "jedna otázka, žiadne záznamy ani OPT");
        assert_eq!(&o[12..], &q[12..o.len()], "otázka bez zmeny");
        assert!(otazka_klienta(&o).is_err(), "odpoveď nie je otázka klienta");
        assert!(odpoved_nxdomain(&q[..10]).is_err());
    }

    /// Cez slučku: zablokovaná doména nejde von (horný server nič nedostane), ostatné sa prepošlú bez zmeny.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá sokety UDP")]
    fn preposlanie_a_blokovanie_cez_slucku() {
        let horny = UdpSocket::bind("127.0.0.1:0").unwrap();
        horny.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let horny_adresa = horny.local_addr().unwrap();
        let s =
            Sprostredkovatel::novy("127.0.0.1:0".parse().unwrap(), vec![horny_adresa], BLOKOVANE_HLASENIA)
                .unwrap();
        let adresa = s.adresa().unwrap();
        let klient = UdpSocket::bind("127.0.0.1:0").unwrap();
        klient.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut b = [0u8; 512];

        // zablokované: odpoveď hneď, horný server nič
        klient.send_to(&otazka(7, "o9.ingest.de.sentry.io", Typ::A, false).unwrap(), adresa).unwrap();
        assert_eq!(s.obsluz_jednu().unwrap(), Udalost::Zablokovane("o9.ingest.de.sentry.io".into()));
        assert!(klient.recv(&mut b).unwrap() >= 12);
        assert_eq!((b[0], b[1], b[3] & 0x0F), (0, 7, 3));
        horny.set_nonblocking(true).unwrap();
        assert!(horny.recv_from(&mut b).is_err(), "horný server nedostal nič");
        horny.set_nonblocking(false).unwrap();

        // preposlané: horný server odpovie, klient dostane presne to isté
        let q = otazka(8, "example.com", Typ::A, false).unwrap();
        klient.send_to(&q, adresa).unwrap();
        let vlakno = std::thread::spawn(move || {
            let mut b = [0u8; 512];
            let (n, od) = horny.recv_from(&mut b).unwrap();
            let mut o = b[..n].to_vec();
            o[2] |= 0x80;
            o.extend_from_slice(&[1, 2, 3]);
            horny.send_to(&o, od).unwrap();
            o
        });
        assert_eq!(s.obsluz_jednu().unwrap(), Udalost::Preposlane("example.com".into()));
        let ocakavane = vlakno.join().unwrap();
        let n = klient.recv(&mut b).unwrap();
        assert_eq!(&b[..n], &ocakavane[..]);
    }
}
