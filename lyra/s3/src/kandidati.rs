//! **H172 – kandidáti náhodného výberu** (vlastník 9. 12. 2026: viac hodnôt v jednom filtri, výber okamžite,
//! ďalšie stlačenie = ďalšie iné tituly, tituly sa istý čas neopakujú). **Čisté** – nič sa neposiela; jeden krok
//! siete robí [`crate::Klient::zber_krok`], čakanie, pamäť a kedy pýtať ďalej rozhoduje volajúci (KLÍČ).
//!
//! **Fakty o serveri S3** (čítanie jeho kódu 9. 12. 2026): `GET /items` berie v `genre`, `audio_lang`
//! a `subtitle_lang` **jednu** hodnotu (žáner presne podľa mena z `GET /genres`; jazyk ISO 639-1 alebo 639-2, server
//! ho prevedie na 639-2/B – `cs`, `ces` → `cze`). Jazyk, ktorý nepreloží (čiarka, neznámy kód, región), filter
//! **potichu vynechá** – vrátil by celú knižnicu. Bez `kind` vráti filmy aj seriály (nie sezóny a diely). Krajinu
//! pôvodu ani náhodné zoradenie nemá.
//!
//! Preto: filter náhodného výberu („alebo“ v rámci filtra, „a“ medzi filtrami) sa rozloží na **kombinácie** – v každej
//! najviac jedna hodnota na parameter ([`kombinacie`]); jazyk ide vždy ako kód 639-2/B (`cs` aj `cze` = jeden dotaz,
//! server ho vždy prijme); filter, z ktorého neostane žiadna platná hodnota, je chyba – **nikdy** dotaz bez filtra.
//! [`ZberKandidatov`] kombinácie prejde po stranách (najprv prvá strana každej, potom ďalšie; spoločný rozpočet strán)
//! a zjednotí dostupné tituly podľa id. **Kedy ukázať návrhy:** hneď po prvej úspešnej strane (prvej kombinácie –
//! [`ZberKandidatov::stran`] > 0), ďalšie strany dopĺňajú zásobník na pozadí. [`vyber_navrhy`] vyberie dávku:
//! nevidené v náhodnom poradí, potom najdávnejšie videné.
//!
//! Chyby počas zberu ([`crate::Klient::zber_krok`]): trvalá chyba kombinácie (napr. 400) ju vyradí hneď; opakovaná
//! chyba tej istej kombinácie (5xx okrem 503, 404, 410, nečitateľná odpoveď) ju vyradí po [`NAJVIAC_CHYB_KOMBINACIE`]
//! pokusoch – ostatné kombinácie sa medzitým pýtajú prednostne; preťaženie a sieť (429, 503, 408, výpadok) stav
//! nemenia – volajúci počká (`Chyba::opakovat_po`) a skúsi znova.
//!
//! Náhoda bez cudzej knižnice: SplitMix64 (G. L. Steele, D. Lea, C. H. Flood: *Fast splittable pseudorandom number
//! generators*, OOPSLA 2014) – postupnosť `mix(s + k·γ)`; začiatočné číslo dodá volajúci (čas, počítadlo).

use std::collections::HashSet;

use crate::typy::{StranaPoloziek, SuhrnPolozky};
use crate::ziadosti::FilterPoloziek;

/// Najviac kombinácií jedného filtra (napr. 4 žánre × 3 jazyky = 12).
pub const NAJVIAC_KOMBINACII: usize = 12;
/// Najmenej strán na kombináciu (× [`STRANA_KANDIDATOV`] = 1000 titulov).
pub const NAJVIAC_STRAN_KOMBINACIE: usize = 5;
/// **Rozpočet strán celého zberu** (nález H177 D4): kombinácia dostane `max(5, 60 / počet kombinácií)` strán – pri
/// jednej kombinácii až 12 000 titulov (aj knižnica väčšia ako 1000 sa prejde celá), najviac 60 požiadaviek spolu.
pub const NAJVIAC_STRAN_SPOLU: usize = 60;
/// Veľkosť strany pri zbere (najviac, čo server dá).
pub const STRANA_KANDIDATOV: u32 = 200;
/// Najviac hodnôt v jednom filtri (obrana – viac sa vynechá).
pub const NAJVIAC_HODNOT: usize = 32;
/// Po toľkých opakovaných chybách sa kombinácia vyradí (nález H177 D2).
pub const NAJVIAC_CHYB_KOMBINACIE: u8 = 3;

/// SplitMix64 – prírastok γ (zlatý rez × 2⁶⁴).
const GAMA: u64 = 0x9e37_79b9_7f4a_7c15;

