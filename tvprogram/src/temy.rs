//! **Témy a forma** – témy delia ponuku podľa toho, o čo ide, nie podľa stanice. Relácia môže patriť do viacerých
//! tém; čo sa nehodí nikam, ostane v poslednej skupine, aby sa nič nestratilo. Forma povie, či je to film, seriál
//! alebo iné vysielanie. Overujú vzory Večernice `temy.json`, `texty.json` (témy z úvodu) a `velky-vysledky.json`.

use crate::krajiny::vyroba_z_opisu;
use crate::model::{Druh, Relacia};
use crate::text::hladkaj;

/// Téma.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tema {
    Umenie,
    Biografia,
    Film,
    Komedia,
    Krimi,
    Rozpravka,
    Deti,
    Dokument,
    Serial,
    Sport,
    Spravy,
    Zabava,
}

/// Témy v poradí na obrazovke s názvami.
pub const TEMY: [(Tema, &str, &str); 12] = [
    (Tema::Film, "film", "Celovečerné filmy"),
    (Tema::Komedia, "komedia", "Komédie"),
    (Tema::Krimi, "krimi", "Krimi a detektívky"),
    (Tema::Biografia, "biografia", "Biografie"),
    (Tema::Umenie, "umenie", "Umelecké a klubové"),
    (Tema::Rozpravka, "rozpravka", "Rozprávky"),
    (Tema::Deti, "deti", "Pre deti"),
    (Tema::Dokument, "dokument", "Dokumenty"),
    (Tema::Serial, "serial", "Ostatné seriály"),
    (Tema::Sport, "sport", "Šport"),
    (Tema::Spravy, "spravy", "Správy"),
    (Tema::Zabava, "zabava", "Zábava"),
];

/// Užšie delenie dokumentov podľa žánru: (žáner, názov).
pub const PODTEMY_DOKUMENTOV: [(&str, &str); 4] = [
    ("priroda", "Prírodopisné"),
    ("historicky", "Historické"),
    ("cestopis", "Cestopisné"),
    ("veda", "Vedecké"),
];

impl Tema {
    /// Identifikátor (`film`, `komedia` …).
    pub fn id(self) -> &'static str {
        TEMY.iter().find(|t| t.0 == self).map_or("", |t| t.1)
    }

    /// Názov na obrazovku.
    pub fn nazov(self) -> &'static str {
        TEMY.iter().find(|t| t.0 == self).map_or("", |t| t.2)
    }

    /// Téma z identifikátora.
    pub fn z_id(id: &str) -> Option<Tema> {
        TEMY.iter().find(|t| t.1 == id).map(|t| t.0)
    }
}

/// Forma vysielania.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Forma {
    Film,
    Serial,
    Ine,
}

impl Forma {
    pub fn id(self) -> &'static str {
        match self {
            Forma::Film => "film",
            Forma::Serial => "serial",
            Forma::Ine => "ine",
        }
    }
}

/// Film, seriál, alebo iné vysielanie. Dlhý dokument či rozprávka bez častí je tiež film.
pub fn forma(r: &Relacia) -> Forma {
    if let Some(t) = &r.tmdb {
        return if t.starts_with("tv/") { Forma::Serial } else { Forma::Film };
    }
    if matches!(r.druh, Druh::Sport | Druh::Spravy | Druh::Zabava) {
        return Forma::Ine;
    }
    if r.druh == Druh::Serial || r.seria.is_some() || r.cast.is_some() {
        return Forma::Serial;
    }
    if r.druh == Druh::Film || r.minuty() >= 60.0 { Forma::Film } else { Forma::Ine }
}

/// Stanica zameraná na umenie (v názve samostatné slovo art, arte, kultura, mezzo); jej filmy sú klubové.
pub fn je_umelecka_stanica(nazov: &str) -> bool {
    hladkaj(nazov)
        .split(|c: char| !c.is_ascii_lowercase())
        .any(|s| matches!(s, "art" | "arte" | "kultura" | "mezzo"))
}

