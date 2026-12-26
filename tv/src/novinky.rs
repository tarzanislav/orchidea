//! **„Čo je nové“ – novinky po aktualizácii** (fronta C bod 6, posudok Fable 25. 12.; vlastník 26. 12. 9:55 cez A:
//! „v Stave krabičky blok Novinky po aktualizácii – novinky podľa dátumu, nech si ľudia pozrú, čo je nové“).
//!
//! **Zdroj:** súbor `tv/NOVINKY.TXT` – píše ho vlákno A pri každom vydaní; do programu ide pri zostavení
//! ([`NOVINKY_TXT`]), teda je vnútri podpísaného balíka aktualizácie. Krabička nič nesťahuje, neposiela ani
//! nezapisuje – **história je v súbore** (najviac [`NAJVIAC_VYDANI`] vydaní, najnovšie hore); hostiteľ si na karte
//! pamätá len posledné videné vydanie ([`nevidene`]). Formát a pravidlá sú v hlavičke súboru ([`z_textu`]).
//!
//! **Jedno okno** ([`OknoNoviniek`]) pre Stav krabičky (tlačidlo „Čo je nové“) aj Domov (po aktualizácii raz
//! nenápadný oznam „Systém bol aktualizovaný – čo je nové?“ – [`kresli_oznam`]; OK ho otvorí): zoznam vydaní od
//! najnovšieho, riadok = „Aktualizácia 26. 12. 2026 7:57 (a18a766)“, **OK rozbalí / zbalí** body vydania, ▲ ▼ vyberá,
//! Späť zavrie. Krátke vety pre rodinu, nie pre znalca: čo sa dá robiť, nie ako je to urobené.

use crate::kreslenie::Vzhlad;
use crate::napoveda::{self, Tlacidlo};
use crate::navigacia::Obdlznik;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv};
use orchidea_vzhlad::prvky_tv;
use std::sync::OnceLock;

/// Výška plochy obrazovky TV v bodoch návrhu.
const H: f32 = 1080.0;

/// Najviac vydaní v okne (staršie A zo súboru zmaže; viac sa ani neukáže).
pub const NAJVIAC_VYDANI: usize = 10;

/// Súbor noviniek – v programe od zostavenia (píše A pri každom vydaní).
pub const NOVINKY_TXT: &str = include_str!("../NOVINKY.TXT");

/// **Zapojenie (Domov):** okno noviniek nad Domovom pod tmavou clonou – celý obraz (ako okno predpovede).
pub fn kresli_nad_domovom(d: &crate::domov::Domov, v: &Vzhlad, mierka: f32, okno: &OknoNoviniek) -> Kreslic {
    let mut k = crate::kreslenie::domov(d, v, mierka);
    let st = *d.stupnica();
    kresli_nad(&mut k, v, &st, okno);
    k
}

/// Okno noviniek nad hotovým obrazom `k` (Domov, Stav krabičky) – tmavá clona a okno; to pod clonou sa nemeria.
pub fn kresli_nad(k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, okno: &OknoNoviniek) {
    k.clona(0.0, 0.0, st.sirka_plochy, H, orchidea_vzhlad::tema::CLONA_OBRAZU, 200);
    if let Some(m) = k.merania.as_mut() {
        m.clear();
    }
    okno.kresli(k, v, st, st.sirka_plochy);
}

/// Jedna novinka: ikona a veta v troch jazykoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Novinka {
    pub ikona: Ikona,
    pub sk: String,
    pub cs: String,
    pub en: String,
}

impl Novinka {
    pub fn text(&self, j: Jazyk) -> &str {
        match j {
            Jazyk::Cs => &self.cs,
            Jazyk::Sk => &self.sk,
            Jazyk::En => &self.en,
        }
    }
}

/// Vydanie systému s novinkami; `id` = dátum a čas vydania `RRRR-MM-DD HH:MM` (porovnáva sa ako text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vydanie {
    pub id: String,
    /// verzia (odtlačok) – nepovinná, v zátvorke za dátumom
    pub verzia: Option<String>,
    pub novinky: Vec<Novinka>,
}

