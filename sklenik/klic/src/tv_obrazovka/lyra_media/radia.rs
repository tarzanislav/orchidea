//! **H430 – Rádiá v LÝRE** (vlákno D; kroky R1–R3 z `docs/lyra-radia-hudba-vyskum.md`): záložka Rádiá
//! v Mojich médiách – zoznam staníc a prehrávanie.
//!
//! - **Zoznam:** zabudovaný štartovací zoznam z balíka `lyra-radia` (overený sondou v CI); krabička adresár staníc
//!   nevolá, žiadne kliknutia ani hlasy. Koreň: naposledy počúvaná stanica (OK = hrá – „dve stlačenia“), priečinky
//!   **Obľúbené** (keď nejaké sú), **Slovensko**, **Česko** a **Témy** (vážna hudba, jazz, relax …).
//! - **Prehrávanie:** prehrávač živého prúdu (`klic --prehraj --prud`) bez obrazovky ako rádio IPTV; ďalšia stanica
//!   ide **tomu istému procesu** ako nová úloha (prepnutie bez reštartu). Obrazovka je stmavená obrazovka hudby
//!   v režime rádia ([`PrehravaHudbu::radio`]) s menom stanice a práve hranou skladbou (ICY); po
//!   [`super::ZHASNUTIE_HUDBY`] zhasne úplne (rádio hrá ďalej).
//! - **Ovládanie:** OK pauza (prúd sa zastaví – žiadna sieť ani dekódovanie, chladný systém), ◀ ▶ ▲ ▼ a CH± ďalšia
//!   a predošlá stanica v otvorenom priečinku, 1–9 obľúbené, 0 a Predošlá stanica = tá, čo hrala pred touto,
//!   Ponuka alebo žltá = pridať k obľúbeným / odobrať, Späť a ⏹ zoznam, Domov Domov.
//! - **Pamäť:** posledná stanica a obľúbené na karte (`ORCHIDEA/NASTAVENIA/LYRA/radia-1`, `-2`), nikdy vo vnútornej
//!   pamäti; zapíše sa len zmena.
//! - **Týždenný zoznam (R6):** zoznam od zberača v domácej sieti ([`crate::radia_zberaca`], `/run/sklenik/radia`)
//!   má prednosť; prejde overením ([`zoznam_ak_je_dobry`]) a uloží sa na kartu (`LYRA/stanice-1|2`), aby platil aj
//!   po reštarte bez zberača. Bez neho posledný z karty, inak zabudovaný.
//!
//! **Súkromie:** do denníka len počty a časy – nie mená staníc ani skladieb (riadky `PRUD_SKLADBA` sa nezapisujú).

use std::sync::mpsc;
use std::time::{Duration, Instant};

use lyra_radia::{Pamat, Stanica, Zoznam};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::lyra::radia::{self as texty_radii, OBLUBENE, TEMY};
use orchidea_tv::lyra::{
    DruhPolozky, Hlasenie, Polozka, PopisSkladby, PrehravaHudbu, Prekreslenie, StavHudby, Ziadost,
};
use orchidea_tv::texty::Jazyk;
use orchidea_tv::udalosti::Kluc;

use super::stav::KartaLyry;
use super::{
    KoniecRelacie, KrokObrazu, Lyra, MENO, Obrazovka, PAUZA_BEZ_HLASENIA, Prehravac, StavObrazu, Tlacidlo,
    Vstup, ZHASNUTIE_HUDBY, chyba_prehravaca, citaj_vystup_prehravaca, je_domov, kluce_vstupu, ovladac,
    prijmi_do, prostredie_prehravaca, riadok_prehravaca_do_zaznamu, tlacidlo, zhasni_relaciu,
};
use crate::s3::MiestoS3;

/// Záložky LÝRY, ktoré hostiteľ ponúka: Rádiá, vlastné médiá a Hry (H436 – `hry.rs`).
pub(super) const ZALOZKY: [orchidea_tv::lyra::Zalozka; 6] = {
    use orchidea_tv::lyra::Zalozka as Z;
    [Z::Radia, Z::Hudba, Z::Videa, Z::Fotky, Z::Hry, Z::Priecinky]
};

/// Slot pamäte rádií v priečinku nastavení LÝRY.
const SLOT: &str = "radia";
/// Slot týždenného zoznamu staníc od zberača v priečinku nastavení LÝRY.
const SLOT_ZOZNAMU: &str = "stanice";
/// Najviac zamietnutých riadkov týždenného zoznamu (percent) – viac = zoznam sa nepoužije.
const NAJVIAC_ZAMIETNUTYCH_PERCENT: usize = 10;
/// Bit identifikátora skupiny (priečinka); stanica má identifikátor poradie v zozname + 1.
const BIT_SKUPINY: u32 = 1 << 30;
const ID_OBLUBENE: u32 = BIT_SKUPINY | 0x100;
const ID_TEMY: u32 = BIT_SKUPINY | 0x200;
/// H433: riadok prepínača ladenia 432 Hz na konci koreňa Rádií (OK ho prepne, nič nespúšťa)
pub(super) const ID_LADENIE: u32 = BIT_SKUPINY | 0x300;

/// Zoznam staníc a pamäť rádií relácie LÝRY.
pub(super) struct Radia {
    zoznam: Zoznam,
    pamat: Pamat,
    /// pamäť tak, ako je na karte (zapisuje sa len zmena)
    na_karte: Pamat,
    jazyk: Jazyk,
}

impl Radia {
    /// Zoznam (týždenný od zberača, z karty, alebo zabudovaný) a pamäť z karty (bez karty prázdna).
    pub(super) fn otvor(karta: Option<&KartaLyry>, jazyk: Jazyk) -> Radia {
        let pamat = karta.and_then(|k| nacitaj(k).ok()).unwrap_or_default();
        let zo_zberaca =
            crate::radia_zberaca::prijaty_text(std::path::Path::new(crate::radia_zberaca::PRIJATE));
        let na_karte = karta.and_then(nacitaj_zoznam);
        let (zoznam, odkial) = match vyber_zoznam(zo_zberaca.as_deref(), na_karte.as_deref()) {
            Some((z, Odkial::Zberac)) => {
                // novší od zberača na kartu (zapíše sa len iný text)
                if let (Some(k), Some(t)) = (karta, zo_zberaca.as_deref())
                    && na_karte.as_deref() != Some(t)
                    && let Err(e) = k
                        .otvor()
                        .and_then(|o| crate::s3::zapis_slot(o.priecinok(), SLOT_ZOZNAMU, t.as_bytes()))
                {
                    println!("TV {MENO}: rádiá – týždenný zoznam sa na kartu nezapísal: {e}");
                }
                (z, "týždenný od zberača")
            }
            Some((z, Odkial::Karta)) => (z, "týždenný z karty"),
            None => (Zoznam::zabudovany(), "zabudovaný"),
        };
        println!(
            "TV {MENO}: rádiá – zoznam {odkial}, staníc {}, zamietnutých riadkov {}",
            zoznam.stanice().len(),
            zoznam.zamietnute().len()
        );
        Radia::nove(zoznam, pamat, jazyk)
    }

