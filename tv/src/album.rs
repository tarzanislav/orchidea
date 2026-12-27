//! Šetrič obrazovky – **rodinný album** (nápad vlastníka 7. 12., A 7506492370): namiesto čiernej obrazovky fotky
//! rodiny z karty. Dáta (fotky z `ORCHIDEA/ALBUM/` na 2. oddiele, zmenšenie na rozmer obrazovky, poradie,
//! nastavenia na karte, `/api/nastavenia`, Setup) robí hostiteľ (A); obrazovka fotku len nakreslí.
//!
//! - **Fotka na celú plochu:** pri inom pomere strán ako obrazovka sú okraje vyplnené **rozmazaným a stmaveným
//!   pozadím z tej istej fotky** (zmenšenina 48 bodov na šírku, roztiahnutá – rozmazanie bez ďalšieho výpočtu).
//! - **Hodiny a dátum fotky** (voliteľné) vľavo dole na clone, ktorej krytie sa dopočíta z fotky
//!   (`Kreslic::potrebna_clona` – text nad obrázkom vždy čitateľný).
//! - **Posun proti vypáleniu OLED:** každá fotka o pár bodov inde (9 polôh ako „Nočná orchidea“).
//! - **Prelínanie** (voliteľné, predvolene vypnuté – chladný systém): 10 snímok po 80 ms; hostiteľ pýta snímky len
//!   počas prelínania ([`SetricAlbum::potrebny_snimok`]), inak sa kreslí len pri novej fotke a raz za minútu (hodiny).
//!
//! - **Popis obrázka** (H191, krok 1 návrhu H185 – príprava na tematické obrázky a filmy): najviac
//!   [`RIADKOV_POPISU`] riadky malým písmom **vpravo dole** na clone dopočítanej z obrázka (≥ 4,5 : 1), s tým istým
//!   posunom proti vypáleniu ako hodiny, najviac na polovicu bezpečnej plochy (s hodinami vľavo sa nikdy nekryje);
//!   kreslí sa len s obrázkom (nová fotka, hodiny raz za minútu), nikdy každý snímok navyše. Rodinný album popis
//!   nemá (súkromné fotky) – prázdny popis = nič.
//!
//! - **H238 – šetrič Filmy** (vlastník 11. 12. na 02: „presuň hodiny doprava hore a pridaj aj dátum pod hodiny
//!   a hodiny zmenši o polovicu, dátum bude ešte trošku menší ako hodiny + názov filmu premiestni vľavo dole a názov
//!   nech je podľa jazyka“): obrázok s [`FotkaAlbumu::film`] má **hodiny vpravo hore** (polovičné oproti albumu)
//!   a pod nimi **dnešný dátum** (o pätinu menší), **názov vľavo dole** podľa jazyka rozhrania ([`NazovFilmu::pre`]).
//!   Hodiny aj dátum sa prekresľujú len raz za minútu (s hodinami), nikdy častejšie.
//!
//! Fotky sú súkromné – obrazovka nič nezapisuje ani nikam neposiela.

use crate::kreslenie::Vzhlad;
use crate::nastavenia::NastaveniaSetrica;
use crate::s3::Plagat;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Datum;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{rez_hodin, rozstup_riadkov};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Snímok prelínania (ms) a ich počet.
pub const SNIMOK_PRELINANIA_MS: u32 = 80;
const KROKOV_PRELINANIA: u8 = 10;

/// Šírka zmenšeniny pre rozmazané pozadie (body obrázka) a šírka pozadia po hladkom zväčšení (bilineárne – pri
/// kreslení sa už zväčší len štvornásobne, schodíky pod stmavením nevidno).
const SIRKA_POZADIA: usize = 48;
const SIRKA_HLADKEHO: usize = 480;

/// **H191:** najviac riadkov popisu obrázka (návrh H185 §6: miesto alebo názov; autor, licencia a zdroj).
pub const RIADKOV_POPISU: usize = 2;
/// **H191:** popis zaberie najviac tento diel šírky bezpečnej plochy (s podložkou) – hodiny vľavo dole ostanú voľné.
pub const DIEL_SIRKY_POPISU: f32 = 0.5;

/// **H191:** obdĺžnik na obrazovke (x, y, šírka, výška) v bodoch 1920 × 1080.
pub type Obdlznik = (f32, f32, f32, f32);

