//! Klient doplnkov: odoslanie požiadaviek ([`crate::ziadosti`]) na adresy doplnkov a rozbor odpovedí
//! ([`crate::typy`]). Sieť je za rozhraním [`Prenos`] – na krabičke a počítači [`PrenosSiete`] (vlastné HTTP/1.1
//! a TLS 1.3/1.2 z `orchidea-siet`), v skúškach falošný prenos s pevnými odpoveďami.
//!
//! **Chladne:** nič nebeží na pozadí, žiadne vlákna; požiadavky na viac doplnkov idú po jednej v poradí zbierky.
//! Každá odpoveď má strop veľkosti ([`Limity`]).
//!
//! **H59 – trvalé spojenia:** [`PrenosSiete`] posiela požiadavky cez bazén spojení procesu
//! (`orchidea_siet::bazen`, RFC 9112 9.3) – manifest, strany katalógov, meta a prúdy z toho istého doplnku idú
//! bez nového TCP a výmeny TLS. Spojenie sa vráti až po celom prečítanom tele; krátke telo (do 64 KiB –
//! presmerovanie, 404 neznámeho titulu) sa prečíta hneď, aby ostalo. Počty: [`Klient::spojenia`].
//!
//! **Súkromie:** adresy (s tokenmi v ceste) idú len do prenosu – nikdy do chyby, `Debug` ani záznamu.

use std::io::Read;
use std::net::IpAddr;
use std::time::Duration;

use orchidea_siet::bazen::{self, Bazen};
use orchidea_siet::http::{self, Hlavicka, Metoda, Url};
use orchidea_siet::tls::Overovac;

use crate::adresa::{AdresaDoplnku, je_miestna};
use crate::chyba::Chyba;
use crate::manifest::{DruhZdroja, Manifest};
use crate::typy::{
    Meta, Prud, StranaKatalogu, Titulky, Zoznam, rozober_katalog, rozober_meta, rozober_prudy,
    rozober_zoznam_titulkov,
};
use crate::zbierka::{Doplnok, Zbierka};
use crate::ziadosti::{self, ParametreTitulkov, Ziadost, ZiadostKatalogu};

/// Pole `Accept` požiadaviek.
pub const PRIJIMA: &str = "application/json";
/// Najviac presmerovaní jednej požiadavky (statické doplnky bývajú za presmerovaním).
pub const NAJVIAC_PRESMEROVANI: usize = 3;

/// Najväčšie telá odpovedí v bajtoch – ochrana pamäte krabičky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limity {
    pub manifest: usize,
    pub katalog: usize,
    pub meta: usize,
    pub prudy: usize,
    pub titulky: usize,
}

impl Default for Limity {
    fn default() -> Self {
        Limity { manifest: 1 << 20, katalog: 8 << 20, meta: 8 << 20, prudy: 4 << 20, titulky: 2 << 20 }
    }
}

/// Odpoveď doplnku: hlavička a telo na čítanie prúdom.
pub struct Odpoved {
    pub hlavicka: Hlavicka,
    pub telo: Box<dyn Read + Send>,
}

impl std::fmt::Debug for Odpoved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Odpoved({})", self.hlavicka.stav)
    }
}

impl Odpoved {
    /// Stavový kód HTTP.
    pub fn stav(&self) -> u16 {
        self.hlavicka.stav
    }

    /// Celé telo, najviac `najviac` bajtov (viac je chyba – ochrana pamäte krabičky).
    pub fn cele(&mut self, najviac: usize) -> Result<Vec<u8>, Chyba> {
        let mut v = Vec::new();
        (&mut self.telo)
            .take(najviac as u64 + 1)
            .read_to_end(&mut v)
            .map_err(|e| Chyba::Siet { chyba: http::Chyba::Spojenie(e), odoslane: true })?;
        if v.len() > najviac {
            return Err(Chyba::Odpoved(format!("telo odpovede je väčšie ako {najviac} B")));
        }
        Ok(v)
    }
}

