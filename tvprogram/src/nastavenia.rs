//! **Nastavenia TV programu** – čo sa dá zapínať a vypínať, s predvolenými hodnotami podľa Večernice
//! (`05-rozhranie/src/stav.ts`, trvalé voľby diváka) a doplnkami ORCHIDEE (odhad reklám, videné, krajina výroby,
//! označovanie). Ukladajú sa ako text (JSON `"format": "nastavenia-tv-programu"`, verzia 1) – súbor zapíše
//! hostiteľ (krabička aj Windows). Čítanie je zhovievavé: poškodená, neznáma alebo staršia hodnota sa preskočí
//! a platí predvolená; súbor vyššej verzie sa odmietne. Zoznam s opisom je v `docs/tvprogram-vecernica.md`.

use orchidea_media::json::{self, Json};

use crate::jedalnicek::Chod;
use crate::json::{ChybaSuboru, j_cislo, j_texty};
use crate::ovladac::Zobrazenie;
use crate::vecer::Povaha;

/// Formát súboru nastavení.
pub const FORMAT_NASTAVENI: &str = "nastavenia-tv-programu";
/// Najvyššia verzia, ktorú poznáme.
pub const VERZIA_NASTAVENI: u64 = 1;

/// Farebná téma (päť čísel v priestore OKLCH vo Večernici).
pub const TEMY_FARIEB: [&str; 7] = ["vecernica", "ziara", "sumrak", "les", "more", "levandula", "grafit"];
/// Skupiny staníc, ktoré sa vytvoria samy.
pub const SKUPINY: [&str; 9] =
    ["vsetky", "oblubene", "sk", "cz", "film", "sport", "dokument", "deti", "zahranicne"];

/// Úprava jednej stanice.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UpravaStanice {
    pub id: String,
    /// stanica sa nezobrazuje
    pub vypnuta: Option<bool>,
    /// vlastný názov
    pub nazov: Option<String>,
    /// posun programu v hodinách (zdroj má zlé pásmo)
    pub posun_h: i64,
    /// vlastné poradie
    pub miesto: Option<u32>,
}

/// Nastavenia TV programu.
#[derive(Debug, Clone, PartialEq)]
pub struct NastaveniaTvProgramu {
    /// zobrazenie po otvorení (1 Teraz … 6 Jedálniček)
    pub zobrazenie: Zobrazenie,
    /// ukazovať len relácie, ktoré vyhovujú požiadavke
    pub len_zhody: bool,
    /// skupina staníc
    pub skupina: String,
    /// podrobný zoznam (opis, ľudia) alebo stručný
    pub podrobne: bool,
    /// sila časovej šošovky 0–1 (0 = rovnomerná mriežka)
    pub sila_sosovky: f64,
    /// farebná téma
    pub tema_farieb: String,
    /// svetlo: auto, den, noc
    pub svetlo: String,
    /// obľúbené stanice (identifikátory)
    pub oblubene: Vec<String>,
    /// ukazovať, čo je v zoznamoch služby sledovania (vypnuté = na zoznamy sa nikdy nepýtame)
    pub zoznamy_sledovania: bool,
    /// večer od – do (minúty od polnoci) a povaha večera
    pub vecer_od: i64,
    pub vecer_do: i64,
    pub povaha: Povaha,
    /// uchovať program a mesiac dozadu v zariadení
    pub archiv: bool,
    /// zobrazenie Témy: obdobie (den, tyzden, archiv), forma ('' / film / serial), produkcia ('' / SK / CZ / CS),
    /// hranica československej tvorby, téma, podtéma, zoradenie (cas, hodnotenie)
    pub temy_obdobie: String,
    pub temy_forma: String,
    pub temy_produkcia: String,
    pub temy_cs_do: i32,
    pub temy_tema: String,
    pub temy_podtema: String,
    pub temy_zoradenie: String,
    /// jedálniček: rozsah (vecer, den, tyzden), chody dňa a chody týždňa
    pub jedalnicek_rozsah: String,
    pub jedalnicek_den: Vec<Chod>,
    pub jedalnicek_tyzden: Vec<Chod>,
    /// úpravy staníc
    pub upravy: Vec<UpravaStanice>,
    // ---- doplnky ORCHIDEE
    /// ukazovať odhad reklám pri filmoch
    pub odhad_reklam: bool,
    /// videné relácie stlmiť (nie skryť)
    pub stlmit_videne: bool,
    /// ukazovať krajinu výroby a rok
    pub krajina_vyroby: bool,
    /// v programe ukazovať značku označených relácií (Návrh k stiahnutiu)
    pub znacka_oznacenych: bool,
    // ---- H473: ďalšie voľby Večernice (`03-data/zobrazenie/nastavenia.json`)
    /// čo má v programe vyniknúť: filmy, spravy, sport, vsetko
    pub vyniknut: String,
    /// nad programom večerné plagáty
    pub plagaty: bool,
    /// kresby pri filmoch, v jedálničku a pri oznamoch
    pub kresby: bool,
    /// veľkosť písma: bezne, vacsie (× 1,14), velke (× 1,3)
    pub pismo: String,
    /// farby podľa druhu relácie
    pub farby_druhov: bool,
    /// Prehľad: koľko hodín naraz (0 = podľa šírky okna, 2, 4, 6)
    pub hodin: u32,
}

