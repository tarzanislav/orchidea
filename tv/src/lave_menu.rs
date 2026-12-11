//! **Ľavé menu** našich aplikácií – IPTV, server médií, doplnky LÝRY (vlastník 6. 12. 14:08–14:09, A 7457931621):
//! jednotné vo všetkých častiach, „je to zvyk“. Vlastný moderný vzhľad ORCHIDEE (z cudzích aplikácií len princíp).
//!
//! - **Pás vľavo** cez celú výšku; položky v **skupinách** na sklenených podložkách (hĺbka ako Domov), medzi
//!   skupinami medzera. Skupina označená `dole` (Nastavenia) je pri dolnom okraji, na jej konci **prepínač**.
//! - **Prepínač: len ikony / ikony s názvami** (`PrikazMenu::Rozbalene` – hostiteľ voľbu uloží). Pri ikonách má
//!   zameraná položka vpravo **bublinu s menom**.
//! - **Aktívna** položka (otvorená časť): akcentová podložka, ikona a text v akcente. **Zameraná**: akcentová plocha
//!   a rámik ako ostatné prvky TV.
//! - Šípky hore a dole, OK = otvoriť, ▶ = do obsahu, Späť = hostiteľ; skok na písmeno, Page Up / Down, Home / End
//!   (`tv::zoznam`); myš: kurzor = zameranie, klik = otvoriť, koliesko = posun.
//!
//! Obsah obrazovky začína za [`LaveMenu::sirka`]. Šírka nezávisí od jazyka (najdlhší text zo všetkých jazykov).
//!
//! H116 (vlastník 8. 12. na 02): názvy **tučne** ([`StupnicaTv::menu`]); pás pri ľavom okraji bezpečnej plochy akcie
//! ([`StupnicaTv::akcia_x`], 3,5 % šírky plochy) – sklenená podložka leží na jej hranici, ikony a texty majú vnútorný okraj.
//!
//! H121 (vlastník 8. 12. 21:01 – Náhodný výber v S3): **podpoložka** ([`LaveMenu::s_podpolozkami`]) – nižší riadok
//! omnoho menším tučným písmom ([`LaveMenu::rez_podpolozky`]) pod položkou, text zarovnaný s jej textom; **akcia** –
//! položka, ktorá nie je časť obrazovky (OK ju vykoná, aktívna časť ostáva, náhľad po pokoji nie je). Keď sa
//! všetky položky so skupinami nezmestia do bezpečnej plochy ani pri najnižšom riadku (najväčšie písmo na malom TV),
//! texty menu sú menšie ([`LaveMenu::rez`]) – inak by sa skupiny prekrývali.
//!
//! **H170** (vlastník 9. 12. na 02, body 5 a 29): písmo menu podľa aplikácie ([`PismoMenu`], [`LaveMenu::s_pismom`])
//! – S3 o 1/3 menšie a bežným (nie tučným) ťahom, IPTV o 1/3 menšie a tučne; Doplnky ako doteraz (text tučne).
//! Menšie písmo = nižšie riadky, menšie ikony a užší pás – obsahu ostane viac plochy.
//!
//! **H206** (vlastník 10. 12. 19:34 – tematické zoznamy S3): položka s **vlastným názvom** ([`LaveMenu::s_vlastnymi_nazvami`]
//! – text z údajov, nie z katalógu; meno zoznamu vlastníka) a **tučná** položka ([`LaveMenu::s_tucnymi`]). Vlastné
//! názvy nemenia šírku pásu (dlhší sa skráti „…“ – obsah sa po načítaní zoznamov neposunie), bublina pri ikonách
//! ich ukáže celé.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::{Kluc, Mys};
use orchidea_pismo::{DOLE, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, Rez, StupnicaTv, TUCNE_MENU, TV_AKCIA_Y, tucny};
use orchidea_vzhlad::prvky_tv;

const H: f32 = 1080.0;

/// Položka menu: identifikátor časti (určuje aplikácia), ikona, kľúč textu, skupina a či patrí do dolnej skupiny.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolozkaMenu<T> {
    pub id: T,
    pub ikona: Ikona,
    pub kluc: &'static str,
    /// susedné položky s rovnakou skupinou ležia na jednej podložke
    pub skupina: u8,
    /// dolná skupina (Nastavenia) – pri dolnom okraji
    pub dole: bool,
}

/// **H170:** písmo textov menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PismoMenu {
    /// text stupnice tučne ([`StupnicaTv::menu`], H116) – Doplnky
    #[default]
    Tucne,
    /// o 1/3 menšie (kategória stupnice – TV text × 2/3, [`StupnicaTv::kategoria`]) a bežným ťahom – S3 (vlastník
    /// 9. 12., bod 5: „písmo o 1/3 menšie; tučné je príliš“)
    MensieBezne,
    /// o 1/3 menšie a tučne ako menu ([`TUCNE_MENU`]) – IPTV (bod 29: „o 1/3 menšie, Bold nechať“)
    MensieTucne,
}

