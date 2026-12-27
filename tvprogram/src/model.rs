//! **Model programu** – stanice a relácie podľa dátového modelu Večernice (`03-data/schema/program.ts`). Rozdiel:
//! časy sú v ORCHIDEI **sekundy** od 1970 (UTC), ako v neutrálnom JSON a v `lyra-iptv`; Večernica má vnútri
//! milisekundy. Desatinné výpočty (minúty, úžitok) dávajú z celých sekúnd rovnaké čísla ako z milisekúnd.

/// Druh relácie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Druh {
    Film,
    Serial,
    Sport,
    Dokument,
    Deti,
    Spravy,
    Zabava,
    Kultura,
}

impl Druh {
    /// Všetky druhy v poradí modelu.
    pub const VSETKY: [Druh; 8] = [
        Druh::Film,
        Druh::Serial,
        Druh::Sport,
        Druh::Dokument,
        Druh::Deti,
        Druh::Spravy,
        Druh::Zabava,
        Druh::Kultura,
    ];

    /// Identifikátor v neutrálnom JSON (`film`, `serial` …).
    pub fn id(self) -> &'static str {
        match self {
            Druh::Film => "film",
            Druh::Serial => "serial",
            Druh::Sport => "sport",
            Druh::Dokument => "dokument",
            Druh::Deti => "deti",
            Druh::Spravy => "spravy",
            Druh::Zabava => "zabava",
            Druh::Kultura => "kultura",
        }
    }

    /// Druh z identifikátora.
    pub fn z_id(id: &str) -> Option<Druh> {
        Druh::VSETKY.into_iter().find(|d| d.id() == id)
    }

    /// Názov na obrazovku.
    pub fn nazov(self) -> &'static str {
        match self {
            Druh::Film => "Film",
            Druh::Serial => "Seriál",
            Druh::Sport => "Šport",
            Druh::Dokument => "Dokument",
            Druh::Deti => "Pre deti",
            Druh::Spravy => "Správy",
            Druh::Zabava => "Zábava",
            Druh::Kultura => "Kultúra",
        }
    }
}

/// Stanica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stanica {
    pub id: String,
    pub nazov: String,
    /// krajina stanice (dvojpísmenový kód)
    pub krajina: Option<String>,
    /// 1 = Slovensko a Česko, 2 = Poľsko a Maďarsko, 3 = vybrané zahraničné, 4 = ostatné
    pub poradie: u8,
}

impl Stanica {
    /// Stanica s poradím 4 (ostatné) a bez krajiny.
    pub fn nova(id: impl Into<String>, nazov: impl Into<String>) -> Stanica {
        Stanica { id: id.into(), nazov: nazov.into(), krajina: None, poradie: 4 }
    }
}

/// Relácia. Povinné sú `stanica`, `od`, `do_` a `nazov`; ostatné môže zdroj vynechať.
#[derive(Debug, Clone, PartialEq)]
pub struct Relacia {
    pub id: String,
    pub stanica: String,
    /// začiatok (sekundy od 1970, UTC)
    pub od: i64,
    /// koniec (sekundy od 1970, UTC)
    pub do_: i64,
    pub nazov: String,
    pub povodny: Option<String>,
    pub podnazov: Option<String>,
    pub rok: Option<i32>,
    pub druh: Druh,
    pub zanre: Vec<String>,
    pub opis: Option<String>,
    pub ludia: Option<Vec<String>>,
    /// krajiny výroby, prvá je hlavná: SK, CZ, CS (Československo), US…
    pub krajiny: Option<Vec<String>>,
    /// 0 až 10
    pub hodnotenie: Option<f64>,
    /// dĺžka samotného filmu bez reklám (minúty)
    pub dlzka_filmu: Option<f64>,
    pub seria: Option<u32>,
    pub cast: Option<u32>,
    pub premiera: bool,
    pub nazivo: bool,
    pub titulky: bool,
    pub audiokomentar: bool,
    /// napríklad `movie/603` alebo `tv/1396`
    pub tmdb: Option<String>,
    /// napríklad `tt0133093`
    pub imdb: Option<String>,
}

impl Relacia {
    /// Relácia s povinnými údajmi; druh `zabava`, bez žánrov.
    pub fn nova(
        id: impl Into<String>,
        stanica: impl Into<String>,
        od: i64,
        do_: i64,
        nazov: impl Into<String>,
        druh: Druh,
    ) -> Relacia {
        Relacia {
            id: id.into(),
            stanica: stanica.into(),
            od,
            do_,
            nazov: nazov.into(),
            povodny: None,
            podnazov: None,
            rok: None,
            druh,
            zanre: Vec::new(),
            opis: None,
            ludia: None,
            krajiny: None,
            hodnotenie: None,
            dlzka_filmu: None,
            seria: None,
            cast: None,
            premiera: false,
            nazivo: false,
            titulky: false,
            audiokomentar: false,
            tmdb: None,
            imdb: None,
        }
    }

    /// Dĺžka vo vysielaní v minútach (desatinná).
    pub fn minuty(&self) -> f64 {
        (self.do_ - self.od) as f64 / 60.0
    }

    /// Beží v čase `t`?
    pub fn bezi(&self, t: i64) -> bool {
        self.od <= t && t < self.do_
    }

    /// Má žáner?
    pub fn ma_zaner(&self, z: &str) -> bool {
        self.zanre.iter().any(|x| x == z)
    }
}

/// Program: stanice a relácie (relácie v poradí zdroja; po spojení podľa staníc a začiatku).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Program {
    pub stanice: Vec<Stanica>,
    pub relacie: Vec<Relacia>,
}

impl Program {
    /// Stanica podľa identifikátora.
    pub fn stanica(&self, id: &str) -> Option<&Stanica> {
        self.stanice.iter().find(|s| s.id == id)
    }

    /// Relácie stanice zoradené podľa začiatku.
    pub fn relacie_stanice(&self, id: &str) -> Vec<&Relacia> {
        let mut v: Vec<&Relacia> = self.relacie.iter().filter(|r| r.stanica == id).collect();
        v.sort_by_key(|r| r.od);
        v
    }

    /// Relácie stanice, ktoré sa prekrývajú s oknom `od` … `do_` (mriežka).
    pub fn v_okne(&self, id: &str, od: i64, do_: i64) -> Vec<&Relacia> {
        self.relacie_stanice(id).into_iter().filter(|r| r.do_ > od && r.od < do_).collect()
    }

    /// Relácia podľa identifikátora.
    pub fn relacia(&self, id: &str) -> Option<&Relacia> {
        self.relacie.iter().find(|r| r.id == id)
    }
}

/// Druh titulu v databáze.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DruhTitulu {
    Film,
    Serial,
}

/// Titul z databázy titulov alebo zo zoznamu diváka (služba sledovania, TMDB …).
#[derive(Debug, Clone, PartialEq)]
pub struct Titul {
    pub druh: DruhTitulu,
    /// číslo v databáze, z ktorej pochádza; 0 = neznáme
    pub cislo: u64,
    pub nazov: String,
    pub povodny: String,
    pub rok: Option<i32>,
    pub tmdb: Option<u64>,
    pub imdb: Option<String>,
    pub hodnotenie: Option<f64>,
    /// dĺžka v minútach
    pub dlzka: Option<f64>,
    pub opis: Option<String>,
}
