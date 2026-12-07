//! H17 (5. 12. 2026): **služba sledovania pozretého – strana zberača**. Vlastník si osobný token vytvorí sám na
//! stránke služby a zadá ho **v okne zberača na PC** (nie ovládačom, nikdy do chatu); zberač ho prenesie na krabičky
//! v šifrovanom protokole zberača (kľúč domácnosti, [`sklenik_korene::zber`]). Protokol a zápis nastavenia sú
//! v KORENIACH ([`sklenik_korene::sledovanie`]); tu je uloženie, odovzdanie a overenie:
//!
//! - **Uloženie mimo priečinka MERANIA:** súbor [`SUBOR`] v priečinku nastavenia ORCHIDEA
//!   ([`sklenik_korene::zber::priecinok_nastavenia`]) – na PC `%APPDATA%\ORCHIDEA\` vedľa `zberac.txt`
//!   a kľúča domácnosti, na serveri zberača `/run/orchidea-zberac/` (v pamäti – správca systému tam dáva aj kľúč
//!   domácnosti; po reštarte servera ho PC odovzdá znova pri najbližšej synchronizácii). Synchronizácia meraní ho
//!   teda nikdy neprenesie. Zápis cez nový súbor a premenovanie, na Linuxe práva 0600.
//! - **PC → server** ([`posli_serveru`]): pri každej synchronizácii (raz za minútu) sa PC opýta na verziu servera
//!   ([`ks::ZIADOST_VERZIA`]) a nastavenie pošle ([`ks::ZIADOST_NASTAV`]) len vtedy, keď je jeho verzia vyššia.
//!   Server berie len vyššiu verziu ([`prijmi_od_pc`]).
//! - **Zberač → krabička** ([`odpoved_krabicke`]): krabička pošle verziu, ktorú má; zberač (server, alebo PC, keď
//!   server nebeží – A11) odpovie celým nastavením len pri vyššej verzii.
//! - **Overenie v okne** ([`over`]): `GET /api/v1/auth/me` cez `lyra-pozrete` – výsledok len platný / neplatný /
//!   sieť; nič z odpovede sa neukazuje ani neukladá.
//!
//! **H64 – kľúč TMDB** (7. 12. 2026): v tom istom okne voliteľné pole **Kľúč TMDB** (bezplatný kľúč vlastníka zo
//! stránky TMDB) – ide v tom istom nastavení ([`Nastavenie::tmdb`]) a tou istou cestou na krabičky; tie si s ním
//! vyberú malý plagát s názvom v češtine, slovenčine, angličtine (alebo v pôvodnom jazyku titulu). Prázdne pole
//! ponechá uložený kľúč; kľúč platí aj bez služby sledovania; **Odobrať** zmaže token aj kľúč TMDB.
//!
//! **H68 – verzie častí** (7. 12. 2026): kľúč TMDB a službu môže používateľ zadať aj priamo v krabičke. Zberač preto
//! pri Uložiť a Odobrať zapíše aj verziu zmeny každej časti ([`Nastavenie::s_verziami_casti`] – mení sa len pri
//! zmene hodnoty) a krabička spája po častiach: novšia zmena časti vyhrá.
//!
//! **Token ani adresa služby sa nikde nevypíšu** – riadky do okna a denníka majú len verziu a stav
//! ([`Nastavenie::popis`]); chyby sú pevné texty. Meno služby sa nepíše.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use sklenik_korene::sledovanie::{self as ks, Nastavenie};
use sklenik_korene::zber::Sprava;

/// Súbor nastavenia služby v priečinku nastavenia ORCHIDEA (nikdy v priečinku MERANIA).
pub const SUBOR: &str = "sledovanie-pozreteho.txt";
/// Pole žiadosti krabičky s verziou nastavenia, ktorú má (pole `verzia` je verzia KLÍČA).
pub const POLE_VERZIE: &str = "verzia_sledovania";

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

