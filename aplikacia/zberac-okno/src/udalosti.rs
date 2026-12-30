//! Z riadkov denníkov stav: čo o každej krabičke, o serveri a o zberači na tomto počítači vieme, a záznamy pre Denník.
//! Riadky prichádzajú postupne, starší sa nečíta znova.
//!
//! Rozbor riadkov samotných je v spoločnej knižnici (`sklenik_merania::{prehlad, beh, chyby, karta}`); tu je len to, čo
//! potrebuje nové okno navyše: posledný kontakt, posledná teplota, vypnutie, pokusy o aktualizáciu a preklad do viet.

use crate::slova::{Miestny, cislo, hodiny, kedy_kratko, o_kedy, trvanie, z_casu};
use sklenik_merania::beh::{self, Meranie, Prehravanie, StavKrabicky, Udalost, Zdroj};
use sklenik_merania::farby::STROP_C;
use sklenik_merania::prehlad::{self, StavAktualizacie};
use sklenik_merania::zoznam::Zariadenie;
use sklenik_merania::{chyby, karta, zoznam};
use std::collections::{BTreeMap, HashMap};

/// Pod strop sa krabička „vrátila“ až s rezervou, aby denník nehlásil každé kolísanie.
const REZERVA_C: f64 = 2.0;
/// Robot (Hýfa) sa hlási okolo začiatku filmu; bližšie ako toto patrí film jemu.
const ROBOT_S: i64 = 180;
/// Najviac záznamov Denníka v pamäti.
const NAJVIAC_ZAZNAMOV: usize = 4000;
/// Rovnaký záznam sa hľadá medzi toľkými poslednými (opakovaná chyba je jeden riadok s počtom).
const OPAKOVANIE: usize = 60;

/// Kde vznikol riadok denníka.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Odkial {
    Server,
    /// zberač na tomto počítači
    Pocitac,
}

/// Čo krabička ohlásila pred tým, než zmĺkla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vypnutie {
    /// „Vypnúť“ na ovládači, v Nastaveniach alebo časovačom (`POHOTOVOST zacatok`)
    Clovek,
    /// sama sa vypla pre teplotu (H357)
    Teplo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavPokusu {
    Ponuknuty,
    Stahuje,
    Pripraveny,
    Hotovy,
    Zlyhal,
}

/// Jeden pokus krabičky o novú verziu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pokus {
    pub c: u32,
    /// posledná zmena stavu
    pub kedy: Miestny,
    pub z: String,
    pub na: String,
    pub stav: StavPokusu,
    /// nezmestila sa na kartu
    pub bez_miesta: bool,
}

/// Čo denníky hovoria o jednej krabičke.
#[derive(Debug, Clone, Default)]
pub struct Krabica {
    pub posledna: Option<Miestny>,
    pub beh: StavKrabicky,
    /// posledný riadok bežiaceho prehrávania
    pub hra: Option<Miestny>,
    /// prehrávanie spustil skúšobný robot
    pub robot: bool,
    robot_kedy: Option<Miestny>,
    pub teplota: Option<(Miestny, f64)>,
    nad_stropom: bool,
    pub vypnutie: Option<(Miestny, Vypnutie)>,
    /// posledný štart systému
    pub start: Option<Miestny>,
    /// verzia, ktorá na krabičke beží
    pub verzia: Option<(Miestny, String)>,
    pub karta_plna: Option<Miestny>,
    /// o tichu už v Denníku záznam je; server ho po každom svojom štarte hlási znova
    ticho_zapisane: bool,
    /// skončené prehrávania: (koniec, trvanie v sekundách)
    pub prehrate: Vec<(Miestny, f64)>,
}

/// Druh záznamu – filtre Denníka.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    Dolezite,
    Aktualizacia,
    Meranie,
    Vyvoj,
}

/// Riadok Denníka pre človeka.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zaznam {
    pub kedy: Miestny,
    /// krabička; `None` = zberač na tomto počítači
    pub c: Option<u32>,
    pub druh: Druh,
    /// znak na stránke (`ok`, `pozor`, `zasah`, `vypnuta`, `neozyva`, `pracuje`, `bodka`)
    pub znak: &'static str,
    pub text: String,
    pub kolkokrat: u32,
}

