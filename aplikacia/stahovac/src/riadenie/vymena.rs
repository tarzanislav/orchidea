//! **Synchronizácia s inými počítačmi v riadení**: čo ORCHIDEA posiela (stav titulov po dávkach, moje stanice) a čo
//! z iných počítačov preberá (stav titulov, moje stanice, odporúčania). Beh a spojenie: [`crate::vymena`].
//!
//! Z webu sa nikdy nič samo nesťahuje ani neoznačuje na stiahnutie.

use super::Riadenie;
use super::most::{obj, volitelny};
use crate::moje_stanice::Zoznam;
use crate::testovaci;
use crate::vymena::StavVymeny;
use orchidea_media::json::{self, Json};
use orchidea_tvprogram::odporucania::Odporucania;
use orchidea_tvprogram::stav_titulov::{DAVKA, Subor};
use std::time::{Duration, Instant};

/// Kým sa služba nevyskúša naživo, Nastavenia ju ponúknu len v testovacom režime alebo s touto premennou prostredia.
const SKUSKA: &str = "ORCHIDEA_VYMENA";

const STANICE: &str = "moje-stanice";
/// Najkratší odstup zápisov (sekundy): dohodnutých 5 minút pri tituloch, stanice mení len človek.
const ODSTUP_TITULOV_S: i64 = 300;
const ODSTUP_STANIC_S: i64 = 10;
/// Po tejto dobe bez návratu do okna sa služba pýta zriedka.
const POKOJ: Duration = Duration::from_secs(30 * 60);

/// Patrí domácnosť k tomuto režimu?
enum Domacnost {
    /// ešte nie je prečítaná celá: nič neposielať ani nepreberať
    Neprecitana,
    /// skutočná v testovacom režime alebo naopak
    Cudzia,
    /// naša, ale server ešte nemá označenie, že je testovacia
    BezOznacenia,
    Nasa,
}

fn text(j: &Json, k: &str) -> Option<String> {
    j.kluc(k).and_then(Json::neprazdny_text)
}

impl Riadenie {
    /// Synchronizácia (skúšky).
    pub fn vymena(&mut self) -> &mut crate::vymena::Vymena {
        &mut self.vymena
    }

    /// Jeden krok: výsledok posledného volania, naše zmeny, ďalšie volanie. `okno` = človek sa vrátil do okna.
    pub(super) fn krok_vymeny(&mut self, okno: bool) {
        if !self.vymena.zapnuta() {
            return;
        }
        if okno {
            self.okno_kedy = Instant::now();
        }
        if !self.katalog_vyziadany && !self.stanice.is_empty() {
            // moje stanice idú na web len s trvalým označením a názvom z katalógu
            self.katalog_vyziadany = true;
            self.pracovnik.poziadaj(crate::pracovnik::Poziadavka::KatalogStanic);
        }
        let teraz = self.teraz();
        let (nove, sprava) = self.vymena.dokoncene(teraz);
        if let Some(t) = sprava {
            self.hlas(t);
        }
        if !self.vymena.zapnuta() {
            self.zabudni_web();
            return;
        }
        match self.domacnost(teraz) {
            Domacnost::Neprecitana => {}
            Domacnost::Cudzia => {
                if self.vymena.odpoj().is_ok() {
                    self.zabudni_web();
                    self.hlas(if self.testovaci {
                        "Táto synchronizácia má skutočné údaje, preto sa k nej testovací režim nepripojil."
                    } else {
                        "Toto je testovacia synchronizácia. ORCHIDEA sa odpojila, aby sa vymyslené údaje nezmiešali s tvojimi."
                    });
                }
                return;
            }
            d => {
                if nove || !self.web_nacitany {
                    self.prevezmi_z_webu(teraz);
                }
                if matches!(d, Domacnost::Nasa) {
                    self.daj_na_web(teraz);
                }
                // po pripojení ide čítanie, označenie a naše údaje hneď za sebou
                let zapisat = self.vymena.klient().is_some_and(|k| k.treba_zapisat(teraz));
                if nove && zapisat && self.kol_po_pripojeni < 3 {
                    self.kol_po_pripojeni += 1;
                    self.vymena.hned_dalsie();
                }
            }
        }
        self.vymena.ak_treba(teraz, okno, self.okno_kedy.elapsed() > POKOJ);
    }

