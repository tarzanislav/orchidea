//! Motor okna: drží, čo je z priečinka meraní prečítané, a z toho skladá stav pre stránku. Sám od seba nič nerobí –
//! pracuje len na otázku stránky, a tá sa pýta, len kým je okno vidieť.

use crate::citac::{Pripis, odlozeny, znamka};
use crate::merania::Merania;
use crate::nastavenie;
use crate::slova::{DEN, Miestny, den, na_cas, z_casu};
use crate::stav::{Kontakt, Krabicka, Okolie, Stav, krabicka};
use crate::udalosti::{Pokus, Zbierka};
use crate::verzie::Verzie;
use sklenik_merania::namaha::{self, Minuta};
use sklenik_merania::prehlad::{self, DENNIK_SERVERA, Sledovany};
use sklenik_merania::subory::{DENNIK_ZBERACA, PREHLAD, VERZIE};
use sklenik_merania::zoznam::{self, Zariadenie};
use sklenik_merania::{cas::dni_od_1970, spojenia};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Server zapisuje stav spojení aspoň raz za 10 min; starší riadok už o krabičkách nič nehovorí.
const SPOJENIA_PLATIA: i64 = 20 * 60;
/// Zberač pripravenú verziu nainštaluje najneskôr o toľko (`aktualizacia.rs`, H25).
const INSTALACIA_NAJNESKOR: i64 = 6 * 3600;
/// Po kliknutí na „Nainštalovať teraz“ sa ponuka na chvíľu schová.
const INSTALUJE_SA: i64 = 10 * 60;
const MALY_SUBOR: u64 = 1 << 20;

/// Hodiny (s od 1970) – v skúškach stoja.
pub type Hodiny = Box<dyn Fn() -> u64 + Send>;

/// Spojenie so serverom zberača.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spojenie {
    Ok,
    /// neodpovedá od
    Mlci(Miestny),
    /// ešte nikdy sa neozval
    Nikdy,
    /// zberač na tomto počítači nebeží, posledný údaj je z času
    ZberacNebezi(Option<Miestny>),
}

/// Čo okno ukazuje v jednej chvíli.
#[derive(Debug, Clone)]
pub struct Obraz {
    pub teraz: Miestny,
    pub krabicky: Vec<Krabicka>,
    pub spojenie: Spojenie,
    /// najnovšia verzia pre krabičky (odtlačok)
    pub nova: Option<String>,
    pub okolie: Okolie,
}

impl Obraz {
    pub fn server(&self) -> Option<&Krabicka> {
        self.krabicky.iter().find(|k| k.server)
    }

    pub fn krabicka(&self, c: u32) -> Option<&Krabicka> {
        self.krabicky.iter().find(|k| k.c == c)
    }
}

/// Dĺžka a čas zmeny súboru – kým sú rovnaké, netreba ho čítať znova.
type Znamka = Option<(u64, SystemTime)>;

/// Otvorený priečinok meraní.
#[derive(Debug)]
pub struct Otvorene {
    pub koren: PathBuf,
    server: Pripis,
    pocitac: Pripis,
    zariadenia: Sledovany,
    subor_verzii: Sledovany,
    spojenia: Sledovany,
    pub prehlady: [Sledovany; 2],
    pub zbierka: Zbierka,
    pub verzie: Verzie,
    pub merania: Merania,
    dohlad: HashMap<PathBuf, (Znamka, Vec<Minuta>)>,
    ina_zostava: bool,
}

pub struct Motor {
    pub hodiny: Hodiny,
    /// priečinok nastavenia zberača
    pub nastavenia: PathBuf,
    text_nastavenia: String,
    pub o: Option<Otvorene>,
    pub nepouzivane: BTreeMap<u32, Miestny>,
    pub instaluje_sa: Option<Miestny>,
    zmien: u64,
}

impl std::fmt::Debug for Motor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Motor").field("nastavenia", &self.nastavenia).field("zmien", &self.zmien).finish()
    }
}

