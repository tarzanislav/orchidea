//! Farby okna zberača meraní – jeden jazyk s TV krabičkou a Pohľadom: plochy, text a akcent z témy ORCHIDEE
//! (`orchidea_vzhlad::tema` – tmavá „Noc“ je predvolená, svetlá „Ľan“ nie je biela), k tomu farby zariadení,
//! udalostí a pásma teploty podľa chladného systému.
//!
//! Čistá logika bez Windows (skúšky na Linuxe): každý text okna má voči každému svojmu pozadiu kontrast aspoň
//! 4,5 : 1 podľa WCAG 2.2 v oboch režimoch, farba zariadenia ako grafika (prúžok, štvorček, čiara grafu) aspoň 3 : 1.
//! Text nosí farby textu, nie farbu zariadenia – zariadenie označí farebná značka vedľa neho.
//!
//! Farby zariadení: osem odtieňov v pevnom poradí (modrá, oranžová, tyrkysová, horčicová, ružová, zelená, fialová,
//! červená) – poradie je overené na odlíšenie aj pri poruchách farbocitu (susedné dvojice, simulácia Machado,
//! Oliveira, Fernandes 2009, OKLab ΔE ≥ 8), svetlé odtiene stmavené na kontrast 3 : 1 voči ploche „Ľan“.
//! Číslo zariadenia určuje farbu natrvalo (01 vždy modrá) – farba nezávisí od poradia v tabuľke.

#![cfg_attr(not(windows), allow(dead_code))]

use orchidea_pismo::zmiesaj;
use orchidea_vzhlad::Farba;
use orchidea_vzhlad::tema::{LAN, NOC, Tema};

/// Farby zariadení 01–08 (ďalšie čísla sa opakujú od 01) – tmavý režim.
pub const ZARIADENIA_TMAVE: [Farba; 8] =
    [0x338CED, 0xE76624, 0x00A888, 0xD28E05, 0xE24D8B, 0x0AAC23, 0x9887EF, 0xEB6263];
/// Farby zariadení – svetlý režim (rovnaké odtiene, tmavšie).
pub const ZARIADENIA_SVETLE: [Farba; 8] =
    [0x257DE0, 0xCA5E28, 0x008F73, 0xA97400, 0xB96386, 0x008A17, 0x6A4CE2, 0xE34344];

/// Krytie farby zariadenia v podfarbení stĺpca tabuľky výsledkov (jemné – text ostane čitateľný).
pub const ODTIEN_STLPCA: u8 = 0x1C;

/// Pásma teploty (chladný systém): cieľ 60 °C, strop 70 °C.
pub const TEPLA_C: f64 = 50.0;
pub const CIEL_C: f64 = 60.0;
pub const STROP_C: f64 = 70.0;

/// Úloha farby textu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Ton {
    #[default]
    Bezny,
    /// sivá – chýbajúca alebo vedľajšia hodnota („–“, „dekodér nenájdený“)
    Druhy,
    /// chyba, zlyhanie, „No space“, „bez správy“, teplota od stropu 70 °C
    Chyba,
    /// aktualizácia potvrdená, HOTOVÉ, ✓, teplota pod 50 °C, hodnotenie „Super“
    Uspech,
    /// hodnotenie „Vynikajúce“ (druhý odtieň zelenej)
    Vynikajuce,
    /// inštalácia zberača (modrá)
    Info,
    /// skúška filmu A6 (fialová)
    Film,
    /// teplota 50–60 °C
    Jantar,
    /// teplota 60–70 °C
    Oranzova,
}

/// Vzhľad textu bunky.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Styl {
    pub ton: Ton,
    pub tucne: bool,
    pub kurziva: bool,
}

impl Styl {
    pub const BEZNY: Styl = Styl { ton: Ton::Bezny, tucne: false, kurziva: false };
    pub const TUCNE: Styl = Styl { ton: Ton::Bezny, tucne: true, kurziva: false };
    /// sivá kurzíva – „–“, „dekodér nenájdený“, „neustálila sa“
    pub const CHYBA_HODNOTY: Styl = Styl { ton: Ton::Druhy, tucne: false, kurziva: true };

    pub fn ton(ton: Ton) -> Styl {
        Styl { ton, tucne: ton == Ton::Chyba, kurziva: false }
    }
}

