//! Dohoda o kľúči ECDH a podpis ECDSA na krivke **P-384** (secp384r1, skupina 0x0018 v TLS) v konštantnom čase.
//!
//! Podľa **FIPS 186-5** (A.2.1 tvorba páru kľúčov s dodatočnými náhodnými bitmi), **NIST SP 800-186** (3.2.1.4
//! parametre P-384 – reťazce zdieľa modul [`crate::ec`]), **SEC 1 v2** (2.3.3 bod na bajty, 3.2.2.1 kontrola
//! verejného kľúča, 3.3.1 primitívum ECDH), **NIST SP 800-56A rev3** (5.6.2.3.4 čiastočná kontrola verejného kľúča,
//! 5.7.1.2 primitívum ECC CDH), **RFC 8446** (4.2.8.2 tvar kľúča, 7.4.2 spoločné tajomstvo = súradnica x) a **RFC
//! 8422** (5.10 ECDHE v TLS 1.2 – tiež len súradnica x). Podpis: **FIPS 186-5** (6.4.1) a **RFC 6979** (3.2).
//!
//! Postup je rovnaký ako v module [`crate::p256`] (preskúmaný vzor), len prvok telesa má šesť slov:
//!
//! Sčítanie a zdvojenie bodov sú **úplné vzorce** z článku Renes, Costello, Batina: *Complete addition formulas for
//! prime order elliptic curves*, EUROCRYPT 2016 (algoritmus 4 – sčítanie, algoritmus 6 – zdvojenie, pre a = −3)
//! v projektívnych súradniciach (X : Y : Z), x = X/Z, y = Y/Z. Platia pre všetky dvojice bodov krivky prvočíselného
//! rádu vrátane nekonečna, P = Q aj P = −Q – preto netreba žiadne vetvenie podľa bodov.
//!
//! **Konštantný čas**: výpočty s tajným kľúčom nevetvia podľa tajných hodnôt a nečítajú pamäť na tajných
//! indexoch. Prvok telesa má pevných šesť slov po 64 bitoch (Montgomeryho tvar, súčin CIOS), podmienené odčítanie
//! a výber sú cez masku, inverzia je umocnenie na pevný verejný exponent p − 2 (malá Fermatova veta), násobenie bodu
//! má pevné okno 4 bity: vždy 96 okien, 384 zdvojení a 96 sčítaní, bod z tabuľky sa vyberá prechodom celej
//! tabuľky. Maska prechádza cez `black_box`, aby ju prekladač nenahradil skokom (len pomoc – nie záruka).
//!
//! Kontrola cudzieho verejného kľúča (verejné údaje) smie byť v premenlivom čase.

use crate::ec;

/// Počet slov po 64 bitoch v prvku telesa a v skalári (384 bitov).
const L: usize = 6;

/// Prvok telesa 𝔽ₚ: šesť slov po 64 bitoch od najnižšieho, v Montgomeryho tvare a·R mod p (R = 2³⁸⁴), vždy < p.
type Prvok = [u64; L];

// ---- konštanty (NIST SP 800-186 3.2.1.4) ----

/// p = 2³⁸⁴ − 2¹²⁸ − 2⁹⁶ + 2³² − 1
const P: [u64; L] = z_hex(ec::P384.p);
/// rád bázového bodu n (kofaktor 1)
const N: [u64; L] = z_hex(ec::P384.n);
/// −p⁻¹ mod 2⁶⁴ pre redukciu CIOS. Najnižšie slovo p je 2³² − 1 (nie 2⁶⁴ − 1 ako pri P-256), preto to nie je 1:
/// p⁻¹ mod 2⁶⁴ Newtonovou iteráciou x ← x·(2 − p₀·x) (každý krok zdvojnásobí počet správnych bitov: 1 → 64 za
/// 6 krokov), potom opačné číslo. Vyjde 2³² + 1, lebo (2³² − 1)(2³² + 1) = 2⁶⁴ − 1 ≡ −1 (overuje skúška).
const P_INV: u64 = minus_inverzia(P[0]);
/// −n⁻¹ mod 2⁶⁴ (podpis – počítanie modulo rád)
const N_INV: u64 = minus_inverzia(N[0]);
/// R² mod p = 2⁷⁶⁸ mod p (prevod do Montgomeryho tvaru) – 768 zdvojnásobení jednotky
const R2: Prvok = r2(&P);
/// R² mod n
const R2_N: [u64; L] = r2(&N);

const fn minus_inverzia(m0: u64) -> u64 {
    let mut x: u64 = 1;
    let mut i = 0;
    while i < 6 {
        x = x.wrapping_mul(2u64.wrapping_sub(m0.wrapping_mul(x)));
        i += 1;
    }
    x.wrapping_neg()
}

const fn r2(m: &[u64; L]) -> [u64; L] {
    let mut x = [1, 0, 0, 0, 0, 0];
    let mut i = 0;
    while i < 768 {
        x = pricitaj_mod(&x, &x, m);
        i += 1;
    }
    x
}

const JEDNA: Prvok = do_tvaru(&[1, 0, 0, 0, 0, 0]);
const B: Prvok = do_tvaru(&z_hex(ec::P384.b));
const G: Bod = Bod { x: do_tvaru(&z_hex(ec::P384.gx)), y: do_tvaru(&z_hex(ec::P384.gy)), z: JEDNA };
/// neutrálny prvok (bod v nekonečne) v projektívnych súradniciach
const NEKONECNO: Bod = Bod { x: [0; L], y: JEDNA, z: [0; L] };

/// Šestnástkové číslo s 96 číslicami → slová (pri preklade).
const fn z_hex(s: &str) -> [u64; L] {
    let b = s.as_bytes();
    assert!(b.len() == 96, "parameter P-384 má 96 šestnástkových číslic");
    let mut v = [0u64; L];
    let mut i = 0;
    while i < 96 {
        let c = b[i];
        let cislica = match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => panic!("šestnástková číslica"),
        };
        let poradie = 95 - i;
        v[poradie / 16] |= (cislica as u64) << (4 * (poradie % 16));
        i += 1;
    }
    v
}

// ---- teleso 𝔽ₚ ----

/// Maska zo slova 0 alebo 1: 0 → 0, 1 → samé jednotky.
const fn maska(bit: u64) -> u64 {
    std::hint::black_box(0u64.wrapping_sub(bit))
}

/// Samé jednotky, ak x = 0, inak 0 (bez vetvenia: najvyšší bit x | −x je 1 práve pre x ≠ 0).
const fn maska_nula(x: u64) -> u64 {
    maska(((x | x.wrapping_neg()) >> 63) ^ 1)
}

/// Výber maskou: `m` = samé jednotky → `a`, `m` = 0 → `b`.
const fn vyber(m: u64, a: &[u64; L], b: &[u64; L]) -> [u64; L] {
    let mut r = [0u64; L];
    let mut i = 0;
    while i < L {
        r[i] = (a[i] & m) | (b[i] & !m);
        i += 1;
    }
    r
}

/// a + b na 384 bitoch → (súčet mod 2³⁸⁴, prenos 0/1).
const fn scitaj_slova(a: &[u64; L], b: &[u64; L]) -> ([u64; L], u64) {
    let mut r = [0u64; L];
    let mut c = 0u64;
    let mut i = 0;
    while i < L {
        let v = a[i] as u128 + b[i] as u128 + c as u128;
        r[i] = v as u64;
        c = (v >> 64) as u64;
        i += 1;
    }
    (r, c)
}

