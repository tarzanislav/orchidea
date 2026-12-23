//! **H325 (A, 18. 12. 2026) – tepelná brzda filmu 4K počas prehrávania.**
//!
//! Vlastník 17. 12. 21:57: „krabička sa neprehrieva – 4K len s tepelnou rezervou, inak FHD s hlásením“. H309 stráži
//! len **štart** (verzia 4K sa nad 68 °C nespustí – `S3_4K_TEPLO`). Počas filmu nestrážil nikto: nečinná krabička má
//! okolo 50 °C, takže brána štartu prvý film vždy pustí, a tepelný strážca vie brzdiť len procesor – ten pri filme
//! pracuje na 2–9 % jedného jadra (H316); teplo 4K robí dekodér, pamäť a obvod obrazu. Odhad H316 pre 4K HDR
//! nastojato je 66–75 °C **[H]** – nezmerané.
//!
//! Brzda číta riadky prehrávača (bez zásahu do jeho slučky): `FILM_4K video=…` (film je 4K) a `FILM_TEPLO cast=usek
//! … teplota=<min>-<max>` (každých 30 s). Keď je **najnižšia** teplota úseku aspoň [`PRAH_STOP_C`] v [`USEKOV`]
//! úsekoch po sebe (asi minúta – jedna špička nestačí), film sa zastaví ako tlačidlom Stop (poloha sa uloží) a detail
//! ukáže okno s ponukou verzie FHD, ktorá pokračuje od tej istej polohy. Riadok `S3_4K_TEPLO_FILM …`.
//!
//! Prepínač `teplo_4k_brzda=nie` v SKLENIK.TXT brzdu vypne (napr. skúška s chladiacou podložkou).
//!
//! **H400 (A, 23. 12. 2026 – vlastník 21:37 „vypni“; predtým „teplotou už neargumentuj, 105 stupňov ešte je
//! v poriadku“):** na S905X3 v režime používateľa (`rezim=pouzivatel`) je brzda vypnutá vždy ([`zapnuta`]) – film
//! človeka sa pod 90 °C pre teplo nebrzdí; horúčavu stráži poistka 90 °C / 60 s (H353) a tvrdá brzda H357 v KLÍČI.

/// Teplota (°C), od ktorej sa film 4K zastaví – núdzový prah, ktorý uvádza H305 pri bráne štartu (68 °C je brána
/// štartu, 65 °C strop strážcu pre TV krabičky). **[H]** – po zmeraní 20 min 4K HDR (H316, skúška S5) sa má
/// nastaviť podľa skutočnej ustálenej teploty.
pub const PRAH_STOP_C: f32 = 75.0;
/// Koľko úsekov `FILM_TEPLO` po sebe (30 s každý) musí byť celých nad prahom.
pub const USEKOV: u32 = 2;

/// **H400:** platí brzda pre tento film? `novinka` = SKLENIK.TXT ju nevypol (`teplo_4k_brzda`), `pouzivatel` = obraz
/// u používateľa (`rezim=pouzivatel`), `model` = `/proc/device-tree/model`. S905X3 (X96 Max Plus, Odroid C4) v režime
/// používateľa nikdy; vývojové krabičky a ostatné dosky ako doteraz.
pub fn zapnuta(novinka: bool, pouzivatel: bool, model: &str) -> bool {
    novinka && !(pouzivatel && crate::strazca::je_s905x3(model))
}

/// Stav brzdy jedného prehrávača (jeden film alebo diel).
#[derive(Debug, Default)]
pub struct Brzda4k {
    je_4k: bool,
    nad: u32,
    zastavene: bool,
}

/// Rozsah teploty z riadku `FILM_TEPLO cast=usek … teplota=<min>-<max> …`; iný riadok alebo `teplota=?` = `None`.
fn teplota_useku(riadok: &str) -> Option<(f32, f32)> {
    let r = riadok.strip_prefix("FILM_TEPLO ")?;
    if !r.split_whitespace().any(|p| p == "cast=usek") {
        return None;
    }
    let t = r.split_whitespace().find_map(|p| p.strip_prefix("teplota="))?;
    // záporné teploty krabička pri filme nemá – oddeľovač je prvá pomlčka za prvým znakom
    let i = t.char_indices().skip(1).find(|(_, c)| *c == '-').map(|(i, _)| i)?;
    let (min, max) = (t[..i].parse::<f32>().ok()?, t[i + 1..].parse::<f32>().ok()?);
    (min.is_finite() && max.is_finite()).then_some((min, max))
}

