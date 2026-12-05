//! Obrazovka chyby IPTV (žiadosť F 7435035530): stanice uloženého zdroja sa nenačítali – hlásenie podľa druhu chyby
//! a tlačidlá **Skúsiť znova · Pridať zdroj · Späť** (zameraná Skúsiť znova). Pri veľkom písme sú tlačidlá pod sebou.
//! Meno zdroja je to, ktoré zadal používateľ; adresa sa neukazuje.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty;
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{Rez, StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Druh chyby od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhChybyIptv {
    /// server neodpovedá alebo nie je sieť
    Siet,
    /// server odmietol meno alebo heslo
    Prihlasenie,
    /// zoznam staníc je prázdny alebo sa nedá prečítať
    Zoznam,
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazChybyIptv {
    SkusitZnova,
    PridatZdroj,
    Spat,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaChybyIptv {
    pub prikaz: Option<PrikazChybyIptv>,
    pub prekresli: Option<Obdlznik>,
}

const TLACIDLA: [(PrikazChybyIptv, &str); 3] = [
    (PrikazChybyIptv::SkusitZnova, "iptv.chyba_okno.znova"),
    (PrikazChybyIptv::PridatZdroj, "iptv.chyba_okno.pridat"),
    (PrikazChybyIptv::Spat, "iptv.chyba_okno.spat"),
];

#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    panel: Obdlznik,
    p: f32,
    nadpis: f32,
    /// účarie prvého riadku hlásenia
    text: f32,
    tlacidla: [Obdlznik; 3],
    /// tlačidlá pod sebou (veľké písmo)
    pod_sebou: bool,
    /// koľko riadkov hlásenia sa zmestí
    riadkov: usize,
}

/// Najviac riadkov hlásenia.
const RIADKOV: usize = 4;

fn rozloz(st: &StupnicaTv, sirka_tlacidla: f32) -> Rozlozenie {
    let r = |b: f32| st.rozmer(b);
    let p = r(40.0).min(56.0);
    let w = r(1100.0).min(W - 2.0 * TV_OKRAJ_X);
    let vnutri = w - 2.0 * p;
    let th = st.text.velkost + r(40.0);
    let g = r(20.0);
    // tlačidlá vedľa seba, keď sa zmestia (rovnako široké), inak pod sebou
    let vedla = 3.0 * sirka_tlacidla + 2.0 * g <= vnutri;
    let tl_h = if vedla { th } else { 3.0 * th + 2.0 * g };
    let pevne = p + st.nadpis.velkost - DOLE * st.nadpis.velkost + r(24.0) + r(16.0) + tl_h + p;
    // hlásenie: najviac RIADKOV, pri veľkom písme toľko, koľko sa zmestí do bezpečnej plochy
    let volne = H - 2.0 * TV_OKRAJ_Y - pevne;
    let riadkov = ((volne + DOLE * st.text.velkost) / rozstup_riadkov(st.text))
        .floor()
        .clamp(1.0, RIADKOV as f32) as usize;
    let h = pevne + riadkov as f32 * rozstup_riadkov(st.text);
    let panel = Obdlznik::novy((W - w) / 2.0, ((H - h) / 2.0).max(TV_OKRAJ_Y), w, h);
    let x = panel.x + p;
    let nadpis = panel.y + p + st.nadpis.velkost;
    let text = nadpis - DOLE * st.nadpis.velkost + r(24.0) + HORE * st.text.velkost;
    let y0 = panel.y + h - p - tl_h;
    let tlacidla = if vedla {
        let tw = (vnutri - 2.0 * g) / 3.0;
        [0, 1, 2].map(|i| Obdlznik::novy(x + i as f32 * (tw + g), y0, tw, th))
    } else {
        [0, 1, 2].map(|i| Obdlznik::novy(x, y0 + i as f32 * (th + g), vnutri, th))
    };
    Rozlozenie { panel, p, nadpis, text, tlacidla, pod_sebou: !vedla, riadkov }
}

/// Obrazovka chyby IPTV.
#[derive(Debug, Clone)]
pub struct ChybaIptv {
    stupnica: StupnicaTv,
    druh: DruhChybyIptv,
    zdroj: String,
    zamerane: usize,
}

impl ChybaIptv {
    /// Nová obrazovka; `zdroj` = meno zdroja, ako ho zadal používateľ.
    pub fn nova(st: StupnicaTv, druh: DruhChybyIptv, zdroj: &str) -> ChybaIptv {
        ChybaIptv { stupnica: st, druh, zdroj: zdroj.to_string(), zamerane: 0 }
    }

    pub fn zamerane(&self) -> PrikazChybyIptv {
        TLACIDLA[self.zamerane].0
    }

    /// Rozloženie: šírka tlačidla podľa najdlhšieho popisu zo všetkých jazykov (nezávislé od jazyka).
    fn rozlozenie(&self, k: &Kreslic) -> Rozlozenie {
        let st = &self.stupnica;
        let najdlhsi = TLACIDLA
            .iter()
            .flat_map(|(_, kl)| texty::Jazyk::VSETKY.map(|j| k.sirka(texty::text(j, kl), st.text)))
            .fold(0.0, f32::max);
        rozloz(st, najdlhsi + 2.0 * st.rozmer(32.0))
    }

    /// Tlačidlá sú pod sebou (veľké písmo)?
    pub fn pod_sebou(&self) -> bool {
        let k = Kreslic::novy(16.0, 16.0, 1.0, 0);
        self.rozlozenie(&k).pod_sebou
    }

    fn oblast_tlacidiel(&self) -> Option<Obdlznik> {
        let k = Kreslic::novy(16.0, 16.0, 1.0, 0);
        let t = self.rozlozenie(&k).tlacidla;
        let (a, b) = (t[0], t[2]);
        let d = 16.0;
        Some(Obdlznik::novy(a.x - d, a.y - d, b.x + b.w - a.x + 2.0 * d, b.y + b.h - a.y + 2.0 * d))
    }

    /// Odozva na kláves.
    pub fn kluc(&mut self, k: Kluc) -> OdozvaChybyIptv {
        let pod_sebou = self.pod_sebou();
        let (spat, vpred) = if pod_sebou { (Kluc::Hore, Kluc::Dole) } else { (Kluc::Vlavo, Kluc::Vpravo) };
        match k {
            _ if k == spat && self.zamerane > 0 => {
                self.zamerane -= 1;
                OdozvaChybyIptv { prikaz: None, prekresli: self.oblast_tlacidiel() }
            }
            _ if k == vpred && self.zamerane < 2 => {
                self.zamerane += 1;
                OdozvaChybyIptv { prikaz: None, prekresli: self.oblast_tlacidiel() }
            }
            Kluc::Ok => OdozvaChybyIptv { prikaz: Some(TLACIDLA[self.zamerane].0), prekresli: None },
            Kluc::Spat => OdozvaChybyIptv { prikaz: Some(PrikazChybyIptv::Spat), prekresli: None },
            _ => OdozvaChybyIptv::default(),
        }
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        let ro = self.rozlozenie(&k);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None);
        let pn = ro.panel;
        prvky_tv::panel(&mut k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let x = pn.x + ro.p;
        let sirka = pn.w - 2.0 * ro.p;
        k.text(texty::text(j, "iptv.stanice.nadpis"), x, ro.nadpis, st.nadpis, t.text);
        // hlásenie: čo sa stalo (so zdrojom) a čo skúsiť
        let (co, rada) = match self.druh {
            DruhChybyIptv::Siet => ("iptv.chyba_okno.siet", "iptv.chyba_okno.siet_rada"),
            DruhChybyIptv::Prihlasenie => ("iptv.chyba_okno.prihlasenie", "iptv.chyba_okno.prihlasenie_rada"),
            DruhChybyIptv::Zoznam => ("iptv.chyba_okno.zoznam", "iptv.chyba_okno.zoznam_rada"),
        };
        // meno zdroja zadal používateľ – dlhé sa skráti (najviac polovica šírky textu)
        let zdroj = if self.zdroj.is_empty() {
            texty::text(j, "iptv.chyba_okno.zdroj").to_string()
        } else {
            crate::s3::detail::skrat(&k, &self.zdroj, sirka / 2.0, st.text)
        };
        let co = texty::text_s(j, co, &[("zdroj", &zdroj)]);
        let cele = format!("{co} {}", texty::text(j, rada));
        // čo sa stalo a rada; keď sa nezmestí, bez rady (radí tlačidlo), potom menším písmom, nakoniec s výpustkou
        let vyska = ro.riadkov as f32 * rozstup_riadkov(st.text);
        let zmesti = |k: &Kreslic, t: &str, rez: Rez| {
            prvky_tv::zalom(k, t, sirka, rez).len() as f32 * rozstup_riadkov(rez) <= vyska + 0.5
        };
        let (text, rez) = [(&cele, st.text), (&co, st.text), (&cele, st.popis), (&co, st.popis)]
            .into_iter()
            .find(|(t, rez)| zmesti(&k, t, *rez))
            .unwrap_or((&co, st.popis));
        let mut riadky = prvky_tv::zalom(&k, text, sirka, rez);
        let n = ((vyska + 0.5) / rozstup_riadkov(rez)).floor().max(1.0) as usize;
        if riadky.len() > n {
            riadky.truncate(n);
            if let Some(posledny) = riadky.last_mut() {
                *posledny = crate::s3::detail::skrat(&k, &format!("{posledny}…"), sirka, rez);
            }
        }
        let mut y = ro.text;
        for riadok in riadky {
            k.text(&riadok, x, y, rez, t.text);
            y += rozstup_riadkov(rez);
        }
        for (i, (o, (_, kl))) in ro.tlacidla.iter().zip(TLACIDLA).enumerate() {
            let zamerane = i == self.zamerane;
            let fill = if zamerane { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            k.obdlznik(o.x, o.y, o.w, o.h, r(12.0), fill);
            k.text_v_strede(
                texty::text(j, kl),
                o.x,
                o.w,
                zakladna_v_strede(o.y, o.h, st.text),
                st.text,
                t.text,
            );
            if zamerane {
                prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, r(12.0));
            }
        }
        k
    }
}