/// Farby okna v jednom režime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paleta {
    pub tmava: bool,
    pub tema: &'static Tema,
    /// pozadie okna a kariet
    pub okno: Farba,
    /// pozadie tabuliek a grafov (vyššia plocha)
    pub zoznam: Farba,
    /// každý druhý riadok tabuľky
    pub zebra: Farba,
    /// vybraný riadok
    pub vyber: Farba,
    pub hlavicka: Farba,
    /// pole na písanie (hľadanie, spotreba)
    pub pole: Farba,
    pub tlacidlo: Farba,
    pub tlacidlo_stlacene: Farba,
    pub okraj: Farba,
    pub okraj_silny: Farba,
    pub text: Farba,
    pub text_druhy: Farba,
    pub text_vypnuty: Farba,
    pub akcent: Farba,
    pub akcent_text: Farba,
    pub zameranie: Farba,
    /// pás novej verzie zberača
    pub pas: Farba,
    pub chyba: Farba,
    pub uspech: Farba,
    pub vynikajuce: Farba,
    pub info: Farba,
    pub film: Farba,
    pub jantar: Farba,
    pub oranzova: Farba,
    pub zariadenia: [Farba; 8],
}

/// Paleta okna: `tmava` – téma „Noc“, inak „Ľan“. Farby udalostí sú odvodené z farieb témy (úspech, chyba, akcent,
/// hviezda) a posunuté tak, aby text splnil 4,5 : 1 aj na vybranom riadku a v podfarbenom stĺpci zariadenia.
pub fn paleta(tmava: bool) -> Paleta {
    let t: &'static Tema = if tmava { &NOC } else { &LAN };
    let zoznam = t.plocha_vyssia;
    if tmava {
        Paleta {
            tmava,
            tema: t,
            okno: t.plocha,
            zoznam,
            zebra: zmiesaj(zoznam, t.prvok_pod_mysou, 0x40),
            vyber: zmiesaj(zoznam, t.akcent, 0x30),
            hlavicka: t.plocha,
            pole: t.prvok,
            tlacidlo: t.prvok,
            tlacidlo_stlacene: t.prvok_stlaceny,
            okraj: t.okraj,
            okraj_silny: t.okraj_silny,
            text: t.text,
            text_druhy: 0xAAAFB8,
            text_vypnuty: t.text_vypnuty,
            akcent: t.akcent,
            akcent_text: t.akcent_text,
            zameranie: t.zameranie,
            pas: zmiesaj(t.plocha, t.uspech, 0x2A),
            chyba: 0xFF877D,
            uspech: t.uspech,
            vynikajuce: 0x9ED46A,
            info: 0x63AEFF,
            film: t.akcent_v_texte,
            jantar: t.hviezda,
            oranzova: 0xFF9A4A,
            zariadenia: ZARIADENIA_TMAVE,
        }
    } else {
        let uspech = 0x155E3B;
        Paleta {
            tmava,
            tema: t,
            okno: t.plocha,
            zoznam,
            zebra: zmiesaj(zoznam, t.prvok, 0x40),
            vyber: zmiesaj(zoznam, t.akcent, 0x30),
            hlavicka: t.plocha,
            pole: t.plocha_vyssia,
            tlacidlo: t.prvok,
            tlacidlo_stlacene: t.prvok_stlaceny,
            okraj: t.okraj,
            okraj_silny: t.okraj_silny,
            text: t.text,
            text_druhy: t.text_druhy,
            text_vypnuty: t.text_vypnuty,
            akcent: t.akcent,
            akcent_text: t.akcent_text,
            zameranie: t.zameranie,
            pas: zmiesaj(zoznam, uspech, 0x22),
            chyba: 0x9F211A,
            uspech,
            vynikajuce: 0x376010,
            info: 0x1B5299,
            film: t.akcent_v_texte,
            jantar: 0x724B05,
            oranzova: 0x873E0D,
            zariadenia: ZARIADENIA_SVETLE,
        }
    }
}

impl Paleta {
    pub fn farba(&self, ton: Ton) -> Farba {
        match ton {
            Ton::Bezny => self.text,
            Ton::Druhy => self.text_druhy,
            Ton::Chyba => self.chyba,
            Ton::Uspech => self.uspech,
            Ton::Vynikajuce => self.vynikajuce,
            Ton::Info => self.info,
            Ton::Film => self.film,
            Ton::Jantar => self.jantar,
            Ton::Oranzova => self.oranzova,
        }
    }

