//! **Zápis skladieb ABC 2.1 – podmnožina** (H435, časť 11; norma C. Walshaw, „The abc music standard 2.1“, 2011).
//! Učiteľ zápis prečíta aj upraví v Poznámkovom bloku; skladby sú len voľné diela vo vlastnej úprave.
//!
//! **Hlavička:** `X:` číslo, `T:` názov, `M:` takt (`4/4`, `3/4`, `C`, `C|`), `L:` základná dĺžka (bez nej podľa
//! taktu: pod 3/4 je 1/16, inak 1/8), `Q:` tempo (`1/4=100`, `3/8=60`), `K:` tónina (`G`, `Dm`, `Bb`, `F#m`,
//! `D dor`, `A mix` …; `K:` končí hlavičku). Naše doplnky ako komentáre `%%orchidea-povod`, `%%orchidea-volne`,
//! `%%orchidea-profil`, `%%orchidea-tema` (iné programy ich prehliadnu).
//!
//! **Telo:** noty `C D E F G A B` (C = c¹, MIDI 60) a `c d e …` o oktávu vyššie, `'` a `,` posun o oktávu,
//! posuvky `^ ^^ _ __ =` (platia do konca taktu pre tú istú výšku), dĺžky `2`, `/2`, `/`, `3/2`, `//`, pomlčka `z`
//! (aj neviditeľná `x`), taktové čiary `| || |] [| |: :| ::`, prvé a druhé zakončenie `[1 [2 |1 |2`, akordové značky
//! `"G"`, bodkovaný rytmus `>` `<`, ligatúra `-`, trioly `(3`, súzvuky `[CEG]`, zmena poľa v riadku `[K:D]`.
//! **Prehliada:** ozdoby (`!trill!`, `.`, `~`, `H` …), prírazy `{…}`, riadky s textom `w:` `W:` (texty len pri
//! overených voľných dielach – rozhodnutie vlastníka), komentáre `%`.
//!
//! Výsledok: noty s časom v tikoch ([`TIKOV_NA_STVRTOVU`] na štvrťovú notu), opakovania rozvinuté.

/// Tiky na štvrťovú notu.
pub const TIKOV_NA_STVRTOVU: u32 = 480;

/// Nota skladby.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nota {
    /// začiatok v tikoch od začiatku skladby
    pub zaciatok: u32,
    pub dlzka: u32,
    /// výška MIDI (60 = c¹)
    pub nota: u8,
}

/// Skladba z ABC.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Skladba {
    pub nazov: String,
    /// takt (čitateľ, menovateľ)
    pub takt: (u32, u32),
    /// tempo v štvrťových notách za minútu
    pub tempo: f64,
    pub noty: Vec<Nota>,
    /// akordové značky (čas, značka)
    pub akordy: Vec<(u32, String)>,
    /// dĺžka skladby v tikoch
    pub dlzka: u32,
    /// časy taktových čiar (po rozvinutí opakovaní) – kontrola úplných taktov
    pub ciary: Vec<u32>,
    /// `%%orchidea-…` doplnky: (kľúč, hodnota)
    pub doplnky: Vec<(String, String)>,
    /// prehliadnuté neznáme znaky tela (pre kontrolu v CI)
    pub nezname: usize,
}

impl Skladba {
    pub fn doplnok(&self, kluc: &str) -> Option<&str> {
        self.doplnky.iter().find(|(k, _)| k == kluc).map(|(_, v)| v.as_str())
    }

    /// Dĺžka taktu v tikoch.
    pub fn dlzka_taktu(&self) -> u32 {
        4 * TIKOV_NA_STVRTOVU * self.takt.0 / self.takt.1
    }

    /// Takty, ktoré nemajú plnú dĺžku (okrem predtaktia na začiatku a posledného taktu): (čas čiary, dĺžka).
    pub fn neuplne_takty(&self) -> Vec<(u32, u32)> {
        let t = self.dlzka_taktu();
        let mut zle = Vec::new();
        for w in self.ciary.windows(2) {
            if w[1] - w[0] != t {
                zle.push((w[1], w[1] - w[0]));
            }
        }
        zle
    }

    /// Najnižšia a najvyššia nota (rozsah pre profil).
    pub fn rozsah(&self) -> Option<(u8, u8)> {
        let min = self.noty.iter().map(|n| n.nota).min()?;
        Some((min, self.noty.iter().map(|n| n.nota).max()?))
    }
}

