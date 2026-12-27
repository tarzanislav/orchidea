//! **H212 – verejné tematické zoznamy, krok 1: výťah z krabičky vlastníka** (rozhodnutie vlastníka 11. 12.
//! 08:28–08:30; balík a cesta na zberač [`sklenik_korene::verejne`]). Na krabičke so zapnutým prepínačom
//! `vytah_verejnych_zoznamov=ano` (SKLENIK.TXT, predvolene nie) vlákno S3 **raz za deň v pokoji** prečíta tematické
//! zoznamy vlastníka (Moje zoznamy, ktoré zodpovedajú pravidlám tematických zoznamov – súbor
//! `TEMATICKE-ZOZNAMY.TXT` zo zberača, inak zabudované pravidlá H206; bez ohľadu na obdobie a voľby zobrazenia)
//! a pri každom titule zistí **druh** (film | serial – len celé seriály, diely a sezóny sa vynechajú), **TMDB**,
//! **IMDb**, názov a rok. Výsledok dá ako balík do `/run/sklenik/verejne-zoznamy/balik`; proces 1 ho pošle zberaču
//! (`domov_zberaca::posli_verejne`), ten ho zapíše do `MERANIA\_verejne-zoznamy\<MENO>.TXT`.
//!
//! - **Označenia:** najprv zo súhrnu titulu v zozname (`GET /lists/{id}` – či ich server dáva, nevedno **\[H\]**),
//!   potom z pamäte na karte (slot [`SLOT`]: id S3 → TMDB, IMDb), nakoniec z detailu (`GET /items/{id}` – **\[F\]
//!   denník 02:** `tmdb_id`, `imdb_id`, `external_ids`). Pamäť → ďalšie dni sa pýtajú len nové tituly; titul bez
//!   označení v detaile sa skúsi znova najskôr o [`ZNOVA_BEZ_ID_DNI`] dní. Najviac [`NAJVIAC_DETAILOV_ZA_DEN`]
//!   detailov za deň (zvyšok bez id, dokončí sa ďalší deň).
//! - **Chladný systém:** jedna žiadosť na server najviac raz za [`TEMPO`] a len v pokoji – nehrá žiadny film, krabička
//!   nie je teplá, detail nie je otvorený a od posledného príkazu relácie aj klávesu ubehlo [`POKOJ`] (podmienky
//!   ako zber Náhodného výberu H181 D1). Prerušený výťah pokračuje, keď je znova pokoj (stav v pamäti procesu).
//!   Hotový deň → ďalšie budenie o polnoci (jedno za deň).
//! - **Súkromie:** do denníka len počty – nikdy mená zoznamov, nadpisy ani názvy titulov; `Debug` bez obsahu. Jeden
//!   riadok ([`VytahVerejnych`] pri konci) povie, **aké polia s označeniami server poslal** (mená kľúčov a počty).
//!
//! Táto časť je čistá (bez siete, karty a hodín) – vlákno S3 ju volá z `s3.rs` cez [`ZdrojS3`].

use std::collections::HashMap;
use std::time::Duration;

use lyra_s3::{DruhPolozky, Oznacenia, PoliaOznaceni};
use orchidea_lokalizacia::kalendar::Den;
use orchidea_tv::s3::tematicke as tz;
use sklenik_korene::verejne as kv;

/// Pokoj pred krokom výťahu – od posledného príkazu relácie S3 aj klávesu ovládača.
pub const POKOJ: Duration = Duration::from_secs(120);
/// Najviac jedna žiadosť na server S3 za tento čas.
pub const TEMPO: Duration = Duration::from_secs(2);
/// Teplá krabička alebo film – znova o minútu.
pub const ZNOVA_O: Duration = Duration::from_secs(60);
/// Čas zo siete ešte nie je – znova o 10 min.
pub const BEZ_CASU_ZNOVA: Duration = Duration::from_secs(600);
/// Prvý odklad po chybe servera (zdvojuje sa); po [`NAJVIAC_CHYB`] chybách za sebou sa dnešný výťah vzdá.
pub const ODKLAD_PO_CHYBE: Duration = Duration::from_secs(60);
pub const NAJVIAC_CHYB: u32 = 5;
/// **A256:** po [`NAJVIAC_CHYB`] chybách servera za sebou ďalší pokus o 2 h (nie až zajtra – denník 02 12. 12. 19:59).
pub const ODKLAD_PO_VZDANI: Duration = Duration::from_secs(2 * 3600);
/// Najviac detailov (otázok na označenia) za deň. **H460 (posudok D1):** 3000 → 20 – automatické otázky na server
/// S3 len v malom množstve (autor servera 26. 12.: minimum požiadaviek); v prevádzke 0 (párovanie podľa názvu).
pub static NAJVIAC_DETAILOV_ZA_DEN: usize = if cfg!(test) { 20 } else { 0 };
/// Titul, ktorý v detaile označenia nemal, sa skúsi znova najskôr po toľkých dňoch.
pub const ZNOVA_BEZ_ID_DNI: i64 = 7;
/// **H254 N1:** chyba siete (nie servera) – sieť nedostupná, čas vypršal; nepočíta sa do vzdania.
pub fn je_chyba_siete(druh: &str) -> bool {
    druh.contains("sieť") || druh.contains("čas vypršal") || druh.contains("neodpovedá")
}