impl Vydanie {
    /// „26. 12. 2026 7:57 (a18a766)“ (en „26/12/2026 7:57 (a18a766)“) – dátum podľa jazyka, hodina bez nuly.
    pub fn datum(&self, j: Jazyk) -> String {
        let (d, cas) = self.id.split_once(' ').unwrap_or((&self.id, ""));
        let mut c = d.split('-').map(|x| x.parse::<u32>().unwrap_or(0));
        let (r, m, den) = (c.next().unwrap_or(0), c.next().unwrap_or(0), c.next().unwrap_or(0));
        let mut s = orchidea_lokalizacia::datum_cislami(r as i32, m as u8, den as u8, j);
        if let Some((h, min)) = cas.split_once(':') {
            s += &format!(" {}:{min}", h.parse::<u32>().unwrap_or(0));
        }
        if let Some(v) = &self.verzia {
            s += &format!(" ({v})");
        }
        s
    }

    /// Riadok vydania v okne: „Aktualizácia 26. 12. 2026 7:57 (a18a766)“.
    pub fn nadpis(&self, j: Jazyk) -> String {
        texty::text_s(j, "novinky.vydanie", &[("datum", &self.datum(j))])
    }
}

/// Mená ikon v súbore (`ikona:`) – bez mena alebo neznáme meno je chyba súboru (skúška).
const IKONY: [(&str, Ikona); 17] = [
    ("napoveda", Ikona::Napoveda),
    ("info", Ikona::Info),
    ("casovac", Ikona::Pauza),
    ("hlasitost", Ikona::Hlasitost),
    ("film", Ikona::Film),
    ("serial", Ikona::Serial),
    ("ziva_tv", Ikona::ZivaTv),
    ("hudba", Ikona::Hudba),
    ("fotka", Ikona::Fotka),
    ("titulky", Ikona::Titulky),
    ("hladat", Ikona::Hladat),
    ("nastavenia", Ikona::Nastavenia),
    ("domov", Ikona::Domov),
    ("hviezda", Ikona::Hviezda),
    ("zoznam", Ikona::Zoznam),
    ("historia", Ikona::Historia),
    ("usb", Ikona::UsbKluc),
];

/// `RRRR-MM-DD` alebo `RRRR-MM-DD HH:MM` – id vydania (aj to, čo si hostiteľ pamätá na karte).
pub fn platne_id(h: &str) -> bool {
    let b = h.as_bytes();
    let datum = |b: &[u8]| {
        b.len() == 10
            && b.iter()
                .enumerate()
                .all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
    };
    match b.len() {
        10 => datum(b),
        16 => {
            datum(&b[..10])
                && b[10] == b' '
                && b[13] == b':'
                && [11, 12, 14, 15].iter().all(|&i| b[i].is_ascii_digit())
                && h[11..13].parse::<u8>().is_ok_and(|x| x < 24)
                && h[14..16].parse::<u8>().is_ok_and(|x| x < 60)
        }
        _ => false,
    }
}

