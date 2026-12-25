//! Knižnica a hľadanie servera S3: strany cez kurzor (každá žiadosť raz, stará odpoveď sa zahodí), záložky
//! a triedenie, hľadanie (klávesnica na obrazovke aj USB/SMS), dosiahnuteľnosť každej karty a klávesu, obrázky raz;
//! nakreslený obraz pri každej veľkosti písma × 3 jazyky – text v bezpečnej ploche, nie menší ako popis, bez
//! prekrytia, kontrast; práve jeden rámik; prekreslí sa len zmenená oblasť.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{AkciaS3, KniznicaS3, Triedenie, UdalostKniznice, Zalozka, ZonaKniznice};
use orchidea_tv::texty::Jazyk;
use orchidea_tv::{Kluc, Mys};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_AKCIA_BEZ_OREZANIA_X, TV_AKCIA_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};
use std::collections::BTreeSet;

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn k(s: &mut KniznicaS3, kl: Kluc) -> AkciaS3 {
    s.udalost(UdalostKniznice::Kluc(kl))
}

/// Pošle odpoveď na pripravenú žiadosť: `n` položiek, ďalší kurzor.
fn odpovedz(s: &mut KniznicaS3, n: usize, dalsi: Option<&str>) -> AkciaS3 {
    let f = s.potrebna_strana().expect("žiadosť");
    let od = s.pocet();
    let seria = f.hladaj.clone().unwrap_or_else(|| f.druh.clone().unwrap_or_default());
    s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3(&seria, od, n, dalsi))))
}

/// Knižnica filmov s dvoma stranami (60 + 25) a obrázkami.
fn s_filmami(st: StupnicaTv) -> KniznicaS3 {
    let mut s = KniznicaS3::nova(st, Zalozka::Filmy);
    odpovedz(&mut s, 60, Some("k2"));
    for z in s.potrebne_obrazky() {
        let i: usize = z.id.trim_start_matches(char::is_alphabetic).parse().unwrap_or(0);
        s.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
    }
    s
}

/// H41 (vlastník 6. 12.): v mriežke Page Up / Page Down (CH±) o rady na obrazovke (stĺpec ostane), Home / End =
/// prvý / posledný načítaný titul (End pritom vypýta ďalšiu stranu); na kraji nič.
#[test]
fn strana_zaciatok_koniec_v_mriezke() {
    let mut s = s_filmami(StupnicaTv::REFERENCNA);
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Dole);
    let ZonaKniznice::Mriezka(stlpcov) = s.zameranie() else { panic!("mriežka") };
    k(&mut s, Kluc::Hore);
    k(&mut s, Kluc::Vpravo);
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(1));
    let radov = s.karty_na_obrazovke().len().div_ceil(stlpcov);
    assert!(k(&mut s, Kluc::StranaDole) != AkciaS3::Nic);
    let ZonaKniznice::Mriezka(j) = s.zameranie() else { panic!("mriežka") };
    assert!(
        j > stlpcov && j % stlpcov == 1,
        "o stranu, stĺpec ostane: {j} ({stlpcov} stĺpcov, {radov} radov)"
    );
    k(&mut s, Kluc::StranaHore);
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(1));
    // v prvom rade strana nahor zarazí na prvom titule, potom nič
    k(&mut s, Kluc::StranaHore);
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0));
    assert_eq!(k(&mut s, Kluc::StranaHore), AkciaS3::Nic);
    k(&mut s, Kluc::Koniec);
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(59));
    assert_eq!(k(&mut s, Kluc::Koniec), AkciaS3::Nic);
    assert_eq!(k(&mut s, Kluc::StranaDole), AkciaS3::Nic);
    assert!(s.potrebna_strana().is_some(), "na konci načítaných ďalšia strana");
    k(&mut s, Kluc::Zaciatok);
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0));
    assert_eq!(k(&mut s, Kluc::Zaciatok), AkciaS3::Nic);
}

/// Skok na písmeno v mriežke (vlastník 6. 12.): Z → Záhrada, opakované Z → ďalšia, číslica ako na telefóne;
/// v Hľadať sa písmená píšu do poľa.
#[test]
fn skok_na_pismeno_v_mriezke() {
    // tituly zo `strana_s3`: index % 12 = Svetlo, Mesto, Noc, Prístav, Vlak, Záhrada, Cesta, Hlasy, Ostrov, Hory, …
    let mut s = s_filmami(StupnicaTv::REFERENCNA);
    k(&mut s, Kluc::Dole);
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0));
    k(&mut s, Kluc::Znak('Z'));
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(5));
    k(&mut s, Kluc::Znak('z'));
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(17));
    k(&mut s, Kluc::Znak('p'));
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(27), "Prístav bez diakritiky");
    k(&mut s, Kluc::Cislica(6));
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(32), "6 = m n o → Ostrov");
    assert_eq!(k(&mut s, Kluc::Znak('q')), AkciaS3::Nic);
    // z hlavičky skok začne od prvého titulu
    let mut h = s_filmami(StupnicaTv::REFERENCNA);
    k(&mut h, Kluc::Znak('m'));
    assert_eq!(h.zameranie(), ZonaKniznice::Mriezka(1));
}

/// Tituly zoznamu (Moje zoznamy): žiadosť je len žetón strany, hlavička je meno zoznamu (nedá sa zamerať),
/// OK otvorí, Späť zavrie; myš – kurzor, klik, koliesko.
#[test]
fn tituly_zoznamu_a_mys() {
    let mut s = KniznicaS3::zoznamu(StupnicaTv::REFERENCNA, "z7", "Rodinné\n večery");
    assert_eq!(s.zoznam(), Some("z7"));
    let f = s.potrebna_strana().expect("prvá strana");
    assert!(f.druh.is_none() && f.triedenie.is_none() && f.hladaj.is_none() && f.kurzor.is_none(), "{f:?}");
    s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("z", 0, 60, Some("k2")))));
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0), "zameranie na prvej karte");
    assert_eq!(k(&mut s, Kluc::Hore), AkciaS3::Nic, "hlavička sa nezameria");
    assert_eq!(k(&mut s, Kluc::Ok), AkciaS3::Otvor("z0".into()));
    // ďalšia strana – žetón s kurzorom
    for _ in 0..12 {
        k(&mut s, Kluc::Dole);
    }
    let f2 = s.potrebna_strana().expect("ďalšia strana");
    assert_eq!(f2.kurzor.as_deref(), Some("k2"));
    assert!(f2.druh.is_none());
    assert_eq!(k(&mut s, Kluc::Spat), AkciaS3::Zavriet);
    // myš
    let mut m = KniznicaS3::zoznamu(StupnicaTv::REFERENCNA, "z7", "Zoznam");
    odpovedz(&mut m, 60, None);
    let (_, o) = m.karty_na_obrazovke()[3].clone();
    let (x, y) = (o.x + o.w / 2.0, o.y + o.h / 2.0);
    assert!(matches!(m.udalost(UdalostKniznice::Mys(Mys::Pohyb { x, y })), AkciaS3::Prekresli(_)));
    assert_eq!(m.zameranie(), ZonaKniznice::Mriezka(3));
    assert_eq!(m.udalost(UdalostKniznice::Mys(Mys::Pohyb { x, y })), AkciaS3::Nic);
    assert_eq!(m.udalost(UdalostKniznice::Mys(Mys::Stlacenie { x, y })), AkciaS3::Otvor("3".into()));
    let prva = m.karty_na_obrazovke()[0].0.clone();
    assert!(matches!(m.udalost(UdalostKniznice::Mys(Mys::Koliesko { riadky: 2 })), AkciaS3::Prekresli(_)));
    assert_ne!(m.karty_na_obrazovke()[0].0, prva, "posun kolieskom");
    let ZonaKniznice::Mriezka(i) = m.zameranie() else { panic!("mriežka") };
    assert!(m.karty_na_obrazovke().iter().any(|(id, _)| *id == i.to_string()), "zameranie viditeľné");
}

#[test]
fn strany_cez_kurzor_a_stara_odpoved() {
    let mut s = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Filmy);
    let f = s.potrebna_strana().expect("prvá strana");
    assert_eq!(f.druh.as_deref(), Some("movie"));
    assert_eq!(
        (f.triedenie.as_deref(), f.poradie.as_deref()),
        (Some("added"), Some("desc")),
        "predvolene pridané"
    );
    assert_eq!((f.limit, f.kurzor.as_deref()), (Some(60), None));
    assert_eq!(s.potrebna_strana(), None, "každá žiadosť raz");
    // stará odpoveď (iný filter) sa zahodí
    let mut stara = f.clone();
    stara.druh = Some("series".into());
    let odpoved = ukazka::strana_s3("x", 0, 5, None);
    assert_eq!(s.udalost(UdalostKniznice::Strana(Box::new(stara), Box::new(odpoved))), AkciaS3::Nic);
    assert_eq!(s.pocet(), 0);
    s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("m", 0, 60, Some("k2")))));
    assert_eq!(s.pocet(), 60);
    assert_eq!(s.potrebna_strana(), None, "ďalšia strana až pri konci načítaných");
    // dole po radoch až ku koncu – pripraví sa ďalšia strana s kurzorom
    k(&mut s, Kluc::Dole);
    let mut dalsia = None;
    for _ in 0..20 {
        k(&mut s, Kluc::Dole);
        if let Some(f) = s.potrebna_strana() {
            dalsia = Some(f);
            break;
        }
    }
    let f = dalsia.expect("ďalšia strana");
    assert_eq!(f.kurzor.as_deref(), Some("k2"));
    s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("m", 60, 25, None))));
    assert_eq!(s.pocet(), 85);
    for _ in 0..30 {
        k(&mut s, Kluc::Dole);
        assert_eq!(s.potrebna_strana(), None, "posledná strana");
    }
    // chyba servera: OK na hlavičke skúsi znova
    let mut s = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Serialy);
    let f = s.potrebna_strana().unwrap();
    assert_eq!(f.druh.as_deref(), Some("series"));
    s.udalost(UdalostKniznice::Chyba(Box::new(f)));
    assert_eq!(s.potrebna_strana(), None);
    assert!(matches!(k(&mut s, Kluc::Ok), AkciaS3::Prekresli(_)));
    assert!(s.potrebna_strana().is_some(), "nový pokus");
}

/// H121 (vlastník 8. 12. 21:01, `s3-filtre-spec.md`): v hlavičke Filmov a Seriálov len „**Filtre:** Pridané –
/// najnovšie“ (náhodný výber je v ľavom menu); jeden zoznam zoradení a filtrov v poradí vlastníka, predvolené
/// Pridané – najnovšie pre Filmy aj Seriály; filtre Žáner, Krajina pôvodu (len keď server krajiny posiela), Jazyk
/// zvuku, Jazyk titulkov; žánre od hostiteľa raz; uloženie nastavenia a migrácia starých filtrov (HDR, Atmos…).
#[test]
fn hlavicka_filtre_zoradenie_a_filtre_h121() {
    use orchidea_tv::s3::{Filter, VOLBY, VolbaKniznice};
    use orchidea_tv::texty::text;
    // poradie zoznamu (vlastník; posledné dve – Hodnotenie – doplnil A, vlastník potvrdí)
    let texty: Vec<String> = VOLBY
        .iter()
        .map(|v| match v {
            VolbaKniznice::Zoradenie(..) => String::new(),
            VolbaKniznice::Filter(f) => format!("{f:?}"),
        })
        .collect();
    // H411: Jazyk originálu za Krajinou pôvodu
    assert_eq!(texty[4..9], ["Zaner", "Krajina", "JazykOriginalu", "JazykZvuku", "JazykTitulkov"]);
    assert_eq!(
        VOLBY
            .iter()
            .filter_map(|v| match v {
                VolbaKniznice::Zoradenie(t, o) => Some((*t, *o)),
                _ => None,
            })
            .collect::<Vec<_>>(),
        [
            (Triedenie::Pridane, false),
            (Triedenie::Pridane, true),
            (Triedenie::Rok, false),
            (Triedenie::Rok, true),
            (Triedenie::Nazov, false),
            (Triedenie::Nazov, true),
            (Triedenie::Hodnotenie, false),
            (Triedenie::Hodnotenie, true),
        ]
    );
    // H411: Jazyk originálu za Krajinou pôvodu
    assert_eq!(
        Filter::VSETKY,
        [Filter::Zaner, Filter::Krajina, Filter::JazykOriginalu, Filter::JazykZvuku, Filter::JazykTitulkov]
    );
    for (kl, sk) in [
        ("s3.kniznica.t.pridane_nove", "Pridané – najnovšie"),
        ("s3.kniznica.t.pridane_stare", "Pridané – najstaršie"),
        ("s3.kniznica.t.rok_nove", "Rok – najnovšie"),
        ("s3.kniznica.t.rok_stare", "Rok – najstaršie"),
        ("s3.kniznica.t.nazov_az", "Názov – A–Z"),
        ("s3.kniznica.t.nazov_za", "Názov – Z–A"),
        ("s3.kniznica.t.hodnotenie_naj", "Hodnotenie – najvyššie"),
        ("s3.kniznica.t.hodnotenie_slabe", "Hodnotenie – najnižšie"),
        ("s3.kniznica.filtre_nadpis", "Filtre:"),
    ] {
        assert_eq!(text(Jazyk::Sk, kl), sk);
        for j in Jazyk::VSETKY {
            assert!(!text(j, kl).contains('·'), "{j:?} {kl}: pomlčka namiesto bodky");
        }
    }
    // predvolené pre Filmy aj Seriály: Pridané – najnovšie; hlavička „Filtre: Pridané – najnovšie“
    for z in [Zalozka::Filmy, Zalozka::Serialy] {
        let mut s = KniznicaS3::nova(StupnicaTv::REFERENCNA, z);
        assert_eq!((s.triedenie(), s.opacne()), (Triedenie::Pridane, false));
        let f = s.potrebna_strana().unwrap();
        assert_eq!((f.triedenie.as_deref(), f.poradie.as_deref()), (Some("added"), Some("desc")));
        assert_eq!(s.text_filtrov(Jazyk::Sk), "Pridané – najnovšie");
        assert_eq!(s.text_filtrov(Jazyk::Cs), "Přidané – nejnovější");
        assert_eq!(s.text_filtrov(Jazyk::En), "Added – newest");
    }
    let mut s = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Filmy);
    assert!(s.potrebne_zanre() && !s.potrebne_zanre(), "žánre raz");
    assert!(!KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Hladat).potrebne_zanre());
    let f = s.potrebna_strana().unwrap();
    assert_eq!(f.druh.as_deref(), Some("movie"));
    // hlavička má jediný prvok – „Filtre:“ (náhodný výber tu už nie je)
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(0));
    assert_eq!(k(&mut s, Kluc::Vpravo), AkciaS3::Nic, "jediný prvok");
    // zoznam: zameraná zvolená voľba (Pridané – najnovšie); Rok – najnovšie, OK vyberie a pýta prvú stranu
    k(&mut s, Kluc::Ok);
    assert!(s.panel_otvoreny() && !s.panel_nahodneho());
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    assert!(!s.panel_otvoreny());
    let f = s.potrebna_strana().unwrap();
    assert_eq!((f.triedenie.as_deref(), f.poradie.as_deref()), (Some("year"), Some("desc")));
    assert_eq!(s.text_filtrov(Jazyk::Sk), "Rok – najnovšie");
    // Rok – najstaršie (zameraná je zvolená voľba)
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    let f = s.potrebna_strana().unwrap();
    assert_eq!((f.triedenie.as_deref(), f.poradie.as_deref()), (Some("year"), Some("asc")));
    assert_eq!((s.triedenie(), s.opacne()), (Triedenie::Rok, true));
    // tá istá voľba znova: nič sa nepýta
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Ok);
    assert!(s.potrebna_strana().is_none());
    // Žáner (žánre od hostiteľa): krajina pôvodu skrytá (server ju neposiela) – Žáner je hneď za Rok – najstaršie
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    assert!(s.panel_otvoreny());
    assert!(matches!(
        s.udalost(UdalostKniznice::Zanre(vec!["Akčný".into(), "Dráma".into(), " ".into()])),
        AkciaS3::Prekresli(_)
    ));
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    assert!(!s.panel_otvoreny(), "po výbere späť na mriežku");
    assert_eq!(s.filtre().zaner.as_deref(), Some("Akčný"));
    let f = s.potrebna_strana().unwrap();
    assert_eq!(
        (f.zaner.as_deref(), f.triedenie.as_deref()),
        (Some("Akčný"), Some("year")),
        "filter aj zoradenie"
    );
    assert_eq!(s.text_filtrov(Jazyk::Sk), "Rok – najstaršie, Žáner – Akčný");
    // jazyk zvuku: v zozname za Žánrom (bez krajiny) a H411 Jazykom originálu
    k(&mut s, Kluc::Ok);
    for _ in 0..3 {
        k(&mut s, Kluc::Dole);
    }
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    let f = s.potrebna_strana().unwrap();
    assert!(f.jazyk_zvuku.is_some() && f.krajina.is_none(), "{f:?}");
    assert_eq!(s.filtre().pocet(), 2);
    // krajina pôvodu: od hostiteľa (alebo v tituloch) → riadok sa ukáže; filtruje krabička (`krajina`)
    s.udalost(UdalostKniznice::Krajiny(vec!["Slovensko".into(), "Česko".into()]));
    k(&mut s, Kluc::Ok);
    let ZonaKniznice::Hlavicka(0) = s.zameranie() else { panic!("hlavička") };
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    // Všetky, Česko, Slovensko (podľa abecedy)
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    assert_eq!(s.filtre().krajina.as_deref(), Some("Česko"));
    assert_eq!(s.potrebna_strana().unwrap().krajina.as_deref(), Some("Česko"));
    // uloženie a obnova nastavenia (aj žáner so znakmi ; = %)
    let mut ulozena = s.clone();
    ulozena.udalost(UdalostKniznice::Zanre(vec!["Sci-Fi; Fantasy = 100%".into()]));
    k(&mut ulozena, Kluc::Ok);
    k(&mut ulozena, Kluc::Dole);
    k(&mut ulozena, Kluc::Ok);
    // Všetky, Sci-Fi…, Akčný (zvolený, server ho už nevracia – ostane v zozname)
    k(&mut ulozena, Kluc::Hore);
    k(&mut ulozena, Kluc::Ok);
    assert_eq!(ulozena.filtre().zaner.as_deref(), Some("Sci-Fi; Fantasy = 100%"));
    let n = ulozena.nastavenie_kniznice();
    assert!(n.starts_with("v1;t=year;o=1;") && n.contains(";k=Česko") && !n.contains('\n'), "{n}");
    let mut obnovena = KniznicaS3::s_nastavenim(StupnicaTv::REFERENCNA, Zalozka::Filmy, &n);
    assert_eq!(obnovena.filtre(), ulozena.filtre());
    assert_eq!((obnovena.triedenie(), obnovena.opacne()), (Triedenie::Rok, true));
    let f = obnovena.potrebna_strana().unwrap();
    assert_eq!(
        (f.zaner.as_deref(), f.krajina.as_deref(), f.poradie.as_deref()),
        (Some("Sci-Fi; Fantasy = 100%"), Some("Česko"), Some("asc"))
    );
    let zla = KniznicaS3::s_nastavenim(StupnicaTv::REFERENCNA, Zalozka::Filmy, "v9;t=year");
    assert_eq!((zla.triedenie(), zla.filtre().pocet()), (Triedenie::Pridane, 0));
    // migrácia (slot KNIZNICA pred H121): rok, rozlíšenie, HDR a Atmos sa vynechajú bez chyby, ostatné platia
    let mut stara = KniznicaS3::s_nastavenim(
        StupnicaTv::REFERENCNA,
        Zalozka::Serialy,
        "v1;t=rating;o=1;g=Dráma;y=2020;r=4k;h=1;a=0;zv=cs;ti=xx",
    );
    assert_eq!((stara.triedenie(), stara.opacne()), (Triedenie::Hodnotenie, true));
    assert_eq!(
        (stara.filtre().zaner.as_deref(), stara.filtre().jazyk_zvuku.as_deref()),
        (Some("Dráma"), Some("cs"))
    );
    assert_eq!(stara.filtre().pocet(), 2, "neplatný jazyk titulkov preč");
    assert_eq!(stara.nastavenie_kniznice(), "v1;t=rating;o=1;g=Dráma;zv=cs");
    let f = stara.potrebna_strana().unwrap();
    assert_eq!((f.rok, f.rozlisenie.as_deref(), f.hdr, f.atmos), (None, None, None, None));
    // Všetky = zrušenie filtra; Späť zo zoznamu a z hlavičky
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Zaciatok);
    k(&mut s, Kluc::Ok);
    assert!(s.filtre().zaner.is_none());
    assert!(s.potrebna_strana().unwrap().zaner.is_none());
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Spat);
    assert!(!s.panel_otvoreny());
    assert_eq!(k(&mut s, Kluc::Spat), AkciaS3::Zavriet);
}

