//! **H357 (A, 21. 12. 2026) – čierna skrinka: trvalý zber chýb na kľúči v režime používateľa.**
//!
//! [F] V režime používateľa (`rezim=pouzivatel`, H340) ide denník KLÍČA len do kmsg a pstore a `zber::hlasenie`
//! bez kľúča domácnosti riadok zahodí – na kľúči neostane nič trvalé. Čierna skrinka drží v pamäti krátky súhrn
//! a raz za čas ho zapíše na **2. oddiel** (`ORCHIDEA/CIERNA_SKRINKA/SKRINKA.TXT`, nie zavádzací):
//!
//! - **stavové počítadlá za posledných 31 dní** ([`DNI`], H397: mesiac – predtým 7): teploty min/max, čas nad 78 °C, zásahy poistky a brzdy,
//!   pády Domova a KLÍČA (výklad pstore), dôvody reštartov, výsledky aktualizácií, chyby prehrávača (kodek,
//!   rozlíšenie), výpadky linky;
//! - hlavička: verzia, model, čip PHY a rýchlosť linky, kritický bod jadra, pseudonym (8 náhodných bajtov z prvého
//!   štartu – nie MAC, nie sériové číslo);
//! - **posledných [`RIADKOV`] dôležitých riadkov** denníka (chyby, poistka, pády, reštarty), každý prečistený
//!   ([`cisti`]).
//!
//! **Súkromie:** nikdy tituly, adresy URL, IP, MAC, mená, obec, SSID, adresa servera S3 ani údaje IPTV – ukladajú sa
//! len riadky s technickými značkami a aj tie prejdú filtrom (adresy, cesty, úvodzovky, citlivé kľúče `k=v` preč).
//! **Nič neodosiela.** Formát je textový – vlastník súbor otvorí v Poznámkovom bloku.
//!
//! **Chladne a šetrne ku karte:** zápis najviac raz za [`ZAPIS_NAJSKOR_PO`] a len mimo filmu (po páde raz hneď po
//! štarte); bez nových udalostí len raz za [`ZAPIS_LEN_TEPLOT`]. Súbor sa prepíše celý atomicky
//! (`nastavenia_oddiel::zapis_atomicky`) a nikdy nepresiahne [`NAJVIAC_BAJTOV`].
//!
//! **H405 (24. 12. 2026):** X96 s kľúčom bcb93f4b mal v súbore len prvých 6 s po štarte, hoci bežala ~5 min a mala 6×
//! `FILM_CHYBA` – po Vypnúť (pohotovosť) vlastník vytiahol zdroj skôr, ako uplynulo 10 min. Preto: (1) pred
//! pohotovosťou a „len obraz“ ([`zapis_pri_vypnuti`]) a pred každým riadeným reštartom či vypnutím
//! ([`zapis_hned`]) sa zapíše hneď; (2) **naliehavý riadok** ([`je_naliehavy`] – chyba filmu, pád, poistka, chyba
//! úložiska …) sa zapíše najneskôr do [`NALIEHAVY_NAJSKOR_PO`] (60 s) po predošlom zápise, nie skôr ako
//! [`NALIEHAVY_ZBER`] (15 s) po prvom naliehavom riadku (dávka opakovaní sa zapíše naraz) a najviac
//! [`NALIEHAVYCH_ZA_HODINU`]-krát za hodinu (potom znova raz za 10 min) – pravidlo [`smie_zapisat`]. Počas filmu sa
//! ani naliehavý riadok nezapisuje (zapíše sa hneď po filme).
//!
//! Vývojový režim sa nemení: pred rozhodnutím o režime sa udalosti len držia v pamäti ([`Rezim::Nezname`]); bez
//! `rezim=pouzivatel` sa zahodia a skrinka sa vypne.
//!
//! **H360:** hlavička má aj dátum prvého štartu (`prvy_start=`), poslednej kritickej udalosti
//! (`posledna_kriticka=`) a čas posledného súhrnu hlásení (`posledny_suhrn=`); časť **`[podrobne]`** drží riadky
//! podrobného merania prvých 14 dní (hodinové teploty čipu a DDR, linka, každý film – len technické hodnoty,
//! [`PODROBNE_RIADKOV`]). Súbor ostáva ≤ 512 KiB (H397; predtým 256 KiB). Odosiela ich (zašifrované, len so súhlasom `hlasenia_von=ano`)
//! [`crate::hlasenia_von`]; skrinka sama stále nič neodosiela.

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Priečinok na 2. oddiele.
pub const PRIECINOK: &str = "ORCHIDEA/CIERNA_SKRINKA";
/// Súbor čiernej skrinky.
pub const SUBOR: &str = "SKRINKA.TXT";
/// Súbor nikdy nepresiahne toľko bajtov (kruh – najstaršie riadky odpadnú). **H397 (23. 12.):** 512 KiB, aby sa zmestil
/// mesiac (31 dní počítadiel + 1000 riadkov po ≤ 240 znakov + 1200 riadkov podrobného merania) – zápis ostáva
/// najviac raz za 10 min a mimo filmu, len je väčší.
pub const NAJVIAC_BAJTOV: usize = 512 * 1024;
/// Toľko dní počítadiel (H397: mesiac).
pub const DNI: usize = 31;
/// Toľko posledných dôležitých riadkov (H397: 1000 – skúšobný deň 23. 12. mal 109 riadkov za deň, bežný deň menej).
pub const RIADKOV: usize = 1000;
/// Najdlhší uložený riadok (znakov).
pub const NAJDLHSI_RIADOK: usize = 240;
/// Medzi dvoma zápismi aspoň toľko.
pub const ZAPIS_NAJSKOR_PO: Duration = Duration::from_secs(10 * 60);
/// Bez nových udalostí (len teploty) sa zapíše najviac raz za toľko.
pub const ZAPIS_LEN_TEPLOT: Duration = Duration::from_secs(60 * 60);
/// Teplota, nad ktorou sa počíta čas (°C) – začiatok brzdenia filmu v režime používateľa (strop 82 − 4). **H400:**
/// brzdenie filmu človeka pod 90 °C je vypnuté – počítadlo ostáva (porovnanie s dňami pred H400, Domov mimo filmu).
pub const TEPLOTA_POCITANA_C: f64 = 78.0;
/// **H400:** čas aspoň pri tejto teplote (°C) sa počíta zvlášť (`nad90_s`) – pásmo poistky horúčavy H353, kde sa film
/// znova brzdí a po 60 s pozastaví.
pub const TEPLOTA_POISTKY_C: f64 = crate::strazca::POISTKA_HORUCAVY_C;
/// **H360:** najviac riadkov podrobného merania (14 dní × 24 hodín + filmy, s rezervou).
pub const PODROBNE_RIADKOV: usize = 1200;
/// **H405 (24. 12.):** naliehavý riadok sa zapíše najskôr toľko po predošlom zápise (strop „raz za minútu“ –
/// karta alebo USB kľúč sa zbytočne neopotrebúva). Zároveň najneskôr – naliehavý riadok tak nečaká dlhšie ako 60 s.
pub const NALIEHAVY_NAJSKOR_PO: Duration = Duration::from_secs(60);
/// **H405:** od prvého naliehavého riadku sa počká aspoň toľko – opakované chyby jednej príčiny (napr. 6× `FILM_CHYBA`
/// pri opakovaní filmu, Domov padajúci dookola) sa zapíšu jedným zápisom, nie každá zvlášť.
pub const NALIEHAVY_ZBER: Duration = Duration::from_secs(15);
/// **H405:** najviac toľko naliehavých zápisov za poslednú hodinu – pri chybe, ktorá sa opakuje stále (slučka), by
/// minútový zápis 512 KiB súboru bol až 720 MB denne; po vyčerpaní platí znova [`ZAPIS_NAJSKOR_PO`] (10 min), takže
/// najhorší prípad je 6 + 6 zápisov za hodinu namiesto 6.
pub const NALIEHAVYCH_ZA_HODINU: usize = 6;

/// Udalosti, ktoré správca hlási priamo (ostatné rozpozná [`riadok`] podľa značiek denníka).
#[derive(Debug, Clone, PartialEq)]
pub enum Udalost {
    /// poistka horúčavy pozastavila film (H353)
    ZasahPoistky,
    /// tvrdá brzda zastavila film (H357)
    StopBrzdy,
    /// riadené vypnutie horúčavou (H357)
    VypnutieHorucavou,
    /// predošlý štart skončil nečakane – výklad záznamníka pádov (pstore)
    PadPredosleho(String),
    /// výsledok kontroly aktualizácie (slovo: `nic`, `pripravena`, `odmietnuta`, `zlyhala`, `chyba_siete` …)
    Aktualizacia(&'static str),
}

/// Stav zapnutia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Rezim {
    /// pred načítaním nastavenia – udalosti sa držia v pamäti
    Nezname = 0,
    /// `rezim=pouzivatel` – zbiera a zapisuje
    Aktivna = 1,
    /// vývojový režim – nič
    Vypnuta = 2,
}

static REZIM: AtomicU8 = AtomicU8::new(Rezim::Nezname as u8);
static STAV: Mutex<Option<Skrinka>> = Mutex::new(None);

fn rezim() -> Rezim {
    match REZIM.load(Ordering::Relaxed) {
        1 => Rezim::Aktivna,
        2 => Rezim::Vypnuta,
        _ => Rezim::Nezname,
    }
}

/// Počítadlá jedného dňa (UTC).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Den {
    /// `RRRR-MM-DD`
    pub datum: String,
    pub teplota_min: Option<f64>,
    pub teplota_max: Option<f64>,
    /// sekundy nad [`TEPLOTA_POCITANA_C`]
    pub nad78_s: f64,
    /// **H400:** sekundy aspoň pri [`TEPLOTA_POISTKY_C`]
    pub nad90_s: f64,
    /// **H360:** dĺžka behu za deň v sekundách (súčet krokov strážcu) – v súbore `beh_min=`
    pub beh_s: f64,
    /// ďalšie počítadlá (`pady_domova`, `aktualizacia.nic`, `chyba_prehravaca.hevc.2160p` …)
    pub pocty: BTreeMap<String, u64>,
}

impl Den {
    fn novy(datum: &str) -> Den {
        Den { datum: datum.to_string(), ..Den::default() }
    }

    pub fn pridaj(&mut self, kluc: &str, n: u64) {
        *self.pocty.entry(kluc.to_string()).or_insert(0) += n;
    }

    /// Riadok dňa (aj do súhrnu hlásení H360).
    pub fn riadok(&self) -> String {
        let c = |x: Option<f64>| x.map_or("-".to_string(), |v| format!("{v:.1}"));
        let mut r = format!(
            "den={} teplota_min={} teplota_max={} nad78_s={:.0} nad90_s={:.0}",
            self.datum,
            c(self.teplota_min),
            c(self.teplota_max),
            self.nad78_s,
            self.nad90_s
        );
        if self.beh_s > 0.0 {
            r.push_str(&format!(" beh_min={:.0}", self.beh_s / 60.0));
        }
        for (k, v) in &self.pocty {
            r.push_str(&format!(" {k}={v}"));
        }
        r
    }

    fn z_riadku(r: &str) -> Option<Den> {
        let mut d = Den::default();
        for (k, v) in r.split_whitespace().filter_map(|p| p.split_once('=')) {
            match k {
                "den" => d.datum = v.to_string(),
                "teplota_min" => d.teplota_min = v.parse().ok(),
                "teplota_max" => d.teplota_max = v.parse().ok(),
                "nad78_s" => d.nad78_s = v.parse().unwrap_or(0.0),
                "nad90_s" => d.nad90_s = v.parse().unwrap_or(0.0),
                "beh_min" => d.beh_s = v.parse::<f64>().unwrap_or(0.0) * 60.0,
                _ => {
                    if let Ok(n) = v.parse() {
                        d.pocty.insert(k.to_string(), n);
                    }
                }
            }
        }
        (d.datum.len() == 10).then_some(d)
    }

    /// Zlúči počítadlá druhého záznamu toho istého dňa.
    fn zluc(&mut self, o: &Den) {
        self.teplota_min = match (self.teplota_min, o.teplota_min) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        self.teplota_max = match (self.teplota_max, o.teplota_max) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        self.nad78_s += o.nad78_s;
        self.nad90_s += o.nad90_s;
        self.beh_s += o.beh_s;
        for (k, v) in &o.pocty {
            self.pridaj(k, *v);
        }
    }
}

