//! **H217 (A, 11. 12. 2026) – krajina pôvodu titulov S3 zo zberača** (protokol [`sklenik_korene::krajiny`]).
//! Server S3 krajinu pôvodu neposiela; filter Krajina v Náhodnom výbere (H207) ju dostane takto:
//!
//! - **Doplnok súhrnov** ([`doplnok`]): klient S3 zavolá pre každý súhrn strany ([`lyra_s3::Klient::nastav_doplnok`])
//!   – titul bez krajiny s číslom IMDb či TMDB dostane kódy z pamäte krabičky; neznámy sa zapamätá na opýtanie.
//! - **Krabička von nič neposiela** – žiadosť (len druh a čísla titulov, bez mien) ide zberaču doma: vlákno S3 ju
//!   v pokoji (nehrá film) zapíše do `/run/sklenik/krajiny/ziadost`, proces 1 ju pošle zberaču rytmom otázok
//!   (H162/H206/H212) a odpoveď zapíše do `/run/sklenik/krajiny/odpoved` ([`crate::domov_zberaca::posli_krajiny`]).
//! - **Pamäť na karte:** slot [`SLOT`] v priečinku S3 (riadky `imdb|tmdb-druh|kódy|dátum|zberac`) – po reštarte
//!   sa nepýta znova. Nenájdené sa pýta znova najskôr o 30 dní, „zatiaľ nezistené“ o [`ZNOVA_NEZISTENE`].
//! - **Titul bez údaja = „Krajina neznáma“** (kód `ZZ` vlastnej tabuľky, [`orchidea_lokalizacia::krajiny::NEZNAMA`]).
//! - Do záznamu len počty; `Debug` bez čísel titulov.
//! - **H224:** súhrny zo zoznamu knižnice S3 čísla TMDB ani IMDb nemajú – vlákno S3 ich doplní z pamäte označení
//!   párovania (H214, detaily celej knižnice v pokoji) podľa id položky ([`Stav::pridaj_oznacenia`]); filter Krajina
//!   berie kódy z pamäte krajín podľa toho ([`Stav::krajiny_titulu`]), nie len zo súhrnu.
//! - **H237 – žiadosti po dávkach** (denník 02 X96 Max Plus 12. 12.: žiadosti po 1 titule – dopĺňanie označení dáva
//!   tituly po jednom): žiadosť ide, keď čaká aspoň [`DAVKA`] titulov, alebo keď rad [`TICHO_RADU`] nepribudol
//!   (prehliadanie knižnice, koniec dopĺňania) – zberač tak nedostáva desiatky žiadostí po jednom titule.
//! - **H385 (D, 23. 12.) – bez zberača** (krabička u používateľa): titul, ktorý pamäť karty s kódmi nemá, sa hľadá
//!   v tabuľke krajín z Wikidata zabudovanej v systéme ([`crate::krajiny_wikidata`]); nájdený sa zberaču neposiela.
//!   Kódy nájdené v tabuľke pre tituly tejto knižnice idú do zoznamu Krajina pôvodu ([`zname_kody`]).
//! - **H428 (A, 25. 12.) – jazyk originálu a anglický názov** ([`sklenik_korene::jazyky`]): tá istá žiadosť (proces 1
//!   pridá pole `jazyky=1`), novší zberač odpovie aj jazykmi. Pamäť jazykov ([`Stav::jazyky`]) je na karte v slote
//!   [`SLOT_JAZYKOV`]; doplnok vyplní `SuhrnPolozky::jazyk_originalu` a `SuhrnPolozky::anglicky_nazov`. Titul so známou
//!   krajinou, ale bez jazyka, sa zberaču pošle tiež – **okrem prípadu, keď zberač odpovedal po starom** (bez jazykov):
//!   potom sa pre jazyk nepýta [`BEZ_JAZYKOV`] (starý zberač by dostával tie isté tituly dokola).

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sklenik_korene::jazyky::{self as jz, PamatJazykov, VysledokJazyka, ZaznamJazyka};
use sklenik_korene::krajiny::{self as kk, Druh, Pamat, Titul, Vysledok, Zaznam};

/// Priečinok žiadosti a odpovede pre proces 1 (v pamäti RAM).
pub const PRIECINOK_RUN: &str = "/run/sklenik/krajiny";
/// Žiadosť vlákna S3 (riadky titulov).
pub const SUBOR_ZIADOSTI: &str = "ziadost";
/// Odpoveď zberača od procesu 1.
pub const SUBOR_ODPOVEDE: &str = "odpoved";
/// **H252:** výmena spoločnej pamäte označení S3 – žiadosť vlákna S3 a odpoveď zberača od procesu 1.
pub const SUBOR_OZNACENI: &str = "oznacenia";
pub const SUBOR_ODPOVEDE_OZNACENI: &str = "oznacenia-odpoved";
/// **H338 (vlastník 20. 12.: zoznamy S3 chýbali na všetkých nových krabičkách – párovanie stálo počas skúšobných
/// filmov Hýfy):** značka vlákna S3 „prvé párovanie verejných zoznamov beží“ – proces 1 podľa nej zatvorí bránu
/// Hýfy ([`priprava_s3`], `crate::hyfa::StavKlica::s3_priprava`).
pub const SUBOR_PRIPRAVY: &str = "priprava-s3";
/// Značka platí, kým je mladšia – keď vlákno S3 zastane (teplo, sieť, pád procesu TV), Hýfa po tomto čase pokračuje.
pub const PRIPRAVA_PLATI: Duration = Duration::from_secs(10 * 60);
/// Vlákno S3 obnovuje značku najviac raz za tento čas (zápis do RAM, nie na kartu).
pub const PRIPRAVA_OBNOVA: Duration = Duration::from_secs(60);
/// Slot v pamäti S3 na karte.
pub const SLOT: &str = "krajiny";
/// **H251:** 1 MiB → 3 MiB – riadok pamäte ~50 B, pri 40 000 tituloch (H248) ~2 MB; nad 1 MiB by zápis zlyhal vždy
/// („priveľa údajov pre slot“) a nové krajiny by sa na kartu už neuložili.
pub const NAJVIAC_BAJTOV_SLOTU: usize = 3 << 20;
/// **H428:** slot pamäte jazykov na karte (riadky [`ZaznamJazyka`]).
pub const SLOT_JAZYKOV: &str = "jazyky";
/// **H428:** riadok jazyka ~70 B (s anglickým názvom), 40 000 titulov ~3 MB.
pub const NAJVIAC_BAJTOV_SLOTU_JAZYKOV: usize = 4 << 20;
/// **H428:** zberač odpovedal bez jazykov (starší zberač) – tituly len pre jazyk sa nepýtajú takto dlho.
pub const BEZ_JAZYKOV: Duration = Duration::from_secs(6 * 3600);
/// „Zatiaľ nezistené“ (server ešte hľadá) – znova najskôr o.
pub const ZNOVA_NEZISTENE: Duration = Duration::from_secs(10 * 60);
/// Bez odpovede na žiadosť (zberač nebeží, starý zberač) – vlákno sa prestane budiť po.
pub const CAKAT_NA_ODPOVED: Duration = Duration::from_secs(10 * 60);
/// Budenie vlákna, kým čaká na odpoveď.
pub const BUDIT_PRI_CAKANI: Duration = Duration::from_secs(15);

