//! **Filter** – spoločná reč medzi požiadavkou a programom. Nezávisí od jazyka ani od zariadenia: naplní ho veta
//! diváka, tlačidlá na diaľkovom ovládači alebo iný program. [`sito`] pripraví filter raz (časy a dni sa
//! nepočítajú pre každú reláciu znova) a vráti skúšku pre relácie; [`vyhovuje`] je to isté pre jednu reláciu.
//!
//! Minúty dňa (`zacat_od`, `zacat_do`, `okna`, `skoncit_do`, `bezi_v`) znamenajú **čas na hodinách**, aj keď sa
//! mení letný čas; čas po polnoci je nad 1440. Videné môže byť celý titul ([`kluc_titulu`]) alebo jedna časť
//! seriálu ([`kluc_casti`]). Overujú vzory Večernice `poziadavky.json` (filter a vyhovujúce relácie) a
//! `velky-vysledky.json` (89 požiadaviek nad 539 reláciami cez víkend so zmenou letného času).

use std::collections::HashSet;

use crate::cas::Pasmo;
use crate::krajiny::{KONIEC_CS, je_produkcia};
use crate::model::{Druh, Relacia};
use crate::reklamy::{Odhad, odhad_reklam};
use crate::temy::{Forma, forma};
use crate::text::{hladkaj, je_pismeno_cislo, useky_na_medzery};

/// Príznak relácie alebo diváka.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Priznak {
    Premiera,
    Nazivo,
    Titulky,
    Audiokomentar,
    /// divák titul (alebo túto časť) ešte nevidel
    Nevidene,
    /// titul je v zozname „chcem vidieť“
    Chcem,
    /// obľúbená stanica
    Oblubene,
    /// film bez reklám podľa [`odhad_reklam`]
    BezReklam,
}

impl Priznak {
    pub const VSETKY: [Priznak; 8] = [
        Priznak::Premiera,
        Priznak::Nazivo,
        Priznak::Titulky,
        Priznak::Audiokomentar,
        Priznak::Nevidene,
        Priznak::Chcem,
        Priznak::Oblubene,
        Priznak::BezReklam,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Priznak::Premiera => "premiera",
            Priznak::Nazivo => "nazivo",
            Priznak::Titulky => "titulky",
            Priznak::Audiokomentar => "audiokomentar",
            Priznak::Nevidene => "nevidene",
            Priznak::Chcem => "chcem",
            Priznak::Oblubene => "oblubene",
            Priznak::BezReklam => "bezreklam",
        }
    }

    pub fn z_id(id: &str) -> Option<Priznak> {
        Priznak::VSETKY.into_iter().find(|p| p.id() == id)
    }
}

/// Požiadavka bez jazyka. Prázdne zoznamy a `None` neobmedzujú.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    pub druhy: Vec<Druh>,
    pub bez_druhov: Vec<Druh>,
    pub zanre: Vec<String>,
    pub bez_zanrov: Vec<String>,
    /// musí sedieť každá skupina, zo skupiny stačí jedno slovo (začiatok slova po [`hladkaj`])
    pub text: Vec<Vec<String>>,
    pub bez_textu: Vec<String>,
    pub stanice: Vec<String>,
    pub bez_stanic: Vec<String>,
    pub priznaky: Vec<Priznak>,
    pub bez_priznakov: Vec<Priznak>,
    /// krajiny výroby; stačí jedna. CS zahŕňa slovenské a české diela do roku 1992
    pub krajiny: Vec<String>,
    /// iba filmy alebo iba seriály
    pub forma: Option<Forma>,
    /// minúty od polnoci dňa, kedy má relácia začať (od – do)
    pub zacat_od: Option<i64>,
    pub zacat_do: Option<i64>,
    /// ďalšie časti dňa popri `zacat_od` – `zacat_do` („ráno alebo večer“); stačí jedna
    pub okna: Vec<(i64, i64)>,
    pub skoncit_do: Option<i64>,
    /// relácia, ktorá beží v tomto čase dňa (minúty od polnoci)
    pub bezi_v: Option<i64>,
    /// relácia, ktorá beží o toľko minút od teraz
    pub bezi_o: Option<i64>,
    /// dni ako posun od dneška (0 dnes, 1 zajtra, −1 včera); stačí jeden
    pub dni: Vec<i64>,
    /// dni v týždni (0 = nedeľa); platí najbližší
    pub dni_tyzdna: Vec<u32>,
    pub hodnotenie_od: Option<f64>,
    pub dlzka_do: Option<f64>,
    pub dlzka_od: Option<f64>,
    pub rok_od: Option<i32>,
    pub rok_do: Option<i32>,
}

