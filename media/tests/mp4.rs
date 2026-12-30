//! Skúšky čítačky MP4/MOV na súboroch z vlastného zapisovača (`spolocne::mp4`).

mod spolocne;

use orchidea_media::mp4::Mp4;
use orchidea_media::{FormatKontajnera, Kodek, Kontajner, Limity, Paket, PametovyZdroj, Posun};
use spolocne::mp4::*;

fn vsetky(m: &mut (impl Kontajner + ?Sized)) -> Vec<Paket> {
    std::iter::from_fn(|| m.dalsi_paket().unwrap()).collect()
}

#[test]
fn typicky_subor_vsetky_varianty() {
    for (na_konci, co64) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut m = Mp4::otvor(PametovyZdroj::novy(typicky(2, na_konci, co64)), Limity::default()).unwrap();
        assert_eq!(m.format(), FormatKontajnera::Mp4);
        assert_eq!(m.trvanie_ns(), Some(3_000_000_000));
        // H110: elst media_time 1024 posunie prvú snímku na 0, zvuk pred ňou sa oreže – os od 0
        assert_eq!(m.zaciatok_ns(), None);
        let s = m.stopy();
        assert_eq!((s[0].kodek.clone(), s[1].kodek.clone()), (Kodek::H264, Kodek::Aac));
        assert_eq!(s[0].video.unwrap().sirka, 320);
        assert_eq!(s[0].jazyk.as_deref(), Some("und"));
        let p = vsetky(&mut m);
        let v: Vec<_> = p.iter().filter(|p| p.stopa == 0).collect();
        let a: Vec<_> = p.iter().filter(|p| p.stopa == 1).collect();
        assert_eq!((v.len(), a.len()), (50, 94));
        // ISO/IEC 14496-12: PTS = DTS + posun − media_time zoznamu úprav
        assert_eq!(v[..4].iter().map(|p| p.pts.unwrap()).collect::<Vec<_>>(), [0, 1536, 512, 1024]);
        assert_eq!(v[..3].iter().map(|p| p.dts.unwrap()).collect::<Vec<_>>(), [-1024, -512, 0]);
        assert_eq!(a[0].pts, Some(-1024));
        assert!(v[0].klucovy && !v[1].klucovy && v[25].klucovy);
        assert_eq!(v[3].data, vec![3u8; 23]);
        // pakety v poradí súboru
        assert!(p.windows(2).all(|w| w[0].pozicia < w[1].pozicia));
    }
}

#[test]
fn posun_na_klucovu_snimku() {
    let mut m = Mp4::otvor(PametovyZdroj::novy(typicky(4, false, false)), Limity::default()).unwrap();
    for (ciel_ms, ocak_ms) in [(0i64, 0i64), (1_500, 1_000), (3_990, 3_000), (9_999, 3_000)] {
        let t = m.posun(ciel_ms * 1_000_000, Posun::KlucovyPred).unwrap();
        assert_eq!(t, ocak_ms * 1_000_000, "cieľ {ciel_ms}");
        let p = vsetky(&mut m);
        let v = p.iter().find(|p| p.stopa == 0).unwrap();
        assert!(v.klucovy && v.prerusenie);
        assert_eq!(v.pts.unwrap() * 1000 / 12800, ocak_ms);
        // zvuk začne najneskôr s obrazom
        let a = p.iter().find(|p| p.stopa == 1).unwrap();
        assert!(a.dts.unwrap() * 1000 / 48000 <= ocak_ms);
    }
}

/// **H195 (pretáčanie, vlákno A 10. 12.: „cieľ na kľúčovú snímku z indexu, do 1 s“):** `Posun::KlucBlizko` vyberie
/// synchronizačnú vzorku (`stss`, kľúč každú 1 s) najbližšiu cieľu – pred ním aj za ním; čítanie začne ňou (prvý
/// paket obrazu je kľúčový s tým časom). Kľúč ďalej ako 1 s → ako `Presny` (čas nie je blízky kľúč).
#[test]
fn h195_posun_na_blizky_kluc_stss() {
    use orchidea_media::kontajner::je_blizky_kluc;
    let mut m = Mp4::otvor(PametovyZdroj::novy(typicky(4, false, false)), Limity::default()).unwrap();
    for (ciel_ms, ocak_ms) in
        [(1_600i64, 2_000i64), (2_300, 2_000), (1_500, 1_000), (400, 0), (600, 1_000), (3_600, 3_000)]
    {
        let t = m.posun(ciel_ms * 1_000_000, Posun::KlucBlizko).unwrap();
        assert_eq!(t, ocak_ms * 1_000_000, "cieľ {ciel_ms}");
        assert!(je_blizky_kluc(ciel_ms * 1_000_000, t), "cieľ {ciel_ms}");
        let p = vsetky(&mut m);
        let v = p.iter().find(|p| p.stopa == 0).unwrap();
        assert!(v.klucovy && v.prerusenie, "cieľ {ciel_ms}");
        assert_eq!(v.pts.unwrap() * 1000 / 12800, ocak_ms, "cieľ {ciel_ms}");
    }
    // za koncom: najbližší kľúč 3 s je ďalej ako 1 s – presný posun (od kľúča pred cieľom, čas nie je blízky)
    let t = m.posun(9_999_000_000, Posun::KlucBlizko).unwrap();
    assert_eq!(t, m.posun(9_999_000_000, Posun::Presny).unwrap());
    assert!(!je_blizky_kluc(9_999_000_000, t));
}

