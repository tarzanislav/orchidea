//! **H429 – relácia „Poslať fotky, hudbu a videá z telefónu alebo PC“** (Nastavenia → Šetrič Album → Súkromné
//! fotky → druhý úkon). Server prenosu ([`crate::prenos_z_telefonu::spusti`]) beží **len kým je okno otvorené**;
//! kód 10 min od poslednej činnosti. Pri otvorení sa karta pripraví (`albumy::priprav` – systémové priečinky,
//! vyčistenie nedokončených prenosov a koša). Do denníka len stav a súčty (počty, bajty) – nikdy adresa IP, kód ani
//! mená súborov. Obrazovka C `orchidea_tv::fotky_z_telefonu`.

use super::{
    KoniecSetrica, KrokObrazu, Obrazovka, SpravaApi, StavObrazu, Vstup, kluce_vstupu, nt, prijmi, prijmi_do,
    setric_nad_relaciou, zhasni_relaciu,
};
use crate::prenos_z_telefonu::{self as pz, UdalostPrenosu as U};
use orchidea_tv::Kluc;
use orchidea_tv::fotky_z_telefonu::{ObrazovkaFotiek, PrikazFotiek, StavFotiek, UdalostFotiek};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_vzhlad::miery::StupnicaTv;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Spustí server; `None` = bez siete alebo karty (obrazovka dostane stav).
fn spusti(
    s: &mut ObrazovkaFotiek,
    odosli: &mpsc::Sender<Vstup>,
    meno: &str,
    jazyk: orchidea_tv::texty::Jazyk,
) -> Option<(pz::ServerPrenosu, Instant)> {
    let ip = nt::stav_siete(Path::new("/"), None).rozhranie.and_then(|r| nt::adresa_ipv4(&r));
    let kod = crate::api_tokeny::Kod::novy(crate::api_tokeny::PLATNOST_KODU);
    let (Some(ip), Ok(kod)) = (ip, kod) else {
        println!("TV prenos: krabička nemá adresu v domácej sieti – stránka sa nespustila");
        s.udalost(UdalostFotiek::Stav(StavFotiek::BezSiete));
        return None;
    };
    // karta: systémové priečinky a vyčistenie po výpadku (len 2. oddiel spúšťacieho disku – nikdy eMMC)
    let Some(karta) = crate::pocasie_domova::karta() else {
        println!("TV prenos: karta nejde");
        s.udalost(UdalostFotiek::Stav(StavFotiek::BezKarty));
        return None;
    };
    match karta.0.otvor_na_datovom("").and_then(|o| crate::albumy::priprav(o.priecinok())) {
        Ok(n) if n > 0 => println!("TV prenos: vyčistené nedokončené položky ({n})"),
        Ok(_) => {}
        Err(e) => {
            println!("TV prenos: karta sa nedá otvoriť na zápis ({:?})", e.kind());
            s.udalost(UdalostFotiek::Stav(StavFotiek::BezKarty));
            return None;
        }
    }
    let tx = odosli.clone();
    let ns = pz::NastaveniePrenosu::prevadzka(meno.to_string(), jazyk, std::net::IpAddr::V4(ip));
    let posli = Box::new(move |u| {
        let _ = tx.send(Vstup::Api(SpravaApi::Prenos(u)));
    });
    match pz::spusti(ns, kod.clone(), Box::new(pz::KartaPrenosu(karta.0)), posli) {
        Ok(srv) => {
            println!(
                "TV prenos: stránka v domácej sieti beží (port {}) – kód platí {} min od poslednej činnosti",
                srv.port(),
                crate::api_tokeny::PLATNOST_KODU.as_secs() / 60
            );
            s.udalost(UdalostFotiek::Kod {
                adresa: crate::api_tokeny::adresa_na_obrazovku(ip, srv.port()),
                kod: kod.na_obrazovku(),
                minut: kod.zostava_min(Instant::now()),
            });
            Some((srv, Instant::now() + kod.zostava(Instant::now())))
        }
        Err(e) => {
            println!("TV prenos: stránka v domácej sieti sa nespustila ({:?})", e.kind());
            s.udalost(UdalostFotiek::Stav(StavFotiek::BezSiete));
            None
        }
    }
}

/// Celé minúty do `koniec` (nahor).
fn minut(koniec: Instant) -> u32 {
    koniec.saturating_duration_since(Instant::now()).as_secs().div_ceil(60) as u32
}

/// **H477:** čo sa z telefónu robí – prenos súborov (H429) alebo Nahlásiť problém (`nahlasit.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ZTelefonu {
    Fotky,
    Problem,
}

/// **H477:** relácia podľa druhu (jedno miesto volania v `beh`). Vráti `true`, keď správca systému zavrel vstup.
pub(super) fn relacia(
    druh: ZTelefonu,
    o: &mut Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    v: &Vzhlad,
    ine: &mut Vec<Vstup>,
) -> bool {
    match druh {
        ZTelefonu::Fotky => relacia_prenosu(o, st, vstup, odosli, v, ine),
        ZTelefonu::Problem => super::nahlasit::relacia_problemu(o, st, vstup, odosli, v, ine),
    }
}

