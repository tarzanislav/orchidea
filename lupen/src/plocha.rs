//! Plocha – prvky s rozložením, stav pod myšou / stlačenia / zamerania, spracovanie vstupu a chladné prekreslenie.

use crate::prvok::Prvok;
use crate::vstup::{Akcia, Klaves, TlacidloMysi, Vstup};
use orchidea_pismo::Pismo;
use orchidea_vzhlad::Ikona;
use orchidea_vzhlad::kontrast::pomer;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{
    IKONA, NADPIS, POLE, POPIS, R_MALE, Rez, STITOK, TEXT, TLACIDLO, TLACIDLO_MALE, TLACIDLO_REZ, UCHOP,
    ZAMERANIE_HRUBKA, ZAMERANIE_ODSTUP,
};
use orchidea_vzhlad::prvky::{self, Druh, Stav};
use orchidea_vzhlad::tema::Tema;

/// Medzera medzi riadkami stĺpca a prvkami riadku (mriežka 4 bodov).
const MEDZERA: f32 = 8.0;
/// Výška riadku s prepínačom.
const RIADOK_PREPINACA: f32 = 32.0;
/// Výška posuvníka (meno a hodnota nad stopou).
const VYSKA_POSUVNIKA: f32 = 36.0;
/// Šírka posuvníka, poľa a prepínača v riadku s inými prvkami.
const SIRKA_V_RIADKU: f32 = 160.0;
/// Výška odkazu (text a podčiarknutie).
const VYSKA_ODKAZU: f32 = 24.0;
/// Výška bubliny s popisom.
const VYSKA_BUBLINY: f32 = 28.0;
/// Presah kreslenia mimo prvku: rámik zamerania a vyhladenie; pri posuvníku úchop so svätožiarou.
const PRESAH: f32 = ZAMERANIE_ODSTUP + ZAMERANIE_HRUBKA + 2.0;
const PRESAH_POSUVNIKA: f32 = 16.0;
/// Presah bubliny: tieň siaha 6 bodov do strán a 9 nadol (je posunutý o polovicu rozsahu) + vyhladenie.
const PRESAH_BUBLINY: f32 = 12.0;
/// Hviezdička hodnotenia: štvorec s ikonou 20 bodov v strede.
const HVIEZDA: f32 = 28.0;
/// Časť štítka s odobratím pre × (vpravo).
const ODOBRAT: f32 = 24.0;
/// Farebná vzorka témy pred textom štítka (priemer kruhu).
const VZORKA: f32 = 14.0;

/// Obdĺžnik v bodoch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obdlznik {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Obdlznik {
    pub fn novy(x: f32, y: f32, w: f32, h: f32) -> Obdlznik {
        Obdlznik { x, y, w, h }
    }

    /// Bod (x, y) leží vnútri (ľavý a horný okraj áno, pravý a dolný nie).
    pub fn obsahuje(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    /// Obdĺžnik zväčšený o `d` na každú stranu.
    pub fn rozsireny(&self, d: f32) -> Obdlznik {
        Obdlznik { x: self.x - d, y: self.y - d, w: self.w + 2.0 * d, h: self.h + 2.0 * d }
    }

    /// Spoločná časť (žiadna, ak sa nepretínajú).
    pub fn prienik(&self, o: &Obdlznik) -> Option<Obdlznik> {
        let (x0, y0) = (self.x.max(o.x), self.y.max(o.y));
        let (x1, y1) = ((self.x + self.w).min(o.x + o.w), (self.y + self.h).min(o.y + o.h));
        (x1 > x0 && y1 > y0).then_some(Obdlznik { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
    }

    /// Najmenší obdĺžnik, ktorý obsahuje oba.
    pub fn zjednotenie(&self, o: &Obdlznik) -> Obdlznik {
        let (x0, y0) = (self.x.min(o.x), self.y.min(o.y));
        let (x1, y1) = ((self.x + self.w).max(o.x + o.w), (self.y + self.h).max(o.y + o.h));
        Obdlznik { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
    }

    /// V obrazových bodoch plátna `sirka × vyska` pri mierke (x0, y0, x1, y1; zaokrúhlené smerom von).
    pub fn v_bodoch(&self, mierka: f32, sirka: usize, vyska: usize) -> (usize, usize, usize, usize) {
        let k = |v: f32, max: usize| (v.max(0.0) as usize).min(max);
        (
            k((self.x * mierka).floor(), sirka),
            k((self.y * mierka).floor(), vyska),
            k(((self.x + self.w) * mierka).ceil(), sirka),
            k(((self.y + self.h) * mierka).ceil(), vyska),
        )
    }
}

/// Čím plocha vyplní svoje hranice pred kreslením prvkov. Pri [`Pozadie::Ziadne`] kreslí pozadie ateliér – pred
/// [`Plocha::kresli_oblast`] musí obnoviť pozadie v tej istej oblasti.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pozadie {
    Ziadne,
    /// `Tema::plocha` – hlavná plocha okna
    Plocha,
    /// `Tema::plocha_vyssia` – panel, ponuka, karta
    PlochaVyssia,
}

/// Kurzor myši, ktorý má okno ukázať.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kurzor {
    Sipka,
    /// textový kurzor nad poľom
    Text,
    /// ťahanie posuvníka
    Vodorovne,
}

/// Odozva na vstup.
#[derive(Debug, Clone, PartialEq)]
pub struct Odozva<I> {
    /// čo sa stalo (najčastejšie nič alebo jedna akcia)
    pub akcie: Vec<Akcia<I>>,
    /// vstup patril ploche (myš nad ňou alebo ťahanie, kláves pri zameranom prvku) – ateliér ho už nespracuje
    pub spracovane: bool,
}

#[derive(Debug)]
struct Zaznam<I> {
    id: I,
    prvok: Prvok,
    vypnuty: bool,
    /// plocha prvku na myš a rozloženie
    r: Obdlznik,
    /// šírka bubliny (0 = prvok bublinu nemá) – zmeraná pri rozložení
    sirka_bubliny: f32,
    /// šírka bubliny nad × štítka s odobratím
    sirka_bubliny_odobrat: f32,
    /// skupina volieb (štítky, prepínače, tlačidlá s jednou voľbou) – pre klávesnicu jedna zastávka
    skupina: Option<u32>,
}

/// Stav plochy podľa označení prvkov – pre ateliér, ktorý plochu skladá znova pri každom kreslení a vstupe
/// (hodnoty berie zo svojho stavu): [`Plocha::stav`] po vstupe uloží, [`Plocha::obnov_stav`] po zložení vráti.
#[derive(Debug, Clone, PartialEq)]
pub struct StavPlochy<I> {
    pub pod_mysou: Option<I>,
    pub stlaceny: Option<I>,
    pub zamerany: Option<I>,
    pub zameranie_viditelne: bool,
    pub tahanie: bool,
    /// písanie do zameraného poľa: (pôvodný text, napísaný text)
    pub uprava: Option<(String, String)>,
    /// myš je nad × štítka s odobratím (prvok pod myšou)
    pub na_odobrati: bool,
}

impl<I> Default for StavPlochy<I> {
    fn default() -> Self {
        StavPlochy {
            pod_mysou: None,
            stlaceny: None,
            zamerany: None,
            zameranie_viditelne: false,
            tahanie: false,
            uprava: None,
            na_odobrati: false,
        }
    }
}

/// Farba náhľadu hodnotenia pod myšou: svetlejšia (najviac o 70/255 do bielej), ale s kontrastom aspoň 3 : 1
/// voči plochám témy (WCAG 1.4.11 – grafický prvok).
fn farba_nahladu(t: &Tema, f: u32) -> u32 {
    (0..=14u8)
        .rev()
        .map(|i| orchidea_pismo::zmiesaj(f, 0xFFFFFF, i * 5))
        .find(|&c| pomer(c, t.plocha) >= 3.0 && pomer(c, t.plocha_vyssia) >= 3.0)
        .unwrap_or(f)
}

/// Šírka textu v bodoch – rovnako ako pri kreslení (`Kreslic::sirka` v tej istej mierke).
fn sirka(pismo: &Pismo, mierka: f32, t: &str, rez: Rez) -> f32 {
    pismo.sirka(t, rez.velkost * mierka, rez.hrubka * mierka) / mierka
}

/// Skupina prvkov rozhrania so stavom. Všetko v bodoch; `mierka` musí byť tá istá ako v kresliči (meria sa ňou
/// šírka textu tak ako pri kreslení). Písmo dáva ateliér len pri rozložení – plocha ho nedrží, zložiť ju je lacné.
#[derive(Debug)]
pub struct Plocha<I> {
    hranice: Obdlznik,
    pozadie: Pozadie,
    mierka: f32,
    prvky: Vec<Zaznam<I>>,
    pod_mysou: Option<usize>,
    stlaceny: Option<usize>,
    zamerany: Option<usize>,
    /// rámik zamerania len po klávesnici (po kliknutí myšou nie)
    zameranie_viditelne: bool,
    tahanie: bool,
    /// pôvodný text poľa, ktoré sa práve upravuje (zamerané pole)
    uprava: Option<String>,
    /// myš je nad × štítka s odobratím `pod_mysou`
    na_odobrati: bool,
    zmeny: Vec<Obdlznik>,
    /// tlačidlá, odkazy, prepínače a štítky konajú už pri stlačení (ako lišta ateliéru), nie pri pustení
    klik_pri_stlaceni: bool,
    /// bublina vždy pod prvkom s týmto odstupom (lišta nástrojov); inak nad ním, ak sa zmestí
    bublina_pod: Option<f32>,
    /// prvky ležia na vyššej vrstve (karta, dialóg na ploche `plocha_vyssia`)
    vyssia_vrstva: bool,
}

/// Rozloženie prvkov do stĺpca (riadky pod sebou) – vytvorí [`Plocha::stlpec`].
#[derive(Debug)]
pub struct Stlpec<'a, I> {
    plocha: &'a mut Plocha<I>,
    pismo: &'a Pismo,
    x: f32,
    y: f32,
    w: f32,
}