/// Zoradenia servera, z ktorých sa pre kombináciu náhodne vyberie jedno (so smerom) – pri väčšej knižnici ako
/// rozpočet strán tak zber nezačína vždy tým istým koncom (server náhodné zoradenie nemá). **Nález H181 D4:** len
/// zoradenia, ktoré na návrhoch nevidno – podľa názvu (A–C) alebo roku (najstaršie) by prvá dávka z prvej strany
/// pôsobila nenáhodne; dátum pridania a hodnotenie s náhodným smerom ich premiešajú.
const ZORADENIA: [&str; 2] = ["added", "rating"];

/// Hodnoty filtra náhodného výberu: v rámci filtra „alebo“, medzi filtrami „a“. Prázdny zoznam = bez filtra.
/// Krajinu pôvodu server nevie – filtruje ju volajúci (register titulov), sem nepatrí.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HodnotyFiltra {
    /// `movie` (aj `film`) alebo `series` (aj `serial`), bez ohľadu na veľkosť písmen; `None` alebo prázdne =
    /// filmy aj seriály (jedným dotazom); iná hodnota = chyba
    pub druh: Option<String>,
    /// mená žánrov tak, ako ich dá `GET /genres`
    pub zanre: Vec<String>,
    /// jazyky zvuku (ISO 639-1 `cs` alebo 639-2 `cze`/`ces`; región `en-US` sa odreže)
    pub jazyky_zvuku: Vec<String>,
    /// jazyky titulkov
    pub jazyky_titulkov: Vec<String>,
}

/// Časť filtra (do chyby).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastFiltra {
    Druh,
    Zaner,
    JazykZvuku,
    JazykTitulkov,
}

/// Chyba skladania kombinácií.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaKandidatov {
    /// filter by potreboval priveľa dotazov – obrazovka povie „zúžte filtre“
    PrilisVelaKombinacii { kombinacii: usize, najviac: usize },
    /// z filtra neostala žiadna platná hodnota (nález H177 D3) – dotaz bez neho by vrátil celú knižnicu; obrazovka
    /// povie „nič sa nenašlo“
    NeplatnaHodnota(CastFiltra),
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

/// Jazyky ISO 639: (639-1, 639-2/B – tvar, na ktorý server prevádza, 639-2/T ak je iný). Podľa normy ISO 639-2
/// (zoznam kódov Library of Congress); len bežné jazyky filmov a titulkov – iný kód 639-1 sa odmietne, iný kód 639-2
/// ide tak, ako je (server ho prijme).
const JAZYKY_639: [(&str, &str, &str); 56] = [
    ("cs", "cze", "ces"),
    ("sk", "slo", "slk"),
    ("en", "eng", ""),
    ("de", "ger", "deu"),
    ("fr", "fre", "fra"),
    ("pl", "pol", ""),
    ("hu", "hun", ""),
    ("it", "ita", ""),
    ("es", "spa", ""),
    ("ru", "rus", ""),
    ("uk", "ukr", ""),
    ("nl", "dut", "nld"),
    ("pt", "por", ""),
    ("ja", "jpn", ""),
    ("ko", "kor", ""),
    ("zh", "chi", "zho"),
    ("hi", "hin", ""),
    ("sv", "swe", ""),
    ("no", "nor", ""),
    ("nb", "nob", ""),
    ("nn", "nno", ""),
    ("da", "dan", ""),
    ("fi", "fin", ""),
    ("tr", "tur", ""),
    ("el", "gre", "ell"),
    ("ro", "rum", "ron"),
    ("hr", "hrv", ""),
    ("sr", "srp", ""),
    ("sl", "slv", ""),
    ("bg", "bul", ""),
    ("he", "heb", ""),
    ("ar", "ara", ""),
    ("et", "est", ""),
    ("lv", "lav", ""),
    ("lt", "lit", ""),
    ("is", "ice", "isl"),
    ("ga", "gle", ""),
    ("ca", "cat", ""),
    ("eu", "baq", "eus"),
    ("gl", "glg", ""),
    ("th", "tha", ""),
    ("vi", "vie", ""),
    ("id", "ind", ""),
    ("ms", "may", "msa"),
    ("fa", "per", "fas"),
    ("ta", "tam", ""),
    ("te", "tel", ""),
    ("bn", "ben", ""),
    ("ur", "urd", ""),
    ("sq", "alb", "sqi"),
    ("mk", "mac", "mkd"),
    ("bs", "bos", ""),
    ("be", "bel", ""),
    ("ka", "geo", "kat"),
    ("hy", "arm", "hye"),
    ("cy", "wel", "cym"),
];

