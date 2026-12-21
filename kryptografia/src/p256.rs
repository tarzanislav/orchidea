//! Dohoda o kľúči ECDH na krivke **P-256** (secp256r1, skupina 0x0017 v TLS 1.3) v konštantnom čase.
//!
//! Podľa **FIPS 186-5** (A.2.1 tvorba páru kľúčov s dodatočnými náhodnými bitmi), **NIST SP 800-186** (3.2.1.3
//! parametre P-256 – reťazce zdieľa modul [`crate::ec`]), **SEC 1 v2** (2.3.3 bod na bajty, 3.2.2.1 kontrola
//! verejného kľúča, 3.3.1 primitívum ECDH), **NIST SP 800-56A rev3** (5.6.2.3.4 čiastočná kontrola verejného kľúča,
//! 5.7.1.2 primitívum ECC CDH) a **RFC 8446** (4.2.8.2 tvar kľúča, 7.4.2 spoločné tajomstvo = súradnica x).
//!
//! Sčítanie a zdvojenie bodov sú **úplné vzorce** z článku Renes, Costello, Batina: *Complete addition formulas for
//! prime order elliptic curves*, EUROCRYPT 2016 (algoritmus 4 – sčítanie, algoritmus 6 – zdvojenie, pre a = −3)
//! v projektívnych súradniciach (X : Y : Z), x = X/Z, y = Y/Z. Platia pre všetky dvojice bodov krivky prvočíselného
//! rádu vrátane nekonečna, P = Q aj P = −Q – preto netreba žiadne vetvenie podľa bodov.
//!
//! **Konštantný čas**: výpočty s tajným kľúčom nevetvia podľa tajných hodnôt a nečítajú pamäť na tajných
//! indexoch. Prvok telesa má pevné štyri slová po 64 bitoch (Montgomeryho tvar, súčin CIOS), podmienené odčítanie
//! a výber sú cez masku, inverzia je umocnenie na pevný verejný exponent p − 2 (malá Fermatova veta), násobenie bodu
//! má pevné okno 4 bity: vždy 64 okien, 256 zdvojení a 64 sčítaní, bod z tabuľky sa vyberá prechodom celej
//! tabuľky. Maska prechádza cez `black_box`, aby ju prekladač nenahradil skokom (len pomoc – nie záruka).
//!
//! Kontrola cudzieho verejného kľúča (verejné údaje) smie byť v premenlivom čase.

use crate::ec;

/// Prvok telesa 𝔽ₚ: štyri slová po 64 bitoch od najnižšieho, v Montgomeryho tvare a·R mod p (R = 2²⁵⁶), vždy < p.
type Prvok = [u64; 4];

// ---- konštanty (NIST SP 800-186 3.2.1.3) ----

/// p = 2²⁵⁶ − 2²²⁴ + 2¹⁹² + 2⁹⁶ − 1
const P: [u64; 4] = z_hex(ec::P256.p);
/// rád bázového bodu n (kofaktor 1)
const N: [u64; 4] = z_hex(ec::P256.n);
/// R² mod p = 2⁵¹² mod p (prevod do Montgomeryho tvaru) – 512 zdvojnásobení jednotky
const R2: Prvok = {
    let mut x = [1, 0, 0, 0];
    let mut i = 0;
    while i < 512 {
        x = pricitaj(&x, &x);
        i += 1;
    }
    x
};
const JEDNA: Prvok = do_tvaru(&[1, 0, 0, 0]);
const B: Prvok = do_tvaru(&z_hex(ec::P256.b));
const G: Bod = Bod { x: do_tvaru(&z_hex(ec::P256.gx)), y: do_tvaru(&z_hex(ec::P256.gy)), z: JEDNA };
/// neutrálny prvok (bod v nekonečne) v projektívnych súradniciach
const NEKONECNO: Bod = Bod { x: [0; 4], y: JEDNA, z: [0; 4] };