/// Hlavička `RRRR-MM-DD HH:MM [verzia]` → (id, verzia).
fn hlavicka(h: &str) -> Option<(String, Option<String>)> {
    let mut c = h.split_whitespace();
    let id = format!("{} {}", c.next()?, c.next()?);
    let verzia = c.next().map(str::to_string);
    let dobra_verzia = verzia
        .as_deref()
        .is_none_or(|v| v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.'));
    (platne_id(&id) && id.len() == 16 && dobra_verzia && c.next().is_none()).then_some((id, verzia))
}

/// Rozpracovaný bod: ikona a texty sk, cs, en.
type Bod = (Option<Ikona>, [Option<String>; 3]);

/// Uzavrie rozpracovaný bod do posledného vydania (chýbajúci jazyk: sk → cs → en).
fn uzavri(v: &mut [Vydanie], bod: &mut Option<Bod>) {
    let Some((ikona, [sk, cs, en])) = bod.take() else { return };
    let Some(vyd) = v.last_mut() else { return };
    let prvy = sk.clone().or(cs.clone()).or(en.clone()).unwrap_or_default();
    vyd.novinky.push(Novinka {
        ikona: ikona.unwrap_or(Ikona::Info),
        sk: sk.clone().unwrap_or(prvy.clone()),
        cs: cs.or(sk.clone()).unwrap_or(prvy.clone()),
        en: en.or(sk).unwrap_or(prvy),
    });
}

/// Prečíta súbor noviniek (formát v hlavičke `tv/NOVINKY.TXT`). Chyba = text s číslom riadku (skúška súboru).
pub fn z_textu(t: &str) -> Result<Vec<Vydanie>, String> {
    let mut v: Vec<Vydanie> = Vec::new();
    let mut bod: Option<Bod> = None;
    for (i, r) in t.lines().enumerate() {
        let (c, r) = (i + 1, r.trim());
        if r.starts_with('#') {
            continue;
        }
        if r.is_empty() {
            uzavri(&mut v, &mut bod);
            continue;
        }
        if let Some(h) = r.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            uzavri(&mut v, &mut bod);
            let (id, verzia) = hlavicka(h)
                .ok_or(format!("riadok {c}: hlavička „[{h}]“ – čakám [RRRR-MM-DD HH:MM] alebo [… verzia]"))?;
            v.push(Vydanie { id, verzia, novinky: Vec::new() });
            continue;
        }
        if v.is_empty() {
            return Err(format!("riadok {c}: text pred prvou hlavičkou vydania"));
        }
        let Some((k, h)) = r.split_once(':') else {
            return Err(format!("riadok {c}: čakám „sk:“, „cs:“, „en:“ alebo „ikona:“"));
        };
        let h = h.trim();
        let b = bod.get_or_insert((None, [None, None, None]));
        let jazyk = match k.trim() {
            "ikona" => {
                let i = IKONY.iter().find(|(m, _)| *m == h).map(|(_, i)| *i);
                b.0 = Some(i.ok_or(format!("riadok {c}: neznáma ikona „{h}“"))?);
                continue;
            }
            "sk" => 0,
            "cs" => 1,
            "en" => 2,
            k => return Err(format!("riadok {c}: neznámy kľúč „{k}“")),
        };
        if h.is_empty() || b.1[jazyk].is_some() {
            return Err(format!("riadok {c}: prázdny alebo druhý text „{}“ v jednom bode", k.trim()));
        }
        b.1[jazyk] = Some(h.to_string());
    }
    uzavri(&mut v, &mut bod);
    if let Some(x) = v.iter().find(|x| x.novinky.is_empty()) {
        return Err(format!("vydanie {} bez noviniek", x.id));
    }
    if let Some(w) = v.windows(2).find(|w| w[0].id <= w[1].id) {
        return Err(format!("vydania nie sú od najnovšieho: {} pred {}", w[0].id, w[1].id));
    }
    Ok(v)
}

/// Vydania od najnovšieho (najviac [`NAJVIAC_VYDANI`]) – zo súboru v programe; chybný súbor = žiadne (skúška
/// v CI to nepustí).
pub fn vydania() -> &'static [Vydanie] {
    static V: OnceLock<Vec<Vydanie>> = OnceLock::new();
    V.get_or_init(|| {
        let mut v = z_textu(NOVINKY_TXT).unwrap_or_default();
        v.truncate(NAJVIAC_VYDANI);
        v
    })
}

/// Vydania novšie ako `posledne_videne` (od najnovšieho); `None` = krabička ešte nič nevidela → len najnovšie
/// (prvý štart nového systému neukáže celú históriu).
pub fn nevidene(posledne_videne: Option<&str>) -> Vec<&'static Vydanie> {
    match posledne_videne {
        None => vydania().first().into_iter().collect(),
        Some(v) => vydania().iter().filter(|x| x.id.as_str() > v).collect(),
    }
}

/// Identifikátor najnovšieho vydania (hostiteľ si ho zapamätá, keď človek oznam alebo okno videl).
pub fn najnovsie() -> Option<&'static str> {
    vydania().first().map(|v| v.id.as_str())
}

/// Výsledok klávesu v okne noviniek.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AkciaNoviniek {
    Nic,
    /// iné zameranie, rozbalené alebo zbalené vydanie – prekresliť okno
    Prekresli,
    /// Späť alebo Domov – zavrieť
    Zavriet,
}