/// Balík pre proces 1 (v pamäti, len root).
pub const PRIECINOK_BALIKA: &str = "/run/sklenik/verejne-zoznamy";
pub const SUBOR_BALIKA: &str = "balik";
/// Slot v pamäti S3 na karte: deň posledného výťahu a pamäť označení.
pub const SLOT: &str = "verejne-vytah";
pub const NAJVIAC_BAJTOV_SLOTU: usize = 1 << 20;
/// Najviac titulov v pamäti označení.
pub const NAJVIAC_V_PAMATI: usize = 20_000;

/// **Balík pre proces 1:** `priecinok/balik` (priečinok 0700, súbor 0600; dočasný súbor a premenovanie – proces 1
/// nikdy neprečíta polovicu). Nový výťah prepíše starý neodoslaný.
pub fn zapis_balik(priecinok: &std::path::Path, b: &kv::Balik) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(priecinok)?;
    let cesta = priecinok.join(SUBOR_BALIKA);
    let novy = priecinok.join("balik.novy");
    let _ = std::fs::remove_file(&novy);
    let r =
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&novy).and_then(|mut f| {
            f.write_all(&b.do_bajtov())?;
            f.sync_all()
        });
    if let Err(e) = r.and_then(|_| std::fs::rename(&novy, &cesta)) {
        let _ = std::fs::remove_file(&novy);
        return Err(e);
    }
    Ok(())
}

/// Druh titulu vo verejnom zozname.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    Film,
    Serial,
}

impl Druh {
    pub fn text(self) -> &'static str {
        match self {
            Druh::Film => "film",
            Druh::Serial => "serial",
        }
    }
}

/// Titul výťahu. `Debug` bez názvu a bez označení.
#[derive(Clone, PartialEq, Eq)]
pub struct Titul {
    /// id položky na serveri S3 (do súboru nejde)
    pub id: String,
    pub druh: Druh,
    pub oznacenia: Oznacenia,
    pub nazov: String,
    pub rok: Option<u32>,
}

impl std::fmt::Debug for Titul {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Titul({:?}, {:?})", self.druh, self.oznacenia)
    }
}

/// Názov do riadku: „|“ a riadiace znaky → medzera, viac medzier → jedna; prázdny → „-“.
fn cisty_nazov(t: &str) -> String {
    let t: String = t.chars().map(|c| if c == '|' || c.is_control() { ' ' } else { c }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() { "-".into() } else { t }
}

/// Riadok titulu: `film | tmdb:771 | imdb:tt0099785 | Sám doma | 1990`.
pub fn riadok(t: &Titul) -> String {
    format!(
        "{} | tmdb:{} | imdb:{} | {} | {}",
        t.druh.text(),
        t.oznacenia.tmdb.map_or("-".into(), |n| n.to_string()),
        t.oznacenia.imdb.as_deref().unwrap_or("-"),
        cisty_nazov(&t.nazov),
        t.rok.map_or("-".into(), |r| r.to_string())
    )
}

/// Text súboru zoznamu (UTF-8, CRLF): hlavička s nadpisom, dátumom výťahu a počtami, potom riadok na titul.
pub fn text_suboru(nadpis: &str, tituly: &[Titul], den: Den) -> String {
    let bez_id = tituly.iter().filter(|t| t.oznacenia.ziadne()).count();
    let mut s = format!(
        "# {} – odporúčania ORCHIDEA (výťah {}. {}. {}, titulov {}, bez id {bez_id})\r\n",
        cisty_nazov(nadpis),
        den.den,
        den.mesiac,
        den.rok,
        tituly.len()
    );
    for t in tituly {
        s += &riadok(t);
        s += "\r\n";
    }
    s
}

/// Server S3 pre výťah (v prevádzke `lyra_s3::Klient`; chyba = krátky druh bez adresy a odklad servera).
pub trait ZdrojS3 {
    fn zoznamy(&mut self) -> Result<Vec<lyra_s3::ZoznamServera>, ChybaZdroja>;
    fn zoznam(
        &mut self,
        id: &str,
    ) -> Result<(lyra_s3::TitulyZoznamu, Vec<Oznacenia>, PoliaOznaceni), ChybaZdroja>;
    fn detail(&mut self, id: &str) -> Result<(lyra_s3::SuhrnPolozky, Oznacenia, PoliaOznaceni), ChybaZdroja>;
}

/// Chyba servera pre výťah: druh (do denníka) a odklad, ktorý žiada server (`Retry-After`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChybaZdroja {
    pub druh: String,
    pub opakovat_po: Option<Duration>,
}

/// Zoznam na výťah: id na serveri, meno súboru a nadpis. `Debug` bez mena a nadpisu.
#[derive(Clone, PartialEq, Eq)]
struct Ciel {
    id: String,
    meno_suboru: String,
    nadpis: String,
}

impl std::fmt::Debug for Ciel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ciel(…)")
    }
}

