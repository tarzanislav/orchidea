//! **Kód QR** – vlastný kodér podľa ISO/IEC 18004 (QR Code 2005/2015): bajtový režim, verzie 1–40, úrovne opravy
//! chýb L, M, Q, H, Reed–Solomon nad GF(2⁸) (primitívny mnohočlen x⁸ + x⁴ + x³ + x² + 1), prekladanie blokov,
//! osem masiek a výber masky podľa penalizačných pravidiel normy (§7.8.3), formátová informácia BCH(15,5)
//! a informácia o verzii BCH(18,6).
//!
//! Použitie: obrazovka prepojenia služby na TV (S3-7) – adresa a kód sa dajú načítať telefónom. Kodér nekreslí;
//! vráti maticu modulov ([`KodQr`]), okraj 4 moduly a mierku dorieši vykresľovač.
//!
//! Nezávislý rozhodca (len skúška, nie závislosť): `nastroje/qr_rozhodca.py` porovná maticu s libqrencode
//! (rovnaká verzia, úroveň a maska) a obraz dekóduje libzbar.

use orchidea_jadro::{Chyba, Vysledok};

/// Úroveň opravy chýb (koľko poškodených modulov kód znesie – približne 7 / 15 / 25 / 30 %).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Uroven {
    L,
    M,
    Q,
    H,
}

impl Uroven {
    fn index(self) -> usize {
        match self {
            Uroven::L => 0,
            Uroven::M => 1,
            Uroven::Q => 2,
            Uroven::H => 3,
        }
    }

    /// Dvojica bitov vo formátovej informácii (tabuľka 12 normy).
    fn bity(self) -> u32 {
        match self {
            Uroven::L => 0b01,
            Uroven::M => 0b00,
            Uroven::Q => 0b11,
            Uroven::H => 0b10,
        }
    }
}

