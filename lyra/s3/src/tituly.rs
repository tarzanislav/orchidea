//! **Zoznam titulov servera na značky** („Máš v Kinovni“ v TV programe): mená, roky a čísla filmov a seriálov, bez
//! popisov a obrázkov. Porovnáva sa doma, server o tom nevie.
//!
//! **Minimum požiadaviek** (H460 a zadanie vlastníka 28. 12. 2026 – server nezaťažovať):
//! - celý zoznam raz po [`STRANA`], strana najviac raz za [`ODSTUP_PRVEHO_S`]; prerušený pokračuje od poslednej strany,
//! - potom jedna strana novo pridaných raz za [`NOVINKY_S`],
//! - raz za [`KONTROLA_S`] pomalá kontrola zmazaných, strana raz za [`ODSTUP_KONTROLY_S`],
//! - najviac [`NAJVIAC_ZA_DEN`] požiadaviek za deň – počet sa ukladá, reštart programu ho nevynuluje,
//! - po chybe odstup od [`PRVY_ODKLAD_S`] dvojnásobne až [`NAJDLHSI_ODKLAD_S`], dlhší `Retry-After` platí,
//! - druh, ktorý človek vypol, sa nepýta; keď je vypnuté oboje, nejde na server nič.
//!
//! Časť je čistá: čas aj sieť dáva volajúci. `Debug` vypíše len počty.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::chyba::Chyba;
use crate::typy::{DruhPolozky, StranaPoloziek, SuhrnPolozky};
use crate::ziadosti::FilterPoloziek;

/// Titulov na strane celého zoznamu.
pub const STRANA: u32 = 200;
/// Titulov na strane novo pridaných.
pub const STRANA_NOVINIEK: u32 = 50;
/// Najviac strán novo pridaných naraz; viac → celá kontrola.
pub const STRAN_NOVINIEK: u32 = 3;
/// Najkratší odstup dvoch požiadaviek (s).
pub const ODSTUP_PRVEHO_S: i64 = 3;
/// Odstup strán kontroly zmazaných (s).
pub const ODSTUP_KONTROLY_S: i64 = 30;
/// Novo pridané raz za deň.
pub const NOVINKY_S: i64 = 24 * 3600;
/// Kontrola zmazaných raz za 30 dní.
pub const KONTROLA_S: i64 = 30 * 24 * 3600;
/// Najviac požiadaviek za deň (celý zoznam 40 000 titulov).
pub const NAJVIAC_ZA_DEN: u32 = 200;
/// Prvý a najdlhší odklad po chybe (s).
pub const PRVY_ODKLAD_S: i64 = 60;
pub const NAJDLHSI_ODKLAD_S: i64 = 6 * 3600;
/// Najviac titulov jedného druhu.
pub const NAJVIAC_TITULOV: usize = 20_000;
/// Rozpracovaný zoznam sa uloží po toľkých stranách.
const ULOZIT_PO: u32 = 5;
const DEN_S: i64 = 24 * 3600;
const ZNACKA: &str = "orchidea-tituly-1";

/// Film alebo seriál na serveri.
#[derive(Clone, PartialEq, Eq)]
pub struct TitulServera {
    pub id: String,
    pub serial: bool,
    pub nazov: String,
    pub povodny: Option<String>,
    pub rok: Option<u32>,
    /// čísla v databázach, ak ich server v zozname pošle
    pub tmdb: Option<u64>,
    pub imdb: Option<String>,
}

impl std::fmt::Debug for TitulServera {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TitulServera({})", if self.serial { "seriál" } else { "film" })
    }
}

/// Čo sa má sledovať.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zapnute {
    pub filmy: bool,
    pub serialy: bool,
}

impl Zapnute {
    fn druh(self, i: usize) -> bool {
        if i == 0 { self.filmy } else { self.serialy }
    }
}