/// Voľby, ktoré sa dajú meniť v Nastaveniach TV programu (poradie riadkov): identifikátor, názov.
pub const VOLBY_TV: [(&str, &str); 16] = [
    ("zobrazenie", "Zobrazenie po otvorení"),
    ("svetlo", "Režim"),
    ("tema", "Farebná téma"),
    ("farby", "Farby podľa druhu relácie"),
    ("vyniknut", "Čo má v programe vyniknúť"),
    ("pismo", "Veľkosť písma"),
    ("hodin", "Prehľad – koľko hodín naraz"),
    ("podrobne", "Stĺpce – podrobne"),
    ("lenZhody", "Len zhody"),
    ("plagaty", "Večerné plagáty"),
    ("kresby", "Kresby"),
    ("povaha", "Povaha večera"),
    ("archiv", "Uchovať program v zariadení"),
    ("odhadReklam", "Odhad reklám pri filmoch"),
    ("stlmitVidene", "Stlmiť videné"),
    ("znackaOznacenych", "Značka označených relácií"),
];

const MOZNOSTI_VYNIKNUT: [(&str, &str); 4] = [
    ("filmy", "Filmy a seriály"),
    ("spravy", "Správy a dianie"),
    ("sport", "Šport"),
    ("vsetko", "Všetko rovnako"),
];
const MOZNOSTI_SVETLO: [(&str, &str); 3] = [("auto", "Podľa zariadenia"), ("den", "Deň"), ("noc", "Noc")];
const MOZNOSTI_PISMO: [(&str, &str); 3] = [("bezne", "Bežné"), ("vacsie", "Väčšie"), ("velke", "Veľké")];
const NAZVY_TEM: [&str; 7] = ["Večernica", "Žiara", "Súmrak", "Les", "More", "Levanduľa", "Grafit"];

fn nazov_z<'a>(m: &[(&'a str, &'a str)], h: &str) -> &'a str {
    m.iter().find(|x| x.0 == h).map_or("", |x| x.1)
}

fn dalsia(m: &[&str], h: &str) -> String {
    let i = m.iter().position(|x| *x == h).map_or(0, |i| (i + 1) % m.len());
    m[i].to_string()
}

fn ano_nie(b: bool) -> String {
    if b { "zapnuté".into() } else { "vypnuté".into() }
}

