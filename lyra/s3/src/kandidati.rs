//! **H172 – kandidáti náhodného výberu** (vlastník 9. 12. 2026: viac hodnôt v jednom filtri, výber okamžite,
//! ďalšie stlačenie = ďalšie iné tituly, tituly sa istý čas neopakujú). **Čisté** – nič sa neposiela; jeden krok
//! siete robí [`crate::Klient::zber_krok`], čakanie, pamäť a kedy pýtať ďalej rozhoduje volajúci (KLÍČ).
//!
//! **Fakty o serveri S3** (čítanie jeho kódu 9. 12. 2026): `GET /items` berie v `genre`, `audio_lang`
//! a `subtitle_lang` **jednu** hodnotu (žáner presne podľa mena z `GET /genres`; jazyk ISO 639-1 alebo 639-2). Jazyk
//! s čiarkou (`cs,sk`) server nepreloží a filter **potichu vynechá** – vrátil by všetko. Bez `kind` vráti filmy aj
//! seriály (nie sezóny a diely). Krajinu pôvodu ani náhodné zoradenie nemá.
//!
//! Preto: filter náhodného výberu („alebo“ v rámci filtra, „a“ medzi filtrami) sa rozloží na **kombinácie** – v každej
//! najviac jedna hodnota na parameter ([`kombinacie`]); [`ZberKandidatov`] ich prejde po stranách (najprv prvá strana
//! každej kombinácie – volajúci môže ukázať návrhy hneď, potom ďalšie strany) a zjednotí dostupné tituly podľa id.
//! [`vyber_navrhy`] z nich vyberie dávku: nevidené v náhodnom poradí, potom najdávnejšie videné.
//!
//! Náhoda bez cudzej knižnice: SplitMix64 (G. L. Steele, D. Lea, C. H. Flood: *Fast splittable pseudorandom number
//! generators*, OOPSLA 2014) – číslo dodá volajúci (čas, počítadlo).

use std::collections::HashSet;

use crate::typy::{StranaPoloziek, SuhrnPolozky};
use crate::ziadosti::FilterPoloziek;

/// Najviac kombinácií jedného filtra (napr. 4 žánre × 3 jazyky = 12).
pub const NAJVIAC_KOMBINACII: usize = 12;
/// Najviac strán jednej kombinácie (× [`STRANA_KANDIDATOV`] = 1000 titulov).
pub const NAJVIAC_STRAN_KOMBINACIE: usize = 5;
/// Veľkosť strany pri zbere (najviac, čo server dá).
pub const STRANA_KANDIDATOV: u32 = 200;
/// Najviac hodnôt v jednom filtri (obrana – viac sa vynechá).
pub const NAJVIAC_HODNOT: usize = 32;

/// Zoradenia servera, z ktorých sa pre kombináciu náhodne vyberie jedno (so smerom) – pri väčšej knižnici ako
/// strop strán tak zber nezačína vždy tým istým koncom (server náhodné zoradenie nemá).
const ZORADENIA: [&str; 4] = ["title", "year", "added", "rating"];

/// Hodnoty filtra náhodného výberu: v rámci filtra „alebo“, medzi filtrami „a“. Prázdny zoznam = bez filtra.
/// Krajinu pôvodu server nevie – filtruje ju volajúci (register titulov), sem nepatrí.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HodnotyFiltra {
    /// `kind` – `movie` alebo `series`; `None` = filmy aj seriály (jedným dotazom)
    pub druh: Option<String>,
    /// mená žánrov tak, ako ich dá `GET /genres`
    pub zanre: Vec<String>,
    /// jazyky zvuku (ISO 639-1 `cs` alebo 639-2 `cze`)
    pub jazyky_zvuku: Vec<String>,
    /// jazyky titulkov
    pub jazyky_titulkov: Vec<String>,
}

/// Chyba skladania kombinácií.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaKandidatov {
    /// filter by potreboval priveľa dotazov – obrazovka povie „zúžte filtre“
    PrilisVelaKombinacii { kombinacii: usize, najviac: usize },
}

