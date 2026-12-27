//! **Údaje stôp MP4** (H471), ktoré čítačka orchidea-media nedrží a pravidlá stôp potrebujú – vlastný krátky
//! rozbor `moov` (ISO/IEC 14496-12):
//! - `tkhd` – `track_ID` a príznak `track_enabled` (§8.3.2),
//! - `udta/name` – meno stopy (zapisuje ho napr. Kometa) a `udta/kind` – roly MPEG-DASH (§8.10.4, schéma
//!   `urn:mpeg:dash:role:2011`: `commentary`, `caption`, `description`, `dub`, `main`, `forced-subtitle`),
//! - `mdia/hdlr` – meno obsluhy (len ak nie je všeobecné, napr. „SoundHandler“), `mdia/elng` – jazyk BCP 47 (§8.4.6),
//! - `tx3g` v `stsd` – `displayFlags`: niektoré (0x40000000) alebo všetky (0x80000000) vzorky vynútené
//!   (3GPP TS 26.245 §5.16).

use orchidea_media::zdroj::ZdrojBajtov;

/// Najväčší `moov`, ktorý sa načíta do pamäte.
const NAJVIAC_MOOV: u64 = 64 << 20;

/// Údaje jednej stopy.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UdajeStopyMp4 {
    pub id: u64,
    pub meno: Option<String>,
    pub zapnuta: bool,
    pub vynutena: bool,
    pub komentar: bool,
    pub pre_nepocujucich: bool,
    pub pre_nevidiacich: bool,
    pub povodna: Option<bool>,
    pub jazyk_bcp47: Option<String>,
}

/// Boxy v údajoch: (typ, obsah). Veľkosť 1 = 64-bitová, 0 = po koniec; poškodený box ukončí zoznam.
fn boxy(d: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut v = Vec::new();
    let mut i = 0usize;
    while i + 8 <= d.len() {
        let n = u32::from_be_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) as u64;
        let typ = [d[i + 4], d[i + 5], d[i + 6], d[i + 7]];
        let (hlava, n) = match n {
            0 => (8, (d.len() - i) as u64),
            1 => match d.get(i + 8..i + 16) {
                Some(x) => (16, u64::from_be_bytes(x.try_into().unwrap_or([0; 8]))),
                None => break,
            },
            n => (8, n),
        };
        let Some(po) =
            usize::try_from(n).ok().and_then(|n| i.checked_add(n)).filter(|&p| p <= d.len() && n >= hlava)
        else {
            break;
        };
        v.push((typ, &d[i + hlava as usize..po]));
        i = po;
    }
    v
}

fn podbox<'a>(d: &'a [u8], typ: &[u8; 4]) -> Option<&'a [u8]> {
    boxy(d).into_iter().find(|b| &b.0 == typ).map(|b| b.1)
}

/// Reťazec ukončený nulou (alebo koncom údajov).
fn cstr(d: &[u8]) -> (String, &[u8]) {
    let n = d.iter().position(|&b| b == 0).unwrap_or(d.len());
    (String::from_utf8_lossy(&d[..n]).trim().to_string(), d.get(n + 1..).unwrap_or_default())
}

/// Nájde a načíta `moov` (najvyššie boxy súboru).
pub fn najdi_moov(z: &dyn ZdrojBajtov) -> Option<Vec<u8>> {
    let mut p = 0u64;
    let dlzka = z.dlzka();
    while p + 8 <= dlzka {
        let mut h = [0u8; 16];
        let n = z.citaj_na(p, &mut h).ok()?;
        if n < 8 {
            return None;
        }
        let mut velkost = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let mut hlava = 8;
        if velkost == 1 {
            if n < 16 {
                return None;
            }
            velkost = u64::from_be_bytes(h[8..16].try_into().ok()?);
            hlava = 16;
        } else if velkost == 0 {
            velkost = dlzka - p;
        }
        if velkost < hlava {
            return None;
        }
        if &h[4..8] == b"moov" {
            let obsah = velkost - hlava;
            if obsah > NAJVIAC_MOOV {
                return None;
            }
            let mut m = vec![0u8; obsah as usize];
            let mut i = 0;
            while i < m.len() {
                let k = z.citaj_na(p + hlava + i as u64, &mut m[i..]).ok()?;
                if k == 0 {
                    return None;
                }
                i += k;
            }
            return Some(m);
        }
        p = p.checked_add(velkost)?;
    }
    None
}