/// Zoznam zariadení z denníka, keď súbor zoznamu chýba („05 RPi 400 (…)“).
fn zoznam_z_dennika(text: &str) -> Vec<Zariadenie> {
    let mut m: BTreeMap<u32, Zariadenie> = BTreeMap::new();
    for r in text.lines() {
        let Some((_, t)) = prehlad::riadok_dennika(r) else { continue };
        let Some((kto, _)) = t.split_once("): ") else { continue };
        let Some((meno, adresa)) = kto.rsplit_once(" (") else { continue };
        let (Some(cislo), Some(mac)) = (prehlad::cislo_zariadenia(meno), zoznam::mac(adresa)) else {
            continue;
        };
        m.entry(cislo).or_insert_with(|| Zariadenie {
            cislo,
            mac,
            nazov: meno[3..].trim().into(),
            seriove: None,
        });
    }
    m.into_values().collect()
}

impl Otvorene {
    fn nove(koren: PathBuf) -> Otvorene {
        Otvorene {
            server: Pripis::novy(koren.join(DENNIK_SERVERA)),
            pocitac: Pripis::novy(koren.join(DENNIK_ZBERACA)),
            zariadenia: Sledovany::default(),
            subor_verzii: Sledovany::default(),
            spojenia: Sledovany::default(),
            prehlady: Default::default(),
            zbierka: Zbierka::default(),
            verzie: Verzie::default(),
            merania: Merania::default(),
            dohlad: HashMap::new(),
            ina_zostava: false,
            koren,
        }
    }

    /// Prečíta, čo pribudlo. Prvý raz aj posledný odložený denník.
    fn obnov(&mut self, prvy_raz: bool, dennik_od: Miestny) -> bool {
        let k = &self.koren;
        let mut zmena = self.zariadenia.obnov(&k.join(zoznam::SUBOR), MALY_SUBOR);
        if self.subor_verzii.obnov(&k.join(VERZIE), MALY_SUBOR) {
            self.verzie = Verzie::z_textu(&self.subor_verzii.text);
            zmena = true;
        }
        zmena |= self.spojenia.obnov(&k.join(spojenia::SUBOR), 4096);
        let (mut server, mut pocitac) = (self.server.nove(), self.pocitac.nove());
        if prvy_raz {
            let stary = |predpona: &str, meno: &str| {
                odlozeny(k, predpona, meno)
                    .and_then(|p| prehlad::citaj_koniec(&p, 5 << 20).ok())
                    .unwrap_or_default()
            };
            server.insert_str(0, &(stary("_dennik-servera", DENNIK_SERVERA) + "\n"));
            pocitac.insert_str(0, &(stary("_dennik-zberaca-", DENNIK_ZBERACA) + "\n"));
        }
        let z = zoznam::citaj(&self.zariadenia.text);
        if !z.is_empty() {
            // iné čísla alebo nová krabička: staršie riadky treba priradiť znova
            self.ina_zostava = !prvy_raz && z != self.zbierka.zoznam;
            self.zbierka.nastav_zoznam(z);
        } else if self.zbierka.zoznam.is_empty() {
            self.zbierka.nastav_zoznam(zoznam_z_dennika(&format!("{server}\n{pocitac}")));
        }
        if !server.trim().is_empty() || !pocitac.trim().is_empty() {
            self.zbierka.pridaj(&server, &pocitac, dennik_od);
            zmena = true;
        }
        zmena
    }

    /// Posledná správa o čomkoľvek – po ňu sú údaje v okne čerstvé.
    fn posledny_udaj(&self) -> Option<Miestny> {
        let spojenia =
            spojenia::posledny(&self.spojenia.text).and_then(|x| prehlad::cas_z_textu(x.0)).map(z_casu);
        self.zbierka.server_posledny.max(self.zbierka.pc.posledny).max(spojenia)
    }

