//! Skúšky H471 so súbormi a sieťou: stiahnutie súboru MP4 zo skúšobného servera → MKV (prebalenie po stiahnutí,
//! pokračovanie s Range) a nezávislý rozhodca ffprobe (`#[ignore]`) nad výsledkami MP4 → MKV a MKV → MKV.
// WASI v CI nemá sieťové zásuvky ani dočasný priečinok.
#![cfg(not(target_family = "wasm"))]

mod skusobny_server;
mod spolocne;
mod zdroje;

use lyra_iptv::TajnaAdresa;
use lyra_stiahnutie::citanie;
use lyra_stiahnutie::kapitoly::Kapitola;
use lyra_stiahnutie::{
    StavStopy, VolbyKapitol, VolbyPrebalenia, VolbyStahovania, VyberStop, plan_vod, prebal_subor, stiahni,
};
use orchidea_media::zdroj::PametovyZdroj;
use skusobny_server::{Klient, Odpoved, Server};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use zdroje::*;

fn priecinok(meno: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("orchidea-h471-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn stiahnutie_mp4_do_mkv_s_vyberom() {
    let telo = Arc::new(subor_mp4(&stopy_mp4(), false));
    let t = telo.clone();
    let s = Server::spusti(move |p, i| {
        let mut o = Odpoved::s_rozsahom(&t, p.range.as_deref()).s("Content-Type", "video/mp4");
        if i == 0 {
            o.odrezat_po = Some(50_000);
        }
        o
    });
    let kam = priecinok("mp4");
    let plan =
        plan_vod(TajnaAdresa::nova(format!("{}/movie/u/p/7.mp4", s.zaklad())), "vod:film:7", "Film", None);
    assert_eq!(plan.meno_suboru, "Film.mkv");
    let v = VolbyStahovania {
        prebalenie: VolbyPrebalenia {
            zrno_uid: Some(471),
            vyber: VyberStop::Okrem(vec![3]),
            preferovane_jazyky: vec!["slk".into()],
            ..VolbyPrebalenia::default()
        },
        ..VolbyStahovania::default()
    };
    let mut k = Klient::novy();
    let (zrusit, pauza) = (AtomicBool::new(false), AtomicBool::new(false));
    let h = stiahni(&mut k, &plan, &kam, &v, &zrusit, &pauza, &mut |_| {}).expect("stiahnutie MP4");
    assert_eq!(h.subor, kam.join("Film.mkv"));
    let d = std::fs::read(&h.subor).unwrap();
    let r = citanie::rozober(&d).unwrap();
    assert_eq!(r.stopy.len(), 4, "AC-3 (track_ID 3) odznačená");
    assert_eq!(r.nazov.as_deref(), Some("Film"));
    assert_eq!(r.bloky_stopy(1).count(), 750);
    let ac3 = h.stopy.iter().find(|s| s.pid == 3).unwrap();
    assert!(matches!(&ac3.stav, StavStopy::Preskocena(_)));
    let mut zostali: Vec<String> = std::fs::read_dir(&kam)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    zostali.sort();
    assert_eq!(zostali, ["Film.mkv"], "dočasné súbory zmazané");
    let _ = std::fs::remove_dir_all(&kam);
}

/// ffprobe: stopy, kodeky, jazyky, príznaky a kapitoly ako JSON-like riadky.
fn ffprobe(d: &[u8], meno: &str) -> Option<String> {
    let cesta = std::env::temp_dir().join(format!("lyra-h471-{meno}-{}.mkv", std::process::id()));
    std::fs::write(&cesta, d).unwrap();
    let vystup = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-show_chapters"])
        .args(["-show_entries", "stream=index,codec_name,codec_type,channels,width,height"])
        .args(["-show_entries", "stream_tags=language,title:stream_disposition=default,forced,comment"])
        .args(["-of", "compact=p=0:nk=0"])
        .arg(&cesta)
        .output();
    let _ = std::fs::remove_file(&cesta);
    let v = vystup.ok()?;
    Some(format!("{}{}", String::from_utf8_lossy(&v.stdout), String::from_utf8_lossy(&v.stderr)))
}

/// Nezávislý rozhodca (`cargo test -p lyra-stiahnutie -- --ignored`): ffprobe prečíta výsledok MP4 → MKV
/// a MKV → MKV s automatickými kapitolami.
#[test]
#[ignore]
fn rozhodca_ffprobe_stopy_a_kapitoly() {
    let v = VolbyPrebalenia {
        zrno_uid: Some(471),
        preferovane_jazyky: vec!["slk".into()],
        kapitoly: VolbyKapitol { kazdych_min: 1, najkratsia_posledna_s: 10, ..VolbyKapitol::default() },
        ..VolbyPrebalenia::default()
    };
    let mp4 = subor_mp4(&stopy_mp4(), false);
    let (w, _) = prebal_subor(PametovyZdroj::novy(mp4), Cursor::new(Vec::new()), &v, None).unwrap();
    let Some(t) = ffprobe(&w.into_inner(), "mp4") else {
        eprintln!("ffprobe nie je k dispozícii – rozhodca preskočený");
        return;
    };
    eprintln!("{t}");
    // syntetické rezy H.264 dekodér nerozumie („decode_slice_header“) – chyby kontajnera však nesmú byť
    assert!(!t.contains("matroska") && !t.contains("Invalid data"), "{t}");
    assert!(
        t.contains("codec_name=h264") && t.contains("codec_name=aac") && t.contains("codec_name=ac3"),
        "{t}"
    );
    assert!(t.contains("codec_name=subrip") || t.contains("codec_name=text"), "{t}");
    assert!(t.contains("tag:language=slo") && t.contains("tag:title=Slovenčina – AAC 2.0"), "{t}");
    assert!(t.contains("disposition:forced=1"), "{t}");
    let mkv = zdroj_mkv(150, Vec::new());
    let (w, _) = prebal_subor(PametovyZdroj::novy(mkv), Cursor::new(Vec::new()), &v, None).unwrap();
    let t = ffprobe(&w.into_inner(), "mkv").unwrap();
    eprintln!("{t}");
    assert!(!t.contains("matroska") && !t.contains("Invalid data"), "{t}");
    assert_eq!(t.matches("tag:title=Kapitola").count(), 3, "{t}");
    assert!(t.contains("start_time=60.480000"), "{t}");
    let _ = Kapitola::nova(0, "");
}
