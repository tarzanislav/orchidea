//! A8 – diaľkový ovládač: tlačidlá z CEC (ovládač televízora cez HDMI) a z IR alebo klávesnice (vstupné zariadenia
//! jadra, kódy `KEY_*`) na jedno tlačidlo ORCHIDEE – pre domovskú obrazovku TV (Domov) aj pre prehrávač filmu.
//!
//! Zdroje kódov: HDMI 1.4b, CEC tabuľka 27 „User Control Codes“ (`<User Control Pressed>`), a čísla klávesov
//! jadra Linux (`include/uapi/linux/input-event-codes.h`). Diaľkové ovládače TV krabičiek (meson-ir, mapy rc-core)
//! posielajú kódy `KEY_*` cez vstupné zariadenie ako klávesnica.
//!
//! H41 (postreh vlastníka 6. 12. – dlhé zoznamy): Page Up / Page Down a CH+ / CH− = o stranu v zozname
//! ([`Tlacidlo::StranaHore`], [`Tlacidlo::StranaDole`]); Home / End = prvá / posledná položka
//! ([`Tlacidlo::Zaciatok`], [`Tlacidlo::Koniec`]). Domov z klávesnice je preto kláves Windows (a Home Page
//! multimediálnych klávesníc); na ovládači TV (CEC Root Menu) a IR (`KEY_HOMEPAGE`) ostáva.
//!
//! **H421 (posudok Fable 25. 12., bod 4 – rýchla zmena zvuku a titulkov):** KLÍČ pozná aj tlačidlá Titulky (CEC
//! Sub Picture 0x51, `KEY_SUBTITLE`), Info (Display Information 0x35, `KEY_INFO`), Predošlá stanica (Previous
//! Channel 0x32, `KEY_LAST`) a štyri farebné (CEC F1–F4 0x71–0x74: modrá, červená, zelená, žltá; IR `KEY_RED` …
//! `KEY_BLUE`). Predtým ich zahodil – vo filme ani pri živej stanici nerobili nič.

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
    /// o stranu vyššie / nižšie v zozname (Page Up / Page Down, CH+ / CH−); pri živej stanici IPTV ďalšia stanica
    StranaHore,
    StranaDole,
    /// prvá / posledná položka zoznamu (Home / End na klávesnici)
    Zaciatok,
    Koniec,
    /// H80: voľba zvuku (jazyka) – CEC „Sound Select“ 0x33 (HDMI 1.4b, tabuľka 27), `KEY_SOUND`, `KEY_LANGUAGE`;
    /// pri živej stanici IPTV ďalší jazyk zvuku; **H421:** vo filme ďalšia zvuková stopa (OSD ukáže okno Zvuk
    /// a titulky na chvíľu)
    Zvuk,
    /// **H421:** titulky – CEC „Sub Picture“ 0x51 (HDMI 1.4b, tabuľka 27), `KEY_SUBTITLE`; vo filme okno Zvuk a titulky
    /// so zameraním na titulky
    Titulky,
    /// **H421:** informácia – CEC „Display Information“ 0x35, `KEY_INFO`; vo filme panel OSD (názov, čas), pri živej
    /// stanici panel stanice
    Info,
    /// **H421:** predošlá stanica – CEC „Previous Channel“ 0x32, `KEY_LAST`; pri živej stanici IPTV posledná pozeraná
    /// stanica (prepínanie medzi dvoma)
    PredoslaStanica,
    /// **H421:** farebné tlačidlá ovládača TV – CEC F1 (modrá) 0x71, F2 (červená) 0x72, F3 (zelená) 0x73, F4 (žltá)
    /// 0x74; IR `KEY_RED`, `KEY_GREEN`, `KEY_YELLOW`, `KEY_BLUE`. Žltá = Zvuk a titulky (film), ďalší jazyk zvuku (živá
    /// stanica); červená, zelená a modrá zatiaľ nič (rozpoznané, pripravené na neskoršie priradenie).
    Farba(Farba),
}