    fn nove(zoznam: Zoznam, pamat: Pamat, jazyk: Jazyk) -> Radia {
        Radia { zoznam, na_karte: pamat.clone(), pamat, jazyk }
    }

    fn id_stanice(&self, s: &Stanica) -> u32 {
        self.zoznam.stanice().iter().position(|x| x.id == s.id).map_or(0, |i| i as u32 + 1)
    }

    fn stanica(&self, id: u32) -> Option<&Stanica> {
        if id & BIT_SKUPINY != 0 || id == 0 {
            return None;
        }
        self.zoznam.stanice().get(id as usize - 1)
    }

    fn skupina(id: u32) -> Option<lyra_radia::Skupina> {
        let i = id.checked_sub(BIT_SKUPINY)? as usize;
        lyra_radia::Skupina::VSETKY.get(i).copied()
    }

    fn id_skupiny(s: lyra_radia::Skupina) -> u32 {
        BIT_SKUPINY | lyra_radia::Skupina::VSETKY.iter().position(|x| *x == s).unwrap_or(0) as u32
    }

    /// Stanice priečinka (`None` = koreň alebo priečinok bez staníc).
    fn stanice_priecinka(&self, priecinok: Option<u32>) -> Vec<&Stanica> {
        match priecinok {
            Some(ID_OBLUBENE) => self.zoznam.oblubene(&self.pamat),
            Some(p) => Radia::skupina(p).map(|s| self.zoznam.v_skupine(s)).unwrap_or_default(),
            None => Vec::new(),
        }
    }

    fn priecinok(&self, id: u32, kod: &str, pocet: usize) -> Polozka {
        Polozka {
            id,
            druh: DruhPolozky::Priecinok,
            nazov: texty_radii::nazov_skupiny(self.jazyk, kod),
            pocet: Some(pocet as u32),
            velkost: None,
            datum: None,
            priebeh: None,
            popis: None,
        }
    }

    fn polozka_stanice(&self, s: &Stanica, naposledy: bool) -> Polozka {
        Polozka {
            id: self.id_stanice(s),
            druh: DruhPolozky::Stanica,
            nazov: s.meno.clone(),
            pocet: None,
            velkost: None,
            datum: None,
            priebeh: None,
            popis: Some(texty_radii::popis_stanice(
                self.jazyk,
                &s.popis(),
                s.hodnotenie(),
                naposledy,
                self.pamat.je_oblubena(&s.id),
            )),
        }
    }

    /// H433: hrá LÝRA preladená na 432 Hz (hudba aj rádiá)?
    pub(super) fn ladenie_432(&self) -> bool {
        self.pamat.ladenie_432()
    }

    /// H433: prepne ladenie 432 Hz; vráti nový stav (uloží sa s pamäťou rádií pri odchode z LÝRY).
    pub(super) fn prepni_ladenie(&mut self) -> bool {
        let z = !self.pamat.ladenie_432();
        self.pamat.nastav_ladenie_432(z);
        z
    }

    /// Jazyk obrazovky (H436: aj pre obsah záložky Hry).
    pub(super) fn jazyk(&self) -> Jazyk {
        self.jazyk
    }

    /// Obsah záložky Rádiá pre žiadosť obrazovky a položka, na ktorú sa zamerať (naposledy počúvaná stanica).
    pub(super) fn obsah(&self, z: &Ziadost) -> (Vec<Polozka>, Option<u32>) {
        let posledna = self.pamat.posledna().and_then(|id| self.zoznam.najdi(id));
        let mut v = Vec::new();
        match z.priecinok {
            None => {
                if let Some(s) = posledna {
                    v.push(self.polozka_stanice(s, true));
                }
                let oblubene = self.zoznam.oblubene(&self.pamat).len();
                if oblubene > 0 {
                    v.push(self.priecinok(ID_OBLUBENE, OBLUBENE, oblubene));
                }
                for s in [lyra_radia::Skupina::Sk, lyra_radia::Skupina::Cz] {
                    let n = self.zoznam.v_skupine(s).len();
                    if n > 0 {
                        v.push(self.priecinok(Radia::id_skupiny(s), s.kod(), n));
                    }
                }
                let temy = self.zoznam.neprazdne_temy().len();
                if temy > 0 {
                    v.push(self.priecinok(ID_TEMY, TEMY, temy));
                }
                v.push(Polozka {
                    id: ID_LADENIE,
                    druh: DruhPolozky::Nastavenie,
                    nazov: texty_radii::nazov_ladenia(self.jazyk, self.pamat.ladenie_432()),
                    pocet: None,
                    velkost: None,
                    datum: None,
                    priebeh: None,
                    popis: Some(texty_radii::popis_ladenia(self.jazyk)),
                });
            }
            Some(ID_TEMY) => {
                for t in self.zoznam.neprazdne_temy() {
                    v.push(self.priecinok(Radia::id_skupiny(t), t.kod(), self.zoznam.v_skupine(t).len()));
                }
            }
            p => v.extend(self.stanice_priecinka(p).into_iter().map(|s| self.polozka_stanice(s, false))),
        }
        let zamerat = posledna.map(|s| self.id_stanice(s)).filter(|id| v.iter().any(|p| p.id == *id));
        (v, zamerat)
    }

    /// Zoznam na prepínanie CH± (identifikátory staníc) a prvá stanica pre položku `id` zo žiadosti: stanice
    /// otvoreného priečinka; z koreňa (naposledy počúvaná) obľúbené, ak je medzi nimi, inak jej prvá skupina;
    /// tlačidlo Prehrať na skupine = jej prvá stanica. Prázdny zoznam = nič na hranie.
    fn zoznam_prehravania(&self, z: &Ziadost, id: u32) -> (Vec<u32>, u32) {
        if id & BIT_SKUPINY != 0 {
            let v: Vec<u32> = self.stanice_priecinka(Some(id)).iter().map(|x| self.id_stanice(x)).collect();
            let prva = v.first().copied().unwrap_or(0);
            return (v, prva);
        }
        let Some(s) = self.stanica(id) else { return (Vec::new(), 0) };
        let stanice = match z.priecinok {
            Some(p) => self.stanice_priecinka(Some(p)),
            None if self.pamat.je_oblubena(&s.id) => self.zoznam.oblubene(&self.pamat),
            None => s.skupiny.first().map(|g| self.zoznam.v_skupine(*g)).unwrap_or_default(),
        };
        let v: Vec<u32> = stanice.iter().map(|x| self.id_stanice(x)).collect();
        (if v.contains(&id) { v } else { vec![id] }, id)
    }

