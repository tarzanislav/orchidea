//! **H477 (A, 27. 12. 2026) – výpis obsahu cieľového kľúča pred „Vyrobiť nový kľúč ORCHIDEA“** (vlastník 25. 12.:
//! „najprv len čítanie a výpis obsahu cieľového disku“). Výpis **len číta** (súbor sa otvára bez práva zápisu):
//! tabuľka oddielov, druh súborového systému každého oddielu, veľkosť, menovka a pri FAT32 počet súborov, obsadené
//! miesto a niekoľko mien v koreni – aby človek na TV videl, čo sa zmaže, skôr než čokoľvek potvrdí.
//!
//! **Odtlačok** ([`Vypis::odtlacok`]) = CRC-32 prvého MiB disku. Zapisovač ([`super::linux::otvor_ciel`]) ho tesne
//! pred prvým zápisom prečíta znova – keď človek medzitým vymenil kľúč za iný rovnakého modelu a veľkosti, odtlačok
//! nesedí a nezapíše sa nič.
//!
//! Do čiernej skrinky ide z výpisu **len štruktúra** ([`Vypis::riadok_dennika`]): počty, druhy a veľkosti – nikdy
//! mená súborov ani menovky (môžu byť osobné).

use sklenik_korene::oddiel::{self, SEKTOR, Zaznam};
use sklenik_korene::zaloha_karty::Zvazok;
use sklenik_korene::zip::Crc32;
use std::io::{Read, Seek, SeekFrom};

/// Najviac mien z koreňa jedného oddielu na TV.
pub const NAJVIAC_MIEN: usize = 6;
/// Dĺžka úseku na odtlačok (začiatok disku: MBR, zavádzací sektor, začiatok FAT).
pub const ODTLACOK_B: u64 = 1 << 20;

/// Jeden oddiel vo výpise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OddielVypisu {
    /// číslo oddielu 1–4
    pub cislo: u8,
    /// `FAT32`, `FAT16`, `exFAT`, `NTFS`, `Linux`, `iný`
    pub druh: &'static str,
    pub bajtov: u64,
    /// menovka FAT (bez medzier na konci; prázdna = bez menovky) – len na TV
    pub menovka: String,
    /// počet súborov (len FAT32 prečítaný celý)
    pub suborov: Option<u64>,
    /// obsadené bajty súbormi (len FAT32)
    pub obsadene: Option<u64>,
    /// mená z koreňa (súbory a priečinky), najviac [`NAJVIAC_MIEN`] – len na TV
    pub polozky: Vec<String>,
}

/// Výpis obsahu disku (len čítanie).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Vypis {
    /// CRC-32 prvého MiB
    pub odtlacok: u32,
    /// tabuľka GPT (oddiely sa nevypisujú – disk z iného počítača)
    pub gpt: bool,
    pub oddiely: Vec<OddielVypisu>,
    /// úplne prázdny disk ([`oddiel::obsah_disku`])
    pub prazdny: bool,
    /// niektorý oddiel má menovku `ORCHIDEA` (stará kópia systému)
    pub orchidea: bool,
    /// súbory sa prečítali celé (inak len tabuľka a druhy – chorý alebo pomalý disk)
    pub uplny: bool,
}

/// Druh súborového systému podľa zavádzacieho sektora oddielu (a typu v MBR, keď sektor nič nepovie).
pub fn druh(bs: &[u8; 512], typ: u8, ext: Option<[u8; 2]>) -> &'static str {
    if &bs[3..11] == b"EXFAT   " {
        "exFAT"
    } else if &bs[3..11] == b"NTFS    " {
        "NTFS"
    } else if &bs[82..87] == b"FAT32" {
        "FAT32"
    } else if &bs[54..59] == b"FAT16" || &bs[54..59] == b"FAT12" {
        "FAT16"
    } else if ext == Some([0x53, 0xEF]) || typ == 0x83 {
        "Linux"
    } else {
        "iný"
    }
}

