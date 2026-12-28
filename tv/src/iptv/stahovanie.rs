//! **Sťahovanie** (H469, A – aplikácia ORCHIDEA pre Windows; krabička ho zatiaľ neotvára): záložky
//! **Na stiahnutie · Sťahovanie · Nastavenia**. **Na stiahnutie** (návrh k stiahnutiu) je zoznam vybraných titulov
//! a relácií pred sťahovaním: prvý riadok **Stiahnuť všetko**, OK na položke = okno Stiahnuť teraz · Odobrať (výber
//! stôp pripraví hostiteľ do riadka položky). V Sťahovaní rad sťahovaní – názov, riadok stavu (percentá, MB, rýchlosť, zostávajúci
//! čas, pri hotovom cesta a jazyky stôp – text pripraví hostiteľ) a pásik priebehu; OK na hotovom = otvoriť priečinok,
//! inak (aj ☰) okno s akciami Pozastaviť · Pokračovať · Zrušiť · Odobrať. V Nastaveniach riadky „voľba – hodnota“
//! (priečinok, archív, jazyky, účet), OK = [`PrikazStahovania::Nastavenie`] (zmenu urobí hostiteľ).
//!
//! **Chladné:** obrazovka nemá časovač – pokrok posiela hostiteľ (najviac 2× za sekundu, len počas sťahovania).
//! Texty tejto obrazovky a archívu ([`super::archiv`]) sú v katalógu [`KATALOG`] (kľúče `stiahnutie.*`).

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const H: f32 = 1080.0;

