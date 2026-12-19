//! Fuzzer balíka `media` (R211): náhodné a pozmenené vstupy nesmú spôsobiť pád ani zacyklenie – len chybu.
//! Etapa L0 pokrýva rozpoznanie kontajnera, konfigurácie avcC a hvcC, prevod jednotiek NAL na Annex B,
//! prevodník videa (R5a) a prekladanie zvuku (R5b). Každá ďalšia čítačka a dekodér sa pridá sem.
//! Semienko je pevné – chyba sa dá zopakovať; dlhý beh cez ORCHIDEA_FUZZER a ORCHIDEA_FUZZER_SEMIENKO.

mod spolocne;

use orchidea_jadro::nahoda::Nahoda;
use orchidea_media::cas::zakladna_z_ns;
use orchidea_media::flac::FlacDekoder;
use orchidea_media::flac_subor::FlacSubor;
use orchidea_media::mkv::Mkv;
use orchidea_media::mp4::Mp4;
use orchidea_media::r5::{self, HlbkaPcm, PrevodnikVidea};
use orchidea_media::{
    BlokZvuku, Kodek, Kontajner, Limity, Paket, PametovyZdroj, Posun, RozlozenieKanalov, Stopa, VzorkyZvuku,
    rozpoznaj,
};

fn pocet_pokusov() -> usize {
    let zaklad = if cfg!(debug_assertions) { 2_000 } else { 10_000 };
    std::env::var("ORCHIDEA_FUZZER").ok().and_then(|v| v.parse().ok()).unwrap_or(zaklad)
}

