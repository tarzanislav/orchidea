//! **Otázka na obrazovke** (H318, 18. 12. 2026 – klon karty priamo v krabičke): panel uprostred obrazovky s nadpisom,
//! textom, voliteľným pruhom priebehu a jedným až tromi tlačidlami vedľa seba. Na rozdiel od oznamu ([`crate::oznam`])
//! texty prichádzajú hotové od hostiteľa (KLÍČ – údaje disku, priebeh, výsledok overenia), lebo sa menia počas behu.
//! ◀ ▶ (aj ▲ ▼) presúvajú zameranie, OK vyberie tlačidlo, Späť a Domov vrátia [`Volba::Spat`]. Obrazovka nemá časovač
//! (chladný systém) – prekreslí ju hostiteľ, keď dostane nový stav.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Najviac tlačidiel (viac sa nezmestí vedľa seba pri najväčšom písme).
pub const NAJVIAC_TLACIDIEL: usize = 3;

/// Čo urobil kláves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Volba {
    /// nič (pohyb zamerania – prekresliť)
    Pohyb,
    /// OK na tlačidle č. `n`
    Tlacidlo(usize),
    /// Späť alebo Domov
    Spat,
    /// kláves sa panelu netýka
    Nic,
}

/// Panel s otázkou.
#[derive(Debug, Clone, PartialEq)]
pub struct Otazka {
    stupnica: StupnicaTv,
    pub nadpis: String,
    /// odseky textu (zalomia sa na šírku panelu)
    pub text: Vec<String>,
    /// priebeh 0–1000 (‰); `None` = bez pruhu
    pub priebeh: Option<u16>,
    tlacidla: Vec<String>,
    zamerane: usize,
}

#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    panel: Obdlznik,
    p: f32,
    nadpis: f32,
    riadky: Vec<String>,
    text: f32,
    pruh: Option<Obdlznik>,
    tlacidla: Vec<Obdlznik>,
}

impl Otazka {
    /// Nový panel; `zamerane` = tlačidlo so zameraním na začiatku (pri nebezpečnej voľbe to bezpečné).
    pub fn nova(
        st: StupnicaTv,
        nadpis: String,
        text: Vec<String>,
        tlacidla: Vec<String>,
        zamerane: usize,
    ) -> Otazka {
        let mut tlacidla = tlacidla;
        tlacidla.truncate(NAJVIAC_TLACIDIEL);
        let zamerane = zamerane.min(tlacidla.len().saturating_sub(1));
        Otazka { stupnica: st, nadpis, text, priebeh: None, tlacidla, zamerane }
    }

    pub fn zamerane(&self) -> usize {
        self.zamerane
    }

    pub fn tlacidla(&self) -> &[String] {
        &self.tlacidla
    }

    /// Nové texty tlačidiel – zameranie ostáva, ak je ich rovnako veľa, inak `zamerane`.
    pub fn nastav_tlacidla(&mut self, tlacidla: Vec<String>, zamerane: usize) {
        let mut tlacidla = tlacidla;
        tlacidla.truncate(NAJVIAC_TLACIDIEL);
        if tlacidla.len() != self.tlacidla.len() {
            self.zamerane = zamerane.min(tlacidla.len().saturating_sub(1));
        }
        self.tlacidla = tlacidla;
    }

    /// Kláves ovládača.
    pub fn kluc(&mut self, k: Kluc) -> Volba {
        let n = self.tlacidla.len();
        match k {
            Kluc::Spat | Kluc::Domov => Volba::Spat,
            Kluc::Ok if n > 0 => Volba::Tlacidlo(self.zamerane),
            Kluc::Vlavo | Kluc::Hore if self.zamerane > 0 => {
                self.zamerane -= 1;
                Volba::Pohyb
            }
            Kluc::Vpravo | Kluc::Dole if self.zamerane + 1 < n => {
                self.zamerane += 1;
                Volba::Pohyb
            }
            _ => Volba::Nic,
        }
    }

