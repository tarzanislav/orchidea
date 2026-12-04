//! Skúšky nástrojov spektra: presné hodnoty malých prípadov, kodér podľa T403 (kvantovanie, M/S, TNS
//! mriežkovým filtrom) → dekodér → pôvodné hodnoty, stabilita PARCOR a odolnosť proti náhodným vstupom
//! (vlastný generátor LCG). Kodér je len tu – v knižnici nie je.

use super::tns::{MAX_RAD, filtruj, index_koeficientu, lpc_filtra, parcor, parcor_na_lpc};
use super::*;
use crate::banka::DLZKA_RAMCA;
use orchidea_jadro::matematika;

/// Vlastný generátor pre skúšky (LCG 64 bitov, Knuthov MMIX: `6364136223846793005·x + 1442695040888963407`).
struct Lcg(u64);

impl Lcg {
    fn dalsie(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 32) as u32
    }
    /// Celé číslo v `[0, n)`.
    fn pod(&mut self, n: u32) -> u32 {
        ((self.dalsie() as u64 * n as u64) >> 32) as u32
    }
    /// Rovnomerne v `[od, po)`.
    fn v_rozsahu(&mut self, od: f64, po: f64) -> f64 {
        od + (po - od) * (self.dalsie() as f64 / 4_294_967_296.0)
    }
}

/// Syntetické hranice pásiem (tabuľky prídu z N2203): šírky 4, 8, 16, 32 … až po `dlzka`.
fn hranice(dlzka: u16) -> Vec<u16> {
    let mut h = vec![0u16];
    let mut sirka = 4u16;
    while *h.last().unwrap() < dlzka {
        let dalsia = (*h.last().unwrap() + sirka).min(dlzka);
        h.push(dalsia);
        if h.len() % 8 == 0 {
            sirka *= 2;
        }
    }
    h
}

fn nove_spektrum() -> Box<[f32; DLZKA_RAMCA]> {
    Box::new([0.0; DLZKA_RAMCA])
}

/// Arkussínus pre kodér v skúškach – polením intervalu (deterministické, bez knižnice).
fn arkussinus(k: f64) -> f64 {
    let (mut a, mut b) = (-core::f64::consts::FRAC_PI_2, core::f64::consts::FRAC_PI_2);
    for _ in 0..80 {
        let c = 0.5 * (a + b);
        if matematika::sin(c) < k {
            a = c;
        } else {
            b = c;
        }
    }
    0.5 * (a + b)
}

fn relativna_chyba(a: &[f32], b: &[f64]) -> f64 {
    let vrchol = b.iter().fold(0.0f64, |m, &v| m.max(v.abs()));
    let chyba = a.iter().zip(b).fold(0.0f64, |m, (&x, &y)| m.max((x as f64 - y).abs()));
    chyba / vrchol.max(1e-30)
}

// ───────────────────────────── rozloženie ─────────────────────────────

#[test]
fn rozlozenie_overi_hranice_a_skupiny() {
    assert_eq!(Rozlozenie::dlhe(&[], 0), Err(ChybaSpektra::ZleHranice));
    assert_eq!(Rozlozenie::dlhe(&[0, 8, 4], 1), Err(ChybaSpektra::ZleHranice));
    assert_eq!(Rozlozenie::dlhe(&[0, 1025], 1), Err(ChybaSpektra::ZleHranice));
    assert!(Rozlozenie::dlhe(&[0, 1024], 1).is_ok());
    assert!(Rozlozenie::dlhe(&[0], 0).is_ok_and(|r| r.pocet_pasiem() == 0 && r.pocet_udajov() == 0));
    assert_eq!(Rozlozenie::dlhe(&[0, 4, 8], 3), Err(ChybaSpektra::ZleMaxSfb { max_sfb: 3, hranica: 2 }));
    // celá tabuľka, max_sfb a krok polí syntaxe 8 × 51
    let r = Rozlozenie::dlhe(&[0, 4, 8, 16], 2).unwrap();
    assert_eq!(
        (r.hranice(), r.tabulka(), r.pocet_pasiem(), r.pocet_pasiem_okna()),
        (&[0, 4, 8][..], &[0, 4, 8, 16][..], 2, 3)
    );
    assert_eq!(r.s_krokom(1), Err(ChybaSpektra::ZleMaxSfb { max_sfb: 2, hranica: 1 }));
    assert!(r.s_krokom(51).is_ok_and(|r| r.krok() == 51 && r.pocet_udajov() == 2 && r.index(0, 1) == 1));
    let kratke = SkupinyOkien::kratke(&[3, 1, 4]).unwrap();
    assert_eq!(Rozlozenie::nove(kratke, &[0, 4, 129], 2), Err(ChybaSpektra::ZleHranice));
    assert!(Rozlozenie::nove(kratke, &[0, 4, 128], 2).is_ok_and(|r| r.pocet_udajov() == 6));
    let r = Rozlozenie::nove(kratke, &[0, 4, 128], 2).unwrap().s_krokom(51).unwrap();
    assert_eq!((r.pocet_udajov(), r.index(2, 1)), (2 * 51 + 2, 103));
    assert_eq!(
        SkupinyOkien::pre_sekvenciu(crate::banka::SekvenciaOkien::OsemKratkych, &[3, 1, 4]),
        Ok(kratke)
    );
    for s in [
        crate::banka::SekvenciaOkien::LenDlhe,
        crate::banka::SekvenciaOkien::DlheStart,
        crate::banka::SekvenciaOkien::DlheStop,
    ] {
        assert_eq!(SkupinyOkien::pre_sekvenciu(s, &[]), Ok(SkupinyOkien::dlhe()));
    }
    assert_eq!(SkupinyOkien::kratke(&[]), Err(ChybaSpektra::ZleSkupiny));
    assert_eq!(SkupinyOkien::kratke(&[4, 3]), Err(ChybaSpektra::ZleSkupiny));
    assert_eq!(SkupinyOkien::kratke(&[4, 0, 4]), Err(ChybaSpektra::ZleSkupiny));
    assert_eq!(SkupinyOkien::kratke(&[1; 9]), Err(ChybaSpektra::ZleSkupiny));
    assert_eq!(SkupinyOkien::kratke(&[1; 8]), Ok(SkupinyOkien::osem_samostatnych()));
    assert_eq!(kratke.dlzky(), &[3, 1, 4]);
    assert_eq!((kratke.pocet_okien(), kratke.dlzka_okna()), (8, 128));
    let dlhe = SkupinyOkien::dlhe();
    assert_eq!((dlhe.pocet(), dlhe.pocet_okien(), dlhe.dlzka_okna(), dlhe.su_kratke()), (1, 1, 1024, false));
}

#[test]
fn pasma_pokryju_kazdy_koeficient_raz() {
    for (skupiny, dlzka) in [
        (SkupinyOkien::dlhe(), 1024),
        (SkupinyOkien::kratke(&[2, 5, 1]).unwrap(), 128),
        (SkupinyOkien::osem_samostatnych(), 128),
    ] {
        let h = hranice(dlzka);
        let r = Rozlozenie::nove(skupiny, &h, h.len() - 1).unwrap();
        let mut pocty = [0u8; DLZKA_RAMCA];
        let mut indexy = Vec::new();
        r.pre_kazde(|i, rozsah| {
            indexy.push(i);
            for k in rozsah {
                pocty[k] += 1;
            }
        });
        assert!(pocty.iter().all(|&p| p == 1), "každý koeficient práve raz");
        // index údaju = skupina · max_sfb + pásmo, okná skupiny opakujú tie isté indexy
        let mut ocakavane = Vec::new();
        for (g, &n) in skupiny.dlzky().iter().enumerate() {
            for _ in 0..n {
                ocakavane.extend((0..r.pocet_pasiem()).map(|b| g * r.pocet_pasiem() + b));
            }
        }
        assert_eq!(indexy, ocakavane);
    }
}

