//! **Rozloženie okna ORCHIDEA pre Windows** (H486) – čistá geometria bez okna: obdĺžniky, hlavné časti okna
//! (ľavý panel sekcií, horná lišta, obsah, stavový riadok), mriežka plagátov (počet stĺpcov podľa šírky),
//! rolovanie po bodoch s posuvníkom a hľadanie cieľa myši (hit-test). Rozmery sú v bodoch pri 100 % (mierka
//! monitora – DPI – sa uplatní až pri kreslení), podľa mriežky 4 bodov dizajnového systému (`vzhlad::miery`).

/// Obdĺžnik v bodoch.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Obd {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Obd {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Obd {
        Obd { x, y, w, h }
    }

    pub fn obsahuje(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    /// Prekrývajú sa (dotyk hranou sa nepočíta)?
    pub fn prekryva(&self, o: &Obd) -> bool {
        self.x < o.x + o.w - 0.01
            && o.x < self.x + self.w - 0.01
            && self.y < o.y + o.h - 0.01
            && o.y < self.y + self.h - 0.01
    }

    /// Celý vnútri `o`?
    pub fn vnutri(&self, o: &Obd) -> bool {
        self.x >= o.x - 0.01
            && self.y >= o.y - 0.01
            && self.x + self.w <= o.x + o.w + 0.01
            && self.y + self.h <= o.y + o.h + 0.01
    }

    pub fn vpravo(&self) -> f32 {
        self.x + self.w
    }

    pub fn dole(&self) -> f32 {
        self.y + self.h
    }

    /// Zmenšený o `o` zo všetkých strán.
    pub fn zmensi(&self, o: f32) -> Obd {
        Obd::new(self.x + o, self.y + o, (self.w - 2.0 * o).max(0.0), (self.h - 2.0 * o).max(0.0))
    }

    /// Prienik (prázdny = nulová šírka alebo výška).
    pub fn prienik(&self, o: &Obd) -> Obd {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let w = (self.vpravo().min(o.vpravo()) - x).max(0.0);
        let h = (self.dole().min(o.dole()) - y).max(0.0);
        Obd::new(x, y, w, h)
    }
}

/// Šírka ľavého panelu sekcií.
pub const PANEL: f32 = 216.0;
/// Výška hornej lišty (pole Hľadať, účet, Obnoviť).
pub const LISTA: f32 = 56.0;
/// Výška stavového riadka.
pub const STAV: f32 = 28.0;
/// Riadok v paneli sekcií a v zoznamoch.
pub const RIADOK_PANELU: f32 = 40.0;
pub const RIADOK: f32 = 48.0;
/// Stĺpec kategórií v obsahu (Živá TV, Archív, Filmy, Seriály).
pub const STLPEC_KATEGORII: f32 = 232.0;
/// Okraj obsahu a medzera medzi kartami.
pub const OKRAJ: f32 = 24.0;
pub const MEDZERA: f32 = 20.0;
/// Hrúbka posuvníka.
pub const POSUVNIK: f32 = 10.0;
/// Šírka plagátu v detaile titulu.
pub const SIRKA_PLAGATU_DETAILU: f32 = 240.0;
/// Najmenšie vnútro okna (body) – okno sa menej zmenšiť nedá.
pub const NAJMENSIE: (f32, f32) = (860.0, 540.0);
/// Rolovanie kolieskom: body na jeden zárez (3 riadky ako vo Windows).
pub const ZAREZ: f32 = 3.0 * RIADOK;

/// Hlavné časti okna.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Casti {
    pub panel: Obd,
    pub lista: Obd,
    pub obsah: Obd,
    pub stav: Obd,
}

/// Rozloženie okna `w × h` bodov.
pub fn casti(w: f32, h: f32) -> Casti {
    let (w, h) = (w.max(1.0), h.max(1.0));
    let stred_h = (h - STAV).max(0.0);
    Casti {
        panel: Obd::new(0.0, 0.0, PANEL.min(w), stred_h),
        lista: Obd::new(PANEL, 0.0, (w - PANEL).max(0.0), LISTA),
        obsah: Obd::new(PANEL, LISTA, (w - PANEL).max(0.0), (stred_h - LISTA).max(0.0)),
        stav: Obd::new(0.0, stred_h, w, STAV.min(h)),
    }
}

