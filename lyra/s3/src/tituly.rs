//! **Zoznam titulov servera:** filmy a seriály od naposledy pridaného s tým, čo o nich strana zoznamu povie. Je jeden
//! pre všetko: značky „Máš v Kinovni“ v TV programe aj knižnicu (prezeranie, hľadanie, filtre), ktoré sú preto celé doma
//! a server o nich nevie. Popis deja, obsadenie ani obrázky v ňom nie sú, len cesta plagátu bez podpisu.
//!
//! **Minimum požiadaviek** (H460 a zadanie vlastníka 28. 12. 2026 – server nezaťažovať):
//! - celý zoznam raz po [`STRANA`], strana najviac raz za [`ODSTUP_PRVEHO_S`]; prerušený pokračuje od poslednej strany,
//! - potom jedna strana novo pridaných raz za [`NOVINKY_S`],
//! - raz za [`KONTROLA_S`] pomalá kontrola zmazaných, strana raz za [`ODSTUP_KONTROLY_S`],
//! - najviac [`NAJVIAC_ZA_DEN`] požiadaviek za deň – počet sa ukladá, reštart programu ho nevynuluje,
//! - prechod skončí aj vtedy, keď server dáva stále ďalší kurzor, ale nič nové (prázdna alebo zopakovaná strana), a po
//!   [`STRAN_PRECHODU`] stranách vždy; na server sa potom ide až o deň,
//! - po chybe odstup od [`PRVY_ODKLAD_S`] dvojnásobne až [`NAJDLHSI_ODKLAD_S`], dlhší `Retry-After` platí,
//! - druh, ktorý človek vypol, sa nepýta; keď je vypnuté oboje, nejde na server nič.
//!
//! Časť je čistá: čas aj sieť dáva volajúci. `Debug` vypíše len počty.

use std::collections::HashSet;
use std::time::Duration;

use orchidea_media::json::Json;

use crate::chyba::Chyba;
use crate::typy::{DruhPolozky, UdajePouzivatela, rozober_json, rozober_suhrn};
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
/// Najviac strán jedného prechodu; [`NAJVIAC_TITULOV`] sa doň zmestí, aj keď server dáva po 80 tituloch.
pub const STRAN_PRECHODU: u32 = 250;
/// Prvý a najdlhší odklad po chybe (s).
pub const PRVY_ODKLAD_S: i64 = 60;
pub const NAJDLHSI_ODKLAD_S: i64 = 6 * 3600;
/// Najviac titulov jedného druhu.
pub const NAJVIAC_TITULOV: usize = 20_000;
/// Rozpracovaný zoznam sa uloží po toľkých stranách.
const ULOZIT_PO: u32 = 5;
const DEN_S: i64 = 24 * 3600;
const ZNACKA: &str = "orchidea-tituly-2";
/// Zoznam len na značky (bez plagátov a hodnotení): kým sa načíta nový, slúži ďalej.
const ZNACKA_1: &str = "orchidea-tituly-1";
/// Oddeľovač mien v jednom poli zápisu.
const MEDZI: char = '\u{1f}';

/// Film alebo seriál na serveri.
#[derive(Clone, PartialEq, Default)]
pub struct TitulServera {
    pub id: String,
    pub serial: bool,
    pub nazov: String,
    pub povodny: Option<String>,
    pub rok: Option<u32>,
    /// čísla v databázach, ak ich server v zozname pošle
    pub tmdb: Option<u64>,
    pub imdb: Option<String>,
    pub hodnotenie: Option<f64>,
    /// adresy obrázkov bez podpisu ([`bez_podpisu`])
    pub plagat: Option<String>,
    pub pozadie: Option<String>,
    /// 4K, HDR, Atmos a pod.
    pub odznaky: Vec<String>,
    /// žánre, krajiny a jazyk originálu, len ak ich server v zozname pošle
    pub zanre: Vec<String>,
    pub krajiny: Vec<String>,
    pub jazyk: Option<String>,
    /// rodičovský zámok
    pub zamknuty: bool,
    pub pouzivatel: UdajePouzivatela,
}