/// a − b na 384 bitoch → (rozdiel mod 2³⁸⁴, výpožička 0/1).
const fn odcitaj_slova(a: &[u64; L], b: &[u64; L]) -> ([u64; L], u64) {
    let mut r = [0u64; L];
    let mut v = 0u64;
    let mut i = 0;
    while i < L {
        let t = (a[i] as u128).wrapping_sub(b[i] as u128 + v as u128);
        r[i] = t as u64;
        v = ((t >> 64) as u64) & 1;
        i += 1;
    }
    (r, v)
}

/// Hodnota prenos·2³⁸⁴ + x, ktorá je < 2m → hodnota mod m: odčíta m maskou, ak hodnota ≥ m.
const fn zmensi(x: &[u64; L], prenos: u64, m: &[u64; L]) -> [u64; L] {
    let (d, vypozicka) = odcitaj_slova(x, m);
    // rozdiel platí, ak hodnota prekročila 2³⁸⁴ (> m) alebo odčítanie m nepotrebovalo výpožičku
    vyber(maska(prenos | (vypozicka ^ 1)), &d, x)
}

/// (a + b) mod m pre a, b < m
const fn pricitaj_mod(a: &[u64; L], b: &[u64; L], m: &[u64; L]) -> [u64; L] {
    let (s, c) = scitaj_slova(a, b);
    zmensi(&s, c, m)
}

/// (a + b) mod p
const fn pricitaj(a: &Prvok, b: &Prvok) -> Prvok {
    pricitaj_mod(a, b, &P)
}

/// (a − b) mod p – pri výpožičke pripočíta p (maskou).
const fn odcitaj(a: &Prvok, b: &Prvok) -> Prvok {
    let (d, vypozicka) = odcitaj_slova(a, b);
    let m = maska(vypozicka);
    let mut pm = [0u64; L];
    let mut i = 0;
    while i < L {
        pm[i] = P[i] & m;
        i += 1;
    }
    scitaj_slova(&d, &pm).0
}

/// Montgomeryho súčin a·b·R⁻¹ mod p.
const fn nasob(a: &Prvok, b: &Prvok) -> Prvok {
    nasob_mod(a, b, &P, P_INV)
}

/// Montgomeryho súčin a·b·R⁻¹ modulo `modul` (p alebo n) – postup CIOS (Koç, Acar, Kaliski: *Analyzing and comparing
/// Montgomery multiplication algorithms*, IEEE Micro 1996). Násobok redukcie m = t₀·(−p⁻¹) mod 2⁶⁴ (`inv`: [`P_INV`],
/// [`N_INV`]) vynuluje najnižšie slovo t + m·p. Pre a, b < p je medzivýsledok < 2p a jedno podmienené odčítanie stačí.
#[inline(always)]
const fn nasob_mod(a: &[u64; L], b: &[u64; L], modul: &[u64; L], inv: u64) -> [u64; L] {
    let mut t = [0u64; L + 2];
    let mut i = 0;
    while i < L {
        // t += a·bᵢ
        let mut c = 0u64;
        let mut j = 0;
        while j < L {
            let v = t[j] as u128 + (a[j] as u128) * (b[i] as u128) + c as u128;
            t[j] = v as u64;
            c = (v >> 64) as u64;
            j += 1;
        }
        let v = t[L] as u128 + c as u128;
        t[L] = v as u64;
        t[L + 1] = (v >> 64) as u64;
        // t = (t + m·p) / 2⁶⁴, m = t₀·(−p⁻¹) mod 2⁶⁴
        let m = t[0].wrapping_mul(inv) as u128;
        let v = t[0] as u128 + m * (modul[0] as u128);
        let mut c = (v >> 64) as u64;
        let mut j = 1;
        while j < L {
            let v = t[j] as u128 + m * (modul[j] as u128) + c as u128;
            t[j - 1] = v as u64;
            c = (v >> 64) as u64;
            j += 1;
        }
        let v = t[L] as u128 + c as u128;
        t[L - 1] = v as u64;
        t[L] = t[L + 1] + (v >> 64) as u64;
        i += 1;
    }
    zmensi(&[t[0], t[1], t[2], t[3], t[4], t[5]], t[L], modul)
}

/// Bežné číslo (< p) → Montgomeryho tvar.
const fn do_tvaru(a: &[u64; L]) -> Prvok {
    nasob(a, &R2)
}

/// Montgomeryho tvar → bežné číslo (< p).
const fn z_tvaru(a: &Prvok) -> [u64; L] {
    nasob(a, &[1, 0, 0, 0, 0, 0])
}

/// a⁻¹ = a^(p−2) (malá Fermatova veta). Exponent je verejná konštanta – poradie operácií nezávisí od a. Inverzia
/// nuly je nula.
fn inverzia(a: &Prvok) -> Prvok {
    inverzia_mod(a, &JEDNA, &P, P_INV)
}

/// a^(m−2) v Montgomeryho tvare modulo prvočíslo m (p alebo n – verejný exponent); `jedna` = R mod m.
fn inverzia_mod(a: &[u64; L], jedna: &[u64; L], m: &[u64; L], inv: u64) -> [u64; L] {
    // najnižšie slovo p aj n je ≥ 2 – odčítanie bez výpožičky
    let e = [m[0] - 2, m[1], m[2], m[3], m[4], m[5]];
    let mut r = *jedna;
    for i in (0..384).rev() {
        r = nasob_mod(&r, &r, m, inv);
        // vetvenie podľa bitu verejného exponentu, nie podľa a
        if (e[i / 64] >> (i % 64)) & 1 == 1 {
            r = nasob_mod(&r, a, m, inv);
        }
    }
    r
}

/// Samé jednotky, ak a = 0.
fn je_nula(a: &Prvok) -> u64 {
    maska_nula(a.iter().fold(0, |s, &x| s | x))
}

/// 48 bajtov vo veľkom endiane → slová od najnižšieho.
fn slova_z_bajtov(b: &[u8]) -> [u64; L] {
    std::array::from_fn(|i| b[40 - 8 * i..48 - 8 * i].iter().fold(0u64, |s, &x| (s << 8) | x as u64))
}

/// Slová → 48 bajtov vo veľkom endiane (FE2OSP – pevná dĺžka, úvodné nuly ostávajú; RFC 8446 7.4.2).
fn bajty_zo_slov(a: &[u64; L]) -> [u8; 48] {
    let mut v = [0u8; 48];
    for (i, s) in a.iter().enumerate() {
        v[40 - 8 * i..48 - 8 * i].copy_from_slice(&s.to_be_bytes());
    }
    v
}

// ---- body krivky y² = x³ − 3x + b ----

/// Bod v projektívnych súradniciach (X : Y : Z), x = X/Z, y = Y/Z; nekonečno je (0 : 1 : 0).
#[derive(Clone, Copy)]
struct Bod {
    x: Prvok,
    y: Prvok,
    z: Prvok,
}

impl Bod {
    /// Výber maskou: samé jednotky → `a`, 0 → `b`.
    fn vyber(m: u64, a: &Bod, b: &Bod) -> Bod {
        Bod { x: vyber(m, &a.x, &b.x), y: vyber(m, &a.y, &b.y), z: vyber(m, &a.z, &b.z) }
    }
}

