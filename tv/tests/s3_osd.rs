//! Ovládanie prehrávania (OSD) pre film zo servera médií S3 – klávesy (skryté aj zobrazené OSD, časová os,
//! tlačidlá, zoznam stôp), samoskrytie, prekreslenie len zmien (pri behu len riadok času); text v bezpečnej
//! ploche, nie menší ako popis, bez prekrytia, s kontrastom nad bielym aj čiernym filmom; jeden rámik; rovina
//! ARGB s predvynásobenou priehľadnosťou zložená nad obrazom dá to isté ako kreslenie priamo nad ním.

use lyra_s3::typy::{DruhUseku, Plan, Usek, rozober_plan};
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{
    KapitolaOsd, OdpocetOsd, OsdS3, PrikazOsd, StopaTitulkovOsd, StopaZvukuOsd, TlacidloOsd, UdajeOsd,
    UdalostOsd, ZonaOsd,
};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

/// Plán dielu seriálu: 47 min, úvod 1:00–2:10, dve hrateľné zvukové stopy (+ jedna nehrateľná), troje titulky,
/// ďalší diel.
fn plan() -> Plan {
    rozober_plan(
        r#"{"method":"direct","url":"/p/1","duration_ms":2820000,"resume_ms":0,
        "audio":{"mode":"copy","source_stream":1},
        "audio_options":[
          {"stream":1,"playable":"direct","codec":"eac3","channels":6,"language":"eng","title":""},
          {"stream":2,"playable":"transcode","codec":"ac3","channels":2,"language":"ces"},
          {"stream":3,"playable":"no","codec":"dts","channels":6,"language":"eng"},
          {"stream":4,"playable":"direct","codec":"aac","channels":2,"language":"eng","title":"Režisérsky komentár s hosťami z celého štábu","is_commentary":true}],
        "subtitles":[
          {"id":"emb_1_3","format":"webvtt","delivery":"external","language":"slk","selected":true},
          {"id":"emb_1_4","format":"webvtt","delivery":"external","language":"eng","is_sdh":true},
          {"id":"ext_9","format":"webvtt","delivery":"external","language":"ces","is_forced":true}],
        "segments":[{"kind":"intro","start_ms":60000,"end_ms":130000},{"kind":"credits","start_ms":2700000}],
        "next_item_id":"d4"}"#
            .as_bytes(),
    )
    .unwrap()
}

/// OSD s kapitolami (jedna bez názvu, jedna s dlhým názvom).
fn s_kapitolami(st: StupnicaTv) -> OsdS3 {
    let mut u = UdajeOsd::z_planu("Hory nad mestom".into(), Some("S2 · D3 · Prvý sneh".into()), &plan());
    let k = |od_ms: u64, n: Option<&str>| KapitolaOsd { od_ms, nazov: n.map(Into::into) };
    u.kapitoly = vec![
        k(600_000, Some("Cesta do doliny")),
        k(0, Some("Úvod")),
        k(1_500_000, None),
        k(2_200_000, Some("Noc pod hrebeňom, keď sa všetko zmenilo a nikto nevedel, čo ďalej")),
    ];
    OsdS3::z_udajov(st, u)
}

fn osd(st: StupnicaTv) -> OsdS3 {
    OsdS3::nove(st, "Hory nad mestom".into(), Some("S2 · D3 · Prvý sneh".into()), &plan())
}

fn k(o: &mut OsdS3, kl: Kluc) -> Option<PrikazOsd> {
    o.udalost(UdalostOsd::Kluc(kl)).prikaz
}

fn stav(o: &mut OsdS3, poloha_ms: u64, pauza: bool) -> orchidea_tv::s3::OdozvaOsd {
    o.udalost(UdalostOsd::Stav { poloha_ms, dlzka_ms: 2_820_000, pauza })
}

fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
        && x + w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
        && y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
        && y + h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5
}

#[test]
fn skryte_osd_klavesy() {
    let mut o = osd(StupnicaTv::REFERENCNA);
    assert!(!o.viditelne());
    stav(&mut o, 600_000, false);
    assert_eq!(k(&mut o, Kluc::Spat), Some(PrikazOsd::Koniec));
    assert!(!o.viditelne());
    assert_eq!(k(&mut o, Kluc::Vpravo), Some(PrikazOsd::Posun(610_000)));
    assert!(o.viditelne());
    let mut o = osd(StupnicaTv::REFERENCNA);
    stav(&mut o, 5_000, false);
    assert_eq!(k(&mut o, Kluc::Vlavo), Some(PrikazOsd::Posun(0)), "späť nie pred začiatok");
    // H119 (vlastník 8. 12., bod 10): OK, ▲ a ◀ ▶ ukážu OSD so zameraním na časovej osi (◀ ▶ potom pretáča, OK =
    // Prehrať/Pozastaviť); ▼ a Ponuka pás tlačidiel (predtým vždy pás tlačidiel na Prehrať/Pozastaviť)
    let mut o = osd(StupnicaTv::REFERENCNA);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::PauzaPrepni));
    assert!(o.viditelne());
    assert_eq!(o.zameranie(), (ZonaOsd::Os, TlacidloOsd::PrehratPauza));
    let mut o = osd(StupnicaTv::REFERENCNA);
    assert_eq!(k(&mut o, Kluc::Dole), None);
    assert!(o.viditelne());
    assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::PrehratPauza));
    // dopredu nie za koniec (najviac sekundu pred ním)
    let mut o = osd(StupnicaTv::REFERENCNA);
    stav(&mut o, 2_815_000, false);
    assert_eq!(k(&mut o, Kluc::Vpravo), Some(PrikazOsd::Posun(2_819_000)));
}

/// **H119 (vlastník 8. 12. na 02, bod 10):** ◀ ▶ počas prehrávania → OSD so zameraním na časovej osi, OK =
/// Prehrať/Pozastaviť, ▼ = pás tlačidiel (Zvuk, Titulky, Kapitoly …), ▲ späť na os. Pretáčanie hostiteľa
/// (`pretacanie`) ukáže zbieraný cieľ na osi (bod a bublina), OSD sa medzitým neskryje; po posune cieľ zmizne.
#[test]
fn h119_zameranie_osi_a_pretacanie() {
    let mut o = osd(StupnicaTv::REFERENCNA);
    stav(&mut o, 600_000, false);
    assert_eq!(k(&mut o, Kluc::Vpravo), Some(PrikazOsd::Posun(610_000)));
    assert_eq!(o.zameranie().0, ZonaOsd::Os, "◀ ▶ = časová os");
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::PauzaPrepni), "OK na osi = Prehrať/Pozastaviť");
    k(&mut o, Kluc::Dole);
    assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::PrehratPauza), "▼ = pás tlačidiel");
    while o.zameranie().1 != TlacidloOsd::Zvuk {
        k(&mut o, Kluc::Vpravo);
    }
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie().0, ZonaOsd::Os, "▲ späť na os");
    k(&mut o, Kluc::Spat);
    assert!(!o.viditelne());
    // H421: ▲ pri skrytom OSD = okno Zvuk a titulky; panel s časovou osou bez akcie ukáže Info
    let mut o = osd(StupnicaTv::REFERENCNA);
    k(&mut o, Kluc::Hore);
    assert_eq!((o.viditelne(), o.zameranie().0), (true, ZonaOsd::ZvukTitulky));
    let mut o = osd(StupnicaTv::REFERENCNA);
    o.udalost(UdalostOsd::Info);
    assert_eq!((o.viditelne(), o.zameranie().0), (true, ZonaOsd::Os));
    // pretáčanie hostiteľa: skryté OSD sa ukáže na osi s cieľom
    let mut o = osd(StupnicaTv::REFERENCNA);
    o.udalost(UdalostOsd::Cas(1_000));
    stav(&mut o, 600_000, false);
    let r = o.pretacanie(Some(640_000)).expect("ukáže sa – prekresliť");
    assert!(r.w > 0.0 && r.h > 0.0);
    assert_eq!((o.viditelne(), o.zameranie().0, o.ciel_ms()), (true, ZonaOsd::Os, Some(640_000)));
    assert_eq!(o.pretacanie(Some(640_000)), None, "bez zmeny nič");
    assert!(o.pretacanie(Some(700_000)).is_some(), "ďalší krok – os sa prekreslí");
    stav(&mut o, 601_000, false);
    assert_eq!(o.ciel_ms(), Some(700_000), "film hrá – cieľ ostáva");
    o.udalost(UdalostOsd::Cas(30_000));
    assert!(o.viditelne(), "kým sa zbiera, OSD sa neskryje");
    assert!(o.pretacanie(None).is_some(), "posun – cieľ preč");
    assert_eq!(o.ciel_ms(), None);
    assert_eq!(o.pretacanie(None), None);
    o.udalost(UdalostOsd::Cas(36_000));
    assert!(!o.viditelne(), "5 s po poslednom kroku sa skryje");
    // z pásu tlačidiel ide pretáčanie (⏩) na os; otvorený zoznam ostáva
    let mut o = osd(StupnicaTv::REFERENCNA);
    k(&mut o, Kluc::Dole);
    assert!(o.pretacanie(Some(10_000)).is_some());
    assert_eq!(o.zameranie().0, ZonaOsd::Os);
    o.pretacanie(None);
    k(&mut o, Kluc::Dole);
    while o.zameranie().1 != TlacidloOsd::Zvuk {
        k(&mut o, Kluc::Vpravo);
    }
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zameranie().0, ZonaOsd::Zvuk);
    assert_eq!(o.pretacanie(Some(20_000)), None);
    assert_eq!((o.zameranie().0, o.ciel_ms()), (ZonaOsd::Zvuk, None));
}