/// Údaje všetkých stôp z obsahu `moov`.
pub fn udaje_stop(moov: &[u8]) -> Vec<UdajeStopyMp4> {
    boxy(moov).into_iter().filter(|b| &b.0 == b"trak").filter_map(|b| stopa(b.1)).collect()
}

fn stopa(trak: &[u8]) -> Option<UdajeStopyMp4> {
    let tkhd = podbox(trak, b"tkhd")?;
    let verzia = *tkhd.first()?;
    let priznaky = u32::from_be_bytes([0, *tkhd.get(1)?, *tkhd.get(2)?, *tkhd.get(3)?]);
    let o = if verzia == 1 { 20 } else { 12 };
    let id = u32::from_be_bytes(tkhd.get(o..o + 4)?.try_into().ok()?) as u64;
    let mut u = UdajeStopyMp4 { id, zapnuta: priznaky & 1 != 0, ..UdajeStopyMp4::default() };
    if let Some(udta) = podbox(trak, b"udta") {
        for (typ, obsah) in boxy(udta) {
            match &typ {
                b"name" => u.meno = Some(cstr(obsah).0).filter(|m| !m.is_empty()),
                b"kind" => {
                    let (schema, zvysok) = cstr(obsah.get(4..).unwrap_or_default());
                    let hodnota = cstr(zvysok).0.to_ascii_lowercase();
                    if schema.contains("dash:role") {
                        match hodnota.as_str() {
                            "commentary" => u.komentar = true,
                            "caption" => u.pre_nepocujucich = true,
                            "description" => u.pre_nevidiacich = true,
                            "dub" => u.povodna = Some(false),
                            "main" => u.povodna = u.povodna.or(Some(true)),
                            h if h.contains("forced") => u.vynutena = true,
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mdia = podbox(trak, b"mdia")?;
    if u.meno.is_none()
        && let Some(hdlr) = podbox(mdia, b"hdlr")
    {
        u.meno = Some(cstr(hdlr.get(24..).unwrap_or_default()).0).filter(|m| !m.is_empty());
    }
    if let Some(elng) = podbox(mdia, b"elng") {
        u.jazyk_bcp47 = Some(cstr(elng.get(4..).unwrap_or_default()).0).filter(|j| !j.is_empty());
    }
    let stsd = podbox(mdia, b"minf").and_then(|m| podbox(m, b"stbl")).and_then(|s| podbox(s, b"stsd"));
    if let Some((typ, zaznam)) = stsd.and_then(|s| boxy(s.get(8..)?).into_iter().next())
        && &typ == b"tx3g"
        && let Some(f) = zaznam.get(8..12)
    {
        u.vynutena |= u32::from_be_bytes(f.try_into().unwrap_or([0; 4])) & 0xC000_0000 != 0;
    }
    Some(u)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn bx(typ: &[u8; 4], obsah: &[u8]) -> Vec<u8> {
        let mut v = ((obsah.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(typ);
        v.extend_from_slice(obsah);
        v
    }

    #[test]
    fn meno_roly_a_vynutene() {
        let mut tkhd = vec![0, 0, 0, 3];
        tkhd.extend_from_slice(&[0; 8]);
        tkhd.extend_from_slice(&7u32.to_be_bytes());
        let mut kind = vec![0; 4];
        kind.extend_from_slice(b"urn:mpeg:dash:role:2011\0commentary\0");
        let udta = [bx(b"name", "Komentár režiséra\0".as_bytes()), bx(b"kind", &kind)].concat();
        let mut tx3g = vec![0; 8];
        tx3g.extend_from_slice(&0x8000_0000u32.to_be_bytes());
        let mut stsd = vec![0, 0, 0, 0, 0, 0, 0, 1];
        stsd.extend(bx(b"tx3g", &tx3g));
        let stbl = bx(b"stbl", &bx(b"stsd", &stsd));
        let mdia = bx(b"mdia", &[bx(b"elng", b"\0\0\0\0sk\0"), bx(b"minf", &stbl)].concat());
        let trak = bx(b"trak", &[bx(b"tkhd", &tkhd), bx(b"udta", &udta), mdia].concat());
        let u = udaje_stop(&trak);
        assert_eq!(u.len(), 1);
        assert_eq!(u[0].id, 7);
        assert!(u[0].zapnuta && u[0].komentar && u[0].vynutena);
        assert_eq!(u[0].meno.as_deref(), Some("Komentár režiséra"));
        assert_eq!(u[0].jazyk_bcp47.as_deref(), Some("sk"));
    }
}