/// Pokoj po poslednom pohybe v menu, po ktorom sa obsah prepne na zameranú časť sám (vlastník 7. 12.: menu bez OK,
/// 250–400 ms).
pub const POKOJ_MENU_MS: u32 = 300;

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UdalostMenu {
    Kluc(Kluc),
    Mys(Mys),
    /// hostiteľ: od posledného klávesu uplynulo [`LaveMenu::potrebny_pokoj`] bez ďalšieho klávesu
    Pokoj,
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazMenu<T> {
    /// otvoriť časť (položka je už aktívna)
    Otvor(T),
    /// zameranie do obsahu vpravo (▶)
    DoObsahu,
    /// prepínač: `true` = ikony s názvami, `false` = len ikony – hostiteľ voľbu uloží; obsah sa posunie
    Rozbalene(bool),
    /// Späť v menu
    Spat,
    /// náhľad časti po pokoji ([`UdalostMenu::Pokoj`]): obsah prepnúť na časť, **zameranie ostáva v menu**
    /// (do obsahu až ▶ alebo OK)
    Nahlad(T),
}

/// Odozva menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OdozvaMenu<T> {
    pub prikaz: Option<PrikazMenu<T>>,
    pub prekresli: Option<Obdlznik>,
}

/// H57: kľúč podložiek menu – stupnica, [`LaveMenu::kluc_podloziek`], šírka položky a podložky (bity `f32`).
pub type KlucPodkladuMenu = (StupnicaTv, (bool, bool, bool), u32, Vec<(u32, u32)>);

impl<T> Default for OdozvaMenu<T> {
    fn default() -> Self {
        OdozvaMenu { prikaz: None, prekresli: None }
    }
}

/// Ľavé menu aplikácie.
#[derive(Debug, Clone)]
pub struct LaveMenu<T> {
    stupnica: StupnicaTv,
    polozky: Vec<PolozkaMenu<T>>,
    aktivna: T,
    /// zameraná položka; `polozky.len()` = prepínač
    zamerana: usize,
    rozbalene: bool,
    v_menu: bool,
    /// šírka podložky s ikonami s názvami (najdlhší text zo všetkých jazykov)
    sirka_mien: f32,
    /// Najdlhší názov položky (všetky jazyky) bez stropu šírky – bublina s menom pri ikonách ho kreslí celý.
    najdlhsi_nazov: f32,
    /// H116: najdlhší text, ktorý sa kreslí v páse s názvami (položky a „Len ikony“ – „Zobraziť názvy“ len
    /// v bubline pri ikonách), všetky jazyky
    najdlhsi_s_nazvami: f32,
    /// obsahu by ostalo málo miesta (veľké písmo, malý TV): menu s názvami len pri zameraní – nad obsahom
    uzke: bool,
    /// náhľad po poslednom pohybe už bol (ďalší až po ďalšom pohybe)
    nahlad_bol: bool,
    /// H121: podpoložky (nižšie, menším písmom) a akcie (len OK, bez náhľadu, aktívna časť ostáva)
    podpolozky: Vec<T>,
    akcie: Vec<T>,
    /// H170: písmo textov menu
    pismo: PismoMenu,
    /// **H206:** vlastné názvy položiek (namiesto textu z katalógu) a tučné položky
    nazvy: Vec<(T, String)>,
    tucne: Vec<T>,
}

impl<T: Copy + Eq + std::fmt::Debug> LaveMenu<T> {
    /// Menu s položkami `polozky` (dolné na konci), aktívnou časťou `aktivna`; `rozbalene` = uložená voľba.
    pub fn nove(st: StupnicaTv, polozky: Vec<PolozkaMenu<T>>, aktivna: T, rozbalene: bool) -> LaveMenu<T> {
        let zamerana = polozky.iter().position(|p| p.id == aktivna).unwrap_or(0);
        let mut m = LaveMenu {
            stupnica: st,
            polozky,
            aktivna,
            zamerana,
            rozbalene,
            v_menu: false,
            sirka_mien: 0.0,
            najdlhsi_nazov: 0.0,
            najdlhsi_s_nazvami: 0.0,
            uzke: false,
            nahlad_bol: true,
            podpolozky: Vec::new(),
            akcie: Vec::new(),
            pismo: PismoMenu::Tucne,
            nazvy: Vec::new(),
            tucne: Vec::new(),
        };
        m.prepocitaj();
        m
    }

    /// Šírky z textov (všetky jazyky) – po zmene položiek či rezu.
    fn prepocitaj(&mut self) {
        self.najdlhsi_nazov = self.zmeraj_najdlhsi_nazov(&Self::texty_prepinaca(), true);
        self.najdlhsi_s_nazvami = self.zmeraj_najdlhsi_nazov(&["menu.zbalit"], false);
        self.sirka_mien = self.zmeraj_sirku_mien();
    }

    /// **H206:** vlastné názvy položiek (text z údajov – napr. nadpis tematického zoznamu); kľúč položky sa potom
    /// nepoužije. Šírku pásu nemenia (skrátia sa), bublina s menom pri ikonách ich ukáže celé.
    pub fn s_vlastnymi_nazvami(mut self, nazvy: Vec<(T, String)>) -> LaveMenu<T> {
        self.nazvy = nazvy;
        self.prepocitaj();
        self
    }