/// Zberač na tomto počítači podľa jeho denníka.
#[derive(Debug, Clone, Default)]
pub struct Pocitac {
    pub posledny: Option<Miestny>,
    pub spusteny: Option<(Miestny, String)>,
    /// či server odpovedá a odkedy to platí
    pub server: Option<(Miestny, bool)>,
    /// posledná výmena údajov so serverom
    pub vymena: Option<Miestny>,
    /// pripravená novšia verzia
    pub prevzata: Option<(Miestny, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct Zbierka {
    pub zoznam: Vec<Zariadenie>,
    pub krabice: BTreeMap<u32, Krabica>,
    pub pokusy: Vec<Pokus>,
    pub zaznamy: Vec<Zaznam>,
    pub pc: Pocitac,
    /// posledný riadok denníka servera a spustenie zberača na ňom
    pub server_posledny: Option<Miestny>,
    pub server_spusteny: Option<Miestny>,
    /// verzia, ktorú server naposledy stiahol alebo ponúkol krabičkám
    pub ponukana: Option<(Miestny, String)>,
    /// skúšobná krabička poslednej verzie
    pub skusobna: Option<(String, u32)>,
    cisla: HashMap<String, Option<u32>>,
    cas: [Option<Miestny>; 2],
}

/// Číslo krabičky, ktorej patrí server zberača (podľa názvu v zozname zariadení).
pub fn je_server(nazov: &str) -> bool {
    prehlad::bez_diakritiky(nazov).contains("server zberac")
}

/// Riadok bez času → (krabička, hlásenie). Riadky servera samotného krabičku nemajú.
fn rozdel(t: &str) -> (Option<&str>, &str) {
    for oddelovac in ["): ", ") · "] {
        if let Some((kto, zvysok)) = t.split_once(oddelovac) {
            let vnutri = kto.rsplit_once(" (").map_or("", |x| x.1);
            if zoznam::mac(vnutri).is_some() || zoznam::seriove(vnutri).is_some() {
                return (Some(&t[..kto.len() + 1]), zvysok);
            }
        }
    }
    (None, t)
}

/// Hlásenie bez predpony hostiteľa (Domov, skúška filmu).
fn bez_predpony(t: &str) -> &str {
    let t = t.strip_prefix("film (A6): ").or_else(|| t.strip_prefix("TV (A8): ")).unwrap_or(t);
    t.strip_prefix("TV ").unwrap_or(t)
}

/// Merané hodnoty a správy medzi programami (`FILM_TEPLO …`, `HYFA …`) – pre človeka to nie sú udalosti.
fn je_meranie(t: &str) -> bool {
    let slovo = t.split_whitespace().next().unwrap_or("");
    slovo.len() >= 4 && slovo.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// Teplota čipu z riadku merania; pri rozsahu tá novšia, v úseku filmu (najnižšia – najvyššia) vyššia.
pub fn teplota(hlasenie: &str) -> Option<f64> {
    let t = bez_predpony(hlasenie);
    let kluc = if ["DOMOV_POKOJ ", "FILM_CHLAD ", "FILM_TEPLO ", "FILM_VYSLEDOK ", "PREDCHLADENIE "]
        .iter()
        .any(|p| t.starts_with(p))
    {
        "teplota="
    } else if t.starts_with("HYFA stav ") || t.starts_with("HYFA rezerva ") {
        "t="
    } else {
        return None;
    };
    let v = t.split_whitespace().find_map(|x| x.strip_prefix(kluc))?;
    let v = v.rsplit('-').next().unwrap_or(v).parse::<f64>().ok()?;
    (5.0..130.0).contains(&v).then_some(v)
}

/// „film z Kinovne“, „živá televízia“, „film z karty“.
pub fn co_hra(p: &Prehravanie) -> &'static str {
    match p.zdroj {
        Zdroj::S3 => "film z Kinovne",
        Zdroj::Iptv => "živá televízia",
        Zdroj::SkuskaA6 => "skúšobný film",
        Zdroj::Subor => "film z karty",
    }
}

/// Meno chyby z hlásenia ([`chyby::druh`]) pre človeka.
fn meno_chyby(druh: &str) -> &'static str {
    match druh {
        "panika_vlakna" => "Časť programu krabičky spadla a spustila sa znova",
        "zamok_otraveny" => "Program krabičky sa zotavil z vnútornej chyby",
        "s3_nedostupne" => "Server Kinovny neodpovedal",
        "hyfa_anomalia" => "Skúšobný robot si všimol niečo nezvyčajné",
        "hyfa_pad" => "Skúšobný robot skončil chybou",
        "siet_poistka" => "Sieť bola vyťažená, krabička spomalila sťahovanie",
        "nudza_tepla" => "Krabička šetrila výkon pre teplotu",
        "pad_domova" => "Domovská obrazovka spadla a spustila sa znova",
        _ => "Chyba",
    }
}

impl Zbierka {
    /// Nový zoznam zariadení (čísla podľa adries sa nájdu znova).
    pub fn nastav_zoznam(&mut self, z: Vec<Zariadenie>) {
        if z != self.zoznam {
            self.zoznam = z;
            self.cisla.clear();
        }
    }

