//! Prvky rozhrania – čo ukazujú a aké hodnoty nesú. Stav pod myšou, stlačenia a zamerania drží [`crate::Plocha`].

use orchidea_vzhlad::Ikona;
use orchidea_vzhlad::prvky::Druh;

/// Prvok rozhrania.
#[derive(Debug, Clone, PartialEq)]
pub enum Prvok {
    /// Tlačidlo s ikonou a/alebo textom; `tip` a `klaves` ukáže bublina pod myšou; `vybrane` = zapnutý nástroj
    /// (pásik dole); `male` = výška 28 namiesto 36 bodov.
    Tlacidlo {
        druh: Druh,
        ikona: Option<Ikona>,
        text: Option<String>,
        tip: Option<String>,
        klaves: Option<String>,
        vybrane: bool,
        male: bool,
    },
    /// Posuvník s menom a hodnotou; `krok` pre šípky (Shift = desaťnásobok), `od_stredu` = výplň od stredu (−…+),
    /// hodnota sa ukáže s `desatinne` miestami a jednotkou – alebo textom `text`, ak ho ateliér dá (hodnota
    /// posuvníka je potom poloha a ateliér ju prepočíta na svoju veličinu, napr. teplotu v kelvinoch). `tip`
    /// a `klaves` ukáže bublina pod myšou.
    Posuvnik {
        meno: String,
        hodnota: f32,
        min: f32,
        max: f32,
        krok: f32,
        od_stredu: bool,
        desatinne: usize,
        jednotka: String,
        text: Option<String>,
        tip: Option<String>,
        klaves: Option<String>,
    },
    /// Odkaz – akcia napísaná textom v akcente (Obnoviť, Zobraziť všetko) zarovnaná vpravo v obdĺžniku, pod myšou
    /// podčiarknutá.
    Odkaz { text: String, tip: Option<String> },
    /// Prepínač zapnuté / vypnuté s menom vľavo.
    Prepinac { meno: String, zapnute: bool },
    /// Pole s textom (pri `len_cisla` len číslice, mínus, čiarka a bodka) a jednotkou; meno vľavo, ak nie je prázdne.
    Pole { meno: String, text: String, jednotka: String, len_cisla: bool, najviac_znakov: usize },
    /// Štítok – voľba, ktorá sa prepína (kľúčové slovo, formát, pomer strán); `tip` ukáže bublina pod myšou;
    /// `vzorka` = farebná vzorka pred textom (plocha a akcent témy vzhľadu – voľba témy). Kreslí sa v šírke
    /// obdĺžnika od ateliéru (dlhý text sa skráti).
    Stitok { text: String, vybrany: bool, tip: Option<String>, vzorka: Option<(u32, u32)> },
    /// Nadpis skupiny (nedá sa zamerať).
    Nadpis(String),
    /// Hviezdička hodnotenia `n` (1–5) alebo odmietnutie (`n` = −1); `hodnota` = hodnotenie (0 = bez hodnotenia,
    /// −1 = odmietnuté). Kliknutie nastaví hodnotenie `n`, na už nastavenom ho zruší (akcia `Hodnota` s novým
    /// hodnotením, koniec = áno). Hviezdičky jednej skupiny ([`crate::Plocha::nastav_skupinu`]) ukazujú pod myšou
    /// náhľad hodnotenia a pre klávesnicu sú jedna zastávka (vľavo a vpravo hodnotia).
    Hviezda { n: i8, hodnota: i8, tip: Option<String> },
    /// Štítok s odobratím – kľúčové slovo a × vpravo. Kliknutie na × (pri zameraní Backspace alebo Delete) =
    /// akcia `Klik`; kliknutie na slovo nič. `tip` ukáže bublina nad slovom, `tip_odobrat` nad ×.
    Slovo { text: String, tip: Option<String>, tip_odobrat: Option<String> },
    /// Popis – krátky text v druhej farbe (napr. „+3“ pri skrytých slovách); nedá sa zamerať.
    Popis(String),
    /// Pridanie do zoznamu štítkov („+ pridať“) – štítok s obrysom a textom v druhej farbe; kliknutie = `Klik`.
    Pridat { text: String, tip: Option<String> },
    /// Okrúhle tlačidlo s ikonou 20 bodov (v pilulke ovládania, napr. priblíženie): kruh len pod myšou.
    Okruhle { ikona: orchidea_vzhlad::Ikona, tip: Option<String>, klaves: Option<String> },
    /// Tichá akcia textom (Prispôsobiť): text v druhej farbe v strede obdĺžnika, pod myšou v plnej farbe textu.
    TichyText { text: String, tip: Option<String>, klaves: Option<String> },
}

