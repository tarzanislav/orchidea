//! **Zbierka doplnkov** používateľa – adresy a manifesty v poradí, ktoré si človek zvolil, zapnuté a vypnuté;
//! výber doplnkov pre požiadavku a zápis do textu s verziou na uloženie.
//!
//! Uloženie robí volajúci za rozhraním [`UlozenieDoplnkov`] (KLÍČ ho neskôr uloží na kartu, v skúškach
//! [`PametDoplnkov`]). **Zápis obsahuje celé adresy doplnkov – aj tokeny v ceste**: patrí len do dátového
//! oddielu krabičky, nikdy do zberača meraní, záznamov ani na GitHub. Do záznamu ide len [`Zbierka::suhrn`].
//!
//! Tvar zápisu (verzia 1, UTF-8, riadky LF):
//!
//! ```text
//! LYRA-DOPLNKY 1
//! D<TAB>1<TAB>https://doplnok.example/…/manifest.json<TAB>{manifest JSON v jednom riadku}
//! ```
//!
//! `1`/`0` = zapnutý/vypnutý; manifest je v tvare protokolu ([`Manifest::json`], kompaktný JSON – nemá tabulátor
//! ani nový riadok). Prázdne riadky a riadky s „#“ sa preskočia, riadok iného druhu ako `D` tiež (novší zápis
//! tej istej verzie); iná verzia alebo poškodený riadok = chyba (zbierka sa neprepíše niečím neúplným).

use std::io;
use std::sync::{Arc, Mutex};

use crate::adresa::AdresaDoplnku;
use crate::chyba::Chyba;
use crate::manifest::{DefiniciaKatalogu, DruhZdroja, Manifest};
use crate::pomocky::rozober_json;

/// Prvý riadok zápisu zbierky – meno a verzia tvaru.
pub const HLAVICKA_ZAPISU: &str = "LYRA-DOPLNKY 1";
/// Najviac doplnkov v zbierke (každý je pri hľadaní a prúdoch jedna požiadavka – chladný systém).
pub const NAJVIAC_DOPLNKOV: usize = 64;

/// Doplnok v zbierke.
#[derive(Clone, PartialEq, Eq)]
pub struct Doplnok {
    adresa: AdresaDoplnku,
    pub manifest: Manifest,
    pub zapnuty: bool,
}

impl std::fmt::Debug for Doplnok {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Doplnok({}, {}, {:?})",
            self.adresa.oznacenie(),
            if self.zapnuty { "zapnutý" } else { "vypnutý" },
            self.manifest
        )
    }
}

impl Doplnok {
    /// Nový zapnutý doplnok.
    pub fn novy(adresa: AdresaDoplnku, manifest: Manifest) -> Doplnok {
        Doplnok { adresa, manifest, zapnuty: true }
    }

    pub fn adresa(&self) -> &AdresaDoplnku {
        &self.adresa
    }
}

/// Kam sa ukladá zbierka (text [`Zbierka::zapis`]).
pub trait UlozenieDoplnkov {
    /// Uložený text; `None` = zbierka ešte nie je (prvé spustenie).
    fn nacitaj(&mut self) -> io::Result<Option<String>>;
    /// Uloží text **celý alebo vôbec** (atomicky – nikdy nie polovica zápisu).
    fn uloz(&mut self, text: &str) -> io::Result<()>;
}

/// Zbierka v pamäti (skúšky, obrazovka bez karty). Klon zdieľa ten istý obsah.
#[derive(Clone, Default)]
pub struct PametDoplnkov {
    text: Arc<Mutex<Option<String>>>,
}

impl std::fmt::Debug for PametDoplnkov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let n = self.text.lock().map(|t| t.as_ref().map_or(0, String::len)).unwrap_or(0);
        write!(f, "PametDoplnkov({n} B)")
    }
}

impl PametDoplnkov {
    pub fn nova() -> PametDoplnkov {
        PametDoplnkov::default()
    }
}

