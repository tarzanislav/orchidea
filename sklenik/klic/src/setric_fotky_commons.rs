//! **H240 – šetriče s fotkami z voľných zdrojov na krabičke, decentralizovane** (vlastník 11. 12. 22:35–22:37:
//! „zoznam fotiek je zabudovaný v systéme, každá krabička si fotky stiahne sama aj mimo domácej siete … server zberača
//! je len voliteľný pomocník“; 12. 12. 09:09: Slovensko, satelitné obrázky krajín zhora, balíky zip, import
//! a export; 09:24: „keď sa naimportujú obrázky, … aby tie isté už nesťahoval“).
//!
//! - **Druhy šetriča** „Fotky – Slovensko“ a „Fotky – Zem z vesmíru“ (C `DruhSetrica::balik`) – obrázky z priečinka
//!   balíka na karte `ORCHIDEA/PAMAT/SETRICE/<balík>/` (len tie zo `ZOZNAM.TXT`, ktoré sú na karte celé podľa
//!   veľkosti), na celú obrazovku (balík `vyplnit`) alebo celé dielo na tmavom pozadí (`cele` – H241), popis
//!   „Názov (rok)“ a „Foto: autor · licencia · Wikimedia Commons“ ([`popis`]). Šetrič sám sieť nepoužíva (číta
//!   len kartu); sťahovanie je vo vlákne služby fotiek ([`SluzbaFotiek`]).
//! - **Kopírovanie zo servera zberača (H252, H335)** ([`SluzbaFotiek`]) – hotové obrázky po jednom každých 20 s,
//!   **aj počas šetriča a pri zhasnutom obraze** (film nehrá, 2 min bez klávesu, pod stropom strážcu); strop balíka
//!   a mesačnú výmenu (starší von, iný dnu) určuje zberač podľa `ROZVRH.TXT`.
//! - **Sťahovanie zo zdroja v pokoji** – len keď zberač nepomôže (mimo domu), ako originály pozadí H225: Domov na
//!   obrazovke, bez šetriča a filmu,
//!   2 min bez klávesu, pod stropom strážcu (cieľ + 10 °C, X96 pod 65 °C), **najviac jeden krok za minútu** (jedna
//!   otázka alebo jeden obrázok), jedno vlákno s nízkou prioritou.
//! - **H386 – obraz u používateľa** (`rezim=pouzivatel`, krabička bez zberača): zo zdroja **aj počas šetriča a pri
//!   zhasnutom obraze** (TV v pohotovosti), keď je krabička pod cieľom strážcu (nie len pod stropom), nikdy pri
//!   filme; plnia sa **všetky zabudované balíky** (najprv balíky zvoleného šetriča), každý do
//!   [`st::STROP_KRABICKY`] obrázkov. Bez kľúča zberača sa zberač nepýta (žiadne čakanie 3 min na odpoveď). Tempo
//!   ostáva jeden krok za minútu: sieť, jedno zmenšenie stiahnutého obrázka a zápis na kľúč – nič iné.
//! - Spoločný kód krabičky a servera: [`sklenik_korene::setrice::Stahovanie::krok_s`] (karta je otvorená len na
//!   čítanie zoznamu a zápis, nikdy počas siete), úprava obrázka vlastným dekodérom a kodérom JPEG ([`uprav`]).
//!   Vlastné HTTPS (overenie autorít Mozilla), `User-Agent` podľa pravidiel Wikimedia s odkazom na repozitár, pri
//!   429 a 5xx `Retry-After`.
//! - **Limity:** najviac `najviac` obrázkov balíka (BALIKY.TXT; zo zberača strop z rozvrhu, predvolene 80) a 150 MiB
//!   všetkých balíkov na karte; z karty sa vyradí len obrázok, ktorý zberač označil pri výmene (H335).
//! - **Import a export** ([`importuj_z_usb`], [`exportuj_na_usb`]) – Nastavenia → Šetrič → Balíky šetriča: `.zip`
//!   na USB kľúči (koreň alebo `SETRICE/`) alebo na 2. oddiele karty; ten istý `ZOZNAM.TXT` ako sťahovanie – rovnaké
//!   obrázky sa preskočia, nič sa neprepíše. Spúšťací disk sa na zápis nikdy nepripojí (X96: vnútorná pamäť ani
//!   spúšťací kľúč nie).
//! - **Denník:** len počty a mená balíkov (verejné) – nikdy autori, názvy ani adresy obrázkov.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use crate::setric_album::{ZdrojAlbumu, ZoznamFotiek};
use sklenik_korene::setrice as st;

/// Úprava obrázka zo zdroja – vlastný dekodér a kodér JPEG; tá istá funkcia ako na serveri zberača
/// (`orchidea_formaty::zmensenie::jpeg_na_obrazovku`).
pub fn uprav(d: &[u8], z: st::Zobrazenie) -> Result<Vec<u8>, String> {
    orchidea_formaty::zmensenie::jpeg_na_obrazovku(d, st::SIRKA, st::VYSKA, z == st::Zobrazenie::Vyplnit)
        .map_err(|e| e.to_string())
}

/// **Popis obrázka** na obrazovku (2 riadky – C `album::RIADKOV_POPISU`): „Názov (rok)“ a pri fotkách
/// „Foto: autor · licencia · zdroj“; **H241** pri umení (celé dielo) „Autor – Názov (rok)“ a „Galéria · Voľné
/// dielo“, fotka sochy či stavby z Commons „Názov“ a „Foto: autor · licencia · Wikimedia Commons“
/// (`setrice_umenie::popis_riadky`).
pub fn popis(z: &st::Zaznam, zobrazenie: st::Zobrazenie, jazyk: &str) -> Vec<String> {
    let p = &z.polozka;
    if zobrazenie == st::Zobrazenie::Cele {
        return sklenik_korene::setrice_umenie::popis_riadky(p, jazyk);
    }
    let nazov = if p.rok.is_empty() { p.nazov.clone() } else { format!("{} ({})", p.nazov, p.rok) };
    let licencia = p.licencia.as_ref().map(|l| l.text(jazyk)).unwrap_or_default();
    let mut casti: Vec<&str> = Vec::new();
    if !p.autor.is_empty() {
        casti.push(&p.autor);
    }
    casti.push(&licencia);
    casti.push(&p.zdroj);
    let kredit = casti.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
    let kredit = match zobrazenie {
        st::Zobrazenie::Vyplnit => format!("{}: {kredit}", if jazyk == "en" { "Photo" } else { "Foto" }),
        st::Zobrazenie::Cele => kredit,
    };
    [nazov, kredit].into_iter().filter(|x| !x.trim().is_empty()).collect()
}

/// Koreň balíkov (otvorený priečinok – na krabičke 2. oddiel karty, kým žije).
pub type Otvor = Box<dyn Fn() -> Option<Box<dyn AsRef<Path>>> + Send>;

/// Otvorený oddiel karty ako koreň balíkov.
struct NaKarte(crate::s3::Otvorene);

impl AsRef<Path> for NaKarte {
    fn as_ref(&self) -> &Path {
        self.0.priecinok()
    }
}

/// Koreň balíkov na 2. oddiele karty – na čítanie (`zapis = false`) alebo zápis.
pub fn na_karte(zapis: bool) -> Otvor {
    Box::new(move || {
        let k = crate::pocasie_domova::karta()?;
        let o = if zapis {
            k.0.otvor_na_datovom(st::PRIECINOK_KARTY).ok()?
        } else {
            k.0.otvor_na_datovom_citanie(st::PRIECINOK_KARTY).ok()?
        };
        Some(Box::new(NaKarte(o)) as Box<dyn AsRef<Path>>)
    })
}

/// Koreň balíkov v obyčajnom priečinku (skúšky).
#[cfg_attr(not(test), allow(dead_code))]
pub fn v_priecinku(p: PathBuf) -> Otvor {
    Box::new(move || Some(Box::new(p.clone()) as Box<dyn AsRef<Path>>))
}

/// **Zdroj šetriča** – priečinok balíka: obrázky zo `ZOZNAM.TXT`, ktoré sú na karte (veľkosť sedí), s popisom.
pub struct ZdrojBalika {
    balik: st::Balik,
    otvor: Otvor,
    jazyk: String,
    zoznam: Mutex<st::Zoznam>,
    zaznam: Box<dyn Fn(String) + Send>,
}

impl ZdrojBalika {
    pub fn novy(
        balik: st::Balik,
        otvor: Otvor,
        jazyk: &str,
        zaznam: Box<dyn Fn(String) + Send>,
    ) -> ZdrojBalika {
        ZdrojBalika { balik, otvor, jazyk: jazyk.to_string(), zoznam: Mutex::new(Default::default()), zaznam }
    }
}

