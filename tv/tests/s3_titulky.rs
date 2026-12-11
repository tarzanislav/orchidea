//! Titulky na obrazovke (S3-4): výber udalostí podľa času a posunu, prekreslenie len pri zmene a len ich oblasti,
//! poloha (dole, nad OSD, WebVTT `line`/`position`/`size`/`align`, ASS číselnica), zalomenie, čitateľnosť nad
//! bielym aj čiernym filmom pri každej veľkosti písma (kontrast aj farebného textu, bezpečná plocha, bez prekrytia).

use orchidea_media::titulky::{Titulky, rozober};
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{OsdS3, TitulkyS3, UdajeOsd, UdalostOsd, UdalostTitulkov, argb_roviny};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_X_BEZ_OREZANIA, TV_OKRAJ_Y_BEZ_OREZANIA, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

fn vtt(t: &str) -> Box<Titulky> {
    Box::new(rozober(t.as_bytes()).expect("titulky"))
}

const SUBOR: &str = "WEBVTT

1
00:00:01.000 --> 00:00:03.000
Prvý riadok titulkov

2
00:00:02.500 --> 00:00:04.000
<c.yellow>Súbežný</c> a <b>tučný</b> text

3
00:00:05.000 --> 00:00:06.000 line:0
Hore

4
00:00:07.000 --> 00:00:08.000 line:-1 position:10% align:start size:40%
Vľavo dole v užšej oblasti, ktorá sa zalomí do viacerých riadkov

5
00:00:09.000 --> 00:00:10.000
<c.blue>Modrá</c> <c.black>čierna</c> <c.red>červená</c> <u>podčiarknuté</u>
Druhý riadok <i>v kurzíve</i> zo súboru
";

fn v() -> Vzhlad<'static> {
    Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }
}

fn titulky(st: StupnicaTv) -> TitulkyS3 {
    let mut t = TitulkyS3::nove(st);
    t.udalost(UdalostTitulkov::Nove(Some(vtt(SUBOR))));
    t
}

fn cas(t: &mut TitulkyS3, ms: u64) -> Option<orchidea_tv::navigacia::Obdlznik> {
    t.udalost(UdalostTitulkov::Cas(ms))
}

/// Merania textu titulkov (pozícia a kontrast) nad podkladom `pod`.
fn merania(t: &TitulkyS3, pod: u32) -> Vec<Meranie> {
    merat_kontrast(true);
    let mut k = t.kresli(&v(), 1.0, pod);
    merat_kontrast(false);
    k.merania.take().unwrap_or_default()
}

#[test]
fn vyber_podla_casu_a_posunu() {
    let mut t = titulky(StupnicaTv::REFERENCNA);
    assert_eq!(cas(&mut t, 0), None);
    assert!(t.text_na_obrazovke().is_empty());
    assert_eq!(t.dalsia_zmena_ms(), Some(1000));
    assert!(cas(&mut t, 1000).is_some());
    assert_eq!(t.text_na_obrazovke(), ["Prvý riadok titulkov"]);
    assert_eq!(cas(&mut t, 1500), None, "tie isté titulky – nič sa neprekreslí");
    assert_eq!(t.dalsia_zmena_ms(), Some(2500));
    assert!(cas(&mut t, 2600).is_some());
    assert_eq!(t.text_na_obrazovke(), ["Prvý riadok titulkov", "Súbežný a tučný text"]);
    assert!(cas(&mut t, 4500).is_some(), "zmiznutie prekreslí");
    assert!(t.text_na_obrazovke().is_empty());
    // posun o sekundu neskôr: v čase 6 s je titulok z 5 s
    t.udalost(UdalostTitulkov::Posun(1000));
    cas(&mut t, 6500);
    assert_eq!(t.text_na_obrazovke(), ["Hore"]);
    assert_eq!(t.dalsia_zmena_ms(), Some(7000));
    // vypnuté
    assert!(t.udalost(UdalostTitulkov::Nove(None)).is_some());
    assert!(t.text_na_obrazovke().is_empty());
    assert_eq!(t.dalsia_zmena_ms(), None);
}