impl Default for NastaveniaTvProgramu {
    fn default() -> Self {
        NastaveniaTvProgramu {
            zobrazenie: Zobrazenie::Prehlad,
            len_zhody: false,
            skupina: "vsetky".into(),
            podrobne: true,
            sila_sosovky: 0.78,
            tema_farieb: "vecernica".into(),
            svetlo: "auto".into(),
            oblubene: Vec::new(),
            zoznamy_sledovania: false,
            vecer_od: 1170,
            vecer_do: 1410,
            povaha: Povaha::Najlepsi,
            archiv: true,
            temy_obdobie: "den".into(),
            temy_forma: String::new(),
            temy_produkcia: String::new(),
            temy_cs_do: 1992,
            temy_tema: String::new(),
            temy_podtema: String::new(),
            temy_zoradenie: "cas".into(),
            jedalnicek_rozsah: "den".into(),
            jedalnicek_den: crate::jedalnicek::CHODY.iter().map(|c| c.chod).collect(),
            jedalnicek_tyzden: vec![Chod::Vecera, Chod::Hlavny, Chod::Dezert],
            upravy: Vec::new(),
            odhad_reklam: true,
            stlmit_videne: true,
            krajina_vyroby: true,
            znacka_oznacenych: true,
            vyniknut: "filmy".into(),
            plagaty: true,
            kresby: true,
            pismo: "bezne".into(),
            farby_druhov: true,
            hodin: 0,
        }
    }
}

fn jedna_z(j: &Json, k: &str, moznosti: &[&str]) -> Option<String> {
    j.kluc(k).and_then(|x| match x {
        Json::Text(t) if moznosti.contains(&t.as_str()) => Some(t.clone()),
        _ => None,
    })
}

fn ano(j: &Json, k: &str) -> Option<bool> {
    match j.kluc(k) {
        Some(Json::Bool(b)) => Some(*b),
        _ => None,
    }
}

fn cislo(j: &Json, k: &str) -> Option<f64> {
    match j.kluc(k) {
        Some(c @ Json::Cislo(_)) => c.desatinne(),
        _ => None,
    }
}

fn chody(j: &Json, k: &str) -> Option<Vec<Chod>> {
    match j.kluc(k) {
        Some(Json::Pole(p)) => Some(p.iter().filter_map(|x| x.text().and_then(|t| Chod::z_id(&t))).collect()),
        _ => None,
    }
}

