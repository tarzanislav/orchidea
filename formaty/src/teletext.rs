//! **Teletextové titulky** (strana 888 a podobné) z televízneho vysielania vlastným kódom: riadky teletextu z paketu
//! DVB → strana s titulkami → text s farbami.
//!
//! **Zdroj:** normy ETSI EN 300 472 V1.4.1 (teletext v DVB) a ETSI EN 300 706 V1.2.1 (kódovanie, hlavička strany,
//! riadiace znaky, doplnky X/26), voľne dostupné na etsi.org. Cudzí kód sa nečítal.
//!
//! **Ako to funguje:** vysielanie posiela po riadkoch dokola všetky strany. Riadok 0 je hlavička: začne svoju stranu
//! a zároveň ukončí predošlú. Titulky sú strana s príznakom „titulky“; jej text je v rámčekoch (Start Box, End Box),
//! ostatné sa nekreslí. Písmená s mäkčeňom a dĺžňom, ktoré nie sú v národnej sade, prídu zvlášť v doplnkoch X/26.
//!
//! **Hranice a predpoklady:**
//! - sady znakov: latinka (západná a stredná Európa, turečtina); cyrilika, gréčtina a arabčina nie;
//! - región sady (rovnaké číslo národnej voľby znamená inde iný jazyk) sa vyberá podľa jazyka stopy, doplnky X/28
//!   a M/29 sa nečítajú;
//! - znaky národných sád a sady G2 sú v norme len ako obrázky; tabuľky tu overil nezávislý dekodér
//!   (`pc/prehravanie/nastroje/teletext_rozhodca.py`).

/// Dĺžka jedného riadka vo vysielaní bez čísla riadka obrazu.
const DLZKA: usize = 0x2C;
const STLPCOV: usize = 40;
/// Riadky 1 až 24, v ktorých býva text.
const RIADKOV: usize = 24;
/// Miesta národnej sady v G0.
const NARODNE: [u8; 13] = [0x23, 0x24, 0x40, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x60, 0x7B, 0x7C, 0x7D, 0x7E];

const ANGLICKA: &str = "£$@←½→↑#—¼‖¾÷";
const NEMECKA: &str = "#$§ÄÖÜ^_°äöüß";
const SEVERSKA: &str = "#¤ÉÄÖÅÜ_éäöåü";
const TALIANSKA: &str = "£$é°ç→↑#ùàòèì";
const FRANCUZSKA: &str = "éïàëêùî#èâôûç";
const PORTUGALSKA: &str = "ç$¡áéíóú¿üñèà";
const CESKA: &str = "#ůčťžýířéáěúš";
const POLSKA: &str = "#ńąƵŚŁćóężśłź";
const TURECKA: &str = "₺ğİŞÖÇÜĞışöçü";
const JUHOSLOVANSKA: &str = "#ËČĆŽĐŠëčćžđš";
const RUMUNSKA: &str = "#¤ŢÂŞĂÎıţâşăî";

/// Doplnková sada G2 od 0x20; medzera = znak sa nevysiela alebo je to samotné znamienko.
const G2: &str = concat!(
    " ¡¢£$¥#§¤‘“«←↑→↓",
    "°±²³×µ¶·÷’”»¼½¾¿",
    "                ",
    "—¹®©™♪€‰α   ⅛⅜⅝⅞",
    "ΩÆĐªĦ ĲĿŁØŒºÞŦŊŉ",
    "ĸæđðħıĳŀłøœßþŧŋ■"
);

