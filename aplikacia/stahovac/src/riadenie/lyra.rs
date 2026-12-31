//! **Karta LÝRA pre nové rozhranie:** hudba v počítači, rad skladieb, obľúbené, zoznamy a rádiá. Tvar odpovedí je
//! v `pc/rozhranie/src/program/most.ts` (`Ly…`), príkazy opisuje `docs/lyra-windows.md`.
//!
//! - Knižnica je celá v pamäti ([`crate::hudba`]); prezeranie, hľadanie ani radenie na disk nesiahajú a nečakajú.
//! - Ktoré skladby prehrať alebo zaradiť, hovorí stránka jedným výberom (`LyVyber`), nie tisíckami kľúčov.
//! - Rad drží program: prehrávač si ďalšiu skladbu vypýta odkazom `{"druh":"rad"}` ([`Riadenie::lyra_na_prehratie`]),
//!   preto hrá, aj keď je na obrazovke niečo iné.
//! - Názvy, mená, cesty a adresy idú len na obrazovku, nikdy do hlásení ani do denníka.

mod hra;
mod radia;
mod tvar;

use super::most::obj;
use super::{Riadenie, ZiadostOkna};
use crate::hudba::kniznica::{Kniznica, Radenie, RadenieAlbumov};
use crate::hudba::moje::Moje;
use crate::hudba::obaly::Tvar;
use crate::hudba::rad::{Kam, Opakovat, Polozka, RadSkladieb};
use crate::hudba::radio::{Overenie, uprav_adresu};
use orchidea_media::json::Json;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tvar::{Vypis, cislo, citaj_kluc, kluc, strana};

/// Najviac položiek v jednej odpovedi.
const NAJVIAC_NARAZ: usize = 200;
const PREDVOLENE_NARAZ: usize = 100;
/// Najviac kľúčov, ktoré stránka pošle naraz.
const NAJVIAC_KLUCOV: usize = 500;
const DALSICH_ALBUMOV: usize = 60;

type Vysledok = Result<Json, String>;

/// Názov skladby, ktorý práve hrajúce rádio poslalo; píše ho vlákno sťahovania.
type NazovRadia = Arc<Mutex<Option<String>>>;

/// Čo si riadenie o karte pamätá.
pub(super) struct KartaLyry {
    moje: Moje,
    rad: RadSkladieb,
    overenie: Overenie,
    /// hotový výber pre knižnicu s týmto číslom; ďalšie strany z neho len berú
    vyber: Option<(u64, String, Vec<usize>)>,
    /// rádio, ktoré je v prehrávači, a čo v ňom hrá
    hra_radio: Option<(String, Option<String>)>,
    nazov_radia: NazovRadia,
    /// v prehrávači je skladba z radu
    hra_skladba: bool,
    /// čo hrá a čo má hrať potom, a číslo, ktoré sa s tým mení ([`Platnost`])
    potom: (Option<u64>, Option<u64>),
    platnost: Arc<AtomicU64>,
    /// nameraný tón A v desatinách Hz, 0 = ešte nie je
    ton_a: Arc<AtomicU32>,
    ukazany_ton: u32,
}

impl KartaLyry {
    pub(super) fn nova(priecinok: &Path, zobud: Arc<dyn Fn() + Send + Sync>) -> KartaLyry {
        KartaLyry {
            moje: Moje::nacitaj(priecinok),
            rad: RadSkladieb::default(),
            overenie: Overenie::nove(zobud),
            vyber: None,
            hra_radio: None,
            nazov_radia: NazovRadia::default(),
            hra_skladba: false,
            potom: (None, None),
            platnost: Arc::default(),
            ton_a: Arc::default(),
            ukazany_ton: 0,
        }
    }

    /// Rad sa mohol zmeniť. Keď má po hrajúcej skladbe hrať niečo iné ako doteraz, pripravené prestane platiť hneď tu,
    /// nie až keď sa to prehrávač dozvie. `true` = zmenilo sa.
    fn obnov_potom(&mut self) -> bool {
        let teraz = (self.rad.hrajuca().map(|p| p.k), self.rad.potom().map(|p| p.k));
        if teraz == self.potom {
            return false;
        }
        self.potom = teraz;
        self.platnost.fetch_add(1, Ordering::SeqCst);
        true
    }

    /// Prevezme názov skladby z rádia a nameraný tón; `true` = zmenili sa.
    fn obnov_nazov(&mut self) -> bool {
        let ton = self.ton_a.load(Ordering::Relaxed);
        let zmena = std::mem::replace(&mut self.ukazany_ton, ton) != ton;
        self.obnov_nazov_radia() || zmena
    }