impl<I: Copy + PartialEq + std::fmt::Debug> Stlpec<'_, I> {
    /// Prvok na celý riadok (tlačidlo a štítok vo svojej šírke). Vráti jeho obdĺžnik.
    pub fn prvok(&mut self, id: I, prvok: Prvok) -> Obdlznik {
        let (w, h) = self.plocha.rozmer(self.pismo, &prvok, self.w);
        let r = Obdlznik::novy(self.x, self.y, w, h);
        self.plocha.pridaj_na(self.pismo, id, prvok, r);
        self.y += h + MEDZERA;
        r
    }

    /// Prvky vedľa seba (tlačidlá, štítky) s medzerou 8 bodov; čo sa nezmestí, ide do ďalšieho riadku.
    /// Vráti obdĺžnik celej skupiny.
    pub fn riadok(&mut self, polozky: Vec<(I, Prvok)>) -> Obdlznik {
        let (zaciatok, mut x, mut vyska) = (self.y, self.x, 0.0f32);
        for (id, prvok) in polozky {
            let (w, h) = self.plocha.rozmer_v_riadku(self.pismo, &prvok);
            if x > self.x && x + w > self.x + self.w {
                self.y += vyska + MEDZERA;
                (x, vyska) = (self.x, 0.0);
            }
            self.plocha.pridaj_na(self.pismo, id, prvok, Obdlznik::novy(x, self.y, w, h));
            x += w + MEDZERA;
            vyska = vyska.max(h);
        }
        self.y += vyska + MEDZERA;
        Obdlznik::novy(self.x, zaciatok, self.w, self.y - MEDZERA - zaciatok)
    }

    /// Voľné miesto.
    pub fn medzera(&mut self, h: f32) {
        self.y += h;
    }

    /// Kde začne ďalší riadok.
    pub fn y(&self) -> f32 {
        self.y
    }
}

impl<I: Copy + PartialEq + std::fmt::Debug> Plocha<I> {
    /// Prázdna plocha v hranici `hranice` (body). Prvky nech majú od hranice aspoň 16 bodov (rámik zamerania
    /// a úchop posuvníka sa kreslia mimo prvku, ale nikdy mimo hranice).
    pub fn nova(hranice: Obdlznik, pozadie: Pozadie, mierka: f32) -> Plocha<I> {
        Plocha {
            hranice,
            pozadie,
            mierka,
            prvky: Vec::new(),
            pod_mysou: None,
            stlaceny: None,
            zamerany: None,
            zameranie_viditelne: false,
            tahanie: false,
            uprava: None,
            na_odobrati: false,
            zmeny: vec![hranice],
            klik_pri_stlaceni: false,
            bublina_pod: None,
            vyssia_vrstva: false,
        }
    }

    /// Prvky ležia na vyššej vrstve (karta nastavení, dialóg): výplň štítka je o stupeň výraznejšia a bežné
    /// tlačidlo má obrys – inak by v tmavých témach splývali s plochou karty.
    pub fn nastav_vyssiu_vrstvu(&mut self, vyssia: bool) {
        self.vyssia_vrstva = vyssia;
    }

    /// Tlačidlá, odkazy, prepínače a štítky konajú už pri stlačení myšou (ateliér, ktorého lišta to tak má) –
    /// predvolene až pri pustení nad prvkom (dá sa rozmyslieť odchodom myšou).
    pub fn nastav_klik_pri_stlaceni(&mut self, pri_stlaceni: bool) {
        self.klik_pri_stlaceni = pri_stlaceni;
    }

    /// Bublina vždy pod prvkom s odstupom `odstup` bodov (lišta nástrojov – nad ňou nie je miesto); `None` =
    /// nad prvkom, ak sa zmestí do hraníc, inak pod ním.
    pub fn nastav_bublinu_pod(&mut self, odstup: Option<f32>) {
        self.bublina_pod = odstup;
    }

    /// Zaradí prvok do skupiny volieb `skupina` (napr. riadok štítkov, z ktorých platí jeden): pre klávesnicu je
    /// skupina jedna zastávka – Tab, hore a dole prídu na jej vybraný prvok (inak prvý), vľavo a vpravo sa vyberá
    /// v nej (vybraný prvok sa hneď prepne – akcia ako pri kliknutí).
    pub fn nastav_skupinu(&mut self, id: I, skupina: u32) {
        if let Some(i) = self.index(id) {
            self.prvky[i].skupina = Some(skupina);
        }
    }

    /// Prvok, ktorý by myš v bode (x, y) ovládala (zapnutý, nie nadpis).
    pub fn prvok_na(&self, x: f32, y: f32) -> Option<I> {
        self.index_na(x, y).map(|i| self.prvky[i].id)
    }

    /// Hranice plochy.
    pub fn hranice(&self) -> Obdlznik {
        self.hranice
    }

    /// Rozloženie do stĺpca so ľavým horným rohom (x, y) a šírkou `w`; `pismo` meria texty (STONKA).
    pub fn stlpec<'a>(&'a mut self, pismo: &'a Pismo, x: f32, y: f32, w: f32) -> Stlpec<'a, I> {
        Stlpec { plocha: self, pismo, x, y, w }
    }

