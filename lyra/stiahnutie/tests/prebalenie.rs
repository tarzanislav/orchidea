//! Skúšky prebalenia MPEG-TS → MKV na syntetickom prúde (PAT, PMT s videom H.264, dvoma stopami AAC
//! s jazykmi, titulkami DVB a teletextom); výsledok overuje vlastná čítačka EBML.

mod spolocne;

use lyra_stiahnutie::citanie::{self, RozborMkv};
use lyra_stiahnutie::id;
use lyra_stiahnutie::{StavStopy, Suhrn, VolbyPrebalenia, prebal};
use spolocne::{Nastavenie, Zvuk};
use std::io::Cursor;

fn volby() -> VolbyPrebalenia {
    VolbyPrebalenia { zrno_uid: Some(465), ..VolbyPrebalenia::default() }
}

fn prebal_prud(n: &Nastavenie, v: VolbyPrebalenia) -> (Vec<u8>, RozborMkv, Suhrn) {
    let ts = spolocne::prud(n);
    let (w, suhrn) = prebal(&ts, Cursor::new(Vec::new()), v).expect("prebalenie");
    let d = w.into_inner();
    let r = citanie::rozober(&d).expect("rozbor MKV");
    (d, r, suhrn)
}

/// Časy blokov každej stopy rastú a kľúčové snímky videa sú každú sekundu.
fn over_casy(r: &RozborMkv) {
    for s in &r.stopy {
        let casy: Vec<i64> = r.bloky_stopy(s.cislo).map(|b| b.cas_ms).collect();
        assert!(!casy.is_empty() || s.typ == id::TYP_TITULKY, "stopa {} bez blokov", s.cislo);
        assert!(casy.windows(2).all(|w| w[1] > w[0]), "stopa {}: časy nerastú {casy:?}", s.cislo);
        assert!(casy.iter().all(|&c| c >= 0));
    }
}

