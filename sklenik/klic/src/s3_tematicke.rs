//! **H206 – tematické zoznamy S3 v KLÍČI** (vlastník 10. 12. 19:34–19:44; model a pravidlá
//! [`orchidea_tv::s3::tematicke`]): blok v ľavom menu S3 pod Hľadať so zoznamami z Moje zoznamy podľa ročného
//! obdobia a sviatku.
//!
//! - **Pravidlá:** súbor `TEMATICKE-ZOZNAMY.TXT` vlastníka z priečinka `_domov` na PC – prichádza **samostatnou
//!   cestou** vedľa balíka `_domov` (kontrola H210 D1: PC → server zberača `tematicke-odtlacok`/`tematicke-nastav` →
//!   proces 1 `ziadost=tematicke` → `/run/sklenik/tematicke` → Domov → karta `DOMOV/tematicke-1|2`,
//!   `sklenik_korene::tematicke`); Domov ho odovzdá sem ([`nastav_zo_zberaca`]). Bez súboru zabudované pravidlá.
//! - **Voľby** (blok zapnutý, vypnuté zoznamy): slot [`SLOT`] v priečinku S3 na karte (číta a zapisuje vlákno S3),
//!   v pamäti procesu po prvom čítaní.
//! - **Zoznamy** (mená z Moje zoznamy): z odpovede na `PrikazS3::Zoznamy` (relácia ich pri otvorení S3 vypýta, keď
//!   pamäť Moje zoznamy neplatí), posledné známe v pamäti procesu – ďalšie otvorenie S3 ukáže blok hneď.
//! - **Deň:** miestny deň (SEČ/SELČ – `kalendar::miestny_cas`), len keď je čas zo siete (inak blok nie je).
//!
//! **Súkromie:** do denníka len počty a čísla riadkov súboru – nikdy mená zoznamov ani nadpisy. **Chladný systém:**
//! žiadny časovač; prepočet pri otvorení S3, otvorení ľavého menu, nových zoznamoch a zmene volieb.

use std::path::Path;
use std::sync::Mutex;

use orchidea_lokalizacia::kalendar::Den;
use orchidea_tv::s3::tematicke as tz;

/// Slot volieb v priečinku S3 na karte (`NASTAVENIA/S3/tematicke-volby-1|2`).
pub const SLOT: &str = "tematicke-volby";
/// Najväčší text volieb na karte.
const NAJVIAC_VOLIEB: usize = 4096;

/// Text súboru pravidiel zo zberača a jeho generácia (`None` = súbor nie je; generácia 0 = ešte neprišiel).
static ZBERAC: Mutex<(u64, Option<String>)> = Mutex::new((0, None));
/// Voľby z karty (po prvom čítaní vláknom S3).
static VOLBY: Mutex<Option<tz::VolbyTematickych>> = Mutex::new(None);
/// Posledné známe zoznamy Moje zoznamy a kraj z počasia (pamäť procesu).
static ZOZNAMY: Mutex<Option<Vec<tz::ZoznamNaVyber>>> = Mutex::new(None);
static KRAJ: Mutex<Option<String>> = Mutex::new(None);

fn zamkni<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// **Domov:** text súboru pravidiel zo zberača (`None` = v `_domov` nie je). Vráti riadok do denníka (bez obsahu),
/// keď sa zmenil.
pub fn nastav_zo_zberaca(text: Option<String>) -> Option<String> {
    let mut z = zamkni(&ZBERAC);
    if z.0 > 0 && z.1 == text {
        return None;
    }
    z.0 += 1;
    z.1 = text;
    Some(format!("tematické zoznamy S3: {}", tz::Pravidla::z_suboru(z.1.as_deref()).popis()))
}

/// Pravidlá podľa súboru zo zberača a ich generácia (0 = zberač ešte nič nedal – zabudované).
fn pravidla_zberaca() -> (u64, tz::Pravidla) {
    let z = zamkni(&ZBERAC);
    (z.0, tz::Pravidla::z_suboru(z.1.as_deref()))
}

/// **H212:** pravidlá tematických zoznamov pre výťah verejných zoznamov (súbor zo zberača, inak zabudované).
pub fn pravidla_pre_vytah() -> tz::Pravidla {
    pravidla_zberaca().1
}

fn generacia_zberaca() -> u64 {
    zamkni(&ZBERAC).0
}

