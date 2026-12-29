//! **Konzolové rozhranie** v slovenčine – pre človeka, ktorý nie je programátor: všetko sa ovláda číslom
//! a Enterom. Logika je oddelená od konzoly ([`Konzola`]) aj od siete sťahovania ([`Vykonavac`]), takže skúšky
//! idú nad vymysleným vstupom a výstupom (výber relácie → správny plán, heslo nikde vo výpise).
//!
//! ```text
//! Hlavná ponuka: 1 Filmy · 2 Seriály · 3 Archív TV · 4 Hľadať · 5 Rozpracované sťahovania · 6 Nastavenia · 0 Koniec
//!   Filmy:     kategórie → zoznam (po 20, filter písmenami) → podrobnosti → Stiahnuť
//!   Seriály:   kategórie → seriál → séria → diel (alebo V = celá séria postupne, nikdy súbežne)
//!   Archív TV: stanice s archívom → deň → relácie dňa z programu EPG → Stiahnuť (predstih, presah, orezanie)
//! ```

use crate::cas;
use crate::dennik;
use crate::katalog::{Diely, Katalog, Serial, StanicaArchivu, StavUctu};
use crate::nastavenia::{Nastavenia, jazyky_z_textu};
use crate::rozpracovane::{self, Rozpracovane, Zdroj};
use crate::siet::SietOrchidea;
use crate::system;
use crate::ucet::Ucet;
use lyra_iptv::xtream::DruhObsahu;
use lyra_iptv::{Chyba, DielXtream, FilmXtream, Relacia, bez_diakritiky};
use lyra_stiahnutie::{
    ChybaPlanu, ChybaStiahnutia, DruhChyby, Hotove, PlanStiahnutia, StavStopy, Udalost, VolbyArchivu,
    VolbyPrebalenia, VolbyStahovania, plan_archivu, plan_dielu, plan_filmu,
};
use orchidea_media::DruhStopy;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Položiek na jednej strane zoznamu.
pub const NA_STRANU: usize = 20;
/// Najviac výsledkov hľadania.
const NAJVIAC_NAJDENYCH: usize = 500;

// ------------------------------------------------------------------------------- konzola a sťahovanie

/// Vstup a výstup rozhrania.
pub trait Konzola {
    /// Riadok od človeka; `None` = koniec vstupu (program skončí).
    fn citaj(&mut self) -> Option<String>;
    /// Riadok bez ozveny (heslo).
    fn citaj_tajne(&mut self) -> Option<String>;
    /// Celý riadok textu.
    fn pis(&mut self, t: &str);
    /// Riadok pokroku, ktorý sa prepisuje na mieste (bez nového riadka).
    fn pokrok(&mut self, t: &str);
}

/// Skutočná konzola (Windows: heslo bez ozveny).
#[derive(Debug, Default)]
pub struct KonzolaSystemu;

impl Konzola for KonzolaSystemu {
    fn citaj(&mut self) -> Option<String> {
        print!("> ");
        let _ = std::io::stdout().flush();
        system::citaj_riadok()
    }

    fn citaj_tajne(&mut self) -> Option<String> {
        print!("> ");
        system::citaj_tajne()
    }

    fn pis(&mut self, t: &str) {
        println!("{t}");
    }

    fn pokrok(&mut self, t: &str) {
        print!("\r{t:<78}");
        let _ = std::io::stdout().flush();
    }
}

/// Vykonávač sťahovania (skutočný ide cez sieť, skúšky si plán len zapíšu).
pub trait Vykonavac {
    fn stiahni(
        &mut self,
        plan: &PlanStiahnutia,
        priecinok: &Path,
        volby: &VolbyStahovania,
        udalost: &mut dyn FnMut(&Udalost),
    ) -> Result<Hotove, ChybaStiahnutia>;
}

/// Sťahovanie cez sieť aplikácie; Ctrl+C počas sťahovania len zastaví sťahovanie (stav ostane).
#[derive(Debug, Default)]
pub struct VykonavacSiete {
    pub siet: SietOrchidea,
}

impl Vykonavac for VykonavacSiete {
    fn stiahni(
        &mut self,
        plan: &PlanStiahnutia,
        priecinok: &Path,
        volby: &VolbyStahovania,
        udalost: &mut dyn FnMut(&Udalost),
    ) -> Result<Hotove, ChybaStiahnutia> {
        system::ZRUSIT.store(false, Ordering::SeqCst);
        system::zachytavaj_ctrl_c(true);
        let pauza = AtomicBool::new(false);
        let r = lyra_stiahnutie::stiahni(
            &mut self.siet,
            plan,
            priecinok,
            volby,
            &system::ZRUSIT,
            &pauza,
            udalost,
        );
        system::zachytavaj_ctrl_c(false);
        r
    }
}

// ---------------------------------------------------------------------------------------- texty

/// Text chyby katalógu pre človeka (bez adries – `Chyba` ich nenesie).
pub fn text_chyby(e: &Chyba) -> String {
    match e {
        Chyba::Prihlasenie(_) => "Server odmietol prihlásenie. Skontroluj adresu servera, meno a heslo, \
             prípadne či predplatné ešte platí."
            .into(),
        Chyba::Siet(_) | Chyba::Adresa(_) => {
            format!("Spojenie so serverom zlyhalo ({e}). Skontroluj internet a skús to znova.")
        }
        Chyba::Stav(s) => format!("Server odpovedal chybou {s}. Skús to o chvíľu znova."),
        _ => format!("Odpoveď servera sa nedá prečítať ({e})."),
    }
}

