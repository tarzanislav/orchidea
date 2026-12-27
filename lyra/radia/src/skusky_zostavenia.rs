use super::zostavenie::*;
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Skusobny {
    hladane: BTreeMap<String, Vec<Kandidat>>,
    top: BTreeMap<String, Vec<Kandidat>>,
    hra: BTreeMap<String, (Kodek, u16)>,
    sond: usize,
}

impl Adresar for Skusobny {
    fn hladaj(&mut self, meno: &str, krajina: &str) -> Result<Vec<Kandidat>, String> {
        self.hladane.get(&format!("{meno}@{krajina}")).cloned().ok_or_else(|| "spojenie".into())
    }
    fn top(&mut self, krajina: &str) -> Result<Vec<Kandidat>, String> {
        Ok(self.top.get(krajina).cloned().unwrap_or_default())
    }
}

impl Sonda for Skusobny {
    fn sonduj(&mut self, adresa: &str) -> Result<(Kodek, u16), String> {
        self.sond += 1;
        self.hra.get(adresa).copied().ok_or_else(|| "HTTP 404".into())
    }
}

fn k(uuid: &str, meno: &str, adresa: &str, kodek: &str, tok: u16, hlasy: u64) -> Kandidat {
    Kandidat { uuid: uuid.into(), meno: meno.into(), adresa: adresa.into(), kodek: kodek.into(), tok, hlasy }
}

const KUR: &str = "\
# poznámka
a-jedna | Rádio Jedna | SK | sk | verejnopravne | https://a.example/1.mp3 | Rádio Jedna@SK
b-dva | Dva | CZ | cz,vazna | verejnopravne,cista-hudba | - | Dva@CZ
c-tri | Tri | FR | jazz | | https://c.example/zla | -
top | SK | 2 | sk | jedna,slovensko
";

#[test]
fn kurator_citanie_a_chyby() {
    let (st, top) = citaj_kurator(KUR).unwrap();
    assert_eq!(st.len(), 3);
    assert_eq!(st[1].hladaj, Some(("Dva".into(), "CZ".into())));
    assert!(st[1].vlajky.ma(Vlajky::CISTA_HUDBA));
    assert_eq!(st[2].hladaj, None);
    assert_eq!(
        top,
        [Top {
            krajina: "SK".into(),
            pocet: 2,
            skupiny: vec![Skupina::Sk],
            vylucit: vec!["jedna".into(), "slovensko".into()]
        }]
    );
    for zle in [
        "a | b",
        "X | m | SK | sk | | - | x@SK",
        "x | m | SK | rock | | - | x@SK",
        "x | m | SK | sk | | - | -",
        "top | SK | x | sk | -",
    ] {
        assert!(citaj_kurator(zle).is_err(), "{zle}");
    }
    let (st, top) = citaj_kurator(KURATOR).unwrap();
    assert!(st.len() >= 40 && top.len() == 2);
}

#[test]
fn rozpoznanie_formatu() {
    assert_eq!(rozpoznaj("", b"  #EXTM3U\n"), Some("hls"));
    assert_eq!(rozpoznaj("application/vnd.apple.mpegurl", b""), Some("hls"));
    assert_eq!(rozpoznaj("", b"OggS\0\0OpusHead"), Some("opus"));
    assert_eq!(rozpoznaj("", b"OggS\0\0\x7fFLAC"), Some("oggflac"));
    assert_eq!(rozpoznaj("", b"OggS\0\0\x01vorbis"), Some("vorbis"));
    assert_eq!(rozpoznaj("", b"fLaC"), Some("flac"));
    // dva rámce ADTS po 16 bajtov
    let mut adts = vec![0u8; 40];
    for i in [0, 16] {
        adts[i..i + 7].copy_from_slice(&[0xFF, 0xF1, 0x50, 0x80, 0x02, 0x1F, 0xFC]);
    }
    assert_eq!(rozpoznaj("application/octet-stream", &adts), Some("aac"));
    let mp3 = [0xFFu8, 0xFB, 0x90, 0x64, 0, 0, 0, 0, 0, 0];
    assert_eq!(rozpoznaj("audio/mpeg; charset=x", &mp3), Some("mp3"));
    assert_eq!(rozpoznaj("text/html", &mp3), None);
    assert_eq!(rozpoznaj("audio/aacp", b"nic"), Some("aac"));
    assert_eq!(
        (hratelny("mp3"), hratelny("hls"), hratelny("opus")),
        (Some(Kodek::Mp3), Some(Kodek::Hls), None)
    );
}

