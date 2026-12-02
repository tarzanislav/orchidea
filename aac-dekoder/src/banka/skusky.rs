//! Skúšky banky filtrov: FFT = priama DFT, rýchla IMDCT = priamy vzorec, okná (Princen–Bradley, A/52),
//! dokonalá rekonštrukcia (TDAC) cez všetky prechody sekvencií a oboch tvarov okien, poloha krátkych okien
//! a bitovo rovnaký výstup na každej platforme.
//!
//! Kodér je len tu (priama MDCT podľa T403 §5.3 v `f64`) – v knižnici nie je.

use super::fft::{Komplex, PlanFft};
use super::okna::{self, ALFA_DLHE, ALFA_KRATKE};
use super::*;
use orchidea_jadro::matematika;
use orchidea_jadro::nahoda::Nahoda;

/// `cos(2π·i/(8N))`, i < 8N – uhol MDCT dĺžky N je `2π/N·(n + n0)(k + ½) = 2π·(4n + N + 2)(2k + 1)/(8N)`,
/// teda celý násobok `2π/(8N)` a tabuľka je presná pre každé n, k.
fn kosinusy(n: usize) -> Vec<f64> {
    (0..8 * n).map(|i| matematika::cos(2.0 * core::f64::consts::PI * i as f64 / (8 * n) as f64)).collect()
}

/// Priama IMDCT podľa vzorca: `y[t] = 2/N · Σ_k X[k]·cos(2π/N·(t + n0)(k + ½))`, `n0 = (N/2 + 1)/2`.
fn imdct_priamo(x: &[f32], n: usize, cos: &[f64]) -> Vec<f64> {
    let obdobie = 8 * n;
    (0..n)
        .map(|t| {
            let a = (4 * t + n + 2) % obdobie;
            let krok = (2 * a) % obdobie;
            let mut i = a;
            let mut s = 0.0;
            for &xk in &x[..n / 2] {
                s += xk as f64 * cos[i];
                i += krok;
                if i >= obdobie {
                    i -= obdobie;
                }
            }
            s * 2.0 / n as f64
        })
        .collect()
}

/// Priama MDCT kodéra (T403 §5.3): `X[k] = 2·Σ_t z[t]·cos(2π/N·(t + n0)(k + ½))`, k < N/2.
fn mdct_priamo(z: &[f64], n: usize, cos: &[f64]) -> Vec<f64> {
    let obdobie = 8 * n;
    (0..n / 2)
        .map(|k| {
            let b = 2 * k + 1;
            let krok = (4 * b) % obdobie;
            let mut i = ((n + 2) * b) % obdobie;
            let mut s = 0.0;
            for &zt in &z[..n] {
                s += zt * cos[i];
                i += krok;
                if i >= obdobie {
                    i -= obdobie;
                }
            }
            2.0 * s
        })
        .collect()
}

fn nahodne(nahoda: &mut Nahoda, dlzka: usize, amplituda: f64) -> Vec<f32> {
    (0..dlzka).map(|_| nahoda.v_rozsahu(-amplituda, amplituda) as f32).collect()
}

/// Najväčšia odchýlka vzhľadom na najväčšiu hodnotu vzoru.
fn relativna_chyba(skutocne: &[f32], vzor: &[f64]) -> f64 {
    let vrchol = vzor.iter().fold(0.0f64, |a, &v| a.max(v.abs()));
    let chyba = skutocne.iter().zip(vzor).fold(0.0f64, |a, (&s, &v)| a.max((s as f64 - v).abs()));
    chyba / vrchol
}