    pub fn server_c(&self) -> Option<u32> {
        self.zoznam.iter().find(|z| je_server(&z.nazov)).map(|z| z.cislo)
    }

    fn cislo(&mut self, kto: &str) -> Option<u32> {
        if let Some(c) = self.cisla.get(kto) {
            return *c;
        }
        let vnutri = kto.trim_end_matches(')').rsplit_once(" (").map_or("", |x| x.1);
        let (mac, seriove) = (zoznam::mac(vnutri), zoznam::seriove(vnutri));
        let c = self
            .zoznam
            .iter()
            .find(|z| mac.as_ref() == Some(&z.mac) || (seriove.is_some() && z.seriove == seriove))
            .map(|z| z.cislo);
        self.cisla.insert(kto.into(), c);
        c
    }

    fn krabica(&mut self, c: u32) -> &mut Krabica {
        self.krabice
            .entry(c)
            .or_insert_with(|| Krabica { beh: StavKrabicky::nova(String::new()), ..Krabica::default() })
    }

    /// Riadky oboch denníkov podľa času. Záznamy staršie ako `dennik_od` sa do Denníka nedávajú.
    pub fn pridaj(&mut self, server: &str, pocitac: &str, dennik_od: Miestny) {
        let mut riadky: Vec<(Miestny, Odkial, &str)> = Vec::new();
        for (text, odkial) in [(server, Odkial::Server), (pocitac, Odkial::Pocitac)] {
            let posledny = &mut self.cas[odkial as usize];
            for (cas, t) in text.lines().filter_map(prehlad::riadok_dennika) {
                // rok 1970: hodiny ešte neboli nastavené, platí čas predošlého riadku
                let kedy = if cas.0 >= 2000 { Some(z_casu(cas)) } else { *posledny };
                *posledny = kedy;
                riadky.extend(kedy.map(|k| (k, odkial, t)));
            }
        }
        riadky.sort_by_key(|r| r.0);
        for (kedy, odkial, t) in riadky {
            let (kto, hlasenie) = rozdel(t);
            match odkial {
                Odkial::Server => self.server_posledny = self.server_posledny.max(Some(kedy)),
                Odkial::Pocitac => self.pc.posledny = self.pc.posledny.max(Some(kedy)),
            }
            let zapis = kedy >= dennik_od;
            match kto {
                Some(k) => {
                    if let Some(c) = self.cislo(k) {
                        self.krabicka(c, kedy, hlasenie, zapis);
                    }
                }
                None if odkial == Odkial::Server => self.server(kedy, hlasenie, zapis),
                None => self.pocitac(kedy, hlasenie, zapis),
            }
        }
        self.zaznamy.retain(|z| z.kedy >= dennik_od);
        if self.zaznamy.len() > NAJVIAC_ZAZNAMOV {
            self.zaznamy.drain(..self.zaznamy.len() - NAJVIAC_ZAZNAMOV);
        }
        for k in self.krabice.values_mut() {
            k.prehrate.retain(|p| p.0 >= dennik_od);
        }
    }

    fn zapis(&mut self, z: Zaznam) {
        let od = self.zaznamy.len().saturating_sub(OPAKOVANIE);
        let den = crate::slova::den(z.kedy);
        let rovnaky = self.zaznamy[od..]
            .iter()
            .position(|x| x.c == z.c && x.text == z.text && crate::slova::den(x.kedy) == den);
        let kolkokrat = rovnaky.map_or(1, |i| self.zaznamy.remove(od + i).kolkokrat + 1);
        self.zaznamy.push(Zaznam { kolkokrat, ..z });
    }

    // ------------------------------------------------------------ krabička

