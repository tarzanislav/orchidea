//! Skúšky čítačky Matroska/WebM na súboroch s presne známym obsahom (vlastný zapisovač v `spolocne`).

mod spolocne;

use orchidea_media::mkv::Mkv;
use orchidea_media::{DruhStopy, FormatKontajnera, Kodek, Kontajner, Limity, Paket, PametovyZdroj, Posun};
use spolocne::*;

fn otvor(d: Vec<u8>) -> Mkv<PametovyZdroj> {
    Mkv::otvor(PametovyZdroj::novy(d), Limity::default()).unwrap()
}

fn vsetky(m: &mut impl Kontajner) -> Vec<Paket> {
    let mut v = Vec::new();
    while let Some(p) = m.dalsi_paket().unwrap() {
        v.push(p);
    }
    v
}

#[test]
fn typicky_subor() {
    let (d, ocak) = typicky(4, true);
    let mut m = otvor(d);
    assert_eq!(m.format(), FormatKontajnera::Matroska);
    assert_eq!(m.trvanie_ns(), Some(4_000_000_000));
    // H110: prvý zhluk na 0 – os od 0
    assert_eq!(m.zaciatok_ns(), None);
    let s = m.stopy();
    assert_eq!(s.len(), 2);
    assert_eq!((s[0].kodek.clone(), s[0].druh, s[0].cislo), (Kodek::H264, DruhStopy::Video, 1));
    let v = s[0].video.unwrap();
    assert_eq!((v.sirka, v.vyska), (320, 240));
    assert_eq!(v.snimkova_frekvencia.unwrap().to_string(), "25");
    assert_eq!(s[1].kodek, Kodek::Flac);
    assert_eq!(s[1].jazyk.as_deref(), Some("slk"));
    assert_eq!(s[1].zvuk.unwrap().frekvencia, 48_000);
    assert_eq!(s[0].jazyk.as_deref(), Some("eng"), "predvolený jazyk podľa RFC 9559");
    let p = vsetky(&mut m);
    assert_eq!(p.len(), ocak.len());
    for (a, (stopa, pts, kluc, data)) in p.iter().zip(&ocak) {
        assert_eq!((a.stopa, a.pts, a.klucovy, &a.data), (*stopa, Some(*pts), *kluc, data));
    }
    assert_eq!(p[0].trvanie, Some(40));
    assert_eq!(p[1].trvanie, Some(20));
    // prvý paket každej stopy po otvorení má príznak prerušenia, ďalšie nie
    assert!(p[0].prerusenie && p[1].prerusenie && !p[2].prerusenie && !p[3].prerusenie);
    // chladné čítanie: celý malý súbor jedným čítaním zo zdroja
    assert_eq!(m.citac().statistika().0, 1);
}

#[test]
fn webm_a_neznama_velkost() {
    // živý tok: segment aj zhluky bez veľkosti
    let mut d = ebml("webm");
    d.extend(neznamy(0x18538067));
    d.extend(info(1_000_000, 0.0));
    d.extend(stopy(&[stopa(
        1,
        2,
        "A_OPUS",
        &[zvuk(48000.0, 2), uint(0x56AA, 6_500_000), uint(0x56BB, 80_000_000)],
    )]));
    for z in 0..3u64 {
        let bloky: Vec<_> = (0..5).map(|k| simple(1, k * 20, true, &[z as u8, k as u8])).collect();
        d.extend(zhluk_neznamy(z * 100, &bloky));
    }
    let mut m = otvor(d);
    assert_eq!(m.format(), FormatKontajnera::WebM);
    let s = &m.stopy()[0];
    assert_eq!((s.oneskorenie_kodeku_ns, s.predbeh_posunu_ns), (6_500_000, 80_000_000));
    let p = vsetky(&mut m);
    assert_eq!(p.len(), 15);
    // RFC 9559: CodecDelay (6,5 ms = 7 tikov po 1 ms) sa odčíta od času každého rámca
    assert_eq!(p.iter().map(|p| p.pts.unwrap()).collect::<Vec<_>>()[..7], [-7, 13, 33, 53, 73, 93, 113]);
    assert_eq!(p[14].data, [2, 4]);
}

