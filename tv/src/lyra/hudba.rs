//! **LÝRA – prehrávanie hudby** (H424): pokojná stmavená obrazovka so skladbou, albumom (priečinkom), poradím a
//! stavom. Kreslí sa len pri zmene skladby alebo stavu – žiadny bežiaci čas ani ukazovateľ (chladný systém);
//! hostiteľ po chvíli obraz zhasne úplne a hudba hrá ďalej (najchladnejší režim, obrazovka sa nevypaľuje).
//!
//! Ovládanie: **OK** pauza a pokračovanie, **◀ ▶** (aj ▲ ▼ a tlačidlá ⏮ ⏭) predošlá a ďalšia skladba, **Späť**
//! zastaví a vráti zoznam. Tlačidlá ⏯ ⏭ ⏮ ⏹ ovládača spracuje hostiteľ priamo (aj pri zhasnutom obraze).
//!
//! **Rádio (H430):** tá istá obrazovka ([`PrehravaHudbu::radio`]) – meno stanice namiesto skladby, pod ním práve
//! hraná skladba (ICY) alebo formát stanice, ikona živého vysielania a nápoveda rádia; poradie = stanica v zozname.

use crate::kreslenie::Vzhlad;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, rozstup_riadkov};

const H: f32 = 1080.0;

/// Skladba, ktorá hrá.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PopisSkladby {
    /// meno skladby (súbor bez prípony)
    pub nazov: String,
    /// album – priečinok (pekný názov, ak ho má); prázdny = nekreslí sa
    pub album: String,
    /// poradie od 1 a počet skladieb v prehrávanom zozname
    pub poradie: usize,
    pub pocet: usize,
}

/// Stav prehrávania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavHudby {
    /// skladba sa otvára (ešte nehrá)
    Otvara,
    Hra,
    Pauza,
}

/// Čo chce používateľ (kláves obrazovky).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazHudby {
    PrehrajPauza,
    Dalsia,
    Predosla,
    /// zastaviť a späť na zoznam
    Zastav,
}

/// Obrazovka prehrávania hudby.
#[derive(Debug, Clone)]
pub struct PrehravaHudbu {
    stupnica: StupnicaTv,
    skladba: PopisSkladby,
    stav: StavHudby,
    /// rádio (H430): `skladba.nazov` = stanica, `skladba.album` = práve hraná skladba alebo formát stanice
    radio: bool,
}

impl PrehravaHudbu {
    pub fn nova(st: StupnicaTv, skladba: PopisSkladby) -> PrehravaHudbu {
        PrehravaHudbu { stupnica: st, skladba, stav: StavHudby::Otvara, radio: false }
    }

    /// Obrazovka rádia (H430): `stanica.nazov` = meno stanice, `stanica.album` = skladba (ICY) alebo popis stanice.
    pub fn radio(st: StupnicaTv, stanica: PopisSkladby) -> PrehravaHudbu {
        PrehravaHudbu { radio: true, ..PrehravaHudbu::nova(st, stanica) }
    }

    /// Nový druhý riadok (skladba z ICY) bez zmeny stavu; `true` = obraz sa zmenil.
    pub fn nastav_album(&mut self, album: &str) -> bool {
        if self.skladba.album == album {
            return false;
        }
        self.skladba.album = album.to_string();
        true
    }

    pub fn skladba(&self) -> &PopisSkladby {
        &self.skladba
    }

    pub fn stav(&self) -> StavHudby {
        self.stav
    }

    /// Nová skladba; `true` = obraz sa zmenil.
    pub fn nastav_skladbu(&mut self, s: PopisSkladby) -> bool {
        let zmena = s != self.skladba || self.stav != StavHudby::Otvara;
        self.skladba = s;
        self.stav = StavHudby::Otvara;
        zmena
    }

    /// Nový stav; `true` = obraz sa zmenil.
    pub fn nastav_stav(&mut self, s: StavHudby) -> bool {
        std::mem::replace(&mut self.stav, s) != s
    }

    /// Kláves obrazovky → príkaz (`None` = nič).
    pub fn kluc(&self, k: Kluc) -> Option<PrikazHudby> {
        Some(match k {
            Kluc::Ok => PrikazHudby::PrehrajPauza,
            Kluc::Vpravo | Kluc::Dole | Kluc::StranaDole => PrikazHudby::Dalsia,
            Kluc::Vlavo | Kluc::Hore | Kluc::StranaHore => PrikazHudby::Predosla,
            Kluc::Spat => PrikazHudby::Zastav,
            _ => return None,
        })
    }

