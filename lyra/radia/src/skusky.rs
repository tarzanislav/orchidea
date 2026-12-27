use super::*;

const VZOR: &str = "\
# poznámka
a-jedna|Rádio Jedna|SK|sk,spravy|verejnopravne|mp3|256|0|https://example.sk/a.mp3
b-dva|Dva|CZ|cz,vazna|verejnopravne,cista-hudba|aac|192|0|https://example.cz/b.aac
c-tri|Tri|FR|vazna,relax||hls|0|1|https://example.fr/c.m3u8

d-styri|Štyri|US|vesmir||opus|64|0|http://example.com/d.opus
";

#[test]
fn citanie_vzoru() {
    let z = Zoznam::citaj(VZOR);
    assert!(z.zamietnute().is_empty(), "{:?}", z.zamietnute());
    assert_eq!(z.stanice().len(), 4);
    let b = z.najdi("b-dva").unwrap();
    assert_eq!(b.skupiny, vec![Skupina::Cz, Skupina::Vazna]);
    assert!(b.vlajky.ma(Vlajky::VEREJNOPRAVNE) && b.vlajky.ma(Vlajky::CISTA_HUDBA));
    assert!(!b.vlajky.ma(Vlajky::BEZ_REKLAMY));
    assert_eq!((b.kodek, b.tok, b.hls()), (Kodek::Aac, 192, false));
    assert!(z.najdi("c-tri").unwrap().hls());
    let vazna: Vec<&str> = z.v_skupine(Skupina::Vazna).iter().map(|s| s.id.as_str()).collect();
    assert_eq!(vazna, ["b-dva", "c-tri"]);
    assert_eq!(z.neprazdne_temy(), [Skupina::Vazna, Skupina::Relax, Skupina::Spravy, Skupina::Vesmir]);
}

#[test]
fn zle_riadky_sa_preskocia() {
    let ok = "x|X|SK|sk||mp3|128|0|https://e.sk/x";
    let pripady = [
        ("x|X|SK|sk||mp3|128|0", Dovod::PocetPoli),
        ("X-velke|X|SK|sk||mp3|128|0|https://e.sk/x", Dovod::Id),
        ("x||SK|sk||mp3|128|0|https://e.sk/x", Dovod::Meno),
        ("x|X|svk|sk||mp3|128|0|https://e.sk/x", Dovod::Krajina),
        ("x|X|SK|||mp3|128|0|https://e.sk/x", Dovod::Skupina),
        ("x|X|SK|rock||mp3|128|0|https://e.sk/x", Dovod::Skupina),
        ("x|X|SK|sk|zla|mp3|128|0|https://e.sk/x", Dovod::Vlajka),
        ("x|X|SK|sk||vorbis|128|0|https://e.sk/x", Dovod::Kodek),
        ("x|X|SK|sk||mp3|128|1|https://e.sk/x", Dovod::Kodek),
        ("x|X|SK|sk||mp3|-1|0|https://e.sk/x", Dovod::Tok),
        ("x|X|SK|sk||mp3|128|0|ftp://e.sk/x", Dovod::Adresa),
        ("x|X|SK|sk||mp3|128|0|https://e.sk/a b", Dovod::Adresa),
        ("x|Radio Sputnik|RU|svet||mp3|128|0|https://e.ru/x", Dovod::Sankcie),
    ];
    for (riadok, dovod) in pripady {
        let z = Zoznam::citaj(&format!("{ok}\n{riadok}\n"));
        assert_eq!(z.stanice().len(), 1, "{riadok}");
        assert_eq!(z.zamietnute(), [(2, dovod)], "{riadok}");
    }
    let z = Zoznam::citaj(&format!("{ok}\n{ok}\n"));
    assert_eq!(z.zamietnute(), [(2, Dovod::DvojiteId)]);
}

#[test]
fn zabudovany_zoznam() {
    let z = Zoznam::zabudovany();
    assert!(z.zamietnute().is_empty(), "zamietnuté riadky: {:?}", z.zamietnute());
    assert!(z.stanice().len() >= 35, "staníc {}", z.stanice().len());
    // Slovensko a Česko najprv: verejnoprávne stanice na začiatku svojej skupiny
    for (skupina, prva) in [(Skupina::Sk, "stvr-slovensko"), (Skupina::Cz, "cro-radiozurnal")] {
        let s = z.v_skupine(skupina);
        assert!(s.len() >= 10, "{skupina:?}: {}", s.len());
        assert_eq!(s[0].id, prva);
    }
    assert!(z.neprazdne_temy().len() >= 7, "{:?}", z.neprazdne_temy());
    assert!(z.stanice().iter().all(|s| !s.adresa.is_empty() && (1..=5).contains(&s.hodnotenie())));
}