    /// Kedy sa krabička ozvala. Nečinná sa hlási bez riadku v denníku, vie o nej súbor stavu spojení zo servera.
    fn kontakt(&self, c: u32, zar: &Zariadenie, teraz: Miestny) -> Kontakt {
        let posledna = self.zbierka.krabice.get(&c).and_then(|k| k.posledna);
        let nedavno = |t: Miestny| teraz - t < spojenia::TICHO.as_secs() as i64;
        let stav = spojenia::posledny(&self.spojenia.text)
            .and_then(|(kedy, t)| Some((z_casu(prehlad::cas_z_textu(kedy)?), t)))
            .filter(|s| teraz - s.0 <= SPOJENIA_PLATIA);
        let Some((kedy, text)) = stav else {
            return Kontakt { posledny: posledna, zije: posledna.is_some_and(nedavno) };
        };
        let mlci = text.strip_prefix("bez spojenia ").and_then(|t| {
            let adresa = zar.mac.replace(':', "-");
            t.split(" · ").find(|x| x.contains(&adresa)).map(|x| od_kedy_mlci(x, teraz))
        });
        match mlci {
            Some(od) => {
                // medzitým sa mohla ozvať
                let zije = posledna.is_some_and(|p| p > kedy && nedavno(p));
                Kontakt { posledny: posledna.max(od), zije }
            }
            None => Kontakt { posledny: posledna, zije: posledna.is_some() },
        }
    }

    /// Minúty dohľadu servera za posledných 7 dní.
    pub fn dohlad(&mut self, teraz: Miestny) -> Vec<Minuta> {
        let mut v = Vec::new();
        for e in std::fs::read_dir(self.koren.join(namaha::PRIECINOK)).into_iter().flatten().flatten() {
            let Some(d) = namaha::den_suboru(&e.file_name().to_string_lossy()) else { continue };
            if den(teraz) - dni_od_1970(d.0, d.1, d.2) > 7 {
                continue;
            }
            v.extend(self.minuty(d, &e.path()));
        }
        v.sort_by_key(|m| prehlad::poradie(m.cas));
        v
    }

    fn minuty(&mut self, d: prehlad::Den, p: &Path) -> Vec<Minuta> {
        let z = znamka(p);
        if self.dohlad.get(p).is_none_or(|x| x.0 != z) {
            let t = prehlad::citaj_koniec(p, 8 << 20).unwrap_or_default();
            self.dohlad.insert(p.into(), (z, namaha::rozober_den(d, &t)));
        }
        self.dohlad.get(p).map(|x| x.1.clone()).unwrap_or_default()
    }

    /// Posledná teplota servera z jeho dohľadu (krabička bez televízora ju inak nehlási).
    fn teplota_servera(&mut self, teraz: Miestny) -> Option<(Miestny, f64)> {
        let c = na_cas(teraz);
        let p = self.koren.join(namaha::PRIECINOK).join(format!("{:04}-{:02}-{:02}.txt", c.0, c.1, c.2));
        self.minuty((c.0, c.1, c.2), &p).iter().rev().find_map(|m| Some((z_casu(m.cas), m.teplota?)))
    }

    /// Najnovšia verzia pre krabičky: ponúkaná, ktorú zoznam verzií ešte nepozná, inak najmladšia zo zoznamu.
    fn nova(&self) -> Option<String> {
        self.zbierka
            .ponukana
            .as_ref()
            .filter(|p| self.verzie.cas(&p.1).is_none())
            .map(|p| p.1.clone())
            .or_else(|| self.verzie.najnovsia().map(Into::into))
    }

    pub fn pokus(&self, c: u32) -> Option<&Pokus> {
        self.zbierka.pokusy.iter().rev().find(|p| p.c == c)
    }

    /// Novšia verzia zberača pripravená na inštaláciu (odtlačok, čas zostavenia).
    pub fn nova_zberaca(&self) -> Option<(String, u64)> {
        let d = self.koren.join("_aktualizacia/zberac-windows-x86_64");
        let t = std::fs::read_to_string(d.join(sklenik_korene::aktualizacia::POPIS)).ok()?;
        let b = sklenik_korene::aktualizacia::Balik::z_textu(&t).ok()?;
        let bezi = &self.zbierka.pc.spusteny.as_ref()?.1;
        let cely = b.subory.iter().any(|s| {
            s.cesta.ends_with("orchidea-zberac.exe")
                && std::fs::metadata(d.join(&s.cesta)).is_ok_and(|m| m.len() == s.velkost)
        });
        let novsia = !b.verzia.starts_with(bezi.as_str())
            && !bezi.starts_with(b.verzia.as_str())
            && match (self.verzie.cas(bezi), &self.zbierka.pc.prevzata) {
                (Some(c), _) => b.cas > c,
                // vek bežiacej verzie nepoznáme: platí, čo si zberač práve prevzal
                (None, Some((_, v))) => b.verzia.starts_with(v.as_str()),
                (None, None) => false,
            };
        (cely && novsia).then_some((b.verzia, b.cas))
    }
}

