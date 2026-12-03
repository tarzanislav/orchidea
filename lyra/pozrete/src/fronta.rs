//! **Fronta na karte** – hlásenia prehrávania a pozretého, keď sieť nejde; odošlú sa neskôr v poradí.
//!
//! Čistá logika ([`Fronta`]) je oddelená od úložiska ([`UlozenieFronty`] – v pamäti [`PametFronty`], v súbore
//! [`SuborFronty`] s atomickým zápisom). Pravidlá, aby **starší zápis nič neprepísal**:
//!
//! - novší `start`/`pause` toho istého titulu nahradí čakajúci `start`/`pause` (platí posledné miesto),
//! - `stop` toho istého titulu nahradí čakajúce `start`/`pause`; `clear` tiež (čakajúce `stop` ostanú – boli to
//!   dopozerania),
//! - zrušenie pozretého odstráni čakajúce označenie pozretého toho istého titulu,
//! - `start` starší ako [`STARY_START_S`] sa pošle ako `pause` – služba nesmie ukázať „práve sa prehráva“
//!   pre prehrávanie, ktoré už dávno nebeží,
//! - fronta je obmedzená ([`NAJVIAC_VO_FRONTE`]); pri preplnení sa zahodí najstaršie priebežné hlásenie
//!   (`start`, `pause`, `clear`), až potom najstarší záznam vôbec.
//!
//! Do zberača meraní ide len súhrn číslami ([`TrvalaFronta::suhrn`]) – nikdy tituly ani token.

use std::collections::VecDeque;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use orchidea_media::json::Json;

use crate::chyba::Chyba;
use crate::klient::Klient;
use crate::typy::{Akcia, Ciel, postup_percent, rozober_json};

/// Predvolená veľkosť fronty.
pub const NAJVIAC_VO_FRONTE: usize = 500;
/// `start` starší ako toto (s) sa pri odoslaní z fronty pošle ako `pause`.
pub const STARY_START_S: u64 = 60;

/// Udalosť vo fronte.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostFronty {
    /// prehrávanie (scrobble) – postup v percentách
    Scrobble { ciel: Ciel, akcia: Akcia, postup: f64 },
    /// ručne pozreté (`POST /watched`)
    Pozrete(Ciel),
    /// zrušenie pozretého (`DELETE /watched`)
    ZrusPozrete(Ciel),
}

impl UdalostFronty {
    fn ciel(&self) -> &Ciel {
        match self {
            UdalostFronty::Scrobble { ciel, .. }
            | UdalostFronty::Pozrete(ciel)
            | UdalostFronty::ZrusPozrete(ciel) => ciel,
        }
    }

    /// Priebežné hlásenie (len miesto, nie dopozeranie) – smie ho nahradiť novšie a zahodiť preplnenie.
    fn priebezne(&self) -> bool {
        matches!(self, UdalostFronty::Scrobble { akcia: Akcia::Start | Akcia::Pauza | Akcia::Zrus, .. })
    }

    /// Opätovné poslanie po neistom výsledku nič nezdvojí (miesto, zrušenie) – `stop` a pozreté by mohli
    /// pridať druhé pozretie, tie sa po neistom odoslaní neposielajú znova.
    fn opakovatelna(&self) -> bool {
        self.priebezne() || matches!(self, UdalostFronty::ZrusPozrete(_))
    }
}

/// Záznam fronty: udalosť a kedy nastala (s od 1970, čas krabičky).
#[derive(Debug, Clone, PartialEq)]
pub struct ZaznamFronty {
    pub udalost: UdalostFronty,
    pub cas: u64,
}

impl ZaznamFronty {
    pub fn json(&self) -> Json {
        let (druh, ciel, navyse): (&str, &Ciel, Vec<(String, Json)>) = match &self.udalost {
            UdalostFronty::Scrobble { ciel, akcia, postup } => (
                "scrobble",
                ciel,
                vec![
                    ("akcia".into(), akcia.text().into()),
                    ("postup".into(), Json::Cislo(format!("{:.1}", postup_percent(*postup)))),
                ],
            ),
            UdalostFronty::Pozrete(c) => ("pozrete", c, Vec::new()),
            UdalostFronty::ZrusPozrete(c) => ("nepozrete", c, Vec::new()),
        };
        let mut o = vec![("druh".to_string(), Json::from(druh)), ("ciel".to_string(), ciel.json())];
        o.extend(navyse);
        o.push(("cas".into(), self.cas.into()));
        Json::Objekt(o)
    }