/// **H237:** žiadosť zberaču hneď, keď čaká aspoň toľko titulov (inak po [`TICHO_RADU`]).
pub const DAVKA: usize = 200;
/// **H237:** rad bez nového titulu aspoň takto dlho → žiadosť aj s menej ako [`DAVKA`] titulmi.
pub const TICHO_RADU: Duration = Duration::from_secs(10);
/// Budenie vlákna, keď je žiadosť hotová na odoslanie.
const BUDIT_HNED: Duration = Duration::from_millis(500);

/// **H224:** najviac titulov v rade na opýtanie (žiadosti po [`kk::NAJVIAC_V_ZIADOSTI`]).
pub const NAJVIAC_CHYBAJUCICH: usize = kk::NAJVIAC_V_ZIADOSTI * 20;
/// **H224:** najviac označení položiek v pamäti (ako pamäť párovania H214; **H248:** 40 000 – filmy a seriály po
/// 20 000).
pub const NAJVIAC_OZNACENI: usize = crate::s3_parovanie::NAJVIAC_V_PAMATI;

/// Druh titulu S3 pre zberač: film a seriál (diely a sezóny nie).
pub fn druh(d: &lyra_s3::DruhPolozky) -> Option<Druh> {
    match d {
        lyra_s3::DruhPolozky::Film => Some(Druh::Film),
        lyra_s3::DruhPolozky::Serial => Some(Druh::Serial),
        _ => None,
    }
}

/// Titul pre zberač zo súhrnu S3 (druh a čísla IMDb, TMDB); bez nich `None`.
pub fn titul(p: &lyra_s3::SuhrnPolozky) -> Option<Titul> {
    Titul::novy(druh(&p.druh)?, p.oznacenia.imdb.as_deref(), p.oznacenia.tmdb)
}

/// Stav krajín vlákna S3 (pamäť, tituly na opýtanie). `Debug` len počty.
pub struct Stav {
    pub pamat: Pamat,
    /// **H385:** zabudovaná tabuľka krajín z Wikidata (v skúškach predvolene žiadna – skúšky zberača sa nemenia)
    pub zabudovana: Option<&'static crate::krajiny_wikidata::Tabulka<'static>>,
    /// pamäť z karty už prečítaná
    pub nacitane: bool,
    /// pamäť zmenená – zapísať na kartu
    pub zmenene: bool,
    /// tituly bez údaja na opýtanie zberača
    pub chybajuce: BTreeSet<Titul>,
    /// opýtané („?“ alebo žiadosť na ceste) – znova najskôr po [`ZNOVA_NEZISTENE`]
    pub opytane: HashMap<Titul, Instant>,
    /// žiadosť zapísaná pre proces 1 – kedy (odpoveď ešte neprišla)
    pub cakam_od: Option<Instant>,
    /// **H224:** označenia položiek S3 z párovania (id → druh, ak je známy, a čísla TMDB a IMDb)
    pub oznacenia: HashMap<String, (Option<Druh>, lyra_s3::Oznacenia)>,
    /// **H237:** kedy do radu naposledy pribudol titul (dávky – [`TICHO_RADU`])
    pub pribudlo: Option<Instant>,
    /// **H428:** pamäť jazyka originálu a anglického názvu (slot [`SLOT_JAZYKOV`])
    pub jazyky: PamatJazykov,
    /// **H428:** pamäť jazykov zmenená – zapísať na kartu
    pub jazyky_zmenene: bool,
    /// **H428:** zberač odpovedal po starom (bez jazykov) – do tohto času sa pre samotný jazyk nepýta
    pub bez_jazykov_do: Option<Instant>,
    /// **H428:** počty jazykov z poslednej odpovede (s jazykom, nenájdených, nezistených); `None` = bez jazykov
    pub pocty_jazykov: Option<(usize, usize, usize)>,
}

impl Default for Stav {
    fn default() -> Self {
        Stav {
            pamat: Pamat::default(),
            zabudovana: if cfg!(test) { None } else { crate::krajiny_wikidata::zabudovana() },
            nacitane: false,
            zmenene: false,
            chybajuce: BTreeSet::new(),
            opytane: HashMap::new(),
            cakam_od: None,
            oznacenia: HashMap::new(),
            pribudlo: None,
            jazyky: PamatJazykov::default(),
            jazyky_zmenene: false,
            bez_jazykov_do: None,
            pocty_jazykov: None,
        }
    }
}

impl std::fmt::Debug for Stav {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Stav krajín ({:?}, {:?}, chýba {}, opýtané {}, označení {})",
            self.pamat,
            self.jazyky,
            self.chybajuce.len(),
            self.opytane.len(),
            self.oznacenia.len()
        )
    }
}

impl Stav {
    /// **H385:** čo krabička o titule vie: kódy z pamäte karty, inak zo zabudovanej tabuľky Wikidata
    /// ([`crate::krajiny_wikidata`]), inak „nenájdené“ z pamäte (opakovať po 30 dňoch); `None` = opýtať sa zberača.
    pub fn vysledok(&self, t: &Titul, dnes: u32) -> Option<Vysledok> {
        match self.pamat.vysledok(t, dnes) {
            Some(Vysledok::Kody(k)) => Some(Vysledok::Kody(k)),
            r => self.zabudovana.and_then(|z| z.kody(t)).map(|k| Vysledok::Kody(k.to_vec())).or(r),
        }
    }