/// Celý obsah čiernej skrinky (čisté údaje – skúšky bez karty).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Skrinka {
    pub pseudonym: String,
    pub verzia: String,
    pub model: String,
    pub phy: String,
    pub linka_mbs: String,
    pub kriticky_bod: String,
    pub dni: VecDeque<Den>,
    pub riadky: VecDeque<String>,
    /// **H360:** dátum prvého štartu kľúča v režime používateľa (`RRRR-MM-DD`, UTC; prázdny – čas ešte nebol známy)
    pub prvy_start: String,
    /// **H360:** dátum poslednej kritickej udalosti (frekvencia súhrnu)
    pub posledna_kriticka: String,
    /// **H360:** čas posledného zostaveného súhrnu hlásení (sekundy od 1970; 0 = ešte nebol)
    pub posledny_suhrn: u64,
    /// **H360:** riadky podrobného merania (`hod …`, `film …`) – najviac [`PODROBNE_RIADKOV`]
    pub podrobne: VecDeque<String>,
    /// od posledného zápisu prišla udalosť alebo riadok (nie len teplota)
    pub zmena: bool,
    /// od posledného zápisu sa zmenila teplota
    pub zmena_teploty: bool,
    /// **H405:** kedy prišiel prvý naliehavý riadok od posledného zápisu ([`je_naliehavy`]); zápis ho vynuluje
    pub naliehava_od: Option<Instant>,
}

impl Skrinka {
    /// Počítadlá dňa `datum` (nový deň vytlačí najstarší – najviac [`DNI`]).
    pub fn den(&mut self, datum: &str) -> &mut Den {
        if self.dni.back().is_none_or(|d| d.datum != datum) {
            if let Some(i) = self.dni.iter().position(|d| d.datum == datum) {
                // hodiny išli späť (nastavenie času) – ten istý deň ostane, kde je
                return &mut self.dni[i];
            }
            self.dni.push_back(Den::novy(datum));
            while self.dni.len() > DNI {
                self.dni.pop_front();
            }
        }
        self.dni.back_mut().expect("práve pridaný deň")
    }

    /// Dôležitý riadok do kruhu (už prečistený) – najviac [`RIADKOV`].
    pub fn pridaj_riadok(&mut self, r: String) {
        self.riadky.push_back(r);
        while self.riadky.len() > RIADKOV {
            self.riadky.pop_front();
        }
        self.zmena = true;
    }

    /// **H360:** riadok podrobného merania (už bez súkromných údajov) – najviac [`PODROBNE_RIADKOV`].
    pub fn pridaj_podrobne(&mut self, r: String) {
        self.podrobne.push_back(r);
        while self.podrobne.len() > PODROBNE_RIADKOV {
            self.podrobne.pop_front();
        }
        self.zmena = true;
    }

    /// **H405:** naliehavý riadok alebo udalosť – zapíše sa skôr ([`smie_zapisat`]); čas drží prvý od zápisu.
    pub fn oznac_naliehavu(&mut self, teraz: Instant) {
        self.naliehava_od.get_or_insert(teraz);
        self.zmena = true;
    }

    /// **H444 (25. 12.):** zápis na kartu zlyhal – príznaky zmeny sa vrátia (ďalší krok, Vypnúť alebo reštart to
    /// skúsi znova; doteraz sa vynulovali **pred** zápisom a po chybe sa už nič neopakovalo, kým nepribudla nová
    /// zmena), počítadlo dňa `zapisy_zlyhane` a riadok s dôvodom (bez ciest), aby ho prvý úspešný zápis ukázal.
    /// Opakovanie tej istej chyby pridá riadok najviac raz za beh na druh chyby (kruh nezaplní).
    pub fn zapis_zlyhal(&mut self, datum: &str, cas: &str, chyba: &str, naliehava_od: Option<Instant>) {
        self.den(datum).pridaj("zapisy_zlyhane", 1);
        let dovod = cisti(&jednoriadkovy(chyba));
        let znacka = format!("SKRINKA_ZAPIS zlyhal chyba={dovod}");
        if !self.riadky.iter().any(|r| r.contains(&znacka)) {
            self.pridaj_riadok(format!("{cas} {znacka} (H444)"));
        }
        self.zmena = true;
        if self.naliehava_od.is_none() {
            self.naliehava_od = naliehava_od;
        }
    }

    /// Udalosť do počítadiel dňa `datum`.
    pub fn udalost(&mut self, u: &Udalost, datum: &str, cas: &str) {
        match u {
            Udalost::ZasahPoistky => self.den(datum).pridaj("zasahy_poistky", 1),
            Udalost::StopBrzdy => self.den(datum).pridaj("stopy_brzdy", 1),
            Udalost::VypnutieHorucavou => self.den(datum).pridaj("vypnutia_horucavou", 1),
            Udalost::PadPredosleho(v) => {
                // po riadenom reštarte (dôvod už je v počítadlách) nejde o pád
                let riadeny = v.contains("riadený reštart") || v.contains("riadené vypnutie");
                self.den(datum).pridaj(if riadeny { "starty_po_riadenom" } else { "pady_klica" }, 1);
                self.pridaj_riadok(format!("{cas} PAD_PREDOSLEHO_STARTU {}", cisti(v)));
            }
            Udalost::Aktualizacia(s) => self.den(datum).pridaj(&format!("aktualizacia.{}", slovo(s)), 1),
        }
        self.zmena = true;
    }

    /// Teplota z kroku strážcu (`dt_s` od predošlého kroku).
    pub fn teplota(&mut self, t: f64, dt_s: f64, datum: &str) {
        let d = self.den(datum);
        // H360: dĺžka behu za deň (kroky strážcu, najviac 60 s na krok)
        d.beh_s += dt_s.clamp(0.0, 60.0);
        let pred = (d.teplota_min, d.teplota_max);
        d.teplota_min = Some(d.teplota_min.map_or(t, |m| m.min(t)));
        d.teplota_max = Some(d.teplota_max.map_or(t, |m| m.max(t)));
        if t > TEPLOTA_POCITANA_C {
            d.nad78_s += dt_s.clamp(0.0, 60.0);
        }
        // H400: pásmo poistky (≥ 90 °C) zvlášť
        if t >= TEPLOTA_POISTKY_C {
            d.nad90_s += dt_s.clamp(0.0, 60.0);
        }
        if pred != (d.teplota_min, d.teplota_max) || t > TEPLOTA_POCITANA_C {
            self.zmena_teploty = true;
        }
    }

    /// Text súboru – nikdy viac ako [`NAJVIAC_BAJTOV`] (najstaršie riadky odpadnú).
    pub fn text(&self, zapisane: &str) -> String {
        let mut hlava = String::new();
        hlava.push_str("ORCHIDEA – čierna skrinka (H357)\n");
        hlava.push_str(
            "Len technické údaje krabičky: žiadne tituly, adresy, IP, mená, miesto ani sledovanie. Nič sa neodosiela.\n",
        );
        hlava.push_str("format=1\n");
        for (k, v) in [
            ("pseudonym", &self.pseudonym),
            ("verzia", &self.verzia),
            ("model", &self.model),
            ("phy", &self.phy),
            ("linka_mbs", &self.linka_mbs),
            ("kriticky_bod", &self.kriticky_bod),
            ("prvy_start", &self.prvy_start),
            ("posledna_kriticka", &self.posledna_kriticka),
        ] {
            hlava.push_str(&format!("{k}={}\n", jednoriadkovy(v)));
        }
        hlava.push_str(&format!("posledny_suhrn={}\n", self.posledny_suhrn));
        hlava.push_str(&format!("zapisane={zapisane}\n\n[dni] posledných {DNI} dní (UTC)\n"));
        for d in &self.dni {
            hlava.push_str(&d.riadok());
            hlava.push('\n');
        }
        // H360: podrobné meranie – pri nedostatku miesta odpadnú najprv dôležité riadky, potom najstaršie podrobné
        let mut podrobne: Vec<&str> = self.podrobne.iter().map(String::as_str).collect();
        let mut riadky: Vec<&str> = self.riadky.iter().map(String::as_str).collect();
        let hlavicky = format!(
            "\n[podrobne] podrobné meranie H360 (najviac {PODROBNE_RIADKOV} riadkov)\n\n[riadky] posledných {RIADKOV} \
             dôležitých riadkov\n"
        );
        let mut dlzka = hlava.len()
            + hlavicky.len()
            + podrobne.iter().map(|r| r.len() + 1).sum::<usize>()
            + riadky.iter().map(|r| r.len() + 1).sum::<usize>();
        let mut zahodene = 0;
        while dlzka > NAJVIAC_BAJTOV && !riadky.is_empty() {
            dlzka -= riadky.remove(0).len() + 1;
            zahodene += 1;
        }
        while dlzka > NAJVIAC_BAJTOV && !podrobne.is_empty() {
            dlzka -= podrobne.remove(0).len() + 1;
        }
        if !self.podrobne.is_empty() {
            hlava.push_str(&format!(
                "\n[podrobne] podrobné meranie H360 (najviac {PODROBNE_RIADKOV} riadkov)\n"
            ));
            for r in podrobne {
                hlava.push_str(r);
                hlava.push('\n');
            }
        }
        hlava.push_str(&format!("\n[riadky] posledných {RIADKOV} dôležitých riadkov\n"));
        let mut t = hlava;
        for r in riadky {
            t.push_str(r);
            t.push('\n');
        }
        if zahodene > 0 && t.len() + 40 <= NAJVIAC_BAJTOV {
            t.push_str(&format!("(kruh: {zahodene} najstarších riadkov vynechaných)\n"));
        }
        if t.len() > NAJVIAC_BAJTOV {
            // len patologická hlavička – orezať na hranici znaku
            let mut k = NAJVIAC_BAJTOV;
            while !t.is_char_boundary(k) {
                k -= 1;
            }
            t.truncate(k);
        }
        t
    }

    /// Prečíta skôr zapísaný súbor (počítadlá, pseudonym a riadky pokračujú po reštarte).
    pub fn z_textu(t: &str) -> Skrinka {
        let mut s = Skrinka::default();
        let mut cast = "";
        for r in t.lines() {
            if r.starts_with("[dni]") {
                cast = "dni";
                continue;
            }
            if r.starts_with("[riadky]") {
                cast = "riadky";
                continue;
            }
            if r.starts_with("[podrobne]") {
                cast = "podrobne";
                continue;
            }
            match cast {
                "" => {
                    if let Some((k, v)) = r.split_once('=') {
                        let v = v.to_string();
                        match k {
                            "pseudonym" if je_pseudonym(&v) => s.pseudonym = v,
                            "verzia" => s.verzia = v,
                            "model" => s.model = v,
                            "phy" => s.phy = v,
                            "linka_mbs" => s.linka_mbs = v,
                            "kriticky_bod" => s.kriticky_bod = v,
                            "prvy_start" if je_datum(&v) => s.prvy_start = v,
                            "posledna_kriticka" if je_datum(&v) => s.posledna_kriticka = v,
                            "posledny_suhrn" => s.posledny_suhrn = v.parse().unwrap_or(0),
                            _ => {}
                        }
                    }
                }
                "dni" => {
                    if let Some(d) = Den::z_riadku(r) {
                        s.dni.push_back(d);
                    }
                }
                "podrobne" => {
                    if !r.is_empty() {
                        s.podrobne.push_back(r.to_string());
                    }
                }
                _ => {
                    if !r.is_empty() && !r.starts_with("(kruh:") {
                        s.riadky.push_back(r.to_string());
                    }
                }
            }
        }
        while s.dni.len() > DNI {
            s.dni.pop_front();
        }
        while s.riadky.len() > RIADKOV {
            s.riadky.pop_front();
        }
        while s.podrobne.len() > PODROBNE_RIADKOV {
            s.podrobne.pop_front();
        }
        s
    }

    /// Zlúči skôr zapísané (`stare`) s tým, čo sa nazbieralo od štartu (`self` má prednosť v hlavičke).
    pub fn zluc_so_starym(&mut self, stare: Skrinka) {
        if !je_pseudonym(&self.pseudonym) {
            self.pseudonym = stare.pseudonym;
        }
        let mut dni = stare.dni;
        for d in self.dni.drain(..) {
            match dni.iter_mut().find(|x| x.datum == d.datum) {
                Some(x) => x.zluc(&d),
                None => dni.push_back(d),
            }
        }
        while dni.len() > DNI {
            dni.pop_front();
        }
        self.dni = dni;
        let mut riadky = stare.riadky;
        riadky.extend(self.riadky.drain(..));
        while riadky.len() > RIADKOV {
            riadky.pop_front();
        }
        self.riadky = riadky;
        // H360: prvý štart ostáva najstarší, posledná kritická a súhrn najnovšie
        if !stare.prvy_start.is_empty() && (self.prvy_start.is_empty() || stare.prvy_start < self.prvy_start)
        {
            self.prvy_start = stare.prvy_start;
        }
        if stare.posledna_kriticka > self.posledna_kriticka {
            self.posledna_kriticka = stare.posledna_kriticka;
        }
        self.posledny_suhrn = self.posledny_suhrn.max(stare.posledny_suhrn);
        let mut podrobne = stare.podrobne;
        podrobne.extend(self.podrobne.drain(..));
        while podrobne.len() > PODROBNE_RIADKOV {
            podrobne.pop_front();
        }
        self.podrobne = podrobne;
    }
}

/// Pseudonym je 16 malých šestnástkových číslic (8 bajtov).
fn je_pseudonym(p: &str) -> bool {
    p.len() == 16 && p.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Dátum `RRRR-MM-DD`.
fn je_datum(d: &str) -> bool {
    d.len() == 10
        && d.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() })
}

