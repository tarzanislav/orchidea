//! Bezstratový WebP (VP8L) podľa RFC 9649, časť 3–5.
//!
//! Obraz sú body ARGB (32 bitov) zakódované entropicky: Huffmanove kódy (prefix codes) pre zelenú zložku spolu
//! s dĺžkami spätných odkazov LZ77 a indexmi vyrovnávacej pamäte farieb (color cache), pre červenú, modrú,
//! priehľadnosť a vzdialenosti. Hlavný obraz môže mať viac skupín kódov podľa bloku (meta prefix codes). Pred
//! entropickým kódovaním mohol kodér použiť najviac štyri transformácie (každú raz) – dekodér ich vráti
//! v opačnom poradí: predikcia, farebná transformácia, odčítanie zelenej, paleta (color indexing).
//!
//! Huffmanove tabuľky a čítač bitov od najnižšieho sú spoločné s dekodérom DEFLATE.

use crate::deflate::rozbal::{CitacBitov, Dekoder};
use crate::obraz::Limity;
use orchidea_jadro::{Chyba, Vysledok};

fn chyba(s: &str) -> Chyba {
    Chyba::PoskodeneData(format!("WebP (VP8L): {s}"))
}

/// Podpis bitového toku VP8L.
pub const PODPIS: u8 = 0x2F;

/// Hlavička VP8L.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hlavicka {
    pub sirka: usize,
    pub vyska: usize,
    /// kodér hlási, že priehľadnosť sa používa (len nápoveda)
    pub alfa: bool,
}

/// Prečíta hlavičku VP8L (5 bajtov).
pub fn hlavicka(data: &[u8]) -> Vysledok<Hlavicka> {
    if data.len() < 5 || data[0] != PODPIS {
        return Err(chyba("chýba podpis 0x2F"));
    }
    let b = u32::from_le_bytes([data[1], data[2], data[3], data[4]]);
    if b >> 29 != 0 {
        return Err(chyba("neznáma verzia"));
    }
    Ok(Hlavicka {
        sirka: (b & 0x3FFF) as usize + 1,
        vyska: ((b >> 14) & 0x3FFF) as usize + 1,
        alfa: (b >> 28) & 1 == 1,
    })
}

/// Dekóduje VP8L na body ARGB v poradí riadkov (`0xAARRGGBB`).
pub fn dekoduj(data: &[u8], limity: &Limity) -> Vysledok<(Hlavicka, Vec<u32>)> {
    let h = hlavicka(data)?;
    let body = obraz_s_transformaciami(&data[5..], h.sirka, h.vyska, limity)?;
    Ok((h, body))
}

/// Tok obrazu VP8L bez hlavičky (rozmer je daný zvonka – priehľadnosť `ALPH` stratového WebP).
pub fn obraz_bez_hlavicky(data: &[u8], sirka: usize, vyska: usize, limity: &Limity) -> Vysledok<Vec<u32>> {
    obraz_s_transformaciami(data, sirka, vyska, limity)
}

fn obraz_s_transformaciami(
    data: &[u8],
    sirka_obrazu: usize,
    vyska: usize,
    limity: &Limity,
) -> Vysledok<Vec<u32>> {
    limity.over(sirka_obrazu as u64, vyska as u64, 4)?;
    let mut c = CitacBitov::novy(data);
    let mut sirka = sirka_obrazu;
    let mut transformacie: Vec<Transformacia> = Vec::new();
    let mut pouzite = 0u8;
    while c.bity(1) == 1 {
        let typ = c.bity(2);
        if pouzite & (1 << typ) != 0 {
            return Err(chyba("transformácia použitá dvakrát"));
        }
        pouzite |= 1 << typ;
        let t = match typ {
            0 | 1 => {
                let bity = c.bity(3) + 2;
                let obraz =
                    obraz(&mut c, delenie_nahor(sirka, bity), delenie_nahor(vyska, bity), false, limity)?;
                if typ == 0 {
                    Transformacia::Predikcia { bity, sirka, obraz }
                } else {
                    Transformacia::Farba { bity, sirka, obraz }
                }
            }
            2 => Transformacia::OdcitanieZelenej,
            _ => {
                let n = c.bity(8) as usize + 1;
                let mut tabulka = obraz(&mut c, n, 1, false, limity)?;
                // tabuľka je kódovaná rozdielmi: každá farba je súčtom s predošlou (po zložkách)
                for i in 1..n {
                    tabulka[i] = scitaj(tabulka[i], tabulka[i - 1]);
                }
                let bity = match n {
                    0..=2 => 3,
                    3..=4 => 2,
                    5..=16 => 1,
                    _ => 0,
                };
                let t = Transformacia::Paleta { bity, sirka, tabulka };
                sirka = delenie_nahor(sirka, bity);
                t
            }
        };
        transformacie.push(t);
    }
    let mut body = obraz(&mut c, sirka, vyska, true, limity)?;
    c.over().map_err(|_| chyba("údaje sú neúplné"))?;
    for t in transformacie.iter().rev() {
        match t {
            Transformacia::Predikcia { bity, sirka, obraz } => {
                predikcia(&mut body, *sirka, vyska, *bity, obraz)
            }
            Transformacia::Farba { bity, sirka, obraz } => farebna(&mut body, *sirka, *bity, obraz),
            Transformacia::OdcitanieZelenej => {
                for p in &mut body {
                    let g = (*p >> 8) & 0xFF;
                    *p = scitaj(*p, g << 16 | g);
                }
            }
            Transformacia::Paleta { bity, sirka, tabulka } => {
                body = paleta(&body, *sirka, vyska, *bity, tabulka)
            }
        }
    }
    Ok(body)
}