    /// Farba zariadenia podľa čísla (01 → prvá; po ôsmej sa opakujú).
    pub fn zariadenie(&self, cislo: u32) -> Farba {
        self.zariadenia[(cislo.max(1) - 1) as usize % self.zariadenia.len()]
    }

    /// Pozadie bunky v stĺpci zariadenia (jemné podfarbenie) – `zebra` pre každý druhý riadok; vybraný riadok má
    /// vždy `vyber` (bez podfarbenia).
    pub fn odtien(&self, cislo: u32, zebra: bool) -> Farba {
        zmiesaj(if zebra { self.zebra } else { self.zoznam }, self.zariadenie(cislo), ODTIEN_STLPCA)
    }

    #[cfg(test)]
    /// Všetky pozadia, na ktorých okno píše text v ľubovoľnej farbe (na skúšku kontrastu); tlačidlá majú len
    /// bežný text.
    pub fn pozadia_textu(&self) -> Vec<(String, Farba)> {
        let mut v = vec![
            ("okno".to_string(), self.okno),
            ("zoznam".into(), self.zoznam),
            ("zebra".into(), self.zebra),
            ("vybraný riadok".into(), self.vyber),
            ("hlavička".into(), self.hlavicka),
            ("pole".into(), self.pole),
            ("pás novej verzie".into(), self.pas),
        ];
        for c in 1..=self.zariadenia.len() as u32 {
            v.push((format!("stĺpec zariadenia {c:02}"), self.odtien(c, false)));
            v.push((format!("stĺpec zariadenia {c:02} (zebra)"), self.odtien(c, true)));
        }
        v
    }
}

/// Farba pre Windows (COLORREF 0x00BBGGRR) z 0xRRGGBB.
pub fn colorref(f: Farba) -> u32 {
    ((f & 0xFF) << 16) | (f & 0xFF00) | ((f >> 16) & 0xFF)
}

// ---------------------------------------------------------------- udalosti

/// Druh udalosti podľa textu (riadok denníka, stav aktualizácie či merania, hlásenie krabičky): chyby a zlyhania
/// červeno, potvrdené a HOTOVÉ zeleno, inštalácia zberača modro, skúška filmu A6 fialovo.
pub fn ton_udalosti(t: &str) -> Ton {
    let m = t.to_lowercase();
    let je = |slova: &[&str]| slova.iter().any(|s| m.contains(s));
    if je(&crate::prehlad::ZNAKY_CHYBY) || je(&["bez správy", "neodpovedá", "stav=chyba", "upozornenie"]) {
        Ton::Chyba
    } else if je(&[
        "zberač sa aktualizuje",
        "nová verzia zberača",
        "aktualizácia zberača",
        "inštaluje",
        "inštalujem",
    ]) {
        Ton::Info
    } else if je(&["potvrdená", "hotové", "beží nová verzia", "meranie dobehlo", "vychladol"]) {
        Ton::Uspech
    } else if je(&["film (a6)", "film_vysledok", "skúška prehrávania"]) {
        Ton::Film
    } else {
        Ton::Bezny
    }
}

/// Vzhľad textu udalosti (chyba tučne).
pub fn styl_udalosti(t: &str) -> Styl {
    Styl::ton(ton_udalosti(t))
}

// ---------------------------------------------------------------- hodnotenie krabičky

/// Vzhľad hodnotenia (karta 3): Super a Vynikajúce dva odtiene zelenej, Dobré modro, Zlé červeno – vždy tučne.
pub fn styl_hodnotenia(h: crate::prehlad::Hodnotenie) -> Styl {
    use crate::prehlad::Hodnotenie as H;
    let ton = match h {
        H::Super => Ton::Uspech,
        H::Vynikajuce => Ton::Vynikajuce,
        H::Dobre => Ton::Info,
        H::Zle => Ton::Chyba,
    };
    Styl { ton, tucne: true, kurziva: false }
}

// ---------------------------------------------------------------- teplota a výsledky

/// Pásmo teploty: pod 50 °C zelená, 50–60 °C jantárová, 60–70 °C oranžová, od 70 °C červená.
pub fn ton_teploty(c: f64) -> Ton {
    if c < TEPLA_C {
        Ton::Uspech
    } else if c < CIEL_C {
        Ton::Jantar
    } else if c < STROP_C {
        Ton::Oranzova
    } else {
        Ton::Chyba
    }
}