/// Riadok okna: vydanie (poradie, text, rozbalené) alebo novinka (zalomená do riadkov).
#[derive(Debug, Clone, PartialEq)]
enum Riadok {
    Vydanie(usize, String, bool),
    Novinka(Ikona, Vec<String>),
}

/// Okno noviniek – zoznam vydaní, OK rozbalí alebo zbalí zamerané vydanie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OknoNoviniek {
    vydania: Vec<&'static Vydanie>,
    rozbalene: Vec<bool>,
    zamerane: usize,
}

impl OknoNoviniek {
    /// Okno s `vydania` (od najnovšieho), prvých `rozbalit` rozbalených – aspoň najnovšie.
    pub fn nove(vydania: Vec<&'static Vydanie>, rozbalit: usize) -> OknoNoviniek {
        let rozbalit = rozbalit.max(1);
        let rozbalene = (0..vydania.len()).map(|i| i < rozbalit).collect();
        OknoNoviniek { vydania, rozbalene, zamerane: 0 }
    }

    /// Všetky vydania zo súboru; prvých `rozbalit` rozbalených (Domov: toľko, koľko je nevidených).
    pub fn vsetky(rozbalit: usize) -> OknoNoviniek {
        Self::nove(vydania().iter().collect(), rozbalit)
    }

    pub fn zamerane(&self) -> usize {
        self.zamerane
    }

    pub fn rozbalene(&self, i: usize) -> bool {
        self.rozbalene.get(i).copied().unwrap_or(false)
    }

    pub fn vydania(&self) -> &[&'static Vydanie] {
        &self.vydania
    }

    /// Kláves: ▲ ▼ (CH± na prvé a posledné) vyberá vydanie, OK rozbalí alebo zbalí, Späť a Domov zavrú.
    pub fn kluc(&mut self, k: Kluc) -> AkciaNoviniek {
        let n = self.vydania.len();
        let nove = match k {
            Kluc::Spat | Kluc::Domov => return AkciaNoviniek::Zavriet,
            Kluc::Ok if n > 0 => {
                self.rozbalene[self.zamerane] = !self.rozbalene[self.zamerane];
                return AkciaNoviniek::Prekresli;
            }
            Kluc::Hore => self.zamerane.saturating_sub(1),
            Kluc::Dole => (self.zamerane + 1).min(n.saturating_sub(1)),
            Kluc::StranaHore => 0,
            Kluc::StranaDole => n.saturating_sub(1),
            _ => return AkciaNoviniek::Nic,
        };
        if nove == self.zamerane {
            return AkciaNoviniek::Nic;
        }
        self.zamerane = nove;
        AkciaNoviniek::Prekresli
    }

    pub fn riadok_napovedy(&self) -> Vec<(Tlacidlo, &'static str)> {
        let mut v = Vec::new();
        if self.vydania.len() > 1 {
            v.push((Tlacidlo::HoreDole, "napoveda.vybrat"));
        }
        if !self.vydania.is_empty() {
            let ok = if self.rozbalene(self.zamerane) { "napoveda.zbalit" } else { "napoveda.otvorit" };
            v.push((Tlacidlo::Ok, ok));
        }
        v.push((Tlacidlo::Spat, "napoveda.zavriet"));
        v
    }

    /// Obdĺžnik okna na ploche širokej `sirka` (celá výška bezpečnej plochy grafiky).
    pub fn oblast(st: &StupnicaTv, sirka: f32) -> Obdlznik {
        let w = st.rozmer(1280.0).min(sirka - 2.0 * st.okraj_x());
        let h = H - 2.0 * st.okraj_y();
        Obdlznik::novy(((sirka - w) / 2.0).round(), st.okraj_y(), w, h)
    }

    fn riadky(&self, k: &Kreslic, j: Jazyk, st: &StupnicaTv, w: f32) -> Vec<Riadok> {
        let ik = ikona(st);
        let mut v = Vec::new();
        for (i, vyd) in self.vydania.iter().enumerate() {
            let rozbalene = self.rozbalene(i);
            v.push(Riadok::Vydanie(i, vyd.nadpis(j), rozbalene));
            if rozbalene {
                for n in &vyd.novinky {
                    let zalom = prvky_tv::zalom(k, n.text(j), w - ik - st.rozmer(20.0), st.text);
                    v.push(Riadok::Novinka(n.ikona, zalom));
                }
            }
        }
        v
    }

