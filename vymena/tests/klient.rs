//! Zosúladenie so skúšobnou službou, ktorá sa správa podľa dohody (aj s výpadkami, obnovou zo zálohy a pádmi).

mod sluzba;

use sluzba::nahoda::{self, Pocitac, cudzie};
use sluzba::{Domacnost, Server, odpoved};
use std::collections::BTreeMap;

use orchidea_vymena::{
    Klient, Kluce, Kolo, Metoda, Odpoved, Sluzba, Stav, Tajomstvo, Volanie, Zalozenie, Zastavene, Zrusenie,
};

fn kluce() -> Kluce {
    Kluce::z_tajomstva(&Tajomstvo::nove([5; 16]))
}
fn program(i: u64) -> (Klient, Pocitac) {
    (
        Klient::novy(kluce(), "", Stav::default()),
        Pocitac { teraz: 1_766_950_000, nahoda: 0x9e37_79b9 + i, ulozeny: String::new() },
    )
}
fn obsah(kto: &str, n: u64) -> String {
    format!(r#"{{"format":"skuska","verzia":1,"zariadenie":"{kto}","n":{n}}}"#)
}

#[test]
fn dva_programy_si_vymenia_zaznamy() {
    let mut s = Server::default();
    let ((mut a, mut oa), (mut b, mut ob)) = (program(1), program(2));
    assert_eq!(a.zaloz(&mut s, "zly"), Zalozenie::ZlyKod);
    assert_eq!(a.zaloz(&mut s, "medzera v kode"), Zalozenie::ZlyKod);
    assert_eq!(a.zaloz(&mut s, " spravny\n"), Zalozenie::Hotovo);
    assert_eq!(a.zaloz(&mut s, "spravny"), Zalozenie::Hotovo, "stratená odpoveď pri zakladaní");

    for i in 0..8 {
        a.nastav(&format!("davka-{i}"), &obsah("a", i), 300, &mut oa).unwrap();
    }
    assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Hotovo);
    assert!(a.odoslane());
    assert_eq!(b.kolo(&mut s, &mut ob, false), Kolo::Hotovo);
    assert_eq!(b.cudzie().count(), 8, "všetky strany");
    assert_eq!(a.cudzie().count(), 0, "svoje záznamy nie sú cudzie");

    // rovnaký obsah nič nezapíše, zmena až po odstupe, pri zatváraní hneď
    let z = s.zapisov;
    a.nastav("davka-0", &obsah("a", 0), 300, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, false);
    assert_eq!(s.zapisov, z);
    a.nastav("davka-0", &obsah("a", 100), 300, &mut oa).unwrap();
    oa.teraz += 299;
    a.kolo(&mut s, &mut oa, false);
    assert_eq!((s.zapisov, a.odoslane()), (z, false));
    oa.teraz += 1;
    a.kolo(&mut s, &mut oa, false);
    a.nastav("davka-0", &obsah("a", 101), 300, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, true);
    assert_eq!((s.zapisov, a.odoslane()), (z + 2, true));
    b.kolo(&mut s, &mut ob, false);
    assert!(cudzie(&b).contains(&obsah("a", 101)) && b.cudzie().count() == 8);

    // zmazaný záznam: b ho prevezme raz, meno sa znova nepoužije
    a.zmaz("davka-0");
    a.kolo(&mut s, &mut oa, false);
    b.kolo(&mut s, &mut ob, false);
    let z: Vec<_> = b.zmiznute().map(|(m, o)| (m.to_string(), o.to_string())).collect();
    assert_eq!((z.len(), z[0].1.as_str(), b.cudzie().count()), (1, obsah("a", 101).as_str(), 7));
    b.prevzate(&z[0].0);
    assert_eq!(b.zmiznute().count(), 0);
    a.nastav("davka-0", &obsah("a", 5), 300, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, false);
    assert!(!s.d.as_ref().unwrap().zaznamy.contains_key(&z[0].0));
}