    /// **H385:** výsledok titulu knižnice – kódy zo zabudovanej tabuľky sa zapamätajú pre zoznam Krajina pôvodu.
    fn vysledok_kniznice(&mut self, t: &Titul, dnes: u32) -> Option<Vysledok> {
        let r = self.vysledok(t, dnes);
        if let Some(Vysledok::Kody(k)) = &r {
            pridaj_zname_zabudovane(k);
        }
        r
    }

    /// **H428:** pýtať sa zberača aj na samotný jazyk? Nie, kým platí odpoveď starého zberača ([`BEZ_JAZYKOV`]).
    pub fn pyta_jazyky(&self, teraz: Instant) -> bool {
        self.bez_jazykov_do.is_none_or(|d| teraz >= d)
    }

    /// **H428:** jazyk titulu treba zistiť (pamäť jazykov ho nemá a zberač jazyky pozná alebo sa to nevie).
    fn jazyk_chyba(&self, t: &Titul, dnes: u32, teraz: Instant) -> bool {
        self.pyta_jazyky(teraz) && self.jazyky.vysledok(t, dnes).is_none()
    }

    /// Titul treba zberaču poslať – chýba krajina, alebo (**H428**) jazyk.
    fn treba_opytat(&self, t: &Titul, dnes: u32, teraz: Instant) -> bool {
        self.vysledok(t, dnes).is_none() || self.jazyk_chyba(t, dnes, teraz)
    }

    /// **Doplní krajiny** súhrnu bez krajiny podľa pamäte; neznámy titul (nie nedávno opýtaný) na opýtanie.
    /// **H224:** súhrn bez čísel TMDB a IMDb – čísla z pamäte označení párovania podľa id. **H428:** aj jazyk
    /// originálu a anglický názov z pamäte jazykov (len prázdne polia – údaj servera má prednosť).
    pub fn dopln(&mut self, p: &mut lyra_s3::SuhrnPolozky, dnes: u32, teraz: Instant) {
        let Some(t) = self.titul_polozky(p) else { return };
        let mut opytat = false;
        if p.krajiny.is_empty() {
            match self.vysledok_kniznice(&t, dnes) {
                Some(Vysledok::Kody(k)) => p.krajiny = k,
                Some(_) => {}
                None => opytat = true,
            }
        }
        let (jazyk, anglicky) = self.jazyky.udaje(&t);
        if p.jazyk_originalu.is_none() {
            p.jazyk_originalu = jazyk;
        }
        if p.anglicky_nazov.is_none() {
            p.anglicky_nazov = anglicky;
        }
        if opytat || self.jazyk_chyba(&t, dnes, teraz) {
            self.na_opytanie(t, teraz);
        }
    }

    /// Titul na opýtanie, ak nebol nedávno opýtaný a rad nie je plný.
    fn na_opytanie(&mut self, t: Titul, teraz: Instant) {
        let nedavno =
            self.opytane.get(&t).is_some_and(|&o| teraz.saturating_duration_since(o) < ZNOVA_NEZISTENE);
        if !nedavno && self.chybajuce.len() < NAJVIAC_CHYBAJUCICH && self.chybajuce.insert(t) {
            self.pribudlo = Some(teraz);
        }
    }

    /// **H224:** titul pre zberač – čísla zo súhrnu, inak z pamäte označení párovania podľa id (druh zo súhrnu).
    pub fn titul_polozky(&self, p: &lyra_s3::SuhrnPolozky) -> Option<Titul> {
        titul(p).or_else(|| {
            let (_, o) = self.oznacenia.get(&p.id)?;
            Titul::novy(druh(&p.druh)?, o.imdb.as_deref(), o.tmdb)
        })
    }

    /// **H224:** krajiny pôvodu titulu – zo súhrnu, inak z pamäte krajín (čísla zo súhrnu alebo z párovania);
    /// nevedno → prázdne.
    pub fn krajiny_titulu(&self, p: &lyra_s3::SuhrnPolozky, dnes: u32) -> Vec<String> {
        if !p.krajiny.is_empty() {
            return p.krajiny.clone();
        }
        match self.titul_polozky(p).and_then(|t| self.vysledok(&t, dnes)) {
            Some(Vysledok::Kody(k)) => k,
            _ => Vec::new(),
        }
    }

    /// **H428:** jazyk originálu titulu z pamäte jazykov (čísla zo súhrnu alebo z párovania); nevedno → `None`.
    pub fn jazyk_titulu(&self, p: &lyra_s3::SuhrnPolozky) -> Option<String> {
        self.titul_polozky(p).and_then(|t| self.jazyky.udaje(&t).0)
    }

    /// **H224:** označenia položky `id` z párovania (detail S3) – do pamäte označení; titul bez krajiny (známy druh)
    /// na opýtanie zberača. `druh` `None` = zápis z karty bez druhu (druh doplní súhrn alebo ďalšie párovanie).
    pub fn pridaj_oznacenia(
        &mut self,
        id: &str,
        druh: Option<Druh>,
        o: lyra_s3::Oznacenia,
        dnes: u32,
        teraz: Instant,
    ) {
        if o.ziadne() || id.is_empty() {
            return;
        }
        if self.oznacenia.len() >= NAJVIAC_OZNACENI && !self.oznacenia.contains_key(id) {
            return;
        }
        let druh = druh.or_else(|| self.oznacenia.get(id).and_then(|x| x.0));
        if let Some(t) = druh.and_then(|d| Titul::novy(d, o.imdb.as_deref(), o.tmdb))
            && (self.vysledok_kniznice(&t, dnes).is_none() || self.jazyk_chyba(&t, dnes, teraz))
        {
            self.na_opytanie(t, teraz);
        }
        self.oznacenia.insert(id.to_string(), (druh, o));
    }

    /// **H224:** rad na opýtanie z pamäte označení (tituly so známym druhom, bez údaja v pamäti krajín, nie nedávno
    /// opýtané) – po odpovedi zberača, aby žiadosti išli ďalej aj nad rámec radu.
    fn dopln_rad(&mut self, dnes: u32, teraz: Instant) {
        let tituly: Vec<Titul> = self
            .oznacenia
            .values()
            .filter_map(|(d, o)| Titul::novy((*d)?, o.imdb.as_deref(), o.tmdb))
            .filter(|t| self.treba_opytat(t, dnes, teraz) && !self.chybajuce.contains(t))
            .collect();
        for t in tituly {
            if self.chybajuce.len() >= NAJVIAC_CHYBAJUCICH {
                break;
            }
            self.na_opytanie(t, teraz);
        }
    }

