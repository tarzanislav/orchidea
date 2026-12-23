//! **Tematické zoznamy S3 v KLÍČI** (H206, vlastník 10. 12. 19:34–19:44; model [`orchidea_tv::s3::tematicke`]): blok
//! v ľavom menu S3 pod Hľadať.
//!
//! **H214 (vlastník 11. 12. 09:03): v ľavom menu len VEREJNÉ tematické zoznamy ORCHIDEA** – blok už nehľadá zoznamy
//! v Moje zoznamy podľa mena:
//!
//! - **Verejné zoznamy** sú zabudované v systéme ([`VEREJNE_ZOZNAMY`], [`VEREJNE_SUBORY`] – `include_str!` z
//!   `lyra/s3/verejne/` v repozitári): prichádzajú s aktualizáciou systému aj mimo domácej siete. Nový zoznam =
//!   riadok v `ZOZNAMY.TXT`, súbor `<MENO>.TXT` a riadok v [`VEREJNE_SUBORY`] (skúška to stráži).
//! - **Párovanie s knižnicou** tejto krabičky robí vlákno S3 ([`crate::s3_parovanie`]) – výsledok (počty a id titulov
//!   v knižnici) príde relácii ([`TematickeS3::nastav_sparovane`]) a ostáva v pamäti procesu aj na karte. V menu sú
//!   zapnuté zoznamy v období s aspoň jedným titulom v knižnici – **H392** aj zoznamy, ktoré sa ešte hľadajú (názvy
//!   hneď po spárovaní, položky pribúdajú); prázdny zoznam po celej knižnici sa skryje.
//! - **Voľby** (blok zapnutý, vypnuté zoznamy): slot [`SLOT`] v priečinku S3 na karte (číta a zapisuje vlákno S3),
//!   v pamäti procesu po prvom čítaní.
//! - **Deň:** miestny deň (SEČ/SELČ – `kalendar::miestny_cas`), len keď je čas zo siete (**H392:** inak len stále
//!   zoznamy – sezónne pribudnú s časom).
//! - **Pravidlá vlastníka** (súbor `TEMATICKE-ZOZNAMY.TXT` z `_domov` – samostatnou cestou zo zberača, kontrola H210
//!   D1, `sklenik_korene::tematicke`) ostávajú len pre **výťah** verejných zoznamov na krabičke vlastníka (H212 –
//!   [`pravidla_pre_vytah`]).
//!
//! **Súkromie:** do denníka len počty a čísla riadkov súborov – nikdy názvy titulov ani id. **Chladný systém:** žiadny
//! časovač; prepočet pri otvorení S3, otvorení ľavého menu, novom párovaní a zmene volieb.

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use orchidea_lokalizacia::kalendar::Den;
use orchidea_tv::s3::tematicke as tz;

use crate::s3_parovanie::Sparovane;

/// Slot volieb v priečinku S3 na karte (`NASTAVENIA/S3/tematicke-volby-1|2`).
pub const SLOT: &str = "tematicke-volby";
/// Najväčší text volieb na karte.
const NAJVIAC_VOLIEB: usize = 4096;

/// **H214:** verejné tematické zoznamy ORCHIDEA (`lyra/s3/verejne/ZOZNAMY.TXT`).
pub const VEREJNE_ZOZNAMY: &str = include_str!("../../../lyra/s3/verejne/ZOZNAMY.TXT");
/// **H214:** súbory verejných zoznamov (meno, text) – každé meno z [`VEREJNE_ZOZNAMY`] tu musí byť.
pub const VEREJNE_SUBORY: [(&str, &str); 13] = [
    ("VIANOCE-CZ-SK", include_str!("../../../lyra/s3/verejne/VIANOCE-CZ-SK.TXT")),
    ("VIANOCE", include_str!("../../../lyra/s3/verejne/VIANOCE.TXT")),
    ("VALENTINE", include_str!("../../../lyra/s3/verejne/VALENTINE.TXT")),
    ("JARNE-PRAZDNINY", include_str!("../../../lyra/s3/verejne/JARNE-PRAZDNINY.TXT")),
    ("MDZ", include_str!("../../../lyra/s3/verejne/MDZ.TXT")),
    ("EASTER", include_str!("../../../lyra/s3/verejne/EASTER.TXT")),
    ("SNP", include_str!("../../../lyra/s3/verejne/SNP.TXT")),
    ("ZIMA", include_str!("../../../lyra/s3/verejne/ZIMA.TXT")),
    ("JAR", include_str!("../../../lyra/s3/verejne/JAR.TXT")),
    ("LETO", include_str!("../../../lyra/s3/verejne/LETO.TXT")),
    ("JESEN", include_str!("../../../lyra/s3/verejne/JESEN.TXT")),
    ("ZLATY-FOND-CZ-SK", include_str!("../../../lyra/s3/verejne/ZLATY-FOND-CZ-SK.TXT")),
    ("ROZPRAVKY", include_str!("../../../lyra/s3/verejne/ROZPRAVKY.TXT")),
];