    /// Záznam zo zápisu ([`ZaznamFronty::json`]); poškodený → `None` (preskočí sa).
    pub fn z_json(j: &Json) -> Option<ZaznamFronty> {
        let ciel = Ciel::z_json(j.kluc("ciel")?)?;
        let udalost = match j.kluc("druh")?.text()?.as_str() {
            "scrobble" => UdalostFronty::Scrobble {
                ciel,
                akcia: Akcia::z_textu(&j.kluc("akcia")?.text()?)?,
                postup: j.kluc("postup").and_then(Json::desatinne).unwrap_or(0.0),
            },
            "pozrete" => UdalostFronty::Pozrete(ciel),
            "nepozrete" => UdalostFronty::ZrusPozrete(ciel),
            _ => return None,
        };
        Some(ZaznamFronty { udalost, cas: j.kluc("cas").and_then(Json::cele).unwrap_or(0) })
    }
}

/// Fronta hlásení – čistá logika bez úložiska.
#[derive(Debug, Clone, PartialEq)]
pub struct Fronta {
    zaznamy: VecDeque<ZaznamFronty>,
    najviac: usize,
    zahodene: u64,
}

impl Fronta {
    pub fn nova(najviac: usize) -> Fronta {
        Fronta { zaznamy: VecDeque::new(), najviac: najviac.max(1), zahodene: 0 }
    }

    /// Fronta z uložených záznamov (nad strop sa zahodia najstaršie priebežné).
    pub fn zo_zaznamov(zaznamy: Vec<ZaznamFronty>, najviac: usize) -> Fronta {
        let mut f = Fronta::nova(najviac);
        f.zaznamy.extend(zaznamy);
        f.obmedz();
        f
    }

    /// Pridá záznam podľa pravidiel nahradenia (pozri modul).
    pub fn pridaj(&mut self, z: ZaznamFronty) {
        let ciel = z.udalost.ciel().clone();
        // každé hlásenie prehrávania nahradí čakajúci start/pause; zrušenie pozretého čakajúce pozreté
        let nahradi = |stary: &UdalostFronty| -> bool {
            stary.ciel().rovnaky_titul(&ciel)
                && matches!(
                    (&z.udalost, stary),
                    (
                        UdalostFronty::Scrobble { .. },
                        UdalostFronty::Scrobble { akcia: Akcia::Start | Akcia::Pauza, .. }
                    ) | (UdalostFronty::ZrusPozrete(_), UdalostFronty::Pozrete(_))
                )
        };
        self.zaznamy.retain(|s| !nahradi(&s.udalost));
        self.zaznamy.push_back(z);
        self.obmedz();
    }

    fn obmedz(&mut self) {
        while self.zaznamy.len() > self.najviac {
            match self.zaznamy.iter().position(|z| z.udalost.priebezne()) {
                Some(i) => {
                    self.zaznamy.remove(i);
                }
                None => {
                    self.zaznamy.pop_front();
                }
            }
            self.zahodene += 1;
        }
    }

    /// Najstarší čakajúci záznam.
    pub fn prvy(&self) -> Option<&ZaznamFronty> {
        self.zaznamy.front()
    }

    /// Odstráni najstarší záznam (odoslaný alebo odmietnutý).
    pub fn odober_prvy(&mut self) -> Option<ZaznamFronty> {
        self.zaznamy.pop_front()
    }

    pub fn dlzka(&self) -> usize {
        self.zaznamy.len()
    }

    pub fn je_prazdna(&self) -> bool {
        self.zaznamy.is_empty()
    }

    /// Záznamy zahodené preplnením.
    pub fn zahodene(&self) -> u64 {
        self.zahodene
    }

    pub fn zaznamy(&self) -> impl Iterator<Item = &ZaznamFronty> {
        self.zaznamy.iter()
    }
}

/// Kam sa ukladá fronta.
pub trait UlozenieFronty {
    /// Uložené záznamy (žiadne = prázdna fronta).
    fn nacitaj(&mut self) -> io::Result<Vec<ZaznamFronty>>;
    /// Uloží celú frontu **atomicky** (buď stará, alebo nová – nikdy polovica).
    fn uloz(&mut self, zaznamy: &[ZaznamFronty]) -> io::Result<()>;
}

