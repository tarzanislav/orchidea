//! **Karty titulov z TMDB** (vlastník 30. 12. 2026): rok, žánre, krajina, dĺžka, hodnotenie, opis a plagát k tomu, čo
//! čaká na stiahnutie.
//!
//! - Len s kľúčom TMDB z Nastavení. Titul sa nájde rovnako ako pre meno priečinka ([`crate::tmdb::zisti`], výsledok sa
//!   pamätá spoločne), potom ide jedna požiadavka na podrobnosti; tituly sa pýtajú po jednom na pozadí.
//! - Karty sú v `pamat/tmdb-karty.txt` a obnovia sa po mesiaci. Chyba siete sa skúsi znova po desiatich minútach.
//! - Opis je slovenský, inak český, inak anglický. Kľúč ani adresa s ním do pamäte ani denníka nejdú.

use crate::pamat::{riadok_textom, riadok_z_textu, vymen};
use crate::tmdb;
use lyra_stiahnutie::TitulKniznice;
use lyra_stiahnutie::kniznica::DruhTitulu;
use orchidea_media::json::{self, Json};
use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub const SUBOR: &str = "tmdb-karty.txt";
const HLAVICKA: &str = "ORCHIDEA-KARTY 1";
const OBRAZKY: &str = "https://image.tmdb.org/t/p/w342";
const OBNOVA_S: i64 = 30 * 86_400;
const ZNOVA_PO: Duration = Duration::from_secs(600);
const NAJVIAC: usize = 2000;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Karta {
    pub rok: Option<u32>,
    pub zanre: Vec<String>,
    /// kódy krajín výroby (`SK`), prvá je hlavná
    pub krajiny: Vec<String>,
    pub minut: Option<u32>,
    /// 0 až 10
    pub hodnotenie: Option<f64>,
    pub popis: Option<String>,
    /// celá adresa plagátu
    pub plagat: Option<String>,
}

impl Karta {
    /// Čo tejto karte chýba, vezme z druhej.
    pub fn dopln(mut self, z: Karta) -> Karta {
        self.rok = self.rok.or(z.rok);
        self.minut = self.minut.or(z.minut);
        self.hodnotenie = self.hodnotenie.or(z.hodnotenie);
        self.popis = self.popis.or(z.popis);
        self.plagat = self.plagat.or(z.plagat);
        if self.zanre.is_empty() {
            self.zanre = z.zanre;
        }
        if self.krajiny.is_empty() {
            self.krajiny = z.krajiny;
        }
        self
    }
}

/// Prenos jednej požiadavky GET ako v [`tmdb::PrenosTmdb`], z vlákna na pozadí.
pub type Prenos = Arc<dyn Fn(&str, &[(&str, &str)]) -> Result<String, String> + Send + Sync>;

#[derive(Default)]
struct Spolocne {
    token: Option<String>,
    /// `movie:603` → kedy sa zistila a karta
    karty: HashMap<String, (i64, Karta)>,
    /// titul → jeho karta; `None` = TMDB ho nepozná
    tituly: HashMap<String, Option<String>>,
    fronta: VecDeque<(String, TitulKniznice)>,
    neuspechy: HashMap<String, Instant>,
    bezi: bool,
    zmena: bool,
}

pub struct Karty {
    pamat: PathBuf,
    prenos: Prenos,
    hodiny: fn() -> i64,
    zobud: Arc<dyn Fn() + Send + Sync>,
    spolocne: Arc<Mutex<Spolocne>>,
}

impl std::fmt::Debug for Karty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Karty({})", zamkni(&self.spolocne).karty.len())
    }
}

fn zamkni(s: &Mutex<Spolocne>) -> MutexGuard<'_, Spolocne> {
    s.lock().unwrap_or_else(PoisonError::into_inner)
}

fn texty(j: Option<&Json>, z: impl Fn(&Json) -> Option<String>) -> Vec<String> {
    j.map(|v| v.prvky().into_iter().filter_map(z).collect()).unwrap_or_default()
}