/// Hodnoty žánru: orezané, neprázdne, bez opakovania, najviac [`NAJVIAC_HODNOT`].
fn ciste_zanre(v: &[String]) -> Vec<String> {
    let mut o: Vec<String> = Vec::new();
    for h in v.iter().map(|h| h.trim()).filter(|h| !h.is_empty()) {
        if !o.iter().any(|x| x == h) && o.len() < NAJVIAC_HODNOT {
            o.push(h.to_string());
        }
    }
    o
}

/// Kód jazyka: len písmená ASCII (aj s regiónom `en-US`), malými; iné (čiarka, medzera, prázdne) sa vynechá –
/// server by taký filter potichu zahodil a vrátil všetko.
fn ciste_jazyky(v: &[String]) -> Vec<String> {
    let mut o: Vec<String> = Vec::new();
    for h in v.iter().map(|h| h.trim().to_ascii_lowercase()) {
        let platny = (2..=8).contains(&h.len())
            && h.chars().all(|c| c.is_ascii_lowercase() || c == '-' || c == '_')
            && h.chars().next().is_some_and(|c| c.is_ascii_lowercase());
        if platny && !o.contains(&h) && o.len() < NAJVIAC_HODNOT {
            o.push(h);
        }
    }
    o
}

/// Počet kombinácií filtra (súčin počtov neprázdnych zoznamov hodnôt; bez hodnôt 1).
pub fn pocet_kombinacii(h: &HodnotyFiltra) -> usize {
    [ciste_zanre(&h.zanre).len(), ciste_jazyky(&h.jazyky_zvuku).len(), ciste_jazyky(&h.jazyky_titulkov).len()]
        .iter()
        .filter(|&&n| n > 0)
        .fold(1usize, |a, &n| a.saturating_mul(n))
}

/// Nastaví jednu hodnotu filtra (žáner, jazyk zvuku, jazyk titulkov).
type Nastav = fn(&mut FilterPoloziek, String);

/// Filter rozložený na dotazy servera – v každom najviac jedna hodnota na parameter (nikdy čiarka); bez zoradenia,
/// strany a kurzora (doplní [`ZberKandidatov`]). Viac ako `najviac` kombinácií → chyba.
pub fn kombinacie(h: &HodnotyFiltra, najviac: usize) -> Result<Vec<FilterPoloziek>, ChybaKandidatov> {
    let n = pocet_kombinacii(h);
    if n > najviac {
        return Err(ChybaKandidatov::PrilisVelaKombinacii { kombinacii: n, najviac });
    }
    let zaklad = FilterPoloziek {
        druh: h.druh.clone().filter(|d| matches!(d.as_str(), "movie" | "series")),
        ..FilterPoloziek::default()
    };
    let mut v = vec![zaklad];
    let rozmery: [(Vec<String>, Nastav); 3] = [
        (ciste_zanre(&h.zanre), |f, x| f.zaner = Some(x)),
        (ciste_jazyky(&h.jazyky_zvuku), |f, x| f.jazyk_zvuku = Some(x)),
        (ciste_jazyky(&h.jazyky_titulkov), |f, x| f.jazyk_titulkov = Some(x)),
    ];
    for (hodnoty, nastav) in rozmery {
        if hodnoty.is_empty() {
            continue;
        }
        v = v
            .iter()
            .flat_map(|f| {
                hodnoty.iter().map(move |x| {
                    let mut g = f.clone();
                    nastav(&mut g, x.clone());
                    g
                })
            })
            .collect();
    }
    Ok(v)
}

