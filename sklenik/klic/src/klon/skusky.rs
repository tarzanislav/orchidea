//! Skúšky klonu H318: obraz disku v súbore (riedky súbor) ako zdroj aj cieľ, výber cieľa na vymyslenom strome
//! `/sys`, prerušenie uprostred, pokazená kópia, šetrné overenie, automat otázok.

use super::*;
use sklenik_korene::oddiel::SuborNaOddiel;
use std::fs::{File, OpenOptions};
use std::path::PathBuf;

const GIB: u64 = 1 << 30;

fn priecinok(meno: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("klic-h318-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Riedky súbor danej veľkosti (obraz disku).
fn obraz(p: &Path, bajtov: u64) -> File {
    let f = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(p).unwrap();
    f.set_len(bajtov).unwrap();
    f
}

/// Obsah súboru podľa cesty (deterministický).
fn obsah(cesta: &str, dlzka: u64) -> Vec<u8> {
    let mut x =
        cesta.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    (0..dlzka)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

const PODPIS: u32 = 0x5EED_1318;
const ZVAZOK1: u32 = 0x1111_2222;
const ZVAZOK2: u32 = 0x3333_4444;

/// Zdroj ako karta ORCHIDEA: zavádzač v prvých 4 MiB, oddiel 1 FAT32 (`prvy` sektorov) a nanajvýš oddiel 2 FAT32.
fn zdroj(f: &mut File, bajtov: u64, prvy: u32, subory1: &[(&str, u64)], subory2: Option<&[(&str, u64)]>) {
    let mut mbr = [0u8; 512];
    for (i, b) in mbr[..440].iter_mut().enumerate() {
        *b = (i * 7 + 3) as u8;
    }
    mbr[440..444].copy_from_slice(&PODPIS.to_le_bytes());
    let e = &mut mbr[446..462];
    e[0] = 0x80;
    e[1..4].copy_from_slice(&[0x01, 0x02, 0x03]);
    e[4] = 0x0C;
    e[5..8].copy_from_slice(&[0x04, 0x05, 0x06]);
    e[8..12].copy_from_slice(&PRVY_OD.to_le_bytes());
    e[12..16].copy_from_slice(&prvy.to_le_bytes());
    mbr[510] = 0x55;
    mbr[511] = 0xAA;
    let z1 = Zaznam { typ: 0x0C, zaciatok: PRVY_OD, dlzka: prvy };
    let f1 = oddiel::rozvrh(u64::from(prvy), PRVY_OD).unwrap();
    oddiel::naformatuj(f, u64::from(PRVY_OD) * SEKTOR, &f1, ZVAZOK1, b"BOOT       ").unwrap();
    zapis(f, &z1, subory1);
    if let Some(s2) = subory2 {
        let z2 = oddiel::novy_oddiel(&mbr, bajtov / SEKTOR).unwrap();
        let f2 = oddiel::rozvrh(u64::from(z2.dlzka), z2.zaciatok).unwrap();
        oddiel::naformatuj(f, u64::from(z2.zaciatok) * SEKTOR, &f2, ZVAZOK2, oddiel::MENOVKA_KARTY).unwrap();
        zapis(f, &z2, s2);
        mbr = oddiel::s_oddielom(&mbr, z2);
    }
    zapis_na(f, 0, &mbr).unwrap();
    let zav: Vec<u8> = (0..(u64::from(PRVY_OD) - 1) * SEKTOR).map(|i| (i % 251) as u8).collect();
    zapis_na(f, SEKTOR, &zav).unwrap();
}

fn zapis(f: &mut File, z: &Zaznam, subory: &[(&str, u64)]) {
    let zoznam: Vec<SuborNaOddiel> =
        subory.iter().map(|(c, d)| SuborNaOddiel { cesta: c.to_string(), dlzka: *d, cas: None }).collect();
    oddiel::zapis_subory(f, z, 1_766_000_000, &zoznam, &mut |i, w| {
        w.write_all(&obsah(subory[i].0, subory[i].1))
    })
    .unwrap();
}

const PRVEHO: [(&str, u64); 5] = [
    ("SKLENIK.TXT", 211),
    ("initramfs8.cpio.gz", 3 << 20),
    ("dtb/meson-sm1-x96-max-plus.dtb", 51_234),
    ("aktualizacia/2026-12-18 05-30/klic", 1_234_567),
    ("s905_autoscript", 1_800),
];
const DRUHEHO: [(&str, u64); 5] = [
    ("ORCHIDEA/NASTAVENIA/S3/prihlasenie-1", 300),
    ("HYBRID/data.img", 16 << 20),
    ("jadro/a/amlogic/Image", 2 << 20),
    ("MERANIA/denník merania.txt", 9_999),
    ("prazdny.txt", 0),
];

/// Obsah súborov oddielu `z` na disku `d` (cesta → bajty).
fn subory_na<D: Read + Seek>(d: &mut D, z: &Zaznam) -> Vec<(String, Vec<u8>)> {
    let v = Zvazok::otvor(d, z).unwrap();
    v.subory(d)
        .unwrap()
        .into_iter()
        .map(|p| {
            let mut b = Vec::new();
            v.citaj_subor(d, &p, &mut b).unwrap();
            (p.cesta, b)
        })
        .collect()
}

fn mbr(d: &mut File) -> [Zaznam; 4] {
    oddiel::zaznamy(&oddiel::citaj_sektor(d, 0).unwrap()).unwrap()
}

/// **Celý klon na obraz disku v súbore** (karta „8 GB“): rozloženie 4 GiB + zvyšok, rovnaké súbory, menovky,
/// zavádzač a kód v sektore 0; priebeh po dávkach až po overenie.
#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
#[cfg_attr(windows, ignore = "NTFS: obraz disku 7–8 GiB by sa zapísal celý (nie riedky)")]
fn klon_na_obraz_v_subore() {
    let d = priecinok("klon");
    let mut z = obraz(&d.join("zdroj.img"), 6 * GIB + GIB / 2);
    zdroj(&mut z, 6 * GIB + GIB / 2, NOVA.prvy_sektorov, &PRVEHO, Some(&DRUHEHO));
    let ciel_b = 15_523_840 * SEKTOR; // skutočná „8 GB“ karta
    let mut c = obraz(&d.join("ciel.img"), ciel_b);
    // na cieli staré smeti (napr. iný systém) – po klone nesmú prekážať
    zapis_na(&mut c, 0, &[0xAB; 4096]).unwrap();
    let zd = rozober_zdroj(&mut z).unwrap();
    assert_eq!(zd.suborov(), 10);
    assert!(zd.vynechane.is_empty());
    let mut volania: Vec<(Faza, u64)> = Vec::new();
    let r = klonuj(&mut z, &zd, &mut c, ciel_b / SEKTOR, 1_766_050_000, &mut |f, h| {
        volania.push((f, h));
        Ok(())
    })
    .unwrap();
    assert_eq!(r.suborov, 10);
    assert_eq!(r.bajtov, PRVEHO.iter().chain(&DRUHEHO).map(|x| x.1).sum::<u64>());
    // rozloženie
    let t = mbr(&mut c);
    assert_eq!(t[0], Zaznam { typ: 0x0C, zaciatok: 8192, dlzka: 8_388_608 });
    assert_eq!(t[1].zaciatok, 8_396_800);
    assert_eq!(u64::from(t[1].zaciatok + t[1].dlzka), 15_523_840 / 8192 * 8192);
    assert_eq!((t[2], t[3]), (Zaznam::default(), Zaznam::default()));
    assert!(je_platny(&mut c));
    // sektor 0: kód zavádzača, podpis disku, záznam 1. oddielu zdroja bajt po bajte (rovnaká generácia)
    let (s0z, s0c) = (oddiel::citaj_sektor(&mut z, 0).unwrap(), oddiel::citaj_sektor(&mut c, 0).unwrap());
    assert_eq!(s0z[..462], s0c[..462]);
    // zavádzač v prvých 4 MiB
    let mut a = vec![0u8; 4 << 20];
    let mut b = vec![0u8; 4 << 20];
    citaj_na(&mut z, 0, &mut a).unwrap();
    citaj_na(&mut c, 0, &mut b).unwrap();
    assert_eq!(a[512..], b[512..]);
    // súbory a ich obsah
    let zt = mbr(&mut z);
    assert_eq!(subory_na(&mut c, &t[0]), subory_na(&mut z, &zt[0]));
    assert_eq!(subory_na(&mut c, &t[1]), subory_na(&mut z, &zt[1]));
    // totožnosť (podpis disku a číslo zväzku) ako originál; menovky
    assert_eq!(totoznost(&mut c), totoznost(&mut z));
    assert_eq!(totoznost(&mut c), Some(Totoznost { podpis: PODPIS, zvazok: ZVAZOK1 }));
    let bs2 = oddiel::citaj_sektor(&mut c, u64::from(t[1].zaciatok)).unwrap();
    assert_eq!(&bs2[67..71], &ZVAZOK2.to_le_bytes());
    assert_eq!(&bs2[71..82], oddiel::MENOVKA_KARTY);
    // priebeh: dávky zápisu oboch oddielov, overenie, tabuľka nakoniec
    assert!(volania.iter().any(|(f, _)| *f == Faza::Druhy), "{volania:?}");
    assert!(volania.iter().any(|(f, _)| *f == Faza::Kontrola), "{volania:?}");
    assert_eq!(volania.last().map(|x| x.0), Some(Faza::Tabulka));
    assert!(volania.windows(2).all(|w| w[0].1 <= w[1].1), "priebeh neklesá");
    // rovnaký zdroj = rovnaký súčet
    let mut c2 = obraz(&d.join("ciel2.img"), 8 * GIB);
    let r2 = klonuj(&mut z, &zd, &mut c2, 8 * GIB / SEKTOR, 1_766_050_000, &mut |_, _| Ok(())).unwrap();
    assert_eq!(r.sucet, r2.sucet);
    let _ = std::fs::remove_dir_all(&d);
}

/// **Prerušenie uprostred** (zastavenie, prehriatie, výpadok): disk ostane neplatný – sektor 0 nulový, žiadna
/// tabuľka oddielov ani totožnosť karty.
#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
#[cfg_attr(windows, ignore = "NTFS: obraz disku 7–8 GiB by sa zapísal celý (nie riedky)")]
fn prerusenie_uprostred_necha_neplatny_disk() {
    let d = priecinok("prerusenie");
    let mut z = obraz(&d.join("zdroj.img"), 6 * GIB + GIB / 2);
    zdroj(&mut z, 6 * GIB + GIB / 2, NOVA.prvy_sektorov, &PRVEHO, Some(&DRUHEHO));
    let zd = rozober_zdroj(&mut z).unwrap();
    // cieľ je predtým platná karta (napr. starý klon) – po prerušení už nesmie byť platná
    let mut c = obraz(&d.join("ciel.img"), 8 * GIB);
    klonuj(&mut z, &zd, &mut c, 8 * GIB / SEKTOR, 1, &mut |_, _| Ok(())).unwrap();
    assert!(je_platny(&mut c));
    let e = klonuj(&mut z, &zd, &mut c, 8 * GIB / SEKTOR, 1, &mut |f, _| {
        if f == Faza::Druhy { Err(io::Error::new(io::ErrorKind::Interrupted, "zrušené")) } else { Ok(()) }
    })
    .unwrap_err();
    assert!(e.contains("prerušené"), "{e}");
    assert_eq!(oddiel::citaj_sektor(&mut c, 0).unwrap(), [0u8; 512]);
    assert!(!je_platny(&mut c));
    assert_eq!(totoznost(&mut c), None);
    let _ = std::fs::remove_dir_all(&d);
}

/// Cieľ, ktorý pri zápise pokazí jeden bajt v dátach 2. oddielu (zlá pamäť flash) – kontrolný súčet to odhalí a disk
/// ostane neplatný.
struct Pokazeny {
    f: File,
    od: u64,
    pokazene: bool,
}

impl Read for Pokazeny {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.f.read(b)
    }
}
impl Seek for Pokazeny {
    fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
        self.f.seek(p)
    }
}
impl Write for Pokazeny {
    fn write(&mut self, d: &[u8]) -> io::Result<usize> {
        let poz = self.f.stream_position()?;
        if !self.pokazene && poz >= self.od && d.len() >= 1 << 20 {
            self.pokazene = true;
            let mut x = d.to_vec();
            x[1000] ^= 0x01;
            self.f.write_all(&x)?;
            return Ok(d.len());
        }
        self.f.write(d)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.f.flush()
    }
}

#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
#[cfg_attr(windows, ignore = "NTFS: obraz disku 7–8 GiB by sa zapísal celý (nie riedky)")]
fn pokazena_kopia_sa_odhali() {
    let d = priecinok("pokazena");
    let mut z = obraz(&d.join("zdroj.img"), 6 * GIB + GIB / 2);
    zdroj(&mut z, 6 * GIB + GIB / 2, NOVA.prvy_sektorov, &PRVEHO, Some(&DRUHEHO));
    let zd = rozober_zdroj(&mut z).unwrap();
    // dáta 2. oddielu: za jeho tabuľkami FAT
    let f2 =
        oddiel::rozvrh(u64::from(naplanuj(0x0C, 8 * GIB / SEKTOR).unwrap().p2.dlzka), 8_396_800).unwrap();
    let od = (8_396_800 + u64::from(f2.data())) * SEKTOR;
    let mut c = Pokazeny { f: obraz(&d.join("ciel.img"), 8 * GIB), od, pokazene: false };
    let e = klonuj(&mut z, &zd, &mut c, 8 * GIB / SEKTOR, 1, &mut |_, _| Ok(())).unwrap_err();
    assert!(c.pokazene);
    assert!(e.contains("kontrolný súčet"), "{e}");
    assert!(!je_platny(&mut c.f));
    let _ = std::fs::remove_dir_all(&d);
}

/// Stará karta (1. oddiel 1 GiB, A19) aj karta bez 2. oddielu – kópia má vždy 1. oddiel 4 GiB a 2. oddiel cez zvyšok.
#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
#[cfg_attr(windows, ignore = "NTFS: obraz disku 7–8 GiB by sa zapísal celý (nie riedky)")]
fn stara_karta_a_bez_druheho_oddielu() {
    let d = priecinok("stara");
    let mut z = obraz(&d.join("zdroj.img"), 4 * GIB);
    zdroj(&mut z, 4 * GIB, 2_097_152, &PRVEHO, Some(&DRUHEHO[..2]));
    let zd = rozober_zdroj(&mut z).unwrap();
    let mut c = obraz(&d.join("ciel.img"), 8 * GIB);
    klonuj(&mut z, &zd, &mut c, 8 * GIB / SEKTOR, 1, &mut |_, _| Ok(())).unwrap();
    let t = mbr(&mut c);
    assert_eq!(t[0].dlzka, NOVA.prvy_sektorov, "1. oddiel 4 GiB aj zo starej karty");
    let s0 = oddiel::citaj_sektor(&mut c, 0).unwrap();
    assert_eq!(s0[446], 0x80, "príznak zavedenia ostal");
    assert_eq!(&s0[447..450], &[0xFE, 0xFF, 0xFF], "CHS mimo rozsahu – platí LBA");
    assert_eq!(subory_na(&mut c, &t[1]).len(), 2);
    // bez 2. oddielu: kópia má prázdny 2. oddiel ORCHIDEA
    let mut z2 = obraz(&d.join("zdroj2.img"), 4 * GIB + GIB / 2);
    zdroj(&mut z2, 4 * GIB + GIB / 2, NOVA.prvy_sektorov, &PRVEHO[..2], None);
    let zd2 = rozober_zdroj(&mut z2).unwrap();
    assert!(zd2.p2.is_none());
    let mut c2 = obraz(&d.join("ciel2.img"), 8 * GIB);
    klonuj(&mut z2, &zd2, &mut c2, 8 * GIB / SEKTOR, 1, &mut |_, _| Ok(())).unwrap();
    let t2 = mbr(&mut c2);
    assert!(subory_na(&mut c2, &t2[1]).is_empty());
    let bs = oddiel::citaj_sektor(&mut c2, u64::from(t2[1].zaciatok)).unwrap();
    assert!(oddiel::je_nas_zvazok(&bs));
    // malý cieľ: nič sa nezapíše
    let mut maly = obraz(&d.join("maly.img"), 4 * GIB);
    let e = klonuj(&mut z2, &zd2, &mut maly, 4 * GIB / SEKTOR, 1, &mut |_, _| Ok(())).unwrap_err();
    assert!(e.contains("aspoň"), "{e}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn plan_a_najmensia_karta() {
    assert_eq!(najmensi_ciel(), 6148 << 20);
    let p = naplanuj(0x0C, 15_523_840).unwrap();
    assert_eq!(p.p1, Zaznam { typ: 0x0C, zaciatok: 8192, dlzka: 8_388_608 });
    assert_eq!(p.p2.zaciatok, 8_396_800);
    assert_eq!(p.p2.dlzka % 8192, 0);
    assert!(naplanuj(0x0C, (6148 << 20) / SEKTOR).is_ok());
    assert!(naplanuj(0x0C, (6148 << 20) / SEKTOR - 1).is_err());
    // MBR najviac 2 TiB
    let velky = naplanuj(0x0C, 8 << 32).unwrap();
    assert!(u64::from(velky.p2.zaciatok) + u64::from(velky.p2.dlzka) <= 1 << 32);
}

/// H434: kópia na kľúč 64 GB – oddiel 2 má 8 GiB a za ním ostane nepridelené miesto pre budúci MEDIA (H432); keď
/// údaje 2. oddielu zdroja potrebujú viac, oddiel 2 kópie je aspoň taký; karta „8 GB“ celý zvyšok ako doteraz.
#[test]
fn h434_plan_s_rezervou() {
    let p = naplanuj(0x0C, 64_000_000_000 / SEKTOR).unwrap();
    assert_eq!(u64::from(p.p2.dlzka), oddiel::STROP_DRUHEHO);
    let n = oddiel::sektorov_pre_subory([12 * GIB]);
    let v = naplanuj_pre(0x0C, 64_000_000_000 / SEKTOR, n).unwrap();
    assert!(u64::from(v.p2.dlzka) >= n && v.p2.dlzka.is_multiple_of(8192));
    let maly = naplanuj(0x0C, 15_523_840).unwrap();
    assert_eq!(u64::from(maly.p2.zaciatok) + u64::from(maly.p2.dlzka), 15_523_840 / 8192 * 8192);
}

/// Vymyslený strom `/sys`: disk `meno` s cestou zariadenia `cesta` (pod `sys/devices`).
#[cfg(unix)]
fn disk_sys(koren: &Path, meno: &str, cesta: &str, sektorov: u64, ro: bool, druh: &str, model: &str) {
    let zar = koren.join("sys/devices").join(cesta).join("block").join(meno);
    std::fs::create_dir_all(zar.join("device")).unwrap();
    std::fs::write(zar.join("size"), format!("{sektorov}\n")).unwrap();
    std::fs::write(zar.join("ro"), if ro { "1\n" } else { "0\n" }).unwrap();
    std::fs::write(zar.join("device/model"), format!("{model}\n")).unwrap();
    std::fs::write(zar.join("device/vendor"), "Vyrobca\n").unwrap();
    if !druh.is_empty() {
        std::fs::write(zar.join("device/type"), druh).unwrap();
    }
    std::fs::create_dir_all(koren.join("sys/block")).unwrap();
    std::os::unix::fs::symlink(&zar, koren.join("sys/block").join(meno)).unwrap();
}

/// **Výber cieľa:** eMMC, karta v slote, spúšťací, pripojený, nie-USB, len na čítanie, prázdna čítačka a malý
/// disk sa nikdy nedajú zvoliť; vhodný je len nový USB disk ≥ 6148 MiB.
#[test]
#[cfg(unix)]
fn vyber_ciela_nikdy_emmc_ani_spustaci() {
    let k = priecinok("sys");
    let usb = |n: &str| {
        format!("platform/soc/ffe09000.usb/usb1/1-1/1-1.{n}/1-1.{n}:1.0/host{n}/target{n}:0:0/{n}:0:0:0")
    };
    let osem = 15_523_840;
    disk_sys(
        &k,
        "mmcblk0",
        "platform/soc/ffe05000.sd/mmc_host/mmc0/mmc0:aaaa",
        osem * 4,
        false,
        "SD",
        "SD64G",
    );
    disk_sys(
        &k,
        "mmcblk1",
        "platform/soc/ffe07000.mmc/mmc_host/mmc1/mmc1:0001",
        osem * 2,
        false,
        "MMC",
        "8GTF4R",
    );
    disk_sys(&k, "mmcblk1boot0", "platform/soc/ffe07000.mmc/mmc_host/mmc1/mmc1:0001", 8192, true, "MMC", "x");
    disk_sys(&k, "sda", &usb("1"), osem * 2, false, "", "Spustaci");
    disk_sys(&k, "sdb", &usb("2"), osem * 4, false, "", "Ultra");
    disk_sys(&k, "sdc", "platform/soc/ata1/host9/target9:0:0/9:0:0:0", osem * 8, false, "", "SATA");
    disk_sys(&k, "sdd", &usb("3"), osem * 2, false, "", "Filmy");
    disk_sys(&k, "sde", &usb("4"), osem * 2, true, "", "Zamknuta");
    disk_sys(&k, "sdf", &usb("5"), 0, false, "", "Citacka");
    disk_sys(&k, "sdg", &usb("6"), 7_800_000, false, "", "Maly");
    disk_sys(&k, "loop0", "virtual/block", osem, false, "", "");
    let mounts = "/dev/sdd1 /run/usb vfat ro 0 0\n/dev/mmcblk0p2 /run/karta vfat rw 0 0\n";
    let v = disky(&k);
    let mena: Vec<&str> = v.iter().map(|d| d.meno.as_str()).collect();
    assert_eq!(
        mena,
        ["mmcblk0", "mmcblk1", "sda", "sdb", "sdc", "sdd", "sde", "sdf", "sdg"],
        "bez boot0 a loop"
    );
    let posudky: Vec<(&str, Result<(), Vylucenie>)> =
        v.iter().map(|d| (d.meno.as_str(), posud(d, Some("/dev/sda"), mounts))).collect();
    assert_eq!(
        posudky,
        [
            ("mmcblk0", Err(Vylucenie::Vstavana)),
            ("mmcblk1", Err(Vylucenie::Vstavana)),
            ("sda", Err(Vylucenie::Spustaci)),
            ("sdb", Ok(())),
            ("sdc", Err(Vylucenie::NieJeUsb)),
            ("sdd", Err(Vylucenie::Pripojeny)),
            ("sde", Err(Vylucenie::LenCitanie)),
            ("sdf", Err(Vylucenie::Prazdny)),
            ("sdg", Err(Vylucenie::Maly)),
        ]
    );
    let sdb = &v[3];
    assert!(sdb.usb);
    assert_eq!(sdb.popis, "Vyrobca Ultra");
    assert_eq!(sdb.bajtov, osem * 4 * SEKTOR);
    // eMMC sa nedá zvoliť ani keby sa ohlásila iným menom (druh MMC)
    let mut emmc = v[1].clone();
    emmc.meno = "sdz".into();
    emmc.usb = true;
    assert_eq!(posud(&emmc, None, ""), Err(Vylucenie::Vstavana));
    // krabička z karty (01, RPi): sda je vhodný
    assert_eq!(posud(&v[2], Some("mmcblk0"), mounts), Ok(()));
    // H477: len USB 8–256 GB – externý disk 500 GB nikdy
    let mut velky = v[3].clone();
    velky.bajtov = 500_000_000_000;
    assert_eq!(posud(&velky, Some("sda"), mounts), Err(Vylucenie::Velky));
    velky.bajtov = 256_060_514_304;
    assert_eq!(posud(&velky, Some("sda"), mounts), Ok(()), "kľúč 256 GB áno");
    let _ = std::fs::remove_dir_all(&k);
}

#[test]
fn pripojene_oddiely() {
    let m = "/dev/sda1 /a vfat rw 0 0\n/dev/mmcblk0p2 /b vfat rw 0 0\nproc /proc proc rw 0 0\n";
    assert!(pripojeny("sda", m));
    assert!(!pripojeny("sdaa", m));
    assert!(!pripojeny("sdb", m));
    assert!(pripojeny("mmcblk0", m));
    assert!(!pripojeny("mmcblk1", m));
    assert!(pripojeny("sdb", "/dev/sdb /x ext4 rw 0 0\n"), "celý disk bez oddielov");
}

/// Disk, ktorý hlási `hlasena`, ale má len dĺžku súboru – adresy za ňou sa „zabalia“ na začiatok.
struct Falosny {
    f: File,
    skutocna: u64,
    hlasena: u64,
    poz: u64,
    len_citanie: bool,
}

impl Seek for Falosny {
    fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
        self.poz = match p {
            SeekFrom::Start(x) => x,
            SeekFrom::End(x) => (self.hlasena as i64 + x) as u64,
            SeekFrom::Current(x) => (self.poz as i64 + x) as u64,
        };
        Ok(self.poz)
    }
}
impl Read for Falosny {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = b.len().min((self.skutocna - self.poz % self.skutocna) as usize);
        self.f.seek(SeekFrom::Start(self.poz % self.skutocna))?;
        let n = self.f.read(&mut b[..n])?;
        self.poz += n as u64;
        Ok(n)
    }
}
impl Write for Falosny {
    fn write(&mut self, d: &[u8]) -> io::Result<usize> {
        if self.len_citanie {
            return Err(io::Error::from_raw_os_error(30));
        }
        let n = d.len().min((self.skutocna - self.poz % self.skutocna) as usize);
        self.f.seek(SeekFrom::Start(self.poz % self.skutocna))?;
        let n = self.f.write(&d[..n])?;
        self.poz += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.f.flush()
    }
}

