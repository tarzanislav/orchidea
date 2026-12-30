//! H17: nastavenie služby sledovania pozretého v priečinku nastavenia ORCHIDEA – načítanie, uloženie, odobratie
//! a overenie osobného tokenu. Používa ho okno zberača aj program ORCHIDEA pre Windows; serveru a krabičkám ho
//! odovzdáva zberač (`sklenik/zberac/src/sledovanie.rs`).
//!
//! **Token ani adresa služby sa nikde nevypíšu** – chyby sú pevné texty bez obsahu.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use sklenik_korene::sledovanie::{self as ks, Nastavenie};

/// Súbor nastavenia služby v priečinku nastavenia ORCHIDEA (nikdy v priečinku MERANIA).
pub const SUBOR: &str = "sledovanie-pozreteho.txt";

/// Súbor nastavenia tohto zberača: priečinok nastavenia ORCHIDEA + [`SUBOR`].
pub fn subor() -> Option<PathBuf> {
    sklenik_korene::zber::priecinok_nastavenia().map(|p| p.join(SUBOR))
}

/// Uložené nastavenie; žiadne → `None`. Poškodený zápis → chyba (pevný text, bez obsahu súboru).
pub fn nacitaj(p: &Path) -> Result<Option<Nastavenie>, String> {
    match std::fs::read(p) {
        Ok(b) => {
            let t =
                String::from_utf8(b).map_err(|_| "nastavenie služby sledovania nie je text".to_string())?;
            Nastavenie::z_textu(&t).map(Some).map_err(|e| format!("nastavenie služby sledovania – {e}"))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("nastavenie služby sledovania sa nedá prečítať ({})", e.kind())),
    }
}

/// Verzia uloženého nastavenia (0 = žiadne alebo poškodené).
pub fn verzia(p: &Path) -> u64 {
    nacitaj(p).ok().flatten().map_or(0, |n| n.verzia)
}

/// Zapíše nastavenie: nový súbor vedľa (Linux 0600), `fsync`, premenovanie na pôvodné meno.
pub fn uloz(p: &Path, n: &Nastavenie) -> io::Result<()> {
    if let Some(d) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d)?;
    }
    let novy = p.with_extension("novy");
    let _ = std::fs::remove_file(&novy);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let r = o.open(&novy).and_then(|mut f| {
        f.write_all(n.do_textu().as_bytes())?;
        f.sync_all()
    });
    if let Err(e) = r.and_then(|_| std::fs::rename(&novy, p)) {
        let _ = std::fs::remove_file(&novy);
        return Err(e);
    }
    Ok(())
}

/// Okno zberača – **Uložiť**: nová verzia s adresou a tokenom. Prázdny `token` = ponechať uložený (len iná adresa).
/// **H64:** `tmdb` = kľúč TMDB (prázdny = ponechať uložený); bez adresy a tokenu (a bez uloženej služby) sa uloží len
/// kľúč TMDB. Chyba je text pre vlastníka bez adresy, tokenu a kľúča.
pub fn uloz_platne(p: &Path, adresa: &str, token: &str, tmdb: &str) -> Result<Nastavenie, String> {
    let stare = nacitaj(p).unwrap_or(None);
    let tmdb = match tmdb.trim() {
        "" => stare.as_ref().and_then(|n| n.tmdb.clone()),
        k => Some(ks::over_kluc_tmdb(k).map_err(|e| format!("Nastavenie sa neuložilo: {e}."))?),
    };
    let verzia = ks::nova_verzia(stare.as_ref().map_or(0, |n| n.verzia), crate::cas::unix_s());
    let sluzba = stare.as_ref().and_then(Nastavenie::sluzba);
    let n = if adresa.trim().is_empty() && token.trim().is_empty() && sluzba.is_none() {
        // H64: len kľúč TMDB (služba sledovania nie je)
        if tmdb.is_none() {
            return Err("Zadajte adresu a osobný token služby alebo kľúč TMDB.".into());
        }
        Nastavenie::odobrate(verzia)
    } else {
        let token = match (token.trim(), sluzba) {
            ("", Some((_, t))) => t.to_string(),
            ("", None) => return Err("Zadajte osobný token zo stránky služby.".into()),
            (t, _) => t.to_string(),
        };
        Nastavenie::platne(verzia, adresa, &token).map_err(|e| format!("Nastavenie sa neuložilo: {e}."))?
    }
    .s_tmdb(tmdb)
    // H68: verzia časti len pri zmene jej hodnoty (nezmenená časť neprepíše zadané v krabičke)
    .s_verziami_casti(stare.as_ref());
    uloz(p, &n).map_err(|e| format!("Nastavenie sa neuložilo ({}).", e.kind()))?;
    Ok(n)
}