fn v_bezpecnej_ploche(m: &Meranie) -> bool {
    m.x >= TV_OKRAJ_X_BEZ_OREZANIA - 0.5
        && m.x + m.w <= 1920.0 - TV_OKRAJ_X_BEZ_OREZANIA + 0.5
        && m.y >= TV_OKRAJ_Y_BEZ_OREZANIA - 0.5
        && m.y + m.h <= 1080.0 - TV_OKRAJ_Y_BEZ_OREZANIA + 0.5
}

#[test]
fn poloha_dole_nad_osd_a_podla_webvtt() {
    let mut t = titulky(StupnicaTv::REFERENCNA);
    cas(&mut t, 1000);
    let m = merania(&t, 0);
    assert_eq!(m.len(), 1);
    let dole = m[0].y + m[0].h;
    assert!(
        dole > 1080.0 - TV_OKRAJ_Y_BEZ_OREZANIA - 60.0 && dole <= 1080.0 - TV_OKRAJ_Y_BEZ_OREZANIA,
        "dole v bezpečnej ploche: {dole}"
    );
    assert!((m[0].x + m[0].w / 2.0 - 960.0).abs() < 2.0, "v strede");
    // zobrazené OSD – titulky nad jeho panelom; tá istá hodnota znova nič neprekreslí
    let mut osd = OsdS3::z_udajov(
        StupnicaTv::REFERENCNA,
        UdajeOsd { nazov: "Film".into(), dlzka_ms: 5_400_000, ..Default::default() },
    );
    osd.udalost(UdalostOsd::Kluc(Kluc::Dole));
    let hore_osd = osd.horny_okraj().expect("OSD viditeľné");
    assert!(t.udalost(UdalostTitulkov::Osd(Some(hore_osd))).is_some());
    assert_eq!(t.udalost(UdalostTitulkov::Osd(Some(hore_osd))), None);
    let m = merania(&t, 0);
    assert!(m[0].y + m[0].h < hore_osd, "nad OSD");
    // line:0 – hore v bezpečnej ploche
    t.udalost(UdalostTitulkov::Osd(None));
    cas(&mut t, 5000);
    let m = merania(&t, 0);
    assert!(m[0].y < TV_OKRAJ_Y_BEZ_OREZANIA + 40.0 && m[0].y >= TV_OKRAJ_Y_BEZ_OREZANIA, "hore: {}", m[0].y);
    // line:-1 position:10% align:start size:40% – vľavo dole, zalomené do 40 % šírky
    cas(&mut t, 7000);
    let m = merania(&t, 0);
    assert!(m.len() >= 2, "zalomené: {}", m.len());
    for r in &m {
        // oblasť od 10 % šírky (192 bodov), šírka 40 %; riadky zarovnané na začiatok
        assert!(r.x > 192.0 && r.x < 192.0 + 40.0, "vľavo od 10 %: {}", r.x);
        assert!(r.x + r.w <= 192.0 + 0.4 * 1920.0, "v 40 %: {}", r.x + r.w);
        assert!(v_bezpecnej_ploche(r));
    }
    assert!(
        m.iter().map(|r| r.y + r.h).fold(0.0, f32::max) > 1080.0 - TV_OKRAJ_Y_BEZ_OREZANIA - 60.0,
        "dole"
    );
}

#[test]
fn ass_ciselnica() {
    let ass = "[Script Info]\nScriptType: v4.00+\nPlayResX: 1920\nPlayResY: 1080\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, Alignment, MarginL, MarginR, MarginV\nStyle: Default,Arial,48,&H00FFFFFF,2,10,10,10\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\an8}Hore v strede\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\an1}Vľavo dole\n";
    let mut t = TitulkyS3::nove(StupnicaTv::REFERENCNA);
    t.udalost(UdalostTitulkov::Nove(Some(Box::new(rozober(ass.as_bytes()).unwrap()))));
    cas(&mut t, 1500);
    let m = merania(&t, 0);
    let hore = m.iter().find(|m| m.co.contains("Hore")).expect("hore");
    let vlavo = m.iter().find(|m| m.co.contains("Vľavo")).expect("vľavo");
    assert!(hore.y < 200.0 && (hore.x + hore.w / 2.0 - 960.0).abs() < 2.0);
    assert!(vlavo.y > 900.0 && vlavo.x < 400.0);
}

