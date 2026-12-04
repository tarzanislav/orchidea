//! A18 (4. 12. 2026): skúšobné médiá mimo balíka aktualizácie (R264) – zoznam médií, sklad podľa odtlačku BLAKE3
//! a sťahovanie od zberača. Spoločné pre krabičku (KLÍČ), zberač meraní aj nástroj CI (`orchidea-zberac --media`).
//!
//! **Prečo:** balík aktualizácie mal 36,8 MB, z toho ~22 MB skúšobné médiá (toky HEVC a H.264, zvuk, film A6).
//! Štartér (KLÍČ z karty – starý kód, nikdy sa neaktualizuje) kopíruje každý súbor verzie do pamäte (RPi 3 B+ má
//! 1 GB) a na 1. oddiele karty (256 MiB) sú dve verzie naraz – na 07 ostávalo 32 MB, na 03 56 MB voľných. Médiá sa
//! medzi verziami takmer nemenia.
//!
//! **Ako:**
//! - V balíku je len zoznam [`ZOZNAM`] (`usr/share/orchidea/media.txt`): riadok na súbor `cesta veľkosť blake3`,
//!   cesta je relatívna k `/usr/share/orchidea` (napr. `hevc/film1080.hevc`).
//! - Médiá sú ďalší súbor vydania `aktualizacia-klic` (`skusobne-media.tar`). Server zberača ho stiahne a uloží podľa
//!   odtlačku do svojho skladu.
//! - Krabička po potvrdení verzie, keď je nečinná, stiahne chýbajúce médiá od zberača po kusoch (žiadosť
//!   `ziadost=media odtlacok=<blake3> od=<n> kolko=<n>`, šifrované kľúčom domácnosti ako R264) na 2. oddiel karty do
//!   [`PRIECINOK_KARTY`]`/<blake3>` – každý súbor sa overí (veľkosť, BLAKE3) a zapíše atómovo (`<blake3>.novy` →
//!   premenovanie). Súbor, ktorý sa nezmenil, sa už nikdy nesťahuje znova.
//! - Hľadanie média ([`najdi`]): najprv systém v pamäti (staršie balíky a systém z karty majú médiá tam), potom sklad
//!   na karte, inak nič – meranie sa vtedy vynechá.

use crate::aktualizacia::{KUS_B, Subor, bezpecna_cesta, hex, odtlacok, z_hex};
use crate::zber::Sprava;
use std::path::{Path, PathBuf};

/// Zoznam médií v balíku aj v systéme v pamäti (relatívne ku koreňu).
pub const ZOZNAM: &str = "usr/share/orchidea/media.txt";
/// Žiadosť krabičky o kus média (pole `ziadost`).
pub const ZIADOST: &str = "media";
/// Sklad médií na 2. oddiele karty krabičky.
pub const PRIECINOK_KARTY: &str = "ORCHIDEA-MEDIA";
/// Prípona nedokončeného zápisu v sklade.
const NOVY: &str = ".novy";
/// Najväčší jeden súbor média – skladá sa v pamäti krabičky (RPi 3 B+ má 1 GB).
pub const NAJVIAC_SUBOR_B: u64 = 64 << 20;
/// Najviac médií spolu.
pub const NAJVIAC_SPOLU_B: u64 = 512 << 20;
/// Miesto, ktoré musí po zápise média ostať voľné na 2. oddiele (archív meraní A17, dátový obraz hybridu).
pub const REZERVA_B: u64 = 64 << 20;

/// Zoznam skúšobných médií (`media.txt`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Zoznam {
    pub subory: Vec<Subor>,
}

impl Zoznam {
    /// Zoznam ako text.
    pub fn do_textu(&self) -> String {
        let mut t = String::from("# ORCHIDEA – skúšobné médiá (A18): cesta veľkosť blake3\n");
        for s in &self.subory {
            t += &format!("{} {} {}\n", s.cesta, s.velkost, hex(&s.odtlacok));
        }
        t
    }