/// Okno zberača – **Odobrať**: nová verzia „odobraté“ (krabičky token zmažú; H64: aj kľúč TMDB). Nič uložené →
/// `Ok(None)`.
pub fn odober(p: &Path) -> Result<Option<Nastavenie>, String> {
    let stare = nacitaj(p).unwrap_or(None);
    if stare.as_ref().is_none_or(|n| n.sluzba().is_none() && n.tmdb.is_none()) {
        return Ok(None);
    }
    let n =
        Nastavenie::odobrate(ks::nova_verzia(stare.as_ref().map_or(0, |n| n.verzia), crate::cas::unix_s()))
            .s_verziami_casti(stare.as_ref());
    uloz(p, &n).map_err(|e| format!("Odobratie sa neuložilo ({}).", e.kind()))?;
    Ok(Some(n))
}

/// Výsledok tlačidla **Overiť** – nič viac (žiadne údaje účtu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overenie {
    Platny,
    Neplatny,
    /// sieť, služba neodpovedá alebo odpovedá chybou 5xx/429
    Siet,
    /// adresa alebo token nemajú platný tvar (nič sa neposlalo)
    ZlyVstup,
}

impl Overenie {
    /// Text pre okno (bez adresy a tokenu).
    pub fn popis(self) -> &'static str {
        match self {
            Overenie::Platny => "Token je platný.",
            Overenie::Neplatny => "Token je neplatný – vytvorte nový na stránke služby.",
            Overenie::Siet => "Služba sa nedá overiť – sieť alebo služba neodpovedá.",
            Overenie::ZlyVstup => "Adresa alebo token nemajú platný tvar.",
        }
    }

    /// Číslo pre správu okna (WPARAM) a späť.
    pub fn cislo(self) -> usize {
        self as usize
    }

    pub fn z_cisla(c: usize) -> Overenie {
        [Overenie::Platny, Overenie::Neplatny, Overenie::Siet, Overenie::ZlyVstup]
            .get(c)
            .copied()
            .unwrap_or(Overenie::Siet)
    }
}

/// Overenie klientom (`GET /api/v1/auth/me`) – v skúškach so skúšobným prenosom.
pub fn over_klientom(k: &mut lyra_pozrete::Klient) -> Overenie {
    match k.ja() {
        Ok(_) => Overenie::Platny,
        Err(e) if matches!(e.stav(), Some(401 | 403)) => Overenie::Neplatny,
        Err(lyra_pozrete::Chyba::Adresa(_) | lyra_pozrete::Chyba::Token | lyra_pozrete::Chyba::Vstup(_)) => {
            Overenie::ZlyVstup
        }
        Err(_) => Overenie::Siet,
    }
}

/// **Overiť** z okna: adresa a token (prázdny token = uložený). `https://` s overením servera (autority Mozilla,
/// čas PC), `http://` bez neho (domáca sieť). Jedna požiadavka, bez opakovania po 429.
pub fn over(p: Option<&Path>, adresa: &str, token: &str) -> Overenie {
    let ulozeny = p.and_then(|p| nacitaj(p).ok().flatten());
    let token = match token.trim() {
        "" => match ulozeny.as_ref().and_then(Nastavenie::sluzba) {
            Some((_, t)) => t.to_string(),
            None => return Overenie::ZlyVstup,
        },
        t => t.to_string(),
    };
    let (Ok(a), Ok(t)) = (ks::over_adresu(adresa), ks::over_token(&token)) else { return Overenie::ZlyVstup };
    let overenie: Option<Box<dyn orchidea_siet::tls::Overovac + Send + Sync>> =
        a.odhal().starts_with("https://").then(|| Box::new(overenie()) as _);
    match lyra_pozrete::Klient::cez_siet(a.odhal(), Some(t.odhal()), overenie) {
        Ok(k) => {
            let mut k = k;
            k.najviac_opakovani = 0;
            over_klientom(&mut k)
        }
        Err(_) => Overenie::ZlyVstup,
    }
}

/// Overenie servera: zoznam autorít Mozilla a čas systému.
pub fn overenie() -> orchidea_siet::x509::Overenie {
    let teraz =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    orchidea_siet::x509::Overenie::mozilla(teraz).0
}