impl UlozenieDoplnkov for PametDoplnkov {
    fn nacitaj(&mut self) -> io::Result<Option<String>> {
        Ok(self.text.lock().map_err(|_| io::Error::other("zámok zbierky"))?.clone())
    }

    fn uloz(&mut self, text: &str) -> io::Result<()> {
        *self.text.lock().map_err(|_| io::Error::other("zámok zbierky"))? = Some(text.to_string());
        Ok(())
    }
}

/// Zbierka doplnkov v poradí používateľa (prvý má prednosť – napr. pri podrobnostiach).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Zbierka {
    doplnky: Vec<Doplnok>,
}

impl std::fmt::Debug for Zbierka {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(&self.doplnky).finish()
    }
}

impl Zbierka {
    pub fn nova() -> Zbierka {
        Zbierka::default()
    }

    pub fn doplnky(&self) -> &[Doplnok] {
        &self.doplnky
    }

    pub fn doplnok(&self, i: usize) -> Option<&Doplnok> {
        self.doplnky.get(i)
    }

    pub fn len(&self) -> usize {
        self.doplnky.len()
    }

    pub fn is_empty(&self) -> bool {
        self.doplnky.is_empty()
    }

    /// Poradie doplnku s adresou `a`.
    pub fn najdi(&self, a: &AdresaDoplnku) -> Option<usize> {
        self.doplnky.iter().position(|d| d.adresa == *a)
    }

    /// Pridá doplnok na koniec; vráti jeho poradie. Rovnaká adresa druhýkrát = chyba (doplnok s iným
    /// nastavením v ceste je iná adresa – smie byť dvakrát).
    pub fn pridaj(&mut self, d: Doplnok) -> Result<usize, Chyba> {
        if self.najdi(&d.adresa).is_some() {
            return Err(Chyba::Zbierka("doplnok s touto adresou už je v zbierke".into()));
        }
        if self.doplnky.len() >= NAJVIAC_DOPLNKOV {
            return Err(Chyba::Zbierka(format!("najviac {NAJVIAC_DOPLNKOV} doplnkov")));
        }
        self.doplnky.push(d);
        Ok(self.doplnky.len() - 1)
    }

    /// Nový manifest doplnku (po obnovení); `false` = poradie neexistuje.
    pub fn nahrad_manifest(&mut self, i: usize, m: Manifest) -> bool {
        match self.doplnky.get_mut(i) {
            Some(d) => {
                d.manifest = m;
                true
            }
            None => false,
        }
    }

    /// Odoberie doplnok.
    pub fn odober(&mut self, i: usize) -> Option<Doplnok> {
        (i < self.doplnky.len()).then(|| self.doplnky.remove(i))
    }

    /// Presunie doplnok z poradia `z` na poradie `na`; `false` = poradie neexistuje.
    pub fn presun(&mut self, z: usize, na: usize) -> bool {
        if z >= self.doplnky.len() || na >= self.doplnky.len() {
            return false;
        }
        let d = self.doplnky.remove(z);
        self.doplnky.insert(na, d);
        true
    }

    /// Zapne alebo vypne doplnok; `false` = poradie neexistuje.
    pub fn zapni(&mut self, i: usize, zapnuty: bool) -> bool {
        match self.doplnky.get_mut(i) {
            Some(d) => {
                d.zapnuty = zapnuty;
                true
            }
            None => false,
        }
    }

    // -------------------------------------------------------------------------------------------- výber

    /// Zapnuté doplnky (poradie v zbierke), ktoré sa majú opýtať na `druh` pre `typ` a `id` – pravidlá popisu
    /// protokolu ([`Manifest::podporuje`]). Pre katalógy pozri [`Zbierka::katalogy_prehladu`] a
    /// [`Zbierka::katalogy_hladania`].
    pub fn pre_ziadost(&self, druh: DruhZdroja, typ: &str, id: &str) -> Vec<usize> {
        self.doplnky
            .iter()
            .enumerate()
            .filter(|(_, d)| d.zapnuty && d.manifest.podporuje(druh, typ, id))
            .map(|(i, _)| i)
            .collect()
    }