impl NastaveniaTvProgramu {
    /// Prečíta nastavenia; čo chýba alebo je zlé, ostane predvolené.
    pub fn citaj(text: &str) -> Result<NastaveniaTvProgramu, ChybaSuboru> {
        let j = json::rozober(text.as_bytes()).map_err(|e| ChybaSuboru::Json(e.to_string()))?;
        if j.kluc("format").and_then(Json::text).as_deref() != Some(FORMAT_NASTAVENI) {
            return Err(ChybaSuboru::InyFormat);
        }
        let verzia = j.kluc("verzia").and_then(Json::cele).ok_or(ChybaSuboru::InyFormat)?;
        if verzia > VERZIA_NASTAVENI {
            return Err(ChybaSuboru::NovsiaVerzia { verzia, poznane: VERZIA_NASTAVENI });
        }
        let mut n = NastaveniaTvProgramu::default();
        if let Some(z) = cislo(&j, "zobrazenie").and_then(|c| Zobrazenie::z_cisla(c as u8)) {
            n.zobrazenie = z;
        }
        let b = |k: &str, v: &mut bool| {
            if let Some(x) = ano(&j, k) {
                *v = x;
            }
        };
        b("lenZhody", &mut n.len_zhody);
        b("podrobne", &mut n.podrobne);
        b("zoznamySledovania", &mut n.zoznamy_sledovania);
        b("archiv", &mut n.archiv);
        b("odhadReklam", &mut n.odhad_reklam);
        b("stlmitVidene", &mut n.stlmit_videne);
        b("krajinaVyroby", &mut n.krajina_vyroby);
        b("znackaOznacenych", &mut n.znacka_oznacenych);
        b("plagaty", &mut n.plagaty);
        b("kresby", &mut n.kresby);
        b("farbyDruhov", &mut n.farby_druhov);
        let t = |k: &str, moznosti: &[&str], v: &mut String| {
            if let Some(x) = jedna_z(&j, k, moznosti) {
                *v = x;
            }
        };
        t("skupina", &SKUPINY, &mut n.skupina);
        t("temaFarieb", &TEMY_FARIEB, &mut n.tema_farieb);
        t("svetlo", &["auto", "den", "noc"], &mut n.svetlo);
        t("temyObdobie", &["den", "tyzden", "archiv"], &mut n.temy_obdobie);
        t("temyForma", &["", "film", "serial"], &mut n.temy_forma);
        t("temyProdukcia", &["", "SK", "CZ", "CS"], &mut n.temy_produkcia);
        let temy: Vec<&str> = std::iter::once("").chain(crate::temy::TEMY.iter().map(|x| x.1)).collect();
        t("temyTema", &temy, &mut n.temy_tema);
        t("temyPodtema", &["", "priroda", "historicky", "cestopis", "veda"], &mut n.temy_podtema);
        t("temyZoradenie", &["cas", "hodnotenie"], &mut n.temy_zoradenie);
        t("jedalnicekRozsah", &["vecer", "den", "tyzden"], &mut n.jedalnicek_rozsah);
        t("vyniknut", &["filmy", "spravy", "sport", "vsetko"], &mut n.vyniknut);
        t("pismo", &["bezne", "vacsie", "velke"], &mut n.pismo);
        if let Some(h) = cislo(&j, "hodin").filter(|h| [0.0, 2.0, 4.0, 6.0].contains(h)) {
            n.hodin = h as u32;
        }
        if let Some(s) = cislo(&j, "silaSosovky").filter(|s| (0.0..=1.0).contains(s)) {
            n.sila_sosovky = s;
        }
        if let (Some(od), Some(do_)) = (cislo(&j, "vecerOd"), cislo(&j, "vecerDo"))
            && (0.0..=1440.0).contains(&od)
            && od < do_
            && do_ <= 1740.0
        {
            (n.vecer_od, n.vecer_do) = (od as i64, do_ as i64);
        }
        if let Some(p) = j.kluc("povaha").and_then(Json::text).and_then(|p| Povaha::z_id(&p)) {
            n.povaha = p;
        }
        if let Some(r) = cislo(&j, "temyCsDo").filter(|r| (1918.0..=1992.0).contains(r)) {
            n.temy_cs_do = r as i32;
        }
        if let Some(Json::Pole(p)) = j.kluc("oblubene") {
            n.oblubene = p.iter().filter_map(Json::text).collect();
        }
        if let Some(c) = chody(&j, "jedalnicekDen") {
            n.jedalnicek_den = c;
        }
        if let Some(c) = chody(&j, "jedalnicekTyzden") {
            n.jedalnicek_tyzden = c;
        }
        if let Some(Json::Pole(p)) = j.kluc("upravy") {
            n.upravy = p
                .iter()
                .filter_map(|u| {
                    Some(UpravaStanice {
                        id: u.kluc("id")?.text()?,
                        vypnuta: ano(u, "vypnuta"),
                        nazov: u.kluc("nazov").and_then(Json::neprazdny_text),
                        posun_h: cislo(u, "posun").filter(|p| p.abs() <= 24.0).map_or(0, |p| p as i64),
                        miesto: cislo(u, "miesto").filter(|m| *m >= 0.0).map(|m| m as u32),
                    })
                })
                .collect();
        }
        Ok(n)
    }