fn teraz_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Okno zberača – **Uložiť**: nová verzia s adresou a tokenom. Prázdny `token` = ponechať uložený (len iná adresa).
/// **H64:** `tmdb` = kľúč TMDB (prázdny = ponechať uložený); bez adresy a tokenu (a bez uloženej služby) sa uloží len
/// kľúč TMDB. Chyba je text pre vlastníka bez adresy, tokenu a kľúča.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn uloz_platne(p: &Path, adresa: &str, token: &str, tmdb: &str) -> Result<Nastavenie, String> {
    let stare = nacitaj(p).unwrap_or(None);
    let tmdb = match tmdb.trim() {
        "" => stare.as_ref().and_then(|n| n.tmdb.clone()),
        k => Some(ks::over_kluc_tmdb(k).map_err(|e| format!("Nastavenie sa neuložilo: {e}."))?),
    };
    let verzia = ks::nova_verzia(stare.as_ref().map_or(0, |n| n.verzia), teraz_s());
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
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn odober(p: &Path) -> Result<Option<Nastavenie>, String> {
    let stare = nacitaj(p).unwrap_or(None);
    if stare.as_ref().is_none_or(|n| n.sluzba().is_none() && n.tmdb.is_none()) {
        return Ok(None);
    }
    let n = Nastavenie::odobrate(ks::nova_verzia(stare.as_ref().map_or(0, |n| n.verzia), teraz_s()))
        .s_verziami_casti(stare.as_ref());
    uloz(p, &n).map_err(|e| format!("Odobratie sa neuložilo ({}).", e.kind()))?;
    Ok(Some(n))
}

/// Server zberača: nastavenie od PC ([`ks::ZIADOST_NASTAV`]) – uloží ho len pri vyššej verzii. Vráti (verzia na
/// serveri, `Some(popis)` keď sa uložilo). Chyba je pevný text bez obsahu správy.
pub fn prijmi_od_pc(p: &Path, obsah: &[u8]) -> Result<(u64, Option<String>), String> {
    let t = std::str::from_utf8(obsah).map_err(|_| "nastavenie nie je text".to_string())?;
    let n = Nastavenie::z_textu(t).map_err(str::to_string)?;
    let mam = verzia(p);
    if n.verzia <= mam {
        return Ok((mam, None));
    }
    uloz(p, &n).map_err(|e| format!("nastavenie sa nedá uložiť ({})", e.kind()))?;
    Ok((n.verzia, Some(n.popis())))
}

/// Zberač → krabička: odpoveď na [`ks::ZIADOST`] podľa verzie krabičky (pole [`POLE_VERZIE`]). Vráti (bajty odpovede,
/// `Some(popis)` keď išlo celé nastavenie).
pub fn odpoved_krabicke(p: Option<&Path>, s: &Sprava) -> (Vec<u8>, Option<String>) {
    let mam = s.pole(POLE_VERZIE).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    let n = p.and_then(|p| nacitaj(p).ok().flatten());
    let popis = n.as_ref().filter(|n| n.verzia > mam).map(Nastavenie::popis);
    (ks::odpoved_krabicke(n.as_ref(), mam), popis)
}

