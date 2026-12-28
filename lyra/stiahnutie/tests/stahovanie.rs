//! Skúšky sťahovania s pokračovaním (H467) proti skúšobnému serveru na 127.0.0.1: priamy TS → MKV, prerušenie
//! a pokračovanie s Range, zrušenie a nový beh, pauza, server bez Range (200), 416, 503 s `Retry-After`, HLS VOD
//! so 4 segmentmi (aj pokračovanie), archív – kandidáti po poradí a HLS bez `ENDLIST` so zväčšujúcim sa zoznamom.
//! Vždy najviac jedno spojenie naraz. Prúd MPEG-TS je syntetický (`spolocne`).
// WASI v CI nemá sieťové zásuvky (TcpListener) ani dočasný priečinok – sťahovač beží vo Windows a na krabičke
#![cfg(not(target_family = "wasm"))]

mod skusobny_server;
mod spolocne;

use lyra_iptv::{PrihlasenieXtream, Relacia, TajnaAdresa};
use lyra_stiahnutie::citanie;
use lyra_stiahnutie::{
    DruhChyby, Hotove, Orezanie, PlanStiahnutia, Udalost, VolbyArchivu, VolbyPrebalenia, VolbyStahovania,
    plan_archivu, plan_vod, prebal, stiahni,
};
use skusobny_server::{Klient, Odpoved, Server};
use spolocne::Nastavenie;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