fn nahoda(semienko: u64) -> Nahoda {
    let extra: u64 = std::env::var("ORCHIDEA_FUZZER_SEMIENKO").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    Nahoda::zo_semienka(semienko ^ extra.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

fn bajty(n: &mut Nahoda, najviac: u64) -> Vec<u8> {
    let l = n.mensie_ako(najviac + 1) as usize;
    (0..l).map(|_| n.dalsie() as u8).collect()
}

fn zmutuj(zaklad: &[u8], n: &mut Nahoda) -> Vec<u8> {
    let mut d = zaklad.to_vec();
    for _ in 0..1 + n.mensie_ako(4) {
        if d.is_empty() {
            break;
        }
        let i = n.mensie_ako(d.len() as u64) as usize;
        match n.mensie_ako(6) {
            0..=2 => d[i] = n.dalsie() as u8,
            3 => d[i] ^= 1 << n.mensie_ako(8),
            4 => d.insert(i, n.dalsie() as u8),
            _ => d.truncate(i),
        }
    }
    d
}

/// Platný avcC (SPS, PPS) a hvcC (VPS, SPS, PPS) ako základ mutácií.
fn zaklady_konfiguracie() -> (Vec<u8>, Vec<u8>) {
    let avcc = vec![1, 0x64, 0, 0x28, 0xFF, 0xE1, 0, 4, 0x67, 0x64, 0, 0x28, 1, 0, 3, 0x68, 0xEE, 0x3C];
    let mut hvcc = vec![
        1u8, 1, 0x60, 0, 0, 0, 0x90, 0, 0, 0, 0, 0, 0x5D, 0xF0, 0, 0xFC, 0xFD, 0xF8, 0xF8, 0, 0, 0x0F, 3,
    ];
    for (typ, nal) in [(32u8, &[0x40u8, 1, 0x0C][..]), (33, &[0x42, 1, 1][..]), (34, &[0x44, 1, 0xC1][..])] {
        hvcc.extend_from_slice(&[0x80 | typ, 0, 1, 0, nal.len() as u8]);
        hvcc.extend_from_slice(nal);
    }
    (avcc, hvcc)
}

#[test]
fn rozpoznanie_kontajnera() {
    let mut n = nahoda(1);
    let mut zaklady = vec![
        vec![0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x86, 0x81, 1],
        b"\0\0\0\x18ftypisom\0\0\x02\0isomiso2".to_vec(),
    ];
    let mut ts = vec![0u8; 188 * 3];
    for k in 0..3 {
        ts[k * 188] = 0x47;
    }
    zaklady.push(ts);
    for i in 0..pocet_pokusov() {
        let d = if i % 4 == 0 { bajty(&mut n, 600) } else { zmutuj(&zaklady[i % zaklady.len()], &mut n) };
        let _ = rozpoznaj(&d);
    }
}

#[test]
fn konfiguracia_a_annex_b() {
    let mut n = nahoda(2);
    let (avcc, hvcc) = zaklady_konfiguracie();
    for i in 0..pocet_pokusov() {
        let a = if i % 5 == 0 { bajty(&mut n, 64) } else { zmutuj(&avcc, &mut n) };
        let _ = r5::avcc(&a);
        let h = if i % 5 == 0 { bajty(&mut n, 64) } else { zmutuj(&hvcc, &mut n) };
        let _ = r5::hvcc(&h);
        let p = bajty(&mut n, 256);
        let mut v = Vec::new();
        if let Ok(k) = r5::annex_b_z_dlzok(&p, 1 + (i % 4) as u8, &mut v) {
            // každá úspešne prevedená jednotka má štartovací kód a výstup nie je dlhší ako vstup + kódy
            assert!(v.len() <= p.len() + 4 * k);
        }
    }
}

#[test]
fn prevodnik_videa() {
    let mut n = nahoda(3);
    let (avcc, hvcc) = zaklady_konfiguracie();
    let zakladna = zakladna_z_ns(1_000_000).unwrap();
    for i in 0..pocet_pokusov() / 4 {
        let (kodek, konfig) = match i % 4 {
            0 => (Kodek::H264, zmutuj(&avcc, &mut n)),
            1 => (Kodek::Hevc, zmutuj(&hvcc, &mut n)),
            2 => (Kodek::Av1, bajty(&mut n, 16)),
            _ => (Kodek::Mpeg2Video, bajty(&mut n, 16)),
        };
        let mut s = Stopa::nova(1, kodek, zakladna);
        s.konfiguracia = konfig;
        let Ok(mut pv) = PrevodnikVidea::novy(&s) else { continue };
        let mut posledne = 0;
        for _ in 0..8 {
            let paket = Paket {
                data: bajty(&mut n, 128),
                pts: Some(n.dalsie() as i64),
                trvanie: Some(n.mensie_ako(100) as i64),
                klucovy: n.mensie_ako(2) == 0,
                ..Paket::default()
            };
            if let Ok(v) = pv.prevod(&paket) {
                assert!(v.id > posledne, "id musí stúpať");
                posledne = v.id;
            }
        }
    }
}

#[test]
fn prekladanie_zvuku() {
    let mut n = nahoda(4);
    for i in 0..pocet_pokusov() / 4 {
        let kanalov = 1 + n.mensie_ako(8) as u8;
        let ramcov = n.mensie_ako(64) as usize;
        let rozlozenie = RozlozenieKanalov::predvolene(kanalov).unwrap();
        let pocet = kanalov as usize * ramcov + if i % 7 == 0 { 1 } else { 0 };
        let vzorky = if i % 2 == 0 {
            let bitov = 1 + n.mensie_ako(32) as u8;
            VzorkyZvuku::Cele { bitov, data: (0..pocet).map(|_| n.dalsie() as i32).collect() }
        } else {
            VzorkyZvuku::F32((0..pocet).map(|_| f32::from_bits(n.dalsie() as u32)).collect())
        };
        let blok = BlokZvuku { frekvencia: 48_000, rozlozenie, ramcov, vzorky, pts_ns: None };
        for h in [HlbkaPcm::S16, HlbkaPcm::S32] {
            let mut v = Vec::new();
            match r5::prekladaj(&blok, h, &mut v) {
                Ok(()) => assert_eq!(v.len(), pocet * if h == HlbkaPcm::S16 { 2 } else { 4 }),
                Err(_) => assert!(pocet != kanalov as usize * ramcov || ramcov == 0 && pocet == 0),
            }
        }
    }
}

/// Prísne limity – fuzzer nesmie alokovať veľa pamäte ani pri „platnej“ obrovskej veľkosti v hlavičke.
fn prisne() -> Limity {
    Limity { prvok: 1 << 20, paket: 1 << 20, index: 1 << 20, stop: 16, hlbka: 8 }
}

fn zaklady_matrosky() -> Vec<Vec<u8>> {
    use spolocne::*;
    let (typ, _) = typicky(2, true);
    let (bez_cues, _) = typicky(3, false);
    let mut zivy = ebml("webm");
    zivy.extend(neznamy(0x18538067));
    zivy.extend(info(1_000_000, 0.0));
    zivy.extend(stopy(&[stopa(1, 2, "A_OPUS", &[zvuk(48000.0, 2)]), stopa(2, 1, "V_VP9", &[video(64, 48)])]));
    for z in 0..3u64 {
        let ramce: [&[u8]; 3] = [&[1; 30], &[2; 7], &[3; 5]];
        let bloky = vec![
            prvok(0xA3, &telo_bloku(1, 0, 0x82, &ramce)),
            prvok(0xA3, &telo_bloku(1, 10, 0x86, &ramce)),
            prvok(0xA3, &telo_bloku(2, 5, 0x84, &[&[4; 4], &[5; 4]])),
            prvok(
                0xA0,
                &spoj(&[
                    prvok(0xA1, &telo_bloku(2, 30, 0, &[&[6, 7]])),
                    uint(0x9B, 30),
                    prvok(0xFB, &[0xFF]),
                ]),
            ),
        ];
        zivy.extend(zhluk_neznamy(z * 100, &bloky));
    }
    vec![typ, bez_cues, zivy]
}

#[test]
fn matroska() {
    let mut n = nahoda(5);
    let zaklady = zaklady_matrosky();
    let mut otvorenych = 0;
    for i in 0..pocet_pokusov() / 4 {
        let d = if i % 10 == 0 { bajty(&mut n, 400) } else { zmutuj(&zaklady[i % zaklady.len()], &mut n) };
        let Ok(mut m) = Mkv::otvor(PametovyZdroj::novy(d), prisne()) else { continue };
        otvorenych += 1;
        let stopy = m.stopy().len();
        for _ in 0..2_000 {
            match m.dalsi_paket() {
                Ok(Some(p)) => assert!(p.stopa < stopy),
                _ => break,
            }
        }
        let ciel = n.mensie_ako(5_000_000_000) as i64 - 1_000_000_000;
        let sposob = if n.mensie_ako(2) == 0 { Posun::KlucovyPred } else { Posun::Presny };
        if m.posun(ciel, sposob).is_ok() {
            for _ in 0..200 {
                if !matches!(m.dalsi_paket(), Ok(Some(_))) {
                    break;
                }
            }
        }
    }
    assert!(otvorenych > pocet_pokusov() / 40, "mutácie musia často ostať otvoriteľné ({otvorenych})");
}

fn subory_flac() -> Vec<Vec<u8>> {
    // vložené do programu skúšok – fuzzer beží rovnako vo WebAssembly, na Androide aj v QEMU
    vec![
        include_bytes!("data/stereo16_lpc.flac").to_vec(),
        include_bytes!("data/kanaly6_24b.flac").to_vec(),
        include_bytes!("data/mono8_pevny.flac").to_vec(),
    ]
}

#[test]
fn flac_subory_a_dekoder() {
    let mut n = nahoda(6);
    let zaklady = subory_flac();
    let mut blok = BlokZvuku::cele(0, RozlozenieKanalov::STEREO, 16);
    for i in 0..pocet_pokusov() / 20 {
        let d = if i % 10 == 0 { bajty(&mut n, 400) } else { zmutuj(&zaklady[i % zaklady.len()], &mut n) };
        let Ok(mut f) = FlacSubor::otvor(PametovyZdroj::novy(d), prisne()) else { continue };
        let Ok(mut dek) = FlacDekoder::novy(&f.stopy()[0].konfiguracia, None) else { continue };
        for _ in 0..64 {
            match f.dalsi_paket() {
                Ok(Some(p)) => {
                    let _ = dek.dekoduj_ramec(&p.data, &mut blok);
                }
                _ => break,
            }
        }
        let _ = f.posun(n.mensie_ako(200_000_000) as i64, Posun::Presny);
        let _ = f.dalsi_paket();
    }
}

#[test]
fn flac_ramce_s_platnym_crc() {
    // mutácie vnútri rámca s prepočítaným CRC-16 – dekodér musí prejsť cez podrámce a zvyšky, nie skončiť na CRC
    let mut n = nahoda(7);
    let mut ramce = Vec::new();
    let mut konfiguracie = Vec::new();
    for d in subory_flac() {
        let mut f = FlacSubor::otvor(PametovyZdroj::novy(d), Limity::default()).unwrap();
        let k = f.stopy()[0].konfiguracia.clone();
        while let Some(p) = f.dalsi_paket().unwrap() {
            ramce.push((konfiguracie.len(), p.data));
        }
        konfiguracie.push(k);
    }
    let mut blok = BlokZvuku::cele(0, RozlozenieKanalov::STEREO, 16);
    for i in 0..pocet_pokusov() / 4 {
        let (k, r) = &ramce[i % ramce.len()];
        let mut m = zmutuj(r, &mut n);
        if m.len() > 8 {
            let l = m.len() - 2;
            let c = orchidea_media::flac::crc16(&m[..l]);
            m[l..].copy_from_slice(&c.to_be_bytes());
        }
        let mut d = FlacDekoder::novy(&konfiguracie[*k], None).unwrap();
        let _ = d.dekoduj_ramec(&m, &mut blok);
    }
}

#[test]
fn mp4_a_mov() {
    use spolocne::mp4::*;
    let mut n = nahoda(8);
    let pcm = (0..2_000u32).map(|i| ((i as u16).to_be_bytes().to_vec(), 1, 0, true)).collect();
    let zaklady = [
        typicky(1, false, false),
        typicky(1, true, true),
        fragmentovany(3),
        subor(
            &[StopaMp4 {
                id: 1,
                video: false,
                mierka: 8_000,
                vzorky: pcm,
                vzoriek_v_kusku: 500,
                uprava: None,
                zaznam: zvuk(b"twos", 1, 16, 8_000, &[]),
            }],
            false,
            false,
            true,
        ),
    ];
    let mut otvorenych = 0;
    for i in 0..pocet_pokusov() / 4 {
        let d = if i % 10 == 0 { bajty(&mut n, 400) } else { zmutuj(&zaklady[i % zaklady.len()], &mut n) };
        let Ok(mut m) = Mp4::otvor(PametovyZdroj::novy(d), prisne()) else { continue };
        otvorenych += 1;
        let stopy = m.stopy().len();
        for _ in 0..2_000 {
            match m.dalsi_paket() {
                Ok(Some(p)) => assert!(p.stopa < stopy),
                _ => break,
            }
        }
        let sposob = if n.mensie_ako(2) == 0 { Posun::KlucovyPred } else { Posun::Presny };
        if m.posun(n.mensie_ako(4_000_000_000) as i64, sposob).is_ok() {
            for _ in 0..100 {
                if !matches!(m.dalsi_paket(), Ok(Some(_))) {
                    break;
                }
            }
        }
    }
    assert!(otvorenych > pocet_pokusov() / 40, "mutácie musia často ostať otvoriteľné ({otvorenych})");
}

#[test]
fn ts_a_m2ts() {
    use orchidea_media::ts::Ts;
    use spolocne::ts::*;
    let mut n = nahoda(9);
    let mut zmiesane = Zapisovac::novy(188);
    zmiesane.pat(&[(1, 0x1000)]);
    zmiesane.pmt(
        0x1000,
        1,
        &[],
        &[
            (0x81, 0x101, vec![]),
            (0x06, 0x102, vec![0x7A, 1, 0]),
            (0x03, 0x103, vec![]),
            (0x06, 0x104, vec![0x05, 4, b'O', b'p', b'u', b's', 0x7F, 2, 0x80, 2]),
            (0x24, 0x105, vec![]),
        ],
    );
    for k in 0..6u64 {
        let t = 90_000 + k * 2880;
        zmiesane.pes(0x101, 0xBD, Some(t), None, false, &[ac3(1), ac3(2)].concat(), true);
        zmiesane.pes(
            0x102,
            0xBD,
            Some(t),
            None,
            false,
            &[eac3(400, false, 1), eac3(200, true, 2)].concat(),
            true,
        );
        zmiesane.pes(0x103, 0xC0, Some(t), None, false, &mp2(3), true);
        zmiesane.pes(0x104, 0xBD, Some(t), None, false, &[0x7F, 0xF0, 3, 0, 9, 15 << 3, 1, 2], true);
        zmiesane.pes(0x105, 0xE0, Some(t), Some(t - 3000), k == 0, &[0, 0, 1, 0x26, 1, 0xAF, 9], false);
    }
    let zaklady = [
        typicky(188, 1, 126_000).0,
        typicky(192, 1, (1 << 33) - 50_000).0,
        typicky(204, 1, 0).0,
        zmiesane.data,
    ];
    let mut otvorenych = 0;
    for i in 0..pocet_pokusov() / 4 {
        let d = if i % 10 == 0 { bajty(&mut n, 2_000) } else { zmutuj(&zaklady[i % zaklady.len()], &mut n) };
        let Ok(mut m) = Ts::otvor(PametovyZdroj::novy(d), prisne()) else { continue };
        otvorenych += 1;
        let stopy = m.stopy().len();
        for _ in 0..2_000 {
            match m.dalsi_paket() {
                Ok(Some(p)) => assert!(p.stopa < stopy),
                _ => break,
            }
        }
        let sposob = if n.mensie_ako(2) == 0 { Posun::KlucovyPred } else { Posun::Presny };
        if m.posun(n.mensie_ako(4_000_000_000) as i64, sposob).is_ok() {
            for _ in 0..100 {
                if !matches!(m.dalsi_paket(), Ok(Some(_))) {
                    break;
                }
            }
        }
    }
    assert!(otvorenych > pocet_pokusov() / 40, "mutácie musia často ostať otvoriteľné ({otvorenych})");
}

#[test]
fn prevodnik_zvuku_hdmi() {
    use orchidea_media::hdmi::{CestaZvuku, PrevodnikZvuku, VolbyZvuku, sloty_cta};
    use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
    use orchidea_media::{Kodek, Paket, ParametreZvuku, Stopa};
    let mut n = nahoda(10);
    let formaty = [FormatVzoriekHdmi::S16Le, FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::Iec958PodramecLe];
    for i in 0..pocet_pokusov() / 8 {
        let maska = n.dalsie() as u32 & 0x3_FFFF;
        let rozlozenie = RozlozenieKanalov(if maska == 0 { 3 } else { maska });
        if let Some((_, s)) = sloty_cta(rozlozenie) {
            assert!(s.len() >= 2 && s.len() <= 8 && s.len() % 2 == 0);
            assert!(s.iter().flatten().all(|&k| k < rozlozenie.kanalov() as usize));
        }
        let kodek = [Kodek::Flac, Kodek::Ac3, Kodek::Eac3, Kodek::Opus][i % 4].clone();
        let mut stopa = Stopa::nova(1, kodek, orchidea_media::cas::zakladna_90k());
        let bitov = 1 + n.mensie_ako(32) as u8;
        stopa.zvuk = Some(ParametreZvuku {
            frekvencia: [44_100, 48_000, 96_000, 7][n.mensie_ako(4) as usize],
            kanalov: rozlozenie.kanalov() as u8,
            rozlozenie,
            bitov: Some(bitov),
        });
        let schopnosti = SchopnostiHdmi {
            formaty: formaty.iter().copied().filter(|_| n.mensie_ako(2) == 0).collect(),
            max_kanalov: n.mensie_ako(10) as u8,
            frekvencie: vec![],
            max_bitov: n.mensie_ako(30) as u8,
            priechod_ac3: n.mensie_ako(2) == 0,
            priechod_eac3: n.mensie_ako(2) == 0,
            oneskorenie_tv_ns: None,
        };
        let volby = VolbyZvuku {
            priechod: n.mensie_ako(4) != 0,
            stereo: n.mensie_ako(8) == 0,
            ..VolbyZvuku::default()
        };
        let Ok(mut p) = PrevodnikZvuku::novy(&stopa, &schopnosti, volby) else { continue };
        let bajtov = p.bajtov_na_ramec();
        assert!(p.nastavenie().kanalov >= 2 && p.nastavenie().kanalov <= 8);
        if let CestaZvuku::Priechod(_) = p.cesta() {
            for _ in 0..4 {
                let mut data = bajty(&mut n, 3000);
                if n.mensie_ako(2) == 0 && data.len() > 8 {
                    data[..2].copy_from_slice(&[0x0B, 0x77]);
                }
                if let Ok(z) = p.priechod(&Paket { data, pts: Some(n.dalsie() as i64), ..Paket::default() }) {
                    assert_eq!(z.data.len(), z.ramcov * bajtov);
                }
            }
        } else {
            let ramcov = n.mensie_ako(40) as usize;
            let pocet = rozlozenie.kanalov() as usize * ramcov;
            let vzorky = if n.mensie_ako(2) == 0 {
                VzorkyZvuku::Cele { bitov, data: (0..pocet).map(|_| n.dalsie() as i32).collect() }
            } else {
                VzorkyZvuku::F32((0..pocet).map(|_| f32::from_bits(n.dalsie() as u32)).collect())
            };
            let f = stopa.zvuk.unwrap().frekvencia;
            let blok = BlokZvuku { frekvencia: f, rozlozenie, ramcov, vzorky, pts_ns: None };
            if let Ok(z) = p.pcm(&blok) {
                assert_eq!(z.data.len(), ramcov * bajtov);
            }
        }
    }
}

#[test]
fn hodiny_a_synchronizacia() {
    use orchidea_media::hodiny::{HodinyPrehravania, Synchronizacia};
    use orchidea_media::r5::{MeranieZvuku, Obnova};
    let mut n = nahoda(11);
    for _ in 0..pocet_pokusov() / 200 {
        let mut h = if n.mensie_ako(4) == 0 {
            HodinyPrehravania::monotonne(n.dalsie() as i64, n.dalsie() as i64)
        } else {
            HodinyPrehravania::zo_zvuku(n.dalsie() as u32, n.dalsie() as i64)
        };
        let mut s = Synchronizacia::nova(n.dalsie() as i64);
        let mut t = n.dalsie() as i64 / 4;
        let mut posledny: Option<i64> = None;
        for _ in 0..200 {
            let skok =
                if n.mensie_ako(8) == 0 { n.dalsie() as i64 } else { n.mensie_ako(300_000_000) as i64 };
            t = t.saturating_add(skok);
            match n.mensie_ako(10) {
                0 => h.pauza(t),
                1 => h.pokracuj(t),
                2 => {
                    h.posun(n.dalsie() as i64, t);
                    posledny = None;
                    s.prerusenie();
                }
                _ => {
                    let m = MeranieZvuku {
                        odovzdanych_ramcov: n.dalsie(),
                        oneskorenie_ramcov: n.dalsie() >> n.mensie_ako(64),
                        monotonny_ns: t.saturating_add(n.dalsie() as i64 >> 40),
                    };
                    let _ = h.meranie(&m);
                }
            }
            let fronta: Vec<i64> = {
                let mut f: Vec<i64> = (0..n.mensie_ako(6)).map(|_| n.dalsie() as i64).collect();
                f.sort();
                f
            };
            let r = s.obnova(&h, Obnova { monotonny_ns: t, perioda_ns: n.dalsie() as i64 }, &fronta);
            if let Some(i) = r.zobraz {
                assert!(i < fronta.len() && r.vynechat == i);
            }
            let _ = posledny.replace(h.cas_ns(t).unwrap_or(0));
        }
    }
}

#[test]
fn opus_pakety() {
    use orchidea_media::opus::DekoderOpus;
    use orchidea_media::opus::balenie::rozbal;
    let mut n = nahoda(12);
    let mut d = DekoderOpus::novy();
    for i in 0..pocet_pokusov() / 20 {
        let mut p = bajty(&mut n, 1300);
        if let Some(b) = p.first_mut() {
            // polovica SILK (konfigurácie 0–11), štvrtina CELT (16–31), zvyšok ľubovoľná TOC
            match i % 4 {
                0 | 1 => *b = (*b % 96) | (*b & 7),
                2 => *b |= 0x80,
                _ => {}
            }
        }
        let _ = rozbal(&p, n.mensie_ako(2) == 0);
        if let Ok(v) = d.dekoduj_paket(&p) {
            // CELT z náhodných bitov môže mať energiu až 2^32 (strop RFC 8251) – podmienkou je konečná hodnota
            assert!(v.kanaly.iter().all(|k| k.iter().all(|s| s.is_finite())));
        }
        if n.mensie_ako(50) == 0 {
            d = DekoderOpus::novy();
        }
    }
}

/// Dekodér stopy Opus s viacerými prúdmi (5.1, rodina 1): náhodné pakety zložené zo samooddeľovacích častí
/// rôznych režimov a ich poškodenie – nikdy pád, výstup konečný, tvar bloku sedí.
#[test]
fn opus_viac_prudov() {
    use orchidea_media::opus::dekoder::OpusDekoder;
    use orchidea_media::zvuk::DekoderZvuku;
    let mut h = b"OpusHead".to_vec();
    h.extend_from_slice(&[1, 6, 0x38, 0x01, 0x80, 0xBB, 0, 0, 0, 0, 1, 4, 2, 0, 4, 1, 2, 3, 5]);
    let mut d = OpusDekoder::novy(&h, None).unwrap();
    let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::S5_1);
    let mut n = nahoda(13);
    for i in 0..pocet_pokusov() / 40 {
        // 3 samooddeľovacie prúdy (kód 0: TOC, dĺžka, rámec) + posledný bežný; rovnaká dĺžka rámca (20 ms)
        let mut p = Vec::new();
        for s in 0..4 {
            let konfig = [3u8, 15, 31, 7][(i + s) % 4];
            let stereo = (s < 2) as u8;
            let telo = bajty(&mut n, 200);
            p.push((konfig << 3) | (stereo << 2));
            if s < 3 {
                p.push(telo.len().min(251) as u8);
                p.extend_from_slice(&telo[..telo.len().min(251)]);
            } else {
                p.extend_from_slice(&telo);
            }
        }
        if i % 3 == 0 && !p.is_empty() {
            let k = n.dalsie() as usize % p.len();
            p[k] ^= 1 << (n.dalsie() % 8);
        }
        let paket = Paket { data: p, ..Paket::default() };
        if d.dekoduj(&paket, &mut blok).is_ok() {
            blok.over().unwrap();
            if let VzorkyZvuku::F32(v) = &blok.vzorky {
                assert!(v.iter().all(|x| x.is_finite()));
            }
        }
    }
}

/// Rozbor vrstvy III MPEG-1 (L8): platná hlavička + náhodné vedľajšie informácie a hlavné údaje (zásobník bitov,
/// škálovacie faktory, Huffman) – nikdy pád ani zacyklenie.
#[test]
fn mpa_vrstvy() {
    use orchidea_media::mpa::DekoderMpa;
    let mut n = nahoda(17);
    let mut d = DekoderMpa::novy();
    for i in 0..pocet_pokusov() / 20 {
        // hlavička: bez CRC / s CRC, všetky toky, frekvencie a režimy
        let tok = 1 + (n.dalsie() % 14) as u8;
        let f = (n.dalsie() % 3) as u8;
        let rezim = (n.dalsie() % 4) as u8;
        // vrstvy I, II, III (MPEG-1), vrstvy I, II, III MPEG-2 LSF a vrstva III MPEG-2.5
        let vrstva = [0xFAu8, 0xFC, 0xFE, 0xF2, 0xF4, 0xF6, 0xE2][(n.dalsie() % 7) as usize];
        let mut p = vec![
            0xFF,
            vrstva | (i % 2) as u8,
            (tok << 4) | (f << 2),
            (rezim << 6) | ((n.dalsie() % 4) as u8) << 4,
        ];
        p.extend(bajty(&mut n, 1500));
        // celé dekódovanie: rozbor, spätná kvantizácia, stereo, preradenie, banka filtrov – žiadny pád,
        // výstup vždy konečný (aj pri nezmyselných ziskoch a polohách intenzity)
        if let Ok(pcm) = d.dekoduj_ramec(&p) {
            assert!(
                pcm.iter().all(|k| [1152, 576, 384].contains(&k.len()) && k.iter().all(|v| v.is_finite()))
            );
        }
        if i % 97 == 0 {
            d.reset();
        }
    }
}

/// Súbor MPEG audio: ID3v2, rámec Info so značkou LAME a TOC, rámce s náhodnými údajmi, APEv2 a ID3v1.
fn subor_mpa(n: &mut Nahoda, ramcov: usize) -> Vec<u8> {
    let mut d = b"ID3\x03\x00\x00\x00\x00\x00\x08\xFF\xFB\x90\x00\xFF\xFB\x00\x00".to_vec();
    let mut info = vec![0u8; 417];
    info[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
    info[36..40].copy_from_slice(b"Info");
    info[40..44].copy_from_slice(&7u32.to_be_bytes());
    info[44..48].copy_from_slice(&(ramcov as u32).to_be_bytes());
    info[48..52].copy_from_slice(&((ramcov as u32 + 1) * 418).to_be_bytes());
    for i in 0..100 {
        info[52 + i] = (i * 256 / 100) as u8;
    }
    info[152..161].copy_from_slice(b"LAME3.100");
    info[173..176].copy_from_slice(&[0x24, 0x05, 0xA0]);
    d.extend(info);
    for _ in 0..ramcov {
        let mut r = vec![0xFF, 0xFB, 0x92, (n.mensie_ako(4) as u8) << 6 | (n.mensie_ako(4) as u8) << 4];
        r.extend(bajty(n, 414).into_iter().chain(std::iter::repeat(0)).take(414));
        d.extend(r);
    }
    d.extend(b"APETAGEX\xD0\x07\x00\x00\x20\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00");
    d.extend(b"TAG");
    d.extend([0u8; 125]);
    d
}

#[test]
fn mpa_subor() {
    use orchidea_media::zvuk::dekoder_zvuku;
    let mut n = nahoda(18);
    let zaklady: Vec<Vec<u8>> = (0..4).map(|i| subor_mpa(&mut n, 20 + 30 * i)).collect();
    for i in 0..pocet_pokusov() / 10 {
        let d = if i % 8 == 0 { zaklady[i % 4].clone() } else { zmutuj(&zaklady[i % 4], &mut n) };
        let Ok(mut k) = orchidea_media::kontajner::otvor(PametovyZdroj::novy(d), Limity::default()) else {
            continue;
        };
        let _ = k.trvanie_ns();
        let mut dek = k.stopy().first().and_then(|s| dekoder_zvuku(s).ok());
        let mut blok = BlokZvuku::f32(44_100, RozlozenieKanalov::STEREO);
        for _ in 0..400 {
            match k.dalsi_paket() {
                Ok(Some(p)) => {
                    assert!(
                        p.orezat_zaciatok as i64 + p.orezat_koniec as i64
                            <= p.trvanie.unwrap_or(1152).max(1152)
                    );
                    if let Some(dek) = dek.as_mut() {
                        let _ = dek.dekoduj(&p, &mut blok);
                    }
                }
                _ => break,
            }
        }
        let _ = k.posun(n.mensie_ako(3_000_000_000) as i64, Posun::Presny);
        for _ in 0..3 {
            let _ = k.dalsi_paket();
        }
    }
}

/// Stránka Ogg (RFC 3533) s CRC podľa `framing.html` (mnohočlen 0x04C11DB7, počiatok 0, bez zrkadlenia).
fn ogg_stranka(priznaky: u8, granula: i64, poradie: u32, pakety: &[Vec<u8>]) -> Vec<u8> {
    let (mut seg, mut data): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
    for p in pakety {
        seg.extend(std::iter::repeat_n(255u8, p.len() / 255));
        seg.push((p.len() % 255) as u8);
        data.extend(p);
    }
    let mut d = b"OggS\x00".to_vec();
    d.push(priznaky);
    d.extend(granula.to_le_bytes());
    d.extend(0x1234u32.to_le_bytes());
    d.extend(poradie.to_le_bytes());
    d.extend([0; 4]);
    d.push(seg.len() as u8);
    d.extend(seg);
    d.extend(data);
    let mut c = 0u32;
    for &b in &d {
        c ^= (b as u32) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04C1_1DB7 } else { c << 1 };
        }
    }
    d[22..26].copy_from_slice(&c.to_le_bytes());
    d
}

