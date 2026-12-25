//! **H424 – LÝRA – Moje médiá: príprava fotiek** – náhľady dlaždíc a fotka na celú obrazovku.
//!
//! - **Rýchly náhľad** ([`rychly_nahlad`]): malý obrázok, ktorý fotoaparát či telefón uložil do údajov Exif (JEITA
//!   CP-3451, IFD1 – spravidla 160 × 120 bodov). Stačí naň začiatok súboru ([`HLAVICKA_NAHLADU`]) a dekóduje sa za
//!   pár milisekúnd – mriežka fotiek sa zaplní hneď a krabička sa nezohreje. Natočí sa podľa Exif fotky a čierne
//!   pásy (náhľad 4 : 3 pri fotke 3 : 2) sa orežú podľa rozmerov fotky.
//! - **Ostrý náhľad** ([`ostry_nahlad`]): fotka zmenšená už pri dekódovaní (JPEG v DCT na 1/2 až 1/8) na rozmer
//!   dlaždice – robí sa len pri nečinnosti a v chlade (rozhoduje vlákno práce).
//! - **Fotka na celú obrazovku** ([`fotka_na_obrazovku`]): natočená podľa Exif a zmenšená na obrazovku; JPEG a PNG
//!   cestou šetriča – rodinného albumu ([`crate::setric_album::priprav_obrazok`]: strážca pamäte), WebP, TIFF a
//!   JPEG XL všeobecnou čítačkou s limitom bodov.
//!
//! Súkromie: nič z toho nepíše do denníka mená ani obsah – volajúci zapíše len počty a časy.

use orchidea_formaty::{Format, Limity};
use orchidea_tv::lyra::ChybaFotky;
use orchidea_tv::s3::Plagat;

use crate::setric_album::{Preskok, orez_na_pomer, priprav_obrazok, zmensi_na_obrazovku};

/// Koľko zo začiatku súboru stačí na rýchly náhľad (segment Exif má najviac 64 KiB a je pri začiatku súboru).
pub const HLAVICKA_NAHLADU: usize = 128 << 10;
/// Najväčší súbor fotky, ktorý sa číta do pamäte.
pub const NAJVIAC_SUBOR_FOTKY: u64 = 96 << 20;
/// Najviac bodov fotky, ktorá sa dekóduje celá (WebP, TIFF, JPEG XL – bez zmenšenia pri dekódovaní; ako PNG
/// šetriča, [`crate::setric_album::NAJVIAC_PNG_BODOV`]).
const NAJVIAC_BODOV_CELEJ: u64 = crate::setric_album::NAJVIAC_PNG_BODOV;
/// Najmenší náhľad z Exif, ktorý sa ešte použije (menší je na dlaždici len škvrna).
const NAJMENSI_NAHLAD: usize = 64;

fn limity() -> Limity {
    Limity { pixelov: 50_000_000, bajtov: 256 << 20, metadat: 8 << 20 }
}

/// Voľná pamäť krabičky (`MemAvailable`); `None` = nevedno.
pub fn volna_pamat() -> Option<u64> {
    crate::setric_album::volna_z_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

/// Čo je v hlavičke JPEG: náhľad z Exif (bajty JPEG), natočenie fotky (Exif Orientation 1–8; 1 = bez natočenia)
/// a rozmery fotky zo značky SOF (pred natočením).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HlavickaJpeg<'a> {
    pub nahlad: Option<&'a [u8]>,
    pub natocenie: u8,
    pub rozmer: Option<(usize, usize)>,
}

