//! **Záznam poskladaný z kusov** – archív IPTV, v ktorom uprostred bez ohlásenia skočia časové značky, zmenia sa
//! čísla tokov alebo prúd prestane dávať zmysel (skutočný prípad 28. 12. 2026: z 1,8 GB ostalo 18 MB). Výsledok má
//! mať celý obsah so súvislými časmi; a keď sa poskladať nedá, stiahnuté údaje musia ostať.
// WASI v CI nemá sieťové zásuvky ani dočasný priečinok.
#![cfg(not(target_family = "wasm"))]

mod skusobny_server;
mod spolocne;

use lyra_iptv::{PrihlasenieXtream, Relacia};
use lyra_stiahnutie::citanie::{self, RozborMkv};
use lyra_stiahnutie::{
    DruhChyby, PlanStiahnutia, Prebalovac, VolbyArchivu, VolbyPrebalenia, VolbyStahovania, plan_archivu,
    stiahni,
};
use skusobny_server::{Klient, Odpoved, Server};
use spolocne::{Nastavenie, Zvuk, prud};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const S: u64 = 90_000;

fn kus(zaciatok_s: u64, sekund: u32) -> Nastavenie {
    Nastavenie {
        zaciatok_pts: zaciatok_s * S,
        sekund,
        titulky: None,
        teletext: None,
        ..Nastavenie::default()
    }
}

fn spoj(kusy: &[Nastavenie]) -> Vec<u8> {
    kusy.iter().flat_map(prud).collect()
}

fn prebal(d: &[u8], v: VolbyPrebalenia) -> RozborMkv {
    let mut p = Prebalovac::novy(Cursor::new(Vec::new()), v);
    for k in d.chunks(7001) {
        p.pridaj(k).unwrap();
    }
    citanie::rozober(&p.dokonci().unwrap().0.into_inner()).unwrap()
}

/// Každá stopa má súvislé časy bez dier a návratov; vráti dĺžku obrazu v sekundách.
fn over_suvislost(r: &RozborMkv) -> f64 {
    for t in &r.stopy {
        let c: Vec<i64> = r.bloky.iter().filter(|b| b.stopa == t.cislo).map(|b| b.cas_ms).collect();
        assert!(c.len() > 20, "stopa {}: {} blokov", t.cislo, c.len());
        for w in c.windows(2) {
            assert!((0..=120).contains(&(w[1] - w[0])), "stopa {}: {} → {} ms", t.cislo, w[0], w[1]);
        }
    }
    r.trvanie.unwrap() * r.mierka_ns as f64 / 1e9
}

#[test]
fn skoky_znaciek_obsah_nezoberu() {
    // dopredu o hodiny, dozadu takmer na nulu, o 20 s späť (prekryv), cez pretečenie 33 bitov
    for druhy in [50_000, 3, 990, 95_440] {
        let r = prebal(&spoj(&[kus(1000, 8), kus(druhy, 9), kus(200, 7)]), VolbyPrebalenia::default());
        let s = over_suvislost(&r);
        assert!((23.8..=24.3).contains(&s), "druhý kus od {druhy} s: {s} s");
        assert_eq!(r.stopy[0].predvolene_trvanie_ns, Some(40_000_000), "trvanie snímky pre prehrávač");
    }
}

#[test]
fn stare_pakety_na_zaciatku_nezoberu_zaznam() {
    // sekunda zvuku z celkom iného času pred začiatkom (zvyšok vyrovnávacej pamäte servera)
    let stary = Nastavenie { video: false, ..kus(5, 1) };
    let v = VolbyPrebalenia { zaciatok_s: Some(3.0), koniec_s: Some(12.0), ..VolbyPrebalenia::default() };
    let mut d = prud(&kus(1000, 1));
    // tabuľka programu z hlavného záznamu, potom staré pakety zvuku
    d.truncate(2 * 188);
    d.extend(
        prud(&stary)
            .chunks_exact(188)
            .filter(|p| p[1] & 0x1F != 0x10 && (p[1] & 0x1F, p[2]) != (0, 0))
            .flatten(),
    );
    d.extend(prud(&kus(1000, 20)));
    let r = prebal(&d, v);
    let video: Vec<i64> = r.bloky.iter().filter(|b| b.stopa == 1).map(|b| b.cas_ms).collect();
    assert!((220..=280).contains(&video.len()), "{} snímok", video.len());
}

#[test]
fn orezanie_ide_po_suvislej_osi() {
    let v = VolbyPrebalenia { zaciatok_s: Some(5.0), koniec_s: Some(20.0), ..VolbyPrebalenia::default() };
    let r = prebal(&spoj(&[kus(1000, 8), kus(70_000, 9), kus(20, 7)]), v);
    let s = over_suvislost(&r);
    assert!((14.8..=15.2).contains(&s), "{s} s");
}