    /// Popis stanice pre obrazovku prehrávania: meno, druhý riadok (skladba alebo formát) a poradie v zozname.
    fn popis_prehravania(&self, id: u32, zoznam: &[u32], skladba: Option<&str>) -> PopisSkladby {
        let Some(s) = self.stanica(id) else { return PopisSkladby::default() };
        let album = match skladba {
            Some(t) => t.to_string(),
            None => texty_radii::popis_stanice(
                self.jazyk,
                &s.popis(),
                s.hodnotenie(),
                false,
                self.pamat.je_oblubena(&s.id),
            ),
        };
        let poradie = zoznam.iter().position(|x| *x == id);
        PopisSkladby {
            nazov: s.meno.clone(),
            album,
            poradie: poradie.map_or(0, |i| i + 1),
            pocet: if poradie.is_some() { zoznam.len() } else { 0 },
        }
    }

    /// Zapíše pamäť na kartu, ak sa zmenila.
    pub(super) fn uloz(&mut self, karta: Option<&KartaLyry>) {
        if self.pamat == self.na_karte {
            return;
        }
        let Some(k) = karta else { return };
        match k
            .otvor()
            .and_then(|o| crate::s3::zapis_slot(o.priecinok(), SLOT, self.pamat.zapis().as_bytes()))
        {
            Ok(_) => self.na_karte = self.pamat.clone(),
            Err(e) => println!("TV {MENO}: pamäť rádií sa nezapísala: {e}"),
        }
    }
}

/// Odkiaľ je týždenný zoznam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Odkial {
    Zberac,
    Karta,
}

/// Zoznam staníc z textu, ak je dobrý: aspoň [`lyra_radia::zostavenie::NAJMENEJ_STANIC`] staníc a najviac
/// [`NAJVIAC_ZAMIETNUTYCH_PERCENT`] % zamietnutých riadkov (poškodený či cudzí súbor neprepíše zabudovaný zoznam).
fn zoznam_ak_je_dobry(text: &str) -> Option<Zoznam> {
    let z = Zoznam::citaj(text);
    let (prijate, zamietnute) = (z.stanice().len(), z.zamietnute().len());
    (prijate >= lyra_radia::zostavenie::NAJMENEJ_STANIC
        && zamietnute * 100 <= (prijate + zamietnute) * NAJVIAC_ZAMIETNUTYCH_PERCENT)
        .then_some(z)
}

/// Prednosť: zoznam od zberača, potom z karty (každý len ak je dobrý); nič = zabudovaný.
fn vyber_zoznam(zo_zberaca: Option<&str>, na_karte: Option<&str>) -> Option<(Zoznam, Odkial)> {
    zo_zberaca
        .and_then(zoznam_ak_je_dobry)
        .map(|z| (z, Odkial::Zberac))
        .or_else(|| na_karte.and_then(zoznam_ak_je_dobry).map(|z| (z, Odkial::Karta)))
}

fn nacitaj_zoznam(k: &KartaLyry) -> Option<String> {
    let o = k.otvor().ok()?;
    let b = crate::s3::citaj_slot(o.priecinok(), SLOT_ZOZNAMU).ok()??;
    (b.len() <= sklenik_korene::radia::NAJVIAC).then(|| String::from_utf8(b).ok()).flatten()
}

fn nacitaj(k: &KartaLyry) -> std::io::Result<Pamat> {
    let o = k.otvor()?;
    let obsah = crate::s3::citaj_slot(o.priecinok(), SLOT)?;
    Ok(obsah.map(|b| Pamat::citaj(&String::from_utf8_lossy(&b))).unwrap_or_default())
}

/// Úloha prehrávača živého prúdu pre stanicu.
/// **Oprava 26. 12. (žiadosť A, skúška na 02):** jeden riadok do čiernej skrinky za každú stanicu – **bez adresy**:
/// `RADIO_STANICA id=<id> kodek=<kodek|-> stav_http=<kód|-> nazov_icy=ano|nie hrala=ano|nie prvy_zvuk_ms=<ms|->
/// dovod=<-|format|http|siet|prazdny_prud|cas_otvorenia|obraz|koniec_prudu|ine>`. Kód HTTP pri chybe z textu
/// chyby prehrávača (`sieť: server odpovedal 404`), pri hraní 2xx; `nazov_icy=ano` = prišiel názov skladby (ICY).
#[derive(Debug)]
struct ZaznamStanice {
    id: String,
    od: Instant,
    prvy_zvuk_ms: Option<u128>,
    kodek: Option<String>,
    nazov_icy: bool,
    stav_http: Option<u16>,
    dovod: Option<&'static str>,
}

impl ZaznamStanice {
    fn novy(id: &str) -> ZaznamStanice {
        ZaznamStanice {
            id: id
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                .take(48)
                .collect(),
            od: Instant::now(),
            prvy_zvuk_ms: None,
            kodek: None,
            nazov_icy: false,
            stav_http: None,
            dovod: None,
        }
    }

    /// Riadok prehrávača stanice (`FILM verzia=…`, `FILM_CHYBA …`).
    fn riadok_prehravaca(&mut self, r: &str) {
        if r.starts_with("FILM verzia=") {
            self.prvy_zvuk_ms.get_or_insert(self.od.elapsed().as_millis());
            let pole = |k: &str| r.split_whitespace().find_map(|w| w.strip_prefix(k)).filter(|v| *v != "-");
            self.kodek =
                pole("zvuk_kodek=").or_else(|| pole("kontajner=")).map(|v| v.chars().take(16).collect());
        } else if let Some(t) = r.strip_prefix("FILM_CHYBA") {
            let (dovod, http) = dovod_chyby(t);
            self.dovod.get_or_insert(dovod);
            if http.is_some() {
                self.stav_http = http;
            }
        }
    }

    fn riadok(&self, hrala: bool) -> String {
        let pomlcka = |v: Option<String>| v.unwrap_or_else(|| "-".into());
        let http = self.stav_http.map(|k| k.to_string()).or_else(|| hrala.then(|| "2xx".to_string()));
        let dovod = self.dovod.unwrap_or(if hrala { "-" } else { "koniec_prudu" });
        format!(
            "RADIO_STANICA id={} kodek={} stav_http={} nazov_icy={} hrala={} prvy_zvuk_ms={} dovod={}",
            odtlacok_id(&self.id),
            pomlcka(self.kodek.clone()),
            pomlcka(http),
            if self.nazov_icy { "ano" } else { "nie" },
            if hrala { "ano" } else { "nie" },
            pomlcka(self.prvy_zvuk_ms.map(|m| m.to_string())),
            dovod,
        )
    }
}