    /// Načíta zoznam; odmietne nebezpečné cesty, dvojité súbory, príliš veľké súbory a neplatné riadky.
    pub fn z_textu(t: &str) -> Result<Zoznam, String> {
        let mut z = Zoznam::default();
        for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
            let p: Vec<&str> = r.split(' ').collect();
            let [cesta, velkost, o] = p[..] else {
                return Err(format!("neplatný riadok zoznamu médií: {r}"));
            };
            if !bezpecna_cesta(cesta) {
                return Err(format!("nebezpečná cesta média: {cesta}"));
            }
            if z.subor(cesta).is_some() {
                return Err(format!("médium dvakrát: {cesta}"));
            }
            let velkost: u64 = velkost.parse().map_err(|_| format!("neplatná veľkosť média: {velkost}"))?;
            if velkost > NAJVIAC_SUBOR_B {
                return Err(format!("médium {cesta} je príliš veľké ({} MB)", velkost >> 20));
            }
            let odtlacok = z_hex(o).ok_or_else(|| format!("neplatný odtlačok média: {o}"))?;
            z.subory.push(Subor { cesta: cesta.to_string(), velkost, odtlacok });
        }
        if z.spolu() > NAJVIAC_SPOLU_B {
            return Err(format!("médiá sú spolu príliš veľké ({} MB)", z.spolu() >> 20));
        }
        Ok(z)
    }

    /// Súčet veľkostí.
    pub fn spolu(&self) -> u64 {
        self.subory.iter().map(|s| s.velkost).fold(0, u64::saturating_add)
    }

    /// Médium podľa cesty.
    pub fn subor(&self, cesta: &str) -> Option<&Subor> {
        self.subory.iter().find(|s| s.cesta == cesta)
    }

    /// Médiá priamo v priečinku `priecinok` (napr. `hevc`), v poradí zoznamu.
    pub fn v_priecinku<'a>(&'a self, priecinok: &'a str) -> impl Iterator<Item = &'a Subor> + 'a {
        self.subory.iter().filter(move |s| {
            s.cesta
                .strip_prefix(priecinok)
                .and_then(|z| z.strip_prefix('/'))
                .is_some_and(|m| !m.contains('/'))
        })
    }

    /// Rôzne odtlačky zoznamu (ten istý obsah pod dvoma menami sa v sklade drží raz).
    pub fn odtlacky(&self) -> Vec<[u8; 32]> {
        let mut v: Vec<[u8; 32]> = self.subory.iter().map(|s| s.odtlacok).collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

/// Nástroj CI: zoznam všetkých súborov v priečinku `koren` (rekurzívne, zoradené podľa cesty).
pub fn zostav(koren: &Path) -> std::io::Result<Zoznam> {
    fn prejdi(koren: &Path, d: &Path, v: &mut Vec<String>) -> std::io::Result<()> {
        for z in std::fs::read_dir(d)? {
            let z = z?;
            let p = z.path();
            if z.file_type()?.is_dir() {
                prejdi(koren, &p, v)?;
            } else {
                let rel = p.strip_prefix(koren).map_err(std::io::Error::other)?;
                let t: Vec<String> =
                    rel.components().map(|k| k.as_os_str().to_string_lossy().to_string()).collect();
                v.push(t.join("/"));
            }
        }
        Ok(())
    }
    let mut cesty = Vec::new();
    prejdi(koren, koren, &mut cesty)?;
    cesty.sort();
    let mut z = Zoznam::default();
    for c in cesty {
        if !bezpecna_cesta(&c) {
            return Err(std::io::Error::other(format!("nebezpečná cesta média: {c}")));
        }
        let data = std::fs::read(c.split('/').fold(koren.to_path_buf(), |p, k| p.join(k)))?;
        z.subory.push(Subor { cesta: c, velkost: data.len() as u64, odtlacok: odtlacok(&data) });
    }
    // zoznam musí prejsť vlastnou kontrolou (rovnakou, akú urobí zberač aj krabička)
    Zoznam::z_textu(&z.do_textu()).map_err(std::io::Error::other)?;
    Ok(z)
}

// ---------------------------------------------------------------- sklad podľa odtlačku

/// Súbor média v sklade: `<sklad>/<blake3>`.
pub fn cesta_v_sklade(sklad: &Path, o: &[u8; 32]) -> PathBuf {
    sklad.join(hex(o))
}

/// Je meno súboru meno skladu (64 malých šestnástkových znakov, prípadne s [`NOVY`])?
fn meno_skladu(m: &str) -> Option<&str> {
    let h = m.strip_suffix(NOVY).unwrap_or(m);
    (h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then_some(h)
}

/// Je médium v sklade? Len podľa veľkosti – obsah sa overí pri každom čítaní ([`citaj_overene`]).
pub fn v_sklade(sklad: &Path, s: &Subor) -> bool {
    std::fs::metadata(cesta_v_sklade(sklad, &s.odtlacok)).is_ok_and(|m| m.is_file() && m.len() == s.velkost)
}

/// Prečíta médium zo skladu a overí veľkosť aj BLAKE3. Pri nezhode chyba (volajúci súbor zmaže – stiahne sa znova).
pub fn citaj_overene(sklad: &Path, s: &Subor) -> Result<Vec<u8>, String> {
    let d = std::fs::read(cesta_v_sklade(sklad, &s.odtlacok)).map_err(|e| format!("{}: {e}", s.cesta))?;
    if d.len() as u64 != s.velkost || odtlacok(&d) != s.odtlacok {
        return Err(format!("{}: na karte nesedí s odtlačkom (poškodený súbor)", s.cesta));
    }
    Ok(d)
}

/// Uloží overené údaje média do skladu: `<blake3>.novy`, `fsync`, `zabudni` (KLÍČ zahodí stránky z vyrovnávacej
/// pamäte, aby overenie čítalo kartu), overenie čítaním, až potom premenovanie na `<blake3>`. Nezhoda → nič neostane.
pub fn uloz(sklad: &Path, s: &Subor, data: &[u8], zabudni: &dyn Fn(&std::fs::File)) -> Result<(), Chyba> {
    use std::io::Write;
    if data.len() as u64 != s.velkost || odtlacok(data) != s.odtlacok {
        return Err(Chyba::Ina(format!("{}: údaje nesedia s odtlačkom – neuložia sa", s.cesta)));
    }
    let ciel = cesta_v_sklade(sklad, &s.odtlacok);
    let novy = sklad.join(format!("{}{NOVY}", hex(&s.odtlacok)));
    let chyba = |e: std::io::Error| {
        if e.raw_os_error() == Some(28) {
            Chyba::Miesto { treba: s.velkost, volne: None }
        } else {
            Chyba::Ina(format!("zápis na kartu ({}): {e}", s.cesta))
        }
    };
    let r = (|| {
        std::fs::create_dir_all(sklad).map_err(chyba)?;
        let mut f = std::fs::File::create(&novy).map_err(chyba)?;
        f.write_all(data).map_err(chyba)?;
        f.sync_all().map_err(chyba)?;
        zabudni(&f);
        drop(f);
        let precitane = std::fs::read(&novy).map_err(chyba)?;
        if precitane.len() as u64 != s.velkost || odtlacok(&precitane) != s.odtlacok {
            return Err(Chyba::Ina(format!("{}: po zápise na kartu nesedí odtlačok (karta?)", s.cesta)));
        }
        std::fs::rename(&novy, &ciel).map_err(chyba)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&novy);
    }
    r
}

/// Zmaže zo skladu médiá, ktoré nie sú v `ponechat`, aj nedokončené zápisy (`.novy`). Súbory s iným menom (nie
/// odtlačok) nechá. Vráti (zmazané súbory, bajty).
pub fn uprac(sklad: &Path, ponechat: &[[u8; 32]]) -> (usize, u64) {
    let (mut n, mut b) = (0usize, 0u64);
    for z in std::fs::read_dir(sklad).into_iter().flatten().flatten() {
        let meno = z.file_name().to_string_lossy().to_string();
        let Some(h) = meno_skladu(&meno) else { continue };
        let nedokonceny = meno.ends_with(NOVY);
        if !nedokonceny && z_hex(h).is_some_and(|o| ponechat.contains(&o)) {
            continue;
        }
        let velkost = z.metadata().map_or(0, |m| m.len());
        if z.path().is_file() && std::fs::remove_file(z.path()).is_ok() {
            n += 1;
            b += velkost;
        }
    }
    (n, b)
}

// ---------------------------------------------------------------- hľadanie média

/// Kde je médium.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Najdene {
    /// V systéme v pamäti – staršie balíky (R264 do A18) a systém z karty majú médiá v `/usr/share/orchidea`.
    VPamati(PathBuf),
    /// V sklade na karte (podľa veľkosti; obsah overí [`citaj_overene`]).
    VSklade(PathBuf, Subor),
    /// Nikde – médiá ešte nie sú stiahnuté.
    Nie,
}

/// Hľadanie média `cesta` (napr. `hevc/film1080.hevc`): najprv `v_pamati` (`/usr/share/orchidea`), potom sklad na
/// karte (len médium zo zoznamu bežiacej verzie), inak [`Najdene::Nie`].
pub fn najdi(cesta: &str, v_pamati: &Path, zoznam: Option<&Zoznam>, sklad: Option<&Path>) -> Najdene {
    if !bezpecna_cesta(cesta) {
        return Najdene::Nie;
    }
    let p = cesta.split('/').fold(v_pamati.to_path_buf(), |p, k| p.join(k));
    if p.is_file() {
        return Najdene::VPamati(p);
    }
    match (zoznam.and_then(|z| z.subor(cesta)), sklad) {
        (Some(s), Some(d)) if v_sklade(d, s) => Najdene::VSklade(cesta_v_sklade(d, &s.odtlacok), s.clone()),
        _ => Najdene::Nie,
    }
}

// ---------------------------------------------------------------- sťahovanie od zberača

/// Prečo sa médiá nestiahli.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chyba {
    /// Zberač žiadosť o médiá nepozná (zberač pred A18) – krabička médiá zatiaľ vynechá.
    ZberacNepozna,
    /// Zastavené – aktualizácia, hybrid alebo reštart majú prednosť.
    Prerusene,
    /// Na 2. oddiele nie je miesto: treba / voľných (bajty; `None` = nezistené).
    Miesto {
        treba: u64,
        volne: Option<u64>,
    },
    Ina(String),
}

