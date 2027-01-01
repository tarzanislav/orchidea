//! **H477 – relácia „Nahlásiť problém“** (Nastavenia → Systém). Obrazovka `orchidea_tv::nahlasit_problem`; stránka pre
//! mobil ([`crate::nahlasenie_z_telefonu`]) beží **len kým je obrazovka otvorená, najviac 10 min**. Fotka z mobilu je
//! len v pamäti tejto relácie; po Odoslať sa hlásenie uloží do priečinka hlásení na 2. oddiele kľúča
//! ([`crate::problem_hlasenie::uloz_do`]) a správca systému dostane riadok `PROBLEM_NOVE` – doručí ho zberaču
//! vlastníka. Do denníka len stav a štruktúra (kategória, dĺžka textu, veľkosť fotky) – nikdy text, fotka, adresa
//! IP ani kód.

use super::{
    KoniecSetrica, KrokObrazu, Obrazovka, SpravaApi, StavObrazu, Vstup, kluce_vstupu, nt, prijmi, prijmi_do,
    setric_nad_relaciou, zhasni_relaciu,
};
use crate::nahlasenie_z_telefonu::{self as nz, UdalostHlasenia as U};
use crate::problem_hlasenie::{self as ph, Fotka};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::nahlasit_problem::{ObrazovkaProblemu, PrikazProblemu, StavMobilu, UdalostProblemu as UP};
use orchidea_vzhlad::miery::StupnicaTv;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Spustí stránku pre mobil; `None` = bez siete (obrazovka dostane stav – text ovládačom ide aj tak).
fn spusti(
    s: &mut ObrazovkaProblemu,
    odosli: &mpsc::Sender<Vstup>,
    v: &Vzhlad,
) -> Option<(nz::ServerHlasenia, Instant)> {
    let ip = nt::stav_siete(Path::new("/"), None).rozhranie.and_then(|r| nt::adresa_ipv4(&r));
    let kod = crate::api_tokeny::Kod::novy(nz::NAJDLHSIE);
    let (Some(ip), Ok(kod)) = (ip, kod) else {
        println!(
            "TV hlásenie problému: krabička nemá adresu v domácej sieti – stránka pre mobil sa nespustila"
        );
        s.udalost(UP::Mobil(StavMobilu::BezSiete));
        return None;
    };
    let tx = odosli.clone();
    let ns = nz::NastavenieHlasenia::prevadzka(v.jazyk, std::net::IpAddr::V4(ip));
    let posli = Box::new(move |u| {
        let _ = tx.send(Vstup::Api(SpravaApi::Problem(u)));
    });
    match nz::spusti(ns, kod.clone(), posli) {
        Ok(srv) => {
            println!("TV hlásenie problému: stránka pre mobil beží (port {}) – najviac 10 min", srv.port());
            s.udalost(UP::Kod {
                adresa: crate::api_tokeny::adresa_na_obrazovku(ip, srv.port()),
                kod: kod.na_obrazovku(),
                minut: kod.zostava_min(Instant::now()),
            });
            Some((srv, Instant::now() + nz::NAJDLHSIE))
        }
        Err(e) => {
            println!("TV hlásenie problému: stránka pre mobil sa nespustila ({:?})", e.kind());
            s.udalost(UP::Mobil(StavMobilu::BezSiete));
            None
        }
    }
}

/// Celé minúty do `koniec` (nahor).
fn minut(koniec: Instant) -> u32 {
    koniec.saturating_duration_since(Instant::now()).as_secs().div_ceil(60) as u32
}

/// Uloží hlásenie na kľúč a ohlási ho správcovi systému; `true` = uložené.
fn uloz(kategoria: &str, text: &str, fotka: Option<&Fotka>) -> bool {
    let cas = crate::cierna_skrinka::datum_a_cas(
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
    )
    .1;
    let Some(karta) = crate::pocasie_domova::karta() else {
        println!("TV hlásenie problému: karta nejde – neuložené");
        return false;
    };
    let vysledok = karta.0.otvor_na_datovom("").and_then(|o| {
        let koren = o.priecinok().to_path_buf();
        ph::uloz_do(&koren, kategoria, text, fotka.map(|f| f.jpeg.as_slice()), &cas)
    });
    match vysledok {
        Ok(_) => {
            println!(
                "TV hlásenie problému: uložené na kľúč – kategória {kategoria}, text {} znakov, fotka {}",
                text.chars().count(),
                fotka.map_or("nie".into(), |f| format!("{} kB", f.jpeg.len().div_ceil(1024)))
            );
            println!("{}", ph::RIADOK_NOVE);
            true
        }
        Err(e) => {
            println!("TV hlásenie problému: neuložené ({:?})", e.kind());
            false
        }
    }
}