/// Prechod celým zoznamom jedného druhu.
#[derive(Clone, Default)]
struct Prechod {
    kurzor: Option<String>,
    nove: Vec<TitulServera>,
    stran: u32,
}

/// Jeden druh: 0 = filmy, 1 = seriály.
#[derive(Clone, Default)]
struct Diel {
    tituly: Vec<TitulServera>,
    /// kedy bol naposledy načítaný celý (UTC s), 0 = nikdy
    cely: i64,
    novinky: i64,
    /// priveľa novo pridaných naraz – treba celú kontrolu
    kontrola: bool,
    prechod: Option<Prechod>,
}

impl Diel {
    fn hotovy(&self) -> bool {
        self.cely > 0
    }
}

struct Novinky {
    kurzor: Option<String>,
    nove: Vec<TitulServera>,
    stran: u32,
    druhy: Zapnute,
}

/// Čo sa v kroku stalo.
#[derive(Debug)]
pub enum Krok {
    /// nič sa neposlalo
    Nic,
    /// požiadavka vybavená; `true` = zoznam sa zmenil
    Hotovo(bool),
    /// server alebo sieť zlyhali, ďalší pokus je odložený
    Chyba(Chyba),
}

/// Zoznam titulov a plán jeho obnovy.
#[derive(Default)]
pub struct ZoznamTitulov {
    /// odtlačok servera, ktorému zoznam patrí
    server: String,
    diely: [Diel; 2],
    novinky: Option<Novinky>,
    /// poradové číslo dňa (UTC) a požiadavky poslané v ňom
    den: i64,
    poslane: u32,
    /// ďalšia požiadavka najskôr vtedy (UTC s)
    dalsia: i64,
    chyb: u32,
    ulozit: bool,
}

impl std::fmt::Debug for ZoznamTitulov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ZoznamTitulov(filmov {}, seriálov {})", self.pocet(false), self.pocet(true))
    }
}

/// Odtlačok adresy servera (FNV-1a) – do súboru nejde adresa.
pub fn odtlacok_servera(adresa: &str) -> String {
    let h = adresa.trim_end_matches('/').bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b.to_ascii_lowercase())).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{h:016x}")
}

fn titul(p: SuhrnPolozky) -> Option<TitulServera> {
    let serial = match p.druh {
        DruhPolozky::Film => false,
        DruhPolozky::Serial => true,
        _ => return None,
    };
    // titul bez súboru (chystaný) divák nemá
    (p.dostupne && !p.id.is_empty() && !p.nazov.trim().is_empty()).then(|| TitulServera {
        id: p.id,
        serial,
        povodny: p.povodny_nazov.filter(|n| !n.trim().is_empty() && *n != p.nazov),
        nazov: p.nazov,
        rok: p.rok,
        tmdb: p.oznacenia.tmdb,
        imdb: p.oznacenia.imdb,
    })
}

impl ZoznamTitulov {
    /// Prázdny zoznam servera ([`odtlacok_servera`]).
    pub fn novy(server: &str) -> ZoznamTitulov {
        ZoznamTitulov { server: server.into(), ..Default::default() }
    }

    /// Tituly druhu. Kým sa prvý zoznam načítava, aj tie doterajšie.
    pub fn tituly(&self, serial: bool) -> &[TitulServera] {
        let d = &self.diely[usize::from(serial)];
        match &d.prechod {
            Some(p) if !d.hotovy() => &p.nove,
            _ => &d.tituly,
        }
    }

    pub fn pocet(&self, serial: bool) -> usize {
        self.tituly(serial).len()
    }

    /// Prvé načítanie zapnutých druhov ešte neskončilo.
    pub fn nacitava(&self, z: Zapnute) -> bool {
        (0..2).any(|i| z.druh(i) && !self.diely[i].hotovy())
    }

    /// Treba uložiť [`Self::text`]? (opýtanie príznak zhodí)
    pub fn treba_ulozit(&mut self) -> bool {
        std::mem::take(&mut self.ulozit)
    }

