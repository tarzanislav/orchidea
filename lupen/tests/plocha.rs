//! Skúšky Lupeňa: správanie prvkov (myš, klávesnica, zameranie, vypnutý prvok), chladné prekreslenie (oblasti zmien
//! bod po bode rovnaké ako celé kreslenie, nečinnosť bez zmien) a kontrast nakreslených prvkov vo všetkých témach.

use orchidea_lupen::{
    Akcia, Klaves, Kurzor, Modifikatory, Obdlznik, Plocha, Pozadie, Prvok, StavPlochy, TlacidloMysi, Vstup,
};
use orchidea_pismo::Pismo;
use orchidea_vzhlad::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, merat_kontrast};
use orchidea_vzhlad::tema::{NOC, TEMY};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum P {
    Nadpis,
    Orez,
    Otoc,
    Ulozit,
    Jas,
    Teplota,
    Mriezka,
    Sirka,
    Kvet,
    Strom,
    Hviezda(i8),
    Slovo,
    Viac,
    Pridaj,
}

/// Panel ako v Pohľade: nadpis, tlačidlá s ikonou, posuvníky, prepínač, pole, štítky, hodnotenie, kľúčové slovo,
/// hlavná akcia.
fn panel(mierka: f32) -> Plocha<P> {
    let pismo = Pismo::stonka();
    let mut p = Plocha::nova(Obdlznik::novy(0.0, 0.0, 320.0, 500.0), Pozadie::PlochaVyssia, mierka);
    let mut s = p.stlpec(&pismo, 20.0, 20.0, 280.0);
    s.prvok(P::Nadpis, Prvok::Nadpis("Svetlo".into()));
    s.riadok(vec![
        (P::Orez, Prvok::ikona(Ikona::Orezat, "Orezať", Some("X"))),
        (P::Otoc, Prvok::ikona(Ikona::OtocVpravo, "Otočiť vpravo", Some("R"))),
    ]);
    s.prvok(P::Jas, Prvok::posuvnik("Jas", 0.0, -100.0, 100.0, 1.0));
    let mut teplota = Prvok::posuvnik("Teplota", 6500.0, 2500.0, 20_000.0, 100.0);
    if let Prvok::Posuvnik { jednotka, .. } = &mut teplota {
        *jednotka = "K".into();
    }
    s.prvok(P::Teplota, teplota);
    s.prvok(P::Mriezka, Prvok::prepinac("Mriežka", false));
    s.prvok(P::Sirka, Prvok::pole_cisla("Šírka", "4000", "bodov"));
    s.riadok(vec![(P::Kvet, Prvok::stitok("kvet", true)), (P::Strom, Prvok::stitok("strom", false))]);
    s.riadok(
        [1, 2, 3, 4, 5, -1]
            .map(|n| (P::Hviezda(n), Prvok::hviezda(n, 2, &format!("Hodnotenie {n}"))))
            .to_vec(),
    );
    s.riadok(vec![
        (P::Slovo, Prvok::slovo("orchidea", "Odobrať kľúčové slovo")),
        (P::Viac, Prvok::Popis("+3".into())),
        (P::Pridaj, Prvok::Pridat { text: "+ pridať".into(), tip: Some("Pridať kľúčové slovo".into()) }),
    ]);
    s.prvok(P::Ulozit, Prvok::tlacidlo("Uložiť", true));
    for n in [1, 2, 3, 4, 5, -1] {
        p.nastav_skupinu(P::Hviezda(n), 7);
    }
    p
}