/// Odtlačok disku: CRC-32 prvých [`ODTLACOK_B`] bajtov (menší disk celý). `None` pri chybe čítania.
pub fn odtlacok<D: Read + Seek>(d: &mut D) -> Option<u32> {
    d.seek(SeekFrom::Start(0)).ok()?;
    let mut buf = vec![0u8; ODTLACOK_B as usize];
    let mut n = 0;
    while n < buf.len() {
        match d.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(_) => return None,
        }
    }
    let mut c = Crc32::default();
    c.pridaj(&buf[..n]);
    Some(c.hodnota())
}

fn menovka(bs: &[u8; 512], druh: &str) -> String {
    let m = match druh {
        "FAT32" => &bs[71..82],
        "FAT16" => &bs[43..54],
        _ => return String::new(),
    };
    let t: String =
        m.iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '?' }).collect();
    let t = t.trim_end().to_string();
    if t == "NO NAME" { String::new() } else { t }
}

/// **Výpis disku** so `sektorov` sektormi. `subory` = prečítať aj súbory FAT32 (prechod celým stromom – pomalší;
/// bez neho len tabuľka a druhy). Nikdy nezapisuje (`D` je len `Read + Seek`).
pub fn vypis<D: Read + Seek>(d: &mut D, sektorov: u64, subory: bool) -> Vypis {
    let mut v = Vypis { odtlacok: odtlacok(d).unwrap_or(0), uplny: subory, ..Vypis::default() };
    v.prazdny = oddiel::obsah_disku(d, sektorov).je_prazdny();
    let Some(t) = oddiel::citaj_sektor(d, 0).ok().and_then(|s| oddiel::zaznamy(&s)) else {
        return v;
    };
    if t.iter().any(|z| z.typ == 0xEE) {
        v.gpt = true;
        return v;
    }
    for (i, z) in t.iter().enumerate().filter(|(_, z)| **z != Zaznam::default() && z.dlzka > 0) {
        let bs = oddiel::citaj_sektor(d, u64::from(z.zaciatok)).unwrap_or([0u8; 512]);
        // superblok ext2/3/4: 1024 B za začiatkom oddielu, magické číslo na posune 56
        let ext = oddiel::citaj_sektor(d, u64::from(z.zaciatok) + 2).ok().map(|s| [s[56], s[57]]);
        let druh = druh(&bs, z.typ, ext);
        let mut o = OddielVypisu {
            cislo: i as u8 + 1,
            druh,
            bajtov: u64::from(z.dlzka) * SEKTOR,
            menovka: menovka(&bs, druh),
            suborov: None,
            obsadene: None,
            polozky: Vec::new(),
        };
        if o.menovka == "ORCHIDEA" {
            v.orchidea = true;
        }
        if subory && druh == "FAT32" {
            match Zvazok::otvor(d, z).and_then(|zv| zv.subory(d)) {
                Ok(s) => {
                    o.suborov = Some(s.len() as u64);
                    o.obsadene = Some(s.iter().map(|p| p.dlzka).sum());
                    for p in &s {
                        let prve = p.cesta.split('/').next().unwrap_or("").to_string();
                        if !prve.is_empty() && !o.polozky.contains(&prve) && o.polozky.len() < NAJVIAC_MIEN {
                            o.polozky.push(prve);
                        }
                    }
                }
                Err(_) => v.uplny = false,
            }
        }
        v.oddiely.push(o);
    }
    v
}

impl Vypis {
    /// Riadok do čiernej skrinky – **len štruktúra** (počty, druhy, veľkosti), bez mien a menoviek.
    pub fn riadok_dennika(&self) -> String {
        let oddiely: Vec<String> = self
            .oddiely
            .iter()
            .map(|o| {
                let mut s = format!("{}:{} {}", o.cislo, o.druh, super::gb(o.bajtov));
                if let Some(n) = o.suborov {
                    s += &format!(" {n} súborov {}", super::gb(o.obsadene.unwrap_or(0)));
                }
                s
            })
            .collect();
        format!(
            "oddielov {} [{}] gpt={} prázdny={} orchidea={} úplný={}",
            self.oddiely.len(),
            oddiely.join("; "),
            u8::from(self.gpt),
            u8::from(self.prazdny),
            u8::from(self.orchidea),
            u8::from(self.uplny)
        )
    }
}

