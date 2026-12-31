// SPDX-License-Identifier: Apache-2.0
//! **Hlasitosť skladby pred hraním.** Skladba bez značky ReplayGain dostane jeden zisk na celú dĺžku podľa odhadu
//! z niekoľkých krátkych miest rozložených po nej. Dekóduje sa tak asi desatina skladby, raz, a hlasitosť sa potom počas
//! hrania nehýbe.

use crate::prehravac::Zdroj;
use lyra_ladenie::hudba::{Odhad, Odhadovac, OvladanieHudby};
use orchidea_jadro::Vysledok;
use orchidea_media::kontajner::{self, Kontajner, Posun};
use orchidea_media::limity::Limity;
use orchidea_media::stopa::DruhStopy;
use orchidea_media::zdroj::{SuborovyZdroj, ZdrojBajtov};
use orchidea_media::zvuk::{BlokZvuku, RozlozenieKanalov, dekoder_zvuku};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

/// Po takých kusoch sa pri odhade číta; zvyčajná dávka čítačky by pri dvanástich miestach prečítala celý súbor.
const KUS: usize = 256 << 10;
const MIEST: i64 = 12;
const MIESTO_NS: i64 = 2_000_000_000;
/// Bloky hneď po skoku: niektoré dekodéry sa po ňom ešte len chytajú.
const NABEH: usize = 3;
/// Toľko chýb za sebou na jednom mieste: skúsi sa ďalšie.
const CHYB: usize = 50;
/// Tak dlho smie odhad zdržať začiatok skladby, na ktorú človek klikol. Z pomalého disku sa dopočíta počas hrania.
pub const PRED_ZACIATKOM: Duration = Duration::from_millis(300);
/// Skladba pripravená vopred má času dosť.
pub const VOPRED: Duration = Duration::from_secs(5);
/// Dlhšie sa nemeria; z menej než polovice miest sa odhad neurobí a hlasitosť sa zmeria za behu.
const NAJDLHSIE: Duration = Duration::from_secs(4);

/// Súbor na odhad: číta sa po malých kusoch a bez čítania dopredu.
#[derive(Debug)]
struct PoKuskoch(SuborovyZdroj);

impl ZdrojBajtov for PoKuskoch {
    fn dlzka(&self) -> u64 {
        self.0.dlzka()
    }
    fn citaj_na(&self, pozicia: u64, ciel: &mut [u8]) -> Vysledok<usize> {
        self.0.citaj_na(pozicia, ciel)
    }
    fn davka(&self) -> Option<usize> {
        Some(KUS)
    }
}

/// Odhad zo súboru na disku.
pub(crate) fn zo_suboru(cesta: &Path) -> Option<Odhad> {
    let z = PoKuskoch(SuborovyZdroj::otvor(cesta).ok()?);
    odhadni(kontajner::otvor(z, Limity::default()).ok()?, NAJDLHSIE)
}

/// `None`, keď sa skladba nedá čítať alebo je na zmeraných miestach ticho.
pub fn odhadni(mut k: Box<dyn Kontajner>, najdlhsie: Duration) -> Option<Odhad> {
    let zaciatok = Instant::now();
    let i = k.stopy().iter().position(|s| s.druh == DruhStopy::Zvuk)?;
    let mut dekoder = dekoder_zvuku(&k.stopy()[i]).ok()?;
    let trvanie = k.trvanie_ns().unwrap_or(0);
    let mut o = Odhadovac::default();
    let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO);
    // krátka skladba celá, z dlhej po mieste z rovnakých dielov, napreskok, aby aj prvé pokryli celú
    let kratka = trvanie < MIEST * MIESTO_NS * 5 / 4;
    let miesta = if kratka { 1 } else { MIEST };
    for n in 0..miesta {
        if zaciatok.elapsed() > najdlhsie {
            if n < MIEST / 2 {
                return None;
            }
            break;
        }
        let nabeh = if kratka { 0 } else { NABEH };
        if !kratka {
            // v každom diele inde (zlatý rez), aby sa miesta nezhodli s pravidelnou stavbou skladby
            let (diel, posun) = (trvanie / MIEST, (n * 618 + 300) % 1_000);
            let od = diel * (n * 5 % MIEST) + (diel - MIESTO_NS) / 1_000 * posun;
            k.posun(od, Posun::KlucovyPred).ok()?;
            dekoder.reset();
            o.ine_miesto();
        }
        let (mut zmerane, mut blokov, mut chyb) = (0, 0, 0);
        while (kratka || zmerane < MIESTO_NS) && chyb < CHYB {
            let Ok(Some(p)) = k.dalsi_paket() else { break };
            if p.stopa != i {
                continue;
            }
            if dekoder.dekoduj(&p, &mut blok).is_err() {
                chyb += 1;
                continue;
            }
            (chyb, blokov) = (0, blokov + 1);
            if blokov > nabeh {
                o.pridaj(&mut blok);
                zmerane += blok.ramcov as i64 * 1_000_000_000 / i64::from(blok.frekvencia.max(1));
            }
        }
    }
    o.odhad()
}