/// Text súboru pravidiel zo zberača a jeho generácia (`None` = súbor nie je; generácia 0 = ešte neprišiel).
static ZBERAC: Mutex<(u64, Option<String>)> = Mutex::new((0, None));
/// Voľby z karty (po prvom čítaní vláknom S3).
static VOLBY: Mutex<Option<tz::VolbyTematickych>> = Mutex::new(None);
/// **H214:** posledný výsledok párovania s knižnicou (pamäť procesu – ďalšie otvorenie S3 ukáže blok hneď).
static SPAROVANE: Mutex<Option<Sparovane>> = Mutex::new(None);
/// **H214:** verejné zoznamy rozobraté raz.
static VEREJNE: OnceLock<tz::VerejneZoznamy> = OnceLock::new();

fn zamkni<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// **H214:** verejné zoznamy zabudované v systéme (rozobraté pri prvom použití).
pub fn verejne() -> &'static tz::VerejneZoznamy {
    VEREJNE.get_or_init(|| {
        tz::verejne_z_textov(VEREJNE_ZOZNAMY, |m| {
            VEREJNE_SUBORY.iter().find(|(n, _)| *n == m).map(|(_, t)| *t)
        })
    })
}

/// **H214:** zoznamy na spárovanie s knižnicou v deň `den` – viditeľné, s titulmi a v období, keď je blok zapnutý
/// (aj jednotlivo vypnuté – Nastavenia ukážu ich počet a zapnutie nemusí čakať na nové párovanie).
pub fn ciele(den: Option<Den>, volby: &tz::VolbyTematickych) -> Vec<tz::VerejnyZoznam> {
    let vsetky = tz::VolbyTematickych { blok: volby.blok, vypnute: Vec::new() };
    verejne().zoznamy.iter().filter(|z| tz::v_obdobi(z, den, &vsetky)).cloned().collect()
}

/// **Domov:** text súboru pravidiel zo zberača (`None` = v `_domov` nie je) – len pre výťah H212. Vráti riadok do
/// denníka (bez obsahu), keď sa zmenil.
pub fn nastav_zo_zberaca(text: Option<String>) -> Option<String> {
    let mut z = zamkni(&ZBERAC);
    if z.0 > 0 && z.1 == text {
        return None;
    }
    z.0 += 1;
    z.1 = text;
    Some(format!("tematické zoznamy S3 (výťah): {}", tz::Pravidla::z_suboru(z.1.as_deref()).popis()))
}

/// **H212:** pravidlá tematických zoznamov pre výťah verejných zoznamov (súbor zo zberača, inak zabudované).
pub fn pravidla_pre_vytah() -> tz::Pravidla {
    tz::Pravidla::z_suboru(zamkni(&ZBERAC).1.as_deref())
}

/// Dnešný miestny deň, keď je čas zo siete (inak `None` – blok sa neukáže).
pub fn dnes() -> Option<Den> {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    crate::s3::cas_pre_overenie(s, crate::aktualizacia::cas() as i64)
        .map(|_| orchidea_lokalizacia::kalendar::miestny_cas(s).0)
}

// ---------------------------------------------------------------------------------------------------------------
// Vlákno S3: voľby na karte
// ---------------------------------------------------------------------------------------------------------------

/// Voľby z karty (priečinok S3): chýba = predvolené; chyba čítania = `Err`.
pub fn citaj_volby(priecinok: &Path) -> std::io::Result<tz::VolbyTematickych> {
    Ok(crate::s3::citaj_slot_najviac(priecinok, SLOT, NAJVIAC_VOLIEB)?
        .map(|b| tz::VolbyTematickych::z_textu(&String::from_utf8_lossy(&b)))
        .unwrap_or_default())
}

/// Zapíše voľby na kartu (dva sloty – výpadok nechá predošlé celé).
pub fn zapis_volby(priecinok: &Path, v: &tz::VolbyTematickych) -> std::io::Result<()> {
    crate::s3::zapis_slot_najviac(priecinok, SLOT, v.text().as_bytes(), NAJVIAC_VOLIEB).map(|_| ())
}

/// Voľby z pamäte procesu (vlákno S3 ich prečíta raz z karty).
pub fn volby_v_pamati() -> Option<tz::VolbyTematickych> {
    zamkni(&VOLBY).clone()
}