#[test]
fn fft_sa_zhoduje_s_priamou_dft() {
    let mut nahoda = Nahoda::zo_semienka(1);
    for bity in 0..=10 {
        let n = 1usize << bity;
        let plan = PlanFft::novy(n);
        let korene: Vec<(f64, f64)> = (0..n)
            .map(|i| {
                let uhol = -2.0 * core::f64::consts::PI * i as f64 / n as f64;
                (matematika::cos(uhol), matematika::sin(uhol))
            })
            .collect();
        assert_eq!(plan.dlzka(), n);
        let vstup: Vec<Komplex> = (0..n)
            .map(|_| Komplex {
                re: nahoda.v_rozsahu(-1.0, 1.0) as f32,
                im: nahoda.v_rozsahu(-1.0, 1.0) as f32,
            })
            .collect();
        let mut x = vstup.clone();
        plan.fft(&mut x);
        let mut najvacsia: f64 = 0.0;
        let mut vrchol: f64 = 0.0;
        for (k, xk) in x.iter().enumerate() {
            let (mut re, mut im) = (0.0, 0.0);
            for (j, a) in vstup.iter().enumerate() {
                let (c, s) = korene[(j * k) % n];
                re += a.re as f64 * c - a.im as f64 * s;
                im += a.re as f64 * s + a.im as f64 * c;
            }
            vrchol = vrchol.max(re.hypot(im));
            najvacsia = najvacsia.max((xk.re as f64 - re).hypot(xk.im as f64 - im));
        }
        assert!(najvacsia / vrchol < 1e-6, "FFT {n}: relatívna chyba {:e}", najvacsia / vrchol);
    }
}

#[test]
fn rychla_imdct_sa_zhoduje_s_priamym_vzorcom() {
    let mut nahoda = Nahoda::zo_semienka(2);
    for n in [4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048] {
        let imdct = Imdct::nova(n);
        assert_eq!(imdct.dlzka(), n);
        let cos = kosinusy(n);
        let mut vstupy = vec![nahodne(&mut nahoda, n / 2, 1.0), nahodne(&mut nahoda, n / 2, 30000.0)];
        for k in [0, n / 4, n / 2 - 1] {
            let mut impulz = vec![0.0f32; n / 2];
            impulz[k] = 1.0;
            vstupy.push(impulz);
        }
        let mut najvacsia: f64 = 0.0;
        for x in &vstupy {
            let mut y = vec![0.0f32; n];
            imdct.transformuj(x, &mut y);
            najvacsia = najvacsia.max(relativna_chyba(&y, &imdct_priamo(x, n, &cos)));
        }
        eprintln!("IMDCT {n}: najväčšia relatívna chyba {najvacsia:.2e}");
        assert!(najvacsia < 1e-5, "IMDCT {n}: relatívna chyba {najvacsia:e}");
    }
}

#[test]
fn okna_splnaju_podmienku_princena_bradleyho() {
    for n in [2 * DLZKA_RAMCA, 2 * KRATKE_OKNO] {
        for tvar in [TvarOkna::Sinus, TvarOkna::Kbd] {
            let pol = okna::polovica(tvar, n);
            assert_eq!(pol.len(), n / 2);
            let cele: Vec<f32> = pol.iter().chain(pol.iter().rev()).copied().collect();
            let mut najvacsia: f64 = 0.0;
            for i in 0..n / 2 {
                assert_eq!(cele[i], cele[n - 1 - i], "súmernosť");
                let s = (cele[i] as f64).powi(2) + (cele[i + n / 2] as f64).powi(2);
                najvacsia = najvacsia.max((s - 1.0).abs());
            }
            assert!(najvacsia < 1e-6, "{tvar:?} {n}: |w²[n] + w²[n + N/2] − 1| = {najvacsia:e}");
            // stúpajúca polovica: 0 < w ≤ 1 a neklesá (KBD v f32 dosiahne pri konci 1,0)
            assert!(pol.windows(2).all(|d| d[0] <= d[1]) && pol[0] > 0.0 && pol[n / 2 - 1] <= 1.0);
            // v f64 (pred zaokrúhlením na f32) platí podmienka takmer presne
            let f = if tvar == TvarOkna::Sinus {
                okna::sinus_f64(n)
            } else {
                okna::kbd_f64(n, if n == 2048 { ALFA_DLHE } else { ALFA_KRATKE })
            };
            for i in 0..n / 2 {
                assert!((f[i] * f[i] + f[n / 2 - 1 - i] * f[n / 2 - 1 - i] - 1.0).abs() < 1e-14);
            }
        }
    }
    // sínus podľa vzorca
    let s = okna::polovica(TvarOkna::Sinus, 256);
    assert_eq!(s[0], matematika::sin(core::f64::consts::PI / 256.0 * 0.5) as f32);
    assert_eq!(s[127], matematika::sin(core::f64::consts::PI / 256.0 * 127.5) as f32);
}

