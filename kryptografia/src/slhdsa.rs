//! Podpis **SLH-DSA-SHA2-128s** podľa **FIPS 205** (13. 8. 2024) – podpis postavený len na odtlačku SHA-256 (odolný aj
//! proti kvantovému počítaču; bezpečnosť stojí iba na vlastnostiach SHA-256, nie na teórii čísel).
//!
//! Len táto jedna sada parametrov (FIPS 205, tabuľka 2: n = 16, h = 63, d = 7, h′ = 9, a = 12, k = 14, w = 16,
//! m = 30) a len „čistý“ režim s kontextom (kap. 10.2, algoritmy 22 a 24). Verejný kľúč 32 B, tajný 64 B, podpis
//! 7 856 B. Podpisuje sa zriedka na počítači vlastníka (okolo sekundy), krabička len overuje (tisícky blokov
//! SHA-256, milisekundy).
//!
//! | Kapitola | Čo tu |
//! |---|---|
//! | 4.2, 11.2 | adresa skrátená na 22 bajtov ([`Adresa`]) |
//! | 11.2.1 | funkcie H_msg, PRF, PRF_msg, F, H, T_l nad SHA-256 ([`Odtlacky`]) |
//! | 5 | jednorazový podpis WOTS+ ([`Odtlacky::retaz`], [`wots_list`], [`wots_z_podpisu`]) |
//! | 6, 7 | strom XMSS a nadstrom (vetva a koreň naraz: [`strom`]) |
//! | 8 | les FORS |
//! | 9, 10 | kľúče, podpis, overenie |
//!
//! **Konštantný čas:** tajné sú len SK.seed a SK.prf a všetko, čo z nich vznikne pred zverejnením. Vstupujú iba do
//! SHA-256 (sčítanie, posuny, xor – bez tabuliek a skokov); indexy stromov, listov a dĺžky reťazí určuje odtlačok
//! správy a hodnota R, ktoré sú súčasťou podpisu, teda verejné. Poradie operácií ani prístupy do pamäte preto od
//! tajomstva nezávisia.
//!
//! **Kontrola po podpise:** hotový podpis sa pred vydaním overí verejným kľúčom – chyba výpočtu (pamäť, procesor) sa
//! nedostane von.

use crate::hmac::Hmac;
use crate::sha2::Sha256;
use crate::{Odtlacok, rovnake};

/// Dĺžka verejného kľúča: PK.seed ‖ PK.root.
pub const VEREJNY_B: usize = 2 * N;
/// Dĺžka tajného kľúča: SK.seed ‖ SK.prf ‖ PK.seed ‖ PK.root.
pub const TAJNY_B: usize = 4 * N;
/// Dĺžka podpisu: R ‖ SIG_FORS ‖ SIG_HT.
pub const PODPIS_B: usize = N * (1 + K * (1 + A) + H + D * DLZKA_WOTS);
/// Dĺžka semien pre tvorbu kľúčov: SK.seed ‖ SK.prf ‖ PK.seed.
pub const SEMENA_B: usize = 3 * N;
/// Dĺžka náhody pre jeden podpis (addrnd).
pub const NAHODA_B: usize = N;
/// Najdlhší kontext v bajtoch (jeho dĺžka je v podpisovanej správe v jednom bajte).
pub const KONTEXT_NAJVIAC_B: usize = 255;

// ---- parametre sady SLH-DSA-SHA2-128s (FIPS 205, tabuľka 2) ----

/// dĺžka uzla a semien v bajtoch
const N: usize = 16;
/// výška celého nadstromu
const H: usize = 63;
/// počet vrstiev nadstromu
const D: usize = 7;
/// výška jedného stromu XMSS (h′ = h / d)
const H_STROM: usize = H / D;
/// výška stromu FORS
const A: usize = 12;
/// počet stromov FORS
const K: usize = 14;
/// najvyššia hodnota číslice reťaze (w − 1, w = 2⁴)
const W1: u8 = 15;
/// číslice odtlačku (32) a kontrolného súčtu (3)
const DLZKA_WOTS_1: usize = 2 * N;
const DLZKA_WOTS_2: usize = 3;
const DLZKA_WOTS: usize = DLZKA_WOTS_1 + DLZKA_WOTS_2;
/// odtlačok správy H_msg: 21 B pre FORS, 7 B index stromu, 2 B index listu
const M_FORS: usize = (K * A).div_ceil(8);
const M_STROM: usize = (H - H_STROM).div_ceil(8);
const M_LIST: usize = H_STROM.div_ceil(8);
const M: usize = M_FORS + M_STROM + M_LIST;