pub fn uloz_volby_do_pamate(v: &tz::VolbyTematickych) {
    *zamkni(&VOLBY) = Some(v.clone());
}

/// **H380 (posudok B3/N4):** výsledok párovania do pamäte procesu **priamo z vlákna S3** – aj keď relácia S3 nie je
/// otvorená. Do H380 ho sem dávala len relácia ([`TematickeS3::nastav_sparovane`]); obrazovka bez relácie pustí
/// z vlákna len riadky záznamu, výsledok sa stratil a ďalšia relácia (voľby už v pamäti – `TematickeVolby` sa
/// nepošle) zoznamy neukázala až do reštartu procesu. `None` = iný server či odhlásenie – preč.
pub fn pamat_sparovanych(s: Option<&Sparovane>) {
    *zamkni(&SPAROVANE) = s.cloned();
}

/// **H380:** výsledok párovania v pamäti procesu (ďalšia relácia S3 ho ukáže hneď – [`TematickeS3::novy`]).
pub fn sparovane_v_pamati() -> Option<Sparovane> {
    zamkni(&SPAROVANE).clone()
}

// ---------------------------------------------------------------------------------------------------------------
// Relácia S3: stav bloku
// ---------------------------------------------------------------------------------------------------------------

/// Stav tematických zoznamov v relácii S3. `Debug` len počty.
pub struct TematickeS3 {
    /// viditeľné verejné zoznamy (poradie = riadky v Nastaveniach)
    zoznamy: Vec<tz::VerejnyZoznam>,
    /// voľby (`None` = z karty ešte neprišli – blok sa neukáže)
    volby: Option<tz::VolbyTematickych>,
    /// výsledok párovania s knižnicou (`None` = ešte nie je)
    sparovane: Option<Sparovane>,
    /// tematické zoznamy v menu
    aktivne: Vec<tz::AktivnyZoznam>,
    /// pamäť procesu (voľby, párovanie) – v skúškach nie (súbežné skúšky by sa ovplyvnili)
    pamat_procesu: bool,
    /// skúšky: pevný deň namiesto hodín
    pub(crate) pevny_den: Option<Option<Den>>,
    /// skupina Tematické zoznamy v Nastaveniach S3 (v skúškach relácie len keď ju skúška chce)
    v_nastaveniach: bool,
    /// **H352:** jazyk rozhrania – nadpisy v menu a v Nastaveniach (`ROZPRÁVKY`, česky `POHÁDKY`); ten istý, ktorým
    /// S3 kreslí texty ([`crate::tv_obrazovka::jazyk_karty`] pri otvorení S3)
    jazyk: orchidea_tv::texty::Jazyk,
}

impl std::fmt::Debug for TematickeS3 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "TematickeS3(zoznamov {}, spárované {:?}, v menu {})",
            self.zoznamy.len(),
            self.sparovane.as_ref().map(Sparovane::popis),
            self.aktivne.len()
        )
    }
}

impl TematickeS3 {
    /// Stav novej relácie: v prevádzke z pamäte procesu, v skúškach pokojný (žiadne zoznamy – menu ako bez bloku).
    pub fn novy() -> TematickeS3 {
        if cfg!(test) {
            let mut t = TematickeS3::na_skusku(Some(tz::VolbyTematickych::default()), Vec::new(), None, None);
            t.v_nastaveniach = false;
            return t;
        }
        TematickeS3::z_pamate_procesu(verejne().viditelne(), crate::tv_obrazovka::jazyk_karty(), None)
    }

    /// Stav relácie z pamäte procesu (voľby a výsledok párovania – **H380:** pripravené vláknom S3 už pri štarte
    /// Domova): blok v menu je hneď v prvom vykreslení. `pevny_den` – skúšky.
    pub(crate) fn z_pamate_procesu(
        zoznamy: Vec<tz::VerejnyZoznam>,
        jazyk: orchidea_tv::texty::Jazyk,
        pevny_den: Option<Option<Den>>,
    ) -> TematickeS3 {
        let mut t = TematickeS3 {
            zoznamy,
            volby: volby_v_pamati(),
            sparovane: sparovane_v_pamati(),
            aktivne: Vec::new(),
            pamat_procesu: true,
            pevny_den,
            v_nastaveniach: true,
            jazyk,
        };
        t.aktivne = t.vypocitaj();
        t
    }

