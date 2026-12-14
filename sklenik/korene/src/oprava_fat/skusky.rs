//! Skúšky úplnej kontroly a opravy FAT. Obrazy: FAT32 vlastným formátovačom a zapisovačom projektu
//! (`oddiel::naformatuj`, `oddiel::zapis_subory`), malé FAT12/16 podľa fatgen103; strom priečinkov s rozdrobenými
//! reťazami, dlhými menami VFAT a zmazanými záznamami. Poškodenia náhodne so stálym semienkom (vlastný generátor
//! `orchidea_jadro::nahoda`). Disk je riedky v pamäti (FAT32 má aspoň 260 MB, uloží sa len ~1 MB) – skúšky bežia
//! aj na ARMv6 s 512 MB a vo WebAssembly.

use super::*;
use crate::kontrola_fat;
use crate::oddiel::{self, SuborNaOddiel, Zaznam};
use orchidea_jadro::nahoda::Nahoda;
use std::collections::BTreeSet;

// ---------------------------------------------------------------- disk v pamäti

/// Riedky disk po sektoroch 512 B; pamätá si zapísané sektory.
#[derive(Clone, Default)]
struct Disk {
    sektory: BTreeMap<u64, Box<[u8; 512]>>,
    poz: u64,
    zapisane: BTreeSet<u64>,
    sektorov: u64,
}

impl Read for Disk {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let mut i = 0;
        while i < b.len() {
            let p = self.poz + i as u64;
            let (s, o) = (p / 512, (p % 512) as usize);
            let n = (512 - o).min(b.len() - i);
            match self.sektory.get(&s) {
                Some(x) => b[i..i + n].copy_from_slice(&x[o..o + n]),
                None => b[i..i + n].fill(0),
            }
            i += n;
        }
        self.poz += b.len() as u64;
        Ok(b.len())
    }
}

impl Write for Disk {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let mut i = 0;
        while i < b.len() {
            let p = self.poz + i as u64;
            let (s, o) = (p / 512, (p % 512) as usize);
            let n = (512 - o).min(b.len() - i);
            self.zapisane.insert(s);
            let kus = &b[i..i + n];
            if let Some(x) = self.sektory.get_mut(&s) {
                x[o..o + n].copy_from_slice(kus);
            } else if kus.iter().any(|&c| c != 0) {
                let mut x = Box::new([0u8; 512]);
                x[o..o + n].copy_from_slice(kus);
                self.sektory.insert(s, x);
            }
            i += n;
        }
        self.poz += b.len() as u64;
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Disk {
    fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
        self.poz = match p {
            SeekFrom::Start(n) => n,
            SeekFrom::Current(n) => self.poz.wrapping_add_signed(n),
            SeekFrom::End(n) => (self.sektorov * 512).wrapping_add_signed(n),
        };
        Ok(self.poz)
    }
}

impl Disk {
    fn citaj(&mut self, od: u64, n: usize) -> Vec<u8> {
        let mut b = vec![0u8; n];
        citaj_z(self, od, &mut b).unwrap();
        b
    }
    fn zapis(&mut self, od: u64, b: &[u8]) {
        zapis_do(self, od, b).unwrap();
    }
    fn geometria(&mut self) -> Geometria {
        let mut bs = [0u8; 512];
        citaj_z(self, 0, &mut bs).unwrap();
        Geometria::zo_sektora(&bs).unwrap()
    }
    fn zaznam(&mut self, posun: u64) -> [u8; 32] {
        let mut e = [0u8; 32];
        citaj_z(self, posun, &mut e).unwrap();
        e
    }
}

// ---------------------------------------------------------------- obrazy

/// 2. 12. 2026 v tvare dátumu FAT.
const DATUM: u16 = ((2026 - 1980) << 9) | (12 << 5) | 2;

/// FAT32 vlastným formátovačom projektu (R271).
fn fat32(sektorov: u64) -> Disk {
    let f = oddiel::rozvrh(sektorov, 0).unwrap();
    let mut d = Disk { sektorov, ..Default::default() };
    oddiel::naformatuj(&mut d, 0, &f, 0x0202_2026, oddiel::MENOVKA_KARTY).unwrap();
    d
}

/// Malý FAT12/16 podľa fatgen103 (1 vyhradený sektor, 2 kópie FAT, pevný koreňový priečinok s menovkou).
fn maly(sektorov: u32, na_klaster: u8, koren_zaznamov: u16) -> Disk {
    let koren_sektorov = (u32::from(koren_zaznamov) * 32).div_ceil(512);
    // fatgen103 s. 21: FATSz = (DskSize – (RsvdSecCnt + RootDirSectors)) / (256 × SecPerClus + NumFATs)
    let fat = (sektorov - 1 - koren_sektorov).div_ceil(256 * u32::from(na_klaster) + 2);
    let klastrov = (sektorov - 1 - 2 * fat - koren_sektorov) / u32::from(na_klaster);
    let fat16 = klastrov >= 4085;
    let mut bs = [0u8; 512];
    bs[0..3].copy_from_slice(&[0xEB, 0x3C, 0x90]);
    bs[3..11].copy_from_slice(b"ORCHIDEA");
    bs[11..13].copy_from_slice(&512u16.to_le_bytes());
    bs[13] = na_klaster;
    bs[14..16].copy_from_slice(&1u16.to_le_bytes());
    bs[16] = 2;
    bs[17..19].copy_from_slice(&koren_zaznamov.to_le_bytes());
    if sektorov < 0x1_0000 {
        bs[19..21].copy_from_slice(&(sektorov as u16).to_le_bytes());
    } else {
        bs[32..36].copy_from_slice(&sektorov.to_le_bytes());
    }
    bs[21] = 0xF8;
    bs[22..24].copy_from_slice(&(fat as u16).to_le_bytes());
    bs[24..26].copy_from_slice(&63u16.to_le_bytes());
    bs[26..28].copy_from_slice(&255u16.to_le_bytes());
    bs[36] = 0x80;
    bs[38] = 0x29;
    bs[39..43].copy_from_slice(&0x2026_1202u32.to_le_bytes());
    bs[43..54].copy_from_slice(oddiel::MENOVKA_KARTY);
    bs[54..62].copy_from_slice(if fat16 { b"FAT16   " } else { b"FAT12   " });
    bs[510] = 0x55;
    bs[511] = 0xAA;
    let mut d = Disk { sektorov: u64::from(sektorov), ..Default::default() };
    d.zapis(0, &bs);
    let zac: &[u8] = if fat16 { &[0xF8, 0xFF, 0xFF, 0xFF] } else { &[0xF8, 0xFF, 0xFF] };
    for k in 0..2 {
        d.zapis(u64::from(1 + k * fat) * 512, zac);
    }
    let mut e = [0u8; 32];
    e[..11].copy_from_slice(oddiel::MENOVKA_KARTY);
    e[11] = 0x08;
    e[24..26].copy_from_slice(&DATUM.to_le_bytes());
    d.zapis(u64::from(1 + 2 * fat) * 512, &e);
    d
}

fn fat12() -> Disk {
    // 4 MiB, 2 sektory na klaster → 4072 klastrov
    maly(8192, 2, 224)
}

fn fat16() -> Disk {
    // 16 MiB, 4 sektory na klaster → 8167 klastrov
    maly(32_768, 4, 512)
}

/// Súbor obrazu: záznam v priečinku, reťaz a veľkosť (ako ich zapísal tvorca obrazu).
#[derive(Clone, Debug)]
struct VzorSuboru {
    cesta: String,
    posun: u64,
    retaz: Vec<u64>,
}

/// Priečinok obrazu (koreň: `posun` None).
#[derive(Clone, Debug)]
struct VzorPriecinka {
    posun: Option<u64>,
    retaz: Vec<u64>,
    deti: usize,
}