#[test]
fn lacing_skupiny_a_odstranena_hlavicka() {
    let ramce: [&[u8]; 3] = [&[1; 300], &[2; 7], &[3; 5]];
    let xiph = prvok(0xA3, &telo_bloku(1, 0, 0x80 | 0x02, &ramce));
    let ebml_l = prvok(0xA3, &telo_bloku(1, 100, 0x80 | 0x06, &ramce));
    let pevny = prvok(0xA3, &telo_bloku(1, 200, 0x80 | 0x04, &[&[9; 4], &[8; 4]]));
    // BlockGroup: trvanie 30 ms, odkaz na iný blok (nie kľúčový), DiscardPadding 2,5 ms → 120 vzoriek pri 48 kHz
    let skupina = prvok(
        0xA0,
        &spoj(&[
            prvok(0xA1, &telo_bloku(2, 300, 0, &[&[0xAB, 0xCD]])),
            uint(0x9B, 30),
            prvok(0xFB, &[0xFF, 0xD8]),
            uint(0x75A2, 2_500_000),
        ]),
    );
    let obsah = spoj(&[
        info(1_000_000, 1000.0),
        stopy(&[
            stopa(1, 2, "A_MPEG/L3", &[uint(0x23E383, 24_000_000), zvuk(48000.0, 2)]),
            stopa(2, 2, "A_AC3", &[zvuk(48000.0, 6), odstranena_hlavicka(&[0x0B, 0x77])]),
        ]),
        zhluk(0, &[xiph, ebml_l, pevny, skupina]),
    ]);
    let mut m = otvor(spoj(&[ebml("matroska"), segment(&obsah)]));
    let p = vsetky(&mut m);
    assert_eq!(p.len(), 9);
    let dlzky: Vec<_> = p.iter().map(|p| p.data.len()).collect();
    assert_eq!(dlzky, [300, 7, 5, 300, 7, 5, 4, 4, 4]);
    // ďalšie rámce lacingu majú čas podľa DefaultDuration (24 ms)
    assert_eq!(
        p.iter().map(|p| p.pts.unwrap()).collect::<Vec<_>>(),
        [0, 24, 48, 100, 124, 148, 200, 224, 300]
    );
    let g = &p[8];
    assert_eq!(g.data, [0x0B, 0x77, 0xAB, 0xCD], "odstránená hlavička sa vráti pred rámec");
    assert!(!g.klucovy);
    assert_eq!((g.trvanie, g.orezat_koniec), (Some(30), 120));
}

#[test]
fn posun_podla_cues_aj_delenim() {
    for s_cues in [true, false] {
        let (d, _) = typicky(30, s_cues);
        let mut m = otvor(d);
        for (ciel, ocakavany) in [
            (0i64, 0i64),
            (1_500_000_000, 1_000_000_000),
            (29_999_000_000, 29_000_000_000),
            (99_000_000_000, 29_000_000_000),
            (-5, 0),
        ] {
            let t = m.posun(ciel, Posun::KlucovyPred).unwrap();
            assert_eq!(t, ocakavany, "cieľ {ciel}, Cues {s_cues}");
            let p = m.dalsi_paket().unwrap().unwrap();
            assert_eq!(p.pts, Some(ocakavany / 1_000_000));
            assert!(p.klucovy && p.prerusenie);
        }
    }
}

#[test]
fn stopy_a_cues_na_konci_cez_seek_head() {
    // Info, potom zhluky, Tracks a Cues až na konci – nájdu sa len cez SeekHead na začiatku segmentu
    let inf = info(1_000_000, 3000.0);
    let zh: Vec<Vec<u8>> = (0..3u64)
        .map(|z| zhluk(z * 1000, &[simple(1, 0, true, &[z as u8; 3]), simple(1, 500, false, &[9])]))
        .collect();
    let trk = stopy(&[stopa(1, 1, "V_VP9", &[video(64, 48)])]);
    let telo_zhlukov: u64 = zh.iter().map(|z| z.len() as u64).sum();
    let mut sh = Vec::new();
    for _ in 0..3 {
        // poloha Tracks a Cues závisí od dĺžky samotného SeekHead – ustáli sa po pár krokoch
        let p_trk = sh.len() as u64 + inf.len() as u64 + telo_zhlukov;
        sh = seek_head(&[(0x1654AE6B, p_trk), (0x1C53BB6B, p_trk + trk.len() as u64)]);
    }
    let za_sh = sh.len() as u64 + inf.len() as u64;
    let mut polohy = vec![za_sh];
    for z in &zh {
        polohy.push(polohy.last().unwrap() + z.len() as u64);
    }
    let c = cues(&[(0, 1, polohy[0]), (1000, 1, polohy[1]), (2000, 1, polohy[2])]);
    let obsah = spoj(&[sh, inf, spoj(&zh), trk, c]);
    let mut m = otvor(spoj(&[ebml("matroska"), segment(&obsah)]));
    assert_eq!(m.stopy()[0].kodek, Kodek::Vp9);
    assert_eq!(m.posun(2_100_000_000, Posun::KlucovyPred).unwrap(), 2_000_000_000);
    assert_eq!(m.dalsi_paket().unwrap().unwrap().data, [2, 2, 2]);
    m.posun(0, Posun::Presny).unwrap();
    assert_eq!(vsetky(&mut m).len(), 6, "Tracks a Cues za zhlukmi sa nečítajú ako pakety");
}