#[test]
fn quicktime_pcm_v_paketoch_20_ms() {
    let vzorky = (0..48_000u32).map(|i| ((i as u16).to_le_bytes().to_vec(), 1, 0, true)).collect();
    let d = subor(
        &[StopaMp4 {
            id: 1,
            video: false,
            mierka: 48_000,
            vzorky,
            vzoriek_v_kusku: 24_000,
            uprava: None,
            zaznam: zvuk(b"sowt", 1, 16, 48_000, &[]),
        }],
        false,
        false,
        true,
    );
    let mut m = Mp4::otvor(PametovyZdroj::novy(d), Limity::default()).unwrap();
    assert_eq!(m.format(), FormatKontajnera::QuickTime);
    assert!(matches!(m.stopy()[0].kodek, Kodek::Pcm(_)));
    let p = vsetky(&mut m);
    // 48 000 vzoriek po 960 (20 ms) = 50 paketov, nie 48 000
    assert_eq!(p.len(), 50);
    assert_eq!(p[1].pts, Some(960));
    assert_eq!(p.iter().map(|p| p.data.len()).sum::<usize>(), 96_000);
    assert_eq!(&p[0].data[..4], &[0, 0, 1, 0]);
}

#[test]
fn prazdna_uprava_a_velky_box() {
    let vzorky = (0..10).map(|k| (vec![k as u8], 100, 0, true)).collect();
    let d = subor(
        &[StopaMp4 {
            id: 7,
            video: true,
            mierka: 1000,
            vzorky,
            vzoriek_v_kusku: 3,
            uprava: Some((0, 500)),
            zaznam: avc1(),
        }],
        false,
        false,
        false,
    );
    let mut m = Mp4::otvor(PametovyZdroj::novy(d.clone()), Limity::default()).unwrap();
    // H110: prázdna úprava je posun stopy v rámci prezentácie, tá začína na 0 (ISO/IEC 14496-12 §8.6.6)
    assert_eq!(m.zaciatok_ns(), None);
    let p = vsetky(&mut m);
    // prázdna úprava 500 ms posunie začiatok dopredu
    assert_eq!(p[0].pts, Some(500));
    assert_eq!(p[9].pts, Some(1400));
    // mdat s 64-bitovou veľkosťou na konci súboru
    let mut x = d[..d.len()].to_vec();
    x.extend(bx64(b"free", &[0; 5]));
    assert_eq!(vsetky(&mut Mp4::otvor(PametovyZdroj::novy(x), Limity::default()).unwrap()).len(), 10);
}

#[test]
fn skratene_a_poskodene_nikdy_pad() {
    let d = typicky(1, true, false);
    for n in (0..d.len()).step_by(5) {
        if let Ok(mut m) = Mp4::otvor(PametovyZdroj::novy(d[..n].to_vec()), Limity::default()) {
            while let Ok(Some(_)) = m.dalsi_paket() {}
        }
    }
    // stsz tvrdí 2^30 vzoriek v malom súbore: chyba, nie alokácia
    let mut z = d.clone();
    let i = z.windows(4).position(|w| w == b"stsz").unwrap();
    z[i + 12..i + 16].copy_from_slice(&(1u32 << 30).to_be_bytes());
    assert!(Mp4::otvor(PametovyZdroj::novy(z), Limity::default()).is_err());
}

#[test]
fn otvorenie_podla_obsahu() {
    let mut k =
        orchidea_media::otvor(PametovyZdroj::novy(typicky(1, false, false)), Limity::default()).unwrap();
    assert_eq!(k.format(), FormatKontajnera::Mp4);
    assert!(k.dalsi_paket().unwrap().is_some());
}

