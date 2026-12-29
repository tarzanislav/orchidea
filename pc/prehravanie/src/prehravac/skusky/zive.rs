// SPDX-License-Identifier: Apache-2.0
//! Živá stanica: umelá sieť s výpadkami v čase skúšky.

use super::*;

thread_local! {
    /// čas skúšky; každá skúška má vlastné vlákno
    pub static TERAZ: Cell<i64> = const { Cell::new(100 * S) };
    static VYPADOK: Cell<Option<Vypadok>> = const { Cell::new(None) };
    static OTVORENI: RefCell<Vec<i64>> = const { RefCell::new(Vec::new()) };
}

#[derive(Debug, Clone, Copy)]
struct Vypadok {
    od: i64,
    po: i64,
    /// spojenie ostane otvorené, len nič neposiela
    stoji: bool,
}

/// Nehrá teraz sieť? Dávno otvorené spojenie sa po výpadku neobnoví samo.
fn vypadok(otvorene: i64) -> Option<Vypadok> {
    VYPADOK.get().filter(|v| otvorene < v.po && TERAZ.get() >= v.od)
}

/// Stanica, ktorá posiela údaje sekundu a pol pred časom ich zobrazenia.
#[derive(Debug)]
struct Stanica {
    s: Subor,
    otvorene: i64,
    dalsi: Option<Paket>,
    caka: bool,
}

impl Kontajner for Stanica {
    fn format(&self) -> FormatKontajnera {
        self.s.format()
    }
    fn stopy(&self) -> &[Stopa] {
        self.s.stopy()
    }
    fn trvanie_ns(&self) -> Option<i64> {
        None
    }
    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        if let Some(v) = vypadok(self.otvorene) {
            self.caka = v.stoji;
            return Ok(None);
        }
        if self.dalsi.is_none() {
            self.dalsi = self.s.dalsi_paket()?;
        }
        let prisiel = TERAZ.get() - self.otvorene + 1_500 * MS;
        let p = self.dalsi.take_if(|p| p.pts.unwrap_or(0) <= prisiel);
        self.caka = p.is_none();
        Ok(p)
    }
    fn caka_na_udaje(&self) -> bool {
        self.caka
    }
    fn posun(&mut self, _: i64, _: Posun) -> Vysledok<i64> {
        Err(orchidea_jadro::Chyba::Chybajuce("v živom prúde sa posunúť nedá".into()))
    }
}

fn stanica(vypadok: Option<Vypadok>) -> Pokus {
    let mut x = Pokus::novy(film, vec![true; 12], None);
    TERAZ.set(x.teraz.get());
    VYPADOK.set(vypadok);
    x.s.zdroj = Box::new(|_| {
        OTVORENI.with_borrow_mut(|o| o.push(TERAZ.get()));
        if super::zive::vypadok(TERAZ.get()).is_some() {
            return Err("server neodpovedá".into());
        }
        let mut s = film();
        s.trvanie = i64::MAX;
        Ok(Box::new(Stanica { s, otvorene: TERAZ.get(), dalsi: None, caka: false }))
    });
    x.s.nastav_povod(Povod::Zive);
    x.s.zacni(0, x.teraz.get());
    x
}

/// Kedy sa stanica otvárala, v milisekundách od začiatku skúšky.
fn otvoreni() -> Vec<i64> {
    OTVORENI.with_borrow(|o| o.iter().map(|t| (t - 100 * S) / MS).collect())
}

fn stav(x: &Pokus) -> Stav {
    x.s.stav(x.teraz.get())
}

fn o(od: i64, po: i64, stoji: bool) -> Option<Vypadok> {
    Some(Vypadok { od: 100 * S + od, po: 100 * S + po, stoji })
}

#[test]
fn stanica_hra_bez_konca() {
    let mut x = stanica(None);
    x.bez(60 * S);
    let s = stav(&x);
    assert_eq!((s.faza, s.pokus, s.pozadu_ns, s.trvanie_ns), (Faza::Hra, 1, Some(0), None));
    assert_eq!((s.pocty.vynechanych, s.pocty.podteceni, otvoreni().len()), (0, 0, 1));
    assert!(x.meskanie_ms().abs() < 60);
    // posun sa v živom vysielaní nestane a nič nepokazí
    x.s.posun(3 * S, x.teraz.get());
    x.bez(S);
    assert_eq!((stav(&x).faza, otvoreni().len()), (Faza::Hra, 1));
}