    fn obnov_nazov_radia(&mut self) -> bool {
        let Some((_, nazov)) = &mut self.hra_radio else { return false };
        let novy = self.nazov_radia.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let zmena = *nazov != novy;
        *nazov = novy;
        zmena
    }
}

fn text(j: &Json, k: &str) -> String {
    j.kluc(k).and_then(Json::text).unwrap_or_default()
}

fn texty(j: &Json, k: &str) -> Vec<String> {
    let v = j.kluc(k).map(Json::prvky).unwrap_or_default();
    v.into_iter().filter_map(Json::neprazdny_text).take(NAJVIAC_KLUCOV).collect()
}

fn cele(j: &Json, k: &str) -> Option<usize> {
    j.kluc(k).and_then(Json::cele).and_then(|x| usize::try_from(x).ok())
}

fn ano(j: &Json, k: &str) -> Option<bool> {
    j.kluc(k).and_then(Json::logicka)
}

fn rozsah(j: &Json) -> (usize, usize) {
    (cele(j, "od").unwrap_or(0), cele(j, "pocet").unwrap_or(PREDVOLENE_NARAZ).min(NAJVIAC_NARAZ))
}

/// Názov od človeka; dlhý sa skráti.
fn nazov(j: &Json, chyba: &str) -> Result<String, String> {
    let t: String = text(j, "nazov").trim().chars().filter(|c| !c.is_control()).take(120).collect();
    if t.is_empty() { Err(chyba.into()) } else { Ok(t) }
}

/// Radenie s pomlčkou na konci je naopak.
fn smer(t: &str) -> (&str, bool) {
    t.strip_suffix('-').map_or((t, false), |z| (z, true))
}

fn citaj_radenie(t: &str) -> Result<Option<(Radenie, bool)>, String> {
    let (r, naopak) = smer(t);
    Ok(Some((
        match r {
            "" => return Ok(None),
            "nazov" => Radenie::Nazov,
            "interpret" => Radenie::Interpret,
            "album" => Radenie::Album,
            "dlzka" => Radenie::Dlzka,
            "pridane" => Radenie::Pridane,
            _ => return Err("neznáme radenie".into()),
        },
        naopak,
    )))
}

const NIE_JE_V_KNIZNICI: &str = "V knižnici to už nie je.";

impl Riadenie {
    /// Zmenilo sa v hudbe alebo v rádiu niečo, čo je vidieť?
    pub(super) fn zmena_lyry(&mut self) -> bool {
        // obe treba prevziať, preto bez skráteného vyhodnotenia
        self.hudba.vezmi_zmenu() | self.karta_lyry.obnov_nazov()
    }

    /// Priečinok s hudbou vybraný v okne.
    pub fn vybrana_hudba(&mut self, p: std::path::PathBuf) {
        match self.hudba.pridaj_priecinok(p) {
            Ok(()) => self.uloz_priecinky_hudby(),
            Err(e) => self.hlas(e),
        }
        self.zmena = true;
    }

    fn uloz_priecinky_hudby(&mut self) {
        self.nastavenia.hudba = self.hudba.korene().to_vec();
        self.uloz_nastavenia();
    }

    fn uloz_moje(&mut self) {
        if let Err(e) = self.karta_lyry.moje.uloz() {
            self.hlas(format!("Zmena sa nepodarila uložiť ({}).", e.kind()));
        }
        self.zmena = true;
    }

    pub(super) fn prikaz_lyry(&mut self, prikaz: &str, j: &Json) -> Vysledok {
        let prezera =
            matches!(prikaz, "ly_kniznica" | "ly_albumy" | "ly_interpreti" | "ly_skladby" | "ly_hladaj");
        // kto počúva len rádio, knižnicu nepotrebuje
        let bez_kniznice =
            prikaz.starts_with("ly_radi") || matches!(prikaz, "ly_hra" | "ly_zvuk" | "ly_vizualizer");
        if prezera || !bez_kniznice {
            self.hudba.treba(prezera);
        }
        let v = self.vykonaj_lyry(prikaz, j);
        if self.karta_lyry.obnov_potom() && self.karta_lyry.hra_skladba && self.ziadost.is_none() {
            self.ziadost = Some(ZiadostOkna::ZmenaRadu);
        }
        v
    }