impl ZdrojAlbumu for ZdrojBalika {
    fn zoznam(&self) -> io::Result<ZoznamFotiek> {
        let k = (self.otvor)().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "karta"))?;
        let dir = (*k).as_ref().join(&self.balik.meno);
        let mut z = st::Zoznam::citaj(&dir);
        z.zaznamy.retain(|x| std::fs::metadata(dir.join(&x.subor)).is_ok_and(|m| m.len() == x.bajtov));
        (self.zaznam)(format!(
            "TV šetrič: fotky {} – obrázkov na karte {}",
            self.balik.meno,
            z.zaznamy.len()
        ));
        let fotky = z.zaznamy.iter().map(|x| PathBuf::from(&x.subor)).collect();
        *self.zoznam.lock().unwrap_or_else(|e| e.into_inner()) = z;
        Ok(ZoznamFotiek { fotky, nad_limit: false, chyby: 0 })
    }

    fn citaj(&self, cesta: &Path) -> io::Result<Vec<u8>> {
        let meno = cesta.to_string_lossy();
        if !st::je_meno_obrazka(&meno) {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        let k = (self.otvor)().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "karta"))?;
        let p = (*k).as_ref().join(&self.balik.meno).join(&*meno);
        if std::fs::metadata(&p)?.len() > st::NAJVIAC_OBRAZOK {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "obrázok je priveľký"));
        }
        std::fs::read(p)
    }

    fn popis(&self, cesta: &Path) -> Vec<String> {
        let z = self.zoznam.lock().unwrap_or_else(|e| e.into_inner());
        z.podla_suboru(&cesta.to_string_lossy())
            .map(|x| popis(x, self.balik.zobrazenie, &self.jazyk))
            .unwrap_or_default()
    }

    fn vyplnit(&self) -> bool {
        self.balik.zobrazenie == st::Zobrazenie::Vyplnit
    }

    fn tmave_pozadie(&self) -> bool {
        self.balik.zobrazenie == st::Zobrazenie::Cele
    }
}

/// Služba šetriča s fotkami balíka `balik` (obrázky z karty) – obrázky idú do kanála slučky Domova ako správy albumu.
pub fn spusti_so_zdrojom<V: Send + 'static>(
    balik: &str,
    jazyk: &str,
    odosli: mpsc::Sender<V>,
    sprava: fn(crate::setric_album::SpravaAlbumu) -> V,
) -> Option<crate::setric_album::SluzbaAlbumu> {
    let Some(b) = st::balik(balik) else {
        println!("TV šetrič: fotky {balik} – balík nie je v zozname systému – Nočná orchidea");
        return None;
    };
    let zdroj = ZdrojBalika::novy(b, na_karte(false), jazyk, Box::new(|r| println!("{r}")));
    let meno = balik.to_string();
    match crate::setric_album::SluzbaAlbumu::spusti(
        Box::new(zdroj),
        crate::plagaty::Teplo::krabicky(),
        Box::new(move |m| {
            let _ = odosli.send(sprava(m));
        }),
        Box::new(move |r| {
            println!("{}", r.replacen("TV šetrič: album", &format!("TV šetrič: fotky {meno}"), 1))
        }),
    ) {
        Ok(s) => Some(s),
        Err(e) => {
            println!("TV šetrič: fotky {balik} – vlákno sa nespustilo ({e})");
            None
        }
    }
}

// ------------------------------------------------------------------------------------------- sťahovanie

/// Vlastné HTTPS KLÍČa (overenie autorít Mozilla s časom systému), `User-Agent` podľa pravidiel Wikimedia.
struct Https {
    ua: String,
}

impl st::Siet for Https {
    fn ziskaj(&mut self, adresa: &str, najviac: usize) -> Result<Vec<u8>, st::ChybaZdroja> {
        use orchidea_siet::http;
        let teraz =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (overenie, _) = orchidea_siet::x509::Overenie::mozilla(teraz as i64);
        let nastavenie = http::Nastavenie {
            cakanie: Duration::from_secs(15),
            necinnost: Duration::from_secs(30),
            presmerovani: 3,
            overenie: Some(&overenie),
        };
        let mut preloz = |meno: &str| http::preloz_systemom(meno).map_err(http::Chyba::Spojenie);
        // H252: aj `Accept` (403 rozhrania múzea bez nej)
        let polia = [("User-Agent", self.ua.as_str()), ("Accept", st::ACCEPT)];
        let mut odp = http::stiahni_s(adresa, &polia, &mut preloz, nastavenie).map_err(|e| {
            st::ChybaZdroja::Ina(match e {
                http::Chyba::Tls(_) | http::Chyba::Zabezpecene(_) => "TLS".into(),
                http::Chyba::Preklad(_) => "preklad mena".into(),
                http::Chyba::Spojenie(e) => format!("spojenie {:?}", e.kind()),
                _ => "HTTP".into(),
            })
        })?;
        match odp.hlavicka.stav {
            200 => odp.telo.cele(najviac).map_err(|e| st::ChybaZdroja::Ina(format!("telo {:?}", e.kind()))),
            429 | 500..=599 => Err(st::ChybaZdroja::Pockaj(st::cakanie_po(odp.hlavicka.pole("retry-after")))),
            // H252: 403 (ochrana pred robotmi, dočasný limit) – neskôr znova, nie chyba balíka
            403 => Err(st::ChybaZdroja::Pockaj(st::CAKANIE_PO_403_S)),
            s => Err(st::ChybaZdroja::Ina(format!("HTTP {s}"))),
        }
    }
}

/// Stav sťahovania jedného balíka v službe.
#[derive(Debug, Default)]
struct StavBalika {
    stahovanie: st::Stahovanie,
    /// nič na práci do (plný, vyčerpaný, chyby)
    pokoj_do: Option<Instant>,
    chyb: u32,
    /// **H252:** posledná odpoveď zberača (čas, obrázkov na serveri, z nich krabička ešte nemá)
    zo_zberaca: Option<(Instant, usize, usize)>,
    /// **H252:** zberač obrázky nedáva (neodpovedá, starý zberač) – zo zdroja do
    bez_zberaca_do: Option<Instant>,
}

/// **H252:** žiadosť služby fotiek pre proces 1 a odpoveď zberača (v pamäti RAM).
pub const PRIECINOK_RUN: &str = "/run/sklenik/setrice";
pub const SUBOR_ZIADOSTI: &str = "ziadost";
pub const SUBOR_ODPOVEDE: &str = "odpoved";
/// **H252:** proces 1 sa pýta na ďalší obrázok najskôr po tomto čase (rytmus otázok zberača).
pub const ZO_ZBERACA_KAZDYCH: Duration = Duration::from_secs(20);
/// **H252:** bez odpovede zberača toľko → zberač nie je (mimo domácej siete) – sťahovanie zo zdroja.
pub const CAKAT_NA_ZBERAC: Duration = Duration::from_secs(180);
/// **H252:** zo zdroja (bez zberača) toľko, potom znova skúsiť zberač.
pub const BEZ_ZBERACA: Duration = Duration::from_secs(15 * 60);