#[test]
fn samoskrytie_len_pri_behu() {
    let mut o = osd(StupnicaTv::REFERENCNA);
    o.udalost(UdalostOsd::Cas(1_000));
    k(&mut o, Kluc::Dole);
    o.udalost(UdalostOsd::Cas(5_900));
    assert!(o.viditelne());
    let odozva = o.udalost(UdalostOsd::Cas(6_000));
    assert!(!o.viditelne());
    assert!(odozva.prekresli.is_some(), "skrytie prekreslí rovinu");
    // pri pauze ostáva
    k(&mut o, Kluc::Dole);
    stav(&mut o, 0, true);
    o.udalost(UdalostOsd::Cas(60_000));
    assert!(o.viditelne());
    // kláves odloží skrytie
    stav(&mut o, 0, false);
    o.udalost(UdalostOsd::Cas(61_000));
    assert!(!o.viditelne(), "po pauze sa skryje, keď už 5 s nik nestlačil");
    k(&mut o, Kluc::Dole);
    o.udalost(UdalostOsd::Cas(64_000));
    k(&mut o, Kluc::Vlavo);
    o.udalost(UdalostOsd::Cas(68_000));
    assert!(o.viditelne());
    o.udalost(UdalostOsd::Cas(69_000));
    assert!(!o.viditelne());
    // otvorený zoznam stôp sa sám nezatvorí
    k(&mut o, Kluc::Dole);
    while o.zameranie().1 != TlacidloOsd::Titulky {
        k(&mut o, Kluc::Vpravo);
    }
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zameranie().0, ZonaOsd::Titulky);
    o.udalost(UdalostOsd::Cas(200_000));
    assert!(o.viditelne());
}

#[test]
fn casova_os_posun_a_tlacidla() {
    let mut o = osd(StupnicaTv::REFERENCNA);
    stav(&mut o, 30_000, false);
    k(&mut o, Kluc::Dole);
    // mimo úvodu: Ďalší diel, ±10 s, Prehrať/Pozastaviť, Zvuk (3 hrateľné stopy), Titulky
    assert_eq!(
        o.tlacidla(),
        [
            TlacidloOsd::DalsiDiel,
            TlacidloOsd::Spat10,
            TlacidloOsd::PrehratPauza,
            TlacidloOsd::Dopredu10,
            TlacidloOsd::Zvuk,
            TlacidloOsd::Titulky
        ]
    );
    k(&mut o, Kluc::Vlavo);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::Posun(20_000)));
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Vpravo);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::Posun(40_000)));
    // na kraji radu šípka nič nerobí
    for _ in 0..10 {
        k(&mut o, Kluc::Vlavo);
    }
    assert_eq!(o.zameranie().1, TlacidloOsd::DalsiDiel);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::DalsiDiel));
    // časová os: výber cieľa šípkami, OK posunie, Späť zruší výber
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie().0, ZonaOsd::Os);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::PauzaPrepni), "OK bez výberu = pauza");
    for _ in 0..3 {
        k(&mut o, Kluc::Vpravo);
    }
    assert_eq!(o.ciel_ms(), Some(60_000));
    stav(&mut o, 31_000, false);
    assert_eq!(o.ciel_ms(), Some(60_000), "beh filmu cieľ nemení");
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::Posun(60_000)));
    assert_eq!(o.ciel_ms(), None);
    k(&mut o, Kluc::Vlavo);
    k(&mut o, Kluc::Spat);
    assert_eq!(o.ciel_ms(), None);
    assert!(o.viditelne());
    k(&mut o, Kluc::Spat);
    assert!(!o.viditelne(), "druhé Späť skryje OSD");
    // v úvode pribudne Preskočiť úvod – OK skočí na koniec úvodu
    stav(&mut o, 75_000, false);
    k(&mut o, Kluc::Dole);
    assert_eq!(o.tlacidla()[0], TlacidloOsd::Preskocit);
    for _ in 0..10 {
        k(&mut o, Kluc::Vlavo);
    }
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::Posun(130_000)));
    // po úvode tlačidlo zmizne a zameranie prejde na Prehrať/Pozastaviť
    stav(&mut o, 130_000, false);
    assert_eq!(o.tlacidla()[0], TlacidloOsd::DalsiDiel);
    assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::PrehratPauza));
}

#[test]
fn zoznam_stop() {
    let mut o = osd(StupnicaTv::REFERENCNA);
    k(&mut o, Kluc::Dole);
    while o.zameranie().1 != TlacidloOsd::Zvuk {
        k(&mut o, Kluc::Vpravo);
    }
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zameranie().0, ZonaOsd::Zvuk);
    // stopy: 1 (vybraná podľa plánu), 2, 4 (nehrateľná 3 vynechaná); začína sa na vybranej
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Dole);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::Zvuk(Some(4))));
    assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::Zvuk));
    // znova otvorený zoznam začína na novej voľbe
    k(&mut o, Kluc::Ok);
    k(&mut o, Kluc::Hore);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::Zvuk(Some(2))));
    // titulky: Vypnuté, slovenské (vybrané), anglické SDH, české vynútené
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Ok);
    k(&mut o, Kluc::Hore);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::Titulky(None)));
    k(&mut o, Kluc::Ok);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Dole);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::Titulky(Some("emb_1_4".into()))));
    // Späť zatvorí zoznam bez zmeny
    k(&mut o, Kluc::Ok);
    k(&mut o, Kluc::Dole);
    assert_eq!(k(&mut o, Kluc::Spat), None);
    assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::Titulky));
    assert!(o.viditelne());
}

#[test]
fn jedna_stopa_bez_tlacidla_zvuku() {
    let p = rozober_plan(
        br#"{"method":"direct","duration_ms":5400000,
        "audio_options":[{"stream":1,"playable":"direct","codec":"aac","channels":2}]}"#,
    )
    .unwrap();
    let mut o = OsdS3::nove(StupnicaTv::REFERENCNA, "Film".into(), None, &p);
    k(&mut o, Kluc::Dole);
    assert_eq!(o.tlacidla(), [TlacidloOsd::Spat10, TlacidloOsd::PrehratPauza, TlacidloOsd::Dopredu10]);
}

/// Stavy na kreslenie: panel (v úvode, so zameraným Preskočiť), časová os s cieľom posunu, zoznam zvuku,
/// zoznam titulkov.
fn stavy(st: StupnicaTv) -> Vec<(&'static str, OsdS3)> {
    let mut panel = osd(st);
    stav(&mut panel, 75_000, true);
    // H194: rozlíšenie videa naľavo od tlačidiel prehrávania (malým písmom) – v kontrole čitateľnosti aj prekrytia
    panel.nastav_obraz(Some((1920, 1072)));
    k(&mut panel, Kluc::Dole);
    for _ in 0..10 {
        k(&mut panel, Kluc::Vlavo);
    }
    let mut os = osd(st);
    stav(&mut os, 1_234_000, false);
    k(&mut os, Kluc::Dole);
    k(&mut os, Kluc::Hore);
    for _ in 0..30 {
        k(&mut os, Kluc::Vpravo);
    }
    let mut zvuk = osd(st);
    k(&mut zvuk, Kluc::Dole);
    while zvuk.zameranie().1 != TlacidloOsd::Zvuk {
        k(&mut zvuk, Kluc::Vpravo);
    }
    k(&mut zvuk, Kluc::Ok);
    k(&mut zvuk, Kluc::Dole);
    let mut titulky = osd(st);
    k(&mut titulky, Kluc::Dole);
    while titulky.zameranie().1 != TlacidloOsd::Titulky {
        k(&mut titulky, Kluc::Vpravo);
    }
    k(&mut titulky, Kluc::Ok);
    let mut kapitoly = s_kapitolami(st);
    stav(&mut kapitoly, 1_600_000, false);
    k(&mut kapitoly, Kluc::Dole);
    while kapitoly.zameranie().1 != TlacidloOsd::Kapitoly {
        k(&mut kapitoly, Kluc::Vpravo);
    }
    k(&mut kapitoly, Kluc::Ok);
    // H215: odpočet ďalšieho dielu (tlačidlo „Ďalší diel o 7 s“ zamerané)
    let mut odpocet = s_odpoctom(st);
    stav(&mut odpocet, 2_703_000, false);
    // H222: otázka „Pozeráš ešte?“ namiesto odpočtu (5. diel bez klávesu)
    let mut otazka = s_otazkou(st);
    stav(&mut otazka, 2_703_000, false);
    // H421: okno Zvuk a titulky – zameraný stĺpec zvuku (▲) a titulkov (▲ ▶ ▼)
    let mut zt_zvuk = osd(st);
    k(&mut zt_zvuk, Kluc::Hore);
    k(&mut zt_zvuk, Kluc::Dole);
    let mut zt_titulky = osd(st);
    for kl in [Kluc::Hore, Kluc::Vpravo, Kluc::Dole] {
        k(&mut zt_titulky, kl);
    }
    vec![
        ("panel", panel),
        ("os", os),
        ("zvuk", zvuk),
        ("titulky", titulky),
        ("kapitoly", kapitoly),
        ("odpočet", odpocet),
        ("otázka", otazka),
        ("zvuk a titulky", zt_zvuk),
        ("zvuk a titulky – titulky", zt_titulky),
    ]
}

/// **H215:** OSD dielu s automatickým ďalším dielom (Seriály: Inteligentne) – záverečné titulky od 2 700 s.
fn s_odpoctom(st: StupnicaTv) -> OsdS3 {
    OsdS3::z_udajov(st, UdajeOsd { dalsi_automaticky: true, ..udaje_bez_planu() })
}

/// **H222:** OSD 5. dielu za sebou bez klávesu (Seriály: Inteligentne) – namiesto odpočtu otázka.
fn s_otazkou(st: StupnicaTv) -> OsdS3 {
    OsdS3::z_udajov(st, UdajeOsd { dalsi_automaticky: true, pozeras_este: true, ..udaje_bez_planu() })
}