    fn vykonaj_lyry(&mut self, prikaz: &str, j: &Json) -> Vysledok {
        match prikaz {
            "ly_kniznica" => Ok(self.lyra_kniznica()),
            "ly_priecinok" => self.lyra_priecinok(j),
            "ly_albumy" => self.lyra_albumy(j),
            "ly_album" => self.lyra_album(j),
            "ly_interpreti" => Ok(self.lyra_interpreti(j)),
            "ly_interpret" => self.lyra_interpret(j),
            "ly_skladby" => self.lyra_skladby(j),
            "ly_hladaj" => Ok(self.lyra_hladaj(j)),
            "ly_obaly" => Ok(self.lyra_obaly(j)),
            "ly_prehrat" => self.lyra_prehrat(j),
            "ly_zarad" => self.lyra_zarad(j),
            "ly_rad" => Ok(self.lyra_rad(j)),
            "ly_rad_uprav" => self.lyra_rad_uprav(j),
            "ly_hra" => Ok(self.lyra_hra()),
            "ly_oblub" => self.lyra_oblub(&text(j, "kluc"), ano(j, "ano").unwrap_or(true)),
            "ly_oblubene" => Ok(self.lyra_oblubene()),
            "ly_naposledy_vymaz" => {
                self.karta_lyry.moje.naposledy.clear();
                self.uloz_moje();
                Ok(Json::Null)
            }
            "ly_zoznamy" => {
                let k = self.hudba.kniznica().0;
                let v = Vypis::novy(&k, &self.karta_lyry.moje);
                Ok(Json::Pole(self.karta_lyry.moje.zoznamy.iter().map(|z| v.zoznam(z)).collect()))
            }
            "ly_zoznam_uprav" => self.lyra_zoznam_uprav(j),
            "ly_radia" => Ok(self.karta_lyry.radia_json()),
            "ly_radio_pridaj" => self.lyra_radio_pridaj(j),
            "ly_radio_uprav" => self.lyra_radio_uprav(j),
            "ly_zvuk" => Ok(self.lyra_zvuk(j)),
            // hodnoty posiela prehrávač udalosťou `vizualizer`
            "ly_vizualizer" => {
                self.ziadost = Some(ZiadostOkna::Vizualizer(ano(j, "ano").unwrap_or(true)));
                Ok(Json::Null)
            }
            _ => Err("neznámy príkaz".into()),
        }
    }

    // ---------------------------------------------------------------------------------------- knižnica

    fn lyra_kniznica(&self) -> Json {
        let (k, s) = (self.hudba.kniznica().0, self.hudba.stav());
        let korene = self.hudba.korene();
        let stav = match (korene.is_empty(), s.cita) {
            (true, _) => "bez",
            (_, true) => "cita",
            _ => "hotova",
        };
        let priebeh = || {
            let celkom = s.celkom.map_or(Json::Null, cislo);
            obj(vec![("hotovo", cislo(s.hotovo)), ("celkom", celkom)])
        };
        let priecinky = korene.iter().enumerate().map(|(i, c)| {
            let p = s.priecinky.get(i).copied().unwrap_or_default();
            let slovo = match (p.nedostupny, p.cita) {
                (true, _) => "chyba",
                (_, true) => "cita",
                _ => "hotovy",
            };
            let (skladieb, albumov) = k.v_priecinku(c);
            obj(vec![
                ("id", id_priecinka(c).into()),
                ("nazov", nazov_priecinka(c).into()),
                ("cesta", c.to_string_lossy().into_owned().into()),
                ("stav", slovo.into()),
                ("skladieb", cislo(skladieb)),
                ("albumov", cislo(albumov)),
            ])
        });
        let zanre = k.zanre.iter();
        let zanre = zanre.map(|(n, p)| obj(vec![("nazov", n.as_str().into()), ("albumov", cislo(*p))]));
        obj(vec![
            ("stav", stav.into()),
            ("nacitava", (stav == "cita").into()),
            ("skladieb", cislo(k.skladby.len())),
            ("albumov", cislo(k.albumy.len())),
            ("interpretov", cislo(k.s_albumami())),
            ("trvanie_s", k.trvanie_s.into()),
            ("priebeh", if stav == "cita" { priebeh() } else { Json::Null }),
            ("preskocenych", cislo(s.preskocenych)),
            ("priecinky", Json::Pole(priecinky.collect())),
            ("zanre", Json::Pole(zanre.collect())),
        ])
    }

    fn lyra_priecinok(&mut self, j: &Json) -> Vysledok {
        match text(j, "urob").as_str() {
            "vyber" => {
                let zaciatok = self.hudba.korene().last().cloned().unwrap_or_default();
                self.ziadost = Some(ZiadostOkna::VyberHudbu(zaciatok));
            }
            "odober" => {
                let id = text(j, "id");
                let i = self.hudba.korene().iter().position(|k| id_priecinka(k) == id);
                self.hudba.odober_priecinok(i.ok_or("Priečinok už v knižnici nie je.")?);
                self.uloz_priecinky_hudby();
            }
            "precitaj" => self.hudba.skontroluj(),
            _ => return Err("neznámy úkon".into()),
        }
        Ok(Json::Null)
    }

