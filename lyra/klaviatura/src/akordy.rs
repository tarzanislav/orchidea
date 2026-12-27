//! **Akordové značky** zo zápisu ABC (`"G"`, `"Dm"`, `"A7"`, `"F#m"`, `"C/E"` …) → koreň, druh a basový tón; pre
//! režim **Sprievod** ([`crate::sprievod`]) a pomôcku „akordy“ v profile SŠ.
//!
//! Mená tónov podľa ABC 2.1 (anglické: `B` = h, `Bb` = b); navyše `H` = h, ako píšu učitelia v SR a ČR.
//! Druhy: durový a molový kvintakord, dominantný, veľký a molový septakord, zmenšený, zväčšený, sus4, sus2.
//! Iné prípony (`6`, `9`, `add9` …) sa pri sprievode zjednodušia na kvintakord – značka sa prečíta, nič nespadne.

/// Druh akordu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DruhAkordu {
    Dur,
    Mol,
    /// dominantný septakord (`7`)
    Septakord,
    /// veľký septakord (`maj7`)
    VelkySeptakord,
    /// molový septakord (`m7`)
    MolovySeptakord,
    Zmenseny,
    Zvacseny,
    Sus4,
    Sus2,
}

impl DruhAkordu {
    /// Intervaly od koreňa v poltónoch.
    pub fn intervaly(self) -> &'static [u8] {
        match self {
            DruhAkordu::Dur => &[0, 4, 7],
            DruhAkordu::Mol => &[0, 3, 7],
            DruhAkordu::Septakord => &[0, 4, 7, 10],
            DruhAkordu::VelkySeptakord => &[0, 4, 7, 11],
            DruhAkordu::MolovySeptakord => &[0, 3, 7, 10],
            DruhAkordu::Zmenseny => &[0, 3, 6],
            DruhAkordu::Zvacseny => &[0, 4, 8],
            DruhAkordu::Sus4 => &[0, 5, 7],
            DruhAkordu::Sus2 => &[0, 2, 7],
        }
    }
}

/// Akord: koreň a bas ako trieda výšky (0 = c … 11 = h).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Akord {
    pub koren: u8,
    pub druh: DruhAkordu,
    pub bas: u8,
}

impl Akord {
    /// Triedy výšky tónov akordu (0–11).
    pub fn tony(&self) -> Vec<u8> {
        self.druh.intervaly().iter().map(|i| (self.koren + i) % 12).collect()
    }
}

/// Meno tónu → trieda výšky a zvyšok textu.
fn ton(t: &str) -> Option<(u8, &str)> {
    let mut z = t.chars();
    let zaklad: i32 = match z.next()? {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' | 'H' => 11,
        _ => return None,
    };
    let zvysok = z.as_str();
    let (posun, zvysok) = if let Some(r) = zvysok.strip_prefix('#') {
        (1, r)
    } else if let Some(r) = zvysok.strip_prefix('b') {
        (-1, r)
    } else {
        (0, zvysok)
    };
    Some(((zaklad + posun).rem_euclid(12) as u8, zvysok))
}

/// Prečíta akordovú značku; `None` = nie je akord (napr. text „Fine“, „N.C.“).
pub fn citaj_akord(t: &str) -> Option<Akord> {
    let t = t.trim();
    let (hlava, bas) = match t.split_once('/') {
        Some((h, b)) => (h, Some(ton(b.trim())?.0)),
        None => (t, None),
    };
    let (koren, pripona) = ton(hlava)?;
    let druh = if pripona.starts_with("maj7") || pripona.starts_with("M7") || pripona.starts_with('Δ') {
        DruhAkordu::VelkySeptakord
    } else if pripona.starts_with("m7") || pripona.starts_with("mi7") || pripona.starts_with("min7") {
        DruhAkordu::MolovySeptakord
    } else if pripona.starts_with("dim") || pripona.starts_with('°') {
        DruhAkordu::Zmenseny
    } else if pripona.starts_with("aug") || pripona.starts_with('+') {
        DruhAkordu::Zvacseny
    } else if pripona.starts_with("sus2") {
        DruhAkordu::Sus2
    } else if pripona.starts_with("sus") {
        DruhAkordu::Sus4
    } else if pripona.starts_with('m') && !pripona.starts_with("maj") {
        DruhAkordu::Mol
    } else if pripona.starts_with('7') {
        DruhAkordu::Septakord
    } else if pripona.is_empty() || pripona.starts_with(['6', '9', 'a', 'M']) {
        DruhAkordu::Dur
    } else {
        return None;
    };
    Some(Akord { koren, druh, bas: bas.unwrap_or(koren) })
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn znacky_akordov() {
        let a = |t: &str| citaj_akord(t).map(|a| (a.koren, a.druh, a.bas));
        assert_eq!(a("G"), Some((7, DruhAkordu::Dur, 7)));
        assert_eq!(a("Dm"), Some((2, DruhAkordu::Mol, 2)));
        assert_eq!(a("A7"), Some((9, DruhAkordu::Septakord, 9)));
        assert_eq!(a("F#m"), Some((6, DruhAkordu::Mol, 6)));
        assert_eq!(a("Bb"), Some((10, DruhAkordu::Dur, 10)));
        assert_eq!(a("Bm"), Some((11, DruhAkordu::Mol, 11)), "ABC: B = h");
        assert_eq!(a("H7"), Some((11, DruhAkordu::Septakord, 11)));
        assert_eq!(a("Cmaj7"), Some((0, DruhAkordu::VelkySeptakord, 0)));
        assert_eq!(a("Em7"), Some((4, DruhAkordu::MolovySeptakord, 4)));
        assert_eq!(a("Bdim"), Some((11, DruhAkordu::Zmenseny, 11)));
        assert_eq!(a("Dsus4"), Some((2, DruhAkordu::Sus4, 2)));
        assert_eq!(a("C/E"), Some((0, DruhAkordu::Dur, 4)));
        assert_eq!(a("C6"), Some((0, DruhAkordu::Dur, 0)));
        assert_eq!(a("Fine"), None);
        assert_eq!(a("N.C."), None);
        assert_eq!(citaj_akord("D7").unwrap().tony(), [2, 6, 9, 0]);
    }
}