/// Dnešný miestny deň, keď je čas zo siete (inak `None` – blok sa neukáže).
pub fn dnes() -> Option<Den> {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    crate::s3::cas_pre_overenie(s, crate::aktualizacia::cas() as i64)
        .map(|_| orchidea_lokalizacia::kalendar::miestny_cas(s).0)
}

// ---------------------------------------------------------------------------------------------------------------
// Vlákno S3: voľby na karte, kraj z počasia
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

/// Kraj z počasia krabičky (`DOMOV/` na karte) – len pre jarné prázdniny; nikdy do denníka.
pub fn kraj_z_pocasia() -> Option<String> {
    let k = crate::pocasie_domova::karta()?;
    match crate::pocasie_domova::citaj(&k).ok()?? {
        crate::pocasie_domova::VolbaPocasia::Miesto(m) => Some(m.kraj),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Relácia S3: stav bloku
// ---------------------------------------------------------------------------------------------------------------

/// Stav tematických zoznamov v relácii S3. `Debug` len počty.
pub struct TematickeS3 {
    pravidla: tz::Pravidla,
    generacia: u64,
    /// voľby (`None` = z karty ešte neprišli – blok sa neukáže)
    volby: Option<tz::VolbyTematickych>,
    /// zoznamy Moje zoznamy (`None` = ešte nie sú známe)
    zoznamy: Option<Vec<tz::ZoznamNaVyber>>,
    kraj: Option<String>,
    /// tematické zoznamy v menu
    aktivne: Vec<tz::AktivnyZoznam>,
    /// pamäť procesu (pravidlá zo zberača, voľby, zoznamy) – v skúškach nie (súbežné skúšky by sa ovplyvnili)
    pamat_procesu: bool,
    /// skúšky: pevný deň namiesto hodín
    pub(crate) pevny_den: Option<Option<Den>>,
    /// skupina Tematické zoznamy v Nastaveniach S3 (v skúškach relácie len keď ju skúška chce)
    v_nastaveniach: bool,
}

impl std::fmt::Debug for TematickeS3 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "TematickeS3(pravidiel {}, zoznamov {:?}, v menu {})",
            self.pravidla.pravidla.len(),
            self.zoznamy.as_ref().map(Vec::len),
            self.aktivne.len()
        )
    }
}

impl TematickeS3 {
    /// Stav novej relácie: v prevádzke z pamäte procesu, v skúškach pokojný (zabudované pravidlá, voľby predvolené,
    /// žiadne zoznamy – menu ako bez bloku, relácia nič nevypýta).
    pub fn novy() -> TematickeS3 {
        if cfg!(test) {
            let mut t = TematickeS3::na_skusku(Some(tz::VolbyTematickych::default()), Some(Vec::new()), None);
            t.v_nastaveniach = false;
            return t;
        }
        let (generacia, pravidla) = pravidla_zberaca();
        let mut t = TematickeS3 {
            pravidla,
            generacia,
            volby: volby_v_pamati(),
            zoznamy: zamkni(&ZOZNAMY).clone(),
            kraj: zamkni(&KRAJ).clone(),
            aktivne: Vec::new(),
            pamat_procesu: true,
            pevny_den: None,
            v_nastaveniach: true,
        };
        t.aktivne = t.vypocitaj();
        t
    }

    /// Stav pre skúšky: zabudované pravidlá, dané voľby, zoznamy a deň; bez pamäte procesu.
    pub(crate) fn na_skusku(
        volby: Option<tz::VolbyTematickych>,
        zoznamy: Option<Vec<tz::ZoznamNaVyber>>,
        den: Option<Den>,
    ) -> TematickeS3 {
        let mut t = TematickeS3 {
            pravidla: tz::Pravidla::z_suboru(None),
            generacia: 0,
            volby,
            zoznamy,
            kraj: None,
            aktivne: Vec::new(),
            pamat_procesu: false,
            pevny_den: Some(den),
            v_nastaveniach: true,
        };
        t.aktivne = t.vypocitaj();
        t
    }

    /// Skúšky: pravidlá zo súboru.
    #[cfg(test)]
    pub(crate) fn s_pravidlami(mut self, text: &str) -> TematickeS3 {
        self.pravidla = tz::Pravidla::z_suboru(Some(text));
        self.aktivne = self.vypocitaj();
        self
    }