impl std::fmt::Display for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mb = |b: u64| b as f64 / 1_048_576.0;
        match self {
            Chyba::ZberacNepozna => f.write_str("zberač médiá ešte nepozná (staršia verzia zberača)"),
            Chyba::Prerusene => f.write_str("prerušené – aktualizácia má prednosť"),
            Chyba::Miesto { treba, volne: Some(v) } => {
                write!(
                    f,
                    "na 2. oddiele nie je miesto (treba {:.1} MB, voľných {:.1} MB)",
                    mb(*treba),
                    mb(*v)
                )
            }
            Chyba::Miesto { treba, volne: None } => {
                write!(f, "na 2. oddiele nie je miesto (treba {:.1} MB, oddiel je plný)", mb(*treba))
            }
            Chyba::Ina(e) => f.write_str(e),
        }
    }
}

/// Je chyba žiadosti odpoveď staršieho zberača? Ten na neznámu žiadosť odpovie textom „chyba neznáma žiadosť …“, nie
/// bajtmi so značkou `+`/`-` ([`crate::zber::poziadaj`]).
fn neznama_ziadost(e: &str) -> bool {
    e.contains(crate::zber::BEZ_ZNACKY) || e.contains("neznáma žiadosť")
}

/// Stiahne jedno médium od zberača po kusoch [`KUS_B`]; overí dĺžku každého kusu a nakoniec BLAKE3. `zastav` sa
/// pýta pred každým kusom. `ziadaj` pošle správu (`zaklad` = identita krabičky + žiadosť) a vráti bajty odpovede.
pub fn stiahni(
    ziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    zaklad: &Sprava,
    s: &Subor,
    zastav: &mut dyn FnMut() -> bool,
) -> Result<Vec<u8>, Chyba> {
    if s.velkost > NAJVIAC_SUBOR_B {
        return Err(Chyba::Ina(format!("{}: médium je príliš veľké", s.cesta)));
    }
    let o = hex(&s.odtlacok);
    let mut d: Vec<u8> = Vec::with_capacity(s.velkost as usize);
    while (d.len() as u64) < s.velkost {
        if zastav() {
            return Err(Chyba::Prerusene);
        }
        let kus = ziadaj(
            zaklad
                .clone()
                .s("ziadost", ZIADOST)
                .s("odtlacok", &o)
                .s("od", &d.len().to_string())
                .s("kolko", &KUS_B.to_string()),
        )
        .map_err(|e| {
            if neznama_ziadost(&e) { Chyba::ZberacNepozna } else { Chyba::Ina(format!("{}: {e}", s.cesta)) }
        })?;
        if kus.is_empty() || kus.len() > KUS_B || d.len() as u64 + kus.len() as u64 > s.velkost {
            return Err(Chyba::Ina(format!("{}: kus nesprávnej dĺžky ({} B)", s.cesta, kus.len())));
        }
        d.extend_from_slice(&kus);
    }
    if odtlacok(&d) != s.odtlacok {
        return Err(Chyba::Ina(format!(
            "{}: odtlačok BLAKE3 nesedí – súbor sa zahodil, stiahne sa znova",
            s.cesta
        )));
    }
    Ok(d)
}