struct Obraz {
    d: Disk,
    g: Geometria,
    subory: Vec<VzorSuboru>,
    priecinky: Vec<VzorPriecinka>,
    /// Voľné klastre na poškodenia (neobsadené, mimo stromu).
    volne: Vec<u64>,
    /// Všetky klastre, z ktorých sa prideľovalo (aj neskôr na poškodenia).
    rezervovane: BTreeSet<u64>,
}

fn nahodne(r: &mut Nahoda, n: u64) -> u64 {
    if n == 0 { 0 } else { r.dalsie() % n }
}

/// Záznamy dlhého mena VFAT (od posledného kúsku) pre krátke meno `kratke`.
fn dlhe_zaznamy(meno: &str, kratke: &[u8; 11]) -> Vec<[u8; 32]> {
    let u: Vec<u16> = meno.encode_utf16().collect();
    let kusov = u.len().div_ceil(13);
    let sucet = oddiel::sucet_mena(kratke);
    (0..kusov)
        .rev()
        .map(|k| {
            let mut e = [0u8; 32];
            e[0] = (k + 1) as u8 | if k + 1 == kusov { 0x40 } else { 0 };
            e[11] = 0x0F;
            e[13] = sucet;
            for (i, p) in [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30].into_iter().enumerate() {
                let j = k * 13 + i;
                let c = match j.cmp(&u.len()) {
                    std::cmp::Ordering::Less => u[j],
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 0xFFFF,
                };
                e[p..p + 2].copy_from_slice(&c.to_le_bytes());
            }
            e
        })
        .collect()
}

fn kratky_zaznam(kratke: &[u8; 11], attr: u8, klaster: u64, velkost: u64) -> [u8; 32] {
    let mut e = [0u8; 32];
    e[..11].copy_from_slice(kratke);
    e[11] = attr;
    e[16..18].copy_from_slice(&DATUM.to_le_bytes());
    e[18..20].copy_from_slice(&DATUM.to_le_bytes());
    e[20..22].copy_from_slice(&((klaster >> 16) as u16).to_le_bytes());
    e[24..26].copy_from_slice(&DATUM.to_le_bytes());
    e[26..28].copy_from_slice(&(klaster as u16).to_le_bytes());
    e[28..32].copy_from_slice(&(velkost as u32).to_le_bytes());
    e
}

/// Položka priečinka pri tvorbe obrazu.
struct Polozka {
    meno: String,
    kratke: [u8; 11],
    dlhe: bool,
    priecinok: Option<usize>,
    subor: Option<usize>,
}

/// Naplní čerstvý oddiel stromom: `priecinkov` podpriečinkov, `suborov` súborov s náhodnou veľkosťou
/// a náhodným obsahom (celé klastre), klastre náhodne rozhádzané (rozdrobené reťaze), dlhé mená s diakritikou,
/// zmazané záznamy. Obe kópie FAT a FSInfo sa zapíšu správne.
fn napln(mut d: Disk, r: &mut Nahoda, priecinkov: usize, suborov: usize) -> Obraz {
    let g = d.geometria();
    let cs = g.klaster_b();
    let mut fat = d.citaj(g.fat_od(0), g.fat_b() as usize);
    let mut volne: Vec<u64> =
        (2..g.klastrov + 2).filter(|&k| zaznam_fat(g.sirka, &fat, k) == 0).take(3000).collect();
    for i in (1..volne.len()).rev() {
        volne.swap(i, nahodne(r, i as u64 + 1) as usize);
    }
    // strom: priečinok 0 = koreň, rodič vždy skorší
    let rodic: Vec<usize> =
        (0..=priecinkov).map(|i| if i == 0 { 0 } else { nahodne(r, i as u64) as usize }).collect();
    let mut polozky: Vec<Vec<Polozka>> = (0..=priecinkov).map(|_| Vec::new()).collect();
    let mut cislo = 0u32;
    let mut meno = |r: &mut Nahoda, priecinok: bool| -> (String, [u8; 11], bool) {
        cislo += 1;
        let dlhe = nahodne(r, 2) == 0;
        let mut k = [b' '; 11];
        if dlhe {
            k[..8].copy_from_slice(format!("L{cislo:05}~1").as_bytes());
            let m = if priecinok {
                format!("Priečinok merania č. {cislo}")
            } else {
                format!("meranie č. {cislo} – záznam teploty.txt")
            };
            if !priecinok {
                k[8..].copy_from_slice(b"TXT");
            }
            (m, k, true)
        } else {
            let z = format!("{}{cislo:05}", if priecinok { "D" } else { "F" });
            k[..z.len()].copy_from_slice(z.as_bytes());
            if !priecinok {
                k[8..].copy_from_slice(b"TXT");
            }
            (kratke_meno(&k), k, false)
        }
    };
    for p in 1..=priecinkov {
        let (m, k, dlhe) = meno(r, true);
        polozky[rodic[p]].push(Polozka { meno: m, kratke: k, dlhe, priecinok: Some(p), subor: None });
    }
    let mut velkosti = Vec::new();
    for s in 0..suborov {
        let p = nahodne(r, priecinkov as u64 + 1) as usize;
        let (m, k, dlhe) = meno(r, false);
        polozky[p].push(Polozka { meno: m, kratke: k, dlhe, priecinok: None, subor: Some(s) });
        velkosti.push(match nahodne(r, 7) {
            0 => 0,
            1 => cs,
            2 => 2 * cs,
            3 => 1 + nahodne(r, cs),
            4 => cs + 1 + nahodne(r, 2 * cs),
            _ => 1 + nahodne(r, 5 * cs),
        });
    }
    let zaznamov_polozky =
        |x: &Polozka| if x.dlhe { x.meno.encode_utf16().count().div_ceil(13) + 1 } else { 1 };
    // pridelenie: súbory a podpriečinky; koreň FAT32 = klaster 2 (+ ďalšie, ak treba)
    let mut retaz_suboru = Vec::new();
    for &v in &velkosti {
        let n = v.div_ceil(cs) as usize;
        retaz_suboru.push((0..n).map(|_| volne.pop().unwrap()).collect::<Vec<u64>>());
    }
    let zmazanych: Vec<usize> = (0..=priecinkov).map(|_| nahodne(r, 3) as usize).collect();
    let mut retaz_priecinka: Vec<Vec<u64>> = Vec::new();
    for p in 0..=priecinkov {
        let zaznamov = polozky[p].iter().map(zaznamov_polozky).sum::<usize>()
            + 2 * zmazanych[p]
            + if p == 0 { 1 } else { 2 };
        let klastrov = (zaznamov as u64 * 32).div_ceil(cs).max(1) as usize;
        if p == 0 && g.sirka != 32 {
            assert!(zaznamov as u64 <= g.koren_zaznamov, "koreň FAT12/16 je malý");
            retaz_priecinka.push(Vec::new());
        } else if p == 0 {
            let mut v = vec![g.koren_klaster];
            v.extend((1..klastrov).map(|_| volne.pop().unwrap()));
            retaz_priecinka.push(v);
        } else {
            retaz_priecinka.push((0..klastrov).map(|_| volne.pop().unwrap()).collect());
        }
    }
    // tabuľka FAT
    for retaz in retaz_suboru.iter().chain(&retaz_priecinka) {
        for (i, &k) in retaz.iter().enumerate() {
            nastav_fat(g.sirka, &mut fat, k, retaz.get(i + 1).copied().unwrap_or(g.koniec()));
        }
    }
    // obsah súborov (celé klastre náhodne – aj zvyšok posledného klastra)
    for retaz in &retaz_suboru {
        for &k in retaz {
            let b: Vec<u8> = (0..cs).map(|_| r.dalsie() as u8).collect();
            d.zapis(g.klaster_od(k), &b);
        }
    }
    // priečinky
    let mut subory = vec![None; suborov];
    let mut priecinky = vec![VzorPriecinka { posun: None, retaz: Vec::new(), deti: 0 }; priecinkov + 1];
    for p in 0..=priecinkov {
        let mut z: Vec<([u8; 32], Option<usize>, Option<usize>)> = Vec::new();
        if p == 0 {
            z.push((kratky_zaznam(oddiel::MENOVKA_KARTY, 0x08, 0, 0), None, None));
        } else {
            let ja = retaz_priecinka[p][0];
            let otec = if rodic[p] == 0 { 0 } else { retaz_priecinka[rodic[p]][0] };
            z.push((kratky_zaznam(b".          ", 0x10, ja, 0), None, None));
            z.push((kratky_zaznam(b"..         ", 0x10, otec, 0), None, None));
        }
        let mut zmazane = zmazanych[p];
        for x in &polozky[p] {
            if zmazane > 0 && nahodne(r, 2) == 0 {
                // zmazaná položka (aj s dlhým menom) – reťaz už nie je, klaster v zázname ostal
                zmazane -= 1;
                let mut e = kratky_zaznam(b"ZMAZANY TXT", 0x20, 2 + nahodne(r, g.klastrov), 1234);
                let mut l = dlhe_zaznamy("zmazaný súbor.txt", b"ZMAZANY TXT")[0];
                l[0] = 0xE5;
                e[0] = 0xE5;
                z.push((l, None, None));
                z.push((e, None, None));
            }
            if x.dlhe {
                z.extend(dlhe_zaznamy(&x.meno, &x.kratke).into_iter().map(|e| (e, None, None)));
            }
            match (x.priecinok, x.subor) {
                (Some(q), _) => {
                    z.push((kratky_zaznam(&x.kratke, 0x10, retaz_priecinka[q][0], 0), Some(q), None))
                }
                (_, Some(s)) => {
                    let k = retaz_suboru[s].first().copied().unwrap_or(0);
                    z.push((kratky_zaznam(&x.kratke, 0x20, k, velkosti[s]), None, Some(s)));
                }
                _ => {}
            }
        }
        // posun každého záznamu na disku
        let posun = |i: usize| -> u64 {
            if p == 0 && g.sirka != 32 {
                g.koren_od() + i as u64 * 32
            } else {
                let b = i as u64 * 32;
                g.klaster_od(retaz_priecinka[p][(b / cs) as usize]) + b % cs
            }
        };
        for (i, (e, q, s)) in z.iter().enumerate() {
            d.zapis(posun(i), e);
            if let Some(q) = q {
                priecinky[*q].posun = Some(posun(i));
            }
            if let Some(s) = s {
                subory[*s] = Some(VzorSuboru {
                    cesta: String::new(),
                    posun: posun(i),
                    retaz: retaz_suboru[*s].clone(),
                });
            }
        }
        // zvyšok posledného klastra priečinka nulami (nový klaster môže mať starý obsah)
        if !(p == 0 && g.sirka != 32) {
            let koniec = retaz_priecinka[p].len() as u64 * cs;
            let mut b = z.len() as u64 * 32;
            while b < koniec {
                d.zapis(posun((b / 32) as usize), &[0u8; 32]);
                b += 32;
            }
        }
        priecinky[p].retaz = retaz_priecinka[p].clone();
        priecinky[p].deti = polozky[p].len();
    }
    for k in 0..g.kopii {
        d.zapis(g.fat_od(k), &fat);
    }
    if g.sirka == 32 {
        let volnych = (2..g.klastrov + 2).filter(|&k| zaznam_fat(g.sirka, &fat, k) == 0).count() as u32;
        let prvy = (2..g.klastrov + 2).find(|&k| zaznam_fat(g.sirka, &fat, k) == 0).unwrap() as u32;
        for s in [1u64, 7] {
            let mut fi = d.citaj(s * 512, 512);
            fi[488..492].copy_from_slice(&volnych.to_le_bytes());
            fi[492..496].copy_from_slice(&prvy.to_le_bytes());
            d.zapis(s * 512, &fi);
        }
    }
    let mut subory: Vec<VzorSuboru> = subory.into_iter().map(Option::unwrap).collect();
    // zvyšok zásoby voľných klastrov ostáva na poškodenia (stratené reťaze a pod.)
    let rezervovane: BTreeSet<u64> = volne.iter().copied().collect();
    // cesty podľa skutočného stromu (čítanie obrazu)
    let mut o = Obraz { d, g, subory: Vec::new(), priecinky, volne, rezervovane };
    let cesty = strom_posuny(&mut o.d);
    for s in &mut subory {
        s.cesta = cesty[&s.posun].clone();
    }
    o.subory = subory;
    o
}