/// Návrhy náhodného výberu (ukážkové tituly so súhrnom ako zo servera).
fn navrhy(n: usize) -> Vec<lyra_s3::SuhrnPolozky> {
    ukazka::strana_s3("navrh", 0, n, None).polozky
}

/// **H172 (vlastník 9. 12., body 3a–g, 9):** obrazovka Náhodný výber – režim knižnice: hlavička Ďalšie návrhy
/// a Filtre so zhrnutím, žiadne strany servera; panel filtrov: Druh (Všetko/Film/Seriál), viac žánrov a jazykov
/// (zaškrtávanie), Počet 1–20, Zobraziť návrhy → akcia hostiteľovi a „Hľadám…“ hneď (3f); zatvorenie panela
/// s inými filtrami = nové návrhy; návrhy a stavy od hostiteľa; Filmy panel náhodného výberu nemajú.
#[test]
fn nahodny_vyber_obrazovka_h172() {
    use orchidea_tv::s3::{DruhNahodneho, FiltreNahodneho, StavNahodneho};
    let f0 = FiltreNahodneho::z_nastavenia("v1;g=Dráma;h=1");
    let mut s = KniznicaS3::nahodneho(StupnicaTv::REFERENCNA, f0.clone());
    assert!(s.je_nahodny() && s.potrebna_strana().is_none(), "návrhy dá hostiteľ, nie strany servera");
    assert_eq!(
        s.nastavenie_nahodneho().as_deref(),
        Some("v2;d=vsetko;g=Dráma;n=10"),
        "starý riadok v1 prevedený"
    );
    assert_eq!(s.stav_nahodneho(), StavNahodneho::Prazdny);
    // hlavička: Ďalšie návrhy (1; H172b: vľavo Moje filtre) → akcia s filtrami, „Hľadám…“
    let AkciaS3::NahodneNavrhy { filtre, dalsie } = k(&mut s, Kluc::Ok) else { panic!("ďalšie návrhy") };
    assert!(dalsie && *filtre == f0);
    assert_eq!(s.stav_nahodneho(), StavNahodneho::Hladam);
    // návrhy od hostiteľa – mriežka, OK na karte = detail
    assert!(matches!(
        s.udalost(UdalostKniznice::Navrhy { tituly: navrhy(10), z_kolkych: 236, opakuju_sa: false }),
        AkciaS3::Prekresli(_)
    ));
    assert_eq!(
        (s.pocet(), s.stav_nahodneho()),
        (10, StavNahodneho::Navrhy { z_kolkych: 236, opakuju_sa: false })
    );
    k(&mut s, Kluc::Dole);
    assert!(matches!(k(&mut s, Kluc::Ok), AkciaS3::Otvor(_)));
    // Filtre (hlavička 1): panel náhodného výberu, žánre zo servera
    k(&mut s, Kluc::Hore);
    k(&mut s, Kluc::Vpravo);
    assert!(matches!(k(&mut s, Kluc::Ok), AkciaS3::Prekresli(_)));
    assert!(s.panel_nahodneho());
    s.udalost(UdalostKniznice::Zanre(vec!["Akčný".into(), "Dráma".into(), "Horor".into()]));
    // Druh (riadok 0) → Film (jedna hodnota – späť na riadky)
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    assert!(s.panel_nahodneho());
    // Žáner (riadok 1): Všetky, Akčný, Dráma (zvolená – zameraná), Horor – pridať Horor a Akčný (viac hodnôt)
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Dole);
    assert!(matches!(k(&mut s, Kluc::Ok), AkciaS3::Prekresli(_)), "zaškrtnutie prekreslí len panel");
    k(&mut s, Kluc::Hore);
    k(&mut s, Kluc::Hore);
    k(&mut s, Kluc::Ok);
    let f = s.filtre_nahodneho_vyberu().unwrap().clone();
    assert_eq!(
        (f.druh, f.zanre.clone()),
        (DruhNahodneho::Film, vec!["Dráma".to_string(), "Horor".into(), "Akčný".into()])
    );
    // „Všetky“ zruší výber; potom len Akčný; Späť späť na riadky
    k(&mut s, Kluc::Zaciatok);
    k(&mut s, Kluc::Ok);
    assert!(s.filtre_nahodneho_vyberu().unwrap().zanre.is_empty());
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Spat);
    // Počet návrhov (H207: Druh, Žáner, Krajina pôvodu – vždy, H411 Jazyk originálu, Jazyk zvuku, Jazyk titulkov,
    // Počet) → 3
    for _ in 0..5 {
        k(&mut s, Kluc::Dole);
    }
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Zaciatok);
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    let t = s.nastavenie_nahodneho().unwrap();
    assert_eq!(t, "v2;d=film;g=Akčný;n=3");
    // Zobraziť návrhy (posledný riadok): panel zavretý, „Hľadám…“ hneď, akcia s novými filtrami
    k(&mut s, Kluc::Koniec);
    let AkciaS3::NahodneNavrhy { filtre, dalsie } = k(&mut s, Kluc::Ok) else { panic!("zobraziť") };
    assert!(dalsie && filtre.pocet == 3 && !s.panel_otvoreny());
    assert_eq!(s.stav_nahodneho(), StavNahodneho::Hladam);
    // panel zavretý Späť bez zmeny – nič; so zmenou – nové návrhy (výsledky platia, kým sa filter nezmení)
    k(&mut s, Kluc::Hore);
    s.otvor_filtre_nahodneho();
    assert!(matches!(k(&mut s, Kluc::Spat), AkciaS3::Prekresli(_)));
    s.otvor_filtre_nahodneho();
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Zaciatok);
    k(&mut s, Kluc::Ok); // Druh → Všetko
    let AkciaS3::NahodneNavrhy { dalsie, filtre } = k(&mut s, Kluc::Spat) else { panic!("zmena filtra") };
    assert!(!dalsie && filtre.druh == DruhNahodneho::Vsetko);
    // stavy bez návrhov
    for st in [StavNahodneho::Nic, StavNahodneho::PrilisVela, StavNahodneho::Chyba] {
        assert!(matches!(s.udalost(UdalostKniznice::StavNahodneho(st)), AkciaS3::Prekresli(_)));
        assert_eq!((s.pocet(), s.stav_nahodneho()), (0, st));
    }
    // Filmy, Hľadať a tituly zoznamu panel náhodného výberu nemajú
    let mut filmy = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Filmy);
    assert_eq!(filmy.otvor_filtre_nahodneho(), AkciaS3::Nic);
    assert!(!filmy.je_nahodny());
    assert_eq!(
        filmy.udalost(UdalostKniznice::Navrhy { tituly: navrhy(3), z_kolkych: 3, opakuju_sa: false }),
        AkciaS3::Nic
    );
}

/// **H172 (bod 4):** zameraný titul pre Ponuku na karte; označenie Obľúbené zmení súhrn a ukáže hlásenie v hlavičke
/// do ďalšieho klávesu (aj chyba servera).
#[test]
fn oblubene_hlasenie_h172() {
    let mut s = s_filmami(StupnicaTv::REFERENCNA);
    assert!(s.zamerany_titul().is_none(), "hlavička – nie karta");
    k(&mut s, Kluc::Dole);
    let id = s.zamerany_titul().expect("karta").id.clone();
    assert!(matches!(
        s.udalost(UdalostKniznice::Oznacene { id: id.clone(), oblubene: true, ok: true }),
        AkciaS3::Prekresli(_)
    ));
    assert!(s.zamerany_titul().unwrap().pouzivatel.oblubene);
    assert!(matches!(k(&mut s, Kluc::Vpravo), AkciaS3::Prekresli(_)), "hlásenie zmizne pri ďalšom klávese");
    s.udalost(UdalostKniznice::Oznacene { id: id.clone(), oblubene: false, ok: false });
    let t = s.polozky().iter().find(|p| p.id == id).unwrap();
    assert!(t.pouzivatel.oblubene, "chyba servera – stav bez zmeny");
}

/// **H190 D1, D4:** zoznam Obľúbených – odobratý titul zmizne hneď (bez nového načítania), zameranie ostane na
/// susednej karte (pri poslednej na predošlej) a na obrazovke; posledný preč = prázdne Obľúbené.
#[test]
fn h190_oblubene_odobratie_zameranie() {
    for (n, ciel) in [(30usize, 29usize), (30, 22), (12, 11), (12, 0)] {
        let mut s = KniznicaS3::zoznamu(StupnicaTv::REFERENCNA, "s3-zoznam:obľúbené", "Obľúbené");
        s.nastav_zoznam_oblubenych();
        odpovedz(&mut s, n, None);
        k(&mut s, Kluc::Koniec);
        for _ in 0..200 {
            let ZonaKniznice::Mriezka(i) = s.zameranie() else { break };
            if i <= ciel {
                break;
            }
            // ◀ v rade, na začiatku radu ▲
            k(&mut s, Kluc::Vlavo);
            if s.zameranie() == ZonaKniznice::Mriezka(i) {
                k(&mut s, Kluc::Hore);
            }
        }
        while let ZonaKniznice::Mriezka(i) = s.zameranie()
            && i < ciel
        {
            k(&mut s, Kluc::Vpravo);
        }
        assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(ciel));
        let id = s.zamerany_titul().expect("karta").id.clone();
        assert!(matches!(
            s.udalost(UdalostKniznice::Oznacene { id: id.clone(), oblubene: false, ok: true }),
            AkciaS3::Prekresli(_)
        ));
        assert_eq!(s.polozky().len(), n - 1, "titul zmizol");
        assert!(s.polozky().iter().all(|p| p.id != id));
        assert!(s.potrebna_strana().is_none(), "bez nového načítania zo servera");
        let cakane = if ciel == n - 1 { ciel - 1 } else { ciel };
        assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(cakane), "n={n} cieľ={ciel}");
        let z = s.zamerany_titul().expect("zameraná karta").id.clone();
        assert!(s.karty_na_obrazovke().iter().any(|x| x.0 == z), "zameraná karta je na obrazovke");
    }
    // posledný titul preč → prázdne Obľúbené (rada, ako pridať), zameranie mimo mriežky
    let mut s = KniznicaS3::zoznamu(StupnicaTv::REFERENCNA, "s3-zoznam:obľúbené", "Obľúbené");
    s.nastav_zoznam_oblubenych();
    odpovedz(&mut s, 1, None);
    k(&mut s, Kluc::Koniec);
    let id = s.zamerany_titul().expect("karta").id.clone();
    s.udalost(UdalostKniznice::Oznacene { id, oblubene: false, ok: true });
    assert!(s.polozky().is_empty() && s.zamerany_titul().is_none());
    let _ = s.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }, 1.0);
    // mimo zoznamu Obľúbených titul ostáva, len ★ (karta sa prekreslí)
    let mut s = s_filmami(StupnicaTv::REFERENCNA);
    let id = s.polozky()[0].id.clone();
    assert!(matches!(s.nastav_oblubene(&id, true), AkciaS3::Prekresli(_)));
    assert_eq!(s.nastav_oblubene(&id, true), AkciaS3::Nic, "bez zmeny nič");
    assert_eq!(s.nastav_oblubene("nie-je", true), AkciaS3::Nic);
    assert!(s.polozky()[0].pouzivatel.oblubene);
}