    fn rozloz(&self, k: &Kreslic) -> Rozlozenie {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let p = r(40.0).clamp(28.0, 56.0);
        let w = r(1300.0).min(W - 2.0 * st.akcia_x());
        let vnutri = w - 2.0 * p;
        let th = st.text.velkost + r(40.0);
        let nadpis_h = (HORE - DOLE) * st.nadpis.velkost;
        let pruh_h = if self.priebeh.is_some() { r(24.0) + r(28.0) } else { 0.0 };
        let tlacidla_h = if self.tlacidla.is_empty() { 0.0 } else { r(32.0) + th };
        let pevne = 2.0 * p + nadpis_h + r(24.0) + pruh_h + tlacidla_h;
        let volne = H - 2.0 * st.okraj_y() - pevne;
        let najviac = ((volne / rozstup_riadkov(st.text)).floor().max(1.0)) as usize;
        let mut riadky: Vec<String> = Vec::new();
        for odsek in &self.text {
            riadky.extend(prvky_tv::zalom(k, odsek, vnutri, st.text));
        }
        if riadky.len() > najviac {
            riadky.truncate(najviac);
            if let Some(posledny) = riadky.last_mut() {
                *posledny = skrat(k, &format!("{posledny}…"), vnutri, st.text);
            }
        }
        let text_h = riadky.len() as f32 * rozstup_riadkov(st.text);
        let h = pevne + text_h;
        let panel = Obdlznik::novy((W - w) / 2.0, ((H - h) / 2.0).max(st.okraj_y() - p / 2.0), w, h);
        let nadpis = panel.y + p + HORE * st.nadpis.velkost;
        let text = nadpis - DOLE * st.nadpis.velkost + r(24.0) + HORE * st.text.velkost;
        let pruh = self.priebeh.map(|_| {
            let y = text - HORE * st.text.velkost + text_h + r(24.0);
            Obdlznik::novy(panel.x + p, y, vnutri, r(28.0))
        });
        // tlačidlá vedľa seba, spolu v strede; šírka podľa najdlhšieho textu (rovnaké – pokojný vzhľad)
        let n = self.tlacidla.len();
        let medzera = r(32.0);
        let najsirsie = self.tlacidla.iter().map(|t| k.sirka(t, st.text)).fold(0.0f32, f32::max);
        let tw = if n == 0 {
            0.0
        } else {
            (najsirsie + 2.0 * r(48.0)).min((vnutri - medzera * (n as f32 - 1.0)) / n as f32)
        };
        let spolu = tw * n as f32 + medzera * (n as f32 - 1.0).max(0.0);
        let x0 = panel.x + (w - spolu) / 2.0;
        let ty = panel.y + h - p - th;
        let tlacidla = (0..n).map(|i| Obdlznik::novy(x0 + i as f32 * (tw + medzera), ty, tw, th)).collect();
        Rozlozenie { panel, p, nadpis, riadky, text, pruh, tlacidla }
    }

    /// Nakreslí panel v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let ro = self.rozloz(&k);
        let pn = ro.panel;
        prvky_tv::panel(&mut k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let x = pn.x + ro.p;
        let vnutri = pn.w - 2.0 * ro.p;
        k.text(&skrat(&k, &self.nadpis, vnutri, st.nadpis), x, ro.nadpis, st.nadpis, t.text);
        let mut y = ro.text;
        for riadok in &ro.riadky {
            k.text(riadok, x, y, st.text, t.text);
            y += rozstup_riadkov(st.text);
        }
        if let (Some(o), Some(p)) = (ro.pruh, self.priebeh) {
            k.obdlznik(o.x, o.y, o.w, o.h, o.h / 2.0, t.plocha_vyssia);
            let w = o.w * f32::from(p.min(1000)) / 1000.0;
            if w > 0.5 {
                k.obdlznik(o.x, o.y, w.max(o.h), o.h, o.h / 2.0, t.akcent);
            }
        }
        for (i, (o, text)) in ro.tlacidla.iter().zip(&self.tlacidla).enumerate() {
            let farba =
                if i == self.zamerane { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            k.obdlznik(o.x, o.y, o.w, o.h, r(12.0), farba);
            let text = skrat(&k, text, o.w - r(24.0), st.text);
            k.text_v_strede(&text, o.x, o.w, zakladna_v_strede(o.y, o.h, st.text), st.text, t.text);
            if i == self.zamerane {
                prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, r(12.0));
            }
        }
        k
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};

