//! Karta SKLENÍKA: tabuľka oddielov MBR, oddiel FAT32 a súbor nastavenia `SKLENIK.TXT`.
//!
//! Spoločné pre SADIČ (pripraví nastavenie pri zápise) a KLÍČ (prečíta ho pri štarte priamo z karty, len
//! na čítanie, bez pripájania súborového systému – karta sa nikdy nepoškodí).
//!
//! SADIČ obraz nemení na disku počítača – nastavenie zariadenia (meno, Wi-Fi, jazyk) sa pripraví ako
//! **záplaty** (posun v obraze + nové bajty), ktoré sa uplatnia počas zápisu na kartu. Súbor
//! `SKLENIK.TXT` má v obraze pevnú veľkosť, takže sa prepíše na mieste bez zásahu do štruktúry FAT.

use std::io::{self, Read, Seek, SeekFrom};

/// Veľkosť sektora v obraze.
pub const SEKTOR: u64 = 512;
/// Meno súboru nastavenia v adresári FAT (8.3, veľkými písmenami).
const MENO_NASTAVENIA: &[u8; 11] = b"SKLENIK TXT";

/// Zmena obrazu: od posunu `posun` sa zapíšu bajty `data`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zaplata {
    pub posun: u64,
    pub data: Vec<u8>,
}

/// Uplatní záplaty na kus obrazu, ktorý začína na posune `zaciatok`.
pub fn uplatni(zaplaty: &[Zaplata], zaciatok: u64, kus: &mut [u8]) {
    let koniec = zaciatok + kus.len() as u64;
    for z in zaplaty {
        let (od, po) = (z.posun.max(zaciatok), (z.posun + z.data.len() as u64).min(koniec));
        if od < po {
            let (i, j) = ((od - zaciatok) as usize, (od - z.posun) as usize);
            let n = (po - od) as usize;
            kus[i..i + n].copy_from_slice(&z.data[j..j + n]);
        }
    }
}

fn citaj_na(z: &mut (impl Read + Seek), posun: u64, n: usize) -> io::Result<Vec<u8>> {
    let mut b = vec![0u8; n];
    z.seek(SeekFrom::Start(posun))?;
    z.read_exact(&mut b)?;
    Ok(b)
}

fn u16_na(b: &[u8], i: usize) -> u64 {
    u16::from_le_bytes([b[i], b[i + 1]]) as u64
}

fn u32_na(b: &[u8], i: usize) -> u64 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as u64
}

/// Oddiel FAT32 v obraze.
#[derive(Debug, Clone, Copy)]
struct Fat32 {
    /// Posun začiatku oddielu (bajty).
    oddiel: u64,
    bps: u64,
    spc: u64,
    rezervovane: u64,
    fat_sektorov: u64,
    pocet_fat: u64,
    korenovy: u64,
    /// Sektorov súborového systému (BPB_TotSec32, pri FAT32 je BPB_TotSec16 = 0).
    sektorov: u64,
}

impl Fat32 {
    fn najdi(z: &mut (impl Read + Seek)) -> Result<Fat32, String> {
        let mbr = citaj_na(z, 0, 512).map_err(|e| format!("obraz sa nedá prečítať: {e}"))?;
        if mbr[510..512] != [0x55, 0xAA] {
            return Err("obraz nemá tabuľku oddielov (MBR)".into());
        }
        let zaznam = (0..4)
            .map(|i| &mbr[446 + 16 * i..462 + 16 * i])
            .find(|p| matches!(p[4], 0x0B | 0x0C))
            .ok_or("obraz nemá oddiel FAT32")?;
        Fat32::na(z, u32_na(zaznam, 8) * SEKTOR)
    }

    /// H182: oddiel FAT32, ktorý začína na bajte `oddiel` (napr. druhý oddiel obrazu).
    fn na(z: &mut (impl Read + Seek), oddiel: u64) -> Result<Fat32, String> {
        let vbr = citaj_na(z, oddiel, 512).map_err(|e| format!("oddiel FAT32 sa nedá prečítať: {e}"))?;
        if &vbr[82..90] != b"FAT32   " || vbr[510..512] != [0x55, 0xAA] {
            return Err("prvý oddiel nie je platný FAT32".into());
        }
        let f = Fat32 {
            oddiel,
            bps: u16_na(&vbr, 11),
            spc: vbr[13] as u64,
            rezervovane: u16_na(&vbr, 14),
            pocet_fat: vbr[16] as u64,
            fat_sektorov: u32_na(&vbr, 36),
            korenovy: u32_na(&vbr, 44),
            sektorov: match u16_na(&vbr, 19) {
                0 => u32_na(&vbr, 32),
                n => n,
            },
        };
        if !matches!(f.bps, 512 | 1024 | 2048 | 4096) || f.spc == 0 || f.pocet_fat == 0 {
            return Err("poškodená hlavička FAT32".into());
        }
        Ok(f)
    }

    fn velkost_klastra(&self) -> u64 {
        self.bps * self.spc
    }

    /// Prvý sektor dátovej oblasti (od začiatku oddielu).
    fn data(&self) -> u64 {
        self.rezervovane + self.pocet_fat * self.fat_sektorov
    }

    fn klaster(&self, c: u64) -> u64 {
        self.oddiel + (self.data() + (c - 2) * self.spc) * self.bps
    }

    /// Počet klastrov dátovej oblasti (fatgen103: CountofClusters).
    fn klastrov(&self) -> u64 {
        self.sektorov.saturating_sub(self.data()) / self.spc
    }

    fn dalsi(&self, z: &mut (impl Read + Seek), c: u64) -> Result<Option<u64>, String> {
        let posun = self.oddiel + self.rezervovane * self.bps + c * 4;
        let b = citaj_na(z, posun, 4).map_err(|e| format!("FAT sa nedá prečítať: {e}"))?;
        let n = u32_na(&b, 0) & 0x0FFF_FFFF;
        Ok(if (2..0x0FFF_FFF8).contains(&n) { Some(n) } else { None })
    }

    /// Reťaz klastrov od `c` (s ochranou pred zacyklením).
    fn retaz(&self, z: &mut (impl Read + Seek), mut c: u64) -> Result<Vec<u64>, String> {
        let mut out = vec![c];
        while let Some(n) = self.dalsi(z, c)? {
            if out.len() > 1 << 20 {
                return Err("reťaz klastrov FAT je zacyklená".into());
            }
            out.push(n);
            c = n;
        }
        Ok(out)
    }
}

/// Nájde súbor nastavenia v koreňovom adresári; vráti jeho klastre a veľkosť.
fn najdi_nastavenie(z: &mut (impl Read + Seek), f: &Fat32) -> Result<(Vec<u64>, u64), String> {
    for c in f.retaz(z, f.korenovy)? {
        let blok = citaj_na(z, f.klaster(c), f.velkost_klastra() as usize).map_err(|e| e.to_string())?;
        for zaznam in blok.chunks_exact(32) {
            match zaznam[0] {
                0x00 => {
                    return Err("obraz neobsahuje súbor SKLENIK.TXT (nie je to obraz ORCHIDEA OS?)".into());
                }
                0xE5 => continue,
                _ => {}
            }
            if zaznam[11] & 0x18 == 0 && &zaznam[0..11] == MENO_NASTAVENIA {
                let prvy = (u16_na(zaznam, 20) << 16) | u16_na(zaznam, 26);
                let velkost = u32_na(zaznam, 28);
                return Ok((f.retaz(z, prvy)?, velkost));
            }
        }
    }
    Err("obraz neobsahuje súbor SKLENIK.TXT".into())
}

/// Záplaty, ktoré do súboru `SKLENIK.TXT` zapíšu `text` (doplnený medzerami na pôvodnú veľkosť).
pub fn zaplaty_nastavenia(z: &mut (impl Read + Seek), text: &str) -> Result<Vec<Zaplata>, String> {
    let f = Fat32::najdi(z)?;
    let (klastre, velkost) = najdi_nastavenie(z, &f)?;
    let mut obsah = text.as_bytes().to_vec();
    if obsah.len() + 1 > velkost as usize {
        return Err(format!("nastavenie má {} B, miesto v obraze je {velkost} B", obsah.len()));
    }
    obsah.resize(velkost as usize - 1, b' ');
    obsah.push(b'\n');
    let k = f.velkost_klastra() as usize;
    Ok(obsah
        .chunks(k)
        .zip(klastre)
        .map(|(kus, c)| Zaplata { posun: f.klaster(c), data: kus.to_vec() })
        .collect())
}

/// Prečíta obsah súboru nastavenia (na kontrolu po zápise alebo pri `priprav`).
pub fn citaj_nastavenie(z: &mut (impl Read + Seek)) -> Result<String, String> {
    let f = Fat32::najdi(z)?;
    let (klastre, velkost) = najdi_nastavenie(z, &f)?;
    let mut obsah = Vec::new();
    for c in klastre {
        obsah.extend(citaj_na(z, f.klaster(c), f.velkost_klastra() as usize).map_err(|e| e.to_string())?);
    }
    obsah.truncate(velkost as usize);
    Ok(String::from_utf8_lossy(&obsah).trim_end().to_string())
}

/// Meno 8.3 položky adresára FAT („vdec“ → `VDEC       `, „sm1hevc.bin“ → `SM1HEVC BIN`); `None`, ak sa
/// do 8.3 nezmestí.
fn meno_83(meno: &str) -> Option<[u8; 11]> {
    let (zaklad, pripona) = meno.rsplit_once('.').unwrap_or((meno, ""));
    if zaklad.is_empty() || zaklad.len() > 8 || pripona.len() > 3 || !meno.is_ascii() {
        return None;
    }
    let mut m = [b' '; 11];
    m[..zaklad.len()].copy_from_slice(zaklad.to_ascii_uppercase().as_bytes());
    m[8..8 + pripona.len()].copy_from_slice(pripona.to_ascii_uppercase().as_bytes());
    Some(m)
}

/// Prečíta súbor z oddielu FAT32 karty podľa cesty s menami 8.3 (napr. `amlogic/vdec/sm1hevc.bin`) – R174:
/// firmvér dekodéra videa je na karte ako samostatný súbor (licencia Amlogic nedovoľuje vložiť ho do jadra).
pub fn citaj_subor(z: &mut (impl Read + Seek), cesta: &str) -> Result<Vec<u8>, String> {
    let f = Fat32::najdi(z)?;
    citaj_subor_z(z, &f, cesta)
}

/// H182: ako [`citaj_subor`], ale z oddielu FAT32, ktorý začína na bajte `oddiel` (napr. obsah druhého oddielu
/// obrazu `ORCHIDEA/OBRAZ.TXT`).
pub fn citaj_subor_na(z: &mut (impl Read + Seek), oddiel: u64, cesta: &str) -> Result<Vec<u8>, String> {
    let f = Fat32::na(z, oddiel)?;
    citaj_subor_z(z, &f, cesta)
}

fn citaj_subor_z(z: &mut (impl Read + Seek), f: &Fat32, cesta: &str) -> Result<Vec<u8>, String> {
    let casti: Vec<&str> = cesta.split('/').filter(|c| !c.is_empty()).collect();
    let mut adresar = f.korenovy;
    for (i, cast) in casti.iter().enumerate() {
        let meno = meno_83(cast).ok_or_else(|| format!("meno „{cast}“ nie je v tvare 8.3"))?;
        let posledna = i + 1 == casti.len();
        let mut najdene = None;
        'hladaj: for c in f.retaz(z, adresar)? {
            let blok = citaj_na(z, f.klaster(c), f.velkost_klastra() as usize).map_err(|e| e.to_string())?;
            for zaznam in blok.chunks_exact(32) {
                match zaznam[0] {
                    0x00 => break 'hladaj,
                    0xE5 => continue,
                    _ => {}
                }
                // dlhé mená (atribút 0x0F) a menovka zväzku sa preskočia; adresár má bit 0x10
                if zaznam[11] & 0x0F == 0x0F || zaznam[11] & 0x08 != 0 || zaznam[0..11] != meno {
                    continue;
                }
                let je_adresar = zaznam[11] & 0x10 != 0;
                if je_adresar == posledna {
                    continue;
                }
                najdene = Some(((u16_na(zaznam, 20) << 16) | u16_na(zaznam, 26), u32_na(zaznam, 28)));
                break 'hladaj;
            }
        }
        let (prvy, velkost) = najdene.ok_or_else(|| format!("na karte chýba {cesta}"))?;
        if !posledna {
            adresar = prvy;
            continue;
        }
        let mut obsah = Vec::with_capacity(velkost as usize);
        if velkost > 0 {
            for c in f.retaz(z, prvy)? {
                obsah.extend(
                    citaj_na(z, f.klaster(c), f.velkost_klastra() as usize).map_err(|e| e.to_string())?,
                );
                if obsah.len() as u64 >= velkost {
                    break;
                }
            }
        }
        obsah.truncate(velkost as usize);
        return Ok(obsah);
    }
    Err("prázdna cesta".into())
}

// ---- A19: prvý oddiel nových kariet 1 GiB – skrátený obraz (voľné klastre sa nezapisujú) ----

/// A19: koniec skráteného obrazu sa zarovnáva na 4 MiB – ako oddiely karty (mazacie bloky pamäte flash).
pub const ZAROVNANIE_OBRAZU: u64 = 4 << 20;

/// A19: rozmery obrazu karty podľa tabuľky oddielov MBR a tabuliek FAT prvého oddielu FAT32.
///
/// Prvý oddiel nových kariet má od 4. 12. 2026 **1 GiB**, od 14. 12. 2026 (H263) **4 GiB** (staršie karty 256 MiB
/// a 1 GiB – tie sa nemenia; tabuľka generácií `sklenik_korene::oddiel::GENERACIE`). Väčšinu z
/// neho tvoria **voľné klastre**: klaster je voľný, keď má v tabuľke FAT hodnotu 0 (fatgen103), a jeho obsah
/// súborový systém nečíta – kto klaster pridelí, zapíše ho (súbor) alebo vynuluje (priečinok). Obraz z CI
/// preto končí za posledným použitým klastrom a Zapisovač na kartu zapíše len túto časť (nie ~3,9 GiB núl);
/// vo voľnej časti oddielu ostane, čo na karte bolo predtým (v CI overené na obraze s náhodnými bajtmi:
/// fsck.fat, ovládač vfat).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rozmery {
    /// Koniec posledného oddielu podľa tabuľky MBR (bajty od začiatku karty) – menšia karta obraz neunesie.
    pub koniec_oddielov: u64,
    /// Koniec použitej časti prvého oddielu FAT32 (bajty od začiatku karty): vyhradená oblasť, všetky kópie
    /// FAT a klastre, ktoré niektorá kópia FAT označuje ako použité. Za ním sú v oddiele len voľné klastre.
    pub koniec_udajov: u64,
}

impl Rozmery {
    /// Dĺžka skráteného obrazu: koniec použitej časti zaokrúhlený nahor na [`ZAROVNANIE_OBRAZU`], najviac po
    /// koniec oddielov.
    pub fn dlzka_skrateneho(&self) -> u64 {
        let zaokruhlene = self.koniec_udajov.div_ceil(ZAROVNANIE_OBRAZU) * ZAROVNANIE_OBRAZU;
        zaokruhlene.min(self.koniec_oddielov.max(self.koniec_udajov))
    }

    /// Nesie súbor obrazu s dĺžkou `dlzka` bajtov všetky použité klastre prvého oddielu?
    pub fn over_subor(&self, dlzka: u64) -> Result<(), String> {
        if dlzka < self.koniec_udajov {
            return Err(format!(
                "obraz je neúplný: má {} MiB, údaje prvého oddielu siahajú po {} MiB – stiahnite ho znova",
                dlzka >> 20,
                self.koniec_udajov.div_ceil(1 << 20)
            ));
        }
        Ok(())
    }

    /// Unesie disk s `velkost` bajtmi všetky oddiely obrazu (A19: prvý oddiel je dlhší než súbor obrazu)?
    pub fn over_disk(&self, velkost: u64) -> Result<(), String> {
        if self.koniec_oddielov > velkost {
            return Err(format!(
                "oddiely obrazu siahajú po {} MiB, disk má len {} MiB – treba väčšiu kartu",
                self.koniec_oddielov.div_ceil(1 << 20),
                velkost >> 20
            ));
        }
        Ok(())
    }
}

/// A19: rozmery obrazu (aj skráteného) – koniec oddielov podľa MBR a koniec použitej časti prvého oddielu
/// FAT32 podľa všetkých kópií tabuľky FAT. Chyba, ak obraz nemá MBR s oddielom FAT32 alebo tabuľka FAT v ňom
/// nie je celá.
pub fn rozmery(z: &mut (impl Read + Seek)) -> Result<Rozmery, String> {
    let f = Fat32::najdi(z)?;
    let mbr = citaj_na(z, 0, 512).map_err(|e| format!("obraz sa nedá prečítať: {e}"))?;
    let koniec_oddielov = (0..4)
        .map(|i| &mbr[446 + 16 * i..462 + 16 * i])
        .filter(|p| p[4] != 0)
        .map(|p| (u32_na(p, 8) + u32_na(p, 12)) * SEKTOR)
        .max()
        .unwrap_or(0);
    // záznamy FAT za počtom klastrov sú len výplň posledného sektora tabuľky
    let zaznamov = (f.klastrov() + 2).min(f.fat_sektorov * f.bps / 4);
    let mut posledny = f.korenovy.max(2);
    let mut b = vec![0u8; 1 << 20];
    for k in 0..f.pocet_fat {
        let tabulka = f.oddiel + (f.rezervovane + k * f.fat_sektorov) * f.bps;
        let mut i = 0u64;
        while i < zaznamov {
            let n = ((zaznamov - i) * 4).min(b.len() as u64) as usize;
            z.seek(SeekFrom::Start(tabulka + i * 4))
                .and_then(|_| z.read_exact(&mut b[..n]))
                .map_err(|e| format!("tabuľka FAT sa nedá prečítať (neúplný obraz?): {e}"))?;
            for (j, e) in b[..n].chunks_exact(4).enumerate() {
                let c = i + j as u64;
                if c >= 2 && u32_na(e, 0) & 0x0FFF_FFFF != 0 {
                    posledny = posledny.max(c);
                }
            }
            i += n as u64 / 4;
        }
    }
    let koniec_fat = f.oddiel + f.data() * f.bps;
    Ok(Rozmery { koniec_oddielov, koniec_udajov: f.klaster(posledny + 1).max(koniec_fat) })
}