#[test]
fn kbd_s_alfa_5_sedi_s_tabulkou_a52() {
    // ATSC A/52:2018 tab. 7.33 (okno AC-3 = KBD α = 5, N = 512), hodnoty na 5 desatinných miest
    let a52 = [
        (0, 0.00014),
        (1, 0.00024),
        (2, 0.00037),
        (3, 0.00051),
        (10, 0.00220),
        (50, 0.07261),
        (100, 0.44030),
        (127, 0.70269),
        (128, 0.71150),
        (200, 0.99558),
        (255, 1.00000),
    ];
    let w = okna::kbd_f64(512, 5.0);
    for (i, v) in a52 {
        assert!((w[i] - v).abs() <= 0.5e-5 + 1e-12, "KBD α=5 [{i}] = {} ≠ {v}", w[i]);
    }
    // I0 podľa známych hodnôt: I0(0) = 1, I0(1) = 1,2660658777520082
    assert_eq!(okna::bessel_i0(0.0), 1.0);
    assert!((okna::bessel_i0(1.0) - 1.266_065_877_752_008_2).abs() < 1e-15);
}

#[test]
fn okna_sekvencii_podla_tabulky() {
    use SekvenciaOkien::*;
    use TvarOkna::*;
    let dlhe = [okna::polovica(Sinus, 2048), okna::polovica(Kbd, 2048)];
    let kratke = [okna::polovica(Sinus, 256), okna::polovica(Kbd, 256)];
    let dlha = |tvar: TvarOkna, i: usize| dlhe[tvar as usize][i];
    let kratka = |tvar: TvarOkna, i: usize| kratke[tvar as usize][i];
    for (p, c) in [(Sinus, Sinus), (Sinus, Kbd), (Kbd, Sinus), (Kbd, Kbd)] {
        let w = okna::okno_dlhe(LenDlhe, p, c);
        assert_eq!(w.len(), 2048);
        for i in 0..1024 {
            assert_eq!(w[i], dlha(p, i));
            assert_eq!(w[2047 - i], dlha(c, i));
        }
        let w = okna::okno_dlhe(DlheStart, p, c);
        assert_eq!(w[..1024], dlhe[p as usize][..]);
        assert!(w[1024..1472].iter().all(|&v| v == 1.0));
        for i in 0..128 {
            assert_eq!(w[1472 + i], kratka(c, 127 - i));
        }
        assert!(w[1600..].iter().all(|&v| v == 0.0));
        let w = okna::okno_dlhe(DlheStop, p, c);
        assert!(w[..448].iter().all(|&v| v == 0.0));
        for i in 0..128 {
            assert_eq!(w[448 + i], kratka(p, i));
        }
        assert!(w[576..1024].iter().all(|&v| v == 1.0));
        for i in 0..1024 {
            assert_eq!(w[2047 - i], dlha(c, i));
        }
        for b in 0..8 {
            let w = okna::okno_kratke(b, p, c);
            for i in 0..128 {
                assert_eq!(w[i], kratka(if b == 0 { p } else { c }, i));
                assert_eq!(w[255 - i], kratka(c, i));
            }
        }
    }
}

#[test]
fn bity_sekvencie_a_tvaru() {
    assert_eq!(SekvenciaOkien::z_bitov(0), SekvenciaOkien::LenDlhe);
    assert_eq!(SekvenciaOkien::z_bitov(1), SekvenciaOkien::DlheStart);
    assert_eq!(SekvenciaOkien::z_bitov(2), SekvenciaOkien::OsemKratkych);
    assert_eq!(SekvenciaOkien::z_bitov(3), SekvenciaOkien::DlheStop);
    assert_eq!(SekvenciaOkien::z_bitov(6), SekvenciaOkien::OsemKratkych);
    assert_eq!(TvarOkna::z_bitu(0), TvarOkna::Sinus);
    assert_eq!(TvarOkna::z_bitu(1), TvarOkna::Kbd);
    assert_eq!(SekvenciaOkien::OsemKratkych as u8, 2);
    assert_eq!(TvarOkna::Kbd as u8, 1);
}