/// Výsledok synchronizácie médií.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vysledok {
    /// Stiahnuté a uložené súbory.
    pub stiahnutych: usize,
    pub bajtov: u64,
    /// Súbory, ktoré už v sklade boli.
    pub uz_boli: usize,
    /// Zmazané nepoužívané súbory (len po úplnej sade).
    pub zmazanych: usize,
    /// Súbory, ktoré sa nestiahli (skúsia sa nabudúce) – popis chyby.
    pub chyby: Vec<String>,
}

/// „1 súbor“, „3 súbory“, „12 súborov“.
fn suborov(n: usize) -> String {
    match n {
        1 => "1 súbor".into(),
        2..=4 => format!("{n} súbory"),
        _ => format!("{n} súborov"),
    }
}

impl Vysledok {
    /// Riadok do záznamu a zberaču (jeden na synchronizáciu).
    pub fn popis(&self) -> String {
        let mut t = if self.stiahnutych == 0 && self.chyby.is_empty() {
            format!("médiá (A18): všetky na karte ({})", suborov(self.uz_boli))
        } else {
            format!(
                "médiá (A18): {}, {} MB stiahnutých",
                suborov(self.stiahnutych),
                format!("{:.1}", self.bajtov as f64 / 1_048_576.0).replace('.', ",")
            )
        };
        if self.stiahnutych > 0 && self.uz_boli > 0 {
            t += &format!(", {} už na karte", self.uz_boli);
        }
        if self.zmazanych > 0 {
            t += &format!(", {} starých zmazaných", self.zmazanych);
        }
        if let Some(e) = self.chyby.first() {
            t += &format!(" · {} sa nestiahlo ({e}) – skúsi sa znova neskôr", self.chyby.len());
        }
        t
    }
}

/// Prístup ku skladu na karte: zavolá úlohu so skladom (priečinok [`PRIECINOK_KARTY`] na pripojenom 2. oddiele).
/// KLÍČ oddiel pre každú úlohu pripojí a hneď odpojí – počas sťahovania zo siete nie je pripojený.
pub type Karta<'a> = dyn FnMut(&mut dyn FnMut(&Path) -> Result<(), Chyba>) -> Result<(), Chyba> + 'a;