    /// Odstráni všetky prvky (nové rozloženie – iná veľkosť okna, iná mierka); zameranie sa zachová podľa
    /// označenia prvku pri ďalšom [`Plocha::zamer`].
    pub fn vyprazdni(&mut self) {
        self.prvky.clear();
        (self.pod_mysou, self.stlaceny, self.zamerany, self.tahanie, self.uprava) =
            (None, None, None, false, None);
        self.na_odobrati = false;
        self.zmeny.push(self.hranice);
    }

    /// Zmení hranice a mierku (okno inej veľkosti, iná obrazovka); prvky treba rozložiť znova.
    pub fn nastav_hranice(&mut self, hranice: Obdlznik, mierka: f32) {
        (self.hranice, self.mierka) = (hranice, mierka);
        self.vyprazdni();
    }

    /// Pridá prvok na miesto `r`, ktoré určil ateliér (vlastné rozloženie); `pismo` zmeria bublinu.
    pub fn pridaj_na(&mut self, pismo: &Pismo, id: I, prvok: Prvok, r: Obdlznik) {
        let m = self.mierka;
        let sirka_bubliny = prvok.tip().map_or(0.0, |(tip, klaves)| {
            let kw = klaves.map(|s| sirka(pismo, m, s, POPIS) + 12.0);
            sirka(pismo, m, tip, TEXT) + 20.0 + kw.map_or(0.0, |k| k + 8.0)
        });
        let sirka_bubliny_odobrat = match &prvok {
            Prvok::Slovo { tip_odobrat: Some(t), .. } => sirka(pismo, m, t, TEXT) + 20.0,
            _ => 0.0,
        };
        self.prvky.push(Zaznam {
            id,
            prvok,
            vypnuty: false,
            r,
            sirka_bubliny,
            sirka_bubliny_odobrat,
            skupina: None,
        });
        self.zmena(self.prvky.len() - 1);
    }

    fn sirka_tlacidla(&self, pismo: &Pismo, ikona: bool, text: Option<&str>, h: f32) -> f32 {
        let ik = if h >= 32.0 { IKONA } else { 16.0 };
        match (ikona, text) {
            (true, None) | (false, None) => h,
            (false, Some(s)) => sirka(pismo, self.mierka, s, TLACIDLO_REZ) + 2.0 * 16.0,
            (true, Some(s)) => sirka(pismo, self.mierka, s, TLACIDLO_REZ) + ik + 8.0 + 2.0 * 14.0,
        }
    }

    /// Rozmer prvku na riadok stĺpca šírky `w`.
    fn rozmer(&self, pismo: &Pismo, p: &Prvok, w: f32) -> (f32, f32) {
        match p {
            Prvok::Tlacidlo { .. }
            | Prvok::Stitok { .. }
            | Prvok::Odkaz { .. }
            | Prvok::Hviezda { .. }
            | Prvok::Slovo { .. }
            | Prvok::Popis(_)
            | Prvok::Pridat { .. }
            | Prvok::Okruhle { .. }
            | Prvok::TichyText { .. } => self.rozmer_v_riadku(pismo, p),
            Prvok::Posuvnik { .. } => (w, VYSKA_POSUVNIKA),
            Prvok::Prepinac { .. } => (w, RIADOK_PREPINACA),
            Prvok::Pole { .. } => (w, POLE),
            Prvok::Nadpis(_) => (w, NADPIS.velkost + 12.0 - MEDZERA),
        }
    }

    fn rozmer_v_riadku(&self, pismo: &Pismo, p: &Prvok) -> (f32, f32) {
        match p {
            Prvok::Tlacidlo { ikona, text, male, .. } => {
                let h = if *male { TLACIDLO_MALE } else { TLACIDLO };
                (self.sirka_tlacidla(pismo, ikona.is_some(), text.as_deref(), h), h)
            }
            Prvok::Stitok { text, vzorka, .. } => {
                let v = if vzorka.is_some() { VZORKA + 6.0 } else { 0.0 };
                (sirka(pismo, self.mierka, text, TEXT) + 24.0 + v, STITOK)
            }
            Prvok::Odkaz { text, .. } => (sirka(pismo, self.mierka, text, TEXT) + 6.0, VYSKA_ODKAZU),
            Prvok::Hviezda { .. } => (HVIEZDA, HVIEZDA),
            // slovo, 12 bodov okraj, × v časti 24 bodov a 6 bodov vzduchu
            Prvok::Slovo { text, .. } => (sirka(pismo, self.mierka, text, TEXT) + 18.0 + ODOBRAT, STITOK),
            Prvok::Popis(text) => (sirka(pismo, self.mierka, text, TEXT) + 8.0, STITOK),
            Prvok::Pridat { text, .. } => (sirka(pismo, self.mierka, text, TEXT) + 24.0, STITOK),
            Prvok::Okruhle { .. } => (TLACIDLO_MALE, TLACIDLO_MALE),
            Prvok::TichyText { text, .. } => (sirka(pismo, self.mierka, text, TEXT) + 16.0, TLACIDLO_MALE),
            _ => self.rozmer(pismo, p, SIRKA_V_RIADKU),
        }
    }

    // ── hodnoty od ateliéru ─────────────────────────────────────────────────────────────────────────────────

    fn index(&self, id: I) -> Option<usize> {
        self.prvky.iter().position(|z| z.id == id)
    }

    /// Obdĺžnik prvku.
    pub fn obdlznik(&self, id: I) -> Option<Obdlznik> {
        self.index(id).map(|i| self.prvky[i].r)
    }

    /// Prvok (aj s hodnotou, ako ju vidí človek).
    pub fn prvok(&self, id: I) -> Option<&Prvok> {
        self.index(id).map(|i| &self.prvky[i].prvok)
    }

    /// Hodnota posuvníka.
    pub fn hodnota(&self, id: I) -> Option<f32> {
        match self.prvok(id)? {
            Prvok::Posuvnik { hodnota, .. } => Some(*hodnota),
            _ => None,
        }
    }

    /// Nastaví hodnotu posuvníka (orezanú na rozsah); prekreslí sa len pri zmene.
    pub fn nastav_hodnotu(&mut self, id: I, v: f32) {
        let Some(i) = self.index(id) else { return };
        if let Prvok::Posuvnik { hodnota, min, max, .. } = &mut self.prvky[i].prvok {
            let v = v.clamp(*min, *max);
            if *hodnota != v {
                *hodnota = v;
                self.zmena(i);
            }
        }
    }

    /// Zapne či vypne prepínač, štítok alebo nástroj (vybrané tlačidlo).
    pub fn nastav_zapnute(&mut self, id: I, z: bool) {
        let Some(i) = self.index(id) else { return };
        let stare = match &mut self.prvky[i].prvok {
            Prvok::Prepinac { zapnute: v, .. }
            | Prvok::Stitok { vybrany: v, .. }
            | Prvok::Tlacidlo { vybrane: v, .. } => std::mem::replace(v, z),
            _ => return,
        };
        if stare != z {
            self.zmena(i);
        }
    }

    /// Text poľa – počas písania do poľa sa nemení (človek má prednosť).
    pub fn nastav_text(&mut self, id: I, t: &str) {
        let Some(i) = self.index(id) else { return };
        if self.uprava.is_some() && self.zamerany == Some(i) {
            return;
        }
        if let Prvok::Pole { text, .. } = &mut self.prvky[i].prvok
            && text != t
        {
            *text = t.to_string();
            self.zmena(i);
        }
    }