/// Obsah so stĺpcom kategórií: (stĺpec kategórií, zvyšok).
pub fn so_stlpcom(obsah: Obd) -> (Obd, Obd) {
    let s = STLPEC_KATEGORII.min(obsah.w * 0.4);
    (Obd::new(obsah.x, obsah.y, s, obsah.h), Obd::new(obsah.x + s, obsah.y, obsah.w - s, obsah.h))
}

/// Mriežka plagátov v šírke `w` (bez okrajov): počet stĺpcov a šírka karty (karta 2 : 3 má šírku 150–240 bodov,
/// stĺpcov aspoň 1).
pub fn mriezka(w: f32) -> (usize, f32) {
    let cista = (w - 2.0 * OKRAJ - POSUVNIK).max(100.0);
    let n = ((cista + MEDZERA) / (150.0 + MEDZERA)).floor().max(1.0) as usize;
    let karta = (cista - (n as f32 - 1.0) * MEDZERA) / n as f32;
    (n, karta.min(240.0))
}

/// Výška karty plagátu so šírkou `w` (plagát 2 : 3 a dva riadky textu).
pub fn vyska_karty(w: f32) -> f32 {
    w * 1.5 + 52.0
}

/// Najväčší posun rolovania.
pub fn najviac(obsah: f32, okno: f32) -> f32 {
    (obsah - okno).max(0.0)
}

/// Posun v hraniciach 0 ..= obsah − okno.
pub fn obmedz(posun: f32, obsah: f32, okno: f32) -> f32 {
    posun.clamp(0.0, najviac(obsah, okno))
}

/// Úchop posuvníka v stope `stopa` (zvislý, alebo vodorovný pri `vodorovne`); `None`, keď sa všetko zmestí.
pub fn uchop(stopa: Obd, obsah: f32, posun: f32, vodorovne: bool) -> Option<Obd> {
    let okno = if vodorovne { stopa.w } else { stopa.h };
    if obsah <= okno + 0.5 || okno <= 0.0 {
        return None;
    }
    let dlzka = (okno * okno / obsah).max(32.0_f32.min(okno));
    let pomer = obmedz(posun, obsah, okno) / najviac(obsah, okno);
    let od = (okno - dlzka) * pomer;
    Some(if vodorovne {
        Obd::new(stopa.x + od, stopa.y, dlzka, stopa.h)
    } else {
        Obd::new(stopa.x, stopa.y + od, stopa.w, dlzka)
    })
}

/// Stopa posuvníka v oblasti rolovania (zvislý vpravo, vodorovný dole).
pub fn stopa(obd: Obd, vodorovne: bool) -> Obd {
    if vodorovne {
        Obd::new(obd.x, obd.dole() - POSUVNIK, obd.w, POSUVNIK)
    } else {
        Obd::new(obd.vpravo() - POSUVNIK, obd.y, POSUVNIK, obd.h)
    }
}

/// Posun po ťahaní úchopu o `d` bodov (od posunu `od`).
pub fn posun_tahanim(od: f32, d: f32, stopa_dlzka: f32, obsah: f32) -> f32 {
    let okno = stopa_dlzka;
    let dlzka = (okno * okno / obsah.max(1.0)).max(32.0_f32.min(okno));
    let volne = (okno - dlzka).max(1.0);
    obmedz(od + d * najviac(obsah, okno) / volne, obsah, okno)
}

/// Text skrátený na šírku `w` (meria `sirka`) – na konci „…“.
pub fn skrat(t: &str, w: f32, sirka: impl Fn(&str) -> f32) -> String {
    if sirka(t) <= w {
        return t.to_string();
    }
    let znaky: Vec<char> = t.chars().collect();
    let (mut a, mut b) = (0usize, znaky.len());
    while a < b {
        let m = (a + b).div_ceil(2);
        let s: String = znaky[..m].iter().collect::<String>() + "…";
        if sirka(&s) <= w { a = m } else { b = m - 1 }
    }
    let mut s: String = znaky[..a].iter().collect::<String>().trim_end().to_string();
    s.push('…');
    s
}

