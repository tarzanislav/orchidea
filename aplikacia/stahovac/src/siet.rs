//! **Sieť** nad vlastným HTTP/1.1 a TLS z `orchidea-siet`: prenos pre klienta IPTV ([`lyra_iptv::Prenos`] –
//! odpovede `player_api.php`) aj sieť sťahovania ([`SietStiahnutia`] – filmy, diely, archív).
//!
//! - **jedno spojenie na požiadavku**: požiadavka má `Connection: close`, spojenie sa zavrie s telom odpovede;
//!   všetko beží v jednom vlákne, takže na server je vždy najviac jedno spojenie (pravidlo účtu),
//! - **HTTPS** s overením servera (koreňové autority Mozilla, čas počítača); presmerovanie z `https://` na
//!   `http://` je zakázané (rieši `orchidea-siet` a vykonávač sťahovania),
//! - **časové limity**: spojenie a výmena TLS 15 s, nečinnosť pri čítaní 60 s (servery archívu niekedy dlho
//!   pripravujú začiatok prúdu),
//! - **chyby bez adries**: sieť sťahovania vracia len krátke slovo, klient IPTV chybu cez
//!   [`lyra_iptv::Chyba::zo_siete`] (adresa bez mena a hesla).

use crate::testovaci;
use lyra_iptv::{Chyba, Odpoved, Prenos, TajnaAdresa};
use lyra_stiahnutie::{HlavickyOdpovede, OdpovedSiete, Rozsah, SietStiahnutia};
use orchidea_siet::http::{self, KoniecBezCloseNotify, Prud, Url};
use orchidea_siet::x509::Overenie;
use orchidea_tvprogram::stanice::{ADRESA_KATALOGU, KatalogStanic};
use std::io::BufReader;
use std::net::IpAddr;
use std::sync::OnceLock;
use std::time::Duration;

/// Po koľkých sekundách sa overenie servera vytvorí nanovo (čas platnosti certifikátov).
const OBNOVA_OVERENIA_S: i64 = 3600;

/// Sieť aplikácie.
pub struct SietOrchidea {
    overenie: Option<(Overenie, i64)>,
    /// spojenie a výmena TLS
    pub cakanie: Duration,
    /// najdlhšia nečinnosť pri čítaní
    pub necinnost: Duration,
    /// pole `User-Agent`; `None` = predvolené `ORCHIDEA/0.1`
    pub user_agent: Option<String>,
    /// počet požiadaviek (do denníka a skúšok – len číslo)
    pub poziadaviek: u64,
}

impl std::fmt::Debug for SietOrchidea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SietOrchidea(spojenie {:?}, nečinnosť {:?})", self.cakanie, self.necinnost)
    }
}

impl Default for SietOrchidea {
    fn default() -> Self {
        SietOrchidea::nova()
    }
}

fn nic() {}

impl SietOrchidea {
    pub fn nova() -> SietOrchidea {
        SietOrchidea {
            overenie: None,
            cakanie: Duration::from_secs(15),
            necinnost: Duration::from_secs(60),
            user_agent: None,
            poziadaviek: 0,
        }
    }

    /// Overenie servera s aktuálnym časom (vytvorí sa pri prvom `https://` a raz za hodinu).
    fn overenie(&mut self) -> &Overenie {
        let teraz = crate::system::teraz();
        let stare = self.overenie.as_ref().is_none_or(|(_, t)| teraz - t > OBNOVA_OVERENIA_S);
        if stare {
            self.overenie = Some((Overenie::mozilla(teraz).0, teraz));
        }
        &self.overenie.as_ref().expect("overenie je vytvorené").0
    }