#[test]
fn poskodenie_a_skratenie() {
    let (d, ocak) = typicky(5, true);
    // smeti v strede druhého zhluku: čítanie pokračuje ďalším zhlukom s príznakom prerušenia
    let mut zla = d.clone();
    let i = zla.windows(4).enumerate().filter(|(_, w)| *w == [0x1F, 0x43, 0xB6, 0x75]).nth(1).unwrap().0;
    for b in &mut zla[i + 40..i + 60] {
        *b = 0;
    }
    let mut m = otvor(zla);
    let p = vsetky(&mut m);
    assert!(p.len() < ocak.len() && p.len() >= 4 * 75, "{}", p.len());
    let po = p.iter().position(|p| p.pts == Some(2000)).unwrap();
    assert!(p[po].prerusenie);
    // skrátenie na každom bajte: nikdy pád, nikdy viac paketov
    for n in (0..d.len()).step_by(7) {
        if let Ok(mut m) = Mkv::otvor(PametovyZdroj::novy(d[..n].to_vec()), Limity::default()) {
            let mut k = 0;
            while let Ok(Some(_)) = m.dalsi_paket() {
                k += 1;
            }
            assert!(k <= ocak.len());
        }
    }
}

#[test]
fn obrovsky_prvok_bez_alokacie() {
    // CodecPrivate tvrdí 2^50 B v malom súbore – chyba, nie pokus o alokáciu
    let mut s = vec![0xAE];
    s.extend(velkost(1 << 50));
    s.extend([0x63, 0xA2]);
    let mut obsah = info(1_000_000, 0.0);
    obsah.extend(prvok(0x1654AE6B, &s));
    assert!(
        Mkv::otvor(PametovyZdroj::novy(spoj(&[ebml("matroska"), segment(&obsah)])), Limity::default())
            .is_err()
    );
    assert!(Mkv::otvor(PametovyZdroj::novy(ebml("avi")), Limity::default()).is_err());
}

#[test]
fn otvorenie_podla_obsahu() {
    let (d, _) = typicky(1, true);
    let mut k = orchidea_media::otvor(PametovyZdroj::novy(d), Limity::default()).unwrap();
    assert_eq!(k.stopy().len(), 2);
    assert!(k.dalsi_paket().unwrap().is_some());
}

#[test]
fn lacing_s_neceleym_tikom_a_opus_bez_default_duration() {
    // ako mkvmerge: TimestampScale 20 832 ns, DefaultDuration 23 219 954 ns = 1 114,62 tiku
    let ramce: [&[u8]; 3] = [&[1; 4], &[2; 4], &[3; 4]];
    let opus: [&[u8]; 3] = [&[31 << 3, 1], &[(31 << 3) | 1, 2], &[18 << 3, 3]]; // 20, 40, 10 ms
    let obsah = spoj(&[
        info(20_832, 0.0),
        stopy(&[
            stopa(1, 2, "A_PCM/FLOAT/IEEE", &[uint(0x23E383, 23_219_954), zvuk(44100.0, 1)]),
            stopa(2, 2, "A_OPUS", &[zvuk(48000.0, 2)]),
        ]),
        zhluk(
            0,
            &[prvok(0xA3, &telo_bloku(1, 0, 0x82, &ramce)), prvok(0xA3, &telo_bloku(2, 0, 0x82, &opus))],
        ),
    ]);
    let mut m = otvor(spoj(&[ebml("matroska"), segment(&obsah)]));
    let p = vsetky(&mut m);
    // presné časy 0, 23 219 954 a 46 439 908 ns → k najbližšiemu tiku: 1 115 (1 114,62) a 2 229 (2 229,25)
    assert_eq!(p[..3].iter().map(|p| p.pts.unwrap()).collect::<Vec<_>>(), [0, 1115, 2229]);
    assert_eq!(p[0].trvanie, Some(1115));
    // Opus bez DefaultDuration: trvanie rámcov z TOC (RFC 6716) – 20, 40 a 10 ms
    let ms = |t: i64| (t as i128 * 20_832 + 500_000) / 1_000_000;
    assert_eq!(p[3..].iter().map(|p| ms(p.pts.unwrap())).collect::<Vec<_>>(), [0, 20, 60]);
    assert_eq!(p[3..].iter().map(|p| ms(p.trvanie.unwrap())).collect::<Vec<_>>(), [20, 40, 10]);
}