/// Katalóg textov sťahovania a archívu: kľúč, čeština, slovenčina, angličtina (pripája sa ku `texty::text`).
pub const KATALOG: &[(&str, &str, &str, &str)] = &[
    // položka ľavého menu Živej TV (len aplikácia pre Windows)
    ("menu.navrh", "Ke stažení", "Na stiahnutie", "To download"),
    ("menu.stahovanie", "Stahování", "Sťahovanie", "Downloads"),
    ("menu.nastavenia", "Nastavení", "Nastavenia", "Settings"),
    ("stiahnutie.zalozka.navrh", "Návrh ke stažení", "Návrh k stiahnutiu", "Download proposal"),
    ("stiahnutie.zalozka.stahovanie", "Stahování", "Sťahovanie", "Downloads"),
    ("stiahnutie.zalozka.nastavenia", "Nastavení", "Nastavenia", "Settings"),
    (
        "stiahnutie.prazdne",
        "Zatím nic nestahujete. Film, díl seriálu nebo pořad z archivu stáhnete tlačítkem Stáhnout.",
        "Zatiaľ nič nesťahuješ. Film, diel seriálu alebo reláciu z archívu stiahneš tlačidlom Stiahnuť.",
        "Nothing is downloading yet. Download a film, an episode or a programme from the archive with Download.",
    ),
    (
        "stiahnutie.prazdny_navrh",
        "Návrh je prázdný. V detailu filmu, seriálu nebo v archivu stanice zvolte Stáhnout – položka se objeví zde \
         a odtud ji stáhnete (Stáhnout vše).",
        "Návrh je prázdny. V detaile filmu, seriálu alebo v archíve stanice zvoľ Stiahnuť – položka sa ukáže tu \
         a odtiaľto ju stiahneš (Stiahnuť všetko).",
        "The proposal is empty. Choose Download in a film, series or station archive – the item appears here and \
         you download it from here (Download all).",
    ),
    ("stiahnutie.stav.navrh", "Ke stažení", "Na stiahnutie", "To download"),
    ("stiahnutie.stav.caka", "Čeká", "Čaká", "Waiting"),
    ("stiahnutie.stav.bezi", "Stahuje se", "Sťahuje sa", "Downloading"),
    ("stiahnutie.stav.pozastavene", "Pozastaveno", "Pozastavené", "Paused"),
    ("stiahnutie.stav.hotove", "Hotovo", "Hotovo", "Done"),
    ("stiahnutie.stav.chyba", "Chyba", "Chyba", "Error"),
    ("stiahnutie.akcia.stiahnut", "Stáhnout teď", "Stiahnuť teraz", "Download now"),
    ("stiahnutie.akcia.stopy", "Stopy a titulky", "Stopy a titulky", "Tracks and subtitles"),
    ("stiahnutie.akcia.stiahnut_vsetko", "Stáhnout vše", "Stiahnuť všetko", "Download all"),
    ("stiahnutie.akcia.pozastavit", "Pozastavit", "Pozastaviť", "Pause"),
    ("stiahnutie.akcia.pokracovat", "Pokračovat", "Pokračovať", "Resume"),
    ("stiahnutie.akcia.zrusit", "Zrušit stahování", "Zrušiť sťahovanie", "Cancel download"),
    ("stiahnutie.akcia.otvorit", "Otevřít složku", "Otvoriť priečinok", "Open folder"),
    ("stiahnutie.akcia.odobrat", "Odebrat ze seznamu", "Odobrať zo zoznamu", "Remove from list"),
    ("stiahnutie.akcia.spat", "Zpět", "Späť", "Back"),
    ("stiahnutie.ok_otvorit", "OK – otevřít složku", "OK – otvoriť priečinok", "OK – open folder"),
    ("stiahnutie.ok_akcie", "OK – možnosti", "OK – možnosti", "OK – options"),
    ("stiahnutie.ok_vsetko", "OK – stáhnout vše", "OK – stiahnuť všetko", "OK – download all"),
    ("stiahnutie.ok_zmenit", "OK – změnit", "OK – zmeniť", "OK – change"),
    // nastavenia aplikácie (zadanie hodnoty)
    ("stiahnutie.nastavenie.priecinok", "Složka stahování", "Priečinok sťahovania", "Download folder"),
    (
        "stiahnutie.nastavenie.priecinok_navod",
        "Celá cesta ke složce, např. D:\\Filmy",
        "Celá cesta k priečinku, napr. D:\\Filmy",
        "Full path of the folder, e.g. D:\\Films",
    ),
    (
        "stiahnutie.nastavenie.predstih",
        "Archiv – začít dříve o (min)",
        "Archív – začať skôr o (min)",
        "Archive – start earlier by (min)",
    ),
    (
        "stiahnutie.nastavenie.presah",
        "Archiv – nahrávat déle o (min)",
        "Archív – nahrávať dlhšie o (min)",
        "Archive – record longer by (min)",
    ),
    (
        "stiahnutie.nastavenie.minuty_navod",
        "Počet minut – program není přesný, záznam se ořízne na čas pořadu.",
        "Počet minút – program nie je presný, záznam sa oreže na čas relácie.",
        "Minutes – the guide is not exact, the recording is trimmed to the programme.",
    ),
    (
        "stiahnutie.nastavenie.jazyky",
        "Preferované jazyky zvuku",
        "Preferované jazyky zvuku",
        "Preferred audio languages",
    ),
    (
        "stiahnutie.nastavenie.jazyky_navod",
        "Kódy jazyků oddělené čárkou, např. slk,ces,eng",
        "Kódy jazykov oddelené čiarkou, napr. slk,ces,eng",
        "Language codes separated by commas, e.g. slk,ces,eng",
    ),
    ("stiahnutie.nastavenie.ulozit", "Uložit", "Uložiť", "Save"),
    // H473: kapitoly v stiahnutom súbore
    (
        "stiahnutie.nastavenie.kapitoly",
        "Kapitola každých (min)",
        "Kapitola každých (min)",
        "Chapter every (min)",
    ),
    (
        "stiahnutie.nastavenie.kapitoly_navod",
        "Počet minut 1–240 (výchozí 5); díly seriálů jsou bez automatických kapitol.",
        "Počet minút 1–240 (predvolene 5); diely seriálov sú bez automatických kapitol.",
        "Minutes 1–240 (default 5); series episodes get no automatic chapters.",
    ),
    (
        "stiahnutie.nastavenie.chyba_kapitol",
        "Zadejte číslo 1–240.",
        "Zadaj číslo 1–240.",
        "Enter a number 1–240.",
    ),
    (
        "stiahnutie.nastavenie.sluzba_adresa",
        "Histra – adresa služby",
        "Histra – adresa služby",
        "Histra – service address",
    ),
    (
        "stiahnutie.nastavenie.sluzba_adresa_navod",
        "Adresa služby sledování zhlédnutého, např. https://server. Prázdná = vypnuto.",
        "Adresa služby sledovania pozretého, napr. https://server. Prázdna = vypnuté.",
        "Address of the watch tracking service, e.g. https://server. Empty = off.",
    ),
    (
        "stiahnutie.nastavenie.sluzba_token",
        "Histra – API klíč (token)",
        "Histra – API kľúč (token)",
        "Histra – API key (token)",
    ),
    (
        "stiahnutie.nastavenie.tmdb_token",
        "TMDB – API klíč nebo token",
        "TMDB – API kľúč alebo token",
        "TMDB – API key or token",
    ),
    (
        "stiahnutie.nastavenie.token_navod",
        "Vložte klíč nebo token (Ctrl+V). Uloží se zašifrovaně jen pro vás; prázdné pole ho smaže.",
        "Vlož kľúč alebo token (Ctrl+V). Uloží sa zašifrovane len pre teba; prázdne pole ho zmaže.",
        "Paste the key or token (Ctrl+V). It is stored encrypted for you only; an empty field deletes it.",
    ),
    (
        "stiahnutie.nastavenie.chyba_adresy",
        "Adresa musí začínat https:// (nebo http://).",
        "Adresa musí začínať https:// (alebo http://).",
        "The address must start with https:// (or http://).",
    ),
    (
        "stiahnutie.nastavenie.chyba_priecinka",
        "Složku nelze vytvořit – zkontrolujte cestu.",
        "Priečinok sa nedá vytvoriť – skontroluj cestu.",
        "The folder cannot be created – check the path.",
    ),
    (
        "stiahnutie.nastavenie.chyba_minut",
        "Zadejte číslo (0–120 před, 0–240 po).",
        "Zadaj číslo (0–120 pred, 0–240 po).",
        "Enter a number (0–120 before, 0–240 after).",
    ),
    (
        "stiahnutie.nastavenie.chyba_jazykov",
        "Zadejte aspoň jeden kód jazyka (2–3 písmena).",
        "Zadaj aspoň jeden kód jazyka (2–3 písmená).",
        "Enter at least one language code (2–3 letters).",
    ),
    // H476: účty na sťahovanie (meno účtu); H476b: priečinok výberov z Večernice
    ("stiahnutie.nastavenie.meno_uctu", "Název účtu", "Názov účtu", "Account name"),
    (
        "stiahnutie.nastavenie.meno_uctu_navod",
        "Např. Účet B – jen pro vás, ne název poskytovatele.",
        "Napr. Účet B – len pre teba, nie názov poskytovateľa.",
        "E.g. Account B – just for you, not the provider's name.",
    ),
    (
        "stiahnutie.nastavenie.chyba_mena",
        "Zadejte 1–40 znaků.",
        "Zadaj 1–40 znakov.",
        "Enter 1–40 characters.",
    ),
    (
        "stiahnutie.nastavenie.na_stiahnutie",
        "Složka výběrů z Večernice",
        "Priečinok výberov z Večernice",
        "Folder of selections from Večernica",
    ),
    // archív stanice
    ("stiahnutie.archiv.podnadpis", "Archiv: {dni} dní", "Archív: {dni} dní", "Archive: {dni} days"),
    ("stiahnutie.archiv.dnes", "Dnes", "Dnes", "Today"),
    ("stiahnutie.archiv.vcera", "Včera", "Včera", "Yesterday"),
    ("stiahnutie.archiv.bezi", "právě běží", "práve beží", "on now"),
    ("stiahnutie.archiv.buduca", "ještě nebylo", "ešte nebolo", "not yet aired"),
    ("stiahnutie.archiv.mimo", "mimo archiv", "mimo archívu", "outside the archive"),
    ("stiahnutie.archiv.v_rade", "ve stahování", "v sťahovaní", "in downloads"),
    ("stiahnutie.archiv.ok_stiahnut", "OK – stáhnout", "OK – stiahnuť", "OK – download"),
    ("stiahnutie.archiv.nacitavam", "Načítám program…", "Načítavam program…", "Loading the programme guide…"),
    (
        "stiahnutie.archiv.prazdny",
        "Program pro tento den není k dispozici.",
        "Program pre tento deň nie je k dispozícii.",
        "No programme guide for this day.",
    ),
];