    /// Zápis nastavení (JSON).
    pub fn zapis(&self) -> String {
        let s = |t: &str| Json::from(t);
        let chody = |c: &[Chod]| j_texty(&c.iter().map(|x| x.id()).collect::<Vec<_>>());
        let upravy = self
            .upravy
            .iter()
            .map(|u| {
                let mut o = vec![("id".to_string(), s(&u.id))];
                if let Some(v) = u.vypnuta {
                    o.push(("vypnuta".into(), Json::Bool(v)));
                }
                if let Some(n) = &u.nazov {
                    o.push(("nazov".into(), s(n)));
                }
                if u.posun_h != 0 {
                    o.push(("posun".into(), Json::from(u.posun_h)));
                }
                if let Some(m) = u.miesto {
                    o.push(("miesto".into(), Json::from(u64::from(m))));
                }
                Json::Objekt(o)
            })
            .collect();
        Json::Objekt(vec![
            ("format".into(), s(FORMAT_NASTAVENI)),
            ("verzia".into(), Json::from(VERZIA_NASTAVENI)),
            ("zobrazenie".into(), Json::from(u64::from(self.zobrazenie.cislo()))),
            ("lenZhody".into(), Json::Bool(self.len_zhody)),
            ("skupina".into(), s(&self.skupina)),
            ("podrobne".into(), Json::Bool(self.podrobne)),
            ("silaSosovky".into(), j_cislo(self.sila_sosovky)),
            ("temaFarieb".into(), s(&self.tema_farieb)),
            ("svetlo".into(), s(&self.svetlo)),
            ("oblubene".into(), j_texty(&self.oblubene)),
            ("zoznamySledovania".into(), Json::Bool(self.zoznamy_sledovania)),
            ("vecerOd".into(), Json::from(self.vecer_od)),
            ("vecerDo".into(), Json::from(self.vecer_do)),
            ("povaha".into(), s(self.povaha.id())),
            ("archiv".into(), Json::Bool(self.archiv)),
            ("temyObdobie".into(), s(&self.temy_obdobie)),
            ("temyForma".into(), s(&self.temy_forma)),
            ("temyProdukcia".into(), s(&self.temy_produkcia)),
            ("temyCsDo".into(), Json::from(i64::from(self.temy_cs_do))),
            ("temyTema".into(), s(&self.temy_tema)),
            ("temyPodtema".into(), s(&self.temy_podtema)),
            ("temyZoradenie".into(), s(&self.temy_zoradenie)),
            ("jedalnicekRozsah".into(), s(&self.jedalnicek_rozsah)),
            ("jedalnicekDen".into(), chody(&self.jedalnicek_den)),
            ("jedalnicekTyzden".into(), chody(&self.jedalnicek_tyzden)),
            ("upravy".into(), Json::Pole(upravy)),
            ("odhadReklam".into(), Json::Bool(self.odhad_reklam)),
            ("stlmitVidene".into(), Json::Bool(self.stlmit_videne)),
            ("krajinaVyroby".into(), Json::Bool(self.krajina_vyroby)),
            ("znackaOznacenych".into(), Json::Bool(self.znacka_oznacenych)),
            ("vyniknut".into(), s(&self.vyniknut)),
            ("plagaty".into(), Json::Bool(self.plagaty)),
            ("kresby".into(), Json::Bool(self.kresby)),
            ("pismo".into(), s(&self.pismo)),
            ("farbyDruhov".into(), Json::Bool(self.farby_druhov)),
            ("hodin".into(), Json::from(u64::from(self.hodin))),
        ])
        .zapis()
    }
}

