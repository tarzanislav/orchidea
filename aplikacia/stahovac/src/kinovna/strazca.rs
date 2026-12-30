//! **Strážca požiadaviek na server Kinovny.** Cez [`PrenosSoStrazcom`] ide každá požiadavka programu okrem samotného
//! filmu, takže žiadna časť programu ho neobíde:
//!
//! - počíta požiadavky podľa druhu ([`Druh`]) a každý druh má denný strop; počty dňa sú na disku, reštart programu ich
//!   nevynuluje. Keď sa zapísať nedajú, platí len [`ZLOMOK`]-ina stropu;
//! - po odmietnutí (429, 503) stojí všetko: odstup rastie od minúty po šesť hodín, dlhší čas od servera platí.
//!   Prehrávanie začína od [`PRVY_ODSTUP_HRY_S`], lebo naň čaká človek;
//! - po chybe servera (iné 5xx, stratená odpoveď) stojí to, čo zlyhalo, a po troch rôznych veciach za sebou celý druh.
//!   Pokazený server tak nedostáva otázky dookola a jeden pokazený titul nezastaví ostatné;
//! - čo sa zastaví, sa **nepošle**, volajúci dostane [`Chyba::Odlozene`];
//! - prihlásenie a obnova tokenu sa nezastavia nikdy (stratený token = nové párovanie). Hlásenie miesta a koniec prúdu
//!   nečakajú na odstup (server by držal prúd, ktorý nikto nepozerá), strop však majú.

use lyra_s3::klient::{Odpoved, Prenos};
use lyra_s3::{Chyba, PREDPONA, typy::rozober_retry_after};
use orchidea_media::json::{self, Json};
use orchidea_siet::http::{Metoda, Url};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub const SUBOR: &str = "kinovna-poziadavky.txt";
const DEN_S: i64 = 86_400;
/// Odstup po odmietnutí: prvý a najdlhší.
const PRVY_ODSTUP_S: i64 = 60;
const PRVY_ODSTUP_HRY_S: i64 = 10;
const NAJDLHSI_ODSTUP_S: i64 = 6 * 3600;
/// Odstup po chybe servera. Dlhší nemá zmysel: samé od seba sa program na nič z toho nepýta, vždy čaká človek.
const PRVA_CHYBA_S: i64 = 30;
const NAJDLHSIA_CHYBA_S: i64 = 600;
/// Bez spojenia server nič nedostal (počítač sa práve zobudil), stačí krátky odstup.
const BEZ_SPOJENIA_S: i64 = 3;
/// Po toľkých rôznych zlyhaniach za sebou stojí celý druh.
const ZLYHANI_DRUHU: u32 = 3;
/// Keď sa počty nedajú zapísať, reštart ich vynuluje; preto platí len takýto diel stropu.
const ZLOMOK: u32 = 10;
/// Počty sa na disk píšu najviac tak často; pred stranou zoznamu a plánom vždy.
const ZAPIS_PO: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Druh {
    /// strana zoznamu titulov
    Zoznam,
    /// podrobnosti titulu, série a diely
    Podrobnosti,
    Obrazky,
    /// plán prehrávania a titulky
    Prehravanie,
    /// hlásenie miesta a koniec prúdu
    Miesto,
    /// prihlásenie, prehľad, zoznamy, označenia
    Ostatne,
}

const DRUHOV: usize = 6;
/// Meno v zápise a v odpovedi mosta, najviac za deň.
const DRUHY: [(Druh, &str, u32); DRUHOV] = [
    (Druh::Zoznam, "zoznam", 200),
    (Druh::Podrobnosti, "podrobnosti", 300),
    (Druh::Obrazky, "obrazky", 3_000),
    (Druh::Prehravanie, "prehravanie", 600),
    (Druh::Miesto, "miesto", 3_000),
    (Druh::Ostatne, "ostatne", 400),
];

/// Čo smie požiadavku zastaviť.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Brzda {
    Nic,
    Strop,
    StropAjOdstup,
}

/// Požiadavka očami strážcu.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Otazka {
    druh: Druh,
    brzda: Brzda,
    /// čoho sa týka: podľa toho sa spozná tá istá otázka po chybe
    ciel: String,
}