/// Pravidlo vlastníka (27. 12.): čierna skrinka nikdy nenesie meno stanice – identifikátor katalógu ho obsahuje,
/// preto sa zapíše len 32-bitový odtlačok FNV-1a (rovnaká stanica = rovnaké číslo, meno sa z neho nezistí).
fn odtlacok_id(id: &str) -> String {
    if id.is_empty() {
        return "-".into();
    }
    let h = id.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    format!("{h:08x}")
}

/// Príčina z textu chyby prehrávača stanice (bez adresy) a kód HTTP, ak ho chyba nesie.
fn dovod_chyby(t: &str) -> (&'static str, Option<u16>) {
    let kod = t
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|k| k.parse::<u16>().ok())
        .find(|k| (100..600).contains(k));
    if t.contains("neznámy formát") || t.contains("nie je podporovaný") {
        ("format", None)
    } else if t.contains("server odpovedal") || t.contains("adresu odmietol") {
        ("http", kod)
    } else if t.contains("otvorenie trvá dlhšie") {
        ("cas_otvorenia", None)
    } else if t.contains("neposlal nič") {
        ("prazdny_prud", None)
    } else if t.contains("sieť") {
        ("siet", None)
    } else {
        ("ine", None)
    }
}

fn uloha_stanice(s: &Stanica) -> lyra_prud::UlohaPrudu {
    let mut u = lyra_prud::UlohaPrudu::nova(&s.adresa, Vec::new());
    u.hls = s.hls();
    u.nazov = Some(s.meno.clone());
    u
}

impl Prehravac {
    /// Prehrávač živého prúdu `klic --prehraj --prud` bez obrazovky (obrazovku drží relácia – ako rádio IPTV).
    fn spusti_prud(
        uloha: &lyra_prud::UlohaPrudu,
        odosli: &mpsc::Sender<Vstup>,
        ladenie_432: bool,
    ) -> Option<Prehravac> {
        use std::process::{Command, Stdio};
        let mut dieta = Command::new("/proc/self/exe")
            .args(["--prehraj", "--prud"])
            .envs(prostredie_prehravaca())
            .envs(super::prostredie_upravy(ladenie_432))
            .env(crate::prehravac_prud::PREMENNA_OBRAZOVKY, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let zabi = |mut d: std::process::Child| {
            let _ = d.kill();
            let _ = d.wait();
        };
        let (Some(mut vstup), Some(vystup)) = (dieta.stdin.take(), dieta.stdout.take()) else {
            zabi(dieta);
            return None;
        };
        if uloha.zapis(&mut vstup).is_err() {
            zabi(dieta);
            return None;
        }
        let Ok(opusteny) = citaj_vystup_prehravaca(vystup, odosli.clone(), "lyra-radio") else {
            zabi(dieta);
            return None;
        };
        Some(Prehravac { dieta, vstup, opusteny, poistka: super::PoistkaPrehravaca::default() })
    }

    /// Ďalšia stanica tomu istému prehrávaču (prepnutie bez reštartu); `false` = vstup prehrávača je zavretý.
    fn prepni(&mut self, uloha: &lyra_prud::UlohaPrudu) -> bool {
        uloha.zapis(&mut self.vstup).is_ok()
    }
}

/// Čo urobiť, keď prehrávač po Stop skončí.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PoStope {
    /// pauza – nič, čaká sa na OK
    Pauza,
    Zavriet,
    Domov,
    KoniecVstupu,
}

/// Čo chce človek počas rádia.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PrikazRadia {
    PrehrajPauza,
    /// o toľko staníc v zozname ďalej (záporné = späť)
    Posun(i32),
    Oblubena(u8),
    Predosla,
    PrepniOblubenu,
    Zastav,
}

/// Kláves počas rádia → príkaz. `len_media` = obraz bol zhasnutý (kláves ho rozsvietil) – vykonajú sa len tlačidlá
/// prehrávania a prepínania staníc.
fn prikaz_radia(t: Option<Tlacidlo>, kluc: Option<Kluc>, len_media: bool) -> Option<PrikazRadia> {
    let z_tlacidla = match t {
        Some(Tlacidlo::Stop) => Some(PrikazRadia::Zastav),
        Some(Tlacidlo::PrehrajPauza | Tlacidlo::Prehraj | Tlacidlo::Pauza) => Some(PrikazRadia::PrehrajPauza),
        Some(Tlacidlo::Dalsi | Tlacidlo::StranaHore) => Some(PrikazRadia::Posun(1)),
        Some(Tlacidlo::Predosly | Tlacidlo::StranaDole) => Some(PrikazRadia::Posun(-1)),
        Some(Tlacidlo::Cislo(0) | Tlacidlo::PredoslaStanica) => Some(PrikazRadia::Predosla),
        Some(Tlacidlo::Cislo(c @ 1..=9)) => Some(PrikazRadia::Oblubena(c)),
        Some(Tlacidlo::Farba(ovladac::Farba::Zlta)) if !len_media => Some(PrikazRadia::PrepniOblubenu),
        _ => None,
    };
    if z_tlacidla.is_some() || len_media {
        return z_tlacidla;
    }
    Some(match kluc? {
        Kluc::Ok => PrikazRadia::PrehrajPauza,
        Kluc::Vpravo | Kluc::Dole => PrikazRadia::Posun(1),
        Kluc::Vlavo | Kluc::Hore => PrikazRadia::Posun(-1),
        Kluc::Ponuka => PrikazRadia::PrepniOblubenu,
        Kluc::Spat => PrikazRadia::Zastav,
        _ => return None,
    })
}

/// Susedná stanica v zozname prehrávania (za poslednou prvá; stanica mimo zoznamu = prvá).
fn susedna(zoznam: &[u32], id: u32, krok: i32) -> u32 {
    match zoznam.iter().position(|x| *x == id) {
        Some(i) => zoznam[(i as i64 + i64::from(krok)).rem_euclid(zoznam.len() as i64) as usize],
        None => zoznam.first().copied().unwrap_or(id),
    }
}