impl NastaveniaTvProgramu {
    /// **H473:** predvolené hodnoty z `nastavenia.json` Večernice (`"format": "nastavenia"`, verzia 1): každá voľba
    /// s `id` a `predvolene` prepíše predvolenú hodnotu ORCHIDEE; neznáma voľba alebo hodnota mimo možností či
    /// rozsahu sa preskočí. Merná jednotka rozsahu je v kľúči `mera` (od 27. 12. 2026), staršie súbory ju majú
    /// v kľúči `jednotka` – berú sa oba (len opis, hodnota sa overuje rozsahom `od` – `do`).
    pub fn z_vecernice(text: &str) -> Result<NastaveniaTvProgramu, ChybaSuboru> {
        let j = crate::json::otvor(text, "nastavenia", 1)?;
        let mut n = NastaveniaTvProgramu::default();
        for v in j.kluc("nastavenia").map(Json::prvky).unwrap_or_default() {
            let Some(id) = v.kluc("id").and_then(Json::text) else { continue };
            let Some(p) = v.kluc("predvolene") else { continue };
            // možnosti (ak sú) a rozsah (ak je) obmedzujú hodnotu
            if let Some(Json::Pole(m)) = v.kluc("moznosti")
                && !matches!(p, Json::Pole(_))
                && !m.iter().any(|x| x.kluc("hodnota") == Some(p))
            {
                continue;
            }
            if let (Some(r), Some(c)) = (v.kluc("rozsah"), p.desatinne()) {
                let od = r.kluc("od").and_then(Json::desatinne).unwrap_or(f64::MIN);
                let do_ = r.kluc("do").and_then(Json::desatinne).unwrap_or(f64::MAX);
                if !(od..=do_).contains(&c) {
                    continue;
                }
            }
            let t = || p.text().unwrap_or_default();
            let b = || matches!(p, Json::Bool(true));
            let c = || p.desatinne().unwrap_or(0.0);
            match id.as_str() {
                "vyniknut" => n.vyniknut = t(),
                "plagaty" => n.plagaty = b(),
                "kresby" => n.kresby = b(),
                "pismo" => n.pismo = t(),
                "farby" => n.farby_druhov = t() != "nie",
                "tema" if TEMY_FARIEB.contains(&t().as_str()) => n.tema_farieb = t(),
                "svetlo" => n.svetlo = t(),
                "zoznamyHistry" => n.zoznamy_sledovania = b(),
                "archiv" => n.archiv = b(),
                "zobrazenie" => {
                    let z = Zobrazenie::VSETKY.into_iter().find(|z| z.id() == t());
                    n.zobrazenie = z.unwrap_or(n.zobrazenie);
                }
                "skupina" if SKUPINY.contains(&t().as_str()) => n.skupina = t(),
                "lenZhody" => n.len_zhody = b(),
                "hodin" => n.hodin = c() as u32,
                "sila" => n.sila_sosovky = c(),
                "podrobne" => n.podrobne = b(),
                "temy.obdobie" => n.temy_obdobie = t(),
                "temy.forma" => n.temy_forma = t(),
                "temy.produkcia" => n.temy_produkcia = t(),
                "temy.csDo" => n.temy_cs_do = c() as i32,
                "temy.zoradenie" => n.temy_zoradenie = t(),
                "jedalnicek.rozsah" => n.jedalnicek_rozsah = t(),
                "jedalnicek.den" => n.jedalnicek_den = chody_z(p),
                "jedalnicek.tyzden" => n.jedalnicek_tyzden = chody_z(p),
                "vecerOd" => n.vecer_od = c() as i64,
                "vecerDo" => n.vecer_do = c() as i64,
                "povaha" => {
                    if let Some(x) = Povaha::z_id(&t()) {
                        n.povaha = x;
                    }
                }
                _ => {}
            }
        }
        Ok(n)
    }