impl Otazka {
    fn nova(cesta: &str, telo: Option<&[u8]>) -> Otazka {
        let c = cesta.split_once(PREDPONA).map_or(cesta, |(_, c)| c);
        let c = c.split('?').next().unwrap_or(c);
        let useky: Vec<&str> = c.split('/').filter(|u| !u.is_empty()).collect();
        let (druh, brzda) = match useky.as_slice() {
            ["auth", ..] => (Druh::Ostatne, Brzda::Nic),
            ["items"] => (Druh::Zoznam, Brzda::StropAjOdstup),
            ["items", _] | ["items", _, "children"] => (Druh::Podrobnosti, Brzda::StropAjOdstup),
            ["images", ..] => (Druh::Obrazky, Brzda::StropAjOdstup),
            ["playback", "progress"] | ["hls", ..] => (Druh::Miesto, Brzda::Strop),
            ["playback" | "stream" | "subtitles", ..] => (Druh::Prehravanie, Brzda::StropAjOdstup),
            _ => (Druh::Ostatne, Brzda::StropAjOdstup),
        };
        let mut ciel = c.to_string();
        if druh == Druh::Prehravanie
            && let Some(j) = telo.and_then(|t| json::rozober(t).ok())
        {
            // cesta plánu je pre všetky tituly rovnaká; iná verzia alebo zvuk je iná otázka
            for k in ["media_item_id", "media_file_id", "audio_stream"] {
                ciel += &format!("|{}", j.kluc(k).map(Json::zapis).unwrap_or_default());
            }
        }
        Otazka { druh, brzda, ciel }
    }

    fn je_prihlasenie(&self) -> bool {
        self.brzda == Brzda::Nic
    }
}

/// Zlyhania za sebou a dokedy sa preto nič neposiela (UTC s).
#[derive(Debug, Default, Clone, Copy)]
struct Zlyhania {
    kolko: u32,
    stoji_do: i64,
}

impl Zlyhania {
    /// `poradie` od 1.
    fn stoj(&mut self, poradie: u32, prvy: i64, teraz: i64) {
        let dalsi = PRVA_CHYBA_S << poradie.saturating_sub(1).min(5);
        let odstup = if poradie <= 1 { prvy } else { dalsi };
        self.stoji_do = teraz + odstup.min(NAJDLHSIA_CHYBA_S);
    }
}

#[derive(Debug, Default)]
struct Stav {
    den: i64,
    pocty: [u32; DRUHOV],
    odmietnute: u32,
    /// odstup po odmietnutí (UTC s) pre prehrávanie a pre všetko ostatné, a koľko odmietnutí bolo za sebou
    hra_od: i64,
    odstup_do: i64,
    za_sebou: u32,
    /// kedy najskôr server sám dovolil prísť (`Retry-After`)
    server_do: i64,
    /// poradie poslednej požiadavky a posledné vydané, keď server odmietol
    poradie: u64,
    odmietnute_pri: u64,
    ciele: HashMap<(Druh, String), Zlyhania>,
    druhy: [Zlyhania; DRUHOV],
    bez_spojenia_do: i64,
    /// obnova tokenu naposledy zlyhala: odpoveď 401 je potom tiež len chyba servera
    bez_tokenu: bool,
    zmena: bool,
    zapisane: Option<Instant>,
    nezapisatelne: bool,
}

/// Ako požiadavka dopadla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Vysledok {
    Odpoved(u16, Option<u64>),
    /// požiadavka odišla, odpoveď neprišla
    Stratena,
    BezSpojenia,
}

impl Stav {
    fn dnes(&mut self, teraz: i64) {
        let den = teraz.div_euclid(DEN_S);
        if den > self.den {
            (self.pocty, self.odmietnute) = ([0; DRUHOV], 0);
        }
        // hodiny posunuté späť počty nevynulujú, len deň opravia
        self.den = den;
        // z času, keď boli hodiny počítača v budúcnosti, nesmie ostať odstup na roky
        let najviac = teraz + NAJDLHSI_ODSTUP_S;
        for c in [&mut self.hra_od, &mut self.odstup_do, &mut self.server_do] {
            *c = (*c).min(najviac);
        }
    }

    fn strop(&self, d: Druh) -> u32 {
        let najviac = DRUHY[d as usize].2;
        if self.nezapisatelne { najviac / ZLOMOK } else { najviac }
    }

