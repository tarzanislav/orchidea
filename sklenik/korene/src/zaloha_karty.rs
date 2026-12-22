//! **H263 – „Zachovať nastavenia“ pri prepísaní karty** (vlastník 14. 12. 2026: nové karty s prvým oddielom 4 GiB
//! a jednorazové prepísanie všetkých jeho kariet Zapisovačom **so zachovaním nastavení**).
//!
//! Zapisovač pri zápise obrazu vytvorí 2. oddiel nanovo ([`crate::oddiel::vytvor_s`]) – bez tohto modulu by sa
//! stratilo všetko, čo krabička na 2. oddiel uložila (nastavenia aplikácií, prihlásenia, spárovanie S3, Album,
//! dátový obraz hybridu …). Tu je len čistá logika nad diskom `Read + Seek` (čítanie FAT32 podľa fatgen103 –
//! priečinky, dlhé mená VFAT, reťaze klastrov) a **pravidlo, čo sa zachová** ([`rozhodni`]); kopírovanie na PC
//! a späť robí Zapisovač (`sklenik/sadic/src/zachovaj.rs`) a druhý oddiel vytvára spoločný kód
//! [`crate::oddiel::zapis_subory`] – rovnako ako KLÍČ.
//!
//! Čo je na 2. oddiele (KLÍČ, stav 14. 12. 2026) a čo sa s tým stane:
//!
//! | cesta | čo to je | pri prepísaní karty |
//! |---|---|---|
//! | `ORCHIDEA/NASTAVENIA/` (S3, DOMOV, IPTV, DOPLNKY, SLEDOVANIE …) | nastavenia aplikácií, prihlásenia, tokeny (H76) | **zachová sa** |
//! | `ORCHIDEA/PAMAT/S3/`, `ORCHIDEA/PAMAT/IPTV/` | pamäť S3 (Moje zoznamy, pozreté), IPTV (obľúbené, posledné stanice) | **zachová sa** |
//! | `ORCHIDEA/REGISTER/` | register titulov – spárovanie S3 (H60) | **zachová sa** |
//! | `ORCHIDEA/ALBUM/` (aj `sukromne/`) | fotky Albumu | **zachová sa** |
//! | `ORCHIDEA/DENNIK/` a ostatné súbory | denník prehrávača a iné menšie súbory | **zachová sa** |
//! | `HYBRID/data.img`, `HYBRID/doplnky/`, ostatné v `HYBRID/` | dátový obraz hybridu, doplnky | **zachová sa** (súbor nového zdroja má prednosť) |
//! | `HYBRID/debian13-arm64.sqfs` | hybridný obraz | **zachová sa**, ak ho nový zdroj (ZIP karty s hybridom) neprináša |
//! | `ORCHIDEA/PAMAT/PLAGATY/`, `ORCHIDEA/PAMAT/SETRICE/`, `ORCHIDEA/PAMAT/POZADIA/` | plagáty, šetriče, pozadia | vynechá sa – krabička ich stiahne/vytvorí znova |
//! | `MERANIA/`, `MERANIA-ARCHIV/` | merania (sú už v priečinku meraní na PC) | vynechá sa |
//! | `ORCHIDEA/OBRAZ.TXT`, `System Volume Information/`, `$RECYCLE.BIN/` | zoznam obrazu, priečinky Windows | vynechá sa |
//!
//! Prvý oddiel (`SKLENIK.TXT` – meno, Wi-Fi, kľúč zberača; `API-TOKENY.TXT`; `HYBRID.TXT`) prepíše nový obraz;
//! Zapisovač tieto súbory tiež zálohuje na PC a `SKLENIK.TXT` a `API-TOKENY.TXT` po zápise vráti (ak ich v okne
//! nezadal nové) – [`SUBORY_PRVEHO`].

use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom, Write};

use crate::kontrola_fat::{Geometria, NAJVIAC_FAT_B};
use crate::oddiel::{self, SEKTOR, Zaznam};

