//! Vlastný fuzzer čítačiek (R211): náhodné a pozmenené súbory nesmú spôsobiť pád, zacyklenie ani vyčerpanie
//! pamäte – len chybu. Základ sú platné súbory z našich kodérov; mutácie: zmena bajtov, vloženie, vymazanie,
//! skrátenie, zväčšenie rozmerov v hlavičke a zámena úsekov. Semienko je pevné – chyba sa dá zopakovať.

use orchidea_formaty::obraz::{Limity, Model, Obraz, Vzorky};
use orchidea_formaty::{deflate, exr, jpeg, jxl, png, tiff, webp};
use orchidea_jadro::nahoda::Nahoda;

#[allow(dead_code)]
mod subory;

/// Prísne limity – fuzzer nesmie alokovať veľa pamäte ani pri „platnom“ obrovskom rozmere. Obraz s 2^18
/// pixelmi stačí na všetky cesty kódu (viac skupín JPEG XL, viac pruhov TIFF) a beh ostane rýchly aj v QEMU.
fn limity() -> Limity {
    Limity { pixelov: 1 << 18, bajtov: 16 << 20, metadat: 1 << 20 }
}

fn pocet_pokusov() -> usize {
    // bežné skúšky (aj v emulátoroch ARM a Androidu) krátko; dlhý beh v CI cez ORCHIDEA_FUZZER
    let zaklad = if cfg!(debug_assertions) { 2_000 } else { 10_000 };
    std::env::var("ORCHIDEA_FUZZER").ok().and_then(|v| v.parse().ok()).unwrap_or(zaklad)
}

fn obraz(w: usize, h: usize, model: Model, alfa: bool, n: &mut Nahoda) -> Obraz {
    let k = match model {
        Model::Siva => 1,
        Model::Cmyk => 4,
        _ => 3,
    } + alfa as usize;
    let v: Vec<u8> = (0..w * h * k).map(|i| ((i * 37) as u8).wrapping_add(n.mensie_ako(20) as u8)).collect();
    Obraz::novy(w, h, model, alfa, Vzorky::U8(v)).unwrap()
}

fn zmutuj(zaklad: &[u8], n: &mut Nahoda) -> Vec<u8> {
    let mut d = zaklad.to_vec();
    for _ in 0..1 + n.mensie_ako(6) {
        if d.is_empty() {
            break;
        }
        let i = n.mensie_ako(d.len() as u64) as usize;
        match n.mensie_ako(8) {
            0..=2 => d[i] = n.dalsie() as u8,
            3 => d[i] ^= 1 << n.mensie_ako(8),
            4 => d.insert(i, n.dalsie() as u8),
            5 => {
                d.remove(i);
            }
            6 => d.truncate(i),
            _ => {
                // zámena dvoch úsekov (presunuté kúsky, segmenty)
                let j = n.mensie_ako(d.len() as u64) as usize;
                let l = (n.mensie_ako(32) as usize).min(d.len() - i.max(j));
                for k in 0..l {
                    d.swap(i + k, j + k);
                }
            }
        }
    }
    d
}

fn fuzz(meno: &str, zaklady: &[Vec<u8>], citaj: impl Fn(&[u8]), semienko: u64) {
    fuzz_n(meno, zaklady, citaj, semienko, pocet_pokusov());
}