    /// Prvý zobrazený riadok: všetko, keď sa zmestí; inak zamerané vydanie (aj s rozbalenými bodmi, keď sa
    /// zmestia) a pred ním, čo sa zmestí.
    fn prvy(&self, riadky: &[Riadok], vysky: &[f32], miesto: f32) -> usize {
        if vysky.iter().sum::<f32>() <= miesto + 0.5 {
            return 0;
        }
        let h = riadky
            .iter()
            .position(|r| matches!(r, Riadok::Vydanie(i, ..) if *i == self.zamerane))
            .unwrap_or(0);
        let e = riadky[h + 1..]
            .iter()
            .position(|r| matches!(r, Riadok::Vydanie(..)))
            .map_or(riadky.len(), |x| h + 1 + x);
        // koniec: posledný bod vydania, ktorý sa so zameraným riadkom ešte zmestí
        let mut koniec = h;
        let mut sucet = vysky[h];
        while koniec + 1 < e && sucet + vysky[koniec + 1] <= miesto + 0.5 {
            koniec += 1;
            sucet += vysky[koniec];
        }
        let mut s = h;
        while s > 0 && sucet + vysky[s - 1] <= miesto + 0.5 {
            s -= 1;
            sucet += vysky[s];
        }
        s
    }

    /// Nakreslí okno na hotový obraz `k` (hostiteľ pod ním stmaví obrazovku clonou – [`kresli_nad`]).
    pub fn kresli(&self, k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, sirka: f32) {
        let (t, j) = (v.tema, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let o = Self::oblast(st, sirka);
        k.tien(o.x, o.y, o.w, o.h, R_VELKE, 32.0, t.tien.max(6));
        k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, t.plocha_vyssia);
        let p = r(48.0);
        let (x0, w) = (o.x + p, o.w - 2.0 * p);
        let polozky = self.riadok_napovedy();
        let text_nadpisu = texty::text(j, "novinky.nadpis");
        let mut zn = o.y + p + HORE * st.nadpis.velkost;
        // nápoveda vpravo v riadku nadpisu; keď sa nadpis s ňou nezmestí, nápoveda ide pod nadpis
        let wn = napoveda::sirka_riadku_pri_nadpise(k, j, st, &polozky);
        let pri_nadpise = k.sirka(text_nadpisu, st.nadpis) + r(48.0) + wn <= w;
        k.text(&prvky_tv::skrat_na(k, text_nadpisu, w, st.nadpis), x0, zn, st.nadpis, t.text);
        if pri_nadpise {
            let x_nap = x0 + k.sirka(text_nadpisu, st.nadpis) + r(48.0);
            napoveda::kresli_pri_nadpise(k, v, st, x_nap, x0 + w, zn, st.nadpis, &polozky);
        } else {
            let zp = zn - DOLE * st.nadpis.velkost + r(16.0) + HORE * st.text.velkost;
            napoveda::kresli_pri_nadpise(k, v, st, x0, x0 + w, zp, st.text, &polozky);
            zn = zp - HORE * st.text.velkost + HORE * st.nadpis.velkost;
        }
        let hore = zn - DOLE * st.nadpis.velkost + r(24.0);
        let dno = o.y + o.h - p;
        let rt = prvky_tv::rozstup_riadkov(st.text);
        let ik = ikona(st);
        let w_bodu = w - r(48.0);
        let riadky = self.riadky(k, j, st, w_bodu);
        let vyska_vydania = rt + r(24.0);
        // miesto na rámik zamerania okolo riadku vydania (odstup a hrúbka) – nesmie siahnuť na body pod ním
        let ramik = orchidea_vzhlad::miery::TV_ZAMERANIE_ODSTUP + orchidea_vzhlad::miery::TV_ZAMERANIE_HRUBKA;
        let vysky: Vec<f32> = riadky
            .iter()
            .map(|riadok| match riadok {
                Riadok::Vydanie(..) => vyska_vydania + 2.0 * ramik + r(8.0),
                Riadok::Novinka(_, rr) => (rr.len() as f32 * rt).max(ik) + r(12.0),
            })
            .collect();
        let prvy = self.prvy(&riadky, &vysky, dno - hore);
        let mut y = hore;
        let mut posledny = prvy;
        for (i, riadok) in riadky.iter().enumerate().skip(prvy) {
            let h = vysky[i];
            if y + h > dno + 0.5 {
                break;
            }
            match riadok {
                Riadok::Vydanie(iv, s, rozbalene) => {
                    let (yr, hr) = (y + ramik, vyska_vydania);
                    let zamerane = *iv == self.zamerane;
                    let pozadie = if zamerane { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha };
                    k.obdlznik(x0, yr, w, hr, hr / 2.0, pozadie);
                    let zr = yr + (hr - (HORE - DOLE) * st.text.velkost) / 2.0 + HORE * st.text.velkost;
                    sipka(k, (x0 + r(20.0), yr + (hr - ik) / 2.0), ik, *rozbalene, t.akcent_v_texte);
                    let xs = x0 + r(20.0) + ik + r(16.0);
                    k.text(
                        &prvky_tv::skrat_na(k, s, x0 + w - r(24.0) - xs, st.text),
                        xs,
                        zr,
                        st.text,
                        t.text,
                    );
                    if zamerane {
                        prvky_tv::zameranie(k, t, x0, yr, w, hr, hr / 2.0);
                    }
                }
                Riadok::Novinka(ikona_, rr) => {
                    let xi = x0 + r(48.0);
                    k.ikona(*ikona_, xi, y + (HORE - 1.0) * st.text.velkost * 0.5, ik, t.akcent_v_texte);
                    let mut z = y + HORE * st.text.velkost;
                    for s in rr {
                        k.text(s, xi + ik + r(20.0), z, st.text, t.text);
                        z += rt;
                    }
                }
            }
            y += h;
            posledny = i;
        }
        // posuvník, keď sa všetko nezmestí
        if prvy > 0 || posledny + 1 < riadky.len() {
            let n = riadky.len().max(1) as f32;
            prvky_tv::posuvnik(
                k,
                t,
                o.x + o.w - r(24.0),
                hore,
                r(prvky_tv::SIRKA_POSUVNIKA),
                dno - hore,
                prvy as f32 / n * (dno - hore),
                (posledny + 1 - prvy) as f32 / n * (dno - hore),
                dno - hore,
            );
        }
    }
}

