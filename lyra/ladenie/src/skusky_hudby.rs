use super::*;
use crate::hlasitost::MeracSpicky;

const FS: u32 = 48_000;
const VSETKO: ZvukHudby = ZvukHudby { vyrovnat: true, ladenie: false };

/// Ľavý kanál má tón `hz`, pravý o tretinu vyšší a o polovicu tichší.
fn ton(hz: f64, sila: f64, od: usize, n: usize) -> Vec<f32> {
    let s = |hz: f64, i: usize| (std::f64::consts::TAU * hz * i as f64 / f64::from(FS)).sin();
    (od..od + n)
        .flat_map(|i| [(sila * s(hz, i)) as f32, (sila / 2.0 * s(hz * 4.0 / 3.0, i)) as f32])
        .collect()
}

fn sum(lufs: f64, sekund: f64) -> Vec<f32> {
    let mut x = 0x1234_5678_u32;
    let mut v: Vec<f32> = (0..(sekund * f64::from(FS)) as usize)
        .flat_map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let s = (x >> 8) as f32 / (1 << 23) as f32 - 1.0;
            [s, s]
        })
        .collect();
    let g = nasobok(lufs - hlasitost(&v));
    v.iter_mut().for_each(|s| *s *= g);
    v
}

fn hlasitost(v: &[f32]) -> f64 {
    let mut m = MeracHlasitosti::novy(2, f64::from(FS));
    m.pridaj(v);
    m.integrovana().unwrap_or(-99.0)
}

/// Pošle striedavé vzorky po blokoch rôznej dĺžky, ako ich dáva dekodér; `cas` je čas prvej v skladbe.
fn hraj(u: &mut UpravaHudby, v: &[f32], cas: i64) -> Vec<f32> {
    let mut von = Vec::with_capacity(v.len());
    let (mut od, mut dlzky) = (0, [1152usize, 4096, 960, 1024, 333].into_iter().cycle());
    while od < v.len() {
        let kus = &v[od..v.len().min(od + 2 * dlzky.next().unwrap())];
        let mut data = vec![0.0; kus.len()];
        po_kanaloch(kus, 2, &mut data);
        let mut b = BlokZvuku::f32(FS, RozlozenieKanalov::STEREO);
        (b.ramcov, b.vzorky) = (kus.len() / 2, VzorkyZvuku::F32(data));
        b.pts_ns = Some(cas + (od / 2) as i64 * 1_000_000_000 / i64::from(FS));
        u.uprav(&mut b);
        let VzorkyZvuku::F32(d) = &b.vzorky else { unreachable!() };
        let mut s = Vec::new();
        striedavo(d, 2, &mut s);
        assert_eq!(s.len(), kus.len());
        von.extend(s);
        od += kus.len();
    }
    von
}

fn nova(z: ZvukHudby) -> (Arc<OvladanieHudby>, UpravaHudby) {
    let o = Arc::new(OvladanieHudby::default());
    o.nastav(z);
    (o.clone(), UpravaHudby::nova(o))
}

fn rg(stopa: f32, vrchol: f32, album: Option<f32>) -> ReplayGain {
    ReplayGain { stopa_db: Some(stopa), stopa_vrchol: Some(vrchol), album_db: album, album_vrchol: None }
}

