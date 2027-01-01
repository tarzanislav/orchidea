//! Aktualizácia po sieti (F4a, R264): balík súborov s odtlačkami BLAKE3, ktorý zberač meraní rozošle
//! krabičkám ORCHIDEA OS. Spoločné pre zberač (ponúka a posiela), krabičku (sťahuje, overuje, štartuje) aj
//! nástroj CI, ktorý balík zostaví (`orchidea-zberac --balik`).
//!
//! Vlastník 27. 11. 2026: „chcem túto fázu urýchliť, aby som nemusel stále napaľovať SD karty“.
//!
//! **Popis balíka** (`popis.txt`, UTF-8, riadky `kľúč=hodnota`):
//!
//! ```text
//! druh=klic
//! arch=aarch64
//! verzia=f11cab9
//! cas=1795812345
//! subor=init 4012345 <64 šestnástkových znakov BLAKE3>
//! subor=usr/bin/hevc_meranie 1234567 <BLAKE3>
//! ```
//!
//! `cas` je čas zostavenia (sekundy od 1970, čas commitu) – krabička ani zberač nikdy neprejdú na starší balík.
//! Cesty sú relatívne, len písmená, číslice a `._-/`, bez `..` – zberač z priečinka balíka nič iné nepošle
//! a krabička nič iné nezapíše.

use crate::podpis_balika;
use orchidea_kryptografia::dvojpodpis::VerejneKluce;
use std::path::Path;

/// Meno popisu v priečinku balíka.
pub const POPIS: &str = "popis.txt";
/// Najväčší kus súboru v jednej odpovedi zberača.
pub const KUS_B: usize = 1 << 20;
/// Najväčší celý balík (súčet súborov) – ochrana pamäte krabičky (RPi 3 B+ má 1 GB).
pub const NAJVIAC_BALIK_B: u64 = 96 << 20;

/// Jeden súbor balíka.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subor {
    /// Relatívna cesta v systéme (`init` = program KLÍČ, inak napr. `usr/bin/hevc_meranie`).
    pub cesta: String,
    pub velkost: u64,
    pub odtlacok: [u8; 32],
}

/// Balík aktualizácie.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Balik {
    /// `klic` (systém v pamäti krabičky) alebo `zberac` (program zberača).
    pub druh: String,
    /// Procesor a systém (`aarch64`, `windows-x86_64`).
    pub arch: String,
    /// Krátky odtlačok commitu (7 znakov).
    pub verzia: String,
    /// Čas zostavenia v sekundách od 1970 (0 = neznámy).
    pub cas: u64,
    pub subory: Vec<Subor>,
}

/// Odtlačok BLAKE3 (vlastná implementácia ORCHIDEE, overená vektormi normy).
pub fn odtlacok(data: &[u8]) -> [u8; 32] {
    orchidea_jadro::odtlacok::Odtlacok::z(data).0
}