/// Nový pseudonym z `/dev/urandom` (8 bajtov).
fn novy_pseudonym() -> String {
    use std::io::Read;
    let mut b = [0u8; 8];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_err() {
        // bez náhody (nemalo by nastať) – čas so zlomkami; stále nič o človeku
        let n = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        b = n.to_le_bytes();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Hodnota do jedného riadku (bez riadkov a riadiacich znakov, najviac 120 znakov).
fn jednoriadkovy(v: &str) -> String {
    v.chars().filter(|c| !c.is_control()).take(120).collect()
}

/// Slovo do kľúča počítadla: len `a-z 0-9 _`, najviac 16 znakov; prázdne = `ine`.
fn slovo(s: &str) -> String {
    let w: String = s
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(16)
        .collect();
    if w.is_empty() { "ine".into() } else { w }
}

/// Kľúče `k=v`, ktorých hodnota sa nikdy neuloží.
const CITLIVE_KLUCE: [&str; 24] = [
    "titul", "nazov", "názov", "meno", "url", "adresa", "server", "ssid", "obec", "mesto", "stanica",
    "kanal", "kanál", "subor", "súbor", "cesta", "host", "ip", "heslo", "token", "kluc", "kľúč", "mac",
    "playlist",
];

/// **H418:** citlivé kľúče, ktorých hodnota je vždy jedno slovo (adresa, číslo) – za nimi sa ďalšie slová neskrývajú.
/// Ostatné (`titul`, `ssid`, `heslo`, `cesta` …) môžu mať hodnotu s medzerami – skryje sa až po koniec poľa.
const JEDNOSLOVNE_KLUCE: [&str; 6] = ["url", "server", "host", "ip", "mac", "token"];

/// Prípony súborov médií – slovo s nimi je meno súboru (titul).
const PRIPONY_MEDII: [&str; 14] = [
    ".mkv", ".mp4", ".avi", ".ts", ".m2ts", ".mov", ".webm", ".m3u", ".m3u8", ".mp3", ".flac", ".jpg",
    ".png", ".srt",
];

/// **Filter súkromia:** z riadku denníka odstráni všetko, čo by mohlo prezradiť človeka – adresy URL, IP (v4, v6),
/// MAC, e-maily, cesty, mená súborov médií, text v úvodzovkách (tituly, názvy staníc) a hodnoty citlivých kľúčov
/// (`titul=`, `ssid=`, `server=` …). Výsledok najviac [`NAJDLHSI_RIADOK`] znakov.
pub fn cisti(r: &str) -> String {
    // 1. text v úvodzovkách preč (všetky bežné druhy)
    let mut bez = String::with_capacity(r.len());
    let mut v_uvodzovkach: Option<char> = None;
    for c in r.chars() {
        match v_uvodzovkach {
            Some(z) => {
                if c == z {
                    v_uvodzovkach = None;
                    bez.push('…');
                }
            }
            None => match c {
                '"' => v_uvodzovkach = Some('"'),
                '„' => v_uvodzovkach = Some('“'),
                '“' => v_uvodzovkach = Some('”'),
                '«' => v_uvodzovkach = Some('»'),
                '\'' => v_uvodzovkach = Some('\''),
                c if c.is_control() => bez.push(' '),
                c => bez.push(c),
            },
        }
    }
    if v_uvodzovkach.is_some() {
        bez.push('…');
    }
    // 2. slovo po slove; H418: hodnota citlivého kľúča môže mať viac slov (`titul=Môj film 2019`) – skryje sa celá
    // až po koniec poľa (ďalšie `k=v`, oddeľovač, alebo slovo končiace čiarkou či bodkočiarkou)
    let mut slova: Vec<String> = Vec::new();
    let mut skryva = false;
    for w in bez.split_whitespace() {
        if skryva {
            if zacina_pole(w) {
                skryva = false;
            } else {
                skryva = !konci_pole(w);
                continue;
            }
        }
        if let Some(k) = citlivy_kluc(w) {
            slova.push(format!("{k}=‹skryté›"));
            let hodnota = w.split_once('=').map_or("", |(_, v)| v);
            let kl = k.to_lowercase();
            let jednoslovny = JEDNOSLOVNE_KLUCE.iter().any(|c| kl == *c || kl.ends_with(&format!("_{c}")));
            skryva = !jednoslovny && (hodnota.is_empty() || !konci_pole(hodnota));
            continue;
        }
        slova.push(cisti_slovo(w));
    }
    let mut v = slova.join(" ");
    if v.chars().count() > NAJDLHSI_RIADOK {
        v = v.chars().take(NAJDLHSI_RIADOK - 1).collect::<String>() + "…";
    }
    v
}

/// Kľúč `k=v`, ktorého hodnota sa nikdy neuloží ([`CITLIVE_KLUCE`], aj s predponou `iptv_heslo`); inak `None`.
fn citlivy_kluc(w: &str) -> Option<&str> {
    let (k, _) = w.split_once('=')?;
    let kl = k.to_lowercase();
    CITLIVE_KLUCE.iter().any(|c| kl == *c || kl.ends_with(&format!("_{c}"))).then_some(k)
}

/// **H418:** začína slovom nové pole? `k=v` s kľúčom zo znakov `a-z 0-9 _` (aj veľkých), oddeľovač (`–`, `-`,
/// `|`, `·`, `—`) alebo poradové číslo `#12`.
fn zacina_pole(w: &str) -> bool {
    if matches!(w, "–" | "-" | "|" | "·" | "—") {
        return true;
    }
    // poradové číslo riadku (`#12`) – technická značka, nie časť mena
    if let Some(c) = w.strip_prefix('#')
        && !c.is_empty()
        && c.bytes().all(|b| b.is_ascii_digit())
    {
        return true;
    }
    match w.split_once('=') {
        Some((k, _)) => !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
        None => false,
    }
}

/// **H418:** končí slovom pole? (čiarka, bodkočiarka alebo zátvorka na konci)
fn konci_pole(w: &str) -> bool {
    w.ends_with([',', ';', ')', ']'])
}

fn cisti_slovo(w: &str) -> String {
    // k=v s citlivým kľúčom
    if let Some(k) = citlivy_kluc(w) {
        return format!("{k}=‹skryté›");
    }
    let holy =
        w.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | ',' | ';' | '.' | ':' | '<' | '>'));
    let male = holy.to_lowercase();
    if male.contains("://") || male.starts_with("www.") {
        return "‹url›".into();
    }
    if holy.contains('@') && holy.contains('.') {
        return "‹adresa›".into();
    }
    if holy.starts_with('/') || holy.starts_with("~/") || holy.contains('\\') {
        return "‹cesta›".into();
    }
    if PRIPONY_MEDII.iter().any(|p| male.ends_with(p) || male.contains(&format!("{p}?"))) {
        return "‹súbor›".into();
    }
    if je_ipv4(holy) || je_ipv6_alebo_mac(holy) {
        return "‹ip›".into();
    }
    // H418: meno hostiteľa (`iptv.example.cz`, `example.com:8080`) – prezradí poskytovateľa či server človeka
    if je_meno_hostitela(holy) {
        return "‹hostiteľ›".into();
    }
    // hodnota k=v môže byť adresa (napr. `brana=192.168.1.1`, `zdroj=tv.example.cz`)
    if let Some((k, v)) = w.split_once('=') {
        let hv = v.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | ',' | ';' | '.' | '<' | '>'));
        if hv.contains("://")
            || je_ipv4(hv)
            || je_ipv6_alebo_mac(hv)
            || hv.starts_with('/')
            || je_meno_hostitela(hv)
        {
            return format!("{k}=‹skryté›");
        }
    }
    w.to_string()
}

/// **H418:** bežné domény najvyššej úrovne – pri mene s **jednou** bodkou (`example.com`) je meno hostiteľom len
/// s jednou z nich. Vynechané sú tie, ktoré sú zároveň bežnou príponou súboru v denníku (`rs`, `sh`, `py`, `md`,
/// `so`, `zip`, `mov` …) – `domov.rs` či `SKRINKA.TXT` ostanú.
const ZNAME_TLD: &[&str] = &[
    "com", "net", "org", "info", "biz", "io", "tv", "me", "eu", "cz", "sk", "de", "at", "pl", "hu", "uk",
    "fr", "it", "es", "nl", "be", "ch", "ru", "ua", "us", "ca", "co", "cc", "to", "ws", "su", "lt", "lv",
    "ee", "ro", "bg", "hr", "si", "ba", "al", "gr", "tr", "se", "no", "dk", "fi", "ie", "pt", "lu", "li",
    "app", "dev", "xyz", "online", "site", "top", "club", "live", "stream", "pro", "fun", "store", "shop",
    "cloud", "tech", "space", "website", "link", "click", "host", "network", "media", "news", "world",
    "today", "local", "lan", "home", "arpa",
];

/// **H418:** prípony súborov (a technické koncovky), ktoré pri mene s dvoma a viac bodkami **nie sú** doménou
/// (`obraz.img.zip`, `nastavenia.txt.bak`, `libc.so.6` má číselnú koncovku a neprejde aj tak).
const PRIPONY_SUBOROV: &[&str] = &[
    "txt", "img", "zip", "gz", "xz", "zst", "json", "toml", "yaml", "yml", "log", "bin", "conf", "cfg",
    "ini", "md", "rs", "so", "ko", "dtb", "dtbo", "sh", "py", "bak", "tmp", "old", "new", "csv", "xml",
    "html", "htm", "js", "css", "svg", "ttf", "otf", "wav", "ass", "vtt", "sub", "idx", "iso", "exe", "dll",
    "sys", "efi", "part", "lock", "pem", "crt", "der", "key", "service", "mount", "rules", "desktop", "gif",
    "bmp", "jpeg", "webp",
];