/// **Šetrné overenie:** pravý disk – kapacita skutočná, zapisovateľný, rýchlosti, obsah sa nezmení; falošný disk
/// (hlási 8 GiB, má 1 GiB) – falošná kapacita; disk len na čítanie – nevhodný.
#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
#[cfg_attr(windows, ignore = "NTFS: obraz disku 7–8 GiB by sa zapísal celý (nie riedky)")]
fn setrne_overenie_disku() {
    let d = priecinok("overenie");
    let velkost = 7 * GIB;
    let mut f = obraz(&d.join("pravy.img"), velkost);
    // obsah pred overením na miestach, ktoré skúška používa (začiatok, stred, koniec, mocniny dvoch)
    let body = skuska::body_skusky(0, velkost, BLOK_SKUSKY, MIEST_SKUSKY as u64);
    for (i, &m) in body.iter().enumerate().step_by(7) {
        zapis_na(&mut f, m, &obsah(&format!("b{i}"), 4096)).unwrap();
    }
    let stred = velkost / 2 / (4 * MIB) * (4 * MIB);
    zapis_na(&mut f, stred, &obsah("stred", MERANIE)).unwrap();
    let mut volania = 0;
    let o = over(&mut f, velkost, 42, &mut |p| {
        assert!(p <= 1000);
        volania += 1;
        true
    })
    .unwrap();
    assert!(volania > 100);
    assert_eq!((o.zapis, o.falosna, o.zlych, o.skutocna), ("ano", false, 0, velkost));
    assert!(o.zapis_mbs > 0.0 && o.citanie_mbs > 0.0);
    assert_eq!(nevhodny(&o, 300 << 20), None);
    assert_eq!(nevhodny(&o, 4 * GIB), Some("nezmesti"));
    for (i, &m) in body.iter().enumerate() {
        let mut b = vec![0u8; 4096];
        citaj_na(&mut f, m, &mut b).unwrap();
        let ocak = if i % 7 == 0 { obsah(&format!("b{i}"), 4096) } else { vec![0u8; 4096] };
        assert!(b == ocak || (m >= stred && m < stred + MERANIE), "obsah na {m} sa zmenil");
    }
    let mut b = vec![0u8; MERANIE as usize];
    citaj_na(&mut f, stred, &mut b).unwrap();
    assert!(b == obsah("stred", MERANIE), "oblasť merania zápisu sa vrátila");
    // falošný: hlási 8 GiB, má 1 GiB
    let mut fal = Falosny {
        f: obraz(&d.join("falosny.img"), GIB),
        skutocna: GIB,
        hlasena: 8 * GIB,
        poz: 0,
        len_citanie: false,
    };
    let o = over(&mut fal, 8 * GIB, 7, &mut |_| true).unwrap();
    assert!(o.falosna, "{o:?}");
    assert!(o.skutocna <= GIB);
    assert_eq!(nevhodny(&o, 1), Some("falosna"));
    // len na čítanie
    fal.len_citanie = true;
    let o = over(&mut fal, 8 * GIB, 7, &mut |_| true).unwrap();
    assert_eq!(o.zapis, "len_citanie");
    assert_eq!(nevhodny(&o, 1), Some("len_citanie"));
    // zrušenie
    let mut f2 = obraz(&d.join("zrus.img"), velkost);
    let e = over(&mut f2, velkost, 1, &mut |p| p < 300).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::Interrupted);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn sektor_nula_zachova_kod_zavadzaca() {
    let mut z = [0u8; 512];
    z[..446].iter_mut().enumerate().for_each(|(i, b)| *b = i as u8);
    z[446..462].copy_from_slice(&[0x80, 1, 2, 3, 0x0C, 4, 5, 6, 0, 0x20, 0, 0, 0, 0, 0x80, 0]);
    z[510] = 0x55;
    z[511] = 0xAA;
    let p = naplanuj(0x0C, 15_523_840).unwrap();
    let s = sektor_nula(&z, &p);
    assert_eq!(s[..462], z[..462], "rovnaký 1. oddiel – záznam bajt po bajte");
    let t = oddiel::zaznamy(&s).unwrap();
    assert_eq!(t[1], p.p2);
    assert_eq!((t[2], t[3]), (Zaznam::default(), Zaznam::default()));
}