    /// Dokedy otázka čaká kvôli tomu, čo server odpovedal predtým.
    fn stoji_do(&self, o: &Otazka) -> i64 {
        let odmietnutie = if o.druh == Druh::Prehravanie { self.hra_od } else { self.odstup_do };
        let ciel = self.ciele.get(&(o.druh, o.ciel.clone())).map_or(0, |z| z.stoji_do);
        odmietnutie.max(ciel).max(self.druhy[o.druh as usize].stoji_do).max(self.bez_spojenia_do)
    }

    /// Poradie požiadavky pre [`Self::dopadla`]; `Err` = o koľko to má zmysel skúsiť znova.
    fn pusti(&mut self, o: &Otazka, teraz: i64) -> Result<u64, Duration> {
        self.dnes(teraz);
        let i = o.druh as usize;
        let za = |s: i64| Duration::from_secs(s.max(1).unsigned_abs());
        if o.brzda == Brzda::StropAjOdstup {
            let stoji_do = self.stoji_do(o);
            if teraz < stoji_do {
                return Err(za(stoji_do - teraz));
            }
        }
        if o.brzda != Brzda::Nic && self.pocty[i] >= self.strop(o.druh) {
            return Err(za((self.den + 1) * DEN_S - teraz));
        }
        self.pocty[i] += 1;
        self.poradie += 1;
        self.zmena = true;
        Ok(self.poradie)
    }

    fn dopadla(&mut self, o: &Otazka, poradie: u64, v: Vysledok, teraz: i64) {
        self.dnes(teraz);
        match v {
            Vysledok::Odpoved(200..=399, _) => self.podarila_sa(o, poradie, teraz),
            Vysledok::Odpoved(429 | 503, retry_after) => self.odmietol(o, poradie, retry_after, teraz),
            Vysledok::Odpoved(500.., _) => {
                self.bez_tokenu |= o.je_prihlasenie();
                self.zlyhala(
                    o,
                    if o.druh == Druh::Prehravanie { PRVY_ODSTUP_HRY_S } else { PRVA_CHYBA_S },
                    teraz,
                );
            }
            Vysledok::Odpoved(401, _) if self.bez_tokenu && !o.je_prihlasenie() => {
                self.zlyhala(o, PRVA_CHYBA_S, teraz);
            }
            // server žije a otázku odmietol vedome; dookola ju nepustí karta a denný strop
            Vysledok::Odpoved(..) => {}
            Vysledok::Stratena => self.zlyhala(o, BEZ_SPOJENIA_S, teraz),
            Vysledok::BezSpojenia => self.bez_spojenia_do = teraz + BEZ_SPOJENIA_S,
        }
    }

    fn podarila_sa(&mut self, o: &Otazka, poradie: u64, teraz: i64) {
        if o.je_prihlasenie() {
            self.bez_tokenu = false;
            self.ciele.clear();
            self.druhy = Default::default();
        }
        self.ciele.remove(&(o.druh, o.ciel.clone()));
        self.druhy[o.druh as usize] = Zlyhania::default();
        // odpoveď na otázku, ktorá odišla ešte pred odmietnutím, o ňom nič nehovorí
        if poradie > self.odmietnute_pri && self.za_sebou > 0 {
            self.za_sebou = 0;
            let najneskor = self.server_do.max(teraz);
            (self.hra_od, self.odstup_do) = (self.hra_od.min(najneskor), self.odstup_do.min(najneskor));
            self.zmena = true;
        }
    }

    fn odmietol(&mut self, o: &Otazka, poradie: u64, retry_after: Option<u64>, teraz: i64) {
        self.odmietnute += 1;
        // hlásenie miesta chodí aj počas odstupu a dve otázky mohli odísť naraz: to nie je ďalšie odmietnutie za sebou
        if self.za_sebou == 0 || o.brzda == Brzda::StropAjOdstup && poradie > self.odmietnute_pri {
            self.za_sebou += 1;
        }
        self.odmietnute_pri = self.poradie;
        let server = retry_after.and_then(|s| i64::try_from(s).ok()).unwrap_or(0).min(NAJDLHSI_ODSTUP_S);
        self.server_do = self.server_do.max(teraz + server);
        let nasobok = 1 << (self.za_sebou - 1).min(9);
        let najviac = teraz + NAJDLHSI_ODSTUP_S;
        for (c, prvy) in [(&mut self.hra_od, PRVY_ODSTUP_HRY_S), (&mut self.odstup_do, PRVY_ODSTUP_S)] {
            if teraz >= *c {
                *c = (teraz + prvy * nasobok).min(najviac);
            }
            *c = (*c).max(self.server_do);
        }
        self.zmena = true;
    }