impl Prvok {
    /// Tlačidlo len s ikonou a bublinou (lišta nástrojov).
    pub fn ikona(ikona: Ikona, tip: &str, klaves: Option<&str>) -> Prvok {
        Prvok::Tlacidlo {
            druh: Druh::Ikona,
            ikona: Some(ikona),
            text: None,
            tip: Some(tip.to_string()),
            klaves: klaves.map(str::to_string),
            vybrane: false,
            male: false,
        }
    }

    /// Tlačidlo s textom (`hlavne` = hlavná akcia v akcente).
    pub fn tlacidlo(text: &str, hlavne: bool) -> Prvok {
        Prvok::Tlacidlo {
            druh: if hlavne { Druh::Hlavne } else { Druh::Druhe },
            ikona: None,
            text: Some(text.to_string()),
            tip: None,
            klaves: None,
            vybrane: false,
            male: false,
        }
    }

    /// Posuvník od `min` po `max`.
    pub fn posuvnik(meno: &str, hodnota: f32, min: f32, max: f32, krok: f32) -> Prvok {
        Prvok::Posuvnik {
            meno: meno.to_string(),
            hodnota,
            min,
            max,
            krok,
            od_stredu: min < 0.0 && max > 0.0,
            desatinne: 0,
            jednotka: String::new(),
            text: None,
            tip: None,
            klaves: None,
        }
    }

    /// Odkaz.
    pub fn odkaz(text: &str, tip: Option<&str>) -> Prvok {
        Prvok::Odkaz { text: text.to_string(), tip: tip.map(str::to_string) }
    }

    /// Bublina prvku: popis a kláves.
    pub fn tip(&self) -> Option<(&str, Option<&str>)> {
        match self {
            Prvok::Tlacidlo { tip: Some(t), klaves, .. }
            | Prvok::Posuvnik { tip: Some(t), klaves, .. }
            | Prvok::Okruhle { tip: Some(t), klaves, .. }
            | Prvok::TichyText { tip: Some(t), klaves, .. } => Some((t.as_str(), klaves.as_deref())),
            Prvok::Odkaz { tip: Some(t), .. }
            | Prvok::Stitok { tip: Some(t), .. }
            | Prvok::Hviezda { tip: Some(t), .. }
            | Prvok::Slovo { tip: Some(t), .. }
            | Prvok::Pridat { tip: Some(t), .. } => Some((t.as_str(), None)),
            _ => None,
        }
    }

    /// Prepínač.
    pub fn prepinac(meno: &str, zapnute: bool) -> Prvok {
        Prvok::Prepinac { meno: meno.to_string(), zapnute }
    }

    /// Pole na číslo s jednotkou.
    pub fn pole_cisla(meno: &str, hodnota: &str, jednotka: &str) -> Prvok {
        Prvok::Pole {
            meno: meno.to_string(),
            text: hodnota.to_string(),
            jednotka: jednotka.to_string(),
            len_cisla: true,
            najviac_znakov: 12,
        }
    }

    /// Štítok.
    pub fn stitok(text: &str, vybrany: bool) -> Prvok {
        Prvok::Stitok { text: text.to_string(), vybrany, tip: None, vzorka: None }
    }

    /// Hviezdička hodnotenia `n` (−1 = odmietnutie) pri hodnotení `hodnota`.
    pub fn hviezda(n: i8, hodnota: i8, tip: &str) -> Prvok {
        Prvok::Hviezda { n, hodnota, tip: Some(tip.to_string()) }
    }

    /// Kľúčové slovo s ×.
    pub fn slovo(text: &str, tip_odobrat: &str) -> Prvok {
        Prvok::Slovo { text: text.to_string(), tip: None, tip_odobrat: Some(tip_odobrat.to_string()) }
    }

    /// Dá sa zamerať a ovládať (nadpis a popis nie).
    pub fn interaktivny(&self) -> bool {
        !matches!(self, Prvok::Nadpis(_) | Prvok::Popis(_))
    }

    /// Text hodnoty posuvníka (čísla s desatinnou čiarkou podľa slovenského zápisu, mínus U+2212).
    pub(crate) fn text_hodnoty(hodnota: f32, desatinne: usize, jednotka: &str) -> String {
        let s = format!("{:.*}", desatinne, hodnota).replace('.', ",").replace('-', "\u{2212}");
        let s = if s.trim_start_matches('\u{2212}').chars().all(|c| c == '0' || c == ',') {
            s.trim_start_matches('\u{2212}').to_string()
        } else {
            s
        };
        if jednotka.is_empty() { s } else { format!("{s} {jednotka}") }
    }
}