    /// **H206:** položky `tucne` sa kreslia tučne (nadpisy tematických zoznamov – vlastník 10. 12. 19:34).
    pub fn s_tucnymi(mut self, tucne: &[T]) -> LaveMenu<T> {
        self.tucne = tucne.to_vec();
        self.prepocitaj();
        self
    }

    fn je_tucna(&self, i: usize) -> bool {
        self.polozky.get(i).is_some_and(|p| self.tucne.contains(&p.id))
    }

    /// Vlastný názov položky `p` ([`Self::s_vlastnymi_nazvami`]).
    fn vlastny_nazov(&self, p: &PolozkaMenu<T>) -> Option<&str> {
        self.nazvy.iter().find(|(id, _)| *id == p.id).map(|(_, t)| t.as_str())
    }

    /// **H206:** rez textu položky `i` – tučná položka hrubším ťahom ([`TUCNE_MENU`], ak menu už nie je tučné).
    fn rez_polozky(&self, i: usize, rez: Rez) -> Rez {
        if self.je_tucna(i) && self.pismo == PismoMenu::MensieBezne {
            Rez { hrubka: rez.hrubka * TUCNE_MENU, ..rez }
        } else {
            rez
        }
    }

    /// **H121:** miesto na jeden riadok pri rozložení [`Self::polozka`] – bezpečná plocha bez okrajov podložiek,
    /// medzier medzi skupinami a medzier medzi riadkami hornej a dolnej časti (podpoložka sa ráta ako celý riadok).
    fn miesto_na_riadok(&self) -> f32 {
        let r = |b: f32| self.stupnica.rozmer(b);
        let skupin = self.pocet_skupin() as f32;
        let n = self.polozky.len() as f32 + 1.0;
        let pevne = 2.0 * r(10.0) + (skupin - 1.0) * (r(28.0) + 2.0 * r(10.0)) + (n - 2.0).max(0.0) * r(4.0);
        (H - 2.0 * TV_AKCIA_Y - pevne) / n
    }

    /// **H170:** písmo textov menu ([`PismoMenu`]) – šírka pásu a výška položiek sa prepočítajú.
    pub fn s_pismom(mut self, pismo: PismoMenu) -> LaveMenu<T> {
        self.pismo = pismo;
        self.prepocitaj();
        self
    }

    /// H170: písmo textov menu.
    pub fn pismo(&self) -> PismoMenu {
        self.pismo
    }

    /// H170: rez textov menu podľa [`PismoMenu`] (pred zmenšením pri málo miesta – [`Self::rez`]).
    fn zakladny_rez(&self) -> Rez {
        let st = &self.stupnica;
        match self.pismo {
            PismoMenu::Tucne => st.menu(),
            PismoMenu::MensieBezne => st.kategoria(),
            PismoMenu::MensieTucne => {
                let k = st.kategoria();
                Rez { hrubka: k.hrubka * TUCNE_MENU, ..k }
            }
        }
    }

    /// **H121:** rez textov menu – tučný text stupnice ([`StupnicaTv::menu`]; H170 podľa [`PismoMenu`]); keď by sa
    /// riadky ani najnižšie (text a malý okraj) nezmestili do bezpečnej plochy, menší (na celé 2 body, nie pod rok
    /// pod plagátom).
    pub fn rez(&self) -> Rez {
        let st = &self.stupnica;
        let z = self.zakladny_rez();
        let najviac = (self.miesto_na_riadok() - st.rozmer(6.0)) / (1.0 - 2.0 * DOLE);
        if z.velkost <= najviac {
            return z;
        }
        let v = ((najviac / 2.0).floor() * 2.0).max(st.rok_karty().velkost);
        Rez { velkost: v, hrubka: z.hrubka * v / z.velkost, ..z }
    }

    /// **H121:** rez podpoložky – kategória stupnice tučne (pri referencii 18 bodov oproti 28 položiek, „omnoho
    /// menším písmom“ – vlastník 8. 12.), najviac 3/4 textu položiek, nie menej ako rok pod plagátom.
    pub fn rez_podpolozky(&self) -> Rez {
        let st = &self.stupnica;
        // H170: S3 bežným ťahom ako položky
        let k = if self.pismo == PismoMenu::MensieBezne { st.kategoria() } else { tucny(st.kategoria()) };
        let strop = (self.rez().velkost * 0.75 / 2.0).floor() * 2.0;
        let v = k.velkost.min(strop).max(st.rok_karty().velkost);
        Rez { velkost: v, hrubka: k.hrubka * v / k.velkost, ..k }
    }

