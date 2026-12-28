//! Skúšky H471: sonda stôp (MPEG-TS, MKV, MP4), výber stôp, prebalenie MKV → MKV a MP4 → MKV, mená a príznaky stôp
//! podľa pravidiel a automatické kapitoly. Všetko v pamäti (beží aj pod WASI); výsledok číta vlastná čítačka EBML.

mod spolocne;
mod zdroje;

use lyra_stiahnutie::citanie::{self, RozborMkv};
use lyra_stiahnutie::kapitoly::Kapitola;
use lyra_stiahnutie::{
    ChybaSondy, FormatZdroja, StavStopy, Suhrn, VolbyKapitol, VolbyPrebalenia, VyberStop, prebal,
    prebal_subor, sonda_stop, sonda_stop_casti,
};
use orchidea_media::zdroj::PametovyZdroj;
use spolocne::Nastavenie;
use std::io::Cursor;
use zdroje::*;

fn volby() -> VolbyPrebalenia {
    VolbyPrebalenia { zrno_uid: Some(471), ..VolbyPrebalenia::default() }
}

fn prebal_d(d: &[u8], v: &VolbyPrebalenia) -> (Vec<u8>, RozborMkv, Suhrn) {
    let (w, s) =
        prebal_subor(PametovyZdroj::novy(d.to_vec()), Cursor::new(Vec::new()), v, None).expect("prebalenie");
    let d = w.into_inner();
    let r = citanie::rozober(&d).expect("rozbor");
    (d, r, s)
}

fn mena(r: &RozborMkv) -> Vec<String> {
    r.stopy.iter().map(|s| s.meno.clone().unwrap_or_default()).collect()
}

// ------------------------------------------------------------------------------------------ MPEG-TS

#[test]
fn sonda_ts_vsetky_stopy() {
    let ts = spolocne::prud(&Nastavenie::default());
    let s = sonda_stop(&ts, None).expect("sonda");
    assert_eq!(s.format, FormatZdroja::MpegTs);
    let ids: Vec<u64> = s.stopy.iter().map(|x| x.id).collect();
    // video, zvuk slk, zvuk eng, titulky DVB ces; teletext nakoniec (nezapísateľný)
    assert_eq!(ids, [0x100, 0x101, 0x102, 0x103, 0x104]);
    let m: Vec<&str> = s.stopy.iter().map(|x| x.meno.as_str()).collect();
    assert_eq!(m[..4], ["H.264 320×240", "Slovenčina – AAC 2.0", "Angličtina – AAC 2.0", "Čeština (DVB)"]);
    assert!(s.stopy[..4].iter().all(|x| x.zapisatelna && x.oznacena));
    let tt = &s.stopy[4];
    assert!(!tt.zapisatelna && !tt.oznacena && tt.dovod.as_deref().unwrap().contains("teletext"));
    assert_eq!(s.stopy[1].jazyk.as_deref(), Some("sk"));
    assert_eq!(s.stopy[1].kanalov, Some(2));
    assert_eq!((s.stopy[0].sirka, s.stopy[0].vyska), (Some(320), Some(240)));
    assert!(s.stopy[0].predvolena && s.stopy[1].predvolena && !s.stopy[2].predvolena);
}

#[test]
fn vyber_ts_odznacena_stopa_chyba() {
    let ts = spolocne::prud(&Nastavenie::default());
    let v = VolbyPrebalenia { vyber: VyberStop::Okrem(vec![0x102, 0x103]), ..volby() };
    let (w, suhrn) = prebal(&ts, Cursor::new(Vec::new()), v).unwrap();
    let r = citanie::rozober(&w.into_inner()).unwrap();
    assert_eq!(r.stopy.len(), 2);
    assert_eq!(mena(&r), ["H.264 320×240", "Slovenčina – AAC 2.0"]);
    let eng = suhrn.stopy.iter().find(|s| s.pid == 0x102).unwrap();
    assert!(matches!(&eng.stav, StavStopy::Preskocena(d) if d.contains("odznačená")), "{eng:?}");
    // len zvuk (MKA)
    let v = VolbyPrebalenia { len_zvuk: true, ..volby() };
    let (w, _) = prebal(&ts, Cursor::new(Vec::new()), v).unwrap();
    let r = citanie::rozober(&w.into_inner()).unwrap();
    assert!(r.stopy.iter().all(|s| s.typ == 2));
    assert_eq!(r.stopy.len(), 2);
}

// ------------------------------------------------------------------------------------------ MKV

