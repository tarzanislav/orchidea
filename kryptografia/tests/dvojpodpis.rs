//! Uložené vzory dvojitého podpisu (H500, `docs/dvojpodpis.md`) – slúžia aj iným projektom. `orchidea.json` podpísal
//! tento balík verejným skúšobným kľúčom, `openssl.json` nezávislý program OpenSSL (kľúč hneď zabudol); oba overil
//! OpenSSL (`nastroje/dvojpodpis_rozhodca.py`).

use orchidea_kryptografia::dvojpodpis::{
    self, Chyba, SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce, VerejneKluce,
};
use orchidea_media::json::{self, Json};

struct Vzor {
    kontext: String,
    sprava: Vec<u8>,
    p384: String,
    slhdsa: String,
    podpis: String,
}

fn vzor(obsah: &str) -> Vzor {
    let j = json::rozober(obsah.as_bytes()).expect("JSON");
    let t = |k: &str| j.kluc(k).and_then(Json::text).unwrap_or_else(|| panic!("chýba {k}"));
    let h = t("sprava_hex");
    Vzor {
        kontext: t("kontext"),
        sprava: (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect(),
        p384: t("p384"),
        slhdsa: t("slhdsa"),
        podpis: t("podpis"),
    }
}

fn over_vzor(v: &Vzor) {
    let k = VerejneKluce { p384: &v.p384, slhdsa: &v.slhdsa };
    assert_eq!(dvojpodpis::over(&k, &v.kontext, &v.sprava, &v.podpis), Ok(()));
    let mut ina = v.sprava.clone();
    ina.push(b' ');
    assert_eq!(
        dvojpodpis::over(&k, &v.kontext, &ina, &v.podpis),
        Err(Chyba::Nesedi { p384: false, slhdsa: false })
    );
    assert!(dvojpodpis::over(&k, "iny kontext", &v.sprava, &v.podpis).is_err());
}

#[test]
fn vzor_openssl() {
    over_vzor(&vzor(include_str!("dvojpodpis/openssl.json")));
}

/// Náš vzor je opakovateľný: skúšobné semeno, náhoda podpisu samé nuly.
#[test]
fn vzor_orchidea() {
    let v = vzor(include_str!("dvojpodpis/orchidea.json"));
    over_vzor(&v);
    assert_eq!((v.p384.as_str(), v.slhdsa.as_str()), (SKUSOBNE_KLUCE.p384, SKUSOBNE_KLUCE.slhdsa));
    let t = TajneKluce::z_nahody(&SKUSOBNE_SEMENO).podpis(&v.kontext, &v.sprava, &[0; 16]).unwrap();
    assert!(t == v.podpis, "podpis sa líši od uloženého vzoru");
}

/// Dvojica zložená z podpisov dvoch rôznych vzorov neplatí ani jedným párom kľúčov.
#[test]
fn zmiesane_vzory_neplatia() {
    let (a, b) =
        (vzor(include_str!("dvojpodpis/orchidea.json")), vzor(include_str!("dvojpodpis/openssl.json")));
    assert_eq!((&a.kontext, &a.sprava), (&b.kontext, &b.sprava));
    let (pa, _) = dvojpodpis::rozober(&a.podpis).unwrap();
    let (_, sb) = dvojpodpis::rozober(&b.podpis).unwrap();
    let zmes = dvojpodpis::do_textu(&pa, &sb);
    for v in [&a, &b] {
        let k = VerejneKluce { p384: &v.p384, slhdsa: &v.slhdsa };
        assert!(matches!(dvojpodpis::over(&k, &v.kontext, &v.sprava, &zmes), Err(Chyba::Nesedi { .. })));
    }
}