/// PC → server pri synchronizácii: ak server nemá najnovšiu verziu, pošle mu ju. Server s vyššou verziou (súbor na
/// PC sa stratil alebo vrátil) – PC ostáva zdrojom pravdy: svoje nastavenie uloží s verziou nad serverovou a pošle.
/// Vráti `Some(popis)`, keď sa odovzdalo; PC bez nastavenia nič nepošle.
pub fn posli_serveru<S: crate::synchronizacia::Server>(
    sv: &mut S,
    p: &Path,
) -> Result<Option<String>, String> {
    let Some(mut n) = nacitaj(p)? else { return Ok(None) };
    let t = sv.text(&Sprava::nova().s("ziadost", ks::ZIADOST_VERZIA))?;
    let na_serveri = ks::verzia_z_odpovede(&t).ok_or_else(|| {
        "server zberača ešte nepozná službu sledovania pozretého (staršia verzia)".to_string()
    })?;
    if na_serveri == n.verzia {
        return Ok(None);
    }
    if na_serveri > n.verzia {
        // H68: verzie častí ostanú (starší zápis bez nich – pôvodná verzia, nie nová)
        n.zmena_sluzby = Some(n.verzia_sluzby());
        n.zmena_tmdb = Some(n.verzia_tmdb());
        n.verzia = ks::nova_verzia(na_serveri, teraz_s());
        uloz(p, &n).map_err(|e| format!("nastavenie sa nedá uložiť ({})", e.kind()))?;
    }
    let r = sv.text(&Sprava::nova().s("ziadost", ks::ZIADOST_NASTAV).s_obsahom(n.do_textu().into_bytes()))?;
    match ks::verzia_z_odpovede(&r) {
        Some(v) if v == n.verzia => Ok(Some(n.popis())),
        Some(_) => Err("server zberača nastavenie neprijal (iná verzia)".into()),
        None => Err("server zberača nastavenie odmietol".into()),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Overenie tokenu z okna (PC)
// ---------------------------------------------------------------------------------------------------------------

/// Výsledok tlačidla **Overiť** – nič viac (žiadne údaje účtu).
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overenie {
    Platny,
    Neplatny,
    /// sieť, služba neodpovedá alebo odpovedá chybou 5xx/429
    Siet,
    /// adresa alebo token nemajú platný tvar (nič sa neposlalo)
    ZlyVstup,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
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
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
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
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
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
        a.odhal().starts_with("https://").then(|| Box::new(crate::stahovanie::overenie()) as _);
    match lyra_pozrete::Klient::cez_siet(a.odhal(), Some(t.odhal()), overenie) {
        Ok(k) => {
            let mut k = k;
            k.najviac_opakovani = 0;
            over_klientom(&mut k)
        }
        Err(_) => Overenie::ZlyVstup,
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use lyra_pozrete::{Chyba, Klient, Odpoved, Prenos};
    use orchidea_siet::http::{Hlavicka, Metoda, Url};

    const TOKEN: &str = "tajny-token-123";

    /// Dočasný priečinok – vo WebAssembly (WASI) v pracovnom priečinku (`temp_dir` tam nie je).
    fn docasny(meno: &str) -> PathBuf {
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = zaklad.join(format!("orchidea-sledovanie-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn ulozenie_odobratie_a_verzie() {
        let d = docasny("pc");
        let p = d.join(SUBOR);
        assert_eq!(nacitaj(&p).unwrap(), None);
        assert!(uloz_platne(&p, "sluzba.example", "", "").is_err(), "prvý raz treba token");
        let n = uloz_platne(&p, "sluzba.example", TOKEN, "").unwrap();
        assert_eq!(nacitaj(&p).unwrap(), Some(n.clone()));
        assert_eq!(n.sluzba(), Some(("https://sluzba.example", TOKEN)));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // iná adresa bez nového tokenu: token ostane, verzia vyššia
        let n2 = uloz_platne(&p, "https://sluzba.example/v2", " ", "").unwrap();
        assert!(n2.verzia > n.verzia && n2.sluzba().unwrap().1 == TOKEN);
        let o = odober(&p).unwrap().unwrap();
        assert!(o.verzia > n2.verzia && o.sluzba().is_none());
        assert!(!std::fs::read_to_string(&p).unwrap().contains(TOKEN), "token zo súboru preč");
        assert_eq!(odober(&p).unwrap(), None, "druhé odobratie nič nemení");
        assert!(!d.join("sledovanie-pozreteho.novy").exists());
        // poškodený súbor: chyba bez obsahu
        std::fs::write(&p, format!("verzia=x\ntoken={TOKEN}\n")).unwrap();
        let e = nacitaj(&p).unwrap_err();
        assert!(!e.contains(TOKEN), "{e}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H64: kľúč TMDB v okne – uloží sa s tokenom, prázdne pole ho ponechá, aj bez služby; zlý tvar sa neuloží;
    /// Odobrať zmaže token aj kľúč; v súbore je (súkromné nastavenie), v texte pre okno nie.
    #[test]
    fn kluc_tmdb_v_okne_ulozenie_a_odobratie() {
        const KLUC: &str = "0123456789abcdef0123456789abcdef";
        let d = docasny("tmdb");
        let p = d.join(SUBOR);
        assert!(uloz_platne(&p, "", "", "").is_err(), "bez služby aj kľúča nič");
        let e = uloz_platne(&p, "", "", "zly kluc").unwrap_err();
        assert!(!e.contains("zly"), "{e}");
        assert_eq!(nacitaj(&p).unwrap(), None);
        // len kľúč TMDB (služba sledovania nie je)
        let n = uloz_platne(&p, "", "", KLUC).unwrap();
        assert_eq!((n.sluzba(), n.kluc_tmdb()), (None, Some(KLUC)));
        assert!(!n.popis().contains(KLUC));
        // služba neskôr – kľúč ostane (prázdne pole), verzia vyššia
        let n2 = uloz_platne(&p, "sluzba.example", TOKEN, " ").unwrap();
        assert!(n2.verzia > n.verzia);
        assert_eq!((n2.sluzba().map(|s| s.1), n2.kluc_tmdb()), (Some(TOKEN), Some(KLUC)));
        assert_eq!(nacitaj(&p).unwrap(), Some(n2.clone()));
        // H68: verzia časti len pri zmene hodnoty – služba nikdy (0) a potom n2; kľúč TMDB ostáva z n
        assert_eq!((n.zmena_sluzby, n.zmena_tmdb), (Some(0), Some(n.verzia)));
        assert_eq!((n2.zmena_sluzby, n2.zmena_tmdb), (Some(n2.verzia), Some(n.verzia)));
        let n3 = uloz_platne(&p, "sluzba.example", "", "").unwrap();
        assert_eq!((n3.zmena_sluzby, n3.zmena_tmdb), (Some(n2.verzia), Some(n.verzia)), "nič sa nezmenilo");
        // krabička dostane kľúč v tom istom nastavení
        let s = Sprava::nova().s("ziadost", ks::ZIADOST);
        let (b, _) = odpoved_krabicke(Some(&p), &s);
        assert_eq!(ks::rozober_odpoved(&b).unwrap(), ks::Prijate::Nove(n3.clone()));
        // Odobrať: token aj kľúč preč zo súboru
        let o = odober(&p).unwrap().unwrap();
        assert_eq!((o.sluzba(), o.tmdb.as_ref()), (None, None));
        assert_eq!((o.zmena_sluzby, o.zmena_tmdb), (Some(o.verzia), Some(o.verzia)));
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(!t.contains(KLUC) && !t.contains(TOKEN), "{t}");
        assert_eq!(odober(&p).unwrap(), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn server_berie_len_vyssiu_verziu() {
        let d = docasny("server");
        let p = d.join(SUBOR);
        let n5 = Nastavenie::platne(5, "https://sluzba.example", TOKEN).unwrap();
        assert_eq!(prijmi_od_pc(&p, n5.do_textu().as_bytes()).unwrap(), (5, Some(n5.popis())));
        let n4 = Nastavenie::odobrate(4);
        assert_eq!(prijmi_od_pc(&p, n4.do_textu().as_bytes()).unwrap(), (5, None), "staršia sa nevezme");
        assert!(prijmi_od_pc(&p, b"nezmysel").is_err());
        // krabička: bez verzie celé, s rovnakou len verzia
        let s = Sprava::nova().s("ziadost", ks::ZIADOST).s("verzia", "abc1234");
        let (b, popis) = odpoved_krabicke(Some(&p), &s);
        assert_eq!(ks::rozober_odpoved(&b).unwrap(), ks::Prijate::Nove(n5.clone()));
        assert_eq!(popis.as_deref(), Some("verzia 5, platné"));
        let (b, popis) = odpoved_krabicke(Some(&p), &s.clone().s(POLE_VERZIE, "5"));
        assert_eq!((ks::rozober_odpoved(&b).unwrap(), popis), (ks::Prijate::BezZmeny(5), None));
        // H68: verzie častí prejdú serverom bez zmeny
        let n6 = Nastavenie { verzia: 6, ..n5.clone() }.s_verziami_casti(Some(&n5));
        assert_eq!(prijmi_od_pc(&p, n6.do_textu().as_bytes()).unwrap().0, 6);
        assert_eq!(nacitaj(&p).unwrap().map(|n| (n.zmena_sluzby, n.zmena_tmdb)), Some((Some(5), Some(5))));
        let (b, _) = odpoved_krabicke(Some(&d.join("iny.txt")), &s);
        assert_eq!(ks::rozober_odpoved(&b).unwrap(), ks::Prijate::Nezname);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Skúšobná služba v pamäti (nikdy skutočná služba): `GET /api/v1/auth/me` – 200 pre známy token, inak 401;
    /// `vypadok` = chyba siete.
    struct SkusobnaSluzba {
        vypadok: bool,
        videne: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    }

    impl Prenos for SkusobnaSluzba {
        fn posli(
            &mut self,
            metoda: Metoda,
            url: &Url,
            polia: &[(&str, &str)],
            _telo: Option<&[u8]>,
        ) -> Result<Odpoved, Chyba> {
            self.videne.lock().unwrap().push(format!("{metoda:?} {}", url.cesta));
            if self.vypadok {
                return Err(Chyba::Siet {
                    chyba: orchidea_siet::http::Chyba::Spojenie(io::ErrorKind::ConnectionRefused.into()),
                    odoslane: false,
                });
            }
            let ok = polia.iter().any(|(k, v)| *k == "Authorization" && *v == format!("Bearer {TOKEN}"));
            let (stav, telo) = if ok { (200, r#"{"id":1,"username":"vlastnik"}"#) } else { (401, "{}") };
            Ok(Odpoved {
                hlavicka: Hlavicka { stav, dovod: String::new(), polia: Vec::new() },
                telo: Box::new(io::Cursor::new(telo.as_bytes().to_vec())),
            })
        }
    }

    #[test]
    fn overenie_platny_neplatny_siet() {
        let videne = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let klient = |token: &str, vypadok: bool| {
            let mut k = Klient::novy(
                "https://sluzba.example",
                Some(token),
                Box::new(SkusobnaSluzba { vypadok, videne: videne.clone() }),
            )
            .unwrap()
            .s_cakanim(Box::new(|_| {}));
            k.najviac_opakovani = 0;
            k
        };
        assert_eq!(over_klientom(&mut klient(TOKEN, false)), Overenie::Platny);
        assert_eq!(over_klientom(&mut klient("iny", false)), Overenie::Neplatny);
        assert_eq!(over_klientom(&mut klient(TOKEN, true)), Overenie::Siet);
        assert!(videne.lock().unwrap().iter().all(|r| r.ends_with("/api/v1/auth/me")), "{videne:?}");
        for o in [Overenie::Platny, Overenie::Neplatny, Overenie::Siet, Overenie::ZlyVstup] {
            assert_eq!(Overenie::z_cisla(o.cislo()), o);
            assert!(!o.popis().contains("sluzba.example"));
        }
        // zlý tvar: nič sa nepošle
        assert_eq!(over(None, "ftp://x", TOKEN), Overenie::ZlyVstup);
        assert_eq!(over(None, "https://sluzba.example", ""), Overenie::ZlyVstup);
    }
}