/// 32 bajtov ako 64 šestnástkových znakov.
pub fn hex(b: &[u8; 32]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// 64 šestnástkových znakov na 32 bajtov.
pub fn z_hex(t: &str) -> Option<[u8; 32]> {
    crate::zber::kluc_z_textu(t)
}

/// Je cesta bezpečná (relatívna, bez `..`, len povolené znaky)?
pub fn bezpecna_cesta(c: &str) -> bool {
    !c.is_empty()
        && c.len() <= 200
        && !c.starts_with('/')
        && !c.ends_with('/')
        && c.split('/').all(|k| !k.is_empty() && k != "." && k != "..")
        && c.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
}

/// Je text verzie platný (písmená, číslice, najviac 40 znakov)?
pub fn platna_verzia(v: &str) -> bool {
    !v.is_empty() && v.len() <= 40 && v.bytes().all(|b| b.is_ascii_alphanumeric())
}

impl Balik {
    /// Popis ako text (`popis.txt`).
    pub fn do_textu(&self) -> String {
        let mut t = format!(
            "# ORCHIDEA – balík aktualizácie (R264)\ndruh={}\narch={}\nverzia={}\ncas={}\n",
            self.druh, self.arch, self.verzia, self.cas
        );
        for s in &self.subory {
            t += &format!("subor={} {} {}\n", s.cesta, s.velkost, hex(&s.odtlacok));
        }
        t
    }

    /// Načíta popis; odmietne neplatné cesty, verzie, duplicitné súbory a príliš veľký balík.
    pub fn z_textu(t: &str) -> Result<Balik, String> {
        let mut b = Balik::default();
        for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
            let (k, h) = r.split_once('=').ok_or_else(|| format!("riadok bez „=“: {r}"))?;
            match k {
                "druh" => b.druh = h.to_string(),
                "arch" => b.arch = h.to_string(),
                "verzia" => b.verzia = h.to_string(),
                "cas" => b.cas = h.parse().map_err(|_| format!("neplatný čas: {h}"))?,
                "subor" => {
                    let p: Vec<&str> = h.split(' ').collect();
                    let [cesta, velkost, odtlacok] = p[..] else {
                        return Err(format!("neplatný súbor: {h}"));
                    };
                    if !bezpecna_cesta(cesta) {
                        return Err(format!("nebezpečná cesta: {cesta}"));
                    }
                    if b.subory.iter().any(|s| s.cesta == cesta) {
                        return Err(format!("súbor dvakrát: {cesta}"));
                    }
                    b.subory.push(Subor {
                        cesta: cesta.to_string(),
                        velkost: velkost.parse().map_err(|_| format!("neplatná veľkosť: {velkost}"))?,
                        odtlacok: z_hex(odtlacok).ok_or_else(|| format!("neplatný odtlačok: {odtlacok}"))?,
                    });
                }
                // neznáme polia (novšie verzie) sa preskočia
                _ => {}
            }
        }
        if b.druh.is_empty() || b.arch.is_empty() || !platna_verzia(&b.verzia) {
            return Err("popis bez druhu, procesora alebo platnej verzie".into());
        }
        if b.subory.is_empty() {
            return Err("balík bez súborov".into());
        }
        if b.spolu() > NAJVIAC_BALIK_B {
            return Err(format!("balík je príliš veľký ({} MB)", b.spolu() >> 20));
        }
        Ok(b)
    }

    /// Súčet veľkostí súborov.
    pub fn spolu(&self) -> u64 {
        self.subory.iter().map(|s| s.velkost).fold(0, u64::saturating_add)
    }

    /// Súbor balíka podľa cesty.
    pub fn subor(&self, cesta: &str) -> Option<&Subor> {
        self.subory.iter().find(|s| s.cesta == cesta)
    }

    /// Je tento balík novší ako zostavenie s časom `cas` a verziou `verzia`? Iná verzia a (ak sú oba časy
    /// známe) neskorší čas. Rovnaká verzia nikdy nie je novšia.
    pub fn novsi_ako(&self, verzia: &str, cas: u64) -> bool {
        self.verzia != verzia && (cas == 0 || self.cas == 0 || self.cas > cas)
    }
}

/// Zostaví balík zo všetkých súborov v priečinku `koren` (okrem popisu a jeho podpisu) a zapíše `popis.txt` (nástroj CI).
pub fn zbal_priecinok(
    koren: &Path,
    druh: &str,
    arch: &str,
    verzia: &str,
    cas: u64,
) -> std::io::Result<Balik> {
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
    cesty.retain(|c| c != POPIS && c != podpis_balika::SUBOR);
    cesty.sort();
    let mut b =
        Balik { druh: druh.into(), arch: arch.into(), verzia: verzia.into(), cas, subory: Vec::new() };
    for c in cesty {
        if !bezpecna_cesta(&c) {
            return Err(std::io::Error::other(format!("nebezpečná cesta v balíku: {c}")));
        }
        let data = std::fs::read(koren.join(&c))?;
        b.subory.push(Subor { cesta: c, velkost: data.len() as u64, odtlacok: odtlacok(&data) });
    }
    // overí, že popis prejde vlastnou kontrolou (rovnakou, akú urobí zberač aj krabička)
    let text = b.do_textu();
    Balik::z_textu(&text).map_err(std::io::Error::other)?;
    std::fs::write(koren.join(POPIS), text)?;
    Ok(b)
}

/// Stiahnutý balík: popis, jeho presný text a obsah súborov v poradí popisu (všetko overené).
#[derive(Debug, Clone)]
pub struct Stiahnuty {
    pub balik: Balik,
    pub popis: Vec<u8>,
    pub subory: Vec<Vec<u8>>,
}

/// Prečo sa balík od zberača neprijal (H505).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chyba {
    /// Balík nemá podpis – vlastník ho ešte nepodpísal, alebo zberač podpisy nepozná.
    BezPodpisu,
    /// Podpis neplatí, alebo je podpísaný balík iný či starší. Opakovať sťahovanie nemá zmysel.
    Odmietnuty(String),
    /// Spojenie, poškodený prenos a podobne – neskôr sa skúsi znova.
    Ina(String),
}