/// Súbor Ogg Opus: OpusHead (1–2 kanály), OpusTags, stránky s pakety s platným TOC a náhodnými dátami.
fn subor_ogg(n: &mut Nahoda, stranok: usize) -> Vec<u8> {
    let kanalov = 1 + n.mensie_ako(2) as u8;
    let mut h = b"OpusHead\x01".to_vec();
    h.push(kanalov);
    h.extend(312u16.to_le_bytes());
    h.extend(48_000u32.to_le_bytes());
    h.extend([0, 0, 0]);
    let mut d = ogg_stranka(2, 0, 0, &[h]);
    let polozka = b"R128_TRACK_GAIN=-1";
    let mut t = b"OpusTags\x01\x00\x00\x00x\x01\x00\x00\x00".to_vec();
    t.extend((polozka.len() as u32).to_le_bytes());
    t.extend(polozka);
    d.extend(ogg_stranka(0, 0, 1, &[t]));
    let mut granula = 0i64;
    for s in 0..stranok {
        let pakety: Vec<Vec<u8>> = (0..1 + n.mensie_ako(4))
            .map(|_| {
                let toc = (n.dalsie() as u8 & 0xFC) | if kanalov == 2 { 4 } else { 0 };
                std::iter::once(toc).chain(bajty(n, 60)).collect()
            })
            .collect();
        granula += pakety.len() as i64 * 960;
        let posledna = s + 1 == stranok;
        d.extend(ogg_stranka(if posledna { 4 } else { 0 }, granula, s as u32 + 2, &pakety));
    }
    d
}

#[test]
fn ogg_subory() {
    use orchidea_media::zvuk::dekoder_zvuku;
    let mut n = nahoda(19);
    let zaklady: Vec<Vec<u8>> = (0..4).map(|i| subor_ogg(&mut n, 5 + 10 * i)).collect();
    for i in 0..pocet_pokusov() / 10 {
        let d = if i % 8 == 0 { zaklady[i % 4].clone() } else { zmutuj(&zaklady[i % 4], &mut n) };
        let Ok(mut k) = orchidea_media::kontajner::otvor(PametovyZdroj::novy(d), prisne()) else {
            continue;
        };
        let _ = (k.trvanie_ns(), k.znacky().map(|z| z.replaygain()));
        let mut dek = k.stopy().first().and_then(|s| dekoder_zvuku(s).ok());
        let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO);
        for _ in 0..300 {
            match k.dalsi_paket() {
                Ok(Some(p)) => {
                    assert!(p.data.len() as u64 <= prisne().paket);
                    if let Some(dek) = dek.as_mut() {
                        let _ = dek.dekoduj(&p, &mut blok);
                    }
                }
                _ => break,
            }
        }
        let _ = k.posun(n.mensie_ako(2_000_000_000) as i64, Posun::Presny);
        for _ in 0..3 {
            let _ = k.dalsi_paket();
        }
    }
}

/// Zapisovač bitov od najvyššieho (rámce AC-3 vo fuzzeri).
struct ZapisBitov {
    d: Vec<u8>,
    bitov: usize,
}

impl ZapisBitov {
    fn zapis(&mut self, hodnota: u32, n: u32) {
        for i in (0..n).rev() {
            if self.bitov.is_multiple_of(8) {
                self.d.push(0);
            }
            if (hodnota >> i) & 1 != 0 {
                *self.d.last_mut().expect("bajt") |= 0x80 >> (self.bitov & 7);
            }
            self.bitov += 1;
        }
    }
}