fn fuzz_n(meno: &str, zaklady: &[Vec<u8>], citaj: impl Fn(&[u8]), semienko: u64, pokusov: usize) {
    // ORCHIDEA_FUZZER_SEMIENKO mení semienko (dlhé behy mimo CI); bez neho je beh vždy rovnaký
    let extra: u64 = std::env::var("ORCHIDEA_FUZZER_SEMIENKO").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut n = Nahoda::zo_semienka(semienko ^ extra.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    for i in 0..pokusov {
        let data = if i % 10 == 0 {
            let l = n.mensie_ako(300) as usize;
            (0..l).map(|_| n.dalsie() as u8).collect()
        } else {
            zmutuj(&zaklady[i % zaklady.len()], &mut n)
        };
        citaj(&data);
    }
    eprintln!("{meno}: {pokusov} pokusov bez pádu");
}

#[test]
fn fuzzer_zlib() {
    let mut n = Nahoda::zo_semienka(1);
    let texty: Vec<Vec<u8>> = (0..4)
        .map(|k| (0..3000).map(|i| ((i * (k + 1)) % 61) as u8 ^ n.mensie_ako(2) as u8).collect::<Vec<u8>>())
        .collect();
    let zaklady: Vec<Vec<u8>> =
        texty.iter().enumerate().map(|(k, t)| deflate::zlib_zbal(t, k as u8 * 3)).collect();
    fuzz(
        "zlib",
        &zaklady,
        |d| {
            let _ = deflate::zlib_rozbal(d, 1 << 20);
            let _ = deflate::rozbal(d, 1 << 20);
            // po kúskoch (I1, program XMLTV v LÝRE) a obal gzip: tok DEFLATE za hlavičkou gzip bez príznakov
            let _ = deflate::rozbal_prudom(d, 1 << 20, &mut |_| Ok(()));
            let mut g = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 3];
            g.extend_from_slice(d.get(2..).unwrap_or_default());
            let _ = deflate::gzip_rozbal(&g, 1 << 20);
        },
        11,
    );
}

#[test]
fn fuzzer_png() {
    let mut n = Nahoda::zo_semienka(2);
    let mut zaklady = Vec::new();
    for (model, alfa) in [(Model::Siva, false), (Model::Rgb, true), (Model::Rgb, false)] {
        let mut o = obraz(13, 9, model, alfa, &mut n);
        o.farba.icc = Some(vec![7; 300]);
        o.metadata.texty.push(("k".into(), "v".into()));
        zaklady.push(png::zapis(&o, &png::NastaveniePng { uroven: 6, paleta: false }).unwrap());
        zaklady.push(png::zapis(&o, &png::NastaveniePng::default()).unwrap());
    }
    let l = limity();
    fuzz(
        "PNG",
        &zaklady,
        |d| {
            let _ = png::citaj(d, &l);
            let _ = png::citaj_popis(d, &l);
            let _ = png::citaj_hlavicku(d);
        },
        12,
    );
}

#[test]
fn fuzzer_jpeg() {
    let mut n = Nahoda::zo_semienka(3);
    let mut zaklady = Vec::new();
    for model in [Model::Siva, Model::Rgb, Model::Cmyk] {
        let mut o = obraz(19, 11, model, false, &mut n);
        o.farba.icc = Some(vec![3; 200]);
        o.metadata.exif = Some(orchidea_formaty::exif::s_natocenim(3));
        for (podv, progresivny) in [(jpeg::Podvzorkovanie::S420, false), (jpeg::Podvzorkovanie::S422, true)] {
            let nast = jpeg::NastavenieJpeg { kvalita: 70, podvzorkovanie: podv, progresivny };
            zaklady.push(jpeg::zapis(&o, &nast).unwrap());
        }
    }
    let l = limity();
    fuzz(
        "JPEG",
        &zaklady,
        |d| {
            let _ = jpeg::citaj(d, &l);
            let _ = jpeg::citaj_zmensene(d, &l, 8);
            let _ = jpeg::citaj_hlavicku(d);
            let _ = jpeg::citaj_popis(d, &l);
            use jpeg::bezstratovo::{Transformacia, Vyrez, uprav};
            let v = Vyrez { x: 3, y: 5, sirka: 9, vyska: 7 };
            for t in [Transformacia::Otoc90, Transformacia::Transverzia] {
                if let Ok(j) = uprav(d, t, Some(v), true, &l) {
                    // výsledok bezstratovej úpravy musí byť platný JPEG
                    let _ = jpeg::citaj(&j, &l);
                }
            }
        },
        13,
    );
}