// ---- H263: prvý oddiel nových kariet 4 GiB; záložné rozloženie 1 GiB (A19) z toho istého obrazu ----

/// H263: prvý oddiel kariet A19 (1 GiB, sektory) – záložné rozloženie Zapisovača, keby zavádzač Androidu na X96
/// (s905_autoscript, u-boot.ext z 1. oddielu) prvý oddiel 4 GiB nečítal (neoverené).
pub const PRVY_1_GIB: u64 = 2_097_152;

/// Adresa CHS konca oddielu (geometria 255 hláv × 63 sektorov) – mimo rozsahu FE FF FF (platí LBA).
fn chs(lba: u64) -> [u8; 3] {
    let c = lba / (255 * 63);
    if c > 1023 {
        return [0xFE, 0xFF, 0xFF];
    }
    let (h, s) = ((lba / 63) % 255, lba % 63 + 1);
    [h as u8, (s as u8 & 0x3F) | ((c >> 2) as u8 & 0xC0), c as u8]
}

/// **H263 – záložné rozloženie:** záplaty, ktoré z obrazu s prvým oddielom 4 GiB urobia kartu s prvým oddielom
/// `sektorov` (napr. [`PRVY_1_GIB`]) – **len sa skráti** oddiel a súborový systém FAT32, nič sa nepresúva: záznam č. 1
/// v MBR (dĺžka, koniec CHS), BPB_TotSec32 v zavádzacom sektore a jeho zálohe a počet voľných klastrov v FSInfo
/// (aj zálohe). Tabuľky FAT ostanú dlhšie, než treba (fatgen103 to dovoľuje – FAT musí pokryť aspoň všetky klastre),
/// dátová oblasť začína tam, kde bola, takže všetky súbory ostávajú na svojom mieste. Chyba, keď by použitá časť
/// oddielu nebola v kratšom oddiele alebo by ostalo menej ako 65 525 klastrov (už nie FAT32).
pub fn zaplaty_prveho_oddielu(z: &mut (impl Read + Seek), sektorov: u64) -> Result<Vec<Zaplata>, String> {
    let mbr = citaj_na(z, 0, 512).map_err(|e| format!("obraz sa nedá prečítať: {e}"))?;
    if mbr[510..512] != [0x55, 0xAA] || !matches!(mbr[450], 0x0B | 0x0C) {
        return Err("obraz nemá prvý oddiel FAT32 v MBR".into());
    }
    let (zac, dlzka) = (u32_na(&mbr, 454), u32_na(&mbr, 458));
    if sektorov == dlzka {
        return Ok(Vec::new());
    }
    let f = Fat32::na(z, zac * SEKTOR)?;
    if sektorov > dlzka || f.bps != SEKTOR || f.sektorov != dlzka {
        return Err(format!("prvý oddiel obrazu ({dlzka} sektorov) sa na {sektorov} sektorov skrátiť nedá"));
    }
    let novy = Fat32 { sektorov, ..f };
    if novy.klastrov() < 65_525 {
        return Err("skrátený prvý oddiel by už nebol FAT32".into());
    }
    let r = rozmery(z)?;
    if r.koniec_udajov > (zac + sektorov) * SEKTOR {
        return Err(format!(
            "údaje prvého oddielu obrazu siahajú po {} MiB – kratší prvý oddiel ich neunesie",
            r.koniec_udajov.div_ceil(1 << 20)
        ));
    }
    // použité klastre v kratšom oddiele (prvá kópia FAT; rozmery() overili, že za ním nie je nič použité)
    let mut pouzite = 0u64;
    let tabulka = f.oddiel + f.rezervovane * f.bps;
    let mut i = 2u64;
    while i < novy.klastrov() + 2 {
        let n = (novy.klastrov() + 2 - i).min(1 << 18);
        let b = citaj_na(z, tabulka + i * 4, (n * 4) as usize).map_err(|e| format!("tabuľka FAT: {e}"))?;
        pouzite += b.chunks_exact(4).filter(|e| u32_na(e, 0) & 0x0FFF_FFFF != 0).count() as u64;
        i += n;
    }
    let vbr = citaj_na(z, f.oddiel, 512).map_err(|e| format!("zavádzací sektor: {e}"))?;
    let (zaloha, fsinfo) = (u16_na(&vbr, 50), u16_na(&vbr, 48));
    let mut zaplaty = vec![
        Zaplata { posun: 451, data: chs(zac + sektorov - 1).to_vec() },
        Zaplata { posun: 458, data: (sektorov as u32).to_le_bytes().to_vec() },
    ];
    let volne = ((novy.klastrov() - pouzite) as u32).to_le_bytes().to_vec();
    for sektor in [0, zaloha].into_iter().filter(|&s| s < f.rezervovane) {
        zaplaty.push(Zaplata {
            posun: f.oddiel + sektor * SEKTOR + 32,
            data: (sektorov as u32).to_le_bytes().to_vec(),
        });
    }
    for sektor in [fsinfo, zaloha + fsinfo].into_iter().filter(|&s| s > 0 && s < f.rezervovane) {
        let s = citaj_na(z, f.oddiel + sektor * SEKTOR, 512).map_err(|e| format!("FSInfo: {e}"))?;
        if u32_na(&s, 0) == 0x4161_5252 && u32_na(&s, 484) == 0x6141_7272 {
            zaplaty.push(Zaplata { posun: f.oddiel + sektor * SEKTOR + 488, data: volne.clone() });
        }
    }
    Ok(zaplaty)
}

/// R131: rada, kam zariadenie postaviť, aby zostalo chladné (SADIČ ju ukáže po zápise, KLÍČ pri zdroji
/// tepla). Domáci radiátor hreje hlavne stúpajúcim teplým vzduchom, zvislá doska sa chladí lepšie a kovová
/// krabička je oproti plastovej o ~20 °C chladnejšia (meranie 21. 11. 2026).
pub const RADA_UMIESTNENIE: &str = "Aby zariadenie zostalo chladné: postavte ho zvislo, nie nad radiátor a aspoň 10 cm od zdrojov tepla (radiátor, slnko, iné zariadenia); kovová krabička chladí lepšie než plastová.";

/// A11: povolené roly zariadenia (`rola=` v SKLENIK.TXT).
pub const ROLY: [&str; 1] = ["zberac"];

/// Nastavenie zariadenia.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Nastavenie {
    pub meno: Option<String>,
    pub wifi: Option<String>,
    pub wifi_heslo: Option<String>,
    pub jazyk: Option<String>,
    /// Samomeranie pri štarte (R122): `Some(false)` = vypnuté; inak zapnuté.
    pub meranie: Option<bool>,
    /// R247: kľúč domácnosti pre zberač meraní (LOVEC ZBERAČ) – Zapisovač ho dá na každú kartu, ktorú zapíše
    /// na tomto počítači; krabička ním šifruje výsledky pre zberač v miestnej sieti.
    pub zberac: Option<[u8; 32]>,
    /// A11: rola zariadenia – `zberac` = server zberača meraní (RPi č. 7): nemeria, prijíma merania krabičiek.
    pub rola: Option<String>,
    /// **H340:** obraz u používateľa (`rezim=pouzivatel` – [`NastavenieZariadenia::pouzivatel`]); kľúč domácnosti
    /// pre zberač sa vtedy nezapíše.
    pub pouzivatel: bool,
    /// **H357, H364:** pri prvom štarte sa opýtať na hlásenia chýb (`hlasenia_von=ano|nie`) – píše sa len pri obraze
    /// u používateľa; súhlas nedáva (ten je len voľba na krabičke).
    pub hlasenia_von: Option<bool>,
    /// **H501:** hlavná cesta hlásení – vlastné relé (`hlasenia_rele2=`, `hlasenia_tema2=`), z `KLUCE/rele.txt`
    /// počítača vlastníka; píše sa len pri obraze u používateľa.
    pub hlasenia_rele2: Option<ReleHlaseni>,
}

/// **H501:** adresa a téma vlastného relé hlásení v `SKLENIK.TXT`. Adresa nie je v kóde ani v obraze.
#[derive(Clone, PartialEq, Eq)]
pub struct ReleHlaseni {
    adresa: String,
    tema: String,
}

impl std::fmt::Debug for ReleHlaseni {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReleHlaseni(…)")
    }
}

impl ReleHlaseni {
    /// `None` = neplatná adresa ([`platna_adresa_rele`]) alebo téma ([`platna_tema_rele`]).
    pub fn nove(adresa: &str, tema: &str) -> Option<ReleHlaseni> {
        (platna_adresa_rele(adresa) && platna_tema_rele(tema))
            .then(|| ReleHlaseni { adresa: adresa.into(), tema: tema.into() })
    }

    pub fn adresa(&self) -> &str {
        &self.adresa
    }

    pub fn tema(&self) -> &str {
        &self.tema
    }

    /// Riadky do `SKLENIK.TXT`.
    fn riadky(&self) -> String {
        format!("{KLUC_RELE2}={}\n{KLUC_TEMA2}={}\n", self.adresa, self.tema)
    }

    /// Text `SKLENIK.TXT` s týmto relé namiesto doterajšieho (karta zapisovaná so „Zachovať nastavenia“).
    pub fn do_textu(&self, text: &str) -> String {
        let mut t = bez_rele_hlaseni(text);
        t += &self.riadky();
        t
    }
}

const KLUC_RELE2: &str = "hlasenia_rele2";
const KLUC_TEMA2: &str = "hlasenia_tema2";

/// Text `SKLENIK.TXT` bez riadkov relé hlásení (obraz na rozdávanie adresu relé nenesie).
pub fn bez_rele_hlaseni(text: &str) -> String {
    text.lines()
        .filter(|r| !matches!(r.split('=').next().unwrap_or("").trim(), KLUC_RELE2 | KLUC_TEMA2))
        .map(|r| format!("{r}\n"))
        .collect()
}

/// Adresa relé: `https://` a meno hostiteľa malými písmenami, bez cesty, portu a prihlásenia; nie verejné `ntfy.sh`
/// (tam ide záložná cesta). Rovnaké pravidlo má KLÍČ (`sklenik_korene::hlasenia::rele`).
pub fn platna_adresa_rele(a: &str) -> bool {
    a.strip_prefix("https://").is_some_and(|h| {
        (3..=100).contains(&h.len())
            && h.contains('.')
            && !h.starts_with(['.', '-'])
            && !h.ends_with(['.', '-'])
            && h.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
            && h != "ntfy.sh"
            && !h.ends_with(".ntfy.sh")
    })
}

/// Téma relé: 24–64 znakov `A–Z a–z 0–9 _ -`.
pub fn platna_tema_rele(t: &str) -> bool {
    (24..=64).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// **H340 – obraz u používateľa** (kľúč rodiny kamaráta vlastníka): riadok `rezim=pouzivatel` v `SKLENIK.TXT`. Zapíše
/// ho Zapisovač („Pripraviť obraz pre používateľa“) a pri ďalšom zápise takého obrazu ho prenesie
/// ([`rezim_pouzivatela_v_texte`]). Krabičky vlastníka ho nemajú – pre ne sa nič nemení.
pub const REZIM_POUZIVATEL: &str = "pouzivatel";
/// **H340:** predvolené časy obrazu u používateľa (vlastník 20. 12.): šetrič po 5 min, vypnutie obrazu po 2 h
/// nečinnosti (riadky `zhasni=`/`vypni=` v SKLENIK.TXT majú prednosť; šetrič sa mení v Nastaveniach na TV).
pub const POUZIVATEL_ZHASNI_MIN: u32 = 5;
pub const POUZIVATEL_VYPNI_MIN: u32 = 120;
/// **H340:** predvolený jazyk obrazu u používateľa (riadok `jazyk=` má prednosť).
pub const POUZIVATEL_JAZYK: &str = "sk";

/// **H340:** má text `SKLENIK.TXT` riadok `rezim=pouzivatel`? (Zapisovač – prenesie ho pri zápise obrazu.)
pub fn rezim_pouzivatela_v_texte(text: &str) -> bool {
    NastavenieZariadenia::z_textu(text).0.pouzivatel
}

/// Hodnota áno/nie (`ano`, `áno`, `1`, `zapnute` / `nie`, `0`, `vypnute`).
pub fn ano_nie(v: &str) -> Option<bool> {
    match v.trim().to_lowercase().as_str() {
        "ano" | "áno" | "1" | "zapnute" | "zapnuté" | "yes" | "on" => Some(true),
        "nie" | "0" | "vypnute" | "vypnuté" | "no" | "off" => Some(false),
        _ => None,
    }
}

impl Nastavenie {
    /// Z argumentov tvaru `kľúč=hodnota`.
    pub fn z_argumentov<'a>(argumenty: impl Iterator<Item = &'a str>) -> Result<Nastavenie, String> {
        let mut n = Nastavenie::default();
        for a in argumenty {
            let (k, v) =
                a.split_once('=').ok_or_else(|| format!("nastavenie „{a}“ má mať tvar kľúč=hodnota"))?;
            let v = Some(v.to_string());
            match k {
                "meno" => n.meno = v,
                "wifi" => n.wifi = v,
                "wifi_heslo" => n.wifi_heslo = v,
                "jazyk" => n.jazyk = v,
                "meranie" => {
                    n.meranie = Some(
                        ano_nie(v.as_deref().unwrap_or(""))
                            .ok_or_else(|| "meranie: ano alebo nie".to_string())?,
                    )
                }
                "rola" => n.rola = v,
                // H340: obraz u používateľa
                "rezim" if v.as_deref() == Some(REZIM_POUZIVATEL) => n.pouzivatel = true,
                // H357, H364: otázka na hlásenia chýb pri prvom štarte
                "hlasenia_von" => {
                    n.hlasenia_von = Some(
                        ano_nie(v.as_deref().unwrap_or(""))
                            .ok_or_else(|| "hlasenia_von: ano alebo nie".to_string())?,
                    )
                }
                "rezim" => return Err(format!("rezim: len {REZIM_POUZIVATEL}")),
                _ => {
                    return Err(format!(
                        "neznáme nastavenie „{k}“ (povolené: meno, wifi, wifi_heslo, jazyk, meranie, rola, rezim, hlasenia_von)"
                    ));
                }
            }
        }
        n.over()?;
        Ok(n)
    }

    pub fn je_prazdne(&self) -> bool {
        *self == Nastavenie::default()
    }

    fn over(&self) -> Result<(), String> {
        if let Some(m) = &self.meno
            && !platne_meno(m)
        {
            return Err(
                "meno zariadenia: 1 až 32 znakov a–z, 0–9 a pomlčka (nie na začiatku ani na konci)".into()
            );
        }
        if let Some(w) = &self.wifi
            && (w.is_empty() || w.len() > 32 || w.contains(['\n', '\r']))
        {
            return Err("názov Wi-Fi: 1 až 32 bajtov, bez nových riadkov".into());
        }
        match (&self.wifi, &self.wifi_heslo) {
            (None, Some(_)) => return Err("heslo Wi-Fi bez názvu siete".into()),
            (_, Some(h)) if !(8..=63).contains(&h.len()) || !h.bytes().all(|c| (0x20..0x7F).contains(&c)) => {
                return Err("heslo Wi-Fi (WPA2): 8 až 63 znakov ASCII".into());
            }
            _ => {}
        }
        if let Some(j) = &self.jazyk
            && !(2..=5).contains(&j.len())
        {
            return Err("jazyk: kód ako sk, en, cs".into());
        }
        if let Some(r) = &self.rola
            && !ROLY.contains(&r.as_str())
        {
            return Err(format!("rola: jedna z {}", ROLY.join(", ")));
        }
        Ok(())
    }

    /// Text súboru `SKLENIK.TXT`. Heslo Wi-Fi sa neukladá – len odvodený kľúč WPA (PSK).
    pub fn text(&self) -> String {
        let mut t = String::from("# ORCHIDEA OS – nastavenie zariadenia (zapísal ORCHIDEA Zapisovač)\n");
        if let Some(m) = &self.meno {
            t += &format!("meno={m}\n");
        }
        if let Some(w) = &self.wifi {
            t += &format!("wifi={w}\n");
            if let Some(h) = &self.wifi_heslo {
                let psk = wpa_psk(h, w);
                t += "wifi_psk=";
                t.extend(psk.iter().map(|b| format!("{b:02x}")));
                t += "\n";
            }
        }
        if let Some(j) = &self.jazyk {
            t += &format!("jazyk={j}\n");
        }
        if let Some(m) = self.meranie {
            t += &format!("meranie={}\n", if m { "ano" } else { "nie" });
        }
        if self.pouzivatel {
            // krátko – miesto pre SKLENIK.TXT v obraze je 4 KB (význam v `uplatni_rezim_pouzivatela`)
            t += &format!("# obraz u používateľa (H340)\nrezim={REZIM_POUZIVATEL}\n");
            // H357, H364: otázka na hlásenia chýb pri prvom štarte – predvolene nie
            t += &format!("hlasenia_von={}\n", if self.hlasenia_von == Some(true) { "ano" } else { "nie" });
            // H501: hlavná cesta hlásení
            t += &self.hlasenia_rele2.as_ref().map_or(String::new(), ReleHlaseni::riadky);
        }
        // H340: obraz u používateľa nemá kľúč domácnosti – krabička nič neposiela zberaču
        if let Some(k) = self.zberac.as_ref().filter(|_| !self.pouzivatel) {
            t += "zberac=";
            t.extend(k.iter().map(|b| format!("{b:02x}")));
            t += "\n";
        }
        if let Some(r) = &self.rola {
            t += &format!("rola={r}\n");
        }
        let blok = blok_prepinacov();
        if self.hlasenia_rele2.is_some() {
            // H501: s adresou relé by sa text s vysvetlivkami nezmestil do 4 KB miesta v obraze – prepínače sú všetky,
            // z vysvetliviek ostane len nadpis
            t.extend(
                blok.lines().filter(|r| !r.starts_with("# ") || r.contains("---")).map(|r| format!("{r}\n")),
            );
        } else {
            t += &blok;
        }
        t
    }
}