/// Transformácia s údajmi; `sirka` je šírka obrazu, na ktorý sa použije (pred zúžením paletou).
enum Transformacia {
    Predikcia { bity: u32, sirka: usize, obraz: Vec<u32> },
    Farba { bity: u32, sirka: usize, obraz: Vec<u32> },
    OdcitanieZelenej,
    Paleta { bity: u32, sirka: usize, tabulka: Vec<u32> },
}

fn delenie_nahor(n: usize, bity: u32) -> usize {
    (n + (1 << bity) - 1) >> bity
}

/// Súčet po zložkách ARGB (každá modulo 256).
#[inline]
fn scitaj(a: u32, b: u32) -> u32 {
    let ag = (a & 0xFF00_FF00).wrapping_add(b & 0xFF00_FF00) & 0xFF00_FF00;
    let rb = (a & 0x00FF_00FF).wrapping_add(b & 0x00FF_00FF) & 0x00FF_00FF;
    ag | rb
}

/// Prečíta `n` bitov (aj nad 16).
#[inline]
fn bity(c: &mut CitacBitov, n: u32) -> u32 {
    if n <= 16 {
        c.bity(n)
    } else {
        let nizke = c.bity(16);
        nizke | c.bity(n - 16) << 16
    }
}

// ----------------------------------------------------------------------------------- Huffmanove kódy

/// Huffmanov kód: jediný znak (0 bitov), tabuľka, alebo prázdny (chyba, ak sa ho dekodér pokúsi použiť).
enum Kod {
    Jeden(u32),
    Tabulka(Dekoder),
    Prazdny,
}

impl Kod {
    #[inline]
    fn znak(&self, c: &mut CitacBitov) -> Vysledok<u32> {
        match self {
            Kod::Jeden(z) => Ok(*z),
            Kod::Tabulka(d) => d.znak(c).map_err(|_| chyba("neplatný Huffmanov kód")),
            Kod::Prazdny => Err(chyba("prázdny Huffmanov kód")),
        }
    }

    fn z_dlzok(dlzky: &[u8]) -> Vysledok<Kod> {
        let mut pouzite = dlzky.iter().enumerate().filter(|(_, l)| **l > 0);
        match (pouzite.next(), pouzite.next()) {
            (None, _) => Ok(Kod::Prazdny),
            (Some((z, _)), None) => Ok(Kod::Jeden(z as u32)),
            _ => Dekoder::novy(dlzky)
                .map(Kod::Tabulka)
                .map_err(|_| chyba("neúplný alebo prečerpaný Huffmanov kód")),
        }
    }
}