/// Kódové slová opravy chýb v jednom bloku podľa verzie (index 1–40) a úrovne (tabuľka 9 normy).
#[rustfmt::skip]
const KOREKCNYCH_V_BLOKU: [[u8; 41]; 4] = [
    [0, 7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    [0, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28],
    [0, 13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    [0, 17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
];

/// Počet blokov opravy chýb podľa verzie a úrovne (tabuľka 9 normy).
#[rustfmt::skip]
const BLOKOV: [[u8; 41]; 4] = [
    [0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25],
    [0, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49],
    [0, 1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29, 34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68],
    [0, 1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81],
];

/// Matica modulov kódu QR (bez tichej zóny).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KodQr {
    pub verzia: u8,
    pub uroven: Uroven,
    pub maska: u8,
    /// strana štvorca v moduloch (17 + 4 · verzia)
    pub strana: usize,
    /// moduly po riadkoch zhora; `true` = tmavý
    pub moduly: Vec<bool>,
}

impl KodQr {
    /// Tmavý modul v stĺpci `x`, riadku `y`.
    pub fn tmavy(&self, x: usize, y: usize) -> bool {
        self.moduly[y * self.strana + x]
    }
}

/// Počet modulov pre dáta a opravu (bez funkčných vzorov) – odvodené z rozloženia verzie (§6.3).
fn datovych_modulov(v: usize) -> usize {
    let n = 4 * v + 17;
    let mut m = n * n;
    m -= 3 * 64; // tri vyhľadávacie vzory s oddeľovačmi 8 × 8
    m -= 2 * (n - 16); // časovacie vzory medzi oddeľovačmi
    m -= 31; // dve kópie formátovej informácie (2 × 15) a tmavý modul
    if v >= 2 {
        let k = v / 7 + 2; // zarovnávacie vzory k × k bez troch v rohoch
        let vzorov = k * k - 3;
        m -= vzorov * 25;
        // vzory na časovacích riadkoch prekrývajú 5 modulov časovacieho vzoru, ktoré už sú odpočítané
        m += (k - 2) * 2 * 5;
    }
    if v >= 7 {
        m -= 36; // dve kópie informácie o verzii 6 × 3
    }
    m
}

/// Kódových slov spolu (dáta + oprava).
fn kodovych_slov(v: usize) -> usize {
    datovych_modulov(v) / 8
}

/// Dátových kódových slov pre verziu a úroveň.
fn datovych_slov(v: usize, u: Uroven) -> usize {
    kodovych_slov(v) - KOREKCNYCH_V_BLOKU[u.index()][v] as usize * BLOKOV[u.index()][v] as usize
}

/// Stredy zarovnávacích vzorov verzie (tabuľka E.1 normy; rozostupy rovnaké okrem prvého, párne).
fn zarovnanie(v: usize) -> Vec<usize> {
    if v < 2 {
        return Vec::new();
    }
    let n = 4 * v + 17;
    let k = v / 7 + 2;
    // rozostup: (posledný − 6) / (k − 1) zaokrúhlený nahor na párne číslo; verzia 32 je výnimka tabuľky
    let krok = if v == 32 { 26 } else { (n - 13).div_ceil(2 * (k - 1)) * 2 };
    let mut p: Vec<usize> = (0..k - 1).map(|i| n - 7 - i * krok).collect();
    p.push(6);
    p.reverse();
    p
}

// ------------------------------------------------------------------------------------------- Reed–Solomon

/// Násobenie v GF(2⁸) s mnohočlenom 0x11D.
fn gf_nasob(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0u8;
    while b != 0 {
        if b & 1 != 0 {
            r ^= a;
        }
        let presah = a & 0x80 != 0;
        a <<= 1;
        if presah {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    r
}

/// Generujúci mnohočlen stupňa `d` (korene α⁰ … α^(d−1)); koeficienty od najvyššieho bez vedúcej 1.
fn generator(d: usize) -> Vec<u8> {
    let mut g = vec![0u8; d];
    g[d - 1] = 1;
    let mut koren = 1u8;
    for _ in 0..d {
        // g · (x − koreň)
        for j in 0..d {
            g[j] = gf_nasob(g[j], koren);
            if j + 1 < d {
                g[j] ^= g[j + 1];
            }
        }
        koren = gf_nasob(koren, 2);
    }
    g
}

/// Zvyšok delenia dát generujúcim mnohočlenom = kódové slová opravy.
fn zvysok(data: &[u8], g: &[u8]) -> Vec<u8> {
    let mut r = vec![0u8; g.len()];
    for &b in data {
        let f = b ^ r[0];
        r.rotate_left(1);
        let n = r.len();
        r[n - 1] = 0;
        for (x, &y) in r.iter_mut().zip(g) {
            *x ^= gf_nasob(y, f);
        }
    }
    r
}

// --------------------------------------------------------------------------------------------- kódovanie

/// Bity dát v bajtovom režime: indikátor 0100, počet, bajty, ukončenie a doplnenie (§7.4).
fn bity_dat(data: &[u8], v: usize, kapacita: usize) -> Vec<u8> {
    let mut bity: Vec<bool> = Vec::new();
    let pridaj = |hodnota: u32, n: usize, bity: &mut Vec<bool>| {
        for i in (0..n).rev() {
            bity.push((hodnota >> i) & 1 != 0);
        }
    };
    pridaj(0b0100, 4, &mut bity);
    pridaj(data.len() as u32, if v <= 9 { 8 } else { 16 }, &mut bity);
    for &b in data {
        pridaj(b as u32, 8, &mut bity);
    }
    let kapacita_bitov = kapacita * 8;
    let koniec = (kapacita_bitov - bity.len()).min(4);
    pridaj(0, koniec, &mut bity);
    while !bity.len().is_multiple_of(8) {
        bity.push(false);
    }
    let mut slova: Vec<u8> =
        bity.chunks(8).map(|c| c.iter().fold(0u8, |a, &b| (a << 1) | u8::from(b))).collect();
    let mut doplnok = [0xEC, 0x11].into_iter().cycle();
    while slova.len() < kapacita {
        slova.push(doplnok.next().expect("cyklus"));
    }
    slova
}

/// Dáta rozdelené do blokov, oprava každého bloku a prekladanie (§7.6).
fn kodove_slova(data: &[u8], v: usize, u: Uroven) -> Vec<u8> {
    let blokov = BLOKOV[u.index()][v] as usize;
    let oprava = KOREKCNYCH_V_BLOKU[u.index()][v] as usize;
    let spolu = kodovych_slov(v);
    let kratkych = blokov - spolu % blokov;
    let kratky = spolu / blokov; // dĺžka krátkeho bloku vrátane opravy
    let g = generator(oprava);
    let mut bloky: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut i = 0;
    for b in 0..blokov {
        let n = kratky - oprava + usize::from(b >= kratkych);
        let d = data[i..i + n].to_vec();
        i += n;
        let e = zvysok(&d, &g);
        bloky.push((d, e));
    }
    let mut vystup = Vec::with_capacity(spolu);
    let najdlhsie = kratky - oprava + 1;
    for j in 0..najdlhsie {
        for (d, _) in &bloky {
            if let Some(&x) = d.get(j) {
                vystup.push(x);
            }
        }
    }
    for j in 0..oprava {
        for (_, e) in &bloky {
            vystup.push(e[j]);
        }
    }
    vystup
}

/// Matica počas stavby: moduly a ktoré sú funkčné (nemaskujú sa).
struct Matica {
    n: usize,
    tmave: Vec<bool>,
    funkcne: Vec<bool>,
}

impl Matica {
    fn nastav(&mut self, x: usize, y: usize, tmavy: bool) {
        self.tmave[y * self.n + x] = tmavy;
        self.funkcne[y * self.n + x] = true;
    }

    fn vyhladavaci(&mut self, cx: isize, cy: isize) {
        for dy in -4..=4isize {
            for dx in -4..=4isize {
                let (x, y) = (cx + dx, cy + dy);
                if x < 0 || y < 0 || x >= self.n as isize || y >= self.n as isize {
                    continue;
                }
                let d = dx.abs().max(dy.abs());
                self.nastav(x as usize, y as usize, d != 2 && d != 4);
            }
        }
    }

    fn zarovnavaci(&mut self, cx: usize, cy: usize) {
        for dy in -2..=2isize {
            for dx in -2..=2isize {
                let d = dx.abs().max(dy.abs());
                self.nastav((cx as isize + dx) as usize, (cy as isize + dy) as usize, d != 1);
            }
        }
    }

    /// Formátová informácia: úroveň a maska, BCH(15,5) s mnohočlenom 0x537, XOR 0x5412 (§7.9).
    fn format(&mut self, u: Uroven, maska: u8) {
        let d = (u.bity() << 3) | maska as u32;
        let mut r = d;
        for _ in 0..10 {
            r = (r << 1) ^ ((r >> 9) * 0x537);
        }
        let bity = ((d << 10) | r) ^ 0x5412;
        let bit = |i: usize| (bity >> i) & 1 != 0;
        let n = self.n;
        // pri ľavom hornom vzore
        for i in 0..=5 {
            self.nastav(8, i, bit(i));
        }
        self.nastav(8, 7, bit(6));
        self.nastav(8, 8, bit(7));
        self.nastav(7, 8, bit(8));
        for i in 9..15 {
            self.nastav(14 - i, 8, bit(i));
        }
        // kópia pri pravom hornom a ľavom dolnom vzore
        for i in 0..8 {
            self.nastav(n - 1 - i, 8, bit(i));
        }
        for i in 8..15 {
            self.nastav(8, n - 15 + i, bit(i));
        }
        self.nastav(8, n - 8, true); // tmavý modul
    }

    /// Informácia o verzii (od verzie 7): BCH(18,6) s mnohočlenom 0x1F25 (§7.10).
    fn verzia(&mut self, v: usize) {
        if v < 7 {
            return;
        }
        let mut r = v as u32;
        for _ in 0..12 {
            r = (r << 1) ^ ((r >> 11) * 0x1F25);
        }
        let bity = ((v as u32) << 12) | r;
        for i in 0..18 {
            let t = (bity >> i) & 1 != 0;
            let (a, b) = (self.n - 11 + i % 3, i / 3);
            self.nastav(a, b, t);
            self.nastav(b, a, t);
        }
    }

    /// Funkčné vzory verzie (bez formátu – ten sa zapíše po výbere masky, miesto sa ale vyhradí).
    fn nova(v: usize) -> Matica {
        let n = 4 * v + 17;
        let mut m = Matica { n, tmave: vec![false; n * n], funkcne: vec![false; n * n] };
        for i in 0..n {
            m.nastav(6, i, i % 2 == 0);
            m.nastav(i, 6, i % 2 == 0);
        }
        m.vyhladavaci(3, 3);
        m.vyhladavaci(n as isize - 4, 3);
        m.vyhladavaci(3, n as isize - 4);
        let z = zarovnanie(v);
        for (i, &x) in z.iter().enumerate() {
            for (j, &y) in z.iter().enumerate() {
                let roh = (i == 0 && j == 0) || (i == 0 && j == z.len() - 1) || (i == z.len() - 1 && j == 0);
                if !roh {
                    m.zarovnavaci(x, y);
                }
            }
        }
        m.format(Uroven::L, 0); // vyhradí miesto
        m.verzia(v);
        m
    }

    /// Dátové bity cikcakom od pravého dolného rohu, stĺpce po dvoch, bez stĺpca 6 (§7.7.3).
    fn data(&mut self, slova: &[u8]) {
        let n = self.n;
        let mut i = 0usize;
        let mut vpravo = n as isize - 1;
        while vpravo >= 1 {
            if vpravo == 6 {
                vpravo = 5;
            }
            for k in 0..n {
                for j in 0..2 {
                    let x = (vpravo - j) as usize;
                    let hore = ((vpravo + 1) & 2) == 0;
                    let y = if hore { n - 1 - k } else { k };
                    if !self.funkcne[y * n + x] && i < slova.len() * 8 {
                        self.tmave[y * n + x] = (slova[i >> 3] >> (7 - (i & 7))) & 1 != 0;
                        i += 1;
                    }
                }
            }
            vpravo -= 2;
        }
    }

    fn maskuj(&mut self, maska: u8) {
        let n = self.n;
        for y in 0..n {
            for x in 0..n {
                if self.funkcne[y * n + x] {
                    continue;
                }
                let prevrat = match maska {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => x * y % 2 + x * y % 3 == 0,
                    6 => (x * y % 2 + x * y % 3) % 2 == 0,
                    _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                };
                self.tmave[y * n + x] ^= prevrat;
            }
        }
    }

    /// Penalizácia podľa §7.8.3: N1 rady ≥ 5, N2 bloky 2 × 2, N3 vzor 1:1:3:1:1 so štyrmi svetlými, N4 podiel tmavých.
    fn penalizacia(&self) -> u32 {
        let n = self.n;
        let t = |x: usize, y: usize| self.tmave[y * n + x];
        let mut p = 0u32;
        // N1 a N3 v riadkoch aj stĺpcoch
        for smer in 0..2 {
            for a in 0..n {
                let modul = |b: usize| if smer == 0 { t(b, a) } else { t(a, b) };
                let mut rad = 1;
                for b in 1..n {
                    if modul(b) == modul(b - 1) {
                        rad += 1;
                    } else {
                        if rad >= 5 {
                            p += 3 + (rad - 5) as u32;
                        }
                        rad = 1;
                    }
                }
                if rad >= 5 {
                    p += 3 + (rad - 5) as u32;
                }
                // 1:1:3:1:1 (tmavý–svetlý–3 tmavé–svetlý–tmavý) so štyrmi svetlými pred alebo za ním
                const VZOR: [bool; 7] = [true, false, true, true, true, false, true];
                for b in 0..n.saturating_sub(6) {
                    if (0..7).all(|i| modul(b + i) == VZOR[i]) {
                        let pred = b >= 4 && (b - 4..b).all(|i| !modul(i));
                        let za = b + 11 <= n && (b + 7..b + 11).all(|i| !modul(i));
                        // okraj kódu je tichá zóna (svetlá)
                        let pred = pred || (b < 4 && (0..b).all(|i| !modul(i)));
                        let za = za || (b + 11 > n && (b + 7..n).all(|i| !modul(i)));
                        if pred || za {
                            p += 40;
                        }
                    }
                }
            }
        }
        // N2
        for y in 0..n - 1 {
            for x in 0..n - 1 {
                let c = t(x, y);
                if c == t(x + 1, y) && c == t(x, y + 1) && c == t(x + 1, y + 1) {
                    p += 3;
                }
            }
        }
        // N4: 10 za každých celých 5 % odchýlky od 50 %
        let tmavych = self.tmave.iter().filter(|&&b| b).count();
        let k = (tmavych * 20).abs_diff(n * n * 10) / (n * n);
        p += 10 * k as u32;
        p
    }
}

/// Zakóduje bajty `data` do najmenšej verzie s úrovňou `u`; `maska` = `None` vyberie masku podľa penalizácie.
pub fn zakoduj_s_maskou(data: &[u8], u: Uroven, maska: Option<u8>) -> Vysledok<KodQr> {
    let v = (1..=40)
        .find(|&v| {
            let hlavicka = 4 + if v <= 9 { 8 } else { 16 };
            hlavicka + 8 * data.len() <= 8 * datovych_slov(v, u) && (v > 9 || data.len() < 256)
        })
        .ok_or_else(|| Chyba::Limit(format!("QR: {} B sa nezmestí ani do verzie 40", data.len())))?;
    let slova = kodove_slova(&bity_dat(data, v, datovych_slov(v, u)), v, u);
    let mut zaklad = Matica::nova(v);
    zaklad.data(&slova);
    let vyskusaj = |m: u8| {
        let mut x = Matica { n: zaklad.n, tmave: zaklad.tmave.clone(), funkcne: zaklad.funkcne.clone() };
        x.maskuj(m);
        x.format(u, m);
        x
    };
    let (maska, matica) = match maska {
        Some(m) => (m & 7, vyskusaj(m & 7)),
        None => (0..8).map(|m| (m, vyskusaj(m))).min_by_key(|(_, x)| x.penalizacia()).expect("osem masiek"),
    };
    Ok(KodQr { verzia: v as u8, uroven: u, maska, strana: matica.n, moduly: matica.tmave })
}

/// Zakóduje bajty `data` (napr. adresu v UTF-8) do najmenšej verzie s úrovňou `u`.
pub fn zakoduj(data: &[u8], u: Uroven) -> Vysledok<KodQr> {
    zakoduj_s_maskou(data, u, None)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn kapacita_podla_normy() {
        // celkové kódové slová (tabuľka 9): verzia 1 = 26, 7 = 196, 14 = 581, 40 = 3706
        assert_eq!([1, 7, 14, 40].map(kodovych_slov), [26, 196, 581, 3706]);
        // dátové slová 1-M = 16, 5-Q = 62, 10-H = 122, 40-L = 2956
        assert_eq!(datovych_slov(1, Uroven::M), 16);
        assert_eq!(datovych_slov(5, Uroven::Q), 62);
        assert_eq!(datovych_slov(10, Uroven::H), 122);
        assert_eq!(datovych_slov(40, Uroven::L), 2956);
    }

    #[test]
    fn zarovnavacie_vzory_podla_tabulky() {
        assert_eq!(zarovnanie(1), Vec::<usize>::new());
        assert_eq!(zarovnanie(2), [6, 18]);
        assert_eq!(zarovnanie(7), [6, 22, 38]);
        assert_eq!(zarovnanie(15), [6, 26, 48, 70]);
        assert_eq!(zarovnanie(32), [6, 34, 60, 86, 112, 138]);
        assert_eq!(zarovnanie(36), [6, 24, 50, 76, 102, 128, 154]);
        assert_eq!(zarovnanie(40), [6, 30, 58, 86, 114, 142, 170]);
    }

    #[test]
    fn reed_solomon_priklad_normy() {
        // príklad z prílohy I normy: „01234567“ 1-M – dátové slová a 10 slov opravy
        let data =
            [0x10, 0x20, 0x0C, 0x56, 0x61, 0x80, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11];
        let e = zvysok(&data, &generator(10));
        assert_eq!(e, [0xA5, 0x24, 0xD4, 0xC1, 0xED, 0x36, 0xC7, 0x87, 0x2C, 0x55]);
    }

    #[test]
    fn format_bch() {
        // M a maska 5: 100000011001110 (tabuľka C.1 normy)
        let mut m = Matica::nova(1);
        m.format(Uroven::M, 5);
        let bit = |x: usize, y: usize| m.tmave[y * m.n + x];
        let mut bity = 0u32;
        for i in 0..=5 {
            bity |= u32::from(bit(8, i)) << i;
        }
        bity |= u32::from(bit(8, 7)) << 6 | u32::from(bit(8, 8)) << 7 | u32::from(bit(7, 8)) << 8;
        for i in 9..15 {
            bity |= u32::from(bit(14 - i, 8)) << i;
        }
        assert_eq!(bity, 0b100000011001110);
    }

    #[test]
    fn velkost_a_verzia() {
        let k = zakoduj(b"https://example.org/activate", Uroven::M).unwrap();
        assert_eq!((k.verzia, k.strana), (3, 29));
        assert!(zakoduj(&vec![b'a'; 2400], Uroven::L).is_ok());
        assert!(zakoduj(&vec![b'a'; 3000], Uroven::L).is_err());
    }
}
