//! Obrazové titulky Blu-ray (PGS) v rovine titulkov: rad skupín zobrazenia podľa času, zmazanie, posun, skok
//! v čase, vpísanie videa SD do roviny 1920 × 1080, prekreslenie len zmenenej oblasti.

use orchidea_formaty::pgs::{END, ODS, PCS, PDS, WDS};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{TitulkyS3, UdalostTitulkov};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

/// Segmenty jednej skupiny zobrazenia: obdĺžnik `w × h` bielej farby (1) s rámom polopriehľadnej čiernej (2).
fn skupina(video: (u16, u16), x: u16, y: u16, w: u16, h: u16) -> Vec<(u8, Vec<u8>)> {
    let mut pcs = Vec::new();
    for v in [video.0, video.1] {
        pcs.extend(v.to_be_bytes());
    }
    pcs.extend([0x10, 0, 1, 0x80, 0, 0, 1]);
    pcs.extend(0u16.to_be_bytes());
    pcs.extend([0, 0]);
    pcs.extend(x.to_be_bytes());
    pcs.extend(y.to_be_bytes());
    let mut wds = vec![1, 0];
    for c in [x, y, w, h] {
        wds.extend(c.to_be_bytes());
    }
    let pds = vec![0, 0, 1, 235, 128, 128, 255, 2, 16, 128, 128, 128];
    // RLE: prvý a posledný riadok farba 2, ostatné 2, (w − 2) × 1, 2
    let mut rle = Vec::new();
    let beh = |rle: &mut Vec<u8>, c: u8, n: u16| {
        rle.extend([0, 0xC0 | (n >> 8) as u8, n as u8, c]);
    };
    for r in 0..h {
        if r == 0 || r == h - 1 {
            beh(&mut rle, 2, w);
        } else {
            rle.push(2);
            beh(&mut rle, 1, w - 2);
            rle.push(2);
        }
        rle.extend([0, 0]);
    }
    let mut ods = 0u16.to_be_bytes().to_vec();
    ods.extend([0, 0xC0]);
    ods.extend(&((rle.len() + 4) as u32).to_be_bytes()[1..]);
    ods.extend(w.to_be_bytes());
    ods.extend(h.to_be_bytes());
    ods.extend(rle);
    vec![(PCS, pcs), (WDS, wds), (PDS, pds), (ODS, ods), (END, Vec::new())]
}

/// Skupina, ktorá titulky zmaže (Normal bez objektov).
fn zmaz(video: (u16, u16)) -> Vec<(u8, Vec<u8>)> {
    let mut pcs = Vec::new();
    for v in [video.0, video.1] {
        pcs.extend(v.to_be_bytes());
    }
    pcs.extend([0x10, 0, 2, 0x00, 0, 0, 0]);
    vec![(PCS, pcs), (END, Vec::new())]
}

fn posli(t: &mut TitulkyS3, seg: Vec<(u8, Vec<u8>)>, pts_ms: u64) {
    for (druh, data) in seg {
        t.udalost(UdalostTitulkov::SegmentPgs { druh, data, pts_ms });
    }
}