/// Projektový zapisovač (R278) – súbory súvislo, priečinky po jednom klastri.
fn obraz_zapisovaca(r: &mut Nahoda) -> Disk {
    let sektorov = 600_000u64;
    let mut d = fat32(sektorov);
    d.zapisane.clear();
    let z = Zaznam { typ: 0x0C, zaciatok: 0, dlzka: sektorov as u32 };
    let kb = 4096;
    let subory: Vec<SuborNaOddiel> = (0..12)
        .map(|i| SuborNaOddiel {
            cesta: match i % 4 {
                0 => format!("HYBRID/obraz-{i}.sqfs"),
                1 => format!("MERANIA/03 RPi/záznam č. {i}.txt"),
                2 => format!("MERANIA/{i:02}-RPI.TXT"),
                _ => format!("Čítaj ma {i}.txt"),
            },
            dlzka: match i % 5 {
                0 => 0,
                1 => kb,
                2 => 3 * kb + 17,
                3 => nahodne(r, 20_000) + 1,
                _ => 40_000 + nahodne(r, 9000),
            },
            cas: None,
        })
        .collect();
    let semienko = r.dalsie();
    oddiel::zapis_subory(&mut d, &z, 1_796_200_000, &subory, &mut |i, w| {
        let mut q = Nahoda::zo_semienka(semienko ^ i as u64);
        let b: Vec<u8> = (0..subory[i].dlzka).map(|_| q.dalsie() as u8).collect();
        w.write_all(&b)
    })
    .unwrap();
    d
}

/// Obraz zapisovača ako `Obraz` (reťaze a posuny zo stromu).
fn obraz_zo_zapisovaca(r: &mut Nahoda) -> Obraz {
    let mut d = obraz_zapisovaca(r);
    let g = d.geometria();
    let fat = d.citaj(g.fat_od(0), g.fat_b() as usize);
    let retaz = |mut k: u64| {
        let mut v = Vec::new();
        while g.platny(k) {
            v.push(k);
            k = zaznam_fat(g.sirka, &fat, k);
        }
        v
    };
    let cesty = strom_posuny(&mut d);
    let mut subory = Vec::new();
    let mut priecinky = vec![VzorPriecinka { posun: None, retaz: retaz(g.koren_klaster), deti: 0 }];
    for (&posun, cesta) in &cesty {
        let e = d.zaznam(posun);
        let k = u64::from(u16::from_le_bytes([e[26], e[27]]))
            | u64::from(u16::from_le_bytes([e[20], e[21]])) << 16;
        if e[11] & 0x10 != 0 {
            priecinky.push(VzorPriecinka { posun: Some(posun), retaz: retaz(k), deti: 1 });
        } else {
            subory.push(VzorSuboru { cesta: cesta.clone(), posun, retaz: retaz(k) });
        }
    }
    let obsadene: BTreeSet<u64> =
        (2..g.klastrov + 2).filter(|&k| zaznam_fat(g.sirka, &fat, k) != 0).collect();
    let volne: Vec<u64> = (2..g.klastrov + 2).filter(|k| !obsadene.contains(k)).take(500).collect();
    let rezervovane = volne.iter().copied().collect();
    Obraz { d, g, subory, priecinky, volne, rezervovane }
}