/// Odoslanie jednej požiadavky GET na doplnok.
pub trait Prenos {
    /// Pošle požiadavku GET s poľami `polia` a vráti odpoveď (aj chybový stav a presmerovanie – rozhodne
    /// klient). Chyba siete musí byť [`Chyba::Siet`]; `odoslane: false` len vtedy, keď isto nič neodišlo.
    fn posli(&mut self, url: &Url, polia: &[(&str, &str)]) -> Result<Odpoved, Chyba>;

    /// H59: odpovede na (novom, znovu použitom) spojení od posledného volania – len čísla; prenos bez bazéna
    /// (skúšky) `(0, 0)`.
    fn spojenia(&mut self) -> (usize, usize) {
        (0, 0)
    }
}

/// Preklad mena hostiteľa na adresy.
pub type Prekladac = Box<dyn FnMut(&str) -> Result<Vec<IpAddr>, http::Chyba> + Send>;

/// H59: najväčšie telo odpovede, ktoré sa prečíta hneď do pamäte (spojenie ostane v bazéne, aj keď ho klient
/// nečíta); dlhšie ide prúdom.
const KRATKE_TELO: u64 = 64 << 10;

/// Prenos cez sieť: vlastné HTTP/1.1 (`orchidea_siet::http`) a pri `https://` TLS 1.3 (alebo 1.2) s overením
/// servera. Mená prekladá systém ([`http::preloz_systemom`]) alebo prekladač volajúceho (KLÍČ – vlastné DNS).
/// H59: spojenia z bazéna procesu (`orchidea_siet::bazen::spolocny`) – preklad a výmena TLS len pri novom.
pub struct PrenosSiete {
    /// najdlhšie čakanie na spojenie (TCP, výmena TLS)
    pub cakanie: Duration,
    /// najdlhšia nečinnosť pri čítaní
    pub necinnost: Duration,
    overenie: Option<Box<dyn Overovac + Send + Sync>>,
    preloz: Prekladac,
    /// H59: bazén trvalých spojení (predvolený spoločný bazén procesu)
    bazen: &'static Bazen,
    /// H59: odpovede na (novom, znovu použitom) spojení od posledného [`Prenos::spojenia`]
    spojenia: (usize, usize),
}

impl std::fmt::Debug for PrenosSiete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "PrenosSiete(spojenie {:?}, nečinnosť {:?}, overenie {})",
            self.cakanie,
            self.necinnost,
            self.overenie.is_some()
        )
    }
}

impl PrenosSiete {
    /// `overenie` – overenie servera pre `https://` (napr. `orchidea_siet::x509::Overenie::mozilla` s časom zo
    /// siete); `None` = len `http://` (`https://` skončí chybou, nikdy sa nepošle bez overenia).
    pub fn novy(overenie: Option<Box<dyn Overovac + Send + Sync>>) -> PrenosSiete {
        PrenosSiete {
            cakanie: Duration::from_secs(10),
            necinnost: Duration::from_secs(20),
            overenie,
            preloz: Box::new(|m: &str| http::preloz_systemom(m).map_err(http::Chyba::Spojenie)),
            bazen: bazen::spolocny(),
            spojenia: (0, 0),
        }
    }

    /// Iný prekladač mien (napr. vlastné DNS správcu systému).
    pub fn s_prekladom(mut self, preloz: Prekladac) -> PrenosSiete {
        self.preloz = preloz;
        self
    }

    /// H59: iný bazén spojení (skúšky – vlastné počty; `Bazen::novy(0, 0, …)` = vždy nové spojenie).
    pub fn s_bazenom(self, bazen: &'static Bazen) -> PrenosSiete {
        PrenosSiete { bazen, ..self }
    }

    /// Nové overenie servera (napr. s novým časom zo siete).
    pub fn nastav_overenie(&mut self, overenie: Option<Box<dyn Overovac + Send + Sync>>) {
        self.overenie = overenie;
    }
}