    fn lyra_albumy(&self, j: &Json) -> Vysledok {
        let radenie = text(j, "radenie");
        let (r, naopak) = smer(&radenie);
        let r = match r {
            "" | "pridane" => RadenieAlbumov::Pridane,
            "nazov" => RadenieAlbumov::Nazov,
            "interpret" => RadenieAlbumov::Interpret,
            "rok" => RadenieAlbumov::Rok,
            _ => return Err("neznáme radenie".into()),
        };
        let k = self.hudba.kniznica().0;
        let v = k.vyber_albumy(&texty(j, "zanre"), &text(j, "hladat"), r, naopak);
        let vypis = Vypis::novy(&k, &self.karta_lyry.moje);
        let p = k.pismena_albumov(&v, r);
        Ok(obj(strana(self.hudba.stav().cita, &v, rozsah(j), p, |i| vypis.album(i))))
    }

    fn lyra_album(&self, j: &Json) -> Vysledok {
        let k = self.hudba.kniznica().0;
        let i = citaj_kluc(&text(j, "kluc"), 'a').and_then(|id| k.album(id)).ok_or(NIE_JE_V_KNIZNICI)?;
        let (a, vypis) = (&k.albumy[i], Vypis::novy(&k, &self.karta_lyry.moje));
        let dalsie = a.interpret.map(|x| k.interpreti[x].albumy.as_slice()).unwrap_or_default();
        let dalsie = dalsie.iter().filter(|x| **x != i).take(DALSICH_ALBUMOV).map(|x| vypis.album(*x));
        let mut v = vypis.polia_albumu(i);
        v.extend([
            (
                "skladby",
                Json::Pole(a.skladby.clone().take(NAJVIAC_NARAZ).map(|s| vypis.skladba(s)).collect()),
            ),
            ("disky", a.disky.into()),
            ("dalsie", Json::Pole(dalsie.collect())),
        ]);
        Ok(obj(v))
    }

    fn lyra_interpreti(&self, j: &Json) -> Json {
        let k = self.hudba.kniznica().0;
        let v = k.vyber_interpretov(&text(j, "hladat"));
        let vypis = Vypis::novy(&k, &self.karta_lyry.moje);
        let p = Kniznica::pismena(v.iter().map(|i| k.interpreti[*i].pismeno));
        obj(strana(self.hudba.stav().cita, &v, rozsah(j), Some(p), |i| vypis.interpret(i)))
    }

    fn lyra_interpret(&self, j: &Json) -> Vysledok {
        let k = self.hudba.kniznica().0;
        let i = citaj_kluc(&text(j, "kluc"), 'i').and_then(|id| k.interpret(id)).ok_or(NIE_JE_V_KNIZNICI)?;
        let vypis = Vypis::novy(&k, &self.karta_lyry.moje);
        let mut v = vypis.polia_interpreta(i);
        v.push(("albumy", Json::Pole(k.interpreti[i].albumy.iter().map(|a| vypis.album(*a)).collect())));
        Ok(obj(v))
    }

    /// Skladby podľa výberu stránky (`LyVyber`), poradie v knižnici.
    fn vyber_lyry(&mut self, k: &Kniznica, verzia: u64, co: &Json) -> Result<Vec<usize>, String> {
        let radenie = citaj_radenie(&text(co, "radenie"))?;
        let druh = text(co, "druh");
        let id = |druh: char| citaj_kluc(&text(co, "kluc"), druh);
        // tieto sa menia len s knižnicou, ďalšie strany sa preto berú z hotového
        let staly = matches!(druh.as_str(), "skladby" | "album" | "interpret");
        let podpis = co.zapis();
        if let Some(v) = self.karta_lyry.vyber.as_ref().filter(|v| staly && v.0 == verzia && v.1 == podpis) {
            return Ok(v.2.clone());
        }
        let moje = &self.karta_lyry.moje;
        let zname = |v: &[u64]| v.iter().filter_map(|s| k.skladba(*s)).collect::<Vec<usize>>();
        let mut v: Vec<usize> = match druh.as_str() {
            "skladby" => match text(co, "hladat").trim() {
                "" => (0..k.skladby.len()).collect(),
                h => k.hladaj_skladby(h),
            },
            "album" => {
                k.albumy[id('a').and_then(|a| k.album(a)).ok_or(NIE_JE_V_KNIZNICI)?].skladby.clone().collect()
            }
            "interpret" => {
                k.interpreti[id('i').and_then(|a| k.interpret(a)).ok_or(NIE_JE_V_KNIZNICI)?].skladby.clone()
            }
            "zoznam" => zname(&id('z').and_then(|z| moje.zoznam(z)).ok_or("Zoznam už nie je.")?.skladby),
            "oblubene" => zname(&moje.skladby),
            "naposledy" => zname(&moje.naposledy),
            "rad" => {
                let mut bolo = HashSet::new();
                let v = self.karta_lyry.rad.polozky().iter().map(|p| p.skladba).filter(|s| bolo.insert(*s));
                zname(&v.collect::<Vec<_>>())
            }
            "nahodny_album" => {
                let v = k.vyber_albumy(&texty(co, "zanre"), "", RadenieAlbumov::Nazov, false);
                if v.is_empty() {
                    return Err("Taký album v knižnici nie je.".into());
                }
                k.albumy[v[self.karta_lyry.rad.nahodne_z(v.len())]].skladby.clone().collect()
            }
            "kluce" => {
                zname(&texty(co, "kluce").iter().filter_map(|x| citaj_kluc(x, 's')).collect::<Vec<_>>())
            }
            _ => return Err("neznámy výber skladieb".into()),
        };
        if let Some((r, naopak)) = radenie {
            k.zorad(&mut v, r, naopak);
        }
        if staly {
            self.karta_lyry.vyber = Some((verzia, podpis, v.clone()));
        }
        Ok(v)
    }