/// **H252 – obrázky zo servera zberača:** odpoveď zberača (od procesu 1) do balíka na karte, inak nová žiadosť.
/// `None` = zberač nepomôže (neodpovedá, starý, nemá žiadny obrázok balíka) – krok zo zdroja; `Some(riadok)` = krok
/// bol cez zberač (riadok do denníka – len počty a meno balíka).
fn zo_zberaca(
    meno: &str,
    otvor: &mut dyn FnMut() -> Option<Box<dyn AsRef<Path>>>,
    s: &mut StavBalika,
    cakajuci: &mut Option<(String, Instant)>,
    run: &Path,
    teraz: Instant,
) -> Option<Option<String>> {
    if s.bez_zberaca_do.is_some_and(|t| teraz < t) {
        return None;
    }
    let mut riadok = None;
    let mut plny = false;
    // 1. odpoveď na čakajúcu žiadosť
    if let Some((b, od)) = cakajuci.clone() {
        // žiadosť iného balíka ešte čaká – tento počká (jedna žiadosť naraz)
        if b != meno && teraz.saturating_duration_since(od) < CAKAT_NA_ZBERAC {
            return Some(None);
        }
        let p = run.join(SUBOR_ODPOVEDE);
        match std::fs::read(&p) {
            Ok(d) => {
                let _ = std::fs::remove_file(&p);
                *cakajuci = None;
                if b == meno {
                    match st::odpoved_obrazka_z_bajtov(&d) {
                        None => {
                            // starý zberač alebo chyba – zo zdroja
                            s.bez_zberaca_do = Some(teraz + BEZ_ZBERACA);
                            return None;
                        }
                        Some(o) => {
                            s.zo_zberaca = Some((teraz, o.na_serveri, o.zostava));
                            if let Some((z, data)) = o.obrazok {
                                // H335: strop balíka a výmena podľa zberača (jeden starší von, nový dnu)
                                let r = match otvor() {
                                    Some(k) => st::pridaj_zo_zberaca_s(
                                        (*k).as_ref(),
                                        meno,
                                        z,
                                        &data,
                                        st::Limity::KRABICKA.bajtov,
                                        o.strop,
                                        &o.vyrad,
                                    ),
                                    None => Err("karta nejde".into()),
                                };
                                riadok = Some(match r {
                                    Ok((true, vymena)) => format!(
                                        "TV šetrič: {meno} – obrázok zo servera zberača{} (výber {}, ostáva {})",
                                        if vymena { " výmenou za starší" } else { "" },
                                        o.na_serveri,
                                        o.zostava.saturating_sub(1)
                                    ),
                                    Ok((false, _)) => {
                                        // H335: balík je plný (strop, karta) a nie je čo vymeniť – zberač sa
                                        // znova pýta až po čase (predtým ten istý obrázok dokola každú minútu)
                                        plny = true;
                                        s.zo_zberaca = Some((teraz, o.na_serveri, 0));
                                        format!("TV šetrič: {meno} – obrázok zo zberača už je alebo limit")
                                    }
                                    Err(e) => {
                                        format!("TV šetrič: {meno} – obrázok zo zberača nezapísaný ({e})")
                                    }
                                });
                            }
                        }
                    }
                }
            }
            Err(_) if teraz.saturating_duration_since(od) >= CAKAT_NA_ZBERAC => {
                *cakajuci = None;
                let _ = std::fs::remove_file(run.join(SUBOR_ZIADOSTI));
                s.bez_zberaca_do = Some(teraz + BEZ_ZBERACA);
                return None;
            }
            // ešte čaká – zo zdroja nie (zberač je asi doma)
            Err(_) => return Some(None),
        }
    }
    // 2. zberač nemá žiadny obrázok balíka – zo zdroja (krabička mimo domu či server balík ešte nezačal)
    if riadok.is_none()
        && s.zo_zberaca.is_some_and(|(t, n, _)| n == 0 && teraz.saturating_duration_since(t) < BEZ_ZBERACA)
    {
        return None;
    }
    // 3. nová žiadosť – odtlačky obrázkov, ktoré krabička má
    if cakajuci.is_none() {
        let k = otvor()?;
        // H335: len obrázky, ktoré na karte naozaj sú (záznam bez súboru zberač pošle znova)
        let mam = st::odtlacky_na_karte(&(*k).as_ref().join(meno));
        drop(k);
        // všetko zo zberača už je a server nemá nové – nič (server sťahuje sám)
        if (riadok.is_none() || plny)
            && s.zo_zberaca.is_some_and(|(t, n, zost)| {
                zost == 0 && n > 0 && teraz.saturating_duration_since(t) < BEZ_ZBERACA
            })
        {
            return Some(riadok);
        }
        if crate::s3_krajiny::zapis_run(run, SUBOR_ZIADOSTI, &st::ziadost_obrazka(meno, &mam)).is_ok() {
            *cakajuci = Some((meno.to_string(), teraz));
        } else {
            return None;
        }
    }
    Some(riadok)
}

/// Krok sťahovania balíka – riadok do denníka (len počty) a odklad balíka.
fn vyhodnot(
    meno: &str,
    k: &st::Krok,
    s: &mut StavBalika,
    teraz: Instant,
) -> (Option<String>, Option<Duration>) {
    let mut odklad_vsetkych = None;
    let riadok = match k {
        st::Krok::Obrazok { bajtov } => {
            s.chyb = 0;
            Some(format!("TV šetrič: fotky {meno} – obrázok {} kB na karte", bajtov.div_ceil(1024)))
        }
        st::Krok::Otazka { novych, preskocenych } => {
            s.chyb = 0;
            Some(format!("TV šetrič: fotky {meno} – otázka: nových {novych}, preskočených {preskocenych}"))
        }
        st::Krok::Plny => {
            s.pokoj_do = Some(teraz + Duration::from_secs(6 * 3600));
            Some(format!("TV šetrič: fotky {meno} – limit balíka alebo karty – ďalšie sťahovanie o 6 h"))
        }
        st::Krok::Vycerpane => {
            s.stahovanie.znova();
            s.pokoj_do = Some(teraz + Duration::from_secs(24 * 3600));
            Some(format!("TV šetrič: fotky {meno} – zdroj prejdený – nové obrázky o 24 h"))
        }
        st::Krok::Pockaj(sek) => {
            odklad_vsetkych = Some(Duration::from_secs(*sek));
            Some(format!("TV šetrič: fotky {meno} – zdroj je preťažený – čakanie {sek} s"))
        }
        st::Krok::Chyba(e) => {
            s.chyb += 1;
            if s.chyb >= 3 {
                s.pokoj_do = Some(teraz + Duration::from_secs(1800));
            }
            Some(format!(
                "TV šetrič: fotky {meno} – {e}{}",
                if s.chyb >= 3 { " – ďalší pokus o 30 min" } else { "" }
            ))
        }
    };
    (riadok, odklad_vsetkych)
}

/// **H335:** rytmus kopírovania hotových obrázkov zo servera zberača (malé dávky – jeden obrázok na krok).
pub const KROK_KOPIE: Duration = Duration::from_secs(20);
/// **H335:** keď nie je čo kopírovať (všetko je, zberač nie je doma), vlákno sa zobudí až o toľko.
pub const BEZ_PRACE: Duration = Duration::from_secs(300);
/// **H246:** najmenší odstup krokov sťahovania zo zdroja (jeden krok za minútu).
const ODSTUP_ZDROJA: Duration = Duration::from_secs(50);

/// **H335:** pokyn slučky Domova službe fotiek – balíky zvoleného šetriča a či smie aj **zo zdroja** (sťahovanie
/// a úprava obrázka – Domov na obrazovke bez šetriča, H386 v obraze u používateľa aj počas šetriča a pri zhasnutom
/// obraze; kopírovanie hotových súborov zo zberača smie vždy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pokyn {
    pub baliky: Vec<String>,
    pub zdroj: bool,
    /// **H386:** krabička má kľúč zberača (`false` = obraz u používateľa – zberač sa nepýta, balíky po poradí do
    /// [`st::STROP_KRABICKY`])
    pub zberac: bool,
}

/// **H386:** ako služba fotiek pracuje na tejto krabičke – zo `SKLENIK.TXT` raz pri štarte Domova.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RezimFotiek {
    /// obraz u používateľa (`rezim=pouzivatel`) – zo zdroja aj počas šetriča a pri zhasnutom obraze
    pub pouzivatel: bool,
    /// kľúč domácnosti pre zberač meraní je na karte (inak sa zberač nepýta)
    pub zberac: bool,
}

impl RezimFotiek {
    pub fn z_nastavenia(n: &sklenik_karta::NastavenieZariadenia) -> RezimFotiek {
        RezimFotiek { pouzivatel: n.pouzivatel, zberac: n.zberac.is_some() }
    }
}

/// **H386:** smie služba v tomto pokyne aj **zo zdroja**? Domov na obrazovke bez šetriča ako doteraz; v obraze
/// u používateľa aj počas šetriča a pri zhasnutom obraze, ale len pod **cieľom** strážcu (chladný systém – nie až
/// pod stropom). Film, kláves a strop si služba overí pred krokom sama (`smie`).
pub fn zdroj_smie(domov: bool, pouzivatel: bool, teplota: Option<f64>, ciel: f64) -> bool {
    domov || (pouzivatel && teplota.is_some_and(|t| t < ciel))
}

/// **H386:** limity kroku zo zdroja – s kľúčom zberača podľa balíka ([`st::Limity::KRABICKA`]), bez neho (obraz
/// u používateľa) každý balík najviac [`st::STROP_KRABICKY`] obrázkov, aby sa na kľúč zmestili všetky balíky.
fn limity_zdroja(b: &st::Balik, zberac: bool) -> st::Limity {
    if zberac {
        st::Limity::KRABICKA
    } else {
        st::Limity { poloziek: Some(st::STROP_KRABICKY.min(b.najviac)), ..st::Limity::KRABICKA }
    }
}

/// **H335:** čo ďalej s balíkom v kroku služby.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Praca {
    /// hotové obrázky zo zberača (žiadosť alebo odpoveď)
    Kopia,
    /// zberač nepomôže – krok zo zdroja (len so súhlasom slučky Domova)
    Zdroj,
    /// nič (všetko je, alebo zdroj teraz nesmie)
    Nic,
}