/// Posun záznamu → cesta pre všetky súbory aj priečinky stromu.
fn strom_posuny(d: &mut Disk) -> BTreeMap<u64, String> {
    let mut v = BTreeMap::new();
    prejdi(d, &mut |posun, cesta, _, _| {
        v.insert(posun, cesta.to_string());
    });
    v
}

/// Všetky súbory podľa cesty s obsahom (podľa prvej kópie FAT; oddiel musí byť bez chýb).
fn strom(d: &mut Disk) -> BTreeMap<String, Vec<u8>> {
    let g = d.geometria();
    let mut subory = Vec::new();
    prejdi(d, &mut |_, cesta, e, je_priecinok| {
        if !je_priecinok {
            subory.push((cesta.to_string(), *e));
        }
    });
    let fat = d.citaj(g.fat_od(0), g.fat_b() as usize);
    let mut v = BTreeMap::new();
    for (cesta, e) in subory {
        let n = velkost(&e) as usize;
        let mut k = prvy(&g, &e);
        let mut obsah = Vec::new();
        while obsah.len() < n {
            assert!(g.platny(k), "{cesta}: reťaz kratšia než veľkosť");
            obsah.extend(d.citaj(g.klaster_od(k), g.klaster_b() as usize));
            k = zaznam_fat(g.sirka, &fat, k);
        }
        assert!(n == 0 || k >= g.koniec_od(), "{cesta}: reťaz dlhšia než veľkosť");
        obsah.truncate(n);
        v.insert(cesta, obsah);
    }
    v
}

fn prvy(g: &Geometria, e: &[u8; 32]) -> u64 {
    let lo = u64::from(u16::from_le_bytes([e[26], e[27]]));
    if g.sirka == 32 { lo | u64::from(u16::from_le_bytes([e[20], e[21]])) << 16 } else { lo }
}

/// Volanie pre každú položku stromu: posun záznamu, cesta, záznam, je priečinok.
type Polozky<'a> = dyn FnMut(u64, &str, &[u8; 32], bool) + 'a;

/// Prejde strom (prvá kópia FAT) a zavolá `f` pre každý súbor a priečinok.
fn prejdi(d: &mut Disk, f: &mut Polozky<'_>) {
    let g = d.geometria();
    let fat = d.citaj(g.fat_od(0), g.fat_b() as usize);
    let mut zasobnik: Vec<(Option<u64>, String)> = vec![(None, String::new())];
    while let Some((k, cesta)) = zasobnik.pop() {
        let mut posuny = Vec::new();
        match k {
            None if g.sirka != 32 => posuny.extend((0..g.koren_zaznamov).map(|i| g.koren_od() + i * 32)),
            _ => {
                let mut k = k.unwrap_or(g.koren_klaster);
                while g.platny(k) {
                    posuny.extend((0..g.klaster_b() / 32).map(|i| g.klaster_od(k) + i * 32));
                    k = zaznam_fat(g.sirka, &fat, k);
                }
            }
        }
        let mut dlhe = DlheMeno::default();
        for p in posuny {
            let e = d.zaznam(p);
            if e[0] == 0 {
                break;
            }
            if e[0] == 0xE5 {
                dlhe.zrus();
                continue;
            }
            if e[11] & 0x3F == 0x0F {
                dlhe.pridaj(&e);
                continue;
            }
            if e[11] & 0x08 != 0 || e[0] == b'.' {
                dlhe.zrus();
                continue;
            }
            let mut m = [0u8; 11];
            m.copy_from_slice(&e[..11]);
            let meno = dlhe.meno(&m).unwrap_or_else(|| kratke_meno(&m));
            let c = if cesta.is_empty() { meno } else { format!("{cesta}/{meno}") };
            let je_p = e[11] & 0x10 != 0;
            f(p, &c, &e, je_p);
            if je_p {
                zasobnik.push((Some(prvy(&g, &e)), c));
            }
        }
    }
}

// ---------------------------------------------------------------- poškodenia

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Poskodenie {
    VolnyVRetazi,
    MimoRozsahu,
    ChybnyKlaster,
    StratenaRetaz,
    DlhsiaRetaz,
    VacsiaVelkost,
    Kriz,
    Slucka,
    KopiaRozna,
    Necisty,
    FsInfo,
    ZlyZaciatok,
    NulovaVelkost,
    VelkostPriecinka,
    ZlaBodka,
}

const VSETKY: [Poskodenie; 15] = [
    Poskodenie::VolnyVRetazi,
    Poskodenie::MimoRozsahu,
    Poskodenie::ChybnyKlaster,
    Poskodenie::StratenaRetaz,
    Poskodenie::DlhsiaRetaz,
    Poskodenie::VacsiaVelkost,
    Poskodenie::Kriz,
    Poskodenie::Slucka,
    Poskodenie::KopiaRozna,
    Poskodenie::Necisty,
    Poskodenie::FsInfo,
    Poskodenie::ZlyZaciatok,
    Poskodenie::NulovaVelkost,
    Poskodenie::VelkostPriecinka,
    Poskodenie::ZlaBodka,
];

/// Dopad poškodenia na súbor: po oprave je obsah začiatkom pôvodného (alebo pôvodný jeho začiatkom), alebo sa
/// overí len bezchybnosť (krížové odkazy – súbor môže dostať klastre iného).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Dopad {
    Zaciatok,
    Zamiesa,
}

/// Poškodzovanie obrazu: obe kópie FAT v pamäti, na konci sa zapíšu.
struct Poskodzovac<'a> {
    o: &'a mut Obraz,
    kopie: Vec<Vec<u8>>,
    dopad: BTreeMap<String, Dopad>,
}

impl<'a> Poskodzovac<'a> {
    fn novy(o: &'a mut Obraz) -> Self {
        let g = o.g;
        let kopie = (0..g.kopii).map(|k| o.d.citaj(g.fat_od(k), g.fat_b() as usize)).collect();
        Poskodzovac { o, kopie, dopad: BTreeMap::new() }
    }
    fn nastav(&mut self, k: u64, v: u64) {
        for t in &mut self.kopie {
            nastav_fat(self.o.g.sirka, t, k, v);
        }
    }
    fn oznac(&mut self, s: usize, d: Dopad) {
        let c = self.o.subory[s].cesta.clone();
        let x = self.dopad.entry(c).or_insert(d);
        *x = (*x).max(d);
    }
    fn subor(&self, r: &mut Nahoda, najmenej: usize) -> Option<usize> {
        let v: Vec<usize> =
            (0..self.o.subory.len()).filter(|&i| self.o.subory[i].retaz.len() >= najmenej).collect();
        (!v.is_empty()).then(|| v[nahodne(r, v.len() as u64) as usize])
    }
    fn uprav_zaznam(&mut self, posun: u64, f: impl FnOnce(&mut [u8; 32])) {
        let mut e = self.o.d.zaznam(posun);
        f(&mut e);
        self.o.d.zapis(posun, &e);
    }
    fn mimo(&self, r: &mut Nahoda) -> u64 {
        let g = &self.o.g;
        if nahodne(r, 3) == 0 {
            1
        } else {
            g.klastrov + 2 + nahodne(r, (g.chybny() - g.klastrov - 2).min(100))
        }
    }
    fn nastav_prvy(&mut self, s: usize, k: u64) {
        let p = self.o.subory[s].posun;
        self.uprav_zaznam(p, |e| {
            e[26..28].copy_from_slice(&(k as u16).to_le_bytes());
            e[20..22].copy_from_slice(&((k >> 16) as u16).to_le_bytes());
        });
    }