/// Fronta len v pamäti (skúšky, počítač). Kópie zdieľajú obsah; `zapisov` počíta uloženia.
#[derive(Debug, Clone, Default)]
pub struct PametFronty {
    obsah: Arc<Mutex<(Vec<ZaznamFronty>, usize)>>,
}

impl PametFronty {
    pub fn zaznamy(&self) -> Vec<ZaznamFronty> {
        self.obsah.lock().map(|o| o.0.clone()).unwrap_or_default()
    }

    pub fn zapisov(&self) -> usize {
        self.obsah.lock().map(|o| o.1).unwrap_or(0)
    }
}

impl UlozenieFronty for PametFronty {
    fn nacitaj(&mut self) -> io::Result<Vec<ZaznamFronty>> {
        Ok(self.zaznamy())
    }

    fn uloz(&mut self, zaznamy: &[ZaznamFronty]) -> io::Result<()> {
        let mut o = self.obsah.lock().map_err(|_| io::Error::other("pamäť fronty je otrávená"))?;
        o.0 = zaznamy.to_vec();
        o.1 += 1;
        Ok(())
    }
}

/// Fronta v súbore JSON: zápis do nového súboru vedľa (práva 0600 – identifikátory titulov sú súkromné),
/// `fsync`, premenovanie na pôvodné meno (atomická výmena – POSIX `rename`) a `fsync` priečinka.
#[derive(Debug, Clone)]
pub struct SuborFronty {
    cesta: PathBuf,
}

impl SuborFronty {
    pub fn novy(cesta: impl Into<PathBuf>) -> SuborFronty {
        SuborFronty { cesta: cesta.into() }
    }

    pub fn cesta(&self) -> &Path {
        &self.cesta
    }

    fn docasny(&self) -> PathBuf {
        let mut meno = self.cesta.file_name().map(|m| m.to_os_string()).unwrap_or_default();
        meno.push(".novy");
        self.cesta.with_file_name(meno)
    }
}

/// `fsync` priečinka po premenovaní (POSIX); inde sa vynechá.
fn zapis_priecinok(p: Option<&Path>) {
    #[cfg(unix)]
    if let Some(p) = p.filter(|p| !p.as_os_str().is_empty())
        && let Ok(d) = std::fs::File::open(p)
    {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = p;
}

impl UlozenieFronty for SuborFronty {
    fn nacitaj(&mut self) -> io::Result<Vec<ZaznamFronty>> {
        let b = match std::fs::read(&self.cesta) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let j = rozober_json(&b).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        let zaznamy = match j.kluc("zaznamy") {
            Some(Json::Pole(p)) => p,
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "súbor fronty bez záznamov")),
        };
        Ok(zaznamy.iter().filter_map(ZaznamFronty::z_json).collect())
    }

    fn uloz(&mut self, zaznamy: &[ZaznamFronty]) -> io::Result<()> {
        if let Some(p) = self.cesta.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(p)?;
        }
        let docasny = self.docasny();
        let _ = std::fs::remove_file(&docasny);
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        let mut f = o.open(&docasny)?;
        let j = Json::Objekt(vec![
            ("verzia".into(), Json::from(1u32)),
            ("zaznamy".into(), Json::Pole(zaznamy.iter().map(ZaznamFronty::json).collect())),
        ]);
        let mut text = j.zapis();
        text.push('\n');
        let zapis = f.write_all(text.as_bytes()).and_then(|_| f.sync_all());
        drop(f);
        if let Err(e) = zapis.and_then(|_| std::fs::rename(&docasny, &self.cesta)) {
            let _ = std::fs::remove_file(&docasny);
            return Err(e);
        }
        zapis_priecinok(self.cesta.parent());
        Ok(())
    }
}

/// Fronta s úložiskom: každá zmena sa hneď uloží.
pub struct TrvalaFronta {
    fronta: Fronta,
    ulozenie: Box<dyn UlozenieFronty + Send>,
    /// odoslané od spustenia (aj priamo, bez fronty)
    pub odoslane: u64,
}

impl std::fmt::Debug for TrvalaFronta {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TrvalaFronta({})", self.suhrn())
    }
}