impl StavBalika {
    /// **H335:** práca balíka v čase `teraz`; `zdroj` = krok zo zdroja je dovolený; `zberac` = krabička má kľúč
    /// zberača (H386: bez neho rovno zo zdroja).
    fn praca(&self, teraz: Instant, zdroj: bool, zberac: bool) -> Praca {
        let cerstve = |t: Instant| teraz.saturating_duration_since(t) < BEZ_ZBERACA;
        let zo_zdroja =
            if zdroj && self.pokoj_do.is_none_or(|t| teraz >= t) { Praca::Zdroj } else { Praca::Nic };
        if !zberac || self.bez_zberaca_do.is_some_and(|t| teraz < t) {
            return zo_zdroja;
        }
        match self.zo_zberaca {
            // zberač nemá žiadny obrázok balíka – len zdroj
            Some((t, 0, _)) if cerstve(t) => zo_zdroja,
            // všetko z výberu zberača už na karte je
            Some((t, _, 0)) if cerstve(t) => Praca::Nic,
            _ => Praca::Kopia,
        }
    }
}

/// **H335:** balík ďalšieho kroku – najprv ten, ktorého žiadosť u zberača čaká (odpoveď sa hneď spracuje a pýta sa
/// ďalší obrázok toho istého balíka), inak po kruhu prvý, ktorý má prácu. **H386:** bez zberača po poradí od
/// prvého (balíky zvoleného šetriča sú vpredu – naplnia sa skôr), kruh `kolo` sa nepoužije.
fn dalsi_balik(
    baliky: &[String],
    stavy: &std::collections::HashMap<String, StavBalika>,
    cakajuci: Option<&str>,
    kolo: usize,
    teraz: Instant,
    zdroj: bool,
    zberac: bool,
) -> Option<(usize, Praca)> {
    if let Some(i) = cakajuci.and_then(|b| baliky.iter().position(|m| m == b)) {
        return Some((i, Praca::Kopia));
    }
    let kolo = if zberac { kolo } else { 0 };
    let nove = if zberac {
        Praca::Kopia
    } else if zdroj {
        Praca::Zdroj
    } else {
        Praca::Nic
    };
    (0..baliky.len()).map(|j| (kolo + j) % baliky.len()).find_map(|i| {
        let p = stavy.get(&baliky[i]).map_or(nove, |s| s.praca(teraz, zdroj, zberac));
        (p != Praca::Nic).then_some((i, p))
    })
}

/// **Služba fotiek šetriča** – jedno vlákno s nízkou prioritou.
///
/// **H335 (vlastník 19. 12.: na karte 02 len 5 obrázkov; šetrič sa zapína po 1 min, sťahovanie chcelo 2 min Domova
/// bez šetriča – podmienka takmer nikdy nenastala):** vlákno pracuje **samo** – hotové obrázky zo servera zberača
/// kopíruje po jednom každých [`KROK_KOPIE`] **aj počas šetriča a pri zhasnutom obraze**, keď to dovolí `smie`
/// (film nehrá, 2 min bez klávesu, krabička pod stropom strážcu). Kopírovanie je len zápis hotového súboru na
/// kartu (overenie odtlačku) – žiadne dekódovanie ani sieť mimo domu. **Zo zdroja** (sťahovanie a úprava obrázka)
/// ide ako doteraz len krok za minútu a len so súhlasom slučky Domova ([`Pokyn::zdroj`] – Domov na obrazovke bez
/// šetriča; **H386** v obraze u používateľa aj počas šetriča a pri zhasnutom obraze – [`zdroj_smie`]), keď
/// zberač neodpovedá alebo balík nemá (bez kľúča zberača rovno – [`Pokyn::zberac`]). Keď nie je čo robiť, vlákno
/// spí [`BEZ_PRACE`].
pub struct SluzbaFotiek {
    tx: mpsc::Sender<Pokyn>,
}