    /// Stav pre skúšky: dané voľby, zoznamy, párovanie a deň; bez pamäte procesu.
    pub(crate) fn na_skusku(
        volby: Option<tz::VolbyTematickych>,
        zoznamy: Vec<tz::VerejnyZoznam>,
        sparovane: Option<Sparovane>,
        den: Option<Den>,
    ) -> TematickeS3 {
        let mut t = TematickeS3 {
            zoznamy,
            volby,
            sparovane,
            aktivne: Vec::new(),
            pamat_procesu: false,
            pevny_den: Some(den),
            v_nastaveniach: true,
            jazyk: orchidea_tv::texty::Jazyk::Sk,
        };
        t.aktivne = t.vypocitaj();
        t
    }

    fn den(&self) -> Option<Den> {
        self.pevny_den.unwrap_or_else(dnes)
    }

    fn pocet(&self, i: usize) -> Option<usize> {
        self.sparovane.as_ref().and_then(|s| s.pocet(&self.zoznamy.get(i)?.meno))
    }

    /// **H392:** zoznam s indexom `i` sa ešte hľadá – párovanie ešte nebolo, výsledok ho ešte nemá (nové obdobie)
    /// alebo je len rýchly a knižnica ešte nie je celá ([`Sparovane::hlada`]).
    fn hlada_i(&self, i: usize) -> bool {
        let Some(z) = self.zoznamy.get(i) else { return false };
        self.hlada(&z.meno)
    }

    /// **H392:** verejný zoznam `meno` sa ešte hľadá (opis pri [`Self::hlada_i`]) – jeho mriežka ukáže
    /// „Načítavam…“, kým je prázdna, a tituly sa do nej priebežne doplnia.
    pub fn hlada(&self, meno: &str) -> bool {
        match &self.sparovane {
            None => true,
            Some(s) => s.pocet(meno).is_none() || s.hlada_sa(meno),
        }
    }

    /// **H392:** id titulov verejného zoznamu `meno` v poslednom výsledku (otvorený zoznam – zmena = doplniť mriežku).
    pub fn polozky(&self, meno: &str) -> Option<&[String]> {
        self.sparovane.as_ref()?.polozky(meno)
    }

    /// **H392 (vlastník 23. 12. 19:40: „Názvy zoznamov nech ukáže hneď a potom tam priradí jednotlivé položky“):**
    /// v menu je zoznam s titulom v knižnici **aj zoznam, ktorý sa ešte hľadá** (aj prázdny); prázdny po celej
    /// knižnici nie (H214 – skryje sa).
    fn vypocitaj(&self) -> Vec<tz::AktivnyZoznam> {
        let v_menu = |i: usize| self.pocet(i).is_some_and(|n| n > 0) || self.hlada_i(i);
        match &self.volby {
            Some(v) => tz::aktivne_v_menu(&self.zoznamy, v_menu, self.den(), v, self.jazyk),
            None => Vec::new(),
        }
    }

    /// Tematické zoznamy v menu (poradie = položky `Tematicky(i)`).
    pub fn aktivne(&self) -> &[tz::AktivnyZoznam] {
        &self.aktivne
    }

    /// **H352:** jazyk rozhrania (skúšky) – nadpisy v menu sa prepočítajú; `true` = blok v menu sa zmenil.
    #[cfg(test)]
    pub(crate) fn nastav_jazyk(&mut self, j: orchidea_tv::texty::Jazyk) -> bool {
        self.jazyk = j;
        self.prepocitaj()
    }

    /// Nadpisy pre ľavé menu (v jazyku rozhrania – H352).
    pub fn nadpisy(&self) -> Vec<String> {
        self.aktivne.iter().map(|a| a.nadpis.clone()).collect()
    }

    /// **H359:** koľko posledných nadpisov ([`Self::nadpisy`]) sú stále zoznamy – v ľavom menu ostanú vždy
    /// (`orchidea_tv::s3::menu_s3_so_stalymi`).
    pub fn stalych(&self) -> usize {
        self.aktivne.iter().filter(|a| a.stale).count()
    }

    /// Index tematického zoznamu s id `zoznam` (`verejny:<MENO>`) v menu.
    pub fn index(&self, zoznam: &str) -> Option<usize> {
        self.aktivne.iter().position(|a| a.id == zoznam)
    }

    /// Treba z vlákna voľby z karty (prvé otvorenie S3 po štarte procesu)?
    pub fn treba_volby(&self) -> bool {
        self.volby.is_none()
    }

    /// **Prepočet** (deň, párovanie, voľby): `true` = blok v menu sa zmenil.
    pub fn prepocitaj(&mut self) -> bool {
        let nove = self.vypocitaj();
        if nove == self.aktivne {
            return false;
        }
        self.aktivne = nove;
        true
    }

