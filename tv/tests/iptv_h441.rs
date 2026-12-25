//! **H441 – pamäť polohy IPTV** (vlastník 25. 12. 4:12): detail filmu a seriálu so stavom pozerania (pásik
//! priebehu, ✓ dopozerané), okno „Pokračovať od 42:10“ / „Od začiatku“ (predvolené Pokračovať), ďalší diel na
//! zameranie; riadok Nastavení „Pamätať polohu IPTV“ (Zapnuté – predvolené / Vypnuté / Vymazať zapamätané polohy).

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{
    DetailVod, DielVod, PrikazDetailuVod, StavPozeraniaVod, UdajeDetailuVod, UdalostDetailuVod,
    ZonaDetailuVod, text_casu,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::nastavenia::{
    NastaveniaSystemu, OknoSystemu, PrikazSystemu, RiadokSystemu, UdajeSystemu, UdalostSystemu,
};
use orchidea_tv::texty::{self, Jazyk};
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY};

fn film() -> UdajeDetailuVod {
    UdajeDetailuVod {
        nazov: "Hory nad mestom".into(),
        rok: Some(2019),
        trvanie_min: Some(100),
        popis: Some("Krátky popis filmu.".into()),
        plagat: false,
        ..Default::default()
    }
}

fn serial() -> UdajeDetailuVod {
    let diely = [(1, 1), (1, 2), (2, 1), (2, 2)]
        .into_iter()
        .map(|(s, c)| DielVod {
            id: format!("{s}-{c}"),
            sezona: s,
            cislo: Some(c),
            meno: format!("Diel {c}"),
            trvanie_min: Some(45),
        })
        .collect();
    UdajeDetailuVod { nazov: "Prístav".into(), sezony: vec![1, 2], diely, ..film() }
}

fn k(d: &mut DetailVod, kl: Kluc) -> Option<PrikazDetailuVod> {
    d.udalost(UdalostDetailuVod::Kluc(kl)).prikaz
}

const ROZPOZERANE: StavPozeraniaVod =
    StavPozeraniaVod::Rozpozerane { ms: 2_530_000, dlzka_ms: Some(6_000_000) };

#[test]
fn h441_cas_v_okne() {
    assert_eq!(text_casu(2_530_000), "42:10");
    assert_eq!(text_casu(59_999), "0:59");
    assert_eq!(text_casu(3_725_000), "1:02:05");
}

/// Film: bez stavu a dopozeraný OK hneď prehrá od začiatku; rozpozeraný otvorí okno (zamerané Pokračovať), OK =
/// Pokračovať, Dole + OK = Od začiatku, Späť okno zavrie, ☰ v okne nič.
#[test]
fn h441_film_okno_pokracovania() {
    let mut d = DetailVod::novy(StupnicaTv::REFERENCNA, film());
    d.nastav_oblubeny(Some(false));
    assert_eq!(k(&mut d, Kluc::Ok), Some(PrikazDetailuVod::Prehraj));
    d.nastav_stav(Some(StavPozeraniaVod::Dopozerane), Vec::new());
    assert_eq!(k(&mut d, Kluc::Ok), Some(PrikazDetailuVod::Prehraj), "dopozeraný od začiatku");
    d.nastav_stav(Some(ROZPOZERANE), Vec::new());
    assert_eq!(d.stav_filmu(), Some(ROZPOZERANE));
    let o = d.udalost(UdalostDetailuVod::Kluc(Kluc::Ok));
    assert_eq!(o.prikaz, None);
    assert!(o.prekresli.is_some());
    assert_eq!(d.okno_pokracovania(), Some((None, 2_530_000, true)), "predvolené Pokračovať");
    assert_eq!(k(&mut d, Kluc::Ponuka), None, "☰ v okne nič");
    assert_eq!(d.okno_pokracovania(), Some((None, 2_530_000, true)));
    assert_eq!(k(&mut d, Kluc::Ok), Some(PrikazDetailuVod::Pokracuj(None)));
    assert_eq!(d.okno_pokracovania(), None);
    k(&mut d, Kluc::Ok);
    k(&mut d, Kluc::Dole);
    assert_eq!(d.okno_pokracovania(), Some((None, 2_530_000, false)));
    assert!(d.udalost(UdalostDetailuVod::Kluc(Kluc::Dole)).prekresli.is_none(), "dole už nie je kam");
    assert_eq!(k(&mut d, Kluc::Ok), Some(PrikazDetailuVod::Prehraj));
    k(&mut d, Kluc::Ok);
    k(&mut d, Kluc::Dole);
    k(&mut d, Kluc::Hore);
    assert_eq!(d.okno_pokracovania(), Some((None, 2_530_000, true)));
    assert_eq!(k(&mut d, Kluc::Spat), None);
    assert_eq!(d.okno_pokracovania(), None, "Späť len zavrie okno");
    assert_eq!(k(&mut d, Kluc::Spat), Some(PrikazDetailuVod::Zavriet));
}