/// Šestnástkové číslo so 64 číslicami → slová (pri preklade).
const fn z_hex(s: &str) -> [u64; 4] {
    let b = s.as_bytes();
    assert!(b.len() == 64, "parameter P-256 má 64 šestnástkových číslic");
    let mut v = [0u64; 4];
    let mut i = 0;
    while i < 64 {
        let c = b[i];
        let cislica = match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => panic!("šestnástková číslica"),
        };
        let poradie = 63 - i;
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
const fn vyber(m: u64, a: &[u64; 4], b: &[u64; 4]) -> [u64; 4] {
    [(a[0] & m) | (b[0] & !m), (a[1] & m) | (b[1] & !m), (a[2] & m) | (b[2] & !m), (a[3] & m) | (b[3] & !m)]
}

/// a + b na 256 bitoch → (súčet mod 2²⁵⁶, prenos 0/1).
const fn scitaj_slova(a: &[u64; 4], b: &[u64; 4]) -> ([u64; 4], u64) {
    let mut r = [0u64; 4];
    let mut c = 0u64;
    let mut i = 0;
    while i < 4 {
        let v = a[i] as u128 + b[i] as u128 + c as u128;
        r[i] = v as u64;
        c = (v >> 64) as u64;
        i += 1;
    }
    (r, c)
}

/// a − b na 256 bitoch → (rozdiel mod 2²⁵⁶, výpožička 0/1).
const fn odcitaj_slova(a: &[u64; 4], b: &[u64; 4]) -> ([u64; 4], u64) {
    let mut r = [0u64; 4];
    let mut v = 0u64;
    let mut i = 0;
    while i < 4 {
        let t = (a[i] as u128).wrapping_sub(b[i] as u128 + v as u128);
        r[i] = t as u64;
        v = ((t >> 64) as u64) & 1;
        i += 1;
    }
    (r, v)
}

/// Hodnota prenos·2²⁵⁶ + x, ktorá je < 2p → hodnota mod p: odčíta p maskou, ak hodnota ≥ p.
const fn zmensi(x: &[u64; 4], prenos: u64) -> Prvok {
    let (d, vypozicka) = odcitaj_slova(x, &P);
    // rozdiel platí, ak hodnota prekročila 2²⁵⁶ (> p) alebo odčítanie p nepotrebovalo výpožičku
    vyber(maska(prenos | (vypozicka ^ 1)), &d, x)
}

/// (a + b) mod p
const fn pricitaj(a: &Prvok, b: &Prvok) -> Prvok {
    let (s, c) = scitaj_slova(a, b);
    zmensi(&s, c)
}

/// (a − b) mod p – pri výpožičke pripočíta p (maskou).
const fn odcitaj(a: &Prvok, b: &Prvok) -> Prvok {
    let (d, vypozicka) = odcitaj_slova(a, b);
    let m = maska(vypozicka);
    scitaj_slova(&d, &[P[0] & m, P[1] & m, P[2] & m, P[3] & m]).0
}

/// Montgomeryho súčin a·b·R⁻¹ mod p – postup CIOS (Koç, Acar, Kaliski: *Analyzing and comparing Montgomery
/// multiplication algorithms*, IEEE Micro 1996). Najnižšie slovo p je 2⁶⁴ − 1, preto −p⁻¹ mod 2⁶⁴ = 1 a násobok
/// redukcie je priamo t₀. Pre a, b < p je medzivýsledok < 2p a jedno podmienené odčítanie stačí.
const fn nasob(a: &Prvok, b: &Prvok) -> Prvok {
    let mut t = [0u64; 6];
    let mut i = 0;
    while i < 4 {
        // t += a·bᵢ
        let mut c = 0u64;
        let mut j = 0;
        while j < 4 {
            let v = t[j] as u128 + (a[j] as u128) * (b[i] as u128) + c as u128;
            t[j] = v as u64;
            c = (v >> 64) as u64;
            j += 1;
        }
        let v = t[4] as u128 + c as u128;
        t[4] = v as u64;
        t[5] = (v >> 64) as u64;
        // t = (t + m·p) / 2⁶⁴, m = t₀
        let m = t[0] as u128;
        let v = t[0] as u128 + m * (P[0] as u128);
        let mut c = (v >> 64) as u64;
        let mut j = 1;
        while j < 4 {
            let v = t[j] as u128 + m * (P[j] as u128) + c as u128;
            t[j - 1] = v as u64;
            c = (v >> 64) as u64;
            j += 1;
        }
        let v = t[4] as u128 + c as u128;
        t[3] = v as u64;
        t[4] = t[5] + (v >> 64) as u64;
        i += 1;
    }
    zmensi(&[t[0], t[1], t[2], t[3]], t[4])
}

/// Bežné číslo (< p) → Montgomeryho tvar.
const fn do_tvaru(a: &[u64; 4]) -> Prvok {
    nasob(a, &R2)
}

/// Montgomeryho tvar → bežné číslo (< p).
const fn z_tvaru(a: &Prvok) -> [u64; 4] {
    nasob(a, &[1, 0, 0, 0])
}

/// a⁻¹ = a^(p−2) (malá Fermatova veta). Exponent je verejná konštanta – poradie operácií nezávisí od a. Inverzia
/// nuly je nula.
fn inverzia(a: &Prvok) -> Prvok {
    let e = [P[0] - 2, P[1], P[2], P[3]];
    let mut r = JEDNA;
    for i in (0..256).rev() {
        r = nasob(&r, &r);
        // vetvenie podľa bitu verejného exponentu, nie podľa a
        if (e[i / 64] >> (i % 64)) & 1 == 1 {
            r = nasob(&r, a);
        }
    }
    r
}

/// Samé jednotky, ak a = 0.
fn je_nula(a: &Prvok) -> u64 {
    maska_nula(a[0] | a[1] | a[2] | a[3])
}

/// 32 bajtov vo veľkom endiane → slová od najnižšieho.
fn slova_z_bajtov(b: &[u8]) -> [u64; 4] {
    std::array::from_fn(|i| b[24 - 8 * i..32 - 8 * i].iter().fold(0u64, |s, &x| (s << 8) | x as u64))
}

/// Slová → 32 bajtov vo veľkom endiane (FE2OSP – pevná dĺžka, úvodné nuly ostávajú; RFC 8446 7.4.2).
fn bajty_zo_slov(a: &[u64; 4]) -> [u8; 32] {
    let mut v = [0u8; 32];
    for (i, s) in a.iter().enumerate() {
        v[24 - 8 * i..32 - 8 * i].copy_from_slice(&s.to_be_bytes());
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
/// a body rádu 2 (na P-256 žiadne nie sú).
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

/// k·P pevným oknom 4 bitov: tabuľka 0·P … 15·P, potom 64 okien od najvyšších bitov k (4 zdvojenia a jedno úplné
/// sčítanie s bodom z tabuľky). Počet a poradie operácií aj prístupy do pamäte nezávisia od k.
fn nasobok(k: &[u8; 32], p: &Bod) -> Bod {
    let mut tabulka = [NEKONECNO; 16];
    tabulka[1] = *p;
    for i in 2..16 {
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
fn afinne(b: &Bod) -> ([u64; 4], [u64; 4]) {
    let zi = inverzia(&b.z);
    (z_tvaru(&nasob(&b.x, &zi)), z_tvaru(&nasob(&b.y, &zi)))
}

/// Cudzí verejný kľúč 04 ‖ X ‖ Y → bod (SEC 1 v2 2.3.4 a 3.2.2.1, SP 800-56A rev3 5.6.2.3.4): presná dĺžka
/// a nekomprimovaný tvar (nekonečno 00 sa tak nedá zapísať), 0 ≤ x, y < p, rovnica krivky. Kofaktor P-256 je 1 –
/// kontrola rádu netreba (RFC 8446 4.2.8.2). Verejné údaje – premenlivý čas nevadí.
fn bod_z_bajtov(b: &[u8]) -> Option<Bod> {
    if b.len() != 65 || b[0] != 4 {
        return None;
    }
    let (x, y) = (slova_z_bajtov(&b[1..33]), slova_z_bajtov(&b[33..65]));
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

/// Tajný kľúč podľa FIPS 186-5 A.2.1 (dodatočné náhodné bity): c = 40 náhodných bajtov (len(n) + 64 bitov) ako
/// číslo vo veľkom endiane (B.2.1), d = (c mod (n − 1)) + 1 ∈ [1, n − 1]. Zvyšok sa počíta po bitoch s podmieneným
/// odčítaním maskou – v konštantnom čase.
pub fn tajny_kluc(nahoda: &[u8; 40]) -> [u8; 32] {
    // m = n − 1 (n je nepárne – bez výpožičky)
    let m = [N[0] - 1, N[1], N[2], N[3]];
    let mut r = [0u64; 4];
    for &bajt in nahoda {
        for j in (0..8).rev() {
            // r = 2r + bit < 2m < 2²⁵⁷: najvyšší bit ide do prenosu
            let prenos = r[3] >> 63;
            r = [
                (r[0] << 1) | ((bajt >> j) & 1) as u64,
                (r[1] << 1) | (r[0] >> 63),
                (r[2] << 1) | (r[1] >> 63),
                (r[3] << 1) | (r[2] >> 63),
            ];
            // r ≥ m → r −= m
            let (d, vypozicka) = odcitaj_slova(&r, &m);
            r = vyber(maska(prenos | (vypozicka ^ 1)), &d, &r);
        }
    }
    // r ≤ n − 2 → d = r + 1 ≤ n − 1 (bez pretečenia)
    bajty_zo_slov(&scitaj_slova(&r, &[1, 0, 0, 0]).0)
}

/// Verejný kľúč Q = d·G ako nekomprimovaný bod 04 ‖ X ‖ Y (SEC 1 v2 2.3.3, RFC 8446 4.2.8.2). Pre d ≡ 0 (mod n),
/// ktoré [`tajny_kluc`] nikdy nevytvorí, vráti samé nuly.
pub fn verejny_kluc(tajny: &[u8; 32]) -> [u8; 65] {
    let q = nasobok(tajny, &G);
    let (x, y) = afinne(&q);
    let mut v = [0u8; 65];
    v[0] = 4 & !(je_nula(&q.z) as u8);
    v[1..33].copy_from_slice(&bajty_zo_slov(&x));
    v[33..].copy_from_slice(&bajty_zo_slov(&y));
    v
}

/// Spoločné tajomstvo ECDH = súradnica x bodu d·Q ako 32 bajtov (RFC 8446 7.4.2, SEC 1 v2 3.3.1, SP 800-56A
/// 5.7.1.2). `None`, ak cudzí kľúč nie je platný bod (dĺžka, tvar, súradnica ≥ p, mimo krivky) alebo je výsledok
/// nekonečno (d ≡ 0 mod n).
pub fn spolocne_tajomstvo(tajny: &[u8; 32], verejny: &[u8]) -> Option<[u8; 32]> {
    let q = bod_z_bajtov(verejny)?;
    let v = nasobok(tajny, &q);
    // vetvenie len v nepoužiteľnom prípade d ≡ 0 (mod n) – pre platný tajný kľúč nenastane
    if je_nula(&v.z) != 0 {
        return None;
    }
    let zi = inverzia(&v.z);
    Some(bajty_zo_slov(&z_tvaru(&nasob(&v.x, &zi))))
}

/// **H350 – podpis ECDSA na P-256 so SHA-256** (FIPS 186-5, 6.4.1) s **deterministickým k podľa RFC 6979** (3.2,
/// HMAC-SHA-256) – nástroj vydania nepotrebuje pri podpise náhodu a rovnaká správa má vždy rovnaký podpis.
/// `odtlacok` = SHA-256 správy (32 bajtov). Vráti r ‖ s (po 32 bajtoch, veľký endian); `None` pre neplatný tajný
/// kľúč (0 alebo ≥ n).
///
/// Bod k·G sa počíta v konštantnom čase ([`nasobok`]); aritmetika modulo n (r, s, inverzia k) ide cez modul
/// [`crate::velke`] v **premenlivom čase** – podpis sa robí len v nástroji vydania na počítači vlastníka (offline,
/// nikto nemeria čas), nie na krabičke ani v spojení.
pub fn podpis_ecdsa(tajny: &[u8; 32], odtlacok: &[u8; 32]) -> Option<[u8; 64]> {
    use crate::hmac::Hmac;
    use crate::sha2::Sha256;
    use crate::velke::{self, Modul};
    let nm = Modul::novy(&velke::z_bajtov(&bajty_zo_slov(&N)))?;
    let d = velke::z_bajtov(tajny);
    if velke::je_nula(&d) || velke::porovnaj(&d, nm.n()).is_ge() {
        return None;
    }
    // bits2octets(h1) = int(h1) mod n (qlen = hlen = 256 – RFC 6979 2.3.4); e = to isté číslo
    let e = nm.redukuj(&velke::z_bajtov(odtlacok))?;
    let h1 = velke::na_bajty(&e, 32)?;
    let hmac = |k: &[u8], casti: &[&[u8]]| {
        let mut h = Hmac::<Sha256>::novy(k);
        for c in casti {
            h.pridaj(c);
        }
        h.hotovo()
    };
    // RFC 6979 3.2 b–g
    let mut v = vec![1u8; 32];
    let mut k = vec![0u8; 32];
    k = hmac(&k, &[&v, &[0], tajny, &h1]);
    v = hmac(&k, &[&v]);
    k = hmac(&k, &[&v, &[1], tajny, &h1]);
    v = hmac(&k, &[&v]);
    loop {
        // h: tlen = qlen = 256 → jedno V; bits2int bez posunu
        v = hmac(&k, &[&v]);
        let kk = velke::z_bajtov(&v);
        if !velke::je_nula(&kk) && velke::porovnaj(&kk, nm.n()).is_lt() {
            let kb: [u8; 32] = v.clone().try_into().ok()?;
            let bod = verejny_kluc(&kb);
            // r = x(k·G) mod n
            let r = nm.redukuj(&velke::z_bajtov(&bod[1..33]))?;
            if !velke::je_nula(&r) {
                // s = k⁻¹ (e + r·d) mod n
                let km = nm.do_tvaru(&kk);
                let rd = nm.nasob(&nm.do_tvaru(&r), &nm.do_tvaru(&d));
                let suma = nm.pricitaj(&nm.do_tvaru(&e), &rd);
                let s = nm.z_tvaru(&nm.nasob(&nm.inverzia_prvocislo(&km), &suma));
                if !velke::je_nula(&s) {
                    let mut von = [0u8; 64];
                    von[..32].copy_from_slice(&velke::na_bajty(&r, 32)?);
                    von[32..].copy_from_slice(&velke::na_bajty(&s, 32)?);
                    return Some(von);
                }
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

    fn z_cisla(a: &[u64; 4]) -> Vec<u8> {
        bajty_zo_slov(a).to_vec()
    }

    /// Parametre prevzaté z modulu ec sú správne a odvodené konštanty sedia s nezávislou aritmetikou `velke`.
    #[test]
    fn konstanty_telesa() {
        assert_eq!(P, [0xffff_ffff_ffff_ffff, 0x0000_0000_ffff_ffff, 0, 0xffff_ffff_0000_0001]);
        assert_eq!(N[0] & 1, 1, "n je nepárne");
        // R² mod p (vypočítané aj celými číslami jazyka Python – rozhodca)
        assert_eq!(z_cisla(&R2), hx("00000004fffffffdfffffffffffffffefffffffbffffffff0000000000000003"));
        // R mod p = 2²⁵⁶ − p
        assert_eq!(JEDNA, [1, 0xffff_ffff_0000_0000, 0xffff_ffff_ffff_ffff, 0x0000_0000_ffff_fffe]);
        assert_eq!(z_tvaru(&JEDNA), [1, 0, 0, 0]);
        assert_eq!(z_tvaru(&B), z_hex(ec::P256.b));
        // G leží na krivke
        let mut g = [4u8; 65];
        g[1..33].copy_from_slice(&z_cisla(&z_tvaru(&G.x)));
        g[33..].copy_from_slice(&z_cisla(&z_tvaru(&G.y)));
        assert!(bod_z_bajtov(&g).is_some());
    }

    /// Súčin, súčet, rozdiel a inverzia proti nezávislému Montgomeryho násobeniu v module `velke` (premenlivý čas).
    #[test]
    fn teleso_proti_velke() {
        let m = Modul::novy(&P).unwrap();
        let mut hodnoty: Vec<[u64; 4]> = (0..40).map(|i| slova_z_bajtov(&bajty::<32>("teleso", i))).collect();
        hodnoty.retain(|x| odcitaj_slova(x, &P).1 == 1);
        hodnoty.extend([[0; 4], [1, 0, 0, 0], [P[0] - 1, P[1], P[2], P[3]], [P[0] - 2, P[1], P[2], P[3]]]);
        for (i, a) in hodnoty.iter().enumerate() {
            let b = &hodnoty[(i * 7 + 3) % hodnoty.len()];
            let (am, bm) = (do_tvaru(a), do_tvaru(b));
            assert_eq!(z_tvaru(&am), *a, "tam a späť");
            let (vam, vbm) = (m.do_tvaru(a), m.do_tvaru(b));
            assert_eq!(z_tvaru(&nasob(&am, &bm)).to_vec(), m.z_tvaru(&m.nasob(&vam, &vbm)), "súčin {i}");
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
            if *a == [0; 4] {
                assert_eq!(inv, [0; 4], "inverzia nuly");
            } else {
                assert_eq!(z_tvaru(&nasob(&am, &inv)), [1, 0, 0, 0], "a·a⁻¹ {i}");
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

    fn bod(v: &[u8; 65]) -> Bod {
        bod_z_bajtov(v).unwrap()
    }

    /// Úplnosť vzorcov: P + P = 2P, P + (−P) = nekonečno, nekonečno je neutrálne – bez osobitných prípadov.
    #[test]
    fn uplne_vzorce() {
        let p = bod(&verejny_kluc(&bajty::<32>("bod", 1)));
        let q = bod(&verejny_kluc(&bajty::<32>("bod", 2)));
        assert_eq!(afinne_bajty(&scitaj(&p, &p)), afinne_bajty(&zdvoj(&p)), "P + P = 2P");
        let minus_p = Bod { x: p.x, y: odcitaj(&[0; 4], &p.y), z: p.z };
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
        let l = do_tvaru(&[12345, 6789, 0, 0]);
        let p2 = Bod { x: nasob(&p.x, &l), y: nasob(&p.y, &l), z: nasob(&p.z, &l) };
        assert_eq!(afinne_bajty(&scitaj(&p2, &q)), afinne_bajty(&scitaj(&p, &q)));
    }

    /// RFC 5903, 8.1 (skupina ECP 256 bitov): tajné kľúče i, r, verejné hodnoty gⁱ, gʳ a spoločná hodnota gⁱʳ.
    /// Body gⁱ, gʳ a x bodu gⁱʳ overil aj program openssl 3.0.13 (rozhodca, 4. 12. 2026), y bodu gⁱʳ nezávislá
    /// aritmetika modulu ec. Text RFC sa v ten deň nedal stiahnuť (sieť) – hodnoty treba ešte porovnať s textom RFC.
    #[test]
    fn rfc5903_vektor() {
        let i: [u8; 32] =
            hx("c88f01f510d9ac3f70a292daa2316de544e9aab8afe84049c62a9c57862d1433").try_into().unwrap();
        let r: [u8; 32] =
            hx("c6ef9c5d78ae012a011164acb397ce2088685d8f06bf9be0b283ab46476bee53").try_into().unwrap();
        let gi = verejny_kluc(&i);
        let gr = verejny_kluc(&r);
        let ocak_gi = [
            &[4u8][..],
            &hx("dad0b65394221cf9b051e1feca5787d098dfe637fc90b9ef945d0c3772581180"),
            &hx("5271a0461cdb8252d61f1c456fa3e59ab1f45b33accf5f58389e0577b8990bb3"),
        ]
        .concat();
        let ocak_gr = [
            &[4u8][..],
            &hx("d12dfb5289c8d4f81208b70270398c342296970a0bccb74c736fc7554494bf63"),
            &hx("56fbf3ca366cc23e8157854c13c58d6aac23f046ada30f8353e74f33039872ab"),
        ]
        .concat();
        assert_eq!(gi.to_vec(), ocak_gi, "gⁱ");
        assert_eq!(gr.to_vec(), ocak_gr, "gʳ");
        let girx = hx("d6840f6b42f6edafd13116e0e12565202fef8e9ece7dce03812464d04b9442de");
        let giry = hx("522bde0af0d8585b8def9c183b5ae38f50235206a8674ecb5d98edb20eb153a2");
        assert_eq!(spolocne_tajomstvo(&i, &gr).unwrap().to_vec(), girx, "i·gʳ");
        assert_eq!(spolocne_tajomstvo(&r, &gi).unwrap().to_vec(), girx, "r·gⁱ");
        // celý bod gⁱʳ (aj y) – naša aritmetika aj nezávislá v module ec
        let gir = nasobok(&i, &bod(&gr));
        assert_eq!(afinne_bajty(&gir), Some((girx.clone(), giry.clone())));
        assert_eq!(ec::nasobok_p256(&i, Some(&gr[..])), Some((girx, giry)));
    }

    /// Obe strany dohody dostanú to isté tajomstvo (128 párov kľúčov).
    #[test]
    fn obe_strany_rovnako() {
        for k in 0..128 {
            let a = tajny_kluc(&bajty("strana A", k));
            let b = tajny_kluc(&bajty("strana B", k));
            let (qa, qb) = (verejny_kluc(&a), verejny_kluc(&b));
            assert_eq!(qa[0], 4);
            let s1 = spolocne_tajomstvo(&a, &qb).unwrap();
            let s2 = spolocne_tajomstvo(&b, &qa).unwrap();
            assert_eq!(s1, s2, "kolo {k}");
            assert_ne!(s1, [0; 32]);
        }
    }

    /// verejny_kluc a spolocne_tajomstvo proti nezávislej aritmetike v premenlivom čase (modul ec: Jakobiho
    /// súradnice, iné vzorce, dvojkový rozvoj) – náhodné aj hraničné skaláry.
    #[test]
    fn proti_ec_premenlivy_cas() {
        let n = z_cisla(&N);
        let mut skalary: Vec<[u8; 32]> = (0..48).map(|i| bajty::<32>("skalar", i)).collect();
        for d in [1u64, 2, 3, 4, 15, 16, 17, 255, 256, 0xffff_ffff] {
            let mut v = [0u8; 32];
            v[24..].copy_from_slice(&d.to_be_bytes());
            skalary.push(v);
        }
        for odcitaj_od_n in [1u8, 2, 3] {
            let mut v: [u8; 32] = n.clone().try_into().unwrap();
            v[31] -= odcitaj_od_n;
            skalary.push(v);
        }
        skalary.push([0xff; 32]);
        let mut najvyssi = [0u8; 32];
        najvyssi[0] = 0x80;
        skalary.push(najvyssi);
        for (i, d) in skalary.iter().enumerate() {
            let q = verejny_kluc(d);
            let ocak = ec::nasobok_p256(d, None).unwrap();
            assert_eq!((q[1..33].to_vec(), q[33..].to_vec()), ocak, "d·G, skalár {i}");
            // d·Q pre iný bod Q
            let q2 = verejny_kluc(&skalary[(i + 1) % skalary.len()]);
            let s = spolocne_tajomstvo(d, &q2).unwrap();
            assert_eq!(s.to_vec(), ec::nasobok_p256(d, Some(&q2)).unwrap().0, "d·Q, skalár {i}");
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
        zly[64] ^= 1;
        assert!(spolocne_tajomstvo(&d, &zly).is_none(), "y zmenené");
        let mut zly = q;
        zly[5] ^= 0x40;
        assert!(spolocne_tajomstvo(&d, &zly).is_none(), "x zmenené");
        // súradnica ≥ p: x = p (aj x = p + x₀, čo je mod p ten istý bod), y = p
        let p = z_cisla(&P);
        let mut zly = q;
        zly[1..33].copy_from_slice(&p);
        assert!(spolocne_tajomstvo(&d, &zly).is_none(), "x = p");
        let mut zly = q;
        zly[33..].copy_from_slice(&p);
        assert!(spolocne_tajomstvo(&d, &zly).is_none(), "y = p");
        let x_plus_p = scitaj_slova(&slova_z_bajtov(&q[1..33]), &P);
        if x_plus_p.1 == 0 {
            let mut zly = q;
            zly[1..33].copy_from_slice(&bajty_zo_slov(&x_plus_p.0));
            assert!(spolocne_tajomstvo(&d, &zly).is_none(), "x + p");
        }
        let y_plus_p = scitaj_slova(&slova_z_bajtov(&q[33..]), &P);
        if y_plus_p.1 == 0 {
            let mut zly = q;
            zly[33..].copy_from_slice(&bajty_zo_slov(&y_plus_p.0));
            assert!(spolocne_tajomstvo(&d, &zly).is_none(), "y + p");
        }
        // zlý tvar: komprimovaný, hybridný, nekonečno, zlá dĺžka, samé nuly
        for prvy in [0u8, 2, 3, 5, 6, 7] {
            let mut zly = q;
            zly[0] = prvy;
            assert!(spolocne_tajomstvo(&d, &zly).is_none(), "predpona {prvy}");
        }
        for dlzka in [0, 1, 33, 64, 66] {
            let mut zly = q.to_vec();
            zly.resize(dlzka, 0);
            assert!(spolocne_tajomstvo(&d, &zly).is_none(), "dĺžka {dlzka}");
        }
        assert!(spolocne_tajomstvo(&d, &[0; 65]).is_none(), "samé nuly");
        let mut nula = [0u8; 65];
        nula[0] = 4;
        assert!(spolocne_tajomstvo(&d, &nula).is_none(), "bod (0, 0)");
        assert!(spolocne_tajomstvo(&d, &[4]).is_none());
        // −Q je platný bod a dá to isté tajomstvo (súradnica x je rovnaká)
        let mut minus_q = q;
        let y = slova_z_bajtov(&q[33..]);
        minus_q[33..].copy_from_slice(&bajty_zo_slov(&odcitaj_slova(&P, &y).0));
        assert_eq!(spolocne_tajomstvo(&d, &minus_q), spolocne_tajomstvo(&d, &q));
        // výsledok v nekonečne: d = 0 a d = n
        assert!(spolocne_tajomstvo(&[0; 32], &q).is_none(), "d = 0");
        let n: [u8; 32] = z_cisla(&N).try_into().unwrap();
        assert!(spolocne_tajomstvo(&n, &q).is_none(), "d = n");
        assert_eq!(verejny_kluc(&[0; 32]), [0; 65], "0·G = nekonečno → nuly");
        assert_eq!(verejny_kluc(&n), [0; 65], "n·G = nekonečno → nuly");
    }

    /// FIPS 186-5 A.2.1: d = (c mod (n − 1)) + 1 na hraniciach. Očakávané hodnoty pre veľké c vypočítali celé čísla
    /// jazyka Python (rozhodca).
    #[test]
    fn fips_186_5_a21_hranice() {
        let c_z = |hex: &str| -> [u8; 40] { hx(hex).try_into().unwrap() };
        let n = z_cisla(&N);
        let cislo = |x: u64| {
            let mut v = vec![0u8; 32];
            v[24..].copy_from_slice(&x.to_be_bytes());
            v
        };
        assert_eq!(tajny_kluc(&[0; 40]).to_vec(), cislo(1), "c = 0");
        // c = n − 2, n − 1, n (40 bajtov: 8 nulových na začiatku)
        let mut c = [0u8; 40];
        c[8..].copy_from_slice(&n);
        c[39] -= 2;
        let mut n_minus_1 = n.clone();
        n_minus_1[31] -= 1;
        assert_eq!(tajny_kluc(&c).to_vec(), n_minus_1, "c = n − 2 → n − 1");
        c[39] += 1;
        assert_eq!(tajny_kluc(&c).to_vec(), cislo(1), "c = n − 1 → 1");
        c[39] += 1;
        assert_eq!(tajny_kluc(&c).to_vec(), cislo(2), "c = n → 2");
        assert_eq!(
            tajny_kluc(&[0xff; 40]).to_vec(),
            hx("fffffffe00000001431905529c0166cd22159165b6faae71f756a572fc632550"),
            "c = 2³²⁰ − 1"
        );
        let mut c = [0u8; 40];
        c[7] = 1;
        assert_eq!(
            tajny_kluc(&c).to_vec(),
            hx("00000000ffffffff00000000000000004319055258e8617b0c46353d039cdab1"),
            "c = 2²⁵⁶"
        );
        for (c, d) in [
            (
                "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                "8acf1355fedcba99016f9d097828f7594f17aabd2f096d78981295b318e85510",
            ),
            (
                "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
                "7530eca80123456841a9684923d86f73d2fde6a887f140f95f440fbfe37ad041",
            ),
        ] {
            assert_eq!(tajny_kluc(&c_z(c)).to_vec(), hx(d), "c = {c}");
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
            println!("P-256: program openssl chýba – skúška rozhodcu preskočená");
            return;
        }
        let dir = std::env::temp_dir().join(format!("orchidea-p256-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let spusti = |args: &[&str]| {
            let o = Command::new("openssl").args(args).current_dir(&dir).output().unwrap();
            assert!(o.status.success(), "openssl {args:?}: {}", String::from_utf8_lossy(&o.stderr));
        };
        // SubjectPublicKeyInfo (RFC 5480): id-ecPublicKey, prime256v1, BIT STRING 04 ‖ X ‖ Y
        let spki = hx("3059301306072a8648ce3d020106082a8648ce3d030107034200");
        for kolo in 0..4 {
            spusti(&["genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256", "-out", "k.pem"]);
            spusti(&["ec", "-in", "k.pem", "-outform", "DER", "-out", "k.der"]);
            // ECPrivateKey (SEC 1 C.4): 30 77 02 01 01 04 20 ‹d› a0 … a1 44 03 42 00 ‹04 ‖ X ‖ Y›
            let der = std::fs::read(dir.join("k.der")).unwrap();
            assert_eq!(&der[2..7], &[2, 1, 1, 4, 32], "tvar ECPrivateKey");
            let d_openssl: [u8; 32] = der[7..39].try_into().unwrap();
            let q_openssl = &der[der.len() - 65..];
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
        println!("P-256: rozhodca openssl súhlasí (4 kolá)");
    }

    /// Čas jednej dohody (tajný kľúč + verejný kľúč + spoločné tajomstvo) na tomto stroji:
    /// `cargo test -p orchidea-kryptografia cas_dohody -- --nocapture`.
    #[test]
    fn cas_dohody() {
        let kol = 20u32;
        let start = std::time::Instant::now();
        let mut s = [0u8; 32];
        let q = verejny_kluc(&tajny_kluc(&bajty("cas", 0)));
        for k in 0..kol {
            let d = tajny_kluc(&bajty("cas", k + 1));
            let _ = std::hint::black_box(verejny_kluc(&d));
            s = spolocne_tajomstvo(&d, &q).unwrap();
        }
        let us = start.elapsed().as_micros() / kol as u128;
        assert_ne!(s, [0; 32]);
        println!("P-256: tajny_kluc + verejny_kluc + spolocne_tajomstvo = {us} µs (priemer {kol} kôl)");
    }
    /// **H350:** podpis ECDSA P-256/SHA-256 s deterministickým k – vektor RFC 6979 A.2.5 (správy „sample“ a „test“)
    /// a overenie nezávislou cestou [`crate::ec::over`] (premenlivý čas, Jakobiho súradnice).
    #[test]
    fn h350_podpis_rfc6979() {
        let x: [u8; 32] =
            hx("c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721").try_into().unwrap();
        let q = verejny_kluc(&x);
        assert_eq!(
            q[1..33].to_vec(),
            hx("60fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb6"),
            "Ux z RFC 6979 A.2.5"
        );
        for (sprava, r, s) in [
            (
                "sample",
                "efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716",
                "f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8",
            ),
            (
                "test",
                "f1abb023518351cd71d881567b1ea663ed3efcf6c5132b354f28d3b0b7d38367",
                "019f4113742a2b14bd25926b49c649155f267e60d3814b4c0cc84250e46f0083",
            ),
        ] {
            let h: [u8; 32] = Sha256::z(sprava.as_bytes()).try_into().unwrap();
            let p = podpis_ecdsa(&x, &h).unwrap();
            assert_eq!(p[..32].to_vec(), hx(r), "r ({sprava})");
            assert_eq!(p[32..].to_vec(), hx(s), "s ({sprava})");
            assert!(ec::over(ec::Krivka::P256, &q, &h, &p[..32], &p[32..]).is_ok());
            let mut zly = h;
            zly[0] ^= 1;
            assert!(ec::over(ec::Krivka::P256, &q, &zly, &p[..32], &p[32..]).is_err());
        }
        assert!(podpis_ecdsa(&[0; 32], &[1; 32]).is_none(), "nulový kľúč");
        assert!(podpis_ecdsa(&[0xff; 32], &[1; 32]).is_none(), "kľúč ≥ n");
        // náhodné kľúče z FIPS 186-5 A.2.1 – podpis vždy prejde overením
        for i in 0..4 {
            let t = tajny_kluc(&bajty::<40>("podpis", i));
            let h = bajty::<32>("sprava", i);
            let p = podpis_ecdsa(&t, &h).unwrap();
            assert!(ec::over(ec::Krivka::P256, &verejny_kluc(&t), &h, &p[..32], &p[32..]).is_ok(), "{i}");
        }
    }
}