/// **H421:** farebné tlačidlo ovládača (v poradí na ovládači: červená, zelená, žltá, modrá).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Farba {
    Cervena,
    Zelena,
    Zlta,
    Modra,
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
        0x30 => StranaHore,                  // Channel Up
        0x31 => StranaDole,                  // Channel Down
        0x32 => PredoslaStanica,             // Previous Channel (H421)
        0x33 => Zvuk,                        // Sound Select (H80)
        0x35 => Info,                        // Display Information (H421)
        0x51 => Titulky,                     // Sub Picture (H421)
        0x71 => Farba(self::Farba::Modra),   // F1 (Blue)
        0x72 => Farba(self::Farba::Cervena), // F2 (Red)
        0x73 => Farba(self::Farba::Zelena),  // F3 (Green)
        0x74 => Farba(self::Farba::Zlta),    // F4 (Yellow)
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
        103 => Hore,                   // KEY_UP
        108 => Dole,                   // KEY_DOWN
        105 => Vlavo,                  // KEY_LEFT
        106 => Vpravo,                 // KEY_RIGHT
        28 | 96 | 0x160 | 0x161 => Ok, // KEY_ENTER, KEY_KPENTER, KEY_OK, KEY_SELECT
        1 | 14 | 158 | 174 => Spat,    // KEY_ESC, KEY_BACKSPACE, KEY_BACK, KEY_EXIT
        125 | 126 | 172 => Domov,      // KEY_LEFTMETA, KEY_RIGHTMETA (Windows), KEY_HOMEPAGE
        104 | 0x192 => StranaHore,     // KEY_PAGEUP, KEY_CHANNELUP
        109 | 0x193 => StranaDole,     // KEY_PAGEDOWN, KEY_CHANNELDOWN
        102 => Zaciatok,               // KEY_HOME
        107 => Koniec,                 // KEY_END
        // KEY_MENU, KEY_COMPOSE, KEY_OPTION, KEY_EPG, KEY_CONTEXT_MENU – ☰ ovládača X96 nerobil nič (vlastník 10. 12.
        // 17:38): 0x16D je KEY_EPG, nie KEY_CONTEXT_MENU (0x1B6)
        139 | 127 | 0x165 | 0x16D | 0x1B6 => Ponuka,
        207 | 200 => Prehraj,                        // KEY_PLAY, KEY_PLAYCD
        119 | 201 => Pauza,                          // KEY_PAUSE, KEY_PAUSECD
        164 | 57 => PrehrajPauza,                    // KEY_PLAYPAUSE, KEY_SPACE
        128 | 166 => Stop,                           // KEY_STOP, KEY_STOPCD
        208 => Dopredu,                              // KEY_FASTFORWARD
        168 => Dozadu,                               // KEY_REWIND
        163 | 0x197 => Dalsi,                        // KEY_NEXTSONG, KEY_NEXT (⏭ ovládača X96 – H70)
        165 | 0x19C => Predosly,                     // KEY_PREVIOUSSONG, KEY_PREVIOUS (⏮ ovládača X96 – H70)
        115 => HlasitostHore,                        // KEY_VOLUMEUP
        114 => HlasitostDole,                        // KEY_VOLUMEDOWN
        113 => Ticho,                                // KEY_MUTE
        213 | 0x170 => Zvuk, // KEY_SOUND (CEC Sound Select v jadre), KEY_LANGUAGE (H80)
        0x172 => Titulky,    // KEY_SUBTITLE (H421)
        0x166 => Info,       // KEY_INFO (H421)
        0x195 => PredoslaStanica, // KEY_LAST (H421)
        0x18E => Farba(self::Farba::Cervena), // KEY_RED (H421)
        0x18F => Farba(self::Farba::Zelena), // KEY_GREEN
        0x190 => Farba(self::Farba::Zlta), // KEY_YELLOW
        0x191 => Farba(self::Farba::Modra), // KEY_BLUE
        11 | 0x200 => Cislo(0), // KEY_0, KEY_NUMERIC_0
        2..=10 => Cislo((kod - 1) as u8), // KEY_1 … KEY_9
        0x201..=0x209 => Cislo((kod - 0x200) as u8), // KEY_NUMERIC_1 … 9
        _ => return None,
    })
}