    /// Čo treba teraz: druh na celý prechod, alebo novo pridané.
    fn praca(&self, teraz: i64, z: Zapnute) -> Option<Praca> {
        let zapnute = |i: &usize| z.druh(*i);
        if let Some(n) = &self.novinky
            && (!n.druhy.filmy || z.filmy)
            && (!n.druhy.serialy || z.serialy)
        {
            return Some(Praca::Novinky(n.druhy));
        }
        if let Some(i) = (0..2).filter(zapnute).find(|&i| !self.diely[i].hotovy()) {
            return Some(Praca::Cely(i));
        }
        let hotove: Vec<usize> = (0..2).filter(zapnute).collect();
        if hotove.iter().any(|&i| teraz - self.diely[i].novinky >= NOVINKY_S) {
            return Some(Praca::Novinky(z));
        }
        let kontrola = |d: &Diel| d.prechod.is_some() || d.kontrola || teraz - d.cely >= KONTROLA_S;
        hotove.into_iter().find(|&i| kontrola(&self.diely[i])).map(Praca::Cely)
    }

    /// O koľko sa ozvať znova; `None` = netreba nič (všetko vypnuté).
    pub fn budenie(&self, teraz: i64, z: Zapnute) -> Option<Duration> {
        if !z.filmy && !z.serialy {
            return None;
        }
        let praca = if self.praca(teraz, z).is_some() {
            teraz
        } else {
            (0..2)
                .filter(|&i| z.druh(i))
                .map(|i| (self.diely[i].novinky + NOVINKY_S).min(self.diely[i].cely + KONTROLA_S))
                .min()
                .unwrap_or(teraz)
        };
        let mut kedy = praca.max(self.dalsia);
        if self.poslane >= NAJVIAC_ZA_DEN && teraz.div_euclid(DEN_S) == self.den {
            kedy = kedy.max((self.den + 1) * DEN_S);
        }
        Some(Duration::from_secs(u64::try_from(kedy - teraz).unwrap_or(0)))
    }

    /// Jeden krok: najviac jedna požiadavka.
    pub fn krok(
        &mut self,
        teraz: i64,
        z: Zapnute,
        nacitaj: &mut dyn FnMut(&FilterPoloziek) -> Result<StranaPoloziek, Chyba>,
    ) -> Krok {
        if self.budenie(teraz, z) != Some(Duration::ZERO) {
            return Krok::Nic;
        }
        let Some(praca) = self.praca(teraz, z) else { return Krok::Nic };
        let mut f = FilterPoloziek {
            triedenie: Some("added".into()),
            poradie: Some("desc".into()),
            limit: Some(STRANA),
            ..Default::default()
        };
        let druh =
            |i: usize| (if i == 0 { DruhPolozky::Film } else { DruhPolozky::Serial }).text().to_string();
        match praca {
            Praca::Cely(i) => {
                f.druh = Some(druh(i));
                f.kurzor = self.diely[i].prechod.as_ref().and_then(|p| p.kurzor.clone());
            }
            Praca::Novinky(d) => {
                f.limit = Some(STRANA_NOVINIEK);
                f.druh = match (d.filmy, d.serialy) {
                    (true, true) => None,
                    (filmy, _) => Some(druh(usize::from(!filmy))),
                };
                f.kurzor = self.novinky.as_ref().and_then(|n| n.kurzor.clone());
            }
        }
        let den = teraz.div_euclid(DEN_S);
        if self.den != den {
            (self.den, self.poslane) = (den, 0);
        }
        self.poslane += 1;
        let s = match nacitaj(&f) {
            Ok(s) => s,
            Err(e) => {
                // odmietnutá strana uprostred: kurzor už neplatí, začne sa odznova
                if f.kurzor.is_some() && matches!(e.stav(), Some(400 | 404 | 410 | 422)) {
                    self.novinky = None;
                    if let Praca::Cely(i) = praca {
                        self.diely[i].prechod = None;
                    }
                }
                let odklad = PRVY_ODKLAD_S << self.chyb.min(9);
                self.chyb += 1;
                let server = e.opakovat_po().map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
                self.dalsia = teraz + odklad.max(server).min(NAJDLHSI_ODKLAD_S);
                self.ulozit = true;
                return Krok::Chyba(e);
            }
        };
        self.chyb = 0;
        self.dalsia = teraz + ODSTUP_PRVEHO_S;
        let kurzor = s.dalsi_kurzor.filter(|k| !k.is_empty() && Some(k) != f.kurzor.as_ref());
        let tituly: Vec<TitulServera> = s.polozky.into_iter().filter_map(titul).collect();
        Krok::Hotovo(match praca {
            Praca::Cely(i) => self.strana_celeho(i, tituly, kurzor, teraz),
            Praca::Novinky(d) => self.strana_noviniek(d, tituly, kurzor, teraz),
        })
    }