impl Filter {
    /// Filter nič neobmedzuje.
    pub fn je_prazdny(&self) -> bool {
        *self == Filter::default()
    }
}

/// Kontext skúšky: čas, zvolený deň a zoznamy diváka.
#[derive(Debug, Clone, Default)]
pub struct Kontext {
    /// teraz (sekundy od 1970, UTC)
    pub teraz: i64,
    /// polnoc zvoleného dňa
    pub polnoc: i64,
    /// videné tituly a časti ([`kluc_titulu`], [`kluc_casti`])
    pub videne: HashSet<String>,
    /// tituly „chcem vidieť“
    pub chcem: HashSet<String>,
    pub oblubene_stanice: HashSet<String>,
    pub pasmo: Pasmo,
}

/// Zoznamy diváka – videné a „chcem vidieť“ ako kľúče [`kluc_titulu`] / [`kluc_casti`]. Naplní ich služba
/// sledovania (balík `lyra-pozrete`) alebo miestne uloženie; TV program vlastného klienta nemá.
pub trait ZoznamyDivaka {
    /// kľúče videných titulov a častí
    fn videne(&self) -> Vec<String>;
    /// kľúče titulov, ktoré chce divák vidieť
    fn chcem(&self) -> Vec<String>;
}

/// Zoznamy diváka uložené v zariadení (bez služby sledovania).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MiestneZoznamy {
    pub videne: Vec<String>,
    pub chcem: Vec<String>,
}

impl ZoznamyDivaka for MiestneZoznamy {
    fn videne(&self) -> Vec<String> {
        self.videne.clone()
    }

    fn chcem(&self) -> Vec<String> {
        self.chcem.clone()
    }
}

impl Kontext {
    /// Kontext na deň `polnoc` so zoznamami diváka.
    pub fn so_zoznamami(
        teraz: i64,
        polnoc: i64,
        z: &dyn ZoznamyDivaka,
        oblubene: &[String],
        pasmo: Pasmo,
    ) -> Kontext {
        Kontext {
            teraz,
            polnoc,
            videne: z.videne().into_iter().collect(),
            chcem: z.chcem().into_iter().collect(),
            oblubene_stanice: oblubene.iter().cloned().collect(),
            pasmo,
        }
    }
}

/// Rovnaký titul na rôznych staniciach má rovnaký kľúč: TMDB, IMDb, inak pôvodný (alebo český/slovenský) názov
/// bez diakritiky a rok – `oceľové nebo|1999`.
pub fn kluc_titulu(r: &Relacia) -> String {
    if let Some(k) = r.tmdb.as_ref().or(r.imdb.as_ref()) {
        return k.clone();
    }
    kluc_nazvu_a_roka(r.povodny.as_deref().unwrap_or(&r.nazov), r.rok)
}

/// Názov bez diakritiky a rok – `oceľové nebo|1999` (bez roka `oceľové nebo|`).
pub fn kluc_nazvu_a_roka(nazov: &str, rok: Option<i32>) -> String {
    let n = useky_na_medzery(&hladkaj(nazov), je_pismeno_cislo);
    format!("{}|{}", n.trim(), rok.map(|x| x.to_string()).unwrap_or_default())
}

/// Kľúč jednej časti seriálu (`kľúč#séria x časť`); vidieť jednu časť neznamená vidieť celý seriál.
pub fn kluc_casti(r: &Relacia) -> Option<String> {
    let c = r.cast.filter(|_| r.druh == Druh::Serial)?;
    Some(format!("{}#{}x{c}", kluc_titulu(r), r.seria.map(|x| x.to_string()).unwrap_or_default()))
}