#[test]
fn knihy_na_druh_pasma() {
    assert_eq!(Pasmo::z_knihy(0, 77), Some(Pasmo::Nulove));
    assert_eq!(Pasmo::z_knihy(1, 77), Some(Pasmo::Normalne { sf: 77 }));
    assert_eq!(Pasmo::z_knihy(11, -3), Some(Pasmo::Normalne { sf: -3 }));
    assert_eq!(Pasmo::z_knihy(12, 0), None);
    assert_eq!(Pasmo::z_knihy(13, 90), Some(Pasmo::Sum { energia: 90 }));
    assert_eq!(Pasmo::z_knihy(14, 5), Some(Pasmo::Intenzita { poloha: 5, protifaza: true }));
    assert_eq!(Pasmo::z_knihy(15, -5), Some(Pasmo::Intenzita { poloha: -5, protifaza: false }));
    assert_eq!(Pasmo::z_knihy(16, 0), None);
}

#[test]
fn pasma_z_poli_syntaxe_8_x_51() {
    // polia syntaxe [8 × 51]: kniha a hodnota po skupine a pásme; mimo max_sfb smie byť čokoľvek
    let skupiny = SkupinyOkien::kratke(&[5, 3]).unwrap();
    let h = hranice(128);
    let r = Rozlozenie::nove(skupiny, &h, 4).unwrap().s_krokom(51).unwrap();
    let mut knihy = [12u8; 8 * 51];
    let mut hodnoty = [0i16; 8 * 51];
    for (b, (k, v)) in [(0u8, 0i16), (11, 120), (13, 95), (15, -3)].into_iter().enumerate() {
        for g in 0..2 {
            knihy[r.index(g, b)] = k;
            hodnoty[r.index(g, b)] = v + g as i16;
        }
    }
    let mut pasma = [Pasmo::Nulove; 8 * 51];
    pasma_z_knih(&r, &knihy, &hodnoty, &mut pasma).unwrap();
    assert_eq!(
        &pasma[51..55],
        &[
            Pasmo::Nulove,
            Pasmo::Normalne { sf: 121 },
            Pasmo::Sum { energia: 96 },
            Pasmo::Intenzita { poloha: -2, protifaza: false }
        ]
    );
    assert_eq!(pasma[4], Pasmo::Nulove, "mimo max_sfb sa nemení");
    knihy[r.index(1, 3)] = 12;
    assert_eq!(pasma_z_knih(&r, &knihy, &hodnoty, &mut pasma), Err(ChybaSpektra::ZlaKniha(12)));
    assert_eq!(
        pasma_z_knih(&r, &knihy[..50], &hodnoty, &mut pasma),
        Err(ChybaSpektra::KratkePole { ocakavane: 55, skutocne: 50 })
    );
}

#[test]
fn krok_poli_nemeni_vysledok() {
    // rovnaké údaje v kompaktnom poli (krok max_sfb) a v poli 8 × 51 → bitovo rovnaký výsledok
    let mut lcg = Lcg(77);
    let skupiny = SkupinyOkien::kratke(&[2, 3, 3]).unwrap();
    let h = hranice(128);
    let max_sfb = h.len() - 3;
    let kompakt = Rozlozenie::nove(skupiny, &h, max_sfb).unwrap();
    let siroke = kompakt.s_krokom(51).unwrap();
    let mut pk = vec![Pasmo::Nulove; kompakt.pocet_udajov()];
    let mut ps = vec![Pasmo::Nulove; 8 * 51];
    let mut pp = vec![Pasmo::Nulove; 8 * 51];
    let mut ms_k = vec![false; kompakt.pocet_udajov()];
    let mut ms_s = vec![false; 8 * 51];
    for g in 0..3 {
        for b in 0..max_sfb {
            let pasmo = nahodne_pasmo(&mut lcg, true);
            pk[kompakt.index(g, b)] = pasmo;
            ps[siroke.index(g, b)] = pasmo;
            let bit = lcg.pod(2) == 0;
            ms_k[kompakt.index(g, b)] = bit;
            ms_s[siroke.index(g, b)] = bit;
            pp[siroke.index(g, b)] = Pasmo::Sum { energia: 100 };
        }
    }
    let ppk: Vec<Pasmo> = pk.iter().map(|_| Pasmo::Sum { energia: 100 }).collect();
    let mut q = Box::new([0i32; DLZKA_RAMCA]);
    for v in q.iter_mut() {
        *v = lcg.pod(41) as i32 - 20;
    }
    let mut vysledky = Vec::new();
    for (r, pasma, prave, ms) in [(&kompakt, &pk, &ppk, &ms_k), (&siroke, &ps, &pp, &ms_s)] {
        let (mut l, mut p) = (nove_spektrum(), nove_spektrum());
        let (mut gl, mut gp) = (GeneratorSumu::pre_kanal(0), GeneratorSumu::pre_kanal(1));
        inverzne_kvantuj(&q, r, pasma, &mut l).unwrap();
        dopln_sum_par(&mut l, &mut p, r, pasma, prave, MsMaska::Pasma(ms), &mut gl, &mut gp).unwrap();
        stereo(&mut l, &mut p, r, pasma, prave, MsMaska::Pasma(ms)).unwrap();
        vysledky.push((l, p));
    }
    assert_eq!(vysledky[0], vysledky[1]);
}

// ───────────────────────────── inverzná kvantizácia ─────────────────────────────

#[test]
fn mocnina_stvrtiny_je_presna() {
    assert_eq!(mocnina_stvrtiny(0), 1.0);
    assert_eq!(mocnina_stvrtiny(4), 2.0);
    assert_eq!(mocnina_stvrtiny(-4), 0.5);
    assert_eq!(mocnina_stvrtiny(2), core::f32::consts::SQRT_2);
    assert_eq!(mocnina_stvrtiny(-2), core::f32::consts::FRAC_1_SQRT_2);
    assert!((mocnina_stvrtiny(1) as f64 - 1.189_207_115_002_721).abs() < 1e-7);
    assert!((mocnina_stvrtiny(3) as f64 - 1.681_792_830_507_429).abs() < 1e-7);
    assert_eq!(mocnina_stvrtiny_f64(1), 1.189_207_115_002_721);
    assert_eq!(mocnina_stvrtiny(400), (1u128 << 100) as f32);
    assert_eq!(mocnina_stvrtiny(-596), f32::from_bits(1), "2⁻¹⁴⁹ – najmenšie subnormálne f32");
    assert_eq!(mocnina_stvrtiny(-700), 0.0);
    assert_eq!(mocnina_stvrtiny(i32::MAX), f32::INFINITY);
    assert_eq!(mocnina_stvrtiny(i32::MIN), 0.0);
    // 1,5 dB na krok
    let db = 20.0 * matematika::log10(mocnina_stvrtiny_f64(1));
    assert!((db - 1.505_15).abs() < 1e-5, "{db}");
}