impl Prenos for PrenosSiete {
    fn posli(&mut self, url: &Url, polia: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
        let n = http::Nastavenie {
            cakanie: self.cakanie,
            necinnost: self.necinnost,
            presmerovani: 0,
            overenie: self.overenie.as_deref().map(|o| o as &dyn Overovac),
        };
        // H59: GET z bazéna; kým sa spojenie nenadviaže, z požiadavky nič neodišlo (bazén to povie v `odoslane`)
        let o = bazen::ziadaj(self.bazen, Metoda::Get, url, polia, None, &mut *self.preloz, &n)
            .map_err(|z| Chyba::Siet { chyba: z.chyba, odoslane: z.odoslane })?;
        if o.znova {
            self.spojenia.1 += 1;
        } else {
            self.spojenia.0 += 1;
        }
        // krátke telo hneď do pamäte – spojenie sa vráti, aj keď klient odpoveď (presmerovanie, 404) zahodí
        // neprečítanú; dlhé ide prúdom a spojenie sa vráti až po dočítaní
        let telo = o
            .telo
            .kratke_do_pamate(KRATKE_TELO)
            .map_err(|e| Chyba::Siet { chyba: http::Chyba::Spojenie(e), odoslane: true })?;
        Ok(Odpoved { hlavicka: o.hlavicka, telo })
    }

    fn spojenia(&mut self) -> (usize, usize) {
        std::mem::take(&mut self.spojenia)
    }
}

/// Výsledky z viacerých doplnkov: položky a chyby s poradím doplnku v zbierke (obrazovka ukáže meno doplnku).
#[derive(Debug)]
pub struct Vysledky<T> {
    pub polozky: Vec<(usize, T)>,
    pub chyby: Vec<(usize, Chyba)>,
}

impl<T> Default for Vysledky<T> {
    fn default() -> Self {
        Vysledky { polozky: Vec::new(), chyby: Vec::new() }
    }
}

/// Výsledok hľadania v jednom katalógu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Najdene {
    pub typ_katalogu: String,
    pub id_katalogu: String,
    pub strana: StranaKatalogu,
}

/// Klient doplnkov. `Debug` nevypíše nič o adresách.
pub struct Klient {
    prenos: Box<dyn Prenos + Send>,
    pub limity: Limity,
    /// najviac presmerovaní jednej požiadavky
    pub presmerovani: usize,
}

impl std::fmt::Debug for Klient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Klient doplnkov (presmerovaní {}, {:?})", self.presmerovani, self.limity)
    }
}

impl Klient {
    /// Klient s prenosom `prenos`.
    pub fn novy(prenos: Box<dyn Prenos + Send>) -> Klient {
        Klient { prenos, limity: Limity::default(), presmerovani: NAJVIAC_PRESMEROVANI }
    }

    /// Klient cez sieť ([`PrenosSiete`]).
    pub fn cez_siet(overenie: Option<Box<dyn Overovac + Send + Sync>>) -> Klient {
        Klient::novy(Box::new(PrenosSiete::novy(overenie)))
    }

    /// H59: odpovede na (novom, znovu použitom) spojení od posledného volania ([`Prenos::spojenia`]).
    pub fn spojenia(&mut self) -> (usize, usize) {
        self.prenos.spojenia()
    }

    /// Telo úspešnej odpovede (2xx) po presmerovaniach (301, 302, 303, 307, 308 – nie z HTTPS na HTTP, nie na
    /// toto zariadenie, ak ním doplnok sám nie je). `prazdne_404` = odpoveď 404 znamená „nič“ (`None`) – doplnky
    /// ňou často odpovedajú na neznámy identifikátor **\[H\]**.
    fn ziskaj(&mut self, url: Url, najviac: usize, prazdne_404: bool) -> Result<Option<Vec<u8>>, Chyba> {
        let miestny = je_miestna(&url);
        let mut url = url;
        for _ in 0..=self.presmerovani {
            let mut o = self.prenos.posli(&url, &[("Accept", PRIJIMA)])?;
            match o.stav() {
                200..=299 => return o.cele(najviac).map(Some),
                301 | 302 | 303 | 307 | 308 => {
                    let kam = o.hlavicka.pole("location").ok_or(Chyba::Stav(o.stav()))?;
                    let nova = url.spoj(kam).map_err(|e| match e {
                        http::Chyba::Zabezpecene(_) => Chyba::Adresa("presmerovanie z HTTPS na HTTP"),
                        _ => Chyba::Adresa("neplatné presmerovanie"),
                    })?;
                    if !miestny && je_miestna(&nova) {
                        return Err(Chyba::Adresa("presmerovanie na toto zariadenie"));
                    }
                    url = nova;
                }
                404 if prazdne_404 => return Ok(None),
                s => return Err(Chyba::Stav(s)),
            }
        }
        Err(Chyba::Siet { chyba: http::Chyba::PrilisVelaPresmerovani, odoslane: true })
    }