#[test]
fn sonda_mkv_zo_zaciatku() {
    let d = zdroj_mkv(4, Vec::new());
    let s = sonda_stop(&d[..d.len().min(4096)], None).expect("sonda MKV");
    assert_eq!(s.format, FormatZdroja::Matroska);
    let m: Vec<&str> = s.stopy.iter().map(|x| x.meno.as_str()).collect();
    assert_eq!(
        m,
        [
            "H.264 320×240",
            "Čeština – AC-3 5.1",
            "Angličtina – AAC 2.0 – komentár",
            "Forced",
            "Angličtina (SRT)"
        ]
    );
    assert!(s.stopy[2].komentar && !s.stopy[2].predvolena);
    // bez preferovaných jazykov nie sú vynútené titulky aktívne (UNIVERSUM: len v preferovanom jazyku)
    assert!(!s.stopy[3].vynutena);
    assert_eq!(s.trvanie_ms, Some(4000));
}

#[test]
fn mkv_na_mkv_vyber_mena_priznaky() {
    let d = zdroj_mkv(10, Vec::new());
    let zdroj = citanie::rozober(&d).unwrap();
    let v = VolbyPrebalenia {
        preferovane_jazyky: vec!["ces".into(), "slk".into()],
        vyber: VyberStop::Okrem(vec![4]),
        ..volby()
    };
    let (vystup, r, suhrn) = prebal_d(&d, &v);
    assert!(r.uplny && r.segment_uzavrety);
    assert_eq!(r.stopy.len(), 4, "odznačené titulky eng chýbajú");
    let kodeky: Vec<&str> = r.stopy.iter().map(|s| s.kodek.as_str()).collect();
    assert_eq!(kodeky, ["V_MPEG4/ISO/AVC", "A_AC3", "A_AAC", "S_TEXT/UTF8"]);
    assert_eq!(
        mena(&r),
        ["H.264 320×240", "Čeština – AC-3 5.1", "Angličtina – AAC 2.0 – komentár", "Forced"]
    );
    // príznaky: video, český dabing; slovenské vynútené sú aktívne (ces vynútené nie sú) → predvolené aj vynútené
    let p: Vec<(bool, bool)> = r.stopy.iter().map(|s| (s.predvolena, s.vynutena)).collect();
    assert_eq!(p, [(true, false), (true, false), (false, false), (true, true)]);
    assert!(r.stopy[2].komentar);
    assert_eq!(r.stopy[1].povodna, Some(false), "FlagOriginal zo zdroja");
    assert_eq!(r.stopy[0].privatne, zdroj.stopy[0].privatne);
    assert_eq!(r.stopy[0].navyse_video, zdroj.stopy[0].navyse_video, "Colour prenesené");
    assert_eq!(r.stopy[2].privatne, [0x11, 0x90]);
    assert_eq!((r.stopy[1].frekvencia, r.stopy[1].kanalov), (Some(48000.0), Some(6)));
    assert_eq!(r.stopy[1].jazyk_bcp47.as_deref(), Some("cs"));
    // bloky a časy ako v zdroji
    for (novy, stary) in [(1u64, 1u64), (2, 2), (3, 3), (4, 5)] {
        let a: Vec<(i64, bool, Vec<u8>)> =
            r.bloky_stopy(novy).map(|b| (b.cas_ms, b.klucovy, b.data(&vystup).to_vec())).collect();
        let b: Vec<(i64, bool, Vec<u8>)> =
            zdroj.bloky_stopy(stary).map(|b| (b.cas_ms, b.klucovy, b.data(&d).to_vec())).collect();
        assert_eq!(a.len(), b.len(), "stopa {novy}");
        assert_eq!(a, b, "stopa {novy}");
    }
    assert!(r.bloky_stopy(4).all(|b| b.skupina && b.trvanie == Some(1500)));
    let eng = suhrn.stopy.iter().find(|s| s.pid == 4).unwrap();
    assert!(matches!(&eng.stav, StavStopy::Preskocena(d) if d.contains("odznačená")));
    // 10 s → bez automatických kapitol
    assert!(r.kapitoly.is_empty());
    assert_eq!(suhrn.kapitol, 0);
}