impl From<String> for Chyba {
    fn from(e: String) -> Chyba {
        Chyba::Ina(e)
    }
}

impl std::fmt::Display for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Chyba::BezPodpisu => f.write_str(podpis_balika::CHYBA_BEZ_PODPISU),
            Chyba::Odmietnuty(e) | Chyba::Ina(e) => f.write_str(e),
        }
    }
}

/// Žiadosť o balík `druh` vo verzii `nova`: `ziadaj` pošle správu (polia `zaklad` – identita krabičky – plus žiadosť)
/// a vráti bajty odpovede.
#[allow(missing_debug_implementations)] // nesie funkciu volajúceho
pub struct Ziadost<'a> {
    pub ziadaj: &'a mut dyn FnMut(crate::zber::Sprava) -> Result<Vec<u8>, String>,
    pub zaklad: &'a crate::zber::Sprava,
    pub druh: &'a str,
    pub arch: &'a str,
    pub nova: &'a str,
    /// Verejné kľúče, ktorými musí byť popis podpísaný (program: [`crate::kanal::VEREJNY_KLUC`]).
    pub kluce: &'a VerejneKluce<'a>,
    /// Zariadenie už podpis vyžaduje ([`podpis_balika::Stav::povinny`]).
    pub povinny: bool,
}

/// Stiahne celý balík. Najprv popis a podpis ([`stiahni_popis`]), potom o ňom rozhodne `prijmi` (vek balíka) a až potom
/// sa sťahujú súbory. Každý súbor sa skladá po kusoch [`KUS_B`] a overí sa veľkosť aj odtlačok BLAKE3; čokoľvek nesedí →
/// chyba (nič sa nepoužije). `priebeh` dostane (stiahnuté, spolu). Druhá hodnota je dôvod, prečo podpis neplatí
/// (`None` = platí).
pub fn stiahni(
    z: &mut Ziadost<'_>,
    prijmi: &mut dyn FnMut(&Balik) -> Result<(), String>,
    priebeh: &mut dyn FnMut(u64, u64),
) -> Result<(Stiahnuty, Option<String>), Chyba> {
    let (p, popis) = stiahni_popis(z)?;
    let b = p.balik;
    prijmi(&b).map_err(Chyba::Odmietnuty)?;
    let subory = stiahni_subory(z.ziadaj, z.zaklad, &b, &b.subory, priebeh)?;
    Ok((Stiahnuty { balik: b, popis, subory }, p.bez_podpisu))
}

/// Len popis balíka a jeho presný text, **s posúdeným podpisom vydavateľa** (H505, [`podpis_balika::posud`]), druhom,
/// procesorom a verziou. H33: krabička najprv porovná popis s kartou a stiahne len súbory, ktoré potrebuje.
pub fn stiahni_popis(z: &mut Ziadost<'_>) -> Result<(podpis_balika::Posudeny, Vec<u8>), Chyba> {
    let ziadost = |co: &str| z.zaklad.clone().s("ziadost", co).s("druh", z.druh).s("nova", z.nova);
    let popis = (z.ziadaj)(ziadost("popis"))?;
    let kus = ziadost("kus").s("subor", podpis_balika::SUBOR).s("od", "0").s("kolko", &KUS_B.to_string());
    let podpis = match (z.ziadaj)(kus) {
        Ok(p) => Some(p),
        // zberač podpis nemá, alebo (spred H505) pozná len súbory z popisu
        Err(e) if e.contains(NIE_JE_V_BALIKU) => None,
        Err(e) => return Err(Chyba::Ina(e)),
    };
    let p = podpis_balika::posud(&popis, podpis.as_deref(), z.povinny, z.kluce, z.druh, z.arch)?;
    if p.balik.verzia != z.nova {
        return Err(Chyba::Ina(format!(
            "zberač poslal inú verziu ({}, čakal som {})",
            p.balik.verzia, z.nova
        )));
    }
    Ok((p, popis))
}

/// Koniec odpovede zberača na kus súboru, ktorý v popise balíka nie je (od R264 rovnaký).
pub const NIE_JE_V_BALIKU: &str = "nie je v balíku";