    /// Testovacia domácnosť sa pozná podľa záznamu [`testovaci::FORMAT`]. Kontroluje sa po každom úplnom čítaní skôr,
    /// než sa z neho čokoľvek použije, a testovací program ho zapíše ako prvý (dohoda s Večernicou 29. 12. 2026).
    fn domacnost(&mut self, teraz: i64) -> Domacnost {
        let mut o = self.vymena.okolie(teraz);
        let Some(k) = self.vymena.klient().filter(|k| k.precitane()) else { return Domacnost::Neprecitana };
        let testovacia = |t: &str| {
            json::rozober(t.as_bytes())
                .is_ok_and(|j| text(&j, "format").as_deref() == Some(testovaci::FORMAT))
        };
        let (cudzich, oznacena) = (k.cudzie().count(), k.cudzie().any(testovacia));
        if !self.testovaci {
            return if oznacena { Domacnost::Cudzia } else { Domacnost::Nasa };
        }
        if cudzich > 0 && !oznacena {
            return Domacnost::Cudzia;
        }
        let obsah = obj(vec![
            ("format", testovaci::FORMAT.into()),
            ("verzia", 1u64.into()),
            ("zariadenie", self.tituly_stav.zariadenie().into()),
        ]);
        let _ = k.nastav(testovaci::FORMAT, &obsah.zapis(), 0, &mut o);
        // ostatné záznamy vznikli, až keď server označenie mal
        if k.nase().any(|n| n != testovaci::FORMAT) || k.odoslane() {
            Domacnost::Nasa
        } else {
            Domacnost::BezOznacenia
        }
    }

    /// Synchronizácia je vypnutá: čo je stiahnuté inde a odporúčania odtiaľ sa prestanú ukazovať.
    fn zabudni_web(&mut self) {
        self.zmena |= self.tituly_stav.zabudni_web();
        self.obnov_tituly();
        self.moje_stanice.nastav_cudzie(&[]);
        self.zmena |= self.odporucane.nastav_web(Vec::new());
        (self.web_nacitany, self.na_webe, self.kol_po_pripojeni) = (false, None, 0);
    }

    fn daj_na_web(&mut self, teraz: i64) {
        // názvy staníc na web dáva len verejný katalóg, nikdy nie zoznam poskytovateľa
        let z = self.moje_stanice.zoznam();
        let nase = (z.zmenene > 0 || !z.stanice.is_empty()) && !self.moje_stanice.je_cudzi();
        let stanice = self.katalog_stanic.as_ref().filter(|_| nase);
        let stanice = stanice.map(|k| z.pre_web(&|t| k.podla_id(t).map(|s| s.nazov.clone())));
        let znak = (self.tituly_stav.verzia(), stanice);
        if self.na_webe.as_ref() == Some(&znak) {
            return;
        }
        let mut o = self.vymena.okolie(teraz);
        let Some(k) = self.vymena.klient() else { return };
        let doterajsie: Vec<String> = k.nase().filter(|n| n.starts_with(DAVKA)).map(String::from).collect();
        let davky = self.tituly_stav.davky(&doterajsie.iter().map(String::as_str).collect::<Vec<_>>());
        let mut ok = true;
        for (nazov, obsah) in &davky {
            ok &= k.nastav(nazov, obsah, ODSTUP_TITULOV_S, &mut o).is_ok();
        }
        for d in doterajsie.iter().filter(|d| davky.iter().all(|x| x.0 != **d)) {
            k.zmaz(d);
        }
        let aj_prazdny = self.moje_stanice.aj_prazdny();
        if let Some(z) = znak.1.as_ref().filter(|w| !w.stanice.is_empty() || aj_prazdny) {
            let t = z.zapis_pre_web(self.tituly_stav.zariadenie());
            ok &= k.nastav(STANICE, &t, ODSTUP_STANIC_S, &mut o).is_ok();
        }
        if ok {
            self.na_webe = Some(znak);
        }
    }

