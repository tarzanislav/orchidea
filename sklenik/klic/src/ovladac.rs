//! A8 – diaľkový ovládač: tlačidlá z CEC (ovládač televízora cez HDMI) a z IR alebo klávesnice (vstupné zariadenia
//! jadra, kódy `KEY_*`) na jedno tlačidlo ORCHIDEE – pre domovskú obrazovku TV (Domov) aj pre prehrávač filmu.
//!
//! Zdroje kódov: HDMI 1.4b, CEC tabuľka 27 „User Control Codes“ (`<User Control Pressed>`), a čísla klávesov
//! jadra Linux (`include/uapi/linux/input-event-codes.h`). Diaľkové ovládače TV krabičiek (meson-ir, mapy rc-core)
//! posielajú kódy `KEY_*` cez vstupné zariadenie ako klávesnica.

/// Tlačidlo ovládača (spoločné pre CEC aj IR).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tlacidlo {
    Hore,
    Dole,
    Vlavo,
    Vpravo,
    Ok,
    Spat,
    Domov,
    Ponuka,
    Prehraj,
    Pauza,
    PrehrajPauza,
    Stop,
    Dopredu,
    Dozadu,
    Dalsi,
    Predosly,
    HlasitostHore,
    HlasitostDole,
    Ticho,
    Cislo(u8),
}

/// CEC `<User Control Pressed>` → tlačidlo (HDMI 1.4b CEC, tabuľka 27).
pub fn z_cec(kod: u8) -> Option<Tlacidlo> {
    use Tlacidlo::*;
    Some(match kod {
        0x00 | 0x2B => Ok,
        0x01 => Hore,
        0x02 => Dole,
        0x03 => Vlavo,
        0x04 => Vpravo,
        0x09 => Domov,
        0x0A | 0x0B | 0x11 => Ponuka,
        0x0D => Spat,
        0x20..=0x29 => Cislo(kod - 0x20),
        0x41 => HlasitostHore,
        0x42 => HlasitostDole,
        0x43 | 0x65 | 0x66 => Ticho,
        0x44 | 0x60 => Prehraj,
        0x45 | 0x64 => Stop,
        0x46 => Pauza,
        0x61 => PrehrajPauza,
        0x48 => Dozadu,
        0x49 => Dopredu,
        0x4B => Dalsi,
        0x4C => Predosly,
        _ => return None,
    })
}

/// Kláves jadra (`KEY_*`) → tlačidlo; diaľkové ovládače IR a klávesnica.
pub fn z_klavesu(kod: u16) -> Option<Tlacidlo> {
    use Tlacidlo::*;
    Some(match kod {
        103 => Hore,                                 // KEY_UP
        108 => Dole,                                 // KEY_DOWN
        105 => Vlavo,                                // KEY_LEFT
        106 => Vpravo,                               // KEY_RIGHT
        28 | 96 | 0x160 | 0x161 => Ok,               // KEY_ENTER, KEY_KPENTER, KEY_OK, KEY_SELECT
        1 | 14 | 158 | 174 => Spat,                  // KEY_ESC, KEY_BACKSPACE, KEY_BACK, KEY_EXIT
        102 | 172 => Domov,                          // KEY_HOME, KEY_HOMEPAGE
        139 | 0x16D => Ponuka,                       // KEY_MENU, KEY_CONTEXT_MENU
        207 | 200 => Prehraj,                        // KEY_PLAY, KEY_PLAYCD
        119 | 201 => Pauza,                          // KEY_PAUSE, KEY_PAUSECD
        164 | 57 => PrehrajPauza,                    // KEY_PLAYPAUSE, KEY_SPACE
        128 | 166 => Stop,                           // KEY_STOP, KEY_STOPCD
        208 => Dopredu,                              // KEY_FASTFORWARD
        168 => Dozadu,                               // KEY_REWIND
        163 => Dalsi,                                // KEY_NEXTSONG
        165 => Predosly,                             // KEY_PREVIOUSSONG
        115 => HlasitostHore,                        // KEY_VOLUMEUP
        114 => HlasitostDole,                        // KEY_VOLUMEDOWN
        113 => Ticho,                                // KEY_MUTE
        11 | 0x200 => Cislo(0),                      // KEY_0, KEY_NUMERIC_0
        2..=10 => Cislo((kod - 1) as u8),            // KEY_1 … KEY_9
        0x201..=0x209 => Cislo((kod - 0x200) as u8), // KEY_NUMERIC_1 … 9
        _ => return None,
    })
}

