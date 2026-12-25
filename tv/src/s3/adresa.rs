//! Zadanie adresy servera médií S3 (pred párovaním). Pole s textom a klávesnica na obrazovke (číslice, písmená,
//! `: . / -`, „http://“, „https://“, Zmazať, Hotovo) – stačí ovládač so šípkami a OK. Hostiteľ môže posielať aj
//! znaky priamo (`Kluc::Znak` z USB klávesnice), číslice ovládača (`Kluc::Cislica` – H437: 2 = 2 a b c …) a `Kluc::Zmaz`.
//!
//! **Text poľa sa nikde nezapisuje do záznamu:** `Debug` obrazovky aj [`AdresaServera`] ho nevypíše.
//! Platnosť adresy overuje hostiteľ; neplatnú vráti udalosťou [`UdalostAdresy::Neplatna`].

use super::AkciaS3;
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::udalosti::Kluc;
use crate::zadanie::{self, DruhKlavesnice, OdozvaZadania, Pole, UdalostZadania, ZadanieTextu};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;
use std::fmt;

/// Najdlhšia adresa (znaky).
pub const NAJDLHSIA: usize = zadanie::NAJDLHSIA;

/// Adresa servera z poľa – `Debug` ju nevypíše (nepatrí do záznamu).
#[derive(Clone, PartialEq, Eq)]
pub struct AdresaServera(String);

impl AdresaServera {
    pub fn ako_text(&self) -> &str {
        &self.0
    }

    pub fn do_textu(self) -> String {
        self.0
    }
}

impl fmt::Debug for AdresaServera {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AdresaServera(…)")
    }
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdalostAdresy {
    Kluc(Kluc),
    /// hostiteľ adresu neprijal (neplatná, server neodpovedá) – ukáže sa chyba, text ostane na úpravu
    Neplatna,
}

/// Pole adresy servera.
const POLE: Pole = Pole {
    nadpis: "s3.adresa.nadpis",
    navod: Some("s3.adresa.navod"),
    napoveda: Some("zadanie.napoveda_adresy"),
    klavesnica: DruhKlavesnice::Adresa,
    skryte: false,
    povinne: true,
    udaje: true,
    potvrdit: "s3.adresa.hotovo",
    spat: "s3.spat_zrusit",
};

/// Obrazovka zadania adresy servera médií (spoločné [`ZadanieTextu`] s klávesnicou adresy).
#[derive(Clone)]
pub struct ObrazovkaAdresy {
    z: ZadanieTextu,
}

impl fmt::Debug for ObrazovkaAdresy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ObrazovkaAdresy")
            .field("znakov", &self.z.dlzka())
            .field("chyba", &self.z.ukazuje_chybu())
            .field("zameranie", &self.z.zameranie())
            .finish()
    }
}

impl ObrazovkaAdresy {
    /// Nová obrazovka; `povodna` = uložená adresa na úpravu (inak prázdne pole). Zameraný je kláves „1“.
    pub fn nova(st: StupnicaTv, povodna: Option<&str>) -> ObrazovkaAdresy {
        ObrazovkaAdresy { z: ZadanieTextu::nove(st, POLE, povodna) }
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        self.z.stupnica()
    }

    /// Počet znakov v poli (text sám sa navonok neukazuje okrem obrazovky a akcie Hotovo).
    pub fn dlzka(&self) -> usize {
        self.z.dlzka()
    }

    pub fn ukazuje_chybu(&self) -> bool {
        self.z.ukazuje_chybu()
    }

    /// Obdĺžnik klávesu `(rad, poradie)` na obrazovke.
    pub fn klaves(&self, rad: usize, i: usize) -> Option<Obdlznik> {
        self.z.klaves(rad, i)
    }

    /// Zameraný kláves (rad, poradie).
    pub fn zameranie(&self) -> (usize, usize) {
        self.z.zameranie()
    }

    /// Počet klávesov v radoch.
    pub fn pocty_klaves() -> Vec<usize> {
        zadanie::pocty_klaves(DruhKlavesnice::Adresa)
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostAdresy) -> AkciaS3 {
        let u = match u {
            UdalostAdresy::Neplatna => UdalostZadania::Chyba("s3.adresa.neplatna"),
            UdalostAdresy::Kluc(k) => UdalostZadania::Kluc(k),
        };
        match self.z.udalost(u) {
            OdozvaZadania::Nic => AkciaS3::Nic,
            OdozvaZadania::Prekresli(o) => AkciaS3::Prekresli(o),
            OdozvaZadania::Hotovo(t) => AkciaS3::Adresa(AdresaServera(t)),
            OdozvaZadania::Spat => AkciaS3::Zavriet,
        }
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        self.z.kresli(v, mierka)
    }
}