/// Zdroj skladby `cesta` s číslom `cislo`, ktorý pri prvom otvorení odhadne jej hlasitosť, ak ju treba: vyrovnanie je
/// zapnuté a súbor značku nemá. Čaká naň najviac `najdlhsie`, potom sa dopočíta na pozadí. Ďalšie otvorenia už nezdrží.
pub fn s_odhadom(
    z: Zdroj,
    cesta: PathBuf,
    (ovladanie, cislo): (Arc<OvladanieHudby>, u64),
    najdlhsie: Duration,
) -> Zdroj {
    let skusene = AtomicBool::new(false);
    Box::new(move |stopa| {
        let k = z(stopa)?;
        let treba = ovladanie.vyrovnava() && k.znacky().and_then(|z| z.replaygain()).is_none();
        if treba && !skusene.swap(true, Ordering::Relaxed) {
            let (cesta, ovladanie) = (cesta.clone(), ovladanie.clone());
            let (hotovo, cakaj) = channel();
            thread::spawn(move || {
                if let Some(o) = zo_suboru(&cesta) {
                    ovladanie.odhad(cislo, o);
                }
                let _ = hotovo.send(());
            });
            let _ = cakaj.recv_timeout(najdlhsie);
        }
        Ok(k)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;
    use lyra_ladenie::hudba::ZvukHudby;
    use orchidea_jadro::Zlomok;
    use orchidea_media::PametovyZdroj;
    use orchidea_media::kontajner::FormatKontajnera;
    use orchidea_media::paket::Paket;
    use orchidea_media::stopa::{CisloPcm, Kodek, ParametreZvuku, PopisPcm, PoradieBajtov, Stopa};

    /// Šum, ktorého sila sa po častiach mení ako v piesni.
    #[derive(Debug)]
    struct Piesen {
        stopy: Vec<Stopa>,
        sekund: i64,
        teraz: i64,
        ticho: bool,
    }

    impl Piesen {
        fn nova(sekund: i64, ticho: bool) -> Self {
            let pcm = PopisPcm {
                bitov: 16,
                bajtov: 2,
                poradie: PoradieBajtov::MaloKoncove,
                cislo: CisloPcm::SoZnamienkom,
            };
            let mut z = Stopa::nova(1, Kodek::Pcm(pcm), Zlomok::novy(1, 48_000).unwrap());
            let rozlozenie = RozlozenieKanalov::STEREO;
            z.zvuk = Some(ParametreZvuku { frekvencia: 48_000, kanalov: 2, rozlozenie, bitov: Some(16) });
            Self { stopy: vec![z], sekund, teraz: 0, ticho }
        }
    }

    impl Kontajner for Piesen {
        fn format(&self) -> FormatKontajnera {
            FormatKontajnera::Flac
        }
        fn stopy(&self) -> &[Stopa] {
            &self.stopy
        }
        fn trvanie_ns(&self) -> Option<i64> {
            Some(self.sekund * 1_000_000_000)
        }
        fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
            if self.teraz >= self.sekund * 48_000 {
                return Ok(None);
            }
            // úvod, potom striedavo sloha a o 6 dB hlasnejší refrén po 25 sekundách
            let s = self.teraz / 48_000;
            let sila = match s {
                _ if self.ticho => 0.0,
                0..12 => 1_000.0,
                _ if s / 25 % 2 == 0 => 5_000.0,
                _ => 10_000.0,
            };
            let mut x = self.teraz as u32 | 1;
            let data = (0..4_800)
                .flat_map(|_| {
                    x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let v = (((x >> 8) as f32 / (1 << 23) as f32 - 1.0) * sila) as i16;
                    [v.to_le_bytes(); 2]
                })
                .flatten()
                .collect();
            let pts = Some(self.teraz);
            self.teraz += 4_800;
            Ok(Some(Paket { data, pts, klucovy: true, ..Paket::default() }))
        }
        fn posun(&mut self, ciel: i64, _: Posun) -> Vysledok<i64> {
            self.teraz = ciel / 100_000_000 * 4_800;
            Ok(self.teraz / 48 * 1_000_000)
        }
    }

    fn cela(mut k: Piesen) -> f64 {
        let mut o = Odhadovac::default();
        let mut d = dekoder_zvuku(&k.stopy[0]).unwrap();
        let mut b = BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO);
        while let Some(p) = k.dalsi_paket().unwrap() {
            d.dekoduj(&p, &mut b).unwrap();
            o.pridaj(&mut b);
        }
        o.odhad().unwrap().lufs
    }

    #[test]
    fn odhad_sedi_s_celou_skladbou() {
        for sekund in [8, 95, 240, 500] {
            let naozaj = cela(Piesen::nova(sekund, false));
            let o = odhadni(Box::new(Piesen::nova(sekund, false)), Duration::from_secs(60)).unwrap();
            println!("{sekund} s: odhad {:.1}, naozaj {naozaj:.1} LUFS", o.lufs);
            assert!((o.lufs - naozaj).abs() < 1.0, "{sekund}: {} oproti {naozaj}", o.lufs);
            assert!(o.spicka > 0.03 && o.spicka < 0.32);
        }
        assert_eq!(
            odhadni(Box::new(Piesen::nova(100, true)), Duration::from_secs(60)),
            None,
            "ticho nič nepovie"
        );
    }

    #[test]
    fn skutocne_subory() {
        let sila = f64::from(12_000.0f32 / 32_768.0).log10() * 20.0;
        for d in [
            include_bytes!("../../../media/tests/data/spoj/ton-a.flac").as_slice(),
            include_bytes!("../../../media/tests/data/spoj/ton-a.mp3"),
            include_bytes!("../../../media/tests/data/spoj/ton-a.m4a"),
            include_bytes!("../../../media/tests/data/spoj/ton-a.opus"),
        ] {
            let otvor = || orchidea_media::otvor(PametovyZdroj::novy(d.to_vec()), Limity::default()).unwrap();
            let o = odhadni(otvor(), VOPRED).unwrap();
            // tón 440 Hz v oboch kanáloch má hlasitosť o málo nižšiu než jeho sila
            assert!((sila - 1.6..sila).contains(&o.lufs), "{o:?}");
            let cesta = std::env::temp_dir().join(format!("orchidea-odhad-{}", std::process::id()));
            std::fs::write(&cesta, d).unwrap();
            let ovladanie = Arc::new(OvladanieHudby::default());
            let kam = (ovladanie.clone(), 1);
            let z = s_odhadom(Box::new(move |_| Ok(otvor())), cesta.clone(), kam, VOPRED);
            assert!(z(None).is_ok() && !ovladanie.ma_odhad(1), "vyrovnanie je vypnuté");
            ovladanie.nastav(ZvukHudby { vyrovnat: true, ladenie: false });
            assert!(z(None).is_ok());
            std::fs::remove_file(&cesta).unwrap();
            assert!(ovladanie.ma_odhad(1));
        }
    }
}