    fn krabicka(&mut self, c: u32, kedy: Miestny, hlasenie: &str, zapis: bool) {
        // hlásenie o tichu píše zberač, krabička sa ním neozvala
        if let Some(z) = hlasenie.strip_prefix("neozvala sa ") {
            if !std::mem::replace(&mut self.krabica(c).ticho_zapisane, true) && zapis {
                let naposledy = z
                    .split_once("(naposledy ")
                    .and_then(|x| prehlad::cas_z_textu(x.1.get(..16)?))
                    .map_or(String::new(), |c| {
                        format!(", posledná správa prišla {}", o_kedy(z_casu(c), kedy))
                    });
                self.zaznam(
                    kedy,
                    Some(c),
                    Druh::Dolezite,
                    "neozyva",
                    format!("Prestala sa ozývať{naposledy}."),
                );
            }
            return;
        }
        let k = self.krabica(c);
        k.posledna = k.posledna.max(Some(kedy));
        k.ticho_zapisane = false;
        let mut zaznamy: Vec<(Druh, &'static str, String)> = Vec::new();
        if let Some(t) = teplota(hlasenie) {
            k.teplota = Some((kedy, t));
            if t > STROP_C && !k.nad_stropom {
                k.nad_stropom = true;
                zaznamy.push((
                    Druh::Dolezite,
                    "zasah",
                    format!("Teplota {} °C je nad stropom 70 °C, krabička znížila výkon.", cislo(t, 0)),
                ));
            } else if t < STROP_C - REZERVA_C {
                k.nad_stropom = false;
            }
        }
        let t = bez_predpony(hlasenie);
        zaznamy.extend(k.vypnutie_a_start(kedy, t));
        if t.starts_with("HYFA scenar=") || t.starts_with("HYFA film ") {
            k.robot_kedy = Some(kedy);
            k.robot |= k.beh.prehravanie.as_ref().is_some_and(|p| p.koniec.is_none());
        }
        if let Some(u) = beh::udalost(hlasenie) {
            zaznamy.extend(k.udalost(kedy, u));
        } else if let Some(d) = chyby::druh(t).filter(|_| !hlasenie.starts_with("FILM_CHLAD")) {
            zaznamy.push((Druh::Vyvoj, "bodka", format!("{}: {t}", meno_chyby(d))));
        } else if je_chyba(t) && !je_meranie(t) && !t.starts_with("aktualizácia ") {
            zaznamy.push((Druh::Vyvoj, "bodka", technicky(t)));
        }
        if zapis {
            for (druh, znak, text) in zaznamy {
                self.zaznam(kedy, Some(c), druh, znak, text);
            }
        }
        // prehlad::udalost chce celý riadok aj s krabičkou
        if let Some(a) = prehlad::udalost(&format!("x: {hlasenie}"), &[]) {
            self.aktualizacia(c, kedy, a, hlasenie, zapis);
        } else if let Some(v) = hlasenie.strip_prefix("reštart do verzie ") {
            let v = v.split_whitespace().next().unwrap_or("");
            self.krabica(c).verzia = Some((kedy, v.into()));
        }
    }

    fn aktualizacia(&mut self, c: u32, kedy: Miestny, a: prehlad::Aktualizacia, hlasenie: &str, zapis: bool) {
        use StavAktualizacie as S;
        let server = self.server_c() == Some(c);
        let otvoreny = self.pokusy.iter().rposition(|p| {
            p.c == c && p.na == a.na_verziu && !matches!(p.stav, StavPokusu::Hotovy | StavPokusu::Zlyhal)
        });
        let i = otvoreny.unwrap_or_else(|| {
            self.pokusy.push(Pokus {
                c,
                kedy,
                z: String::new(),
                na: a.na_verziu.clone(),
                stav: StavPokusu::Ponuknuty,
                bez_miesta: false,
            });
            self.pokusy.len() - 1
        });
        let p = &mut self.pokusy[i];
        p.kedy = kedy;
        if !a.z_verzie.is_empty() {
            p.z = a.z_verzie.clone();
        }
        let na = a.na_verziu;
        // verziu do vety dosadí až stránka: `_verzie.txt` môže prísť neskôr ako riadok denníka
        let v = format!("{{{na}}}");
        let veta = match a.stav {
            S::Ponuknuta => {
                p.stav = StavPokusu::Ponuknuty;
                self.krabica(c).verzia = Some((kedy, a.z_verzie));
                self.ponukana = Some((kedy, na));
                None
            }
            S::Stahuje => {
                p.stav = StavPokusu::Stahuje;
                Some((Druh::Aktualizacia, "pracuje", format!("Sťahuje verziu {v}.")))
            }
            S::Pripravena | S::Instaluje | S::Stiahnuta => {
                p.stav = StavPokusu::Pripraveny;
                self.krabica(c).karta_plna = None;
                None
            }
            S::Potvrdena => {
                p.stav = StavPokusu::Hotovy;
                let k = self.krabica(c);
                (k.verzia, k.karta_plna) = (Some((kedy, na)), None);
                Some((
                    Druh::Aktualizacia,
                    "ok",
                    if server {
                        format!("Server zberača aktualizovaný na {v}.")
                    } else {
                        format!("Aktualizácia na {v} hotová – krabička potvrdila, že beží.")
                    },
                ))
            }
            S::Zlyhala => {
                p.stav = StavPokusu::Zlyhal;
                p.bez_miesta = karta::plna_karta(hlasenie).is_some();
                if p.bez_miesta {
                    self.krabica(c).karta_plna = Some(kedy);
                }
                Some((Druh::Vyvoj, "bodka", format!("Aktualizácia na {v} sa nepodarila: {}.", a.poznamka)))
            }
        };
        if let Some((druh, znak, text)) = veta.filter(|_| zapis) {
            self.zaznam(kedy, Some(c), druh, znak, text);
        }
    }

    fn zaznam(&mut self, kedy: Miestny, c: Option<u32>, druh: Druh, znak: &'static str, text: String) {
        self.zapis(Zaznam { kedy, c, druh, znak, text, kolkokrat: 1 });
    }

    // ------------------------------------------------------------ server a počítač

    fn server(&mut self, kedy: Miestny, t: &str, zapis: bool) {
        let c = self.server_c();
        let veta = if prehlad::verzia_spustenia(t).is_some() {
            self.server_spusteny = Some(kedy);
            Some((Druh::Dolezite, "bodka", "Server zberača sa spustil.".to_string()))
        } else if let Some(r) = t.strip_prefix("GitHub: nové vydanie aktualizacia-klic → ") {
            let v = r.split_whitespace().next().unwrap_or("").to_string();
            let veta = format!("Stiahnutá nová verzia pre krabičky {{{v}}}.");
            self.ponukana = Some((kedy, v));
            Some((Druh::Aktualizacia, "bodka", veta))
        } else if let Some(r) = t.strip_prefix("nasadenie ") {
            self.nasadenie(r)
        } else {
            (je_chyba(t) || t.starts_with("UPOZORNENIE")).then(|| (Druh::Vyvoj, "bodka", technicky(t)))
        };
        if let Some((druh, znak, text)) = veta.filter(|_| zapis) {
            self.zaznam(kedy, c, druh, znak, text);
        }
    }

    /// Postupné nasadenie (H328): ktorá krabička skúša novú verziu ako prvá.
    fn nasadenie(&mut self, r: &str) -> Option<(Druh, &'static str, String)> {
        let (v, zvysok) = r.split_once(" (H328): ")?;
        if let Some(x) = zvysok.strip_prefix("skúšobná krabička je ") {
            let c = x.split_whitespace().next()?.parse().ok()?;
            self.skusobna = Some((v.into(), c));
            return Some((
                Druh::Aktualizacia,
                "bodka",
                format!("Verziu {{{v}}} skúša ako prvá krabička {c:02}."),
            ));
        }
        if zvysok.starts_with("uvoľnené pre všetky") {
            return Some((
                Druh::Aktualizacia,
                "ok",
                format!("Verziu {{{v}}} už môžu dostať všetky krabičky."),
            ));
        }
        zvysok.starts_with("ZASTAVENÉ").then(|| {
            (
                Druh::Aktualizacia,
                "pozor",
                format!("Verzia {{{v}}} sa na skúšobnej krabičke neosvedčila, ostatné ju nedostanú."),
            )
        })
    }

    fn pocitac(&mut self, kedy: Miestny, t: &str, zapis: bool) {
        let pc = &mut self.pc;
        let mut zije = |ano: bool| {
            let zmena = pc.server.is_none_or(|s| s.1 != ano);
            if zmena {
                pc.server = Some((kedy, ano));
            }
            zmena
        };
        let veta = if let Some(v) = prehlad::verzia_spustenia(t) {
            let veta = format!("Zberač na tomto počítači spustený, verzia {{{v}}}.");
            // či server odpovedá, zistí zberač po spustení znova
            *pc = Pocitac {
                posledny: pc.posledny,
                vymena: pc.vymena,
                prevzata: pc.prevzata.take().filter(|p| p.1 != v),
                spusteny: Some((kedy, v)),
                server: None,
            };
            Some((Druh::Dolezite, "bodka", veta))
        } else if t.starts_with("synchronizácia so serverom: ") {
            pc.vymena = Some(kedy);
            pc.server.get_or_insert((kedy, true));
            None
        } else if t.starts_with("server zberača beží") {
            zije(true).then(|| (Druh::Dolezite, "ok", "Spojené so serverom zberača.".to_string()))
        } else if t.starts_with("server zberača neodpovedá")
            || t.starts_with("server zberača sa po štarte nenašiel")
        {
            zije(false).then(|| {
                (
                    Druh::Dolezite,
                    "pozor",
                    "Server zberača neodpovedá, krabičkám odpovedá tento počítač.".to_string(),
                )
            })
        } else if let Some(r) = t.strip_prefix("nová verzia zberača ").filter(|r| r.contains("prevzatá")) {
            let v = r.split_whitespace().next().unwrap_or("").to_string();
            let veta = format!("Stiahnutá nová verzia zberača {{{v}}}.");
            pc.prevzata = Some((kedy, v));
            Some((Druh::Aktualizacia, "bodka", veta))
        } else if t.starts_with("zberač sa aktualizuje") {
            Some((Druh::Aktualizacia, "pracuje", "Zberač na tomto počítači sa aktualizuje.".into()))
        } else if t.contains(" obraz ") && t.contains(" stiahnutý a overený") {
            let druh = if t.contains("stabilný") { "stabilný" } else { "skúšobný" };
            Some((
                Druh::Aktualizacia,
                "bodka",
                format!("Stiahnutý nový {druh} obraz pamäťovej karty, odtlačok overený."),
            ))
        } else if t.starts_with("zberač ukončený") {
            Some((Druh::Dolezite, "vypnuta", "Zberač na tomto počítači si ukončil.".into()))
        } else {
            je_chyba(t).then(|| (Druh::Vyvoj, "bodka", technicky(t)))
        };
        if let Some((druh, znak, text)) = veta.filter(|_| zapis) {
            self.zaznam(kedy, None, druh, znak, text);
        }
    }
}

/// Technický záznam „pre vývoj“: ostáva, ako je, len názvy balíkov vydania sú slovom.
fn technicky(t: &str) -> String {
    let t = t
        .replace("aktualizacia-klic", "verzia pre krabičky")
        .replace("aktualizacia-zberac", "verzia zberača")
        .replace("zberac-windows-x86_64", "zberač pre počítač");
    let bodka = if t.ends_with(['.', '!', '?', '…']) { "" } else { "." };
    crate::slova::velke_prve(&t) + bodka
}

/// Riadok s chybou (rovnaké slová ako staré okno).
fn je_chyba(t: &str) -> bool {
    let m = t.to_lowercase();
    prehlad::ZNAKY_CHYBY.iter().any(|z| m.contains(z))
}

impl Krabica {
    fn vypnutie_a_start(&mut self, kedy: Miestny, t: &str) -> Vec<(Druh, &'static str, String)> {
        let mut v = Vec::new();
        let mut dolezite = |znak, text: &str| v.push((Druh::Dolezite, znak, text.to_string()));
        if t.starts_with("POHOTOVOST zacatok") {
            self.vypnutie = Some((kedy, Vypnutie::Clovek));
            dolezite("vypnuta", "Krabička ohlásila vypnutie.");
        } else if t.starts_with("POHOTOVOST koniec") {
            self.vypnutie = None;
            dolezite("ok", "Krabička sa zapla.");
        } else if t.starts_with("riadené vypnutie krabičky (H357)") {
            self.vypnutie = Some((kedy, Vypnutie::Teplo));
            dolezite("zasah", "Krabička sa sama vypla, aby sa neprehriala.");
        } else if t.starts_with(beh_start()) {
            self.start = Some(kedy);
            // nočná aktualizácia krabičku reštartuje aj v pohotovosti, tá potom trvá ďalej
            self.vypnutie = self.vypnutie.filter(|x| x.1 == Vypnutie::Clovek);
        } else if t.starts_with("spustila sa bez ohláseného reštartu") {
            self.vypnutie = None;
            dolezite("bodka", "Krabička sa zapla.");
        } else if let Some(r) = t.strip_prefix("znova sa ozvala po ") {
            let min = r.split_whitespace().next().and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
            dolezite("ok", &format!("Znova sa ozvala, mlčala {}.", trvanie(min * 60.0)));
        } else if let Some(r) = t.strip_prefix("znova sa spustila ") {
            let s = r.split_whitespace().next().unwrap_or("?");
            v.push((
                Druh::Vyvoj,
                "bodka",
                format!("Krabička sa nečakane reštartovala ({s} s po predošlej správe)."),
            ));
        } else if t.starts_with("VYPNUTIE ponuka: reštart") {
            dolezite("bodka", "Reštart z ponuky na obrazovke.");
        } else if t.contains("UPOZORNENIE: server zberača je teplý") {
            dolezite("pozor", "Server zberača je teplejší ako zvyčajne.");
        }
        v
    }