    /// **H214:** nový výsledok párovania s knižnicou (vlákno) – do pamäte procesu; `true` = blok sa zmenil.
    pub fn nastav_sparovane(&mut self, s: Sparovane) -> bool {
        if self.pamat_procesu {
            *zamkni(&SPAROVANE) = Some(s.clone());
        }
        self.sparovane = Some(s);
        self.prepocitaj()
    }

    /// Voľby z karty (odpoveď vlákna) – `true` = blok sa zmenil.
    pub fn nastav_volby(&mut self, v: tz::VolbyTematickych) -> bool {
        if self.pamat_procesu {
            uloz_volby_do_pamate(&v);
        }
        self.volby = Some(v);
        self.prepocitaj()
    }

    /// Voľby (známe alebo predvolené).
    pub fn volby(&self) -> tz::VolbyTematickych {
        self.volby.clone().unwrap_or_default()
    }

    fn uloz_volby(&mut self, v: &tz::VolbyTematickych) {
        self.volby = Some(v.clone());
        if self.pamat_procesu {
            uloz_volby_do_pamate(v);
        }
    }

    /// **Nastavenia S3:** blok zapnúť či vypnúť → nové voľby (hostiteľ ich uloží na kartu).
    pub fn zmen_blok(&mut self, zapnut: bool) -> tz::VolbyTematickych {
        let mut v = self.volby();
        v.blok = zapnut;
        self.uloz_volby(&v);
        v
    }

    /// **Nastavenia S3:** zoznam `index` (riadok v Nastaveniach) zapnúť či vypnúť → nové voľby.
    pub fn zmen_zoznam(&mut self, index: usize, zapnut: bool) -> Option<tz::VolbyTematickych> {
        let k = self.zoznamy.get(index)?.kluc();
        let mut v = self.volby();
        v.nastav(&k, zapnut);
        self.uloz_volby(&v);
        Some(v)
    }

    /// Údaje pre Nastavenia S3 (`None` = skupina sa neukáže – pokojné skúšky relácie).
    pub fn do_nastaveni(&self) -> Option<orchidea_tv::s3::nastavenia::TematickeNastavenia> {
        self.v_nastaveniach.then(|| self.nastavenia())
    }

    /// Údaje pre Nastavenia S3: blok, každý verejný zoznam s nadpisom, zapnutím a stavom.
    pub fn nastavenia(&self) -> orchidea_tv::s3::nastavenia::TematickeNastavenia {
        let v = self.volby();
        let d = self.den();
        orchidea_tv::s3::nastavenia::TematickeNastavenia {
            blok: v.blok,
            zoznamy: self
                .zoznamy
                .iter()
                .enumerate()
                .map(|(i, z)| orchidea_tv::s3::nastavenia::TematickyRiadok {
                    nadpis: z.nadpis_v(self.jazyk).to_string(),
                    zapnuty: v.zapnuty(&z.kluc()),
                    // H392: zoznam, ktorý sa ešte hľadá, je „hľadá sa“ aj s prázdnym rýchlym výsledkom
                    stav: tz::stav_zoznamu(z, self.pocet(i).filter(|&n| n > 0 || !self.hlada_i(i)), d),
                    stale: z.obdobie == tz::ObdobieZoznamu::Stale,
                })
                .collect(),
        }
    }

    /// Riadok do denníka bez názvov titulov: zoznamy, párovanie, v menu.
    pub fn popis(&self) -> String {
        format!(
            "verejných zoznamov {} · párovanie {} · v menu {}{}",
            self.zoznamy.len(),
            self.sparovane.as_ref().map_or("ešte nie".into(), Sparovane::popis),
            self.aktivne.len(),
            match &self.volby {
                Some(v) if !v.blok => " (blok vypnutý)".to_string(),
                Some(v) if !v.vypnute.is_empty() => format!(" (vypnutých {})", v.vypnute.len()),
                Some(_) => String::new(),
                None => " (voľby ešte nie sú)".into(),
            }
        )
    }
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;

    /// Vymyslené skúšobné verejné zoznamy (verejne známe tituly).
    pub(crate) fn skusobne() -> Vec<tz::VerejnyZoznam> {
        tz::verejne_z_textov(
            "VIANOCE | Vianoce | advent–8.1.\nZIMA | Zima | 1.12.–jar-1\nSKRYTY | Skrytý | 1.12.–31.12. | ano\n\
             JAR | Jar | jar–leto-1\n",
            |m| match m {
                "VIANOCE" => Some("film | tmdb:771 | imdb:tt0099785 | Sám doma | 1990\n"),
                "ZIMA" => Some("film | tmdb:109445 | imdb:- | Ľadové kráľovstvo | 2013\n"),
                "SKRYTY" | "JAR" => Some("film | tmdb:1 | imdb:- | A | 2000\n"),
                _ => None,
            },
        )
        .viditelne()
    }