/// **H190 D2:** ★ na karte Obľúbených – hviezda vo farbe textu na kruhu vo farbe okolia: kontrast aspoň 4,5 : 1
/// vo všetkých témach aj vo vianočnom vzhľade; kreslí sa (karta v Obľúbených má v rohu iné body ako bez nej).
#[test]
fn h190_hviezda_oblubenych_kontrast() {
    for t in TEMY.iter().chain(orchidea_vzhlad::tema::VIANOCNE.iter()) {
        let p = orchidea_vzhlad::kontrast::pomer(t.text, t.okolie);
        assert!(p >= 4.5, "{}: ★ {p:.2} : 1", t.meno);
    }
    let v = Vzhlad {
        tema: &orchidea_vzhlad::tema::NOC_VIANOCE,
        pozadie: PozadieDomova::Farebne,
        jazyk: Jazyk::Sk,
    };
    let mut s = s_filmami(StupnicaTv::REFERENCNA);
    let bez = s.kresli(&v, 1.0).p;
    let id = s.polozky()[0].id.clone();
    s.nastav_oblubene(&id, true);
    let s_hviezdou = s.kresli(&v, 1.0).p;
    let (_, o) = s.karty_na_obrazovke().into_iter().find(|x| x.0 == id).expect("karta");
    // pravý horný roh karty
    let (x0, y0) = ((o.x + o.w * 0.6) as usize, o.y as usize);
    let (x1, y1) = ((o.x + o.w) as usize, (o.y + o.h * 0.3) as usize);
    let rozdiel = (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| bez.body[y * bez.sirka + x] != s_hviezdou.body[y * s_hviezdou.sirka + x])
        .count();
    assert!(rozdiel > 50, "★ v rohu karty ({rozdiel} bodov)");
}

/// **H172b (vlastník 10. 12. 19:05–19:09):** Moje filtre (šablóny) a Vymazať filtre v hlavičke Náhodného výberu.
#[test]
fn h172b_moje_filtre_a_vymazat_filtre() {
    use orchidea_tv::s3::{FiltreNahodneho, SablonaFiltrov, StavNahodneho};
    let f0 = FiltreNahodneho::z_nastavenia("v2;d=film;g=Horor;n=7");
    let mut s = KniznicaS3::nahodneho(StupnicaTv::REFERENCNA, f0.clone());
    s.udalost(UdalostKniznice::Navrhy { tituly: navrhy(5), z_kolkych: 50, opakuju_sa: false });
    let sablona =
        |m: &str, t: &str| SablonaFiltrov { meno: m.into(), filtre: FiltreNahodneho::z_nastavenia(t) };
    let sablony = vec![
        sablona("Horory", "v2;d=film;g=Horor;n=7"),
        sablona("Kórejské thrillery", "v2;g=Thriller;zv=ko"),
    ];
    assert!(matches!(s.udalost(UdalostKniznice::Sablony(sablony.clone())), AkciaS3::Prekresli(_)));
    assert_eq!(s.udalost(UdalostKniznice::Sablony(sablony.clone())), AkciaS3::Nic, "rovnaké – nič");
    assert_eq!(s.zvolena_sablona().map(|x| x.meno.as_str()), Some("Horory"), "filtre = šablóna");
    assert!(!format!("{:?}", sablony[1]).contains("Kórejské"), "Debug bez mena");
    // poradie hlavičky: Moje filtre (0), Ďalšie návrhy (1 – zameranie), Filtre (2), Vymazať filtre (3)
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(1));
    // Moje filtre → druhá šablóna = hneď návrhy s jej filtrami (Ďalšie návrhy potom podľa nej)
    k(&mut s, Kluc::Vlavo);
    assert!(matches!(k(&mut s, Kluc::Ok), AkciaS3::Prekresli(_)));
    assert!(s.panel_otvoreny());
    k(&mut s, Kluc::Dole);
    let AkciaS3::NahodneNavrhy { filtre, dalsie } = k(&mut s, Kluc::Ok) else { panic!("šablóna") };
    assert!(!dalsie && *filtre == sablony[1].filtre && !s.panel_otvoreny());
    assert_eq!(s.zvolena_sablona().map(|x| x.meno.as_str()), Some("Kórejské thrillery"));
    assert_eq!(s.stav_nahodneho(), StavNahodneho::Hladam);
    // + Uložiť súčasné filtre (pod čiarou) → hostiteľ sa spýta na meno
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Dole);
    assert_eq!(k(&mut s, Kluc::Ok), AkciaS3::UlozSablonu);
    // Upraviť šablóny → druhá → Premenovať / Zmazať
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Koniec);
    assert!(matches!(k(&mut s, Kluc::Ok), AkciaS3::Prekresli(_)), "Upraviť šablóny");
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Ok);
    assert_eq!(k(&mut s, Kluc::Ok), AkciaS3::PremenujSablonu(1));
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Koniec);
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Dole);
    // H200 (H204 d4): Zmazať až po potvrdení – zameranie na Zrušiť
    assert!(matches!(k(&mut s, Kluc::Ok), AkciaS3::Prekresli(_)));
    let (riadky, z) = s.riadky_panela(Jazyk::Sk).unwrap();
    assert_eq!((riadky.as_slice(), z), (&["Naozaj zmazať".to_string(), "Zrušiť".to_string()][..], 1));
    k(&mut s, Kluc::Hore);
    assert_eq!(k(&mut s, Kluc::Ok), AkciaS3::ZmazSablonu(0));
    // hostiteľ pošle šablóny bez zmazanej – panel ostane v rozsahu
    s.udalost(UdalostKniznice::Sablony(sablony[1..].to_vec()));
    assert!(s.panel_otvoreny());
    k(&mut s, Kluc::Spat);
    k(&mut s, Kluc::Spat);
    assert!(!s.panel_otvoreny());
    // Vymazať filtre (3): filtre preč (počet ostáva), obrazovka prázdna – žiadny film, nič sa nehľadá
    s.udalost(UdalostKniznice::Navrhy { tituly: navrhy(5), z_kolkych: 50, opakuju_sa: false });
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Hore);
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(1), "▲ z mriežky na Ďalšie návrhy");
    k(&mut s, Kluc::Vpravo);
    k(&mut s, Kluc::Vpravo);
    assert!(matches!(k(&mut s, Kluc::Ok), AkciaS3::Prekresli(_)));
    assert_eq!(s.pocet(), 0);
    assert_eq!(s.stav_nahodneho(), StavNahodneho::Vymazane);
    assert_eq!(s.nastavenie_nahodneho().as_deref(), Some("v2;d=vsetko;n=10"));
    assert!(s.zvolena_sablona().is_none());
    // obraz: dlhé meno šablóny a všetky prvky v bezpečnej ploche aj pri najväčšom písme (kreslenie bez paniky)
    for st in [StupnicaTv::REFERENCNA, stupnica(VelkostPisma::Najvacsie)] {
        let mut s = KniznicaS3::nahodneho(st, sablony[1].filtre.clone());
        s.udalost(UdalostKniznice::Sablony(vec![sablona(
            &"Veľmi dlhé meno šablóny ".repeat(3),
            "v2;g=Thriller;zv=ko",
        )]));
        let _ = s.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }, 1.0);
    }
}

/// **H200:** Upraviť šablóny – pod čiarou Uložiť do súboru MOJE-FILTRE.TXT (keď sú šablóny) a Načítať zo súboru (aj
/// bez šablón – nová krabička; nález H204 D3: riadok „Upraviť šablóny…“ viditeľný); hlásenie hostiteľa do ďalšieho
/// klávesu, pri veľkom písme pod hlavičkou. Každý krok overí zameraný riadok (bez slepého pohybu).
#[test]
fn h200_moje_filtre_subor() {
    use orchidea_tv::s3::{FiltreNahodneho, SablonaFiltrov};
    let zamerany = |s: &KniznicaS3| {
        let (r, z) = s.riadky_panela(Jazyk::Sk).expect("panel");
        r[z].clone()
    };
    let f = FiltreNahodneho::z_nastavenia("v2;g=Horor");
    let mut s = KniznicaS3::nahodneho(StupnicaTv::REFERENCNA, f.clone());
    s.udalost(UdalostKniznice::Navrhy { tituly: navrhy(5), z_kolkych: 50, opakuju_sa: false });
    // bez šablón: Moje filtre = + Uložiť súčasné filtre, Upraviť šablóny… (oba nakreslené)
    k(&mut s, Kluc::Vlavo);
    k(&mut s, Kluc::Ok);
    let (riadky, z) = s.riadky_panela(Jazyk::Sk).unwrap();
    assert_eq!(riadky, ["+ Uložiť súčasné filtre", "Upraviť šablóny…"]);
    assert_eq!(z, 0);
    k(&mut s, Kluc::Dole);
    assert_eq!(zamerany(&s), "Upraviť šablóny…");
    k(&mut s, Kluc::Ok);
    assert_eq!(s.riadky_panela(Jazyk::Sk).unwrap().0, ["Načítať z MOJE-FILTRE.TXT"]);
    assert_eq!(k(&mut s, Kluc::Ok), AkciaS3::NacitajSablonyZoSuboru);
    assert!(!s.panel_otvoreny());
    // so šablónou: Uložiť do súboru, Načítať zo súboru
    s.udalost(UdalostKniznice::Sablony(vec![SablonaFiltrov { meno: "Horory".into(), filtre: f }]));
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Koniec);
    assert_eq!(zamerany(&s), "Upraviť šablóny…");
    k(&mut s, Kluc::Ok);
    let (riadky, _) = s.riadky_panela(Jazyk::Sk).unwrap();
    assert_eq!(riadky, ["Horory", "Uložiť do MOJE-FILTRE.TXT", "Načítať z MOJE-FILTRE.TXT"]);
    k(&mut s, Kluc::Dole);
    assert_eq!(zamerany(&s), "Uložiť do MOJE-FILTRE.TXT");
    assert_eq!(k(&mut s, Kluc::Ok), AkciaS3::UlozSablonyDoSuboru);
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Koniec);
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Koniec);
    assert_eq!(zamerany(&s), "Načítať z MOJE-FILTRE.TXT");
    assert_eq!(k(&mut s, Kluc::Ok), AkciaS3::NacitajSablonyZoSuboru);
    // hlásenie hostiteľa do ďalšieho klávesu
    assert!(matches!(
        s.udalost(UdalostKniznice::Hlasenie("s3.sablony.subor_ulozeny")),
        AkciaS3::Prekresli(_)
    ));
    assert_eq!(s.hlasenie(), Some("s3.sablony.subor_ulozeny"));
    k(&mut s, Kluc::Vpravo);
    assert_eq!(s.hlasenie(), None);
    // obraz: hlásenie vedľa tlačidiel alebo (najväčšie písmo, dlhé meno šablóny) v riadku pod hlavičkou
    for st in [StupnicaTv::REFERENCNA, stupnica(VelkostPisma::Najvacsie)] {
        let f = FiltreNahodneho::z_nastavenia("v2;g=Thriller");
        let mut s = KniznicaS3::nahodneho(st, f.clone());
        s.udalost(UdalostKniznice::Sablony(vec![SablonaFiltrov {
            meno: "Veľmi dlhé meno šablóny".into(),
            filtre: f,
        }]));
        s.udalost(UdalostKniznice::Hlasenie("s3.sablony.subor_nacitany"));
        let _ = s.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }, 1.0);
    }
}

/// **H200 (nález H204 d3):** Vymazať filtre počas „Hľadám…“ – neskoršia odpoveď obrazovku nenaplní; Ďalšie návrhy
/// potom áno.
#[test]
fn h200_vymazat_pocas_hladania() {
    use orchidea_tv::s3::StavNahodneho;
    let mut s = KniznicaS3::nahodneho(StupnicaTv::REFERENCNA, Default::default());
    s.udalost(UdalostKniznice::StavNahodneho(StavNahodneho::Hladam));
    s.vymaz_filtre();
    s.udalost(UdalostKniznice::Navrhy { tituly: navrhy(3), z_kolkych: 50, opakuju_sa: false });
    assert_eq!((s.pocet(), s.stav_nahodneho()), (0, StavNahodneho::Vymazane));
    assert!(
        matches!(s.udalost(UdalostKniznice::Kluc(Kluc::Ok)), AkciaS3::NahodneNavrhy { .. }),
        "Ďalšie návrhy"
    );
    s.udalost(UdalostKniznice::Navrhy { tituly: navrhy(3), z_kolkych: 50, opakuju_sa: false });
    assert_eq!(s.pocet(), 3);
}

#[test]
fn kniznica_s_triedenim_od_prvej_ziadosti() {
    let mut s = KniznicaS3::s_triedenim(StupnicaTv::REFERENCNA, Zalozka::Serialy, Triedenie::Pridane);
    assert_eq!((s.zalozka(), s.triedenie()), (Zalozka::Serialy, Triedenie::Pridane));
    let f = s.potrebna_strana().unwrap();
    assert_eq!(f.druh.as_deref(), Some("series"));
    assert_eq!((f.triedenie.as_deref(), f.poradie.as_deref()), (Some("added"), Some("desc")));
    assert!(s.potrebna_strana().is_none(), "žiadosť raz");
    let s = KniznicaS3::s_triedenim(StupnicaTv::REFERENCNA, Zalozka::Filmy, Triedenie::Nazov);
    assert_eq!(s.triedenie(), Triedenie::Nazov);
}

#[test]
fn hladanie() {
    let mut s = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Hladat);
    assert_eq!(s.potrebna_strana(), None, "prázdny text – nič sa nepýta");
    // H207: zameranie na poli v hlavičke, klávesnica až po vstupe do poľa (OK)
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(0));
    assert!(!s.klavesnica_vidno());
    k(&mut s, Kluc::Ok);
    assert!(s.klavesnica_vidno());
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(0, 0));
    // USB klávesnica / SMS: veľké písmená sa zmenšia, medzera nie na začiatku ani dvakrát
    k(&mut s, Kluc::Znak(' '));
    for c in "Hory  na".chars() {
        k(&mut s, Kluc::Znak(c));
    }
    assert_eq!(s.hladany_text(), "hory na");
    k(&mut s, Kluc::Zmaz);
    let f = s.potrebna_strana().expect("hľadanie");
    assert_eq!(
        (f.hladaj.as_deref(), f.druh.as_deref(), f.triedenie.as_deref()),
        (Some("hory n"), None, None)
    );
    // klávesnica na obrazovke (H411: QWERTZ): OK na „q“ (rad 0, stĺpec 0), Medzera, ⌫ – H209 D3: po šípke (Enter
    // hneď po písaní z USB klávesnice by vyhľadal)
    k(&mut s, Kluc::Vpravo);
    k(&mut s, Kluc::Vlavo);
    k(&mut s, Kluc::Ok);
    assert_eq!(s.hladany_text(), "hory nq");
    for _ in 0..3 {
        k(&mut s, Kluc::Dole);
    }
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(3, 0));
    // H437: ▼ z dolného radu dookola do prvého, ▲ späť
    k(&mut s, Kluc::Dole);
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(0, 0));
    k(&mut s, Kluc::Hore);
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(0), "z prvého radu ▲ do poľa");
    k(&mut s, Kluc::Dole);
    for _ in 0..3 {
        k(&mut s, Kluc::Dole);
    }
    // H437: ▶ na konci radu bez výsledkov dookola na začiatok; ◀ na začiatku radu nič (H70: hostiteľ otvorí menu)
    assert_eq!(k(&mut s, Kluc::Vlavo), AkciaS3::Nic);
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(3, 0));
    for _ in 0..7 {
        k(&mut s, Kluc::Vpravo);
    }
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(3, 8));
    k(&mut s, Kluc::Vpravo);
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(3, 0));
    // H411: dolný rad ?123, ◀, ▶, H420: 🌐, Medzera (2 stĺpce), -, :, Hľadať (2 stĺpce); ⌫ v treťom rade vpravo
    for (n, st) in [(1, 1), (1, 2), (1, 3), (1, 4), (1, 6), (1, 7), (1, 8)] {
        for _ in 0..n {
            k(&mut s, Kluc::Vpravo);
        }
        assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(3, st));
    }
    k(&mut s, Kluc::Hore);
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(2, 8));
    k(&mut s, Kluc::Vpravo);
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(2, 9));
    k(&mut s, Kluc::Ok);
    assert_eq!(s.hladany_text(), "hory n");
    k(&mut s, Kluc::Dole);
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(3, 8), "z ⌫ dole na Hľadať");
    k(&mut s, Kluc::Vlavo);
    // novšia žiadosť nahradí staršiu; výsledky vpravo od klávesnice
    let f = s.potrebna_strana().unwrap();
    assert_eq!(f.hladaj.as_deref(), Some("hory n"));
    s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("h", 0, 12, None))));
    assert_eq!(s.pocet(), 12);
    k(&mut s, Kluc::Hore);
    for _ in 0..6 {
        k(&mut s, Kluc::Vpravo);
    }
    assert!(matches!(s.zameranie(), ZonaKniznice::Mriezka(_)), "{:?}", s.zameranie());
    let ZonaKniznice::Mriezka(i) = s.zameranie() else { unreachable!() };
    assert_eq!(k(&mut s, Kluc::Ok), AkciaS3::Otvor(format!("h{i}")));
    // vľavo z prvého stĺpca späť na klávesnicu, Späť na klávesnicu a záložky
    for _ in 0..10 {
        if !matches!(s.zameranie(), ZonaKniznice::Mriezka(_)) {
            break;
        }
        k(&mut s, Kluc::Vlavo);
    }
    assert!(
        matches!(s.zameranie(), ZonaKniznice::Klavesnica(_, 9) | ZonaKniznice::Klavesnica(3, 8)),
        "{:?}",
        s.zameranie()
    );
    for _ in 0..8 {
        k(&mut s, Kluc::Hore);
    }
    // H207: z prvého radu klávesnice hore do poľa, vpravo tlačidlo Hľadať
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(0));
    k(&mut s, Kluc::Vpravo);
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(1));
    let pred = s.karty_na_obrazovke()[0].1;
    k(&mut s, Kluc::Ok);
    // vyhľadané: klávesnica preč, výsledky cez celú šírku, zameranie na prvý výsledok
    assert!(!s.klavesnica_vidno());
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0));
    assert!(s.karty_na_obrazovke()[0].1.x < pred.x - 300.0, "výsledky od ľavého okraja");
    assert_eq!(s.hladany_text(), "hory n", "pole s textom ostáva");
    // Späť z výsledkov na pole, Späť z poľa zavrie
    k(&mut s, Kluc::Spat);
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(0));
    assert_eq!(k(&mut s, Kluc::Spat), AkciaS3::Zavriet);
}