/// **Tematické zoznamy na výťah:** každé pravidlo (v poradí) → prvý zodpovedajúci zoznam (vlastné zoznamy pred
/// zdieľanými; obľúbené a chcem vidieť nie), každý zoznam a meno súboru najviac raz.
fn ciele(pravidla: &[tz::PravidloZoznamu], zoznamy: &[lyra_s3::ZoznamServera]) -> Vec<Ciel> {
    use lyra_s3::DruhZoznamuServera as D;
    let mut kandidati: Vec<&lyra_s3::ZoznamServera> = zoznamy
        .iter()
        .filter(|z| !matches!(z.druh, D::Oblubene | D::ChcemVidiet) && z.meno.is_some())
        .collect();
    kandidati.sort_by_key(|z| !z.vlastny);
    let mut v: Vec<Ciel> = Vec::new();
    for p in pravidla {
        let Some(meno_suboru) = kv::meno_suboru(p.kluc()) else { continue };
        let Some(z) = kandidati.iter().find(|z| z.meno.as_deref().is_some_and(|m| p.zodpoveda(m))) else {
            continue;
        };
        if v.iter().any(|c| c.id == z.id || c.meno_suboru == meno_suboru) {
            continue;
        }
        v.push(Ciel { id: z.id.clone(), meno_suboru, nadpis: p.nadpis.clone() });
    }
    v
}

/// Záznam pamäte označení: označenia z detailu a deň otázky (dni od 1970).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Zapamatane {
    oznacenia: Oznacenia,
    den: i64,
}

/// Pamäť označení na karte: prvý riadok `hotovo=<dni od 1970 posledného hotového výťahu>`, potom
/// `id<TAB>tmdb|-<TAB>imdb|-<TAB>dni`. Poškodené riadky sa vynechajú.
fn pamat_z_textu(t: &str) -> (Option<i64>, HashMap<String, Zapamatane>) {
    let mut hotovy = None;
    let mut m = HashMap::new();
    for r in t.lines() {
        if let Some(d) = r.strip_prefix("hotovo=") {
            hotovy = d.trim().parse().ok();
            continue;
        }
        // **A256:** starý riadok `den=` zapisovalo aj vzdanie po chybách – nečíta sa (výťah sa dnes zopakuje)
        if r.starts_with("den=") {
            continue;
        }
        let p: Vec<&str> = r.split('\t').collect();
        let [id, tmdb, imdb, den] = p.as_slice() else { continue };
        let Ok(den) = den.trim().parse::<i64>() else { continue };
        if id.is_empty() || id.chars().any(char::is_control) || m.len() >= NAJVIAC_V_PAMATI {
            continue;
        }
        let tmdb = tmdb.parse::<u64>().ok().filter(|&n| n > 0);
        let imdb =
            (imdb.starts_with("tt") && imdb.len() <= 12 && imdb[2..].bytes().all(|b| b.is_ascii_digit()))
                .then(|| imdb.to_string());
        m.insert(id.to_string(), Zapamatane { oznacenia: Oznacenia { tmdb, imdb }, den });
    }
    (hotovy, m)
}

fn pamat_na_text(hotovy: Option<i64>, m: &HashMap<String, Zapamatane>) -> String {
    let mut s = hotovy.map_or(String::new(), |d| format!("hotovo={d}\n"));
    let mut v: Vec<(&String, &Zapamatane)> = m.iter().collect();
    v.sort_by(|a, b| b.1.den.cmp(&a.1.den).then(a.0.cmp(b.0)));
    for (id, z) in v.into_iter().take(NAJVIAC_V_PAMATI) {
        s += &format!(
            "{id}\t{}\t{}\t{}\n",
            z.oznacenia.tmdb.map_or("-".into(), |n| n.to_string()),
            z.oznacenia.imdb.as_deref().unwrap_or("-"),
            z.den
        );
    }
    s
}

/// Fáza výťahu.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Faza {
    /// dnešný výťah je hotový alebo ešte nezačal
    Necinny,
    /// ďalší krok: Moje zoznamy (`GET /me/lists`)
    Zoznamy,
    /// ďalší krok: tituly zoznamu `i`
    Tituly(usize),
    /// ďalší krok: detail chýbajúceho titulu `i`
    Detaily(usize),
}

/// Čo vlákno urobí po kroku.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PoKroku {
    /// riadky do denníka (len počty)
    pub riadky: Vec<String>,
    /// hotový balík pre zberač
    pub balik: Option<kv::Balik>,
    /// pamäť označení na kartu (text slotu)
    pub pamat: Option<String>,
}

/// **Stav výťahu** vo vlákne S3 (pamäť procesu). `Debug` len počty.
pub struct VytahVerejnych {
    faza: Faza,
    /// deň bežiaceho výťahu
    den: Option<Den>,
    /// posledný hotový deň (dni od 1970; z karty)
    hotovy: Option<i64>,
    pamat: HashMap<String, Zapamatane>,
    /// pamäť z karty už načítaná
    pub(crate) nacitane: bool,
    ciele: Vec<Ciel>,
    tituly: Vec<Vec<Titul>>,
    /// (zoznam, titul) bez označení po súhrne a pamäti
    chybajuce: Vec<(usize, usize)>,
    polia_zoznamu: PoliaOznaceni,
    polia_detailu: PoliaOznaceni,
    vynechanych: usize,
    detailov: usize,
    chyb: u32,
    /// **H254 N1:** chyby siete za sebou (nepočítajú sa do vzdania, do záznamu len prvá)
    chyb_siete: u32,
    /// odklad po chybe (sekundy) – vlákno ho premení na čas
    pub(crate) odklad: Option<Duration>,
    /// zo zoznamov servera, pravidiel
    zoznamov_servera: usize,
    pravidiel: usize,
}

