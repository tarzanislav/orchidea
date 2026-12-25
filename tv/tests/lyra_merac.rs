//! **H433 – LÝRA – okno merača a vizualizér** (L6, L7): ovládanie, čísla (desatinná čiarka, mínus), texty
//! ladenia vo všetkých stavoch; čitateľnosť okna pri 3 televízoroch × 4 veľkostiach písma × 3 jazykoch (text
//! v bezpečnej ploche, nie menší ako popis, bez prekrytia, kontrast); stmavený obraz; vizualizácie na plátne
//! 480 × 270: stĺpce najviac 25 % plochy, žiadne záblesky nad hranicou ITU-R BT.1702-3 pri údere 4× za sekundu,
//! posun proti vypáleniu, rovnaký vstup = rovnaký obraz, prevod do RGB565.

use lyra_ladenie::vizualizacia::{NAJVIAC_ZABLESKOV_ZA_S, PocitadloZablesku};
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::lyra::merac::{DNO_DB, PASIEM, cislo};
use orchidea_tv::lyra::vizualizer::{NAJVYSSI_STLPEC, SIRKA, VYSKA, do_rgb565};
use orchidea_tv::lyra::{
    IstotaLadenia, OknoMeraca, PohladZvuku, PrikazMeraca, UdajeMeraca, UdajeVizualizacie, Vizualizer,
};
use orchidea_tv::texty::{self, Jazyk};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(sw: u8, sh: u8, vp: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp))
}

fn plne_udaje(spicka: f64) -> UdajeMeraca {
    let mut u = UdajeMeraca {
        zdroj: Some((442.4, IstotaLadenia::Presne)),
        preladenie: true,
        vystup_hz: Some(432.0),
        hlasitost_s: Some(-19.1),
        hlasitost_i: Some(-18.4),
        spicka_dbtp: Some(spicka),
        zisk_db: Some(-7.2),
        ..UdajeMeraca::default()
    };
    for i in 0..PASIEM {
        u.pasma_db[i] = -6.0 - 2.5 * i as f32;
        u.bodky_db[i] = u.pasma_db[i] + 4.0;
    }
    u
}

#[test]
fn ovladanie_cisla_a_texty_ladenia() {
    let mut o = OknoMeraca::nove(stupnica(95, 54, VelkostPisma::Bezne), "Stanica", "AAC 160 kb/s");
    assert_eq!(o.kluc(Kluc::Ok), Some(PrikazMeraca::DalsiPohlad));
    assert_eq!(o.kluc(Kluc::Spat), Some(PrikazMeraca::Zavriet));
    assert_eq!(o.kluc(Kluc::Vlavo), None);
    assert_eq!(cislo(-7.24, 1, Jazyk::Sk), "–7,2");
    assert_eq!(cislo(442.36, 1, Jazyk::En), "442.4");
    assert_eq!(cislo(-0.04, 1, Jazyk::Cs), "0,0", "záporná nula bez mínusu");
    assert_eq!(cislo(432.0, 0, Jazyk::Sk), "432");
    // stavy ladenia
    assert_eq!(o.texty_ladenia(Jazyk::Sk), [texty::text(Jazyk::Sk, "lyra.merac.ladenie_meria")]);
    assert!(
        o.nastav_udaje(UdajeMeraca { zdroj: Some((440.3, IstotaLadenia::Neurcene)), ..Default::default() })
    );
    assert_eq!(o.texty_ladenia(Jazyk::Sk), ["Ladenie: nedá sa určiť"]);
    o.nastav_udaje(UdajeMeraca { zdroj: Some((440.3, IstotaLadenia::Priblizne)), ..Default::default() });
    assert_eq!(o.texty_ladenia(Jazyk::Sk), ["Ladenie: ≈ 440,3 Hz"]);
    let u = plne_udaje(-2.3);
    assert!(o.nastav_udaje(u.clone()));
    assert!(!o.nastav_udaje(u), "rovnaké údaje = bez prekreslenia");
    assert_eq!(o.texty_ladenia(Jazyk::Sk), ["Ladenie: 442,4 Hz", "po prevode 432,0 Hz"]);
    assert_eq!(o.texty_ladenia(Jazyk::En), ["Tuning: 442.4 Hz", "after conversion 432.0 Hz"]);
    assert_eq!(o.text_hlasitosti(Jazyk::Sk), "Hlasitosť S: –19,1 LUFS");
    assert_eq!(o.texty_cisel(Jazyk::Sk), ["I –18,4 LUFS", "špička –2,3 dBTP", "zisk –7,2 dB"]);
    assert!(o.nastav_skladbu("Iná", "MP3 128 kb/s"));
    assert!(!o.nastav_skladbu("Iná", "MP3 128 kb/s"));
}

