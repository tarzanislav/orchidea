//! Knižnica a hľadanie servera S3 (`GET /items`): **Filmy**, **Seriály** a **Hľadať** (prepína ľavé menu – na
//! obrazovke len nadpis, postreh vlastníka 7. 12.), vpravo v hlavičke **„Filtre:“** so zvoleným zoradením
//! a filtrami (panel vpravo nad mriežkou) a **mriežka plagátov** 2 : 3.
//!
//! **H121 (vlastník 8. 12. 21:01, `s3-filtre-spec.md`):** hlavička „**Filtre:** Pridané – najnovšie“ (tučne
//! s dvojbodkou, pomlčka namiesto bodky); jeden zoznam zoradení a filtrov v poradí [`VOLBY`] (predvolené Pridané –
//! najnovšie); filtre len Žáner, Krajina pôvodu, Jazyk zvuku, Jazyk titulkov ([`Filter`] – HDR, Dolby Atmos,
//! rozlíšenie a rok preč, staré uložené hodnoty sa bez chyby vynechajú). **Náhodný výber** je v ľavom menu
//! (`navigacia.rs`); jeho filtre (rovnaké štyri) sú panel tejto obrazovky ([`KniznicaS3::otvor_filtre_nahodneho`]).
//! Krajinu pôvodu server filtrovať nevie – filtruje krabička (`lyra_s3::FilterPoloziek::krajina`); riadok sa ukáže,
//! len keď server krajiny posiela ([`UdalostKniznice::Krajiny`] alebo v načítaných tituloch). Ďalšie strany sa pýtajú cez kurzor servera, keď sa
//! zameranie blíži ku koncu načítaných; odpoveď na starú žiadosť (iná záložka, iné hľadanie) sa zahodí.
//!
//! **Hľadanie:** pole a klávesnica na obrazovke vľavo, výsledky vpravo; znaky aj z USB klávesnice a ovládača ako
//! v SMS (`Kluc::Znak`, prevod robí KLÍČ). Žiadosť sa pripraví po každej zmene textu – hostiteľ ju pošle, keď sa
//! písanie na chvíľu zastaví (napr. 0,6 s), a tak sa server nezaťaží pri každom písmene.
//!
//! **H207 (vlastník 10. 12. 18:47):** textové pole je **v hlavičke napravo od nadpisu „Hľadať“**, za ním tlačidlo
//! **Hľadať** (aj myšou); klávesnica na obrazovke sa ukáže až po **vstupe do poľa** (OK na poli, ▶ z ľavého menu)
//! a po vyhľadaní (tlačidlo Hľadať, kláves Hľadať na klávesnici, Enter po písaní z USB klávesnice) **zmizne** –
//! výsledky idú cez celú šírku, ostane len pole s textom (OK na ňom = nové hľadanie). Pohyb po klávesoch prekreslí
//! **len dva klávesy** (starý a nový) – denník 02 10. 12. 18:42: kláves → obraz 28–91 ms pri prekreslení celej
//! klávesnice s poľom.
//!
//! Pohyb ovládačom: šípky v mriežke (obrazovka sa posúva po radoch), hore z prvého radu na záložky; OK na karte
//! otvorí detail ([`AkciaS3::Otvor`]); Späť z mriežky na záložky, zo záložiek zavrie knižnicu.
//!
//! **Chladný systém:** bez časovača; prekreslí sa len zmenená oblasť (zameranie – stará a nová karta, záložky –
//! pás záložiek); obrázky len viditeľné a najbližší rad, každý raz.

use super::detail::skrat;
use super::domov::{nazov_a_podnazov, stitky};
use super::nahodny::{
    DruhNahodneho, FiltreNahodneho, NAJVIAC_NAVRHOV, RiadokNahodneho, SablonaFiltrov, StavNahodneho,
};
use super::plagat::{Plagat, karta_na_body, rozmaz};
use super::{AkciaS3, ZiadostObrazka};
use crate::kreslenie::Vzhlad;
use crate::napoveda::{self, Tlacidlo};
use crate::navigacia::Obdlznik;
use crate::pisanie::Klavesa;
use crate::texty;
use crate::udalosti::Kluc;
use lyra_s3::typy::{DruhPolozky, StranaPoloziek, SuhrnPolozky};
use lyra_s3::ziadosti::FilterPoloziek;
use orchidea_pismo::{DOLE, HORE, Platno, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, Rez, StupnicaTv, tucny};
use orchidea_vzhlad::prvky_tv::{self, KartaPlagatu, PozadieDomova};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

const H: f32 = 1080.0;
/// Položiek na jednu stranu servera.
pub const NA_STRANU: u32 = 60;
/// Najdlhší hľadaný text (znakov).
pub const NAJDLHSIE_HLADANIE: usize = 60;

/// Záložka knižnice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zalozka {
    Filmy,
    Serialy,
    Hladat,
}

/// Triedenie mriežky (pri hľadaní rozhoduje server).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Triedenie {
    Nazov,
    Pridane,
    Rok,
    Hodnotenie,
}

impl Triedenie {
    /// `sort` a `order` pre server; `opacne` = opačný smer ako prirodzený (názov A–Z, ostatné od najnovšieho
    /// a najlepšieho).
    fn parametre(self, opacne: bool) -> (&'static str, &'static str) {
        let (sort, order) = match self {
            Triedenie::Nazov => ("title", "asc"),
            Triedenie::Pridane => ("added", "desc"),
            Triedenie::Rok => ("year", "desc"),
            Triedenie::Hodnotenie => ("rating", "desc"),
        };
        (
            sort,
            if !opacne {
                order
            } else if order == "asc" {
                "desc"
            } else {
                "asc"
            },
        )
    }

    /// Text zoradenia so smerom („Pridané – najnovšie“).
    fn kluc(self, opacne: bool) -> &'static str {
        match (self, opacne) {
            (Triedenie::Pridane, false) => "s3.kniznica.t.pridane_nove",
            (Triedenie::Pridane, true) => "s3.kniznica.t.pridane_stare",
            (Triedenie::Rok, false) => "s3.kniznica.t.rok_nove",
            (Triedenie::Rok, true) => "s3.kniznica.t.rok_stare",
            (Triedenie::Nazov, false) => "s3.kniznica.t.nazov_az",
            (Triedenie::Nazov, true) => "s3.kniznica.t.nazov_za",
            (Triedenie::Hodnotenie, false) => "s3.kniznica.t.hodnotenie_naj",
            (Triedenie::Hodnotenie, true) => "s3.kniznica.t.hodnotenie_slabe",
        }
    }

    fn text_parametra(self) -> &'static str {
        self.parametre(false).0
    }
}

/// Riadok zoznamu **Filtre** knižnice (H121): zoradenie (triedenie, opačne) alebo filter s možnosťami.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolbaKniznice {
    Zoradenie(Triedenie, bool),
    Filter(Filter),
}

/// **H121 (vlastník 8. 12.):** zoradenia a filtre Filmov aj Seriálov v poradí na obrazovke; prvé je predvolené.
/// Hodnotenie – najnižšie doplnil A (vlastník potvrdí).
pub const VOLBY: [VolbaKniznice; 13] = [
    VolbaKniznice::Zoradenie(Triedenie::Pridane, false),
    VolbaKniznice::Zoradenie(Triedenie::Pridane, true),
    VolbaKniznice::Zoradenie(Triedenie::Rok, false),
    VolbaKniznice::Zoradenie(Triedenie::Rok, true),
    VolbaKniznice::Filter(Filter::Zaner),
    VolbaKniznice::Filter(Filter::Krajina),
    VolbaKniznice::Filter(Filter::JazykOriginalu),
    VolbaKniznice::Filter(Filter::JazykZvuku),
    VolbaKniznice::Filter(Filter::JazykTitulkov),
    VolbaKniznice::Zoradenie(Triedenie::Nazov, false),
    VolbaKniznice::Zoradenie(Triedenie::Nazov, true),
    VolbaKniznice::Zoradenie(Triedenie::Hodnotenie, false),
    VolbaKniznice::Zoradenie(Triedenie::Hodnotenie, true),
];

/// Prvok hlavičky Filmov a Seriálov (vpravo) – H121: len „Filtre:“ (náhodný výber je v ľavom menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrvokHlavicky {
    Filtre,
    /// H172: Náhodný výber – ďalšie (iné) návrhy
    Dalsie,
    /// **H172b:** Náhodný výber – Moje filtre ▾ (šablóny filtrov)
    MojeFiltre,
    /// **H172b:** Náhodný výber – Vymazať filtre (obrazovka prázdna)
    Vymazat,
    /// **H207:** Hľadať – textové pole v hlavičke
    Pole,
    /// **H207:** Hľadať – tlačidlo Hľadať v hlavičke
    Hladaj,
    /// **H248 (vlastník 12. 12. 11:43):** Obľúbené – „Vymazať všetko“ vpravo v hornom riadku
    VymazatVsetko,
}

/// **H248 (vlastník 12. 12. 11:43):** okno nad Obľúbenými po „Vymazať všetko“ – potvrdenie (nedá sa vrátiť) a priebeh
/// mazania na serveri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OknoMazania {
    /// „Vymazať všetky obľúbené? (N titulov)“ – tlačidlá **Nie** (predvolené zameranie, `ano = false`) a **Áno**
    Otazka { pocet: usize, ano: bool },
    /// „Mažem 12 z 40…“ – hostiteľ posiela priebeh; `zastavujem` = Späť stlačené, čaká sa na hostiteľa
    Priebeh { hotovo: usize, spolu: usize, chyby: usize, zastavujem: bool },
}

/// **H248:** priebeh mazania Obľúbených od hostiteľa ([`UdalostKniznice::Mazanie`]): spracované tituly (zmazané aj
/// chybné), z koľkých, chyby; `koniec` – hotovo, zastavené (`zastavene`) alebo zoznam sa nedal načítať
/// (`nenacitane`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PriebehMazania {
    pub hotovo: usize,
    pub spolu: usize,
    pub chyby: usize,
    pub koniec: bool,
    pub zastavene: bool,
    pub nenacitane: bool,
}

impl PriebehMazania {
    /// Zmazané tituly (spracované bez chýb).
    pub fn zmazane(&self) -> usize {
        self.hotovo.saturating_sub(self.chyby)
    }
}

/// Filter knižnice a náhodného výberu (H121: len tieto, v tomto poradí). Žáner a jazyky filtruje server, krajinu
/// pôvodu krabička.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Zaner,
    Krajina,
    /// **H411:** jazyk originálu (jazyk, v ktorom bol titul natočený) – filtruje krabička ako krajinu
    JazykOriginalu,
    JazykZvuku,
    JazykTitulkov,
}

impl Filter {
    pub const VSETKY: [Filter; 5] =
        [Filter::Zaner, Filter::Krajina, Filter::JazykOriginalu, Filter::JazykZvuku, Filter::JazykTitulkov];

    fn kluc(self) -> &'static str {
        match self {
            Filter::Zaner => "s3.kniznica.f.zaner",
            Filter::Krajina => "s3.kniznica.f.krajina",
            Filter::JazykOriginalu => "s3.kniznica.f.jazyk_originalu",
            Filter::JazykZvuku => "s3.kniznica.f.jazyk_zvuku",
            Filter::JazykTitulkov => "s3.kniznica.f.jazyk_titulkov",
        }
    }
}

/// Zvolené filtre knižnice alebo náhodného výberu (`None` = všetky).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FiltreKniznice {
    pub zaner: Option<String>,
    /// krajina pôvodu – filtruje krabička (`FilterPoloziek::krajina`)
    pub krajina: Option<String>,
    /// **H411:** jazyk originálu (ISO 639-1) – filtruje krabička (`FilterPoloziek::jazyk_originalu`)
    pub jazyk_originalu: Option<String>,
    pub jazyk_zvuku: Option<String>,
    pub jazyk_titulkov: Option<String>,
}

impl FiltreKniznice {
    /// Počet zapnutých filtrov.
    pub fn pocet(&self) -> usize {
        [&self.zaner, &self.krajina, &self.jazyk_originalu, &self.jazyk_zvuku, &self.jazyk_titulkov]
            .iter()
            .filter(|f| f.is_some())
            .count()
    }

    /// Hodnota filtra `f`.
    fn hodnota(&self, f: Filter) -> &Option<String> {
        match f {
            Filter::Zaner => &self.zaner,
            Filter::Krajina => &self.krajina,
            Filter::JazykOriginalu => &self.jazyk_originalu,
            Filter::JazykZvuku => &self.jazyk_zvuku,
            Filter::JazykTitulkov => &self.jazyk_titulkov,
        }
    }

    fn hodnota_mut(&mut self, f: Filter) -> &mut Option<String> {
        match f {
            Filter::Zaner => &mut self.zaner,
            Filter::Krajina => &mut self.krajina,
            Filter::JazykOriginalu => &mut self.jazyk_originalu,
            Filter::JazykZvuku => &mut self.jazyk_zvuku,
            Filter::JazykTitulkov => &mut self.jazyk_titulkov,
        }
    }

    /// Filtre do žiadosti servera (krajinu prefiltruje klient v krabičke).
    fn do_filtra(&self, f: &mut FilterPoloziek) {
        f.zaner = self.zaner.clone();
        f.krajina = self.krajina.clone();
        f.jazyk_originalu = self.jazyk_originalu.clone();
        f.jazyk_zvuku = self.jazyk_zvuku.clone();
        f.jazyk_titulkov = self.jazyk_titulkov.clone();
    }

    /// Časti riadku nastavenia (`g=…;k=…;zv=…;ti=…`, hodnoty zakódované ako [`KniznicaS3::nastavenie_kniznice`]).
    fn na_casti(&self, v: &mut Vec<String>) {
        for (k, h) in [
            ("g", &self.zaner),
            ("k", &self.krajina),
            ("jo", &self.jazyk_originalu),
            ("zv", &self.jazyk_zvuku),
            ("ti", &self.jazyk_titulkov),
        ] {
            if let Some(h) = h {
                v.push(format!("{k}={}", zakoduj(h)));
            }
        }
    }

    /// Jedna časť riadku nastavenia (`kľúč`, dekódovaná hodnota); neznámy kľúč (aj staré `y`, `r`, `h`, `a` – rok,
    /// rozlíšenie, HDR, Atmos pred H121) a neplatná hodnota sa vynechajú → `false`.
    fn z_casti(&mut self, kl: &str, h: String) -> bool {
        let jazyk = |h: &str| super::nastavenia::JAZYKY.contains(&h);
        match kl {
            "g" if !h.trim().is_empty() => self.zaner = Some(h),
            "k" if !h.trim().is_empty() => self.krajina = Some(h),
            "jo" if super::nahodny::JAZYKY_ORIGINALU.contains(&h.as_str()) => self.jazyk_originalu = Some(h),
            "zv" if jazyk(&h) => self.jazyk_zvuku = Some(h),
            "ti" if jazyk(&h) => self.jazyk_titulkov = Some(h),
            _ => return false,
        }
        true
    }

    /// **H121:** filtre náhodného výberu z uloženého riadku (`v1;g=…;k=…;zv=…;ti=…`); iná verzia alebo poškodený
    /// riadok = bez filtrov.
    pub fn z_nastavenia(t: &str) -> FiltreKniznice {
        let mut f = FiltreKniznice::default();
        let mut casti = t.trim().split(';');
        if casti.next() != Some("v1") {
            return f;
        }
        for c in casti {
            if let Some((kl, h)) = c.split_once('=') {
                f.z_casti(kl, dekoduj(h));
            }
        }
        f
    }

    /// **H121:** riadok nastavenia filtrov náhodného výberu ([`Self::z_nastavenia`]).
    pub fn nastavenie(&self) -> String {
        let mut v = vec!["v1".to_string()];
        self.na_casti(&mut v);
        v.join(";")
    }
}

/// Riadok panela: text, hodnota vpravo (riadky filtrov), prepínač (riadky zoradenia a možností – `Some(zvolené)`)
/// a H172: prepínač je zaškrtávacie políčko (viac hodnôt) namiesto krúžku.
type RiadokPanela = (String, Option<String>, Option<bool>, bool);

/// Panel nad mriežkou (vpravo) – index zameraného riadku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Panel {
    /// zoznam Filtre knižnice (zoradenia a filtre – [`KniznicaS3::volby`])
    Volby(usize),
    /// možnosti filtra knižnice
    Moznosti(Filter, usize),
    /// H121, H172: filtre náhodného výberu (riadky [`KniznicaS3::riadky_nahodneho`]) a na konci „Zobraziť návrhy“
    Nahodne(usize),
    /// H172: možnosti riadku náhodného výberu (Druh a Počet – jedna, ostatné viac hodnôt)
    MoznostiNahodne(RiadokNahodneho, usize),
    /// **H172b:** Moje filtre – šablóny, pod čiarou „+ Uložiť súčasné filtre“ a „Upraviť šablóny…“
    MojeFiltre(usize),
    /// **H172b:** Upraviť šablóny – zoznam šablón; **H200:** pod čiarou Uložiť do súboru / Načítať zo súboru
    /// `MOJE-FILTRE.TXT`
    UpravaSablon(usize),
    /// **H172b:** jedna šablóna (index) – Premenovať, Zmazať
    Sablona(usize, usize),
    /// **H200 (nález H204 d4):** potvrdenie zmazania šablóny (index) – Naozaj zmazať, Zrušiť (zameranie na Zrušiť)
    PotvrdZmazanie(usize, usize),
}

/// Časť obrazovky so zameraním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonaKniznice {
    /// záložky a triedenie (index prvku)
    Hlavicka(usize),
    /// kláves (rad, stĺpec)
    Klavesnica(usize, usize),
    /// karta (index položky)
    Mriezka(usize),
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostKniznice {
    /// odpoveď servera na žiadosť z [`KniznicaS3::potrebna_strana`]
    Strana(Box<FilterPoloziek>, Box<StranaPoloziek>),
    /// žiadosť zlyhala
    Chyba(Box<FilterPoloziek>),
    /// stiahnutý a dekódovaný obrázok položky `id`
    Obrazok(String, Plagat),
    Kluc(Kluc),
    /// myš (KLÍČ, H39): kurzor nad kartou = zameranie, klik = otvoriť, koliesko = posun po radoch
    Mys(crate::udalosti::Mys),
    /// žánre servera (odpoveď na [`KniznicaS3::potrebne_zanre`]) – možnosti filtra Žáner
    Zanre(Vec<String>),
    /// H121: krajiny pôvodu, ktoré hostiteľ pozná (napr. z indexu knižnice) – možnosti filtra Krajina pôvodu
    /// spolu s krajinami načítaných titulov; prázdne = server krajiny neposiela, riadok je skrytý
    Krajiny(Vec<String>),
    /// náhodný výber ([`AkciaS3::Nahodny`]) nenašiel nič – obrazovka ukáže hlásenie
    NahodnyNic,
    /// **H172:** návrhy náhodného výberu (režim [`KniznicaS3::nahodneho`]) – nahradia doterajšie
    Navrhy {
        tituly: Vec<SuhrnPolozky>,
        z_kolkych: usize,
        opakuju_sa: bool,
    },
    /// **H172:** stav náhodného výberu bez návrhov (hľadá sa, nič, priveľa kombinácií, chyba servera)
    StavNahodneho(StavNahodneho),
    /// **H172 (bod 4):** titul `id` pridaný do obľúbených / odobratý (`oblubene`) – súhrn sa zmení a hlavička ukáže
    /// hlásenie do ďalšieho klávesu; `ok = false` = server neodpovedal (hlásenie chyby, stav bez zmeny)
    Oznacene {
        id: String,
        oblubene: bool,
        ok: bool,
    },
    /// **H172b:** šablóny filtrov konta (Moje filtre) – od hostiteľa (karta krabičky)
    Sablony(Vec<SablonaFiltrov>),
    /// **H200:** krátke hlásenie hostiteľa (kľúč textu – súbor `MOJE-FILTRE.TXT` uložený, načítaný, chýba …) do
    /// ďalšieho klávesu
    Hlasenie(&'static str),
    /// **H207 (vlastník 10. 12. 18:40):** najčastejšie pozerané krajiny pôvodu na krabičke (kódy ISO 3166-1, od
    /// najčastejšej; štatistika dopozeraných titulov na karte) – úplne hore v zozname Krajina pôvodu
    KrajinyPozerane(Vec<String>),
    /// **H248:** priebeh mazania Obľúbených (po [`AkciaS3::VymazOblubene`]); koniec okno zavrie, ukáže výsledok
    /// v hlavičke a tituly načíta znova
    Mazanie(PriebehMazania),
    /// **H248:** titulov zoznamu na serveri spolu (aj pozreté, ktoré Obľúbené skrývajú) – počet v potvrdení
    VsetkychVZozname(usize),
    /// **H392 (vlastník 23. 12. 19:40: „ak by náhodou používateľ zašiel skôr na ten zoznam, tak nech sa to priebežne
    /// tam aktualizuje“):** novšie tituly zoznamu od hostiteľa (verejný zoznam sa ešte páruje s knižnicou) –
    /// nahradia doterajšie: zameraný titul ostane zameraný a na tom istom rade obrazovky, prekreslí sa len zmenená
    /// časť mriežky (od prvej zmenenej karty; zmena mimo obrazovky – len posuvník). Kým čaká prvá strana, nič.
    Obnova(Box<StranaPoloziek>),
    /// **H437:** mená titulov knižnice (napr. z indexu knižnice hostiteľa) – slovník na prediktívne písanie
    /// číslicami v Hľadať (lokálne, nič nejde von); pridajú sa k menám z načítaných strán
    Slovnik(Vec<String>),
}

/// **H207 (vlastník 10. 12. 18:40):** krajiny vždy hore v zozname Krajina pôvodu (za najčastejšie pozeranými);
/// potom všetky ostatné podľa abecedy. **H237 (vlastník 12. 12., výklad A):** „… Slovensko, Južná Kórea, Spojené
/// štáty, Čína …“ – Česko, Slovensko, Južná Kórea, Spojené štáty, Čína, potom Francúzsko, Španielsko, Taliansko,
/// Nemecko, Spojené kráľovstvo, severské (Švédsko, Dánsko, Nórsko, Fínsko, Island), Japonsko a India.
pub const PEVNE_KRAJINY: [&str; 17] =
    ["CZ", "SK", "KR", "US", "CN", "FR", "ES", "IT", "DE", "GB", "SE", "DK", "NO", "FI", "IS", "JP", "IN"];
/// **H207:** najviac najčastejšie pozeraných krajín úplne hore.
pub const NAJVIAC_POZERANYCH_KRAJIN: usize = 5;

/// **H207:** kód krajiny (ISO 3166-1) pre hodnotu filtra či titulu – meno alebo kód; neznáma ostane, ako je.
pub fn kod_krajiny(h: &str) -> String {
    orchidea_lokalizacia::krajiny::kod(h).map_or_else(|| h.trim().to_string(), str::to_string)
}

/// **H207:** meno krajiny na obrazovke – kód z tabuľky ISO 3166-1 v jazyku `j`, inak hodnota, ako je.
pub fn meno_krajiny(j: texty::Jazyk, h: &str) -> String {
    orchidea_lokalizacia::krajiny::meno(h, j).map_or_else(|| h.trim().to_string(), str::to_string)
}

/// **H248:** celé číslo v jazyku `j` (oddeľovač tisícov).
fn cislo(j: texty::Jazyk, n: usize) -> String {
    orchidea_lokalizacia::cislo(n as f64, 0, j)
}

/// **H411 (vlastník 24. 12.: „klávesnica je nedokončená“):** strana klávesnice hľadania – písmená, diakritika
/// (cs, sk a bežné západoeurópske písmená), číslice a znaky. Prepína sa klávesmi „áč“, „?123“ a „abc“ ako na
/// klávesniciach televízorov a telefónov; zameranie pri prepnutí ostáva na tom istom mieste. **H437:** spoločná
/// klávesnica `crate::pisanie`.
pub use crate::pisanie::Strana as StranaKlavesnice;

/// Radov klávesnice: tri rady znakov a dolný rad ovládacích klávesov.
const RADOV_KLAVESNICE: usize = 4;
/// Stĺpcov (jednotiek šírky) v rade – ako desať písmen radu QWERTZ.
const STLPCOV_KLAVESNICE: usize = crate::pisanie::STLPCOV;

/// **H411 – rozloženie** (vlastník 24. 12. 23:24 – klávesnica, ktorú pozná z televízora: rady ako na klávesnici
/// počítača, dole „?123“, posun kurzora, široká medzera a široký kláves Hľadať). **H437:** rady dáva spoločná
/// klávesnica (`crate::pisanie::rady`, druh Hľadanie):
/// - **písmená** – QWERTZ (SK, CZ), QWERTY (EN) podľa zvoleného rozloženia klávesnice, alebo abecedná (voľba
///   Nastavení „Abecedná klávesnica“); v treťom rade vľavo „áč“ (diakritika – vyhľadávanie nerozlišuje veľké
///   a malé písmená, preto namiesto klávesu Shift), vpravo ⌫;
/// - **diakritika** – á ä č ď é ě í ĺ ľ ň / ó ô ŕ ř š ť ú ů ý ž / ö ü ß ñ ç à è;
/// - **?123** – číslice a interpunkcia, ktorá býva v názvoch filmov (: / \ ' " ! ? & ( ) @ # % + = * ;);
/// - **dolný rad** (rovnaký na všetkých stranách): ?123/abc, ◀, ▶, 🌐, medzera (2 stĺpce, so skratkou
///   rozloženia), pomlčka, dvojbodka, Hľadať (2 stĺpce).
fn rady_klavesnice(strana: StranaKlavesnice, u: crate::pisanie::Usporiadanie) -> Vec<crate::pisanie::Rad> {
    crate::pisanie::rady(crate::pisanie::Druh::Hladanie, strana, false, u)
}

/// Prvý stĺpec a šírka klávesu, ktorý pokrýva stĺpec `s` (šírky sú na všetkých stranách rovnaké).
fn rozpatie(rad: usize, s: usize) -> (usize, usize) {
    let s = s.min(STLPCOV_KLAVESNICE - 1);
    rady_klavesnice(StranaKlavesnice::Pismena, crate::pisanie::Usporiadanie::Qwertz)
        .get(rad)
        .and_then(|r| crate::pisanie::klaves_v_stlpci(r, s))
        .map_or((s, 1), |(_, od, n)| (od, n))
}

/// Rozloženie obrazovky (body).
#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    /// pás záložiek: horný okraj a výška tlačidiel
    hlavicka_y: f32,
    hlavicka_h: f32,
    /// **H181 D3:** riadky zhrnutia filtrov pod hlavičkou (Náhodný výber – najviac 2 riadky malým písmom; inak 0)
    zhrnutie_h: f32,
    /// pole hľadania (H207: v hlavičke napravo od nadpisu) a kláves (len pri hľadaní)
    pole: Obdlznik,
    /// **H207:** tlačidlo Hľadať v hlavičke a ľavý horný roh klávesnice (pod hlavičkou)
    tlacidlo: Obdlznik,
    klav: (f32, f32),
    klaves: (f32, f32),
    /// medzera medzi klávesmi a odstup klávesnice od poľa
    klaves_mg: f32,
    klaves_odstup: f32,
    /// oblasť mriežky na obrazovke
    mriezka: Obdlznik,
    stlpcov: usize,
    karta_w: f32,
    karta_h: f32,
    /// H116: šírka stĺpca (plagát v jeho strede, názov v celej šírke)
    stlpec_w: f32,
    /// výška radu s textami pod kartou a medzerou
    rad_h: f32,
}

