//! H433: úprava zvuku v prehrávaní (`Prehravanie::nastav_upravu_zvuku`) – 432 Hz v LÝRE robí balík
//! `lyra-ladenie`; tu sa overuje len zapojenie: úprava dostane plávajúce vzorky každého bloku pred prevodom na HDMI,
//! blok ostane rovnako dlhý a posun úpravu preruší. Bez úpravy sa nič nemení.

use orchidea_media::limity::Limity;
use orchidea_media::prehravanie::{Prehravanie, VolbyPrehravania};
use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
use orchidea_media::zvuk::{BlokZvuku, UpravaZvuku, VzorkyZvuku};
use orchidea_media::{PametovyZdroj, Posun};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Skúšobná úprava: stíši všetko a počíta bloky, rámce a prerušenia.
#[derive(Debug, Default)]
struct Ticho {
    blokov: Arc<AtomicUsize>,
    ramcov: Arc<AtomicUsize>,
    preruseni: Arc<AtomicUsize>,
    plavajuce: Arc<Mutex<bool>>,
    replaygain: Arc<Mutex<Option<Option<f32>>>>,
    /// `true` = úprava nemá čo robiť
    netreba: Arc<AtomicBool>,
}

impl UpravaZvuku for Ticho {
    fn treba(&mut self) -> bool {
        !self.netreba.load(Ordering::Relaxed)
    }

    fn oneskorenie_ns(&self) -> i64 {
        5_000_000
    }

    fn uprav(&mut self, blok: &mut BlokZvuku) {
        self.blokov.fetch_add(1, Ordering::Relaxed);
        self.ramcov.fetch_add(blok.ramcov, Ordering::Relaxed);
        if let VzorkyZvuku::F32(v) = &mut blok.vzorky {
            *self.plavajuce.lock().unwrap() = true;
            v.iter_mut().for_each(|x| *x = 0.0);
        }
    }

    fn prerusenie(&mut self) {
        self.preruseni.fetch_add(1, Ordering::Relaxed);
    }

    fn replaygain(&mut self, rg: Option<&orchidea_media::znacky::ReplayGain>) {
        *self.replaygain.lock().unwrap() = Some(rg.and_then(|r| r.stopa_db));
    }
}

fn otvor() -> Prehravanie {
    let d = include_bytes!("data/stereo16_lpc.flac").to_vec();
    let k = orchidea_media::otvor(PametovyZdroj::novy(d), Limity::default()).expect("FLAC");
    let hdmi = SchopnostiHdmi {
        formaty: vec![FormatVzoriekHdmi::S16Le],
        max_kanalov: 2,
        frekvencie: vec![44_100, 48_000],
        max_bitov: 16,
        ..SchopnostiHdmi::default()
    };
    Prehravanie::otvor(k, &hdmi, &VolbyPrehravania::default()).expect("prehrávanie")
}

/// Bloky zvuku (bajty, rámce) až po koniec alebo `najviac`.
fn bloky(p: &mut Prehravanie, najviac: usize) -> Vec<(Vec<u8>, usize)> {
    let mut v = Vec::new();
    while v.len() < najviac {
        match p.dalsi_zvuk() {
            Ok(Some(z)) => v.push((z.data, z.ramcov)),
            _ => break,
        }
    }
    v
}

#[test]
fn uprava_dostane_kazdy_blok_a_blok_ostane_rovnako_dlhy() {
    let mut bez = otvor();
    assert!(!bez.ma_upravu_zvuku());
    let povodne = bloky(&mut bez, 50);
    assert!(!povodne.is_empty());
    assert!(povodne.iter().any(|(d, _)| d.iter().any(|&b| b != 0)), "skúšobný súbor nie je ticho");

    let t = Ticho::default();
    let (blokov, ramcov, preruseni, plavajuce, replaygain) =
        (t.blokov.clone(), t.ramcov.clone(), t.preruseni.clone(), t.plavajuce.clone(), t.replaygain.clone());
    let mut p = otvor();
    p.nastav_upravu_zvuku(Some(Box::new(t)));
    assert!(p.ma_upravu_zvuku());
    // pri zapnutí úprava dostane ReplayGain súboru (skúšobný FLAC ho nemá)
    assert_eq!(*replaygain.lock().unwrap(), Some(None));
    let upravene = bloky(&mut p, 50);
    assert_eq!(upravene.len(), povodne.len());
    for ((d0, n0), (d1, n1)) in povodne.iter().zip(&upravene) {
        assert_eq!((n0, d0.len()), (n1, d1.len()), "rovnako dlhý blok");
        assert!(d1.iter().all(|&b| b == 0), "úprava stíšila blok");
    }
    assert_eq!(blokov.load(Ordering::Relaxed), upravene.len());
    assert_eq!(ramcov.load(Ordering::Relaxed), upravene.iter().map(|(_, n)| n).sum::<usize>());
    assert!(*plavajuce.lock().unwrap(), "celé vzorky FLAC sa pred úpravou prevedú na plávajúce");
    // posun preruší úpravu
    assert_eq!(preruseni.load(Ordering::Relaxed), 0);
    p.posun(0, Posun::Presny).expect("posun");
    assert_eq!(preruseni.load(Ordering::Relaxed), 1);
    // vypnutie: zvuk znova bez úpravy
    p.nastav_upravu_zvuku(None);
    let znova = bloky(&mut p, 5);
    assert!(znova.iter().any(|(d, _)| d.iter().any(|&b| b != 0)));
}

/// Úprava, ktorá nemá čo robiť, blok vôbec nedostane; keď začne, oneskorenie sa odčíta od času bloku.
#[test]
fn uprava_bez_prace_a_oneskorenie() {
    let bloky = |p: &mut Prehravanie, n: usize| -> Vec<(Vec<u8>, i64)> {
        (0..n).map(|_| p.dalsi_zvuk().unwrap().unwrap()).map(|z| (z.data, z.pts_ns.unwrap())).collect()
    };
    let povodne = bloky(&mut otvor(), 4);
    let t = Ticho::default();
    t.netreba.store(true, Ordering::Relaxed);
    let (netreba, blokov) = (t.netreba.clone(), t.blokov.clone());
    let mut p = otvor();
    p.nastav_upravu_zvuku(Some(Box::new(t)));
    assert_eq!(bloky(&mut p, 2), povodne[..2], "zvuk do bajtu rovnaký");
    assert_eq!(blokov.load(Ordering::Relaxed), 0);
    netreba.store(false, Ordering::Relaxed);
    for ((data, cas), (_, povodny)) in bloky(&mut p, 2).iter().zip(&povodne[2..]) {
        assert!(data.iter().all(|b| *b == 0));
        assert_eq!(*cas, povodny - 5_000_000);
    }
}