/// Je v množine titul relácie alebo jej časť?
pub fn je_v_mnozine(r: &Relacia, m: &HashSet<String>) -> bool {
    m.contains(&kluc_titulu(r)) || kluc_casti(r).is_some_and(|c| m.contains(&c))
}

/// Dni, ktoré požiadavka menuje, ako posun od dneška (zoradené); `None`, ak deň nemenuje.
pub fn dni_poziadavky(f: &Filter, teraz: i64, pasmo: Pasmo) -> Option<Vec<i64>> {
    let dnes = i64::from(pasmo.den_v_tyzdni(teraz));
    let mut v: Vec<i64> = f.dni.clone();
    v.extend(f.dni_tyzdna.iter().map(|&d| (i64::from(d) - dnes + 7).rem_euclid(7)));
    v.sort_unstable();
    v.dedup();
    (!v.is_empty()).then_some(v)
}

/// Text relácie na hľadanie: ` slová názvu, pôvodného názvu, podnázvu, opisu a ľudí ` (s medzerou na krajoch).
pub fn hladany_text(r: &Relacia) -> String {
    let mut casti: Vec<&str> = vec![&r.nazov];
    for t in [&r.povodny, &r.podnazov, &r.opis].into_iter().flatten() {
        casti.push(t);
    }
    for l in r.ludia.iter().flatten() {
        casti.push(l);
    }
    let t: Vec<&str> = casti.into_iter().filter(|x| !x.is_empty()).collect();
    format!(" {} ", useky_na_medzery(&hladkaj(&t.join(" ")), je_pismeno_cislo))
}

fn v_priznaku(r: &Relacia, p: Priznak, k: &Kontext) -> bool {
    match p {
        Priznak::Nevidene => !je_v_mnozine(r, &k.videne),
        Priznak::Chcem => k.chcem.contains(&kluc_titulu(r)),
        Priznak::Oblubene => k.oblubene_stanice.contains(&r.stanica),
        Priznak::BezReklam => odhad_reklam(r) == Some(Odhad::BezReklam),
        Priznak::Premiera => r.premiera,
        Priznak::Nazivo => r.nazivo,
        Priznak::Titulky => r.titulky,
        Priznak::Audiokomentar => r.audiokomentar,
    }
}

/// Úsek, v ktorom má relácia začať (a prípadne skončiť alebo práve bežať) – skutočný čas.
#[derive(Debug, Clone, Copy)]
struct Usek {
    od: i64,
    do_: i64,
    koniec: i64,
    bezi: Option<i64>,
}

fn useky(f: &Filter, k: &Kontext) -> Option<Vec<Usek>> {
    let p = k.pasmo;
    let dni = dni_poziadavky(f, k.teraz, p);
    let mut okna: Vec<(i64, i64)> = Vec::new();
    if f.zacat_od.is_some() || f.zacat_do.is_some() {
        okna.push((f.zacat_od.unwrap_or(300), f.zacat_do.unwrap_or(1740)));
    }
    okna.extend(f.okna.iter().copied());
    if dni.is_none() && okna.is_empty() && f.skoncit_do.is_none() && f.bezi_v.is_none() {
        return None;
    }
    let iba_bezi = f.bezi_v.is_some() && okna.is_empty();
    if okna.is_empty() {
        okna.push((300, 1740));
    }
    let dnes = p.polnoc(k.teraz);
    let mut v = Vec::new();
    for (od, do_) in okna {
        let polnoci: Vec<i64> = match &dni {
            Some(d) => d.iter().map(|&d| p.posun_dni(dnes, d)).collect(),
            None => {
                // „ráno“ zadané večer znamená najbližšie ráno
                let koniec = f.skoncit_do.unwrap_or(if iba_bezi { f.bezi_v.unwrap_or(do_) } else { do_ });
                let zajtra = p.posun_dni(k.polnoc, 1);
                vec![if zajtra > k.teraz && p.cas_dna(k.polnoc, koniec) <= k.teraz {
                    zajtra
                } else {
                    k.polnoc
                }]
            }
        };
        for polnoc in polnoci {
            v.push(Usek {
                od: if iba_bezi { i64::MIN } else { p.cas_dna(polnoc, od) },
                do_: if iba_bezi { i64::MAX } else { p.cas_dna(polnoc, do_) },
                koniec: match f.skoncit_do {
                    Some(s) if !iba_bezi => p.cas_dna(polnoc, s + 5),
                    _ => i64::MAX,
                },
                bezi: f.bezi_v.map(|b| p.cas_dna(polnoc, b)),
            });
        }
    }
    Some(v)
}