impl std::fmt::Debug for VytahVerejnych {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "VytahVerejnych({:?}, zoznamov {}, v pamäti {}, chýba {})",
            self.faza,
            self.ciele.len(),
            self.pamat.len(),
            self.chybajuce.len()
        )
    }
}

impl Default for VytahVerejnych {
    fn default() -> Self {
        VytahVerejnych {
            faza: Faza::Necinny,
            den: None,
            hotovy: None,
            pamat: HashMap::new(),
            nacitane: false,
            ciele: Vec::new(),
            tituly: Vec::new(),
            chybajuce: Vec::new(),
            polia_zoznamu: PoliaOznaceni::default(),
            polia_detailu: PoliaOznaceni::default(),
            vynechanych: 0,
            detailov: 0,
            chyb: 0,
            chyb_siete: 0,
            odklad: None,
            zoznamov_servera: 0,
            pravidiel: 0,
        }
    }
}

impl VytahVerejnych {
    /// Pamäť z karty (text slotu; `None` = nič alebo sa nedá čítať – začne sa od nuly).
    pub fn nacitaj(&mut self, text: Option<&str>) {
        if let Some(t) = text {
            let (h, m) = pamat_z_textu(t);
            self.hotovy = h;
            self.pamat = m;
        }
        self.nacitane = true;
    }

    /// Má dnes (`dnes`) čo robiť? Bežiaci výťah, alebo dnešný ešte nebol.
    pub fn treba(&self, dnes: Den) -> bool {
        self.faza != Faza::Necinny || self.hotovy != Some(dnes.dni())
    }

    /// Iný server alebo odhlásenie – rozpracovaný výťah preč (id patria starému serveru), pamäť označení tiež.
    pub fn zabudni(&mut self) {
        let nacitane = self.nacitane;
        *self = VytahVerejnych::default();
        self.nacitane = nacitane;
    }

    /// **Jeden krok** (najviac jedna žiadosť na server). `pravidla` = pravidlá tematických zoznamov, `dnes` = miestny
    /// deň. Vlákno pred krokom overí pokoj a tempo; po kroku zapíše balík a pamäť.
    pub fn krok(&mut self, zdroj: &mut dyn ZdrojS3, pravidla: &[tz::PravidloZoznamu], dnes: Den) -> PoKroku {
        let mut po = PoKroku::default();
        self.odklad = None;
        if self.faza == Faza::Necinny {
            if !self.treba(dnes) {
                return po;
            }
            self.zacni(dnes, pravidla.len());
        }
        let r = match self.faza.clone() {
            Faza::Necinny => Ok(()),
            Faza::Zoznamy => zdroj.zoznamy().map(|z| {
                self.zoznamov_servera = z.len();
                self.ciele = ciele(pravidla, &z);
                self.tituly = vec![Vec::new(); self.ciele.len()];
                po.riadky.push(format!(
                    "S3: verejné zoznamy – výťah začína: pravidiel {}, zoznamov servera {}, tematických {}, \
                     v pamäti označení {}",
                    self.pravidiel,
                    self.zoznamov_servera,
                    self.ciele.len(),
                    self.pamat.len()
                ));
                self.faza = Faza::Tituly(0);
            }),
            Faza::Tituly(i) => match self.ciele.get(i).map(|c| c.id.clone()) {
                None => {
                    self.faza = Faza::Detaily(0);
                    Ok(())
                }
                Some(id) => zdroj.zoznam(&id).map(|(t, o, p)| {
                    self.polia_zoznamu.zluc(&p);
                    self.pridaj_tituly(i, t.polozky, o, dnes);
                    self.faza = Faza::Tituly(i + 1);
                }),
            },
            Faza::Detaily(j) => match self.dalsi_chybajuci(j, dnes) {
                Some((j, z, t)) if self.detailov < NAJVIAC_DETAILOV_ZA_DEN => {
                    let id = self.tituly[z][t].id.clone();
                    match zdroj.detail(&id) {
                        Ok((_, o, p)) => {
                            self.detailov += 1;
                            self.polia_detailu.zluc(&p);
                            self.pamat.insert(id, Zapamatane { oznacenia: o.clone(), den: dnes.dni() });
                            self.tituly[z][t].oznacenia.doplni(o);
                            self.faza = Faza::Detaily(j + 1);
                            Ok(())
                        }
                        // titul medzičasom zo servera zmizol – bez id, ďalší
                        Err(e) if e.druh == "nenájdené" => {
                            self.faza = Faza::Detaily(j + 1);
                            Ok(())
                        }
                        Err(e) => Err(e),
                    }
                }
                ostava => {
                    let zvysok = ostava.map_or(0, |(j, _, _)| self.chybajuce.len() - j);
                    self.dokonci(dnes, zvysok, &mut po);
                    Ok(())
                }
            },
        };
        match r {
            Ok(()) => {
                self.chyb = 0;
                self.chyb_siete = 0;
            }
            // H254 N1 (denník 02 12. 12. 18:36–18:40): sieť nedostupná (čip siete v pokoji spal) – výťah sa nevzdá,
            // pokus o minútu, do záznamu len prvá chyba za sebou
            Err(e) if je_chyba_siete(&e.druh) => {
                self.chyb_siete += 1;
                self.odklad = Some(e.opakovat_po.unwrap_or(ODKLAD_PO_CHYBE));
                if self.chyb_siete == 1 {
                    po.riadky.push(format!(
                        "S3: verejné zoznamy – sieť nedostupná ({}), ďalší pokus o {} s",
                        e.druh,
                        ODKLAD_PO_CHYBE.as_secs()
                    ));
                }
            }
            Err(e) => {
                self.chyb += 1;
                if self.chyb >= NAJVIAC_CHYB {
                    po.riadky.push(format!(
                        "S3: verejné zoznamy – výťah prerušený po {} chybách servera ({}), znova o {} h",
                        self.chyb,
                        e.druh,
                        ODKLAD_PO_VZDANI.as_secs() / 3600
                    ));
                    // A256: rozpracovaná fáza ostáva, deň sa neoznačí ako hotový
                    self.odklad = Some(ODKLAD_PO_VZDANI);
                    self.chyb = 0;
                    po.pamat = Some(pamat_na_text(self.hotovy, &self.pamat));
                } else {
                    let d = e.opakovat_po.unwrap_or(ODKLAD_PO_CHYBE * (1 << (self.chyb - 1)));
                    self.odklad = Some(d);
                    po.riadky.push(format!(
                        "S3: verejné zoznamy – chyba servera ({}), ďalší pokus o {} s",
                        e.druh,
                        d.as_secs()
                    ));
                }
            }
        }
        po
    }