/// „Účet je aktívny do …“ – jediný údaj o účte, ktorý sa vypíše.
pub fn text_aktivny(st: &StavUctu, pasmo_min: i32) -> String {
    match st.aktivny_do {
        Some(t) => format!("Účet je aktívny do {}.", cas::datum(t, pasmo_min)),
        None => "Účet je aktívny.".into(),
    }
}

/// Riadok pokroku: percentá, MB, rýchlosť, odhad času.
pub fn riadok_pokroku(u: &Udalost) -> Option<String> {
    let Udalost::Pokrok { bajtov, celkom, segment, segmentov, rychlost_bps } = *u else { return None };
    let mut t = match (celkom, segmentov) {
        (Some(c), _) if c > 0 => {
            format!("{:>3} %  {} z {}", bajtov.min(c) * 100 / c, cas::mb(bajtov), cas::mb(c))
        }
        (_, Some(n)) if n > 0 => {
            format!("{:>3} %  časť {} z {n} · {}", segment.min(n) * 100 / n, segment, cas::mb(bajtov))
        }
        _ => cas::mb(bajtov),
    };
    if rychlost_bps > 0 {
        t.push_str(&format!(" · {}", cas::rychlost(rychlost_bps)));
        if let Some(c) = celkom.filter(|&c| c > bajtov) {
            t.push_str(&format!(" · zostáva {}", cas::dlzka((c - bajtov) * 8 / rychlost_bps)));
        }
    }
    Some(t)
}

fn druh_stopy(d: DruhStopy) -> &'static str {
    match d {
        DruhStopy::Video => "video",
        DruhStopy::Zvuk => "zvuk",
        DruhStopy::Titulky => "titulky",
        DruhStopy::Ine => "iná",
    }
}

/// Riadky o hotovom súbore: kde je, dĺžka, stopy zvuku a titulkov, preskočené stopy.
pub fn texty_hotoveho(h: &Hotove) -> Vec<String> {
    let mut v = vec!["Hotovo! Súbor je uložený:".to_string(), format!("  {}", h.subor.display())];
    if h.trvanie_ms > 0 {
        v.push(format!("Dĺžka záznamu: {}", cas::dlzka((h.trvanie_ms / 1000) as u64)));
    }
    if h.stopy.is_empty() {
        v.push("Súbor je uložený tak, ako ho poslal server (stopy sa nezisťovali).".into());
        return v;
    }
    let jazyky = |d: DruhStopy| -> Vec<String> {
        h.stopy
            .iter()
            .filter(|s| s.druh == d && matches!(s.stav, StavStopy::Zapisana { .. }))
            .map(|s| s.jazyk.clone().unwrap_or_else(|| "jazyk neuvedený".into()))
            .collect()
    };
    let (zvuk, titulky) = (jazyky(DruhStopy::Zvuk), jazyky(DruhStopy::Titulky));
    v.push(format!("Zvuk: {}", if zvuk.is_empty() { "žiadny".into() } else { zvuk.join(", ") }));
    v.push(format!("Titulky: {}", if titulky.is_empty() { "žiadne".into() } else { titulky.join(", ") }));
    for s in &h.stopy {
        if let StavStopy::Preskocena(dovod) = &s.stav {
            let j = s.jazyk.as_deref().map(|j| format!(", {j}")).unwrap_or_default();
            v.push(format!("Preskočená stopa: {} ({}{j}) – {dovod}", druh_stopy(s.druh), s.kodek));
        }
    }
    v
}

/// Text chyby sťahovania pre človeka.
pub fn text_chyby_stiahnutia(e: &ChybaStiahnutia) -> String {
    match e.druh {
        DruhChyby::Siet => format!("Sieť zlyhala aj po niekoľkých pokusoch ({}).", e.dovod),
        DruhChyby::Server => format!("Server prestal odpovedať správne ({}).", e.dovod),
        DruhChyby::Nedostupne => format!("Server tento titul teraz nedáva ({}).", e.dovod),
        DruhChyby::Obsah => {
            format!("Obsah sa nedá uložiť – server posiela formát, ktorý zatiaľ nevieme ({}).", e.dovod)
        }
        DruhChyby::Disk => format!("Zápis na disk zlyhal – je na disku miesto? ({})", e.dovod),
        DruhChyby::Prebalenie => format!("Prevod na MKV zlyhal ({}).", e.dovod),
        DruhChyby::Existuje => "Súbor s týmto menom už existuje.".into(),
        DruhChyby::Zrusene => "Sťahovanie je prerušené.".into(),
        DruhChyby::CasServera => {
            "Server dáva archív z iného času a program ho nevie opraviť – nič sa nestiahlo.".into()
        }
    }
}

// ------------------------------------------------------------------------------------- prihlásenie