#[test]
fn tempo_teplo_a_pomaly_kluc() {
    let t0 = Instant::now();
    let mut t = Tempo::default();
    assert_eq!(t.po_davke(Some(62.0), Some(55.0), Some(20.0), t0), None);
    assert_eq!(t.po_davke(Some(63.0), Some(55.0), Some(20.0), t0), Some(Pauza::Teplo));
    assert!(!t.moze_pokracovat(Some(60.0), Some(55.0)));
    assert!(t.moze_pokracovat(Some(58.0), Some(55.0)));
    // bez strážcu cieľ 60 °C
    assert_eq!(t.po_davke(Some(67.9), None, None, t0), None);
    assert_eq!(t.po_davke(Some(68.0), None, None, t0), Some(Pauza::Teplo));
    // kľúč: základ zo 4 dávok, potom 2 dávky pod tretinou → pauza, ďalšia najskôr o 5 min
    let mut t = Tempo::default();
    for r in [20.0, 22.0, 18.0, 21.0, 19.0] {
        assert_eq!(t.po_davke(Some(40.0), Some(55.0), Some(r), t0), None);
    }
    assert_eq!(t.po_davke(None, None, Some(5.0), t0), None);
    assert_eq!(t.po_davke(None, None, Some(5.0), t0), Some(Pauza::Kluc));
    assert_eq!(t.po_davke(None, None, Some(5.0), t0 + Duration::from_secs(60)), None);
    assert_eq!(t.po_davke(None, None, Some(5.0), t0 + Duration::from_secs(61)), None);
    assert_eq!(t.po_davke(None, None, Some(5.0), t0 + Duration::from_secs(400)), Some(Pauza::Kluc));
    assert_eq!(z_rozpoctu("vlakna=4\nciel=55\nteplota=48.2\n", "teplota"), Some(48.2));
    assert_eq!(z_rozpoctu("ciel=55\n", "ciel"), Some(55.0));
}