#[test]
fn presne_hodnoty_kvantizacie() {
    use kvantovanie::{mocnina_4_3, zisk};
    for m in 0..=20i32 {
        let q = m * m * m;
        assert_eq!(mocnina_4_3(q), Some((m * m * m * m) as f32), "({q})^(4/3)");
        assert_eq!(mocnina_4_3(-q), Some(-(m * m * m * m) as f32));
    }
    assert_eq!(mocnina_4_3(8191).map(|v| v > 165_000.0), Some(true));
    assert_eq!(mocnina_4_3(8192), None);
    assert_eq!(mocnina_4_3(i32::MIN), None);
    assert_eq!((zisk(100), zisk(104), zisk(96), zisk(108)), (1.0, 2.0, 0.5, 4.0));
    assert_eq!(zisk(101), mocnina_stvrtiny(1));

    let h = [0u16, 4, 8, 12];
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    let pasma = [Pasmo::Normalne { sf: 100 }, Pasmo::Normalne { sf: 104 }, Pasmo::Sum { energia: 100 }];
    let mut q = Box::new([0i32; DLZKA_RAMCA]);
    q[..12].copy_from_slice(&[1, -8, 27, 0, 1, 1, -1, 8, 5, 5, 5, 5]);
    q[12] = 99; // nad max_sfb – ignoruje sa
    let mut x = nove_spektrum();
    x.fill(7.0);
    inverzne_kvantuj(&q, &r, &pasma, &mut x).unwrap();
    assert_eq!(&x[..8], &[1.0, -16.0, 81.0, 0.0, 2.0, 2.0, -2.0, 32.0]);
    assert!(x[8..].iter().all(|&v| v == 0.0), "šum a nekódované pásma sú 0");
}

#[test]
fn tabulka_4_3_v_celom_rozsahu() {
    // nezávislá kontrola bez tretej odmocniny: t³ = q⁴ s relatívnou chybou ≤ 3 · 2⁻²⁴ (+ chyba f64)
    for q in 1..=MAX_KVANT {
        let t = kvantovanie::mocnina_4_3(q).unwrap() as f64;
        let q4 = (q as f64).powi(2).powi(2);
        let chyba = (t * t * t / q4 - 1.0).abs();
        assert!(chyba <= 3.0 * 2f64.powi(-24) + 1e-15, "q = {q}: {chyba:e}");
    }
}

#[test]
fn velky_kvant_je_chyba() {
    let h = hranice(1024);
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    let pasma = vec![Pasmo::Normalne { sf: 100 }; r.pocet_udajov()];
    let mut q = Box::new([0i32; DLZKA_RAMCA]);
    let mut x = nove_spektrum();
    q[500] = MAX_KVANT;
    q[501] = -MAX_KVANT;
    assert!(inverzne_kvantuj(&q, &r, &pasma, &mut x).is_ok());
    q[700] = -8192;
    assert_eq!(inverzne_kvantuj(&q, &r, &pasma, &mut x), Err(ChybaSpektra::VelkyKvant(-8192)));
    q[700] = i32::MIN;
    assert_eq!(inverzne_kvantuj(&q, &r, &pasma, &mut x), Err(ChybaSpektra::VelkyKvant(i32::MIN)));
    assert_eq!(
        inverzne_kvantuj(&q, &r, &pasma[1..], &mut x),
        Err(ChybaSpektra::KratkePole { ocakavane: pasma.len(), skutocne: pasma.len() - 1 })
    );
}

/// Kvantovač kodéra T403 §5.6.2: `q = sgn(x)·⌊(|x|/2^(g/4))^(3/4) + 0,4054⌋`, `g = sf − 100`.
fn kvantuj_t403(x: f64, sf: i32) -> i32 {
    let krok = matematika::mocnina(2.0, (sf - 100) as f64 / 4.0);
    let v = matematika::mocnina(x.abs() / krok, 0.75);
    let q = (v + 0.4054).floor() as i32;
    if x < 0.0 { -q } else { q }
}

#[test]
fn kvantovanie_t403_tam_a_spat() {
    let mut lcg = Lcg(11);
    // každé q → x̂ → kvantovač kodéra vráti to isté q
    let h = [0u16, 1024];
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    for sf in [0, 37, 100, 137, 255] {
        let pasma = [Pasmo::Normalne { sf }];
        let mut x = nove_spektrum();
        let mut q = Box::new([0i32; DLZKA_RAMCA]);
        let mut od = -MAX_KVANT;
        while od <= MAX_KVANT {
            for (i, v) in q.iter_mut().enumerate() {
                *v = (od + i as i32).min(MAX_KVANT);
            }
            inverzne_kvantuj(&q, &r, &pasma, &mut x).unwrap();
            for (&qi, &xi) in q.iter().zip(x.iter()) {
                assert_eq!(kvantuj_t403(xi as f64, sf as i32), qi, "sf {sf}, q {qi}");
            }
            od += DLZKA_RAMCA as i32;
        }
    }
    // náhodné x kodéra: chyba v kvantovanej oblasti je v (−0,5946; 0,4054], x̂ = vzorec v f64
    let h = hranice(1024);
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    for _ in 0..20 {
        let pasma: Vec<Pasmo> =
            (0..r.pocet_pasiem()).map(|_| Pasmo::Normalne { sf: 40 + lcg.pod(180) as i16 }).collect();
        let mut q = Box::new([0i32; DLZKA_RAMCA]);
        let mut povodne = vec![0.0f64; DLZKA_RAMCA];
        let mut x = nove_spektrum();
        r.pre_kazde(|i, rozsah| {
            let Pasmo::Normalne { sf } = pasma[i] else { unreachable!() };
            let krok = matematika::mocnina(2.0, (sf as f64 - 100.0) / 4.0);
            for k in rozsah {
                let v = lcg.v_rozsahu(0.0, 8000.0);
                let znamienko = if lcg.pod(2) == 0 { -1.0 } else { 1.0 };
                povodne[k] = znamienko * matematika::mocnina(v, 4.0 / 3.0) * krok;
                q[k] = kvantuj_t403(povodne[k], sf as i32);
            }
        });
        inverzne_kvantuj(&q, &r, &pasma, &mut x).unwrap();
        r.pre_kazde(|i, rozsah| {
            let Pasmo::Normalne { sf } = pasma[i] else { unreachable!() };
            let krok = matematika::mocnina(2.0, (sf as f64 - 100.0) / 4.0);
            for k in rozsah {
                let v = matematika::mocnina(povodne[k].abs() / krok, 0.75);
                let d = q[k].abs() as f64 - v;
                assert!(d > -0.5946 - 1e-9 && d <= 0.4054 + 1e-9, "chyba kvantovania {d}");
                let vzor = q[k].signum() as f64 * matematika::mocnina(q[k].abs() as f64, 4.0 / 3.0) * krok;
                let rel = (x[k] as f64 - vzor).abs() / vzor.abs().max(f64::MIN_POSITIVE);
                assert!(rel < 3e-7 || vzor == 0.0, "x̂ {} vs {vzor}", x[k]);
            }
        });
    }
}

#[test]
fn kvantizacia_v_skupinach_kratkych_okien() {
    let skupiny = SkupinyOkien::kratke(&[3, 1, 4]).unwrap();
    let h = [0u16, 4, 16, 40];
    let r = Rozlozenie::nove(skupiny, &h, h.len() - 1).unwrap();
    // skupina g, pásmo b: sf = 100 + 4·(3g + b) → zisk 2^(3g + b)
    let pasma: Vec<Pasmo> =
        (0..3).flat_map(|g| (0..3).map(move |b| Pasmo::Normalne { sf: 100 + 4 * (3 * g + b) })).collect();
    let q = Box::new([1i32; DLZKA_RAMCA]);
    let mut x = nove_spektrum();
    inverzne_kvantuj(&q, &r, &pasma, &mut x).unwrap();
    let skupina_okna = [0, 0, 0, 1, 2, 2, 2, 2];
    for (w, &g) in skupina_okna.iter().enumerate() {
        for k in 0..128 {
            let ocakavane = match k {
                0..4 => (1u32 << (3 * g)) as f32,
                4..16 => (1u32 << (3 * g + 1)) as f32,
                16..40 => (1u32 << (3 * g + 2)) as f32,
                _ => 0.0,
            };
            assert_eq!(x[128 * w + k], ocakavane, "okno {w}, koeficient {k}");
        }
    }
}

