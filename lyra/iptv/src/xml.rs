//! **Prúdový čítač XML** podľa W3C *Extensible Markup Language (XML) 1.0, 5. vydanie* – pre program XMLTV, ktorý
//! má 50–200 MB: bajty prichádzajú po kúskoch ([`CitacXml::pridaj`]), udalosti (začiatok prvku s atribútmi,
//! koniec prvku, text) idú hneď volajúcemu a v pamäti ostáva len neúplná posledná značka alebo text.
//!
//! Čo vie (časti normy): prvky a atribúty (§3.1, mená podľa §2.3, rovnaký atribút dvakrát = chyba), preddefinované
//! entity `&lt; &gt; &amp; &quot; &apos;` a číselné odkazy `&#…;` `&#x…;` (§4.1, §4.6; odkaz na neplatný znak
//! = chyba), CDATA (§2.7), komentáre (§2.5) a pokyny na spracovanie (§2.6) sa preskočia, deklarácia XML (§2.8:
//! verzia 1.x, kódovanie), DOCTYPE sa preskočí aj s vnútornou podmnožinou, konce riadkov `\r\n` a `\r` → `\n`
//! (§2.11), normalizácia hodnoty atribútu (§3.3.3: biele znaky → medzera), jeden koreňový prvok, párovanie
//! začiatočných a koncových značiek, text mimo koreňa len biele znaky.
//!
//! **Odchýlky (vedomé, kvôli programom poskytovateľov):**
//! - neplatné UTF-8 a zakázané znaky (§2.2 Char) v texte a hodnotách atribútov sa nahradia znakom U+FFFD
//!   a spočítajú ([`CitacXml::nahradenych`]) – jeden zlý znak nemá zahodiť celý program (norma: fatálna chyba),
//! - `--` vnútri komentára sa toleruje,
//! - DTD sa nečíta: entity deklarované vo vnútornej podmnožine nie sú známe – odkaz na ne je chyba,
//! - kódovanie len UTF-8 (aj US-ASCII) a ISO-8859-1; UTF-16 a iné → chyba.
//!
//! Pamäť je ohraničená: najdlhšia jedna značka, text alebo CDATA [`NAJDLHSI_UZOL`], hĺbka [`NAJVACSIA_HLBKA`],
//! počet atribútov [`NAJVIAC_ATRIBUTOV`], celý dokument [`CitacXml::najviac_bajtov`]. Nikdy pád – zlý vstup je
//! [`Chyba::Xml`] s číslom riadka.

use std::borrow::Cow;

use crate::chyba::Chyba;

/// Najdlhšia jedna značka, text alebo CDATA (popisy relácií majú pár kB).
pub const NAJDLHSI_UZOL: usize = 1 << 20;
/// Najväčšia hĺbka vnorenia prvkov.
pub const NAJVACSIA_HLBKA: usize = 256;
/// Najviac atribútov jedného prvku.
pub const NAJVIAC_ATRIBUTOV: usize = 256;

/// Atribút prvku – hodnota po nahradení entít a normalizácii (§3.3.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Atribut<'a> {
    pub meno: &'a str,
    pub hodnota: Cow<'a, str>,
}

/// Udalosť čítača. Prázdny prvok `<a/>` dá [`Udalost::Zaciatok`] aj [`Udalost::Koniec`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Udalost<'a> {
    Zaciatok {
        meno: &'a str,
        atributy: &'a [Atribut<'a>],
    },
    Koniec {
        meno: &'a str,
    },
    /// text alebo CDATA vnútri koreňového prvku (môže prísť po častiach)
    Text(Cow<'a, str>),
}

