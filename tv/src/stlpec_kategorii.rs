//! **Stĺpec kategórií** vedľa ľavého menu (vlastník 6. 12. 14:08, A 7457931621): nadpis a zoznam kategórií –
//! meno vľavo, **počet v pilulke** vpravo (napr. „Športové 69“). Vybraná kategória (jej obsah je vpravo) má
//! akcentovú podložku, zameraná akcentovú plochu a rámik. Dlhý zoznam sa posúva (posuvník), skok na písmeno,
//! Page Up / Down, Home / End (`tv::zoznam`), myš (kurzor, klik, koliesko).
//!
//! Polohu a šírku určí hostiteľ (za ľavým menu – [`StlpecKategorii::umiestni`]); výška je celá bezpečná plocha.
//!
//! H116 (vlastník 8. 12. na 02: „druhé menu – kategórie staníc – o 1/3 užšie, menšie, možno aj viac“): stĺpec je
//! o 1/3 užší a jeho písmo o 1/3 menšie ([`StupnicaTv::kategoria`] = TV text × 2/3, počty rezom názvu karty) –
//! v riadku sa zmestí približne rovnako veľa znakov ako doteraz, mriežke staníc ostane viac miesta.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::udalosti::{Kluc, Mys};
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv, tucny};
use orchidea_vzhlad::prvky_tv;

const H: f32 = 1080.0;

/// Kategória: meno a počet položiek (ak ho zdroj pozná).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kategoria {
    pub nazov: String,
    pub pocet: Option<u32>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UdalostStlpca {
    Kluc(Kluc),
    Mys(Mys),
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazStlpca {
    /// vybraná kategória (poradie) – hostiteľ ukáže jej obsah
    Vyber(usize),
    /// ◀ – zameranie do ľavého menu
    DoMenu,
    /// ▶ – zameranie do obsahu
    DoObsahu,
    Spat,
}

/// Odozva stĺpca.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OdozvaStlpca {
    pub prikaz: Option<PrikazStlpca>,
    pub prekresli: Option<Obdlznik>,
}

/// Stĺpec kategórií.
#[derive(Debug, Clone)]
pub struct StlpecKategorii {
    stupnica: StupnicaTv,
    x: f32,
    w: f32,
    nadpis: String,
    polozky: Vec<Kategoria>,
    vybrana: usize,
    zamerana: usize,
    prvy: usize,
    v_stlpci: bool,
}

impl StlpecKategorii {
    pub fn novy(st: StupnicaTv, x: f32, w: f32, nadpis: &str, polozky: Vec<Kategoria>) -> StlpecKategorii {
        let mut s = StlpecKategorii {
            stupnica: st,
            x,
            w,
            nadpis: nadpis.to_string(),
            polozky,
            vybrana: 0,
            zamerana: 0,
            prvy: 0,
            v_stlpci: false,
        };
        s.uprav_posun();
        s
    }

    /// Odporúčaná šírka stĺpca pre stupnicu (pri väčšom písme širší): 268 bodov × mierka, najviac 19 % obrazovky
    /// (H116: o 1/3 užší ako 7. 12. – 400 bodov a 28 %; 6. 12. bolo 320 a 24 %), písmo tiež o 1/3 menšie.
    pub fn odporucana_sirka(st: &StupnicaTv) -> f32 {
        st.rozmer(268.0).min((1920.0 * 0.19f32).round())
    }

    /// Poloha a šírka (napr. po prepnutí ľavého menu medzi ikonami a názvami).
    pub fn umiestni(&mut self, x: f32, w: f32) {
        self.x = x;
        self.w = w;
    }

    /// Pravý okraj stĺpca s medzerou – tu začína obsah.
    pub fn koniec(&self) -> f32 {
        self.x + self.w + self.stupnica.rozmer(20.0)
    }

    pub fn nastav_nadpis(&mut self, nadpis: &str) {
        self.nadpis = nadpis.to_string();
    }

    /// Nové kategórie (napr. iná časť menu); vybraná a zameraná prvá.
    pub fn nastav_polozky(&mut self, polozky: Vec<Kategoria>) {
        self.polozky = polozky;
        self.vybrana = 0;
        self.zamerana = 0;
        self.prvy = 0;
    }

    /// Nové kategórie s vybranou `vybrana`; zameranie a posun ostanú, ak sa dá (napr. pribudli Výsledky).
    pub fn nastav_polozky_s_vyberom(&mut self, polozky: Vec<Kategoria>, vybrana: usize) {
        self.polozky = polozky;
        let n = self.polozky.len();
        self.vybrana = vybrana.min(n.saturating_sub(1));
        self.zamerana = self.zamerana.min(n.saturating_sub(1));
        self.uprav_posun();
    }