    fn lyra_skladby(&mut self, j: &Json) -> Vysledok {
        let (k, verzia) = self.hudba.kniznica();
        let co = j.kluc("co").ok_or("chýba výber skladieb")?;
        let v = self.vyber_lyry(&k, verzia, co)?;
        let pismena = citaj_radenie(&text(co, "radenie"))?.and_then(|(r, _)| k.pismena_skladieb(&v, r));
        let vypis = Vypis::novy(&k, &self.karta_lyry.moje);
        let mut o = strana(self.hudba.stav().cita, &v, rozsah(j), pismena, |i| vypis.skladba(i));
        o.push(("trvanie_s", k.trvanie(v).into()));
        Ok(obj(o))
    }

    fn lyra_hladaj(&self, j: &Json) -> Json {
        let k = self.hudba.kniznica().0;
        let (h, cita) = (text(j, "hladat"), self.hudba.stav().cita);
        let rozsah = (0, cele(j, "pocet").unwrap_or(24).min(NAJVIAC_NARAZ));
        let vypis = Vypis::novy(&k, &self.karta_lyry.moje);
        let prazdne = h.trim().is_empty();
        let ak = |v: Vec<usize>| if prazdne { Vec::new() } else { v };
        let interpreti = ak(k.vyber_interpretov(&h));
        let albumy = ak(k.vyber_albumy(&[], &h, RadenieAlbumov::Nazov, false));
        let skladby = k.hladaj_skladby(&h);
        let radia = self.karta_lyry.hladaj_radia(&h);
        let poradia: Vec<usize> = (0..radia.len()).collect();
        let mut s = strana(cita, &skladby, rozsah, None, |i| vypis.skladba(i));
        s.push(("trvanie_s", k.trvanie(skladby).into()));
        obj(vec![
            ("nacitava", cita.into()),
            ("interpreti", obj(strana(cita, &interpreti, rozsah, None, |i| vypis.interpret(i)))),
            ("albumy", obj(strana(cita, &albumy, rozsah, None, |i| vypis.album(i)))),
            ("skladby", obj(s)),
            ("radia", obj(strana(false, &poradia, rozsah, None, |i| self.karta_lyry.radio_json(&radia[i])))),
        ])
    }

    /// Obaly toho, čo je vidieť. Nahradia predošlý zoznam, takže čo už nevidno, sa nerobí.
    fn lyra_obaly(&mut self, j: &Json) -> Json {
        let k = self.hudba.kniznica().0;
        let album = |x: &str| match x.chars().next()? {
            's' => k.skladba(citaj_kluc(x, 's')?).map(|i| k.skladby[i].album),
            _ => k.album(citaj_kluc(x, 'a')?),
        };
        let v = texty(j, "kluce").into_iter().filter_map(|x| album(&x).map(|a| (x, a))).collect();
        let tvar = if text(j, "tvar") == "velky" { Tvar::Velky } else { Tvar::Obal };
        let hotove = self.hudba.obaly(v, tvar).into_iter();
        Json::Objekt(hotove.filter_map(|(k, b)| Some((k, super::most::adresa_obrazka(&b)?.into()))).collect())
    }

    // ---------------------------------------------------------------------------------------- rad