fn ikona(st: &StupnicaTv) -> f32 {
    (st.text.velkost * 1.4).round()
}

/// Šípka riadku vydania v štvorci `s` na `(x, y)`: zbalené ›, rozbalené ⌄.
fn sipka(k: &mut Kreslic, (x, y): (f32, f32), s: f32, rozbalene: bool, f: orchidea_pismo::Farba) {
    let (cx, cy, d) = (x + s / 2.0, y + s / 2.0, s * 0.22);
    let hrubka = (s * 0.11).max(2.0);
    let body = if rozbalene {
        [(cx - d, cy - d * 0.55), (cx, cy + d * 0.55), (cx + d, cy - d * 0.55)]
    } else {
        [(cx - d * 0.55, cy - d), (cx + d * 0.55, cy), (cx - d * 0.55, cy + d)]
    };
    k.ciara(body[0], body[1], hrubka, f);
    k.ciara(body[1], body[2], hrubka, f);
}

/// **Oznam na Domove po aktualizácii** (raz): nepriehľadný panel dolu v strede nad Domovom.
pub fn oblast_oznamu(st: &StupnicaTv, sirka: f32) -> Obdlznik {
    let r = |b: f32| st.rozmer(b);
    let h = r(40.0)
        + (HORE - DOLE) * st.popis.velkost
        + r(8.0)
        + 2.0 * prvky_tv::rozstup_riadkov(st.text)
        + napoveda::vyska_pasu(st)
        + r(24.0);
    let w = r(1000.0).min(sirka - 2.0 * st.okraj_x());
    Obdlznik { x: (sirka - w) / 2.0, y: H - st.akcia_y() - h, w, h }
}