#[test]
fn prebalenie_stopy_kodeky_jazyky() {
    let (d, r, suhrn) = prebal_prud(&Nastavenie::default(), volby());
    assert_eq!(r.doc_type, "matroska");
    assert_eq!((r.doc_type_verzia, r.doc_type_verzia_citania), (4, 2));
    assert_eq!(r.mierka_ns, 1_000_000);
    assert_eq!(r.muxing_app.as_deref(), Some("ORCHIDEA"));
    assert!(r.uplny && r.segment_uzavrety);

    // zoznam stôp: teletext preskočený, nič nepadlo
    assert_eq!(suhrn.stopy.len(), 5);
    let tt = suhrn.stopy.iter().find(|s| s.pid == 0x104).unwrap();
    assert!(matches!(&tt.stav, StavStopy::Preskocena(d) if d.contains("teletext")), "{tt:?}");
    let cisla: Vec<_> = suhrn.stopy.iter().map(|s| s.stav.clone()).collect();
    assert_eq!(cisla[0], StavStopy::Zapisana { cislo: 1 });
    assert_eq!(cisla[3], StavStopy::Zapisana { cislo: 4 });

    assert_eq!(r.stopy.len(), 4);
    let kodeky: Vec<&str> = r.stopy.iter().map(|s| s.kodek.as_str()).collect();
    assert_eq!(kodeky, ["V_MPEG4/ISO/AVC", "A_AAC", "A_AAC", "S_DVBSUB"]);
    let typy: Vec<u64> = r.stopy.iter().map(|s| s.typ).collect();
    assert_eq!(typy, [1, 2, 2, 17]);
    let jazyky: Vec<(Option<&str>, Option<&str>)> =
        r.stopy.iter().map(|s| (s.jazyk.as_deref(), s.jazyk_bcp47.as_deref())).collect();
    assert_eq!(
        jazyky,
        [
            (Some("und"), Some("und")),
            (Some("slo"), Some("sk")),
            (Some("eng"), Some("en")),
            (Some("cze"), Some("cs"))
        ]
    );
    // FlagDefault bez preferencií: video a prvá stopa zvuku; titulky nie
    let predvolene: Vec<bool> = r.stopy.iter().map(|s| s.predvolena).collect();
    assert_eq!(predvolene, [true, true, false, false]);
    assert!(r.stopy.iter().all(|s| !s.lacing && !s.vynutena));

    // CodecPrivate
    let avc = &r.stopy[0].privatne;
    assert_eq!(&avc[..5], &[1, 66, 0xC0, 30, 0xFF]);
    let p = orchidea_media::sps::z_konfiguracie(&orchidea_media::Kodek::H264, avc).expect("SPS z avcC");
    assert_eq!((p.sirka, p.vyska), (320, 240));
    assert_eq!((r.stopy[0].sirka, r.stopy[0].vyska), (Some(320), Some(240)));
    assert_eq!(r.stopy[1].privatne, [0x11, 0x90]);
    assert_eq!(r.stopy[1].frekvencia, Some(48000.0));
    assert_eq!(r.stopy[1].kanalov, Some(2));
    assert_eq!(r.stopy[3].privatne, [0, 1, 0, 2, 0x10]);

    over_casy(&r);
    let video: Vec<_> = r.bloky_stopy(1).collect();
    assert_eq!(video.len(), 100);
    assert_eq!(video[0].cas_ms, 0);
    assert!(video[0].klucovy);
    assert_eq!(video.last().unwrap().cas_ms, 3960);
    assert_eq!(video.iter().filter(|b| b.klucovy).count(), 4);
    // dĺžky NAL namiesto počiatočných kódov, bez AUD
    for b in &video {
        let data = b.data(&d);
        let mut i = 0;
        while i < data.len() {
            let n = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
            assert_ne!(data[i + 4] & 0x1F, 9, "AUD v bloku");
            i += 4 + n;
        }
        assert_eq!(i, data.len());
    }
    // zvuk: rámce bez hlavičky ADTS, 2 × 1024 vzoriek na PES → 94 rámcov za 4 s
    let zvuk: Vec<_> = r.bloky_stopy(2).collect();
    assert_eq!(zvuk.len(), 188);
    assert_eq!(zvuk[0].cas_ms, 0);
    assert_eq!(zvuk[0].po - zvuk[0].od, 90);
    assert!(zvuk.iter().all(|b| b.data(&d)[0] != 0xFF));
    assert_eq!(r.bloky_stopy(3).count(), 188);
    // titulky: BlockGroup s trvaním z page_time_out, len segmenty
    let titulky: Vec<_> = r.bloky_stopy(4).collect();
    assert_eq!(titulky.len(), 4);
    assert!(titulky.iter().all(|b| b.skupina && b.trvanie == Some(5000)));
    assert_eq!(titulky[0].cas_ms, 500);
    assert_eq!(titulky[0].data(&d), &spolocne::pes_dvb(1, 5)[2..16]);

    // koniec posledného rámca zvuku: 94 PES × 3840 tikov = 4,0107 s (video končí 3,96 + 0,04 s)
    assert_eq!(r.trvanie, Some(4010.0));
    assert_eq!(suhrn.trvanie_ms, 4010);
}

#[test]
fn cues_ukazuju_na_klucove_snimky() {
    let (_, r, _) = prebal_prud(&Nastavenie::default(), volby());
    assert_eq!(r.cues.len(), 4);
    for (k, c) in r.cues.iter().enumerate() {
        assert_eq!(c.stopa, 1);
        assert_eq!(c.cas_ms, k as u64 * 1000);
        let b = r.blok_cue(c).expect("blok na polohe bodu posunu");
        assert_eq!(b.stopa, 1);
        assert!(b.klucovy);
        assert_eq!(b.cas_ms, c.cas_ms as i64);
        assert!(r.klastre.contains(&c.klaster));
    }
}

#[test]
fn seek_head_ukazuje_na_prvky() {
    let (d, r, _) = prebal_prud(&Nastavenie::default(), volby());
    for idp in [id::INFO, id::TRACKS, id::CUES] {
        let p = r.poloha_seek(idp).expect("odkaz v SeekHead") as usize;
        let h = lyra_stiahnutie::ebml::citaj_hlavicku(&d[p..], p as u64).unwrap();
        assert_eq!(h.id, idp);
    }
}