/// Znamienka doplnkov X/26: pripájací znak a hotové písmená (základ, výsledok).
const ZNAMIENKA: [(char, &str); 16] = [
    (' ', ""),
    ('\u{300}', "AÀEÈIÌOÒUÙaàeèiìoòuù"),
    ('\u{301}', "AÁCĆEÉIÍLĹNŃOÓRŔSŚUÚYÝZŹaácćeéiílĺnńoórŕsśuúyýzź"),
    ('\u{302}', "AÂCĈEÊGĜHĤIÎJĴOÔSŜUÛWŴYŶaâcĉeêgĝhĥiîjĵoôsŝuûwŵyŷ"),
    ('\u{303}', "AÃIĨNÑOÕUŨaãiĩnñoõuũ"),
    ('\u{304}', "AĀEĒIĪOŌUŪaāeēiīoōuū"),
    ('\u{306}', "AĂGĞUŬaăgğuŭ"),
    ('\u{307}', "CĊEĖGĠIİZŻcċeėgġzż"),
    ('\u{308}', "AÄEËIÏOÖUÜYŸaäeëiïoöuüyÿ"),
    ('\u{323}', ""),
    ('\u{30A}', "AÅUŮaåuů"),
    ('\u{327}', "CÇGĢKĶLĻNŅRŖSŞTŢcçgģkķlļnņrŗsştţ"),
    ('\u{332}', ""),
    ('\u{30B}', "OŐUŰoőuű"),
    ('\u{328}', "AĄEĘIĮUŲaąeęiįuų"),
    ('\u{30C}', "CČDĎEĚLĽNŇRŘSŠTŤZŽcčdďeělľnňrřsštťzž"),
];

/// Farba písma: 0 čierna, 1 červená, 2 zelená, 3 žltá, 4 modrá, 5 purpurová, 6 tyrkysová, 7 biela.
pub type Farba = u8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Riadok {
    /// 1 až 24 zhora
    pub cislo: u8,
    pub useky: Vec<(Farba, String)>,
}

/// Čo má byť na obrazovke; bez riadkov titulky zmiznú.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StranaTeletextu {
    /// ako na ovládači, napríklad 888; strany mimo desiatkových čísel sa tak nedajú napísať a preskočia sa
    pub cislo: u16,
    pub riadky: Vec<Riadok>,
}

/// Kód Hamming 8/4; opraví jeden zlý bit, dva odmietne.
fn hamming8(b: u8) -> Option<u8> {
    let kod = |n: u8| {
        let d = [n & 1, n >> 1 & 1, n >> 2 & 1, n >> 3 & 1];
        let p1 = 1 ^ d[0] ^ d[2] ^ d[3];
        let p2 = 1 ^ d[0] ^ d[1] ^ d[3];
        let p3 = 1 ^ d[0] ^ d[1] ^ d[2];
        let p4 = 1 ^ p1 ^ d[0] ^ p2 ^ d[1] ^ p3 ^ d[2] ^ d[3];
        [p1, d[0], p2, d[1], p3, d[2], p4, d[3]].iter().rev().fold(0u8, |v, &x| v << 1 | x)
    };
    (0..16).find(|&n| (kod(n) ^ b).count_ones() <= 1)
}

/// Kód Hamming 24/18: 18 bitov údajov, opraví jeden zlý bit.
fn hamming24(b: [u8; 3]) -> Option<u32> {
    let mut v = u32::from(b[0]) | u32::from(b[1]) << 8 | u32::from(b[2]) << 16;
    // bity sa číslujú od 1; každá skupina má mať nepárny počet jednotiek
    let syndrom = (1..24u32).filter(|i| v >> (i - 1) & 1 == 1).fold(0x1F, |s, i| s ^ i);
    let sedi = v.count_ones() % 2 == 1;
    match (syndrom, sedi) {
        (0, _) => {}
        (1..=23, false) => v ^= 1 << (syndrom - 1),
        _ => return None,
    }
    let udaje = (1..24u32).filter(|i| !i.is_power_of_two());
    Some(udaje.enumerate().fold(0, |s, (n, i)| s | (v >> (i - 1) & 1) << n))
}

/// Znak s nepárnou paritou; poškodený je medzera.
fn znak(b: u8) -> u8 {
    if b.count_ones() % 2 == 1 { b & 0x7F } else { 0x20 }
}

