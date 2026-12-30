//! Rádiá LÝRY (H430, vlákno D) – zoznam staníc pre záložku Rádiá.
//!
//! Zabudovaný štartovací zoznam `STANICE.TXT` vzniká v CI z kurátorského zoznamu `KURATOR.TXT`
//! (`nastroje/radia_zoznam.py`, `.github/workflows/udaje-radia.yml`): každú adresu overila sonda a chýbajúce
//! adresy pochádzajú z adresára Radio Browser (údaje sú voľné dielo). Krabička adresár nevolá – žiadne
//! počítadlo kliknutí ani hlasy (rozhodnutie vlastníka, `claude/plan-25-12-fable-body.md`).
//!
//! Riadok zoznamu: `id|meno|krajina|skupiny|vlajky|kodek|tok|hls|adresa`; riadky s `#` sú poznámky.
//! Tento balík len číta text – sieť, súbory a obrazovku má správca systému KLÍČ.

mod sankcie;
pub mod zostavenie;

pub use sankcie::je_sankcionovana;

/// Zabudovaný štartovací zoznam (vytvorený v CI, overený sondou).
pub const ZABUDOVANY: &str = include_str!("../STANICE.TXT");

/// Najviac obľúbených staníc (prvých deväť má číslice 1–9 na diaľkovom ovládači).
pub const NAJVIAC_OBLUBENYCH: usize = 30;

/// Skupina stanice: krajina (Slovensko, Česko) alebo téma.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Skupina {
    Sk,
    Cz,
    Vazna,
    Jazz,
    Relax,
    Detske,
    Spravy,
    Vesmir,
    Svet,
    Pop,
}

impl Skupina {
    /// Všetky skupiny v poradí zobrazenia.
    pub const VSETKY: [Skupina; 10] = [
        Skupina::Sk,
        Skupina::Cz,
        Skupina::Vazna,
        Skupina::Jazz,
        Skupina::Relax,
        Skupina::Detske,
        Skupina::Spravy,
        Skupina::Vesmir,
        Skupina::Svet,
        Skupina::Pop,
    ];

    /// Témy (bez krajín) – priečinok Témy v záložke Rádiá.
    pub const TEMY: [Skupina; 8] = [
        Skupina::Vazna,
        Skupina::Jazz,
        Skupina::Relax,
        Skupina::Detske,
        Skupina::Spravy,
        Skupina::Vesmir,
        Skupina::Svet,
        Skupina::Pop,
    ];

    /// Kód v zozname staníc (`sk`, `vazna` …).
    pub fn kod(self) -> &'static str {
        match self {
            Skupina::Sk => "sk",
            Skupina::Cz => "cz",
            Skupina::Vazna => "vazna",
            Skupina::Jazz => "jazz",
            Skupina::Relax => "relax",
            Skupina::Detske => "detske",
            Skupina::Spravy => "spravy",
            Skupina::Vesmir => "vesmir",
            Skupina::Svet => "svet",
            Skupina::Pop => "pop",
        }
    }

    pub fn z_kodu(kod: &str) -> Option<Skupina> {
        Skupina::VSETKY.into_iter().find(|s| s.kod() == kod)
    }
}

/// Formát prúdu, ktorý prehrávač živého prúdu (`klic --prehraj --prud`) vie hrať.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kodek {
    Mp3,
    Aac,
    Opus,
    OggFlac,
    /// HLS (zoznam úsekov; v úsekoch spravidla AAC).
    Hls,
}

impl Kodek {
    /// Kód v zozname staníc.
    pub fn kod(self) -> &'static str {
        match self {
            Kodek::Mp3 => "mp3",
            Kodek::Aac => "aac",
            Kodek::Opus => "opus",
            Kodek::OggFlac => "oggflac",
            Kodek::Hls => "hls",
        }
    }

    pub fn z_kodu(kod: &str) -> Option<Kodek> {
        Some(match kod {
            "mp3" => Kodek::Mp3,
            "aac" => Kodek::Aac,
            "opus" => Kodek::Opus,
            "oggflac" => Kodek::OggFlac,
            "hls" => Kodek::Hls,
            _ => return None,
        })
    }

    /// Krátke označenie na obrazovke.
    pub fn nazov(self) -> &'static str {
        match self {
            Kodek::Mp3 => "MP3",
            Kodek::Aac => "AAC",
            Kodek::Opus => "Opus",
            Kodek::OggFlac => "FLAC",
            Kodek::Hls => "HLS",
        }
    }
}

/// Vlajky stanice z kurátorského zoznamu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vlajky(u8);