/// Poradie dĺžok kódu dĺžok (RFC 9649, 3.7.2.1.2).
const PORADIE_DLZOK: [usize; 19] = [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Prečíta dĺžky jedného Huffmanovho kódu s abecedou `abeceda`.
fn dlzky_kodu(c: &mut CitacBitov, abeceda: usize) -> Vysledok<Vec<u8>> {
    let mut dlzky = vec![0u8; abeceda];
    if c.bity(1) == 1 {
        // jednoduchý kód: jeden alebo dva znaky
        let pocet = c.bity(1) + 1;
        let prvy = if c.bity(1) == 1 { c.bity(8) } else { c.bity(1) } as usize;
        if prvy >= abeceda {
            return Err(chyba("znak jednoduchého kódu mimo abecedy"));
        }
        dlzky[prvy] = 1;
        if pocet == 2 {
            let druhy = c.bity(8) as usize;
            if druhy >= abeceda {
                return Err(chyba("znak jednoduchého kódu mimo abecedy"));
            }
            dlzky[druhy] = 1;
        }
        return Ok(dlzky);
    }
    let pocet = c.bity(4) as usize + 4;
    let mut dlzky_dlzok = [0u8; 19];
    for &i in &PORADIE_DLZOK[..pocet] {
        dlzky_dlzok[i] = c.bity(3) as u8;
    }
    let kod_dlzok = Kod::z_dlzok(&dlzky_dlzok)?;
    let mut zostava = if c.bity(1) == 0 {
        abeceda
    } else {
        let n = 2 + 2 * c.bity(3);
        let m = 2 + bity(c, n) as usize;
        if m > abeceda {
            return Err(chyba("počet dĺžok nad abecedu"));
        }
        m
    };
    let (mut z, mut predosla) = (0usize, 8u8);
    while z < abeceda && zostava > 0 {
        zostava -= 1;
        let l = kod_dlzok.znak(c)? as u8;
        if l < 16 {
            dlzky[z] = l;
            z += 1;
            if l != 0 {
                predosla = l;
            }
        } else {
            let (extra, posun) = match l {
                16 => (2, 3),
                17 => (3, 3),
                _ => (7, 11),
            };
            let opakuj = c.bity(extra) as usize + posun;
            if z + opakuj > abeceda {
                return Err(chyba("opakovanie dĺžky za koniec abecedy"));
            }
            let v = if l == 16 { predosla } else { 0 };
            dlzky[z..z + opakuj].fill(v);
            z += opakuj;
        }
    }
    Ok(dlzky)
}

/// Skupina piatich kódov: zelená + dĺžky + vyrovnávacia pamäť, červená, modrá, priehľadnosť, vzdialenosť.
struct Skupina {
    kody: [Kod; 5],
}

fn citaj_skupinu(c: &mut CitacBitov, velkost_pamate: usize, zostav: bool) -> Vysledok<Option<Skupina>> {
    let abecedy = [256 + 24 + velkost_pamate, 256, 256, 256, 40];
    let mut kody: Vec<Kod> = Vec::with_capacity(5);
    for a in abecedy {
        let d = dlzky_kodu(c, a)?;
        if zostav {
            kody.push(Kod::z_dlzok(&d)?);
        }
    }
    c.over().map_err(|_| chyba("údaje sú neúplné"))?;
    if !zostav {
        return Ok(None);
    }
    let kody: [Kod; 5] = kody.try_into().map_err(|_| chyba("skupina kódov"))?;
    Ok(Some(Skupina { kody }))
}

// ----------------------------------------------------------------------------------- entropický obraz

/// Hodnota dĺžky alebo vzdialenosti z predponového kódu (RFC 9649, 3.6.2.1).
#[inline]
fn z_predpony(c: &mut CitacBitov, kod: u32) -> usize {
    if kod < 4 {
        return kod as usize + 1;
    }
    let extra = (kod - 2) >> 1;
    let posun = (2 + (kod & 1)) << extra;
    (posun + bity(c, extra) + 1) as usize
}

/// Krátke vzdialenosti v rovine (stĺpce doľava, riadky nahor) pre kódy 1–120 (RFC 9649, 3.6.2.2).
#[rustfmt::skip]
const ROVINA: [(i8, i8); 120] = [
    (0, 1), (1, 0), (1, 1), (-1, 1), (0, 2), (2, 0), (1, 2), (-1, 2),
    (2, 1), (-2, 1), (2, 2), (-2, 2), (0, 3), (3, 0), (1, 3), (-1, 3),
    (3, 1), (-3, 1), (2, 3), (-2, 3), (3, 2), (-3, 2), (0, 4), (4, 0),
    (1, 4), (-1, 4), (4, 1), (-4, 1), (3, 3), (-3, 3), (2, 4), (-2, 4),
    (4, 2), (-4, 2), (0, 5), (3, 4), (-3, 4), (4, 3), (-4, 3), (5, 0),
    (1, 5), (-1, 5), (5, 1), (-5, 1), (2, 5), (-2, 5), (5, 2), (-5, 2),
    (4, 4), (-4, 4), (3, 5), (-3, 5), (5, 3), (-5, 3), (0, 6), (6, 0),
    (1, 6), (-1, 6), (6, 1), (-6, 1), (2, 6), (-2, 6), (6, 2), (-6, 2),
    (4, 5), (-4, 5), (5, 4), (-5, 4), (3, 6), (-3, 6), (6, 3), (-6, 3),
    (0, 7), (7, 0), (1, 7), (-1, 7), (5, 5), (-5, 5), (7, 1), (-7, 1),
    (4, 6), (-4, 6), (6, 4), (-6, 4), (2, 7), (-2, 7), (7, 2), (-7, 2),
    (3, 7), (-3, 7), (7, 3), (-7, 3), (5, 6), (-5, 6), (6, 5), (-6, 5),
    (8, 0), (4, 7), (-4, 7), (7, 4), (-7, 4), (8, 1), (8, 2), (6, 6),
    (-6, 6), (8, 3), (5, 7), (-5, 7), (7, 5), (-7, 5), (8, 4), (6, 7),
    (-6, 7), (7, 6), (-7, 6), (8, 5), (7, 7), (-7, 7), (8, 6), (8, 7),
];

#[inline]
fn vzdialenost(kod: usize, sirka: usize) -> usize {
    if kod > 120 {
        kod - 120
    } else {
        let (dx, dy) = ROVINA[kod - 1];
        let d = dx as isize + dy as isize * sirka as isize;
        d.max(1) as usize
    }
}

/// Dekóduje entropicky kódovaný obraz `w × h`; `hlavny` = hlavný obraz (môže mať skupiny kódov podľa blokov).
fn obraz(c: &mut CitacBitov, w: usize, h: usize, hlavny: bool, limity: &Limity) -> Vysledok<Vec<u32>> {
    limity.over(w as u64, h as u64, 4)?;
    let bity_pamate = if c.bity(1) == 1 {
        let b = c.bity(4);
        if !(1..=11).contains(&b) {
            return Err(chyba("neplatná veľkosť vyrovnávacej pamäte farieb"));
        }
        b
    } else {
        0
    };
    let velkost_pamate = if bity_pamate > 0 { 1usize << bity_pamate } else { 0 };
    // skupiny kódov podľa blokov: obraz entropie, zelená zložka × 256 + červená = číslo skupiny
    let (bity_meta, sirka_meta, meta) = if hlavny && c.bity(1) == 1 {
        let b = c.bity(3) + 2;
        let (mw, mh) = (delenie_nahor(w, b), delenie_nahor(h, b));
        let e = obraz(c, mw, mh, false, limity)?;
        (b, mw, e.into_iter().map(|p| (p >> 8) & 0xFFFF).collect::<Vec<u32>>())
    } else {
        (0, 1, Vec::new())
    };
    let pocet_skupin = meta.iter().max().map_or(1, |&m| m as usize + 1);
    // tabuľky sa zostavia len pre skupiny, ktoré niektorý blok naozaj používa (ostatné sa len prečítajú)
    let mut pouzite = vec![meta.is_empty(); pocet_skupin];
    for &m in &meta {
        pouzite[m as usize] = true;
    }
    let mut mapa = vec![0usize; pocet_skupin];
    let mut skupiny: Vec<Skupina> = Vec::new();
    for (i, &p) in pouzite.iter().enumerate() {
        if let Some(s) = citaj_skupinu(c, velkost_pamate, p)? {
            mapa[i] = skupiny.len();
            skupiny.push(s);
        }
    }
    let meta: Vec<usize> = meta.into_iter().map(|m| mapa[m as usize]).collect();
    let n = w * h;
    let mut body = vec![0u32; n];
    let mut pamat = vec![0u32; velkost_pamate];
    let posun_pamate = 32 - bity_pamate;
    let (mut i, mut x, mut y, mut vlozene) = (0usize, 0usize, 0usize, 0usize);
    while i < n {
        let s = if meta.is_empty() {
            &skupiny[0]
        } else {
            &skupiny[meta[(y >> bity_meta) * sirka_meta + (x >> bity_meta)]]
        };
        let z = s.kody[0].znak(c)?;
        let dlzka = if z < 256 {
            let r = s.kody[1].znak(c)?;
            let b = s.kody[2].znak(c)?;
            let a = s.kody[3].znak(c)?;
            body[i] = a << 24 | r << 16 | z << 8 | b;
            1
        } else if z < 256 + 24 {
            let dlzka = z_predpony(c, z - 256);
            let kod = s.kody[4].znak(c)?;
            let d = vzdialenost(z_predpony(c, kod), w);
            if d > i || dlzka > n - i {
                return Err(chyba("spätný odkaz mimo obrazu"));
            }
            for k in i..i + dlzka {
                body[k] = body[k - d];
            }
            dlzka
        } else {
            let k = (z - 280) as usize;
            if k >= velkost_pamate {
                return Err(chyba("index vyrovnávacej pamäte farieb mimo"));
            }
            // pamäť musí obsahovať všetky doterajšie body
            while vlozene < i {
                let p = body[vlozene];
                pamat[(0x1E35_A7BDu32.wrapping_mul(p) >> posun_pamate) as usize] = p;
                vlozene += 1;
            }
            body[i] = pamat[k];
            1
        };
        i += dlzka;
        x += dlzka;
        while x >= w {
            x -= w;
            y += 1;
        }
        if velkost_pamate > 0 {
            while vlozene < i {
                let p = body[vlozene];
                pamat[(0x1E35_A7BDu32.wrapping_mul(p) >> posun_pamate) as usize] = p;
                vlozene += 1;
            }
        }
    }
    Ok(body)
}

// ----------------------------------------------------------------------------------- transformácie

/// Priemer dvoch bodov po zložkách (zaokrúhlený nadol).
#[inline]
fn priemer(a: u32, b: u32) -> u32 {
    (((a ^ b) & 0xFEFE_FEFE) >> 1) + (a & b)
}

#[inline]
fn zlozky(p: u32) -> [i32; 4] {
    [(p >> 24) as i32, ((p >> 16) & 0xFF) as i32, ((p >> 8) & 0xFF) as i32, (p & 0xFF) as i32]
}

#[inline]
fn zloz(z: [i32; 4]) -> u32 {
    (z[0].clamp(0, 255) as u32) << 24
        | (z[1].clamp(0, 255) as u32) << 16
        | (z[2].clamp(0, 255) as u32) << 8
        | z[3].clamp(0, 255) as u32
}

/// Ľavý alebo horný bod podľa toho, ktorý je bližšie odhadu L + T − TL (súčet rozdielov zložiek).
#[inline]
fn vyber(l: u32, t: u32, tl: u32) -> u32 {
    let (zl, zt, ztl) = (zlozky(l), zlozky(t), zlozky(tl));
    let k_lavemu: i32 = (0..4).map(|i| (zt[i] - ztl[i]).abs()).sum();
    let k_hornemu: i32 = (0..4).map(|i| (zl[i] - ztl[i]).abs()).sum();
    if k_lavemu < k_hornemu { l } else { t }
}

#[inline]
fn plny_rozdiel(a: u32, b: u32, c: u32) -> u32 {
    let (za, zb, zc) = (zlozky(a), zlozky(b), zlozky(c));
    zloz([0, 1, 2, 3].map(|i| za[i] + zb[i] - zc[i]))
}

#[inline]
fn polovicny_rozdiel(a: u32, b: u32) -> u32 {
    let (za, zb) = (zlozky(a), zlozky(b));
    zloz([0, 1, 2, 3].map(|i| za[i] + (za[i] - zb[i]) / 2))
}

/// Spätná predikcia: ku každému bodu sa pripočíta odhad zo susedov podľa režimu bloku (RFC 9649, 4.1).
fn predikcia(body: &mut [u32], w: usize, h: usize, bity: u32, rezimy: &[u32]) {
    if w == 0 || h == 0 {
        return;
    }
    let bw = delenie_nahor(w, bity);
    body[0] = scitaj(body[0], 0xFF00_0000);
    for x in 1..w {
        body[x] = scitaj(body[x], body[x - 1]);
    }
    for y in 1..h {
        let r = y * w;
        body[r] = scitaj(body[r], body[r - w]);
        let riadok_rezimov = &rezimy[(y >> bity) * bw..];
        for x in 1..w {
            let i = r + x;
            let (l, t, tl) = (body[i - 1], body[i - w], body[i - w - 1]);
            // pravý horný bod posledného stĺpca je prvý bod tohto riadku (súvislá pamäť)
            let tr = body[i - w + 1];
            let odhad = match (riadok_rezimov[x >> bity] >> 8) & 0xF {
                1 => l,
                2 => t,
                3 => tr,
                4 => tl,
                5 => priemer(priemer(l, tr), t),
                6 => priemer(l, tl),
                7 => priemer(l, t),
                8 => priemer(tl, t),
                9 => priemer(t, tr),
                10 => priemer(priemer(l, tl), priemer(t, tr)),
                11 => vyber(l, t, tl),
                12 => plny_rozdiel(l, t, tl),
                13 => polovicny_rozdiel(priemer(l, t), tl),
                _ => 0xFF00_0000,
            };
            body[i] = scitaj(body[i], odhad);
        }
    }
}

#[inline]
fn delta(t: u32, c: u32) -> i32 {
    ((t as u8 as i8) as i32 * (c as u8 as i8) as i32) >> 5
}

/// Spätná farebná transformácia (RFC 9649, 4.2): červená z zelenej, modrá zo zelenej a z novej červenej.
fn farebna(body: &mut [u32], w: usize, bity: u32, prvky: &[u32]) {
    if w == 0 {
        return;
    }
    let bw = delenie_nahor(w, bity);
    for (y, riadok) in body.chunks_mut(w).enumerate() {
        let r_prvkov = &prvky[(y >> bity) * bw..];
        for (x, p) in riadok.iter_mut().enumerate() {
            let e = r_prvkov[x >> bity];
            let (zelena_na_cervenu, zelena_na_modru, cervena_na_modru) =
                (e & 0xFF, (e >> 8) & 0xFF, (e >> 16) & 0xFF);
            let g = (*p >> 8) & 0xFF;
            let cervena = (((*p >> 16) & 0xFF) as i32 + delta(zelena_na_cervenu, g)) & 0xFF;
            let modra =
                ((*p & 0xFF) as i32 + delta(zelena_na_modru, g) + delta(cervena_na_modru, cervena as u32))
                    & 0xFF;
            *p = (*p & 0xFF00_FF00) | (cervena as u32) << 16 | modra as u32;
        }
    }
}

/// Spätná paleta (color indexing, RFC 9649, 4.4): indexy v zelenej zložke (pri malej palete viac v jednom bode).
fn paleta(body: &[u32], w: usize, h: usize, bity: u32, tabulka: &[u32]) -> Vec<u32> {
    let pw = delenie_nahor(w, bity);
    let mut von = vec![0u32; w * h];
    let na_bod = 8 >> bity;
    let maska = (1u32 << na_bod) - 1;
    let v_bode = (1usize << bity) - 1;
    for y in 0..h {
        let zdroj = &body[y * pw..(y + 1) * pw];
        for x in 0..w {
            let g = (zdroj[x >> bity] >> 8) & 0xFF;
            let index = (g >> ((x & v_bode) as u32 * na_bod)) & maska;
            von[y * w + x] = tabulka.get(index as usize).copied().unwrap_or(0);
        }
    }
    von
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn priemer_a_sucet_po_zlozkach() {
        assert_eq!(scitaj(0xFF01_80FF, 0x0102_8001), 0x0003_0000);
        assert_eq!(priemer(0xFF00_FF00, 0x0102_0304), 0x8001_8102);
    }

    #[test]
    fn predpony_a_vzdialenosti() {
        let data = [0u8; 8];
        let mut c = CitacBitov::novy(&data);
        assert_eq!((0..4).map(|k| z_predpony(&mut c, k)).collect::<Vec<_>>(), vec![1, 2, 3, 4]);
        // kód 4: 1 extra bit, posun 2 → 5 + bit
        assert_eq!(z_predpony(&mut c, 4), 5);
        assert_eq!(vzdialenost(1, 100), 100, "(0, 1) = bod nad");
        assert_eq!(vzdialenost(2, 100), 1, "(1, 0) = bod vľavo");
        assert_eq!(vzdialenost(4, 100), 99, "(−1, 1) = vpravo hore");
        assert_eq!(vzdialenost(4, 1), 1, "vzdialenosť aspoň 1");
        assert_eq!(vzdialenost(121, 100), 1);
    }

    #[test]
    fn hlavicka_rozmery_a_poskodenie() {
        // šírka 3, výška 2, alfa
        let b: u32 = 2 | 1 << 14 | 1 << 28;
        let mut d = vec![PODPIS];
        d.extend(b.to_le_bytes());
        assert_eq!(hlavicka(&d).unwrap(), Hlavicka { sirka: 3, vyska: 2, alfa: true });
        assert!(hlavicka(&d[..4]).is_err());
        d[4] |= 0x20;
        assert!(hlavicka(&d).is_err(), "verzia 1");
        // len hlavička bez obrazu – neúplné údaje, nie pád
        d[4] &= !0x20;
        assert!(dekoduj(&d, &Limity::default()).is_err());
    }
}