#[test]
fn stratena_odpoved_nespravi_dva_zapisy() {
    let mut s = Server::nova(&kluce());
    let (mut a, mut oa) = program(1);
    a.nastav("x", &obsah("a", 1), 0, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, false);
    a.nastav("x", &obsah("a", 2), 0, &mut oa).unwrap();
    // GET prejde, odpoveď na PUT sa stratí
    struct Raz<'a>(&'a mut Server);
    impl Sluzba for Raz<'_> {
        fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
            self.0.strat_odpoved = v.metoda == Metoda::Put;
            self.0.volaj(v)
        }
    }
    assert_eq!(a.kolo(&mut Raz(&mut s), &mut oa, false), Kolo::Cakaj(oa.teraz + 60));
    assert_eq!((s.zapisov, a.odoslane()), (2, false));
    let volani = s.volani;
    assert!(matches!(a.kolo(&mut s, &mut oa, false), Kolo::Cakaj(_)));
    assert_eq!(s.volani, volani, "počas čakania sa nevolá");
    // program medzitým spadol a začal z uloženého stavu
    let mut a = Klient::novy(kluce(), "", Stav::citaj(&oa.ulozeny).unwrap());
    oa.teraz += 60;
    assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Hotovo);
    assert_eq!((s.zapisov, a.odoslane()), (2, true));
}

#[test]
fn pocitac_obnoveny_zo_zalohy_neprepise_novsie() {
    let mut s = Server::nova(&kluce());
    let (mut a, mut oa) = program(1);
    a.nastav("x", &obsah("a", 1), 0, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, false);
    let zaloha = oa.ulozeny.clone();
    for n in 2..6 {
        a.nastav("x", &obsah("a", n), 0, &mut oa).unwrap();
        a.kolo(&mut s, &mut oa, false);
    }
    let mut a = Klient::novy(kluce(), "", Stav::citaj(&zaloha).unwrap());
    a.nastav("x", &obsah("a", 9), 0, &mut oa).unwrap();
    let z = s.zapisov;
    a.kolo(&mut s, &mut oa, false);
    assert_eq!(s.zapisov, z, "najprv spojiť");
    assert_eq!(a.zober_novsi(), Some(("x".into(), obsah("a", 5))));
    a.kolo(&mut s, &mut oa, false);
    assert_eq!((s.zapisov, a.odoslane()), (z + 1, true));
}

#[test]
fn server_obnoveny_zo_zalohy() {
    let mut s = Server::nova(&kluce());
    let ((mut a, mut oa), (mut b, mut ob)) = (program(1), program(2));
    a.nastav("x", &obsah("a", 1), 0, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, false);
    let zaloha = s.d.clone();
    a.nastav("x", &obsah("a", 2), 0, &mut oa).unwrap();
    a.nastav("y", &obsah("a", 3), 0, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, false);
    b.kolo(&mut s, &mut ob, false);
    s.d = zaloha;
    // b vidí starší server: čo je preň novšie, si nechá
    b.kolo(&mut s, &mut ob, false);
    assert_eq!(cudzie(&b), [obsah("a", 2)]);
    assert_eq!(b.zmiznute().map(|z| z.1.to_string()).collect::<Vec<_>>(), [obsah("a", 3)]);
    oa.teraz += 86_400;
    a.kolo(&mut s, &mut oa, false);
    b.kolo(&mut s, &mut ob, false);
    assert_eq!(cudzie(&b), [obsah("a", 2), obsah("a", 3)]);
    assert_eq!(b.zmiznute().count(), 0);
}