/// Oznam „Systém bol aktualizovaný – čo je nové?“ a najnovšie vydanie; OK otvoriť, Späť zavrieť.
pub fn kresli_oznam(k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, sirka: f32, vydanie: Option<&Vydanie>) {
    let (t, j) = (v.tema, v.jazyk);
    let r = |b: f32| st.rozmer(b);
    let o = oblast_oznamu(st, sirka);
    k.tien(o.x, o.y, o.w, o.h, R_VELKE, 32.0, t.tien.max(6));
    k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, t.plocha_vyssia);
    let p0 = r(40.0);
    let (x0, w) = (o.x + p0, o.w - 2.0 * p0);
    let z = o.y + p0 + HORE * st.popis.velkost;
    k.text(
        &prvky_tv::skrat_na(k, texty::text(j, "novinky.oznam"), w, st.popis),
        x0,
        z,
        st.popis,
        t.akcent_v_texte,
    );
    let z = z - DOLE * st.popis.velkost + r(8.0) + HORE * st.text.velkost;
    k.text(&prvky_tv::skrat_na(k, texty::text(j, "novinky.otazka"), w, st.text), x0, z, st.text, t.text);
    if let Some(vyd) = vydanie {
        let z = z + prvky_tv::rozstup_riadkov(st.text);
        k.text(&prvky_tv::skrat_na(k, &vyd.nadpis(j), w, st.text), x0, z, st.text, t.text_druhy);
    }
    let polozky: Vec<orchidea_vzhlad::napoveda::Polozka> =
        [(Tlacidlo::Ok, "napoveda.otvorit"), (Tlacidlo::Spat, "napoveda.zavriet")]
            .iter()
            .map(|(tl, kl)| orchidea_vzhlad::napoveda::Polozka::nova(*tl, texty::text(j, kl)))
            .collect();
    let zp = orchidea_vzhlad::napoveda::zakladna_v_pase(st, o.y + o.h - r(24.0));
    orchidea_vzhlad::napoveda::kresli(
        k,
        t,
        st,
        x0,
        x0 + w,
        zp,
        &polozky,
        orchidea_vzhlad::napoveda::Zarovnanie::Vpravo,
    );
}

