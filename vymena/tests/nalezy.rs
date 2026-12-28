//! Nálezy nezávislej kontroly (28. 12. 2026), každý má skúšku, že je opravený. Bežia len so službou v pamäti.

mod sluzba;

use sluzba::nahoda::Pocitac;
use sluzba::{Server, odpoved};

use orchidea_vymena::{
    Klient, Kluce, Kolo, Metoda, Odpoved, Sluzba, Stav, Tajomstvo, Volanie, Zalozenie, Zastavene, Zrusenie,
};

fn kluce() -> Kluce {
    Kluce::z_tajomstva(&Tajomstvo::nove([5; 16]))
}
fn pocitac(i: u64) -> Pocitac {
    Pocitac { teraz: 1_766_950_000, nahoda: 0x9e37_79b9 + i, ulozeny: String::new() }
}
fn obsah(kto: &str, n: u64) -> String {
    format!(r#"{{"format":"skuska","verzia":1,"zariadenie":"{kto}","n":{n}}}"#)
}

/// N1: nepoctivý server (alebo pokazená odpoveď) raz pošle pod naším menom nečitateľný obal s najvyšším poradím.
/// Neoverenému číslu klient neverí, záznam zapíše pod novým menom a pokračuje.
#[test]
fn n1_neoverene_poradie_nezablokuje_zaznam() {
    let mut s = Server::nova(&kluce());
    let (mut a, mut oa) = (Klient::novy(kluce(), "a", Stav::default()), pocitac(1));
    a.nastav("x", &obsah("a", 1), 0, &mut oa).unwrap();
    assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Hotovo);
    assert!(a.odoslane());
    let meno = s.d.as_ref().unwrap().zaznamy.keys().next().unwrap().clone();
    let cislo = s.d.as_ref().unwrap().cislo;

    // jediná podvrhnutá odpoveď; obal ani nie je šifra
    let podvrh = format!(
        r#"{{"cislo":{cislo},"dalsie":false,"nacitaj_vsetko":false,"zaznamy":[{{"meno":"{meno}","poradie":9007199254740991,"cislo":{cislo},"obal":"T1Yx"}}],"zmazane":[]}}"#
    );
    s.dalej = Some(odpoved(200, podvrh));
    oa.teraz += 600;
    a.kolo(&mut s, &mut oa, false);

    // server je odteraz poctivý, človek zmení údaje, prejde rok, program sa spustí znova
    for den in 0..365 {
        oa.teraz += 86_400;
        a.nastav("x", &obsah("a", 100 + den), 0, &mut oa).unwrap();
        a.kolo(&mut s, &mut oa, true);
        if den == 100 {
            a = Klient::novy(kluce(), "a", Stav::citaj(&oa.ulozeny).unwrap());
        }
    }
    assert!(a.odoslane() && !a.treba_zapisat(oa.teraz));
    assert_eq!(s.d.as_ref().unwrap().zaznamy.len(), 1, "záznam pod starým menom je zmazaný");
    let mut b = Klient::novy(kluce(), "b", Stav::default());
    let mut ob = pocitac(2);
    ob.teraz = oa.teraz;
    b.kolo(&mut s, &mut ob, false);
    assert_eq!(b.cudzie().collect::<Vec<_>>(), [obsah("a", 464)], "druhý počítač vidí posledný stav");
}

/// N2: odpoveď na založenie sa stratí. Druhý pokus s tým istým tajomstvom je úspech; že ho program má, skúša
/// `vymena_nalezy.rs`.
#[test]
fn n2_stratena_odpoved_pri_zalozeni() {
    let mut s = Server::default();
    let mut a = Klient::novy(kluce(), "a", Stav::default());
    s.strat_odpoved = true;
    assert_eq!(a.zaloz(&mut s, "spravny"), Zalozenie::Neskor);
    assert!(s.d.is_some(), "domácnosť na serveri vznikla");
    assert_eq!(a.zaloz(&mut s, "spravny"), Zalozenie::Hotovo);
}