    fn den(&self) -> Option<Den> {
        self.pevny_den.unwrap_or_else(dnes)
    }

    fn vypocitaj(&self) -> Vec<tz::AktivnyZoznam> {
        match (&self.volby, &self.zoznamy) {
            (Some(v), Some(z)) => {
                tz::aktivne(&self.pravidla.pravidla, z, self.den(), self.kraj.as_deref(), v)
            }
            _ => Vec::new(),
        }
    }

    /// Tematické zoznamy v menu (poradie = položky `Tematicky(i)`).
    pub fn aktivne(&self) -> &[tz::AktivnyZoznam] {
        &self.aktivne
    }

    /// Nadpisy pre ľavé menu.
    pub fn nadpisy(&self) -> Vec<String> {
        self.aktivne.iter().map(|a| a.nadpis.clone()).collect()
    }

    /// Index tematického zoznamu s id `zoznam` v menu.
    pub fn index(&self, zoznam: &str) -> Option<usize> {
        self.aktivne.iter().position(|a| a.id == zoznam)
    }

    /// Treba z vlákna voľby z karty (prvé otvorenie S3 po štarte procesu)?
    pub fn treba_volby(&self) -> bool {
        self.volby.is_none()
    }

    /// Má relácia pri otvorení vypýtať Moje zoznamy, keď ich pamäť neplatí? (v skúškach nie)
    pub fn obnovuje_zoznamy(&self) -> bool {
        self.pamat_procesu
    }

    /// **Prepočet** (pravidlá zo zberača, deň): `true` = blok v menu sa zmenil (nadpisy alebo zoznamy).
    pub fn prepocitaj(&mut self) -> bool {
        if self.pamat_procesu && generacia_zberaca() != self.generacia {
            let (g, p) = pravidla_zberaca();
            self.generacia = g;
            self.pravidla = p;
        }
        let nove = self.vypocitaj();
        if nove == self.aktivne {
            return false;
        }
        self.aktivne = nove;
        true
    }

    /// Nové zoznamy Moje zoznamy (id a meno) – do pamäte procesu; `true` = blok sa zmenil.
    pub fn nastav_zoznamy(&mut self, z: Vec<tz::ZoznamNaVyber>) -> bool {
        if self.pamat_procesu {
            *zamkni(&ZOZNAMY) = Some(z.clone());
        }
        self.zoznamy = Some(z);
        self.prepocitaj()
    }

    /// Voľby z karty a kraj z počasia (odpoveď vlákna) – `true` = blok sa zmenil.
    pub fn nastav_volby(&mut self, v: tz::VolbyTematickych, kraj: Option<String>) -> bool {
        if self.pamat_procesu {
            uloz_volby_do_pamate(&v);
            *zamkni(&KRAJ) = kraj.clone();
        }
        self.volby = Some(v);
        self.kraj = kraj;
        self.prepocitaj()
    }

    /// Voľby (známe alebo predvolené).
    pub fn volby(&self) -> tz::VolbyTematickych {
        self.volby.clone().unwrap_or_default()
    }

    /// **Nastavenia S3:** blok zapnúť či vypnúť → nové voľby (hostiteľ ich uloží na kartu).
    pub fn zmen_blok(&mut self, zapnut: bool) -> tz::VolbyTematickych {
        let mut v = self.volby();
        v.blok = zapnut;
        self.volby = Some(v.clone());
        if self.pamat_procesu {
            uloz_volby_do_pamate(&v);
        }
        v
    }

    /// **Nastavenia S3:** zoznam pravidla `index` zapnúť či vypnúť → nové voľby.
    pub fn zmen_zoznam(&mut self, index: usize, zapnut: bool) -> Option<tz::VolbyTematickych> {
        let p = self.pravidla.pravidla.get(index)?;
        let mut v = self.volby();
        v.nastav(p, zapnut);
        self.volby = Some(v.clone());
        if self.pamat_procesu {
            uloz_volby_do_pamate(&v);
        }
        Some(v)
    }

    /// Údaje pre Nastavenia S3: blok, každé pravidlo s nadpisom, zapnutím a stavom (`None` = skupina sa neukáže –
    /// pokojné skúšky relácie).
    pub fn do_nastaveni(&self) -> Option<orchidea_tv::s3::nastavenia::TematickeNastavenia> {
        self.v_nastaveniach.then(|| self.nastavenia())
    }