    fn zacni(&mut self, dnes: Den, pravidiel: usize) {
        self.faza = Faza::Zoznamy;
        self.den = Some(dnes);
        self.ciele.clear();
        self.tituly.clear();
        self.chybajuce.clear();
        self.polia_zoznamu = PoliaOznaceni::default();
        self.polia_detailu = PoliaOznaceni::default();
        self.vynechanych = 0;
        self.detailov = 0;
        self.chyb = 0;
        self.pravidiel = pravidiel;
    }

    /// Tituly zoznamu `i`: filmy a celé seriály (diely a sezóny preč), označenia zo súhrnu, chýbajúce z pamäte, inak
    /// do radu na detail.
    fn pridaj_tituly(
        &mut self,
        i: usize,
        polozky: Vec<lyra_s3::SuhrnPolozky>,
        oznacenia: Vec<Oznacenia>,
        dnes: Den,
    ) {
        let mut v = Vec::new();
        for (p, o) in
            polozky.into_iter().zip(oznacenia.into_iter().chain(std::iter::repeat(Oznacenia::default())))
        {
            let druh = match p.druh {
                DruhPolozky::Film => Druh::Film,
                DruhPolozky::Serial => Druh::Serial,
                _ => {
                    self.vynechanych += 1;
                    continue;
                }
            };
            let mut t = Titul { id: p.id, druh, oznacenia: o, nazov: p.nazov, rok: p.rok };
            let uplne = |o: &Oznacenia| o.tmdb.is_some() && o.imdb.is_some();
            if !uplne(&t.oznacenia) {
                match self.pamat.get(&t.id) {
                    Some(z) => {
                        t.oznacenia.doplni(z.oznacenia.clone());
                        // titul bez označení sa skúsi znova po týždni
                        if t.oznacenia.ziadne() && dnes.dni() - z.den >= ZNOVA_BEZ_ID_DNI {
                            self.chybajuce.push((i, v.len()));
                        }
                    }
                    None => self.chybajuce.push((i, v.len())),
                }
            }
            v.push(t);
        }
        self.tituly[i] = v;
    }

    /// Ďalší chýbajúci titul od `j`, ktorý treba vypýtať (index v rade, zoznam, titul); tituly, ktorých označenia
    /// dnes už prišli (ten istý titul v inom zozname), doplní z pamäte bez otázky.
    fn dalsi_chybajuci(&mut self, mut j: usize, dnes: Den) -> Option<(usize, usize, usize)> {
        while let Some(&(z, t)) = self.chybajuce.get(j) {
            match self.pamat.get(&self.tituly[z][t].id) {
                Some(p) if p.den == dnes.dni() => {
                    let o = p.oznacenia.clone();
                    self.tituly[z][t].oznacenia.doplni(o);
                    j += 1;
                }
                _ => return Some((j, z, t)),
            }
        }
        None
    }

