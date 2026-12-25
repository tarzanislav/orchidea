//! Skúšky relácie IPTV: čiastočné prekreslenie Živej TV (H57-3 mriežka a kategórie, **H458** klávesnica
//! hľadania) – výrezy bod po bode ako celé kreslenie.

use super::*;

/// **H458 (vlastník 25. 12. na 02: „v IPTV to zamŕza už počas cesty k písmenku“):** v klávesnici hľadania Živej
/// TV každý pohyb (▲ ▼ ◀ ▶) aj písmeno prenesie len zmenené časti – nie „len menu“ (zameraný kláves by sa na
/// televízore nepohol) ani celú obrazovku – a obraz po nich je bod po bode rovnaký ako celé kreslenie.
#[test]
fn h458_hladanie_klavesnica_len_casti() {
    use orchidea_tv::Kluc;
    use orchidea_tv::iptv::CastIptv as C;
    let v = vzhlad();
    let nova = || {
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.minuta(1_800_000_000, 3600);
        r.sprava(SpravaIptv::Stanice(Box::new(udaje(2_000))));
        r
    };
    let stav = |r: &RelaciaIptv| match &r.obrazovka {
        ObrazovkaIptv::Stanice(z) => (z.menu().zamerana(), z.menu().v_menu(), z.pise_text()),
        _ => panic!("Živá TV"),
    };
    let (mut r, mut vzor) = (nova(), nova());
    for r in [&mut r, &mut vzor] {
        while !stav(r).1 {
            r.kluc(Kluc::Vlavo);
        }
        for _ in 0..30 {
            if stav(r).0 == Some(C::Hladat) {
                break;
            }
            r.kluc(Kluc::Dole);
        }
        r.kluc(Kluc::Ok);
        assert!(stav(r).2, "hľadanie otvorené");
    }
    let k = r.kresli(&v).unwrap();
    let (sirka, vyska) = (k.p.sirka, k.p.vyska);
    let mut tv = k.p.body.clone();
    r.vrat_kreslic(k);
    let mut casti_spolu = 0;
    for kl in [
        Kluc::Dole,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Ok,
        Kluc::Hore,
        Kluc::Vlavo,
        Kluc::Ok,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Znak('a'),
        Kluc::Zmaz,
        Kluc::Hore,
    ] {
        let krok = r.kluc(kl).krok;
        vzor.kluc(kl);
        match krok {
            KrokIptv::Nic => {}
            KrokIptv::KresliOblast(c) => {
                let c = r.kresli_casti(&v, &c).unwrap_or_else(|| panic!("{kl:?}: výrezy"));
                casti_spolu += 1;
                for (o, p) in &c {
                    let (x0, y0) = (o.x.round() as usize, o.y.round() as usize);
                    assert!(x0 + p.sirka <= sirka && y0 + p.vyska <= vyska);
                    // kláves a pole – malé časti, nie celá obrazovka
                    assert!(p.sirka * p.vyska < sirka * vyska / 4, "{kl:?}: časť {o:?}");
                    for y in 0..p.vyska {
                        let i = (y0 + y) * sirka + x0;
                        tv[i..i + p.sirka].copy_from_slice(&p.body[y * p.sirka..(y + 1) * p.sirka]);
                    }
                }
            }
            x => panic!("{kl:?}: {x:?} – v klávesnici hľadania len časti"),
        }
        let cele = vzor.kresli(&v).unwrap();
        let rozdiel = tv.iter().zip(cele.p.body.iter()).filter(|(a, b)| a != b).count();
        vzor.vrat_kreslic(cele);
        assert_eq!(rozdiel, 0, "{kl:?}: {rozdiel} bodov iných ako celé kreslenie");
    }
    assert!(casti_spolu >= 10, "krokov s časťami {casti_spolu}");
    // Späť zavrie hľadanie – celé kreslenie
    assert!(matches!(r.kluc(Kluc::Spat).krok, KrokIptv::Kresli));
}

/// H57-3 (C 1f9de5d): pohyb v mriežke a kategóriách Živej TV prenesie len zmenené časti – obraz po nich je bod
/// po bode rovnaký ako celé kreslenie; aj dva kroky naraz (spoločný obdĺžnik).
#[test]
fn h57_3_casti_zivej_tv_ako_cele_kreslenie() {
    use orchidea_tv::Kluc;
    let v = vzhlad();
    for (mierka, rozbalene) in [(2.0 / 3.0, false), (1.0, false), (1.0, true)] {
        let nova = || {
            let (mut r, _) = RelaciaIptv::nova(stupnica(), mierka);
            r.minuta(1_800_000_000, 3600);
            r.sprava(SpravaIptv::Stanice(Box::new(UdajeStanic { menu_rozbalene: rozbalene, ..udaje(40) })));
            r
        };
        let (mut r, mut vzor) = (nova(), nova());
        let k = r.kresli(&v).unwrap();
        let (sirka, vyska) = (k.p.sirka, k.p.vyska);
        let mut tv = k.p.body;
        let prenes =
            |tv: &mut Vec<u32>, casti: &[(orchidea_tv::navigacia::Obdlznik, orchidea_pismo::Platno)]| {
                for (c, p) in casti {
                    let x0 = (c.x * mierka).round() as usize;
                    let y0 = (c.y * mierka).round() as usize;
                    assert!(x0 + p.sirka <= sirka && y0 + p.vyska <= vyska);
                    for y in 0..p.vyska {
                        let i = (y0 + y) * sirka + x0;
                        tv[i..i + p.sirka].copy_from_slice(&p.body[y * p.sirka..(y + 1) * p.sirka]);
                    }
                }
            };
        let mut casti_spolu = 0;
        // jednotlivé kroky
        for kl in [Kluc::Vpravo, Kluc::Vpravo, Kluc::Dole, Kluc::Vlavo, Kluc::Dole, Kluc::Dole, Kluc::Hore] {
            let krok = r.kluc(kl).krok;
            vzor.kluc(kl);
            match krok {
                KrokIptv::Nic => continue,
                KrokIptv::KresliOblast(c) => match r.kresli_casti(&v, &c) {
                    Some(c) => {
                        casti_spolu += 1;
                        prenes(&mut tv, &c);
                    }
                    None => tv = r.kresli(&v).unwrap().p.body,
                },
                KrokIptv::Kresli => tv = r.kresli(&v).unwrap().p.body,
                x => panic!("{mierka} {kl:?}: {x:?}"),
            }
            let cele = vzor.kresli(&v).unwrap().p.body;
            let rozdiel = tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count();
            assert_eq!(rozdiel, 0, "{mierka} {kl:?}: {rozdiel} bodov iných ako celé kreslenie");
        }
        assert!(casti_spolu >= 4, "{mierka}: krokov len s časťami {casti_spolu}");
        // dva kroky naraz (podržaná šípka) – spoločný obdĺžnik
        let (a, b) = (r.kluc(Kluc::Vpravo).krok, r.kluc(Kluc::Dole).krok);
        vzor.kluc(Kluc::Vpravo);
        vzor.kluc(Kluc::Dole);
        let (KrokIptv::KresliOblast(mut pa), KrokIptv::KresliOblast(pb)) = (a, b) else {
            panic!("dva kroky")
        };
        pa.extend(pb);
        let c = r.kresli_casti(&v, &pa).expect("časti oboch klávesov");
        prenes(&mut tv, &c);
        let cele = vzor.kresli(&v).unwrap().p.body;
        assert_eq!(tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count(), 0, "{mierka}: dva kroky");
    }
}