    /// **H121:** položky `podpolozky` sú podpoložky (nižší riadok, menšie písmo – pod predošlou položkou), položky
    /// `akcie` (aj podpoložky) sa len vykonajú (OK – [`PrikazMenu::Otvor`]): nie sú časť obrazovky, aktívna časť
    /// ostáva a náhľad po pokoji ich neotvorí.
    pub fn s_podpolozkami(mut self, podpolozky: &[T], akcie: &[T]) -> LaveMenu<T> {
        self.podpolozky = podpolozky.to_vec();
        self.akcie = akcie.to_vec();
        self.prepocitaj();
        self
    }

    fn je_podpolozka(&self, i: usize) -> bool {
        self.polozky.get(i).is_some_and(|p| self.podpolozky.contains(&p.id))
    }

    fn je_akcia(&self, i: usize) -> bool {
        self.polozky.get(i).is_some_and(|p| self.akcie.contains(&p.id))
    }

    /// Výška položky `i` (podpoložka nižšia – menšie písmo s okrajmi, najviac ako položka).
    fn vyska(&self, i: usize) -> f32 {
        let h = self.vyska_polozky();
        if !self.je_podpolozka(i) {
            return h;
        }
        let st = &self.stupnica;
        let p = self.rez_podpolozky().velkost * (1.0 - 2.0 * DOLE);
        // H170: pri menšom písme menu (S3, IPTV) je podpoložka blízko najmenšieho rezu – pri stlačených riadkoch
        // (najväčšie písmo) ostane o r(6) nižšia ako položka, text sa do nej zmestí
        (p + st.rozmer(14.0)).min(h - st.rozmer(6.0)).max(p.min(h))
    }

    /// Menu bez OK (vlastník 7. 12.): `Some(ms)`, keď má hostiteľ po `ms` bez ďalšieho klávesu poslať
    /// [`UdalostMenu::Pokoj`] – menu je zamerané, zameraná je iná časť ako aktívna a nie je v dolnej skupine
    /// (Nastavenia, Odhlásiť, Zdroje, Spravovať – tie len cez OK) ani prepínač; raz po každom pohybe. Obrazovka nemá
    /// časovač (chladný systém) – čaká hostiteľ.
    pub fn potrebny_pokoj(&self) -> Option<u32> {
        let p = self.polozky.get(self.zamerana)?;
        // H121: akcia (Náhodný výber, Filtre) len cez OK
        (self.v_menu && !self.nahlad_bol && !p.dole && p.id != self.aktivna && !self.je_akcia(self.zamerana))
            .then_some(POKOJ_MENU_MS)
    }

    fn texty_prepinaca() -> [&'static str; 2] {
        ["menu.rozbalit", "menu.zbalit"]
    }