    /// Koniec výťahu: balík, riadky denníka (počty a polia s označeniami), pamäť na kartu. `nedokoncene` = titulov bez
    /// otázky na detail pre limit za deň.
    fn dokonci(&mut self, dnes: Den, nedokoncene: usize, po: &mut PoKroku) {
        let den = self.den.unwrap_or(dnes);
        let mut b = kv::Balik::default();
        let (mut filmov, mut serialov, mut bez_id) = (0, 0, 0);
        for (c, t) in self.ciele.iter().zip(&self.tituly) {
            filmov += t.iter().filter(|x| x.druh == Druh::Film).count();
            serialov += t.iter().filter(|x| x.druh == Druh::Serial).count();
            bez_id += t.iter().filter(|x| x.oznacenia.ziadne()).count();
            b.subory.push(kv::Subor { meno: c.meno_suboru.clone(), text: text_suboru(&c.nadpis, t, den) });
        }
        po.riadky.push(format!(
            "S3: verejné zoznamy – označenia zo servera: súhrn v zozname {} · detail {}",
            self.polia_zoznamu.popis(),
            self.polia_detailu.popis()
        ));
        po.riadky.push(format!(
            "S3: verejné zoznamy – výťah hotový: zoznamov {}, titulov {} (filmov {filmov}, seriálov {serialov}), \
             vynechaných dielov a sezón {}, bez id {bez_id}, detailov {}{}",
            self.ciele.len(),
            filmov + serialov,
            self.vynechanych,
            self.detailov,
            if nedokoncene > 0 { format!(" (ďalších {nedokoncene} zajtra – limit za deň)") } else { String::new() }
        ));
        if !b.subory.is_empty() {
            po.balik = Some(b);
        }
        self.hotovy = Some(dnes.dni());
        self.faza = Faza::Necinny;
        po.pamat = Some(pamat_na_text(self.hotovy, &self.pamat));
        self.ciele.clear();
        self.tituly.clear();
        self.chybajuce.clear();
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Skúšobný server S3 pre výťah: zoznamy, tituly a detaily; chyby podľa počítadla. Mená vymyslené alebo verejne
    /// známe príklady.
    #[derive(Default)]
    struct Server {
        zoznamy: Vec<lyra_s3::ZoznamServera>,
        tituly: HashMap<String, String>,
        detaily: HashMap<String, String>,
        ziadosti: Vec<String>,
        chyb: u32,
        /// H254: chyby siete (inak chyby servera)
        siet: bool,
    }

    impl ZdrojS3 for Server {
        fn zoznamy(&mut self) -> Result<Vec<lyra_s3::ZoznamServera>, ChybaZdroja> {
            self.ziadosti.push("zoznamy".into());
            if self.chyb > 0 {
                self.chyb -= 1;
                let druh = if self.siet { "sieť nedostupná" } else { "stav 503" };
                return Err(ChybaZdroja { druh: druh.into(), opakovat_po: None });
            }
            Ok(self.zoznamy.clone())
        }
        fn zoznam(
            &mut self,
            id: &str,
        ) -> Result<(lyra_s3::TitulyZoznamu, Vec<Oznacenia>, PoliaOznaceni), ChybaZdroja> {
            self.ziadosti.push(format!("zoznam {id}"));
            lyra_s3::typy::rozober_tituly_zoznamu_s_oznaceniami(self.tituly[id].as_bytes())
                .map_err(|_| ChybaZdroja { druh: "odpoveď".into(), opakovat_po: None })
        }
        fn detail(
            &mut self,
            id: &str,
        ) -> Result<(lyra_s3::SuhrnPolozky, Oznacenia, PoliaOznaceni), ChybaZdroja> {
            self.ziadosti.push(format!("detail {id}"));
            match self.detaily.get(id) {
                Some(t) => lyra_s3::typy::rozober_oznacenia_detailu(t.as_bytes())
                    .map_err(|_| ChybaZdroja { druh: "odpoveď".into(), opakovat_po: None }),
                None => Err(ChybaZdroja { druh: "nenájdené".into(), opakovat_po: None }),
            }
        }
    }

    fn zoznam(id: &str, meno: &str, vlastny: bool) -> lyra_s3::ZoznamServera {
        lyra_s3::typy::rozober_zoznam(
            &orchidea_media::json::rozober(
                format!(r#"{{"id":"{id}","kind":"custom","name":"{meno}","own":{vlastny}}}"#).as_bytes(),
            )
            .unwrap(),
        )
        .unwrap()
    }

    fn server() -> Server {
        let mut s = Server {
            zoznamy: vec![
                lyra_s3::typy::rozober_zoznam(
                    &orchidea_media::json::rozober(br#"{"id":"f","kind":"favorites","own":true}"#).unwrap(),
                )
                .unwrap(),
                zoznam("c1", "ZIMA", false),
                zoznam("z1", "Zima", true),
                zoznam("v1", "VIANOCE CZ-SK", true),
                zoznam("x1", "Moje akčné", true),
            ],
            ..Default::default()
        };
        s.tituly.insert(
            "z1".into(),
            r#"{"list":{"id":"z1","kind":"custom","name":"Zima"},"items":[
                {"id":"m1","kind":"movie","title":"Sám doma","year":1990,"tmdb_id":771,"imdb_id":"tt0099785"},
                {"id":"s1","kind":"series","title":"Vymyslený | seriál","year":2011},
                {"id":"e1","kind":"episode","title":"Diel 1"},
                {"id":"m2","kind":"movie","title":"Film bez označení"}]}"#
                .into(),
        );
        s.tituly.insert(
            "v1".into(),
            r#"{"list":{"id":"v1","kind":"custom","name":"VIANOCE CZ-SK"},"items":[
                {"id":"s1","kind":"series","title":"Vymyslený | seriál","year":2011}]}"#
                .into(),
        );
        s.detaily.insert(
            "s1".into(),
            r#"{"id":"s1","kind":"series","title":"Vymyslený seriál","tmdb_id":1399,"imdb_id":"tt0944947",
                "external_ids":[{"source":"tmdb","id":"1399"}]}"#
                .into(),
        );
        s.detaily.insert("m2".into(), r#"{"id":"m2","kind":"movie","title":"Film bez označení"}"#.into());
        s
    }

    fn cely_vytah(v: &mut VytahVerejnych, s: &mut Server, den: Den) -> Vec<PoKroku> {
        let pravidla = tz::predvolene();
        let mut kroky = Vec::new();
        for _ in 0..50 {
            let po = v.krok(s, &pravidla, den);
            let koniec = po.pamat.is_some();
            kroky.push(po);
            if koniec {
                break;
            }
        }
        kroky
    }

    /// Celý výťah: pravidlá → tematické zoznamy (vlastný pred zdieľaným, obľúbené a iné nie), filmy a celé seriály
    /// (diel vynechaný), označenia zo súhrnu, potom z detailu (raz – druhý zoznam ten istý titul z pamäte), súbory
    /// v predpísanom formáte, riadky denníka bez mien; druhý raz v ten istý deň nič, ďalší deň bez detailov.
    #[test]
    fn h212_vytah_zoznamy_oznacenia_subory_a_denník() {
        let mut s = server();
        let mut v = VytahVerejnych::default();
        v.nacitaj(None);
        let den = Den::novy(2026, 12, 11);
        assert!(v.treba(den) && v.faza == Faza::Necinny);
        let kroky = cely_vytah(&mut v, &mut s, den);
        assert_eq!(s.ziadosti, ["zoznamy", "zoznam v1", "zoznam z1", "detail s1", "detail m2"], "{kroky:?}");
        let po = kroky.last().unwrap();
        let b = po.balik.as_ref().expect("balík");
        let mena: Vec<&str> = b.subory.iter().map(|x| x.meno.as_str()).collect();
        assert_eq!(mena, ["VIANOCE-CZ-SK", "ZIMA"], "poradie pravidiel");
        assert_eq!(
            b.subory[1].text,
            "# Zima – odporúčania ORCHIDEA (výťah 11. 12. 2026, titulov 3, bez id 1)\r\n\
             film | tmdb:771 | imdb:tt0099785 | Sám doma | 1990\r\n\
             serial | tmdb:1399 | imdb:tt0944947 | Vymyslený seriál | 2011\r\n\
             film | tmdb:- | imdb:- | Film bez označení | -\r\n"
        );
        assert_eq!(
            b.subory[0].text,
            "# Vianoce CZ/SK – odporúčania ORCHIDEA (výťah 11. 12. 2026, titulov 1, bez id 0)\r\n\
             serial | tmdb:1399 | imdb:tt0944947 | Vymyslený seriál | 2011\r\n"
        );
        assert_eq!(kv::Balik::z_bajtov(&b.do_bajtov()).as_ref(), Ok(b));
        let riadky: Vec<&String> = kroky.iter().flat_map(|k| &k.riadky).collect();
        assert!(riadky.iter().any(|r| r.contains("tematických 2")), "{riadky:?}");
        let oz = riadky.iter().find(|r| r.contains("označenia zo servera")).unwrap();
        assert!(
            oz.contains("súhrn v zozname položiek 5: imdb_id 1, tmdb_id 1")
                && oz.contains("detail položiek 2: external_ids 1, external_ids[].id 1"),
            "{oz}"
        );
        let hotovo = riadky.iter().find(|r| r.contains("výťah hotový")).unwrap();
        assert!(hotovo.contains(
            "titulov 4 (filmov 2, seriálov 2), vynechaných dielov a sezón 1, bez id 1, detailov 2"
        ));
        for r in &riadky {
            for zakazane in ["Zima", "ZIMA", "VIANOCE", "Vianoce", "Sám", "Vymyslený", "771", "tt0"] {
                assert!(!r.contains(zakazane), "{zakazane} v {r}");
            }
        }
        assert!(!v.treba(den) && v.faza == Faza::Necinny);
        // ten istý deň nič
        s.ziadosti.clear();
        assert_eq!(v.krok(&mut s, &tz::predvolene(), den), PoKroku::default());
        assert!(s.ziadosti.is_empty());
        // pamäť na karte → nový proces, ďalší deň: detaily už nie (titul bez id až po týždni)
        let pamat = po.pamat.clone().unwrap();
        assert!(pamat.starts_with(&format!("hotovo={}\n", den.dni())) && !pamat.contains("Sám"), "{pamat}");
        let mut v2 = VytahVerejnych::default();
        v2.nacitaj(Some(&pamat));
        assert!(!v2.treba(den) && v2.treba(den.posun(1)));
        let mut s2 = server();
        let k2 = cely_vytah(&mut v2, &mut s2, den.posun(1));
        assert_eq!(s2.ziadosti, ["zoznamy", "zoznam v1", "zoznam z1"]);
        assert!(k2.last().unwrap().balik.as_ref().unwrap().subory[1].text.contains("tmdb:1399"));
        let mut s3 = server();
        cely_vytah(&mut v2, &mut s3, den.posun(8));
        assert_eq!(
            s3.ziadosti,
            ["zoznamy", "zoznam v1", "zoznam z1", "detail m2"],
            "bez id – znova po týždni"
        );
    }

    /// Chyby servera: odklad rastie (60, 120 … s), po piatich za sebou sa dnešný výťah vzdá (pamäť na kartu, znova
    /// zajtra); úspech chyby vynuluje. Bez tematických zoznamov – hotové bez balíka.
    /// **H254 N1:** chyby siete výťah nevzdajú (ani po 10), do záznamu len prvá.
    #[test]
    fn h254_chyba_siete_nevzda() {
        assert!(je_chyba_siete("sieť nedostupná") && je_chyba_siete("čas vypršal (server neodpovedá)"));
        assert!(!je_chyba_siete("server") && !je_chyba_siete("nečakaná odpoveď"));
        let den = Den::novy(2026, 12, 12);
        let mut s = server();
        s.chyb = 10;
        s.siet = true;
        let mut v = VytahVerejnych::default();
        let p = tz::predvolene();
        let mut riadkov = 0;
        for _ in 0..10 {
            let po = v.krok(&mut s, &p, den);
            riadkov += po.riadky.len();
            assert!(!po.riadky.iter().any(|r| r.contains("prerušený")), "{po:?}");
            assert_eq!(v.odklad, Some(ODKLAD_PO_CHYBE));
        }
        assert_eq!(riadkov, 1, "do záznamu len prvá chyba siete");
        assert!(v.treba(den), "výťah sa nevzdal");
        let po = v.krok(&mut s, &p, den);
        assert!(v.odklad.is_none() && v.chyb_siete == 0, "{po:?}");
    }

    #[test]
    fn h212_chyby_odklad_a_vzdanie() {
        let den = Den::novy(2026, 12, 11);
        let mut s = server();
        s.chyb = 2;
        let mut v = VytahVerejnych::default();
        let p = tz::predvolene();
        let po = v.krok(&mut s, &p, den);
        assert_eq!(v.odklad, Some(ODKLAD_PO_CHYBE));
        assert!(po.riadky[0].contains("chyba servera (stav 503), ďalší pokus o 60 s"), "{po:?}");
        v.krok(&mut s, &p, den);
        assert_eq!(v.odklad, Some(ODKLAD_PO_CHYBE * 2));
        v.krok(&mut s, &p, den);
        assert_eq!((v.odklad, v.chyb), (None, 0));
        let mut s = server();
        s.chyb = 10;
        let mut v = VytahVerejnych::default();
        let mut posledny = PoKroku::default();
        for _ in 0..NAJVIAC_CHYB {
            posledny = v.krok(&mut s, &p, den);
        }
        assert!(posledny.riadky[0].contains("prerušený po 5 chybách"), "{posledny:?}");
        assert!(posledny.pamat.is_some() && v.treba(den) && v.odklad == Some(ODKLAD_PO_VZDANI));
        // bez tematických zoznamov
        let mut s = Server { zoznamy: vec![zoznam("x1", "Moje akčné", true)], ..Default::default() };
        let mut v = VytahVerejnych::default();
        let k = cely_vytah(&mut v, &mut s, den);
        let po = k.last().unwrap();
        assert!(po.balik.is_none() && po.pamat.is_some());
        assert!(k.iter().flat_map(|x| &x.riadky).any(|r| r.contains("výťah hotový: zoznamov 0")));
    }

    #[test]
    fn h212_pamat_oznaceni_a_riadok() {
        let (h, m) = pamat_z_textu(
            "hotovo=20433\nm1\t771\ttt0099785\t20433\nzly\triadok\ns1\t-\t-\t20400\n\tx\ty\t1\n",
        );
        assert_eq!((h, m.len()), (Some(20433), 2));
        assert_eq!(m["m1"].oznacenia.tmdb, Some(771));
        assert!(m["s1"].oznacenia.ziadne());
        let t = pamat_na_text(h, &m);
        assert_eq!(pamat_z_textu(&t), (h, m));
        // A256: starý `den=` (aj po vzdaní) sa nečíta
        assert_eq!(pamat_z_textu("den=20433\n").0, None);
        let t = Titul {
            id: "x".into(),
            druh: Druh::Serial,
            oznacenia: Oznacenia::default(),
            nazov: " A |\tB  ".into(),
            rok: None,
        };
        assert_eq!(riadok(&t), "serial | tmdb:- | imdb:- | A B | -");
        assert_eq!(format!("{t:?}"), "Titul(Serial, Oznacenia(tmdb nie, imdb nie))");
    }
}