/// N3: 404 pri „Zmazať všetko zo servera“ znamená len, že server tento prístup alebo adresu nepozná.
#[test]
fn n3_zmazanie_vsetkeho_pri_404_nie_je_uspech() {
    let mut s = Server::nova(&kluce());
    let (mut a, mut oa) = (Klient::novy(kluce(), "a", Stav::default()), pocitac(1));
    a.nastav("x", &obsah("a", 1), 0, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, false);
    s.dalej = Some(odpoved(404, r#"{"chyba":"nenajdene"}"#));
    assert_eq!((a.zrus_domacnost(&mut s), a.zastavene()), (Zrusenie::Neznama, Some(Zastavene::Neznama)));
    assert!(!s.zrusena && s.d.as_ref().unwrap().zaznamy.len() == 1, "na serveri všetko ostalo");
    assert_eq!((a.zrus_domacnost(&mut s), a.zastavene()), (Zrusenie::Hotovo, Some(Zastavene::Zrusena)));
}

/// N4: program príde o označenie (súbor stav-titulov.json sa nedá prečítať), uložený stav výmeny ostane. Klient
/// starý obsah programu vráti a zo servera ho zmaže, až keď si ho program prevzal.
#[test]
fn n4_stratene_oznacenie_nezahodi_vlastny_obsah() {
    let mut s = Server::nova(&kluce());
    let (mut a, mut oa) = (Klient::novy(kluce(), "stare", Stav::default()), pocitac(1));
    a.nastav("x", &obsah("stare", 7), 0, &mut oa).unwrap();
    assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Hotovo);
    assert!(oa.ulozeny.contains(r#"\"n\":7"#), "obsah je v uloženom stave");

    let mut a = Klient::novy(kluce(), "nove", Stav::citaj(&oa.ulozeny).unwrap());
    a.kolo(&mut s, &mut oa, true);
    assert_eq!(s.d.as_ref().unwrap().zaznamy.len(), 1, "kým si ho program neprevezme, nič sa nemaže");
    let mut a = Klient::novy(kluce(), "nove", Stav::citaj(&oa.ulozeny).unwrap());
    assert_eq!(a.zober_novsi(), Some(("x".into(), obsah("stare", 7))), "ani nové spustenie ho nestratí");
    assert!(a.zober_novsi().is_none());
    a.nastav("x", &obsah("nove", 7), 0, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, true);
    assert_eq!(s.d.as_ref().unwrap().zaznamy.len(), 1);
    let (mut b, mut ob) = (Klient::novy(kluce(), "b", Stav::default()), pocitac(2));
    b.kolo(&mut s, &mut ob, false);
    assert_eq!(b.cudzie().collect::<Vec<_>>(), [obsah("nove", 7)]);
}

/// N5: nepoctivý server posiela pri čítaní všetkého vymyslené mená: tisíc strán po dvetisíc. Klient si pamätá len
/// mená, ktoré pozná.
#[test]
fn n5_vymyslene_mena_sa_nepamataju() {
    struct Zly {
        strana: u64,
        volani: usize,
    }
    impl Sluzba for Zly {
        fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
            assert_eq!(v.metoda, Metoda::Get);
            self.volani += 1;
            self.strana += 1;
            let mut z = Vec::new();
            for i in 0..2000u64 {
                let b = (u128::from(self.strana) << 64 | u128::from(i)).to_be_bytes();
                let meno = orchidea_vymena::Meno::nove(b).text();
                z.push(format!(r#"{{"meno":"{meno}","poradie":1,"cislo":{},"obal":""}}"#, self.strana));
            }
            let t = format!(
                r#"{{"cislo":{},"dalsie":true,"nacitaj_vsetko":false,"zaznamy":[{}],"zmazane":[]}}"#,
                self.strana,
                z.join(",")
            );
            Some(odpoved(200, t))
        }
    }
    let mut s = Zly { strana: 0, volani: 0 };
    let (mut a, mut oa) = (Klient::novy(kluce(), "a", Stav::default()), pocitac(1));
    assert!(matches!(a.kolo(&mut s, &mut oa, false), Kolo::Cakaj(_)));
    assert_eq!(s.volani, 1000, "jedno kolo = tisíc strán");
    let pamat = format!("{:?}", a.stav()).len();
    assert!(pamat < 1000, "v pamäti ostalo {pamat} znakov");
}

/// N6: záznam, ktorý server odmietol (400 alebo 413), sa skúša znova raz za deň a program o ňom vie povedať.
#[test]
fn n6_odmietnuty_zaznam_sa_skusa_raz_za_den() {
    struct Odmietni<'a>(&'a mut Server, bool);
    impl Sluzba for Odmietni<'_> {
        fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
            if self.1 && v.metoda == Metoda::Put {
                return Some(odpoved(413, r#"{"chyba":"privelky_zaznam"}"#));
            }
            self.0.volaj(v)
        }
    }
    let mut s = Server::nova(&kluce());
    let (mut a, mut oa) = (Klient::novy(kluce(), "a", Stav::default()), pocitac(1));
    a.nastav("x", &obsah("a", 1), 0, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, false);
    a.nastav("x", &obsah("a", 2), 0, &mut oa).unwrap();
    assert_eq!(a.kolo(&mut Odmietni(&mut s, true), &mut oa, false), Kolo::Hotovo);
    assert!(!a.odoslane() && a.odmietnute());
    let zapisov = s.zapisov;
    oa.teraz += 3600;
    a.kolo(&mut s, &mut oa, true);
    assert_eq!(s.zapisov, zapisov, "ten istý obsah nie skôr ako o deň");
    oa.teraz += 86_400;
    a.kolo(&mut s, &mut oa, true);
    assert_eq!((s.zapisov, a.odoslane(), a.odmietnute()), (zapisov + 1, true, false));
}

/// N7: potvrdenie zápisu s hodinami o 80 dní vpredu (napríklad zlý dátum po výmene batérie), potom sa hodiny
/// opravia. Nezmenený záznam sa aj tak obnovuje najmenej raz za 30 dní.
#[test]
fn n7_hodiny_vpredu_neodlozia_obnovenie_zaznamu() {
    let mut s = Server::nova(&kluce());
    let (mut a, mut oa) = (Klient::novy(kluce(), "a", Stav::default()), pocitac(1));
    a.nastav("x", &obsah("a", 1), 0, &mut oa).unwrap();
    oa.teraz += 80 * 86_400;
    assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Hotovo);
    oa.teraz -= 80 * 86_400;
    let zapisov = s.zapisov;
    for _ in 0..95 {
        oa.teraz += 86_400;
        assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Hotovo);
    }
    assert!((4..=6).contains(&(s.zapisov - zapisov)), "{}", s.zapisov - zapisov);
}

// ---------------------------------------------------------------------------------------------------------------
// Náhodné priebehy navyše: hodiny skáču dopredu aj dozadu, server upratuje (maže záznamy ako po 90 dňoch),
// zápis občas dostane 507 alebo 429. Ostatné je ako v `sluzba::nahoda::beh`.
// ---------------------------------------------------------------------------------------------------------------

use orchidea_media::json::{self, Json};
use std::collections::BTreeMap;

fn dalsie(x: &mut u64) -> u64 {
    *x ^= *x << 13;
    *x ^= *x >> 7;
    *x ^= *x << 17;
    *x
}
fn obsah_z(kto: &str, nazov: &str, n: u64) -> String {
    format!(r#"{{"format":"skuska","verzia":1,"zariadenie":"{kto}","z":"{nazov}","n":{n}}}"#)
}
fn pole(t: &str, k: &str) -> Json {
    json::rozober(t.as_bytes()).unwrap().kluc(k).cloned().unwrap()
}

/// Služba v pamäti, ktorá vie raz odpovedať na zápis inak.
struct Sk {
    s: Server,
    zaloha: Option<sluzba::Domacnost>,
    na_put: Option<Odpoved>,
}
impl Sluzba for Sk {
    fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
        if v.metoda == Metoda::Put
            && let Some(o) = self.na_put.take()
        {
            return Some(o);
        }
        self.s.volaj(v)
    }
}

/// Program po kole: ako `sluzba::nahoda::dorovnaj`.
fn dorovnaj(kto: &mut String, k: &mut Klient, o: &mut Pocitac, ma: &mut BTreeMap<String, u64>) -> bool {
    let mut nove: Vec<String> = std::iter::from_fn(|| k.zober_novsi()).map(|x| x.1).collect();
    for (m, t) in k.zmiznute().map(|z| (z.0.to_string(), z.1.to_string())).collect::<Vec<_>>() {
        k.prevzate(&m);
        if t.contains(&format!("\"{kto}\"")) {
            nove.push(t);
        }
    }
    for t in nove {
        let m = ma.entry(pole(&t, "z").text().unwrap()).or_default();
        *m = pole(&t, "n").cele().unwrap().max(*m);
    }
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

/// Vráti (zbytočne nových označení, popis prvého z nich).
fn beh2(beh: u64, krokov: usize, skoky: bool) -> (usize, Option<String>) {
    let novy = |kto: &str, t: &str| Klient::novy(kluce(), kto, Stav::citaj(t).unwrap_or_default());
    let mut s = Sk { s: Server::nova(&kluce()), zaloha: None, na_put: None };
    s.zaloha = s.s.d.clone();
    let mut x = 0x0bad_5eed_1234_5678 ^ (beh.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut kto: Vec<String> = (0..3).map(|i| format!("p{i}")).collect();
    let mut p: Vec<(Klient, Pocitac)> = (0..3)
        .map(|i| {
            (
                novy(&kto[i], ""),
                Pocitac {
                    teraz: 1_766_950_000,
                    nahoda: 0x9e37_79b9 + beh * 10 + i as u64,
                    ulozeny: String::new(),
                },
            )
        })
        .collect();
    let mut ma: Vec<BTreeMap<String, u64>> = vec![BTreeMap::new(); 3];
    let (mut n, mut obnov, mut obnov_servera) = (0u64, [0usize; 3], 0usize);
    let (mut zbytocne, mut popis, mut opustene) = (0, None, false);
    for krok in 0..krokov {
        let i = (dalsie(&mut x) % 3) as usize;
        let nazov = format!("z{}", dalsie(&mut x) % 5);
        let (k, o) = &mut p[i];
        o.teraz += (dalsie(&mut x) % 400) as i64;
        let v = dalsie(&mut x) % 240;
        match v {
            0..=59 => {
                n += 1;
                ma[i].insert(nazov, n);
            }
            60..=69 => drop(ma[i].remove(&nazov)),
            70..=77 => *k = novy(&kto[i], &o.ulozeny),
            80..=81 => s.zaloha = s.s.d.clone(),
            82 => {
                s.s.d = s.zaloha.clone();
                obnov_servera += 1;
            }
            83..=84 => {
                let d = s.s.d.as_mut().unwrap();
                (d.zabudnute, d.zmazane) = (d.cislo, BTreeMap::new());
            }
            // hodiny tohto počítača: ďaleko dopredu, alebo dozadu
            200..=205 if skoky => o.teraz += 86_400 * (1 + (dalsie(&mut x) % 45) as i64),
            206..=209 if skoky => o.teraz -= 3_600 * (1 + (dalsie(&mut x) % 100) as i64),
            // upratovanie servera: jeden náhodný záznam zmizne ako po 90 dňoch
            210..=219 => {
                let d = s.s.d.as_mut().unwrap();
                let mena: Vec<String> = d.zaznamy.keys().cloned().collect();
                if !mena.is_empty() {
                    let m = &mena[(dalsie(&mut x) % mena.len() as u64) as usize];
                    d.zaznamy.remove(m);
                    d.cislo += 1;
                    d.zmazane.insert(m.clone(), d.cislo);
                }
            }
            _ => {
                match v {
                    220..=224 => s.na_put = Some(odpoved(507, "")),
                    225..=229 => {
                        s.na_put = Some(Odpoved { stav: 429, pockaj_s: Some(900), telo: String::new() })
                    }
                    _ => {}
                }
                (s.s.strat_odpoved, s.s.bez_siete) = (v % 10 == 1, v % 10 == 2);
                s.s.dalej = (v % 10 == 3).then(|| odpoved(503, ""));
                k.kolo(&mut s, o, v % 10 == 4);
                (s.s.strat_odpoved, s.s.bez_siete, s.s.dalej, s.na_put) = (false, false, None, None);
            }
        }
        if dorovnaj(&mut kto[i], k, o, &mut ma[i]) {
            opustene = true;
            if obnov[i] + obnov_servera < 2 {
                zbytocne += 1;
                popis.get_or_insert(format!("beh {beh}, krok {krok}, program {i}, udalosť {v}"));
            }
        }
    }
    for _ in 0..14 {
        for (i, (k, o)) in p.iter_mut().enumerate() {
            o.teraz += 43_200;
            k.kolo(&mut s, o, true);
            opustene |= dorovnaj(&mut kto[i], k, o, &mut ma[i]);
        }
    }
    for (i, (k, _)) in p.iter().enumerate() {
        assert!(k.odoslane(), "beh {beh}, program {i}: neodoslané");
        let mut caka: Vec<String> = (0..3)
            .filter(|j| *j != i)
            .flat_map(|j| ma[j].iter().map(|(z, c)| obsah_z(&kto[j], z, *c)).collect::<Vec<_>>())
            .collect();
        caka.sort();
        let mut vidi: Vec<String> = k.cudzie().map(String::from).collect();
        vidi.sort();
        vidi.retain(|t| !opustene || kto.iter().any(|y| t.contains(&format!("\"{y}\""))));
        assert_eq!(vidi, caka, "beh {beh}, program {i}");
    }
    let _ = obnov.iter_mut();
    (zbytocne, popis)
}

/// Bez obnovy počítača zo zálohy: upratovanie servera, 507, 429, obnova servera, výpadky.
#[test]
fn nahodne_s_upratovanim_servera() {
    let behov: u64 = std::env::var("ORCHIDEA_BEHOV").ok().and_then(|b| b.parse().ok()).unwrap_or(60);
    let (mut spolu, mut prvy) = (0, None);
    for beh in 0..behov {
        let (z, p) = beh2(beh, 400, false);
        spolu += z;
        prvy = prvy.or(p);
    }
    println!("priebehov {behov}, nových označení bez obnovy počítača: {spolu} ({prvy:?})");
    assert_eq!(spolu, 0, "nové označenie bez skopírovaného disku a bez obnovy počítača: {prvy:?}");
}

/// To isté a k tomu hodiny, ktoré skáču o dni dopredu a o hodiny dozadu.
#[test]
fn nahodne_so_skakajucimi_hodinami() {
    let behov: u64 = std::env::var("ORCHIDEA_BEHOV").ok().and_then(|b| b.parse().ok()).unwrap_or(60);
    let (mut spolu, mut prvy) = (0, None);
    for beh in 0..behov {
        let (z, p) = beh2(1000 + beh, 400, true);
        spolu += z;
        prvy = prvy.or(p);
    }
    println!("priebehov {behov}, nových označení bez obnovy počítača: {spolu} ({prvy:?})");
    assert_eq!(spolu, 0, "nové označenie bez skopírovaného disku a bez obnovy počítača: {prvy:?}");
}

/// V7-a: jeden počítač obnovený zo zálohy dvakrát do 30 dní sa vyhodnotí ako skopírovaný disk, keď druhá záloha
/// vznikla až po prvej obnove (bežné denné zálohy). Dve obnovy z tej istej starej zálohy to nespustia, lebo so
/// stavom sa vráti aj počítadlo. Nič sa nestratí, ale staré záznamy ostanú na serveri ako počítač, ktorý
/// neexistuje, kým ich server po 90 dňoch nezmaže.
#[test]
fn v7a_dve_obnovy_zo_zalohy_do_30_dni_su_povazovane_za_kopiu() {
    let mut s = Server::nova(&kluce());
    let (mut a, mut oa) = (Klient::novy(kluce(), "a", Stav::default()), pocitac(1));
    let mut n = 1;
    let mut krok = |a: &mut Klient, oa: &mut Pocitac, s: &mut Server| {
        while a.zober_novsi().is_some() {}
        n += 1;
        oa.teraz += 3600;
        a.nastav("x", &obsah("a", n), 0, oa).unwrap();
        a.kolo(s, oa, true);
    };
    krok(&mut a, &mut oa, &mut s);
    let zaloha = oa.ulozeny.clone();
    krok(&mut a, &mut oa, &mut s);
    // dve obnovy z tej istej zálohy: kópia sa nehlási
    for _ in 0..2 {
        a = Klient::novy(kluce(), "a", Stav::citaj(&zaloha).unwrap());
        oa.teraz += 5 * 86_400;
        a.kolo(&mut s, &mut oa, true);
        assert!(!a.skopirovany());
        krok(&mut a, &mut oa, &mut s);
        krok(&mut a, &mut oa, &mut s);
    }
    // záloha po obnove, ďalšia práca, obnova z nej
    let zaloha = oa.ulozeny.clone();
    krok(&mut a, &mut oa, &mut s);
    a = Klient::novy(kluce(), "a", Stav::citaj(&zaloha).unwrap());
    oa.teraz += 5 * 86_400;
    a.kolo(&mut s, &mut oa, true);
    assert!(a.skopirovany(), "V7-a: druhá obnova do 30 dní = „skopírovaný disk“");
    a.nova_totoznost("a2");
    a.nastav("x", &obsah("a2", 99), 0, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, true);
    let (mut b, mut ob) = (Klient::novy(kluce(), "b", Stav::default()), pocitac(2));
    ob.teraz = oa.teraz;
    b.kolo(&mut s, &mut ob, false);
    assert_eq!(b.cudzie().count(), 2, "V7-a: druhý počítač vidí aj počítač „a“, ktorý už neexistuje");
}

/// V7-d: skopírovaný disk sa spozná aj vtedy, keď má kópia záznam, ktorý server odmieta.
#[test]
fn v7d_kopia_sa_spozna_aj_s_odmietnutym_zaznamom() {
    struct BezVelkeho<'a>(&'a mut Server);
    impl Sluzba for BezVelkeho<'_> {
        fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
            // „veľký“ záznam je ten s dvoma blokmi obalu
            if v.metoda == Metoda::Put && v.telo.is_some_and(|t| t.len() > 6000) {
                return Some(odpoved(413, ""));
            }
            self.0.volaj(v)
        }
    }
    let mut s = Server::nova(&kluce());
    let (mut a, mut oa, mut ob) = (Klient::novy(kluce(), "p", Stav::default()), pocitac(1), pocitac(2));
    let velky = format!(r#"{{"format":"skuska","zariadenie":"p","v":"{}"}}"#, "x".repeat(5000));
    a.nastav("x", &obsah("p", 1), 0, &mut oa).unwrap();
    a.nastav("velky", &velky, 0, &mut oa).unwrap();
    a.kolo(&mut BezVelkeho(&mut s), &mut oa, true);
    let mut b = Klient::novy(kluce(), "p", Stav::citaj(&oa.ulozeny).unwrap());
    let mut n = 1;
    for _ in 0..40 {
        for (k, o) in [(&mut a, &mut oa), (&mut b, &mut ob)] {
            o.teraz += 3600;
            k.kolo(&mut BezVelkeho(&mut s), o, true);
            while k.zober_novsi().is_some() {}
            n += 1;
            k.nastav("x", &obsah("p", n), 0, o).unwrap();
            k.kolo(&mut BezVelkeho(&mut s), o, true);
        }
    }
    assert!(a.skopirovany() || b.skopirovany());
}