/// Prvé spustenie (alebo zmena účtu): adresa servera, meno, heslo (bez ozveny) → overenie. Heslo sa nikdy
/// nevypíše. `None` = človek skončil (0) alebo koniec vstupu.
pub fn zadaj_ucet(
    k: &mut dyn Konzola,
    over: &mut dyn FnMut(&Ucet) -> Result<StavUctu, Chyba>,
    pasmo_min: i32,
) -> Option<(Ucet, StavUctu)> {
    k.pis("");
    k.pis("Prihlásenie k službe IPTV (Xtream Codes) – údaje máš od svojho poskytovateľa.");
    k.pis("Heslo sa pri písaní nezobrazuje a uloží sa zašifrované len pre teba (Windows).");
    loop {
        k.pis("");
        k.pis("Zadaj adresu servera (napríklad http://server:8080), alebo 0 = koniec:");
        let server = k.citaj()?;
        if server.trim() == "0" {
            return None;
        }
        k.pis("Zadaj meno:");
        let meno = k.citaj()?;
        k.pis("Zadaj heslo:");
        let heslo = k.citaj_tajne()?;
        let u = Ucet::novy(&server, &meno, &heslo);
        crate::ucet::prepis(heslo.into_bytes());
        let u = match u {
            Ok(u) => u,
            Err(e) => {
                k.pis(&format!("Údaje sa nedajú použiť: {e}. Skús to znova."));
                continue;
            }
        };
        k.pis("Overujem účet …");
        match over(&u) {
            Ok(st) => {
                k.pis(&text_aktivny(&st, pasmo_min));
                return Some((u, st));
            }
            Err(e) => k.pis(&text_chyby(&e)),
        }
    }
}

// --------------------------------------------------------------------------------------- aplikácia

/// Ako sa hlavná ponuka skončila.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Koniec {
    Koniec,
    /// človek chce zadať iný účet (6 Nastavenia)
    ZmenaUctu,
}

/// Výsledok jedného sťahovania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vysledok {
    Hotovo,
    Prerusene,
    Chyba,
}

/// Voľba v zozname.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Volba {
    Polozka(usize),
    Prikaz(char),
    Spat,
}

/// Položka výsledku hľadania.
#[derive(Debug, Clone)]
enum Najdene {
    Film(FilmXtream),
    Serial(Serial),
}

/// Aplikácia nad konzolou.
pub struct Aplikacia<'a> {
    pub k: &'a mut dyn Konzola,
    pub vyk: &'a mut dyn Vykonavac,
    pub katalog: Katalog,
    pub nastavenia: Nastavenia,
    /// priečinok aplikácie (nastavenia, denník, rozpracované)
    pub priecinok: PathBuf,
    pub hodiny: fn() -> i64,
    /// posun miestneho času (minúty)
    pub pasmo_min: i32,
    /// posun času servera (minúty) – z overenia účtu
    pub posun_servera_min: i32,
}

impl std::fmt::Debug for Aplikacia<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Aplikacia({:?})", self.katalog)
    }
}