    fn zdroj(&mut self, d: &Doplnok, z: &Ziadost, najviac: usize) -> Result<Option<Vec<u8>>, Chyba> {
        self.ziskaj(d.adresa().url_zdroja(&z.cesta()), najviac, true)
    }

    // ------------------------------------------------------------------------------------------ manifest

    /// Stiahne a skontroluje manifest doplnku.
    pub fn manifest(&mut self, a: &AdresaDoplnku) -> Result<Manifest, Chyba> {
        let najviac = self.limity.manifest;
        let b = self.ziskaj(a.url_manifestu(), najviac, false)?.unwrap_or_default();
        Manifest::z_bajtov(&b)
    }

    /// Pridá doplnok z adresy od používateľa: rozbor adresy, manifest, kontrola, zbierka. Vráti poradie
    /// v zbierke. Doplnok s tou istou adresou sa znova nesťahuje.
    pub fn pridaj(&mut self, z: &mut Zbierka, adresa: &str) -> Result<usize, Chyba> {
        let a = AdresaDoplnku::rozober(adresa)?;
        if z.najdi(&a).is_some() {
            return Err(Chyba::Zbierka("doplnok s touto adresou už je v zbierke".into()));
        }
        let m = self.manifest(&a)?;
        z.pridaj(Doplnok::novy(a, m))
    }

    /// Obnoví manifest doplnku `i` (nová verzia doplnku); pri chybe ostane starý.
    pub fn obnov(&mut self, z: &mut Zbierka, i: usize) -> Result<(), Chyba> {
        let a = z.doplnok(i).ok_or_else(|| Chyba::Zbierka("doplnok neexistuje".into()))?.adresa().clone();
        let m = self.manifest(&a)?;
        z.nahrad_manifest(i, m);
        Ok(())
    }

    // -------------------------------------------------------------------------------------- jeden doplnok

    /// Strana katalógu doplnku `d` (prehľad, hľadanie, žáner, ďalšia strana – [`ZiadostKatalogu`]).
    pub fn katalog(&mut self, d: &Doplnok, z: &ZiadostKatalogu) -> Result<StranaKatalogu, Chyba> {
        let k = d
            .manifest
            .katalog(&z.typ, &z.id)
            .ok_or_else(|| Chyba::Nepodporovane("doplnok taký katalóg nemá".into()))?;
        let ziadost = z.ziadost(k)?;
        match self.zdroj(d, &ziadost, self.limity.katalog)? {
            Some(b) => rozober_katalog(&b),
            None => Ok(StranaKatalogu::default()),
        }
    }

    fn over(d: &Doplnok, druh: DruhZdroja, typ: &str, id: &str) -> Result<(), Chyba> {
        if d.manifest.podporuje(druh, typ, id) {
            Ok(())
        } else {
            Err(Chyba::Nepodporovane(format!("zdroj „{}“ pre tento typ alebo identifikátor", druh.meno())))
        }
    }

    /// Podrobnosti položky (aj diely seriálu); `None` = doplnok položku nepozná.
    pub fn meta(&mut self, d: &Doplnok, typ: &str, id: &str) -> Result<Option<Meta>, Chyba> {
        Klient::over(d, DruhZdroja::Meta, typ, id)?;
        match self.zdroj(d, &ziadosti::meta(typ, id)?, self.limity.meta)? {
            Some(b) => rozober_meta(&b),
            None => Ok(None),
        }
    }