impl Udalost<'_> {
    /// Hodnota atribútu začiatku prvku.
    pub fn atribut(&self, meno: &str) -> Option<&str> {
        match self {
            Udalost::Zaciatok { atributy, .. } => {
                atributy.iter().find(|a| a.meno == meno).map(|a| a.hodnota.as_ref())
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Faza {
    /// pred koreňovým prvkom
    Prolog,
    /// vnútri koreňového prvku
    Koren,
    /// za koreňovým prvkom
    Epilog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kodovanie {
    Utf8,
    Latin1,
}

/// Prúdový čítač XML.
#[derive(Debug)]
pub struct CitacXml {
    /// neprečítaný zvyšok (neúplná značka alebo text) – vždy UTF-8 alebo ešte neznáme kódovanie pred deklaráciou
    buf: Vec<u8>,
    zasobnik: Vec<String>,
    faza: Faza,
    /// ešte nebola prečítaná žiadna časť dokumentu (deklarácia XML smie byť len na začiatku)
    na_zaciatku: bool,
    /// začiatok dokumentu je overený (BOM UTF-8 preskočený, UTF-16 odmietnuté)
    bom_overeny: bool,
    kodovanie: Kodovanie,
    bol_doctype: bool,
    riadok: u64,
    prijatych: u64,
    nahradenych: u64,
    /// najviac bajtov celého dokumentu
    pub najviac_bajtov: u64,
}

impl Default for CitacXml {
    fn default() -> Self {
        CitacXml::novy()
    }
}

fn je_medzera(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

fn bez_medzier_na_zaciatku(b: &[u8]) -> &[u8] {
    let k = b.iter().position(|&c| !je_medzera(c)).unwrap_or(b.len());
    &b[k..]
}

/// Znak XML (§2.2 Char).
fn je_znak(c: char) -> bool {
    matches!(c as u32, 0x9 | 0xA | 0xD | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10_FFFF)
}

/// NameStartChar (§2.3).
fn je_zaciatok_mena(c: char) -> bool {
    matches!(c,
        ':' | 'A'..='Z' | '_' | 'a'..='z' | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}'
        | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}' | '\u{2070}'..='\u{218F}'
        | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}' | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}'
        | '\u{10000}'..='\u{EFFFF}')
}

/// NameChar (§2.3).
fn je_znak_mena(c: char) -> bool {
    je_zaciatok_mena(c)
        || matches!(c, '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}

/// Meno (§2.3 Name) z bajtov.
fn meno(b: &[u8]) -> Result<&str, String> {
    let t = std::str::from_utf8(b).map_err(|_| "meno nie je platné UTF-8".to_string())?;
    let mut z = t.chars();
    if z.next().is_some_and(je_zaciatok_mena) && z.all(je_znak_mena) {
        Ok(t)
    } else {
        Err(format!("neplatné meno „{}“", t.chars().take(40).collect::<String>()))
    }
}

/// Začína `b` vzorom? `None` = `b` je kratší a je začiatkom vzoru (treba ďalšie bajty).
fn zacina(b: &[u8], vzor: &[u8]) -> Option<bool> {
    if b.len() >= vzor.len() {
        Some(b.starts_with(vzor))
    } else if vzor.starts_with(b) {
        None
    } else {
        Some(false)
    }
}

/// Poloha `vzor` v `b` od `od`.
fn najdi(b: &[u8], od: usize, vzor: &[u8]) -> Option<usize> {
    if b.len() < od + vzor.len() {
        return None;
    }
    let prvy = vzor[0];
    let mut i = od;
    while let Some(k) = b[i..=b.len() - vzor.len()].iter().position(|&c| c == prvy) {
        if b[i + k..].starts_with(vzor) {
            return Some(i + k);
        }
        i += k + 1;
        if i + vzor.len() > b.len() {
            return None;
        }
    }
    None
}

fn riadkov(b: &[u8]) -> u64 {
    b.iter().filter(|&&c| c == b'\n').count() as u64
}

/// ISO-8859-1 → UTF-8 (každý bajt je znak U+0000–U+00FF).
fn latin1_do_utf8(b: &[u8], von: &mut Vec<u8>) {
    for &c in b {
        if c < 0x80 {
            von.push(c);
        } else {
            von.push(0xC0 | (c >> 6));
            von.push(0x80 | (c & 0x3F));
        }
    }
}

/// Text alebo hodnota atribútu: UTF-8 (neplatné → U+FFFD), entity a číselné odkazy (§4.6, §4.1), konce riadkov
/// (§2.11), pri atribúte biele znaky → medzera (§3.3.3), zakázané znaky → U+FFFD.
fn dekoduj<'a>(raw: &'a [u8], atribut: bool, nahradenych: &mut u64) -> Result<Cow<'a, str>, String> {
    let t: Cow<'a, str> = match std::str::from_utf8(raw) {
        Ok(t) => Cow::Borrowed(t),
        Err(_) => {
            let mut s = String::with_capacity(raw.len());
            for kus in raw.utf8_chunks() {
                s.push_str(kus.valid());
                if !kus.invalid().is_empty() {
                    s.push('\u{FFFD}');
                    *nahradenych += 1;
                }
            }
            Cow::Owned(s)
        }
    };
    let treba =
        t.bytes().any(|c| c == b'&' || c == b'\r' || (c < 0x20 && (atribut || (c != b'\n' && c != b'\t'))))
            || t.contains(['\u{FFFE}', '\u{FFFF}']);
    if !treba {
        return Ok(t);
    }
    let s: &str = &t;
    let mut v = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(c) = s[i..].chars().next() {
        match c {
            '&' => {
                let zvysok = &s[i + 1..];
                let k = zvysok
                    .char_indices()
                    .take(12)
                    .find(|&(_, z)| z == ';')
                    .map(|(k, _)| k)
                    .ok_or_else(|| "neukončený odkaz „&“ (chýba „;“)".to_string())?;
                let nazov = &zvysok[..k];
                let z = match nazov {
                    "lt" => '<',
                    "gt" => '>',
                    "amp" => '&',
                    "quot" => '"',
                    "apos" => '\'',
                    n if n.starts_with("#x") => ciselny(&n[2..], 16)?,
                    n if n.starts_with('#') => ciselny(&n[1..], 10)?,
                    n => return Err(format!("nedefinovaná entita „&{n};“")),
                };
                v.push(z);
                i += 1 + k + 1;
            }
            '\r' => {
                v.push(if atribut { ' ' } else { '\n' });
                i += 1;
                if s.as_bytes().get(i) == Some(&b'\n') {
                    i += 1;
                }
            }
            '\n' | '\t' if atribut => {
                v.push(' ');
                i += 1;
            }
            c if !je_znak(c) => {
                v.push('\u{FFFD}');
                *nahradenych += 1;
                i += c.len_utf8();
            }
            c => {
                v.push(c);
                i += c.len_utf8();
            }
        }
    }
    Ok(Cow::Owned(v))
}

/// Číselný odkaz na znak (§4.1) – musí byť platný znak XML.
fn ciselny(cislice: &str, zaklad: u32) -> Result<char, String> {
    let platne = !cislice.is_empty() && cislice.chars().all(|c| c.is_digit(zaklad));
    platne
        .then(|| u32::from_str_radix(cislice, zaklad).ok())
        .flatten()
        .and_then(char::from_u32)
        .filter(|&c| je_znak(c))
        .ok_or_else(|| {
            format!("odkaz na neplatný znak „&#{}{cislice};“", if zaklad == 16 { "x" } else { "" })
        })
}

/// Koniec začiatočnej značky `>` mimo úvodzoviek (od polohy 1).
fn koniec_znacky(b: &[u8]) -> Option<usize> {
    let mut uvodzovka = 0u8;
    for (i, &c) in b.iter().enumerate().skip(1) {
        match c {
            b'"' | b'\'' if uvodzovka == 0 => uvodzovka = c,
            c if c == uvodzovka => uvodzovka = 0,
            b'>' if uvodzovka == 0 => return Some(i),
            _ => {}
        }
    }
    None
}

/// Koniec DOCTYPE `>` (od polohy za `<!DOCTYPE`): úvodzovky, vnútorná podmnožina `[…]` a v nej komentáre.
fn koniec_doctype(b: &[u8], od: usize) -> Option<usize> {
    let mut i = od;
    let mut uvodzovka = 0u8;
    let mut podmnozina = false;
    while i < b.len() {
        let c = b[i];
        if uvodzovka != 0 {
            if c == uvodzovka {
                uvodzovka = 0;
            }
        } else if podmnozina && b[i..].starts_with(b"<!--") {
            i = najdi(b, i + 4, b"-->")? + 2;
        } else {
            match c {
                b'"' | b'\'' => uvodzovka = c,
                b'[' => podmnozina = true,
                b']' => podmnozina = false,
                b'>' if !podmnozina => return Some(i),
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// Rozloží vnútro začiatočnej značky (bez `<` a `>`): meno, atribúty, prázdny prvok.
fn znacka<'a>(t: &'a [u8], nahradenych: &mut u64) -> Result<(&'a str, Vec<Atribut<'a>>, bool), String> {
    let (t, prazdny) = match t.last() {
        Some(b'/') => (&t[..t.len() - 1], true),
        _ => (t, false),
    };
    let k = t.iter().position(|&c| je_medzera(c)).unwrap_or(t.len());
    let m = meno(&t[..k])?;
    let mut r = &t[k..];
    let mut atributy: Vec<Atribut<'a>> = Vec::new();
    loop {
        let pred = r.len();
        r = bez_medzier_na_zaciatku(r);
        if r.is_empty() {
            break;
        }
        if r.len() == pred {
            return Err("chýba medzera pred atribútom".into());
        }
        let k = r.iter().position(|&c| c == b'=' || je_medzera(c)).ok_or("atribút bez hodnoty")?;
        let am = meno(&r[..k])?;
        r = bez_medzier_na_zaciatku(&r[k..]);
        r = r.strip_prefix(b"=").ok_or("atribút bez „=“")?;
        r = bez_medzier_na_zaciatku(r);
        let q = *r.first().ok_or("atribút bez hodnoty")?;
        if q != b'"' && q != b'\'' {
            return Err(format!("hodnota atribútu {am} nie je v úvodzovkách"));
        }
        let k = r[1..].iter().position(|&c| c == q).ok_or("neukončená hodnota atribútu")?;
        let surova = &r[1..1 + k];
        if surova.contains(&b'<') {
            return Err(format!("znak „<“ v hodnote atribútu {am}"));
        }
        if atributy.iter().any(|a| a.meno == am) {
            return Err(format!("atribút {am} je v prvku dvakrát"));
        }
        if atributy.len() >= NAJVIAC_ATRIBUTOV {
            return Err(format!("prvok má viac ako {NAJVIAC_ATRIBUTOV} atribútov"));
        }
        atributy.push(Atribut { meno: am, hodnota: dekoduj(surova, true, nahradenych)? });
        r = &r[1 + k + 1..];
    }
    Ok((m, atributy, prazdny))
}

/// Pseudoatribút deklarácie XML (`version`, `encoding`).
fn pseudoatribut<'a>(t: &'a str, meno: &str) -> Option<&'a str> {
    let i = t.find(meno)?;
    let z = t[i + meno.len()..].trim_start().strip_prefix('=')?.trim_start();
    let q = z.chars().next().filter(|&c| c == '"' || c == '\'')?;
    let z = &z[1..];
    Some(&z[..z.find(q)?])
}

/// Výsledok spracovania časti vyrovnávacej pamäte: spotrebované bajty a či treba zvyšok prekódovať (ISO-8859-1).
type Spracovane = (usize, bool);

impl CitacXml {
    pub fn novy() -> CitacXml {
        CitacXml {
            buf: Vec::new(),
            zasobnik: Vec::new(),
            faza: Faza::Prolog,
            na_zaciatku: true,
            bom_overeny: false,
            kodovanie: Kodovanie::Utf8,
            bol_doctype: false,
            riadok: 1,
            prijatych: 0,
            nahradenych: 0,
            najviac_bajtov: u64::MAX,
        }
    }

    /// Riadok, na ktorom čítač práve je (od 1).
    pub fn riadok(&self) -> u64 {
        self.riadok
    }

    /// Počet znakov nahradených U+FFFD (neplatné UTF-8, zakázané znaky).
    pub fn nahradenych(&self) -> u64 {
        self.nahradenych
    }

    /// Bajty, ktoré čakajú na koniec značky alebo textu (ohraničené [`NAJDLHSI_UZOL`]).
    pub fn cakajucich(&self) -> usize {
        self.buf.len()
    }

    /// Hĺbka otvorených prvkov.
    pub fn hlbka(&self) -> usize {
        self.zasobnik.len()
    }

    fn chyba(&self, popis: impl Into<String>) -> Chyba {
        Chyba::Xml { riadok: self.riadok, popis: popis.into() }
    }

    /// Pridá ďalšie bajty dokumentu; každú celú udalosť hneď odovzdá `f` (chyba z `f` čítanie zastaví).
    pub fn pridaj(
        &mut self,
        kus: &[u8],
        f: &mut dyn FnMut(Udalost<'_>) -> Result<(), Chyba>,
    ) -> Result<(), Chyba> {
        self.prijatych += kus.len() as u64;
        if self.prijatych > self.najviac_bajtov {
            return Err(Chyba::Limit(format!("XML má viac ako {} B", self.najviac_bajtov)));
        }
        match self.kodovanie {
            Kodovanie::Utf8 => self.buf.extend_from_slice(kus),
            Kodovanie::Latin1 => latin1_do_utf8(kus, &mut self.buf),
        }
        let mut buf = std::mem::take(&mut self.buf);
        loop {
            match self.spracuj(&buf, f) {
                Ok((n, prekoduj)) => {
                    buf.drain(..n);
                    if prekoduj {
                        let mut novy = Vec::with_capacity(buf.len() + buf.len() / 8);
                        latin1_do_utf8(&buf, &mut novy);
                        buf = novy;
                        continue;
                    }
                }
                Err(e) => {
                    self.buf = buf;
                    return Err(e);
                }
            }
            break;
        }
        self.buf = buf;
        if self.buf.len() > NAJDLHSI_UZOL {
            return Err(Chyba::Limit(format!(
                "značka alebo text dlhší ako {NAJDLHSI_UZOL} B (riadok {})",
                self.riadok
            )));
        }
        Ok(())
    }

    /// Koniec dokumentu: koreňový prvok musí byť uzavretý a za ním len biele znaky, komentáre a pokyny.
    pub fn dokonci(&mut self) -> Result<(), Chyba> {
        if !self.buf.iter().all(|&c| je_medzera(c)) {
            return Err(self.chyba("dokument končí uprostred značky alebo textu"));
        }
        match self.faza {
            Faza::Prolog => Err(self.chyba("dokument nemá koreňový prvok")),
            Faza::Koren => Err(self.chyba(format!(
                "dokument končí bez uzavretia prvku <{}>",
                self.zasobnik.last().map_or("", String::as_str)
            ))),
            Faza::Epilog => Ok(()),
        }
    }

    /// Spracuje celé značky a texty v `b`; vráti spotrebované bajty.
    fn spracuj(
        &mut self,
        b: &[u8],
        f: &mut dyn FnMut(Udalost<'_>) -> Result<(), Chyba>,
    ) -> Result<Spracovane, Chyba> {
        let mut i = 0;
        if !self.bom_overeny {
            match zacina(b, &[0xEF, 0xBB, 0xBF]) {
                None => return Ok((0, false)),
                Some(true) => i = 3,
                Some(false) => {}
            }
            self.bom_overeny = true;
            if b[i..].starts_with(&[0xFE, 0xFF])
                || b[i..].starts_with(&[0xFF, 0xFE])
                || b[i..].starts_with(&[0, b'<'])
                || b[i..].starts_with(&[b'<', 0])
            {
                return Err(self.chyba("kódovanie UTF-16 nie je podporované"));
            }
        }
        while i < b.len() {
            let z = &b[i..];
            if z[0] != b'<' {
                // text po ďalšiu značku
                let Some(k) = z.iter().position(|&c| c == b'<') else { break };
                self.text(&z[..k], f)?;
                self.riadok += riadkov(&z[..k]);
                self.na_zaciatku = false;
                i += k;
                continue;
            }
            let Some(&druhy) = z.get(1) else { break };
            let spotrebovane = match druhy {
                b'/' => {
                    let Some(k) = z.iter().position(|&c| c == b'>') else { break };
                    self.koncova(&z[2..k], f)?;
                    k + 1
                }
                b'?' => {
                    let Some(k) = najdi(z, 2, b"?>") else { break };
                    if self.pokyn(&z[2..k])? {
                        self.riadok += riadkov(&z[..k]);
                        self.na_zaciatku = false;
                        return Ok((i + k + 2, true));
                    }
                    k + 2
                }
                b'!' => {
                    let (komentar, cdata, doctype) =
                        (zacina(z, b"<!--"), zacina(z, b"<![CDATA["), zacina(z, b"<!DOCTYPE"));
                    if komentar.is_none() || cdata.is_none() || doctype.is_none() {
                        break;
                    }
                    if komentar == Some(true) {
                        let Some(k) = najdi(z, 4, b"-->") else { break };
                        k + 3
                    } else if cdata == Some(true) {
                        let Some(k) = najdi(z, 9, b"]]>") else { break };
                        if self.faza != Faza::Koren {
                            return Err(self.chyba("CDATA mimo koreňového prvku"));
                        }
                        let t = dekoduj_cdata(&z[9..k], &mut self.nahradenych);
                        f(Udalost::Text(t))?;
                        k + 3
                    } else if doctype == Some(true) {
                        let Some(k) = koniec_doctype(z, 9) else { break };
                        if self.faza != Faza::Prolog || self.bol_doctype {
                            return Err(self.chyba("DOCTYPE smie byť len raz a pred koreňovým prvkom"));
                        }
                        self.bol_doctype = true;
                        k + 1
                    } else {
                        return Err(self.chyba("neznáma značka „<!“"));
                    }
                }
                _ => {
                    let Some(k) = koniec_znacky(z) else { break };
                    self.zaciatocna(&z[1..k], f)?;
                    k + 1
                }
            };
            self.riadok += riadkov(&z[..spotrebovane]);
            self.na_zaciatku = false;
            i += spotrebovane;
        }
        Ok((i, false))
    }

    fn text(&mut self, t: &[u8], f: &mut dyn FnMut(Udalost<'_>) -> Result<(), Chyba>) -> Result<(), Chyba> {
        if self.faza != Faza::Koren {
            if t.iter().all(|&c| je_medzera(c)) {
                return Ok(());
            }
            return Err(self.chyba("text mimo koreňového prvku"));
        }
        if najdi(t, 0, b"]]>").is_some() {
            return Err(self.chyba("„]]>“ v texte (§2.4)"));
        }
        let mut n = self.nahradenych;
        let d = dekoduj(t, false, &mut n).map_err(|e| self.chyba(e))?;
        self.nahradenych = n;
        f(Udalost::Text(d))
    }

    fn zaciatocna(
        &mut self,
        t: &[u8],
        f: &mut dyn FnMut(Udalost<'_>) -> Result<(), Chyba>,
    ) -> Result<(), Chyba> {
        if self.faza == Faza::Epilog {
            return Err(self.chyba("druhý koreňový prvok"));
        }
        let mut n = self.nahradenych;
        let (m, atributy, prazdny) = znacka(t, &mut n).map_err(|e| self.chyba(e))?;
        self.nahradenych = n;
        if self.zasobnik.len() >= NAJVACSIA_HLBKA {
            return Err(Chyba::Limit(format!(
                "XML je vnorené hlbšie ako {NAJVACSIA_HLBKA} (riadok {})",
                self.riadok
            )));
        }
        self.faza = Faza::Koren;
        f(Udalost::Zaciatok { meno: m, atributy: &atributy })?;
        if prazdny {
            f(Udalost::Koniec { meno: m })?;
            if self.zasobnik.is_empty() {
                self.faza = Faza::Epilog;
            }
        } else {
            self.zasobnik.push(m.to_string());
        }
        Ok(())
    }

    fn koncova(
        &mut self,
        t: &[u8],
        f: &mut dyn FnMut(Udalost<'_>) -> Result<(), Chyba>,
    ) -> Result<(), Chyba> {
        let k = t.iter().rposition(|&c| !je_medzera(c)).map_or(0, |k| k + 1);
        let m = meno(&t[..k]).map_err(|e| self.chyba(e))?;
        match self.zasobnik.last() {
            Some(otvoreny) if otvoreny == m => {}
            Some(otvoreny) => {
                return Err(self.chyba(format!("koncová značka </{m}> nepatrí k <{otvoreny}>")));
            }
            None => return Err(self.chyba(format!("koncová značka </{m}> bez začiatku"))),
        }
        self.zasobnik.pop();
        f(Udalost::Koniec { meno: m })?;
        if self.zasobnik.is_empty() {
            self.faza = Faza::Epilog;
        }
        Ok(())
    }

    /// Pokyn na spracovanie `<?…?>` (vnútro bez `<?` a `?>`); deklarácia XML na začiatku nastaví kódovanie.
    /// Vráti `true`, keď treba zvyšok prekódovať z ISO-8859-1.
    fn pokyn(&mut self, t: &[u8]) -> Result<bool, Chyba> {
        let k = t.iter().position(|&c| je_medzera(c)).unwrap_or(t.len());
        let ciel = meno(&t[..k]).map_err(|e| self.chyba(e))?;
        if !ciel.eq_ignore_ascii_case("xml") {
            return Ok(false);
        }
        if ciel != "xml" || !self.na_zaciatku {
            return Err(self.chyba("deklarácia XML smie byť len na začiatku dokumentu"));
        }
        let t = std::str::from_utf8(&t[k..]).map_err(|_| self.chyba("deklarácia XML nie je ASCII"))?;
        let verzia = pseudoatribut(t, "version").ok_or_else(|| self.chyba("deklarácia XML bez verzie"))?;
        let platna =
            verzia.strip_prefix("1.").is_some_and(|z| !z.is_empty() && z.bytes().all(|c| c.is_ascii_digit()));
        if !platna {
            return Err(self.chyba(format!("nepodporovaná verzia XML {verzia}")));
        }
        let Some(kod) = pseudoatribut(t, "encoding") else { return Ok(false) };
        match kod.to_ascii_lowercase().as_str() {
            "utf-8" | "utf8" | "us-ascii" | "ascii" => Ok(false),
            "iso-8859-1" | "iso8859-1" | "latin1" | "latin-1" | "l1" => {
                self.kodovanie = Kodovanie::Latin1;
                Ok(true)
            }
            _ => Err(self.chyba(format!("nepodporované kódovanie „{kod}“ (len UTF-8 a ISO-8859-1)"))),
        }
    }
}

/// CDATA: obsah bez entít, len konce riadkov (§2.11) a neplatné znaky → U+FFFD.
fn dekoduj_cdata<'a>(raw: &'a [u8], nahradenych: &mut u64) -> Cow<'a, str> {
    let mut v = String::new();
    let t = match std::str::from_utf8(raw) {
        Ok(t) => Cow::Borrowed(t),
        Err(_) => {
            for kus in raw.utf8_chunks() {
                v.push_str(kus.valid());
                if !kus.invalid().is_empty() {
                    v.push('\u{FFFD}');
                    *nahradenych += 1;
                }
            }
            Cow::Owned(std::mem::take(&mut v))
        }
    };
    if !t.chars().any(|c| c == '\r' || !je_znak(c)) {
        return t;
    }
    let mut z = t.chars().peekable();
    while let Some(c) = z.next() {
        match c {
            '\r' => {
                v.push('\n');
                if z.peek() == Some(&'\n') {
                    z.next();
                }
            }
            c if !je_znak(c) => {
                v.push('\u{FFFD}');
                *nahradenych += 1;
            }
            c => v.push(c),
        }
    }
    Cow::Owned(v)
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Udalosti ako text: `<meno a=hodnota>`, `</meno>`, `"text"` (susedné texty spojené).
    fn udalosti(xml: &[u8], kusok: usize) -> Result<Vec<String>, Chyba> {
        let mut c = CitacXml::novy();
        let mut v: Vec<String> = Vec::new();
        let mut f = |u: Udalost<'_>| {
            match u {
                Udalost::Zaciatok { meno, atributy } => {
                    let a: String = atributy.iter().map(|a| format!(" {}={}", a.meno, a.hodnota)).collect();
                    v.push(format!("<{meno}{a}>"));
                }
                Udalost::Koniec { meno } => v.push(format!("</{meno}>")),
                Udalost::Text(t) => match v.last_mut() {
                    Some(p) if p.starts_with('"') => {
                        p.pop();
                        p.push_str(&t);
                        p.push('"');
                    }
                    _ => v.push(format!("\"{t}\"")),
                },
            }
            Ok(())
        };
        for k in xml.chunks(kusok.max(1)) {
            c.pridaj(k, &mut f)?;
        }
        c.dokonci()?;
        Ok(v)
    }

    #[test]
    fn prvky_atributy_entity_cdata() {
        let xml = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<!DOCTYPE tv SYSTEM \"xmltv.dtd\" [\n<!ENTITY x \"]>\">\n<!-- ] > -->\n]>\n\
<!-- komentár -- s pomlčkami -->\n<tv a='1' b=\"x &amp; y &lt;&gt; &quot;&apos; &#65;&#x10D;\tz\r\nw\">\
<p/>text &amp;&#x1F600;\r\nďalej<![CDATA[<surové> & ]]]]><![CDATA[>]]><?pokyn nič?><q   r = \"s\" /></tv  >\n<!-- koniec -->\n";
        let ocakavane = [
            "<tv a=1 b=x & y <> \"' Ač z w>",
            "<p>",
            "</p>",
            "\"text &😀\nďalej<surové> & ]]>\"",
            "<q r=s>",
            "</q>",
            "</tv>",
        ];
        for kusok in [1, 2, 3, 7, 64, 10_000] {
            assert_eq!(udalosti(xml.as_bytes(), kusok).unwrap(), ocakavane, "kúsky po {kusok} B");
        }
    }

    #[test]
    fn chyby_su_chyby_nie_pad() {
        let zle: &[&str] = &[
            "",
            "   ",
            "<a>",
            "<a></b>",
            "</a>",
            "<a/><b/>",
            "text<a/>",
            "<a/>text",
            "<a b=c/>",
            "<a b='1' b='2'/>",
            "<a b='<'/>",
            "<a>&nbsp;</a>",
            "<a>&#0;</a>",
            "<a>&#xD800;</a>",
            "<a>& </a>",
            "<a>]]></a>",
            "<1a/>",
            "<a b='1'c='2'/>",
            "<a/><?xml version='1.0'?>",
            " <?xml version='1.0'?><a/>",
            "<?xml version='2.0'?><a/>",
            "<?xml version='1.0' encoding='windows-1250'?><a/>",
            "<![CDATA[x]]><a/>",
            "<a/><!DOCTYPE a>",
            "<!DOCTYPE a><!DOCTYPE a><a/>",
            "<!x><a/>",
            "<a><!-- neukončený </a>",
            "\u{feff}\u{feff}<a/>",
        ];
        for x in zle {
            for kusok in [1, 5, 1000] {
                assert!(udalosti(x.as_bytes(), kusok).is_err(), "{x:?} po {kusok} B");
            }
        }
        // UTF-16 a riadok chyby
        assert!(udalosti(&[0xFF, 0xFE, b'<', 0], 4).is_err());
        let e = udalosti(b"<a>\n\n<b></c></a>", 3).unwrap_err();
        assert!(matches!(&e, Chyba::Xml { riadok: 3, .. }), "{e:?}");
    }

    #[test]
    fn neplatne_znaky_nahradene_a_latin1() {
        let mut c = CitacXml::novy();
        let mut texty = String::new();
        let mut f = |u: Udalost<'_>| {
            match u {
                Udalost::Text(t) => texty.push_str(&t),
                Udalost::Zaciatok { atributy, .. } => {
                    for a in atributy {
                        texty.push_str(&a.hodnota);
                    }
                }
                _ => {}
            }
            Ok(())
        };
        c.pridaj(b"<a x='\x01'>z\xFFl\x0Bo<![CDATA[\x02]]></a>", &mut f).unwrap();
        c.dokonci().unwrap();
        assert_eq!(texty, "\u{FFFD}z\u{FFFD}l\u{FFFD}o\u{FFFD}");
        assert_eq!(c.nahradenych(), 4);
        // ISO-8859-1: deklarácia a zvyšok v tom istom kúsku aj v ďalšom
        for kusok in [1, 4, 100] {
            let xml = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><a b=\"\xE1\">\xC1 \xE9</a>";
            let v = udalosti(xml, kusok).unwrap();
            assert_eq!(v, ["<a b=á>", "\"Á é\"", "</a>"], "po {kusok} B");
        }
    }

    #[test]
    fn limity() {
        let mut c = CitacXml::novy();
        let mut f = |_: Udalost<'_>| Ok(());
        c.pridaj(b"<a>", &mut f).unwrap();
        let dlhy = vec![b'x'; NAJDLHSI_UZOL + 10];
        assert!(matches!(c.pridaj(&dlhy, &mut f), Err(Chyba::Limit(_))));
        let mut c = CitacXml::novy();
        let hlboko = "<a>".repeat(NAJVACSIA_HLBKA + 1);
        assert!(matches!(c.pridaj(hlboko.as_bytes(), &mut f), Err(Chyba::Limit(_))));
        let mut c = CitacXml::novy();
        c.najviac_bajtov = 10;
        assert!(matches!(c.pridaj(b"<a>0123456789</a>", &mut f), Err(Chyba::Limit(_))));
        let atr: String = (0..=NAJVIAC_ATRIBUTOV).map(|i| format!(" a{i}='1'")).collect();
        assert!(udalosti(format!("<a{atr}/>").as_bytes(), 100).is_err());
        // chyba príjemcu zastaví čítanie
        let mut c = CitacXml::novy();
        let mut g = |_: Udalost<'_>| Err(Chyba::Odpoved("stop".into()));
        assert!(matches!(c.pridaj(b"<a/>", &mut g), Err(Chyba::Odpoved(_))));
    }

    #[test]
    fn hladanie() {
        assert_eq!(najdi(b"ab-->c", 0, b"-->"), Some(2));
        assert_eq!(najdi(b"a--", 0, b"-->"), None);
        assert_eq!(najdi(b"-->", 1, b"-->"), None);
        assert_eq!(zacina(b"<!-", b"<!--"), None);
        assert_eq!(zacina(b"<!x", b"<!--"), Some(false));
        assert_eq!(koniec_doctype(b"<!DOCTYPE a [<!-- ]> -->]>", 9), Some(25));
    }
}