/// **Relácia Nahlásiť problém.** Vráti `true`, keď správca systému zavrel vstup.
pub(super) fn relacia_problemu(
    o: &mut Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    v: &Vzhlad,
    ine: &mut Vec<Vstup>,
) -> bool {
    o.meno = "Nahlásiť problém";
    let mut s = ObrazovkaProblemu::nova(st, v.jazyk);
    let mut server = spusti(&mut s, odosli, v);
    let mut fotka: Option<Fotka> = None;
    let mut znaky = crate::s3::VstupZnakov::default();
    o.prenes(&s.kresli(v, o.mierka));
    let meno_okna = o.meno;
    loop {
        // budenie len pri zmene minúty alebo konci platnosti (chladný systém)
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
                match setric_nad_relaciou(o, st, v, vstup, "Hlásenie", false) {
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
                zhasni_relaciu(o, z, "Hlásenie");
                continue;
            }
        }
        let odozva = match prijate {
            Err(mpsc::RecvTimeoutError::Timeout) => match &server {
                Some((_, k)) if Instant::now() >= *k => {
                    server = None;
                    println!("TV hlásenie problému: 10 min uplynulo – stránka pre mobil vypnutá");
                    s.udalost(UP::Mobil(StavMobilu::Vyprsal))
                }
                Some((_, k)) => s.udalost(UP::Minut(minut(*k))),
                None => continue,
            },
            Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => return true,
            Ok(Vstup::Api(SpravaApi::Problem(u))) => match u {
                U::Aktivita => s.udalost(UP::Mobil(StavMobilu::Caka)),
                U::Text { kategoria, text } => {
                    println!("TV hlásenie problému: z mobilu prišiel text ({} znakov)", text.chars().count());
                    s.udalost(UP::ZMobilu { kategoria, text })
                }
                U::Fotka(f) => {
                    let kb = f.jpeg.len().div_ceil(1024) as u32;
                    println!("TV hlásenie problému: z mobilu prišla fotka – zmenšená na {kb} kB");
                    let odozva = s.udalost(UP::Fotka { body: f.nahlad.clone(), w: f.w, h: f.h, kb });
                    fotka = Some(*f);
                    odozva
                }
                U::FotkaZla(d) => {
                    println!("TV hlásenie problému: fotka z mobilu odmietnutá ({d})");
                    s.udalost(UP::FotkaZla)
                }
                U::ZlyKod(n) => s.udalost(UP::Mobil(StavMobilu::ZlyKod(n))),
                U::Zablokovane | U::Vyprsal => {
                    server = None;
                    println!("TV hlásenie problému: stránka pre mobil vypnutá ({u:?})");
                    s.udalost(UP::Mobil(if matches!(u, U::Zablokovane) {
                        StavMobilu::Zablokovane
                    } else {
                        StavMobilu::Vyprsal
                    }))
                }
            },
            Ok(Vstup::Api(_) | Vstup::Obraz(_) | Vstup::Setric) => continue,
            Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..))) => {
                // H477: v kroku Text píše USB klávesnica znaky (rozloženie SK, CZ, EN) a ovládač číslice
                let pise = s.krok() == orchidea_tv::nahlasit_problem::Krok::Text;
                let k = kluce_vstupu(&x, pise, Some(&mut znaky));
                if k.is_empty() {
                    continue;
                }
                let mut odozva = orchidea_tv::nahlasit_problem::OdozvaProblemu::default();
                for k in k {
                    let o2 = s.udalost(UP::Kluc(k, Instant::now()));
                    odozva.prekresli |= o2.prekresli;
                    if o2.prikaz.is_some() {
                        odozva.prikaz = o2.prikaz;
                        break;
                    }
                }
                odozva
            }
            Ok(x) => {
                ine.push(x);
                continue;
            }
        };
        match odozva.prikaz {
            Some(PrikazProblemu::Zavriet) => {
                drop(server);
                println!("TV hlásenie problému: zatvorené");
                return false;
            }
            Some(PrikazProblemu::Odoslat { kategoria, text, s_fotkou }) => {
                // stránka pre mobil už netreba (teplo)
                drop(server.take());
                let ok = uloz(kategoria, &text, fotka.as_ref().filter(|_| s_fotkou));
                // fotka ostáva len v hlásení na kľúči – z pamäte preč
                fotka = None;
                s.udalost(UP::Ulozene(ok));
                o.prenes(&s.kresli(v, o.mierka));
            }
            Some(PrikazProblemu::NovyKod) => {
                drop(server.take());
                server = spusti(&mut s, odosli, v);
                o.prenes(&s.kresli(v, o.mierka));
            }
            None if odozva.prekresli => o.prenes(&s.kresli(v, o.mierka)),
            None => {}
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_tv::Kluc;

    /// H509 (vlastník 1. 1. 2027 na 02): v kroku Text ovládač krabičky (IR) nepotvrdil ani nepísal, ovládač TV áno.
    #[test]
    fn h509_ovladac_krabicky_v_texte() {
        let mut z = crate::s3::VstupZnakov::default();
        let mut k = |kod: u16| kluce_vstupu(&Vstup::Klaves(kod, 0), true, Some(&mut z));
        assert_eq!(k(0x160), vec![Kluc::Ok], "KEY_OK");
        assert_eq!(k(158), vec![Kluc::Spat], "KEY_BACK");
        assert_eq!(k(0x202), vec![Kluc::Cislica(2)], "KEY_NUMERIC_2");
        assert_eq!(k(108), vec![Kluc::Dole], "KEY_DOWN");
    }
}