/// Kód jazyka v tvare servera (ISO 639-2/B): región sa odreže (`en-US` → `en`), len 2–3 písmená ASCII; kód 639-1
/// a 639-2/T sa prevedie podľa [`JAZYKY_639`]; neznámy 639-1, `und`, `mul`, `zxx`, `mis` a rezervované `qaa`–`qtz`
/// → `None` (server by taký filter vynechal).
pub fn kod_jazyka(h: &str) -> Option<String> {
    let k = h.trim().split(['-', '_']).next()?.to_ascii_lowercase();
    if !(2..=3).contains(&k.len()) || !k.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    if let Some((_, b, _)) =
        JAZYKY_639.iter().find(|(j, b, t)| k == *j || k == *b || (!t.is_empty() && k == *t))
    {
        return Some((*b).to_string());
    }
    let rezervovany = k.len() == 3 && k.starts_with('q') && (b'a'..=b't').contains(&k.as_bytes()[1]);
    (k.len() == 3 && !matches!(k.as_str(), "und" | "mul" | "zxx" | "mis") && !rezervovany).then_some(k)
}

/// Kódy jazykov v tvare servera ([`kod_jazyka`]), bez opakovania (`cs` a `cze` = jeden), najviac [`NAJVIAC_HODNOT`].
fn ciste_jazyky(v: &[String]) -> Vec<String> {
    let mut o: Vec<String> = Vec::new();
    for k in v.iter().filter_map(|h| kod_jazyka(h)) {
        if !o.contains(&k) && o.len() < NAJVIAC_HODNOT {
            o.push(k);
        }
    }
    o
}

/// Druh pre server: `movie`, `series` alebo `None` (oba); neznámy → chyba (nález H177 d13 – nie potichu „oba“).
fn cisty_druh(d: Option<&str>) -> Result<Option<&'static str>, ChybaKandidatov> {
    match d.map(|d| d.trim().to_lowercase()).as_deref() {
        None | Some("") => Ok(None),
        Some("movie" | "film") => Ok(Some("movie")),
        Some("series" | "serial" | "seriál") => Ok(Some("series")),
        Some(_) => Err(ChybaKandidatov::NeplatnaHodnota(CastFiltra::Druh)),
    }
}

/// Rozmery filtra po čistení; časť so vstupom, z ktorého nič neostalo, je chyba.
fn rozmery(h: &HodnotyFiltra) -> Result<[(CastFiltra, Vec<String>); 3], ChybaKandidatov> {
    let r = [
        (CastFiltra::Zaner, h.zanre.as_slice(), ciste_zanre(&h.zanre)),
        (CastFiltra::JazykZvuku, h.jazyky_zvuku.as_slice(), ciste_jazyky(&h.jazyky_zvuku)),
        (CastFiltra::JazykTitulkov, h.jazyky_titulkov.as_slice(), ciste_jazyky(&h.jazyky_titulkov)),
    ];
    if let Some((c, _, _)) = r.iter().find(|(_, vstup, ciste)| !vstup.is_empty() && ciste.is_empty()) {
        return Err(ChybaKandidatov::NeplatnaHodnota(*c));
    }
    Ok(r.map(|(c, _, ciste)| (c, ciste)))
}

/// Počet kombinácií filtra (súčin počtov neprázdnych zoznamov hodnôt; bez hodnôt 1). Neplatný filter → chyba.
pub fn pocet_kombinacii(h: &HodnotyFiltra) -> Result<usize, ChybaKandidatov> {
    cisty_druh(h.druh.as_deref())?;
    Ok(rozmery(h)?.iter().map(|(_, v)| v.len()).filter(|&n| n > 0).fold(1usize, |a, n| a.saturating_mul(n)))
}

/// Filter rozložený na dotazy servera – v každom najviac jedna hodnota na parameter (nikdy čiarka, jazyk vždy
/// 639-2/B); bez zoradenia, strany a kurzora (doplní [`ZberKandidatov`]). Viac ako `najviac` kombinácií alebo filter
/// bez platnej hodnoty → chyba (nikdy tichý dotaz bez filtra).
pub fn kombinacie(h: &HodnotyFiltra, najviac: usize) -> Result<Vec<FilterPoloziek>, ChybaKandidatov> {
    let n = pocet_kombinacii(h)?;
    if n > najviac {
        return Err(ChybaKandidatov::PrilisVelaKombinacii { kombinacii: n, najviac });
    }
    let zaklad = FilterPoloziek {
        druh: cisty_druh(h.druh.as_deref())?.map(String::from),
        ..FilterPoloziek::default()
    };
    let mut v = vec![zaklad];
    for (cast, hodnoty) in rozmery(h)? {
        if hodnoty.is_empty() {
            continue;
        }
        v = v
            .iter()
            .flat_map(|f| {
                hodnoty.iter().map(move |x| {
                    let mut g = f.clone();
                    let pole = match cast {
                        CastFiltra::Zaner => &mut g.zaner,
                        CastFiltra::JazykZvuku => &mut g.jazyk_zvuku,
                        CastFiltra::JazykTitulkov | CastFiltra::Druh => &mut g.jazyk_titulkov,
                    };
                    *pole = Some(x.clone());
                    g
                })
            })
            .collect();
    }
    Ok(v)
}

