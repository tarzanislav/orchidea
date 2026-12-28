//! Náhodná skúška troch programov s jednou domácnosťou; beží proti skúšobnej službe v pamäti aj proti skutočnej.

use std::collections::BTreeMap;

use orchidea_media::json::{self, Json};
use orchidea_vymena::{Klient, Kluce, Odpoved, Okolie, Sluzba, Stav};

use super::odpoved;

/// Služba, ktorej sa dajú nastaviť poruchy.
pub trait Skuska: Sluzba {
    /// Najbližšia odpoveď sa stratí, nie je spojenie, alebo namiesto služby odpovie `dalej`.
    fn poruchy(&mut self, strat_odpoved: bool, bez_siete: bool, dalej: Option<Odpoved>);
    fn zalohuj(&mut self);
    /// Databáza sa vráti k poslednej zálohe.
    fn obnov(&mut self);
    /// Upratovanie po 90 dňoch: server zabudne zmazané mená.
    fn zabudni(&mut self);
    /// Koľko záznamov je na serveri.
    fn zaznamov(&mut self) -> usize;
}

#[derive(Debug)]
pub struct Pocitac {
    pub teraz: i64,
    pub nahoda: u64,
    pub ulozeny: String,
}

/// Jednoduchá postupnosť na skúšky (xorshift), nikdy nie na skutočné kľúče.
fn dalsie(x: &mut u64) -> u64 {
    *x ^= *x << 13;
    *x ^= *x >> 7;
    *x ^= *x << 17;
    *x
}