/// H35 (6. 12. 2026): kláves jadra, ktorého opakovanie pri podržaní (autorepeat jadra, `EV_KEY` s hodnotou 2) ide
/// ďalej ako ďalšie stlačenie – len pohyb v zozname: šípky, Page Up/Down, CH+/CH−. OK, Späť (aj Backspace – mimo
/// písania je to Späť), Domov (kláves Windows, Home Page), Home a End (prvá / posledná položka – H41), Ponuka,
/// Prehrať/Pauza a číslice sa neopakujú – opakovanie by tam robilo škody (napr. Späť 3× = tri obrazovky späť).
pub fn opakuje_sa_klaves(kod: u16) -> bool {
    // KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_PAGEUP, KEY_PAGEDOWN, KEY_CHANNELUP, KEY_CHANNELDOWN
    matches!(kod, 103 | 108 | 105 | 106 | 104 | 109 | 0x192 | 0x193)
}

/// **H119 (vlastník 8. 12. 20:35 na 02: „ak stlačím a držím, nepresúva sa súvisle“):** kláves jadra, ktorého
/// opakovanie pri podržaní ide **aj počas filmu** – len ◀ ▶ (`KEY_LEFT`, `KEY_RIGHT`): pretáčanie. Zberač
/// pretáčania (`crate::pretacanie`) z opakovaní urobí súvislé kroky so zrýchľovaním (10 s, 30 s, 1 min …) a posun
/// až po pustení. Predtým KLÍČ počas filmu opakovanie zahodil (H35: „posun o 10 s pri 15 Hz“) – držanie bolo jedno
/// stlačenie. ▲ ▼ (v OSD pohyb medzi radmi) a ostatné klávesy počas filmu opakovanie nedostanú.
pub fn opakuje_sa_vo_filme(kod: u16) -> bool {
    matches!(kod, 105 | 106)
}

/// **H119:** podržaná ◀ ▶ počas filmu ide ďalej ako ⏪ ⏩ (`KEY_REWIND` 168, `KEY_FASTFORWARD` 208): prehrávač
/// filmu (S3, súbor, VOD) z nich pretáča rovnako ako zo šípok, ale živá stanica IPTV ich ignoruje – podržaná šípka
/// tam nie je ďalší a ďalší jazyk zvuku (◀ ▶ = jazyk, každé prepnutie reštartuje zvuk; bod 27 skúšky 8. 12.).
pub fn pretacanie_drzanim(kod: u16) -> Option<u16> {
    match kod {
        105 => Some(168),
        106 => Some(208),
        _ => None,
    }
}

/// **H119:** ako [`pretacanie_drzanim`] pre ovládač TV – opakované `<User Control Pressed>` Left / Right (0x03,
/// 0x04) počas filmu = Rewind / Fast forward (0x48, 0x49; HDMI 1.4b CEC, tabuľka 27).
pub fn pretacanie_drzanim_cec(kod: u8) -> Option<u8> {
    match kod {
        0x03 => Some(0x48),
        0x04 => Some(0x49),
        _ => None,
    }
}

/// **H119:** najkratšia medzera medzi dvoma preposlanými opakovaniami ◀ ▶ počas filmu – každé je krok pretáčania
/// (zberač `crate::pretacanie` krok zväčšuje 10 s → 30 s → 1 min → 2 min → 5 min). 200 ms = 5 krokov za sekundu
/// z ovládača IR (rc-core opakuje po 125 ms) aj z klávesnice (33 ms) – rovnako rýchlo ako ovládač TV cez CEC
/// (televízor opakuje `<User Control Pressed>` po 200–450 ms); 2 s držania ≈ 10 krokov (≈ 3 min filmu).
pub const MEDZERA_OPAKOVANIA_FILMU: std::time::Duration = std::time::Duration::from_millis(200);