    fn sparovane(den: Den, p: &[(&str, usize)]) -> Sparovane {
        Sparovane {
            den: den.dni(),
            kluc: 1,
            zoznamy: p
                .iter()
                .map(|(m, n)| (m.to_string(), (0..*n).map(|i| format!("{m}-{i}")).collect()))
                .collect(),
            hlada: Vec::new(),
        }
    }

    /// Súbory v repozitári zabudované v KLÍČI: ZOZNAMY.TXT bez chyby, každé meno má súbor v [`VEREJNE_SUBORY`] a každý
    /// súbor má riadok; obsah súborov bez chyby (zatiaľ prázdne – obsah zverejní A so súhlasom vlastníka).
    #[test]
    fn h214_zabudovane_verejne_zoznamy() {
        let v = verejne();
        assert!(v.chyby.is_empty(), "{}", v.popis());
        let mena: Vec<&str> = v.zoznamy.iter().map(|z| z.meno.as_str()).collect();
        let subory: Vec<&str> = VEREJNE_SUBORY.iter().map(|(m, _)| *m).collect();
        assert_eq!(mena, subory, "ZOZNAMY.TXT a VEREJNE_SUBORY v tom istom poradí");
        assert_eq!(v.zoznamy.len(), 13);
        assert!(v.zoznamy.iter().all(|z| !z.skryty));
        // v decembri 2026 v období Vianoce CZ/SK, Vianoce a Zima – bez titulov nič na spárovanie
        let d = Den::novy(2026, 12, 11);
        let c: Vec<String> =
            verejne().zoznamy.iter().filter(|z| z.obdobie.plati(d)).map(|z| z.meno.clone()).collect();
        assert_eq!(c, ["VIANOCE-CZ-SK", "VIANOCE", "ZIMA", "ZLATY-FOND-CZ-SK", "ROZPRAVKY"]);
        assert_eq!(
            ciele(Some(d), &Default::default()).len(),
            v.zoznamy.iter().filter(|z| !z.tituly.is_empty() && z.obdobie.plati(d)).count()
        );
    }

    /// Blok v menu z verejných zoznamov: bez párovania nič; po párovaní len zoznamy v období s titulom v knižnici;
    /// voľby, deň a skrytý zoznam; Nastavenia so stavmi; denník a `Debug` bez názvov.
    #[test]
    fn h214_blok_z_verejnych_zoznamov() {
        let den = Den::novy(2026, 12, 20);
        let mut t = TematickeS3::na_skusku(Some(Default::default()), skusobne(), None, Some(den));
        assert_eq!(t.nadpisy(), ["Vianoce", "Zima"], "H392: párovanie ešte nie je – názvy hneď");
        let n = t.nastavenia();
        let stavy: Vec<tz::StavPravidla> = n.zoznamy.iter().map(|r| r.stav).collect();
        use tz::StavPravidla as S;
        assert_eq!(stavy, [S::Hlada, S::Hlada, S::MimoObdobia], "skrytý zoznam v Nastaveniach nie je");
        assert!(t.nastav_sparovane(sparovane(den, &[("VIANOCE", 0), ("ZIMA", 3)])));
        assert_eq!(t.nadpisy(), ["Zima"]);
        assert_eq!(t.index("verejny:ZIMA"), Some(0));
        let stavy: Vec<tz::StavPravidla> = t.nastavenia().zoznamy.iter().map(|r| r.stav).collect();
        assert_eq!(stavy, [S::BezZoznamu, S::Teraz, S::MimoObdobia]);
        assert!(!t.nastav_sparovane(sparovane(den, &[("VIANOCE", 0), ("ZIMA", 2)])), "rovnaký blok");
        assert!(t.nastav_sparovane(sparovane(den, &[("VIANOCE", 1), ("ZIMA", 2)])));
        assert_eq!(t.nadpisy(), ["Vianoce", "Zima"]);
        let p = t.popis();
        assert!(p.contains("verejných zoznamov 3 · párovanie zoznamov 2, v knižnici 3 · v menu 2"), "{p}");
        assert!(!p.contains("Sám") && !format!("{t:?}").contains("Sám"), "{p}");
        // voľby: celý blok, jeden zoznam (index riadka v Nastaveniach)
        let v = t.zmen_blok(false);
        assert!(!v.blok && t.prepocitaj() && t.nadpisy().is_empty());
        t.zmen_blok(true);
        let v = t.zmen_zoznam(0, false).unwrap();
        assert_eq!(v.vypnute, ["vianoce"]);
        assert!(t.prepocitaj());
        assert_eq!(t.nadpisy(), ["Zima"]);
        assert!(!t.nastavenia().zoznamy[0].zapnuty && t.zmen_zoznam(9, false).is_none());
        // jar – zoznam JAR ešte nespárovaný (iný deň) → H392: hľadá sa, názov hneď; neznámy čas → len stále (tu nie sú)
        t.pevny_den = Some(Some(Den::novy(2027, 4, 1)));
        assert!(t.prepocitaj());
        assert_eq!(t.nadpisy(), ["Jar"]);
        t.pevny_den = Some(None);
        assert!(t.prepocitaj() && t.nadpisy().is_empty());
        assert!(!t.treba_volby());
        assert!(TematickeS3::na_skusku(None, skusobne(), None, Some(den)).treba_volby());
        // voľby z karty prídu neskôr → blok
        let mut t = TematickeS3::na_skusku(None, skusobne(), Some(sparovane(den, &[("ZIMA", 1)])), Some(den));
        assert!(t.nadpisy().is_empty());
        assert!(t.nastav_volby(Default::default()));
        assert_eq!(t.nadpisy(), ["Vianoce", "Zima"], "H392: Vianoce vo výsledku ešte nie sú – hľadajú sa");
    }