    fn lyra_prehrat(&mut self, j: &Json) -> Vysledok {
        let (k, verzia) = self.hudba.kniznica();
        let co = j.kluc("co").ok_or("chýba výber skladieb")?;
        let v = self.vyber_lyry(&k, verzia, co)?;
        let id = |i: usize| k.skladby[i].id();
        // zoznam sa mohol od nakreslenia zmeniť: rozhoduje skladba, na ktorú človek klikol
        let chcena = citaj_kluc(&text(j, "kluc"), 's');
        let od = cele(j, "od").filter(|i| v.get(*i).is_some_and(|s| chcena.is_none_or(|c| id(*s) == c)));
        let od = od.or_else(|| v.iter().position(|s| Some(id(*s)) == chcena));
        let skladby: Vec<u64> = v.into_iter().map(id).collect();
        let p = self.karta_lyry.rad.hraj(&skladby, od, ano(j, "nahodne")).ok_or("Nie je čo prehrať.")?;
        self.pusti_skladbu(p);
        Ok(Json::Null)
    }

    /// Povie prehrávaču, aby začal; dielo si vypýta cez [`Riadenie::lyra_na_prehratie`].
    fn pusti_skladbu(&mut self, p: Polozka) {
        let co = obj(vec![("druh", "skladba".into()), ("kluc", kluc('s', p.skladba).into())]);
        self.ziadost = Some(ZiadostOkna::Prehraj(co.zapis()));
        self.zmena = true;
    }

    fn lyra_zarad(&mut self, j: &Json) -> Vysledok {
        let (k, verzia) = self.hudba.kniznica();
        let v = self.vyber_lyry(&k, verzia, j.kluc("co").ok_or("chýba výber skladieb")?)?;
        let kam = match text(j, "kam").as_str() {
            "dalsie" => Kam::Dalsie,
            "" | "koniec" => Kam::Koniec,
            _ => return Err("neznáme miesto v rade".into()),
        };
        let v: Vec<u64> = v.into_iter().map(|i| k.skladby[i].id()).collect();
        if let Some(p) = self.karta_lyry.rad.zarad(&v, kam) {
            self.pusti_skladbu(p);
        }
        self.zmena = true;
        Ok(obj(vec![("pridanych", cislo(v.len()))]))
    }

    fn lyra_rad(&self, j: &Json) -> Json {
        let k = self.hudba.kniznica().0;
        let r = &self.karta_lyry.rad;
        let vypis = Vypis::novy(&k, &self.karta_lyry.moje);
        let teraz = r.teraz();
        let od = cele(j, "od").unwrap_or_else(|| teraz.unwrap_or(0).saturating_sub(1));
        let pocet = rozsah(j).1;
        let zostava = r.polozky().iter().skip(teraz.unwrap_or(0)).filter_map(|p| k.skladba(p.skladba));
        obj(vec![
            ("celkom", cislo(r.polozky().len())),
            ("teraz", teraz.map_or(Json::Null, cislo)),
            ("k", r.hrajuca().map_or(Json::Null, |p| p.k.into())),
            ("zostava_s", k.trvanie(zostava).into()),
            ("nahodne", r.nahodne().into()),
            ("opakovat", slovo_opakovania(r.opakovat).into()),
            ("od", cislo(od)),
            (
                "polozky",
                Json::Pole(r.polozky().iter().skip(od).take(pocet).map(|p| vypis.polozka_radu(*p)).collect()),
            ),
        ])
    }

    fn lyra_rad_uprav(&mut self, j: &Json) -> Vysledok {
        const NIE_JE: &str = "V rade to už nie je.";
        let k = j.kluc("k").and_then(Json::cele).unwrap_or(0);
        let r = &mut self.karta_lyry.rad;
        match text(j, "urob").as_str() {
            "pusti" => {
                let p = r.pusti(k).ok_or(NIE_JE)?;
                self.pusti_skladbu(p);
            }
            "presun" => {
                if !r.presun(k, cele(j, "na").ok_or("chýba nové miesto")?) {
                    return Err(NIE_JE.into());
                }
            }
            "odober" if r.hrajuca().is_some_and(|p| p.k == k) => {
                return Err("Skladba, ktorá hrá, sa z radu odobrať nedá.".into());
            }
            "odober" => {
                if !r.odober(k) {
                    return Err(NIE_JE.into());
                }
            }
            "vyprazdni" => r.vyprazdni(),
            "nahodne" => r.nastav_nahodne(ano(j, "ano").unwrap_or(true)),
            "opakovat" => {
                r.opakovat = match text(j, "ako").as_str() {
                    "nie" => Opakovat::Nie,
                    "vsetko" => Opakovat::Vsetko,
                    "jednu" => Opakovat::Jednu,
                    _ => return Err("neznáme opakovanie".into()),
                }
            }
            _ => return Err("neznámy úkon".into()),
        }
        self.zmena = true;
        Ok(Json::Null)
    }