    /// Jedna požiadavka GET bez nasledovania presmerovania (3xx vráti volajúcemu).
    fn ziadaj(
        &mut self,
        url: &Url,
        polia: &[(&str, &str)],
    ) -> Result<http::Odpoved<BufReader<Prud>>, http::Chyba> {
        if testovaci::je_test(url) {
            // vymyslená služba prúdy nemá a von sa kvôli nej nejde
            return Err(http::Chyba::Spojenie(std::io::ErrorKind::NotFound.into()));
        }
        self.poziadaviek += 1;
        let ua = self.user_agent.clone();
        let mut vsetky: Vec<(&str, &str)> = polia.to_vec();
        if let Some(u) = ua.as_deref()
            && !vsetky.iter().any(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        {
            vsetky.push(("User-Agent", u));
        }
        let (cakanie, necinnost) = (self.cakanie, self.necinnost);
        let overenie: Option<&dyn orchidea_siet::tls::Overovac> =
            if url.zabezpecene { Some(self.overenie()) } else { None };
        let n = http::Nastavenie { cakanie, necinnost, presmerovani: 0, overenie };
        let mut preloz = |m: &str| -> Result<Vec<IpAddr>, http::Chyba> {
            http::preloz_systemom(m).map_err(http::Chyba::Spojenie)
        };
        http::ziadaj_raz(url, &vsetky, &mut preloz, &n)
    }
}

/// Krátke slovo chyby siete bez adresy (do udalostí sťahovania a denníka).
pub fn slovo_chyby(e: &http::Chyba) -> &'static str {
    match e {
        http::Chyba::ZlaAdresa(_) => "neplatná adresa",
        http::Chyba::Zabezpecene(_) => "HTTPS nesmie prejsť na HTTP",
        http::Chyba::Tls(_) => "TLS zlyhalo",
        http::Chyba::Preklad(_) => "meno servera sa nepodarilo preložiť",
        http::Chyba::Spojenie(e) => match e.kind() {
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => "časový limit",
            std::io::ErrorKind::ConnectionRefused => "spojenie odmietnuté",
            std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted => {
                "spojenie prerušené"
            }
            std::io::ErrorKind::NotFound => "meno servera sa nepodarilo preložiť",
            _ => "spojenie zlyhalo",
        },
        http::Chyba::Poskodena(_) => "poškodená odpoveď",
        http::Chyba::Kodovanie(_) => "nepodporované kódovanie",
        http::Chyba::PrilisVelaPresmerovani => "priveľa presmerovaní",
    }
}

/// Verejný katalóg pre názvy testovacích staníc; stiahne sa raz za beh programu.
static KATALOG: OnceLock<KatalogStanic> = OnceLock::new();

/// Názvy testovacích staníc bez siete (skúšky).
pub fn nastav_katalog(k: KatalogStanic) {
    let _ = KATALOG.set(k);
}

impl SietOrchidea {
    /// Testovací režim: odpovie program sám.
    fn vymyslena(&mut self, url: &Url) -> Result<Odpoved, Chyba> {
        let stanice = url.cesta.contains("action=get_live_streams");
        if stanice && KATALOG.get().is_none() {
            // bez názvov by sa stanice nespárovali s Večernicou; program to skúsi znova sám
            let b = crate::katalog_stanic::stiahni_verejne(self, ADRESA_KATALOGU).unwrap_or_default();
            let k = String::from_utf8(b).ok().and_then(|t| KatalogStanic::citaj(&t).ok());
            nastav_katalog(k.ok_or(Chyba::Stav(503))?);
        }
        let mut nazov = |id: &str| Some(KATALOG.get()?.podla_id(id)?.nazov.clone());
        let t = testovaci::odpoved(&url.cesta, crate::system::teraz(), &mut nazov).ok_or(Chyba::Stav(404))?;
        let hlavicka = http::Hlavicka { stav: 200, dovod: "OK".into(), polia: Vec::new() };
        Ok(Odpoved { hlavicka, telo: Box::new(std::io::Cursor::new(t)) })
    }

    fn posli_s(&mut self, url: &Url, polia: &[(&str, &str)], zoznam: bool) -> Result<Odpoved, Chyba> {
        if testovaci::je_test(url) {
            return self.vymyslena(url);
        }
        let mut o = self.ziadaj(url, polia).map_err(Chyba::zo_siete)?;
        if zoznam {
            // zoznamy JSON: skrátené telo odhalí rozbor JSON (ako v LÝRE na krabičke, H131)
            o.telo.koniec_bez_close_notify(KoniecBezCloseNotify::Prijat(nic));
        }
        Ok(Odpoved { hlavicka: o.hlavicka, telo: Box::new(o.telo) })
    }
}