/// Stav položky radu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavStahovania {
    /// v návrhu k stiahnutiu (ešte sa nesťahuje)
    Navrh,
    Caka,
    Bezi,
    Pozastavene,
    Hotove,
    Chyba,
}

/// Akcia nad položkou (ktoré sa dajú, určí hostiteľ).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AkciaStahovania {
    /// návrh: stiahnuť túto položku
    Stiahnut,
    /// **H473:** návrh: výber stôp a titulkov (OK na položke ho otvorí hneď)
    Stopy,
    /// návrh: stiahnuť všetky (riadok Stiahnuť všetko – OK ho vykoná hneď)
    StiahnutVsetko,
    Pozastavit,
    Pokracovat,
    Zrusit,
    OtvoritPriecinok,
    Odobrat,
}

impl AkciaStahovania {
    fn kluc(self) -> &'static str {
        match self {
            AkciaStahovania::Stiahnut => "stiahnutie.akcia.stiahnut",
            AkciaStahovania::Stopy => "stiahnutie.akcia.stopy",
            AkciaStahovania::StiahnutVsetko => "stiahnutie.akcia.stiahnut_vsetko",
            AkciaStahovania::Pozastavit => "stiahnutie.akcia.pozastavit",
            AkciaStahovania::Pokracovat => "stiahnutie.akcia.pokracovat",
            AkciaStahovania::Zrusit => "stiahnutie.akcia.zrusit",
            AkciaStahovania::OtvoritPriecinok => "stiahnutie.akcia.otvorit",
            AkciaStahovania::Odobrat => "stiahnutie.akcia.odobrat",
        }
    }
}

/// Položka radu sťahovaní.
#[derive(Debug, Clone, PartialEq)]
pub struct PolozkaStahovania {
    pub nazov: String,
    pub stav: StavStahovania,
    /// riadok pod názvom (pokrok, chyba, cesta a jazyky hotového) – pripraví hostiteľ
    pub riadok: String,
    /// priebeh 0–1 (pásik), `None` = bez pásika
    pub podiel: Option<f32>,
    pub akcie: Vec<AkciaStahovania>,
}

/// Riadok nastavení: voľba a jej hodnota.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolbaNastaveni {
    pub nazov: String,
    pub hodnota: String,
}

/// Údaje obrazovky od hostiteľa.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UdajeStahovania {
    /// návrh k stiahnutiu (prvý riadok môže byť Stiahnuť všetko)
    pub navrh: Vec<PolozkaStahovania>,
    pub polozky: Vec<PolozkaStahovania>,
    pub nastavenia: Vec<VolbaNastaveni>,
}

/// Záložka.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZalozkaStahovania {
    Navrh,
    Stahovanie,
    Nastavenia,
}