/// SplitMix64 – výstup pre stav `x` (`mix(x + γ)`; Steele, Lea, Flood 2014). Postupnosť = `zamiesaj(s + k·γ)`.
pub fn zamiesaj(x: u64) -> u64 {
    let mut z = x.wrapping_add(GAMA);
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
    /// **H181 D1:** titulov vypýtaných v prijatých stranách (strany na pozadí sú menšie – rozpočet sa počíta
    /// v tituloch, nie v stranách)
    titulov: u64,
    /// opakované chyby (D2) – po [`NAJVIAC_CHYB_KOMBINACIE`] koniec
    chyb: u8,
    /// posledná strana prišla, alebo kombinácia vyradená
    koniec: bool,
    /// vyradená chybou (do záznamu)
    vyradena: bool,
}

impl Kombinacia {
    fn ziadost(&self) -> FilterPoloziek {
        FilterPoloziek { kurzor: self.kurzor.clone(), ..self.filter.clone() }
    }
}

/// Výsledok jedného kroku zberu ([`crate::Klient::zber_krok`]); dočasná chyba (skúsiť neskôr) je `Err`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KrokZberu {
    /// prišla strana (kandidáti mohli pribudnúť)
    Strana,
    /// kombinácia vyradená (trvalá chyba alebo opakované chyby) – ostatné pokračujú; stav HTTP, ak bol
    Vyradena { stav: Option<u16> },
    /// zber je hotový – nič sa neposlalo
    Hotovo,
}

/// **Zber kandidátov** jedného filtra: kombinácie po stranách, zjednotenie dostupných titulov podľa id (v poradí
/// príchodu). Volajúci pýta [`Self::dalsia_ziadost`], výsledok vráti [`Self::prijmi`] (alebo [`Self::vynechaj`],
/// [`Self::zlyhalo`] pri chybe); kým nie je [`Self::hotovo`], môže pokračovať – napr. len keď nehrá film (chladný
/// systém). **Súkromie:** `Debug` ukáže len počty (nie názvy titulov).
#[derive(Clone, PartialEq)]
pub struct ZberKandidatov {
    kombinacie: Vec<Kombinacia>,
    najviac_stran: usize,
    kandidati: Vec<SuhrnPolozky>,
    zname: HashSet<String>,
    stran: usize,
}

impl std::fmt::Debug for ZberKandidatov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ZberKandidatov")
            .field("kombinacii", &self.kombinacie.len())
            .field("vyradenych", &self.vyradenych())
            .field("najviac_stran", &self.najviac_stran)
            .field("stran", &self.stran)
            .field("kandidatov", &self.kandidati.len())
            .field("hotovo", &self.hotovo())
            .finish()
    }
}

impl ZberKandidatov {
    /// Zber s predvolenými stropmi: najviac [`NAJVIAC_KOMBINACII`] kombinácií, každá `max(5, 60 / kombinácií)` strán
    /// ([`NAJVIAC_STRAN_SPOLU`]); `nahoda` vyberie zoradenie a smer každej kombinácie.
    pub fn novy(h: &HodnotyFiltra, nahoda: u64) -> Result<ZberKandidatov, ChybaKandidatov> {
        let n = pocet_kombinacii(h)?.max(1);
        let stran = NAJVIAC_STRAN_KOMBINACIE.max(NAJVIAC_STRAN_SPOLU / n);
        Self::s_limitmi(h, nahoda, NAJVIAC_KOMBINACII, stran)
    }

    /// Zber s vlastnými stropmi (skúšky, iná veľkosť knižnice); strop strán na kombináciu aspoň 1.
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
                let r = zamiesaj(nahoda.wrapping_add((i as u64).wrapping_mul(GAMA)));
                f.triedenie = Some(ZORADENIA[(r % ZORADENIA.len() as u64) as usize].into());
                f.poradie = Some(if (r >> 2) & 1 == 0 { "asc" } else { "desc" }.into());
                f.limit = Some(STRANA_KANDIDATOV);
                Kombinacia {
                    filter: f,
                    kurzor: None,
                    stran: 0,
                    titulov: 0,
                    chyb: 0,
                    koniec: false,
                    vyradena: false,
                }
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