/// **H238:** násobok rezu hodín šetriča Filmy – polovica hodín albumu (1,4).
pub const HODINY_FILMOV: f32 = 0.7;
/// **H238:** dátum pod hodinami šetriča Filmy (× veľkosť hodín). **H253** (vlastník 12. 12. skúška 16:22–17:40:
/// „dátum na polovicu, hodiny ostávajú“): 0,8 → 0,4 – najmenej však popis stupnice (najmenší povolený rez TV;
/// pri bežnom písme 1080p tak dátum 32 → 24 bodov, pri väčšom písme a 4K naozaj polovica).
pub const DATUM_FILMOV: f32 = 0.4;

/// **H238:** názov filmu či seriálu na šetriči Filmy – názov zo servera (`title`), pôvodný názov
/// (`original_title`) a rok. [F, kód] Klient S3 jazyk v požiadavke neposiela (ani `Accept-Language`, ani parameter);
/// server dáva `title` v jazyku svojich metadát a vedľa neho `original_title`. **Súkromie:** `Debug` bez názvov.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct NazovFilmu {
    pub nazov: String,
    pub povodny: Option<String>,
    pub rok: Option<u32>,
    /// **H466 (vlastník 26. 12.: „do šetiča, kde sa striedajú plagáty filmov, dať aktívny prvok – zájde na ten
    /// film/seriál“):** id titulu na serveri médií – OK na šetriči otvorí jeho detail; `None` = nič (len zavrie)
    pub id: Option<String>,
}

impl std::fmt::Debug for NazovFilmu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NazovFilmu(rok {:?}, pôvodný {})", self.rok, self.povodny.is_some())
    }
}

impl NazovFilmu {
    /// Názov na obrazovku v jazyku `j` (vlastník 11. 12.: „pri CZ aj SK nech je IBA český názov a pri EN jazyku nech
    /// je EN názov filmu/seriálu“): cs a sk – názov servera (český), bez neho pôvodný; en – pôvodný (anglický film
    /// ho má po anglicky), bez neho názov servera. S rokom „Názov (rok)“.
    pub fn pre(&self, j: Jazyk) -> String {
        let cisty = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
        let nazov = Some(cisty(&self.nazov)).filter(|t| !t.is_empty());
        let povodny = self.povodny.as_deref().map(cisty).filter(|t| !t.is_empty());
        let n = match j {
            Jazyk::En => povodny.or(nazov),
            Jazyk::Cs | Jazyk::Sk => nazov.or(povodny),
        }
        .unwrap_or_default();
        match self.rok {
            Some(r) if (1870..=2200).contains(&r) && !n.is_empty() => format!("{n} ({r})"),
            _ => n,
        }
    }
}

/// Fotka albumu pripravená hostiteľom.
#[derive(Debug, Clone, PartialEq)]
pub struct FotkaAlbumu {
    /// fotka zmenšená tak, aby sa zmestila do obrazovky (v obrazových bodoch obrazovky, pomer strán zachovaný)
    pub obraz: Plagat,
    /// dátum snímania z Exif (rok, mesiac, deň); `None` = neznámy (dátum sa nekreslí)
    pub datum: Option<(u16, u8, u8)>,
    /// **H191 (krok 1 návrhu H185):** popis obrázka od hostiteľa – najviac [`RIADKOV_POPISU`] riadky vpravo dole
    /// (tematické obrázky: miesto, autor a licencia; filmy: „Názov (rok)“), dlhší riadok sa skráti výpustkou;
    /// prázdny = nič (rodinný album – súkromné fotky bez popisu)
    pub popis: Vec<String>,
    /// **H238:** šetrič Filmy – názov filmu (vľavo dole podľa jazyka), hodiny a dnešný dátum vpravo hore; `None` =
    /// album a tematické obrázky (hodiny a dátum fotky vľavo dole, popis vpravo dole)
    pub film: Option<NazovFilmu>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostAlbumu {
    /// ďalšia fotka (podľa intervalu z nastavení)
    Fotka(Box<FotkaAlbumu>),
    /// raz za minútu – hodiny
    Cas { hodina: u8, minuta: u8 },
    /// **H238:** dnešný dátum (šetrič Filmy – pod hodinami); hostiteľ ho posiela s hodinami, prekreslí sa s nimi
    Den(Datum),
    /// ďalší snímok prelínania ([`SetricAlbum::potrebny_snimok`])
    Snimok,
}

/// Hodiny a dátum fotky vľavo dole: obdĺžnik podložky (x, y, šírka, výška) a texty.
struct RozlozenieHodin {
    obdlznik: Obdlznik,
    hodiny: Option<String>,
    datum: Option<String>,
}

/// Fotka s pripraveným rozmazaným pozadím.
#[derive(Debug, Clone)]
struct Pripravena {
    fotka: FotkaAlbumu,
    pozadie: Plagat,
    /// poradie fotky – posun proti vypáleniu
    poradie: u32,
}

/// Šetrič – rodinný album.
#[derive(Debug, Clone)]
pub struct SetricAlbum {
    stupnica: StupnicaTv,
    nastavenia: NastaveniaSetrica,
    fotka: Option<Pripravena>,
    predosla: Option<Pripravena>,
    /// krok prelínania (0 … `KROKOV_PRELINANIA`; na konci len nová fotka)
    krok: u8,
    cas: Option<(u8, u8)>,
    /// H238: dnešný dátum (šetrič Filmy)
    dnes: Option<Datum>,
    poradie: u32,
}

impl SetricAlbum {
    pub fn novy(st: StupnicaTv, nastavenia: NastaveniaSetrica) -> SetricAlbum {
        SetricAlbum {
            stupnica: st,
            nastavenia,
            fotka: None,
            predosla: None,
            krok: KROKOV_PRELINANIA,
            cas: None,
            dnes: None,
            poradie: 0,
        }
    }

