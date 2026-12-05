//! Skúšky tabuliek: počty položiek, kódy bez predpony a úplné (intervaly kódových slov pokryjú celý rozsah
//! práve raz – teda aj Kraftov súčet = 1), dekódovanie každého kódu späť na index, n-tice so znamienkami
//! a únikmi, pásma (rastúce, 0 … 1024/128, počty podľa hlavičiek tabuliek N2203) a súhlas s konštantami
//! prúdu D.

use super::huffman::{
    KNIHY_SPEKTRA, KnihaSpektra, MAX_PREDPONA_ESC, citaj_unik, dekoduj_index_sf, dekoduj_rozdiel_sf,
};
use super::knihy::KODY_SF;
use super::pasma::*;
use super::*;
use crate::bity::Bity;

/// Zapisovač bitov len pre skúšky (najvyšší bit bajtu prvý, ako [`Bity`]).
#[derive(Default)]
struct Zapis {
    d: Vec<u8>,
    n: usize,
}

impl Zapis {
    fn bity(&mut self, hodnota: u32, pocet: u32) {
        for i in (0..pocet).rev() {
            if self.n.is_multiple_of(8) {
                self.d.push(0);
            }
            if (hodnota >> i) & 1 == 1 {
                *self.d.last_mut().unwrap() |= 0x80 >> (self.n % 8);
            }
            self.n += 1;
        }
    }
    fn kod(&mut self, (dlzka, slovo): (u8, u32)) {
        self.bity(slovo, dlzka as u32);
    }
}

/// Vlastný generátor pre poradie kódov (LCG 64 bitov, Knuthov MMIX).
struct Lcg(u64);

impl Lcg {
    fn pod(&mut self, n: u32) -> u32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (((self.0 >> 32) * n as u64) >> 32) as u32
    }
}