/// Syntakticky platný rámec AC-3 (A/52 tabuľky 5.1–5.3): náhodný režim kanálov, väzba, rematrix, stratégie
/// exponentov, parametre rozdelenia bitov a delta. Pri `ticho` sú všetky SNR offsety nulové – bap = 0 (§7.2.2.1.1),
/// mantisy nemajú bity a všetkých 6 blokov je platných; inak je platný blok 0 a ďalej náhodné bity.
fn ramec_ac3(n: &mut Nahoda, ticho: bool) -> Vec<u8> {
    let fscod = n.mensie_ako(3) as u32;
    // tiché rámce (6 platných blokov) potrebujú miesto – vyššie toky
    let frmsizecod = if ticho { 24 + n.mensie_ako(14) as u32 } else { n.mensie_ako(38) as u32 };
    let acmod = n.mensie_ako(8) as u32;
    let lfeon = n.mensie_ako(2) as u32;
    let nfchans = [2usize, 1, 2, 3, 3, 4, 4, 5][acmod as usize];
    // tabuľka 5.18: 48 kHz 2 slová na kb/s, 32 kHz 3, 44,1 kHz ⌊tok · 1536 / 16 / 44,1⌋ + nepárny kód
    let tok = [32u32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640]
        [frmsizecod as usize / 2];
    let slov = match fscod {
        0 => tok * 2,
        1 => tok * 1536 * 10 / 16 / 441 + (frmsizecod & 1),
        _ => tok * 3,
    };
    let mut w = ZapisBitov { d: Vec::new(), bitov: 0 };
    w.zapis(0x0B77, 16);
    w.zapis(0, 16);
    w.zapis(fscod, 2);
    w.zapis(frmsizecod, 6);
    w.zapis(8, 5);
    w.zapis(0, 3);
    w.zapis(acmod, 3);
    if acmod & 1 != 0 && acmod != 1 {
        w.zapis(n.mensie_ako(3) as u32, 2);
    }
    if acmod & 4 != 0 {
        w.zapis(n.mensie_ako(3) as u32, 2);
    }
    if acmod == 2 {
        w.zapis(n.mensie_ako(4) as u32, 2);
    }
    w.zapis(lfeon, 1);
    for _ in 0..if acmod == 0 { 2 } else { 1 } {
        w.zapis(n.mensie_ako(32) as u32, 5);
        w.zapis(0, 3); // compre, langcode, audprodie
    }
    w.zapis(0, 5); // copyrightb, origbs, timecod1e, timecod2e, addbsie
    let (mut cplbegf, mut cplendf) = (0u32, 0u32);
    for blk in 0..6 {
        if blk > 0 && !ticho {
            break;
        }
        for _ in 0..nfchans * 2 {
            w.zapis(n.mensie_ako(2) as u32, 1); // blksw, dithflag
        }
        let dynrnge = n.mensie_ako(2) as u32;
        w.zapis(dynrnge, 1);
        if dynrnge == 1 {
            w.zapis(n.mensie_ako(256) as u32, 8);
        }
        if acmod == 0 {
            w.zapis(0, 1);
        }
        w.zapis(1, 1); // cplstre
        let cplinu = acmod >= 2 && n.mensie_ako(2) == 1;
        w.zapis(cplinu as u32, 1);
        if cplinu {
            for _ in 0..nfchans {
                w.zapis(1, 1);
            }
            if acmod == 2 {
                w.zapis(1, 1); // phsflginu
            }
            cplbegf = n.mensie_ako(8) as u32;
            cplendf = cplbegf + n.mensie_ako(16 - cplbegf as u64) as u32;
            w.zapis(cplbegf, 4);
            w.zapis(cplendf, 4);
            let mut ncplbnd = 1;
            for _ in 1..3 + cplendf - cplbegf {
                let b = n.mensie_ako(2) as u32;
                ncplbnd += 1 - b;
                w.zapis(b, 1);
            }
            for _ in 0..nfchans {
                w.zapis(1, 1); // cplcoe
                w.zapis(n.mensie_ako(4) as u32, 2);
                for _ in 0..ncplbnd {
                    w.zapis(n.mensie_ako(256) as u32, 8);
                }
            }
            if acmod == 2 {
                for _ in 0..ncplbnd {
                    w.zapis(n.mensie_ako(2) as u32, 1);
                }
            }
        }
        if acmod == 2 {
            w.zapis(1, 1); // rematstr
            let pasiem = if !cplinu || cplbegf > 2 {
                4
            } else if cplbegf > 0 {
                3
            } else {
                2
            };
            for _ in 0..pasiem {
                w.zapis(n.mensie_ako(2) as u32, 1);
            }
        }
        let strategia = |n: &mut Nahoda| 1 + n.mensie_ako(3) as u32;
        let cplstrat = if cplinu { strategia(n) } else { 0 };
        if cplinu {
            w.zapis(cplstrat, 2);
        }
        let strat: Vec<u32> = (0..nfchans).map(|_| strategia(n)).collect();
        for &s in &strat {
            w.zapis(s, 2);
        }
        if lfeon == 1 {
            w.zapis(1, 1);
        }
        let mut endmant = vec![37 + 12 * cplbegf as usize; nfchans];
        if !cplinu {
            for e in endmant.iter_mut() {
                let chbwcod = n.mensie_ako(61) as usize;
                w.zapis(chbwcod as u32, 6);
                *e = (chbwcod + 12) * 3 + 37;
            }
        }
        if cplinu {
            w.zapis(n.mensie_ako(16) as u32, 4);
            let skup = [0, 3, 6, 12][cplstrat as usize];
            for _ in 0..(12 * (3 + cplendf - cplbegf) as usize) / skup {
                w.zapis(62, 7); // tri rozdiely 0
            }
        }
        for (ch, &s) in strat.iter().enumerate() {
            w.zapis(n.mensie_ako(16) as u32, 4);
            let e = endmant[ch];
            let ngrps = match s {
                1 => (e - 1) / 3,
                2 => (e - 1 + 3) / 6,
                _ => (e - 1 + 9) / 12,
            };
            for _ in 0..ngrps {
                w.zapis(62, 7);
            }
            w.zapis(0, 2); // gainrng
        }
        if lfeon == 1 {
            w.zapis(n.mensie_ako(16) as u32, 4);
            w.zapis(62, 7);
            w.zapis(62, 7);
        }
        w.zapis(1, 1); // baie
        w.zapis(n.mensie_ako(2048) as u32, 11);
        w.zapis(1, 1); // snroffste
        let snr = |n: &mut Nahoda, bitov: u32| if ticho { 0 } else { n.mensie_ako(1 << bitov) as u32 };
        let c = snr(n, 6);
        w.zapis(c, 6);
        for _ in 0..nfchans + cplinu as usize + lfeon as usize {
            let f = snr(n, 4);
            w.zapis(f, 4);
            w.zapis(n.mensie_ako(8) as u32, 3);
        }
        if cplinu {
            w.zapis(1, 1);
            w.zapis(n.mensie_ako(64) as u32, 6);
        }
        let deltbaie = n.mensie_ako(2) as u32;
        w.zapis(deltbaie, 1);
        if deltbaie == 1 {
            // tabuľka 5.3: najprv kódy deltbae všetkých (väzbový, kanály), potom ich segmenty (H124 – doteraz
            // prekladané, rámec s viac ako jedným kódom bol neplatný)
            for _ in 0..nfchans + cplinu as usize {
                w.zapis(1, 2); // nové údaje
            }
            for _ in 0..nfchans + cplinu as usize {
                w.zapis(0, 3); // jeden segment
                w.zapis(n.mensie_ako(32) as u32, 5);
                w.zapis(n.mensie_ako(16) as u32, 4);
                w.zapis(n.mensie_ako(8) as u32, 3);
            }
        }
        w.zapis(0, 1); // skiple
    }
    let mut d = w.d;
    let dlzka = slov as usize * 2;
    while d.len() < dlzka {
        d.push(n.dalsie() as u8);
    }
    d.truncate(dlzka.max(8));
    d
}

#[test]
fn ac3_ramce() {
    use orchidea_media::ac3::DekoderAc3;
    let mut n = nahoda(23);
    let mut dek = DekoderAc3::novy();
    dek.kontrola_crc = false;
    // H128: ten istý tok bez pamäte rozdelenia bitov – výstup aj chyby musia byť rovnaké bit po bite
    let mut bez_pamate = DekoderAc3::novy();
    bez_pamate.kontrola_crc = false;
    bez_pamate.pamat_rozdelenia = false;
    let (mut uspesnych, mut tichych) = (0, 0);
    for i in 0..pocet_pokusov() {
        let ticho = i % 2 == 0;
        let zaklad = ramec_ac3(&mut n, ticho);
        let d = if i % 4 < 2 { zaklad } else { zmutuj(&zaklad, &mut n) };
        let v = dek.dekoduj_ramec(&d);
        let bity = |v: &orchidea_jadro::Vysledok<Vec<Vec<f32>>>| {
            v.as_ref().ok().map(|k| k.iter().flatten().map(|x| x.to_bits()).collect::<Vec<u32>>())
        };
        assert_eq!(bity(&v), bity(&bez_pamate.dekoduj_ramec(&d)), "pokus {i}: pamäť rozdelenia bitov");
        if let Ok(k) = v {
            // H228: zmutovaný rámec môže byť E-AC-3 (bsid 11–16) s 1, 2, 3 alebo 6 blokmi po 256 vzoriek
            // (CI 12. 12.: pokus 770730, semienko 2 – bsid 12, 1 blok); všetky kanály rovnako dlhé, konečné hodnoty
            let dlzka = k.first().map_or(1536, Vec::len);
            assert!(
                [256, 512, 768, 1536].contains(&dlzka)
                    && k.iter().all(|kanal| kanal.len() == dlzka && kanal.iter().all(|v| v.is_finite())),
                "pokus {i}: dĺžky {:?}, nekonečné {}",
                k.iter().map(Vec::len).collect::<Vec<_>>(),
                k.iter().flatten().filter(|v| !v.is_finite()).count()
            );
            uspesnych += 1;
            tichych += ticho as usize;
        }
        if i % 97 == 0 {
            dek.reset();
            bez_pamate.reset();
        }
    }
    // generátor musí naozaj vytvárať platné rámce (inak by fuzzer skúšal len odmietnutie hlavičky)
    assert!(tichych * 5 > pocet_pokusov() / 4, "platných rámcov {uspesnych}, tichých {tichych}");
}

#[test]
fn surovy_ac3_subor() {
    use orchidea_media::zvuk::dekoder_zvuku;
    let mut n = nahoda(24);
    // súbor .ac3 z platných rámcov generátora (aj s CRC – dekodér ich kontroluje), s odpadom pred prvým rámcom
    let zaklady: Vec<Vec<u8>> = (0..4)
        .map(|i| {
            let mut d = bajty(&mut n, 40 * i as u64);
            for _ in 0..(6 + 4 * i) {
                d.extend(ramec_ac3(&mut n, i % 2 == 0));
            }
            d
        })
        .collect();
    for i in 0..pocet_pokusov() / 10 {
        let d = if i % 8 == 0 { zaklady[i % 4].clone() } else { zmutuj(&zaklady[i % 4], &mut n) };
        let Ok(mut k) = orchidea_media::kontajner::otvor(PametovyZdroj::novy(d), Limity::default()) else {
            continue;
        };
        let _ = k.trvanie_ns();
        let mut dek = k.stopy().first().and_then(|s| dekoder_zvuku(s).ok());
        let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO);
        let mut predosly = i64::MIN;
        for _ in 0..200 {
            match k.dalsi_paket() {
                Ok(Some(p)) => {
                    // čas stúpa (aj po strate synchronizácie) a paket nie je prázdny
                    let t = p.pts.unwrap_or(0);
                    assert!(t > predosly && !p.data.is_empty());
                    predosly = t;
                    if let Some(dek) = dek.as_mut() {
                        let _ = dek.dekoduj(&p, &mut blok);
                    }
                }
                _ => break,
            }
        }
        let _ = k.posun(n.mensie_ako(2_000_000_000) as i64, Posun::Presny);
        for _ in 0..3 {
            let _ = k.dalsi_paket();
        }
    }
}