/// Seriál: rozpozeraný diel → okno s dielom, Pokračovať / Od začiatku dielu; ďalší diel po dopozeranom zameraný
/// (aj v inej sezóne).
#[test]
fn h441_serial_diel_a_dalsi() {
    let mut d = DetailVod::novy(StupnicaTv::REFERENCNA, serial());
    d.nastav_stav(None, vec![("1-1".into(), StavPozeraniaVod::Dopozerane), ("1-2".into(), ROZPOZERANE)]);
    assert_eq!(d.stav_dielu("1-1"), Some(StavPozeraniaVod::Dopozerane));
    assert_eq!(d.stav_dielu("2-1"), None);
    assert_eq!(
        k(&mut d, Kluc::Ok),
        Some(PrikazDetailuVod::PrehrajDiel("1-1".into())),
        "dopozeraný od začiatku"
    );
    assert!(d.zamer_diel("1-2"));
    assert_eq!(d.zameranie(), (ZonaDetailuVod::Diely, Some(1), Some("1-2")));
    assert_eq!(k(&mut d, Kluc::Ok), None);
    assert_eq!(d.okno_pokracovania(), Some((Some("1-2"), 2_530_000, true)));
    assert_eq!(k(&mut d, Kluc::Ok), Some(PrikazDetailuVod::Pokracuj(Some("1-2".into()))));
    k(&mut d, Kluc::Ok);
    k(&mut d, Kluc::Dole);
    assert_eq!(k(&mut d, Kluc::Ok), Some(PrikazDetailuVod::PrehrajDiel("1-2".into())));
    // ďalší diel v druhej sezóne
    assert!(d.zamer_diel("2-1"));
    assert_eq!(d.zameranie(), (ZonaDetailuVod::Diely, Some(2), Some("2-1")));
    assert!(!d.zamer_diel("9-9"), "neznámy diel");
}

/// Obraz: okno, pásik a ✓ sa nakreslia pri každej veľkosti písma, jazyku a téme; v okne celé tlačidlá
/// „Pokračovať od 42:10“ a „Od začiatku“ (bez „…“) a text so zastavením.
#[test]
fn h441_obraz_okna_a_stavu() {
    let mut zle = Vec::new();
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for j in Jazyk::VSETKY {
            for t in TEMY.iter().take(if cfg!(target_arch = "x86_64") { TEMY.len() } else { 1 }) {
                let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                for (udaje, diel) in [(film(), None), (serial(), Some("1-2"))] {
                    let mut d = DetailVod::novy(st, udaje);
                    d.nastav_oblubeny(Some(true));
                    d.nastav_stav(
                        Some(ROZPOZERANE),
                        vec![("1-1".into(), StavPozeraniaVod::Dopozerane), ("1-2".into(), ROZPOZERANE)],
                    );
                    let _ = d.kresli(&v, 1.0);
                    if let Some(id) = diel {
                        d.zamer_diel(id);
                    }
                    k(&mut d, Kluc::Ok);
                    merat_kontrast(true);
                    let mut kr = d.kresli(&v, 1.0);
                    merat_kontrast(false);
                    let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                    let cakane = [
                        texty::text_s(j, "iptv.detail.pokracovat_od", &[("cas", "42:10")]),
                        texty::text(j, "iptv.detail.od_zaciatku").to_string(),
                        texty::text_s(
                            j,
                            "iptv.detail.zastavene_z",
                            &[("cas", "42:10"), ("dlzka", "1:40:00")],
                        ),
                    ];
                    for c in &cakane {
                        if !m.iter().any(|x| x.co == *c) {
                            zle.push(format!("{} {j:?} {}: „{c}“ nie je celé v okne", vp.text(), t.meno));
                        }
                    }
                }
            }
        }
    }
    assert!(zle.is_empty(), "{}", zle.join("\n"));
}