    fn strana_celeho(&mut self, i: usize, v: Vec<TitulServera>, kurzor: Option<String>, teraz: i64) -> bool {
        let d = &mut self.diely[i];
        let mut p = d.prechod.take().unwrap_or_default();
        p.nove.extend(v.into_iter().filter(|t| t.serial == (i == 1)));
        p.stran += 1;
        if let Some(k) = kurzor.filter(|_| p.nove.len() < NAJVIAC_TITULOV) {
            p.kurzor = Some(k);
            self.ulozit |= p.stran.is_multiple_of(ULOZIT_PO);
            let prvy = !d.hotovy();
            if !prvy {
                self.dalsia = teraz + ODSTUP_KONTROLY_S;
            }
            d.prechod = Some(p);
            return prvy;
        }
        let mut videne = HashSet::new();
        p.nove.retain(|t| videne.insert(t.id.clone()));
        self.ulozit = true;
        // o polovicu menej než minule je skôr chyba servera ako upratovanie: starý zoznam platí ďalej
        let podozrive = p.nove.len() * 2 < d.tituly.len();
        let zmena = !podozrive && p.nove != d.tituly;
        if !podozrive {
            d.tituly = p.nove;
        }
        (d.cely, d.novinky, d.kontrola) = (teraz, teraz, false);
        zmena
    }

    fn strana_noviniek(
        &mut self,
        druhy: Zapnute,
        v: Vec<TitulServera>,
        kurzor: Option<String>,
        teraz: i64,
    ) -> bool {
        let mut n =
            self.novinky.take().unwrap_or(Novinky { kurzor: None, nove: Vec::new(), stran: 0, druhy });
        let zname: HashSet<&str> =
            self.diely.iter().flat_map(|d| d.tituly.iter().map(|t| t.id.as_str())).collect();
        // seriál s novým dielom sa posunie dopredu, preto rozhoduje posledný titul strany, nie prvý známy
        let koniec = v.last().is_none_or(|t| zname.contains(t.id.as_str())) || kurzor.is_none();
        n.nove.extend(v);
        n.stran += 1;
        if !koniec && n.stran < STRAN_NOVINIEK {
            n.kurzor = kurzor;
            self.novinky = Some(n);
            return false;
        }
        let mut zmena = false;
        for (i, d) in self.diely.iter_mut().enumerate().filter(|(i, _)| druhy.druh(*i)) {
            d.novinky = teraz;
            d.kontrola |= !koniec;
            let kde: HashMap<String, usize> =
                d.tituly.iter().enumerate().map(|(k, t)| (t.id.clone(), k)).collect();
            for t in n.nove.iter().filter(|t| t.serial == (i == 1)) {
                match kde.get(&t.id) {
                    Some(&k) if d.tituly[k] == *t => {}
                    Some(&k) => {
                        // server začal posielať čísla TMDB: raz celý zoznam, nech ich majú všetky tituly
                        d.kontrola |= d.tituly[k].tmdb.is_none() && t.tmdb.is_some();
                        d.tituly[k] = t.clone();
                        zmena = true;
                    }
                    None if d.tituly.len() < NAJVIAC_TITULOV => {
                        d.tituly.push(t.clone());
                        zmena = true;
                    }
                    None => {}
                }
            }
        }
        self.ulozit = true;
        zmena
    }