/// Vzhľad teploty – nad cieľom 60 °C tučne.
pub fn styl_teploty(c: f64) -> Styl {
    Styl { ton: ton_teploty(c), tucne: c >= CIEL_C, kurziva: false }
}

/// Najvyššia teplota v texte bunky („51,7 → 54,6 °C“, „57,0 °C (v 2:00)“, „54,6 °C od 2:30“); časy sa nerátajú.
pub fn teplota_v_texte(t: &str) -> Option<f64> {
    if !t.contains("°C") {
        return None;
    }
    t.split(|c: char| c.is_whitespace() || c == '(' || c == ')')
        .filter(|s| s.chars().next().is_some_and(|c| c.is_ascii_digit()) && !s.contains(':'))
        .filter_map(|s| s.replace(',', ".").parse::<f64>().ok())
        .reduce(f64::max)
}

/// Prvé číslo bunky („32,9 obr./s · zhoda ✓“ → 32,9).
pub fn prve_cislo(t: &str) -> Option<f64> {
    t.split_whitespace().next()?.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Index bunky s najvyšším číslom (aspoň dve bunky s číslom, inak nič) – najlepšia hodnota výkonu tučne.
pub fn najlepsia(bunky: &[String]) -> Option<usize> {
    let v: Vec<(usize, f64)> =
        bunky.iter().enumerate().filter_map(|(i, b)| Some((i, prve_cislo(b)?))).collect();
    if v.len() < 2 {
        return None;
    }
    v.iter().copied().reduce(|a, b| if b.1 > a.1 { b } else { a }).map(|x| x.0)
}

/// Hodnota bez výsledku (sivá kurzíva).
pub fn bez_hodnoty(t: &str) -> bool {
    let t = t.trim();
    t.is_empty() || t == "–" || ["dekodér nenájdený", "neustálila sa", "bez dokončeného merania"].contains(&t)
}

/// Vzhľad bunky tabuľky výsledkov (karta 3) podľa ukazovateľa (`prehlad::UKAZOVATELE`) a textu; `najlepsia` –
/// najvyšší výkon v riadku HEVC.
pub fn styl_vysledku(ukazovatel: &str, text: &str, najlepsia: bool) -> Styl {
    if bez_hodnoty(text) {
        return Styl::CHYBA_HODNOTY;
    }
    if text.contains('✗') {
        return Styl::ton(Ton::Chyba);
    }
    if ukazovatel.starts_with("Teplota")
        && let Some(c) = teplota_v_texte(text)
    {
        return styl_teploty(c);
    }
    if ukazovatel.starts_with("HEVC") {
        return Styl { ton: Ton::Uspech, tucne: najlepsia, kurziva: false };
    }
    if ukazovatel.starts_with("H.264") {
        // „1 z 3 skúšok presne“
        let mut c = text.split_whitespace();
        return match (c.next(), c.nth(1)) {
            (Some(a), Some(b)) if a == b => Styl::ton(Ton::Uspech),
            _ => Styl::ton(Ton::Jantar),
        };
    }
    if ukazovatel.starts_with("Chyby jadra") {
        return if text == "žiadne" { Styl::ton(Ton::Uspech) } else { Styl::ton(Ton::Chyba) };
    }
    if ukazovatel.starts_with("Zvuk") && !text.starts_with("podtečení 0") {
        return Styl::ton(Ton::Jantar);
    }
    if text.contains('✓') {
        return Styl::ton(Ton::Uspech);
    }
    Styl::BEZNY
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_vzhlad::kontrast::{lab, pomer, svietivost};

    fn obe() -> [Paleta; 2] {
        [paleta(true), paleta(false)]
    }

    #[test]
    fn text_ma_kontrast_aspon_4_5_na_kazdom_pozadi() {
        for p in obe() {
            let texty = [
                ("text", p.text),
                ("sivý text", p.text_druhy),
                ("chyba", p.chyba),
                ("úspech", p.uspech),
                ("vynikajúce", p.vynikajuce),
                ("inštalácia", p.info),
                ("film", p.film),
                ("jantárová", p.jantar),
                ("oranžová", p.oranzova),
            ];
            for (meno_p, poz) in p.pozadia_textu() {
                for (meno_t, f) in texty {
                    let k = pomer(f, poz);
                    assert!(
                        k >= 4.5,
                        "{} režim: {meno_t} #{f:06X} na {meno_p} #{poz:06X} = {k:.2} : 1",
                        p.tema.druh
                    );
                }
            }
            // tlačidlá: bežný text, zapnutý prepínač text na akcente
            for poz in [p.tlacidlo, p.tlacidlo_stlacene] {
                assert!(pomer(p.text, poz) >= 4.5, "{}: text tlačidla na #{poz:06X}", p.tema.druh);
            }
            assert!(pomer(p.akcent_text, p.akcent) >= 4.5);
        }
    }

    #[test]
    fn farby_zariadeni_su_viditelne_a_odlisitelne() {
        for p in obe() {
            for (i, &f) in p.zariadenia.iter().enumerate() {
                for (meno, poz) in
                    [("okno", p.okno), ("zoznam", p.zoznam), ("zebra", p.zebra), ("hlavička", p.hlavicka)]
                {
                    let k = pomer(f, poz);
                    assert!(
                        k >= 3.0,
                        "{}: zariadenie {} #{f:06X} na {meno} = {k:.2} : 1",
                        p.tema.druh,
                        i + 1
                    );
                }
            }
            // každá dvojica farieb je odlíšiteľná (CIELAB ΔE*76 ≥ 20)
            for i in 0..8 {
                for j in i + 1..8 {
                    let (a, b) = (lab(p.zariadenia[i]), lab(p.zariadenia[j]));
                    let de = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)).sqrt();
                    assert!(de >= 20.0, "{}: zariadenia {} a {} ΔE {de:.1}", p.tema.druh, i + 1, j + 1);
                }
            }
            assert_eq!(p.zariadenie(1), p.zariadenia[0]);
            assert_eq!(p.zariadenie(9), p.zariadenia[0], "deviate zariadenie má farbu prvého");
            assert_eq!(p.zariadenie(0), p.zariadenia[0]);
        }
    }

    #[test]
    fn tmavy_rezim_neoslnuje_a_svetly_nie_je_biely() {
        let t = paleta(true);
        for f in [t.okno, t.zoznam, t.zebra, t.vyber, t.hlavicka, t.pole, t.tlacidlo, t.pas] {
            assert!(svietivost(f) < 0.06, "tmavá plocha #{f:06X} je príliš svetlá");
        }
        let s = paleta(false);
        let hranica = svietivost(orchidea_vzhlad::tema::SVETLA_HRANICA);
        for f in [s.okno, s.zoznam, s.zebra, s.vyber, s.hlavicka, s.pole, s.tlacidlo, s.pas] {
            assert!(svietivost(f) <= hranica + 1e-9, "svetlá plocha #{f:06X} je svetlejšia ako hranica");
        }
        assert_eq!((t.okno, s.okno), (NOC.plocha, LAN.plocha), "plochy z témy ORCHIDEE");
        assert_eq!(colorref(0x123456), 0x563412);
    }

    #[test]
    fn udalosti_maju_farbu() {
        for (t, ton) in [
            ("01 ODROID C4: aktualizácia 1c0d2d9 zlyhala: spojenie", Ton::Chyba),
            ("aktualizacia-klic: No space left on device (os error 28)", Ton::Chyba),
            ("bez správy od 12:40 (HOTOVÉ neprišlo)", Ton::Chyba),
            ("neodpovedá · posledný riadok denníka 13:00", Ton::Chyba),
            ("film (A6): FILM_VYSLEDOK cas_s=20 stav=chyba", Ton::Chyba),
            ("potvrdená", Ton::Uspech),
            ("hotové 13:05", Ton::Uspech),
            ("01 ODROID C4: aktualizácia 1c0d2d9 potvrdená (beží, zberač odpovedá)", Ton::Uspech),
            ("zberač sa aktualizuje: abc → def – zavrie sa", Ton::Info),
            ("nová verzia zberača beef123 prevzatá zo servera a overená", Ton::Info),
            ("inštaluje sa", Ton::Info),
            ("film (A6): prehrávanie 20,0 s · zobrazených 479 z 480 · chybných 0 · stav ok", Ton::Film),
            ("synchronizácia so serverom: stiahnuté 2 kB", Ton::Bezny),
            ("meria – 46 kB, posledný záznam pred 2 min", Ton::Bezny),
        ] {
            assert_eq!(ton_udalosti(t), ton, "{t}");
        }
        assert!(styl_udalosti("zlyhala").tucne, "chyba tučne");
        assert!(!styl_udalosti("potvrdená").tucne);
    }

    #[test]
    fn hodnotenie_ma_vlastne_farby() {
        use crate::prehlad::Hodnotenie as H;
        let tony = [H::Super, H::Vynikajuce, H::Dobre, H::Zle].map(|h| styl_hodnotenia(h).ton);
        assert_eq!(tony, [Ton::Uspech, Ton::Vynikajuce, Ton::Info, Ton::Chyba]);
        for p in obe() {
            let (a, b) = (lab(p.uspech), lab(p.vynikajuce));
            let de = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)).sqrt();
            assert!(de >= 20.0, "{}: Super a Vynikajúce ΔE {de:.1}", p.tema.druh);
        }
    }

    #[test]
    fn teplota_podla_chladneho_systemu() {
        assert_eq!(
            [49.9, 50.0, 59.9, 60.0, 69.9, 70.0, 85.0].map(ton_teploty),
            [Ton::Uspech, Ton::Jantar, Ton::Jantar, Ton::Oranzova, Ton::Oranzova, Ton::Chyba, Ton::Chyba]
        );
        assert!(styl_teploty(60.0).tucne && !styl_teploty(59.0).tucne);
        assert_eq!(teplota_v_texte("51,7 → 54,6 °C"), Some(54.6));
        assert_eq!(teplota_v_texte("57,0 °C (v 2:00)"), Some(57.0));
        assert_eq!(teplota_v_texte("54,6 °C od 2:30"), Some(54.6));
        assert_eq!(teplota_v_texte("71 °C"), Some(71.0));
        assert_eq!(teplota_v_texte("strop 1404 MHz"), None);
        assert_eq!(styl_vysledku("Teplota najvyššia", "72,0 °C (v 2:00)", false).ton, Ton::Chyba);
        assert_eq!(styl_vysledku("Teplota ustálená", "45,0 °C od 2:30", false).ton, Ton::Uspech);
        assert_eq!(styl_vysledku("Teplota začiatok → koniec", "51,7 → 64,6 °C", false), styl_teploty(64.6));
    }

    #[test]
    fn vysledky_stavy_a_najlepsi_vykon() {
        let s = |u: &str, t: &str| styl_vysledku(u, t, false);
        assert_eq!(s("HEVC 1080p, 4 vlákna", "32,9 obr./s · zhoda ✓").ton, Ton::Uspech);
        assert!(styl_vysledku("HEVC 1080p, 4 vlákna", "32,9 obr./s · zhoda ✓", true).tucne);
        assert_eq!(s("HEVC 720p, 4 vlákna", "17,7 obr./s · zhoda ✗"), Styl::ton(Ton::Chyba));
        for t in ["dekodér nenájdený", "neustálila sa", "–", "bez dokončeného merania"] {
            assert_eq!(s("H.264 (hardvérový dekodér)", t), Styl::CHYBA_HODNOTY, "{t}");
            assert!(Styl::CHYBA_HODNOTY.kurziva && Styl::CHYBA_HODNOTY.ton == Ton::Druhy);
        }
        assert_eq!(s("H.264 (hardvérový dekodér)", "3 z 3 skúšok presne").ton, Ton::Uspech);
        assert_eq!(s("H.264 (hardvérový dekodér)", "1 z 3 skúšok presne").ton, Ton::Jantar);
        assert_eq!(s("Chyby jadra", "žiadne").ton, Ton::Uspech);
        assert_eq!(s("Chyby jadra", "2 (pozri celý záznam)"), Styl::ton(Ton::Chyba));
        assert_eq!(s("Zvuk HDMI", "podtečení 0 · takt 48000 Hz"), Styl::BEZNY);
        assert_eq!(s("Zvuk HDMI", "podtečení 3 · takt 48000 Hz").ton, Ton::Jantar);
        assert_eq!(s("Vyťaženie procesora", "priemer 46 %, najviac 100 %"), Styl::BEZNY);
        let b = |v: &[&str]| najlepsia(&v.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        assert_eq!(b(&["32,9 obr./s · zhoda ✓", "–", "43,5 obr./s · zhoda ✓", "29,7 obr./s"]), Some(2));
        assert_eq!(b(&["32,9 obr./s", "–"]), None, "jedna hodnota nie je porovnanie");
        assert_eq!(b(&[]), None);
    }
}
