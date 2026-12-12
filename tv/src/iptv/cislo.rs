//! Rozpísané číslo stanice z ovládača („12_“) – v zozname staníc aj nad obrazom pri prehrávaní (I4). Číslice zbiera
//! a stanicu po pauze alebo po poslednej číslici vyberie hostiteľ (KLÍČ – F); obrazovka len ukáže, čo sa píše,
//! a meno stanice s tým číslom (alebo „nie je v zozname“).
//!
//! **Vzhľad:** panel vpravo hore v bezpečnej ploche – veľké číslo s podčiarkovníkom za poslednou číslicou (kým sa dá
//! písať ďalšia), pod ním meno stanice. Panel je plný (vyššia vrstva témy), čitateľný nad každým obrazom.
//! **Chladný systém:** bez časovača – zmenu aj skrytie pošle hostiteľ, prekreslí sa len oblasť panela.
//!
//! **H202 (vlastník 10. 12. 19:59: „po prepnutí stanice na chvíľu číslo a názov stanice, zladiť s logom – ako
//! v iných IPTV programoch“):** [`PanelStanice`] – po prepnutí (aj po prvom spustení) na tom istom mieste malý panel:
//! vľavo logo stanice (ak ho hostiteľ má), vedľa „61 · Meno stanice“ tučne a pod tým tlmene práve vysielaná relácia
//! (EPG). Plná vyššia plocha témy s rámom a tieňom – čitateľná nad každým obrazom a v každej téme (aj vianočnej).
//! Kým sa píše číslo, má prednosť rozpísané číslo. Skrytie po ~3 s rieši hostiteľ (prehrávač – len výrez panela).
//!
//! **H237 (vlastník 12. 12.: „program jemne zmenši, nech je meno stanice výraznejšie; logo pri každej stanici“):**
//! relácia pod menom o 1/6 menším rezom ([`rez_relacie`] – TV 24 → 20 bodov); logo každej stanice si hostiteľ
//! vypýta, keď ho zoznam staníc ešte nemá (prepnutie CH± na stanicu mimo viditeľnej časti zoznamu).

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::Plagat;
use crate::texty;
use orchidea_pismo::{DOLE, HORE};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{Rez, StupnicaTv, tucny};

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
    let max = (W - 2.0 * st.okraj_x()) / 2.0;
    let cislo_w = k.sirka(&"8".repeat(NAJVIAC_CISLIC as usize + 1), st.titul);
    let meno = crate::s3::detail::skrat(k, &meno, max - 2.0 * r(28.0), st.text);
    let w = (cislo_w.max(k.sirka(&meno, st.text)) + 2.0 * r(28.0)).min(max);
    let zakladna_cisla = st.okraj_y() + r(16.0) + HORE * st.titul.velkost;
    let zakladna_mena = zakladna_cisla - DOLE * st.titul.velkost + r(12.0) + HORE * st.text.velkost;
    let h = zakladna_mena - DOLE * st.text.velkost + r(18.0) - st.okraj_y();
    (Obdlznik::novy(W - st.okraj_x() - w, st.okraj_y(), w, h), zakladna_cisla, zakladna_mena, meno)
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

/// **H202:** najväčšie logo v paneli stanice (body pri referenčnej mierke – rovina OSD 1920 × 1080): plocha 2 : 1.
/// Hostiteľ logo zmenší najviac na tento rozmer, kým ho pošle prehrávaču.
pub const LOGO_PANELA: (usize, usize) = (128, 64);

/// **H202:** panel stanice po prepnutí – číslo, meno, práve vysielaná relácia a logo.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelStanice {
    pub cislo: u32,
    pub meno: String,
    /// názov práve vysielanej relácie (EPG), ak ho hostiteľ má
    pub relacia: Option<String>,
    /// logo stanice (zmenšené najviac na [`LOGO_PANELA`]), ak ho hostiteľ má
    pub logo: Option<Plagat>,
}

impl PanelStanice {
    /// Hlavný riadok: „61 · Meno stanice“.
    pub fn text(&self) -> String {
        format!("{} · {}", self.cislo, self.meno)
    }
}