    /// **H392 (vlastník 23. 12. 19:40: „Názvy zoznamov nech ukáže hneď a potom tam priradí jednotlivé položky“):**
    /// pred párovaním všetky zoznamy v období (aj prázdne – hľadajú sa); rýchly výsledok (knižnica ešte nie je celá)
    /// – prázdny hľadaný ostáva v menu so stavom „hľadá sa“, položky pribúdajú; po celej knižnici sa prázdny skryje;
    /// zoznam z posledného výsledku (prázdny) sa neukáže znova. Bez času zo siete len stále zoznamy.
    #[test]
    fn h392_nazvy_hned_polozky_potom() {
        use tz::StavPravidla as S;
        let zoznamy = tz::verejne_z_textov(
            "VIANOCE | Vianoce | advent–8.1.\nZIMA | Zima | 1.12.–jar-1\nZLATY | ZLATÝ FOND | stále\n",
            |_| Some("film | tmdb:1 | imdb:- | A | 2000\n"),
        )
        .viditelne();
        let den = Den::novy(2026, 12, 23);
        let mut t = TematickeS3::na_skusku(Some(Default::default()), zoznamy.clone(), None, Some(den));
        assert_eq!(t.nadpisy(), ["Vianoce", "Zima", "ZLATÝ FOND"], "názvy hneď, ešte bez párovania");
        assert!(t.hlada("ZIMA") && t.polozky("ZIMA").is_none());
        // rýchly výsledok z označení: Vianoce 2, Zima ešte nič (hľadá sa), ZLATÝ FOND 1
        let mut rychly = sparovane(den, &[("VIANOCE", 2), ("ZIMA", 0), ("ZLATY", 1)]);
        rychly.hlada = vec!["VIANOCE".into(), "ZIMA".into(), "ZLATY".into()];
        assert!(!t.nastav_sparovane(rychly.clone()), "menu sa nemení – názvy už sú");
        assert_eq!(t.nadpisy(), ["Vianoce", "Zima", "ZLATÝ FOND"]);
        assert_eq!(t.polozky("VIANOCE").map(<[String]>::len), Some(2));
        assert!(t.hlada("ZIMA") && t.hlada("VIANOCE"));
        let stavy: Vec<S> = t.nastavenia().zoznamy.iter().map(|r| r.stav).collect();
        assert_eq!(stavy, [S::Teraz, S::Hlada, S::Teraz], "prázdny hľadaný – hľadá sa");
        assert!(t.popis().contains("hľadá sa 3"), "{}", t.popis());
        // celá knižnica: Zima prázdna → preč z menu
        assert!(t.nastav_sparovane(sparovane(den, &[("VIANOCE", 3), ("ZIMA", 0), ("ZLATY", 1)])));
        assert_eq!(t.nadpisy(), ["Vianoce", "ZLATÝ FOND"]);
        assert!(!t.hlada("ZIMA") && !t.hlada("VIANOCE"));
        let stavy: Vec<S> = t.nastavenia().zoznamy.iter().map(|r| r.stav).collect();
        assert_eq!(stavy, [S::Teraz, S::BezZoznamu, S::Teraz]);
        // ďalší deň: rýchly výsledok nesie zoznamy posledného výsledku bez zmeny (Zima prázdna, nehľadá sa) – menu to isté
        let mut dalsi = sparovane(den, &[("VIANOCE", 3), ("ZIMA", 0), ("ZLATY", 1)]);
        dalsi.hlada = Vec::new();
        assert!(!t.nastav_sparovane(dalsi));
        // bez času zo siete len stály zoznam (sezónne s časom)
        t.pevny_den = Some(None);
        assert!(t.prepocitaj());
        assert_eq!(t.nadpisy(), ["ZLATÝ FOND"]);
        let mut bez_casu = TematickeS3::na_skusku(Some(Default::default()), zoznamy, None, None);
        assert_eq!(bez_casu.nadpisy(), ["ZLATÝ FOND"], "bez času zo siete len stále zoznamy");
        bez_casu.pevny_den = Some(Some(den));
        assert!(bez_casu.prepocitaj());
        assert_eq!(bez_casu.nadpisy(), ["Vianoce", "Zima", "ZLATÝ FOND"], "čas prišiel – sezónne pribudnú");
    }