#[test]
fn preferovany_jazyk_urci_predvolenu_stopu() {
    let n = Nastavenie::default();
    let jazyky = |r: &RozborMkv| -> Vec<String> {
        r.stopy.iter().map(|s| s.jazyk.clone().unwrap_or_default()).collect()
    };
    // H471 (pravidlá UNIVERSUM): preferovaný jazyk ide prvý a je predvolený; zvuk v preferovanom jazyku (dabing) →
    // úplné titulky nie sú predvolené
    let v = VolbyPrebalenia { preferovane_jazyky: vec!["en".into()], ..volby() };
    let (_, r, _) = prebal_prud(&n, v);
    assert_eq!(jazyky(&r), ["und", "eng", "slo", "cze"]);
    let p: Vec<bool> = r.stopy.iter().map(|s| s.predvolena).collect();
    assert_eq!(p, [true, true, false, false]);
    // „cze“ zvuk nemá → druhá voľba „slo“ = „slk“ je dabing, titulky nepredvolené
    let v = VolbyPrebalenia { preferovane_jazyky: vec!["cze".into(), "slo".into()], ..volby() };
    let (_, r, _) = prebal_prud(&n, v);
    assert_eq!(jazyky(&r), ["und", "slo", "eng", "cze"]);
    let p: Vec<bool> = r.stopy.iter().map(|s| s.predvolena).collect();
    assert_eq!(p, [true, true, false, false]);
    // cudzí zvuk (len „cze“ preferovaná) → predvolené úplné české titulky; bez voľby predvolene_titulky nie
    let v = VolbyPrebalenia { preferovane_jazyky: vec!["ces".into()], ..volby() };
    let (_, r, _) = prebal_prud(&n, v.clone());
    let p: Vec<bool> = r.stopy.iter().map(|s| s.predvolena).collect();
    assert_eq!(p, [true, true, false, true]);
    let (_, r, _) = prebal_prud(&n, VolbyPrebalenia { predvolene_titulky: false, ..v });
    assert!(!r.stopy[3].predvolena);
    // zvuk pre nevidiacich ide za bežný zvuk a nepredvolí sa, kým je iná stopa
    let mut n2 = Nastavenie::default();
    n2.zvuky[0].typ_zvuku = 3;
    let (_, r, _) = prebal_prud(&n2, volby());
    assert_eq!(jazyky(&r), ["und", "eng", "slo", "cze"]);
    assert!(r.stopy[2].pre_nevidiacich && !r.stopy[2].predvolena);
    assert!(r.stopy[1].predvolena);
    assert_eq!(r.stopy[2].meno.as_deref(), Some("Slovenčina – AAC 2.0 – pre nevidiacich"));
}

#[test]
fn orezanie_zaciatku_a_konca() {
    let v = VolbyPrebalenia { zaciatok_s: Some(1.5), koniec_s: Some(3.0), ..volby() };
    let (_, r, suhrn) = prebal_prud(&Nastavenie::default(), v);
    // začiatok na kľúčovej snímke pred 1,5 s (1,0 s), koniec pred 3,0 s
    assert_eq!(suhrn.zaciatok_pts, Some(900_000 + 90_000));
    over_casy(&r);
    let video: Vec<_> = r.bloky_stopy(1).collect();
    assert!(video[0].klucovy && video[0].cas_ms == 0);
    assert_eq!(video.len(), 50);
    assert_eq!(video.last().unwrap().cas_ms, 1960);
    for b in &r.bloky {
        assert!((0..2000).contains(&b.cas_ms), "{b:?}");
    }
    assert_eq!(r.bloky_stopy(4).count(), 2);
    assert_eq!(r.cues.len(), 2);
    assert!(suhrn.zahodenych > 0);
}