fn narodna_sada(region: u8, volba: u8) -> &'static str {
    match (region, volba) {
        (1, 0) => POLSKA,
        (2, 6) => TURECKA,
        (3, 5) => JUHOSLOVANSKA,
        (3, 7) => RUMUNSKA,
        (_, 1) => NEMECKA,
        (_, 2) => SEVERSKA,
        (_, 3) => TALIANSKA,
        (_, 4) => FRANCUZSKA,
        (_, 5) => PORTUGALSKA,
        (_, 6) => CESKA,
        _ => ANGLICKA,
    }
}

/// Región národných volieb podľa jazyka stopy (ISO 639).
fn region(jazyk: &str) -> u8 {
    match jazyk {
        "pol" => 1,
        "tur" => 2,
        "hrv" | "srp" | "slv" | "bos" | "ron" | "rum" | "scr" | "scc" => 3,
        _ => 0,
    }
}

fn g0(kod: u8, sada: &str) -> char {
    match NARODNE.iter().position(|&n| n == kod) {
        Some(i) => sada.chars().nth(i).unwrap_or(' '),
        None if kod == 0x7F => '■',
        None => char::from(kod),
    }
}

/// Písmeno so znamienkom; čo nemá hotový znak, zloží sa z písmena a pripájacieho znamienka.
fn so_znamienkom(znamienko: usize, kod: u8, von: &mut String) {
    let zaklad = if kod == 0x2A && znamienko == 0 { '@' } else { char::from(kod) };
    let (pripojit, hotove) = ZNAMIENKA[znamienko & 15];
    let mut dvojice = hotove.chars();
    while let (Some(z), Some(h)) = (dvojice.next(), dvojice.next()) {
        if z == zaklad {
            von.push(h);
            return;
        }
    }
    von.push(zaklad);
    if znamienko != 0 {
        von.push(pripojit);
    }
}

/// Strana, ktorá sa práve prijíma.
#[derive(Debug, Clone)]
struct Obsah {
    riadky: [Option<[u8; STLPCOV]>; RIADKOV],
    /// doplnky X/26 podľa poradia: adresa, spôsob, údaj
    doplnky: Vec<(u8, u8, u8)>,
    volba: u8,
}

#[derive(Debug, Clone)]
pub struct DekoderTeletextu {
    /// magazín 0 až 7 (0 = ôsmy) a číslo strany; bez nich sa vyberie prvá strana s príznakom titulkov
    strana: Option<(u8, u8)>,
    region: u8,
    obsah: Obsah,
    prijima: bool,
}

impl Default for Obsah {
    fn default() -> Self {
        Self { riadky: [None; RIADKOV], doplnky: Vec::new(), volba: 0 }
    }
}

/// Položky deskriptora teletextu z vysielania: jazyk, druh, magazín, strana.
fn polozky(deskriptor: &[u8]) -> impl Iterator<Item = (&str, u8, (u8, u8))> {
    deskriptor
        .as_chunks::<5>()
        .0
        .iter()
        .map(|p| (std::str::from_utf8(&p[..3]).unwrap_or(""), p[3] >> 3, (p[3] & 7, p[4])))
}

/// Je medzi stranami z deskriptora strana s titulkami (druh 2, pre nepočujúcich 5)? Koľká je a v akom jazyku.
pub fn strana_titulkov(deskriptor: &[u8]) -> Option<(u16, String)> {
    let (jazyk, _, (m, s)) = polozky(deskriptor).find(|p| matches!(p.1, 2 | 5))?;
    Some((cislo(m, s)?, jazyk.to_ascii_lowercase()))
}

fn cislo(magazin: u8, strana: u8) -> Option<u16> {
    let (desiatky, jednotky) = (u16::from(strana >> 4), u16::from(strana & 15));
    let m = if magazin == 0 { 8 } else { u16::from(magazin) };
    (desiatky < 10 && jednotky < 10).then_some(m * 100 + desiatky * 10 + jednotky)
}