#[test]
fn kapitoly_predvoleneho_vydania() {
    use spolocne::{ebml, info, prvok, simple, spoj, stopa, stopy, text, uint, zhluk, zvuk};
    let atom = |od: u64, nazov: Option<&str>, skryta: bool, vnutri: &[Vec<u8>]| {
        let mut c = vec![uint(0x73C4, od + 1), uint(0x91, od)];
        if skryta {
            c.push(uint(0x98, 1));
        }
        if let Some(n) = nazov {
            c.push(prvok(0x80, &spoj(&[text(0x85, n), text(0x437C, "slk")])));
        }
        c.extend_from_slice(vnutri);
        prvok(0xB6, &spoj(&c))
    };
    // prvé vydanie bez príznaku, druhé predvolené: 3 kapitoly, jedna skrytá, jedna vnorená, poradie podľa času
    let prve = prvok(0x45B9, &atom(0, Some("Iné vydanie"), false, &[]));
    let druhe = prvok(
        0x45B9,
        &spoj(&[
            uint(0x45DB, 1),
            atom(600_000_000_000, Some("Záver"), false, &[]),
            atom(0, Some("Úvod"), false, &[atom(90_000_000_000, None, false, &[])]),
            atom(300_000_000_000, Some("Skrytá"), true, &[]),
        ]),
    );
    let kapitoly = prvok(0x1043_A770, &spoj(&[prve, druhe]));
    // malý súbor: info, jedna stopa FLAC, kapitoly, jeden zhluk
    let subor = |kapitoly: &[u8]| {
        let stopy = stopy(&[stopa(1, 2, "A_FLAC", &[zvuk(48000.0, 2)])]);
        let zh = zhluk(0, &[simple(1, 0, true, &[1, 2, 3])]);
        let segment = prvok(0x1853_8067, &spoj(&[info(1_000_000, 1000.0), stopy, kapitoly.to_vec(), zh]));
        spoj(&[ebml("matroska"), segment])
    };
    let m = otvor(subor(&kapitoly));
    let k: Vec<(i64, Option<&str>)> = m.kapitoly().iter().map(|k| (k.od_ns, k.nazov.as_deref())).collect();
    assert_eq!(k, [(0, Some("Úvod")), (90_000_000_000, None), (600_000_000_000, Some("Záver"))]);
    // usporiadané vydanie sa ako značky nepoužije; súbor bez kapitol má prázdny zoznam
    let usporiadane =
        prvok(0x1043_A770, &prvok(0x45B9, &spoj(&[uint(0x45DD, 1), atom(0, Some("A"), false, &[])])));
    assert!(otvor(subor(&usporiadane)).kapitoly().is_empty());
    assert!(otvor(subor(&[])).kapitoly().is_empty());
}

/// H110: prvý zhluk s `Timestamp` 10 s (výrez, prekódovanie od polohy) – začiatok osi 10 s; pakety aj stav
/// čítania po otvorení ako bez určenia začiatku (prerušenie, jedno čítanie); posun podľa Cues aj delením v osi
/// od 10 s.
#[test]
fn prvy_zhluk_10_s() {
    for s_cues in [true, false] {
        let (d, ocak) = typicky_od(4, s_cues, 10_000);
        let mut m = otvor(d);
        assert_eq!(m.zaciatok_ns(), Some(10_000_000_000));
        let p = vsetky(&mut m);
        assert_eq!(p.len(), ocak.len());
        for (a, (stopa, pts, kluc, data)) in p.iter().zip(&ocak) {
            assert_eq!((a.stopa, a.pts, a.klucovy, &a.data), (*stopa, Some(*pts), *kluc, data));
        }
        assert!(p[0].prerusenie && p[1].prerusenie && !p[2].prerusenie);
        assert_eq!(m.citac().statistika().0, 1, "začiatok z okna čítača – žiadne čítanie navyše");
        for (ciel_ms, ocak_ms) in [(12_500i64, 12_000i64), (0, 10_000), (10_000, 10_000)] {
            assert_eq!(
                m.posun(ciel_ms * 1_000_000, Posun::KlucovyPred).unwrap(),
                ocak_ms * 1_000_000,
                "{ciel_ms}"
            );
            let v = vsetky(&mut m);
            assert_eq!(v[0].pts, Some(ocak_ms));
        }
    }
}

/// H110: Opus s `CodecDelay` (RFC 9559 §11.2) – od 0 dá prvý rámec −6,5 ms: os od 0 (`None`), nie záporná; zhluk
/// od 10 s → začiatok 10 s − 7 tikov.
#[test]
fn zaciatok_s_codec_delay() {
    for (od, ocak) in [(0u64, None), (10_000, Some(9_993_000_000i64))] {
        let mut d = ebml("webm");
        d.extend(neznamy(0x18538067));
        d.extend(info(1_000_000, 0.0));
        d.extend(stopy(&[stopa(1, 2, "A_OPUS", &[zvuk(48000.0, 2), uint(0x56AA, 6_500_000)])]));
        for z in 0..2u64 {
            let bloky: Vec<_> = (0..5).map(|k| simple(1, k * 20, true, &[z as u8, k as u8])).collect();
            d.extend(zhluk_neznamy(od + z * 100, &bloky));
        }
        let mut m = otvor(d);
        assert_eq!(m.zaciatok_ns(), ocak);
        assert_eq!(vsetky(&mut m).len(), 10);
    }
}

