//! **H79 (vlákno A, 8. 12. 2026) – ďalšie nastavenia krabičky z telefónu alebo PC** (stránka a JSON API H68
//! `GET/POST /api/nastavenia`, ORCHIDEA Zapisovač H69 – záložka „Nastavenie krabičky (Setup)“, súbor
//! `API-TOKENY.TXT` na 1. oddiele karty). Ku sekcii API tokeny ([`crate::api_tokeny::TokenyKrabicky`]) pribudli
//! sekcie s poľami, ktorých id pozná Zapisovač (`sklenik/sadic/src/nastavenie_krabicky.rs`):
//!
//! | sekcia | polia | uloženie (rovnako ako zadanie na TV) | overenie |
//! |---|---|---|---|
//! | S3 | `s3_adresa` | slot `server` S3 ([`crate::s3::uloz_adresu_servera`]); iný server = staré párovanie preč | `/health` |
//! | IPTV | `iptv_adresa`, `iptv_meno`, `iptv_heslo`, `iptv_xmltv`, `iptv_skryte` | zdroje IPTV (R429), slot `skryte` | tvar |
//! | IPTV (H253, H408) | `iptv_auto` (spustiť stanicu automaticky), `iptv_kvalita_filmov` (fhd – predvolené, 4k) | sloty `IPTV/auto`, `IPTV/kvalita` | voľby |
//! | Počasie | `pocasie_obec` | voľba počasia Domova ([`crate::pocasie_domova::uloz`]) | miestny zoznam obcí |
//! | Doplnky | `doplnok_adresa` | zbierka doplnkov ([`crate::doplnky::SuborDoplnkov`]) | stiahnutie manifestu |
//! | Jazyky | `jazyky_zvuku`, `jazyky_titulkov` | slot `jazyky` v nastaveniach Domova | tvar |
//! | Wi-Fi | `wifi`, `wifi_heslo` | `SKLENIK.TXT` (1. oddiel) – `wifi=`, `wifi_psk=` (heslo nie, len kľúč WPA) | tvar |
//! | Šetrič (H89) | `setric_druh`, `setric_po_min`, `setric_interval_s`, `setric_prelinanie`, `setric_hodiny` | slot `nastavenia` Domova ([`crate::nastavenia_tv::uloz_setric`]) | voľby obrazovky |
//! | Zvuk (H239) | `zvuk_vystup` (automaticky, stereo, priechod_vypnuty) – Priestorový zvuk do TV | `SKLENIK.TXT` (1. oddiel) – `zvuk_vystup=`; zapamätané zlyhania priechodu zabudnuté ([`uloz_zvuk_vystup`]) | voľby |
//! | Vzhľad (H174, H201) | `vzhlad_obdobia` (automaticky, zima, jar, leto, jesen, vianoce, valentin, mdz, velka_noc, bezny; staré `vianocny_vzhlad` = automaticky, vzdy, nikdy) | slot `nastavenia` Domova ([`crate::nastavenia_tv::uloz_vzhlad`]) | voľby obrazovky |
//!
//! - **Párovanie S3 ostáva na TV** – adresa ho len predvyplní (S3 potom rovno ukáže kód párovania).
//! - **Poradie jazykov** (predvolené cs → sk → en → pôvodný – [`poradie_jazykov`]) – H83: Domov ho drží v pamäti
//!   ([`poradie_jazykov_domova`]) a dáva ho úlohe IPTV (výber zvuku živej stanice – zapamätaný jazyk stanice má
//!   prednosť) a plánu filmu S3 (zvuk a titulky – [`crate::s3`] `stopy_podla_poradia`).
//! - **H193 – Inteligentný výber** jazyka zvuku a titulkov (`vyber_zvuku`, `vyber_titulkov`: `inteligentny` alebo
//!   `server`, v tom istom slote ako poradie): predvolený; `server` = voľba v nastaveniach S3 (pôvodný, vypnuté,
//!   konkrétny jazyk – predvoľby stôp servera). Nastavenia S3 na TV ho menia tiež ([`uloz_vyber_jazyka`]).
//! - **H215 – voľby S3** (`s3_verzia`, `s3_serialy`, `s3_domov_riadky` v slote `DOMOV/s3volby`): verzia filmu
//!   (Inteligentná, FHD, HD, 4K), seriály (Inteligentne – ďalší diel sám a pamäť zvuku a titulkov seriálu, alebo
//!   Vypnuté) a riadky Domova S3 (poradie, `!` = vypnutý). Neuložené = Inteligentné, Domov ako server. Nastavenia S3
//!   na TV ich menia ([`uloz_volby_s3`]); proces Domova ich drží v pamäti ([`volby_s3_domova`]).
//! - **Skryté skupiny IPTV** (slot `IPTV/skryte`) – H83: vlákno IPTV ich vynechá zo zoznamu kategórií pre
//!   obrazovku ([`crate::iptv::skry_skupiny`]); stanice ostávajú (indexy staníc obrazovky C sú pozície v zozname).
//! - **Wi-Fi** platí od ďalšieho štartu (KLÍČ číta `SKLENIK.TXT` pri štarte); odpoveď upozorní, že spojenie sa
//!   potom môže prerušiť.
//! - **Postup uloženia** ako H68: 1. tvar všetkých polí (bez siete) – chyba = nič sa neuloží; 2. overenie (sieť,
//!   zoznam obcí) – odmietnuté = nič sa neuloží; 3. uloženie. Výsledok po poliach: „uložené“, „uložené a overené“,
//!   „uložené (overiť teraz nešlo)“ alebo chyba.
//! - **Súkromie:** heslá, adresy ani tokeny nikdy do denníka ani späť v `GET` – tajné polia len „zadané“ a maska
//!   (…posledné 4 znaky) ako tokeny; heslo Wi-Fi sa neukladá vôbec (len kľúč WPA, IEEE 802.11i PBKDF2).

use std::io;
use std::sync::Arc;

use lyra_doplnky::{AdresaDoplnku, Zbierka};
use lyra_iptv::{Zdroj, ZoznamZdrojov};
use orchidea_tv::iptv::ZadanyZdroj;
use orchidea_tv::texty::Jazyk;

use crate::api_tokeny::{
    DruhPola, Nastavenia, Overenie, PoleApi, SekciaApi, StavPola, TokenyKrabicky, VysledokPola, ZiadostApi,
    t3,
};
use crate::pocasie_domova::{MiestoPocasia, VolbaPocasia};
use crate::s3::{MiestoS3, OddielKarty, Otvorene, citaj_slot, zapis_slot, zmaz_slot};

/// Súbor nastavenia zariadenia na 1. oddiele karty (KLÍČ z neho pri štarte číta Wi-Fi).
pub const SUBOR_NASTAVENIA: &str = "SKLENIK.TXT";
/// Slot skrytých skupín IPTV (`IPTV/skryte-1`, `-2`).
const SLOT_SKRYTE: &str = "skryte";
/// **H253:** slot voľby „Spustiť stanicu automaticky“ (`IPTV/auto-1`, `-2`): `ano` alebo `nie`; bez slotu áno.
const SLOT_AUTO_IPTV: &str = "auto";
/// **H408:** slot voľby IPTV „Kvalita filmov“ (`IPTV/kvalita-1`, `-2`): `fhd` alebo `4k`; bez slotu Full HD.
const SLOT_KVALITA_IPTV: &str = "kvalita";
/// Slot poradia jazykov v nastaveniach Domova (`DOMOV/jazyky-1`, `-2`).
const SLOT_JAZYKY: &str = "jazyky";
/// **H215:** slot volieb S3 v nastaveniach Domova (`DOMOV/s3volby-1`, `-2`).
const SLOT_VOLBY_S3: &str = "s3volby";
/// **H215:** najviac riadkov Domova S3 vo voľbe a najdlhšie id bloku (znaky).
const NAJVIAC_RIADKOV_DOMOVA: usize = 32;
const NAJDLHSIE_ID_RIADKU: usize = 120;
/// Predvolené poradie jazykov zvuku aj titulkov (vlastník 7. 12. 2026): cs → sk → en → pôvodný.
pub const PREDVOLENE_JAZYKY: [&str; 4] = ["cs", "sk", "en", POVODNY];
/// Kód „pôvodný jazyk“ v poradí.
pub const POVODNY: &str = "povodny";
/// Najviac jazykov v poradí.
const NAJVIAC_JAZYKOV: usize = 8;
/// Najviac skrytých skupín a najdlhšie meno skupiny (znaky).
const NAJVIAC_SKUPIN: usize = 64;
const NAJDLHSIA_SKUPINA: usize = 100;
/// Najväčší `SKLENIK.TXT`, ktorý sa upraví.
const NAJVIAC_NASTAVENIE: u64 = 64 << 10;

/// Ids polí, ktoré patria týmto sekciám (nie API tokenom).
pub const POLIA: [&str; 29] = [
    "s3_adresa",
    "s3_verzia",
    "s3_serialy",
    "s3_domov_riadky",
    // H238: stĺpce Moje zoznamy (3 alebo 4)
    "s3_zoznamy_stlpce",
    "iptv_adresa",
    "iptv_meno",
    "iptv_heslo",
    "iptv_xmltv",
    "iptv_skryte",
    // H253: spustiť stanicu automaticky po otvorení Živej TV (áno – predvolené, nie)
    "iptv_auto",
    // H408: kvalita filmov IPTV – fhd (predvolené, najvyšší variant do 1080p) alebo 4k (ak je k dispozícii)
    "iptv_kvalita_filmov",
    "pocasie_obec",
    "doplnok_adresa",
    "jazyky_zvuku",
    "jazyky_titulkov",
    "vyber_zvuku",
    "vyber_titulkov",
    "wifi",
    "wifi_heslo",
    "setric_druh",
    "setric_po_min",
    "setric_interval_s",
    "setric_prelinanie",
    "setric_hodiny",
    "setric_striedat",
    "vzhlad_obdobia",
    "okraje_tv",
    // H239: priestorový zvuk do TV (`zvuk_vystup=` v SKLENIK.TXT)
    "zvuk_vystup",
];
/// **H201:** staré pole H174 (`vianocny_vzhlad` = automaticky, vzdy, nikdy) – prijme sa a prevedie na
/// `vzhlad_obdobia` (vždy = vianoce, nikdy = bezny).
pub const STARE_POLE_VZHLADU: &str = "vianocny_vzhlad";
/// **H89:** polia šetriča obrazovky (rodinný album) – kódy ako na karte (`nastavenia_tv::zmen_setric`).
/// H216: aj `setric_striedat` (sada striedaných šetričov).
pub const POLIA_SETRICA: [&str; 6] = [
    "setric_druh",
    "setric_po_min",
    "setric_interval_s",
    "setric_prelinanie",
    "setric_hodiny",
    "setric_striedat",
];
/// Ids položiek na odobratie (stránka: zaškrtávacie pole pri skrytých skupinách; súbor: `odobrat` pri skupinách
/// a jazykoch – poradie jazykov sa vráti na predvolené).
const ODOBRAT: [&str; 2] = ["iptv_skryte", "jazyky"];

// ---------------------------------------------------------------------------------------------------------------
// miesta na karte
// ---------------------------------------------------------------------------------------------------------------

/// Miesto ako zdieľaný objekt (prevádzka: oddiely karty; skúšky: priečinky). `Debug` bez cesty.
#[derive(Clone)]
pub struct Miesto(pub Arc<dyn MiestoS3 + Send + Sync>);

impl MiestoS3 for Miesto {
    fn otvor(&self) -> io::Result<Otvorene> {
        self.0.otvor()
    }

    /// H83: pamäť S3 (`ORCHIDEA/PAMAT/S3/`) miesta karty – inak by [`crate::s3::zabudni`] pri inom serveri mazal
    /// posledný domov v priečinku nastavení (kde nie je) a starý domov by na karte ostal.
    fn otvor_pamat(&self) -> io::Result<Otvorene> {
        self.0.otvor_pamat()
    }

    /// H166 (nález D1 kontroly H163): tokeny bez záložnej cesty – inak by `zabudni` z telefónu/PC mazal cez
    /// predvolenú cestu.
    fn otvor_tokeny(&self) -> io::Result<Otvorene> {
        self.0.otvor_tokeny()
    }

    /// H166 (nález D1 kontroly H163): zámok tokenov miesta – bez neho `s3::zabudni` z telefónu/PC nečakal na
    /// bežiacu obnovu a obnova potom uložila dvojicu starého servera k novej adrese.
    fn zamok_tokenov(&self) -> Option<std::path::PathBuf> {
        self.0.zamok_tokenov()
    }
}

impl std::fmt::Debug for Miesto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Miesto(…)")
    }
}

/// Miesta nastavení aplikácií (H76: `ORCHIDEA/NASTAVENIA/<APP>/` na 2. oddiele) a koreň 1. oddielu.
#[derive(Debug, Clone)]
pub struct MiestaNastaveni {
    pub s3: Miesto,
    pub iptv: Miesto,
    pub domov: Miesto,
    pub doplnky: Miesto,
    /// koreň 1. oddielu (`SKLENIK.TXT`)
    pub koren: Miesto,
}

impl MiestaNastaveni {
    /// Karta tohto procesu (disk s nastavením ORCHIDEA); `None` = karta nie je.
    pub fn karty() -> Option<MiestaNastaveni> {
        let disk = crate::s3::disk_karty()?;
        let k = OddielKarty::spustacieho_disku(&disk).ok()?;
        let prvy = OddielKarty { oddiely: vec![k.oddiely.last()?.clone()] };
        Some(MiestaNastaveni {
            s3: Miesto(Arc::new(k.clone())),
            iptv: Miesto(Arc::new(crate::iptv::MiestoIptv(k.clone()))),
            domov: Miesto(Arc::new(crate::pocasie_domova::KartaDomova(k.clone()))),
            doplnky: Miesto(Arc::new(crate::doplnky::MiestoDoplnkov(k))),
            koren: Miesto(Arc::new(crate::api_tokeny::KorenOddielu(prvy))),
        })
    }
}

/// Overenie adresy servera S3 (`/health`).
pub type OverS3 = Box<dyn FnMut(&str) -> Overenie + Send>;
/// Pridanie doplnku do zbierky (stiahne manifest); chyba = stav poľa (neplatné, nedostupné, karta).
pub type PridajDoplnok = Box<dyn FnMut(&mut Zbierka, &str) -> Result<(), StavPola> + Send>;

/// **Ďalšie sekcie nastavení** (S3, IPTV, počasie, doplnky, jazyky, Wi-Fi): miesta na karte a vložené overenia
/// (v prevádzke sieť KLÍČA, v skúškach bez siete).
pub struct DalsieNastavenia {
    pub miesta: MiestaNastaveni,
    pub over_s3: OverS3,
    pub pridaj_doplnok: PridajDoplnok,
    /// zo súboru na karte: S3 bez overenia (overí ho Domov po štarte – [`crate::s3::skuska_spojenia`])
    pub zo_suboru: bool,
    /// krajina jazyka krabičky (`SK`, `CZ`) – rozhodne pri obci vo viacerých krajoch
    pub krajina: &'static str,
}

impl DalsieNastavenia {
    /// V procese TV: karta tohto procesu, overenie cez sieť KLÍČA. `None` = karta nie je.
    pub fn v_prevadzke() -> Option<DalsieNastavenia> {
        Some(DalsieNastavenia {
            miesta: MiestaNastaveni::karty()?,
            over_s3: Box::new(over_s3_siet),
            pridaj_doplnok: Box::new(pridaj_doplnok_siet),
            zo_suboru: false,
            krajina: if crate::tv_obrazovka::jazyk_karty() == Jazyk::Cs { "CZ" } else { "SK" },
        })
    }
}

/// `/health` servera S3 cez sieť KLÍČA (jedna otázka; `https://` len s časom zo siete – R435). 2xx a presmerovanie
/// = platí (presmerovanie dorieši Domov po štarte), iný stav = odmietnuté, chyba siete = nevedno.
fn over_s3_siet(a: &str) -> Overenie {
    let overenie: Option<crate::s3::Overovac> = if a.starts_with("https://") {
        let teraz = crate::s3::cakaj_na_cas()?;
        let (o, _) = orchidea_siet::x509::Overenie::mozilla(teraz);
        Some(Box::new(o))
    } else {
        None
    };
    let ulozenie = Box::new(lyra_s3::tokeny::PametTokenov::default());
    match crate::s3::klient_siete(a, overenie, ulozenie).and_then(|mut k| k.zdravie()) {
        Ok((200..=399, _, _)) => Some(true),
        Ok(_) => Some(false),
        Err(_) => None,
    }
}