    fn lyra_hra(&self) -> Json {
        let k = self.hudba.kniznica().0;
        let (karta, vypis) = (&self.karta_lyry, Vypis::novy(&k, &self.karta_lyry.moje));
        let r = &karta.rad;
        let skladba = r.hrajuca().filter(|_| karta.hra_skladba).map(|p| vypis.polozka_radu(p));
        let radio = karta.hra_radio.as_ref().and_then(|h| karta.radio(&h.0)).map(|x| karta.radio_json(&x));
        obj(vec![
            ("skladba", skladba.unwrap_or(Json::Null)),
            ("radio", radio.unwrap_or(Json::Null)),
            ("poradie", r.teraz().map_or(Json::Null, |i| cislo(i + 1))),
            ("celkom", cislo(r.polozky().len())),
            ("nahodne", r.nahodne().into()),
            ("opakovat", slovo_opakovania(r.opakovat).into()),
            // meria sa v prehrávači
            (
                "ton_a",
                match karta.ukazany_ton {
                    0 => Json::Null,
                    t => Json::Cislo(format!("{}.{}", t / 10, t % 10)),
                },
            ),
        ])
    }

    // ---------------------------------------------------------------------------------------- moje

    fn lyra_oblub(&mut self, x: &str, ano: bool) -> Vysledok {
        let k = self.hudba.kniznica().0;
        let karta = &mut self.karta_lyry;
        match x.chars().next() {
            Some('s') => {
                let id = citaj_kluc(x, 's').filter(|id| !ano || k.skladba(*id).is_some());
                karta.moje.oblub_skladbu(id.ok_or(NIE_JE_V_KNIZNICI)?, ano);
            }
            Some('a') => {
                let a = citaj_kluc(x, 'a').and_then(|id| k.album(id)).ok_or(NIE_JE_V_KNIZNICI)?;
                karta.moje.oblub_album(&k, a, ano);
            }
            Some('r') => {
                let id = karta.radio(&x[1..]).map(|r| r.id()).ok_or("Rádio už v zozname nie je.")?;
                karta.moje.oblub_radio(&id, ano);
            }
            _ => return Err(NIE_JE_V_KNIZNICI.into()),
        }
        self.uloz_moje();
        Ok(Json::Null)
    }

    fn lyra_oblubene(&self) -> Json {
        let k = self.hudba.kniznica().0;
        let (karta, vypis) = (&self.karta_lyry, Vypis::novy(&k, &self.karta_lyry.moje));
        let radia = karta.moje.radia.iter().filter_map(|r| karta.radio(r)).map(|r| karta.radio_json(&r));
        let albumy = karta.moje.oblubene_albumy(&k).into_iter().map(|a| vypis.album(a));
        obj(vec![
            ("radia", Json::Pole(radia.collect())),
            ("albumy", Json::Pole(albumy.collect())),
            ("skladieb", cislo(karta.moje.skladby.iter().filter(|s| k.skladba(**s).is_some()).count())),
        ])
    }

    fn lyra_zoznam_uprav(&mut self, j: &Json) -> Vysledok {
        const NIE_JE: &str = "Zoznam už nie je.";
        let (k, verzia) = self.hudba.kniznica();
        let id = citaj_kluc(&text(j, "kluc"), 'z').unwrap_or(0);
        let skladba = || citaj_kluc(&text(j, "skladba"), 's').ok_or(NIE_JE_V_KNIZNICI);
        let bez_nazvu = "Zadaj názov zoznamu.";
        let skladby = match j.kluc("co").filter(|c| c.kluc("druh").is_some()) {
            Some(co) => self.vyber_lyry(&k, verzia, co)?.into_iter().map(|i| k.skladby[i].id()).collect(),
            None => Vec::new(),
        };
        let moje = &mut self.karta_lyry.moje;
        let (id, pridanych) = match text(j, "urob").as_str() {
            "novy" => {
                let pocet = skladby.iter().collect::<HashSet<_>>().len();
                (moje.novy_zoznam(&nazov(j, bez_nazvu)?, skladby)?, pocet)
            }
            "premenuj" => {
                moje.premenuj(id, &nazov(j, bez_nazvu)?)?;
                (id, 0)
            }
            "pridaj" => (id, moje.zoznam_na_zmenu(id).ok_or(NIE_JE)?.pridaj(&skladby)),
            "zmaz" => {
                moje.zoznamy.retain(|z| z.id != id);
                (0, 0)
            }
            "odober" => {
                moje.zoznam_na_zmenu(id).ok_or(NIE_JE)?.odober(skladba()?);
                (0, 0)
            }
            "presun" => {
                let na = cele(j, "na").ok_or("chýba nové miesto")?;
                moje.zoznam_na_zmenu(id).ok_or(NIE_JE)?.presun(skladba()?, na);
                (0, 0)
            }
            _ => return Err("neznámy úkon".into()),
        };
        let odpoved = moje.zoznam(id).map_or(Json::Null, |z| {
            obj(vec![
                ("kluc", kluc('z', z.id).into()),
                ("nazov", z.nazov.as_str().into()),
                ("pridanych", cislo(pridanych)),
            ])
        });
        self.uloz_moje();
        Ok(odpoved)
    }