/// **H418 – meno hostiteľa** (filter súkromia): časti oddelené bodkou, každá 1–63 znakov `a-z 0-9 -` (nie na
/// začiatku ani konci), posledná (doména najvyššej úrovne) len písmená, 2–12 znakov (alebo `xn--…`); voliteľne port
/// `:číslo`. **Dve a viac bodiek** (`s3.example.org`) – hostiteľ, ak koncovka nie je prípona súboru; **jedna bodka**
/// (`example.com`) – len so známou doménou ([`ZNAME_TLD`]). Čísla verzií (`1.2.3`, `avc1.640028`, `mp4a.40.2`)
/// a súbory (`SKRINKA.TXT`, `domov.rs`) nie sú hostiteľ – koncovka nie je písmenová alebo nie je známa.
fn je_meno_hostitela(w: &str) -> bool {
    // port a bodka na konci (plne kvalifikované meno) preč
    let w = match w.rsplit_once(':') {
        Some((h, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => w,
    };
    let w = w.strip_suffix('.').unwrap_or(w);
    let casti: Vec<&str> = w.split('.').collect();
    if casti.len() < 2 || w.len() > 253 {
        return false;
    }
    let cast_ok = |c: &str| {
        !c.is_empty()
            && c.len() <= 63
            && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !c.starts_with('-')
            && !c.ends_with('-')
    };
    if !casti.iter().all(|c| cast_ok(c)) {
        return false;
    }
    let tld = casti[casti.len() - 1].to_ascii_lowercase();
    let pismenova = (2..=12).contains(&tld.len()) && tld.bytes().all(|b| b.is_ascii_alphabetic());
    if !(pismenova || tld.starts_with("xn--")) {
        return false;
    }
    if casti.len() >= 3 {
        !PRIPONY_SUBOROV.contains(&tld.as_str())
    } else {
        ZNAME_TLD.contains(&tld.as_str())
    }
}

/// IPv4 (aj s portom alebo maskou).
fn je_ipv4(w: &str) -> bool {
    let w = w.split(['/', ':']).next().unwrap_or("");
    let casti: Vec<&str> = w.split('.').collect();
    casti.len() == 4
        && casti.iter().all(|c| !c.is_empty() && c.len() <= 3 && c.bytes().all(|b| b.is_ascii_digit()))
}

/// IPv6 alebo MAC: len šestnástkové číslice, `:` a `.` (zóna `%eth0` a predpona `/64` sa odrežú) a buď `::`, alebo
/// aspoň 6 častí (MAC, plná IPv6); čas `12:34:56` (3 časti) nie je adresa.
fn je_ipv6_alebo_mac(w: &str) -> bool {
    let w = w.trim_start_matches('[').split([']', '%', '/']).next().unwrap_or("");
    if !w.bytes().all(|b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.'))
        || !w.bytes().any(|b| b.is_ascii_hexdigit())
    {
        return false;
    }
    w.contains("::") || w.split(':').count() >= 6
}

/// Značky dôležitých riadkov denníka (chyby, poistka, pády, reštarty, aktualizácie, sieť). **H396:** zoznam bez
/// pevnej dĺžky (pri zlúčení vetiev sa dĺžka poľa rozchádzala).
const DOLEZITE: &[&str] = &[
    // oprava 26. 12. (D, žiadosť A): jeden riadok za stanicu rádia – kodek, HTTP, ICY, hrala, prvý zvuk, dôvod
    "RADIO_STANICA",
    // H373: fázy štartu od jadra po Domov a pomalé úseky slučky; prvý štart kľúča
    "START_FAZA",
    "START_PRVY",
    // H378: prevzatia obrazu pri štarte (zmena režimu HDMI, čierne medzisnímky) a ich súhrn
    "START_OBRAZ",
    "CHYBA",
    "chyba",
    "zlyhal",
    "NEVYKONAN",
    "ODMIETNUT",
    "TEPLO_POISTKA",
    "TEPLO_BRZDA",
    "Domov skončil",
    "riadený reštart",
    "riadené vypnutie",
    // H376: vypnutie človekom (tlačidlo napájania, Nastavenia); H382: reštart človekom a pohotovosť (začiatok, koniec)
    "VYPNUTIE",
    "POHOTOVOST",
    // H396: reštart s poistkou – volanie, núdzový sysrq, po štarte plánovaný reštart (nie pád) a jeho trvanie
    "RESTART_",
    "STRAZCA_SIETE",
    // H460: počty požiadaviek na server S3 podľa druhu raz za hodinu (len čísla)
    "S3_POZIADAVKY",
    // H489: kartu mal iný proces, oddiel ostal pripojený po skončenom procese
    "KARTA_ZANEPRAZDNENA",
    "KARTA_ZVYSOK",
    // H483: zber pozadí z TMDB pre šetrič Filmy raz za hodinu (len čísla)
    "SETRIC_POZADIA_TMDB",
    // H462: robot „typický deň“ – začiatok a koniec bloku (ok, vynechané, filmov – len čísla)
    "ROBOT_MERANIE",
    // H381: priamy prúd filmu (IPTV VOD), ktorého server na prvú požiadavku s Range poslal 200 – ako číta od pozície
    "FILM_ZDROJ prva_odpoved=200",
    // H406: pokus navyše pri filme IPTV (HLS podľa obsahu alebo prípona m3u8) a jeho výsledok
    "FILM_POKUS",
    // B 25. 12.: súhrn posunov za film (časy do prvej novej snímky, smer, druh) – len čísla
    "FILM_POSUN_SUHRN",
    // H408: čo sa pri filme vybralo za zvuk (vydanie alebo stopa, jazyk, kodek, hrá / nehrá) a ktorý variant HLS
    // (rozlíšenie, tok, počet variantov) – raz za film, bez adries a mien
    "FILM_ZVUK vyber=",
    // H451: prepnutie jazyka zvuku filmu – z ktorého na ktorý vydanie, trvanie a výsledok (bez adries a mien)
    "FILM_ZVUK_PREPNUTIE",
    "FILM_VARIANT",
    // H449: zoznam zvuku OSD doplnený, keď sa zvuk vydania HLS rozbehol až po vzniku OSD
    // (H451: len riadok H449 – predpona „FILM_OSD“ brala aj každý kláves OSD)
    "FILM_OSD zvuk=",
    // H408b: zvukové vydanie HLS sa neotvorilo – ktoré, typ segmentov a dôvod (bez adries)
    "HLS: zvukové vydanie",
    // H450: titulky filmu IPTV z vydaní HLS – ponuknuté, vybraté, jazyk, segmenty, chyby (raz za film, bez adries)
    "FILM_TITULKY_HLS",
    "SIET_LINKA",
    // H418: nastavenie (rezim=pouzivatel) nájdené až v slučke – štart sa rozhodol bez neho
    "NASTAVENIE_NESKORO",
    // H418: účet IPTV po stanici, ktorá sa nespustila – počty spojení (obsadený účet), bez mena a hesla
    "IPTV_UCET",
    // H359: prepnutie sieťového popisu hardvéru X96 (gbit / 100 Mb/s)
    "SIET_POPIS",
    // H458: kláves pri otvorenom hľadaní (IPTV, Kinovňa) nad 300 ms – rozpis času (bez textu hľadania)
    "HLADANIE_KLAVES_POMALY",
    // H497: ovládanie – počty stlačení a odozva raz za 10 min, len keď sa stláčalo (bez klávesov a názvov)
    "OVLADANIE cast=",
    // H497: pokračovanie filmu po pauze – čas od stlačenia po obraz a zvuk (jeden riadok za pauzu, len čísla)
    "FILM_POKRACOVANIE",
    // H431 K0 (B): sonda sťahovania z Kinovne (sonda_k0=ano) – mená polí a čísla, bez adries, id a názvov
    "S3_K0",
    // H464: sonda archívu IPTV (iptv_sonda=ano) – stopy, jazyky, dni archívu, stavy HTTP; bez adries a mien
    "IPTV_SONDA",
    "aktualizácie (H350)",
    // H470: verzia stiahnutá do pamäte, zápis na kľúč s dôvodom (tlačidlo, reštart, pohotovosť …), tichý štart
    "AKTUALIZACIA_STIAHNUTA",
    "AKTUALIZACIA_INSTALACIA",
    "START_V_POHOTOVOSTI",
    "panic",
    "Oops",
    "nepodaril",
    "neodpovedá",
    "NÁVRAT",
    // H501: zmena cesty hlásení (relé / záloha) – len cesta, stav a počty
    "HLASENIA_CESTA",
];

/// Je riadok denníka dôležitý (pôjde do kruhu riadkov)?
pub fn je_dolezity(r: &str) -> bool {
    DOLEZITE.iter().any(|z| r.contains(z)) && !r.contains("čierna skrinka")
}

/// **H405 (24. 12.):** značky naliehavých riadkov – chyba (filmu, úložiska, prehrávača …), pád, poistka a brzda
/// teploty, zlyhanie. Takéto riadky sa nesmú stratiť ani pri vytiahnutí zdroja skôr ako o 10 min; informačné riadky
/// (fázy štartu, linka, pohotovosť) čakajú na bežný zápis.
const NALIEHAVE: &[&str] = &[
    "CHYBA",
    "chyba",
    "zlyhal",
    "TEPLO_POISTKA",
    "TEPLO_BRZDA",
    "Domov skončil",
    "PAD_PREDOSLEHO",
    "panic",
    "Oops",
    "neodpovedá",
    "NEVYKONAN",
];

/// **H405:** je riadok denníka naliehavý (dôležitý a chyba – zapíše sa do minúty, [`smie_zapisat`])?
pub fn je_naliehavy(r: &str) -> bool {
    je_dolezity(r) && NALIEHAVE.iter().any(|z| r.contains(z))
}

/// **H405:** je udalosť správcu naliehavá? Poistka, brzda, vypnutie horúčavou, pád predošlého štartu a zlyhaná alebo
/// odmietnutá aktualizácia áno; bežný výsledok kontroly aktualizácie nie.
pub fn je_naliehava_udalost(u: &Udalost) -> bool {
    match u {
        Udalost::ZasahPoistky
        | Udalost::StopBrzdy
        | Udalost::VypnutieHorucavou
        | Udalost::PadPredosleho(_) => true,
        Udalost::Aktualizacia(s) => matches!(*s, "zlyhala" | "odmietnuta"),
    }
}

/// Počítadlá, ktoré sa dajú vyčítať z riadku denníka (pády Domova, reštarty, chyby prehrávača, sieť).
pub fn pocitadla_riadku(r: &str) -> Vec<String> {
    let mut v = Vec::new();
    if r.contains("Domov skončil n=") {
        v.push("pady_domova".into());
    }
    if let Some(i) = r.find("riadený reštart krabičky (H196): ") {
        // dôvod – prvé slovo (napr. `aktualizácia`, `opustený`) – nie celý text
        let dovod =
            r[i + "riadený reštart krabičky (H196): ".len()..].split_whitespace().next().unwrap_or("");
        v.push(format!("restart.{}", slovo(&bez_diakritiky(dovod))));
    }
    if r.contains("FILM_CHYBA") {
        let pole = |k: &str| r.split_whitespace().find_map(|p| p.strip_prefix(k)).unwrap_or("");
        let rozlisenie = pole("rozlisenie=").replace(['x', 'X'], "_");
        v.push(format!("chyba_prehravaca.{}.{}", slovo(pole("kodek=")), slovo(&rozlisenie)));
    }
    if r.contains("STRAZCA_SIETE") && (r.contains("reštart") || r.contains("výpadok")) {
        v.push("strazca_siete_zasahy".into());
    }
    v
}

fn bez_diakritiky(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'ä' => 'a',
            'č' => 'c',
            'ď' => 'd',
            'é' | 'ě' => 'e',
            'í' => 'i',
            'ĺ' | 'ľ' => 'l',
            'ň' => 'n',
            'ó' | 'ô' => 'o',
            'ŕ' | 'ř' => 'r',
            'š' => 's',
            'ť' => 't',
            'ú' | 'ů' => 'u',
            'ý' => 'y',
            'ž' => 'z',
            c => c,
        })
        .collect()
}

/// Podklad rozhodnutia o zápise ([`smie_zapisat`]) – čisté údaje, skúšky bez karty.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Podklad {
    /// od posledného zápisu prišla udalosť alebo riadok
    pub zmena: bool,
    /// od posledného zápisu sa zmenila teplota
    pub zmena_teploty: bool,
    /// práve beží film (prehrávač správcu, hybrid alebo film Domova)
    pub film: bool,
    /// čas od posledného zápisu (`None` – od štartu ešte nebol)
    pub od_posledneho: Option<Duration>,
    /// **H405:** čas od prvého naliehavého riadku, ktorý ešte nie je zapísaný (`None` – žiadny)
    pub od_naliehavej: Option<Duration>,
    /// **H405:** naliehavých zápisov za poslednú hodinu
    pub naliehavych_za_hodinu: usize,
}

/// Rozhodnutie o zápise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zapisat {
    /// teraz nie
    Nie,
    /// bežný zápis (prvý po štarte, raz za 10 min, len teploty raz za hodinu)
    Bezne,
    /// **H405:** skorší zápis kvôli naliehavému riadku (počíta sa do [`NALIEHAVYCH_ZA_HODINU`])
    Naliehavo,
}

/// Smie sa teraz zapisovať? Nie počas filmu; najskôr [`ZAPIS_NAJSKOR_PO`] po predošlom; bez udalostí (len teploty)
/// najskôr po [`ZAPIS_LEN_TEPLOT`]; bez zmeny vôbec.
///
/// **H405 (24. 12.):** naliehavý riadok (`od_naliehavej`) skôr – keď od neho uplynulo aspoň [`NALIEHAVY_ZBER`]
/// (15 s, dávka opakovaní naraz), od predošlého zápisu aspoň [`NALIEHAVY_NAJSKOR_PO`] (60 s, strop raz za minútu) a za
/// hodinu ešte nebolo [`NALIEHAVYCH_ZA_HODINU`] naliehavých zápisov. Naliehavý riadok tak čaká najviac 60 s (bez
/// filmu a pred vyčerpaním hodinového stropu). Film má prednosť aj pred naliehavým riadkom (ako doteraz – počas filmu
/// sa na kartu nezapisuje; po filme sa zapíše hneď, lebo vtedy už podmienky platia).
pub fn smie_zapisat(p: &Podklad) -> Zapisat {
    if p.film || !(p.zmena || p.zmena_teploty) {
        return Zapisat::Nie;
    }
    let Some(d) = p.od_posledneho else { return Zapisat::Bezne };
    if (p.zmena && d >= ZAPIS_NAJSKOR_PO) || d >= ZAPIS_LEN_TEPLOT {
        return Zapisat::Bezne;
    }
    match p.od_naliehavej {
        Some(n)
            if p.zmena
                && n >= NALIEHAVY_ZBER
                && d >= NALIEHAVY_NAJSKOR_PO
                && p.naliehavych_za_hodinu < NALIEHAVYCH_ZA_HODINU =>
        {
            Zapisat::Naliehavo
        }
        _ => Zapisat::Nie,
    }
}

/// Dátum `RRRR-MM-DD` a čas `RRRR-MM-DD hh:mm:ss` (UTC) zo sekúnd od 1970.
pub fn datum_a_cas(s: u64) -> (String, String) {
    let dni = (s / 86_400) as i64;
    let (r, m, d) = z_dni(dni);
    let sek = s % 86_400;
    let datum = format!("{r:04}-{m:02}-{d:02}");
    let cas = format!("{datum} {:02}:{:02}:{:02}", sek / 3600, sek / 60 % 60, sek % 60);
    (datum, cas)
}

// Občiansky dátum z počtu dní od 1970-01-01 (algoritmus H. Hinnanta „civil_from_days“ – spoločný balík pomôcok).
use orchidea_pomocky::datum::datum_z_dni as z_dni;