#[test]
fn rad_podla_casu_zmazanie_a_posun() {
    let mut t = TitulkyS3::nove(StupnicaTv::REFERENCNA);
    // bez zapnutia sa segmenty ignorujú
    posli(&mut t, skupina((1920, 1080), 800, 900, 320, 60), 1000);
    assert!(t.pgs().is_none());
    t.udalost(UdalostTitulkov::ObrazoveTitulky(true));
    t.udalost(UdalostTitulkov::Cas(500));
    posli(&mut t, skupina((1920, 1080), 800, 900, 320, 60), 1000);
    posli(&mut t, zmaz((1920, 1080)), 3000);
    let p = t.pgs().unwrap();
    assert!(p.zobrazene().is_empty());
    assert_eq!(t.dalsia_zmena_ms(), Some(1000));
    let o = t.udalost(UdalostTitulkov::Cas(1000)).expect("prekreslenie");
    assert!(o.x <= 800.0 && o.y <= 900.0 && o.x + o.w >= 1120.0 && o.y + o.h >= 960.0);
    assert_eq!(t.pgs().unwrap().zobrazene().len(), 1);
    assert_eq!(t.dalsia_zmena_ms(), Some(3000));
    // obraz: v strede biely bod, mimo nič
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let k = t.kresli(&v, 1.0, 0x000000);
    assert_eq!(k.p.body[930 * 1920 + 960], 0xFFFFFF);
    assert_eq!(k.p.body[800 * 1920 + 960], 0x000000);
    // čas sa nezmenil na inú skupinu – nič na prekreslenie
    assert_eq!(t.udalost(UdalostTitulkov::Cas(2000)), None);
    assert!(t.udalost(UdalostTitulkov::Cas(3000)).is_some());
    assert!(t.pgs().unwrap().zobrazene().is_empty());
    // posun +500 ms: skupina z 4000 sa ukáže až v 4500
    t.udalost(UdalostTitulkov::Posun(500));
    posli(&mut t, skupina((1920, 1080), 100, 100, 50, 20), 4000);
    assert_eq!(t.udalost(UdalostTitulkov::Cas(4400)), None);
    assert!(t.udalost(UdalostTitulkov::Cas(4500)).is_some());
    // skok v čase: rad sa vymaže, oblasť starých obrázkov sa prekreslí
    assert!(t.udalost(UdalostTitulkov::ObrazoveTitulky(true)).is_some());
    assert!(t.pgs().unwrap().zobrazene().is_empty() && t.dalsia_zmena_ms().is_none());
    t.udalost(UdalostTitulkov::ObrazoveTitulky(false));
    assert!(t.pgs().is_none());
}

#[test]
fn video_sd_vpisane_a_prekreslenie_len_oblasti() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut t = TitulkyS3::nove(StupnicaTv::REFERENCNA);
    t.udalost(UdalostTitulkov::ObrazoveTitulky(true));
    let pred = t.kresli(&v, 1.0, 0x000000).p;
    // čas už nastal: skupina sa ukáže hneď po segmente END (ten vráti oblasť)
    let mut o = None;
    for (druh, data) in skupina((720, 576), 100, 500, 200, 40) {
        o = o.or(t.udalost(UdalostTitulkov::SegmentPgs { druh, data, pts_ms: 0 }));
    }
    let o = o.expect("prekreslenie");
    // 576 → 1080: mierka 1,875, okraj vľavo (1920 − 1350) / 2 = 285
    let r = t.pgs().unwrap().zobrazene()[0];
    assert!((r.x - (285.0 + 187.5)).abs() < 0.01 && (r.y - 937.5).abs() < 0.01);
    assert!((r.w - 375.0).abs() < 0.01 && (r.h - 75.0).abs() < 0.01);
    let po = t.kresli(&v, 1.0, 0x000000).p;
    let mut zmenenych = 0;
    for (i, (a, b)) in pred.body.iter().zip(&po.body).enumerate() {
        if a != b {
            zmenenych += 1;
            let (x, y) = ((i % 1920) as f32, (i / 1920) as f32);
            assert!(x >= o.x.floor() && x < (o.x + o.w).ceil() && y >= o.y.floor() && y < (o.y + o.h).ceil());
        }
    }
    assert!(zmenenych > 375 * 70);
    // mierka plátna 0,5 (menšia rovina): obrázok na polovičných súradniciach
    let k = t.kresli(&v, 0.5, 0x000000);
    let (cx, cy) = (((r.x + r.w / 2.0) * 0.5) as usize, ((r.y + r.h / 2.0) * 0.5) as usize);
    assert_eq!(k.p.body[cy * k.p.sirka + cx], 0xFFFFFF);
}