// ---------------------------------------------------------------- automat (H477)

fn usb(meno: &str, gb: u64) -> Disk {
    Disk {
        meno: meno.into(),
        bajtov: gb * 1_000_000_000,
        popis: "SanDisk Ultra".into(),
        usb: true,
        len_citanie: false,
        druh: String::new(),
        odtlacok: None,
    }
}

fn riadky(v: &[Vystup]) -> Vec<String> {
    v.iter()
        .filter_map(|x| match x {
            Vystup::Domovu(r) => Some(r.clone()),
            _ => None,
        })
        .collect()
}

fn dennik(v: &[Vystup]) -> Vec<String> {
    v.iter()
        .filter_map(|x| match x {
            Vystup::Dennik(r) => Some(r.clone()),
            _ => None,
        })
        .collect()
}

fn prikazy(v: &[Vystup]) -> Vec<Prikaz> {
    v.iter()
        .filter_map(|x| match x {
            Vystup::Prikaz(p) => Some(p.clone()),
            _ => None,
        })
        .collect()
}

fn otazka(v: &[Vystup]) -> crate::otazka::PrijataOtazka {
    let r = riadky(v);
    let Some(crate::otazka::RiadokOtazky::Otazka(o)) = r.last().and_then(|r| crate::otazka::z_riadku(r))
    else {
        panic!("bez otázky: {v:?}")
    };
    o
}