#[test]
fn po_vypadku_sa_pripoji_znova() {
    let mut x = stanica(o(5 * S, 9 * S, false));
    x.bez(8 * S);
    let s = stav(&x);
    assert_eq!((s.faza, s.pokus), (Faza::Nacitava, 3), "druhé otvorenie neuspelo, čaká sa na tretie");
    x.bez(6 * S);
    let s = stav(&x);
    assert_eq!((s.faza, s.pokus), (Faza::Hra, 4), "štvrté je už po výpadku");
    // sekunda, dve a štyri sekundy po poruche
    let v = otvoreni();
    let odstupy: Vec<i64> = v[1..].windows(2).map(|w| w[1] - w[0]).collect();
    assert!((5_900..6_600).contains(&v[1]) && odstupy == [2_000, 4_000], "{v:?}");
    x.bez(12 * S);
    assert_eq!((stav(&x).faza, stav(&x).pokus), (Faza::Hra, 1), "po pokoji sa ráta odznova");
    assert_eq!(otvoreni().len(), 4);
}

/// Kým server mlčí a niet čo ukázať, človek má vidieť, že sa načítava, nie zamrznutý obraz.
#[test]
fn bez_udajov_sa_nacitava() {
    let mut x = stanica(o(5 * S, 9 * S, true));
    x.bez(5_200 * MS);
    assert_eq!(stav(&x).faza, Faza::Hra, "dohráva sa, čo už prišlo");
    x.bez(2 * S);
    let s = stav(&x);
    assert_eq!((s.faza, s.pokus, otvoreni().len()), (Faza::Nacitava, 1, 1), "to isté spojenie");
}

/// Odmietnutý účet alebo stanica, ktorá nevysiela: ďalšie pokusy by len zaťažili server.
#[test]
fn odmietnute_sa_neskusa_znova() {
    let mut x = stanica(None);
    x.s.zdroj = Box::new(|_| {
        OTVORENI.with_borrow_mut(|o| o.push(TERAZ.get()));
        Err(NejdeOtvorit { text: "Stanica teraz nevysiela.".into(), znova: false })
    });
    x.s.zacni(0, x.teraz.get());
    x.bez(60 * S);
    let s = stav(&x);
    let chyba = Faza::Chyba("Stanica teraz nevysiela.".into());
    assert_eq!((s.faza, s.da_sa_znova, otvoreni().len()), (chyba, false, 2), "raz pri príprave, raz teraz");
}

#[test]
fn stojace_spojenie_a_trvaly_vypadok() {
    let mut x = stanica(o(5 * S, 9 * S, true));
    x.bez(30 * S);
    assert_eq!(
        (stav(&x).faza, otvoreni().len()),
        (Faza::Hra, 2),
        "po desiatich sekundách ticha nové spojenie"
    );
    let mut x = stanica(o(5 * S, 500 * S, false));
    x.bez(60 * S);
    assert_eq!(stav(&x).faza, Faza::Chyba("server neodpovedá".into()));
    let v = otvoreni();
    assert_eq!(v.len(), 2 + 6, "prvé otvorenie a päť ďalších pokusov: {v:?}");
    x.krokov = 0;
    x.bez(60 * S);
    assert!(x.krokov <= 1, "potom už server nikto neotravuje");
}

#[test]
fn spat_na_zive_vysielanie() {
    let mut x = stanica(None);
    x.bez(5 * S);
    x.s.nazivo(x.teraz.get());
    assert_eq!(otvoreni().len(), 1, "bez pozastavenia netreba nové spojenie");
    x.s.pozastav(true, x.teraz.get());
    x.bez(7 * S);
    assert_eq!((stav(&x).faza, stav(&x).pozadu_ns), (Faza::Pozastavene, Some(7 * S)));
    // pokračovať znamená odtiaľ, kde sa zastavilo
    x.s.pozastav(false, x.teraz.get());
    x.bez(2 * S);
    assert_eq!((stav(&x).pozadu_ns, otvoreni().len()), (Some(7 * S), 1));
    assert!((x.poloha_ms() - 7_000).abs() < 60, "{}", x.poloha_ms());
    x.s.nazivo(x.teraz.get());
    x.bez(2 * S);
    let s = stav(&x);
    assert_eq!((s.faza, s.pozadu_ns, otvoreni().len()), (Faza::Hra, Some(0), 2));
}

#[test]
fn strata_karty_spojenie_neprerusi() {
    let mut x = stanica(None);
    x.s.platno.3 = Mizne { kedy: VecDeque::from([105 * S]), vrati_sa_o: 700 * MS, ..Mizne::default() };
    x.bez(4_900 * MS);
    x.snimky();
    x.bez(6 * S);
    let s = stav(&x);
    assert_eq!((s.faza, s.pocty.obnov_obrazu, otvoreni().len()), (Faza::Hra, 1, 1));
    let prva = x.snimky().into_iter().find(|s| s.0 > 105_500 * MS).unwrap().1;
    assert_eq!(prva % KLUC, 0, "obraz začne kľúčovou snímkou");
    assert!(x.meskanie_ms().abs() < 60, "{}", x.meskanie_ms());
}