/// Veľký súbor (≈ 20,8 MB, 40 zhlukov po 1 s od 10 s, obraz 25 × 20 kB a zvuk 25 × 800 B v zhluku) ako
/// z bežného zapisovača: `SeekHead`, `Info`, `Tracks`, zhluky a `Cues` až na konci (nájdu sa cez `SeekHead`).
fn velky_s_cues_na_konci() -> Vec<u8> {
    let inf = info(1_000_000, 40_000.0);
    let trk = stopy(&[stopa(1, 1, "V_VP9", &[video(64, 48)]), stopa(2, 2, "A_OPUS", &[zvuk(48000.0, 2)])]);
    let zh: Vec<Vec<u8>> = (0..40u64)
        .map(|z| {
            let mut b = Vec::new();
            for k in 0..25u8 {
                let rel = i16::from(k) * 40;
                b.push(simple(1, rel, k == 0, &vec![z as u8; 20_000]));
                b.push(simple(2, rel, true, &[k; 800]));
            }
            zhluk(10_000 + z * 1000, &b)
        })
        .collect();
    let telo_zhlukov: u64 = zh.iter().map(|z| z.len() as u64).sum();
    let mut sh = Vec::new();
    for _ in 0..3 {
        // poloha Cues závisí od dĺžky samotného SeekHead – ustáli sa po pár krokoch
        sh = seek_head(&[(0x1C53BB6B, (sh.len() + inf.len() + trk.len()) as u64 + telo_zhlukov)]);
    }
    let mut poloha = (sh.len() + inf.len() + trk.len()) as u64;
    let mut body = Vec::new();
    for (z, x) in zh.iter().enumerate() {
        body.push((10_000 + z as u64 * 1000, 1, poloha));
        poloha += x.len() as u64;
    }
    let obsah = spoj(&[sh, inf, trk, spoj(&zh), cues(&body)]);
    spoj(&[ebml("matroska"), segment(&obsah)])
}

/// **H114 (H112 nález 3):** `Cues` na konci presunú okno čítača na koniec – určenie začiatku osi (H110) čítalo
/// potom celú dávku 4 MiB od prvého zhluku; pri pokračovaní od polohy (posun hneď po otvorení) zbytočne: 4 čítania
/// 12,6 MB namiesto 3 čítaní 8,4 MB pred H110. Teraz malá dávka (64 KiB) – navyše najviac 64 KiB; začiatok osi
/// ostáva (10 s), pri prehrávaní od začiatku sa nič neprečíta dvakrát.
#[test]
fn h114_zaciatok_bez_davky_navyse_pri_cues_na_konci() {
    let d = velky_s_cues_na_konci();
    let dlzka = d.len() as u64;
    assert!(dlzka > 20_000_000, "{dlzka}");
    let davka = 4u64 << 20;
    // pokračovanie od 35 s (25 s filmu)
    let mut m = otvor(d.clone());
    assert_eq!(m.zaciatok_ns(), Some(10_000_000_000));
    assert_eq!(m.posun(35_000_000_000, Posun::KlucovyPred).unwrap(), 35_000_000_000);
    let p = m.dalsi_paket().unwrap().unwrap();
    assert_eq!((p.pts, p.klucovy, p.data[0]), (Some(35_000), true, 25));
    let (citani, bajtov) = m.citac().statistika();
    // začiatok súboru s hlavičkami (4 MiB), Cues na konci (zvyšok súboru), prvý zhluk (64 KiB), poloha 35 s
    // (4 MiB) – zmerané 8 454 795 B; pred opravou rovnaké 4 čítania, ale 12 583 563 B
    assert_eq!(citani, 4, "{bajtov} B");
    assert!(bajtov <= 2 * davka + (64 << 10) + (16 << 10), "{bajtov} B (pred opravou 12,6 MB)");
    // prehrávanie od začiatku: všetky pakety, prvý zhluk sa neprečíta dvakrát (okno 64 KiB sa predĺži)
    let mut m = otvor(d);
    let v = vsetky(&mut m);
    assert_eq!(v.len(), 40 * 50);
    assert_eq!(
        (v[0].pts, v[1].pts, v[0].prerusenie, v[1].prerusenie),
        (Some(10_000), Some(10_000), true, true)
    );
    let (_, bajtov) = m.citac().statistika();
    assert!(bajtov <= dlzka + davka + (16 << 10), "{bajtov} B zo {dlzka} B");
}