    /// Vypne (sivý, nereaguje) alebo zapne prvok. Vypnutý prvok stratí zameranie aj stlačenie.
    pub fn vypni(&mut self, id: I, vypnuty: bool) {
        let Some(i) = self.index(id) else { return };
        if self.prvky[i].vypnuty == vypnuty {
            return;
        }
        if vypnuty {
            if self.zamerany == Some(i) {
                (self.zamerany, self.uprava) = (None, None);
            }
            if self.stlaceny == Some(i) {
                (self.stlaceny, self.tahanie) = (None, false);
            }
            if self.pod_mysou == Some(i) {
                self.zmena_bubliny();
                self.pod_mysou = None;
            }
        }
        self.prvky[i].vypnuty = vypnuty;
        self.zmena(i);
    }

    /// Stav podľa označení prvkov (ateliér, ktorý plochu skladá pri každom vstupe znova, si ho uloží).
    pub fn stav(&self) -> StavPlochy<I> {
        let id = |i: Option<usize>| i.map(|i| self.prvky[i].id);
        let uprava = match (&self.uprava, self.zamerany.map(|i| &self.prvky[i].prvok)) {
            (Some(p), Some(Prvok::Pole { text, .. })) => Some((p.clone(), text.clone())),
            _ => None,
        };
        StavPlochy {
            pod_mysou: id(self.pod_mysou),
            stlaceny: id(self.stlaceny),
            zamerany: id(self.zamerany),
            zameranie_viditelne: self.zameranie_viditelne,
            tahanie: self.tahanie,
            uprava,
            na_odobrati: self.na_odobrati,
        }
    }

    /// Vráti stav uložený z [`Plocha::stav`] do plochy zloženej znova (prvok, ktorý už nie je alebo je vypnutý,
    /// stav stratí). Oblasti zmien sa nemenia – ateliér kreslí celú plochu.
    pub fn obnov_stav(&mut self, s: StavPlochy<I>) {
        let ix = |id: Option<I>| id.and_then(|id| self.index(id)).filter(|&i| self.da_sa_zamerat(i));
        (self.pod_mysou, self.stlaceny, self.zamerany) = (ix(s.pod_mysou), ix(s.stlaceny), ix(s.zamerany));
        self.zameranie_viditelne = s.zameranie_viditelne;
        self.tahanie = s.tahanie && self.stlaceny.is_some();
        self.na_odobrati = s.na_odobrati && self.pod_mysou.is_some();
        self.uprava = None;
        if let (Some((povodny, pisany)), Some(i)) = (s.uprava, self.zamerany)
            && let Prvok::Pole { text, .. } = &mut self.prvky[i].prvok
        {
            *text = pisany;
            self.uprava = Some(povodny);
        }
    }

    /// Text hodnoty posuvníka od ateliéru (poloha posuvníka je vlastná veličina ateliéru).
    pub fn nastav_text_hodnoty(&mut self, id: I, t: &str) {
        let Some(i) = self.index(id) else { return };
        if let Prvok::Posuvnik { text, .. } = &mut self.prvky[i].prvok
            && text.as_deref() != Some(t)
        {
            *text = Some(t.to_string());
            self.zmena(i);
        }
    }

    /// Zameraný prvok.
    pub fn zamerany(&self) -> Option<I> {
        self.zamerany.map(|i| self.prvky[i].id)
    }

    /// Zameria prvok (s rámikom – ako po klávesnici); pri `None` zameranie zruší.
    pub fn zamer(&mut self, id: Option<I>) {
        let novy = id.and_then(|id| self.index(id)).filter(|&i| self.da_sa_zamerat(i));
        self.zmen_zameranie(novy, true);
    }

    /// Zameria prvý (`dopredu`) alebo posledný prvok – keď sem zameranie prišlo z inej časti okna.
    pub fn zamer_kraj(&mut self, dopredu: bool) {
        let mut k = (0..self.prvky.len()).filter(|&i| self.da_sa_zamerat(i));
        let novy = if dopredu { k.next() } else { k.next_back() };
        self.zmen_zameranie(novy, true);
    }

    fn da_sa_zamerat(&self, i: usize) -> bool {
        self.prvky[i].prvok.interaktivny() && !self.prvky[i].vypnuty
    }

    /// Oblasti, ktoré treba prekresliť ([`Plocha::kresli_oblast`]), od posledného volania; prázdne = nič sa
    /// nezmenilo (chladný systém – okno nekreslí).
    pub fn zmeny(&mut self) -> Vec<Obdlznik> {
        let mut v: Vec<Obdlznik> = Vec::new();
        for o in self.zmeny.drain(..) {
            if let Some(o) = o.prienik(&self.hranice)
                && !v.iter().any(|u| u.prienik(&o) == Some(o))
            {
                v.retain(|u| o.prienik(u) != Some(*u));
                v.push(o);
            }
        }
        v
    }

    fn zmena(&mut self, i: usize) {
        let o = self.oblast(i);
        self.zmeny.push(o);
    }

    /// Zmena prvku; pri hviezdičke v skupine celej skupiny (náhľad hodnotenia pod myšou).
    fn zmena_so_skupinou(&mut self, i: usize) {
        match (&self.prvky[i].prvok, self.prvky[i].skupina) {
            (Prvok::Hviezda { .. }, Some(s)) => {
                for j in 0..self.prvky.len() {
                    if self.prvky[j].skupina == Some(s) {
                        self.zmena(j);
                    }
                }
            }
            _ => self.zmena(i),
        }
    }

    /// Bod (x, y) je nad × štítka s odobratím `i`.
    fn nad_odobratim(&self, i: Option<usize>, x: f32) -> bool {
        i.is_some_and(|i| {
            let z = &self.prvky[i];
            matches!(z.prvok, Prvok::Slovo { .. }) && x >= z.r.x + z.r.w - ODOBRAT
        })
    }

    fn zmena_bubliny(&mut self) {
        if let Some((o, ..)) = self.bublina() {
            self.zmeny.push(o);
        }
    }

    /// Kde sa prvok kreslí (s rámikom zamerania, úchopom a vyhladením).
    fn oblast(&self, i: usize) -> Obdlznik {
        let z = &self.prvky[i];
        z.r.rozsireny(if matches!(z.prvok, Prvok::Posuvnik { .. }) { PRESAH_POSUVNIKA } else { PRESAH })
    }

    /// Plocha prvku na myš – pri posuvníku aj pol úchopu za koncami stopy.
    fn plocha_mysi(&self, i: usize) -> Obdlznik {
        let z = &self.prvky[i];
        match z.prvok {
            Prvok::Posuvnik { .. } => Obdlznik::novy(z.r.x - UCHOP / 2.0, z.r.y, z.r.w + UCHOP, z.r.h),
            _ => z.r,
        }
    }

    fn index_na(&self, x: f32, y: f32) -> Option<usize> {
        if !self.hranice.obsahuje(x, y) {
            return None;
        }
        (0..self.prvky.len()).rev().find(|&i| self.da_sa_zamerat(i) && self.plocha_mysi(i).obsahuje(x, y))
    }

    /// Kurzor myši v bode (x, y).
    pub fn kurzor(&self, x: f32, y: f32) -> Kurzor {
        if self.tahanie {
            return Kurzor::Vodorovne;
        }
        match self.index_na(x, y).map(|i| &self.prvky[i].prvok) {
            Some(Prvok::Pole { .. }) => Kurzor::Text,
            _ => Kurzor::Sipka,
        }
    }

    // ── vstup ───────────────────────────────────────────────────────────────────────────────────────────────