#[test]
fn surovy_adts_subor() {
    // súbor .aac z rámcov ADTS (náhodný obsah, rôzne frekvencie a kanály), s odpadom pred prvým rámcom; čítačka
    // nesmie spadnúť ani sa zacykliť a čas stúpa aj po strate synchronizácie
    let mut n = nahoda(26);
    let ramec = |n: &mut Nahoda, frekvencia: u8, kanaly: u8| {
        let dlzka = 7 + n.mensie_ako(600) as usize;
        let mut r = bajty(n, 0);
        r.extend((0..dlzka).map(|_| n.dalsie() as u8));
        r[0] = 0xFF;
        r[1] = 0xF1;
        r[2] = (1 << 6) | (frekvencia << 2) | (kanaly >> 2);
        r[3] = ((kanaly & 3) << 6) | ((dlzka >> 11) as u8 & 3);
        r[4] = (dlzka >> 3) as u8;
        r[5] = ((dlzka as u8 & 7) << 5) | 0x1F;
        r[6] = 0xFC | n.mensie_ako(4) as u8;
        r
    };
    let zaklady: Vec<Vec<u8>> = (0..4u8)
        .map(|i| {
            let mut d = bajty(&mut n, 40 * i as u64);
            for _ in 0..(8 + 4 * i) {
                d.extend(ramec(&mut n, 3 + i, 1 + i));
            }
            d
        })
        .collect();
    let mut otvorenych = 0;
    for i in 0..pocet_pokusov() / 10 {
        let d = if i % 8 == 0 { zaklady[i % 4].clone() } else { zmutuj(&zaklady[i % 4], &mut n) };
        let Ok(mut k) = orchidea_media::kontajner::otvor(PametovyZdroj::novy(d), Limity::default()) else {
            continue;
        };
        if k.format() == orchidea_media::kontajner::FormatKontajnera::Adts {
            otvorenych += 1;
        }
        let _ = k.trvanie_ns();
        let mut predosly = i64::MIN;
        for _ in 0..200 {
            match k.dalsi_paket() {
                Ok(Some(p)) => {
                    let t = p.pts.unwrap_or(0);
                    assert!(t > predosly && !p.data.is_empty());
                    predosly = t;
                }
                _ => break,
            }
        }
        let _ = k.posun(n.mensie_ako(2_000_000_000) as i64, Posun::Presny);
        for _ in 0..3 {
            let _ = k.dalsi_paket();
        }
    }
    // generátor musí naozaj vytvárať platné toky (inak by fuzzer skúšal len odmietnutie)
    assert!(otvorenych * 2 > pocet_pokusov() / 10, "otvorených ako ADTS: {otvorenych}");
}

#[test]
fn prehravanie_stroj() {
    use orchidea_media::prehravanie::{Prehravanie, VolbyPrehravania};
    use orchidea_media::r5::{FormatVzoriekHdmi, MeranieZvuku, Obnova, SchopnostiHdmi};
    let mut n = nahoda(25);
    let mut zaklady = zaklady_matrosky();
    zaklady.extend(subory_flac());
    zaklady.push(subor_mpa(&mut n, 40));
    zaklady.push(subor_ogg(&mut n, 6));
    let schopnosti = SchopnostiHdmi {
        formaty: vec![FormatVzoriekHdmi::S16Le],
        max_kanalov: 2,
        frekvencie: vec![32_000, 44_100, 48_000, 96_000],
        max_bitov: 16,
        priechod_ac3: true,
        priechod_eac3: true,
        oneskorenie_tv_ns: None,
    };
    let mut otvorenych = 0;
    for i in 0..pocet_pokusov() / 20 {
        let z = &zaklady[i % zaklady.len()];
        let d = if i % 8 == 0 { z.clone() } else { zmutuj(z, &mut n) };
        let Ok(k) = orchidea_media::kontajner::otvor(PametovyZdroj::novy(d), prisne()) else { continue };
        let Ok(mut p) = Prehravanie::otvor(k, &schopnosti, &VolbyPrehravania::default()) else { continue };
        otvorenych += 1;
        let (mut t, mut odovzdanych) = (0i64, 0u64);
        for krok in 0..300 {
            t += 16_666_667;
            if let Ok(Some(v)) = p.dalsi_paket_videa() {
                let _ = p.snimka(v.id);
                let _ = p.snimka(v.id.wrapping_add(n.mensie_ako(3)));
            }
            let v = p.obnova(Obnova { monotonny_ns: t, perioda_ns: 16_666_667 });
            // zobrazenie sa občas nepodarí (R5d, vyber_neprijaty) – aj s cudzím výberom
            match n.mensie_ako(5) {
                0 => {
                    let _ = p.vyber_neprijaty(&v);
                }
                1 => {
                    let mut iny = v.clone();
                    iny.zobraz = iny.zobraz.map(|id| id.wrapping_add(1));
                    let _ = p.vyber_neprijaty(&iny);
                }
                _ => {}
            }
            if let Ok(Some(z)) = p.dalsi_zvuk() {
                odovzdanych += z.ramcov as u64;
                p.meranie_zvuku(MeranieZvuku {
                    odovzdanych_ramcov: odovzdanych,
                    oneskorenie_ramcov: n.mensie_ako(odovzdanych + 1),
                    monotonny_ns: t + n.mensie_ako(4_000_000) as i64 - 2_000_000,
                });
            }
            if krok % 97 == 50 {
                let sposob = if n.mensie_ako(2) == 0 { Posun::KlucovyPred } else { Posun::Presny };
                let _ = p.posun(n.mensie_ako(4_000_000_000) as i64 - 500_000_000, sposob);
                odovzdanych = 0;
            }
            match krok % 131 {
                70 => p.pauza(t),
                90 => p.pokracuj(t),
                _ => {}
            }
            let _ = p.stav(t);
        }
    }
    assert!(otvorenych > 0, "stroj sa musí otvoriť aspoň pre časť súborov");
}

/// Zoznamy M3U a HLS (D5): mutované zoznamy staníc a zoznamy RFC 8216 – rozbor, výber variantu a sledovanie
/// živého zoznamu nikdy nespadnú; odkazy RFC 3986 tiež.
#[test]
fn zoznamy_m3u_a_hls() {
    use orchidea_media::hls::{self, Hls, MoznostiPrehravania, SledovanieHls};
    use orchidea_media::{m3u, odkaz};
    let mut n = nahoda(26);
    let zaklady: Vec<Vec<u8>> = vec![
        b"#EXTM3U url-tvg=\"e.xml\"\n#EXTINF:-1 tvg-id=\"a\" tvg-logo=\"l.png\" group-title=\"S, T\" catchup-days=\"3\",A\nhttp://h/1.ts\n#EXTGRP:G\n#EXTVLCOPT:http-user-agent=U\n#EXTINF:0,B\n../b.m3u8\n".to_vec(),
        b"#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:6\n#EXT-X-MEDIA-SEQUENCE:42\n#EXT-X-MAP:URI=\"i.mp4\",BYTERANGE=\"10@0\"\n#EXTINF:6.006,a\n#EXT-X-BYTERANGE:100@10\nv.mp4\n#EXT-X-DISCONTINUITY\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\",IV=0x0102\n#EXTINF:5,\n#EXT-X-BYTERANGE:50\nv.mp4\n#EXT-X-START:TIME-OFFSET=-3.5,PRECISE=YES\n".to_vec(),
        b"#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"sk\",LANGUAGE=\"sk\",DEFAULT=YES,URI=\"a.m3u8\",CHANNELS=\"6\"\n#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=960x540,CODECS=\"avc1.4d401f,mp4a.40.2\",AUDIO=\"a\",FRAME-RATE=25.000\nsd.m3u8\n#EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=90000,URI=\"i.m3u8\"\n#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080,CODECS=\"hvc1.2.4.L153,ec-3\"\nhd.m3u8\n".to_vec(),
    ];
    let m = MoznostiPrehravania {
        najvacsie_rozlisenie: Some((1920, 1080)),
        najvacsia_sirka_pasma: Some(4_000_000),
        kodeky: vec![Kodek::H264, Kodek::Hevc, Kodek::Ac3],
    };
    let mut sledovanie = SledovanieHls::nove();
    let mut rozobranych = 0;
    for i in 0..pocet_pokusov() {
        let d = if i % 10 == 0 { bajty(&mut n, 600) } else { zmutuj(&zaklady[i % zaklady.len()], &mut n) };
        let Ok(t) = m3u::dekoduj(&d) else { continue };
        let _ = m3u::druh(&t.text);
        if let Ok(z) = m3u::rozober_stanice(&t.text, "http://h/z/list.m3u") {
            for s in &z.stanice {
                let _ = odkaz::bez_hesla(&s.adresa);
            }
            let _ = z.skupiny();
        }
        match hls::rozober(&t.text, "https://c/k/index.m3u8") {
            Ok(Hls::Hlavny(h)) => {
                rozobranych += 1;
                if let Some(v) = hls::vyber_variant(&h, &m) {
                    assert!(v < h.varianty.len());
                }
            }
            Ok(Hls::Medialny(z)) => {
                rozobranych += 1;
                let prvy = z.prvy_segment();
                assert!(z.segmenty.is_empty() || prvy < z.segmenty.len());
                let a = sledovanie.spracuj(&z);
                assert!(a.nove.len() <= z.segmenty.len());
            }
            Err(_) => {}
        }
        let r = String::from_utf8_lossy(&d[..d.len().min(80)]).into_owned();
        let _ = odkaz::rozlis("http://a/b/c/d;p?q", &r);
        let _ = odkaz::rozlis(&r, "../x/./y?z#w");
    }
    assert!(rozobranych > pocet_pokusov() / 20, "mutácie musia často ostať platné ({rozobranych})");
}

/// Xtream (D5): mutované odpovede JSON – rozbor účtu, kategórií a staníc nikdy nespadne; hlboké vnorenie
/// a veľké čísla sú chyba alebo hodnota, nie pád.
#[test]
fn xtream_json() {
    use orchidea_media::xtream::{self, PrihlasenieXtream};
    let mut n = nahoda(27);
    let zaklady: Vec<Vec<u8>> = vec![
        br#"{"user_info":{"auth":1,"status":"Active","exp_date":"1798761600","max_connections":"2","allowed_output_formats":["m3u8","ts"],"message":"\u00e1\ud834\udd1e"},"server_info":{"url":"h","port":"8080","https_port":8443,"server_protocol":"http","timezone":"Europe/Bratislava"}}"#.to_vec(),
        br#"[{"category_id":"1","category_name":"Spravy","parent_id":0},{"category_id":2,"category_name":"Sport","parent_id":"1"}]"#.to_vec(),
        br#"[{"num":1,"name":"J HD","stream_type":"live","stream_id":101,"stream_icon":"http://l/j.png","epg_channel_id":"j.sk","category_id":"1","category_ids":[1,2],"tv_archive":1,"tv_archive_duration":"7","direct_source":""},{"num":"2","name":"D","stream_id":"102","tv_archive":0}]"#.to_vec(),
    ];
    let p = PrihlasenieXtream::nove("http://h:8080", "m", "h");
    let mut rozobranych = 0;
    for i in 0..pocet_pokusov() {
        let d = match i % 12 {
            0 => bajty(&mut n, 300),
            1 => {
                let h = n.mensie_ako(200) as usize;
                format!("{}1{}", "[".repeat(h), "]".repeat(h)).into_bytes()
            }
            _ => zmutuj(&zaklady[i % zaklady.len()], &mut n),
        };
        if let Ok(u) = xtream::rozober_ucet(&d) {
            rozobranych += 1;
            let _ = u.pripona();
        }
        if let Ok(k) = xtream::rozober_kategorie(&d)
            && let Ok(s) = xtream::rozober_stanice(&d)
        {
            for s in &s {
                let _ = s.do_stanice(&p, "ts", &k);
            }
        }
    }
    assert!(rozobranych > 0);
}