    fn zlyhala(&mut self, o: &Otazka, prvy: i64, teraz: i64) {
        if self.ciele.len() >= 200 {
            self.ciele.retain(|_, z| z.stoji_do > teraz);
        }
        let ciel = self.ciele.entry((o.druh, o.ciel.clone())).or_default();
        ciel.kolko += 1;
        let novy = ciel.kolko == 1;
        ciel.stoj(ciel.kolko, prvy, teraz);
        let druh = &mut self.druhy[o.druh as usize];
        // jedna pokazená vec druh nezastaví, koľkokrát by zlyhala
        if novy || druh.kolko >= ZLYHANI_DRUHU {
            druh.kolko += 1;
        }
        if druh.kolko >= ZLYHANI_DRUHU {
            druh.stoj(druh.kolko + 1 - ZLYHANI_DRUHU, prvy, teraz);
        }
    }

    fn text(&self) -> String {
        let pocty = DRUHY.iter().map(|(d, meno, _)| format!("{meno}={}\n", self.pocty[*d as usize]));
        format!(
            "den={}\nodmietnute={}\nhra_od={}\nodstup_do={}\nserver_do={}\nza_sebou={}\n{}",
            self.den,
            self.odmietnute,
            self.hra_od,
            self.odstup_do,
            self.server_do,
            self.za_sebou,
            pocty.collect::<String>()
        )
    }

    fn z_textu(t: &str) -> Stav {
        let mut s = Stav::default();
        for (k, h) in t.lines().filter_map(|r| r.split_once('=')) {
            let cislo = h.parse::<i64>().unwrap_or(0);
            let male = u32::try_from(cislo).unwrap_or(0);
            match k {
                "den" => s.den = cislo,
                "odmietnute" => s.odmietnute = male,
                "hra_od" => s.hra_od = cislo,
                "odstup_do" => s.odstup_do = cislo,
                "server_do" => s.server_do = cislo,
                "za_sebou" => s.za_sebou = male,
                k => {
                    if let Some(i) = DRUHY.iter().position(|d| d.1 == k) {
                        s.pocty[i] = male;
                    }
                }
            }
        }
        s
    }
}

pub struct Strazca {
    subor: PathBuf,
    stav: Mutex<Stav>,
}

impl std::fmt::Debug for Strazca {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Strazca({:?})", self.zamok().pocty)
    }
}

impl Strazca {
    /// `subor` = počty dňa na disku.
    pub fn novy(subor: PathBuf) -> Arc<Strazca> {
        let stav = Stav::z_textu(&std::fs::read_to_string(&subor).unwrap_or_default());
        Arc::new(Strazca { subor, stav: Mutex::new(stav) })
    }

    fn zamok(&self) -> MutexGuard<'_, Stav> {
        self.stav.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Počty dneška pre Nastavenia: koľko sa poslalo, podľa druhu, a koľkokrát server odmietol.
    pub fn json(&self) -> Json {
        let mut s = self.zamok();
        s.dnes(crate::system::teraz());
        let mut v: Vec<(String, Json)> =
            DRUHY.iter().map(|(d, meno, _)| (meno.to_string(), s.pocty[*d as usize].into())).collect();
        v.push(("odmietnute".into(), s.odmietnute.into()));
        Json::Objekt(v)
    }

    /// Počty sa nedajú zapísať na disk, preto platia menšie stropy.
    pub fn nezapisatelne(&self) -> bool {
        self.zamok().nezapisatelne
    }