/// Stiahne vybrané súbory `subory` balíka `b` (každý musí byť v popise) po kusoch [`KUS_B`]; overí veľkosť aj
/// odtlačok BLAKE3. Vráti obsahy v poradí `subory`.
pub fn stiahni_subory(
    ziadaj: &mut dyn FnMut(crate::zber::Sprava) -> Result<Vec<u8>, String>,
    zaklad: &crate::zber::Sprava,
    b: &Balik,
    subory: &[Subor],
    priebeh: &mut dyn FnMut(u64, u64),
) -> Result<Vec<Vec<u8>>, String> {
    let ziadost = |co: &str| zaklad.clone().s("ziadost", co).s("druh", &b.druh).s("nova", &b.verzia);
    let spolu = subory.iter().map(|s| s.velkost).fold(0, u64::saturating_add);
    let mut hotovo = 0u64;
    let mut vysledok = Vec::with_capacity(subory.len());
    for s in subory {
        if b.subor(&s.cesta) != Some(s) {
            return Err(format!("{}: nie je v popise balíka", s.cesta));
        }
        let mut d: Vec<u8> = Vec::with_capacity(s.velkost as usize);
        while (d.len() as u64) < s.velkost {
            let kus = ziadaj(
                ziadost("kus")
                    .s("subor", &s.cesta)
                    .s("od", &d.len().to_string())
                    .s("kolko", &KUS_B.to_string()),
            )?;
            if kus.is_empty() || kus.len() > KUS_B || d.len() as u64 + kus.len() as u64 > s.velkost {
                return Err(format!("{}: kus nesprávnej dĺžky ({} B)", s.cesta, kus.len()));
            }
            hotovo += kus.len() as u64;
            d.extend_from_slice(&kus);
            priebeh(hotovo, spolu);
        }
        if odtlacok(&d) != s.odtlacok {
            return Err(format!("{}: odtlačok BLAKE3 nesedí s popisom", s.cesta));
        }
        vysledok.push(d);
    }
    Ok(vysledok)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_kryptografia::dvojpodpis::{SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce};

    /// Podpis popisu verejným skúšobným kľúčom.
    fn podpisane(popis: &str) -> Vec<u8> {
        let t = TajneKluce::z_nahody(&SKUSOBNE_SEMENO);
        t.podpis(podpis_balika::KONTEXT, popis.as_bytes(), &[0; 16]).unwrap().into_bytes()
    }

    /// H505: balík sa posúdi pred sťahovaním súborov – nepodpísaný ani starší nestiahne ani jeden kus.
    #[test]
    fn h505_odmietnuty_balik_nic_nestiahne() {
        let d = b"KLIC";
        let b = Balik {
            druh: "klic".into(),
            arch: "aarch64".into(),
            verzia: "abc1234".into(),
            cas: 9,
            subory: vec![Subor { cesta: "init".into(), velkost: 4, odtlacok: odtlacok(d) }],
        };
        let popis = b.do_textu();
        let podpis = podpisane(&popis);
        type Vek<'a> = &'a mut dyn FnMut(&Balik) -> Result<(), String>;
        let skus = |povinny: bool, podpis: Option<&[u8]>, vek: Vek<'_>| {
            let mut kusov = 0;
            let r = stiahni(
                &mut Ziadost {
                    ziadaj: &mut |s| match (s.pole("ziadost"), s.pole("subor")) {
                        (Some("popis"), _) => Ok(popis.clone().into_bytes()),
                        (_, Some(podpis_balika::SUBOR)) => {
                            podpis.map(<[u8]>::to_vec).ok_or("súbor popis.podpis nie je v balíku".into())
                        }
                        _ => {
                            kusov += 1;
                            Ok(d.to_vec())
                        }
                    },
                    zaklad: &crate::zber::Sprava::nova(),
                    druh: "klic",
                    arch: "aarch64",
                    nova: "abc1234",
                    kluce: &SKUSOBNE_KLUCE,
                    povinny,
                },
                vek,
                &mut |_, _| {},
            );
            (r, kusov)
        };
        let (r, kusov) = skus(true, Some(&podpis), &mut |_| Ok(()));
        let (st, bez) = r.unwrap();
        assert_eq!((st.subory, bez, kusov), (vec![d.to_vec()], None, 1));
        // zariadenie, ktoré podpis ešte nevyžaduje, balík prijme a vie prečo bez podpisu
        let (r, kusov) = skus(false, None, &mut |_| Ok(()));
        assert_eq!((r.unwrap().1.as_deref(), kusov), (Some(podpis_balika::CHYBA_BEZ_PODPISU), 1));
        let (r, kusov) = skus(true, None, &mut |_| panic!("vek sa bez podpisu neposudzuje"));
        assert_eq!((r.unwrap_err(), kusov), (Chyba::BezPodpisu, 0));
        let (r, kusov) = skus(true, Some(&podpis[..100]), &mut |_| panic!("vek sa bez podpisu neposudzuje"));
        assert!(matches!(r, Err(Chyba::Odmietnuty(_))) && kusov == 0);
        let (r, kusov) = skus(true, Some(&podpis), &mut |b| podpis_balika::over_vek(b, 0, 10));
        assert!(matches!(r, Err(Chyba::Odmietnuty(e)) if e.contains("staršia")) && kusov == 0);
    }

    #[test]
    fn popis_tam_a_spat() {
        let b = Balik {
            druh: "klic".into(),
            arch: "aarch64".into(),
            verzia: "f11cab9".into(),
            cas: 1_795_812_345,
            subory: vec![
                Subor { cesta: "init".into(), velkost: 3, odtlacok: odtlacok(b"abc") },
                Subor { cesta: "usr/bin/hevc_meranie".into(), velkost: 0, odtlacok: odtlacok(b"") },
            ],
        };
        assert_eq!(Balik::z_textu(&b.do_textu()).unwrap(), b);
        assert_eq!(b.spolu(), 3);
        assert!(b.novsi_ako("abc1234", 1_795_812_000));
        assert!(!b.novsi_ako("f11cab9", 0), "rovnaká verzia nie je novšia");
        assert!(!b.novsi_ako("abc1234", 1_795_812_999), "starší balík sa nikdy nenainštaluje");
        assert!(b.novsi_ako("vyvojova", 0), "vývojové zostavenie bez času");
    }

    /// BLAKE3 prázdneho vstupu podľa normy (oficiálny vektor).
    #[test]
    fn odtlacok_blake3_norma() {
        assert_eq!(hex(&odtlacok(b"")), "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262");
    }

    #[test]
    fn nebezpecne_cesty_a_popisy() {
        for c in ["../init", "/init", "usr/../../etc", "usr//bin", "usr/bin/", "a b", "init\0", "", "."] {
            assert!(!bezpecna_cesta(c), "{c:?}");
        }
        for c in ["init", "usr/bin/hevc_meranie", "usr/share/orchidea/hevc/film1080_tazky.hevc"] {
            assert!(bezpecna_cesta(c), "{c:?}");
        }
        let o = hex(&[0; 32]);
        assert!(Balik::z_textu(&format!("druh=klic\narch=aarch64\nverzia=abc\nsubor=../x 1 {o}\n")).is_err());
        assert!(Balik::z_textu(&format!("druh=klic\narch=aarch64\nverzia=a b\nsubor=x 1 {o}\n")).is_err());
        assert!(Balik::z_textu("druh=klic\narch=aarch64\nverzia=abc\n").is_err(), "bez súborov");
        let dvakrat = format!("druh=klic\narch=aarch64\nverzia=abc\nsubor=x 1 {o}\nsubor=x 2 {o}\n");
        assert!(Balik::z_textu(&dvakrat).is_err());
        let velky = format!("druh=klic\narch=aarch64\nverzia=abc\nsubor=x {} {o}\n", NAJVIAC_BALIK_B + 1);
        assert!(Balik::z_textu(&velky).is_err());
    }

    /// H33: popis zvlášť a potom len vybrané súbory; súbor mimo popisu, cudzí balík a pokazený kus sa odmietnu.
    #[test]
    fn h33_popis_a_vybrane_subory() {
        let data: [&[u8]; 3] = [b"JADRO", b"DTB", b"INITRAMFS"];
        let b = Balik {
            druh: "zavadzanie".into(),
            arch: "aarch64".into(),
            verzia: "abc1234".into(),
            cas: 9,
            subory: ["kernel8.img", "bcm2711-rpi-400.dtb", "initramfs8.cpio.gz"]
                .iter()
                .zip(data)
                .map(|(c, d)| Subor { cesta: c.to_string(), velkost: d.len() as u64, odtlacok: odtlacok(d) })
                .collect(),
        };
        let popis = b.do_textu();
        let podpis = std::cell::RefCell::new(Ok(podpisane(&popis)));
        let mut ziadosti = Vec::new();
        let pokaz = std::cell::Cell::new(false);
        let mut ziadaj = |s: crate::zber::Sprava| -> Result<Vec<u8>, String> {
            ziadosti.push(format!("{}:{}", s.pole("ziadost").unwrap_or(""), s.pole("subor").unwrap_or("")));
            assert_eq!(s.pole("nova"), Some("abc1234"));
            match s.pole("ziadost") {
                Some("popis") => Ok(popis.clone().into_bytes()),
                Some("kus") if s.pole("subor") == Some(podpis_balika::SUBOR) => podpis.borrow().clone(),
                Some("kus") => {
                    assert_eq!(s.pole("druh"), Some("zavadzanie"), "kus z balíka podľa popisu");
                    let i = b.subory.iter().position(|x| Some(x.cesta.as_str()) == s.pole("subor")).unwrap();
                    let mut d = data[i].to_vec();
                    if pokaz.get() {
                        d[0] ^= 1;
                    }
                    Ok(d)
                }
                _ => Err("?".into()),
            }
        };
        let zaklad = crate::zber::Sprava::nova().s("arch", "aarch64");
        let mut popis_druhu = |druh: &str| {
            stiahni_popis(&mut Ziadost {
                ziadaj: &mut ziadaj,
                zaklad: &zaklad,
                druh,
                arch: "aarch64",
                nova: "abc1234",
                kluce: &SKUSOBNE_KLUCE,
                povinny: true,
            })
        };
        let (p, text) = popis_druhu("zavadzanie").unwrap();
        assert_eq!((p.balik.clone(), text), (b.clone(), popis.clone().into_bytes()));
        assert_eq!(p.bez_podpisu, None);
        let p = p.balik;
        assert!(matches!(popis_druhu("klic"), Err(Chyba::Odmietnuty(_))), "iný druh");
        // H505: bez podpisu, zlý podpis, výpadok spojenia
        *podpis.borrow_mut() = Err("súbor popis.podpis nie je v balíku".into());
        assert_eq!(popis_druhu("zavadzanie"), Err(Chyba::BezPodpisu));
        *podpis.borrow_mut() = Ok(podpisane(&popis.replace("cas=9", "cas=8")));
        assert!(matches!(popis_druhu("zavadzanie"), Err(Chyba::Odmietnuty(_))), "podpis iného balíka");
        *podpis.borrow_mut() = Err("odpoveď: os error 104)".into());
        assert!(matches!(popis_druhu("zavadzanie"), Err(Chyba::Ina(_))), "spojenie sa skúsi znova");
        let vyber = [p.subory[0].clone(), p.subory[1].clone()];
        let d = stiahni_subory(&mut ziadaj, &zaklad, &p, &vyber, &mut |_, _| {}).unwrap();
        assert_eq!(d, [b"JADRO".to_vec(), b"DTB".to_vec()]);
        let cudzi = Subor { cesta: "kernel8.img".into(), velkost: 5, odtlacok: odtlacok(b"INY!!") };
        assert!(stiahni_subory(&mut ziadaj, &zaklad, &p, &[cudzi], &mut |_, _| {}).is_err(), "mimo popisu");
        pokaz.set(true);
        assert!(stiahni_subory(&mut ziadaj, &zaklad, &p, &vyber, &mut |_, _| {}).is_err(), "pokazený kus");
        assert!(!ziadosti.iter().any(|z| z == "kus:initramfs8.cpio.gz"), "nevybraný súbor sa nesťahuje");
    }

    #[test]
    fn zbalenie_priecinka() {
        let zaklad =
            if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() };
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let d = zaklad.join(format!("orchidea-balik-{n}"));
        std::fs::create_dir_all(d.join("usr").join("bin")).unwrap();
        std::fs::write(d.join("init"), b"KLIC").unwrap();
        std::fs::write(d.join("usr").join("bin").join("hevc_meranie"), b"HEVC").unwrap();
        let b = zbal_priecinok(&d, "klic", "aarch64", "abc1234", 7).unwrap();
        let precitany = Balik::z_textu(&std::fs::read_to_string(d.join(POPIS)).unwrap()).unwrap();
        assert_eq!(precitany, b);
        assert_eq!(
            b.subory.iter().map(|s| s.cesta.as_str()).collect::<Vec<_>>(),
            ["init", "usr/bin/hevc_meranie"]
        );
        assert_eq!(b.subor("init").unwrap().odtlacok, odtlacok(b"KLIC"));
        // opakované zbalenie popis nezahrnie
        assert_eq!(zbal_priecinok(&d, "klic", "aarch64", "abc1234", 7).unwrap(), b);
        let _ = std::fs::remove_dir_all(&d);
    }
}