impl Brzda4k {
    /// Riadok prehrávača. `Some(riadok denníka)` = film treba zastaviť (len raz za prehrávač).
    pub fn riadok(&mut self, riadok: &str) -> Option<String> {
        let riadok = riadok.trim();
        if riadok.starts_with("FILM_4K video=") {
            self.je_4k = true;
            return None;
        }
        let (min, max) = teplota_useku(riadok)?;
        if !self.je_4k || self.zastavene {
            return None;
        }
        self.nad = if min >= PRAH_STOP_C { self.nad + 1 } else { 0 };
        if self.nad < USEKOV {
            return None;
        }
        self.zastavene = true;
        Some(format!(
            "S3_4K_TEPLO_FILM teplota={min:.1}-{max:.1} prah={PRAH_STOP_C:.0} usekov={USEKOV} rozhodnutie=stop_ponuka_fhd \
             (H325)"
        ))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn usek(min: f32, max: f32) -> String {
        format!(
            "FILM_TEPLO cast=usek cas_s=30 teplota={min:.1}-{max:.1} takt_mhz=1000/1000/1000 strop_mhz=1000/1000 \
             jadier=1/4 strazca=ano cpu_pct=6"
        )
    }

    #[test]
    fn h325_brzda_len_4k_a_len_trvale_teplo() {
        // film 1080p: aj horúci úsek nič (brzda je len pre 4K – ostatné stráži strážca ako doteraz)
        let mut b = Brzda4k::default();
        assert_eq!(b.riadok(&usek(76.0, 77.0)), None);
        assert_eq!(b.riadok(&usek(76.0, 77.0)), None);
        // film 4K: jedna špička nestačí, úsek pod prahom počítanie vynuluje
        let mut b = Brzda4k::default();
        assert_eq!(
            b.riadok("FILM_4K video=3840x2160 vystup=1920x1080@23.976 vystup_4k=nie teplota=52.0 (H305)"),
            None
        );
        assert_eq!(b.riadok(&usek(74.0, 76.5)), None, "najnižšia teplota úseku pod prahom");
        assert_eq!(b.riadok(&usek(75.2, 76.0)), None, "prvý celý úsek nad prahom");
        assert_eq!(b.riadok(&usek(74.9, 75.5)), None, "prerušené");
        assert_eq!(b.riadok(&usek(75.0, 75.8)), None);
        let r = b.riadok(&usek(75.4, 76.1)).expect("druhý úsek po sebe");
        assert_eq!(
            r,
            "S3_4K_TEPLO_FILM teplota=75.4-76.1 prah=75 usekov=2 rozhodnutie=stop_ponuka_fhd (H325)"
        );
        // len raz
        assert_eq!(b.riadok(&usek(78.0, 79.0)), None);
    }

    /// **H400:** režim používateľa na S905X3 – brzda 4K vypnutá; vývoj a iné dosky podľa prepínača ako doteraz.
    #[test]
    fn h400_brzda_4k_vypnuta_u_pouzivatela() {
        for model in ["Amediatech X96 Max Plus\0", "Hardkernel ODROID-C4"] {
            assert!(!zapnuta(true, true, model), "{model}: režim používateľa");
            assert!(zapnuta(true, false, model), "{model}: vývoj ako doteraz");
            assert!(!zapnuta(false, false, model), "{model}: teplo_4k_brzda=nie");
        }
        for model in ["Tanix TX68", "Raspberry Pi 4 Model B"] {
            assert!(zapnuta(true, true, model), "{model}: iná doska ako doteraz");
            assert!(!zapnuta(false, true, model));
        }
    }

    #[test]
    fn h325_brzda_cita_len_useky() {
        let mut b = Brzda4k::default();
        b.riadok("FILM_4K video=3840x1600 vystup=3840x2160@24.000 vystup_4k=ano teplota=? (H305)");
        // riadok odporúčania pri štarte nie je úsek; súhrn filmu a neúplné riadky tiež nie
        for r in [
            "FILM_4K_TEPLO teplota=69.4 prah=68 odporucanie=dalsi_film_1080p – krabička je teplá",
            "FILM_TEPLO cast=celok cas_s=600 teplota=80.0-81.0 takt_mhz=1000/1000/1000",
            "FILM_TEPLO cast=usek cas_s=30 teplota=? takt_mhz=1000/1000/1000",
            "FILM_TEPLO cast=usek cas_s=30 teplota=80.0 takt_mhz=1000/1000/1000",
            "FILM_TEPLO cast=usek cas_s=30 teplota=x-y",
            "FILM_CHLAD teplota=80.3 sklon=+0.42 ustali=82.1",
            "",
        ] {
            assert_eq!(b.riadok(r), None, "{r}");
        }
        assert_eq!(teplota_useku(&usek(58.6, 61.0)), Some((58.6, 61.0)));
        assert_eq!(b.riadok(&usek(80.0, 81.0)), None);
        assert!(b.riadok(&format!("  {}  ", usek(80.0, 81.0))).is_some(), "medzery okolo riadku");
    }
}