/// Súbory v koreni 1. oddielu, ktoré Zapisovač zálohuje na PC: nastavenie krabičky (meno, Wi-Fi, kľúč zberača;
/// H357: aj `rezim=pouzivatel` a `hlasenia_von=`), API tokeny, nastavenie hybridu a **H357:** obec pre počasie kľúča
/// u používateľa (`POLOHA.TXT`, H339). Druhá hodnota: vráti sa po zápise na novú kartu.
pub const SUBORY_PRVEHO: [(&str, bool); 4] =
    [("SKLENIK.TXT", true), ("API-TOKENY.TXT", true), ("HYBRID.TXT", false), ("POLOHA.TXT", true)];

/// Najväčšia hĺbka priečinkov (ochrana pred zacyklenými priečinkami poškodenej karty).
const NAJVIAC_HLBKA: usize = 32;
/// Najviac súborov na oddiele (ochrana pred poškodenou kartou; Album má najviac tisíce fotiek).
const NAJVIAC_SUBOROV: usize = 500_000;

/// Súbor na 2. oddiele karty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Polozka {
    /// Cesta s `/` (dlhé mená VFAT, inak krátke 8.3), napr. `ORCHIDEA/NASTAVENIA/S3/prihlasenie-1`.
    pub cesta: String,
    pub dlzka: u64,
    /// Dátum a čas zmeny vo formáte FAT (dátum, čas).
    pub cas: (u16, u16),
    klaster: u32,
}

/// Rozhodnutie o súbore 2. oddielu pri prepísaní karty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rozhodnutie {
    Zachovat,
    /// Vynechá sa – dôvod (krátky text do zhrnutia).
    Vynechat(&'static str),
}

/// **Pravidlo, čo sa zo starej karty zachová** (tabuľka v opise modulu). Cesta bez ohľadu na veľkosť písmen.
pub fn rozhodni(cesta: &str) -> Rozhodnutie {
    let c = cesta.to_ascii_lowercase();
    let pod = |p: &str| c.starts_with(p);
    if pod("orchidea/pamat/plagaty/") {
        Rozhodnutie::Vynechat("plagáty – stiahnu sa znova")
    } else if pod("orchidea/pamat/setrice/") || pod("orchidea/pamat/pozadia/") {
        Rozhodnutie::Vynechat("šetriče a pozadia – stiahnu sa znova")
    } else if pod("merania/") || pod("merania-archiv/") {
        Rozhodnutie::Vynechat("merania – sú v priečinku meraní na PC")
    } else if c == "orchidea/obraz.txt" || pod("system volume information/") || pod("$recycle.bin/") {
        Rozhodnutie::Vynechat("súbory obrazu a Windows")
    } else {
        Rozhodnutie::Zachovat
    }
}

/// **2. oddiel karty ORCHIDEA** (záznam č. 2 v MBR, zväzok FAT32 s našou menovkou – [`oddiel::je_nas_zvazok`]);
/// `None` = karta bez neho (nová, iná karta) – nie je čo zachovať.
pub fn druhy_oddiel<D: Read + Seek>(disk: &mut D) -> Option<Zaznam> {
    let mbr = oddiel::citaj_sektor(disk, 0).ok()?;
    let z = oddiel::zaznamy(&mbr)?;
    let d = z[1];
    if !matches!(d.typ, 0x0B | 0x0C) || d.dlzka == 0 {
        return None;
    }
    let bs = oddiel::citaj_sektor(disk, u64::from(d.zaciatok)).ok()?;
    oddiel::je_nas_zvazok(&bs).then_some(d)
}

/// Číslo zväzku (BS_VolID) 2. oddielu – „kód karty“ do mena priečinka zálohy (Zapisovač ho dáva z času vytvorenia).
pub fn cislo_zvazku<D: Read + Seek>(disk: &mut D, z: &Zaznam) -> Option<u32> {
    let bs = oddiel::citaj_sektor(disk, u64::from(z.zaciatok)).ok()?;
    Some(u32::from_le_bytes([bs[67], bs[68], bs[69], bs[70]]))
}

/// Otvorený zväzok FAT32 (len čítanie): blok parametrov a prvá tabuľka FAT v pamäti.
pub struct Zvazok {
    g: Geometria,
    zaklad: u64,
    fat: Vec<u8>,
}