fn najvacsi_skok(v: &[f32]) -> f32 {
    v.iter().zip(&v[2..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

fn sila(v: &[f32], kanal: usize) -> f32 {
    let n = (v.len() / 2).max(1) as f32;
    (v.iter().skip(kanal).step_by(2).map(|x| x * x).sum::<f32>() / n * 2.0).sqrt()
}

#[test]
fn vypnute_je_bez_zmeny_a_bez_oneskorenia() {
    let (o, mut u) = nova(ZvukHudby::default());
    u.replaygain(Some(&rg(-7.0, 1.0, None)));
    let v = ton(441.0, 0.4, 0, 96_000);
    assert_eq!(hraj(&mut u, &v, 0), v);
    assert_eq!((u.oneskorenie_ramcov(), o.zisk_db()), (0, ZACIATOK_DB as f32));
}

/// Ozve sa presne o toľko neskôr, koľko hlási, na každej ceste a v správnom kanáli.
#[test]
fn oneskorenie_a_kanaly() {
    for z in
        [VSETKO, ZvukHudby { vyrovnat: true, ladenie: true }, ZvukHudby { vyrovnat: false, ladenie: true }]
    {
        let (_, mut u) = nova(z);
        u.replaygain(Some(&rg(0.0, 0.5, None)));
        let ticho = 30_000;
        let vstup = [vec![0.0; ticho * 2], ton(600.0, 0.4, 0, 96_000)].concat();
        let von = hraj(&mut u, &vstup, 0);
        let prvy = von.chunks(2).position(|r| r[0].abs() > 0.1).unwrap();
        let cakane = ticho + u.oneskorenie_ramcov();
        // vokodér nábeh tónu trochu rozmaže
        assert!(prvy.abs_diff(cakane) < if z.ladenie { 1_500 } else { 20 }, "{z:?}: {prvy}, má byť {cakane}");
        let koniec = &von[von.len() - 48_000..];
        assert!((sila(koniec, 0) - 0.4).abs() < 0.01 && (sila(koniec, 1) - 0.2).abs() < 0.01, "{z:?}");
    }
}

/// Zisk skladby platí od jej prvej vzorky a cez celú sa nezmení; album má jeden.
#[test]
fn replaygain_skladby_a_albumu() {
    let (o, mut u) = nova(VSETKO);
    let v = ton(500.0, 0.2, 0, 48_000);
    let n = 2 * Obmedzovac::oneskorenie_pri(f64::from(FS));
    let mut sily = Vec::new();
    let mut zvysok = Vec::new();
    for (cislo, album, z) in [
        (1, false, rg(-6.0, 0.9, Some(-3.0))),
        (2, true, rg(2.0, 0.9, Some(-3.0))),
        // zosilniť sa dá len po rezervu špičky
        (3, false, rg(9.0, 0.5, None)),
        // bez vlastnej značky platí albumová
        (4, false, ReplayGain { stopa_db: None, ..rg(0.0, 0.0, Some(-12.0)) }),
    ] {
        o.zacina(cislo, album);
        u.replaygain(Some(&z));
        zvysok.extend(hraj(&mut u, &v, 0));
        sily.push(cislo);
    }
    zvysok.extend(hraj(&mut u, &vec![0.0; n], 0));
    let von = &zvysok[n..];
    let zisky: Vec<f64> = sily
        .iter()
        .map(|c| *c as usize - 1)
        .map(|i| {
            let s = &von[i * v.len()..(i + 1) * v.len()];
            // aj prvá desatina sekundy má už správny zisk
            assert!((sila(&s[1_920..9_600], 0) - sila(&s[48_000..], 0)).abs() < 0.002);
            db(sila(&s[48_000..], 0) / 0.2)
        })
        .collect();
    for (z, cakane) in zisky.iter().zip([-6.0, -3.0, 5.02, -12.0]) {
        assert!((z - cakane).abs() < 0.05, "{zisky:?}");
    }
}

/// Rádio: zisk sa nájde za behu a potom sa nehýbe, aj keď sa hlasitosť hudby mení.
#[test]
fn meranie_za_behu_nevlni() {
    let (o, mut u) = nova(VSETKO);
    u.replaygain(None);
    let von = hraj(&mut u, &sum(-9.0, 16.0), 0);
    assert!((hlasitost(&von[von.len() - 4 * 96_000..]) - CIEL_LUFS).abs() < 1.2);
    let mut zisky = Vec::new();
    for i in 0..12 {
        hraj(&mut u, &sum(if i % 2 == 0 { -13.0 } else { -6.0 }, 5.0), 0);
        zisky.push(o.zisk_db());
    }
    let naj = zisky.iter().fold((f32::MIN, f32::MAX), |a, z| (a.0.max(*z), a.1.min(*z)));
    println!("zisk pri striedaní −13 a −6 LUFS: {:.1} až {:.1} dB", naj.1, naj.0);
    assert!(naj.0 - naj.1 < 2.0, "{zisky:?}");
    // tiché rádio sa po čase zosilní, ticho však nie
    let (o, mut u) = nova(VSETKO);
    hraj(&mut u, &sum(-24.0, 40.0), 0);
    let zosilnene = o.zisk_db();
    assert!(zosilnene > 3.0, "{zosilnene}");
    hraj(&mut u, &vec![0.0; 96_000 * 10], 0);
    assert!((o.zisk_db() - zosilnene).abs() < 1.0);
    // po tichom úvode príde naplno: prihlasné je najviac chvíľu
    let von = hraj(&mut u, &sum(-6.0, 3.0), 0);
    assert!(hlasitost(&von[96_000..]) < CIEL_LUFS + NAD_CIEL_LU + 1.0);
}

#[test]
fn odhad_plati_na_celu_skladbu() {
    let (o, mut u) = nova(VSETKO);
    o.odhad(7, Odhad { lufs: -10.0, spicka: 1.0 });
    o.odhad(6, Odhad { lufs: -30.0, spicka: 0.1 });
    o.zacina(7, false);
    u.replaygain(None);
    hraj(&mut u, &sum(-20.0, 0.5), 0);
    assert_eq!(o.zisk_db(), -8.0, "hneď od začiatku");
    hraj(&mut u, &sum(-7.0, 20.0), 0);
    assert_eq!(o.zisk_db(), -8.0, "ďalej sa už nemení");
    // odhad, ktorý prišiel neskoro, zisk posunie plynulo
    o.zacina(8, false);
    u.replaygain(None);
    hraj(&mut u, &sum(-7.0, 1.0), 0);
    o.odhad(8, Odhad { lufs: -28.0, spicka: 0.5 });
    hraj(&mut u, &sum(-28.0, 1.0), 0);
    assert!((-5.5..-3.0).contains(&o.zisk_db()), "{}", o.zisk_db());
    hraj(&mut u, &sum(-28.0, 3.5), 0);
    assert!((f64::from(o.zisk_db()) - (STROP_DBTP - db(0.5))).abs() < 1e-3, "najviac po rezervu špičky");
}

/// Zapínanie počas hrania: nič nepukne a zvuk nevypadne.
#[test]
fn zapnutie_a_vypnutie_pocas_hrania() {
    let (o, mut u) = nova(ZvukHudby::default());
    u.replaygain(Some(&rg(-2.0, 0.9, None)));
    let mut von = Vec::new();
    let mut od = 0;
    for (sekund, z, zosilnit) in [
        (1.0, ZvukHudby::default(), 0.0),
        (1.5, ZvukHudby { vyrovnat: false, ladenie: true }, 0.0),
        (1.5, VSETKO, 0.0),
        (1.0, ZvukHudby { vyrovnat: true, ladenie: true }, 3.0),
        // rýchle prepínanie
        (0.05, VSETKO, 0.0),
        (0.05, ZvukHudby { vyrovnat: true, ladenie: true }, 0.0),
        (1.0, ZvukHudby::default(), 0.0),
    ] {
        o.nastav(z);
        o.zosilni(zosilnit);
        let n = (sekund * f64::from(FS)) as usize;
        von.extend(hraj(&mut u, &ton(300.0, 0.3, od, n), 0));
        od += n;
    }
    // bez úpravy sú vzorky zase presne tie isté
    let n = 9_600;
    assert_eq!(von[von.len() - n..], ton(300.0, 0.3, od - n / 2, n / 2));
    let bezny = najvacsi_skok(&ton(300.0, 0.3, 0, 4_800));
    // zosilnenie o 3 dB a súčet dvoch zvukov pri prelínaní
    let skok = najvacsi_skok(&von);
    assert!(skok < 2.05 * bezny, "{skok} oproti {bezny}");
    let najtichsie = von.chunks(1_920).map(|k| sila(k, 0)).fold(f32::MAX, f32::min);
    assert!(najtichsie > 0.05, "zvuk nevypadne: {najtichsie}");
}

#[test]
fn spicky_strazi_obmedzovac() {
    let (o, mut u) = nova(VSETKO);
    o.zosilni(12.0);
    u.replaygain(Some(&rg(0.0, 0.9, None)));
    let von = hraj(&mut u, &ton(300.0, 0.9, 0, 96_000), 0);
    assert!(MeracSpicky::novy(2).pridaj(&von) <= nasobok(STROP_DBTP) * 1.005);
}

/// Dve skladby jedného albumu za sebou: tón na spoji pokračuje a oneskorený koniec prvej sa nestratí.
#[test]
fn prechod_medzi_skladbami() {
    for z in [VSETKO, ZvukHudby { vyrovnat: true, ladenie: true }] {
        let (o, mut u) = nova(z);
        let mut von = Vec::new();
        for (cislo, od) in [(1, 0), (2, 60_123)] {
            o.zacina(cislo, true);
            u.replaygain(Some(&rg(-1.0 - cislo as f32, 0.9, Some(-2.0))));
            von.extend(hraj(&mut u, &ton(300.0, 0.3, od, 60_123), 0));
        }
        let hra = &von[2 * u.oneskorenie_ramcov() + 9_600..];
        let bezny = najvacsi_skok(&ton(300.0, 0.3 * f64::from(nasobok(-2.0)), 0, 4_800));
        assert!(najvacsi_skok(hra) < 1.03 * bezny, "{z:?}: {} oproti {bezny}", najvacsi_skok(hra));
        let sily: Vec<f32> = hra.chunks(960).map(|k| sila(k, 0)).collect();
        let naj = sily[..sily.len() - 1].iter().fold((f32::MIN, f32::MAX), |a, s| (a.0.max(*s), a.1.min(*s)));
        assert!(naj.0 / naj.1 < 1.05, "{z:?}: {naj:?}");
    }
}

#[test]
fn posun_zacne_odznova() {
    for z in [VSETKO, ZvukHudby { vyrovnat: true, ladenie: true }] {
        let (_, mut u) = nova(z);
        u.replaygain(Some(&rg(-3.0, 0.9, None)));
        hraj(&mut u, &ton(300.0, 0.5, 0, 48_000), 0);
        u.prerusenie();
        let n = 2 * u.oneskorenie_ramcov();
        let von = hraj(&mut u, &vec![0.0; n + 9_600], 0);
        assert!(von.iter().all(|x| x.abs() < 1e-6), "{z:?}: zo starého miesta nič nezaznie");
    }
}

#[test]
fn ton_a_raz_za_skladbu() {
    let (o, mut u) = nova(ZvukHudby::default());
    // akord v ladení 442 Hz
    let akord = |ladenie: f64, n: usize| -> Vec<f32> {
        let tony = [-9.0, -5.0, -2.0, 0.0].map(|p: f64| ladenie * 2f64.powf(p / 12.0));
        (0..n)
            .flat_map(|i| {
                let t = i as f64 / f64::from(FS);
                let x = tony.iter().map(|f| (std::f64::consts::TAU * f * t).sin()).sum::<f64>() * 0.1;
                [x as f32; 2]
            })
            .collect()
    };
    for (cislo, ladenie) in [(1, 442.0), (2, 432.0)] {
        o.zacina(cislo, false);
        u.replaygain(None);
        hraj(&mut u, &akord(ladenie, 5 * FS as usize), 0);
        assert_eq!(o.ton_a(cislo), None, "ešte sa meria");
        hraj(&mut u, &akord(ladenie, 5 * FS as usize), 0);
        let a = o.ton_a(cislo).unwrap();
        assert!((f64::from(a) - ladenie).abs() < 0.5, "{a}");
        hraj(&mut u, &akord(ladenie, 12 * FS as usize), 0);
        assert!(u.format.as_ref().unwrap().ton.is_none(), "po istom výsledku sa už nemeria");
        assert_eq!(o.ton_a(cislo), Some(a));
    }
    assert_eq!(o.ton_a(1), None);
}

#[test]
fn vizualizer_len_ked_treba() {
    let (o, mut u) = nova(ZvukHudby::default());
    o.zacina(1, false);
    u.replaygain(None);
    let v = ton(440.0, 0.5, 0, FS as usize);
    hraj(&mut u, &v, 0);
    assert!(o.stlpce(1, i64::MAX).is_none() && u.format.as_ref().unwrap().spektrum.is_none());
    o.vizualizer(true);
    assert_eq!(hraj(&mut u, &v, 1_000_000_000), v, "zvuk sa nezmení");
    assert_eq!(o.zamok().spektra.len(), 30);
    assert!(o.stlpce(1, 900_000_000).is_none(), "ešte nezaznelo");
    assert!(o.stlpce(1, 1_200_000_000).unwrap()[19] > 100);
    let zostalo = o.zamok().spektra.len();
    assert!((22..=28).contains(&zostalo), "{zostalo}");
    // ďalšia skladba: stĺpce prvej už neplatia, jej vlastné čakajú na svoj čas
    o.zacina(2, false);
    u.replaygain(None);
    hraj(&mut u, &v, 0);
    assert!(o.stlpce(2, -1_000_000_000).is_some_and(|_| o.stlpce(2, -1_000_000_000).is_none()));
    assert!(o.stlpce(2, 500_000_000).is_some());
    o.vizualizer(false);
    hraj(&mut u, &v, 0);
    assert!(o.zamok().spektra.is_empty() && u.format.as_ref().unwrap().spektrum.is_none());
}

#[test]
fn iny_format_uprostred() {
    let (_, mut u) = nova(ZvukHudby { vyrovnat: true, ladenie: true });
    u.replaygain(Some(&rg(0.0, 0.5, None)));
    for (fs, r) in [
        (48_000, RozlozenieKanalov::S5_1),
        (44_100, RozlozenieKanalov::MONO),
        (96_000, RozlozenieKanalov::STEREO),
    ] {
        for _ in 0..40 {
            let mut b = BlokZvuku::f32(fs, r);
            b.ramcov = 4096;
            b.vzorky =
                VzorkyZvuku::F32((0..b.kanalov()).flat_map(|k| vec![0.01 * (k + 1) as f32; 4096]).collect());
            u.uprav(&mut b);
            let VzorkyZvuku::F32(v) = &b.vzorky else { unreachable!() };
            assert_eq!(v.len(), 4096 * b.kanalov());
        }
        assert_eq!(u.oneskorenie_ramcov(), UpravaLyry::oneskorenie(fs));
    }
    u.uprav(&mut BlokZvuku::cele(48_000, RozlozenieKanalov::STEREO, 16));
}

/// Koľko procesora stojí minúta hudby pri jednotlivých voľbách:
/// `cargo test --release -p lyra-ladenie -- --ignored --nocapture cena_uprav`.
#[test]
#[ignore = "len výpis"]
fn cena_uprav() {
    let v = ton(300.0, 0.3, 0, 60 * FS as usize);
    let z = |vyrovnat, ladenie| ZvukHudby { vyrovnat, ladenie };
    for (meno, z, znacka, vizualizer, ton_a) in [
        ("nič", z(false, false), true, false, false),
        ("tón A (prvých 20 až 40 s)", z(false, false), true, false, true),
        ("vyrovnanie zo značky", z(true, false), true, false, false),
        ("vyrovnanie za behu", z(true, false), false, false, false),
        ("432 Hz a vyrovnanie", z(true, true), true, false, false),
        ("vizualizér", z(false, false), true, true, false),
    ] {
        let (o, mut u) = nova(z);
        o.vizualizer(vizualizer);
        u.replaygain(znacka.then_some(&rg(-6.0, 0.9, None)));
        hraj(&mut u, &v[..9_600], 0);
        if !ton_a && let Some(f) = &mut u.format {
            f.ton = None;
        }
        let od = std::time::Instant::now();
        hraj(&mut u, &v, 0);
        println!("{meno}: {:.3} % jedného jadra", od.elapsed().as_secs_f64() / 60.0 * 100.0);
    }
}