const _: () = assert!(PODPIS_B == 7856 && M == 30 && VEREJNY_B == 32 && TAJNY_B == 64);

/// Uzol stromu, prvok reťaze, semeno – n bajtov.
type Uzol = [u8; N];

fn uzol(b: &[u8]) -> Uzol {
    let mut u = [0u8; N];
    u.copy_from_slice(&b[..N]);
    u
}

// ---- adresa (FIPS 205, 4.2 a skrátenie 11.2) ----

/// Druhy adries (4.2, tabuľka 1).
const WOTS_RETAZ: u8 = 0;
const WOTS_KLUC: u8 = 1;
const STROM: u8 = 2;
const FORS_STROM: u8 = 3;
const FORS_KORENE: u8 = 4;
const WOTS_TAJNY: u8 = 5;
const FORS_TAJNY: u8 = 6;

/// Skrátená adresa ADRSc (22 B): vrstva 1 B, strom 8 B, druh 1 B a tri slová po 4 B – pár kľúčov, reťaz (výška)
/// a poradie v reťazi (index uzla).
#[derive(Clone, Copy)]
struct Adresa([u8; 22]);

impl Adresa {
    fn nova(vrstva: usize, strom: u64) -> Adresa {
        let mut a = [0u8; 22];
        a[0] = vrstva as u8;
        a[1..9].copy_from_slice(&strom.to_be_bytes());
        Adresa(a)
    }

    /// Tá istá vrstva a strom, iný druh a tri slová za ním.
    fn druh(&self, druh: u8, par: u32, vyska: u32, index: u32) -> Adresa {
        let mut a = self.0;
        a[9] = druh;
        a[10..14].copy_from_slice(&par.to_be_bytes());
        a[14..18].copy_from_slice(&vyska.to_be_bytes());
        a[18..22].copy_from_slice(&index.to_be_bytes());
        Adresa(a)
    }

    /// Posledné slovo (poradie v reťazi, index uzla).
    fn index(&mut self, i: u32) {
        self.0[18..22].copy_from_slice(&i.to_be_bytes());
    }
}

// ---- funkcie nad SHA-256 (FIPS 205, 11.2.1) ----

/// Stav SHA-256 po prvom bloku PK.seed ‖ 0⁴⁸ – spoločný začiatok PRF, F, H aj T_l; počíta sa raz.
struct Odtlacky {
    stav: [u32; 8],
}

impl Odtlacky {
    fn nove(pk_seed: &Uzol) -> Odtlacky {
        let mut blok = [0u8; 64];
        blok[..N].copy_from_slice(pk_seed);
        let mut stav = Sha256::POCIATOK;
        Sha256::spracuj(&mut stav, &blok);
        Odtlacky { stav }
    }

    /// Trunc_n(SHA-256(PK.seed ‖ 0⁴⁸ ‖ ADRSc ‖ údaje)): F (16 B), H (32 B), T_l (l · 16 B) aj PRF (SK.seed).
    fn t(&self, a: &Adresa, udaje: &[u8]) -> Uzol {
        let mut h = self.stav;
        let mut blok = [0u8; 64];
        blok[..22].copy_from_slice(&a.0);
        let mut v_bloku = 22;
        let mut d = udaje;
        while v_bloku + d.len() >= 64 {
            let (teraz, potom) = d.split_at(64 - v_bloku);
            blok[v_bloku..].copy_from_slice(teraz);
            Sha256::spracuj(&mut h, &blok);
            blok = [0; 64];
            v_bloku = 0;
            d = potom;
        }
        blok[v_bloku..v_bloku + d.len()].copy_from_slice(d);
        v_bloku += d.len();
        // doplnenie FIPS 180-4, 5.1.1: bit 1, nuly, dĺžka v bitoch
        blok[v_bloku] = 0x80;
        if v_bloku >= 56 {
            Sha256::spracuj(&mut h, &blok);
            blok = [0; 64];
        }
        let bity = 8 * (64 + 22 + udaje.len()) as u64;
        blok[56..].copy_from_slice(&bity.to_be_bytes());
        Sha256::spracuj(&mut h, &blok);
        let mut v = [0u8; N];
        for (c, s) in v.chunks_exact_mut(4).zip(h) {
            c.copy_from_slice(&s.to_be_bytes());
        }
        v
    }