#[test]
fn kazda_karta_a_klaves_dosiahnutelne() {
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let st = stupnica(vp);
        // bez plagátov: zameranie od nich nezávisí a každý klon stavu by ich kopíroval
        let mut s = KniznicaS3::nova(st, Zalozka::Filmy);
        odpovedz(&mut s, 60, Some("k2"));
        let f = s.potrebna_strana();
        assert!(f.is_none());
        // prehľadanie stavov ovládačom
        // stav sa zaradí len raz (pri zaradení), aby zásobník nerástol – slabé zariadenie má 512 MB až 1 GB
        let mut videne = BTreeSet::from([format!("{:?}", s.zameranie())]);
        let mut cesta = vec![s.clone()];
        while let Some(mut x) = cesta.pop() {
            if let ZonaKniznice::Mriezka(i) = x.zameranie() {
                let karta = x.karty_na_obrazovke().into_iter().find(|(id, _)| *id == format!("movie{i}"));
                let (_, o) = karta.unwrap_or_else(|| panic!("zameraná karta {i} nie je na obrazovke"));
                assert!(
                    o.y >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5
                        && o.y + o.h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5,
                    "karta {i} celá"
                );
            }
            for kl in [Kluc::Hore, Kluc::Dole, Kluc::Vlavo, Kluc::Vpravo] {
                let mut y = x.clone();
                y.udalost(UdalostKniznice::Kluc(kl));
                y.potrebna_strana();
                if videne.insert(format!("{:?}", y.zameranie())) {
                    cesta.push(y);
                }
            }
            let _ = x.potrebne_obrazky();
        }
        for i in 0..60 {
            assert!(videne.contains(&format!("Mriezka({i})")), "{}: karta {i}", vp.text());
        }
        // H121: v hlavičke len „Filtre:“
        assert!(videne.contains("Hlavicka(0)") && !videne.contains("Hlavicka(1)"));
    }
    let mut s = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Hladat);
    // H207: klávesnica po vstupe do poľa
    let mut s2 = s.clone();
    s2.udalost(UdalostKniznice::Kluc(Kluc::Ok));
    let mut videne = BTreeSet::from([format!("{:?}", s2.zameranie())]);
    let mut cesta = vec![s2];
    while let Some(x) = cesta.pop() {
        for kl in [Kluc::Hore, Kluc::Dole, Kluc::Vlavo, Kluc::Vpravo] {
            let mut y = x.clone();
            y.udalost(UdalostKniznice::Kluc(kl));
            if videne.insert(format!("{:?}", y.zameranie())) {
                cesta.push(y);
            }
        }
    }
    for r in 0..3 {
        for c in 0..10 {
            assert!(videne.contains(&format!("Klavesnica({r}, {c})")), "kláves {r},{c}");
        }
    }
    // H411: dolný rad – každý kláves raz (v prvom stĺpci), stĺpce vnútri širokých klávesov nie
    // (H420: 🌐 v stĺpci 3, medzera 4 – 5)
    for c in [0, 1, 2, 3, 4, 6, 7, 8] {
        assert!(videne.contains(&format!("Klavesnica(3, {c})")), "kláves 3,{c}");
    }
    assert!(!videne.contains("Klavesnica(3, 5)") && !videne.contains("Klavesnica(3, 9)"));
    for kl in ["Hlavicka(0)", "Hlavicka(1)"] {
        assert!(videne.contains(kl), "{kl}");
    }
    assert_eq!(
        k(&mut s, Kluc::Ok),
        AkciaS3::Prekresli(orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0))
    );
}

#[test]
fn obrazky_raz_a_prekreslenie_karty() {
    let mut s = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Filmy);
    odpovedz(&mut s, 60, Some("k2"));
    let z = s.potrebne_obrazky();
    let (st, rd) = s.rozmer_mriezky();
    assert!(!z.is_empty() && z.len() <= st * (rd + 2), "viditeľné a rad pod nimi: {}", z.len());
    assert!(s.potrebne_obrazky().is_empty(), "každý raz");
    let id = z[0].id.clone();
    let a = s.udalost(UdalostKniznice::Obrazok(id, ukazka::obrazok_s3(1, 210, 315)));
    let AkciaS3::Prekresli(o) = a else { panic!("{a:?}") };
    assert!(o.w < 400.0 && o.h < 700.0, "len karta s textami pod ňou: {o:?}");
}

/// H58 (A): predčítanie – ďalšia obrazovka radov pod viditeľnými (a rad nad nimi), H65: potom druhá obrazovka
/// a druhý rad nad; bez viditeľných, bez tých, čo už sú; nič nemení (viditeľné sa pýtajú ďalej, každé raz).
#[test]
fn predcitanie_obrazkov_dalsie_rady() {
    let mut s = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Filmy);
    odpovedz(&mut s, 60, Some("k2"));
    let p = s.predcitanie_obrazkov();
    let viditelne: BTreeSet<String> = s.potrebne_obrazky().into_iter().map(|z| z.id).collect();
    let (st, rd) = s.rozmer_mriezky();
    assert!(
        !p.is_empty() && p.len() <= st * (2 * rd + 2),
        "najviac dve obrazovky a dva rady: {} ({st} × {rd})",
        p.len()
    );
    assert!(p.iter().all(|z| !viditelne.contains(&z.id)), "bez viditeľných");
    let ids: BTreeSet<String> = p.iter().map(|z| z.id.clone()).collect();
    assert_eq!(ids.len(), p.len(), "každý raz");
    assert_eq!(s.predcitanie_obrazkov(), p, "nič nemení");
    // plagát, ktorý už je, sa nepredčítava
    let prvy = p[0].id.clone();
    s.udalost(UdalostKniznice::Obrazok(prvy.clone(), ukazka::obrazok_s3(1, 210, 315)));
    assert!(s.predcitanie_obrazkov().iter().all(|z| z.id != prvy));
}

/// Stavy na kreslenie: Filmy so zameranou kartou v treťom rade, hlavička, hľadanie s výsledkami, prázdne hľadanie.
fn stavy(st: StupnicaTv) -> Vec<(&'static str, KniznicaS3)> {
    let mut mriezka = s_filmami(st);
    for kl in [Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Vpravo] {
        k(&mut mriezka, kl);
    }
    let hlavicka = s_filmami(st);
    let mut hladanie = KniznicaS3::nova(st, Zalozka::Hladat);
    // H207: vstup do poľa (klávesnica), písanie, výsledky vpravo od klávesnice
    k(&mut hladanie, Kluc::Ok);
    for c in "polárna noc".chars() {
        k(&mut hladanie, Kluc::Znak(c));
    }
    odpovedz(&mut hladanie, 9, None);
    for z in hladanie.potrebne_obrazky() {
        hladanie.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(3, 210, 315)));
    }
    k(&mut hladanie, Kluc::Dole);
    // H207: kláves Hľadať – klávesnica zmizne, výsledky cez celú šírku
    let mut vyhladane = hladanie.clone();
    // H411: dolný rad ?123, ◀, ▶, H420: 🌐, medzera, -, :, Hľadať (stĺpec 8)
    // (H437: klávesnica ide dookola – z druhého radu dva razy ▼)
    for kl in [Kluc::Dole; 2].into_iter().chain([Kluc::Vpravo; 7]).chain([Kluc::Ok]) {
        k(&mut vyhladane, kl);
    }
    assert!(!vyhladane.klavesnica_vidno());
    for z in vyhladane.potrebne_obrazky() {
        vyhladane.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(3, 210, 315)));
    }
    let mut vyhladane_pole = vyhladane.clone();
    k(&mut vyhladane_pole, Kluc::Spat);
    let prazdne = KniznicaS3::nova(st, Zalozka::Hladat);
    let mut prazdne_klavesnica = KniznicaS3::nova(st, Zalozka::Hladat);
    k(&mut prazdne_klavesnica, Kluc::Ok);
    let mut nic = KniznicaS3::nova(st, Zalozka::Serialy);
    odpovedz(&mut nic, 0, None);
    let mut zoznam =
        KniznicaS3::zoznamu(st, "z7", "Zoznam s veľmi dlhým menom, ktorý sa do nadpisu ani náhodou nezmestí");
    odpovedz(&mut zoznam, 30, None);
    // panely (H121): zoznam Filtre so zvoleným filtrom, dlhé hodnoty, krajiny, jazyky; žánre – načítavam;
    // filtre náhodného výberu a ich možnosti; hlásenie náhodného výberu
    let mut zoradenie = s_filmami(st);
    k(&mut zoradenie, Kluc::Ok);
    let mut filtre = s_filmami(st);
    filtre.udalost(UdalostKniznice::Zanre(vec!["Dobrodružný a rodinný animovaný film".into()]));
    filtre.udalost(UdalostKniznice::Krajiny(vec![
        "Spojené kráľovstvo Veľkej Británie a Severného Írska".into(),
    ]));
    k(&mut filtre, Kluc::Ok);
    for _ in 0..4 {
        k(&mut filtre, Kluc::Dole);
    }
    k(&mut filtre, Kluc::Ok);
    k(&mut filtre, Kluc::Dole);
    k(&mut filtre, Kluc::Ok);
    k(&mut filtre, Kluc::Ok);
    for _ in 0..4 {
        k(&mut filtre, Kluc::Dole);
    }
    let mut roky = filtre.clone();
    k(&mut roky, Kluc::Dole);
    k(&mut roky, Kluc::Dole);
    k(&mut roky, Kluc::Ok);
    for _ in 0..12 {
        k(&mut roky, Kluc::Dole);
    }
    let mut zanre = s_filmami(st);
    k(&mut zanre, Kluc::Ok);
    for _ in 0..4 {
        k(&mut zanre, Kluc::Dole);
    }
    k(&mut zanre, Kluc::Ok);
    // H172: obrazovka Náhodný výber – návrhy s dlhým zhrnutím filtrov, panel filtrov, možnosti so zaškrtávaním
    let filtre_n = orchidea_tv::s3::FiltreNahodneho::z_nastavenia(
        "v2;d=serial;g=Dobrodružný a rodinný animovaný film,Horor;zv=cs,sk;ti=en;n=20",
    );
    let mut navrhy_n = KniznicaS3::nahodneho(st, filtre_n);
    navrhy_n.udalost(UdalostKniznice::Navrhy { tituly: navrhy(20), z_kolkych: 999, opakuju_sa: true });
    let mut nahodny = navrhy_n.clone();
    nahodny.udalost(UdalostKniznice::Zanre(vec!["Dobrodružný a rodinný animovaný film".into()]));
    nahodny.udalost(UdalostKniznice::Krajiny(vec![
        "Spojené kráľovstvo Veľkej Británie a Severného Írska".into(),
    ]));
    nahodny.otvor_filtre_nahodneho();
    let mut nahodny_moznosti = nahodny.clone();
    k(&mut nahodny_moznosti, Kluc::Dole);
    k(&mut nahodny_moznosti, Kluc::Ok);
    // H207: Krajina pôvodu – pozerané, pevné a abecedná časť s čiarami; posun na koniec zoznamu
    let mut nahodny_krajiny = nahodny.clone();
    nahodny_krajiny.udalost(UdalostKniznice::KrajinyPozerane(vec!["JP".into(), "XX".into()]));
    for kl in [Kluc::Dole, Kluc::Dole, Kluc::Ok] {
        k(&mut nahodny_krajiny, kl);
    }
    let mut nahodny_krajiny_koniec = nahodny_krajiny.clone();
    k(&mut nahodny_krajiny_koniec, Kluc::Koniec);
    let mut nahodne = KniznicaS3::nahodneho(st, Default::default());
    nahodne.udalost(UdalostKniznice::StavNahodneho(orchidea_tv::s3::StavNahodneho::Nic));
    let mut hladam = KniznicaS3::nahodneho(st, Default::default());
    k(&mut hladam, Kluc::Ok);
    // H248: Obľúbené – „Vymazať všetko“ zamerané a okno s otázkou (zameranie na Nie)
    let mut oblubene = KniznicaS3::zoznamu(st, "s3-zoznam:obľúbené", "Obľúbené");
    oblubene.nastav_zoznam_oblubenych();
    odpovedz(&mut oblubene, 30, None);
    k(&mut oblubene, Kluc::Hore);
    let mut okno = oblubene.clone();
    okno.udalost(UdalostKniznice::VsetkychVZozname(1234));
    k(&mut okno, Kluc::Ok);
    vec![
        ("Obľúbené – Vymazať všetko", oblubene),
        ("Obľúbené – okno Vymazať všetko", okno),
        ("mriežka", mriezka),
        ("hlavička", hlavicka),
        ("panel Filtre", zoradenie),
        ("hlavička so zvoleným filtrom", filtre),
        ("jazyky", roky),
        ("žánre – načítavam", zanre),
        ("návrhy náhodného výberu", navrhy_n),
        ("filtre náhodného výberu", nahodny),
        ("žánre náhodného výberu", nahodny_moznosti),
        ("krajiny náhodného výberu", nahodny_krajiny),
        ("krajiny náhodného výberu – koniec", nahodny_krajiny_koniec),
        ("náhodne nič", nahodne),
        ("náhodne hľadám", hladam),
        ("hľadanie", hladanie),
        ("vyhľadané", vyhladane),
        ("vyhľadané – pole", vyhladane_pole),
        ("prázdne", prazdne),
        ("prázdne s klávesnicou", prazdne_klavesnica),
        ("nič", nic),
        ("tituly zoznamu", zoznam),
    ]
}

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

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    // televízor pri 05 (95 × 54 cm) vo všetkých jazykoch a témach; 32″ a 55″ (zásada vlastníka 6. 12. 16:46 –
    // kompozícia pri každej veľkosti písma a viacerých televízoroch) v češtine a téme Noc
    let televizory: &[(u8, u8)] = if PLNE { &[(95, 54), (71, 40), (121, 68)] } else { &[(95, 54)] };
    let mut chyby = Vec::new();
    for &(sw, sh) in televizory {
        for &vp in &velkosti {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            let hlavny = (sw, sh) == (95, 54);
            let temy: Vec<&Tema> = if PLNE && hlavny && vp == VelkostPisma::Bezne {
                TEMY.iter().copied().filter(|t| t.tmava).collect()
            } else {
                vec![&NOC]
            };
            let stavy = stavy(st);
            for j in if hlavny { Jazyk::VSETKY.to_vec() } else { vec![Jazyk::Cs] } {
                for t in &temy {
                    let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                    for (meno_stavu, s) in &stavy {
                        let meno = format!("TV {sw}×{sh} {} {} {} {meno_stavu}", vp.text(), j.kod(), t.meno);
                        merat_kontrast(true);
                        let mut kr = s.kresli(&v, 1.0);
                        merat_kontrast(false);
                        let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                        let na_obrazovke = |m: &Meranie| {
                            m.y >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5
                                && m.y + m.h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5
                        };
                        for m in &merania {
                            if !na_obrazovke(m) {
                                chyby.push(format!("{meno}: „{}“ mimo bezpečnej plochy (zvisle)", m.co));
                            }
                            if let Some(min) = pozadovany_kontrast(t, m, true)
                                && m.najmensi + 1e-6 < min
                            {
                                chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", m.co, m.najmensi));
                            }
                            // H116: vodorovne bezpečná plocha akcie (3,5 %)
                            if m.x < TV_AKCIA_BEZ_OREZANIA_X - 0.5
                                || m.x + m.w > 1920.0 - TV_AKCIA_BEZ_OREZANIA_X + 0.5
                            {
                                chyby.push(format!("{meno}: „{}“ mimo bezpečnej plochy", m.co));
                            }
                            // H116: pod plagátom názov (2/3 popisu) a rok – najmenší rez obrazovky
                            if !m.ikona && m.velkost + 1e-3 < st.rok_karty().velkost {
                                chyby.push(format!("{meno}: „{}“ menší ako rok karty", m.co));
                            }
                        }
                        let texty: Vec<&Meranie> = merania
                            .iter()
                            .filter(|m| !m.ikona && !m.co.trim().is_empty() && na_obrazovke(m))
                            .collect();
                        for (i, a) in texty.iter().enumerate() {
                            for b in &texty[i + 1..] {
                                if a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y {
                                    chyby.push(format!("{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co));
                                }
                            }
                        }
                        let r = ramiky(&kr.p, t.zameranie);
                        if r != 1 {
                            chyby.push(format!("{meno}: rámikov {r}"));
                        }
                    }
                }
            }
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

#[test]
fn prekreslenie_len_zmien() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for zalozka in [Zalozka::Filmy, Zalozka::Hladat] {
        let mut s = if zalozka == Zalozka::Filmy {
            s_filmami(StupnicaTv::REFERENCNA)
        } else {
            let mut s = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Hladat);
            k(&mut s, Kluc::Ok);
            k(&mut s, Kluc::Znak('a'));
            odpovedz(&mut s, 20, None);
            s
        };
        let mut pred = s.kresli(&v, 1.0).p;
        let kroky = [
            Kluc::Dole,
            Kluc::Vpravo,
            Kluc::Vpravo,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Vlavo,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Vpravo,
            Kluc::Vlavo,
            Kluc::Dole,
            Kluc::Spat,
            Kluc::Vpravo,
        ];
        for (n, kl) in kroky.into_iter().enumerate() {
            let a = k(&mut s, kl);
            let po = s.kresli(&v, 1.0).p;
            for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                if x != y {
                    let (bx, by) = ((i % 1920) as f32 + 0.5, (i / 1920) as f32 + 0.5);
                    match &a {
                        AkciaS3::Prekresli(o)
                            if bx >= o.x && bx <= o.x + o.w && by >= o.y && by <= o.y + o.h => {}
                        _ => panic!("{zalozka:?} krok {n} {kl:?}: bod {bx},{by} zmenený mimo {a:?}"),
                    }
                }
            }
            pred = po;
        }
    }
}

/// **H72** (vlastník 7. 12. 20:56 na 02: „keď som klikol na Filmy, … v poslednom riadku sa nenačítali, až keď som
/// stlačil nejaké tlačidlo … posledný riadok vždy nezobrazí“): každý vypýtaný plagát, ktorý po doručení **bez
/// klávesu** zmení obraz, si vyžiada prekreslenie oblasti so všetkými zmenenými bodmi – aj v naznačenom rade pod
/// celými (kreslí sa aj pýta sa); pri každej veľkosti písma, na začiatku aj po posune mriežky.
#[test]
fn h72_dorucenie_plagatu_prekresli_aj_naznaceny_rad() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let velkosti: &[VelkostPisma] = if PLNE { &VelkostPisma::VSETKY } else { &[VelkostPisma::Bezne] };
    let mut naznacenych = 0;
    for &vp in velkosti {
        for posun in [0, 5] {
            let mut s = KniznicaS3::nova(stupnica(vp), Zalozka::Filmy);
            odpovedz(&mut s, 60, Some("k2"));
            for _ in 0..posun {
                k(&mut s, Kluc::Dole);
            }
            // hostiteľ po každom kroku zabudne vypýtané a pošle celý zoznam chýbajúcich (H42)
            s.zabudni_ziadosti();
            let cele: BTreeSet<String> = s.karty_na_obrazovke().into_iter().map(|(id, _)| id).collect();
            let mut pred = s.kresli(&v, 1.0).p;
            for z in s.potrebne_obrazky() {
                let i: usize = z.id.trim_start_matches(char::is_alphabetic).parse().unwrap_or(0);
                let a =
                    s.udalost(UdalostKniznice::Obrazok(z.id.clone(), ukazka::obrazok_s3(i + 1, 210, 315)));
                let po = s.kresli(&v, 1.0).p;
                if po.body == pred.body {
                    continue;
                }
                naznacenych += usize::from(!cele.contains(&z.id));
                for (j, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                    if x != y {
                        let (bx, by) = ((j % po.sirka) as f32 + 0.5, (j / po.sirka) as f32 + 0.5);
                        match &a {
                            AkciaS3::Prekresli(o)
                                if bx >= o.x && bx <= o.x + o.w && by >= o.y && by <= o.y + o.h => {}
                            _ => panic!(
                                "{} posun {posun}: plagát {} (naznačený rad: {}) zmenil bod {bx},{by}, ale {a:?}",
                                vp.text(),
                                z.id,
                                !cele.contains(&z.id)
                            ),
                        }
                    }
                }
                pred = po;
            }
        }
    }
    assert!(naznacenych > 0, "naznačený rad pod celými je na obraze a pýta sa");
}