    /// Spracuje vstup od okna.
    pub fn spracuj(&mut self, v: Vstup) -> Odozva<I> {
        let mut akcie = Vec::new();
        let spracovane = match v {
            Vstup::Pohyb { x, y } => self.pohyb(x, y, &mut akcie),
            Vstup::Stlac { x, y, tlacidlo: TlacidloMysi::Lave } => self.stlac(x, y, &mut akcie),
            Vstup::Pusti { x, y, tlacidlo: TlacidloMysi::Lave } => self.pusti(x, y, &mut akcie),
            Vstup::Stlac { x, y, .. } | Vstup::Pusti { x, y, .. } => self.index_na(x, y).is_some(),
            Vstup::Opustila => {
                if !self.tahanie {
                    self.nastav_pod_mysou(None, false);
                }
                false
            }
            Vstup::Klaves { klaves, mod_ } => self.klaves(klaves, mod_.shift, &mut akcie),
            Vstup::Znak(c) => self.znak(c),
        };
        Odozva { akcie, spracovane }
    }

    fn nastav_pod_mysou(&mut self, novy: Option<usize>, na_odobrati: bool) {
        let na_odobrati = na_odobrati && novy.is_some();
        if novy == self.pod_mysou && na_odobrati == self.na_odobrati {
            return;
        }
        self.zmena_bubliny();
        if let Some(i) = self.pod_mysou {
            self.zmena_so_skupinou(i);
        }
        (self.pod_mysou, self.na_odobrati) = (novy, na_odobrati);
        if let Some(i) = novy {
            self.zmena_so_skupinou(i);
        }
        self.zmena_bubliny();
    }

    fn zmen_zameranie(&mut self, novy: Option<usize>, viditelne: bool) {
        if novy == self.zamerany && viditelne == self.zameranie_viditelne {
            return;
        }
        if let Some(i) = self.zamerany {
            self.zmena(i);
        }
        (self.zamerany, self.zameranie_viditelne) = (novy, viditelne);
        if let Some(i) = novy {
            self.zmena(i);
        }
    }

    /// Hodnota posuvníka `i` z polohy myši.
    fn hodnota_z_x(&self, i: usize, x: f32) -> f32 {
        let z = &self.prvky[i];
        match z.prvok {
            Prvok::Posuvnik { min, max, .. } => {
                let t = ((x - z.r.x) / z.r.w.max(1.0)).clamp(0.0, 1.0);
                min + t * (max - min)
            }
            _ => 0.0,
        }
    }

    /// Nastaví hodnotu posuvníka `i`; vráti akciu, ak sa zmenila (alebo vždy pri `koniec`).
    fn posuvnik_na(&mut self, i: usize, v: f32, koniec: bool) -> Option<Akcia<I>> {
        let id = self.prvky[i].id;
        let Prvok::Posuvnik { hodnota, min, max, .. } = &mut self.prvky[i].prvok else { return None };
        let v = v.clamp(*min, *max);
        let zmenene = *hodnota != v;
        *hodnota = v;
        if zmenene {
            self.zmena(i);
        }
        (zmenene || koniec).then_some(Akcia::Hodnota { id, hodnota: v, koniec })
    }

    fn pohyb(&mut self, x: f32, y: f32, akcie: &mut Vec<Akcia<I>>) -> bool {
        if self.tahanie
            && let Some(i) = self.stlaceny
        {
            let v = self.hodnota_z_x(i, x);
            akcie.extend(self.posuvnik_na(i, v, false));
            return true;
        }
        let novy = self.index_na(x, y);
        self.nastav_pod_mysou(novy, self.nad_odobratim(novy, x));
        self.hranice.obsahuje(x, y) || self.stlaceny.is_some()
    }

    fn stlac(&mut self, x: f32, y: f32, akcie: &mut Vec<Akcia<I>>) -> bool {
        // pustenie predošlého stlačenia neprišlo (okno ho nevie poslať): ťahanie sa tu dokončí
        if let Some(j) = self.stlaceny.take() {
            self.zmena(j);
            if std::mem::take(&mut self.tahanie)
                && let Prvok::Posuvnik { hodnota, .. } = self.prvky[j].prvok
            {
                akcie.extend(self.posuvnik_na(j, hodnota, true));
            }
        }
        let i = self.index_na(x, y);
        if self.uprava.is_some() && self.zamerany != i {
            akcie.extend(self.potvrd_pole());
        }
        let Some(i) = i else {
            self.zmen_zameranie(None, false);
            return self.hranice.obsahuje(x, y);
        };
        let na_odobrati = self.nad_odobratim(Some(i), x);
        self.nastav_pod_mysou(Some(i), na_odobrati);
        // bublina sa počas stlačenia skryje – jej miesto sa prekreslí
        self.zmena_bubliny();
        self.stlaceny = Some(i);
        self.zmen_zameranie(Some(i), false);
        self.zmena(i);
        match &self.prvky[i].prvok {
            Prvok::Posuvnik { .. } => {
                self.tahanie = true;
                let v = self.hodnota_z_x(i, x);
                akcie.extend(self.posuvnik_na(i, v, false));
            }
            Prvok::Pole { text, .. } => {
                if self.uprava.is_none() {
                    self.uprava = Some(text.clone());
                    akcie.push(Akcia::ZacatePisanie(self.prvky[i].id));
                }
            }
            // slovo sa kliknutím neodoberie – len na ×
            Prvok::Slovo { .. } if !na_odobrati => {}
            _ if self.klik_pri_stlaceni => akcie.extend(self.aktivuj(i)),
            _ => {}
        }
        true
    }

    fn pusti(&mut self, x: f32, y: f32, akcie: &mut Vec<Akcia<I>>) -> bool {
        let Some(i) = self.stlaceny.take() else { return self.hranice.obsahuje(x, y) };
        self.zmena(i);
        if std::mem::take(&mut self.tahanie) {
            let v = match self.prvky[i].prvok {
                Prvok::Posuvnik { hodnota, .. } => hodnota,
                _ => 0.0,
            };
            akcie.extend(self.posuvnik_na(i, v, true));
        } else if !self.klik_pri_stlaceni
            && self.index_na(x, y) == Some(i)
            && (!matches!(self.prvky[i].prvok, Prvok::Slovo { .. }) || self.nad_odobratim(Some(i), x))
        {
            akcie.extend(self.aktivuj(i));
        }
        let novy = self.index_na(x, y);
        self.nastav_pod_mysou(novy, self.nad_odobratim(novy, x));
        // po pustení sa bublina prvku pod myšou ukáže znova
        self.zmena_bubliny();
        true
    }

    /// Kliknutie alebo Enter / medzera na prvku.
    fn aktivuj(&mut self, i: usize) -> Option<Akcia<I>> {
        let id = self.prvky[i].id;
        let a = match &mut self.prvky[i].prvok {
            Prvok::Tlacidlo { .. }
            | Prvok::Odkaz { .. }
            | Prvok::Slovo { .. }
            | Prvok::Pridat { .. }
            | Prvok::Okruhle { .. }
            | Prvok::TichyText { .. } => Akcia::Klik(id),
            Prvok::Prepinac { zapnute: v, .. } | Prvok::Stitok { vybrany: v, .. } => {
                *v = !*v;
                Akcia::Prepnute(id, *v)
            }
            &mut Prvok::Hviezda { n, hodnota, .. } => {
                // na nastavenom hodnotení ho zruší; hviezdičky skupiny dostanú nové hodnotenie
                let nova = if hodnota == n { 0 } else { n };
                let s = self.prvky[i].skupina;
                for j in 0..self.prvky.len() {
                    if (j == i || (s.is_some() && self.prvky[j].skupina == s))
                        && let Prvok::Hviezda { hodnota, .. } = &mut self.prvky[j].prvok
                    {
                        *hodnota = nova;
                        self.zmena(j);
                    }
                }
                Akcia::Hodnota { id, hodnota: nova as f32, koniec: true }
            }
            _ => return None,
        };
        self.zmena(i);
        Some(a)
    }