impl std::fmt::Debug for Zvazok {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Zvazok({:?}, od {} B, FAT {} B)", self.g, self.zaklad, self.fat.len())
    }
}

/// Prečíta `n` bajtov od `kde` (po kusoch najviac 4 MiB – Zapisovač vo Windows číta disk po sektoroch).
fn citaj<D: Read + Seek>(disk: &mut D, kde: u64, b: &mut [u8]) -> std::io::Result<()> {
    for (i, kus) in b.chunks_mut(4 << 20).enumerate() {
        disk.seek(SeekFrom::Start(kde + ((i as u64) << 22)))?;
        disk.read_exact(kus)?;
    }
    Ok(())
}

impl Zvazok {
    /// Otvorí oddiel `z` – musí to byť FAT32 so sektorom 512 B.
    pub fn otvor<D: Read + Seek>(disk: &mut D, z: &Zaznam) -> Result<Zvazok, String> {
        let zaklad = u64::from(z.zaciatok) * SEKTOR;
        let bs = oddiel::citaj_sektor(disk, u64::from(z.zaciatok))
            .map_err(|e| format!("zavádzací sektor: {e}"))?;
        let g = Geometria::zo_sektora(&bs).map_err(|e| e.to_string())?;
        if g.typ != "FAT32" || g.bajtov != SEKTOR || !g.platny(g.koren_klaster) {
            return Err("2. oddiel nie je FAT32 so sektorom 512 B".into());
        }
        if g.fat_b() > NAJVIAC_FAT_B {
            return Err("tabuľka FAT 2. oddielu je priveľká".into());
        }
        let mut fat = vec![0u8; g.fat_b() as usize];
        citaj(disk, zaklad + g.fat_od(0), &mut fat).map_err(|e| format!("tabuľka FAT: {e}"))?;
        Ok(Zvazok { g, zaklad, fat })
    }