/// **H222 (vlastník 11. 12.):** po 5 dieloch bez klávesu sa namiesto odpočtu ukáže „Pozeráš ešte?“ – OK =
/// Pokračovať (ďalší diel hneď), Späť = Skončiť (film končí); bez odpovede ostane (neskryje sa) a ďalší diel sám
/// nepôjde; šípky nič. Kláves počas dielu otázku zruší – na konci odpočet ako inak. Stop otázku zruší, posun späť
/// pred záver ju vráti do čakania. Počítadlo dielov: 5. diel bez klávesu, kláves odznova, nový prehrávač toho istého
/// dielu ho nemení; Bez prestávky a Vypnuté nikdy.
#[test]
fn h222_pozeras_este_po_5_dieloch() {
    use orchidea_tv::s3::{DIELOV_DO_OTAZKY, PocitadloDielov, VolbaSerialov};
    let st = StupnicaTv::REFERENCNA;
    let mut o = s_otazkou(st);
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Caka));
    let z = stav(&mut o, 2_700_500, false);
    assert!(z.prekresli.is_some() && z.prikaz.is_none() && o.viditelne(), "otázka sa ukáže");
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Otazka));
    assert_eq!(o.odpocet_s(), None, "odpočet nebeží");
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    merat_kontrast(true);
    let mut kr = o.kresli(&v, 1.0, 0);
    merat_kontrast(false);
    let t: Vec<String> = kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
    for x in ["Pozeráš ešte?", "Pokračovať (OK)", "Skončiť (Späť)"] {
        assert!(t.iter().any(|y| y == x), "{x}: {t:?}");
    }
    assert!(!t.iter().any(|y| y.starts_with("Ďalší diel o")), "{t:?}");
    // bez odpovede: ostane do konca dielu, ďalší diel sám nie, obraz OSD sa nemení (bez riadku času)
    for p in [2_711_000, 2_760_000, 2_819_000] {
        let z = stav(&mut o, p, false);
        assert_eq!((z.prikaz, z.prekresli), (None, None), "{p}");
    }
    o.udalost(UdalostOsd::Cas(600_000));
    assert!(o.viditelne() && o.odpocet() == Some(OdpocetOsd::Otazka), "neskryje sa");
    // šípky a Ponuka nič – otázka ostáva
    for kl in [Kluc::Vlavo, Kluc::Vpravo, Kluc::Hore, Kluc::Dole, Kluc::Ponuka] {
        assert_eq!(k(&mut o, kl), None);
    }
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Otazka));
    // kláves (napr. pauza) pri ukázanej otázke ju nezmení – odpovedá sa OK či Späť
    o.klaves_pouzivatela();
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Otazka));
    // OK = Pokračovať: ďalší diel hneď, raz
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::DalsiDiel));
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Hotovy));
    assert_eq!(stav(&mut o, 2_819_500, false).prikaz, None);
    // Späť = Skončiť: film končí, OSD preč
    let mut o = s_otazkou(st);
    stav(&mut o, 2_701_000, false);
    assert_eq!(k(&mut o, Kluc::Spat), Some(PrikazOsd::Koniec));
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Zruseny));
    assert!(!o.viditelne());
    // Stop (hostiteľ) zruší otázku; posun späť pred záver – čaká znova
    let mut o = s_otazkou(st);
    stav(&mut o, 2_701_000, false);
    o.zrus_odpocet();
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Zruseny));
    let mut o = s_otazkou(st);
    stav(&mut o, 2_701_000, false);
    stav(&mut o, 1_000_000, false);
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Caka));
    assert!(o.caka_otazka());
    // kláves počas dielu – na konci odpočet, nie otázka
    let mut o = s_otazkou(st);
    stav(&mut o, 1_500_000, false);
    assert!(o.caka_otazka());
    o.klaves_pouzivatela();
    assert!(!o.caka_otazka());
    stav(&mut o, 2_700_500, false);
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Bezi));
    assert_eq!(stav(&mut o, 2_710_500, false).prikaz, Some(PrikazOsd::DalsiDiel));
    // počítadlo dielov (proces Domova): 5 dielov bez klávesu → otázka na konci 5.
    let mut p = PocitadloDielov::default();
    let mut otazky = Vec::new();
    for _ in 0..6 {
        otazky.push(p.otazka(VolbaSerialov::Inteligentne));
        p.po_prehravaci(true, false);
    }
    assert_eq!(DIELOV_DO_OTAZKY, 5);
    assert_eq!(otazky, [false, false, false, false, true, true], "5. diel s otázkou");
    // kláves vynuluje – počíta sa odznova
    p.po_prehravaci(true, true);
    assert_eq!(p.dielov(), 0);
    assert!(!p.otazka(VolbaSerialov::Inteligentne));
    // nový prehrávač toho istého dielu (zmena stopy, nová relácia) bez klávesu – počet ostáva
    for _ in 0..4 {
        p.po_prehravaci(true, false);
    }
    p.po_prehravaci(false, false);
    assert_eq!(p.dielov(), 4);
    assert!(p.otazka(VolbaSerialov::Inteligentne));
    // Bez prestávky (aj celú noc) a Vypnuté – otázka nikdy
    assert!(!p.otazka(VolbaSerialov::BezPrestavky) && !p.otazka(VolbaSerialov::Vypnute));
    let mut noc = PocitadloDielov::default();
    for _ in 0..40 {
        assert!(!noc.otazka(VolbaSerialov::BezPrestavky));
        noc.po_prehravaci(true, false);
    }
}