    /// H: rodič dvoch uzlov.
    fn rodic(&self, a: &Adresa, lavy: &Uzol, pravy: &Uzol) -> Uzol {
        let mut d = [0u8; 2 * N];
        d[..N].copy_from_slice(lavy);
        d[N..].copy_from_slice(pravy);
        self.t(a, &d)
    }

    /// Reťaz WOTS+ (5, algoritmus 5): `kroky` použití F od polohy `od`.
    fn retaz(&self, x: &Uzol, od: u8, kroky: u8, a: &mut Adresa) -> Uzol {
        let mut v = *x;
        for j in od..od + kroky {
            a.index(j.into());
            v = self.t(a, &v);
        }
        v
    }
}

/// H_msg (11.2.1): MGF1-SHA-256(R ‖ PK.seed ‖ SHA-256(R ‖ PK.seed ‖ PK.root ‖ M), 30) – stačí jeden blok MGF1.
fn odtlacok_spravy(r: &[u8], verejny: &[u8], sprava: &[&[u8]]) -> [u8; M] {
    let mut h = Sha256::novy();
    h.pridaj(r);
    h.pridaj(verejny);
    for c in sprava {
        h.pridaj(c);
    }
    let vnutorny = h.hotovo();
    let mut h = Sha256::novy();
    h.pridaj(r);
    h.pridaj(&verejny[..N]);
    h.pridaj(&vnutorny);
    h.pridaj(&[0; 4]);
    let mut v = [0u8; M];
    v.copy_from_slice(&h.hotovo()[..M]);
    v
}

/// Číslo vo veľkom endiane (toInt, algoritmus 2).
fn cislo(b: &[u8]) -> u64 {
    b.iter().fold(0, |s, &x| (s << 8) | u64::from(x))
}

/// Rozdelenie odtlačku správy (algoritmy 19 a 20): indexy listov FORS, index stromu a index listu.
fn rozdel(m: &[u8; M]) -> ([u32; K], u64, u32) {
    // base_2ᵇ s b = 12 (algoritmus 4): bity od najvyššieho
    let indexy = std::array::from_fn(|i| {
        let bit = i * A;
        let tri = cislo(&[m[bit / 8], m[bit / 8 + 1]]) as u32;
        (tri >> (16 - A - bit % 8)) & ((1 << A) - 1)
    });
    let strom = cislo(&m[M_FORS..M_FORS + M_STROM]) & ((1 << (H - H_STROM)) - 1);
    let list = cislo(&m[M_FORS + M_STROM..]) as u32 & ((1 << H_STROM) - 1);
    (indexy, strom, list)
}

// ---- WOTS+ (kap. 5) ----

/// Číslice správy a kontrolného súčtu (algoritmus 7, riadky 1–7): 32 polbajtov a súčet doplnkov v troch čísliciach.
fn cislice(m: &Uzol) -> [u8; DLZKA_WOTS] {
    let mut c = [0u8; DLZKA_WOTS];
    for (i, b) in m.iter().enumerate() {
        c[2 * i] = b >> 4;
        c[2 * i + 1] = b & 15;
    }
    let sucet: u16 = c[..DLZKA_WOTS_1].iter().map(|&x| u16::from(W1 - x)).sum();
    for i in 0..DLZKA_WOTS_2 {
        c[DLZKA_WOTS_1 + i] = ((sucet >> (4 * (DLZKA_WOTS_2 - 1 - i))) & 15) as u8;
    }
    c
}

/// Tajný začiatok reťaze `i` páru `par` (PRF, algoritmus 6 riadky 4–5).
fn wots_tajny(o: &Odtlacky, sk_seed: &Uzol, a: &Adresa, par: u32, i: usize) -> Uzol {
    o.t(&a.druh(WOTS_TAJNY, par, i as u32, 0), sk_seed)
}

/// Verejný kľúč WOTS+ páru `par` = list stromu XMSS (algoritmus 6).
fn wots_list(o: &Odtlacky, sk_seed: &Uzol, a: &Adresa, par: u32) -> Uzol {
    let mut konce = [0u8; DLZKA_WOTS * N];
    for (i, k) in konce.chunks_exact_mut(N).enumerate() {
        let mut b = a.druh(WOTS_RETAZ, par, i as u32, 0);
        k.copy_from_slice(&o.retaz(&wots_tajny(o, sk_seed, a, par, i), 0, W1, &mut b));
    }
    o.t(&a.druh(WOTS_KLUC, par, 0, 0), &konce)
}