    /// Potvrdí upravované pole – vráti nový text (aj nezmenený: ateliér ho overí a prípadne vráti správny).
    fn potvrd_pole(&mut self) -> Option<Akcia<I>> {
        self.uprava.take()?;
        let i = self.zamerany?;
        self.zmena(i);
        match &self.prvky[i].prvok {
            Prvok::Pole { text, .. } => Some(Akcia::Text(self.prvky[i].id, text.clone())),
            _ => None,
        }
    }

    /// Posunie zameranie na ďalší (dopredu) alebo predošlý prvok; za krajom vráti [`Akcia::ZameranieVon`].
    fn posun_zamerania(&mut self, dopredu: bool) -> Option<Akcia<I>> {
        let n = self.prvky.len();
        // skupina volieb je jedna zastávka: jej ďalšie prvky sa preskočia
        let sk = self.zamerany.and_then(|z| self.prvky[z].skupina);
        let mimo = |i: usize| self.da_sa_zamerat(i) && (sk.is_none() || self.prvky[i].skupina != sk);
        let dalsi = match self.zamerany {
            None if dopredu => (0..n).find(|&i| self.da_sa_zamerat(i)),
            None => (0..n).rev().find(|&i| self.da_sa_zamerat(i)),
            Some(z) if dopredu => (z + 1..n).find(|&i| mimo(i)),
            Some(z) => (0..z).rev().find(|&i| mimo(i)),
        };
        // do skupiny sa vstúpi na jej vybraný prvok (inak na prvý)
        let dalsi = dalsi.map(|i| match self.prvky[i].skupina {
            Some(s) => {
                let clen = |j: usize| self.prvky[j].skupina == Some(s) && self.da_sa_zamerat(j);
                (0..n)
                    .find(|&j| clen(j) && self.vybrany(j))
                    .or_else(|| (0..n).find(|&j| clen(j)))
                    .unwrap_or(i)
            }
            None => i,
        });
        self.zmen_zameranie(dalsi, true);
        dalsi.is_none().then_some(Akcia::ZameranieVon { dopredu })
    }

    /// Prvok je vybraný (štítok, prepínač, zapnutý nástroj).
    fn vybrany(&self, i: usize) -> bool {
        matches!(
            self.prvky[i].prvok,
            Prvok::Stitok { vybrany: true, .. }
                | Prvok::Prepinac { zapnute: true, .. }
                | Prvok::Tlacidlo { vybrane: true, .. }
        ) || matches!(self.prvky[i].prvok, Prvok::Hviezda { n, hodnota, .. } if n == hodnota && hodnota != 0)
    }

    /// Vľavo / vpravo v skupine volieb: zameria a vyberie predošlý / ďalší prvok skupiny (na kraji nič).
    fn vyber_v_skupine(&mut self, i: usize, dopredu: bool, akcie: &mut Vec<Akcia<I>>) {
        let s = self.prvky[i].skupina;
        let clen = |j: usize| self.prvky[j].skupina == s && self.da_sa_zamerat(j);
        let dalsi = if dopredu {
            (i + 1..self.prvky.len()).find(|&j| clen(j))
        } else {
            (0..i).rev().find(|&j| clen(j))
        };
        if let Some(j) = dalsi {
            self.zmen_zameranie(Some(j), true);
            if !self.vybrany(j) {
                akcie.extend(self.aktivuj(j));
            }
        }
    }

    fn klaves(&mut self, k: Klaves, shift: bool, akcie: &mut Vec<Akcia<I>>) -> bool {
        // písanie do poľa
        if self.uprava.is_some()
            && let Some(i) = self.zamerany
        {
            match k {
                Klaves::Enter => akcie.extend(self.potvrd_pole()),
                Klaves::Tab => {
                    akcie.extend(self.potvrd_pole());
                    akcie.extend(self.posun_zamerania(!shift));
                }
                Klaves::Esc => {
                    if let (Some(povodny), Prvok::Pole { text, .. }) =
                        (self.uprava.take(), &mut self.prvky[i].prvok)
                    {
                        *text = povodny;
                    }
                    self.zmena(i);
                }
                Klaves::Backspace => {
                    if let Prvok::Pole { text, .. } = &mut self.prvky[i].prvok {
                        text.pop();
                    }
                    self.zmena(i);
                }
                _ => {}
            }
            return true;
        }
        if k == Klaves::Tab {
            akcie.extend(self.posun_zamerania(!shift));
            return true;
        }
        let Some(i) = self.zamerany else { return false };
        if !self.zameranie_viditelne {
            self.zmen_zameranie(Some(i), true);
        }
        let posuvnik = match self.prvky[i].prvok {
            Prvok::Posuvnik { hodnota, min, max, krok, .. } => Some((hodnota, min, max, krok)),
            _ => None,
        };
        match (k, posuvnik) {
            (Klaves::Vlavo | Klaves::Vpravo, Some((h, _, _, krok))) => {
                let d = if shift { 10.0 * krok } else { krok } * if k == Klaves::Vpravo { 1.0 } else { -1.0 };
                akcie.extend(self.posuvnik_na(i, h + d, true));
            }
            (Klaves::Home, Some((_, min, _, _))) => akcie.extend(self.posuvnik_na(i, min, true)),
            (Klaves::End, Some((_, _, max, _))) => akcie.extend(self.posuvnik_na(i, max, true)),
            (Klaves::Vlavo | Klaves::Vpravo, _) if self.prvky[i].skupina.is_some() => {
                self.vyber_v_skupine(i, k == Klaves::Vpravo, akcie);
            }
            (Klaves::Hore | Klaves::Vlavo, _) => akcie.extend(self.posun_zamerania(false)),
            (Klaves::Dole | Klaves::Vpravo, _) => akcie.extend(self.posun_zamerania(true)),
            (Klaves::Enter, _) if matches!(self.prvky[i].prvok, Prvok::Pole { .. }) => {
                if let Prvok::Pole { text, .. } = &self.prvky[i].prvok {
                    self.uprava = Some(text.clone());
                }
                akcie.push(Akcia::ZacatePisanie(self.prvky[i].id));
                self.zmena(i);
            }
            // štítok s odobratím: Backspace a Delete odoberú, Enter a medzera nič (slovo sa omylom neodoberie)
            (Klaves::Backspace | Klaves::Delete, _) if matches!(self.prvky[i].prvok, Prvok::Slovo { .. }) => {
                akcie.extend(self.aktivuj(i));
            }
            (Klaves::Enter | Klaves::Medzera, _) if !matches!(self.prvky[i].prvok, Prvok::Slovo { .. }) => {
                akcie.extend(self.aktivuj(i));
            }
            _ => return false,
        }
        true
    }

    fn znak(&mut self, c: char) -> bool {
        let (Some(i), Some(_)) = (self.zamerany, &self.uprava) else { return false };
        if let Prvok::Pole { text, len_cisla, najviac_znakov, .. } = &mut self.prvky[i].prvok {
            let dovolene =
                !c.is_control() && (!*len_cisla || c.is_ascii_digit() || "-\u{2212},.".contains(c));
            if dovolene && text.chars().count() < *najviac_znakov {
                text.push(if c == '-' && *len_cisla { '\u{2212}' } else { c });
                self.zmena(i);
            }
        }
        true
    }

    // ── kreslenie ───────────────────────────────────────────────────────────────────────────────────────────

