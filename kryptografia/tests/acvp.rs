//! Skúšky vlastného SLH-DSA-SHA2-128s oficiálnymi vzormi **NIST ACVP** (FIPS 205) – H500.
//!
//! Malý výber z repozitára usnistgov/ACVP-Server (`acvp/zdroj.json`, vyrobí a overí `nastroje/acvp_vyber.py`):
//! tvorba kľúčov, podpis bez náhody aj s náhodou (celý podpis bajt po bajte) a overenie dobrých, zmenených,
//! skrátených aj predĺžených podpisov. Súbory sú zahrnuté cez `include_str!` – skúšky bežia aj vo WASI.

use orchidea_kryptografia::slhdsa;
use orchidea_media::json::{self, Json};

fn testy(obsah: &str, druh: &str, pocet: usize) -> Vec<Json> {
    let j = json::rozober(obsah.as_bytes()).expect("JSON");
    let t = |k: &str| j.kluc(k).and_then(Json::text).unwrap();
    assert_eq!((t("algorithm").as_str(), t("mode").as_str()), ("SLH-DSA", druh));
    assert_eq!((t("revision").as_str(), t("parameterSet").as_str()), ("FIPS205", "SLH-DSA-SHA2-128s"));
    let v: Vec<Json> = j.kluc("tests").map(Json::prvky).unwrap().into_iter().cloned().collect();
    assert_eq!(v.len(), pocet, "počet vzorov {druh}");
    v
}

fn hex(t: &Json, pole: &str) -> Vec<u8> {
    let s = t.kluc(pole).and_then(Json::text).unwrap_or_else(|| panic!("chýba pole {pole}"));
    assert!(s.len().is_multiple_of(2) && s.bytes().all(|b| b.is_ascii_hexdigit()), "{pole}");
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn cislo(t: &Json) -> u64 {
    t.kluc("tcId").and_then(Json::cele).unwrap()
}

#[test]
fn acvp_tvorba_klucov() {
    for t in testy(include_str!("acvp/slh_dsa_sha2_128s_keyGen.json"), "keyGen", 10) {
        let semena = [hex(&t, "skSeed"), hex(&t, "skPrf"), hex(&t, "pkSeed")].concat();
        let (sk, pk) = slhdsa::kluce_zo_semien(&semena.try_into().unwrap());
        assert_eq!(sk.to_vec(), hex(&t, "sk"), "tcId {}: tajný kľúč", cislo(&t));
        assert_eq!(pk.to_vec(), hex(&t, "pk"), "tcId {}: verejný kľúč", cislo(&t));
    }
}

#[test]
fn acvp_podpis() {
    let mut s_nahodou = 0;
    for t in testy(include_str!("acvp/slh_dsa_sha2_128s_sigGen.json"), "sigGen", 6) {
        let sk = hex(&t, "sk").try_into().unwrap();
        let (kontext, sprava) = (hex(&t, "context"), hex(&t, "message"));
        let nahoda: Option<[u8; 16]> =
            t.kluc("additionalRandomness").map(|_| hex(&t, "additionalRandomness").try_into().unwrap());
        s_nahodou += usize::from(nahoda.is_some());
        let p = slhdsa::podpis(&sk, &kontext, &sprava, nahoda.as_ref()).expect("podpis");
        assert!(p == hex(&t, "signature"), "tcId {}: podpis sa líši", cislo(&t));
        assert!(slhdsa::over(&hex(&t, "pk"), &kontext, &sprava, &p), "tcId {}: overenie", cislo(&t));
    }
    assert_eq!(s_nahodou, 3);
}

#[test]
fn acvp_overenie() {
    let mut platne = 0;
    for t in testy(include_str!("acvp/slh_dsa_sha2_128s_sigVer.json"), "sigVer", 9) {
        let ma = t.kluc("testPassed").and_then(Json::logicka).unwrap();
        let vysledok =
            slhdsa::over(&hex(&t, "pk"), &hex(&t, "context"), &hex(&t, "message"), &hex(&t, "signature"));
        assert_eq!(vysledok, ma, "tcId {} ({:?})", cislo(&t), t.kluc("reason").and_then(Json::text));
        platne += usize::from(ma);
    }
    assert_eq!(platne, 2, "platné vzory");
}