/// Chyba zápisu (riadok od 1 a dôvod).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chyba {
    pub riadok: usize,
    pub dovod: String,
}

/// Prvok tela pred rozvinutím opakovaní.
#[derive(Clone, Debug, PartialEq)]
enum Prvok {
    /// noty súzvuku (MIDI, prázdne = pomlčka), dĺžka v tikoch, ligatúra ďalej
    Zvuk(Vec<u8>, u32, bool),
    Akord(String),
    Ciara,
    ZaciatokOpakovania,
    KoniecOpakovania,
    Zakoncenie(u8),
}

/// Posuvky tóniny pre kvintový kruh (−7 … +7): poradie krížikov F C G D A E B, béčok B E A D G C F.
fn posuvky_toniny(kvinty: i32) -> [i8; 7] {
    // index písmena: C D E F G A B → 0..6
    let mut p = [0i8; 7];
    const KRIZIKY: [usize; 7] = [3, 0, 4, 1, 5, 2, 6];
    const BECKA: [usize; 7] = [6, 2, 5, 1, 4, 0, 3];
    if kvinty > 0 {
        for &i in KRIZIKY.iter().take(kvinty.min(7) as usize) {
            p[i] = 1;
        }
    } else {
        for &i in BECKA.iter().take((-kvinty).min(7) as usize) {
            p[i] = -1;
        }
    }
    p
}

/// Tónina `K:` → posuvky; `None` = neznáma.
fn tonina(t: &str) -> Option<[i8; 7]> {
    let t = t.trim();
    let prve = t.split_whitespace().next().unwrap_or("");
    if prve.is_empty() || prve.eq_ignore_ascii_case("none") {
        return Some([0; 7]);
    }
    let mut z = prve.chars();
    let pismeno = z.next()?.to_ascii_uppercase();
    let zaklad: i32 = match pismeno {
        'C' => 0,
        'G' => 1,
        'D' => 2,
        'A' => 3,
        'E' => 4,
        'B' => 5,
        'F' => -1,
        _ => return None,
    };
    let mut zvysok: String = z.collect();
    let mut kvinty = zaklad;
    if zvysok.starts_with('#') {
        kvinty += 7;
        zvysok.remove(0);
    } else if zvysok.starts_with('b') {
        kvinty -= 7;
        zvysok.remove(0);
    }
    // režim: zvyšok prvého slova alebo druhé slovo
    let rezim =
        if zvysok.is_empty() { t.split_whitespace().nth(1).unwrap_or("").to_string() } else { zvysok };
    let r = rezim.to_ascii_lowercase();
    let posun = match r.get(..r.len().min(3)).unwrap_or("") {
        "" | "maj" | "ion" => 0,
        "m" | "min" | "aeo" => -3,
        "mix" => -1,
        "dor" => -2,
        "phr" => -4,
        "loc" => -5,
        "lyd" => 1,
        _ if r.starts_with('m') => -3,
        _ => return None,
    };
    Some(posuvky_toniny(kvinty + posun))
}

/// Zlomok „a/b“ (alebo „a“).
fn zlomok(t: &str) -> Option<(u32, u32)> {
    let t = t.trim();
    match t.split_once('/') {
        Some((a, b)) => Some((a.trim().parse().ok()?, b.trim().parse().ok()?)),
        None => Some((t.parse().ok()?, 1)),
    }
}

/// Tempo `Q:` → štvrťové noty za minútu.
fn tempo(t: &str) -> Option<f64> {
    let t = t.trim().trim_matches('"');
    // „1/4=100“, „3/8=60“, „100“ (staré – štvrťové noty), prípadne s textom v úvodzovkách
    let cast = t.split('"').find(|c| c.contains('=') || c.trim().parse::<f64>().is_ok()).unwrap_or(t);
    match cast.split_once('=') {
        Some((dlzka, bpm)) => {
            let (a, b) = zlomok(dlzka.split_whitespace().next()?)?;
            let bpm: f64 = bpm.trim().parse().ok()?;
            Some(bpm * 4.0 * a as f64 / b as f64)
        }
        None => cast.trim().parse().ok(),
    }
}

struct Citac {
    l_tiky: (u32, u32),
    posuvky: [i8; 7],
    v_takte: Vec<(i32, i8)>,
    prvky: Vec<Prvok>,
    triola: Option<(u32, u32, u32)>,
    bodkovany: Option<char>,
    nezname: usize,
}

