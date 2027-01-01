//! Malý vlastný tok Vorbis pre skúšky: dve knihy, plochá podlaha, zvyšok druhu 1, krátky a dlhý blok. Presnosť na
//! skutočných aj náhodných súboroch overuje `media/nastroje/over_vorbis.py` proti FFmpegu a libvorbis.

use super::dekoder::VorbisDekoder;
use super::hlavicky::{Dlzky, zabal};
use crate::paket::Paket;
use crate::zvuk::{BlokZvuku, DekoderZvuku, RozlozenieKanalov, VzorkyZvuku};
use orchidea_jadro::nahoda::Nahoda;

pub(crate) const BLOKY: [usize; 2] = [256, 1024];

#[derive(Default)]
struct Zapis(Vec<bool>);

impl Zapis {
    fn daj(&mut self, polia: &[(u32, u32)]) {
        for &(x, n) in polia {
            self.0.extend((0..n).map(|i| x >> i & 1 == 1));
        }
    }

    fn bajty(&self) -> Vec<u8> {
        self.0.chunks(8).map(|b| b.iter().rev().fold(0, |s, x| s << 1 | u8::from(*x))).collect()
    }
}

/// Tri hlavičky; `mierka` je exponent hodnôt zvyšku, takže rôzne nastavenia dajú rôzny zvuk.
pub(crate) fn hlavicky(kanalov: u8, mierka: u32) -> [Vec<u8>; 3] {
    let mut prva = b"\x01vorbis\0\0\0\0".to_vec();
    prva.push(kanalov);
    prva.extend(48_000u32.to_le_bytes());
    prva.extend([0; 12]);
    prva.extend([0xA8, 1]);
    let mut z = Zapis::default();
    z.daj(&[(1, 8)]);
    // kniha 0: dve čísla; kniha 1: štyri hodnoty −1,5 −0,5 0,5 1,5 v mierke
    z.daj(&[(0x56_4342, 24), (1, 16), (2, 24), (0, 2), (0, 5), (0, 5), (0, 4)]);
    z.daj(&[(0x56_4342, 24), (1, 16), (4, 24), (0, 2), (1, 5), (1, 5), (1, 5), (1, 5), (1, 4)]);
    let exponent = 787 - mierka;
    z.daj(&[(1 << 31 | exponent << 21 | 3, 32), (exponent << 21 | 2, 32), (1, 4), (0, 1)]);
    z.daj(&[(0, 2), (1, 2), (2, 2), (3, 2)]);
    z.daj(&[(0, 6), (0, 16)]);
    // podlaha druhu 1 bez vnútorných bodov, koniec na 512
    z.daj(&[(0, 6), (1, 16), (0, 5), (0, 2), (9, 4)]);
    // zvyšok druhu 1 od 0 po 512 v úsekoch po 64
    z.daj(&[(0, 6), (1, 16), (0, 24), (512, 24), (63, 24), (0, 6), (0, 8), (1, 3), (0, 1), (1, 8)]);
    z.daj(&[(0, 6), (0, 16), (0, 1), (0, 1), (0, 2), (0, 8), (0, 8), (0, 8)]);
    z.daj(&[(1, 6), (0, 1), (0, 32), (0, 8), (1, 1), (0, 32), (0, 8), (1, 1)]);
    [prva, b"\x03vorbis\0\0\0\0\0\0\0\0\x01".to_vec(), [b"\x05vorbis".to_vec(), z.bajty()].concat()]
}

/// Zvukový paket s náhodným spektrom.
pub(crate) fn paket(dlhy: bool, kanalov: u8, n: &mut Nahoda) -> Vec<u8> {
    let mut z = Zapis::default();
    z.daj(&[(0, 1), (dlhy.into(), 1)]);
    if dlhy {
        z.daj(&[(3, 2)]);
    }
    for _ in 0..kanalov {
        z.daj(&[(1, 1), (200, 8), (180, 8)]);
    }
    let ciar = BLOKY[usize::from(dlhy)] / 2 * usize::from(kanalov);
    z.daj(&vec![(0, 1); ciar / 64]);
    z.0.extend((0..2 * ciar).map(|_| n.dalsie() & 1 == 1));
    z.bajty()
}

fn konfiguracia(kanalov: u8, mierka: u32) -> Vec<u8> {
    let [a, b, c] = hlavicky(kanalov, mierka);
    zabal([&a, &b, &c])
}