/// Podpis WOTS+ uzla `m` párom `par` (algoritmus 7).
fn wots_podpis(o: &Odtlacky, sk_seed: &Uzol, a: &Adresa, par: u32, m: &Uzol, von: &mut Vec<u8>) {
    for (i, c) in cislice(m).into_iter().enumerate() {
        let mut b = a.druh(WOTS_RETAZ, par, i as u32, 0);
        von.extend(o.retaz(&wots_tajny(o, sk_seed, a, par, i), 0, c, &mut b));
    }
}

/// Verejný kľúč WOTS+ z podpisu (algoritmus 8) – dokončí reťaze.
fn wots_z_podpisu(o: &Odtlacky, a: &Adresa, par: u32, m: &Uzol, podpis: &[u8]) -> Uzol {
    let mut konce = [0u8; DLZKA_WOTS * N];
    for (i, c) in cislice(m).into_iter().enumerate() {
        let mut b = a.druh(WOTS_RETAZ, par, i as u32, 0);
        let kus = i * N..(i + 1) * N;
        konce[kus.clone()].copy_from_slice(&o.retaz(&uzol(&podpis[kus]), c, W1 - c, &mut b));
    }
    o.t(&a.druh(WOTS_KLUC, par, 0, 0), &konce)
}

// ---- stromy (kap. 6 a 8) ----

/// Koreň stromu nad listami `uzly` a overovacia vetva listu `list` (algoritmy 9, 10 a 15, 16 – celý strom po
/// vrstvách namiesto opakovaného výpočtu podstromov). `prvy` je index prvého listu (FORS čísluje listy cez všetky
/// stromy), `adresa(výška, index)` dá adresu uzla.
fn strom(
    o: &Odtlacky,
    mut uzly: Vec<Uzol>,
    list: u32,
    prvy: u32,
    adresa: impl Fn(u32, u32) -> Adresa,
) -> (Uzol, Vec<Uzol>) {
    let mut vetva = Vec::new();
    let (mut j, mut zaciatok, mut vyska) = (list as usize, prvy, 0);
    while uzly.len() > 1 {
        vetva.push(uzly[j ^ 1]);
        j /= 2;
        zaciatok /= 2;
        vyska += 1;
        uzly = uzly
            .chunks_exact(2)
            .enumerate()
            .map(|(i, d)| o.rodic(&adresa(vyska, zaciatok + i as u32), &d[0], &d[1]))
            .collect();
    }
    (uzly[0], vetva)
}

/// Koreň z listu a jeho overovacej vetvy (algoritmy 11 a 17).
fn koren_z_vetvy(
    o: &Odtlacky,
    list: Uzol,
    mut index: u32,
    vetva: &[u8],
    adresa: impl Fn(u32, u32) -> Adresa,
) -> Uzol {
    let mut u = list;
    for (v, sused) in vetva.chunks_exact(N).enumerate() {
        let vlavo = index & 1 == 0;
        index /= 2;
        let a = adresa(v as u32 + 1, index);
        let s = uzol(sused);
        u = if vlavo { o.rodic(&a, &u, &s) } else { o.rodic(&a, &s, &u) };
    }
    u
}

/// Koreň stromu XMSS na adrese `a` (vrstva, strom) a overovacia vetva listu `list`.
fn xmss_strom(o: &Odtlacky, sk_seed: &Uzol, a: &Adresa, list: u32) -> (Uzol, Vec<Uzol>) {
    let listy = (0..1u32 << H_STROM).map(|i| wots_list(o, sk_seed, a, i)).collect();
    strom(o, listy, list, 0, |v, i| a.druh(STROM, 0, v, i))
}

// ---- kľúče (kap. 9.1, 10.1) ----

/// Koreň nadstromu PK.root – jediný strom najvyššej vrstvy (algoritmus 18).
fn vrchol(sk_seed: &Uzol, pk_seed: &Uzol) -> Uzol {
    xmss_strom(&Odtlacky::nove(pk_seed), sk_seed, &Adresa::nova(D - 1, 0), 0).0
}