    fn stav_prvku(&self, i: usize) -> Stav {
        let z = &self.prvky[i];
        let zamerany = self.zamerany == Some(i) && (self.zameranie_viditelne || self.uprava.is_some());
        if z.vypnuty {
            Stav::Vypnuty
        } else if zamerany && matches!(z.prvok, Prvok::Pole { .. }) {
            // pole stlačený stav nemá – pri písaní vždy rámik a kurzor
            Stav::Zamerany
        } else if self.stlaceny == Some(i) && (self.pod_mysou == Some(i) || self.tahanie) {
            Stav::Stlaceny
        } else if zamerany {
            Stav::Zamerany
        } else if self.pod_mysou == Some(i) {
            Stav::PodMysou
        } else {
            Stav::Bezny
        }
    }

    /// Bublina pod myšou: oblasť (s tieňom), stred, spodok, text, kláves. Vždy vnútri hraníc – nad tlačidlom, ak
    /// sa tam zmestí, inak pod ním.
    fn bublina(&self) -> Option<(Obdlznik, f32, f32, &str, Option<&str>)> {
        let i = self.pod_mysou?;
        if self.stlaceny.is_some() || self.prvky[i].vypnuty {
            return None;
        }
        let z = &self.prvky[i];
        let (tip, klaves, w, r) = match &z.prvok {
            // nad × štítka s odobratím jeho bublina
            Prvok::Slovo { tip_odobrat, .. } if self.na_odobrati => {
                let r = Obdlznik::novy(z.r.x + z.r.w - ODOBRAT, z.r.y, ODOBRAT, z.r.h);
                (tip_odobrat.as_deref()?, None, z.sirka_bubliny_odobrat, r)
            }
            p => {
                let (tip, klaves) = p.tip()?;
                (tip, klaves, z.sirka_bubliny, z.r)
            }
        };
        let h = &self.hranice;
        let mut spodok = r.y - 6.0;
        if let Some(odstup) = self.bublina_pod {
            spodok = r.y + r.h + odstup + VYSKA_BUBLINY;
        } else if spodok - VYSKA_BUBLINY - PRESAH_BUBLINY < h.y {
            spodok = r.y + r.h + 6.0 + VYSKA_BUBLINY;
        }
        let (lavo, pravo) = (h.x + w / 2.0 + PRESAH_BUBLINY, h.x + h.w - w / 2.0 - PRESAH_BUBLINY);
        let cx = (r.x + r.w / 2.0).min(pravo).max(lavo);
        let o =
            Obdlznik::novy(cx - w / 2.0, spodok - VYSKA_BUBLINY, w, VYSKA_BUBLINY).rozsireny(PRESAH_BUBLINY);
        Some((o, cx, spodok, tip, klaves))
    }

    /// Nakreslí celú plochu (v jej hraniciach).
    pub fn kresli(&self, k: &mut Kreslic, t: &Tema) {
        self.kresli_oblast(k, t, self.hranice);
    }

    /// Nakreslí len oblasť `o` (body) – každý bod vnútri rovnako ako [`Plocha::kresli`], body mimo ostanú.
    pub fn kresli_oblast(&self, k: &mut Kreslic, t: &Tema, o: Obdlznik) {
        debug_assert!((k.mierka - self.mierka).abs() < 1e-6, "mierka plochy a kresliča sa líši");
        let Some(o) = o.prienik(&self.hranice) else { return };
        k.nastav_orez(Some(o.v_bodoch(k.mierka, k.p.sirka, k.p.vyska)));
        let h = self.hranice;
        match self.pozadie {
            Pozadie::Ziadne => {}
            Pozadie::Plocha => k.obdlznik(h.x, h.y, h.w, h.h, 0.0, t.plocha),
            Pozadie::PlochaVyssia => k.obdlznik(h.x, h.y, h.w, h.h, 0.0, t.plocha_vyssia),
        }
        for i in 0..self.prvky.len() {
            if self.oblast(i).prienik(&o).is_some() {
                self.kresli_prvok(k, t, i);
            }
        }
        if let Some((b, cx, spodok, tip, klaves)) = self.bublina()
            && b.prienik(&o).is_some()
        {
            prvky::bublina(k, t, cx, spodok, tip, klaves);
        }
        k.nastav_orez(None);
    }