#[test]
fn automaticke_kapitoly_na_klucovych_snimkach() {
    let d = zdroj_mkv(150, Vec::new());
    let v = VolbyPrebalenia {
        kapitoly: VolbyKapitol { kazdych_min: 1, najkratsia_posledna_s: 10, ..VolbyKapitol::default() },
        ..volby()
    };
    let (_, r, suhrn) = prebal_d(&d, &v);
    let k: Vec<(u64, Option<u64>, &str)> = r
        .kapitoly
        .iter()
        .map(|k| (k.od_ns / 1_000_000, k.do_ns.map(|x| x / 1_000_000), k.meno.as_deref().unwrap()))
        .collect();
    // kľúčové snímky každých 42 × 40 ms = 1,68 s: 60 s → 60,48 s; 120 s → 119,28 s
    assert_eq!(
        k,
        [
            (0, Some(60_480), "Kapitola 01"),
            (60_480, Some(119_280), "Kapitola 02"),
            (119_280, Some(150_080), "Kapitola 03")
        ]
    );
    assert_eq!(suhrn.kapitol, 3);
    assert!(r.vydanie_predvolene);
    assert!(r.kapitoly.iter().all(|k| k.jazyk.as_deref() == Some("slo")
        && k.jazyk_bcp47.as_deref() == Some("sk")
        && k.zapnuta
        && !k.skryta));
    // každá kapitola začína na kľúčovej snímke videa
    for kap in &r.kapitoly {
        let b = r
            .bloky_stopy(1)
            .find(|b| b.cas_ms as u64 == kap.od_ns / 1_000_000)
            .expect("blok na začiatku kapitoly");
        assert!(b.klucovy);
    }
    assert!(r.poloha_seek(lyra_stiahnutie::id::CHAPTERS).is_some(), "SeekHead ukazuje na Chapters");
}

#[test]
fn kapitoly_zdroja_ostanu() {
    let d = zdroj_mkv(150, vec![Kapitola::nova(0, "Začiatok"), Kapitola::nova(30_000, "Stred")]);
    let v =
        VolbyPrebalenia { kapitoly: VolbyKapitol { kazdych_min: 1, ..VolbyKapitol::default() }, ..volby() };
    let (_, r, _) = prebal_d(&d, &v);
    let k: Vec<(u64, &str)> =
        r.kapitoly.iter().map(|k| (k.od_ns / 1_000_000, k.meno.as_deref().unwrap())).collect();
    assert_eq!(k, [(0, "Začiatok"), (30_000, "Stred")]);
}

// ------------------------------------------------------------------------------------------ MP4

#[test]
fn mp4_na_mkv() {
    let stopy = stopy_mp4();
    let d = subor_mp4(&stopy, false);
    let v = VolbyPrebalenia { preferovane_jazyky: vec!["sk".into()], ..volby() };
    let (vystup, r, suhrn) = prebal_d(&d, &v);
    assert!(r.uplny);
    let kodeky: Vec<&str> = r.stopy.iter().map(|s| s.kodek.as_str()).collect();
    assert_eq!(kodeky, ["V_MPEG4/ISO/AVC", "A_AAC", "A_AC3", "S_TEXT/UTF8", "S_TEXT/UTF8"]);
    assert_eq!(
        mena(&r),
        ["H.264 320×240", "Slovenčina – AAC 2.0", "Angličtina – AC-3 5.1", "Forced", "Angličtina (SRT)"]
    );
    let jazyky: Vec<&str> = r.stopy.iter().map(|s| s.jazyk.as_deref().unwrap()).collect();
    assert_eq!(jazyky, ["und", "slo", "eng", "slo", "eng"]);
    // slovenský zvuk = dabing → aktívne vynútené slovenské titulky sú predvolené; anglické nie
    let p: Vec<(bool, bool)> = r.stopy.iter().map(|s| (s.predvolena, s.vynutena)).collect();
    assert_eq!(p, [(true, false), (true, false), (false, false), (true, true), (false, false)]);
    assert_eq!(r.stopy[0].privatne, avcc(&spolocne::sps_h264(), &spolocne::pps_h264()));
    assert_eq!(r.stopy[1].privatne, [0x11, 0x90]);
    assert_eq!(r.stopy[2].kanalov, Some(6));
    // video: 750 snímok po 40 ms, kľúčové každú sekundu, údaje bez zmeny
    let video: Vec<_> = r.bloky_stopy(1).collect();
    assert_eq!(video.len(), 750);
    for (i, b) in video.iter().enumerate() {
        assert_eq!(b.cas_ms, i as i64 * 40);
        assert_eq!(b.klucovy, i % 25 == 0);
        assert_eq!(b.data(&vystup), &stopy[0].vzorky[i].0[..]);
    }
    let zvuk: Vec<i64> = r.bloky_stopy(2).map(|b| b.cas_ms).collect();
    assert_eq!(zvuk.len(), 1406);
    assert_eq!(zvuk[3], 64);
    assert_eq!(r.bloky_stopy(3).count(), 937);
    // titulky: len neprázdne, text bez dĺžky, trvanie z stts
    let slk: Vec<_> = r.bloky_stopy(4).collect();
    assert_eq!(slk.len(), 6);
    assert_eq!(slk[0].cas_ms, 4000);
    assert_eq!(slk[0].trvanie, Some(1000));
    assert_eq!(slk[0].data(&vystup), "Nápis 0".as_bytes());
    let eng: Vec<_> = r.bloky_stopy(5).collect();
    assert_eq!(eng.len(), 120);
    assert_eq!((eng[1].cas_ms, eng[1].data(&vystup)), (250, &b"Line 1"[..]));
    // stopy sú prepletené podľa času (žiadny blok nie je o viac ako okno pred predošlým)
    let mut najvac = 0;
    for b in &r.bloky {
        assert!(b.cas_ms + 2500 >= najvac, "blok {} ms po {} ms", b.cas_ms, najvac);
        najvac = najvac.max(b.cas_ms);
    }
    assert!(suhrn.stopy.iter().all(|s| matches!(s.stav, StavStopy::Zapisana { .. })));
}