fn teraz() -> (String, String) {
    datum_a_cas(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

// ---------------------------------------------------------------------------------------------------------------
// Zapojenie do správcu (globálny stav)
// ---------------------------------------------------------------------------------------------------------------

struct Zapis {
    posledny: Option<Instant>,
    disk: Option<String>,
    carrier: Option<(String, u64)>,
    carrier_kontrola: Option<Instant>,
    /// **H405:** časy naliehavých zápisov za poslednú hodinu ([`NALIEHAVYCH_ZA_HODINU`])
    naliehave: VecDeque<Instant>,
}

static ZAPIS: Mutex<Zapis> = Mutex::new(Zapis {
    posledny: None,
    disk: None,
    carrier: None,
    carrier_kontrola: None,
    naliehave: VecDeque::new(),
});

/// **H405:** zápis z kroku už je naplánovaný alebo beží – ďalší krok (o zlomok sekundy) nespustí druhé vlákno, kým
/// prvé nevynuluje `zmena` (inak dva zápisy toho istého hneď po sebe).
static ZAPIS_BEZI: AtomicBool = AtomicBool::new(false);

/// **H405:** poradie zápisov – zostavenie textu a zápis na kartu idú spolu. Bez neho by pri súbežnom zápise (krok +
/// pohotovosť alebo reštart) mohol starší text prepísať novší (karta sa zamyká až pri zápise) a riadky novšieho by
/// do ďalšej zmeny chýbali.
static ZAPIS_PORADIE: Mutex<()> = Mutex::new(());

fn s_stavom<R>(f: impl FnOnce(&mut Skrinka) -> R) -> Option<R> {
    if rezim() == Rezim::Vypnuta {
        return None;
    }
    let mut g = STAV.lock().unwrap_or_else(|e| e.into_inner());
    Some(f(g.get_or_insert_with(Skrinka::default)))
}

/// Riadok denníka (volá `hlas`): dôležitý sa prečistí a uloží, počítadlá z neho sa pripočítajú. V iných režimoch nič.
pub fn riadok(r: &str) {
    if rezim() == Rezim::Vypnuta {
        return;
    }
    // H360: podrobné meranie (filmy) a kritické udalosti z denníka – len keď sú hlásenia zapnuté
    crate::hlasenia_von::riadok_dennika(r);
    if !je_dolezity(r) {
        return;
    }
    let (datum, cas) = teraz();
    let pocty = pocitadla_riadku(r);
    let naliehavy = je_naliehavy(r);
    s_stavom(|s| {
        for k in &pocty {
            s.den(&datum).pridaj(k, 1);
        }
        s.pridaj_riadok(format!("{cas} {}", cisti(r)));
        // H405: chyba, pád, poistka … – zapíše sa do minúty, nie až o 10 min
        if naliehavy {
            s.oznac_naliehavu(Instant::now());
        }
    });
}

/// Udalosť od správcu.
pub fn udalost(u: Udalost) {
    let (datum, cas) = teraz();
    // H360: kritická udalosť → hlásenie hneď (len so súhlasom; limity v `hlasenia_von`)
    if rezim() != Rezim::Vypnuta {
        crate::hlasenia_von::udalost_skrinky(&u);
    }
    s_stavom(|s| {
        s.udalost(&u, &datum, &cas);
        // H405: poistka, brzda, pád … – zapíše sa do minúty
        if je_naliehava_udalost(&u) {
            s.oznac_naliehavu(Instant::now());
        }
    });
}

// ---------------------------------------------------------------------------------------------------------------
// H360: prístup pre hlásenia von (súhrn, kritické udalosti, podrobné meranie)
// ---------------------------------------------------------------------------------------------------------------

/// Kópia stavu skrinky (na zostavenie súhrnu) – len keď je skrinka zapnutá.
pub fn snimka() -> Option<Skrinka> {
    if rezim() != Rezim::Aktivna {
        return None;
    }
    s_stavom(|s| s.clone())
}

/// Zaznamená kritickú udalosť dňa (frekvencia súhrnu – denný súhrn po kritickej).
pub fn zaznamenaj_kriticku(datum: &str) {
    if rezim() != Rezim::Aktivna {
        return;
    }
    s_stavom(|s| {
        if s.posledna_kriticka.as_str() < datum {
            s.posledna_kriticka = datum.to_string();
            s.zmena = true;
        }
    });
}

/// Zaznamená zostavený súhrn (čas od 1970) – ďalší sa plánuje od neho aj po reštarte.
pub fn zaznamenaj_suhrn(unix: u64) {
    if rezim() != Rezim::Aktivna {
        return;
    }
    s_stavom(|s| {
        s.posledny_suhrn = unix;
        s.zmena = true;
    });
}

/// Riadok podrobného merania do skrinky.
pub fn pridaj_podrobne(r: String) {
    if rezim() != Rezim::Aktivna {
        return;
    }
    s_stavom(|s| s.pridaj_podrobne(r));
}

/// Doplní dátum prvého štartu, keď je čas zo siete známy (raz za život kľúča).
pub fn prvy_start_ak_chyba(datum: &str) {
    if rezim() != Rezim::Aktivna {
        return;
    }
    s_stavom(|s| {
        if s.prvy_start.is_empty() && je_datum(datum) {
            s.prvy_start = datum.to_string();
            s.zmena = true;
        }
    });
}

/// Rýchlosť linky pevného rozhrania (Mb/s alebo `bez_linky`, `-`).
pub fn linka_mbs() -> String {
    phy_a_linka().1
}

/// Teplota z kroku strážcu.
pub fn teplota(t: Option<f64>, dt_s: f64) {
    let Some(t) = t else { return };
    if rezim() != Rezim::Aktivna {
        return;
    }
    let (datum, _) = teraz();
    s_stavom(|s| s.teplota(t, dt_s, &datum));
}

/// Rozhodnutie o režime po načítaní nastavenia: `pouzivatel` = zapnúť (vo vlastnom vlákne načíta skôr zapísaný
/// súbor a zlúči ho; po páde predošlého štartu zapíše hneď), inak vypnúť a zabudnúť nazbierané.
pub fn zapni(pouzivatel: bool, verzia: &str, model: &str, disk: Option<String>, pad_predosleho: bool) {
    if !pouzivatel {
        REZIM.store(Rezim::Vypnuta as u8, Ordering::Relaxed);
        *STAV.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return;
    }
    REZIM.store(Rezim::Aktivna as u8, Ordering::Relaxed);
    let body = crate::strazca::kriticke_body(Path::new("/sys/class/thermal"));
    let kriticky = if body.is_empty() {
        "ziadny".to_string()
    } else {
        body.iter().map(|(z, t)| format!("{}:{t:.0}", slovo(z))).collect::<Vec<_>>().join(",")
    };
    s_stavom(|s| {
        s.verzia = verzia.to_string();
        s.model = model.to_string();
        s.kriticky_bod = kriticky;
        let (datum, _) = teraz();
        s.den(&datum).pridaj("starty", 1);
        s.zmena = true;
    });
    ZAPIS.lock().unwrap_or_else(|e| e.into_inner()).disk = disk.clone();
    let _ = std::thread::Builder::new().name("cierna-skrinka".into()).spawn(move || {
        let stare = disk.as_deref().and_then(|d| citaj(d).ok().flatten()).map(|t| Skrinka::z_textu(&t));
        s_stavom(|s| {
            if let Some(st) = stare {
                s.zluc_so_starym(st);
            }
            if !je_pseudonym(&s.pseudonym) {
                s.pseudonym = novy_pseudonym();
            }
        });
        if pad_predosleho {
            zapis_hned();
        }
    });
}

/// Krok hlavnej slučky: zapíše, keď smie ([`smie_zapisat`] – H405 aj naliehavo do minúty); raz za minútu pozrie
/// výpadky linky.
pub fn krok(film: bool) {
    if rezim() != Rezim::Aktivna {
        return;
    }
    // H360: súhrn hlásení počas filmu počká
    crate::hlasenia_von::film(film);
    let (od, naliehavych, carrier_teraz) = {
        let mut z = ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
        let carrier_teraz = z.carrier_kontrola.is_none_or(|k| k.elapsed() >= Duration::from_secs(60));
        if carrier_teraz {
            z.carrier_kontrola = Some(Instant::now());
        }
        // H405: naliehavé zápisy staršie ako hodina sa nepočítajú
        while z.naliehave.front().is_some_and(|t| t.elapsed() >= Duration::from_secs(3600)) {
            z.naliehave.pop_front();
        }
        (z.posledny.map(|p| p.elapsed()), z.naliehave.len(), carrier_teraz)
    };
    if carrier_teraz {
        vypadky_linky();
        // H360: dátum prvého štartu, keď je čas zo siete známy
        let unix = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if unix as i64 >= crate::nocny_pokus::NAJSKORSI_CAS_S {
            prvy_start_ak_chyba(&datum_a_cas(unix).0);
        }
    }
    if ZAPIS_BEZI.load(Ordering::SeqCst) {
        return;
    }
    let rozhodnutie = s_stavom(|s| {
        smie_zapisat(&Podklad {
            zmena: s.zmena,
            zmena_teploty: s.zmena_teploty,
            film,
            od_posledneho: od,
            od_naliehavej: s.naliehava_od.map(|t| t.elapsed()),
            naliehavych_za_hodinu: naliehavych,
        })
    })
    .unwrap_or(Zapisat::Nie);
    if rozhodnutie == Zapisat::Nie || ZAPIS_BEZI.swap(true, Ordering::SeqCst) {
        return;
    }
    if rozhodnutie == Zapisat::Naliehavo {
        ZAPIS.lock().unwrap_or_else(|e| e.into_inner()).naliehave.push_back(Instant::now());
        // H405: počítadlo dňa – na diaľku vidno, ako často sa zapisovalo naliehavo
        let (datum, _) = teraz();
        s_stavom(|s| s.den(&datum).pridaj("zapisy_naliehave", 1));
    }
    let spustene = std::thread::Builder::new().name("cierna-skrinka".into()).spawn(|| {
        zapis_hned();
        ZAPIS_BEZI.store(false, Ordering::SeqCst);
    });
    if spustene.is_err() {
        ZAPIS_BEZI.store(false, Ordering::SeqCst);
    }
}

/// **H405 (24. 12.):** človek krabičku „vypol“ (pohotovosť, len obraz, Domov → Vypnúť) – zapíše hneď vo vlastnom
/// vlákne (hlavná slučka nečaká na kartu), ak sa od posledného zápisu niečo zmenilo. Bez ohľadu na 10 min a film
/// (pohotovosť film zastavuje) – po vypnutí človek často vytiahne zdroj (X96, kľúč bcb93f4b, 24. 12.: stratilo sa
/// 6× `FILM_CHYBA`). Zápis vypnutím človeka je zriedkavý – karta sa neopotrebúva.
pub fn zapis_pri_vypnuti() {
    if rezim() != Rezim::Aktivna {
        return;
    }
    let (datum, _) = teraz();
    let treba = s_stavom(|s| {
        let t = s.zmena || s.zmena_teploty;
        if t {
            s.den(&datum).pridaj("zapisy_pri_vypnuti", 1);
        }
        t
    })
    .unwrap_or(false);
    if !treba {
        return;
    }
    if std::thread::Builder::new().name("cierna-skrinka".into()).spawn(zapis_hned).is_err() {
        // bez vlákna (nemalo by nastať) radšej hneď tu – ide o chvíľu pred vytiahnutím zdroja
        zapis_hned();
    }
}

/// Výpadky linky: rozdiel počítadla `carrier_changes` (pád + návrat = 2) pevného rozhrania.
fn vypadky_linky() {
    let Some((meno, n)) = pevne_rozhranie().and_then(|m| {
        let n = std::fs::read_to_string(format!("/sys/class/net/{m}/carrier_changes"))
            .ok()?
            .trim()
            .parse()
            .ok()?;
        Some((m, n))
    }) else {
        return;
    };
    let pred = {
        let mut z = ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
        let p = z.carrier.clone();
        z.carrier = Some((meno.clone(), n));
        p
    };
    if let Some((m, p)) = pred
        && m == meno
        && n > p + 1
    {
        let (datum, _) = teraz();
        s_stavom(|s| {
            s.den(&datum).pridaj("vypadky_linky", (n - p) / 2);
            s.zmena = true;
        });
    }
}

/// Prvé pevné rozhranie s čipom PHY (nie `lo`, nie bezdrôtové).
fn pevne_rozhranie() -> Option<String> {
    let mut mena: Vec<String> = std::fs::read_dir("/sys/class/net")
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|m| m != "lo")
        .collect();
    mena.sort();
    mena.into_iter().find(|m| {
        let d = Path::new("/sys/class/net").join(m);
        !d.join("wireless").exists() && (d.join("phydev").exists() || d.join("device").exists())
    })
}

/// Čip PHY (meno ovládača a `phy_id`) a rýchlosť linky (Mb/s) pevného rozhrania.
fn phy_a_linka() -> (String, String) {
    let Some(m) = pevne_rozhranie() else { return ("-".into(), "-".into()) };
    let d = Path::new("/sys/class/net").join(&m);
    let ovladac = std::fs::read_link(d.join("phydev/driver"))
        .ok()
        .and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "-".into());
    let id =
        std::fs::read_to_string(d.join("phydev/phy_id")).map(|s| s.trim().to_string()).unwrap_or_default();
    let rychlost = match std::fs::read_to_string(d.join("speed")).map(|s| s.trim().to_string()) {
        Ok(s) if !s.starts_with('-') => s,
        _ => "bez_linky".into(),
    };
    (jednoriadkovy(&format!("{ovladac} {id}").replace(' ', "_")), rychlost)
}