/// Kodér pre skúšky: rámec `i` spracuje blok `s[1024·(i − 1) … 1024·(i + 1)]` (s[t < 0] = 0) oknom podľa sekvencie
/// a tvarov (ľavá polovica = tvar predošlého rámca, na začiatku sínus) a priamou MDCT.
fn koduj(signal: &[f64], ramce: &[(SekvenciaOkien, TvarOkna)]) -> Vec<[f32; DLZKA_RAMCA]> {
    let (cos_dlhe, cos_kratke) = (kosinusy(2048), kosinusy(256));
    let vzorka = |t: isize| if t < 0 { 0.0 } else { signal.get(t as usize).copied().unwrap_or(0.0) };
    let mut predosly = TvarOkna::Sinus;
    let mut von = Vec::new();
    for (i, &(sekvencia, tvar)) in ramce.iter().enumerate() {
        let zaciatok = 1024 * i as isize - 1024;
        let blok: Vec<f64> = (0..2048).map(|t| vzorka(zaciatok + t)).collect();
        let mut spektrum = [0.0f32; DLZKA_RAMCA];
        if sekvencia == SekvenciaOkien::OsemKratkych {
            for w in 0..8 {
                let okno = okna::okno_kratke(w, predosly, tvar);
                let z: Vec<f64> = (0..256).map(|t| blok[448 + 128 * w + t] * okno[t] as f64).collect();
                for (k, x) in mdct_priamo(&z, 256, &cos_kratke).into_iter().enumerate() {
                    spektrum[128 * w + k] = x as f32;
                }
            }
        } else {
            let okno = okna::okno_dlhe(sekvencia, predosly, tvar);
            let z: Vec<f64> = blok.iter().zip(&okno).map(|(b, &w)| b * w as f64).collect();
            for (k, x) in mdct_priamo(&z, 2048, &cos_dlhe).into_iter().enumerate() {
                spektrum[k] = x as f32;
            }
        }
        von.push(spektrum);
        predosly = tvar;
    }
    von
}

#[test]
fn dokonala_rekonstrukcia_cez_vsetky_prechody() {
    use SekvenciaOkien::*;
    use TvarOkna::*;
    // long → start → 8 short → stop → long, aj stop → start, oba tvary a ich zmeny na každom prechode
    let ramce = [
        (LenDlhe, Sinus),
        (LenDlhe, Kbd),
        (DlheStart, Kbd),
        (OsemKratkych, Sinus),
        (OsemKratkych, Kbd),
        (DlheStop, Sinus),
        (DlheStart, Kbd),
        (OsemKratkych, Kbd),
        (DlheStop, Kbd),
        (LenDlhe, Sinus),
        (DlheStart, Sinus),
        (OsemKratkych, Sinus),
        (DlheStop, Kbd),
        (LenDlhe, Kbd),
    ];
    for amplituda in [1.0, 32767.0] {
        let mut nahoda = Nahoda::zo_semienka(3);
        let signal: Vec<f64> =
            (0..1024 * ramce.len()).map(|_| nahoda.v_rozsahu(-amplituda, amplituda)).collect();
        let spektra = koduj(&signal, &ramce);
        let mut banka = BankaFiltrov::novy();
        let mut vystup = [0.0f32; DLZKA_RAMCA];
        let mut najvacsia: f64 = 0.0;
        for (i, (spektrum, &(sekvencia, tvar))) in spektra.iter().zip(&ramce).enumerate() {
            banka.syntetizuj(spektrum, sekvencia, tvar, &mut vystup);
            assert_eq!(banka.predosly_tvar(), tvar);
            if i == 0 {
                // pred začiatkom je ticho – prvý rámec je nula (oneskorenie o jeden rámec)
                assert!(vystup.iter().all(|v| v.abs() < 1e-6 * amplituda as f32));
                continue;
            }
            let vzor = &signal[1024 * (i - 1)..1024 * i];
            for (v, s) in vystup.iter().zip(vzor) {
                najvacsia = najvacsia.max((*v as f64 - s).abs() / amplituda);
            }
        }
        eprintln!("TDAC (amplitúda {amplituda}): najväčšia relatívna chyba {najvacsia:.2e}");
        assert!(najvacsia < 1e-4, "TDAC: relatívna chyba {najvacsia:e}");
    }
}