/// Témy relácie (aspoň jedna).
pub fn temy_relacie(r: &Relacia, umelecka_stanica: bool) -> Vec<Tema> {
    let f = forma(r);
    let mut v = Vec::new();
    let komedia = r.ma_zaner("komedia");
    let rozpravka = r.ma_zaner("rozpravka");
    let mut je = |t: Tema, ano: bool| {
        if ano {
            v.push(t);
        }
    };
    je(Tema::Film, r.druh == Druh::Film && f == Forma::Film && !komedia && !rozpravka && r.minuty() >= 60.0);
    je(Tema::Komedia, komedia && f != Forma::Ine);
    je(Tema::Krimi, r.ma_zaner("krimi") && f != Forma::Ine);
    je(Tema::Biografia, r.ma_zaner("biografia"));
    je(
        Tema::Umenie,
        r.druh == Druh::Kultura
            || r.ma_zaner("umenie")
            || (umelecka_stanica && (f == Forma::Film || r.druh == Druh::Dokument)),
    );
    je(Tema::Rozpravka, rozpravka);
    je(Tema::Deti, r.druh == Druh::Deti || rozpravka);
    je(Tema::Dokument, r.druh == Druh::Dokument);
    if f == Forma::Serial && v.is_empty() {
        v.push(Tema::Serial);
    }
    match r.druh {
        Druh::Sport => v.push(Tema::Sport),
        Druh::Spravy => v.push(Tema::Spravy),
        _ => {}
    }
    if v.is_empty() {
        v.push(if r.druh == Druh::Film { Tema::Film } else { Tema::Zabava });
    }
    v
}

/// Slová `[a-z0-9_]` textu s pozíciami (začiatok, koniec v bajtoch).
fn slova(t: &str) -> Vec<(usize, usize)> {
    let b = t.as_bytes();
    let mut v = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_alphanumeric() || b[i] == b'_' {
            let z = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            v.push((z, i));
        } else {
            i += 1;
        }
    }
    v
}

/// Slovo sa začína `zac` a má za ním aspoň `aspon` ďalších znakov.
fn s_predponou(s: &str, zac: &str, aspon: usize) -> bool {
    s.strip_prefix(zac).is_some_and(|x| x.len() >= aspon)
}

/// Dĺžka úvodu opisu, v ktorom sa hľadajú témy.
const ZACIATOK: usize = 90;

/// Doplní, čo program prezradil iba slovom v opise: krajinu, rok a témy biografia, umenie a rozprávka.
pub fn dopln_z_textu(r: &mut Relacia) {
    let bez_krajiny = r.krajiny.as_ref().is_none_or(Vec::is_empty);
    if bez_krajiny || r.rok.is_none() {
        let (k, rok) = vyroba_z_opisu(r.opis.as_deref());
        if bez_krajiny && !k.is_empty() {
            r.krajiny = Some(k);
        }
        if r.rok.is_none() && rok.is_some() {
            r.rok = rok;
        }
    }
    let opis: String = r.opis.as_deref().unwrap_or("").chars().take(ZACIATOK).collect();
    let uvod = hladkaj(&format!("{} {opis}", r.podnazov.as_deref().unwrap_or("")));
    let tokeny = slova(&uvod);
    let slovo = |i: usize| &uvod[tokeny[i].0..tokeny[i].1];
    let biografia = (0..tokeny.len()).any(|i| {
        let s = slovo(i);
        s.starts_with("zivotopisn")
            || s.starts_with("biografick")
            || matches!(s, "biografia" | "biografie" | "biopic")
    });
    // „filmový klub“, „klubový film“: dve slová oddelené jednou medzerou
    let dvojica = |i: usize, a: &str, b: &str| {
        i + 1 < tokeny.len()
            && tokeny[i + 1].0 == tokeny[i].1 + 1
            && uvod.as_bytes()[tokeny[i].1] == b' '
            && s_predponou(slovo(i), a, 1)
            && s_predponou(slovo(i + 1), b, 0)
    };
    let umenie = (0..tokeny.len()).any(|i| {
        dvojica(i, "filmov", "klub") || dvojica(i, "klubov", "film") || s_predponou(slovo(i), "artov", 1)
    });
    let pridaj = |r: &mut Relacia, z: &str, ano: bool| {
        if ano && !r.ma_zaner(z) {
            r.zanre.push(z.to_string());
        }
    };
    pridaj(r, "biografia", biografia);
    pridaj(r, "umenie", umenie);
    if matches!(r.druh, Druh::Deti | Druh::Film) {
        let t = format!("{} {uvod}", hladkaj(&r.nazov));
        let rozpravka = slova(&t)
            .iter()
            .any(|&(a, b)| matches!(&t[a..b], "rozpravka" | "rozpravky" | "pohadka" | "pohadky"));
        pridaj(r, "rozpravka", rozpravka);
    }
}