#[test]
fn sonda_mp4_a_moov_na_konci() {
    let stopy = stopy_mp4();
    let d = subor_mp4(&stopy, true);
    let zaciatok = &d[..64 << 10];
    let od = match sonda_stop(zaciatok, Some(d.len() as u64)) {
        Err(ChybaSondy::TrebaUdaje { od }) => od,
        x => panic!("čakal som TrebaUdaje, prišlo {x:?}"),
    };
    let s =
        sonda_stop_casti(vec![(0, zaciatok.to_vec()), (od, d[od as usize..].to_vec())], Some(d.len() as u64))
            .expect("sonda s koncom");
    assert_eq!(s.format, FormatZdroja::Mp4);
    assert_eq!(s.stopy.len(), 5);
    assert_eq!(s.trvanie_ms, Some(30_000));
    let ids: Vec<u64> = s.stopy.iter().map(|x| x.id).collect();
    assert_eq!(ids, [1, 2, 3, 5, 4], "bez preferencií poradie zdroja, vynútené pred úplnými");
    assert!(s.stopy[3].meno == "Forced" && s.stopy[4].meno.contains("Angličtina"));
    assert_eq!(s.stopy[2].meno_zdroja.as_deref(), Some("Original"));
    // aj moov na začiatku a prebalenie súboru s moov na konci
    assert!(sonda_stop(&subor_mp4(&stopy, false)[..], None).is_ok());
    let (_, r, _) = prebal_d(&d, &volby());
    assert_eq!(r.bloky_stopy(1).count(), 750);
}

/// H479: cudzie značky (`Tags` – ENCODER, BPS, štatistiky), prílohy (obrázok) a staré mená stôp zo zdroja sa do
/// výsledku nedostanú; zapíšu sa len vlastné značky titulu.
#[test]
fn cudzie_znacky_a_prilohy_sa_nepreberaju() {
    use lyra_stiahnutie::ebml;
    use lyra_stiahnutie::znacky::{SIMPLE_TAG, TAG, TAG_NAME, TAG_STRING, TARGETS};
    let mut d = zdroj_mkv(4, Vec::new());
    let mut tags = Vec::new();
    ebml::hlavny(&mut tags, 0x1254_C367, |t| {
        ebml::hlavny(t, TAG, |g| {
            ebml::hlavny(g, TARGETS, |_| {});
            for (k, v) in
                [("ENCODER", "cudzí kóder"), ("BPS", "123456"), ("_STATISTICS_WRITING_APP", "nástroj")]
            {
                ebml::hlavny(g, SIMPLE_TAG, |s| {
                    ebml::utf8(s, TAG_NAME, k);
                    ebml::utf8(s, TAG_STRING, v);
                });
            }
        });
    });
    ebml::hlavny(&mut tags, 0x1941_A469, |a| {
        ebml::hlavny(a, 0x61A7, |f| {
            ebml::utf8(f, 0x466E, "obal.jpg");
            ebml::retazec(f, 0x4660, "image/jpeg");
            ebml::binarne(f, 0x465C, &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]);
            ebml::uint(f, 0x46AE, 7);
        });
    });
    // pripojiť na koniec segmentu a prepísať jeho dĺžku (8 bajtov za ID segmentu)
    let i = d.windows(4).position(|w| w == [0x18, 0x53, 0x80, 0x67]).unwrap() + 4;
    let dlzka = u64::from_be_bytes(d[i..i + 8].try_into().unwrap()) & 0x00FF_FFFF_FFFF_FFFF;
    d.extend_from_slice(&tags);
    let nova = (dlzka + tags.len() as u64) | 0x0100_0000_0000_0000;
    d[i..i + 8].copy_from_slice(&nova.to_be_bytes());
    let znacky = lyra_stiahnutie::ZnackyTitulu {
        nazov: Some("Vlastný názov".into()),
        rok: Some(2026),
        ..Default::default()
    };
    let v = VolbyPrebalenia { znacky: Some(znacky), ..volby() };
    let (vystup, r, _) = prebal_d(&d, &v);
    let ma = |vzor: &[u8]| vystup.windows(vzor.len()).any(|w| w == vzor);
    assert!(!ma(b"ENCODER") && !ma(b"BPS") && !ma(b"_STATISTICS"), "cudzie značky sa nepreberajú");
    assert!(!ma(b"obal.jpg") && !ma(&[0x19, 0x41, 0xA4, 0x69]), "prílohy sa nepreberajú");
    assert!(ma(b"DATE_RELEASED") && ma("Vlastný názov".as_bytes()), "vlastné značky titulu");
    assert!(r.stopy.iter().all(|s| s.zapnuta), "FlagEnabled");
    assert!(!mena(&r).iter().any(|m| m == "Commentary"), "staré mená sa nahradia");
}