/// **H215 (vlastník 10. 12. 18:59, 11. 12. 09:10 – pevne 10 s):** odpočet ďalšieho dielu začne v záverečných
/// titulkoch (najneskôr 10 s pred koncom) – OSD sa ukáže so zameraním na „Ďalší diel o 10 s“, samo sa neskryje,
/// po 10 s (čas filmu – pauza ho zastaví) príkaz Ďalší diel. Späť odpočet zruší, OK = hneď, posun pred titulky ho
/// vráti do čakania. Bez voľby (Seriály: Vypnuté) nič.
#[test]
fn h215_odpocet_dalsieho_dielu() {
    let st = StupnicaTv::REFERENCNA;
    let mut o = s_odpoctom(st);
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Caka));
    assert!(stav(&mut o, 2_600_000, false).prekresli.is_none() && !o.viditelne());
    let z = stav(&mut o, 2_700_500, false);
    assert!(z.prekresli.is_some() && o.viditelne(), "OSD sa ukáže");
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Bezi));
    assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::DalsiDiel));
    assert_eq!(o.odpocet_s(), Some(10));
    // text tlačidla s odpočtom
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    merat_kontrast(true);
    let mut kr = o.kresli(&v, 1.0, 0);
    merat_kontrast(false);
    let t: Vec<String> = kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
    assert!(t.iter().any(|x| x == "Ďalší diel o 10 s"), "{t:?}");
    // nová sekunda – prekreslí sa panel s tlačidlom (nie len riadok času); samo sa neskryje ani po 60 s bez klávesu
    let cas = {
        let mut x = osd(st);
        x.udalost(UdalostOsd::Info);
        stav(&mut x, 1_000_000, false);
        stav(&mut x, 1_001_000, false).prekresli.expect("riadok času")
    };
    let panel = stav(&mut o, 2_704_100, false).prekresli.expect("panel");
    assert!(panel.h > cas.h + 1.0, "panel {panel:?}, riadok času {cas:?}");
    assert_eq!(o.odpocet_s(), Some(6));
    o.udalost(UdalostOsd::Cas(120_000));
    assert!(o.viditelne(), "počas odpočtu sa OSD neskryje");
    // pauza – čas filmu stojí, odpočet tiež
    stav(&mut o, 2_704_100, true);
    assert_eq!(o.odpocet_s(), Some(6));
    // dobehne – príkaz Ďalší diel raz
    assert_eq!(stav(&mut o, 2_710_000, false).prikaz, Some(PrikazOsd::DalsiDiel));
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Hotovy));
    assert_eq!(stav(&mut o, 2_711_000, false).prikaz, None);
    // Späť zruší – do konca dielu už nič
    let mut o = s_odpoctom(st);
    stav(&mut o, 2_705_000, false);
    assert_eq!(k(&mut o, Kluc::Spat), None);
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Zruseny));
    assert!(!o.viditelne());
    assert_eq!(stav(&mut o, 2_716_000, false).prikaz, None);
    // OK = hneď
    let mut o = s_odpoctom(st);
    stav(&mut o, 2_701_000, false);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::DalsiDiel));
    assert_eq!(stav(&mut o, 2_712_000, false).prikaz, None, "druhýkrát nie");
    // posun späť pred titulky – čaká znova; bez záverečných titulkov 10 s pred koncom
    let mut o = s_odpoctom(st);
    stav(&mut o, 2_703_000, false);
    stav(&mut o, 1_000_000, false);
    assert_eq!(o.odpocet(), Some(OdpocetOsd::Caka));
    let mut bez =
        OsdS3::z_udajov(st, UdajeOsd { dalsi_automaticky: true, useky: Vec::new(), ..udaje_bez_planu() });
    stav(&mut bez, 2_805_000, false);
    assert_eq!(bez.odpocet(), Some(OdpocetOsd::Caka));
    stav(&mut bez, 2_810_000, false);
    assert_eq!(bez.odpocet(), Some(OdpocetOsd::Bezi));
    // nález H221 N2: záverečné titulky zle označené uprostred dielu sa neberú – odpočet až 10 s pred koncom
    let zle = vec![Usek { druh: DruhUseku::Zaver, od_ms: 600_000, do_ms: Some(700_000) }];
    let mut zly = OsdS3::z_udajov(st, UdajeOsd { dalsi_automaticky: true, useky: zle, ..udaje_bez_planu() });
    stav(&mut zly, 600_500, false);
    assert_eq!(zly.odpocet(), Some(OdpocetOsd::Caka));
    stav(&mut zly, 2_810_000, false);
    assert_eq!(zly.odpocet(), Some(OdpocetOsd::Bezi));
    // Stop (hostiteľ) zruší
    bez.zrus_odpocet();
    assert_eq!(bez.odpocet(), Some(OdpocetOsd::Zruseny));
    // Seriály: Vypnuté – odpočet nie je
    let mut vyp = OsdS3::z_udajov(st, udaje_bez_planu());
    assert_eq!(vyp.odpocet(), None);
    assert_eq!(stav(&mut vyp, 2_715_000, false).prikaz, None);
    assert!(!vyp.viditelne());
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = stupnica(vp);
        let temy: Vec<&Tema> = if PLNE && vp == VelkostPisma::Bezne { TEMY.to_vec() } else { vec![&NOC] };
        let stavy = stavy(st);
        for j in Jazyk::VSETKY {
            for t in &temy {
                let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                for (meno_stavu, o) in &stavy {
                    for pod in [0x000000, 0xFFFFFF] {
                        let meno =
                            format!("{} {} {} {meno_stavu} nad #{pod:06X}", vp.text(), j.kod(), t.meno);
                        merat_kontrast(true);
                        let mut kr = o.kresli(&v, 1.0, pod);
                        merat_kontrast(false);
                        let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                        for m in &merania {
                            if let Some(min) = pozadovany_kontrast(t, m, true)
                                && m.najmensi + 1e-6 < min
                            {
                                chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", m.co, m.najmensi));
                            }
                            if !v_bezpecnej_ploche(m.x, m.y, m.w, m.h) {
                                chyby.push(format!("{meno}: „{}“ mimo bezpečnej plochy", m.co));
                            }
                        }
                        let texty: Vec<&Meranie> =
                            merania.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                        let najmenej = match *meno_stavu {
                            "panel" => 4,    // názov, podnázov, dva časy
                            "os" => 3,       // dva časy a cieľ posunu
                            "zvuk" => 4,     // nadpis a tri stopy
                            "kapitoly" => 5, // nadpis a štyri kapitoly
                            "otázka" => 4,   // H222: otázka, diel, Pokračovať a Skončiť
                            // H421: dva nadpisy, tri stopy, Vypnuté, troje titulky a nápoveda
                            m if m.starts_with("zvuk a titulky") => 10,
                            _ => 5, // nadpis, Vypnuté a troje titulky
                        };
                        if texty.len() < najmenej {
                            chyby.push(format!("{meno}: málo textov ({})", texty.len()));
                        }
                        for m in &texty {
                            if m.velkost + 1e-3 < st.popis.velkost {
                                chyby.push(format!("{meno}: „{}“ menší ako popis", m.co));
                            }
                        }
                        // texty a ikony sa neprekrývajú (ani ikony tlačidiel pri veľkom písme)
                        let prvky: Vec<&Meranie> =
                            merania.iter().filter(|m| !m.co.trim().is_empty()).collect();
                        for (i, a) in prvky.iter().enumerate() {
                            for b in &prvky[i + 1..] {
                                if a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y {
                                    chyby.push(format!("{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    chyby.dedup();
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// Súvislé oblasti bodov presne farby `f` väčšie ako 40 × 40 (rámiky zamerania).
fn ramiky(p: &orchidea_pismo::Platno, f: u32) -> usize {
    let (w, h) = (p.sirka, p.vyska);
    let mut videny = vec![false; w * h];
    let mut pocet = 0;
    for start in 0..w * h {
        if videny[start] || p.body[start] != f {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        let mut z = vec![start];
        videny[start] = true;
        while let Some(i) = z.pop() {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w] {
                if j < w * h && (j / w == y || j % w == x) && !videny[j] && p.body[j] == f {
                    videny[j] = true;
                    z.push(j);
                }
            }
        }
        if x1 - x0 >= 40 && y1 - y0 >= 40 {
            pocet += 1;
        }
    }
    pocet
}

/// Body, ktoré sa zmenili, ležia v ohlásenej oblasti (pri mierke 1).
fn zmeny_v_oblasti(
    pred: &orchidea_pismo::Platno,
    po: &orchidea_pismo::Platno,
    o: Option<[f32; 4]>,
) -> Result<(), String> {
    let w = pred.sirka;
    for (i, (a, b)) in pred.body.iter().zip(&po.body).enumerate() {
        if a == b {
            continue;
        }
        let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
        match o {
            Some([ox, oy, ow, oh]) if x >= ox && x <= ox + ow && y >= oy && y <= oy + oh => {}
            _ => return Err(format!("bod {x},{y} zmenený mimo {o:?}")),
        }
    }
    Ok(())
}

#[test]
fn jeden_ramik_a_prekreslenie_len_zmien() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut o = osd(StupnicaTv::REFERENCNA);
    let mut pred = o.kresli(&v, 1.0, 0).p;
    assert_eq!(ramiky(&pred, NOC.zameranie), 0, "skryté OSD");
    let kroky: Vec<UdalostOsd> = [
        UdalostOsd::Cas(1_000),
        UdalostOsd::Kluc(Kluc::Dole),
        UdalostOsd::Stav { poloha_ms: 59_400, dlzka_ms: 2_820_000, pauza: false },
        UdalostOsd::Stav { poloha_ms: 59_900, dlzka_ms: 2_820_000, pauza: false },
        UdalostOsd::Stav { poloha_ms: 60_100, dlzka_ms: 2_820_000, pauza: false },
        UdalostOsd::Kluc(Kluc::Vlavo),
        UdalostOsd::Kluc(Kluc::Vlavo),
        UdalostOsd::Stav { poloha_ms: 61_000, dlzka_ms: 2_820_000, pauza: true },
        UdalostOsd::Kluc(Kluc::Hore),
        UdalostOsd::Kluc(Kluc::Vpravo),
        UdalostOsd::Kluc(Kluc::Vpravo),
        UdalostOsd::Stav { poloha_ms: 62_000, dlzka_ms: 2_820_000, pauza: true },
        UdalostOsd::Kluc(Kluc::Spat),
        UdalostOsd::Kluc(Kluc::Dole),
        UdalostOsd::Kluc(Kluc::Vpravo),
        UdalostOsd::Kluc(Kluc::Vpravo),
        UdalostOsd::Kluc(Kluc::Vpravo),
        UdalostOsd::Kluc(Kluc::Vpravo),
        UdalostOsd::Kluc(Kluc::Ok),
        UdalostOsd::Kluc(Kluc::Dole),
        UdalostOsd::Kluc(Kluc::Ok),
        UdalostOsd::Kluc(Kluc::Ok),
        UdalostOsd::Kluc(Kluc::Hore),
        UdalostOsd::Kluc(Kluc::Spat),
        UdalostOsd::Stav { poloha_ms: 140_000, dlzka_ms: 2_820_000, pauza: false },
        UdalostOsd::Cas(9_000),
        UdalostOsd::Cas(20_000),
    ]
    .into();
    let mut prekreslene = 0;
    for (n, u) in kroky.into_iter().enumerate() {
        let popis = format!("krok {n} {u:?}");
        let odozva = o.udalost(u);
        let po = o.kresli(&v, 1.0, 0).p;
        let oblast = odozva.prekresli.map(|r| [r.x, r.y, r.w, r.h]);
        if let Err(e) = zmeny_v_oblasti(&pred, &po, oblast) {
            panic!("{popis}: {e}");
        }
        if let Some([_, _, w, h]) = oblast
            && w * h < 1920.0 * 1080.0 / 2.0
        {
            prekreslene += 1;
        }
        let r = ramiky(&po, NOC.zameranie);
        assert_eq!(r, usize::from(o.viditelne()), "{popis}: rámikov {r}");
        pred = po;
    }
    assert!(!o.viditelne(), "na konci sa OSD samo skrylo");
    assert!(prekreslene >= 8, "len časť roviny sa prekresľuje často ({prekreslene})");
}

#[test]
fn beh_prekresli_len_riadok_casu() {
    let mut o = osd(StupnicaTv::REFERENCNA);
    k(&mut o, Kluc::Dole);
    stav(&mut o, 200_000, false);
    assert_eq!(stav(&mut o, 200_400, false).prekresli, None, "tá istá sekunda");
    let r = stav(&mut o, 201_000, false).prekresli.expect("nová sekunda");
    assert!(r.h < 120.0 && r.y > 700.0, "len riadok času: {r:?}");
    // skryté OSD neprekresľuje nič
    k(&mut o, Kluc::Spat);
    assert_eq!(stav(&mut o, 205_000, false).prekresli, None);
}

#[test]
fn argb_s_priehladnostou() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut o = osd(StupnicaTv::REFERENCNA);
    assert!(o.argb(&v, 1.0).iter().all(|&b| b == 0), "skryté OSD = priehľadná rovina");
    k(&mut o, Kluc::Dole);
    let argb = o.argb(&v, 1.0);
    assert_eq!(argb.len(), 1920 * 1080);
    assert_eq!(argb[0] >> 24, 0, "hore vľavo film bez clony");
    // zloženie nad ľubovoľnou farbou = kreslenie priamo nad ňou (najviac o 2 na zložku pre zaokrúhlenie)
    for pod in [0x808080u32, 0x3C7AB4, 0xF0E0C0] {
        let priamo = o.kresli(&v, 1.0, pod).p;
        let mut zle = 0usize;
        for (i, (&a, &p)) in argb.iter().zip(&priamo.body).enumerate() {
            let alfa = a >> 24;
            for s in [0, 8, 16] {
                let c = (a >> s) & 0xFF;
                let pd = (pod >> s) & 0xFF;
                let zlozene = c + ((255 - alfa) * pd + 127) / 255;
                let ocak = (p >> s) & 0xFF;
                if zlozene.abs_diff(ocak) > 2 {
                    zle += 1;
                    assert!(zle < 5, "bod {i} zložka {s}: {zlozene} ≠ {ocak} (pod #{pod:06X}, α {alfa})");
                }
            }
        }
        assert_eq!(zle, 0, "pod #{pod:06X}");
    }
    // panel kryje film aspoň na 92 %
    let stred_panelu = argb[1000 * 1920 + 960] >> 24;
    assert!(stred_panelu >= 234, "krytie panelu {stred_panelu}");
}

#[test]
fn dva_rady_pri_velkom_pisme() {
    assert!(!osd(StupnicaTv::REFERENCNA).dva_rady(), "pri bežnom písme jeden rad");
    let st = stupnica(VelkostPisma::Najvacsie);
    let mut o = osd(st);
    assert!(o.dva_rady(), "pri najväčšom písme sa rad s textami nezmestí");
    stav(&mut o, 75_000, false);
    k(&mut o, Kluc::Dole);
    // dolný rad: ±10 s, Prehrať, Zvuk, Titulky – šípky zostávajú v rade
    for _ in 0..10 {
        k(&mut o, Kluc::Vlavo);
    }
    assert_eq!(o.zameranie().1, TlacidloOsd::Spat10);
    // hore do horného radu (Preskočiť úvod), ďalej na časovú os; dole späť na Prehrať
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::Preskocit));
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie().1, TlacidloOsd::DalsiDiel);
    assert_eq!(k(&mut o, Kluc::Vpravo), None);
    assert_eq!(o.zameranie().1, TlacidloOsd::DalsiDiel);
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie().0, ZonaOsd::Os);
    k(&mut o, Kluc::Dole);
    assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::DalsiDiel));
    k(&mut o, Kluc::Dole);
    assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::PrehratPauza));
    // po úvode ostane v hornom rade Ďalší diel
    stav(&mut o, 200_000, false);
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie().1, TlacidloOsd::DalsiDiel);
}