/// H35: tlačidlo CEC, ktorého opakované `<User Control Pressed>` (televízor ho pri podržaní posiela znova) ide do
/// Domova a prehrávača ako ďalšie stlačenie – šípky a Channel Up/Down (HDMI 1.4b CEC, tabuľka 27).
pub fn opakuje_sa_cec(kod: u8) -> bool {
    matches!(kod, 0x01..=0x04 | 0x30 | 0x31)
}

/// **H126 (A, H120 [H, kód]):** opakované `<User Control Pressed>` z ovládača TV (bez `<User Control Released>` do
/// 0,8 s – `cec::Udalost::Opakovanie`) → kód CEC pre film a Domov, alebo `None` (zahodiť). Počas filmu podržaná
/// ◀ ▶ = ⏪ ⏩ ([`pretacanie_drzanim_cec`]); **číslice 0x20–0x29 sú vždy nové stlačenie** – televízor, ktorý
/// `Released` neposiela, má tú istú číslicu stlačenú dvakrát rýchlo za sebou („11“, „22“ pri voľbe čísla stanice)
/// za podržanie a druhá by sa stratila (podržaná číslica sa pri voľbe čísla neopakuje – nič neškodí); šípky
/// a CH± ako ďalšie stlačenie ([`opakuje_sa_cec`]); ostatné (OK, Späť, Domov …) nič.
pub fn opakovanie_cec(kod: u8, vo_filme: bool) -> Option<u8> {
    if vo_filme && let Some(p) = pretacanie_drzanim_cec(kod) {
        return Some(p);
    }
    (matches!(kod, 0x20..=0x29) || opakuje_sa_cec(kod)).then_some(kod)
}

/// H35: najkratšia medzera medzi dvoma preposlanými opakovaniami klávesu. Jadro opakuje klávesnicu USB predvolene po
/// 250 ms každých 33 ms (30 Hz – `REP_DELAY`, `REP_PERIOD` vstupného jadra), diaľkový ovládač IR (rc-core) po
/// 125 ms; Domov kreslí okolo 40 ms – pri 30 Hz by sa klávesy hromadili a zoznam by po pustení ešte bežal.
/// Pri 60 ms prejde z klávesnice každé druhé opakovanie (≈ 15 Hz).
pub const MEDZERA_OPAKOVANIA: std::time::Duration = std::time::Duration::from_millis(60);

/// H35: ktoré opakovania klávesov (evdev hodnota 2) poslať ďalej – len navigačné klávesy a najviac jedno za
/// [`MEDZERA_OPAKOVANIA`]. Bez vlastného časovača: opakovanie robí jadro, KLÍČ ho len preberie alebo zahodí.
#[derive(Debug, Default)]
pub struct OpakovanieKlavesov {
    /// posledný preposlaný kláves (stlačenie alebo opakovanie) a kedy
    posledny: Option<(u16, std::time::Instant)>,
    /// H70: kláves, ktorého stlačenie jadro zlúčilo s držaním (prijímač IR, NEC), a do kedy jeho opakovanie nejde
    /// ďalej
    zlucene: Option<(u16, std::time::Instant)>,
}

/// H70: po zlúčenom stlačení ([`OpakovanieKlavesov::zlucene`]) sa opakovanie toho klávesu takto dlho nepustí – jadro
/// ho po zlúčení drží dlhšie a opakovanie pri držaní (rc-core po 500 ms od prvého stlačenia) by bolo druhým krokom
/// toho istého stlačenia.
pub const BEZ_OPAKOVANIA_PO_ZLUCENI: std::time::Duration = std::time::Duration::from_millis(450);

impl OpakovanieKlavesov {
    /// Stlačenie klávesu (hodnota 1) – ide ďalej vždy; opakovania sa merajú od neho.
    pub fn stlacenie(&mut self, kod: u16, teraz: std::time::Instant) {
        self.posledny = Some((kod, teraz));
    }