/// Knižnica servera S3.
#[derive(Debug, Clone)]
pub struct KniznicaS3 {
    /// H62: verzia obrazu – nová pri každej zmene, ktorá môže zmeniť obraz ([`KniznicaS3::verzia_obrazu`])
    verzia: u64,
    stupnica: StupnicaTv,
    zalozka: Zalozka,
    /// ľavý okraj obsahu (za ľavým menu – `nastav_lavy_okraj`)
    lavy: f32,
    /// zameranie v obsahu (nie v ľavom menu) – [`Self::nastav_aktivny`]
    aktivny: bool,
    /// H57: časti poslednej oblasti `Prekresli` (prázdne = celá oblasť) – [`KniznicaS3::casti_prekreslenia`]
    casti: Vec<Obdlznik>,
    triedenie: Triedenie,
    hladaj: String,
    polozky: Vec<SuhrnPolozky>,
    kurzor: Option<String>,
    koniec: bool,
    chyba: bool,
    /// žiadosť, na ktorú sa čaká (hostiteľ ju už dostal)
    caka: Option<FilterPoloziek>,
    /// žiadosť pripravená pre hostiteľa
    pripravena: Option<FilterPoloziek>,
    zona: ZonaKniznice,
    /// prvý rad mriežky na obrazovke
    prvy_rad: usize,
    /// plagáty; pri kreslení sa pripravia na presný rozmer karty (`na_rozmer`) a pôvodný sa nahradí
    obrazky: RefCell<BTreeMap<String, Plagat>>,
    ziadane: BTreeSet<String>,
    roz: Rozlozenie,
    /// tituly zoznamu (id, meno) – v hlavičke meno namiesto záložiek, bez triedenia a hľadania (Moje zoznamy)
    zoznam: Option<(String, String)>,
    /// opačný smer zoradenia ([`Triedenie::parametre`])
    opacne: bool,
    filtre: FiltreKniznice,
    /// žánre servera (`None` = ešte neprišli) a či ich hostiteľ už dostal ako žiadosť
    zanre: Option<Vec<String>>,
    zanre_vyziadane: bool,
    panel: Option<Panel>,
    /// náhodný výber nenašiel nič – hlásenie v hlavičke do ďalšieho klávesu
    nahodne_nic: bool,
    /// **H172:** hlásenie v hlavičke do ďalšieho klávesu (kľúč textu – Pridané do Obľúbených …)
    hlasenie: Option<&'static str>,
    /// H121: krajiny pôvodu od hostiteľa ([`UdalostKniznice::Krajiny`])
    krajiny: Vec<String>,
    /// H121, H172: filtre náhodného výberu (režim [`Self::nahodneho`]; hostiteľ ich po zmene uloží)
    nahodne: Option<FiltreNahodneho>,
    /// H172: filtre pri otvorení panela – po zatvorení inými sa vypýtajú nové návrhy (výsledky platia, kým sa filter
    /// nezmení – bod 3g)
    nahodne_pri_otvoreni: Option<FiltreNahodneho>,
    /// H172: obrazovka „Náhodný výber“ (bod 3a) – návrhy od hostiteľa, nie strany servera
    rezim_nahodny: bool,
    stav_nahodneho: StavNahodneho,
    /// **H194:** ▶ z ľavého menu prišla, keď ešte neboli tituly – prvý titul sa zameria, keď prídu
    do_mriezky: bool,
    /// **H190 D1, D2, D4:** tituly zoznamu Obľúbených (z ľavého menu aj z Mojich zoznamov) – odobratý titul zmizne
    /// hneď (bez nového načítania), prázdny zoznam s radou, ako pridať
    zoznam_oblubenych: bool,
    /// **H392:** tituly zoznamu sa ešte dopĺňajú (verejný zoznam – hostiteľ ho páruje s knižnicou): prázdny zoznam
    /// ukáže „Načítavam…“, nie „Nič sa nenašlo.“ ([`Self::nastav_doplna`])
    doplna: bool,
    /// **H172b:** šablóny filtrov (Moje filtre) – od hostiteľa
    sablony: Vec<SablonaFiltrov>,
    /// **H207:** jazyk rozhrania od hostiteľa – poradie krajín podľa abecedy (a skok na písmeno) v ňom
    jazyk: texty::Jazyk,
    /// **H207:** najčastejšie pozerané krajiny (kódy) od hostiteľa
    krajiny_pozerane: Vec<String>,
    /// **H248:** okno Vymazať všetko (potvrdenie, priebeh), výsledok v hlavičke do ďalšieho klávesu a titulov
    /// zoznamu na serveri (aj skryté pozreté)
    okno_mazania: Option<OknoMazania>,
    vysledok_mazania: Option<PriebehMazania>,
    vsetkych_v_zozname: Option<usize>,
    /// **H207:** klávesnica hľadania na obrazovke (po vstupe do poľa; po vyhľadaní zmizne)
    klavesnica: bool,
    /// **H207:** text sa zmenil od posledného vyhľadania (Enter na poli po písaní z USB klávesnice = vyhľadať)
    upravene: bool,
    /// **H207 (nález H209 D3):** posledný znak prišiel z klávesnice (USB, SMS z ovládača) – Enter (OK) vyhľadá aj pri
    /// klávesnici na obrazovke; OK na klávese obrazovky či šípka ho zrušia
    z_klavesnice: bool,
    /// **H411:** strana klávesnice hľadania (písmená, diakritika, znaky)
    strana_klav: StranaKlavesnice,
    /// **H411:** kurzor v hľadanom texte (počet znakov pred ním; ◀ ▶ na klávesnici)
    kurzor_textu: usize,
    /// **H437:** cieľový stĺpec klávesnice – ▲ ▼ ho držia (aj cez široký medzerník)
    ciel_klav: usize,
    /// **H437:** písanie číslicami ovládača (viacnásobné stlačenie), prediktívne slovo a pás znakov čísla pri poli
    t9: crate::pisanie::T9,
    predikcia: crate::pisanie::Predikcia,
    ukaz_t9: bool,
    /// **H437:** slovník mien titulov (z načítaných strán a od hostiteľa) – prediktívne písanie číslicami
    slovnik: crate::pisanie::Slovnik,
}

/// H116: rozmer mriežky plagátov – stĺpce, plagát, stĺpec (plagát v jeho strede, názov v celej šírke) a rad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MriezkaPlagatov {
    pub stlpcov: usize,
    pub karta_w: f32,
    pub karta_h: f32,
    pub stlpec_w: f32,
    pub rad_h: f32,
}

/// H116: vzorový názov – bežný názov filmu či seriálu (14 znakov) sa pod plagátom zmestí do jedného riadku
/// (vlastník 8. 12. na 02: „aby bol text viditeľný v jednom riadku“).
pub(crate) const VZOR_NAZVU: &str = "Ohnivá krajina";

/// Šírka vzorového názvu v reze názvu karty – najužší stĺpec mriežky.
pub(crate) fn sirka_vzoru(st: &StupnicaTv) -> f32 {
    Kreslic::novy(1.0, 1.0, 1.0, 0).sirka(VZOR_NAZVU, st.nazov_karty()).ceil()
}

/// Texty pod kartou v stĺpci `x`, `w` (rez názvu a roku zo stupnice).
pub(crate) fn texty_karty(st: &StupnicaTv, x: f32, w: f32) -> prvky_tv::TextyKarty {
    prvky_tv::TextyKarty { nazov: st.nazov_karty(), podnazov: st.rok_karty(), x, w }
}

/// Mriežka plagátov 2 : 3 v obdĺžniku `mriezka` (knižnica S3 aj knižnica VOD IPTV) – **dynamicky podľa plochy**
/// (H116, vlastník 8. 12.: „nech je to dynamický systém“):
/// 1. **plagát** ako doteraz: okolo r(130); keď sa nezmestia dva celé rady, o stĺpec viac (najviac o štyri, karta
///    nie užšia ako šesť až sedem znakov popisu), inak aspoň jeden celý rad;
/// 2. **stĺpec** aspoň taký široký ako plagát a vzorový názov ([`VZOR_NAZVU`]) – stĺpcov toľko, koľko sa ich zmestí
///    (väčšia plocha = viac stĺpcov), a zvyšok šírky sa rozdelí medzi stĺpce (plocha až po okraj, plagát
///    sa nezväčší – len stĺpec je širší).
///
/// **H411 (vlastník 24. 12. 23:10: „medzi plagátmi je stále dosť veľká medzera – či bude v riadku 8 alebo 7
/// plagátov, nie je až také dôležité“):** keď je stĺpec širší ako plagát (vzorový názov je širší), plagát sa
/// **zväčší na šírku stĺpca** (bez okraja r(8) z každej strany) – medzera medzi plagátmi je potom [`medzera`]
/// a r(16) (miesto na zväčšenie zameraného plagátu o 5 % s rámikom a tieňom, sused sa ho nedotkne); výška sa obmedzí tak, aby sa zmestilo toľko celých radov ako
/// predtým (dva, inak jeden). Texty pod plagátom ostávajú (rez aj šírka stĺpca).
pub(crate) fn mriezka_plagatov(st: &StupnicaTv, mriezka: Obdlznik) -> MriezkaPlagatov {
    mriezka_plagatov_s(st, mriezka, true)
}

/// Mriežka plagátov; `vyplnit` – **H411** plagát na šírku stĺpca ([`mriezka_plagatov`]), `false` = rozmer H116
/// ([`mriezka_kniznice`]).
fn mriezka_plagatov_s(st: &StupnicaTv, mriezka: Obdlznik, vyplnit: bool) -> MriezkaPlagatov {
    let r = |b: f32| st.rozmer(b);
    let g = medzera(st);
    let sirka_pri = |stlpcov: usize| ((mriezka.w - (stlpcov - 1) as f32 * g) / stlpcov as f32).floor();
    let rozmery = |stlpcov: usize| {
        let karta_w = sirka_pri(stlpcov);
        let karta_h = (karta_w * 1.5).floor();
        // miesto pre zväčšenie a rámik pri zameraní, texty pod kartou (dva riadky názvu a rok)
        let pod = prvky_tv::TextyKarty::vyska_pod_kartou(st.nazov_karty(), st.rok_karty(), karta_h);
        (karta_w, karta_h, karta_h * 1.025 + 12.0 + pod + r(16.0))
    };
    let zaklad = (((mriezka.w + g) / (r(KARTA_PLAGATU) + g)).floor() as usize).max(2);
    // karta aspoň na šesť až sedem znakov názvu
    let siroka = |n: usize| rozmery(n).0 >= 4.5 * st.popis.velkost;
    let plagatov = (zaklad..=zaklad + 4)
        .find(|&n| siroka(n) && rozmery(n).2 * 2.0 <= mriezka.h)
        .or_else(|| (zaklad..=zaklad + 4).find(|&n| siroka(n) && rozmery(n).2 <= mriezka.h))
        .or_else(|| (zaklad..=zaklad + 8).find(|&n| rozmery(n).2 <= mriezka.h))
        .unwrap_or(zaklad + 8);
    let (karta_w, karta_h, rad_h) = rozmery(plagatov);
    // stĺpce: plagát a vzorový názov, aspoň dva (pri veľkom písme aj užšie – názov sa zalomí)
    let najuzsi = karta_w.max(sirka_vzoru(st));
    let stlpcov = (((mriezka.w + g) / (najuzsi + g)).floor() as usize).clamp(2.min(plagatov), plagatov);
    let stlpec_w = sirka_pri(stlpcov).max(karta_w);
    if !vyplnit || stlpec_w <= karta_w {
        return MriezkaPlagatov { stlpcov, karta_w, karta_h, stlpec_w, rad_h };
    }
    // H411: plagát na šírku stĺpca, kým sa zmestí toľko celých radov ako pri rozmere H116
    let radov = if rad_h * 2.0 <= mriezka.h { 2.0 } else { 1.0 };
    let rad_pri = |kw: f32| {
        let kh = (kw * 1.5).floor();
        kh * 1.025
            + 12.0
            + prvky_tv::TextyKarty::vyska_pod_kartou(st.nazov_karty(), st.rok_karty(), kh)
            + r(16.0)
    };
    // okraj stĺpca r(8) z každej strany – tieň a zväčšenie zameraného plagátu v krajnom stĺpci ostanú v oblasti
    // mriežky (nezasiahnu ľavé menu ani posuvník)
    let mut kw = (stlpec_w - 2.0 * r(8.0)).floor();
    while kw > karta_w && rad_pri(kw) * radov > mriezka.h {
        kw -= 1.0;
    }
    let kw = kw.max(karta_w);
    MriezkaPlagatov {
        stlpcov,
        karta_w: kw,
        karta_h: (kw * 1.5).floor(),
        stlpec_w,
        rad_h: rad_pri(kw).max(rad_h),
    }
}

/// **H181 D3:** výška riadku zhrnutia filtrov Náhodného výberu (malé písmo).
fn riadok_zhrnutia(st: &StupnicaTv) -> f32 {
    (HORE - DOLE) * st.popis.velkost + st.rozmer(4.0)
}

/// **H181 D3:** zhrnutie filtrov do riadkov šírky `w` – zalomené medzi filtrami („ · “), dlhý filter aj vnútri.
fn riadky_zhrnutia(k: &Kreslic, text: &str, w: f32, rez: Rez) -> Vec<String> {
    let mut riadky: Vec<String> = Vec::new();
    for cast in text.split(" · ") {
        let spolu = riadky.last().map(|r| format!("{r} · {cast}"));
        match spolu {
            Some(t) if k.sirka(&t, rez) <= w => *riadky.last_mut().expect("posledný riadok") = t,
            _ if k.sirka(cast, rez) <= w => riadky.push(cast.to_string()),
            _ => riadky.extend(prvky_tv::zalom(k, cast, w, rez)),
        }
    }
    riadky
}

/// Hlavička knižnice (záložky, triedenie): `(y, výška)` – spoločné pre rozloženie a [`mriezka_kniznice`].
fn hlavicka(st: &StupnicaTv) -> (f32, f32) {
    let r = |b: f32| st.rozmer(b);
    (st.akcia_y(), r(64.0).max(st.text.velkost * (1.0 - 2.0 * DOLE) + r(16.0)))
}

/// Mriežka plagátov knižnice bez klávesnice (Filmy, Seriály, tituly Mojich zoznamov) od ľavého okraja `x0`
/// a hornej hrany `hore`; vpravo miesto na posuvník (náznak, že zoznam pokračuje – vlastník 5. 12.).
fn obdlznik_mriezky(st: &StupnicaTv, x0: f32, hore: f32) -> Obdlznik {
    let dole = H - st.akcia_y();
    Obdlznik::novy(x0, hore, pravy(st) - x0 - st.rozmer(prvky_tv::SIRKA_POSUVNIKA + 16.0), dole - hore)
}

/// H116: pravý okraj obsahu – plocha akcie (H208: `StupnicaTv::akcia_x` – vnútorný okraj + orezanie televízora);
/// H130: na šírke plochy (21 : 9).
pub(crate) fn pravy(st: &StupnicaTv) -> f32 {
    st.sirka_plochy - st.akcia_x()
}

/// H60 (A 7484329507) a H116: mriežka knižnice (Filmy, Seriály, Moje zoznamy) pri ľavom okraji `lavy` (za menu).
/// Domov S3 má karty plagátov v jej šírke – ten istý titul na domove, v knižnici aj v Mojich zoznamoch má plagát
/// v jednej šírke: pamäť plagátov hostiteľa ho má presne (bez zmenšenia či zväčšenia) a kreslí sa 1 : 1; stĺpec
/// (miesto pre názov) je tiež rovnaký.
///
/// **H411:** rozmer H116 (plagát sa nezväčšuje na šírku stĺpca) – podľa neho sa riadi Domov TV (H404, rozkladá H410),
/// rady Domova Kinovne a karty hercov; zväčšené plagáty má mriežka knižnice, hľadania, náhodného výberu a VOD.
pub(crate) fn mriezka_kniznice(st: &StupnicaTv, lavy: f32) -> MriezkaPlagatov {
    let (y, h) = hlavicka(st);
    mriezka_plagatov_s(st, obdlznik_mriezky(st, lavy, y + h + st.rozmer(32.0)), false)
}

/// **H394 (vlastník 23. 12. 20:04: plagáty na Domove TV „veľkosť taká istá ako keď vojdem do Kinovny“):** plagát
/// a stĺpec mriežky Kinovne (servera médií S3) pri ľavom menu S3 bez názvov v stupnici `st` – tá istá mriežka ako
/// knižnica, domov S3 a karty hercov v detaile (H238). Vráti (šírka plagátu, výška plagátu, šírka stĺpca) v bodoch.
pub fn plagat_kinovne(st: &StupnicaTv) -> (f32, f32, f32) {
    let lavy = super::navigacia::menu_s3(*st, super::navigacia::PolozkaNavigacie::Domov, false).sirka();
    // H411: rozmer H116 ([`mriezka_kniznice`]) – Domov TV a karty hercov sa týmto bodom nemenia
    let m = mriezka_kniznice(st, lavy);
    (m.karta_w, m.karta_h, m.stlpec_w)
}

pub(crate) fn medzera(st: &StupnicaTv) -> f32 {
    st.rozmer(18.0)
}

/// `%`, `;`, `=` a riadiace znaky ako `%XX` (riadok nastavenia knižnice).
fn zakoduj(h: &str) -> String {
    let mut v = String::new();
    for c in h.chars() {
        if c == '%' || c == ';' || c == '=' || c.is_control() {
            let mut b = [0u8; 4];
            for x in c.encode_utf8(&mut b).bytes() {
                v.push_str(&format!("%{x:02X}"));
            }
        } else {
            v.push(c);
        }
    }
    v
}

fn dekoduj(h: &str) -> String {
    let b = h.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(a), Some(c)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            v.push(a * 16 + c);
            i += 3;
        } else {
            v.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&v).into_owned()
}

/// Základná šírka plagátu v mriežke (bodov × mierka) – kompaktná podľa zásady vlastníka 6. 12. 16:46
/// (predtým 200); väčšie písmo zväčší všetko.
const KARTA_PLAGATU: f32 = 130.0;

impl KniznicaS3 {
    /// H62 (A 7488953200): verzia obrazu – mení sa pri každej udalosti a nastavení, ktoré môžu zmeniť obraz.
    /// Hostiteľ si pri odchode do zásobníka uloží obraz s verziou; pri návrate s rovnakou verziou ho len prenesie.
    pub fn verzia_obrazu(&self) -> u64 {
        self.verzia
    }

    /// Knižnica na záložke `zalozka` (Filmy alebo Seriály z Domova TV, Hľadať z tlačidla hľadania).
    pub fn nova(st: StupnicaTv, zalozka: Zalozka) -> KniznicaS3 {
        let mut k = KniznicaS3 {
            verzia: crate::domov::nova_verzia(),
            stupnica: st,
            zalozka,
            lavy: st.okraj_x(),
            aktivny: true,
            casti: Vec::new(),
            triedenie: Triedenie::Pridane,
            hladaj: String::new(),
            polozky: Vec::new(),
            kurzor: None,
            koniec: false,
            chyba: false,
            caka: None,
            pripravena: None,
            zona: ZonaKniznice::Hlavicka(0),
            prvy_rad: 0,
            obrazky: RefCell::new(BTreeMap::new()),
            ziadane: BTreeSet::new(),
            roz: Rozlozenie {
                hlavicka_y: 0.0,
                hlavicka_h: 0.0,
                zhrnutie_h: 0.0,
                pole: Obdlznik::novy(0.0, 0.0, 0.0, 0.0),
                tlacidlo: Obdlznik::novy(0.0, 0.0, 0.0, 0.0),
                klav: (0.0, 0.0),
                klaves: (0.0, 0.0),
                klaves_mg: 0.0,
                klaves_odstup: 0.0,
                mriezka: Obdlznik::novy(0.0, 0.0, 0.0, 0.0),
                stlpcov: 1,
                karta_w: 0.0,
                karta_h: 0.0,
                stlpec_w: 0.0,
                rad_h: 0.0,
            },
            zoznam: None,
            opacne: false,
            filtre: FiltreKniznice::default(),
            zanre: None,
            zanre_vyziadane: false,
            panel: None,
            nahodne_nic: false,
            hlasenie: None,
            krajiny: Vec::new(),
            nahodne: None,
            nahodne_pri_otvoreni: None,
            rezim_nahodny: false,
            zoznam_oblubenych: false,
            doplna: false,
            sablony: Vec::new(),
            stav_nahodneho: StavNahodneho::Prazdny,
            do_mriezky: false,
            klavesnica: false,
            upravene: false,
            z_klavesnice: false,
            strana_klav: StranaKlavesnice::Pismena,
            ciel_klav: 0,
            t9: crate::pisanie::T9::default(),
            predikcia: crate::pisanie::Predikcia::default(),
            ukaz_t9: false,
            slovnik: crate::pisanie::Slovnik::default(),
            kurzor_textu: 0,
            jazyk: texty::Jazyk::Sk,
            krajiny_pozerane: Vec::new(),
            okno_mazania: None,
            vysledok_mazania: None,
            vsetkych_v_zozname: None,
        };
        // H207: Hľadať – zameranie na poli v hlavičke, klávesnica až po vstupe do poľa
        k.zona = ZonaKniznice::Hlavicka(0);
        k.rozloz();
        k.nova_ziadost();
        k
    }

    /// **H172 – obrazovka Náhodný výber** (body 3a–c, 9): nadpis „Náhodný výber“, vpravo **Ďalšie návrhy** a **Filtre:**
    /// so zhrnutím filtrov malým písmom, mriežka návrhov od hostiteľa ([`UdalostKniznice::Navrhy`]); žiadne strany
    /// servera ani pozadie Filmov. OK na karte = detail, Späť = späť do menu (hostiteľ).
    pub fn nahodneho(st: StupnicaTv, filtre: FiltreNahodneho) -> KniznicaS3 {
        let mut k = KniznicaS3::nova(st, Zalozka::Filmy);
        k.rezim_nahodny = true;
        k.nahodne = Some(filtre);
        // H181 D3: miesto pre riadky zhrnutia filtrov pod hlavičkou
        k.rozloz();
        k.pripravena = None;
        k.caka = None;
        k.koniec = true;
        // H172b: Moje filtre (0), Ďalšie návrhy (1), Filtre (2), Vymazať filtre (3) – zameranie na Ďalšie návrhy
        k.zona = ZonaKniznice::Hlavicka(1);
        k
    }

    /// **H172:** je to obrazovka Náhodný výber.
    pub fn je_nahodny(&self) -> bool {
        self.rezim_nahodny
    }

    /// **H172 (bod 4):** zameraný titul v mriežke (Ponuka na karte – Obľúbené bez otvorenia titulu).
    pub fn zamerany_titul(&self) -> Option<&SuhrnPolozky> {
        match self.zona {
            ZonaKniznice::Mriezka(i) if self.panel.is_none() => self.polozky.get(i),
            _ => None,
        }
    }

    /// **H172:** tituly zoznamu znova od prvej strany (Obľúbené po odobratí titulu).
    pub fn obnov_zoznam(&mut self) {
        if self.zoznam.is_some() {
            self.nova_ziadost();
        }
    }

    /// **H172:** stav náhodného výberu (skúšky, hostiteľ).
    pub fn stav_nahodneho(&self) -> StavNahodneho {
        self.stav_nahodneho
    }

    /// **H172:** filtre náhodného výberu (režim Náhodný výber).
    pub fn filtre_nahodneho_vyberu(&self) -> Option<&FiltreNahodneho> {
        self.nahodne.as_ref()
    }

    /// **H172:** id návrhov na obrazovke (hostiteľ ich v ďalšej dávke vynechá).
    pub fn id_poloziek(&self) -> Vec<String> {
        self.polozky.iter().map(|p| p.id.clone()).collect()
    }

    /// **H172:** návrhy na obrazovke (hostiteľ ich drží pre návrat na obrazovku).
    pub fn polozky(&self) -> &[SuhrnPolozky] {
        &self.polozky
    }

    /// **H172:** hostiteľ hľadá nové návrhy – „Hľadám…“ (staré návrhy ostanú, kým nepríde dávka).
    fn hladam(&mut self) {
        self.stav_nahodneho = StavNahodneho::Hladam;
        self.nahodne_nic = false;
    }

    /// **H172:** akcia „nové návrhy“ s aktuálnymi filtrami.
    fn navrhy(&mut self, dalsie: bool) -> AkciaS3 {
        self.hladam();
        let filtre = Box::new(self.nahodne.clone().unwrap_or_default());
        AkciaS3::NahodneNavrhy { filtre, dalsie }
    }

    /// Knižnica `zalozka` s triedením `triedenie` už pri prvej žiadosti (Zobraziť všetko pri „Novo pridané“ –
    /// F 7456956623).
    pub fn s_triedenim(st: StupnicaTv, zalozka: Zalozka, triedenie: Triedenie) -> KniznicaS3 {
        let mut k = KniznicaS3::nova(st, zalozka);
        if k.triedenie != triedenie {
            k.triedenie = triedenie;
            k.nova_ziadost();
        }
        k
    }

    /// Zameranie je v obsahu. Hostiteľ dá `false`, keď je zamerané ľavé menu – obsah sa potom kreslí bez rámika
    /// a akcentovej plochy zamerania (na obrazovke je len jedno zameranie, v menu – žiadosť A 7. 12., H53). Vracia,
    /// či sa stav zmenil (vtedy prekresliť celý obsah).
    pub fn nastav_aktivny(&mut self, aktivny: bool) -> bool {
        self.verzia = crate::domov::nova_verzia();
        let zmena = self.aktivny != aktivny;
        self.aktivny = aktivny;
        zmena
    }

    /// **H194 (vlastník 10. 12. 18:16 na 02 – „čo najmenej klikania“):** zameranie prišlo z ľavého menu (▶, OK na
    /// časti menu) – ide **do obsahu**: z hlavičky (Filtre, Ďalšie návrhy, meno zoznamu) na titul mriežky – prvý
    /// v zobrazenom rade (pri prvom otvorení prvý titul); v mriežke ostáva naposledy zameraný titul. Kým tituly
    /// nie sú (načítavajú sa), prvý sa zameria, keď prídu. Filtre sú ▲ z prvého radu. Hľadať: klávesnica ako doteraz.
    /// Vracia, či sa zameranie zmenilo.
    pub fn vstup_z_menu(&mut self) -> bool {
        // H207: Hľadať – s výsledkami (klávesnica skrytá) na prvý výsledok, inak do poľa s klávesnicou
        if self.zalozka == Zalozka::Hladat && self.panel.is_none() {
            if !self.klavesnica && !self.polozky.is_empty() && matches!(self.zona, ZonaKniznice::Hlavicka(_))
            {
                self.verzia = crate::domov::nova_verzia();
                self.zameraj_kartu(self.prvy_rad * self.roz.stlpcov);
                return true;
            }
            if self.klavesnica || !matches!(self.zona, ZonaKniznice::Hlavicka(_)) {
                return false;
            }
            self.verzia = crate::domov::nova_verzia();
            self.ukaz_klavesnicu();
            return true;
        }
        if self.zalozka == Zalozka::Hladat || self.panel.is_some() {
            return false;
        }
        if !matches!(self.zona, ZonaKniznice::Hlavicka(_)) {
            return false;
        }
        if self.polozky.is_empty() {
            self.do_mriezky = true;
            return false;
        }
        self.verzia = crate::domov::nova_verzia();
        let i = (self.prvy_rad * self.roz.stlpcov).min(self.polozky.len() - 1);
        self.zameraj_kartu(i);
        true
    }