/// Stavy okna na kreslenie: (meno, údaje, text, ktorý musí byť na obraze).
fn stavy() -> Vec<(&'static str, UdajeMeraca, &'static str)> {
    vec![
        ("meria", UdajeMeraca::default(), "lyra.merac.ladenie_meria"),
        ("plné", plne_udaje(-2.3), "lyra.merac.hlasitost"),
        ("špička nad –1", plne_udaje(0.4), "lyra.merac.spicka"),
        (
            "neurčené bez prevodu",
            UdajeMeraca {
                zdroj: Some((440.0, IstotaLadenia::Neurcene)),
                hlasitost_s: Some(-30.0),
                ..UdajeMeraca::default()
            },
            "lyra.merac.ladenie_neurcene",
        ),
    ]
}

#[test]
fn okno_merača_citatelne_pri_kazdej_velkosti_televizore_a_jazyku() {
    let televizory: &[(u8, u8)] = if PLNE { &[(70, 39), (95, 54), (143, 80)] } else { &[(95, 54)] };
    let okraj = (TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y);
    let mut chyby = Vec::new();
    for &(sw, sh) in televizory {
        for vp in VelkostPisma::VSETKY {
            let st = stupnica(sw, sh, vp);
            for (meno, u, kluc_textu) in stavy() {
                for j in Jazyk::VSETKY {
                    let n = format!("{sw}×{sh} {} {meno} {}", vp.text(), j.kod());
                    let mut o = OknoMeraca::nove(
                        st,
                        "Dvořák – Slovanské tance, op. 46 · dlhý názov skladby",
                        "AAC 160 kb/s",
                    );
                    o.nastav_udaje(u.clone());
                    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                    merat_kontrast(true);
                    let mut k = o.kresli(&v, 1.0);
                    merat_kontrast(false);
                    assert_eq!((k.p.sirka, k.p.vyska), (st.sirka_plochy.round() as usize, 1080), "{n}");
                    let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
                    for x in &merania {
                        if let Some(min) = pozadovany_kontrast(&NOC, x, true)
                            && x.najmensi + 1e-6 < min
                        {
                            chyby.push(format!("{n}: „{}“ {:.2} : 1, treba {min}", x.co, x.najmensi));
                        }
                    }
                    let texty_obrazu: Vec<&Meranie> =
                        merania.iter().filter(|x| !x.ikona && !x.co.trim().is_empty()).collect();
                    for x in &texty_obrazu {
                        let v_ploche = x.x >= okraj.0 - 0.5
                            && x.x + x.w <= st.sirka_plochy - okraj.0 + 0.5
                            && x.y >= okraj.1 - 0.5
                            && x.y + x.h <= 1080.0 - okraj.1 + 0.5;
                        if !v_ploche {
                            chyby.push(format!(
                                "{n}: „{}“ mimo bezpečnej plochy {:?}",
                                x.co,
                                (x.x, x.y, x.w, x.h)
                            ));
                        }
                        if x.velkost + 1e-3 < st.popis.velkost {
                            chyby.push(format!("{n}: „{}“ menší ako popis", x.co));
                        }
                    }
                    for (i, a) in texty_obrazu.iter().enumerate() {
                        for b in &texty_obrazu[i + 1..] {
                            if a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y {
                                chyby.push(format!("{n}: „{}“ sa prekrýva s „{}“", a.co, b.co));
                            }
                        }
                    }
                    // povinný text (začiatok – dlhý sa môže skrátiť) a nápoveda
                    let zaciatok: String = texty::text(j, kluc_textu).chars().take(5).collect();
                    if !texty_obrazu.iter().any(|x| x.co.contains(&zaciatok)) {
                        chyby.push(format!("{n}: chýba „{}“", texty::text(j, kluc_textu)));
                    }
                    if !texty_obrazu.iter().any(|x| x.co == texty::text(j, "lyra.napoveda.merac")) {
                        chyby.push(format!("{n}: chýba nápoveda"));
                    }
                    // stmavený obraz: priemerný jas nízky (chladný systém, nič nesvieti naplno)
                    let jas: u64 =
                        k.p.body
                            .iter()
                            .map(|b| {
                                u64::from((b >> 16) & 0xFF) + u64::from((b >> 8) & 0xFF) + u64::from(b & 0xFF)
                            })
                            .sum();
                    let priemer = jas / (3 * k.p.body.len() as u64);
                    if priemer > 40 {
                        chyby.push(format!("{n}: priemerný jas {priemer} > 40"));
                    }
                }
            }
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{} chýb:\n{}", chyby.len(), chyby.join("\n"));
}

#[test]
fn pohlady_dokola_a_zhasnute_nekresli() {
    let mut v = Vizualizer::default();
    assert_eq!(v.pohlad(), PohladZvuku::Zhasnute, "predvolene zhasnutý obraz");
    let poradie: Vec<PohladZvuku> = (0..4).map(|_| v.dalsi()).collect();
    assert_eq!(
        poradie,
        [PohladZvuku::Merac, PohladZvuku::Stlpce, PohladZvuku::Krivka, PohladZvuku::Zhasnute]
    );
    let u = UdajeVizualizacie::default();
    assert!(v.kresli(&NOC, &u).is_none());
    assert!(Vizualizer::novy(PohladZvuku::Merac).kresli(&NOC, &u).is_none(), "merač kreslí OknoMeraca");
}

fn nepozadie(body: &[u32]) -> usize {
    let p = body[0];
    body.iter().filter(|&&b| b != p).count()
}

#[test]
fn stlpce_najviac_stvrtina_plochy_a_tlmeny_jas() {
    for t in TEMY {
        let v = Vizualizer::novy(PohladZvuku::Stlpce);
        let u = UdajeVizualizacie { pasma_db: [0.0; PASIEM], bodky_db: [0.0; PASIEM], vlna: Vec::new() };
        let k = v.kresli(t, &u).expect("stĺpce");
        assert_eq!((k.p.sirka, k.p.vyska), (SIRKA, VYSKA));
        let podiel = nepozadie(&k.p.body) as f64 / (SIRKA * VYSKA) as f64;
        assert!(podiel <= 0.25, "{}: stĺpce zaberajú {:.1} %", t.meno, podiel * 100.0);
        assert!(podiel > 0.2, "{}: stĺpce pri plnej úrovni {:.1} %", t.meno, podiel * 100.0);
        // tlmený jas: žiadny bod nad 75 % bielej
        let najjasnejsi =
            k.p.body.iter().map(|b| ((b >> 16) & 0xFF).max((b >> 8) & 0xFF).max(b & 0xFF)).max();
        assert!(najjasnejsi.unwrap_or(0) <= 192, "{}: najjasnejší bod {najjasnejsi:?}", t.meno);
    }
    assert!((NAJVYSSI_STLPEC as usize) < VYSKA / 2);
}

/// Jas snímky v cd/m² (relatívny jas podľa sRGB × 200 cd/m² biely televízor SDR).
fn jas_cd(body: &[u32]) -> f32 {
    let lin = |c: u32| {
        let v = c as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let s: f32 = body
        .iter()
        .map(|&b| 0.2126 * lin((b >> 16) & 0xFF) + 0.7152 * lin((b >> 8) & 0xFF) + 0.0722 * lin(b & 0xFF))
        .sum();
    200.0 * s / body.len() as f32
}

#[test]
fn uder_styrikrat_za_sekundu_nie_je_zablesk() {
    // najhorší prípad: všetky pásma skáču medzi tichom a plnou úrovňou 4× za sekundu (25 snímok/s, 5 s)
    for pohlad in [PohladZvuku::Stlpce, PohladZvuku::Krivka] {
        let v = Vizualizer::novy(pohlad);
        let mut pocitadlo = PocitadloZablesku::nove(25);
        let mut najviac = 0;
        for snimka in 0..125 {
            let uder = (snimka * 4 / 25) % 2 == 0;
            let db = if uder { 0.0 } else { DNO_DB };
            let vlna: Vec<f32> = (0..480).map(|i| if uder { (i as f32 * 0.2).sin() } else { 0.0 }).collect();
            let u = UdajeVizualizacie { pasma_db: [db; PASIEM], bodky_db: [db; PASIEM], vlna };
            let k = v.kresli(&NOC, &u).unwrap();
            najviac = najviac.max(pocitadlo.pridaj(jas_cd(&k.p.body)));
        }
        assert!(najviac <= NAJVIAC_ZABLESKOV_ZA_S, "{pohlad:?}: {najviac} zábleskov za sekundu");
    }
}

#[test]
fn posun_proti_vypaleniu_stlmenie_a_rovnaky_obraz() {
    let mut u = UdajeVizualizacie::default();
    for i in 0..PASIEM {
        u.pasma_db[i] = -10.0 - 2.0 * i as f32;
        u.bodky_db[i] = u.pasma_db[i] + 3.0;
    }
    u.vlna = (0..480).map(|i| (i as f32 * 0.05).sin() * 0.7).collect();
    for pohlad in [PohladZvuku::Stlpce, PohladZvuku::Krivka] {
        let mut v = Vizualizer::novy(pohlad);
        let a = v.kresli(&NOC, &u).unwrap().p.body;
        assert_eq!(a, v.kresli(&NOC, &u).unwrap().p.body, "{pohlad:?}: rovnaký vstup = rovnaký obraz");
        v.nastav_minutu(1);
        let b = v.kresli(&NOC, &u).unwrap().p.body;
        assert_ne!(a, b, "{pohlad:?}: posun po minúte");
        assert!(
            nepozadie(&a).abs_diff(nepozadie(&b)) * 50 < nepozadie(&a),
            "{pohlad:?}: posun nemení kresbu"
        );
        v.nastav_minutu(8);
        assert_eq!(v.kresli(&NOC, &u).unwrap().p.body, a, "{pohlad:?}: po 8 minútach späť");
        v.stlm(true);
        let stlmeny = v.kresli(&NOC, &u).unwrap();
        assert!(jas_cd(&stlmeny.p.body) < jas_cd(&a), "{pohlad:?}: stlmenie");
        let rgb = do_rgb565(&stlmeny);
        assert_eq!(rgb.len(), SIRKA * VYSKA);
        assert_eq!(do_rgb565(&orchidea_vzhlad::kreslic::Kreslic::novy(1.0, 1.0, 1.0, 0xFFFFFF)), [0xFFFF]);
    }
}