    /// H70: stlačenie z prijímača IR, ktoré jadro zlúčilo s držaním (`sys::StavIr`) – ide ďalej ako stlačenie;
    /// opakovanie toho klávesu [`BEZ_OPAKOVANIA_PO_ZLUCENI`] nie.
    pub fn zlucene(&mut self, kod: u16, teraz: std::time::Instant) {
        self.posledny = Some((kod, teraz));
        self.zlucene = Some((kod, teraz + BEZ_OPAKOVANIA_PO_ZLUCENI));
    }

    /// Opakovanie klávesu (hodnota 2): `true` = poslať ako ďalšie stlačenie.
    pub fn opakovanie(&mut self, kod: u16, teraz: std::time::Instant) -> bool {
        opakuje_sa_klaves(kod) && self.pusti(kod, teraz, MEDZERA_OPAKOVANIA)
    }

    /// **H119:** opakovanie klávesu počas filmu – ďalej len ◀ ▶ ([`opakuje_sa_vo_filme`]) a najviac raz za
    /// [`MEDZERA_OPAKOVANIA_FILMU`] (súvislé pretáčanie rovnakou rýchlosťou z IR, klávesnice aj CEC).
    pub fn opakovanie_vo_filme(&mut self, kod: u16, teraz: std::time::Instant) -> bool {
        opakuje_sa_vo_filme(kod) && self.pusti(kod, teraz, MEDZERA_OPAKOVANIA_FILMU)
    }

    /// Opakovanie `kod` ide ďalej: nie hneď po zlúčenom stlačení (H70) a nie skôr ako `medzera` po poslednom.
    fn pusti(&mut self, kod: u16, teraz: std::time::Instant, medzera: std::time::Duration) -> bool {
        if self.zlucene.is_some_and(|(k, do_)| k == kod && teraz < do_) {
            return false;
        }
        if self.posledny.is_some_and(|(k, t)| k == kod && teraz.saturating_duration_since(t) < medzera) {
            return false;
        }
        self.posledny = Some((kod, teraz));
        true
    }
}