    /// **H224:** krajiny sa ešte dopĺňajú – tituly čakajú na opýtanie alebo žiadosť čaká na odpoveď.
    pub fn doplna(&self, teraz: Instant) -> bool {
        !self.chybajuce.is_empty()
            || self.cakam_od.is_some_and(|o| teraz.saturating_duration_since(o) < CAKAT_NA_ODPOVED)
    }

    /// Pamäť z textu slotu karty.
    pub fn nacitaj(&mut self, t: Option<&str>) {
        self.pamat = Pamat::z_textu(t.unwrap_or_default());
        self.nacitane = true;
        // H224: tituly pridané na opýtanie pred načítaním (označenia z párovania) – známe z karty preč
        let (dnes, teraz) = (kk::dnes(), Instant::now());
        let chybajuce = std::mem::take(&mut self.chybajuce);
        self.chybajuce = chybajuce.into_iter().filter(|t| self.treba_opytat(t, dnes, teraz)).collect();
    }

    /// **H428:** pamäť jazykov z textu slotu karty (pred [`Self::nacitaj`] – tá podľa nej vyradí známe tituly).
    pub fn nacitaj_jazyky(&mut self, t: Option<&str>) {
        self.jazyky = PamatJazykov::z_textu(t.unwrap_or_default());
    }

    /// **H237:** o koľko je dávka hotová – hneď pri [`DAVKA`] tituloch, inak po [`TICHO_RADU`] od posledného
    /// pribudnutia (`ZERO` = hneď).
    fn do_davky(&self, teraz: Instant) -> Duration {
        if self.chybajuce.len() >= DAVKA {
            return Duration::ZERO;
        }
        self.pribudlo.map_or(Duration::ZERO, |t| (t + TICHO_RADU).saturating_duration_since(teraz))
    }

    /// **Žiadosť pre zberač:** najviac [`kk::NAJVIAC_V_ZIADOSTI`] chýbajúcich titulov (označia sa ako opýtané);
    /// nič na opýtanie, žiadosť už čaká alebo **H237** dávka ešte nie je hotová ([`DAVKA`], [`TICHO_RADU`]) → `None`.
    pub fn ziadost(&mut self, teraz: Instant) -> Option<Vec<u8>> {
        if self.cakam_od.is_some() || self.chybajuce.is_empty() || !self.do_davky(teraz).is_zero() {
            return None;
        }
        // H237: najviac jedna žiadosť titulov; ostatné ostávajú v rade na ďalšiu (predtým sa zahodili)
        let v: Vec<Titul> = self.chybajuce.iter().take(kk::NAJVIAC_V_ZIADOSTI).cloned().collect();
        for t in &v {
            self.chybajuce.remove(t);
            self.opytane.insert(t.clone(), teraz);
        }
        // opýtané staršie ako dvojnásobok čakania preč (pamäť nerastie)
        self.opytane.retain(|_, o| teraz.saturating_duration_since(*o) < ZNOVA_NEZISTENE * 2);
        self.cakam_od = Some(teraz);
        Some(kk::ziadost_do_bajtov(&v))
    }

    /// **Odpoveď zberača** → pamäť (kódy a nenájdené s dnešným dňom; „?“ = opýtať sa neskôr). Vráti počty
    /// (s kódmi, nenájdené, nezistené). **H428:** odpoveď s jazykmi aj do pamäte jazykov (počty v
    /// [`Self::pocty_jazykov`]); odpoveď bez jazykov (starý zberač) → pre samotný jazyk sa nepýta [`BEZ_JAZYKOV`].
    pub fn prijmi(&mut self, d: &[u8], dnes: u32, teraz: Instant) -> (usize, usize, usize) {
        self.cakam_od = None;
        let mut n = (0, 0, 0);
        let (mut nj, mut s_jazykmi, mut riadkov) = ((0, 0, 0), false, 0);
        for (t, r, j) in jz::odpoved_z_bajtov(d) {
            riadkov += 1;
            let mut neskor = false;
            match r {
                Vysledok::Kody(kody) => {
                    n.0 += 1;
                    self.pamat.pridaj(Zaznam { titul: t.clone(), kody, den: dnes, zdroj: "zberac".into() });
                    self.zmenene = true;
                }
                Vysledok::Nenajdene => {
                    n.1 += 1;
                    self.pamat.pridaj(Zaznam {
                        titul: t.clone(),
                        kody: Vec::new(),
                        den: dnes,
                        zdroj: "zberac".into(),
                    });
                    self.zmenene = true;
                }
                Vysledok::Nezistene => {
                    n.2 += 1;
                    neskor = true;
                }
            }
            match j {
                Some(VysledokJazyka::Zistene { jazyky, anglicky }) => {
                    s_jazykmi = true;
                    if jazyky.is_empty() {
                        nj.1 += 1;
                    } else {
                        nj.0 += 1;
                    }
                    self.jazyky.pridaj(ZaznamJazyka {
                        titul: t.clone(),
                        jazyky,
                        anglicky,
                        den: dnes,
                        zdroj: "zberac".into(),
                    });
                    self.jazyky_zmenene = true;
                }
                Some(VysledokJazyka::Nezistene) => {
                    s_jazykmi = true;
                    nj.2 += 1;
                    neskor = true;
                }
                None => {}
            }
            if neskor {
                self.opytane.insert(t, teraz);
            } else {
                self.opytane.remove(&t);
            }
        }
        if s_jazykmi {
            self.bez_jazykov_do = None;
            self.pocty_jazykov = Some(nj);
        } else if riadkov > 0 {
            self.bez_jazykov_do = Some(teraz + BEZ_JAZYKOV);
            self.pocty_jazykov = None;
        }
        // H224: ďalšie tituly z pamäte označení (celá knižnica) na ďalšiu žiadosť
        if self.chybajuce.is_empty() {
            self.dopln_rad(dnes, teraz);
        }
        n
    }