    fn katalogy(
        &self,
        typ: Option<&str>,
        f: fn(&DefiniciaKatalogu) -> bool,
    ) -> Vec<(usize, &DefiniciaKatalogu)> {
        self.doplnky
            .iter()
            .enumerate()
            .filter(|(_, d)| d.zapnuty)
            .flat_map(|(i, d)| d.manifest.katalogy.iter().map(move |k| (i, k)))
            .filter(|(_, k)| typ.is_none_or(|t| k.typ == t) && f(k))
            .collect()
    }

    /// Katalógy na prehľad (bez povinného parametra) zapnutých doplnkov, voliteľne len typu `typ`.
    pub fn katalogy_prehladu(&self, typ: Option<&str>) -> Vec<(usize, &DefiniciaKatalogu)> {
        self.katalogy(typ, DefiniciaKatalogu::na_prehlad)
    }

    /// Katalógy s hľadaním (`search`, bez iného povinného parametra) zapnutých doplnkov.
    pub fn katalogy_hladania(&self, typ: Option<&str>) -> Vec<(usize, &DefiniciaKatalogu)> {
        self.katalogy(typ, DefiniciaKatalogu::na_hladanie)
    }

    /// Súhrn do záznamu – len počty, nikdy adresy ani mená.
    pub fn suhrn(&self) -> String {
        let zapnute = self.doplnky.iter().filter(|d| d.zapnuty).count();
        let katalogy: usize =
            self.doplnky.iter().filter(|d| d.zapnuty).map(|d| d.manifest.katalogy.len()).sum();
        format!("doplnky {} (zapnuté {zapnute}), katalógy {katalogy}", self.doplnky.len())
    }

    // ------------------------------------------------------------------------------------------- zápis

    /// Text na uloženie (tvar pozri pri module).
    pub fn zapis(&self) -> String {
        let mut t = format!("{HLAVICKA_ZAPISU}\n");
        for d in &self.doplnky {
            t.push_str(&format!(
                "D\t{}\t{}\t{}\n",
                if d.zapnuty { 1 } else { 0 },
                d.adresa.uplna(),
                d.manifest.json().zapis()
            ));
        }
        t
    }

    /// Zbierka zo zápisu [`Zbierka::zapis`].
    pub fn z_textu(t: &str) -> Result<Zbierka, Chyba> {
        let mut riadky = t.lines().map(|r| r.trim_end_matches('\r'));
        let hlavicka = riadky.by_ref().find(|r| !r.trim().is_empty()).unwrap_or("");
        let mut casti = hlavicka.split_whitespace();
        match (casti.next(), casti.next(), casti.next()) {
            (Some("LYRA-DOPLNKY"), Some("1"), None) => {}
            (Some("LYRA-DOPLNKY"), Some(_), _) => {
                return Err(Chyba::Zbierka("zápis zbierky má neznámu verziu".into()));
            }
            _ => return Err(Chyba::Zbierka("zápis zbierky nemá hlavičku".into())),
        }
        let mut z = Zbierka::nova();
        for (n, r) in riadky.enumerate() {
            let cislo = n + 2;
            if r.trim().is_empty() || r.starts_with('#') {
                continue;
            }
            let mut p = r.splitn(4, '\t');
            if p.next() != Some("D") {
                continue;
            }
            let zly = || Chyba::Zbierka(format!("poškodený riadok {cislo} zápisu zbierky"));
            let zapnuty = match p.next() {
                Some("1") => true,
                Some("0") => false,
                _ => return Err(zly()),
            };
            let adresa = AdresaDoplnku::rozober(p.next().ok_or_else(zly)?).map_err(|_| zly())?;
            let manifest = rozober_json(p.next().ok_or_else(zly)?.as_bytes())
                .and_then(|j| Manifest::z_json(&j))
                .map_err(|_| zly())?;
            z.pridaj(Doplnok { adresa, manifest, zapnuty }).map_err(|_| zly())?;
        }
        Ok(z)
    }