#[test]
fn fragmenty() {
    let mut m = Mp4::otvor(PametovyZdroj::novy(fragmentovany(4)), Limity::default()).unwrap();
    // H110: tfdt od 0 – os od 0; mvhd 0 bez mehd = trvanie neznáme (nie 0 s)
    assert_eq!((m.zaciatok_ns(), m.trvanie_ns()), (None, None));
    let p = vsetky(&mut m);
    assert_eq!(p.len(), 20);
    assert_eq!(
        p.iter().map(|p| p.pts.unwrap()).collect::<Vec<_>>()[..7],
        [0, 512, 1024, 1536, 2048, 2560, 3072]
    );
    assert!(p[0].klucovy && !p[1].klucovy && p[5].klucovy, "príznaky z trun a trex");
    assert_eq!(p[7].data, vec![7u8; 12]);
    // posun na začiatok fragmentov
    m.posun(0, Posun::KlucovyPred).unwrap();
    assert_eq!(vsetky(&mut m).len(), 20);
}

const S: i64 = 1_000_000_000;

/// H110: fMP4 s `tfdt` 3600 s (prekódovanie servera od polohy, segmenty HLS) – začiatok osi z prvej vzorky, posun
/// vráti čas prvej vzorky (nie 0), trvanie z `mehd`.
#[test]
fn fmp4_tfdt_od_hodiny() {
    let tfdt = 3600 * 12_800;
    let d = fragmentovany_od(4, 10, tfdt, None, Some(1_000));
    let mut m = Mp4::otvor(PametovyZdroj::novy(d.clone()), Limity::default()).unwrap();
    assert_eq!(m.zaciatok_ns(), Some(3600 * S));
    assert_eq!(m.trvanie_ns(), Some(S), "mehd 1000 v mierke filmu 1000");
    let p = vsetky(&mut m);
    assert_eq!(p.len(), 20);
    assert_eq!(p[0].pts, Some(tfdt as i64));
    assert!(p[0].prerusenie, "určenie začiatku nezmenilo stav čítania");
    assert_eq!(p[5].pts, Some(tfdt as i64 + 2560), "tfdt ďalšieho fragmentu");
    assert_eq!(m.posun(3601 * S, Posun::KlucovyPred).unwrap(), 3600 * S);
    let q = vsetky(&mut m);
    assert_eq!(
        q,
        p.iter()
            .map(|p| Paket { prerusenie: true, ..p.clone() })
            .take(1)
            .chain(p[1..].iter().cloned())
            .collect::<Vec<_>>()
    );
    // cez rozpoznanie obsahu (prehrávač, S3): ten istý začiatok
    let k = orchidea_media::otvor(PametovyZdroj::novy(d), Limity::default()).unwrap();
    assert_eq!(k.zaciatok_ns(), Some(3600 * S));
}

/// H110: zoznam úprav vo fMP4 podľa ISO/IEC 14496-12 §8.6.6 – `media_time` = `tfdt` → prezentácia od 0 (os od 0);
/// `media_time` 1024 (oneskorenie snímok B) → začiatok o 80 ms skôr ako `tfdt`.
#[test]
fn fmp4_zoznam_uprav() {
    let tfdt = 3600 * 12_800u64;
    let mut m = Mp4::otvor(
        PametovyZdroj::novy(fragmentovany_od(2, 10, tfdt, Some(tfdt as i64), None)),
        Limity::default(),
    )
    .unwrap();
    assert_eq!(m.zaciatok_ns(), None);
    assert_eq!(vsetky(&mut m)[0].pts, Some(0));
    let mut m =
        Mp4::otvor(PametovyZdroj::novy(fragmentovany_od(2, 10, tfdt, Some(1024), None)), Limity::default())
            .unwrap();
    assert_eq!(m.zaciatok_ns(), Some(3600 * S - 80_000_000));
    assert_eq!(vsetky(&mut m)[0].pts, Some(tfdt as i64 - 1024));
    // úprava za prvou vzorkou (záporný čas prezentácie) – os od 0, nie záporná
    let m = Mp4::otvor(PametovyZdroj::novy(fragmentovany_od(2, 10, 0, Some(1024), None)), Limity::default())
        .unwrap();
    assert_eq!(m.zaciatok_ns(), None);
}

/// H110: živý fMP4 (HLS) – začiatok osi z prvého celého `moof` už pri otvorení; ak `moof` ešte nie je celý, `None`.
#[test]
fn zivy_fmp4_zaciatok_osi() {
    use orchidea_media::zivy::ZivyZdroj;
    let d = fragmentovany_od(3, 10, 3600 * 12_800, None, None);
    let moof = d.windows(4).position(|w| w == b"moof").unwrap() - 4;
    for (prijate, ocak) in [(d.len(), Some(3600 * S)), (moof + 20, None)] {
        let z = ZivyZdroj::novy(1 << 20);
        z.pridaj(&d[..prijate]);
        let mut m = orchidea_media::kontajner::otvor_zivy(z.clone(), Limity::default()).unwrap();
        assert_eq!(m.zaciatok_ns(), ocak, "prijaté {prijate} B");
        if prijate < d.len() {
            z.pridaj(&d[prijate..]);
        }
        z.ukonci();
        let p = vsetky(&mut *m);
        assert_eq!((p.len(), p[0].pts), (15, Some(3600 * 12_800)));
    }
}