// ───────────────────────────── M/S a intenzita ─────────────────────────────

#[test]
fn ms_presne_a_tam_a_spat() {
    let h = [0u16, 2, 4, 8];
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    let pasma = [Pasmo::Normalne { sf: 100 }; 3];
    // kodér T403: M = (L + R)/2, S = (L − R)/2
    let (mut l, mut p) = (nove_spektrum(), nove_spektrum());
    let (lv, pv) =
        ([3.0f32, -1.0, 0.5, 8.0, 1.0, 2.0, 3.0, 4.0], [1.0f32, 5.0, 0.25, -8.0, 4.0, 3.0, 2.0, 1.0]);
    for ((m, s), (&a, &b)) in l.iter_mut().zip(p.iter_mut()).zip(lv.iter().zip(&pv)) {
        *m = (a + b) / 2.0;
        *s = (a - b) / 2.0;
    }
    l[8] = 9.0;
    let bity = [true, false, true];
    ms_stereo(&mut l, &mut p, &r, &pasma, &pasma, MsMaska::Pasma(&bity)).unwrap();
    assert_eq!(&l[..2], &lv[..2]);
    assert_eq!(&p[..2], &pv[..2]);
    assert_eq!(&l[2..4], &[(lv[2] + pv[2]) / 2.0, (lv[3] + pv[3]) / 2.0], "pásmo bez M/S ostane");
    assert_eq!(&l[4..8], &lv[4..8]);
    assert_eq!(&p[4..8], &pv[4..8]);
    assert_eq!(l[8], 9.0, "nad max_sfb sa nič nemení");

    // náhodné spektrá, M/S všade
    let mut lcg = Lcg(5);
    let h = hranice(1024);
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    let pasma = vec![Pasmo::Normalne { sf: 100 }; r.pocet_udajov()];
    let (mut l, mut p) = (nove_spektrum(), nove_spektrum());
    let lv: Vec<f64> = (0..DLZKA_RAMCA).map(|_| lcg.v_rozsahu(-3e4, 3e4)).collect();
    let pv: Vec<f64> = (0..DLZKA_RAMCA).map(|_| lcg.v_rozsahu(-3e4, 3e4)).collect();
    for ((m, s), (&a, &b)) in l.iter_mut().zip(p.iter_mut()).zip(lv.iter().zip(&pv)) {
        *m = ((a + b) / 2.0) as f32;
        *s = ((a - b) / 2.0) as f32;
    }
    ms_stereo(&mut l, &mut p, &r, &pasma, &pasma, MsMaska::Vsetky).unwrap();
    assert!(relativna_chyba(&l[..], &lv) < 1e-6 && relativna_chyba(&p[..], &pv) < 1e-6);
    // bez masky sa nič nemení
    let (l0, p0) = (l.clone(), p.clone());
    ms_stereo(&mut l, &mut p, &r, &pasma, &pasma, MsMaska::Ziadna).unwrap();
    assert!(l == l0 && p == p0);
}