/// Hustota mriežky (zásada vlastníka 6. 12. 16:46 – plocha využitá naplno): pri televízore pri 05, Bežnom písme
/// a ľavom menu len s ikonami aspoň 8 × 2 plagátov (6. 12.: 10 × 2; H116 – vlastník 8. 12.: celý názov pod plagátom,
/// stĺpec aspoň na bežný názov), pri Najväčšom písme aspoň 4 stĺpce.
#[test]
fn husta_mriezka_plagatov() {
    let lavy = |st: &StupnicaTv| {
        orchidea_tv::s3::menu_s3(*st, orchidea_tv::s3::PolozkaNavigacie::Filmy, false).sirka()
    };
    let st = stupnica(VelkostPisma::Bezne);
    let mut k = KniznicaS3::nova(st, Zalozka::Filmy);
    k.nastav_lavy_okraj(lavy(&st));
    let (s, r) = k.rozmer_mriezky();
    assert!(s >= 8 && r >= 2, "Bežné písmo: {s} × {r}");
    for vp in VelkostPisma::VSETKY {
        for (sw, sh) in [(95, 54), (71, 40), (121, 68)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            let mut k = KniznicaS3::nova(st, Zalozka::Filmy);
            k.nastav_lavy_okraj(lavy(&st));
            let (s, r) = k.rozmer_mriezky();
            assert!(s >= 4 && r >= 1, "TV {sw}×{sh} {}: {s} × {r}", vp.text());
        }
    }
}

/// H116 (vlastník 8. 12.: „netreba ho tam písať, názov je na posteri“): názov zameranej karty nie je v hlavičke –
/// je celý pod plagátom (stĺpec širší ako plagát, dva riadky); pri pohybe v mriežke sa pás hlavičky neprekreslí.
#[test]
fn nazov_zameranej_karty_len_pod_plagatom() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut s = s_filmami(StupnicaTv::REFERENCNA);
    let texty = |s: &KniznicaS3| {
        merat_kontrast(true);
        let mut kr = s.kresli(&v, 1.0);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default()
    };
    k(&mut s, Kluc::Dole);
    let t = texty(&s);
    assert!(!t.iter().any(|m| m.co.contains(" · 1990")), "v hlavičke bez názvu zameranej karty");
    // celý názov pod plagátom (jeden alebo dva riadky, bez „…“) a rok menším rezom
    let st = StupnicaTv::REFERENCNA;
    let riadky: Vec<&str> =
        t.iter().filter(|m| m.velkost == st.nazov_karty().velkost).map(|m| m.co.as_str()).collect();
    assert!(
        riadky.contains(&"Svetlo nad jazerom") || riadky.windows(2).any(|w| w == ["Svetlo nad", "jazerom"]),
        "{riadky:?}"
    );
    let nazov = t.iter().find(|m| m.co.starts_with("Svetlo")).expect("názov pod plagátom");
    let rok = t.iter().find(|m| m.co == "1990").expect("rok pod názvom");
    assert!(nazov.velkost == st.nazov_karty().velkost && rok.velkost < nazov.velkost, "{nazov:?} {rok:?}");
    let a = k(&mut s, Kluc::Vpravo);
    let AkciaS3::Prekresli(o) = a else { panic!("{a:?}") };
    assert!(o.y > TV_AKCIA_BEZ_OREZANIA_Y + 32.0, "pri pohybe v mriežke bez pásu hlavičky: {o:?}");
    assert!(t.iter().any(|m| m.co.starts_with("Mesto")));
}

/// H57 bod 3: pri pohybe v mriežke sa menia len časti (stará a nová karta, pás hlavičky s celým názvom);
/// `kresli_casti` a `kresli_oblast` dajú výrezy bod po bode rovnaké ako tie isté kusy z celého kreslenia.
#[test]
fn kresli_casti_ako_kusy_celeho() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mierky: &[f32] = if PLNE { &[2.0 / 3.0, 1.0] } else { &[1.0] };
    let kroky = [
        Kluc::Dole,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Vlavo,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Vpravo,
        Kluc::Dole,
    ];
    for &m in mierky {
        let mut s = s_filmami(stupnica(VelkostPisma::Bezne));
        let mut pred = s.kresli(&v, m).p;
        let mut male = 0;
        for (n, &kl) in kroky.iter().enumerate() {
            let a = k(&mut s, kl);
            for z in s.potrebne_obrazky() {
                let i: usize = z.id.trim_start_matches(char::is_alphabetic).parse().unwrap_or(0);
                s.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
            }
            let cele = s.kresli(&v, m);
            let AkciaS3::Prekresli(oblast) = a else {
                continue;
            };
            let casti = if s.casti_prekreslenia().is_empty() {
                vec![oblast]
            } else {
                s.casti_prekreslenia().to_vec()
            };
            if casti.iter().map(|c| c.w * c.h).sum::<f32>() < oblast.w * oblast.h * 0.8 {
                male += 1;
            }
            for (i, (x, y)) in pred.body.iter().zip(&cele.p.body).enumerate() {
                if x != y {
                    let (bx, by) = ((i % cele.p.sirka) as f32, (i / cele.p.sirka) as f32);
                    assert!(
                        casti.iter().any(|c| bx >= (c.x * m).floor()
                            && bx < ((c.x + c.w) * m).ceil()
                            && by >= (c.y * m).floor()
                            && by < ((c.y + c.h) * m).ceil()),
                        "krok {n} {kl:?} (mierka {m}): zmenený bod ({bx}, {by}) mimo {casti:?}"
                    );
                }
            }
            let (sk, vy) = s.kresli_oblast(&v, m, oblast);
            let (sk2, vz) = orchidea_tv::kreslenie::vyrez(&cele, oblast);
            assert!(sk == sk2 && vy == vz, "krok {n} {kl:?} (mierka {m}): výrez oblasti iný");
            for ((sk, vy), c) in s.kresli_casti(&v, m, &casti).into_iter().zip(&casti) {
                let (sk2, vz) = orchidea_tv::kreslenie::vyrez(&cele, *c);
                assert!(sk == sk2 && vy == vz, "krok {n} {kl:?} (mierka {m}): časť {c:?} iná");
            }
            pred = cele.p;
        }
        assert!(male >= 3, "časti menšie ako oblasť ({male}×)");
    }
}

/// **H194** (vlastník 10. 12. 17:33 na 02 – „DV P8“, „AAC 2.0“, „EAC3 5.1“ na plagátoch: „všetko odstrániť, na
/// plagátoch nič“; H170 odstránil len rozlíšenie): žiadna karta knižnice nekreslí odznak kvality servera – ani
/// rozlíšenie (4K), ani HDR / DV, ani zvuk; kvalita je len v detaile titulu.
#[test]
fn h194_plagat_bez_stitkov_kvality() {
    let s = s_filmami(stupnica(VelkostPisma::Bezne));
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    merat_kontrast(true);
    let mut kr = s.kresli(&v, 1.0);
    merat_kontrast(false);
    let texty: Vec<String> = kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
    assert!(!texty.is_empty(), "karty bez textu?");
    for o in ["4K", "HDR", "DV P8", "AAC 2.0", "EAC3 5.1", "Atmos"] {
        assert!(!texty.iter().any(|t| t.contains(o)), "{o} na plagáte: {texty:?}");
    }
}

/// **H194 (vlastník 10. 12. 18:16 na 02 – „čo najmenej klikania“):** ▶ z ľavého menu na Filmoch či Seriáloch ide
/// **na titul v mriežke** (pri prvom otvorení prvý titul), nie na Filtre; v mriežke ostáva naposledy zameraný titul;
/// Filtre sú ▲ z prvého radu. Kým tituly nie sú, prvý sa zameria, keď prídu (kláves medzitým to zruší). Náhodný
/// výber (Ďalšie návrhy) a Obľúbené (tituly zoznamu) rovnako; Hľadať ostáva na klávesnici.
#[test]
fn h194_vpravo_z_menu_na_titul() {
    let st = StupnicaTv::REFERENCNA;
    let mut s = s_filmami(st);
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(0), "Filtre");
    assert!(s.vstup_z_menu());
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0), "prvý titul");
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Vpravo);
    let z = s.zameranie();
    assert!(matches!(z, ZonaKniznice::Mriezka(i) if i > 0));
    assert!(!s.vstup_z_menu(), "v mriežke ostáva");
    assert_eq!(s.zameranie(), z, "naposledy zameraný titul");
    // Filtre ▲ z prvého radu
    k(&mut s, Kluc::Hore);
    k(&mut s, Kluc::Hore);
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(0));
    // tituly ešte nie sú: prvý po príchode strany
    let mut s = KniznicaS3::nova(st, Zalozka::Serialy);
    assert!(!s.vstup_z_menu());
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(0));
    odpovedz(&mut s, 30, None);
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0), "prvý titul, keď prišli");
    // kláves pred príchodom (človek si zvolil sám) – ostáva
    let mut s = KniznicaS3::nova(st, Zalozka::Serialy);
    s.vstup_z_menu();
    k(&mut s, Kluc::Vlavo);
    odpovedz(&mut s, 30, None);
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(0));
    // Hľadať: H207 – vstup do poľa, klávesnica sa ukáže
    let mut s = KniznicaS3::nova(st, Zalozka::Hladat);
    assert!(s.vstup_z_menu());
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(0, 0));
    assert!(s.klavesnica_vidno());
    // Náhodný výber: z Ďalších návrhov na prvý návrh (aj keď návrhy prídu neskôr)
    let mut s = KniznicaS3::nahodneho(st, Default::default());
    s.vstup_z_menu();
    s.udalost(UdalostKniznice::Navrhy { tituly: navrhy(10), z_kolkych: 50, opakuju_sa: false });
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0));
    let mut s = KniznicaS3::nahodneho(st, Default::default());
    s.udalost(UdalostKniznice::Navrhy { tituly: navrhy(10), z_kolkych: 50, opakuju_sa: false });
    // H172b: Ďalšie návrhy sú druhé (vľavo od nich Moje filtre)
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(1));
    assert!(s.vstup_z_menu());
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0));
    // Obľúbené / tituly zoznamu: z mena zoznamu na prvý titul
    let mut s = KniznicaS3::zoznamu(st, "z1", "Obľúbené");
    s.vstup_z_menu();
    odpovedz(&mut s, 5, None);
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0));
}