    /// O koľko zobudiť vlákno S3 (`None` = nebudiť): odpoveď sa čaká → každých [`BUDIT_PRI_CAKANI`] (najviac
    /// [`CAKAT_NA_ODPOVED`]); tituly na opýtanie a nehrá film → keď je dávka hotová (H237), najskôr o 500 ms.
    pub fn budenie(&self, teraz: Instant, hra_film: bool) -> Option<Duration> {
        match self.cakam_od {
            Some(o) if teraz.saturating_duration_since(o) < CAKAT_NA_ODPOVED => Some(BUDIT_PRI_CAKANI),
            Some(_) => None,
            None if !self.chybajuce.is_empty() && !hra_film => Some(self.do_davky(teraz).max(BUDIT_HNED)),
            None => None,
        }
    }
}

/// Kódy krajín, ktoré pamäť krabičky pozná – pre reláciu S3 (zoznam Krajina pôvodu v Náhodnom výbere).
static ZNAME_KODY: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Vlákno S3: kódy z pamäte (po načítaní z karty a po odpovedi zberača).
pub fn nastav_zname_kody(k: Vec<String>) {
    {
        let mut g = crate::posledna_sanca::zamkni(&ZNAME_KODY);
        *g = k;
    }
}

/// **H385:** kódy zo zabudovanej tabuľky Wikidata pre tituly knižnice tejto krabičky (bez zberača).
static ZNAME_ZABUDOVANE: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// **H385:** kódy titulu knižnice nájdené v zabudovanej tabuľke – do zoznamu Krajina pôvodu.
fn pridaj_zname_zabudovane(k: &[String]) {
    let mut g = crate::posledna_sanca::zamkni(&ZNAME_ZABUDOVANE);
    for x in k {
        if !g.contains(x) {
            g.insert(x.clone());
        }
    }
}

/// Relácia S3: kódy, ktoré pamäť krabičky pozná (**H385:** aj zo zabudovanej tabuľky pre tituly knižnice) –
/// zoradené, bez opakovania.
pub fn zname_kody() -> Vec<String> {
    let mut v: BTreeSet<String> = crate::posledna_sanca::zamkni(&ZNAME_KODY).iter().cloned().collect();
    v.extend(crate::posledna_sanca::zamkni(&ZNAME_ZABUDOVANE).iter().cloned());
    v.into_iter().collect()
}

/// Spoločný stav vlákna S3 a doplnku klienta.
pub type Zdielane = Arc<Mutex<Stav>>;

/// **Doplnok klienta S3** – krajiny súhrnov z pamäte krabičky ([`Stav::dopln`]).
pub fn doplnok(s: Zdielane) -> lyra_s3::Doplnok {
    Arc::new(move |p: &mut lyra_s3::SuhrnPolozky| {
        let mut g = crate::posledna_sanca::zamkni(&s);
        g.dopln(p, kk::dnes(), Instant::now());
    })
}

/// Zapíše súbor do `priecinok` atomicky (priečinok 0700, súbor 0600; dočasný súbor a premenovanie).
pub fn zapis_run(priecinok: &Path, meno: &str, d: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(priecinok)?;
    let novy = priecinok.join(format!("{meno}.novy"));
    let _ = std::fs::remove_file(&novy);
    let r =
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&novy).and_then(|mut f| {
            f.write_all(d)?;
            f.sync_all()
        });
    if let Err(e) = r.and_then(|_| std::fs::rename(&novy, priecinok.join(meno))) {
        let _ = std::fs::remove_file(&novy);
        return Err(e);
    }
    Ok(())
}

/// Odpoveď od procesu 1 – prečíta a zmaže (najviac [`kk::NAJVIAC_BAJTOV`]); nie je → `None`.
pub fn vezmi_odpoved(priecinok: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let p = priecinok.join(SUBOR_ODPOVEDE);
    let mut d = Vec::new();
    std::fs::File::open(&p).ok()?.take(kk::NAJVIAC_BAJTOV as u64).read_to_end(&mut d).ok()?;
    let _ = std::fs::remove_file(&p);
    Some(d)
}

/// **H252:** odpoveď zberača na výmenu označení (od procesu 1) – prečíta a zmaže.
pub fn vezmi_odpoved_oznaceni(priecinok: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let p = priecinok.join(SUBOR_ODPOVEDE_OZNACENI);
    let mut d = Vec::new();
    std::fs::File::open(&p)
        .ok()?
        .take(sklenik_korene::oznacenia_s3::NAJVIAC_BAJTOV as u64)
        .read_to_end(&mut d)
        .ok()?;
    let _ = std::fs::remove_file(&p);
    Some(d)
}

/// Priečinok pre proces 1 v prevádzke.
pub fn priecinok_run() -> PathBuf {
    PathBuf::from(PRIECINOK_RUN)
}

/// **H338:** platí značka prvého párovania s vekom `vek`? Bez značky, priveľa rokov alebo čas zo zlej budúcnosti
/// (hodiny posunuté späť) = nie – Hýfa radšej pokračuje, než by čakala na zabudnutú značku.
pub fn priprava_plati(vek: Option<Duration>) -> bool {
    vek.is_some_and(|v| v < PRIPRAVA_PLATI)
}

/// **H338:** proces 1 – beží vo vlákne S3 prvé párovanie verejných zoznamov (čerstvá značka v `priecinok`)?
pub fn priprava_v(priecinok: &Path) -> bool {
    let vek = std::fs::metadata(priecinok.join(SUBOR_PRIPRAVY))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok());
    priprava_plati(vek)
}