fn dobre() -> Overenie {
    Overenie {
        hlasena: 32_000_000_000,
        skutocna: 32_000_000_000,
        falosna: false,
        zlych: 0,
        zapis: "ano",
        zapis_mbs: 15.0,
        citanie_mbs: 40.0,
    }
}

fn vypis_s_fotkami() -> vypis::Vypis {
    vypis::Vypis {
        odtlacok: 0xABCD_1234,
        oddiely: vec![vypis::OddielVypisu {
            cislo: 1,
            druh: "FAT32",
            bajtov: 32_000_000_000,
            menovka: "DOVOLENKA".into(),
            suborov: Some(812),
            obsadene: Some(9_000_000_000),
            polozky: vec!["DCIM".into(), "Fotky".into()],
        }],
        uplny: true,
        ..vypis::Vypis::default()
    }
}

/// Zadá kód z otázky číslicami (od človeka); vráti výstupy poslednej číslice.
fn zadaj(a: &mut Automat, o: &crate::otazka::PrijataOtazka, kod: &str, t: Instant) -> Vec<Vystup> {
    let mut v = Vec::new();
    for c in kod.chars() {
        v = a.odpoved(o.id, &format!("{VOLBA_CISLICA}{c}"), true, t);
    }
    v
}

/// **H477 – nikdy sa neponúka sám:** zasunutý disk (aj prázdny) je len riadok denníka, aj po dlhom čakaní.
#[test]
fn h477_novy_disk_sa_nikdy_neponukne_sam() {
    let t0 = Instant::now();
    let s = |n: u64| t0 + Duration::from_secs(n);
    let mut a = Automat::novy(Some("/dev/sda"), t0);
    assert!(a.disky(vec![], t0).is_empty());
    let v = a.disky(vec![(usb("sdb", 32), Ok(())), (usb("sdc", 4), Err(Vylucenie::Maly))], s(1));
    assert!(riadky(&v).is_empty() && prikazy(&v).is_empty(), "{v:?}");
    let d = dennik(&v);
    assert!(d.iter().any(|r| r.contains("sdb") && r.contains("Nastaveniach")), "{d:?}");
    assert!(d.iter().any(|r| r.contains("sdc") && r.contains("maly")), "{d:?}");
    for n in 2..800 {
        assert!(a.krok(s(n), true).is_empty(), "po {n} s");
    }
    assert!(!a.aktivny());
}