/// **H207 (vlastník 10. 12. 18:47 – „pohyb po písmenách trochu pomalý“):** pohyb po klávesnici prekreslí len starý
/// a nový kláves – časti prekreslenia sú dva malé obdĺžniky, zmenené body ležia len v nich a výrezy `kresli_casti`
/// sú bod po bode ako tie isté kusy celého kreslenia. Čas kreslenia častí vs. celej klávesnice (ako pred H207) sa
/// vypíše (meranie na tomto počítači – na krabičke ho dá denník „kláves → obraz“).
#[test]
fn h207_klavesnica_prekresli_len_dva_klavesy() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut s = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Hladat);
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Znak('m'));
    odpovedz(&mut s, 12, None);
    let mut pred = s.kresli(&v, 1.0).p;
    let mut cas_casti = std::time::Duration::ZERO;
    let mut krokov = 0;
    for kl in [
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Vlavo,
        // H411: štyri rady – dolný rad (◀, široká medzera)
        Kluc::Dole,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vlavo,
        Kluc::Hore,
        Kluc::Hore,
    ] {
        let a = k(&mut s, kl);
        let AkciaS3::Prekresli(o) = a else { panic!("{kl:?}: {a:?}") };
        let casti = s.casti_prekreslenia().to_vec();
        assert_eq!(casti.len(), 2, "{kl:?}: dva klávesy");
        for c in &casti {
            assert!(c.w < 400.0 && c.h < 120.0, "{kl:?}: malý kus {c:?}");
        }
        assert!(o.w * o.h < 300_000.0, "{kl:?}: oblasť {o:?}");
        let po = s.kresli(&v, 1.0).p;
        for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
            if x != y {
                let (bx, by) = ((i % 1920) as f32 + 0.5, (i / 1920) as f32 + 0.5);
                assert!(
                    casti.iter().any(|c| bx >= c.x && bx <= c.x + c.w && by >= c.y && by <= c.y + c.h),
                    "{kl:?}: bod {bx},{by} mimo častí {casti:?}"
                );
            }
        }
        let t = std::time::Instant::now();
        let vyrezy = s.kresli_casti(&v, 1.0, &casti);
        cas_casti += t.elapsed();
        krokov += 1;
        for (o, p) in &vyrezy {
            let (x0, y0) = (o.x as usize, o.y as usize);
            for yy in 0..p.vyska {
                for xx in 0..p.sirka {
                    assert_eq!(
                        p.body[yy * p.sirka + xx],
                        po.body[(y0 + yy) * 1920 + x0 + xx],
                        "{kl:?} výrez"
                    );
                }
            }
        }
        pred = po;
    }
    // pred H207: celá klávesnica s poľom (aj pod klávesnicou až po spodok mriežky)
    let stara = orchidea_tv::navigacia::Obdlznik::novy(0.0, 120.0, 700.0, 940.0);
    let t = std::time::Instant::now();
    for _ in 0..krokov {
        let _ = s.kresli_oblast(&v, 1.0, stara);
    }
    let cas_stary = t.elapsed();
    eprintln!(
        "H207 kláves → obraz (tento počítač): dva klávesy {:.1} ms, celá klávesnica {:.1} ms na krok",
        cas_casti.as_secs_f64() * 1000.0 / krokov as f64,
        cas_stary.as_secs_f64() * 1000.0 / krokov as f64
    );
}

/// **H207:** Hľadať – pole a tlačidlo v hlavičke napravo od nadpisu (v bezpečnej ploche, nad mriežkou), myš (klik
/// na pole = klávesnica, na kláves = písmeno, na tlačidlo = vyhľadať), Enter po písaní z USB klávesnice vyhľadá,
/// ▶ z ľavého menu s výsledkami na prvý výsledok.
#[test]
fn h207_pole_tlacidlo_mys_a_enter() {
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let st = stupnica(vp);
        let mut s = KniznicaS3::nova(st, Zalozka::Hladat);
        s.nastav_lavy_okraj(300.0);
        let (pole, tl) = (s.pole_hladania(), s.tlacidlo_hladania());
        assert!(pole.x > 300.0 + 100.0, "{}: pole napravo od nadpisu {pole:?}", vp.text());
        assert!(
            pole.x + pole.w < tl.x && tl.x + tl.w <= 1920.0 - TV_AKCIA_BEZ_OREZANIA_X + 0.5,
            "{pole:?} {tl:?}"
        );
        assert!((pole.y - tl.y).abs() < 0.5 && pole.y >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5);
        // myš: klik na pole – klávesnica; klik na kláves – písmeno
        let stred = |o: orchidea_tv::navigacia::Obdlznik| (o.x + o.w / 2.0, o.y + o.h / 2.0);
        let (x, y) = stred(pole);
        s.udalost(UdalostKniznice::Mys(Mys::Stlacenie { x, y }));
        assert!(s.klavesnica_vidno());
        let (x, y) = stred(s.klaves(1, 2).unwrap());
        s.udalost(UdalostKniznice::Mys(Mys::Pohyb { x, y }));
        assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(1, 2));
        s.udalost(UdalostKniznice::Mys(Mys::Stlacenie { x, y }));
        // H411: QWERTZ – druhý rad a s d …
        assert_eq!(s.hladany_text(), "d");
        odpovedz(&mut s, 10, None);
        // klik na tlačidlo Hľadať – klávesnica preč, výsledky
        let (x, y) = stred(s.tlacidlo_hladania());
        s.udalost(UdalostKniznice::Mys(Mys::Stlacenie { x, y }));
        assert!(!s.klavesnica_vidno());
        assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0));
        // USB klávesnica v poli (bez klávesnice na obrazovke): písanie a Enter = vyhľadať
        let mut u = KniznicaS3::nova(st, Zalozka::Hladat);
        for c in "noc".chars() {
            k(&mut u, Kluc::Znak(c));
        }
        assert!(!u.klavesnica_vidno());
        k(&mut u, Kluc::Ok);
        assert!(!u.klavesnica_vidno(), "Enter po písaní vyhľadá");
        assert_eq!(u.zameranie(), ZonaKniznice::Hlavicka(0), "výsledky ešte nie sú");
        odpovedz(&mut u, 5, None);
        assert_eq!(u.zameranie(), ZonaKniznice::Mriezka(0), "prvý výsledok, keď prišli");
        // OK na poli po vyhľadaní = nové hľadanie (klávesnica)
        k(&mut u, Kluc::Spat);
        k(&mut u, Kluc::Ok);
        assert!(u.klavesnica_vidno() && u.zameranie() == ZonaKniznice::Klavesnica(0, 0));
        // Späť z klávesnice – klávesnica zmizne, pole
        k(&mut u, Kluc::Spat);
        assert!(!u.klavesnica_vidno() && u.zameranie() == ZonaKniznice::Hlavicka(0));
        // ľavé menu: s výsledkami ▶ na prvý výsledok
        assert!(u.vstup_z_menu());
        assert_eq!(u.zameranie(), ZonaKniznice::Mriezka(0));
        // prázdny text: tlačidlo Hľadať = vstup do poľa
        let mut p = KniznicaS3::nova(st, Zalozka::Hladat);
        k(&mut p, Kluc::Vpravo);
        k(&mut p, Kluc::Ok);
        assert!(p.klavesnica_vidno());
    }
}

/// **H207 (vlastník 10. 12. 18:40–18:41):** filter Krajina pôvodu v Náhodnom výbere – riadok vždy (vlastná tabuľka
/// ISO 3166-1), viac krajín naraz, poradie: najčastejšie pozerané, pevné (ČR, SR, FR, ES, IT, DE, GB, US, severské,
/// východné), potom všetky ostatné podľa abecedy v jazyku rozhrania; skok na písmeno v abecednej časti; mená
/// v češtine, slovenčine aj angličtine; staré uložené mená sa prevedú na kódy.
#[test]
fn h207_krajina_povodu() {
    use orchidea_tv::s3::{FiltreNahodneho, RiadokNahodneho};
    let st = StupnicaTv::REFERENCNA;
    let mut kn = KniznicaS3::nahodneho(st, FiltreNahodneho::z_nastavenia("v2;k=Česko;n=10"));
    assert_eq!(kn.filtre_nahodneho_vyberu().unwrap().krajiny, ["CZ"], "staré meno → kód");
    kn.nastav_jazyk(Jazyk::Sk);
    kn.udalost(UdalostKniznice::KrajinyPozerane(vec!["JP".into(), "FR".into()]));
    let z = kn.zoznam_krajin(Jazyk::Sk);
    assert_eq!(z.len(), orchidea_lokalizacia::krajiny::KRAJINY.len());
    assert_eq!(&z[..4], ["Japonsko", "Francúzsko", "Česko", "Slovensko"]);
    // H237 (vlastník 12. 12., výklad A): za Slovenskom Južná Kórea, Spojené štáty, Čína, potom Španielsko (FR je hore)
    let meno = |k: &str| orchidea_lokalizacia::krajiny::meno(k, Jazyk::Sk).unwrap().to_string();
    assert_eq!(&z[4..8], [meno("KR"), meno("US"), meno("CN"), meno("ES")]);
    // pevné bez tých, čo sú medzi pozeranými (FR, JP): 15, posledná India; H217: potom Krajina neznáma; potom abeceda
    assert_eq!(z[16], "India");
    assert_eq!(z[17], "Krajina neznáma");
    assert_eq!(z[18], "Afganistan");
    let zaklad = |m: &str| m.chars().map(orchidea_tv::zoznam::zaklad).collect::<String>();
    for w in z[18..].windows(2) {
        assert!(zaklad(&w[0]) <= zaklad(&w[1]), "abeceda: {} {}", w[0], w[1]);
    }
    // anglicky: rovnaké kódy, mená po anglicky
    assert_eq!(&kn.zoznam_krajin(Jazyk::En)[..3], ["Japan", "France", "Czechia"]);
    // panel: Druh, Žáner, Krajina pôvodu (vždy, aj bez krajín zo servera)
    kn.otvor_filtre_nahodneho();
    for kl in [Kluc::Dole, Kluc::Dole, Kluc::Ok] {
        k(&mut kn, kl);
    }
    let (riadky, zam) = kn.riadky_panela(Jazyk::Sk).expect("možnosti krajiny");
    assert_eq!(riadky.len(), 1 + z.len(), "Všetky a krajiny");
    assert_eq!(riadky[zam], "Česko", "zameraná zvolená krajina");
    // písmeno T skočí do abecednej časti (Taliansko je medzi pevnými)
    k(&mut kn, Kluc::Znak('t'));
    let (riadky, zam) = kn.riadky_panela(Jazyk::Sk).unwrap();
    assert_eq!(riadky[zam], "Tadžikistan");
    k(&mut kn, Kluc::Znak('t'));
    assert_eq!(kn.riadky_panela(Jazyk::Sk).unwrap().0[kn.riadky_panela(Jazyk::Sk).unwrap().1], "Taiwan");
    // viac krajín naraz: OK pridá, panel ostáva
    k(&mut kn, Kluc::Ok);
    assert!(kn.panel_otvoreny());
    let f = kn.filtre_nahodneho_vyberu().unwrap().clone();
    assert_eq!(f.krajiny, ["CZ", "TW"]);
    assert!(f.zhrnutie(Jazyk::Sk).contains("Krajina pôvodu – Česko, Taiwan"), "{}", f.zhrnutie(Jazyk::Sk));
    assert!(f.zhrnutie(Jazyk::Cs).contains("Česko, Tchaj-wan"), "{}", f.zhrnutie(Jazyk::Cs));
    assert_eq!(FiltreNahodneho::meno_hodnoty(Jazyk::En, RiadokNahodneho::Krajina, "TW"), "Taiwan");
    // uložené ako kódy
    assert!(f.nastavenie().contains("k=CZ,TW"), "{}", f.nastavenie());
    // CH+ / Koniec v zozname
    k(&mut kn, Kluc::Koniec);
    assert_eq!(kn.riadky_panela(Jazyk::Sk).unwrap().1, z.len());
    // nič sa nenašlo a server krajiny neposiela → vysvetlenie
    let mut n = KniznicaS3::nahodneho(st, FiltreNahodneho::z_nastavenia("v2;k=FR;n=10"));
    n.udalost(UdalostKniznice::StavNahodneho(orchidea_tv::s3::StavNahodneho::Nic));
    merat_kontrast(true);
    let mut kr = n.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }, 1.0);
    merat_kontrast(false);
    let texty: Vec<String> = kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
    assert!(texty.iter().any(|t| t.starts_with("Krajina pôvodu titulov sa zatiaľ zisťuje")), "{texty:?}");
}