fn nastavenia(b: Option<bool>) -> NastaveniaSystemu {
    NastaveniaSystemu::nove(
        StupnicaTv::REFERENCNA,
        UdajeSystemu { iptv_kvalita_4k: Some(false), iptv_pamatat_polohu: b, ..Default::default() },
    )
}

fn kn(n: &mut NastaveniaSystemu, kl: Kluc) -> Option<PrikazSystemu> {
    n.udalost(UdalostSystemu::Kluc(kl)).prikaz
}

fn na(n: &mut NastaveniaSystemu, r: RiadokSystemu) {
    kn(n, Kluc::Zaciatok);
    while n.zameranie() != Some(r) {
        let pred = n.zameranie();
        kn(n, Kluc::Dole);
        assert_ne!(n.zameranie(), pred, "riadok {r:?} nie je");
    }
}

/// Nastavenia: riadok „Pamätať polohu IPTV“ v Základných pod Kvalitou filmov IPTV (bez karty nie je); Zapnuté
/// predvolené, Vypnuté → príkaz, „Vymazať zapamätané polohy“ je úkon (voľba ostane); hodnota v riadku krátko.
#[test]
fn h441_nastavenie_pamatat_polohu() {
    use RiadokSystemu as R;
    assert!(!nastavenia(None).riadky().contains(&R::IptvPoloha), "bez karty riadok nie je");
    let mut n = nastavenia(Some(true));
    let r = n.riadky();
    let i = r.iter().position(|x| *x == R::IptvPoloha).expect("riadok Pamätať polohu IPTV");
    assert_eq!(r[i - 1], R::IptvKvalita);
    for (j, nazov) in [
        (Jazyk::Sk, "Pamätať polohu IPTV"),
        (Jazyk::Cs, "Pamatovat polohu IPTV"),
        (Jazyk::En, "Remember IPTV position"),
    ] {
        assert_eq!(texty::text(j, "nastavenia.iptv_poloha"), nazov);
    }
    na(&mut n, R::IptvPoloha);
    assert_eq!(kn(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::IptvPoloha, 0), "Zapnuté (predvolené)");
    kn(&mut n, Kluc::Dole);
    assert_eq!(kn(&mut n, Kluc::Ok), Some(PrikazSystemu::IptvPamatatPolohu(false)));
    assert_eq!(n.udaje().iptv_pamatat_polohu, Some(false));
    // úkon Vymazať – voľba ostane Vypnuté
    kn(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::IptvPoloha, 1));
    kn(&mut n, Kluc::Dole);
    assert_eq!(kn(&mut n, Kluc::Ok), Some(PrikazSystemu::IptvVymazatPolohy));
    assert_eq!(n.udaje().iptv_pamatat_polohu, Some(false));
    kn(&mut n, Kluc::Ok);
    kn(&mut n, Kluc::Hore);
    assert_eq!(kn(&mut n, Kluc::Ok), Some(PrikazSystemu::IptvPamatatPolohu(true)));
    // hodnota v riadku krátko a nakreslí sa pri každej veľkosti písma a jazyku
    let mut zle = Vec::new();
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for j in Jazyk::VSETKY {
            for b in [true, false] {
                let mut m = NastaveniaSystemu::nove(
                    st,
                    UdajeSystemu {
                        jazyk: j,
                        iptv_kvalita_4k: Some(false),
                        iptv_pamatat_polohu: Some(b),
                        ..Default::default()
                    },
                );
                na(&mut m, R::IptvPoloha);
                let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                merat_kontrast(true);
                let mut kr = m.kresli(&v, 1.0);
                merat_kontrast(false);
                let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                let krat = texty::text(j, if b { "nastavenia.zapnute" } else { "nastavenia.vypnute" });
                if !merania.iter().any(|x| x.co == krat) {
                    zle.push(format!("{} {j:?}: hodnota „{krat}“ nie je v riadku", vp.text()));
                }
                kn(&mut m, Kluc::Ok);
                let mut kr = {
                    merat_kontrast(true);
                    let kr = m.kresli(&v, 1.0);
                    merat_kontrast(false);
                    kr
                };
                let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                for kl in
                    ["nastavenia.iptv_poloha.zapnute", "nastavenia.vypnute", "nastavenia.iptv_poloha.vymazat"]
                {
                    let text = texty::text(j, kl);
                    if !merania.iter().any(|x| x.co == text) {
                        zle.push(format!("{} {j:?}: voľba „{text}“ nie je celá vo výbere", vp.text()));
                    }
                }
            }
        }
    }
    assert!(zle.is_empty(), "{}", zle.join("\n"));
}