/// Živý MPEG-TS (D5): mutovaný prúd po náhodných kúskoch cez okno so spätným tlakom – čítanie nikdy nespadne
/// ani sa nezasekne (okno sa vždy uvoľní alebo prúd skončí).
#[test]
fn zivy_ts() {
    use orchidea_media::kontajner;
    use orchidea_media::zivy::ZivyZdroj;
    use spolocne::ts::typicky;
    let mut n = nahoda(28);
    // MPEG-TS, M2TS, internetové rádio MP3 (rámce 417/418 B, ID3v2 na začiatku), fMP4 a Ogg
    let mut mp3 = b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec();
    for k in 0..300u32 {
        let vypln = k % 3 == 0;
        mp3.extend([0xFF, 0xFB, 0x90 | if vypln { 2 } else { 0 }, 0x44]);
        mp3.extend((4..if vypln { 418 } else { 417 }).map(|i| (i as u32 * 31 + k * 7) as u8));
    }
    let zaklady = [
        typicky(188, 2, 126_000).0,
        typicky(192, 2, (1 << 33) - 90_000).0,
        mp3,
        spolocne::mp4::fragmentovany_s(8, 3000), // segmenty fMP4 v HLS
        // internetové rádio Ogg Opus, dva články za sebou (Icecast)
        [subor_ogg(&mut n, 40), subor_ogg(&mut n, 30)].concat(),
    ];
    let mut otvorenych = 0;
    for i in 0..pocet_pokusov() / 20 {
        let d = zmutuj(&zaklady[i % zaklady.len()], &mut n);
        let z = ZivyZdroj::novy(64 << 10);
        let mut odoslane = z.pridaj(&d[..d.len().min(24 << 10)]);
        let Ok(mut k) = kontajner::otvor_zivy(z.clone(), prisne()) else { continue };
        otvorenych += 1;
        let stopy = k.stopy().len();
        for _ in 0..20_000 {
            match k.dalsi_paket() {
                Ok(Some(p)) => assert!(p.stopa < stopy),
                Ok(None) if k.caka_na_udaje() => {
                    if odoslane == d.len() {
                        z.ukonci();
                        continue;
                    }
                    let kus = (1 + n.mensie_ako(9000) as usize).min(d.len() - odoslane).min(z.volne());
                    assert!(kus > 0, "okno plné, hoci čítačka čaká");
                    if n.mensie_ako(8) == 0 {
                        z.nespojitost(); // hranica segmentu HLS s EXT-X-DISCONTINUITY na náhodnom mieste
                    }
                    odoslane += z.pridaj(&d[odoslane..odoslane + kus]);
                }
                _ => break,
            }
        }
    }
    assert!(otvorenych > pocet_pokusov() / 80, "{otvorenych}");
    // metaúdaje ICY: náhodný interval a náhodné bajty po náhodných kúskoch – nič nespadne, zvuk ≤ vstup
    for _ in 0..pocet_pokusov() / 20 {
        let interval = 1 + n.mensie_ako(3000) as usize;
        let mut o = orchidea_media::icy::OddelovacIcy::novy(interval).unwrap();
        let z = ZivyZdroj::novy(64 << 10);
        let d: Vec<u8> = (0..n.mensie_ako(60_000)).map(|_| n.mensie_ako(256) as u8).collect();
        let mut i = 0;
        while i < d.len() {
            let k = (1 + n.mensie_ako(5000) as usize).min(d.len() - i).min(z.volne());
            assert_eq!(o.pridaj(&d[i..i + k], &z), k);
            i += k;
            let _ = (o.zmena(), o.nazov());
            if z.volne() == 0 {
                orchidea_media::ZdrojBajtov::uvolni_pred(&*z, z.prijatych());
            }
        }
        assert!(z.prijatych() <= d.len() as u64);
    }
}

/// H124: crc1 a crc2 rámca AC-3 (A/52 §7.10.1) – ako `media_ac3 --uprav`: crc2 je posledné slovo, crc1 (slovo 1)
/// sa nájde riešením sústavy 16 × 16 nad GF(2) (CRC je lineárne v bitoch crc1).
fn nastav_crc_ac3(ramec: &mut [u8]) {
    use orchidea_media::ac3::crc16;
    let slov = ramec.len() / 2;
    let pat = ((slov >> 1) + (slov >> 3)) * 2;
    ramec[2] = 0;
    ramec[3] = 0;
    let ciel = crc16(&ramec[2..pat]);
    let mut nuly = vec![0u8; pat - 2];
    let mut riadky: Vec<(u16, u16)> = (0..16)
        .map(|bit| {
            nuly[..2].copy_from_slice(&(0x8000u16 >> bit).to_be_bytes());
            (crc16(&nuly), 0x8000u16 >> bit)
        })
        .collect();
    let (mut vysledok, mut zvysok) = (0u16, ciel);
    for bit in (0..16).rev() {
        let m = 1u16 << bit;
        if let Some(p) = riadky.iter().position(|r| r.0 & m != 0) {
            let pivot = riadky.remove(p);
            for r in riadky.iter_mut().filter(|r| r.0 & m != 0) {
                r.0 ^= pivot.0;
                r.1 ^= pivot.1;
            }
            if zvysok & m != 0 {
                zvysok ^= pivot.0;
                vysledok ^= pivot.1;
            }
        }
    }
    assert_eq!(zvysok, 0, "crc1 bez riešenia");
    ramec[2..4].copy_from_slice(&vysledok.to_be_bytes());
    let n = ramec.len();
    ramec[n - 2..].fill(0);
    let c = crc16(&ramec[2..n - 2]);
    ramec[n - 2..].copy_from_slice(&c.to_be_bytes());
    assert!(crc16(&ramec[2..]) == 0 && crc16(&ramec[2..pat]) == 0);
}

/// **H158 (nález H157 d3):** výstup LPCM s viac kanálmi (TV alebo prijímač bez priechodu AC-3, `--kanalov 6`):
/// Matroska dá len počet kanálov (3/1 a 2/2 ako „4“ = FL FR BL BR), rámec má iné rozloženie – dekodér ho zmieša do
/// rozloženia stopy, prevodník HDMI bloky prijme (predtým pri každom „zmena formátu zvuku“ → bez zvuku). Aj zmena
/// rozloženia počas toku (2/0+LFE → 3/2+LFE → 3/1 → 2/2) – žiadny rámec nevypadne, výstup nie je ticho.
#[test]
fn h158_ac3_viackanalovy_vystup_lpcm() {
    use orchidea_media::prehravanie::vystup_zvuku;
    use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
    use orchidea_media::stopa::ParametreZvuku;
    use orchidea_media::{CestaZvuku, VolbyZvuku};
    let viac = SchopnostiHdmi {
        formaty: vec![FormatVzoriekHdmi::S16Le],
        max_kanalov: 8,
        frekvencie: vec![],
        max_bitov: 24,
        priechod_ac3: false,
        priechod_eac3: false,
        oneskorenie_tv_ns: None,
    };
    let prehraj = |kanalov: u8, pakety: &[Paket]| -> (CestaZvuku, usize, usize, bool) {
        let mut s = Stopa::nova(1, Kodek::Ac3, orchidea_media::cas::zakladna_90k());
        let rozlozenie = RozlozenieKanalov::predvolene(kanalov).expect("predvolené");
        s.zvuk = Some(ParametreZvuku { frekvencia: 48_000, kanalov, rozlozenie, bitov: None });
        let (mut p, d) = vystup_zvuku(&s, &viac, VolbyZvuku::default(), None).expect("výstup");
        let mut d = d.expect("dekodér");
        let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO);
        let (mut ok, mut chyb, mut zvuk) = (0, 0, false);
        for paket in pakety {
            match d.dekoduj(paket, &mut blok).and_then(|_| p.pcm(&blok)) {
                Ok(z) => {
                    ok += 1;
                    zvuk |= z.data.iter().any(|&b| b != 0);
                }
                Err(_) => chyb += 1,
            }
        }
        (p.cesta(), ok, chyb, zvuk)
    };
    let pakety = |ramce: &[Vec<u8>]| -> Vec<Paket> {
        ramce
            .iter()
            .enumerate()
            .map(|(i, r)| Paket { data: r.clone(), pts: Some(i as i64 * 1536), ..Paket::default() })
            .collect()
    };
    let mut n = nahoda(158);
    let mut vysledky = Vec::new();
    for (acmod, lfe) in [(5u8, false), (6, false), (4, false), (2, true), (3, true), (6, true), (7, true)] {
        let mut ramce = platne_ramce_ac3(&mut n, 12, |h| h.fscod == 0 && h.acmod == acmod && h.lfeon == lfe);
        for r in &mut ramce {
            nastav_crc_ac3(r);
        }
        let kanalov = orchidea_media::ac3::Hlavicka::z_bajtov(&ramce[0]).expect("hlavička").kanalov() as u8;
        let (cesta, ok, chyb, zvuk) = prehraj(kanalov, &pakety(&ramce));
        vysledky.push(format!("acmod {acmod} lfe {lfe}: {cesta:?} {ok}/12 chýb {chyb} zvuk {zvuk}"));
        assert_eq!(cesta, CestaZvuku::Pcm, "{vysledky:?}");
        assert_eq!((ok, chyb, zvuk), (12, 0, true), "{vysledky:?}");
    }
    println!("H158 {vysledky:?}");
    let mut zmes = Vec::new();
    for (acmod, lfe) in [(2u8, true), (7, true), (5, false), (6, false)] {
        zmes.extend(platne_ramce_ac3(&mut n, 3, |h| h.fscod == 0 && h.acmod == acmod && h.lfeon == lfe));
    }
    for r in &mut zmes {
        nastav_crc_ac3(r);
    }
    // stopa podľa prvého rámca (2/0+LFE = 3 kanály) aj 5.1
    for kanalov in [3u8, 6] {
        let (cesta, ok, chyb, zvuk) = prehraj(kanalov, &pakety(&zmes));
        assert_eq!(
            (cesta, ok, chyb, zvuk),
            (CestaZvuku::Pcm, 12, 0, true),
            "zmena rozloženia, stopa {kanalov} k."
        );
    }
}

/// H124: rámce generátora s 6 platnými blokmi (bap 0 – výstup je dither, náhodné blksw, dithflag, dynrng, väzba,
/// rematrix), ktoré dekodér prijme; `filter` vyberie režim (hlavička).
///
/// **H158 (nález H157 D2):** úzky filter (fscod, acmod aj lfeon) prepustí ≈ 1/48 rámcov a dekodér z nich prijme len
/// časť – 200 pokusov na rámec pri 3 rámcoch nestačilo (semienko 3: 1 z 3). Pokusov je `2000 · počet`, najmenej
/// 20 000; slučka skončí hneď po `pocet` rámcoch, takže pri šťastí to nič nestojí.
fn platne_ramce_ac3(
    n: &mut Nahoda,
    pocet: usize,
    filter: impl Fn(&orchidea_media::ac3::Hlavicka) -> bool,
) -> Vec<Vec<u8>> {
    use orchidea_media::ac3::{DekoderAc3, Hlavicka};
    let mut skuska = DekoderAc3::novy();
    skuska.kontrola_crc = false;
    let mut v = Vec::new();
    for _ in 0..(2000 * pocet).max(20_000) {
        let mut r = ramec_ac3(n, true);
        if !Hlavicka::z_bajtov(&r).is_some_and(|h| filter(&h)) {
            continue;
        }
        // H158: CRC (crc1, crc2 – posledné 2 bajty) už pred overením – skúšky ich nastavia tak či tak a crc2 prepíše
        // koniec rámca; predtým „platný“ rámec po nastavení CRC skúška nerozobrala (semienka 9 a 22: „blok presahuje
        // koniec rámca“). Rámec platný v stave dekodéra po doteraz **prijatých** rámcoch (tak ich dekóduje skúška) –
        // odmietnutý pokus stav nemení.
        nastav_crc_ac3(&mut r);
        let mut d = skuska.clone();
        if d.dekoduj_ramec(&r).is_ok() {
            skuska = d;
            v.push(r);
            if v.len() == pocet {
                break;
            }
        }
    }
    assert_eq!(v.len(), pocet, "generátor nedal dosť platných rámcov");
    v
}