fn priecinok(meno: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("orchidea-h467-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn prud(sekund: u32) -> Vec<u8> {
    spolocne::prud(&Nastavenie { sekund, ..Nastavenie::default() })
}

fn volby() -> VolbyStahovania {
    VolbyStahovania {
        prebalenie: VolbyPrebalenia { zrno_uid: Some(467), ..VolbyPrebalenia::default() },
        ..VolbyStahovania::default()
    }
}

/// Očakávaný MKV: prebalenie toho istého prúdu s rovnakými voľbami ako sťahovanie.
fn ocakavane(ts: &[u8], plan: &PlanStiahnutia, v: &VolbyStahovania) -> Vec<u8> {
    let mut vp = v.prebalenie.clone();
    vp.nazov = Some(plan.nazov.clone());
    vp.datum_unix_s = plan.datum_unix_s;
    // H479: sťahovač zapíše aj vlastné značky titulu z plánu
    vp.znacky = Some(plan.znacky.clone()).filter(|z| !z.prazdne());
    if let (true, Some(o)) = (v.orezat, plan.orezanie) {
        vp.zaciatok_s = Some(o.zaciatok_s);
        vp.koniec_s = Some(o.koniec_s);
    }
    prebal(ts, Cursor::new(Vec::new()), vp).unwrap().0.into_inner()
}

/// Súbory v priečinku (mená).
fn subory(p: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(p)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

struct Beh {
    vysledok: Result<Hotove, lyra_stiahnutie::ChybaStiahnutia>,
    udalosti: Vec<Udalost>,
}

fn spusti(
    klient: &mut Klient,
    plan: &PlanStiahnutia,
    kam: &Path,
    v: &VolbyStahovania,
    zrus_ked: Option<&dyn Fn(&Udalost) -> bool>,
    pauza: &AtomicBool,
) -> Beh {
    let zrusit = AtomicBool::new(false);
    let mut udalosti = Vec::new();
    let vysledok = stiahni(klient, plan, kam, v, &zrusit, pauza, &mut |u| {
        if zrus_ked.is_some_and(|f| f(u)) {
            zrusit.store(true, Ordering::SeqCst);
        }
        udalosti.push(u.clone());
    });
    Beh { vysledok, udalosti }
}

fn bez_pauzy() -> AtomicBool {
    AtomicBool::new(false)
}

fn plan_ts(s: &Server, cesta: &str) -> PlanStiahnutia {
    plan_vod(s.adresa(cesta), "vod:film:1", "Skúšobný film", Some("2026"))
}

#[test]
fn priame_stiahnutie_ts_do_mkv() {
    let ts = Arc::new(prud(6));
    let t = ts.clone();
    let s = Server::spusti(move |p, _| Odpoved::s_rozsahom(&t, p.range.as_deref()));
    let kam = priecinok("priame");
    let plan = plan_ts(&s, "/movie/u/p/1.ts");
    let mut k = Klient::novy();
    let b = spusti(&mut k, &plan, &kam, &volby(), None, &bez_pauzy());
    let h = b.vysledok.expect("sťahovanie");
    assert_eq!(h.subor, kam.join("Skúšobný film (2026).mkv"));
    assert_eq!(std::fs::read(&h.subor).unwrap(), ocakavane(&ts, &plan, &volby()));
    assert_eq!(subory(&kam), ["Skúšobný film (2026).mkv"], "dočasné súbory zmazané");
    let r = citanie::rozober(&std::fs::read(&h.subor).unwrap()).unwrap();
    assert_eq!(r.stopy.len(), 4);
    assert_eq!(r.nazov.as_deref(), Some("Skúšobný film"));
    assert_eq!(
        h.zhrnutie.riadok(),
        format!(
            "STIAHNUTIE druh=vod forma=ts stav=hotovo bajtov={} ms={} stop_zvuku=2 stop_titulkov=1 preskocenych=1 vystup_mb=0 trvanie_s={}",
            ts.len(),
            h.zhrnutie.ms,
            h.trvanie_ms / 1000
        )
    );
    assert!(matches!(b.udalosti.last(), Some(Udalost::Hotovo { stopy, .. }) if stopy.len() == 5));
    assert!(
        b.udalosti
            .iter()
            .any(|u| matches!(u, Udalost::Pokrok { bajtov, celkom: Some(c), .. } if bajtov == c))
    );
    assert_eq!(s.poziadavky().len(), 1);
    assert!(s.poziadavky()[0].range.is_none());
    assert_eq!(s.najviac_naraz(), 1);
    // výstup už existuje a nie je čo dokončiť
    let b = spusti(&mut k, &plan, &kam, &volby(), None, &bez_pauzy());
    assert_eq!(b.vysledok.unwrap_err().druh, DruhChyby::Existuje);
    let _ = std::fs::remove_dir_all(&kam);
}

#[test]
fn subor_ktory_pribudol_pocas_stahovania_sa_neprepise() {
    let ts = Arc::new(prud(6));
    let t = ts.clone();
    let s = Server::spusti(move |p, _| Odpoved::s_rozsahom(&t, p.range.as_deref()));
    let kam = priecinok("neprepise");
    let plan = plan_ts(&s, "/movie/u/p/1.ts");
    let cudzi = kam.join("Skúšobný film (2026).mkv");
    let pribudne = |u: &Udalost| {
        if matches!(u, Udalost::Pokrok { .. }) {
            std::fs::write(&cudzi, "môj súbor").unwrap();
        }
        false
    };
    let b = spusti(&mut Klient::novy(), &plan, &kam, &volby(), Some(&pribudne), &bez_pauzy());
    let h = b.vysledok.expect("sťahovanie");
    assert_eq!(std::fs::read_to_string(&cudzi).unwrap(), "môj súbor");
    assert_eq!(h.subor, kam.join("Skúšobný film (2026) (2).mkv"));
    assert_eq!(std::fs::read(&h.subor).unwrap(), ocakavane(&ts, &plan, &volby()));
    assert_eq!(subory(&kam).len(), 2, "dočasné súbory zmazané");
    let _ = std::fs::remove_dir_all(&kam);
}

#[test]
fn prerusenie_v_polovici_a_pokracovanie_s_range() {
    let ts = Arc::new(prud(6));
    let t = ts.clone();
    let s = Server::spusti(move |p, i| {
        let mut o = Odpoved::s_rozsahom(&t, p.range.as_deref());
        if i == 0 {
            o.odrezat_po = Some(t.len() / 2);
        }
        o
    });
    let kam = priecinok("prerusenie");
    let plan = plan_ts(&s, "/movie/u/p/1.ts");
    let mut k = Klient::novy();
    let h = spusti(&mut k, &plan, &kam, &volby(), None, &bez_pauzy()).vysledok.expect("sťahovanie");
    assert_eq!(std::fs::read(&h.subor).unwrap(), ocakavane(&ts, &plan, &volby()));
    let p = s.poziadavky();
    assert_eq!(p.len(), 2);
    assert_eq!(p[1].range.as_deref(), Some(format!("bytes={}-", ts.len() / 2).as_str()));
    assert_eq!(k.cakane_ms, volby().pauza_po_preruseni_ms, "po prerušení s pokrokom krátka pauza");
    assert_eq!(s.najviac_naraz(), 1);
    let _ = std::fs::remove_dir_all(&kam);
}

#[test]
fn zrusenie_a_novy_beh_pokracuje() {
    let ts = Arc::new(prud(12));
    assert!(ts.len() > 3 * lyra_stiahnutie::stahovanie::KUS, "prúd musí mať viac kúskov");
    let t = ts.clone();
    let s = Server::spusti(move |p, _| Odpoved::s_rozsahom(&t, p.range.as_deref()));
    let kam = priecinok("zrusenie");
    let plan = plan_ts(&s, "/movie/u/p/1.ts");
    let mut k = Klient::novy();
    let zrus: &dyn Fn(&Udalost) -> bool = &|u| matches!(u, Udalost::Pokrok { bajtov, .. } if *bajtov > 0);
    let b = spusti(&mut k, &plan, &kam, &volby(), Some(zrus), &bez_pauzy());
    let e = b.vysledok.unwrap_err();
    assert_eq!(e.druh, DruhChyby::Zrusene);
    assert!(e.zhrnutie.riadok().contains("stav=zrusene"));
    assert!(matches!(b.udalosti.last(), Some(Udalost::Chyba { druh: DruhChyby::Zrusene, .. })));
    let mena = subory(&kam);
    assert_eq!(mena, ["Skúšobný film (2026).mkv.stav", "Skúšobný film (2026).ts.cast"]);
    let stav = std::fs::read_to_string(kam.join(&mena[0])).unwrap();
    assert!(!stav.contains("127.0.0.1") && !stav.contains("/movie/"), "stav bez adresy: {stav}");
    let ulozene = std::fs::metadata(kam.join(&mena[1])).unwrap().len();
    assert!(ulozene > 0 && ulozene < ts.len() as u64);
    s.pockaj_ticho();

    let h = spusti(&mut k, &plan, &kam, &volby(), None, &bez_pauzy()).vysledok.expect("pokračovanie");
    assert_eq!(std::fs::read(&h.subor).unwrap(), ocakavane(&ts, &plan, &volby()));
    let p = s.poziadavky();
    assert_eq!(p.len(), 2);
    assert_eq!(p[1].range.as_deref(), Some(format!("bytes={ulozene}-").as_str()));
    assert_eq!(subory(&kam), ["Skúšobný film (2026).mkv"]);
    assert_eq!(s.najviac_naraz(), 1);

    // iný plán s rovnakým menom: starý stav sa nepoužije
    let _ = std::fs::remove_file(&h.subor);
    let plan2 = plan_vod(s.adresa("/movie/u/p/2.ts"), "vod:film:2", "Skúšobný film", Some("2026"));
    std::fs::write(kam.join("Skúšobný film (2026).ts.cast"), b"\x47zle").unwrap();
    std::fs::write(kam.join("Skúšobný film (2026).mkv.stav"), stav).unwrap();
    s.pockaj_ticho();
    let h = spusti(&mut k, &plan2, &kam, &volby(), None, &bez_pauzy()).vysledok.expect("nový plán");
    assert_eq!(std::fs::read(&h.subor).unwrap(), ocakavane(&ts, &plan2, &volby()));
    assert!(s.poziadavky()[2].range.is_none(), "nový plán začína od začiatku");
    let _ = std::fs::remove_dir_all(&kam);
}

#[test]
fn pauza_zavrie_spojenie_a_pokracuje() {
    let ts = Arc::new(prud(12));
    let t = ts.clone();
    let s = Server::spusti(move |p, _| Odpoved::s_rozsahom(&t, p.range.as_deref()));
    let kam = priecinok("pauza");
    let plan = plan_ts(&s, "/movie/u/p/1.ts");
    let pauza = Arc::new(AtomicBool::new(false));
    let mut k = Klient::novy();
    k.zrus_pauzu = Some((pauza.clone(), 3));
    let zrusit = AtomicBool::new(false);
    let pz = pauza.clone();
    let mut raz = false;
    let h = stiahni(&mut k, &plan, &kam, &volby(), &zrusit, &pauza, &mut |u| {
        if !raz && matches!(u, Udalost::Pokrok { bajtov, .. } if *bajtov > 0) {
            raz = true;
            pz.store(true, Ordering::SeqCst);
        }
    })
    .expect("sťahovanie s pauzou");
    assert_eq!(std::fs::read(&h.subor).unwrap(), ocakavane(&ts, &plan, &volby()));
    let p = s.poziadavky();
    assert_eq!(p.len(), 2);
    assert!(p[1].range.is_some(), "po pauze pokračovanie s Range");
    assert!(k.cakane_ms >= 4 * 250, "počas pauzy sa čakalo");
    assert_eq!(s.najviac_naraz(), 1);
    let _ = std::fs::remove_dir_all(&kam);
}

#[test]
fn server_bez_range_zacne_odznova() {
    let ts = Arc::new(prud(120));
    let t = ts.clone();
    let s = Server::spusti(move |_, i| {
        let mut o = Odpoved::ok(t.to_vec());
        if i == 0 {
            o.odrezat_po = Some(t.len() * 2 / 3);
        }
        o
    });
    let kam = priecinok("bez-range");
    let plan = plan_ts(&s, "/movie/u/p/1.ts");
    let mut k = Klient::novy();
    // stav sa ukladá často – po začatí odznova je uložených viac bajtov, než je v súbore
    let v = VolbyStahovania { stav_kazdych_bajtov: 1, ..volby() };
    let h = spusti(&mut k, &plan, &kam, &v, None, &bez_pauzy()).vysledok.expect("sťahovanie");
    assert_eq!(std::fs::read(&h.subor).unwrap(), ocakavane(&ts, &plan, &volby()));
    let p = s.poziadavky();
    assert_eq!(p.len(), 2);
    assert!(p[1].range.is_some(), "pýtal Range, dostal 200 → odznova");
    assert_eq!(h.zhrnutie.bajtov, ts.len() as u64);
    assert_eq!(s.najviac_naraz(), 1);
    let _ = std::fs::remove_dir_all(&kam);
}

#[test]
fn odpoved_416_znamena_hotovo() {
    let ts = Arc::new(prud(6));
    let t = ts.clone();
    // prvá odpoveď sľúbi viac bajtov, ako pošle (celé telo) → pokračovanie od konca → 416 */dĺžka
    let s = Server::spusti(move |p, i| {
        if i == 0 {
            Odpoved::ok(t.to_vec()).s("Content-Length", &(t.len() + 100).to_string())
        } else {
            Odpoved::s_rozsahom(&t, p.range.as_deref())
        }
    });
    let kam = priecinok("416");
    let plan = plan_ts(&s, "/movie/u/p/1.ts");
    let mut k = Klient::novy();
    let h = spusti(&mut k, &plan, &kam, &volby(), None, &bez_pauzy()).vysledok.expect("sťahovanie");
    assert_eq!(std::fs::read(&h.subor).unwrap(), ocakavane(&ts, &plan, &volby()));
    let p = s.poziadavky();
    assert_eq!(p.len(), 2);
    assert_eq!(p[1].range.as_deref(), Some(format!("bytes={}-", ts.len()).as_str()));
    let _ = std::fs::remove_dir_all(&kam);
}

#[test]
fn retry_after_a_najviac_pokusov() {
    let ts = Arc::new(prud(4));
    let t = ts.clone();
    let s = Server::spusti(move |p, i| match i {
        0 => Odpoved::stav(503).s("Retry-After", "1"),
        1 => Odpoved::stav(429),
        _ => Odpoved::s_rozsahom(&t, p.range.as_deref()),
    });
    let kam = priecinok("retry");
    let plan = plan_ts(&s, "/movie/u/p/1.ts");
    let mut k = Klient::novy();
    let h = spusti(&mut k, &plan, &kam, &volby(), None, &bez_pauzy()).vysledok.expect("sťahovanie");
    assert_eq!(std::fs::read(&h.subor).unwrap(), ocakavane(&ts, &plan, &volby()));
    // 1 s podľa Retry-After, potom bez neho 2. neúspech → 60 s (30 s × 2)
    assert_eq!(k.cakane_ms, 1000 + 60_000);
    let c: Vec<u64> = k.casy.iter().map(|(t, _)| *t).collect();
    assert_eq!(c[1] - c[0], 1000);
    assert_eq!(s.najviac_naraz(), 1);

    // stále 503 bez Retry-After: najviac N pokusov, čakanie 30, 60, 120, 240 s
    let s = Server::spusti(|_, _| Odpoved::stav(503));
    let kam2 = priecinok("retry-n");
    let plan = plan_ts(&s, "/movie/u/p/1.ts");
    let mut k = Klient::novy();
    let e = spusti(&mut k, &plan, &kam2, &volby(), None, &bez_pauzy()).vysledok.unwrap_err();
    assert_eq!(e.druh, DruhChyby::Server);
    assert!(e.dovod.contains("503"));
    assert_eq!(s.poziadavky().len(), 5);
    assert_eq!(k.cakane_ms, 30_000 + 60_000 + 120_000 + 240_000);
    // 404 sa neopakuje
    let s = Server::spusti(|_, _| Odpoved::stav(404));
    let mut k = Klient::novy();
    let plan = plan_ts(&s, "/movie/u/p/1.ts");
    let e = spusti(&mut k, &plan, &kam2, &volby(), None, &bez_pauzy()).vysledok.unwrap_err();
    assert_eq!((e.druh, s.poziadavky().len(), k.cakane_ms), (DruhChyby::Nedostupne, 1, 0));
    let _ = std::fs::remove_dir_all(&kam);
    let _ = std::fs::remove_dir_all(&kam2);
}

/// Rozdelí prúd na `n` segmentov na hraniciach paketov.
fn segmenty(ts: &[u8], n: usize) -> Vec<Vec<u8>> {
    let pakety = ts.len() / 188;
    (0..n).map(|i| ts[i * pakety / n * 188..(i + 1) * pakety / n * 188].to_vec()).collect()
}

fn zoznam(prve: u64, pocet: usize, koniec: bool) -> String {
    let mut z = format!("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:{prve}\n");
    for i in 0..pocet as u64 {
        z.push_str(&format!("#EXTINF:2.0,\nseg{}.ts?token=tajny\n", prve + i));
    }
    if koniec {
        z.push_str("#EXT-X-ENDLIST\n");
    }
    z
}

fn cislo_segmentu(cesta: &str) -> Option<usize> {
    cesta.split("/seg").nth(1)?.split('.').next()?.parse().ok()
}

#[test]
fn hls_vod_styri_segmenty_a_pokracovanie() {
    let ts = prud(8);
    let seg = Arc::new(segmenty(&ts, 4));
    let sg = seg.clone();
    let s = Server::spusti(move |p, _| {
        if p.cesta.ends_with(".m3u8") {
            Odpoved::ok(zoznam(0, 4, true).into_bytes())
        } else {
            Odpoved::ok(sg[cislo_segmentu(&p.cesta).unwrap()].clone())
        }
    });
    let kam = priecinok("hls-vod");
    let plan = plan_vod(s.adresa("/movie/u/p/7.m3u8"), "vod:film:7", "Zoznam", None);
    let mut k = Klient::novy();
    // zrušenie po 2 segmentoch
    let zrus: &dyn Fn(&Udalost) -> bool = &|u| matches!(u, Udalost::Pokrok { segment: 2, .. });
    let b = spusti(&mut k, &plan, &kam, &volby(), Some(zrus), &bez_pauzy());
    assert_eq!(b.vysledok.unwrap_err().druh, DruhChyby::Zrusene);
    assert!(b.udalosti.iter().any(|u| matches!(u, Udalost::Pokrok { segment: 2, segmentov: Some(4), .. })));
    let stav = std::fs::read_to_string(kam.join("Zoznam.mkv.stav")).unwrap();
    assert!(stav.contains("segment=1\n") && stav.contains("druh=hls\n"), "{stav}");
    assert!(!stav.contains("token") && !stav.contains("tajny"));
    s.pockaj_ticho();
    let h = spusti(&mut k, &plan, &kam, &volby(), None, &bez_pauzy()).vysledok.expect("pokračovanie HLS");
    assert_eq!(std::fs::read(&h.subor).unwrap(), ocakavane(&ts, &plan, &volby()));
    let cesty: Vec<String> = s.poziadavky().into_iter().map(|p| p.cesta).collect();
    assert_eq!(cesty.len(), 1 + 2 + 1 + 2, "{cesty:?}");
    assert!(cesty[3].ends_with(".m3u8") && cesty[4].contains("/seg2.ts") && cesty[5].contains("/seg3.ts"));
    assert!(cesty[1].starts_with("/movie/u/p/seg0.ts?token="), "relatívna adresa segmentu: {}", cesty[1]);
    assert_eq!(subory(&kam), ["Zoznam.mkv"]);
    assert!(h.zhrnutie.riadok().contains("forma=m3u8 stav=hotovo"));
    assert_eq!(s.najviac_naraz(), 1);
    let _ = std::fs::remove_dir_all(&kam);
}

static PRVY_PTS: AtomicI64 = AtomicI64::new(0);

/// Háčik opravy orezania: zapamätá si prvý PTS a orezanie nechá.
fn oprava(_: &PlanStiahnutia, o: Orezanie, prvy_pts: Option<i64>) -> Orezanie {
    PRVY_PTS.store(prvy_pts.unwrap_or(-1), Ordering::SeqCst);
    o
}

#[test]
fn prvy_pts_prudu() {
    assert_eq!(lyra_stiahnutie::stahovanie::prvy_pts(&prud(2)), Some(900_000));
    let posunuty =
        spolocne::prud(&Nastavenie { zaciatok_pts: (1 << 33) - 90_000, sekund: 2, ..Nastavenie::default() });
    assert_eq!(lyra_stiahnutie::stahovanie::prvy_pts(&posunuty), Some((1 << 33) - 90_000));
    // začiatok mimo hranice paketu: nájde synchronizáciu
    assert_eq!(lyra_stiahnutie::stahovanie::prvy_pts(&posunuty[5..]), Some((1 << 33) - 90_000));
    assert_eq!(lyra_stiahnutie::stahovanie::prvy_pts(b"nie je TS"), None);
}

#[test]
fn archiv_kandidati_a_hls_bez_endlist() {
    let ts = prud(8);
    let seg = Arc::new(segmenty(&ts, 4));
    let sg = seg.clone();
    let nacitani = Arc::new(Mutex::new(0usize));
    let n = nacitani.clone();
    let s = Server::spusti(move |p, _| {
        if p.cesta.ends_with(".m3u8") {
            // zoznam rastie o segment pri každom načítaní, ENDLIST nikdy
            let mut n = n.lock().unwrap();
            *n += 1;
            Odpoved::ok(zoznam(100, (*n).min(4), false).into_bytes())
        } else if let Some(i) = cislo_segmentu(&p.cesta) {
            Odpoved::ok(sg[i - 100].clone())
        } else if p.cesta.contains("timeshift.php") {
            Odpoved::ok(b"<html>nie</html>".to_vec()).s("Content-Type", "text/html")
        } else {
            Odpoved::stav(404)
        }
    });
    let p = PrihlasenieXtream::nove(&s.zaklad(), "skusobny", "heslo123");
    let t0 = 1_798_315_200;
    let r = Relacia {
        kanal: "k".into(),
        zaciatok: t0,
        koniec: Some(t0 + 1800),
        nazov: "Relácia".into(),
        podnazov: None,
        popis: None,
        kategorie: Vec::new(),
        epizoda: None,
        ikona: None,
        archiv: true,
    };
    let va = VolbyArchivu { predstih_s: 0, presah_s: 0, ..VolbyArchivu::default() };
    let plan = plan_archivu(&p, 42, 2, &r, t0 + 3600, &va).unwrap();
    let kam = priecinok("archiv");
    let mut v = volby();
    v.najviac_nezmenenych = 2;
    v.oprava_orezania = Some(oprava);
    let mut k = Klient::novy();
    let b = spusti(&mut k, &plan, &kam, &v, None, &bez_pauzy());
    let h = b.vysledok.expect("archív");
    assert_eq!(PRVY_PTS.load(Ordering::SeqCst), 900_000, "háčik dostal prvý PTS prúdu");
    let cesty: Vec<String> = s.poziadavky().into_iter().map(|p| p.cesta).collect();
    assert!(cesty[0].starts_with("/timeshift/skusobny/heslo123/30/2026-12-26:20-00/42.ts"), "{cesty:?}");
    assert!(cesty[1].starts_with("/streaming/timeshift.php?"));
    assert!(cesty[2].ends_with("/42.m3u8"));
    // 4 segmenty, zoznam načítaný 4× s rastom + 2× bez zmeny
    let zoznamy: Vec<u64> = k.casy.iter().filter(|(_, c)| c.ends_with(".m3u8")).map(|(t, _)| *t).collect();
    assert_eq!(zoznamy.len(), 6, "{cesty:?}");
    assert!(zoznamy.windows(2).all(|w| w[1] - w[0] >= 2000), "obnova najviac raz za 2 s: {zoznamy:?}");
    assert_eq!(cesty.iter().filter(|c| c.contains("/seg")).count(), 4);
    let c: Vec<u64> = k.casy.iter().map(|(t, _)| *t).collect();
    assert!(c[1] - c[0] >= 3000 && c[2] - c[1] >= 3000, "pauza medzi kandidátmi");
    let d = std::fs::read(&h.subor).unwrap();
    assert_eq!(d, ocakavane(&ts, &plan, &v));
    assert_eq!(h.subor.file_name().unwrap().to_string_lossy(), "Relácia 2026-12-26 20-00.mkv");
    assert!(h.zhrnutie.riadok().starts_with("STIAHNUTIE druh=archiv forma=m3u8 stav=hotovo "));
    assert_eq!(s.najviac_naraz(), 1);
    // nič z adries (meno, heslo, token) v udalostiach ani v riadku
    let vsetko = format!("{:?} {}", b.udalosti, h.zhrnutie.riadok());
    for tajne in ["heslo123", "skusobny", "tajny", "127.0.0.1"] {
        assert!(!vsetko.contains(tajne), "{tajne} v {vsetko}");
    }
    let _ = std::fs::remove_dir_all(&kam);
}

#[test]
fn archiv_ziadny_kandidat() {
    let s = Server::spusti(|_, _| Odpoved::stav(404));
    let p = PrihlasenieXtream::nove(&s.zaklad(), "skusobny", "heslo123");
    let r = Relacia {
        kanal: "k".into(),
        zaciatok: 1_798_315_200,
        koniec: Some(1_798_317_000),
        nazov: "R".into(),
        podnazov: None,
        popis: None,
        kategorie: Vec::new(),
        epizoda: None,
        ikona: None,
        archiv: true,
    };
    let plan = plan_archivu(&p, 42, 2, &r, 1_798_320_000, &VolbyArchivu::default()).unwrap();
    let kam = priecinok("archiv-nic");
    let mut k = Klient::novy();
    let b = spusti(&mut k, &plan, &kam, &volby(), None, &bez_pauzy());
    let e = b.vysledok.unwrap_err();
    assert_eq!(e.druh, DruhChyby::Nedostupne);
    assert_eq!(s.poziadavky().len(), 3, "každý kandidát raz, bez opakovania naprázdno");
    assert!(!format!("{e:?} {:?}", b.udalosti).contains("heslo123"));
    assert_eq!(s.najviac_naraz(), 1);
    let _ = std::fs::remove_dir_all(&kam);
}

/// Súbor, ktorý sa neprebaľuje (H471: MKV a MP4 sa už prebalia – skúška `stopy.rs`), sa uloží bez zmeny.
#[test]
fn subor_bez_zmeny_s_pokracovanim() {
    let telo: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let t = Arc::new(telo.clone());
    let s = Server::spusti(move |p, i| {
        let mut o = Odpoved::s_rozsahom(&t, p.range.as_deref()).s("Content-Type", "video/x-msvideo");
        if i == 0 {
            o.odrezat_po = Some(100_000);
        }
        o
    });
    let kam = priecinok("avi");
    let plan =
        plan_vod(TajnaAdresa::nova(format!("{}/movie/u/p/3.avi", s.zaklad())), "vod:film:3", "Film", None);
    let mut k = Klient::novy();
    let h = spusti(&mut k, &plan, &kam, &volby(), None, &bez_pauzy()).vysledok.expect("avi");
    assert_eq!(h.subor, kam.join("Film.avi"));
    assert_eq!(std::fs::read(&h.subor).unwrap(), telo);
    assert_eq!(subory(&kam), ["Film.avi"]);
    assert!(h.zhrnutie.riadok().contains("forma=subor stav=hotovo"));
    let _ = std::fs::remove_dir_all(&kam);
}
