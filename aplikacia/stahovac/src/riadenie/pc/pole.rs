//! **Pole na písanie ako vo Windows** (H486) – text, kurzor a výber (kotva – kurzor) po znakoch: písanie nahradí
//! výber, Backspace a Delete, šípky so Shift (výber) a Ctrl (po slovách), Home a End, Ctrl+A, kopírovanie
//! a vystrihnutie (pole s heslom nič nevydá), klik a ťahanie myšou (poloha znaku z hraníc nameraných pri
//! kreslení), dvojklik vyberie slovo. Čistá logika bez okna – skúšky na Linuxe.

/// Pole na písanie.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PoleTextu {
    znaky: Vec<char>,
    /// poloha kurzora (0 ..= počet znakov)
    kurzor: usize,
    /// začiatok výberu (výber = kotva .. kurzor), `None` = bez výberu
    kotva: Option<usize>,
    /// heslo, token – ukážu sa bodky a text sa nedá skopírovať
    pub skryte: bool,
    /// najviac znakov (0 = bez obmedzenia)
    pub najviac: usize,
}

fn je_slovo(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl PoleTextu {
    /// Pole s textom; kurzor na konci.
    pub fn nove(text: &str, skryte: bool) -> PoleTextu {
        let znaky: Vec<char> = text.chars().collect();
        PoleTextu { kurzor: znaky.len(), znaky, kotva: None, skryte, najviac: 0 }
    }

    /// Najviac `n` znakov.
    pub fn s_najviac(mut self, n: usize) -> PoleTextu {
        self.najviac = n;
        self
    }

    pub fn text(&self) -> String {
        self.znaky.iter().collect()
    }

    pub fn je_prazdne(&self) -> bool {
        self.znaky.is_empty()
    }

    pub fn dlzka(&self) -> usize {
        self.znaky.len()
    }

    pub fn kurzor(&self) -> usize {
        self.kurzor
    }

    /// Vybraný úsek (od, do) – prázdny výber je `None`.
    pub fn vyber(&self) -> Option<(usize, usize)> {
        let k = self.kotva?;
        (k != self.kurzor).then(|| (k.min(self.kurzor), k.max(self.kurzor)))
    }

    /// Text na obrazovke (heslo ako bodky).
    pub fn zobrazeny(&self) -> String {
        if self.skryte { "•".repeat(self.znaky.len()) } else { self.text() }
    }

    fn zmaz_vyber(&mut self) -> bool {
        match self.vyber() {
            Some((a, b)) => {
                self.znaky.drain(a..b);
                self.kurzor = a;
                self.kotva = None;
                true
            }
            None => {
                self.kotva = None;
                false
            }
        }
    }

    /// Napísaný alebo vložený text – nahradí výber; riadky a tabulátory sa zmenia na medzery, iné riadiace znaky
    /// preč (vloženie zo schránky).
    pub fn vloz(&mut self, s: &str) {
        self.zmaz_vyber();
        for c in s.trim_end_matches(['\r', '\n']).chars() {
            let c = match c {
                '\r' | '\n' | '\t' => ' ',
                c if c.is_control() => continue,
                c => c,
            };
            if self.najviac > 0 && self.znaky.len() >= self.najviac {
                break;
            }
            self.znaky.insert(self.kurzor, c);
            self.kurzor += 1;
        }
    }

    pub fn backspace(&mut self, ctrl: bool) {
        if self.zmaz_vyber() || self.kurzor == 0 {
            return;
        }
        let od = if ctrl { self.slovo_vlavo(self.kurzor) } else { self.kurzor - 1 };
        self.znaky.drain(od..self.kurzor);
        self.kurzor = od;
    }

    pub fn delete(&mut self, ctrl: bool) {
        if self.zmaz_vyber() || self.kurzor >= self.znaky.len() {
            return;
        }
        let po = if ctrl { self.slovo_vpravo(self.kurzor) } else { self.kurzor + 1 };
        self.znaky.drain(self.kurzor..po);
    }

    fn slovo_vlavo(&self, mut i: usize) -> usize {
        while i > 0 && !je_slovo(self.znaky[i - 1]) {
            i -= 1;
        }
        while i > 0 && je_slovo(self.znaky[i - 1]) {
            i -= 1;
        }
        i
    }

    fn slovo_vpravo(&self, mut i: usize) -> usize {
        let n = self.znaky.len();
        while i < n && je_slovo(self.znaky[i]) {
            i += 1;
        }
        while i < n && !je_slovo(self.znaky[i]) {
            i += 1;
        }
        i
    }

    /// Presun kurzora na `nove`; so Shift sa výber rozšíri, bez neho zruší.
    fn presun(&mut self, nove: usize, shift: bool) {
        if shift {
            self.kotva.get_or_insert(self.kurzor);
        } else {
            self.kotva = None;
        }
        self.kurzor = nove.min(self.znaky.len());
    }

    pub fn vlavo(&mut self, shift: bool, ctrl: bool) {
        let n = match (self.vyber(), shift, ctrl) {
            // bez Shift skočí kurzor na začiatok výberu (ako Windows)
            (Some((a, _)), false, false) => a,
            (_, _, true) => self.slovo_vlavo(self.kurzor),
            _ => self.kurzor.saturating_sub(1),
        };
        self.presun(n, shift);
    }

    pub fn vpravo(&mut self, shift: bool, ctrl: bool) {
        let n = match (self.vyber(), shift, ctrl) {
            (Some((_, b)), false, false) => b,
            (_, _, true) => self.slovo_vpravo(self.kurzor),
            _ => self.kurzor + 1,
        };
        self.presun(n, shift);
    }

    pub fn zaciatok(&mut self, shift: bool) {
        self.presun(0, shift);
    }

    pub fn koniec(&mut self, shift: bool) {
        self.presun(self.znaky.len(), shift);
    }

    pub fn vyber_vsetko(&mut self) {
        self.kotva = Some(0);
        self.kurzor = self.znaky.len();
    }

    /// Vybraný text na kopírovanie (Ctrl+C); pole s heslom nič nevydá.
    pub fn kopiruj(&self) -> Option<String> {
        let (a, b) = self.vyber()?;
        (!self.skryte).then(|| self.znaky[a..b].iter().collect())
    }

    /// Vystrihnutie (Ctrl+X): vybraný text von a preč z poľa; heslo sa len zmaže.
    pub fn vystrihni(&mut self) -> Option<String> {
        let t = self.kopiruj();
        self.zmaz_vyber();
        t
    }

    /// Klik myšou na znak `i` (Shift = rozšíriť výber); ťahanie potom volá [`Self::tahaj`].
    pub fn klik(&mut self, i: usize, shift: bool) {
        self.presun(i, shift);
        if !shift {
            self.kotva = Some(self.kurzor);
        }
    }

    /// Ťahanie myšou so stlačeným tlačidlom: výber od miesta kliknutia po znak `i`.
    pub fn tahaj(&mut self, i: usize) {
        self.kotva.get_or_insert(self.kurzor);
        self.kurzor = i.min(self.znaky.len());
    }

    /// Dvojklik: vyberie slovo pri znaku `i`.
    pub fn vyber_slovo(&mut self, i: usize) {
        let i = i.min(self.znaky.len());
        let mut a = i;
        while a > 0 && je_slovo(self.znaky[a - 1]) {
            a -= 1;
        }
        let mut b = i;
        while b < self.znaky.len() && je_slovo(self.znaky[b]) {
            b += 1;
        }
        self.kotva = Some(a);
        self.kurzor = b;
    }

    /// Znak najbližší k bodu `x` podľa hraníc znakov (x pred prvým znakom, za každým znakom).
    pub fn znak_pri(hranice: &[f32], x: f32) -> usize {
        let mut naj = 0;
        let mut d = f32::INFINITY;
        for (i, &h) in hranice.iter().enumerate() {
            if (h - x).abs() < d {
                d = (h - x).abs();
                naj = i;
            }
        }
        naj
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn pisanie_vyber_a_mazanie() {
        let mut p = PoleTextu::nove("", false);
        p.vloz("Prvý film");
        assert_eq!(p.text(), "Prvý film");
        p.vlavo(true, true); // Ctrl+Shift+← vyberie „film“
        assert_eq!(p.kopiruj().as_deref(), Some("film"));
        p.vloz("seriál");
        assert_eq!(p.text(), "Prvý seriál");
        p.backspace(false);
        assert_eq!(p.text(), "Prvý seriá");
        p.zaciatok(false);
        p.delete(false);
        assert_eq!(p.text(), "rvý seriá");
        p.vyber_vsetko();
        p.backspace(false);
        assert!(p.je_prazdne());
    }

    #[test]
    fn shift_sipky_a_windows_spravanie() {
        let mut p = PoleTextu::nove("abcdef", false);
        p.vlavo(true, false);
        p.vlavo(true, false);
        assert_eq!(p.vyber(), Some((4, 6)));
        // ← bez Shift: kurzor na začiatok výberu, výber zmizne
        p.vlavo(false, false);
        assert_eq!((p.kurzor(), p.vyber()), (4, None));
        p.koniec(true);
        assert_eq!(p.kopiruj().as_deref(), Some("ef"));
        assert_eq!(p.vystrihni().as_deref(), Some("ef"));
        assert_eq!(p.text(), "abcd");
    }

    #[test]
    fn heslo_sa_neda_skopirovat() {
        let mut p = PoleTextu::nove("tajne", true);
        assert_eq!(p.zobrazeny(), "•••••");
        p.vyber_vsetko();
        assert_eq!(p.kopiruj(), None);
        assert_eq!(p.vystrihni(), None);
        assert!(p.je_prazdne());
    }

    #[test]
    fn vlozenie_zo_schranky_a_obmedzenie() {
        let mut p = PoleTextu::nove("", false);
        p.najviac = 8;
        p.vloz("http://a\r\nb\tc\u{7}dlhé");
        assert_eq!(p.text(), "http://a");
        let mut q = PoleTextu::nove("x", false);
        q.vloz("a\nb\r\n");
        assert_eq!(q.text(), "xa b");
    }

    #[test]
    fn mys_klik_tahanie_dvojklik() {
        let hranice = [0.0, 8.0, 16.0, 24.0, 32.0];
        assert_eq!(PoleTextu::znak_pri(&hranice, 13.0), 2);
        assert_eq!(PoleTextu::znak_pri(&hranice, 99.0), 4);
        let mut p = PoleTextu::nove("ab cd", false);
        p.klik(1, false);
        p.tahaj(4);
        assert_eq!(p.kopiruj().as_deref(), Some("b c"));
        p.vyber_slovo(4);
        assert_eq!(p.kopiruj().as_deref(), Some("cd"));
        p.klik(0, false);
        p.klik(2, true);
        assert_eq!(p.kopiruj().as_deref(), Some("ab"));
    }
}