/// Podrobnosti titulu (`/movie/{id}`, `/tv/{id}` s prekladmi).
pub fn rozober_kartu(telo: &str, serial: bool) -> Option<Karta> {
    let j = json::rozober(telo.as_bytes()).ok()?;
    j.kluc("id")?.cele().filter(|&i| i > 0)?;
    let text = |k: &str| j.kluc(k).and_then(Json::neprazdny_text);
    let v_jazyku = |jazyk: &str| {
        let preklady = j.kluc("translations")?.kluc("translations")?.prvky();
        let p = preklady
            .into_iter()
            .find(|p| p.kluc("iso_639_1").and_then(Json::text).as_deref() == Some(jazyk))?;
        p.kluc("data")?.kluc("overview").and_then(Json::neprazdny_text)
    };
    let mut krajiny = texty(j.kluc("origin_country"), Json::neprazdny_text);
    if krajiny.is_empty() {
        krajiny =
            texty(j.kluc("production_countries"), |k| k.kluc("iso_3166_1").and_then(Json::neprazdny_text));
    }
    let datum = text(if serial { "first_air_date" } else { "release_date" });
    Some(Karta {
        rok: datum.and_then(|d| d.get(..4)?.parse().ok()),
        zanre: texty(j.kluc("genres"), |z| z.kluc("name").and_then(Json::neprazdny_text)),
        krajiny,
        minut: j.kluc("runtime").and_then(Json::cele).and_then(|m| u32::try_from(m).ok()).filter(|m| *m > 0),
        hodnotenie: j.kluc("vote_average").and_then(Json::desatinne).filter(|h| *h > 0.0 && *h <= 10.0),
        popis: text("overview").or_else(|| v_jazyku("cs")).or_else(|| v_jazyku("en")),
        plagat: text("poster_path").filter(|p| p.starts_with('/')).map(|p| format!("{OBRAZKY}{p}")),
    })
}

fn do_riadka(kluc: &str, kedy: i64, k: &Karta) -> String {
    let cislo = |n: Option<u32>| n.map_or(String::new(), |n| n.to_string());
    riadok_textom(&[
        kluc.into(),
        kedy.to_string(),
        cislo(k.rok),
        k.zanre.join("|"),
        k.krajiny.join("|"),
        cislo(k.minut),
        k.hodnotenie.map_or(String::new(), |h| h.to_string()),
        k.popis.clone().unwrap_or_default(),
        k.plagat.clone().unwrap_or_default(),
    ])
}

fn z_riadka(t: &str) -> Option<(String, (i64, Karta))> {
    let r = riadok_z_textu(t);
    let text = |i: usize| r.get(i).filter(|t| !t.is_empty()).cloned();
    let viac = |i: usize| text(i).map(|t| t.split('|').map(String::from).collect()).unwrap_or_default();
    let karta = Karta {
        rok: text(2).and_then(|x| x.parse().ok()),
        zanre: viac(3),
        krajiny: viac(4),
        minut: text(5).and_then(|x| x.parse().ok()),
        hodnotenie: text(6).and_then(|x| x.parse().ok()),
        popis: text(7),
        plagat: text(8),
    };
    Some((text(0)?, (text(1)?.parse().ok()?, karta)))
}

fn uloz(pamat: &Path, karty: &HashMap<String, (i64, Karta)>) {
    let mut v: Vec<_> = karty.iter().collect();
    v.sort_by_key(|(k, (kedy, _))| (std::cmp::Reverse(*kedy), k.as_str()));
    let mut t = format!("{HLAVICKA}\n");
    v.into_iter().take(NAJVIAC).for_each(|(k, (kedy, karta))| t += &(do_riadka(k, *kedy, karta) + "\n"));
    let _ = std::fs::create_dir_all(pamat);
    let _ = vymen(&pamat.join(SUBOR), &t);
}

impl Karty {
    pub fn nove(
        pamat: &Path,
        token: Option<String>,
        hodiny: fn() -> i64,
        prenos: Prenos,
        zobud: Arc<dyn Fn() + Send + Sync>,
    ) -> Karty {
        let text = std::fs::read_to_string(pamat.join(SUBOR)).unwrap_or_default();
        let karty = text.strip_prefix(HLAVICKA).unwrap_or_default().lines().filter_map(z_riadka).collect();
        let spolocne = Arc::new(Mutex::new(Spolocne { token, karty, ..Spolocne::default() }));
        Karty { pamat: pamat.to_path_buf(), prenos, hodiny, zobud, spolocne }
    }

    pub fn nastav_token(&self, token: Option<String>) {
        let mut s = zamkni(&self.spolocne);
        s.token = token;
        s.neuspechy.clear();
    }

    pub fn vezmi_zmenu(&self) -> bool {
        std::mem::take(&mut zamkni(&self.spolocne).zmena)
    }