/// Doplnok cez sieť KLÍČA (manifest; `https://` len s časom zo siete).
fn pridaj_doplnok_siet(z: &mut Zbierka, a: &str) -> Result<(), StavPola> {
    use lyra_doplnky::Chyba;
    let mut k = crate::doplnky::klient_siete(a.trim_start().starts_with("https://"))
        .map_err(|_| StavPola::Nedostupne)?;
    match k.pridaj(z, a) {
        Ok(_) => Ok(()),
        Err(Chyba::Siet { .. } | Chyba::Stav(500..=599)) => Err(StavPola::Nedostupne),
        Err(Chyba::Ulozenie(_)) => Err(StavPola::ChybaUlozenia),
        Err(_) => Err(StavPola::Neplatne),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// tvar hodnôt
// ---------------------------------------------------------------------------------------------------------------

/// Bez diakritiky a malými písmenami, medzery zjednotené (hľadanie obce).
fn zjednot(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    for c in t.trim().chars().flat_map(char::to_lowercase) {
        let z = match c {
            'á' | 'ä' => 'a',
            'č' => 'c',
            'ď' => 'd',
            'é' | 'ě' => 'e',
            'í' => 'i',
            'ĺ' | 'ľ' => 'l',
            'ň' => 'n',
            'ó' | 'ô' | 'ö' => 'o',
            'ŕ' | 'ř' => 'r',
            'š' => 's',
            'ť' => 't',
            'ú' | 'ů' | 'ü' => 'u',
            'ý' => 'y',
            'ž' => 'z',
            c if c.is_whitespace() => ' ',
            c => c,
        };
        if !(z == ' ' && o.ends_with(' ')) {
            o.push(z);
        }
    }
    o
}

/// Výsledok hľadania obce.
#[derive(Debug, Clone, PartialEq)]
pub enum Obec {
    /// kraj, obec, šírka a dĺžka (zaokrúhlené na 0,1° už v zozname)
    Najdena {
        kraj: String,
        obec: String,
        sirka: f64,
        dlzka: f64,
    },
    Nenajdena,
    /// obec je vo viacerých krajoch – treba pripísať kraj
    Viacznacna,
}

/// **Obec z miestneho zoznamu** (SK a CZ, ten istý ako okno Počasia na TV – `data/obce-sk-cz.tsv`): „Žilina“,
/// „Nová Ves, Liberecký kraj“ alebo „Belá (Žilinský)“ – veľkosť písmen a diakritika nehrá rolu, kraj stačí časťou
/// mena. Obec vo viacerých krajoch: rozhodne krajina jazyka krabičky (`krajina` – `SK`, `CZ`), ak je v nej raz.
pub fn najdi_obec(text: &str, krajina: &str) -> Obec {
    let t = text.trim().trim_end_matches(')');
    let (obec, kraj) = match t.split_once([',', '(']) {
        Some((o, k)) => (zjednot(o), Some(zjednot(k)).filter(|k| !k.is_empty())),
        None => (zjednot(t), None),
    };
    if obec.is_empty() {
        return Obec::Nenajdena;
    }
    let mut najdene: Vec<(&str, Obec)> = Vec::new();
    for r in crate::tv_obrazovka::OBCE.lines().filter(|r| !r.starts_with('#')) {
        let c: Vec<&str> = r.split('\t').collect();
        let &[k, kr, o, s, d] = c.as_slice() else { continue };
        if zjednot(o) != obec || kraj.as_ref().is_some_and(|x| !zjednot(kr).contains(x.as_str())) {
            continue;
        }
        let (Ok(sirka), Ok(dlzka)) = (s.parse::<f64>(), d.parse::<f64>()) else { continue };
        najdene.push((k, Obec::Najdena { kraj: kr.into(), obec: o.into(), sirka, dlzka }));
    }
    if najdene.len() > 1 && najdene.iter().filter(|(k, _)| *k == krajina).count() == 1 {
        najdene.retain(|(k, _)| *k == krajina);
    }
    match najdene.len() {
        0 => Obec::Nenajdena,
        1 => najdene.remove(0).1,
        _ => Obec::Viacznacna,
    }
}

/// Poradie jazykov z textu („cs, sk, en“, „cs → sk → en → pôvodný“): kódy ISO 639-1 alebo 639-2 (2–3 písmená)
/// a `povodny`; bez opakovania, najviac [`NAJVIAC_JAZYKOV`].
pub fn rozober_jazyky(t: &str) -> Option<Vec<String>> {
    let mut v: Vec<String> = Vec::new();
    for k in t.split([',', ';', ' ', '>', '→', '/', '-', '\t']).map(str::trim).filter(|k| !k.is_empty()) {
        let k = zjednot(k);
        let k = match k.as_str() {
            "povodny" | "puvodni" | "original" | "orig" => POVODNY.to_string(),
            k if (2..=3).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_lowercase()) => k.to_string(),
            _ => return None,
        };
        if !v.contains(&k) {
            v.push(k);
        }
    }
    (!v.is_empty() && v.len() <= NAJVIAC_JAZYKOV).then_some(v)
}

/// Poradie jazykov zvuku a titulkov (nastavenia Domova; bez uloženia predvolené [`PREDVOLENE_JAZYKY`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoradieJazykov {
    pub zvuk: Vec<String>,
    pub titulky: Vec<String>,
    /// uložené vlastníkom (nie predvolené)
    pub ulozene: bool,
    /// **H193 (vlastník 10. 12. 18:51):** „Inteligentný výber“ zvuku (`None` = neuložené → predvolený zapnutý;
    /// `Some(false)` = podľa nastavení S3: pôvodný alebo konkrétny jazyk)
    pub inteligentny_zvuk: Option<bool>,
    /// **H193:** „Inteligentný výber“ titulkov (`None` = predvolený zapnutý; `Some(false)` = podľa nastavení S3)
    pub inteligentne_titulky: Option<bool>,
}

impl Default for PoradieJazykov {
    fn default() -> Self {
        let p: Vec<String> = PREDVOLENE_JAZYKY.iter().map(|s| s.to_string()).collect();
        PoradieJazykov {
            zvuk: p.clone(),
            titulky: p,
            ulozene: false,
            inteligentny_zvuk: None,
            inteligentne_titulky: None,
        }
    }
}

/// **H193:** hodnota voľby výberu jazyka na karte a v API.
fn text_vyberu(inteligentny: bool) -> &'static str {
    if inteligentny { "inteligentny" } else { "server" }
}

/// **H193:** voľba výberu jazyka z textu (API, Zapisovač): `inteligentny` (aj „inteligentní“, „smart“, „áno“) =
/// Inteligentný výber; `server` (aj „S3“, „nie“) = podľa nastavení S3 na serveri. Inak `None`.
pub fn rozober_vyber(t: &str) -> Option<bool> {
    match zjednot(t).trim() {
        "inteligentny" | "inteligentni" | "inteligentny vyber" | "inteligentni vyber" | "smart"
        | "smart choice" | "ano" | "yes" | "1" => Some(true),
        "server" | "s3" | "podla servera" | "podle serveru" | "nie" | "ne" | "no" | "0" => Some(false),
        _ => None,
    }
}

impl PoradieJazykov {
    /// **H193:** Inteligentný výber zvuku a titulkov (neuložený = zapnutý, predvolený).
    pub fn inteligentny(&self) -> (bool, bool) {
        (self.inteligentny_zvuk.unwrap_or(true), self.inteligentne_titulky.unwrap_or(true))
    }

    fn text(&self) -> String {
        let mut t = format!(
            "# ORCHIDEA – poradie jazykov zvuku a titulkov (H79)\nzvuk={}\ntitulky={}\n",
            self.zvuk.join(","),
            self.titulky.join(",")
        );
        // H193: len uložená voľba (neuložená = predvolený Inteligentný výber)
        for (k, v) in [("vyber_zvuku", self.inteligentny_zvuk), ("vyber_titulkov", self.inteligentne_titulky)]
        {
            if let Some(v) = v {
                t.push_str(&format!("{k}={}\n", text_vyberu(v)));
            }
        }
        t
    }

    fn z_textu(t: &str) -> PoradieJazykov {
        let mut p = PoradieJazykov { ulozene: true, ..PoradieJazykov::default() };
        for r in t.lines().map(str::trim).filter(|r| !r.starts_with('#')) {
            match r.split_once('=') {
                Some(("zvuk", v)) => p.zvuk = rozober_jazyky(v).unwrap_or(p.zvuk),
                Some(("titulky", v)) => p.titulky = rozober_jazyky(v).unwrap_or(p.titulky),
                Some(("vyber_zvuku", v)) => p.inteligentny_zvuk = rozober_vyber(v),
                Some(("vyber_titulkov", v)) => p.inteligentne_titulky = rozober_vyber(v),
                _ => {}
            }
        }
        p
    }
}

/// **H193:** uloží voľbu „Inteligentný výber“ zvuku (`zvuk`) alebo titulkov z nastavení S3 na TV do slotu jazykov
/// Domova (poradie ostáva) a zahodí poradie z pamäte procesu – ďalší film ho prečíta znova.
pub fn uloz_vyber_jazyka<M: MiestoS3>(m: &M, zvuk: bool, inteligentny: bool) -> io::Result<()> {
    let o = m.otvor()?;
    let mut p = citaj_slot(o.priecinok(), SLOT_JAZYKY)?
        .map(|b| PoradieJazykov::z_textu(&String::from_utf8_lossy(&b)))
        .unwrap_or_default();
    if zvuk {
        p.inteligentny_zvuk = Some(inteligentny);
    } else {
        p.inteligentne_titulky = Some(inteligentny);
    }
    let r = zapis_slot(o.priecinok(), SLOT_JAZYKY, p.text().as_bytes()).map(|_| ());
    zabudni_poradie_jazykov();
    r
}

/// **H193:** voľba výberu jazyka na stránku.
fn vyber_na_obrazovku(j: Jazyk, inteligentny: bool) -> String {
    if inteligentny {
        t3(j, "inteligentní výběr", "inteligentný výber", "smart choice")
    } else {
        t3(j, "podle nastavení S3", "podľa nastavení S3", "per S3 settings")
    }
}

/// **H193:** popis poľa voľby výberu (jeden riadok).
fn popis_vyberu(j: Jazyk, zvuk: bool) -> String {
    if zvuk {
        t3(
            j,
            "inteligentny (výchozí: CZ → SK → EN → původní) nebo server (nastavení S3).",
            "inteligentny (predvolené: CZ → SK → EN → pôvodný) alebo server (nastavenia S3).",
            "inteligentny (default: CZ → SK → EN → original) or server (S3 settings).",
        )
    } else {
        t3(
            j,
            "inteligentny (výchozí: k cizímu zvuku CZ/SK, k domácímu jen vynucené) nebo server.",
            "inteligentny (predvolené: k cudziemu zvuku CZ/SK, k domácemu len vynútené) alebo server.",
            "inteligentny (default: CZ/SK for foreign audio, forced only for home audio) or server.",
        )
    }
}

/// Na stránku: „cs → sk → en → pôvodný“.
fn jazyky_na_obrazovku(j: Jazyk, v: &[String]) -> String {
    let povodny = t3(j, "původní", "pôvodný", "original");
    v.iter().map(|k| if k == POVODNY { povodny.as_str() } else { k.as_str() }).collect::<Vec<_>>().join(" → ")
}

/// **Poradie jazykov** uložené v nastaveniach Domova (`DOMOV/jazyky`); karta nedostupná alebo nič uložené =
/// predvolené cs → sk → en → pôvodný.
pub fn poradie_jazykov<M: MiestoS3>(m: &M) -> PoradieJazykov {
    m.otvor()
        .and_then(|o| citaj_slot(o.priecinok(), SLOT_JAZYKY))
        .ok()
        .flatten()
        .map(|b| PoradieJazykov::z_textu(&String::from_utf8_lossy(&b)))
        .unwrap_or_default()
}

/// **H83:** poradie jazykov procesu Domova (karta `DOMOV/jazyky`) – prečíta sa raz a drží v pamäti, kým ho
/// [`zabudni_poradie_jazykov`] nezahodí (po uložení z telefónu alebo PC). Bez karty predvolené.
pub fn poradie_jazykov_domova() -> PoradieJazykov {
    let mut p = PORADIE_DOMOVA.lock().unwrap_or_else(|e| e.into_inner());
    p.get_or_insert_with(|| crate::pocasie_domova::karta().map(|k| poradie_jazykov(&k)).unwrap_or_default())
        .clone()
}

/// H83: poradie jazykov v pamäti procesu ([`poradie_jazykov_domova`]).
static PORADIE_DOMOVA: std::sync::Mutex<Option<PoradieJazykov>> = std::sync::Mutex::new(None);

/// **H83:** zahodí poradie jazykov z pamäte – ďalšie použitie ho prečíta z karty (zmena z telefónu alebo PC).
pub fn zabudni_poradie_jazykov() {
    *PORADIE_DOMOVA.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// **H215 (vlastník 10. 12. 18:59, 11. 12. 09:10):** voľby S3 – verzia filmu, seriály a riadky Domova S3; `None` =
/// neuložené (predvolené inteligentné, Domov v poradí servera).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VolbyS3 {
    pub verzia: Option<orchidea_tv::s3::VolbaVerzie>,
    pub serialy: Option<orchidea_tv::s3::VolbaSerialov>,
    /// poradie riadkov Domova S3 (id bloku, zapnutý)
    pub domov_riadky: Option<Vec<(String, bool)>>,
    /// **H238:** stĺpce Moje zoznamy (3 alebo 4)
    pub stlpce_zoznamov: Option<orchidea_tv::s3::StlpceZoznamov>,
}

impl VolbyS3 {
    /// Verzia filmu (neuložená = Inteligentná).
    pub fn verzia(&self) -> orchidea_tv::s3::VolbaVerzie {
        self.verzia.unwrap_or_default()
    }

    /// Seriály (neuložené = Inteligentne).
    pub fn serialy(&self) -> orchidea_tv::s3::VolbaSerialov {
        self.serialy.unwrap_or_default()
    }

    /// Riadky Domova S3 (neuložené = prázdne – poradie servera).
    pub fn riadky(&self) -> Vec<(String, bool)> {
        self.domov_riadky.clone().unwrap_or_default()
    }

    /// **H238:** stĺpce Moje zoznamy (neuložené = 3).
    pub fn stlpce_zoznamov(&self) -> orchidea_tv::s3::StlpceZoznamov {
        self.stlpce_zoznamov.unwrap_or_default()
    }

    fn text(&self) -> String {
        let mut t = String::from("# ORCHIDEA – voľby S3 (H215)\n");
        if let Some(v) = self.verzia {
            t += &format!("s3_verzia={}\n", v.kod());
        }
        if let Some(v) = self.serialy {
            t += &format!("s3_serialy={}\n", v.kod());
        }
        if let Some(r) = &self.domov_riadky {
            t += &format!("s3_domov_riadky={}\n", text_riadkov_domova(r));
        }
        if let Some(x) = self.stlpce_zoznamov {
            t += &format!("s3_zoznamy_stlpce={}\n", x.kod());
        }
        t
    }

    fn z_textu(t: &str) -> VolbyS3 {
        let mut v = VolbyS3::default();
        for r in t.lines().map(str::trim).filter(|r| !r.starts_with('#')) {
            match r.split_once('=') {
                Some(("s3_verzia", x)) => v.verzia = orchidea_tv::s3::VolbaVerzie::z_kodu(x),
                Some(("s3_serialy", x)) => v.serialy = orchidea_tv::s3::VolbaSerialov::z_kodu(x),
                Some(("s3_domov_riadky", x)) => v.domov_riadky = rozober_riadky_domova(x),
                Some(("s3_zoznamy_stlpce", x)) => {
                    v.stlpce_zoznamov = orchidea_tv::s3::StlpceZoznamov::z_kodu(x)
                }
                _ => {}
            }
        }
        v
    }
}

/// **H215:** riadky Domova S3 ako text: id oddelené čiarkou, vypnutý s `!` na začiatku.
pub fn text_riadkov_domova(r: &[(String, bool)]) -> String {
    r.iter().map(|(id, zap)| if *zap { id.clone() } else { format!("!{id}") }).collect::<Vec<_>>().join(",")
}

/// **H215:** riadky Domova S3 z textu (`pokracovat,!novinky` – čiarky, bodkočiarky alebo riadky); id bez medzier
/// a riadiacich znakov, bez opakovania; zlý tvar = `None`. Prázdny text = prázdny zoznam (poradie servera).
pub fn rozober_riadky_domova(t: &str) -> Option<Vec<(String, bool)>> {
    let mut v: Vec<(String, bool)> = Vec::new();
    for c in t.split([',', ';', '\n', '\r']).map(str::trim).filter(|c| !c.is_empty()) {
        let (id, zap) = match c.strip_prefix('!') {
            Some(id) => (id.trim(), false),
            None => (c, true),
        };
        if id.is_empty()
            || id.chars().count() > NAJDLHSIE_ID_RIADKU
            || id.chars().any(|z| z.is_whitespace() || z.is_control())
        {
            return None;
        }
        if !v.iter().any(|(x, _)| x == id) {
            v.push((id.to_string(), zap));
        }
    }
    (v.len() <= NAJVIAC_RIADKOV_DOMOVA).then_some(v)
}

/// **H215:** voľby S3 z nastavení Domova (`DOMOV/s3volby`); karta nedostupná alebo nič uložené = predvolené.
pub fn volby_s3<M: MiestoS3>(m: &M) -> VolbyS3 {
    m.otvor()
        .and_then(|o| citaj_slot(o.priecinok(), SLOT_VOLBY_S3))
        .ok()
        .flatten()
        .map(|b| VolbyS3::z_textu(&String::from_utf8_lossy(&b)))
        .unwrap_or_default()
}

/// **H215:** voľby S3 procesu Domova – prečítajú sa raz a držia v pamäti, kým ich [`zabudni_volby_s3`] nezahodí
/// (uloženie z TV, telefónu alebo PC). Bez karty predvolené.
pub fn volby_s3_domova() -> VolbyS3 {
    let mut v = VOLBY_S3.lock().unwrap_or_else(|e| e.into_inner());
    v.get_or_insert_with(|| crate::pocasie_domova::karta().map(|k| volby_s3(&k)).unwrap_or_default()).clone()
}

/// H215: voľby S3 v pamäti procesu ([`volby_s3_domova`]).
static VOLBY_S3: std::sync::Mutex<Option<VolbyS3>> = std::sync::Mutex::new(None);