impl Vlajky {
    pub const VEREJNOPRAVNE: Vlajky = Vlajky(1);
    pub const BEZ_REKLAMY: Vlajky = Vlajky(2);
    pub const CISTA_HUDBA: Vlajky = Vlajky(4);
    /// Podporovaná poslucháčmi.
    pub const POSLUCHACI: Vlajky = Vlajky(8);

    pub fn ma(self, vlajka: Vlajky) -> bool {
        self.0 & vlajka.0 == vlajka.0
    }

    /// Vlajky spolu s ďalšou.
    pub fn s(self, vlajka: Vlajky) -> Vlajky {
        Vlajky(self.0 | vlajka.0)
    }

    /// Kódy vlajok oddelené čiarkou (poradie ako v zozname).
    pub fn kody(self) -> String {
        [
            (Vlajky::VEREJNOPRAVNE, "verejnopravne"),
            (Vlajky::BEZ_REKLAMY, "bez-reklamy"),
            (Vlajky::CISTA_HUDBA, "cista-hudba"),
            (Vlajky::POSLUCHACI, "posluchaci"),
        ]
        .iter()
        .filter(|(v, _)| self.ma(*v))
        .map(|(_, k)| *k)
        .collect::<Vec<_>>()
        .join(",")
    }

    fn z_kodu(kod: &str) -> Option<Vlajky> {
        Some(match kod {
            "verejnopravne" => Vlajky::VEREJNOPRAVNE,
            "bez-reklamy" => Vlajky::BEZ_REKLAMY,
            "cista-hudba" => Vlajky::CISTA_HUDBA,
            "posluchaci" => Vlajky::POSLUCHACI,
            _ => return None,
        })
    }
}

/// Jedna stanica zo zoznamu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stanica {
    pub id: String,
    pub meno: String,
    /// Kód krajiny ISO 3166-1 alpha-2 (veľké písmená).
    pub krajina: String,
    pub skupiny: Vec<Skupina>,
    pub vlajky: Vlajky,
    pub kodek: Kodek,
    /// Dátový tok v kb/s podľa sondy alebo adresára (0 = neznámy).
    pub tok: u16,
    pub adresa: String,
}

impl Stanica {
    pub fn hls(&self) -> bool {
        self.kodek == Kodek::Hls
    }

    pub fn v_skupine(&self, skupina: Skupina) -> bool {
        self.skupiny.contains(&skupina)
    }

    /// Hodnotenie kvality zvuku 1–5 podľa formátu a dátového toku.
    ///
    /// Hrubý odhad (hypotéza, overí sa počúvaním): AAC dosahuje pri rovnakom toku vyššiu kvalitu ako MP3,
    /// preto má prah 128 kb/s tam, kde MP3 má 256 kb/s; bezstratový FLAC má vždy 5. Neznámy tok = 3.
    pub fn hodnotenie(&self) -> u8 {
        let t = self.tok;
        match self.kodek {
            Kodek::OggFlac => 5,
            _ if t == 0 => 3,
            Kodek::Opus => match t {
                96.. => 5,
                64.. => 4,
                _ => 3,
            },
            Kodek::Aac | Kodek::Hls => match t {
                128.. => 5,
                96.. => 4,
                64.. => 3,
                _ => 2,
            },
            Kodek::Mp3 => match t {
                256.. => 5,
                192.. => 4,
                128.. => 3,
                _ => 2,
            },
        }
    }

    /// Riadok zoznamu staníc (`id|meno|krajina|skupiny|vlajky|kodek|tok|hls|adresa`) – opak [`Zoznam::citaj`].
    pub fn riadok(&self) -> String {
        let skupiny: Vec<&str> = self.skupiny.iter().map(|s| s.kod()).collect();
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.id,
            self.meno.replace('|', "/"),
            self.krajina,
            skupiny.join(","),
            self.vlajky.kody(),
            self.kodek.kod(),
            self.tok,
            u8::from(self.hls()),
            self.adresa
        )
    }

    /// Popis pod menom: formát a tok („AAC 192 kb/s“).
    pub fn popis(&self) -> String {
        if self.tok == 0 {
            self.kodek.nazov().to_string()
        } else {
            format!("{} {} kb/s", self.kodek.nazov(), self.tok)
        }
    }
}

/// Prečo riadok zoznamu neprešiel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dovod {
    PocetPoli,
    Id,
    Meno,
    Krajina,
    Skupina,
    Vlajka,
    Kodek,
    Tok,
    Adresa,
    DvojiteId,
    /// Médium zo sankčného zoznamu EÚ (nariadenie 833/2014, príloha XV) – zámerne skryté.
    Sankcie,
}

/// Výsledok čítania zoznamu: prijaté stanice a zamietnuté riadky (číslo riadku od 1, dôvod).
#[derive(Clone, Debug, Default)]
pub struct Zoznam {
    stanice: Vec<Stanica>,
    zamietnute: Vec<(usize, Dovod)>,
}