    /// Hodnota voľby na obrazovku (riadok Nastavení TV programu – [`VOLBY_TV`]).
    pub fn hodnota(&self, id: &str) -> String {
        match id {
            "zobrazenie" => self.zobrazenie.nazov().into(),
            "svetlo" => nazov_z(&MOZNOSTI_SVETLO, &self.svetlo).into(),
            "tema" => TEMY_FARIEB
                .iter()
                .position(|t| *t == self.tema_farieb)
                .map_or(self.tema_farieb.clone(), |i| NAZVY_TEM[i].into()),
            "farby" => ano_nie(self.farby_druhov),
            "vyniknut" => nazov_z(&MOZNOSTI_VYNIKNUT, &self.vyniknut).into(),
            "pismo" => nazov_z(&MOZNOSTI_PISMO, &self.pismo).into(),
            "hodin" if self.hodin == 0 => "podľa šírky okna".into(),
            "hodin" => format!("{} hodiny", self.hodin),
            "podrobne" => ano_nie(self.podrobne),
            "lenZhody" => ano_nie(self.len_zhody),
            "plagaty" => ano_nie(self.plagaty),
            "kresby" => ano_nie(self.kresby),
            "povaha" => match self.povaha {
                Povaha::Najlepsi => "Najlepšie hodnotené".into(),
                Povaha::Pokojny => "Málo prepínania".into(),
                Povaha::Pestry => "Pestrý mix".into(),
            },
            "archiv" => ano_nie(self.archiv),
            "odhadReklam" => ano_nie(self.odhad_reklam),
            "stlmitVidene" => ano_nie(self.stlmit_videne),
            "znackaOznacenych" => ano_nie(self.znacka_oznacenych),
            _ => String::new(),
        }
    }

    /// Ďalšia hodnota voľby (OK v Nastaveniach TV programu – dookola cez možnosti).
    pub fn prepni(&mut self, id: &str) {
        let b = |v: &mut bool| *v = !*v;
        match id {
            "zobrazenie" => {
                self.zobrazenie =
                    Zobrazenie::z_cisla(self.zobrazenie.cislo() % 6 + 1).unwrap_or(self.zobrazenie)
            }
            "svetlo" => self.svetlo = dalsia(&["auto", "den", "noc"], &self.svetlo),
            "tema" => self.tema_farieb = dalsia(&TEMY_FARIEB, &self.tema_farieb),
            "farby" => b(&mut self.farby_druhov),
            "vyniknut" => self.vyniknut = dalsia(&["filmy", "spravy", "sport", "vsetko"], &self.vyniknut),
            "pismo" => self.pismo = dalsia(&["bezne", "vacsie", "velke"], &self.pismo),
            "hodin" => {
                self.hodin = match self.hodin {
                    0 => 2,
                    2 => 4,
                    4 => 6,
                    _ => 0,
                }
            }
            "podrobne" => b(&mut self.podrobne),
            "lenZhody" => b(&mut self.len_zhody),
            "plagaty" => b(&mut self.plagaty),
            "kresby" => b(&mut self.kresby),
            "povaha" => {
                self.povaha = match self.povaha {
                    Povaha::Najlepsi => Povaha::Pokojny,
                    Povaha::Pokojny => Povaha::Pestry,
                    Povaha::Pestry => Povaha::Najlepsi,
                }
            }
            "archiv" => b(&mut self.archiv),
            "odhadReklam" => b(&mut self.odhad_reklam),
            "stlmitVidene" => b(&mut self.stlmit_videne),
            "znackaOznacenych" => b(&mut self.znacka_oznacenych),
            _ => {}
        }
    }

    /// Noc? (`svetlo` auto = podľa hodín: 20:00 – 6:00 noc; `minuta_dna` miestneho času)
    pub fn noc(&self, minuta_dna: i64) -> bool {
        match self.svetlo.as_str() {
            "den" => false,
            "noc" => true,
            _ => !(360..1200).contains(&minuta_dna.rem_euclid(1440)),
        }
    }

    /// Zväčšenie celej obrazovky podľa veľkosti písma (1; 1,14; 1,3).
    pub fn zvacsenie(&self) -> f32 {
        match self.pismo.as_str() {
            "vacsie" => 1.14,
            "velke" => 1.3,
            _ => 1.0,
        }
    }
}

fn chody_z(p: &Json) -> Vec<Chod> {
    match p {
        Json::Pole(v) => v.iter().filter_map(|x| x.text().and_then(|t| Chod::z_id(&t))).collect(),
        _ => Vec::new(),
    }
}
