//! **Katalóg trvalých označení staníc** (H473) – verejný katalóg Večernice ([`ADRESA_KATALOGU`]) si aplikácia
//! stiahne raz a potom **najviac raz za 7 dní**; uloží ho do pamäte aplikácie (`pamat/katalog-stanic.json`
//! a čas stiahnutia v `katalog-stanic.cas`). Bez siete alebo pri chybe použije uloženú kópiu. Katalóg nie je
//! v repozitári ORCHIDEA (mená skutočných staníc); párovanie robí vlastný kód `orchidea_tvprogram::stanice`.

use orchidea_tvprogram::stanice::{ADRESA_KATALOGU, KatalogStanic, treba_obnovit};
use std::path::Path;

/// Súbor katalógu a času stiahnutia v pamäti aplikácie.
pub const SUBOR_KATALOGU: &str = "katalog-stanic.json";
pub const SUBOR_CASU: &str = "katalog-stanic.cas";
/// Najväčší katalóg (bajty).
pub const NAJVIAC_KATALOGU: usize = 8 << 20;

/// Katalóg z pamäte, ak treba (chýba alebo je starší ako 7 dní), zo siete cez `stiahni` (len verejná adresa –
/// žiadne údaje účtu). Nový platný katalóg sa uloží; neplatný alebo chyba siete → uložená kópia.
pub fn nacitaj_katalog(
    pamat: &Path,
    teraz: i64,
    stiahni: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
) -> Option<KatalogStanic> {
    let ulozeny = std::fs::read_to_string(pamat.join(SUBOR_KATALOGU)).ok();
    let kedy =
        std::fs::read_to_string(pamat.join(SUBOR_CASU)).ok().and_then(|t| t.trim().parse::<i64>().ok());
    let platny_ulozeny = ulozeny.as_deref().and_then(|t| KatalogStanic::citaj(t).ok());
    if platny_ulozeny.is_some() && !treba_obnovit(kedy, teraz) {
        return platny_ulozeny;
    }
    match stiahni(ADRESA_KATALOGU) {
        Ok(b) => {
            match String::from_utf8(b).ok().and_then(|t| KatalogStanic::citaj(&t).ok().map(|k| (t, k))) {
                Some((t, k)) => {
                    let _ = std::fs::create_dir_all(pamat);
                    let _ = std::fs::write(pamat.join(SUBOR_KATALOGU), t);
                    let _ = std::fs::write(pamat.join(SUBOR_CASU), teraz.to_string());
                    Some(k)
                }
                None => platny_ulozeny,
            }
        }
        Err(_) => platny_ulozeny,
    }
}

/// Stiahne verejnú adresu cez sieť aplikácie (HTTPS s overením servera, jedno spojenie).
pub fn stiahni_verejne(siet: &mut crate::siet::SietOrchidea, adresa: &str) -> Result<Vec<u8>, String> {
    use lyra_stiahnutie::SietStiahnutia;
    use std::io::Read;
    let mut o = siet.ziskaj(&lyra_iptv::TajnaAdresa::nova(adresa), None)?;
    if o.hlavicky.stav != 200 {
        return Err(format!("server odpovedal {}", o.hlavicky.stav));
    }
    let mut v = Vec::new();
    o.telo
        .as_mut()
        .take(NAJVIAC_KATALOGU as u64 + 1)
        .read_to_end(&mut v)
        .map_err(|_| "spojenie prerušené".to_string())?;
    if v.len() > NAJVIAC_KATALOGU {
        return Err("katalóg je priveľký".into());
    }
    Ok(v)
}

#[cfg(test)]
mod skusky {
    use super::*;

    const KATALOG: &str = r#"{"format":"katalog-stanic","verzia":1,"stanice":[{"id":"sk.javor","nazov":"Javor","krajina":"SK","plati":["SK"]}]}"#;

    #[test]
    fn pamat_bez_siete_a_obnova_po_7_dnoch() {
        let d = std::env::temp_dir().join(format!("orchidea-katalog-stanic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        // prvé spustenie bez siete – nič
        assert!(nacitaj_katalog(&d, 1000, &mut |_| Err("bez siete".into())).is_none());
        // so sieťou – uloží sa
        let mut adresy = Vec::new();
        let k = nacitaj_katalog(&d, 1000, &mut |a| {
            adresy.push(a.to_string());
            Ok(KATALOG.as_bytes().to_vec())
        });
        assert_eq!(k.map(|k| k.len()), Some(1));
        assert_eq!(adresy, [ADRESA_KATALOGU]);
        // o deň neskôr: z pamäte, sieť sa nepýta
        let k = nacitaj_katalog(&d, 1000 + 86_400, &mut |_| panic!("sieť sa nemá pýtať"));
        assert_eq!(k.map(|k| k.len()), Some(1));
        // po 7 dňoch bez siete: uložená kópia
        let k = nacitaj_katalog(&d, 1000 + 8 * 86_400, &mut |_| Err("bez siete".into()));
        assert_eq!(k.map(|k| k.len()), Some(1));
        // po 7 dňoch so sieťou, ale pokazený súbor zo siete: uložená kópia ostane
        let k = nacitaj_katalog(&d, 1000 + 8 * 86_400, &mut |_| Ok(b"{nie json".to_vec()));
        assert_eq!(k.map(|k| k.len()), Some(1));
        let _ = std::fs::remove_dir_all(&d);
    }
}