#[test]
fn chyby_sluzby() {
    let mut s = Server::nova(&kluce());
    let (mut a, mut oa) = program(1);
    a.nastav("x", &obsah("a", 1), 0, &mut oa).unwrap();
    // odstup sa predlžuje najviac na 30 minút
    s.bez_siete = true;
    for min in [1, 2, 4, 8, 16, 30, 30] {
        assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Cakaj(oa.teraz + min * 60));
        oa.teraz += min * 60;
    }
    s.bez_siete = false;
    // 429 čaká presne podľa služby, aj dlhšie
    s.dalej = Some(Odpoved { stav: 429, pockaj_s: Some(7200), telo: String::new() });
    assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Cakaj(oa.teraz + 7200));
    oa.teraz += 7200;
    // 429 bez údaja je denný limit celej služby: čaká sa ako pri poruche
    s.dalej = Some(odpoved(429, "error code: 1027"));
    assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Cakaj(oa.teraz + 1800));
    oa.teraz += 1800;
    // pokazená odpoveď je porucha, nič sa z nej nepoužije
    for zle in [
        "",
        "[]",
        r#"{"cislo":-1}"#,
        r#"{"cislo":5,"zaznamy":[{"meno":"x"}]}"#,
        r#"{"cislo":0,"dalsie":true}"#,
    ] {
        s.dalej = Some(odpoved(200, zle));
        assert!(matches!(a.kolo(&mut s, &mut oa, false), Kolo::Cakaj(_)), "{zle}");
        oa.teraz += 1800;
    }
    assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Hotovo);

    // priveľký alebo odmietnutý obsah sa neopakuje, kým sa nezmení
    struct Pri<'a>(&'a mut Server, u16);
    impl Sluzba for Pri<'_> {
        fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
            if v.metoda == Metoda::Put {
                self.0.dalej = Some(odpoved(self.1, ""));
            }
            self.0.volaj(v)
        }
    }
    a.nastav("x", &obsah("a", 2), 0, &mut oa).unwrap();
    assert_eq!(a.kolo(&mut Pri(&mut s, 413), &mut oa, false), Kolo::Hotovo);
    let volani = s.volani;
    a.kolo(&mut s, &mut oa, false);
    assert_eq!((s.volani, a.odoslane()), (volani + 1, false), "len čítanie");
    a.nastav("x", &obsah("a", 3), 0, &mut oa).unwrap();
    // plná domácnosť: len sa číta, kým sa na serveri niečo nezmaže
    assert_eq!(a.kolo(&mut Pri(&mut s, 507), &mut oa, false), Kolo::Plna);
    let volani = s.volani;
    oa.teraz += 3600;
    assert_eq!(a.kolo(&mut s, &mut oa, true), Kolo::Plna, "ani pri zatváraní");
    assert_eq!(s.volani, volani + 1);
    let (mut c, mut oc) = program(3);
    c.nastav("y", &obsah("c", 1), 0, &mut oc).unwrap();
    c.kolo(&mut s, &mut oc, false);
    c.zmaz("y");
    c.kolo(&mut s, &mut oc, false);
    assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Hotovo);
    assert!(a.odoslane());

    // neznáma a zrušená domácnosť synchronizáciu zastaví, údaje ostanú
    s.dalej = Some(odpoved(404, ""));
    assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Zastavene(Zastavene::Neznama));
    let volani = s.volani;
    assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Zastavene(Zastavene::Neznama));
    assert_eq!(s.volani, volani);
    a.skus_znova();
    assert_eq!(a.kolo(&mut s, &mut oa, false), Kolo::Hotovo);
    let (mut b, mut ob) = program(2);
    b.kolo(&mut s, &mut ob, false);
    assert_eq!((a.zrus_domacnost(&mut s), a.zastavene()), (Zrusenie::Hotovo, Some(Zastavene::Zrusena)));
    assert_eq!(b.kolo(&mut s, &mut ob, false), Kolo::Zastavene(Zastavene::Zrusena));
    assert_eq!(cudzie(&b), [obsah("a", 3)]);
}

/// Súbeh na serveri (503 na sekundu) sa zopakuje hneď tým istým obalom, dlhšia porucha nie.
#[test]
fn kratky_subeh_sa_zopakuje() {
    struct Subeh<'a>(&'a mut Server, usize, Vec<String>);
    impl Sluzba for Subeh<'_> {
        fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
            if v.metoda == Metoda::Put {
                self.2.push(v.telo.unwrap().into());
                if self.1 > 0 {
                    self.1 -= 1;
                    return Some(Odpoved { stav: 503, pockaj_s: Some(1), telo: String::new() });
                }
            }
            self.0.volaj(v)
        }
    }
    let mut s = Server::nova(&kluce());
    let (mut a, mut oa) = program(1);
    a.nastav("x", &obsah("a", 1), 0, &mut oa).unwrap();
    let mut z = Subeh(&mut s, 2, Vec::new());
    assert_eq!(a.kolo(&mut z, &mut oa, false), Kolo::Hotovo);
    assert!(z.2.len() == 3 && z.2.iter().all(|o| *o == z.2[0]));
    a.nastav("x", &obsah("a", 2), 0, &mut oa).unwrap();
    let mut z = Subeh(&mut s, 99, Vec::new());
    assert_eq!(a.kolo(&mut z, &mut oa, false), Kolo::Cakaj(oa.teraz + 60));
    assert_eq!(z.2.len(), 4);
}