impl Zoznam {
    /// Prečíta zoznam staníc. Zlý riadok preskočí (a zapíše do [`Zoznam::zamietnute`]), zvyšok ostáva.
    pub fn citaj(text: &str) -> Zoznam {
        let mut z = Zoznam::default();
        for (i, riadok) in text.lines().enumerate() {
            let riadok = riadok.trim();
            if riadok.is_empty() || riadok.starts_with('#') {
                continue;
            }
            match citaj_riadok(riadok) {
                Ok(s) if z.najdi(&s.id).is_some() => z.zamietnute.push((i + 1, Dovod::DvojiteId)),
                Ok(s) => z.stanice.push(s),
                Err(d) => z.zamietnute.push((i + 1, d)),
            }
        }
        z
    }

    /// Zabudovaný štartovací zoznam.
    pub fn zabudovany() -> Zoznam {
        Zoznam::citaj(ZABUDOVANY)
    }

    pub fn stanice(&self) -> &[Stanica] {
        &self.stanice
    }

    pub fn zamietnute(&self) -> &[(usize, Dovod)] {
        &self.zamietnute
    }

    pub fn najdi(&self, id: &str) -> Option<&Stanica> {
        self.stanice.iter().find(|s| s.id == id)
    }

    /// Stanice skupiny v poradí zoznamu (kurátor ich zoradil: verejnoprávne najprv).
    pub fn v_skupine(&self, skupina: Skupina) -> Vec<&Stanica> {
        self.stanice.iter().filter(|s| s.v_skupine(skupina)).collect()
    }

    /// Témy, v ktorých je aspoň jedna stanica.
    pub fn neprazdne_temy(&self) -> Vec<Skupina> {
        Skupina::TEMY.into_iter().filter(|&t| self.stanice.iter().any(|s| s.v_skupine(t))).collect()
    }

    /// Obľúbené stanice v poradí obľúbených (id, ktoré v zozname už nie je, sa preskočí).
    pub fn oblubene<'a>(&'a self, pamat: &Pamat) -> Vec<&'a Stanica> {
        pamat.oblubene().iter().filter_map(|id| self.najdi(id)).collect()
    }
}

fn citaj_riadok(riadok: &str) -> Result<Stanica, Dovod> {
    let p: Vec<&str> = riadok.split('|').map(str::trim).collect();
    let [id, meno, krajina, skupiny, vlajky, kodek, tok, hls, adresa] = p[..] else {
        return Err(Dovod::PocetPoli);
    };
    if id.is_empty()
        || id.len() > 40
        || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(Dovod::Id);
    }
    if meno.is_empty() || meno.chars().count() > 80 || meno.chars().any(char::is_control) {
        return Err(Dovod::Meno);
    }
    if krajina.len() != 2 || !krajina.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(Dovod::Krajina);
    }
    let skupiny: Vec<Skupina> = skupiny
        .split(',')
        .filter(|k| !k.is_empty())
        .map(|k| Skupina::z_kodu(k).ok_or(Dovod::Skupina))
        .collect::<Result<_, _>>()?;
    if skupiny.is_empty() {
        return Err(Dovod::Skupina);
    }
    let mut v = Vlajky::default();
    for k in vlajky.split(',').filter(|k| !k.is_empty()) {
        v.0 |= Vlajky::z_kodu(k).ok_or(Dovod::Vlajka)?.0;
    }
    let kodek = Kodek::z_kodu(kodek).ok_or(Dovod::Kodek)?;
    if (hls == "1") != (kodek == Kodek::Hls) || !matches!(hls, "0" | "1") {
        return Err(Dovod::Kodek);
    }
    let tok: u16 = tok.parse().map_err(|_| Dovod::Tok)?;
    let spravna = (adresa.starts_with("https://") || adresa.starts_with("http://"))
        && adresa.len() <= 512
        && !adresa.bytes().any(|b| b <= b' ' || b == 0x7f);
    if !spravna {
        return Err(Dovod::Adresa);
    }
    if je_sankcionovana(meno, krajina, adresa) {
        return Err(Dovod::Sankcie);
    }
    Ok(Stanica {
        id: id.to_string(),
        meno: meno.to_string(),
        krajina: krajina.to_string(),
        skupiny,
        vlajky: v,
        kodek,
        tok,
        adresa: adresa.to_string(),
    })
}