#[test]
fn hodnotenie_kvality() {
    let mut s = Zoznam::citaj(VZOR).najdi("a-jedna").unwrap().clone();
    for (kodek, tok, h) in [
        (Kodek::Mp3, 320, 5),
        (Kodek::Mp3, 192, 4),
        (Kodek::Mp3, 128, 3),
        (Kodek::Mp3, 64, 2),
        (Kodek::Aac, 192, 5),
        (Kodek::Aac, 96, 4),
        (Kodek::Aac, 64, 3),
        (Kodek::Aac, 48, 2),
        (Kodek::Hls, 0, 3),
        (Kodek::Opus, 64, 4),
        (Kodek::OggFlac, 0, 5),
    ] {
        (s.kodek, s.tok) = (kodek, tok);
        assert_eq!(s.hodnotenie(), h, "{kodek:?} {tok}");
    }
    assert_eq!(s.popis(), "FLAC");
    s.kodek = Kodek::Aac;
    s.tok = 192;
    assert_eq!(s.popis(), "AAC 192 kb/s");
}

#[test]
fn prepinanie_ch() {
    let z = Zoznam::citaj(VZOR);
    let vsetky: Vec<&Stanica> = z.stanice().iter().collect();
    let id = |s: Option<&Stanica>| s.map(|s| s.id.clone());
    assert_eq!(id(susedna(&vsetky, "a-jedna", 1)).as_deref(), Some("b-dva"));
    assert_eq!(id(susedna(&vsetky, "a-jedna", -1)).as_deref(), Some("d-styri"));
    assert_eq!(id(susedna(&vsetky, "d-styri", 1)).as_deref(), Some("a-jedna"));
    assert_eq!(id(susedna(&vsetky, "nie-je", 1)).as_deref(), Some("a-jedna"));
    assert!(susedna(&[], "a-jedna", 1).is_none());
}

#[test]
fn pamat_oblubene_a_posledna() {
    let mut p = Pamat::citaj(
        "# x\nposledna=b-dva\noblubena=c-tri\noblubena=c-tri\noblubena=zle id\noblubena=a-jedna\n",
    );
    assert_eq!(p.posledna(), Some("b-dva"));
    assert_eq!(p.oblubene(), ["c-tri", "a-jedna"]);
    assert_eq!(p.na_cislici(1), Some("c-tri"));
    assert_eq!(p.na_cislici(2), Some("a-jedna"));
    assert_eq!((p.na_cislici(3), p.na_cislici(0)), (None, None));
    assert!(!p.prepni_oblubenu("c-tri"));
    assert!(p.prepni_oblubenu("d-styri"));
    p.nastav_poslednu("d-styri");
    let p2 = Pamat::citaj(&p.zapis());
    assert_eq!(p2, p);
    let z = Zoznam::citaj(VZOR);
    let ob: Vec<&str> = z
        .oblubene(&Pamat::citaj("oblubena=d-styri\noblubena=zmazana\noblubena=a-jedna"))
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(ob, ["d-styri", "a-jedna"]);
    let mut plna = Pamat::default();
    for i in 0..NAJVIAC_OBLUBENYCH + 3 {
        plna.prepni_oblubenu(&format!("s-{i}"));
    }
    assert_eq!(plna.oblubene().len(), NAJVIAC_OBLUBENYCH);
}

#[test]
fn nazov_skladby_z_riadku() {
    assert_eq!(
        nazov_skladby("PRUD_SKLADBA nazov=Hana%20Hegerov%C3%A1%20-%20Levandulov%C3%A1").as_deref(),
        Some("Hana Hegerová - Levandulová")
    );
    assert_eq!(nazov_skladby("PRUD_SKLADBA nazov=a%0Ab%2").as_deref(), Some("ab%2"));
    assert_eq!(nazov_skladby("PRUD_SKLADBA nazov=%20"), None);
    assert_eq!(nazov_skladby("FILM verzia=1"), None);
    let dlhy = format!("PRUD_SKLADBA nazov={}", "x".repeat(500));
    assert_eq!(nazov_skladby(&dlhy).map(|n| n.chars().count()), Some(120));
}

#[test]
fn riadok_tam_a_spat() {
    let z = Zoznam::citaj(VZOR);
    let text: String = z.stanice().iter().map(|s| s.riadok() + "\n").collect();
    let z2 = Zoznam::citaj(&text);
    assert!(z2.zamietnute().is_empty());
    assert_eq!(z2.stanice(), z.stanice());
    let zab = Zoznam::zabudovany();
    let text: String = zab.stanice().iter().map(|s| s.riadok() + "\n").collect();
    assert_eq!(Zoznam::citaj(&text).stanice(), zab.stanice());
}

#[test]
fn h433_pamat_ladenia_432() {
    assert!(!Pamat::default().ladenie_432(), "predvolene 440 Hz");
    assert!(!Pamat::default().zapis().contains("ladenie"));
    let mut p = Pamat::citaj("posledna=a\nladenie=432\n");
    assert!(p.ladenie_432());
    assert!(Pamat::citaj(&p.zapis()).ladenie_432());
    p.nastav_ladenie_432(false);
    assert!(!Pamat::citaj(&p.zapis()).ladenie_432());
    assert!(!Pamat::citaj("ladenie=440\n").ladenie_432());
}