/// **H207:** každé meno krajiny (cs, sk, en) sa dá nakresliť písmom krabičky (žiadny „?“).
#[test]
fn h207_mena_krajin_v_pisme() {
    let p = orchidea_pismo::Pismo::stonka();
    let mut chyby = Vec::new();
    for kr in orchidea_lokalizacia::krajiny::KRAJINY {
        for m in [kr.cs, kr.sk, kr.en] {
            for c in m.chars().filter(|c| !c.is_whitespace() && !p.ma(*c)) {
                chyby.push(format!("{}: „{c}“ v {m}", kr.kod));
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// **H209 D3:** Enter z USB klávesnice v poli Hľadať vyhľadá aj pri klávesnici na obrazovke (nestlačí zameraný
/// kláves); OK na klávese obrazovky po šípke píše. **D2:** v zozname Krajina pôvodu hneď poznámka, kým tituly
/// krajinu nemajú; zmizne, keď zdroj krajiny dodá.
#[test]
fn h209_usb_enter_a_poznamka_krajiny() {
    let st = StupnicaTv::REFERENCNA;
    let mut s = KniznicaS3::nova(st, Zalozka::Hladat);
    k(&mut s, Kluc::Ok);
    assert!(s.klavesnica_vidno());
    for c in "hory".chars() {
        k(&mut s, Kluc::Znak(c));
    }
    k(&mut s, Kluc::Ok);
    assert_eq!(s.hladany_text(), "hory");
    assert!(!s.klavesnica_vidno(), "Enter vyhľadal");
    // po šípke OK na klávese obrazovky píše
    let mut s = KniznicaS3::nova(st, Zalozka::Hladat);
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Znak('x'));
    k(&mut s, Kluc::Vpravo);
    k(&mut s, Kluc::Ok);
    // H411: QWERTZ – prvý rad q w e …
    assert_eq!(s.hladany_text(), "xw");
    assert!(s.klavesnica_vidno());
    // D2: poznámka v zozname krajín
    use orchidea_tv::s3::FiltreNahodneho;
    let mut kn = KniznicaS3::nahodneho(st, FiltreNahodneho::default());
    kn.otvor_filtre_nahodneho();
    for kl in [Kluc::Dole, Kluc::Dole, Kluc::Ok] {
        k(&mut kn, kl);
    }
    assert_eq!(kn.poznamka_zoznamu(), Some("s3.nahodny.krajina_poznamka"));
    for j in Jazyk::VSETKY {
        merat_kontrast(true);
        let mut kr = kn.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j }, 1.0);
        merat_kontrast(false);
        let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
        // H217: poznámka „krajina pôvodu sa zatiaľ zisťuje“ (zdroj je zberač, nie server médií)
        let poznamka: Vec<&Meranie> = m
            .iter()
            .filter(|x| ["zjišťuje", "zisťuje", "looked up"].iter().any(|t| x.co.to_lowercase().contains(t)))
            .collect();
        assert!(!poznamka.is_empty(), "{j:?}");
        for x in &poznamka {
            assert!(x.x + x.w <= 1920.0 - TV_AKCIA_BEZ_OREZANIA_X + 0.5, "{j:?}: {} v ploche", x.co);
        }
    }
    kn.udalost(UdalostKniznice::Krajiny(vec!["CZ".into()]));
    assert_eq!(kn.poznamka_zoznamu(), None, "zdroj krajiny dodal");
}

/// **H248 (vlastník 12. 12. 11:43):** Obľúbené – „Vymazať všetko“ v hornom riadku: ▲ z prvého radu naň, OK = okno
/// s otázkou (počet všetkých na serveri, zameranie na **Nie**), Nie / Späť zavrie, Áno = akcia pre hostiteľa;
/// priebeh mení len okno, Späť počas mazania zastaví (raz), koniec ukáže výsledok a tituly načíta znova. Iné zoznamy
/// a prázdne Obľúbené tlačidlo nemajú.
#[test]
fn h248_oblubene_vymazat_vsetko() {
    use orchidea_tv::s3::{OknoMazania, PriebehMazania};
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let id = "s3-zoznam:obľúbené";
    let mut s = KniznicaS3::zoznamu(StupnicaTv::REFERENCNA, id, "Obľúbené");
    s.nastav_zoznam_oblubenych();
    s.udalost(UdalostKniznice::VsetkychVZozname(15));
    odpovedz(&mut s, 12, None);
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0), "tituly – zameranie na prvom");
    assert!(matches!(k(&mut s, Kluc::Hore), AkciaS3::Prekresli(_)), "▲ z prvého radu na Vymazať všetko");
    assert_eq!(s.zameranie(), ZonaKniznice::Hlavicka(0));
    assert!(matches!(k(&mut s, Kluc::Ok), AkciaS3::Prekresli(_)));
    assert_eq!(s.okno_mazania(), Some(OknoMazania::Otazka { pocet: 15, ano: false }), "Nie predvolené");
    let _ = s.kresli(&v, 1.0);
    // Nie (OK) zavrie, nič sa nemaže
    assert!(matches!(k(&mut s, Kluc::Ok), AkciaS3::Prekresli(_)));
    assert_eq!(s.okno_mazania(), None);
    // Späť zavrie
    k(&mut s, Kluc::Ok);
    assert!(matches!(k(&mut s, Kluc::Spat), AkciaS3::Prekresli(_)));
    assert_eq!(s.okno_mazania(), None);
    assert_eq!(s.pocet(), 12, "Nie a Späť nič nezmenili");
    // ◀ ▶ Nie / Áno; ◀ na Nie nič (hostiteľ neotvorí menu – okno má klávesy)
    k(&mut s, Kluc::Ok);
    assert_eq!(k(&mut s, Kluc::Vlavo), AkciaS3::Nic);
    assert!(matches!(k(&mut s, Kluc::Vpravo), AkciaS3::Prekresli(_)));
    assert_eq!(s.okno_mazania(), Some(OknoMazania::Otazka { pocet: 15, ano: true }));
    assert_eq!(k(&mut s, Kluc::Dole), AkciaS3::Nic);
    assert_eq!(s.udalost(UdalostKniznice::Mys(Mys::Stlacenie { x: 300.0, y: 500.0 })), AkciaS3::Nic);
    assert_eq!(k(&mut s, Kluc::Ok), AkciaS3::VymazOblubene(id.into()));
    assert_eq!(
        s.okno_mazania(),
        Some(OknoMazania::Priebeh { hotovo: 0, spolu: 15, chyby: 0, zastavujem: false })
    );
    // počas mazania ostatné klávesy nič
    for kl in [Kluc::Ok, Kluc::Dole, Kluc::Hore, Kluc::Vlavo, Kluc::Vpravo, Kluc::Ponuka] {
        assert_eq!(k(&mut s, kl), AkciaS3::Nic, "{kl:?}");
    }
    // priebeh prekreslí len okno (body mimo neho sa nezmenia)
    for jazyk in Jazyk::VSETKY {
        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk };
        let mut t = s.clone();
        let pred = t.kresli(&v, 1.0).p;
        let p = PriebehMazania { hotovo: 7, spolu: 15, chyby: 2, ..Default::default() };
        let AkciaS3::Prekresli(o) = t.udalost(UdalostKniznice::Mazanie(p)) else {
            panic!("prekresliť okno")
        };
        assert_eq!(o, t.rozsah_okna());
        let po = t.kresli(&v, 1.0).p;
        let zmenenych = pred.body.iter().zip(&po.body).filter(|(a, b)| a != b).count();
        assert!(zmenenych > 0, "{jazyk:?}: priebeh je vidno");
        for (i, (a, b)) in pred.body.iter().zip(&po.body).enumerate() {
            if a != b {
                let (x, y) = ((i % 1920) as f32 + 0.5, (i / 1920) as f32 + 0.5);
                assert!(x >= o.x && x <= o.x + o.w && y >= o.y && y <= o.y + o.h, "{jazyk:?}: bod {x},{y}");
            }
        }
    }
    s.udalost(UdalostKniznice::Mazanie(PriebehMazania {
        hotovo: 5,
        spolu: 15,
        chyby: 1,
        ..Default::default()
    }));
    // Späť zastaví raz (vymazané ostanú vymazané – rozhodne hostiteľ)
    assert_eq!(k(&mut s, Kluc::Spat), AkciaS3::ZastavMazanie);
    assert_eq!(
        s.okno_mazania(),
        Some(OknoMazania::Priebeh { hotovo: 5, spolu: 15, chyby: 1, zastavujem: true })
    );
    assert_eq!(k(&mut s, Kluc::Spat), AkciaS3::Nic, "druhé Späť nič");
    // koniec: okno preč, výsledok v hlavičke, tituly znova zo servera
    let koniec = PriebehMazania {
        hotovo: 6,
        spolu: 15,
        chyby: 1,
        koniec: true,
        zastavene: true,
        ..Default::default()
    };
    assert!(matches!(s.udalost(UdalostKniznice::Mazanie(koniec)), AkciaS3::Prekresli(_)));
    assert_eq!(s.okno_mazania(), None);
    assert_eq!(s.vysledok_mazania(), Some(koniec));
    assert_eq!(s.pocet(), 0, "tituly sa načítajú znova");
    assert!(s.potrebna_strana().is_some(), "žiadosť o tituly");
    assert_eq!(
        KniznicaS3::text_vysledku_mazania(Jazyk::Sk, &koniec),
        "Zastavené · Vymazané z Obľúbených: 5 · 1 sa nepodarilo"
    );
    let _ = s.kresli(&v, 1.0);
    // neskoršia správa o priebehu (bez okna) nič
    assert_eq!(
        s.udalost(UdalostKniznice::Mazanie(PriebehMazania { hotovo: 6, spolu: 15, ..Default::default() })),
        AkciaS3::Nic
    );
    // ďalší kláves výsledok zruší
    k(&mut s, Kluc::Dole);
    assert_eq!(s.vysledok_mazania(), None);
    // zoznam sa nedal načítať
    let nenacitane = PriebehMazania { koniec: true, nenacitane: true, ..Default::default() };
    assert_eq!(
        KniznicaS3::text_vysledku_mazania(Jazyk::En, &nenacitane),
        "Could not load favourites from the server"
    );
    // prázdne Obľúbené a iný zoznam – tlačidlo nie je
    let mut prazdne = KniznicaS3::zoznamu(StupnicaTv::REFERENCNA, id, "Obľúbené");
    prazdne.nastav_zoznam_oblubenych();
    odpovedz(&mut prazdne, 0, None);
    assert_eq!(k(&mut prazdne, Kluc::Ok), AkciaS3::Nic);
    assert_eq!(prazdne.okno_mazania(), None);
    let mut iny = KniznicaS3::zoznamu(StupnicaTv::REFERENCNA, "z7", "Zoznam");
    odpovedz(&mut iny, 12, None);
    assert_eq!(k(&mut iny, Kluc::Hore), AkciaS3::Nic, "iný zoznam – ▲ z prvého radu nič");
    assert_eq!(iny.zameranie(), ZonaKniznice::Mriezka(0));
}

/// Hostiteľ: dodá plagáty, o ktoré knižnica požiada (obrázok podľa čísla v id – rovnaký aj pri opätovnej žiadosti).
fn dodaj_plagaty(s: &mut KniznicaS3) {
    s.zabudni_ziadosti();
    for z in s.potrebne_obrazky() {
        let i: usize = z.id.trim_start_matches(char::is_alphabetic).parse().unwrap_or(0);
        s.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
    }
}

/// **Pamäť (vlastník 13. 12.):** knižnica drží plagáty len v okne okolo obrazovky (doteraz všetky prezreté – pri 1000
/// tituloch ≈ 170 MB); po návrate hore si ich vypýta znova a obraz je bod po bode rovnaký; `uvolni_obrazky` (knižnica
/// hlboko v zásobníku Späť) zahodí všetky.
#[test]
fn pamat_plagaty_len_v_okne_a_uvolnenie() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut s = KniznicaS3::nova(stupnica(VelkostPisma::Bezne), Zalozka::Filmy);
    odpovedz(&mut s, 600, None);
    dodaj_plagaty(&mut s);
    let pred = s.kresli(&v, 1.0).p;
    let plagat = 210 * 315 * 4;
    let mut najviac = 0;
    for _ in 0..80 {
        k(&mut s, Kluc::Dole);
        dodaj_plagaty(&mut s);
        najviac = najviac.max(s.bajty_obrazkov() / plagat);
    }
    assert!(najviac >= 20, "plagáty sa dodávali ({najviac})");
    assert!(najviac <= 200, "najviac {najviac} plagátov z 600 – mimo okna sa nezahadzujú");
    for _ in 0..80 {
        k(&mut s, Kluc::Hore);
        dodaj_plagaty(&mut s);
    }
    assert!(pred == s.kresli(&v, 1.0).p, "po návrate hore iný obraz");
    s.uvolni_obrazky();
    assert_eq!(s.bajty_obrazkov(), 0);
    dodaj_plagaty(&mut s);
    assert!(pred == s.kresli(&v, 1.0).p, "po uvoľnení a dodaní iný obraz");
}

/// **H392:** každý bod, ktorý sa medzi `pred` a `po` zmenil, leží v oblasti `a` (a v niektorej časti `casti`, keď ich
/// knižnica dala) – prekreslí sa len zmena.
fn zmeny_len_v_oblasti<T: PartialEq>(
    pred: &[T],
    po: &[T],
    sirka: usize,
    a: &AkciaS3,
    casti: &[orchidea_tv::navigacia::Obdlznik],
    co: &str,
) -> usize {
    let mut zmenenych = 0;
    for (i, (x, y)) in pred.iter().zip(po).enumerate() {
        if x != y {
            zmenenych += 1;
            let (bx, by) = ((i % sirka) as f32 + 0.5, (i / sirka) as f32 + 0.5);
            let dnu = |o: &orchidea_tv::navigacia::Obdlznik| {
                bx >= o.x && bx <= o.x + o.w && by >= o.y && by <= o.y + o.h
            };
            match a {
                AkciaS3::Prekresli(o) if dnu(o) && (casti.is_empty() || casti.iter().any(dnu)) => {}
                _ => panic!("{co}: bod {bx},{by} zmenený mimo {a:?} (časti {casti:?})"),
            }
        }
    }
    zmenenych
}

/// **H392 (vlastník 23. 12. 19:40):** verejný zoznam, ktorý sa ešte dopĺňa (hostiteľ ho páruje s knižnicou) –
/// prázdna mriežka ukáže „Načítavam…“ (ten istý obraz ako pri čakaní na server), nie „Nič sa nenašlo.“; prekreslí sa
/// len mriežka; s titulmi stav dopĺňania obraz nemení.
#[test]
fn h392_doplna_prazdny_zoznam_nacitavam() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let caka = KniznicaS3::zoznamu(StupnicaTv::REFERENCNA, "verejny:ZIMA", "Zima");
    let obraz_caka = caka.kresli(&v, 1.0).p;
    let mut s = KniznicaS3::zoznamu(StupnicaTv::REFERENCNA, "verejny:ZIMA", "Zima");
    odpovedz(&mut s, 0, None);
    assert!(!s.doplna());
    let nic = s.kresli(&v, 1.0).p;
    assert!(nic.body != obraz_caka.body, "prázdny zoznam – „Nič sa nenašlo.“");
    let a = s.nastav_doplna(true);
    assert!(matches!(a, AkciaS3::Prekresli(_)), "{a:?}");
    let doplna = s.kresli(&v, 1.0).p;
    assert!(doplna.body == obraz_caka.body, "dopĺňa sa – „Načítavam…“ ako pri čakaní na server");
    assert!(zmeny_len_v_oblasti(&nic.body, &doplna.body, nic.sirka, &a, &[], "dopĺňa sa") > 0);
    assert_eq!(s.nastav_doplna(true), AkciaS3::Nic, "bez zmeny nič");
    let a = s.nastav_doplna(false);
    assert!(s.kresli(&v, 1.0).p.body == nic.body && matches!(a, AkciaS3::Prekresli(_)));
    let mut t = KniznicaS3::zoznamu(StupnicaTv::REFERENCNA, "verejny:ZIMA", "Zima");
    odpovedz(&mut t, 5, None);
    assert_eq!(t.nastav_doplna(true), AkciaS3::Nic, "s titulmi – obraz ten istý");
}

/// **H392 (vlastník 23. 12. 19:40: „ak by náhodou používateľ zašiel skôr na ten zoznam, tak nech sa to priebežne tam
/// aktualizuje“):** obnova titulov otvoreného zoznamu ([`UdalostKniznice::Obnova`]) – prvé tituly do prázdneho
/// zoznamu (zameranie na prvý), nové pred zameraným titulom: zameraný ostane zameraný a **na tom istom mieste
/// obrazovky**, zmenené body len v oblasti, ktorú knižnica vráti (mriežka od prvej zmeny, posuvník); tituly mimo
/// obrazovky len posuvník; rovnaké tituly nič; zameraný titul zmizol – zameranie na tom istom mieste; kým čaká prvá
/// strana, nič.
#[test]
fn h392_obnova_zoznamu_bez_straty_zamerania() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let st = StupnicaTv::REFERENCNA;
    let obnova = |polozky: Vec<lyra_s3::typy::SuhrnPolozky>| {
        UdalostKniznice::Obnova(Box::new(lyra_s3::typy::StranaPoloziek { polozky, dalsi_kurzor: None }))
    };
    let tituly = |seria: &str, od: usize, n: usize| ukazka::strana_s3(seria, od, n, None).polozky;
    // kým čaká prvá strana – nič (príde s novšími titulmi)
    let mut c = KniznicaS3::zoznamu(st, "verejny:ZIMA", "Zima");
    assert_eq!(c.udalost(obnova(tituly("z", 0, 3))), AkciaS3::Nic);
    assert!(c.polozky().is_empty());
    // prázdny zoznam (dopĺňa sa) → prvé tituly: zameranie na prvú kartu
    let mut s = KniznicaS3::zoznamu(st, "verejny:ZIMA", "Zima");
    odpovedz(&mut s, 0, None);
    s.nastav_doplna(true);
    let mut pred = s.kresli(&v, 1.0).p;
    let krok = |s: &mut KniznicaS3,
                pred: &mut orchidea_pismo::Platno,
                polozky: Vec<lyra_s3::typy::SuhrnPolozky>,
                co: &str| {
        let a = s.udalost(obnova(polozky));
        let po = s.kresli(&v, 1.0).p;
        let n = zmeny_len_v_oblasti(&pred.body, &po.body, po.sirka, &a, s.casti_prekreslenia(), co);
        *pred = po;
        (a, n)
    };
    let (a, n) = krok(&mut s, &mut pred, tituly("z", 0, 40), "prvé tituly");
    assert!(matches!(a, AkciaS3::Prekresli(_)) && n > 0);
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(0));
    // zameranie na druhý rad, potom tri nové tituly na začiatku zoznamu
    let (stlpcov, _) = s.rozmer_mriezky();
    k(&mut s, Kluc::Dole);
    k(&mut s, Kluc::Vpravo);
    pred = s.kresli(&v, 1.0).p;
    let zamerany = s.zamerany_titul().unwrap().id.clone();
    let miesto = s.karty_na_obrazovke().into_iter().find(|x| x.0 == zamerany).unwrap().1;
    let mut nove = tituly("n", 0, 3);
    nove.extend(tituly("z", 0, 40));
    let (a, _) = krok(&mut s, &mut pred, nove.clone(), "nové na začiatku");
    assert!(matches!(a, AkciaS3::Prekresli(_)));
    assert_eq!(s.zamerany_titul().map(|t| t.id.as_str()), Some(zamerany.as_str()), "zameraný titul ostal");
    let ZonaKniznice::Mriezka(i) = s.zameranie() else { panic!("mriežka") };
    assert_eq!(i, stlpcov + 1 + 3);
    let teraz = s.karty_na_obrazovke().into_iter().find(|x| x.0 == zamerany).unwrap().1;
    assert_eq!(teraz.y, miesto.y, "ten istý rad obrazovky");
    // rovnaké tituly – nič
    let (a, n) = krok(&mut s, &mut pred, nove.clone(), "rovnaké");
    assert_eq!((a, n), (AkciaS3::Nic, 0));
    // tituly pribudli na konci, ďaleko pod obrazovkou – len posuvník
    let mut dlhy = nove.clone();
    dlhy.extend(tituly("d", 0, 200));
    let (a, _) = krok(&mut s, &mut pred, dlhy.clone(), "na konci");
    let AkciaS3::Prekresli(o) = a else { panic!("{a:?}") };
    assert!(o.w < 100.0, "len posuvník: {o:?}");
    assert_eq!(s.zamerany_titul().map(|t| t.id.as_str()), Some(zamerany.as_str()));
    // zameraný titul zmizol (zo servera vyradený) – zameranie na tom istom mieste
    let bez: Vec<_> = dlhy.iter().filter(|p| p.id != zamerany).cloned().collect();
    let (a, _) = krok(&mut s, &mut pred, bez, "zameraný zmizol");
    assert!(matches!(a, AkciaS3::Prekresli(_)));
    assert_eq!(s.zameranie(), ZonaKniznice::Mriezka(i));
    assert_ne!(s.zamerany_titul().map(|t| t.id.as_str()), Some(zamerany.as_str()));
    // všetko preč – prázdna mriežka, zameranie mimo mriežky
    let (_, n) = krok(&mut s, &mut pred, Vec::new(), "prázdne");
    assert!(n > 0 && s.polozky().is_empty() && !matches!(s.zameranie(), ZonaKniznice::Mriezka(_)));
}