    /// Karta titulu, ak ju program už pozná, aj s číslom v TMDB; inak si ju na pozadí vypýta.
    pub fn karta(&self, t: &TitulKniznice) -> Option<(u64, Karta)> {
        if t.druh == DruhTitulu::Relacia {
            return None;
        }
        let kluc = tmdb::kluc_pamate(t);
        let mut s = zamkni(&self.spolocne);
        s.token.as_ref()?;
        let znama = match s.tituly.get(&kluc) {
            Some(k) => {
                let k = k.as_ref()?;
                s.karty
                    .get(k)
                    .and_then(|(kedy, v)| Some((*kedy, k.split_once(':')?.1.parse().ok()?, v.clone())))
            }
            None => None,
        };
        let cerstva = znama.as_ref().is_some_and(|z| (self.hodiny)() - z.0 < OBNOVA_S);
        let nedavno = s.neuspechy.get(&kluc).is_some_and(|k| k.elapsed() < ZNOVA_PO);
        if !cerstva && !nedavno && !s.fronta.iter().any(|(k, _)| *k == kluc) {
            s.fronta.push_back((kluc, t.clone()));
            if !std::mem::replace(&mut s.bezi, true) {
                self.spusti();
            }
        }
        znama.map(|(_, id, karta)| (id, karta))
    }

    fn spusti(&self) {
        let (pamat, prenos, hodiny) = (self.pamat.clone(), self.prenos.clone(), self.hodiny);
        let (spolocne, zobud) = (self.spolocne.clone(), self.zobud.clone());
        std::thread::spawn(move || {
            loop {
                let mut s = zamkni(&spolocne);
                // titul ostáva prvý vo fronte, kým sa nevybaví, aby sa nezaradil druhý raz
                let (Some((kluc, t)), Some(token)) = (s.fronta.front().cloned(), s.token.clone()) else {
                    s.fronta.clear();
                    s.bezi = false;
                    uloz(&pamat, &s.karty);
                    break;
                };
                drop(s);
                let vysledok = zisti(&t, &token, &pamat, &prenos, |k| {
                    let s = zamkni(&spolocne);
                    s.karty.get(k).is_some_and(|x| hodiny() - x.0 < OBNOVA_S)
                });
                let mut s = zamkni(&spolocne);
                s.fronta.pop_front();
                match vysledok {
                    Ok(None) => drop(s.tituly.insert(kluc, None)),
                    Ok(Some((k, karta))) => {
                        if let Some(karta) = karta {
                            s.karty.insert(k.clone(), (hodiny(), karta));
                        }
                        s.tituly.insert(kluc, Some(k));
                        s.zmena = true;
                    }
                    Err(()) => drop(s.neuspechy.insert(kluc, Instant::now())),
                }
                drop(s);
                zobud();
            }
        });
    }
}