    /// Najdlhší text položiek a textov prepínača `prepinac` (kľúče) zo všetkých jazykov v reze menu.
    /// H206: `s_vlastnymi` – aj vlastné názvy ([`Self::s_vlastnymi_nazvami`], tučné tučným rezom); šírka pásu ich nemeria.
    fn zmeraj_najdlhsi_nazov(&self, prepinac: &[&'static str], s_vlastnymi: bool) -> f32 {
        let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
        let katalog = Jazyk::VSETKY
            .iter()
            .flat_map(|&j| {
                self.polozky
                    .iter()
                    .filter(|p| self.vlastny_nazov(p).is_none())
                    .map(move |p| texty::text(j, p.kluc))
                    .chain(prepinac.iter().map(move |kl| texty::text(j, kl)))
            })
            .map(|t| k.sirka(t, self.rez()))
            .fold(0.0, f32::max);
        let vlastne = (0..self.polozky.len())
            .filter(|_| s_vlastnymi)
            .filter_map(|i| Some((i, self.vlastny_nazov(&self.polozky[i])?)))
            .map(|(i, t)| k.sirka(t, self.rez_polozky(i, self.rez())))
            .fold(0.0, f32::max);
        katalog.max(vlastne)
    }

    /// H116: vodorovné okraje položky s názvom – (pred ikonou, medzi ikonou a textom, za textom) a veľkosť ikony
    /// pri výške položky `h`. Šírka pásu aj kreslenie z nich vychádzajú rovnako – najdlhší text je celý vnútri
    /// (vlastník 8. 12.: „písmo vnútri, neprekrýva orámovanie“).
    fn okraje_s_nazvom(&self, h: f32) -> (f32, f32, f32, f32) {
        let r = |b: f32| self.stupnica.rozmer(b);
        (r(10.0), r(12.0), r(10.0), (h * 0.42).round())
    }

    fn zmeraj_sirku_mien(&self) -> f32 {
        let h = self.vyska_polozky();
        let (l, m, p, is) = self.okraje_s_nazvom(h);
        // užšie (vlastník 7. 12. 21:15 – Živá TV); H116 (8. 12.: „ľavé menu o 1/3 užšie, písmo nechať“): šírka len
        // z textov, ktoré pás s názvami naozaj kreslí, menšia ikona a rovnaké okraje ako pri kreslení
        (l + is + m + self.najdlhsi_s_nazvami.ceil() + p).min(1920.0 * 0.3)
    }

    /// Výška (a pri ikonách aj šírka) položky: text s okrajmi; pri malom TV a veľkom písme menšia, aby sa všetky
    /// položky so skupinami zmestili do bezpečnej plochy.
    fn vyska_polozky(&self) -> f32 {
        let r = |b: f32| self.stupnica.rozmer(b);
        let text = self.rez().velkost * (1.0 - 2.0 * DOLE);
        let n = self.polozky.len() as f32 + 1.0;
        let medzier =
            self.pocet_skupin() as f32 * r(28.0) + n * r(4.0) + 2.0 * r(10.0) * self.pocet_skupin() as f32;
        let miesto = H - 2.0 * TV_AKCIA_Y - medzier;
        (text + r(28.0)).min(miesto / n).max(text + r(6.0))
    }

    fn pocet_skupin(&self) -> usize {
        let mut n = 0;
        for (i, p) in self.polozky.iter().enumerate() {
            if i == 0 || p.skupina != self.polozky[i - 1].skupina || p.dole != self.polozky[i - 1].dole {
                n += 1;
            }
        }
        // prepínač patrí do dolnej skupiny; ak ju aplikácia nemá, má vlastnú
        n + usize::from(!self.polozky.iter().any(|p| p.dole))
    }

    /// Ľavý okraj obsahu obrazovky (za pásom menu). Pri `uzke` je pás vždy len s ikonami – názvy sa ukážu nad
    /// obsahom, len keď je menu zamerané.
    pub fn sirka(&self) -> f32 {
        let r = |b: f32| self.stupnica.rozmer(b);
        let w = if self.rozbalene && !self.uzke { self.sirka_mien } else { self.vyska_polozky() };
        self.x() + w + r(10.0) + r(20.0)
    }

    /// Ľavý okraj obsahu, keby menu bolo s názvami (hostiteľ podľa neho určí `nastav_uzke`).
    pub fn sirka_s_nazvami(&self) -> f32 {
        let r = |b: f32| self.stupnica.rozmer(b);
        self.x() + self.sirka_mien + r(10.0) + r(20.0)
    }

    /// H116: ľavý okraj položiek – podložka (o r(10) vľavo) na hranici bezpečnej plochy akcie.
    fn x(&self) -> f32 {
        self.stupnica.akcia_x() + self.stupnica.rozmer(10.0)
    }

    /// Málo miesta pre obsah: názvy len pri zameranom menu (nad obsahom), inak ikony.
    pub fn nastav_uzke(&mut self, uzke: bool) {
        self.uzke = uzke;
    }

    /// Menu s názvami je nad obsahom (málo miesta a zamerané) – obsah pod ním je stlmený.
    pub fn nad_obsahom(&self) -> bool {
        self.uzke && self.s_nazvami()
    }

    /// Bublina s menom zameranej položky (len ikony, zamerané menu) – leží nad obsahom vedľa.
    pub fn bublina(&self) -> bool {
        !self.s_nazvami() && self.v_menu
    }

    /// Kreslia sa názvy (s názvami a miesto je, alebo zamerané menu pri `uzke`).
    fn s_nazvami(&self) -> bool {
        self.rozbalene && (!self.uzke || self.v_menu)
    }

    fn sirka_polozky(&self) -> f32 {
        if self.s_nazvami() { self.sirka_mien } else { self.vyska_polozky() }
    }

    pub fn rozbalene(&self) -> bool {
        self.rozbalene
    }

    /// Zameranie je v menu.
    pub fn v_menu(&self) -> bool {
        self.v_menu
    }

    pub fn aktivna(&self) -> T {
        self.aktivna
    }

    /// Zameraná položka (`None` = prepínač).
    pub fn zamerana(&self) -> Option<T> {
        self.polozky.get(self.zamerana).map(|p| p.id)
    }

    /// **H206:** identifikátor položky `i` (`None` = prepínač).
    pub fn id(&self, i: usize) -> Option<T> {
        self.polozky.get(i).map(|p| p.id)
    }

    /// Počet položiek s prepínačom.
    pub fn pocet(&self) -> usize {
        self.polozky.len() + 1
    }

    /// Otvorená časť (napr. po prechode v obsahu) – zameranie v menu sa presunie na ňu.
    pub fn nastav_aktivnu(&mut self, id: T) -> Option<Obdlznik> {
        if self.aktivna == id {
            return None;
        }
        self.aktivna = id;
        if !self.v_menu
            && let Some(i) = self.polozky.iter().position(|p| p.id == id)
        {
            self.zamerana = i;
        }
        Some(self.oblast())
    }

    /// Zameranie do menu (`true`, napr. ◀ na ľavom okraji obsahu) alebo von (`false`).
    pub fn zameraj(&mut self, v_menu: bool) -> Option<Obdlznik> {
        if self.v_menu == v_menu {
            return None;
        }
        self.v_menu = v_menu;
        if v_menu && let Some(i) = self.polozky.iter().position(|p| p.id == self.aktivna) {
            self.zamerana = i;
        }
        Some(self.oblast())
    }

    /// Oblasť menu na obrazovke (pri ikonách aj s bublinou mena).
    pub fn oblast(&self) -> Obdlznik {
        if self.uzke && self.rozbalene {
            // menu nad obsahom stlmí celú obrazovku
            return Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, H);
        }
        if self.rozbalene {
            // s názvami bublina nie je – stačí menu s tieňom podložiek (žiadosť A 7. 12., H53)
            return Obdlznik::novy(0.0, 0.0, self.sirka() + 40.0, H);
        }
        // len ikony: aj bublina s menom zameranej položky vedľa menu – celý názov (sirka_mien má strop šírky, bublina
        // nie: pri najväčšom písme bola širšia ako oblasť a pás menu Doplnkov sa líšil od celého kreslenia)
        let r = |b: f32| self.stupnica.rozmer(b);
        let bublina = self.sirka() + self.najdlhsi_nazov + r(40.0) + 20.0;
        let sirka = self.sirka_s_nazvami().max(self.sirka() + self.sirka_mien + 80.0).max(bublina) + 40.0;
        Obdlznik::novy(0.0, 0.0, sirka, H)
    }