/// **Synchronizácia médií krabičky** (KLÍČ, skúšky cez slučku so zberačom): chýbajúce médiá zoznamu stiahne od
/// zberača a uloží do skladu – súbor po súbore (sťahovanie v pamäti, overenie, potom zápis na kartu). Pred zápisom
/// overí voľné miesto (`volne` – `None` = nezistené) s rezervou [`REZERVA_B`] – pre celú chýbajúcu sadu ešte pred
/// prvým sťahovaním (4. 12. 2026, kontrola H7: plný oddiel = nič sa zbytočne nestiahne). Chyba siete pri jednom súbore
/// nezastaví ostatné (ostane v [`Vysledok::chyby`]); chyba na strane karty (zápis, pripojenie, overenie čítaním)
/// zastaví beh – ďalšie súbory by sa stiahli len na zahodenie (teplo, opotrebenie). Starší zberač, prerušenie a plný
/// oddiel zastavia tiež. Nepoužívané médiá zmaže až po úplnej
/// sade (všetky súbory zoznamu v sklade). `zastav` sa pýta pred každým kusom.
pub fn synchronizuj(
    ziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    zaklad: &Sprava,
    zoznam: &Zoznam,
    karta: &mut Karta<'_>,
    volne: &dyn Fn(&Path) -> Option<u64>,
    zabudni: &dyn Fn(&std::fs::File),
    zastav: &mut dyn FnMut() -> bool,
) -> Result<Vysledok, Chyba> {
    let mut v = Vysledok::default();
    // 1. čo chýba (a zvyšky prerušených zápisov preč)
    let mut chybaju: Vec<Subor> = Vec::new();
    karta(&mut |sklad| {
        for o in zoznam.odtlacky() {
            let _ = std::fs::remove_file(sklad.join(format!("{}{NOVY}", hex(&o))));
        }
        for o in zoznam.odtlacky() {
            let Some(s) = zoznam.subory.iter().find(|s| s.odtlacok == o) else { continue };
            if v_sklade(sklad, s) {
                v.uz_boli += 1;
            } else {
                chybaju.push(s.clone());
            }
        }
        // miesto pre celú chýbajúcu sadu ešte pred sťahovaním (kontrola H7, 4. 12. 2026)
        if !chybaju.is_empty() {
            let _ = std::fs::create_dir_all(sklad);
            let treba = chybaju.iter().map(|s| s.velkost).sum::<u64>() + REZERVA_B;
            if let Some(m) = volne(sklad)
                && m < treba
            {
                return Err(Chyba::Miesto { treba, volne: Some(m) });
            }
        }
        Ok(())
    })?;
    // 2. súbor po súbore: zo siete do pamäte, overenie, zápis na kartu
    for s in &chybaju {
        let data = match stiahni(ziadaj, zaklad, s, zastav) {
            Ok(d) => d,
            Err(e @ (Chyba::ZberacNepozna | Chyba::Prerusene)) => return Err(e),
            Err(e) => {
                v.chyby.push(e.to_string());
                continue;
            }
        };
        if zastav() {
            return Err(Chyba::Prerusene);
        }
        let mut ulozene = false;
        let r = karta(&mut |sklad| {
            let treba = s.velkost + REZERVA_B;
            let _ = std::fs::create_dir_all(sklad);
            if let Some(m) = volne(sklad)
                && m < treba
            {
                return Err(Chyba::Miesto { treba, volne: Some(m) });
            }
            uloz(sklad, s, &data, zabudni)?;
            ulozene = true;
            Ok(())
        });
        match r {
            Ok(()) if ulozene => {
                v.stiahnutych += 1;
                v.bajtov += s.velkost;
            }
            Ok(()) => {}
            // chyba na strane karty – ďalšie súbory by sa stiahli len na zahodenie (kontrola H7)
            Err(Chyba::Ina(t)) => {
                v.chyby.push(t);
                break;
            }
            Err(e) => return Err(e),
        }
    }
    // 3. úplná sada → nepoužívané médiá preč
    if v.chyby.is_empty() {
        let ponechat = zoznam.odtlacky();
        let mut zmazane = 0;
        karta(&mut |sklad| {
            let uplna = zoznam.subory.iter().all(|s| v_sklade(sklad, s));
            if uplna {
                zmazane = uprac(sklad, &ponechat).0;
            }
            Ok(())
        })?;
        v.zmazanych = zmazane;
    }
    Ok(v)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> PathBuf {
        let zaklad =
            if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() };
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let d = zaklad.join(format!("orchidea-a18-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn subor(cesta: &str, data: &[u8]) -> Subor {
        Subor { cesta: cesta.into(), velkost: data.len() as u64, odtlacok: odtlacok(data) }
    }

    #[test]
    fn a18_zoznam_tam_a_spat() {
        let z = Zoznam {
            subory: vec![
                subor("hevc/film1080.hevc", b"HEVC"),
                subor("zvuk/ODTLACKY.TXT", b"hudba.flac.zvuk 00"),
                subor("film/film_a6.mkv", b""),
            ],
        };
        let t = z.do_textu();
        assert!(t.starts_with("# ORCHIDEA – skúšobné médiá (A18)"));
        assert!(t.contains(&format!("hevc/film1080.hevc 4 {}\n", hex(&odtlacok(b"HEVC")))));
        assert_eq!(Zoznam::z_textu(&t).unwrap(), z);
        assert_eq!(z.spolu(), 22);
        assert_eq!(
            z.v_priecinku("hevc").map(|s| s.cesta.as_str()).collect::<Vec<_>>(),
            ["hevc/film1080.hevc"]
        );
        assert_eq!(z.v_priecinku("hev").count(), 0, "len celé meno priečinka");
        assert_eq!(z.odtlacky().len(), 3);
        let o = hex(&[0; 32]);
        assert!(Zoznam::z_textu(&format!("../x 1 {o}\n")).is_err(), "nebezpečná cesta");
        assert!(Zoznam::z_textu(&format!("a 1 {o}\na 2 {o}\n")).is_err(), "dvakrát");
        assert!(Zoznam::z_textu(&format!("a x {o}\n")).is_err(), "veľkosť");
        assert!(Zoznam::z_textu("a 1 abc\n").is_err(), "odtlačok");
        assert!(Zoznam::z_textu(&format!("a 1 {o} navyse\n")).is_err(), "riadok");
        assert!(Zoznam::z_textu(&format!("a {} {o}\n", NAJVIAC_SUBOR_B + 1)).is_err(), "príliš veľký");
        assert_eq!(Zoznam::z_textu("# len poznámka\n\n").unwrap(), Zoznam::default());
        // ten istý obsah pod dvoma menami – v sklade raz
        let dva = Zoznam { subory: vec![subor("a/x", b"1"), subor("b/y", b"1")] };
        assert_eq!(dva.odtlacky().len(), 1);
    }

    #[test]
    fn a18_zostavenie_zoznamu_z_priecinka() {
        let d = docasny("zostav");
        std::fs::create_dir_all(d.join("hevc")).unwrap();
        std::fs::create_dir_all(d.join("zvuk")).unwrap();
        std::fs::write(d.join("hevc").join("b.hevc"), b"BB").unwrap();
        std::fs::write(d.join("hevc").join("a.hevc"), b"A").unwrap();
        std::fs::write(d.join("zvuk").join("ODTLACKY.TXT"), b"x").unwrap();
        let z = zostav(&d).unwrap();
        assert_eq!(
            z.subory.iter().map(|s| s.cesta.as_str()).collect::<Vec<_>>(),
            ["hevc/a.hevc", "hevc/b.hevc", "zvuk/ODTLACKY.TXT"]
        );
        assert_eq!(z.subor("hevc/b.hevc").unwrap().odtlacok, odtlacok(b"BB"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Poradie hľadania: systém v pamäti (staršie balíky) → sklad na karte → nič.
    #[test]
    fn a18_hladanie_media_poradie() {
        let d = docasny("najdi");
        let (pamat, sklad) = (d.join("pamat"), d.join("sklad"));
        std::fs::create_dir_all(pamat.join("hevc")).unwrap();
        std::fs::create_dir_all(&sklad).unwrap();
        let s = subor("hevc/a.hevc", b"KARTA");
        let z = Zoznam { subory: vec![s.clone(), subor("hevc/b.hevc", b"B")] };
        assert_eq!(
            najdi("hevc/a.hevc", &pamat, Some(&z), Some(&sklad)),
            Najdene::Nie,
            "ešte nie je stiahnuté"
        );
        uloz(&sklad, &s, b"KARTA", &|_| {}).unwrap();
        assert_eq!(
            najdi("hevc/a.hevc", &pamat, Some(&z), Some(&sklad)),
            Najdene::VSklade(cesta_v_sklade(&sklad, &s.odtlacok), s.clone())
        );
        assert_eq!(najdi("hevc/a.hevc", &pamat, None, Some(&sklad)), Najdene::Nie, "bez zoznamu nič z karty");
        assert_eq!(najdi("hevc/a.hevc", &pamat, Some(&z), None), Najdene::Nie, "bez karty");
        // starší balík: médium v pamäti má prednosť
        std::fs::write(pamat.join("hevc").join("a.hevc"), b"PAMAT").unwrap();
        assert_eq!(
            najdi("hevc/a.hevc", &pamat, Some(&z), Some(&sklad)),
            Najdene::VPamati(pamat.join("hevc").join("a.hevc"))
        );
        assert_eq!(najdi("../a", &pamat, Some(&z), Some(&sklad)), Najdene::Nie);
        // súbor nesprávnej veľkosti v sklade sa nepočíta
        std::fs::write(cesta_v_sklade(&sklad, &z.subory[1].odtlacok), b"BBB").unwrap();
        assert_eq!(najdi("hevc/b.hevc", &pamat, Some(&z), Some(&sklad)), Najdene::Nie);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Sklad: zápis s overením, poškodený obsah sa odhalí pri čítaní, upratovanie nechá médiá zoznamu aj cudzie súbory.
    #[test]
    fn a18_sklad_zapis_overenie_upratovanie() {
        let sklad = docasny("sklad");
        let (a, b) = (subor("hevc/a.hevc", b"AAAA"), subor("zvuk/b.zvuk", b"BB"));
        assert!(matches!(uloz(&sklad, &a, b"AAAX", &|_| {}), Err(Chyba::Ina(_))), "zlé údaje sa neuložia");
        assert!(!v_sklade(&sklad, &a));
        uloz(&sklad, &a, b"AAAA", &|_| {}).unwrap();
        uloz(&sklad, &b, b"BB", &|_| {}).unwrap();
        assert!(v_sklade(&sklad, &a) && v_sklade(&sklad, &b));
        assert_eq!(citaj_overene(&sklad, &a).unwrap(), b"AAAA");
        // karta pokazila obsah (rovnaká veľkosť) → čítanie to odhalí
        std::fs::write(cesta_v_sklade(&sklad, &b.odtlacok), b"BX").unwrap();
        assert!(citaj_overene(&sklad, &b).unwrap_err().contains("nesedí"));
        // zvyšok prerušeného zápisu, cudzí súbor a starý súbor
        std::fs::write(sklad.join(format!("{}.novy", hex(&odtlacok(b"C")))), b"C").unwrap();
        std::fs::write(sklad.join("POZNAMKA.TXT"), b"vlastnik").unwrap();
        let stary = subor("hevc/stary.hevc", b"STARY");
        uloz(&sklad, &stary, b"STARY", &|_| {}).unwrap();
        let (n, bajty) = uprac(&sklad, &[a.odtlacok, b.odtlacok]);
        assert_eq!((n, bajty), (2, 6));
        assert!(v_sklade(&sklad, &a) && !v_sklade(&sklad, &stary));
        assert!(sklad.join("POZNAMKA.TXT").exists(), "cudzie súbory ostávajú");
        let _ = std::fs::remove_dir_all(&sklad);
    }

    /// Falošný zberač: médiá podľa odtlačku; `pokaz` pokazí jeden kus, `stary` odpovedá ako zberač pred A18.
    struct Zberac {
        media: Vec<Vec<u8>>,
        ziadosti: usize,
        pokaz: Option<usize>,
        stary: bool,
    }

    impl Zberac {
        fn odpovedz(&mut self, s: Sprava) -> Result<Vec<u8>, String> {
            self.ziadosti += 1;
            if self.stary {
                return Err(format!("zberač: {}", crate::zber::BEZ_ZNACKY));
            }
            assert_eq!(s.pole("ziadost"), Some(ZIADOST));
            assert_eq!(s.pole("id"), Some("krabicka"), "identita krabičky v každej žiadosti");
            let o = s.pole("odtlacok").unwrap();
            let od: usize = s.pole("od").unwrap().parse().unwrap();
            let kolko: usize = s.pole("kolko").unwrap().parse().unwrap();
            let d = self.media.iter().find(|d| hex(&odtlacok(d)) == o).ok_or("zberač: médium nie je")?;
            let mut kus = d[od..(od + kolko).min(d.len())].to_vec();
            if self.pokaz == Some(self.ziadosti) {
                kus[0] ^= 0xFF;
            }
            Ok(kus)
        }
    }

    #[test]
    fn a18_synchronizacia_kusy_chyby_a_upratanie() {
        let d = docasny("sync");
        let sklad = d.join(PRIECINOK_KARTY);
        let velky: Vec<u8> = (0..KUS_B * 2 + 5).map(|i| (i % 251) as u8).collect();
        let maly = b"maly subor".to_vec();
        let zoznam =
            Zoznam { subory: vec![subor("hevc/velky.hevc", &velky), subor("zvuk/maly.zvuk", &maly)] };
        let zaklad = Sprava::nova().s("id", "krabicka");
        // starý súbor v sklade (predošlá verzia) – zmaže sa až po úplnej sade
        let stary = subor("hevc/stary.hevc", b"STARY");
        uloz(&sklad, &stary, b"STARY", &|_| {}).unwrap();
        let mut karta = |f: &mut dyn FnMut(&Path) -> Result<(), Chyba>| f(&sklad);
        // 1. starší zberač: nič sa nestiahne, krabička médiá vynechá
        let mut z =
            Zberac { media: vec![velky.clone(), maly.clone()], ziadosti: 0, pokaz: None, stary: true };
        let r = synchronizuj(
            &mut |s| z.odpovedz(s),
            &zaklad,
            &zoznam,
            &mut karta,
            &|_| None,
            &|_| {},
            &mut || false,
        );
        assert_eq!(r, Err(Chyba::ZberacNepozna));
        assert!(v_sklade(&sklad, &stary), "bez úplnej sady sa nič nemaže");
        // 2. pokazený druhý kus veľkého súboru → ten sa zahodí, malý sa uloží, nič sa nemaže
        z.stary = false;
        z.pokaz = Some(z.ziadosti + 2);
        let v = synchronizuj(
            &mut |s| z.odpovedz(s),
            &zaklad,
            &zoznam,
            &mut karta,
            &|_| None,
            &|_| {},
            &mut || false,
        )
        .unwrap();
        assert_eq!((v.stiahnutych, v.chyby.len(), v.zmazanych), (1, 1, 0), "{v:?}");
        assert!(v.chyby[0].contains("BLAKE3"), "{v:?}");
        assert!(v.popis().contains("1 sa nestiahlo"), "{}", v.popis());
        assert!(!v_sklade(&sklad, &zoznam.subory[0]) && v_sklade(&sklad, &zoznam.subory[1]));
        assert!(v_sklade(&sklad, &stary));
        // 3. nabudúce: stiahne sa len chýbajúci (3 kusy), úplná sada → starý súbor zmazaný
        z.pokaz = None;
        let pred = z.ziadosti;
        let v = synchronizuj(
            &mut |s| z.odpovedz(s),
            &zaklad,
            &zoznam,
            &mut karta,
            &|_| None,
            &|_| {},
            &mut || false,
        )
        .unwrap();
        assert_eq!(z.ziadosti - pred, 3);
        assert_eq!((v.stiahnutych, v.bajtov, v.uz_boli, v.zmazanych), (1, velky.len() as u64, 1, 1));
        assert_eq!(v.popis(), "médiá (A18): 1 súbor, 2,0 MB stiahnutých, 1 už na karte, 1 starých zmazaných");
        assert_eq!(citaj_overene(&sklad, &zoznam.subory[0]).unwrap(), velky);
        assert!(!v_sklade(&sklad, &stary));
        // 4. všetko na karte – žiadna žiadosť
        let pred = z.ziadosti;
        let v = synchronizuj(
            &mut |s| z.odpovedz(s),
            &zaklad,
            &zoznam,
            &mut karta,
            &|_| None,
            &|_| {},
            &mut || false,
        )
        .unwrap();
        assert_eq!(z.ziadosti, pred);
        assert_eq!(v.popis(), "médiá (A18): všetky na karte (2 súbory)");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a18_miesto_a_prerusenie() {
        let d = docasny("miesto");
        let sklad = d.join(PRIECINOK_KARTY);
        let data = b"MEDIUM".to_vec();
        let zoznam = Zoznam { subory: vec![subor("film/film_a6.mkv", &data)] };
        let zaklad = Sprava::nova().s("id", "krabicka");
        let mut z = Zberac { media: vec![data.clone()], ziadosti: 0, pokaz: None, stary: false };
        let mut karta = |f: &mut dyn FnMut(&Path) -> Result<(), Chyba>| f(&sklad);
        // plný oddiel: nič sa nezapíše ani nestiahne (miesto sa overí pred sťahovaním – kontrola H7)
        let r = synchronizuj(
            &mut |s| z.odpovedz(s),
            &zaklad,
            &zoznam,
            &mut karta,
            &|_| Some(REZERVA_B),
            &|_| {},
            &mut || false,
        );
        assert!(matches!(r, Err(Chyba::Miesto { volne: Some(_), .. })), "{r:?}");
        assert!(!v_sklade(&sklad, &zoznam.subory[0]));
        assert_eq!(z.ziadosti, 0, "pri plnom oddiele sa nič nesťahuje");
        assert!(Chyba::Miesto { treba: 3 << 20, volne: Some(1 << 20) }.to_string().contains("treba 3.0 MB"));
        // aktualizácia začala → prerušené pred prvým kusom
        let pred = z.ziadosti;
        let r = synchronizuj(
            &mut |s| z.odpovedz(s),
            &zaklad,
            &zoznam,
            &mut karta,
            &|_| None,
            &|_| {},
            &mut || true,
        );
        assert_eq!(r, Err(Chyba::Prerusene));
        assert_eq!(z.ziadosti, pred);
        // pripojenie karty zlyhalo → chyba sa vráti, nič sa nesťahuje
        let mut bez_karty = |_: &mut dyn FnMut(&Path) -> Result<(), Chyba>| {
            Err(Chyba::Ina("2. oddiel sa nedá pripojiť".into()))
        };
        let r = synchronizuj(
            &mut |s| z.odpovedz(s),
            &zaklad,
            &zoznam,
            &mut bez_karty,
            &|_| None,
            &|_| {},
            &mut || false,
        );
        assert_eq!(r, Err(Chyba::Ina("2. oddiel sa nedá pripojiť".into())));
        assert_eq!(z.ziadosti, pred);
        let _ = std::fs::remove_dir_all(&d);
    }
}