    /// Vykoná poškodenie; `false` = v obraze nebolo na čom (napr. žiadny súbor s dvomi klastrami).
    fn urob(&mut self, p: Poskodenie, r: &mut Nahoda) -> bool {
        let g = self.o.g;
        let cs = g.klaster_b();
        match p {
            Poskodenie::VolnyVRetazi | Poskodenie::ChybnyKlaster => {
                let Some(s) = self.subor(r, 2) else { return false };
                let retaz = self.o.subory[s].retaz.clone();
                let i = 1 + nahodne(r, retaz.len() as u64 - 1) as usize;
                self.nastav(retaz[i], if p == Poskodenie::VolnyVRetazi { 0 } else { g.chybny() });
                self.oznac(s, Dopad::Zaciatok);
            }
            Poskodenie::MimoRozsahu => {
                let Some(s) = self.subor(r, 1) else { return false };
                let retaz = self.o.subory[s].retaz.clone();
                let i = nahodne(r, retaz.len() as u64) as usize;
                let v = self.mimo(r);
                self.nastav(retaz[i], v);
                self.oznac(s, Dopad::Zaciatok);
            }
            Poskodenie::StratenaRetaz => {
                let n = 1 + nahodne(r, 6) as usize;
                if self.o.volne.len() < n {
                    return false;
                }
                let v: Vec<u64> = (0..n).map(|_| self.o.volne.pop().unwrap()).collect();
                let posledny = if nahodne(r, 4) == 0 { self.mimo(r) } else { g.koniec() };
                for (i, &k) in v.iter().enumerate() {
                    self.nastav(k, v.get(i + 1).copied().unwrap_or(posledny));
                }
            }
            Poskodenie::DlhsiaRetaz => {
                let Some(s) = self.subor(r, 1) else { return false };
                let n = 1 + nahodne(r, 3) as usize;
                if self.o.volne.len() < n {
                    return false;
                }
                let navyse: Vec<u64> = (0..n).map(|_| self.o.volne.pop().unwrap()).collect();
                let posledny = *self.o.subory[s].retaz.last().unwrap();
                self.nastav(posledny, navyse[0]);
                for (i, &k) in navyse.iter().enumerate() {
                    self.nastav(k, navyse.get(i + 1).copied().unwrap_or(g.koniec()));
                }
                self.oznac(s, Dopad::Zaciatok);
            }
            Poskodenie::VacsiaVelkost => {
                let Some(s) = self.subor(r, 0) else { return false };
                let n = self.o.subory[s].retaz.len() as u64;
                let v = n * cs + 1 + nahodne(r, 2 * cs);
                let p = self.o.subory[s].posun;
                self.uprav_zaznam(p, |e| e[28..32].copy_from_slice(&(v as u32).to_le_bytes()));
                self.oznac(s, Dopad::Zaciatok);
            }
            Poskodenie::Kriz => {
                let (Some(a), Some(b)) = (self.subor(r, 1), self.subor(r, 1)) else { return false };
                if a == b {
                    return false;
                }
                let (ra, rb) = (self.o.subory[a].retaz.clone(), self.o.subory[b].retaz.clone());
                let i = nahodne(r, ra.len() as u64) as usize;
                let j = nahodne(r, rb.len() as u64) as usize;
                self.nastav(ra[i], rb[j]);
                self.oznac(a, Dopad::Zamiesa);
                self.oznac(b, Dopad::Zamiesa);
            }
            Poskodenie::Slucka => {
                let Some(s) = self.subor(r, 1) else { return false };
                let retaz = self.o.subory[s].retaz.clone();
                let m = nahodne(r, retaz.len() as u64) as usize;
                let i = nahodne(r, m as u64 + 1) as usize;
                self.nastav(retaz[m], retaz[i]);
                self.oznac(s, Dopad::Zaciatok);
            }
            Poskodenie::KopiaRozna => {
                // len v jednej kópii; klastre súborov alebo voľné mimo rezervy (nie priečinky)
                let kopia = nahodne(r, g.kopii) as usize;
                let priecinkove: BTreeSet<u64> =
                    self.o.priecinky.iter().flat_map(|p| p.retaz.clone()).collect();
                for _ in 0..1 + nahodne(r, 4) {
                    let k = loop {
                        let k = 2 + nahodne(r, g.klastrov);
                        if !priecinkove.contains(&k) && !self.o.rezervovane.contains(&k) {
                            break k;
                        }
                    };
                    let v = loop {
                        let v = match nahodne(r, 4) {
                            0 => 0,
                            1 => g.koniec(),
                            _ => 2 + nahodne(r, g.klastrov),
                        };
                        if v != zaznam_fat(g.sirka, &self.kopie[kopia], k) {
                            break v;
                        }
                    };
                    nastav_fat(g.sirka, &mut self.kopie[kopia], k, v);
                    for s in 0..self.o.subory.len() {
                        if self.o.subory[s].retaz.contains(&k) {
                            self.oznac(s, Dopad::Zamiesa);
                        }
                    }
                }
            }
            Poskodenie::Necisty => {
                let mut bs = self.o.d.citaj(0, 512);
                if nahodne(r, 2) == 0 || g.sirka == 12 {
                    bs[g.stav_bajt()] |= 1;
                    self.o.d.zapis(0, &bs);
                }
                if g.sirka != 12 {
                    let k = nahodne(r, g.kopii) as usize;
                    let z1 = zaznam_fat(g.sirka, &self.kopie[k], 1);
                    nastav_fat(g.sirka, &mut self.kopie[k], 1, z1 & !znacka_cista(g.sirka));
                }
            }
            Poskodenie::FsInfo => {
                if g.sirka != 32 {
                    return false;
                }
                let mut fi = self.o.d.citaj(g.fsinfo * 512, 512);
                fi[488..492].copy_from_slice(&(nahodne(r, g.klastrov) as u32).to_le_bytes());
                self.o.d.zapis(g.fsinfo * 512, &fi);
            }
            Poskodenie::ZlyZaciatok => {
                let Some(s) = self.subor(r, 1) else { return false };
                let k = if nahodne(r, 2) == 0 || self.o.volne.is_empty() {
                    self.mimo(r)
                } else {
                    self.o.volne.pop().unwrap()
                };
                self.nastav_prvy(s, k);
                self.oznac(s, Dopad::Zaciatok);
            }
            Poskodenie::NulovaVelkost => {
                let Some(s) = self.subor(r, 1) else { return false };
                let p = self.o.subory[s].posun;
                self.uprav_zaznam(p, |e| e[28..32].fill(0));
                self.oznac(s, Dopad::Zaciatok);
            }
            Poskodenie::VelkostPriecinka | Poskodenie::ZlaBodka => {
                let v: Vec<usize> = (1..self.o.priecinky.len()).collect();
                if v.is_empty() {
                    return false;
                }
                let q = v[nahodne(r, v.len() as u64) as usize];
                let pr = self.o.priecinky[q].clone();
                if p == Poskodenie::VelkostPriecinka {
                    let n = 1 + nahodne(r, 100_000) as u32;
                    self.uprav_zaznam(pr.posun.unwrap(), |e| e[28..32].copy_from_slice(&n.to_le_bytes()));
                } else {
                    let i = nahodne(r, 2);
                    let k = 2 + nahodne(r, g.klastrov);
                    self.uprav_zaznam(g.klaster_od(pr.retaz[0]) + i * 32, |e| {
                        e[26..28].copy_from_slice(&(k as u16).to_le_bytes());
                        if g.sirka == 32 {
                            e[20..22].copy_from_slice(&((k >> 16) as u16).to_le_bytes());
                        }
                    });
                }
            }
        }
        true
    }

    fn zapis(self) -> BTreeMap<String, Dopad> {
        let g = self.o.g;
        for (k, t) in self.kopie.iter().enumerate() {
            self.o.d.zapis(g.fat_od(k as u64), t);
        }
        self.dopad
    }
}

