//! **Nastavenia** – `nastavenia.txt` v priečinku aplikácie, riadky `kľúč=hodnota`:
//! `priecinok=` (kam sa sťahuje), `predstih_min=`, `presah_min=` (archív: o koľko skôr začať a dlhšie nahrávať –
//! program EPG nie je presný), `jazyky=` (preferované jazyky zvuku, napr. `slk,ces,eng`) a pre pokročilých
//! `posun_servera_min=` (ručný posun času servera, keď ho služba neuvádza). H469: `sluzba_sledovania=` (adresa služby
//! sledovania pozretého – nie je tajná; osobný token je zašifrovaný v [`crate::tajne`]). H473: `kapitoly=` (1/0 –
//! automatické kapitoly) a `kapitoly_min=` (kapitola každých N minút). H476: `subezne_stahovania=` (strop súbežných
//! sťahovaní pri viacerých účtoch na sťahovanie, 1 – 5, predvolene 2); H476b: `na_stiahnutie=` (priečinok výberov
//! z Večernice, predvolene `Videá\ORCHIDEA\Na stiahnutie`). H480: `nazvoslovie=` (meno stiahnutého súboru:
//! `2` = názvoslovie č. 2 s bodkami – predvolené, `1` = č. 1 Jellyfin; priečinky ostávajú „Názov (rok)“).
//! `tempo=` (najviac toľkonásobok rýchlosti pozerania pri archíve, predvolene 4; 0 = naplno).
//! `vzhlad=` (vzhľad okna PC – [`VZHLADY`], predvolene svetlý), `titulky_kedy=` (`auto` – k cudziemu zvuku,
//! `vzdy`, `nikdy`), `hudba=` (priečinok s hudbou pre LÝRU, riadok na každý), `ly_vyrovnat=`, `ly_ladenie=`,
//! `ly_vizualizer=` (zvuk LÝRY), `hdr_obrazovka=` (1 = film v HDR posielať na obrazovku so zapnutým HDR bez prevodu). Neznáme riadky sa ignorujú.

use crate::prehravanie::KedyTitulky;
use crate::system::predvoleny_priecinok_stahovania;
use lyra_stiahnutie::Nazvoslovie;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Histra – predvolená služba sledovania (vlastník 28. 12.: adresa sa nemá zadávať); človek zadá len API kľúč.
pub const ADRESA_HISTRY: &str = "https://histra.net";
/// Meno súboru nastavení.
pub const SUBOR: &str = "nastavenia.txt";

/// Vzhľady okna PC: kľúč v súbore, názov, poradie témy v `orchidea_vzhlad::tema::TEMY`. Prvý je predvolený –
/// vlastník 28. 12.: „je to tmavé, malý kontrast, oči to ničí“.
pub const VZHLADY: [(&str, &str, usize); 5] = [
    ("svetly", "svetlý", 2),
    ("teply", "svetlý teplý", 1),
    ("polotmavy", "polotmavý", 3),
    ("tmavy", "tmavý", 0),
    ("kontrast", "vysoký kontrast", 4),
];

/// Dovolená veľkosť titulkov v percentách.
pub const VELKOST_TITULKOV: std::ops::RangeInclusive<u32> = 70..=160;

/// Zvuk hudby a rádií; filmov sa netýka.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZvukLyry {
    /// skladby a rádiá rovnako nahlas
    pub vyrovnat: bool,
    /// ladenie 432 Hz
    pub ladenie: bool,
    pub vizualizer: bool,
}

impl Default for ZvukLyry {
    fn default() -> Self {
        ZvukLyry { vyrovnat: true, ladenie: false, vizualizer: false }
    }
}