    /// Prúdy dielu `id_videa` (film: identifikátor položky; seriál: identifikátor dielu; TV: kanál).
    /// Nepodporované druhy sú v zozname označené ([`Prud::prehratelny`]).
    pub fn prudy(&mut self, d: &Doplnok, typ: &str, id_videa: &str) -> Result<Zoznam<Prud>, Chyba> {
        Klient::over(d, DruhZdroja::Prudy, typ, id_videa)?;
        match self.zdroj(d, &ziadosti::prudy(typ, id_videa)?, self.limity.prudy)? {
            Some(b) => rozober_prudy(&b),
            None => Ok(Zoznam::default()),
        }
    }

    /// Titulky dielu `id_videa`; parametre ([`ParametreTitulkov::z_prudu`]) len so súhlasom používateľa.
    pub fn titulky(
        &mut self,
        d: &Doplnok,
        typ: &str,
        id_videa: &str,
        p: &ParametreTitulkov,
    ) -> Result<Zoznam<Titulky>, Chyba> {
        Klient::over(d, DruhZdroja::Titulky, typ, id_videa)?;
        match self.zdroj(d, &ziadosti::titulky(typ, id_videa, p)?, self.limity.titulky)? {
            Some(b) => rozober_zoznam_titulkov(&b),
            None => Ok(Zoznam::default()),
        }
    }

    // ------------------------------------------------------------------------------------------ zbierka

    /// Podrobnosti z prvého doplnku zbierky, ktorý položku pozná (poradie zbierky); chyby ostatných sa vrátia.
    pub fn meta_zo_zbierky(&mut self, z: &Zbierka, typ: &str, id: &str) -> Vysledky<Meta> {
        let mut v = Vysledky::default();
        for i in z.pre_ziadost(DruhZdroja::Meta, typ, id) {
            match self.meta(&z.doplnky()[i], typ, id) {
                Ok(Some(m)) => {
                    v.polozky.push((i, m));
                    break;
                }
                Ok(None) => {}
                Err(e) => v.chyby.push((i, e)),
            }
        }
        v
    }

    /// Prúdy zo všetkých zapnutých doplnkov, ktoré ich pre `typ` a `id_videa` ponúkajú – v poradí zbierky a
    /// doplnku. Ak má diel vlastné prúdy (`Video::prudy`), zbierka sa podľa popisu protokolu nepýta.
    pub fn prudy_zo_zbierky(&mut self, z: &Zbierka, typ: &str, id_videa: &str) -> Vysledky<Prud> {
        let mut v = Vysledky::default();
        for i in z.pre_ziadost(DruhZdroja::Prudy, typ, id_videa) {
            match self.prudy(&z.doplnky()[i], typ, id_videa) {
                Ok(p) => v.polozky.extend(p.polozky.into_iter().map(|p| (i, p))),
                Err(e) => v.chyby.push((i, e)),
            }
        }
        v
    }

    /// Titulky zo všetkých zapnutých doplnkov s titulkami pre `typ` a `id_videa`.
    pub fn titulky_zo_zbierky(
        &mut self,
        z: &Zbierka,
        typ: &str,
        id_videa: &str,
        p: &ParametreTitulkov,
    ) -> Vysledky<Titulky> {
        let mut v = Vysledky::default();
        for i in z.pre_ziadost(DruhZdroja::Titulky, typ, id_videa) {
            match self.titulky(&z.doplnky()[i], typ, id_videa, p) {
                Ok(t) => v.polozky.extend(t.polozky.into_iter().map(|t| (i, t))),
                Err(e) => v.chyby.push((i, e)),
            }
        }
        v
    }

    /// Hľadá `text` vo všetkých katalógoch s hľadaním (voliteľne len typu `typ`) – jedna požiadavka na katalóg,
    /// po jednej.
    pub fn hladaj(&mut self, z: &Zbierka, text: &str, typ: Option<&str>) -> Vysledky<Najdene> {
        let mut v = Vysledky::default();
        for (i, k) in z.katalogy_hladania(typ) {
            match self.katalog(&z.doplnky()[i], &ZiadostKatalogu::hladanie(k, text)) {
                Ok(strana) => v
                    .polozky
                    .push((i, Najdene { typ_katalogu: k.typ.clone(), id_katalogu: k.id.clone(), strana })),
                Err(e) => v.chyby.push((i, e)),
            }
        }
        v
    }
}