/// „06 RPi 5 (…) od 30. 11. 17:31“ → čas; „od pred štartom zberača“ → `None`.
fn od_kedy_mlci(t: &str, teraz: Miestny) -> Option<Miestny> {
    let r = t.rsplit_once(" od ")?.1;
    let mut c = r.split(['.', ' ', ':']).filter(|x| !x.is_empty()).map(|x| x.parse::<u32>());
    let (d, m, h, min) = (c.next()?.ok()?, c.next()?.ok()?, c.next()?.ok()?, c.next()?.ok()?);
    let rok = na_cas(teraz).0;
    // bez roka: december v januári je z minulého
    [rok, rok - 1].into_iter().map(|r| z_casu((r, m, d, h, min, 0))).find(|k| *k <= teraz + 3600)
}

impl Motor {
    pub fn novy(nastavenia: PathBuf, hodiny: Hodiny) -> Motor {
        Motor {
            hodiny,
            nastavenia,
            text_nastavenia: String::new(),
            o: None,
            nepouzivane: BTreeMap::new(),
            instaluje_sa: None,
            zmien: 0,
        }
    }

    pub fn teraz(&self) -> Miestny {
        crate::stav::teraz((self.hodiny)())
    }

    pub fn svetla(&self) -> bool {
        nastavenie::svetla(&self.text_nastavenia)
    }

    /// Prečíta nové riadky a zmeny nastavenia. Vráti značku stavu – kým sa nezmení, netreba nič kresliť.
    pub fn obnov(&mut self) -> String {
        let t = nastavenie::citaj(&self.nastavenia);
        if t != self.text_nastavenia || self.o.is_none() {
            let koren = nastavenie::priecinok(&t);
            if koren.as_deref() != self.o.as_ref().map(|o| o.koren.as_path()) {
                self.o = None;
            }
            self.nepouzivane = nastavenie::nepouzivane(&t);
            self.text_nastavenia = t;
            self.zmien += 1;
            if let Some(k) = koren.filter(|_| self.o.is_none()) {
                self.o = Some(Otvorene::nove(k));
                self.citaj(true);
            }
        }
        self.citaj(false);
        if let Some(k) = self.o.as_ref().filter(|o| o.ina_zostava).map(|o| o.koren.clone()) {
            self.o = Some(Otvorene::nove(k));
            self.citaj(true);
        }
        format!("{}-{}", self.zmien, self.teraz() / 60)
    }

    fn citaj(&mut self, prvy_raz: bool) {
        // Denník ukazuje dnešok a včerajšok
        let od = (den(self.teraz()) - 1) * DEN;
        if let Some(o) = &mut self.o
            && o.obnov(prvy_raz, od)
        {
            self.zmien += 1;
        }
    }

    /// Krabička označená „teraz ju nepoužívam“ sa medzitým ozvala: značka stratila zmysel.
    fn zahod_stare_znacky(&mut self) {
        let Some(o) = &self.o else { return };
        let pred = self.nepouzivane.len();
        let krabice = &o.zbierka.krabice;
        self.nepouzivane
            .retain(|c, kedy| krabice.get(c).and_then(|k| k.posledna).is_none_or(|p| p <= *kedy + 60));
        if self.nepouzivane.len() != pred
            && nastavenie::uloz_nepouzivane(&self.nastavenia, &self.nepouzivane).is_ok()
        {
            self.text_nastavenia = nastavenie::citaj(&self.nastavenia);
        }
    }

    pub fn oznac_nepouzivanu(&mut self, c: u32, ano: bool) -> Result<(), String> {
        let teraz = self.teraz();
        let mut m = self.nepouzivane.clone();
        if ano {
            m.insert(c, teraz)
        } else {
            m.remove(&c)
        };
        nastavenie::uloz_nepouzivane(&self.nastavenia, &m)
            .map_err(|e| format!("Zmenu sa nepodarilo uložiť ({}).", e.kind()))
    }