/// **H237:** rez relácie v paneli stanice – popis o 1/6 menší (TV 24 → 20 bodov), meno stanice (tučný text) tak
/// vynikne; tlmená farba ostáva.
pub fn rez_relacie(st: &StupnicaTv) -> Rez {
    const POMER: f32 = 5.0 / 6.0;
    Rez {
        meno: "TV relácia panela",
        velkost: (st.popis.velkost * POMER).round(),
        hrubka: st.popis.hrubka * POMER,
    }
}

/// Rozmery panela stanice: (panel, plocha loga, účarie hlavného riadku, účarie relácie, hlavný riadok, relácia).
fn rozloz_stanicu(
    st: &StupnicaTv,
    k: &Kreslic,
    p: &PanelStanice,
) -> (Obdlznik, Option<Obdlznik>, f32, f32, String, Option<String>) {
    let r = |b: f32| st.rozmer(b);
    let (rh, rr) = (tucny(st.text), rez_relacie(st));
    let pad = r(16.0);
    // výška textu: hlavný riadok a (ak je) relácia pod ním
    let z1 = st.okraj_y() + pad + HORE * rh.velkost;
    let z2 = z1 - DOLE * rh.velkost + r(6.0) + HORE * rr.velkost;
    let spodok = if p.relacia.is_some() { z2 - DOLE * rr.velkost } else { z1 - DOLE * rh.velkost };
    let vyska_textu = spodok - (st.okraj_y() + pad);
    // logo 2 : 1 vo výške textu (najviac `LOGO_PANELA`)
    let lh = vyska_textu.min(LOGO_PANELA.1 as f32).max(r(32.0));
    let lw = lh * 2.0;
    let max = (W - 2.0 * st.okraj_x()) / 2.0;
    let logo_w = if p.logo.is_some() { lw + r(16.0) } else { 0.0 };
    let volne = max - 2.0 * pad - logo_w;
    let hlavny = crate::s3::detail::skrat(k, &p.text(), volne, rh);
    let relacia = p.relacia.as_ref().map(|t| crate::s3::detail::skrat(k, t, volne, rr));
    let text_w = k.sirka(&hlavny, rh).max(relacia.as_ref().map_or(0.0, |t| k.sirka(t, rr)));
    let w = (2.0 * pad + logo_w + text_w).min(max);
    let h = 2.0 * pad + vyska_textu.max(lh);
    let o = Obdlznik::novy(W - st.okraj_x() - w, st.okraj_y(), w, h);
    // text zvislo v strede panela, keď je logo vyššie ako text
    let posun = ((lh - vyska_textu) / 2.0).max(0.0);
    let logo = p
        .logo
        .as_ref()
        .map(|_| Obdlznik::novy(o.x + pad, st.okraj_y() + pad + ((vyska_textu - lh) / 2.0).max(0.0), lw, lh));
    (o, logo, z1 + posun, z2 + posun, hlavny, relacia)
}

/// **H202:** oblasť panela stanice (s rezervou na tieň); `None` = nič.
pub fn oblast_stanice(st: &StupnicaTv, p: Option<&PanelStanice>) -> Option<Obdlznik> {
    let p = p?;
    let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
    let o = rozloz_stanicu(st, &k, p).0;
    let d = st.rozmer(18.0) * 2.0 + 4.0;
    Some(Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d))
}

