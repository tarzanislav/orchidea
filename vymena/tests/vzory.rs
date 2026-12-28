//! Zmluva s Večernicou a Prometeom: vlastný kód musí dať presne to, čo je vo vzoroch, a odmietnuť všetko, čo sa
//! odmietnuť má.

use orchidea_media::json::{self, Json};
use orchidea_vymena::{Chyba, Kluce, Meno, Poradie, Posledny, Prijem, Tajomstvo, obal};

fn vzory() -> Json {
    json::rozober(include_bytes!("vzory/sifrovanie.json")).unwrap()
}
fn txt(j: &Json, k: &str) -> String {
    j.kluc(k).and_then(Json::text).unwrap_or_else(|| panic!("chýba {k}"))
}
fn cislo(j: &Json, k: &str) -> u64 {
    j.kluc(k).and_then(Json::cele).unwrap_or_else(|| panic!("chýba {k}"))
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn z_hex<const N: usize>(t: &str) -> [u8; N] {
    assert_eq!(t.len(), 2 * N);
    std::array::from_fn(|i| u8::from_str_radix(&t[2 * i..2 * i + 2], 16).unwrap())
}
fn tajomstvo(j: &Json) -> Tajomstvo {
    Tajomstvo::nove(z_hex(&txt(j, "tajomstvo")))
}
fn zaznam(j: &Json) -> (Kluce, Meno, Poradie) {
    (
        Kluce::z_tajomstva(&tajomstvo(j)),
        Meno::z_textu(&txt(j, "meno")).unwrap(),
        Poradie::nove(cislo(j, "poradie")).unwrap(),
    )
}
/// Text, alebo opis dlhého textu.
fn obsah(j: &Json) -> String {
    let o = j.kluc("obsah").unwrap();
    o.text().unwrap_or_else(|| {
        format!(
            "{}{}{}",
            txt(o, "zaciatok"),
            txt(o, "opakuj").repeat(cislo(o, "pocet") as usize),
            txt(o, "koniec")
        )
    })
}

#[test]
fn odvodenie_a_kod() {
    let v = vzory();
    let p = v.kluc("odvodenie").unwrap().prvky();
    assert_eq!(p.len(), 3);
    for x in p {
        let t = tajomstvo(x);
        let k = Kluce::z_tajomstva(&t);
        assert_eq!(t.kod(), txt(x, "kod"));
        assert_eq!(hex(k.domacnost()), txt(x, "domacnost"));
        assert_eq!(format!("Bearer {}", k.pristup()), txt(x, "hlavicka"));
        assert!(!format!("{t:?}{k:?}").contains(&txt(x, "tajomstvo")[..8]), "tajomstvo sa nevypíše");
    }
    for x in v.kluc("kod_prijat").unwrap().prvky() {
        assert_eq!(Tajomstvo::z_kodu(&txt(x, "vstup")), Ok(tajomstvo(x)), "{}", txt(x, "popis"));
    }
    for x in v.kluc("kod_odmietnut").unwrap().prvky() {
        assert!(Tajomstvo::z_kodu(&txt(x, "vstup")).is_err(), "{}", txt(x, "popis"));
    }
}

#[test]
fn prijate_obaly() {
    for x in vzory().kluc("obaly_prijate").unwrap().prvky() {
        let (k, meno, poradie) = zaznam(x);
        let (id, obsah) = (txt(x, "id"), obsah(x));
        assert_eq!(obsah.len() as u64, cislo(x, "obsah_bajtov"), "{id}");
        assert_eq!(hex(&k.overovane(&meno, poradie)), txt(x, "aad"), "{id}");
        let ob = k.zasifruj(&meno, poradie, z_hex(&txt(x, "nonce")), &obsah).unwrap();
        assert_eq!(ob.len() as u64, cislo(x, "obal_znakov"), "{id}");
        if let Some(t) = x.kluc("obal").and_then(Json::text) {
            assert_eq!(ob, t, "{id}");
        }
        assert_eq!(k.otvor(&meno, poradie, &ob), Ok(obsah), "{id}");
        assert!(matches!(k.prijmi(None, &meno, poradie, &ob), Ok(Prijem::Novy(..))), "{id}");
    }
}

#[test]
fn odmietnute_obaly() {
    let v = vzory();
    let p = v.kluc("obaly_odmietnute").unwrap().prvky();
    assert!(p.len() >= 26);
    for x in p {
        let (k, meno, poradie) = zaznam(x);
        let caka = match txt(x, "dovod").as_str() {
            "tvar" => Chyba::Tvar,
            "znacka" => Chyba::Znacka,
            "obsah" => Chyba::Obsah,
            d => panic!("neznámy dôvod {d}"),
        };
        assert_eq!(k.prijmi(None, &meno, poradie, &txt(x, "obal")), Err(caka), "{}", txt(x, "id"));
    }
}

#[test]
fn postupnost_jedneho_zaznamu() {
    let v = vzory();
    let p = v.kluc("postupnost").unwrap();
    let k = Kluce::z_tajomstva(&tajomstvo(p));
    let meno = Meno::z_textu(&txt(p, "meno")).unwrap();
    let mut posledny: Option<Posledny> = None;
    for x in p.kluc("kroky").unwrap().prvky() {
        let r =
            k.prijmi(posledny.as_ref(), &meno, Poradie::nove(cislo(x, "poradie")).unwrap(), &txt(x, "obal"));
        let vysledok = match &r {
            Ok(Prijem::Novy(..)) => "novy",
            Ok(Prijem::Rovnaky) => "rovnaky",
            Ok(Prijem::Starsi) => "starsi",
            Err(Chyba::InyObal | Chyba::InyOdosielatel) => "odmietnut",
            Err(e) => panic!("{}: {e:?}", txt(x, "popis")),
        };
        assert_eq!(vysledok, txt(x, "vysledok"), "{}", txt(x, "popis"));
        if let Ok(Prijem::Novy(_, p)) = r {
            posledny = Some(p);
        }
    }
}

#[test]
fn tvar_pre_sluzbu_a_stropy() {
    let v = vzory();
    let s = v.kluc("sluzba").unwrap();
    let texty =
        |k: &str| s.kluc(k).unwrap().prvky().into_iter().map(|x| x.text().unwrap()).collect::<Vec<_>>();
    for t in texty("meno_prijat") {
        assert_eq!(Meno::z_textu(&t).unwrap().text(), t);
    }
    for t in texty("meno_odmietnut") {
        assert_eq!(Meno::z_textu(&t), None, "{t:?}");
    }
    for t in texty("poradie_prijat") {
        assert_eq!(Poradie::z_textu(&t).unwrap().cislo().to_string(), t);
    }
    for t in texty("poradie_odmietnut") {
        assert_eq!(Poradie::z_textu(&t), None, "{t:?}");
    }
    assert_eq!(cislo(s, "obal_najviac_znakov"), obal::NAJVIAC_ZNAKOV as u64);

    let k = Kluce::z_tajomstva(&Tajomstvo::nove([1; 16]));
    let (m, p) = (Meno::nove([2; 16]), Poradie::nove(1).unwrap());
    let strop = "x".repeat(obal::NAJVIAC_OBSAH);
    assert!(k.zasifruj(&m, p, [0; 12], &strop).unwrap().len() <= obal::NAJVIAC_ZNAKOV);
    assert_eq!(k.zasifruj(&m, p, [0; 12], &(strop + "x")), Err(Chyba::Velky));
    assert_eq!(k.otvor(&m, p, &"A".repeat(obal::NAJVIAC_ZNAKOV + 1)), Err(Chyba::Velky));
}

/// Obaly v poradí zápisov na server sú skutočné: každý sa dá otvoriť v domácnosti, ktorej hlavičku má.
#[test]
fn zapisy_na_server() {
    let v = vzory();
    let domacnosti: Vec<Kluce> =
        v.kluc("odvodenie").unwrap().prvky().into_iter().map(|x| Kluce::z_tajomstva(&tajomstvo(x))).collect();
    let p = v.kluc("zapisy").unwrap().prvky();
    assert_eq!(p.len(), 11);
    for x in p {
        let hlavicka = txt(x, "hlavicka");
        let k = domacnosti.iter().find(|k| format!("Bearer {}", k.pristup()) == hlavicka).unwrap();
        let (meno, poradie) =
            (Meno::z_textu(&txt(x, "meno")).unwrap(), Poradie::nove(cislo(x, "poradie")).unwrap());
        assert!(k.otvor(&meno, poradie, &txt(x, "obal")).is_ok(), "{}", txt(x, "popis"));
        assert!(cislo(x, "ulozene_poradie") >= poradie.cislo(), "{}", txt(x, "popis"));
    }
}

/// Každý zmenený bit obalu, mena, poradia aj domácnosti sa odmietne.
#[test]
fn ziadny_zmeneny_bit_neprejde() {
    let k = Kluce::z_tajomstva(&Tajomstvo::nove([7; 16]));
    let (m, p) = (Meno::nove([9; 16]), Poradie::nove(5).unwrap());
    let ob = k.zasifruj(&m, p, [3; 12], r#"{"format":"skuska"}"#).unwrap();
    let znaky = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    // každý znak začiatku a konca, v strede každý 97.
    for i in (0..ob.len()).filter(|i| *i < 40 || *i + 40 > ob.len() || i % 97 == 0) {
        let h = znaky.iter().position(|z| *z == ob.as_bytes()[i]).unwrap();
        for bit in 0..6 {
            let mut t = ob.clone().into_bytes();
            t[i] = znaky[h ^ (1 << bit)];
            assert!(k.otvor(&m, p, std::str::from_utf8(&t).unwrap()).is_err(), "znak {i}, bit {bit}");
        }
    }
    for i in 0..128 {
        let mut b = [9u8; 16];
        b[i / 8] ^= 1 << (i % 8);
        assert_eq!(k.otvor(&Meno::nove(b), p, &ob), Err(Chyba::Znacka));
        let mut b = [7u8; 16];
        b[i / 8] ^= 1 << (i % 8);
        assert_eq!(Kluce::z_tajomstva(&Tajomstvo::nove(b)).otvor(&m, p, &ob), Err(Chyba::Znacka));
    }
    for i in 0..53 {
        if let Some(ine) = Poradie::nove(5 ^ (1 << i)) {
            assert_eq!(k.otvor(&m, ine, &ob), Err(Chyba::Znacka));
        }
    }
}