/// Čítanie všetkého prerušené výpadkom pokračuje, po novom spustení a po dni začne odznova; záznam zmazaný tak dávno,
/// že si ho server nepamätá, z programu zmizne.
#[test]
fn prerusene_citanie_vsetkeho() {
    /// Pustí len toľko volaní a zapíše si adresy.
    struct Len<'a>(&'a mut Server, usize, Vec<String>);
    impl Sluzba for Len<'_> {
        fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
            self.2.push(v.cesta.clone());
            self.1 = self.1.checked_sub(1)?;
            self.0.volaj(v)
        }
    }
    let mut s = Server::nova(&kluce());
    let ((mut a, mut oa), (mut b, mut ob)) = (program(1), program(2));
    for n in 0..8 {
        a.nastav(&format!("x{n}"), &obsah("a", n), 0, &mut oa).unwrap();
    }
    a.kolo(&mut s, &mut oa, false);
    let mut z = Len(&mut s, 1, Vec::new());
    assert!(matches!(b.kolo(&mut z, &mut ob, false), Kolo::Cakaj(_)));
    assert_eq!(z.2, ["/zmeny?od=0&vsetko=1", "/zmeny?od=3&vsetko=1"]);
    let ulozeny = ob.ulozeny.clone();
    ob.teraz += 60;
    let mut z = Len(&mut s, 9, Vec::new());
    assert_eq!(b.kolo(&mut z, &mut ob, false), Kolo::Hotovo);
    assert_eq!(z.2, ["/zmeny?od=3&vsetko=1", "/zmeny?od=6&vsetko=1"], "pokračuje");
    let mut z = Len(&mut s, 9, Vec::new());
    b.kolo(&mut z, &mut ob, false);
    assert_eq!(z.2, ["/zmeny?od=8"], "potom už bez vsetko=1");
    // nové spustenie počas čítania
    let mut c = Klient::novy(kluce(), "", Stav::citaj(&ulozeny).unwrap());
    let mut z = Len(&mut s, 1, Vec::new());
    c.kolo(&mut z, &mut ob, false);
    assert_eq!(z.2, ["/zmeny?od=0&vsetko=1", "/zmeny?od=3&vsetko=1"]);
    ob.teraz += 86_400;
    let mut z = Len(&mut s, 9, Vec::new());
    c.kolo(&mut z, &mut ob, false);
    assert_eq!(z.2[0], "/zmeny?od=0&vsetko=1", "po dni odznova");
    assert_eq!(c.cudzie().count(), 8);
    // dávno zmazaný záznam
    a.zmaz("x1");
    a.nastav("x2", &obsah("a", 50), 0, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, false);
    let d = s.d.as_mut().unwrap();
    (d.zabudnute, d.zmazane) = (d.cislo, BTreeMap::new());
    ob.teraz += 300;
    b.kolo(&mut s, &mut ob, false);
    assert_eq!((b.cudzie().count(), b.zmiznute().count()), (7, 1));
}

/// Podvrhnuté a vrátené staré záznamy neprejdú ani od samotného servera.
#[test]
fn neveri_serveru() {
    let mut s = Server::nova(&kluce());
    let ((mut a, mut oa), (mut b, mut ob)) = (program(1), program(2));
    a.nastav("x", &obsah("a", 1), 0, &mut oa).unwrap();
    a.nastav("y", &obsah("a", 2), 0, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, false);
    let stare = s.d.clone().unwrap();
    a.nastav("x", &obsah("a", 7), 0, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, false);
    b.kolo(&mut s, &mut ob, false);
    let d = s.d.as_mut().unwrap();
    // server vymení obaly medzi menami a zvýši im poradie
    let mena: Vec<String> = d.zaznamy.keys().cloned().collect();
    let obaly: Vec<String> = d.zaznamy.values().map(|z| z.1.clone()).collect();
    for (m, o) in mena.iter().zip(obaly.iter().rev()) {
        d.cislo += 1;
        d.zaznamy.insert(m.clone(), (1 << 40, o.clone(), d.cislo));
    }
    b.kolo(&mut s, &mut ob, false);
    assert_eq!(cudzie(&b), [obsah("a", 2), obsah("a", 7)]);
    // a potom vráti starý stav pod novými číslami zmien
    let d = s.d.as_mut().unwrap();
    for (m, z) in stare.zaznamy {
        d.cislo += 1;
        d.zaznamy.insert(m, (z.0, z.1, d.cislo));
    }
    b.kolo(&mut s, &mut ob, false);
    assert_eq!(cudzie(&b), [obsah("a", 2), obsah("a", 7)]);
}