/// Pár kľúčov zo semien SK.seed ‖ SK.prf ‖ PK.seed (algoritmus 18; semená musia byť náhodné zo systému) →
/// (tajný kľúč, verejný kľúč).
pub fn kluce_zo_semien(semena: &[u8; SEMENA_B]) -> ([u8; TAJNY_B], [u8; VEREJNY_B]) {
    let pk_seed = uzol(&semena[2 * N..]);
    let koren = vrchol(&uzol(semena), &pk_seed);
    let mut tajny = [0u8; TAJNY_B];
    tajny[..SEMENA_B].copy_from_slice(semena);
    tajny[SEMENA_B..].copy_from_slice(&koren);
    let mut verejny = [0u8; VEREJNY_B];
    verejny.copy_from_slice(&tajny[2 * N..]);
    (tajny, verejny)
}

/// Verejný kľúč z tajného – prepočíta koreň; `None`, ak uložený koreň k semenám nepatrí (poškodený súbor).
pub fn verejny_kluc(tajny: &[u8; TAJNY_B]) -> Option<[u8; VEREJNY_B]> {
    let mut semena = [0u8; SEMENA_B];
    semena.copy_from_slice(&tajny[..SEMENA_B]);
    let (t, v) = kluce_zo_semien(&semena);
    rovnake(&t, tajny).then_some(v)
}

// ---- podpis a overenie (kap. 9.2, 9.3, 10.2) ----

/// Začiatok správy M′ v čistom režime: 0x00 ‖ dĺžka kontextu ‖ kontext (algoritmy 22 a 24).
fn predpona(kontext: &[u8]) -> Option<Vec<u8>> {
    let dlzka = u8::try_from(kontext.len()).ok()?;
    let mut v = vec![0, dlzka];
    v.extend_from_slice(kontext);
    Some(v)
}

/// Podpis správy s kontextom (algoritmus 22). `nahoda` = 16 náhodných bajtov zo systému (predvolený režim normy);
/// `None` = deterministický podpis – len pre skúšobné vzory. Výsledok sa pred vydaním overí.
///
/// `None` pre kontext dlhší ako 255 B alebo keď kontrola podpisu neprejde (poškodený kľúč, chyba výpočtu).
pub fn podpis(
    tajny: &[u8; TAJNY_B],
    kontext: &[u8],
    sprava: &[u8],
    nahoda: Option<&[u8; NAHODA_B]>,
) -> Option<Vec<u8>> {
    podpis_vnutorny(tajny, &[&predpona(kontext)?, sprava], nahoda)
}

/// Overí podpis správy s kontextom (algoritmus 24). Iná dĺžka kľúča, podpisu alebo pridlhý kontext = neplatný.
pub fn over(verejny: &[u8], kontext: &[u8], sprava: &[u8], podpis: &[u8]) -> bool {
    predpona(kontext).is_some_and(|p| over_vnutorny(verejny, &[&p, sprava], podpis))
}

/// slh_sign_internal (algoritmus 19); správa po kúskoch.
fn podpis_vnutorny(
    tajny: &[u8; TAJNY_B],
    sprava: &[&[u8]],
    nahoda: Option<&[u8; NAHODA_B]>,
) -> Option<Vec<u8>> {
    let (sk_seed, sk_prf, pk_seed) = (uzol(tajny), &tajny[N..2 * N], uzol(&tajny[2 * N..]));
    let verejny = &tajny[2 * N..];
    let o = Odtlacky::nove(&pk_seed);
    let mut von = Vec::with_capacity(PODPIS_B);
    // R = PRF_msg(SK.prf, opt_rand, M) = Trunc_n(HMAC-SHA-256)
    let mut h = Hmac::<Sha256>::novy(sk_prf);
    h.pridaj(nahoda.unwrap_or(&pk_seed));
    for c in sprava {
        h.pridaj(c);
    }
    von.extend_from_slice(&h.hotovo()[..N]);
    let (indexy, mut strom_i, mut list) = rozdel(&odtlacok_spravy(&von, verejny, sprava));

    // les FORS (algoritmus 16) a jeho verejný kľúč
    let a = Adresa::nova(0, strom_i);
    let mut korene = [0u8; K * N];
    for (i, (&index, k)) in indexy.iter().zip(korene.chunks_exact_mut(N)).enumerate() {
        let prvy = (i as u32) << A;
        let tajna = |j: u32| o.t(&a.druh(FORS_TAJNY, list, 0, prvy + j), &sk_seed);
        von.extend(tajna(index));
        let listy = (0..1u32 << A).map(|j| o.t(&a.druh(FORS_STROM, list, 0, prvy + j), &tajna(j))).collect();
        let (koren, vetva) = strom(&o, listy, index, prvy, |v, i| a.druh(FORS_STROM, list, v, i));
        von.extend(vetva.concat());
        k.copy_from_slice(&koren);
    }
    let mut m = o.t(&a.druh(FORS_KORENE, list, 0, 0), &korene);

    // nadstrom (algoritmus 12): každá vrstva podpíše koreň stromu pod sebou
    for vrstva in 0..D {
        let a = Adresa::nova(vrstva, strom_i);
        wots_podpis(&o, &sk_seed, &a, list, &m, &mut von);
        let (koren, vetva) = xmss_strom(&o, &sk_seed, &a, list);
        von.extend(vetva.concat());
        m = koren;
        list = (strom_i & ((1 << H_STROM) - 1)) as u32;
        strom_i >>= H_STROM;
    }
    // kontrola po podpise – chybný výpočet nevydá nič
    over_vnutorny(verejny, sprava, &von).then_some(von)
}