impl DekoderTeletextu {
    /// `deskriptor` = telo deskriptora teletextu z vysielania (jazyk, druh a číslo každej strany), môže byť prázdne.
    pub fn novy(deskriptor: &[u8]) -> Self {
        let moja = polozky(deskriptor).find(|p| matches!(p.1, 2 | 5));
        Self {
            strana: moja.as_ref().map(|p| p.2),
            region: region(&moja.map(|p| p.0.to_ascii_lowercase()).unwrap_or_default()),
            obsah: Obsah::default(),
            prijima: false,
        }
    }

    /// Zabudne rozpracovanú stranu (posun vo filme).
    pub fn zabudni(&mut self) {
        self.obsah = Obsah::default();
        self.prijima = false;
    }

    /// Spracuje obsah jedného paketu PES a vráti strany, ktoré sa ním dokončili (aj keď je ich text rovnaký ako
    /// predtým).
    pub fn paket(&mut self, d: &[u8]) -> Vec<StranaTeletextu> {
        let mut von = Vec::new();
        // prvý bajt hovorí, že ide o údaje EBU
        let Some((0x10..=0x1F, mut d)) = d.split_first() else { return von };
        while let [druh, dlzka, zvysok @ ..] = d {
            let Some((telo, dalej)) = zvysok.split_at_checked(usize::from(*dlzka)) else { break };
            d = dalej;
            if matches!(druh, 2 | 3) && telo.len() == DLZKA {
                // číslo riadka obrazu a synchronizačný bajt netreba; bity idú v poradí vysielania
                let r: [u8; DLZKA - 2] = std::array::from_fn(|i| telo[i + 2].reverse_bits());
                von.extend(self.riadok(&r));
            }
        }
        von
    }

    fn riadok(&mut self, r: &[u8; DLZKA - 2]) -> Option<StranaTeletextu> {
        let (a, b) = (hamming8(r[0])?, hamming8(r[1])?);
        let (magazin, y) = (a & 7, a >> 3 | b << 1);
        let data = &r[2..];
        if y == 0 {
            return self.hlavicka(magazin, data);
        }
        if !self.prijima || self.strana.is_none_or(|s| s.0 != magazin) {
            return None;
        }
        match y {
            1..=24 => {
                let znaky: [u8; STLPCOV] = std::array::from_fn(|i| znak(data[i]));
                self.obsah.riadky[usize::from(y) - 1] = Some(znaky);
            }
            26 => {
                hamming8(data[0])?;
                for t in data[1..].as_chunks::<3>().0 {
                    // poškodený doplnok sa vynechá, ostatné platia
                    let Some(v) = hamming24(*t) else { continue };
                    self.obsah.doplnky.push((v as u8 & 63, (v >> 6) as u8 & 31, (v >> 11) as u8 & 127));
                }
            }
            _ => {}
        }
        None
    }

    fn hlavicka(&mut self, magazin: u8, d: &[u8]) -> Option<StranaTeletextu> {
        let mut n = [0u8; 8];
        for (n, &b) in n.iter_mut().zip(d) {
            *n = hamming8(b)?;
        }
        let strana = n[1] << 4 | n[0];
        let (zmaz, titulky, seriovo, volba) =
            (n[3] & 8 != 0, n[5] & 8 != 0, n[7] & 1 != 0, reverse3(n[7] >> 1));
        // hlavička ukončí stranu toho istého magazínu, pri sériovom vysielaní ktorúkoľvek
        let konci = self.prijima && (seriovo || self.strana.is_some_and(|s| s.0 == magazin));
        let hotova = if konci {
            self.prijima = false;
            self.vykresli()
        } else {
            None
        };
        // číslo 0xFF je len výplň, ktorá ukončí predošlú stranu
        if strana == 0xFF {
            return hotova;
        }
        if self.strana.is_none() && titulky {
            self.strana = Some((magazin, strana));
        }
        if self.strana == Some((magazin, strana)) {
            if zmaz {
                self.obsah = Obsah::default();
            }
            self.obsah.doplnky.clear();
            self.obsah.volba = volba;
            self.prijima = true;
        }
        hotova
    }

