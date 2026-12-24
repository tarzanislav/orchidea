//! Mŕtve klávesy (diakritické znamienka): kláves nič nenapíše, len si zapamätá znamienko a to sa spojí
//! s nasledujúcim písmenom (ˇ + c = č). Spojenia podľa Unicode (predzložené znaky latinky) – vlastná tabuľka
//! len pre písmená, ktoré sa v strednej Európe bežne píšu.

/// Diakritické znamienko mŕtveho klávesu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mrtvy {
    /// mäkčeň (háček) ˇ – č ď ě ľ ň ř š ť ž
    Makcen,
    /// dĺžeň (čárka) ´ – á é í ó ú ý ĺ ŕ
    Dlzen,
    /// dve bodky (prehláska, přehláska) ¨ – ä ë ö ü
    DveBodky,
    /// vokáň (vokáň, stříška) ^ – ô â ê î û
    Vokan,
    /// krúžok (kroužek) ° – ů å
    Kruzok,
    /// oblúčik (breve) ˘ – ă ğ ŭ
    Obluk,
    /// chvostík (ogonek) ˛ – ą ę į ų
    Chvostik,
    /// bodka nad písmenom ˙ – ż ė ċ ġ
    Bodka,
    /// dvojitý dĺžeň ˝ – ő ű
    DvojityDlzen,
    /// cédila (sedla) ¸ – ç ş ţ ģ ķ ļ ņ ŗ
    Cedila,
}

/// (malé písmeno, výsledok) pre každé znamienko; veľké písmená sa odvodia zo zmeny veľkosti.
fn spojenia(m: Mrtvy) -> &'static [(char, char)] {
    match m {
        Mrtvy::Makcen => &[
            ('c', 'č'),
            ('d', 'ď'),
            ('e', 'ě'),
            ('l', 'ľ'),
            ('n', 'ň'),
            ('r', 'ř'),
            ('s', 'š'),
            ('t', 'ť'),
            ('z', 'ž'),
        ],
        Mrtvy::Dlzen => &[
            ('a', 'á'),
            ('e', 'é'),
            ('i', 'í'),
            ('o', 'ó'),
            ('u', 'ú'),
            ('y', 'ý'),
            ('l', 'ĺ'),
            ('r', 'ŕ'),
            ('c', 'ć'),
            ('n', 'ń'),
            ('s', 'ś'),
            ('z', 'ź'),
        ],
        Mrtvy::DveBodky => &[('a', 'ä'), ('e', 'ë'), ('i', 'ï'), ('o', 'ö'), ('u', 'ü'), ('y', 'ÿ')],
        Mrtvy::Vokan => &[('a', 'â'), ('e', 'ê'), ('i', 'î'), ('o', 'ô'), ('u', 'û')],
        Mrtvy::Kruzok => &[('u', 'ů'), ('a', 'å')],
        Mrtvy::Obluk => &[('a', 'ă'), ('g', 'ğ'), ('u', 'ŭ')],
        Mrtvy::Chvostik => &[('a', 'ą'), ('e', 'ę'), ('i', 'į'), ('u', 'ų')],
        Mrtvy::Bodka => &[('z', 'ż'), ('e', 'ė'), ('c', 'ċ'), ('g', 'ġ')],
        Mrtvy::DvojityDlzen => &[('o', 'ő'), ('u', 'ű')],
        Mrtvy::Cedila => {
            &[('c', 'ç'), ('s', 'ş'), ('t', 'ţ'), ('g', 'ģ'), ('k', 'ķ'), ('l', 'ļ'), ('n', 'ņ'), ('r', 'ŗ')]
        }
    }
}

/// Jeden znak veľkého písmena (všetky písmená tejto vrstvy majú jednoznakový tvar; inak ostane pôvodný).
pub(crate) fn velke(c: char) -> char {
    let mut v = c.to_uppercase();
    match (v.next(), v.next()) {
        (Some(z), None) => z,
        _ => c,
    }
}

fn male(c: char) -> char {
    let mut v = c.to_lowercase();
    match (v.next(), v.next()) {
        (Some(z), None) => z,
        _ => c,
    }
}

impl Mrtvy {
    /// Všetky znamienka.
    pub const VSETKY: [Mrtvy; 10] = [
        Mrtvy::Makcen,
        Mrtvy::Dlzen,
        Mrtvy::DveBodky,
        Mrtvy::Vokan,
        Mrtvy::Kruzok,
        Mrtvy::Obluk,
        Mrtvy::Chvostik,
        Mrtvy::Bodka,
        Mrtvy::DvojityDlzen,
        Mrtvy::Cedila,
    ];

    /// Samostatné znamienko (napíše sa po medzere alebo pri písmene, s ktorým sa nespojí).
    pub fn znak(self) -> char {
        match self {
            Mrtvy::Makcen => 'ˇ',
            Mrtvy::Dlzen => '´',
            Mrtvy::DveBodky => '¨',
            Mrtvy::Vokan => '^',
            Mrtvy::Kruzok => '°',
            Mrtvy::Obluk => '˘',
            Mrtvy::Chvostik => '˛',
            Mrtvy::Bodka => '˙',
            Mrtvy::DvojityDlzen => '˝',
            Mrtvy::Cedila => '¸',
        }
    }

    /// Písmená, s ktorými sa znamienko spája (malé), v poradí tabuľky – pre skúšky a nápovedu.
    pub fn pismena(self) -> impl Iterator<Item = char> {
        spojenia(self).iter().map(|&(p, _)| p)
    }

    /// Znamienko + písmeno → zložený znak (`ˇ` + `C` = `Č`); `None`, ak sa nespájajú.
    pub fn zloz(self, c: char) -> Option<char> {
        let maly = male(c);
        let (_, z) = spojenia(self).iter().find(|&&(p, _)| p == maly)?;
        Some(if c == maly { *z } else { velke(*z) })
    }
}