/// Nastavenia aplikácie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nastavenia {
    pub priecinok: PathBuf,
    pub predstih_min: u32,
    pub presah_min: u32,
    /// kódy ISO 639 v poradí
    pub jazyky: Vec<String>,
    /// vo fronte predvybrať len zvuk (titulky) v jazykoch z [`Self::jazyky`]; inak všetky (vlastník 28. 12. 2026)
    pub len_moje_zvuk: bool,
    pub len_moje_titulky: bool,
    /// vo fronte predvybrať aj zvukový opis pre nevidiacich (vlastník 28. 12. 2026: predvolene nie)
    pub zvukovy_opis: bool,
    /// v TV programe ukázať, čo je na serveri Kinovna; vypnuté oboje = server sa nepýta (vlastník 28. 12. 2026)
    /// ukazovať odporúčania z Večernice a v TV programe stlmiť, čo už človek videl
    pub odporucania: bool,
    pub stlmit_pozrete: bool,
    /// po konci dielu pustiť ďalší (odpočet a zrušenie rieši stránka)
    pub dalsi_sam: bool,
    /// veľkosť titulkov v prehrávači v percentách (70 – 160)
    pub titulky_velkost: u32,
    /// kedy prehrávač titulky zapne sám
    pub titulky_kedy: KedyTitulky,
    /// film v HDR posielať na obrazovku so zapnutým HDR bez prevodu na bežný obraz; predvolene nie, kým to niekto
    /// neuvidí na skutočnej obrazovke
    pub hdr_obrazovka: bool,
    pub kinovna_filmy: bool,
    pub kinovna_serialy: bool,
    pub posun_servera_min: Option<i32>,
    /// H469: adresa služby sledovania pozretého (`https://…`)
    pub sluzba_sledovania: Option<String>,
    /// H473: automatické kapitoly v stiahnutom súbore (pravidlo Universum; diely seriálov nikdy)
    pub kapitoly: bool,
    /// H473: kapitola každých N minút (1 – 240, predvolene 5)
    pub kapitoly_min: u32,
    /// H476: najviac súbežných sťahovaní (každé iným účtom na sťahovanie)
    pub subezne: u32,
    /// H476b: priečinok výberov z Večernice
    pub na_stiahnutie: PathBuf,
    /// H480: názvoslovie mena stiahnutého súboru (č. 2 bodky – predvolené, č. 1 Jellyfin)
    pub nazvoslovie: Nazvoslovie,
    /// šetrné tempo archívu: najviac toľkonásobok rýchlosti pozerania (0 = naplno)
    pub tempo: u32,
    /// vzhľad okna PC – poradie vo [`VZHLADY`]
    pub vzhlad: usize,
    /// priečinky s hudbou (LÝRA)
    pub hudba: Vec<PathBuf>,
    pub lyra: ZvukLyry,
}

impl Default for Nastavenia {
    fn default() -> Self {
        Nastavenia {
            priecinok: predvoleny_priecinok_stahovania(),
            predstih_min: 5,
            presah_min: 10,
            jazyky: vec!["slk".into(), "ces".into()],
            len_moje_zvuk: false,
            len_moje_titulky: false,
            zvukovy_opis: false,
            odporucania: true,
            stlmit_pozrete: true,
            dalsi_sam: true,
            titulky_velkost: 100,
            titulky_kedy: KedyTitulky::KedTreba,
            hdr_obrazovka: false,
            kinovna_filmy: true,
            kinovna_serialy: true,
            posun_servera_min: None,
            sluzba_sledovania: Some(ADRESA_HISTRY.into()),
            kapitoly: true,
            kapitoly_min: 5,
            subezne: 2,
            na_stiahnutie: crate::na_stiahnutie::predvoleny_priecinok(),
            nazvoslovie: Nazvoslovie::Bodky,
            tempo: 4,
            vzhlad: 0,
            hudba: Vec::new(),
            lyra: ZvukLyry::default(),
        }
    }
}

/// Číslo názvoslovia v súbore a na obrazovke (1 = Jellyfin, 2 = bodky).
pub fn cislo_nazvoslovia(n: Nazvoslovie) -> u8 {
    match n {
        Nazvoslovie::Klasicke => 1,
        Nazvoslovie::Bodky => 2,
    }
}

/// Jazyky z textu `slk, ces eng` → `["slk", "ces", "eng"]` (len písmená, najviac 8).
pub fn jazyky_z_textu(t: &str) -> Vec<String> {
    t.split([',', ' ', ';'])
        .map(|j| j.trim().to_ascii_lowercase())
        .filter(|j| (2..=3).contains(&j.len()) && j.bytes().all(|b| b.is_ascii_alphabetic()))
        .take(8)
        .collect()
}