/// **H148 (bod 9 skúšky 8. 12.):** kľúčové snímky len v strede párnych zhlukov (0,48 s, 2,48 s, …; zhluk = 1 s,
/// 25 snímok). S Cues (body na kľúčových snímkach, `CueClusterPosition` = zhluk s kľúčom) aj bez nich (delenie podľa
/// polohy + zhluk späť, kým nemá kľúč pred cieľom) musí posun začať tak, aby prvý kľúčový paket obrazu bol **pred
/// cieľom** – presný posun potom snímky po cieľ dekóduje a nezobrazí, prvá zobrazená snímka je cieľ (nie kľúč o 1–2 s
/// za cieľom).
#[test]
fn h148_posun_ku_klucu_pred_cielom_cues_aj_bez() {
    let avcc = vec![1u8, 0x64, 0, 0x28, 0xFF, 0xE1, 0, 4, 0x67, 0x64, 0, 0x28, 1, 0, 3, 0x68, 0xEE, 0x3C];
    let hlavicka = spoj(&[
        info(1_000_000, 10_000.0),
        stopy(&[stopa(
            1,
            1,
            "V_MPEG4/ISO/AVC",
            &[uint(0x23E383, 40_000_000), prvok(0x63A2, &avcc), video(320, 240)],
        )]),
    ]);
    let kluc = |z: u64, k: i64| z.is_multiple_of(2) && k == 12;
    for s_cues in [true, false] {
        let mut zhluky = Vec::new();
        let mut polohy = Vec::new();
        let mut poloha = hlavicka.len() as u64;
        for z in 0..10u64 {
            let bloky: Vec<Vec<u8>> = (0..25i64)
                .map(|k| simple(1, (k * 40) as i16, kluc(z, k), &[(z * 25 + k as u64) as u8; 12]))
                .collect();
            let zh = zhluk(z * 1000, &bloky);
            polohy.push(poloha);
            poloha += zh.len() as u64;
            zhluky.push(zh);
        }
        let mut obsah = spoj(&[hlavicka.clone(), spoj(&zhluky)]);
        if s_cues {
            let body: Vec<_> = (0..10u64)
                .filter(|z| z.is_multiple_of(2))
                .map(|z| (z * 1000 + 480, 1, polohy[z as usize]))
                .collect();
            obsah.extend(cues(&body));
        }
        let mut m = otvor(spoj(&[ebml("matroska"), segment(&obsah)]));
        // (cieľ ms, kľúč pred cieľom ms, začiatok čítania – zhluk ms)
        for (ciel, kluc_ms, zhluk_ms) in [
            (3300i64, 2480i64, 2000i64),
            (2300, 480, 0),
            (9990, 8480, 8000),
            (480, 480, 0),
            (5000, 4480, 4000),
        ] {
            let t = m.posun(ciel * 1_000_000, Posun::Presny).unwrap();
            let p = vsetky(&mut m);
            assert_eq!(p[0].pts, Some(zhluk_ms), "Cues {s_cues}, cieľ {ciel}: čítanie od zhluku");
            assert!(p[0].prerusenie);
            let prvy_kluc = p.iter().find(|p| p.klucovy).and_then(|p| p.pts);
            assert_eq!(prvy_kluc, Some(kluc_ms), "Cues {s_cues}, cieľ {ciel}");
            assert!(kluc_ms <= ciel && ciel - kluc_ms < 2000, "Cues {s_cues}, cieľ {ciel}");
            // vrátený čas: bod Cues (kľúč), bez Cues začiatok zhluku – nikdy nie za kľúčom
            assert!(t <= kluc_ms * 1_000_000, "Cues {s_cues}, cieľ {ciel}: {t}");
        }
    }
}

/// **H195 (pretáčanie, vlákno A 10. 12.: „cieľ na kľúčovú snímku z indexu, do 1 s“):** kľúčové snímky ako v H148
/// (0,48 s, 2,48 s, … – každé 2 s, zhluk = 1 s). S Cues `Posun::KlucBlizko` vyberie bod najbližší cieľu do 1 s (pred
/// ním aj za ním; rovnaká vzdialenosť – pred), čítanie od zhluku s ním a vráti čas kľúča; kľúč ďalej ako 1 s → ako
/// `Presny`. Bez Cues vždy ako `Presny`.
#[test]
fn h195_posun_na_blizky_kluc_cues() {
    use orchidea_media::kontajner::je_blizky_kluc;
    let avcc = vec![1u8, 0x64, 0, 0x28, 0xFF, 0xE1, 0, 4, 0x67, 0x64, 0, 0x28, 1, 0, 3, 0x68, 0xEE, 0x3C];
    let hlavicka = spoj(&[
        info(1_000_000, 10_000.0),
        stopy(&[stopa(
            1,
            1,
            "V_MPEG4/ISO/AVC",
            &[uint(0x23E383, 40_000_000), prvok(0x63A2, &avcc), video(320, 240)],
        )]),
    ]);
    let kluc = |z: u64, k: i64| z.is_multiple_of(2) && k == 12;
    let zhluky: Vec<Vec<u8>> = (0..10u64)
        .map(|z| {
            let bloky: Vec<Vec<u8>> = (0..25i64)
                .map(|k| simple(1, (k * 40) as i16, kluc(z, k), &[(z * 25 + k as u64) as u8; 12]))
                .collect();
            zhluk(z * 1000, &bloky)
        })
        .collect();
    for s_cues in [true, false] {
        // Cues pred zhlukmi (čítačka ich prečíta s hlavičkou); polohy zhlukov závisia od dĺžky Cues – ustáli sa
        let mut c = Vec::new();
        for _ in 0..3 {
            if !s_cues {
                break;
            }
            let mut poloha = (hlavicka.len() + c.len()) as u64;
            let mut body = Vec::new();
            for (z, zh) in zhluky.iter().enumerate() {
                if z % 2 == 0 {
                    body.push((z as u64 * 1000 + 480, 1, poloha));
                }
                poloha += zh.len() as u64;
            }
            c = cues(&body);
        }
        let obsah = spoj(&[hlavicka.clone(), c, spoj(&zhluky)]);
        let mut m = otvor(spoj(&[ebml("matroska"), segment(&obsah)]));
        // (cieľ ms, kľúč ms, zhluk ms) – s Cues
        for (ciel, kluc_ms, zhluk_ms) in [
            (2300i64, 2480i64, 2000i64),
            (3300, 2480, 2000),
            (3600, 4480, 4000),
            (3480, 2480, 2000),
            (1500, 2480, 2000),
            (1480, 480, 0),
            (480, 480, 0),
        ] {
            let t = m.posun(ciel * 1_000_000, Posun::KlucBlizko).unwrap();
            let p = vsetky(&mut m);
            if s_cues {
                assert_eq!(t, kluc_ms * 1_000_000, "cieľ {ciel}");
                assert!(je_blizky_kluc(ciel * 1_000_000, t), "cieľ {ciel}");
                assert_eq!(p[0].pts, Some(zhluk_ms), "cieľ {ciel}: čítanie od zhluku s kľúčom");
                let prvy_kluc = p.iter().find(|p| p.klucovy).and_then(|p| p.pts);
                assert_eq!(prvy_kluc, Some(kluc_ms), "cieľ {ciel}");
            } else {
                let presny = m.posun(ciel * 1_000_000, Posun::Presny).unwrap();
                assert_eq!(t, presny, "bez Cues, cieľ {ciel}");
            }
        }
        if s_cues {
            // najbližší kľúč 8,48 s je od 9,99 s ďalej ako 1 s – presný posun (kľúč pred cieľom, čas nie je blízky)
            let t = m.posun(9_990_000_000, Posun::KlucBlizko).unwrap();
            assert_eq!(t, 8_480_000_000);
            assert!(!je_blizky_kluc(9_990_000_000, t));
        }
    }
}