    /// **H352:** stále zoznamy ZLATÝ FOND CZ/SK a ROZPRÁVKY (česky POHÁDKY) – v menu za sezónnymi, len s titulom
    /// v knižnici; nadpis v menu aj v Nastaveniach podľa jazyka rozhrania, ZLATÝ FOND rovnako vo všetkých jazykoch.
    #[test]
    fn h352_stale_zoznamy_a_jazyk() {
        use orchidea_tv::texty::Jazyk;
        let v = verejne();
        let mena: Vec<&str> = v.zoznamy.iter().map(|z| z.meno.as_str()).collect();
        assert_eq!(&mena[mena.len() - 2..], ["ZLATY-FOND-CZ-SK", "ROZPRAVKY"], "stále zoznamy za sezónnymi");
        let r = v.zoznamy.iter().find(|z| z.meno == "ROZPRAVKY").unwrap();
        assert_eq!(r.obdobie, tz::ObdobieZoznamu::Stale);
        // zabudované súbory majú tituly z výťahu 02 (22. 12. 2026) – stále zoznamy sú na spárovanie každý deň
        for den in [Den::novy(2026, 12, 21), Den::novy(2027, 7, 1)] {
            let stale = ciele(Some(den), &Default::default())
                .iter()
                .filter(|z| z.obdobie == tz::ObdobieZoznamu::Stale)
                .count();
            assert_eq!(stale, 2, "ZLATÝ FOND aj ROZPRÁVKY v deň {den:?}");
        }
        let zoznamy = tz::verejne_z_textov(
            "ZIMA | Zima | 1.12.–jar-1\nZLATY-FOND-CZ-SK | ZLATÝ FOND CZ/SK | stále\n\
             ROZPRAVKY | ROZPRÁVKY [cs: POHÁDKY] [en: FAIRY TALES] | stále\n",
            |_| Some("film | tmdb:1 | imdb:- | A | 2000\n"),
        )
        .viditelne();
        let den = Den::novy(2026, 12, 21);
        let s = sparovane(den, &[("ZIMA", 1), ("ZLATY-FOND-CZ-SK", 0), ("ROZPRAVKY", 2)]);
        let mut t = TematickeS3::na_skusku(Some(Default::default()), zoznamy, Some(s), Some(den));
        assert_eq!(t.nadpisy(), ["Zima", "ROZPRÁVKY"], "ZLATÝ FOND bez titulu v knižnici – nie je v menu");
        assert!(t.nastav_jazyk(Jazyk::Cs));
        assert_eq!(t.nadpisy(), ["Zima", "POHÁDKY"]);
        assert_eq!(t.index("verejny:ROZPRAVKY"), Some(1));
        let n: Vec<String> = t.nastavenia().zoznamy.iter().map(|r| r.nadpis.clone()).collect();
        assert_eq!(n, ["Zima", "ZLATÝ FOND CZ/SK", "POHÁDKY"]);
        assert!(t.nastav_jazyk(Jazyk::En));
        assert_eq!(t.nadpisy(), ["Zima", "FAIRY TALES"]);
        assert!(!t.nastav_jazyk(Jazyk::En), "rovnaký jazyk – blok sa nemení");
        assert!(!format!("{t:?}").contains("FAIRY") && !t.popis().contains("FAIRY"));
        // v lete len stále zoznamy
        t.pevny_den = Some(Some(Den::novy(2027, 7, 1)));
        t.nastav_sparovane(sparovane(Den::novy(2027, 7, 1), &[("ZLATY-FOND-CZ-SK", 3), ("ROZPRAVKY", 1)]));
        assert_eq!(t.nadpisy(), ["ZLATÝ FOND CZ/SK", "FAIRY TALES"]);
    }
}