impl TrvalaFronta {
    /// Otvorí frontu z úložiska.
    pub fn otvor(mut ulozenie: Box<dyn UlozenieFronty + Send>, najviac: usize) -> io::Result<TrvalaFronta> {
        let fronta = Fronta::zo_zaznamov(ulozenie.nacitaj()?, najviac);
        Ok(TrvalaFronta { fronta, ulozenie, odoslane: 0 })
    }

    pub fn fronta(&self) -> &Fronta {
        &self.fronta
    }

    fn uloz(&mut self) -> Result<(), Chyba> {
        let v: Vec<ZaznamFronty> = self.fronta.zaznamy().cloned().collect();
        self.ulozenie.uloz(&v).map_err(Chyba::Ulozenie)
    }

    /// Pridá záznam a uloží frontu.
    pub fn pridaj(&mut self, z: ZaznamFronty) -> Result<(), Chyba> {
        self.fronta.pridaj(z);
        self.uloz()
    }

    /// Odstráni najstarší záznam a uloží frontu.
    pub fn odober_prvy(&mut self) -> Result<(), Chyba> {
        self.fronta.odober_prvy();
        self.uloz()
    }

    /// Súhrn pre zberač meraní – len čísla.
    pub fn suhrn(&self) -> String {
        format!(
            "sledovanie: odoslané {}, čaká {}, zahodené {}",
            self.odoslane,
            self.fronta.dlzka(),
            self.fronta.zahodene()
        )
    }
}

/// Výsledok hlásenia ([`Klient::nahlas`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hlasenie {
    /// služba hlásenie prijala
    Odoslane,
    /// čaká vo fronte (sieť nejde, služba je preťažená, token treba obnoviť, alebo čakajú staršie)
    Zaradene,
    /// spojenie spadlo po odoslaní – výsledok je neistý a hlásenie by pri opakovaní mohlo pridať druhé
    /// pozretie, preto sa znova neposiela
    Neiste,
}

/// Výsledok odoslania fronty ([`Klient::odosli_frontu`]).
#[derive(Debug, Default)]
pub struct VysledokFronty {
    pub odoslane: u32,
    /// služba záznam odmietla (4xx – napr. titul nepozná); zahodené
    pub odmietnute: u32,
    /// neisté (spojenie spadlo po odoslaní `stop` alebo pozretého); zahodené
    pub neiste: u32,
    /// čaká vo fronte
    pub zostava: usize,
    /// prečo sa odosielanie zastavilo (sieť, 429, 5xx, 401) – zvyšok čaká
    pub prerusene: Option<Chyba>,
}

/// Chyba, pri ktorej záznam ostáva vo fronte (dočasná, alebo treba nový token).
fn pockat(e: &Chyba) -> bool {
    e.docasna() || matches!(e.stav(), Some(401 | 403))
}

impl Klient {
    fn posli_zaznam(&mut self, z: &ZaznamFronty, teraz: u64) -> Result<(), Chyba> {
        match &z.udalost {
            UdalostFronty::Scrobble { ciel, akcia, postup } => {
                let akcia = if *akcia == Akcia::Start && teraz.saturating_sub(z.cas) > STARY_START_S {
                    Akcia::Pauza
                } else {
                    *akcia
                };
                self.scrobble(ciel, akcia, *postup).map(drop)
            }
            UdalostFronty::Pozrete(c) => self.pozrete(c).map(drop),
            UdalostFronty::ZrusPozrete(c) => self.zrus_pozrete(c).map(drop),
        }
    }

    /// Nahlási udalosť: pri prázdnej fronte ju hneď pošle; ak sieť nejde (alebo služba žiada odstup či nový
    /// token), zaradí ju do fronty. Pri neprázdnej fronte ju zaradí za staršie (poradie) a skúsi odoslať frontu.
    /// `teraz` = čas krabičky (s od 1970). Služba hlásenie odmietla (4xx) → chyba, do fronty nejde.
    pub fn nahlas(
        &mut self,
        fronta: &mut TrvalaFronta,
        z: ZaznamFronty,
        teraz: u64,
    ) -> Result<Hlasenie, Chyba> {
        if !fronta.fronta.je_prazdna() {
            fronta.pridaj(z)?;
            self.odosli_frontu(fronta, teraz)?;
            return Ok(if fronta.fronta.je_prazdna() { Hlasenie::Odoslane } else { Hlasenie::Zaradene });
        }
        match self.posli_zaznam(&z, teraz) {
            Ok(()) => {
                fronta.odoslane += 1;
                Ok(Hlasenie::Odoslane)
            }
            Err(Chyba::Siet { odoslane: true, .. }) if !z.udalost.opakovatelna() => Ok(Hlasenie::Neiste),
            Err(e) if pockat(&e) => {
                fronta.pridaj(z)?;
                Ok(Hlasenie::Zaradene)
            }
            Err(e) => Err(e),
        }
    }