/// **H152 (nález H150 D2):** Matroska bez Cues – posun s krokmi späť ku kľúču číta len hlavičky blokov malou dávkou
/// a pri kroku späť nedelí celý súbor znova. 300 zhlukov × 1 s (25 snímok po 4 kB, ≈ 30 MB), cieľ 251,5 s.
/// Po H148 (skúška H150): kľúč každý zhluk 24 čítaní / 5,7 MB, GOP 4 s **100 / 35,4 MB**, každých 16 zhlukov
/// 274 / 108,7 MB, len v zhluku 0 **375 / 156,6 MB**. H152 (zmerané): 24 / 1,6 MB, 33 / 2,1 MB, 77 / 5,0 MB,
/// 92 / 6,0 MB.
#[test]
fn h152_bez_cues_posun_cita_malo() {
    let avcc = vec![1u8, 0x64, 0, 0x28, 0xFF, 0xE1, 0, 4, 0x67, 0x64, 0, 0x28, 1, 0, 3, 0x68, 0xEE, 0x3C];
    let hlavicka = spoj(&[
        info(1_000_000, 300_000.0),
        stopy(&[stopa(
            1,
            1,
            "V_MPEG4/ISO/AVC",
            &[uint(0x23E383, 40_000_000), prvok(0x63A2, &avcc), video(320, 240)],
        )]),
    ]);
    // (kľúč každých n zhlukov, najviac čítaní, najviac bajtov, začiatok čítania ms)
    for (kazdy, najviac_citani, najviac_bajtov, od_ms) in [
        (1u64, 40u64, 3_000_000u64, 251_000i64),
        (4, 45, 3_500_000, 248_000),
        (16, 85, 6_000_000, 240_000),
        // kľúč pred cieľom do 16 zhlukov nie je – od zhluku s cieľom (brána počká na kľúč)
        (100_000, 100, 7_000_000, 251_000),
    ] {
        let zhluky: Vec<Vec<u8>> = (0..300u64)
            .map(|z| {
                let bloky: Vec<Vec<u8>> = (0..25i64)
                    .map(|k| {
                        simple(1, (k * 40) as i16, k == 0 && z.is_multiple_of(kazdy), &vec![z as u8; 4000])
                    })
                    .collect();
                zhluk(z * 1000, &bloky)
            })
            .collect();
        let obsah = spoj(&[hlavicka.clone(), spoj(&zhluky)]);
        let mut m = otvor(spoj(&[ebml("matroska"), segment(&obsah)]));
        let (c0, b0) = m.citac().statistika();
        let t = m.posun(251_500_000_000, Posun::Presny).unwrap();
        let (c1, b1) = m.citac().statistika();
        let p = m.dalsi_paket().unwrap().unwrap();
        println!(
            "H152 MKV bez Cues, kľúč každých {kazdy}: posun {} ms, čítaní {}, bajtov {}",
            t / 1_000_000,
            c1 - c0,
            b1 - b0
        );
        assert_eq!((t / 1_000_000, p.pts), (od_ms, Some(od_ms)), "kľúč každých {kazdy}");
        assert!(c1 - c0 <= najviac_citani, "kľúč každých {kazdy}: čítaní {}", c1 - c0);
        assert!(b1 - b0 <= najviac_bajtov, "kľúč každých {kazdy}: bajtov {}", b1 - b0);
    }
}