    fn dalsi(&self, k: u64) -> u64 {
        let i = k as usize * 4;
        self.fat
            .get(i..i + 4)
            .map_or(0, |b| u64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) & 0x0FFF_FFFF))
    }

    /// Reťaz klastrov od `k0` – najviac `najviac` klastrov (súbor) alebo celá (priečinok, `None`).
    fn retaz(&self, k0: u64, najviac: Option<u64>) -> Result<Vec<u64>, String> {
        let mut v = Vec::new();
        let mut k = k0;
        while self.g.platny(k) && najviac.is_none_or(|n| (v.len() as u64) < n) {
            if v.len() as u64 > self.g.klastrov {
                return Err("reťaz klastrov je zacyklená".into());
            }
            v.push(k);
            k = self.dalsi(k);
        }
        Ok(v)
    }

    /// Má súbor celú reťaz klastrov (aspoň toľko klastrov, koľko treba na jeho dĺžku)? Poškodený súbor (napr. po
    /// vypnutí krabičky počas zápisu) sa pri zálohe vynechá, aby nezastavil zachovanie ostatných údajov.
    pub fn je_cely(&self, p: &Polozka) -> bool {
        let n = p.dlzka.div_ceil(self.g.klaster_b());
        n == 0 || self.retaz(u64::from(p.klaster), Some(n)).is_ok_and(|k| k.len() as u64 == n)
    }

    /// Bajtov na klaster.
    pub fn klaster_b(&self) -> u64 {
        self.g.klaster_b()
    }

    /// **Všetky súbory oddielu** (prechod stromom priečinkov od koreňa; dlhé mená VFAT podľa fatgen103, zmazané
    /// záznamy, menovka a `.`/`..` sa preskočia). Prázdne priečinky sa neuvádzajú (KLÍČ si ich vytvorí sám).
    pub fn subory<D: Read + Seek>(&self, disk: &mut D) -> Result<Vec<Polozka>, String> {
        let mut vysledok = Vec::new();
        let mut videne: HashSet<u64> = HashSet::new();
        let mut zasobnik: Vec<(u64, String, usize)> = vec![(self.g.koren_klaster, String::new(), 0)];
        while let Some((k0, cesta, hlbka)) = zasobnik.pop() {
            if hlbka > NAJVIAC_HLBKA || !videne.insert(k0) {
                return Err(format!("priečinok „{cesta}“ je poškodený (zacyklený)"));
            }
            let klastre = self.retaz(k0, None)?;
            let mut obsah = vec![0u8; klastre.len() * self.g.klaster_b() as usize];
            for (i, &k) in klastre.iter().enumerate() {
                let kb = self.g.klaster_b() as usize;
                citaj(disk, self.zaklad + self.g.klaster_od(k), &mut obsah[i * kb..(i + 1) * kb])
                    .map_err(|e| format!("priečinok „{cesta}“: {e}"))?;
            }
            for p in polozky_priecinka(&obsah) {
                let plna = if cesta.is_empty() { p.meno.clone() } else { format!("{cesta}/{}", p.meno) };
                if p.priecinok {
                    if self.g.platny(u64::from(p.klaster)) {
                        zasobnik.push((u64::from(p.klaster), plna, hlbka + 1));
                    }
                } else {
                    vysledok.push(Polozka {
                        cesta: plna,
                        dlzka: u64::from(p.dlzka),
                        cas: p.cas,
                        klaster: p.klaster,
                    });
                    if vysledok.len() > NAJVIAC_SUBOROV {
                        return Err("na 2. oddiele je priveľa súborov".into());
                    }
                }
            }
        }
        vysledok.sort_by(|a, b| a.cesta.cmp(&b.cesta));
        Ok(vysledok)
    }

    /// Obsah súboru `p` do `w` (súvislé klastre sa čítajú naraz, najviac 4 MiB); chyba, keď je reťaz kratšia než
    /// dĺžka súboru.
    pub fn citaj_subor<D: Read + Seek>(
        &self,
        disk: &mut D,
        p: &Polozka,
        w: &mut dyn Write,
    ) -> Result<(), String> {
        if p.dlzka == 0 {
            return Ok(());
        }
        let kb = self.g.klaster_b();
        let treba = p.dlzka.div_ceil(kb);
        let klastre = self.retaz(u64::from(p.klaster), Some(treba))?;
        if (klastre.len() as u64) < treba {
            return Err(format!("{}: reťaz klastrov je kratšia než súbor (poškodená karta)", p.cesta));
        }
        let mut zostava = p.dlzka;
        let mut buf = Vec::new();
        let mut i = 0;
        while i < klastre.len() {
            // súvislý úsek klastrov, najviac 4 MiB
            let mut j = i + 1;
            while j < klastre.len()
                && klastre[j] == klastre[j - 1] + 1
                && ((j - i + 1) as u64) * kb <= 4 << 20
            {
                j += 1;
            }
            let n = (j - i) as u64 * kb;
            buf.resize(n as usize, 0);
            citaj(disk, self.zaklad + self.g.klaster_od(klastre[i]), &mut buf)
                .map_err(|e| format!("{}: {e}", p.cesta))?;
            let m = n.min(zostava) as usize;
            w.write_all(&buf[..m]).map_err(|e| format!("{}: {e}", p.cesta))?;
            zostava -= m as u64;
            i = j;
        }
        Ok(())
    }
}

/// Položka priečinka (súbor alebo podpriečinok).
struct PolozkaPriecinka {
    meno: String,
    priecinok: bool,
    klaster: u32,
    dlzka: u32,
    cas: (u16, u16),
}

/// Krátke meno 8.3 zo záznamu (`NAZOV.TXT`; NT bity 0x08/0x10 bajtu 12 = malé písmená mena/prípony).
fn kratke_meno(e: &[u8]) -> String {
    let mut z = String::from_utf8_lossy(&e[..8]).trim_end().to_string();
    let mut p = String::from_utf8_lossy(&e[8..11]).trim_end().to_string();
    if e[12] & 0x08 != 0 {
        z = z.to_ascii_lowercase();
    }
    if e[12] & 0x10 != 0 {
        p = p.to_ascii_lowercase();
    }
    if z.starts_with('\u{5}') {
        z.replace_range(..1, "\u{E5}");
    }
    if p.is_empty() { z } else { format!("{z}.{p}") }
}