#[test]
fn fuzzer_tiff() {
    let mut n = Nahoda::zo_semienka(5);
    let mut zaklady = Vec::new();
    for (model, alfa) in [(Model::Siva, false), (Model::Rgb, true), (Model::Cmyk, false)] {
        let mut o = obraz(11, 7, model, alfa, &mut n);
        o.farba.icc = Some(vec![1; 64]);
        o.metadata.dpi = Some((72.0, 72.0));
        for deflate in [false, true] {
            zaklady.push(tiff::zapis(&o, &tiff::NastavenieTiff { deflate, uroven: 6 }).unwrap());
        }
        let v: Vec<u16> = (0..11 * 7 * o.kanaly()).map(|i| (i * 999) as u16).collect();
        let o16 = Obraz::novy(11, 7, model, alfa, Vzorky::U16(v)).unwrap();
        zaklady.push(tiff::zapis(&o16, &tiff::NastavenieTiff::default()).unwrap());
        let f: Vec<f32> = (0..11 * 7 * o.kanaly()).map(|i| i as f32 * 0.01).collect();
        let of = Obraz::novy(11, 7, model, alfa, Vzorky::F32(f)).unwrap();
        zaklady.push(tiff::zapis(&of, &tiff::NastavenieTiff::default()).unwrap());
    }
    let l = limity();
    fuzz(
        "TIFF",
        &zaklady,
        |d| {
            let _ = tiff::citaj(d, &l);
            let _ = tiff::citaj_popis(d, &l);
            let _ = tiff::citaj_hlavicku(d);
            let _ = tiff::pocet_stran(d);
        },
        14,
    );
}

#[test]
fn fuzzer_exr() {
    let mut zaklady = Vec::new();
    for (model, alfa) in [(Model::Rgb, true), (Model::Siva, false)] {
        let k = if model == Model::Siva { 1 } else { 3 } + alfa as usize;
        let v: Vec<f32> = (0..9 * 37 * k).map(|i| (i as f32 * 0.31).sin() * 3.0).collect();
        let o = Obraz::novy(9, 37, model, alfa, Vzorky::F32(v)).unwrap();
        for kompresia in [exr::Kompresia::Zip, exr::Kompresia::Rle, exr::Kompresia::Ziadna] {
            for polovicna in [true, false] {
                let e = exr::zapis(&o, &exr::NastavenieExr { polovicna, kompresia }).unwrap();
                // tá istá hlavička s inými kompresiami – fuzzer tak skúša aj PIZ, PXR24, B44 a DWA s cudzími údajmi
                let p = e.windows(12).position(|w| w == b"compression\0").unwrap() + 12 + 12 + 4;
                for c in 0..10u8 {
                    let mut x = e.clone();
                    x[p] = c;
                    zaklady.push(x);
                }
            }
        }
    }
    let l = limity();
    fuzz(
        "OpenEXR",
        &zaklady,
        |d| {
            let _ = exr::citaj(d, &l);
            let _ = exr::citaj_hlavicku(d);
        },
        15,
    );
}

#[test]
fn fuzzer_jxl() {
    let zaklady: Vec<Vec<u8>> = subory::SUBORY
        .iter()
        .map(|s| s.1.to_vec())
        .chain(subory::STRATOVE.iter().map(|s| s.1.to_vec()))
        .collect();
    let l = limity();
    // JPEG XL je najpomalší (dekóduje aj „prázdne“ obrazy bez údajov) – tretina pokusov
    fuzz_n(
        "JPEG XL",
        &zaklady,
        |d| {
            let _ = jxl::citaj(d, &l);
            let _ = jxl::citaj_hlavicku(d);
        },
        16,
        pocet_pokusov() / 3,
    );
}

#[test]
fn fuzzer_webp() {
    // WebP prichádza zo siete (plagáty servera médií) – poškodený súbor musí skončiť chybou, nikdy pádom
    let zaklady: Vec<Vec<u8>> = subory::WEBP
        .iter()
        .map(|s| s.1.to_vec())
        .chain(subory::WEBP_STRATOVE.iter().map(|s| s.1.to_vec()))
        .collect();
    let l = limity();
    fuzz(
        "WebP",
        &zaklady,
        |d| {
            let _ = webp::citaj(d, &l);
            let _ = webp::citaj_popis(d, &l);
        },
        17,
    );
}

#[test]
fn rozpoznanie_a_obrovske_rozmery() {
    // hlavička s rozmerom 65 535 × 65 535 – limit zastaví skôr, než sa alokuje pamäť
    let mut n = Nahoda::zo_semienka(4);
    let o = obraz(8, 8, Model::Rgb, false, &mut n);
    let mut j = jpeg::zapis(&o, &jpeg::NastavenieJpeg::default()).unwrap();
    let sof = j.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    j[sof + 5..sof + 9].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
    assert!(matches!(jpeg::citaj(&j, &limity()), Err(orchidea_jadro::Chyba::Limit(_))));
    assert_eq!(orchidea_formaty::rozpoznaj(&j), Some(orchidea_formaty::Format::Jpeg));
}