/// **H477 – celá bezpečná cesta:** tlačidlo → výpis (len čítanie, žiadny príkaz) → kód 4 číslicami (robot nič, zlý
/// kód = nový kód) → odpočet 10 s → až potom prvý príkaz (overenie) → klon → hotovo.
#[test]
fn h477_cela_cesta_vypis_kod_odpocet() {
    let t0 = Instant::now();
    let s = |n: u64| t0 + Duration::from_secs(n);
    let mut a = Automat::novy(Some("/dev/sda"), t0).so_semenom(77);
    a.disky(vec![], t0);
    // robot (Hýfa) nič nespustí
    let v = a.z_nastaveni(vec![(usb("sdb", 32), Ok(()))], Some(vypis_s_fotkami()), false, s(1));
    assert!(riadky(&v).is_empty() && !a.aktivny());
    let v = a.z_nastaveni(
        vec![(usb("sda", 32), Err(Vylucenie::Spustaci)), (usb("sdb", 32), Ok(()))],
        Some(vypis_s_fotkami()),
        true,
        s(2),
    );
    assert!(prikazy(&v).is_empty(), "výpis nič nezapisuje");
    let d = dennik(&v).join("\n");
    assert!(
        d.contains("812 súborov") && !d.contains("DOVOLENKA") && !d.contains("DCIM"),
        "len štruktúra: {d}"
    );
    let o = otazka(&v);
    assert_eq!(o.druh, "kluc_vypis");
    assert_eq!((o.pole("o1_polozky"), o.pole("nosic")), (Some("DCIM/Fotky"), Some("kluc")));
    // Späť / Zrušiť = nič
    let mut b = Automat::novy(Some("sda"), t0);
    let ob = otazka(&b.z_nastaveni(vec![(usb("sdb", 32), Ok(()))], Some(vypis_s_fotkami()), true, s(2)));
    let v = b.odpoved(ob.id, "zrusit", false, s(3));
    assert!(prikazy(&v).is_empty() && !b.aktivny());
    // Ďalej → kód
    let v = a.odpoved(o.id, "pokracovat", true, s(3));
    assert!(prikazy(&v).is_empty());
    let o = otazka(&v);
    assert_eq!((o.druh.as_str(), o.pole("cislice"), o.cislo("zadane")), ("kluc_kod", Some("1"), Some(0)));
    let kod = o.pole("kod").unwrap().to_string();
    assert_eq!(kod.len(), CISLIC_KODU);
    assert!(kod.chars().all(|c| c.is_ascii_digit()));
    // robot nezadá číslicu
    let v = a.odpoved(o.id, &format!("{VOLBA_CISLICA}{}", &kod[..1]), false, s(4));
    assert!(riadky(&v).is_empty());
    // zlý kód → nový kód, nič sa nespustí
    let zly: String = kod.chars().map(|c| if c == '9' { '0' } else { '9' }).collect();
    let v = zadaj(&mut a, &o, &zly, s(5));
    assert!(prikazy(&v).is_empty());
    let o = otazka(&v);
    assert_eq!((o.druh.as_str(), o.cislo("zlych"), o.cislo("zadane")), ("kluc_kod", Some(1), Some(0)));
    let kod = o.pole("kod").unwrap().to_string();
    // čiastočne zadaný kód obnoví tú istú otázku
    let v = a.odpoved(o.id, &format!("{VOLBA_CISLICA}{}", &kod[..1]), true, s(6));
    let o2 = otazka(&v);
    assert_eq!((o2.id, o2.cislo("zadane")), (o.id, Some(1)));
    let v = zadaj(&mut a, &o, &kod[1..], s(7));
    assert!(prikazy(&v).is_empty(), "po kóde ešte nič – odpočet");
    let o = otazka(&v);
    assert_eq!((o.druh.as_str(), o.cislo("zostava")), ("kluc_odpocet", Some(10)));
    assert!(!a.pracuje());
    // odpočet beží – stále bez zápisu
    let v = a.krok(s(12), true);
    assert!(prikazy(&v).is_empty());
    assert_eq!(otazka(&v).cislo("zostava"), Some(5));
    // po 10 s prvý príkaz: overenie (s odtlačkom z výpisu)
    let v = a.krok(s(17), true);
    let mut ciel = usb("sdb", 32);
    ciel.odtlacok = Some(0xABCD_1234);
    assert_eq!(prikazy(&v), [Prikaz::Overit(ciel.clone())]);
    assert_eq!(otazka(&v).druh, "klon_overuje");
    assert!(a.pracuje());
    // vhodný disk → klon hneď (potvrdené už kódom)
    let v = a.sprava(Sprava::Overene(Ok((dobre(), 2_500_000_000))), s(30));
    assert_eq!(prikazy(&v), [Prikaz::Klonovat(ciel.clone())]);
    let o = otazka(&v);
    assert_eq!(o.druh, "klon_kopiruje");
    assert!(prikazy(&a.odpoved(o.id, "spat", true, s(31))).is_empty(), "Späť počas kopírovania nezastaví");
    let v = a.sprava(
        Sprava::Priebeh { faza: Faza::Druhy, promile: 500, teplota: Some(64.0), pauza: Some(Pauza::Teplo) },
        s(90),
    );
    assert!(dennik(&v).iter().any(|r| r.contains("pauza (teplo)")), "{v:?}");
    let r = Vysledok {
        suborov: 1234,
        bajtov: 2_500_000_000,
        vynechane: vec![],
        sucet: 0xDEAD_BEEF,
        plan: naplanuj(0x0C, 32_000_000_000 / 512).unwrap(),
    };
    let v = a.sprava(Sprava::Hotovo(Ok((r, 300))), s(330));
    let o = otazka(&v);
    assert_eq!((o.druh.as_str(), o.pole("nosic")), ("klon_hotovo", Some("kluc")));
    assert!(dennik(&v).iter().any(|r| r.contains("DEADBEEF")));
    let v = a.odpoved(o.id, "ok", false, s(340));
    assert_eq!(riadky(&v), [crate::otazka::riadok_zavri(o.id)]);
    assert!(!a.aktivny());
}

