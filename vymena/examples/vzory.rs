//! Vytvorí skúšobné vzory šifrovania: `cargo run -p orchidea-vymena --example vzory > vymena/tests/vzory/sifrovanie.json`.
//! Všetky tajomstvá, mená aj nonce sú vymyslené a verejné, na skutočné údaje sa nikdy nepoužijú.

use orchidea_kryptografia::Odtlacok;
use orchidea_kryptografia::aes::AesGcm;
use orchidea_kryptografia::sha2::Sha256;
use orchidea_media::json::Json;
use orchidea_pomocky::base64;
use orchidea_vymena::{Kluce, Meno, Poradie, Tajomstvo, obal};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn t(s: impl Into<String>) -> Json {
    Json::Text(s.into())
}
fn n(c: impl ToString) -> Json {
    Json::Cislo(c.to_string())
}
fn o<const N: usize>(p: [(&str, Json); N]) -> Json {
    Json::Objekt(p.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}
fn rad(od: u8) -> [u8; 16] {
    std::array::from_fn(|i| od + i as u8)
}
fn nonce(od: u8) -> [u8; 12] {
    std::array::from_fn(|i| od + i as u8)
}
fn url(b: &[u8]) -> String {
    base64::zakoduj_url(b)
}
fn bajty(t: &str) -> Vec<u8> {
    let mut t = t.replace('-', "+").replace('_', "/");
    while !t.len().is_multiple_of(4) {
        t.push('=');
    }
    base64::dekoduj(&t).expect("náš obal")
}

/// Zámerne zlý obal prvého tajomstva, aký modul sám nevytvorí.
fn rucne(obsah: &[u8], aad: &[u8], zaciatok: &[u8; 3]) -> String {
    let (non, mut d) = (nonce(0x20), obsah.to_vec());
    let z = AesGcm::novy(&sifra(&Tajomstvo::nove(rad(0)))).unwrap().zasifruj(&non, aad, &mut d);
    url(&[&zaciatok[..], &non, &d, &z].concat())
}

fn s_vyplnou(obsah: &[u8], vypln: u8) -> Vec<u8> {
    let mut d = obsah.to_vec();
    d.resize(obsah.len().next_multiple_of(obal::BLOK), vypln);
    d
}

/// Obaly, ktoré musí program odmietnuť, aj s dôvodom.
fn odmietnute_obaly(tajomstva: &[Tajomstvo; 3], m1: &Meno, m2: &Meno, skuska: &str, tituly: &str) -> Json {
    let k = Kluce::z_tajomstva(&tajomstva[0]);
    let p = |c: u64| Poradie::nove(c).unwrap();
    let zaklad = k.zasifruj(m1, p(7), nonce(0x20), skuska).unwrap();
    let b = bajty(&zaklad);
    let bit = |i: usize, x: u8| {
        let mut b = b.clone();
        b[i] ^= x;
        url(&b)
    };
    let konec = b.len();
    let aad = k.overovane(m1, p(7));
    let mut aad_le = aad;
    aad_le[35..].copy_from_slice(&7u64.to_le_bytes());
    let mut aad_text = b"OV1".to_vec();
    aad_text.extend_from_slice(hex(k.domacnost()).as_bytes());
    aad_text.extend_from_slice(m1.text().as_bytes());
    aad_text.extend_from_slice(&7u64.to_be_bytes());
    let iny = bajty(&k.zasifruj(m1, p(7), nonce(0x30), tituly).unwrap());
    let cudzia_znacka = [&b[..konec - 16], &iny[iny.len() - 16..]].concat();
    let doplneny = s_vyplnou(skuska.as_bytes(), b' ');
    let posledny = zaklad.chars().last().unwrap();
    let abc = base64::ABECEDA_URL;
    let iny_koniec = abc[abc.iter().position(|a| *a as char == posledny).unwrap() + 1] as char;
    let mut zly_utf8 = doplneny.clone();
    zly_utf8[25] = 0xff;
    let d = &tajomstva[0];
    let dalsie = &tajomstva[2];
    let odmietnute: Vec<(&str, &str, &Tajomstvo, &Meno, u64, String, &str)> = vec![
        ("bit-v-sifre", "zmenený jeden bit šifry", d, m1, 7, bit(100, 1), "znacka"),
        ("bit-v-znacke", "zmenený posledný bit značky", d, m1, 7, bit(konec - 1, 1), "znacka"),
        ("bit-v-nonce", "zmenený jeden bit nonce", d, m1, 7, bit(3, 0x80), "znacka"),
        ("ine-meno", "ten istý obal pod iným menom záznamu", d, m2, 7, zaklad.clone(), "znacka"),
        ("vyssie-poradie", "ten istý obal s poradím o jedna vyšším", d, m1, 8, zaklad.clone(), "znacka"),
        ("nizsie-poradie", "ten istý obal s poradím o jedna nižším", d, m1, 6, zaklad.clone(), "znacka"),
        ("ina-domacnost", "ten istý obal v inej domácnosti", dalsie, m1, 7, zaklad.clone(), "znacka"),
        ("cudzia-znacka", "značka z iného obalu", d, m1, 7, url(&cudzia_znacka), "znacka"),
        (
            "poradie-opacne",
            "poradie v overovaných údajoch má bajty v opačnom poradí",
            d,
            m1,
            7,
            rucne(&doplneny, &aad_le, b"OV1"),
            "znacka",
        ),
        (
            "bez-ov1",
            "v overovaných údajoch chýba OV1",
            d,
            m1,
            7,
            rucne(&doplneny, &aad[3..], b"OV1"),
            "znacka",
        ),
        (
            "aad-ako-text",
            "domácnosť a meno sú v overovaných údajoch ako text, nie ako bajty",
            d,
            m1,
            7,
            rucne(&doplneny, &aad_text, b"OV1"),
            "znacka",
        ),
        ("ina-verzia", "obal začína OV2", d, m1, 7, rucne(&doplneny, &aad, b"OV2"), "tvar"),
        (
            "bez-vyplne",
            "obsah nie je doplnený na násobok 4 KiB, značka sedí",
            d,
            m1,
            7,
            rucne(skuska.as_bytes(), &aad, b"OV1"),
            "tvar",
        ),
        ("skrateny", "chýba posledných 16 bajtov", d, m1, 7, url(&b[..konec - 16]), "tvar"),
        ("len-hlava", "len OV1, nonce a značka, bez šifry", d, m1, 7, rucne(b"", &aad, b"OV1"), "tvar"),
        ("prazdny", "prázdny text", d, m1, 7, String::new(), "tvar"),
        ("rovna-sa", "na konci je =", d, m1, 7, format!("{zaklad}="), "tvar"),
        ("novy-riadok", "na konci je nový riadok", d, m1, 7, format!("{zaklad}\n"), "tvar"),
        (
            "obycajny-base64",
            "znaky + a / namiesto - a _",
            d,
            m1,
            7,
            zaklad.replace('-', "+").replace('_', "/"),
            "tvar",
        ),
        (
            "druhy-zapis",
            "tie isté bajty, ale nenulové nevyužité bity posledného znaku",
            d,
            m1,
            7,
            format!("{}{iny_koniec}", &zaklad[..zaklad.len() - 1]),
            "tvar",
        ),
        ("zly-utf8", "značka sedí, obsah nie je UTF-8", d, m1, 7, rucne(&zly_utf8, &aad, b"OV1"), "obsah"),
        (
            "vypln-nulami",
            "značka sedí, doplnené nulovými bajtmi namiesto medzier",
            d,
            m1,
            7,
            rucne(&s_vyplnou(skuska.as_bytes(), 0), &aad, b"OV1"),
            "obsah",
        ),
        (
            "nie-json",
            "značka sedí, obsah nie je JSON",
            d,
            m1,
            7,
            rucne(&s_vyplnou(b"skuska", b' '), &aad, b"OV1"),
            "obsah",
        ),
        (
            "pole",
            "značka sedí, obsah je pole, nie objekt",
            d,
            m1,
            7,
            rucne(&s_vyplnou(b"[1,2]", b' '), &aad, b"OV1"),
            "obsah",
        ),
        (
            "bez-formatu",
            "značka sedí, objekt nemá pole format",
            d,
            m1,
            7,
            rucne(&s_vyplnou(br#"{"verzia":1}"#, b' '), &aad, b"OV1"),
            "obsah",
        ),
        (
            "same-medzery",
            "značka sedí, obsah sú len medzery",
            d,
            m1,
            7,
            rucne(&[b' '; 4096], &aad, b"OV1"),
            "obsah",
        ),
    ];
    let vsetky = odmietnute
        .into_iter()
        .map(|(id, popis, x, meno, por, ob, dovod)| {
            o([
                ("id", t(id)),
                ("popis", t(popis)),
                ("tajomstvo", t(hex(x.bajty()))),
                ("meno", t(meno.text())),
                ("poradie", n(por)),
                ("obal", t(ob)),
                ("dovod", t(dovod)),
            ])
        })
        .collect();
    Json::Pole(vsetky)
}

/// Kroky jedného záznamu.
fn postupnost(k: &Kluce, m2: &Meno) -> Json {
    let p = |c: u64| Poradie::nove(c).unwrap();
    // jeden záznam v čase: čo s ním program urobí, keď ho dostane po tom predošlom
    let zapis = |format: &str, program: &str, zariadenie: Option<&str>, i: u32| {
        let z = zariadenie.map_or(String::new(), |z| format!(r#","zariadenie":"{z}""#));
        format!(r#"{{"format":"{format}","verzia":1,"program":"{program}"{z},"cislo":{i}}}"#)
    };
    let vsetky = [
        ("prvý zápis, bez poľa zariadenie", 3, zapis("moje-stanice", "orchidea", None, 1), 0x80, "novy"),
        ("ten istý obal znova", 3, zapis("moje-stanice", "orchidea", None, 1), 0x80, "rovnaky"),
        ("to isté poradie, iný obal", 3, zapis("moje-stanice", "orchidea", None, 2), 0x81, "odmietnut"),
        ("server vrátil starší záznam", 2, zapis("moje-stanice", "orchidea", None, 0), 0x82, "starsi"),
        (
            "novší zápis, zariadenie pribudlo",
            4,
            zapis("moje-stanice", "orchidea", Some("3f0c"), 3),
            0x83,
            "novy",
        ),
        (
            "novšie poradie, iný program",
            5,
            zapis("moje-stanice", "vecernica", Some("3f0c"), 4),
            0x84,
            "odmietnut",
        ),
        (
            "novšie poradie, iné zariadenie",
            5,
            zapis("moje-stanice", "orchidea", Some("77aa"), 4),
            0x85,
            "odmietnut",
        ),
        (
            "novšie poradie, iný formát",
            5,
            zapis("stav-titulov", "orchidea", Some("3f0c"), 4),
            0x86,
            "odmietnut",
        ),
        ("známe zariadenie zmizlo", 5, zapis("moje-stanice", "orchidea", None, 4), 0x87, "odmietnut"),
        ("poradie smie preskočiť", 9, zapis("moje-stanice", "orchidea", Some("3f0c"), 5), 0x88, "novy"),
    ]
    .into_iter()
    .map(|(popis, por, obsah, non, vysledok)| {
        o([
            ("popis", t(popis)),
            ("poradie", n(por)),
            ("obal", t(k.zasifruj(m2, p(por), nonce(non), &obsah).unwrap())),
            ("vysledok", t(vysledok)),
        ])
    })
    .collect();
    Json::Pole(vsetky)
}

/// Zápisy v poradí, v akom prídu na server: čo má služba prijať a aké poradie má potom uložené.
fn zapisy(tajomstva: &[Tajomstvo; 3], m1: &Meno, m2: &Meno) -> Json {
    let kroky = [
        ("prvý zápis záznamu", 0, m1, 7, 0xa0, "prijat", 7),
        ("ten istý obal s tým istým poradím znova (stratená odpoveď)", 0, m1, 7, 0xa0, "prijat", 7),
        ("to isté poradie, iný obal", 0, m1, 7, 0xa1, "odmietnut", 7),
        ("nižšie poradie", 0, m1, 6, 0xa2, "odmietnut", 7),
        ("vyššie poradie, smie preskočiť", 0, m1, 9, 0xa3, "prijat", 9),
        ("poradie sa porovnáva ako číslo, nie ako text: 10 je viac než 9", 0, m1, 10, 0xa4, "prijat", 10),
        ("starý obal, ktorý bol kedysi prijatý", 0, m1, 7, 0xa0, "odmietnut", 10),
        ("iné meno v tej istej domácnosti má vlastné poradie", 0, m2, 1, 0xa5, "prijat", 1),
        ("to isté meno v inej domácnosti je iný záznam", 2, m1, 1, 0xa6, "prijat", 1),
        ("najväčšie poradie", 0, m2, Poradie::NAJVIAC, 0xa7, "prijat", Poradie::NAJVIAC),
        ("po najväčšom už nič nižšie", 0, m2, Poradie::NAJVIAC - 1, 0xa8, "odmietnut", Poradie::NAJVIAC),
    ];
    Json::Pole(
        kroky
            .into_iter()
            .map(|(popis, x, meno, por, non, vysledok, ulozene)| {
                let k = Kluce::z_tajomstva(&tajomstva[x]);
                let obsah = format!(r#"{{"format":"skuska","verzia":1,"nonce":{non}}}"#);
                o([
                    ("popis", t(popis)),
                    ("hlavicka", t(format!("Bearer {}", k.pristup()))),
                    ("meno", t(meno.text())),
                    ("poradie", n(por)),
                    ("obal", t(k.zasifruj(meno, Poradie::nove(por).unwrap(), nonce(non), &obsah).unwrap())),
                    ("vysledok", t(vysledok)),
                    ("ulozene_poradie", n(ulozene)),
                ])
            })
            .collect(),
    )
}

fn sluzba(pristup: &str, m1: &Meno, m2: &Meno) -> Json {
    let texty = |v: &[&str]| Json::Pole(v.iter().map(|x| t(*x)).collect());
    let m = m1.text();
    o([
        (
            "poznamka",
            t(
                "Tvar hlavičiek a adresy, ktorý má skontrolovať aj služba. Dĺžka obalu sa ráta zo znakov textu.",
            ),
        ),
        (
            "hlavicka_odmietnut",
            texty(&[
                "",
                "Bearer",
                "Bearer ",
                pristup,
                &format!("Basic {pristup}"),
                &format!("Bearer {}", &pristup[..42]),
                &format!("Bearer {pristup}A"),
                &format!("Bearer {pristup}="),
                // tie isté bajty, iný zápis posledného znaku
                &format!("Bearer {}9", &pristup[..42]),
                &format!("Bearer {}", pristup.replace('-', "+").replace('_', "/")),
                &format!("Bearer {} {}", &pristup[..20], &pristup[20..]),
            ]),
        ),
        ("meno_prijat", texty(&[&m, &m2.text()])),
        (
            "meno_odmietnut",
            texty(&[
                "",
                &m[..21],
                &format!("{m}A"),
                &format!("{m}=="),
                &format!("{}x", &m[..21]),
                &format!("+{}", &m[1..]),
                &format!("{}/{}", &m[..5], &m[6..]),
                &format!("{} {}", &m[..5], &m[6..]),
            ]),
        ),
        ("poradie_prijat", texty(&["1", "7", "10", "9007199254740991"])),
        (
            "poradie_odmietnut",
            texty(&[
                "",
                "0",
                "-1",
                "+1",
                "07",
                "1.5",
                "1e3",
                " 7",
                "7 ",
                "0x7",
                "9007199254740992",
                "18446744073709551617",
            ]),
        ),
        ("obal_najviac_znakov", n(obal::NAJVIAC_ZNAKOV)),
        ("obal_znakov_prijat", Json::Pole(vec![n(125_652), n(131_072)])),
        ("obal_znakov_odmietnut", Json::Pole(vec![n(131_073), n(131_114)])),
    ])
}

fn main() {
    let tajomstva = [
        Tajomstvo::nove(rad(0)),
        Tajomstvo::nove([0xff; 16]),
        Tajomstvo::nove(std::array::from_fn(|i| (i as u8).wrapping_mul(0x3d).wrapping_add(0xa7))),
    ];
    let odvodenie = tajomstva
        .iter()
        .map(|x| {
            let k = Kluce::z_tajomstva(x);
            let pristup = bajty(&k.pristup());
            o([
                ("tajomstvo", t(hex(x.bajty()))),
                ("kod", t(x.kod())),
                ("sifra", t(hex(&sifra(x)))),
                ("domacnost", t(hex(k.domacnost()))),
                ("pristup", t(hex(&pristup))),
                ("hlavicka", t(format!("Bearer {}", k.pristup()))),
                ("odtlacok_pristupu", t(hex(&Sha256::z(&pristup)))),
            ])
        })
        .collect();

    let kod1 = tajomstva[0].kod();
    let kod3 = tajomstva[2].kod();
    let holy = kod1.replace('-', "");
    let zamena = |i: usize, c: char| {
        holy.chars().enumerate().map(|(j, z)| if i == j { c } else { z }).collect::<String>()
    };
    let kod_prijat = [
        ("s pomlčkami", kod1.clone(), 0),
        ("bez pomlčiek", holy.clone(), 0),
        ("malé písmená a medzery", kod1.to_lowercase().replace('-', " "), 0),
        ("medzery okolo", format!("  {kod3}\n"), 2),
        ("O namiesto 0, I a L namiesto 1", kod1.replace('0', "O").replacen('1', "I", 1).replace('1', "l"), 0),
    ];
    let mut prehodene: Vec<char> = holy.chars().collect();
    prehodene.swap(9, 10);
    let kod_odmietnut = [
        ("jeden zlý znak", zamena(12, '7')),
        ("prehodené dva susedné znaky", prehodene.into_iter().collect()),
        ("zlý kontrolný znak", zamena(27, 'T')),
        ("nenulové bity na konci 26. znaku", zamena(25, zvys(&holy))),
        ("chýba posledný znak", holy[..27].to_string()),
        ("znak navyše", format!("{holy}0")),
        ("písmeno U v abecede nie je", zamena(3, 'U')),
        ("prázdny", String::new()),
    ];

    let k = Kluce::z_tajomstva(&tajomstva[0]);
    let k3 = Kluce::z_tajomstva(&tajomstva[2]);
    let (m1, m2) = (Meno::nove(rad(0x10)), Meno::nove(rad(0xf0)));
    let p = |c: u64| Poradie::nove(c).unwrap();
    let skuska = r#"{"format":"skuska","verzia":1}"#.to_string();
    let tituly = concat!(
        r#"{"format":"stav-titulov","verzia":1,"program":"orchidea","zariadenie":"3f0c","zapisane":1766950000,"#,
        r#""tituly":[{"druh":"film","nazov":"Lipový med a žltý čln","rok":2012,"#,
        r#""pozrete":{"ano":true,"zmenene":1766940000}}]}"#
    )
    .to_string();
    let presne = |dlzka: usize| {
        let (a, b) = (r#"{"format":"skuska","text":""#, r#""}"#);
        format!("{a}{}{b}", "a".repeat(dlzka - a.len() - b.len()))
    };
    let prijate = [
        ("dohoda", "skúšobný výpočet z dohody", 0, &m1, 7, nonce(0x20), skuska.clone()),
        (
            "diakritika",
            "dĺžka sa ráta v bajtoch UTF-8, nie v znakoch",
            0,
            &m1,
            1,
            nonce(0x30),
            tituly.clone(),
        ),
        (
            "presne-4096",
            "obsah má presne 4 096 bajtov, nič sa nedopĺňa",
            0,
            &m1,
            2,
            nonce(0x40),
            presne(4096),
        ),
        ("4097", "o bajt viac, doplní sa na 8 192", 0, &m1, 3, nonce(0x50), presne(4097)),
        (
            "najvacsie-poradie",
            "poradie 2^53 − 1, iné meno a iná domácnosť",
            2,
            &m2,
            Poradie::NAJVIAC,
            nonce(0x60),
            skuska.clone(),
        ),
        (
            "strop",
            "najväčší dovolený obsah 92 KiB; obal má 125 652 znakov",
            0,
            &m1,
            4,
            nonce(0x70),
            presne(94_208),
        ),
    ];
    let obaly_prijate = prijate
        .iter()
        .map(|(id, popis, x, meno, por, non, obsah)| {
            let kl = if *x == 0 { &k } else { &k3 };
            let ob = kl.zasifruj(meno, p(*por), *non, obsah).unwrap();
            // veľký obsah a obal sa opíšu, aby súbor ostal čitateľný
            let velky = obsah.len() > 8192;
            let obsah_j = if velky {
                o([
                    ("zaciatok", t(&obsah[..27])),
                    ("opakuj", t("a")),
                    ("pocet", n(obsah.len() - 29)),
                    ("koniec", t(&obsah[obsah.len() - 2..])),
                ])
            } else {
                t(obsah.clone())
            };
            let b = bajty(&ob);
            o([
                ("id", t(*id)),
                ("popis", t(*popis)),
                ("tajomstvo", t(hex(tajomstva[*x].bajty()))),
                ("meno", t(meno.text())),
                ("poradie", n(por)),
                ("nonce", t(hex(non))),
                ("aad", t(hex(&kl.overovane(meno, p(*por))))),
                ("obsah", obsah_j),
                ("obsah_bajtov", n(obsah.len())),
                ("obal", if velky { Json::Null } else { t(ob.clone()) }),
                ("obal_znakov", n(ob.len())),
                ("obal_bajtov", n(b.len())),
                ("obal_sha256", t(hex(&Sha256::z(&b)))),
                ("znacka", t(hex(&b[b.len() - 16..]))),
            ])
        })
        .collect();

    let popis_a_kod = |v: &[(&str, String)]| {
        Json::Pole(v.iter().map(|(p, x)| o([("popis", t(*p)), ("vstup", t(x.clone()))])).collect())
    };
    let vsetko = o([
        ("format", t("vymena-vzory-sifrovania")),
        ("verzia", n(1)),
        ("vydanie", t("28. 12. 2026 21:15")),
        (
            "poznamka",
            t(
                "Všetky tajomstvá, mená a nonce sú vymyslené a verejné. Na skutočné údaje sa nikdy nesmú použiť. V zlých obaloch sa nonce zámerne opakuje, aby sa dali porovnať; program ho pri každom šifrovaní berie nový a náhodný.",
            ),
        ),
        ("odvodenie", Json::Pole(odvodenie)),
        (
            "kod_prijat",
            Json::Pole(
                kod_prijat
                    .iter()
                    .map(|(p, v, x)| {
                        o([
                            ("popis", t(*p)),
                            ("vstup", t(v.clone())),
                            ("tajomstvo", t(hex(tajomstva[*x].bajty()))),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("kod_odmietnut", popis_a_kod(&kod_odmietnut)),
        ("obaly_prijate", Json::Pole(obaly_prijate)),
        ("obaly_odmietnute", odmietnute_obaly(&tajomstva, &m1, &m2, &skuska, &tituly)),
        (
            "postupnost",
            o([
                ("tajomstvo", t(hex(tajomstva[0].bajty()))),
                ("meno", t(m2.text())),
                ("kroky", postupnost(&k, &m2)),
            ]),
        ),
        ("sluzba", sluzba(&k.pristup(), &m1, &m2)),
        ("zapisy", zapisy(&tajomstva, &m1, &m2)),
    ]);
    // jeden vzor na riadok: dá sa čítať aj porovnávať
    let Json::Objekt(casti) = &vsetko else { unreachable!() };
    println!("{{");
    for (i, (meno, h)) in casti.iter().enumerate() {
        let ciarka = if i + 1 < casti.len() { "," } else { "" };
        match h {
            Json::Pole(p) => {
                println!("  \"{meno}\": [");
                for (j, x) in p.iter().enumerate() {
                    println!("    {}{}", x.zapis(), if j + 1 < p.len() { "," } else { "" });
                }
                println!("  ]{ciarka}");
            }
            h => println!("  \"{meno}\": {}{ciarka}", h.zapis()),
        }
    }
    println!("}}");
}

/// Posledný znak tajomstva s nenulovými bitmi navyše.
fn zvys(holy: &str) -> char {
    let a = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    a[a.iter().position(|z| *z == holy.as_bytes()[25]).unwrap() + 1] as char
}

/// Kľúč šifry vymysleného tajomstva (modul ho zo seba nevydá, vzory ho ukazujú kvôli kontrole).
fn sifra(x: &Tajomstvo) -> Vec<u8> {
    use orchidea_kryptografia::hkdf;
    hkdf::rozsir::<Sha256>(&hkdf::extrahuj::<Sha256>(b"vymena v1", x.bajty()), b"sifra", 32)
}