/// Sektory, ktoré smie oprava zapísať: vyhradená oblasť, tabuľky FAT, pevný koreň a klastre priečinkov.
fn metadata(o: &Obraz) -> BTreeSet<u64> {
    let g = o.g;
    let mut v: BTreeSet<u64> = (0..g.data_od * g.bajtov / 512).collect();
    for p in &o.priecinky {
        for &k in &p.retaz {
            v.extend((0..g.klaster_b() / 512).map(|i| g.klaster_od(k) / 512 + i));
        }
    }
    v
}

/// Overí opravený obraz: bez chýb, ďalšia oprava nič nezapíše, zapisovalo sa len do metadát, súbory bez dopadu
/// sú bajt po bajte rovnaké, skrátené sú začiatkom pôvodných.
fn over(
    o: &mut Obraz,
    vzor: &BTreeMap<String, Vec<u8>>,
    dopad: &BTreeMap<String, Dopad>,
    oprava: &Oprava,
    kto: &str,
) {
    assert!(oprava.uspesna(), "{kto}: oprava neúspešná: {oprava:#?}");
    let po = analyzuj(&mut o.d).unwrap();
    assert!(!po.treba_zapisat() && po.smie_opravit(), "{kto}: po oprave {po:#?}");
    assert_eq!(po, oprava.po, "{kto}");
    let dovolene = metadata(o);
    let zle: Vec<u64> = o.d.zapisane.iter().filter(|s| !dovolene.contains(s)).copied().collect();
    assert!(zle.is_empty(), "{kto}: oprava zapísala mimo metadát: sektory {zle:?}");
    assert!(o.d.zapisane.len() as u64 <= oprava.zapisanych_sektorov, "{kto}");
    // druhá oprava nemá čo robiť
    o.d.zapisane.clear();
    let znova = oprav(&mut o.d).unwrap();
    assert_eq!(znova.zapisanych_sektorov, 0, "{kto}: druhá oprava {znova:#?}");
    assert!(o.d.zapisane.is_empty());
    // obsah súborov
    let teraz = strom(&mut o.d);
    assert_eq!(teraz.keys().collect::<Vec<_>>(), vzor.keys().collect::<Vec<_>>(), "{kto}: súbory");
    for (cesta, povodny) in vzor {
        let novy = &teraz[cesta];
        match dopad.get(cesta) {
            None => assert!(novy == povodny, "{kto}: „{cesta}“ sa zmenil, hoci poškodený nebol"),
            Some(Dopad::Zaciatok) => {
                let n = novy.len().min(povodny.len());
                assert!(novy[..n] == povodny[..n], "{kto}: „{cesta}“ nie je začiatkom pôvodného");
            }
            Some(Dopad::Zamiesa) => {}
        }
    }
    // základná kontrola súhlasí
    let v = kontrola_fat::skontroluj(&mut o.d).unwrap();
    assert!(!v.chyba() && !v.necisty(), "{kto}: {v:?}");
    assert_eq!(v.volnych, Some(po.volnych));
}

fn obraz(typ: u32, r: &mut Nahoda) -> Obraz {
    match typ {
        12 => napln(fat12(), r, 4, 18),
        16 => napln(fat16(), r, 5, 30),
        32 => napln(fat32(540_000), r, 6, 40),
        _ => obraz_zo_zapisovaca(r),
    }
}

// ---------------------------------------------------------------- skúšky

#[test]
fn zaznamy_fat12_16_32() {
    let mut t = vec![0u8; 64];
    for i in 2..20 {
        nastav_fat(12, &mut t, i, 0xA00 + i);
    }
    for i in 2..20 {
        assert_eq!(zaznam_fat(12, &t, i), 0xA00 + i);
    }
    nastav_fat(12, &mut t, 5, 0);
    assert_eq!((zaznam_fat(12, &t, 4), zaznam_fat(12, &t, 5), zaznam_fat(12, &t, 6)), (0xA04, 0, 0xA06));
    nastav_fat(16, &mut t, 3, 0xFFF7);
    assert_eq!(zaznam_fat(16, &t, 3), 0xFFF7);
    // FAT32: horné 4 bity sa zachovajú (fatgen103)
    t[16..20].copy_from_slice(&0xF000_0005u32.to_le_bytes());
    nastav_fat(32, &mut t, 4, 0x0FFF_FFFF);
    assert_eq!(u32::from_le_bytes([t[16], t[17], t[18], t[19]]), 0xFFFF_FFFF);
    assert_eq!(zaznam_fat(32, &t, 4), 0x0FFF_FFFF);
    nastav_fat(32, &mut t, 4, 0);
    assert_eq!(u32::from_le_bytes([t[16], t[17], t[18], t[19]]), 0xF000_0000);
}

#[test]
fn dlhe_meno_a_kratke() {
    let k = *b"L00001~1TXT";
    let mut d = DlheMeno::default();
    for e in dlhe_zaznamy("meranie č. 1 – záznam teploty.txt", &k) {
        d.pridaj(&e);
    }
    assert_eq!(d.meno(&k).as_deref(), Some("meranie č. 1 – záznam teploty.txt"));
    // iný kontrolný súčet → krátke meno
    for e in dlhe_zaznamy("iné", &k) {
        d.pridaj(&e);
    }
    assert_eq!(d.meno(b"INE     TXT"), None);
    assert_eq!(kratke_meno(b"README  TXT"), "README.TXT");
    assert_eq!(kratke_meno(b"HYBRID     "), "HYBRID");
    assert!(
        platne_kratke(b"F00001  TXT") && platne_kratke(b"\x05BC     TXT") && platne_kratke(b"A B     TXT")
    );
    assert!(
        !platne_kratke(b" ABC    TXT") && !platne_kratke(b"A*B     TXT") && !platne_kratke(b"A\x01B     TXT")
    );
}

#[test]
fn ciste_obrazy_bez_chyb() {
    let mut r = Nahoda::zo_semienka(1);
    for typ in [12, 16, 32, 0] {
        let mut o = obraz(typ, &mut r);
        let a = analyzuj(&mut o.d).unwrap();
        assert!(!a.treba_zapisat() && a.smie_opravit(), "{typ}: {a:#?}");
        assert_eq!(a.typ, o.g.typ);
        assert_eq!(a.suborov, o.subory.len() as u64, "{typ}");
        assert_eq!(a.priecinkov, o.priecinky.len() as u64 - 1, "{typ}");
        assert!(a.prekazky.is_empty() && a.zasahy.is_empty());
        if typ != 0 {
            assert_eq!(
                o.g.typ,
                ["FAT12", "FAT16", "FAT32"][[12, 16, 32].iter().position(|&t| t == typ).unwrap()]
            );
        }
        // nič na opravu – nič sa nezapíše
        o.d.zapisane.clear();
        let op = oprav(&mut o.d).unwrap();
        assert_eq!(op.zapisanych_sektorov, 0);
        assert!(o.d.zapisane.is_empty() && !op.uspesna());
        let v = kontrola_fat::skontroluj(&mut o.d).unwrap();
        assert_eq!(v.volnych, Some(a.volnych), "{typ}");
        assert!(oddiel_popis_ok(&v, &a));
    }
}

fn oddiel_popis_ok(v: &Vysledok, a: &Analyza) -> bool {
    popis(v, a, false, false).starts_with(&format!("{} ✓ · voľných ", a.typ))
}