/// Všetky knihy: (meno, kódy).
fn vsetky_knihy() -> Vec<(String, &'static [(u8, u32)])> {
    let mut v: Vec<(String, &'static [(u8, u32)])> = vec![("SF".into(), &KODY_SF)];
    v.extend(KNIHY_SPEKTRA.iter().map(|k| (format!("kniha {}", k.cislo), k.kody)));
    v
}

#[test]
fn pocty_poloziek_a_parametre() {
    assert_eq!(KODY_SF.len(), 121);
    let pocty: Vec<usize> = KNIHY_SPEKTRA.iter().map(|k| k.kody.len()).collect();
    assert_eq!(pocty, [81, 81, 81, 81, 81, 81, 64, 64, 169, 169, 289]);
    for (i, k) in KNIHY_SPEKTRA.iter().enumerate() {
        assert_eq!(k.cislo as usize, i + 1);
        assert_eq!(k.rozmer, if k.cislo < PRVA_KNIHA_DVOJIC { 4 } else { 2 });
        // počet kódov = modul^rozmer (všetky n-tice hodnôt knihy)
        assert_eq!(k.kody.len(), k.modul().pow(k.rozmer as u32) as usize, "kniha {}", k.cislo);
        assert_eq!(k.je_esc(), k.cislo == KNIHA_ESC);
        assert!(std::ptr::eq(kniha_spektra(k.cislo).unwrap(), k));
    }
    for c in [KNIHA_NULOVA, KNIHA_VYHRADENA, 13, 14, 15, 16] {
        assert!(kniha_spektra(c).is_none());
    }
}

#[test]
fn kody_bez_predpony_a_uplne() {
    for (meno, kody) in vsetky_knihy() {
        // každé slovo ako interval [začiatok, začiatok + 2^(32 − dĺžka)) v priestore 32-bitových čísel
        let mut intervaly: Vec<(u64, u64)> = kody
            .iter()
            .map(|&(dlzka, slovo)| {
                assert!((1..=19).contains(&dlzka), "{meno}: dĺžka {dlzka}");
                assert!(slovo >> dlzka == 0, "{meno}: slovo {slovo:#x} je dlhšie ako {dlzka} bitov");
                let sirka = 1u64 << (32 - dlzka);
                (u64::from(slovo) * sirka, sirka)
            })
            .collect();
        intervaly.sort();
        let mut koniec = 0u64;
        for (zaciatok, sirka) in intervaly {
            // medzera = neúplná kniha, prekryv = predpona
            assert_eq!(zaciatok, koniec, "{meno}: medzera alebo predpona pri {zaciatok:#x}");
            koniec = zaciatok + sirka;
        }
        // Kraftov súčet = 1
        assert_eq!(koniec, 1u64 << 32, "{meno}: Kraftov súčet nie je 1");
    }
}

#[test]
fn kazdy_kod_sa_dekoduje_na_svoj_index() {
    // samostatne, s rôznym zvyškom za kódom
    for (i, &k) in KODY_SF.iter().enumerate() {
        for zvysok in [0u32, 0xFF] {
            let mut z = Zapis::default();
            z.kod(k);
            z.bity(zvysok, 8);
            let mut b = Bity::nove(&z.d);
            assert_eq!(dekoduj_index_sf(&mut b).unwrap() as usize, i);
            assert_eq!(b.poloha(), k.0 as usize);
        }
    }
    for kniha in &KNIHY_SPEKTRA {
        for (i, &k) in kniha.kody.iter().enumerate() {
            for zvysok in [0u32, 0xFF] {
                let mut z = Zapis::default();
                z.kod(k);
                z.bity(zvysok, 8);
                let mut b = Bity::nove(&z.d);
                assert_eq!(kniha.dekoduj_index(&mut b).unwrap() as usize, i, "kniha {}", kniha.cislo);
                assert_eq!(b.poloha(), k.0 as usize);
            }
        }
    }
}

#[test]
fn dlhy_tok_kodov_za_sebou() {
    let mut lcg = Lcg(0x4E32_2032);
    for (meno, kody) in vsetky_knihy() {
        let poradie: Vec<usize> = (0..4 * kody.len()).map(|_| lcg.pod(kody.len() as u32) as usize).collect();
        let mut z = Zapis::default();
        for &i in &poradie {
            z.kod(kody[i]);
        }
        let mut b = Bity::nove(&z.d);
        for &i in &poradie {
            let index = if meno == "SF" {
                dekoduj_index_sf(&mut b).unwrap()
            } else {
                KNIHY_SPEKTRA
                    .iter()
                    .find(|k| k.kody.as_ptr() == kody.as_ptr())
                    .unwrap()
                    .dekoduj_index(&mut b)
                    .unwrap()
            };
            assert_eq!(index as usize, i, "{meno}");
        }
        assert_eq!(b.poloha(), z.n);
    }
}

#[test]
fn koniec_toku_uprostred_kodu_je_chyba() {
    // najdlhší kód knihy SF (19 bitov) odrezaný na 16 bitov
    let (i, &k) = KODY_SF.iter().enumerate().max_by_key(|(_, k)| k.0).unwrap();
    assert_eq!(k.0, 19, "index {i}");
    let d = [(k.1 >> 11) as u8, (k.1 >> 3) as u8];
    assert!(dekoduj_index_sf(&mut Bity::nove(&d)).is_err());
}

#[test]
fn rozdiel_skalovacieho_faktora() {
    // index 60 (rozdiel 0) má najkratší kód
    let (dlzka, slovo) = KODY_SF[60];
    assert_eq!(dlzka, 1);
    let mut z = Zapis::default();
    z.bity(slovo, 1);
    z.kod(KODY_SF[0]);
    z.kod(KODY_SF[120]);
    let mut b = Bity::nove(&z.d);
    assert_eq!(dekoduj_rozdiel_sf(&mut b).unwrap(), 0);
    assert_eq!(dekoduj_rozdiel_sf(&mut b).unwrap(), -60);
    assert_eq!(dekoduj_rozdiel_sf(&mut b).unwrap(), 60);
}

/// Index n-tice z hodnôt (opak [`KnihaSpektra::hodnoty`]) – len pre skúšky.
fn index_z_hodnot(k: &KnihaSpektra, v: &[i32]) -> usize {
    let posun = if k.bez_znamienka { 0 } else { k.najvacsia as i32 };
    v.iter().fold(0usize, |i, &x| i * k.modul() as usize + (x + posun) as usize)
}

#[test]
fn hodnoty_ntic_z_indexu() {
    for k in &KNIHY_SPEKTRA {
        let n = k.rozmer as usize;
        let lav = k.najvacsia as i32;
        let mut videne = std::collections::HashSet::new();
        for i in 0..k.kody.len() {
            let v = k.hodnoty(i as u16);
            assert!(v[n..].iter().all(|&x| x == 0));
            for &x in &v[..n] {
                assert!(
                    x <= lav && x >= if k.bez_znamienka { 0 } else { -lav },
                    "kniha {} index {i}",
                    k.cislo
                );
            }
            assert_eq!(index_z_hodnot(k, &v[..n]), i);
            assert!(videne.insert(v));
        }
    }
    // pevné príklady: kniha 1 (so znamienkom, LAV 1) – index 0 = (−1, −1, −1, −1), 40 = nuly, 80 = jednotky
    let k1 = &KNIHY_SPEKTRA[0];
    assert_eq!(k1.hodnoty(0), [-1, -1, -1, -1]);
    assert_eq!(k1.hodnoty(40), [0, 0, 0, 0]);
    assert_eq!(k1.hodnoty(80), [1, 1, 1, 1]);
    // kniha 11 (bez znamienka, 17 hodnôt) – index 288 = (16, 16), 17 = (1, 0)
    let k11 = &KNIHY_SPEKTRA[10];
    assert_eq!(k11.hodnoty(288), [16, 16, 0, 0]);
    assert_eq!(k11.hodnoty(17), [1, 0, 0, 0]);
    // vierohodnosť prepisu: n-tica samých núl má v každej knihe okrem 8 a 10 najkratší kód (pri 4, 6 a 11
    // spolu s inými); v knihách 8 a 10 je najkratší kód dvojice (1, 1)
    for k in &KNIHY_SPEKTRA {
        let najkratsia = k.kody.iter().map(|x| x.0).min().unwrap();
        let nuly = index_z_hodnot(k, &[0, 0, 0, 0][..k.rozmer as usize]);
        let jednotky = index_z_hodnot(k, &[1, 1]);
        let cakany = if matches!(k.cislo, 8 | 10) { jednotky } else { nuly };
        assert_eq!(k.kody[cakany].0, najkratsia, "kniha {}", k.cislo);
    }
}

/// Zapíše n-ticu so znamienkami a únikmi tak, ako ju má [`KnihaSpektra::citaj_ntici`] prečítať.
fn zapis_ntici(z: &mut Zapis, k: &KnihaSpektra, v: &[i32]) {
    let abs: Vec<i32> = v.iter().map(|&x| if k.bez_znamienka { x.abs().min(16) } else { x }).collect();
    z.kod(k.kody[index_z_hodnot(k, &abs)]);
    if k.bez_znamienka {
        for &x in v {
            if x != 0 {
                z.bity((x < 0) as u32, 1);
            }
        }
    }
    if k.je_esc() {
        for &x in v {
            let a = x.unsigned_abs();
            if a >= 16 {
                let n = 31 - a.leading_zeros() - 4;
                z.bity((1 << n) - 1, n);
                z.bity(0, 1);
                z.bity(a - (1 << (n + 4)), n + 4);
            }
        }
    }
}

#[test]
fn ntice_so_znamienkami_a_unikmi() {
    let pripady: [(u8, &[i32]); 9] = [
        (1, &[-1, 0, 1, 1]),
        (2, &[0, 0, 0, 0]),
        (3, &[2, 0, -1, 1]),
        (4, &[-2, -2, 0, -1]),
        (6, &[-4, 3]),
        (7, &[-7, 0]),
        (10, &[12, -5]),
        (11, &[-20, 16]),
        (11, &[300, -8191]),
    ];
    let mut z = Zapis::default();
    for &(c, v) in &pripady {
        zapis_ntici(&mut z, kniha_spektra(c).unwrap(), v);
    }
    let mut b = Bity::nove(&z.d);
    for &(c, v) in &pripady {
        let k = kniha_spektra(c).unwrap();
        let r = k.citaj_ntici(&mut b).unwrap();
        assert_eq!(&r[..v.len()], v, "kniha {c}");
    }
    assert_eq!(b.poloha(), z.n);
}

#[test]
fn unikove_postupnosti() {
    // príklady z N2203 kap. 3.3.3: 00000 → 16, 01111 → 31, 1000000 → 32, 1011111 → 63
    for (bity, pocet, hodnota) in
        [(0b00000u32, 5u32, 16u32), (0b01111, 5, 31), (0b1000000, 7, 32), (0b1011111, 7, 63)]
    {
        let mut z = Zapis::default();
        z.bity(bity, pocet);
        let mut b = Bity::nove(&z.d);
        assert_eq!(citaj_unik(&mut b).unwrap(), hodnota);
        assert_eq!(b.poloha(), pocet as usize);
    }
    // najdlhšia dovolená predpona (9) a príliš dlhá (10)
    let mut z = Zapis::default();
    z.bity((1 << MAX_PREDPONA_ESC) - 1, MAX_PREDPONA_ESC);
    z.bity(0, 1);
    z.bity(0x1FFF, MAX_PREDPONA_ESC + 4);
    assert_eq!(citaj_unik(&mut Bity::nove(&z.d)).unwrap(), (1 << 13) + 0x1FFF);
    let mut z = Zapis::default();
    z.bity(0x3FF, 10);
    z.bity(0, 15);
    assert!(citaj_unik(&mut Bity::nove(&z.d)).is_err());
}

/// Počty pásiem (dlhé, krátke) z hlavičiek tabuliek N2203 (num_swb_long_window, num_swb_short_window)
/// podľa indexu frekvencie; `None` = tabuľka nie je (vyhradené indexy). 64, 88,2 a 96 kHz: FCD tab. 2.12 – 2.15
/// (47/12, 41/12) – zhodné s meraním H22 na tokoch ISO/IEC 14496-26.
const POCTY_PASIEM: [(u8, Option<(usize, usize)>); 16] = [
    (0, Some((41, 12))),
    (1, Some((41, 12))),
    (2, Some((47, 12))),
    (3, Some((49, 14))),
    (4, Some((49, 14))),
    (5, Some((51, 14))),
    (6, Some((47, 15))),
    (7, Some((47, 15))),
    (8, Some((43, 15))),
    (9, Some((43, 15))),
    (10, Some((43, 15))),
    (11, Some((40, 15))),
    (12, None),
    (13, None),
    (14, None),
    (15, None),
];

#[test]
fn pasma_rastu_a_pocty_sedia() {
    for (index, pocty) in POCTY_PASIEM {
        assert_eq!(pocet_pasiem_dlhe(index).zip(pocet_pasiem_kratke(index)), pocty, "index {index}");
        for (kratke, koniec) in [(false, KOEFICIENTY_DLHE), (true, KOEFICIENTY_KRATKE)] {
            let Some(t) = swb_offset(index, kratke) else {
                continue;
            };
            assert_eq!(t[0], 0);
            assert_eq!(*t.last().unwrap(), koniec);
            for d in t.windows(2) {
                assert!(d[1] > d[0], "index {index}: hranice nerastú");
                // šírka pásma je násobok 4 (N2203 kap. 3.3.1)
                assert_eq!((d[1] - d[0]) % 4, 0, "index {index}: šírka {}", d[1] - d[0]);
            }
            // max_sfb sa zmestí do svojho poľa
            let bity = if kratke { BITY_MAX_SFB_KRATKE } else { BITY_MAX_SFB_DLHE };
            assert!(t.len() - 1 < 1 << bity);
        }
    }
    assert_eq!(frekvencia(3), Some(48_000));
    assert_eq!(frekvencia(11), Some(8_000));
    assert_eq!(frekvencia(12), None);
}

#[test]
fn pasma_suhlasia_s_tabulkou_prediktorov() {
    // N2203 kap. 3.5.2 (predikcia profilu Main): Pred_SFB_MAX a počet prediktorov = swb_offset[Pred_SFB_MAX];
    // nezávislá kontrola prepisu tabuliek pásiem – aj 96, 88,2 a 64 kHz (tabuľka prediktorov je v dostupnom
    // texte celá, tab. 2.12 – 2.15 nie)
    let prediktory: [(u8, usize, u16); 12] = [
        (0, 33, 512),
        (1, 33, 512),
        (2, 38, 664),
        (3, 40, 672),
        (4, 40, 672),
        (5, 40, 672),
        (6, 41, 652),
        (7, 41, 652),
        (8, 37, 664),
        (9, 37, 664),
        (10, 37, 664),
        (11, 34, 664),
    ];
    for (index, sfb, pocet) in prediktory {
        assert_eq!(swb_offset_dlhe(index).unwrap()[sfb], pocet, "index {index}");
    }
}

/// Regresia (H22): pridanie 64, 88,2 a 96 kHz nezmenilo tabuľky 8–48 kHz – odtlačok Σ (j + 1) · swb_offset[j]
/// dlhého a krátkeho okna, vypočítaný pred zmenou.
#[test]
fn pasma_doterajsich_frekvencii_sa_nezmenili() {
    let odtlacok = |t: &[u16]| t.iter().enumerate().map(|(j, &v)| (j as u64 + 1) * u64::from(v)).sum::<u64>();
    let pred_zmenou: [(u8, u64, u64); 9] = [
        (3, 626136, 8164),
        (4, 626136, 8164),
        (5, 726776, 8164),
        (6, 488236, 8720),
        (7, 488236, 8720),
        (8, 457300, 8444),
        (9, 457300, 8444),
        (10, 457300, 8444),
        (11, 424216, 8564),
    ];
    for (index, dlhe, kratke) in pred_zmenou {
        assert_eq!(odtlacok(swb_offset_dlhe(index).unwrap()), dlhe, "index {index}, dlhé okno");
        assert_eq!(odtlacok(swb_offset_kratke(index).unwrap()), kratke, "index {index}, krátke okno");
    }
    // 88,2 a 96 kHz majú jednu tabuľku (FCD tab. 2.12–2.15; meranie H22 na oboch frekvenciách)
    assert_eq!(swb_offset_dlhe(0), swb_offset_dlhe(1));
    assert_eq!(swb_offset_kratke(0), swb_offset_kratke(2));
}

/// 64 kHz proti začiatku tab. 2.12 na odrezanej str. 71 N2203 (prvé dva riadky oboch stĺpcov, `num_swb` 47).
#[test]
fn pasma_64_suhlasia_so_zaciatkom_tab_2_12() {
    let t = swb_offset_dlhe(2).unwrap();
    assert_eq!((t.len() - 1, t[0], t[1], t[24], t[25]), (47, 0, 4, 172, 192));
}

#[test]
fn pasma_prijme_rozlozenie_spektra() {
    use crate::spektrum::{Rozlozenie, SkupinyOkien};
    for index in 0..16u8 {
        if let Some(t) = swb_offset_dlhe(index) {
            let r = Rozlozenie::dlhe(t, t.len() - 1).unwrap();
            assert_eq!(r.pocet_pasiem_okna(), t.len() - 1);
        }
        if let Some(t) = swb_offset_kratke(index) {
            let r = Rozlozenie::nove(SkupinyOkien::osem_samostatnych(), t, t.len() - 1).unwrap();
            assert_eq!(r.pocet_pasiem_okna(), t.len() - 1);
        }
    }
}

#[test]
fn suhlas_s_konstantami_prudu_d() {
    use crate::banka::SekvenciaOkien;
    use crate::spektrum;
    // vzorkovacie frekvencie 0–11 (index 12 = 7350 Hz je v N2203 vyhradený)
    assert_eq!(&crate::konfiguracia::FREKVENCIE[..12], &FREKVENCIE_N2203);
    // pseudoknihy (N2203 kap. 3.3.2): NOISE_HCB 13, INTENSITY_HCB2 14, INTENSITY_HCB 15
    assert_eq!(spektrum::KNIHA_SUM, 13);
    assert_eq!(spektrum::KNIHA_INTENZITA_PROTIFAZA, 14);
    assert_eq!(spektrum::KNIHA_INTENZITA, 15);
    // SF_OFFSET 100 (kap. 3.2.3.3) a najväčšia hodnota kvantu 8191 (kap. 3.1.3)
    assert_eq!(spektrum::POSUN_SF, 100);
    assert_eq!(spektrum::MAX_KVANT, 8191);
    // window_sequence 0–3 (tab. 2.2)
    assert_eq!(SekvenciaOkien::LenDlhe as u8, 0);
    assert_eq!(SekvenciaOkien::DlheStart as u8, 1);
    assert_eq!(SekvenciaOkien::OsemKratkych as u8, 2);
    assert_eq!(SekvenciaOkien::DlheStop as u8, 3);
    assert_eq!(prvok::END, 7);
}
