//! Nastavenia prehliadača a editora fotografií (Pohľad) – karta pod kolesom na lište (ikona Nastavenia z návrhu):
//! **téma vzhľadu** (šesť tém z `orchidea_vzhlad::tema`, predvolená tmavá – Noc), **čas jedného obrázka
//! v prezentácii** a **kvalita JPEG pri uložení** upraveného obrázka (bezstratové otočenie a orezanie JPEG sa
//! kvalitou nemení).
//!
//! Voľba sa zapamätá v malom textovom súbore `kľúč=hodnota` (UTF-8): Linux `$XDG_CONFIG_HOME/orchidea/pohlad.txt`
//! (inak `~/.config/orchidea/`), Windows `%APPDATA%\ORCHIDEA\pohlad.txt`. Neznámy kľúč alebo hodnota mimo ponuky
//! sa ticho nahradí predvolenou – poškodený súbor program nezastaví. Zápis cez dočasný súbor a premenovanie.
//!
//! Jedno rozloženie karty slúži kresleniu aj zásahu myšou; klávesnica: šípky hore a dole menia riadok, vľavo
//! a vpravo voľbu, Enter alebo Esc kartu zavrú.

use orchidea_pismo::Pismo;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{NADPIS, NADPIS_VELKY, POPIS, R_VELKE, STITOK, TEXT, TLACIDLO};
use orchidea_vzhlad::prvky::{self, Druh, Stav};
use orchidea_vzhlad::tema::{self, NOC, TEMY, Tema};
use std::path::Path;

/// Čas jedného obrázka v prezentácii (sekundy).
pub const CASY_PREZENTACIE: [u32; 4] = [3, 5, 8, 15];
/// Kvalita JPEG pri uložení: (kvalita 1–100, tradičný opis).
pub const KVALITY_JPEG: [(u8, &str); 3] = [(85, "menší súbor"), (92, "vyvážená"), (98, "najvyššia")];
/// Riadky karty (poradie pre klávesnicu).
pub const RIADKOV: usize = 3;

/// Zapamätané nastavenia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nastavenia {
    pub tema: &'static Tema,
    /// sekundy, jedna z `CASY_PREZENTACIE`
    pub prezentacia_s: u32,
    /// jedna z `KVALITY_JPEG`
    pub kvalita_jpeg: u8,
}

impl Default for Nastavenia {
    fn default() -> Self {
        Nastavenia { tema: &NOC, prezentacia_s: 5, kvalita_jpeg: 92 }
    }
}

impl Nastavenia {
    /// Zo súboru `kľúč=hodnota`; čo chýba alebo nesedí, je predvolené.
    pub fn z_textu(text: &str) -> Nastavenia {
        let mut n = Nastavenia::default();
        for riadok in text.lines() {
            let Some((k, h)) = riadok.split_once('=') else { continue };
            let h = h.trim();
            match k.trim() {
                "tema" => n.tema = tema::podla_mena(h),
                "prezentacia_s" => {
                    if let Some(s) = h.parse().ok().filter(|s| CASY_PREZENTACIE.contains(s)) {
                        n.prezentacia_s = s;
                    }
                }
                "kvalita_jpeg" => {
                    if let Some(q) = h.parse().ok().filter(|q| KVALITY_JPEG.iter().any(|(k, _)| k == q)) {
                        n.kvalita_jpeg = q;
                    }
                }
                _ => {}
            }
        }
        n
    }

    pub fn na_text(&self) -> String {
        format!(
            "# Nastavenia prehliadača a editora fotografií (Pohľad), ORCHIDEA\ntema={}\nprezentacia_s={}\nkvalita_jpeg={}\n",
            self.tema.meno, self.prezentacia_s, self.kvalita_jpeg
        )
    }

    /// Načíta zo súboru (chýbajúci alebo nečitateľný súbor = predvolené).
    pub fn nacitaj(cesta: &Path) -> Nastavenia {
        std::fs::read_to_string(cesta).map(|t| Nastavenia::z_textu(&t)).unwrap_or_default()
    }

    /// Zapíše cez dočasný súbor vedľa cieľa a premenovanie (prerušený zápis nenechá polovičný súbor).
    pub fn uloz(&self, cesta: &Path) -> std::io::Result<()> {
        if let Some(p) = cesta.parent() {
            std::fs::create_dir_all(p)?;
        }
        let mut docasny = cesta.as_os_str().to_owned();
        docasny.push(".orchidea-docasny");
        std::fs::write(&docasny, self.na_text())?;
        std::fs::rename(&docasny, cesta)
    }