/// Pripravené sito – skúška relácií jedným filtrom v jednom kontexte.
#[derive(Debug, Clone)]
pub struct Sito<'a> {
    f: &'a Filter,
    k: &'a Kontext,
    casy: Option<Vec<Usek>>,
    vtedy: Option<i64>,
    text: Vec<Vec<String>>,
    bez_textu: Vec<String>,
}

/// Pripraví filter raz a vráti skúšku pre jednotlivé relácie.
pub fn sito<'a>(f: &'a Filter, k: &'a Kontext) -> Sito<'a> {
    Sito {
        f,
        k,
        casy: useky(f, k),
        vtedy: f.bezi_o.map(|m| k.teraz + m * 60),
        text: f.text.iter().map(|s| s.iter().map(|w| format!(" {w}")).collect()).collect(),
        bez_textu: f.bez_textu.iter().map(|w| format!(" {w}")).collect(),
    }
}

impl Sito<'_> {
    /// Vyhovuje relácia filtru?
    pub fn vyhovuje(&self, r: &Relacia) -> bool {
        let f = self.f;
        if let Some(t) = self.vtedy
            && !(r.od <= t && t < r.do_)
        {
            return false;
        }
        if let Some(c) = &self.casy
            && !c.iter().any(|u| {
                r.od >= u.od
                    && r.od < u.do_
                    && r.do_ <= u.koniec
                    && u.bezi.is_none_or(|b| r.od <= b && b < r.do_)
            })
        {
            return false;
        }
        if (!f.druhy.is_empty() && !f.druhy.contains(&r.druh)) || f.bez_druhov.contains(&r.druh) {
            return false;
        }
        if (!f.stanice.is_empty() && !f.stanice.contains(&r.stanica)) || f.bez_stanic.contains(&r.stanica) {
            return false;
        }
        if (!f.zanre.is_empty() && !f.zanre.iter().any(|z| r.ma_zaner(z)))
            || f.bez_zanrov.iter().any(|z| r.ma_zaner(z))
        {
            return false;
        }
        if f.hodnotenie_od.is_some_and(|h| r.hodnotenie.unwrap_or(-1.0) < h)
            || f.rok_od.is_some_and(|x| r.rok.unwrap_or(0) < x)
            || f.rok_do.is_some_and(|x| r.rok.unwrap_or(9999) > x)
        {
            return false;
        }
        let minut = r.minuty();
        if f.dlzka_do.is_some_and(|d| minut > d) || f.dlzka_od.is_some_and(|d| minut < d) {
            return false;
        }
        if f.forma.is_some_and(|x| forma(r) != x) {
            return false;
        }
        if !f.krajiny.is_empty() && !f.krajiny.iter().any(|x| je_produkcia(r, x, KONIEC_CS)) {
            return false;
        }
        if !f.priznaky.iter().all(|&p| v_priznaku(r, p, self.k))
            || f.bez_priznakov.iter().any(|&p| v_priznaku(r, p, self.k))
        {
            return false;
        }
        if !self.text.is_empty() || !self.bez_textu.is_empty() {
            let kopa = hladany_text(r);
            if !self.text.iter().all(|s| s.iter().any(|w| kopa.contains(w.as_str())))
                || self.bez_textu.iter().any(|w| kopa.contains(w.as_str()))
            {
                return false;
            }
        }
        true
    }
}

/// Vyhovuje jedna relácia filtru?
pub fn vyhovuje(r: &Relacia, f: &Filter, k: &Kontext) -> bool {
    sito(f, k).vyhovuje(r)
}