    /// Riadok stavu: „3 / 12 · Hrá“.
    pub fn text_stavu(&self, j: Jazyk) -> String {
        let stav = texty::text(
            j,
            match self.stav {
                StavHudby::Otvara => "lyra.hudba.otvara",
                StavHudby::Hra => "lyra.hudba.hra",
                StavHudby::Pauza => "lyra.hudba.pauza",
            },
        );
        if self.skladba.pocet > 1 {
            let poradie = texty::text_s(
                j,
                "lyra.poradie",
                &[("i", &self.skladba.poradie.to_string()), ("n", &self.skladba.pocet.to_string())],
            );
            format!("{poradie} · {stav}")
        } else {
            stav.to_string()
        }
    }

    /// Nakreslí obrazovku v mierke `mierka` (stmavená – tmavé pozadie, tlmené farby).
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let w_plochy = st.sirka_plochy;
        // stmavené pozadie bez prechodu a žiary – čo najmenej svetla z obrazovky
        let pozadie = zmiesaj(0x000000, t.okolie, 110);
        let mut k = Kreslic::novy(w_plochy, H, mierka, pozadie);
        let text = zmiesaj(pozadie, 0xFFFFFF, 215);
        let druhy = zmiesaj(pozadie, 0xFFFFFF, 150);
        let sirka = w_plochy - 2.0 * st.okraj_x();
        let x = st.okraj_x();
        // spodné riadky: nápoveda a veta o zhasnutí obrazu
        let z_napovedy = H - st.okraj_y() + DOLE * st.popis.velkost;
        let z_zhasne = z_napovedy - rozstup_riadkov(st.popis);
        let dole = z_zhasne - HORE * st.popis.velkost - r(24.0);
        let kluc_napovedy = if self.radio { "lyra.napoveda.radio" } else { "lyra.napoveda.hudba" };
        let napoveda = skrat(&k, texty::text(j, kluc_napovedy), sirka, st.popis);
        k.text_v_strede(&napoveda, x, sirka, z_napovedy, st.popis, druhy);
        let zhasne = skrat(&k, texty::text(j, "lyra.hudba.obraz_zhasne"), sirka, st.popis);
        k.text_v_strede(&zhasne, x, sirka, z_zhasne, st.popis, druhy);
        // stred: ikona, skladba (najviac dva riadky), album, stav – čo sa nezmestí na výšku, vynechá sa od ikony
        let hore = st.okraj_y();
        let mut nazov = prvky_tv::dva_riadky_v_sirke(&k, self.skladba.nazov.trim(), sirka, st.nadpis);
        let album = self.skladba.album.trim();
        let vyska_textu = |n: usize, s_albumom: bool| {
            n as f32 * rozstup_riadkov(st.nadpis)
                + if s_albumom { rozstup_riadkov(st.text) + r(8.0) } else { 0.0 }
                + rozstup_riadkov(st.popis)
                + r(16.0)
        };
        let volne = dole - hore;
        let mut s_albumom = !album.is_empty();
        if vyska_textu(nazov.len(), s_albumom) > volne {
            nazov.truncate(1);
        }
        if vyska_textu(nazov.len(), s_albumom) > volne {
            s_albumom = false;
        }
        let ht = vyska_textu(nazov.len(), s_albumom);
        let ikona = (r(200.0)).min(volne - ht - r(32.0));
        let s_ikonou = ikona >= r(72.0);
        let spolu = ht + if s_ikonou { ikona + r(32.0) } else { 0.0 };
        let mut y = hore + (volne - spolu).max(0.0) / 2.0;
        if s_ikonou {
            let farba =
                if self.stav == StavHudby::Pauza { druhy } else { zmiesaj(pozadie, t.akcent_v_texte, 230) };
            let symbol = match (self.stav, self.radio) {
                (StavHudby::Pauza, _) => Ikona::Pauza,
                (_, true) => Ikona::ZivaTv,
                (_, false) => Ikona::Hudba,
            };
            k.ikona(symbol, (w_plochy - ikona) / 2.0, y, ikona, farba);
            y += ikona + r(32.0);
        }
        let mut z = y + HORE * st.nadpis.velkost;
        for riadok in &nazov {
            k.text_v_strede(&skrat(&k, riadok, sirka, st.nadpis), x, sirka, z, st.nadpis, text);
            z += rozstup_riadkov(st.nadpis);
        }
        let mut z = z - HORE * st.nadpis.velkost;
        if s_albumom {
            z += r(8.0) + HORE * st.text.velkost;
            k.text_v_strede(&skrat(&k, album, sirka, st.text), x, sirka, z, st.text, druhy);
            z -= DOLE * st.text.velkost;
        }
        let z = z + r(16.0) + HORE * st.popis.velkost;
        k.text_v_strede(&skrat(&k, &self.text_stavu(j), sirka, st.popis), x, sirka, z, st.popis, druhy);
        k
    }
}