impl Nastavenia {
    /// Ktoré tituly Kinovny sa v TV programe označia.
    pub fn kinovna(&self) -> lyra_s3::ZapnuteTituly {
        lyra_s3::ZapnuteTituly { filmy: self.kinovna_filmy, serialy: self.kinovna_serialy }
    }

    /// Text súboru.
    pub fn text(&self) -> String {
        let mut t = format!(
            "# ORCHIDEA – sťahovač IPTV: nastavenia\npriecinok={}\npredstih_min={}\npresah_min={}\njazyky={}\n",
            self.priecinok.display(),
            self.predstih_min,
            self.presah_min,
            self.jazyky.join(",")
        );
        t.push_str(&format!(
            "len_moje_zvuk={}\nlen_moje_titulky={}\nzvukovy_opis={}\nkinovna_filmy={}\nkinovna_serialy={}\n",
            u8::from(self.len_moje_zvuk),
            u8::from(self.len_moje_titulky),
            u8::from(self.zvukovy_opis),
            u8::from(self.kinovna_filmy),
            u8::from(self.kinovna_serialy)
        ));
        t.push_str(&format!(
            "odporucania={}\nstlmit_pozrete={}\ndalsi_sam={}\ntitulky_velkost={}\ntitulky_kedy={}\nhdr_obrazovka={}\n",
            u8::from(self.odporucania),
            u8::from(self.stlmit_pozrete),
            u8::from(self.dalsi_sam),
            self.titulky_velkost,
            self.titulky_kedy.slovo(),
            u8::from(self.hdr_obrazovka)
        ));
        if let Some(p) = self.posun_servera_min {
            t.push_str(&format!("posun_servera_min={p}\n"));
        }
        if let Some(a) = &self.sluzba_sledovania {
            t.push_str(&format!("sluzba_sledovania={a}\n"));
        }
        t.push_str(&format!("kapitoly={}\nkapitoly_min={}\n", u8::from(self.kapitoly), self.kapitoly_min));
        t.push_str(&format!(
            "subezne_stahovania={}\nna_stiahnutie={}\n",
            self.subezne,
            self.na_stiahnutie.display()
        ));
        t.push_str(&format!("nazvoslovie={}\n", cislo_nazvoslovia(self.nazvoslovie)));
        t.push_str(&format!("tempo={}\n", self.tempo));
        t.push_str(&format!("vzhlad={}\n", VZHLADY[self.vzhlad % VZHLADY.len()].0));
        for p in &self.hudba {
            t.push_str(&format!("hudba={}\n", p.display()));
        }
        t.push_str(&format!(
            "ly_vyrovnat={}\nly_ladenie={}\nly_vizualizer={}\n",
            u8::from(self.lyra.vyrovnat),
            u8::from(self.lyra.ladenie),
            u8::from(self.lyra.vizualizer)
        ));
        t
    }