#[test]
fn citatelne_pri_kazdej_velkosti_nad_bielym_aj_ciernym() {
    let velkosti = if cfg!(target_arch = "x86_64") {
        VelkostPisma::VSETKY.to_vec()
    } else {
        vec![VelkostPisma::Najvacsie]
    };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let mut t = titulky(st);
        for ms in [2600, 7000, 9000] {
            cas(&mut t, ms);
            for pod in [0x000000, 0xFFFFFF] {
                let meno = format!("{} {ms} ms nad #{pod:06X}", vp.text());
                let m = merania(&t, pod);
                if m.is_empty() {
                    chyby.push(format!("{meno}: nič"));
                }
                for r in &m {
                    if r.najmensi < 4.5 - 1e-6 {
                        chyby.push(format!("{meno}: „{}“ {:.2} : 1", r.co, r.najmensi));
                    }
                    if r.velkost + 1e-3 < st.popis.velkost {
                        chyby.push(format!("{meno}: „{}“ menší ako popis", r.co));
                    }
                    if !v_bezpecnej_ploche(r) {
                        chyby.push(format!("{meno}: „{}“ mimo bezpečnej plochy", r.co));
                    }
                }
                for (i, a) in m.iter().enumerate() {
                    for b in &m[i + 1..] {
                        if a.x < b.x + b.w - 0.5
                            && a.x + a.w > b.x + 0.5
                            && a.y < b.y + b.h
                            && a.y + a.h > b.y
                        {
                            chyby.push(format!("{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co));
                        }
                    }
                }
            }
        }
    }
    chyby.dedup();
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

#[test]
fn prekreslenie_len_zmien() {
    let mut t = titulky(StupnicaTv::REFERENCNA);
    let mut pred = t.kresli(&v(), 1.0, 0).p;
    for ms in [500, 1000, 2000, 2600, 3500, 4100, 5000, 6200, 7000, 9000, 9500, 12000] {
        let o = cas(&mut t, ms);
        let po = t.kresli(&v(), 1.0, 0).p;
        for (i, (a, b)) in pred.body.iter().zip(&po.body).enumerate() {
            if a != b {
                let (x, y) = ((i % 1920) as f32 + 0.5, (i / 1920) as f32 + 0.5);
                let o = o.unwrap_or_else(|| panic!("{ms} ms: zmena bez prekreslenia"));
                assert!(
                    x >= o.x && x <= o.x + o.w && y >= o.y && y <= o.y + o.h,
                    "{ms} ms: bod {x},{y} mimo {o:?}"
                );
            }
        }
        pred = po;
    }
}

#[test]
fn rovina_spolu_s_osd() {
    let st = StupnicaTv::REFERENCNA;
    let mut t = titulky(st);
    cas(&mut t, 1000);
    let mut osd =
        OsdS3::z_udajov(st, UdajeOsd { nazov: "Film".into(), dlzka_ms: 5_400_000, ..Default::default() });
    osd.udalost(UdalostOsd::Kluc(Kluc::Dole));
    t.udalost(UdalostTitulkov::Osd(osd.horny_okraj()));
    let v = v();
    let rovina = argb_roviny(1.0, |k| {
        osd.kresli_do(k, &v);
        t.kresli_do(k, &v);
    });
    // clona OSD titulky nestmaví: text je biely aj v spoločnej rovine
    merat_kontrast(true);
    let mut k = osd.kresli(&v, 1.0, 0xFFFFFF);
    t.kresli_do(&mut k, &v);
    merat_kontrast(false);
    let spolu = k.merania.take().unwrap_or_default();
    let text = spolu.iter().find(|m| m.co.contains("Prvý")).expect("titulok");
    assert_eq!(text.farba, 0xFFFFFF);
    assert!(text.najmensi >= 4.5, "kontrast nad OSD clonou {:.2}", text.najmensi);
    // podklad titulkov je polopriehľadný (≈ 75 %), text nepriehľadný, nad titulkami film bez clony
    let m = merania(&t, 0);
    let (x, y) = ((m[0].x - 4.0) as usize, (m[0].y + m[0].h / 2.0) as usize);
    let a = rovina[y * 1920 + x] >> 24;
    assert!(a >= 185, "podklad kryje aspoň 73 %: α {a}");
    assert_eq!(rovina[100 * 1920 + 960] >> 24, 0);
}
