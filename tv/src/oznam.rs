//! **Krátky oznam na obrazovke** (H242, vlastník 12. 12. 2026 11:07) – panel s nadpisom, textom a tlačidlom OK
//! uprostred obrazovky (napr. dlaždica S2 na Domove bez aplikácie na karte: čo treba urobiť). OK, Späť aj Domov
//! oznam zavrú; obrazovka nemá časovač (chladný systém). Mená súkromných aplikácií oznam nikdy neobsahuje – len
//! texty z katalógu.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::texty;
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Ktorý oznam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhOznamu {
    /// dlaždica S2 je na Domove (nastavená v `_domov/S2`), ale aplikácia na karte nie je (hybrid alebo balík)
    S2NieJeNaKarte,
    /// **H410 (posudok Fable 25. 12.: dlaždice po OK nič nerobili – „tiché“):** dlaždica Všetky – na Domove sú všetky aplikácie, ktoré krabička má
    VsetkyAplikacie,
    /// **H410:** dlaždica Pridať modul – moduly pribudnú v niektorej z ďalších verzií
    PridatModul,
    /// **H455 (posudok Fable 25. 12.):** Zdroje → USB – na USB zariadení nie je film (alebo zariadenie nie je
    /// pripojené); predtým ticho
    UsbBezFilmu,
}

impl DruhOznamu {
    /// Všetky druhy (skúšky).
    /// (H455: oznam LÝRA odstránený – nikde sa neotváral)
    pub const VSETKY: [DruhOznamu; 4] = [
        DruhOznamu::S2NieJeNaKarte,
        DruhOznamu::VsetkyAplikacie,
        DruhOznamu::PridatModul,
        DruhOznamu::UsbBezFilmu,
    ];

    fn kluce(self) -> (&'static str, &'static str) {
        match self {
            DruhOznamu::S2NieJeNaKarte => ("oznam.s2.nadpis", "oznam.s2.text"),
            DruhOznamu::VsetkyAplikacie => ("oznam.vsetky.nadpis", "oznam.vsetky.text"),
            DruhOznamu::PridatModul => ("oznam.modul.nadpis", "oznam.modul.text"),
            DruhOznamu::UsbBezFilmu => ("oznam.usb.nadpis", "oznam.usb.text"),
        }
    }
}

/// Oznam s jedným tlačidlom OK.
#[derive(Debug, Clone)]
pub struct Oznam {
    stupnica: StupnicaTv,
    druh: DruhOznamu,
}

/// Rozloženie panelu.
#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    panel: Obdlznik,
    p: f32,
    nadpis: f32,
    riadky: Vec<String>,
    text: f32,
    tlacidlo: Obdlznik,
}

impl Oznam {
    pub fn novy(st: StupnicaTv, druh: DruhOznamu) -> Oznam {
        Oznam { stupnica: st, druh }
    }

    pub fn druh(&self) -> DruhOznamu {
        self.druh
    }

    /// Kláves: `true` = zavrieť (OK, Späť, Domov).
    pub fn kluc(&mut self, k: Kluc) -> bool {
        matches!(k, Kluc::Ok | Kluc::Spat | Kluc::Domov)
    }

    fn rozloz(&self, k: &Kreslic, j: texty::Jazyk) -> Rozlozenie {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let p = r(40.0).clamp(28.0, 56.0);
        let w = r(1100.0).min(W - 2.0 * st.akcia_x());
        let vnutri = w - 2.0 * p;
        let th = st.text.velkost + r(40.0);
        let nadpis_h = (HORE - DOLE) * st.nadpis.velkost;
        let (_, text_kl) = self.druh.kluce();
        // text: najviac toľko riadkov, koľko sa zmestí do bezpečnej plochy (posledný s výpustkou)
        let pevne = 2.0 * p + nadpis_h + r(24.0) + r(32.0) + th;
        let volne = H - 2.0 * st.okraj_y() - pevne;
        let najviac = ((volne / rozstup_riadkov(st.text)).floor().max(1.0)) as usize;
        let mut riadky = prvky_tv::zalom(k, texty::text(j, text_kl), vnutri, st.text);
        if riadky.len() > najviac {
            riadky.truncate(najviac);
            if let Some(posledny) = riadky.last_mut() {
                *posledny = skrat(k, &format!("{posledny}…"), vnutri, st.text);
            }
        }
        let h = pevne + riadky.len() as f32 * rozstup_riadkov(st.text);
        let panel = Obdlznik::novy((W - w) / 2.0, ((H - h) / 2.0).max(st.okraj_y() - p / 2.0), w, h);
        let nadpis = panel.y + p + HORE * st.nadpis.velkost;
        let text = nadpis - DOLE * st.nadpis.velkost + r(24.0) + HORE * st.text.velkost;
        let tw = (k.sirka(texty::text(j, "oznam.ok"), st.text) + 2.0 * r(48.0)).min(vnutri);
        let tlacidlo = Obdlznik::novy(panel.x + (w - tw) / 2.0, panel.y + h - p - th, tw, th);
        Rozlozenie { panel, p, nadpis, riadky, text, tlacidlo }
    }

    /// Nakreslí oznam v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let ro = self.rozloz(&k, j);
        let pn = ro.panel;
        prvky_tv::panel(&mut k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let x = pn.x + ro.p;
        let vnutri = pn.w - 2.0 * ro.p;
        let (nadpis_kl, _) = self.druh.kluce();
        k.text(&skrat(&k, texty::text(j, nadpis_kl), vnutri, st.nadpis), x, ro.nadpis, st.nadpis, t.text);
        let mut y = ro.text;
        for riadok in &ro.riadky {
            k.text(riadok, x, y, st.text, t.text);
            y += rozstup_riadkov(st.text);
        }
        let o = ro.tlacidlo;
        k.obdlznik(o.x, o.y, o.w, o.h, r(12.0), zmiesaj(t.plocha_vyssia, t.akcent, 70));
        k.text_v_strede(
            texty::text(j, "oznam.ok"),
            o.x,
            o.w,
            zakladna_v_strede(o.y, o.h, st.text),
            st.text,
            t.text,
        );
        prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, r(12.0));
        k
    }
}