    /// Nastavenia z textu (chýbajúce kľúče predvolené).
    pub fn z_textu(t: &str) -> Nastavenia {
        let mut n = Nastavenia::default();
        for r in t.lines() {
            let Some((k, v)) = r.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "priecinok" if !v.is_empty() => n.priecinok = PathBuf::from(v),
                "predstih_min" => n.predstih_min = v.parse().unwrap_or(n.predstih_min).min(120),
                "presah_min" => n.presah_min = v.parse().unwrap_or(n.presah_min).min(240),
                "jazyky" => n.jazyky = jazyky_z_textu(v),
                "len_moje_zvuk" => n.len_moje_zvuk = v == "1",
                "len_moje_titulky" => n.len_moje_titulky = v == "1",
                "zvukovy_opis" => n.zvukovy_opis = v == "1",
                "kinovna_filmy" => n.kinovna_filmy = v != "0",
                "kinovna_serialy" => n.kinovna_serialy = v != "0",
                "odporucania" => n.odporucania = v != "0",
                "stlmit_pozrete" => n.stlmit_pozrete = v != "0",
                "dalsi_sam" => n.dalsi_sam = v != "0",
                "hdr_obrazovka" => n.hdr_obrazovka = v == "1",
                "titulky_kedy" => n.titulky_kedy = KedyTitulky::zo_slova(v).unwrap_or_default(),
                "titulky_velkost" => {
                    n.titulky_velkost = v.parse().ok().filter(|p| VELKOST_TITULKOV.contains(p)).unwrap_or(100)
                }
                "sluzba_sledovania" if !v.is_empty() => n.sluzba_sledovania = Some(v.to_string()),
                "kapitoly" => n.kapitoly = v != "0",
                "kapitoly_min" => n.kapitoly_min = v.parse().unwrap_or(n.kapitoly_min).clamp(1, 240),
                "subezne_stahovania" => {
                    n.subezne =
                        v.parse().unwrap_or(n.subezne).clamp(1, crate::ucty_stahovania::NAJVIAC_SUBEZNE)
                }
                "na_stiahnutie" if !v.is_empty() => n.na_stiahnutie = PathBuf::from(v),
                "nazvoslovie" => {
                    n.nazvoslovie = if v == "1" { Nazvoslovie::Klasicke } else { Nazvoslovie::Bodky }
                }
                "tempo" => n.tempo = v.parse().unwrap_or(n.tempo).min(16),
                "vzhlad" => n.vzhlad = VZHLADY.iter().position(|x| x.0 == v).unwrap_or(0),
                "hudba" if !v.is_empty() => n.hudba.push(PathBuf::from(v)),
                "ly_vyrovnat" => n.lyra.vyrovnat = v != "0",
                "ly_ladenie" => n.lyra.ladenie = v == "1",
                "ly_vizualizer" => n.lyra.vizualizer = v == "1",
                "posun_servera_min" => {
                    n.posun_servera_min = v.parse().ok().filter(|p: &i32| p.abs() <= 14 * 60)
                }
                _ => {}
            }
        }
        n
    }

    pub fn nacitaj(priecinok_aplikacie: &Path) -> Nastavenia {
        fs::read_to_string(priecinok_aplikacie.join(SUBOR))
            .map(|t| Nastavenia::z_textu(&t))
            .unwrap_or_default()
    }

    pub fn uloz(&self, priecinok_aplikacie: &Path) -> io::Result<()> {
        fs::create_dir_all(priecinok_aplikacie)?;
        fs::write(priecinok_aplikacie.join(SUBOR), self.text())
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn tam_a_spat() {
        let n = Nastavenia {
            priecinok: PathBuf::from("D:\\Filmy"),
            predstih_min: 3,
            presah_min: 20,
            jazyky: vec!["slk".into(), "eng".into()],
            len_moje_zvuk: true,
            zvukovy_opis: true,
            len_moje_titulky: true,
            odporucania: false,
            stlmit_pozrete: false,
            dalsi_sam: false,
            titulky_velkost: 130,
            titulky_kedy: KedyTitulky::Nikdy,
            hdr_obrazovka: true,
            kinovna_filmy: false,
            kinovna_serialy: true,
            posun_servera_min: Some(60),
            sluzba_sledovania: Some("https://sledovanie.example".into()),
            kapitoly: false,
            kapitoly_min: 12,
            subezne: 3,
            na_stiahnutie: PathBuf::from("D:\\Na stiahnutie"),
            nazvoslovie: Nazvoslovie::Klasicke,
            tempo: 0,
            vzhlad: 3,
            hudba: vec![PathBuf::from("D:\\Hudba"), PathBuf::from("E:\\CD")],
            lyra: ZvukLyry { vyrovnat: false, ladenie: true, vizualizer: true },
        };
        assert_eq!(Nastavenia::z_textu(&n.text()), n);
        assert_eq!(jazyky_z_textu("SLK, ces;x1, eng  de"), ["slk", "ces", "eng", "de"]);
        let z = Nastavenia::z_textu("predstih_min=9999\nnezname=1\ntitulky_velkost=900\n");
        assert_eq!((z.titulky_velkost, z.dalsi_sam), (100, true));
        assert_eq!(z.predstih_min, 120);
        assert_eq!(z.presah_min, 10);
        assert_eq!(z.tempo, 4, "predvolene nie naplno");
        assert_eq!(z.nazvoslovie, Nazvoslovie::Bodky, "predvolené názvoslovie č. 2");
    }
}