    /// Poradie vybranej voľby v riadku karty.
    pub fn vybrana(&self, riadok: usize) -> usize {
        match riadok {
            0 => TEMY.iter().position(|t| t.meno == self.tema.meno).unwrap_or(0),
            1 => CASY_PREZENTACIE.iter().position(|&s| s == self.prezentacia_s).unwrap_or(1),
            _ => KVALITY_JPEG.iter().position(|&(q, _)| q == self.kvalita_jpeg).unwrap_or(1),
        }
    }

    /// Nastaví voľbu (poradie mimo rozsahu sa obmedzí na krajnú). Vráti, či sa niečo zmenilo.
    pub fn nastav(&mut self, volba: Volba) -> bool {
        let pred = *self;
        match volba {
            Volba::Tema(i) => self.tema = TEMY[i.min(TEMY.len() - 1)],
            Volba::Prezentacia(i) => self.prezentacia_s = CASY_PREZENTACIE[i.min(CASY_PREZENTACIE.len() - 1)],
            Volba::Kvalita(i) => self.kvalita_jpeg = KVALITY_JPEG[i.min(KVALITY_JPEG.len() - 1)].0,
            Volba::Zavriet => {}
        }
        *self != pred
    }
}

/// Voľba na karte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Volba {
    Tema(usize),
    Prezentacia(usize),
    Kvalita(usize),
    Zavriet,
}

impl Volba {
    /// Voľba v riadku karty podľa poradia.
    pub fn v_riadku(riadok: usize, i: usize) -> Volba {
        match riadok {
            0 => Volba::Tema(i),
            1 => Volba::Prezentacia(i),
            _ => Volba::Kvalita(i),
        }
    }

    /// Počet volieb v riadku.
    pub fn pocet(riadok: usize) -> usize {
        match riadok {
            0 => TEMY.len(),
            1 => CASY_PREZENTACIE.len(),
            _ => KVALITY_JPEG.len(),
        }
    }

    /// Riadok karty (zavrieť nemá riadok).
    pub fn riadok(self) -> Option<usize> {
        match self {
            Volba::Tema(_) => Some(0),
            Volba::Prezentacia(_) => Some(1),
            Volba::Kvalita(_) => Some(2),
            Volba::Zavriet => None,
        }
    }

    /// Meno na skúšky a samotest okna (`stlac:tema_lan`, `stlac:prezentacia_8`, `stlac:kvalita_98`).
    pub fn id(self) -> String {
        match self {
            Volba::Tema(i) => format!("tema_{}", bez_dlzne(TEMY[i.min(TEMY.len() - 1)].meno)),
            Volba::Prezentacia(i) => {
                format!("prezentacia_{}", CASY_PREZENTACIE[i.min(CASY_PREZENTACIE.len() - 1)])
            }
            Volba::Kvalita(i) => format!("kvalita_{}", KVALITY_JPEG[i.min(KVALITY_JPEG.len() - 1)].0),
            Volba::Zavriet => "nastavenia_zavriet".into(),
        }
    }

    /// Text na štítku: tradičný opis najprv, tvorivé meno témy v zátvorke.
    pub fn text(self) -> String {
        match self {
            Volba::Tema(i) => {
                let t = TEMY[i.min(TEMY.len() - 1)];
                format!("{} ({})", t.druh, t.meno)
            }
            Volba::Prezentacia(i) => format!("{} s", CASY_PREZENTACIE[i.min(CASY_PREZENTACIE.len() - 1)]),
            Volba::Kvalita(i) => {
                let (q, opis) = KVALITY_JPEG[i.min(KVALITY_JPEG.len() - 1)];
                format!("{opis} ({q})")
            }
            Volba::Zavriet => "Zavrieť".into(),
        }
    }
}