/// **H124:** dekódovanie so zmiešaním na stereo pred IMDCT (`DekoderAc3::dekoduj_ramec_stereo`) dá to isté ako
/// dekódovanie všetkých kanálov a zmiešanie vzoriek v `f64` koeficientmi `hdmi::zmiesanie_stereo` – na rámcoch
/// všetkých režimov kanálov (acmod 0–7, s LFE aj bez, zmena režimu medzi rámcami vynuluje prekrytie v oboch
/// cestách), s ditherom (tá istá postupnosť), dynrng, väzbou, rematrixom a **rôznym blksw kanálov v bloku**.
#[test]
fn ac3_zvuk_stereo_pred_imdct_ramce() {
    use orchidea_media::ac3::{DekoderAc3, Hlavicka};
    let mut n = nahoda(124);
    let ramce = platne_ramce_ac3(&mut n, 120, |_| true);
    let (mut a, mut b) = (DekoderAc3::novy(), DekoderAc3::novy());
    a.kontrola_crc = false;
    b.kontrola_crc = false;
    let mut von = vec![0f32; 2 * 1536];
    let (mut max_rozdiel, mut max_hodnota, mut kratkych_zmiesanych) = (0f64, 0f64, 0u64);
    for r in &ramce {
        let h = Hlavicka::z_bajtov(r).expect("hlavička");
        let k = orchidea_media::hdmi::zmiesanie_stereo(h.rozlozenie());
        let k32: Vec<[f32; 2]> = k.iter().map(|x| [x[0] as f32, x[1] as f32]).collect();
        let kanaly = a.dekoduj_ramec(r).expect("dekódovanie všetkých kanálov");
        let pred = b.statistika().kratke;
        b.dekoduj_ramec_stereo(r, &k32, &mut von).expect("dekódovanie so zmiešaním");
        if h.nfchans() > 1 && b.statistika().kratke > pred {
            kratkych_zmiesanych += 1;
        }
        for s in 0..2 {
            for t in 0..1536 {
                let ref_: f64 = kanaly.iter().zip(&k).map(|(c, kk)| kk[s] * c[t] as f64).sum();
                max_rozdiel = max_rozdiel.max((ref_ - von[s * 1536 + t] as f64).abs());
                max_hodnota = max_hodnota.max(ref_.abs());
            }
        }
    }
    assert!(kratkych_zmiesanych > 20, "rámce s krátkymi blokmi: {kratkych_zmiesanych}");
    assert!(max_hodnota > 0.1, "skúška bez signálu: {max_hodnota}");
    // zaokrúhlenie f32 (relatívne ~1e−7 na transformáciu): hlboko pod 1 LSB 16 bitov pri plnom rozsahu
    assert!(max_rozdiel < 4e-6 * max_hodnota.max(1.0), "rozdiel {max_rozdiel:e} pri špičke {max_hodnota}");
}

/// **H124:** cesta prehrávača `vystup_zvuku` pri výstupe stereo (televízor s 2 kanálmi): dekodér AC-3 vracia už
/// zmiešané stereo a prevodník HDMI robí obmedzovač a zaokrúhlenie – bajty pre ovládač sa od dnešnej cesty
/// (dekodér všetkých kanálov + zmiešanie v prevodníku) líšia najviac o 1 najnižší bit 16 bitov (aj pri výstupe
/// 24 bitov). Pri výstupe 5.1 a pri priechode IEC 61937 sa nemení nič (bit po bite).
#[test]
fn ac3_zvuk_stereo_vystup_zvuku() {
    use orchidea_media::prehravanie::vystup_zvuku;
    use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
    use orchidea_media::zvuk::dekoder_zvuku;
    use orchidea_media::{CestaZvuku, DekoderZvuku, PrevodnikZvuku, VolbyZvuku};
    let mut n = nahoda(1241);
    // súbor .ac3: 5.1 (3/2 + LFE), 48 kHz, so správnym CRC
    let mut d = Vec::new();
    // H332: dekodér mieša úrovňami toku – cmixlev a surmixlev „00“ (−3 dB, bity za acmod) a bez alternatívnej
    // syntaxe (bsid 6) dajú tie isté koeficienty ako prevodník (ITU-R BS.775), inak by sa cesty líšili právom
    for mut r in platne_ramce_ac3(&mut n, 40, |h| h.fscod == 0 && h.acmod == 7 && h.lfeon && h.bsid != 6) {
        r[6] &= !0x1E;
        nastav_crc_ac3(&mut r);
        d.extend(r);
    }
    let mut k =
        orchidea_media::kontajner::otvor(PametovyZdroj::novy(d), Limity::default()).expect("súbor .ac3");
    let stopa = k.stopy()[0].clone();
    assert_eq!(stopa.zvuk.expect("zvuk").rozlozenie, RozlozenieKanalov::S5_1);
    let mut pakety = Vec::new();
    while let Some(p) = k.dalsi_paket().expect("paket") {
        pakety.push(p);
    }
    let tv = |formaty: Vec<FormatVzoriekHdmi>, kanalov: u8, priechod: bool| SchopnostiHdmi {
        formaty,
        max_kanalov: kanalov,
        frekvencie: vec![],
        max_bitov: 24,
        priechod_ac3: priechod,
        priechod_eac3: false,
        oneskorenie_tv_ns: None,
    };
    let beh = |p: &mut PrevodnikZvuku, d: &mut dyn DekoderZvuku, rozlozenie: RozlozenieKanalov| -> Vec<u8> {
        let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::S5_1);
        let mut von = Vec::new();
        for paket in &pakety {
            d.dekoduj(paket, &mut blok).expect("dekódovanie");
            assert_eq!(blok.rozlozenie, rozlozenie);
            von.extend(p.pcm(&blok).expect("prevod").data);
        }
        von
    };
    let volby = VolbyZvuku::default();
    for (formaty, bajtov) in [(vec![FormatVzoriekHdmi::S16Le], 2usize), (vec![FormatVzoriekHdmi::S32Le], 4)] {
        let sch = tv(formaty, 2, false);
        // dnešná cesta: dekodér všetkých kanálov, zmiešanie v prevodníku
        let mut d1 = dekoder_zvuku(&stopa).expect("dekodér");
        d1.kompresia_dynamiky(volby.kompresia_dynamiky); // H332: ako `vystup_zvuku`
        let mut p1 = PrevodnikZvuku::novy(&stopa, &sch, volby).expect("prevodník");
        let a = beh(&mut p1, d1.as_mut(), RozlozenieKanalov::S5_1);
        // H124: zmiešanie v dekodéri pred IMDCT
        let (mut p2, d2) = vystup_zvuku(&stopa, &sch, volby, None).expect("výstup");
        let mut d2 = d2.expect("dekodér");
        assert_eq!(p2.cesta(), CestaZvuku::ZmiesanieNaStereo);
        assert_eq!(p2.nastavenie(), p1.nastavenie());
        assert_eq!((d2.parametre().kanalov, d2.parametre().rozlozenie), (2, RozlozenieKanalov::STEREO));
        let b = beh(&mut p2, d2.as_mut(), RozlozenieKanalov::STEREO);
        assert_eq!(a.len(), b.len());
        let vzorka = |x: &[u8]| -> i64 {
            if bajtov == 2 {
                i16::from_le_bytes([x[0], x[1]]) as i64
            } else {
                (i32::from_le_bytes([x[0], x[1], x[2], x[3]]) >> 8) as i64
            }
        };
        let (mut max, mut rozne, mut spicka) = (0i64, 0usize, 0i64);
        for (x, y) in a.chunks_exact(bajtov).zip(b.chunks_exact(bajtov)) {
            let (x, y) = (vzorka(x), vzorka(y));
            max = max.max((x - y).abs());
            rozne += (x != y) as usize;
            spicka = spicka.max(x.abs());
        }
        let vzoriek = a.len() / bajtov;
        // 16 bitov: najviac 1 LSB pri hranici zaokrúhlenia (menej ako 1 % vzoriek); 24 bitov: rozdiel je na úrovni
        // presnosti f32 (obe cesty počítajú IMDCT v f32 – dnešná ani nová nie je presná na 24 bitov), najviac
        // 1 LSB 16 bitov (= 2^8 LSB 24 bitov) – rámce generátora sú hlasný šum (obmedzovač pracuje stále)
        let hranica = if bajtov == 2 { 1 } else { 1 << 8 };
        assert!(max <= hranica, "{bajtov} B: najväčší rozdiel {max} LSB ({rozne} z {vzoriek} vzoriek)");
        assert!(bajtov == 4 || rozne * 100 < vzoriek, "{bajtov} B: {rozne} z {vzoriek} vzoriek iných");
        assert!(spicka > 1000, "skúška bez signálu");
        // obmedzovač pracuje v oboch cestách rovnako (zisk z tých istých špičiek až na zaokrúhlenie)
        let (o1, o2) = (p1.obmedzenych_ramcov() as i64, p2.obmedzenych_ramcov() as i64);
        assert!(o1 > 0 && (o1 - o2).abs() * 100 <= o1, "obmedzených rámcov {o1} a {o2}");
    }
    // výstup 5.1 (televízor s 8 kanálmi): dekodér všetkých kanálov – bit po bite ako dnes
    let sch = tv(vec![FormatVzoriekHdmi::S32Le], 8, false);
    let mut d1 = dekoder_zvuku(&stopa).expect("dekodér");
    d1.kompresia_dynamiky(volby.kompresia_dynamiky); // H332: ako `vystup_zvuku`
    let mut p1 = PrevodnikZvuku::novy(&stopa, &sch, volby).expect("prevodník");
    let (mut p2, d2) = vystup_zvuku(&stopa, &sch, volby, None).expect("výstup");
    let mut d2 = d2.expect("dekodér");
    assert_eq!(p2.cesta(), CestaZvuku::Pcm);
    assert_eq!(d2.parametre().kanalov, 6);
    assert_eq!(
        beh(&mut p1, d1.as_mut(), RozlozenieKanalov::S5_1),
        beh(&mut p2, d2.as_mut(), RozlozenieKanalov::S5_1)
    );
    // priechod: bez dekodéra
    let (p, d) =
        vystup_zvuku(&stopa, &tv(vec![FormatVzoriekHdmi::S16Le], 2, true), volby, None).expect("výstup");
    assert!(matches!(p.cesta(), CestaZvuku::Priechod(_)) && d.is_none());
}