/// Úplné sčítanie P + Q (Renes, Costello, Batina 2016, algoritmus 4, a = −3): 12 súčinov, 2 súčiny s b, bez
/// vetvenia; platí aj pre nekonečno a P = ±Q. Čísla v komentároch sú kroky algoritmu.
fn scitaj(p: &Bod, q: &Bod) -> Bod {
    let (s, r, n) = (pricitaj, odcitaj, nasob);
    let t0 = n(&p.x, &q.x); // 1
    let t1 = n(&p.y, &q.y); // 2
    let t2 = n(&p.z, &q.z); // 3
    // 4–8: t3 = X1·Y2 + X2·Y1
    let t3 = r(&n(&s(&p.x, &p.y), &s(&q.x, &q.y)), &s(&t0, &t1));
    // 9–13: t4 = Y1·Z2 + Y2·Z1
    let t4 = r(&n(&s(&p.y, &p.z), &s(&q.y, &q.z)), &s(&t1, &t2));
    // 14–18: Y3 = X1·Z2 + X2·Z1
    let y3 = r(&n(&s(&p.x, &p.z), &s(&q.x, &q.z)), &s(&t0, &t2));
    let z3 = n(&B, &t2); // 19
    let x3 = r(&y3, &z3); // 20
    let x3 = s(&x3, &s(&x3, &x3)); // 21–22
    let z3 = r(&t1, &x3); // 23
    let x3 = s(&t1, &x3); // 24
    let y3 = n(&B, &y3); // 25
    let t2 = s(&t2, &s(&t2, &t2)); // 26–27
    let y3 = r(&r(&y3, &t2), &t0); // 28–29
    let y3 = s(&y3, &s(&y3, &y3)); // 30–31
    let t0 = r(&s(&t0, &s(&t0, &t0)), &t2); // 32–34
    let t1 = n(&t4, &y3); // 35
    let t2 = n(&t0, &y3); // 36
    let y3 = s(&n(&x3, &z3), &t2); // 37–38
    let x3 = r(&n(&t3, &x3), &t1); // 39–40
    let z3 = s(&n(&t4, &z3), &n(&t3, &t0)); // 41–43
    Bod { x: x3, y: y3, z: z3 }
}

/// Úplné zdvojenie 2P (tamže, algoritmus 6, a = −3): 8 súčinov, 3 štvorce, 2 súčiny s b; platí aj pre nekonečno
/// a body rádu 2 (na P-384 žiadne nie sú).
fn zdvoj(p: &Bod) -> Bod {
    let (s, r, n) = (pricitaj, odcitaj, nasob);
    let t0 = n(&p.x, &p.x); // 1
    let t1 = n(&p.y, &p.y); // 2
    let t2 = n(&p.z, &p.z); // 3
    let t3 = n(&p.x, &p.y); // 4
    let t3 = s(&t3, &t3); // 5
    let z3 = n(&p.x, &p.z); // 6
    let z3 = s(&z3, &z3); // 7
    let y3 = r(&n(&B, &t2), &z3); // 8–9
    let y3 = s(&y3, &s(&y3, &y3)); // 10–11
    let x3 = r(&t1, &y3); // 12
    let y3 = s(&t1, &y3); // 13
    let y3 = n(&x3, &y3); // 14
    let x3 = n(&x3, &t3); // 15
    let t2 = s(&t2, &s(&t2, &t2)); // 16–17
    let z3 = r(&r(&n(&B, &z3), &t2), &t0); // 18–20
    let z3 = s(&z3, &s(&z3, &z3)); // 21–22
    let t0 = r(&s(&t0, &s(&t0, &t0)), &t2); // 23–25
    let y3 = s(&y3, &n(&t0, &z3)); // 26–27
    let t0 = n(&p.y, &p.z); // 28
    let t0 = s(&t0, &t0); // 29
    let z3 = n(&t0, &z3); // 30
    let x3 = r(&x3, &z3); // 31
    let z3 = n(&t0, &t1); // 32
    let z3 = s(&z3, &z3); // 33
    let z3 = s(&z3, &z3); // 34
    Bod { x: x3, y: y3, z: z3 }
}

/// Bod z tabuľky na tajnom indexe: prejde všetkých 16 položiek a vyberie maskou (žiadny tajný index do pamäte).
fn z_tabulky(tabulka: &[Bod; 16], index: u8) -> Bod {
    let mut v = NEKONECNO;
    for (j, b) in tabulka.iter().enumerate() {
        v = Bod::vyber(maska_nula(j as u64 ^ index as u64), b, &v);
    }
    v
}

/// k·P pevným oknom 4 bitov: tabuľka 0·P … 15·P, potom 96 okien od najvyšších bitov k (4 zdvojenia a jedno úplné
/// sčítanie s bodom z tabuľky). Počet a poradie operácií aj prístupy do pamäte nezávisia od k.
fn nasobok(k: &[u8; 48], p: &Bod) -> Bod {
    let mut tabulka = [NEKONECNO; 16];
    tabulka[1] = *p;
    for i in 2..16 {
        // verejný index i (nie tajný) – vetvenie nevadí
        tabulka[i] = if i % 2 == 0 { zdvoj(&tabulka[i / 2]) } else { scitaj(&tabulka[i - 1], p) };
    }
    let mut v = NEKONECNO;
    for &bajt in k {
        for okno in [bajt >> 4, bajt & 0x0f] {
            for _ in 0..4 {
                v = zdvoj(&v);
            }
            v = scitaj(&v, &z_tabulky(&tabulka, okno));
        }
    }
    v
}

/// Afinné súradnice v bežnom tvare (x, y) = (X/Z, Y/Z); pre nekonečno (Z = 0) vyjde (0, 0) – inverzia nuly je nula.
fn afinne(b: &Bod) -> ([u64; L], [u64; L]) {
    let zi = inverzia(&b.z);
    (z_tvaru(&nasob(&b.x, &zi)), z_tvaru(&nasob(&b.y, &zi)))
}

/// Cudzí verejný kľúč 04 ‖ X ‖ Y → bod (SEC 1 v2 2.3.4 a 3.2.2.1, SP 800-56A rev3 5.6.2.3.4): presná dĺžka
/// a nekomprimovaný tvar (nekonečno 00 sa tak nedá zapísať), 0 ≤ x, y < p, rovnica krivky. Kofaktor P-384 je 1 –
/// kontrola rádu netreba (RFC 8446 4.2.8.2). Verejné údaje – premenlivý čas nevadí.
fn bod_z_bajtov(b: &[u8]) -> Option<Bod> {
    if b.len() != 97 || b[0] != 4 {
        return None;
    }
    let (x, y) = (slova_z_bajtov(&b[1..49]), slova_z_bajtov(&b[49..97]));
    // x < p práve vtedy, keď odčítanie x − p potrebuje výpožičku
    if odcitaj_slova(&x, &P).1 == 0 || odcitaj_slova(&y, &P).1 == 0 {
        return None;
    }
    let (x, y) = (do_tvaru(&x), do_tvaru(&y));
    let prava = pricitaj(&odcitaj(&nasob(&nasob(&x, &x), &x), &pricitaj(&x, &pricitaj(&x, &x))), &B);
    if nasob(&y, &y) != prava {
        return None;
    }
    Some(Bod { x, y, z: JEDNA })
}

// ---- verejné rozhranie ----

/// Tajný kľúč podľa FIPS 186-5 A.2.1 (dodatočné náhodné bity): c = 56 náhodných bajtov (len(n) + 64 bitov) ako
/// číslo vo veľkom endiane (B.2.1), d = (c mod (n − 1)) + 1 ∈ [1, n − 1]. Zvyšok sa počíta po bitoch s podmieneným
/// odčítaním maskou – v konštantnom čase.
pub fn tajny_kluc(nahoda: &[u8; 56]) -> [u8; 48] {
    // m = n − 1 (n je nepárne – bez výpožičky)
    let m = [N[0] - 1, N[1], N[2], N[3], N[4], N[5]];
    let mut r = [0u64; L];
    for &bajt in nahoda {
        for j in (0..8).rev() {
            // r = 2r + bit < 2m < 2³⁸⁵: najvyšší bit ide do prenosu
            let prenos = r[L - 1] >> 63;
            for i in (1..L).rev() {
                r[i] = (r[i] << 1) | (r[i - 1] >> 63);
            }
            r[0] = (r[0] << 1) | ((bajt >> j) & 1) as u64;
            // r ≥ m → r −= m
            let (d, vypozicka) = odcitaj_slova(&r, &m);
            r = vyber(maska(prenos | (vypozicka ^ 1)), &d, &r);
        }
    }
    // r ≤ n − 2 → d = r + 1 ≤ n − 1 (bez pretečenia)
    bajty_zo_slov(&scitaj_slova(&r, &[1, 0, 0, 0, 0, 0]).0)
}