/// Zapíše hneď (synchrónne; volá sa aj pred riadeným reštartom a vypnutím – pred zámkami karty).
pub fn zapis_hned() {
    if rezim() != Rezim::Aktivna {
        return;
    }
    let disk = ZAPIS.lock().unwrap_or_else(|e| e.into_inner()).disk.clone();
    let Some(disk) = disk else { return };
    // H405: zápisy idú po poradí (zostavenie textu aj zápis). Vlákno, ktoré už drží kartu, zápis aj tak nedostane
    // (`s3::zamkni_kartu` ho odmietne ako doteraz) – nečaká na poradie, aby nevzniklo vzájomné čakanie.
    let _poradie =
        if drzi_kartu() { None } else { Some(ZAPIS_PORADIE.lock().unwrap_or_else(|e| e.into_inner())) };
    let (phy, linka) = phy_a_linka();
    let (datum, cas) = teraz();
    let Some((text, naliehava_od)) = s_stavom(|s| {
        s.phy = phy;
        s.linka_mbs = linka;
        if !je_pseudonym(&s.pseudonym) {
            s.pseudonym = novy_pseudonym();
        }
        s.zmena = false;
        s.zmena_teploty = false;
        (s.text(&format!("{cas} UTC")), s.naliehava_od.take())
    }) else {
        return;
    };
    ZAPIS.lock().unwrap_or_else(|e| e.into_inner()).posledny = Some(Instant::now());
    if let Err(e) = zapis(&disk, &text) {
        // H444: príznaky zmeny späť (ďalší krok, Vypnúť či reštart skúsi znova) a dôvod do skrinky – ukáže ho prvý
        // úspešný zápis (doteraz len konzola, ktorú pri obraze pre používateľa nik nevidí)
        s_stavom(|s| s.zapis_zlyhal(&datum, &cas, &e.to_string(), naliehava_od));
        // na konzolu a do kmsg – nie cez `hlas` (riadok by sa vrátil do skrinky)
        println!("KLÍČ: čierna skrinka (H357): zápis zlyhal ({e})");
        if let Ok(mut k) = std::fs::OpenOptions::new().write(true).open("/dev/kmsg") {
            let _ = std::io::Write::write_all(
                &mut k,
                format!("<4>KLÍČ: čierna skrinka (H357, H444): zápis zlyhal ({e})\n").as_bytes(),
            );
        }
        // H444: aj do záznamníka pádov (pstore prežije reštart) – po reštarte z ponuky ho ďalší štart prečíta ako
        // „predošlý štart“ a riadok (značka `zlyhal`, bez slov „čierna skrinka“) príde do skrinky
        if let Ok(mut p) = std::fs::OpenOptions::new().write(true).open("/dev/pmsg0") {
            let s = std::fs::read_to_string("/proc/uptime")
                .ok()
                .and_then(|t| t.split_whitespace().next().and_then(|x| x.parse::<f64>().ok()))
                .unwrap_or(0.0) as u64;
            let r = format!(
                "[{}:{:02}:{:02}] SKRINKA_ZAPIS zlyhal chyba={} (H444)\n",
                s / 3600,
                s / 60 % 60,
                s % 60,
                cisti(&jednoriadkovy(&e.to_string()))
            );
            let _ = std::io::Write::write_all(&mut p, r.as_bytes());
        }
        // H360: chyba úložiska – kritické hlásenie (len so súhlasom, limity)
        crate::hlasenia_von::kriticka("chyba_uloziska", &format!("zápis čiernej skrinky zlyhal ({e})"));
    }
}

/// **H405:** drží toto vlákno zámok karty (`s3::zamkni_kartu`)?
#[cfg(target_pointer_width = "64")]
fn drzi_kartu() -> bool {
    crate::s3::vlakno_drzi_kartu()
}

#[cfg(not(target_pointer_width = "64"))]
fn drzi_kartu() -> bool {
    false
}

#[cfg(not(target_pointer_width = "64"))]
fn zapis(_disk: &str, _text: &str) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "len 64-bitové dosky"))
}

#[cfg(not(target_pointer_width = "64"))]
fn citaj(_disk: &str) -> std::io::Result<Option<String>> {
    Ok(None)
}

#[cfg(target_pointer_width = "64")]
fn zapis(disk: &str, text: &str) -> std::io::Result<()> {
    let k = crate::s3::OddielKarty::spustacieho_disku(disk)?;
    if !k.ma_datovy() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "karta nemá 2. oddiel"));
    }
    let o = k.otvor_na_datovom(PRIECINOK)?;
    crate::nastavenia_oddiel::zapis_atomicky(o.priecinok(), SUBOR, text.as_bytes())
}