impl Lyra {
    /// **Rádio:** stanica `id` zo žiadosti `ziadost` záložky Rádiá. Vráti dôvod konca relácie, ak sa má LÝRA
    /// zavrieť celá; zameranie v zozname ostane na poslednej stanici.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn radio(
        &mut self,
        o: &mut Obrazovka,
        vstup: &mpsc::Receiver<Vstup>,
        odosli: &mpsc::Sender<Vstup>,
        v: &Vzhlad,
        ine: &mut Vec<Vstup>,
        ziadost: Ziadost,
        id: u32,
    ) -> Option<KoniecRelacie> {
        let (zoznam, mut aktualna) = self.radia.zoznam_prehravania(&ziadost, id);
        if zoznam.is_empty() {
            return None;
        }
        let mut predosla: Option<u32> = None;
        let mut skladba: Option<String> = None;
        let mut h = PrehravaHudbu::radio(self.st, self.radia.popis_prehravania(aktualna, &zoznam, None));
        let mut p: Option<Prehravac> = None;
        let mut po_stope: Option<PoStope> = None;
        // prehrávač dostal Stop a končí (novú stanicu dostane až nový prehrávač)
        let mut konci = false;
        // treba spustiť (alebo prepnúť na) stanicu `aktualna`
        let mut spustit = true;
        let (mut hrala, mut chyba) = (false, false);
        let mut hlasenie: Option<Hlasenie> = None;
        let mut koniec: Option<KoniecRelacie> = None;
        let mut tma_o = Some(Instant::now() + ZHASNUTIE_HUDBY);
        let mut zhasla_relacia = false;
        let mut pauza_od: Option<Instant> = None;
        let (mut stanic, zaciatok) = (0u32, Instant::now());
        let mut zaznam: Option<ZaznamStanice> = None;
        self.praca.zrus_nahlady();
        self.novy_pohlad = true;
        o.prenes(&h.kresli(v, o.mierka));
        // rádio = činnosť pre správcu systému (televízor nezaspí)
        println!("PREHRAVANIE 1");
        let mut hlasi = true;
        'radio: loop {
            if spustit && !konci {
                spustit = false;
                if let Some((sid, uloha)) =
                    self.radia.stanica(aktualna).map(|s| (s.id.clone(), uloha_stanice(s)))
                {
                    self.radia.pamat.nastav_poslednu(&sid);
                    if let Some(z) = zaznam.take() {
                        println!("{}", z.riadok(hrala));
                    }
                    zaznam = Some(ZaznamStanice::novy(&sid));
                    (hrala, chyba, skladba) = (false, false, None);
                    stanic += 1;
                    if !hlasi {
                        println!("PREHRAVANIE 1");
                        hlasi = true;
                    }
                    if h.nastav_skladbu(self.radia.popis_prehravania(aktualna, &zoznam, None))
                        && o.obraz() == StavObrazu::Zapnuty
                    {
                        o.prenes(&h.kresli(v, o.mierka));
                    }
                    match p.as_mut() {
                        Some(x) => {
                            if !x.prepni(&uloha) {
                                // vstup prehrávača je zavretý – stanica sa spustí v novom po jeho konci
                                x.zastav();
                                (konci, spustit) = (true, true);
                            }
                        }
                        None => {
                            p = Prehravac::spusti_prud(&uloha, odosli, self.radia.ladenie_432());
                            if p.is_none() {
                                hlasenie = Some(Hlasenie::StanicaNehra);
                                break 'radio;
                            }
                        }
                    }
                }
            }
            // ---- čakanie na vstup
            let teraz = Instant::now();
            let mut cakaj = Duration::from_secs(3600);
            if let Some(t) = p.as_ref().and_then(|p| p.poistka.termin()) {
                cakaj = cakaj.min(t.saturating_duration_since(teraz));
            }
            if let Some(t) = tma_o.filter(|_| o.obraz() == StavObrazu::Zapnuty) {
                cakaj = cakaj.min(t.saturating_duration_since(teraz));
            }
            if let Some(t) = pauza_od.filter(|_| hlasi) {
                cakaj = cakaj.min((t + PAUZA_BEZ_HLASENIA).saturating_duration_since(teraz));
            }
            let prijate = prijmi_do(vstup, cakaj.max(Duration::from_millis(5)));
            let mut len_media = false;
            match o.krok_obrazu(&prijate) {
                KrokObrazu::Spracuj => {}
                KrokObrazu::Nic => continue,
                KrokObrazu::Prebud => {
                    o.prenes(&h.kresli(v, o.mierka));
                    o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                    zhasla_relacia = false;
                    tma_o = Some(Instant::now() + ZHASNUTIE_HUDBY);
                    len_media = true;
                }
                KrokObrazu::Setric => {
                    zhasni_relaciu(o, StavObrazu::Cierny, "LÝRA – rádio");
                    continue;
                }
                KrokObrazu::Zhasni(z) => {
                    zhasni_relaciu(o, z, "LÝRA – rádio");
                    continue;
                }
            }
            let prikaz = match prijate {
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let teraz = Instant::now();
                    if p.as_ref().and_then(|p| p.poistka.termin()).is_some_and(|t| teraz >= t)
                        && p.as_mut().is_some_and(Prehravac::krok_poistky)
                        && let Some(x) = p.take()
                    {
                        x.pozbieraj(true);
                        konci = false;
                        match po_stope.take() {
                            Some(PoStope::Pauza) | None => {}
                            Some(PoStope::Zavriet) => break 'radio,
                            Some(PoStope::Domov) => {
                                koniec = Some(KoniecRelacie::Domov);
                                break 'radio;
                            }
                            Some(PoStope::KoniecVstupu) => {
                                koniec = Some(KoniecRelacie::KoniecVstupu);
                                break 'radio;
                            }
                        }
                    }
                    if tma_o.is_some_and(|t| teraz >= t) && o.obraz() == StavObrazu::Zapnuty {
                        tma_o = None;
                        zhasla_relacia = o.stav(StavObrazu::Cierny);
                    }
                    if hlasi && pauza_od.is_some_and(|t| teraz >= t + PAUZA_BEZ_HLASENIA) {
                        println!("PREHRAVANIE 0");
                        hlasi = false;
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => {
                    koniec = Some(KoniecRelacie::KoniecVstupu);
                    match p.as_mut() {
                        Some(x) => {
                            po_stope = Some(PoStope::KoniecVstupu);
                            x.zastav();
                            konci = true;
                            continue;
                        }
                        None => break 'radio,
                    }
                }
                Ok(Vstup::Obraz(_) | Vstup::Setric) => continue,
                Ok(Vstup::Prehravac(r)) => {
                    if let Some(z) = zaznam.as_mut() {
                        z.riadok_prehravaca(&r);
                        z.nazov_icy |= r.starts_with("PRUD_SKLADBA");
                        if r.trim() == crate::prehravac_prud::RIADOK_ZIADOST_OBRAZOVKY {
                            z.dovod.get_or_insert("obraz");
                        }
                    }
                    if let Some(t) = lyra_radia::nazov_skladby(&r) {
                        if skladba.as_deref() != Some(t.as_str()) {
                            if h.nastav_album(&t) && o.obraz() == StavObrazu::Zapnuty {
                                o.prenes(&h.kresli(v, o.mierka));
                            }
                            skladba = Some(t);
                        }
                        continue;
                    }
                    if riadok_prehravaca_do_zaznamu(&r) {
                        println!("TV {r}");
                    }
                    if chyba_prehravaca(&r) {
                        chyba = true;
                        if let Some(x) = p.as_mut() {
                            x.zastav();
                            konci = true;
                        }
                    } else if r.starts_with("FILM verzia=") {
                        hrala = true;
                        if h.nastav_stav(StavHudby::Hra) && o.obraz() == StavObrazu::Zapnuty {
                            o.prenes(&h.kresli(v, o.mierka));
                        }
                    } else if r.trim() == crate::prehravac_prud::RIADOK_ZIADOST_OBRAZOVKY {
                        // prúd má aj obraz – v rádiu sa obrazovka prehrávaču nedáva
                        chyba = true;
                        if let Some(x) = p.as_mut() {
                            x.riadok(crate::prehravac_prud::RIADOK_OBRAZOVKA_NIE);
                            x.zastav();
                            konci = true;
                        }
                    }
                    continue;
                }
                Ok(Vstup::PrehravacKoniec) => {
                    if let Some(x) = p.take() {
                        x.pozbieraj(false);
                    }
                    konci = false;
                    match po_stope.take() {
                        Some(PoStope::Pauza) => {}
                        Some(PoStope::Zavriet) => break 'radio,
                        Some(PoStope::Domov) => {
                            koniec = Some(KoniecRelacie::Domov);
                            break 'radio;
                        }
                        Some(PoStope::KoniecVstupu) => {
                            koniec = Some(KoniecRelacie::KoniecVstupu);
                            break 'radio;
                        }
                        // prehrávač skončil sám: stanica nevysiela (živý prúd inak neskončí – H75)
                        None if spustit => {}
                        None => {
                            if let Some(z) = zaznam.take() {
                                println!("{}", z.riadok(hrala));
                            }
                            println!(
                                "TV {MENO}: rádio – stanica skončila ({})",
                                if hrala {
                                    "po hraní"
                                } else if chyba {
                                    "chyba"
                                } else {
                                    "bez hrania"
                                }
                            );
                            hlasenie = Some(Hlasenie::StanicaNehra);
                            break 'radio;
                        }
                    }
                    continue;
                }
                Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..))) => {
                    if !len_media {
                        tma_o = Some(Instant::now() + ZHASNUTIE_HUDBY);
                    }
                    if je_domov(&x) {
                        Some(PoStope::Domov)
                    } else {
                        let kluc = kluce_vstupu(&x, false, None).first().copied();
                        match prikaz_radia(tlacidlo(&x), kluc, len_media) {
                            Some(PrikazRadia::Zastav) => Some(PoStope::Zavriet),
                            Some(PrikazRadia::PrehrajPauza) => {
                                match p.as_mut() {
                                    // hrá alebo sa otvára: pauza = zastaviť prúd (žiadna sieť ani dekódovanie)
                                    Some(x) if !konci => {
                                        po_stope = Some(PoStope::Pauza);
                                        x.zastav();
                                        konci = true;
                                        h.nastav_stav(StavHudby::Pauza);
                                        pauza_od = Some(Instant::now());
                                    }
                                    // končí po pauze: OK = hrať znova hneď po jeho konci
                                    Some(_) if po_stope == Some(PoStope::Pauza) => {
                                        (po_stope, spustit, pauza_od) = (None, true, None);
                                    }
                                    Some(_) => {}
                                    None => {
                                        spustit = true;
                                        pauza_od = None;
                                    }
                                }
                                if o.obraz() == StavObrazu::Zapnuty {
                                    o.prenes(&h.kresli(v, o.mierka));
                                }
                                None
                            }
                            Some(
                                c
                                @ (PrikazRadia::Posun(_) | PrikazRadia::Oblubena(_) | PrikazRadia::Predosla),
                            ) => {
                                let nova = match c {
                                    PrikazRadia::Posun(d) => Some(susedna(&zoznam, aktualna, d)),
                                    PrikazRadia::Oblubena(n) => self
                                        .radia
                                        .pamat
                                        .na_cislici(n)
                                        .and_then(|sid| self.radia.zoznam.najdi(sid))
                                        .map(|s| self.radia.id_stanice(s)),
                                    _ => predosla,
                                };
                                if let Some(n) = nova.filter(|n| *n != aktualna) {
                                    predosla = Some(aktualna);
                                    aktualna = n;
                                    spustit = true;
                                    pauza_od = None;
                                    // po pauze (prehrávač končí) sa stanica spustí po jeho konci
                                    if po_stope == Some(PoStope::Pauza) {
                                        po_stope = None;
                                    }
                                }
                                None
                            }
                            Some(PrikazRadia::PrepniOblubenu) => {
                                if let Some(sid) = self.radia.stanica(aktualna).map(|s| s.id.clone()) {
                                    self.radia.pamat.prepni_oblubenu(&sid);
                                    let popis = self.radia.popis_prehravania(aktualna, &zoznam, None);
                                    if h.nastav_album(&popis.album) && o.obraz() == StavObrazu::Zapnuty {
                                        o.prenes(&h.kresli(v, o.mierka));
                                    }
                                }
                                None
                            }
                            None => None,
                        }
                    }
                }
                Ok(x) => {
                    ine.push(x);
                    continue;
                }
            };
            let Some(prikaz) = prikaz else { continue };
            match p.as_mut() {
                Some(x) => {
                    po_stope = Some(prikaz);
                    x.zastav();
                    konci = true;
                }
                None => match prikaz {
                    PoStope::Pauza => {}
                    PoStope::Zavriet => break 'radio,
                    PoStope::Domov => {
                        koniec = Some(KoniecRelacie::Domov);
                        break 'radio;
                    }
                    PoStope::KoniecVstupu => {
                        koniec = Some(KoniecRelacie::KoniecVstupu);
                        break 'radio;
                    }
                },
            }
        }
        // prehrávač, ktorý ešte beží (koniec po hlásení), zastaviť a pozbierať
        if let Some(mut x) = p.take() {
            x.zastav();
            let opusteny = loop {
                match prijmi_do(vstup, Duration::from_millis(200)) {
                    Ok(Vstup::PrehravacKoniec) | Err(mpsc::RecvTimeoutError::Disconnected) => break false,
                    Ok(Vstup::Prehravac(_)) => {}
                    Ok(Vstup::Koniec) => koniec = Some(KoniecRelacie::KoniecVstupu),
                    Ok(y) => ine.push(y),
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if x.krok_poistky() {
                            break true;
                        }
                    }
                }
            };
            x.pozbieraj(opusteny);
        }
        if let Some(z) = zaznam.take() {
            println!("{}", z.riadok(hrala));
        }
        if hlasi {
            println!("PREHRAVANIE 0");
        }
        println!("TV {MENO}: rádio – staníc {stanic} za {} s", zaciatok.elapsed().as_secs());
        self.radia.uloz(self.karta.as_ref());
        if let Some(h) = hlasenie {
            self.hlas(h);
        }
        // zameranie na poslednú stanicu (je v priečinku, z ktorého sa hralo, alebo v koreni ako naposledy počúvaná)
        self.s.zameraj(aktualna);
        self.s.obnov_obsah();
        if zhasla_relacia && koniec.is_none() {
            self.zluc(Prekreslenie::Vsetko);
            self.prenes(o, v);
            o.zapni(false);
        }
        koniec
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_tv::lyra::{Zalozka, Zoradenie};

    const VZOR: &str = "\
s-a|Rádio A|SK|sk,spravy|verejnopravne|mp3|256|0|https://example.sk/a.mp3
s-b|Rádio B|SK|sk||mp3|128|0|https://example.sk/b.mp3
c-a|ČRo A|CZ|cz,vazna|verejnopravne|aac|192|0|https://example.cz/a.aac
t-j|Jazz T|FR|jazz||aac|192|0|https://example.fr/j.aac
";

    fn ziadost(priecinok: Option<u32>) -> Ziadost {
        Ziadost { zalozka: Zalozka::Radia, miesto: 0, priecinok, zoradenie: Zoradenie::Nazov }
    }

    fn radia(pamat: &str) -> Radia {
        Radia::nove(Zoznam::citaj(VZOR), Pamat::citaj(pamat), Jazyk::Sk)
    }

    fn mena(v: &[Polozka]) -> Vec<&str> {
        v.iter().map(|p| p.nazov.as_str()).collect()
    }

    #[test]
    fn h433_prepinac_ladenia_v_koreni_a_prostredie_prehravaca() {
        let mut r = radia("");
        let (v, _) = r.obsah(&ziadost(None));
        let p = v.last().expect("riadok ladenia");
        assert_eq!((p.id, p.druh), (ID_LADENIE, DruhPolozky::Nastavenie));
        assert_eq!(p.nazov, "Ladenie 432 Hz: vypnuté", "predvolene 440 Hz");
        assert_eq!(p.popis.as_deref(), Some("hudba aj rádiá · OK – zmeniť"));
        assert!(!r.ladenie_432());
        assert!(super::super::prostredie_upravy(false).is_empty(), "vypnuté – prehrávač bez úpravy");
        assert!(r.prepni_ladenie());
        assert_eq!(r.obsah(&ziadost(None)).0.last().unwrap().nazov, "Ladenie 432 Hz: zapnuté");
        assert_eq!(super::super::prostredie_upravy(true), [(lyra_ladenie::uprava::PREMENNA_UPRAVY, "432")]);
        assert!(lyra_ladenie::uprava::volby_z_textu(Some("432")).is_some_and(|v| v.preladit_432));
        // uloží sa s pamäťou rádií a po otvorení LÝRY platí ďalej
        assert!(r.pamat.zapis().contains("ladenie=432"));
        assert!(Pamat::citaj(&r.pamat.zapis()).ladenie_432());
        // riadok ladenia nie je stanica – nič sa nespustí
        assert!(r.zoznam_prehravania(&ziadost(None), ID_LADENIE).0.is_empty());
        assert!(!r.prepni_ladenie());
    }

    #[test]
    fn oprava_26_12_riadok_ciernej_skrinky() {
        let mut z = ZaznamStanice::novy("sk-lipka-1");
        z.riadok_prehravaca(
            "FILM_CHYBA prúd: poškodené dáta: živý prúd: neznámy formát (nie MPEG-TS, MPEG audio)",
        );
        let r = z.riadok(false);
        assert!(
            r.starts_with(&format!(
                "RADIO_STANICA id={} kodek=- stav_http=- nazov_icy=nie hrala=nie",
                odtlacok_id("sk-lipka-1")
            )) && !r.contains("lipka"),
            "{r}"
        );
        assert!(r.ends_with("dovod=format") && !r.contains("://"), "{r}");
        let mut z = ZaznamStanice::novy("cz-breza-7");
        z.riadok_prehravaca(
            "FILM verzia=1 subor=prud kontajner=adts tok=- video=- zvuk=AAC zvuk_kodek=aac kanaly=2",
        );
        z.nazov_icy = true;
        let r = z.riadok(true);
        assert!(r.contains("kodek=aac stav_http=2xx nazov_icy=ano hrala=ano prvy_zvuk_ms="), "{r}");
        assert!(r.ends_with("dovod=-"), "{r}");
        let mut z = ZaznamStanice::novy("x://zla adresa");
        z.riadok_prehravaca("FILM_CHYBA prúd: sieť: server odpovedal 404");
        assert!(
            z.riadok(false).contains(&format!("id={} kodek=- stav_http=404", odtlacok_id("xzlaadresa"))),
            "{}",
            z.riadok(false)
        );
        assert_eq!(dovod_chyby(" prúd: sieť: spojenie odmietnuté").0, "siet");
        assert_eq!(dovod_chyby(" prúd: otvorenie trvá dlhšie ako 30 s").0, "cas_otvorenia");
        assert_eq!(ZaznamStanice::novy("a").riadok(false).rsplit(' ').next(), Some("dovod=koniec_prudu"));
    }

    #[test]
    fn h430_koren_bez_pamati() {
        let r = radia("");
        let (v, zamerat) = r.obsah(&ziadost(None));
        // H433: na konci koreňa prepínač ladenia 432 Hz
        assert_eq!(mena(&v), ["Slovensko", "Česko", "Témy", "Ladenie 432 Hz: vypnuté"]);
        assert!(v[..3].iter().all(|p| p.druh == DruhPolozky::Priecinok));
        assert_eq!(v.iter().map(|p| p.pocet).collect::<Vec<_>>(), [Some(2), Some(1), Some(3), None]);
        assert_eq!(zamerat, None);
        let (temy, _) = r.obsah(&ziadost(Some(ID_TEMY)));
        assert_eq!(mena(&temy), ["Vážna hudba", "Jazz", "Správy a hovorené slovo"]);
    }

    #[test]
    fn h430_koren_s_poslednou_a_oblubenymi() {
        let r = radia("posledna=c-a\noblubena=t-j\noblubena=s-b\n");
        let (v, zamerat) = r.obsah(&ziadost(None));
        assert_eq!(mena(&v), ["ČRo A", "Obľúbené", "Slovensko", "Česko", "Témy", "Ladenie 432 Hz: vypnuté"]);
        assert_eq!(v[0].druh, DruhPolozky::Stanica);
        assert_eq!(v[0].popis.as_deref(), Some("naposledy · AAC 192 kb/s · kvalita 5 z 5"));
        assert_eq!(zamerat, Some(v[0].id));
        // dve stlačenia: LÝRA sa otvorí na Rádiách so zameraním na poslednej stanici, OK = hrá
        let (ob, _) = r.obsah(&ziadost(Some(ID_OBLUBENE)));
        assert_eq!(mena(&ob), ["Jazz T", "Rádio B"]);
        assert!(ob.iter().all(|p| p.popis.as_deref().unwrap().starts_with("obľúbená · ")));
    }

    #[test]
    fn h430_priecinok_a_zoznam_prehravania() {
        let r = radia("oblubena=t-j\n");
        let id_sk = Radia::id_skupiny(lyra_radia::Skupina::Sk);
        let sk = Some(id_sk);
        let (v, zamerat) = r.obsah(&ziadost(sk));
        assert_eq!(mena(&v), ["Rádio A", "Rádio B"]);
        assert_eq!(zamerat, None);
        let id_b = v[1].id;
        assert_eq!(r.zoznam_prehravania(&ziadost(sk), id_b), (vec![v[0].id, id_b], id_b));
        // z koreňa: obľúbená stanica listuje v obľúbených, iná vo svojej prvej skupine
        let id_j = r.id_stanice(r.zoznam.najdi("t-j").unwrap());
        assert_eq!(r.zoznam_prehravania(&ziadost(None), id_j), (vec![id_j], id_j));
        let id_ca = r.id_stanice(r.zoznam.najdi("c-a").unwrap());
        assert_eq!(r.zoznam_prehravania(&ziadost(None), id_ca), (vec![id_ca], id_ca));
        // tlačidlo Prehrať na skupine: jej prvá stanica; Témy stanice priamo nemajú
        assert_eq!(r.zoznam_prehravania(&ziadost(None), id_sk), (vec![v[0].id, id_b], v[0].id));
        assert!(r.zoznam_prehravania(&ziadost(None), ID_TEMY).0.is_empty());
        assert!(r.zoznam_prehravania(&ziadost(sk), 999).0.is_empty());
    }

    #[test]
    fn h430_popis_prehravania() {
        let r = radia("oblubena=s-a\n");
        let z = [1, 2];
        let p = r.popis_prehravania(1, &z, None);
        assert_eq!((p.nazov.as_str(), p.poradie, p.pocet), ("Rádio A", 1, 2));
        assert_eq!(p.album, "obľúbená · MP3 256 kb/s · kvalita 5 z 5");
        let p = r.popis_prehravania(2, &z, Some("Skladba – Spevák"));
        assert_eq!(p.album, "Skladba – Spevák");
        let p = r.popis_prehravania(3, &z, None);
        assert_eq!((p.poradie, p.pocet), (0, 0));
    }

    #[test]
    fn h430_prepinanie_a_klavesy() {
        assert_eq!(susedna(&[1, 2, 3], 3, 1), 1);
        assert_eq!(susedna(&[1, 2, 3], 1, -1), 3);
        assert_eq!(susedna(&[1, 2, 3], 9, 1), 1);
        let k = |t, kluc, len| prikaz_radia(t, kluc, len);
        assert_eq!(k(Some(Tlacidlo::StranaHore), None, false), Some(PrikazRadia::Posun(1)));
        assert_eq!(k(Some(Tlacidlo::StranaDole), None, true), Some(PrikazRadia::Posun(-1)));
        assert_eq!(k(Some(Tlacidlo::Cislo(3)), None, true), Some(PrikazRadia::Oblubena(3)));
        assert_eq!(k(Some(Tlacidlo::Cislo(0)), None, false), Some(PrikazRadia::Predosla));
        assert_eq!(k(Some(Tlacidlo::PredoslaStanica), None, false), Some(PrikazRadia::Predosla));
        assert_eq!(k(None, Some(Kluc::Ok), false), Some(PrikazRadia::PrehrajPauza));
        assert_eq!(k(None, Some(Kluc::Ok), true), None, "kláves pri zhasnutom obraze ho len rozsvieti");
        assert_eq!(k(None, Some(Kluc::Ponuka), false), Some(PrikazRadia::PrepniOblubenu));
        assert_eq!(
            k(Some(Tlacidlo::Farba(ovladac::Farba::Zlta)), None, false),
            Some(PrikazRadia::PrepniOblubenu)
        );
        assert_eq!(k(None, Some(Kluc::Spat), false), Some(PrikazRadia::Zastav));
        assert_eq!(k(Some(Tlacidlo::Stop), None, true), Some(PrikazRadia::Zastav));
    }

    #[test]
    fn h430_prednost_tyzdenneho_zoznamu() {
        let zabudovany = lyra_radia::ZABUDOVANY;
        // dobrý od zberača má prednosť pred kartou
        let mensi: String = zabudovany.lines().take(45).map(|r| format!("{r}\n")).collect();
        let (z, o) = vyber_zoznam(Some(zabudovany), Some(&mensi)).unwrap();
        assert_eq!((o, z.stanice().len()), (Odkial::Zberac, Zoznam::zabudovany().stanice().len()));
        // zlý od zberača (málo staníc) → karta
        let malo: String = zabudovany.lines().take(10).map(|r| format!("{r}\n")).collect();
        let (_, o) = vyber_zoznam(Some(&malo), Some(zabudovany)).unwrap();
        assert_eq!(o, Odkial::Karta);
        // priveľa zamietnutých riadkov → nič (zabudovaný)
        let zle: String = zabudovany
            .lines()
            .map(|r| if r.starts_with('#') { format!("{r}\n") } else { format!("{r}\nzly riadok\n") })
            .collect();
        assert!(zoznam_ak_je_dobry(&zle).is_none());
        assert!(vyber_zoznam(None, None).is_none());
        assert!(vyber_zoznam(Some(""), Some("x")).is_none());
    }

    #[test]
    fn h430_zabudovany_zoznam_v_relacii() {
        let r = Radia::nove(Zoznam::zabudovany(), Pamat::default(), Jazyk::Sk);
        let (v, _) = r.obsah(&ziadost(None));
        assert_eq!(mena(&v), ["Slovensko", "Česko", "Témy", "Ladenie 432 Hz: vypnuté"]);
        let u = uloha_stanice(r.stanica(1).unwrap());
        assert!(u.nazov.is_some() && !u.adresa.is_empty());
    }
}