impl SietOrchidea {
    /// **H480:** krátka požiadavka GET (API TMDB): stav a telo ako text (najviac `najviac` bajtov). Chyba je len
    /// krátke slovo bez adresy (adresa môže niesť kľúč API).
    pub fn ziskaj_text(
        &mut self,
        adresa: &str,
        polia: &[(&str, &str)],
        najviac: usize,
    ) -> Result<(u16, String), String> {
        use std::io::Read;
        let url = Url::rozober(adresa).map_err(|_| "neplatná adresa".to_string())?;
        let o = self.ziadaj(&url, polia).map_err(|e| slovo_chyby(&e).to_string())?;
        let stav = o.hlavicka.stav;
        let mut d = Vec::new();
        o.telo.take(najviac as u64).read_to_end(&mut d).map_err(|_| "spojenie prerušené".to_string())?;
        Ok((stav, String::from_utf8_lossy(&d).into_owned()))
    }
}

impl SietOrchidea {
    /// Verejná stránka: stav, cieľ presmerovania a text (najviac `najviac` bajtov).
    pub fn ziskaj_stranku(
        &mut self,
        url: &Url,
        polia: &[(&str, &str)],
        najviac: usize,
    ) -> Result<(u16, Option<String>, String), String> {
        use std::io::Read;
        let mut o = self.ziadaj(url, polia).map_err(|e| slovo_chyby(&e).to_string())?;
        o.telo.koniec_bez_close_notify(KoniecBezCloseNotify::Prijat(nic));
        let ciel = o.hlavicka.pole("location").map(|v| v.trim().to_string());
        let stav = o.hlavicka.stav;
        let mut d = Vec::new();
        o.telo.take(najviac as u64).read_to_end(&mut d).map_err(|_| "spojenie prerušené".to_string())?;
        Ok((stav, ciel, String::from_utf8_lossy(&d).into_owned()))
    }
}

impl Prenos for SietOrchidea {
    fn posli(&mut self, url: &Url, polia: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
        self.posli_s(url, polia, false)
    }

    fn posli_zoznam(&mut self, url: &Url, polia: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
        self.posli_s(url, polia, true)
    }
}

impl SietStiahnutia for SietOrchidea {
    fn ziskaj(&mut self, adresa: &TajnaAdresa, rozsah: Option<Rozsah>) -> Result<OdpovedSiete<'_>, String> {
        let url = Url::rozober(adresa.odkaz()).map_err(|_| "neplatná adresa".to_string())?;
        let range = rozsah.map(|r| r.hlavicka());
        let mut polia: Vec<(&str, &str)> = Vec::new();
        if let Some(r) = range.as_deref() {
            polia.push(("Range", r));
        }
        let mut o = self.ziadaj(&url, &polia).map_err(|e| slovo_chyby(&e).to_string())?;
        // prúd archívu do konca spojenia bez close_notify: pokračovanie cez Range a kontrola dĺžky to ustriehnu
        o.telo.koniec_bez_close_notify(KoniecBezCloseNotify::Prijat(nic));
        let h = &o.hlavicka;
        let pole = |m: &str| h.pole(m).map(|v| v.trim().to_string());
        let hlavicky = HlavickyOdpovede {
            stav: h.stav,
            dlzka: pole("content-length").and_then(|v| v.parse().ok()),
            rozsah: pole("content-range"),
            opakovat_po: pole("retry-after"),
            typ: pole("content-type"),
            presmerovanie: pole("location"),
        };
        Ok(OdpovedSiete { hlavicky, telo: Box::new(o.telo) })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn slova_chyb_bez_adresy() {
        let e = http::Chyba::Zabezpecene("https://iptv.example/movie/meno/TajneHeslo9/1.mkv".into());
        assert!(!slovo_chyby(&e).contains("TajneHeslo9"));
        let e = http::Chyba::Spojenie(std::io::Error::from(std::io::ErrorKind::TimedOut));
        assert_eq!(slovo_chyby(&e), "časový limit");
        assert!(!format!("{:?}", SietOrchidea::nova()).contains("http"));
    }
}