/// Údaje, ako ich zostaví proces prehrávača z úlohy (bez plánu servera) – rovnaké ako z plánu.
fn udaje_bez_planu() -> UdajeOsd {
    let stopa = |prud: u32, kodek: &str, kanaly: u32, jazyk: &str| StopaZvukuOsd {
        prud: Some(prud),
        kodek: Some(kodek.into()),
        kanaly: Some(kanaly),
        jazyk: Some(jazyk.into()),
        ..Default::default()
    };
    let titulky = |id: &str, jazyk: &str| StopaTitulkovOsd {
        id: id.into(),
        jazyk: Some(jazyk.into()),
        ..Default::default()
    };
    UdajeOsd {
        nazov: "Hory nad mestom".into(),
        podnazov: Some("S2 · D3 · Prvý sneh".into()),
        dlzka_ms: 2_820_000,
        poloha_ms: 0,
        useky: plan().useky,
        dalsi_diel: true,
        dalsi_automaticky: false,
        pozeras_este: false,
        predosly_diel: false,
        zvuk: vec![
            StopaZvukuOsd { nazov: Some(String::new()), ..stopa(1, "eac3", 6, "eng") },
            stopa(2, "ac3", 2, "ces"),
            StopaZvukuOsd {
                nazov: Some("Režisérsky komentár s hosťami z celého štábu".into()),
                komentar: true,
                ..stopa(4, "aac", 2, "eng")
            },
        ],
        zvuk_vybrany: Some(0),
        titulky: vec![
            titulky("emb_1_3", "slk"),
            StopaTitulkovOsd { sdh: true, ..titulky("emb_1_4", "eng") },
            StopaTitulkovOsd { vynutene: true, ..titulky("ext_9", "ces") },
        ],
        titulky_vybrane: Some(0),
        kapitoly: Vec::new(),
    }
}

#[test]
fn osd_bez_planu_rovnake_ako_z_planu() {
    let z_planu = UdajeOsd::z_planu("Hory nad mestom".into(), Some("S2 · D3 · Prvý sneh".into()), &plan());
    let mut ocakavane = udaje_bez_planu();
    ocakavane.zvuk[0].nazov = None;
    assert_eq!(z_planu, ocakavane, "nehrateľná stopa vynechaná, vybrané podľa plánu");
    // prázdne meno stopy (Some("")) sa v OSD správa ako žiadne – obraz nižšie je rovnaký
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut a = osd(StupnicaTv::REFERENCNA);
    let mut b = OsdS3::z_udajov(StupnicaTv::REFERENCNA, udaje_bez_planu());
    for kl in [Kluc::Dole, Kluc::Vpravo, Kluc::Vpravo, Kluc::Ok, Kluc::Dole] {
        assert_eq!(k(&mut a, kl), k(&mut b, kl));
        assert_eq!(a.zameranie(), b.zameranie());
        assert!(a.kresli(&v, 1.0, 0).p.body == b.kresli(&v, 1.0, 0).p.body, "rovnaký obraz po {kl:?}");
    }
    assert_eq!(k(&mut a, Kluc::Ok), Some(PrikazOsd::Zvuk(Some(2))));
    assert_eq!(k(&mut b, Kluc::Ok), Some(PrikazOsd::Zvuk(Some(2))));
    // index mimo zoznamu sa ignoruje (nič nie je vybrané, titulky vypnuté)
    let mut zle = udaje_bez_planu();
    zle.zvuk_vybrany = Some(7);
    zle.titulky_vybrane = Some(9);
    let mut o = OsdS3::z_udajov(StupnicaTv::REFERENCNA, zle);
    k(&mut o, Kluc::Dole);
    while o.zameranie().1 != TlacidloOsd::Titulky {
        k(&mut o, Kluc::Vpravo);
    }
    k(&mut o, Kluc::Ok);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::Titulky(None)), "otvorí sa na Vypnuté");
}

#[test]
fn kapitoly() {
    let mut o = s_kapitolami(StupnicaTv::REFERENCNA);
    stav(&mut o, 1_600_000, false);
    assert_eq!(o.aktualna_kapitola(), Some(2), "zoradené podľa začiatku; 1 600 000 ms je v tretej");
    k(&mut o, Kluc::Dole);
    assert!(o.tlacidla().contains(&TlacidloOsd::Kapitoly));
    while o.zameranie().1 != TlacidloOsd::Kapitoly {
        k(&mut o, Kluc::Vpravo);
    }
    // vpravo od Kapitol sú Zvuk a Titulky
    let tl = o.tlacidla();
    let i = tl.iter().position(|t| *t == TlacidloOsd::Kapitoly).unwrap();
    assert_eq!(&tl[i + 1..], [TlacidloOsd::Zvuk, TlacidloOsd::Titulky]);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zameranie().0, ZonaOsd::Kapitoly);
    k(&mut o, Kluc::Hore);
    assert_eq!(
        k(&mut o, Kluc::Ok),
        Some(PrikazOsd::Posun(600_000)),
        "otvorí sa na aktuálnej, hore predchádzajúca"
    );
    // film bez kapitol (alebo s jednou) – bez tlačidla
    let o = osd(StupnicaTv::REFERENCNA);
    assert!(!o.tlacidla().contains(&TlacidloOsd::Kapitoly));
}

/// **H194 (vlastník 10. 12. 17:52 na 02 – „spodná časť (zvuk, kapitoly, titulky) sa ukáže až po 2× šípka dole,
/// predtým stačilo 1×“):** jedno ▼ – zo skrytého OSD aj z časovej osi (OSD otvorené OK, ▲, ◀ ▶ alebo pretáčaním
/// hostiteľa) – je hneď na páse tlačidiel so Zvukom, Titulkami a Kapitolami (zameranie Prehrať/Pozastaviť) a panel
/// sa prekreslí; druhé ▼ už nič nemení. Aj pri najväčšom písme (dva rady tlačidiel v dieli s Ďalším dielom).
#[test]
fn h194_dole_raz_na_pas_tlacidiel() {
    for st in [StupnicaTv::REFERENCNA, stupnica(VelkostPisma::Najvacsie)] {
        // H421: ▲ pri skrytom OSD otvorí okno Zvuk a titulky – časovú os bez akcie ukáže Info (tu Koniec)
        for prvy in [None, Some(Kluc::Ok), Some(Kluc::Koniec), Some(Kluc::Vpravo), Some(Kluc::Zaciatok)] {
            let mut o = s_kapitolami(st);
            stav(&mut o, 1_600_000, false);
            match prvy {
                Some(Kluc::Koniec) => {
                    o.udalost(UdalostOsd::Info);
                }
                // pretáčanie hostiteľa (◀ ▶ držané): os s cieľom
                Some(Kluc::Zaciatok) => {
                    o.pretacanie(Some(1_700_000));
                }
                Some(p) => {
                    k(&mut o, p);
                }
                None => {}
            }
            if prvy.is_some() {
                assert_eq!((o.viditelne(), o.zameranie().0), (true, ZonaOsd::Os), "{prvy:?}");
            }
            let odozva = o.udalost(UdalostOsd::Kluc(Kluc::Dole));
            assert!(odozva.prekresli.is_some(), "{prvy:?}: panel sa prekreslí");
            assert_eq!(odozva.prikaz, None, "{prvy:?}: ▼ nič neprehráva ani neposúva");
            assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::PrehratPauza), "{prvy:?}");
            assert_eq!(o.ciel_ms(), None, "{prvy:?}: cieľ pretáčania preč");
            let t = o.tlacidla();
            for tl in [TlacidloOsd::Kapitoly, TlacidloOsd::Zvuk, TlacidloOsd::Titulky] {
                assert!(t.contains(&tl), "{prvy:?}: {tl:?} na páse");
            }
            let druhe = o.udalost(UdalostOsd::Kluc(Kluc::Dole));
            assert_eq!(druhe, Default::default(), "{prvy:?}: druhé ▼ nič");
            assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::PrehratPauza));
        }
    }
}