/// **H477:** Zrušiť počas odpočtu, tri zlé kódy, zmena diskov počas otázky a vytiahnutie počas zápisu.
#[test]
fn h477_zrusenie_zle_kody_zmena_a_vytiahnutie() {
    let t0 = Instant::now();
    let s = |n: u64| t0 + Duration::from_secs(n);
    let mut a = Automat::novy(Some("sda"), t0);
    a.disky(vec![], t0);
    let start = |a: &mut Automat, t: Instant| {
        let o = otazka(&a.z_nastaveni(vec![(usb("sdb", 16), Ok(()))], Some(vypis_s_fotkami()), true, t));
        otazka(&a.odpoved(o.id, "pokracovat", true, t))
    };
    // Zrušiť počas odpočtu
    let o = start(&mut a, s(1));
    let kod = o.pole("kod").unwrap().to_string();
    let o = otazka(&zadaj(&mut a, &o, &kod, s(2)));
    assert_eq!(o.druh, "kluc_odpocet");
    let v = a.odpoved(o.id, "zrusit", false, s(5));
    assert!(prikazy(&v).is_empty() && !a.aktivny());
    assert!(a.krok(s(20), true).is_empty(), "po zrušení odpočet nič nespustí");
    // tri zlé kódy
    let mut o = start(&mut a, s(30));
    for i in 0..NAJVIAC_ZLYCH {
        let kod = o.pole("kod").unwrap().to_string();
        let zly: String = kod.chars().map(|c| if c == '1' { '2' } else { '1' }).collect();
        let v = zadaj(&mut a, &o, &zly, s(31 + u64::from(i)));
        assert!(prikazy(&v).is_empty());
        if i + 1 < NAJVIAC_ZLYCH {
            o = otazka(&v);
        }
    }
    assert!(!a.aktivny());
    // zmena diskov počas otázky (pripojený ďalší disk) → koniec bez zápisu
    let o = start(&mut a, s(50));
    let v = a.disky(vec![(usb("sdb", 16), Ok(())), (usb("sdc", 16), Ok(()))], s(51));
    assert!(prikazy(&v).is_empty());
    let och = otazka(&v);
    assert_eq!((och.druh.as_str(), och.pole("dovod")), ("klon_chyba", Some("zmena")));
    assert!(a.odpoved(o.id, "ok", true, s(52)).is_empty(), "stará otázka už neplatí");
    a.odpoved(och.id, "ok", true, s(53));
    assert!(!a.aktivny());
    // vytiahnutie počas zápisu → stop
    a.disky(vec![(usb("sdb", 16), Ok(()))], s(59));
    let o = start(&mut a, s(60));
    let kod = o.pole("kod").unwrap().to_string();
    zadaj(&mut a, &o, &kod, s(61));
    a.krok(s(72), true);
    assert!(a.pracuje());
    let v = a.disky(vec![], s(80));
    assert_eq!(prikazy(&v), [Prikaz::Zrus]);
    let och = otazka(&v);
    assert_eq!(och.pole("dovod"), Some("odpojeny"));
    assert!(a.sprava(Sprava::Overene(Err("zrušené".into())), s(81)).is_empty(), "neskorá správa nič");
    // výmena za iný kľúč pod tým istým menom počas zápisu → stop
    a.odpoved(och.id, "ok", true, s(82));
    a.disky(vec![(usb("sdb", 16), Ok(()))], s(90));
    let o = start(&mut a, s(91));
    let kod = o.pole("kod").unwrap().to_string();
    zadaj(&mut a, &o, &kod, s(92));
    a.krok(s(103), true);
    a.sprava(Sprava::Overene(Ok((dobre(), 1_000_000_000))), s(110));
    let iny = Disk { popis: "Iný kľúč".into(), ..usb("sdb", 16) };
    let v = a.disky(vec![(iny, Ok(()))], s(120));
    assert_eq!(prikazy(&v), [Prikaz::Zrus]);
}