/// Príkaz pre prehrávač filmu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prikaz {
    PauzaAleboPokracuj,
    Pauza,
    Pokracuj,
    /// Posun o `ns` (záporné = dozadu).
    Posun(i64),
    Stop,
}

/// Krok posunu šípkami (vľavo/vpravo) a pretáčaním; hore/dole o minútu.
pub const KROK_POSUNU_NS: i64 = 10_000_000_000;
pub const KROK_POSUNU_HORE_NS: i64 = 60_000_000_000;

/// Tlačidlo počas filmu → príkaz prehrávača (ako bežné prehrávače: OK = pauza, šípky = posun, Späť = koniec).
pub fn prikaz_filmu(t: Tlacidlo) -> Option<Prikaz> {
    use Tlacidlo::*;
    Some(match t {
        Ok | PrehrajPauza => Prikaz::PauzaAleboPokracuj,
        Pauza => Prikaz::Pauza,
        Prehraj => Prikaz::Pokracuj,
        Vpravo | Dopredu => Prikaz::Posun(KROK_POSUNU_NS),
        Vlavo | Dozadu => Prikaz::Posun(-KROK_POSUNU_NS),
        Hore | Dalsi => Prikaz::Posun(KROK_POSUNU_HORE_NS),
        Dole | Predosly => Prikaz::Posun(-KROK_POSUNU_HORE_NS),
        Spat | Stop | Domov => Prikaz::Stop,
        _ => return None,
    })
}

/// Príkaz ako riadok textu (rúra medzi správcom systému a prehrávačom) a späť.
pub fn riadok(p: Prikaz) -> String {
    match p {
        Prikaz::PauzaAleboPokracuj => "PAUZA_POKRACUJ".into(),
        Prikaz::Pauza => "PAUZA".into(),
        Prikaz::Pokracuj => "POKRACUJ".into(),
        Prikaz::Posun(ns) => format!("POSUN {ns}"),
        Prikaz::Stop => "STOP".into(),
    }
}

pub fn z_riadku(r: &str) -> Option<Prikaz> {
    let mut c = r.split_whitespace();
    Some(match c.next()? {
        "PAUZA_POKRACUJ" => Prikaz::PauzaAleboPokracuj,
        "PAUZA" => Prikaz::Pauza,
        "POKRACUJ" => Prikaz::Pokracuj,
        "POSUN" => Prikaz::Posun(c.next()?.parse().ok()?),
        "STOP" => Prikaz::Stop,
        _ => return None,
    })
}

/// H27: meranie odozvy v správcovi systému – ako dlho stlačenie čakalo v jadre (čas udalosti vstupu, pri CEC čas
/// prijatia správy), kým ho KLÍČ prečítal a poslal Domovu. Riadok do záznamu pri každom 10. stlačení a pri pomalom
/// (> 150 ms, najviac raz za 10 s). Len časy.
#[derive(Debug, Default)]
pub struct MeranieVstupu {
    stlaceni: u64,
    posledny_pomaly: Option<std::time::Instant>,
}

