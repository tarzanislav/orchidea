//! **H462 – stav obrazovky Kinovne pre robota na meranie** (vlastník 26. 12. 22:06: „cesty v menu bez hádania“).
//! Proces TV po každom kroku relácie S3 zapíše do RAM (`/run/sklenik/s3-obrazovka.txt`) krátky stav: ktorá
//! obrazovka, ľavé menu (položky a zameraná – tematické zoznamy menom bez diakritiky), rady domova Kinovne (id bloku),
//! zameranie v knižnici, panel filtrov, dĺžka titulu v detaile. **Len čísla, id radov a mená vlastných zoznamov** –
//! žiadne tituly, adresy ani účty. Zapisuje sa len keď klávesy dáva robot na meranie (značka
//! [`crate::s3_strazca::ZNACKA_MERANIA`]); súbor do denníka nejde.

use super::{ObrazovkaS3, RelaciaS3};

/// Súbor stavu (RAM).
pub const SUBOR: &str = "/run/sklenik/s3-obrazovka.txt";
/// Značka formátu (prvý riadok).
pub const ZNACKA: &str = "s3-obrazovka-1";

/// Meno bez diakritiky, malými písmenami, len písmená a číslice (napr. „ROZPRÁVKY [cs: POHÁDKY]“ →
/// `rozpravkycspohadky`).
pub fn kluc_mena(t: &str) -> String {
    t.chars()
        .map(orchidea_tv::zoznam::zaklad)
        .flat_map(char::to_lowercase)
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// Stav relácie ako text (čistá logika – skúšky).
pub fn text(r: &RelaciaS3) -> String {
    let mut t = format!("{ZNACKA}\n");
    let mut pole = |k: &str, v: String| {
        t += &format!("{k}={v}\n");
    };
    let menu = &r.menu;
    let nadpisy = r.tematicke.nadpisy();
    let polozky: Vec<String> = (0..menu.pocet())
        .map(|i| match menu.id(i) {
            Some(orchidea_tv::s3::PolozkaNavigacie::Tematicky(j)) => {
                format!("Tematicky:{}", nadpisy.get(usize::from(j)).map_or(String::new(), |n| kluc_mena(n)))
            }
            Some(p) => format!("{p:?}"),
            None => "prepinac".into(),
        })
        .collect();
    pole("menu", u8::from(menu.v_menu()).to_string());
    pole("menu_polozky", polozky.join(","));
    let zamerana = menu.zamerana().and_then(|z| (0..menu.pocet()).find(|&i| menu.id(i) == Some(z)));
    pole("menu_zamerana", zamerana.map_or("-".into(), |i| i.to_string()));
    match &r.obrazovka {
        ObrazovkaS3::Domov(d) => {
            pole("obrazovka", "domov".into());
            let (idy, z, v_rade, vid) = d.stav_pre_robota();
            pole("rady", idy.join(","));
            if let Some((rad, st)) = z {
                pole("rad", rad.to_string());
                pole("stlpec", st.to_string());
            }
            pole("v_rade", v_rade.to_string());
            pole("viditelnych", vid.to_string());
        }
        ObrazovkaS3::Kniznica(k) => {
            pole("obrazovka", if k.je_nahodny() { "nahodny".into() } else { "kniznica".into() });
            pole("zalozka", format!("{:?}", k.zalozka()));
            let zona = match k.zameranie() {
                orchidea_tv::s3::ZonaKniznice::Hlavicka(i) => format!("hlavicka:{i}"),
                orchidea_tv::s3::ZonaKniznice::Klavesnica(a, b) => format!("klavesnica:{a}:{b}"),
                orchidea_tv::s3::ZonaKniznice::Mriezka(i) => format!("mriezka:{i}"),
            };
            pole("zona", zona);
            pole("poloziek", k.polozky().len().to_string());
            let (stlpcov, radov) = k.rozmer_mriezky();
            pole("stlpcov", stlpcov.to_string());
            pole("radov", radov.to_string());
            pole("klavesnica", u8::from(k.klavesnica_vidno()).to_string());
            let panel = k.panel_pre_robota().map_or("-".into(), |(d, z, n)| format!("{d}:{z}:{n}"));
            pole("panel", panel);
            pole("zoznam", u8::from(k.zoznam().is_some()).to_string());
        }
        ObrazovkaS3::Detail(d) => {
            pole("obrazovka", "detail".into());
            pole("detail_min", d.dlzka_min().map_or("-".into(), |m| m.to_string()));
            pole("zostava_min", d.zostava_min().map_or("-".into(), |m| m.to_string()));
        }
        ObrazovkaS3::Zoznamy(_) => pole("obrazovka", "zoznamy".into()),
        _ => pole("obrazovka", "ine".into()),
    }
    t
}

/// Hostiteľ po kroku relácie: stav do RAM, keď klávesy dáva robot na meranie (inak nič – ani zápis).
pub fn po_kroku(r: Option<&RelaciaS3>) {
    if !crate::s3_strazca::robot_merania() {
        return;
    }
    let t = match r {
        Some(r) => text(r),
        None => format!("{ZNACKA}\nobrazovka=zatvorene\n"),
    };
    let _ = std::fs::write(SUBOR, t);
}

/// Skúšky robota na skutočných obrazovkách (H488): relácia so zabudovanými verejnými zoznamami v daný deň.
#[cfg(test)]
pub fn s_tematickymi(r: &mut RelaciaS3, den: orchidea_lokalizacia::kalendar::Den) {
    let zoznamy = crate::s3_tematicke::verejne().viditelne();
    r.tematicke =
        crate::s3_tematicke::TematickeS3::na_skusku(Some(Default::default()), zoznamy, None, Some(den));
    r.prestav_menu(&mut super::VysledokS3::nic());
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::robot_meranie::obrazovka::Obrazovka;
    use crate::s3::SpravaS3;
    use orchidea_tv::Kluc;

    fn stupnica() -> orchidea_vzhlad::miery::StupnicaTv {
        orchidea_vzhlad::miery::StupnicaTv::pre(&orchidea_vzhlad::miery::MeraniaObrazovky::z_edid(
            110,
            62,
            orchidea_vzhlad::miery::VelkostPisma::Bezne,
        ))
    }

    /// Skutočná relácia S3: rady domova podľa id, ľavé menu, náhľad Filmov – stav v tvare, ktorý robot prečíta.
    #[test]
    fn stav_skutocnej_relacie_pre_robota() {
        use orchidea_tv::s3::UdalostDomovaS3;
        let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
        let polozky: Vec<String> = (0..30)
            .map(|i| {
                format!(
                    r#""m{i}":{{"id":"m{i}","kind":"movie","title":"T {i}","images":{{"poster":"/i/{i}"}}}}"#
                )
            })
            .collect();
        let idy = |a: usize, b: usize| (a..b).map(|i| format!(r#""m{i}""#)).collect::<Vec<_>>().join(",");
        let domov = lyra_s3::typy::rozober_domov(
            format!(
                r#"{{"blocks":[{{"id":"core.continue","type":"row","item_ids":[{}]}},
                    {{"id":"core.latest_movies","type":"row","item_ids":[{}]}}],"items":{{{}}}}}"#,
                idy(0, 3),
                idy(3, 30),
                polozky.join(",")
            )
            .as_bytes(),
        )
        .expect("domov");
        r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov))));
        let o = Obrazovka::z_textu(&text(&r)).expect("stav");
        assert_eq!(o.obrazovka, "domov");
        assert_eq!(o.rady, vec!["core.continue", "core.latest_movies"]);
        assert_eq!((o.rad, o.stlpec, o.v_rade), (Some(0), Some(0), 3));
        assert!(!o.menu && o.polozka_menu(&["Filmy"]) == Some(1), "{o:?}");
        // rad Novo pridané: ▼ – 27 kariet, na obrazovke len časť
        r.kluc(Kluc::Dole);
        let o = Obrazovka::z_textu(&text(&r)).expect("stav");
        assert_eq!((o.rad, o.v_rade), (Some(1), 27));
        assert!(o.viditelnych > 2 && o.viditelnych < 27, "{o:?}");
        // ◀ na prvej karte otvorí menu na Domove, ▼ Filmy, po pokoji náhľad knižnice
        r.kluc(Kluc::Vlavo);
        let o = Obrazovka::z_textu(&text(&r)).expect("stav");
        assert!(o.menu && o.menu_zamerana == Some(0), "{o:?}");
        r.kluc(Kluc::Dole);
        r.pokoj();
        let o = Obrazovka::z_textu(&text(&r)).expect("stav");
        assert_eq!(
            (o.obrazovka.as_str(), o.zalozka.as_str(), o.menu_zamerana),
            ("kniznica", "Filmy", Some(1))
        );
        assert_eq!(kluc_mena("ROZPRÁVKY [cs: POHÁDKY]"), "rozpravkycspohadky");
        assert_eq!(kluc_mena("ZLATÝ FOND CZ/SK"), "zlatyfondczsk");
    }
}