fn u16_z(d: &[u8], i: usize, male: bool) -> Option<u16> {
    let b = d.get(i..i + 2)?;
    Some(if male { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
}

fn u32_z(d: &[u8], i: usize, male: bool) -> Option<u32> {
    let b = d.get(i..i + 4)?;
    let b = [b[0], b[1], b[2], b[3]];
    Some(if male { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
}

/// Položka adresára TIFF: (značka, typ, hodnota alebo adresa).
type PolozkaIfd = (u16, u16, u32);

/// Položky jedného adresára TIFF (IFD) na adrese `od` a adresa ďalšieho adresára.
fn adresar(tiff: &[u8], od: usize, male: bool) -> Option<(Vec<PolozkaIfd>, usize)> {
    let n = usize::from(u16_z(tiff, od, male)?);
    // adresár Exif má desiatky položiek – stovky znamenajú poškodený súbor
    if n > 512 {
        return None;
    }
    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        let p = od + 2 + i * 12;
        let (znacka, typ) = (u16_z(tiff, p, male)?, u16_z(tiff, p + 2, male)?);
        // hodnota typu SHORT (3) je v prvých dvoch bajtoch poľa, LONG (4) v celom
        let hodnota = if typ == 3 { u32::from(u16_z(tiff, p + 8, male)?) } else { u32_z(tiff, p + 8, male)? };
        v.push((znacka, typ, hodnota));
    }
    let dalsi = u32_z(tiff, od + 2 + n * 12, male).unwrap_or(0) as usize;
    Some((v, dalsi))
}

/// Náhľad a natočenie z bloku TIFF segmentu Exif (TIFF 6.0: hlavička, IFD0 – natočenie `0x0112`, IFD1 – náhľad
/// JPEG `0x0201` adresa a `0x0202` dĺžka).
fn z_exif(tiff: &[u8]) -> (Option<&[u8]>, u8) {
    let male = match tiff.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return (None, 1),
    };
    if u16_z(tiff, 2, male) != Some(42) {
        return (None, 1);
    }
    let Some(ifd0) = u32_z(tiff, 4, male).map(|x| x as usize) else { return (None, 1) };
    let Some((polozky, ifd1)) = adresar(tiff, ifd0, male) else { return (None, 1) };
    let natocenie = polozky
        .iter()
        .find(|(z, t, _)| *z == 0x0112 && *t == 3)
        .map(|(_, _, h)| *h)
        .filter(|h| (1..=8).contains(h))
        .map_or(1, |h| h as u8);
    let nahlad = (ifd1 != 0)
        .then(|| adresar(tiff, ifd1, male))
        .flatten()
        .and_then(|(p, _)| {
            let najdi = |z: u16| p.iter().find(|(x, ..)| *x == z).map(|(_, _, h)| *h as usize);
            let (od, dlzka) = (najdi(0x0201)?, najdi(0x0202)?);
            tiff.get(od..od.checked_add(dlzka)?)
        })
        .filter(|n| n.len() > 4 && n.starts_with(&[0xFF, 0xD8]));
    (nahlad, natocenie)
}

/// Hlavička JPEG zo začiatku súboru `data` (stačí [`HLAVICKA_NAHLADU`]): prejde segmenty po začiatok obrazových
/// údajov (ISO/IEC 10918-1 príloha B). Iný formát alebo poškodený začiatok = `None`.
pub fn hlavicka_jpeg(data: &[u8]) -> Option<HlavickaJpeg<'_>> {
    if !data.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut h = HlavickaJpeg { nahlad: None, natocenie: 1, rozmer: None };
    let mut exif = false;
    let mut i = 2;
    while let Some(&[0xFF, znacka]) = data.get(i..i + 2).and_then(|b| <&[u8; 2]>::try_from(b).ok()) {
        match znacka {
            // výplň pred značkou
            0xFF => {
                i += 1;
                continue;
            }
            // značky bez dĺžky
            0x01 | 0xD0..=0xD8 => {
                i += 2;
                continue;
            }
            // začiatok obrazových údajov alebo koniec – ďalej hlavička nie je
            0xDA | 0xD9 => break,
            _ => {}
        }
        let Some(dlzka) = u16_z(data, i + 2, false).map(usize::from).filter(|d| *d >= 2) else { break };
        let telo = data.get(i + 4..i + 2 + dlzka);
        match (znacka, telo) {
            // APP1 Exif – prvý (druhý APP1 býva XMP)
            (0xE1, Some(t)) if !exif && t.starts_with(b"Exif\0\0") => {
                exif = true;
                (h.nahlad, h.natocenie) = z_exif(&t[6..]);
            }
            // SOF0–SOF15 okrem DHT (C4), JPG (C8) a DAC (CC): presnosť, výška, šírka
            (0xC0..=0xCF, Some(t)) if !matches!(znacka, 0xC4 | 0xC8 | 0xCC) => {
                if let (Some(v), Some(s)) = (u16_z(t, 1, false), u16_z(t, 3, false))
                    && v > 0
                    && s > 0
                {
                    h.rozmer = Some((usize::from(s), usize::from(v)));
                }
                break;
            }
            _ => {}
        }
        i += 2 + dlzka;
    }
    Some(h)
}

/// Obrázok natočený podľa Exif Orientation `natocenie` (1–8; iná hodnota = bez zmeny). Hodnoty 5–8 vymenia
/// šírku a výšku.
pub fn natoc(p: &Plagat, natocenie: u8) -> Plagat {
    let (w, h) = (p.w, p.h);
    if !(2..=8).contains(&natocenie) || w == 0 || h == 0 || p.body.len() < w * h {
        return p.clone();
    }
    let vymena = natocenie >= 5;
    let (nw, nh) = if vymena { (h, w) } else { (w, h) };
    let mut body = Vec::with_capacity(nw * nh);
    for y in 0..nh {
        for x in 0..nw {
            // bod (x, y) natočeného obrázka je bod (sx, sy) uloženého
            let (sx, sy) = match natocenie {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            body.push(p.body[sy * w + sx]);
        }
    }
    Plagat { body, w: nw, h: nh }
}

/// **Rýchly náhľad** zo začiatku súboru fotky: náhľad z Exif, orezaný o čierne pásy na pomer strán fotky a
/// natočený. `None` = súbor náhľad nemá (alebo to nie je JPEG) – dlaždica počká na ostrý.
pub fn rychly_nahlad(hlavicka: &[u8]) -> Option<Plagat> {
    let h = hlavicka_jpeg(hlavicka)?;
    let nahlad = h.nahlad?;
    // náhľad je malý JPEG – dekóduje sa celý, bez strážcu pamäte
    let (f, ..) = priprav_obrazok(nahlad, 4096, 4096, None, false).ok()?;
    let p = f.obraz;
    if p.w < NAJMENSI_NAHLAD || p.h < NAJMENSI_NAHLAD / 2 {
        return None;
    }
    // fotoaparát ukladá náhľad 4 : 3 s čiernymi pásmi, keď je fotka 3 : 2 či 16 : 9 – orez na pomer fotky
    let p = match h.rozmer {
        Some((w, v)) => orez_na_pomer(&p, w, v),
        None => p,
    };
    Some(natoc(&p, h.natocenie))
}

fn z_preskoku(p: Preskok) -> ChybaFotky {
    match p {
        Preskok::Velka { .. } => ChybaFotky::Privelka,
        Preskok::Chybna => ChybaFotky::Nezobrazitelna,
    }
}

/// Fotka formátu, ktorý šetrič nečíta (WebP, TIFF, JPEG XL): dekóduje sa celá – len do limitu bodov a pamäte.
fn cela(data: &[u8]) -> Result<Plagat, ChybaFotky> {
    let popis = orchidea_formaty::citaj_popis(data, &limity()).map_err(|_| ChybaFotky::Nezobrazitelna)?;
    let bodov = popis.sirka as u64 * popis.vyska as u64;
    // 16 B na bod: rozbalené vzorky, prevod na zobrazenie a body obrazovky
    if bodov > NAJVIAC_BODOV_CELEJ || volna_pamat().is_some_and(|v| bodov.saturating_mul(16) > v / 2) {
        return Err(ChybaFotky::Privelka);
    }
    let o = orchidea_formaty::citaj(data, &limity()).map_err(|_| ChybaFotky::Nezobrazitelna)?;
    let o = orchidea_formaty::nahlad::na_zobrazenie(o).map_err(|_| ChybaFotky::Nezobrazitelna)?;
    crate::plagaty::na_body(&o).ok_or(ChybaFotky::Nezobrazitelna)
}

/// **Fotka na celú obrazovku** `sw × sh` (obrazové body): natočená podľa Exif, zmenšená tak, aby sa zmestila
/// (nezväčšuje sa – menšiu obrazovka ukáže v strede).
pub fn fotka_na_obrazovku(data: &[u8], sw: usize, sh: usize) -> Result<Plagat, ChybaFotky> {
    match orchidea_formaty::rozpoznaj(data) {
        Some(Format::Jpeg | Format::Png) => {
            priprav_obrazok(data, sw, sh, volna_pamat(), false).map(|(f, ..)| f.obraz).map_err(z_preskoku)
        }
        Some(_) => cela(data).map(|p| zmensi_na_obrazovku(&p, sw, sh)),
        None => Err(ChybaFotky::Nezobrazitelna),
    }
}

/// **Ostrý náhľad** dlaždice `w × h` (obrazové body): stred fotky orezaný na pomer dlaždice.
pub fn ostry_nahlad(data: &[u8], w: usize, h: usize) -> Result<Plagat, ChybaFotky> {
    match orchidea_formaty::rozpoznaj(data) {
        Some(Format::Jpeg | Format::Png) => {
            priprav_obrazok(data, w, h, volna_pamat(), true).map(|(f, ..)| f.obraz).map_err(z_preskoku)
        }
        Some(_) => {
            let p = orez_na_pomer(&cela(data)?, w, h);
            Ok(if p.w > w { crate::plagaty::zmensi_plosne(&p, w) } else { p })
        }
        None => Err(ChybaFotky::Nezobrazitelna),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Obrázok `w × h` so štyrmi rôznymi rohmi (červený vľavo hore, zelený vpravo hore, modrý vľavo dole, biely
    /// vpravo dole) – podľa rohov sa pozná natočenie.
    fn rohy(w: usize, h: usize) -> Plagat {
        let mut body = vec![0x202020u32; w * h];
        body[0] = 0xFF0000;
        body[w - 1] = 0x00FF00;
        body[(h - 1) * w] = 0x0000FF;
        body[h * w - 1] = 0xFFFFFF;
        Plagat { body, w, h }
    }

    fn rohy_z(p: &Plagat) -> [u32; 4] {
        [p.body[0], p.body[p.w - 1], p.body[(p.h - 1) * p.w], p.body[p.h * p.w - 1]]
    }

    /// Natočenie podľa Exif (JEITA CP-3451, značka Orientation): kam sa dostanú rohy uloženého obrázka.
    #[test]
    fn h424_natocenie_podla_exif() {
        let p = rohy(4, 3);
        let (c, z, m, b) = (0xFF0000, 0x00FF00, 0x0000FF, 0xFFFFFF);
        // [vľavo hore, vpravo hore, vľavo dole, vpravo dole] na obrazovke
        for (natocenie, ocakavane, rozmer) in [
            (1u8, [c, z, m, b], (4, 3)),
            (2, [z, c, b, m], (4, 3)),
            (3, [b, m, z, c], (4, 3)),
            (4, [m, b, c, z], (4, 3)),
            (5, [c, m, z, b], (3, 4)),
            // 6: uložený nultý riadok je pravý okraj obrazu – otočiť o 90° v smere hodín
            (6, [m, c, b, z], (3, 4)),
            (7, [b, z, m, c], (3, 4)),
            // 8: o 90° proti smeru hodín
            (8, [z, b, c, m], (3, 4)),
        ] {
            let n = natoc(&p, natocenie);
            assert_eq!((n.w, n.h), rozmer, "natočenie {natocenie}");
            assert_eq!(rohy_z(&n), ocakavane, "natočenie {natocenie}");
        }
        // neznáma hodnota a prázdny obrázok = bez zmeny (žiadny pád)
        assert_eq!(natoc(&p, 0), p);
        assert_eq!(natoc(&p, 9), p);
        let prazdny = Plagat { body: Vec::new(), w: 0, h: 0 };
        assert_eq!(natoc(&prazdny, 6), prazdny);
        // dvakrát o 180° = pôvodný; 6 a potom 8 = pôvodný
        assert_eq!(natoc(&natoc(&p, 3), 3), p);
        assert_eq!(natoc(&natoc(&p, 6), 8), p);
    }

    /// Segment APP1 Exif s natočením `natocenie` a (voliteľne) náhľadom `nahlad` v IFD1; `male` = poradie bajtov.
    fn exif(natocenie: u16, nahlad: Option<&[u8]>, male: bool) -> Vec<u8> {
        let u16b = |x: u16| if male { x.to_le_bytes() } else { x.to_be_bytes() };
        let u32b = |x: u32| if male { x.to_le_bytes() } else { x.to_be_bytes() };
        let mut t = Vec::new();
        t.extend_from_slice(if male { b"II" } else { b"MM" });
        t.extend_from_slice(&u16b(42));
        t.extend_from_slice(&u32b(8));
        // IFD0: jedna položka – Orientation (SHORT)
        t.extend_from_slice(&u16b(1));
        t.extend_from_slice(&u16b(0x0112));
        t.extend_from_slice(&u16b(3));
        t.extend_from_slice(&u32b(1));
        t.extend_from_slice(&u16b(natocenie));
        t.extend_from_slice(&[0, 0]);
        // adresa IFD1 (hneď za IFD0) alebo 0
        let ifd1 = t.len() as u32 + 4;
        t.extend_from_slice(&u32b(if nahlad.is_some() { ifd1 } else { 0 }));
        if let Some(n) = nahlad {
            let udaje = ifd1 + 2 + 2 * 12 + 4;
            t.extend_from_slice(&u16b(2));
            for (znacka, hodnota) in [(0x0201u16, udaje), (0x0202, n.len() as u32)] {
                t.extend_from_slice(&u16b(znacka));
                t.extend_from_slice(&u16b(4));
                t.extend_from_slice(&u32b(1));
                t.extend_from_slice(&u32b(hodnota));
            }
            t.extend_from_slice(&u32b(0));
            t.extend_from_slice(n);
        }
        let mut s = vec![0xFF, 0xE1];
        s.extend_from_slice(&((t.len() + 8) as u16).to_be_bytes());
        s.extend_from_slice(b"Exif\0\0");
        s.extend_from_slice(&t);
        s
    }

    /// JPEG `w × h` zapísaný vlastným kodérom (obsah: vodorovný prechod – po dekódovaní sa dá spoznať strana).
    fn jpeg(w: usize, h: usize) -> Vec<u8> {
        use orchidea_formaty::{Model, Obraz, Vzorky};
        let mut v = Vec::with_capacity(w * h * 3);
        for _ in 0..h {
            for x in 0..w {
                let c = (x * 255 / (w - 1).max(1)) as u8;
                v.extend_from_slice(&[c, 40, 255 - c]);
            }
        }
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).expect("obraz");
        orchidea_formaty::zapis(&o, Format::Jpeg).expect("jpeg")
    }

    /// Vloží segment `segment` hneď za značku začiatku obrázka (SOI).
    fn s_exif(jpeg: &[u8], segment: &[u8]) -> Vec<u8> {
        let mut v = jpeg[..2].to_vec();
        v.extend_from_slice(segment);
        v.extend_from_slice(&jpeg[2..]);
        v
    }

    #[test]
    fn h424_hlavicka_jpeg_nahlad_natocenie_a_rozmer() {
        let maly = jpeg(160, 120);
        let velky = jpeg(640, 360);
        for male in [true, false] {
            let s = s_exif(&velky, &exif(6, Some(&maly), male));
            let h = hlavicka_jpeg(&s).expect("hlavička");
            assert_eq!(h.natocenie, 6);
            assert_eq!(h.rozmer, Some((640, 360)));
            assert_eq!(h.nahlad, Some(&maly[..]));
            // stačí začiatok súboru: náhľad je celý v prvej časti
            let zaciatok = &s[..maly.len() + 600];
            assert_eq!(hlavicka_jpeg(zaciatok).and_then(|h| h.nahlad), Some(&maly[..]));
        }
        // bez Exif: žiadny náhľad, natočenie 1, rozmer zo SOF
        let h = hlavicka_jpeg(&velky).expect("hlavička");
        assert_eq!((h.nahlad, h.natocenie, h.rozmer), (None, 1, Some((640, 360))));
        // Exif bez IFD1
        let bez_ifd1 = s_exif(&velky, &exif(3, None, true));
        let h = hlavicka_jpeg(&bez_ifd1).unwrap();
        assert_eq!((h.nahlad, h.natocenie), (None, 3));
        // nie JPEG, prázdne a useknuté súbory – bez pádu
        assert_eq!(hlavicka_jpeg(b"\x89PNG\r\n\x1a\n"), None);
        assert_eq!(hlavicka_jpeg(&[]), None);
        let s = s_exif(&velky, &exif(6, Some(&maly), true));
        for n in [2, 3, 4, 10, 20, 40, 60, 200] {
            let _ = hlavicka_jpeg(&s[..n]);
        }
        // poškodený Exif (náhodné bajty, adresy mimo segmentu) – bez pádu, bez náhľadu
        let mut zly = exif(6, Some(&maly), true);
        for b in zly.iter_mut().skip(18).take(40) {
            *b = 0xFF;
        }
        let _ = hlavicka_jpeg(&s_exif(&velky, &zly));
        let mut mimo = exif(1, Some(&maly), true);
        // adresa náhľadu ďaleko za koncom segmentu
        let i = 10 + 8 + 2 + 12 + 4 + 2 + 8;
        mimo[i..i + 4].copy_from_slice(&0xFFFF_FF00u32.to_le_bytes());
        assert_eq!(hlavicka_jpeg(&s_exif(&velky, &mimo)).and_then(|h| h.nahlad), None);
    }

    /// Rýchly náhľad: z Exif, natočený podľa fotky a orezaný na jej pomer strán (náhľad 4 : 3, fotka 16 : 9).
    #[test]
    fn h424_rychly_nahlad_z_exif() {
        let maly = jpeg(160, 120);
        let velky = jpeg(640, 360);
        let n = rychly_nahlad(&s_exif(&velky, &exif(1, Some(&maly), true))).expect("náhľad");
        assert_eq!((n.w, n.h), (160, 90), "orez 4 : 3 → 16 : 9");
        // prechod zľava (modrá) doprava (červená) ostal vodorovný
        let (lavy, pravy) = (n.body[45 * 160 + 2], n.body[45 * 160 + 157]);
        assert!(lavy & 0xFF > 200 && pravy >> 16 > 200, "{lavy:06x} {pravy:06x}");
        // natočenie 6 (o 90° v smere hodín): na výšku, prechod zhora nadol
        let n = rychly_nahlad(&s_exif(&velky, &exif(6, Some(&maly), false))).expect("náhľad");
        assert_eq!((n.w, n.h), (90, 160));
        let (horny, dolny) = (n.body[2 * 90 + 45], n.body[157 * 90 + 45]);
        assert!(horny & 0xFF > 200 && dolny >> 16 > 200, "{horny:06x} {dolny:06x}");
        // bez náhľadu, s priveľmi malým náhľadom a pri inom formáte nič
        assert_eq!(rychly_nahlad(&velky), None);
        assert_eq!(rychly_nahlad(&s_exif(&velky, &exif(1, Some(&jpeg(32, 24)), true))), None);
        assert_eq!(rychly_nahlad(b"GIF89a"), None);
    }

    /// Fotka na obrazovku a ostrý náhľad: rozmery, natočenie podľa Exif, chyby namiesto pádu.
    #[test]
    fn h424_fotka_na_obrazovku_a_ostry_nahlad() {
        let velky = jpeg(640, 360);
        // zmestí sa do obrazovky – nezväčšuje sa
        let f = fotka_na_obrazovku(&velky, 1920, 1080).expect("fotka");
        assert_eq!((f.w, f.h), (640, 360));
        // menšia obrazovka – zmenšená so zachovaním pomeru
        let f = fotka_na_obrazovku(&velky, 320, 320).expect("fotka");
        assert_eq!((f.w, f.h), (320, 180));
        // natočená podľa Exif (6 = na výšku)
        let f = fotka_na_obrazovku(&s_exif(&velky, &exif(6, None, true)), 1920, 1080).expect("fotka");
        assert_eq!((f.w, f.h), (360, 640));
        // dlaždica: presný rozmer, stred orezaný
        let n = ostry_nahlad(&velky, 200, 150).expect("náhľad");
        assert_eq!((n.w, n.h), (200, 150));
        // poškodené a cudzie údaje
        assert_eq!(fotka_na_obrazovku(b"toto nie je fotka", 1920, 1080), Err(ChybaFotky::Nezobrazitelna));
        assert_eq!(fotka_na_obrazovku(&[], 1920, 1080), Err(ChybaFotky::Nezobrazitelna));
        assert_eq!(
            ostry_nahlad(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2], 200, 150),
            Err(ChybaFotky::Nezobrazitelna)
        );
        // useknutý súbor (kľúč vytiahnutý počas čítania): chyba alebo časť obrázka, nikdy pád
        for n in [velky.len() / 3, velky.len() / 2, velky.len() - 2] {
            let _ = ostry_nahlad(&velky[..n], 200, 150);
            let _ = fotka_na_obrazovku(&velky[..n], 1920, 1080);
        }
    }
}