/// Databáza sa vrátila zo zálohy a skôr, než sa niekto spýtal, do nej zapísal iný počítač. Čísla zmien to neprezradia,
/// zistí to denné úplné čítanie.
#[test]
fn nezbadana_obnova_servera() {
    let mut s = Server::nova(&kluce());
    let ((mut a, mut oa), (mut b, mut ob)) = (program(1), program(2));
    a.nastav("x", &obsah("a", 1), 0, &mut oa).unwrap();
    a.nastav("stary", &obsah("a", 2), 0, &mut oa).unwrap();
    a.kolo(&mut s, &mut oa, false);
    let zaloha = s.d.clone();
    a.nastav("x", &obsah("a", 3), 0, &mut oa).unwrap();
    a.zmaz("stary");
    a.kolo(&mut s, &mut oa, false);
    a.kolo(&mut s, &mut oa, false);
    s.d = zaloha;
    for n in 0..9 {
        b.nastav(&format!("b{n}"), &obsah("b", n), 0, &mut ob).unwrap();
    }
    b.kolo(&mut s, &mut ob, false);
    a.kolo(&mut s, &mut oa, false);
    assert!(a.odoslane(), "zatiaľ o ničom nevie");
    oa.teraz += 86_400;
    a.kolo(&mut s, &mut oa, false);
    b.kolo(&mut s, &mut ob, false);
    assert_eq!(cudzie(&b), [obsah("a", 3)]);
}

/// Tri programy, náhodné zmeny, výpadky, pády, obnova servera aj počítača zo zálohy. Keď sa všetko upokojí, každý vidí
/// presne to, čo majú ostatní.
#[test]
fn nahodne_vypadky_sa_vzdy_zosuladia() {
    let behov = std::env::var("ORCHIDEA_BEHOV").ok().and_then(|b| b.parse().ok()).unwrap_or(40);
    let mut zmien = 0;
    for beh in 0..behov {
        zmien += nahoda::beh(beh, 400, &kluce, &mut VPamati::nova(Server::nova(&kluce())));
    }
    println!("priebehov {behov}, zbytočne nových označení {zmien}");
}

/// Skopírovaný disk: dva počítače s tým istým označením aj menami záznamov si do pár kôl prestanú prepisovať údaje.
#[test]
fn skopirovany_pocitac_dostane_nove_oznacenie() {
    let behov = std::env::var("ORCHIDEA_BEHOV").ok().and_then(|b| b.parse().ok()).unwrap_or(40);
    let mut zmien = 0;
    for beh in 0..behov {
        zmien += nahoda::kopia(beh, &kluce, &mut VPamati::nova(Server::nova(&kluce())));
    }
    println!("priebehov {behov}, nových označení {zmien}");
}

/// Počas prvého zápisu jedného programu prebehne celé kolo druhého.
struct Medzitym<'a> {
    s: &'a mut Server,
    druhy: Option<(&'a mut Klient, &'a mut Pocitac)>,
}
impl Sluzba for Medzitym<'_> {
    fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
        if v.metoda == Metoda::Put
            && let Some((k, o)) = self.druhy.take()
        {
            k.kolo(self.s, o, true);
        }
        self.s.volaj(v)
    }
}