    /// Údaje pre Nastavenia S3: blok, každé pravidlo s nadpisom, zapnutím a stavom.
    pub fn nastavenia(&self) -> orchidea_tv::s3::nastavenia::TematickeNastavenia {
        let v = self.volby();
        let z = self.zoznamy.as_deref().unwrap_or_default();
        let d = self.den();
        orchidea_tv::s3::nastavenia::TematickeNastavenia {
            blok: v.blok,
            zoznamy: self
                .pravidla
                .pravidla
                .iter()
                .map(|p| orchidea_tv::s3::nastavenia::TematickyRiadok {
                    nadpis: p.nadpis.clone(),
                    zapnuty: v.zapnuty(p),
                    stav: tz::stav_pravidla(p, z, d, self.kraj.as_deref()),
                })
                .collect(),
        }
    }

    /// Riadok do denníka bez mien: pravidlá, zoznamy, v menu.
    pub fn popis(&self) -> String {
        format!(
            "{} · zoznamov {} · v menu {}{}",
            self.pravidla.popis(),
            self.zoznamy.as_ref().map_or("?".into(), |z| z.len().to_string()),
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

/// Kraj z počasia krabičky v správe vlákna – `Debug` ho nevypíše (poloha nikdy do denníka).
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Kraj(pub Option<String>);

impl std::fmt::Debug for Kraj {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Kraj({})", if self.0.is_some() { "áno" } else { "nie" })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn zoznamy(mena: &[&str]) -> Vec<tz::ZoznamNaVyber> {
        mena.iter()
            .enumerate()
            .map(|(i, m)| tz::ZoznamNaVyber { id: format!("z{i}"), meno: m.to_string() })
            .collect()
    }

    /// Pravidlá zo súboru vlastníka nahradia zabudované; chybný riadok sa hlási číslom; zmena volieb, zoznamov
    /// a dňa sa prejaví v bloku; `Debug` a riadok denníka bez mien.
    #[test]
    fn h206_pravidla_zo_suboru_volby_a_den() {
        let den = Some(Den::novy(2026, 12, 20));
        let t = TematickeS3::na_skusku(Some(Default::default()), Some(zoznamy(&["Rozprávky", "ZIMA"])), den)
            .s_pravidlami("# vlastník\nROZPRAVKY | Vianočné rozprávky | 20.12.–26.12.\nZLE | x\n");
        assert_eq!(t.nadpisy(), ["Vianočné rozprávky"], "zo súboru, Zima zabudovaná už neplatí");
        let p = t.popis();
        assert!(p.contains("pravidiel 1 (zo súboru), chyby 1: riadok 3"), "{p}");
        assert!(!p.contains("Rozpr") && !format!("{t:?}").contains("Rozpr"), "{p}");
        let mut t = TematickeS3::na_skusku(Some(Default::default()), None, den);
        assert!(t.nadpisy().is_empty(), "zoznamy ešte nie sú");
        assert!(t.nastav_zoznamy(zoznamy(&["vianoce", "Zima"])));
        assert_eq!(t.nadpisy(), ["Vianoce", "Zima"]);
        assert!(!t.nastav_zoznamy(zoznamy(&["vianoce", "Zima"])), "rovnaké zoznamy – bez zmeny");
        assert_eq!(t.index("z1"), Some(1));
        let v = t.zmen_blok(false);
        assert!(!v.blok && t.prepocitaj() && t.nadpisy().is_empty());
        t.zmen_blok(true);
        t.zmen_zoznam(1, false);
        assert!(t.prepocitaj());
        assert_eq!(t.nadpisy(), ["Zima"]);
        t.pevny_den = Some(Some(Den::novy(2027, 4, 1)));
        assert!(t.prepocitaj() && t.nadpisy().is_empty(), "jar – zoznam nie je");
        t.pevny_den = Some(None);
        assert!(!t.prepocitaj(), "neznámy čas – nič");
        assert!(!t.treba_volby() && !t.obnovuje_zoznamy());
        assert!(TematickeS3::na_skusku(None, None, den).treba_volby());
    }

    #[test]
    fn h206_kraj_bez_obsahu_v_debug() {
        assert_eq!(format!("{:?}", Kraj(Some("Žilinský kraj".into()))), "Kraj(áno)");
        assert_eq!(format!("{:?}", Kraj(None)), "Kraj(nie)");
    }
}