    fn prevezmi_z_webu(&mut self, teraz: i64) {
        let nase = self.tituly_stav.zariadenie().to_string();
        let Some(k) = self.vymena.klient() else { return };
        // naše novšie záznamy (počítač obnovený zo zálohy) a tie, ktoré už nikto nepíše
        let novsie: Vec<String> = std::iter::from_fn(|| k.zober_novsi()).map(|x| x.1).collect();
        let zaniknute: Vec<(String, String)> = k.zmiznute().map(|z| (z.0.into(), z.1.into())).collect();
        let platne: Vec<String> = k.cudzie().map(String::from).collect();
        let vsetky = novsie.iter().map(|t| (t, true)).chain(zaniknute.iter().map(|z| (&z.1, false)));
        for (t, nas) in vsetky {
            if let Ok(s) = Subor::citaj(t, teraz) {
                self.tituly_stav.prevezmi_z_webu(&s, nas);
            }
        }
        if !novsie.is_empty() {
            // klient si ich už nepamätá a na server pôjde spojený stav: na disku musí byť skôr
            self.obnov_tituly();
        }
        // zoznam staníc: najnovší, pri rovnakom čase od menšieho označenia zariadenia
        let mut stanice: Option<(Zoznam, String)> = None;
        let mut ponuka = |t: &str, kto: String| {
            let Ok(z) = Zoznam::citaj(t) else { return };
            if stanice.as_ref().is_none_or(|(s, k)| (z.zmenene, k) > (s.zmenene, &kto)) {
                stanice = Some((z, kto));
            }
        };
        for t in &novsie {
            ponuka(t, nase.clone());
        }
        let (mut tituly, mut odporucania, mut zoznamy) = (Vec::new(), Vec::new(), Vec::new());
        for t in &platne {
            let Ok(j) = json::rozober(t.as_bytes()) else { continue };
            match text(&j, "format").as_deref() {
                Some("stav-titulov") => tituly.extend(Subor::citaj(t, teraz)),
                Some("odporucania") => odporucania.extend(Odporucania::citaj(t, teraz)),
                Some(STANICE) => {
                    ponuka(t, text(&j, "zariadenie").unwrap_or_default());
                    zoznamy.extend(Zoznam::citaj(t));
                }
                _ => {}
            }
        }
        self.zmena |= self.tituly_stav.nastav_web(tituly);
        self.zmena |= self.odporucane.nastav_web(odporucania);
        self.moje_stanice.nastav_cudzie(&zoznamy);
        if let Some((z, kto)) = stanice {
            self.moje_stanice.nastav_web(z, kto < nase);
            self.zosulad_moje_stanice();
        }
        self.web_nacitany = true;
        if !zaniknute.is_empty() {
            // najprv uložiť, až potom potvrdiť
            let ulozene = self.obnov_tituly();
            if let Some(k) = self.vymena.klient().filter(|_| ulozene) {
                zaniknute.iter().for_each(|z| k.prevzate(&z.0));
            }
        }
        if self.vymena.klient().is_some_and(|k| k.skopirovany()) {
            // skopírovaný disk: oba počítače by si prepisovali tie isté záznamy
            self.tituly_stav.nove_oznacenie();
            self.obnov_tituly();
            let nove = self.tituly_stav.zariadenie().to_string();
            self.vymena.nove_oznacenie(&nove);
            self.na_webe = None;
        }
    }

    /// `null`, kým sa synchronizácia neponúka.
    pub(super) fn most_vymena(&self) -> Json {
        if !self.vymena.zapnuta() && !self.testovaci && std::env::var_os(SKUSKA).is_none() {
            return Json::Null;
        }
        let (stav, kedy) = match self.vymena.stav() {
            StavVymeny::Vypnuta => ("vypnuta", None),
            StavVymeny::Pripaja => ("pripaja", None),
            StavVymeny::Hotova(k) => ("hotova", Some(k)),
            StavVymeny::Odmietnuta(k) => ("odmietnuta", Some(k)),
            StavVymeny::Caka(k) => ("caka", k),
            StavVymeny::Plna => ("plna", None),
            StavVymeny::Neznama => ("neznama", None),
            StavVymeny::Zrusena => ("zrusena", None),
        };
        obj(vec![
            ("stav", stav.into()),
            ("kedy", kedy.map_or(Json::Null, Json::from)),
            ("ponuka", volitelny(self.vymena.ponuka().as_deref())),
            ("vecernica", self.vecernica_v_teste().map_or(Json::Null, Json::from)),
        ])
    }

    /// Kedy Večernica v testovacom režime naposledy zapísala do spoločného priečinka (sekundy od roku 1970).
    fn vecernica_v_teste(&self) -> Option<i64> {
        [crate::tituly::JEJ_SUBOR, crate::moje_stanice::JEJ_SUBOR]
            .iter()
            .filter_map(|m| self.nastavenia.na_stiahnutie.join(m).metadata().ok()?.modified().ok())
            .filter_map(|t| t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs().try_into().ok())
            .max()
            .filter(|_| self.testovaci)
    }

    pub(super) fn prikaz_vymeny(&mut self, co: &str, a: &str, b: &str) -> Result<Json, String> {
        let teraz = self.teraz();
        match co {
            "zaloz" | "pripoj" | "prijmi" => {
                // označenie tohto programu musí ostať rovnaké aj po novom spustení
                self.tituly_stav.zachovaj();
                self.obnov_tituly();
                match co {
                    "zaloz" => self.vymena.zaloz(a, b, teraz),
                    "pripoj" => self.vymena.pripoj(a),
                    _ => self.vymena.prijmi_ponuku(),
                }?;
                self.krok_vymeny(true);
            }
            "odpoj" => {
                self.vymena.odpoj()?;
                self.zabudni_web();
            }
            "nechcem" => self.vymena.odmietni_ponuku()?,
            "zmaz" => self.vymena.zmaz_vsetko(teraz)?,
            "teraz" => {
                self.vymena.teraz();
                self.krok_vymeny(true);
            }
            "pozvanka" => return Ok(volitelny(self.vymena.pozvanka().as_deref())),
            _ => return Err("neznámy príkaz".into()),
        }
        Ok(Json::Null)
    }
}