    /// Stav všetkého v tejto chvíli.
    pub fn obraz(&mut self, zberac_bezi: bool, da_sa_spustit: bool) -> Obraz {
        self.zahod_stare_znacky();
        let skutocne = self.teraz();
        let instaluje_sa = self.instaluje_sa.is_some_and(|t| skutocne - t < INSTALUJE_SA);
        let nepouzivane = &self.nepouzivane;
        let Some(o) = &mut self.o else {
            return Obraz {
                teraz: skutocne,
                krabicky: Vec::new(),
                spojenie: Spojenie::ZberacNebezi(None),
                nova: None,
                okolie: Okolie::default(),
            };
        };
        let udaj = o.posledny_udaj();
        // bez zberača sú údaje staré: stav platí pre chvíľu, z ktorej sú
        let teraz = if zberac_bezi { skutocne } else { udaj.unwrap_or(skutocne).min(skutocne) };
        let z = &o.zbierka;
        let naposledy = z.server_posledny.max(z.pc.vymena);
        let server_mlci = match z.pc.server {
            Some((od, false)) => Some(naposledy.unwrap_or(od)),
            Some((_, true)) => None,
            // zberač sa práve spustil a server ešte hľadá
            None => naposledy.filter(|n| teraz - n > SPOJENIA_PLATIA),
        };
        let spojenie = match (zberac_bezi, server_mlci) {
            (false, _) => Spojenie::ZberacNebezi(udaj),
            _ if naposledy.is_none() => Spojenie::Nikdy,
            (_, Some(od)) => Spojenie::Mlci(od),
            _ => Spojenie::Ok,
        };
        let zoznam = o.zbierka.zoznam.clone();
        let mut krabicky = Vec::new();
        for zar in &zoznam {
            let c = zar.cislo;
            let server = crate::udalosti::je_server(&zar.nazov);
            let kontakt = if server {
                Kontakt { posledny: naposledy, zije: server_mlci.is_none() && naposledy.is_some() }
            } else {
                o.kontakt(c, zar, teraz)
            };
            let mut k = o.zbierka.krabice.get(&c).cloned().unwrap_or_default();
            if server {
                k.teplota = k.teplota.max_by_kedy(o.teplota_servera(teraz));
            }
            // zariadenie, ktoré sa nikdy neozvalo a nič nenameralo, v okne nemá čo robiť
            if kontakt.posledny.is_none() && !o.koren.join(zar.priecinok()).is_dir() {
                continue;
            }
            krabicky.push(krabicka(zar, &k, o.pokus(c), kontakt, nepouzivane.contains_key(&c), teraz));
        }
        let nova_verzia = o.nova_zberaca().filter(|_| !instaluje_sa && zberac_bezi).map(|(v, cas)| {
            o.verzie.pridaj(&v, cas, "zberac");
            let od = o.zbierka.pc.prevzata.as_ref().filter(|p| p.1 == v).map(|p| p.0);
            (o.verzie.text(&v), od.map(|t| t + INSTALACIA_NAJNESKOR))
        });
        let okolie = Okolie {
            server_mlci: server_mlci.filter(|_| zberac_bezi && naposledy.is_some()),
            server_c: krabicky.iter().find(|k| k.server).map(|k| k.c),
            zberac_nebezi: (!zberac_bezi).then_some(udaj),
            zberac_sa_da_spustit: da_sa_spustit,
            nova_verzia,
        };
        Obraz { teraz, krabicky, spojenie, nova: o.nova(), okolie }
    }
}

trait Novsia {
    fn max_by_kedy(self, ina: Self) -> Self;
}

impl Novsia for Option<(Miestny, f64)> {
    fn max_by_kedy(self, ina: Self) -> Self {
        if ina.map(|x| x.0) > self.map(|x| x.0) { ina } else { self }
    }
}

/// Text prehľadov (`_prehlad.txt`, `_prehlad-servera.txt`) – výsledok skúšobného filmu pre hodnotenie.
impl Otvorene {
    pub fn obnov_prehlady(&mut self) {
        self.prehlady[0].obnov(&self.koren.join(PREHLAD), MALY_SUBOR);
        self.prehlady[1].obnov(&self.koren.join(prehlad::PREHLAD_SERVERA), MALY_SUBOR);
    }
}

/// Počet krabičiek v danom stave.
pub fn kolko(k: &[Krabicka], f: impl Fn(Stav) -> bool) -> usize {
    k.iter().filter(|x| f(x.stav)).count()
}