fn stred(p: &Plocha<P>, id: P) -> (f32, f32) {
    let r = p.obdlznik(id).unwrap();
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn klik(p: &mut Plocha<P>, x: f32, y: f32) -> Vec<Akcia<P>> {
    let mut a = p.spracuj(Vstup::Pohyb { x, y }).akcie;
    a.extend(p.spracuj(Vstup::Stlac { x, y, tlacidlo: TlacidloMysi::Lave }).akcie);
    a.extend(p.spracuj(Vstup::Pusti { x, y, tlacidlo: TlacidloMysi::Lave }).akcie);
    a
}

fn kl(p: &mut Plocha<P>, k: Klaves, shift: bool) -> Vec<Akcia<P>> {
    p.spracuj(Vstup::Klaves { klaves: k, mod_: Modifikatory { shift, ..Default::default() } }).akcie
}

#[test]
fn tlacidlo_mysou_a_klavesnicou() {
    let mut p = panel(1.0);
    let (x, y) = stred(&p, P::Ulozit);
    assert_eq!(klik(&mut p, x, y), vec![Akcia::Klik(P::Ulozit)]);
    // stlačenie, odchod myšou a pustenie mimo = nič (rozmyslel si to)
    p.spracuj(Vstup::Stlac { x, y, tlacidlo: TlacidloMysi::Lave });
    p.spracuj(Vstup::Pohyb { x: 5.0, y: 5.0 });
    assert!(p.spracuj(Vstup::Pusti { x: 5.0, y: 5.0, tlacidlo: TlacidloMysi::Lave }).akcie.is_empty());
    // Enter a medzera na zameranom tlačidle
    p.zamer(Some(P::Orez));
    assert_eq!(kl(&mut p, Klaves::Enter, false), vec![Akcia::Klik(P::Orez)]);
    assert_eq!(kl(&mut p, Klaves::Medzera, false), vec![Akcia::Klik(P::Orez)]);
    // pravé tlačidlo myši tlačidlo nestlačí, ale nad plochou je vstup jej
    let o = p.spracuj(Vstup::Stlac { x, y, tlacidlo: TlacidloMysi::Prave });
    assert!(o.akcie.is_empty() && o.spracovane);
}

#[test]
fn vypnuty_prvok_nic_neurobi_a_tab_ho_preskoci() {
    let mut p = panel(1.0);
    p.vypni(P::Ulozit, true);
    let (x, y) = stred(&p, P::Ulozit);
    assert!(klik(&mut p, x, y).is_empty());
    p.vypni(P::Otoc, true);
    p.zamer(Some(P::Orez));
    kl(&mut p, Klaves::Tab, false);
    assert_eq!(p.zamerany(), Some(P::Jas), "Otočiť je vypnuté");
    // vypnutie zameraného prvku zameranie zruší
    p.vypni(P::Jas, true);
    assert_eq!(p.zamerany(), None);
    p.vypni(P::Ulozit, false);
    assert_eq!(klik(&mut p, x, y), vec![Akcia::Klik(P::Ulozit)]);
}

#[test]
fn posuvnik_tahanim_klavesmi_a_rozsah() {
    let mut p = panel(1.0);
    let r = p.obdlznik(P::Jas).unwrap();
    let y = r.y + 26.0;
    // kliknutie na stopu: hodnota z polohy, počas ťahania náhľad (koniec false), pustenie = koniec
    let a = p.spracuj(Vstup::Stlac { x: r.x + r.w * 0.75, y, tlacidlo: TlacidloMysi::Lave }).akcie;
    assert_eq!(a, vec![Akcia::Hodnota { id: P::Jas, hodnota: 50.0, koniec: false }]);
    assert_eq!(p.kurzor(0.0, 0.0), Kurzor::Vodorovne);
    // ťahanie aj mimo prvku (aj mimo plochy) – hodnota orezaná na rozsah
    let a = p.spracuj(Vstup::Pohyb { x: r.x + r.w + 500.0, y: 900.0 }).akcie;
    assert_eq!(a, vec![Akcia::Hodnota { id: P::Jas, hodnota: 100.0, koniec: false }]);
    assert!(p.spracuj(Vstup::Pohyb { x: r.x + r.w + 600.0, y }).akcie.is_empty(), "bez zmeny nič");
    let a = p.spracuj(Vstup::Pusti { x: 0.0, y: 0.0, tlacidlo: TlacidloMysi::Lave }).akcie;
    assert_eq!(a, vec![Akcia::Hodnota { id: P::Jas, hodnota: 100.0, koniec: true }]);
    // klávesy na zameranom posuvníku: krok, Shift = 10 krokov, Home, End
    p.zamer(Some(P::Jas));
    assert_eq!(
        kl(&mut p, Klaves::Vlavo, false),
        vec![Akcia::Hodnota { id: P::Jas, hodnota: 99.0, koniec: true }]
    );
    assert_eq!(
        kl(&mut p, Klaves::Vlavo, true),
        vec![Akcia::Hodnota { id: P::Jas, hodnota: 89.0, koniec: true }]
    );
    assert_eq!(
        kl(&mut p, Klaves::Home, false),
        vec![Akcia::Hodnota { id: P::Jas, hodnota: -100.0, koniec: true }]
    );
    assert_eq!(
        kl(&mut p, Klaves::End, false),
        vec![Akcia::Hodnota { id: P::Jas, hodnota: 100.0, koniec: true }]
    );
    // ateliér nastaví hodnotu (napr. Obnoviť) – orezaná
    p.nastav_hodnotu(P::Teplota, 50_000.0);
    assert_eq!(p.hodnota(P::Teplota), Some(20_000.0));
    // Hore a Dole posúvajú zameranie aj z posuvníka
    kl(&mut p, Klaves::Dole, false);
    assert_eq!(p.zamerany(), Some(P::Teplota));
}

#[test]
fn zameranie_klavesnicou_a_von_z_plochy() {
    let mut p = panel(1.0);
    let mut poradie = Vec::new();
    loop {
        let a = kl(&mut p, Klaves::Tab, false);
        if a == vec![Akcia::ZameranieVon { dopredu: true }] {
            break;
        }
        poradie.push(p.zamerany().unwrap());
    }
    assert_eq!(
        poradie,
        [
            P::Orez,
            P::Otoc,
            P::Jas,
            P::Teplota,
            P::Mriezka,
            P::Sirka,
            P::Kvet,
            P::Strom,
            P::Hviezda(2),
            P::Slovo,
            P::Pridaj,
            P::Ulozit
        ],
        "nadpis sa nezameria"
    );
    assert_eq!(p.zamerany(), None);
    // Shift+Tab od konca
    assert!(kl(&mut p, Klaves::Tab, true).is_empty());
    assert_eq!(p.zamerany(), Some(P::Ulozit));
    p.zamer_kraj(true);
    assert_eq!(p.zamerany(), Some(P::Orez));
    assert_eq!(kl(&mut p, Klaves::Tab, true), vec![Akcia::ZameranieVon { dopredu: false }]);
    // bez zamerania šípky nepatria ploche (ateliér ich použije na svoje povely)
    assert!(!p.spracuj(Vstup::Klaves { klaves: Klaves::Vpravo, mod_: Modifikatory::default() }).spracovane);
}

#[test]
fn prepinac_a_stitky() {
    let mut p = panel(1.0);
    let (x, y) = stred(&p, P::Mriezka);
    assert_eq!(klik(&mut p, x, y), vec![Akcia::Prepnute(P::Mriezka, true)]);
    assert_eq!(kl(&mut p, Klaves::Medzera, false), vec![Akcia::Prepnute(P::Mriezka, false)]);
    let (x, y) = stred(&p, P::Kvet);
    assert_eq!(klik(&mut p, x, y), vec![Akcia::Prepnute(P::Kvet, false)]);
    p.nastav_zapnute(P::Strom, true);
    assert_eq!(p.prvok(P::Strom), Some(&Prvok::stitok("strom", true)));
}

#[test]
fn pole_pisanie_potvrdenie_a_zrusenie() {
    let mut p = panel(1.0);
    let (x, y) = stred(&p, P::Sirka);
    assert_eq!(klik(&mut p, x, y), vec![Akcia::ZacatePisanie(P::Sirka)]);
    assert_eq!(p.kurzor(x, y), Kurzor::Text);
    kl(&mut p, Klaves::Backspace, false);
    for c in ['2', 'a', '5', '-'] {
        p.spracuj(Vstup::Znak(c));
    }
    // Backspace zmaže poslednú číslicu, písmeno sa nepridá, mínus sa zapíše ako znamienko mínus U+2212
    assert_eq!(kl(&mut p, Klaves::Enter, false), vec![Akcia::Text(P::Sirka, "40025\u{2212}".into())]);
    // ateliér počas písania hodnotu neprepíše
    kl(&mut p, Klaves::Enter, false);
    p.spracuj(Vstup::Znak('9'));
    p.nastav_text(P::Sirka, "1");
    assert!(matches!(p.prvok(P::Sirka), Some(Prvok::Pole { text, .. }) if text.ends_with('9')));
    // Esc vráti pôvodný text
    kl(&mut p, Klaves::Esc, false);
    assert!(matches!(p.prvok(P::Sirka), Some(Prvok::Pole { text, .. }) if text == "40025\u{2212}"));
    // kliknutie mimo počas písania potvrdí
    kl(&mut p, Klaves::Enter, false);
    p.spracuj(Vstup::Znak('0'));
    let (x, y) = stred(&p, P::Ulozit);
    assert_eq!(
        klik(&mut p, x, y),
        vec![Akcia::Text(P::Sirka, "40025\u{2212}0".into()), Akcia::Klik(P::Ulozit)]
    );
    // Tab počas písania potvrdí a posunie zameranie
    p.zamer(Some(P::Sirka));
    kl(&mut p, Klaves::Enter, false);
    assert_eq!(kl(&mut p, Klaves::Tab, false), vec![Akcia::Text(P::Sirka, "40025\u{2212}0".into())]);
    assert_eq!(p.zamerany(), Some(P::Kvet));
}

#[test]
fn necinnost_a_zmeny_len_pri_zmene() {
    let mut p = panel(1.0);
    assert_eq!(p.zmeny(), vec![p.hranice()], "prvé kreslenie celé");
    assert!(p.zmeny().is_empty(), "nič sa nezmenilo");
    let (x, y) = stred(&p, P::Ulozit);
    p.spracuj(Vstup::Pohyb { x, y });
    let z = p.zmeny();
    assert!(!z.is_empty() && z.iter().all(|o| o.h < 100.0), "len okolie tlačidla: {z:?}");
    // pohyb po tom istom prvku, po nadpise a po prázdnom mieste nič nemení
    p.spracuj(Vstup::Pohyb { x: x + 1.0, y });
    assert!(p.zmeny().is_empty());
    let (nx, ny) = stred(&p, P::Nadpis);
    p.spracuj(Vstup::Pohyb { x: nx, y: ny });
    assert!(!p.zmeny().is_empty(), "odchod z tlačidla");
    p.spracuj(Vstup::Pohyb { x: nx + 3.0, y: ny });
    p.spracuj(Vstup::Pohyb { x: 2.0, y: 2.0 });
    assert!(p.zmeny().is_empty());
    // rovnaká hodnota od ateliéru = nič
    p.nastav_hodnotu(P::Jas, 0.0);
    p.nastav_zapnute(P::Kvet, true);
    p.nastav_text(P::Sirka, "4000");
    assert!(p.zmeny().is_empty());
}

#[test]
fn bublina_ostane_v_hraniciach() {
    let pismo = Pismo::stonka();
    let mut p: Plocha<P> = Plocha::nova(Obdlznik::novy(0.0, 0.0, 200.0, 100.0), Pozadie::Plocha, 1.0);
    let mut s = p.stlpec(&pismo, 16.0, 16.0, 168.0);
    s.prvok(P::Orez, Prvok::ikona(Ikona::Orezat, "Orezať výberom (pomer strán podľa voľby)", Some("X")));
    let (x, y) = stred(&p, P::Orez);
    p.zmeny();
    p.spracuj(Vstup::Pohyb { x, y });
    let z = p.zmeny();
    let h = p.hranice();
    assert!(z.iter().all(|o| h.prienik(o) == Some(*o)), "{z:?}");
    assert!(
        z.iter().any(|o| o.y >= 46.0 && o.y + o.h > 80.0),
        "bublina pod tlačidlom (nad ním nie je miesto): {z:?}"
    );
}

/// Pozmení stav plochy krokom `krok` (pohyb, stlačenie, kláves, hodnota od ateliéru).
fn krok(p: &mut Plocha<P>, krok: usize) {
    let (ox, oy) = stred(p, P::Otoc);
    let r = p.obdlznik(P::Teplota).unwrap();
    match krok {
        0 => drop(p.spracuj(Vstup::Pohyb { x: ox, y: oy })),
        1 => drop(p.spracuj(Vstup::Stlac { x: r.x + 40.0, y: r.y + 26.0, tlacidlo: TlacidloMysi::Lave })),
        2 => drop(p.spracuj(Vstup::Pohyb { x: r.x + 200.0, y: r.y + 30.0 })),
        3 => drop(p.spracuj(Vstup::Pusti { x: r.x + 200.0, y: r.y + 30.0, tlacidlo: TlacidloMysi::Lave })),
        4 => drop(kl(p, Klaves::Tab, false)),
        5 => drop(kl(p, Klaves::Medzera, false)),
        6 => p.vypni(P::Ulozit, true),
        7 => p.nastav_hodnotu(P::Jas, -40.0),
        8 => {
            p.zamer(Some(P::Sirka));
            kl(p, Klaves::Enter, false);
            p.spracuj(Vstup::Znak('7'));
        }
        // náhľad hodnotenia nad 4. hviezdičkou (prekreslí sa celá skupina), kliknutie, × slova a slovo
        9 => {
            let (x, y) = stred(p, P::Hviezda(4));
            drop(p.spracuj(Vstup::Pohyb { x, y }));
        }
        10 => {
            let (x, y) = stred(p, P::Hviezda(4));
            drop(klik(p, x, y));
        }
        11 => {
            let r = p.obdlznik(P::Slovo).unwrap();
            drop(p.spracuj(Vstup::Pohyb { x: r.x + r.w - 10.0, y: r.y + 10.0 }));
        }
        12 => {
            let r = p.obdlznik(P::Slovo).unwrap();
            drop(p.spracuj(Vstup::Pohyb { x: r.x + 10.0, y: r.y + 10.0 }));
        }
        13 => {
            p.zamer(Some(P::Hviezda(4)));
            drop(kl(p, Klaves::Vpravo, false));
        }
        _ => drop(p.spracuj(Vstup::Opustila)),
    }
}

/// Chladné prekreslenie: po každom kroku nakreslené len oblasti zmien = celé kreslenie bod po bode (3 mierky,
/// 2 témy). Mimo oblastí zmien sa nič nezmenilo – inak by sa obraz rozišiel.
#[test]
fn oblasti_zmien_su_bod_po_bode_ako_cele_kreslenie() {
    for mierka in [1.0, 1.5, 2.0] {
        for t in [&NOC, TEMY[1]] {
            let mut p = panel(mierka);
            let h = p.hranice();
            let mut postupne = Kreslic::novy(h.w, h.h, mierka, 0);
            p.kresli(&mut postupne, t);
            p.zmeny();
            for k in 0..15 {
                krok(&mut p, k);
                for o in p.zmeny() {
                    p.kresli_oblast(&mut postupne, t, o);
                }
                let mut cele = Kreslic::novy(h.w, h.h, mierka, 0);
                p.kresli(&mut cele, t);
                let rozdiel = postupne.p.body.iter().zip(&cele.p.body).filter(|(a, b)| a != b).count();
                assert_eq!(rozdiel, 0, "mierka {mierka}, téma {}, krok {k}: {rozdiel} bodov", t.meno);
            }
        }
    }
}

/// Kontrast textu a ikôn nakreslených prvkov voči tomu, čo je pod nimi, vo všetkých 6 témach a stavoch.
#[test]
fn kontrast_vo_vsetkych_temach() {
    let mut zle = Vec::new();
    for t in TEMY {
        for k in 0..15 {
            let mut p = panel(1.0);
            for j in 0..=k {
                krok(&mut p, j);
            }
            merat_kontrast(true);
            let h = p.hranice();
            let mut kr = Kreslic::novy(h.w, h.h, 1.0, 0);
            merat_kontrast(false);
            p.kresli(&mut kr, t);
            for m in kr.merania.unwrap() {
                if let Some(min) = orchidea_vzhlad::kontrast::pozadovany_kontrast(t, &m, false)
                    && m.najmensi + 1e-9 < min
                {
                    zle.push(format!("{} krok {k}: „{}“ {:.2} < {min}", t.meno, m.co, m.najmensi));
                }
            }
        }
    }
    assert!(zle.is_empty(), "{}", zle.join("\n"));
}

#[test]
fn kreslenie_v_mierke_2_je_dvojnasobne() {
    let p = panel(2.0);
    let h = p.hranice();
    let mut k = Kreslic::novy(h.w, h.h, 2.0, 0);
    p.kresli(&mut k, &NOC);
    assert_eq!((k.p.sirka, k.p.vyska), (640, 1000));
    // pozadie plochy vyplnené celé (roh mimo prvkov)
    assert_eq!(k.p.body[0], NOC.plocha_vyssia);
}

/// Ateliér s vlastným rozložením a stavom: plochu skladá pri každom vstupe znova (hodnoty zo svojho stavu), stav
/// Lupeňa si odkladá – ťahanie posuvníka, bublina a odkaz fungujú ako pri trvalej ploche.
#[test]
fn plocha_skladana_znova_pri_kazdom_vstupe() {
    let pismo = Pismo::stonka();
    let zloz = |jas: f32, stav: &StavPlochy<P>| {
        let mut p: Plocha<P> = Plocha::nova(Obdlznik::novy(0.0, 0.0, 300.0, 140.0), Pozadie::Plocha, 1.0);
        let odkaz = Prvok::odkaz("Obnoviť", Some("Vrátiť na pôvodné"));
        p.pridaj_na(&pismo, P::Ulozit, odkaz, Obdlznik::novy(200.0, 16.0, 84.0, 24.0));
        let mut posuvnik = Prvok::posuvnik("Jas", jas, -1.0, 1.0, 0.01);
        if let Prvok::Posuvnik { tip, klaves, .. } = &mut posuvnik {
            (*tip, *klaves) = (Some("Jas – ťahajte".into()), Some("J".into()));
        }
        p.pridaj_na(&pismo, P::Jas, posuvnik, Obdlznik::novy(16.0, 60.0, 268.0, 36.0));
        p.nastav_text_hodnoty(P::Jas, &format!("{:+.0}", jas * 100.0));
        p.obnov_stav(stav.clone());
        p
    };
    let (mut jas, mut stav) = (0.0f32, StavPlochy::<P>::default());
    let vstup = |v: Vstup, jas: &mut f32, stav: &mut StavPlochy<P>| {
        let mut p = zloz(*jas, stav);
        let o = p.spracuj(v);
        *stav = p.stav();
        for a in &o.akcie {
            if let Akcia::Hodnota { hodnota, .. } = a {
                *jas = *hodnota;
            }
        }
        o.akcie
    };
    vstup(Vstup::Pohyb { x: 150.0, y: 70.0 }, &mut jas, &mut stav);
    assert_eq!(stav.pod_mysou, Some(P::Jas));
    // ťahanie cez viac zložení
    vstup(Vstup::Stlac { x: 150.0, y: 86.0, tlacidlo: TlacidloMysi::Lave }, &mut jas, &mut stav);
    assert!(stav.tahanie);
    let a = vstup(Vstup::Pohyb { x: 284.0, y: 86.0 }, &mut jas, &mut stav);
    assert_eq!(a, vec![Akcia::Hodnota { id: P::Jas, hodnota: 1.0, koniec: false }]);
    let a = vstup(Vstup::Pusti { x: 284.0, y: 86.0, tlacidlo: TlacidloMysi::Lave }, &mut jas, &mut stav);
    assert_eq!(a, vec![Akcia::Hodnota { id: P::Jas, hodnota: 1.0, koniec: true }]);
    assert!(!stav.tahanie);
    // vlastný text hodnoty od ateliéru
    let p = zloz(jas, &stav);
    assert!(matches!(p.prvok(P::Jas), Some(Prvok::Posuvnik { text: Some(t), .. }) if t == "+100"));
    // odkaz: kliknutie = Klik
    let mut a = vstup(Vstup::Pohyb { x: 270.0, y: 28.0 }, &mut jas, &mut stav);
    a.extend(vstup(Vstup::Stlac { x: 270.0, y: 28.0, tlacidlo: TlacidloMysi::Lave }, &mut jas, &mut stav));
    a.extend(vstup(Vstup::Pusti { x: 270.0, y: 28.0, tlacidlo: TlacidloMysi::Lave }, &mut jas, &mut stav));
    assert_eq!(a, vec![Akcia::Klik(P::Ulozit)]);
    // nakreslená bublina odkazu, text hodnoty a kontrast v každej téme
    for t in TEMY {
        merat_kontrast(true);
        let mut k = Kreslic::novy(300.0, 140.0, 1.0, 0);
        merat_kontrast(false);
        zloz(jas, &stav).kresli(&mut k, t);
        let m = k.merania.unwrap();
        assert!(m.iter().any(|m| m.co == "Vrátiť na pôvodné"), "{}: bublina odkazu", t.meno);
        assert!(m.iter().any(|m| m.co == "+100"), "{}: text hodnoty", t.meno);
        for m in &m {
            if let Some(min) = orchidea_vzhlad::kontrast::pozadovany_kontrast(t, m, false) {
                assert!(m.najmensi + 1e-9 >= min, "{}: „{}“ {:.2}", t.meno, m.co, m.najmensi);
            }
        }
    }
}

/// Okno, ktoré pustenie tlačidla nepošle: ďalšie stlačenie ťahanie posuvníka dokončí (akcia s `koniec`).
#[test]
fn stlacenie_bez_pustenia_dokonci_tahanie() {
    let mut p = panel(1.0);
    let r = p.obdlznik(P::Jas).unwrap();
    p.spracuj(Vstup::Stlac { x: r.x + r.w, y: r.y + 26.0, tlacidlo: TlacidloMysi::Lave });
    let (x, y) = stred(&p, P::Ulozit);
    let a = p.spracuj(Vstup::Stlac { x, y, tlacidlo: TlacidloMysi::Lave }).akcie;
    assert_eq!(a, vec![Akcia::Hodnota { id: P::Jas, hodnota: 100.0, koniec: true }]);
    assert_eq!(p.kurzor(x, y), Kurzor::Sipka, "ťahanie skončilo");
    assert_eq!(
        p.spracuj(Vstup::Pusti { x, y, tlacidlo: TlacidloMysi::Lave }).akcie,
        vec![Akcia::Klik(P::Ulozit)]
    );
}

/// Ateliér, ktorého lišta koná pri stlačení: tlačidlo a štítok konajú hneď, pustenie už nič; posuvník ťahá ďalej.
#[test]
fn klik_pri_stlaceni() {
    let mut p = panel(1.0);
    p.nastav_klik_pri_stlaceni(true);
    let (x, y) = stred(&p, P::Ulozit);
    assert_eq!(p.prvok_na(x, y), Some(P::Ulozit));
    assert_eq!(
        p.spracuj(Vstup::Stlac { x, y, tlacidlo: TlacidloMysi::Lave }).akcie,
        vec![Akcia::Klik(P::Ulozit)]
    );
    assert!(p.spracuj(Vstup::Pusti { x, y, tlacidlo: TlacidloMysi::Lave }).akcie.is_empty());
    let (x, y) = stred(&p, P::Strom);
    assert_eq!(
        p.spracuj(Vstup::Stlac { x, y, tlacidlo: TlacidloMysi::Lave }).akcie,
        vec![Akcia::Prepnute(P::Strom, true)]
    );
    p.spracuj(Vstup::Pusti { x, y, tlacidlo: TlacidloMysi::Lave });
    let r = p.obdlznik(P::Jas).unwrap();
    let a = p.spracuj(Vstup::Stlac { x: r.x, y: r.y + 26.0, tlacidlo: TlacidloMysi::Lave }).akcie;
    assert_eq!(a, vec![Akcia::Hodnota { id: P::Jas, hodnota: -100.0, koniec: false }]);
    p.vypni(P::Ulozit, true);
    let (x, y) = stred(&p, P::Ulozit);
    assert_eq!(p.prvok_na(x, y), None, "vypnutý prvok myš neovláda");
}

/// Skupiny volieb (karta nastavení): Tab a šípky hore a dole idú po skupinách na vybranú voľbu, vľavo a vpravo
/// vyberajú v skupine (na kraji nič), myš ako doteraz.
#[test]
fn skupiny_volieb() {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum V {
        Tema(u8),
        Cas(u8),
        Zavriet,
    }
    let pismo = Pismo::stonka();
    let zloz = |tema: u8, cas: u8| {
        let mut p: Plocha<V> = Plocha::nova(Obdlznik::novy(0.0, 0.0, 400.0, 200.0), Pozadie::Plocha, 1.0);
        let mut s = p.stlpec(&pismo, 16.0, 16.0, 368.0);
        s.riadok((0..3).map(|i| (V::Tema(i), Prvok::stitok(&format!("téma {i}"), i == tema))).collect());
        s.riadok((0..4).map(|i| (V::Cas(i), Prvok::stitok(&format!("{} s", 3 + i), i == cas))).collect());
        s.prvok(V::Zavriet, Prvok::tlacidlo("Zavrieť", false));
        for i in 0..3 {
            p.nastav_skupinu(V::Tema(i), 1);
        }
        for i in 0..4 {
            p.nastav_skupinu(V::Cas(i), 2);
        }
        p
    };
    let mut p = zloz(1, 2);
    let tab = |p: &mut Plocha<V>, shift| {
        p.spracuj(Vstup::Klaves { klaves: Klaves::Tab, mod_: Modifikatory { shift, ..Default::default() } })
            .akcie
    };
    let kl =
        |p: &mut Plocha<V>, k| p.spracuj(Vstup::Klaves { klaves: k, mod_: Modifikatory::default() }).akcie;
    tab(&mut p, false);
    assert_eq!(p.zamerany(), Some(V::Tema(1)), "vstup do skupiny na vybranú voľbu");
    tab(&mut p, false);
    assert_eq!(p.zamerany(), Some(V::Cas(2)));
    tab(&mut p, false);
    assert_eq!(p.zamerany(), Some(V::Zavriet));
    assert_eq!(tab(&mut p, false), vec![Akcia::ZameranieVon { dopredu: true }]);
    p.zamer_kraj(false);
    kl(&mut p, Klaves::Hore);
    assert_eq!(p.zamerany(), Some(V::Cas(2)), "hore z tlačidla na vybranú voľbu skupiny");
    // vľavo a vpravo vyberajú v skupine
    assert_eq!(kl(&mut p, Klaves::Vpravo), vec![Akcia::Prepnute(V::Cas(3), true)]);
    assert_eq!(p.zamerany(), Some(V::Cas(3)));
    assert!(kl(&mut p, Klaves::Vpravo).is_empty(), "na kraji skupiny nič");
    assert_eq!(p.zamerany(), Some(V::Cas(3)));
    // ateliér zloží plochu znova so stavom a novou voľbou
    let stav = p.stav();
    let mut p = zloz(1, 3);
    p.obnov_stav(stav);
    kl(&mut p, Klaves::Hore);
    assert_eq!(p.zamerany(), Some(V::Tema(1)));
    assert_eq!(kl(&mut p, Klaves::Vlavo), vec![Akcia::Prepnute(V::Tema(0), true)]);
}

/// Hodnotenie hviezdičkami: kliknutie nastaví, na nastavenom zruší, odmietnutie; náhľad pod myšou prekreslí celú
/// skupinu; klávesnica – skupina je jedna zastávka, vľavo a vpravo hodnotia.
#[test]
fn hodnotenie_hviezdickami() {
    let mut p = panel(1.0);
    let hodnota = |p: &Plocha<P>, n| match p.prvok(P::Hviezda(n)) {
        Some(Prvok::Hviezda { hodnota, .. }) => *hodnota,
        _ => panic!("hviezdička {n}"),
    };
    let (x, y) = stred(&p, P::Hviezda(3));
    assert_eq!(klik(&mut p, x, y), vec![Akcia::Hodnota { id: P::Hviezda(3), hodnota: 3.0, koniec: true }]);
    assert!([1, 2, 3, 4, 5, -1].iter().all(|&n| hodnota(&p, n) == 3), "celá skupina má nové hodnotenie");
    assert_eq!(klik(&mut p, x, y), vec![Akcia::Hodnota { id: P::Hviezda(3), hodnota: 0.0, koniec: true }]);
    let (x, y) = stred(&p, P::Hviezda(-1));
    assert_eq!(klik(&mut p, x, y), vec![Akcia::Hodnota { id: P::Hviezda(-1), hodnota: -1.0, koniec: true }]);
    // náhľad: prechod myšou z odmietnutia na 2. hviezdičku prekreslí všetky hviezdičky
    p.zmeny();
    let (x, y) = stred(&p, P::Hviezda(2));
    p.spracuj(Vstup::Pohyb { x, y });
    let zmeny = p.zmeny();
    for n in [1, 2, 3, 4, 5, -1] {
        let r = p.obdlznik(P::Hviezda(n)).unwrap();
        assert!(zmeny.iter().any(|o| o.prienik(&r) == Some(r)), "hviezdička {n} v oblasti zmien");
    }
    // klávesnica: do skupiny na odmietnutie (vybrané), vľavo = 5 hviezdičiek
    p.spracuj(Vstup::Opustila);
    p.zamer(Some(P::Strom));
    kl(&mut p, Klaves::Tab, false);
    assert_eq!(p.zamerany(), Some(P::Hviezda(-1)));
    assert_eq!(
        kl(&mut p, Klaves::Vlavo, false),
        vec![Akcia::Hodnota { id: P::Hviezda(5), hodnota: 5.0, koniec: true }]
    );
    assert_eq!(
        kl(&mut p, Klaves::Enter, false),
        vec![Akcia::Hodnota { id: P::Hviezda(5), hodnota: 0.0, koniec: true }]
    );
    kl(&mut p, Klaves::Tab, false);
    assert_eq!(p.zamerany(), Some(P::Slovo), "skupina je jedna zastávka");
}

/// Štítok s odobratím: kliknutie na slovo nič, na × odobratie; bublina nad × ; klávesnica – Backspace a Delete
/// odoberú, Enter nie; popis „+3“ sa nedá zamerať.
#[test]
fn slovo_s_odobratim() {
    let mut p = panel(1.0);
    let r = p.obdlznik(P::Slovo).unwrap();
    assert!(klik(&mut p, r.x + 14.0, r.y + 10.0).is_empty(), "kliknutie na slovo ho neodoberie");
    assert!(!p.stav().na_odobrati);
    p.spracuj(Vstup::Pohyb { x: r.x + r.w - 10.0, y: r.y + 10.0 });
    assert!(p.stav().na_odobrati);
    assert_eq!(klik(&mut p, r.x + r.w - 10.0, r.y + 10.0), vec![Akcia::Klik(P::Slovo)]);
    // bublina nad × (nad slovom nie – slovo tip nemá): oblasť nad × sa líši od kreslenia bez myši
    let kresli = |p: &mut Plocha<P>, v: Vstup| {
        p.spracuj(v);
        let mut k = Kreslic::novy(320.0, 500.0, 1.0, 0);
        p.kresli(&mut k, &NOC);
        let (x0, y0) = ((r.x + r.w - 40.0) as usize, (r.y - 34.0) as usize);
        (y0..y0 + 28)
            .flat_map(|y| (x0..x0 + 56).map(move |x| (x, y)))
            .map(|(x, y)| k.p.body[y * 320 + x])
            .collect::<Vec<_>>()
    };
    let bez = kresli(&mut p, Vstup::Opustila);
    assert_ne!(kresli(&mut p, Vstup::Pohyb { x: r.x + r.w - 10.0, y: r.y + 10.0 }), bez, "bublina nad ×");
    assert_eq!(kresli(&mut p, Vstup::Pohyb { x: r.x + 10.0, y: r.y + 10.0 }), bez, "nad slovom bez bubliny");
    // klávesnica
    p.zamer(Some(P::Slovo));
    assert!(kl(&mut p, Klaves::Enter, false).is_empty());
    assert_eq!(kl(&mut p, Klaves::Backspace, false), vec![Akcia::Klik(P::Slovo)]);
    assert_eq!(kl(&mut p, Klaves::Delete, false), vec![Akcia::Klik(P::Slovo)]);
    kl(&mut p, Klaves::Tab, false);
    assert_eq!(p.zamerany(), Some(P::Pridaj), "popis „+3“ sa preskočí");
    assert_eq!(kl(&mut p, Klaves::Enter, false), vec![Akcia::Klik(P::Pridaj)]);
    let (x, y) = stred(&p, P::Pridaj);
    assert_eq!(klik(&mut p, x, y), vec![Akcia::Klik(P::Pridaj)]);
}

/// Okrúhle tlačidlo a tichá akcia textom (ovládanie priblíženia): kliknutie, bublina s klávesom, oblasti zmien bod po
/// bode ako celé kreslenie, kontrast vo všetkých témach.
#[test]
fn okruhle_tlacidlo_a_tichy_text() {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Z {
        Menej,
        Viac,
        Prisposobit,
    }
    let pismo = Pismo::stonka();
    let zloz = |m: f32| {
        let mut p: Plocha<Z> = Plocha::nova(Obdlznik::novy(0.0, 0.0, 260.0, 100.0), Pozadie::PlochaVyssia, m);
        let ok = |ikona, tip: &str, kl: &str| Prvok::Okruhle {
            ikona,
            tip: Some(tip.into()),
            klaves: Some(kl.into()),
        };
        p.pridaj_na(
            &pismo,
            Z::Menej,
            ok(Ikona::Oddialit, "Oddialiť", "-"),
            Obdlznik::novy(20.0, 60.0, 28.0, 28.0),
        );
        p.pridaj_na(
            &pismo,
            Z::Viac,
            ok(Ikona::Priblizit, "Priblížiť", "+"),
            Obdlznik::novy(110.0, 60.0, 28.0, 28.0),
        );
        let t = Prvok::TichyText {
            text: "Prispôsobiť".into(),
            tip: Some("Zmestiť do okna".into()),
            klaves: Some("0".into()),
        };
        p.pridaj_na(&pismo, Z::Prisposobit, t, Obdlznik::novy(150.0, 60.0, 99.0, 28.0));
        p
    };
    let mut p = zloz(1.0);
    for (id, x) in [(Z::Menej, 34.0), (Z::Viac, 124.0), (Z::Prisposobit, 200.0)] {
        p.spracuj(Vstup::Pohyb { x, y: 74.0 });
        p.spracuj(Vstup::Stlac { x, y: 74.0, tlacidlo: TlacidloMysi::Lave });
        assert_eq!(
            p.spracuj(Vstup::Pusti { x, y: 74.0, tlacidlo: TlacidloMysi::Lave }).akcie,
            vec![Akcia::Klik(id)]
        );
    }
    for m in [1.0, 2.0] {
        for t in TEMY {
            let mut p = zloz(m);
            let h = p.hranice();
            let mut postupne = Kreslic::novy(h.w, h.h, m, 0);
            p.kresli(&mut postupne, t);
            p.zmeny();
            for v in [
                Vstup::Pohyb { x: 34.0, y: 74.0 },
                Vstup::Pohyb { x: 200.0, y: 74.0 },
                Vstup::Stlac { x: 200.0, y: 74.0, tlacidlo: TlacidloMysi::Lave },
                Vstup::Pusti { x: 124.0, y: 74.0, tlacidlo: TlacidloMysi::Lave },
                Vstup::Opustila,
            ] {
                p.spracuj(v);
                for o in p.zmeny() {
                    p.kresli_oblast(&mut postupne, t, o);
                }
                merat_kontrast(true);
                let mut cele = Kreslic::novy(h.w, h.h, m, 0);
                merat_kontrast(false);
                p.kresli(&mut cele, t);
                assert_eq!(postupne.p.body, cele.p.body, "mierka {m}, téma {}, {v:?}", t.meno);
                for z in cele.merania.unwrap() {
                    let min = orchidea_vzhlad::kontrast::pozadovany_kontrast(t, &z, false);
                    assert!(
                        min.is_none_or(|min| z.najmensi + 1e-9 >= min),
                        "{} „{}“ {:.2}",
                        t.meno,
                        z.co,
                        z.najmensi
                    );
                }
            }
        }
    }
}