impl Aplikacia<'_> {
    fn pis(&mut self, t: &str) {
        self.k.pis(t);
    }

    /// Ponuka s číslami; vráti zvolené číslo (0 = späť).
    fn ponuka(&mut self, nadpis: &str, moznosti: &[String], nula: &str) -> Option<usize> {
        loop {
            self.pis("");
            self.pis(&format!("══ {nadpis} ══"));
            for (i, m) in moznosti.iter().enumerate() {
                self.pis(&format!("  {}  {m}", i + 1));
            }
            self.pis(&format!("  0  {nula}"));
            self.pis("Napíš číslo a stlač Enter.");
            let v = self.k.citaj()?;
            match v.trim().parse::<usize>() {
                Ok(n) if n <= moznosti.len() => return Some(n),
                _ => self.pis("Také číslo v ponuke nie je."),
            }
        }
    }

    /// Zoznam po stranách s filtrom písmenami; `prikazy` = ďalšie voľby jedným písmenom.
    fn vyber(&mut self, nadpis: &str, polozky: &[String], prikazy: &[(char, &str)]) -> Option<Volba> {
        let mut filter = String::new();
        let mut strana = 0usize;
        let hladane: Vec<String> = polozky.iter().map(|p| bez_diakritiky(p)).collect();
        loop {
            let slova: Vec<String> = bez_diakritiky(&filter).split_whitespace().map(str::to_string).collect();
            let idx: Vec<usize> = (0..polozky.len())
                .filter(|&i| slova.iter().all(|w| hladane[i].contains(w.as_str())))
                .collect();
            let stran = idx.len().div_ceil(NA_STRANU).max(1);
            strana = strana.min(stran - 1);
            self.pis("");
            self.pis(&format!("══ {nadpis} ══"));
            if !filter.is_empty() {
                self.pis(&format!("Hľadám „{filter}“ – nájdené: {}", idx.len()));
            }
            if idx.is_empty() {
                self.pis("  (nič tu nie je)");
            }
            for (n, &i) in idx.iter().enumerate().skip(strana * NA_STRANU).take(NA_STRANU) {
                self.pis(&format!("{:>5}  {}", n + 1, polozky[i]));
            }
            self.pis(&format!("Strana {} z {} · spolu {}", strana + 1, stran, idx.len()));
            self.pis("Číslo + Enter = vybrať · Enter = ďalšia strana · - = predošlá · písmená = hľadať · * = všetko · 0 = späť");
            for (c, t) in prikazy {
                self.pis(&format!("{c} + Enter = {t}"));
            }
            let v = self.k.citaj()?;
            let v = v.trim();
            match v {
                "" => strana = if strana + 1 < stran { strana + 1 } else { 0 },
                "-" => strana = strana.saturating_sub(1),
                "0" => return Some(Volba::Spat),
                "*" => {
                    filter.clear();
                    strana = 0;
                }
                _ if v.bytes().all(|b| b.is_ascii_digit()) => match v.parse::<usize>() {
                    Ok(n) if (1..=idx.len()).contains(&n) => return Some(Volba::Polozka(idx[n - 1])),
                    _ => self.pis("Také číslo v zozname nie je."),
                },
                _ => {
                    let mut z = v.chars();
                    if let (Some(c), None) = (z.next(), z.next())
                        && let Some((p, _)) = prikazy.iter().find(|(p, _)| p.eq_ignore_ascii_case(&c))
                    {
                        return Some(Volba::Prikaz(*p));
                    }
                    filter = v.to_string();
                    strana = 0;
                }
            }
        }
    }

    /// Hlavná ponuka.
    pub fn hlavna_ponuka(&mut self) -> Koniec {
        let moznosti: Vec<String> =
            ["Filmy", "Seriály", "Archív TV", "Hľadať", "Rozpracované sťahovania (pokračovať)", "Nastavenia"]
                .map(String::from)
                .to_vec();
        loop {
            let Some(n) = self.ponuka("ORCHIDEA – sťahovač IPTV", &moznosti, "Koniec") else {
                return Koniec::Koniec;
            };
            let dalej = match n {
                1 => self.filmy(),
                2 => self.serialy(),
                3 => self.archiv(),
                4 => self.hladaj(),
                5 => self.rozpracovane(),
                6 => match self.nastavenia() {
                    Some(true) => return Koniec::ZmenaUctu,
                    Some(false) => Some(()),
                    None => None,
                },
                _ => return Koniec::Koniec,
            };
            if dalej.is_none() {
                return Koniec::Koniec;
            }
        }
    }

    /// Vypíše chybu katalógu; `Some(())` = pokračovať v ponuke.
    fn chyba(&mut self, e: &Chyba) -> Option<()> {
        let t = text_chyby(e);
        self.pis(&t);
        Some(())
    }

    // ------------------------------------------------------------------------------------- filmy

    fn filmy(&mut self) -> Option<()> {
        let kat = match self.katalog.kategorie(DruhObsahu::Filmy) {
            Ok(k) => k,
            Err(e) => return self.chyba(&e),
        };
        let mena: Vec<String> = kat.iter().map(|k| k.meno.clone()).collect();
        loop {
            let Volba::Polozka(i) = self.vyber("Filmy – kategórie", &mena, &[])? else { return Some(()) };
            match self.katalog.filmy(Some(&kat[i].id)) {
                Ok(f) => self.zoznam_filmov(&format!("Filmy – {}", kat[i].meno), &f)?,
                Err(e) => {
                    self.chyba(&e);
                }
            }
        }
    }

    fn zoznam_filmov(&mut self, nadpis: &str, filmy: &[FilmXtream]) -> Option<()> {
        let mena: Vec<String> = filmy.iter().map(meno_filmu).collect();
        loop {
            let Volba::Polozka(i) = self.vyber(nadpis, &mena, &[])? else { return Some(()) };
            self.film(&filmy[i])?;
        }
    }

    fn film(&mut self, f: &FilmXtream) -> Option<()> {
        let d = match self.katalog.film(f) {
            Ok(d) => d,
            Err(e) => return self.chyba(&e),
        };
        self.pis("");
        self.pis(&format!("Film: {}", d.film.meno));
        if let Some(r) = d.film.rok {
            self.pis(&format!("Rok: {r}"));
        } else if let Some(dt) = &d.datum {
            self.pis(&format!("Dátum vydania: {dt}"));
        }
        if let Some(s) = d.trvanie_s {
            self.pis(&format!("Dĺžka: {}", cas::dlzka(u64::from(s))));
        }
        if let Some(z) = &d.zaner {
            self.pis(&format!("Žáner: {z}"));
        }
        if !d.jazyky.is_empty() {
            self.pis(&format!("Jazyky zvuku podľa servera: {}", d.jazyky.join(", ")));
        }
        let plan = plan_filmu(self.katalog.prihlasenie(), &d.film);
        self.pis(&format!("Uloží sa ako: {}", plan.meno_suboru));
        if self.ponuka(&d.film.meno, &["Stiahnuť".into()], "Späť")? == 1 {
            let zdroj = Zdroj::Film {
                id: d.film.id,
                meno: d.film.meno.clone(),
                rok: d.film.rok,
                pripona: d.film.pripona.clone(),
            };
            let z = self.zaznam(zdroj);
            self.stiahni(plan, z, None);
        }
        Some(())
    }

    // ----------------------------------------------------------------------------------- seriály

    fn serialy(&mut self) -> Option<()> {
        let kat = match self.katalog.kategorie(DruhObsahu::Serialy) {
            Ok(k) => k,
            Err(e) => return self.chyba(&e),
        };
        let mena: Vec<String> = kat.iter().map(|k| k.meno.clone()).collect();
        loop {
            let Volba::Polozka(i) = self.vyber("Seriály – kategórie", &mena, &[])? else {
                return Some(());
            };
            let s = match self.katalog.serialy(Some(&kat[i].id)) {
                Ok(s) => s,
                Err(e) => {
                    self.chyba(&e);
                    continue;
                }
            };
            let mena_s: Vec<String> = s.iter().map(meno_serialu).collect();
            while let Volba::Polozka(j) = self.vyber(&format!("Seriály – {}", kat[i].meno), &mena_s, &[])?
            {
                self.serial(&s[j])?;
            }
        }
    }

    fn serial(&mut self, s: &Serial) -> Option<()> {
        let d = match self.katalog.diely(s) {
            Ok(d) => d,
            Err(e) => return self.chyba(&e),
        };
        let serie = d.serie();
        if serie.is_empty() {
            self.pis("Seriál nemá na serveri žiadne diely.");
            return Some(());
        }
        if serie.len() == 1 {
            return self.diely_serie(&d, serie[0]);
        }
        let mena: Vec<String> = serie
            .iter()
            .map(|&n| format!("Séria {n} ({} dielov)", d.diely.iter().filter(|x| x.sezona == n).count()))
            .collect();
        loop {
            let Volba::Polozka(i) = self.vyber(&d.serial, &mena, &[])? else { return Some(()) };
            self.diely_serie(&d, serie[i])?;
        }
    }

    fn diely_serie(&mut self, d: &Diely, sezona: u32) -> Option<()> {
        let diely: Vec<&DielXtream> = d.diely.iter().filter(|x| x.sezona == sezona).collect();
        let mena: Vec<String> = diely.iter().map(|x| meno_dielu(x)).collect();
        let nadpis = format!("{} – séria {sezona}", d.serial);
        loop {
            match self.vyber(&nadpis, &mena, &[('V', "stiahnuť celú sériu (diel po dieli)")])? {
                Volba::Polozka(i) => {
                    let plan = plan_dielu(self.katalog.prihlasenie(), &d.serial, diely[i]);
                    let z = self.zaznam(zdroj_dielu(&d.serial, diely[i]));
                    self.stiahni(plan, z, None);
                }
                Volba::Prikaz(_) => {
                    let otazka = format!("Stiahnuť {} dielov postupne (jeden po druhom)?", diely.len());
                    if self.ponuka(&otazka, &["Áno".into()], "Nie")? != 1 {
                        continue;
                    }
                    let (mut hotovo, mut chyb) = (0, 0);
                    for (n, x) in diely.iter().enumerate() {
                        let plan = plan_dielu(self.katalog.prihlasenie(), &d.serial, x);
                        let poradie = Some((n + 1, diely.len()));
                        let z = self.zaznam(zdroj_dielu(&d.serial, x));
                        match self.stiahni(plan, z, poradie) {
                            Vysledok::Hotovo => hotovo += 1,
                            Vysledok::Chyba => chyb += 1,
                            Vysledok::Prerusene => break,
                        }
                    }
                    self.pis(&format!(
                        "Séria: stiahnutých {hotovo} z {} dielov, neúspešných {chyb}.",
                        diely.len()
                    ));
                }
                Volba::Spat => return Some(()),
            }
        }
    }

    // ----------------------------------------------------------------------------------- archív

    fn archiv(&mut self) -> Option<()> {
        let stanice = match self.katalog.stanice_s_archivom() {
            Ok(s) => s,
            Err(e) => return self.chyba(&e),
        };
        if stanice.is_empty() {
            self.pis("Žiadna stanica tejto služby nemá archív.");
            return Some(());
        }
        let mena: Vec<String> =
            stanice.iter().map(|s| format!("{} (archív {} dní)", s.meno, s.archiv_dni)).collect();
        loop {
            let Volba::Polozka(i) = self.vyber("Archív TV – stanice", &mena, &[])? else {
                return Some(());
            };
            self.dni_archivu(&stanice[i])?;
        }
    }

    fn dni_archivu(&mut self, s: &StanicaArchivu) -> Option<()> {
        let program = match self.katalog.program(s.id) {
            Ok(p) => p,
            Err(e) => return self.chyba(&e),
        };
        loop {
            let teraz = (self.hodiny)();
            let dnes = cas::den_miestne(teraz, self.pasmo_min);
            let najstarsi = cas::den_miestne(teraz - i64::from(s.archiv_dni) * 86_400, self.pasmo_min);
            let dni: Vec<i64> = (najstarsi..=dnes).rev().collect();
            let mena: Vec<String> = dni
                .iter()
                .map(|&d| {
                    let n = relacie_dna(&program, d, self.pasmo_min).len();
                    format!("{} – relácií {n}", cas::meno_dna(d, dnes))
                })
                .collect();
            let Volba::Polozka(i) = self.vyber(&format!("{} – deň", s.meno), &mena, &[])? else {
                return Some(());
            };
            self.relacie(s, &program, dni[i])?;
        }
    }

    fn relacie(&mut self, s: &StanicaArchivu, program: &[Relacia], den: i64) -> Option<()> {
        let rel = relacie_dna(program, den, self.pasmo_min);
        if rel.is_empty() {
            self.pis("Program pre tento deň server nedal.");
            return Some(());
        }
        let nadpis =
            format!("{} – {}", s.meno, cas::meno_dna(den, cas::den_miestne((self.hodiny)(), self.pasmo_min)));
        loop {
            let teraz = (self.hodiny)();
            let mena: Vec<String> = rel.iter().map(|r| self.riadok_relacie(r, s, teraz)).collect();
            let Volba::Polozka(i) = self.vyber(&nadpis, &mena, &[])? else { return Some(()) };
            self.relacia(s, rel[i])?;
        }
    }

    fn riadok_relacie(&self, r: &Relacia, s: &StanicaArchivu, teraz: i64) -> String {
        let p = self.pasmo_min;
        let koniec = r.koniec.map_or("?".to_string(), |k| cas::hodiny(k, p));
        let mut t = format!("{}–{koniec}  {}", cas::hodiny(r.zaciatok, p), r.nazov);
        if r.zaciatok > teraz {
            t.push_str("  (ešte nebolo)");
        } else if r.koniec.is_some_and(|k| k > teraz) {
            t.push_str("  (práve beží)");
        } else if r.zaciatok < teraz - i64::from(s.archiv_dni) * 86_400 {
            t.push_str("  (už nie je v archíve)");
        }
        t
    }

    /// Voľby archívu z nastavení.
    pub fn volby_archivu(&self) -> VolbyArchivu {
        VolbyArchivu {
            predstih_s: i64::from(self.nastavenia.predstih_min) * 60,
            presah_s: i64::from(self.nastavenia.presah_min) * 60,
            posun_servera_min: self.nastavenia.posun_servera_min.unwrap_or(self.posun_servera_min),
            pasmo_mena_min: self.pasmo_min,
        }
    }

    fn relacia(&mut self, s: &StanicaArchivu, r: &Relacia) -> Option<()> {
        let teraz = (self.hodiny)();
        let v = self.volby_archivu();
        let plan = match plan_archivu(self.katalog.prihlasenie(), s.id, s.archiv_dni, r, teraz, &v) {
            Ok(p) => p,
            Err(ChybaPlanu::Bezi { do_konca_s }) => {
                self.pis(&format!(
                    "Relácia ešte beží – stiahnuť sa dá až po jej konci (o {}).",
                    cas::dlzka(do_konca_s.max(0) as u64)
                ));
                return Some(());
            }
            Err(e) => {
                self.pis(&format!("Túto reláciu sa nedá stiahnuť: {e}."));
                return Some(());
            }
        };
        let p = self.pasmo_min;
        let koniec = r.koniec.unwrap_or(r.zaciatok);
        self.pis("");
        self.pis(&format!("Relácia: {}", r.nazov));
        self.pis(&format!(
            "{} {}–{} ({})",
            cas::datum(r.zaciatok, p),
            cas::hodiny(r.zaciatok, p),
            cas::hodiny(koniec, p),
            cas::dlzka((koniec - r.zaciatok) as u64)
        ));
        if let Some(o) = plan.okno {
            self.pis(&format!(
                "Nahrá sa {}–{} (o {} min skôr a {} min dlhšie – program nie je presný) a oreže sa na čas relácie.",
                cas::hodiny(o.zaciatok, p),
                cas::hodiny(o.koniec, p),
                self.nastavenia.predstih_min,
                self.nastavenia.presah_min
            ));
        }
        self.pis(&format!("Uloží sa ako: {}", plan.meno_suboru));
        if self.ponuka(&r.nazov, &["Stiahnuť".into()], "Späť")? == 1 {
            let zdroj = Zdroj::Archiv {
                stream_id: s.id,
                archiv_dni: s.archiv_dni,
                zaciatok: r.zaciatok,
                koniec,
                nazov: r.nazov.clone(),
                teraz,
                predstih_s: v.predstih_s,
                presah_s: v.presah_s,
                posun_servera_min: v.posun_servera_min,
                pasmo_mena_min: v.pasmo_mena_min,
            };
            let z = self.zaznam(zdroj);
            self.stiahni(plan, z, None);
        }
        Some(())
    }

    // ------------------------------------------------------------------------------------ hľadanie

    fn hladaj(&mut self) -> Option<()> {
        self.pis("");
        self.pis("Napíš časť názvu filmu alebo seriálu (Enter = späť):");
        let t = self.k.citaj()?;
        let slova: Vec<String> = bez_diakritiky(&t).split_whitespace().map(str::to_string).collect();
        if slova.is_empty() {
            return Some(());
        }
        self.pis("Hľadám … (prvé hľadanie stiahne zoznam všetkých filmov a seriálov – môže to chvíľu trvať)");
        let sedi = |m: &str| {
            let m = bez_diakritiky(m);
            slova.iter().all(|w| m.contains(w.as_str()))
        };
        let mut najdene: Vec<Najdene> = Vec::new();
        match self.katalog.filmy(None) {
            Ok(f) => najdene.extend(f.into_iter().filter(|f| sedi(&f.meno)).map(Najdene::Film)),
            Err(e) => {
                self.chyba(&e);
            }
        }
        match self.katalog.serialy(None) {
            Ok(s) => najdene.extend(s.into_iter().filter(|s| sedi(&s.meno)).map(Najdene::Serial)),
            Err(e) => {
                self.chyba(&e);
            }
        }
        if najdene.is_empty() {
            self.pis("Nič sa nenašlo.");
            return Some(());
        }
        if najdene.len() > NAJVIAC_NAJDENYCH {
            self.pis(&format!("Nájdených je veľa – ukazujem prvých {NAJVIAC_NAJDENYCH}. Spresni hľadanie."));
            najdene.truncate(NAJVIAC_NAJDENYCH);
        }
        let mena: Vec<String> = najdene
            .iter()
            .map(|n| match n {
                Najdene::Film(f) => format!("film: {}", meno_filmu(f)),
                Najdene::Serial(s) => format!("seriál: {}", meno_serialu(s)),
            })
            .collect();
        loop {
            let Volba::Polozka(i) = self.vyber(&format!("Hľadanie „{}“", t.trim()), &mena, &[])? else {
                return Some(());
            };
            match najdene[i].clone() {
                Najdene::Film(f) => self.film(&f)?,
                Najdene::Serial(s) => self.serial(&s)?,
            }
        }
    }

    // -------------------------------------------------------------------------------- rozpracované

    fn rozpracovane(&mut self) -> Option<()> {
        loop {
            let v = rozpracovane::nacitaj(&self.priecinok);
            if v.is_empty() {
                self.pis("Nemáš žiadne rozpracované sťahovania.");
                return Some(());
            }
            let p = self.katalog.prihlasenie().clone();
            let mena: Vec<String> = v
                .iter()
                .map(|r| {
                    let stav = r
                        .plan(&p)
                        .ok()
                        .is_some_and(|pl| r.priecinok.join(format!("{}.stav", pl.meno_suboru)).exists());
                    format!("{}{}", r.nazov(), if stav { "" } else { "  (začne sa odznova)" })
                })
                .collect();
            let Volba::Polozka(i) = self.vyber("Rozpracované sťahovania", &mena, &[])? else {
                return Some(());
            };
            let r = v[i].clone();
            let moznosti = vec![
                "Pokračovať v sťahovaní".into(),
                "Odobrať zo zoznamu (stiahnutá časť ostane na disku)".into(),
            ];
            match self.ponuka(&r.nazov(), &moznosti, "Späť")? {
                1 => match r.plan(&p) {
                    Ok(plan) => {
                        let _ = self.stiahni(plan, r, None);
                    }
                    Err(e) => self.pis(&format!("Pokračovať sa nedá: {e}.")),
                },
                2 => {
                    let _ = rozpracovane::odober(&self.priecinok, &r.kluc());
                }
                _ => {}
            }
        }
    }

    // ---------------------------------------------------------------------------------- nastavenia

    /// Nastavenia; `Some(true)` = zmeniť účet.
    fn nastavenia(&mut self) -> Option<bool> {
        loop {
            let n = &self.nastavenia;
            let moznosti = vec![
                format!("Priečinok sťahovania: {}", n.priecinok.display()),
                format!("Archív – začať skôr o: {} min", n.predstih_min),
                format!("Archív – nahrávať dlhšie o: {} min", n.presah_min),
                format!("Preferované jazyky zvuku: {}", n.jazyky.join(", ")),
                "Obnoviť zoznamy zo servera teraz".into(),
                "Zmeniť účet (adresa servera, meno, heslo)".into(),
            ];
            match self.ponuka("Nastavenia", &moznosti, "Späť")? {
                0 => return Some(false),
                1 => {
                    self.pis("Napíš celú cestu k priečinku (napríklad D:\\Filmy), Enter = nemeniť:");
                    let t = self.k.citaj()?;
                    if !t.trim().is_empty() {
                        let p = PathBuf::from(t.trim());
                        match std::fs::create_dir_all(&p) {
                            Ok(()) => self.nastavenia.priecinok = p,
                            Err(e) => self.pis(&format!("Priečinok sa nedá vytvoriť ({e}).")),
                        }
                    }
                }
                2 => self.nastavenia.predstih_min = self.cislo("Koľko minút skôr začať (0–120)?", 120)?,
                3 => {
                    self.nastavenia.presah_min = self.cislo("O koľko minút nahrávať dlhšie (0–240)?", 240)?
                }
                4 => {
                    self.pis("Napíš kódy jazykov oddelené čiarkou (napríklad slk,ces,eng):");
                    let t = self.k.citaj()?;
                    let j = jazyky_z_textu(&t);
                    if !j.is_empty() {
                        self.nastavenia.jazyky = j;
                    }
                }
                5 => {
                    self.katalog.obnov_vsetko();
                    self.pis("Zoznamy sa pri najbližšom otvorení stiahnu zo servera znova.");
                }
                _ => return Some(true),
            }
            if let Err(e) = self.nastavenia.uloz(&self.priecinok) {
                self.pis(&format!("Nastavenia sa nepodarilo uložiť ({e})."));
            }
        }
    }

    fn cislo(&mut self, otazka: &str, najviac: u32) -> Option<u32> {
        loop {
            self.pis(otazka);
            let t = self.k.citaj()?;
            match t.trim().parse::<u32>() {
                Ok(n) if n <= najviac => return Some(n),
                _ => self.pis(&format!("Napíš číslo od 0 do {najviac}.")),
            }
        }
    }

    // ---------------------------------------------------------------------------------- sťahovanie

    /// Záznam rozpracovaného sťahovania do priečinka z nastavení.
    fn zaznam(&self, zdroj: Zdroj) -> Rozpracovane {
        Rozpracovane::novy(zdroj, self.nastavenia.priecinok.clone())
    }

    /// Stiahne plán do priečinka záznamu (zapíše ho medzi rozpracované, po úspechu odoberie); `poradie` = (n, z)
    /// pri celej sérii.
    fn stiahni(
        &mut self,
        plan: PlanStiahnutia,
        zaznam: Rozpracovane,
        poradie: Option<(usize, usize)>,
    ) -> Vysledok {
        let priecinok = zaznam.priecinok.clone();
        if let Err(e) = std::fs::create_dir_all(&priecinok) {
            self.pis(&format!(
                "Priečinok {} sa nedá vytvoriť ({e}). Zmeň ho v Nastaveniach.",
                priecinok.display()
            ));
            return Vysledok::Chyba;
        }
        let _ = rozpracovane::pridaj(&self.priecinok, &zaznam);
        self.pis("");
        match poradie {
            Some((n, z)) => self.pis(&format!("Sťahujem ({n}/{z}): {}", plan.nazov)),
            _ => self.pis(&format!("Sťahujem: {}", plan.nazov)),
        }
        self.pis(&format!("Do súboru: {}", priecinok.join(&plan.meno_suboru).display()));
        self.pis("Ctrl+C = prerušiť (pokračovať sa dá cez 5 Rozpracované sťahovania).");
        let volby = VolbyStahovania {
            prebalenie: VolbyPrebalenia {
                preferovane_jazyky: self.nastavenia.jazyky.clone(),
                ..VolbyPrebalenia::default()
            },
            ..VolbyStahovania::default()
        };
        let k = &mut *self.k;
        let mut bol_pokrok = false;
        let vysledok = self.vyk.stiahni(&plan, &priecinok, &volby, &mut |u| {
            if let Some(t) = riadok_pokroku(u) {
                k.pokrok(&t);
                bol_pokrok = true;
            }
        });
        if bol_pokrok {
            self.pis("");
        }
        let teraz = (self.hodiny)();
        let zhrnutie = match &vysledok {
            Ok(h) => &h.zhrnutie,
            Err(e) => &e.zhrnutie,
        };
        let _ = dennik::zapis(&self.priecinok, zhrnutie, teraz, self.pasmo_min);
        match vysledok {
            Ok(h) => {
                let _ = rozpracovane::odober(&self.priecinok, &plan.kluc);
                for t in texty_hotoveho(&h) {
                    self.pis(&t);
                }
                Vysledok::Hotovo
            }
            Err(e) if e.druh == DruhChyby::Zrusene => {
                self.pis("Sťahovanie je prerušené. Stiahnutá časť ostala – pokračovať môžeš cez 5 Rozpracované sťahovania.");
                Vysledok::Prerusene
            }
            Err(e) if e.druh == DruhChyby::Existuje => {
                let _ = rozpracovane::odober(&self.priecinok, &plan.kluc);
                self.pis(&format!(
                    "Súbor {} už existuje – nič sa nesťahovalo. Ak ho chceš stiahnuť znova, najprv ho presuň alebo zmaž.",
                    plan.meno_suboru
                ));
                Vysledok::Chyba
            }
            Err(e) => {
                self.pis(&text_chyby_stiahnutia(&e));
                self.pis("Stiahnutá časť ostala – skús to neskôr cez 5 Rozpracované sťahovania.");
                Vysledok::Chyba
            }
        }
    }
}