    /// Zápis na disk: riadky s tabulátormi, bez adresy servera.
    pub fn text(&self) -> String {
        let cisty = |t: &str| t.replace(['\t', '\n', '\r'], " ");
        let mut o = format!(
            "{ZNACKA}\t{}\nd\t{}\t{}\t{}\t{}\n",
            self.server, self.den, self.poslane, self.dalsia, self.chyb
        );
        let mut riadky = |znak: char, i: usize, v: &[TitulServera]| {
            for t in v {
                o.push_str(&format!(
                    "{znak}\t{i}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                    cisty(&t.id),
                    t.rok.map(|x| x.to_string()).unwrap_or_default(),
                    t.tmdb.map(|x| x.to_string()).unwrap_or_default(),
                    cisty(t.imdb.as_deref().unwrap_or("")),
                    cisty(&t.nazov),
                    cisty(t.povodny.as_deref().unwrap_or("")),
                ));
            }
        };
        let mut stavy = String::new();
        for (i, d) in self.diely.iter().enumerate() {
            stavy.push_str(&format!("s\t{i}\t{}\t{}\t{}\n", d.cely, d.novinky, u8::from(d.kontrola)));
            riadky('t', i, &d.tituly);
            // prechod bez kurzora ešte nemá ani jednu stranu
            if let Some((p, k)) = d.prechod.as_ref().and_then(|p| Some((p, p.kurzor.as_ref()?)))
                && *k == cisty(k)
            {
                stavy.push_str(&format!("p\t{i}\t{}\t{k}\n", p.stran));
                riadky('n', i, &p.nove);
            }
        }
        o + &stavy
    }

    /// Zoznam zo súboru; iný server, iná verzia alebo poškodený súbor → `None`.
    pub fn z_textu(t: &str, server: &str) -> Option<ZoznamTitulov> {
        let mut riadky = t.lines();
        let hlavicka: Vec<&str> = riadky.next()?.split('\t').collect();
        if hlavicka != [ZNACKA, server] {
            return None;
        }
        let mut z = ZoznamTitulov::novy(server);
        for r in riadky {
            let p: Vec<&str> = r.split('\t').collect();
            let neprazdne = |x: &str| Some(x.to_string()).filter(|x| !x.is_empty());
            match p.as_slice() {
                ["d", den, poslane, dalsia, chyb] => {
                    z.den = den.parse().ok()?;
                    z.poslane = poslane.parse().ok()?;
                    z.dalsia = dalsia.parse().ok()?;
                    z.chyb = chyb.parse().ok()?;
                }
                ["s", i, cely, novinky, kontrola] => {
                    let d = z.diely.get_mut(i.parse::<usize>().ok()?)?;
                    d.cely = cely.parse().ok()?;
                    d.novinky = novinky.parse().ok()?;
                    d.kontrola = *kontrola == "1";
                }
                ["p", i, stran, kurzor] => {
                    let p = z.diely.get_mut(i.parse::<usize>().ok()?)?.prechod.get_or_insert_default();
                    p.stran = stran.parse().ok()?;
                    p.kurzor = neprazdne(kurzor);
                }
                [znak @ ("t" | "n"), i, id, rok, tmdb, imdb, nazov, povodny] => {
                    let i = i.parse::<usize>().ok()?;
                    let d = z.diely.get_mut(i)?;
                    let v = if *znak == "t" {
                        &mut d.tituly
                    } else {
                        &mut d.prechod.get_or_insert_default().nove
                    };
                    v.push(TitulServera {
                        id: (*id).into(),
                        serial: i == 1,
                        nazov: (*nazov).into(),
                        povodny: neprazdne(povodny),
                        rok: rok.parse().ok(),
                        tmdb: tmdb.parse().ok(),
                        imdb: neprazdne(imdb),
                    });
                }
                _ => return None,
            }
        }
        // useknutý súbor: rozpracovaný prechod bez kurzora sa nedá dokončiť
        for d in &mut z.diely {
            d.prechod.take_if(|p| p.kurzor.is_none());
        }
        Some(z)
    }
}