    /// Je nejaká fotka (bez fotky hostiteľ ukáže šetrič „Nočná orchidea“).
    pub fn ma_fotku(&self) -> bool {
        self.fotka.is_some()
    }

    /// **H466:** id titulu práve ukázaného obrázka šetriča Filmy (OK otvorí detail); album a tematické obrázky `None`.
    pub fn id_titulu(&self) -> Option<&str> {
        self.fotka.as_ref()?.fotka.film.as_ref()?.id.as_deref()
    }

    /// Za koľko ms pýta ďalší snímok prelínania; `None` = nič (kreslí sa až pri udalosti).
    pub fn potrebny_snimok(&self) -> Option<u32> {
        (self.predosla.is_some() && self.krok < KROKOV_PRELINANIA).then_some(SNIMOK_PRELINANIA_MS)
    }

    /// Udalosť; `true` = prekresliť obrazovku.
    pub fn udalost(&mut self, u: UdalostAlbumu) -> bool {
        match u {
            UdalostAlbumu::Fotka(f) => {
                self.poradie = self.poradie.wrapping_add(1);
                let nova =
                    Pripravena { pozadie: hladke(&zmensenina(&f.obraz)), fotka: *f, poradie: self.poradie };
                self.predosla = if self.nastavenia.prelinanie { self.fotka.take() } else { None };
                self.fotka = Some(nova);
                self.krok = if self.predosla.is_some() { 1 } else { KROKOV_PRELINANIA };
                true
            }
            UdalostAlbumu::Cas { hodina, minuta } => {
                let novy = Some((hodina, minuta));
                let zmena = self.cas != novy && self.nastavenia.hodiny;
                self.cas = novy;
                zmena
            }
            UdalostAlbumu::Den(d) => {
                let zmena = self.dnes != Some(d) && self.nastavenia.hodiny && self.je_film();
                self.dnes = Some(d);
                zmena
            }
            UdalostAlbumu::Snimok => {
                if self.potrebny_snimok().is_none() {
                    return false;
                }
                self.krok += 1;
                if self.krok >= KROKOV_PRELINANIA {
                    self.predosla = None;
                }
                true
            }
        }
    }

    /// **H238:** na obrazovke je obrázok šetriča Filmy (hodiny vpravo hore, názov vľavo dole).
    pub fn je_film(&self) -> bool {
        self.fotka.as_ref().is_some_and(|f| f.fotka.film.is_some())
    }

    /// Nakreslí šetrič v mierke `mierka` (1 = 1920 × 1080).
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let mut k = Kreslic::novy(W, H, mierka, 0x000000);
        let Some(f) = &self.fotka else { return k };
        kresli_fotku(&mut k, f);
        if let Some(p) = &self.predosla {
            // prelínanie: stará fotka zhora s klesajúcim krytím
            let mut stara = Kreslic::novy(W, H, mierka, 0x000000);
            kresli_fotku(&mut stara, p);
            let a = (255 - u32::from(self.krok) * 255 / u32::from(KROKOV_PRELINANIA)) as u8;
            for (b, s) in k.p.body.iter_mut().zip(&stara.p.body) {
                *b = zmiesaj(*b, *s, a);
            }
        }
        if self.nastavenia.hodiny {
            self.kresli_hodiny(&mut k, v, f);
        }
        // H191: popis len novej fotky (pri prelínaní nie dva popisy cez seba); H238: pri filme názov vľavo dole
        self.kresli_popis(&mut k, v);
        k
    }