// ------------------------------------------------------------------------------------- pomocníci

fn meno_filmu(f: &FilmXtream) -> String {
    match f.rok {
        Some(r) => format!("{} ({r})", f.meno),
        None => f.meno.clone(),
    }
}

fn meno_serialu(s: &Serial) -> String {
    match s.rok.as_deref().and_then(|r| r.get(..4)).filter(|r| r.bytes().all(|b| b.is_ascii_digit())) {
        Some(r) => format!("{} ({r})", s.meno),
        None => s.meno.clone(),
    }
}

fn meno_dielu(d: &DielXtream) -> String {
    let mut t = match d.cislo {
        Some(c) => format!("Diel {c}: {}", d.meno),
        None => d.meno.clone(),
    };
    if let Some(s) = d.trvanie_s {
        t.push_str(&format!(" ({})", cas::dlzka(u64::from(s))));
    }
    t
}

fn zdroj_dielu(serial: &str, d: &DielXtream) -> Zdroj {
    Zdroj::Diel {
        serial: serial.to_string(),
        id: d.id.clone(),
        sezona: d.sezona,
        cislo: d.cislo,
        meno: d.meno.clone(),
        pripona: d.pripona.clone(),
    }
}

/// Relácie, ktoré začínajú v miestnom dni `den`.
pub fn relacie_dna(program: &[Relacia], den: i64, pasmo_min: i32) -> Vec<&Relacia> {
    let od = cas::zaciatok_dna(den, pasmo_min);
    program.iter().filter(|r| r.zaciatok >= od && r.zaciatok < od + 86_400).collect()
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn pokrok_a_texty() {
        let u = Udalost::Pokrok {
            bajtov: 50 << 20,
            celkom: Some(100 << 20),
            segment: 0,
            segmentov: None,
            rychlost_bps: 8 << 20,
        };
        assert_eq!(riadok_pokroku(&u).unwrap(), " 50 %  50,0 MB z 100,0 MB · 1,0 MB/s · zostáva 50 s");
        let u = Udalost::Pokrok {
            bajtov: 1 << 20,
            celkom: None,
            segment: 3,
            segmentov: Some(12),
            rychlost_bps: 0,
        };
        assert_eq!(riadok_pokroku(&u).unwrap(), " 25 %  časť 3 z 12 · 1,0 MB");
        assert!(
            riadok_pokroku(&Udalost::Chyba { druh: DruhChyby::Siet, dovod_bez_adresy: "-".into() }).is_none()
        );
        let st = StavUctu {
            aktivny_do: Some(1_830_211_200),
            obsadeny: false,
            posun_servera_min: None,
            len_hls: false,
        };
        assert_eq!(text_aktivny(&st, 60), "Účet je aktívny do 31. 12. 2027.");
    }
}