#[test]
fn mena_stanic() {
    assert_eq!(podpis_mena("Rock Radio"), podpis_mena("Radio ROCK"));
    assert_eq!(podpis_mena("Impuls Ráááádio"), podpis_mena("Rádio Impuls"));
    assert_ne!(podpis_mena("RÁDIO VLNA"), podpis_mena("RÁDIO VLNA Classic Rock"));
    assert!(latinkou("Rádio BLANÍK") && latinkou("ČRo D-dur 2") && !latinkou("Свобода"));
    let z = zorad_kandidatov(
        vec![
            k("1", "Dva Mono", "u1", "MP3", 64, 900),
            k("2", "Dva", "u2", "AAC", 128, 10),
            k("3", "Iné", "u3", "MP3", 128, 999),
            k("4", "Dva", "", "MP3", 128, 5000),
        ],
        "dva",
    );
    assert_eq!(z.iter().map(|x| x.uuid.as_str()).collect::<Vec<_>>(), ["2", "1", "3"]);
}

#[test]
fn zostavenie_s_hladanim_topom_a_chybami() {
    let (st, top) = citaj_kurator(KUR).unwrap();
    let mut s = Skusobny::default();
    s.hra.insert("https://a.example/1.mp3".into(), (Kodek::Mp3, 128));
    s.hladane.insert(
        "Dva@CZ".into(),
        vec![
            k("x", "Dva 2", "https://d.example/mono", "MP3", 64, 1),
            k("y", "Dva", "https://d.example/aac", "AAC", 160, 9),
        ],
    );
    s.hra.insert("https://d.example/aac".into(), (Kodek::Aac, 0));
    s.top.insert(
        "SK".into(),
        vec![
            k(
                "11111111-2222-3333-4444-555555555555",
                "Rádio Jedna",
                "https://a.example/iny",
                "MP3",
                128,
                100,
            ),
            k("aaaaaaaa-0000-0000-0000-000000000001", "Fun Rádio", "https://f.example/1", "MP3", 128, 90),
            k("aaaaaaaa-0000-0000-0000-000000000002", "Rádio FUN", "https://f.example/2", "MP3", 128, 80),
            k("aaaaaaaa-0000-0000-0000-000000000003", "Свобода", "https://s.example/1", "MP3", 128, 70),
            k("aaaaaaaa-0000-0000-0000-000000000004", "Opus", "https://o.example/1", "OGG", 128, 60),
            k("bbbbbbbb-0000-0000-0000-000000000005", "Expres", "https://e.example/1", "AAC", 0, 50),
            k("cccccccc-0000-0000-0000-000000000006", "Nehrá", "https://n.example/1", "MP3", 128, 40),
        ],
    );
    s.hra.insert("https://f.example/1".into(), (Kodek::Mp3, 128));
    s.hra.insert("https://f.example/2".into(), (Kodek::Mp3, 128));
    s.hra.insert("https://e.example/1".into(), (Kodek::Aac, 96));
    // adresár a sonda sú dva objekty (zostav si ich požičia naraz)
    let mut sonda = Skusobny { hra: s.hra.clone(), ..Skusobny::default() };
    let v = zostav(&st, &top, &mut s, &mut sonda);
    assert!(sonda.sond >= 6, "sond {}", sonda.sond);
    let idy: Vec<&str> = v.stanice.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(idy, ["a-jedna", "b-dva", "rb-aaaaaaaa00", "rb-bbbbbbbb00"]);
    let b = &v.stanice[1];
    assert_eq!(
        (b.kodek, b.tok, b.adresa.as_str()),
        (Kodek::Aac, 160, "https://d.example/aac"),
        "tok z adresára, keď ho sonda nepozná"
    );
    assert_eq!(v.chyby, [("c-tri".to_string(), "HTTP 404".to_string())]);
    assert_eq!(v.top, [("SK".to_string(), 2, 2)]);
    assert!(v.stanice[2].vlajky == Vlajky::default() && v.stanice[2].skupiny == [Skupina::Sk]);
    // text tam a späť
    let t = do_textu(&v.stanice, "2026-12-27");
    assert!(t.starts_with("# zoznam rádií LÝRY (H430) – 2026-12-27"));
    assert_eq!(Zoznam::citaj(&t).stanice(), v.stanice.as_slice());
    // výpadok adresára: kurátorské s adresou ostanú, ostatné sú chyby
    let mut prazdny = Skusobny::default();
    let mut sonda = Skusobny { hra: s.hra.clone(), ..Skusobny::default() };
    let v = zostav(&st, &top, &mut prazdny, &mut sonda);
    assert_eq!(v.stanice.len(), 1);
    assert_eq!(v.chyby.len(), 2);
    assert!(v.chyby[0].1.starts_with("adresár: "));
}