    /// Prepíše mená a počty (iný jazyk) – počet kategórií a stav ostanú.
    pub fn prepis_mena(&mut self, polozky: Vec<Kategoria>) {
        if polozky.len() == self.polozky.len() {
            self.polozky = polozky;
        }
    }

    /// Vyberie kategóriu `i` (hostiteľ ju otvoril inak – napr. z ľavého menu); zameranie na ňu.
    pub fn vyber(&mut self, i: usize) {
        if i < self.polozky.len() {
            self.vybrana = i;
            self.zamerana = i;
            self.uprav_posun();
        }
    }

    pub fn vybrana(&self) -> usize {
        self.vybrana
    }

    pub fn zamerana(&self) -> Option<usize> {
        (self.v_stlpci && self.zamerana < self.polozky.len()).then_some(self.zamerana)
    }

    pub fn v_stlpci(&self) -> bool {
        self.v_stlpci
    }

    /// Zameranie do stĺpca alebo von.
    pub fn zameraj(&mut self, v: bool) -> Option<Obdlznik> {
        if self.v_stlpci == v {
            return None;
        }
        self.v_stlpci = v;
        if v {
            self.zamerana = self.vybrana.min(self.polozky.len().saturating_sub(1));
            self.uprav_posun();
        }
        Some(self.oblast())
    }

    pub fn oblast(&self) -> Obdlznik {
        Obdlznik::novy(self.x - 40.0, 0.0, self.w + 80.0, H)
    }

    fn vyska_riadka(&self) -> f32 {
        let st = &self.stupnica;
        st.kategoria().velkost * (1.0 - 2.0 * DOLE) + st.rozmer(16.0)
    }

    fn krok(&self) -> f32 {
        self.vyska_riadka() + self.stupnica.rozmer(4.0)
    }

    /// Účarie nadpisu.
    fn nadpis_z(&self) -> f32 {
        let v = self.stupnica.kategoria().velkost;
        self.stupnica.akcia_y() + self.stupnica.rozmer(18.0) + HORE * v - v * 0.3
    }

    /// Horný okraj zoznamu.
    fn zoznam_y(&self) -> f32 {
        self.nadpis_z() - DOLE * self.stupnica.kategoria().velkost + self.stupnica.rozmer(12.0)
    }

    /// Počet riadkov, ktoré sa zmestia.
    pub fn viditelnych(&self) -> usize {
        let miesto = H - self.stupnica.akcia_y() - self.stupnica.rozmer(12.0) - self.zoznam_y();
        ((miesto + self.stupnica.rozmer(4.0)) / self.krok()).floor().max(1.0) as usize
    }

    /// Riadok `i` na obrazovke (aj mimo viditeľných – poloha podľa posunu).
    pub fn riadok(&self, i: usize) -> Obdlznik {
        let r = |b: f32| self.stupnica.rozmer(b);
        let y = self.zoznam_y() + (i as f32 - self.prvy as f32) * self.krok();
        let posuvnik = if self.polozky.len() > self.viditelnych() {
            r(prvky_tv::SIRKA_POSUVNIKA) + r(10.0)
        } else {
            0.0
        };
        Obdlznik::novy(self.x + r(10.0), y, self.w - 2.0 * r(10.0) - posuvnik, self.vyska_riadka())
    }

    fn uprav_posun(&mut self) {
        let v = self.viditelnych();
        if self.zamerana < self.prvy {
            self.prvy = self.zamerana;
        } else if self.zamerana >= self.prvy + v {
            self.prvy = self.zamerana + 1 - v;
        }
        self.prvy = self.prvy.min(self.polozky.len().saturating_sub(v));
    }