/// Nastavenie, ako ho prečíta zariadenie zo súboru `SKLENIK.TXT` (heslo Wi-Fi tam nikdy nie je – len kľúč).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NastavenieZariadenia {
    pub meno: Option<String>,
    pub wifi: Option<String>,
    pub wifi_psk: Option<[u8; 32]>,
    pub jazyk: Option<String>,
    /// Samomeranie pri štarte (R122): `Some(false)` = vypnuté, inak zapnuté.
    pub meranie: Option<bool>,
    /// Obraz TV krabičky (R158): `chladny` (predvolené), `ostry` (plné rozlíšenie, 16 bitov) alebo
    /// `povodny` (1080p @ 60 Hz, 32 bitov – ako pred R158).
    pub obraz: Option<String>,
    /// Po koľkých minútach pokoja sa obraz začierni (0 = nikdy; R158).
    pub zhasni_min: Option<u32>,
    /// Po koľkých minútach pokoja sa obraz vypne (0 = nikdy; R158).
    pub vypni_min: Option<u32>,
    /// Tepelný pokus namiesto bežného samomerania (R160): `Some(false)` = nikdy, `Some(true)` = pri každom
    /// štarte, `None` (`pokus=raz`, predvolené) = **raz na každom zariadení** pre každú verziu karty (R199).
    pub pokus: Option<bool>,
    /// Skúška hardvérového dekodéra videa pri štarte (R165) – vlastné toky s presne známym obrazom:
    /// `Some(true)` = áno (H.264 a HEVC), inak len zoznam formátov dekodéra.
    pub video: Option<bool>,
    /// Ovládanie televízora cez HDMI CEC (R181): `ano` (predvolené – zapína aj uspáva TV), `zapni` (len
    /// zapína), `nie`.
    pub cec: Option<String>,
    /// R183 – prepínače noviniek na hľadanie chyby: `novinky=nie` vypne všetky naraz, inak každá zvlášť.
    pub novinky: Option<bool>,
    /// R184 – dlhý test hardvéru (~3 h): skúška videa, tepelný pokus, záťaž jadier a pamäte, chladnutie.
    pub dlhy_test: Option<bool>,
    /// A8 – domovská obrazovka TV (Domov) namiesto stavovej obrazovky (`domov=ano`); predvolené nie.
    pub domov: Option<bool>,
    /// Novinky vypnuté jednotlivo (kľúče z [`NOVINKY`]).
    pub vypnute: Vec<String>,
    /// R195 – teplota v izbe pri štarte (°C) z teplomera: presné okolie a vlastný ohrev (bez nej ich KLÍČ
    /// odhaduje z teploty pri štarte – pri teplom štarte nesprávne).
    /// V desatinách °C (245 = 24,5 °C).
    pub izba: Option<i32>,
    /// R247: kľúč domácnosti pre zberač meraní (`zberac=` – 64 šestnástkových znakov).
    pub zberac: Option<[u8; 32]>,
    /// A11: rola zariadenia (`rola=zberac` – server zberača meraní).
    pub rola: Option<String>,
    /// A16 (R9, 4. 12. 2026): kalendár mien na Domove TV – `cz` (české mená, potom slovenské), `sk` (slovenské,
    /// potom české), `ziadny`; prázdne alebo chýba = predvolený podľa jazyka (mená sa neprekladajú). Význam
    /// kódu (aj s diakritikou, napr. `žiadny`) určí balík `orchidea-lokalizacia` (`KalendarMien::z_kodu`).
    pub kalendar_mien: Option<String>,
    /// H187 (O2) – spúšťací USB kľúč spí medzi zápismi ako pred H187 (R159): `Some(true)` = áno; inak (predvolené
    /// `nie`) bdie – 9. 12. 2026 sa kľúč 02 X96 po uspaní nespamätal (H184). Ostatné USB úložiská spia vždy (R159).
    /// Samostatný prepínač s predvolením `nie` (novinky z [`NOVINKY`] sú predvolene zapnuté).
    pub usb_kluc_spi: Option<bool>,
    /// **H212** – krabička vlastníka robí raz za deň výťah verejných tematických zoznamov zo servera S3 pre zberač
    /// (`vytah_verejnych_zoznamov=ano`); predvolené (chýba) aj `nie` = nie.
    pub vytah_verejnych: Option<bool>,
    /// **H229** – cesta zvuku filmu do televízora (`zvuk_vystup=`): `automaticky` (H269: už nie predvolené) –
    /// podľa EDID televízora priechod, LPCM s viac kanálmi alebo stereo; `stereo` – vždy náš dekodér a stereo;
    /// `priechod_vypnuty` – automaticky, ale bez priechodu. Bez riadku v Nastaveniach TV (vlastník: jednoduché
    /// nastavenia).
    pub zvuk_vystup: Option<ZvukVystup>,
    /// **H284** – nočný tepelný pokus (`nocny_pokus=`): `nie`, `ano` alebo kód opatrenia (`siet`, `takt_cpu`, `ddr`,
    /// `pamat_vpu`); chýba alebo prázdne = predvolené podľa zariadenia (rozhodne KLÍČ – `nocny_pokus.rs`). Karta
    /// overí len tvar (malé písmená, číslice, `_`), význam kódu určí KLÍČ. Do šablóny SKLENIK.TXT sa nepíše (4 KB).
    pub nocny_pokus: Option<String>,
    /// **H301/H308** – AI agent v krabičke Hýfa (`hyfa=ano`, stará voľba `robot=ano` platí ďalej – platí posledný
    /// z oboch riadkov): proces `hyfa` v krabičke používa Domov a S3 celý deň ako človek (presné údaje o teple
    /// a stabilite); predvolené (chýba) aj `nie` = vypnutá. Do šablóny SKLENIK.TXT sa nepíše (4 KB) – verejné obrazy ju
    /// nikdy nezapnú. **H334:** chýba = rozhoduje `hyfa_krabicky=` v HYFA.TXT vlastníka (zberač v domácej sieti);
    /// `nie` = miestne veto (má prednosť aj pred diaľkou); `ano` platí vždy.
    pub robot: Option<bool>,
    /// **H462 – robot „typický deň“ na meranie požiadaviek na server S3** (`robot_meranie=ano`): Hýfa raz denne
    /// prejde Kinovňu ako bežná domácnosť (rozvrh [`Self::robot_rozvrh`]) a jej požiadavky sa rátajú ako človek
    /// (pole `robot=` v `S3_POZIADAVKY`). Predvolené (chýba) aj `nie` = vypnutý; pri `rezim=pouzivatel` vždy vypnutý.
    /// Do šablóny SKLENIK.TXT sa nepíše.
    pub robot_meranie: Option<bool>,
    /// **H462** – časy blokov robota (`robot_rozvrh=7:30,10:00,15:00,18:30` – ráno, dopoludnie, popoludnie,
    /// večer; `-` blok vynechá). Karta overí len tvar, význam určí KLÍČ. Chýba = predvolený rozvrh.
    pub robot_rozvrh: Option<String>,
    /// **H317** – Hýfa smie odomykať zdroje pri zmerane lepšom chladení (`hyfa_odomykanie=ano`: gigabit, strop
    /// 1908 MHz, 4 jadrá pri filme, rýchlejšie plagáty – vždy o jeden stupeň so štítom). Predvolené (chýba) aj `nie`
    /// = len v tieni (zapisuje, čo by urobila). Do šablóny SKLENIK.TXT sa nepíše (4 KB).
    pub hyfa_odomykanie: Option<bool>,
    /// **H317** – oprava súborového systému dátovej časti Hýfou (`hyfa_oprava=ano`): pri chybách FAT sa opýta človeka
    /// na obrazovke a opraví len po potvrdení; predvolené (chýba) aj `nie` = len správa. Do šablóny sa nepíše.
    pub hyfa_oprava: Option<bool>,
    /// **H302** – kontrola novej verzie (`aktualizacie=`): `vyvoj` (predvolené, aj keď riadok chýba – krabičky
    /// vlastníka) = raz za 10 min; `bezne` (pre ostatných) = pri štarte a raz za 12 h. `Some(true)` = bežný režim.
    /// Do šablóny SKLENIK.TXT sa nepíše (4 KB).
    pub aktualizacie_bezne: Option<bool>,
    /// **H305** – film 4K v režime 2160p (`vystup_4k=ano`, len 24/25/30 Hz a len keď ho televízor ponúka); predvolené
    /// (chýba) aj `nie` = výstup 1080p a 4K obraz zmenší škálovač VPU. Do šablóny SKLENIK.TXT sa nepíše (4 KB).
    pub vystup_4k: Option<bool>,
    /// **H340 – obraz u používateľa** (`rezim=pouzivatel`): [`NastavenieZariadenia::z_textu`] po rozbore uplatní
    /// [`NastavenieZariadenia::uplatni_rezim_pouzivatela`] – každý, kto SKLENIK.TXT číta (KLÍČ, Domov, prehrávač),
    /// dostane to isté. Do šablóny SKLENIK.TXT sa nepíše (4 KB) – píše ho len Zapisovač pri obraze u používateľa.
    pub pouzivatel: bool,
    /// **H350** – aktualizácie obrazu u používateľa z vydania GitHubu `pouzivatel-stabilne` (`aktualizacie_pouzivatel=`):
    /// chýba aj `ano` = zapnuté (podpísaný kanál, skúška a návrat R264), `nie` = vypnuté. Platí len pri
    /// `rezim=pouzivatel`; Zapisovač ho nepíše ani nemení. Do šablóny sa nepíše (4 KB).
    pub aktualizacie_pouzivatel: Option<bool>,
    /// **H431 K0 (B, 25. 12. 2026)** – sonda sťahovania z Kinovne (`sonda_k0=ano`): KLÍČ pri prvom otvorenom detaile
    /// filmu zistí, čo server dovoľuje (do denníka a čiernej skrinky len mená polí a čísla, nič nesťahuje). Chýba aj
    /// `nie` = vypnutá. Zapína ju vlastník na skúšku; do šablóny sa nepíše (4 KB).
    pub sonda_k0: bool,
    /// **H464 (A, 26. 12. 2026)** – jednorazová sonda archívu IPTV (`iptv_sonda=ano`): KLÍČ po 2 min pokoja (nie
    /// počas pozerania) zistí, čo dovoľuje archív Xtream (dni archívu, EPG, štandardné adresy archívu, stopy
    /// a jazyky) – do denníka a čiernej skrinky len čísla a štruktúra. Chýba aj `nie` = vypnutá. Do šablóny sa nepíše.
    pub iptv_sonda: bool,
    /// **H356** – kanál aktualizácií obrazu u používateľa (`kanal_pouzivatel=stabilny|skuska`): chýba aj `stabilny` =
    /// vydanie `pouzivatel-stabilne`; `skuska` (`Some(true)`) = vydanie `pouzivatel-skuska` (skúška vlastníka na 02
    /// pred vydaním rodine). Podpis aj overenie sú rovnaké. Do šablóny sa nepíše (4 KB).
    pub kanal_pouzivatel_skuska: Option<bool>,
    /// **H357, H364** – pri prvom štarte sa opýtať na hlásenia chýb (`hlasenia_von=ano|nie`, pole Zapisovača „Pri
    /// prvom štarte sa opýtať na hlásenia chýb“, predvolene nie). Chýba = nie. **H364:** `ano` súhlas **nedáva** –
    /// krabička sa pri prvom štarte raz opýta a platí len voľba urobená na krabičke (H360: až potom posiela KLÍČ
    /// šifrované súhrny a kritické chyby vlastníkovi, `docs/hlasenia-pouzivatel.md`). Do šablóny sa nepíše (4 KB) –
    /// píše ho Zapisovač pri obraze u používateľa.
    pub hlasenia_von: Option<bool>,
    /// **H501** – vlastné relé hlásení (`hlasenia_rele2=https://…`, `hlasenia_tema2=…`); platí, len keď sú oba riadky a
    /// oba platné, inak idú hlásenia doterajšou (záložnou) cestou. Na diaľku sa nemení.
    pub hlasenia_rele2: Option<ReleHlaseni>,
    /// **H347 (vlastník 21. 12.: „chyba siete nesmie byť taká, že sa sieťový adaptér prepne do spánku, do režimu
    /// 10 Mb ani z gigabitu na nižší režim“)** – úspory, ktoré siahajú na linku (`siet_uspora=`): uspanie čipu siete
    /// (R170/R191), 10 Mb/s v pokoji a prepínanie rýchlosti za behu (R159, H281, H300, H303), kratší časovač EEE
    /// (H285). Chýba aj `nie` = **vypnuté** ([`SIET_USPORA_PREDVOLENA`]) – linka sa dohodne raz pri pripojení
    /// a EEE je vypnuté; `ano` = ako pred H347 (po Vianociach skúška po jednej krabičke). Do šablóny sa nepíše (4 KB).
    pub siet_uspora: Option<bool>,
    /// **H347** – pevný strop rýchlosti linky (`siet_rychlost=100`), napr. ak by čip siete IC Plus IP1001 (X96) nebol
    /// na gigabite stabilný; nastaví sa raz pri pripojení a ďalej sa nemení. Chýba, `auto` alebo `1000` = plná
    /// ponuka čipu (bežná autonegociácia). Do šablóny sa nepíše (4 KB).
    pub siet_rychlost: Option<u32>,
    /// **H351** – obnova televízora pri filme (`obnova_filmu=podla_filmu|60|50`): `podla_filmu` = režim podľa
    /// snímkovej frekvencie ako doteraz (23,976 sn./s → 23,976 Hz); `60` = film 23,976/24/30 sn./s na 60 Hz (rozvrh
    /// 3:2 podľa hodín zvuku, ako Android na X96), 25/50 sn./s ostáva podľa filmu (ako doteraz); `50` = všetko, čo
    /// nie je 30/60 sn./s, na 50 Hz. Chýba = rozhodne KLÍČ (obraz u používateľa na Amlogic `60`, inak `podla_filmu`). Do šablóny sa
    /// nepíše (4 KB).
    pub obnova_filmu: Option<ObnovaFilmu>,
    /// **H351 – skúška plynulosti** (`film_bez_zvuku=ano`): film z hardvérového dekodéra bez zvukovej stopy
    /// (monotónne hodiny namiesto hodín zvuku) – porovnanie, či vynechávanie súvisí s hodinami zvuku. Chýba aj `nie`
    /// = so zvukom; pri obraze u používateľa vždy `nie`. Do šablóny sa nepíše (4 KB).
    pub film_bez_zvuku: Option<bool>,
    /// **H483** – krabička si pozadia šetriča Filmy sťahuje sama z TMDB (`setric_pozadia_sama=ano`, len s kľúčom TMDB,
    /// pomaly – 1 titul za 90 s, najviac 100 za deň). Chýba aj `nie` = nič sama (vlastník 27. 12.: pozadia pribalí na
    /// kľúč a dá zberač v domácej sieti; zo servera Kinovne pre šetrič nikdy nič). Do šablóny sa nepíše (4 KB).
    pub setric_pozadia_sama: Option<bool>,
}

/// **H351:** voľba `obnova_filmu=` v SKLENIK.TXT – podľa čoho sa volí obnova televízora pri filme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObnovaFilmu {
    /// Obnova = snímková frekvencia filmu (alebo jej násobok) – ako pred H351.
    PodlaFilmu,
    /// 60 Hz pre film 23,976/24/30/60 sn./s (3:2), 25/50 sn./s podľa filmu (ako doteraz).
    Hz60,
    /// 50 Hz pre všetko okrem 30/60 sn./s.
    Hz50,
}