/// **H194 (vlastník 10. 12. 17:35, 17:50 na 02):** rozlíšenie videa v spodnom riadku OSD – naľavo od tlačidiel
/// prehrávania malým písmom (rez popisu), podľa skutočného rozmeru prúdu („1080p“ aj pre 1920 × 1072 a širokouhlý
/// 1920 × 800); prekreslí sa len pri zmene textu a viditeľnom paneli.
#[test]
fn h194_rozlisenie_v_osd() {
    use orchidea_tv::s3::text_rozlisenia as t;
    let r = |w, h| t(w, h);
    assert_eq!(r(1920, 1080).as_deref(), Some("1080p"));
    assert_eq!(r(1920, 1072).as_deref(), Some("1080p"));
    assert_eq!(r(1920, 800).as_deref(), Some("1080p"));
    assert_eq!(r(1440, 1080).as_deref(), Some("1080p"));
    assert_eq!(r(3840, 2160).as_deref(), Some("2160p"));
    assert_eq!(r(3840, 1600).as_deref(), Some("2160p"));
    assert_eq!(r(2560, 1440).as_deref(), Some("1440p"));
    assert_eq!(r(1280, 720).as_deref(), Some("720p"));
    assert_eq!(r(1280, 536).as_deref(), Some("720p"));
    assert_eq!(r(720, 576).as_deref(), Some("576p"));
    assert_eq!(r(720, 480).as_deref(), Some("480p"));
    assert_eq!((r(0, 0), r(1920, 0)), (None, None));
    let st = StupnicaTv::REFERENCNA;
    let mut o = osd(st);
    assert_eq!(o.nastav_obraz(Some((1920, 1072))), None, "skryté OSD sa nekreslí");
    assert_eq!(o.rozlisenie(), Some("1080p"));
    k(&mut o, Kluc::Dole);
    assert_eq!(o.nastav_obraz(Some((1920, 1080))), None, "ten istý text – nič");
    assert!(o.nastav_obraz(Some((1280, 720))).is_some(), "zmena pri viditeľnom paneli");
    assert_eq!(o.rozlisenie(), Some("720p"));
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    merat_kontrast(true);
    let mut kr = o.kresli(&v, 1.0, 0x000000);
    merat_kontrast(false);
    let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
    let m = merania.iter().find(|m| m.co == "720p").expect("rozlíšenie nakreslené");
    assert_eq!(m.velkost, st.popis.velkost, "malým písmom");
    // naľavo od tlačidiel prehrávania (stred obrazovky), v ich rade (spodná polovica panela)
    assert!(m.x + m.w < 1920.0 / 2.0 - 100.0 && m.y > 1080.0 * 0.75, "{m:?}");
    // neznámy rozmer: nič
    assert!(o.nastav_obraz(None).is_some());
    merat_kontrast(true);
    let mut kr = o.kresli(&v, 1.0, 0x000000);
    merat_kontrast(false);
    assert!(!kr.merania.take().unwrap_or_default().iter().any(|m| m.co.ends_with('p') && m.co.len() <= 5));
}

/// **H194 (vlastník 10. 12. 17:50 na 02):** vo výbere zvuku pri každej stope malým písmom aj druh zvuku – kodek
/// a kanály („E-AC-3 5.1“, „AAC 2.0“) za menom jazyka; meno stopy ostáva textom.
#[test]
fn h194_druh_zvuku_v_zozname() {
    let st = StupnicaTv::REFERENCNA;
    let mut o = osd(st);
    assert_eq!(o.druh_zvuku(0).as_deref(), Some("E-AC-3 5.1"));
    assert_eq!(o.druh_zvuku(2).as_deref(), Some("AAC 2.0"));
    k(&mut o, Kluc::Dole);
    while o.zameranie().1 != TlacidloOsd::Zvuk {
        k(&mut o, Kluc::Vpravo);
    }
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zameranie().0, ZonaOsd::Zvuk);
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    merat_kontrast(true);
    let mut kr = o.kresli(&v, 1.0, 0x000000);
    merat_kontrast(false);
    let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
    for druh in ["E-AC-3 5.1", "AC-3 2.0", "AAC 2.0"] {
        let m = merania.iter().find(|m| m.co == druh).unwrap_or_else(|| panic!("{druh}: {merania:?}"));
        assert_eq!(m.velkost, st.popis.velkost, "{druh} malým písmom");
        let meno = merania
            .iter()
            .find(|x| x.velkost == st.text.velkost && (x.y - m.y).abs() < 20.0 && x.x < m.x)
            .unwrap_or_else(|| panic!("{druh}: meno stopy naľavo v tom istom riadku"));
        assert!(!meno.co.contains("5.1") && !meno.co.contains("2.0"), "{}", meno.co);
    }
}

/// **H449:** film IPTV – OSD vzniklo bez zvuku (vydanie HLS sa ešte nerozbehlo); zoznam doplnený neskôr ukáže
/// tlačidlo zvuku a vybraný riadok; plný zoznam sa už neprepíše.
#[test]
fn h449_zvuk_doplneny_po_vzniku_osd() {
    let st = stupnica(VelkostPisma::Bezne);
    let u = UdajeOsd { nazov: "Film".into(), dlzka_ms: 5_400_000, ..UdajeOsd::default() };
    let mut o = OsdS3::z_udajov(st, u);
    assert!(!o.tlacidla().contains(&TlacidloOsd::Zvuk));
    let z = |prud: u32, jazyk: &str| StopaZvukuOsd {
        prud: Some(prud),
        jazyk: Some(jazyk.into()),
        kodek: Some("AAC".into()),
        kanaly: Some(2),
        ..StopaZvukuOsd::default()
    };
    assert!(o.dopln_zvuk(vec![z(0, "en"), z(1, "cs"), z(2, "sk")], Some(0)));
    assert!(o.tlacidla().contains(&TlacidloOsd::Zvuk));
    // druhé doplnenie nič nemení (zoznam už je)
    assert!(!o.dopln_zvuk(vec![z(5, "de"), z(6, "fr")], Some(1)));
    // prázdny zoznam sa nedopĺňa
    let mut p = OsdS3::z_udajov(st, UdajeOsd::default());
    assert!(!p.dopln_zvuk(Vec::new(), None));
}

/// Počet stlačení, kým OSD pošle príkaz prehrávaču (a ktorý).
fn stlacenia(o: &mut OsdS3, kroky: &[UdalostOsd]) -> (usize, Option<PrikazOsd>) {
    for (i, u) in kroky.iter().enumerate() {
        if let Some(p) = o.udalost(u.clone()).prikaz {
            return (i + 1, Some(p));
        }
    }
    (kroky.len(), None)
}

/// **H421 (posudok Fable 25. 12., bod 4):** zmena zvuku vo filme bola 6 stlačení (▼ ▶ ▶ OK ▼ OK), titulkov 7.
/// Okno Zvuk a titulky: zvuk ▲ ▼ OK = 3, titulky ▲ ▶ ▼ OK = 4; žlté tlačidlo namiesto ▲ rovnako; tlačidlo Titulky
/// rovno do stĺpca titulkov (3); tlačidlo zvuku = ďalšia stopa hneď (1). Cesta cez pás tlačidiel ostáva (6).
#[test]
fn h421_pocet_stlaceni_zvuk_a_titulky() {
    let kl = UdalostOsd::Kluc;
    let st = StupnicaTv::REFERENCNA;
    // stopy: 1 (vybraná), 2, 4; titulky: Vypnuté, slovenské (vybrané), anglické SDH, české vynútené
    let pred = osd(st);
    let mut o = pred.clone();
    let (n, p) = stlacenia(&mut o, &[kl(Kluc::Hore), kl(Kluc::Dole), kl(Kluc::Ok)]);
    assert_eq!((n, p), (3, Some(PrikazOsd::Zvuk(Some(2)))), "zvuk ≤ 3");
    assert!(!o.viditelne(), "okno otvorené pri skrytom OSD sa zavrie celé");
    let mut o = pred.clone();
    let (n, p) = stlacenia(&mut o, &[kl(Kluc::Hore), kl(Kluc::Vpravo), kl(Kluc::Dole), kl(Kluc::Ok)]);
    assert_eq!((n, p), (4, Some(PrikazOsd::Titulky(Some("emb_1_4".into())))), "titulky ≤ 4");
    let mut o = pred.clone();
    let (n, p) = stlacenia(&mut o, &[kl(Kluc::Hore), kl(Kluc::Vpravo), kl(Kluc::Hore), kl(Kluc::Ok)]);
    assert_eq!((n, p), (4, Some(PrikazOsd::Titulky(None))), "vypnúť titulky ≤ 4");
    let mut o = pred.clone();
    let (n, p) = stlacenia(&mut o, &[UdalostOsd::ZvukATitulky, kl(Kluc::Dole), kl(Kluc::Ok)]);
    assert_eq!((n, p), (3, Some(PrikazOsd::Zvuk(Some(2)))), "žlté tlačidlo");
    let mut o = pred.clone();
    let (n, p) = stlacenia(&mut o, &[UdalostOsd::Titulky, kl(Kluc::Dole), kl(Kluc::Ok)]);
    assert_eq!((n, p), (3, Some(PrikazOsd::Titulky(Some("emb_1_4".into())))), "tlačidlo Titulky");
    let mut o = pred.clone();
    assert_eq!(stlacenia(&mut o, &[UdalostOsd::DalsiZvuk]), (1, Some(PrikazOsd::Zvuk(Some(2)))));
    // doterajšia cesta cez pás tlačidiel ostáva
    let mut o = pred.clone();
    let cesta = [Kluc::Dole, Kluc::Vpravo, Kluc::Vpravo, Kluc::Ok, Kluc::Dole, Kluc::Ok].map(kl);
    assert_eq!(stlacenia(&mut o, &cesta), (6, Some(PrikazOsd::Zvuk(Some(2)))));
}