impl SluzbaFotiek {
    pub fn spusti(smie: Box<dyn Fn() -> bool + Send>) -> Option<SluzbaFotiek> {
        let (tx, rx) = mpsc::channel::<Pokyn>();
        std::thread::Builder::new()
            .name("setrice".into())
            .spawn(move || {
                let _ = crate::sys::nizka_priorita();
                let mut siet = Https { ua: st::user_agent("klic", crate::aktualizacia::verzia()) };
                let mut stavy: std::collections::HashMap<String, StavBalika> = Default::default();
                let mut kolo = 0usize;
                let mut vsetky_do: Option<Instant> = None;
                // H246: začiatok posledného kroku zo zdroja – najviac jeden za minútu
                let mut posledny_zdroj: Option<Instant> = None;
                let mut posledny: Option<Instant> = None;
                let otvor = na_karte(true);
                // H252: balík, pre ktorý čaká žiadosť o obrázok zo zberača (proces 1), a odkedy
                let mut cakajuci: Option<(String, Instant)> = None;
                let mut baliky: Vec<String> = Vec::new();
                // H386: kľúč zberača (z posledného pokynu – nemení sa za behu)
                let mut zberac = true;
                let mut cakaj = BEZ_PRACE;
                loop {
                    let mut zdroj = false;
                    match rx.recv_timeout(cakaj) {
                        Ok(p) => {
                            zdroj = p.zdroj;
                            zberac = p.zberac;
                            baliky = p.baliky;
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                    // nahromadené pokyny – platí posledný
                    while let Ok(p) = rx.try_recv() {
                        zdroj = p.zdroj;
                        zberac = p.zberac;
                        baliky = p.baliky;
                    }
                    cakaj = BEZ_PRACE;
                    if baliky.is_empty() {
                        continue;
                    }
                    let teraz = Instant::now();
                    // krok najviac raz za KROK_KOPIE (pokyn slučky môže prísť hocikedy)
                    if let Some(t) = posledny
                        && teraz < t + KROK_KOPIE
                    {
                        cakaj = (t + KROK_KOPIE).saturating_duration_since(teraz).max(Duration::from_secs(1));
                        continue;
                    }
                    // človek, film alebo teplo – neskôr (bez práce s kartou)
                    if !smie() {
                        cakaj = 3 * KROK_KOPIE;
                        continue;
                    }
                    let zdroj = zdroj
                        && vsetky_do.is_none_or(|t| teraz >= t)
                        && posledny_zdroj.is_none_or(|t| teraz >= t + ODSTUP_ZDROJA);
                    let cak = cakajuci.as_ref().map(|c| c.0.as_str());
                    let Some((i, mut praca)) = dalsi_balik(&baliky, &stavy, cak, kolo, teraz, zdroj, zberac)
                    else {
                        continue;
                    };
                    let meno = baliky[i].clone();
                    if cakajuci.is_none() {
                        kolo = i + 1;
                    }
                    let Some(b) = st::balik(&meno) else { continue };
                    let s = stavy.entry(meno.clone()).or_default();
                    let mut o = || otvor();
                    posledny = Some(teraz);
                    cakaj = KROK_KOPIE;
                    if praca == Praca::Kopia {
                        // H252: hotové obrázky zo servera zberača (LAN); zo zdroja len keď ich zberač nemá
                        match zo_zberaca(&meno, &mut o, s, &mut cakajuci, Path::new(PRIECINOK_RUN), teraz) {
                            Some(r) => {
                                if let Some(r) = r {
                                    println!("{r}");
                                }
                                continue;
                            }
                            None => praca = s.praca(teraz, zdroj, zberac),
                        }
                    }
                    if praca != Praca::Zdroj {
                        continue;
                    }
                    s.pokoj_do = None;
                    posledny_zdroj = Some(teraz);
                    let k = s.stahovanie.krok_s(&mut o, &b, &mut siet, &uprav, limity_zdroja(&b, zberac));
                    let (riadok, odklad) = vyhodnot(&meno, &k, s, Instant::now());
                    vsetky_do = odklad.map(|d| Instant::now() + d);
                    if let Some(r) = riadok {
                        println!("{r}");
                    }
                }
            })
            .ok()?;
        Some(SluzbaFotiek { tx })
    }

    /// Pokyn slučky Domova: balíky zvoleného šetriča, súhlas so sťahovaním zo zdroja a či má krabička kľúč zberača.
    pub fn dopln(&self, baliky: Vec<String>, zdroj: bool, zberac: bool) {
        let _ = self.tx.send(Pokyn { baliky, zdroj, zberac });
    }
}

// ------------------------------------------------------------------------------------------ import a export

/// Kam sa pripojí USB kľúč pri importe a exporte balíkov.
pub(crate) const USB_SETRICE: &str = "/run/tv-usb-setrice";

/// Spúšťací disk (`mmcblk0`, `sda`) – ten sa ako USB kľúč nikdy nepripojí (X96 môže štartovať z kľúča).
fn spustaci_disk() -> Option<String> {
    crate::s3::disk_karty()
}

/// Oddiely USB kľúčov okrem spúšťacieho disku (`/dev/sdX1` …).
fn oddiely_usb() -> Vec<String> {
    let spustaci = spustaci_disk();
    let mut v = Vec::new();
    for z in std::fs::read_dir("/sys/block").into_iter().flatten().flatten() {
        let meno = z.file_name().to_string_lossy().to_string();
        if !meno.starts_with("sd") || spustaci.as_deref() == Some(meno.as_str()) {
            continue;
        }
        let mut oddiely: Vec<String> = std::fs::read_dir(z.path())
            .into_iter()
            .flatten()
            .flatten()
            .map(|o| o.file_name().to_string_lossy().to_string())
            .filter(|o| o.starts_with(&meno))
            .collect();
        oddiely.sort();
        if oddiely.is_empty() {
            oddiely.push(meno);
        }
        v.extend(oddiely.into_iter().map(|o| format!("/dev/{o}")));
    }
    v
}

/// Pripojený USB kľúč (odpojí sa, keď zanikne).
pub(crate) struct UsbKluc;

impl Drop for UsbKluc {
    fn drop(&mut self) {
        let _ = crate::sys::odpoj(USB_SETRICE);
    }
}

/// Pripojí prvý USB kľúč (okrem spúšťacieho disku), na ktorom `vyhovuje` – FAT, exFAT, NTFS, ext4.
pub(crate) fn pripoj_usb(zapis: bool, vyhovuje: &dyn Fn(&Path) -> bool) -> Option<UsbKluc> {
    use crate::sys;
    let _ = sys::odpoj(USB_SETRICE);
    let _ = std::fs::create_dir_all(USB_SETRICE);
    let priznaky = sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | if zapis { 0 } else { sys::MS_RDONLY };
    for o in oddiely_usb() {
        for typ in ["vfat", "exfat", "ntfs3", "ext4"] {
            // H327: cudzí ext4 len na čítanie s `noload` – bez nej by jadro prehralo denník a na disk zapísalo
            let volby = if typ == "ext4" && !zapis { crate::tv_obrazovka::VOLBY_EXT4_CITANIE } else { "" };
            if sys::pripoj_s_volbami(&o, USB_SETRICE, typ, priznaky, volby).is_ok() {
                if vyhovuje(Path::new(USB_SETRICE)) {
                    return Some(UsbKluc);
                }
                let _ = sys::odpoj(USB_SETRICE);
                break;
            }
        }
    }
    None
}

/// Text súhrnu importu na obrazovku a do denníka.
fn text_importu(r: &st::SuhrnImportu, zipov: usize) -> String {
    format!("Import: zip {zipov}, nové {}, rovnaké {}, preskočené {}", r.novych, r.rovnakych, r.preskocenych)
}

/// **Import balíkov** zo zipov v `zdroj` (koreň a `SETRICE/`) do koreňa balíkov `ciel` – súhrn a chyby.
pub fn importuj_zipy(zdroj: &Path, ciel: &Path) -> (st::SuhrnImportu, usize, Vec<String>) {
    let mut s = st::SuhrnImportu::default();
    let mut chyby = Vec::new();
    let zipy = st::zipy_v(zdroj);
    for z in &zipy {
        let r = std::fs::File::open(z)
            .map_err(|e| format!("{:?}", e.kind()))
            .and_then(|f| st::importuj(io::BufReader::new(f), ciel, st::NAJVIAC_BAJTOV_KARTY));
        match r {
            Ok(x) => {
                s.balikov += x.balikov;
                s.novych += x.novych;
                s.rovnakych += x.rovnakych;
                s.preskocenych += x.preskocenych;
            }
            Err(e) => chyby.push(e),
        }
    }
    (s, zipy.len(), chyby)
}

/// **Nastavenia → Šetrič → Importovať balík z USB:** zipy na USB kľúči (len na čítanie), inak na 2. oddiele karty;
/// rozbalí sa na kartu do `ORCHIDEA/PAMAT/SETRICE/`. Vráti text na obrazovku (a do denníka).
pub fn importuj_z_usb() -> String {
    let usb = pripoj_usb(false, &|p| !st::zipy_v(p).is_empty());
    let Some(karta) = crate::pocasie_domova::karta() else { return "Import: karta nejde".into() };
    let r = match &usb {
        Some(_) => karta
            .0
            .otvor_na_datovom(st::PRIECINOK_KARTY)
            .map(|o| importuj_zipy(Path::new(USB_SETRICE), o.priecinok())),
        // zip na 2. oddiele karty (koreň alebo SETRICE/) – ten istý oddiel, jedno otvorenie
        None => karta.0.otvor_na_datovom("").map(|o| {
            let koren = o.priecinok().to_path_buf();
            importuj_zipy(&koren, &koren.join(st::PRIECINOK_KARTY))
        }),
    };
    drop(usb);
    match r {
        Ok((_, 0, _)) => "Import: balík .zip sa nenašiel (USB kľúč – koreň alebo SETRICE)".into(),
        Ok((s, n, chyby)) if chyby.is_empty() => text_importu(&s, n),
        Ok((s, n, chyby)) => format!("{} · chyba: {}", text_importu(&s, n), chyby[0]),
        Err(e) => format!("Import: karta nejde ({:?})", e.kind()),
    }
}

/// **Export** balíkov `mena` z koreňa `zdroj` do priečinka `ciel` (`<balík>.zip`) – len balíky s obrázkami.
pub fn exportuj_do(zdroj: &Path, ciel: &Path, mena: &[&str]) -> Result<(usize, usize), String> {
    std::fs::create_dir_all(ciel).map_err(|e| format!("{:?}", e.kind()))?;
    let teraz =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let (mut zipov, mut obrazkov) = (0, 0);
    for m in mena {
        if st::pocet_obrazkov(&zdroj.join(m)) == 0 {
            continue;
        }
        let docasny = ciel.join(format!("{m}.zip.tmp"));
        let r = std::fs::File::create(&docasny)
            .map_err(|e| format!("{:?}", e.kind()))
            .and_then(|f| {
                st::zapis_zip(zdroj, &[*m], io::BufWriter::new(f), teraz).map_err(|e| e.to_string())
            })
            .and_then(|x| {
                std::fs::rename(&docasny, ciel.join(format!("{m}.zip")))
                    .map(|_| x)
                    .map_err(|e| format!("{:?}", e.kind()))
            });
        match r {
            Ok((n, _)) => {
                zipov += 1;
                obrazkov += n;
            }
            Err(e) => {
                let _ = std::fs::remove_file(&docasny);
                return Err(e);
            }
        }
    }
    Ok((zipov, obrazkov))
}

/// **Nastavenia → Šetrič → Exportovať šetriče na USB:** `SETRICE/<balík>.zip` na USB kľúč (nikdy spúšťací disk).
pub fn exportuj_na_usb() -> String {
    let Some(usb) = pripoj_usb(true, &|p| {
        // zapisovateľný kľúč
        let t = p.join(".orchidea-skuska");
        let ok = std::fs::write(&t, b"").is_ok();
        let _ = std::fs::remove_file(&t);
        ok
    }) else {
        return "Export: zapisovateľný USB kľúč sa nenašiel".into();
    };
    let Some(karta) = crate::pocasie_domova::karta() else { return "Export: karta nejde".into() };
    let mena: Vec<String> = st::baliky().into_iter().map(|b| b.meno).collect();
    let mena: Vec<&str> = mena.iter().map(String::as_str).collect();
    let r = karta
        .0
        .otvor_na_datovom_citanie(st::PRIECINOK_KARTY)
        .map_err(|e| format!("karta {:?}", e.kind()))
        .and_then(|o| exportuj_do(o.priecinok(), &Path::new(USB_SETRICE).join("SETRICE"), &mena));
    // zápis na kľúč dokončený pred odpojením
    crate::sys::zapis_vyrovnavacie();
    drop(usb);
    match r {
        Ok((0, _)) => "Export: na karte zatiaľ nie sú fotky šetriča".into(),
        Ok((z, n)) => format!("Export: {z} zip, obrázkov {n} – USB kľúč SETRICE"),
        Err(e) => format!("Export: nepodaril sa ({e})"),
    }
}

/// Posledný výsledok importu alebo exportu (text na obrazovku) a kedy.
static VYSLEDOK: Mutex<Option<(String, Instant)>> = Mutex::new(None);
/// Ako dlho ukazuje riadok „Balíky šetriča“ výsledok importu alebo exportu (potom počty obrázkov).
const VYSLEDOK_PLATI: Duration = Duration::from_secs(600);

/// Zapamätá výsledok importu alebo exportu pre riadok „Balíky šetriča“.
pub fn ohlas_vysledok(r: String) {
    *VYSLEDOK.lock().unwrap_or_else(|e| e.into_inner()) = Some((r, Instant::now()));
}

/// Hodnota riadku „Balíky šetriča“: čerstvý výsledok importu či exportu, inak počty obrázkov na karte.
pub fn stav_alebo_vysledok(jazyk: &str) -> Option<String> {
    let v = VYSLEDOK.lock().unwrap_or_else(|e| e.into_inner()).clone();
    match v {
        Some((r, t)) if t.elapsed() < VYSLEDOK_PLATI => Some(r),
        _ => stav_balikov(jazyk),
    }
}

/// **Stav balíkov** na karte (hodnota riadku „Balíky šetriča“) – „Slovensko 45 · Zem z vesmíru 12“.
pub fn stav_balikov(jazyk: &str) -> Option<String> {
    let k = (na_karte(false))()?;
    let v: Vec<String> = st::baliky()
        .iter()
        .map(|b| format!("{} {}", b.nadpis(jazyk), st::pocet_obrazkov(&(*k).as_ref().join(&b.meno))))
        .collect();
    Some(v.join(" · "))
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Čakanie na správu vlákna šetriča v skúškach. Vlákno beží s najnižšou prioritou (nice 19, `sys::nizka_priorita`)
    /// – pri súbežných skúškach na slabom stroji (CI ARM64 1 GB, 4 vlákna skúšok) dostane len zlomok procesora a 20 s
    /// nestačilo (25. 12. 2026). Úspešná skúška nečaká dlhšie – `recv_timeout` sa vráti hneď po správe.
    const CAKANIE_POZADIA: Duration = Duration::from_secs(120);
    use crate::setric_album::{PrikazAlbumu, SluzbaAlbumu, SpravaAlbumu};
    use std::sync::Arc;

    /// Zbierka skúšky na „serveri“: `n` obrázkov balíka `meno`, ktorých obsah začína `znak`.
    fn zbierka(koren: &Path, meno: &str, n: u8, znak: u8) {
        let b = st::balik(meno).unwrap();
        let mut z = st::Zoznam::citaj(&koren.join(meno));
        std::fs::create_dir_all(koren.join(meno)).unwrap();
        for i in 0..n {
            let d = vec![0xFF, 0xD8, 0xFF, znak, i, 9];
            let subor = format!("{znak:02x}{i:014x}.jpg");
            std::fs::write(koren.join(meno).join(&subor), &d).unwrap();
            let p = st::Polozka {
                id: format!("commons:File:{znak}-{i}.jpg"),
                licencia: Some(st::Licencia::Cc0),
                ..Default::default()
            };
            z.zaznamy.push(st::Zaznam {
                subor,
                bajtov: d.len() as u64,
                odtlacok: st::odtlacok(&d),
                polozka: p,
            });
        }
        z.zapis(&koren.join(meno), b.nadpis("sk")).unwrap();
    }

    /// **H335 – krabička len kopíruje, strop a výmenu určuje zberač:** naplnenie po strop výberu, v novom mesiaci
    /// výmena (starší von, iný dnu – balík sa nezmenší), a plný balík bez označenia na výmenu: nič sa nezmaže
    /// a zberač sa nepýta dokola (ďalšia žiadosť až po čase).
    #[test]
    fn h335_kopirovanie_zo_zberaca_strop_a_vymena() {
        let t = priecinok("h335-kopia");
        let (server, karta, run) = (t.join("server"), t.join("karta"), t.join("run"));
        zbierka(&server, "slovensko", 9, 1);
        std::fs::create_dir_all(&karta).unwrap();
        let k2 = karta.clone();
        let mut otvor = move || Some(Box::new(k2.clone()) as Box<dyn AsRef<Path>>);
        let mut s = StavBalika::default();
        let mut cak = None;
        let t0 = Instant::now();
        // kroky po 20 s; proces 1 a zberač odpovedia medzi krokmi výberom mesiaca `m`
        let mut kroky = |s: &mut StavBalika, od: u64, m: u32| -> (usize, usize) {
            let v = st::Vyber { strop: 4, vymena: 2, mesiac: m, bajtov: u64::MAX };
            let (mut novych, mut vymen) = (0, 0);
            for k in 0..12u64 {
                let teraz = t0 + Duration::from_secs(od + 20 * k);
                let r = zo_zberaca("slovensko", &mut otvor, s, &mut cak, &run, teraz);
                assert!(r.is_some(), "zberač pomáha – zo zdroja nie");
                if let Some(x) = r.flatten() {
                    assert!(x.contains("obrázok zo servera zberača"), "{x}");
                    assert!(!x.contains("File:") && !x.contains(".jpg"), "do denníka len počty: {x}");
                    novych += 1;
                    vymen += usize::from(x.contains("výmenou za starší"));
                }
                if let Ok(d) = std::fs::read(run.join(SUBOR_ZIADOSTI)) {
                    let _ = std::fs::remove_file(run.join(SUBOR_ZIADOSTI));
                    std::fs::write(run.join(SUBOR_ODPOVEDE), st::odpoved_obrazka_s(&server, &d, &v).unwrap())
                        .unwrap();
                }
            }
            (novych, vymen)
        };
        assert_eq!(kroky(&mut s, 0, 0), (4, 0), "naplnenie po strop výberu");
        assert_eq!(st::odtlacky_na_karte(&karta.join("slovensko")).len(), 4);
        assert_eq!(s.praca(t0 + Duration::from_secs(240), false, true), Praca::Nic, "všetko z výberu je");
        // o mesiac (zberač sa znova pýta po BEZ_ZBERACA): dva staršie von, dva iné dnu
        let neskor = BEZ_ZBERACA.as_secs() + 600;
        assert_eq!(s.praca(t0 + Duration::from_secs(neskor), false, true), Praca::Kopia);
        assert_eq!(kroky(&mut s, neskor, 1), (2, 2));
        assert_eq!(
            st::odtlacky_na_karte(&karta.join("slovensko")).len(),
            4,
            "balík sa nezmenšil ani neprerástol"
        );
        assert_eq!(st::pocet_obrazkov(&server.join("slovensko")), 9, "v zbierke zberača sa nič nemaže");
        // plný balík bez výmeny: karta má 4 vlastné obrázky (import), zberač ponúka iné a nič na vyradenie
        let karta2 = t.join("karta2");
        zbierka(&karta2, "slovensko", 4, 2);
        let k3 = karta2.clone();
        let mut otvor2 = move || Some(Box::new(k3.clone()) as Box<dyn AsRef<Path>>);
        let (mut s2, mut cak2) = (StavBalika::default(), None);
        let _ = std::fs::remove_file(run.join(SUBOR_ODPOVEDE));
        let v = st::Vyber { strop: 4, vymena: 2, mesiac: 0, bajtov: u64::MAX };
        assert_eq!(zo_zberaca("slovensko", &mut otvor2, &mut s2, &mut cak2, &run, t0), Some(None));
        let d = std::fs::read(run.join(SUBOR_ZIADOSTI)).unwrap();
        let _ = std::fs::remove_file(run.join(SUBOR_ZIADOSTI));
        std::fs::write(run.join(SUBOR_ODPOVEDE), st::odpoved_obrazka_s(&server, &d, &v).unwrap()).unwrap();
        let r = zo_zberaca("slovensko", &mut otvor2, &mut s2, &mut cak2, &run, t0 + KROK_KOPIE);
        assert!(r.flatten().is_some_and(|x| x.contains("už je alebo limit")));
        assert!(!run.join(SUBOR_ZIADOSTI).exists(), "plný balík – zberač sa nepýta dokola");
        assert_eq!(s2.praca(t0 + 2 * KROK_KOPIE, true, true), Praca::Nic);
        assert_eq!(st::odtlacky_na_karte(&karta2.join("slovensko")).len(), 4, "nič sa nezmazalo");
        let _ = std::fs::remove_dir_all(&t);
    }

    /// **H335:** výber balíka a práce v kroku služby – čakajúca žiadosť má prednosť, hotový balík sa preskočí,
    /// zo zdroja len so súhlasom slučky Domova (počas šetriča nikdy) a len keď zberač nepomôže.
    #[test]
    fn h335_praca_sluzby_fotiek() {
        let t0 = Instant::now();
        let neskor = t0 + Duration::from_secs(60);
        let baliky = vec!["slovensko".to_string(), "zem-z-vesmiru".to_string()];
        let mut stavy: std::collections::HashMap<String, StavBalika> = Default::default();
        // nič známe – kopírovanie, po kruhu
        assert_eq!(dalsi_balik(&baliky, &stavy, None, 0, neskor, false, true), Some((0, Praca::Kopia)));
        assert_eq!(dalsi_balik(&baliky, &stavy, None, 1, neskor, false, true), Some((1, Praca::Kopia)));
        // čakajúca žiadosť má prednosť pred kruhom
        assert_eq!(
            dalsi_balik(&baliky, &stavy, Some("zem-z-vesmiru"), 0, neskor, true, true),
            Some((1, Praca::Kopia))
        );
        // slovensko hotové (výber 80, ostáva 0) → ďalší balík; oba hotové → nič (vlákno spí BEZ_PRACE)
        stavy.entry("slovensko".into()).or_default().zo_zberaca = Some((t0, 80, 0));
        assert_eq!(dalsi_balik(&baliky, &stavy, None, 0, neskor, true, true), Some((1, Praca::Kopia)));
        stavy.entry("zem-z-vesmiru".into()).or_default().zo_zberaca = Some((t0, 80, 0));
        assert_eq!(dalsi_balik(&baliky, &stavy, None, 0, neskor, true, true), None);
        assert_eq!(
            dalsi_balik(&baliky, &stavy, None, 0, t0 + BEZ_ZBERACA, false, true),
            Some((0, Praca::Kopia))
        );
        // zberač balík nemá alebo neodpovedá: zo zdroja len so súhlasom (Domov bez šetriča) a mimo odkladu balíka
        let mut s = StavBalika { zo_zberaca: Some((t0, 0, 0)), ..Default::default() };
        assert_eq!((s.praca(neskor, true, true), s.praca(neskor, false, true)), (Praca::Zdroj, Praca::Nic));
        s = StavBalika { bez_zberaca_do: Some(t0 + BEZ_ZBERACA), ..Default::default() };
        assert_eq!((s.praca(neskor, true, true), s.praca(neskor, false, true)), (Praca::Zdroj, Praca::Nic));
        s.pokoj_do = Some(t0 + Duration::from_secs(3600));
        assert_eq!(s.praca(neskor, true, true), Praca::Nic, "balík zo zdroja odložený (plný, chyby)");
        assert_eq!(s.praca(t0 + BEZ_ZBERACA, true, true), Praca::Kopia, "po čase znova zberač");
        assert!(KROK_KOPIE < ODSTUP_ZDROJA && KROK_KOPIE < BEZ_PRACE);
    }

    /// **H386 – obraz u používateľa bez zberača:** zo zdroja aj počas šetriča a pri zhasnutom obraze, ale len pod
    /// cieľom strážcu; mimo režimu používateľa len Domov ako doteraz.
    #[test]
    fn h386_zdroj_aj_pocas_setrica_u_pouzivatela() {
        // (domov, používateľ, teplota) → smie zo zdroja (cieľ 60 °C)
        let pripady = [
            (true, false, None, true),
            (false, false, Some(40.0), false),
            (false, true, Some(52.0), true),
            (false, true, Some(60.0), false),
            (false, true, Some(66.0), false),
            (false, true, None, false),
            (true, true, Some(66.0), true),
        ];
        for (domov, pouzivatel, t, cakane) in pripady {
            assert_eq!(zdroj_smie(domov, pouzivatel, t, 60.0), cakane, "{domov} {pouzivatel} {t:?}");
        }
        let n = sklenik_karta::NastavenieZariadenia { pouzivatel: true, ..Default::default() };
        assert_eq!(RezimFotiek::z_nastavenia(&n), RezimFotiek { pouzivatel: true, zberac: false });
    }

    /// **H386:** bez kľúča zberača sa zberač nepýta (žiadne čakanie 3 min na odpoveď, ktorá nepríde), balíky idú po
    /// poradí (zvolený šetrič vpredu) a hotový či odložený balík pustí ďalší; strop balíka 80 obrázkov.
    #[test]
    fn h386_bez_zberaca_po_poradi_zo_zdroja() {
        let t0 = Instant::now();
        let baliky: Vec<String> =
            ["slovensko", "zem-z-vesmiru", "svetove-maliarstvo", "slovenske-umenie"].map(String::from).into();
        let mut stavy: std::collections::HashMap<String, StavBalika> = Default::default();
        // nič známe: rovno zo zdroja, vždy od prvého (kruh sa nepoužije); bez súhlasu nič
        assert_eq!(dalsi_balik(&baliky, &stavy, None, 2, t0, true, false), Some((0, Praca::Zdroj)));
        assert_eq!(dalsi_balik(&baliky, &stavy, None, 2, t0, false, false), None);
        // prvý plný (pokoj 6 h) → druhý; po čase znova prvý
        stavy.entry("slovensko".into()).or_default().pokoj_do = Some(t0 + Duration::from_secs(6 * 3600));
        assert_eq!(dalsi_balik(&baliky, &stavy, None, 0, t0, true, false), Some((1, Praca::Zdroj)));
        let neskor = t0 + Duration::from_secs(6 * 3600);
        assert_eq!(dalsi_balik(&baliky, &stavy, None, 3, neskor, true, false), Some((0, Praca::Zdroj)));
        // stav s čerstvou odpoveďou zberača sa bez kľúča neberie do úvahy
        let s = StavBalika { zo_zberaca: Some((t0, 80, 3)), ..Default::default() };
        assert_eq!((s.praca(t0, true, false), s.praca(t0, false, false)), (Praca::Zdroj, Praca::Nic));
        assert_eq!(s.praca(t0, true, true), Praca::Kopia, "s kľúčom ako doteraz");
        // strop balíka: bez zberača 80 (všetky balíky sa zmestia na kľúč), so zberačom podľa balíka
        let b = st::balik("slovenske-umenie").unwrap();
        assert_eq!(limity_zdroja(&b, false).poloziek, Some(st::STROP_KRABICKY.min(b.najviac)));
        assert_eq!(limity_zdroja(&b, true), st::Limity::KRABICKA);
        assert_eq!(limity_zdroja(&b, false).bajtov, st::NAJVIAC_BAJTOV_KARTY);
    }

    /// **H252:** služba fotiek berie obrázky zo servera zberača: žiadosť pre proces 1 (odtlačky, ktoré má), odpoveď
    /// zberača do balíka na karte; bez odpovede po čase zo zdroja; server bez obrázkov balíka – zo zdroja.
    #[test]
    fn h252_obrazky_zo_servera_zberaca() {
        let t = priecinok("h252-zberac");
        let (server, karta, run) = (t.join("server"), t.join("karta"), t.join("run"));
        // server: dva obrázky balíka slovensko (zoznam ako zapíše sťahovanie)
        let b = st::balik("slovensko").unwrap();
        let mut z = st::Zoznam::default();
        for i in 0..2u8 {
            let d = vec![0xFF, 0xD8, 0xFF, i, 9];
            let subor = format!("{i:016x}.jpg");
            std::fs::create_dir_all(server.join("slovensko")).unwrap();
            std::fs::write(server.join("slovensko").join(&subor), &d).unwrap();
            let p = st::Polozka {
                id: format!("commons:File:{i}.jpg"),
                licencia: Some(st::Licencia::Cc0),
                ..Default::default()
            };
            z.zaznamy.push(st::Zaznam {
                subor,
                bajtov: d.len() as u64,
                odtlacok: st::odtlacok(&d),
                polozka: p,
            });
        }
        z.zapis(&server.join("slovensko"), b.nadpis("sk")).unwrap();
        std::fs::create_dir_all(&karta).unwrap();
        let k2 = karta.clone();
        let mut otvor = move || Some(Box::new(k2.clone()) as Box<dyn AsRef<Path>>);
        let mut s = StavBalika::default();
        let mut cak = None;
        let t0 = Instant::now();
        let mut obrazkov = 0;
        for kolo in 0..6u64 {
            let teraz = t0 + Duration::from_secs(60 * kolo);
            let r = zo_zberaca("slovensko", &mut otvor, &mut s, &mut cak, &run, teraz);
            assert!(r.is_some(), "zberač pomáha – zo zdroja nie");
            if r.flatten().is_some_and(|x| x.contains("obrázok zo servera zberača")) {
                obrazkov += 1;
            }
            // proces 1 a zberač
            if let Ok(d) = std::fs::read(run.join(SUBOR_ZIADOSTI)) {
                let _ = std::fs::remove_file(run.join(SUBOR_ZIADOSTI));
                let odp = st::odpoved_obrazka(&server, &d).unwrap();
                std::fs::write(run.join(SUBOR_ODPOVEDE), odp).unwrap();
            }
        }
        assert_eq!(obrazkov, 2);
        assert_eq!(st::Zoznam::citaj(&karta.join("slovensko")).zaznamy.len(), 2);
        // zberač neodpovedá (žiadosť ostáva) – po čase zo zdroja
        let mut s = StavBalika::default();
        let mut cak = None;
        let _ = std::fs::remove_file(run.join(SUBOR_ODPOVEDE));
        assert_eq!(zo_zberaca("zem-z-vesmiru", &mut otvor, &mut s, &mut cak, &run, t0), Some(None));
        assert!(run.join(SUBOR_ZIADOSTI).exists());
        assert_eq!(
            zo_zberaca("zem-z-vesmiru", &mut otvor, &mut s, &mut cak, &run, t0 + CAKAT_NA_ZBERAC),
            None
        );
        assert_eq!(
            zo_zberaca("zem-z-vesmiru", &mut otvor, &mut s, &mut cak, &run, t0 + CAKAT_NA_ZBERAC),
            None
        );
        let _ = std::fs::remove_dir_all(&t);
    }

    fn priecinok(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("h240k-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// JPEG `w × h` (prechod) – vlastný kodér.
    fn jpeg(w: usize, h: usize) -> Vec<u8> {
        use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
        let v: Vec<u8> =
            (0..w * h).flat_map(|i| [(i % w * 255 / w) as u8, (i / w * 255 / h) as u8, 90]).collect();
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        orchidea_formaty::jpeg::zapis(&o, &Default::default()).unwrap()
    }

    /// Skúšobná sieť – zmenšenina 1920 × 1280 (3 : 2) pre každý obrázok, odpoveď API z vymyslenej vzorky.
    struct Siet {
        ziadosti: Vec<String>,
        obrazok: Vec<u8>,
        odpoved: String,
    }

    impl st::Siet for Siet {
        fn ziskaj(&mut self, a: &str, _: usize) -> Result<Vec<u8>, st::ChybaZdroja> {
            self.ziadosti.push(a.to_string());
            if a.starts_with(st::API_COMMONS) {
                Ok(self.odpoved.clone().into_bytes())
            } else {
                Ok(self.obrazok.clone())
            }
        }
    }

    const ODPOVED: &str = r#"{"query":{"pages":[{"title":"File:Hrad.jpg","imageinfo":[{
        "thumburl":"https://upload.example/1920px-Hrad.jpg","thumbwidth":1920,"thumbheight":1280,
        "descriptionurl":"https://commons.wikimedia.org/wiki/File:Hrad.jpg","width":3000,"height":2000,"mime":"image/jpeg",
        "extmetadata":{"ObjectName":{"value":"Hrad"},"Artist":{"value":"Eva"},"License":{"value":"cc-by-sa-4.0"},
        "DateTimeOriginal":{"value":"2021-06-01"}}}]}]}}"#;

    /// **H240 – celá cesta na krabičke (bez siete):** krok sťahovania so skutočnou úpravou (vlastný JPEG – orez
    /// 3 : 2 → 1920 × 1080), zoznam na „karte“, šetrič z balíka: obrázok na celú plochu plátna a popis
    /// „Hrad (2021)“ + „Foto: Eva · CC BY-SA 4.0 · Wikimedia Commons“; v denníku len počty a meno balíka.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok, vlákna")]
    #[test]
    fn h240_fotky_stiahnute_a_na_obrazovke() {
        let koren = priecinok("cesta");
        let b = st::balik("slovensko").unwrap();
        let mut s = Siet { ziadosti: Vec::new(), obrazok: jpeg(1920, 1280), odpoved: ODPOVED.into() };
        let mut stah = st::Stahovanie::default();
        let otvor = v_priecinku(koren.clone());
        let mut o = || otvor();
        assert!(matches!(
            stah.krok_s(&mut o, &b, &mut s, &uprav, st::Limity::KRABICKA),
            st::Krok::Otazka { novych: 1, .. }
        ));
        assert!(matches!(
            stah.krok_s(&mut o, &b, &mut s, &uprav, st::Limity::KRABICKA),
            st::Krok::Obrazok { .. }
        ));
        let z = st::Zoznam::citaj(&koren.join("slovensko"));
        assert_eq!(z.zaznamy.len(), 1);
        let d = std::fs::read(koren.join("slovensko").join(&z.zaznamy[0].subor)).unwrap();
        let p = orchidea_formaty::citaj_popis(&d, &Default::default()).unwrap();
        assert_eq!((p.sirka, p.vyska), (1920, 1080), "orez na celú obrazovku");
        assert!(s.ziadosti[0].contains("Category%3AFeatured%20pictures%20of%20Slovakia"));
        // šetrič z balíka
        let dennik = Arc::new(Mutex::new(Vec::<String>::new()));
        let (d1, d2) = (dennik.clone(), dennik.clone());
        let zdroj = ZdrojBalika::novy(
            b,
            v_priecinku(koren.clone()),
            "sk",
            Box::new(move |r| d1.lock().unwrap().push(r)),
        );
        let (tx, rx) = mpsc::channel();
        let sl = SluzbaAlbumu::spusti(
            Box::new(zdroj),
            crate::plagaty::Teplo::ziadne(),
            Box::new(move |m| {
                let _ = tx.send(m);
            }),
            Box::new(move |r| d2.lock().unwrap().push(r)),
        )
        .unwrap();
        sl.posli(PrikazAlbumu::Zacni { sirka: 960, vyska: 540, obdobie: None });
        match rx.recv_timeout(CAKANIE_POZADIA) {
            Ok(SpravaAlbumu::Fotka(f)) => {
                assert_eq!((f.obraz.w, f.obraz.h), (960, 540));
                assert_eq!(f.popis, ["Hrad (2021)", "Foto: Eva · CC BY-SA 4.0 · Wikimedia Commons"]);
            }
            _ => panic!("fotka"),
        }
        sl.posli(PrikazAlbumu::Koniec);
        let d = dennik.lock().unwrap();
        assert!(d.iter().any(|r| r.contains("fotky slovensko – obrázkov na karte 1")), "{d:?}");
        assert!(d.iter().all(|r| !r.contains("Eva") && !r.contains("Hrad")), "{d:?}");
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// **H240 – popis:** fotka s rokom, voľné dielo bez autora, umenie (celé dielo) bez „Foto:“, angličtina.
    #[test]
    fn h240_popis_obrazka() {
        let mut z = st::Zaznam {
            subor: "0123456789abcdef.jpg".into(),
            bajtov: 1,
            odtlacok: "b3:00".into(),
            polozka: st::Polozka {
                id: "commons:File:A.jpg".into(),
                nazov: "Dunaj".into(),
                licencia: Some(st::Licencia::VolneDielo),
                zdroj: "Wikimedia Commons".into(),
                ..Default::default()
            },
        };
        assert_eq!(
            popis(&z, st::Zobrazenie::Vyplnit, "sk"),
            ["Dunaj", "Foto: voľné dielo · Wikimedia Commons"]
        );
        assert_eq!(
            popis(&z, st::Zobrazenie::Vyplnit, "en"),
            ["Dunaj", "Photo: public domain · Wikimedia Commons"]
        );
        z.polozka.autor = "Alfons Mucha".into();
        z.polozka.rok = "1896".into();
        z.polozka.licencia = Some(st::Licencia::Cc0);
        z.polozka.zdroj = "The Met".into();
        // H241: umenie – autor je umelec; fotka z Commons aj v balíku umenia „Foto: …“ (fotograf)
        assert_eq!(
            popis(&z, st::Zobrazenie::Cele, "cs"),
            ["Dunaj", "Foto: Alfons Mucha · CC0 · Wikimedia Commons"]
        );
        z.polozka.id = "met:1".into();
        assert_eq!(
            popis(&z, st::Zobrazenie::Cele, "cs"),
            ["Alfons Mucha – Dunaj (1896)", "The Met · Volné dílo"]
        );
    }

    /// **H240 – export a import cez priečinky (ako USB a karta):** export len balíkov s obrázkami → `<balík>.zip`;
    /// import na „inú krabičku“ → nové; import toho istého znova → žiadna zmena; stav balíkov.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h240_export_a_import_cez_usb() {
        let karta = priecinok("export-karta");
        let b = st::balik("zem-z-vesmiru").unwrap();
        let mut s = Siet { ziadosti: Vec::new(), obrazok: jpeg(1920, 1080), odpoved: ODPOVED.into() };
        let mut stah = st::Stahovanie::default();
        for _ in 0..2 {
            stah.krok(&karta, &b, &mut s, &uprav, st::Limity::KRABICKA);
        }
        let usb = priecinok("export-usb");
        let (z, n) = exportuj_do(&karta, &usb.join("SETRICE"), &["slovensko", "zem-z-vesmiru"]).unwrap();
        assert_eq!((z, n), (1, 1), "len balík s obrázkami");
        assert!(usb.join("SETRICE").join("zem-z-vesmiru.zip").is_file());
        assert!(!usb.join("SETRICE").join("zem-z-vesmiru.zip.tmp").exists());
        let ina = priecinok("export-ina");
        let (r, zipov, chyby) = importuj_zipy(&usb, &ina);
        assert_eq!((r.novych, zipov, chyby.len()), (1, 1, 0));
        let (r, _, _) = importuj_zipy(&usb, &ina);
        assert_eq!((r.novych, r.rovnakych), (0, 1), "druhýkrát nič nové");
        assert_eq!(text_importu(&r, 1), "Import: zip 1, nové 0, rovnaké 1, preskočené 0");
        for d in [karta, usb, ina] {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}