#[test]
fn zmena_cisel_tokov_uprostred() {
    let mut druhy = kus(1008, 9);
    druhy.zvuky = vec![
        Zvuk { pid: 0x202, jazyk: "eng", typ_zvuku: 0 },
        Zvuk { pid: 0x201, jazyk: "slk", typ_zvuku: 0 },
        // zvuk, ktorý na začiatku nebol, sa medzi ostatné nepomieša
        Zvuk { pid: 0x203, jazyk: "deu", typ_zvuku: 0 },
    ];
    let r = prebal(&spoj(&[kus(1000, 8), druhy, kus(1017, 7)]), VolbyPrebalenia::default());
    assert_eq!(r.stopy.len(), 3);
    let s = over_suvislost(&r);
    assert!((23.8..=24.3).contains(&s), "{s} s");
}

fn priecinok(meno: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("orchidea-kusy-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// Plán archívu: okno 3 minúty, relácia od 1. minúty na 1 minútu.
fn plan(s: &Server) -> PlanStiahnutia {
    let zac = 1_798_315_260;
    let p = PrihlasenieXtream::nove(&s.zaklad(), "skusobny", "heslo123");
    let r = Relacia {
        kanal: "k".into(),
        nazov: "Vymyslená relácia".into(),
        popis: None,
        podnazov: None,
        zaciatok: zac,
        koniec: Some(zac + 60),
        kategorie: Vec::new(),
        epizoda: None,
        ikona: None,
        archiv: true,
    };
    let v = VolbyArchivu { predstih_s: 60, presah_s: 60, posun_servera_min: 0, pasmo_mena_min: 0 };
    plan_archivu(&p, 42, 7, &r, zac + 7200, &v).unwrap()
}

fn volby() -> VolbyStahovania {
    VolbyStahovania {
        prebalenie: VolbyPrebalenia { zrno_uid: Some(1), ..VolbyPrebalenia::default() },
        ..VolbyStahovania::default()
    }
}

fn subory(p: &PathBuf) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(p)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn archiv_so_skokom_ma_celu_relaciu() {
    let ts = Arc::new(spoj(&[kus(1000, 40), kus(60_000, 70), kus(5, 70)]));
    let s = Server::spusti(move |p, _| Odpoved::s_rozsahom(&ts, p.range.as_deref()));
    let kam = priecinok("skok");
    let nie = AtomicBool::new(false);
    let h = stiahni(&mut Klient::novy(), &plan(&s), &kam, &volby(), &nie, &nie, &mut |_| {}).unwrap();
    assert!((59_000..=61_500).contains(&h.trvanie_ms), "{} ms", h.trvanie_ms);
    let riadok = h.zhrnutie.riadok();
    assert!(riadok.contains(" vystup_mb=") && riadok.contains(" trvanie_s=6"), "{riadok}");
    assert_eq!(subory(&kam).len(), 1, "po úspechu len výsledok");
    let _ = std::fs::remove_dir_all(&kam);
}

#[test]
fn nezlozitelny_zaznam_udaje_nestrati() {
    // po 5 sekundách prestane prúd dávať zmysel (iný kodek, šifrovanie …)
    let mut d = spoj(&[kus(1000, 5)]);
    let dobre = d.len();
    d.resize(dobre * 40, 0xA5);
    let ts = Arc::new(d);
    let t = ts.clone();
    let s = Server::spusti(move |p, _| Odpoved::s_rozsahom(&t, p.range.as_deref()));
    let kam = priecinok("poistka");
    let nie = AtomicBool::new(false);
    let (plan, mut k) = (plan(&s), Klient::novy());
    let e = stiahni(&mut k, &plan, &kam, &volby(), &nie, &nie, &mut |_| {}).unwrap_err();
    assert_eq!(e.druh, DruhChyby::Prebalenie);
    assert!(e.dovod.contains("údaje ostali uložené"), "{}", e.dovod);
    let v = subory(&kam);
    assert!(!v.contains(&plan.meno_suboru), "neúplný výsledok sa neukazuje ako hotový: {v:?}");
    let surovy = v.iter().find(|m| m.ends_with(".ts.cast")).expect("surové údaje ostali");
    assert_eq!(std::fs::metadata(kam.join(surovy)).unwrap().len(), ts.len() as u64);
    // ďalší pokus len znova skladá – server sa už nepýta
    let pred = k.casy.len();
    stiahni(&mut k, &plan, &kam, &volby(), &nie, &nie, &mut |_| {}).unwrap_err();
    assert_eq!(k.casy.len(), pred, "žiadna ďalšia požiadavka na server");
    let _ = std::fs::remove_dir_all(&kam);
}