#[test]
fn kazde_poskodenie_samostatne() {
    for (i, &p) in VSETKY.iter().enumerate() {
        for typ in [12, 16, 32, 0] {
            let mut r = Nahoda::zo_semienka(100 + i as u64 * 7 + u64::from(typ));
            let mut o = obraz(typ, &mut r);
            let vzor = strom(&mut o.d);
            let mut z = Poskodzovac::novy(&mut o);
            if !z.urob(p, &mut r) {
                continue;
            }
            let dopad = z.zapis();
            let kto = format!("{p:?} FAT{typ}");
            let pred = analyzuj(&mut o.d).unwrap();
            assert!(pred.treba_zapisat(), "{kto}: poškodenie nezistené: {pred:#?}");
            assert!(pred.smie_opravit(), "{kto}: {pred:#?}");
            let c = &pred.chyby;
            let zistene = match p {
                Poskodenie::VolnyVRetazi | Poskodenie::ChybnyKlaster | Poskodenie::MimoRozsahu => {
                    c.zlych_odkazov == 1
                }
                Poskodenie::StratenaRetaz => c.stratenych_retazi == 1 && c.stratenych_klastrov >= 1,
                Poskodenie::DlhsiaRetaz => c.dlhych_retazi == 1 && c.chvostovych_klastrov >= 1,
                Poskodenie::VacsiaVelkost => c.kratsich_suborov == 1 && pred.skratenych_velkosti == 1,
                Poskodenie::Kriz => c.krizovych + c.dlhych_retazi + c.zlych_odkazov >= 1,
                Poskodenie::Slucka => c.sluciek == 1,
                Poskodenie::KopiaRozna => c.rozdielov_kopii >= 1,
                Poskodenie::Necisty => pred.necisty && !pred.chyba(),
                Poskodenie::FsInfo => c.fsinfo && !pred.chyba(),
                Poskodenie::ZlyZaciatok => c.zlych_odkazov == 1 && pred.skratenych_velkosti == 1,
                Poskodenie::NulovaVelkost => c.dlhych_retazi == 1,
                Poskodenie::VelkostPriecinka => c.velkosti_priecinkov == 1,
                Poskodenie::ZlaBodka => c.zlych_bodiek == 1,
            };
            assert!(zistene, "{kto}: {pred:#?}");
            o.d.zapisane.clear();
            let op = oprav(&mut o.d).unwrap();
            assert_eq!(op.pred, pred, "{kto}");
            over(&mut o, &vzor, &dopad, &op, &kto);
            let t = popis_opravy(&op);
            assert!(t.starts_with("opravené: ") && t.contains("zapísan"), "{kto}: {t}");
        }
    }
}

#[test]
fn nahodne_poskodenia() {
    // SKLENIK_FAT_BEHOV – viac behov pri ručnej skúške
    let behov = std::env::var("SKLENIK_FAT_BEHOV")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(if cfg!(target_family = "wasm") { 12 } else { 48 });
    for semienko in 0..behov {
        let mut r = Nahoda::zo_semienka(0x0FA7_0000 + semienko);
        let typ = [12, 16, 32, 0][semienko as usize % 4];
        let mut o = obraz(typ, &mut r);
        let vzor = strom(&mut o.d);
        let mut z = Poskodzovac::novy(&mut o);
        let mut urobene = Vec::new();
        for _ in 0..1 + nahodne(&mut r, 5) {
            let p = VSETKY[nahodne(&mut r, VSETKY.len() as u64) as usize];
            if z.urob(p, &mut r) {
                urobene.push(p);
            }
        }
        let dopad = z.zapis();
        let kto = format!("semienko {semienko} FAT{typ} {urobene:?}");
        o.d.zapisane.clear();
        let op = oprav(&mut o.d).unwrap();
        if !op.pred.treba_zapisat() {
            // poškodenia sa navzájom zrušili (napr. rovnaká hodnota) – nič na opravu
            assert_eq!(op.zapisanych_sektorov, 0, "{kto}");
            continue;
        }
        over(&mut o, &vzor, &dopad, &op, &kto);
    }
}

#[test]
fn poistka_poskodeny_priecinok_nic_nezapise() {
    for typ in [12, 16, 32] {
        // 1. reťaz priečinka vedie do voľného klastra
        let mut r = Nahoda::zo_semienka(7);
        let mut o = obraz(typ, &mut r);
        let q = (1..o.priecinky.len()).find(|&q| o.priecinky[q].deti > 0).unwrap();
        let k = o.priecinky[q].retaz[0];
        let mut z = Poskodzovac::novy(&mut o);
        z.nastav(k, 0);
        z.zapis();
        skontroluj_odmietnutie(&mut o, "reťaz vedie do voľného", typ);

        // 2. stratený neprázdny priečinok (záznam v rodičovi zmazaný bez uvoľnenia reťaze)
        let mut o = obraz(typ, &mut r);
        let q = (1..o.priecinky.len()).find(|&q| o.priecinky[q].deti > 0).unwrap();
        let p = o.priecinky[q].posun.unwrap();
        let mut e = o.d.zaznam(p);
        e[0] = 0xE5;
        o.d.zapis(p, &e);
        skontroluj_odmietnutie(&mut o, "stratený neprázdny priečinok", typ);

        // 3. priečinok ukazuje do údajov súboru
        let mut o = obraz(typ, &mut r);
        let q = (1..o.priecinky.len()).next().unwrap();
        let s = (0..o.subory.len()).find(|&s| !o.subory[s].retaz.is_empty()).unwrap();
        let k = o.subory[s].retaz[0];
        let p = o.priecinky[q].posun.unwrap();
        let mut e = o.d.zaznam(p);
        e[26..28].copy_from_slice(&(k as u16).to_le_bytes());
        e[20..22].copy_from_slice(&(if typ == 32 { (k >> 16) as u16 } else { 0 }).to_le_bytes());
        o.d.zapis(p, &e);
        skontroluj_odmietnutie(&mut o, "nezačína záznamami", typ);

        // 4. živé záznamy za koncovou značkou 0x00
        let mut o = obraz(typ, &mut r);
        let q = (1..o.priecinky.len()).find(|&q| o.priecinky[q].deti >= 2).unwrap();
        let k = o.priecinky[q].retaz[0];
        let mut e = o.d.zaznam(g_klaster_od(&o, k) + 64);
        e[0] = 0;
        o.d.zapis(g_klaster_od(&o, k) + 64, &e);
        skontroluj_odmietnutie(&mut o, "za koncovou značkou", typ);
    }
}

fn g_klaster_od(o: &Obraz, k: u64) -> u64 {
    o.g.klaster_od(k)
}

fn skontroluj_odmietnutie(o: &mut Obraz, dovod: &str, typ: u32) {
    o.d.zapisane.clear();
    let pred_obsah = o.d.sektory.clone();
    let op = oprav(&mut o.d).unwrap();
    assert!(op.pred.chyba() || op.pred.prekazok_spolu > 0, "FAT{typ} {dovod}: {op:#?}");
    assert!(!op.pred.smie_opravit(), "FAT{typ} {dovod}: {op:#?}");
    assert!(op.pred.prekazky.iter().any(|t| t.contains(dovod)), "FAT{typ} {dovod}: {:?}", op.pred.prekazky);
    assert_eq!(op.zapisanych_sektorov, 0);
    assert!(o.d.zapisane.is_empty() && o.d.sektory == pred_obsah, "FAT{typ} {dovod}: zapísalo sa");
    assert!(!popis_prekazok(&op.pred).is_empty());
}

#[test]
fn prazdny_strateny_priecinok_sa_uvolni() {
    // po výpadku pri mkdir: klaster s „.“ a „..“ bez záznamu v rodičovi – nič v ňom nie je, smie preč
    let mut r = Nahoda::zo_semienka(9);
    for typ in [12, 16, 32] {
        let mut o = obraz(typ, &mut r);
        let vzor = strom(&mut o.d);
        let k = o.volne.pop().unwrap();
        let mut b = vec![0u8; o.g.klaster_b() as usize];
        b[..32].copy_from_slice(&kratky_zaznam(b".          ", 0x10, k, 0));
        b[32..64].copy_from_slice(&kratky_zaznam(b"..         ", 0x10, 0, 0));
        let od = o.g.klaster_od(k);
        o.d.zapis(od, &b);
        let mut z = Poskodzovac::novy(&mut o);
        z.nastav(k, o_koniec(typ));
        z.zapis();
        o.d.zapisane.clear();
        let op = oprav(&mut o.d).unwrap();
        assert_eq!(op.pred.chyby.stratenych_klastrov, 1, "FAT{typ}: {op:#?}");
        over(&mut o, &vzor, &BTreeMap::new(), &op, &format!("FAT{typ} prázdny stratený priečinok"));
    }
}