    // ---------------------------------------------------------------------------------------- rádiá a zvuk

    fn lyra_radio_pridaj(&mut self, j: &Json) -> Vysledok {
        let nazov = nazov(j, "Zadaj názov rádia.")?;
        let adresa = uprav_adresu(&text(j, "adresa"))?;
        let krajina = match text(j, "krajina").as_str() {
            "Slovensko" => "SK",
            "Česko" => "CZ",
            _ => "",
        };
        if lyra_radia::je_sankcionovana(&nazov, krajina, &adresa) {
            return Err("Toto rádio je na sankčnom zozname Európskej únie, preto ho pridať nejde.".into());
        }
        let karta = &mut self.karta_lyry;
        if karta.moje.vlastne_radia.iter().any(|r| r.adresa == adresa) {
            return Err("Toto rádio už máš pridané.".into());
        }
        let id = karta.moje.pridaj_radio(&nazov, &adresa, krajina);
        karta.overenie.over(id, adresa);
        self.uloz_moje();
        Ok(obj(vec![("kluc", format!("r.{id}").into())]))
    }

    fn lyra_radio_uprav(&mut self, j: &Json) -> Vysledok {
        let kluc = text(j, "kluc");
        let id = kluc.strip_prefix("r.").and_then(|n| n.parse::<u64>().ok());
        let karta = &mut self.karta_lyry;
        let i = id.and_then(|id| karta.moje.vlastne_radia.iter().position(|r| r.id == id));
        let i = i.ok_or("Upraviť sa dá len vlastné rádio.")?;
        let r = &mut karta.moje.vlastne_radia[i];
        match text(j, "urob").as_str() {
            "premenuj" => r.nazov = nazov(j, "Zadaj názov rádia.")?,
            "over" => {
                karta.overenie.over(r.id, r.adresa.clone());
                self.zmena = true;
                return Ok(Json::Null);
            }
            "odober" => {
                karta.overenie.zabudni(r.id);
                karta.moje.vlastne_radia.remove(i);
                karta.moje.oblub_radio(&kluc[1..], false);
            }
            _ => return Err("neznámy úkon".into()),
        }
        self.uloz_moje();
        Ok(Json::Null)
    }

    fn lyra_zvuk(&mut self, j: &Json) -> Json {
        let predtym = self.nastavenia.lyra;
        let n = &mut self.nastavenia.lyra;
        n.vyrovnat = ano(j, "vyrovnat").unwrap_or(n.vyrovnat);
        n.ladenie = ano(j, "ladenie").unwrap_or(n.ladenie);
        n.vizualizer = ano(j, "vizualizer").unwrap_or(n.vizualizer);
        let n = *n;
        if n != predtym {
            self.uloz_nastavenia();
            self.zmena = true;
            if (n.vyrovnat, n.ladenie) != (predtym.vyrovnat, predtym.ladenie) {
                self.ziadost = Some(ZiadostOkna::ZvukHudby(n.vyrovnat, n.ladenie));
            }
        }
        obj(vec![
            ("vyrovnat", n.vyrovnat.into()),
            ("ladenie", n.ladenie.into()),
            ("vizualizer", n.vizualizer.into()),
        ])
    }
}

fn slovo_opakovania(o: Opakovat) -> &'static str {
    match o {
        Opakovat::Nie => "nie",
        Opakovat::Vsetko => "vsetko",
        Opakovat::Jednu => "jednu",
    }
}

fn id_priecinka(c: &Path) -> String {
    format!("p{:x}", lyra_stiahnutie::plan::fnv1a(c.to_string_lossy().as_bytes()))
}

/// Meno na obrazovku: posledné dve časti cesty („Zálohy › CD“), pri celom disku jeho písmeno.
fn nazov_priecinka(c: &Path) -> String {
    let mena = c.components().filter_map(|x| match x {
        std::path::Component::Normal(m) => Some(m.to_string_lossy().into_owned()),
        _ => None,
    });
    let mena: Vec<String> = mena.collect();
    match &mena[..] {
        [] => c.to_string_lossy().into_owned(),
        [.., a, b] => format!("{a} › {b}"),
        [a] => a.clone(),
    }
}