/// Zdroj v pamäti, ktorý si pamätá, odkiaľ sa čítalo (H169 – koľko súboru prečíta otvorenie).
#[derive(Debug)]
struct MeranyZdroj {
    z: PametovyZdroj,
    citania: std::sync::Mutex<Vec<(u64, usize)>>,
}

impl orchidea_media::ZdrojBajtov for MeranyZdroj {
    fn dlzka(&self) -> u64 {
        self.z.dlzka()
    }
    fn citaj_na(&self, pozicia: u64, ciel: &mut [u8]) -> orchidea_jadro::Vysledok<usize> {
        self.citania.lock().unwrap().push((pozicia, ciel.len()));
        self.z.citaj_na(pozicia, ciel)
    }
}

/// **H169 (bod 15 vlastníka 9. 12. – film S3 sa za 60 s neotvoril, 57 nových spojení):** otvorenie fragmentovaného
/// MP4 (WEB-DL z DASH) s fragmentmi väčšími ako dávka čítača (4 MiB) prešlo hlavičky **všetkých** fragmentov – na
/// sieti nová požiadavka a 4 MiB na každý fragment. Teraz sa prechod boxov končí prvým `moof` (s `mvex`), resp.
/// za `moov` bez `mvex`; pakety a posun ostávajú rovnaké.
#[test]
fn h169_otvorenie_fmp4_necita_cely_subor() {
    use orchidea_media::ZdrojBajtov;
    let data = fragmentovany_s(12, 1 << 20);
    let dlzka = data.len() as u64;
    assert!(dlzka > 60 << 20);
    let z = std::sync::Arc::new(MeranyZdroj {
        z: PametovyZdroj::novy(data.clone()),
        citania: std::sync::Mutex::new(Vec::new()),
    });
    let mut m = Mp4::otvor(z.clone(), Limity::default()).unwrap();
    let citania = z.citania.lock().unwrap().clone();
    let najdalej = citania.iter().map(|(p, n)| p + *n as u64).max().unwrap_or(0);
    assert!(najdalej <= 8 << 20, "otvorenie čítalo po {najdalej} B zo {dlzka} B: {citania:?}");
    assert!(citania.len() <= 4, "{citania:?}");
    // pakety ako predtým: 12 fragmentov po 5 vzorkách
    let p = vsetky(&mut m);
    assert_eq!(p.len(), 60);
    assert!(p[0].klucovy && p[5].klucovy && p[59].data.len() == (1 << 20) + 4);
    assert_eq!(z.dlzka(), dlzka);
    // nefragmentované s `moov` na začiatku aj na konci: otvorenie a pakety bez zmeny
    for na_konci in [false, true] {
        let d = typicky(2, na_konci, false);
        let mut m = Mp4::otvor(PametovyZdroj::novy(d), Limity::default()).unwrap();
        assert_eq!(m.trvanie_ns(), Some(3_000_000_000));
        assert!(!vsetky(&mut m).is_empty());
    }
}

/// Kapitoly z FFmpegu: zoznam aj textová stopa. Stopa kapitol nesmie byť v ponuke titulkov.
#[test]
fn kapitoly() {
    let d = include_bytes!("data/kapitoly.mp4").to_vec();
    let miesto = d.windows(4).position(|w| w == b"chpl").unwrap();
    let mut bez_zoznamu = d.clone();
    bez_zoznamu[miesto..miesto + 4].copy_from_slice(b"free");
    let ma_byt = [(0, "Úvod"), (1_500, "Mlyn pri potoku"), (4_250, "Záverečné titulky")];
    for d in [d.clone(), bez_zoznamu.clone()] {
        let mut m = Mp4::otvor(PametovyZdroj::novy(d), Limity::default()).unwrap();
        let k: Vec<_> =
            m.kapitoly().iter().map(|k| (k.od_ns / 1_000_000, k.nazov.as_deref().unwrap())).collect();
        assert_eq!(k, ma_byt);
        assert_eq!(m.stopy().iter().map(|s| s.kodek.clone()).collect::<Vec<_>>(), [Kodek::H264, Kodek::Aac]);
        assert!(vsetky(&mut m).iter().all(|p| p.stopa < 2));
    }
    // poškodený zoznam alebo stopa film nepokazí
    for i in 0..60 {
        let mut x = if i % 2 == 0 { d.clone() } else { bez_zoznamu.clone() };
        x[miesto - 4 + i] ^= 0xff;
        if let Ok(m) = Mp4::otvor(PametovyZdroj::novy(x), Limity::default()) {
            assert!(m.kapitoly().len() <= 1000);
        }
    }
}