    /// **H191:** obdĺžnik popisu (x, y, šírka, výška – s podložkou) a jeho riadky skrátené na najviac
    /// [`DIEL_SIRKY_POPISU`] bezpečnej plochy; `None` = popis nie je. Vpravo dole v bezpečnej ploche grafiky
    /// (text od okraja podložky o jej vnútorný okraj) s posunom proti vypáleniu ako hodiny.
    /// **H238:** pri filme ([`FotkaAlbumu::film`]) je to názov v jazyku `v` **vľavo dole** (jeden riadok).
    pub fn obdlznik_popisu(&self, k: &Kreslic, v: &Vzhlad) -> Option<(Obdlznik, Vec<String>)> {
        let f = self.fotka.as_ref()?;
        let st = &self.stupnica;
        let rez = st.popis;
        let p = st.rozmer(24.0);
        let najviac = DIEL_SIRKY_POPISU * (W - 2.0 * st.okraj_x()) - 2.0 * p;
        let zdroj: Vec<String> = match &f.fotka.film {
            Some(n) => vec![n.pre(v.jazyk)],
            None => f.fotka.popis.clone(),
        };
        let riadky: Vec<String> = zdroj
            .iter()
            .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|t| !t.is_empty())
            .take(RIADKOV_POPISU)
            .map(|t| skrat(k, &t, najviac, rez))
            .collect();
        if riadky.is_empty() {
            return None;
        }
        let w = riadky.iter().map(|t| k.sirka(t, rez)).fold(0.0, f32::max);
        let h = (HORE - DOLE) * rez.velkost + (riadky.len() - 1) as f32 * rozstup_riadkov(rez);
        let (dx, dy) = posun(f.poradie);
        let (bw, bh) = (w + 2.0 * p, h + 2.0 * p);
        let x = if f.fotka.film.is_some() { st.okraj_x() + dx } else { W - st.okraj_x() - bw + dx };
        Some(((x, H - st.okraj_y() - bh + dy, bw, bh), riadky))
    }

    /// **H191:** popis vpravo dole na clone dopočítanej z obrázka (biely text ≥ 4,5 : 1) – malé písmo, žiadna
    /// animácia; počíta sa len pri kreslení obrázka (nová fotka, hodiny raz za minútu).
    fn kresli_popis(&self, k: &mut Kreslic, v: &Vzhlad) {
        let Some(((x, y, w, h), riadky)) = self.obdlznik_popisu(k, v) else { return };
        let st = &self.stupnica;
        let (rez, p) = (st.popis, st.rozmer(24.0));
        let biela = orchidea_vzhlad::tema::TEXT_NA_OBRAZE;
        let a = k.potrebna_clona(x, y, w, h, biela, 0x000000, 4.5);
        k.obdlznik_a(x, y, w, h, st.rozmer(16.0), 0x000000, f32::from(a));
        let mut z = y + p + HORE * rez.velkost;
        for t in &riadky {
            k.text(t, x + p, z, rez, biela);
            z += rozstup_riadkov(rez);
        }
    }

    /// **H191:** obdĺžnik hodín a dátumu vľavo dole (s podložkou); `None` = hodiny sú vypnuté alebo nie je čo ukázať.
    pub fn obdlznik_hodin(&self, k: &Kreslic, v: &Vzhlad) -> Option<Obdlznik> {
        let f = self.fotka.as_ref()?;
        if !self.nastavenia.hodiny {
            return None;
        }
        self.rozlozenie_hodin(k, v, f).map(|r| r.obdlznik)
    }

    /// Rozloženie hodín a dátumu fotky vľavo dole; `None` = nie je čo ukázať (čas ešte nie je a fotka nemá dátum).
    fn rozlozenie_hodin(&self, k: &Kreslic, v: &Vzhlad, f: &Pripravena) -> Option<RozlozenieHodin> {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let film = f.fotka.film.is_some();
        let (rez, rez_datumu) = self.rezy_hodin(film);
        let (dx, dy) = posun(f.poradie);
        // tvar času ako Domov a Nočná orchidea – „09:05“ (orchidea_lokalizacia::datum::cas, kontrola šetriča H164)
        let hodiny = self.cas.map(|(h, m)| orchidea_lokalizacia::datum::cas(h, m));
        // H238: pri filme dnešný dátum (ako Nočná orchidea – „12. decembra“), pri fotke dátum snímania
        let datum = if film {
            self.dnes.filter(|_| hodiny.is_some()).map(|d| texty::datum(v.jazyk, d))
        } else {
            f.fotka.datum.map(|(rok, mesiac, den)| {
                orchidea_lokalizacia::datum_cislami(i32::from(rok), mesiac, den, v.jazyk)
            })
        };
        if hodiny.is_none() && datum.is_none() {
            return None;
        }
        let mut w: f32 = 0.0;
        let mut h = 0.0;
        if let Some(t) = &hodiny {
            w = w.max(k.sirka_cisel(t, rez));
            h += (HORE - DOLE) * rez.velkost;
        }
        if let Some(d) = &datum {
            w = w.max(k.sirka(d, rez_datumu));
            h += r(12.0) + (HORE - DOLE) * rez_datumu.velkost;
        }
        let p = r(24.0);
        let (bw, bh) = (w + 2.0 * p, h + 2.0 * p);
        // H238: film – vpravo hore; fotka – vľavo dole
        let (x, y) = if film {
            (W - st.okraj_x() - bw + dx, st.okraj_y() + dy)
        } else {
            (st.okraj_x() + dx, H - st.okraj_y() - bh + dy)
        };
        Some(RozlozenieHodin { obdlznik: (x, y, bw, bh), hodiny, datum })
    }

    /// Rez hodín a rez dátumu: album – hodiny × 1,4 a text stupnice; **H238** film – hodiny × [`HODINY_FILMOV`]
    /// (polovica) a dátum × [`DATUM_FILMOV`] veľkosti hodín (aspoň popis stupnice).
    fn rezy_hodin(&self, film: bool) -> (Rez, Rez) {
        let st = &self.stupnica;
        if !film {
            return (rez_hodin(st, 1.4), st.text);
        }
        let hodiny = rez_hodin(st, HODINY_FILMOV);
        let velkost = ((hodiny.velkost * DATUM_FILMOV / 2.0).round() * 2.0).max(st.popis.velkost);
        let datum = Rez { meno: "dátum", velkost, hrubka: st.text.hrubka * velkost / st.text.velkost };
        (hodiny, datum)
    }

    /// Hodiny a dátum fotky vľavo dole na clone dopočítanej z fotky (biely text ≥ 4,5 : 1).
    fn kresli_hodiny(&self, k: &mut Kreslic, v: &Vzhlad, f: &Pripravena) {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let film = f.fotka.film.is_some();
        let (rez, rez_datumu) = self.rezy_hodin(film);
        let Some(RozlozenieHodin { obdlznik: (x, y, w, h), hodiny, datum }) = self.rozlozenie_hodin(k, v, f)
        else {
            return;
        };
        let p = r(24.0);
        let biela = orchidea_vzhlad::tema::TEXT_NA_OBRAZE;
        let a = k.potrebna_clona(x, y, w, h, biela, 0x000000, 4.5);
        k.obdlznik_a(x, y, w, h, r(16.0), 0x000000, f32::from(a));
        let mut z = y + p;
        // H238: film – zarovnané vpravo (hodiny aj dátum pri pravom okraji podložky)
        let x_textu = |sirka: f32| if film { x + w - p - sirka } else { x + p };
        if let Some(t) = &hodiny {
            z += HORE * rez.velkost;
            k.cisla(t, x_textu(k.sirka_cisel(t, rez)), z, rez, biela);
            z -= DOLE * rez.velkost;
        }
        if let Some(d) = &datum {
            z += r(12.0) + HORE * rez_datumu.velkost;
            k.text(d, x_textu(k.sirka(d, rez_datumu)), z, rez_datumu, biela);
        }
    }
}