/// **H202:** nakreslí panel stanice (ako panel čísla: tieň, plná vyššia plocha témy, rám; logo na tlmenej ploche).
pub fn kresli_stanicu(k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, p: &PanelStanice) {
    let t = v.tema;
    let r = |b: f32| st.rozmer(b);
    let (o, logo, z1, z2, hlavny, relacia) = rozloz_stanicu(st, k, p);
    k.tien(o.x, o.y, o.w, o.h, r(16.0), r(18.0), t.tien.max(4));
    k.obdlznik(o.x, o.y, o.w, o.h, r(16.0), t.plocha_vyssia);
    k.ram_dnu(o.x, o.y, o.w, o.h, r(16.0), 1.0, if t.vysoky_kontrast { t.okraj_silny } else { t.okraj });
    let mut tx = o.x + r(16.0);
    if let (Some(l), Some(obr)) = (logo, &p.logo) {
        // logo na tlmenej ploche (biele aj tmavé logá čitateľné), vpísané do plochy 2 : 1
        k.obdlznik(l.x, l.y, l.w, l.h, r(8.0), orchidea_pismo::zmiesaj(t.plocha_vyssia, t.okolie, 60));
        if obr.w > 0 && obr.h > 0 {
            let pad = r(4.0);
            let m = ((l.w - 2.0 * pad) / obr.w as f32).min((l.h - 2.0 * pad) / obr.h as f32);
            let (w, h) = (obr.w as f32 * m, obr.h as f32 * m);
            k.obraz(&obr.body, obr.w, obr.h, l.x + (l.w - w) / 2.0, l.y + (l.h - h) / 2.0, w, h, 0.0);
        }
        tx = l.x + l.w + r(16.0);
    }
    k.text(&hlavny, tx, z1, tucny(st.text), t.text);
    if let Some(rel) = &relacia {
        k.text(rel, tx, z2, rez_relacie(st), t.text_druhy);
    }
}

/// Rozpísané číslo nad obrazom pri prehrávaní – hostiteľ ho nakreslí do roviny nad videom (napr. spolu s OSD
/// cez [`crate::s3::argb_roviny`]). **H202:** aj panel stanice po prepnutí ([`PanelStanice`]) – rozpísané číslo
/// má prednosť (to isté miesto).
#[derive(Debug, Clone)]
pub struct CisloStanice {
    stupnica: StupnicaTv,
    cislo: Option<RozpisaneCislo>,
    stanica: Option<PanelStanice>,
}

impl CisloStanice {
    pub fn nove(st: StupnicaTv) -> CisloStanice {
        CisloStanice { stupnica: st, cislo: None, stanica: None }
    }

    pub fn cislo(&self) -> Option<&RozpisaneCislo> {
        self.cislo.as_ref()
    }

    /// H202: panel stanice po prepnutí (aj keď ho práve zakrýva rozpísané číslo).
    pub fn stanica(&self) -> Option<&PanelStanice> {
        self.stanica.as_ref()
    }

    /// Oblasť toho, čo je nakreslené (rozpísané číslo, inak panel stanice), s rezervou na tieň.
    pub fn oblast(&self) -> Option<Obdlznik> {
        match &self.cislo {
            Some(c) => oblast(&self.stupnica, Some(c)),
            None => oblast_stanice(&self.stupnica, self.stanica.as_ref()),
        }
    }

    /// Spojenie oblasti pred zmenou a po nej.
    fn zmena(pred: Option<Obdlznik>, po: Option<Obdlznik>) -> Option<Obdlznik> {
        match (pred, po) {
            (Some(a), Some(b)) => Some(a.spoj(&b)),
            (a, b) => a.or(b),
        }
    }

    /// Nové rozpísané číslo (`None` = skryť); vráti oblasť na prekreslenie.
    pub fn nastav(&mut self, c: Option<RozpisaneCislo>) -> Option<Obdlznik> {
        if c == self.cislo {
            return None;
        }
        let pred = self.oblast();
        self.cislo = c;
        Self::zmena(pred, self.oblast())
    }

    /// **H202:** nový panel stanice (`None` = skryť); vráti oblasť na prekreslenie (`None` = nič sa nezmenilo na
    /// obrazovke – napr. panel pod rozpísaným číslom).
    pub fn nastav_stanicu(&mut self, p: Option<PanelStanice>) -> Option<Obdlznik> {
        if p == self.stanica {
            return None;
        }
        let pred = self.oblast();
        self.stanica = p;
        if self.cislo.is_some() {
            return None;
        }
        Self::zmena(pred, self.oblast())
    }

    /// Nakreslí panel do kresliča roviny (nič, keď sa nepíše a panel stanice nie je).
    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad) {
        if let Some(c) = &self.cislo {
            kresli(k, v, &self.stupnica, c);
        } else if let Some(p) = &self.stanica {
            kresli_stanicu(k, v, &self.stupnica, p);
        }
    }
}