/// Verejný kľúč Q = d·G ako nekomprimovaný bod 04 ‖ X ‖ Y (SEC 1 v2 2.3.3, RFC 8446 4.2.8.2). Pre d ≡ 0 (mod n),
/// ktoré [`tajny_kluc`] nikdy nevytvorí, vráti samé nuly.
pub fn verejny_kluc(tajny: &[u8; 48]) -> [u8; 97] {
    let q = nasobok(tajny, &G);
    let (x, y) = afinne(&q);
    let mut v = [0u8; 97];
    v[0] = 4 & !(je_nula(&q.z) as u8);
    v[1..49].copy_from_slice(&bajty_zo_slov(&x));
    v[49..].copy_from_slice(&bajty_zo_slov(&y));
    v
}

/// Spoločné tajomstvo ECDH = súradnica x bodu d·Q ako 48 bajtov (RFC 8446 7.4.2, RFC 8422 5.10, SEC 1 v2 3.3.1,
/// SP 800-56A 5.7.1.2). `None`, ak cudzí kľúč nie je platný bod (dĺžka, tvar, súradnica ≥ p, mimo krivky) alebo je
/// výsledok nekonečno (d ≡ 0 mod n).
pub fn spolocne_tajomstvo(tajny: &[u8; 48], verejny: &[u8]) -> Option<[u8; 48]> {
    let q = bod_z_bajtov(verejny)?;
    let v = nasobok(tajny, &q);
    // vetvenie len v nepoužiteľnom prípade d ≡ 0 (mod n) – pre platný tajný kľúč nenastane
    if je_nula(&v.z) != 0 {
        return None;
    }
    let zi = inverzia(&v.z);
    Some(bajty_zo_slov(&z_tvaru(&nasob(&v.x, &zi))))
}