    /// Odošle frontu v poradí, kým sa dá. Odoslaný záznam sa hneď odstráni (a fronta uloží); odmietnutý (4xx)
    /// sa zahodí; pri sieti, 429, 5xx a 401/403 sa odosielanie zastaví a zvyšok čaká. Chyba len pri úložisku.
    pub fn odosli_frontu(&mut self, fronta: &mut TrvalaFronta, teraz: u64) -> Result<VysledokFronty, Chyba> {
        let mut v = VysledokFronty::default();
        while let Some(z) = fronta.fronta.prvy().cloned() {
            match self.posli_zaznam(&z, teraz) {
                Ok(()) => {
                    fronta.odober_prvy()?;
                    fronta.odoslane += 1;
                    v.odoslane += 1;
                }
                Err(Chyba::Siet { odoslane: true, .. }) if !z.udalost.opakovatelna() => {
                    fronta.odober_prvy()?;
                    v.neiste += 1;
                }
                Err(e) if pockat(&e) => {
                    v.prerusene = Some(e);
                    break;
                }
                Err(Chyba::Ulozenie(e)) => return Err(Chyba::Ulozenie(e)),
                Err(_) => {
                    fronta.odober_prvy()?;
                    v.odmietnute += 1;
                }
            }
        }
        v.zostava = fronta.fronta.dlzka();
        Ok(v)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::typy::Identifikatory;

    fn film(n: u64) -> Ciel {
        Ciel::Film(Identifikatory::tmdb(n))
    }

    fn sc(n: u64, akcia: Akcia, postup: f64, cas: u64) -> ZaznamFronty {
        ZaznamFronty { udalost: UdalostFronty::Scrobble { ciel: film(n), akcia, postup }, cas }
    }

    fn akcie(f: &Fronta) -> Vec<(u64, &'static str)> {
        f.zaznamy()
            .map(|z| match &z.udalost {
                UdalostFronty::Scrobble { ciel, akcia, .. } => {
                    (ciel.identifikatory().tmdb.unwrap(), akcia.text())
                }
                UdalostFronty::Pozrete(c) => (c.identifikatory().tmdb.unwrap(), "pozrete"),
                UdalostFronty::ZrusPozrete(c) => (c.identifikatory().tmdb.unwrap(), "nepozrete"),
            })
            .collect()
    }

    #[test]
    fn nahradenie_a_poradie() {
        let mut f = Fronta::nova(10);
        f.pridaj(sc(1, Akcia::Start, 0.0, 1));
        f.pridaj(sc(2, Akcia::Start, 0.0, 2));
        f.pridaj(sc(1, Akcia::Pauza, 30.0, 3));
        assert_eq!(akcie(&f), [(2, "start"), (1, "pause")], "novšie miesto nahradí staršie");
        f.pridaj(sc(1, Akcia::Stop, 95.0, 4));
        assert_eq!(akcie(&f), [(2, "start"), (1, "stop")], "stop nahradí start a pause toho titulu");
        f.pridaj(sc(1, Akcia::Start, 0.0, 5));
        f.pridaj(sc(1, Akcia::Zrus, 0.0, 6));
        assert_eq!(akcie(&f), [(2, "start"), (1, "stop"), (1, "clear")], "dopozeranie ostane");
        f.pridaj(ZaznamFronty { udalost: UdalostFronty::Pozrete(film(3)), cas: 7 });
        f.pridaj(ZaznamFronty { udalost: UdalostFronty::Pozrete(film(4)), cas: 8 });
        f.pridaj(ZaznamFronty { udalost: UdalostFronty::ZrusPozrete(film(3)), cas: 9 });
        assert_eq!(akcie(&f)[3..], [(4, "pozrete"), (3, "nepozrete")]);
        // ten istý titul podľa iného spoločného identifikátora
        let s_imdb =
            Ciel::Film(Identifikatory { tmdb: Some(2), imdb: Some("tt2".into()), ..Default::default() });
        f.pridaj(ZaznamFronty {
            udalost: UdalostFronty::Scrobble { ciel: s_imdb, akcia: Akcia::Stop, postup: 90.0 },
            cas: 10,
        });
        assert_eq!(akcie(&f)[0], (1, "stop"), "start titulu 2 nahradený");
    }

    #[test]
    fn obmedzena_velkost() {
        let mut f = Fronta::nova(3);
        f.pridaj(sc(1, Akcia::Stop, 90.0, 1));
        f.pridaj(sc(2, Akcia::Pauza, 10.0, 2));
        f.pridaj(sc(3, Akcia::Stop, 90.0, 3));
        f.pridaj(sc(4, Akcia::Stop, 90.0, 4));
        assert_eq!(akcie(&f), [(1, "stop"), (3, "stop"), (4, "stop")], "najprv priebežné");
        f.pridaj(sc(5, Akcia::Stop, 90.0, 5));
        assert_eq!(akcie(&f), [(3, "stop"), (4, "stop"), (5, "stop")], "potom najstarší");
        assert_eq!(f.zahodene(), 2);
        let g = Fronta::zo_zaznamov(f.zaznamy().cloned().collect(), 2);
        assert_eq!(g.dlzka(), 2);
    }

    #[test]
    fn zapis_a_citanie() {
        let z = vec![
            sc(1, Akcia::Pauza, 33.33, 100),
            ZaznamFronty {
                udalost: UdalostFronty::Pozrete(Ciel::Diel {
                    serial: Identifikatory::imdb("tt1"),
                    sezona: 1,
                    cislo: 2,
                }),
                cas: 101,
            },
            ZaznamFronty {
                udalost: UdalostFronty::ZrusPozrete(Ciel::Sezona {
                    serial: Identifikatory::tvdb(5),
                    sezona: 3,
                }),
                cas: 102,
            },
        ];
        for zaznam in &z {
            let mut c = ZaznamFronty::z_json(&zaznam.json()).unwrap();
            if let UdalostFronty::Scrobble { postup, .. } = &mut c.udalost {
                assert_eq!(*postup, 33.3, "jedno desatinné miesto");
                *postup = 33.33;
            }
            assert_eq!(&c, zaznam);
        }
        let mut p = PametFronty::default();
        p.uloz(&z).unwrap();
        let t = TrvalaFronta::otvor(Box::new(p.clone()), 10).unwrap();
        assert_eq!((t.fronta().dlzka(), p.zapisov()), (3, 1));
        assert_eq!(t.suhrn(), "sledovanie: odoslané 0, čaká 3, zahodené 0");
        assert!(!format!("{t:?}").contains("tt1"), "do záznamu len čísla");
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WebAssembly – bez dočasného priečinka")]
    fn subor_atomicky_a_sukromny() {
        let dir = std::env::temp_dir().join(format!("lyra-pozrete-fronta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = SuborFronty::novy(dir.join("sledovanie").join("fronta.json"));
        assert!(s.nacitaj().unwrap().is_empty());
        s.uloz(&[sc(1, Akcia::Stop, 90.0, 1)]).unwrap();
        // zvyšok po páde uprostred zápisu nesmie prekážať
        std::fs::write(s.docasny(), b"{polovica").unwrap();
        s.uloz(&[sc(1, Akcia::Stop, 90.0, 1), sc(2, Akcia::Pauza, 5.0, 2)]).unwrap();
        assert_eq!(s.nacitaj().unwrap().len(), 2);
        assert!(!s.docasny().exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(s.cesta()).unwrap().permissions().mode() & 0o777;
            assert_eq!(m, 0o600, "fronta je súkromná");
        }
        // poškodený záznam sa preskočí, poškodený súbor je chyba
        std::fs::write(
            s.cesta(),
            br#"{"zaznamy":[{"druh":"iny"},{"druh":"pozrete","ciel":{"movie":{"tmdb":7}},"cas":3}]}"#,
        )
        .unwrap();
        assert_eq!(s.nacitaj().unwrap().len(), 1);
        std::fs::write(s.cesta(), b"{}").unwrap();
        assert_eq!(s.nacitaj().unwrap_err().kind(), io::ErrorKind::InvalidData);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