    fn udalost(&mut self, kedy: Miestny, u: Udalost) -> Vec<(Druh, &'static str, String)> {
        let mut v = Vec::new();
        let a6 = matches!(u, Udalost::Film { zdroj: Zdroj::SkuskaA6, .. });
        match &u {
            Udalost::Film { .. } => {
                self.robot = !a6 && self.robot_kedy.is_some_and(|r| kedy - r <= ROBOT_S);
                self.hra = (!a6).then_some(kedy);
            }
            Udalost::Teplo { .. } | Udalost::Posun | Udalost::Obnova { .. } => {
                self.hra = self.hra.map(|_| kedy);
            }
            Udalost::Meranie(m) => {
                let veta = match m {
                    Meranie::Spustene => Some(("bodka", "Začalo meranie.")),
                    Meranie::Dokoncene(_) => Some(("ok", "Meranie dokončené.")),
                    Meranie::Prerusene => {
                        Some(("bodka", "Meranie prerušené, krabičku niekto používa. Dokončí sa samo."))
                    }
                    Meranie::CakaNaChlad => Some(("pozor", "Meranie čaká, kým krabička vychladne.")),
                    Meranie::Odlozene | Meranie::StaleOdlozene(_) => None,
                };
                v.extend(veta.map(|(znak, t)| (Druh::Meranie, znak, t.to_string())));
            }
            Udalost::Chyba(e) => {
                v.push((Druh::Vyvoj, "bodka", format!("Prehrávanie skončilo chybou: {e}")));
            }
            Udalost::Nastavenia(beh::Nastavenia::Nepodaril(d)) => {
                v.push((
                    Druh::Vyvoj,
                    "bodka",
                    format!("Nastavenia sa nepodarilo presunúť na druhú časť karty: {d}"),
                ));
            }
            _ => {}
        }
        let vysledok = matches!(u, Udalost::Vysledok(_));
        self.beh.pridaj(crate::slova::na_cas(kedy), u);
        if vysledok
            && self.hra.take().is_some()
            && let Some(p) = &self.beh.prehravanie
        {
            let s = p.cas_s.unwrap_or(0.0);
            self.prehrate.push((kedy, s));
            v.push((Druh::Vyvoj, "bodka", veta_filmu(p, s, self.robot)));
        }
        v
    }
}

/// Hlásenie, ktoré krabička pošle raz za štart systému.
fn beh_start() -> &'static str {
    "hybrid – jadro:"
}

fn veta_filmu(p: &Prehravanie, s: f64, robot: bool) -> String {
    let mut t = format!("{}: {}", crate::slova::velke_prve(co_hra(p)), trvanie(s));
    if let Some(x) = p.podiel_vynechanych() {
        t += &format!(", vynechaných {} % snímok", cislo(x * 100.0, 1));
    }
    if p.obnov > 0 {
        t += &format!(
            ", spojenie obnovené {}×, najdlhšie čakanie {}",
            p.obnov,
            trvanie(p.obnova_najdlhsie_ms as f64 / 1000.0)
        );
    }
    t + if robot { ". Prehrával skúšobný robot." } else { "." }
}

/// „od 13:50“, „od včera 21:15“
pub fn od_kedy(s: Miestny, teraz: Miestny) -> String {
    format!("od {}", kedy_kratko(s, teraz))
}

/// Čas záznamu v Denníku.
pub fn cas_zaznamu(s: Miestny) -> String {
    hodiny(s)
}