#[test]
fn pretecenie_pts_33_bitov() {
    // začiatok 2 s pred pretečením 2^33 tikov (≈ 26,5 h)
    let n = Nastavenie { zaciatok_pts: (1 << 33) - 2 * 90_000, ..Nastavenie::default() };
    let (_, r, suhrn) = prebal_prud(&n, volby());
    over_casy(&r);
    let video: Vec<_> = r.bloky_stopy(1).collect();
    assert_eq!(video.len(), 100);
    assert_eq!(video.last().unwrap().cas_ms, 3960);
    assert_eq!(r.bloky_stopy(2).count(), 188);
    assert_eq!(r.trvanie, Some(4010.0));
    assert_eq!(suhrn.zaciatok_pts, Some((1 << 33) - 2 * 90_000));
}

#[test]
fn po_kuskoch_rovnako_ako_naraz() {
    let n = Nastavenie::default();
    let ts = spolocne::prud(&n);
    let (naraz, _) = prebal(&ts, Cursor::new(Vec::new()), volby()).unwrap();
    let mut p = lyra_stiahnutie::Prebalovac::novy(Cursor::new(Vec::new()), volby());
    for kus in ts.chunks(1000) {
        p.pridaj(kus).unwrap();
    }
    let (po_kuskoch, _) = p.dokonci().unwrap();
    assert_eq!(naraz.into_inner(), po_kuskoch.into_inner());
}

#[test]
fn len_zvuk_bez_videa() {
    let n = Nastavenie {
        video: false,
        titulky: None,
        teletext: None,
        zvuky: vec![Zvuk { pid: 0x101, jazyk: "slo", typ_zvuku: 0 }],
        ..Nastavenie::default()
    };
    let (_, r, _) = prebal_prud(&n, volby());
    assert_eq!(r.stopy.len(), 1);
    assert!(r.stopy[0].predvolena);
    over_casy(&r);
    assert_eq!(r.bloky.len(), 188);
    assert!(!r.cues.is_empty());
    for c in &r.cues {
        assert_eq!(r.blok_cue(c).unwrap().cas_ms, c.cas_ms as i64);
    }
}

#[test]
fn neplatny_vstup_je_chyba_nie_pad() {
    let e = prebal(&[0u8; 5000], Cursor::new(Vec::new()), volby());
    assert!(e.is_err());
    let e = prebal(&[], Cursor::new(Vec::new()), volby());
    assert!(e.is_err());
}

/// Nezávislý rozhodca: ffprobe (ak je v systéme) prečíta stopy, kodeky a jazyky. Spustenie:
/// `cargo test -p lyra-stiahnutie -- --ignored`.
#[test]
#[ignore]
fn rozhodca_ffprobe() {
    let v = VolbyPrebalenia { preferovane_jazyky: vec!["eng".into()], ..volby() };
    let (d, _, _) = prebal_prud(&Nastavenie::default(), v);
    let cesta = std::env::temp_dir().join(format!("lyra-stiahnutie-{}.mkv", std::process::id()));
    std::fs::write(&cesta, &d).unwrap();
    let vystup = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name,codec_type,width,height,sample_rate,channels",
        ])
        .args(["-show_entries", "stream_tags=language:stream_disposition=default:format=duration"])
        .args(["-of", "compact=p=0:nk=0"])
        .arg(&cesta)
        .output();
    let _ = std::fs::remove_file(&cesta);
    let Ok(vystup) = vystup else {
        eprintln!("ffprobe nie je k dispozícii – rozhodca preskočený");
        return;
    };
    let text = String::from_utf8_lossy(&vystup.stdout);
    eprintln!("{text}");
    let riadky: Vec<&str> = text.lines().filter(|r| r.contains("codec_name")).collect();
    assert_eq!(riadky.len(), 4, "{text}");
    assert!(riadky[0].contains("codec_name=h264") && riadky[0].contains("width=320"));
    // H471: preferovaný jazyk (eng) ide prvý a je predvolený
    assert!(riadky[1].contains("codec_name=aac") && riadky[1].contains("language=eng"));
    assert!(riadky[1].contains("disposition:default=1"));
    assert!(riadky[2].contains("codec_name=aac") && riadky[2].contains("language=slo"));
    assert!(riadky[2].contains("disposition:default=0"));
    assert!(riadky[3].contains("codec_name=dvb_subtitle") && riadky[3].contains("language=cze"));
    assert!(text.contains("duration=4.01"), "{text}");
}