fn o_koniec(typ: u32) -> u64 {
    match typ {
        12 => 0xFFF,
        16 => 0xFFFF,
        _ => 0x0FFF_FFFF,
    }
}

#[test]
fn rozdielne_kopie_pouzije_lepsiu() {
    // poškodená prvá kópia (súbor odkazuje do voľného) – použije sa druhá, súbory ostanú celé
    let mut r = Nahoda::zo_semienka(11);
    let mut o = obraz(32, &mut r);
    let vzor = strom(&mut o.d);
    let s = (0..o.subory.len()).find(|&s| o.subory[s].retaz.len() >= 2).unwrap();
    let k = o.subory[s].retaz[1];
    let mut z = Poskodzovac::novy(&mut o);
    nastav_fat(32, &mut z.kopie[0], k, 0);
    z.zapis();
    o.d.zapisane.clear();
    let op = oprav(&mut o.d).unwrap();
    assert_eq!(op.pred.kopia, 1, "{op:#?}");
    assert_eq!(op.pred.chyby.rozdielov_kopii, 1);
    assert_eq!(op.pred.uvolnenych() + op.pred.chyby.zlych_odkazov, 0);
    over(&mut o, &vzor, &BTreeMap::new(), &op, "kópie");
    assert!(popis_opravy(&op).contains("kópie FAT zjednotené podľa 2. kópie (líšili sa v 1 zázname)"));
}

#[test]
fn popis_opravy_a_chyb() {
    let mut r = Nahoda::zo_semienka(21);
    let mut o = obraz(16, &mut r);
    let mut z = Poskodzovac::novy(&mut o);
    assert!(z.urob(Poskodenie::StratenaRetaz, &mut r));
    assert!(z.urob(Poskodenie::DlhsiaRetaz, &mut r));
    assert!(z.urob(Poskodenie::Necisty, &mut r));
    z.zapis();
    let v = kontrola_fat::skontroluj(&mut o.d).unwrap();
    let pred = analyzuj(&mut o.d).unwrap();
    let t = popis(&v, &pred, false, false);
    assert!(t.starts_with("FAT16 · POZOR: 1 stratená reťaz ("), "{t}");
    assert!(t.contains("1 súbor s dlhšou reťazou než veľkosť") && t.contains("nečisto odpojený"), "{t}");
    let op = oprav(&mut o.d).unwrap();
    let t = popis_opravy(&op);
    assert!(t.starts_with("opravené: stratené reťaze 1 – uvoľnen"), "{t}");
    assert!(t.contains("dlhšia reťaz než veľkosť: 1 súbor – uvoľnen"), "{t}");
    assert!(t.contains("značka nečistého odpojenia zmazaná"), "{t}");
    assert!(t.contains("reťaz dlhšia než veľkosť – chvost uvoľnený"), "{t}");
    assert_eq!(tvar(1, "a", "b", "c"), "1 a");
    assert_eq!(tvar(3, "a", "b", "c"), "3 b");
    assert_eq!(tvar(0, "a", "b", "c"), "0 c");
    assert_eq!(bajty(48_000), "48 kB");
}

#[test]
fn typ_podla_klastrov_musi_sediet_s_blokom_parametrov() {
    // FAT16 podľa počtu klastrov, ale blok parametrov v tvare FAT32 (jadro Linux by ho čítalo ako FAT32)
    let mut d = fat16();
    let mut bs = d.citaj(0, 512);
    let fat = u32::from(u16::from_le_bytes([bs[22], bs[23]]));
    bs[17..19].fill(0);
    bs[22..24].fill(0);
    bs[36..40].copy_from_slice(&fat.to_le_bytes());
    d.zapis(0, &bs);
    d.zapisane.clear();
    let e = analyzuj(&mut d).unwrap_err();
    assert!(e.to_string().contains("blok parametrov"), "{e}");
    assert!(oprav(&mut d).is_err() && d.zapisane.is_empty());
}

#[test]
fn neplatny_oddiel_je_chyba() {
    let mut d = Disk { sektorov: 16, ..Default::default() };
    assert!(analyzuj(&mut d).is_err());
    assert!(oprav(&mut d).is_err());
    assert!(d.sektory.is_empty());
}

/// Ignorovaná skúška pre CI: obrazy pôvodné, poškodené a opravené do priečinka `SKLENIK_FAT_OBRAZY` – CI ich
/// nezávisle skontroluje (`fsck.fat -n`, dosfstools): pôvodné a opravené musia byť bez chýb.
#[test]
#[ignore]
fn obrazy_pre_fsck() {
    let kam = std::path::PathBuf::from(std::env::var("SKLENIK_FAT_OBRAZY").expect("SKLENIK_FAT_OBRAZY"));
    let uloz = |d: &Disk, meno: &str| {
        let mut f = std::fs::File::create(kam.join(meno)).unwrap();
        f.set_len(d.sektorov * 512).unwrap();
        for (s, b) in &d.sektory {
            zapis_do(&mut f, s * 512, &b[..]).unwrap();
        }
        f.sync_all().unwrap();
    };
    let behov: u64 = std::env::var("SKLENIK_FAT_BEHOV").ok().and_then(|t| t.parse().ok()).unwrap_or(10);
    for semienko in 0..behov {
        for typ in [12u32, 16, 32, 0] {
            let mut r = Nahoda::zo_semienka(0x00F5_C000 + semienko * 4 + u64::from(typ));
            let mut o = obraz(typ, &mut r);
            let meno =
                format!("fat{}-{semienko:02}", if typ == 0 { "32z".to_string() } else { typ.to_string() });
            uloz(&o.d, &format!("{meno}-povodny.img"));
            let vzor = strom(&mut o.d);
            let mut z = Poskodzovac::novy(&mut o);
            let mut urobene = Vec::new();
            // aspoň jedno poškodenie štruktúry (nie len značky) – rozhodca ho musí vidieť
            while urobene.iter().all(|p| matches!(p, Poskodenie::Necisty | Poskodenie::FsInfo))
                || urobene.len() < 2
            {
                let p = VSETKY[nahodne(&mut r, VSETKY.len() as u64) as usize];
                if z.urob(p, &mut r) {
                    urobene.push(p);
                }
            }
            let dopad = z.zapis();
            uloz(&o.d, &format!("{meno}-poskodeny.img"));
            o.d.zapisane.clear();
            let op = oprav(&mut o.d).unwrap();
            over(&mut o, &vzor, &dopad, &op, &meno);
            uloz(&o.d, &format!("{meno}-opraveny.img"));
            println!("FAT_OBRAZ {meno} {:?} → {}", urobene, popis_opravy(&op));
        }
    }
    // poistka: stratený neprázdny priečinok – oprava sa nerobí, obraz ostane bajt po bajte rovnaký
    let mut r = Nahoda::zo_semienka(0x00F5_CFFF);
    let mut o = obraz(16, &mut r);
    uloz(&o.d, "odmietnuty-povodny.img");
    let q = (1..o.priecinky.len()).find(|&q| o.priecinky[q].deti > 0).unwrap();
    let p = o.priecinky[q].posun.unwrap();
    let mut e = o.d.zaznam(p);
    e[0] = 0xE5;
    o.d.zapis(p, &e);
    uloz(&o.d, "odmietnuty-poskodeny.img");
    skontroluj_odmietnutie(&mut o, "stratený neprázdny priečinok", 16);
    println!("FAT_OBRAZ odmietnuty → nič nezapísané: {}", popis_prekazok(&analyzuj(&mut o.d).unwrap()));
}