    /// Rozpočet kombinácie v tituloch: `najviac_stran` strán po [`STRANA_KANDIDATOV`].
    fn rozpocet(&self) -> u64 {
        self.najviac_stran as u64 * u64::from(STRANA_KANDIDATOV)
    }

    fn otvorena(&self, k: &Kombinacia) -> bool {
        !k.koniec && k.titulov < self.rozpocet()
    }

    /// Ďalší dotaz: najprv prvá strana každej kombinácie, potom ďalšie strany tej s najmenej vypýtanými titulmi; vždy
    /// prednostne kombinácia s menej chybami (chybná nezdrží ostatné – D2); `None` = zber je hotový.
    pub fn dalsia_ziadost(&self) -> Option<FilterPoloziek> {
        self.dalsia_ziadost_strana(STRANA_KANDIDATOV)
    }

    /// **H181 D1:** ako [`Self::dalsia_ziadost`], ale strana najviac `limit` titulov (1 až [`STRANA_KANDIDATOV`];
    /// zber na pozadí pýta menšie strany – kratšia požiadavka). Kurzor servera je miesto v zozname, takže ďalšia
    /// strana môže mať inú veľkosť.
    pub fn dalsia_ziadost_strana(&self, limit: u32) -> Option<FilterPoloziek> {
        let otvorene = || self.kombinacie.iter().filter(|k| self.otvorena(k));
        let zvysok = |k: &Kombinacia| self.rozpocet().saturating_sub(k.titulov);
        otvorene()
            .filter(|k| k.stran == 0)
            .min_by_key(|k| k.chyb)
            .or_else(|| otvorene().min_by_key(|k| (k.chyb, k.titulov)))
            .map(|k| {
                let mut f = k.ziadost();
                let l = u64::from(limit.clamp(1, STRANA_KANDIDATOV)).min(zvysok(k).max(1));
                f.limit = Some(l as u32);
                f
            })
    }

    /// Kombinácia dotazu `f` (veľkosť strany môže byť iná – [`Self::dalsia_ziadost_strana`]).
    fn kombinacia_mut(&mut self, f: &FilterPoloziek) -> Option<&mut Kombinacia> {
        let rozpocet = self.rozpocet();
        let rovnaky = |k: &Kombinacia| {
            let g = FilterPoloziek { limit: k.filter.limit, ..f.clone() };
            g == k.ziadost()
        };
        self.kombinacie.iter_mut().find(|k| !k.koniec && k.titulov < rozpocet && rovnaky(k))
    }