    fn otazka(st: StupnicaTv, tlacidiel: usize) -> Otazka {
        let mut o = Otazka::nova(
            st,
            "Kópia systému na nový disk".into(),
            vec![
                "Nájdený USB disk: SanDisk Ultra, 32,0 GB. Krabička z neho môže urobiť kópiu tejto karty."
                    .into(),
                "Overenie obsah disku nemení.".into(),
            ],
            ["Overiť disk", "Nie", "Zastaviť"].iter().take(tlacidiel).map(|s| s.to_string()).collect(),
            0,
        );
        o.priebeh = Some(420);
        o
    }

    /// Panel aj tlačidlá sú v bezpečnej ploche pri každej veľkosti písma; tlačidlá sa neprekrývajú.
    #[test]
    fn panel_v_bezpecnej_ploche() {
        for v in VelkostPisma::VSETKY {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, v));
            for n in 1..=3 {
                let o = otazka(st, n);
                let k = Kreslic::novy(W, H, 1.0, 0x000000);
                let ro = o.rozloz(&k);
                assert!(ro.panel.x >= 0.0 && ro.panel.x + ro.panel.w <= W, "{}", v.text());
                assert!(
                    ro.panel.y >= 0.0 && ro.panel.y + ro.panel.h <= H + 1.0,
                    "{} {}",
                    v.text(),
                    ro.panel.h
                );
                assert_eq!(ro.tlacidla.len(), n);
                for d in ro.tlacidla.windows(2) {
                    assert!(d[0].x + d[0].w < d[1].x, "tlačidlá sa prekrývajú");
                }
                for t in &ro.tlacidla {
                    assert!(t.x >= ro.panel.x && t.x + t.w <= ro.panel.x + ro.panel.w);
                }
                assert!(ro.pruh.is_some());
                assert!(!ro.riadky.is_empty());
            }
        }
    }

    /// ◀ ▶ menia zameranie v hraniciach, OK vyberie zamerané, Späť a Domov vrátia Spat.
    #[test]
    fn klavesy() {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::VSETKY[0]));
        let mut o = otazka(st, 2);
        assert_eq!(o.kluc(Kluc::Vlavo), Volba::Nic);
        assert_eq!(o.kluc(Kluc::Vpravo), Volba::Pohyb);
        assert_eq!(o.kluc(Kluc::Vpravo), Volba::Nic);
        assert_eq!(o.kluc(Kluc::Ok), Volba::Tlacidlo(1));
        assert_eq!(o.kluc(Kluc::Hore), Volba::Pohyb);
        assert_eq!(o.kluc(Kluc::Ok), Volba::Tlacidlo(0));
        assert_eq!(o.kluc(Kluc::Spat), Volba::Spat);
        assert_eq!(o.kluc(Kluc::Domov), Volba::Spat);
        // rovnaký počet tlačidiel – zameranie ostáva; iný počet – nové
        o.kluc(Kluc::Vpravo);
        o.nastav_tlacidla(vec!["A".into(), "B".into()], 0);
        assert_eq!(o.zamerane(), 1);
        o.nastav_tlacidla(vec!["OK".into()], 0);
        assert_eq!(o.zamerane(), 0);
        // bez tlačidiel OK nič nerobí
        let mut bez = Otazka::nova(o.stupnica, "x".into(), vec![], vec![], 0);
        assert_eq!(bez.kluc(Kluc::Ok), Volba::Nic);
    }
}