/// **H411:** klávesnica hľadania – strany „áč“ a „?123“ (zameranie ostáva na mieste), ◀ ▶ a písanie uprostred
/// textu, ⌫ pred kurzorom, QWERTZ / QWERTY podľa jazyka, každý znak v písme obrazovky, žiadny kláves bez popisu či
/// ikony; každá veľkosť písma, klávesy vnútri plochy a neprekrývajú sa.
#[test]
fn klavesnica_h411_strany_kurzor_rozlozenie() {
    use orchidea_tv::s3::StranaKlavesnice;
    let mut s = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Hladat);
    k(&mut s, Kluc::Ok);
    assert_eq!(s.strana_klavesnice(), StranaKlavesnice::Pismena);
    // „áč“ (rad 2, stĺpec 0) → diakritika; prvý kláves „á“
    for _ in 0..2 {
        k(&mut s, Kluc::Dole);
    }
    k(&mut s, Kluc::Ok);
    assert_eq!(s.strana_klavesnice(), StranaKlavesnice::Diakritika);
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(2, 0), "zameranie ostáva");
    k(&mut s, Kluc::Hore);
    k(&mut s, Kluc::Hore);
    k(&mut s, Kluc::Ok);
    k(&mut s, Kluc::Vpravo);
    k(&mut s, Kluc::Vpravo);
    k(&mut s, Kluc::Ok);
    assert_eq!(s.hladany_text(), "áč");
    // ?123 (rad 3, stĺpec 0) → číslice; „1“
    for _ in 0..3 {
        k(&mut s, Kluc::Dole);
    }
    k(&mut s, Kluc::Vlavo);
    k(&mut s, Kluc::Vlavo);
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(3, 0));
    k(&mut s, Kluc::Ok);
    assert_eq!(s.strana_klavesnice(), StranaKlavesnice::Znaky);
    // ◀ – kurzor pred „č“, potom „1“ (rad 0, stĺpec 0) sa vloží medzi
    k(&mut s, Kluc::Vpravo);
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(3, 1));
    k(&mut s, Kluc::Ok);
    assert_eq!(s.kurzor_textu(), 1);
    for _ in 0..3 {
        k(&mut s, Kluc::Hore);
    }
    k(&mut s, Kluc::Vlavo);
    assert_eq!(s.zameranie(), ZonaKniznice::Klavesnica(0, 0));
    k(&mut s, Kluc::Ok);
    assert_eq!((s.hladany_text(), s.kurzor_textu()), ("á1č", 2));
    // ⌫ maže znak pred kurzorom; Zmazať z ovládača tiež
    k(&mut s, Kluc::Zmaz);
    assert_eq!((s.hladany_text(), s.kurzor_textu()), ("áč", 1));
    // „abc“ (rad 3, stĺpec 0 na strane ?123) späť na písmená
    for _ in 0..3 {
        k(&mut s, Kluc::Dole);
    }
    k(&mut s, Kluc::Ok);
    assert_eq!(s.strana_klavesnice(), StranaKlavesnice::Pismena);
    // Späť nemaže – klávesnica zmizne, text ostáva
    k(&mut s, Kluc::Spat);
    assert!(!s.klavesnica_vidno());
    assert_eq!(s.hladany_text(), "áč");

    // QWERTZ (cs, sk) a QWERTY (en): šiesty kláves prvého radu – H420: bez nastaveného rozloženia klávesnice
    // podľa jazyka rozhrania
    for (j, c) in [(Jazyk::Sk, "z"), (Jazyk::Cs, "z"), (Jazyk::En, "y")] {
        orchidea_tv::klavesnica::zabudni();
        let mut u = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Hladat);
        u.nastav_jazyk(j);
        k(&mut u, Kluc::Ok);
        for _ in 0..5 {
            k(&mut u, Kluc::Vpravo);
        }
        k(&mut u, Kluc::Ok);
        assert_eq!(u.hladany_text(), c, "{j:?}");
    }

    // každá veľkosť písma: klávesy vo vnútri plochy, neprekrývajú sa, kresba bez chyby na každej strane
    let pismo = orchidea_pismo::Pismo::stonka();
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let mut u = KniznicaS3::nova(stupnica(vp), Zalozka::Hladat);
        k(&mut u, Kluc::Ok);
        for strana in 0..3 {
            let mut klavesy = Vec::new();
            for r in 0..4 {
                for c in 0..10 {
                    if let Some(o) = u.klaves(r, c)
                        && !klavesy.contains(&o)
                    {
                        assert!(o.x >= 0.0 && o.x + o.w <= 1920.0 && o.y + o.h <= 1080.0, "{o:?}");
                        assert!(o.w >= o.h * 0.6, "kláves nie je príliš úzky {o:?}");
                        klavesy.push(o);
                    }
                }
            }
            assert_eq!(klavesy.len(), 30 + 8, "{}: 3 × 10 znakov a 8 klávesov dole (H420: 🌐)", vp.text());
            for (i, a) in klavesy.iter().enumerate() {
                for b in &klavesy[i + 1..] {
                    let prekryv = a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
                    assert!(!prekryv, "{a:?} {b:?}");
                }
            }
            let _ = u.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }, 1.0);
            // ďalšia strana: „áč“ (2. strana), potom „?123“ (3. strana)
            let (r, c) = if strana == 0 { (2, 0) } else { (3, 0) };
            while u.zameranie() != ZonaKniznice::Klavesnica(r, c) {
                let ZonaKniznice::Klavesnica(rr, cc) = u.zameranie() else { panic!() };
                k(
                    &mut u,
                    if rr < r {
                        Kluc::Dole
                    } else if cc > c {
                        Kluc::Vlavo
                    } else {
                        Kluc::Hore
                    },
                );
            }
            k(&mut u, Kluc::Ok);
        }
    }
    // každý znak klávesnice má písmo obrazovky (žiadny „?“)
    for t in
        ["qwertzuiopyasdfghjkl'xcvbnm.", "áäčďéěíĺľňóôŕřšťúůýžöüßñçàè,", "1234567890:/\\'\"!?&()@#%+=*;,-"]
    {
        for c in t.chars() {
            assert!(pismo.ma(c), "písmo nemá {c}");
        }
    }
}

/// **H420:** kláves 🌐 v dolnom rade (stĺpec 3) prepne rozloženie klávesnice – spoločný stav s USB klávesnicou
/// (`orchidea_tv::klavesnica`): QWERTZ pri SK a CZ, QWERTY pri EN, prekreslí sa len klávesnica; `Kluc::Rozlozenie`
/// od hostiteľa (ľavý Alt + Shift na USB klávesnici) ju tiež prekreslí; mimo klávesnice nič. Kresba s každým
/// rozložením a pri každej veľkosti písma bez chyby.
#[test]
fn h420_klaves_rozlozenia_a_spolocny_stav() {
    use orchidea_lokalizacia::klavesnica::Rozlozenie as Rz;
    orchidea_tv::klavesnica::nastav_povolene(&[Rz::Sk, Rz::Cz, Rz::En], Jazyk::Sk);
    let mut u = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Hladat);
    u.nastav_jazyk(Jazyk::Sk);
    // mimo klávesnice: Kluc::Rozlozenie nič neprekresľuje
    assert_eq!(k(&mut u, Kluc::Rozlozenie), AkciaS3::Nic);
    k(&mut u, Kluc::Ok);
    assert!(u.klavesnica_vidno());
    assert_eq!(u.rozlozenie_klavesnice(), Rz::Sk);
    // na 🌐: rad 3, stĺpec 3
    for _ in 0..3 {
        k(&mut u, Kluc::Dole);
    }
    for _ in 0..3 {
        k(&mut u, Kluc::Vpravo);
    }
    assert_eq!(u.zameranie(), ZonaKniznice::Klavesnica(3, 3));
    let v = |j| Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
    for (cakane, qwerty) in [(Rz::Cz, false), (Rz::En, true), (Rz::Sk, false)] {
        assert!(matches!(k(&mut u, Kluc::Ok), AkciaS3::Prekresli(_)), "prekreslí sa klávesnica");
        assert_eq!(u.rozlozenie_klavesnice(), cakane);
        assert_eq!(orchidea_tv::klavesnica::rozlozenie(Jazyk::Sk), cakane, "spoločný stav s USB klávesnicou");
        assert_eq!(u.zameranie(), ZonaKniznice::Klavesnica(3, 3), "zameranie ostáva");
        let _ = u.kresli(&v(Jazyk::Sk), 1.0);
        // šiesty kláves prvého radu: Y pri QWERTY, Z pri QWERTZ (napíše sa a zmaže)
        let mut w = u.clone();
        for _ in 0..3 {
            k(&mut w, Kluc::Hore);
        }
        while w.zameranie() != ZonaKniznice::Klavesnica(0, 5) {
            let ZonaKniznice::Klavesnica(_, c) = w.zameranie() else { panic!() };
            k(&mut w, if c < 5 { Kluc::Vpravo } else { Kluc::Vlavo });
        }
        k(&mut w, Kluc::Ok);
        assert_eq!(w.hladany_text(), if qwerty { "y" } else { "z" }, "{cakane:?}");
    }
    // hostiteľ prepol (Alt + Shift na USB klávesnici) – klávesnica sa prekreslí s novým rozložením
    orchidea_tv::klavesnica::dalsie_rozlozenie(Jazyk::Sk);
    assert!(matches!(k(&mut u, Kluc::Rozlozenie), AkciaS3::Prekresli(_)));
    assert_eq!(u.rozlozenie_klavesnice(), Rz::Cz);
    // kresba pri najväčšom písme, každý jazyk
    for j in Jazyk::VSETKY {
        let mut w = KniznicaS3::nova(stupnica(VelkostPisma::Najvacsie), Zalozka::Hladat);
        w.nastav_jazyk(j);
        k(&mut w, Kluc::Ok);
        let _ = w.kresli(&v(j), 1.0);
    }
    orchidea_tv::klavesnica::zabudni();
}

/// **H437:** číslice ovládača v Hľadať ako na telefóne – viacnásobné stlačenie so slovenskou diakritikou
/// (4 4 4 4 = „í“), pri poli pás znakov čakajúcej číslice; voľba prediktívne – jedno stlačenie na písmeno podľa
/// mien titulov (z načítaných strán aj od hostiteľa). Abecedná klávesnica (voľba): prvý rad a – j. Kresba bez chyby.
#[test]
fn h437_cislice_t9_a_abecedna() {
    use orchidea_lokalizacia::klavesnica::Rozlozenie as Rz;
    orchidea_tv::klavesnica::nastav_povolene(&[Rz::Sk], Jazyk::Sk);
    let mut s = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Hladat);
    s.nastav_jazyk(Jazyk::Sk);
    k(&mut s, Kluc::Ok);
    let pis = |s: &mut KniznicaS3, cislice: &[(u8, usize)]| {
        for &(d, n) in cislice {
            for _ in 0..n {
                k(s, Kluc::Cislica(d));
            }
            // ďalšia rovnaká číslica začne nový znak až po šípke (inak by čakala na okno 1 s)
            k(s, Kluc::Vpravo);
            k(s, Kluc::Vlavo);
        }
    };
    pis(&mut s, &[(6, 1), (2, 1), (7, 3), (5, 2), (4, 4), (9, 4), (2, 1)]);
    assert_eq!(s.hladany_text(), "markíza");
    // pás znakov pri poli sa nakreslí (aj pri najväčšom písme)
    k(&mut s, Kluc::Cislica(2));
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let _ = s.kresli(&v, 1.0);
    k(&mut s, Kluc::Zmaz);
    // 0 = medzera
    k(&mut s, Kluc::Cislica(0));
    assert_eq!(s.hladany_text(), "markíza ");

    // prediktívne: slovník z mien od hostiteľa – 6 2 8 = „mat“ (Matrix), 6 2 7 = „mar“ (Markíza)
    orchidea_tv::pisanie::nastav_prediktivne(true);
    let mut u = KniznicaS3::nova(stupnica(VelkostPisma::Najvacsie), Zalozka::Hladat);
    u.nastav_jazyk(Jazyk::Sk);
    u.udalost(UdalostKniznice::Slovnik(vec!["Markíza".into(), "Matrix".into(), "Pán prsteňov".into()]));
    assert!(u.slovnik().pocet() >= 4);
    k(&mut u, Kluc::Ok);
    for d in [6, 2, 8] {
        k(&mut u, Kluc::Cislica(d));
    }
    assert_eq!(u.hladany_text(), "mat");
    let _ = u.kresli(&v, 1.0);
    for _ in 0..3 {
        k(&mut u, Kluc::Zmaz);
    }
    for d in [7, 2, 6, 0, 7, 7, 7] {
        k(&mut u, Kluc::Cislica(d));
    }
    assert_eq!(u.hladany_text(), "pán prs", "diakritika zo slovníka");
    orchidea_tv::pisanie::nastav_prediktivne(false);

    // abecedná klávesnica: šiesty kláves prvého radu je „f“
    orchidea_tv::pisanie::nastav_abecednu(true);
    let mut w = KniznicaS3::nova(StupnicaTv::REFERENCNA, Zalozka::Hladat);
    w.nastav_jazyk(Jazyk::Sk);
    k(&mut w, Kluc::Ok);
    for _ in 0..5 {
        k(&mut w, Kluc::Vpravo);
    }
    k(&mut w, Kluc::Ok);
    assert_eq!(w.hladany_text(), "f");
    let _ = w.kresli(&v, 1.0);
    orchidea_tv::pisanie::nastav_abecednu(false);
    orchidea_tv::klavesnica::zabudni();
}