/// **H421:** klávesy v okne Zvuk a titulky – ▲ ▼ v stĺpci (na kraji nič), ◀ ▶ medzi stĺpcami, ◀ v stĺpci zvuku a Späť
/// zavrú bez zmeny; otvorené z časovej osi sa vráti na os, z pása tlačidiel ▲ najprv na os; okno sa samo neskryje.
#[test]
fn h421_okno_zvuk_a_titulky_klavesy() {
    let st = StupnicaTv::REFERENCNA;
    let mut o = osd(st);
    o.udalost(UdalostOsd::Cas(1_000));
    k(&mut o, Kluc::Hore);
    assert_eq!((o.zameranie().0, o.zameranie_zt()), (ZonaOsd::ZvukTitulky, (false, 0)), "na vybranej stope");
    assert_eq!(k(&mut o, Kluc::Hore), None);
    assert_eq!(o.zameranie_zt(), (false, 0), "na kraji nič");
    for _ in 0..5 {
        k(&mut o, Kluc::Dole);
    }
    assert_eq!(o.zameranie_zt(), (false, 2), "tri stopy");
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie_zt(), (true, 1), "titulky na vybraných (slovenské)");
    assert_eq!(k(&mut o, Kluc::Vpravo), None);
    k(&mut o, Kluc::Vlavo);
    assert_eq!(o.zameranie_zt(), (false, 2), "stĺpec zvuku si pamätá riadok");
    o.udalost(UdalostOsd::Cas(100_000));
    assert!(o.viditelne(), "okno sa samo neskryje");
    assert_eq!(k(&mut o, Kluc::Vlavo), None);
    assert!(!o.viditelne(), "◀ v stĺpci zvuku zavrie (ako v zoznamoch)");
    // z časovej osi: ▲ otvorí, Späť vráti na os
    let mut o = osd(st);
    o.udalost(UdalostOsd::Info);
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie().0, ZonaOsd::ZvukTitulky);
    assert_eq!(k(&mut o, Kluc::Spat), None);
    assert_eq!((o.viditelne(), o.zameranie().0), (true, ZonaOsd::Os));
    // z pása tlačidiel ▲ na os, ďalšia ▲ okno; OK vyberie a vráti na os
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie().0, ZonaOsd::Os);
    k(&mut o, Kluc::Hore);
    k(&mut o, Kluc::Vpravo);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::Titulky(Some("emb_1_3".into()))));
    assert_eq!(o.zameranie().0, ZonaOsd::Os);
    // znova otvorené začína na novej voľbe
    let mut o = osd(st);
    stlacenia(&mut o, &[Kluc::Hore, Kluc::Dole, Kluc::Dole, Kluc::Ok].map(UdalostOsd::Kluc));
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie_zt(), (false, 2));
}

/// **H421:** tlačidlá ovládača v OSD – žlté otvorí a zavrie okno, Titulky otvorí stĺpec titulkov (na titulkoch
/// zavrie), zvuk prepne na ďalšiu stopu dookola a okno sa samo skryje po 5 s (šípka v ňom samoskrytie zruší), Info
/// ukáže a skryje panel; pri otázke „Pozeráš ešte?“ nič; film s jednou stopou bez titulkov – ▲ časová os ako doteraz.
#[test]
fn h421_tlacidla_ovladaca_v_osd() {
    let st = StupnicaTv::REFERENCNA;
    let mut o = osd(st);
    o.udalost(UdalostOsd::ZvukATitulky);
    assert_eq!((o.viditelne(), o.zameranie().0, o.zameranie_zt()), (true, ZonaOsd::ZvukTitulky, (false, 0)));
    o.udalost(UdalostOsd::ZvukATitulky);
    assert!(!o.viditelne(), "žlté znova zavrie");
    o.udalost(UdalostOsd::Titulky);
    assert_eq!(o.zameranie_zt(), (true, 1));
    o.udalost(UdalostOsd::ZvukATitulky);
    assert!(!o.viditelne());
    o.udalost(UdalostOsd::Titulky);
    k(&mut o, Kluc::Vlavo);
    o.udalost(UdalostOsd::Titulky);
    assert_eq!((o.viditelne(), o.zameranie_zt()), (true, (true, 1)), "zo stĺpca zvuku na titulky");
    o.udalost(UdalostOsd::Titulky);
    assert!(!o.viditelne(), "na titulkoch Titulky zavrie");
    // zvuk: ďalšia stopa dookola (1 → 2 → 4 → 1), okno ukáže, ktorá hrá, a samo sa skryje
    let mut o = osd(st);
    o.udalost(UdalostOsd::Cas(1_000));
    let mut prudy = Vec::new();
    for t in [1_000, 2_000, 3_000] {
        o.udalost(UdalostOsd::Cas(t));
        let z = o.udalost(UdalostOsd::DalsiZvuk);
        assert!(z.prekresli.is_some(), "okno sa prekreslí");
        prudy.push(z.prikaz);
        assert_eq!(o.zameranie().0, ZonaOsd::ZvukTitulky);
    }
    assert_eq!(prudy, [Some(2), Some(4), Some(1)].map(|p| Some(PrikazOsd::Zvuk(p))));
    assert_eq!(o.zameranie_zt(), (false, 0), "zameraná hrajúca stopa");
    o.udalost(UdalostOsd::Cas(7_900));
    assert!(o.viditelne());
    assert!(o.udalost(UdalostOsd::Cas(8_000)).prekresli.is_some());
    assert!(!o.viditelne(), "5 s po poslednom stlačení sa skryje");
    o.udalost(UdalostOsd::DalsiZvuk);
    k(&mut o, Kluc::Dole);
    o.udalost(UdalostOsd::Cas(60_000));
    assert!(o.viditelne(), "po šípke ostane – používateľ vyberá");
    // Info: ukáže panel na časovej osi, znova skryje (aj okno)
    let mut o = osd(st);
    o.udalost(UdalostOsd::Info);
    assert_eq!((o.viditelne(), o.zameranie().0), (true, ZonaOsd::Os));
    o.udalost(UdalostOsd::Info);
    assert!(!o.viditelne());
    k(&mut o, Kluc::Hore);
    assert!(o.udalost(UdalostOsd::Info).prekresli.is_some());
    assert!(!o.viditelne());
    // otázka „Pozeráš ešte?“ – tlačidlá okna nič
    let mut q = s_otazkou(st);
    stav(&mut q, 2_703_000, false);
    for u in [UdalostOsd::ZvukATitulky, UdalostOsd::DalsiZvuk, UdalostOsd::Titulky, UdalostOsd::Info] {
        assert_eq!(q.udalost(u.clone()), Default::default(), "{u:?}");
    }
    assert_eq!(q.odpocet(), Some(OdpocetOsd::Otazka));
    // jedna stopa, bez titulkov: ▲ časová os ako doteraz, žlté a Titulky nič, zvuk okno nie
    let p = rozober_plan(
        br#"{"method":"direct","duration_ms":5400000,
        "audio_options":[{"stream":1,"playable":"direct","codec":"aac","channels":2}]}"#,
    )
    .unwrap();
    let mut o = OsdS3::nove(st, "Film".into(), None, &p);
    assert!(!o.ma_zvuk_a_titulky());
    for u in [UdalostOsd::ZvukATitulky, UdalostOsd::Titulky] {
        assert_eq!(o.udalost(u), Default::default());
    }
    k(&mut o, Kluc::Hore);
    assert_eq!((o.viditelne(), o.zameranie().0), (true, ZonaOsd::Os));
    // jedna stopa s titulkami: okno s oboma stĺpcami, tlačidlo zvuku len okno (stopu nemení)
    let mut u = udaje_bez_planu();
    u.zvuk.truncate(1);
    let mut o = OsdS3::z_udajov(st, u);
    let z = o.udalost(UdalostOsd::DalsiZvuk);
    assert_eq!((z.prikaz, o.zameranie().0), (None, ZonaOsd::ZvukTitulky));
}

/// **H421:** okno Zvuk a titulky – jeden rámik zamerania a zmenené body len v ohlásenej oblasti (otvorenie, pohyb,
/// prechod medzi stĺpcami, výber, zatvorenie, tlačidlo zvuku so samoskrytím, otvorenie z časovej osi a návrat).
#[test]
fn h421_okno_jeden_ramik_a_prekreslenie_len_zmien() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut o = osd(StupnicaTv::REFERENCNA);
    let mut pred = o.kresli(&v, 1.0, 0).p;
    let kl = UdalostOsd::Kluc;
    let kroky = [
        UdalostOsd::Cas(1_000),
        kl(Kluc::Hore),
        kl(Kluc::Dole),
        kl(Kluc::Vpravo),
        kl(Kluc::Dole),
        kl(Kluc::Vlavo),
        kl(Kluc::Ok),
        UdalostOsd::DalsiZvuk,
        UdalostOsd::DalsiZvuk,
        UdalostOsd::Cas(9_000),
        UdalostOsd::Info,
        kl(Kluc::Hore),
        kl(Kluc::Vpravo),
        kl(Kluc::Spat),
        UdalostOsd::Titulky,
        kl(Kluc::Hore),
        kl(Kluc::Ok),
        UdalostOsd::ZvukATitulky,
        UdalostOsd::ZvukATitulky,
        UdalostOsd::Info,
    ];
    for (n, u) in kroky.into_iter().enumerate() {
        let popis = format!("krok {n} {u:?}");
        let odozva = o.udalost(u);
        let po = o.kresli(&v, 1.0, 0).p;
        let oblast = odozva.prekresli.map(|r| [r.x, r.y, r.w, r.h]);
        if let Err(e) = zmeny_v_oblasti(&pred, &po, oblast) {
            panic!("{popis}: {e}");
        }
        let r = ramiky(&po, NOC.zameranie);
        assert_eq!(r, usize::from(o.viditelne()), "{popis}: rámikov {r}");
        pred = po;
    }
    assert!(!o.viditelne());
}