/// Regresné vstupy z dlhého fuzzera v CI – každý raz zhodil čítačku. Musia skončiť chybou alebo obrazom, nikdy
/// pádom ani obrovskou alokáciou.
#[test]
fn regresne_vstupy() {
    // JPEG XL, semienko 2, 100 000 pokusov (beh 45482947475, commit d1b0a5b): hlavička snímky s rozmerom,
    // pre ktorý čítačka chcela vyhradiť 65 TB – teraz ju zastaví limit skôr, než sa alokuje
    let jxl_65tb = include_bytes!("data/regresia/jxl_65tb_semienko2.jxl").as_slice();
    for l in [limity(), Limity::default()] {
        let _ = jxl::citaj(jxl_65tb, &l);
        let _ = orchidea_formaty::citaj(jxl_65tb, &l);
    }
    let _ = jxl::citaj_hlavicku(jxl_65tb);
}

#[test]
fn fuzzer_exif_iptc() {
    use orchidea_formaty::exif;
    let text = |z: u16, t: &str| exif::Polozka {
        znacka: z,
        typ: 2,
        pocet: t.len() as u32 + 1,
        hodnota: [t.as_bytes(), b"\0"].concat(),
    };
    let rac = exif::Polozka {
        znacka: 33434,
        typ: 5,
        pocet: 1,
        hodnota: [1u32.to_le_bytes(), 250u32.to_le_bytes()].concat(),
    };
    let e = exif::Exif {
        ifd0: vec![text(271, "Výrobca"), text(272, "Model")],
        exif: vec![rac.clone(), text(36867, "2026:11:25 12:00:00")],
        gps: vec![rac],
        interop: vec![text(1, "R98")],
    };
    let mut iptc = b"\x1C\x01\x5A\x00\x03\x1B%G".to_vec();
    iptc.extend_from_slice(b"\x1C\x02\x19\x00\x04kvet\x1C\x02\x78\x80\x02\x00\x05popis");
    let zaklady = vec![e.zapis(), exif::photoshop_s_iptc(&iptc), iptc];
    fuzz(
        "Exif a IPTC",
        &zaklady,
        |d| {
            let _ = exif::polozky(d);
            let _ = exif::natocenie(d);
            let _ = exif::polozky_iptc(d);
            let _ = exif::iptc_z_photoshopu(d);
            let _ = exif::iptc_z_8bim(d);
            if let Some(r) = exif::rozober(d) {
                let _ = r.zapis();
            }
        },
        17,
    );
}

#[test]
fn fuzzer_xmp() {
    use orchidea_formaty::xmp;
    // vložené pri preklade – skúšky bežia aj na Androide a vo WebAssembly bez priečinka s dátami
    let darktable = include_bytes!("data/xmp/darktable.jpg.xmp").to_vec();
    let novy =
        xmp::novy(&xmp::Zmena { hodnotenie: Some(2), kluce: Some(vec!["a".into(), "b".into()]) }).unwrap();
    let kompaktny = br#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:xap="http://ns.adobe.com/xap/1.0/" xap:Rating="3"/></rdf:RDF>"#.to_vec();
    let zmeny = [
        xmp::Zmena { hodnotenie: Some(5), kluce: None },
        xmp::Zmena { hodnotenie: None, kluce: Some(vec!["kvet".into(), "nové & <slovo>".into()]) },
        xmp::Zmena { hodnotenie: Some(-1), kluce: Some(vec![]) },
    ];
    fuzz(
        "XMP",
        &[darktable, novy, kompaktny],
        |d| {
            let _ = xmp::citaj(d);
            for z in &zmeny {
                // úprava buď odmietne, alebo dá súbor, ktorý presne obsahuje zmenu a druhá úprava ho nezmení
                if let Ok(v) = xmp::uprav(d, z) {
                    let u = xmp::citaj(&v).expect("upravený XMP sa musí dať prečítať");
                    if let Some(h) = z.hodnotenie {
                        assert_eq!(u.hodnotenie, Some(h));
                    }
                    assert_eq!(xmp::uprav(&v, z).expect("druhá úprava"), v, "úprava nie je ustálená");
                }
            }
        },
        0x584D50,
    );
}