/// Starší súbor bez trvania snímky (VLC pri prepnutí zvuku čaká na ďalšiu kľúčovú snímku) sa opraví na mieste.
#[test]
#[cfg(not(target_family = "wasm"))]
fn oprava_starsieho_suboru_na_mieste() {
    use lyra_stiahnutie::oprava::{VysledokOpravy, oprav_trvanie_snimky};
    let p = std::env::temp_dir().join(format!("orchidea-oprava-{}.mkv", std::process::id()));
    let mut v = popis(lyra_stiahnutie::mkv::DruhMkv::Video, "V_MPEG4/ISO/AVC", "und");
    v.privatne = avcc(&spolocne::sps_h264(), &spolocne::pps_h264());
    (v.sirka, v.vyska) = (Some(320), Some(240));
    let mut a = popis(lyra_stiahnutie::mkv::DruhMkv::Zvuk, "A_AAC", "slk");
    (a.privatne, a.frekvencia, a.kanalov) = (vec![0x11, 0x90], Some(48000.0), Some(2));
    let bloky: Vec<Blok> = (0..500)
        .flat_map(|i| {
            let kluc = i % 250 == 0;
            [
                (0, i * 40, None, kluc, ramec_avc(kluc, i as usize)),
                (1, i * 40, None, true, vec![0x21, i as u8, 5]),
            ]
        })
        .collect();
    let stary = subor_mkv(vec![v, a], &bloky, Vec::new());
    std::fs::write(&p, &stary).unwrap();
    let pred = citanie::rozober(&stary).unwrap();
    assert!(pred.stopy.iter().all(|s| s.predvolene_trvanie_ns.is_none()));
    assert_eq!(oprav_trvanie_snimky(&p), Ok(VysledokOpravy::Opravene));
    let novy = std::fs::read(&p).unwrap();
    assert_eq!(novy.len(), stary.len());
    let po = citanie::rozober(&novy).unwrap();
    let video = po.stopy.iter().find(|s| s.typ == lyra_stiahnutie::id::TYP_VIDEO).unwrap();
    assert_eq!(video.predvolene_trvanie_ns, Some(40_000_000));
    let bloky =
        |r: &citanie::RozborMkv| r.bloky.iter().map(|b| (b.stopa, b.cas_ms, b.od, b.po)).collect::<Vec<_>>();
    assert_eq!(bloky(&po), bloky(&pred), "obsah sa nepohol");
    assert_eq!(oprav_trvanie_snimky(&p), Ok(VysledokOpravy::Netreba));
    // cudzí súbor sa nezmení
    let cudzi: Vec<u8> = {
        let mut d = stary.clone();
        while let Some(i) = d.windows(8).position(|w| w == b"ORCHIDEA") {
            d[i..i + 8].copy_from_slice(b"iny-prog");
        }
        d
    };
    std::fs::write(&p, &cudzi).unwrap();
    assert!(oprav_trvanie_snimky(&p).is_err());
    assert_eq!(std::fs::read(&p).unwrap(), cudzi);
    let _ = std::fs::remove_file(&p);
}