/// Časť so zameraním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonaStahovania {
    Zalozky,
    Zoznam,
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazStahovania {
    /// akcia nad položkou radu (index)
    Akcia(usize, AkciaStahovania),
    /// akcia nad položkou návrhu (index riadka návrhu)
    AkciaNavrhu(usize, AkciaStahovania),
    /// zmeniť voľbu nastavení (index)
    Nastavenie(usize),
    Zavriet,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaStahovania {
    pub prikaz: Option<PrikazStahovania>,
    pub prekresli: Option<Obdlznik>,
}

/// Otvorené okno s akciami položky.
#[derive(Debug, Clone, PartialEq)]
struct OknoAkcii {
    polozka: usize,
    zamerana: usize,
}

/// Obrazovka Sťahovanie.
#[derive(Debug, Clone)]
pub struct ObrazovkaStahovania {
    stupnica: StupnicaTv,
    u: UdajeStahovania,
    zalozka: ZalozkaStahovania,
    zona: ZonaStahovania,
    /// zameraný riadok a prvý viditeľný (pre každú záložku)
    i: [usize; 3],
    prvy: [usize; 3],
    okno: Option<OknoAkcii>,
}

const ZALOZKY: [ZalozkaStahovania; 3] =
    [ZalozkaStahovania::Navrh, ZalozkaStahovania::Stahovanie, ZalozkaStahovania::Nastavenia];

fn index(z: ZalozkaStahovania) -> usize {
    match z {
        ZalozkaStahovania::Navrh => 0,
        ZalozkaStahovania::Stahovanie => 1,
        ZalozkaStahovania::Nastavenia => 2,
    }
}

/// Akcia, ktorú OK na riadku vykoná hneď (bez okna).
fn priama(a: Option<&AkciaStahovania>) -> bool {
    matches!(
        a,
        Some(AkciaStahovania::OtvoritPriecinok | AkciaStahovania::StiahnutVsetko | AkciaStahovania::Stopy)
    )
}

impl ObrazovkaStahovania {
    pub fn nova(st: StupnicaTv, u: UdajeStahovania, zalozka: ZalozkaStahovania) -> ObrazovkaStahovania {
        ObrazovkaStahovania {
            stupnica: st,
            u,
            zalozka,
            zona: ZonaStahovania::Zoznam,
            i: [0; 3],
            prvy: [0; 3],
            okno: None,
        }
    }

    /// Nové údaje (pokrok, zmena radu) – zameranie ostane, ak riadok ešte je.
    pub fn vymen_udaje(&mut self, u: UdajeStahovania) -> Obdlznik {
        self.u = u;
        for z in ZALOZKY {
            let n = self.pocet(z);
            let x = index(z);
            self.i[x] = self.i[x].min(n.saturating_sub(1));
        }
        if let Some(o) = &self.okno
            && o.polozka >= self.riadky().len()
        {
            self.okno = None;
        }
        self.posun();
        Obdlznik::novy(0.0, 0.0, self.w(), H)
    }

    pub fn udaje(&self) -> &UdajeStahovania {
        &self.u
    }

    pub fn zalozka(&self) -> ZalozkaStahovania {
        self.zalozka
    }

    /// Zameraná časť a riadok aktívnej záložky.
    pub fn zameranie(&self) -> (ZonaStahovania, usize) {
        (self.zona, self.i[index(self.zalozka)])
    }

    /// Otvorené okno akcií: položka a akcie.
    pub fn okno_akcii(&self) -> Option<(usize, &[AkciaStahovania])> {
        let o = self.okno.as_ref()?;
        Some((o.polozka, self.riadky().get(o.polozka)?.akcie.as_slice()))
    }

    /// Riadky aktívnej záložky Na stiahnutie alebo Sťahovanie.
    fn riadky(&self) -> &[PolozkaStahovania] {
        match self.zalozka {
            ZalozkaStahovania::Navrh => &self.u.navrh,
            _ => &self.u.polozky,
        }
    }

    fn pocet(&self, z: ZalozkaStahovania) -> usize {
        match z {
            ZalozkaStahovania::Navrh => self.u.navrh.len(),
            ZalozkaStahovania::Stahovanie => self.u.polozky.len(),
            ZalozkaStahovania::Nastavenia => self.u.nastavenia.len(),
        }
    }

    fn akcia(&self, i: usize, a: AkciaStahovania) -> PrikazStahovania {
        match self.zalozka {
            ZalozkaStahovania::Navrh => PrikazStahovania::AkciaNavrhu(i, a),
            _ => PrikazStahovania::Akcia(i, a),
        }
    }

    fn w(&self) -> f32 {
        self.stupnica.sirka_plochy
    }

    fn zalozky(&self) -> Obdlznik {
        let st = &self.stupnica;
        let h = st.text.velkost * (1.0 - 2.0 * DOLE) + st.rozmer(20.0);
        Obdlznik::novy(st.okraj_x(), st.okraj_y(), self.w() - 2.0 * st.okraj_x(), h)
    }

    fn zoznam_y(&self) -> f32 {
        let z = self.zalozky();
        z.y + z.h + self.stupnica.rozmer(32.0)
    }

    fn vyska_riadka(&self) -> f32 {
        let st = &self.stupnica;
        match self.zalozka {
            ZalozkaStahovania::Navrh | ZalozkaStahovania::Stahovanie => {
                rozstup_riadkov(st.text) + rozstup_riadkov(st.popis) + st.rozmer(40.0)
            }
            ZalozkaStahovania::Nastavenia => st.text.velkost * (HORE - DOLE) + st.rozmer(28.0),
        }
    }

    fn na_obrazovke(&self) -> usize {
        (((H - self.stupnica.okraj_y() - self.zoznam_y()) / self.vyska_riadka()).floor() as usize).max(1)
    }

    fn posun(&mut self) {
        let n = self.na_obrazovke();
        let x = index(self.zalozka);
        if self.i[x] < self.prvy[x] {
            self.prvy[x] = self.i[x];
        } else if self.i[x] >= self.prvy[x] + n {
            self.prvy[x] = self.i[x] + 1 - n;
        }
    }

    fn cela(&self) -> OdozvaStahovania {
        OdozvaStahovania { prikaz: None, prekresli: Some(Obdlznik::novy(0.0, 0.0, self.w(), H)) }
    }

    fn prikaz(&self, p: PrikazStahovania) -> OdozvaStahovania {
        OdozvaStahovania { prikaz: Some(p), prekresli: None }
    }

    /// Odozva na kláves.
    pub fn kluc(&mut self, k: Kluc) -> OdozvaStahovania {
        if self.okno.is_some() {
            return self.kluc_okna(k);
        }
        let x = index(self.zalozka);
        let n = self.pocet(self.zalozka);
        let nic = OdozvaStahovania::default();
        match (self.zona, k) {
            (_, Kluc::Spat) => self.prikaz(PrikazStahovania::Zavriet),
            (ZonaStahovania::Zalozky, Kluc::Vlavo) if x > 0 => {
                self.zalozka = ZALOZKY[x - 1];
                self.cela()
            }
            (ZonaStahovania::Zalozky, Kluc::Vpravo) if x + 1 < ZALOZKY.len() => {
                self.zalozka = ZALOZKY[x + 1];
                self.cela()
            }
            (ZonaStahovania::Zalozky, Kluc::Dole | Kluc::Ok) if n > 0 => {
                self.zona = ZonaStahovania::Zoznam;
                self.cela()
            }
            (ZonaStahovania::Zoznam, Kluc::Hore) if self.i[x] == 0 || n == 0 => {
                self.zona = ZonaStahovania::Zalozky;
                self.cela()
            }
            (ZonaStahovania::Zoznam, Kluc::Hore) => {
                self.i[x] -= 1;
                self.posun();
                self.cela()
            }
            (ZonaStahovania::Zoznam, Kluc::Dole) if self.i[x] + 1 < n => {
                self.i[x] += 1;
                self.posun();
                self.cela()
            }
            (ZonaStahovania::Zoznam, k) if crate::zoznam::je_presun(k) => {
                match crate::zoznam::presun(k, self.i[x], n, self.na_obrazovke()) {
                    Some(i) if i != self.i[x] => {
                        self.i[x] = i;
                        self.posun();
                        self.cela()
                    }
                    _ => nic,
                }
            }
            (ZonaStahovania::Zoznam, Kluc::Ok) if self.zalozka == ZalozkaStahovania::Nastavenia && n > 0 => {
                self.prikaz(PrikazStahovania::Nastavenie(self.i[x]))
            }
            (ZonaStahovania::Zoznam, Kluc::Ok | Kluc::Ponuka)
                if self.zalozka != ZalozkaStahovania::Nastavenia =>
            {
                let Some(p) = self.riadky().get(self.i[x]) else { return nic };
                // OK na hotovom (Otvoriť priečinok) a na Stiahnuť všetko hneď; inak okno s akciami
                if k == Kluc::Ok && priama(p.akcie.first()) {
                    return self.prikaz(self.akcia(self.i[x], p.akcie[0]));
                }
                if p.akcie.is_empty() {
                    return nic;
                }
                self.okno = Some(OknoAkcii { polozka: self.i[x], zamerana: 0 });
                self.cela()
            }
            _ => nic,
        }
    }

    /// Okno akcií: ▲ ▼ akcia (posledná je Späť), OK vyberie, Späť zavrie.
    fn kluc_okna(&mut self, k: Kluc) -> OdozvaStahovania {
        let Some(o) = self.okno.as_mut() else { return OdozvaStahovania::default() };
        let akcie = match self.zalozka {
            ZalozkaStahovania::Navrh => &self.u.navrh,
            _ => &self.u.polozky,
        }
        .get(o.polozka)
        .map_or(0, |p| p.akcie.len());
        match k {
            Kluc::Hore if o.zamerana > 0 => o.zamerana -= 1,
            Kluc::Dole if o.zamerana < akcie => o.zamerana += 1,
            Kluc::Ok => {
                let o = self.okno.take().expect("okno je otvorené");
                let mut odozva = self.cela();
                if let Some(a) = self.riadky().get(o.polozka).and_then(|p| p.akcie.get(o.zamerana)) {
                    odozva.prikaz = Some(self.akcia(o.polozka, *a));
                }
                return odozva;
            }
            Kluc::Spat => self.okno = None,
            _ => return OdozvaStahovania::default(),
        }
        self.cela()
    }

    fn text_stavu(j: Jazyk, s: StavStahovania) -> &'static str {
        texty::text(
            j,
            match s {
                StavStahovania::Navrh => "stiahnutie.stav.navrh",
                StavStahovania::Caka => "stiahnutie.stav.caka",
                StavStahovania::Bezi => "stiahnutie.stav.bezi",
                StavStahovania::Pozastavene => "stiahnutie.stav.pozastavene",
                StavStahovania::Hotove => "stiahnutie.stav.hotove",
                StavStahovania::Chyba => "stiahnutie.stav.chyba",
            },
        )
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let w = self.w();
        let mut k = Kreslic::novy(w, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        // záložky
        let zo = self.zalozky();
        let mut zx = zo.x;
        for z in ZALOZKY {
            let kl = match z {
                ZalozkaStahovania::Navrh => "stiahnutie.zalozka.navrh",
                ZalozkaStahovania::Stahovanie => "stiahnutie.zalozka.stahovanie",
                ZalozkaStahovania::Nastavenia => "stiahnutie.zalozka.nastavenia",
            };
            let txt = texty::text(j, kl);
            let zw = k.sirka(txt, st.text) + 2.0 * r(24.0);
            let zamerana = self.zona == ZonaStahovania::Zalozky && z == self.zalozka;
            if zamerana {
                k.obdlznik(zx, zo.y, zw, zo.h, r(12.0), zmiesaj(t.plocha_vyssia, t.akcent, 70));
            }
            k.text_v_strede(txt, zx, zw, zakladna_v_strede(zo.y, zo.h, st.text), st.text, t.text);
            if z == self.zalozka {
                let tw = k.sirka(txt, st.text);
                k.obdlznik(zx + (zw - tw) / 2.0, zo.y + zo.h - r(8.0), tw, r(4.0), r(2.0), t.akcent);
            }
            if zamerana {
                prvky_tv::zameranie(&mut k, t, zx, zo.y, zw, zo.h, r(12.0));
            }
            zx += zw + r(12.0);
        }
        let y0 = self.zoznam_y();
        let x = index(self.zalozka);
        let n = self.pocet(self.zalozka);
        if n == 0 {
            let kl = if self.zalozka == ZalozkaStahovania::Navrh {
                "stiahnutie.prazdny_navrh"
            } else {
                "stiahnutie.prazdne"
            };
            let riadky = prvky_tv::zalom(&k, texty::text(j, kl), zo.w, st.text);
            let mut y = y0 + HORE * st.text.velkost;
            for riadok in riadky {
                k.text(&riadok, zo.x, y, st.text, t.text_druhy);
                y += rozstup_riadkov(st.text);
            }
            return k;
        }
        let vidno = self.na_obrazovke();
        let rh = self.vyska_riadka();
        let pw = r(prvky_tv::SIRKA_POSUVNIKA);
        let sw = zo.w - pw - r(16.0);
        prvky_tv::posuvnik(
            &mut k,
            t,
            zo.x + zo.w - pw,
            y0,
            pw,
            vidno as f32 * rh - r(8.0),
            self.prvy[x] as f32,
            vidno as f32,
            n as f32,
        );
        for riadok in 0..vidno.min(n - self.prvy[x].min(n)) {
            let i = self.prvy[x] + riadok;
            let ry = y0 + riadok as f32 * rh;
            let h = rh - r(8.0);
            let zamerany = self.zona == ZonaStahovania::Zoznam && i == self.i[x] && self.okno.is_none();
            let fill = if zamerany { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha };
            k.obdlznik(zo.x, ry, sw, h, r(12.0), fill);
            let lx = zo.x + r(24.0);
            let vpravo = zo.x + sw - r(24.0);
            match self.zalozka {
                ZalozkaStahovania::Navrh | ZalozkaStahovania::Stahovanie => {
                    let p = &self.riadky()[i];
                    let stav = Self::text_stavu(j, p.stav);
                    let z1 = ry + r(14.0) + HORE * st.text.velkost;
                    let farba_stavu = match p.stav {
                        StavStahovania::Hotove => t.akcent,
                        StavStahovania::Chyba => t.chyba,
                        _ => t.text_druhy,
                    };
                    k.text_vpravo(stav, vpravo, z1, st.popis, farba_stavu);
                    let sirka_stavu = k.sirka(stav, st.popis) + r(24.0);
                    k.text(
                        &skrat(&k, &p.nazov, sw - r(48.0) - sirka_stavu, st.text),
                        lx,
                        z1,
                        st.text,
                        t.text,
                    );
                    let z2 = z1 + rozstup_riadkov(st.text);
                    let napoveda = if zamerany {
                        let kl = match p.akcie.first() {
                            Some(AkciaStahovania::OtvoritPriecinok) => "stiahnutie.ok_otvorit",
                            Some(AkciaStahovania::StiahnutVsetko) => "stiahnutie.ok_vsetko",
                            _ => "stiahnutie.ok_akcie",
                        };
                        (!p.akcie.is_empty()).then_some(texty::text(j, kl))
                    } else {
                        None
                    };
                    let mut koniec = vpravo;
                    if let Some(nap) = napoveda {
                        k.text_vpravo(nap, vpravo, z2, st.popis, t.text);
                        koniec -= k.sirka(nap, st.popis) + r(24.0);
                    }
                    let druhy = if zamerany { t.text } else { t.text_druhy };
                    k.text(&skrat(&k, &p.riadok, (koniec - lx).max(0.0), st.popis), lx, z2, st.popis, druhy);
                    if let Some(podiel) = p.podiel {
                        let (px, pwid, ph) = (lx, sw - r(48.0), r(5.0));
                        let py = ry + h - r(12.0);
                        k.obdlznik(px, py, pwid, ph, ph / 2.0, zmiesaj(fill, t.text, 50));
                        k.obdlznik(px, py, (pwid * podiel.clamp(0.0, 1.0)).max(ph), ph, ph / 2.0, t.akcent);
                    }
                }
                ZalozkaStahovania::Nastavenia => {
                    let vo = &self.u.nastavenia[i];
                    let z = zakladna_v_strede(ry, h, st.text);
                    let mut koniec = vpravo;
                    if zamerany {
                        let nap = texty::text(j, "stiahnutie.ok_zmenit");
                        k.text_vpravo(nap, vpravo, z, st.popis, t.text);
                        koniec -= k.sirka(nap, st.popis) + r(24.0);
                    }
                    // hodnoty v jednom stĺpci za najdlhším názvom (najviac polovica šírky)
                    let nw =
                        (self.u.nastavenia.iter().map(|x| k.sirka(&x.nazov, st.text)).fold(0.0, f32::max)
                            + r(40.0))
                        .min(sw * 0.5);
                    k.text(&skrat(&k, &vo.nazov, nw - r(32.0), st.text), lx, z, st.text, t.text);
                    let hodnota = skrat(&k, &vo.hodnota, (koniec - lx - nw).max(0.0), st.text);
                    k.text(&hodnota, lx + nw, z, st.text, t.text_druhy);
                }
            }
            if zamerany {
                prvky_tv::zameranie(&mut k, t, zo.x, ry, sw, h, r(12.0));
            }
        }
        if let Some(o) = &self.okno {
            self.kresli_okno(&mut k, v, o);
        }
        k
    }

    /// Okno akcií nad stlmenou obrazovkou: názov položky a tlačidlá pod sebou (posledné Späť).
    fn kresli_okno(&self, k: &mut Kreslic, v: &Vzhlad, o: &OknoAkcii) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let Some(p) = self.riadky().get(o.polozka) else { return };
        let mut tlacidla: Vec<&str> = p.akcie.iter().map(|a| texty::text(j, a.kluc())).collect();
        tlacidla.push(texty::text(j, "stiahnutie.akcia.spat"));
        let w_plochy = self.w();
        let pad = r(40.0).clamp(28.0, 56.0);
        let w = r(1000.0).min(w_plochy - 2.0 * st.okraj_x());
        let vnutri = w - 2.0 * pad;
        let th = st.text.velkost + r(40.0);
        let g = r(16.0);
        let n = tlacidla.len() as f32;
        let h = 2.0 * pad + (HORE - DOLE) * st.nadpis.velkost + r(28.0) + n * th + (n - 1.0) * g;
        let (ox, oy) = ((w_plochy - w) / 2.0, ((H - h) / 2.0).max(st.okraj_y()));
        k.clona(0.0, 0.0, w_plochy, H, 0x000000, if t.tmava { 150 } else { 110 });
        k.obdlznik(ox, oy, w, h, 24.0, zmiesaj(t.okolie, t.plocha, 200));
        prvky_tv::panel(k, t, ox, oy, w, h, None, st.text);
        let x = ox + pad;
        let y = oy + pad + HORE * st.nadpis.velkost;
        k.text(&skrat(k, &p.nazov, vnutri, st.nadpis), x, y, st.nadpis, t.text);
        let mut ty = oy + pad + (HORE - DOLE) * st.nadpis.velkost + r(28.0);
        for (i, tl) in tlacidla.iter().enumerate() {
            let zam = i == o.zamerana;
            let fill = if zam { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            k.obdlznik(x, ty, vnutri, th, r(12.0), fill);
            let txt = skrat(k, tl, vnutri - r(32.0), st.text);
            k.text_v_strede(&txt, x, vnutri, zakladna_v_strede(ty, th, st.text), st.text, t.text);
            if zam {
                prvky_tv::zameranie(k, t, x, ty, vnutri, th, r(12.0));
            }
            ty += th + g;
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn udaje() -> UdajeStahovania {
        let p = |n: &str, stav, akcie: Vec<AkciaStahovania>| PolozkaStahovania {
            nazov: n.into(),
            stav,
            riadok: "45 % · 120 MB z 300 MB".into(),
            podiel: Some(0.45),
            akcie,
        };
        UdajeStahovania {
            navrh: vec![
                p("Stiahnuť všetko (1)", StavStahovania::Navrh, vec![AkciaStahovania::StiahnutVsetko]),
                p("Návrh", StavStahovania::Navrh, vec![AkciaStahovania::Stiahnut, AkciaStahovania::Odobrat]),
            ],
            polozky: vec![
                p("Film", StavStahovania::Bezi, vec![AkciaStahovania::Pozastavit, AkciaStahovania::Zrusit]),
                p(
                    "Hotový",
                    StavStahovania::Hotove,
                    vec![AkciaStahovania::OtvoritPriecinok, AkciaStahovania::Odobrat],
                ),
            ],
            nastavenia: vec![VolbaNastaveni { nazov: "Priečinok".into(), hodnota: "C:\\Videá".into() }],
        }
    }

    #[test]
    fn akcie_a_nastavenia() {
        let mut s = ObrazovkaStahovania::nova(StupnicaTv::REFERENCNA, udaje(), ZalozkaStahovania::Stahovanie);
        // OK na bežiacom – okno akcií; ▼ OK = Zrušiť
        assert_eq!(s.kluc(Kluc::Ok).prikaz, None);
        assert_eq!(s.okno_akcii().map(|o| o.0), Some(0));
        s.kluc(Kluc::Dole);
        assert_eq!(s.kluc(Kluc::Ok).prikaz, Some(PrikazStahovania::Akcia(0, AkciaStahovania::Zrusit)));
        // Späť v okne len zavrie okno
        s.kluc(Kluc::Ok);
        assert_eq!(s.kluc(Kluc::Spat).prikaz, None);
        assert!(s.okno_akcii().is_none());
        // OK na hotovom – priečinok hneď
        s.kluc(Kluc::Dole);
        assert_eq!(
            s.kluc(Kluc::Ok).prikaz,
            Some(PrikazStahovania::Akcia(1, AkciaStahovania::OtvoritPriecinok))
        );
        // záložka Nastavenia
        s.kluc(Kluc::Hore);
        s.kluc(Kluc::Hore);
        assert_eq!(s.zameranie().0, ZonaStahovania::Zalozky);
        s.kluc(Kluc::Vpravo);
        assert_eq!(s.zalozka(), ZalozkaStahovania::Nastavenia);
        assert_eq!(s.kluc(Kluc::Vpravo).prikaz, None);
        assert_eq!(s.zalozka(), ZalozkaStahovania::Nastavenia);
        s.kluc(Kluc::Dole);
        assert_eq!(s.kluc(Kluc::Ok).prikaz, Some(PrikazStahovania::Nastavenie(0)));
        assert_eq!(s.kluc(Kluc::Spat).prikaz, Some(PrikazStahovania::Zavriet));
        // záložka Na stiahnutie: OK na Stiahnuť všetko hneď, na položke okno Stiahnuť teraz · Odobrať
        let mut n = ObrazovkaStahovania::nova(StupnicaTv::REFERENCNA, udaje(), ZalozkaStahovania::Navrh);
        let vsetko = PrikazStahovania::AkciaNavrhu(0, AkciaStahovania::StiahnutVsetko);
        assert_eq!(n.kluc(Kluc::Ok).prikaz, Some(vsetko));
        n.kluc(Kluc::Dole);
        assert_eq!(n.kluc(Kluc::Ok).prikaz, None);
        assert_eq!(
            n.kluc(Kluc::Ok).prikaz,
            Some(PrikazStahovania::AkciaNavrhu(1, AkciaStahovania::Stiahnut))
        );
        // menej položiek – zameranie sa obmedzí
        s.vymen_udaje(UdajeStahovania::default());
        assert_eq!(s.zameranie().1, 0);
    }

    #[test]
    fn kreslenie_a_katalog() {
        let v = Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: PozadieDomova::Farebne,
            jazyk: Jazyk::Sk,
        };
        let mut s = ObrazovkaStahovania::nova(StupnicaTv::REFERENCNA, udaje(), ZalozkaStahovania::Stahovanie);
        let k = s.kresli(&v, 0.5);
        assert_eq!((k.p.sirka, k.p.vyska), (960, 540));
        s.kluc(Kluc::Ok);
        let s2 = s.kresli(&v, 0.5);
        assert_ne!(k.p.body, s2.p.body, "okno akcií je vidieť");
        // každý kľúč tejto obrazovky a archívu je v katalógu a každý znak v písme
        let p = orchidea_pismo::Pismo::stonka();
        for z in [include_str!("stahovanie.rs"), include_str!("archiv.rs")] {
            for cast in z.split('"').skip(1).step_by(2) {
                if (cast.starts_with("stiahnutie.") || cast.starts_with("menu."))
                    && cast.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_')
                {
                    assert!(KATALOG.iter().any(|(k, ..)| *k == cast), "kľúč {cast} chýba");
                }
            }
        }
        for (kl, cs, sk, en) in KATALOG {
            for t in [cs, sk, en] {
                for c in t.chars().filter(|c| !c.is_whitespace() && *c != '{' && *c != '}') {
                    assert!(p.ma(c), "{kl}: znak {c}");
                }
            }
        }
    }
}