impl ObnovaFilmu {
    /// Rozbor hodnoty zo SKLENIK.TXT (`podla_filmu`, `film`, `auto`, `60`, `50`; aj s „Hz“).
    pub fn z_textu(v: &str) -> Option<ObnovaFilmu> {
        let v = v.trim().to_ascii_lowercase();
        let v = v.strip_suffix("hz").unwrap_or(&v).trim_end();
        match v {
            "podla_filmu" | "podľa_filmu" | "film" | "auto" => Some(ObnovaFilmu::PodlaFilmu),
            "60" => Some(ObnovaFilmu::Hz60),
            "50" => Some(ObnovaFilmu::Hz50),
            _ => None,
        }
    }

    /// Slovo do denníka a do SKLENIK.TXT.
    pub fn slovo(self) -> &'static str {
        match self {
            ObnovaFilmu::PodlaFilmu => "podla_filmu",
            ObnovaFilmu::Hz60 => "60",
            ObnovaFilmu::Hz50 => "50",
        }
    }
}

/// **H347:** predvolené úspory siete, ktoré siahajú na linku – vypnuté (jediné miesto, kde sa dajú vrátiť všetkým
/// krabičkám naraz; jednotlivo riadok `siet_uspora=ano` v SKLENIK.TXT).
pub const SIET_USPORA_PREDVOLENA: bool = false;

/// **H229 (vlastník 12. 12. 00:22: „ide o všetky TV – zistí sa, či TV podporuje priechod, a použije sa; ak
/// nepodporuje, treba niečo dobré“):** voľba cesty zvuku `zvuk_vystup=` v SKLENIK.TXT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ZvukVystup {
    /// podľa EDID: priechod, inak LPCM s viac kanálmi, inak stereo
    Automaticky,
    /// vždy náš dekodér a stereo LPCM – **H269:** predvolené (aj keď riadok chýba), kým priechod do TV nie je overený
    /// (02 X96 Max Plus 14. 12.: AC-3 aj E-AC-3 priechodom bez chyby odoslané, televízor ticho)
    #[default]
    Stereo,
    /// podľa EDID, ale nikdy priechod
    PriechodVypnuty,
    /// **H331:** priechod AC-3 a E-AC-3 **výslovne zvolený** – aj do televízora, ktorý v EDID hlási len 2 reproduktory
    /// (automatika doň od H331 Dolby neposiela, dekóduje krabička); ostatné ako `Automaticky`
    Priechod,
}

impl ZvukVystup {
    /// Hodnota z SKLENIK.TXT (`automaticky`, `stereo`, `priechod_vypnuty`, H331 `priechod`; veľké písmená nevadia).
    pub fn z_textu(t: &str) -> Option<ZvukVystup> {
        match t.trim().to_ascii_lowercase().as_str() {
            "automaticky" => Some(ZvukVystup::Automaticky),
            "stereo" => Some(ZvukVystup::Stereo),
            "priechod_vypnuty" => Some(ZvukVystup::PriechodVypnuty),
            "priechod" => Some(ZvukVystup::Priechod),
            _ => None,
        }
    }

    /// Hodnota pre SKLENIK.TXT a denník.
    pub fn kod(self) -> &'static str {
        match self {
            ZvukVystup::Automaticky => "automaticky",
            ZvukVystup::Stereo => "stereo",
            ZvukVystup::PriechodVypnuty => "priechod_vypnuty",
            ZvukVystup::Priechod => "priechod",
        }
    }
}

/// R183 – blok prepínačov do SKLENIK.TXT (píše ho SADIČ a doplní ho aj KLÍČ, ak chýba): všetko zapnuté,
/// vlastník len prepína `ano` na `nie`.
pub fn blok_prepinacov() -> String {
    let mut t = String::from(
        "\n# --- PREPÍNAČE (ano = zapnuté, nie = vypnuté) ---\n\
         # tepelný pokus 2 h 15 min: raz = sám raz na každom zariadení (s ním aj skúška videa), ano = pri každom\n\
         # štarte, nie = nikdy (R199)\n\
         pokus=raz\n\
         # skúška dekodéra videa pri každom štarte\n\
         video=nie\n\
         # dlhý test hardvéru na noc (~3 h): video, tepelný pokus, záťaž jadier a pamäte, chladnutie\n\
         dlhy_test=nie\n\
         # ovládanie televízora cez HDMI: ano = zapína aj uspáva TV, zapni = len zapína, nie = vôbec\n\
         cec=ano\n\
         # hľadanie chyby: novinky=nie vypne všetky novinky naraz, inak každá zvlášť\n\
         novinky=ano\n\
         # teplota v izbe pri štarte z teplomera (°C), napr. izba=24,5 – presné okolie; prázdne = odhad KLÍČA\n\
         izba=\n\
         # domovská obrazovka TV (Domov) s ovládačom – po štarte rovno Domov; nie = stavová obrazovka (A8, H267)\n\
         domov=ano\n\
         # spúšťací USB kľúč spí medzi zápismi: nie = bdie (H187), ano = spí ako predtým (R159)\n\
         usb_kluc_spi=nie\n\
         # výťah verejných tematických zoznamov zo servera S3 pre zberač raz za deň (H212; vlastník 14. 12.: zapnutý)\n\
         vytah_verejnych_zoznamov=ano\n\
         # zvuk filmu do TV: stereo (predvolené – H269), automaticky (priechod podľa TV, skúšobne), priechod_vypnuty (H229)\n\
         zvuk_vystup=stereo\n",
    );
    for (k, popis) in NOVINKY {
        t += &format!("# {popis}\n{k}=ano\n");
    }
    t
}

/// R183 – novinky od karty 4edb1db (posledná overená na televízore), ktoré sa dajú vypnúť v SKLENIK.TXT:
/// (kľúč, čo robí).
pub const NOVINKY: [(&str, &str); 25] = [
    ("merac_pamate", "merač toku pamäte DDR (R162, R176)"),
    ("takt_obrazu", "takt obvodu obrazu VPU (R166, R182)"),
    ("merac_taktov", "merač taktov čipu a debugfs (R166)"),
    ("casovace", "zlúčené časovače KLÍČA (R169)"),
    ("siet", "sieť podľa potreby a spánok čipu siete (R159, R170)"),
    ("dekoder", "dekodér videa – firmvér, skúšky, ovládač (R165, R174)"),
    ("spanok_jadier", "hlboký spánok jadier (R167)"),
    ("radice", "odpojenie eMMC a Wi-Fi (R178)"),
    ("casovac_budenia", "spoločný časovač budenia – hlboký spánok aj pre cpu0 (R186)"),
    (
        "straz_hdmi",
        "monitor linky HDMI (strážca linky) – oprava zaseknutého televízora, reštart linky (R185)",
    ),
    ("hdmi_bez_kodovania", "Full HD bez kódovania signálu ako RPi – nie = kóduje ako hlavné jadro (R187)"),
    ("usb_strom", "celý strom USB spí v pokoji – klávesnica, myš, čip siete, rozbočovače (R191)"),
    ("siet_spi", "čip siete spí aj s káblom, kým sieť nič nepotrebuje – kábel sa overí raz za 5 min (R191)"),
    (
        "obraz_kms",
        "RPi: obraz cez vlastný ovládač KMS – nie = obrazovka od firmvéru, od ďalšieho štartu (R190)",
    ),
    (
        "pokoj_napatie",
        "RPi 2/3, Zero 2 W: nižšie napätie čipu len v pokoji (−50 mV) s poistkou, od ďalšieho štartu (R198)",
    ),
    (
        "hevc_meranie",
        "meranie vlastného dekodéra HEVC pri prvom pokuse na zariadení – zhoda a rýchlosť (R223)",
    ),
    ("zvuk_hdmi", "zvuk cez HDMI – krátky skúšobný tón 1 kHz pri štarte, výsledok v zázname (R226)"),
    (
        "hdmi_bez_dopytu",
        "RPi: popis monitora cez I2C raz za 2 min namiesto každých 10 s – menej budení (R227)",
    ),
    ("kontrolka_pokojna", "blikajúca kontrolka (tep srdca na Odroide) svieti trvalo – menej budení (R231)"),
    (
        "internet",
        "internet – adresa z routera (DHCP), preklad mien (DNS), čas zo siete (SNTP); KLÍČ nepočúva na žiadnom porte (R268)",
    ),
    (
        "hlasitost_cec",
        "+ / − / stlmiť ovládača krabičky cez CEC televízoru (AV prijímaču) – nie = len softvérová hlasitosť (H73)",
    ),
    (
        "chladne_prehravanie",
        "chladné prehrávanie – film s hardvérovým dekodérom pri nižšom takte a najviac 2 jadrách, adaptívne; TV \
         krabičky, Odroid C4 a RPi s chladnou sadou (H86)",
    ),
    (
        "takt_dekodera",
        "takt dekodéra videa VDEC_1 podľa filmu – IPTV SD 250 MHz, 1080p25/30 333 MHz, pri nestíhaní 666 (H260)",
    ),
    (
        "takt_obrazu_pri_obraze",
        "takt obvodu obrazu VPU aj pri zapnutom obraze – Domov Full HD 333 MHz, šetrič 500 MHz, film 666 (H260)",
    ),
    (
        "takt_vpu_film",
        "takt VPU pri filme do 30 Hz 500 MHz (H276) – od 16. 12. vypnuté v kóde, pruhy na TV (A H295)",
    ),
];

/// **H281:** novinky, ktoré sa do šablóny SKLENIK.TXT **nepíšu** (miesto pre SKLENIK.TXT v obraze je 4 KB a blok
/// prepínačov ho už takmer zaplnil), ale riadok `kluc=nie` ich vypne rovnako ako [`NOVINKY`]. Predvolene zapnuté.
pub const NOVINKY_BEZ_SABLONY: [(&str, &str); 16] = [
    ("siet_film", "sieť pri filme na gigabit len pri trvalej potrebe (H281)"),
    (
        "najucinnejsi_takt",
        "TV krabička: procesor na energeticky najúčinnejšom takte 1608 MHz okrem 2 s po klávese (H281)",
    ),
    ("prehlad_cipu", "S905X3: prehľad úsporných stavov čipu pri štarte, len čítanie (H281)"),
    (
        "siet_meranie",
        "sieť: úsporný režim EEE a meranie siete počas filmu – riadky SIET_USPORA a FILM_SIET_TEPLO (H285)",
    ),
    (
        "siet_lpi",
        "sieť: úsporný režim EEE nastúpi po 50 ms ticha namiesto 1 s – len keď ho vie aj router, nie počas filmu (H285)",
    ),
    (
        "predchladenie",
        "plánovanie práce podľa tepla (predchladenie) – po filme a pri detaile filmu čaká práca Domova na pozadí, \
         potom ide v dávkach; riadky PREDCHLADENIE (H287)",
    ),
    (
        "siet_bez_gigabitu",
        "sieť: čip siete bez úsporného režimu EEE (napr. IP1001 na 02 X96) natrvalo 100 Mb/s, ani pri filme nie gigabit; \
         riadok SIET_BEZ_GIGABITU (H300)",
    ),
    (
        "cierny_iny_vstup",
        "TV: kým televízor cez CEC hlási iný vstup, Domov čierny (malý čierny buffer); späť hneď pri návrate TV \
         na krabičku alebo pri klávese (H300)",
    ),
    (
        "osd_pas",
        "film: rovina OSD a titulkov len ako pás okolo viditeľného obsahu, ak ho ovládač obrazu prijme (H300)",
    ),
    (
        "siet_4k",
        "sieť: gigabit len na čas filmu s tokom nad 60 Mb/s (4K remux) a poistka pri vyprázdňovaní zásobníka, aj nad \
         stropom H300; po filme hneď 100 Mb/s – riadky SIET_FILM_4K a SIET_POISTKA (H303)",
    ),
    (
        "hevc_10bit",
        "S905X3: serveru S3 hlásiť HEVC Main 10 do 1080p, keď jadro vie Main 10 (parameter sklenik_hevc_main10, H304)",
    ),
    (
        "hevc_4k",
        "S905X3: serveru S3 hlásiť HEVC do 3840×2160, keď jadro vie 4K (parameter sklenik_hevc_4k, H305)",
    ),
    (
        "hdr",
        "S905X3: serveru S3 hlásiť HDR10, HDR10+ a HLG (Dolby Vision 7/8 ako HDR10); do TV HDR10 podľa EDID, inak obraz          ako SDR – riadky EDID_HDR a FILM_HDR (H309)",
    ),
    (
        "teplo_4k_brzda",
        "film 4K: nad 75 °C trvalo (2 úseky po 30 s) sa film zastaví a detail ponúkne verziu FHD – riadok \
         S3_4K_TEPLO_FILM (H325)",
    ),
    (
        "hdr_osd",
        "film HDR: jas ponuky a titulkov podľa krivky výstupu (biela 203 cd/m² – ITU-R BT.2408), nie najvyšší jas TV \
         (H325)",
    ),
    (
        "zvuk_bez_restartu",
        "film S3: iná zvuková stopa (iný kodek či počet kanálov) bez nového prehrávača – nový dekodér zvuku, výstup \
         zvuku ostáva; inak ako doteraz nový prehrávač – riadok FILM_ZVUK_VOLBA udalost=prepnute_bez_restartu (H349)",
    ),
];

impl NastavenieZariadenia {
    /// Je novinka zapnutá? (R183)
    pub fn novinka(&self, kluc: &str) -> bool {
        self.novinky != Some(false) && !self.vypnute.iter().any(|v| v == kluc)
    }

    /// **H347:** smú úspory siete meniť linku (uspanie čipu, 10 Mb/s, prepínanie rýchlosti, kratší časovač EEE)?
    /// Predvolene nie ([`SIET_USPORA_PREDVOLENA`]).
    pub fn siet_uspora(&self) -> bool {
        self.siet_uspora.unwrap_or(SIET_USPORA_PREDVOLENA)
    }

    /// **H347:** najvyššia rýchlosť linky (Mb/s), ktorú krabička ponúkne pri pripojení – 1000 (plná ponuka čipu)
    /// alebo 100 (`siet_rychlost=100`).
    pub fn strop_linky_mbs(&self) -> u32 {
        self.siet_rychlost.unwrap_or(1000)
    }
}