#[test]
fn ms_vynecha_sum_a_intenzitu() {
    let h = [0u16, 1, 2, 3, 4];
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    let lave =
        [Pasmo::Normalne { sf: 0 }, Pasmo::Sum { energia: 0 }, Pasmo::Normalne { sf: 0 }, Pasmo::Nulove];
    let prave = [
        Pasmo::Normalne { sf: 0 },
        Pasmo::Normalne { sf: 0 },
        Pasmo::Intenzita { poloha: 0, protifaza: false },
        Pasmo::Nulove,
    ];
    let (mut l, mut p) = (nove_spektrum(), nove_spektrum());
    l[..4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
    p[..4].copy_from_slice(&[2.0, 2.0, 2.0, 2.0]);
    ms_stereo(&mut l, &mut p, &r, &lave, &prave, MsMaska::Vsetky).unwrap();
    assert_eq!(&l[..4], &[3.0, 1.0, 1.0, 3.0]);
    assert_eq!(&p[..4], &[-1.0, 2.0, 2.0, -1.0]);
    assert_eq!(MsMaska::z_bitov(3, &[]), Err(ChybaSpektra::ZlaMsMaska));
    assert_eq!(MsMaska::z_bitov(2, &[]), Ok(MsMaska::Vsetky));
    assert_eq!(MsMaska::z_bitov(0, &[]), Ok(MsMaska::Ziadna));
    assert_eq!(
        ms_stereo(&mut l, &mut p, &r, &lave, &prave, MsMaska::Pasma(&[true; 3])),
        Err(ChybaSpektra::KratkePole { ocakavane: 4, skutocne: 3 })
    );
}

#[test]
fn intenzita_presne_hodnoty() {
    let h = [0u16, 2, 4, 6, 8, 10, 12];
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    let prave = [
        Pasmo::Intenzita { poloha: 0, protifaza: false },
        Pasmo::Intenzita { poloha: 4, protifaza: false },
        Pasmo::Intenzita { poloha: -8, protifaza: false },
        Pasmo::Intenzita { poloha: 2, protifaza: true },
        Pasmo::Intenzita { poloha: 4, protifaza: true },
        Pasmo::Normalne { sf: 100 },
    ];
    let mut l = nove_spektrum();
    l[..12].copy_from_slice(&[1.0, -3.0, 1.0, -3.0, 1.0, -3.0, 1.0, -3.0, 1.0, -3.0, 1.0, -3.0]);
    let mut p = nove_spektrum();
    p[10] = 5.0;
    let s = core::f32::consts::FRAC_1_SQRT_2;
    // ms_used v pásme 4 (protifáza) obráti znamienko späť [H]
    let bity = [false, false, false, false, true, false];
    intenzitne_stereo(&l, &mut p, &r, &prave, MsMaska::Pasma(&bity)).unwrap();
    assert_eq!(&p[..12], &[1.0, -3.0, 0.5, -1.5, 4.0, -12.0, -s, 3.0 * s, 0.5, -1.5, 5.0, 0.0]);
    // ms_mask_present = 2 znamienko neobracia [H]
    intenzitne_stereo(&l, &mut p, &r, &prave, MsMaska::Vsetky).unwrap();
    assert_eq!(&p[8..10], &[-0.5, 1.5]);
    // celé stereo: M/S sa intenzitného pásma netýka, ľavý kanál ostane
    let lave = [Pasmo::Normalne { sf: 100 }; 6];
    let l0 = l.clone();
    stereo(&mut l, &mut p, &r, &lave, &prave, MsMaska::Ziadna).unwrap();
    assert_eq!(l, l0);
}

#[test]
fn intenzita_kodera_tam_a_spat() {
    // kodér: R = c·L v pásme, poloha = round(2·log2(E_L/E_R)) = round(−4·log2|c|), protifáza pri c < 0
    let mut lcg = Lcg(9);
    let h = hranice(1024);
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    let mut l = nove_spektrum();
    for x in l.iter_mut() {
        *x = lcg.v_rozsahu(-1e4, 1e4) as f32;
    }
    let mut c = vec![0.0f64; r.pocet_pasiem()];
    let mut prave = vec![Pasmo::Nulove; r.pocet_pasiem()];
    r.pre_kazde(|i, rozsah| {
        let ci =
            matematika::mocnina(2.0, lcg.v_rozsahu(-6.0, 6.0)) * if lcg.pod(2) == 0 { -1.0 } else { 1.0 };
        c[i] = ci;
        let el: f64 = l[rozsah.clone()].iter().map(|&v| (v as f64).powi(2)).sum();
        let er: f64 = l[rozsah].iter().map(|&v| (ci * v as f64).powi(2)).sum();
        let poloha = (2.0 * matematika::log2(el / er)).round() as i16;
        prave[i] = Pasmo::Intenzita { poloha, protifaza: ci < 0.0 };
    });
    let mut p = nove_spektrum();
    intenzitne_stereo(&l, &mut p, &r, &prave, MsMaska::Ziadna).unwrap();
    r.pre_kazde(|i, rozsah| {
        for k in rozsah {
            let pomer = p[k] as f64 / l[k] as f64;
            assert!(pomer.signum() == c[i].signum(), "znamienko");
            let odchylka = matematika::log2(pomer / c[i]).abs();
            assert!(odchylka <= 0.125 + 1e-6, "pásmo {i}: {odchylka} (krok 1,5 dB → najviac ⅛ oktávy)");
        }
    });
}

// ───────────────────────────── PNS ─────────────────────────────

#[test]
fn generator_sumu_podla_vzorca() {
    let mut g = GeneratorSumu::zo_semienka(0);
    let mut x: u64 = 0;
    for _ in 0..1000 {
        x = (1_664_525 * x + 1_013_904_223) % (1 << 32);
        assert_eq!(g.dalsie(), x as u32 as i32);
        assert_eq!(g.stav() as u64, x);
    }
    assert_eq!(GeneratorSumu::zo_semienka(0).dalsie(), 1_013_904_223);
    assert_ne!(GeneratorSumu::pre_kanal(0), GeneratorSumu::pre_kanal(1));
    assert_eq!(GeneratorSumu::default(), GeneratorSumu::pre_kanal(0));
}

fn energia(x: &[f32]) -> f64 {
    x.iter().map(|&v| (v as f64).powi(2)).sum()
}

#[test]
fn sum_ma_prenesenu_energiu() {
    let mut lcg = Lcg(3);
    let h = hranice(1024);
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    for _ in 0..10 {
        let pasma: Vec<Pasmo> = (0..r.pocet_pasiem())
            .map(|_| match lcg.pod(3) {
                0 => Pasmo::Normalne { sf: 100 },
                _ => Pasmo::Sum { energia: lcg.pod(256) as i16 },
            })
            .collect();
        let mut x = nove_spektrum();
        x.fill(0.25);
        let mut generator = GeneratorSumu::pre_kanal(lcg.pod(4));
        let pred = generator;
        dopln_sum(&mut x, &r, &pasma, &mut generator).unwrap();
        let mut krokov = 0;
        r.pre_kazde(|i, rozsah| match pasma[i] {
            Pasmo::Sum { energia: e } => {
                krokov += rozsah.len();
                let vzor = matematika::mocnina(2.0, 0.5 * (e as f64 - POSUN_SUMU as f64));
                let skutocna = energia(&x[rozsah]);
                assert!((skutocna / vzor - 1.0).abs() < 1e-5, "energia {skutocna} vs {vzor}");
            }
            _ => assert!(x[rozsah].iter().all(|&v| v == 0.25), "iné pásma ostanú"),
        });
        // jeden krok generátora na koeficient šumu
        let mut kontrola = pred;
        for _ in 0..krokov {
            kontrola.dalsie();
        }
        assert_eq!(generator, kontrola);
    }
}

#[test]
fn sum_v_skupine_po_oknach() {
    let skupiny = SkupinyOkien::kratke(&[3, 5]).unwrap();
    let h = [0u16, 8, 24];
    let r = Rozlozenie::nove(skupiny, &h, h.len() - 1).unwrap();
    let e0 = POSUN_SUMU as i16;
    let pasma =
        [Pasmo::Sum { energia: e0 + 20 }, Pasmo::Nulove, Pasmo::Nulove, Pasmo::Sum { energia: e0 - 20 }];
    let mut x = nove_spektrum();
    dopln_sum(&mut x, &r, &pasma, &mut GeneratorSumu::default()).unwrap();
    for w in 0..8 {
        let (e0, e1) = (energia(&x[128 * w..128 * w + 8]), energia(&x[128 * w + 8..128 * w + 24]));
        if w < 3 {
            assert!((e0 / 1024.0 - 1.0).abs() < 1e-5 && e1 == 0.0, "okno {w}: {e0}");
        } else {
            assert!(e0 == 0.0 && (e1 / 2f64.powi(-10) - 1.0).abs() < 1e-5, "okno {w}: {e1}");
        }
        assert!(x[128 * w + 24..128 * (w + 1)].iter().all(|&v| v == 0.0));
    }
    // dve okná tej istej skupiny majú rôzny šum
    assert_ne!(&x[0..8], &x[128..136]);
}

#[test]
fn korelovany_sum_paru() {
    let h = [0u16, 16, 48, 64];
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    let e0 = POSUN_SUMU as i16;
    let lave = [Pasmo::Sum { energia: e0 + 10 }, Pasmo::Sum { energia: e0 }, Pasmo::Normalne { sf: 100 }];
    let prave = [Pasmo::Sum { energia: e0 - 10 }, Pasmo::Sum { energia: e0 }, Pasmo::Sum { energia: e0 }];
    let bity = [true, false, true];
    let (mut l, mut p) = (nove_spektrum(), nove_spektrum());
    let (mut gl, mut gp) = (GeneratorSumu::pre_kanal(0), GeneratorSumu::pre_kanal(1));
    let (gl0, gp0) = (gl, gp);
    dopln_sum_par(&mut l, &mut p, &r, &lave, &prave, MsMaska::Pasma(&bity), &mut gl, &mut gp).unwrap();
    // pásmo 0: ten istý vektor, pomer amplitúd 2^(¼·(−10 − 10)) = 2^−5
    for (&pk, &lk) in p[..16].iter().zip(&l[..16]) {
        assert!((pk as f64 - lk as f64 / 32.0).abs() <= 1e-6 * lk.abs() as f64, "{pk} vs {lk}/32");
    }
    // pásmo 1: bez M/S – nezávislý šum; pásmo 2: šum len vpravo – vlastný generátor
    assert!((16..48).any(|k| (p[k] - l[k]).abs() > 1e-3));
    assert!((energia(&p[16..48]) - 1.0).abs() < 1e-5 && (energia(&p[48..64]) - 1.0).abs() < 1e-5);
    assert!(l[48..64].iter().all(|&v| v == 0.0), "ľavé normálne pásmo PNS nemení");
    // ľavý generátor: 16 + 32 krokov, pravý: 32 + 16 (pásmo 0 zopakoval z ľavého)
    let (mut kl, mut kp) = (gl0, gp0);
    for _ in 0..48 {
        kl.dalsie();
        kp.dalsie();
    }
    assert_eq!((gl, gp), (kl, kp));
    // bez masky M/S je aj pásmo 0 nezávislé
    let (mut l2, mut p2) = (nove_spektrum(), nove_spektrum());
    let (mut gl, mut gp) = (gl0, gp0);
    dopln_sum_par(&mut l2, &mut p2, &r, &lave, &prave, MsMaska::Ziadna, &mut gl, &mut gp).unwrap();
    assert_eq!(&l2[..16], &l[..16]);
    assert!((0..16).any(|k| (p2[k] - l2[k] / 32.0).abs() > 1e-3));
}

// ───────────────────────────── TNS ─────────────────────────────

#[test]
fn index_koeficientu_dvojkovy_doplnok() {
    for (bity, r, c, i) in [
        (0u8, 4u8, false, 0i8),
        (7, 4, false, 7),
        (8, 4, false, -8),
        (15, 4, false, -1),
        (3, 3, false, 3),
        (4, 3, false, -4),
        (7, 3, false, -1),
        (3, 4, true, 3),
        (4, 4, true, -4),
        (1, 3, true, 1),
        (2, 3, true, -2),
        (3, 3, true, -1),
    ] {
        assert_eq!(index_koeficientu(bity, r, c), Ok(i), "{bity} ({r} bitov, kompresia {c})");
    }
    assert_eq!(index_koeficientu(16, 4, false), Err(ChybaSpektra::TnsKoeficient(16)));
    assert_eq!(index_koeficientu(8, 4, true), Err(ChybaSpektra::TnsKoeficient(8)));
    assert_eq!(index_koeficientu(4, 3, true), Err(ChybaSpektra::TnsKoeficient(4)));
    assert_eq!(index_koeficientu(0, 5, false), Err(ChybaSpektra::TnsRozlisenie(5)));
    assert_eq!(index_koeficientu(0, 2, false), Err(ChybaSpektra::TnsRozlisenie(2)));
}

#[test]
fn parcor_presne_hodnoty_a_stabilita() {
    let presne = [
        (0i8, 4u8, 0.0f64),
        (1, 4, 0.207_911_690_817_759_34),  // sin(π/15)
        (7, 4, 0.994_521_895_368_273_3),   // sin(7π/15)
        (-8, 4, -0.995_734_176_295_034_5), // sin(−8π/17)
        (3, 3, 0.974_927_912_181_823_6),   // sin(3π/7)
        (-4, 3, -0.984_807_753_012_208),   // sin(−4π/9)
    ];
    for (i, r, k) in presne {
        assert!((parcor(i, r) - k).abs() < 1e-14, "index {i}, {r} bitov: {} vs {k}", parcor(i, r));
    }
    for r in [3u8, 4] {
        let polovica = 1i8 << (r - 1);
        let mut predosly = -1.0;
        for i in -polovica..polovica {
            let k = parcor(i, r);
            assert!(k.abs() < 1.0, "|k| < 1");
            assert!(k > predosly, "úrovne rastú");
            predosly = k;
            // kvantovač kodéra (arkussínus) vráti ten istý index
            let delitel = if k >= 0.0 { (1 << r) as f64 - 1.0 } else { (1 << r) as f64 + 1.0 };
            let spat = (arkussinus(k) * delitel / core::f64::consts::PI).round() as i8;
            assert_eq!(spat, i);
        }
    }
}

/// Mriežkový (lattice) filter kodéra T403: `f_m[n] = f_{m−1}[n] + k_m·b_{m−1}[n−1]`,
/// `b_m[n] = b_{m−1}[n−1] + k_m·f_{m−1}[n]`, výstup `f_p[n]`; nadol zrkadlovo.
fn mriezka_fir(x: &[f64], k: &[f64], nadol: bool) -> Vec<f64> {
    let n = x.len();
    let poradie: Vec<usize> = if nadol { (0..n).rev().collect() } else { (0..n).collect() };
    let mut minule = vec![0.0f64; k.len()];
    let mut y = vec![0.0f64; n];
    for i in poradie {
        let mut f = x[i];
        let mut b = x[i];
        for (m, &km) in k.iter().enumerate() {
            let b_stare = minule[m];
            let f_nove = f + km * b_stare;
            let b_nove = b_stare + km * f;
            minule[m] = b;
            b = b_nove;
            f = f_nove;
        }
        y[i] = f;
    }
    y
}

/// Priamy filter FIR `A(z)`: `e[n] = x[n] + Σ a_i·x[n − i]` (nadol `x[n + i]`).
fn priamy_fir(x: &[f64], a: &[f64], nadol: bool) -> Vec<f64> {
    let n = x.len();
    (0..n)
        .map(|i| {
            let mut e = x[i];
            for (j, &aj) in a.iter().enumerate() {
                let d = j + 1;
                let susedny =
                    if nadol { (i + d < n).then(|| x[i + d]) } else { i.checked_sub(d).map(|t| x[t]) };
                e += aj * susedny.unwrap_or(0.0);
            }
            e
        })
        .collect()
}

/// Levinson „step-down“ (opačný krok): `a` → `k`; slúži aj ako skúška stability (Schur–Cohn).
fn lpc_na_parcor(a: &[f64]) -> Vec<f64> {
    let mut a = a.to_vec();
    let mut k = vec![0.0; a.len()];
    for m in (0..a.len()).rev() {
        let km = a[m];
        k[m] = km;
        let stare = a[..m].to_vec();
        for ((x, &s), &t) in a[..m].iter_mut().zip(&stare).zip(stare.iter().rev()) {
            *x = (s - km * t) / (1.0 - km * km);
        }
    }
    k
}

/// Levinson–Durbin kodéra z autokorelácie: koeficienty PARCOR pre `A(z) = 1 + Σ a_i z⁻ⁱ`.
fn levinson(x: &[f64], rad: usize) -> Vec<f64> {
    let r: Vec<f64> =
        (0..=rad).map(|d| x.iter().zip(x.iter().skip(d)).map(|(a, b)| a * b).sum::<f64>()).collect();
    let mut a = vec![0.0f64; rad];
    let mut k = vec![0.0f64; rad];
    let mut chyba = r[0];
    for m in 0..rad {
        if chyba <= 0.0 {
            break;
        }
        let acc = r[m + 1] + a[..m].iter().zip(r[1..=m].iter().rev()).map(|(x, y)| x * y).sum::<f64>();
        let km = -acc / chyba;
        let stare = a[..m].to_vec();
        for ((x, &s), &t) in a[..m].iter_mut().zip(&stare).zip(stare.iter().rev()) {
            *x = s + km * t;
        }
        a[m] = km;
        k[m] = km;
        chyba *= 1.0 - km * km;
    }
    k
}

#[test]
fn step_up_je_mriezkovy_filter() {
    let mut lcg = Lcg(21);
    for _ in 0..50 {
        let rad = 1 + lcg.pod(20) as usize;
        let k: Vec<f64> = (0..rad).map(|_| lcg.v_rozsahu(-0.99, 0.99)).collect();
        let mut a = vec![0.0; rad];
        parcor_na_lpc(&k, &mut a);
        let spat = lpc_na_parcor(&a);
        for (x, y) in k.iter().zip(&spat) {
            assert!((x - y).abs() < 1e-9, "step-down vráti PARCOR");
        }
        let x: Vec<f64> = (0..200).map(|_| lcg.v_rozsahu(-1.0, 1.0)).collect();
        for nadol in [false, true] {
            let m = mriezka_fir(&x, &k, nadol);
            let p = priamy_fir(&x, &a, nadol);
            for (u, v) in m.iter().zip(&p) {
                assert!((u - v).abs() < 1e-9, "mriežka = priamy FIR");
            }
        }
    }
    // presne: rád 2 – a1 = k1·(1 + k2), a2 = k2
    let mut a = [0.0; 2];
    parcor_na_lpc(&[0.5, -0.25], &mut a);
    assert_eq!(a, [0.375, -0.25]);
}

#[test]
fn filter_impulzna_odozva() {
    let k = parcor(1, 4) as f32; // sin(π/15)
    let a = [k];
    let mut x = [0.0f32; 16];
    x[0] = 1.0;
    filtruj(&mut x, &a, false);
    let mut vzor = 1.0f32;
    for &v in &x {
        assert!((v - vzor).abs() <= 1e-6, "y[n] = (−k)^n");
        vzor *= -k;
    }
    let mut y = [0.0f32; 16];
    y[15] = 1.0;
    filtruj(&mut y, &a, true);
    let obratene: Vec<f32> = y.iter().rev().copied().collect();
    assert_eq!(obratene, x.to_vec(), "nadol = zrkadlovo nahor");
    let mut z = [3.0f32; 4];
    filtruj(&mut z, &[], false);
    assert_eq!(z, [3.0; 4]);
}

/// Surové bity indexu v šírke `r − c` (dvojkový doplnok) – zápis kodéra.
fn bity_indexu(i: i8, sirka: u8) -> u8 {
    (i as u8) & ((1u8 << sirka) - 1)
}

/// Kodér TNS na úseku: Levinson–Durbin, kvantovanie arkussínusom, mriežkový filter s kvantovanými `k̂`.
fn koduj_usek(x: &mut [f32], rad: usize, r: u8, nadol: bool) -> FilterTns {
    let povodne: Vec<f64> = x.iter().map(|&v| v as f64).collect();
    let k = levinson(&povodne, rad);
    let polovica = 1i32 << (r - 1);
    let mut filter = FilterTns { rad: rad as u8, nadol, ..FilterTns::default() };
    let mut kvantovane = Vec::new();
    for (j, &kj) in k.iter().enumerate() {
        assert!(kj.abs() < 1.0, "Levinson dáva stabilný filter");
        let delitel = if kj >= 0.0 { (1 << r) as f64 - 1.0 } else { (1 << r) as f64 + 1.0 };
        let i = ((arkussinus(kj) * delitel / core::f64::consts::PI).round() as i32)
            .clamp(-polovica, polovica - 1);
        filter.koeficienty[j] = bity_indexu(i as i8, r);
        kvantovane.push(parcor(i as i8, r));
    }
    let e = mriezka_fir(&povodne, &kvantovane, nadol);
    for (v, &ei) in x.iter_mut().zip(&e) {
        *v = ei as f32;
    }
    filter
}

/// Spektrum s „prechodmi v čase“ (súčet kosínusov po frekvencii) a trochou šumu – TNS tu má zmysel.
fn spektrum_s_prechodmi(lcg: &mut Lcg, x: &mut [f32]) {
    let zlozky: Vec<(f64, f64, f64)> = (0..3)
        .map(|_| {
            (
                lcg.v_rozsahu(1e3, 2e4),
                lcg.v_rozsahu(0.0, core::f64::consts::PI),
                lcg.v_rozsahu(0.0, core::f64::consts::TAU),
            )
        })
        .collect();
    for (k, v) in x.iter_mut().enumerate() {
        let mut s = lcg.v_rozsahu(-50.0, 50.0);
        for &(amp, omega, faza) in &zlozky {
            s += amp * matematika::cos(omega * k as f64 + faza);
        }
        *v = s as f32;
    }
}

#[test]
fn tns_kodera_tam_a_spat_dlhe_okno() {
    let mut lcg = Lcg(31);
    let h = hranice(1024); // 40 pásiem
    let num_swb = h.len() - 1;
    assert_eq!(num_swb, 40);
    let max_sfb = 36;
    let r = Rozlozenie::dlhe(&h, max_sfb).unwrap();
    let limity = LimityTns::lc_dlhe(31);
    for (pokus, nadol) in [false, true, false, true].into_iter().enumerate() {
        let mut x = nove_spektrum();
        spektrum_s_prechodmi(&mut lcg, &mut x[..]);
        let povodne = x.clone();
        // úseky (ručne, num_swb 40, max_sfb 36, TNS_MAX_BANDS 31): f0 length 5 → pásma 35…40 → orezané
        // na 31…31 (prázdny úsek), f1 length 6 → 29…35 → 29…31, f2 length 40 → 0…29
        let useky = [(31usize, 31usize, 5u8), (29, 31, 6), (0, 29, 40)];
        let rady = [12usize, 8, 4 + pokus];
        let mut okno = OknoTns { rozlisenie: 4, pocet_filtrov: 3, ..OknoTns::default() };
        for (f, &(od, po, dlzka)) in useky.iter().enumerate() {
            let (a, b) = (h[od] as usize, h[po] as usize);
            okno.filtre[f] = FilterTns { dlzka, ..koduj_usek(&mut x[a..b], rady[f], 4, nadol) };
        }
        let rezidua = x.clone();
        tns(&mut x, &r, limity, &[okno]).unwrap();
        let vzor: Vec<f64> = povodne.iter().map(|&v| v as f64).collect();
        let chyba = relativna_chyba(&x[..], &vzor);
        assert!(chyba < 1e-5, "TNS tam a späť: relatívna chyba {chyba:e}");
        // nad TNS_MAX_BANDS (pásmo 31) sa nič nemení – bit po bite
        assert_eq!(&x[h[31] as usize..], &rezidua[h[31] as usize..]);
        // TNS naozaj niečo robí: rezíduum má menšiu energiu ako spektrum
        let pasmo = h[0] as usize..h[29] as usize;
        assert!(energia(&rezidua[pasmo.clone()]) < energia(&povodne[pasmo]));
    }
}

#[test]
fn tns_kodera_tam_a_spat_kratke_okna() {
    let mut lcg = Lcg(41);
    let h = hranice(128);
    let num_swb = h.len() - 1;
    let skupiny = SkupinyOkien::kratke(&[2, 2, 4]).unwrap();
    let r = Rozlozenie::nove(skupiny, &h, h.len() - 1).unwrap();
    let limity = LimityTns::lc(skupiny, num_swb as u16);
    assert_eq!(limity, LimityTns::lc_kratke(num_swb as u16));
    let mut x = nove_spektrum();
    let mut okna = [OknoTns::default(); 8];
    for w in 0..8 {
        let okno = &mut x[128 * w..128 * (w + 1)];
        spektrum_s_prechodmi(&mut lcg, okno);
    }
    let povodne = x.clone();
    for (w, o) in okna.iter_mut().enumerate() {
        if w == 5 {
            continue; // okno bez TNS
        }
        // 3 bity, s kompresiou len ak sa indexy zmestia do 2 bitov – tu bez nej; úsek pásma 2…num_swb
        let (od, po) = (h[2] as usize, h[num_swb] as usize);
        let filter = koduj_usek(&mut x[128 * w + od..128 * w + po], 1 + w % 7, 3, w % 2 == 1);
        *o = OknoTns {
            rozlisenie: 3,
            pocet_filtrov: 1,
            filtre: [
                FilterTns { dlzka: (num_swb - 2) as u8, ..filter },
                FilterTns::default(),
                FilterTns::default(),
            ],
        };
    }
    tns(&mut x, &r, limity, &okna).unwrap();
    let vzor: Vec<f64> = povodne.iter().map(|&v| v as f64).collect();
    assert!(relativna_chyba(&x[..], &vzor) < 1e-5);
    assert_eq!(&x[640..768], &povodne[640..768], "okno 5 bez TNS");
}

#[test]
fn tns_kompresia_koeficientov() {
    // rád 3 s indexmi {−4 … 3} pri 4-bitovom rozlíšení: s kompresiou 3 bity, výsledok rovnaký
    let h = [0u16, 64];
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    let indexy = [3i8, -4, 1];
    let mut vysledky = Vec::new();
    for kompresia in [false, true] {
        let mut x = nove_spektrum();
        x[..64].iter_mut().enumerate().for_each(|(k, v)| *v = (k % 7) as f32 - 3.0);
        let mut filter = FilterTns { dlzka: 1, rad: 3, kompresia, ..FilterTns::default() };
        for (c, &i) in filter.koeficienty.iter_mut().zip(&indexy) {
            *c = bity_indexu(i, 4 - kompresia as u8);
        }
        let okno = OknoTns { rozlisenie: 4, pocet_filtrov: 1, filtre: [filter; 3] };
        tns(&mut x, &r, LimityTns::lc_dlhe(64), &[okno]).unwrap();
        vysledky.push(x);
    }
    assert_eq!(vysledky[0], vysledky[1]);
    let mut a = [0.0f32; MAX_RAD];
    let filter = FilterTns { rad: 3, kompresia: true, koeficienty: [7; MAX_RAD], ..FilterTns::default() };
    assert_eq!(lpc_filtra(&filter, 4, 12, &mut a), Ok(3));
    let filter = FilterTns { koeficienty: [8; MAX_RAD], ..filter };
    assert_eq!(lpc_filtra(&filter, 4, 12, &mut a), Err(ChybaSpektra::TnsKoeficient(8)));
}

#[test]
fn tns_chyby_toku() {
    let h = hranice(1024);
    let r = Rozlozenie::dlhe(&h, h.len() - 1).unwrap();
    let mut x = nove_spektrum();
    let limity = LimityTns::lc_dlhe(40);
    let mut okno = OknoTns { pocet_filtrov: 1, ..OknoTns::default() };
    okno.filtre[0] = FilterTns { dlzka: 10, rad: 13, ..FilterTns::default() };
    assert_eq!(tns(&mut x, &r, limity, &[okno]), Err(ChybaSpektra::TnsRad { rad: 13, max: 12 }));
    okno.filtre[0].rad = 12;
    assert_eq!(tns(&mut x, &r, limity, &[okno]), Ok(()));
    okno.pocet_filtrov = 4;
    assert_eq!(tns(&mut x, &r, limity, &[okno]), Err(ChybaSpektra::TnsFiltrov(4)));
    okno.pocet_filtrov = 1;
    okno.rozlisenie = 5;
    assert_eq!(tns(&mut x, &r, limity, &[okno]), Err(ChybaSpektra::TnsRozlisenie(5)));
    assert_eq!(tns(&mut x, &r, limity, &[]), Err(ChybaSpektra::KratkePole { ocakavane: 1, skutocne: 0 }));
    let kratke = Rozlozenie::nove(SkupinyOkien::osem_samostatnych(), &[0, 128], 1).unwrap();
    let o = OknoTns { pocet_filtrov: 2, ..OknoTns::default() };
    assert_eq!(tns(&mut x, &kratke, LimityTns::lc_kratke(14), &[o; 8]), Err(ChybaSpektra::TnsFiltrov(2)));
    assert_eq!(OknoTns::rozlisenie_z_bitu(0), 3);
    assert_eq!(OknoTns::rozlisenie_z_bitu(1), 4);
}

#[test]
fn chyby_maju_popis() {
    for c in [
        ChybaSpektra::ZleHranice,
        ChybaSpektra::ZleSkupiny,
        ChybaSpektra::KratkePole { ocakavane: 2, skutocne: 1 },
        ChybaSpektra::VelkyKvant(9000),
        ChybaSpektra::ZlaMsMaska,
        ChybaSpektra::TnsRozlisenie(5),
        ChybaSpektra::TnsRad { rad: 13, max: 12 },
        ChybaSpektra::TnsFiltrov(4),
        ChybaSpektra::TnsKoeficient(16),
    ] {
        assert!(c.to_string().starts_with("AAC: "));
    }
}

// ───────────────────────────── odolnosť ─────────────────────────────

fn nahodne_pasmo(lcg: &mut Lcg, platne: bool) -> Pasmo {
    let hodnota = if platne { lcg.pod(256) as i16 } else { lcg.dalsie() as i16 };
    match lcg.pod(5) {
        0 => Pasmo::Nulove,
        1 | 2 => Pasmo::Normalne { sf: hodnota },
        3 => Pasmo::Intenzita { poloha: hodnota - if platne { 128 } else { 0 }, protifaza: lcg.pod(2) == 0 },
        _ => Pasmo::Sum { energia: hodnota },
    }
}

#[test]
fn ziadny_pad_na_nahodnych_vstupoch() {
    let mut lcg = Lcg(0xACC);
    let mut q = Box::new([0i32; DLZKA_RAMCA]);
    let (mut l, mut p) = (nove_spektrum(), nove_spektrum());
    let (mut gl, mut gp) = (GeneratorSumu::pre_kanal(0), GeneratorSumu::pre_kanal(1));
    for pokus in 0..300 {
        let platne = pokus % 2 == 0;
        let skupiny = if lcg.pod(2) == 0 {
            SkupinyOkien::dlhe()
        } else {
            let mut dlzky = Vec::new();
            let mut zvysok = 8;
            while zvysok > 0 {
                let d = 1 + lcg.pod(zvysok);
                dlzky.push(d as u8);
                zvysok -= d;
            }
            SkupinyOkien::kratke(&dlzky).unwrap()
        };
        let dlzka_okna = skupiny.dlzka_okna() as u32;
        let pocet = lcg.pod(64) as usize;
        let strop = if platne { dlzka_okna + 1 } else { dlzka_okna + 40 };
        let mut h: Vec<u16> = (0..pocet).map(|_| lcg.pod(strop) as u16).collect();
        if platne || lcg.pod(2) == 0 {
            h.sort_unstable();
        }
        let max_sfb =
            if platne { h.len().saturating_sub(1 + lcg.pod(3) as usize) } else { lcg.pod(70) as usize };
        let Ok(r) = Rozlozenie::nove(skupiny, &h, max_sfb) else { continue };
        let krok = max_sfb + if lcg.pod(2) == 0 { 0 } else { lcg.pod(20) as usize };
        let Ok(r) = r.s_krokom(krok) else { continue };
        let kratsie = (!platne && lcg.pod(4) == 0) as usize;
        let n = (r.pocet_udajov() + lcg.pod(3) as usize).saturating_sub(kratsie);
        let lave: Vec<Pasmo> = (0..n).map(|_| nahodne_pasmo(&mut lcg, platne)).collect();
        let prave: Vec<Pasmo> = (0..n).map(|_| nahodne_pasmo(&mut lcg, platne)).collect();
        let bity: Vec<bool> = (0..n).map(|_| lcg.pod(2) == 0).collect();
        for v in q.iter_mut() {
            *v = match lcg.pod(100) {
                0 if !platne => lcg.dalsie() as i32,
                1..=50 => 0,
                _ => lcg.pod(2 * MAX_KVANT as u32 + 1) as i32 - MAX_KVANT,
            };
        }
        let maska = match lcg.pod(4) {
            0 => MsMaska::Ziadna,
            1 => MsMaska::Vsetky,
            _ => MsMaska::Pasma(&bity[..bity.len().saturating_sub(lcg.pod(2) as usize)]),
        };
        let _ = inverzne_kvantuj(&q, &r, &lave, &mut l);
        let _ = inverzne_kvantuj(&q, &r, &prave, &mut p);
        let _ = dopln_sum_par(&mut l, &mut p, &r, &lave, &prave, maska, &mut gl, &mut gp);
        let _ = dopln_sum(&mut l, &r, &lave, &mut gl);
        let _ = stereo(&mut l, &mut p, &r, &lave, &prave, maska);
        if platne {
            assert!(l.iter().chain(p.iter()).all(|v| v.is_finite()), "platné hodnoty → konečné spektrum");
        }
        let mut okna = [OknoTns::default(); 8];
        for o in okna.iter_mut() {
            o.rozlisenie = if platne { 3 + lcg.pod(2) as u8 } else { lcg.pod(7) as u8 };
            o.pocet_filtrov = lcg.pod(if platne { 2 } else { 5 }) as u8;
            for f in o.filtre.iter_mut() {
                f.dlzka = lcg.pod(64) as u8;
                f.rad = lcg.pod(if platne { 8 } else { 40 }) as u8;
                f.nadol = lcg.pod(2) == 0;
                f.kompresia = lcg.pod(2) == 0;
                for c in f.koeficienty.iter_mut() {
                    *c = lcg.pod(if platne { 4 } else { 256 }) as u8;
                }
            }
        }
        let limity = LimityTns {
            max_rad: lcg.pod(40) as u8,
            max_filtrov: lcg.pod(5) as u8,
            max_pasiem: lcg.pod(80) as u16,
        };
        let pocet_okien = if lcg.pod(4) == 0 { lcg.pod(8) as usize } else { 8 };
        let _ = tns(&mut l, &r, limity, &okna[..pocet_okien]);
    }
}