impl std::fmt::Debug for TitulServera {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TitulServera({})", if self.serial { "seriál" } else { "film" })
    }
}

/// Strana zoznamu ([`crate::Klient::strana_titulov`]).
#[derive(Debug, Default)]
pub struct StranaTitulov {
    pub tituly: Vec<TitulServera>,
    pub dalsi_kurzor: Option<String>,
    /// koľko položiek server poslal, aj s tými, ktoré v `tituly` nie sú (chystané, iné druhy)
    pub poslanych: usize,
}

/// Rozloží `GET /items`; tituly bez súboru (chystané) a iné druhy vynechá.
pub fn rozober_stranu_titulov(telo: &[u8]) -> Result<StranaTitulov, Chyba> {
    let j = rozober_json(telo)?;
    let polozky = j.kluc("items").map(Json::prvky).unwrap_or_default();
    Ok(StranaTitulov {
        poslanych: polozky.len(),
        tituly: polozky.into_iter().filter_map(titul).collect(),
        dalsi_kurzor: j.kluc("next_cursor").and_then(Json::neprazdny_text),
    })
}

/// Adresa bez podpisu a účtu; taká sa smie uložiť. Server obrázok dá aj s prístupovým tokenom
/// ([`crate::Klient::otvor_s_tokenom`]). Úplná adresa (iný server) sa neukladá.
pub fn bez_podpisu(adresa: &str) -> Option<String> {
    const PODPIS: [&str; 7] = ["sig", "signature", "uid", "exp", "expires", "token", "w"];
    if adresa.contains("://") || adresa.starts_with("//") {
        return None;
    }
    let (cesta, otazka) = adresa.split_once('?').unwrap_or((adresa, ""));
    let ostane = |p: &&str| !p.is_empty() && !PODPIS.contains(&p.split('=').next().unwrap_or(""));
    let otazka: Vec<&str> = otazka.split('&').filter(ostane).collect();
    Some(if otazka.is_empty() { cesta.to_string() } else { format!("{cesta}?{}", otazka.join("&")) })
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
    /// tituly, ktoré od posledného [`Self::vezmi_posunute`] pribudli alebo dostali nový súbor
    posunute: Vec<String>,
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

fn titul(j: &Json) -> Option<TitulServera> {
    let p = rozober_suhrn(j)?;
    let serial = match p.druh {
        DruhPolozky::Film => false,
        DruhPolozky::Serial => true,
        _ => return None,
    };
    // titul bez súboru (chystaný) divák nemá
    if !p.dostupne || p.id.is_empty() || p.nazov.trim().is_empty() {
        return None;
    }
    let meno = |g: &&Json| g.neprazdny_text().or_else(|| g.kluc("name")?.neprazdny_text());
    let zanre = j.kluc("genres").map(Json::prvky).unwrap_or_default();
    let obrazok = |o: Option<String>| o.as_deref().and_then(bez_podpisu);
    Some(TitulServera {
        id: p.id,
        serial,
        povodny: p.povodny_nazov.filter(|n| !n.trim().is_empty() && *n != p.nazov),
        nazov: p.nazov,
        rok: p.rok,
        tmdb: p.oznacenia.tmdb,
        imdb: p.oznacenia.imdb,
        hodnotenie: p.hodnotenie.filter(|h| *h > 0.0),
        plagat: obrazok(p.obrazky.plagat),
        pozadie: obrazok(p.obrazky.pozadie),
        odznaky: p.odznaky,
        zanre: zanre.iter().filter_map(meno).collect(),
        krajiny: p.krajiny,
        jazyk: p.jazyk_originalu,
        zamknuty: p.zamknute,
        pouzivatel: p.pouzivatel,
    })
}

/// Tituly, ktoré strana noviniek dala pred doterajšie: nové a posunuté dopredu (seriál s novým dielom). Po zmazanom
/// titule vyzerajú tak aj tie za ním; to nevadí, ich podrobnosti sa len raz vypýtajú znova.
fn posunute(nove: &[TitulServera], doterajsie: &[TitulServera]) -> Vec<String> {
    let mut stare = doterajsie.iter().map(|t| t.id.as_str()).peekable();
    let mut v = Vec::new();
    for t in nove {
        if stare.peek() == Some(&t.id.as_str()) {
            stare.next();
        } else {
            v.push(t.id.clone());
        }
    }
    v
}

impl ZoznamTitulov {
    /// Prázdny zoznam servera ([`odtlacok_servera`]).
    pub fn novy(server: &str) -> ZoznamTitulov {
        ZoznamTitulov { server: server.into(), ..Default::default() }
    }

    /// Tituly druhu od naposledy pridaného. Kým sa prvý zoznam načítava, aj tie doterajšie.
    pub fn tituly(&self, serial: bool) -> &[TitulServera] {
        let d = &self.diely[usize::from(serial)];
        match &d.prechod {
            Some(p) if !d.hotovy() && p.nove.len() > d.tituly.len() => &p.nove,
            _ => &d.tituly,
        }
    }

    /// Prejde všetky tituly a dovolí ich zmeniť: čo si divák označil, kde skončil, čo povedali podrobnosti.
    pub fn zmen(&mut self, zmena: &mut dyn FnMut(&mut TitulServera)) {
        for d in &mut self.diely {
            let prechod = d.prechod.iter_mut().flat_map(|p| p.nove.iter_mut());
            d.tituly.iter_mut().chain(prechod).for_each(&mut *zmena);
        }
    }

    /// Nové tituly a seriály s novým dielom od posledného opýtania; ich uložené podrobnosti už neplatia.
    pub fn vezmi_posunute(&mut self) -> Vec<String> {
        std::mem::take(&mut self.posunute)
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

    /// Čas uložený, keď boli hodiny počítača v budúcnosti, by obnovu zastavil aj na roky.
    pub fn oprav_hodiny(&mut self, teraz: i64) {
        self.dalsia = self.dalsia.min(teraz + NAJDLHSI_ODKLAD_S);
        self.den = self.den.min(teraz.div_euclid(DEN_S));
        for d in &mut self.diely {
            (d.cely, d.novinky) = (d.cely.min(teraz), d.novinky.min(teraz));
        }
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
        nacitaj: &mut dyn FnMut(&FilterPoloziek) -> Result<StranaTitulov, Chyba>,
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
        // hodiny posunuté späť počet nevynulujú
        if den > self.den {
            self.poslane = 0;
        }
        self.den = den;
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
        Krok::Hotovo(match praca {
            Praca::Cely(i) => {
                let kurzor = kurzor.filter(|_| s.poslanych.max(s.tituly.len()) > 0);
                self.strana_celeho(i, s.tituly, kurzor, teraz)
            }
            Praca::Novinky(d) => self.strana_noviniek(d, s.tituly, kurzor, teraz),
        })
    }

    fn strana_celeho(&mut self, i: usize, v: Vec<TitulServera>, kurzor: Option<String>, teraz: i64) -> bool {
        let d = &mut self.diely[i];
        let mut p = d.prechod.take().unwrap_or_default();
        let mut v: Vec<TitulServera> = v.into_iter().filter(|t| t.serial == (i == 1)).collect();
        let bolo = v.len();
        {
            let videne: HashSet<&str> = p.nove.iter().map(|t| t.id.as_str()).collect();
            v.retain(|t| !videne.contains(t.id.as_str()));
        }
        // strana, na ktorej je len to, čo už bolo, je koniec: server sa točí dookola
        let opakovana = bolo > 0 && v.is_empty();
        p.nove.append(&mut v);
        p.stran += 1;
        let staci = opakovana || p.nove.len() >= NAJVIAC_TITULOV || p.stran >= STRAN_PRECHODU;
        if let Some(k) = kurzor.filter(|_| !staci) {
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
            let mut videne = HashSet::new();
            let nove: Vec<TitulServera> = (n.nove.iter())
                .filter(|t| t.serial == (i == 1) && videne.insert(t.id.as_str()))
                .cloned()
                .collect();
            // server začal posielať čísla TMDB: raz celý zoznam, nech ich majú všetky tituly
            let tmdb: HashSet<&str> =
                nove.iter().filter(|t| t.tmdb.is_some()).map(|t| t.id.as_str()).collect();
            d.kontrola |= d.tituly.iter().any(|t| t.tmdb.is_none() && tmdb.contains(t.id.as_str()));
            let posunute = posunute(&nove, &d.tituly);
            if posunute.is_empty() && d.tituly.starts_with(&nove) {
                continue;
            }
            self.posunute.extend(posunute);
            let ostatne = std::mem::take(&mut d.tituly);
            d.tituly = nove;
            d.tituly.extend(ostatne.into_iter().filter(|t| !videne.contains(t.id.as_str())));
            d.tituly.truncate(NAJVIAC_TITULOV);
            zmena = true;
        }
        self.ulozit = true;
        zmena
    }

    /// Zápis na disk: riadky s tabulátormi, bez adresy servera.
    pub fn text(&self) -> String {
        let mut o = format!(
            "{ZNACKA}\t{}\nd\t{}\t{}\t{}\t{}\n",
            self.server, self.den, self.poslane, self.dalsia, self.chyb
        );
        let mut stavy = String::new();
        for (i, d) in self.diely.iter().enumerate() {
            stavy.push_str(&format!("s\t{i}\t{}\t{}\t{}\n", d.cely, d.novinky, u8::from(d.kontrola)));
            d.tituly.iter().for_each(|t| t.zapis('t', &mut o));
            // prechod bez kurzora ešte nemá ani jednu stranu
            if let Some((p, k)) = d.prechod.as_ref().and_then(|p| Some((p, p.kurzor.as_ref()?)))
                && *k == cisty(k)
            {
                stavy.push_str(&format!("p\t{i}\t{}\t{k}\n", p.stran));
                p.nove.iter().for_each(|t| t.zapis('n', &mut o));
            }
        }
        o + &stavy
    }

    /// Zoznam zo súboru; iný server, neznáma verzia alebo poškodený súbor → `None`.
    pub fn z_textu(t: &str, server: &str) -> Option<ZoznamTitulov> {
        let mut riadky = t.lines();
        let (znacka, jeho) = riadky.next()?.split_once('\t')?;
        let stary = znacka == ZNACKA_1;
        if jeho != server || !(stary || znacka == ZNACKA) {
            return None;
        }
        let mut z = ZoznamTitulov::novy(server);
        for r in riadky {
            let p: Vec<&str> = r.split('\t').collect();
            match p.as_slice() {
                ["d", den, poslane, dalsia, chyb] => {
                    z.den = den.parse().ok()?;
                    z.poslane = poslane.parse().ok()?;
                    z.dalsia = dalsia.parse().ok()?;
                    z.chyb = chyb.parse().ok()?;
                }
                // starý zoznam nemá plagáty ani hodnotenia: tituly platia, kým sa celý nenačíta znova
                ["s", ..] | ["p", ..] | ["n", ..] if stary => {}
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
                [znak @ ("t" | "n"), zvysok @ ..] => {
                    let titul = TitulServera::citaj(zvysok, stary)?;
                    let d = &mut z.diely[usize::from(titul.serial)];
                    if *znak == "t" {
                        d.tituly.push(titul);
                    } else {
                        d.prechod.get_or_insert_default().nove.push(titul);
                    }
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

/// Text do jedného poľa zápisu.
fn cisty(t: &str) -> String {
    t.replace(['\t', '\n', '\r', MEDZI], " ")
}

fn neprazdne(t: &str) -> Option<String> {
    Some(t.to_string()).filter(|t| !t.is_empty())
}

fn mena(v: &[String]) -> String {
    v.iter().map(|x| cisty(x)).collect::<Vec<_>>().join(&MEDZI.to_string())
}

fn z_mien(t: &str) -> Vec<String> {
    t.split(MEDZI).filter_map(neprazdne).collect()
}

/// Čo si divák o titule označil a kde skončil: písmená príznakov, miesto (ms), podiel, nepozreté diely.
fn zapis_udajov(u: &UdajePouzivatela) -> String {
    let priznaky = [(u.pozrete, 'v'), (u.oblubene, 'o'), (u.na_neskor, 'c'), (u.zacate, 'z')];
    let priznaky: String = priznaky.iter().filter(|(ano, _)| *ano).map(|(_, z)| *z).collect();
    let cislo = |c: Option<u64>| c.map(|c| c.to_string()).unwrap_or_default();
    let podiel = u.priebeh.map(|p| format!("{p:.4}")).unwrap_or_default();
    let t = format!("{priznaky},{},{podiel},{}", cislo(u.pozicia_ms), cislo(u.nepozretych.map(u64::from)));
    if t == ",,," { String::new() } else { t }
}

fn citaj_udaje(t: &str) -> UdajePouzivatela {
    let mut p = t.split(',');
    let priznaky = p.next().unwrap_or("");
    let mut dalsie = || p.next().unwrap_or("");
    UdajePouzivatela {
        pozrete: priznaky.contains('v'),
        oblubene: priznaky.contains('o'),
        na_neskor: priznaky.contains('c'),
        zacate: priznaky.contains('z'),
        pozicia_ms: dalsie().parse().ok(),
        priebeh: dalsie().parse().ok(),
        nepozretych: dalsie().parse().ok(),
        ..UdajePouzivatela::default()
    }
}

impl TitulServera {
    fn zapis(&self, znak: char, o: &mut String) {
        let text = |t: &Option<String>| cisty(t.as_deref().unwrap_or(""));
        let cislo = |c: Option<u64>| c.map(|c| c.to_string()).unwrap_or_default();
        let polia = [
            u8::from(self.serial).to_string(),
            cisty(&self.id),
            cislo(self.rok.map(u64::from)),
            cislo(self.tmdb),
            text(&self.imdb),
            cisty(&self.nazov),
            text(&self.povodny),
            self.hodnotenie.map(|h| h.to_string()).unwrap_or_default(),
            text(&self.plagat),
            text(&self.pozadie),
            mena(&self.odznaky),
            mena(&self.zanre),
            mena(&self.krajiny),
            text(&self.jazyk),
            u8::from(self.zamknuty).to_string(),
            zapis_udajov(&self.pouzivatel),
        ];
        o.push(znak);
        for p in polia {
            o.push('\t');
            o.push_str(&p);
        }
        o.push('\n');
    }

    fn citaj(p: &[&str], stary: bool) -> Option<TitulServera> {
        let [serial, id, rok, tmdb, imdb, nazov, povodny, navyse @ ..] = p else { return None };
        let t = TitulServera {
            id: (*id).into(),
            serial: match *serial {
                "0" => false,
                "1" => true,
                _ => return None,
            },
            nazov: (*nazov).into(),
            povodny: neprazdne(povodny),
            rok: rok.parse().ok(),
            tmdb: tmdb.parse().ok(),
            imdb: neprazdne(imdb),
            ..TitulServera::default()
        };
        match navyse {
            [] if stary => Some(t),
            [hodnotenie, plagat, pozadie, odznaky, zanre, krajiny, jazyk, zamknuty, udaje] if !stary => {
                Some(TitulServera {
                    hodnotenie: hodnotenie.parse().ok(),
                    plagat: neprazdne(plagat),
                    pozadie: neprazdne(pozadie),
                    odznaky: z_mien(odznaky),
                    zanre: z_mien(zanre),
                    krajiny: z_mien(krajiny),
                    jazyk: neprazdne(jazyk),
                    zamknuty: *zamknuty == "1",
                    pouzivatel: citaj_udaje(udaje),
                    ..t
                })
            }
            _ => None,
        }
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
    use crate::typy::Problem;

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

        fn strana(&mut self, f: &FilterPoloziek) -> Result<StranaTitulov, Chyba> {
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
            rozober_stranu_titulov(
                format!(r#"{{"items":[{}],"next_cursor":{dalsi}}}"#, polozky.join(",")).as_bytes(),
            )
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
    fn udaje_kniznice() {
        let telo = br#"{"items":[
            {"id":"a","kind":"movie","title":"Lipa\tv poli","original_title":"Linden","year":2019,"rating":7.5,"badges":["4K","HDR10"],
             "genres":["Dr\u00e1ma",{"name":"Krimi"}],"original_language":"fr","locked":true,
             "images":{"poster":"/api/v1/images/p1?v=2&uid=u&exp=9&sig=tajne","backdrop":"https://inde.example/b"},
             "user_data":{"position_ms":60000,"progress":0.25,"favorite":true,"started":true}},
            {"id":"b","kind":"movie","title":"Chystan\u00fd","available":false},{"id":"c","kind":"season","title":"S1"}],
            "next_cursor":null}"#;
        let s = rozober_stranu_titulov(telo).unwrap();
        assert_eq!((s.tituly.len(), &s.dalsi_kurzor), (1, &None), "len filmy a seriály so súborom");
        let t = &s.tituly[0];
        assert_eq!((t.plagat.as_deref(), &t.pozadie), (Some("/api/v1/images/p1?v=2"), &None), "bez podpisu");
        assert_eq!((t.zanre.join("+"), t.zamknuty), ("Dráma+Krimi".into(), true));
        let mut z = ZoznamTitulov::novy("a");
        let filmy = Zapnute { filmy: true, serialy: false };
        let mut raz = Some(s);
        z.krok(T0, filmy, &mut |_| Ok(raz.take().unwrap()));
        let text = z.text();
        assert!(!text.contains("tajne"), "{text}");
        let mut z = ZoznamTitulov::z_textu(&text, "a").unwrap();
        let t = z.tituly(false)[0].clone();
        assert_eq!((t.nazov.as_str(), t.hodnotenie, t.odznaky.len()), ("Lipa v poli", Some(7.5), 2));
        assert_eq!((t.pouzivatel.pozicia_ms, t.pouzivatel.priebeh), (Some(60_000), Some(0.25)));
        assert!(t.pouzivatel.oblubene && t.pouzivatel.zacate && !t.pouzivatel.pozrete);
        z.zmen(&mut |t| t.pouzivatel = UdajePouzivatela { pozrete: true, ..Default::default() });
        let z = ZoznamTitulov::z_textu(&z.text(), "a").unwrap();
        assert!(z.tituly(false)[0].pouzivatel.pozrete && !z.tituly(false)[0].pouzivatel.oblubene);
    }

    #[test]
    fn novinky_idu_dopredu() {
        let mut s = Server::novy(120, 60);
        let mut z = ZoznamTitulov::novy("a");
        s.bez(&mut z, T0, T0 + 600, OBE);
        assert!(z.vezmi_posunute().is_empty(), "prvé načítanie nie sú novinky");
        let prve = |z: &ZoznamTitulov, serial| z.tituly(serial)[0].id.clone();
        // seriál s novým dielom a nový film
        s.tituly.retain(|t| t.0 != "s40");
        s.tituly.splice(0..0, [("s40".to_string(), true), ("novy".to_string(), false)]);
        s.bez(&mut z, T0 + DEN_S + 60, T0 + DEN_S + 600, OBE);
        assert_eq!((prve(&z, false), prve(&z, true)), ("novy".into(), "s40".into()));
        assert_eq!((z.pocet(false), z.pocet(true)), (121, 60));
        assert_eq!(z.vezmi_posunute(), ["novy", "s40"]);
        s.bez(&mut z, T0 + 2 * DEN_S + 120, T0 + 2 * DEN_S + 600, OBE);
        assert!(z.vezmi_posunute().is_empty());
    }

    /// Zoznam z verzie programu, ktorá mala len značky.
    #[test]
    fn stary_zoznam_plati_kym_nie_je_novy() {
        let stary = format!(
            "orchidea-tituly-1\ta\nd\t{}\t7\t0\t0\nt\t0\tf0\t2001\t\t\tTitul f0\t\nt\t1\ts0\t2001\t\t\tTitul s0\t\ns\t0\t{T0}\t{T0}\t0\ns\t1\t{T0}\t{T0}\t0\n",
            T0.div_euclid(DEN_S)
        );
        let mut z = ZoznamTitulov::z_textu(&stary, "a").unwrap();
        assert_eq!((z.pocet(false), z.pocet(true), z.nacitava(OBE)), (1, 1, true));
        let mut s = Server::novy(450, 30);
        s.bez(&mut z, T0, T0 + 600, OBE);
        assert_eq!((s.poziadavky.len(), z.pocet(false), z.pocet(true)), (3 + 1, 450, 30));
    }

    /// Server, ktorý dáva stále nový kurzor: raz nič, raz tú istú stranu, raz len chystané tituly.
    #[test]
    fn nekonecny_kurzor() {
        let strana = |tituly: usize, poslanych: usize| {
            let t = |i| TitulServera { id: format!("t{i}"), nazov: "N".into(), ..Default::default() };
            StranaTitulov { tituly: (0..tituly).map(t).collect(), poslanych, dalsi_kurzor: None }
        };
        let filmy = Zapnute { filmy: true, serialy: false };
        for (tituly, poslanych, prvy_den, spolu, filmov) in
            [(0, 0, 1, 5, 0), (200, 200, 2, 6, 200), (0, 200, 200, 250 + 3, 0)]
        {
            let mut z = ZoznamTitulov::novy("a");
            let (mut teraz, mut n, mut v_prvy_den) = (T0 / DEN_S * DEN_S, 0, 0);
            let koniec = teraz + 5 * DEN_S;
            while teraz < koniec {
                z.krok(teraz, filmy, &mut |_| {
                    n += 1;
                    Ok(StranaTitulov { dalsi_kurzor: Some(format!("k{n}")), ..strana(tituly, poslanych) })
                });
                if teraz < koniec - 4 * DEN_S {
                    v_prvy_den = n;
                }
                teraz += z.budenie(teraz, filmy).unwrap().as_secs().max(1) as i64;
            }
            assert_eq!((v_prvy_den, n, z.pocet(false)), (prvy_den, spolu, filmov), "{tituly} {poslanych}");
            assert!(!z.nacitava(filmy), "prvé načítanie skončí");
        }
    }

    /// Hodiny počítača boli v budúcnosti a potom sa opravili: zoznam sa obnovuje ďalej.
    #[test]
    fn hodiny_v_buducnosti() {
        let mut s = Server::novy(300, 0);
        let filmy = Zapnute { filmy: true, serialy: false };
        let buducnost = T0 + 4 * 365 * DEN_S;
        let mut z = ZoznamTitulov::novy("a");
        s.bez(&mut z, buducnost, buducnost + 60, filmy);
        s.chyba = Some(503);
        s.bez(&mut z, buducnost + DEN_S, buducnost + DEN_S + 600, filmy);
        s.chyba = None;
        let mut z = ZoznamTitulov::z_textu(&z.text(), "a").unwrap();
        assert!(z.budenie(T0, filmy).unwrap() > Duration::from_secs(300 * 86_400));
        z.oprav_hodiny(T0);
        assert!(z.budenie(T0, filmy).unwrap() <= Duration::from_secs(DEN_S as u64));
        s.poziadavky.clear();
        s.bez(&mut z, T0, T0 + 2 * DEN_S, filmy);
        assert!((1..=2).contains(&s.poziadavky.len()), "{}", s.poziadavky.len());
        // strop dňa sa posunutím hodín späť neobíde
        (z.den, z.poslane) = (T0.div_euclid(DEN_S) + 1, NAJVIAC_ZA_DEN);
        z.oprav_hodiny(T0);
        assert!(matches!(z.krok(T0, filmy, &mut |_| panic!("nad strop")), Krok::Nic));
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