/// **Relácia prenosu.** Vráti `true`, keď správca systému zavrel vstup.
pub(super) fn relacia_prenosu(
    o: &mut Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    v: &Vzhlad,
    ine: &mut Vec<Vstup>,
) -> bool {
    o.meno = "Prenos z telefónu alebo PC";
    let mut s = ObrazovkaFotiek::nova(st);
    let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
    let meno = nt::krabicka(&model);
    let jazyk = v.jazyk;
    let mut server = spusti(&mut s, odosli, &meno, jazyk);
    o.prenes(&s.kresli(v, o.mierka));
    let meno_okna = o.meno;
    loop {
        // budenie len pri zmene minúty odpočtu alebo konci platnosti (chladný systém)
        let cakaj = server.as_ref().map_or(Duration::from_secs(3600), |(_, k)| {
            let z = k.saturating_duration_since(Instant::now());
            let do_minuty = Duration::from_millis((z.as_millis() % 60_000) as u64);
            if do_minuty.is_zero() { z.min(Duration::from_secs(60)) } else { do_minuty }
        });
        let prijate = if o.obraz() == StavObrazu::Zapnuty {
            prijmi_do(vstup, cakaj.max(Duration::from_millis(20)))
        } else {
            prijmi(vstup).map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        match o.krok_obrazu(&prijate) {
            KrokObrazu::Spracuj => {}
            KrokObrazu::Nic => continue,
            KrokObrazu::Prebud => {
                o.prenes(&s.kresli(v, o.mierka));
                o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                continue;
            }
            KrokObrazu::Setric => {
                match setric_nad_relaciou(o, st, v, vstup, "Prenos", false) {
                    KoniecSetrica::Prebud { klaves } => {
                        o.meno = meno_okna;
                        o.prenes(&s.kresli(v, o.mierka));
                        o.zapni(klaves);
                    }
                    KoniecSetrica::Zhasnuty => {}
                    KoniecSetrica::KoniecVstupu => return true,
                }
                continue;
            }
            KrokObrazu::Zhasni(z) => {
                zhasni_relaciu(o, z, "Prenos");
                continue;
            }
        }
        let odozva = match prijate {
            Err(mpsc::RecvTimeoutError::Timeout) => match &server {
                Some((_, k)) if Instant::now() >= *k => {
                    server = None;
                    println!("TV prenos: kód vypršal – stránka v domácej sieti vypnutá");
                    s.udalost(UdalostFotiek::Stav(StavFotiek::Vyprsal))
                }
                Some((_, k)) => s.udalost(UdalostFotiek::Minut(minut(*k))),
                None => continue,
            },
            Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => return true,
            Ok(Vstup::Api(SpravaApi::Prenos(u))) => {
                // činnosť telefónu predĺži platnosť (ako server)
                let predlz = matches!(u, U::Aktivita | U::Pocty(_) | U::Prehlad(_) | U::Zmazane(..));
                if let (true, Some((_, k))) = (predlz, server.as_mut()) {
                    *k = (*k).max(Instant::now() + crate::api_tokeny::PLATNOST_KODU);
                    s.udalost(UdalostFotiek::Minut(minut(*k)));
                }
                match u {
                    U::Aktivita => s.udalost(UdalostFotiek::Stav(StavFotiek::Caka)),
                    U::Pocty(p) => s.udalost(UdalostFotiek::Pocty(p)),
                    U::Prehlad(p) => {
                        println!(
                            "TV prenos: prehľad – {} súborov, {} MB, preskočí sa {}, odmietne {}",
                            p.suborov,
                            p.bajtov >> 20,
                            p.preskocit,
                            p.odmietnut
                        );
                        s.udalost(UdalostFotiek::Prehlad(p))
                    }
                    U::Zmazane(n, b) => {
                        println!("TV prenos: zmazané {n} súborov, {} MB (cez kôš)", b >> 20);
                        s.udalost(UdalostFotiek::Zmazane(n, b))
                    }
                    U::ZlyKod(n) => s.udalost(UdalostFotiek::Stav(StavFotiek::ZlyKod(n))),
                    U::Zablokovane | U::Vyprsal | U::Karta => {
                        server = None;
                        println!("TV prenos: stránka v domácej sieti vypnutá ({u:?})");
                        s.udalost(UdalostFotiek::Stav(match u {
                            U::Zablokovane => StavFotiek::Zablokovane,
                            U::Karta => StavFotiek::BezKarty,
                            _ => StavFotiek::Vyprsal,
                        }))
                    }
                }
            }
            Ok(Vstup::Api(_)) => continue,
            Ok(Vstup::Obraz(_) | Vstup::Setric) => continue,
            Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..))) => {
                let k = kluce_vstupu(&x, false, None);
                match k.first() {
                    Some(Kluc::Domov) => {
                        zaver(&s);
                        return false;
                    }
                    Some(&k) => s.udalost(UdalostFotiek::Kluc(k)),
                    None => continue,
                }
            }
            Ok(x) => {
                ine.push(x);
                continue;
            }
        };
        match odozva.prikaz {
            Some(PrikazFotiek::Zavriet) => {
                drop(server);
                zaver(&s);
                return false;
            }
            Some(PrikazFotiek::NovyKod) => {
                drop(server.take());
                server = spusti(&mut s, odosli, &meno, jazyk);
                o.prenes(&s.kresli(v, o.mierka));
            }
            None if odozva.prekresli.is_some() => o.prenes(&s.kresli(v, o.mierka)),
            None => {}
        }
    }
}

/// Riadok denníka pri zatvorení – len súčty.
fn zaver(s: &ObrazovkaFotiek) {
    let p = s.pocty();
    println!(
        "TV prenos: zatvorené – prijaté {} ({} MB), rovnaké {}, odmietnuté {}",
        p.pridanych,
        p.bajtov >> 20,
        p.rovnakych,
        p.odmietnutych
    );
}