/// Malé písmená bez diakritiky (mená na samotest: „Ľan“ → „lan“, „Tŕň“ → „trn“).
fn bez_dlzne(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'ä' | 'Á' | 'Ä' => 'a',
            'č' | 'Č' => 'c',
            'ď' | 'Ď' => 'd',
            'é' | 'É' => 'e',
            'í' | 'Í' => 'i',
            'ľ' | 'ĺ' | 'Ľ' | 'Ĺ' => 'l',
            'ň' | 'Ň' => 'n',
            'ó' | 'ô' | 'Ó' | 'Ô' => 'o',
            'ŕ' | 'Ŕ' => 'r',
            'š' | 'Š' => 's',
            'ť' | 'Ť' => 't',
            'ú' | 'Ú' => 'u',
            'ý' | 'Ý' => 'y',
            'ž' | 'Ž' => 'z',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// Nadpisy riadkov karty.
pub const NADPISY: [&str; RIADKOV] =
    ["Téma vzhľadu", "Prezentácia – čas jedného obrázka", "Kvalita JPEG pri uložení upraveného obrázka"];
/// Poznámka pod kvalitou.
pub const POZNAMKA: &str = "Otočenie, zrkadlenie a orezanie JPEG ostávajú bezstratové.";

const OKRAJ: f32 = 24.0;
const MEDZERA: f32 = 8.0;
/// Vzorka farieb témy pred textom štítka.
const VZORKA: f32 = 14.0;

/// Umiestnená voľba.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Umiestnenie {
    pub volba: Volba,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Rozloženie karty v okne.
#[derive(Debug, Clone, PartialEq)]
pub struct Karta {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub prvky: Vec<Umiestnenie>,
    /// základná čiara nadpisov riadkov
    pub nadpisy: [f32; RIADKOV],
    pub poznamka: f32,
}

impl Karta {
    pub fn na_bode(&self, x: f32, y: f32) -> Option<Volba> {
        self.prvky.iter().find(|u| x >= u.x && x < u.x + u.w && y >= u.y && y < u.y + u.h).map(|u| u.volba)
    }

    pub fn obsahuje(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    /// Stred voľby podľa mena (samotest okna).
    pub fn stred(&self, id: &str) -> Option<(f32, f32)> {
        self.prvky.iter().find(|u| u.volba.id() == id).map(|u| (u.x + u.w / 2.0, u.y + u.h / 2.0))
    }
}

/// Šírka štítka voľby.
fn sirka_stitku(pismo: &Pismo, v: Volba) -> f32 {
    let w = pismo.sirka(&v.text(), TEXT.velkost, TEXT.hrubka) + 24.0;
    if matches!(v, Volba::Tema(_)) { w + VZORKA + 6.0 } else { w }
}

/// Rozloží kartu do okna `sirka × vyska` (štítky sa zalomia, čo sa nezmestí na šírku, ide na ďalší riadok).
pub fn rozloz(pismo: &Pismo, sirka: f32, vyska: f32) -> Karta {
    let w = 600.0f32.min(sirka - 24.0).max(240.0);
    let vnutri = w - 2.0 * OKRAJ;
    let mut prvky = Vec::new();
    let mut nadpisy = [0.0; RIADKOV];
    // y relatívne k hornému okraju karty
    let mut y = 36.0 + 22.0;
    for (r, nadpis) in nadpisy.iter_mut().enumerate() {
        y += if r == 0 { 14.0 } else { 26.0 };
        *nadpis = y;
        y += 12.0;
        let mut x = 0.0f32;
        for i in 0..Volba::pocet(r) {
            let v = Volba::v_riadku(r, i);
            let sw = sirka_stitku(pismo, v).min(vnutri);
            if x > 0.0 && x + sw > vnutri {
                x = 0.0;
                y += STITOK + MEDZERA;
            }
            prvky.push(Umiestnenie { volba: v, x: OKRAJ + x, y, w: sw, h: STITOK });
            x += sw + MEDZERA;
        }
        y += STITOK;
    }
    y += 24.0;
    let poznamka = y;
    y += 16.0;
    let zw = pismo.sirka(&Volba::Zavriet.text(), 13.0, 1.5) + 32.0;
    prvky.push(Umiestnenie { volba: Volba::Zavriet, x: w - OKRAJ - zw, y, w: zw, h: TLACIDLO });
    let h = y + TLACIDLO + OKRAJ;
    let x0 = ((sirka - w) / 2.0).max(12.0).round();
    let y0 = ((vyska - h) / 2.0).max(12.0).round();
    for u in &mut prvky {
        u.x += x0;
        u.y += y0;
    }
    Karta { x: x0, y: y0, w, h, prvky, nadpisy: nadpisy.map(|n| n + y0), poznamka: poznamka + y0 }
}

/// Stav karty na kreslenie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StavKarty<'a> {
    pub nastavenia: &'a Nastavenia,
    pub pod_mysou: Option<Volba>,
    /// riadok so zameraním klávesnicou (rámik okolo vybranej voľby)
    pub zameranie: Option<usize>,
    pub chyba: Option<&'a str>,
}

/// Nakreslí kartu nastavení (modálne okno nad prehliadačom, ako nápoveda).
pub fn kresli(k: &mut Kreslic, t: &Tema, karta: &Karta, s: &StavKarty) {
    let (x0, y0, w, h) = (karta.x, karta.y, karta.w, karta.h);
    k.tien(x0, y0, w, h, R_VELKE, 18.0, t.tien.max(4));
    k.obdlznik(x0, y0, w, h, R_VELKE, t.plocha_vyssia);
    k.ram_dnu(x0, y0, w, h, R_VELKE, 1.0, t.okraj_silny);
    k.ikona(orchidea_vzhlad::ikony::Ikona::Nastavenia, x0 + OKRAJ, y0 + 22.0, 20.0, t.text);
    k.text("Nastavenia", x0 + OKRAJ + 30.0, y0 + 38.0, NADPIS_VELKY, t.text);
    for (r, nadpis) in NADPISY.iter().enumerate() {
        let n = k.pismo.skrat(nadpis, w - 2.0 * OKRAJ, NADPIS.velkost, NADPIS.hrubka);
        k.text(&n, x0 + OKRAJ, karta.nadpisy[r], NADPIS, t.akcent_v_texte);
    }
    for u in &karta.prvky {
        let stav =
            if s.zameranie.is_some() && s.zameranie == u.volba.riadok() && Some(u.volba) == vybrana(s, u) {
                Stav::Zamerany
            } else if s.pod_mysou == Some(u.volba) {
                Stav::PodMysou
            } else {
                Stav::Bezny
            };
        match u.volba {
            Volba::Zavriet => {
                prvky::tlacidlo(k, t, Druh::Druhe, stav, false, u.x, u.y, u.h, None, Some("Zavrieť"));
                if !t.vysoky_kontrast {
                    k.ram_dnu(u.x, u.y, u.w, u.h, orchidea_vzhlad::miery::R_MALE, 1.0, t.okraj_silny);
                }
            }
            Volba::Tema(i) => {
                let vybrany = Some(u.volba) == vybrana(s, u);
                kresli_stitok(k, t, stav, u, &u.volba.text(), vybrany);
                // vzorka: plocha témy s akcentom v strede a okrajom (viditeľná na každej ploche)
                let v = TEMY[i];
                let (vx, vy) = (u.x + 10.0, u.y + (u.h - VZORKA) / 2.0);
                k.kruh(vx + VZORKA / 2.0, vy + VZORKA / 2.0, VZORKA / 2.0, t.okraj_silny);
                k.kruh(vx + VZORKA / 2.0, vy + VZORKA / 2.0, VZORKA / 2.0 - 1.0, v.plocha);
                k.kruh(vx + VZORKA / 2.0, vy + VZORKA / 2.0, 3.0, v.akcent);
            }
            v => {
                let vybrany = Some(v) == vybrana(s, u);
                kresli_stitok(k, t, stav, u, &v.text(), vybrany);
            }
        }
    }
    let (text, farba) = match s.chyba {
        Some(c) => (format!("Nastavenia sa nepodarilo zapamätať: {c}"), t.chyba),
        None => (POZNAMKA.to_string(), t.text_druhy),
    };
    let text = k.pismo.skrat(&text, w - 2.0 * OKRAJ, POPIS.velkost, POPIS.hrubka);
    k.text(&text, x0 + OKRAJ, karta.poznamka, POPIS, farba);
}

/// Vybraná voľba riadku, v ktorom leží `u`.
fn vybrana(s: &StavKarty, u: &Umiestnenie) -> Option<Volba> {
    u.volba.riadok().map(|r| Volba::v_riadku(r, s.nastavenia.vybrana(r)))
}

/// Štítok s pevnou šírkou z rozloženia (text témy posunutý za vzorku).
fn kresli_stitok(k: &mut Kreslic, t: &Tema, stav: Stav, u: &Umiestnenie, text: &str, vybrany: bool) {
    let (vypln, popredie) = match (vybrany, stav) {
        (true, Stav::PodMysou) => (t.akcent_pod_mysou, t.akcent_text),
        (true, _) => (t.akcent, t.akcent_text),
        // karta leží vo vyššej vrstve – štítok o stupeň výraznejší ako na ploche, aby bol viditeľný aj v tmavých témach
        (false, Stav::PodMysou) => (t.prvok_stlaceny, t.text),
        (false, _) => (t.prvok_pod_mysou, t.text),
    };
    k.obdlznik(u.x, u.y, u.w, u.h, u.h / 2.0, vypln);
    if t.vysoky_kontrast && !vybrany {
        k.ram_dnu(u.x, u.y, u.w, u.h, u.h / 2.0, 1.0, t.okraj_silny);
    }
    let vlavo = if matches!(u.volba, Volba::Tema(_)) { 12.0 + VZORKA + 6.0 } else { 12.0 };
    // šírka štítka je z rozloženia podľa tej istej miery – skráti sa len v úzkom okne (0,5 bodu na zaokrúhlenie)
    let text = k.pismo.skrat(text, u.w - vlavo - 12.0 + 0.5, TEXT.velkost, TEXT.hrubka);
    let x = u.x + vlavo;
    k.text(&text, x, zakladna_v_strede(u.y, u.h, TEXT), TEXT, popredie);
    if stav == Stav::Zamerany {
        prvky::zameranie(k, t, u.x, u.y, u.w, u.h, u.h / 2.0);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn subor_a_volby() {
        let n = Nastavenia::default();
        assert_eq!(n.tema.meno, "Noc");
        assert_eq!(Nastavenia::z_textu(&n.na_text()), n);
        let mut m = n;
        assert!(m.nastav(Volba::Tema(1)) && m.nastav(Volba::Prezentacia(3)) && m.nastav(Volba::Kvalita(2)));
        assert!(!m.nastav(Volba::Kvalita(2)));
        assert_eq!((m.tema.meno, m.prezentacia_s, m.kvalita_jpeg), ("Ľan", 15, 98));
        assert_eq!(Nastavenia::z_textu(&m.na_text()), m);
        assert_eq!((m.vybrana(0), m.vybrana(1), m.vybrana(2)), (1, 3, 2));
        // poškodený súbor: čo nesedí, je predvolené
        let p =
            Nastavenia::z_textu("tema=Neznáma\nprezentacia_s=7\nkvalita_jpeg=abc\nnic\n=\nkvalita_jpeg=85");
        assert_eq!((p.tema.meno, p.prezentacia_s, p.kvalita_jpeg), ("Noc", 5, 85));
        // mená na samotest a texty štítkov (tradičný opis najprv)
        let ids: Vec<String> = (0..TEMY.len()).map(|i| Volba::Tema(i).id()).collect();
        assert_eq!(ids, ["tema_noc", "tema_lan", "tema_hmla", "tema_sumrak", "tema_trn", "tema_polnoc"]);
        assert_eq!(Volba::Tema(0).text(), "tmavá (Noc)");
        assert_eq!(Volba::Kvalita(1).text(), "vyvážená (92)");
        assert_eq!(Volba::Prezentacia(2).id(), "prezentacia_8");
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn zapis_a_citanie_suboru() {
        let mut m = Nastavenia::default();
        m.nastav(Volba::Tema(1));
        m.nastav(Volba::Kvalita(2));
        // zápis a čítanie (vytvorí aj priečinok)
        let d = std::env::temp_dir().join(format!("pohlad_nastavenia_{}", std::process::id()));
        let c = d.join("orchidea").join("pohlad.txt");
        m.uloz(&c).unwrap();
        assert_eq!(Nastavenia::nacitaj(&c), m);
        assert!(!d.join("orchidea").join("pohlad.txt.orchidea-docasny").exists());
        assert_eq!(Nastavenia::nacitaj(&d.join("nie_je.txt")), Nastavenia::default());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn rozlozenie_karty() {
        let p = Pismo::stonka();
        for (s, v) in [(1280.0, 860.0), (800.0, 600.0), (420.0, 700.0)] {
            let k = rozloz(&p, s, v);
            assert!(k.x >= 12.0 && k.x + k.w <= s - 11.0, "{s}");
            assert_eq!(k.prvky.len(), TEMY.len() + CASY_PREZENTACIE.len() + KVALITY_JPEG.len() + 1);
            for (i, a) in k.prvky.iter().enumerate() {
                assert!(
                    a.x >= k.x + OKRAJ - 0.01 && a.x + a.w <= k.x + k.w - OKRAJ + 0.01,
                    "{s} {:?}",
                    a.volba
                );
                assert!(a.y + a.h <= k.y + k.h, "{s}");
                for b in &k.prvky[i + 1..] {
                    let prekryv = a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
                    assert!(!prekryv, "{s}: {:?} {:?}", a.volba, b.volba);
                }
                let (cx, cy) = (a.x + a.w / 2.0, a.y + a.h / 2.0);
                assert_eq!(k.na_bode(cx, cy), Some(a.volba));
                assert_eq!(k.stred(&a.volba.id()), Some((cx, cy)));
            }
            // nadpis riadku leží nad jeho štítkami
            for r in 0..RIADKOV {
                let prvy = k.prvky.iter().find(|u| u.volba.riadok() == Some(r)).unwrap();
                assert!(k.nadpisy[r] < prvy.y, "{s} {r}");
            }
            assert!(k.obsahuje(k.x + 1.0, k.y + 1.0) && !k.obsahuje(k.x - 1.0, k.y));
        }
    }
}