#[cfg(target_pointer_width = "64")]
fn citaj(disk: &str) -> std::io::Result<Option<String>> {
    let k = crate::s3::OddielKarty::spustacieho_disku(disk)?;
    if !k.ma_datovy() {
        return Ok(None);
    }
    let o = k.otvor_na_datovom_citanie(PRIECINOK)?;
    match std::fs::read(o.priecinok().join(SUBOR)) {
        Ok(b) => Ok(Some(String::from_utf8_lossy(&b[..b.len().min(NAJVIAC_BAJTOV)]).into_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Kruh riadkov ani súbor nepretečú – ani pri tisícoch dlhých riadkov; dní najviac [`DNI`] (H397: 31).
    #[test]
    fn h357_kruh_nepretecie() {
        let mut s = Skrinka { pseudonym: "0123456789abcdef".into(), ..Skrinka::default() };
        for i in 0..5000 {
            s.pridaj_riadok(format!("2026-12-21 10:00:00 CHYBA {i} {}", "x".repeat(NAJDLHSI_RIADOK)));
        }
        assert_eq!(s.riadky.len(), RIADKOV);
        assert!(s.riadky.back().unwrap().contains("CHYBA 4999"));
        // H397: 40 dní (november + 10 dní decembra) – ostane posledných 31, najstarší je 10. 11.
        for d in 1..=30 {
            s.den(&format!("2026-11-{d:02}")).pridaj("starty", 1);
        }
        for d in 1..=10 {
            s.den(&format!("2026-12-{d:02}")).pridaj("starty", 1);
        }
        assert_eq!(s.dni.len(), DNI);
        assert_eq!(s.dni.front().unwrap().datum, "2026-11-10");
        // hodiny späť – existujúci deň, nie nový záznam
        s.den("2026-12-05").pridaj("starty", 1);
        assert_eq!(s.dni.len(), DNI);
        let t = s.text("2026-12-21 10:00:00 UTC");
        assert!(t.len() <= NAJVIAC_BAJTOV, "{}", t.len());
        // obrovská hlavička (patologická verzia) – aj tak ≤ NAJVIAC_BAJTOV
        s.model = "m".repeat(10_000);
        for _ in 0..3 {
            s.riadky.push_back("y".repeat(200_000));
        }
        let t = s.text("x");
        assert!(t.len() <= NAJVIAC_BAJTOV, "{}", t.len());
        // späť z textu – kruh aj dni ostanú v medziach
        let z = Skrinka::z_textu(&t);
        assert!(z.riadky.len() <= RIADKOV && z.dni.len() <= DNI);
        assert_eq!(z.pseudonym, "0123456789abcdef");
    }

    /// Text → späť: počítadlá, teploty a riadky prežijú reštart; zlúčenie toho istého dňa sčíta.
    #[test]
    fn h357_text_a_zlucenie() {
        let mut s = Skrinka {
            pseudonym: "a1b2c3d4e5f60718".into(),
            verzia: "2026-12-22 03:00".into(),
            ..Skrinka::default()
        };
        s.teplota(60.0, 1.0, "2026-12-21");
        s.teplota(85.0, 4.0, "2026-12-21");
        s.teplota(79.0, 100.0, "2026-12-21");
        s.udalost(&Udalost::ZasahPoistky, "2026-12-21", "2026-12-21 20:00:00");
        s.udalost(&Udalost::Aktualizacia("pripravena"), "2026-12-21", "c");
        s.udalost(&Udalost::PadPredosleho("panika jadra po 5 h".into()), "2026-12-21", "2026-12-21 20:01:00");
        let d = &s.dni[0];
        assert_eq!((d.teplota_min, d.teplota_max), (Some(60.0), Some(85.0)));
        assert_eq!(d.nad78_s, 64.0, "4 s + 60 s (krok najviac 60 s)");
        let t = s.text("2026-12-21 20:02:00 UTC");
        assert!(t.contains("den=2026-12-21 teplota_min=60.0 teplota_max=85.0 nad78_s=64"), "{t}");
        assert!(
            t.contains("aktualizacia.pripravena=1")
                && t.contains("zasahy_poistky=1")
                && t.contains("pady_klica=1")
        );
        let mut nove = Skrinka { verzia: "nová".into(), ..Skrinka::default() };
        nove.den("2026-12-21").pridaj("zasahy_poistky", 2);
        nove.teplota(50.0, 1.0, "2026-12-21");
        nove.den("2026-12-22").pridaj("starty", 1);
        nove.pridaj_riadok("r2".into());
        nove.zluc_so_starym(Skrinka::z_textu(&t));
        assert_eq!(nove.pseudonym, "a1b2c3d4e5f60718", "pseudonym ostáva z prvého štartu");
        assert_eq!(nove.verzia, "nová");
        assert_eq!(nove.dni.len(), 2);
        assert_eq!(nove.dni[0].pocty["zasahy_poistky"], 3);
        assert_eq!(nove.dni[0].teplota_min, Some(50.0));
        assert_eq!(nove.riadky.back().unwrap(), "r2");
        assert!(nove.riadky.iter().any(|r| r.contains("PAD_PREDOSLEHO_STARTU panika jadra po 5 h")));
    }

    /// **H400:** čas v pásme poistky (≥ 90 °C) zvlášť – `nad90_s` prežije reštart, zlúčenie ho sčíta; starý súbor bez
    /// `nad90_s` = 0; `nad78_s` ostáva.
    #[test]
    fn h400_nad90_s() {
        let mut s = Skrinka::default();
        s.teplota(89.9, 5.0, "2026-12-24");
        s.teplota(90.0, 3.0, "2026-12-24");
        s.teplota(95.0, 120.0, "2026-12-24");
        s.teplota(80.0, 7.0, "2026-12-24");
        let d = &s.dni[0];
        assert_eq!(d.nad90_s, 63.0, "3 s + 60 s (krok najviac 60 s); 89,9 °C nie");
        assert_eq!(d.nad78_s, 5.0 + 3.0 + 60.0 + 7.0);
        let t = s.text("2026-12-24 20:00:00 UTC");
        assert!(t.contains("teplota_max=95.0 nad78_s=75 nad90_s=63"), "{t}");
        let mut nove = Skrinka::default();
        nove.teplota(91.0, 2.0, "2026-12-24");
        nove.zluc_so_starym(Skrinka::z_textu(&t));
        assert_eq!(nove.dni[0].nad90_s, 65.0);
        // súbor pred H400 (bez `nad90_s`)
        let stary = Den::z_riadku("den=2026-12-23 teplota_min=50.0 teplota_max=85.0 nad78_s=64").unwrap();
        assert_eq!((stary.nad78_s, stary.nad90_s), (64.0, 0.0));
        assert!(stary.pocty.is_empty());
    }

    /// Filter súkromia: URL, IP (v4, v6), MAC, e-mail, cesty, súbory médií, tituly v úvodzovkách a citlivé kľúče
    /// preč; technické údaje (čas, teplota, kodek, verzia) ostanú.
    #[test]
    fn h357_sukromie() {
        let r = cisti(
            "FILM_CHYBA S3: https://s3.example.org/kosik/Film.2160p.mkv?sig=abc titul=Tajny_film „Môj film (2019)“ \
             \"Iný názov\" server=10.0.0.5 z 192.168.1.20:8080 brana=192.168.1.1 fe80::1c2b:3cff:fe4d:5e6f%eth0 \
             2a01:c844:1234::1 mac 00:1a:2b:3c:4d:5e /media/usb/Rodina/Leto.mp4 Leto.MKV ssid=MojaWifi \
             obec=Dolná_Lehota iptv_heslo=tajne jan@example.sk kodek=hevc rozlisenie=3840x2160 t=91.5 \
             čas 12:34:56 verzia=2026-12-21",
        );
        for zakazane in [
            "http",
            "example",
            "Film",
            "Tajny",
            "Môj film",
            "Iný",
            "10.0.0.5",
            "192.168",
            "fe80",
            "2a01",
            "00:1a",
            "/media",
            "Rodina",
            "Leto",
            "MojaWifi",
            "Lehota",
            "tajne",
            "jan@",
        ] {
            assert!(!r.contains(zakazane), "„{zakazane}“ ostalo v: {r}");
        }
        for ostava in
            ["FILM_CHYBA", "kodek=hevc", "rozlisenie=3840x2160", "t=91.5", "12:34:56", "verzia=2026-12-21"]
        {
            assert!(r.contains(ostava), "„{ostava}“ chýba v: {r}");
        }
        assert!(r.chars().count() <= NAJDLHSI_RIADOK);
        // neukončené úvodzovky – zvyšok preč
        assert_eq!(cisti("CHYBA titul „Tajné"), "CHYBA titul …");
        // riadiace znaky (nový riadok) – nikdy viac riadkov v súbore
        assert!(!cisti("CHYBA a\nb\rc").contains(['\n', '\r']));
        // dlhý riadok orezaný
        assert_eq!(cisti(&"CHYBA ".repeat(200)).chars().count(), NAJDLHSI_RIADOK);
    }

    /// **H418 (audit Fable):** mená hostiteľov preč (dve bodky, alebo jedna bodka so známou doménou, aj s portom
    /// a v `k=v`), čísla verzií, kodeky a mená súborov ostanú.
    #[test]
    fn h418_mena_hostitelov() {
        for (w, hostitel) in [
            ("iptv.example.cz", true),
            ("tv.poskytovatel.eu:8080", true),
            ("example.com", true),
            ("EXAMPLE.COM.", true),
            ("abc.def.ghi", true),
            ("xn--bcher-kva.de", true),
            ("server.lan", true),
            ("1.2.3", false),
            ("2026.12.25", false),
            ("avc1.640028", false),
            ("mp4a.40.2", false),
            ("hvc1.2.4.L153.B0", false),
            ("91.5", false),
            ("SKRINKA.TXT", false),
            ("domov.rs", false),
            ("obraz-pouzivatel.img.zip", false),
            ("nastavenia.txt.bak", false),
            ("libc.so.6", false),
            ("H357", false),
            ("napr", false),
            ("-zly.example.com", false),
        ] {
            assert_eq!(je_meno_hostitela(w), hostitel, "{w}");
        }
        let r = cisti(
            "IPTV: chyba siete tv.poskytovatel.eu:8080 (spojenie) zdroj=iptv.example.cz z example.com, \
             kodeky=avc1.640028,mp4a.40.2 verzia=1.2.3 SKRINKA.TXT domov.rs t=91.5",
        );
        for zakazane in ["poskytovatel", "example"] {
            assert!(!r.contains(zakazane), "„{zakazane}“ ostalo v: {r}");
        }
        for ostava in ["kodeky=avc1.640028,mp4a.40.2", "verzia=1.2.3", "SKRINKA.TXT", "domov.rs", "t=91.5"] {
            assert!(r.contains(ostava), "„{ostava}“ chýba v: {r}");
        }
        assert!(r.contains("‹hostiteľ›") && r.contains("zdroj=‹skryté›"), "{r}");
        // DNS: meno v úvodzovkách – filter ho skryje celé
        let e = orchidea_siet::dns::ChybaPrekladu::Neexistuje("tajny-server.example.org".into()).to_string();
        assert!(e.contains("„tajny-server.example.org“"), "{e}");
        assert!(!cisti(&format!("CHYBA preklad: {e}")).contains("tajny"));
    }

    /// **H418:** hodnota citlivého kľúča s medzerami sa skryje celá až po koniec poľa (ďalšie `k=v`, oddeľovač,
    /// čiarka či bodkočiarka); pri kľúčoch s hodnotou vždy jedným slovom (server, ip …) sa ďalšie slová neskrývajú.
    #[test]
    fn h418_viacslovna_hodnota() {
        assert_eq!(
            cisti("FILM_CHYBA titul=Môj tajný film 2019 kodek=hevc"),
            "FILM_CHYBA titul=‹skryté› kodek=hevc"
        );
        assert_eq!(cisti("SIET ssid=Moja Domáca Wifi – linka=1000"), "SIET ssid=‹skryté› – linka=1000");
        assert_eq!(cisti("S3 nazov=Leto pri mori, chyba=404"), "S3 nazov=‹skryté› chyba=404");
        assert_eq!(cisti("S3 nazov=Leto, chyba=404"), "S3 nazov=‹skryté› chyba=404");
        // prázdna hodnota a text za ňou
        assert_eq!(
            cisti("IPTV stanica= Čajka HD rozlisenie=1920x1080"),
            "IPTV stanica=‹skryté› rozlisenie=1920x1080"
        );
        // hodnota do konca riadku
        assert_eq!(cisti("CHYBA obec=Horná Dolná Ves"), "CHYBA obec=‹skryté›");
        assert_eq!(cisti("CHYBA titul=Tajný film #12"), "CHYBA titul=‹skryté› #12");
        // jednoslovné kľúče: ďalšie slová ostanú (len adresy v nich sa skryjú samy)
        assert_eq!(cisti("HTTP server=10.0.0.5 odpovedal 403"), "HTTP server=‹skryté› odpovedal 403");
        assert_eq!(cisti("iptv_heslo=tajne heslo s medzerou kodek=hevc"), "iptv_heslo=‹skryté› kodek=hevc");
    }

    /// Dôležité riadky a počítadlá z nich.
    #[test]
    fn h357_dolezite_a_pocitadla() {
        assert!(je_dolezity("TEPLO_POISTKA teplota=91.0 (H353)"));
        assert!(je_dolezity("TV (A8): Domov skončil n=1 v_okne=1 pauza_s=10 – znova po pauze (H302)"));
        assert!(!je_dolezity("TEPLO_RIADI riadi=max(cip,ddr) cip=60.0"));
        assert!(!je_dolezity("čierna skrinka (H357): zápis zlyhal (chyba)"), "vlastné riadky nie (slučka)");
        // H381: zdroj filmu, ktorého server na prvú požiadavku s Range poslal 200 – áno; bežný (206) nie. H395: aj
        // s dĺžkou a kúskami prvej odpovede (server bez dĺžky – filmy IPTV 23. 12.)
        for r in [
            "TV FILM_ZDROJ prva_odpoved=200 dlzka=ano chunked=nie accept_ranges=bytes range=len_od_nenulovej \
             kontajner=Matroska",
            "TV FILM_ZDROJ prva_odpoved=200 dlzka=nie chunked=ano accept_ranges=- range=nie kontajner=Matroska",
            "TV FILM_ZDROJ prva_odpoved=200 dlzka=nie chunked=nie accept_ranges=- range=- kontajner=?",
        ] {
            assert!(je_dolezity(r), "{r}");
            assert_eq!(cisti(r), r, "riadok bez adries ostane celý");
        }
        assert!(!je_dolezity(
            "TV FILM_ZDROJ prva_odpoved=206 dlzka=ano chunked=nie accept_ranges=bytes range=ano kontajner=MP4"
        ));
        // H408: výber zvuku a variantu filmu (raz za film) – áno, celé; súhrn zvuku na konci filmu ako doteraz nie
        for r in [
            "TV FILM_ZVUK vyber=vydanie ponuknutych=3 vybrate=3 jazyk=cs dovod=jazyk neotvorenych=0 kodek=AAC \
             kanaly=2 vystup=stereo segmenty=ts hra=ano",
            "TV FILM_ZVUK vyber=ziadny ponuknutych=0 vybrate=- jazyk=- dovod=- neotvorenych=0 kodek=- kanaly=- \
             vystup=- segmenty=- hra=nie",
            "TV FILM_VARIANT variantov=4 vybraty=3 rozlisenie=1920x1080 tok_kbs=5500 kodeky=avc1.640028,mp4a.40.2 \
             strop=1920x1080 dovod=v_hraniciach zvuk_skupina=ano (H408)",
        ] {
            assert!(je_dolezity(r), "{r}");
            assert_eq!(cisti(r), r, "riadok bez adries ostane celý");
        }
        // H449/H451: doplnený zoznam zvuku áno, kláves OSD nie
        assert!(je_dolezity("TV FILM_OSD zvuk=4 doplnene=ano (H449)"));
        assert!(!je_dolezity("TV FILM_OSD kluc=dole pred=skryte po=tlacidla:prehratpauza"));
        // H451: prepnutie jazyka zvuku – áno, celé
        for r in [
            "TV FILM_ZVUK_PREPNUTIE z=1/3:cs na=3/3:cs ms=412 vysledok=hotovo kodek=E-AC-3 kanaly=6",
            "TV FILM_ZVUK_PREPNUTIE z=1/3:cs na=2/3:en ms=10023 vysledok=nepodarilo kodek=- kanaly=- \
             dovod=HLS:_zvuk_en_(2/3)_–_dekodér_nejde_(iny_vystup)_–_hrá_doterajší",
        ] {
            assert!(je_dolezity(r), "{r}");
            assert_eq!(cisti(r), r, "riadok bez adries ostane celý");
        }
        // H408b: prečo sa zvukové vydanie neotvorilo
        assert!(je_dolezity(
            "TV HLS: zvukové vydanie 1/4 sa neotvorilo (segmenty fmp4): sieť: server odpovedal 403"
        ));
        assert!(!je_dolezity("TV FILM_ZVUK zariadenie=pcmC0D0p nastavenie=32_bitov ramcov=100 podteceni=0"));
        assert!(!je_dolezity("TV FILM_ZVUK cesta=stereo dovod=edid:lpcm2 volba=automaticky"));
        assert_eq!(
            pocitadla_riadku("TV (A8): Domov skončil n=3 v_okne=2 pauza_s=40 – znova po pauze (H302)"),
            ["pady_domova"]
        );
        assert_eq!(
            pocitadla_riadku("riadený reštart krabičky (H196): opustený prehrávač neodpovedá"),
            ["restart.opusteny"]
        );
        assert_eq!(
            pocitadla_riadku("FILM_CHYBA kodek=HEVC rozlisenie=3840x2160 dekodér neodpovedá"),
            ["chyba_prehravaca.hevc.3840_2160"]
        );
        assert_eq!(pocitadla_riadku("FILM_CHYBA S3: https://x/y"), ["chyba_prehravaca.ine.ine"]);
    }

    /// Zápis len mimo filmu, najviac raz za 10 min; len teploty najviac raz za hodinu; bez zmeny nikdy. (H405: bez
    /// naliehavého riadku sa pravidlo nemení.)
    #[test]
    fn h357_zapis_mimo_filmu() {
        let m = |x: u64| Some(Duration::from_secs(x * 60));
        let smie = |zmena, zmena_teploty, film, od_posledneho| {
            smie_zapisat(&Podklad { zmena, zmena_teploty, film, od_posledneho, ..Podklad::default() })
                != Zapisat::Nie
        };
        assert!(smie(true, false, false, None), "prvý zápis po štarte hneď");
        assert!(!smie(true, true, true, None), "nie počas filmu");
        assert!(!smie(true, false, true, m(120)), "nie počas filmu ani po dlhom čase");
        assert!(!smie(true, false, false, m(9)));
        assert!(smie(true, false, false, m(10)));
        assert!(!smie(false, true, false, m(59)), "len teploty – hodina");
        assert!(smie(false, true, false, m(60)));
        assert!(!smie(false, false, false, m(600)), "bez zmeny nič");
        assert_eq!(
            smie_zapisat(&Podklad { zmena: true, od_posledneho: m(10), ..Podklad::default() }),
            Zapisat::Bezne,
            "bežný zápis sa nepočíta do naliehavých"
        );
    }

    /// **H405 (24. 12.):** naliehavý riadok sa zapíše najneskôr 60 s po predošlom zápise – nie skôr ako 15 s po prvom
    /// naliehavom riadku (dávka), nie častejšie ako raz za minútu, nie počas filmu a najviac 6-krát za hodinu (potom
    /// znova 10 min). Prípad X96 (kľúč bcb93f4b): zápis v 6. s po štarte, `FILM_CHYBA` o chvíľu – zapíše sa v 66. s,
    /// nie až v 10. minúte.
    #[test]
    fn h405_naliehavy_zapis() {
        let s = |x: u64| Some(Duration::from_secs(x));
        let p = |od_posledneho, od_naliehavej, film, naliehavych_za_hodinu| Podklad {
            zmena: true,
            zmena_teploty: false,
            film,
            od_posledneho,
            od_naliehavej,
            naliehavych_za_hodinu,
        };
        // čas: FILM_CHYBA 30 s po zápise (6. s po štarte)
        assert_eq!(smie_zapisat(&p(s(40), s(10), false, 0)), Zapisat::Nie, "zber 15 s ešte trvá");
        assert_eq!(
            smie_zapisat(&p(s(50), s(20), false, 0)),
            Zapisat::Nie,
            "minúta od zápisu ešte neuplynula"
        );
        assert_eq!(smie_zapisat(&p(s(60), s(30), false, 0)), Zapisat::Naliehavo, "66. s po štarte");
        // dlho po zápise: len zber 15 s
        assert_eq!(smie_zapisat(&p(s(300), s(14), false, 0)), Zapisat::Nie);
        assert_eq!(smie_zapisat(&p(s(300), s(15), false, 0)), Zapisat::Naliehavo);
        // film: ani naliehavý riadok (karta počas filmu nie); po filme hneď
        assert_eq!(smie_zapisat(&p(s(300), s(200), true, 0)), Zapisat::Nie, "počas filmu nie");
        assert_eq!(smie_zapisat(&p(None, s(200), true, 0)), Zapisat::Nie, "počas filmu nie ani prvý");
        // minútový strop: tesne po zápise nič, ani pri starom naliehavom riadku
        assert_eq!(smie_zapisat(&p(s(59), s(3000), false, 0)), Zapisat::Nie);
        // hodinový strop: 6 naliehavých za hodinu – ďalej platí 10 min
        assert_eq!(smie_zapisat(&p(s(120), s(60), false, 5)), Zapisat::Naliehavo);
        assert_eq!(smie_zapisat(&p(s(120), s(60), false, NALIEHAVYCH_ZA_HODINU)), Zapisat::Nie);
        assert_eq!(smie_zapisat(&p(s(600), s(60), false, NALIEHAVYCH_ZA_HODINU)), Zapisat::Bezne);
        // bez naliehavého riadku sa nič nemení (10 min)
        assert_eq!(smie_zapisat(&p(s(300), None, false, 0)), Zapisat::Nie);
        // najhorší čas čakania naliehavého riadku (bez filmu, pred stropom) je 60 s: každý čas po zápise ≥ 60 s
        // s riadkom starým ≥ 15 s zapíše (od 10 min už bežne)
        for po_zapise in 60..600 {
            assert_eq!(smie_zapisat(&p(s(po_zapise), s(15), false, 0)), Zapisat::Naliehavo, "{po_zapise}");
        }
    }

    /// **H444 (X96 25. 12.: v skrinke len prvých 6 s, nič z filmu ani z Vypnúť):** zlyhaný zápis vráti príznak zmeny
    /// (krok o 10 min, Vypnúť a reštart skúsia znova – doteraz po chybe nič, kým nepribudla nová zmena), pripočíta
    /// `zapisy_zlyhane`, nechá dôvod bez ciest a adries a opakovanú chybu nezapisuje stále dookola.
    #[test]
    fn h444_zlyhany_zapis_sa_zopakuje() {
        let mut s = Skrinka::default();
        s.pridaj_riadok("1970-01-01 00:00:06 START_OBRAZ suhrn".into());
        let n = Instant::now();
        // zapis_hned: príznaky preč pred zápisom
        s.zmena = false;
        s.naliehava_od = None;
        let chyba = std::io::Error::from_raw_os_error(19).to_string();
        s.zapis_zlyhal("1970-01-01", "1970-01-01 00:01:10", &chyba, Some(n));
        assert!(s.zmena, "zlyhaný zápis musí ostať na zopakovanie");
        assert_eq!(s.naliehava_od, Some(n), "naliehavý riadok ostáva naliehavý");
        let pod = Podklad { zmena: s.zmena, od_posledneho: Some(ZAPIS_NAJSKOR_PO), ..Podklad::default() };
        assert_eq!(smie_zapisat(&pod), Zapisat::Bezne, "krok o 10 min skúsi znova");
        s.zapis_zlyhal("1970-01-01", "1970-01-01 00:11:10", &chyba, None);
        let r: Vec<_> = s.riadky.iter().filter(|r| r.contains("SKRINKA_ZAPIS zlyhal")).collect();
        assert_eq!(r.len(), 1, "tá istá chyba len raz: {r:?}");
        assert!(r[0].contains("os error 19") && r[0].ends_with("(H444)"), "{r:?}");
        assert!(s.text("x").contains("zapisy_zlyhane=2"), "{}", s.text("x"));
        // cesta v texte chyby sa neuloží
        s.zapis_zlyhal(
            "1970-01-01",
            "1970-01-01 00:12:00",
            "otvorenie /run/sklenik/s3/ORCHIDEA zlyhalo",
            None,
        );
        assert!(!s.riadky.iter().any(|r| r.contains("/run/")), "{:?}", s.riadky);
    }

    /// **H405:** ktoré riadky a udalosti sú naliehavé; prvý naliehavý čas ostáva do zápisu.
    #[test]
    fn h405_naliehave_riadky() {
        for r in [
            "TV FILM_CHYBA kodek=hevc rozlisenie=3840x2160 dekodér neodpovedá",
            "TEPLO_POISTKA teplota=91.0 (H353)",
            "TEPLO_BRZDA stop teplota=95.0",
            "TV (A8): Domov skončil n=1 v_okne=1 pauza_s=10 – znova po pauze (H302)",
            "S3 zápis na kartu zlyhal (Input/output error)",
            "panic: kernel BUG",
        ] {
            assert!(je_naliehavy(r), "{r}");
        }
        for r in [
            "START_FAZA faza=domov ms=5200 (H373)",
            "POHOTOVOST zacatok dovod=pouzivatel ako=ponuka tv_ukazoval_krabicku=ano (H382)",
            "SIET_LINKA rychlost=1000",
            "TEPLO_RIADI riadi=max(cip,ddr) cip=60.0",
            "čierna skrinka (H357): zápis zlyhal (chyba)",
        ] {
            assert!(!je_naliehavy(r), "{r}");
        }
        assert!(je_naliehava_udalost(&Udalost::ZasahPoistky));
        assert!(je_naliehava_udalost(&Udalost::PadPredosleho("panika".into())));
        assert!(je_naliehava_udalost(&Udalost::Aktualizacia("zlyhala")));
        assert!(!je_naliehava_udalost(&Udalost::Aktualizacia("nic")));
        let t0 = Instant::now();
        let mut s = Skrinka::default();
        s.oznac_naliehavu(t0);
        s.oznac_naliehavu(t0 + Duration::from_secs(30));
        assert_eq!(
            s.naliehava_od,
            Some(t0),
            "čaká sa od prvého, nie od posledného (inak by sa zápis odkladal)"
        );
        assert!(s.zmena);
    }

    /// **H397:** plný mesiac sa zmestí celý – 31 dní počítadiel, [`RIADKOV`] riadkov najväčšej dĺžky a plné podrobné
    /// meranie; nič neodpadne (žiadny „kruh: … vynechaných“) a všetko sa po reštarte načíta späť.
    #[test]
    fn h397_mesiac_sa_zmesti() {
        let mut s = Skrinka { pseudonym: "0123456789abcdef".into(), ..Skrinka::default() };
        for m in [11, 12] {
            for d in 1..=30 {
                let den = s.den(&format!("2026-{m:02}-{d:02}"));
                for k in
                    ["starty", "restarty", "pady_domova", "zasahy_poistky", "chyby_filmu", "vypadky_linky"]
                {
                    den.pridaj(k, 9);
                }
            }
        }
        assert_eq!(s.dni.len(), DNI);
        for i in 0..2000 {
            s.pridaj_podrobne(format!(
                "hod 2026-12-24 {:02} cip=55.0-71.2 ddr=60.1-74.9 linka=1000 #{i}",
                i % 24
            ));
        }
        for i in 0..RIADKOV {
            let r = format!("2026-12-24 10:00:00 CHYBA {i:04} ");
            let doplnok = NAJDLHSI_RIADOK - r.chars().count();
            s.pridaj_riadok(format!("{r}{}", "x".repeat(doplnok)));
        }
        let t = s.text("2026-12-31 10:00:00 UTC");
        assert!(t.len() <= NAJVIAC_BAJTOV, "{}", t.len());
        assert!(!t.contains("(kruh:"), "mesiac sa nezmestil: {} B", t.len());
        let z = Skrinka::z_textu(&t);
        assert_eq!(z.dni.len(), DNI);
        assert_eq!(z.riadky.len(), RIADKOV);
        assert_eq!(z.podrobne.len(), PODROBNE_RIADKOV);
    }

    /// Dátum z času (UTC) vrátane priestupného roka.
    #[test]
    fn h357_datum() {
        assert_eq!(datum_a_cas(0).1, "1970-01-01 00:00:00");
        assert_eq!(datum_a_cas(1_797_901_323).1, "2026-12-22 01:02:03");
        assert_eq!(datum_a_cas(951_782_400).0, "2000-02-29");
    }

    /// **H360:** prvý štart, posledná kritická, posledný súhrn a podrobné meranie prežijú reštart; zlúčenie drží
    /// najstarší prvý štart a najnovšiu kritickú; súbor ostáva ≤ NAJVIAC_BAJTOV aj s plným podrobným meraním.
    #[test]
    fn h360_skrinka_podrobne() {
        let mut s = Skrinka {
            pseudonym: "0123456789abcdef".into(),
            prvy_start: "2026-12-24".into(),
            posledna_kriticka: "2026-12-25".into(),
            posledny_suhrn: 1_798_100_000,
            ..Skrinka::default()
        };
        s.teplota(60.0, 30.0, "2026-12-24");
        s.teplota(61.0, 30.0, "2026-12-24");
        for i in 0..2000 {
            s.pridaj_podrobne(format!(
                "hod 2026-12-24 {:02} cip=55.0-71.2 ddr=60.1-74.9 linka=1000 #{i}",
                i % 24
            ));
        }
        assert_eq!(s.podrobne.len(), PODROBNE_RIADKOV);
        for i in 0..RIADKOV {
            s.pridaj_riadok(format!("2026-12-24 10:00:00 CHYBA {i} {}", "x".repeat(200)));
        }
        let t = s.text("2026-12-26 10:00:00 UTC");
        assert!(t.len() <= NAJVIAC_BAJTOV, "{}", t.len());
        assert!(
            t.contains("prvy_start=2026-12-24\nposledna_kriticka=2026-12-25\nposledny_suhrn=1798100000\n")
        );
        assert!(t.contains("beh_min=1"), "{t}");
        let z = Skrinka::z_textu(&t);
        assert_eq!(
            (z.prvy_start.as_str(), z.posledna_kriticka.as_str(), z.posledny_suhrn),
            ("2026-12-24", "2026-12-25", 1_798_100_000)
        );
        assert_eq!(z.podrobne.len(), PODROBNE_RIADKOV);
        assert!(z.podrobne.back().unwrap().ends_with("#1999"));
        assert_eq!(z.riadky.len(), RIADKOV);
        assert_eq!(z.dni[0].beh_s, 60.0);
        // zlúčenie: nový štart bez dátumov prevezme staré; novšia kritická vyhrá
        let mut n = Skrinka { posledna_kriticka: "2026-12-26".into(), ..Skrinka::default() };
        n.pridaj_podrobne("film 2026-12-26 10:00 kodek=hevc vysledok=ok".into());
        n.zluc_so_starym(z);
        assert_eq!((n.prvy_start.as_str(), n.posledna_kriticka.as_str()), ("2026-12-24", "2026-12-26"));
        assert_eq!(n.posledny_suhrn, 1_798_100_000);
        assert_eq!(n.podrobne.len(), PODROBNE_RIADKOV);
        assert!(n.podrobne.back().unwrap().starts_with("film 2026-12-26"));
        // zlý dátum sa neprevezme
        assert!(Skrinka::z_textu("prvy_start=24.12.2026\n").prvy_start.is_empty());
    }

    /// Pseudonym – 16 šestnástkových číslic, nový je náhodný (dva sa nerovnajú).
    #[test]
    fn h357_pseudonym() {
        assert!(je_pseudonym("0123456789abcdef") && !je_pseudonym("0123456789ABCDEF") && !je_pseudonym("12"));
        let (a, b) = (novy_pseudonym(), novy_pseudonym());
        assert!(je_pseudonym(&a) && je_pseudonym(&b) && a != b);
    }

    /// **H431 K0 (B):** riadky sondy sťahovania idú do kruhu a filter súkromia ich nemení (len mená polí a čísla).
    #[test]
    fn h431_k0_riadky_sondy_cez_filter() {
        for r in [
            "S3_K0 zapnuta",
            "S3_K0 krok=ja polia={id:t,display_name:t,role:t,can_download:b}",
            "S3_K0 krok=detail verzii=4 skusim=3 polia_stiahnutia=download_allowed casti=2",
            "S3_K0 krok=detail cast=1/2 polia_verzie={id:t,label:t,size:n,container:t,video_codec:t,",
            "S3_K0 krok=plan verzia=0 metoda=direct stiahnutie=ano parametre=dl,exp,sig platnost_s=600 \
             polia={method:t,url:t,download_url:t,expires_at:t}",
            "S3_K0 krok=hlavicka verzia=0 sposob=head stav=200 rozsahy=bytes dlzka=40000000000 \
             velkost_verzie=40000000000 zhoda=ano etag=ano zmenene=ano typ=video/x-matroska",
            "S3_K0 koniec krokov=6 chyb=1",
        ] {
            assert!(je_dolezity(r), "{r}");
            assert_eq!(cisti(r), r);
        }
    }
}