/// slh_verify_internal (algoritmus 20); správa po kúskoch.
fn over_vnutorny(verejny: &[u8], sprava: &[&[u8]], podpis: &[u8]) -> bool {
    if verejny.len() != VEREJNY_B || podpis.len() != PODPIS_B {
        return false;
    }
    let o = Odtlacky::nove(&uzol(verejny));
    let (r, zvysok) = podpis.split_at(N);
    let (fors, nadstrom) = zvysok.split_at(K * (1 + A) * N);
    let (indexy, mut strom_i, mut list) = rozdel(&odtlacok_spravy(r, verejny, sprava));

    // verejný kľúč FORS z podpisu (algoritmus 17)
    let a = Adresa::nova(0, strom_i);
    let mut korene = [0u8; K * N];
    for (i, (cast, k)) in fors.chunks_exact((1 + A) * N).zip(korene.chunks_exact_mut(N)).enumerate() {
        let index = ((i as u32) << A) + indexy[i];
        let l = o.t(&a.druh(FORS_STROM, list, 0, index), &cast[..N]);
        k.copy_from_slice(&koren_z_vetvy(&o, l, index, &cast[N..], |v, i| a.druh(FORS_STROM, list, v, i)));
    }
    let mut m = o.t(&a.druh(FORS_KORENE, list, 0, 0), &korene);

    // nadstrom (algoritmus 13)
    for (vrstva, cast) in nadstrom.chunks_exact((DLZKA_WOTS + H_STROM) * N).enumerate() {
        let a = Adresa::nova(vrstva, strom_i);
        let (wots, vetva) = cast.split_at(DLZKA_WOTS * N);
        let l = wots_z_podpisu(&o, &a, list, &m, wots);
        m = koren_z_vetvy(&o, l, list, vetva, |v, i| a.druh(STROM, 0, v, i));
        list = (strom_i & ((1 << H_STROM) - 1)) as u32;
        strom_i >>= H_STROM;
    }
    rovnake(&m, &verejny[N..])
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Verejné skúšobné semená (nie kľúč vydavateľa).
    fn par(i: u8) -> ([u8; TAJNY_B], [u8; VEREJNY_B]) {
        kluce_zo_semien(&std::array::from_fn(|j| (j as u8).wrapping_mul(29).wrapping_add(i)))
    }

    /// Rozdelenie odtlačku: 14 × 12 bitov od najvyššieho, 54 bitov index stromu, 9 bitov index listu.
    #[test]
    fn rozdelenie_odtlacku() {
        let mut m = [0u8; M];
        m[..3].copy_from_slice(&[0x12, 0x3a, 0xbc]);
        m[18..21].copy_from_slice(&[0xff, 0xf0, 0x01]);
        m[21..28].copy_from_slice(&[0xff; 7]);
        m[28..].copy_from_slice(&[0xff, 0x05]);
        let (i, strom, list) = rozdel(&m);
        assert_eq!((i[0], i[1], i[2], i[12], i[13]), (0x123, 0xabc, 0, 0xfff, 0x001));
        assert_eq!((strom, list), ((1 << 54) - 1, 0x105));
    }

    /// Číslice WOTS+: súčet doplnkov pre samé nuly je 32 · 15 = 480 = 0x1e0, pre samé 0xf nula.
    #[test]
    fn kontrolny_sucet() {
        assert_eq!(cislice(&[0; N])[DLZKA_WOTS_1..], [1, 14, 0]);
        assert_eq!(cislice(&[0xff; N])[DLZKA_WOTS_1..], [0, 0, 0]);
        assert_eq!(cislice(&[0x5a; N])[..2], [5, 10]);
    }

    /// Rýchla cesta odtlačkov (rozpočítaný stav, vlastné doplnenie) = obyčajný SHA-256 celej správy.
    #[test]
    fn odtlacky_ako_sha256() {
        let seed = [7u8; N];
        let o = Odtlacky::nove(&seed);
        let a = Adresa::nova(3, 0x0102_0304_0506).druh(FORS_STROM, 9, 8, 7);
        for l in [0, 16, 32, 33, 34, 41, 42, 43, 97, 98, 106, K * N, DLZKA_WOTS * N] {
            let d: Vec<u8> = (0..l).map(|i| i as u8).collect();
            let celok = [&seed[..], &[0; 48], &a.0, &d].concat();
            assert_eq!(o.t(&a, &d).to_vec(), Sha256::z(&celok)[..N], "dĺžka {l}");
        }
    }

    /// Zlé prípady: zmenený bit v každej časti podpisu, iná správa, kontext, kľúč a dĺžka; poškodený tajný kľúč.
    #[test]
    fn zle_podpisy() {
        let (sk, pk) = par(1);
        let p = podpis(&sk, b"kontext", b"sprava", Some(&[5; N])).unwrap();
        assert_eq!(p.len(), PODPIS_B);
        assert!(over(&pk, b"kontext", b"sprava", &p));
        // R, tajný prvok a vetva FORS, reťaz a vetva prvej aj poslednej vrstvy, posledný bajt
        let prva = N * (1 + K * (1 + A));
        let vrstva = N * (DLZKA_WOTS + H_STROM);
        let miesta =
            [0, N, 2 * N, prva - 1, prva, prva + N * DLZKA_WOTS, PODPIS_B - vrstva, PODPIS_B - H_STROM * N];
        for i in miesta.into_iter().chain([PODPIS_B - 1]) {
            let mut zly = p.clone();
            zly[i] ^= 0x10;
            assert!(!over(&pk, b"kontext", b"sprava", &zly), "zmenený bajt {i}");
        }
        assert!(!over(&pk, b"kontexu", b"sprava", &p), "iný kontext");
        assert!(!over(&pk, b"kontex", b"tsprava", &p), "posunutá hranica kontextu");
        assert!(!over(&pk, b"kontext", b"sprave", &p), "iná správa");
        assert!(!over(&par(2).1, b"kontext", b"sprava", &p), "iný kľúč");
        for zly in [&p[..PODPIS_B - 1], &p[..PODPIS_B - N], &[&p[..], &[0]].concat(), &[]] {
            assert!(!over(&pk, b"kontext", b"sprava", zly), "dĺžka {}", zly.len());
        }
        assert!(!over(&pk[..31], b"kontext", b"sprava", &p) && !over(&[], b"kontext", b"sprava", &p));
        // kontext dlhší ako 255 B
        assert!(podpis(&sk, &[1; 256], b"", None).is_none() && !over(&pk, &[1; 256], b"", &p));
        // koreň nepatrí k semenám → kontrola po podpise nič nevydá
        assert_eq!(verejny_kluc(&sk), Some(pk));
        let mut zly = sk;
        zly[TAJNY_B - 1] ^= 1;
        assert!(verejny_kluc(&zly).is_none());
        assert!(podpis(&zly, b"kontext", b"sprava", None).is_none());
    }

    /// Časy na tomto stroji: `cargo test --release -p orchidea-kryptografia cas_slhdsa -- --nocapture`.
    #[test]
    fn cas_slhdsa() {
        let t = std::time::Instant::now();
        let (sk, pk) = par(3);
        let kluce = t.elapsed();
        let t = std::time::Instant::now();
        let p = podpis(&sk, b"cas", &[0; 2000], Some(&[1; N])).unwrap();
        let podpis_t = t.elapsed();
        let t = std::time::Instant::now();
        for _ in 0..20 {
            assert!(over(&pk, b"cas", &[0; 2000], &p));
        }
        println!("SLH-DSA-SHA2-128s: kľúče {kluce:?}, podpis {podpis_t:?}, overenie {:?}", t.elapsed() / 20);
    }
}