    /// **H194:** krátke hlásenie v hlavičke (kľúč textu – „Pridané do Obľúbených“, „Nepodarilo sa …“), skúšky.
    pub fn hlasenie(&self) -> Option<&'static str> {
        self.hlasenie
    }

    /// **H497:** hlásenie preč (detail, na ktorý sa čakalo, prišiel).
    pub fn zrus_hlasenie(&mut self) {
        if self.hlasenie.take().is_some() {
            self.verzia = crate::domov::nova_verzia();
        }
    }

    /// H194: po ▶ z menu bez titulov – prvý titul, keď prišli (zameranie je ešte v hlavičke).
    fn zameraj_po_vstupe(&mut self) {
        if self.do_mriezky && matches!(self.zona, ZonaKniznice::Hlavicka(_)) && !self.polozky.is_empty() {
            self.zameraj_kartu(0);
        }
        if !self.polozky.is_empty() {
            self.do_mriezky = false;
        }
    }

    /// Ľavý okraj obsahu – za ľavým menu (`LaveMenu::sirka`); predvolene okraj bezpečnej plochy.
    pub fn nastav_lavy_okraj(&mut self, x: f32) {
        // rovnaký okraj: obraz aj verzia ostanú (hostiteľ ho volá po každej zmene obrazovky – F 7490904498)
        let x = x.max(self.stupnica.okraj_x());
        if x == self.lavy {
            return;
        }
        self.verzia = crate::domov::nova_verzia();
        self.lavy = x;
        self.rozloz();
        if let ZonaKniznice::Mriezka(i) = self.zona {
            self.zameraj_kartu(i);
        }
    }

    /// Triedenie (vpravo v hlavičke).
    pub fn triedenie(&self) -> Triedenie {
        self.triedenie
    }

    /// Opačný smer zoradenia (napr. pridané od najstaršieho).
    pub fn opacne(&self) -> bool {
        self.opacne
    }

    /// Zvolené filtre.
    pub fn filtre(&self) -> &FiltreKniznice {
        &self.filtre
    }

    /// Je otvorený panel zoradenia alebo filtrov (skúšky).
    pub fn panel_otvoreny(&self) -> bool {
        self.panel.is_some()
    }

    /// **13. 12.** (vlastník po skúške: „stlačím Späť a kurzor skočí na Filtre hore – nastaviť, aby som sa presunul
    /// do hlavného menu na položku, z ktorej som sa dostal do obrazovky, jedným kliknutím“): Späť v tomto stave patrí
    /// hostiteľovi – zameranie do ľavého menu na časť tejto knižnice. Nie pri otvorenom paneli, okne mazania
    /// a v Hľadať, kým je zameraná klávesnica alebo výsledky (tam Späť vedie najprv na pole hľadania).
    /// **Fronta C bod 1:** riadok nápovedy v hlavičke (Filmy, Seriály, tituly zoznamu a Obľúbené) podľa zóny
    /// zamerania: na karte skryté skratky (☰ obľúbené – KLÍČ H172, číslice skok na písmeno), na Filtroch OK. Pri
    /// paneli, Hľadaní a Náhodnom výbere (plná hlavička) riadok nie je.
    pub fn riadok_napovedy(&self) -> Vec<(Tlacidlo, &'static str)> {
        if self.panel.is_some()
            || self.okno_mazania.is_some()
            || self.rezim_nahodny
            || (self.zalozka == Zalozka::Hladat && self.zoznam.is_none())
        {
            return Vec::new();
        }
        // tituly vlastného zoznamu (Moje zoznamy) idú Späť na zoznamy, ostatné do ľavého menu (KLÍČ, 13. 12.)
        let spat = if self.zoznam.is_some() && !self.prvky_hlavicky().contains(&PrvokHlavicky::VymazatVsetko)
        {
            "napoveda.spat"
        } else {
            "napoveda.menu"
        };
        match self.zona {
            ZonaKniznice::Mriezka(_) => vec![
                (Tlacidlo::Ponuka, "napoveda.oblubene"),
                (Tlacidlo::Cislice, "napoveda.pismeno"),
                (Tlacidlo::Spat, spat),
            ],
            ZonaKniznice::Hlavicka(_) => vec![(Tlacidlo::Ok, "napoveda.otvorit"), (Tlacidlo::Spat, spat)],
            ZonaKniznice::Klavesnica(..) => Vec::new(),
        }
    }

    pub fn spat_do_menu(&self) -> bool {
        if self.panel.is_some() || self.okno_mazania.is_some() {
            return false;
        }
        if self.zalozka == Zalozka::Hladat && self.zoznam.is_none() && !self.je_nahodny() {
            return matches!(self.zona, ZonaKniznice::Hlavicka(_));
        }
        true
    }

    /// Žánre servera treba (raz, Filmy a Seriály) – hostiteľ ich zistí (`Klient::zanre`) a pošle
    /// [`UdalostKniznice::Zanre`].
    pub fn potrebne_zanre(&mut self) -> bool {
        if self.zanre_vyziadane || self.zoznam.is_some() || self.zalozka == Zalozka::Hladat {
            return false;
        }
        self.zanre_vyziadane = true;
        true
    }

    /// Nastavenie knižnice na uloženie (zoradenie a filtre) – hostiteľ ho uloží na kartu pre Filmy a Seriály zvlášť
    /// a pri ďalšom otvorení dá [`KniznicaS3::s_nastavenim`]. Riadok `v1;t=…;o=…;…`, hodnoty s `%`, `;`, `=`
    /// a riadiacimi znakmi zakódované ako `%XX`.
    pub fn nastavenie_kniznice(&self) -> String {
        let mut v = vec!["v1".to_string(), format!("t={}", self.triedenie.text_parametra())];
        if self.opacne {
            v.push("o=1".into());
        }
        self.filtre.na_casti(&mut v);
        v.join(";")
    }

    /// Knižnica `zalozka` s uloženým nastavením ([`KniznicaS3::nastavenie_kniznice`]); neznáma verzia alebo
    /// poškodený riadok = predvolené (pridané od najnovšieho, bez filtrov). H121: staré filtre (rok, rozlíšenie,
    /// HDR, Atmos) a neznáme časti sa vynechajú, ostatné platia.
    pub fn s_nastavenim(st: StupnicaTv, zalozka: Zalozka, nastavenie: &str) -> KniznicaS3 {
        let mut k = KniznicaS3::nova(st, zalozka);
        let mut casti = nastavenie.trim().split(';');
        if casti.next() != Some("v1") || zalozka == Zalozka::Hladat {
            return k;
        }
        for c in casti {
            let Some((kl, h)) = c.split_once('=') else { continue };
            let h = dekoduj(h);
            match kl {
                "t" => {
                    let triedenia =
                        [Triedenie::Pridane, Triedenie::Rok, Triedenie::Nazov, Triedenie::Hodnotenie];
                    if let Some(t) = triedenia.into_iter().find(|t| t.text_parametra() == h) {
                        k.triedenie = t;
                    }
                }
                "o" => k.opacne = h == "1",
                kl => {
                    k.filtre.z_casti(kl, h);
                }
            }
        }
        k.nova_ziadost();
        k
    }

    /// **Tituly zoznamu** (Moje zoznamy – A 7455961189): mriežka plagátov ako knižnica, v hlavičke meno zoznamu,
    /// bez záložiek, triedenia a hľadania. Žiadosť z [`KniznicaS3::potrebna_strana`] je tu len žetón strany
    /// (kurzor, limit) – hostiteľ pýta položky zoznamu [`KniznicaS3::zoznam`] a odpoveď pošle s tým istým žetónom.
    pub fn zoznamu(st: StupnicaTv, id: &str, meno: &str) -> KniznicaS3 {
        let mut k = KniznicaS3::nova(st, Zalozka::Filmy);
        let meno: String = meno.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        k.zoznam = Some((id.to_string(), meno.split_whitespace().collect::<Vec<_>>().join(" ")));
        k.zona = ZonaKniznice::Hlavicka(0);
        k.nova_ziadost();
        k
    }

    /// **H190:** tituly zoznamu sú Obľúbené (hostiteľ podľa druhu zoznamu) – odobratý titul zmizne, prázdny zoznam
    /// s radou „Pridáte ich tlačidlom Ponuka…“.
    pub fn nastav_zoznam_oblubenych(&mut self) {
        self.zoznam_oblubenych = true;
    }

    /// **H190:** je to zoznam Obľúbených ([`Self::nastav_zoznam_oblubenych`]).
    pub fn je_zoznam_oblubenych(&self) -> bool {
        self.zoznam_oblubenych
    }

    /// **H392 (vlastník 23. 12. 19:40):** tituly zoznamu sa ešte dopĺňajú (hostiteľ páruje verejný zoznam
    /// s knižnicou) – kým je zoznam úplne prázdny, mriežka ukáže „Načítavam…“ (ten istý text ako pri čakaní na
    /// server), inak „Nič sa nenašlo.“. Prekreslí sa len oblasť mriežky a len keď je prázdna a stav sa zmenil.
    pub fn nastav_doplna(&mut self, doplna: bool) -> AkciaS3 {
        if self.doplna == doplna {
            return AkciaS3::Nic;
        }
        self.verzia = crate::domov::nova_verzia();
        self.doplna = doplna;
        if self.polozky.is_empty() && self.zoznam.is_some() {
            AkciaS3::Prekresli(self.oblast_mriezky())
        } else {
            AkciaS3::Nic
        }
    }

    /// **H392:** tituly zoznamu sa ešte dopĺňajú ([`Self::nastav_doplna`]).
    pub fn doplna(&self) -> bool {
        self.doplna
    }

    /// **H248:** otvorené okno Vymazať všetko (potvrdenie alebo priebeh) – klávesy patria jemu (hostiteľ vtedy
    /// neotvára ľavé menu ani nemení Obľúbené Ponukou).
    pub fn okno_mazania(&self) -> Option<OknoMazania> {
        self.okno_mazania
    }

    /// **H248:** výsledok posledného mazania v hlavičke (do ďalšieho klávesu).
    pub fn vysledok_mazania(&self) -> Option<PriebehMazania> {
        self.vysledok_mazania
    }

    /// **H248:** počet v potvrdení – všetky Obľúbené na serveri (aj pozreté, ktoré obrazovka skrýva), aspoň tie na
    /// obrazovke.
    fn pocet_na_mazanie(&self) -> usize {
        self.vsetkych_v_zozname.unwrap_or(0).max(self.polozky.len())
    }

    /// **H248:** text výsledku mazania v jazyku `j` („Vymazané z Obľúbených: 37 · 3 sa nepodarilo“).
    pub fn text_vysledku_mazania(j: texty::Jazyk, p: &PriebehMazania) -> String {
        if p.nenacitane {
            return texty::text(j, "s3.oblubene.vymazat_nenacitane").into();
        }
        let mut t = texty::text_s(j, "s3.oblubene.vymazane", &[("n", &cislo(j, p.zmazane()))]);
        if p.chyby > 0 {
            t.push_str(" · ");
            t.push_str(&texty::text_s(j, "s3.oblubene.nepodarilo", &[("n", &cislo(j, p.chyby))]));
        }
        if p.zastavene {
            t = format!("{} · {t}", texty::text(j, "s3.oblubene.zastavene"));
        }
        t
    }

    /// **H248:** okno Vymazať všetko v strede obrazovky (body) – pevná výška na dva riadky otázky a dva riadky
    /// popisu, takže priebeh prekreslí len okno ([`Self::rozsah_okna`]).
    fn oblast_okna(&self) -> Obdlznik {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let w = r(960.0).min(st.sirka_plochy - 2.0 * st.okraj_x());
        let p = r(48.0);
        let (rn, rt) = (prvky_tv::rozstup_riadkov(st.nadpis), prvky_tv::rozstup_riadkov(st.text));
        let h = 2.0 * p + 2.0 * rn + r(16.0) + 2.0 * rt + r(32.0) + self.vyska_tlacidla_okna();
        Obdlznik::novy((st.sirka_plochy - w) / 2.0, ((H - h) / 2.0).max(st.okraj_y()), w, h)
    }

    fn vyska_tlacidla_okna(&self) -> f32 {
        let st = &self.stupnica;
        st.rozmer(72.0).max((HORE - DOLE) * st.text.velkost + st.rozmer(16.0))
    }

    /// **H248:** okno s rámikom zamerania tlačidla (prekreslenie pri priebehu a pohybe Nie / Áno).
    pub fn rozsah_okna(&self) -> Obdlznik {
        let o = self.oblast_okna();
        Obdlznik::novy(o.x - 16.0, o.y - 16.0, o.w + 32.0, o.h + 32.0)
    }

    /// **H248:** klávesy okna Vymazať všetko: ◀ ▶ Nie / Áno, OK, Späť (zavrie; počas mazania zastaví – vymazané
    /// ostanú vymazané). Ostatné klávesy nič.
    fn kluc_okna(&mut self, o: OknoMazania, k: Kluc) -> AkciaS3 {
        match (o, k) {
            (OknoMazania::Otazka { pocet, ano }, Kluc::Vlavo | Kluc::Vpravo) => {
                // Nie vľavo, Áno vpravo
                let nove = k == Kluc::Vpravo;
                if nove == ano {
                    return AkciaS3::Nic;
                }
                self.okno_mazania = Some(OknoMazania::Otazka { pocet, ano: nove });
                AkciaS3::Prekresli(self.rozsah_okna())
            }
            (OknoMazania::Otazka { pocet, ano: true }, Kluc::Ok) => {
                self.okno_mazania =
                    Some(OknoMazania::Priebeh { hotovo: 0, spolu: pocet, chyby: 0, zastavujem: false });
                AkciaS3::VymazOblubene(self.zoznam().unwrap_or_default().to_string())
            }
            (OknoMazania::Otazka { .. }, Kluc::Ok | Kluc::Spat) => {
                self.okno_mazania = None;
                self.cela()
            }
            (OknoMazania::Priebeh { hotovo, spolu, chyby, zastavujem: false }, Kluc::Spat) => {
                self.okno_mazania = Some(OknoMazania::Priebeh { hotovo, spolu, chyby, zastavujem: true });
                AkciaS3::ZastavMazanie
            }
            _ => AkciaS3::Nic,
        }
    }

    /// **H248:** okno Vymazať všetko – otázka s tlačidlami Nie a Áno, alebo priebeh s pásom (ako potvrdenie
    /// vypnutia na Domove: nepriehľadný panel nad stmaveným obrazom).
    fn kresli_okno_mazania(&self, k: &mut Kreslic, v: &Vzhlad, o: OknoMazania) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ok = self.oblast_okna();
        let p = r(48.0);
        let (rn, rt) = (prvky_tv::rozstup_riadkov(st.nadpis), prvky_tv::rozstup_riadkov(st.text));
        k.obdlznik(ok.x, ok.y, ok.w, ok.h, R_VELKE, t.plocha);
        k.ram_dnu(ok.x, ok.y, ok.w, ok.h, R_VELKE, 2.0, t.okraj_silny);
        let (nadpis, popis) = match o {
            OknoMazania::Otazka { pocet, .. } => (
                texty::text_s(
                    j,
                    "s3.oblubene.vymazat_otazka",
                    &[("n", &super::zoznamy::text_poctu(j, u32::try_from(pocet).unwrap_or(u32::MAX)))],
                ),
                texty::text(j, "s3.oblubene.vymazat_navod").to_string(),
            ),
            OknoMazania::Priebeh { hotovo, spolu, chyby, zastavujem } => {
                let kl = if zastavujem { "s3.oblubene.zastavujem" } else { "s3.oblubene.mazem" };
                let n = texty::text_s(j, kl, &[("i", &cislo(j, hotovo)), ("n", &cislo(j, spolu))]);
                let spat = texty::text(j, "s3.oblubene.mazem_spat");
                let popis = if chyby > 0 {
                    let c = texty::text_s(j, "s3.oblubene.nepodarilo", &[("n", &cislo(j, chyby))]);
                    format!("{c} · {spat}")
                } else {
                    spat.to_string()
                };
                (n, popis)
            }
        };
        let otazka = prvky_tv::zalom(k, &nadpis, ok.w - 2.0 * p, st.nadpis);
        let mut z = ok.y + p + HORE * st.nadpis.velkost;
        for riadok in otazka.iter().take(2) {
            k.text(riadok, ok.x + p, z, st.nadpis, t.text);
            z += rn;
        }
        let z0 = ok.y + p + 2.0 * rn + r(16.0) + HORE * st.text.velkost;
        for (i, riadok) in prvky_tv::zalom(k, &popis, ok.w - 2.0 * p, st.text).iter().take(2).enumerate() {
            k.text(riadok, ok.x + p, z0 + i as f32 * rt, st.text, t.text_druhy);
        }
        let th = self.vyska_tlacidla_okna();
        let ty = ok.y + ok.h - p - th;
        match o {
            OknoMazania::Otazka { ano, .. } => {
                // Nie (predvolené) vľavo, Áno vpravo
                let mut tx = ok.x + p;
                for (i, kl) in ["s3.oblubene.nie", "s3.oblubene.ano"].iter().enumerate() {
                    let s = texty::text(j, kl);
                    let tw = k.sirka(s, st.text) + r(64.0);
                    let zamerany = (i == 1) == ano;
                    let fill =
                        if zamerany { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
                    k.obdlznik(tx, ty, tw, th, th / 2.0, fill);
                    k.text_v_strede(s, tx, tw, zakladna_v_strede(ty, th, st.text), st.text, t.text);
                    if zamerany {
                        prvky_tv::zameranie(k, t, tx, ty, tw, th, th / 2.0);
                    }
                    tx += tw + r(24.0);
                }
            }
            OknoMazania::Priebeh { hotovo, spolu, .. } => {
                // pás priebehu na výšku tlačidiel (stred)
                let ph = r(12.0);
                let (px, py, pw) = (ok.x + p, ty + (th - ph) / 2.0, ok.w - 2.0 * p);
                k.obdlznik(px, py, pw, ph, ph / 2.0, t.plocha_vyssia);
                let podiel = if spolu == 0 { 0.0 } else { (hotovo as f32 / spolu as f32).clamp(0.0, 1.0) };
                if podiel > 0.0 {
                    k.obdlznik(px, py, (pw * podiel).max(ph), ph, ph / 2.0, t.akcent);
                }
            }
        }
    }

    /// **H248:** „Vymazať všetko“ vpravo v hornom riadku Obľúbených (šírka podľa textu v jazyku `j`).
    fn tlacidlo_vymazat(&self, k: &Kreslic, j: texty::Jazyk) -> Obdlznik {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let ik = (st.text.velkost * 0.8).round();
        let w =
            r(24.0) + ik + r(12.0) + k.sirka(texty::text(j, "s3.oblubene.vymazat_vsetko"), st.text) + r(24.0);
        Obdlznik::novy(pravy(st) - w, ro.hlavicka_y, w, ro.hlavicka_h)
    }

    /// **H190 D1, D4:** stav Obľúbených titulu `id` sa zmenil (potvrdil server – Ponuka na karte, detail, iná
    /// obrazovka): karta dostane alebo stratí ★; v zozname Obľúbených odobratý titul zmizne a zameranie ostane na
    /// susednej karte (pri poslednej na predošlej) bez nového načítania. Titul tu nie je = nič.
    pub fn nastav_oblubene(&mut self, id: &str, oblubene: bool) -> AkciaS3 {
        let Some(i) = self.polozky.iter().position(|p| p.id == id) else { return AkciaS3::Nic };
        if self.zoznam_oblubenych && !oblubene {
            self.verzia = crate::domov::nova_verzia();
            self.polozky.remove(i);
            if let ZonaKniznice::Mriezka(z) = self.zona {
                if self.polozky.is_empty() {
                    self.zona = ZonaKniznice::Hlavicka(0);
                    self.prvy_rad = 0;
                } else {
                    let z = if z > i { z - 1 } else { z };
                    self.zameraj_kartu(z.min(self.polozky.len() - 1));
                }
            }
            return self.cela();
        }
        if self.polozky[i].pouzivatel.oblubene == oblubene {
            return AkciaS3::Nic;
        }
        self.verzia = crate::domov::nova_verzia();
        self.polozky[i].pouzivatel.oblubene = oblubene;
        AkciaS3::Prekresli(self.rozsah_karty(i))
    }

    /// Identifikátor zoznamu (len pri titulov zoznamu).
    pub fn zoznam(&self) -> Option<&str> {
        self.zoznam.as_ref().map(|z| z.0.as_str())
    }

    /// **H194:** meno zoznamu v hlavičke (tituly zoznamu) – hostiteľ ho načíta znova s tým istým menom.
    pub fn meno_zoznamu(&self) -> Option<&str> {
        self.zoznam.as_ref().map(|z| z.1.as_str())
    }

    /// Mriežka plagátov: (stĺpcov, celých radov na obrazovke) – skúšky hustoty.
    pub fn rozmer_mriezky(&self) -> (usize, usize) {
        let ro = &self.roz;
        let medzi = ro.rad_h - ro.karta_h;
        (ro.stlpcov, (((ro.mriezka.h + medzi * 0.5) / ro.rad_h).floor() as usize).max(1))
    }

    pub fn zalozka(&self) -> Zalozka {
        self.zalozka
    }

    pub fn zameranie(&self) -> ZonaKniznice {
        self.zona
    }

    pub fn hladany_text(&self) -> &str {
        &self.hladaj
    }

    /// Počet načítaných položiek.
    pub fn pocet(&self) -> usize {
        self.polozky.len()
    }

    /// Prvky hlavičky vpravo: „Filtre:“ (len Filmy a Seriály; Hľadať a tituly zoznamu majú len nadpis – Filmy,
    /// Seriály a Hľadať prepína ľavé menu; H121: náhodný výber je v ľavom menu).
    fn prvky_hlavicky(&self) -> Vec<PrvokHlavicky> {
        if self.rezim_nahodny {
            return vec![
                PrvokHlavicky::MojeFiltre,
                PrvokHlavicky::Dalsie,
                PrvokHlavicky::Filtre,
                PrvokHlavicky::Vymazat,
            ];
        }
        if self.zoznam.is_some() {
            // H248: Obľúbené s titulmi – „Vymazať všetko“ vpravo
            if self.zoznam_oblubenych && !self.polozky.is_empty() {
                return vec![PrvokHlavicky::VymazatVsetko];
            }
            return Vec::new();
        }
        // H207: Hľadať – pole a tlačidlo Hľadať
        if self.zalozka == Zalozka::Hladat {
            return vec![PrvokHlavicky::Pole, PrvokHlavicky::Hladaj];
        }
        vec![PrvokHlavicky::Filtre]
    }

    /// **H207:** jazyk rozhrania (hostiteľ) – zoznam Krajina pôvodu je podľa abecedy v ňom.
    pub fn nastav_jazyk(&mut self, j: texty::Jazyk) {
        if self.jazyk != j {
            self.verzia = crate::domov::nova_verzia();
            self.jazyk = j;
        }
    }

    /// **H207 (vlastník 10. 12. 18:40–18:41):** poradie zoznamu Krajina pôvodu – úplne hore najčastejšie pozerané
    /// (štatistika krabičky), potom pevné ([`PEVNE_KRAJINY`]), potom všetky ostatné z tabuľky ISO 3166-1 podľa abecedy
    /// v jazyku rozhrania a nakoniec krajiny zo servera či zvolené, ktoré tabuľka nepozná. Vráti hodnoty (kódy)
    /// a počet pozeraných a pevných (čiary v zozname, skok na písmeno len v abecednej časti).
    fn poradie_krajin(&self) -> (Vec<String>, usize, usize) {
        let mut v: Vec<String> = Vec::new();
        let pridaj = |v: &mut Vec<String>, h: String| {
            if !h.is_empty() && !v.iter().any(|x| x.eq_ignore_ascii_case(&h)) {
                v.push(h);
            }
        };
        for k in self.krajiny_pozerane.iter().take(NAJVIAC_POZERANYCH_KRAJIN) {
            pridaj(&mut v, kod_krajiny(k));
        }
        let pozerane = v.len();
        for k in PEVNE_KRAJINY {
            pridaj(&mut v, k.to_string());
        }
        // H217: „Krajina neznáma“ (tituly bez údaja o krajine) hneď za pevnými – nie v abecede
        pridaj(&mut v, orchidea_lokalizacia::krajiny::NEZNAMA.to_string());
        let pevne = v.len() - pozerane;
        let kluc = |m: &str| (m.chars().map(crate::zoznam::zaklad).collect::<String>(), m.to_string());
        let mut ostatne: Vec<(String, String)> = orchidea_lokalizacia::krajiny::KRAJINY
            .iter()
            .filter(|k| !v.iter().any(|x| x == k.kod))
            .map(|k| (k.kod.to_string(), k.meno(self.jazyk).to_string()))
            .collect();
        ostatne.sort_by_key(|(_, m)| kluc(m));
        for (k, _) in ostatne {
            v.push(k);
        }
        let zvolene = self.nahodne.as_ref().map(|f| f.krajiny.clone()).unwrap_or_default();
        let mut nezname: Vec<String> = self
            .krajiny_pozname()
            .into_iter()
            .chain(zvolene)
            .map(|h| kod_krajiny(&h))
            .filter(|h| orchidea_lokalizacia::krajiny::krajina(h).is_none())
            .collect();
        nezname.sort_by_key(|m| kluc(m));
        for h in nezname {
            pridaj(&mut v, h);
        }
        (v, pozerane, pevne)
    }

    /// **H207:** zoznam Krajina pôvodu (skúšky): mená v jazyku `j` v poradí na obrazovke (bez „Všetky“).
    pub fn zoznam_krajin(&self, j: texty::Jazyk) -> Vec<String> {
        self.poradie_krajin().0.iter().map(|k| meno_krajiny(j, k)).collect()
    }

    /// **H207:** klávesnica hľadania je na obrazovke (skúšky).
    pub fn klavesnica_vidno(&self) -> bool {
        self.klavesnica
    }

    /// **H207:** vstup do poľa hľadania – klávesnica sa ukáže, zameranie na prvom klávese.
    fn ukaz_klavesnicu(&mut self) {
        self.klavesnica = true;
        // H411: klávesnica vždy začína písmenami, kurzor na konci textu
        self.strana_klav = StranaKlavesnice::Pismena;
        self.kurzor_textu = self.hladaj.chars().count();
        self.rozloz();
        self.zona = ZonaKniznice::Klavesnica(0, 0);
        self.ciel_klav = 0;
        self.prvy_rad = 0;
    }

    /// **H207 (vlastník 10. 12. 18:47):** vyhľadať – klávesnica zmizne, výsledky cez celú šírku, zameranie na prvý
    /// výsledok (keď ešte nie sú, prvý po príchode); prázdny text = vstup do poľa (klávesnica).
    fn vyhladaj(&mut self) -> AkciaS3 {
        if self.hladaj.trim().is_empty() {
            self.ukaz_klavesnicu();
            return self.cela();
        }
        self.klavesnica = false;
        self.upravene = false;
        self.rozloz();
        if self.polozky.is_empty() {
            self.zona = ZonaKniznice::Hlavicka(0);
            self.do_mriezky = true;
        } else {
            self.prvy_rad = 0;
            self.zameraj_kartu(0);
        }
        self.cela()
    }

    /// **H121:** riadky zoznamu Filtre ([`VOLBY`]) – Krajina pôvodu len keď sú krajiny známe alebo je zvolená.
    fn volby(&self) -> Vec<VolbaKniznice> {
        VOLBY
            .iter()
            .copied()
            .filter(|v| *v != VolbaKniznice::Filter(Filter::Krajina) || self.krajina_viditelna(&self.filtre))
            .collect()
    }

    /// **H172:** riadky panela náhodného výberu – Druh, Žáner, Krajina pôvodu (len keď sú krajiny známe alebo
    /// zvolené), Jazyk zvuku, Jazyk titulkov, Počet návrhov; za nimi riadok „Zobraziť návrhy“.
    fn riadky_nahodneho(&self) -> Vec<RiadokNahodneho> {
        // H207: Krajina pôvodu vždy (vlastná tabuľka ISO 3166-1 – nečaká na krajiny zo servera)
        let krajina = true;
        [
            RiadokNahodneho::Druh,
            RiadokNahodneho::Zaner,
            RiadokNahodneho::Krajina,
            RiadokNahodneho::JazykOriginalu,
            RiadokNahodneho::JazykZvuku,
            RiadokNahodneho::JazykTitulkov,
            RiadokNahodneho::Pocet,
        ]
        .into_iter()
        .filter(|r| *r != RiadokNahodneho::Krajina || krajina)
        .collect()
    }

    /// **H172:** možnosti riadku `r` náhodného výberu: (hodnota alebo `None` pre „Všetky“, text, zvolená). Žáner
    /// a krajina zo servera (zvolená, ktorú server už nedáva, ostane – dá sa zrušiť), jazyky zo zoznamu nastavení.
    fn moznosti_nahodneho(&self, j: texty::Jazyk, r: RiadokNahodneho) -> Vec<(Option<String>, String, bool)> {
        let f = self.nahodne.clone().unwrap_or_default();
        match r {
            RiadokNahodneho::Druh => DruhNahodneho::VSETKY
                .iter()
                .map(|d| (None, texty::text(j, d.kluc()).to_string(), *d == f.druh))
                .collect(),
            RiadokNahodneho::Pocet => {
                (1..=NAJVIAC_NAVRHOV).map(|n| (None, n.to_string(), n == f.pocet)).collect()
            }
            r => {
                let mut zvolene = f.hodnoty_riadku(r).cloned().unwrap_or_default();
                if r == RiadokNahodneho::Krajina {
                    // H207: krajiny ako kódy ISO 3166-1 (staré uložené mená sa prevedú)
                    zvolene = zvolene.iter().map(|h| kod_krajiny(h)).collect();
                }
                let mut hodnoty: Vec<String> = match r {
                    RiadokNahodneho::Zaner => self.zanre.clone().unwrap_or_default(),
                    RiadokNahodneho::Krajina => self.poradie_krajin().0,
                    // H411: jazyky originálu – kórejčina, japončina, čínština hore
                    RiadokNahodneho::JazykOriginalu => {
                        super::nahodny::JAZYKY_ORIGINALU.iter().map(|x| x.to_string()).collect()
                    }
                    _ => super::nastavenia::JAZYKY.iter().map(|x| x.to_string()).collect(),
                };
                for z in &zvolene {
                    if !hodnoty.contains(z) {
                        hodnoty.push(z.clone());
                    }
                }
                let mut v =
                    vec![(None, texty::text(j, "s3.nahodny.vsetky_zrusit").to_string(), zvolene.is_empty())];
                v.extend(hodnoty.into_iter().map(|h| {
                    let zvolena = zvolene.contains(&h);
                    (Some(h.clone()), FiltreNahodneho::meno_hodnoty(j, r, &h), zvolena)
                }));
                v
            }
        }
    }

    fn krajina_viditelna(&self, f: &FiltreKniznice) -> bool {
        f.krajina.is_some() || !self.krajiny_pozname().is_empty()
    }

    /// **H121:** krajiny pôvodu – od hostiteľa a z načítaných titulov, zoradené podľa abecedy (bez veľkosti písmen
    /// a diakritiky).
    fn krajiny_pozname(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for k in self.krajiny.iter().chain(self.polozky.iter().flat_map(|p| p.krajiny.iter())) {
            let k = k.trim();
            if !k.is_empty() && !v.iter().any(|x| x.eq_ignore_ascii_case(k)) {
                v.push(k.to_string());
            }
        }
        // podľa abecedy bez diakritiky (Česko pred Slovenskom), potom presne
        v.sort_by_key(|a| (a.chars().map(crate::zoznam::zaklad).collect::<String>(), a.clone()));
        v
    }

    /// **H121, H172:** otvorí panel filtrov náhodného výberu (ľavé menu – Filtre pod Náhodným výberom, tlačidlo
    /// Filtre) – len na obrazovke Náhodný výber ([`Self::nahodneho`]).
    pub fn otvor_filtre_nahodneho(&mut self) -> AkciaS3 {
        if !self.rezim_nahodny {
            return AkciaS3::Nic;
        }
        self.verzia = crate::domov::nova_verzia();
        self.nahodne_pri_otvoreni = self.nahodne.clone();
        self.panel = Some(Panel::Nahodne(0));
        self.cela()
    }

    /// **H172b:** hlavné tlačidlo hlavičky – v Náhodnom výbere Ďalšie návrhy (vľavo od neho je Moje filtre).
    fn hlavne_v_hlavicke(&self) -> ZonaKniznice {
        ZonaKniznice::Hlavicka(usize::from(self.rezim_nahodny))
    }

    /// **H172b:** zvolená šablóna – tá, ktorej filtre sú práve na obrazovke (meno v tlačidle Moje filtre).
    pub fn zvolena_sablona(&self) -> Option<&SablonaFiltrov> {
        let f = self.nahodne.as_ref()?;
        self.sablony.iter().find(|s| &s.filtre == f)
    }

    /// **H172b:** šablóny filtrov od hostiteľa (skúšky).
    pub fn sablony(&self) -> &[SablonaFiltrov] {
        &self.sablony
    }

    /// **H172b (vlastník 10. 12. 19:05):** Vymazať filtre – všetky filtre preč (počet návrhov ostáva), obrazovka
    /// prázdna (žiadny film), kým vlastník nezvolí filter, šablónu alebo Ďalšie návrhy. Hostiteľ filtre uloží.
    pub fn vymaz_filtre(&mut self) -> AkciaS3 {
        if !self.rezim_nahodny {
            return AkciaS3::Nic;
        }
        self.verzia = crate::domov::nova_verzia();
        let pocet = self.nahodne.as_ref().map_or(super::nahodny::PREDVOLENE_NAVRHOV, |f| f.pocet);
        self.nahodne = Some(FiltreNahodneho { pocet, ..Default::default() });
        self.nahodne_pri_otvoreni = None;
        self.panel = None;
        self.polozky.clear();
        self.prvy_rad = 0;
        self.stav_nahodneho = StavNahodneho::Vymazane;
        if let ZonaKniznice::Mriezka(_) = self.zona {
            self.zona = ZonaKniznice::Hlavicka(3);
        }
        self.cela()
    }

    /// **H172b:** otvorí Moje filtre (zameraná zvolená šablóna, inak prvý riadok).
    pub fn otvor_moje_filtre(&mut self) -> AkciaS3 {
        if !self.rezim_nahodny {
            return AkciaS3::Nic;
        }
        self.verzia = crate::domov::nova_verzia();
        let f = self.nahodne.clone();
        let z = self.sablony.iter().position(|s| Some(&s.filtre) == f.as_ref()).unwrap_or(0);
        self.panel = Some(Panel::MojeFiltre(z));
        self.cela()
    }

    /// **H121:** filtre náhodného výberu na uloženie (`Some` po [`Self::otvor_filtre_nahodneho`]).
    pub fn nastavenie_nahodneho(&self) -> Option<String> {
        self.nahodne.as_ref().map(FiltreNahodneho::nastavenie)
    }

    /// **H121:** otvorený panel je panel filtrov náhodného výberu (skúšky).
    pub fn panel_nahodneho(&self) -> bool {
        matches!(self.panel, Some(Panel::Nahodne(_) | Panel::MoznostiNahodne(..)))
    }

    /// **H121:** text hlavičky za „Filtre:“ – zoradenie a zapnuté filtre („Pridané – najnovšie, Žáner – Akčný“).
    pub fn text_filtrov(&self, j: texty::Jazyk) -> String {
        let mut v = vec![texty::text(j, self.triedenie.kluc(self.opacne)).to_string()];
        for f in Filter::VSETKY {
            if let Some(h) = self.filtre.hodnota(f) {
                v.push(format!("{} – {}", texty::text(j, f.kluc()), Self::meno_hodnoty(j, f, h)));
            }
        }
        v.join(", ")
    }

    /// Meno hodnoty filtra na obrazovke (jazyk menom, ostatné ako sú).
    fn meno_hodnoty(j: texty::Jazyk, f: Filter, h: &str) -> String {
        match f {
            Filter::JazykZvuku | Filter::JazykTitulkov | Filter::JazykOriginalu => super::meno_jazyka(j, h),
            Filter::Krajina => meno_krajiny(j, h),
            _ => h.to_string(),
        }
    }

    fn rozloz(&mut self) {
        let st = self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let (hlavicka_y, hlavicka_h) = hlavicka(&st);
        // H181 D3: Náhodný výber – pod hlavičkou dva riadky zhrnutia filtrov (miesto stále – mriežka neskáče)
        let zhrnutie_h = if self.rezim_nahodny && self.zoznam.is_none() {
            r(8.0) + 2.0 * riadok_zhrnutia(&st)
        } else {
            0.0
        };
        let hore = hlavicka_y + hlavicka_h + zhrnutie_h + r(32.0);
        let dole = H - st.akcia_y();
        let nic = Obdlznik::novy(0.0, 0.0, 0.0, 0.0);
        let (pole, tlacidlo, klav, klaves, klaves_mg, klaves_odstup, x0) = if self.zalozka == Zalozka::Hladat
        {
            // H207: v hlavičke nadpis, pole a tlačidlo Hľadať – šírky podľa najširšieho jazyka (prepnutie jazyka nič
            // neposunie)
            let km = Kreslic::novy(1.0, 1.0, 1.0, 0);
            let najsirsi = |kl: &str, rez: Rez| {
                texty::Jazyk::VSETKY.iter().map(|j| km.sirka(texty::text(*j, kl), rez)).fold(0.0, f32::max)
            };
            let nadpis_w = najsirsi("s3.kniznica.hladat", st.nadpis).ceil();
            let tl_w = (najsirsi("s3.kniznica.hladat_tlacidlo", st.text) + 2.0 * r(28.0)).ceil();
            let tlacidlo = Obdlznik::novy(pravy(&st) - tl_w, hlavicka_y, tl_w, hlavicka_h);
            let px = self.lavy + nadpis_w + r(28.0);
            let pole = Obdlznik::novy(px, hlavicka_y, (tlacidlo.x - r(16.0) - px).max(r(160.0)), hlavicka_h);
            let rady = RADOV_KLAVESNICE;
            // kláves: štvorec r(64), pri veľkom písme menší, ale aspoň na popis s dolným ťahom; keď sa ani tak
            // nezmestí, užšie medzery
            let najmenej = st.popis.velkost * (1.0 - 2.0 * DOLE) + r(8.0);
            let mut vysledok = None;
            for (g_hore, mg) in [(r(32.0), r(8.0)), (r(16.0), r(4.0))] {
                let h0 = hlavicka_y + hlavicka_h + g_hore;
                let najviac_h = (dole - h0 - (rady - 1) as f32 * mg) / rady as f32;
                vysledok = Some((h0, mg, r(64.0).min(najviac_h).max(najmenej)));
                if najviac_h >= najmenej {
                    break;
                }
            }
            let (h0, mg, kh) = vysledok.expect("aspoň jedna možnosť");
            // H411: desať stĺpcov – klávesnica najviac 3/5 plochy vedľa menu (výsledky ostanú vedľa nej)
            let najsirsi_kw = ((pravy(&st) - self.lavy) * 0.6 - (STLPCOV_KLAVESNICE - 1) as f32 * mg)
                / STLPCOV_KLAVESNICE as f32;
            let kw = r(64.0).max(kh).min(najsirsi_kw).max(najmenej);
            let w = STLPCOV_KLAVESNICE as f32 * kw + (STLPCOV_KLAVESNICE - 1) as f32 * mg;
            let x0 = if self.klavesnica { self.lavy + w + r(48.0) } else { self.lavy };
            (pole, tlacidlo, (self.lavy, h0), (kw, kh), mg, 0.0, x0)
        } else {
            (nic, nic, (0.0, 0.0), (0.0, 0.0), 0.0, 0.0, self.lavy)
        };
        let mriezka = obdlznik_mriezky(&st, x0, hore);
        let MriezkaPlagatov { stlpcov, karta_w, karta_h, stlpec_w, rad_h } = mriezka_plagatov(&st, mriezka);
        self.roz = Rozlozenie {
            hlavicka_y,
            hlavicka_h,
            zhrnutie_h,
            pole,
            tlacidlo,
            klav,
            klaves,
            klaves_mg,
            klaves_odstup,
            mriezka,
            stlpcov,
            karta_w,
            karta_h,
            stlpec_w,
            rad_h,
        };
    }

    /// Mriežka so zväčšením a rámikom zameranej karty, naznačeným radom až po spodok obrazovky a posuvníkom.
    fn oblast_mriezky(&self) -> Obdlznik {
        let m = self.roz.mriezka;
        let d = 24.0;
        Obdlznik::novy(m.x - d, m.y - d, pravy(&self.stupnica) - m.x + 2.0 * d, H - (m.y - d))
    }

    /// Radov celých na obrazovke.
    fn radov_na_obrazovke(&self) -> usize {
        ((self.roz.mriezka.h / self.roz.rad_h).floor() as usize).max(1)
    }

    /// Karta (plagát) položky `i` na obrazovke (bez zväčšenia) – v strede svojho stĺpca ([`Self::stlpec`]).
    fn karta(&self, i: usize) -> Obdlznik {
        let ro = &self.roz;
        let s = self.stlpec(i);
        Obdlznik::novy((s.x + (s.w - ro.karta_w) / 2.0).round(), s.y, ro.karta_w, ro.karta_h)
    }

    /// H116: stĺpec položky `i` – šírka pre názov pod plagátom (výška ako plagát).
    fn stlpec(&self, i: usize) -> Obdlznik {
        let ro = &self.roz;
        let (rad, s) = (i / ro.stlpcov, i % ro.stlpcov);
        let g = medzera(&self.stupnica);
        let y = ro.mriezka.y + (rad as f32 - self.prvy_rad as f32) * ro.rad_h + ro.karta_h * 0.025 + 12.0;
        Obdlznik::novy(ro.mriezka.x + s as f32 * (ro.stlpec_w + g), y, ro.stlpec_w, ro.karta_h)
    }

    /// Rozsah karty s rámikom, zväčšením a textami (v celom stĺpci).
    fn rozsah_karty(&self, i: usize) -> Obdlznik {
        let o = self.stlpec(i);
        let d = 56.0;
        Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, self.roz.rad_h + 2.0 * d)
    }

    /// Kláves (rad, stĺpec) na obrazovke; **H411:** v dolnom rade celý kláves, ktorý stĺpec pokrýva (medzera cez dva
    /// stĺpce).
    pub fn klaves(&self, rad: usize, s: usize) -> Option<Obdlznik> {
        self.klavesa(rad, s)?;
        let ro = &self.roz;
        let (kw, kh) = ro.klaves;
        let mg = ro.klaves_mg;
        let (x0, y0) = ro.klav;
        let y = y0 + ro.klaves_odstup + rad as f32 * (kh + mg);
        let (od, n) = rozpatie(rad, s);
        let w = n as f32 * kw + (n as f32 - 1.0) * mg;
        Some(Obdlznik::novy(x0 + od as f32 * (kw + mg), y, w, kh))
    }

    /// **H411:** strana klávesnice hľadania (skúšky).
    pub fn strana_klavesnice(&self) -> StranaKlavesnice {
        self.strana_klav
    }

    /// **H411:** kurzor v hľadanom texte – znakov pred ním (skúšky).
    pub fn kurzor_textu(&self) -> usize {
        self.kurzor_textu.min(self.hladaj.chars().count())
    }

    /// **H411:** kláves na (rad, stĺpec) – strana klávesnice a rozloženie (**H420:** zvolené rozloženie klávesnice –
    /// EN = QWERTY, SK a CZ = QWERTZ; spoločné s USB klávesnicou).
    fn klavesa(&self, rad: usize, s: usize) -> Option<Klavesa> {
        let rady = self.rady_klav();
        let r = rady.get(rad)?;
        crate::pisanie::klaves_v_stlpci(r, s).map(|k| r[k.0].0)
    }

    /// **H437:** rady klávesnice – strana a usporiadanie (QWERTZ/QWERTY podľa rozloženia, abecedná podľa voľby).
    fn rady_klav(&self) -> Vec<crate::pisanie::Rad> {
        rady_klavesnice(self.strana_klav, crate::pisanie::usporiadanie(self.jazyk))
    }

    /// **H437:** slovník titulov na prediktívne písanie (skúšky).
    pub fn slovnik(&self) -> &crate::pisanie::Slovnik {
        &self.slovnik
    }

    /// **H420:** aktívne rozloženie klávesnice (skratka na medzerníku – skúšky).
    pub fn rozlozenie_klavesnice(&self) -> orchidea_lokalizacia::klavesnica::Rozlozenie {
        crate::klavesnica::rozlozenie(self.jazyk)
    }

    /// **H420:** rozloženie sa zmenilo (🌐, ľavý Alt + Shift) – prekreslí sa klávesnica, ak je na obrazovke.
    fn prekresli_rozlozenie(&mut self) -> AkciaS3 {
        if !(self.zalozka == Zalozka::Hladat && self.klavesnica) {
            return AkciaS3::Nic;
        }
        self.verzia = crate::domov::nova_verzia();
        AkciaS3::Prekresli(self.oblast_klavesnice())
    }

    /// **H207:** pole hľadania v hlavičke (skúšky, myš).
    pub fn pole_hladania(&self) -> Obdlznik {
        self.roz.pole
    }

    /// **H207:** tlačidlo Hľadať v hlavičke (skúšky, myš).
    pub fn tlacidlo_hladania(&self) -> Obdlznik {
        self.roz.tlacidlo
    }

    /// **H207:** kláves s rámikom zamerania (prekreslenie pri pohybe len dvoch klávesov).
    fn rozsah_klavesu(&self, rad: usize, s: usize) -> Obdlznik {
        let o = self.klaves(rad, s).unwrap_or(self.oblast_klavesnice());
        Obdlznik::novy(o.x - 12.0, o.y - 12.0, o.w + 24.0, o.h + 24.0)
    }

    fn pas_hlavicky(&self) -> Obdlznik {
        Obdlznik::novy(
            0.0,
            self.roz.hlavicka_y - 16.0,
            self.stupnica.sirka_plochy,
            self.roz.hlavicka_h + self.roz.zhrnutie_h + 32.0,
        )
    }

    /// H207: klávesnica pod hlavičkou (pole je v hlavičke).
    fn oblast_klavesnice(&self) -> Obdlznik {
        let ro = &self.roz;
        let (kw, kh) = ro.klaves;
        let w = STLPCOV_KLAVESNICE as f32 * kw + (STLPCOV_KLAVESNICE - 1) as f32 * ro.klaves_mg;
        let rady = RADOV_KLAVESNICE as f32;
        let h = rady * kh + (rady - 1.0) * ro.klaves_mg;
        Obdlznik::novy(ro.klav.0 - 16.0, ro.klav.1 - 16.0, w + 32.0, h + 32.0)
    }

    fn cela(&self) -> AkciaS3 {
        AkciaS3::Prekresli(Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, H))
    }

    /// **H392:** mriežka od radu `rad` (na obrazovke) po spodok obrazovky – karty s rámikom a textami.
    fn rozsah_od_radu(&self, rad: usize) -> Obdlznik {
        let m = self.oblast_mriezky();
        let y = (self.stlpec(rad * self.roz.stlpcov.max(1)).y - 56.0).max(m.y);
        Obdlznik::novy(m.x, y, m.w, (m.y + m.h - y).max(1.0))
    }

    /// **H392:** posuvník vpravo od mriežky (celá výška mriežky).
    fn rozsah_posuvnika(&self) -> Obdlznik {
        let w = self.stupnica.rozmer(prvky_tv::SIRKA_POSUVNIKA);
        let m = self.roz.mriezka;
        Obdlznik::novy(pravy(&self.stupnica) - w - 4.0, m.y - 4.0, w + 8.0, m.h + 8.0)
    }

    /// **H392 – novšie tituly zoznamu od hostiteľa** ([`UdalostKniznice::Obnova`]): nahradia doterajšie bez straty
    /// zamerania – zameraný titul (podľa id) ostane zameraný a na tom istom rade obrazovky (mriežka sa posunie len
    /// o toľko, o koľko sa titul posunul); zmizol → zameranie na tom istom mieste. Prekreslí sa len zmena: od prvej
    /// zmenenej karty po spodok (zmena mimo obrazovky – len posuvník, žiadna – nič). Kým čaká strana (prvá odpoveď
    /// ešte nebola), nič – príde s novšími titulmi.
    fn obnov_tituly(&mut self, s: StranaPoloziek) -> AkciaS3 {
        if self.zoznam.is_none() || self.rezim_nahodny || self.caka.is_some() || self.pripravena.is_some() {
            return AkciaS3::Nic;
        }
        let nove = s.polozky;
        if nove == self.polozky && self.kurzor == s.dalsi_kurzor {
            return AkciaS3::Nic;
        }
        let n = self.roz.stlpcov.max(1);
        let prvy_zmeneny = self
            .polozky
            .iter()
            .zip(&nove)
            .position(|(a, b)| a != b)
            .unwrap_or(self.polozky.len().min(nove.len()));
        let radov_pred = self.polozky.len().div_ceil(n) + usize::from(self.kurzor.is_some());
        let prvy_rad_pred = self.prvy_rad;
        let zamerane = match self.zona {
            ZonaKniznice::Mriezka(i) => Some((i, self.polozky.get(i).map(|p| p.id.clone()))),
            _ => None,
        };
        let v_mriezke_pred = zamerane.is_some();
        self.polozky = nove;
        self.koniec = s.dalsi_kurzor.is_none();
        self.kurzor = s.dalsi_kurzor;
        match zamerane {
            Some(_) if self.polozky.is_empty() => {
                self.zona = ZonaKniznice::Hlavicka(0);
                self.prvy_rad = 0;
            }
            Some((i, id)) => {
                let j = id
                    .and_then(|id| self.polozky.iter().position(|p| p.id == id))
                    .unwrap_or_else(|| i.min(self.polozky.len() - 1));
                // ten istý rad obrazovky – mriežka sa posunie o toľko radov, o koľko sa zameraný titul posunul
                if j / n != i / n {
                    self.prvy_rad = (self.prvy_rad + j / n).saturating_sub(i / n);
                }
                self.zameraj_kartu(j);
            }
            // tituly zoznamu nemajú hlavičku na zameranie – prvá karta (ako pri strane)
            None if matches!(self.zona, ZonaKniznice::Hlavicka(_)) && !self.polozky.is_empty() => {
                self.zameraj_kartu(0)
            }
            None => {}
        }
        self.zameraj_po_vstupe();
        // H57: časti – mriežka od prvej zmenenej karty na obrazovke, posuvník, pás hlavičky pri zmene zóny zamerania
        // (nie spoločný obdĺžnik cez celú obrazovku)
        let mut casti: Vec<Obdlznik> = Vec::new();
        if self.prvy_rad != prvy_rad_pred {
            casti.push(self.oblast_mriezky());
        } else {
            let radov = self.polozky.len().div_ceil(n) + usize::from(self.kurzor.is_some());
            let rad = (prvy_zmeneny / n).max(self.prvy_rad);
            if rad <= self.prvy_rad + self.radov_na_obrazovke() {
                casti.push(self.rozsah_od_radu(rad));
            }
            if radov != radov_pred {
                casti.push(self.rozsah_posuvnika());
            }
        }
        if v_mriezke_pred != matches!(self.zona, ZonaKniznice::Mriezka(_)) {
            casti.push(self.pas_hlavicky());
        }
        let Some(spolu) = casti.iter().copied().reduce(|a, b| a.spoj(&b)) else { return AkciaS3::Nic };
        if casti.len() > 1 {
            self.casti = casti;
        }
        AkciaS3::Prekresli(spolu)
    }

    /// Panel vpravo nad mriežkou (pod hlavičkou až po spodok bezpečnej plochy), výška riadku a vnútorný okraj.
    fn rozmer_panela(&self) -> (Obdlznik, f32, f32) {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        // H200: Upraviť šablóny – riadky s menom súboru MOJE-FILTRE.TXT, panel širší (prechody kreslia celú obrazovku)
        let (zaklad, podiel) =
            if matches!(self.panel, Some(Panel::UpravaSablon(_))) { (720.0, 0.7) } else { (620.0, 0.62) };
        let w = r(zaklad).min((pravy(&self.stupnica) - self.lavy) * podiel);
        // H181 D3: pod riadkami zhrnutia filtrov (Náhodný výber) – zhrnutie sa pri zaškrtávaní mení nad panelom
        let y = ro.hlavicka_y + ro.hlavicka_h + ro.zhrnutie_h + r(16.0);
        let rh = (HORE - DOLE) * st.text.velkost + r(28.0);
        (Obdlznik::novy(pravy(&self.stupnica) - w, y, w, H - st.akcia_y() - y), rh, r(24.0))
    }

    /// Výška nadpisu panela.
    /// **H207 (nález H209 D2):** poznámka pod nadpisom zoznamu Krajina pôvodu, kým žiadny titul krajinu nemá (server
    /// S3 ju neposiela) – hneď pri výbere, nie až po hľadaní; zmizne, keď zdroj krajiny dodá
    /// ([`UdalostKniznice::Krajiny`], krajiny v tituloch).
    fn poznamka_panela(&self) -> Option<&'static str> {
        match self.panel {
            Some(Panel::MoznostiNahodne(RiadokNahodneho::Krajina, _))
                if self.krajiny_pozname().is_empty() =>
            {
                Some("s3.nahodny.krajina_poznamka")
            }
            _ => None,
        }
    }

    /// **H207:** poznámka panela (skúšky).
    pub fn poznamka_zoznamu(&self) -> Option<&'static str> {
        self.poznamka_panela()
    }

    fn nadpis_panela(&self) -> f32 {
        let st = &self.stupnica;
        // H209 D2: pod nadpisom poznámka (najviac dva riadky popisu)
        let poznamka =
            if self.poznamka_panela().is_some() { 2.0 * prvky_tv::rozstup_riadkov(st.popis) } else { 0.0 };
        (HORE - DOLE) * st.text.velkost + st.rozmer(32.0) + poznamka
    }

    /// Riadkov panela na obrazovke.
    fn riadkov_na_panel(&self) -> usize {
        let (o, rh, p) = self.rozmer_panela();
        (((o.h - 2.0 * p - self.nadpis_panela()) / rh).floor() as usize).max(1)
    }

    fn oblast_panela(&self) -> Obdlznik {
        let (o, _, _) = self.rozmer_panela();
        Obdlznik::novy(o.x - 8.0, o.y - 8.0, o.w + 16.0, o.h + 16.0)
    }

    // ----------------------------------------------------------------------------------- údaje zo servera

    fn filter(&self, kurzor: Option<String>) -> FilterPoloziek {
        let mut f = FilterPoloziek { limit: Some(NA_STRANU), kurzor, ..Default::default() };
        if self.zoznam.is_some() {
            // žetón strany zoznamu – položky vyberá hostiteľ podľa `zoznam()`
            return f;
        }
        match self.zalozka {
            Zalozka::Hladat => f.hladaj = Some(self.hladaj.trim().to_string()),
            z => {
                f.druh = Some(
                    if z == Zalozka::Filmy { DruhPolozky::Film } else { DruhPolozky::Serial }.text().into(),
                );
                let (sort, order) = self.triedenie.parametre(self.opacne);
                f.triedenie = Some(sort.into());
                f.poradie = Some(order.into());
                self.filtre.do_filtra(&mut f);
            }
        }
        f
    }

    /// Zahodí položky a pripraví prvú stranu (pri hľadaní len s neprázdnym textom).
    fn nova_ziadost(&mut self) {
        self.polozky.clear();
        self.kurzor = None;
        self.koniec = false;
        self.chyba = false;
        self.caka = None;
        self.prvy_rad = 0;
        self.ziadane.clear();
        self.obrazky.borrow_mut().clear();
        self.pripravena = if self.zalozka == Zalozka::Hladat && self.hladaj.trim().is_empty() {
            None
        } else {
            Some(self.filter(None))
        };
        if self.pripravena.is_none() {
            self.koniec = true;
        }
    }

    /// Žiadosť pre server (`Klient::polozky`), ak treba prvú alebo ďalšiu stranu; každá sa vráti raz. Pri hľadaní
    /// ju hostiteľ pošle, keď sa písanie na chvíľu zastaví (staršiu nahradí novšia).
    pub fn potrebna_strana(&mut self) -> Option<FilterPoloziek> {
        self.verzia = crate::domov::nova_verzia();
        if self.pripravena.is_none() && self.caka.is_none() && !self.koniec && !self.chyba {
            // ďalšia strana, keď je zameranie v posledných dvoch radoch načítaných
            let posledny = self.polozky.len().saturating_sub(1) / self.roz.stlpcov;
            let rad = match self.zona {
                ZonaKniznice::Mriezka(i) => i / self.roz.stlpcov,
                _ => self.prvy_rad,
            };
            let vidno = self.prvy_rad + self.radov_na_obrazovke();
            if (rad + 2 >= posledny || vidno > posledny) && self.kurzor.is_some() {
                self.pripravena = Some(self.filter(self.kurzor.clone()));
            }
        }
        let f = self.pripravena.take()?;
        self.caka = Some(f.clone());
        Some(f)
    }

    /// Obrázky, ktoré ešte chýbajú: karty na obrazovke a rad pod nimi; každý sa pýta raz. `sirka` je v bodoch.
    pub fn potrebne_obrazky(&mut self) -> Vec<ZiadostObrazka> {
        self.verzia = crate::domov::nova_verzia();
        let n = self.roz.stlpcov;
        let od = self.prvy_rad * n;
        let po = ((self.prvy_rad + self.radov_na_obrazovke() + 1) * n).min(self.polozky.len());
        self.zahod_obrazky_mimo_okna();
        let mut v = Vec::new();
        for p in self.polozky.get(od..po).unwrap_or(&[]) {
            if self.obrazky.borrow().contains_key(&p.id) || self.ziadane.contains(&p.id) {
                continue;
            }
            if let Some(odkaz) = p.obrazky.plagat.clone() {
                v.push(ZiadostObrazka {
                    id: p.id.clone(),
                    odkaz,
                    zalohy: Vec::new(),
                    sirka: self.roz.karta_w.ceil() as u32,
                });
            }
        }
        for z in &v {
            self.ziadane.insert(z.id.clone());
        }
        v
    }

    /// H42 (A): zabudne, ktoré obrázky si už vypýtala – ďalšie `potrebne_*` vráti **všetky** chýbajúce viditeľné
    /// (a najbližšie) v poradí obrazovky; hostiteľ (služba plagátov KLÍČA) tak dostane celý zoznam s prioritou
    /// a zruší, čo už nie je potrebné. Obrázky, ktoré už má, ostanú.
    pub fn zabudni_ziadosti(&mut self) {
        self.verzia = crate::domov::nova_verzia();
        self.ziadane.clear();
    }

    /// **Pamäť (vlastník 13. 12.):** riadky mriežky, ktorých plagáty knižnica drží – obrazovka, predčítanie
    /// ([`Self::predcitanie_obrazkov`]: 2 obrazovky pod, 2 rady nad) a rezerva rovnakej veľkosti nad aj pod (návrat
    /// o kúsok bez novej žiadosti). Doteraz ostali plagáty všetkých prezretých titulov – pri 1000 tituloch
    /// a 1080p ≈ 170 MB.
    fn okno_obrazkov(&self) -> std::ops::Range<usize> {
        let (n, radov, p) = (self.roz.stlpcov.max(1), self.radov_na_obrazovke(), self.prvy_rad);
        p.saturating_sub(2 * radov + 2) * n..((p + 5 * radov + 2) * n).min(self.polozky.len())
    }

    /// **Pamäť:** plagáty (aj vypýtané) mimo [`Self::okno_obrazkov`] preč – pri návrate na ne sa vypýtajú znova
    /// (hostiteľ ich má v pamäti obrázkov alebo na karte).
    fn zahod_obrazky_mimo_okna(&mut self) {
        let okno = self.okno_obrazkov();
        let mut obrazky = self.obrazky.borrow_mut();
        if obrazky.is_empty() && self.ziadane.is_empty() {
            return;
        }
        let v_okne: BTreeSet<&str> =
            self.polozky.get(okno).unwrap_or(&[]).iter().map(|p| p.id.as_str()).collect();
        obrazky.retain(|id, _| v_okne.contains(id.as_str()));
        self.ziadane.retain(|id| v_okne.contains(id.as_str()));
    }

    /// **Pamäť (vlastník 13. 12.):** zahodí všetky plagáty – hostiteľ to robí pri knižnici hlboko v zásobníku Späť;
    /// po návrate si ich vypýta znova cez [`Self::potrebne_obrazky`]. Položky, zameranie a posun ostávajú.
    pub fn uvolni_obrazky(&mut self) {
        if self.obrazky.get_mut().is_empty() {
            return;
        }
        self.obrazky.get_mut().clear();
        self.ziadane.clear();
        self.verzia = crate::domov::nova_verzia();
    }

    /// Bajty plagátov v pamäti obrazovky – pre hostiteľa a skúšky.
    pub fn bajty_obrazkov(&self) -> usize {
        self.obrazky.borrow().values().map(|p| p.body.len() * 4).sum()
    }

    /// H58 (A): obrázky na **predčítanie** (nižšia priorita, len do pamäte hostiteľa) – ďalšia obrazovka radov
    /// pod tými z [`Self::potrebne_obrazky`], potom rad nad obrazovkou; H65 (A 7491027490 – ďalšie hostiteľ berie
    /// len z karty do RAM): potom druhá obrazovka pod a druhý rad nad. Bez tých, čo už sú alebo sú vypýtané.
    pub fn predcitanie_obrazkov(&self) -> Vec<ZiadostObrazka> {
        let (n, radov, p) = (self.roz.stlpcov, self.radov_na_obrazovke(), self.prvy_rad);
        let dalej = (p + radov + 1) * n..(p + 2 * radov + 1) * n;
        let nad = p.saturating_sub(1) * n..p * n;
        let dalej2 = (p + 2 * radov + 1) * n..(p + 3 * radov + 1) * n;
        let nad2 = p.saturating_sub(2) * n..p.saturating_sub(1) * n;
        let obrazky = self.obrazky.borrow();
        dalej
            .chain(nad)
            .chain(dalej2)
            .chain(nad2)
            .filter_map(|i| self.polozky.get(i))
            .filter(|p| !obrazky.contains_key(&p.id) && !self.ziadane.contains(&p.id))
            .filter_map(|p| {
                let odkaz = p.obrazky.plagat.clone()?;
                Some(ZiadostObrazka {
                    id: p.id.clone(),
                    odkaz,
                    zalohy: Vec::new(),
                    sirka: self.roz.karta_w.ceil() as u32,
                })
            })
            .collect()
    }

    /// Karty na obrazovke (id a obdĺžnik) – pre skúšky a hostiteľa.
    pub fn karty_na_obrazovke(&self) -> Vec<(String, Obdlznik)> {
        let n = self.roz.stlpcov;
        let od = self.prvy_rad * n;
        let po = ((self.prvy_rad + self.radov_na_obrazovke()) * n).min(self.polozky.len());
        (od..po).map(|i| (self.polozky[i].id.clone(), self.karta(i))).collect()
    }

    // ------------------------------------------------------------------------------------------ udalosti

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostKniznice) -> AkciaS3 {
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        match u {
            UdalostKniznice::Strana(f, s) => {
                if self.caka.as_ref() != Some(&*f) {
                    return AkciaS3::Nic; // stará žiadosť
                }
                self.caka = None;
                let prva = f.kurzor.is_none();
                if prva {
                    self.polozky.clear();
                }
                let znamych: BTreeSet<String> = self.polozky.iter().map(|p| p.id.clone()).collect();
                // H437: slovník na prediktívne písanie číslicami – mená titulov, ktoré krabička videla
                for p in s.polozky.iter().filter(|p| !znamych.contains(&p.id)) {
                    self.slovnik.pridaj(&p.nazov);
                    if let Some(pn) = &p.povodny_nazov {
                        self.slovnik.pridaj(pn);
                    }
                }
                self.polozky.extend(s.polozky.into_iter().filter(|p| !znamych.contains(&p.id)));
                self.koniec = s.dalsi_kurzor.is_none();
                self.kurzor = s.dalsi_kurzor;
                // tituly zoznamu nemajú hlavičku na zameranie – zameranie na prvú kartu
                if self.zoznam.is_some()
                    && matches!(self.zona, ZonaKniznice::Hlavicka(_))
                    && !self.polozky.is_empty()
                {
                    self.zameraj_kartu(0);
                }
                self.zameraj_po_vstupe();
                if prva { self.cela() } else { AkciaS3::Prekresli(self.roz.mriezka) }
            }
            UdalostKniznice::Chyba(f) => {
                if self.caka.as_ref() != Some(&*f) {
                    return AkciaS3::Nic;
                }
                self.caka = None;
                self.chyba = true;
                AkciaS3::Prekresli(self.roz.mriezka)
            }
            UdalostKniznice::Obrazok(id, p) => {
                let Some(i) = self.polozky.iter().position(|x| x.id == id) else { return AkciaS3::Nic };
                let p = if self.polozky[i].zamknute { rozmaz(&p) } else { p };
                self.obrazky.borrow_mut().insert(id, p);
                let n = self.roz.stlpcov;
                // H72 (A; vlastník 7. 12.: „v poslednom riadku sa nenačítali, až keď som stlačil tlačidlo“): aj
                // naznačený rad pod celými – kreslí sa (`kresli_s_do`, `vidno + 1` radov) a jeho plagáty sa pýtajú
                // (`potrebne_obrazky`); bez prekreslenia čakal jeho plagát na ďalší kláves
                if i / n >= self.prvy_rad && i / n <= self.prvy_rad + self.radov_na_obrazovke() {
                    AkciaS3::Prekresli(self.rozsah_karty(i))
                } else {
                    AkciaS3::Nic
                }
            }
            UdalostKniznice::Kluc(k) => {
                let hlasenie = std::mem::take(&mut self.nahodne_nic)
                    | self.hlasenie.take().is_some()
                    | self.vysledok_mazania.take().is_some();
                match self.kluc(k) {
                    AkciaS3::Nic if hlasenie => AkciaS3::Prekresli(self.pas_hlavicky()),
                    AkciaS3::Prekresli(o) if hlasenie => {
                        if !self.casti.is_empty() && !self.casti.contains(&self.pas_hlavicky()) {
                            self.casti.push(self.pas_hlavicky());
                        }
                        AkciaS3::Prekresli(o.spoj(&self.pas_hlavicky()))
                    }
                    a => a,
                }
            }
            UdalostKniznice::Mys(m) => self.mys(m),
            UdalostKniznice::Zanre(mut z) => {
                z.retain(|g| !g.trim().is_empty());
                z.dedup();
                self.zanre = Some(z);
                match self.panel {
                    Some(
                        Panel::Moznosti(Filter::Zaner, _) | Panel::MoznostiNahodne(RiadokNahodneho::Zaner, _),
                    ) => AkciaS3::Prekresli(self.oblast_panela()),
                    _ => AkciaS3::Nic,
                }
            }
            UdalostKniznice::Krajiny(k) => {
                let pred = self.panel.is_some().then(|| self.krajiny_pozname());
                self.krajiny = k;
                match pred {
                    Some(p) if p != self.krajiny_pozname() => self.cela(),
                    _ => AkciaS3::Nic,
                }
            }
            UdalostKniznice::KrajinyPozerane(k) => {
                if k == self.krajiny_pozerane {
                    return AkciaS3::Nic;
                }
                self.krajiny_pozerane = k;
                match self.panel {
                    Some(Panel::MoznostiNahodne(RiadokNahodneho::Krajina, _)) => self.cela(),
                    _ => AkciaS3::Nic,
                }
            }
            UdalostKniznice::NahodnyNic => {
                self.nahodne_nic = true;
                AkciaS3::Prekresli(self.pas_hlavicky())
            }
            UdalostKniznice::Navrhy { tituly, z_kolkych, opakuju_sa } => {
                // H200 (nález H204 d3): po Vymazať filtre neskoršia odpoveď obrazovku nenaplní (prázdna, kým vlastník
                // nezvolí filter, šablónu alebo Ďalšie návrhy – tie dajú „Hľadám…“)
                if !self.rezim_nahodny || self.stav_nahodneho == StavNahodneho::Vymazane {
                    return AkciaS3::Nic;
                }
                self.polozky = tituly;
                self.stav_nahodneho = if self.polozky.is_empty() {
                    StavNahodneho::Nic
                } else {
                    StavNahodneho::Navrhy { z_kolkych, opakuju_sa }
                };
                // nové návrhy: obrázky starých preč (každý sa pýta raz), zameranie na prvú kartu, ak bolo v mriežke
                self.ziadane.clear();
                self.obrazky.borrow_mut().retain(|id, _| self.polozky.iter().any(|p| &p.id == id));
                self.prvy_rad = 0;
                if let ZonaKniznice::Mriezka(_) = self.zona {
                    self.zona = if self.polozky.is_empty() {
                        self.hlavne_v_hlavicke()
                    } else {
                        ZonaKniznice::Mriezka(0)
                    };
                }
                self.zameraj_po_vstupe();
                self.cela()
            }
            UdalostKniznice::Sablony(s) => {
                if s == self.sablony {
                    return AkciaS3::Nic;
                }
                self.sablony = s;
                // otvorený panel šablón: zameranie v rozsahu (zmazaná šablóna)
                if let Some(p) = self.panel {
                    let n = self.riadkov_panela(p);
                    self.panel = Some(match p {
                        Panel::MojeFiltre(z) => Panel::MojeFiltre(z.min(n.saturating_sub(1))),
                        Panel::UpravaSablon(z) => Panel::UpravaSablon(z.min(n.saturating_sub(1))),
                        Panel::Sablona(i, _) | Panel::PotvrdZmazanie(i, _) if i >= self.sablony.len() => {
                            Panel::UpravaSablon(self.sablony.len().saturating_sub(1))
                        }
                        p => p,
                    });
                    return self.cela();
                }
                AkciaS3::Prekresli(self.pas_hlavicky())
            }
            // H200: hlásenie hostiteľa (súbor MOJE-FILTRE.TXT) do ďalšieho klávesu
            UdalostKniznice::Hlasenie(kluc) => {
                self.hlasenie = Some(kluc);
                AkciaS3::Prekresli(self.pas_hlavicky())
            }
            UdalostKniznice::Oznacene { id, oblubene, ok } => {
                let a = if ok { self.nastav_oblubene(&id, oblubene) } else { AkciaS3::Nic };
                self.hlasenie = Some(match (ok, oblubene) {
                    // H194: označenie ukázané hneď server odmietol (stav sa vrátil)
                    (false, _) => "s3.oznacenie.chyba",
                    (true, true) => "s3.oblubene.pridane",
                    (true, false) => "s3.oblubene.odobrate",
                });
                match a {
                    AkciaS3::Prekresli(o) => AkciaS3::Prekresli(o.spoj(&self.pas_hlavicky())),
                    AkciaS3::Nic => AkciaS3::Prekresli(self.pas_hlavicky()),
                    a => a,
                }
            }
            // H248: priebeh mazania Obľúbených – len okno; koniec: výsledok v hlavičke a tituly znova zo servera
            UdalostKniznice::Mazanie(p) => {
                if p.koniec {
                    self.okno_mazania = None;
                    self.vysledok_mazania = Some(p);
                    self.vsetkych_v_zozname = None;
                    self.zona = ZonaKniznice::Hlavicka(0);
                    self.obnov_zoznam();
                    return self.cela();
                }
                match self.okno_mazania {
                    Some(OknoMazania::Priebeh { zastavujem, .. }) => {
                        self.okno_mazania = Some(OknoMazania::Priebeh {
                            hotovo: p.hotovo,
                            spolu: p.spolu,
                            chyby: p.chyby,
                            zastavujem,
                        });
                        AkciaS3::Prekresli(self.rozsah_okna())
                    }
                    _ => AkciaS3::Nic,
                }
            }
            UdalostKniznice::VsetkychVZozname(n) => {
                self.vsetkych_v_zozname = Some(n);
                AkciaS3::Nic
            }
            UdalostKniznice::Obnova(s) => self.obnov_tituly(*s),
            UdalostKniznice::Slovnik(mena) => {
                for m in &mena {
                    self.slovnik.pridaj(m);
                }
                AkciaS3::Nic
            }
            UdalostKniznice::StavNahodneho(stav) => {
                if !self.rezim_nahodny || self.stav_nahodneho == stav {
                    return AkciaS3::Nic;
                }
                self.stav_nahodneho = stav;
                if !matches!(stav, StavNahodneho::Hladam | StavNahodneho::Navrhy { .. }) {
                    self.polozky.clear();
                    if let ZonaKniznice::Mriezka(_) = self.zona {
                        self.zona = self.hlavne_v_hlavicke();
                    }
                }
                self.cela()
            }
        }
    }

    // ------------------------------------------------------------------------- panel zoradenia a filtrov

    /// Možnosti filtra `f` (prvá „Všetky“) pri zvolených filtroch `fi` a index zvolenej. Zvolená hodnota, ktorú
    /// server (alebo krajiny titulov) už nevracia, ostane v zozname – dá sa zrušiť.
    fn moznosti_filtra(&self, j: texty::Jazyk, f: Filter, fi: &FiltreKniznice) -> (Vec<String>, usize) {
        let mut v = vec![texty::text(j, "s3.kniznica.f.vsetky").to_string()];
        let s_hodnotami = |v: &mut Vec<String>, hodnoty: &[String], zvolena: &Option<String>| -> usize {
            v.extend(hodnoty.iter().cloned());
            match zvolena {
                None => 0,
                Some(g) => match hodnoty.iter().position(|x| x == g) {
                    Some(i) => i + 1,
                    None => {
                        v.push(g.clone());
                        v.len() - 1
                    }
                },
            }
        };
        let i = match f {
            Filter::Zaner => s_hodnotami(&mut v, self.zanre.as_deref().unwrap_or(&[]), &fi.zaner),
            Filter::Krajina => s_hodnotami(&mut v, &self.krajiny_pozname(), &fi.krajina),
            Filter::JazykZvuku | Filter::JazykTitulkov | Filter::JazykOriginalu => {
                let jazyky: &[&str] = if f == Filter::JazykOriginalu {
                    &super::nahodny::JAZYKY_ORIGINALU
                } else {
                    &super::nastavenia::JAZYKY
                };
                v.extend(jazyky.iter().map(|k| super::meno_jazyka(j, k)));
                fi.hodnota(f)
                    .as_deref()
                    .and_then(|k| jazyky.iter().position(|x| *x == k))
                    .map_or(0, |i| i + 1)
            }
        };
        (v, i)
    }

    /// Hodnota filtra `f` pre možnosť `i` ([`Self::moznosti_filtra`]; 0 = všetky).
    fn hodnota_moznosti(&self, f: Filter, i: usize, fi: &FiltreKniznice) -> Option<String> {
        let i = i.checked_sub(1)?;
        match f {
            Filter::Zaner => {
                self.zanre.as_deref().unwrap_or(&[]).get(i).cloned().or_else(|| fi.zaner.clone())
            }
            Filter::Krajina => self.krajiny_pozname().get(i).cloned().or_else(|| fi.krajina.clone()),
            Filter::JazykZvuku | Filter::JazykTitulkov => {
                super::nastavenia::JAZYKY.get(i).map(|k| k.to_string())
            }
            Filter::JazykOriginalu => super::nahodny::JAZYKY_ORIGINALU.get(i).map(|k| k.to_string()),
        }
    }

    /// **H462 – stav panela pre robota na meranie:** (druh, zameraný riadok, riadkov). Druh `volby`, `moznosti`,
    /// `nahodne` (riadky náhodného výberu a na konci Zobraziť návrhy), `moznosti_nahodne:<Riadok>` (napr. `Zaner`),
    /// `moje_filtre`, `ine`.
    pub fn panel_pre_robota(&self) -> Option<(String, usize, usize)> {
        let p = self.panel?;
        let (druh, z) = match p {
            Panel::Volby(z) => ("volby".to_string(), z),
            Panel::Moznosti(_, z) => ("moznosti".to_string(), z),
            Panel::Nahodne(z) => ("nahodne".to_string(), z),
            Panel::MoznostiNahodne(r, z) => (format!("moznosti_nahodne:{r:?}"), z),
            Panel::MojeFiltre(z) => ("moje_filtre".to_string(), z),
            Panel::UpravaSablon(z) | Panel::Sablona(_, z) | Panel::PotvrdZmazanie(_, z) => {
                ("ine".to_string(), z)
            }
        };
        Some((druh, z, self.riadkov_panela(p)))
    }

    /// Riadkov panela (Filtre: [`Self::volby`]; náhodný výber: riadky a „Zobraziť návrhy“; možnosti filtra).
    fn riadkov_panela(&self, p: Panel) -> usize {
        match p {
            Panel::Volby(_) => self.volby().len(),
            Panel::Nahodne(_) => self.riadky_nahodneho().len() + 1,
            Panel::Moznosti(f, _) => self.moznosti_filtra(texty::Jazyk::Sk, f, &self.filtre).0.len(),
            Panel::MoznostiNahodne(r, _) => self.moznosti_nahodneho(texty::Jazyk::Sk, r).len(),
            // šablóny, Uložiť súčasné filtre, Upraviť šablóny (H200: vždy – aj Načítať zo súboru bez šablón)
            Panel::MojeFiltre(_) => self.sablony.len() + 2,
            // H200: šablóny, Uložiť do súboru (len keď sú šablóny), Načítať zo súboru
            Panel::UpravaSablon(_) => self.sablony.len() + usize::from(!self.sablony.is_empty()) + 1,
            Panel::Sablona(..) | Panel::PotvrdZmazanie(..) => 2,
        }
    }

    /// Kláves pri otvorenom paneli: ▲▼ (aj o stranu, na začiatok a koniec, skok na písmeno), OK vyberie, Späť
    /// a ◀ o úroveň späť. Zmena zoradenia alebo filtra knižnice hneď pýta prvú stranu (mriežka za panelom sa
    /// obnoví); filtre náhodného výberu sa len zapamätajú (hostiteľ ich uloží), posledný riadok vyberie titul.
    fn kluc_panela(&mut self, p: Panel, k: Kluc) -> AkciaS3 {
        let n = self.riadkov_panela(p);
        let zam = match p {
            Panel::Volby(z)
            | Panel::Nahodne(z)
            | Panel::Moznosti(_, z)
            | Panel::MoznostiNahodne(_, z)
            | Panel::MojeFiltre(z)
            | Panel::UpravaSablon(z)
            | Panel::Sablona(_, z)
            | Panel::PotvrdZmazanie(_, z) => z,
        };
        let s_indexom = |p: Panel, i: usize| match p {
            Panel::Volby(_) => Panel::Volby(i),
            Panel::Nahodne(_) => Panel::Nahodne(i),
            Panel::Moznosti(f, _) => Panel::Moznosti(f, i),
            Panel::MoznostiNahodne(f, _) => Panel::MoznostiNahodne(f, i),
            Panel::MojeFiltre(_) => Panel::MojeFiltre(i),
            Panel::UpravaSablon(_) => Panel::UpravaSablon(i),
            Panel::Sablona(s, _) => Panel::Sablona(s, i),
            Panel::PotvrdZmazanie(s, _) => Panel::PotvrdZmazanie(s, i),
        };
        let novy = match k {
            Kluc::Hore if zam > 0 => Some(zam - 1),
            Kluc::Dole if zam + 1 < n => Some(zam + 1),
            k if crate::zoznam::je_presun(k) => {
                crate::zoznam::presun(k, zam, n, self.riadkov_na_panel()).filter(|&i| i != zam)
            }
            k if crate::zoznam::je_skok(k) => {
                let texty_: Vec<String> = match p {
                    Panel::Moznosti(f, _) => self.moznosti_filtra(texty::Jazyk::Sk, f, &self.filtre).0,
                    // H207: Krajina pôvodu – skok len v abecednej časti (za pozeranými a pevnými), v jazyku rozhrania
                    Panel::MoznostiNahodne(RiadokNahodneho::Krajina, _) => {
                        let (_, pozerane, pevne) = self.poradie_krajin();
                        self.moznosti_nahodneho(self.jazyk, RiadokNahodneho::Krajina)
                            .into_iter()
                            .enumerate()
                            .map(|(i, x)| if i <= pozerane + pevne { String::new() } else { x.1 })
                            .collect()
                    }
                    Panel::MoznostiNahodne(r, _) => {
                        self.moznosti_nahodneho(texty::Jazyk::Sk, r).into_iter().map(|x| x.1).collect()
                    }
                    Panel::MojeFiltre(_) | Panel::UpravaSablon(_) => {
                        self.sablony.iter().map(|s| s.meno.clone()).collect()
                    }
                    _ => Vec::new(),
                };
                crate::zoznam::skok(texty_.iter().map(String::as_str), zam, k).filter(|&i| i != zam)
            }
            _ => None,
        };
        if let Some(i) = novy {
            self.panel = Some(s_indexom(p, i));
            return AkciaS3::Prekresli(self.oblast_panela());
        }
        let riadok_volby =
            |s: &Self, f: Filter| s.volby().iter().position(|&x| x == VolbaKniznice::Filter(f)).unwrap_or(0);
        let riadok_nahodneho =
            |s: &Self, r: RiadokNahodneho| s.riadky_nahodneho().iter().position(|&x| x == r).unwrap_or(0);
        match (p, k) {
            (Panel::Volby(z), Kluc::Ok) => match self.volby().get(z).copied() {
                Some(VolbaKniznice::Zoradenie(t, o)) => {
                    self.panel = None;
                    if (t, o) != (self.triedenie, self.opacne) {
                        self.triedenie = t;
                        self.opacne = o;
                        self.nova_ziadost();
                    }
                    self.cela()
                }
                Some(VolbaKniznice::Filter(f)) => {
                    let vybrana = self.moznosti_filtra(texty::Jazyk::Sk, f, &self.filtre).1;
                    self.panel = Some(Panel::Moznosti(f, vybrana));
                    self.cela()
                }
                None => AkciaS3::Nic,
            },
            (Panel::Nahodne(z), Kluc::Ok) => match self.riadky_nahodneho().get(z).copied() {
                Some(r) => {
                    let m = self.moznosti_nahodneho(texty::Jazyk::Sk, r);
                    let vybrana = m.iter().position(|x| x.2).unwrap_or(0);
                    self.panel = Some(Panel::MoznostiNahodne(r, vybrana));
                    self.cela()
                }
                // posledný riadok: Zobraziť návrhy (panel sa zavrie, hostiteľ hľadá – „Hľadám…“ hneď, bod 3f)
                None => {
                    self.panel = None;
                    self.nahodne_pri_otvoreni = None;
                    self.navrhy(true)
                }
            },
            (Panel::Moznosti(f, z), Kluc::Ok) => {
                let h = self.hodnota_moznosti(f, z, &self.filtre);
                if *self.filtre.hodnota(f) != h {
                    *self.filtre.hodnota_mut(f) = h;
                    self.nova_ziadost();
                }
                // H121: po výbere späť na mriežku – hlavička ukáže „Filtre: …“ so zvolenou hodnotou
                self.panel = None;
                self.cela()
            }
            (Panel::MoznostiNahodne(r, z), Kluc::Ok) => {
                let m = self.moznosti_nahodneho(texty::Jazyk::Sk, r);
                let Some((hodnota, _, _)) = m.get(z).cloned() else { return AkciaS3::Nic };
                let mut nove = self.nahodne.clone().unwrap_or_default();
                match r {
                    RiadokNahodneho::Druh => {
                        nove.druh = DruhNahodneho::VSETKY.get(z).copied().unwrap_or_default()
                    }
                    RiadokNahodneho::Pocet => nove.pocet = (z + 1).min(NAJVIAC_NAVRHOV as usize) as u8,
                    r => match hodnota {
                        // „Všetky“ zruší výber
                        None => {
                            if let Some(v) = nove.hodnoty_riadku_mut(r) {
                                v.clear();
                            }
                        }
                        Some(h) => nove.prepni(r, &h),
                    },
                }
                self.nahodne = Some(nove);
                // jedna hodnota (Druh, Počet): späť na riadky; viac hodnôt: ostáva na možnostiach (ďalšie zaškrtnutie)
                if !r.viac_hodnot() {
                    self.panel = Some(Panel::Nahodne(riadok_nahodneho(self, r)));
                    return self.cela();
                }
                AkciaS3::Prekresli(self.oblast_panela())
            }
            (Panel::Moznosti(f, _), Kluc::Spat | Kluc::Vlavo) => {
                self.panel = Some(Panel::Volby(riadok_volby(self, f)));
                self.cela()
            }
            (Panel::MoznostiNahodne(r, _), Kluc::Spat | Kluc::Vlavo) => {
                self.panel = Some(Panel::Nahodne(riadok_nahodneho(self, r)));
                self.cela()
            }
            // H172b: Moje filtre – šablóna hneď hľadá (Ďalšie návrhy potom podľa nej); Uložiť; Upraviť
            (Panel::MojeFiltre(z), Kluc::Ok) => {
                let n = self.sablony.len();
                if let Some(s) = self.sablony.get(z) {
                    self.nahodne = Some(s.filtre.clone());
                    self.nahodne_pri_otvoreni = None;
                    self.panel = None;
                    return self.navrhy(false);
                }
                if z == n {
                    self.panel = None;
                    return AkciaS3::UlozSablonu;
                }
                self.panel = Some(Panel::UpravaSablon(0));
                self.cela()
            }
            (Panel::UpravaSablon(z), Kluc::Ok) if z < self.sablony.len() => {
                self.panel = Some(Panel::Sablona(z, 0));
                self.cela()
            }
            // H200: súbor MOJE-FILTRE.TXT na karte (USB kľúči) – hostiteľ odpovie hlásením
            (Panel::UpravaSablon(z), Kluc::Ok) => {
                self.panel = None;
                if z == self.sablony.len() && !self.sablony.is_empty() {
                    AkciaS3::UlozSablonyDoSuboru
                } else {
                    AkciaS3::NacitajSablonyZoSuboru
                }
            }
            (Panel::UpravaSablon(_), Kluc::Spat | Kluc::Vlavo) => {
                self.panel = Some(Panel::MojeFiltre(self.sablony.len() + 1));
                self.cela()
            }
            (Panel::Sablona(s, 0), Kluc::Ok) => {
                self.panel = None;
                AkciaS3::PremenujSablonu(s)
            }
            // H200 (nález H204 d4): Zmazať až po potvrdení (zameranie na Zrušiť)
            (Panel::Sablona(s, _), Kluc::Ok) => {
                self.panel = Some(Panel::PotvrdZmazanie(s, 1));
                self.cela()
            }
            (Panel::PotvrdZmazanie(s, 0), Kluc::Ok) => {
                // zmazaná zmizne, keď hostiteľ pošle nové šablóny; zameranie na susednej
                self.panel = Some(Panel::UpravaSablon(s.min(self.sablony.len().saturating_sub(2))));
                AkciaS3::ZmazSablonu(s)
            }
            (Panel::PotvrdZmazanie(s, _), Kluc::Ok | Kluc::Spat | Kluc::Vlavo) => {
                self.panel = Some(Panel::Sablona(s, 1));
                self.cela()
            }
            (Panel::Sablona(s, _), Kluc::Spat | Kluc::Vlavo) => {
                self.panel = Some(Panel::UpravaSablon(s));
                self.cela()
            }
            // H172: panel náhodného výberu zatvorený – iné filtre ako pri otvorení = nové návrhy (bod 3g)
            (Panel::Nahodne(_), Kluc::Spat | Kluc::Vlavo) => {
                self.panel = None;
                let zmena =
                    self.nahodne_pri_otvoreni.take().is_some_and(|f| Some(&f) != self.nahodne.as_ref());
                if zmena { self.navrhy(false) } else { self.cela() }
            }
            (_, Kluc::Spat | Kluc::Vlavo) => {
                self.panel = None;
                self.cela()
            }
            _ => AkciaS3::Nic,
        }
    }

    /// Myš: kurzor nad kartou ju zameria, klik ju otvorí, koliesko posunie mriežku (zameranie ostane viditeľné).
    /// **H207:** prvok hľadania pod bodom – pole, tlačidlo Hľadať, kláves.
    fn prvok_hladania_na(&self, x: f32, y: f32) -> Option<ZonaKniznice> {
        let v = |o: Obdlznik| x >= o.x && x < o.x + o.w && y >= o.y && y < o.y + o.h;
        if v(self.roz.pole) {
            return Some(ZonaKniznice::Hlavicka(0));
        }
        if v(self.roz.tlacidlo) {
            return Some(ZonaKniznice::Hlavicka(1));
        }
        if !self.klavesnica {
            return None;
        }
        (0..RADOV_KLAVESNICE)
            .flat_map(|r| (0..STLPCOV_KLAVESNICE).map(move |s| (r, s)))
            .find(|&(r, s)| rozpatie(r, s).0 == s && self.klaves(r, s).is_some_and(v))
            .map(|(r, s)| ZonaKniznice::Klavesnica(r, s))
    }

    fn mys(&mut self, m: crate::udalosti::Mys) -> AkciaS3 {
        use crate::udalosti::Mys;
        // H248: okno Vymazať všetko – len ovládačom (myš pod oknom nič nezameria)
        if self.okno_mazania.is_some() {
            return AkciaS3::Nic;
        }
        let (stara, prvy) = (self.zona, self.prvy_rad);
        // H207: Hľadať – pole, tlačidlo Hľadať a klávesy aj myšou (kurzor = zameranie, klik = OK)
        if self.zalozka == Zalozka::Hladat && self.panel.is_none() {
            match m {
                Mys::Pohyb { x, y } => {
                    if let Some(z) = self.prvok_hladania_na(x, y) {
                        if z == self.zona {
                            return AkciaS3::Nic;
                        }
                        self.zona = z;
                        if let ZonaKniznice::Klavesnica(_, st) = z {
                            self.ciel_klav = st;
                        }
                        return self.presun(stara, prvy);
                    }
                }
                Mys::Stlacenie { x, y } => {
                    if let Some(z) = self.prvok_hladania_na(x, y) {
                        self.zona = z;
                        // klik na kláves píše (nie Enter po USB klávesnici)
                        self.z_klavesnice = false;
                        return match self.kluc(Kluc::Ok) {
                            AkciaS3::Nic => self.cela(),
                            a => a,
                        };
                    }
                }
                _ => {}
            }
        }
        let na_bode = |s: &Self, x: f32, y: f32| {
            let n = s.roz.stlpcov;
            let od = s.prvy_rad * n;
            let po = ((s.prvy_rad + s.radov_na_obrazovke()) * n).min(s.polozky.len());
            (od..po).find(|&i| {
                let k = s.karta(i);
                x >= k.x && x <= k.x + k.w && y >= k.y && y <= k.y + k.h
            })
        };
        match m {
            Mys::Pohyb { x, y } => match na_bode(self, x, y) {
                Some(i) if self.zona != ZonaKniznice::Mriezka(i) => self.zona = ZonaKniznice::Mriezka(i),
                _ => return AkciaS3::Nic,
            },
            Mys::Stlacenie { x, y } => match na_bode(self, x, y) {
                Some(i) => return AkciaS3::Otvor(self.polozky[i].id.clone()),
                None => return AkciaS3::Nic,
            },
            Mys::Pustenie { .. } => return AkciaS3::Nic,
            Mys::Koliesko { riadky } => {
                let n = self.roz.stlpcov;
                let radov = self.polozky.len().div_ceil(n.max(1));
                let najviac = radov.saturating_sub(self.radov_na_obrazovke());
                self.prvy_rad = ((self.prvy_rad as i64 + i64::from(riadky)).max(0) as usize).min(najviac);
                if let ZonaKniznice::Mriezka(i) = self.zona {
                    let vidno = self.radov_na_obrazovke();
                    let r = (i / n).clamp(self.prvy_rad, self.prvy_rad + vidno - 1);
                    self.zona =
                        ZonaKniznice::Mriezka((r * n + i % n).min(self.polozky.len().saturating_sub(1)));
                }
                if self.prvy_rad == prvy && self.zona == stara {
                    return AkciaS3::Nic;
                }
            }
        }
        self.presun(stara, prvy)
    }

    /// Prekreslenie po presune zameranie z `stara` (posun mriežky = celá obrazovka).
    fn presun(&mut self, stara: ZonaKniznice, prvy_rad: usize) -> AkciaS3 {
        // H207: pohyb po klávesnici – len starý a nový kláves (s rámikom zamerania)
        if let (ZonaKniznice::Klavesnica(r0, s0), ZonaKniznice::Klavesnica(r1, s1), true) =
            (stara, self.zona, prvy_rad == self.prvy_rad)
        {
            let (a, b) = (self.rozsah_klavesu(r0, s0), self.rozsah_klavesu(r1, s1));
            self.casti = vec![a, b];
            return AkciaS3::Prekresli(a.spoj(&b));
        }
        if prvy_rad != self.prvy_rad {
            // posun mriežky: len mriežka a jej posuvník (hlavička a klávesnica ostanú – A 7444298962); pri prechode
            // z hlavičky alebo klávesnice aj ich oblasť (H116: názov zameranej karty už v hlavičke nie je)
            let m = self.oblast_mriezky();
            return AkciaS3::Prekresli(match stara {
                ZonaKniznice::Klavesnica(..) => m.spoj(&self.oblast_klavesnice()),
                ZonaKniznice::Hlavicka(_) => m.spoj(&self.pas_hlavicky()),
                _ => m,
            });
        }
        // H116 (vlastník 8. 12.): názov zameranej karty je pod plagátom, nie v hlavičke – pás hlavičky len pri
        // zameraní v nej
        let oblast = |z: ZonaKniznice| match z {
            ZonaKniznice::Hlavicka(_) => self.pas_hlavicky(),
            ZonaKniznice::Klavesnica(r, s) => self.rozsah_klavesu(r, s),
            ZonaKniznice::Mriezka(i) => self.rozsah_karty(i),
        };
        // H57: časti – karty (s rezervou), pás hlavičky, kláves (nie spoločný obdĺžnik cez celú mriežku)
        let mut casti: Vec<Obdlznik> = Vec::new();
        for z in [stara, self.zona] {
            let c = match z {
                ZonaKniznice::Hlavicka(_) => vec![self.pas_hlavicky()],
                ZonaKniznice::Klavesnica(r, s) => vec![self.rozsah_klavesu(r, s)],
                ZonaKniznice::Mriezka(i) => vec![self.rozsah_karty(i)],
            };
            for o in c {
                if !casti.contains(&o) {
                    casti.push(o);
                }
            }
        }
        let spolu = oblast(stara).spoj(&oblast(self.zona));
        self.casti = casti;
        AkciaS3::Prekresli(spolu)
    }

    /// H57: časti poslednej oblasti `Prekresli` – zmenené body ležia len v nich (pri pohybe stará a nová karta
    /// a pás hlavičky). Prázdne = celá oblasť. Platí do ďalšej udalosti.
    pub fn casti_prekreslenia(&self) -> &[Obdlznik] {
        &self.casti
    }

    /// H57 (A 7483156962 bod 3): nakreslí len oblasť `o` – výrez bod po bode rovnaký ako ten istý kus z
    /// [`Self::kresli`] (vráti skutočný obdĺžnik na celých obrazových bodoch a obraz).
    pub fn kresli_oblast(&self, v: &Vzhlad, mierka: f32, o: Obdlznik) -> (Obdlznik, Platno) {
        let k = self.kresli_s(v, mierka, Some(&[o]));
        crate::kreslenie::vyrez(&k, o)
    }

    /// H57: nakreslí naraz len časti `casti` a vráti výrez každej (ako [`Self::kresli_oblast`]).
    pub fn kresli_casti(&self, v: &Vzhlad, mierka: f32, casti: &[Obdlznik]) -> Vec<(Obdlznik, Platno)> {
        let mut k = Kreslic::novy(self.stupnica.sirka_plochy, H, mierka, v.tema.okolie);
        self.kresli_casti_do(&mut k, v, casti)
    }

    /// Zameria kartu `i` a posunie mriežku, aby bol jej rad celý na obrazovke.
    fn zameraj_kartu(&mut self, i: usize) {
        self.zona = ZonaKniznice::Mriezka(i);
        let rad = i / self.roz.stlpcov;
        let vidno = self.radov_na_obrazovke();
        if rad < self.prvy_rad {
            self.prvy_rad = rad;
        } else if rad >= self.prvy_rad + vidno {
            self.prvy_rad = rad + 1 - vidno;
        }
    }

    fn pis(&mut self, c: char) -> AkciaS3 {
        if self.zalozka != Zalozka::Hladat
            || self.hladaj.chars().count() >= NAJDLHSIE_HLADANIE
            || c.is_control()
        {
            return AkciaS3::Nic;
        }
        // H411: vkladá sa na miesto kurzora (◀ ▶); medzera nie na začiatku ani vedľa inej medzery
        let znaky: Vec<char> = self.hladaj.chars().collect();
        let k = self.kurzor_textu.min(znaky.len());
        if c == ' ' && (k == 0 || znaky[k - 1] == ' ' || znaky.get(k) == Some(&' ')) {
            return AkciaS3::Nic;
        }
        let pred = self.stav_mriezky_hladania();
        let bajt = self.hladaj.char_indices().nth(k).map_or(self.hladaj.len(), |(i, _)| i);
        self.hladaj.insert(bajt, c);
        self.kurzor_textu = k + 1;
        self.upravene = true;
        self.nova_ziadost();
        self.po_zmene_textu(pred)
    }

    fn zmaz(&mut self) -> AkciaS3 {
        // H411: maže sa znak pred kurzorom
        let k = self.kurzor_textu.min(self.hladaj.chars().count());
        if self.zalozka != Zalozka::Hladat || k == 0 {
            return AkciaS3::Nic;
        }
        let pred = self.stav_mriezky_hladania();
        let bajt = self.hladaj.char_indices().nth(k - 1).map_or(0, |(i, _)| i);
        self.hladaj.remove(bajt);
        self.kurzor_textu = k - 1;
        self.upravene = true;
        self.nova_ziadost();
        self.po_zmene_textu(pred)
    }

    /// **H437:** zmaže `zmaz` znakov pred kurzorom a vloží `vloz` (T9 – nahradenie znaku, prediktívne slovo).
    fn uprav(&mut self, zmaz: usize, vloz: &str) -> AkciaS3 {
        if self.zalozka != Zalozka::Hladat {
            return AkciaS3::Nic;
        }
        let mut znaky: Vec<char> = self.hladaj.chars().collect();
        let k = self.kurzor_textu.min(znaky.len());
        let od = k.saturating_sub(zmaz);
        let vloz: Vec<char> = vloz.chars().filter(|c| !c.is_control()).collect();
        let miesto = NAJDLHSIE_HLADANIE.saturating_sub(znaky.len() - (k - od));
        let vloz = &vloz[..vloz.len().min(miesto)];
        znaky.splice(od..k, vloz.iter().copied());
        let novy: String = znaky.into_iter().collect();
        if novy == self.hladaj {
            return AkciaS3::Nic;
        }
        let pred = self.stav_mriezky_hladania();
        self.hladaj = novy;
        self.kurzor_textu = od + vloz.len();
        self.upravene = true;
        self.nova_ziadost();
        self.po_zmene_textu(pred)
    }

    /// **H458:** čo ukazuje mriežka hľadania (počet titulov, chyba, výzva „Napíšte…“, „Načítavam…“).
    fn stav_mriezky_hladania(&self) -> (usize, bool, bool, bool) {
        (
            self.polozky.len(),
            self.chyba,
            self.hladaj.trim().is_empty(),
            self.caka.is_some() || self.pripravena.is_some(),
        )
    }

    /// **H458 (vlastník 25. 12. na 02: „v hľadaní, keď klikám na písmenká, niečo strašne zdržiava písanie“):** po
    /// zmene textu sa prekreslí len pole; mriežka (a posuvník) len keď sa zmenilo, čo ukazuje (výsledky zmizli,
    /// výzva ↔ „Načítavam…“) – predtým celá obrazovka s klávesnicou pri každom písmene. Hľadanie pošle hostiteľ až
    /// po pauze v písaní.
    fn po_zmene_textu(&mut self, pred: (usize, bool, bool, bool)) -> AkciaS3 {
        self.verzia = crate::domov::nova_verzia();
        if self.stav_mriezky_hladania() == pred {
            return AkciaS3::Prekresli(self.roz.pole);
        }
        let m = self.oblast_mriezky();
        self.casti = vec![self.roz.pole, m];
        AkciaS3::Prekresli(self.roz.pole.spoj(&m))
    }

    /// **H437:** číslica ovládača v Hľadať: prediktívne podľa slovníka titulov (voľba), inak viacnásobné stlačenie
    /// (2 = a b c á ä č 2 …, 0 = medzera, 1 = interpunkcia); pri poli pás znakov čakajúcej číslice.
    fn cislica(&mut self, d: u8) -> AkciaS3 {
        self.ukaz_t9 = true;
        if crate::pisanie::prediktivne() && !self.slovnik.je_prazdny() {
            let uprava = match d {
                2..=9 => {
                    let pred: String = self.hladaj.chars().take(self.kurzor_textu()).collect();
                    let slovo =
                        pred.rsplit(' ').next().filter(|_| self.predikcia.pise_slovo()).unwrap_or_default();
                    let slovo = slovo.to_string();
                    self.predikcia.cislica(d, &self.slovnik, Some(&slovo))
                }
                1 => self.predikcia.dalsi(&self.slovnik),
                _ => None,
            };
            if let Some(u) = uprava {
                self.t9.zabudni();
                let a = self.uprav(u.zmaz, &u.vloz);
                return if a == AkciaS3::Nic { AkciaS3::Prekresli(self.roz.pole) } else { a };
            }
            self.predikcia.koniec();
        }
        let r = crate::klavesnica::rozlozenie(self.jazyk);
        let znaky = crate::pisanie::znaky_cislice(d, crate::pisanie::Druh::Hladanie, r);
        let a = match self.t9.stlac(d, znaky, std::time::Instant::now()) {
            Some(crate::pisanie::ZnakT9::Pridaj(c)) => self.pis(c),
            Some(crate::pisanie::ZnakT9::Nahrad(c)) => self.uprav(1, &c.to_string()),
            None => AkciaS3::Nic,
        };
        if a == AkciaS3::Nic { AkciaS3::Prekresli(self.roz.pole) } else { a }
    }

    /// Prepne knižnicu na `z` (napr. z ľavého menu); tá istá po chybe servera = nový pokus.
    pub fn prepni(&mut self, z: Zalozka) -> AkciaS3 {
        self.verzia = crate::domov::nova_verzia();
        self.panel = None;
        if z == self.zalozka {
            // OK na vybranej záložke po chybe servera = skúsiť znova
            if !self.chyba {
                return AkciaS3::Nic;
            }
            if self.polozky.is_empty() {
                self.nova_ziadost();
            } else {
                self.chyba = false;
            }
            return self.cela();
        }
        self.zalozka = z;
        // H207: Hľadať – zameranie na poli, klávesnica až po vstupe do poľa
        self.klavesnica = false;
        self.rozloz();
        self.zona = ZonaKniznice::Hlavicka(0);
        self.nova_ziadost();
        self.cela()
    }

    fn kluc(&mut self, k: Kluc) -> AkciaS3 {
        // H437: iný kláves ako číslica – ďalšia číslica začne nový znak, slovo skončilo, pás znakov zmizne
        let pas = std::mem::take(&mut self.ukaz_t9);
        if !matches!(k, Kluc::Cislica(_)) {
            self.t9.zabudni();
            self.predikcia.koniec();
        }
        let a = self.kluc_bez_pasu(k);
        // ◀ bez pohybu ostáva Nic – hostiteľ podľa toho otvorí ľavé menu (H70) a prekreslí celú obrazovku
        if !pas || self.zalozka != Zalozka::Hladat || (a == AkciaS3::Nic && k == Kluc::Vlavo) {
            return a;
        }
        match a {
            AkciaS3::Nic => AkciaS3::Prekresli(self.roz.pole),
            AkciaS3::Prekresli(o) => AkciaS3::Prekresli(o.spoj(&self.roz.pole)),
            a => a,
        }
    }

    fn kluc_bez_pasu(&mut self, k: Kluc) -> AkciaS3 {
        // H420: hostiteľ prepol rozloženie (ľavý Alt + Shift na USB klávesnici) – len prekresliť klávesnicu
        if k == Kluc::Rozlozenie {
            return self.prekresli_rozlozenie();
        }
        // H194: kláves v obsahu – čakanie na tituly po ▶ z menu sa ruší (zameranie si človek zvolil sám)
        self.do_mriezky = false;
        // H248: okno Vymazať všetko – klávesy len jemu
        if let Some(o) = self.okno_mazania {
            return self.kluc_okna(o, k);
        }
        if let Some(p) = self.panel {
            return self.kluc_panela(p, k);
        }
        let (stara, prvy) = (self.zona, self.prvy_rad);
        let n = self.roz.stlpcov;
        match (self.zona, k) {
            // tituly zoznamu: hlavička je len meno zoznamu – Späť zavrie, Dole do mriežky, Hore z prvého radu nič;
            // H248: v Obľúbených vpravo „Vymazať všetko“ (Hore z prvého radu naň, OK = okno s potvrdením)
            (ZonaKniznice::Hlavicka(_), k) if self.zoznam.is_some() => match k {
                Kluc::Dole if !self.polozky.is_empty() => self.zameraj_kartu(self.prvy_rad * n),
                Kluc::Ok if self.prvky_hlavicky().contains(&PrvokHlavicky::VymazatVsetko) => {
                    self.okno_mazania =
                        Some(OknoMazania::Otazka { pocet: self.pocet_na_mazanie(), ano: false });
                    return self.cela();
                }
                Kluc::Spat => return AkciaS3::Zavriet,
                _ => return AkciaS3::Nic,
            },
            (ZonaKniznice::Mriezka(i), Kluc::Hore)
                if self.zoznam.is_some() && i < n && !self.prvky_hlavicky().is_empty() =>
            {
                self.zona = ZonaKniznice::Hlavicka(0);
            }
            (ZonaKniznice::Mriezka(i), Kluc::Hore | Kluc::Spat) if self.zoznam.is_some() && i < n => {
                return if k == Kluc::Spat { AkciaS3::Zavriet } else { AkciaS3::Nic };
            }
            (ZonaKniznice::Mriezka(_), Kluc::Spat) if self.zoznam.is_some() => return AkciaS3::Zavriet,
            // Filmy a Seriály: napísané písmeno (alebo číslica ako na telefóne) skočí na ďalší titul, ktorý ním
            // začína (vlastník 6. 12., `tv::zoznam`); v Hľadať sa znaky píšu do poľa
            (z, k) if self.zalozka != Zalozka::Hladat && crate::zoznam::je_skok(k) => {
                let od = match z {
                    ZonaKniznice::Mriezka(i) => i,
                    _ => self.polozky.len().saturating_sub(1),
                };
                match crate::zoznam::skok(self.polozky.iter().map(|p| p.nazov.as_str()), od, k) {
                    Some(i) if self.zona != ZonaKniznice::Mriezka(i) => self.zameraj_kartu(i),
                    _ => return AkciaS3::Nic,
                }
            }
            // H41: v mriežke o stranu (CH±, Page Up / Page Down – rady na obrazovke × stĺpce) a prvý / posledný
            // titul (Home / End) – `tv::zoznam`
            (ZonaKniznice::Mriezka(i), k) if crate::zoznam::je_presun(k) => {
                let strana = self.radov_na_obrazovke() * n;
                match crate::zoznam::presun(k, i, self.polozky.len(), strana) {
                    Some(ni) if ni != i => self.zameraj_kartu(ni),
                    _ => return AkciaS3::Nic,
                }
            }
            // H437: číslice ovládača v Hľadať – ako na telefóne (viacnásobné stlačenie, voliteľne prediktívne)
            (_, Kluc::Cislica(d)) if self.zalozka == Zalozka::Hladat => {
                let a = self.cislica(d);
                self.z_klavesnice = true;
                return a;
            }
            (_, Kluc::Znak(c)) => {
                let a = self.pis(c.to_lowercase().next().unwrap_or(c));
                self.z_klavesnice = self.zalozka == Zalozka::Hladat;
                return a;
            }
            (_, Kluc::Zmaz) => {
                let a = self.zmaz();
                self.z_klavesnice = self.zalozka == Zalozka::Hladat;
                return a;
            }
            // H209 D3: Enter po písaní z USB klávesnice vyhľadá aj pri klávesnici na obrazovke (nestlačí kláves)
            (ZonaKniznice::Klavesnica(..), Kluc::Ok) if self.z_klavesnice => {
                self.z_klavesnice = false;
                return self.vyhladaj();
            }
            (ZonaKniznice::Hlavicka(i), k) => {
                let prvky = self.prvky_hlavicky();
                match k {
                    Kluc::Vlavo if i > 0 => self.zona = ZonaKniznice::Hlavicka(i - 1),
                    Kluc::Vpravo if i + 1 < prvky.len() => self.zona = ZonaKniznice::Hlavicka(i + 1),
                    // H207: Hľadať – z poľa a tlačidla dole na klávesnicu (keď je), inak na výsledky
                    Kluc::Dole if self.zalozka == Zalozka::Hladat && self.klavesnica => {
                        let s = if i == 0 { 0 } else { STLPCOV_KLAVESNICE - 1 };
                        self.zona = ZonaKniznice::Klavesnica(0, s);
                        self.ciel_klav = s;
                    }
                    Kluc::Dole if self.zalozka == Zalozka::Hladat && self.polozky.is_empty() => {
                        return AkciaS3::Nic;
                    }
                    Kluc::Dole if !self.polozky.is_empty() => self.zameraj_kartu(self.prvy_rad * n),
                    // po chybe servera OK na hlavičke aj skúsi znova (a urobí, čo prvok robí)
                    Kluc::Ok if self.chyba && self.polozky.is_empty() => {
                        self.nova_ziadost();
                        return self.kluc(Kluc::Ok);
                    }
                    Kluc::Ok => match prvky.get(i) {
                        // H207: pole – po písaní z USB klávesnice Enter vyhľadá, inak vstup do poľa (klávesnica);
                        // tlačidlo Hľadať vyhľadá
                        Some(PrvokHlavicky::Pole) if self.upravene && !self.hladaj.trim().is_empty() => {
                            return self.vyhladaj();
                        }
                        Some(PrvokHlavicky::Pole) => {
                            self.ukaz_klavesnicu();
                            return self.cela();
                        }
                        Some(PrvokHlavicky::Hladaj) => return self.vyhladaj(),
                        // H172: Náhodný výber – ďalšie návrhy, panel filtrov náhodného výberu
                        Some(PrvokHlavicky::Dalsie) => return self.navrhy(true),
                        Some(PrvokHlavicky::MojeFiltre) => return self.otvor_moje_filtre(),
                        Some(PrvokHlavicky::Vymazat) => return self.vymaz_filtre(),
                        Some(PrvokHlavicky::Filtre) if self.rezim_nahodny => {
                            return self.otvor_filtre_nahodneho();
                        }
                        // H121: zoznam Filtre so zameraným zvoleným zoradením
                        Some(PrvokHlavicky::Filtre) => {
                            let z = self
                                .volby()
                                .iter()
                                .position(|v| *v == VolbaKniznice::Zoradenie(self.triedenie, self.opacne))
                                .unwrap_or(0);
                            self.panel = Some(Panel::Volby(z));
                            return self.cela();
                        }
                        // H248: v zozname rieši vetva zoznamu vyššie (sem nepríde)
                        Some(PrvokHlavicky::VymazatVsetko) | None => return AkciaS3::Nic,
                    },
                    Kluc::Spat => return AkciaS3::Zavriet,
                    _ => return AkciaS3::Nic,
                }
            }
            (ZonaKniznice::Klavesnica(rad, s), k) => {
                // H209 D3: kláves obrazovky (šípky, OK) – ďalší Enter už nie je z USB klávesnice
                self.z_klavesnice = false;
                let (od, _) = rozpatie(rad, s);
                match k {
                    // H437: dookola – ▼ z dolného radu do prvého, ▶ na konci radu do výsledkov (keď sú), inak na
                    // začiatok radu; ▲ ▼ držia stĺpec (aj cez široký medzerník). ◀ na začiatku radu nejde dookola:
                    // vráti Nic a hostiteľ otvorí ľavé menu (H70, vlastník 7. 12.)
                    Kluc::Vlavo | Kluc::Vpravo | Kluc::Hore | Kluc::Dole => {
                        let z = crate::pisanie::Zameranie { rad, stlpec: od, ciel: self.ciel_klav };
                        let okraje = crate::pisanie::Okraje {
                            vlavo: false,
                            vpravo: self.polozky.is_empty(),
                            hore: false,
                            dole: true,
                        };
                        let smer = crate::pisanie::Smer::z_klucu(k).unwrap_or(crate::pisanie::Smer::Vlavo);
                        match crate::pisanie::pohyb(&self.rady_klav(), z, smer, okraje) {
                            Some(n) => {
                                self.zona = ZonaKniznice::Klavesnica(n.rad, n.stlpec);
                                self.ciel_klav = n.ciel;
                            }
                            None if k == Kluc::Vpravo => {
                                // do mriežky: rad karty najbližší výške klávesu
                                let ky = self.klaves(rad, s).map_or(0.0, |o| o.y + o.h / 2.0);
                                let r = (((ky - self.roz.mriezka.y) / self.roz.rad_h).floor() as usize)
                                    .min(self.radov_na_obrazovke() - 1);
                                let i = ((self.prvy_rad + r) * n).min(self.polozky.len() - 1);
                                self.zameraj_kartu(i / n * n);
                            }
                            // H207: z prvého radu hore do poľa (v hlavičke)
                            None if k == Kluc::Hore => self.zona = ZonaKniznice::Hlavicka(0),
                            None => return AkciaS3::Nic,
                        }
                    }
                    Kluc::Ok => {
                        return match self.klavesa(rad, s) {
                            Some(Klavesa::Znak(c)) => self.pis(c),
                            Some(Klavesa::Medzera) => self.pis(' '),
                            Some(Klavesa::Zmaz) => self.zmaz(),
                            Some(Klavesa::Potvrd) => self.vyhladaj(),
                            // H411: kurzor v texte – prekreslí sa len pole
                            Some(Klavesa::KurzorVlavo) | Some(Klavesa::KurzorVpravo) => {
                                let dlzka = self.hladaj.chars().count();
                                let k = self.kurzor_textu.min(dlzka);
                                let novy = if self.klavesa(rad, s) == Some(Klavesa::KurzorVlavo) {
                                    k.saturating_sub(1)
                                } else {
                                    (k + 1).min(dlzka)
                                };
                                if novy == self.kurzor_textu {
                                    return AkciaS3::Nic;
                                }
                                self.kurzor_textu = novy;
                                self.verzia = crate::domov::nova_verzia();
                                AkciaS3::Prekresli(self.roz.pole)
                            }
                            // H420: 🌐 – ďalšie povolené rozloženie (spoločné s USB klávesnicou); prekreslí sa
                            // len klávesnica (QWERTZ/QWERTY, skratka na medzerníku)
                            Some(Klavesa::Rozlozenie) => {
                                crate::klavesnica::dalsie_rozlozenie(self.jazyk);
                                self.prekresli_rozlozenie()
                            }
                            // H411: iná strana – prekreslí sa len klávesnica, zameranie ostáva na mieste
                            Some(Klavesa::Strana(st)) => {
                                self.strana_klav = st;
                                self.verzia = crate::domov::nova_verzia();
                                AkciaS3::Prekresli(self.oblast_klavesnice())
                            }
                            // v hľadaní nie sú (len pole textu a adresa)
                            Some(Klavesa::Vloz(_) | Klavesa::Velke) | None => AkciaS3::Nic,
                        };
                    }
                    // H207: Späť z klávesnice – klávesnica zmizne, zameranie na poli (ďalšie Späť zavrie). H411: Späť
                    // nemaže – ako na klávesniciach televízorov (Android TV, YouTube): mazanie Späťom by nečakane
                    // zmazalo text, keď chce používateľ len odísť; mazanie je kláves ⌫ a kláves Zmazať ovládača
                    // či USB klávesnice
                    Kluc::Spat => {
                        self.klavesnica = false;
                        self.rozloz();
                        self.zona = ZonaKniznice::Hlavicka(0);
                        self.prvy_rad = 0;
                        return self.cela();
                    }
                    _ => return AkciaS3::Nic,
                }
            }
            (ZonaKniznice::Mriezka(i), k) => {
                let pocet = self.polozky.len();
                match k {
                    Kluc::Vlavo if i % n > 0 => self.zameraj_kartu(i - 1),
                    Kluc::Vlavo if self.zalozka == Zalozka::Hladat && self.klavesnica => {
                        // späť na klávesnicu: rad klávesu vo výške karty
                        let ky = self.karta(i).y + self.roz.karta_h / 2.0;
                        let rad = (0..RADOV_KLAVESNICE)
                            .min_by_key(|&r| {
                                self.klaves(r, 0).map_or(i32::MAX, |o| (o.y + o.h / 2.0 - ky).abs() as i32)
                            })
                            .unwrap_or(0);
                        self.zona = ZonaKniznice::Klavesnica(rad, rozpatie(rad, STLPCOV_KLAVESNICE - 1).0);
                        self.ciel_klav = STLPCOV_KLAVESNICE - 1;
                    }
                    Kluc::Vpravo if i % n + 1 < n && i + 1 < pocet => self.zameraj_kartu(i + 1),
                    Kluc::Hore if i >= n => self.zameraj_kartu(i - n),
                    Kluc::Hore if self.prvky_hlavicky().is_empty() => return AkciaS3::Nic,
                    Kluc::Hore => {
                        self.zona = self.hlavne_v_hlavicke();
                        self.prvy_rad = 0;
                    }
                    Kluc::Dole if i + n < pocet => self.zameraj_kartu(i + n),
                    // posledný neúplný rad: na poslednú kartu
                    Kluc::Dole if i / n < (pocet - 1) / n => self.zameraj_kartu(pocet - 1),
                    Kluc::Ok => return AkciaS3::Otvor(self.polozky[i].id.clone()),
                    Kluc::Spat => {
                        // H207: Hľadať – z výsledkov na pole (s klávesnicou na prvý kláves)
                        self.ciel_klav = 0;
                        self.zona = if self.zalozka == Zalozka::Hladat && self.klavesnica {
                            ZonaKniznice::Klavesnica(0, 0)
                        } else {
                            self.hlavne_v_hlavicke()
                        };
                        self.prvy_rad = 0;
                    }
                    _ => return AkciaS3::Nic,
                }
            }
        }
        if self.zona == stara && self.prvy_rad == prvy {
            return AkciaS3::Nic;
        }
        self.presun(stara, prvy)
    }

    // ------------------------------------------------------------------------------------------ kreslenie

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        self.kresli_s(v, mierka, None)
    }

    fn kresli_s(&self, v: &Vzhlad, mierka: f32, oblast: Option<&[Obdlznik]>) -> Kreslic {
        let mut k = Kreslic::novy(self.stupnica.sirka_plochy, H, mierka, v.tema.okolie);
        self.kresli_s_do(&mut k, v, oblast);
        k
    }

    /// H57 (A 7483156962 bod 6): nakreslí obrazovku do kresliča `k` (jeho mierka) – plátno a písmo (pamäť znakov) sa
    /// znova použijú, nová pamäť len pri inom rozmere. Bod po bode ako [`Self::kresli`].
    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad) {
        k.priprav(self.stupnica.sirka_plochy, H, v.tema.okolie);
        self.kresli_s_do(k, v, None);
    }

    /// H57: ako [`Self::kresli_casti`], ale do kresliča `k` (bez novej pamäte).
    pub fn kresli_casti_do(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        casti: &[Obdlznik],
    ) -> Vec<(Obdlznik, Platno)> {
        k.priprav(self.stupnica.sirka_plochy, H, v.tema.okolie);
        // H207: každá časť zvlášť s orezaním (ako IPTV – H120): pozadie sa kopíruje a tvary kreslia len v časti
        // (pri pohybe po klávesnici dva klávesy namiesto celej obrazovky pozadia)
        let (pw, ph, m) = (k.p.sirka, k.p.vyska, k.mierka);
        let vysledok = casti
            .iter()
            .map(|&o| {
                let x0 = ((o.x * m).floor().max(0.0) as usize).min(pw);
                let y0 = ((o.y * m).floor().max(0.0) as usize).min(ph);
                let x1 = (((o.x + o.w) * m).ceil().max(0.0) as usize).min(pw).max(x0);
                let y1 = (((o.y + o.h) * m).ceil().max(0.0) as usize).min(ph).max(y0);
                k.nastav_orez(Some((x0, y0, x1, y1)));
                self.kresli_s_do(k, v, Some(&[o]));
                crate::kreslenie::vyrez(k, o)
            })
            .collect();
        k.nastav_orez(None);
        vysledok
    }

    /// `oblast` = kresliť len prvky, ktoré do nej zasahujú (zvyšok plátna je len pozadie).
    fn kresli_s_do(&self, k: &mut Kreslic, v: &Vzhlad, oblast: Option<&[Obdlznik]>) {
        let mierka = k.mierka;
        let dnu = |r: Obdlznik| oblast.is_none_or(|o| o.iter().any(|o| o.prekryva(&r)));
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        prvky_tv::pozadie_domova(k, t, PozadieDomova::Farebne, None, st.okraje);
        if dnu(self.pas_hlavicky()) {
            self.kresli_hlavicku(k, v);
        }
        if self.zalozka == Zalozka::Hladat && self.klavesnica && dnu(self.oblast_klavesnice()) {
            self.kresli_klavesnicu(k, v, &dnu);
        }
        // H248: okno Vymazať všetko nad stmavenou hlavičkou – mriežka sa pod ním nekreslí (texty okna by sa s názvami
        // kariet prekrývali; priebeh tak prekreslí len okno nad pozadím)
        if let Some(o) = self.okno_mazania {
            k.clona(0.0, 0.0, self.stupnica.sirka_plochy, H, 0x000000, 150);
            if dnu(self.rozsah_okna()) {
                self.kresli_okno_mazania(k, v, o);
            }
            return;
        }
        // mriežka; pri otvorenom paneli len karty vľavo od neho (panel je nepriehľadný – texty pod ním by sa
        // prekrývali s jeho textami)
        let hranica = if self.panel.is_some() {
            self.rozmer_panela().0.x - r(16.0)
        } else {
            self.stupnica.sirka_plochy
        };
        let n = ro.stlpcov;
        let od = self.prvy_rad * n;
        let vidno = self.radov_na_obrazovke();
        let mut obrazky = self.obrazky.borrow_mut();
        for i in od..((self.prvy_rad + vidno + 1) * n).min(self.polozky.len()) {
            let cely = i / n < self.prvy_rad + vidno;
            let zamerana =
                cely && self.aktivny && self.panel.is_none() && self.zona == ZonaKniznice::Mriezka(i);
            // kam karta naozaj kreslí: zameraná so zväčšením, tieňom a textami, inak karta a texty pod ňou
            let stlpec = self.stlpec(i);
            let kresba = if zamerana {
                self.rozsah_karty(i)
            } else {
                Obdlznik::novy(stlpec.x - 4.0, stlpec.y - 4.0, stlpec.w + 8.0, self.roz.rad_h + 8.0)
            };
            if !dnu(kresba) || stlpec.x + stlpec.w > hranica {
                continue;
            }
            // karta na celé obrazové body a plagát presne na jej rozmer – vnútro sa len kopíruje
            let o = karta_na_body(&mut obrazky, &self.polozky[i].id, self.karta(i), mierka);
            let p = &self.polozky[i];
            let st_ = stitky(j, p);
            // H116: názov a rok v celej šírke stĺpca (dlhší názov v dvoch riadkoch)
            let (nazov, podnazov) = nazov_a_podnazov(k, j, p, stlpec.w, st.rok_karty());
            let karta = KartaPlagatu {
                obraz: obrazky.get(&p.id).map(|p| p.obrazok()),
                nazov: &nazov,
                podnazov: podnazov.as_deref(),
                priebeh: if p.pouzivatel.pozrete { None } else { p.pouzivatel.priebeh.map(|x| x as f32) },
                stitky: [st_.first().map(|s| s.as_str()), st_.get(1).map(|s| s.as_str())],
                tlmena: !p.dostupne,
            };
            if !cely && o.y > H - st.akcia_y() {
                continue;
            }
            let texty = texty_karty(st, stlpec.x, stlpec.w);
            prvky_tv::karta_plagatu_v_stlpci(
                k,
                t,
                &karta,
                (o.x, o.y, o.w, o.h),
                st.popis,
                texty,
                zamerana,
                !cely,
            );
            // H190 D2: ★ na karte v Obľúbených
            if p.pouzivatel.oblubene {
                super::plagat::hviezda_oblubenych(k, t, st, (o.x, o.y, o.w, o.h), zamerana);
            }
        }
        // posuvník: načítané rady (a jeden navyše, keď server má ďalšiu stranu)
        let w = r(prvky_tv::SIRKA_POSUVNIKA);
        let radov = self.polozky.len().div_ceil(n) + usize::from(self.kurzor.is_some());
        let vyska = (vidno as f32 * ro.rad_h).min(ro.mriezka.h);
        if dnu(Obdlznik::novy(pravy(&self.stupnica) - w - 4.0, ro.mriezka.y - 4.0, w + 8.0, vyska + 8.0)) {
            prvky_tv::posuvnik(
                k,
                t,
                pravy(&self.stupnica) - w,
                ro.mriezka.y,
                w,
                vyska,
                self.prvy_rad as f32,
                vidno as f32,
                radov as f32,
            );
        }
        // stav mriežky: načítava sa, nič, chyba, napíšte
        if self.polozky.is_empty() && dnu(self.oblast_mriezky()) {
            let kluc = if self.rezim_nahodny {
                match self.stav_nahodneho {
                    StavNahodneho::Chyba => "s3.kniznica.chyba",
                    // H207: filter krajiny, ale žiadny titul krajinu nemá (server S3 ju neposiela)
                    StavNahodneho::Nic
                        if self.nahodne.as_ref().is_some_and(|f| !f.krajiny.is_empty())
                            && self.krajiny_pozname().is_empty() =>
                    {
                        "s3.nahodny.krajina_bez_udajov"
                    }
                    StavNahodneho::Nic | StavNahodneho::Navrhy { .. } => "s3.nahodny.nic",
                    // H224: krajiny sa dopĺňajú – text s počtami nižšie
                    StavNahodneho::KrajinyDoplnaju { .. } => "s3.nahodny.krajiny_doplnaju",
                    StavNahodneho::PrilisVela => "s3.nahodny.prilis_vela",
                    StavNahodneho::Prazdny | StavNahodneho::Hladam => "s3.nahodny.hladam",
                    StavNahodneho::Vymazane => "s3.nahodny.vymazane",
                }
            } else if self.chyba {
                "s3.kniznica.chyba"
            } else if self.zalozka == Zalozka::Hladat && self.hladaj.trim().is_empty() {
                "s3.kniznica.napiste"
            } else if self.caka.is_some()
                || self.pripravena.is_some()
                || (self.doplna && self.zoznam.is_some())
            {
                // H392: verejný zoznam sa ešte dopĺňa – „Načítavam…“ (nie „Nič sa nenašlo.“)
                "s3.detail.nacitavam"
            } else if self.zoznam_oblubenych {
                // H190 D2: prázdne Obľúbené s radou, ako ich pridať
                "s3.oblubene.prazdne"
            } else {
                "s3.kniznica.nic"
            };
            let text = match self.stav_nahodneho {
                StavNahodneho::KrajinyDoplnaju { s_krajinou, titulov } if self.rezim_nahodny => {
                    texty::text_s(j, kluc, &[("n", &s_krajinou.to_string()), ("z", &titulov.to_string())])
                }
                _ => texty::text(j, kluc).to_string(),
            };
            let sirka = ro.mriezka.w.min(hranica - ro.mriezka.x);
            for riadok in prvky_tv::zalom(k, &text, sirka, st.text).iter().take(3).enumerate() {
                k.text(
                    riadok.1,
                    ro.mriezka.x,
                    ro.mriezka.y
                        + st.text.velkost
                        + riadok.0 as f32 * prvky_tv::rozstup_riadkov(st.text)
                        + r(8.0),
                    st.text,
                    t.text_druhy,
                );
            }
        }
        if let Some(p) = self.panel {
            // stmavená obrazovka a nepriehľadný panel (sklo nad stmaveným obrazom by text stlmilo)
            k.clona(0.0, 0.0, self.stupnica.sirka_plochy, H, 0x000000, 150);
            if dnu(self.oblast_panela()) {
                self.kresli_panel(k, v, p);
            }
        }
    }

    /// Panel zoradenia, filtrov alebo možností filtra: nadpis, riadky (zvolená možnosť plným krúžkom, pri filtroch
    /// hodnota vpravo), zameraný riadok s akcentovou plochou a rámikom, posuvník pri dlhom zozname.
    /// **H200 (nález H204 D3):** nadpis, riadky a zameraný riadok panela – to isté pre kreslenie aj skúšky (počet
    /// riadkov sa musí zhodovať s [`Self::riadkov_panela`]).
    fn obsah_panela(&self, j: texty::Jazyk, p: Panel) -> (String, Vec<RiadokPanela>, usize) {
        let nahodne = self.nahodne.clone().unwrap_or_default();
        // riadok filtra: meno a zvolená hodnota vpravo
        let riadok_filtra = |f: Filter, fi: &FiltreKniznice| -> RiadokPanela {
            let (m, i) = self.moznosti_filtra(j, f, fi);
            (texty::text(j, f.kluc()).to_string(), m.get(i).cloned(), None, false)
        };
        let moznosti = |f: Filter, fi: &FiltreKniznice| -> Vec<RiadokPanela> {
            let (m, i) = self.moznosti_filtra(j, f, fi);
            let mut v: Vec<RiadokPanela> =
                m.into_iter().enumerate().map(|(x, t)| (t, None, Some(x == i), false)).collect();
            if f == Filter::Zaner && self.zanre.is_none() {
                v.push((texty::text(j, "s3.detail.nacitavam").into(), None, None, false));
            }
            v
        };
        match p {
            Panel::Volby(z) => (
                texty::text(j, "s3.kniznica.filtre").into(),
                self.volby()
                    .iter()
                    .map(|v| match *v {
                        VolbaKniznice::Zoradenie(t_, o_) => (
                            texty::text(j, t_.kluc(o_)).to_string(),
                            None,
                            Some((t_, o_) == (self.triedenie, self.opacne)),
                            false,
                        ),
                        VolbaKniznice::Filter(f) => riadok_filtra(f, &self.filtre),
                    })
                    .collect(),
                z,
            ),
            Panel::Nahodne(z) => {
                let mut v: Vec<RiadokPanela> = self
                    .riadky_nahodneho()
                    .into_iter()
                    .map(|r| {
                        (texty::text(j, r.kluc()).to_string(), Some(nahodne.text_riadku(j, r)), None, false)
                    })
                    .collect();
                v.push((texty::text(j, "s3.nahodny.zobrazit").into(), None, None, false));
                (texty::text(j, "s3.nahodny.nadpis").into(), v, z)
            }
            Panel::Moznosti(f, z) => (texty::text(j, f.kluc()).into(), moznosti(f, &self.filtre), z),
            Panel::MojeFiltre(z) => {
                let zvolena = self.zvolena_sablona().map(|s| s.meno.clone());
                let mut v: Vec<RiadokPanela> = self
                    .sablony
                    .iter()
                    .map(|s| (s.meno.clone(), None, Some(zvolena.as_ref() == Some(&s.meno)), false))
                    .collect();
                v.push((texty::text(j, "s3.sablony.ulozit_sucasne").into(), None, None, false));
                // H200 (nález H204 D3): vždy – bez šablón cesta k Načítať z MOJE-FILTRE.TXT
                v.push((texty::text(j, "s3.sablony.upravit").into(), None, None, false));
                (texty::text(j, "s3.sablony.nadpis").into(), v, z)
            }
            Panel::UpravaSablon(z) => {
                let mut v: Vec<RiadokPanela> =
                    self.sablony.iter().map(|s| (s.meno.clone(), None, None, false)).collect();
                // H200: pod čiarou súbor MOJE-FILTRE.TXT (uložiť len keď je čo)
                if !self.sablony.is_empty() {
                    v.push((texty::text(j, "s3.sablony.do_suboru").into(), None, None, false));
                }
                v.push((texty::text(j, "s3.sablony.zo_suboru").into(), None, None, false));
                (texty::text(j, "s3.sablony.upravit_nadpis").into(), v, z)
            }
            Panel::PotvrdZmazanie(i, z) => (
                self.sablony.get(i).map_or_else(String::new, |s| s.meno.clone()),
                vec![
                    (texty::text(j, "s3.sablony.naozaj_zmazat").into(), None, None, false),
                    (texty::text(j, "s3.sablony.zrusit").into(), None, None, false),
                ],
                z,
            ),
            Panel::Sablona(i, z) => (
                self.sablony.get(i).map_or_else(String::new, |s| s.meno.clone()),
                vec![
                    (texty::text(j, "s3.sablony.premenovat").into(), None, None, false),
                    (texty::text(j, "s3.sablony.zmazat").into(), None, None, false),
                ],
                z,
            ),
            Panel::MoznostiNahodne(r, z) => {
                let mut v: Vec<RiadokPanela> = self
                    .moznosti_nahodneho(j, r)
                    .into_iter()
                    .map(|(_, t_, zvolena)| (t_, None, Some(zvolena), r.viac_hodnot()))
                    .collect();
                if r == RiadokNahodneho::Zaner && self.zanre.is_none() {
                    v.push((texty::text(j, "s3.detail.nacitavam").into(), None, None, false));
                }
                (texty::text(j, r.kluc()).into(), v, z)
            }
        }
    }

    /// **H200 (nález H204 D3):** texty riadkov otvoreného panela a zameraný riadok (skúšky – bez slepého pohybu).
    pub fn riadky_panela(&self, j: texty::Jazyk) -> Option<(Vec<String>, usize)> {
        let p = self.panel?;
        let (_, riadky, z) = self.obsah_panela(j, p);
        Some((riadky.into_iter().map(|r| r.0).collect(), z))
    }

    fn kresli_panel(&self, k: &mut Kreslic, v: &Vzhlad, p: Panel) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let (o, rh, pd) = self.rozmer_panela();
        k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, t.plocha);
        k.ram_dnu(o.x, o.y, o.w, o.h, R_VELKE, 2.0, t.okraj_silny);
        let (nadpis, riadky, zam) = self.obsah_panela(j, p);
        let x = o.x + pd;
        let w = o.w - 2.0 * pd;
        let nadpis = skrat(k, &nadpis, w, st.text);
        k.text(&nadpis, x, o.y + pd + HORE * st.text.velkost, st.text, t.text);
        if let Some(kl) = self.poznamka_panela() {
            let z0 = o.y + pd + (HORE - DOLE) * st.text.velkost + r(12.0) + HORE * st.popis.velkost;
            for (i, riadok) in prvky_tv::zalom(k, texty::text(j, kl), w, st.popis).iter().take(2).enumerate()
            {
                let z = z0 + i as f32 * prvky_tv::rozstup_riadkov(st.popis);
                k.text(riadok, x, z, st.popis, t.text_druhy);
            }
        }
        let y0 = o.y + pd + self.nadpis_panela();
        let vidno = self.riadkov_na_panel();
        let n = riadky.len();
        let pocet = n.min(vidno);
        let od = zam.saturating_sub(pocet.saturating_sub(1)).min(n - pocet);
        let posuvnik = n > vidno;
        let sirka_posuvnika = if posuvnik { r(prvky_tv::SIRKA_POSUVNIKA + 16.0) } else { 0.0 };
        let vyber = zmiesaj(t.plocha_vyssia, t.akcent, 70);
        let s_prepinacmi = riadky.iter().any(|r| r.2.is_some());
        // H172b: Moje filtre – čiara medzi šablónami a „+ Uložiť súčasné filtre“; H207: Krajina pôvodu – čiara za
        // najčastejšie pozeranými a za pevnými (pred abecednou časťou)
        let ciara_pred: Vec<usize> = match p {
            Panel::MojeFiltre(_) | Panel::UpravaSablon(_) if !self.sablony.is_empty() => {
                vec![self.sablony.len()]
            }
            Panel::MoznostiNahodne(RiadokNahodneho::Krajina, _) => {
                let (_, pozerane, pevne) = self.poradie_krajin();
                let mut c = vec![1 + pozerane + pevne];
                if pozerane > 0 {
                    c.insert(0, 1 + pozerane);
                }
                c
            }
            _ => Vec::new(),
        };
        for (i, (text, hodnota, prepinac, stvorec)) in riadky.iter().enumerate().skip(od).take(pocet) {
            let ry = y0 + (i - od) as f32 * rh;
            let (rx, rw, rv) = (x, w - sirka_posuvnika, rh - r(6.0));
            if ciara_pred.contains(&i) {
                k.obdlznik(rx + r(8.0), ry - r(4.0), rw - r(16.0), r(2.0).max(1.0), 0.0, t.okraj_silny);
            }
            let zamerany = i == zam && self.aktivny;
            if zamerany {
                k.obdlznik(rx, ry, rw, rv, r(12.0), vyber);
            }
            let mut tx = rx + r(16.0);
            if let (Some(zvolena), true) = (*prepinac, *stvorec) {
                // H172: zaškrtávacie políčko (viac hodnôt): zvolené plné s fajkou, ostatné obrys
                let rk = (st.text.velkost * 0.42).round();
                let (x0, y0) = (tx, ry + rv / 2.0 - rk);
                if zvolena {
                    k.obdlznik(x0, y0, 2.0 * rk, 2.0 * rk, r(6.0), t.text);
                    k.ikona(Ikona::Fajka, x0 + rk * 0.25, y0 + rk * 0.25, rk * 1.5, t.plocha);
                } else {
                    let hr = r(4.0).max(3.0);
                    k.ram(x0 + hr / 2.0, y0 + hr / 2.0, 2.0 * rk - hr, 2.0 * rk - hr, r(6.0), hr, t.text);
                }
                tx = x0 + 2.0 * rk + r(16.0);
            } else if let Some(zvolena) = *prepinac {
                // krúžok: zvolená plný, ostatné obrys (stav tvarom)
                let rk = (st.text.velkost * 0.42).round();
                let (cx, cy) = (tx + rk, ry + rv / 2.0);
                if zvolena {
                    k.kruh(cx, cy, rk, t.text);
                } else {
                    let hr = r(4.0).max(3.0);
                    k.ram(
                        cx - rk + hr / 2.0,
                        cy - rk + hr / 2.0,
                        2.0 * rk - hr,
                        2.0 * rk - hr,
                        rk - hr / 2.0,
                        hr,
                        t.text,
                    );
                }
                tx = cx + rk + r(16.0);
            } else if s_prepinacmi && hodnota.is_some() {
                // H121: riadok filtra medzi zoradeniami – text zarovnaný s textami za krúžkami
                tx += 2.0 * (st.text.velkost * 0.42).round() + r(16.0);
            }
            let zaklad = zakladna_v_strede(ry, rv, st.text);
            let koniec = rx + rw - r(16.0);
            match hodnota {
                Some(h) => {
                    // hodnota vpravo v plnej farbe textu, najviac polovica šírky
                    let h = skrat(k, h, (koniec - tx) * 0.5, st.text);
                    let hw = k.sirka(&h, st.text);
                    k.text(&h, koniec - hw, zaklad, st.text, t.text);
                    let txt = skrat(k, text, koniec - hw - r(24.0) - tx, st.text);
                    k.text(&txt, tx, zaklad, st.text, t.text);
                }
                None => {
                    let txt = skrat(k, text, koniec - tx, st.text);
                    k.text(&txt, tx, zaklad, st.text, t.text);
                }
            }
            if zamerany {
                prvky_tv::zameranie(k, t, rx, ry, rw, rv, r(12.0));
            }
        }
        if posuvnik {
            let pw = r(prvky_tv::SIRKA_POSUVNIKA);
            prvky_tv::posuvnik(
                k,
                t,
                o.x + o.w - pd - pw,
                y0,
                pw,
                vidno as f32 * rh - r(6.0),
                od as f32,
                vidno as f32,
                n as f32,
            );
        }
    }

    fn kresli_hlavicku(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let h = ro.hlavicka_h;
        let y = ro.hlavicka_y;
        if let Some((_, meno)) = &self.zoznam {
            // H248: Obľúbené – „Vymazať všetko“ vpravo (pilulka ako Filtre: ikona a text)
            let mut koniec = pravy(&self.stupnica);
            if self.prvky_hlavicky().contains(&PrvokHlavicky::VymazatVsetko) {
                let tl = self.tlacidlo_vymazat(k, j);
                let zamerany = self.aktivny
                    && self.panel.is_none()
                    && self.okno_mazania.is_none()
                    && self.zona == ZonaKniznice::Hlavicka(0);
                let fill = if zamerany {
                    zmiesaj(t.plocha_vyssia, t.akcent, 70)
                } else {
                    zmiesaj(t.plocha_vyssia, t.okolie, 128)
                };
                k.obdlznik(tl.x, tl.y, tl.w, tl.h, tl.h / 2.0, fill);
                let ik = (st.text.velkost * 0.8).round();
                k.ikona(Ikona::Odstranit, tl.x + r(24.0), tl.y + (tl.h - ik) / 2.0, ik, t.text);
                let zt = zakladna_v_strede(tl.y, tl.h, st.text);
                let txt = texty::text(j, "s3.oblubene.vymazat_vsetko");
                k.text(txt, tl.x + r(24.0) + ik + r(12.0), zt, st.text, t.text);
                if zamerany {
                    prvky_tv::zameranie(k, t, tl.x, tl.y, tl.w, tl.h, tl.h / 2.0);
                }
                koniec = tl.x - r(24.0);
            }
            // H172: hlásenie (Pridané do Obľúbených …), H248: výsledok mazania – nahradí nadpis do ďalšieho klávesu
            let hlasenie = match (self.hlasenie, &self.vysledok_mazania) {
                (Some(hl), _) => Some(texty::text(j, hl).to_string()),
                (None, Some(p)) => Some(Self::text_vysledku_mazania(j, p)),
                (None, None) => None,
            };
            if let Some(hl) = hlasenie {
                let txt = skrat(k, &hl, koniec - self.lavy, st.text);
                k.text(&txt, self.lavy, zakladna_v_strede(y, h, st.text), st.text, t.text);
                return;
            }
            // tituly zoznamu: meno zoznamu ako nadpis (H116: názov zameranej karty je pod plagátom – celá šírka)
            let meno = skrat(k, meno, koniec - self.lavy, st.nadpis);
            let zn = zakladna_v_strede(y, h, st.nadpis);
            k.text(&meno, self.lavy, zn, st.nadpis, t.text);
            // fronta C bod 1: riadok nápovedy medzi menom zoznamu a tlačidlom Vymazať všetko (čo sa zmestí)
            let x0 = self.lavy + k.sirka(&meno, st.nadpis) + r(48.0);
            napoveda::kresli_pri_nadpise(k, v, st, x0, koniec, zn, st.nadpis, &self.riadok_napovedy());
            return;
        }
        if self.rezim_nahodny {
            self.kresli_hlavicku_nahodneho(k, v);
            return;
        }
        if self.zalozka == Zalozka::Hladat {
            self.kresli_hlavicku_hladania(k, v);
            return;
        }
        // nadpis (Filmy, Seriály, Hľadať – prepína ľavé menu), vpravo „Filtre:“ so zoradením a filtrami
        let nadpis = texty::text(
            j,
            match self.zalozka {
                Zalozka::Filmy => "s3.kniznica.filmy",
                Zalozka::Serialy => "s3.kniznica.serialy",
                Zalozka::Hladat => "s3.kniznica.hladat",
            },
        );
        let nadpis_w = k.sirka(nadpis, st.nadpis) + r(32.0);
        let dostupne = pravy(&self.stupnica) - self.lavy;
        let mut x_nazov = self.lavy;
        let mut prvky_x = pravy(&self.stupnica);
        if !self.prvky_hlavicky().is_empty() {
            // H121 (vlastník 8. 12.): „**Filtre:** Pridané – najnovšie“ – tučný nadpis s dvojbodkou a zvolené
            // zoradenie a filtre; dlhý text sa skráti, pri veľkom písme bez nadpisu obrazovky
            let tucne = tucny(st.text);
            let stitok = texty::text(j, "s3.kniznica.filtre_nadpis");
            // medzera za dvojbodkou ako medzera písma (posúdenie H116: r(10) pri tučnom reze opticky zmizla)
            let (okraj, medzera) = (r(28.0), k.sirka(" ", st.text).max(r(10.0)) + r(4.0));
            let stitok_w = k.sirka(stitok, tucne);
            let cely = self.text_filtrov(j);
            let w_pre = |hodnota_w: f32| stitok_w + medzera + hodnota_w + 2.0 * okraj;
            let s_nadpisom = nadpis_w + w_pre(k.sirka(&cely, st.text).min(r(260.0))) <= dostupne;
            let miesto = if s_nadpisom { dostupne - nadpis_w } else { dostupne };
            let hodnota = skrat(k, &cely, miesto - w_pre(0.0), st.text);
            let wi = w_pre(k.sirka(&hodnota, st.text));
            if s_nadpisom {
                k.text(nadpis, self.lavy, zakladna_v_strede(y, h, st.nadpis), st.nadpis, t.text);
                x_nazov += nadpis_w;
            }
            let xi = pravy(&self.stupnica) - wi;
            prvky_x = xi;
            let zamerany = self.aktivny && self.panel.is_none() && self.zona == ZonaKniznice::Hlavicka(0);
            let fill = if zamerany {
                zmiesaj(t.plocha_vyssia, t.akcent, 70)
            } else {
                zmiesaj(t.plocha_vyssia, t.okolie, 128)
            };
            k.obdlznik(xi, y, wi, h, h / 2.0, fill);
            let zaklad = zakladna_v_strede(y, h, st.text);
            k.text(stitok, xi + okraj, zaklad, tucne, t.text);
            let farba = if zamerany || self.filtre.pocet() > 0 { t.text } else { t.text_druhy };
            k.text(&hodnota, xi + okraj + stitok_w + medzera, zaklad, st.text, farba);
            if zamerany {
                prvky_tv::zameranie(k, t, xi, y, wi, h, h / 2.0);
            }
        } else {
            k.text(nadpis, self.lavy, zakladna_v_strede(y, h, st.nadpis), st.nadpis, t.text);
            x_nazov += nadpis_w;
        }
        // H116 (vlastník 8. 12.: „netreba ho tam písať, názov je na posteri“): názov zameranej karty v hlavičke nie je
        let x1 = if prvky_x >= pravy(&self.stupnica) { pravy(&self.stupnica) } else { prvky_x - r(24.0) };
        let hlasenie = if self.nahodne_nic { Some("s3.kniznica.nahodne_nic") } else { self.hlasenie };
        if let Some(kluc_hlasenia) = hlasenie {
            // len keď sa zmestí viac ako „…“ (pri veľkom písme by výpustka zasahovala do tlačidiel)
            let txt = skrat(k, texty::text(j, kluc_hlasenia), x1 - x_nazov, st.text);
            if txt.chars().any(|c| c != '…') && k.sirka(&txt, st.text) <= x1 - x_nazov {
                k.text(&txt, x_nazov, zakladna_v_strede(y, h, st.text), st.text, t.text);
            }
        } else {
            // fronta C bod 1: riadok nápovedy medzi nadpisom a Filtrami (na mieste hlásenia; čo sa zmestí)
            let zn = zakladna_v_strede(y, h, st.nadpis);
            napoveda::kresli_pri_nadpise(
                k,
                v,
                st,
                x_nazov + r(16.0),
                x1,
                zn,
                st.nadpis,
                &self.riadok_napovedy(),
            );
        }
    }

    /// **H172:** hlavička Náhodného výberu: nadpis vľavo, vpravo pilulky (H172b: **Moje filtre ▾**, **Ďalšie návrhy**,
    /// **Filtre** a malé **Vymazať filtre**). **Nález
    /// H181 D3** (bod 3a – „malé písmo“): zvolené filtre v samostatnom riadku pod nadpisom malým písmom v druhej
    /// farbe („žiadny filter“); dlhé zhrnutie v dvoch riadkoch, až potom kratšie („Horor +2“) a výpustka.
    fn kresli_hlavicku_nahodneho(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let (y, h) = (ro.hlavicka_y, ro.hlavicka_h);
        let tucne = tucny(st.text);
        let okraj = r(24.0);
        let pravy_ = pravy(&self.stupnica);
        let zaklad = zakladna_v_strede(y, h, st.text);
        let filtre = self.nahodne.clone().unwrap_or_default();
        // H172b: zľava doprava Moje filtre ▾, Ďalšie návrhy, Filtre a malé Vymazať filtre (indexy 0–3); keď sa
        // nezmestia (malý televízor, veľké písmo): bez mena šablóny, potom len ikony (Moje filtre, Ďalšie návrhy,
        // Vymazať filtre) – Filtre vždy s textom
        let dalsie = texty::text(j, "s3.nahodny.dalsie");
        let ik = (st.text.velkost * 0.8).round();
        let ik_m = (st.popis.velkost * 0.8).round();
        let stitok = texty::text(j, "s3.kniznica.filtre");
        let w_filtre = okraj + k.sirka(stitok, tucne) + okraj;
        let vymazat = texty::text(j, "s3.nahodny.vymazat");
        let okraj_m = r(18.0);
        let zvolena = self.zvolena_sablona().map(|s| s.meno.as_str());
        let moje = texty::text(
            j,
            if zvolena.is_some() { "s3.sablony.tlacidlo_meno" } else { "s3.sablony.tlacidlo" },
        );
        let moje_bez = texty::text(j, "s3.sablony.tlacidlo");
        let w_troj = (st.text.velkost * 0.5).round();
        let medzera = k.sirka(" ", st.text).max(r(10.0)) + r(4.0);
        let dostupne = pravy_ - self.lavy;
        let (g1, g2, g3) = (r(16.0), r(16.0), r(12.0));
        let w_dalsie_t = okraj + ik + r(12.0) + k.sirka(dalsie, st.text) + okraj;
        let w_dalsie_i = okraj + ik + okraj;
        let w_vymazat_t = okraj_m + k.sirka(vymazat, st.popis) + okraj_m;
        let w_vymazat_i = okraj_m + ik_m + okraj_m;
        let w_moje_s = |t: &str| okraj + k.sirka(t, tucne) + r(12.0) + w_troj + okraj;
        let w_moje_i = okraj + ik + r(12.0) + w_troj + okraj;
        // (Moje filtre: text a meno | text | ikona, Ďalšie: text | ikona, Vymazať: text | ikona)
        let mut volba = None;
        for (uroven, (w_d, w_v)) in [
            (w_dalsie_t, w_vymazat_t),
            (w_dalsie_t, w_vymazat_t),
            (w_dalsie_t, w_vymazat_t),
            (w_dalsie_i, w_vymazat_t),
            (w_dalsie_i, w_vymazat_i),
        ]
        .into_iter()
        .enumerate()
        {
            let zvysok = dostupne - (g1 + w_d + g2 + w_filtre + g3 + w_v);
            let (w_m, meno) = match uroven {
                0 => match zvolena {
                    Some(m) => {
                        let miesto = (zvysok - w_moje_s(moje) - medzera).min(r(420.0));
                        let m = skrat(k, m, miesto.max(0.0), st.text);
                        if miesto < r(100.0) || !m.chars().any(|c| c != '…') {
                            continue;
                        }
                        (w_moje_s(moje) + medzera + k.sirka(&m, st.text), Some(m))
                    }
                    None => (w_moje_s(moje), None),
                },
                1 => (w_moje_s(moje_bez), None),
                _ => (w_moje_i, None),
            };
            if w_m <= zvysok || uroven == 4 {
                volba = Some((uroven, w_m, meno, w_d, w_v));
                break;
            }
        }
        let (uroven, w_moje, meno, w_dalsie, w_vymazat) = volba.expect("posledná úroveň vždy");
        let x_vymazat = pravy_ - w_vymazat;
        let x_filtre = x_vymazat - g3 - w_filtre;
        let x_dalsie = x_filtre - g2 - w_dalsie;
        let x_moje = x_dalsie - g1 - w_moje;
        let miesto = x_moje - r(24.0) - self.lavy;
        // H200: hlásenie, ktoré sa vedľa tlačidiel nezmestí celé (veľké písmo, meno šablóny), ide do riadku
        // zvolených filtrov pod hlavičkou (celá šírka) – namiesto zhrnutia do ďalšieho klávesu
        let hlasenie_v_riadku =
            self.hlasenie.map(|hl| texty::text(j, hl)).filter(|h| k.sirka(h, st.text) > miesto);
        if let (Some(hl), None) = (self.hlasenie, hlasenie_v_riadku) {
            // H172: hlásenie (Pridané do Obľúbených …) namiesto nadpisu do ďalšieho klávesu
            k.text(texty::text(j, hl), self.lavy, zaklad, st.text, t.text);
        } else {
            // H172b: nadpis len celý (skrátený „Náhod…“ nepomáha – časť je zvýraznená v ľavom menu)
            let nadpis = texty::text(j, "s3.kniznica.nahodne");
            if k.sirka(nadpis, st.nadpis) <= miesto {
                k.text(nadpis, self.lavy, zakladna_v_strede(y, h, st.nadpis), st.nadpis, t.text);
            }
        }
        let zamerany =
            |i: usize| self.aktivny && self.panel.is_none() && self.zona == ZonaKniznice::Hlavicka(i);
        let fill = |z: bool| {
            if z { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { zmiesaj(t.plocha_vyssia, t.okolie, 128) }
        };
        // Moje filtre ▾ (index 0)
        k.obdlznik(x_moje, y, w_moje, h, h / 2.0, fill(zamerany(0)));
        match uroven {
            0 | 1 => {
                let st_ = if uroven == 0 { moje } else { moje_bez };
                k.text(st_, x_moje + okraj, zaklad, tucne, t.text);
                if let Some(m) = &meno {
                    k.text(m, x_moje + okraj + k.sirka(st_, tucne) + medzera, zaklad, st.text, t.text);
                }
            }
            _ => k.ikona(Ikona::Zoznam, x_moje + okraj, y + (h - ik) / 2.0, ik, t.text),
        }
        let (tx, ty) = (x_moje + w_moje - okraj - w_troj, y + h / 2.0 - w_troj * 0.25);
        k.mnohouholnik(&[(tx, ty), (tx + w_troj, ty), (tx + w_troj / 2.0, ty + w_troj * 0.5)], t.text);
        if zamerany(0) {
            prvky_tv::zameranie(k, t, x_moje, y, w_moje, h, h / 2.0);
        }
        // Ďalšie návrhy (index 1)
        k.obdlznik(x_dalsie, y, w_dalsie, h, h / 2.0, fill(zamerany(1)));
        k.ikona(Ikona::Nahodne, x_dalsie + okraj, y + (h - ik) / 2.0, ik, t.text);
        if uroven < 3 {
            k.text(dalsie, x_dalsie + okraj + ik + r(12.0), zaklad, st.text, t.text);
        }
        if zamerany(1) {
            prvky_tv::zameranie(k, t, x_dalsie, y, w_dalsie, h, h / 2.0);
        }
        // Filtre (index 2)
        k.obdlznik(x_filtre, y, w_filtre, h, h / 2.0, fill(zamerany(2)));
        k.text(stitok, x_filtre + okraj, zaklad, tucne, t.text);
        if zamerany(2) {
            prvky_tv::zameranie(k, t, x_filtre, y, w_filtre, h, h / 2.0);
        }
        // Vymazať filtre (index 3) – menšie písmo (pri úzkej ploche len ikona ×)
        k.obdlznik(x_vymazat, y, w_vymazat, h, h / 2.0, fill(zamerany(3)));
        if uroven < 4 {
            k.text(vymazat, x_vymazat + okraj_m, zakladna_v_strede(y, h, st.popis), st.popis, t.text);
        } else {
            k.ikona(Ikona::Zavriet, x_vymazat + okraj_m, y + (h - ik_m) / 2.0, ik_m, t.text);
        }
        if zamerany(3) {
            prvky_tv::zameranie(k, t, x_vymazat, y, w_vymazat, h, h / 2.0);
        }
        // riadok zvolených filtrov pod hlavičkou (najviac 2 riadky)
        let w = pravy_ - self.lavy;
        if let Some(hl) = hlasenie_v_riadku {
            let rh = riadok_zhrnutia(st);
            let txt = skrat(k, hl, w, st.popis);
            k.text(&txt, self.lavy, zakladna_v_strede(y + h + r(8.0), rh, st.popis), st.popis, t.text);
            return;
        }
        let mut riadky = riadky_zhrnutia(k, &filtre.zhrnutie(j), w, st.popis);
        if riadky.len() > 2 {
            riadky = riadky_zhrnutia(k, &filtre.zhrnutie_kratke(j), w, st.popis);
        }
        if riadky.len() > 2 {
            let zvysok = riadky[1..].join(" · ");
            riadky.truncate(1);
            riadky.push(skrat(k, &zvysok, w, st.popis));
        }
        let rh = riadok_zhrnutia(st);
        for (i, riadok) in riadky.iter().enumerate() {
            let y0 = y + h + r(8.0) + i as f32 * rh;
            k.text(riadok, self.lavy, zakladna_v_strede(y0, rh, st.popis), st.popis, t.text_druhy);
        }
    }

    /// **H207 (vlastník 10. 12. 18:47):** hlavička Hľadať – nadpis, napravo od neho textové pole (text alebo nápoveda,
    /// kurzor pri písaní) a tlačidlo **Hľadať**; hlásenie (Pridané do Obľúbených …) je do ďalšieho klávesu v poli.
    fn kresli_hlavicku_hladania(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let (y, h) = (ro.hlavicka_y, ro.hlavicka_h);
        let nadpis = texty::text(j, "s3.kniznica.hladat");
        k.text(nadpis, self.lavy, zakladna_v_strede(y, h, st.nadpis), st.nadpis, t.text);
        let zamerany =
            |i: usize| self.aktivny && self.panel.is_none() && self.zona == ZonaKniznice::Hlavicka(i);
        // pole
        let po = ro.pole;
        let rp = h / 2.0;
        k.obdlznik(po.x, po.y, po.w, po.h, rp, if zamerany(0) { t.akcent } else { t.okraj_silny });
        k.obdlznik(po.x + 2.0, po.y + 2.0, po.w - 4.0, po.h - 4.0, rp - 2.0, t.plocha);
        let z = zakladna_v_strede(po.y, po.h, st.text);
        let tx = po.x + r(24.0);
        let vnutri = po.w - 2.0 * r(24.0) - r(8.0);
        let pisem = zamerany(0) || (self.klavesnica && self.aktivny);
        if let Some(hl) = self.hlasenie {
            k.text(&skrat(k, texty::text(j, hl), vnutri, st.text), tx, z, st.text, t.text);
        } else {
            let w = if self.hladaj.is_empty() {
                let napoveda = skrat(k, texty::text(j, "s3.kniznica.nazov"), vnutri - r(10.0), st.text);
                k.text(&napoveda, tx + r(10.0), z, st.text, t.text_druhy);
                0.0
            } else {
                // dlhý text: koniec s výpustkou na začiatku
                let mut zobraz = self.hladaj.clone();
                while k.sirka(&zobraz, st.text) > vnutri && !zobraz.is_empty() {
                    zobraz = std::iter::once('…').chain(zobraz.chars().skip(2)).collect();
                }
                k.text(&zobraz, tx, z, st.text, t.text);
                // H411: kurzor za znakom `kurzor_textu` (◀ ▶) – od konca textu o šírku znakov za kurzorom
                let za: String = self.hladaj.chars().skip(self.kurzor_textu()).collect();
                let koniec = k.sirka(&zobraz, st.text);
                let za_w = if za.is_empty() { 0.0 } else { k.sirka(&za, st.text) + 0.14 * st.text.velkost };
                (koniec - za_w).max(0.0) + if za.is_empty() { r(4.0) } else { -r(2.0) }
            };
            if pisem {
                k.obdlznik(tx + w, z - st.text.velkost * 1.1, 3.0, st.text.velkost * 1.3, 0.0, t.akcent);
            }
        }
        // H437: pás znakov čakajúcej číslice („a b c á ä č 2“) alebo navrhované slovo – vpravo v poli, do ďalšieho
        // klávesu (bez časovača)
        if self.ukaz_t9 && self.hlasenie.is_none() {
            self.kresli_pas_t9(k, v, po);
        }
        if zamerany(0) {
            prvky_tv::zameranie(k, t, po.x, po.y, po.w, po.h, rp);
        }
        // tlačidlo Hľadať
        let tl = ro.tlacidlo;
        let fill = if zamerany(1) {
            zmiesaj(t.plocha_vyssia, t.akcent, 70)
        } else {
            zmiesaj(t.plocha_vyssia, t.okolie, 128)
        };
        k.obdlznik(tl.x, tl.y, tl.w, tl.h, tl.h / 2.0, fill);
        let txt = texty::text(j, "s3.kniznica.hladat_tlacidlo");
        k.text_v_strede(&skrat(k, txt, tl.w - r(16.0), st.text), tl.x, tl.w, z, st.text, t.text);
        if zamerany(1) {
            prvky_tv::zameranie(k, t, tl.x, tl.y, tl.w, tl.h, tl.h / 2.0);
        }
    }

    /// **H437:** pás T9 vpravo v poli `po`: navrhované slovo (prediktívne), inak znaky čakajúcej číslice so
    /// zvoleným v rámiku akcentu; na podklade poľa, aby neprekryl text (pri dlhom texte sa nekreslí).
    fn kresli_pas_t9(&self, k: &mut Kreslic, v: &Vzhlad, po: Obdlznik) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let rez = st.popis;
        let z = zakladna_v_strede(po.y, po.h, rez);
        let volne = po.w - r(48.0) - k.sirka(&self.hladaj, st.text) - r(32.0);
        let navrh = if crate::pisanie::prediktivne() { self.predikcia.navrh(&self.slovnik) } else { None };
        if let Some(n) = navrh {
            let w = k.sirka(n, rez);
            if w <= volne {
                k.text(n, po.x + po.w - r(24.0) - w, z, rez, t.text_druhy);
            }
            return;
        }
        let Some((d, i)) = self.t9.caka() else { return };
        let (znaky, zvoleny) = crate::pisanie::pas_t9(
            d,
            crate::pisanie::Druh::Hladanie,
            crate::klavesnica::rozlozenie(self.jazyk),
            i,
        );
        let medzera = r(12.0);
        let sirky: Vec<f32> = znaky.iter().map(|c| k.sirka(&c.to_string(), rez)).collect();
        let spolu: f32 = sirky.iter().sum::<f32>() + medzera * znaky.len() as f32;
        if spolu > volne {
            return;
        }
        let mut cx = po.x + po.w - r(24.0) - spolu + medzera;
        for (j, c) in znaky.iter().enumerate() {
            let c = c.to_string();
            if j == zvoleny {
                let px = r(5.0);
                k.obdlznik(
                    cx - px,
                    z - rez.velkost * 0.95,
                    sirky[j] + 2.0 * px,
                    rez.velkost * 1.25,
                    r(6.0),
                    t.akcent,
                );
                k.text(&c, cx, z, rez, t.plocha);
            } else {
                k.text(&c, cx, z, rez, t.text_druhy);
            }
            cx += sirky[j] + medzera;
        }
    }

    /// Klávesnica hľadania pod hlavičkou (H207: pole je v hlavičke); kreslia sa len klávesy, ktoré zasahujú do
    /// prekresľovanej oblasti (`dnu`).
    fn kresli_klavesnicu(&self, k: &mut Kreslic, v: &Vzhlad, dnu: &dyn Fn(Obdlznik) -> bool) {
        let (t, st) = (v.tema, &self.stupnica);
        let rady = self.rady_klav();
        let skratka = crate::klavesnica::rozlozenie(self.jazyk).skratka();
        for rad in 0..RADOV_KLAVESNICE {
            for s in 0..STLPCOV_KLAVESNICE {
                // kláves cez viac stĺpcov (medzera) sa kreslí raz – v prvom stĺpci
                if rozpatie(rad, s).0 != s {
                    continue;
                }
                let (Some(kl), Some(o)) = (self.klavesa(rad, s), self.klaves(rad, s)) else { continue };
                if !dnu(self.rozsah_klavesu(rad, s)) {
                    continue;
                }
                // H411: dolný rad (ovládacie klávesy) o odtieň tmavší ako znaky; Hľadať s nádychom akcentu. H437:
                // spoločná kresba klávesu (`crate::pisanie::kresli_klaves`)
                let vk = crate::pisanie::VzhladKlavesu {
                    zamerany: self.aktivny && self.zona == ZonaKniznice::Klavesnica(rad, s),
                    potvrd: None,
                    skratka,
                    shift: crate::pisanie::Shift::Nie,
                    ovladaci: crate::pisanie::ovladaci(&rady, rad, kl),
                };
                crate::pisanie::kresli_klaves(k, t, st, o, kl, vk);
            }
        }
    }
}