/// Príkaz pre prehrávač filmu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prikaz {
    PauzaAleboPokracuj,
    Pauza,
    Pokracuj,
    /// Posun o `ns` (záporné = dozadu) – pretáčanie (zberač [`crate::pretacanie`]: krok najmenej 10 s, po pokoji).
    Posun(i64),
    /// H105: posun na čas `ns` v osi kontajnera – presný cieľ z OSD (kapitola, „Preskočiť“), hneď a mimo zberača
    /// pretáčania.
    PosunNa(i64),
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
        Prikaz::PosunNa(ns) => format!("POSUN_NA {ns}"),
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
        "POSUN_NA" => Prikaz::PosunNa(c.next()?.parse().ok()?),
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
    /// Vlastník 10. 12. 17:38: ☰ na ovládači X96 nerobil nič – Ponuka (Obľúbené na karte S3) z KEY_CONTEXT_MENU aj
    /// ďalších klávesov ponuky; Domov ostáva na KEY_HOMEPAGE.
    #[test]
    fn ponuka_z_klavesov_ponuky_ovladacov() {
        for kod in [139u16, 127, 0x165, 0x16D, 0x1B6] {
            assert_eq!(z_klavesu(kod), Some(Tlacidlo::Ponuka), "kód {kod:#x}");
        }
        assert_eq!(z_klavesu(172), Some(Tlacidlo::Domov));
    }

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
        // H80: Sound Select (výber zvuku); 0x4C je Backward, nie zvuk
        assert_eq!(z_cec(0x33), Some(Tlacidlo::Zvuk));
        assert_eq!(z_cec(0x4C), Some(Tlacidlo::Predosly));
    }

    /// **H421:** Titulky, Info, Predošlá stanica a farebné tlačidlá z ovládača TV (CEC, HDMI 1.4b tabuľka 27: Sub
    /// Picture 0x51, Display Information 0x35, Previous Channel 0x32, F1–F4 0x71–0x74 = modrá, červená, zelená,
    /// žltá) aj z IR (`KEY_SUBTITLE`, `KEY_INFO`, `KEY_LAST`, `KEY_RED` … `KEY_BLUE`); vo filme nie sú príkazom
    /// prehrávača (idú do OSD), neopakujú sa pri podržaní.
    #[test]
    fn h421_titulky_info_predosla_farby() {
        use Farba::*;
        for (cec, ir, t) in [
            (0x51u8, 0x172u16, Tlacidlo::Titulky),
            (0x35, 0x166, Tlacidlo::Info),
            (0x32, 0x195, Tlacidlo::PredoslaStanica),
            (0x72, 0x18E, Tlacidlo::Farba(Cervena)),
            (0x73, 0x18F, Tlacidlo::Farba(Zelena)),
            (0x74, 0x190, Tlacidlo::Farba(Zlta)),
            (0x71, 0x191, Tlacidlo::Farba(Modra)),
        ] {
            assert_eq!(z_cec(cec), Some(t), "CEC {cec:#x}");
            assert_eq!(z_klavesu(ir), Some(t), "kláves {ir:#x}");
            assert_eq!(prikaz_filmu(t), None, "{t:?}");
            assert!(!opakuje_sa_klaves(ir) && !opakuje_sa_cec(cec));
        }
        assert_eq!(z_cec(0x75), None, "F5 nie");
        assert_eq!(z_cec(0x34), None, "Input Select nie");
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
        assert_eq!(z_klavesu(213), Some(Tlacidlo::Zvuk), "KEY_SOUND (H80)");
        assert_eq!(z_klavesu(0x170), Some(Tlacidlo::Zvuk), "KEY_LANGUAGE (H80)");
        assert_eq!(z_klavesu(0x188), None, "KEY_AUDIO je prehliadač hudby (AL Audio Browser), nie jazyk");
        assert_eq!(z_klavesu(116), None, "KEY_POWER rieši KLÍČ sám");
        // H41: Home / End = prvá / posledná položka, Page Up/Down a CH± = strana, Domov = Windows a Home Page
        assert_eq!(z_klavesu(102), Some(Tlacidlo::Zaciatok));
        assert_eq!(z_klavesu(107), Some(Tlacidlo::Koniec));
        assert_eq!(z_klavesu(104), Some(Tlacidlo::StranaHore));
        assert_eq!(z_klavesu(109), Some(Tlacidlo::StranaDole));
        assert_eq!(z_klavesu(0x192), Some(Tlacidlo::StranaHore));
        assert_eq!(z_klavesu(0x193), Some(Tlacidlo::StranaDole));
        assert_eq!(z_klavesu(125), Some(Tlacidlo::Domov));
        assert_eq!(z_klavesu(126), Some(Tlacidlo::Domov));
        assert_eq!(z_klavesu(172), Some(Tlacidlo::Domov));
        // H70: ⏭ ⏮ ovládača X96 (rc-x96max: KEY_NEXT, KEY_PREVIOUS) – ďalšia / predošlá (stanica IPTV)
        assert_eq!(z_klavesu(0x197), Some(Tlacidlo::Dalsi));
        assert_eq!(z_klavesu(0x19C), Some(Tlacidlo::Predosly));
        assert_eq!(z_cec(0x30), Some(Tlacidlo::StranaHore));
        assert_eq!(z_cec(0x31), Some(Tlacidlo::StranaDole));
    }

    #[test]
    fn opakovanie_len_navigacnych_klavesov_h35() {
        // šípky, Page Up/Down, CH± áno
        for k in [103, 108, 105, 106, 104, 109, 0x192, 0x193] {
            assert!(opakuje_sa_klaves(k), "kláves {k}");
        }
        // Enter, OK, Esc, Backspace, KEY_BACK, Home, End, Windows, KEY_HOMEPAGE, Menu, Play/Pause, medzerník,
        // číslica, Power – nie
        for k in [28, 96, 0x160, 1, 14, 158, 102, 107, 125, 172, 139, 164, 57, 2, 116] {
            assert!(!opakuje_sa_klaves(k), "kláves {k}");
        }
        // CEC: šípky a Channel Up/Down áno; OK, Späť (Exit), Root Menu (Domov), Play, Pause – nie
        for k in [0x01, 0x02, 0x03, 0x04, 0x30, 0x31] {
            assert!(opakuje_sa_cec(k), "CEC {k:#x}");
        }
        for k in [0x00, 0x0D, 0x09, 0x0A, 0x44, 0x46, 0x2B] {
            assert!(!opakuje_sa_cec(k), "CEC {k:#x}");
        }
    }

    #[test]
    fn opakovanie_klavesov_bez_hromadenia_h35() {
        let t0 = std::time::Instant::now();
        let t = |ms: u64| t0 + std::time::Duration::from_millis(ms);
        let mut o = OpakovanieKlavesov::default();
        // šípka dole podržaná: stlačenie, po 250 ms opakovania každých 33 ms (klávesnica USB)
        o.stlacenie(108, t(0));
        let preslo: Vec<u64> = (0..10).map(|i| 250 + 33 * i).filter(|&ms| o.opakovanie(108, t(ms))).collect();
        assert_eq!(preslo, vec![250, 316, 382, 448, 514], "každé druhé – ≈ 15 Hz");
        // viac opakovaní v jednej dávke (rovnaký čas prečítania) – len jedno
        assert!(o.opakovanie(108, t(1000)));
        assert!(!o.opakovanie(108, t(1000)));
        // IR (rc-core) po 125 ms – prejde každé
        assert!(o.opakovanie(108, t(1125)));
        assert!(o.opakovanie(108, t(1250)));
        // iný kláves hneď po stlačení – nové stlačenie, opakovanie meria od neho
        o.stlacenie(103, t(1260));
        assert!(!o.opakovanie(103, t(1290)));
        assert!(o.opakovanie(103, t(1510)));
        // OK, Späť, Domov, Backspace sa pri podržaní neopakujú
        for k in [28, 1, 14, 158, 102, 172, 0x160] {
            o.stlacenie(k, t(2000));
            assert!(!o.opakovanie(k, t(2300)), "kláves {k}");
        }
        // H70: po zlúčenom stlačení (IR, NEC) opakovanie toho klávesu 450 ms nie – jadro ho drží dlhšie a opakovanie
        // (rc-core po 500 ms od prvého stlačenia) by bolo druhým krokom; iný kláves áno, potom zasa áno
        o.stlacenie(108, t(3000));
        o.zlucene(108, t(3300));
        assert!(!o.opakovanie(108, t(3567)), "opakovanie jadra po zlúčení");
        assert!(!o.opakovanie(108, t(3692)));
        assert!(o.opakovanie(103, t(3700)));
        assert!(o.opakovanie(108, t(3817)), "skutočné držanie pokračuje");
    }

    /// H119: počas filmu sa pri podržaní opakujú len ◀ ▶ (pretáčanie), nie ▲ ▼, OK, Späť.
    #[test]
    fn h119_opakovanie_vo_filme_len_pretacanie() {
        assert!(opakuje_sa_vo_filme(105) && opakuje_sa_vo_filme(106));
        for k in [103, 108, 28, 0x160, 158, 172, 104, 109, 164] {
            assert!(!opakuje_sa_vo_filme(k), "kláves {k}");
        }
        // každý kláves opakovaný vo filme sa opakuje aj v zoznamoch Domova (H35)
        assert!((0..0x300).filter(|&k| opakuje_sa_vo_filme(k)).all(opakuje_sa_klaves));
    }

    /// H119: držanie ▶ 2 s počas filmu – IR (rc-core: stlačenie, opakovanie po 500 ms každých 125 ms) aj klávesnica
    /// (po 250 ms každých 33 ms) dajú súvislé kroky najviac raz za 200 ms; ▼ sa vo filme neopakuje; po zlúčenom
    /// stlačení IR (H70) opakovanie chvíľu nie.
    #[test]
    fn h119_drzanie_vo_filme_po_200_ms() {
        let t0 = std::time::Instant::now();
        let t = |ms: u64| t0 + std::time::Duration::from_millis(ms);
        for (oneskorenie, perioda) in [(500u64, 125u64), (250, 33)] {
            let mut o = OpakovanieKlavesov::default();
            o.stlacenie(106, t(0));
            let mut kroky = vec![0u64];
            let mut ms = oneskorenie;
            while ms <= 2000 {
                if o.opakovanie_vo_filme(106, t(ms)) {
                    kroky.push(ms);
                }
                assert!(!o.opakovanie_vo_filme(108, t(ms)), "▼ vo filme nie");
                ms += perioda;
            }
            assert!(kroky.len() >= 7, "súvislé kroky ({oneskorenie}/{perioda}): {kroky:?}");
            assert!(kroky.windows(2).all(|w| w[1] - w[0] >= 200), "najviac raz za 200 ms: {kroky:?}");
        }
        let mut o = OpakovanieKlavesov::default();
        o.zlucene(105, t(0));
        assert!(!o.opakovanie_vo_filme(105, t(300)), "po zlúčenom stlačení nie hneď");
        assert!(o.opakovanie_vo_filme(105, t(460)));
        // podržaná ◀ ▶ = ⏪ ⏩ (film pretáča, živá stanica IPTV nie je ďalší jazyk zvuku)
        assert_eq!(z_klavesu(pretacanie_drzanim(106).unwrap()), Some(Tlacidlo::Dopredu));
        assert_eq!(z_klavesu(pretacanie_drzanim(105).unwrap()), Some(Tlacidlo::Dozadu));
        assert_eq!(z_cec(pretacanie_drzanim_cec(0x04).unwrap()), Some(Tlacidlo::Dopredu));
        assert_eq!(z_cec(pretacanie_drzanim_cec(0x03).unwrap()), Some(Tlacidlo::Dozadu));
        assert_eq!((pretacanie_drzanim(108), pretacanie_drzanim_cec(0x02)), (None, None));
    }

    /// **H126 (A, H120):** opakované `<User Control Pressed>` z ovládača TV – tá istá číslica dvakrát do 0,8 s bez
    /// `Released` („11“, „22“) ide Domovu ako nové stlačenie (predtým sa zahodila – druhá číslica čísla stanice
    /// chýbala); šípky, CH± a pretáčanie počas filmu ako doteraz; OK, Späť, Domov sa neopakujú.
    #[test]
    fn h126_opakovanie_cec_cislice() {
        for k in 0x20..=0x29u8 {
            assert_eq!(opakovanie_cec(k, false), Some(k), "číslica {k:#x}");
            assert_eq!(opakovanie_cec(k, true), Some(k), "číslica {k:#x} počas filmu");
            assert!(matches!(z_cec(k), Some(Tlacidlo::Cislo(_))));
        }
        assert_eq!(opakovanie_cec(0x03, true), Some(0x48), "podržaná ◀ počas filmu = ⏪");
        assert_eq!(opakovanie_cec(0x03, false), Some(0x03), "podržaná ◀ v Domove = ďalšia ◀");
        assert_eq!(opakovanie_cec(0x30, true), Some(0x30), "CH+");
        for k in [0x00, 0x0D, 0x09, 0x44, 0x2B, 0x2A] {
            assert_eq!(opakovanie_cec(k, false), None, "{k:#x} sa neopakuje");
        }
        assert_eq!(prikaz_filmu(Tlacidlo::Dopredu), prikaz_filmu(Tlacidlo::Vpravo));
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
            Prikaz::PosunNa(5_400_000_000_000),
            Prikaz::Stop,
        ] {
            assert_eq!(z_riadku(&riadok(p)), Some(p));
        }
        assert_eq!(z_riadku("POSUN x"), None);
        assert_eq!(z_riadku("POSUN_NA"), None);
        assert_eq!(z_riadku(""), None);
    }
}