/// **H451 (vlastník 25. 12.: „prehrávač by mohol ukazovať nielen Zvuk, ale aj jazyk audiostopy, ktorá hrá“):**
/// tlačidlo zvuku ukazuje jazyk a druh hrajúcej stopy („Zvuk: Čeština · stereo“, po prepnutí na E-AC-3
/// „… · E-AC-3 5.1“); neúspešné prepnutie povie OSD jednou vetou namiesto názvu a po chvíli je názov späť.
#[test]
fn h451_tlacidlo_zvuku_s_jazykom_a_hlaska() {
    let st = stupnica(VelkostPisma::Bezne);
    let u = UdajeOsd { nazov: "Film".into(), dlzka_ms: 5_400_000, ..UdajeOsd::default() };
    let mut o = OsdS3::z_udajov(st, u);
    let z = |prud: u32, jazyk: &str, kanaly: u32| StopaZvukuOsd {
        prud: Some(prud),
        jazyk: Some(jazyk.into()),
        kodek: (prud == 0).then(|| "aac".into()),
        kanaly: Some(kanaly),
        ..StopaZvukuOsd::default()
    };
    assert!(o.dopln_zvuk(vec![z(0, "cs", 2), z(1, "en", 2), z(2, "cs", 6)], Some(0)));
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let texty = |o: &OsdS3| -> Vec<String> {
        merat_kontrast(true);
        let mut kr = o.kresli(&v, 1.0, 0x000000);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect()
    };
    k(&mut o, Kluc::Dole);
    let t = texty(&o);
    assert!(t.iter().any(|x| x == "Zvuk: Čeština · stereo"), "{t:?}");
    // po prepnutí na vydanie E-AC-3 5.1 (prehrávač opraví druh hrajúcej stopy)
    o.nastav_zvuk(Some(2));
    assert!(o.oprav_zvuk(Some(2), Some("eac3".into()), Some(6)).is_some(), "viditeľné OSD sa prekreslí");
    let t = texty(&o);
    assert!(t.iter().any(|x| x == "Zvuk: Čeština · E-AC-3 5.1"), "{t:?}");
    // hláška o neúspechu namiesto názvu, po 5 s názov späť
    o.udalost(UdalostOsd::Cas(1_000));
    assert!(o.ukaz_hlasku("s3.osd.zvuk_neprepnuty").is_some());
    let t = texty(&o);
    assert!(t.iter().any(|x| x == "Zvuk sa nepodarilo prepnúť – hrá pôvodný."), "{t:?}");
    assert!(!t.iter().any(|x| x == "Film"), "{t:?}");
    let r = o.udalost(UdalostOsd::Cas(6_100));
    assert!(o.hlaska().is_none());
    assert!(r.prekresli.is_some() || !o.viditelne());
    // skryté OSD sa pri hláške ukáže
    let mut p = OsdS3::z_udajov(st, UdajeOsd { nazov: "Film".into(), ..UdajeOsd::default() });
    assert!(!p.viditelne());
    assert!(p.ukaz_hlasku("s3.osd.zvuk_neprepnuty").is_some());
    assert!(p.viditelne());
}

/// **H450:** film IPTV – titulky z vydaní HLS doplnené po vzniku OSD: tlačidlo Titulky sa objaví, stopa s tým istým
/// id sa nepridá druhýkrát, vybraný riadok ostane.
#[test]
fn h450_titulky_doplnene_po_vzniku_osd() {
    let st = stupnica(VelkostPisma::Bezne);
    let mut o = OsdS3::z_udajov(st, UdajeOsd { nazov: "Film".into(), ..UdajeOsd::default() });
    assert!(!o.tlacidla().contains(&TlacidloOsd::Titulky));
    let t = |id: &str, jazyk: &str, vynutene: bool| StopaTitulkovOsd {
        id: id.into(),
        nazov: Some(String::new()),
        jazyk: Some(jazyk.into()),
        sdh: false,
        vynutene,
    };
    assert!(o.dopln_titulky(vec![t("hls_titulky:0", "cs", false), t("hls_titulky:1", "cs", true)]));
    assert!(o.tlacidla().contains(&TlacidloOsd::Titulky));
    assert_eq!(o.stopy_titulkov().len(), 2);
    assert_eq!(o.stopy_titulkov()[0].nazov, None, "prázdne meno = bez mena");
    o.nastav_titulky(Some("hls_titulky:1"));
    assert!(!o.dopln_titulky(vec![t("hls_titulky:1", "cs", true)]), "to isté id sa nepridá");
    assert!(o.dopln_titulky(vec![t("hls_titulky:2", "en", false)]));
    assert_eq!(o.stopy_titulkov().len(), 3);
    assert!(!o.dopln_titulky(Vec::new()));
}

/// **H478:** pri dieli seriálu s predchádzajúcim dielom, ktorý hostiteľ pozná, pribudne „Predchádzajúci diel“
/// vľavo pred „Ďalší diel“ (aj v hornom rade pri veľkom písme); OK → `PrikazOsd::PredoslyDiel`. Bez neho sa rad
/// tlačidiel nemení; text v troch jazykoch sa zmestí do panelu bez prekrytia.
#[test]
fn h478_predchadzajuci_diel() {
    let mut u = udaje_bez_planu();
    u.predosly_diel = true;
    let mut o = OsdS3::z_udajov(StupnicaTv::REFERENCNA, u);
    stav(&mut o, 30_000, false);
    k(&mut o, Kluc::Dole);
    assert_eq!(&o.tlacidla()[..3], [TlacidloOsd::PredoslyDiel, TlacidloOsd::DalsiDiel, TlacidloOsd::Spat10]);
    for _ in 0..10 {
        k(&mut o, Kluc::Vlavo);
    }
    assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::PredoslyDiel));
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::PredoslyDiel));
    k(&mut o, Kluc::Vpravo);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::DalsiDiel));
    // bez predchádzajúceho dielu: ako doteraz
    let mut bez = OsdS3::z_udajov(StupnicaTv::REFERENCNA, udaje_bez_planu());
    stav(&mut bez, 30_000, false);
    assert!(!bez.tlacidla().contains(&TlacidloOsd::PredoslyDiel));
    assert_eq!(bez.tlacidla()[0], TlacidloOsd::DalsiDiel);
    // veľké písmo: Predchádzajúci aj Ďalší diel v hornom rade
    let mut u = udaje_bez_planu();
    u.predosly_diel = true;
    let mut o = OsdS3::z_udajov(stupnica(VelkostPisma::Najvacsie), u);
    assert!(o.dva_rady());
    stav(&mut o, 30_000, false);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::PredoslyDiel));
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie().1, TlacidloOsd::DalsiDiel);
    // obraz sa nakreslí v každom jazyku (text tlačidla je v katalógu)
    for j in Jazyk::VSETKY {
        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
        assert!(o.kresli(&v, 1.0, 0).p.body.iter().any(|&b| b != 0));
        assert_ne!(orchidea_tv::texty::text(j, "s3.osd.predosly_diel"), "s3.osd.predosly_diel");
    }
}

/// **H504:** Vyrovnať zvuk je posledný riadok stĺpca zvuku – OK prepína tri voľby a okno ostane otvorené; bez
/// ponuky od prehrávača (AC-3 priamo do televízora) riadok nie je. Text a voľba sa na 02 zmestia v každom jazyku.
#[test]
fn h504_vyrovnat_hlasitost() {
    use lyra_ladenie::vyrovnanie_filmu::Rezim;
    let mut o = osd(StupnicaTv::REFERENCNA);
    assert_eq!(o.nastav_vyrovnanie(Some(Rezim::Vypnute)), None, "skryté OSD sa neprekreslí");
    k(&mut o, Kluc::Hore);
    for _ in 0..5 {
        k(&mut o, Kluc::Dole);
    }
    assert_eq!(o.zameranie_zt(), (false, 3), "tri stopy a pod nimi vyrovnanie");
    for r in [Rezim::Automaticky, Rezim::Vzdy, Rezim::Vypnute, Rezim::Automaticky] {
        let odozva = o.udalost(UdalostOsd::Kluc(Kluc::Ok));
        assert_eq!(odozva.prikaz, Some(PrikazOsd::Vyrovnanie(r)));
        assert!(odozva.prekresli.is_some() && o.viditelne());
    }
    assert_eq!(o.nastav_vyrovnanie(Some(Rezim::Automaticky)), None, "bez zmeny");
    k(&mut o, Kluc::Hore);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::Zvuk(Some(4))), "stopy ako predtým");
    // ponuka zmizne pri otvorenom okne: zameranie ostane na stope
    k(&mut o, Kluc::Hore);
    k(&mut o, Kluc::Dole);
    assert!(o.nastav_vyrovnanie(None).is_some());
    assert_eq!(o.zameranie_zt(), (false, 2));
    // film s jediným zvukom a bez titulkov: okno je dostupné, tlačidlá sa nemenia
    let u = UdajeOsd { nazov: "Film".into(), dlzka_ms: 1000, ..Default::default() };
    let mut o = OsdS3::z_udajov(StupnicaTv::REFERENCNA, u);
    assert!(!o.ma_zvuk_a_titulky());
    let tlacidla = o.tlacidla();
    o.nastav_vyrovnanie(Some(Rezim::Vzdy));
    assert!(o.ma_zvuk_a_titulky() && o.tlacidla() == tlacidla);
    k(&mut o, Kluc::Hore);
    assert_eq!(k(&mut o, Kluc::Ok), Some(PrikazOsd::Vyrovnanie(Rezim::Vypnute)));
    let volby = [
        (Rezim::Vypnute, "nastavenia.vypnute"),
        (Rezim::Automaticky, "s3.osd.vyrovnanie.automaticky"),
        (Rezim::Vzdy, "nastavenia.vyrovnanie_filmov.vzdy"),
    ];
    for velkost in VelkostPisma::VSETKY {
        for (jazyk, (rezim, hodnota)) in Jazyk::VSETKY.iter().flat_map(|j| volby.map(|v| (*j, v))) {
            let mut o = osd(stupnica(velkost));
            o.nastav_vyrovnanie(Some(rezim));
            k(&mut o, Kluc::Hore);
            let vz = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk };
            merat_kontrast(true);
            let mut kr = o.kresli(&vz, 1.0, 0);
            merat_kontrast(false);
            let m = kr.merania.take().unwrap_or_default();
            for kluc in ["s3.osd.vyrovnanie", hodnota] {
                let text = orchidea_tv::texty::text(jazyk, kluc);
                let x = m.iter().find(|x| x.co == text);
                assert!(
                    x.is_some(),
                    "{velkost:?} {jazyk:?}: „{text}“ nie je celý – {:?}",
                    m.iter().map(|x| &x.co).collect::<Vec<_>>()
                );
            }
        }
    }
}