impl Citac {
    /// Dĺžka v tikoch pre násobok základnej dĺžky a/b.
    fn tiky(&mut self, a: u32, b: u32) -> u32 {
        let (ln, ld) = self.l_tiky;
        let mut t = (4 * TIKOV_NA_STVRTOVU as u64 * ln as u64 * a as u64 / (ld as u64 * b as u64)) as u32;
        if let Some((p, q, zostava)) = self.triola.as_mut() {
            t = t * *q / *p;
            *zostava -= 1;
            if *zostava == 0 {
                self.triola = None;
            }
        }
        t
    }

    fn riadok(&mut self, r: &str) -> Result<(), String> {
        let z: Vec<char> = r.chars().collect();
        let mut i = 0;
        let cislo = |z: &[char], i: &mut usize| -> Option<u32> {
            let od = *i;
            while *i < z.len() && z[*i].is_ascii_digit() {
                *i += 1;
            }
            (*i > od).then(|| z[od..*i].iter().collect::<String>().parse().ok()).flatten()
        };
        while i < z.len() {
            let c = z[i];
            match c {
                '%' => break,
                ' ' | '\t' | '`' | '\\' => i += 1,
                '"' => {
                    let koniec =
                        z[i + 1..].iter().position(|&x| x == '"').ok_or("neukončená akordová značka")?;
                    let t: String = z[i + 1..i + 1 + koniec].iter().collect();
                    // značky začínajúce ^ _ < > @ sú poznámky nad/pod notou, nie akordy
                    if !t.starts_with(['^', '_', '<', '>', '@']) {
                        self.prvky.push(Prvok::Akord(t));
                    }
                    i += koniec + 2;
                }
                '!' | '+' => {
                    let koniec = z[i + 1..].iter().position(|&x| x == c).ok_or("neukončená ozdoba")?;
                    i += koniec + 2;
                }
                '{' => {
                    let koniec = z[i + 1..].iter().position(|&x| x == '}').ok_or("neukončený príraz")?;
                    i += koniec + 2;
                }
                '.' | '~' | 'H' | 'L' | 'M' | 'O' | 'P' | 'S' | 'T' | 'u' | 'v' => i += 1,
                '(' => {
                    i += 1;
                    let p = cislo(&z, &mut i).ok_or("triola bez čísla")?;
                    // (p – p nôt v čase q: 2 → 3, 3 → 2, 4 → 3, 6 → 2 (zložený takt ignorujeme)
                    let q = match p {
                        2 | 4 | 8 => 3,
                        _ => 2,
                    };
                    self.triola = Some((p, q, p));
                }
                '>' | '<' => {
                    self.bodkovany = Some(c);
                    i += 1;
                }
                '-' => {
                    if let Some(Prvok::Zvuk(_, _, lig)) =
                        self.prvky.iter_mut().rev().find(|p| matches!(p, Prvok::Zvuk(..)))
                    {
                        *lig = true;
                    }
                    i += 1;
                }
                '|' | ':' | '[' | ']' => {
                    // taktové čiary, opakovania, zakončenia, súzvuk alebo pole v riadku
                    if c == '[' && i + 2 < z.len() && z[i + 1].is_ascii_alphabetic() && z[i + 2] == ':' {
                        let koniec = z[i..].iter().position(|&x| x == ']').ok_or("neukončené pole")?;
                        let pole: String = z[i + 1..i + koniec].iter().collect();
                        self.pole(&pole)?;
                        i += koniec + 1;
                        continue;
                    }
                    if c == '['
                        && i + 1 < z.len()
                        && (z[i + 1].is_ascii_alphabetic() || "^_=".contains(z[i + 1]))
                    {
                        // súzvuk [CEG]
                        let koniec = z[i..].iter().position(|&x| x == ']').ok_or("neukončený súzvuk")?;
                        let vnutro: Vec<char> = z[i + 1..i + koniec].to_vec();
                        i += koniec + 1;
                        let (a, b) = self.dlzka(&z, &mut i);
                        let mut noty = Vec::new();
                        let mut j = 0;
                        let mut prva_dlzka = None;
                        while j < vnutro.len() {
                            if let Some(n) = self.vyska(&vnutro, &mut j)? {
                                let d = self.dlzka(&vnutro, &mut j);
                                prva_dlzka.get_or_insert(d);
                                noty.push(n);
                            } else {
                                j += 1;
                            }
                        }
                        let (pa, pb) = prva_dlzka.unwrap_or((1, 1));
                        let t = self.tiky(pa * a, pb * b);
                        self.pridaj_zvuk(noty, t);
                        continue;
                    }
                    let od = i;
                    while i < z.len() && "|:[]".contains(z[i]) {
                        i += 1;
                        // [1 alebo |1 – číslo zakončenia hneď za čiarou
                        if i < z.len() && z[i].is_ascii_digit() && (z[i - 1] == '[' || z[i - 1] == '|') {
                            break;
                        }
                    }
                    let ciara: String = z[od..i].iter().collect();
                    self.v_takte.clear();
                    if ciara.contains(":|") || ciara.starts_with("::") || ciara == ":" {
                        self.prvky.push(Prvok::KoniecOpakovania);
                    }
                    if ciara.contains('|') || ciara.contains(']') {
                        self.prvky.push(Prvok::Ciara);
                    }
                    if ciara.contains("|:")
                        || ciara.ends_with("::")
                        || ciara.ends_with(":") && !ciara.ends_with(":|") && ciara.len() > 1
                    {
                        self.prvky.push(Prvok::ZaciatokOpakovania);
                    }
                    if i < z.len() && z[i].is_ascii_digit() {
                        let n = cislo(&z, &mut i).unwrap_or(1);
                        self.prvky.push(Prvok::Zakoncenie(n.min(9) as u8));
                    }
                }
                'z' | 'x' | 'Z' => {
                    i += 1;
                    let (a, b) = self.dlzka(&z, &mut i);
                    // Z = celé takty pomlčky – tu jeden takt (bez taktu by nebolo čím násobiť)
                    let t = self.tiky(a, b);
                    self.pridaj_zvuk(Vec::new(), t);
                }
                _ => {
                    let mut j = i;
                    match self.vyska(&z, &mut j)? {
                        Some(n) => {
                            i = j;
                            let (a, b) = self.dlzka(&z, &mut i);
                            let t = self.tiky(a, b);
                            self.pridaj_zvuk(vec![n], t);
                        }
                        None => {
                            self.nezname += 1;
                            i += 1;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Výška noty na `z[*i]` (posuvka, písmeno, oktávové značky); `None` = nie je nota.
    fn vyska(&mut self, z: &[char], i: &mut usize) -> Result<Option<u8>, String> {
        let mut j = *i;
        let mut posuvka: Option<i8> = None;
        while j < z.len() && "^_=".contains(z[j]) {
            posuvka = Some(match (posuvka, z[j]) {
                (Some(1), '^') => 2,
                (Some(-1), '_') => -2,
                (_, '^') => 1,
                (_, '_') => -1,
                _ => 0,
            });
            j += 1;
        }
        let Some(&p) = z.get(j) else { return Ok(None) };
        let (index, mut oktava) = match p {
            'C'..='G' => ("CDEFGAB".find(p).unwrap_or(0) as i32, 0),
            'A' | 'B' => ("CDEFGAB".find(p).unwrap_or(0) as i32, 0),
            'c'..='g' | 'a' | 'b' => ("cdefgab".find(p).unwrap_or(0) as i32, 1),
            _ => {
                if posuvka.is_some() {
                    return Err("posuvka bez noty".into());
                }
                return Ok(None);
            }
        };
        j += 1;
        while j < z.len() && (z[j] == '\'' || z[j] == ',') {
            oktava += if z[j] == '\'' { 1 } else { -1 };
            j += 1;
        }
        *i = j;
        const POLTONY: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        let kluc = (index, oktava);
        let pos = match posuvka {
            Some(p) => {
                self.v_takte.retain(|(k, _)| *k != index * 100 + oktava);
                self.v_takte.push((index * 100 + oktava, p));
                p
            }
            None => self
                .v_takte
                .iter()
                .find(|(k, _)| *k == kluc.0 * 100 + kluc.1)
                .map_or(self.posuvky[index as usize], |(_, p)| *p),
        };
        let midi = 60 + 12 * oktava + POLTONY[index as usize] + pos as i32;
        if !(0..=127).contains(&midi) {
            return Err("nota mimo rozsahu MIDI".into());
        }
        Ok(Some(midi as u8))
    }

    /// Dĺžka za notou: `2`, `/2`, `/`, `3/2`, `//` → (a, b).
    fn dlzka(&self, z: &[char], i: &mut usize) -> (u32, u32) {
        let mut a = 0u32;
        let mut je_a = false;
        while *i < z.len() && z[*i].is_ascii_digit() {
            a = a.saturating_mul(10).saturating_add(z[*i] as u32 - '0' as u32);
            je_a = true;
            *i += 1;
        }
        let a = if je_a { a.max(1) } else { 1 };
        let mut b = 1u32;
        while *i < z.len() && z[*i] == '/' {
            *i += 1;
            let mut d = 0u32;
            let mut je_d = false;
            while *i < z.len() && z[*i].is_ascii_digit() {
                d = d.saturating_mul(10).saturating_add(z[*i] as u32 - '0' as u32);
                je_d = true;
                *i += 1;
            }
            b = b.saturating_mul(if je_d { d.max(1) } else { 2 });
        }
        (a, b)
    }

    fn pridaj_zvuk(&mut self, noty: Vec<u8>, t: u32) {
        // bodkovaný rytmus: predošlý × 3/2, tento × 1/2 (>) alebo naopak (<)
        let mut t = t;
        if let Some(smer) = self.bodkovany.take()
            && let Some(Prvok::Zvuk(_, pred, _)) =
                self.prvky.iter_mut().rev().find(|p| matches!(p, Prvok::Zvuk(..)))
        {
            if smer == '>' {
                *pred = *pred * 3 / 2;
                t /= 2;
            } else {
                *pred /= 2;
                t = t * 3 / 2;
            }
        }
        self.prvky.push(Prvok::Zvuk(noty, t, false));
    }

    fn pole(&mut self, pole: &str) -> Result<(), String> {
        let (k, v) = pole.split_once(':').ok_or("pole bez dvojbodky")?;
        match k.trim() {
            "K" => self.posuvky = tonina(v).ok_or("neznáma tónina")?,
            "L" => {
                let (a, b) = zlomok(v).ok_or("zlá základná dĺžka")?;
                if a == 0 || b == 0 {
                    return Err("zlá základná dĺžka".into());
                }
                self.l_tiky = (a, b);
            }
            _ => {}
        }
        Ok(())
    }
}

/// Prečíta skladbu zo zápisu ABC (prvú, ak ich je viac).
pub fn citaj(text: &str) -> Result<Skladba, Chyba> {
    let mut s = Skladba { takt: (4, 4), tempo: 100.0, ..Skladba::default() };
    let mut l: Option<(u32, u32)> = None;
    let mut c = Citac {
        l_tiky: (1, 8),
        posuvky: [0; 7],
        v_takte: Vec::new(),
        prvky: Vec::new(),
        triola: None,
        bodkovany: None,
        nezname: 0,
    };
    let mut hlavicka = true;
    for (n, r) in text.lines().enumerate() {
        let chyba = |d: &str| Chyba { riadok: n + 1, dovod: d.to_string() };
        let r = r.trim_end();
        if let Some(d) = r.strip_prefix("%%orchidea-") {
            let (k, v) = d.split_once(char::is_whitespace).unwrap_or((d, ""));
            s.doplnky.push((k.to_string(), v.trim().to_string()));
            continue;
        }
        if r.trim().is_empty() || r.starts_with('%') {
            if !hlavicka && r.trim().is_empty() && !c.prvky.is_empty() {
                break; // prázdny riadok končí skladbu
            }
            continue;
        }
        let pole = r.len() >= 2 && r.as_bytes()[1] == b':' && r.as_bytes()[0].is_ascii_alphabetic();
        if pole {
            let (k, v) = (&r[..1], r[2..].trim());
            match k {
                "X" => {}
                "T" => {
                    if s.nazov.is_empty() {
                        s.nazov = v.to_string();
                    }
                }
                "M" => {
                    s.takt = match v {
                        "C" => (4, 4),
                        "C|" => (2, 2),
                        _ => zlomok(v).filter(|(a, b)| *a > 0 && *b > 0).ok_or_else(|| chyba("zlý takt"))?,
                    };
                }
                "L" => {
                    let z = zlomok(v)
                        .filter(|(a, b)| *a > 0 && *b > 0)
                        .ok_or_else(|| chyba("zlá základná dĺžka"))?;
                    l = Some(z);
                    c.l_tiky = z;
                }
                "Q" => s.tempo = tempo(v).filter(|t| *t > 0.0).ok_or_else(|| chyba("zlé tempo"))?,
                "K" => {
                    c.posuvky = tonina(v).ok_or_else(|| chyba("neznáma tónina"))?;
                    if hlavicka {
                        hlavicka = false;
                        if l.is_none() {
                            let pomer = s.takt.0 as f64 / s.takt.1 as f64;
                            c.l_tiky = if pomer < 0.75 { (1, 16) } else { (1, 8) };
                        }
                    }
                }
                // texty, hlasy a ostatné polia sa v tomto kroku prehliadajú
                _ => {}
            }
            continue;
        }
        if hlavicka {
            return Err(chyba("telo pred poľom K:"));
        }
        c.riadok(r).map_err(|d| chyba(&d))?;
    }
    if hlavicka {
        return Err(Chyba { riadok: text.lines().count().max(1), dovod: "chýba pole K:".into() });
    }
    s.nezname = c.nezname;
    rozvin(&c.prvky, &mut s);
    Ok(s)
}

/// Rozvinie opakovania a zakončenia a zloží noty s časom (ligatúry spojí).
fn rozvin(prvky: &[Prvok], s: &mut Skladba) {
    let mut cas = 0u32;
    let mut i = 0;
    let mut zaciatok = 0;
    let mut prechod = 1u8;
    let mut otvorene: Vec<(u8, usize)> = Vec::new(); // ligatúry: (nota, index v s.noty)
    let mut krokov = 0;
    while i < prvky.len() && krokov < 100_000 {
        krokov += 1;
        match &prvky[i] {
            Prvok::Zvuk(noty, t, ligatura) => {
                let mut nove_otvorene = Vec::new();
                for &n in noty {
                    if let Some(pos) = otvorene.iter().position(|(m, _)| *m == n) {
                        let (_, idx) = otvorene.remove(pos);
                        s.noty[idx].dlzka += t;
                        if *ligatura {
                            nove_otvorene.push((n, idx));
                        }
                    } else {
                        s.noty.push(Nota { zaciatok: cas, dlzka: *t, nota: n });
                        if *ligatura {
                            nove_otvorene.push((n, s.noty.len() - 1));
                        }
                    }
                }
                otvorene = nove_otvorene;
                cas += t;
            }
            Prvok::Akord(a) => s.akordy.push((cas, a.clone())),
            Prvok::Ciara => {
                if s.ciary.last() != Some(&cas) {
                    s.ciary.push(cas);
                }
            }
            Prvok::ZaciatokOpakovania => {
                zaciatok = i + 1;
                prechod = 1;
            }
            Prvok::KoniecOpakovania => {
                if prechod == 1 {
                    prechod = 2;
                    if s.ciary.last() != Some(&cas) {
                        s.ciary.push(cas);
                    }
                    i = zaciatok;
                    continue;
                }
                prechod = 1;
                zaciatok = i + 1;
            }
            Prvok::Zakoncenie(n) => {
                if *n != prechod {
                    // preskočiť po ďalšie zakončenie alebo koniec opakovania
                    let mut j = i + 1;
                    while j < prvky.len()
                        && !matches!(prvky[j], Prvok::Zakoncenie(_) | Prvok::KoniecOpakovania)
                    {
                        j += 1;
                    }
                    if j < prvky.len() && matches!(prvky[j], Prvok::KoniecOpakovania) {
                        // zápis [1 … :| [2 … – v druhom prechode preskočiť aj :| a pokračovať druhým zakončením
                        j += 1;
                    }
                    i = j;
                    continue;
                }
            }
        }
        i += 1;
    }
    s.dlzka = cas;
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn noty(s: &Skladba) -> Vec<(u32, u32, u8)> {
        s.noty.iter().map(|n| (n.zaciatok, n.dlzka, n.nota)).collect()
    }

    #[test]
    fn jednoducha_stupnica() {
        let s = citaj("X:1\nT:Stupnica\nM:4/4\nL:1/4\nQ:1/4=120\nK:C\nC D E F|G2 G2|]\n").unwrap();
        assert_eq!(s.nazov, "Stupnica");
        assert_eq!((s.takt, s.tempo), ((4, 4), 120.0));
        assert_eq!(
            noty(&s),
            [(0, 480, 60), (480, 480, 62), (960, 480, 64), (1440, 480, 65), (1920, 960, 67), (2880, 960, 67)]
        );
        assert_eq!(s.dlzka, 3840);
        assert_eq!(s.nezname, 0);
    }

    #[test]
    fn tonina_posuvky_v_takte_a_oktavy() {
        // G dur: F → Fis; =F odrazí do konca taktu, za čiarou znova Fis; c' a C, oktávy
        let s = citaj("K:G\nL:1/4\nF =F F | F ^c c' C, _B|\n").unwrap();
        let v: Vec<u8> = s.noty.iter().map(|n| n.nota).collect();
        assert_eq!(v, [66, 65, 65, 66, 73, 84, 48, 70]);
        let s = citaj("K:Bb\nL:1/4\nB E e A|\n").unwrap();
        assert_eq!(s.noty.iter().map(|n| n.nota).collect::<Vec<_>>(), [70, 63, 75, 69]);
        let s = citaj("K:Dm\nL:1/4\nB c|\n").unwrap();
        assert_eq!(s.noty[0].nota, 70, "d mol má b");
        let s = citaj("K:D dor\nL:1/4\nB F|\n").unwrap();
        assert_eq!((s.noty[0].nota, s.noty[1].nota), (71, 65), "D dórska bez posuviek");
        assert!(citaj("K:Q\nC|").is_err());
    }

    #[test]
    fn dlzky_bodkovany_rytmus_triola_ligatura() {
        let s = citaj("M:4/4\nL:1/8\nK:C\nC2 D/2 E/ F// G3/2 | A>B c<d | (3efg a2- a2 |\n").unwrap();
        let d: Vec<u32> = s.noty.iter().map(|n| n.dlzka).collect();
        assert_eq!(&d[..5], &[480, 120, 120, 60, 360]);
        assert_eq!(&d[5..9], &[360, 120, 120, 360], "bodkovaný rytmus");
        assert_eq!(&d[9..12], &[160, 160, 160], "triola");
        assert_eq!(d[12], 960, "ligatúra spojí a2-a2");
        assert_eq!(s.noty.len(), 13);
        // predvolená základná dĺžka: 2/4 → 1/16
        let s = citaj("M:2/4\nK:C\nC|\n").unwrap();
        assert_eq!(s.noty[0].dlzka, 120);
    }

    #[test]
    fn opakovania_zakoncenia_akordy_suzvuky() {
        let s = citaj("L:1/4\nK:C\n|: \"C\"C D |1 E F :|2 G A |]\n").unwrap();
        let v: Vec<u8> = s.noty.iter().map(|n| n.nota).collect();
        assert_eq!(v, [60, 62, 64, 65, 60, 62, 67, 69]);
        assert_eq!(s.akordy, [(0, "C".to_string()), (1920, "C".to_string())]);
        let s = citaj("L:1/4\nK:C\nC D :| E F |\n").unwrap();
        assert_eq!(s.noty.len(), 6, "opakovanie od začiatku");
        let s = citaj("L:1/4\nK:C\n[CEG]2 [D^F]|\n").unwrap();
        assert_eq!(noty(&s), [(0, 960, 60), (0, 960, 64), (0, 960, 67), (960, 480, 62), (960, 480, 66)]);
    }

    #[test]
    fn doplnky_ozdoby_text_a_chyby() {
        let t = "X:1\nT:Tancuj\n%%orchidea-povod slovenská ľudová pieseň, vlastná úprava ORCHIDEA\n%%orchidea-profil Z S Š\n\
                 M:2/4\nL:1/8\nQ:1/4=100\nK:G\n\"G\" !trill!d .B {g}d ~B | \"D\" c A c A |\nw: ta-ncuj ta-ncuj\n";
        let s = citaj(t).unwrap();
        assert_eq!(s.doplnok("povod"), Some("slovenská ľudová pieseň, vlastná úprava ORCHIDEA"));
        assert_eq!(s.doplnok("profil"), Some("Z S Š"));
        assert_eq!(s.noty.len(), 8);
        assert_eq!(s.noty[0].nota, 74);
        assert_eq!(s.tempo, 100.0);
        assert_eq!(s.rozsah(), Some((69, 74)));
        assert_eq!(citaj("T:x\nC D").unwrap_err(), Chyba { riadok: 2, dovod: "telo pred poľom K:".into() });
        assert_eq!(citaj("T:x\n").unwrap_err().dovod, "chýba pole K:");
        assert_eq!(citaj("K:C\n^ |").unwrap_err().dovod, "posuvka bez noty");
        assert_eq!(tempo("3/8=60"), Some(90.0));
        assert_eq!(tempo("\"Allegro\" 1/4=120"), Some(120.0));
    }
}