/// **H477:** nevhodný disk zistený až po potvrdení – kópia sa nezačne, disk sa nezmenil; žiadosť bez jediného
/// vhodného disku alebo bez výpisu nič neponúkne.
#[test]
fn h477_nevhodny_a_ziadny_disk() {
    let t0 = Instant::now();
    let s = |n: u64| t0 + Duration::from_secs(n);
    let mut a = Automat::novy(Some("mmcblk0"), t0);
    let o = otazka(&a.z_nastaveni(vec![(usb("sda", 16), Ok(()))], Some(vypis_s_fotkami()), true, s(1)));
    assert_eq!(o.pole("nosic"), Some("karta"), "01 a RPi štartujú z karty");
    let o = otazka(&a.odpoved(o.id, "pokracovat", true, s(2)));
    let kod = o.pole("kod").unwrap().to_string();
    zadaj(&mut a, &o, &kod, s(3));
    a.krok(s(14), true);
    let mut zle = dobre();
    zle.falosna = true;
    zle.skutocna = 4_000_000_000;
    let v = a.sprava(Sprava::Overene(Ok((zle, 1))), s(20));
    assert!(prikazy(&v).is_empty(), "nevhodný disk sa nekopíruje");
    let o = otazka(&v);
    assert_eq!((o.druh.as_str(), o.pole("dovod")), ("klon_vysledok", Some("falosna")));
    a.odpoved(o.id, "zavri", true, s(21));
    assert!(!a.aktivny());
    for (d, vypis, dovod) in [
        (vec![(usb("sda", 16), Ok(())), (usb("sdb", 16), Ok(()))], Some(vypis_s_fotkami()), "viac"),
        (vec![(usb("sdd", 4), Err(Vylucenie::Maly))], None, "ziadny"),
        (vec![(usb("sda", 16), Ok(()))], None, "necitatelny"),
    ] {
        let v = a.z_nastaveni(d, vypis, true, s(30));
        assert!(prikazy(&v).is_empty());
        let o = otazka(&v);
        assert_eq!((o.druh.as_str(), o.pole("dovod")), ("klon_ziadny", Some(dovod)));
        a.odpoved(o.id, "ok", true, s(31));
    }
    let mut b = Automat::novy(None, t0);
    let o = otazka(&b.z_nastaveni(vec![(usb("sdc", 32), Ok(()))], Some(vypis_s_fotkami()), true, s(1)));
    assert_eq!(o.pole("dovod"), Some("spustaci"));
}