impl NastavenieZariadenia {
    /// Prečíta text súboru. Súbor sa dá upraviť aj ručne, preto sa neplatné riadky len vynechajú
    /// a vrátia sa ako upozornenia.
    pub fn z_textu(text: &str) -> (NastavenieZariadenia, Vec<String>) {
        let mut n = NastavenieZariadenia::default();
        let mut upozornenia = Vec::new();
        let mut rele2 = (None, None);
        for (i, riadok) in text.lines().enumerate() {
            let riadok = riadok.trim();
            if riadok.is_empty() || riadok.starts_with('#') {
                continue;
            }
            let Some((k, v)) = riadok.split_once('=') else {
                upozornenia.push(format!("riadok {}: chýba „=“", i + 1));
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "meno" if platne_meno(v) => n.meno = Some(v.to_string()),
                "wifi" if !v.is_empty() && v.len() <= 32 => n.wifi = Some(v.to_string()),
                "zberac" => match hex32(v) {
                    Some(k) => n.zberac = Some(k),
                    None => upozornenia
                        .push(format!("riadok {}: kľúč zberača má mať 64 šestnástkových znakov", i + 1)),
                },
                "wifi_psk" => match hex32(v) {
                    Some(k) => n.wifi_psk = Some(k),
                    None => upozornenia
                        .push(format!("riadok {}: kľúč Wi-Fi má mať 64 šestnástkových znakov", i + 1)),
                },
                "jazyk"
                    if (2..=5).contains(&v.len())
                        && v.bytes().all(|c| c.is_ascii_alphabetic() || c == b'-') =>
                {
                    n.jazyk = Some(v.to_ascii_lowercase())
                }
                "kalendar_mien" if v.is_empty() => n.kalendar_mien = None,
                "kalendar_mien"
                    if v.chars().count() <= 16 && v.chars().all(|c| c.is_alphabetic() || c == '_') =>
                {
                    n.kalendar_mien = Some(v.to_lowercase())
                }
                "kalendar_mien" => {
                    upozornenia.push(format!("riadok {}: kalendar_mien má byť cz, sk alebo ziadny", i + 1))
                }
                "rola" if ROLY.contains(&v) => n.rola = Some(v.to_string()),
                "rola" => upozornenia.push(format!("riadok {}: rola má byť {}", i + 1, ROLY.join(" alebo "))),
                "meranie" => match ano_nie(v) {
                    Some(m) => n.meranie = Some(m),
                    None => upozornenia.push(format!("riadok {}: meranie má byť ano alebo nie", i + 1)),
                },
                "pokus" if v.eq_ignore_ascii_case("raz") || v.is_empty() => n.pokus = None,
                "pokus" => match ano_nie(v) {
                    Some(m) => n.pokus = Some(m),
                    None => upozornenia.push(format!("riadok {}: pokus má byť raz, ano alebo nie", i + 1)),
                },
                "video" => match ano_nie(v) {
                    Some(m) => n.video = Some(m),
                    None => upozornenia.push(format!("riadok {}: video má byť ano alebo nie", i + 1)),
                },
                "cec" => match v.to_lowercase().as_str() {
                    "nie" | "0" | "no" | "off" => n.cec = Some("nie".into()),
                    "zapni" | "zapnut" | "zapnúť" => n.cec = Some("zapni".into()),
                    "ano" | "áno" | "1" | "yes" | "on" => n.cec = Some("ano".into()),
                    _ => upozornenia.push(format!("riadok {}: cec má byť ano, zapni alebo nie", i + 1)),
                },
                "dlhy_test" => match ano_nie(v) {
                    Some(m) => n.dlhy_test = Some(m),
                    None => upozornenia.push(format!("riadok {}: dlhy_test má byť ano alebo nie", i + 1)),
                },
                "domov" => match ano_nie(v) {
                    Some(m) => n.domov = Some(m),
                    None => upozornenia.push(format!("riadok {}: domov má byť ano alebo nie", i + 1)),
                },
                "novinky" => match ano_nie(v) {
                    Some(m) => n.novinky = Some(m),
                    None => upozornenia.push(format!("riadok {}: novinky má byť ano alebo nie", i + 1)),
                },
                "obnova_filmu" => match ObnovaFilmu::z_textu(v) {
                    Some(o) => n.obnova_filmu = Some(o),
                    None if v.is_empty() => n.obnova_filmu = None,
                    None => upozornenia
                        .push(format!("riadok {}: obnova_filmu má byť podla_filmu, 60 alebo 50", i + 1)),
                },
                "film_bez_zvuku" => match ano_nie(v) {
                    Some(m) => n.film_bez_zvuku = Some(m),
                    None => {
                        upozornenia.push(format!("riadok {}: film_bez_zvuku má byť ano alebo nie", i + 1))
                    }
                },
                "setric_pozadia_sama" => match ano_nie(v) {
                    Some(m) => n.setric_pozadia_sama = Some(m),
                    None => upozornenia
                        .push(format!("riadok {}: setric_pozadia_sama má byť ano alebo nie", i + 1)),
                },
                "vystup_4k" => match ano_nie(v) {
                    Some(m) => n.vystup_4k = Some(m),
                    None => upozornenia.push(format!("riadok {}: vystup_4k má byť ano alebo nie", i + 1)),
                },
                // H308: `hyfa=` (nové meno) aj `robot=` (H301) – to isté nastavenie
                "robot" | "hyfa" => match ano_nie(v) {
                    Some(m) => n.robot = Some(m),
                    None => upozornenia.push(format!("riadok {}: {k} má byť ano alebo nie", i + 1)),
                },
                // H462: robot „typický deň“ (meranie požiadaviek na server S3) a jeho rozvrh
                "robot_meranie" => match ano_nie(v) {
                    Some(m) => n.robot_meranie = Some(m),
                    None => upozornenia.push(format!("riadok {}: robot_meranie má byť ano alebo nie", i + 1)),
                },
                "robot_rozvrh"
                    if v == "skuska"
                        || v.len() <= 64 && v.chars().all(|c| c.is_ascii_digit() || ":,-".contains(c)) =>
                {
                    n.robot_rozvrh = Some(v.to_string())
                }
                "robot_rozvrh" => upozornenia.push(format!(
                    "riadok {}: robot_rozvrh má byť napr. 7:30,10:00,15:00,18:30 alebo skuska",
                    i + 1
                )),
                // H317: servis Hýfy – odomykanie zdrojov a oprava dátovej časti (predvolene len tieň a správa)
                "hyfa_odomykanie" | "hyfa_oprava" => match ano_nie(v) {
                    Some(m) if k == "hyfa_odomykanie" => n.hyfa_odomykanie = Some(m),
                    Some(m) => n.hyfa_oprava = Some(m),
                    None => upozornenia.push(format!("riadok {}: {k} má byť ano alebo nie", i + 1)),
                },
                "usb_kluc_spi" => match ano_nie(v) {
                    Some(m) => n.usb_kluc_spi = Some(m),
                    None => upozornenia.push(format!("riadok {}: usb_kluc_spi má byť ano alebo nie", i + 1)),
                },
                "vytah_verejnych_zoznamov" => match ano_nie(v) {
                    Some(m) => n.vytah_verejnych = Some(m),
                    None => upozornenia
                        .push(format!("riadok {}: vytah_verejnych_zoznamov má byť ano alebo nie", i + 1)),
                },
                "siet_uspora" => match ano_nie(v) {
                    Some(m) => n.siet_uspora = Some(m),
                    None => upozornenia.push(format!("riadok {}: siet_uspora má byť ano alebo nie", i + 1)),
                },
                "siet_rychlost" => match v.to_ascii_lowercase().as_str() {
                    "" | "auto" => n.siet_rychlost = None,
                    // H348: výslovný gigabit má prednosť aj pred pevnými 100 Mb/s pre IC Plus IP1001
                    "1000" => n.siet_rychlost = Some(1000),
                    "100" => n.siet_rychlost = Some(100),
                    _ => upozornenia
                        .push(format!("riadok {}: siet_rychlost má byť auto, 100 alebo 1000", i + 1)),
                },
                "zvuk_vystup" => match ZvukVystup::z_textu(v) {
                    Some(m) => n.zvuk_vystup = Some(m),
                    None => upozornenia.push(format!(
                        "riadok {}: zvuk_vystup má byť automaticky, stereo alebo priechod_vypnuty",
                        i + 1
                    )),
                },
                k if NOVINKY.iter().chain(NOVINKY_BEZ_SABLONY.iter()).any(|(kluc, _)| *kluc == k) => {
                    match ano_nie(v) {
                        Some(true) => n.vypnute.retain(|x| x != k),
                        Some(false) => {
                            if !n.vypnute.iter().any(|x| x == k) {
                                n.vypnute.push(k.to_string())
                            }
                        }
                        None => upozornenia.push(format!("riadok {}: {k} má byť ano alebo nie", i + 1)),
                    }
                }
                "obraz" => match v.to_lowercase().as_str() {
                    "chladny" | "chladný" => n.obraz = Some("chladny".into()),
                    "ostry" | "ostrý" => n.obraz = Some("ostry".into()),
                    "povodny" | "pôvodný" => n.obraz = Some("povodny".into()),
                    _ => upozornenia
                        .push(format!("riadok {}: obraz má byť chladny, ostry alebo povodny", i + 1)),
                },
                "izba" if v.is_empty() => n.izba = None,
                "izba" => match v.replace(',', ".").parse::<f64>() {
                    Ok(t) if (-10.0..=60.0).contains(&t) => n.izba = Some((t * 10.0).round() as i32),
                    _ => upozornenia.push(format!("riadok {}: izba má byť teplota v °C, napr. 24,5", i + 1)),
                },
                "aktualizacie" => match v.to_ascii_lowercase().as_str() {
                    "vyvoj" | "vývoj" | "" => n.aktualizacie_bezne = None,
                    "bezne" | "bežne" | "bezny" | "bežný" => n.aktualizacie_bezne = Some(true),
                    _ => upozornenia.push(format!("riadok {}: aktualizacie má byť vyvoj alebo bezne", i + 1)),
                },
                // H431 K0: sonda sťahovania z Kinovne (skúška vlastníka)
                "sonda_k0" => match ano_nie(v) {
                    Some(a) => n.sonda_k0 = a,
                    None if v.is_empty() => n.sonda_k0 = false,
                    None => upozornenia.push(format!("riadok {}: sonda_k0 má byť ano alebo nie", i + 1)),
                },
                // H464: sonda archívu IPTV (skúška vlastníka)
                "iptv_sonda" => match ano_nie(v) {
                    Some(a) => n.iptv_sonda = a,
                    None if v.is_empty() => n.iptv_sonda = false,
                    None => upozornenia.push(format!("riadok {}: iptv_sonda má byť ano alebo nie", i + 1)),
                },
                // H350: kanál aktualizácií obrazu u používateľa
                "aktualizacie_pouzivatel" => match ano_nie(v) {
                    Some(a) => n.aktualizacie_pouzivatel = Some(a),
                    None if v.is_empty() => n.aktualizacie_pouzivatel = None,
                    None => upozornenia
                        .push(format!("riadok {}: aktualizacie_pouzivatel má byť ano alebo nie", i + 1)),
                },
                // H356: skúšobný kanál aktualizácií obrazu u používateľa
                "kanal_pouzivatel" => match v.to_lowercase().as_str() {
                    "" => n.kanal_pouzivatel_skuska = None,
                    "stabilny" | "stabilný" | "stabilne" | "stabilné" => {
                        n.kanal_pouzivatel_skuska = Some(false)
                    }
                    "skuska" | "skúška" => n.kanal_pouzivatel_skuska = Some(true),
                    _ => upozornenia
                        .push(format!("riadok {}: kanal_pouzivatel má byť stabilny alebo skuska", i + 1)),
                },
                // H357, H364: otázka na hlásenia chýb pri prvom štarte
                "hlasenia_von" => match ano_nie(v) {
                    Some(a) => n.hlasenia_von = Some(a),
                    None if v.is_empty() => n.hlasenia_von = None,
                    None => upozornenia.push(format!("riadok {}: hlasenia_von má byť ano alebo nie", i + 1)),
                },
                // H501: vlastné relé hlásení – dvojica sa zloží po poslednom riadku; hodnoty sa nevypisujú
                KLUC_RELE2 | KLUC_TEMA2 if v.is_empty() => {}
                KLUC_RELE2 if platna_adresa_rele(v) => rele2.0 = Some(v.to_string()),
                KLUC_TEMA2 if platna_tema_rele(v) => rele2.1 = Some(v.to_string()),
                KLUC_RELE2 => upozornenia
                    .push(format!("riadok {}: {KLUC_RELE2} má byť https://<relé> bez cesty", i + 1)),
                KLUC_TEMA2 => upozornenia
                    .push(format!("riadok {}: {KLUC_TEMA2} má mať 24 až 64 znakov A–Z a–z 0–9 _ -", i + 1)),
                "nocny_pokus" if v.is_empty() => n.nocny_pokus = None,
                "nocny_pokus"
                    if v.len() <= 16 && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') =>
                {
                    n.nocny_pokus = Some(v.to_ascii_lowercase())
                }
                "nocny_pokus" => upozornenia.push(format!(
                    "riadok {}: nocny_pokus má byť nie, ano, siet, takt_cpu, ddr alebo pamat_vpu",
                    i + 1
                )),
                "zhasni" | "vypni" => match v.parse::<u32>() {
                    Ok(m) if m <= 24 * 60 => {
                        if k == "zhasni" {
                            n.zhasni_min = Some(m)
                        } else {
                            n.vypni_min = Some(m)
                        }
                    }
                    _ => upozornenia.push(format!("riadok {}: {k} má byť počet minút (0 = nikdy)", i + 1)),
                },
                // H340: obraz u používateľa; prázdne alebo `vlastnik` = krabička vlastníka (ako bez riadku)
                "rezim" => match v.to_ascii_lowercase().as_str() {
                    REZIM_POUZIVATEL | "používateľ" => n.pouzivatel = true,
                    "" | "vlastnik" | "vlastník" => n.pouzivatel = false,
                    _ => {
                        upozornenia.push(format!("riadok {}: rezim má byť pouzivatel alebo vlastnik", i + 1))
                    }
                },
                "meno" | "wifi" | "jazyk" => {
                    upozornenia.push(format!("riadok {}: neplatná hodnota „{k}“", i + 1))
                }
                _ => upozornenia.push(format!("riadok {}: neznáme nastavenie „{k}“", i + 1)),
            }
        }
        if let (Some(a), Some(t)) = rele2 {
            n.hlasenia_rele2 = ReleHlaseni::nove(&a, &t);
        }
        n.uplatni_rezim_pouzivatela();
        (n, upozornenia)
    }

    /// **H340 – obraz u používateľa** (len pri `rezim=pouzivatel`, inak nič): krabička bez zberača a bez skúšok.
    ///
    /// - **zberač vypnutý** (kľúč domácnosti a rola zabudnuté) – bez neho nebeží strážca siete, nočné ani diaľkové
    ///   veci; krabička nič neposiela von. **H350:** aktualizácie len z podpísaného kanála GitHubu (len GET –
    ///   [`NastavenieZariadenia::aktualizacie_pouzivatel`]);
    /// - **bez meraní:** samomeranie, tepelný pokus (ani raz), skúška videa, dlhý test, nočný pokus, výťah verejných
    ///   zoznamov – všetko `nie` (aj keby to v súbore bolo inak);
    /// - Hýfa: `hyfa=nie` platí, inak ju KLÍČ pustí **len na sledovanie** (`hyfa::ucinny_rezim_pouzivatela`); bez
    ///   odomykania zdrojov a opráv;
    /// - **predvolené** (riadok v súbore má prednosť): Domov, jazyk [`POUZIVATEL_JAZYK`], šetrič po
    ///   [`POUZIVATEL_ZHASNI_MIN`] min, vypnutie obrazu po [`POUZIVATEL_VYPNI_MIN`] min.
    pub fn uplatni_rezim_pouzivatela(&mut self) {
        if !self.pouzivatel {
            return;
        }
        self.zberac = None;
        self.rola = None;
        self.meranie = Some(false);
        self.pokus = Some(false);
        self.video = Some(false);
        self.dlhy_test = Some(false);
        self.nocny_pokus = Some("nie".into());
        self.vytah_verejnych = Some(false);
        self.hyfa_odomykanie = Some(false);
        self.hyfa_oprava = Some(false);
        // H462: robot na meranie nikdy na krabičke používateľa – H474: okrem skúšobného kanála (kľúč vlastníka 02)
        if self.kanal_pouzivatel_skuska != Some(true) {
            self.robot_meranie = Some(false);
        }
        self.film_bez_zvuku = Some(false);
        self.domov.get_or_insert(true);
        self.jazyk.get_or_insert_with(|| POUZIVATEL_JAZYK.into());
        self.zhasni_min.get_or_insert(POUZIVATEL_ZHASNI_MIN);
        self.vypni_min.get_or_insert(POUZIVATEL_VYPNI_MIN);
    }
}

/// Meno zariadenia: 1 až 32 znakov a–z, 0–9 a pomlčka (platí aj ako meno v sieti).
pub fn platne_meno(m: &str) -> bool {
    (1..=32).contains(&m.len())
        && m.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !m.starts_with('-')
        && !m.ends_with('-')
}

/// Z ľubovoľného textu urobí platné meno zariadenia: malé písmená bez diakritiky, medzery na pomlčky
/// („Dielňa č. 1“ → „dielna-c-1“). Prázdny výsledok = žiadne meno.
pub fn navrhni_meno(text: &str) -> String {
    let mut m = String::new();
    for c in text.trim().to_lowercase().chars() {
        let z = match c {
            'á' | 'ä' => 'a',
            'č' => 'c',
            'ď' => 'd',
            'é' | 'ě' => 'e',
            'í' => 'i',
            'ĺ' | 'ľ' => 'l',
            'ň' => 'n',
            'ó' | 'ô' | 'ö' => 'o',
            'ŕ' | 'ř' => 'r',
            'š' => 's',
            'ť' => 't',
            'ú' | 'ů' | 'ü' => 'u',
            'ý' => 'y',
            'ž' => 'z',
            'a'..='z' | '0'..='9' => c,
            _ => '-',
        };
        if z == '-' && (m.is_empty() || m.ends_with('-')) {
            continue;
        }
        m.push(z);
    }
    let mut m = m.trim_end_matches('-').to_string();
    m.truncate(32);
    m.trim_end_matches('-').to_string()
}