    /// Obdĺžnik položky `i` na obrazovke (prepínač = `polozky.len()`).
    pub fn polozka(&self, i: usize) -> Obdlznik {
        let r = |b: f32| self.stupnica.rozmer(b);
        let h = self.vyska_polozky();
        let w = self.sirka_polozky();
        let (medzera, skupina_medzera, okraj) = (r(4.0), r(28.0), r(10.0));
        let dolne_od = self.polozky.iter().position(|p| p.dole).unwrap_or(self.polozky.len());
        if i < dolne_od {
            // horné skupiny zhora (H121: podpoložka má vlastnú výšku)
            let mut y = TV_AKCIA_Y + okraj;
            for j in 0..i {
                y += self.vyska(j) + medzera;
                if self.polozky[j + 1].skupina != self.polozky[j].skupina {
                    y += skupina_medzera + 2.0 * okraj;
                }
            }
            Obdlznik::novy(self.x(), y, w, self.vyska(i))
        } else {
            // dolná skupina a prepínač zdola
            let mut y = H - TV_AKCIA_Y - okraj - h;
            for j in i..self.polozky.len() {
                y -= self.vyska(j) + medzera;
            }
            Obdlznik::novy(self.x(), y, w, self.vyska(i))
        }
    }

    /// Podložky skupín: (horný, dolný okraj) na obrazovke.
    fn podlozky(&self) -> Vec<(f32, f32)> {
        let okraj = self.stupnica.rozmer(10.0);
        let mut v: Vec<(f32, f32)> = Vec::new();
        let n = self.pocet();
        let mut od = 0;
        for i in 1..=n {
            let koniec = i == n || {
                let (a, b) = (self.polozky.get(i - 1), self.polozky.get(i));
                match (a, b) {
                    (Some(a), Some(b)) => a.skupina != b.skupina || a.dole != b.dole,
                    // prepínač: k dolnej skupine, inak samostatne
                    (Some(a), None) => !a.dole,
                    _ => false,
                }
            };
            if koniec {
                let (h, d) = (self.polozka(od), self.polozka(i - 1));
                v.push((h.y - okraj, d.y + d.h + okraj));
                od = i;
            }
        }
        v
    }