/// SplitMix64 – zamiešanie 64-bitového čísla (Steele, Lea, Flood 2014).
pub fn zamiesaj(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Stav jednej kombinácie pri zbere.
#[derive(Debug, Clone, PartialEq)]
struct Kombinacia {
    /// dotaz bez kurzora (so zoradením a stranou)
    filter: FilterPoloziek,
    /// kurzor ďalšej strany (`None` pred prvou stranou)
    kurzor: Option<String>,
    stran: usize,
    /// posledná strana prišla, alebo kombinácia zlyhala
    koniec: bool,
}

impl Kombinacia {
    fn ziadost(&self) -> FilterPoloziek {
        FilterPoloziek { kurzor: self.kurzor.clone(), ..self.filter.clone() }
    }
}

/// **Zber kandidátov** jedného filtra: kombinácie po stranách, zjednotenie dostupných titulov podľa id (v poradí
/// príchodu). Volajúci pýta [`Self::dalsia_ziadost`], výsledok vráti [`Self::prijmi`] (alebo [`Self::vynechaj`]
/// pri chybe servera); kým nie je [`Self::hotovo`], môže pokračovať – napr. len keď nehrá film (chladný systém).
#[derive(Debug, Clone, PartialEq)]
pub struct ZberKandidatov {
    kombinacie: Vec<Kombinacia>,
    najviac_stran: usize,
    kandidati: Vec<SuhrnPolozky>,
    zname: HashSet<String>,
    stran: usize,
}

impl ZberKandidatov {
    /// Zber s predvolenými stropmi ([`NAJVIAC_KOMBINACII`], [`NAJVIAC_STRAN_KOMBINACIE`]); `nahoda` vyberie
    /// zoradenie a smer každej kombinácie.
    pub fn novy(h: &HodnotyFiltra, nahoda: u64) -> Result<ZberKandidatov, ChybaKandidatov> {
        Self::s_limitmi(h, nahoda, NAJVIAC_KOMBINACII, NAJVIAC_STRAN_KOMBINACIE)
    }

    /// Zber s vlastnými stropmi (skúšky, iná veľkosť knižnice); strop strán aspoň 1.
    pub fn s_limitmi(
        h: &HodnotyFiltra,
        nahoda: u64,
        najviac_kombinacii: usize,
        najviac_stran: usize,
    ) -> Result<ZberKandidatov, ChybaKandidatov> {
        let kombinacie = kombinacie(h, najviac_kombinacii)?
            .into_iter()
            .enumerate()
            .map(|(i, mut f)| {
                let r = zamiesaj(nahoda ^ (i as u64).wrapping_mul(0x0172_0172));
                f.triedenie = Some(ZORADENIA[(r % 4) as usize].into());
                f.poradie = Some(if (r >> 2) & 1 == 0 { "asc" } else { "desc" }.into());
                f.limit = Some(STRANA_KANDIDATOV);
                Kombinacia { filter: f, kurzor: None, stran: 0, koniec: false }
            })
            .collect();
        Ok(ZberKandidatov {
            kombinacie,
            najviac_stran: najviac_stran.max(1),
            kandidati: Vec::new(),
            zname: HashSet::new(),
            stran: 0,
        })
    }

    fn otvorena(&self, k: &Kombinacia) -> bool {
        !k.koniec && k.stran < self.najviac_stran
    }

    /// Ďalší dotaz: najprv prvá strana každej kombinácie (v poradí), potom ďalšie strany tej s najmenej stranami;
    /// `None` = zber je hotový.
    pub fn dalsia_ziadost(&self) -> Option<FilterPoloziek> {
        if let Some(k) = self.kombinacie.iter().find(|k| k.stran == 0 && !k.koniec) {
            return Some(k.ziadost());
        }
        self.kombinacie.iter().filter(|k| self.otvorena(k)).min_by_key(|k| k.stran).map(Kombinacia::ziadost)
    }

    fn kombinacia_mut(&mut self, f: &FilterPoloziek) -> Option<&mut Kombinacia> {
        let n = self.najviac_stran;
        self.kombinacie.iter_mut().find(|k| !k.koniec && k.stran < n && k.ziadost() == *f)
    }

    /// Strana servera na dotaz `f` (z [`Self::dalsia_ziadost`]): dostupné tituly, ktoré ešte nie sú, sa pridajú.
    /// Odpoveď na iný (starý) dotaz sa zahodí → `false`.
    pub fn prijmi(&mut self, f: &FilterPoloziek, s: StranaPoloziek) -> bool {
        let Some(k) = self.kombinacia_mut(f) else { return false };
        k.stran += 1;
        k.koniec = s.dalsi_kurzor.is_none() || s.polozky.is_empty();
        k.kurzor = s.dalsi_kurzor;
        self.stran += 1;
        for p in s.polozky.into_iter().filter(|p| p.dostupne) {
            if self.zname.insert(p.id.clone()) {
                self.kandidati.push(p);
            }
        }
        true
    }

    /// Dotaz `f` zlyhal (chyba servera, napr. 400) – jeho kombinácia sa už nepýta, ostatné áno.
    pub fn vynechaj(&mut self, f: &FilterPoloziek) {
        if let Some(k) = self.kombinacia_mut(f) {
            k.koniec = true;
        }
    }

    /// Všetky kombinácie dobehli (posledná strana alebo strop strán).
    pub fn hotovo(&self) -> bool {
        !self.kombinacie.iter().any(|k| self.otvorena(k))
    }

    /// Prvá strana každej kombinácie je spracovaná – volajúci môže ukázať prvé návrhy.
    pub fn prve_strany(&self) -> bool {
        self.kombinacie.iter().all(|k| k.stran > 0 || k.koniec)
    }

    /// Kandidáti doteraz (dostupné tituly bez opakovania, v poradí príchodu).
    pub fn kandidati(&self) -> &[SuhrnPolozky] {
        &self.kandidati
    }

    /// Kandidáti – zber sa ukončí.
    pub fn do_kandidatov(self) -> Vec<SuhrnPolozky> {
        self.kandidati
    }

    /// Spracovaných strán spolu (do záznamu).
    pub fn stran(&self) -> usize {
        self.stran
    }

    /// Počet kombinácií (do záznamu).
    pub fn kombinacii(&self) -> usize {
        self.kombinacie.len()
    }
}

/// Vyberie najviac `pocet` návrhov z kandidátov (indexy): najprv tituly nevidené alebo videné pred viac ako
/// `okno_s` sekundami – v náhodnom poradí (Fisher–Yates so SplitMix64 zo `nahoda`) –, potom (keď ich nie je dosť)
/// najdávnejšie videné. `videne(id)` = pred koľkými sekundami bol titul naposledy navrhnutý (`None` = nikdy) –
/// pamäť drží volajúci (karta). Tituly v `vynechat` (napr. práve na obrazovke) nikdy.
pub fn vyber_navrhy(
    kandidati: &[SuhrnPolozky],
    pocet: usize,
    okno_s: u64,
    nahoda: u64,
    videne: &dyn Fn(&str) -> Option<u64>,
    vynechat: &dyn Fn(&str) -> bool,
) -> Vec<usize> {
    let mut nove: Vec<usize> = Vec::new();
    let mut stare: Vec<(u64, usize)> = Vec::new();
    for (i, p) in kandidati.iter().enumerate() {
        if vynechat(&p.id) {
            continue;
        }
        match videne(&p.id) {
            Some(vek) if vek < okno_s => stare.push((vek, i)),
            _ => nove.push(i),
        }
    }
    let mut stav = nahoda;
    for i in (1..nove.len()).rev() {
        stav = zamiesaj(stav);
        let j = (stav % (i as u64 + 1)) as usize;
        nove.swap(i, j);
    }
    // najdávnejšie videné (najväčší vek) skôr; pri rovnosti podľa poradia kandidátov
    stare.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    nove.into_iter().chain(stare.into_iter().map(|(_, i)| i)).take(pocet).collect()
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::typy::{DruhPolozky, Obrazky, UdajePouzivatela};

    fn titul(id: &str, dostupne: bool) -> SuhrnPolozky {
        SuhrnPolozky {
            id: id.into(),
            druh: DruhPolozky::Film,
            nazov: String::new(),
            povodny_nazov: None,
            rok: None,
            popis: None,
            hodnotenie: None,
            obrazky: Obrazky::default(),
            dostupne,
            odznaky: Vec::new(),
            krajiny: Vec::new(),
            zamknute: false,
            serial_id: None,
            serial_nazov: None,
            cislo_sezony: None,
            cislo_dielu: None,
            cislo_dielu_do: None,
            pocet_verzii: None,
            pouzivatel: UdajePouzivatela::default(),
        }
    }

    fn strana(ids: &[&str], dalsi: Option<&str>) -> StranaPoloziek {
        StranaPoloziek {
            polozky: ids.iter().map(|i| titul(i, true)).collect(),
            dalsi_kurzor: dalsi.map(String::from),
        }
    }

    fn h(zanre: &[&str], zvuk: &[&str], titulky: &[&str]) -> HodnotyFiltra {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect();
        HodnotyFiltra { druh: None, zanre: v(zanre), jazyky_zvuku: v(zvuk), jazyky_titulkov: v(titulky) }
    }

    #[test]
    fn kombinacie_jedna_hodnota_na_parameter() {
        let k = kombinacie(&h(&["Horor", "Thriller"], &["cs", "SK "], &[]), 12).unwrap();
        let t: Vec<(Option<&str>, Option<&str>)> =
            k.iter().map(|f| (f.zaner.as_deref(), f.jazyk_zvuku.as_deref())).collect();
        assert_eq!(
            t,
            [
                (Some("Horor"), Some("cs")),
                (Some("Horor"), Some("sk")),
                (Some("Thriller"), Some("cs")),
                (Some("Thriller"), Some("sk"))
            ]
        );
        assert!(k.iter().all(|f| f.druh.is_none() && f.jazyk_titulkov.is_none() && f.krajina.is_none()));
        // bez filtra jeden dotaz; druh len movie/series
        let k = kombinacie(&HodnotyFiltra { druh: Some("season".into()), ..Default::default() }, 12).unwrap();
        assert_eq!(k, [FilterPoloziek::default()]);
        let k = kombinacie(&HodnotyFiltra { druh: Some("series".into()), ..Default::default() }, 12).unwrap();
        assert_eq!(k[0].druh.as_deref(), Some("series"));
    }

    #[test]
    fn jazyk_s_ciarkou_sa_nikdy_neposle() {
        // server by „cs,sk“ nepreložil a filter vynechal – vrátil by celú knižnicu
        let k = kombinacie(&h(&[], &["cs,sk", " ", "cze", "cze", "1x"], &["en-US"]), 12).unwrap();
        let t: Vec<(Option<&str>, Option<&str>)> =
            k.iter().map(|f| (f.jazyk_zvuku.as_deref(), f.jazyk_titulkov.as_deref())).collect();
        assert_eq!(t, [(Some("cze"), Some("en-us"))]);
        let cesta = crate::ziadosti::polozky(&k[0]).cesta;
        assert!(!cesta.contains("%2C") && !cesta.contains(','), "{cesta}");
        // žáner s čiarkou je meno (presná zhoda na serveri) – ostáva celý
        let k = kombinacie(&h(&["Akcia, dobrodružstvo", ""], &[], &[]), 12).unwrap();
        assert_eq!(k.len(), 1);
        assert_eq!(k[0].zaner.as_deref(), Some("Akcia, dobrodružstvo"));
    }

    #[test]
    fn prilis_vela_kombinacii() {
        let z = h(&["a", "b", "c", "d"], &["cs", "sk", "en", "de"], &[]);
        assert_eq!(pocet_kombinacii(&z), 16);
        assert_eq!(
            kombinacie(&z, 12),
            Err(ChybaKandidatov::PrilisVelaKombinacii { kombinacii: 16, najviac: 12 })
        );
        assert!(ZberKandidatov::novy(&z, 1).is_err());
    }

    #[test]
    fn zber_najprv_prve_strany_potom_dalsie() {
        let mut z = ZberKandidatov::s_limitmi(&h(&["Horor", "Thriller"], &[], &[]), 7, 12, 2).unwrap();
        assert_eq!(z.kombinacii(), 2);
        let f1 = z.dalsia_ziadost().unwrap();
        assert_eq!((f1.zaner.as_deref(), f1.limit, f1.kurzor.as_deref()), (Some("Horor"), Some(200), None));
        assert!(f1.triedenie.is_some() && f1.poradie.is_some());
        assert!(z.prijmi(&f1, strana(&["a", "b"], Some("200"))));
        assert!(!z.prve_strany());
        let f2 = z.dalsia_ziadost().unwrap();
        assert_eq!(
            f2.zaner.as_deref(),
            Some("Thriller"),
            "prvá strana druhej kombinácie skôr ako druhá prvej"
        );
        // nedostupný titul a opakovaný titul sa nepridajú
        let mut s = strana(&["b", "c"], None);
        s.polozky.push(titul("x", false));
        assert!(z.prijmi(&f2, s));
        assert!(z.prve_strany() && !z.hotovo());
        // stará odpoveď sa zahodí
        assert!(!z.prijmi(&f1, strana(&["zz"], None)));
        let f3 = z.dalsia_ziadost().unwrap();
        assert_eq!((f3.zaner.as_deref(), f3.kurzor.as_deref()), (Some("Horor"), Some("200")));
        assert!(z.prijmi(&f3, strana(&["d"], Some("400"))));
        assert!(z.hotovo(), "strop 2 strany na kombináciu");
        assert_eq!(z.dalsia_ziadost(), None);
        let ids: Vec<&str> = z.kandidati().iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c", "d"]);
        assert_eq!(z.stran(), 3);
    }

    #[test]
    fn vynechana_kombinacia_neblokuje_ostatne() {
        let mut z = ZberKandidatov::novy(&h(&["a", "b"], &[], &[]), 3).unwrap();
        let f1 = z.dalsia_ziadost().unwrap();
        z.vynechaj(&f1);
        let f2 = z.dalsia_ziadost().unwrap();
        assert_eq!(f2.zaner.as_deref(), Some("b"));
        assert!(z.prijmi(&f2, strana(&["q"], None)));
        assert!(z.hotovo() && z.prve_strany());
        assert_eq!(z.do_kandidatov().len(), 1);
    }

    #[test]
    fn zoradenie_podla_nahody_rozne() {
        let roz: HashSet<(String, String)> = (0..64u64)
            .map(|n| {
                let f =
                    ZberKandidatov::novy(&HodnotyFiltra::default(), zamiesaj(n)).unwrap().dalsia_ziadost();
                let f = f.unwrap();
                (f.triedenie.unwrap(), f.poradie.unwrap())
            })
            .collect();
        assert_eq!(roz.len(), 8, "4 zoradenia × 2 smery");
    }

    #[test]
    fn navrhy_nevidene_najprv_potom_najdavnejsie() {
        let k: Vec<SuhrnPolozky> = ["a", "b", "c", "d", "e", "f"].iter().map(|i| titul(i, true)).collect();
        let tyzden = 7 * 24 * 3600;
        let videne = |id: &str| match id {
            "a" => Some(60),         // pred minútou
            "b" => Some(3 * 86_400), // pred 3 dňami
            "c" => Some(8 * 86_400), // pred 8 dňami – už mimo okna
            _ => None,
        };
        let nic = |_: &str| false;
        for n in 0..32u64 {
            let v = vyber_navrhy(&k, 4, tyzden, zamiesaj(n), &videne, &nic);
            let mut prve: Vec<&str> = v.iter().map(|&i| k[i].id.as_str()).collect();
            prve.sort_unstable();
            assert_eq!(prve, ["c", "d", "e", "f"], "najprv nevidené a staršie ako okno");
        }
        let v = vyber_navrhy(&k, 6, tyzden, 5, &videne, &nic);
        assert_eq!((k[v[4]].id.as_str(), k[v[5]].id.as_str()), ("b", "a"), "potom najdávnejšie videné");
        let v = vyber_navrhy(&k, 10, tyzden, 5, &videne, &|id: &str| id == "d");
        assert_eq!(v.len(), 5, "vynechaný titul nikdy");
        // náhodné poradie: rôzne dávky pre rôznu náhodu
        let poradia: HashSet<Vec<usize>> =
            (0..16u64).map(|n| vyber_navrhy(&k, 3, 0, zamiesaj(n), &|_| None, &nic)).collect();
        assert!(poradia.len() > 4, "{poradia:?}");
    }
}