/// Texty okna a oznamu noviniek (cs/sk/en).
pub const KATALOG: &[(&str, &str, &str, &str)] = &[
    ("novinky.nadpis", "Co je nového", "Čo je nové", "What's new"),
    ("novinky.vydanie", "Aktualizace {datum}", "Aktualizácia {datum}", "Update {datum}"),
    ("novinky.oznam", "Systém byl aktualizován", "Systém bol aktualizovaný", "The system was updated"),
    ("novinky.otazka", "Co je nového? Podívejte se.", "Čo je nové? Pozrite sa.", "What's new? Take a look."),
];

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn novinky_subor_sa_da_precitat() {
        let v = z_textu(NOVINKY_TXT).unwrap_or_else(|e| panic!("tv/NOVINKY.TXT: {e}"));
        assert!(!v.is_empty() && v.len() <= NAJVIAC_VYDANI, "1 až {NAJVIAC_VYDANI} vydaní: {}", v.len());
        for vyd in &v {
            assert!((1..=8).contains(&vyd.novinky.len()), "{}: {} bodov", vyd.id, vyd.novinky.len());
        }
        assert_eq!(vydania().len(), v.len());
    }

    #[test]
    fn novinky_format_a_chyby() {
        let t = concat!(
            "# poznámka\n[2026-12-26 07:57 a18a766]\nikona: film\nsk: Jeden\ncs: Jedna\nen: One\n\n",
            "sk: Len sk\n\n[2026-12-20 18:05]\nen: Only en\n"
        );
        let v = z_textu(t).expect("vzor");
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].id.as_str(), v[0].verzia.as_deref()), ("2026-12-26 07:57", Some("a18a766")));
        assert_eq!(v[0].novinky[0].ikona, Ikona::Film);
        assert_eq!(v[0].novinky[1].ikona, Ikona::Info, "bez ikony = info");
        assert_eq!((v[0].novinky[1].cs.as_str(), v[0].novinky[1].en.as_str()), ("Len sk", "Len sk"));
        assert_eq!(v[1].novinky[0].sk, "Only en");
        assert_eq!(v[0].datum(Jazyk::Sk), "26. 12. 2026 7:57 (a18a766)");
        assert_eq!(v[1].nadpis(Jazyk::En), "Update 20/12/2026 18:05");
        for (zle, co) in [
            ("sk: bez hlavičky\n", "pred prvou"),
            ("[2026-12-26]\nsk: x\n", "hlavička"),
            ("[2026-12-26 25:00]\nsk: x\n", "hlavička"),
            ("[2026-12-26 07:57 a b]\nsk: x\n", "hlavička"),
            ("[2026-12-26 07:57]\nde: x\n", "kľúč"),
            ("[2026-12-26 07:57]\nikona: slon\nsk: x\n", "ikona"),
            ("[2026-12-26 07:57]\nsk: x\nsk: y\n", "druhý"),
            ("[2026-12-26 07:57]\n", "bez noviniek"),
            ("[2026-12-20 07:57]\nsk: x\n\n[2026-12-26 07:57]\nsk: y\n", "od najnovšieho"),
            ("[2026-12-26 07:57]\nbez dvojbodky\n", "čakám"),
        ] {
            let e = z_textu(zle).expect_err(zle);
            assert!(e.contains(co), "{zle:?}: {e}");
        }
    }

    #[test]
    fn novinky_id_a_nevidene() {
        assert!(platne_id("2026-12-25") && platne_id("2026-12-26 07:57"));
        for zle in ["2026-12-26 7:57", "2026-12-26T07:57", "2026-12-26 24:00", "2026-1-26", ""] {
            assert!(!platne_id(zle), "{zle}");
        }
        assert_eq!(nevidene(None).len(), 1, "prvý štart – len najnovšie");
        assert!(nevidene(najnovsie()).is_empty());
        assert_eq!(nevidene(Some("2000-01-01")).len(), vydania().len());
        // staré id len s dátumom (25. 12.) je staršie ako vydanie v ten istý deň s časom
        assert!("2026-12-25" < "2026-12-25 07:00");
    }

    #[test]
    fn novinky_klavesy_a_rozbalenie() {
        let v: Vec<&'static Vydanie> = Box::leak(Box::new(
            z_textu("[2026-12-26 08:00]\nsk: a\n\n[2026-12-25 08:00]\nsk: b\n\n[2026-12-24 08:00]\nsk: c\n")
                .expect("vzor"),
        ))
        .iter()
        .collect();
        let mut o = OknoNoviniek::nove(v, 0);
        assert!(o.rozbalene(0) && !o.rozbalene(1), "aspoň najnovšie rozbalené");
        assert_eq!(o.kluc(Kluc::Hore), AkciaNoviniek::Nic);
        assert_eq!(o.kluc(Kluc::Dole), AkciaNoviniek::Prekresli);
        assert_eq!(o.zamerane(), 1);
        assert_eq!(o.riadok_napovedy()[1], (Tlacidlo::Ok, "napoveda.otvorit"));
        assert_eq!(o.kluc(Kluc::Ok), AkciaNoviniek::Prekresli);
        assert!(o.rozbalene(1));
        assert_eq!(o.riadok_napovedy()[1], (Tlacidlo::Ok, "napoveda.zbalit"));
        assert_eq!(o.kluc(Kluc::StranaDole), AkciaNoviniek::Prekresli);
        assert_eq!(o.zamerane(), 2);
        assert_eq!(o.kluc(Kluc::Dole), AkciaNoviniek::Nic);
        assert_eq!(o.kluc(Kluc::StranaHore), AkciaNoviniek::Prekresli);
        assert_eq!(o.kluc(Kluc::Ok), AkciaNoviniek::Prekresli);
        assert!(!o.rozbalene(0), "OK zbalí");
        assert_eq!(o.kluc(Kluc::Spat), AkciaNoviniek::Zavriet);
        assert_eq!(o.kluc(Kluc::Domov), AkciaNoviniek::Zavriet);
    }

    #[test]
    fn novinky_kazdy_znak_v_pisme() {
        let p = orchidea_pismo::Pismo::stonka();
        for v in vydania() {
            for n in &v.novinky {
                for j in Jazyk::VSETKY {
                    for c in n.text(j).chars().filter(|c| !c.is_whitespace()) {
                        assert!(p.ma(c), "{}: „{c}“ nie je v písme", v.id);
                    }
                }
            }
        }
    }
}