    /// Riadok na súradniciach (myš).
    pub fn na_bode(&self, x: f32, y: f32) -> Option<usize> {
        let v = self.viditelnych();
        (self.prvy..(self.prvy + v).min(self.polozky.len())).find(|&i| {
            let o = self.riadok(i);
            x >= o.x && x <= o.x + o.w && y >= o.y && y <= o.y + o.h
        })
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostStlpca) -> OdozvaStlpca {
        let n = self.polozky.len();
        let pred = (self.zamerana, self.prvy, self.v_stlpci, self.vybrana);
        match u {
            UdalostStlpca::Kluc(k) => {
                if !self.v_stlpci {
                    return OdozvaStlpca::default();
                }
                match k {
                    Kluc::Hore if self.zamerana > 0 => self.zamerana -= 1,
                    Kluc::Dole if self.zamerana + 1 < n => self.zamerana += 1,
                    Kluc::Ok if n > 0 => {
                        self.vybrana = self.zamerana;
                        return OdozvaStlpca {
                            prikaz: Some(PrikazStlpca::Vyber(self.vybrana)),
                            prekresli: Some(self.oblast()),
                        };
                    }
                    Kluc::Vlavo => {
                        self.v_stlpci = false;
                        return OdozvaStlpca {
                            prikaz: Some(PrikazStlpca::DoMenu),
                            prekresli: Some(self.oblast()),
                        };
                    }
                    Kluc::Vpravo => {
                        self.v_stlpci = false;
                        return OdozvaStlpca {
                            prikaz: Some(PrikazStlpca::DoObsahu),
                            prekresli: Some(self.oblast()),
                        };
                    }
                    Kluc::Spat => return OdozvaStlpca { prikaz: Some(PrikazStlpca::Spat), prekresli: None },
                    k if crate::zoznam::je_skok(k) => {
                        match crate::zoznam::skok(
                            self.polozky.iter().map(|p| p.nazov.as_str()),
                            self.zamerana,
                            k,
                        ) {
                            Some(i) => self.zamerana = i,
                            None => return OdozvaStlpca::default(),
                        }
                    }
                    k if crate::zoznam::je_presun(k) => {
                        match crate::zoznam::presun(k, self.zamerana, n, self.viditelnych()) {
                            Some(i) => self.zamerana = i,
                            None => return OdozvaStlpca::default(),
                        }
                    }
                    _ => return OdozvaStlpca::default(),
                }
                self.uprav_posun();
            }
            UdalostStlpca::Mys(m) => match m {
                Mys::Pohyb { x, y } => match self.na_bode(x, y) {
                    Some(i) => {
                        self.zamerana = i;
                        self.v_stlpci = true;
                    }
                    None => return OdozvaStlpca::default(),
                },
                Mys::Stlacenie { x, y } => match self.na_bode(x, y) {
                    Some(i) => {
                        self.zamerana = i;
                        self.vybrana = i;
                        self.v_stlpci = true;
                        return OdozvaStlpca {
                            prikaz: Some(PrikazStlpca::Vyber(i)),
                            prekresli: Some(self.oblast()),
                        };
                    }
                    None => return OdozvaStlpca::default(),
                },
                Mys::Koliesko { riadky } if riadky != 0 => {
                    // koliesko posúva zoznam; zameranie ostane viditeľné
                    let v = self.viditelnych();
                    let max = n.saturating_sub(v);
                    let novy = (self.prvy as i64 + riadky as i64).clamp(0, max as i64) as usize;
                    if novy == self.prvy {
                        return OdozvaStlpca::default();
                    }
                    self.prvy = novy;
                    self.zamerana =
                        self.zamerana.clamp(self.prvy, (self.prvy + v - 1).min(n.saturating_sub(1)));
                }
                _ => return OdozvaStlpca::default(),
            },
        }
        if (self.zamerana, self.prvy, self.v_stlpci, self.vybrana) == pred {
            return OdozvaStlpca::default();
        }
        OdozvaStlpca { prikaz: None, prekresli: Some(self.oblast()) }
    }

    /// Nakreslí stĺpec na obrazovku `k`.
    pub fn kresli_na(&self, k: &mut Kreslic, v: &Vzhlad) {
        self.kresli_podlozku(k, v);
        self.kresli_polozky(k, v);
    }

    /// H57: kľúč statickej podložky – kým je rovnaký (s témou a mierkou), podložku môže obrazovka držať v pamäti
    /// a kresliť len [`Self::kresli_polozky`].
    pub fn kluc_podlozky(&self) -> (StupnicaTv, u32, u32) {
        (self.stupnica, self.x.to_bits(), self.w.to_bits())
    }

    /// Statická časť stĺpca: sklenená podložka s tieňom a lemom svetla.
    pub fn kresli_podlozku(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let (y0, y1) = (st.akcia_y(), H - st.akcia_y());
        let rk = R_VELKE + r(6.0);
        k.tien(self.x, y0, self.w, y1 - y0, rk, 18.0, t.tien.max(3));
        k.obdlznik(self.x, y0, self.w, y1 - y0, rk, zmiesaj(t.okolie, t.plocha, 210));
        k.lem_svetla(self.x, y0, self.w, y1 - y0, rk, 1.5, 0xFFFFFF, if t.tmava { 50 } else { 140 });
    }