/// **Podpis ECDSA na P-384 so SHA-384** (FIPS 186-5, 6.4.1) s **deterministickým k podľa RFC 6979** (3.2,
/// HMAC-SHA-384). `odtlacok` = SHA-384 správy. Vráti r ‖ s (po 48 bajtoch, veľký endian); `None` pre neplatný tajný
/// kľúč (0 alebo ≥ n) a keď hotový podpis neprejde vlastným overením.
///
/// Všetko s tajným kľúčom a číslom k je v **konštantnom čase**: bod k·G ([`nasobok`]) aj počítanie modulo n
/// (Montgomeryho súčin, podmienené odčítanie maskou, inverzia umocnením na verejné n − 2). Vetví sa len podľa toho,
/// či kandidát k patrí do 1 … n − 1 (RFC 6979 3.2 h; iný kandidát sa zahodí a nič o použitom k neprezradí)
/// a podľa r, s, ktoré sú verejné. Podpis sa pred vydaním overí nezávislou cestou [`crate::ec::over`] – chyba
/// výpočtu sa nedostane von.
pub fn podpis_ecdsa(tajny: &[u8; 48], odtlacok: &[u8; 48]) -> Option<[u8; 96]> {
    use crate::hmac::Hmac;
    use crate::sha2::Sha384;
    let n = |a: &[u64; L], b: &[u64; L]| nasob_mod(a, b, &N, N_INV);
    let platny = |x: &[u64; L]| je_nula(x) == 0 && odcitaj_slova(x, &N).1 == 1;
    let d = slova_z_bajtov(tajny);
    if !platny(&d) {
        return None;
    }
    // e = H(m) mod n: odtlačok má 384 bitov a n > 2³⁸³, stačí jedno odčítanie
    let e = zmensi(&slova_z_bajtov(odtlacok), 0, &N);
    // bits2octets(h1) = to isté číslo na 48 bajtov (qlen = hlen = 384, RFC 6979 2.3.4)
    let h1 = bajty_zo_slov(&e);
    let hmac = |k: &[u8], casti: &[&[u8]]| {
        let mut h = Hmac::<Sha384>::novy(k);
        for c in casti {
            h.pridaj(c);
        }
        h.hotovo()
    };
    // RFC 6979 3.2 b–g
    let mut v = vec![1u8; 48];
    let mut k = hmac(&[0; 48], &[&v, &[0], tajny, &h1]);
    v = hmac(&k, &[&v]);
    k = hmac(&k, &[&v, &[1], tajny, &h1]);
    v = hmac(&k, &[&v]);
    loop {
        // h: tlen = qlen = 384 → jedno V; bits2int bez posunu
        v = hmac(&k, &[&v]);
        let kk = slova_z_bajtov(&v);
        if platny(&kk) {
            let (x, _) = afinne(&nasobok(&bajty_zo_slov(&kk), &G));
            // r = x(k·G) mod n: x < p < 2n
            let r = zmensi(&x, 0, &N);
            // s = k⁻¹ (e + r·d) mod n – činitele v Montgomeryho tvare
            let jedna = n(&[1, 0, 0, 0, 0, 0], &R2_N);
            let ki = inverzia_mod(&n(&kk, &R2_N), &jedna, &N, N_INV);
            let rd = n(&n(&r, &R2_N), &d);
            let s = n(&ki, &pricitaj_mod(&e, &rd, &N));
            if je_nula(&r) == 0 && je_nula(&s) == 0 {
                let mut von = [0u8; 96];
                von[..48].copy_from_slice(&bajty_zo_slov(&r));
                von[48..].copy_from_slice(&bajty_zo_slov(&s));
                let q = verejny_kluc(tajny);
                return ec::over(ec::Krivka::P384, &q, odtlacok, &von[..48], &von[48..]).ok().map(|()| von);
            }
        }
        k = hmac(&k, &[&v, &[0]]);
        v = hmac(&k, &[&v]);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::Odtlacok;
    use crate::sha2::{Sha256, z_hex as hx};
    use crate::velke::{self, Modul};

    /// Opakovateľné „náhodné“ bajty pre skúšky: SHA-256(menovka ‖ i) za sebou.
    fn bajty<const D: usize>(menovka: &str, i: u32) -> [u8; D] {
        let mut v = Vec::new();
        let mut k = 0u32;
        while v.len() < D {
            let mut h = Sha256::novy();
            h.pridaj(menovka.as_bytes());
            h.pridaj(&i.to_be_bytes());
            h.pridaj(&k.to_be_bytes());
            v.extend(h.hotovo());
            k += 1;
        }
        v.truncate(D);
        v.try_into().unwrap()
    }

    fn z_cisla(a: &[u64; L]) -> Vec<u8> {
        bajty_zo_slov(a).to_vec()
    }

    fn ec_nasobok(k: &[u8], bod: Option<&[u8]>) -> Option<(Vec<u8>, Vec<u8>)> {
        ec::nasobok_bodu(ec::Krivka::P384, k, bod)
    }

    /// Parametre prevzaté z modulu ec sú správne a odvodené konštanty sedia s nezávislými výpočtami.
    #[test]
    fn konstanty_telesa() {
        assert_eq!(
            P,
            [
                0x0000_0000_ffff_ffff,
                0xffff_ffff_0000_0000,
                0xffff_ffff_ffff_fffe,
                0xffff_ffff_ffff_ffff,
                0xffff_ffff_ffff_ffff,
                0xffff_ffff_ffff_ffff
            ]
        );
        assert_eq!(N[0] & 1, 1, "n je nepárne");
        // −p⁻¹ mod 2⁶⁴: p₀·(−p⁻¹) ≡ −1 a hodnota 2³² + 1 (vypočítané aj celými číslami jazyka Python – rozhodca)
        assert_eq!(P[0].wrapping_mul(P_INV), u64::MAX, "p₀·P_INV ≡ −1 (mod 2⁶⁴)");
        assert_eq!(P_INV, 0x0000_0001_0000_0001);
        // R² mod p (vypočítané aj celými číslami jazyka Python – rozhodca)
        assert_eq!(
            z_cisla(&R2),
            hx(
                "000000000000000000000000000000010000000200000000fffffffe000000000000000200000000fffffffe00000001"
            )
        );
        // R mod p = 2³⁸⁴ − p = 2¹²⁸ + 2⁹⁶ − 2³² + 1
        assert_eq!(JEDNA, [0xffff_ffff_0000_0001, 0x0000_0000_ffff_ffff, 1, 0, 0, 0]);
        assert_eq!(z_tvaru(&JEDNA), [1, 0, 0, 0, 0, 0]);
        assert_eq!(z_tvaru(&B), z_hex(ec::P384.b));
        // R² a R aj z nezávislého modulu velke
        let m = Modul::novy(&P).unwrap();
        assert_eq!(m.jedna(), JEDNA.to_vec());
        assert_eq!(m.do_tvaru(&[1, 0, 0, 0, 0, 0]), JEDNA.to_vec());
        // G leží na krivke
        let mut g = [4u8; 97];
        g[1..49].copy_from_slice(&z_cisla(&z_tvaru(&G.x)));
        g[49..].copy_from_slice(&z_cisla(&z_tvaru(&G.y)));
        assert!(bod_z_bajtov(&g).is_some());
    }

    /// Súčin, súčet, rozdiel a inverzia proti nezávislému Montgomeryho násobeniu v module `velke` (premenlivý čas).
    #[test]
    fn teleso_proti_velke() {
        let m = Modul::novy(&P).unwrap();
        let mut hodnoty: Vec<[u64; L]> = (0..40).map(|i| slova_z_bajtov(&bajty::<48>("teleso", i))).collect();
        hodnoty.retain(|x| odcitaj_slova(x, &P).1 == 1);
        hodnoty.extend([
            [0; L],
            [1, 0, 0, 0, 0, 0],
            [P[0] - 1, P[1], P[2], P[3], P[4], P[5]],
            [P[0] - 2, P[1], P[2], P[3], P[4], P[5]],
            // hodnoty pri hraniciach slov p: 2³², 2⁹⁶, 2¹²⁸, 2³⁸³
            [1 << 32, 0, 0, 0, 0, 0],
            [0, 1 << 32, 0, 0, 0, 0],
            [0, 0, 1, 0, 0, 0],
            [0, 0, 0, 0, 0, 1 << 63],
        ]);
        assert!(hodnoty.len() > 40, "väčšina náhodných 384-bitových čísel je < p");
        for (i, a) in hodnoty.iter().enumerate() {
            let b = &hodnoty[(i * 7 + 3) % hodnoty.len()];
            let (am, bm) = (do_tvaru(a), do_tvaru(b));
            assert_eq!(z_tvaru(&am), *a, "tam a späť");
            let (vam, vbm) = (m.do_tvaru(a), m.do_tvaru(b));
            assert_eq!(am.to_vec(), vam, "Montgomeryho tvar {i}");
            assert_eq!(z_tvaru(&nasob(&am, &bm)).to_vec(), m.z_tvaru(&m.nasob(&vam, &vbm)), "súčin {i}");
            assert_eq!(z_tvaru(&nasob(&am, &am)).to_vec(), m.z_tvaru(&m.nasob(&vam, &vam)), "štvorec {i}");
            assert_eq!(
                z_tvaru(&pricitaj(&am, &bm)).to_vec(),
                m.z_tvaru(&m.pricitaj(&vam, &vbm)),
                "súčet {i}"
            );
            assert_eq!(
                z_tvaru(&odcitaj(&am, &bm)).to_vec(),
                m.z_tvaru(&m.odcitaj(&vam, &vbm)),
                "rozdiel {i}"
            );
            let inv = inverzia(&am);
            if *a == [0; L] {
                assert_eq!(inv, [0; L], "inverzia nuly");
            } else {
                assert_eq!(z_tvaru(&nasob(&am, &inv)), [1, 0, 0, 0, 0, 0], "a·a⁻¹ {i}");
                assert_eq!(inv.to_vec(), m.inverzia_prvocislo(&vam), "inverzia {i}");
            }
        }
    }

    fn afinne_bajty(b: &Bod) -> Option<(Vec<u8>, Vec<u8>)> {
        if je_nula(&b.z) != 0 {
            return None;
        }
        let (x, y) = afinne(b);
        Some((z_cisla(&x), z_cisla(&y)))
    }

    fn bod(v: &[u8; 97]) -> Bod {
        bod_z_bajtov(v).unwrap()
    }

    /// Úplnosť vzorcov: P + P = 2P, P + (−P) = nekonečno, nekonečno je neutrálne – bez osobitných prípadov.
    #[test]
    fn uplne_vzorce() {
        let p = bod(&verejny_kluc(&bajty::<48>("bod", 1)));
        let q = bod(&verejny_kluc(&bajty::<48>("bod", 2)));
        assert_eq!(afinne_bajty(&scitaj(&p, &p)), afinne_bajty(&zdvoj(&p)), "P + P = 2P");
        let minus_p = Bod { x: p.x, y: odcitaj(&[0; L], &p.y), z: p.z };
        assert!(afinne_bajty(&scitaj(&p, &minus_p)).is_none(), "P + (−P) = O");
        assert_eq!(afinne_bajty(&scitaj(&NEKONECNO, &p)), afinne_bajty(&p), "O + P");
        assert_eq!(afinne_bajty(&scitaj(&p, &NEKONECNO)), afinne_bajty(&p), "P + O");
        assert!(
            afinne_bajty(&scitaj(&NEKONECNO, &NEKONECNO)).is_none()
                && afinne_bajty(&zdvoj(&NEKONECNO)).is_none()
        );
        // zámena poradia a súčet troch bodov po rôznych cestách
        assert_eq!(afinne_bajty(&scitaj(&p, &q)), afinne_bajty(&scitaj(&q, &p)));
        let a = scitaj(&scitaj(&p, &q), &p);
        let b = scitaj(&zdvoj(&p), &q);
        assert_eq!(afinne_bajty(&a), afinne_bajty(&b), "(P + Q) + P = 2P + Q");
        // projektívne súradnice s inou Z (λ·X : λ·Y : λ·Z) dávajú ten istý bod
        let l = do_tvaru(&[12345, 6789, 0, 0, 0, 1]);
        let p2 = Bod { x: nasob(&p.x, &l), y: nasob(&p.y, &l), z: nasob(&p.z, &l) };
        assert_eq!(afinne_bajty(&scitaj(&p2, &q)), afinne_bajty(&scitaj(&p, &q)));
        assert_eq!(afinne_bajty(&zdvoj(&p2)), afinne_bajty(&zdvoj(&p)));
        // G + G a 2G aj proti nezávislej aritmetike modulu ec
        let dva = {
            let mut v = [0u8; 48];
            v[47] = 2;
            v
        };
        assert_eq!(afinne_bajty(&scitaj(&G, &G)), ec_nasobok(&dva, None));
        assert_eq!(afinne_bajty(&zdvoj(&G)), ec_nasobok(&dva, None));
    }

    /// RFC 5903, 8.2 (skupina ECP 384 bitov): tajné kľúče i, r, verejné hodnoty gⁱ, gʳ a spoločná hodnota gⁱʳ.
    /// Hodnoty sú zapísané z pamäti (text RFC sa v ten deň nedal stiahnuť – sieť); body gⁱ, gʳ a x bodu gⁱʳ
    /// nezávisle zopakoval program openssl 3.0.13 (rozhodca, 4. 12. 2026: kľúče i, r ako ECPrivateKey, `pkeyutl
    /// -derive` v oboch smeroch), y bodu gⁱʳ nezávislá aritmetika modulu ec. Treba ešte porovnať s textom RFC.
    #[test]
    fn rfc5903_vektor() {
        let i = hx(
            "099f3c7034d4a2c699884d73a375a67f7624ef7c6b3c0f160647b67414dce655e35b538041e649ee3faef896783ab194",
        );
        let r = hx(
            "41cb0779b4bdb85d47846725fbec3c9430fab46cc8dc5060855cc9bda0aa2942e0308312916b8ed2960e4bd55a7448fc",
        );
        let (i, r): ([u8; 48], [u8; 48]) = (i.try_into().unwrap(), r.try_into().unwrap());
        let gi = verejny_kluc(&i);
        let gr = verejny_kluc(&r);
        let ocak_gi = [
            &[4u8][..],
            &hx("667842d7d180ac2cde6f74f37551f55755c7645c20ef73e31634fe72b4c55ee6de3ac808acb4bdb4c88732aee95f41aa"),
            &hx("9482ed1fc0eeb9cafc4984625ccfc23f65032149e0e144ada024181535a0f38eeb9fcff3c2c947dae69b4c634573a81c"),
        ]
        .concat();
        let ocak_gr = [
            &[4u8][..],
            &hx("e558dbef53eecde3d3fccfc1aea08a89a987475d12fd950d83cfa41732bc509d0d1ac43a0336def96fda41d0774a3571"),
            &hx("dcfbec7aacf3196472169e838430367f66eebe3c6e70c416dd5f0c68759dd1fff83fa40142209dff5eaad96db9e6386c"),
        ]
        .concat();
        assert_eq!(gi.to_vec(), ocak_gi, "gⁱ");
        assert_eq!(gr.to_vec(), ocak_gr, "gʳ");
        let girx = hx(
            "11187331c279962d93d604243fd592cb9d0a926f422e47187521287e7156c5c4d603135569b9e9d09cf5d4a270f59746",
        );
        let giry = hx(
            "a2a9f38ef5cafbe2347cf7ec24bdd5e624bc93bfa82771f40d1b65d06256a852c983135d4669f8792f2c1d55718afbb4",
        );
        assert_eq!(spolocne_tajomstvo(&i, &gr).unwrap().to_vec(), girx, "i·gʳ");
        assert_eq!(spolocne_tajomstvo(&r, &gi).unwrap().to_vec(), girx, "r·gⁱ");
        // celý bod gⁱʳ (aj y) – naša aritmetika aj nezávislá v module ec
        let gir = nasobok(&i, &bod(&gr));
        assert_eq!(afinne_bajty(&gir), Some((girx.clone(), giry.clone())));
        assert_eq!(ec_nasobok(&i, Some(&gr[..])), Some((girx, giry)));
    }

    /// Obe strany dohody dostanú to isté tajomstvo (64 párov kľúčov).
    #[test]
    fn obe_strany_rovnako() {
        for k in 0..64 {
            let a = tajny_kluc(&bajty("strana A", k));
            let b = tajny_kluc(&bajty("strana B", k));
            let (qa, qb) = (verejny_kluc(&a), verejny_kluc(&b));
            assert_eq!(qa[0], 4);
            let s1 = spolocne_tajomstvo(&a, &qb).unwrap();
            let s2 = spolocne_tajomstvo(&b, &qa).unwrap();
            assert_eq!(s1, s2, "kolo {k}");
            assert_ne!(s1, [0; 48]);
        }
    }

    /// verejny_kluc a spolocne_tajomstvo proti nezávislej aritmetike v premenlivom čase (modul ec: Jakobiho
    /// súradnice, iné vzorce, dvojkový rozvoj) – náhodné aj hraničné skaláry.
    #[test]
    fn proti_ec_premenlivy_cas() {
        let n = z_cisla(&N);
        let mut skalary: Vec<[u8; 48]> = (0..40).map(|i| bajty::<48>("skalar", i)).collect();
        for d in [1u64, 2, 3, 4, 15, 16, 17, 255, 256, 0xffff_ffff, u64::MAX] {
            let mut v = [0u8; 48];
            v[40..].copy_from_slice(&d.to_be_bytes());
            skalary.push(v);
        }
        for odcitaj_od_n in [1u8, 2, 3] {
            let mut v: [u8; 48] = n.clone().try_into().unwrap();
            v[47] -= odcitaj_od_n;
            skalary.push(v);
        }
        // (n − 1)/2 a (n + 1)/2 – okolie polovice rádu (n je nepárne: (n + 1)/2 = ⌊n/2⌋ + 1)
        let polovica: [u64; L] = std::array::from_fn(|i| (N[i] >> 1) | N.get(i + 1).map_or(0, |x| x << 63));
        skalary.push(bajty_zo_slov(&polovica));
        skalary.push(bajty_zo_slov(&scitaj_slova(&polovica, &[1, 0, 0, 0, 0, 0]).0));
        skalary.push([0xff; 48]);
        let mut najvyssi = [0u8; 48];
        najvyssi[0] = 0x80;
        skalary.push(najvyssi);
        for (i, d) in skalary.iter().enumerate() {
            let q = verejny_kluc(d);
            let ocak = ec_nasobok(d, None).unwrap();
            assert_eq!((q[1..49].to_vec(), q[49..].to_vec()), ocak, "d·G, skalár {i}");
            // d·Q pre iný bod Q
            let q2 = verejny_kluc(&skalary[(i + 1) % skalary.len()]);
            let s = spolocne_tajomstvo(d, &q2).unwrap();
            assert_eq!(s.to_vec(), ec_nasobok(d, Some(&q2)).unwrap().0, "d·Q, skalár {i}");
        }
    }

    /// Neplatné cudzie kľúče sa odmietnu (SEC 1 3.2.2.1, SP 800-56A 5.6.2.3.4), rovnako výsledok v nekonečne.
    #[test]
    fn neplatne_body() {
        let d = tajny_kluc(&bajty("neplatne", 0));
        let q = verejny_kluc(&tajny_kluc(&bajty("neplatne", 1)));
        assert!(spolocne_tajomstvo(&d, &q).is_some());
        // mimo krivky
        let mut zly = q;
        zly[96] ^= 1;
        assert!(spolocne_tajomstvo(&d, &zly).is_none(), "y zmenené");
        let mut zly = q;
        zly[5] ^= 0x40;
        assert!(spolocne_tajomstvo(&d, &zly).is_none(), "x zmenené");
        // súradnica ≥ p: x = p (aj x = p + x₀, čo je mod p ten istý bod), y = p
        let p = z_cisla(&P);
        let mut zly = q;
        zly[1..49].copy_from_slice(&p);
        assert!(spolocne_tajomstvo(&d, &zly).is_none(), "x = p");
        let mut zly = q;
        zly[49..].copy_from_slice(&p);
        assert!(spolocne_tajomstvo(&d, &zly).is_none(), "y = p");
        let x_plus_p = scitaj_slova(&slova_z_bajtov(&q[1..49]), &P);
        if x_plus_p.1 == 0 {
            let mut zly = q;
            zly[1..49].copy_from_slice(&bajty_zo_slov(&x_plus_p.0));
            assert!(spolocne_tajomstvo(&d, &zly).is_none(), "x + p");
        }
        let y_plus_p = scitaj_slova(&slova_z_bajtov(&q[49..]), &P);
        if y_plus_p.1 == 0 {
            let mut zly = q;
            zly[49..].copy_from_slice(&bajty_zo_slov(&y_plus_p.0));
            assert!(spolocne_tajomstvo(&d, &zly).is_none(), "y + p");
        }
        // zlý tvar: komprimovaný, hybridný, nekonečno, zlá dĺžka, samé nuly
        for prvy in [0u8, 2, 3, 5, 6, 7] {
            let mut zly = q;
            zly[0] = prvy;
            assert!(spolocne_tajomstvo(&d, &zly).is_none(), "predpona {prvy}");
        }
        for dlzka in [0, 1, 49, 65, 96, 98] {
            let mut zly = q.to_vec();
            zly.resize(dlzka, 0);
            assert!(spolocne_tajomstvo(&d, &zly).is_none(), "dĺžka {dlzka}");
        }
        assert!(spolocne_tajomstvo(&d, &[0; 97]).is_none(), "samé nuly");
        let mut nula = [0u8; 97];
        nula[0] = 4;
        assert!(spolocne_tajomstvo(&d, &nula).is_none(), "bod (0, 0)");
        assert!(spolocne_tajomstvo(&d, &[4]).is_none());
        // bod P-256 (65 B) sa ako kľúč P-384 neprijme
        let q256 = crate::p256::verejny_kluc(&bajty("neplatne", 2));
        assert!(spolocne_tajomstvo(&d, &q256).is_none(), "bod P-256");
        // −Q je platný bod a dá to isté tajomstvo (súradnica x je rovnaká)
        let mut minus_q = q;
        let y = slova_z_bajtov(&q[49..]);
        minus_q[49..].copy_from_slice(&bajty_zo_slov(&odcitaj_slova(&P, &y).0));
        assert_eq!(spolocne_tajomstvo(&d, &minus_q), spolocne_tajomstvo(&d, &q));
        // výsledok v nekonečne: d = 0 a d = n
        assert!(spolocne_tajomstvo(&[0; 48], &q).is_none(), "d = 0");
        let n: [u8; 48] = z_cisla(&N).try_into().unwrap();
        assert!(spolocne_tajomstvo(&n, &q).is_none(), "d = n");
        assert_eq!(verejny_kluc(&[0; 48]), [0; 97], "0·G = nekonečno → nuly");
        assert_eq!(verejny_kluc(&n), [0; 97], "n·G = nekonečno → nuly");
    }

    /// FIPS 186-5 A.2.1: d = (c mod (n − 1)) + 1 na hraniciach. Očakávané hodnoty pre veľké c vypočítali celé čísla
    /// jazyka Python (rozhodca).
    #[test]
    fn fips_186_5_a21_hranice() {
        let c_z = |hex: &str| -> [u8; 56] { hx(hex).try_into().unwrap() };
        let n = z_cisla(&N);
        let cislo = |x: u64| {
            let mut v = vec![0u8; 48];
            v[40..].copy_from_slice(&x.to_be_bytes());
            v
        };
        assert_eq!(tajny_kluc(&[0; 56]).to_vec(), cislo(1), "c = 0");
        // c = n − 2, n − 1, n (56 bajtov: 8 nulových na začiatku)
        let mut c = [0u8; 56];
        c[8..].copy_from_slice(&n);
        c[55] -= 2;
        let mut n_minus_1 = n.clone();
        n_minus_1[47] -= 1;
        assert_eq!(tajny_kluc(&c).to_vec(), n_minus_1, "c = n − 2 → n − 1");
        c[55] += 1;
        assert_eq!(tajny_kluc(&c).to_vec(), cislo(1), "c = n − 1 → 1");
        c[55] += 1;
        assert_eq!(tajny_kluc(&c).to_vec(), cislo(2), "c = n → 2");
        assert_eq!(
            tajny_kluc(&[0xff; 56]).to_vec(),
            hx(
                "00000000000000000000000000000000389cb27e0bc8d220a7e5f24db74f58851313e695333ad68e0000000000000000"
            ),
            "c = 2⁴⁴⁸ − 1"
        );
        let mut c = [0u8; 56];
        c[7] = 1;
        assert_eq!(
            tajny_kluc(&c).to_vec(),
            hx(
                "000000000000000000000000000000000000000000000000389cb27e0bc8d220a7e5f24db74f58851313e695333ad68f"
            ),
            "c = 2³⁸⁴"
        );
        // c = 7 × opakovaný vzor 8 bajtov
        for (vzor, d) in [
            (
                "0123456789abcdef",
                "0123456789abcdef0123456789abcdef0163aedf908cd6d4be6b62e32641250217e8cb6db47c9fdbfa5b52f9ca43d282",
            ),
            (
                "fedcba9876543210",
                "fedcba9876543210fedcba98765432113739039e7b3bfb4bb0dddcec85456162534528d9c76ede2cf290c671028156f1",
            ),
        ] {
            assert_eq!(tajny_kluc(&c_z(&vzor.repeat(7))).to_vec(), hx(d), "c = 7 × {vzor}");
        }
        // náhodné c: vždy 1 ≤ d ≤ n − 1
        for k in 0..64 {
            let d = tajny_kluc(&bajty("a21", k));
            let dv = velke::z_bajtov(&d);
            assert!(!velke::je_nula(&dv));
            assert!(velke::porovnaj(&dv, &velke::z_bajtov(&n)).is_lt(), "d < n");
        }
    }

    /// Nezávislý rozhodca: program openssl (ak je nainštalovaný – inak sa skúška preskočí). Náš verejný kľúč
    /// z tajného kľúča openssl a spoločné tajomstvo v oboch smeroch.
    #[test]
    fn rozhodca_openssl() {
        use std::process::Command;
        let je = Command::new("openssl").arg("version").output().is_ok_and(|o| o.status.success());
        if !je {
            println!("P-384: program openssl chýba – skúška rozhodcu preskočená");
            return;
        }
        let dir = std::env::temp_dir().join(format!("orchidea-p384-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let spusti = |args: &[&str]| {
            let o = Command::new("openssl").args(args).current_dir(&dir).output().unwrap();
            assert!(o.status.success(), "openssl {args:?}: {}", String::from_utf8_lossy(&o.stderr));
        };
        // SubjectPublicKeyInfo (RFC 5480): id-ecPublicKey, secp384r1 (1.3.132.0.34), BIT STRING 04 ‖ X ‖ Y
        let spki = hx("3076301006072a8648ce3d020106052b81040022036200");
        for kolo in 0..4 {
            spusti(&["genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-384", "-out", "k.pem"]);
            spusti(&["ec", "-in", "k.pem", "-outform", "DER", "-out", "k.der"]);
            // ECPrivateKey (SEC 1 C.4): 30 81 a4 02 01 01 04 30 ‹d› a0 … a1 64 03 62 00 ‹04 ‖ X ‖ Y›
            let der = std::fs::read(dir.join("k.der")).unwrap();
            assert_eq!(&der[..8], &[0x30, 0x81, 0xa4, 2, 1, 1, 4, 48], "tvar ECPrivateKey");
            let d_openssl: [u8; 48] = der[8..56].try_into().unwrap();
            let q_openssl = &der[der.len() - 97..];
            assert_eq!(verejny_kluc(&d_openssl).as_slice(), q_openssl, "kolo {kolo}: d·G");
            let d = tajny_kluc(&bajty("openssl", kolo));
            let q = verejny_kluc(&d);
            std::fs::write(dir.join("nas.der"), [&spki[..], &q].concat()).unwrap();
            spusti(&[
                "pkeyutl",
                "-derive",
                "-inkey",
                "k.pem",
                "-peerkey",
                "nas.der",
                "-peerform",
                "DER",
                "-out",
                "z.bin",
            ]);
            let z = std::fs::read(dir.join("z.bin")).unwrap();
            assert_eq!(spolocne_tajomstvo(&d, q_openssl).unwrap().to_vec(), z, "kolo {kolo}: tajomstvo");
            assert_eq!(spolocne_tajomstvo(&d_openssl, &q).unwrap().to_vec(), z, "kolo {kolo}: opačný smer");
        }
        let _ = std::fs::remove_dir_all(&dir);
        println!("P-384: rozhodca openssl súhlasí (4 kolá)");
    }

    /// Čas jednej dohody (tajný kľúč + verejný kľúč + spoločné tajomstvo) na tomto stroji:
    /// `cargo test -p orchidea-kryptografia cas_dohody -- --nocapture`.
    #[test]
    fn cas_dohody() {
        let kol = 10u32;
        let start = std::time::Instant::now();
        let mut s = [0u8; 48];
        let q = verejny_kluc(&tajny_kluc(&bajty("cas", 0)));
        for k in 0..kol {
            let d = tajny_kluc(&bajty("cas", k + 1));
            let _ = std::hint::black_box(verejny_kluc(&d));
            s = spolocne_tajomstvo(&d, &q).unwrap();
        }
        let us = start.elapsed().as_micros() / kol as u128;
        assert_ne!(s, [0; 48]);
        println!("P-384: tajny_kluc + verejny_kluc + spolocne_tajomstvo = {us} µs (priemer {kol} kôl)");
    }

    /// Konštanty a počítanie modulo n proti nezávislému modulu `velke`.
    #[test]
    fn modulo_n_proti_velke() {
        let m = Modul::novy(&N).unwrap();
        assert_eq!(N[0].wrapping_mul(N_INV), u64::MAX, "n₀·N_INV ≡ −1 (mod 2⁶⁴)");
        let mut hodnoty: Vec<[u64; L]> = (0..24).map(|i| slova_z_bajtov(&bajty::<48>("mod n", i))).collect();
        hodnoty.retain(|x| odcitaj_slova(x, &N).1 == 1);
        hodnoty.extend([
            [1, 0, 0, 0, 0, 0],
            [N[0] - 1, N[1], N[2], N[3], N[4], N[5]],
            [0, 0, 0, 0, 0, 1 << 63],
        ]);
        let jedna = nasob_mod(&[1, 0, 0, 0, 0, 0], &R2_N, &N, N_INV);
        assert_eq!(jedna.to_vec(), m.jedna());
        for (i, a) in hodnoty.iter().enumerate() {
            let b = &hodnoty[(i * 5 + 2) % hodnoty.len()];
            let (am, bm) = (nasob_mod(a, &R2_N, &N, N_INV), nasob_mod(b, &R2_N, &N, N_INV));
            assert_eq!(am.to_vec(), m.do_tvaru(a), "tvar {i}");
            assert_eq!(nasob_mod(&am, &bm, &N, N_INV).to_vec(), m.nasob(&am, &bm), "súčin {i}");
            assert_eq!(pricitaj_mod(&am, &bm, &N).to_vec(), m.pricitaj(&am, &bm), "súčet {i}");
            assert_eq!(
                inverzia_mod(&am, &jedna, &N, N_INV).to_vec(),
                m.inverzia_prvocislo(&am),
                "inverzia {i}"
            );
        }
    }

    /// Podpis ECDSA P-384/SHA-384 s deterministickým k – vektor **RFC 6979 A.2.6** (správy „sample“ a „test“);
    /// overuje nezávislá cesta [`crate::ec::over`].
    #[test]
    fn h500_podpis_rfc6979() {
        use crate::sha2::Sha384;
        let x: [u8; 48] = hx(
            "6b9d3dad2e1b8c1c05b19875b6659f4de23c3b667bf297ba9aa47740787137d896d5724e4c70a825f872c9ea60d2edf5",
        )
        .try_into()
        .unwrap();
        let q = verejny_kluc(&x);
        assert_eq!(
            q[1..].to_vec(),
            hx(
                "ec3a4e415b4e19a4568618029f427fa5da9a8bc4ae92e02e06aae5286b300c64def8f0ea9055866064a254515480bc13\
                8015d9b72d7d57244ea8ef9ac0c621896708a59367f9dfb9f54ca84b3f1c9db1288b231c3ae0d4fe7344fd2533264720"
            ),
            "Ux ‖ Uy z RFC 6979 A.2.6"
        );
        for (sprava, r, s) in [
            (
                "sample",
                "94edbb92a5ecb8aad4736e56c691916b3f88140666ce9fa73d64c4ea95ad133c81a648152e44acf96e36dd1e80fabe46",
                "99ef4aeb15f178cea1fe40db2603138f130e740a19624526203b6351d0a3a94fa329c145786e679e7b82c71a38628ac8",
            ),
            (
                "test",
                "8203b63d3c853e8d77227fb377bcf7b7b772e97892a80f36ab775d509d7a5feb0542a7f0812998da8f1dd3ca3cf023db",
                "ddd0760448d42d8a43af45af836fce4de8be06b485e9b61b827c2f13173923e06a739f040649a667bf3b828246baa5a5",
            ),
        ] {
            let h: [u8; 48] = Sha384::z(sprava.as_bytes()).try_into().unwrap();
            let p = podpis_ecdsa(&x, &h).unwrap();
            assert_eq!(p[..48].to_vec(), hx(r), "r ({sprava})");
            assert_eq!(p[48..].to_vec(), hx(s), "s ({sprava})");
            assert!(ec::over(ec::Krivka::P384, &q, &h, &p[..48], &p[48..]).is_ok());
            let mut zly = h;
            zly[47] ^= 1;
            assert!(ec::over(ec::Krivka::P384, &q, &zly, &p[..48], &p[48..]).is_err());
        }
        assert!(podpis_ecdsa(&[0; 48], &[1; 48]).is_none(), "nulový kľúč");
        assert!(podpis_ecdsa(&[0xff; 48], &[1; 48]).is_none(), "kľúč ≥ n");
        let n: [u8; 48] = z_cisla(&N).try_into().unwrap();
        assert!(podpis_ecdsa(&n, &[1; 48]).is_none(), "kľúč = n");
        // hraničné kľúče a odtlačky: d = 1, d = n − 1, odtlačok 0, n, samé jednotky
        let mut n1 = n;
        n1[47] -= 1;
        let mut jedna = [0u8; 48];
        jedna[47] = 1;
        for d in [jedna, n1, tajny_kluc(&bajty::<56>("podpis", 0)), tajny_kluc(&bajty::<56>("podpis", 1))] {
            for h in [[0; 48], n, [0xff; 48], bajty::<48>("sprava", 2)] {
                let p = podpis_ecdsa(&d, &h).unwrap();
                assert!(ec::over(ec::Krivka::P384, &verejny_kluc(&d), &h, &p[..48], &p[48..]).is_ok());
            }
        }
    }
}
