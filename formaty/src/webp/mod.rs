//! WebP – kontajner RIFF (RFC 9649, časť 2) a dekodéry obrazu.
//!
//! Podporované: bezstratový obraz (`VP8L`) aj stratový (`VP8`, kľúčová snímka) s priehľadnosťou (`ALPH`),
//! v jednoduchom aj rozšírenom kontajneri (`VP8X`) s profilom ICC, Exif a XMP. **Zatiaľ nie:** animácia.

pub mod vp8;
mod vp8_tabulky;
pub mod vp8l;

use crate::obraz::{Farba, Limity, Metadata, Model, Obraz, Popis, Vzorky};
use orchidea_jadro::{Chyba, Vysledok};

fn chyba(s: &str) -> Chyba {
    Chyba::PoskodeneData(format!("WebP: {s}"))
}

fn nepodporovane(s: &str) -> Chyba {
    Chyba::NezhodaTypov { popis: format!("WebP: {s} zatiaľ nie je podporovaný"), navrh: None }
}

/// Je to súbor WebP (RIFF … WEBP)?
pub fn je_webp(data: &[u8]) -> bool {
    data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP"
}

/// Kusy (chunks) súboru, ktoré dekodér potrebuje.
#[derive(Default)]
struct Kusy<'a> {
    /// príznaky a rozmery plátna z `VP8X`
    vp8x: Option<(u8, usize, usize)>,
    vp8l: Option<&'a [u8]>,
    vp8: Option<&'a [u8]>,
    alph: Option<&'a [u8]>,
    animacia: bool,
    icc: Option<&'a [u8]>,
    exif: Option<&'a [u8]>,
    xmp: Option<&'a [u8]>,
}

fn kusy(data: &[u8]) -> Vysledok<Kusy<'_>> {
    if !je_webp(data) {
        return Err(chyba("chýba hlavička RIFF … WEBP"));
    }
    let velkost = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
    // súbor môže byť dlhší (nuly na konci), kratší nie
    let koniec = 8usize
        .checked_add(velkost)
        .filter(|&k| k <= data.len())
        .ok_or_else(|| chyba("súbor je kratší ako hlavička RIFF"))?;
    let mut k = Kusy::default();
    let mut p = 12usize;
    let mut prvy = true;
    while p + 8 <= koniec {
        let meno: [u8; 4] = [data[p], data[p + 1], data[p + 2], data[p + 3]];
        let n = u32::from_le_bytes([data[p + 4], data[p + 5], data[p + 6], data[p + 7]]) as usize;
        let od = p + 8;
        let do_ =
            od.checked_add(n).filter(|&d| d <= koniec).ok_or_else(|| chyba("kus presahuje koniec súboru"))?;
        let obsah = &data[od..do_];
        match &meno {
            b"VP8X" if prvy => {
                if obsah.len() < 10 {
                    return Err(chyba("krátky kus VP8X"));
                }
                let w = (obsah[4] as usize | (obsah[5] as usize) << 8 | (obsah[6] as usize) << 16) + 1;
                let h = (obsah[7] as usize | (obsah[8] as usize) << 8 | (obsah[9] as usize) << 16) + 1;
                k.vp8x = Some((obsah[0], w, h));
            }
            b"VP8L" if k.vp8l.is_none() && k.vp8.is_none() => k.vp8l = Some(obsah),
            b"VP8 " if k.vp8l.is_none() && k.vp8.is_none() => k.vp8 = Some(obsah),
            b"ALPH" if k.alph.is_none() => k.alph = Some(obsah),
            b"ANIM" | b"ANMF" => k.animacia = true,
            b"ICCP" if k.icc.is_none() => k.icc = Some(obsah),
            b"EXIF" if k.exif.is_none() => k.exif = Some(obsah),
            b"XMP " if k.xmp.is_none() => k.xmp = Some(obsah),
            _ => {}
        }
        prvy = false;
        // kusy sú zarovnané na párny počet bajtov
        p = do_ + (n & 1);
    }
    if let Some((priznaky, _, _)) = k.vp8x
        && priznaky & 0x02 != 0
    {
        k.animacia = true;
    }
    Ok(k)
}