#[derive(Debug, Clone, Copy)]
enum Praca {
    Cely(usize),
    Novinky(Zapnute),
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::typy::{Problem, rozober_stranu};

    const T0: i64 = 1_798_460_000;
    const OBE: Zapnute = Zapnute { filmy: true, serialy: true };

    /// Server s titulmi zoradenými od najnovšieho; počíta požiadavky.
    struct Server {
        tituly: Vec<(String, bool)>,
        poziadavky: Vec<(Option<String>, Option<String>, u32)>,
        chyba: Option<u16>,
        tmdb: bool,
    }

    impl Server {
        fn novy(filmov: usize, serialov: usize) -> Server {
            let f = (0..filmov).map(|i| (format!("f{i}"), false));
            let s = (0..serialov).map(|i| (format!("s{i}"), true));
            Server { tituly: f.chain(s).collect(), poziadavky: Vec::new(), chyba: None, tmdb: false }
        }

        fn strana(&mut self, f: &FilterPoloziek) -> Result<StranaPoloziek, Chyba> {
            assert_eq!((f.triedenie.as_deref(), f.poradie.as_deref()), (Some("added"), Some("desc")));
            self.poziadavky.push((f.druh.clone(), f.kurzor.clone(), f.limit.unwrap()));
            if let Some(stav) = self.chyba {
                return Err(Chyba::Server(Box::new(Problem { stav, ..Default::default() })));
            }
            let od: usize = f.kurzor.as_deref().map_or(0, |k| k.parse().unwrap());
            let limit = f.limit.unwrap() as usize;
            let v: Vec<_> = self
                .tituly
                .iter()
                .filter(|t| f.druh.as_deref().is_none_or(|d| (d == "series") == t.1))
                .skip(od)
                .take(limit + 1)
                .collect();
            let polozky: Vec<String> = v
                .iter()
                .take(limit)
                .map(|(id, s)| {
                    let druh = if *s { "series" } else { "movie" };
                    let tmdb = if self.tmdb { r#","tmdb_id":603"# } else { "" };
                    format!(
                        r#"{{"id":"{id}","kind":"{druh}","title":"Titul {id}","year":2001,"available":true{tmdb}}}"#
                    )
                })
                .collect();
            let dalsi = if v.len() > limit { format!(r#""{}""#, od + limit) } else { "null".into() };
            rozober_stranu(format!(r#"{{"items":[{}],"next_cursor":{dalsi}}}"#, polozky.join(",")).as_bytes())
        }

        /// Program beží do `koniec`; vráti čas poslednej požiadavky.
        fn bez(&mut self, z: &mut ZoznamTitulov, mut teraz: i64, koniec: i64, zapnute: Zapnute) {
            while let Some(d) = z.budenie(teraz, zapnute) {
                teraz += d.as_secs() as i64;
                if teraz > koniec {
                    return;
                }
                assert!(!matches!(z.krok(teraz, zapnute, &mut |f| self.strana(f)), Krok::Nic));
            }
        }
    }

    #[test]
    fn cely_zoznam_raz_potom_jedna_poziadavka_denne() {
        let mut s = Server::novy(1_050, 230);
        let mut z = ZoznamTitulov::novy("a");
        assert!(z.nacitava(OBE));
        s.bez(&mut z, T0, T0 + 3600, OBE);
        // 6 strán filmov a 2 strany seriálov
        assert_eq!((s.poziadavky.len(), z.pocet(false), z.pocet(true)), (8, 1_050, 230));
        assert!(!z.nacitava(OBE) && z.treba_ulozit() && !z.treba_ulozit());
        s.poziadavky.clear();
        // desať dní, každý deň jeden nový film
        for den in 1..=10 {
            s.tituly.insert(0, (format!("novy{den}"), false));
            let t = T0 + den * (DEN_S + 60);
            s.bez(&mut z, t, t + 3600, OBE);
        }
        assert_eq!((s.poziadavky.len(), z.pocet(false)), (10, 1_060));
        assert!(s.poziadavky.iter().all(|p| *p == (None, None, STRANA_NOVINIEK)), "spolu jednou otázkou");
        // po mesiaci pomalá kontrola nájde zmazané
        s.tituly.retain(|t| t.0 != "f7");
        s.poziadavky.clear();
        s.bez(&mut z, T0 + KONTROLA_S + 3600, T0 + KONTROLA_S + 7200, OBE);
        assert_eq!((s.poziadavky.len(), z.pocet(false)), (1 + 6 + 2, 1_059));
    }

    #[test]
    fn odstupy_a_denny_strop() {
        let mut s = Server::novy(60_000, 0);
        let mut z = ZoznamTitulov::novy("a");
        let mut teraz = T0;
        let mut casy = Vec::new();
        while let Some(d) = z.budenie(teraz, OBE).filter(|_| casy.len() < 120) {
            teraz += d.as_secs() as i64;
            z.krok(teraz, OBE, &mut |f| s.strana(f));
            casy.push(teraz);
        }
        assert!(casy.windows(2).all(|c| c[1] - c[0] >= ODSTUP_PRVEHO_S));
        // chyba servera míňa strop tiež a odstup rastie; po uložení a načítaní platí ďalej
        s.chyba = Some(503);
        let pred = teraz;
        s.bez(&mut z, teraz, teraz + 24 * 3600, OBE);
        z = ZoznamTitulov::z_textu(&z.text(), "a").unwrap();
        assert!(s.poziadavky.len() < 140, "{}", s.poziadavky.len());
        assert!(z.budenie(pred + 24 * 3600, OBE).unwrap() > Duration::ZERO);
        // strop dňa
        let mut z = ZoznamTitulov::novy("a");
        (z.den, z.poslane) = (T0.div_euclid(DEN_S), NAJVIAC_ZA_DEN);
        assert!(matches!(z.krok(T0, OBE, &mut |_| panic!("nad strop")), Krok::Nic));
        let zajtra = z.budenie(T0, OBE).unwrap().as_secs() as i64;
        assert_eq!((T0 + zajtra) % DEN_S, 0);
    }

    #[test]
    fn vypnute_sa_nepyta() {
        let mut s = Server::novy(300, 300);
        let mut z = ZoznamTitulov::novy("a");
        let nic = Zapnute { filmy: false, serialy: false };
        assert_eq!(z.budenie(T0, nic), None);
        assert!(matches!(z.krok(T0, nic, &mut |_| panic!("vypnuté")), Krok::Nic));
        let filmy = Zapnute { filmy: true, serialy: false };
        s.bez(&mut z, T0, T0 + 3 * DEN_S, filmy);
        assert!(s.poziadavky.iter().all(|p| p.0.as_deref() == Some("movie")));
        assert_eq!((z.pocet(false), z.pocet(true)), (300, 0));
        // seriály sa doplnia až po zapnutí a filmy sa odznova nepýtajú
        s.poziadavky.clear();
        s.bez(&mut z, T0 + 3 * DEN_S, T0 + 3 * DEN_S + 600, OBE);
        assert_eq!(z.pocet(true), 300);
        assert_eq!(s.poziadavky.iter().filter(|p| p.2 == STRANA).count(), 2);
    }

    #[test]
    fn prerusene_nacitanie_pokracuje() {
        let mut s = Server::novy(2_000, 0);
        let filmy = Zapnute { filmy: true, serialy: false };
        let mut z = ZoznamTitulov::novy("a");
        s.bez(&mut z, T0, T0 + 5 * ODSTUP_PRVEHO_S, filmy);
        assert_eq!((s.poziadavky.len(), z.pocet(false)), (6, 1_200), "značky idú už počas načítania");
        let mut z = ZoznamTitulov::z_textu(&z.text(), "a").unwrap();
        s.bez(&mut z, T0 + 60, T0 + 600, filmy);
        assert_eq!((s.poziadavky.len(), z.pocet(false)), (10, 2_000));
        // zápis tam a späť, iný server a poškodený súbor
        let t = z.text();
        assert_eq!(ZoznamTitulov::z_textu(&t, "a").unwrap().text(), t);
        assert!(ZoznamTitulov::z_textu(&t, "b").is_none());
        assert!(ZoznamTitulov::z_textu(&t[..t.len() - 9], "a").is_none());
        assert!(!format!("{z:?} {:?}", z.tituly(false)[0]).contains("Titul f"), "Debug bez názvov");
    }

    #[test]
    fn vela_noviniek_a_podozrive_malo() {
        let mut s = Server::novy(400, 0);
        let filmy = Zapnute { filmy: true, serialy: false };
        let mut z = ZoznamTitulov::novy("a");
        s.bez(&mut z, T0, T0 + 60, filmy);
        for i in 0..500 {
            s.tituly.insert(0, (format!("n{i}"), false));
        }
        s.poziadavky.clear();
        s.bez(&mut z, T0 + DEN_S + 60, T0 + DEN_S + 3600, filmy);
        // 3 strany noviniek nestačili, celý zoznam po 200
        assert_eq!((s.poziadavky.len(), z.pocet(false)), (3 + 5, 900));
        // server zrazu vráti skoro nič: starý zoznam ostane
        s.tituly.truncate(3);
        s.bez(&mut z, T0 + 2 * KONTROLA_S, T0 + 2 * KONTROLA_S + 600, filmy);
        assert_eq!(z.pocet(false), 900);
    }

    #[test]
    fn cisla_tmdb_pribudnu_vsetkym() {
        let mut s = Server::novy(300, 0);
        let filmy = Zapnute { filmy: true, serialy: false };
        let mut z = ZoznamTitulov::novy("a");
        s.bez(&mut z, T0, T0 + 60, filmy);
        assert!(z.tituly(false).iter().all(|t| t.tmdb.is_none()));
        (s.tmdb, s.poziadavky) = (true, Vec::new());
        s.bez(&mut z, T0 + DEN_S + 60, T0 + DEN_S + 3600, filmy);
        assert!(z.tituly(false).iter().all(|t| t.tmdb == Some(603)));
        assert_eq!(s.poziadavky.len(), 1 + 2);
        s.bez(&mut z, T0 + 2 * DEN_S + 120, T0 + 2 * DEN_S + 3600, filmy);
        assert_eq!(s.poziadavky.len(), 1 + 2 + 1, "len raz");
    }

    #[test]
    fn neplatny_kurzor_zacne_odznova() {
        let mut s = Server::novy(1_000, 0);
        let filmy = Zapnute { filmy: true, serialy: false };
        let mut z = ZoznamTitulov::novy("a");
        s.bez(&mut z, T0, T0 + 3, filmy);
        s.chyba = Some(400);
        assert!(matches!(z.krok(T0 + 6, filmy, &mut |f| s.strana(f)), Krok::Chyba(_)));
        s.chyba = None;
        s.poziadavky.clear();
        s.bez(&mut z, T0 + 6, T0 + 600, filmy);
        assert_eq!((s.poziadavky[0].1.clone(), z.pocet(false)), (None, 1_000));
    }
}