    /// Položka na súradniciach (myš).
    pub fn na_bode(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.pocet()).find(|&i| {
            let o = self.polozka(i);
            x >= o.x && x <= o.x + o.w && y >= o.y && y <= o.y + o.h
        })
    }

    fn text(&self, j: Jazyk, i: usize) -> &str {
        match self.polozky.get(i) {
            Some(p) => self.vlastny_nazov(p).unwrap_or_else(|| texty::text(j, p.kluc)),
            None => texty::text(j, if self.rozbalene { "menu.zbalit" } else { "menu.rozbalit" }),
        }
    }

    fn ikona(&self, i: usize) -> Ikona {
        match self.polozky.get(i) {
            Some(p) => p.ikona,
            None if self.rozbalene => Ikona::Zbalit,
            None => Ikona::Rozbalit,
        }
    }

    /// OK na položke `i`.
    fn stlac(&mut self, i: usize) -> OdozvaMenu<T> {
        match self.polozky.get(i) {
            Some(p) => {
                // H121: akcia aktívnu časť nemení
                let id = p.id;
                if !self.je_akcia(i) {
                    self.aktivna = id;
                }
                OdozvaMenu { prikaz: Some(PrikazMenu::Otvor(id)), prekresli: Some(self.oblast()) }
            }
            None => {
                // prepínač: menu zmení šírku – obsah sa posunie, prekreslí sa celá obrazovka
                self.rozbalene = !self.rozbalene;
                OdozvaMenu {
                    prikaz: Some(PrikazMenu::Rozbalene(self.rozbalene)),
                    prekresli: Some(Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, H)),
                }
            }
        }
    }

    /// Odozva na udalosť (menu musí byť zamerané – `zameraj(true)`; myš ho zameria sama).
    pub fn udalost(&mut self, u: UdalostMenu) -> OdozvaMenu<T> {
        let n = self.pocet();
        let pred = (self.zamerana, self.v_menu);
        match u {
            UdalostMenu::Pokoj => {
                if self.potrebny_pokoj().is_none() {
                    return OdozvaMenu::default();
                }
                self.nahlad_bol = true;
                let id = self.polozky[self.zamerana].id;
                self.aktivna = id;
                return OdozvaMenu { prikaz: Some(PrikazMenu::Nahlad(id)), prekresli: Some(self.oblast()) };
            }
            UdalostMenu::Kluc(k) => {
                if !self.v_menu {
                    return OdozvaMenu::default();
                }
                match k {
                    Kluc::Hore if self.zamerana > 0 => self.zamerana -= 1,
                    Kluc::Dole if self.zamerana + 1 < n => self.zamerana += 1,
                    Kluc::Ok => return self.stlac(self.zamerana),
                    Kluc::Vpravo => {
                        self.v_menu = false;
                        return OdozvaMenu {
                            prikaz: Some(PrikazMenu::DoObsahu),
                            prekresli: Some(self.oblast()),
                        };
                    }
                    Kluc::Spat => return OdozvaMenu { prikaz: Some(PrikazMenu::Spat), prekresli: None },
                    k if crate::zoznam::je_skok(k) => {
                        let mena: Vec<&str> = (0..n).map(|i| self.text(Jazyk::Sk, i)).collect();
                        match crate::zoznam::skok(mena, self.zamerana, k) {
                            Some(i) => self.zamerana = i,
                            None => return OdozvaMenu::default(),
                        }
                    }
                    k if crate::zoznam::je_presun(k) => match crate::zoznam::presun(k, self.zamerana, n, n) {
                        Some(i) => self.zamerana = i,
                        None => return OdozvaMenu::default(),
                    },
                    _ => return OdozvaMenu::default(),
                }
            }
            UdalostMenu::Mys(m) => match m {
                Mys::Pohyb { x, y } => match self.na_bode(x, y) {
                    Some(i) => {
                        self.zamerana = i;
                        self.v_menu = true;
                    }
                    None => return OdozvaMenu::default(),
                },
                Mys::Stlacenie { x, y } => match self.na_bode(x, y) {
                    Some(i) => {
                        self.zamerana = i;
                        self.v_menu = true;
                        return self.stlac(i);
                    }
                    None => return OdozvaMenu::default(),
                },
                Mys::Koliesko { riadky } if self.v_menu && riadky != 0 => {
                    let z = self.zamerana as i64 + riadky.signum() as i64;
                    if z < 0 || z >= n as i64 {
                        return OdozvaMenu::default();
                    }
                    self.zamerana = z as usize;
                }
                _ => return OdozvaMenu::default(),
            },
        }
        if (self.zamerana, self.v_menu) == pred {
            return OdozvaMenu::default();
        }
        // nový pohyb: po pokoji znova náhľad
        self.nahlad_bol = false;
        OdozvaMenu { prikaz: None, prekresli: Some(self.oblast()) }
    }

    /// Nakreslí menu na obrazovku `k` (obrazovka aplikácie, ktorú hostiteľ práve nakreslil; jej obsah začína za
    /// [`LaveMenu::sirka`]).
    pub fn kresli_na(&self, k: &mut Kreslic, v: &Vzhlad) {
        self.kresli_podlozky(k, v);
        self.kresli_polozky(k, v);
    }

    /// Kľúč statických podložiek – kým je rovnaký, hostiteľ môže podložky (aj s obsahom pod nimi) držať v pamäti
    /// a pri pohybe v menu kresliť len [`Self::kresli_polozky`] (žiadosť A 7. 12., H53). Mení sa s voľbou názvov,
    /// režimom málo miesta a pri ňom so zameraním menu.
    pub fn kluc_podloziek(&self) -> (bool, bool, bool) {
        (self.rozbalene, self.uzke, self.uzke && self.v_menu)
    }

    /// H57: úplný kľúč statických podložiek (aj ich poloha) – pre obrazovku, ktorá podložky drží v podklade
    /// pod obsahom ([`Self::nad_obsahom`] musí byť `false`).
    pub fn kluc_podkladu(&self) -> KlucPodkladuMenu {
        (
            self.stupnica,
            self.kluc_podloziek(),
            self.sirka_polozky().to_bits(),
            self.podlozky().into_iter().map(|(a, b)| (a.to_bits(), b.to_bits())).collect(),
        )
    }

    /// Statická časť menu: pri málo miesta podklad nad obsahom, sklenené podložky skupín s tieňom a lemom.
    pub fn kresli_podlozky(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let w = self.sirka_polozky();
        let x = self.x() - r(10.0);
        let pw = w + 2.0 * r(10.0);
        // málo miesta a zamerané menu s názvami: menu je nad obsahom – podklad cez celú výšku, obsah stlmený
        if self.uzke && self.s_nazvami() {
            let sw = self.sirka_s_nazvami() - r(16.0);
            k.obdlznik_a(
                sw,
                0.0,
                st.sirka_plochy - sw,
                H,
                0.0,
                0x000000,
                if t.tmava { 140.0 } else { 100.0 },
            );
            k.tien_mimo(-40.0, -40.0, sw + 40.0, H + 80.0, 40.0, 0.0, 36.0, if t.tmava { 120 } else { 60 });
            k.obdlznik(-40.0, -40.0, sw + 40.0, H + 80.0, 40.0, t.okolie);
            k.lem_svetla(
                -40.0,
                -40.0,
                sw + 40.0,
                H + 80.0,
                40.0,
                1.5,
                0xFFFFFF,
                if t.tmava { 50 } else { 140 },
            );
        }
        // podložky skupín: sklo s lemom svetla a jemným tieňom
        for (y0, y1) in self.podlozky() {
            k.tien(x, y0, pw, y1 - y0, R_VELKE + r(6.0), 18.0, t.tien.max(3));
            k.obdlznik(x, y0, pw, y1 - y0, R_VELKE + r(6.0), zmiesaj(t.okolie, t.plocha, 210));
            k.lem_svetla(x, y0, pw, y1 - y0, R_VELKE + r(6.0), 1.5, 0xFFFFFF, if t.tmava { 50 } else { 140 });
        }
    }

    /// Položky menu (aktívna, zameraná s rámikom, ikony a názvy) a bublina s menom – kreslí sa na podložky.
    pub fn kresli_polozky(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let zam = self.v_menu.then_some(self.zamerana);
        for i in 0..self.pocet() {
            let o = self.polozka(i);
            let aktivna = self.polozky.get(i).is_some_and(|p| p.id == self.aktivna);
            let zamerana = zam == Some(i);
            let rp = R_VELKE;
            if zamerana {
                k.obdlznik(o.x, o.y, o.w, o.h, rp, zmiesaj(t.plocha_vyssia, t.akcent, 70));
            } else if aktivna {
                k.obdlznik(o.x, o.y, o.w, o.h, rp, zmiesaj(t.plocha, t.akcent, 55));
            }
            let farba = if zamerana {
                t.text
            } else if aktivna {
                t.akcent_v_texte
            } else {
                t.text_druhy
            };
            if self.je_podpolozka(i) {
                // H121: podpoložka – menším písmom, text zarovnaný s textom položky (bez ikony); len ikony: malá
                // ikona v strede
                let rez = self.rez_podpolozky();
                if self.s_nazvami() {
                    let hp = self.vyska_polozky();
                    let (l, m, p, is) = self.okraje_s_nazvom(hp);
                    let tx = o.x + l + is + m;
                    let text = skrat(k, self.text(j, i), o.x + o.w - p - tx + 0.5, rez);
                    k.text(&text, tx, zakladna_v_strede(o.y, o.h, rez), rez, farba);
                } else {
                    let is = (o.h * 0.6).min(o.w * 0.4);
                    k.ikona(self.ikona(i), o.x + (o.w - is) / 2.0, o.y + (o.h - is) / 2.0, is, farba);
                }
            } else if self.s_nazvami() {
                // H116: okraje ako pri meraní šírky pásu – najdlhší text sa zmestí celý
                let (l, m, p, is) = self.okraje_s_nazvom(o.h);
                let ix = o.x + l;
                k.ikona(self.ikona(i), ix, o.y + (o.h - is) / 2.0, is, farba);
                let tx = ix + is + m;
                let rez = self.rez_polozky(i, self.rez());
                let text = skrat(k, self.text(j, i), o.x + o.w - p - tx + 0.5, rez);
                k.text(&text, tx, zakladna_v_strede(o.y, o.h, rez), rez, farba);
            } else {
                let is = o.h * 0.5;
                k.ikona(self.ikona(i), o.x + (o.w - is) / 2.0, o.y + (o.h - is) / 2.0, is, farba);
            }
            if zamerana {
                prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, rp);
            }
        }
        // bublina s menom zameranej položky (len ikony)
        if !self.s_nazvami()
            && let Some(i) = zam
        {
            let o = self.polozka(i);
            let txt = self.text(j, i);
            let rez = self.rez_polozky(i, self.rez());
            let bh = rez.velkost * (1.0 - 2.0 * DOLE) + r(20.0);
            let bw = k.sirka(txt, rez) + 2.0 * r(18.0);
            let bx = o.x + o.w + r(10.0) + r(18.0);
            let by = (o.y + (o.h - bh) / 2.0).clamp(TV_AKCIA_Y, H - TV_AKCIA_Y - bh);
            k.tien(bx, by, bw, bh, bh / 2.0, 16.0, t.tien.max(4));
            k.obdlznik(bx, by, bw, bh, bh / 2.0, t.plocha_vyssia);
            k.lem_svetla(bx, by, bw, bh, bh / 2.0, 1.5, 0xFFFFFF, if t.tmava { 60 } else { 150 });
            k.text(txt, bx + r(18.0), zakladna_v_strede(by, bh, rez), rez, t.text);
        }
    }
}