/// **H215:** zahodí voľby S3 z pamäte – ďalšie použitie ich prečíta z karty.
pub fn zabudni_volby_s3() {
    *VOLBY_S3.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// **H215:** zmení voľby S3 na karte (`zmena` dostane uložené) a nové dá do pamäte procesu (aj keď karta zlyhá –
/// platí aspoň do reštartu). Vráti nové voľby.
pub fn uloz_volby_s3<M: MiestoS3>(
    m: Option<&M>,
    zmena: impl FnOnce(&mut VolbyS3),
) -> (VolbyS3, io::Result<()>) {
    let mut v = match m {
        Some(m) => volby_s3(m),
        None => volby_s3_domova(),
    };
    zmena(&mut v);
    let r = match m {
        Some(m) => {
            m.otvor().and_then(|o| zapis_slot(o.priecinok(), SLOT_VOLBY_S3, v.text().as_bytes())).map(|_| ())
        }
        None => Err(io::Error::other("karta nedostupná")),
    };
    *VOLBY_S3.lock().unwrap_or_else(|e| e.into_inner()) = Some(v.clone());
    (v, r)
}

/// Skryté skupiny IPTV z textu („Šport, Deti“ alebo po riadkoch).
pub fn rozober_skupiny(t: &str) -> Option<Vec<String>> {
    let mut v: Vec<String> = Vec::new();
    for s in t.split([',', ';', '\n', '\r']).map(str::trim).filter(|s| !s.is_empty()) {
        if s.chars().count() > NAJDLHSIA_SKUPINA || s.chars().any(char::is_control) {
            return None;
        }
        if !v.iter().any(|x| x == s) {
            v.push(s.to_string());
        }
    }
    (!v.is_empty() && v.len() <= NAJVIAC_SKUPIN).then_some(v)
}

/// **H253 (vlastník 12. 12.):** voľba IPTV „Spustiť stanicu automaticky“ uložená na karte – po otvorení Živej TV
/// hneď stanica (prvá v poradí, potom posledná pozeraná); neuložená = **zapnutá** (predvolené).
pub fn iptv_automaticky<M: MiestoS3>(m: &M) -> bool {
    m.otvor()
        .and_then(|o| citaj_slot(o.priecinok(), SLOT_AUTO_IPTV))
        .ok()
        .flatten()
        .and_then(|b| rozober_ano_nie(&String::from_utf8_lossy(&b)))
        .unwrap_or(true)
}

/// **H253:** áno/nie z textu (API, Zapisovač, karta): `ano`, `áno`, `zapnuté`, `1`, `yes` … / `nie`, `ne`,
/// `vypnuté`, `0`, `no` …; inak `None`.
pub fn rozober_ano_nie(t: &str) -> Option<bool> {
    match zjednot(t).trim() {
        "ano" | "zapnute" | "zapnuto" | "zap" | "yes" | "on" | "1" | "true" => Some(true),
        "nie" | "ne" | "vypnute" | "vypnuto" | "vyp" | "no" | "off" | "0" | "false" => Some(false),
        _ => None,
    }
}

/// **H253:** voľba „Spustiť stanicu automaticky“ procesu Domova – z karty pri každom otvorení Živej TV (jeden
/// malý slot, nie v slučke); bez karty predvolená (áno).
pub fn iptv_automaticky_domova() -> bool {
    crate::pocasie_domova::karta().map(|k| iptv_automaticky(&crate::iptv::MiestoIptv(k.0))).unwrap_or(true)
}

/// **H408 (vlastník 24. 12.: film IPTV „v najvyššej kvalite“ – „predvolene najviac FHD, voľbu 4K si zapne
/// používateľ“):** voľba IPTV „Kvalita filmov“ uložená na karte. `true` = **4K, ak je k dispozícii** (variant HLS
/// do 3840 × 2160, ak ho dekodér krabičky vie); neuložená alebo `fhd` = **Full HD** – najvyšší variant do
/// 1920 × 1080 (predvolené: krabička bez vetrania sa pri 4K hreje viac).
pub fn iptv_kvalita_4k<M: MiestoS3>(m: &M) -> bool {
    m.otvor()
        .and_then(|o| citaj_slot(o.priecinok(), SLOT_KVALITA_IPTV))
        .ok()
        .flatten()
        .and_then(|b| rozober_kvalitu(&String::from_utf8_lossy(&b)))
        .unwrap_or(false)
}

/// **H409:** zapíše voľbu „Kvalita filmov“ do slotu karty (`4k` / `fhd`) – stránka nastavení, API aj Nastavenia
/// na TV zapisujú to isté (prehrávač ho číta pri spustení filmu – [`vyber_bez_servera_domova`]).
pub fn uloz_iptv_kvalita_4k<M: MiestoS3>(m: &M, uhd: bool) -> io::Result<()> {
    m.otvor()
        .and_then(|o| zapis_slot(o.priecinok(), SLOT_KVALITA_IPTV, if uhd { b"4k" } else { b"fhd" }))
        .map(|_| ())
}

/// **H409:** voľba „Kvalita filmov“ pre Nastavenia na TV – `Some(true)` 4K, `Some(false)` Full HD (aj neuložená);
/// `None` = miesto sa nedá otvoriť (voľba by sa ani neuložila – riadok sa neukáže).
pub fn kvalita_iptv_pre_tv<M: MiestoS3>(m: &M) -> Option<bool> {
    let o = m.otvor().ok()?;
    let slot = citaj_slot(o.priecinok(), SLOT_KVALITA_IPTV).ok().flatten();
    Some(slot.and_then(|b| rozober_kvalitu(&String::from_utf8_lossy(&b))).unwrap_or(false))
}

/// **H409:** voľba „Kvalita filmov“ procesu TV (Nastavenia) z karty – pri otvorení Nastavení, nie v slučke; bez
/// karty `None`.
pub fn kvalita_iptv_domova() -> Option<bool> {
    crate::pocasie_domova::karta().and_then(|k| kvalita_iptv_pre_tv(&crate::iptv::MiestoIptv(k.0)))
}

/// **H409:** zápis voľby „Kvalita filmov“ z Nastavení na TV na kartu procesu TV.
pub fn uloz_kvalitu_iptv_domova(uhd: bool) -> io::Result<()> {
    let k = crate::pocasie_domova::karta().ok_or_else(|| io::Error::other("karta nedostupná"))?;
    uloz_iptv_kvalita_4k(&crate::iptv::MiestoIptv(k.0), uhd)
}

/// **H408:** kvalita filmov z textu (API, karta): `fhd`, `full hd`, `1080p` … = Full HD (`false`); `4k`, `uhd`,
/// `2160p` … = 4K, ak je k dispozícii (`true`); inak `None`.
pub fn rozober_kvalitu(t: &str) -> Option<bool> {
    match zjednot(t).trim() {
        "fhd" | "full hd" | "fullhd" | "1080" | "1080p" => Some(false),
        "4k" | "uhd" | "ultra hd" | "2160" | "2160p" => Some(true),
        _ => None,
    }
}

/// **H408:** čo si prehrávač bez servera (film a diel IPTV) vyberá sám, z nastavení krabičky – poradie jazykov
/// zvuku Domova (H83, ako pri živej stanici) a voľba „Kvalita filmov“ z karty (jeden malý slot pri spustení filmu,
/// nie v slučke); bez karty predvolené (cs → sk → en → pôvodný, Full HD).
pub fn vyber_bez_servera_domova() -> lyra_prud::VyberBezServera {
    lyra_prud::VyberBezServera {
        poradie_jazykov: poradie_jazykov_domova().zvuk,
        kvalita_4k: crate::pocasie_domova::karta()
            .map(|k| iptv_kvalita_4k(&crate::iptv::MiestoIptv(k.0)))
            .unwrap_or(false),
    }
}

/// Skryté skupiny IPTV uložené na karte (prázdne = žiadne).
pub fn skryte_skupiny<M: MiestoS3>(m: &M) -> Vec<String> {
    m.otvor()
        .and_then(|o| citaj_slot(o.priecinok(), SLOT_SKRYTE))
        .ok()
        .flatten()
        .map(|b| String::from_utf8_lossy(&b).lines().map(str::to_string).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

/// Názov siete Wi-Fi: 1 až 32 bajtov (IEEE 802.11 SSID), bez riadiacich znakov.
fn platna_siet(s: &str) -> bool {
    (1..=32).contains(&s.len()) && !s.chars().any(char::is_control)
}

/// Heslo WPA2: 8 až 63 znakov tlačiteľného ASCII (IEEE 802.11i, príloha H.4).
fn platne_heslo_wifi(h: &str) -> bool {
    (8..=63).contains(&h.len()) && h.bytes().all(|c| (0x20..0x7F).contains(&c))
}

/// Text `SKLENIK.TXT` so zmenenými riadkami `wifi=` a `wifi_psk=` (ostatné riadky ostanú, chýbajúce sa pridajú).
pub fn text_s_wifi(povodny: &str, siet: &str, psk: &[u8; 32]) -> String {
    let psk: String = psk.iter().map(|b| format!("{b:02x}")).collect();
    let mut o = String::with_capacity(povodny.len() + 120);
    let (mut siet_zapisana, mut psk_zapisany) = (false, false);
    for r in povodny.lines() {
        match r.trim().split_once('=').map(|(k, _)| k.trim()) {
            Some("wifi") => {
                if !siet_zapisana {
                    o += &format!("wifi={siet}\n");
                    siet_zapisana = true;
                }
            }
            Some("wifi_psk") => {
                if !psk_zapisany {
                    o += &format!("wifi_psk={psk}\n");
                    psk_zapisany = true;
                }
            }
            _ => {
                o += r;
                o.push('\n');
            }
        }
    }
    if !siet_zapisana {
        o += &format!("wifi={siet}\n");
    }
    if !psk_zapisany {
        o += &format!("wifi_psk={psk}\n");
    }
    o
}

/// **H239:** text `SKLENIK.TXT` s riadkom `kluc=hodnota` (prvý výskyt nahradený na svojom mieste – komentár nad ním
/// ostane, ďalšie výskyty preč, chýbajúci sa pridá na koniec).
pub fn text_s_klucom(povodny: &str, kluc: &str, hodnota: &str) -> String {
    let mut o = String::with_capacity(povodny.len() + 40);
    let mut zapisany = false;
    for r in povodny.lines() {
        if r.trim().split_once('=').is_some_and(|(k, _)| k.trim() == kluc) {
            if !zapisany {
                o += &format!("{kluc}={hodnota}\n");
                zapisany = true;
            }
        } else {
            o += r;
            o.push('\n');
        }
    }
    if !zapisany {
        o += &format!("{kluc}={hodnota}\n");
    }
    o
}

/// **H239 – Priestorový zvuk do TV:** voľba `zvuk_vystup=` do `SKLENIK.TXT` na 1. oddiele a zabudnutie zapamätaných
/// zlyhaní priechodu (`DOMOV/priechod` – „kým používateľ nezmení voľbu“). Nastavenia na TV, telefón alebo PC
/// a súbor na karte – rovnako.
pub fn uloz_zvuk_vystup(m: &MiestaNastaveni, volba: sklenik_karta::ZvukVystup) -> io::Result<()> {
    let t = citaj_nastavenie(&m.koren)?;
    {
        let o = m.koren.otvor()?;
        crate::nastavenia_oddiel::zapis_atomicky(
            o.priecinok(),
            SUBOR_NASTAVENIA,
            text_s_klucom(&t, "zvuk_vystup", volba.kod()).as_bytes(),
        )?;
    }
    crate::cesta_zvuku::zabudni_zlyhania(&m.domov)
}

/// Maska tajnej hodnoty: „…abcd“ (posledné 4 znaky; kratšia len „…“).
fn maska(t: &str) -> String {
    let n = t.chars().count();
    if n <= 8 { "…".into() } else { format!("…{}", t.chars().skip(n - 4).collect::<String>()) }
}

// ---------------------------------------------------------------------------------------------------------------
// sekcie (GET) a uloženie (POST)
// ---------------------------------------------------------------------------------------------------------------

/// Text `SKLENIK.TXT` z 1. oddielu (chýba = prázdny).
fn citaj_nastavenie(m: &Miesto) -> io::Result<String> {
    let o = m.otvor()?;
    let p = o.priecinok().join(SUBOR_NASTAVENIA);
    match std::fs::metadata(&p) {
        Ok(md) if md.len() > NAJVIAC_NASTAVENIE => Err(io::Error::other("priveľký súbor")),
        Ok(_) => std::fs::read(&p).map(|b| String::from_utf8_lossy(&b).into_owned()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

/// Zmena zdroja IPTV: id zdroja na nahradenie (`None` = nový), menovka, zdroj.
type ZmenaZdroja = (Option<String>, String, Zdroj);

/// Pripravené zmeny (po kontrole tvaru, pred uložením).
#[derive(Default)]
pub(crate) struct Plan {
    s3: Option<(String, StavPola)>,
    iptv: Option<(ZoznamZdrojov, ZmenaZdroja)>,
    /// `Some(None)` = odobrať
    skryte: Option<Option<Vec<String>>>,
    /// **H253:** spustiť stanicu automaticky
    iptv_auto: Option<bool>,
    /// **H408:** kvalita filmov IPTV – `true` = 4K, ak je k dispozícii; `false` = Full HD
    iptv_kvalita_4k: Option<bool>,
    pocasie: Option<MiestoPocasia>,
    /// adresa doplnku; po overení zbierka s ním (`None` = už v zbierke)
    doplnok: Option<String>,
    zbierka: Option<(Option<Zbierka>, StavPola)>,
    /// `Some(None)` = predvolené (odobrať)
    jazyky: Option<Option<PoradieJazykov>>,
    /// **H215:** nové voľby S3 (celé – uložené doplnené zadanými poliami)
    volby_s3: Option<VolbyS3>,
    wifi: Option<(String, [u8; 32])>,
    /// H89: nové nastavenia šetriča (celé – uložené doplnené zadanými poliami)
    setric: Option<orchidea_tv::nastavenia::NastaveniaSetrica>,
    /// H174, H201: vzhľad podľa obdobia
    vzhlad: Option<orchidea_tv::vzhlad_obdobia::VolbaVzhladu>,
    /// **H208:** okraje TV – `Some(None)` = automaticky podľa EDID, `Some(Some(o))` = orezanie v bodoch
    okraje: Option<Option<orchidea_vzhlad::miery::OkrajeTv>>,
    /// **H239:** priestorový zvuk do TV (`zvuk_vystup=`)
    zvuk_vystup: Option<sklenik_karta::ZvukVystup>,
}

fn chyba(id: &'static str, stav: StavPola) -> VysledokPola {
    VysledokPola { id, stav }
}

impl DalsieNastavenia {
    /// Žiadosť niečo mení v týchto sekciách?
    pub fn tyka_sa(z: &ZiadostApi) -> bool {
        POLIA.iter().chain(&[STARE_POLE_VZHLADU]).any(|id| z.hodnota(id).is_some())
            || ODOBRAT.iter().any(|id| z.odobrat(id))
    }

    /// **Sekcie** so stavom (nikdy heslo ani celá tajná hodnota).
    pub fn sekcie(&self, j: Jazyk) -> Vec<SekciaApi> {
        let m = &self.miesta;
        let pole = |id: &'static str, nazov: String, popis: String, druh: DruhPola, zadane: bool| PoleApi {
            id,
            nazov,
            popis,
            druh,
            zadane,
            maska: None,
            odobrat: None,
        };
        // S3
        let s3 = crate::s3::adresa_servera(&m.s3).ok().flatten();
        // IPTV
        let zdroje =
            ZoznamZdrojov::nacitaj(&mut crate::iptv::UlozenieIptv(m.iptv.clone())).unwrap_or_default();
        let xtream = zdroje.zdroje.iter().find_map(|z| match &z.zdroj {
            Zdroj::Xtream { meno, heslo, .. } => Some((meno.clone(), heslo.clone())),
            Zdroj::M3u { .. } => None,
        });
        let epg = zdroje.zdroje.iter().any(|z| matches!(&z.zdroj, Zdroj::M3u { epg: Some(_), .. }));
        let skryte = skryte_skupiny(&m.iptv);
        // H253: spustiť stanicu automaticky
        let auto = iptv_automaticky(&m.iptv);
        let auto_ulozene =
            m.iptv.otvor().and_then(|o| citaj_slot(o.priecinok(), SLOT_AUTO_IPTV)).ok().flatten().is_some();
        // H408: kvalita filmov (predvolené Full HD)
        let kvalita_4k = iptv_kvalita_4k(&m.iptv);
        let kvalita_ulozena = m
            .iptv
            .otvor()
            .and_then(|o| citaj_slot(o.priecinok(), SLOT_KVALITA_IPTV))
            .ok()
            .flatten()
            .is_some();
        // počasie, doplnky, jazyky, Wi-Fi
        let pocasie = crate::pocasie_domova::citaj(&m.domov).ok().flatten();
        let doplnkov = Zbierka::nacitaj(&mut crate::doplnky::SuborDoplnkov::nove(m.doplnky.clone()))
            .map(|z| z.len())
            .unwrap_or(0);
        let jazyky = poradie_jazykov(&m.domov);
        // H215: voľby S3 (verzia filmu, seriály, riadky Domova)
        let volby_s3 = volby_s3(&m.domov);
        let nastavenie = citaj_nastavenie(&m.koren)
            .map(|t| sklenik_karta::NastavenieZariadenia::z_textu(&t).0)
            .unwrap_or_default();
        let prazdne = t3(j, "Prázdné = ponechat.", "Prázdne = ponechať.", "Empty = keep.");
        // H89: šetrič obrazovky (uložený, inak predvolený)
        let ulozene_tv = crate::nastavenia_tv::citaj(&m.domov).ok();
        let setric = ulozene_tv.as_ref().and_then(|n| n.setric);
        // H174, H201: vzhľad podľa obdobia (uložený, inak Automaticky)
        let vzhlad = ulozene_tv.as_ref().and_then(|n| n.vzhlad);
        let okraje = ulozene_tv.as_ref().and_then(|n| n.okraje_tv);
        vec![
            SekciaApi {
                id: "s3",
                nazov: t3(j, "Domácí server S3", "Domáci server S3", "Home server S3"),
                popis: t3(
                    j,
                    "Adresa domácího serveru S3. Spárování kódem proběhne potom na televizoru (S3 ukáže kód).",
                    "Adresa domáceho servera S3. Spárovanie kódom prebehne potom na televízore (S3 ukáže kód).",
                    "Address of the home S3 server. Pairing with a code then happens on the TV (S3 shows the code).",
                ),
                polia: vec![
                    pole(
                        "s3_adresa",
                        t3(j, "Adresa serveru", "Adresa servera", "Server address"),
                        format!(
                            "{} {prazdne}",
                            t3(
                                j,
                                "Např. 192.168.1.10:8096 (http:// netřeba). Jiný server = nové spárování.",
                                "Napr. 192.168.1.10:8096 (http:// netreba). Iný server = nové spárovanie.",
                                "E.g. 192.168.1.10:8096 (http:// optional). Another server = new pairing.",
                            )
                        ),
                        DruhPola::Adresa,
                        s3.is_some(),
                    ),
                    // H215: verzia filmu, seriály, riadky Domova S3 (predvolene inteligentne)
                    PoleApi {
                        maska: Some(volby_s3.verzia().kod().to_string()),
                        ..pole(
                            "s3_verzia",
                            t3(j, "Verze filmu", "Verzia filmu", "Film version"),
                            t3(
                                j,
                                "inteligentna (výchozí: dabing CZ, SK, pak FHD, HD, nižší, 4K), fhd, hd nebo 4k.",
                                "inteligentna (predvolené: dabing CZ, SK, potom FHD, HD, nižšia, 4K), fhd, hd alebo 4k.",
                                "inteligentna (default: CZ, SK dub, then FHD, HD, lower, 4K), fhd, hd or 4k.",
                            ),
                            DruhPola::Text,
                            volby_s3.verzia.is_some(),
                        )
                    },
                    PoleApi {
                        maska: Some(volby_s3.serialy().kod().to_string()),
                        ..pole(
                            "s3_serialy",
                            t3(j, "Seriály", "Seriály", "Series"),
                            t3(
                                j,
                                "inteligentne (výchozí: další díl sám po 10 s, zvuk a titulky jako minule, po 5 dílech \
                                 otázka), bez_prestavky (i celou noc) nebo vypnute.",
                                "inteligentne (predvolené: ďalší diel sám po 10 s, zvuk a titulky ako minule, po 5 \
                                 dieloch otázka), bez_prestavky (aj celú noc) alebo vypnute.",
                                "inteligentne (default: next episode after 10 s, audio and subtitles as last time, asks \
                                 after 5 episodes), bez_prestavky (all night long) or vypnute.",
                            ),
                            DruhPola::Text,
                            volby_s3.serialy.is_some(),
                        )
                    },
                    PoleApi {
                        maska: volby_s3.domov_riadky.as_deref().map(text_riadkov_domova),
                        ..pole(
                            "s3_domov_riadky",
                            t3(j, "Řádky Domova S3", "Riadky Domova S3", "S3 Home rows"),
                            t3(
                                j,
                                "Id řádků v pořadí, čárkou; ! = vypnutý (např. continue,!recent). Prázdné = jako server.",
                                "Id riadkov v poradí, čiarkou; ! = vypnutý (napr. continue,!recent). Prázdne = ako server.",
                                "Row ids in order, comma separated; ! = off (e.g. continue,!recent). Empty = as server.",
                            ),
                            DruhPola::Text,
                            volby_s3.domov_riadky.is_some(),
                        )
                    },
                    // H238: stĺpce Moje zoznamy
                    PoleApi {
                        maska: Some(volby_s3.stlpce_zoznamov().kod().to_string()),
                        ..pole(
                            "s3_zoznamy_stlpce",
                            t3(j, "Moje seznamy – sloupce", "Moje zoznamy – stĺpce", "My lists – columns"),
                            t3(j, "3 (výchozí) nebo 4.", "3 (predvolené) alebo 4.", "3 (default) or 4."),
                            DruhPola::Text,
                            volby_s3.stlpce_zoznamov.is_some(),
                        )
                    },
                ],
            },
            SekciaApi {
                id: "iptv",
                nazov: t3(j, "IPTV (Xtream nebo M3U)", "IPTV (Xtream alebo M3U)", "IPTV (Xtream or M3U)"),
                popis: t3(
                    j,
                    "Xtream: server, uživatel a heslo. M3U: jen adresa seznamu (a případně XMLTV). Stejný server = změna, jiný = nový zdroj.",
                    "Xtream: server, používateľ a heslo. M3U: len adresa zoznamu (a prípadne XMLTV). Ten istý server = zmena, iný = nový zdroj.",
                    "Xtream: server, user and password. M3U: only the list address (and XMLTV if any). Same server = change, another = new source.",
                ),
                polia: vec![
                    pole(
                        "iptv_adresa",
                        t3(j, "Server nebo M3U", "Server alebo M3U", "Server or M3U"),
                        t3(
                            j,
                            "Adresa serveru Xtream nebo seznamu M3U.",
                            "Adresa servera Xtream alebo zoznamu M3U.",
                            "Xtream server or M3U list address.",
                        ),
                        DruhPola::Tajne,
                        !zdroje.zdroje.is_empty(),
                    ),
                    PoleApi {
                        maska: xtream.as_ref().map(|(m, _)| maska(m)),
                        ..pole(
                            "iptv_meno",
                            t3(j, "Uživatel (Xtream)", "Používateľ (Xtream)", "User (Xtream)"),
                            t3(j, "Jen u Xtream.", "Len pri Xtream.", "Xtream only."),
                            DruhPola::Text,
                            xtream.is_some(),
                        )
                    },
                    PoleApi {
                        maska: xtream.as_ref().map(|(_, h)| maska(h)),
                        ..pole(
                            "iptv_heslo",
                            t3(j, "Heslo (Xtream)", "Heslo (Xtream)", "Password (Xtream)"),
                            t3(j, "Jen u Xtream.", "Len pri Xtream.", "Xtream only."),
                            DruhPola::Tajne,
                            xtream.is_some(),
                        )
                    },
                    pole(
                        "iptv_xmltv",
                        t3(j, "Program XMLTV", "Program XMLTV", "XMLTV guide"),
                        t3(
                            j,
                            "Adresa programu – jen u M3U (Xtream má program ze serveru). Nepovinné.",
                            "Adresa programu – len pri M3U (Xtream má program zo servera). Nepovinné.",
                            "Guide address – M3U only (Xtream has its own guide). Optional.",
                        ),
                        DruhPola::Tajne,
                        epg,
                    ),
                    PoleApi {
                        maska: (!skryte.is_empty()).then(|| skryte.join(", ")),
                        odobrat: Some("iptv_skryte"),
                        ..pole(
                            "iptv_skryte",
                            t3(j, "Skryté skupiny", "Skryté skupiny", "Hidden groups"),
                            t3(
                                j,
                                "Skupiny oddělené čárkou (uloží se; skrývání v seznamu stanic přijde v další verzi).",
                                "Skupiny oddelené čiarkou (uloží sa; skrývanie v zozname staníc príde v ďalšej verzii).",
                                "Groups separated by commas (saved; hiding in the channel list comes in a later version).",
                            ),
                            DruhPola::Text,
                            !skryte.is_empty(),
                        )
                    },
                    // H253: spustiť stanicu automaticky (predvolené áno)
                    PoleApi {
                        maska: Some(if auto { "ano" } else { "nie" }.to_string()),
                        ..pole(
                            "iptv_auto",
                            t3(
                                j,
                                "Spustit stanici automaticky",
                                "Spustiť stanicu automaticky",
                                "Start channel automatically",
                            ),
                            t3(
                                j,
                                "ano (výchozí) – Živá TV hned pustí poslední sledovanou stanici (poprvé první); ne – \
                                 otevře se seznam stanic.",
                                "áno (predvolené) – Živá TV hneď pustí poslednú pozeranú stanicu (prvýkrát prvú); \
                                 nie – otvorí sa zoznam staníc.",
                                "yes (default) – Live TV starts the last watched channel at once (the first one the \
                                 first time); no – the channel list opens.",
                            ),
                            DruhPola::Text,
                            auto_ulozene,
                        )
                    },
                    // H408: kvalita filmov – Full HD (predvolené) alebo 4K, ak je k dispozícii
                    PoleApi {
                        maska: Some(if kvalita_4k { "4k" } else { "fhd" }.to_string()),
                        ..pole(
                            "iptv_kvalita_filmov",
                            t3(j, "Kvalita filmů", "Kvalita filmov", "Movie quality"),
                            t3(
                                j,
                                "fhd (výchozí) – filmy a díly IPTV v nejvyšší kvalitě do Full HD; 4k – 4K, je-li \
                                 k dispozici a krabička ho umí (víc se zahřívá).",
                                "fhd (predvolené) – filmy a diely IPTV v najvyššej kvalite do Full HD; 4k – 4K, ak \
                                 je k dispozícii a krabička ho vie (viac sa zahrieva).",
                                "fhd (default) – IPTV movies and episodes in the best quality up to Full HD; 4k – \
                                 4K when available and the box can decode it (it runs warmer).",
                            ),
                            DruhPola::Text,
                            kvalita_ulozena,
                        )
                    },
                ],
            },
            SekciaApi {
                id: "pocasie",
                nazov: t3(j, "Počasí na Domově", "Počasie na Domove", "Weather on Home"),
                popis: t3(
                    j,
                    "Obec pro počasí (Slovensko a Česko). Je-li obec vícekrát, připište kraj: „Nová Ves, Košický“.",
                    "Obec pre počasie (Slovensko a Česko). Ak je obec viackrát, pripíšte kraj: „Nová Ves, Košický“.",
                    "Town for the weather (Slovakia and Czechia). If the name is ambiguous, add the region: “Nová Ves, Košický”.",
                ),
                polia: vec![PoleApi {
                    maska: match &pocasie {
                        Some(VolbaPocasia::Miesto(p)) => Some(p.obec.clone()),
                        _ => None,
                    },
                    ..pole(
                        "pocasie_obec",
                        t3(j, "Obec", "Obec", "Town"),
                        t3(j, "Např. Brno nebo Žilina.", "Napr. Žilina alebo Brno.", "E.g. Brno or Žilina."),
                        DruhPola::Text,
                        matches!(pocasie, Some(VolbaPocasia::Miesto(_))),
                    )
                }],
            },
            SekciaApi {
                id: "doplnky",
                nazov: t3(j, "Doplňky LÝRY", "Doplnky LÝRY", "LÝRA add-ons"),
                popis: t3(
                    j,
                    "Adresa doplňku (…/manifest.json) se přidá do sbírky. Adresa může obsahovat osobní token – je skrytá.",
                    "Adresa doplnku (…/manifest.json) sa pridá do zbierky. Adresa môže obsahovať osobný token – je skrytá.",
                    "The add-on address (…/manifest.json) is added to the collection. It may contain a personal token – it is hidden.",
                ),
                polia: vec![PoleApi {
                    maska: (doplnkov > 0).then(|| format!("{doplnkov}×")),
                    ..pole(
                        "doplnok_adresa",
                        t3(j, "Adresa doplňku", "Adresa doplnku", "Add-on address"),
                        "https://…/manifest.json".into(),
                        DruhPola::Tajne,
                        doplnkov > 0,
                    )
                }],
            },
            SekciaApi {
                id: "jazyky",
                nazov: t3(
                    j,
                    "Jazyky zvuku a titulků",
                    "Jazyky zvuku a titulkov",
                    "Audio and subtitle languages",
                ),
                popis: format!(
                    "{} {}",
                    t3(
                        j,
                        "Pořadí jazyků, např. cs, sk, en, původní. Výchozí:",
                        "Poradie jazykov, napr. cs, sk, en, pôvodný. Predvolené:",
                        "Language order, e.g. cs, sk, en, original. Default:",
                    ),
                    jazyky_na_obrazovku(j, &PoradieJazykov::default().zvuk)
                ),
                polia: vec![
                    PoleApi {
                        maska: Some(jazyky_na_obrazovku(j, &jazyky.zvuk)),
                        ..pole(
                            "jazyky_zvuku",
                            t3(j, "Zvuk", "Zvuk", "Audio"),
                            prazdne.clone(),
                            DruhPola::Text,
                            jazyky.ulozene,
                        )
                    },
                    PoleApi {
                        maska: Some(jazyky_na_obrazovku(j, &jazyky.titulky)),
                        ..pole(
                            "jazyky_titulkov",
                            t3(j, "Titulky", "Titulky", "Subtitles"),
                            prazdne.clone(),
                            DruhPola::Text,
                            jazyky.ulozene,
                        )
                    },
                    // H193: Inteligentný výber (predvolený) alebo podľa nastavení S3
                    PoleApi {
                        maska: Some(vyber_na_obrazovku(j, jazyky.inteligentny().0)),
                        ..pole(
                            "vyber_zvuku",
                            t3(j, "Výběr zvuku", "Výber zvuku", "Audio choice"),
                            popis_vyberu(j, true),
                            DruhPola::Text,
                            jazyky.inteligentny_zvuk.is_some(),
                        )
                    },
                    PoleApi {
                        maska: Some(vyber_na_obrazovku(j, jazyky.inteligentny().1)),
                        ..pole(
                            "vyber_titulkov",
                            t3(j, "Výběr titulků", "Výber titulkov", "Subtitle choice"),
                            popis_vyberu(j, false),
                            DruhPola::Text,
                            jazyky.inteligentne_titulky.is_some(),
                        )
                    },
                ],
            },
            SekciaApi {
                id: "wifi",
                nazov: "Wi-Fi".into(),
                popis: t3(
                    j,
                    "Domácí síť Wi-Fi – platí od dalšího startu krabičky; spojení se pak může přerušit. Heslo se neukládá (jen klíč WPA).",
                    "Domáca sieť Wi-Fi – platí od ďalšieho štartu krabičky; spojenie sa potom môže prerušiť. Heslo sa neukladá (len kľúč WPA).",
                    "Home Wi-Fi network – applies from the next start of the box; the connection may then drop. The password is not stored (only the WPA key).",
                ),
                polia: vec![
                    PoleApi {
                        maska: nastavenie.wifi.clone(),
                        ..pole(
                            "wifi",
                            t3(j, "Síť Wi-Fi", "Sieť Wi-Fi", "Wi-Fi network"),
                            t3(j, "Název sítě.", "Názov siete.", "Network name."),
                            DruhPola::Text,
                            nastavenie.wifi.is_some(),
                        )
                    },
                    pole(
                        "wifi_heslo",
                        t3(j, "Heslo Wi-Fi", "Heslo Wi-Fi", "Wi-Fi password"),
                        t3(j, "8 až 63 znaků.", "8 až 63 znakov.", "8 to 63 characters."),
                        DruhPola::Tajne,
                        nastavenie.wifi_psk.is_some(),
                    ),
                ],
            },
            sekcia_setrica(j, setric),
            sekcia_vzhladu(j, vzhlad, okraje),
            sekcia_zvuku(j, nastavenie.zvuk_vystup),
        ]
    }

    /// 1. **Tvar** všetkých polí (bez siete); chyba = nič sa neuloží.
    pub(crate) fn priprav(&self, z: &ZiadostApi) -> Result<Plan, Vec<VysledokPola>> {
        let mut p = Plan::default();
        let mut e = Vec::new();
        let m = &self.miesta;
        // S3
        if let Some(a) = z.hodnota("s3_adresa") {
            match crate::s3::over_adresu(a) {
                Ok(a) => p.s3 = Some((a, StavPola::Ulozene)),
                Err(_) => e.push(chyba("s3_adresa", StavPola::ZlyTvar)),
            }
        }
        // IPTV – zdroj
        if ["iptv_adresa", "iptv_meno", "iptv_heslo", "iptv_xmltv"].iter().any(|id| z.hodnota(id).is_some()) {
            match ZoznamZdrojov::nacitaj(&mut crate::iptv::UlozenieIptv(m.iptv.clone())) {
                Ok(zoznam) => match zmena_zdroja(&zoznam, z) {
                    Ok(x) => p.iptv = Some((zoznam, x)),
                    Err(v) => e.push(v),
                },
                Err(_) => e.push(chyba("iptv", StavPola::ChybaUlozenia)),
            }
        }
        // H253: spustiť stanicu automaticky
        if let Some(t) = z.hodnota("iptv_auto") {
            match rozober_ano_nie(t) {
                Some(b) => p.iptv_auto = Some(b),
                None => e.push(chyba("iptv_auto", StavPola::ZlyTvar)),
            }
        }
        // H408: kvalita filmov IPTV
        if let Some(t) = z.hodnota("iptv_kvalita_filmov") {
            match rozober_kvalitu(t) {
                Some(b) => p.iptv_kvalita_4k = Some(b),
                None => e.push(chyba("iptv_kvalita_filmov", StavPola::ZlyTvar)),
            }
        }
        if z.odobrat("iptv_skryte") {
            p.skryte = Some(None);
        } else if let Some(t) = z.hodnota("iptv_skryte") {
            match rozober_skupiny(t) {
                Some(v) => p.skryte = Some(Some(v)),
                None => e.push(chyba("iptv_skryte", StavPola::ZlyTvar)),
            }
        }
        // počasie (miestny zoznam – overenie bez siete)
        if let Some(t) = z.hodnota("pocasie_obec") {
            match najdi_obec(t, self.krajina) {
                Obec::Najdena { kraj, obec, sirka, dlzka } => {
                    match MiestoPocasia::nove(&kraj, &obec, sirka, dlzka) {
                        Some(mp) => p.pocasie = Some(mp),
                        None => e.push(chyba("pocasie_obec", StavPola::Nenajdene)),
                    }
                }
                Obec::Nenajdena => e.push(chyba("pocasie_obec", StavPola::Nenajdene)),
                Obec::Viacznacna => e.push(chyba("pocasie_obec", StavPola::Viacznacne)),
            }
        }
        // doplnky
        if let Some(a) = z.hodnota("doplnok_adresa") {
            match AdresaDoplnku::rozober(a) {
                Ok(_) => p.doplnok = Some(a.to_string()),
                Err(_) => e.push(chyba("doplnok_adresa", StavPola::ZlyTvar)),
            }
        }
        // jazyky
        if z.odobrat("jazyky") {
            p.jazyky = Some(None);
        } else if ["jazyky_zvuku", "jazyky_titulkov", "vyber_zvuku", "vyber_titulkov"]
            .iter()
            .any(|id| z.hodnota(id).is_some())
        {
            let mut j = poradie_jazykov(&m.domov);
            for (id, ciel) in [("jazyky_zvuku", &mut j.zvuk), ("jazyky_titulkov", &mut j.titulky)] {
                if let Some(t) = z.hodnota(id) {
                    match rozober_jazyky(t) {
                        Some(v) => *ciel = v,
                        None => e.push(chyba(id, StavPola::ZlyTvar)),
                    }
                }
            }
            // H193: Inteligentný výber alebo podľa nastavení S3
            for (id, ciel) in
                [("vyber_zvuku", &mut j.inteligentny_zvuk), ("vyber_titulkov", &mut j.inteligentne_titulky)]
            {
                if let Some(t) = z.hodnota(id) {
                    match rozober_vyber(t) {
                        Some(v) => *ciel = Some(v),
                        None => e.push(chyba(id, StavPola::ZlyTvar)),
                    }
                }
            }
            j.ulozene = true;
            p.jazyky = Some(Some(j));
        }
        // H215: voľby S3 – verzia filmu, seriály, riadky Domova S3
        if ["s3_verzia", "s3_serialy", "s3_domov_riadky", "s3_zoznamy_stlpce"]
            .iter()
            .any(|id| z.hodnota(id).is_some())
        {
            let mut v = volby_s3(&m.domov);
            if let Some(t) = z.hodnota("s3_verzia") {
                match orchidea_tv::s3::VolbaVerzie::z_kodu(t) {
                    Some(x) => v.verzia = Some(x),
                    None => e.push(chyba("s3_verzia", StavPola::ZlyTvar)),
                }
            }
            if let Some(t) = z.hodnota("s3_serialy") {
                match orchidea_tv::s3::VolbaSerialov::z_kodu(t) {
                    Some(x) => v.serialy = Some(x),
                    None => e.push(chyba("s3_serialy", StavPola::ZlyTvar)),
                }
            }
            if let Some(t) = z.hodnota("s3_domov_riadky") {
                match rozober_riadky_domova(t) {
                    Some(x) => v.domov_riadky = Some(x),
                    None => e.push(chyba("s3_domov_riadky", StavPola::ZlyTvar)),
                }
            }
            // H238: stĺpce Moje zoznamy
            if let Some(t) = z.hodnota("s3_zoznamy_stlpce") {
                match orchidea_tv::s3::StlpceZoznamov::z_kodu(t) {
                    Some(x) => v.stlpce_zoznamov = Some(x),
                    None => e.push(chyba("s3_zoznamy_stlpce", StavPola::ZlyTvar)),
                }
            }
            p.volby_s3 = Some(v);
        }
        // Wi-Fi: názov siete a heslo → kľúč WPA (heslo sa nikam neukladá)
        if z.hodnota("wifi").is_some() || z.hodnota("wifi_heslo").is_some() {
            let ulozena = citaj_nastavenie(&m.koren)
                .ok()
                .and_then(|t| sklenik_karta::NastavenieZariadenia::z_textu(&t).0.wifi);
            let siet = z.hodnota("wifi").map(str::to_string).or(ulozena);
            match (siet, z.hodnota("wifi_heslo")) {
                (None, _) => e.push(chyba("wifi", StavPola::Chybajuce)),
                (Some(s), _) if !platna_siet(&s) => e.push(chyba("wifi", StavPola::ZlyTvar)),
                (Some(_), None) => e.push(chyba("wifi_heslo", StavPola::Chybajuce)),
                (Some(_), Some(h)) if !platne_heslo_wifi(h) => e.push(chyba("wifi_heslo", StavPola::ZlyTvar)),
                (Some(s), Some(h)) => {
                    let psk = sklenik_karta::wpa_psk(h, &s);
                    p.wifi = Some((s, psk));
                }
            }
        }
        // H89: šetrič – uložené voľby doplnené zadanými (len voľby obrazovky TV)
        if POLIA_SETRICA.iter().any(|id| z.hodnota(id).is_some()) {
            let mut s = crate::nastavenia_tv::citaj(&m.domov).ok().and_then(|n| n.setric).unwrap_or_default();
            for id in POLIA_SETRICA {
                if let Some(h) = z.hodnota(id)
                    && !crate::nastavenia_tv::zmen_setric(&mut s, id, h)
                {
                    e.push(chyba(id, StavPola::ZlyTvar));
                }
            }
            p.setric = Some(s);
        }
        // H174, H201: vzhľad podľa obdobia (aj s diakritikou, anglicky); staré pole H174 (vzdy, nikdy) sa prevedie
        use orchidea_tv::vzhlad_obdobia::VolbaVzhladu;
        if let Some(h) = z.hodnota("vzhlad_obdobia") {
            match VolbaVzhladu::z_kodu(h) {
                Some(v) => p.vzhlad = Some(v),
                None => e.push(chyba("vzhlad_obdobia", StavPola::ZlyTvar)),
            }
        } else if let Some(h) = z.hodnota(STARE_POLE_VZHLADU) {
            match VolbaVzhladu::zo_starej_volby(h) {
                Some(v) => p.vzhlad = Some(v),
                None => e.push(chyba(STARE_POLE_VZHLADU, StavPola::ZlyTvar)),
            }
        }
        // H208: okraje TV (`auto` alebo `x,y` v bodoch)
        if let Some(h) = z.hodnota("okraje_tv") {
            match crate::nastavenia_tv::okraje_z_textu(h) {
                Some(o) => p.okraje = Some(o),
                None => e.push(chyba("okraje_tv", StavPola::ZlyTvar)),
            }
        }
        // H239: priestorový zvuk do TV (automaticky, stereo, priechod_vypnuty; aj „len stereo“)
        if let Some(h) = z.hodnota("zvuk_vystup") {
            match zvuk_vystup_z_textu(h) {
                Some(v) => p.zvuk_vystup = Some(v),
                None => e.push(chyba("zvuk_vystup", StavPola::ZlyTvar)),
            }
        }
        if e.is_empty() { Ok(p) } else { Err(e) }
    }

    /// 2. **Overenie** cez sieť (S3 `/health`, manifest doplnku) – nič sa ešte neukladá; odmietnuté = chyba.
    pub(crate) fn over(&mut self, p: &mut Plan) -> Result<(), Vec<VysledokPola>> {
        let mut e = Vec::new();
        if let Some((a, stav)) = &mut p.s3 {
            let ulozena = crate::s3::adresa_servera(&self.miesta.s3).ok().flatten();
            // tá istá adresa, alebo zo súboru (overí ju Domov po štarte) – bez otázky
            *stav = if ulozena.as_deref() == Some(a.as_str()) || self.zo_suboru {
                StavPola::UlozeneBezOverenia
            } else {
                match (self.over_s3)(a) {
                    Some(true) => StavPola::Ulozene,
                    Some(false) => StavPola::Neplatne,
                    // nevedno: bez uloženého servera sa uloží (Domov ju po štarte skúsi), iný spárovaný server sa
                    // pre neoverenú adresu nezahodí
                    None if ulozena.is_none() => StavPola::UlozeneNeoverene,
                    None => StavPola::Nedostupne,
                }
            };
            if !stav.ok() {
                e.push(chyba("s3_adresa", *stav));
            }
        }
        if let Some(a) = &p.doplnok {
            let mut u = crate::doplnky::SuborDoplnkov::nove(self.miesta.doplnky.clone());
            match Zbierka::nacitaj(&mut u) {
                Err(_) => e.push(chyba("doplnok_adresa", StavPola::ChybaUlozenia)),
                Ok(z) if AdresaDoplnku::rozober(a).is_ok_and(|x| z.najdi(&x).is_some()) => {
                    p.zbierka = Some((None, StavPola::UlozeneBezOverenia))
                }
                Ok(mut z) => match (self.pridaj_doplnok)(&mut z, a) {
                    Ok(()) => p.zbierka = Some((Some(z), StavPola::Ulozene)),
                    Err(s) => e.push(chyba("doplnok_adresa", s)),
                },
            }
        }
        if e.is_empty() { Ok(()) } else { Err(e) }
    }

    /// 3. **Uloženie** (po poliach; chyba karty pri jednom poli nezastaví ostatné).
    pub(crate) fn zapis(&self, p: Plan) -> Vec<VysledokPola> {
        let m = &self.miesta;
        let mut v = Vec::new();
        let vysledok = |r: io::Result<()>, ok: StavPola| if r.is_ok() { ok } else { StavPola::ChybaUlozenia };
        if let Some((a, stav)) = p.s3 {
            let ulozena = crate::s3::adresa_servera(&m.s3).ok().flatten();
            let r = if ulozena.as_deref() == Some(a.as_str()) {
                Ok(())
            } else {
                // iný server = staré tokeny a párovanie preč (ako zadanie na TV)
                (if ulozena.is_some() { crate::s3::zabudni(&m.s3) } else { Ok(()) })
                    .and_then(|_| crate::s3::uloz_adresu_servera(&m.s3, &a))
            };
            v.push(chyba("s3_adresa", vysledok(r, stav)));
        }
        if let Some((mut zoznam, (id, menovka, zdroj))) = p.iptv {
            let r = match id.and_then(|id| zoznam.zdroje.iter_mut().find(|z| z.id == id)) {
                Some(z) => {
                    z.zdroj = zdroj;
                    Ok(())
                }
                None => zoznam.pridaj(&menovka, zdroj).map(|_| ()),
            };
            let r = r
                .and_then(|_| zoznam.uloz(&mut crate::iptv::UlozenieIptv(m.iptv.clone())))
                .map_err(|_| io::Error::other("IPTV"));
            v.push(chyba("iptv", vysledok(r, StavPola::UlozeneBezOverenia)));
        }
        if let Some(s) = p.skryte {
            let r = m.iptv.otvor().and_then(|o| match &s {
                Some(s) => zapis_slot(o.priecinok(), SLOT_SKRYTE, s.join("\n").as_bytes()).map(|_| ()),
                None => zmaz_slot(o.priecinok(), SLOT_SKRYTE),
            });
            let ok = if s.is_some() { StavPola::UlozeneBezOverenia } else { StavPola::Odobrate };
            v.push(chyba("iptv_skryte", vysledok(r, ok)));
        }
        if let Some(b) = p.iptv_auto {
            let r = m
                .iptv
                .otvor()
                .and_then(|o| zapis_slot(o.priecinok(), SLOT_AUTO_IPTV, if b { b"ano" } else { b"nie" }))
                .map(|_| ());
            v.push(chyba("iptv_auto", vysledok(r, StavPola::Ulozene)));
        }
        if let Some(b) = p.iptv_kvalita_4k {
            let r = uloz_iptv_kvalita_4k(&m.iptv, b);
            v.push(chyba("iptv_kvalita_filmov", vysledok(r, StavPola::Ulozene)));
        }
        if let Some(mp) = p.pocasie {
            let r = crate::pocasie_domova::uloz(&m.domov, &VolbaPocasia::Miesto(mp));
            v.push(chyba("pocasie_obec", vysledok(r, StavPola::Ulozene)));
        }
        if let Some((z, stav)) = p.zbierka {
            let r = match z {
                Some(z) => z
                    .uloz(&mut crate::doplnky::SuborDoplnkov::nove(m.doplnky.clone()))
                    .map_err(|_| io::Error::other("doplnky")),
                None => Ok(()),
            };
            v.push(chyba("doplnok_adresa", vysledok(r, stav)));
        }
        if let Some(j) = p.jazyky {
            let r = m.domov.otvor().and_then(|o| match &j {
                Some(j) => zapis_slot(o.priecinok(), SLOT_JAZYKY, j.text().as_bytes()).map(|_| ()),
                None => zmaz_slot(o.priecinok(), SLOT_JAZYKY),
            });
            let ok = if j.is_some() { StavPola::UlozeneBezOverenia } else { StavPola::Odobrate };
            v.push(chyba("jazyky", vysledok(r, ok)));
        }
        // H215: voľby S3 na kartu; proces Domova ich prečíta znova
        if let Some(x) = p.volby_s3 {
            let r =
                m.domov.otvor().and_then(|o| zapis_slot(o.priecinok(), SLOT_VOLBY_S3, x.text().as_bytes()));
            if r.is_ok() {
                zabudni_volby_s3();
                println!(
                    "TV nastavenia: S3 verzia {}, seriály {}, riadky Domova {} (z telefónu alebo PC)",
                    x.verzia().kod(),
                    x.serialy().kod(),
                    x.domov_riadky.as_ref().map_or(0, Vec::len)
                );
            }
            v.push(chyba("s3_volby", vysledok(r.map(|_| ()), StavPola::UlozeneBezOverenia)));
        }
        if let Some((s, psk)) = p.wifi {
            let r = citaj_nastavenie(&m.koren).and_then(|t| {
                let o = m.koren.otvor()?;
                crate::nastavenia_oddiel::zapis_atomicky(
                    o.priecinok(),
                    SUBOR_NASTAVENIA,
                    text_s_wifi(&t, &s, &psk).as_bytes(),
                )
            });
            v.push(chyba("wifi", vysledok(r, StavPola::UlozeneBezOverenia)));
        }
        if let Some(s) = p.setric {
            let r = crate::nastavenia_tv::uloz_setric(&m.domov, s);
            if r.is_ok() {
                println!("TV nastavenia: {} (z telefónu alebo PC)", crate::nastavenia_tv::popis_setrica(&s));
            }
            v.push(chyba("setric", vysledok(r, StavPola::UlozeneBezOverenia)));
        }
        if let Some(x) = p.vzhlad {
            let r = crate::nastavenia_tv::uloz_vzhlad(&m.domov, x);
            if r.is_ok() {
                println!("TV nastavenia: vzhľad {} (z telefónu alebo PC)", x.kod());
            }
            v.push(chyba("vzhlad_obdobia", vysledok(r, StavPola::UlozeneBezOverenia)));
        }
        if let Some(x) = p.zvuk_vystup {
            let r = uloz_zvuk_vystup(m, x);
            if r.is_ok() {
                println!(
                    "TV nastavenia: priestorový zvuk do TV zvuk_vystup={} (z telefónu alebo PC)",
                    x.kod()
                );
            }
            v.push(chyba("zvuk_vystup", vysledok(r, StavPola::UlozeneBezOverenia)));
        }
        if let Some(o) = p.okraje {
            let r = crate::nastavenia_tv::uloz_okraje(&m.domov, o);
            if r.is_ok() {
                let kod = o.map_or("automaticky".to_string(), |x| x.kod());
                println!("TV nastavenia: okraje TV {kod} (z telefónu alebo PC)");
            }
            v.push(chyba("okraje_tv", vysledok(r, StavPola::UlozeneBezOverenia)));
        }
        v
    }

    /// **Celé uloženie** (tvar → overenie → zápis); pri `Err` sa nič neuložilo. V prevádzke to isté robí
    /// [`NastaveniaKrabicky`] (s tokenmi medzi overením a zápisom) a súbor na karte.
    #[cfg(test)]
    pub fn uloz(&mut self, z: &ZiadostApi) -> Result<Vec<VysledokPola>, Vec<VysledokPola>> {
        let mut p = self.priprav(z)?;
        self.over(&mut p)?;
        Ok(self.zapis(p))
    }
}

/// **H89:** sekcia šetriča obrazovky – rodinný album (fotky z karty `ORCHIDEA/ALBUM/`); maska = terajšia voľba.
fn sekcia_setrica(j: Jazyk, ulozene: Option<orchidea_tv::nastavenia::NastaveniaSetrica>) -> SekciaApi {
    use crate::nastavenia_tv::{kod_ano_nie, kod_druhu_setrica};
    let s = ulozene.unwrap_or_default();
    let zadane = ulozene.is_some();
    let pole = |id: &'static str, nazov: String, popis: String, maska: String| PoleApi {
        id,
        nazov,
        popis,
        druh: DruhPola::Text,
        zadane,
        maska: Some(maska),
        odobrat: None,
    };
    SekciaApi {
        id: "setric",
        nazov: t3(j, "Spořič obrazovky", "Šetrič obrazovky", "Screen saver"),
        popis: t3(
            j,
            "Rodinné album: fotky (JPEG, PNG) ze složky ORCHIDEA/ALBUM/ na 2. oddílu karty místo černé obrazovky. Prázdné = ponechat.",
            "Rodinný album: fotky (JPEG, PNG) z priečinka ORCHIDEA/ALBUM/ na 2. oddiele karty namiesto čiernej obrazovky. Prázdne = ponechať.",
            "Family album: photos (JPEG, PNG) from the folder ORCHIDEA/ALBUM/ on the 2nd card partition instead of a black screen. Empty = keep.",
        ),
        polia: vec![
            pole(
                "setric_druh",
                t3(j, "Spořič", "Šetrič", "Screen saver"),
                t3(
                    j,
                    "nocna, album, s3 (filmy ze serveru médií), slovensko, zem (fotky – Slovensko, Země z vesmíru), maliarstvo, umenie (Světové malířství, Slovenské umění), striedat nebo cierna",
                    "nocna, album, s3 (filmy zo servera médií), slovensko, zem (fotky – Slovensko, Zem z vesmíru), maliarstvo, umenie (Svetové maliarstvo, Slovenské umenie), striedat alebo cierna",
                    "nocna (night orchid), album, s3 (media server films), slovensko, zem (photos – Slovakia, Earth from space), maliarstvo, umenie (World painting, Slovak art), striedat (rotate) or cierna (black)",
                ),
                kod_druhu_setrica(s.druh).into(),
            ),
            pole(
                "setric_po_min",
                t3(j, "Zapnout po (min)", "Zapnúť po (min)", "Start after (min)"),
                "1, 3, 5, 10, 15, 30, 60".into(),
                s.po_min.to_string(),
            ),
            pole(
                "setric_interval_s",
                t3(j, "Obrázek každých (s)", "Obrázok každých (s)", "Picture every (s)"),
                "10, 30, 60, 300, 900, 7200, 21600, 43200, 86400, 604800, obdobie".into(),
                crate::nastavenia_tv::kod_intervalu(s.interval_s),
            ),
            pole(
                "setric_prelinanie",
                t3(j, "Prolínání fotek", "Prelínanie fotiek", "Photo crossfade"),
                t3(j, "ano nebo nie", "ano alebo nie", "ano (yes) or nie (no)"),
                kod_ano_nie(s.prelinanie).into(),
            ),
            pole(
                "setric_hodiny",
                t3(j, "Hodiny a datum fotky", "Hodiny a dátum fotky", "Clock and photo date"),
                t3(j, "ano nebo nie", "ano alebo nie", "ano (yes) or nie (no)"),
                kod_ano_nie(s.hodiny).into(),
            ),
            // H216: sada striedaných šetričov (aspoň dva)
            pole(
                "setric_striedat",
                t3(j, "Střídají se", "Striedajú sa", "Rotating"),
                t3(
                    j,
                    "aspoň dva z nocna, album, s3 (čárkou)",
                    "aspoň dva z nocna, album, s3 (čiarkou)",
                    "at least two of nocna, album, s3 (comma separated)",
                ),
                crate::nastavenia_tv::kod_sady_setricov(s.striedat),
            ),
        ],
    }
}

/// **H174, H201:** sekcia Vzhľad – vzhľad podľa ročného obdobia a sviatku; maska = terajšia voľba. **H208:** aj
/// okraje TV (orezanie obrazu televízorom).
fn sekcia_vzhladu(
    j: Jazyk,
    ulozene: Option<orchidea_tv::vzhlad_obdobia::VolbaVzhladu>,
    okraje: Option<orchidea_vzhlad::miery::OkrajeTv>,
) -> SekciaApi {
    SekciaApi {
        id: "vzhlad",
        nazov: t3(j, "Vzhled", "Vzhľad", "Appearance"),
        popis: t3(
            j,
            "Vzhled podle ročního období a svátku (Zimní, Vánoční, Jarní, Letní, Podzimní orchidej; Valentýn, MDŽ, \
             Velikonoce) – automaticky, pevně zvolený nebo běžný bez ozdob. Prázdné = ponechat.",
            "Vzhľad podľa ročného obdobia a sviatku (Zimná, Vianočná, Jarná, Letná, Jesenná orchidea; Valentín, MDŽ, \
             Veľká noc) – automaticky, pevne zvolený alebo bežný bez ozdôb. Prázdne = ponechať.",
            "Look by season and holiday (Winter, Christmas, Spring, Summer, Autumn orchid; Valentine's, Women's Day, \
             Easter) – automatic, fixed or plain without decorations. Empty = keep.",
        ),
        polia: vec![
            PoleApi {
                id: "vzhlad_obdobia",
                nazov: t3(j, "Vzhled podle období", "Vzhľad podľa obdobia", "Seasonal look"),
                popis: t3(
                    j,
                    "automaticky, zima, jar, leto, jesen, vianoce, valentin, mdz, velka_noc nebo bezny",
                    "automaticky, zima, jar, leto, jesen, vianoce, valentin, mdz, velka_noc alebo bezny",
                    "automaticky (automatic), zima, jar, leto, jesen (winter … autumn), vianoce, valentin, mdz, \
                 velka_noc (holidays) or bezny (plain)",
                ),
                druh: DruhPola::Text,
                zadane: ulozene.is_some(),
                maska: Some(ulozene.unwrap_or_default().kod().to_string()),
                odobrat: None,
            },
            PoleApi {
                id: "okraje_tv",
                nazov: t3(j, "Okraje TV", "Okraje TV", "TV edges"),
                popis: t3(
                    j,
                    "Kolik televizor ořízne z obrazu (body; vodorovně,svisle – např. 36,16; 0,0 = bez okrajů) nebo \
                     auto či 0 (podle televizoru). Přesně: Nastavení → Obraz → Přizpůsobit okraje TV.",
                    "Koľko televízor oreže z obrazu (body; vodorovne,zvisle – napr. 36,16; 0,0 = bez okrajov) alebo \
                     auto či 0 (podľa televízora). Presne: Nastavenia → Obraz → Prispôsobiť okraje TV.",
                    "How much the TV crops from the picture (points; horizontal,vertical – e.g. 36,16; 0,0 = no \
                     edges) or auto or 0 (from the TV). Precisely: Settings → Picture → Adjust TV edges.",
                ),
                druh: DruhPola::Text,
                zadane: okraje.is_some(),
                maska: Some(okraje.map_or("auto".to_string(), |o| o.kod())),
                odobrat: None,
            },
        ],
    }
}

/// **H239:** hodnota poľa `zvuk_vystup` – kódy SKLENIK.TXT (`automaticky`, `stereo`, `priechod_vypnuty`) a slová
/// z obrazovky („Len stereo“, „Jen stereo“, „Stereo only“, „Automatic“; veľkosť písmen a diakritika nevadia).
pub fn zvuk_vystup_z_textu(t: &str) -> Option<sklenik_karta::ZvukVystup> {
    use sklenik_karta::ZvukVystup;
    ZvukVystup::z_textu(t).or_else(|| match t.trim().to_lowercase().replace(['_', '-'], " ").as_str() {
        "len stereo" | "jen stereo" | "stereo only" => Some(ZvukVystup::Stereo),
        "auto" | "automatic" | "automatický" | "automaticky priestorovy" => Some(ZvukVystup::Automaticky),
        // H331: výslovný priechod aj do televízora s 2 reproduktormi
        "vždy ac 3 do tv" | "vzdy ac 3 do tv" | "always ac 3 to tv" | "vzdy priechod" | "vždy priechod" => {
            Some(ZvukVystup::Priechod)
        }
        _ => None,
    })
}

/// **H239:** sekcia Zvuk – priestorový zvuk do TV (priechod AC-3 a E-AC-3 alebo len stereo); maska = terajšia voľba.
fn sekcia_zvuku(j: Jazyk, ulozene: Option<sklenik_karta::ZvukVystup>) -> SekciaApi {
    SekciaApi {
        id: "zvuk",
        nazov: t3(j, "Zvuk", "Zvuk", "Sound"),
        popis: t3(
            j,
            "Prostorový zvuk do TV: automaticky pošle AC-3 a E-AC-3 do TV, pokud ho TV podporuje; jen stereo, když TV \
             hraje ticho. Prázdné = ponechat.",
            "Priestorový zvuk do TV: automaticky pošle AC-3 a E-AC-3 do TV, ak ho TV podporuje; len stereo, keď TV \
             hrá ticho. Prázdne = ponechať.",
            "Surround sound to the TV: automatic sends AC-3 and E-AC-3 to the TV if it supports it; stereo only when \
             the TV stays silent. Empty = keep.",
        ),
        polia: vec![PoleApi {
            id: "zvuk_vystup",
            nazov: t3(j, "Prostorový zvuk do TV", "Priestorový zvuk do TV", "Surround sound to TV"),
            popis: t3(
                j,
                "automaticky (AC-3 jen při více než 2 reproduktorech), stereo (jen stereo) nebo priechod (vždy AC-3)",
                "automaticky (AC-3 len pri viac ako 2 reproduktoroch), stereo (len stereo) alebo priechod (vždy AC-3)",
                "automaticky (AC-3 only with more than 2 speakers), stereo (stereo only) or priechod (always AC-3)",
            ),
            druh: DruhPola::Text,
            zadane: ulozene.is_some(),
            maska: Some(ulozene.unwrap_or_default().kod().to_string()),
            odobrat: None,
        }],
    }
}

/// Zdroj IPTV zo žiadosti: Xtream (meno alebo heslo zadané – chýbajúce z uloženého zdroja Xtream), M3U (len adresa;
/// adresa `get.php?username=…` = Xtream) alebo len XMLTV k jedinému zdroju M3U. Ten istý server (Xtream: server
/// a meno, M3U: adresa) = zmena zdroja (obľúbené ostanú), iný = nový zdroj.
fn zmena_zdroja(zoznam: &ZoznamZdrojov, z: &ZiadostApi) -> Result<ZmenaZdroja, VysledokPola> {
    let xtreamy: Vec<(&str, &str, &str)> = zoznam
        .zdroje
        .iter()
        .filter_map(|x| match &x.zdroj {
            Zdroj::Xtream { server, meno, heslo } => Some((server.as_str(), meno.as_str(), heslo.as_str())),
            Zdroj::M3u { .. } => None,
        })
        .collect();
    let jediny = (xtreamy.len() == 1).then(|| xtreamy[0]);
    let (adresa, meno, heslo, xmltv) =
        (z.hodnota("iptv_adresa"), z.hodnota("iptv_meno"), z.hodnota("iptv_heslo"), z.hodnota("iptv_xmltv"));
    let zadany = if meno.is_some() || heslo.is_some() {
        let server =
            adresa.or(jediny.map(|x| x.0)).ok_or_else(|| chyba("iptv_adresa", StavPola::Chybajuce))?;
        let rovnaky = |x: &&(&str, &str, &str)| {
            Zdroj::xtream(server, "x", "x")
                .is_ok_and(|n| matches!(n, Zdroj::Xtream { server: s, .. } if s == x.0))
        };
        let ulozeny = xtreamy.iter().find(rovnaky).copied();
        let meno = meno.or(ulozeny.map(|x| x.1)).ok_or_else(|| chyba("iptv_meno", StavPola::Chybajuce))?;
        let heslo = heslo
            .or(ulozeny.filter(|x| x.1 == meno).map(|x| x.2))
            .ok_or_else(|| chyba("iptv_heslo", StavPola::Chybajuce))?;
        ZadanyZdroj::Xtream {
            server: server.into(),
            meno: meno.into(),
            heslo: heslo.into(),
            nazov: String::new(),
        }
    } else if let Some(a) = adresa {
        ZadanyZdroj::M3u { adresa: a.into(), nazov: String::new() }
    } else {
        // len XMLTV: k jedinému zdroju M3U
        let m3u: Vec<&str> = zoznam
            .zdroje
            .iter()
            .filter_map(|x| match &x.zdroj {
                Zdroj::M3u { adresa, .. } => Some(adresa.as_str()),
                Zdroj::Xtream { .. } => None,
            })
            .collect();
        match m3u.as_slice() {
            [a] => ZadanyZdroj::M3u { adresa: a.to_string(), nazov: String::new() },
            _ => return Err(chyba("iptv_adresa", StavPola::Chybajuce)),
        }
    };
    let (menovka, mut zdroj) = crate::iptv::zdroj_zo_zadania(&zadany).map_err(|e| match e {
        orchidea_tv::iptv::ChybaZdroja::Prihlasenie => chyba("iptv_meno", StavPola::ZlyTvar),
        _ => chyba("iptv_adresa", StavPola::ZlyTvar),
    })?;
    if let (Zdroj::M3u { adresa, .. }, Some(x)) = (&zdroj, xmltv) {
        zdroj = Zdroj::m3u(adresa, Some(x)).map_err(|_| chyba("iptv_xmltv", StavPola::ZlyTvar))?;
    } else if let (Zdroj::M3u { adresa, .. }, None) = (&zdroj, xmltv) {
        // program uloženého zdroja M3U s tou istou adresou ostane
        let epg = zoznam.zdroje.iter().find_map(|x| match &x.zdroj {
            Zdroj::M3u { adresa: a, epg } if a == adresa => epg.clone(),
            _ => None,
        });
        if epg.is_some() {
            zdroj = Zdroj::M3u { adresa: adresa.clone(), epg };
        }
    }
    let id = zoznam
        .zdroje
        .iter()
        .find(|x| match (&x.zdroj, &zdroj) {
            (Zdroj::Xtream { server: a, meno: m, .. }, Zdroj::Xtream { server: b, meno: n, .. }) => {
                a == b && m == n
            }
            (Zdroj::M3u { adresa: a, .. }, Zdroj::M3u { adresa: b, .. }) => a == b,
            _ => false,
        })
        .map(|x| x.id.clone());
    Ok((id, menovka, zdroj))
}

/// Meno poľa (položky) pre správu výsledku; `None` = nie je z týchto sekcií.
pub fn nazov_pola(j: Jazyk, id: &str) -> Option<String> {
    Some(match id {
        "s3_adresa" => t3(j, "Server S3", "Server S3", "S3 server"),
        "iptv" | "iptv_adresa" => t3(j, "IPTV – adresa", "IPTV – adresa", "IPTV – address"),
        "iptv_meno" => t3(j, "IPTV – uživatel", "IPTV – používateľ", "IPTV – user"),
        "iptv_heslo" => t3(j, "IPTV – heslo", "IPTV – heslo", "IPTV – password"),
        "iptv_xmltv" => t3(j, "IPTV – program XMLTV", "IPTV – program XMLTV", "IPTV – XMLTV guide"),
        "iptv_skryte" => t3(j, "IPTV – skryté skupiny", "IPTV – skryté skupiny", "IPTV – hidden groups"),
        "iptv_auto" => t3(
            j,
            "IPTV – spustit stanici automaticky",
            "IPTV – spustiť stanicu automaticky",
            "IPTV – start channel automatically",
        ),
        "iptv_kvalita_filmov" => {
            t3(j, "IPTV – kvalita filmů", "IPTV – kvalita filmov", "IPTV – movie quality")
        }
        "pocasie_obec" => t3(j, "Počasí – obec", "Počasie – obec", "Weather – town"),
        "doplnok_adresa" => t3(j, "Doplněk", "Doplnok", "Add-on"),
        "jazyky" => t3(j, "Pořadí jazyků", "Poradie jazykov", "Language order"),
        "jazyky_zvuku" => t3(j, "Jazyky zvuku", "Jazyky zvuku", "Audio languages"),
        "jazyky_titulkov" => t3(j, "Jazyky titulků", "Jazyky titulkov", "Subtitle languages"),
        "wifi" => t3(j, "Wi-Fi", "Wi-Fi", "Wi-Fi"),
        "wifi_heslo" => t3(j, "Heslo Wi-Fi", "Heslo Wi-Fi", "Wi-Fi password"),
        "setric" => t3(j, "Spořič obrazovky", "Šetrič obrazovky", "Screen saver"),
        "setric_druh" => t3(j, "Spořič – druh", "Šetrič – druh", "Screen saver – type"),
        "setric_po_min" => t3(j, "Spořič – zapnout po", "Šetrič – zapnúť po", "Screen saver – start after"),
        "setric_interval_s" => {
            t3(j, "Spořič – obrázek každých", "Šetrič – obrázok každých", "Screen saver – picture every")
        }
        "setric_prelinanie" => t3(j, "Spořič – prolínání", "Šetrič – prelínanie", "Screen saver – crossfade"),
        "setric_hodiny" => {
            t3(j, "Spořič – hodiny a datum", "Šetrič – hodiny a dátum", "Screen saver – clock and date")
        }
        "setric_striedat" => {
            t3(j, "Spořič – střídají se", "Šetrič – striedajú sa", "Screen saver – rotating")
        }
        "vzhlad" | "vzhlad_obdobia" | "vianocny_vzhlad" => {
            t3(j, "Vzhled podle období", "Vzhľad podľa obdobia", "Seasonal look")
        }
        "okraje_tv" => t3(j, "Okraje TV", "Okraje TV", "TV edges"),
        "zvuk" | "zvuk_vystup" => {
            t3(j, "Prostorový zvuk do TV", "Priestorový zvuk do TV", "Surround sound to TV")
        }
        _ => return None,
    })
}

/// Dodatok k správe (Wi-Fi: platí od štartu, spojenie sa môže prerušiť).
pub fn dodatok(j: Jazyk, v: &VysledokPola) -> Option<String> {
    (v.id == "wifi" && v.stav.ok()).then(|| {
        t3(
            j,
            "platí od dalšího startu krabičky – spojení přes Wi-Fi se pak může přerušit",
            "platí od ďalšieho štartu krabičky – spojenie cez Wi-Fi sa potom môže prerušiť",
            "applies from the next start of the box – the Wi-Fi connection may then drop",
        )
    })
}

// ---------------------------------------------------------------------------------------------------------------
// spolu s API tokenmi (stránka, aplikácia, súbor)
// ---------------------------------------------------------------------------------------------------------------

/// Žiadosť niečo mení v sekcii API tokeny?
fn tyka_sa_tokenov(z: &ZiadostApi) -> bool {
    ["tmdb", "sledovanie_adresa", "sledovanie_token"].iter().any(|id| z.hodnota(id).is_some())
        || z.odobrat("tmdb")
        || z.odobrat("sledovanie")
}

/// **Všetky sekcie stránky** – API tokeny (H68) a ďalšie (H79; bez karty len tokeny).
pub struct NastaveniaKrabicky {
    pub tokeny: TokenyKrabicky,
    pub dalsie: Option<DalsieNastavenia>,
}

impl NastaveniaKrabicky {
    /// V procese TV.
    pub fn v_prevadzke() -> NastaveniaKrabicky {
        NastaveniaKrabicky { tokeny: TokenyKrabicky::v_prevadzke(), dalsie: DalsieNastavenia::v_prevadzke() }
    }
}

impl Nastavenia for NastaveniaKrabicky {
    fn sekcie(&self, j: Jazyk) -> Vec<SekciaApi> {
        let mut s = self.tokeny.sekcie(j);
        if let Some(d) = &self.dalsie {
            s.extend(d.sekcie(j));
        }
        s
    }

    /// Tvar a overenie ďalších sekcií, potom tokeny (vlastné overenie H68), až potom zápis ďalších – chyba
    /// v ktorejkoľvek časti pred zápisom = nič sa neuloží.
    fn uloz(&mut self, z: &ZiadostApi) -> Result<Vec<VysledokPola>, Vec<VysledokPola>> {
        let mut plan = None;
        if let Some(d) = self.dalsie.as_mut().filter(|_| DalsieNastavenia::tyka_sa(z)) {
            let mut p = d.priprav(z)?;
            d.over(&mut p)?;
            plan = Some(p);
        }
        let mut v = Vec::new();
        if tyka_sa_tokenov(z) || plan.is_none() {
            v = self.tokeny.uloz(z)?;
        }
        if let (Some(d), Some(p)) = (self.dalsie.as_mut(), plan) {
            v.extend(d.zapis(p));
        }
        Ok(v)
    }
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Mutex;

    const HESLO: &str = "tajne-heslo-iptv-5521";
    const HESLO_WIFI: &str = "wifi-heslo-tajne-88";

    fn docasny(meno: &str) -> PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("klic-h79-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// Skúšobné miesta v priečinkoch.
    pub(crate) fn miesta(d: &std::path::Path) -> MiestaNastaveni {
        let p = |m: &str| Miesto(Arc::new(crate::s3::Priecinok(d.join(m))));
        MiestaNastaveni {
            s3: p("S3"),
            iptv: p("IPTV"),
            domov: p("DOMOV"),
            doplnky: p("DOPLNKY"),
            koren: p("koren"),
        }
    }

    /// **H372:** skúšobné miesta, ktoré pri otvorení držia zámok karty ako skutočná karta.
    pub(crate) fn miesta_so_zamkom(d: &std::path::Path) -> MiestaNastaveni {
        let p = |m: &str| Miesto(Arc::new(crate::s3::PriecinokSoZamkom(d.join(m))));
        MiestaNastaveni {
            s3: p("S3"),
            iptv: p("IPTV"),
            domov: p("DOMOV"),
            doplnky: p("DOPLNKY"),
            koren: p("koren"),
        }
    }

    /// Skúšobné ďalšie nastavenia: S3 podľa adresy (…:1 platí, …:2 odmietnutá, inak nevedno), doplnok bez siete.
    pub(crate) fn dalsie(d: &std::path::Path, otazky: Arc<Mutex<Vec<String>>>) -> DalsieNastavenia {
        let o = otazky.clone();
        DalsieNastavenia {
            miesta: miesta(d),
            over_s3: Box::new(move |a| {
                o.lock().unwrap().push(a.to_string());
                if a.ends_with(":1") {
                    Some(true)
                } else if a.ends_with(":2") {
                    Some(false)
                } else {
                    None
                }
            }),
            pridaj_doplnok: Box::new(move |z, a| {
                otazky.lock().unwrap().push("doplnok".into());
                if a.contains("zly") {
                    return Err(StavPola::Neplatne);
                }
                let adresa = AdresaDoplnku::rozober(a).map_err(|_| StavPola::ZlyTvar)?;
                let m = lyra_doplnky::Manifest::z_bajtov(
                    br#"{"id":"a.filmy","version":"1.0.0","name":"Filmy","description":"d","types":["movie"],
                        "idPrefixes":["tt"],"resources":["catalog","stream"],"catalogs":[{"type":"movie","id":"top","name":"Top"}]}"#,
                )
                .map_err(|_| StavPola::Neplatne)?;
                z.pridaj(lyra_doplnky::Doplnok::novy(adresa, m))
                    .map(|_| ())
                    .map_err(|_| StavPola::ChybaUlozenia)
            }),
            zo_suboru: false,
            krajina: "SK",
        }
    }

    fn ziadost(h: &[(&str, &str)], o: &[&str]) -> ZiadostApi {
        ZiadostApi {
            hodnoty: h.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            odobrat: o.iter().map(|x| x.to_string()).collect(),
        }
    }

    fn stavy(v: &[VysledokPola]) -> Vec<(&'static str, StavPola)> {
        v.iter().map(|x| (x.id, x.stav)).collect()
    }

    /// H89: šetrič z telefónu alebo PC – uložené voľby doplnené zadanými, ostatné voľby Domova ostanú; neplatná
    /// voľba = nič sa neuloží; GET ukáže terajšie voľby maskou.
    #[test]
    fn h89_setric_v_api() {
        use orchidea_tv::nastavenia::{DruhSetrica, NastaveniaSetrica};
        let d = docasny("setric");
        let mut n = dalsie(&d, Arc::new(Mutex::new(Vec::new())));
        // predvolené: maska Filmy zo servera médií (H238 – do H238 Nočná orchidea), nezadané
        let s = n.sekcie(Jazyk::Sk);
        let sekcia = s.iter().find(|x| x.id == "setric").expect("sekcia šetriča");
        assert_eq!(sekcia.polia.iter().map(|p| p.id).collect::<Vec<_>>(), POLIA_SETRICA);
        assert!(sekcia.polia.iter().all(|p| !p.zadane && p.druh == DruhPola::Text));
        assert_eq!(sekcia.polia[0].maska.as_deref(), Some("s3"));
        // jazyk Domova uložený z TV ostane
        let tv = crate::nastavenia_tv::UlozeneNastavenia { jazyk: Some(Jazyk::Cs), ..Default::default() };
        crate::nastavenia_tv::uloz(&n.miesta.domov, &tv).unwrap();
        // neplatná voľba (7 min) – nič sa neuloží
        let e = n.uloz(&ziadost(&[("setric_druh", "album"), ("setric_po_min", "7")], &[])).unwrap_err();
        assert_eq!(stavy(&e), [("setric_po_min", StavPola::ZlyTvar)]);
        assert_eq!(crate::nastavenia_tv::citaj(&n.miesta.domov).unwrap().setric, None);
        assert!(DalsieNastavenia::tyka_sa(&ziadost(&[("setric_hodiny", "nie")], &[])));
        let v = n
            .uloz(&ziadost(&[("setric_druh", "Rodinný album"), ("setric_interval_s", "5 min")], &[]))
            .unwrap();
        assert_eq!(stavy(&v), [("setric", StavPola::UlozeneBezOverenia)]);
        let ulozene = crate::nastavenia_tv::citaj(&n.miesta.domov).unwrap();
        let cakane = NastaveniaSetrica { druh: DruhSetrica::Album, interval_s: 300, ..Default::default() };
        assert_eq!((ulozene.jazyk, ulozene.setric), (Some(Jazyk::Cs), Some(cakane)));
        // ďalšia zmena len jedného poľa – ostatné ostanú
        n.uloz(&ziadost(&[("setric_prelinanie", "áno")], &[])).unwrap();
        let s2 = crate::nastavenia_tv::citaj(&n.miesta.domov).unwrap().setric.unwrap();
        assert_eq!((s2.druh, s2.interval_s, s2.prelinanie), (DruhSetrica::Album, 300, true));
        let sekcia = n.sekcie(Jazyk::En).into_iter().find(|x| x.id == "setric").unwrap();
        assert!(sekcia.polia.iter().all(|p| p.zadane));
        let masky: Vec<_> = sekcia.polia.iter().map(|p| p.maska.clone().unwrap_or_default()).collect();
        assert_eq!(masky, ["album", "10", "300", "ano", "ano", "nocna,album,s3"]);
        assert_eq!(nazov_pola(Jazyk::Sk, "setric").as_deref(), Some("Šetrič obrazovky"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H239 – Priestorový zvuk do TV z telefónu alebo PC (a súboru na karte):** pole `zvuk_vystup` v sekcii Zvuk
    /// (maska = terajšia voľba), uloženie do `SKLENIK.TXT` na mieste riadka (komentár a ostatné riadky ostanú),
    /// zapamätané zlyhania priechodu sa zabudnú; neplatná hodnota = nič sa neuloží.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h239_zvuk_vystup_v_api() {
        use sklenik_karta::ZvukVystup;
        let d = docasny("zvuk");
        let mut n = dalsie(&d, Arc::new(Mutex::new(Vec::new())));
        std::fs::create_dir_all(d.join("koren")).unwrap();
        let povodny = "meno=obyvacka\n# zvuk filmu do TV: automaticky (podľa TV), stereo, priechod_vypnuty (H229)\n\
                       zvuk_vystup=automaticky\njazyk=sk\n";
        std::fs::write(d.join("koren").join(SUBOR_NASTAVENIA), povodny).unwrap();
        let s = n.sekcie(Jazyk::Sk);
        let sekcia = s.iter().find(|x| x.id == "zvuk").expect("sekcia Zvuk");
        assert_eq!(sekcia.polia.iter().map(|p| p.id).collect::<Vec<_>>(), ["zvuk_vystup"]);
        assert_eq!((sekcia.polia[0].zadane, sekcia.polia[0].maska.as_deref()), (true, Some("automaticky")));
        assert!(DalsieNastavenia::tyka_sa(&ziadost(&[("zvuk_vystup", "stereo")], &[])));
        // zapamätané zlyhanie priechodu na nejakom televízore
        let odtlacok = crate::cesta_zvuku::odtlacok_edid(b"edid");
        crate::cesta_zvuku::zapamataj_zlyhanie(
            &n.miesta.domov,
            &odtlacok,
            &orchidea_media::Kodek::Eac3,
            "hodiny",
        )
        .unwrap();
        // neplatná hodnota – nič sa neuloží
        let e = n.uloz(&ziadost(&[("zvuk_vystup", "nahlas")], &[])).unwrap_err();
        assert_eq!(stavy(&e), [("zvuk_vystup", StavPola::ZlyTvar)]);
        assert_eq!(std::fs::read_to_string(d.join("koren").join(SUBOR_NASTAVENIA)).unwrap(), povodny);
        // Len stereo (slovami z obrazovky)
        let v = n.uloz(&ziadost(&[("zvuk_vystup", "Len stereo")], &[])).unwrap();
        assert_eq!(stavy(&v), [("zvuk_vystup", StavPola::UlozeneBezOverenia)]);
        let t = std::fs::read_to_string(d.join("koren").join(SUBOR_NASTAVENIA)).unwrap();
        assert_eq!(t, povodny.replace("zvuk_vystup=automaticky", "zvuk_vystup=stereo"));
        assert_eq!(sklenik_karta::NastavenieZariadenia::z_textu(&t).0.zvuk_vystup, Some(ZvukVystup::Stereo));
        let z = crate::cesta_zvuku::citaj_zlyhania(&n.miesta.domov, &odtlacok).unwrap();
        assert_eq!(z, crate::cesta_zvuku::Zlyhania::default(), "nová voľba – zlyhania zabudnuté");
        let s = n.sekcie(Jazyk::En);
        let p = s.iter().flat_map(|x| x.polia.iter()).find(|p| p.id == "zvuk_vystup").unwrap();
        assert_eq!(p.maska.as_deref(), Some("stereo"));
        assert_eq!(nazov_pola(Jazyk::Sk, "zvuk_vystup").as_deref(), Some("Priestorový zvuk do TV"));
        // späť Automaticky; súbor bez riadka – riadok sa pridá
        std::fs::write(d.join("koren").join(SUBOR_NASTAVENIA), "meno=x\n").unwrap();
        n.uloz(&ziadost(&[("zvuk_vystup", "automaticky")], &[])).unwrap();
        let t = std::fs::read_to_string(d.join("koren").join(SUBOR_NASTAVENIA)).unwrap();
        assert_eq!(t, "meno=x\nzvuk_vystup=automaticky\n");
        // hodnoty poľa
        for (h, v) in [
            ("automaticky", Some(ZvukVystup::Automaticky)),
            ("Stereo", Some(ZvukVystup::Stereo)),
            ("priechod_vypnuty", Some(ZvukVystup::PriechodVypnuty)),
            ("Jen stereo", Some(ZvukVystup::Stereo)),
            ("Stereo only", Some(ZvukVystup::Stereo)),
            ("Automatic", Some(ZvukVystup::Automaticky)),
            ("hlasno", None),
        ] {
            assert_eq!(zvuk_vystup_z_textu(h), v, "{h}");
        }
        assert_eq!(
            text_s_klucom("a=1\nzvuk_vystup=x\nzvuk_vystup=y\n", "zvuk_vystup", "stereo"),
            "a=1\nzvuk_vystup=stereo\n"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H174, H201:** vzhľad z telefónu alebo PC – sekcia Vzhľad (maska = voľba, predvolene automaticky),
    /// neplatný kód = nič sa neuloží, platný sa uloží do slotu `nastavenia` (ostatné voľby ostanú); staré pole
    /// H174 (`vianocny_vzhlad=vzdy`) sa prevedie na Vianoce.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h174_vianocny_vzhlad_v_api() {
        use orchidea_tv::vzhlad_obdobia::VolbaVzhladu;
        let d = docasny("vianoce");
        let mut n = dalsie(&d, Arc::new(Mutex::new(Vec::new())));
        let s = n.sekcie(Jazyk::Sk);
        let sekcia = s.iter().find(|x| x.id == "vzhlad").expect("sekcia Vzhľad");
        // H208: vzhľad podľa obdobia a okraje TV
        assert_eq!(sekcia.polia.iter().map(|p| p.id).collect::<Vec<_>>(), ["vzhlad_obdobia", "okraje_tv"]);
        assert!(!sekcia.polia[0].zadane);
        assert_eq!(sekcia.polia[0].maska.as_deref(), Some("automaticky"));
        let tv = crate::nastavenia_tv::UlozeneNastavenia { jazyk: Some(Jazyk::Cs), ..Default::default() };
        crate::nastavenia_tv::uloz(&n.miesta.domov, &tv).unwrap();
        let e = n.uloz(&ziadost(&[("vzhlad_obdobia", "niekedy")], &[])).unwrap_err();
        assert_eq!(stavy(&e), [("vzhlad_obdobia", StavPola::ZlyTvar)]);
        assert_eq!(crate::nastavenia_tv::citaj(&n.miesta.domov).unwrap().vzhlad, None);
        assert!(DalsieNastavenia::tyka_sa(&ziadost(&[("vzhlad_obdobia", "jar")], &[])));
        assert!(DalsieNastavenia::tyka_sa(&ziadost(&[("vianocny_vzhlad", "vzdy")], &[])));
        let v = n.uloz(&ziadost(&[("vianocny_vzhlad", "Vždy")], &[])).unwrap();
        assert_eq!(stavy(&v), [("vzhlad_obdobia", StavPola::UlozeneBezOverenia)]);
        let ulozene = crate::nastavenia_tv::citaj(&n.miesta.domov).unwrap();
        assert_eq!((ulozene.jazyk, ulozene.vzhlad), (Some(Jazyk::Cs), Some(VolbaVzhladu::Vianoce)));
        let v = n.uloz(&ziadost(&[("vzhlad_obdobia", "Veľká noc")], &[])).unwrap();
        assert_eq!(stavy(&v), [("vzhlad_obdobia", StavPola::UlozeneBezOverenia)]);
        let sekcia = n.sekcie(Jazyk::En).into_iter().find(|x| x.id == "vzhlad").unwrap();
        assert!(sekcia.polia[0].zadane);
        assert_eq!(sekcia.polia[0].maska.as_deref(), Some("velka_noc"));
        assert_eq!(nazov_pola(Jazyk::Sk, "vzhlad_obdobia").as_deref(), Some("Vzhľad podľa obdobia"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H208:** okraje TV z telefónu alebo PC – `x,y` sa uloží do slotu `nastavenia`, `auto` ho odoberie (podľa
    /// EDID), zlý tvar nič neuloží; GET ukáže voľbu.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h208_okraje_tv_v_api() {
        use orchidea_vzhlad::miery::OkrajeTv;
        let d = docasny("h208-okraje");
        let mut n = dalsie(&d, Arc::new(Mutex::new(Vec::new())));
        let e = n.uloz(&ziadost(&[("okraje_tv", "veľa")], &[])).unwrap_err();
        assert_eq!(stavy(&e), [("okraje_tv", StavPola::ZlyTvar)]);
        assert!(DalsieNastavenia::tyka_sa(&ziadost(&[("okraje_tv", "auto")], &[])));
        let v = n.uloz(&ziadost(&[("okraje_tv", "40,24")], &[])).unwrap();
        assert_eq!(stavy(&v), [("okraje_tv", StavPola::UlozeneBezOverenia)]);
        let okraje = |n: &DalsieNastavenia| crate::nastavenia_tv::citaj(&n.miesta.domov).unwrap().okraje_tv;
        assert_eq!(okraje(&n), Some(OkrajeTv { x: 40, y: 24 }));
        let pole = |n: &DalsieNastavenia| {
            n.sekcie(Jazyk::Sk).into_iter().flat_map(|x| x.polia).find(|p| p.id == "okraje_tv").unwrap()
        };
        assert_eq!((pole(&n).zadane, pole(&n).maska.as_deref()), (true, Some("40,24")));
        let v = n.uloz(&ziadost(&[("okraje_tv", "automaticky")], &[])).unwrap();
        assert_eq!(stavy(&v), [("okraje_tv", StavPola::UlozeneBezOverenia)]);
        assert_eq!(okraje(&n), None);
        assert_eq!((pole(&n).zadane, pole(&n).maska.as_deref()), (false, Some("auto")));
        assert_eq!(nazov_pola(Jazyk::Sk, "okraje_tv").as_deref(), Some("Okraje TV"));
    }

    #[test]
    fn h79_tvar_hodnot() {
        assert_eq!(rozober_jazyky("cs → sk → en → pôvodný").unwrap(), ["cs", "sk", "en", "povodny"]);
        assert_eq!(rozober_jazyky("EN, cs, en").unwrap(), ["en", "cs"]);
        assert!(
            rozober_jazyky("").is_none()
                && rozober_jazyky("čeština").is_none()
                && rozober_jazyky("a1").is_none()
        );
        assert_eq!(rozober_skupiny("Šport, Deti;Šport").unwrap(), ["Šport", "Deti"]);
        assert!(rozober_skupiny(" , ").is_none());
        assert_eq!(zjednot("  Nová   Ves "), "nova ves");
        // Žilina je aj v Česku – rozhodne krajina jazyka krabičky
        let zilina = |k| match najdi_obec("zilina", k) {
            Obec::Najdena { kraj, obec, .. } => format!("{obec}, {kraj}"),
            x => format!("{x:?}"),
        };
        assert_eq!(zilina("SK"), "Žilina, Žilinský kraj");
        assert_eq!(zilina("CZ"), "Žilina, Středočeský kraj");
        assert_eq!(najdi_obec("BRNO", "SK"), najdi_obec("Brno", "CZ"));
        assert!(
            matches!(najdi_obec("Brno", "SK"), Obec::Najdena { sirka, .. } if (49.0..49.5).contains(&sirka))
        );
        assert_eq!(najdi_obec("Neexistujúca Obec XY", "SK"), Obec::Nenajdena);
        assert_eq!(najdi_obec("Belá", "SK"), Obec::Viacznacna);
        assert!(
            matches!(najdi_obec("Belá (Žilinský)", "SK"), Obec::Najdena { kraj, .. } if kraj == "Žilinský kraj")
        );
        assert!(
            matches!(najdi_obec("Nová Ves, Liberecký", "SK"), Obec::Najdena { kraj, .. } if kraj == "Liberecký kraj")
        );
        assert_eq!(najdi_obec("Nová Ves", "CZ"), Obec::Viacznacna);
        assert!(platna_siet("Domov") && !platna_siet("") && !platna_siet(&"x".repeat(33)));
        assert!(
            platne_heslo_wifi(HESLO_WIFI)
                && !platne_heslo_wifi("kratke")
                && !platne_heslo_wifi("heslo\u{1}xyz")
        );
        assert_eq!(maska(HESLO), "…5521");
        assert_eq!(maska("kratke"), "…");
        // SKLENIK.TXT: ostatné riadky ostanú, wifi a wifi_psk nahradené (aj zdvojené), chýbajúce pridané
        let psk = sklenik_karta::wpa_psk(HESLO_WIFI, "Nova");
        let t = text_s_wifi("# x\nmeno=a\nwifi=Stara\nwifi_psk=00\njazyk=sk\nwifi=Iná\n", "Nova", &psk);
        let (n, u) = sklenik_karta::NastavenieZariadenia::z_textu(&t);
        assert!(u.is_empty(), "{u:?}");
        assert_eq!(
            (n.meno.as_deref(), n.wifi.as_deref(), n.wifi_psk, n.jazyk.as_deref()),
            (Some("a"), Some("Nova"), Some(psk), Some("sk"))
        );
        assert_eq!(t.matches("wifi=").count(), 1);
        assert!(text_s_wifi("", "N", &psk).starts_with("wifi=N\nwifi_psk="));
    }

    /// **GET ponúkne polia** (id ako Zapisovač H69), heslá len maskou; **POST uloží** S3, IPTV, počasie, doplnok,
    /// jazyky, Wi-Fi; zlý tvar a odmietnutie = nič sa neuloží.
    /// **H215 (vlastník 11. 12. 09:10 – tri kľúče):** voľby S3 v slote Domova (`s3_verzia`, `s3_serialy`,
    /// `s3_domov_riadky`) – neuložené = inteligentné; rozbor riadkov Domova (`!` = vypnutý, zlé id = zlý tvar);
    /// `/api/nastavenia` ich ukáže v sekcii S3 a uloží; uloženie z TV zmení len svoju voľbu.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h215_volby_s3_v_slote_a_api() {
        use orchidea_tv::s3::{VolbaSerialov, VolbaVerzie};
        let v = VolbyS3::default();
        assert_eq!(
            (v.verzia(), v.serialy(), v.riadky()),
            (VolbaVerzie::Inteligentna, VolbaSerialov::Inteligentne, vec![])
        );
        assert!(!v.text().contains("s3_"), "neuložené sa nepíše");
        assert_eq!(
            rozober_riadky_domova(" pokracovat, !novinky;orchidea:dalsi-diel,pokracovat "),
            Some(vec![
                ("pokracovat".into(), true),
                ("novinky".into(), false),
                ("orchidea:dalsi-diel".into(), true)
            ])
        );
        assert_eq!(rozober_riadky_domova(""), Some(vec![]));
        assert_eq!(rozober_riadky_domova("dva slova"), None);
        assert_eq!(rozober_riadky_domova("!"), None);
        let t = "s3_verzia=FHD\ns3_serialy=vypnute\ns3_domov_riadky=a,!b\n";
        let q = VolbyS3::z_textu(t);
        assert_eq!(
            (q.verzia, q.serialy, q.domov_riadky.clone()),
            (
                Some(VolbaVerzie::Fhd),
                Some(VolbaSerialov::Vypnute),
                Some(vec![("a".into(), true), ("b".into(), false)])
            )
        );
        assert_eq!(VolbyS3::z_textu(&q.text()), q);
        // API: polia v sekcii S3, maska = terajšia voľba; uloženie
        let d = docasny("h215volby");
        let mut n = dalsie(&d, Arc::new(Mutex::new(Vec::new())));
        let polia: Vec<PoleApi> = n.sekcie(Jazyk::Sk).into_iter().flat_map(|s| s.polia).collect();
        let pole = |id: &str| polia.iter().find(|p| p.id == id).cloned().unwrap();
        assert_eq!(pole("s3_verzia").maska.as_deref(), Some("inteligentna"));
        assert_eq!(pole("s3_serialy").maska.as_deref(), Some("inteligentne"));
        assert_eq!(pole("s3_domov_riadky").maska, None);
        let e = n.uloz(&ziadost(&[("s3_verzia", "8k"), ("s3_domov_riadky", "a b")], &[])).unwrap_err();
        assert_eq!(stavy(&e), [("s3_verzia", StavPola::ZlyTvar), ("s3_domov_riadky", StavPola::ZlyTvar)]);
        n.uloz(&ziadost(&[("s3_verzia", "4k"), ("s3_domov_riadky", "x,!y")], &[])).unwrap();
        let ulozene = volby_s3(&crate::s3::Priecinok(d.join("DOMOV")));
        assert_eq!(ulozene.verzia, Some(VolbaVerzie::Uhd));
        assert_eq!(ulozene.serialy, None, "nezadané ostáva");
        assert_eq!(ulozene.riadky(), vec![("x".to_string(), true), ("y".to_string(), false)]);
        let polia: Vec<PoleApi> = n.sekcie(Jazyk::Sk).into_iter().flat_map(|s| s.polia).collect();
        let maska = |id: &str| polia.iter().find(|p| p.id == id).and_then(|p| p.maska.clone());
        assert_eq!(maska("s3_domov_riadky").as_deref(), Some("x,!y"));
        // uloženie z TV: len svoja voľba, ostatné ostávajú
        let m = crate::s3::Priecinok(d.join("DOMOV"));
        let (v, r) = uloz_volby_s3(Some(&m), |v| v.serialy = Some(VolbaSerialov::Vypnute));
        r.unwrap();
        assert_eq!((v.verzia, v.serialy), (Some(VolbaVerzie::Uhd), Some(VolbaSerialov::Vypnute)));
        assert_eq!(volby_s3(&m), v);
        // H238: stĺpce Moje zoznamy – predvolené 3, z API 4, zlý tvar odmietnutý; na karte a späť
        let polia: Vec<PoleApi> = n.sekcie(Jazyk::Sk).into_iter().flat_map(|s| s.polia).collect();
        let maska = |id: &str| polia.iter().find(|p| p.id == id).and_then(|p| p.maska.clone());
        assert_eq!(maska("s3_zoznamy_stlpce").as_deref(), Some("3"));
        let e = n.uloz(&ziadost(&[("s3_zoznamy_stlpce", "5")], &[])).unwrap_err();
        assert_eq!(stavy(&e), [("s3_zoznamy_stlpce", StavPola::ZlyTvar)]);
        n.uloz(&ziadost(&[("s3_zoznamy_stlpce", "4 stĺpce")], &[])).unwrap();
        let v4 = volby_s3(&m);
        assert_eq!(v4.stlpce_zoznamov(), orchidea_tv::s3::StlpceZoznamov::Styri);
        assert_eq!(v4.serialy, Some(VolbaSerialov::Vypnute), "ostatné voľby ostávajú");
        assert!(v4.text().contains("s3_zoznamy_stlpce=4\n"));
        assert_eq!(VolbyS3::z_textu(&v4.text()), v4);
        // H253: spustiť stanicu automaticky – predvolené áno (neuložené), z API nie, zlý tvar odmietnutý
        assert_eq!(maska("iptv_auto").as_deref(), Some("ano"));
        assert!(iptv_automaticky(&n.miesta.iptv));
        let e = n.uloz(&ziadost(&[("iptv_auto", "možno")], &[])).unwrap_err();
        assert_eq!(stavy(&e), [("iptv_auto", StavPola::ZlyTvar)]);
        n.uloz(&ziadost(&[("iptv_auto", "Nie")], &[])).unwrap();
        assert!(!iptv_automaticky(&n.miesta.iptv));
        n.uloz(&ziadost(&[("iptv_auto", "áno")], &[])).unwrap();
        assert!(iptv_automaticky(&n.miesta.iptv));
        // H408: kvalita filmov IPTV – predvolené Full HD (neuložené), z API 4k a späť, zlý tvar odmietnutý
        let kvalita = |n: &DalsieNastavenia| {
            let polia: Vec<PoleApi> = n.sekcie(Jazyk::Sk).into_iter().flat_map(|s| s.polia).collect();
            let p = polia.iter().find(|p| p.id == "iptv_kvalita_filmov").unwrap();
            (p.maska.clone().unwrap(), p.zadane)
        };
        assert_eq!(kvalita(&n), ("fhd".to_string(), false));
        assert!(!iptv_kvalita_4k(&n.miesta.iptv));
        let e = n.uloz(&ziadost(&[("iptv_kvalita_filmov", "8k")], &[])).unwrap_err();
        assert_eq!(stavy(&e), [("iptv_kvalita_filmov", StavPola::ZlyTvar)]);
        assert!(!iptv_kvalita_4k(&n.miesta.iptv), "zlý tvar nič neuloží");
        n.uloz(&ziadost(&[("iptv_kvalita_filmov", "4K")], &[])).unwrap();
        assert!(iptv_kvalita_4k(&n.miesta.iptv));
        assert_eq!(kvalita(&n), ("4k".to_string(), true));
        n.uloz(&ziadost(&[("iptv_kvalita_filmov", "Full HD")], &[])).unwrap();
        assert!(!iptv_kvalita_4k(&n.miesta.iptv));
        assert_eq!(kvalita(&n), ("fhd".to_string(), true));
        // H409: Nastavenia na TV zapisujú do toho istého slotu – webová stránka aj prehrávač vidia voľbu z TV
        uloz_iptv_kvalita_4k(&n.miesta.iptv, true).unwrap();
        assert_eq!(kvalita_iptv_pre_tv(&n.miesta.iptv), Some(true));
        assert!(iptv_kvalita_4k(&n.miesta.iptv));
        assert_eq!(kvalita(&n), ("4k".to_string(), true));
        uloz_iptv_kvalita_4k(&n.miesta.iptv, false).unwrap();
        assert_eq!(kvalita_iptv_pre_tv(&n.miesta.iptv), Some(false));
        assert_eq!(kvalita(&n), ("fhd".to_string(), true));
        assert_eq!(
            [
                rozober_kvalitu("UHD"),
                rozober_kvalitu("2160p"),
                rozober_kvalitu(" fhd "),
                rozober_kvalitu("1080p")
            ],
            [Some(true), Some(true), Some(false), Some(false)]
        );
        assert_eq!((rozober_kvalitu("hd"), rozober_kvalitu("")), (None, None));
        zabudni_volby_s3();
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H222 (vlastník 11. 12. 14:41):** Seriály – nová hodnota `bez_prestavky` v slote, `/api/nastavenia`
    /// a API-TOKENY.TXT; starý kľúč (`inteligentne`, `zapnute` z H215) aj neznáma hodnota na karte = Inteligentne
    /// (po 5 dieloch bez klávesu otázka), Bez prestávky otázku nemá.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h222_serialy_bez_prestavky() {
        use orchidea_tv::s3::{PocitadloDielov, VolbaSerialov};
        let serialy = |t: &str| VolbyS3::z_textu(t).serialy();
        assert_eq!(serialy("s3_serialy=bez_prestavky\n"), VolbaSerialov::BezPrestavky);
        assert_eq!(serialy("s3_serialy=Bez prestávky\n"), VolbaSerialov::BezPrestavky);
        assert_eq!(serialy("s3_serialy=inteligentne\n"), VolbaSerialov::Inteligentne, "starý kľúč");
        assert_eq!(serialy("s3_serialy=zapnute\n"), VolbaSerialov::Inteligentne);
        assert_eq!(serialy("s3_serialy=neviem\n"), VolbaSerialov::Inteligentne, "neznáma hodnota");
        assert_eq!(serialy(""), VolbaSerialov::Inteligentne, "bez kľúča");
        let q = VolbyS3 { serialy: Some(VolbaSerialov::BezPrestavky), ..Default::default() };
        assert!(q.text().contains("s3_serialy=bez_prestavky\n"));
        assert_eq!(VolbyS3::z_textu(&q.text()), q);
        // správanie: starý kľúč ako Inteligentne – 5. diel bez klávesu s otázkou; Bez prestávky nikdy; ďalší diel
        // sám a pamäť seriálu pri oboch
        let mut p = PocitadloDielov::default();
        for _ in 0..4 {
            p.po_prehravaci(true, false);
        }
        assert!(p.otazka(serialy("s3_serialy=inteligentne\n")));
        assert!(p.otazka(serialy("s3_serialy=neviem\n")));
        assert!(!p.otazka(VolbaSerialov::BezPrestavky));
        assert!(VolbaSerialov::BezPrestavky.zapnute() && !VolbaSerialov::Vypnute.zapnute());
        // API: maska, uloženie novej hodnoty, zlá hodnota = zlý tvar
        let d = docasny("h222serialy");
        let mut n = dalsie(&d, Arc::new(Mutex::new(Vec::new())));
        let e = n.uloz(&ziadost(&[("s3_serialy", "celu noc")], &[])).unwrap_err();
        assert_eq!(stavy(&e), [("s3_serialy", StavPola::ZlyTvar)]);
        n.uloz(&ziadost(&[("s3_serialy", "bez_prestavky")], &[])).unwrap();
        let m = crate::s3::Priecinok(d.join("DOMOV"));
        assert_eq!(volby_s3(&m).serialy, Some(VolbaSerialov::BezPrestavky));
        let polia: Vec<PoleApi> = n.sekcie(Jazyk::Sk).into_iter().flat_map(|s| s.polia).collect();
        let pole = polia.iter().find(|p| p.id == "s3_serialy").unwrap();
        assert_eq!(pole.maska.as_deref(), Some("bez_prestavky"));
        assert!(pole.popis.contains("bez_prestavky"), "{}", pole.popis);
        // API-TOKENY.TXT: vzor pozná novú hodnotu, súbor ju prenesie
        assert!(crate::api_tokeny::vzor_suboru().contains("bez_prestavky"));
        let z = crate::api_tokeny::dalsie_zo_suboru("s3_serialy=bez_prestavky\r\n");
        assert_eq!(z.hodnoty, [("s3_serialy".to_string(), "bez_prestavky".to_string())]);
        zabudni_volby_s3();
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H193:** voľba „Inteligentný výber“ – rozbor textu, slot (neuložená = predvolená zapnutá; poradie ostáva)
    /// a uloženie z nastavení S3 na TV.
    #[test]
    fn h193_inteligentny_vyber_v_slote() {
        assert_eq!(rozober_vyber("Inteligentní výběr"), Some(true));
        assert_eq!(rozober_vyber(" smart "), Some(true));
        assert_eq!(rozober_vyber("Server"), Some(false));
        assert_eq!(rozober_vyber("cs"), None);
        let p = PoradieJazykov::default();
        assert_eq!(p.inteligentny(), (true, true), "predvolený");
        assert!(!p.text().contains("vyber_"), "neuložená voľba sa nepíše");
        let t = "zvuk=sk,cs\ntitulky=cs\nvyber_zvuku=server\n";
        let q = PoradieJazykov::z_textu(t);
        assert_eq!(
            (q.inteligentny_zvuk, q.inteligentne_titulky, q.inteligentny()),
            (Some(false), None, (false, true))
        );
        assert_eq!(PoradieJazykov::z_textu(&q.text()), q);
        let d = docasny("h193vyber");
        let m = crate::s3::Priecinok(d.clone());
        uloz_vyber_jazyka(&m, false, false).unwrap();
        uloz_vyber_jazyka(&m, true, true).unwrap();
        let r = poradie_jazykov(&m);
        assert_eq!((r.inteligentny_zvuk, r.inteligentne_titulky), (Some(true), Some(false)));
        assert_eq!(r.zvuk, PoradieJazykov::default().zvuk, "poradie ostáva");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h79_sekcie_overenie_a_ulozenie() {
        let d = docasny("ulozenie");
        let otazky = Arc::new(Mutex::new(Vec::new()));
        let mut n = dalsie(&d, otazky.clone());
        std::fs::create_dir_all(d.join("koren")).unwrap();
        std::fs::write(d.join("koren").join(SUBOR_NASTAVENIA), "# x\nmeno=obyvacka\njazyk=sk\n").unwrap();
        let ids: Vec<&str> = n.sekcie(Jazyk::Sk).iter().flat_map(|s| s.polia.iter().map(|p| p.id)).collect();
        assert_eq!(ids, POLIA);
        assert!(n.sekcie(Jazyk::Sk).iter().flat_map(|s| s.polia.iter()).all(|p| !p.zadane));
        // zlý tvar: nič sa neuloží, žiadna otázka do siete
        let e = n
            .uloz(&ziadost(
                &[
                    ("s3_adresa", "zly server"),
                    ("pocasie_obec", "Belá"),
                    ("jazyky_zvuku", "čeština"),
                    ("wifi_heslo", HESLO_WIFI),
                    ("doplnok_adresa", "ftp://x"),
                ],
                &[],
            ))
            .unwrap_err();
        assert_eq!(
            stavy(&e),
            [
                ("s3_adresa", StavPola::ZlyTvar),
                ("pocasie_obec", StavPola::Viacznacne),
                ("doplnok_adresa", StavPola::ZlyTvar),
                ("jazyky_zvuku", StavPola::ZlyTvar),
                ("wifi", StavPola::Chybajuce)
            ]
        );
        assert!(otazky.lock().unwrap().is_empty());
        // odmietnutý server S3: nič sa neuloží (ani obec)
        let e =
            n.uloz(&ziadost(&[("s3_adresa", "10.0.0.5:2"), ("pocasie_obec", "Žilina")], &[])).unwrap_err();
        assert_eq!(stavy(&e), [("s3_adresa", StavPola::Neplatne)]);
        assert_eq!(crate::pocasie_domova::citaj(&n.miesta.domov).unwrap(), None);
        // všetko naraz
        let v = n
            .uloz(&ziadost(
                &[
                    ("s3_adresa", "10.0.0.5:1"),
                    ("iptv_adresa", "http://iptv.example:8080"),
                    ("iptv_meno", "pouzivatel"),
                    ("iptv_heslo", HESLO),
                    ("iptv_skryte", "Šport, Deti"),
                    ("pocasie_obec", "zilina"),
                    ("doplnok_adresa", "https://doplnok.example/tajny-token-123/manifest.json"),
                    ("jazyky_zvuku", "sk, cs, en, pôvodný"),
                    ("vyber_zvuku", "Inteligentný"),
                    ("vyber_titulkov", "server"),
                    ("wifi", "Domov"),
                    ("wifi_heslo", HESLO_WIFI),
                ],
                &[],
            ))
            .unwrap();
        assert_eq!(
            stavy(&v),
            [
                ("s3_adresa", StavPola::Ulozene),
                ("iptv", StavPola::UlozeneBezOverenia),
                ("iptv_skryte", StavPola::UlozeneBezOverenia),
                ("pocasie_obec", StavPola::Ulozene),
                ("doplnok_adresa", StavPola::Ulozene),
                ("jazyky", StavPola::UlozeneBezOverenia),
                ("wifi", StavPola::UlozeneBezOverenia)
            ]
        );
        let m = &n.miesta.clone();
        assert_eq!(crate::s3::adresa_servera(&m.s3).unwrap().as_deref(), Some("http://10.0.0.5:1"));
        let z = ZoznamZdrojov::nacitaj(&mut crate::iptv::UlozenieIptv(m.iptv.clone())).unwrap();
        assert!(
            matches!(&z.zdroje[..], [x] if matches!(&x.zdroj, Zdroj::Xtream { heslo, .. } if heslo == HESLO))
        );
        assert_eq!(skryte_skupiny(&m.iptv), ["Šport", "Deti"]);
        assert!(
            matches!(crate::pocasie_domova::citaj(&m.domov).unwrap(), Some(VolbaPocasia::Miesto(p)) if p.obec == "Žilina")
        );
        let j = poradie_jazykov(&m.domov);
        assert_eq!(
            (j.zvuk.join(","), j.titulky.join(","), j.ulozene),
            ("sk,cs,en,povodny".into(), "cs,sk,en,povodny".into(), true)
        );
        // H193: výber zvuku inteligentný, titulky podľa nastavení S3
        assert_eq!((j.inteligentny_zvuk, j.inteligentne_titulky), (Some(true), Some(false)));
        let t = std::fs::read_to_string(d.join("koren").join(SUBOR_NASTAVENIA)).unwrap();
        assert!(
            t.contains("meno=obyvacka\n") && t.contains("wifi=Domov\n") && !t.contains(HESLO_WIFI),
            "{t}"
        );
        // GET: zadané, heslá len maskou
        let s = n.sekcie(Jazyk::Sk);
        let pole = |id: &str| s.iter().flat_map(|x| x.polia.iter()).find(|p| p.id == id).unwrap().clone();
        // H89: šetrič sa v tejto skúške nezadáva (h89_setric_v_api)
        assert!(
            POLIA
                .iter()
                .filter(|id| {
                    **id != "iptv_xmltv"
                        && !id.starts_with("setric_")
                        && **id != "vzhlad_obdobia"
                        && **id != "okraje_tv"
                        // H239: priestorový zvuk do TV sa tu nezadáva (h239_zvuk_vystup_v_api)
                        && **id != "zvuk_vystup"
                        // H215: voľby S3 sa tu nezadávajú (h215_volby_s3_v_slote_a_api)
                        && (!id.starts_with("s3_") || **id == "s3_adresa")
                        // H253: spustiť stanicu automaticky – tamtiež
                        && **id != "iptv_auto"
                        // H408: kvalita filmov IPTV – tamtiež
                        && **id != "iptv_kvalita_filmov"
                })
                .all(|id| pole(id).zadane),
            "všetko zadané"
        );
        assert_eq!(pole("iptv_heslo").maska.as_deref(), Some("…5521"));
        assert_eq!(pole("wifi_heslo").maska, None);
        assert_eq!(pole("pocasie_obec").maska.as_deref(), Some("Žilina"));
        assert_eq!(pole("jazyky_zvuku").maska.as_deref(), Some("sk → cs → en → pôvodný"));
        assert_eq!(pole("vyber_zvuku").maska.as_deref(), Some("inteligentný výber"));
        assert_eq!(pole("vyber_titulkov").maska.as_deref(), Some("podľa nastavení S3"));
        let vsetko = format!("{s:?}");
        assert!(
            !vsetko.contains(HESLO) && !vsetko.contains("tajny-token") && !vsetko.contains("iptv.example")
        );
        // zmena hesla Xtream bez adresy = ten istý zdroj; ten istý doplnok znova = uložené bez otázky
        let pred = otazky.lock().unwrap().len();
        let v = n
            .uloz(&ziadost(
                &[
                    ("iptv_heslo", "nove-heslo-1234"),
                    ("doplnok_adresa", "https://doplnok.example/tajny-token-123/manifest.json"),
                ],
                &["iptv_skryte", "jazyky"],
            ))
            .unwrap();
        assert_eq!(
            stavy(&v),
            [
                ("iptv", StavPola::UlozeneBezOverenia),
                ("iptv_skryte", StavPola::Odobrate),
                ("doplnok_adresa", StavPola::UlozeneBezOverenia),
                ("jazyky", StavPola::Odobrate)
            ]
        );
        assert_eq!(otazky.lock().unwrap().len(), pred, "bez otázky do siete");
        let z2 = ZoznamZdrojov::nacitaj(&mut crate::iptv::UlozenieIptv(m.iptv.clone())).unwrap();
        assert!(z2.zdroje.len() == 1 && z2.zdroje[0].id == z.zdroje[0].id);
        assert!(skryte_skupiny(&m.iptv).is_empty() && !poradie_jazykov(&m.domov).ulozene);
        // M3U s XMLTV = nový zdroj; iný server S3 neoverený pri spárovanom = nič sa nezmení
        let v = n
            .uloz(&ziadost(
                &[("iptv_adresa", "http://zoznam.example/a.m3u"), ("iptv_xmltv", "http://epg.example/x.xml")],
                &[],
            ))
            .unwrap();
        assert_eq!(stavy(&v), [("iptv", StavPola::UlozeneBezOverenia)]);
        let e = n.uloz(&ziadost(&[("s3_adresa", "10.0.0.9:3")], &[])).unwrap_err();
        assert_eq!(stavy(&e), [("s3_adresa", StavPola::Nedostupne)]);
        assert_eq!(crate::s3::adresa_servera(&m.s3).unwrap().as_deref(), Some("http://10.0.0.5:1"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H409:** voľba „Kvalita filmov“ pre Nastavenia na TV – neuložená = Full HD, zápis z TV a čítanie tým istým
    /// slotom ako webová stránka a prehrávač; miesto, ktoré sa nedá otvoriť = `None` (riadok sa neukáže).
    #[test]
    fn h409_kvalita_iptv_z_tv() {
        let d = docasny("h409");
        let m = crate::s3::Priecinok(d.join("IPTV"));
        assert_eq!(kvalita_iptv_pre_tv(&m), Some(false), "predvolené Full HD");
        uloz_iptv_kvalita_4k(&m, true).unwrap();
        assert_eq!(kvalita_iptv_pre_tv(&m), Some(true));
        assert!(iptv_kvalita_4k(&m), "prehrávač číta ten istý slot");
        assert_eq!(citaj_slot(&d.join("IPTV"), SLOT_KVALITA_IPTV).unwrap().unwrap(), b"4k");
        uloz_iptv_kvalita_4k(&m, false).unwrap();
        assert_eq!(citaj_slot(&d.join("IPTV"), SLOT_KVALITA_IPTV).unwrap().unwrap(), b"fhd");
        assert_eq!(kvalita_iptv_pre_tv(&m), Some(false));
        assert!(!iptv_kvalita_4k(&m));
        // nečitateľný obsah slotu = predvolené Full HD
        zapis_slot(&d.join("IPTV"), SLOT_KVALITA_IPTV, b"8k").unwrap();
        assert_eq!(kvalita_iptv_pre_tv(&m), Some(false));
        // miesto, ktoré sa nedá otvoriť (súbor namiesto priečinka)
        std::fs::write(d.join("subor"), b"x").unwrap();
        let zle = crate::s3::Priecinok(d.join("subor").join("IPTV"));
        assert_eq!(kvalita_iptv_pre_tv(&zle), None);
        assert!(uloz_iptv_kvalita_4k(&zle, true).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
