//! Miestny nástroj pred prestavbou HiDPI (nie je v repozitári): snímky jadra pri mierke 1 v typických stavoch.
//! `POHLAD_REF=zapis cargo test --release -p orchidea-pohlad --test mierka_rozhrania_ref -- --ignored` uloží
//! odtlačky do /tmp/pohlad_ref, bez premennej ich porovná – po prestavbe musí byť mierka 1 bod po bode rovnaká.

use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
use orchidea_pohlad::prehliadac::{Povel, Prehliadac, Vstup};
use std::path::Path;
use std::sync::Arc;

fn cakaj(p: &mut Prehliadac) {
    let start = std::time::Instant::now();
    while p.pracuje() && start.elapsed() < std::time::Duration::from_secs(30) {
        p.spracuj_pozadie();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    p.spracuj_pozadie();
}

fn odtlacok(b: &[u32]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &x in b {
        h ^= x as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn fotky(koren: &Path) {
    std::fs::create_dir_all(koren).unwrap();
    for (i, m) in ["a.png", "b.png", "c.png"].iter().enumerate() {
        let mut v = Vec::with_capacity(64 * 48 * 3);
        for y in 0..48u32 {
            for x in 0..64u32 {
                v.extend_from_slice(&[(x * 4) as u8, (y * 5) as u8, 60 * i as u8 + 30]);
            }
        }
        let o = Obraz::novy(64, 48, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        std::fs::write(koren.join(m), orchidea_formaty::zapis(&o, orchidea_formaty::Format::Png).unwrap())
            .unwrap();
    }
}

#[test]
#[ignore]
fn snimky_pri_mierke_1() {
    let koren = std::env::temp_dir().join("pohlad_ref_fotky");
    let _ = std::fs::remove_dir_all(&koren);
    fotky(&koren);
    let zapis = std::env::var("POHLAD_REF").as_deref() == Ok("zapis");
    let ciel = Path::new("/tmp/pohlad_ref");
    std::fs::create_dir_all(ciel).unwrap();
    let mut zle = Vec::new();
    for (w, h) in [(1400usize, 900usize), (1000, 700), (700, 500)] {
        let stavy: Vec<(&str, Vec<Vstup>)> = vec![
            ("zaklad", vec![]),
            ("napoveda", vec![Vstup::Povel(Povel::Napoveda)]),
            ("nastavenia", vec![Vstup::Povel(Povel::Nastavenia)]),
            ("kos", vec![Vstup::Povel(Povel::DoKosa)]),
            ("orezanie", vec![Vstup::Povel(Povel::Orezat)]),
            ("pas_udaje", vec![Vstup::Povel(Povel::Pas), Vstup::Povel(Povel::Udaje)]),
            ("bez_panela", vec![Vstup::Povel(Povel::Panel)]),
            ("katalog", vec![Vstup::Povel(Povel::Katalog)]),
        ];
        for (meno, vstupy) in stavy {
            let mut p = Prehliadac::novy(Arc::new(|| {}));
            p.nastav_kos(koren.join("Trash"));
            p.nastav_katalog(koren.join("herbar.txt"));
            p.vstup(Vstup::Velkost { sirka: w, vyska: h });
            p.vstup(Vstup::Otvor(koren.join("b.png")));
            cakaj(&mut p);
            for v in vstupy {
                p.vstup(v);
                cakaj(&mut p);
            }
            let mut pl = orchidea_pismo::Platno::nove(w, h, 0);
            p.vykresli(&mut pl);
            let o = odtlacok(&pl.body);
            let subor = ciel.join(format!("{meno}_{w}x{h}.txt"));
            if zapis {
                std::fs::write(&subor, format!("{o:016x}")).unwrap();
            } else {
                let stary = std::fs::read_to_string(&subor).unwrap_or_default();
                if stary != format!("{o:016x}") {
                    zle.push(format!("{meno}_{w}x{h}"));
                }
            }
        }
    }
    // zvýraznenie pod myšou: prvý bod lišty a pravého panela, ktorý zmení obraz (zásahy myšou pri mierke)
    for (w, h) in [(1400usize, 900usize), (1000, 700)] {
        let novy = || {
            let mut p = Prehliadac::novy(Arc::new(|| {}));
            p.vstup(Vstup::Velkost { sirka: w, vyska: h });
            p.vstup(Vstup::Otvor(koren.join("b.png")));
            cakaj(&mut p);
            p
        };
        let snimka = |p: &mut Prehliadac| {
            let mut pl = orchidea_pismo::Platno::nove(w, h, 0);
            p.vykresli(&mut pl);
            odtlacok(&pl.body)
        };
        let zaklad = snimka(&mut novy());
        let mut riadok = String::new();
        let body = (0..w / 8)
            .map(|i| (i as f32 * 8.0 + 4.0, 20.0))
            .chain((0..h / 6).map(|j| (w as f32 - 150.0, j as f32 * 6.0 + 60.0)));
        for (x, y) in body {
            let mut p = novy();
            p.vstup(Vstup::Mys { x, y });
            let o = snimka(&mut p);
            if o != zaklad {
                riadok += &format!("{x},{y}={o:016x}\n");
            }
        }
        let subor = ciel.join(format!("mys_{w}x{h}.txt"));
        if zapis {
            std::fs::write(&subor, &riadok).unwrap();
        } else if std::fs::read_to_string(&subor).unwrap_or_default() != riadok {
            zle.push(format!("mys_{w}x{h}"));
        }
    }
    let _ = std::fs::remove_dir_all(&koren);
    assert!(zle.is_empty(), "zmenené pri mierke 1: {zle:?}");
}

#[test]
#[ignore]
fn cas_kreslenia_pri_mierke() {
    let koren = std::env::temp_dir().join("pohlad_ref_cas");
    let _ = std::fs::remove_dir_all(&koren);
    fotky(&koren);
    for (w, h, m) in [(1400usize, 900usize, 1.0f32), (2100, 1350, 1.5), (2800, 1800, 2.0)] {
        let mut p = Prehliadac::novy(Arc::new(|| {}));
        p.vstup(Vstup::Mierka(m));
        p.vstup(Vstup::Velkost { sirka: w, vyska: h });
        p.vstup(Vstup::Otvor(koren.join("b.png")));
        cakaj(&mut p);
        let mut pl = orchidea_pismo::Platno::nove(w, h, 0);
        p.vykresli(&mut pl);
        let t = std::time::Instant::now();
        for _ in 0..20 {
            p.vykresli(&mut pl);
        }
        eprintln!("CAS {w}x{h} m={m}: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
    }
    let _ = std::fs::remove_dir_all(&koren);
}