/// Fotka v strede obrazovky (s posunom) na rozmazanom stmavenom pozadí z tej istej fotky.
fn kresli_fotku(k: &mut Kreslic, f: &Pripravena) {
    let m = k.mierka;
    let o = &f.fotka.obraz;
    let (pw, ph) = (f.pozadie.w as f32, f.pozadie.h as f32);
    // pozadie: zmenšenina roztiahnutá tak, aby pokryla celú obrazovku (orez), stmavená
    let pokryt = (W / pw).max(H / ph);
    let (bw, bh) = (pw * pokryt, ph * pokryt);
    k.obraz(&f.pozadie.body, f.pozadie.w, f.pozadie.h, (W - bw) / 2.0, (H - bh) / 2.0, bw, bh, 0.0);
    k.clona(0.0, 0.0, W, H, 0x000000, 160);
    // fotka: v bodoch obrazovky (obrazové body / mierka), najviac celá obrazovka
    let zmestit = ((W * m) / o.w as f32).min((H * m) / o.h as f32).min(1.0);
    let (fw, fh) = (o.w as f32 * zmestit / m, o.h as f32 * zmestit / m);
    let (dx, dy) = posun(f.poradie);
    let x = ((W - fw) / 2.0 + dx).clamp(0.0, (W - fw).max(0.0));
    let y = ((H - fh) / 2.0 + dy).clamp(0.0, (H - fh).max(0.0));
    k.obraz(&o.body, o.w, o.h, x, y, fw, fh, 0.0);
}