/// Obe kópie sa môžu spoznať naraz a obe si dajú nové označenie. Staré záznamy potom nepíše nikto: na serveri ostanú
/// najviac v počte jedného počítača, nič neprepíšu a server ich po 90 dňoch zmaže.
#[test]
fn obe_kopie_dostanu_nove_oznacenie() {
    const DEN: i64 = 86_400;
    let mut s = Server::nova(&kluce());
    let novy = |kto: &str, t: &str| Klient::novy(kluce(), kto, Stav::citaj(t).unwrap_or_default());
    let pocitac = |n: u64| Pocitac { teraz: 1_766_950_000, nahoda: 0x9e37_79b9 + n, ulozeny: String::new() };
    let (mut a, mut oa, mut ob) = (novy("p", ""), pocitac(1), pocitac(2));
    let zapis = |k: &mut Klient, o: &mut Pocitac, kto: &str, x: u64, y: u64| {
        while k.zober_novsi().is_some() {}
        o.teraz += 600;
        k.nastav("x", &obsah(kto, x), 0, o).unwrap();
        k.nastav("y", &obsah(kto, y), 0, o).unwrap();
    };
    zapis(&mut a, &mut oa, "p", 1, 1);
    a.kolo(&mut s, &mut oa, true);
    let mut b = novy("p", &oa.ulozeny);
    // prvé stretnutie: každý raz nájde cudzí zápis a zosúladí sa
    zapis(&mut a, &mut oa, "p", 2, 2);
    a.kolo(&mut s, &mut oa, true);
    for (k, o) in [(&mut b, &mut ob), (&mut a, &mut oa)] {
        k.kolo(&mut s, o, true);
        zapis(k, o, "p", 3, 3);
        k.kolo(&mut s, o, true);
        assert!(k.odoslane() && !k.skopirovany());
    }
    // potom zapíšu v tej istej chvíli, každý iný záznam
    zapis(&mut a, &mut oa, "p", 5, 3);
    zapis(&mut b, &mut ob, "p", 3, 6);
    a.kolo(&mut Medzitym { s: &mut s, druhy: Some((&mut b, &mut ob)) }, &mut oa, true);
    a.kolo(&mut s, &mut oa, true);
    b.kolo(&mut s, &mut ob, true);
    assert!(a.skopirovany() && b.skopirovany());
    let stare = s.d.as_ref().unwrap().zaznamy.len();
    a.nova_totoznost("q");
    b.nova_totoznost("r");
    let (mut c, mut oc) = (novy("s", ""), pocitac(3));
    for den in 0..95 {
        for (k, o, kto) in [(&mut a, &mut oa, "q"), (&mut b, &mut ob, "r")] {
            zapis(k, o, kto, 10 + den / 40, 20);
            o.teraz = 1_766_960_000 + den as i64 * DEN;
            k.kolo(&mut s, o, true);
        }
        oc.teraz = 1_766_960_000 + den as i64 * DEN;
        c.kolo(&mut s, &mut oc, true);
        let d = s.d.as_mut().unwrap();
        // záznam, ktorý 90 dní nikto neobnovil, server zmaže (poradie je čas zápisu)
        let hranica = (oc.teraz - 90 * DEN) as u64;
        for m in d.zaznamy.iter().filter(|z| z.1.0 < hranica).map(|z| z.0.clone()).collect::<Vec<_>>() {
            d.zaznamy.remove(&m);
            d.cislo += 1;
            d.zmazane.insert(m, d.cislo);
        }
        let caka = if den < 90 { stare } else { 0 };
        assert!(d.zaznamy.len() <= 4 + caka, "deň {den}: {}", d.zaznamy.len());
        let vidi = |kto: &str| cudzie(&c).iter().filter(|t| t.contains(&format!("\"{kto}\""))).count();
        assert_eq!((vidi("q"), vidi("r")), (2, 2), "deň {den}");
    }
    assert_eq!(s.d.unwrap().zaznamy.len(), 4);
    assert!(!a.skopirovany() && !b.skopirovany());
}

/// Skúšobná služba v pamäti s poruchami podľa želania.
struct VPamati {
    s: Server,
    zaloha: Option<Domacnost>,
}

impl VPamati {
    fn nova(s: Server) -> VPamati {
        VPamati { zaloha: s.d.clone(), s }
    }
}

impl Sluzba for VPamati {
    fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
        self.s.volaj(v)
    }
}

impl nahoda::Skuska for VPamati {
    fn poruchy(&mut self, strat_odpoved: bool, bez_siete: bool, dalej: Option<Odpoved>) {
        (self.s.strat_odpoved, self.s.bez_siete, self.s.dalej) = (strat_odpoved, bez_siete, dalej);
    }
    fn zalohuj(&mut self) {
        self.zaloha = self.s.d.clone();
    }
    fn obnov(&mut self) {
        self.s.d = self.zaloha.clone();
    }
    fn zabudni(&mut self) {
        let d = self.s.d.as_mut().unwrap();
        (d.zabudnute, d.zmazane) = (d.cislo, BTreeMap::new());
    }
    fn zaznamov(&mut self) -> usize {
        self.s.d.as_ref().unwrap().zaznamy.len()
    }
}