/// Položky obsahu priečinka podľa fatgen103 (dlhé meno platí, len keď je celé a súčet krátkeho mena sedí).
fn polozky_priecinka(obsah: &[u8]) -> Vec<PolozkaPriecinka> {
    let mut v = Vec::new();
    let mut dlhe: Vec<u16> = Vec::new();
    let mut lfn: Option<(u8, u8)> = None;
    for e in obsah.chunks_exact(32) {
        match e[0] {
            0 => break,
            0xE5 => {
                (dlhe, lfn) = (Vec::new(), None);
                continue;
            }
            _ => {}
        }
        if e[11] & 0x3F == 0x0F {
            let kus: Vec<u16> = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30]
                .iter()
                .map(|&p| u16::from_le_bytes([e[p], e[p + 1]]))
                .take_while(|&c| c != 0 && c != 0xFFFF)
                .collect();
            let poradie = e[0] & 0x1F;
            if e[0] & 0x40 != 0 {
                (dlhe, lfn) = (kus, Some((poradie, e[13])));
            } else if lfn.is_some_and(|(p, s)| p == poradie + 1 && s == e[13]) {
                let mut k = kus;
                k.extend(dlhe);
                dlhe = k;
                lfn = Some((poradie, e[13]));
            } else {
                (dlhe, lfn) = (Vec::new(), None);
            }
            continue;
        }
        let mut k = [0u8; 11];
        k.copy_from_slice(&e[..11]);
        let platne = lfn.is_some_and(|(p, s)| p == 1 && s == oddiel::sucet_mena(&k));
        let meno = if platne { String::from_utf16_lossy(&dlhe) } else { kratke_meno(e) };
        (dlhe, lfn) = (Vec::new(), None);
        // menovka zväzku, „.“ a „..“
        if e[11] & 0x08 != 0 || e[0] == b'.' || meno.is_empty() || meno.contains(['/', '\\', '\0']) {
            continue;
        }
        let klaster = (u32::from(u16::from_le_bytes([e[20], e[21]])) << 16)
            | u32::from(u16::from_le_bytes([e[26], e[27]]));
        v.push(PolozkaPriecinka {
            meno,
            priecinok: e[11] & 0x10 != 0,
            klaster,
            dlzka: u32::from_le_bytes([e[28], e[29], e[30], e[31]]),
            cas: (u16::from_le_bytes([e[24], e[25]]), u16::from_le_bytes([e[22], e[23]])),
        });
    }
    v
}

/// Súbor v koreni 1. oddielu karty (napr. `SKLENIK.TXT`); `None` = nie je alebo karta nemá FAT na 1. oddiele.
pub fn subor_prveho<D: Read + Seek>(disk: &mut D, meno: &str) -> Option<Vec<u8>> {
    let mbr = oddiel::citaj_sektor(disk, 0).ok()?;
    let z = oddiel::zaznamy(&mbr)?[0];
    let bs = oddiel::citaj_sektor(disk, u64::from(z.zaciatok)).ok()?;
    let g = Geometria::zo_sektora(&bs).ok()?;
    if g.typ != "FAT32" || g.bajtov != SEKTOR {
        return None;
    }
    let zv = Zvazok::otvor(disk, &z).ok()?;
    let klastre = zv.retaz(g.koren_klaster, None).ok()?;
    let kb = g.klaster_b() as usize;
    let mut obsah = vec![0u8; klastre.len() * kb];
    for (i, &k) in klastre.iter().enumerate() {
        citaj(disk, zv.zaklad + g.klaster_od(k), &mut obsah[i * kb..(i + 1) * kb]).ok()?;
    }
    let p =
        polozky_priecinka(&obsah).into_iter().find(|p| !p.priecinok && p.meno.eq_ignore_ascii_case(meno))?;
    if p.dlzka > 1 << 20 {
        return None;
    }
    let mut w = Vec::new();
    let pol = Polozka { cesta: p.meno, dlzka: u64::from(p.dlzka), cas: p.cas, klaster: p.klaster };
    zv.citaj_subor(disk, &pol, &mut w).ok()?;
    Some(w)
}

