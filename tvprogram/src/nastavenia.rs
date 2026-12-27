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
        ])
        .zapis()
    }
}