fn metadata(k: &Kusy, limity: &Limity) -> Vysledok<(Farba, Metadata)> {
    let spolu = k.icc.map_or(0, |d| d.len()) + k.exif.map_or(0, |d| d.len()) + k.xmp.map_or(0, |d| d.len());
    if spolu as u64 > limity.metadat {
        return Err(Chyba::Limit(format!("WebP: metadáta {spolu} B nad limit")));
    }
    let farba = Farba { icc: k.icc.map(|d| d.to_vec()), ..Farba::default() };
    // Exif v WebP je blok TIFF (niektoré programy pridajú „Exif\0\0“ – odstráni sa)
    let exif = k.exif.map(|d| d.strip_prefix(b"Exif\0\0").unwrap_or(d).to_vec());
    let natocenie = exif.as_deref().and_then(crate::exif::natocenie).unwrap_or(1);
    let metadata = Metadata { exif, xmp: k.xmp.map(|d| d.to_vec()), natocenie, ..Metadata::default() };
    Ok((farba, metadata))
}

/// Prečíta obrázok WebP (RGB alebo RGBA, 8 bitov).
pub fn citaj(data: &[u8], limity: &Limity) -> Vysledok<Obraz> {
    citaj_v_mierke(data, limity, 1)
}

/// Prečíta obrázok zmenšený v pomere 1 : `mierka` (1, 2, 4 alebo 8; rozmer zaokrúhlený nahor) – pre náhľady
/// a plagáty. Stratový obraz (VP8) sa zmenší priamo z rovín Y, U, V priemerom plochy, bez prevodu plného
/// rozlíšenia do RGB (samotné dekódovanie VP8 zmenšiť nejde – predikcia potrebuje celé roviny). Bezstratový
/// obraz sa dekóduje celý a zmenší priemerom plochy v RGB. Výsledok sa od zmenšenia plného obrazu líši len
/// zaokrúhlením a interpoláciou farby (o niekoľko stupňov).
pub fn citaj_zmensene(data: &[u8], limity: &Limity, mierka: usize) -> Vysledok<Obraz> {
    if !matches!(mierka, 1 | 2 | 4 | 8) {
        return Err(Chyba::MimoRozsahu(format!("mierka WebP {mierka} (1, 2, 4, 8)")));
    }
    citaj_v_mierke(data, limity, mierka)
}

fn citaj_v_mierke(data: &[u8], limity: &Limity, mierka: usize) -> Vysledok<Obraz> {
    let k = kusy(data)?;
    if k.animacia {
        return Err(nepodporovane("animovaný WebP"));
    }
    let (farba, metadata) = metadata(&k, limity)?;
    let (w, h, alfa, vzorky) = if let Some(v) = k.vp8l {
        let (h, body) = vp8l::dekoduj(v, limity)?;
        if let Some((_, w, vy)) = k.vp8x
            && (w, vy) != (h.sirka, h.vyska)
        {
            return Err(chyba("rozmer plátna VP8X nesedí s obrazom"));
        }
        let alfa = h.alfa || k.vp8x.is_some_and(|(p, _, _)| p & 0x10 != 0);
        let kanaly = if alfa { 4 } else { 3 };
        let mut v = Vec::with_capacity(body.len() * kanaly);
        for p in body {
            v.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
            if alfa {
                v.push((p >> 24) as u8);
            }
        }
        if mierka > 1 {
            let z = vp8::priemer_plochy(&v, h.sirka * kanaly, h.sirka, h.vyska, kanaly, mierka);
            (h.sirka.div_ceil(mierka), h.vyska.div_ceil(mierka), alfa, z)
        } else {
            (h.sirka, h.vyska, alfa, v)
        }
    } else if let Some(v) = k.vp8 {
        let snimka = vp8::dekoduj(v, limity)?;
        let (w, h) = (snimka.sirka, snimka.vyska);
        if let Some((_, cw, ch)) = k.vp8x
            && (cw, ch) != (w, h)
        {
            return Err(chyba("rozmer plátna VP8X nesedí s obrazom"));
        }
        let a = k.alph.map(|a| priehladnost(a, w, h, limity)).transpose()?;
        match (a, mierka > 1) {
            (Some(a), false) => (w, h, true, vp8::na_rgba(&snimka, &a)),
            (None, false) => (w, h, false, vp8::na_rgb(&snimka)),
            (a, true) => {
                let (zw, zh, rgb) = vp8::na_rgb_zmensene(&snimka, mierka)?;
                match a {
                    Some(a) => {
                        let a = vp8::priemer_plochy(&a, w, w, h, 1, mierka);
                        let v = rgb.chunks_exact(3).zip(a).flat_map(|(p, a)| [p[0], p[1], p[2], a]).collect();
                        (zw, zh, true, v)
                    }
                    None => (zw, zh, false, rgb),
                }
            }
        }
    } else {
        return Err(chyba("chýba obraz (VP8L ani VP8)"));
    };
    let mut o = Obraz::novy(w, h, Model::Rgb, alfa, Vzorky::U8(vzorky))?;
    o.bitov = 8;
    o.farba = farba;
    o.metadata = metadata;
    Ok(o)
}