/// Posun fotky a hodín proti vypáleniu OLED: 9 polôh po 8 bodoch podľa poradia fotky.
fn posun(poradie: u32) -> (f32, f32) {
    let i = poradie % 9;
    ((i % 3) as f32 * 8.0 - 8.0, (i / 3) as f32 * 8.0 - 8.0)
}

/// Zmenšenina zväčšená bilineárne na [`SIRKA_HLADKEHO`] bodov (hladké rozmazané pozadie, raz na fotku).
fn hladke(o: &Plagat) -> Plagat {
    let w = SIRKA_HLADKEHO;
    let h = ((o.h * w) / o.w.max(1)).max(1);
    let kanal = |b: u32, s: u32| ((b >> s) & 0xFF) as f32;
    let mut body = Vec::with_capacity(w * h);
    for r in 0..h {
        let fy = ((r as f32 + 0.5) * o.h as f32 / h as f32 - 0.5).clamp(0.0, (o.h - 1) as f32);
        let (y0, ty) = (fy.floor() as usize, fy.fract());
        let y1 = (y0 + 1).min(o.h - 1);
        for c in 0..w {
            let fx = ((c as f32 + 0.5) * o.w as f32 / w as f32 - 0.5).clamp(0.0, (o.w - 1) as f32);
            let (x0, tx) = (fx.floor() as usize, fx.fract());
            let x1 = (x0 + 1).min(o.w - 1);
            let [a, b, cc, d] =
                [o.body[y0 * o.w + x0], o.body[y0 * o.w + x1], o.body[y1 * o.w + x0], o.body[y1 * o.w + x1]];
            let mut v = 0u32;
            for sft in [16, 8, 0] {
                let horne = kanal(a, sft) * (1.0 - tx) + kanal(b, sft) * tx;
                let dolne = kanal(cc, sft) * (1.0 - tx) + kanal(d, sft) * tx;
                v |= ((horne * (1.0 - ty) + dolne * ty).round() as u32).min(255) << sft;
            }
            body.push(v);
        }
    }
    Plagat { body, w, h }
}

/// Zmenšenina fotky na [`SIRKA_POZADIA`] bodov na šírku priemerom blokov (rozmazané pozadie).
fn zmensenina(o: &Plagat) -> Plagat {
    let w = SIRKA_POZADIA.min(o.w.max(1));
    let h = ((o.h * w) / o.w.max(1)).max(1);
    let mut body = Vec::with_capacity(w * h);
    for r in 0..h {
        let (y0, y1) = (r * o.h / h, ((r + 1) * o.h / h).max(r * o.h / h + 1).min(o.h));
        for c in 0..w {
            let (x0, x1) = (c * o.w / w, ((c + 1) * o.w / w).max(c * o.w / w + 1).min(o.w));
            let (mut sr, mut sg, mut sb, mut n) = (0u64, 0u64, 0u64, 0u64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let b = o.body[y * o.w + x];
                    sr += u64::from((b >> 16) & 0xFF);
                    sg += u64::from((b >> 8) & 0xFF);
                    sb += u64::from(b & 0xFF);
                    n += 1;
                }
            }
            let n = n.max(1);
            body.push((((sr / n) as u32) << 16) | (((sg / n) as u32) << 8) | (sb / n) as u32);
        }
    }
    Plagat { body, w, h }
}