    /// Načíta zbierku; nič uložené = prázdna zbierka.
    pub fn nacitaj(u: &mut dyn UlozenieDoplnkov) -> Result<Zbierka, Chyba> {
        match u.nacitaj().map_err(Chyba::Ulozenie)? {
            Some(t) => Zbierka::z_textu(&t),
            None => Ok(Zbierka::nova()),
        }
    }

    /// Uloží zbierku.
    pub fn uloz(&self, u: &mut dyn UlozenieDoplnkov) -> Result<(), Chyba> {
        u.uloz(&self.zapis()).map_err(Chyba::Ulozenie)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn doplnok(cesta: &str, manifest: &str) -> Doplnok {
        Doplnok::novy(
            AdresaDoplnku::rozober(&format!("https://doplnok.example/{cesta}/manifest.json")).unwrap(),
            Manifest::z_bajtov(manifest.as_bytes()).unwrap(),
        )
    }

    fn zbierka() -> Zbierka {
        let mut z = Zbierka::nova();
        z.pridaj(doplnok(
            "filmy-token-1",
            r#"{"id":"a.filmy","version":"1.0.0","name":"Filmy","description":"d","types":["movie","series"],
            "idPrefixes":["tt"],"resources":["catalog","meta","stream"],
            "catalogs":[{"type":"movie","id":"top","name":"Top","extra":[{"name":"search"},{"name":"skip"}]},
                        {"type":"series","id":"hladaj","name":"H","extra":[{"name":"search","isRequired":true}]}]}"#,
        ))
        .unwrap();
        z.pridaj(doplnok(
            "titulky",
            r#"{"id":"b.titulky","version":"1.0.0","name":"Titulky","description":"d","types":["movie","series"],
            "resources":["subtitles"],"catalogs":[]}"#,
        ))
        .unwrap();
        z.pridaj(doplnok(
            "anime",
            r#"{"id":"c.anime","version":"1.0.0","name":"Anime","description":"d","types":["series"],
            "resources":[{"name":"meta","types":["series"],"idPrefixes":["kitsu:"]},{"name":"stream","types":["series","movie"]}],
            "catalogs":[{"type":"series","id":"novinky","name":"Novinky","extra":[{"name":"genre","isRequired":true,"options":["Akcia"]}]}]}"#,
        ))
        .unwrap();
        z
    }

    #[test]
    fn vyber_podla_typu_a_predpony() {
        let mut z = zbierka();
        assert_eq!(z.pre_ziadost(DruhZdroja::Meta, "movie", "tt1"), [0]);
        assert_eq!(z.pre_ziadost(DruhZdroja::Meta, "series", "kitsu:5"), [2]);
        assert_eq!(z.pre_ziadost(DruhZdroja::Prudy, "series", "tt1:1:2"), [0, 2]);
        assert_eq!(z.pre_ziadost(DruhZdroja::Prudy, "series", "kitsu:5:1"), [2]);
        assert_eq!(z.pre_ziadost(DruhZdroja::Prudy, "tv", "tt1"), Vec::<usize>::new());
        assert_eq!(z.pre_ziadost(DruhZdroja::Titulky, "movie", "cokolvek"), [1]);
        z.zapni(2, false);
        assert_eq!(z.pre_ziadost(DruhZdroja::Prudy, "series", "tt1:1:2"), [0]);
        assert_eq!(z.katalogy_prehladu(None).len(), 1);
        z.zapni(2, true);
        let p: Vec<(usize, &str)> =
            z.katalogy_prehladu(None).iter().map(|(i, k)| (*i, k.id.as_str())).collect();
        assert_eq!(p, [(0, "top")]);
        let h: Vec<(usize, &str)> =
            z.katalogy_hladania(None).iter().map(|(i, k)| (*i, k.id.as_str())).collect();
        assert_eq!(h, [(0, "top"), (0, "hladaj")]);
        assert_eq!(z.katalogy_hladania(Some("series")).len(), 1);
        assert_eq!(z.suhrn(), "doplnky 3 (zapnuté 3), katalógy 3");
    }

    #[test]
    fn pridanie_poradie_odobratie() {
        let mut z = zbierka();
        assert!(matches!(
            z.pridaj(doplnok("titulky", r#"{"id":"x","version":"1.0.0","name":"X","resources":["stream"]}"#)),
            Err(Chyba::Zbierka(_))
        ));
        assert!(z.presun(2, 0));
        assert_eq!(z.doplnok(0).unwrap().manifest.id, "c.anime");
        assert!(!z.presun(0, 3));
        let d = z.odober(1).unwrap();
        assert_eq!(d.manifest.id, "a.filmy");
        assert!(z.odober(5).is_none());
        assert_eq!(z.len(), 2);
        assert!(!z.zapni(9, false));
        let mut plna = Zbierka::nova();
        for i in 0..NAJVIAC_DOPLNKOV {
            plna.pridaj(doplnok(
                &format!("d{i}"),
                r#"{"id":"x","version":"1.0.0","name":"X","resources":["stream"]}"#,
            ))
            .unwrap();
        }
        assert!(
            plna.pridaj(doplnok(
                "navyse",
                r#"{"id":"x","version":"1.0.0","name":"X","resources":["stream"]}"#
            ))
            .is_err()
        );
    }

    #[test]
    fn zapis_a_nacitanie() {
        let mut z = zbierka();
        z.zapni(1, false);
        let mut u = PametDoplnkov::nova();
        assert_eq!(Zbierka::nacitaj(&mut u).unwrap(), Zbierka::nova());
        z.uloz(&mut u).unwrap();
        let t = u.nacitaj().unwrap().unwrap();
        assert!(
            t.starts_with("LYRA-DOPLNKY 1\nD\t1\thttps://doplnok.example/filmy-token-1/manifest.json\t{")
        );
        assert_eq!(t.lines().count(), 4);
        let mut n = Zbierka::nacitaj(&mut u).unwrap();
        for d in n.doplnky.iter_mut().chain(z.doplnky.iter_mut()) {
            d.manifest.upozornenia.clear();
        }
        assert_eq!(n, z);
        // komentáre, prázdne riadky a riadok neznámeho druhu sa preskočia; CRLF sa prijme
        let s = t.replace('\n', "\r\n").replacen("D\t1", "# komentár\r\n\r\nX\tnovy\r\nD\t1", 1);
        assert_eq!(Zbierka::z_textu(&s).unwrap().len(), 3);
        // Debug pamäte a zbierky bez adries
        let d = format!("{u:?} {z:?}");
        assert!(!d.contains("token") && !d.contains("Filmy"), "{d}");
    }

    #[test]
    fn poskodeny_zapis() {
        let z = zbierka().zapis();
        for zly in [
            String::new(),
            "LYRA-DOPLNKY 2\n".to_string(),
            "INY 1\n".to_string(),
            z.replacen("D\t1\t", "D\t2\t", 1),
            z.replacen("https://", "ftp://", 1),
            z.replacen("{\"id\"", "{\"x\"", 1),
            format!("{z}D\t1\thttps://doplnok.example/a/manifest.json\n"),
            format!("{z}{}", z.lines().nth(1).unwrap()),
        ] {
            assert!(matches!(Zbierka::z_textu(&zly), Err(Chyba::Zbierka(_))), "{zly:?}");
        }
        // chyba neprezradí adresu
        let e = Zbierka::z_textu(&z.replacen("D\t1\t", "D\tx\t", 1)).unwrap_err();
        assert!(!e.to_string().contains("token"));
    }
}