/// Zalomí text do riadkov šírky `w` (najviac `n` riadkov; posledný skrátený „…“).
pub fn zalom(t: &str, w: f32, n: usize, sirka: impl Fn(&str) -> f32) -> Vec<String> {
    let mut riadky: Vec<String> = Vec::new();
    let mut r = String::new();
    for slovo in t.split_whitespace() {
        let skuska = if r.is_empty() { slovo.to_string() } else { format!("{r} {slovo}") };
        if sirka(&skuska) <= w || r.is_empty() {
            r = skuska;
        } else {
            riadky.push(std::mem::take(&mut r));
            r = slovo.to_string();
        }
    }
    if !r.is_empty() {
        riadky.push(r);
    }
    if riadky.len() > n {
        let zvysok = riadky[n - 1..].join(" ");
        riadky.truncate(n - 1);
        riadky.push(skrat(&zvysok, w, &sirka));
    }
    for r in &mut riadky {
        if sirka(r) > w {
            *r = skrat(r, w, &sirka);
        }
    }
    riadky
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn casti_sa_neprekryvaju_pri_roznych_velkostiach() {
        for (w, h) in [(NAJMENSIE.0, NAJMENSIE.1), (1280.0, 720.0), (1920.0, 1080.0), (2560.0, 1400.0)] {
            let c = casti(w, h);
            let v = [c.panel, c.lista, c.obsah, c.stav];
            let okno = Obd::new(0.0, 0.0, w, h);
            for (i, a) in v.iter().enumerate() {
                assert!(a.vnutri(&okno), "{w}×{h}: časť {i} mimo okna");
                assert!(a.w > 0.0 && a.h > 0.0);
                for b in &v[i + 1..] {
                    assert!(!a.prekryva(b), "{w}×{h}: {a:?} × {b:?}");
                }
            }
        }
    }

    #[test]
    fn mriezka_meni_pocet_stlpcov_so_sirkou() {
        let (n1, k1) = mriezka(600.0);
        let (n2, k2) = mriezka(1200.0);
        let (n3, _) = mriezka(2000.0);
        assert!(n1 < n2 && n2 < n3, "{n1} {n2} {n3}");
        for (n, k, w) in [(n1, k1, 600.0), (n2, k2, 1200.0)] {
            assert!((140.0..=240.0).contains(&k), "karta {k}");
            let spolu = n as f32 * k + (n as f32 - 1.0) * MEDZERA + 2.0 * OKRAJ + POSUVNIK;
            assert!(spolu <= w + 0.5, "mriežka {spolu} > {w}");
        }
        assert_eq!(mriezka(150.0).0, 1);
    }

    #[test]
    fn rolovanie_a_posuvnik() {
        assert_eq!(obmedz(-5.0, 1000.0, 400.0), 0.0);
        assert_eq!(obmedz(900.0, 1000.0, 400.0), 600.0);
        assert_eq!(obmedz(50.0, 300.0, 400.0), 0.0);
        let stopa = Obd::new(0.0, 0.0, 10.0, 400.0);
        assert!(uchop(stopa, 300.0, 0.0, false).is_none());
        let u0 = uchop(stopa, 1000.0, 0.0, false).unwrap();
        let u1 = uchop(stopa, 1000.0, 600.0, false).unwrap();
        assert_eq!(u0.y, 0.0);
        assert!((u1.dole() - 400.0).abs() < 0.01);
        assert!((u0.h - 160.0).abs() < 0.01);
        // ťahanie o celú voľnú dráhu = koniec obsahu
        assert!((posun_tahanim(0.0, 240.0, 400.0, 1000.0) - 600.0).abs() < 0.01);
        assert_eq!(posun_tahanim(0.0, 9999.0, 400.0, 1000.0), 600.0);
    }

    #[test]
    fn skratenie_a_zalomenie() {
        let sirka = |s: &str| s.chars().count() as f32 * 10.0;
        assert_eq!(skrat("krátky", 100.0, sirka), "krátky");
        let s = skrat("veľmi dlhý názov filmu", 100.0, sirka);
        assert!(sirka(&s) <= 100.0 && s.ends_with('…'), "{s}");
        let r = zalom("jeden dva tri štyri päť šesť", 90.0, 2, sirka);
        assert_eq!(r.len(), 2);
        assert!(r.iter().all(|x| sirka(x) <= 90.0), "{r:?}");
        assert!(r[1].ends_with('…'));
    }
}