    /// Strana servera na dotaz `f` (z [`Self::dalsia_ziadost`]): dostupné tituly, ktoré ešte nie sú, sa pridajú.
    /// Odpoveď na iný (starý) dotaz sa zahodí → `false`.
    pub fn prijmi(&mut self, f: &FilterPoloziek, s: StranaPoloziek) -> bool {
        let Some(k) = self.kombinacia_mut(f) else { return false };
        k.stran += 1;
        k.titulov += u64::from(f.limit.unwrap_or(STRANA_KANDIDATOV).clamp(1, STRANA_KANDIDATOV));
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

    /// Dotaz `f` zlyhal trvalo (napr. 400) – jeho kombinácia sa už nepýta, ostatné áno.
    pub fn vynechaj(&mut self, f: &FilterPoloziek) {
        if let Some(k) = self.kombinacia_mut(f) {
            k.koniec = true;
            k.vyradena = true;
        }
    }

    /// Dotaz `f` zlyhal chybou, ktorá sa môže opakovať (5xx, nečitateľná odpoveď) – počíta sa; po
    /// [`NAJVIAC_CHYB_KOMBINACIE`] je kombinácia vyradená → `true`.
    pub fn zlyhalo(&mut self, f: &FilterPoloziek) -> bool {
        let Some(k) = self.kombinacia_mut(f) else { return false };
        k.chyb = k.chyb.saturating_add(1);
        if k.chyb >= NAJVIAC_CHYB_KOMBINACIE {
            k.koniec = true;
            k.vyradena = true;
        }
        k.vyradena
    }

    /// Všetky kombinácie dobehli (posledná strana, rozpočet strán alebo vyradené).
    pub fn hotovo(&self) -> bool {
        !self.kombinacie.iter().any(|k| self.otvorena(k))
    }

    /// Prvá strana každej kombinácie je spracovaná (alebo kombinácia vyradená).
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

    /// Spracovaných strán spolu (do záznamu; > 0 = návrhy sa môžu ukázať).
    pub fn stran(&self) -> usize {
        self.stran
    }

    /// Počet kombinácií (do záznamu).
    pub fn kombinacii(&self) -> usize {
        self.kombinacie.len()
    }

    /// Vyradené kombinácie (do záznamu).
    pub fn vyradenych(&self) -> usize {
        self.kombinacie.iter().filter(|k| k.vyradena).count()
    }

    /// Najviac strán na kombináciu (rozpočet – D4).
    pub fn najviac_stran(&self) -> usize {
        self.najviac_stran
    }
}

/// Vyberie najviac `pocet` návrhov z kandidátov (indexy): najprv tituly nevidené alebo videné pred viac ako
/// `okno_s` sekundami – v náhodnom poradí (Fisher–Yates, náhoda SplitMix64 zo `nahoda` – iná vetva ako zoradenie
/// v [`ZberKandidatov`], aj pri tom istom čísle) –, potom (keď ich nie je dosť) najdávnejšie videné. `videne(id)` =
/// pred koľkými sekundami bol titul naposledy navrhnutý (`None` = nikdy) – pamäť drží volajúci (karta). Tituly
/// v `vynechat` (napr. práve na obrazovke) nikdy.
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
    // SplitMix64: stav + k·γ, vlastná vetva (iné číslo ako zoradenie zberu)
    let mut stav = nahoda ^ 0x0172_5eed_0172_5eed;
    for i in (1..nove.len()).rev() {
        let r = zamiesaj(stav);
        stav = stav.wrapping_add(GAMA);
        let j = (r % (i as u64 + 1)) as usize;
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
            nazov: format!("Nazov {id}"),
            povodny_nazov: None,
            rok: None,
            popis: None,
            hodnotenie: None,
            obrazky: Obrazky::default(),
            dostupne,
            odznaky: Vec::new(),
            krajiny: Vec::new(),
            jazyk_originalu: None,
            anglicky_nazov: None,
            oznacenia: Default::default(),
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
                (Some("Horor"), Some("cze")),
                (Some("Horor"), Some("slo")),
                (Some("Thriller"), Some("cze")),
                (Some("Thriller"), Some("slo"))
            ],
            "jazyk vždy 639-2/B – tvar servera"
        );
        assert!(k.iter().all(|f| f.druh.is_none() && f.jazyk_titulkov.is_none() && f.krajina.is_none()));
        // bez filtra jeden dotaz
        assert_eq!(kombinacie(&HodnotyFiltra::default(), 12).unwrap(), [FilterPoloziek::default()]);
    }

    #[test]
    fn h177_d13_druh_bez_velkosti_pismen_a_neznamy_je_chyba() {
        let d = |x: &str| {
            kombinacie(&HodnotyFiltra { druh: Some(x.into()), ..Default::default() }, 12)
                .map(|k| k[0].druh.clone())
        };
        assert_eq!(d("Movie"), Ok(Some("movie".into())));
        assert_eq!(d("film"), Ok(Some("movie".into())));
        assert_eq!(d("SERIES"), Ok(Some("series".into())));
        assert_eq!(d(" "), Ok(None), "prázdne = oba druhy");
        assert_eq!(d("season"), Err(ChybaKandidatov::NeplatnaHodnota(CastFiltra::Druh)));
    }

    #[test]
    fn h177_d3_jazyk_nikdy_nevypne_filter() {
        // server by „cs,sk“, „en-us“ ani neznámy kód nepreložil a filter vynechal – vrátil by celú knižnicu
        assert_eq!(kod_jazyka("en-US").as_deref(), Some("eng"), "región sa odreže");
        assert_eq!(kod_jazyka("es-419").as_deref(), Some("spa"));
        assert_eq!(kod_jazyka("pt_BR").as_deref(), Some("por"));
        assert_eq!(kod_jazyka("ces").as_deref(), Some("cze"), "639-2/T → B");
        assert_eq!(kod_jazyka("deu").as_deref(), Some("ger"));
        assert_eq!(kod_jazyka("tlh").as_deref(), Some("tlh"), "iný 639-2 ide, server ho prijme");
        for zly in ["cs,sk", "1x", " ", "", "xx", "und", "mul", "zxx", "qab", "česky", "english"] {
            assert_eq!(kod_jazyka(zly), None, "{zly}");
        }
        for zvuk in [&["sk,en"][..], &["-es"], &["1x"], &[" "], &["xx", "und"]] {
            let z = kombinacie(&h(&[], zvuk, &[]), 12);
            assert_eq!(z, Err(ChybaKandidatov::NeplatnaHodnota(CastFiltra::JazykZvuku)), "{zvuk:?}");
        }
        assert_eq!(
            kombinacie(&h(&[" "], &[], &[]), 12),
            Err(ChybaKandidatov::NeplatnaHodnota(CastFiltra::Zaner))
        );
        assert_eq!(
            kombinacie(&h(&[], &[], &["und"]), 12),
            Err(ChybaKandidatov::NeplatnaHodnota(CastFiltra::JazykTitulkov))
        );
        assert!(ZberKandidatov::novy(&h(&[], &["sk,en"], &[]), 1).is_err());
        // časť neplatná, časť platná: filter sa len zúži (nikdy nerozšíri)
        let k = kombinacie(&h(&[], &["cs,sk", "1x", "en-US"], &[]), 12).unwrap();
        assert_eq!(k.len(), 1);
        assert_eq!(k[0].jazyk_zvuku.as_deref(), Some("eng"));
        let cesta = crate::ziadosti::polozky(&k[0]).cesta;
        assert!(!cesta.contains("%2C") && !cesta.contains(','), "{cesta}");
        // žáner s čiarkou je meno (presná zhoda na serveri) – ostáva celý
        let k = kombinacie(&h(&["Akcia, dobrodružstvo", ""], &[], &[]), 12).unwrap();
        assert_eq!(k.len(), 1);
        assert_eq!(k[0].zaner.as_deref(), Some("Akcia, dobrodružstvo"));
    }

    #[test]
    fn h177_d9_cs_a_cze_jeden_dotaz() {
        let k = kombinacie(&h(&[], &["cs", "cze", "ces", "CZ", "sk", "slk"], &["en", "eng"]), 12).unwrap();
        let t: Vec<(Option<&str>, Option<&str>)> =
            k.iter().map(|f| (f.jazyk_zvuku.as_deref(), f.jazyk_titulkov.as_deref())).collect();
        assert_eq!(
            t,
            [(Some("cze"), Some("eng")), (Some("slo"), Some("eng"))],
            "„cz“ nie je kód ISO 639-1 – vynechaný"
        );
        assert_eq!(pocet_kombinacii(&h(&[], &["cs", "cze"], &[])), Ok(1));
    }

    #[test]
    fn prilis_vela_kombinacii() {
        let z = h(&["a", "b", "c", "d"], &["cs", "sk", "en", "de"], &[]);
        assert_eq!(pocet_kombinacii(&z), Ok(16));
        assert_eq!(
            kombinacie(&z, 12),
            Err(ChybaKandidatov::PrilisVelaKombinacii { kombinacii: 16, najviac: 12 })
        );
        assert!(ZberKandidatov::novy(&z, 1).is_err());
        let dvanast: Vec<String> = (0..12).map(|i| format!("z{i}")).collect();
        let z = HodnotyFiltra { zanre: dvanast, ..Default::default() };
        assert_eq!(kombinacie(&z, 12).map(|k| k.len()), Ok(12));
    }

    #[test]
    fn h177_d4_rozpocet_stran_spolu() {
        let s = |zanrov: usize| {
            let z =
                HodnotyFiltra { zanre: (0..zanrov).map(|i| format!("z{i}")).collect(), ..Default::default() };
            ZberKandidatov::novy(&z, 1).unwrap().najviac_stran()
        };
        assert_eq!(s(0), 60, "bez filtra: celá knižnica do 12 000 titulov");
        assert_eq!(s(1), 60);
        assert_eq!(s(2), 30);
        assert_eq!(s(7), 8);
        assert_eq!(s(12), 5, "najmenej 5 strán – spolu 60 požiadaviek");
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
        assert_eq!(z.stran(), 1, "návrhy sa môžu ukázať po prvej strane prvej kombinácie");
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
        assert_eq!(z.vyradenych(), 1);
        assert_eq!(z.do_kandidatov().len(), 1);
    }

    #[test]
    fn h177_d2_opakovana_chyba_nezablokuje_ostatne() {
        // prvá kombinácia stále zlyhá (500, nečitateľná odpoveď): ostatné idú prednostne, po 3 chybách je vyradená
        let mut z = ZberKandidatov::novy(&h(&["A", "B", "C"], &[], &[]), 9).unwrap();
        let mut pytane = Vec::new();
        for _ in 0..20 {
            let Some(f) = z.dalsia_ziadost() else { break };
            pytane.push(f.zaner.clone().unwrap());
            if f.zaner.as_deref() == Some("A") {
                z.zlyhalo(&f);
            } else {
                assert!(z.prijmi(&f, strana(&[f.zaner.as_deref().unwrap()], None)));
            }
        }
        assert_eq!(pytane, ["A", "B", "C", "A", "A"], "po prvej chybe najprv ostatné kombinácie");
        assert!(z.hotovo() && z.prve_strany());
        assert_eq!((z.vyradenych(), z.kandidati().len()), (1, 2));
        // chyba na neskoršej strane nezastaví ďalšie strany ostatných
        let mut z = ZberKandidatov::s_limitmi(&h(&["A", "B"], &[], &[]), 9, 12, 3).unwrap();
        let fa = z.dalsia_ziadost().unwrap();
        assert!(z.prijmi(&fa, strana(&["a1"], Some("2"))));
        let fb = z.dalsia_ziadost().unwrap();
        assert!(z.prijmi(&fb, strana(&["b1"], Some("2"))));
        let fa2 = z.dalsia_ziadost().unwrap();
        assert_eq!(fa2.zaner.as_deref(), Some("A"));
        assert!(!z.zlyhalo(&fa2), "prvá chyba ešte nevyradí");
        let fb2 = z.dalsia_ziadost().unwrap();
        assert_eq!(fb2.zaner.as_deref(), Some("B"), "kombinácia s chybou počká");
        assert!(z.prijmi(&fb2, strana(&["b2"], None)));
        assert!(!z.zlyhalo(&z.dalsia_ziadost().unwrap()));
        assert!(z.zlyhalo(&z.dalsia_ziadost().unwrap()), "tretia chyba vyradí");
        assert!(z.hotovo());
    }

    #[test]
    fn h177_d8_debug_bez_nazvov_titulov() {
        let mut z = ZberKandidatov::novy(&h(&["Horor"], &[], &[]), 1).unwrap();
        let f = z.dalsia_ziadost().unwrap();
        z.prijmi(&f, strana(&["tajny-titul"], None));
        let d = format!("{z:?}");
        assert!(!d.contains("Nazov") && !d.contains("tajny") && !d.contains("Horor"), "{d}");
        assert!(d.contains("kandidatov: 1"), "{d}");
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
        assert_eq!(roz.len(), 4, "2 zoradenia × 2 smery");
        // H181 D4: názov ani rok (prvá dávka by bola A–C alebo najstaršie filmy)
        assert!(roz.iter().all(|(z, _)| z == "added" || z == "rating"), "{roz:?}");
    }

    #[test]
    fn h181_mensie_strany_rozpocet_v_tituloch() {
        // rozpočet 2 strany po 200 = 400 titulov: prvá strana 200, potom strany po 100 → ešte 2 menšie
        let mut z = ZberKandidatov::s_limitmi(&HodnotyFiltra::default(), 5, 12, 2).unwrap();
        let f1 = z.dalsia_ziadost().unwrap();
        assert_eq!(f1.limit, Some(200));
        assert!(z.prijmi(&f1, strana(&["a"], Some("200"))));
        let f2 = z.dalsia_ziadost_strana(100).unwrap();
        assert_eq!((f2.limit, f2.kurzor.as_deref()), (Some(100), Some("200")));
        assert!(z.prijmi(&f2, strana(&["b"], Some("300"))), "menšia strana patrí tej istej kombinácii");
        // stará odpoveď (iný kurzor) sa zahodí aj pri inej veľkosti strany
        assert!(!z.prijmi(&f2, strana(&["zz"], Some("300"))));
        let f3 = z.dalsia_ziadost_strana(150).unwrap();
        assert_eq!(f3.limit, Some(100), "zvyšok rozpočtu");
        assert!(z.prijmi(&f3, strana(&["c"], Some("400"))));
        assert!(z.hotovo() && z.dalsia_ziadost_strana(100).is_none());
        assert_eq!(z.stran(), 3);
        // obrana: 0 a viac ako 200
        let z = ZberKandidatov::novy(&HodnotyFiltra::default(), 5).unwrap();
        assert_eq!(z.dalsia_ziadost_strana(0).unwrap().limit, Some(1));
        assert_eq!(z.dalsia_ziadost_strana(999).unwrap().limit, Some(200));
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
        // všetkých 24 poradí štyroch titulov sa vyskytne (Fisher–Yates, postupnosť SplitMix64)
        let styri = &k[..4];
        let vsetky: HashSet<Vec<usize>> =
            (0..2000u64).map(|n| vyber_navrhy(styri, 4, 0, n, &|_| None, &nic)).collect();
        assert_eq!(vsetky.len(), 24);
    }
}