impl MeranieVstupu {
    pub fn stlacenie(&mut self, zdroj: &str, ms: u64, teraz: std::time::Instant) -> Option<String> {
        self.stlaceni += 1;
        let pomaly = ms > 150
            && self.posledny_pomaly.is_none_or(|t| teraz.saturating_duration_since(t).as_secs() >= 10);
        if pomaly {
            self.posledny_pomaly = Some(teraz);
        }
        (pomaly || self.stlaceni.is_multiple_of(10))
            .then(|| format!("TV vstup ({zdroj}): stlačenie → správca systému {ms} ms (čakanie v jadre)"))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn cec_podla_normy() {
        assert_eq!(z_cec(0x00), Some(Tlacidlo::Ok));
        assert_eq!(z_cec(0x01), Some(Tlacidlo::Hore));
        assert_eq!(z_cec(0x04), Some(Tlacidlo::Vpravo));
        assert_eq!(z_cec(0x09), Some(Tlacidlo::Domov));
        assert_eq!(z_cec(0x0D), Some(Tlacidlo::Spat));
        assert_eq!(z_cec(0x25), Some(Tlacidlo::Cislo(5)));
        assert_eq!(z_cec(0x44), Some(Tlacidlo::Prehraj));
        assert_eq!(z_cec(0x46), Some(Tlacidlo::Pauza));
        assert_eq!(z_cec(0x61), Some(Tlacidlo::PrehrajPauza));
        assert_eq!(z_cec(0x49), Some(Tlacidlo::Dopredu));
        assert_eq!(z_cec(0x40), None, "Power – nie je tlačidlo ovládania");
    }

    #[test]
    fn meranie_vstupu_h27() {
        let t0 = std::time::Instant::now();
        let t = |ms: u64| t0 + std::time::Duration::from_millis(ms);
        let mut m = MeranieVstupu::default();
        assert_eq!(
            m.stlacenie("klávesnica", 400, t(0)).as_deref(),
            Some("TV vstup (klávesnica): stlačenie → správca systému 400 ms (čakanie v jadre)")
        );
        // pomalé do 10 s len raz
        assert_eq!(m.stlacenie("CEC", 300, t(2000)), None);
        let riadky: Vec<_> = (0..8).filter_map(|i| m.stlacenie("CEC", 5, t(3000 + i))).collect();
        assert_eq!(
            riadky,
            vec!["TV vstup (CEC): stlačenie → správca systému 5 ms (čakanie v jadre)".to_string()]
        );
        assert!(m.stlacenie("klávesnica", 200, t(10_500)).is_some());
    }

    #[test]
    fn klavesy_jadra() {
        assert_eq!(z_klavesu(103), Some(Tlacidlo::Hore));
        assert_eq!(z_klavesu(28), Some(Tlacidlo::Ok));
        assert_eq!(z_klavesu(0x160), Some(Tlacidlo::Ok));
        assert_eq!(z_klavesu(158), Some(Tlacidlo::Spat));
        assert_eq!(z_klavesu(164), Some(Tlacidlo::PrehrajPauza));
        assert_eq!(z_klavesu(2), Some(Tlacidlo::Cislo(1)));
        assert_eq!(z_klavesu(11), Some(Tlacidlo::Cislo(0)));
        assert_eq!(z_klavesu(0x203), Some(Tlacidlo::Cislo(3)));
        assert_eq!(z_klavesu(116), None, "KEY_POWER rieši KLÍČ sám");
    }

    #[test]
    fn prikazy_filmu_a_riadky() {
        assert_eq!(prikaz_filmu(Tlacidlo::Ok), Some(Prikaz::PauzaAleboPokracuj));
        assert_eq!(prikaz_filmu(Tlacidlo::Vlavo), Some(Prikaz::Posun(-KROK_POSUNU_NS)));
        assert_eq!(prikaz_filmu(Tlacidlo::Spat), Some(Prikaz::Stop));
        assert_eq!(prikaz_filmu(Tlacidlo::Cislo(1)), None);
        for p in [
            Prikaz::PauzaAleboPokracuj,
            Prikaz::Pauza,
            Prikaz::Pokracuj,
            Prikaz::Posun(-10_000_000_000),
            Prikaz::Posun(60_000_000_000),
            Prikaz::Stop,
        ] {
            assert_eq!(z_riadku(&riadok(p)), Some(p));
        }
        assert_eq!(z_riadku("POSUN x"), None);
        assert_eq!(z_riadku(""), None);
    }
}