    /// Zapíše počty na disk, ak sa zmenili; `hned` = nečakať na odstup zápisov.
    pub fn uloz(&self, hned: bool) {
        let text = {
            let mut s = self.zamok();
            if !s.zmena || !hned && s.zapisane.is_some_and(|z| z.elapsed() < ZAPIS_PO) {
                return;
            }
            (s.zmena, s.zapisane) = (false, Some(Instant::now()));
            s.text()
        };
        let _ = self.subor.parent().map(std::fs::create_dir_all);
        let r = crate::pamat::vymen(&self.subor, &text);
        self.zamok().nezapisatelne = r.is_err();
    }
}

/// Prenos, ktorý sa pred každou požiadavkou opýta strážcu.
pub struct PrenosSoStrazcom {
    pub vnutro: Box<dyn Prenos + Send>,
    pub strazca: Arc<Strazca>,
}

impl Prenos for PrenosSoStrazcom {
    fn posli(
        &mut self,
        metoda: Metoda,
        url: &Url,
        polia: &[(&str, &str)],
        telo: Option<&[u8]>,
    ) -> Result<Odpoved, Chyba> {
        let o = Otazka::nova(&url.cesta, telo);
        let pustene = self.strazca.zamok().pusti(&o, crate::system::teraz());
        let poradie = pustene.map_err(Chyba::Odlozene)?;
        // počet je na disku skôr než odpoveď: pád programu ho nesmie vynulovať
        self.strazca.uloz(matches!(o.druh, Druh::Zoznam | Druh::Prehravanie));
        let r = self.vnutro.posli(metoda, url, polia, telo);
        let v = match &r {
            Ok(x) => {
                let retry_after = x.hlavicka.pole("retry-after").and_then(rozober_retry_after);
                Vysledok::Odpoved(x.stav(), retry_after)
            }
            Err(Chyba::Siet { odoslane: true, .. }) => Vysledok::Stratena,
            Err(Chyba::Siet { odoslane: false, .. }) => Vysledok::BezSpojenia,
            Err(_) => return r,
        };
        self.strazca.zamok().dopadla(&o, poradie, v, crate::system::teraz());
        r
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const T: i64 = 1_798_300_000;

    fn otazka(c: &str) -> Otazka {
        Otazka::nova(&format!("/api/v1/{c}"), None)
    }

    /// Pustí otázku a server na ňu takto odpovie; `false` = nepustila sa.
    fn skus(s: &mut Stav, o: &Otazka, v: Vysledok, teraz: i64) -> bool {
        let r = s.pusti(o, teraz);
        r.map(|p| s.dopadla(o, p, v, teraz)).is_ok()
    }

    const DOBRE: Vysledok = Vysledok::Odpoved(200, None);
    const ZLE: Vysledok = Vysledok::Odpoved(500, None);

    #[test]
    fn druhy_podla_cesty() {
        for (c, druh, brzda) in [
            ("/api/v1/items?kind=movie&cursor=a%2Fb", Druh::Zoznam, Brzda::StropAjOdstup),
            ("/kino/api/v1/items/a%2Fb", Druh::Podrobnosti, Brzda::StropAjOdstup),
            ("/api/v1/items/7/children", Druh::Podrobnosti, Brzda::StropAjOdstup),
            ("/api/v1/items/7/watched", Druh::Ostatne, Brzda::StropAjOdstup),
            ("/api/v1/images/p1?w=320", Druh::Obrazky, Brzda::StropAjOdstup),
            ("/api/v1/playback/plan", Druh::Prehravanie, Brzda::StropAjOdstup),
            ("/api/v1/subtitles/t1.vtt?sig=x", Druh::Prehravanie, Brzda::StropAjOdstup),
            ("/api/v1/playback/progress", Druh::Miesto, Brzda::Strop),
            ("/api/v1/hls/r1", Druh::Miesto, Brzda::Strop),
            ("/api/v1/auth/refresh", Druh::Ostatne, Brzda::Nic),
            ("/api/v1/home", Druh::Ostatne, Brzda::StropAjOdstup),
            ("/health", Druh::Ostatne, Brzda::StropAjOdstup),
        ] {
            let o = Otazka::nova(c, None);
            assert_eq!((o.druh, o.brzda), (druh, brzda), "{c}");
        }
        assert!(DRUHY.iter().enumerate().all(|(i, d)| d.0 as usize == i));
        let plan = |t: &str| Otazka::nova("/api/v1/playback/plan", Some(t.as_bytes()));
        let a = plan(r#"{"media_item_id":"a","start_ms":1}"#);
        assert_eq!(a, plan(r#"{"media_item_id":"a","start_ms":9}"#));
        assert_ne!(a, plan(r#"{"media_item_id":"a","media_file_id":"v2"}"#), "iná verzia je iná otázka");
    }

    #[test]
    fn strop_dna_prezije_restart() {
        let (detail, obrazok) = (otazka("items/7"), otazka("images/7"));
        let mut s = Stav::default();
        for _ in 0..300 {
            assert!(skus(&mut s, &detail, DOBRE, T));
        }
        let mut s = Stav::z_textu(&s.text());
        let zajtra = s.pusti(&detail, T).unwrap_err().as_secs() as i64;
        assert_eq!((T + zajtra) % DEN_S, 0);
        assert!(s.pusti(&obrazok, T).is_ok(), "každý druh má svoj strop");
        assert!(s.pusti(&detail, T + zajtra).is_ok());
        assert_eq!(s.pocty, [0, 1, 0, 0, 0, 0], "nový deň");
    }

    #[test]
    fn strop_ma_aj_prehravanie_a_miesto() {
        for (c, najviac) in [("playback/plan", 600), ("playback/progress", 3_000)] {
            let (mut s, o) = (Stav::default(), otazka(c));
            let pustene = (0..10_000).filter(|_| skus(&mut s, &o, DOBRE, T)).count();
            assert_eq!(pustene, najviac, "{c}");
        }
        let (mut s, o) = (Stav::default(), otazka("auth/refresh"));
        assert!((0..1_000).all(|_| skus(&mut s, &o, DOBRE, T)), "token sa obnoviť musí");
    }

    #[test]
    fn po_odmietnuti_odstup() {
        let (domov, plan) = (otazka("home"), otazka("playback/plan"));
        let (token, miesto) = (otazka("auth/refresh"), otazka("playback/progress"));
        let ne = |r: Option<u64>| Vysledok::Odpoved(429, r);
        let mut s = Stav::default();
        assert!(skus(&mut s, &domov, ne(None), T));
        assert_eq!(s.pusti(&domov, T + 1), Err(Duration::from_secs(59)));
        assert_eq!(s.pusti(&plan, T + 1), Err(Duration::from_secs(9)), "človek čaká kratšie, ale čaká");
        assert!(s.pusti(&token, T + 1).is_ok() && s.pusti(&miesto, T + 1).is_ok());
        assert!(s.pusti(&plan, T + 10).is_ok());
        // ďalšie odmietnutie po odstupe ho zdvojnásobí, dlhší čas od servera platí aj pre prehrávanie
        assert!(skus(&mut s, &domov, Vysledok::Odpoved(503, None), T + 60));
        assert_eq!((s.odstup_do, s.hra_od), (T + 60 + 120, T + 60 + 20));
        assert!(skus(&mut s, &domov, ne(Some(900)), T + 180));
        assert_eq!((s.odstup_do, s.hra_od), (T + 180 + 900, T + 180 + 900));
        // hlásenie miesta chodí ďalej; odmietnuté odstup nepredĺži
        for i in 0..20 {
            assert!(skus(&mut s, &miesto, ne(None), T + 200 + i * 40));
        }
        assert_eq!((s.odstup_do, s.za_sebou), (T + 180 + 900, 3));
        let s2 = Stav::z_textu(&s.text());
        assert_eq!(
            (s2.odstup_do, s2.hra_od, s2.server_do, s2.za_sebou),
            (s.odstup_do, s.hra_od, s.server_do, 3)
        );
        // úspech odstup zruší, ale nie skôr, než dovolil server
        let skorsia = s.pusti(&miesto, T + 1000).unwrap();
        assert!(skus(&mut s, &miesto, ne(Some(120)), T + 1000));
        s.dopadla(&miesto, skorsia, DOBRE, T + 1001);
        assert_eq!(s.za_sebou, 3, "odpoveď spred odmietnutia");
        assert!(skus(&mut s, &miesto, DOBRE, T + 1002));
        assert_eq!((s.za_sebou, s.odstup_do), (0, T + 1120));
    }

    #[test]
    fn po_chybe_servera_odstup() {
        let detail = |n: usize| otazka(&format!("items/{n}"));
        let mut s = Stav::default();
        assert!(skus(&mut s, &detail(1), ZLE, T));
        assert!(!skus(&mut s, &detail(1), ZLE, T + 29) && skus(&mut s, &detail(1), ZLE, T + 30));
        assert!(!skus(&mut s, &detail(1), ZLE, T + 89), "druhý raz dvakrát dlhšie");
        assert!(skus(&mut s, &detail(2), DOBRE, T + 31), "iný titul ide ďalej");
        // tri rôzne za sebou: celý druh stojí, ostatné nie
        for n in 3..6 {
            assert!(skus(&mut s, &detail(n), ZLE, T + 40));
        }
        assert!(!skus(&mut s, &detail(9), DOBRE, T + 69) && skus(&mut s, &otazka("home"), DOBRE, T + 41));
        assert!(skus(&mut s, &detail(9), DOBRE, T + 70));
        assert!(skus(&mut s, &detail(10), ZLE, T + 71) && skus(&mut s, &detail(11), ZLE, T + 71));
        // pokazený server celý deň, človek skúša dookola
        let (mut s, mut poslane) = (Stav::default(), 0);
        for t in 0..DEN_S {
            poslane += (0..5).filter(|n| skus(&mut s, &detail(*n), ZLE, T + t)).count();
        }
        assert!(poslane < 160, "{poslane}");
    }

    #[test]
    fn prehravanie_po_chybe_a_bez_spojenia() {
        let plan = otazka("playback/plan");
        let mut s = Stav::default();
        assert!(skus(&mut s, &plan, ZLE, T));
        assert!(!skus(&mut s, &plan, ZLE, T + 9) && skus(&mut s, &plan, DOBRE, T + 10));
        // počítač sa práve zobudil a sieť ešte nemá
        for i in 0..5 {
            assert!(skus(&mut s, &plan, Vysledok::BezSpojenia, T + 20 + i * 3));
        }
        assert!(!skus(&mut s, &plan, DOBRE, T + 34) && skus(&mut s, &plan, DOBRE, T + 35));
        assert!(skus(&mut s, &plan, Vysledok::Stratena, T + 40) && skus(&mut s, &plan, DOBRE, T + 43));
    }

    #[test]
    fn bez_obnovy_tokenu_sa_nepyta_dookola() {
        let (token, neplatny) = (otazka("auth/refresh"), Vysledok::Odpoved(401, None));
        let mut s = Stav::default();
        // bežne: odmietnutý token, obnova a tá istá otázka znova
        assert!(skus(&mut s, &otazka("home"), neplatny, T));
        assert!(skus(&mut s, &token, DOBRE, T) && skus(&mut s, &otazka("home"), DOBRE, T));
        assert!(skus(&mut s, &token, Vysledok::Odpoved(502, None), T));
        assert!(
            skus(&mut s, &otazka("home"), neplatny, T) && !skus(&mut s, &otazka("home"), neplatny, T + 5)
        );
        assert!(skus(&mut s, &token, DOBRE, T + 6) && skus(&mut s, &otazka("home"), DOBRE, T + 6));
    }

    #[test]
    fn hodiny_pocitaca_sa_opravia() {
        let detail = otazka("items/7");
        let mut s = Stav::default();
        let buducnost = T + 4_000 * DEN_S;
        for _ in 0..300 {
            assert!(skus(&mut s, &detail, DOBRE, buducnost));
        }
        assert!(skus(&mut s, &otazka("home"), Vysledok::Odpoved(429, None), buducnost));
        let mut s = Stav::z_textu(&s.text());
        assert!(s.pusti(&detail, T).is_err(), "počty posun hodín nevynuluje");
        assert!(s.odstup_do <= T + NAJDLHSI_ODSTUP_S, "odstup nie je na roky");
        assert!(s.pusti(&detail, T + DEN_S).is_ok(), "zajtra je nový deň");
    }

    #[test]
    fn bez_zapisu_len_zlomok_stropu() {
        let detail = otazka("items/7");
        let mut s = Stav { nezapisatelne: true, ..Stav::default() };
        assert_eq!((0..300).filter(|_| skus(&mut s, &detail, DOBRE, T)).count(), 30);
    }
}