fn hex32(v: &str) -> Option<[u8; 32]> {
    if v.len() != 64 || !v.is_ascii() {
        return None;
    }
    let mut k = [0u8; 32];
    for (i, b) in k.iter_mut().enumerate() {
        *b = u8::from_str_radix(&v[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(k)
}

// ---- WPA2: kľúč z hesla a názvu siete (PBKDF2-HMAC-SHA1, 4096 opakovaní, IEEE 802.11i) ----

/// SHA-1 (len pre WPA2, kde ho predpisuje norma).
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let mut m = data.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for blok in m.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([blok[4 * i], blok[4 * i + 1], blok[4 * i + 2], blok[4 * i + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..20 => ((b & c) | (!b & d), 0x5A82_7999),
                20..40 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..60 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, x) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

fn hmac_sha1(kluc: &[u8], sprava: &[u8]) -> [u8; 20] {
    let mut k = [0u8; 64];
    if kluc.len() > 64 {
        k[..20].copy_from_slice(&sha1(kluc));
    } else {
        k[..kluc.len()].copy_from_slice(kluc);
    }
    let mut vnutorny: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    vnutorny.extend_from_slice(sprava);
    let mut vonkajsi: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    vonkajsi.extend_from_slice(&sha1(&vnutorny));
    sha1(&vonkajsi)
}

/// Kľúč WPA2-PSK (32 bajtov) z hesla a názvu siete.
pub fn wpa_psk(heslo: &str, ssid: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (blok, kus) in out.chunks_mut(20).enumerate() {
        let mut s = ssid.as_bytes().to_vec();
        s.extend_from_slice(&(blok as u32 + 1).to_be_bytes());
        let mut u = hmac_sha1(heslo.as_bytes(), &s);
        let mut t = u;
        for _ in 1..4096 {
            u = hmac_sha1(heslo.as_bytes(), &u);
            for (x, y) in t.iter_mut().zip(u) {
                *x ^= y;
            }
        }
        kus.copy_from_slice(&t[..kus.len()]);
    }
    out
}

// ---- skúšobný obraz (rovnaká štruktúra ako obraz SKLENÍKA): MBR + FAT32 so SKLENIK.TXT ----

/// Vytvorí skúšobný obraz s oddielom FAT32 (klaster 512 B) a súborom `SKLENIK.TXT` (4 KiB).
pub fn skusobny_obraz(velkost_mib: u64) -> Vec<u8> {
    let celkom = velkost_mib * 1024 * 1024 / SEKTOR;
    let mut o = skusobny_obraz_skrateny(2048, celkom - 2048, 1);
    o.resize((celkom * SEKTOR) as usize, 0);
    o
}

/// A19: skúšobný **skrátený** obraz – oddiel FAT32 s `oddiel` sektormi od sektora `start` a klastrom
/// `na_klaster` sektorov, koreňový priečinok a `SKLENIK.TXT` (4 KiB). Vráti len začiatok obrazu po koniec
/// použitej časti zaokrúhlený na 1 MiB (zvyšok oddielu sú voľné klastre) – napr. oddiel 1 GiB od 4 MiB s
/// klastrom 4 KiB má ~7 MiB.
pub fn skusobny_obraz_skrateny(start: u64, oddiel: u64, na_klaster: u64) -> Vec<u8> {
    let rezervovane = 32u64;
    let mut fat = 1u64;
    loop {
        let klastrov = (oddiel - rezervovane - 2 * fat) / na_klaster;
        let potrebne = ((klastrov + 2) * 4).div_ceil(SEKTOR);
        if potrebne <= fat {
            break;
        }
        fat = potrebne;
    }
    let klaster_b = na_klaster * SEKTOR;
    // SKLENIK.TXT (4 KiB) od klastra 3
    let klastrov_txt = 4096u64.div_ceil(klaster_b);
    let data = start * SEKTOR + (rezervovane + 2 * fat) * SEKTOR;
    let koniec = data + (1 + klastrov_txt) * klaster_b;
    let mut o = vec![0u8; koniec.div_ceil(1 << 20) as usize * (1 << 20)];
    // MBR
    let p = &mut o[446..462];
    p[0] = 0x80;
    p[4] = 0x0C;
    p[8..12].copy_from_slice(&(start as u32).to_le_bytes());
    p[12..16].copy_from_slice(&(oddiel as u32).to_le_bytes());
    o[510] = 0x55;
    o[511] = 0xAA;
    // hlavička FAT32
    let v = (start * SEKTOR) as usize;
    let b = &mut o[v..v + 512];
    b[0..3].copy_from_slice(&[0xEB, 0x58, 0x90]);
    b[3..11].copy_from_slice(b"SADIC   ");
    b[11..13].copy_from_slice(&512u16.to_le_bytes());
    b[13] = na_klaster as u8;
    b[14..16].copy_from_slice(&(rezervovane as u16).to_le_bytes());
    b[16] = 2;
    b[21] = 0xF8;
    b[24..26].copy_from_slice(&32u16.to_le_bytes());
    b[26..28].copy_from_slice(&64u16.to_le_bytes());
    b[28..32].copy_from_slice(&(start as u32).to_le_bytes());
    b[32..36].copy_from_slice(&(oddiel as u32).to_le_bytes());
    b[36..40].copy_from_slice(&(fat as u32).to_le_bytes());
    b[44..48].copy_from_slice(&2u32.to_le_bytes());
    b[48..50].copy_from_slice(&1u16.to_le_bytes());
    b[50..52].copy_from_slice(&6u16.to_le_bytes());
    b[64] = 0x80;
    b[66] = 0x29;
    b[67..71].copy_from_slice(&0x5AD1_C001u32.to_le_bytes());
    b[71..82].copy_from_slice(b"SKLENIK    ");
    b[82..90].copy_from_slice(b"FAT32   ");
    b[510] = 0x55;
    b[511] = 0xAA;
    let kopia: Vec<u8> = o[v..v + 512].to_vec();
    o[v + 6 * 512..v + 7 * 512].copy_from_slice(&kopia);
    // FSInfo
    let fs = v + 512;
    o[fs..fs + 4].copy_from_slice(&0x4161_5252u32.to_le_bytes());
    o[fs + 484..fs + 488].copy_from_slice(&0x6141_7272u32.to_le_bytes());
    o[fs + 488..fs + 496].copy_from_slice(&[0xFF; 8]);
    o[fs + 508..fs + 512].copy_from_slice(&0xAA55_0000u32.to_le_bytes());
    // FAT: 0, 1 rezervované; 2 = koreňový adresár; od 3 = SKLENIK.TXT (4 KiB; pri klastri 512 B 3..=10)
    let zapis_fat = |o: &mut Vec<u8>, c: u64, h: u32| {
        for k in 0..2 {
            let i = (v as u64 + (rezervovane + k * fat) * SEKTOR + c * 4) as usize;
            o[i..i + 4].copy_from_slice(&h.to_le_bytes());
        }
    };
    zapis_fat(&mut o, 0, 0x0FFF_FFF8);
    zapis_fat(&mut o, 1, 0x0FFF_FFFF);
    zapis_fat(&mut o, 2, 0x0FFF_FFFF);
    let posledny = 2 + klastrov_txt;
    for c in 3..=posledny {
        zapis_fat(&mut o, c, if c == posledny { 0x0FFF_FFFF } else { c as u32 + 1 });
    }
    let koren = data as usize;
    o[koren..koren + 11].copy_from_slice(b"SKLENIK    ");
    o[koren + 11] = 0x08;
    let e = koren + 32;
    o[e..e + 11].copy_from_slice(MENO_NASTAVENIA);
    o[e + 11] = 0x20;
    o[e + 26..e + 28].copy_from_slice(&3u16.to_le_bytes());
    o[e + 28..e + 32].copy_from_slice(&4096u32.to_le_bytes());
    let mut obsah = b"# SKLENIK - nastavenie zariadenia (prazdne)\n".to_vec();
    obsah.resize(4095, b' ');
    obsah.push(b'\n');
    let s = (data + klaster_b) as usize;
    o[s..s + 4096].copy_from_slice(&obsah);
    o
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// H462: robot na meranie – voľba a rozvrh; pri obraze u používateľa vždy vypnutý.
    #[test]
    fn robot_meranie_a_rozvrh() {
        let (n, u) = NastavenieZariadenia::z_textu("robot_meranie=ano\nrobot_rozvrh=7:30,10:00,-,18:30\n");
        assert!(u.is_empty(), "{u:?}");
        assert_eq!(n.robot_meranie, Some(true));
        assert_eq!(n.robot_rozvrh.as_deref(), Some("7:30,10:00,-,18:30"));
        let (n, u) = NastavenieZariadenia::z_textu("robot_meranie=ano\nrobot_rozvrh=skuska\n");
        assert_eq!((n.robot_rozvrh.as_deref(), u.len()), (Some("skuska"), 0));
        let (n, u) = NastavenieZariadenia::z_textu("robot_meranie=mozno\nrobot_rozvrh=rano\n");
        assert_eq!((n.robot_meranie, n.robot_rozvrh, u.len()), (None, None, 2));
        let (n, _) = NastavenieZariadenia::z_textu("rezim=pouzivatel\nrobot_meranie=ano\n");
        assert_eq!(n.robot_meranie, Some(false));
    }
    use std::io::Cursor;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn subor_v_podadresari_podla_mien_83() {
        assert_eq!(meno_83("vdec"), Some(*b"VDEC       "));
        assert_eq!(meno_83("sm1hevc.bin"), Some(*b"SM1HEVC BIN"));
        assert_eq!(meno_83("sm1_hevc_mmu.bin"), None);
        let mut o = skusobny_obraz(64);
        let f = Fat32::najdi(&mut Cursor::new(&o)).unwrap();
        // koreň (klaster 2): za SKLENIK.TXT pridať adresár VDEC (klaster 20) so súborom SM1HEVC.BIN (klaster 21)
        let koren = f.klaster(2) as usize;
        let volny = (0..16).map(|i| koren + 32 * i).find(|&i| o[i] == 0).unwrap();
        let polozka = |meno: &[u8; 11], atr: u8, klaster: u32, velkost: u32| {
            let mut z = [0u8; 32];
            z[..11].copy_from_slice(meno);
            z[11] = atr;
            z[20..22].copy_from_slice(&((klaster >> 16) as u16).to_le_bytes());
            z[26..28].copy_from_slice(&(klaster as u16).to_le_bytes());
            z[28..32].copy_from_slice(&velkost.to_le_bytes());
            z
        };
        o[volny..volny + 32].copy_from_slice(&polozka(b"VDEC       ", 0x10, 20, 0));
        let adr = f.klaster(20) as usize;
        o[adr..adr + 32].copy_from_slice(&polozka(b"SM1HEVC BIN", 0x20, 21, 5));
        o[f.klaster(21) as usize..][..5].copy_from_slice(b"HEVC!");
        for c in [20u64, 21] {
            let i = (f.oddiel + f.rezervovane * f.bps + c * 4) as usize;
            o[i..i + 4].copy_from_slice(&0x0FFF_FFFFu32.to_le_bytes());
        }
        assert_eq!(citaj_subor(&mut Cursor::new(&o), "vdec/sm1hevc.bin").unwrap(), b"HEVC!");
        assert!(citaj_subor(&mut Cursor::new(&o), "vdec/sm1vp9.bin").is_err());
        assert!(citaj_subor(&mut Cursor::new(&o), "sm1hevc.bin").is_err(), "súbor nie je v koreni");
        let t = citaj_subor(&mut Cursor::new(&o), "sklenik.txt").unwrap();
        assert!(String::from_utf8_lossy(&t).starts_with("#"));
    }

    #[test]
    fn a19_rozmery_starej_a_novej_karty() {
        // stará karta (do 3. 12. 2026): celý obraz, oddiel siaha po koniec súboru
        let stara = skusobny_obraz(64);
        let f = Fat32::najdi(&mut Cursor::new(&stara)).unwrap();
        let r = rozmery(&mut Cursor::new(&stara)).unwrap();
        assert_eq!(r.koniec_oddielov, 64 << 20);
        assert_eq!(r.koniec_udajov, f.klaster(11), "hneď za SKLENIK.TXT (klastre 3..=10)");
        assert_eq!(r.dlzka_skrateneho(), 4 << 20);
        assert!(r.over_subor(stara.len() as u64).is_ok() && r.over_disk(64 << 20).is_ok());
        // ten istý obraz skrátený: nastavenie aj rozmery rovnaké
        let kratka = stara[..r.dlzka_skrateneho() as usize].to_vec();
        assert_eq!(rozmery(&mut Cursor::new(&kratka)).unwrap(), r);
        assert_eq!(citaj_nastavenie(&mut Cursor::new(&kratka)), citaj_nastavenie(&mut Cursor::new(&stara)));
        // nová karta (A19): oddiel 1 GiB od 4 MiB, klaster 4 KiB, v súbore len použitá časť
        let nova = skusobny_obraz_skrateny(8192, 2_097_152, 8);
        assert_eq!(nova.len(), 7 << 20);
        let f = Fat32::najdi(&mut Cursor::new(&nova)).unwrap();
        assert_eq!((f.spc, f.fat_sektorov, f.klastrov()), (8, 2048, 261_628));
        let r = rozmery(&mut Cursor::new(&nova)).unwrap();
        assert_eq!(r.koniec_oddielov, (8192 + 2_097_152) * 512, "4 MiB + 1 GiB = 1028 MiB");
        assert_eq!(r.koniec_udajov, f.klaster(4), "koreň (2) a SKLENIK.TXT (3)");
        assert_eq!(r.dlzka_skrateneho(), 8 << 20);
        assert!(r.over_subor(nova.len() as u64).is_ok());
        assert!(r.over_subor(r.koniec_udajov - 512).unwrap_err().contains("neúplný"));
        assert!(r.over_disk(1028 << 20).is_ok());
        assert!(r.over_disk(1 << 30).unwrap_err().contains("väčšiu kartu"), "karta 1 GiB je malá");
        // nastavenie sa v skrátenom obraze číta aj zapisuje rovnako – záplaty sú v použitej časti
        assert!(citaj_nastavenie(&mut Cursor::new(&nova)).unwrap().contains("prazdne"));
        let z = zaplaty_nastavenia(&mut Cursor::new(&nova), "meno=a19\n").unwrap();
        assert!(!z.is_empty() && z.iter().all(|z| z.posun + z.data.len() as u64 <= r.koniec_udajov));
        let mut s = nova.clone();
        uplatni(&z, 0, &mut s);
        assert!(citaj_nastavenie(&mut Cursor::new(&s)).unwrap().starts_with("meno=a19"));
    }

    /// H263: obraz s prvým oddielom 4 GiB (skrátený) a záložné rozloženie 1 GiB z toho istého obrazu.
    #[test]
    fn h263_prvy_oddiel_4_gib_a_zalozne_1_gib() {
        let o = skusobny_obraz_skrateny(8192, 8_388_608, 8);
        assert!(o.len() <= 16 << 20, "v súbore len použitá časť (MBR, 2 × FAT 4 MiB): {} MiB", o.len() >> 20);
        let f = Fat32::najdi(&mut Cursor::new(&o)).unwrap();
        assert_eq!((f.spc, f.klastrov() >= 1_046_000), (8, true));
        let r = rozmery(&mut Cursor::new(&o)).unwrap();
        assert_eq!(r.koniec_oddielov, 4100 << 20, "4 MiB + 4 GiB");
        assert!(
            r.over_disk(4100 << 20).is_ok() && r.over_disk(4 << 30).unwrap_err().contains("väčšiu kartu")
        );
        assert!(r.over_disk(7_948_206_080).is_ok(), "karta „8 GB“");
        // 4 GiB → 1 GiB: len záznam v MBR, BPB_TotSec32 (aj záloha) a FSInfo (aj záloha, ak je)
        let z = zaplaty_prveho_oddielu(&mut Cursor::new(&o), PRVY_1_GIB).unwrap();
        assert!(zaplaty_prveho_oddielu(&mut Cursor::new(&o), 8_388_608).unwrap().is_empty(), "bez zmeny");
        assert!(zaplaty_prveho_oddielu(&mut Cursor::new(&o), 9_000_000).is_err(), "predĺžiť sa nedá");
        assert!(zaplaty_prveho_oddielu(&mut Cursor::new(&o), 100_000).unwrap_err().contains("FAT32"));
        let mut s = o.clone();
        uplatni(&z, 0, &mut s);
        let zmenene: Vec<usize> = (0..o.len()).filter(|&i| o[i] != s[i]).collect();
        assert!(
            zmenene.iter().all(|&i| i < 512 || (8192 * 512..8192 * 512 + 7 * 512).contains(&i)),
            "{zmenene:?}"
        );
        let g = Fat32::najdi(&mut Cursor::new(&s)).unwrap();
        assert_eq!(
            (g.sektorov, g.fat_sektorov, g.data()),
            (PRVY_1_GIB, f.fat_sektorov, f.data()),
            "dáta na mieste"
        );
        let r1 = rozmery(&mut Cursor::new(&s)).unwrap();
        assert_eq!((r1.koniec_oddielov, r1.koniec_udajov), (1028 << 20, r.koniec_udajov));
        assert_eq!(u32_na(&s, 458), PRVY_1_GIB);
        assert_eq!(&s[451..454], &chs(8192 + PRVY_1_GIB - 1));
        assert_eq!(
            s[8192 * 512 + 6 * 512 + 32..8192 * 512 + 6 * 512 + 36],
            (PRVY_1_GIB as u32).to_le_bytes()
        );
        let fsinfo = 8192 * 512 + 512 + 488;
        assert_eq!(u32_na(&s, fsinfo), g.klastrov() - 2, "voľné = všetky okrem koreňa a SKLENIK.TXT");
        assert!(citaj_nastavenie(&mut Cursor::new(&s)).unwrap().contains("prazdne"));
        assert_eq!(chs(2_105_343), [0x0D, 0x0A, 0x83], "cylinder 131, hlava 13, sektor 10");
        assert_eq!(chs(20_000_000), [0xFE, 0xFF, 0xFF], "nad 8 GB – mimo CHS, platí LBA");
    }

    #[test]
    fn a19_pouzity_klaster_za_koncom_suboru_sa_odhali() {
        let mut o = skusobny_obraz_skrateny(8192, 2_097_152, 8);
        let f = Fat32::najdi(&mut Cursor::new(&o)).unwrap();
        let zaznam =
            |k: u64, c: u64| (f.oddiel + (f.rezervovane + k * f.fat_sektorov) * f.bps + c * 4) as usize;
        // výplň poslednej časti tabuľky FAT za počtom klastrov sa nepočíta
        let vypln = zaznam(0, f.klastrov() + 2);
        o[vypln..vypln + 4].copy_from_slice(&0x0FFF_FFFFu32.to_le_bytes());
        assert_eq!(rozmery(&mut Cursor::new(&o)).unwrap().koniec_udajov, f.klaster(4));
        // klaster 100 000 (~390 MiB do oddielu) použitý len v druhej kópii FAT – počíta sa
        let c = 100_000u64;
        o[zaznam(1, c)..zaznam(1, c) + 4].copy_from_slice(&0x0FFF_FFFFu32.to_le_bytes());
        let r = rozmery(&mut Cursor::new(&o)).unwrap();
        assert_eq!(r.koniec_udajov, f.klaster(c + 1));
        assert!(r.over_subor(o.len() as u64).is_err(), "súbor by nemal použitý klaster");
        assert_eq!(r.dlzka_skrateneho(), f.klaster(c + 1).div_ceil(4 << 20) * (4 << 20));
        // obraz skrátený uprostred tabuľky FAT – chyba, nie odhad
        assert!(rozmery(&mut Cursor::new(&o[..5 << 20])).unwrap_err().contains("FAT"));
        assert!(rozmery(&mut Cursor::new(vec![0u8; 1 << 20])).is_err(), "bez MBR");
    }

    #[test]
    fn sha1_a_wpa_podla_noriem() {
        assert_eq!(hex(&sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        // IEEE 802.11i, príloha H.4
        assert_eq!(
            hex(&wpa_psk("password", "IEEE")),
            "f42c6fc52df0ebef9ebb4b90b38a5f902e83fe1b135a70e23aed762e9710a12e"
        );
        assert_eq!(
            hex(&wpa_psk("ThisIsAPassword", "ThisIsASSID")),
            "0dc0d6eb90555ed6419756b9a15ec3e3209b63df707dd508d14581f8982721af"
        );
    }

    #[test]
    fn nastavenie_sa_zapise_do_obrazu_na_mieste() {
        let obraz = skusobny_obraz(64);
        let mut z = Cursor::new(obraz.clone());
        assert!(citaj_nastavenie(&mut z).unwrap().contains("prazdne"));
        let n = Nastavenie::z_argumentov(
            ["meno=dielna-1", "wifi=Domov", "wifi_heslo=tajne-heslo", "jazyk=sk"].into_iter(),
        )
        .unwrap();
        let zaplaty = zaplaty_nastavenia(&mut z, &n.text()).unwrap();
        // záplaty uplatnené po kúskoch (ako pri zápise na kartu) dajú rovnaký výsledok ako naraz
        let mut po_kuskoch = obraz.clone();
        for (i, kus) in po_kuskoch.chunks_mut(3000).enumerate() {
            uplatni(&zaplaty, i as u64 * 3000, kus);
        }
        let mut naraz = obraz.clone();
        uplatni(&zaplaty, 0, &mut naraz);
        assert_eq!(po_kuskoch, naraz);
        let text = citaj_nastavenie(&mut Cursor::new(naraz.clone())).unwrap();
        assert!(text.contains("meno=dielna-1") && text.contains("jazyk=sk"), "{text}");
        assert!(text.contains(&format!("wifi_psk={}", hex(&wpa_psk("tajne-heslo", "Domov")))));
        assert!(!text.contains("tajne-heslo"), "heslo sa nesmie uložiť");
        // mení sa len súbor nastavenia
        let rozdiel = obraz.iter().zip(&naraz).filter(|(a, b)| a != b).count();
        assert!(rozdiel > 0 && rozdiel <= 4096);
    }

    #[test]
    fn r247_kluc_zberaca_na_karte() {
        let k: [u8; 32] = core::array::from_fn(|i| (i * 11) as u8);
        let n = Nastavenie {
            meno: Some("odroid-tv".into()),
            zberac: Some(k),
            rola: Some("zberac".into()),
            ..Nastavenie::default()
        };
        let t = n.text();
        let (z, upozornenia) = NastavenieZariadenia::z_textu(&t);
        assert!(upozornenia.is_empty(), "{upozornenia:?}");
        assert_eq!(z.zberac, Some(k));
        assert_eq!(z.meno.as_deref(), Some("odroid-tv"));
        assert_eq!(z.rola.as_deref(), Some("zberac"), "A11: rola servera zberača");
        let (z, upozornenia) = NastavenieZariadenia::z_textu("rola=tlaciaren");
        assert_eq!((z.rola, upozornenia.len()), (None, 1));
        assert!(Nastavenie { rola: Some("iny".into()), ..Nastavenie::default() }.over().is_err());
        let (z, upozornenia) = NastavenieZariadenia::z_textu("zberac=12ab");
        assert_eq!(z.zberac, None);
        assert_eq!(upozornenia.len(), 1);
    }

    #[test]
    fn chybne_vstupy_sa_odmietnu() {
        assert!(Nastavenie::z_argumentov(["meno=Veľké"].into_iter()).is_err());
        assert!(Nastavenie::z_argumentov(["wifi_heslo=12345678"].into_iter()).is_err(), "heslo bez siete");
        assert!(Nastavenie::z_argumentov(["wifi=a", "wifi_heslo=kratke"].into_iter()).is_err());
        assert!(Nastavenie::z_argumentov(["farba=modra"].into_iter()).is_err());
        let mut zly = vec![0u8; 1 << 20];
        assert!(zaplaty_nastavenia(&mut Cursor::new(&mut zly), "x").is_err(), "obraz bez MBR");
        let dlhe = "x".repeat(5000);
        assert!(zaplaty_nastavenia(&mut Cursor::new(skusobny_obraz(64)), &dlhe).is_err());
    }

    #[test]
    fn zariadenie_precita_nastavenie_od_sadica_aj_rucne_upravene() {
        let n = Nastavenie {
            meno: Some("dielna-1".into()),
            wifi: Some("Domov".into()),
            wifi_heslo: Some("tajneheslo".into()),
            jazyk: Some("sk".into()),
            meranie: Some(false),
            zberac: None,
            rola: None,
            pouzivatel: false,
            hlasenia_von: None,
            hlasenia_rele2: None,
        };
        let mut text = n.text();
        assert!(text.contains("meranie=nie\n"));
        text += "   \n# poznámka\nfarba=zelena\nmeno-zle\n";
        let (z, upozornenia) = NastavenieZariadenia::z_textu(&text);
        assert_eq!(z.meno.as_deref(), Some("dielna-1"));
        assert_eq!(z.wifi.as_deref(), Some("Domov"));
        assert_eq!(z.wifi_psk, Some(wpa_psk("tajneheslo", "Domov")));
        assert_eq!(z.jazyk.as_deref(), Some("sk"));
        assert_eq!(z.meranie, Some(false));
        assert_eq!(upozornenia.len(), 2, "{upozornenia:?}");
        // samomeranie (R122): áno/nie aj ručne, neplatná hodnota je len upozornenie
        assert_eq!(NastavenieZariadenia::z_textu("meranie=Áno").0.meranie, Some(true));
        let (z, u) = NastavenieZariadenia::z_textu("meranie=možno");
        assert_eq!((z.meranie, u.len()), (None, 1));
        assert_eq!(Nastavenie::z_argumentov(["meranie=nie"].into_iter()).map(|n| n.meranie), Ok(Some(false)));
        assert!(Nastavenie::z_argumentov(["meranie=snad"].into_iter()).is_err());
        assert!(!text.contains("tajneheslo"));
        // neplatné meno sa nepoužije
        let (z, u) = NastavenieZariadenia::z_textu("meno=Zlé Meno\njazyk=CS\nwifi_psk=12\n");
        assert_eq!(z.meno, None);
        assert_eq!(z.jazyk.as_deref(), Some("cs"));
        assert_eq!(z.wifi_psk, None);
        assert_eq!(u.len(), 2, "{u:?}");
        assert!(!platne_meno("-pi") && !platne_meno("pi-") && platne_meno("pi-1"));
        // R158, R160: obraz TV krabičky, zhasínanie a tepelný pokus
        let (z, u) = NastavenieZariadenia::z_textu("obraz=Pôvodný\nzhasni=0\nvypni=15\npokus=nie\n");
        assert_eq!(
            (z.obraz.as_deref(), z.zhasni_min, z.vypni_min, z.pokus, u.len()),
            (Some("povodny"), Some(0), Some(15), Some(false), 0)
        );
        let (z, u) = NastavenieZariadenia::z_textu("video=ano\n");
        assert_eq!((z.video, u.len()), (Some(true), 0));
        let (z, u) = NastavenieZariadenia::z_textu(&blok_prepinacov());
        assert_eq!(
            (z.pokus, z.video, z.cec.as_deref(), z.novinky, z.dlhy_test, u.len()),
            (None, Some(false), Some("ano"), Some(true), Some(false), 0),
            "R199: pokus raz na každom zariadení"
        );
        // H187 (d10 kontroly H189): aj najdlhšie nastavenie (meno a sieť 32 znakov, kľúč zberača, rola) sa zmestí do
        // miesta pre SKLENIK.TXT v obraze (`zaplaty_nastavenia`: text + nový riadok) – každý nový prepínač ho míňa
        let miesto = include_bytes!("../../boot/sklenik.txt").len();
        let najdlhsie = Nastavenie {
            meno: Some("a".repeat(32)),
            wifi: Some("W".repeat(32)),
            wifi_heslo: Some("h".repeat(63)),
            jazyk: Some("sk-sk".into()),
            meranie: Some(true),
            zberac: Some([0xab; 32]),
            rola: Some(ROLY.iter().max_by_key(|r| r.len()).unwrap().to_string()),
            pouzivatel: false,
            hlasenia_von: None,
            hlasenia_rele2: None,
        }
        .text();
        assert!(najdlhsie.len() < miesto, "SKLENIK.TXT {} B, miesto {miesto} B", najdlhsie.len());
        assert_eq!(NastavenieZariadenia::z_textu(&najdlhsie).1, Vec::<String>::new());
        // H187 (O2): spúšťací USB kľúč predvolene bdie; `usb_kluc_spi=ano` vráti spánok
        assert_eq!(z.usb_kluc_spi, Some(false));
        assert_eq!(NastavenieZariadenia::z_textu("meno=x\n").0.usb_kluc_spi, None);
        let (z, u) = NastavenieZariadenia::z_textu("usb_kluc_spi=ano\n");
        assert_eq!((z.usb_kluc_spi, u.len()), (Some(true), 0));
        let (z, u) = NastavenieZariadenia::z_textu("usb_kluc_spi=mozno\n");
        assert_eq!((z.usb_kluc_spi, u.len()), (None, 1));
        // H212, H267 (vlastník 14. 12.): nové karty majú výťah verejných zoznamov zapnutý a štartujú rovno do Domova
        assert_eq!(NastavenieZariadenia::z_textu(&blok_prepinacov()).0.vytah_verejnych, Some(true));
        assert_eq!(NastavenieZariadenia::z_textu(&blok_prepinacov()).0.domov, Some(true));
        assert_eq!(NastavenieZariadenia::z_textu("meno=x\n").0.vytah_verejnych, None);
        let (z, u) = NastavenieZariadenia::z_textu("vytah_verejnych_zoznamov=ano\n");
        assert_eq!((z.vytah_verejnych, u.len()), (Some(true), 0));
        let (z, u) = NastavenieZariadenia::z_textu("vytah_verejnych_zoznamov=x\n");
        assert_eq!((z.vytah_verejnych, u.len()), (None, 1));
        // H302: kontrola novej verzie – vývoj predvolený, bežný prepínačom
        assert_eq!(NastavenieZariadenia::z_textu("meno=x\n").0.aktualizacie_bezne, None);
        let (z, u) = NastavenieZariadenia::z_textu("aktualizacie=bezne\n");
        assert_eq!((z.aktualizacie_bezne, u.len()), (Some(true), 0));
        let (z, u) = NastavenieZariadenia::z_textu("aktualizacie=Vyvoj\n");
        assert_eq!((z.aktualizacie_bezne, u.len()), (None, 0));
        let (z, u) = NastavenieZariadenia::z_textu("aktualizacie=hned\n");
        assert_eq!((z.aktualizacie_bezne, u.len()), (None, 1));
        // H229, H269: cesta zvuku predvolene stereo (priechod podľa EDID televízora len pri `automaticky`)
        let z = NastavenieZariadenia::z_textu(&blok_prepinacov()).0;
        assert_eq!(z.zvuk_vystup, Some(ZvukVystup::Stereo), "H269: vzor nových kariet – stereo");
        assert_eq!(ZvukVystup::default(), ZvukVystup::Stereo, "H269: riadok chýba – stereo");
        assert_eq!(
            NastavenieZariadenia::z_textu("meno=x\n").0.zvuk_vystup.unwrap_or_default(),
            ZvukVystup::Stereo
        );
        for v in
            [ZvukVystup::Automaticky, ZvukVystup::Stereo, ZvukVystup::PriechodVypnuty, ZvukVystup::Priechod]
        {
            let (z, u) = NastavenieZariadenia::z_textu(&format!("zvuk_vystup={}\n", v.kod()));
            assert_eq!((z.zvuk_vystup, u.len()), (Some(v), 0));
        }
        let (z, u) = NastavenieZariadenia::z_textu("zvuk_vystup=Stereo\n");
        assert_eq!((z.zvuk_vystup, u.len()), (Some(ZvukVystup::Stereo), 0));
        let (z, u) = NastavenieZariadenia::z_textu("zvuk_vystup=ano\n");
        assert_eq!((z.zvuk_vystup, u.len()), (None, 1));
        assert!(NOVINKY.iter().all(|(k, _)| z.novinka(k)));
        let (z, u) = NastavenieZariadenia::z_textu("novinky=ano\ntakt_obrazu=nie\nsiet=nie\n");
        assert!(u.is_empty() && !z.novinka("takt_obrazu") && !z.novinka("siet") && z.novinka("dekoder"));
        // H281: novinky bez šablóny – predvolene zapnuté, `=nie` ich vypne, do šablóny sa nepíšu
        assert!(
            NOVINKY_BEZ_SABLONY
                .iter()
                .all(|(k, _)| z.novinka(k) && !blok_prepinacov().contains(&format!("{k}=")))
        );
        let (z, u) =
            NastavenieZariadenia::z_textu("siet_film=nie\nprehlad_cipu=ano\nnajucinnejsi_takt=nie\n");
        assert!(
            u.is_empty()
                && !z.novinka("siet_film")
                && z.novinka("prehlad_cipu")
                && !z.novinka("najucinnejsi_takt")
        );
        let (z, _) = NastavenieZariadenia::z_textu("novinky=nie\ndekoder=ano\n");
        assert!(!z.novinka("dekoder"), "novinky=nie vypne všetky");
        let (z, u) = NastavenieZariadenia::z_textu("cec=zapni\n");
        assert_eq!((z.cec.as_deref(), u.len()), (Some("zapni"), 0));
        let (z, u) = NastavenieZariadenia::z_textu("cec=mozno\n");
        assert_eq!((z.cec, u.len()), (None, 1));
        // A16 (R9): kalendár mien – prázdne = podľa jazyka, kód malými písmenami, neplatný tvar je upozornenie
        let (z, u) = NastavenieZariadenia::z_textu("jazyk=cs\nkalendar_mien=SK\n");
        assert_eq!((z.jazyk.as_deref(), z.kalendar_mien.as_deref(), u.len()), (Some("cs"), Some("sk"), 0));
        let (z, u) = NastavenieZariadenia::z_textu("kalendar_mien=Žiadny\n");
        assert_eq!((z.kalendar_mien.as_deref(), u.len()), (Some("žiadny"), 0));
        let (z, u) = NastavenieZariadenia::z_textu("kalendar_mien=\n");
        assert_eq!((z.kalendar_mien, u.len()), (None, 0));
        let (z, u) = NastavenieZariadenia::z_textu("kalendar_mien=cz sk\n");
        assert_eq!((z.kalendar_mien, u.len()), (None, 1));
        let (z, u) = NastavenieZariadenia::z_textu("izba=24,5\n");
        assert_eq!((z.izba, u.len()), (Some(245), 0));
        let (z, u) = NastavenieZariadenia::z_textu("izba=\n");
        assert_eq!((z.izba, u.len()), (None, 0));
        let (z, u) = NastavenieZariadenia::z_textu("izba=teplo\n");
        assert_eq!((z.izba, u.len()), (None, 1));
        let (z, u) = NastavenieZariadenia::z_textu("obraz=farebny\nzhasni=-1\nvypni=99999\n");
        assert_eq!((z.obraz, z.zhasni_min, z.vypni_min, u.len()), (None, None, None, 3));
    }

    #[test]
    fn navrh_mena_zariadenia() {
        assert_eq!(navrhni_meno("Dielňa č. 1"), "dielna-c-1");
        assert_eq!(navrhni_meno("  Ťažký kôň_ŽLTÝ  "), "tazky-kon-zlty");
        assert_eq!(navrhni_meno("---"), "");
        assert_eq!(navrhni_meno("pi5"), "pi5");
        let dlhe = navrhni_meno(&"a".repeat(40));
        assert_eq!(dlhe.len(), 32);
        for t in ["Dielňa č. 1", "x y", "Ů", &"ab-".repeat(20)] {
            let m = navrhni_meno(t);
            assert!(m.is_empty() || platne_meno(&m), "{t} → {m}");
        }
    }

    /// **H284:** `nocny_pokus=` – karta overí len tvar, význam kódu určí KLÍČ; do šablóny sa nepíše.
    /// H351: rozbor `obnova_filmu=`.
    #[test]
    fn h351_obnova_filmu_rozbor() {
        // H351: obnova pri filme
        assert_eq!(NastavenieZariadenia::z_textu("").0.obnova_filmu, None);
        for (t, o) in [
            ("obnova_filmu=60\n", ObnovaFilmu::Hz60),
            ("obnova_filmu=60Hz\n", ObnovaFilmu::Hz60),
            ("obnova_filmu=50\n", ObnovaFilmu::Hz50),
            ("obnova_filmu=podla_filmu\n", ObnovaFilmu::PodlaFilmu),
            ("obnova_filmu=Podľa_filmu\n", ObnovaFilmu::PodlaFilmu),
        ] {
            let (z, u) = NastavenieZariadenia::z_textu(t);
            assert_eq!((z.obnova_filmu, u.len()), (Some(o), 0), "{t}");
            assert_eq!(ObnovaFilmu::z_textu(o.slovo()), Some(o));
        }
        let (z, u) = NastavenieZariadenia::z_textu("obnova_filmu=24\n");
        assert_eq!((z.obnova_filmu, u.len()), (None, 1));
        assert!(u[0].contains("obnova_filmu"));
        assert!(!blok_prepinacov().contains("obnova_filmu"));
        // skúška C: film bez zvuku – len výslovne, u používateľa nikdy
        assert_eq!(NastavenieZariadenia::z_textu("").0.film_bez_zvuku, None);
        // H483: pozadia šetriča z TMDB sama – predvolene nie
        assert_eq!(NastavenieZariadenia::z_textu("").0.setric_pozadia_sama, None);
        assert_eq!(
            NastavenieZariadenia::z_textu("setric_pozadia_sama=ano\n").0.setric_pozadia_sama,
            Some(true)
        );
        assert_eq!(
            NastavenieZariadenia::z_textu("setric_pozadia_sama=nie\n").0.setric_pozadia_sama,
            Some(false)
        );
        assert_eq!(NastavenieZariadenia::z_textu("setric_pozadia_sama=x\n").1.len(), 1);
        assert_eq!(NastavenieZariadenia::z_textu("film_bez_zvuku=ano\n").0.film_bez_zvuku, Some(true));
        let (z, u) = NastavenieZariadenia::z_textu("film_bez_zvuku=ano\nrezim=pouzivatel\n");
        assert_eq!((z.film_bez_zvuku, u.len()), (Some(false), 0));
        assert_eq!(NastavenieZariadenia::z_textu("film_bez_zvuku=mozno\n").1.len(), 1);
        assert!(!blok_prepinacov().contains("film_bez_zvuku"));
    }

    #[test]
    fn h284_nocny_pokus() {
        assert_eq!(NastavenieZariadenia::z_textu("meno=x\n").0.nocny_pokus, None);
        // H301: robot používateľ – len `robot=ano`, do šablóny nie
        let (z, u) = NastavenieZariadenia::z_textu("robot=ano\n");
        assert_eq!((z.robot, u.len()), (Some(true), 0));
        let (z, u) = NastavenieZariadenia::z_textu("robot=mozno\n");
        assert_eq!((z.robot, u.len()), (None, 1));
        assert_eq!(NastavenieZariadenia::z_textu("").0.robot, None);
        assert!(!blok_prepinacov().contains("robot"));
        // H308: Hýfa – `hyfa=ano` (nové meno), stará voľba `robot=` platí ďalej; do šablóny nie (predvolene vypnutá)
        let (z, u) = NastavenieZariadenia::z_textu("hyfa=ano\n");
        assert_eq!((z.robot, u.len()), (Some(true), 0));
        let (z, u) = NastavenieZariadenia::z_textu("robot=ano\nhyfa=nie\n");
        assert_eq!((z.robot, u.len()), (Some(false), 0));
        // H317: servis Hýfy – predvolene tieň a správa, do šablóny nie
        let (z, u) = NastavenieZariadenia::z_textu("hyfa_odomykanie=ano\nhyfa_oprava=nie\n");
        assert_eq!((z.hyfa_odomykanie, z.hyfa_oprava, u.len()), (Some(true), Some(false), 0));
        let (z, u) = NastavenieZariadenia::z_textu("hyfa_odomykanie=mozno\n");
        assert_eq!((z.hyfa_odomykanie, u.len()), (None, 1));
        assert!(!blok_prepinacov().contains("hyfa_"));
        let (_, u) = NastavenieZariadenia::z_textu("hyfa=mozno\n");
        assert!(u[0].contains("hyfa má byť"), "{u:?}");
        assert!(!blok_prepinacov().contains("hyfa"));
        // H305: výstup 2160p pre film 4K – len `vystup_4k=ano`, predvolene nie, do šablóny nie
        let (z, u) = NastavenieZariadenia::z_textu("vystup_4k=ano\n");
        assert_eq!((z.vystup_4k, u.len()), (Some(true), 0));
        assert_eq!(NastavenieZariadenia::z_textu("vystup_4k=nie\n").0.vystup_4k, Some(false));
        assert_eq!(NastavenieZariadenia::z_textu("").0.vystup_4k, None);
        assert!(!blok_prepinacov().contains("vystup_4k"));
        let (z, u) = NastavenieZariadenia::z_textu("nocny_pokus=Takt_CPU\n");
        assert_eq!((z.nocny_pokus.as_deref(), u.len()), (Some("takt_cpu"), 0));
        let (z, u) = NastavenieZariadenia::z_textu("nocny_pokus=siet\nnocny_pokus=\n");
        assert_eq!((z.nocny_pokus, u.len()), (None, 0));
        let (z, u) = NastavenieZariadenia::z_textu("nocny_pokus=/sys/x\n");
        assert_eq!((z.nocny_pokus, u.len()), (None, 1));
        assert!(!blok_prepinacov().contains("nocny_pokus"));
    }

    /// **H340:** `rezim=pouzivatel` – zberač, merania a skúšky vypnuté (aj keď sú v súbore), predvolené časy a jazyk
    /// len keď riadok chýba; krabička vlastníka (bez riadku) sa nemení.
    #[test]
    fn h340_rezim_pouzivatela() {
        let kluc = "ab".repeat(32);
        let t = format!(
            "rezim=pouzivatel\nzberac={kluc}\npokus=ano\nvideo=ano\nhyfa_odomykanie=ano\nzhasni=10\n{}",
            blok_prepinacov()
        );
        let (z, u) = NastavenieZariadenia::z_textu(&t);
        assert!(u.is_empty(), "{u:?}");
        assert!(z.pouzivatel);
        assert_eq!((z.zberac, z.rola.as_deref()), (None, None));
        assert_eq!(
            (z.meranie, z.pokus, z.video, z.dlhy_test),
            (Some(false), Some(false), Some(false), Some(false))
        );
        assert_eq!((z.nocny_pokus.as_deref(), z.vytah_verejnych), (Some("nie"), Some(false)));
        assert_eq!((z.hyfa_odomykanie, z.hyfa_oprava, z.domov), (Some(false), Some(false), Some(true)));
        assert_eq!((z.zhasni_min, z.vypni_min, z.jazyk.as_deref()), (Some(10), Some(120), Some("sk")));
        // H350: aktualizácie z kanála – predvolené zapnuté (riadok chýba), `nie` vypne; rezim=pouzivatel ich nemení
        assert_eq!(z.aktualizacie_pouzivatel, None);
        let (z, u) = NastavenieZariadenia::z_textu("rezim=pouzivatel\naktualizacie_pouzivatel=nie\n");
        assert!(u.is_empty() && z.aktualizacie_pouzivatel == Some(false));
        assert_eq!(
            NastavenieZariadenia::z_textu("aktualizacie_pouzivatel=ano\n").0.aktualizacie_pouzivatel,
            Some(true)
        );
        assert_eq!(NastavenieZariadenia::z_textu("aktualizacie_pouzivatel=hej\n").1.len(), 1);
        assert!(!blok_prepinacov().contains("aktualizacie_pouzivatel"));
        // H431 K0: sonda sťahovania – predvolene vypnutá, `ano` zapne aj u používateľa; do šablóny sa nepíše
        assert!(!z.sonda_k0);
        let (z, u) = NastavenieZariadenia::z_textu("rezim=pouzivatel\nsonda_k0=ano\n");
        assert!(u.is_empty() && z.sonda_k0 && z.pouzivatel);
        assert_eq!(NastavenieZariadenia::z_textu("sonda_k0=mozno\n").1.len(), 1);
        assert!(!blok_prepinacov().contains("sonda_k0"));
        // H464: sonda archívu IPTV – predvolene vypnutá; do šablóny sa nepíše
        assert!(!z.iptv_sonda);
        assert!(NastavenieZariadenia::z_textu("iptv_sonda=ano\n").0.iptv_sonda);
        assert_eq!(NastavenieZariadenia::z_textu("iptv_sonda=asi\n").1.len(), 1);
        assert!(!blok_prepinacov().contains("iptv_sonda"));
        // H356: kanál – predvolený stabilný (riadok chýba), `skuska` = skúšobné vydanie; do šablóny sa nepíše
        assert_eq!(z.kanal_pouzivatel_skuska, None);
        for (t, v) in [("stabilny", Some(false)), ("skuska", Some(true)), ("Skúška", Some(true)), ("", None)]
        {
            let (z, u) = NastavenieZariadenia::z_textu(&format!("rezim=pouzivatel\nkanal_pouzivatel={t}\n"));
            assert!(u.is_empty() && z.kanal_pouzivatel_skuska == v, "{t}");
        }
        assert_eq!(NastavenieZariadenia::z_textu("kanal_pouzivatel=beta\n").1.len(), 1);
        assert!(!blok_prepinacov().contains("kanal_pouzivatel"));
        let z = NastavenieZariadenia::z_textu("rezim=pouzivatel\njazyk=cs\n").0;
        assert_eq!((z.zhasni_min, z.vypni_min, z.jazyk.as_deref()), (Some(5), Some(120), Some("cs")));
        // krabička vlastníka – bez riadku, prázdny alebo `vlastnik`: nič sa nemení
        for t in [String::new(), "rezim=\n".into(), "rezim=vlastnik\n".into()] {
            let z = NastavenieZariadenia::z_textu(&format!("{t}zberac={kluc}\n")).0;
            assert!(!z.pouzivatel);
            assert!(z.zberac.is_some());
            assert_eq!((z.zhasni_min, z.vypni_min, z.jazyk, z.pokus), (None, None, None, None));
        }
        let (z, u) = NastavenieZariadenia::z_textu("rezim=hocico\n");
        assert_eq!((z.pouzivatel, u.len()), (false, 1));
        assert!(!blok_prepinacov().contains("rezim"));
        assert!(
            rezim_pouzivatela_v_texte("# x\nrezim=pouzivatel\n") && !rezim_pouzivatela_v_texte("meno=a\n")
        );
    }

    /// **H340:** Zapisovač – `rezim=pouzivatel` v texte SKLENIK.TXT, bez kľúča zberača; všetko sa zmestí do miesta
    /// v obraze aj s najdlhším menom a Wi-Fi.
    #[test]
    fn h340_text_pouzivatela_bez_zberaca() {
        let n = Nastavenie {
            meno: Some("a".repeat(32)),
            wifi: Some("w".repeat(32)),
            wifi_heslo: Some("h".repeat(63)),
            jazyk: Some("sk-sk".into()),
            meranie: Some(true),
            zberac: Some([7; 32]),
            rola: None,
            pouzivatel: true,
            hlasenia_von: Some(true),
            hlasenia_rele2: None,
        };
        let t = n.text();
        let miesto = include_bytes!("../../boot/sklenik.txt").len();
        assert!(t.len() < miesto, "SKLENIK.TXT {} B, miesto {miesto} B", t.len());
        let z = NastavenieZariadenia::z_textu(&t).0;
        assert!(z.pouzivatel && z.zberac.is_none() && !t.contains("zberac="));
        let n = Nastavenie::z_argumentov(["rezim=pouzivatel", "meno=x"].into_iter()).unwrap();
        assert!(n.pouzivatel);
        assert!(Nastavenie::z_argumentov(["rezim=vlastnik"].into_iter()).is_err());
        // bez režimu kľúč zberača ostáva
        let t = Nastavenie { zberac: Some([7; 32]), ..Nastavenie::default() }.text();
        assert!(t.contains("zberac=") && !t.contains("rezim=") && !t.contains("hlasenia_von="));
    }

    /// **H501:** riadky vlastného relé hlásení – zápis, čítanie, doplnenie do zachovaného SKLENIK.TXT, zlé hodnoty.
    #[test]
    fn h501_rele_hlaseni() {
        const T: &str = "skusobna_tema-0123456789ABCD";
        let r = ReleHlaseni::nove("https://rele.example.org", T).unwrap();
        let n = Nastavenie { pouzivatel: true, hlasenia_rele2: Some(r.clone()), ..Nastavenie::default() };
        let (z, u) = NastavenieZariadenia::z_textu(&n.text());
        assert_eq!((z.hlasenia_rele2.as_ref(), u.len()), (Some(&r), 0), "{u:?}");
        assert!(!format!("{n:?}").contains("example.org"));
        // aj najdlhšie hodnoty sa zmestia do miesta pre SKLENIK.TXT v obraze (4 KB)
        let najdlhsie = Nastavenie {
            meno: Some("a".repeat(32)),
            wifi: Some("b".repeat(32)),
            wifi_heslo: Some("c".repeat(63)),
            jazyk: Some("sk".into()),
            meranie: Some(true),
            hlasenia_von: Some(true),
            hlasenia_rele2: ReleHlaseni::nove(&format!("https://{}.sk", "d".repeat(97)), &"e".repeat(64)),
            ..n.clone()
        };
        assert!(
            najdlhsie.hlasenia_rele2.is_some() && najdlhsie.text().len() <= 4096,
            "{}",
            najdlhsie.text().len()
        );
        // krabička vlastníka riadky nemá
        assert!(!Nastavenie { pouzivatel: false, ..n.clone() }.text().contains("hlasenia_rele2"));
        // zachovaný SKLENIK.TXT: doplnenie a nahradenie, ostatné riadky ostanú
        let stary = format!(
            "meno=a\r\nrezim=pouzivatel\r\nhlasenia_rele2=https://stare.example\r\nhlasenia_tema2={T}\r\n"
        );
        let t = r.do_textu(&stary);
        assert!(
            t.starts_with("meno=a\nrezim=pouzivatel\n") && !t.contains("stare") && t.matches(T).count() == 1
        );
        assert_eq!(NastavenieZariadenia::z_textu(&t).0.hlasenia_rele2, Some(r));
        assert_eq!(bez_rele_hlaseni(&t), "meno=a\nrezim=pouzivatel\n");
        // jeden riadok alebo zlá hodnota – relé nie je; upozornenie hodnotu nevypíše
        for (t, upozorneni) in [
            (format!("hlasenia_tema2={T}\n"), 0),
            ("hlasenia_rele2=https://rele.example.org\n".to_string(), 0),
            (format!("hlasenia_rele2=http://rele.example.org\nhlasenia_tema2={T}\n"), 1),
            (format!("hlasenia_rele2=https://ntfy.sh\nhlasenia_tema2={T}\n"), 1),
            (format!("hlasenia_rele2=https://rele.example.org/x\nhlasenia_tema2={T}\n"), 1),
            ("hlasenia_rele2=https://rele.example.org\nhlasenia_tema2=kratka\n".to_string(), 1),
            ("hlasenia_rele2=\nhlasenia_tema2=\n".to_string(), 0),
        ] {
            let (z, u) = NastavenieZariadenia::z_textu(&t);
            assert_eq!((z.hlasenia_rele2, u.len()), (None, upozorneni), "{t}");
            assert!(!u.concat().contains("example"), "{u:?}");
        }
    }

    /// **H357, H364:** otázka na hlásenia chýb pri prvom štarte – Zapisovač ju píše len pri obraze u používateľa
    /// (predvolene `nie`), krabička ju prečíta; chýba = nie.
    #[test]
    fn h357_hlasenia_von() {
        let t = Nastavenie { pouzivatel: true, ..Nastavenie::default() }.text();
        assert!(t.contains("hlasenia_von=nie\n"), "{t}");
        assert_eq!(NastavenieZariadenia::z_textu(&t).0.hlasenia_von, Some(false));
        let t = Nastavenie { pouzivatel: true, hlasenia_von: Some(true), ..Nastavenie::default() }.text();
        assert!(t.contains("hlasenia_von=ano\n"));
        let (z, u) = NastavenieZariadenia::z_textu(&t);
        assert!(u.is_empty(), "{u:?}");
        assert_eq!(z.hlasenia_von, Some(true));
        assert_eq!(NastavenieZariadenia::z_textu("rezim=pouzivatel\n").0.hlasenia_von, None);
        let (_, u) = NastavenieZariadenia::z_textu("hlasenia_von=mozno\n");
        assert_eq!(u.len(), 1);
        let n = Nastavenie::z_argumentov(["rezim=pouzivatel", "hlasenia_von=ano"].into_iter()).unwrap();
        assert_eq!(n.hlasenia_von, Some(true));
    }

    /// **H347:** úspory siete na linke predvolene vypnuté, `siet_uspora=ano` ich vráti; `siet_rychlost=100` pevný
    /// strop linky, inak plná ponuka čipu.
    #[test]
    fn h347_siet_uspora_a_rychlost() {
        let (n, u) = NastavenieZariadenia::z_textu("meno=x\n");
        assert!(u.is_empty());
        assert!(!n.siet_uspora() && !SIET_USPORA_PREDVOLENA);
        assert_eq!(n.strop_linky_mbs(), 1000);
        let (n, u) = NastavenieZariadenia::z_textu("siet_uspora=ano\nsiet_rychlost=100\n");
        assert!(u.is_empty(), "{u:?}");
        assert!(n.siet_uspora());
        assert_eq!(n.strop_linky_mbs(), 100);
        let (n, u) = NastavenieZariadenia::z_textu("siet_uspora=nie\nsiet_rychlost=auto\n");
        assert!(u.is_empty(), "{u:?}");
        assert!(!n.siet_uspora());
        assert_eq!(n.strop_linky_mbs(), 1000);
        let (_, u) = NastavenieZariadenia::z_textu("siet_uspora=možno\nsiet_rychlost=10\n");
        assert_eq!(u.len(), 2, "{u:?}");
        // obraz u používateľa úspory nezapína
        let (n, _) = NastavenieZariadenia::z_textu("rezim=pouzivatel\n");
        assert!(!n.siet_uspora());
    }
}