/// Kľúče polí otázky pre oddiely 1–4 (druh, bajty, menovka, súbory, obsadené, mená).
pub const POLIA_ODDIELOV: [[&str; 6]; 4] = [
    ["o1_druh", "o1_bajtov", "o1_menovka", "o1_suborov", "o1_obsadene", "o1_polozky"],
    ["o2_druh", "o2_bajtov", "o2_menovka", "o2_suborov", "o2_obsadene", "o2_polozky"],
    ["o3_druh", "o3_bajtov", "o3_menovka", "o3_suborov", "o3_obsadene", "o3_polozky"],
    ["o4_druh", "o4_bajtov", "o4_menovka", "o4_suborov", "o4_obsadene", "o4_polozky"],
];

/// Výpis do polí otázky pre Domov (mená v koreni oddelené `/` – vo FAT mene nikdy nie je).
pub fn do_otazky(mut o: crate::otazka::Otazka, v: &Vypis) -> crate::otazka::Otazka {
    o = o
        .s("oddielov", v.oddiely.len())
        .s("gpt", u8::from(v.gpt))
        .s("prazdny", u8::from(v.prazdny))
        .s("orchidea", u8::from(v.orchidea))
        .s("uplny", u8::from(v.uplny));
    for (x, k) in v.oddiely.iter().zip(POLIA_ODDIELOV.iter()) {
        o = o.s(k[0], x.druh).s(k[1], x.bajtov).s(k[2], &x.menovka);
        if let Some(n) = x.suborov {
            o = o.s(k[3], n).s(k[4], x.obsadene.unwrap_or(0));
        }
        o = o.s(k[5], x.polozky.join("/"));
    }
    o
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h477_druh_suboroveho_systemu() {
        let mut bs = [0u8; 512];
        assert_eq!(druh(&bs, 0x07, None), "iný");
        assert_eq!(druh(&bs, 0x83, None), "Linux");
        assert_eq!(druh(&bs, 0x0C, Some([0x53, 0xEF])), "Linux");
        bs[3..11].copy_from_slice(b"EXFAT   ");
        assert_eq!(druh(&bs, 0x07, None), "exFAT");
        bs[3..11].copy_from_slice(b"NTFS    ");
        assert_eq!(druh(&bs, 0x07, None), "NTFS");
        bs[3..11].copy_from_slice(b"MSWIN4.1");
        bs[82..90].copy_from_slice(b"FAT32   ");
        bs[71..82].copy_from_slice(b"FOTKY      ");
        assert_eq!(druh(&bs, 0x0C, None), "FAT32");
        assert_eq!(menovka(&bs, "FAT32"), "FOTKY");
        bs[71..82].copy_from_slice(b"NO NAME    ");
        assert_eq!(menovka(&bs, "FAT32"), "");
    }

    #[test]
    fn h477_prazdny_disk_a_riadok_dennika_bez_mien() {
        let mut d = std::io::Cursor::new(vec![0u8; 8 << 20]);
        let v = vypis(&mut d, (8 << 20) / SEKTOR, true);
        assert!(v.prazdny && v.oddiely.is_empty() && !v.gpt);
        let mut c = Crc32::default();
        c.pridaj(&vec![0u8; ODTLACOK_B as usize]);
        assert_eq!(v.odtlacok, c.hodnota());
        let v = Vypis {
            oddiely: vec![OddielVypisu {
                cislo: 1,
                druh: "FAT32",
                bajtov: 32_000_000_000,
                menovka: "DOVOLENKA".into(),
                suborov: Some(12),
                obsadene: Some(3_000_000_000),
                polozky: vec!["Fotky z leta".into()],
            }],
            ..Vypis::default()
        };
        let r = v.riadok_dennika();
        assert!(r.contains("1:FAT32 32.0 GB 12 súborov 3.0 GB"), "{r}");
        assert!(!r.contains("DOVOLENKA") && !r.contains("Fotky"), "mená nikdy do denníka: {r}");
        let o =
            crate::otazka::z_riadku(&do_otazky(crate::otazka::Otazka::nova(1, "kluc_vypis"), &v).riadok());
        let Some(crate::otazka::RiadokOtazky::Otazka(o)) = o else { panic!() };
        assert_eq!(o.pole("o1_polozky"), Some("Fotky z leta"));
        assert_eq!(o.cislo("o1_suborov"), Some(12));
        assert_eq!(o.pole("o2_druh"), None);
    }
}