    /// Nadpis, kategórie (vybraná, zameraná s rámikom, počty) a posuvník – kreslí sa na podložku.
    pub fn kresli_polozky(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        // H116: písmo o 1/3 menšie (nadpis tučne), počty rezom názvu karty
        let (rez, pocet) = (st.kategoria(), st.nazov_karty());
        let nadpis = skrat(k, &self.nadpis, self.w - 2.0 * r(16.0), tucny(rez));
        k.text(&nadpis, self.x + r(16.0), self.nadpis_z(), tucny(rez), t.text);
        let vid = self.viditelnych();
        let zam = self.zamerana();
        for i in self.prvy..(self.prvy + vid).min(self.polozky.len()) {
            let o = self.riadok(i);
            let p = &self.polozky[i];
            let zamerana = zam == Some(i);
            let vybrana = i == self.vybrana;
            if zamerana {
                k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, zmiesaj(t.plocha_vyssia, t.akcent, 70));
            } else if vybrana {
                k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, zmiesaj(t.plocha, t.akcent, 55));
            }
            let farba = if zamerana {
                t.text
            } else if vybrana {
                t.akcent_v_texte
            } else {
                t.text_druhy
            };
            let z = zakladna_v_strede(o.y, o.h, rez);
            // počet vpravo bez pilulky (posúdenie H116: v užšom stĺpci pilulka brala miesto názvu – „Filmy a seri…“)
            let mut koniec_textu = o.x + o.w - r(10.0);
            if let Some(n) = p.pocet {
                let c = n.to_string();
                let pw = k.sirka(&c, pocet);
                let px = o.x + o.w - r(10.0) - pw;
                k.text(
                    &c,
                    px,
                    zakladna_v_strede(o.y, o.h, pocet),
                    pocet,
                    if zamerana { t.text } else { t.text_druhy },
                );
                koniec_textu = px - r(10.0);
            }
            // H452 (vlastník 25. 12.: „stredný pruh orezáva názvy“): zameraný dlhý názov v dvoch riadkoch menším rezom
            // (rez roku pod názvom karty) – bez časovača (posúvanie textu by budilo kreslenie)
            let miesto = koniec_textu - (o.x + r(10.0));
            for (riadok, rez_t, z_t) in riadky_nazvu(k, st, &p.nazov, miesto, zamerana, (rez, z), o) {
                let txt = skrat(k, &riadok, miesto, rez_t);
                k.text(&txt, o.x + r(10.0), z_t, rez_t, farba);
            }
            if zamerana {
                prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, R_VELKE);
            }
        }
        if self.polozky.len() > vid {
            let pw = r(prvky_tv::SIRKA_POSUVNIKA);
            let (py, ph) = (self.zoznam_y(), vid as f32 * self.krok() - r(4.0));
            prvky_tv::posuvnik(
                k,
                t,
                self.x + self.w - r(10.0) - pw,
                py,
                pw,
                ph,
                self.prvy as f32,
                vid as f32,
                self.polozky.len() as f32,
            );
        }
    }
}

/// **H452:** riadky názvu v riadku stĺpca `o` (text, rez, účarie) – zameraný názov, ktorý sa do `miesto` nezmestí,
/// v dvoch riadkoch menším rezom ([`StupnicaTv::rok_karty`], tučnosť ostáva; delí sa pri medzere najbližšie stredu,
/// druhý riadok sa prípadne skráti); inak jeden riadok bez zmeny.
fn riadky_nazvu(
    k: &Kreslic,
    st: &StupnicaTv,
    nazov: &str,
    miesto: f32,
    zamerana: bool,
    (rez, z): (orchidea_vzhlad::miery::Rez, f32),
    o: Obdlznik,
) -> Vec<(String, orchidea_vzhlad::miery::Rez, f32)> {
    let mensi = orchidea_vzhlad::miery::Rez { velkost: st.rok_karty().velkost, ..rez };
    if !zamerana || mensi.velkost >= rez.velkost || k.sirka(nazov, rez) <= miesto {
        return vec![(nazov.to_string(), rez, z)];
    }
    let stred = zakladna_v_strede(o.y, o.h, mensi);
    let riadky = prvky_tv::dva_riadky_v_sirke(k, nazov, miesto, mensi);
    if riadky.len() < 2 {
        return vec![(nazov.to_string(), mensi, stred)];
    }
    let pol = prvky_tv::rozstup_riadkov(mensi) / 2.0;
    riadky.into_iter().zip([stred - pol, stred + pol]).map(|(t, zz)| (t, mensi, zz)).collect()
}