fn dekoduj(d: &mut VorbisDekoder, data: &[u8]) -> Vec<f32> {
    let mut blok = BlokZvuku::f32(0, RozlozenieKanalov::MONO);
    d.dekoduj(&Paket { data: data.to_vec(), ..Paket::default() }, &mut blok).unwrap();
    blok.over().unwrap();
    match blok.vzorky {
        VzorkyZvuku::F32(v) => v,
        v => panic!("{v:?}"),
    }
}

#[test]
fn dlzky_blokov_a_navrat_po_posune() {
    let k = konfiguracia(2, 0);
    let mut n = Nahoda::zo_semienka(1);
    let dlhe = [false, true, true, false, false, true];
    let pakety: Vec<_> = dlhe.iter().map(|d| paket(*d, 2, &mut n)).collect();
    let dlzky = Dlzky::z_konfiguracie(&k).unwrap();
    assert!(pakety.iter().zip(dlhe).all(|(p, d)| dlzky.blok(p) == Some(BLOKY[usize::from(d)])));
    let mut d = VorbisDekoder::novy(&k).unwrap();
    let zvuk: Vec<_> = pakety.iter().map(|p| dekoduj(&mut d, p)).collect();
    assert_eq!(zvuk.iter().map(|z| z.len() / 2).collect::<Vec<_>>(), [0, 320, 512, 320, 128, 320]);
    assert!(zvuk[2].iter().any(|x| x.abs() > 0.01));
    // po posune prvý paket nedá nič a od druhého je všetko rovnaké
    d.reset();
    assert!(dekoduj(&mut d, &pakety[2]).is_empty());
    assert_eq!(dekoduj(&mut d, &pakety[3]), zvuk[3]);
}

#[test]
fn nove_hlavicky_medzi_zvukom() {
    let mut n = Nahoda::zo_semienka(2);
    let pakety: Vec<_> = (0..4).map(|_| paket(true, 1, &mut n)).collect();
    let mut d = VorbisDekoder::novy(&konfiguracia(1, 0)).unwrap();
    let hlasne = pakety.iter().map(|p| dekoduj(&mut d, p)).next_back().unwrap();
    for h in hlavicky(1, 3) {
        assert!(dekoduj(&mut d, &h).is_empty());
    }
    let tiche = pakety.iter().map(|p| dekoduj(&mut d, p)).next_back().unwrap();
    assert!(hlasne.iter().zip(&tiche).all(|(a, b)| (a - 8.0 * b).abs() < 1e-4 * a.abs().max(0.01)));
    let mut blok = BlokZvuku::f32(0, RozlozenieKanalov::MONO);
    for zly in [&[][..], &[5], &hlavicky(1, 0)[2]] {
        assert!(d.dekoduj(&Paket { data: zly.to_vec(), ..Paket::default() }, &mut blok).is_err());
        blok.over().unwrap();
    }
}

/// Poškodené hlavičky a pakety: chyba alebo zvuk, nikdy pád ani nekonečno blokov.
#[test]
fn poskodene_toky() {
    let (pokusov, mut n) = crate::fuzzer::pokusy(20_000, 20, 3);
    let mut otvorenych = 0;
    for i in 0..pokusov {
        let kanalov = 1 + (i % 3) as u8;
        let mut h = hlavicky(kanalov, 0);
        for _ in 0..n.dalsie() % 4 {
            let kde = 7 + n.dalsie() as usize % (h[2].len() - 7);
            h[2][kde] ^= 1 << (n.dalsie() % 8);
        }
        let Ok(mut d) = VorbisDekoder::novy(&zabal([&h[0], &h[1], &h[2]])) else { continue };
        otvorenych += 1;
        let mut blok = BlokZvuku::f32(0, RozlozenieKanalov::MONO);
        for _ in 0..4 {
            let mut data = paket(n.dalsie() & 1 == 1, kanalov, &mut n);
            data.truncate(1 + n.dalsie() as usize % data.len());
            for _ in 0..n.dalsie() % 4 {
                let kde = n.dalsie() as usize % data.len();
                data[kde] = n.dalsie() as u8;
            }
            if d.dekoduj(&Paket { data, ..Paket::default() }, &mut blok).is_ok() {
                assert!(blok.ramcov <= 4096);
            }
            blok.over().unwrap();
        }
    }
    assert!(otvorenych > pokusov / 4, "{otvorenych}");
}