/// **H332 – hlasitosť pre televízor** (skúška 19. 12. 2026: filmy pri hlasitosti TV 60 %, vysielanie 15–25 %): s voľbou
/// `hlasitost_tv` je výstup dekodéra AC-3 presne `zisk`-krát silnejší (zisk podľa `dialnorm` rámca na −23 dB, najviac
/// +8 dB, nikdy stlmenie), aj **stopa 2.0** ide cestou zmiešania (obmedzovač špičiek) a výstup prevodníka **nikdy
/// neprekročí plný rozsah**. Bez voľby sa nemení nič (stopa 2.0 ide cestou PCM ako doteraz).
#[test]
fn h332_hlasitost_tv_podla_dialnorm() {
    use orchidea_media::ac3::zisk_hlasitosti_tv_db;
    use orchidea_media::prehravanie::vystup_zvuku;
    use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
    use orchidea_media::{CestaZvuku, VolbyZvuku};
    assert_eq!([0u8, 1, 20, 23, 24, 27, 31].map(zisk_hlasitosti_tv_db), [8.0, 0.0, 0.0, 0.0, 1.0, 4.0, 8.0]);
    let sch = SchopnostiHdmi {
        formaty: vec![FormatVzoriekHdmi::S32Le],
        max_kanalov: 2,
        frekvencie: vec![],
        max_bitov: 24,
        priechod_ac3: false,
        priechod_eac3: false,
        oneskorenie_tv_ns: None,
    };
    let mut n = nahoda(332);
    let (mut zosilnenych, mut obmedzenych) = (0, 0);
    for acmod in [7u8, 2] {
        let mut d = Vec::new();
        for mut r in
            platne_ramce_ac3(&mut n, 30, |h| h.fscod == 0 && h.acmod == acmod && (acmod == 7 || !h.lfeon))
        {
            // 2/0 bez LFE (2.1 sa mieša aj bez voľby); dialnorm všetkých rámcov −27 dB (film ho nemení; pri zmene sa zisk prelína oknom): 5 bitov za lfeon –
            // 3/2: bit 56 (bajt 7 hore), 2/0: bit 54 (bajt 6 dole a bajt 7 hore)
            if acmod == 7 {
                r[7] = (r[7] & 0x07) | (27 << 3);
            } else {
                r[6] |= 0x03;
                r[7] = (r[7] & 0x1F) | (0b011 << 5);
            }
            nastav_crc_ac3(&mut r);
            d.extend(r);
        }
        let mut k =
            orchidea_media::kontajner::otvor(PametovyZdroj::novy(d), Limity::default()).expect(".ac3");
        let stopa = k.stopy()[0].clone();
        let mut pakety = Vec::new();
        while let Some(p) = k.dalsi_paket().expect("paket") {
            pakety.push(p);
        }
        let bez = VolbyZvuku::default();
        let s = VolbyZvuku { hlasitost_tv: true, ..bez };
        let (mut p1, d1) = vystup_zvuku(&stopa, &sch, bez, None).expect("výstup");
        let (mut p2, d2) = vystup_zvuku(&stopa, &sch, s, None).expect("výstup");
        let (mut d1, mut d2) = (d1.expect("dekodér"), d2.expect("dekodér"));
        let cesta_bez = if acmod == 2 { CestaZvuku::Pcm } else { CestaZvuku::ZmiesanieNaStereo };
        assert_eq!((p1.cesta(), p2.cesta()), (cesta_bez, CestaZvuku::ZmiesanieNaStereo), "acmod {acmod}");
        assert!(p2.zmiesava_dekoder());
        assert_eq!(d1.hlasitost_toku(), None, "pred prvým rámcom");
        let (mut b1, mut b2) = (
            BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO),
            BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO),
        );
        for paket in &pakety {
            d1.dekoduj(paket, &mut b1).expect("dekódovanie");
            d2.dekoduj(paket, &mut b2).expect("dekódovanie");
            let (h1, h2) = (d1.hlasitost_toku().expect("tok"), d2.hlasitost_toku().expect("tok"));
            assert_eq!((h1.zisk_db, h1.dialnorm), (0.0, h2.dialnorm));
            assert_eq!(h2.dialnorm, 27);
            assert!((h2.zisk_db - 4.0).abs() < 1e-4, "{h2:?}");
            zosilnenych += (h2.zisk_db > 0.0) as usize;
            let zisk = 10f64.powf(f64::from(h2.zisk_db) / 20.0);
            let (VzorkyZvuku::F32(x), VzorkyZvuku::F32(y)) = (&b1.vzorky, &b2.vzorky) else {
                panic!("f32");
            };
            assert_eq!((b1.kanalov(), b2.kanalov(), x.len()), (2, 2, y.len()));
            for (a, b) in x.iter().zip(y) {
                let (a, b) = (f64::from(*a) * zisk, f64::from(*b));
                // zaokrúhlenie f32: zisk je raz v koeficientoch pred IMDCT, raz za ňou (šum generátora má veľké
                // koeficienty, ktoré sa odčítajú)
                assert!((a - b).abs() <= 1e-4 * a.abs().max(1.0), "{a} ≠ {b} (zisk {zisk})");
            }
            // prevodník: nič mimo plného rozsahu (S32Le, 24 bitov hore)
            for v in p2.pcm(&b2).expect("prevod").data.chunks_exact(4) {
                let v = i32::from_le_bytes([v[0], v[1], v[2], v[3]]) >> 8;
                assert!((-(1 << 23)..(1 << 23)).contains(&v));
            }
            p1.pcm(&b1).expect("prevod");
        }
        obmedzenych += p2.obmedzenych_ramcov();
    }
    assert!(zosilnenych > 10, "generátor: zosilnených rámcov len {zosilnenych}");
    assert!(obmedzenych > 0, "hlasný šum generátora má rozhýbať obmedzovač");
}

/// **H154 (nález H151 d1):** AC-3 4.0 (3/1), 4.0 bočné (2/2), 2/1, 2/0 + LFE, 3/0 + LFE a 2/2 + LFE v Matroske
/// (kontajner dá len počet kanálov → predvolené rozloženie, napr. 4 = FL FR BL BR) a v MP4 (`dac3`, ETSI TS 102 366
/// F.4) pri výstupe stereo: rozloženie určí rámec (BSI acmod + lfeon, ATSC A/52 §5.4.2.3), kontajner je len
/// nápoveda – všetky rámce sa dekódujú a bajty pre ovládač sú tie isté ako pri stope so správnym rozložením.
/// Pred opravou: pri 3/1, 2/2 … 0 zo všetkých rámcov (chyba dekodéra „rozloženie toku nesedí so zmiešaním“).
/// Aj zmena rozloženia počas toku (prepnutie programov 2/0 ↔ 3/1 ↔ 3/2) – žiadny rámec nevypadne.
#[test]
fn h154_ac3_rozlozenie_z_ramca_nie_z_kontajnera() {
    use orchidea_media::prehravanie::vystup_zvuku;
    use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
    use orchidea_media::stopa::ParametreZvuku;
    use orchidea_media::{CestaZvuku, VolbyZvuku};
    use spolocne::mp4::{StopaMp4, bx, subor, zvuk};
    let stereo = SchopnostiHdmi {
        formaty: vec![FormatVzoriekHdmi::S16Le],
        max_kanalov: 2,
        frekvencie: vec![],
        max_bitov: 24,
        priechod_ac3: false,
        priechod_eac3: false,
        oneskorenie_tv_ns: None,
    };
    let volby = VolbyZvuku::default();
    // stopa → (dobrých rámcov, chýb, bajty pre ovládač)
    let prehraj = |stopa: &Stopa, pakety: &[Paket]| -> (usize, usize, Vec<u8>) {
        let (mut p, d) = vystup_zvuku(stopa, &stereo, volby, None).expect("výstup");
        let mut d = d.expect("dekodér");
        assert_eq!(p.cesta(), CestaZvuku::ZmiesanieNaStereo);
        let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO);
        let (mut ok, mut chyb, mut von) = (0, 0, Vec::new());
        for paket in pakety {
            match d.dekoduj(paket, &mut blok).and_then(|_| p.pcm(&blok)) {
                Ok(z) => {
                    ok += 1;
                    von.extend(z.data);
                }
                Err(_) => chyb += 1,
            }
        }
        (ok, chyb, von)
    };
    let mut n = nahoda(154);
    let mut vysledky = Vec::new();
    for (acmod, lfe) in [(5u8, false), (6, false), (4, false), (2, true), (3, true), (6, true), (7, true)] {
        let mut ramce = platne_ramce_ac3(&mut n, 12, |h| h.fscod == 0 && h.acmod == acmod && h.lfeon == lfe);
        for r in &mut ramce {
            nastav_crc_ac3(r);
        }
        let pakety: Vec<Paket> = ramce
            .iter()
            .enumerate()
            .map(|(i, r)| Paket { data: r.clone(), pts: Some(i as i64 * 1536), ..Paket::default() })
            .collect();
        let h = orchidea_media::ac3::Hlavicka::z_bajtov(&ramce[0]).expect("hlavička");
        let kanalov = h.kanalov() as u8;
        let spravna = |rozlozenie| {
            let mut s = Stopa::nova(1, Kodek::Ac3, orchidea_media::cas::zakladna_90k());
            s.zvuk = Some(ParametreZvuku { frekvencia: 48_000, kanalov, rozlozenie, bitov: None });
            s
        };
        // Matroska: A_AC3 bez CodecPrivate – kontajner vie len počet kanálov
        let mkv = spravna(RozlozenieKanalov::predvolene(kanalov).expect("predvolené"));
        let (ok_ref, chyb_ref, ref_) = prehraj(&spravna(h.rozlozenie()), &pakety);
        assert_eq!((ok_ref, chyb_ref), (12, 0), "acmod {acmod} lfe {lfe}: stopa so správnym rozložením");
        let (ok, chyb, von) = prehraj(&mkv, &pakety);
        vysledky.push(format!("acmod {acmod} lfe {lfe}: kontajner {ok}/{} chýb {chyb}", pakety.len()));
        assert!(von == ref_, "acmod {acmod} lfe {lfe}: ako so správnym rozložením ({vysledky:?})");
        // MP4: počet kanálov záznamu 2 (ETSI TS 102 366 F.3 – pole sa neberie do úvahy), skutočnosť v dac3
        let bsi = |acmod: u8, lfe: bool| -> Vec<u8> {
            // fscod 2 b, bsid 5 b, bsmod 3 b, acmod 3 b, lfeon 1 b, bit_rate_code 5 b, rezerva 5 b
            let v: u32 = (8 << 17) | (u32::from(acmod) << 11) | (u32::from(lfe) << 10) | (14 << 5);
            v.to_be_bytes()[1..].to_vec()
        };
        let d = subor(
            &[StopaMp4 {
                id: 1,
                video: false,
                mierka: 48_000,
                vzorky: ramce.iter().map(|r| (r.clone(), 1536, 0, true)).collect(),
                vzoriek_v_kusku: 4,
                uprava: None,
                zaznam: zvuk(b"ac-3", 2, 16, 48_000, &bx(b"dac3", &bsi(acmod, lfe))),
            }],
            false,
            false,
            false,
        );
        let mut m = Mp4::otvor(PametovyZdroj::novy(d), Limity::default()).expect("MP4");
        let stopa = m.stopy()[0].clone();
        assert_eq!(
            stopa.zvuk.map(|z| (z.kanalov, z.rozlozenie)),
            Some((kanalov, h.rozlozenie())),
            "acmod {acmod} lfe {lfe}: MP4 z dac3"
        );
        let mut pakety_mp4 = Vec::new();
        while let Some(p) = m.dalsi_paket().expect("paket") {
            pakety_mp4.push(p);
        }
        let (ok, chyb, von) = prehraj(&stopa, &pakety_mp4);
        assert_eq!((ok, chyb), (12, 0), "acmod {acmod} lfe {lfe}: MP4");
        assert!(von == ref_, "acmod {acmod} lfe {lfe}: MP4 ako so správnym rozložením");
    }
    println!("H154 {vysledky:?}");
    // prepnutie programov počas toku (3/2 + LFE → 2/0 → 3/1 → 2/2) pri zmiešaní na stereo: žiadny rámec nevypadne
    let mut zmes = Vec::new();
    for (acmod, lfe) in [(7u8, true), (2, false), (5, false), (6, false)] {
        zmes.extend(platne_ramce_ac3(&mut n, 3, |h| h.fscod == 0 && h.acmod == acmod && h.lfeon == lfe));
    }
    for r in &mut zmes {
        nastav_crc_ac3(r);
    }
    let pakety: Vec<Paket> = zmes
        .iter()
        .enumerate()
        .map(|(i, r)| Paket { data: r.clone(), pts: Some(i as i64 * 1536), ..Paket::default() })
        .collect();
    let mut s = Stopa::nova(1, Kodek::Ac3, orchidea_media::cas::zakladna_90k());
    s.zvuk = Some(ParametreZvuku {
        frekvencia: 48_000,
        kanalov: 6,
        rozlozenie: RozlozenieKanalov::S5_1,
        bitov: None,
    });
    let (ok, chyb, _) = prehraj(&s, &pakety);
    assert_eq!((ok, chyb), (12, 0), "zmena rozloženia počas toku");
}