    fn kresli_prvok(&self, k: &mut Kreslic, t: &Tema, i: usize) {
        let (z, stav) = (&self.prvky[i], self.stav_prvku(i));
        let (r, vyp) = (z.r, stav == Stav::Vypnuty);
        let farba_mena = if vyp { t.text_vypnuty } else { t.text };
        match &z.prvok {
            Prvok::Tlacidlo { druh, ikona, text, vybrane, .. } => {
                prvky::tlacidlo(k, t, *druh, stav, *vybrane, r.x, r.y, r.h, *ikona, text.as_deref());
                if self.vyssia_vrstva && *druh == Druh::Druhe && !t.vysoky_kontrast {
                    k.ram_dnu(r.x, r.y, r.w, r.h, R_MALE, 1.0, t.okraj_silny);
                }
            }
            Prvok::Posuvnik {
                meno,
                hodnota,
                min,
                max,
                od_stredu,
                desatinne,
                jednotka,
                text: vlastny,
                ..
            } => {
                let rozsah = (max - min).max(f32::EPSILON);
                let poloha = if *od_stredu {
                    (hodnota - (min + max) / 2.0) / (rozsah / 2.0)
                } else {
                    (hodnota - min) / rozsah
                };
                let text =
                    vlastny.clone().unwrap_or_else(|| Prvok::text_hodnoty(*hodnota, *desatinne, jednotka));
                prvky::posuvnik(k, t, stav, r.x, r.y, r.w, meno, &text, poloha, *od_stredu);
            }
            Prvok::Prepinac { meno, zapnute } => {
                k.text(meno, r.x, zakladna_v_strede(r.y, r.h, TEXT), TEXT, farba_mena);
                prvky::prepinac(k, t, stav, r.x + r.w - 40.0, r.y + (r.h - 24.0) / 2.0, *zapnute);
            }
            Prvok::Pole { meno, text, jednotka, .. } => {
                let pw = if meno.is_empty() { r.w } else { (r.w * 0.5).max(96.0).min(r.w) };
                if !meno.is_empty() {
                    k.text(meno, r.x, zakladna_v_strede(r.y, r.h, TEXT), TEXT, farba_mena);
                }
                // dlhý text (kľúčové slovo) sa skráti, aby nevyšiel z poľa
                let text = k.pismo.skrat(text, pw - 30.0, TEXT.velkost, TEXT.hrubka);
                prvky::pole(k, t, stav, r.x + r.w - pw, r.y, pw, &text, jednotka);
            }
            Prvok::Okruhle { ikona, .. } => {
                let vypln = match stav {
                    Stav::PodMysou => Some(t.prvok_pod_mysou),
                    Stav::Stlaceny => Some(t.prvok_stlaceny),
                    _ => None,
                };
                if let Some(f) = vypln {
                    k.obdlznik(r.x, r.y, r.w, r.h, r.h.min(r.w) / 2.0, f);
                }
                let f = if vyp { t.text_vypnuty } else { t.text };
                k.ikona(*ikona, r.x + (r.w - 20.0) / 2.0, r.y + (r.h - 20.0) / 2.0, 20.0, f);
                if stav == Stav::Zamerany {
                    prvky::zameranie(k, t, r.x, r.y, r.w, r.h, r.h.min(r.w) / 2.0);
                }
            }
            Prvok::TichyText { text, .. } => {
                let f = match stav {
                    Stav::Vypnuty => t.text_vypnuty,
                    Stav::PodMysou | Stav::Stlaceny => t.text,
                    _ => t.text_druhy,
                };
                k.text_v_strede(text, r.x, r.w, zakladna_v_strede(r.y, r.h, TEXT), TEXT, f);
                if stav == Stav::Zamerany {
                    prvky::zameranie(k, t, r.x, r.y, r.w, r.h, r.h / 2.0);
                }
            }
            Prvok::Pridat { text, .. } => {
                let vypln = match stav {
                    Stav::PodMysou => Some(t.prvok_pod_mysou),
                    Stav::Stlaceny => Some(t.prvok_stlaceny),
                    _ => None,
                };
                if let Some(f) = vypln {
                    k.obdlznik(r.x, r.y, r.w, r.h, r.h / 2.0, f);
                }
                k.ram_dnu(r.x, r.y, r.w, r.h, r.h / 2.0, 1.0, if vyp { t.okraj } else { t.okraj_silny });
                let f = if vyp { t.text_vypnuty } else { t.text_druhy };
                k.text(text, r.x + 12.0, zakladna_v_strede(r.y, r.h, TEXT), TEXT, f);
                if stav == Stav::Zamerany {
                    prvky::zameranie(k, t, r.x, r.y, r.w, r.h, r.h / 2.0);
                }
            }
            Prvok::Stitok { text, vybrany, vzorka, .. } => {
                let (vypln, popredie) = match (*vybrany, stav) {
                    (_, Stav::Vypnuty) => (t.prvok, t.text_vypnuty),
                    (true, Stav::PodMysou) => (t.akcent_pod_mysou, t.akcent_text),
                    (true, Stav::Stlaceny) => (t.akcent_stlaceny, t.akcent_text),
                    (true, _) => (t.akcent, t.akcent_text),
                    // na vyššej vrstve o stupeň výraznejší, aby bol viditeľný aj v tmavých témach
                    (false, Stav::PodMysou | Stav::Stlaceny) if self.vyssia_vrstva => {
                        (t.prvok_stlaceny, t.text)
                    }
                    (false, _) if self.vyssia_vrstva => (t.prvok_pod_mysou, t.text),
                    (false, Stav::PodMysou) => (t.prvok_pod_mysou, t.text),
                    (false, Stav::Stlaceny) => (t.prvok_stlaceny, t.text),
                    (false, _) => (t.prvok, t.text),
                };
                k.obdlznik(r.x, r.y, r.w, r.h, r.h / 2.0, vypln);
                if t.vysoky_kontrast && !*vybrany {
                    k.ram_dnu(r.x, r.y, r.w, r.h, r.h / 2.0, 1.0, t.okraj_silny);
                }
                let mut vlavo = 12.0;
                if let Some((plocha, akcent)) = *vzorka {
                    // vzorka témy: plocha s akcentom v strede a okrajom (viditeľná na každej ploche)
                    let (cx, cy) = (r.x + 10.0 + VZORKA / 2.0, r.y + r.h / 2.0);
                    k.kruh(cx, cy, VZORKA / 2.0, t.okraj_silny);
                    k.kruh(cx, cy, VZORKA / 2.0 - 1.0, plocha);
                    k.kruh(cx, cy, 3.0, akcent);
                    vlavo += VZORKA + 6.0;
                }
                // 0,5 bodu na zaokrúhlenie – štítok v šírke z rozloženia sa skráti len v úzkom okne
                let text = k.pismo.skrat(text, r.w - vlavo - 12.0 + 0.5, TEXT.velkost, TEXT.hrubka);
                k.text(&text, r.x + vlavo, zakladna_v_strede(r.y, r.h, TEXT), TEXT, popredie);
                if stav == Stav::Zamerany {
                    prvky::zameranie(k, t, r.x, r.y, r.w, r.h, r.h / 2.0);
                }
            }
            Prvok::Nadpis(s) => {
                prvky::nadpis(k, t, s, r.x, r.y);
            }
            Prvok::Popis(s) => {
                k.text(s, r.x + 4.0, zakladna_v_strede(r.y, r.h, TEXT), TEXT, t.text_druhy);
            }
            &Prvok::Hviezda { n, hodnota, .. } => {
                // náhľad hodnotenia: hviezdička skupiny pod myšou
                let nahlad = self.pod_mysou.and_then(|j| {
                    let rovnaka = j == i || (z.skupina.is_some() && self.prvky[j].skupina == z.skupina);
                    match self.prvky[j].prvok {
                        Prvok::Hviezda { n: h, .. } if rovnaka => Some(h),
                        _ => None,
                    }
                });
                let h = nahlad.unwrap_or(hodnota);
                let plna = if n < 0 { h == -1 } else { h >= n };
                let (ik, f) = match (n < 0, plna, nahlad.is_some()) {
                    _ if vyp => {
                        (if n < 0 { Ikona::Odmietnut } else { Ikona::HviezdaPrazdna }, t.text_vypnuty)
                    }
                    (true, true, false) => (Ikona::Odmietnut, t.chyba),
                    (true, true, true) => (Ikona::Odmietnut, farba_nahladu(t, t.chyba)),
                    (true, false, _) => (Ikona::Odmietnut, t.okraj_silny),
                    (false, true, false) => (Ikona::Hviezda, t.hviezda),
                    (false, true, true) => (Ikona::Hviezda, farba_nahladu(t, t.hviezda)),
                    (false, false, _) => (Ikona::HviezdaPrazdna, t.okraj_silny),
                };
                k.ikona(ik, r.x + (r.w - 20.0) / 2.0, r.y + (r.h - 20.0) / 2.0, 20.0, f);
                if stav == Stav::Zamerany {
                    prvky::zameranie(k, t, r.x, r.y, r.w, r.h, 6.0);
                }
            }
            Prvok::Slovo { text, .. } => {
                let pod = self.pod_mysou == Some(i);
                let vypln = match (vyp, pod, self.stlaceny == Some(i) && self.na_odobrati) {
                    (true, ..) => t.prvok,
                    (_, true, true) => t.prvok_stlaceny,
                    (_, true, false) => t.prvok_pod_mysou,
                    _ => t.prvok,
                };
                k.obdlznik(r.x, r.y, r.w, r.h, r.h / 2.0, vypln);
                if t.vysoky_kontrast {
                    k.ram_dnu(r.x, r.y, r.w, r.h, r.h / 2.0, 1.0, t.okraj_silny);
                }
                let text = k.pismo.skrat(text, r.w - 18.0 - ODOBRAT, TEXT.velkost, TEXT.hrubka);
                k.text(&text, r.x + 12.0, zakladna_v_strede(r.y, r.h, TEXT), TEXT, farba_mena);
                let f = match (vyp, pod && self.na_odobrati) {
                    (true, _) => t.text_vypnuty,
                    (_, true) => t.chyba,
                    _ => t.text_druhy,
                };
                k.ikona(Ikona::Zavriet, r.x + r.w - ODOBRAT + 2.0, r.y + (r.h - 14.0) / 2.0, 14.0, f);
                if stav == Stav::Zamerany {
                    prvky::zameranie(k, t, r.x, r.y, r.w, r.h, r.h / 2.0);
                }
            }
            Prvok::Odkaz { text, .. } => {
                let f = match stav {
                    Stav::Vypnuty => t.text_vypnuty,
                    Stav::PodMysou | Stav::Stlaceny => t.akcent_pod_mysou,
                    _ => t.akcent_v_texte,
                };
                // základná čiara 6 bodov nad spodkom, podčiarknutie pod textom pod myšou
                let tw = k.sirka(text, TEXT);
                k.text(text, r.x + r.w - tw, r.y + r.h - 6.0, TEXT, f);
                if matches!(stav, Stav::PodMysou | Stav::Stlaceny) {
                    k.obdlznik(r.x + r.w - tw, r.y + r.h - 3.0, tw, 1.0, 0.0, f);
                }
                if stav == Stav::Zamerany {
                    prvky::zameranie(k, t, r.x, r.y, r.w, r.h, 4.0);
                }
            }
        }
    }
}