/// Názov práve hranej skladby z riadku prehrávača `PRUD_SKLADBA nazov=<zakódovaný text>` (ICY; zakódovanie ako
/// v odkaze – RFC 3986 §2.1). Riadiace znaky preč, najviac 120 znakov; iný riadok alebo prázdny názov = `None`.
pub fn nazov_skladby(riadok: &str) -> Option<String> {
    let t = riadok.trim().strip_prefix("PRUD_SKLADBA nazov=")?;
    let b = t.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: Option<&u8>| c.and_then(|&c| (c as char).to_digit(16));
        match (b[i], hex(b.get(i + 1)), hex(b.get(i + 2))) {
            (b'%', Some(h), Some(l)) => {
                v.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, _, _) => {
                v.push(c);
                i += 1;
            }
        }
    }
    let n: String = String::from_utf8_lossy(&v).chars().filter(|c| !c.is_control()).take(120).collect();
    let n = n.trim();
    (!n.is_empty()).then(|| n.to_string())
}

/// Susedná stanica pri prepínaní CH+ (`krok` = +1) a CH− (`krok` = −1) v rámci zoznamu, ktorý sa práve hrá;
/// za poslednou ide prvá. Neznáme id = prvá stanica.
pub fn susedna<'a>(stanice: &[&'a Stanica], id: &str, krok: i32) -> Option<&'a Stanica> {
    let n = stanice.len() as i64;
    if n == 0 {
        return None;
    }
    let Some(i) = stanice.iter().position(|s| s.id == id) else {
        return Some(stanice[0]);
    };
    Some(stanice[(i as i64 + i64::from(krok)).rem_euclid(n) as usize])
}

/// Pamäť rádií na krabičke: obľúbené stanice, posledná hraná stanica a prepínač ladenia 432 Hz (H433).
///
/// Súbor: riadky `posledna=<id>` a `oblubena=<id>` (poradie obľúbených = poradie riadkov), `ladenie=432`
/// (bez riadku = 440 Hz, predvolené – rozhodnutie vlastníka 25. 12.).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pamat {
    posledna: Option<String>,
    oblubene: Vec<String>,
    ladenie_432: bool,
}

impl Pamat {
    pub fn citaj(text: &str) -> Pamat {
        let mut p = Pamat::default();
        for riadok in text.lines().map(str::trim) {
            let Some((kluc, hodnota)) = riadok.split_once('=') else {
                continue;
            };
            let id = hodnota.trim();
            if id.is_empty() || id.len() > 40 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                continue;
            }
            match kluc.trim() {
                "posledna" => p.posledna = Some(id.to_string()),
                "ladenie" => p.ladenie_432 = id == "432",
                "oblubena" if !p.je_oblubena(id) && p.oblubene.len() < NAJVIAC_OBLUBENYCH => {
                    p.oblubene.push(id.to_string());
                }
                _ => {}
            }
        }
        p
    }

    pub fn zapis(&self) -> String {
        let mut t = String::from("# LÝRA – rádiá: posledná stanica a obľúbené (poradie = číslice 1–9)\n");
        if let Some(id) = &self.posledna {
            t.push_str(&format!("posledna={id}\n"));
        }
        for id in &self.oblubene {
            t.push_str(&format!("oblubena={id}\n"));
        }
        if self.ladenie_432 {
            t.push_str("ladenie=432\n");
        }
        t
    }

    /// H433: hrá LÝRA (hudba aj rádiá) preladená na 432 Hz?
    pub fn ladenie_432(&self) -> bool {
        self.ladenie_432
    }

    pub fn nastav_ladenie_432(&mut self, zapnute: bool) {
        self.ladenie_432 = zapnute;
    }

    pub fn posledna(&self) -> Option<&str> {
        self.posledna.as_deref()
    }

    pub fn nastav_poslednu(&mut self, id: &str) {
        self.posledna = Some(id.to_string());
    }

    pub fn oblubene(&self) -> &[String] {
        &self.oblubene
    }

    pub fn je_oblubena(&self, id: &str) -> bool {
        self.oblubene.iter().any(|o| o == id)
    }

    /// Pridá alebo odoberie obľúbenú stanicu; vráti, či je po zmene obľúbená. Plný zoznam nič nepridá.
    pub fn prepni_oblubenu(&mut self, id: &str) -> bool {
        if let Some(i) = self.oblubene.iter().position(|o| o == id) {
            self.oblubene.remove(i);
            false
        } else if self.oblubene.len() < NAJVIAC_OBLUBENYCH {
            self.oblubene.push(id.to_string());
            true
        } else {
            false
        }
    }

    /// Obľúbená stanica na číslici 1–9.
    pub fn na_cislici(&self, cislica: u8) -> Option<&str> {
        match cislica {
            1..=9 => self.oblubene.get(usize::from(cislica - 1)).map(String::as_str),
            _ => None,
        }
    }
}

#[cfg(test)]
mod skusky;
#[cfg(test)]
mod skusky_zostavenia;