/// Priehľadnosť stratového WebP (kus `ALPH`, RFC 9649, 2.7.1.2): bez kompresie alebo tok VP8L bez hlavičky
/// (hodnota v zelenej zložke), potom spätný filter – vodorovný, zvislý alebo gradient.
fn priehladnost(d: &[u8], w: usize, h: usize, limity: &Limity) -> Vysledok<Vec<u8>> {
    let hlavicka = *d.first().ok_or_else(|| chyba("prázdny kus ALPH"))?;
    let mut a: Vec<u8> = match hlavicka & 3 {
        0 => d.get(1..1 + w * h).ok_or_else(|| chyba("krátky kus ALPH"))?.to_vec(),
        1 => vp8l::obraz_bez_hlavicky(&d[1..], w, h, limity)?.into_iter().map(|p| (p >> 8) as u8).collect(),
        _ => return Err(chyba("neznáma kompresia priehľadnosti")),
    };
    let filter = (hlavicka >> 2) & 3;
    if filter == 0 {
        return Ok(a);
    }
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            // (0, 0) má odhad 0; ľavý stĺpec odhaduje z bodu nad, horný rad z bodu vľavo
            let odhad = match (x, y) {
                (0, 0) => 0,
                (_, 0) => a[i - 1],
                (0, _) => a[i - w],
                _ => match filter {
                    1 => a[i - 1],
                    2 => a[i - w],
                    _ => (a[i - 1] as i32 + a[i - w] as i32 - a[i - w - 1] as i32).clamp(0, 255) as u8,
                },
            };
            a[i] = a[i].wrapping_add(odhad);
        }
    }
    Ok(a)
}

/// Popis bez dekódovania bodov (rozmery z hlavičky VP8L alebo VP8X).
pub fn citaj_popis(data: &[u8], limity: &Limity) -> Vysledok<Popis> {
    let k = kusy(data)?;
    let (farba, metadata) = metadata(&k, limity)?;
    let (sirka, vyska, alfa) = match (k.vp8x, k.vp8l) {
        (Some((p, w, h)), _) => (w, h, p & 0x10 != 0),
        (None, Some(v)) => {
            let h = vp8l::hlavicka(v)?;
            (h.sirka, h.vyska, h.alfa)
        }
        (None, None) => match k.vp8 {
            Some(v) => {
                let (w, h) = vp8::rozmery(v)?;
                (w, h, false)
            }
            None => return Err(chyba("chýba obraz (VP8L ani VP8)")),
        },
    };
    Ok(Popis { sirka, vyska, bitov: 8, kanalov: if alfa { 4 } else { 3 }, farba, metadata })
}