/// **H152 (nález H150 D2):** `BlockGroup` – kľúčový je blok bez `ReferenceBlock` (z hlavičiek prvkov skupiny, telo
/// bloku sa nečíta); bez Cues, kľúč len v zhluku 8, cieľ 12,5 s → čítanie od zhluku 8.
#[test]
fn h152_bez_cues_block_group_kluc_z_hlaviciek() {
    let hlavicka = spoj(&[
        info(1_000_000, 20_000.0),
        stopy(&[stopa(1, 1, "V_MPEG4/ISO/AVC", &[uint(0x23E383, 40_000_000), video(320, 240)])]),
    ]);
    let zhluky: Vec<Vec<u8>> = (0..20u64)
        .map(|z| {
            let bloky: Vec<Vec<u8>> = (0..25i64)
                .map(|k| {
                    let blok = prvok(0xA1, &telo_bloku(1, (k * 40) as i16, 0, &[&[z as u8; 3000]]));
                    if z == 8 && k == 0 {
                        prvok(0xA0, &blok)
                    } else {
                        prvok(0xA0, &spoj(&[blok, uint(0xFB, 40)]))
                    }
                })
                .collect();
            zhluk(z * 1000, &bloky)
        })
        .collect();
    let obsah = spoj(&[hlavicka, spoj(&zhluky)]);
    let mut m = otvor(spoj(&[ebml("matroska"), segment(&obsah)]));
    let t = m.posun(12_500_000_000, Posun::Presny).unwrap();
    let p = vsetky(&mut m);
    assert_eq!((t, p[0].pts, p[0].klucovy), (8_000_000_000, Some(8000), true));
}

/// **H199 (kontrola H197 d3):** príznaky stopy `FlagForced` (0x55AA) a `FlagHearingImpaired` (0x55AB) – RFC 9559,
/// TrackEntry; bez príznakov obe `false`.
#[test]
fn h199_priznaky_vynutene_a_pre_nepocujucich() {
    let hlavicka = spoj(&[
        info(1_000_000, 1000.0),
        stopy(&[
            stopa(1, 0x11, "S_TEXT/UTF8", &[text(0x22B59C, "cze"), uint(0x55AA, 1)]),
            stopa(2, 0x11, "S_TEXT/UTF8", &[text(0x22B59C, "cze"), uint(0x55AB, 1)]),
            stopa(3, 0x11, "S_TEXT/UTF8", &[text(0x22B59C, "cze"), uint(0x55AA, 0)]),
        ]),
    ]);
    let mut obsah = hlavicka;
    obsah.extend(zhluk(0, &[simple(1, 0, true, b"Text")]));
    let m = otvor(spoj(&[ebml("matroska"), segment(&obsah)]));
    let s = m.stopy();
    assert_eq!(s.len(), 3);
    assert!(s.iter().all(|s| s.druh == DruhStopy::Titulky));
    assert_eq!((s[0].vynutena, s[0].pre_nepocujucich), (true, false));
    assert_eq!((s[1].vynutena, s[1].pre_nepocujucich), (false, true));
    assert_eq!((s[2].vynutena, s[2].pre_nepocujucich), (false, false));
}

/// mkvmerge ukladá obrázkové titulky zbalené zlib; rozsah hovorí, či sa to týka rámcov, konfigurácie, alebo oboch.
#[test]
fn ramce_zbalene_zlib() {
    let zlib = |d: &[u8]| orchidea_formaty::deflate::zlib_zbal(d, 6);
    let zbalene = |rozsah: Option<u64>| {
        let mut v = vec![uint(0x5031, 0), uint(0x5033, 0), prvok(0x5034, &uint(0x4254, 0))];
        v.extend(rozsah.map(|r| uint(0x5032, r)));
        prvok(0x6D80, &prvok(0x6240, &spoj(&v)))
    };
    let (idx, titulok) = (b"size: 720x576\n".repeat(20), vec![7u8; 900]);
    for (rozsah, privat) in [(None, idx.clone()), (Some(1), idx.clone()), (Some(3), zlib(&idx))] {
        let obsah = spoj(&[
            info(1_000_000, 1000.0),
            stopy(&[
                stopa(1, 2, "A_MPEG/L3", &[zvuk(48000.0, 2)]),
                stopa(2, 0x11, "S_VOBSUB", &[prvok(0x63A2, &privat), zbalene(rozsah)]),
            ]),
            zhluk(
                0,
                &[
                    prvok(0xA3, &telo_bloku(2, 0, 0x80, &[&zlib(&titulok)])),
                    prvok(0xA3, &telo_bloku(2, 10, 0x80, &[&titulok])), // nie je zlib
                    prvok(0xA3, &telo_bloku(1, 20, 0x80, &[&titulok])),
                    prvok(0xA3, &telo_bloku(2, 30, 0x80, &[&zlib(&titulok)])),
                ],
            ),
        ]);
        let mut m = otvor(spoj(&[ebml("matroska"), segment(&obsah)]));
        let s = &m.stopy()[1];
        assert_eq!((&s.kodek, &s.konfiguracia), (&Kodek::VobSub, &idx));
        let p: Vec<_> =
            vsetky(&mut m).into_iter().map(|p| (p.stopa, p.pts, p.data == titulok, p.prerusenie)).collect();
        let ma = [(1, Some(0), true, true), (0, Some(20), true, true), (1, Some(30), true, true)];
        assert_eq!(p, ma, "poškodený rámec chýba a ďalší má príznak prerušenia");
    }
}
