//! Rozpísané číslo stanice z ovládača („12_“) – v zozname staníc aj nad obrazom pri prehrávaní (I4). Číslice zbiera
//! a stanicu po pauze alebo po poslednej číslici vyberie hostiteľ (KLÍČ – F); obrazovka len ukáže, čo sa píše,
//! a meno stanice s tým číslom (alebo „nie je v zozname“).
//!
//! **Vzhľad:** panel vpravo hore v bezpečnej ploche – veľké číslo s podčiarkovníkom za poslednou číslicou (kým sa dá
//! písať ďalšia), pod ním meno stanice. Panel je plný (vyššia vrstva témy), čitateľný nad každým obrazom.
//! **Chladný systém:** bez časovača – zmenu aj skrytie pošle hostiteľ, prekreslí sa len oblasť panela.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty;
use orchidea_pismo::{DOLE, HORE};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y};

const W: f32 = 1920.0;

/// Najviac číslic čísla stanice (po štvrtej vyberie hostiteľ hneď).
pub const NAJVIAC_CISLIC: u8 = 4;

/// Rozpísané číslo: hodnota, počet napísaných číslic (nuly na začiatku sa ukážu) a meno stanice s týmto číslom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RozpisaneCislo {
    pub cislo: u32,
    /// napísané číslice; **H176 d1 (A):** 0 = hotové číslo (hlásenie o stanici) – bez núl na začiatku a bez
    /// podčiarkovníka
    pub cislic: u8,
    /// meno stanice s číslom (`None` = v zozname nie je)
    pub meno: Option<String>,
}

impl RozpisaneCislo {
    /// Text čísla: nuly na začiatku podľa počtu číslic, podčiarkovník, kým sa dá písať ďalej.
    pub fn text(&self) -> String {
        // H176 d1: hlásenie o stanici („23 – Nedostupná“), nie „0023“
        if self.cislic == 0 {
            return self.cislo.to_string();
        }
        let w = self.cislic.clamp(1, NAJVIAC_CISLIC) as usize;
        let mut t = format!("{:0w$}", self.cislo);
        if self.cislic < NAJVIAC_CISLIC {
            t.push('_');
        }
        t
    }
}

/// Rozmery panela: (x, y, šírka, výška, účarie čísla, účarie mena).
fn rozloz(st: &StupnicaTv, k: &Kreslic, c: &RozpisaneCislo, j: texty::Jazyk) -> (Obdlznik, f32, f32, String) {
    let r = |b: f32| st.rozmer(b);
    let meno = c.meno.clone().unwrap_or_else(|| texty::text(j, "iptv.cislo.nie_je").to_string());
    // šírka: najviac polovica bezpečnej plochy; číslo vždy celé, meno sa skráti
    let max = (W - 2.0 * TV_OKRAJ_X) / 2.0;
    let cislo_w = k.sirka(&"8".repeat(NAJVIAC_CISLIC as usize + 1), st.titul);
    let meno = crate::s3::detail::skrat(k, &meno, max - 2.0 * r(28.0), st.text);
    let w = (cislo_w.max(k.sirka(&meno, st.text)) + 2.0 * r(28.0)).min(max);
    let zakladna_cisla = TV_OKRAJ_Y + r(16.0) + HORE * st.titul.velkost;
    let zakladna_mena = zakladna_cisla - DOLE * st.titul.velkost + r(12.0) + HORE * st.text.velkost;
    let h = zakladna_mena - DOLE * st.text.velkost + r(18.0) - TV_OKRAJ_Y;
    (Obdlznik::novy(W - TV_OKRAJ_X - w, TV_OKRAJ_Y, w, h), zakladna_cisla, zakladna_mena, meno)
}

/// Oblasť panela (s rezervou na tieň); `None` = nič.
pub fn oblast(st: &StupnicaTv, c: Option<&RozpisaneCislo>) -> Option<Obdlznik> {
    let c = c?;
    let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
    // šírka nezávisí od jazyka viac ako meno; oblasť sa berie pre najdlhší preklad hlásenia
    let o = texty::Jazyk::VSETKY.iter().map(|&j| rozloz(st, &k, c, j).0).reduce(|a, b| a.spoj(&b))?;
    // rezerva na mäkký tieň pod panelom (rozsah 18 bodov a posun nadol)
    let d = st.rozmer(18.0) * 2.0 + 4.0;
    Some(Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d))
}

/// Nakreslí panel s rozpísaným číslom.
pub fn kresli(k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, c: &RozpisaneCislo) {
    let t = v.tema;
    let r = |b: f32| st.rozmer(b);
    let (o, zc, zm, meno) = rozloz(st, k, c, v.jazyk);
    k.tien(o.x, o.y, o.w, o.h, r(16.0), r(18.0), t.tien.max(4));
    k.obdlznik(o.x, o.y, o.w, o.h, r(16.0), t.plocha_vyssia);
    k.ram_dnu(o.x, o.y, o.w, o.h, r(16.0), 1.0, if t.vysoky_kontrast { t.okraj_silny } else { t.okraj });
    let text = c.text();
    let cw = k.sirka_cisel(&text, st.titul);
    k.cisla(&text, o.x + (o.w - cw) / 2.0, zc, st.titul, t.text);
    let f = if c.meno.is_some() { t.text } else { t.text_druhy };
    k.text_v_strede(&meno, o.x, o.w, zm, st.text, f);
}

/// Rozpísané číslo nad obrazom pri prehrávaní – hostiteľ ho nakreslí do roviny nad videom (napr. spolu s OSD
/// cez [`crate::s3::argb_roviny`]).
#[derive(Debug, Clone)]
pub struct CisloStanice {
    stupnica: StupnicaTv,
    cislo: Option<RozpisaneCislo>,
}

impl CisloStanice {
    pub fn nove(st: StupnicaTv) -> CisloStanice {
        CisloStanice { stupnica: st, cislo: None }
    }

    pub fn cislo(&self) -> Option<&RozpisaneCislo> {
        self.cislo.as_ref()
    }

    /// Nové rozpísané číslo (`None` = skryť); vráti oblasť na prekreslenie.
    pub fn nastav(&mut self, c: Option<RozpisaneCislo>) -> Option<Obdlznik> {
        if c == self.cislo {
            return None;
        }
        let pred = oblast(&self.stupnica, self.cislo.as_ref());
        self.cislo = c;
        match (pred, oblast(&self.stupnica, self.cislo.as_ref())) {
            (Some(a), Some(b)) => Some(a.spoj(&b)),
            (a, b) => a.or(b),
        }
    }

    /// Nakreslí panel do kresliča roviny (nič, keď sa nepíše).
    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad) {
        if let Some(c) = &self.cislo {
            kresli(k, v, &self.stupnica, c);
        }
    }
}