    fn vykresli(&self) -> Option<StranaTeletextu> {
        let (m, s) = self.strana?;
        let sada = narodna_sada(self.region, self.obsah.volba);
        let mut nahrady = vec![[const { String::new() }; STLPCOV]; RIADKOV];
        self.obsah.dopln(&mut nahrady);
        let mut riadky = Vec::new();
        // pod riadkom s dvojitou výškou je jeho spodná polovica
        let mut zakryty = false;
        for (i, r) in self.obsah.riadky.iter().enumerate() {
            let Some(r) = r.filter(|_| !zakryty) else {
                zakryty = false;
                continue;
            };
            zakryty = r.contains(&0x0D) || r.contains(&0x0F);
            let useky = useky(&r, &nahrady[i], sada);
            if !useky.is_empty() {
                riadky.push(Riadok { cislo: i as u8 + 1, useky });
            }
        }
        Some(StranaTeletextu { cislo: cislo(m, s)?, riadky })
    }
}

/// Národná voľba je v hlavičke od najvyššieho bitu (C12, C13, C14).
fn reverse3(v: u8) -> u8 {
    (v & 1) << 2 | v & 2 | v >> 2 & 1
}

impl Obsah {
    /// Znaky z doplnkov X/26 na ich miesta.
    fn dopln(&self, nahrady: &mut [[String; STLPCOV]]) {
        let mut riadok = 0usize;
        for &(adresa, sposob, udaj) in &self.doplnky {
            if adresa >= 40 {
                match sposob {
                    // riadok 24 má adresu 40, ostatné od 41
                    0x04 => riadok = if adresa == 40 { 24 } else { usize::from(adresa) - 40 },
                    0x07 => riadok = 0,
                    0x1F => return,
                    _ => {}
                }
                continue;
            }
            if riadok == 0 || udaj < 0x20 {
                continue;
            }
            let mut z = String::new();
            match sposob {
                0x0F => z.extend(G2.chars().nth(usize::from(udaj) - 0x20)),
                0x10..=0x1F => so_znamienkom(usize::from(sposob & 15), udaj, &mut z),
                _ => continue,
            }
            nahrady[riadok - 1][usize::from(adresa)] = z;
        }
    }
}

/// Text riadka v rámčeku, rozdelený podľa farby. Riadiace znaky zaberajú miesto ako medzera.
fn useky(r: &[u8; STLPCOV], nahrady: &[String; STLPCOV], sada: &str) -> Vec<(Farba, String)> {
    let (mut farba, mut mozaika, mut ramcek, mut skryte) = (7, false, false, false);
    let mut useky: Vec<(Farba, String)> = Vec::new();
    let mut medzera = false;
    for (&k, nahrada) in r.iter().zip(nahrady) {
        let mut text = String::new();
        match k {
            0x00..=0x07 => (farba, mozaika, skryte) = (k, false, false),
            0x0A => ramcek = false,
            0x0B => ramcek = true,
            0x10..=0x17 => (farba, mozaika, skryte) = (k & 7, true, false),
            0x18 => skryte = true,
            0x20..=0x7F if ramcek && !skryte => {
                if !nahrada.is_empty() {
                    text.push_str(nahrada);
                } else if !mozaika || (0x40..0x60).contains(&k) {
                    text.push(g0(k, sada));
                }
            }
            _ => {}
        }
        if text.trim().is_empty() {
            medzera = true;
            continue;
        }
        // viac medzier za sebou vzniká z riadiacich znakov, stačí jedna; na začiatku riadka žiadna
        let predtym = std::mem::take(&mut medzera) && !useky.is_empty();
        match useky.last_mut().filter(|u| u.0 == farba) {
            Some(u) => {
                if predtym {
                    u.1.push(' ');
                }
                u.1.push_str(&text);
            }
            None => {
                if predtym && let Some(u) = useky.last_mut() {
                    u.1.push(' ');
                }
                useky.push((farba, text));
            }
        }
    }
    useky
}