#[test]
fn kratke_okna_lezia_na_mieste_podla_normy() {
    // len okno w = 3 → nenulové vzorky len v 448 + 384 … 448 + 384 + 255 = 832 … 1087 bloku
    let mut banka = BankaFiltrov::novy();
    let mut spektrum = [0.0f32; DLZKA_RAMCA];
    let mut nahoda = Nahoda::zo_semienka(4);
    for x in &mut spektrum[3 * 128..4 * 128] {
        *x = nahoda.v_rozsahu(-1.0, 1.0) as f32;
    }
    let mut prvy = [0.0f32; DLZKA_RAMCA];
    banka.syntetizuj(&spektrum, SekvenciaOkien::OsemKratkych, TvarOkna::Kbd, &mut prvy);
    let mut druhy = [0.0f32; DLZKA_RAMCA];
    banka.syntetizuj(&[0.0; DLZKA_RAMCA], SekvenciaOkien::DlheStop, TvarOkna::Kbd, &mut druhy);
    assert!(prvy[..832].iter().all(|&v| v == 0.0));
    assert!(prvy[832..].iter().any(|&v| v != 0.0));
    assert!(druhy[..64].iter().any(|&v| v != 0.0));
    assert!(druhy[64..].iter().all(|&v| v == 0.0));
    // po vynulovaní nič nezostane
    banka.syntetizuj(&spektrum, SekvenciaOkien::OsemKratkych, TvarOkna::Kbd, &mut prvy);
    banka.vynuluj();
    assert_eq!(banka.predosly_tvar(), TvarOkna::Sinus);
    banka.syntetizuj(&[0.0; DLZKA_RAMCA], SekvenciaOkien::LenDlhe, TvarOkna::Sinus, &mut druhy);
    assert!(druhy.iter().all(|&v| v == 0.0));
}

/// FNV-1a (64 bitov) nad bitmi vzoriek.
fn odtlacok(vzorky: &[f32], h: &mut u64) {
    for v in vzorky {
        for b in v.to_bits().to_le_bytes() {
            *h ^= b as u64;
            *h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
}

#[test]
fn vystup_je_bitovo_rovnaky_na_kazdej_platforme() {
    // Otočenia aj okná počíta deterministická matematika jadra a súčty majú pevné poradie – výstup musí byť
    // bit po bite rovnaký na x86-64, AArch64, ARMv7, ARMv6 aj vo WebAssembly. Pri zámernej zmene poradia
    // výpočtu sa odtlačok prepíše (hodnota z Linuxu x86-64).
    use SekvenciaOkien::*;
    use TvarOkna::*;
    let ramce = [
        (LenDlhe, Sinus),
        (DlheStart, Kbd),
        (OsemKratkych, Kbd),
        (OsemKratkych, Sinus),
        (DlheStop, Kbd),
        (LenDlhe, Kbd),
    ];
    let mut nahoda = Nahoda::zo_semienka(5);
    let mut banka = BankaFiltrov::novy();
    let mut vystup = [0.0f32; DLZKA_RAMCA];
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &(sekvencia, tvar) in &ramce {
        let mut spektrum = [0.0f32; DLZKA_RAMCA];
        for x in spektrum.iter_mut() {
            *x = nahoda.v_rozsahu(-20000.0, 20000.0) as f32;
        }
        banka.syntetizuj(&spektrum, sekvencia, tvar, &mut vystup);
        odtlacok(&vystup, &mut h);
    }
    eprintln!("odtlačok banky filtrov: {h:#018x}");
    assert_eq!(h, ODTLACOK);
}

const ODTLACOK: u64 = 0x11e5_cb82_b848_5751;