/// **H338:** [`priprava_v`] v prevádzkovom priečinku (brána Hýfy v hlavnej slučke KLÍČA).
pub fn priprava_s3() -> bool {
    priprava_v(&priecinok_run())
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H338:** značka prvého párovania platí len čerstvá; bez značky nie.
    #[test]
    fn h338_znacka_pripravy_platnost() {
        assert!(!priprava_plati(None));
        assert!(priprava_plati(Some(Duration::ZERO)));
        assert!(priprava_plati(Some(PRIPRAVA_PLATI - Duration::from_secs(1))));
        assert!(!priprava_plati(Some(PRIPRAVA_PLATI)));
        assert!(PRIPRAVA_OBNOVA * 3 < PRIPRAVA_PLATI, "obnova musí stihnúť skôr, než značka vyprší");
        let d = std::env::temp_dir().join(format!("h338-priprava-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert!(!priprava_v(&d), "bez priečinka nie");
        zapis_run(&d, SUBOR_PRIPRAVY, b"1\n").unwrap();
        assert!(priprava_v(&d), "čerstvá značka platí");
        std::fs::remove_file(d.join(SUBOR_PRIPRAVY)).unwrap();
        assert!(!priprava_v(&d));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H428:** stav ako pri staršom zberači bez jazykov – skúšky H217 až H385 overujú správanie krajín samotných
    /// (pre samotný jazyk sa nepýta).
    fn bez_jazykov(s: &mut Stav) {
        s.bez_jazykov_do = Some(Instant::now() + Duration::from_secs(1 << 24));
    }

    fn suhrn(id: &str, kind: &str, ozn: &str) -> lyra_s3::SuhrnPolozky {
        let t = format!(r#"{{"id":"{id}","kind":"{kind}","title":"T"{ozn}}}"#);
        lyra_s3::typy::rozober_suhrn(&orchidea_media::json::rozober(t.as_bytes()).unwrap()).unwrap()
    }

    /// Doplnenie z pamäte, opýtanie neznámych (bez mien), odpoveď do pamäte a na kartu, „?“ znova o 10 min,
    /// budenie len pri čakaní.
    #[test]
    fn h217_krajiny_doplnenie_ziadost_odpoved() {
        let d = kk::den_z_datumu("2026-12-11").unwrap();
        let t0 = Instant::now();
        let mut s = Stav::default();
        bez_jazykov(&mut s);
        s.nacitaj(Some("tt0099785|771-film|US|2026-12-11|zberac\n"));
        let mut a = suhrn("a", "movie", r#","tmdb_id":771"#);
        s.dopln(&mut a, d, t0);
        assert_eq!(a.krajiny, ["US"], "podľa TMDB filmu");
        let mut b = suhrn("b", "series", r#","tmdb_id":1399,"imdb_id":"tt0944947""#);
        let mut c = suhrn("c", "movie", r#","imdb_id":"tt0167331""#);
        let mut bez = suhrn("x", "movie", "");
        let mut diel = suhrn("e", "episode", r#","tmdb_id":5"#);
        for p in [&mut b, &mut c, &mut bez, &mut diel] {
            s.dopln(p, d, t0);
        }
        assert!(b.krajiny.is_empty() && bez.krajiny.is_empty());
        assert_eq!(s.chybajuce.len(), 2, "bez čísel a diely sa nepýtajú");
        assert_eq!(s.budenie(t0, true), None, "počas filmu nič");
        // H237: dávka – 2 tituly počkajú na ticho radu
        assert_eq!(s.budenie(t0, false), Some(TICHO_RADU));
        assert_eq!(s.ziadost(t0), None);
        let t0 = t0 + TICHO_RADU;
        assert_eq!(s.budenie(t0, false), Some(Duration::from_millis(500)));
        let z = s.ziadost(t0).unwrap();
        assert_eq!(z, b"film|tt0167331|-\nserial|tt0944947|1399\n");
        assert!(!String::from_utf8_lossy(&z).contains('T'), "bez názvov");
        assert_eq!(s.ziadost(t0), None, "druhá žiadosť až po odpovedi");
        assert_eq!(s.budenie(t0, false), Some(BUDIT_PRI_CAKANI));
        assert_eq!(s.budenie(t0 + CAKAT_NA_ODPOVED, false), None);
        // opýtaný titul sa hneď znova nepýta
        s.dopln(&mut c, d, t0 + Duration::from_secs(5));
        assert!(s.chybajuce.is_empty());
        let n =
            s.prijmi(b"serial|tt0944947|1399|US,GB\nfilm|tt0167331|-|?\n", d, t0 + Duration::from_secs(60));
        assert_eq!(n, (1, 0, 1));
        assert!(s.zmenene && s.cakam_od.is_none());
        s.dopln(&mut b, d, t0);
        assert_eq!(b.krajiny, ["US", "GB"]);
        // „?“ znova až o 10 min
        s.dopln(&mut c, d, t0 + Duration::from_secs(120));
        assert!(s.chybajuce.is_empty());
        s.dopln(&mut c, d, t0 + Duration::from_secs(60) + ZNOVA_NEZISTENE);
        assert_eq!(s.chybajuce.len(), 1);
        // pamäť na kartu a späť
        let mut s2 = Stav::default();
        bez_jazykov(&mut s2);
        s2.nacitaj(Some(&s.pamat.riadky()));
        let mut b2 = suhrn("b", "series", r#","tmdb_id":1399"#);
        s2.dopln(&mut b2, d, t0);
        assert_eq!(b2.krajiny, ["US", "GB"]);
        assert_eq!(s2.pamat.vsetky_kody(), ["GB", "US"]);
        assert!(!format!("{s:?}").contains("0944947"));
    }

    /// **H224:** súhrn zo zoznamu knižnice bez čísel – čísla z párovania podľa id: žiadosť zberaču, krajiny do
    /// súhrnu aj pre filter (pamäť krajín, nie súhrn); zápis z karty bez druhu sa nepýta, kým druh nedodá párovanie;
    /// po odpovedi ďalšie tituly z pamäte označení (nad rámec radu).
    #[test]
    fn h224_oznacenia_z_parovania() {
        let d = kk::den_z_datumu("2026-12-11").unwrap();
        let t0 = Instant::now();
        let mut s = Stav::default();
        bez_jazykov(&mut s);
        s.nacitaj(Some("tt0099785|771-film|US|2026-12-11|zberac\n"));
        let oz =
            |tmdb: Option<u64>, imdb: Option<&str>| lyra_s3::Oznacenia { tmdb, imdb: imdb.map(String::from) };
        // z karty bez druhu: v pamäti, ale na opýtanie nie
        s.pridaj_oznacenia("a", None, oz(Some(771), None), d, t0);
        s.pridaj_oznacenia("b", None, oz(Some(1399), None), d, t0);
        assert!(s.chybajuce.is_empty());
        let a = suhrn("a", "movie", "");
        assert_eq!(s.krajiny_titulu(&a, d), ["US"], "z pamäte krajín podľa čísla z párovania");
        assert!(a.krajiny.is_empty(), "súhrn servera krajinu nemá");
        let mut a2 = a.clone();
        s.dopln(&mut a2, d, t0);
        assert_eq!(a2.krajiny, ["US"]);
        // druh zo súhrnu stačí – súhrn seriálu b ide na opýtanie
        let mut b = suhrn("b", "series", "");
        s.dopln(&mut b, d, t0);
        assert!(b.krajiny.is_empty() && s.chybajuce.len() == 1);
        // párovanie dodá druh: na opýtanie aj bez súhrnu
        s.pridaj_oznacenia("c", Some(Druh::Film), oz(None, Some("tt0167331")), d, t0);
        s.pridaj_oznacenia("x", Some(Druh::Film), oz(None, None), d, t0);
        assert_eq!(s.chybajuce.len(), 2, "bez čísel nič");
        assert!(s.doplna(t0));
        let z = s.ziadost(t0 + TICHO_RADU).unwrap();
        assert_eq!(z, b"film|tt0167331|-\nserial|-|1399\n");
        // rad plný → ďalšie po odpovedi z pamäte označení
        s.pridaj_oznacenia("e", Some(Druh::Film), oz(Some(5), None), d, t0);
        s.chybajuce.clear();
        s.prijmi(b"film|tt0167331|-|NZ\nserial|-|1399|US,GB\n", d, t0 + Duration::from_secs(30));
        assert_eq!(s.krajiny_titulu(&suhrn("c", "movie", ""), d), ["NZ"]);
        assert_eq!(s.krajiny_titulu(&b, d), ["US", "GB"]);
        assert_eq!(s.chybajuce.len(), 1, "e z pamäte označení");
        assert!(!format!("{s:?}").contains("1399"));
    }

    /// **H237** (denník 02 12. 12.: žiadosti krajín po 1 titule): tituly z dopĺňania po jednom – žiadosť až pri
    /// [`DAVKA`] tituloch (hneď), menej po [`TICHO_RADU`] bez nového titulu (každý nový ho posunie); najviac
    /// [`kk::NAJVIAC_V_ZIADOSTI`] v žiadosti, zvyšok ostáva na ďalšiu.
    #[test]
    fn h237_ziadosti_po_davkach() {
        let d = kk::den_z_datumu("2026-12-12").unwrap();
        let t0 = Instant::now();
        let mut s = Stav::default();
        s.nacitaj(None);
        let oz = |n: u64| lyra_s3::Oznacenia { tmdb: Some(n), imdb: None };
        // dopĺňanie: titul za sekundu – nikdy ticho 10 s, žiadosť až pri 200
        for i in 0..DAVKA as u64 - 1 {
            let t = t0 + Duration::from_secs(i);
            s.pridaj_oznacenia(&format!("m{i}"), Some(Druh::Film), oz(i + 1), d, t);
            assert_eq!(s.ziadost(t), None, "{i}: dávka ešte nie je");
            assert_eq!(s.budenie(t, false), Some(TICHO_RADU), "{i}");
        }
        let t = t0 + Duration::from_secs(DAVKA as u64);
        s.pridaj_oznacenia("m-posledny", Some(Druh::Film), oz(9_999), d, t);
        assert_eq!(s.budenie(t, false), Some(Duration::from_millis(500)));
        let z = s.ziadost(t).unwrap();
        assert_eq!(z.iter().filter(|&&b| b == b'\n').count(), DAVKA);
        // nad najviac v žiadosti: zvyšok ostáva v rade (po odpovedi ďalšia žiadosť)
        let mut s = Stav::default();
        s.nacitaj(None);
        for i in 0..kk::NAJVIAC_V_ZIADOSTI as u64 + 50 {
            s.pridaj_oznacenia(&format!("x{i}"), Some(Druh::Film), oz(i + 1), d, t0);
        }
        let z = s.ziadost(t0).unwrap();
        assert_eq!(z.iter().filter(|&&b| b == b'\n').count(), kk::NAJVIAC_V_ZIADOSTI);
        assert_eq!(s.chybajuce.len(), 50);
        s.prijmi(b"", d, t0 + Duration::from_secs(20));
        assert!(s.ziadost(t0 + Duration::from_secs(20)).is_some(), "zvyšok po odpovedi (ticho už bolo)");
    }

    /// **H385:** bez zberača – titul bez kódov v pamäti karty dostane krajiny zo zabudovanej tabuľky (TMDB a druh,
    /// inak IMDb) a zberaču sa neposiela; kódy z pamäte karty majú prednosť; „nenájdené“ zo zberača tabuľka prebije;
    /// kódy titulov knižnice idú do zoznamu Krajina pôvodu.
    #[test]
    fn h385_zabudovana_tabulka_bez_zberaca() {
        let d = kk::den_z_datumu("2026-12-23").unwrap();
        let t0 = Instant::now();
        let data = crate::krajiny_wikidata::skusky::tabulka(
            &[&["US"], &["CZ"], &["GB", "US"]],
            [&[(771, 2), (8_888, 1)], &[(1399, 0)], &[(167_331, 1)]],
        );
        let tab: &'static _ = Box::leak(Box::new(
            crate::krajiny_wikidata::Tabulka::z_bajtov(Box::leak(data.into_boxed_slice())).unwrap(),
        ));
        let mut s = Stav { zabudovana: Some(tab), ..Stav::default() };
        bez_jazykov(&mut s);
        // karta: 771 má kódy (prednosť), 8888 „nenájdené“ zo zberača (tabuľka ho prebije)
        s.nacitaj(Some("-|771-film|FR|2026-12-23|zberac\n-|8888-film|-|2026-12-23|zberac\n"));
        let mut a = suhrn("a", "movie", r#","tmdb_id":771"#);
        let mut b = suhrn("b", "series", r#","tmdb_id":1399"#);
        let mut c = suhrn("c", "movie", r#","imdb_id":"tt0167331""#);
        let mut e = suhrn("e", "movie", r#","tmdb_id":8888"#);
        let mut x = suhrn("x", "movie", r#","tmdb_id":5"#);
        for p in [&mut a, &mut b, &mut c, &mut e, &mut x] {
            s.dopln(p, d, t0);
        }
        assert_eq!(a.krajiny, ["FR"], "pamäť karty s kódmi má prednosť");
        assert_eq!(b.krajiny, ["US"], "seriál podľa TMDB z tabuľky");
        assert_eq!(c.krajiny, ["CZ"], "podľa IMDb z tabuľky");
        assert_eq!(e.krajiny, ["CZ"], "nenájdené zo zberača – tabuľka vie");
        assert!(x.krajiny.is_empty());
        assert_eq!(s.chybajuce.len(), 1, "zberaču len titul, ktorý nevie ani tabuľka");
        assert_eq!(s.krajiny_titulu(&suhrn("b", "series", r#","tmdb_id":1399"#), d), ["US"]);
        // z párovania (bez súhrnu): titul z tabuľky sa nepýta
        s.pridaj_oznacenia(
            "p",
            Some(Druh::Serial),
            lyra_s3::Oznacenia { tmdb: Some(1399), imdb: None },
            d,
            t0,
        );
        assert_eq!(s.chybajuce.len(), 1);
        let z = zname_kody();
        assert!(["CZ", "US"].iter().all(|k| z.iter().any(|x| x == k)), "{z:?}");
        assert!(z.windows(2).all(|w| w[0] < w[1]), "zoradené bez opakovania");
    }

    /// **H428:** jazyk originálu a anglický názov (vymyslené názvy) – titul so známou krajinou, ale bez jazyka, ide
    /// zberaču tiež; pamäť jazykov do súhrnu (údaj servera má prednosť); odpoveď s jazykmi do pamäte; pamäť na kartu
    /// a späť; odpoveď starého zberača (bez jazykov) → pre samotný jazyk sa [`BEZ_JAZYKOV`] nepýta.
    #[test]
    fn h428_jazyky_doplnenie_odpoved_a_stary_zberac() {
        let d = kk::den_z_datumu("2026-12-25").unwrap();
        let t0 = Instant::now();
        let mut s = Stav::default();
        s.nacitaj_jazyky(Some("-|772-film|fr|French Invented|2026-12-25|zberac\n"));
        s.nacitaj(Some("-|771-film|US|2026-12-25|zberac\n-|772-film|FR|2026-12-25|zberac\n"));
        let mut a = suhrn("a", "movie", r#","tmdb_id":771"#);
        s.dopln(&mut a, d, t0);
        assert_eq!(a.krajiny, ["US"]);
        assert_eq!((a.jazyk_originalu.as_deref(), a.anglicky_nazov.as_deref()), (None, None));
        assert_eq!(s.chybajuce.len(), 1, "krajina známa, jazyk nie – zberaču");
        let mut b = suhrn("b", "movie", r#","tmdb_id":772"#);
        s.dopln(&mut b, d, t0);
        assert_eq!(
            (b.jazyk_originalu.as_deref(), b.anglicky_nazov.as_deref()),
            (Some("fr"), Some("French Invented"))
        );
        assert_eq!(s.chybajuce.len(), 1, "všetko známe – nepýta sa");
        let mut c = suhrn("c", "movie", r#","tmdb_id":772,"original_language":"it""#);
        s.dopln(&mut c, d, t0);
        assert_eq!(c.jazyk_originalu.as_deref(), Some("it"), "údaj servera má prednosť");
        assert_eq!(s.ziadost(t0 + TICHO_RADU).unwrap(), b"film|-|771\n");
        let n = s.prijmi(b"film|-|771|US|en|Invented%20Title\n", d, t0 + TICHO_RADU);
        assert_eq!((n, s.pocty_jazykov), ((1, 0, 0), Some((1, 0, 0))));
        assert!(s.jazyky_zmenene && s.pyta_jazyky(t0 + TICHO_RADU));
        let mut a2 = suhrn("a", "movie", r#","tmdb_id":771"#);
        s.dopln(&mut a2, d, t0 + TICHO_RADU);
        assert_eq!(
            (a2.jazyk_originalu.as_deref(), a2.anglicky_nazov.as_deref()),
            (Some("en"), Some("Invented Title"))
        );
        assert!(s.chybajuce.is_empty());
        assert_eq!(s.jazyk_titulu(&suhrn("a", "movie", r#","tmdb_id":771"#)).as_deref(), Some("en"));
        // pamäť jazykov na kartu a späť
        let mut s2 = Stav::default();
        s2.nacitaj_jazyky(Some(&s.jazyky.riadky()));
        let t771 = Titul::novy(Druh::Film, None, Some(771)).unwrap();
        assert_eq!(s2.jazyky.udaje(&t771), (Some("en".into()), Some("Invented Title".into())));
        assert!(!format!("{s:?}").contains("771") && !format!("{s:?}").contains("Invented"));
        // starý zberač: odpoveď bez jazykov → pre samotný jazyk nič, kým neuplynie BEZ_JAZYKOV
        let mut s3 = Stav::default();
        s3.nacitaj(Some("-|771-film|US|2026-12-25|zberac\n"));
        let mut e = suhrn("e", "movie", r#","tmdb_id":5"#);
        s3.dopln(&mut e, d, t0);
        s3.chybajuce.retain(|t| t.tmdb == Some(5));
        assert_eq!(s3.ziadost(t0 + TICHO_RADU).unwrap(), b"film|-|5\n");
        s3.prijmi(b"film|-|5|DE\n", d, t0 + TICHO_RADU);
        assert_eq!(s3.pocty_jazykov, None);
        assert!(!s3.pyta_jazyky(t0 + TICHO_RADU) && s3.pyta_jazyky(t0 + TICHO_RADU + BEZ_JAZYKOV));
        let mut a3 = suhrn("a", "movie", r#","tmdb_id":771"#);
        s3.dopln(&mut a3, d, t0 + Duration::from_secs(60));
        assert!(s3.chybajuce.is_empty(), "starý zberač – samotný jazyk sa nepýta");
        s3.dopln(&mut a3, d, t0 + TICHO_RADU + BEZ_JAZYKOV);
        assert_eq!(s3.chybajuce.len(), 1, "po čase skúsi znova (zberač mohol dostať aktualizáciu)");
    }

    #[test]
    fn h217_subory_run() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("orchidea-h217-run-{n}"));
        assert_eq!(vezmi_odpoved(&d), None);
        zapis_run(&d, SUBOR_ODPOVEDE, b"film|tt0099785|771|US\n").unwrap();
        assert_eq!(vezmi_odpoved(&d).unwrap(), b"film|tt0099785|771|US\n");
        assert_eq!(vezmi_odpoved(&d), None, "prečítaná odpoveď preč");
        let _ = std::fs::remove_dir_all(&d);
    }
}