impl Okolie for Pocitac {
    fn teraz(&self) -> i64 {
        self.teraz
    }
    fn nahoda(&mut self, b: &mut [u8]) -> bool {
        b.iter_mut().for_each(|b| *b = (dalsie(&mut self.nahoda) >> 24) as u8);
        true
    }
    fn uloz(&mut self, s: &Stav) {
        self.ulozeny = s.zapis();
        let spat = Stav::citaj(&self.ulozeny).unwrap();
        // prerušené čítanie všetkého sa po novom spustení začne odznova
        assert!(self.ulozeny.contains(r#""cele":true"#) || spat == *s, "stav sa prečíta presne taký");
    }
}

fn nazov_z(t: &str) -> String {
    json::rozober(t.as_bytes()).unwrap().kluc("z").and_then(Json::text).unwrap()
}
fn obsah_z(kto: &str, nazov: &str, n: u64) -> String {
    format!(r#"{{"format":"skuska","verzia":1,"zariadenie":"{kto}","z":"{nazov}","n":{n}}}"#)
}
pub fn cislo(t: &str) -> u64 {
    json::rozober(t.as_bytes()).unwrap().kluc("n").and_then(Json::cele).unwrap()
}
pub fn cudzie(k: &Klient) -> Vec<String> {
    let mut v: Vec<String> = k.cudzie().map(String::from).collect();
    v.sort();
    v
}

/// Program po každom kole: prevezme svoje osirelé záznamy, spojí novšie a povie, čo v záznamoch má byť. `len_tu` je
/// číslo, ktoré platí len pre tento počítač. Vráti `true`, keď si dal nové označenie.
fn dorovnaj(
    kto: &mut String,
    k: &mut Klient,
    o: &mut Pocitac,
    ma: &mut BTreeMap<String, u64>,
    len_tu: Option<u64>,
) -> bool {
    let mut nove: Vec<String> = std::iter::from_fn(|| k.zober_novsi()).map(|x| x.1).collect();
    for (m, t) in k.zmiznute().map(|z| (z.0.to_string(), z.1.to_string())).collect::<Vec<_>>() {
        k.prevzate(&m);
        if t.contains(&format!("\"{kto}\"")) {
            nove.push(t);
        }
    }
    for t in nove {
        let m = ma.entry(nazov_z(&t)).or_default();
        *m = cislo(&t).max(*m);
    }
    ma.extend(len_tu.map(|n| ("tu".to_string(), n)));
    let kopia = k.skopirovany();
    if kopia {
        kto.push('x');
        kto.push_str(&(dalsie(&mut o.nahoda) % 1_000_000).to_string());
        k.nova_totoznost(kto);
    }
    for nazov in k.nase().filter(|n| !ma.contains_key(*n)).map(String::from).collect::<Vec<_>>() {
        k.zmaz(&nazov);
    }
    for (nazov, c) in ma {
        k.nastav(nazov, &obsah_z(kto, nazov, *c), 60, o).unwrap();
    }
    kopia
}

/// Jeden priebeh: `krokov` náhodných udalostí, potom tri dni pokoja a kontrola, že každý vidí presne to, čo majú ostatní.
pub fn beh(beh: u64, krokov: usize, kluce: &dyn Fn() -> Kluce, s: &mut dyn Skuska) -> usize {
    let novy = |kto: &str, t: &str| Klient::novy(kluce(), kto, Stav::citaj(t).unwrap_or_default());
    let pocitac = |i: usize| Pocitac {
        teraz: 1_766_950_000,
        nahoda: 0x9e37_79b9 + beh * 10 + i as u64,
        ulozeny: String::new(),
    };
    let mut x = 0x1234_5678_9abc_def1 ^ (beh.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut kto: Vec<String> = (0..3).map(|i| format!("p{i}")).collect();
    let mut p: Vec<(Klient, Pocitac)> = (0..3).map(|i| (novy(&kto[i], ""), pocitac(i))).collect();
    // čo má kto v záznamoch: názov → číslo, ktoré len rastie
    let mut ma: Vec<BTreeMap<String, u64>> = vec![BTreeMap::new(); 3];
    let mut zalohy: Vec<(String, String)> = (0..3).map(|i| (kto[i].clone(), String::new())).collect();
    let (mut n, mut obnov, mut obnov_servera, mut opustene, mut zmien) = (0, [0; 3], 0, false, 0);
    s.zalohuj();
    for _ in 0..krokov {
        let i = (dalsie(&mut x) % 3) as usize;
        let nazov = format!("z{}", dalsie(&mut x) % 5);
        let (k, o) = &mut p[i];
        o.teraz += (dalsie(&mut x) % 400) as i64;
        match dalsie(&mut x) % 200 {
            0..=59 => {
                n += 1;
                ma[i].insert(nazov, n);
            }
            60..=69 => drop(ma[i].remove(&nazov)),
            70..=77 => *k = novy(&kto[i], &o.ulozeny),
            78 => zalohy[i] = (kto[i].clone(), o.ulozeny.clone()),
            79 => {
                kto[i].clone_from(&zalohy[i].0);
                *k = novy(&kto[i], &zalohy[i].1);
                obnov[i] += 1;
            }
            80..=81 => s.zalohuj(),
            82 => {
                s.obnov();
                obnov_servera += 1;
            }
            83..=84 => s.zabudni(),
            v => {
                s.poruchy(v % 10 == 1, v % 10 == 2, (v % 10 == 3).then(|| odpoved(503, "")));
                k.kolo(s, o, v % 10 == 4);
                s.poruchy(false, false, None);
            }
        }
        if dorovnaj(&mut kto[i], k, o, &mut ma[i], None) {
            // jedna obnova počítača to nikdy nespôsobí; dve alebo jedna spolu s obnovou servera áno, a nič sa nestratí
            assert!(obnov[i] > 0 && obnov[i] + obnov_servera > 1, "beh {beh}, program {i}: nie je kópia");
            zmien += 1;
            opustene = true;
        }
    }
    for _ in 0..6 {
        for (i, (k, o)) in p.iter_mut().enumerate() {
            o.teraz += 43_200;
            k.kolo(s, o, true);
            opustene |= dorovnaj(&mut kto[i], k, o, &mut ma[i], None);
        }
    }
    for (i, (k, _)) in p.iter().enumerate() {
        assert!(k.odoslane(), "beh {beh}, program {i}");
        let ostatni = (0..3).filter(|j| *j != i);
        let mut caka: Vec<String> = ostatni
            .flat_map(|j| ma[j].iter().map(|(z, c)| obsah_z(&kto[j], z, *c)).collect::<Vec<_>>())
            .collect();
        caka.sort();
        let mut vidi = cudzie(k);
        // záznamy pod označením, ktoré už nikto nemá, zmaže server po 90 dňoch
        vidi.retain(|t| !opustene || kto.iter().any(|x| t.contains(&format!("\"{x}\""))));
        assert_eq!(vidi, caka, "beh {beh}, program {i}");
    }
    if !opustene {
        assert_eq!(
            s.zaznamov(),
            ma.iter().map(BTreeMap::len).sum::<usize>(),
            "beh {beh}: na serveri nič navyše"
        );
    }
    zmien
}

/// Skopírovaný disk: druhý a tretí počítač majú od polovice ten istý uložený stav aj označenie a oba sa používajú
/// ďalej. Vráti, koľko si ich zmenilo označenie.
pub fn kopia(beh: u64, kluce: &dyn Fn() -> Kluce, s: &mut dyn Skuska) -> usize {
    let novy = |kto: &str, t: &str| Klient::novy(kluce(), kto, Stav::citaj(t).unwrap_or_default());
    let mut x = 0x0fed_cba9_8765_4321 ^ (beh.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut kto: Vec<String> = ["p0", "p1", "p1"].map(String::from).into();
    let mut p: Vec<(Klient, Pocitac)> = (0..3)
        .map(|i| {
            let nahoda = 0x51f1_5eed + beh * 10 + i as u64;
            (novy(&kto[i], ""), Pocitac { teraz: 1_766_950_000, nahoda, ulozeny: String::new() })
        })
        .collect();
    let mut ma: Vec<BTreeMap<String, u64>> = vec![BTreeMap::new(); 3];
    let (mut n, mut zmien) = (10, [0; 3]);
    for krok in 0..400 {
        if krok == 100 {
            let (stav, teraz) = (p[1].1.ulozeny.clone(), p[1].1.teraz);
            p[2].1.teraz = teraz;
            // niekedy sa disk skopíroval ešte pred zapnutím synchronizácie: spoločné je len označenie
            if !beh.is_multiple_of(3) {
                p[2].0 = novy("p1", &stav);
                ma[2] = ma[1].clone();
            }
        }
        let i = (dalsie(&mut x) % if krok < 100 { 2 } else { 3 }) as usize;
        let nazov = format!("z{}", dalsie(&mut x) % 5);
        let (k, o) = &mut p[i];
        o.teraz += (dalsie(&mut x) % 2_000) as i64;
        match dalsie(&mut x) % 100 {
            0..=19 => {
                n += 1;
                ma[i].insert(nazov, n);
            }
            20..=24 => drop(ma[i].remove(&nazov)),
            25..=29 => {
                // uloží sa aj označenie, preto nové spustenie pokračuje pod ním
                o.uloz(k.stav());
                *k = novy(&kto[i], &o.ulozeny);
            }
            v => {
                s.poruchy(v % 20 == 1, v % 20 == 2, (v % 20 == 3).then(|| odpoved(503, "")));
                k.kolo(s, o, false);
                s.poruchy(false, false, None);
            }
        }
        zmien[i] += usize::from(dorovnaj(&mut kto[i], k, o, &mut ma[i], Some(i as u64)));
    }
    for _ in 0..12 {
        for (i, (k, o)) in p.iter_mut().enumerate() {
            o.teraz += 43_200;
            k.kolo(s, o, true);
            zmien[i] += usize::from(dorovnaj(&mut kto[i], k, o, &mut ma[i], Some(i as u64)));
        }
    }
    assert!(zmien[0] == 0 && zmien[1] < 2 && zmien[2] < 2, "beh {beh}: zmeny {zmien:?}");
    assert_ne!(kto[1], kto[2], "beh {beh}: kópia sa nenašla");
    for (i, (k, _)) in p.iter().enumerate() {
        assert!(k.odoslane(), "beh {beh}, program {i}");
        let mut caka: Vec<String> = (0..3)
            .filter(|j| *j != i)
            .flat_map(|j| ma[j].iter().map(|(z, c)| obsah_z(&kto[j], z, *c)).collect::<Vec<_>>())
            .collect();
        caka.sort();
        let mut vidi = cudzie(k);
        vidi.retain(|t| kto.iter().any(|x| t.contains(&format!("\"{x}\""))));
        assert_eq!(vidi, caka, "beh {beh}, program {i}");
    }
    zmien.iter().sum()
}