/// Kľúč karty a karta (`None` = známa ešte platí); `Ok(None)` = TMDB titul nepozná.
#[allow(clippy::type_complexity)]
fn zisti(
    t: &TitulKniznice,
    token: &str,
    pamat: &Path,
    prenos: &Prenos,
    platna: impl Fn(&str) -> bool,
) -> Result<Option<(String, Option<Karta>)>, ()> {
    let zlyhal = Cell::new(false);
    let mut nazvy = |a: &str, p: &[(&str, &str)]| prenos(a, p).inspect_err(|_| zlyhal.set(true));
    let id = t.tmdb.or_else(|| tmdb::zisti(t, token, pamat, &mut nazvy).map(|n| n.id));
    let Some(id) = id else { return if zlyhal.get() { Err(()) } else { Ok(None) } };
    let druh = if t.serial() { "tv" } else { "movie" };
    let kluc = format!("{druh}:{id}");
    if platna(&kluc) {
        return Ok(Some((kluc, None)));
    }
    let cesta = format!("/{druh}/{id}?language=sk-SK&append_to_response=translations");
    let (adresa, autorizacia) = tmdb::ziadost(token, &cesta);
    let polia: Vec<(&str, &str)> = autorizacia.as_deref().map(|a| ("Authorization", a)).into_iter().collect();
    let telo = prenos(&adresa, &polia).map_err(|_| ())?;
    Ok(rozober_kartu(&telo, t.serial()).map(|k| (kluc, Some(k))))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    const DETAIL: &str = r#"{"id":77,"release_date":"2019-05-02","runtime":101,"vote_average":7.4,"overview":"",
        "genres":[{"id":1,"name":"Dráma"},{"id":2,"name":"Mysteriózny"}],"origin_country":["SK","CZ"],
        "poster_path":"/abc.jpg","translations":{"translations":[
        {"iso_639_1":"en","data":{"overview":"A quiet harbour."}},{"iso_639_1":"cs","data":{"overview":"Tichý přístav."}}]}}"#;

    fn titul(nazov: &str, rok: u32) -> TitulKniznice {
        TitulKniznice {
            druh: DruhTitulu::Film,
            nazov: nazov.into(),
            rok: Some(rok),
            ..TitulKniznice::default()
        }
    }

    fn pockaj(k: &Karty, t: &TitulKniznice) -> Option<(u64, Karta)> {
        let _ = k.karta(t);
        while zamkni(&k.spolocne).bezi {
            std::thread::sleep(Duration::from_millis(2));
        }
        k.karta(t)
    }

    #[test]
    fn karta_z_podrobnosti() {
        let k = rozober_kartu(DETAIL, false).unwrap();
        assert_eq!((k.rok, k.minut, k.hodnotenie), (Some(2019), Some(101), Some(7.4)));
        assert_eq!((k.zanre.len(), k.krajiny.join(",")), (2, "SK,CZ".to_string()));
        assert_eq!(k.popis.as_deref(), Some("Tichý přístav."), "slovenský opis chýba, český má prednosť");
        assert_eq!(k.plagat.as_deref(), Some("https://image.tmdb.org/t/p/w342/abc.jpg"));
        assert_eq!(z_riadka(&do_riadka("movie:77", 5, &k)), Some(("movie:77".into(), (5, k))));
        assert_eq!(rozober_kartu("", false), None);
    }

    #[test]
    fn jedno_hladanie_pamat_a_vypadok() {
        static VOLANI: AtomicU32 = AtomicU32::new(0);
        static NEJDE: AtomicU32 = AtomicU32::new(1);
        let pamat = std::env::temp_dir().join(format!("orchidea-karty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pamat);
        let prenos: Prenos = Arc::new(|a, _| {
            VOLANI.fetch_add(1, Ordering::Relaxed);
            if NEJDE.load(Ordering::Relaxed) == 1 {
                return Err("bez siete".into());
            }
            Ok(match () {
                _ if a.contains("/movie/77?") => DETAIL.into(),
                _ if a.contains("query=Tich") => {
                    r#"{"results":[{"id":77,"title":"Tichý prístav","original_title":"Tichý prístav","release_date":"2019-05-02"}]}"#
                }
                .into(),
                _ => r#"{"results":[]}"#.into(),
            })
        });
        let nove = |token: Option<&str>| {
            Karty::nove(&pamat, token.map(Into::into), || 1_000_000, prenos.clone(), Arc::new(|| {}))
        };
        let volani = || VOLANI.swap(0, Ordering::Relaxed);
        let film = titul("Tichý prístav", 2019);

        assert_eq!((nove(None).karta(&film), volani()), (None, 0), "bez kľúča sa TMDB nepýta");
        let k = nove(Some("0123456789abcdef"));
        assert_eq!((pockaj(&k, &film), volani()), (None, 1));
        assert_eq!((pockaj(&k, &film), volani()), (None, 0), "po výpadku sa hneď neskúša znova");

        NEJDE.store(0, Ordering::Relaxed);
        k.nastav_token(Some("0123456789abcdef".into()));
        let (id, karta) = pockaj(&k, &film).unwrap();
        assert_eq!((id, karta.minut, volani()), (77, Some(101), 2));
        assert!(k.vezmi_zmenu() && !k.vezmi_zmenu());
        assert_eq!((pockaj(&k, &titul("Neznámy film", 2001)), volani()), (None, 1));
        assert_eq!((pockaj(&k, &titul("Neznámy film", 2001)), volani()), (None, 0));

        // po novom spustení z pamäte, bez siete
        let k = nove(Some("0123456789abcdef"));
        assert_eq!((pockaj(&k, &film).map(|x| x.0), volani()), (Some(77), 0));
        let ulozene = std::fs::read_to_string(pamat.join(SUBOR)).unwrap();
        assert!(!ulozene.contains("0123456789abcdef"));
        let _ = std::fs::remove_dir_all(&pamat);
    }
}