// ---------------------------------------------------------------------------------------------------------------
// H364: odpoveď na hlásenia chýb sa neprenáša
// ---------------------------------------------------------------------------------------------------------------

/// Slot nastavení Domova (Nastavenia na TV) na 2. oddiele – `meno-1`, `meno-2` (R429), malými písmenami.
const SLOT_NASTAVENI_TV: &str = "orchidea/nastavenia/domov/nastavenia";
/// Značka slotu KLÍČA (`sklenik/klic/src/s3.rs`: `OS3\x01`, poradie u64 LE, dĺžka u32 LE, údaje, CRC-32 LE).
const ZNACKA_SLOTU: &[u8; 4] = b"OS3\x01";
const HLAVICKA_SLOTU: usize = 4 + 8 + 4;
/// Kľúč voľby hlásení chýb v nastaveniach na TV.
const KLUC_HLASENI: &str = "hlasenia_von";

/// **H364:** súhlas s hláseniami chýb sa dáva **na krabičke** (otázka pri prvom štarte, Nastavenia na TV) – pri
/// „Zachovať nastavenia“ sa preto odpoveď z TV (`hlasenia_von=` v slote `ORCHIDEA/NASTAVENIA/DOMOV/nastavenia-1|2`)
/// **neprenesie** na prepísaný kľúč; ostatné nastavenia na TV ostanú. Vráti nový obsah slotu (to isté poradie,
/// nová CRC-32), keď ho treba zmeniť; `None` = iný súbor, poškodený slot alebo bez riadku `hlasenia_von=` (vráti sa
/// bajt po bajte ako doteraz).
pub fn bez_odpovede_hlaseni(cesta: &str, obsah: &[u8]) -> Option<Vec<u8>> {
    let c = cesta.to_ascii_lowercase();
    let zaklad = c.strip_suffix("-1").or_else(|| c.strip_suffix("-2"))?;
    if zaklad != SLOT_NASTAVENI_TV || obsah.len() < HLAVICKA_SLOTU + 4 || &obsah[..4] != ZNACKA_SLOTU {
        return None;
    }
    let dlzka = u32::from_le_bytes(obsah[12..16].try_into().ok()?) as usize;
    if obsah.len() != HLAVICKA_SLOTU + dlzka + 4 {
        return None;
    }
    let (s_hlavickou, crc) = obsah.split_at(HLAVICKA_SLOTU + dlzka);
    if crate::zip::crc32(s_hlavickou) != u32::from_le_bytes(crc.try_into().ok()?) {
        return None;
    }
    let text = std::str::from_utf8(&s_hlavickou[HLAVICKA_SLOTU..]).ok()?;
    let je_hlasenie = |r: &str| r.split_once('=').is_some_and(|(k, _)| k.trim() == KLUC_HLASENI);
    if !text.lines().any(je_hlasenie) {
        return None;
    }
    let novy: String = text.split_inclusive('\n').filter(|r| !je_hlasenie(r)).collect();
    let mut v = Vec::with_capacity(HLAVICKA_SLOTU + novy.len() + 4);
    v.extend_from_slice(&obsah[..12]);
    v.extend_from_slice(&(novy.len() as u32).to_le_bytes());
    v.extend_from_slice(novy.as_bytes());
    let c = crate::zip::crc32(&v);
    v.extend_from_slice(&c.to_le_bytes());
    Some(v)
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H364:** odpoveď z TV na hlásenia chýb sa pri „Zachovať nastavenia“ neprenesie – riadok `hlasenia_von=`
    /// preč zo slotu nastavení Domova (poradie ostane, CRC nová); iné súbory, poškodený slot a slot bez riadku nič.
    #[test]
    fn h364_bez_odpovede_hlaseni() {
        let slot = |poradie: u64, t: &str| {
            let mut v = b"OS3\x01".to_vec();
            v.extend_from_slice(&poradie.to_le_bytes());
            v.extend_from_slice(&(t.len() as u32).to_le_bytes());
            v.extend_from_slice(t.as_bytes());
            let c = crate::zip::crc32(&v);
            v.extend_from_slice(&c.to_le_bytes());
            v
        };
        let s = slot(7, "# hlavicka\njazyk=sk\nhlasenia_von=ano\nvelkost_pisma=vacsie\n");
        let n = bez_odpovede_hlaseni("ORCHIDEA/NASTAVENIA/DOMOV/nastavenia-2", &s).unwrap();
        assert_eq!(n, slot(7, "# hlavicka\njazyk=sk\nvelkost_pisma=vacsie\n"));
        let s = slot(8, "jazyk=sk\nhlasenia_von=nie");
        assert_eq!(
            bez_odpovede_hlaseni("orchidea/nastavenia/domov/NASTAVENIA-1", &s).unwrap(),
            slot(8, "jazyk=sk\n")
        );
        assert_eq!(
            bez_odpovede_hlaseni("ORCHIDEA/NASTAVENIA/DOMOV/nastavenia-1", &slot(1, "jazyk=sk\n")),
            None
        );
        assert_eq!(
            bez_odpovede_hlaseni("ORCHIDEA/NASTAVENIA/DOMOV/pocasie-1", &slot(1, "hlasenia_von=ano\n")),
            None
        );
        let mut zle = slot(1, "hlasenia_von=ano\n");
        zle[20] ^= 1;
        assert_eq!(bez_odpovede_hlaseni("ORCHIDEA/NASTAVENIA/DOMOV/nastavenia-1", &zle), None, "poškodený");
    }
    use crate::oddiel::{SuborNaOddiel, zapis_subory};
    use std::io::Cursor;

    /// Riedky disk v pamäti (len zapísané kusy po 64 KiB) – obraz karty 8 GB bez 8 GB pamäte.
    #[derive(Default)]
    struct Riedky {
        kusy: std::collections::HashMap<u64, Vec<u8>>,
        poz: u64,
    }
    const KUS: u64 = 64 << 10;
    impl Read for Riedky {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            for (i, x) in b.iter_mut().enumerate() {
                let p = self.poz + i as u64;
                *x = self.kusy.get(&(p / KUS)).map_or(0, |k| k[(p % KUS) as usize]);
            }
            self.poz += b.len() as u64;
            Ok(b.len())
        }
    }
    impl Write for Riedky {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            for (i, x) in b.iter().enumerate() {
                let p = self.poz + i as u64;
                self.kusy.entry(p / KUS).or_insert_with(|| vec![0; KUS as usize])[(p % KUS) as usize] = *x;
            }
            self.poz += b.len() as u64;
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl Seek for Riedky {
        fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
            if let SeekFrom::Start(n) = p {
                self.poz = n;
            }
            Ok(self.poz)
        }
    }

    fn mbr(prvy: u32) -> [u8; 512] {
        let mut s = [0u8; 512];
        s[446] = 0x80;
        s[450] = 0x0C;
        s[454..458].copy_from_slice(&8192u32.to_le_bytes());
        s[458..462].copy_from_slice(&prvy.to_le_bytes());
        s[510] = 0x55;
        s[511] = 0xAA;
        s
    }

    fn obsah(cesta: &str, n: u64) -> Vec<u8> {
        (0..n).map(|i| (i as u8) ^ (cesta.len() as u8).wrapping_mul(31)).collect()
    }

    #[test]
    fn h263_strom_druheho_oddielu_a_pravidlo() {
        let mut d = Riedky::default();
        let sektorov = 2_105_344u64 + 5_000_000;
        d.seek(SeekFrom::Start(0)).unwrap();
        d.write_all(&mbr(2_097_152)).unwrap();
        let z =
            oddiel::vytvor(&mut d, sektorov, 0x1234_5678, oddiel::MENOVKA_KARTY, &mut |_| Ok(())).unwrap();
        let cesty = [
            ("ORCHIDEA/NASTAVENIA/S3/prihlasenie-1", 300u64),
            ("ORCHIDEA/NASTAVENIA/DOMOV/zberac-1", 9000),
            ("ORCHIDEA/ALBUM/sukromne/0123456789abcdef.jpg", 70_000),
            ("ORCHIDEA/PAMAT/PLAGATY/a.jpg", 5000),
            ("HYBRID/data.img", 3 << 20),
            ("HYBRID/doplnky/balik_1.0_arm64.deb", 12_345),
            ("MERANIA/m1.txt", 10),
            ("Čítaj ma – dlhé meno súboru.txt", 0),
        ];
        let subory: Vec<SuborNaOddiel> = cesty
            .iter()
            .map(|(c, n)| SuborNaOddiel { cesta: (*c).into(), dlzka: *n, cas: Some((0x5A8E, 0x6000)) })
            .collect();
        zapis_subory(&mut d, &z, 1_796_000_000, &subory, &mut |i, w| {
            w.write_all(&obsah(cesty[i].0, cesty[i].1))
        })
        .unwrap();
        assert_eq!(druhy_oddiel(&mut d), Some(z));
        assert_eq!(cislo_zvazku(&mut d, &z), Some(0x1234_5678));
        let zv = Zvazok::otvor(&mut d, &z).unwrap();
        let s = zv.subory(&mut d).unwrap();
        let mut ocakavane: Vec<&str> = cesty.iter().map(|c| c.0).collect();
        ocakavane.sort();
        assert_eq!(s.iter().map(|p| p.cesta.as_str()).collect::<Vec<_>>(), ocakavane);
        for p in &s {
            let n = cesty.iter().find(|c| c.0 == p.cesta).unwrap().1;
            assert_eq!((p.dlzka, p.cas), (n, (0x5A8E, 0x6000)), "{}", p.cesta);
            let mut w = Vec::new();
            zv.citaj_subor(&mut d, p, &mut w).unwrap();
            assert!(w == obsah(&p.cesta, n), "{}", p.cesta);
        }
        let zachovane: Vec<&str> = s
            .iter()
            .filter(|p| rozhodni(&p.cesta) == Rozhodnutie::Zachovat)
            .map(|p| p.cesta.as_str())
            .collect();
        assert_eq!(zachovane.len(), 6, "{zachovane:?}");
        assert!(!zachovane.iter().any(|c| c.contains("PLAGATY") || c.starts_with("MERANIA")));
        assert!(matches!(rozhodni("System Volume Information/WPSettings.dat"), Rozhodnutie::Vynechat(_)));
        assert!(matches!(rozhodni("orchidea/pamat/setrice/x/ZOZNAM.TXT"), Rozhodnutie::Vynechat(_)));
        assert_eq!(rozhodni("ORCHIDEA/PAMAT/S3/pamat-1"), Rozhodnutie::Zachovat);
        assert_eq!(rozhodni("HYBRID/debian13-arm64.sqfs"), Rozhodnutie::Zachovat);
        assert!(s.iter().all(|p| zv.je_cely(p)));
        let mut zly = s.iter().find(|p| p.cesta == "HYBRID/data.img").unwrap().clone();
        zly.dlzka += 1 << 20;
        assert!(!zv.je_cely(&zly), "reťaz kratšia než dĺžka");
        assert!(zv.citaj_subor(&mut d, &zly, &mut Vec::new()).unwrap_err().contains("kratšia"));
        // karta bez 2. oddielu, iný zväzok
        let mut prazdna = Cursor::new(vec![0u8; 1 << 20]);
        assert_eq!(druhy_oddiel(&mut prazdna), None);
    }

    #[test]
    fn h263_kratke_mena_a_zmazane() {
        let mut o = vec![0u8; 4 * 32];
        o[..11].copy_from_slice(b"SKLENIK TXT");
        o[28] = 5;
        o[32..43].copy_from_slice(b"ZMAZANY TXT");
        o[32] = 0xE5;
        o[64..75].copy_from_slice(b"POZNAMKATXT");
        o[64 + 12] = 0x18;
        o[96..107].copy_from_slice(b"ORCHIDEA   ");
        o[96 + 11] = 0x08;
        let p = polozky_priecinka(&o);
        assert_eq!(p.iter().map(|p| p.meno.as_str()).collect::<Vec<_>>(), ["SKLENIK.TXT", "poznamka.txt"]);
    }
}
