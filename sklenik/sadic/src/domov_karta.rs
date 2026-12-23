//! **H165 (9. 12. 2026) – meno a ikona dlaždíc S2 a S3 z priečinka meraní na kartu** (vlastník 9. 12. 15:56: „pri
//! zostavovaní img nech si ikony a názvy S2 a S3 berú odtiaľ“).
//!
//! Vlastník nastavuje meno a ikonu raz pre všetky krabičky v priečinku meraní na PC (`ZBER_MERANI\_domov\S3\`,
//! `\S2\` – `APLIKACIA.TXT` s riadkom `meno=…` a obrázok); zberač ich dopravuje krabičkám (H162). Zapisovač leží
//! v tom istom priečinku (vedľa `orchidea-zberac.exe`) a pri **každej úprave karty ORCHIDEA OS** zapíše ten istý
//! balík do pamäte `DOMOV/` na karte, ktorú číta KLÍČ ([`sklenik_korene::domov::citaj_pamat`]). Krabička s novou
//! kartou má meno a ikonu hneď pri prvom štarte aj bez siete; pri prvom kontakte so zberačom je odtlačok rovnaký.
//!
//! | cesta Zapisovača | kam na kartu |
//! |---|---|
//! | zápis obrazu ORCHIDEA OS (okno „Zapísať“, `sadic zapis`, rozšírené „Napáliť“) | čerstvý 2. oddiel: `ORCHIDEA/NASTAVENIA/DOMOV/zberac-1` tým istým zápisom ako `HYBRID/`, pred záznamom v tabuľke oddielov |
//! | „Pripraviť hybrid“ | 2. oddiel s hybridom (písmeno disku) |
//! | karta „Nastavenie krabičky“ – zápis na kartu | 2. oddiel tej istej karty (číslo disku), bez neho `DOMOV\` na 1. oddiele |
//!
//! - `_domov` sa hľadá v priečinku meraní: vedľa Zapisovača, **H389:** inak v priečinku zberača meraní (príkaz Po
//!   spustení, `priecinok=` zberača – [`crate::pribalenie::najdi_priecinok_merani`]); nie je → nič sa nezapíše
//!   (riadok „z priečinka meraní nie“). Výber súborov, limity a pravidlo ikony sú v KORENIACH
//!   ([`sklenik_korene::domov::zo_priecinka`]) – rovnaký balík a odtlačok ako zo zberača, nič vlastné.
//! - Na karte je už rovnaký odtlačok → nič sa nezapisuje. Prázdny `_domov` („nič“) → prázdny balík, ako zo zberača
//!   (meno z karty `S3/APLIKACIA.TXT` ostáva – KLÍČ ho pri „nič“ použije; nič sa nemaže).
//! - V priečinku meraní sa nič nemení ani nemaže (len čítanie).
//! - **Súkromie:** do okna, výstupu a `zapisane.txt` len áno/nie, rozmer ikony a odtlačok 8 znakov; `Debug` bez
//!   obsahu.

use std::path::{Path, PathBuf};

use sklenik_korene::domov as kd;

/// Začiatok riadka do okna a `zapisane.txt`.
pub const ZACIATOK: &str = "meno a ikona S2/S3: z priečinka meraní";

/// Balík `_domov` z priečinka meraní. `Debug` bez obsahu.
#[derive(Clone, PartialEq, Eq)]
pub struct DomovZPc {
    pub balik: kd::Balik,
    pub odtlacok: String,
    /// riadok bez mien a obsahu ([`kd::ZPriecinka::popis`])
    pub popis_balika: String,
}

impl std::fmt::Debug for DomovZPc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DomovZPc({:?}, odtlačok {})", self.balik, kd::kratky(&self.odtlacok))
    }
}

impl DomovZPc {
    /// Balík z priečinka `_domov` v `adresar` (len čítanie); priečinok nie je → `None` (nič sa nezapisuje). **H339:**
    /// bez `_domov` aj priečinok [`PRIECINOK_BEZ_PODCIARKNIKA`] – Zapisovač s ním v ZIP mimo priečinka meraní.
    pub fn z_adresara(adresar: &Path) -> Option<DomovZPc> {
        let domov = kd::priecinok_domova(adresar).or_else(|| priecinok_bez_podciarknika(adresar))?;
        let z = kd::zo_priecinka_domova(&domov);
        Some(DomovZPc { odtlacok: z.balik.odtlacok(), popis_balika: z.popis(), balik: z.balik })
    }

    /// Balík z priečinka `_domov` priečinka meraní – **H389:** vedľa Zapisovača, inak podľa zberača meraní
    /// ([`crate::pribalenie::priecinok_merani`] – príkaz Po spustení, `priecinok=` zberača); len čítanie.
    pub fn vedla_programu() -> Option<DomovZPc> {
        DomovZPc::z_adresara(&crate::pribalenie::priecinok_merani()?)
    }

    /// „meno a ikona S2/S3: z priečinka meraní áno – <popis balíka> · odtlačok 1a2b3c4d“ (bez mien a obsahu).
    pub fn popis(&self) -> String {
        format!("{ZACIATOK} áno – {} · odtlačok {}", self.popis_balika, kd::kratky(&self.odtlacok))
    }

    /// **Súbory pamäte pre čerstvý 2. oddiel** (cesta s `/`, obsah): presne to, čo [`kd::zapis_pamat`] zapíše do
    /// prázdneho priečinka pamäte ([`kd::subory_novej_pamate`] – bez dočasného priečinka, aj vo WebAssembly); formát
    /// slotov tak určujú len KORENE.
    pub fn subory_na_novy_oddiel(&self) -> std::io::Result<Vec<crate::zip::SuborZPamate>> {
        let mut v: Vec<_> = kd::subory_novej_pamate(&self.balik)
            .into_iter()
            .map(|(meno, obsah)| (format!("{}/{meno}", kd::PAMAT_NA_KARTE.trim_end_matches('/')), obsah))
            .collect();
        v.sort();
        Ok(v)
    }
}

/// **H339:** druhé meno priečinka vedľa Zapisovača (bez podčiarknika – vlastník ho pribalí kamarátovi do ZIP so
/// Zapisovačom; `_domov` má prednosť).
pub const PRIECINOK_BEZ_PODCIARKNIKA: &str = "domov";

/// Priečinok [`PRIECINOK_BEZ_PODCIARKNIKA`] v `adresar` (bez ohľadu na veľkosť písmen, nie skrytý).
fn priecinok_bez_podciarknika(adresar: &Path) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(adresar)
        .ok()?
        .flatten()
        .filter(|e| {
            e.file_name().to_string_lossy().eq_ignore_ascii_case(PRIECINOK_BEZ_PODCIARKNIKA)
                && e.file_type().is_ok_and(|t| t.is_dir())
        })
        .map(|e| e.path())
        .collect();
    v.sort();
    v.into_iter().next()
}

/// Riadok, keď vedľa Zapisovača nie je priečinok `_domov`.
pub fn bez_priecinka() -> String {
    format!("{ZACIATOK} nie (vedľa Zapisovača nie je priečinok {})", kd::PRIECINOK)
}

/// Súbory pamäte pre zápis obrazu (prázdne bez `_domov`); chyba prípravy = text pre [`riadok_zapisu_obrazu`].
pub fn subory_pre_obraz(d: Option<&DomovZPc>) -> Result<Vec<crate::zip::SuborZPamate>, String> {
    match d {
        Some(d) => d.subory_na_novy_oddiel().map_err(|e| format!("príprava pamäte ({:?})", e.kind())),
        None => Ok(Vec::new()),
    }
}

/// Riadok po zápise obrazu: `d` = balík (alebo nič), `oddiel` = 2. oddiel sa vytvoril (alebo prečo nie), `dalsie`
/// = výsledok zápisu pamäte na 2. oddiel (`None` = nezapisovala sa).
pub fn riadok_zapisu_obrazu(
    d: Option<&DomovZPc>,
    oddiel: Result<(), &str>,
    dalsie: Option<&Result<usize, String>>,
) -> String {
    let Some(d) = d else { return bez_priecinka() };
    let t = d.popis();
    match (oddiel, dalsie) {
        (Ok(()), Some(Ok(_))) => format!("{t} → zapísané na kartu (2. oddiel, skontrolované čítaním)"),
        (_, Some(Err(e))) => format!("{t} → NEZAPÍSANÉ – {e}; prevezme ho zberač"),
        (Err(e), _) => format!("{t} → nezapísané (karta bez 2. oddielu: {e}) – prevezme ho zberač"),
        (Ok(()), None) => format!("{t} → nezapísané – prevezme ho zberač"),
    }
}

/// Riadok do `zapisane.txt` (R247 – zberač ho delí podľa „ · “ a pozná časti `meno `, `odtlacok `, `druhý oddiel ` …):
/// jedna časť „domov S2/S3 z priečinka meraní …“ bez „ · “, aby ju zberač nevzal za meno krabičky.
pub fn do_zoznamu(riadok: &str) -> String {
    riadok.replacen(ZACIATOK, "domov S2/S3 z priečinka meraní", 1).replace(" · ", "; ")
}

/// Priečinok pamäte pod koreňom oddielu – cesta z KORENÍ (`ORCHIDEA/NASTAVENIA/DOMOV`, `DOMOV`) po častiach, aby
/// boli vo Windows aj na Linuxe správne oddeľovače.
fn pod(koren: &Path, cesta: &str) -> PathBuf {
    cesta.split('/').filter(|c| !c.is_empty()).fold(koren.to_path_buf(), |p, c| p.join(c))
}

/// **Kam na pripojenej karte** (rovnaký oddiel ako KLÍČ, H76): 2. oddiel – koreň s priečinkom `ORCHIDEA` má
/// prednosť, inak prvý podľa mena – [`kd::PAMAT_NA_KARTE`]; bez neho [`kd::PAMAT_NA_KARTE_ZALOZNA`] na 1. oddiele.
/// `vsetky` = všetky oddiely karty majú v počítači písmeno disku; ak nie a 2. oddiel nie je medzi `datove`, nevieme,
/// či ho karta má → chyba (nič sa nezapíše – nie na zlý oddiel).
pub fn ciel(prvy: &Path, datove: &[PathBuf], vsetky: bool) -> Result<PathBuf, &'static str> {
    let mut d: Vec<&PathBuf> = datove.iter().filter(|p| p.as_path() != prvy).collect();
    d.sort_by_key(|p| (!p.join("ORCHIDEA").is_dir(), p.to_path_buf()));
    match d.first() {
        Some(p) => Ok(pod(p, kd::PAMAT_NA_KARTE)),
        None if vsetky => Ok(pod(prvy, kd::PAMAT_NA_KARTE_ZALOZNA)),
        None => Err("2. oddiel karty nemá v počítači písmeno disku"),
    }
}

/// Ďalšie oddiely karty s 1. oddielom `prvy` medzi `korene` (ten istý fyzický disk – `disk` dá čísla diskov
/// zväzku) a či majú písmeno všetky zväzky disku (`zvazkov` = počet zväzkov na disku, aj bez písmena). Disk sa nedá
/// zistiť (alebo zväzok siaha na viac diskov) → `(prázdne, false)`.
pub fn oddiely_karty(
    prvy: &Path,
    korene: &[PathBuf],
    disk: &dyn Fn(&Path) -> Vec<u32>,
    zvazkov: &dyn Fn(u32) -> usize,
) -> (Vec<PathBuf>, bool) {
    let [c] = disk(prvy)[..] else { return (Vec::new(), false) };
    let ine: Vec<PathBuf> =
        korene.iter().filter(|k| k.as_path() != prvy && disk(k).contains(&c)).cloned().collect();
    let vsetky = zvazkov(c) <= ine.len() + 1;
    (ine, vsetky)
}

/// Odtlačok balíka v pamäti priečinka `p` (nič → `None`).
fn na_karte(p: &Path) -> Option<String> {
    kd::citaj_pamat(p).map(|(b, _)| b.odtlacok())
}

/// **Zápis na pripojenú kartu** („Pripraviť hybrid“, karta Nastavenie krabičky): balík do pamäte na oddiele podľa
/// [`ciel`]; rovnaký odtlačok na karte → nič; po zápise kontrola čítaním. Vráti riadok do okna (bez mena a ikony).
/// `d` = `None` (vedľa Zapisovača nie je `_domov`) → nič sa nezapíše.
pub fn na_pripojenu_kartu(d: Option<&DomovZPc>, prvy: &Path, datove: &[PathBuf], vsetky: bool) -> String {
    let Some(d) = d else { return bez_priecinka() };
    let t = d.popis();
    let ciel = match ciel(prvy, datove, vsetky) {
        Ok(c) => c,
        Err(e) => return format!("{t} → nezapísané: {e} – prevezme ho zberač"),
    };
    let oddiel = if ciel.starts_with(prvy) { "1. oddiel" } else { "2. oddiel" };
    if na_karte(&ciel).as_deref() == Some(d.odtlacok.as_str()) {
        return format!("{t} → na karte už je ({oddiel})");
    }
    let r = std::fs::create_dir_all(&ciel).and_then(|()| kd::zapis_pamat(&ciel, &d.balik));
    match r {
        Ok(()) if na_karte(&ciel).as_deref() == Some(d.odtlacok.as_str()) => {
            format!("{t} → zapísané na kartu ({oddiel}, skontrolované čítaním)")
        }
        Ok(()) => {
            format!("{t} → NEZAPÍSANÉ na kartu ({oddiel}: kontrola čítaním nesedí) – prevezme ho zberač")
        }
        Err(e) => format!("{t} → NEZAPÍSANÉ na kartu ({oddiel}: {:?}) – prevezme ho zberač", e.kind()),
    }
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;
    use std::fs;
    use std::io::{Cursor, Read, Seek, SeekFrom};

    /// Syntetické PNG: podpis a IHDR s rozmerom (vlastník: skúšky len so syntetickými menami a PNG).
    fn png(s: u32, v: u32) -> Vec<u8> {
        let mut d = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        d.extend_from_slice(b"IHDR");
        d.extend_from_slice(&s.to_be_bytes());
        d.extend_from_slice(&v.to_be_bytes());
        d.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        d
    }

    /// Dočasný priečinok skúšky – vo WebAssembly (WASI) v pracovnom priečinku (temp_dir ani process::id tam nie sú;
    /// skúšky s ním sú tam aj tak vynechané).
    fn docasny(meno: &str) -> PathBuf {
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = zaklad.join(format!("sadic-h165-{meno}-{n}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Priečinok meraní so syntetickým `_domov` (meno „Skúška Kino“, PNG 96×64 pre S3; S2 len meno).
    fn merania(k: &Path) -> PathBuf {
        let m = k.join("ZBER_MERANI");
        let (s3, s2) = (m.join("_domov").join("S3"), m.join("_domov").join("S2"));
        fs::create_dir_all(&s3).unwrap();
        fs::create_dir_all(&s2).unwrap();
        fs::write(s3.join("APLIKACIA.TXT"), "\u{feff}# skúška\r\nmeno=Skúška Kino\r\n").unwrap();
        fs::write(s3.join("IKONA.png"), png(96, 64)).unwrap();
        fs::write(s3.join("iny-obrazok.png"), png(32, 32)).unwrap();
        fs::write(s2.join("APLIKACIA.TXT"), "meno=Skúška Doplnok\r\n").unwrap();
        m
    }

    /// Obsah priečinka (cesty a bajty) – na overenie, že sa v priečinku meraní nič nezmenilo.
    fn obsah(d: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut v = Vec::new();
        for e in fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                v.extend(obsah(&p));
            } else {
                v.push((p.clone(), fs::read(&p).unwrap()));
            }
        }
        v.sort();
        v
    }

    /// Balík z priečinka meraní = `zo_priecinka` KORENÍ (rovnaký odtlačok ako zo zberača); bez `_domov` nič; riadky
    /// bez mena a ikony; priečinok meraní sa nezmení.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h165_balik_z_priecinka_merani_a_riadky_bez_obsahu() {
        let k = docasny("balik");
        assert!(DomovZPc::z_adresara(&k).is_none(), "bez _domov nič");
        assert!(bez_priecinka().starts_with("meno a ikona S2/S3: z priečinka meraní nie"));
        let m = merania(&k);
        let pred = obsah(&m);
        let d = DomovZPc::z_adresara(&m).unwrap();
        assert_eq!(d.odtlacok, kd::zo_priecinka(&m).balik.odtlacok(), "odtlačok ako zo zberača");
        assert_eq!(d.balik.s3.meno().as_deref(), Some("Skúška Kino"));
        assert!(d.balik.s3.ikona().is_some(), "ikona S3 (IKONA.png s malou príponou)");
        let t = d.popis();
        assert!(t.starts_with("meno a ikona S2/S3: z priečinka meraní áno – "), "{t}");
        assert!(t.ends_with(&format!("odtlačok {}", &d.odtlacok[..8])), "{t}");
        for r in [t, format!("{d:?}")] {
            assert!(
                !r.contains("Kino")
                    && !r.contains("Doplnok")
                    && !r.contains(".png")
                    && !r.contains("obrazok"),
                "do riadka nič: {r}"
            );
        }
        // prázdny `_domov` („nič“) je balík – ako zo zberača
        let prazdny = k.join("PRAZDNY");
        fs::create_dir_all(prazdny.join("_domov")).unwrap();
        let nic = DomovZPc::z_adresara(&prazdny).unwrap();
        assert!(nic.balik.prazdny());
        assert_eq!(nic.odtlacok, kd::Balik::default().odtlacok());
        assert_eq!(obsah(&m), pred, "v priečinku meraní sa nič nezmenilo");
        let _ = fs::remove_dir_all(&k);
    }

    /// **H339:** Zapisovač mimo priečinka meraní (ZIP pre kamaráta) – priečinok `domov` bez podčiarknika vedľa
    /// programu dá ten istý balík ako `_domov`; `_domov` má prednosť; súbor s tým menom nie je priečinok.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h339_priecinok_domov_vedla_zapisovaca() {
        let k = docasny("h339-domov");
        let m = merania(&k);
        let s_podciarknikom = DomovZPc::z_adresara(&m).unwrap();
        // ZIP pre kamaráta: sadic.exe a priečinok „Domov“ (veľkosť písmen nehrá rolu)
        let zip = k.join("Zapisovac");
        fs::create_dir_all(&zip).unwrap();
        fs::write(zip.join("domov"), b"subor, nie priecinok").unwrap();
        assert!(DomovZPc::z_adresara(&zip).is_none(), "súbor „domov“ nie je priečinok");
        fs::remove_file(zip.join("domov")).unwrap();
        fs::rename(m.join("_domov"), zip.join("Domov")).unwrap();
        let d = DomovZPc::z_adresara(&zip).unwrap();
        assert_eq!(d.odtlacok, s_podciarknikom.odtlacok, "rovnaký balík ako z `_domov`");
        assert_eq!(d.balik.s3.meno().as_deref(), Some("Skúška Kino"));
        assert!(d.balik.s3.ikona().is_some());
        // `_domov` má prednosť pred `domov`
        fs::create_dir_all(zip.join("_domov")).unwrap();
        assert!(DomovZPc::z_adresara(&zip).unwrap().balik.prazdny());
        let _ = fs::remove_dir_all(&k);
    }

    /// Riadok do `zapisane.txt` je jedna časť, ktorú zberač (`prehlad::citaj_zapisane`) nevezme za meno, odtlačok
    /// ani druhý oddiel karty.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h165_riadok_do_zoznamu_zapisanych_kariet() {
        let k = docasny("zoznam");
        let d = DomovZPc::z_adresara(&merania(&k)).unwrap();
        for r in [
            riadok_zapisu_obrazu(Some(&d), Ok(()), Some(&Ok(1))),
            riadok_zapisu_obrazu(Some(&d), Err("na karte už je ďalší oddiel – nič sa nemení"), None),
            bez_priecinka(),
        ] {
            let t = do_zoznamu(&r);
            assert!(t.starts_with("domov S2/S3 z priečinka meraní "), "{t}");
            assert!(!t.contains(" · "), "{t}");
            for z in
                ["cas_unix=", "disk ", "obraz ", "meno ", "zberac ", "odtlacok ", "druhý oddiel ", "hybridný"]
            {
                assert!(!t.starts_with(z), "{t}");
            }
        }
        let _ = fs::remove_dir_all(&k);
    }

    /// **Zápis obrazu:** pamäť ide na čerstvý 2. oddiel tým istým zápisom ako `HYBRID/` (KORENE `zapis_subory`)
    /// pred záznamom v tabuľke oddielov – na karte potom presne súbory, ktoré KLÍČ prečíta (`citaj_pamat`), a
    /// odtlačok sedí so `zo_priecinka`. Bez `_domov` sa nezapíše nič (koreň 2. oddielu ostane len s menovkou); malá
    /// karta bez 2. oddielu → nezapísané.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h165_zapis_obrazu_pamat_na_druhom_oddiele() {
        let k = docasny("obraz");
        let m = merania(&k);
        let d = DomovZPc::z_adresara(&m).unwrap();
        let subory = subory_pre_obraz(Some(&d)).unwrap();
        assert!(!subory.is_empty());
        assert!(
            subory.iter().all(|(c, _)| c.starts_with("ORCHIDEA/NASTAVENIA/DOMOV/")),
            "{:?}",
            subory.len()
        );
        assert_eq!(subory_pre_obraz(None), Ok(Vec::new()));
        // karta 4 GiB s obrazom (prvý oddiel 40 MiB) – riedky súbor
        let obraz = k.join("obraz.img");
        fs::write(&obraz, sklenik_karta::skusobny_obraz(40)).unwrap();
        let nova_karta = |meno: &str| {
            let mut f = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(k.join(meno))
                .unwrap();
            std::io::Write::write_all(&mut f, &fs::read(&obraz).unwrap()).unwrap();
            f.set_len(4 << 30).unwrap();
            f
        };
        let mut f = nova_karta("karta.img");
        let v = crate::zip::druhy_oddiel_s_hybridom(
            &mut f,
            (4u64 << 30) / 512,
            0x1650_0001,
            &obraz,
            &subory,
            None,
            1_796_000_000,
            &mut |_, _| {},
            &mut |f| f.sync_all(),
        );
        let z = v.oddiel.clone().unwrap();
        assert!(v.hybrid.is_none(), "obraz nie je ZIP – hybrid nie");
        assert_eq!(v.dalsie, Some(Ok(subory.len())));
        assert_eq!(
            riadok_zapisu_obrazu(
                Some(&d),
                v.oddiel.as_ref().map(|_| ()).map_err(String::as_str),
                v.dalsie.as_ref()
            ),
            format!("{} → zapísané na kartu (2. oddiel, skontrolované čítaním)", d.popis())
        );
        // čítanie oddielu malým čítačom FAT32 (8.3 aj dlhé mená) → súbory do priečinka → KLÍČ `citaj_pamat`
        let zaklad = u64::from(z.zaciatok) * 512;
        let pripojene = k.join("pripojene");
        fs::create_dir_all(&pripojene).unwrap();
        for (cesta, obsah) in &subory {
            let casti: Vec<&str> = cesta.split('/').collect();
            let na_karte = citaj_subor_fat32(&mut f, zaklad, &casti).expect("súbor pamäte na 2. oddiele");
            assert_eq!(&na_karte, obsah, "{cesta}");
            fs::write(pripojene.join(casti[casti.len() - 1]), &na_karte).unwrap();
        }
        let (b, _) = kd::citaj_pamat(&pripojene).expect("KLÍČ prečíta pamäť");
        assert_eq!(b, d.balik);
        assert_eq!(b.odtlacok(), kd::zo_priecinka(&m).balik.odtlacok());
        // bez `_domov`: druhý oddiel bez pamäte (súbory sa nezapisujú vôbec)
        let mut f2 = nova_karta("karta2.img");
        let v2 = crate::zip::druhy_oddiel_s_hybridom(
            &mut f2,
            (4u64 << 30) / 512,
            0x1650_0002,
            &obraz,
            &[],
            None,
            1_796_000_000,
            &mut |_, _| {},
            &mut |f| f.sync_all(),
        );
        let z2 = v2.oddiel.unwrap();
        assert!(v2.dalsie.is_none() && v2.hybrid.is_none());
        assert!(citaj_subor_fat32(&mut f2, u64::from(z2.zaciatok) * 512, &["ORCHIDEA"]).is_none());
        assert!(riadok_zapisu_obrazu(None, Ok(()), None).ends_with("nie je priečinok _domov)"));
        // malá karta (2. oddiel sa nevytvorí) → nezapísané, prevezme zberač
        let mut mala = Cursor::new(sklenik_karta::skusobny_obraz(40));
        let v3 = crate::zip::druhy_oddiel_s_hybridom(
            &mut mala,
            (40u64 << 20) / 512,
            1,
            &obraz,
            &subory,
            None,
            1_796_000_000,
            &mut |_, _| {},
            &mut |_| Ok(()),
        );
        let e = v3.oddiel.as_ref().map(|_| ()).map_err(String::as_str);
        assert!(e.is_err() && v3.dalsie.is_none());
        assert!(riadok_zapisu_obrazu(Some(&d), e, None).contains("nezapísané (karta bez 2. oddielu"));
        let _ = fs::remove_dir_all(&k);
    }

    /// **Pripojená karta** („Pripraviť hybrid“, Nastavenie krabičky): pamäť na 2. oddiel tej istej karty, rovnaký
    /// odtlačok → nič, výpadok uprostred zápisu nechá predošlý balík; bez 2. oddielu `DOMOV` na 1. oddiele; bez
    /// `_domov` nič – meno na karte (`S3/APLIKACIA.TXT`) sa nikdy nemení.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h165_pripojena_karta_druhy_oddiel_rovnake_vypadok() {
        let k = docasny("pripojena");
        let m = merania(&k);
        let d = DomovZPc::z_adresara(&m).unwrap();
        let (p1, p2, ina) = (k.join("E"), k.join("F"), k.join("G"));
        for p in [&p1, &p2, &ina] {
            fs::create_dir_all(p).unwrap();
        }
        fs::write(p1.join("SKLENIK.TXT"), "meno=skuska\n").unwrap();
        fs::create_dir_all(p1.join("S3")).unwrap();
        fs::write(p1.join("S3").join("APLIKACIA.TXT"), "meno=Skúška Karta\r\n").unwrap();
        // ten istý disk: E a F (disk 3), G je iný disk (4) – iná karta sa nikdy nepoužije
        let disk = |p: &Path| -> Vec<u32> {
            match p.file_name().and_then(|m| m.to_str()) {
                Some("E" | "F") => vec![3],
                Some("G") => vec![4],
                _ => Vec::new(),
            }
        };
        let korene = vec![ina.clone(), p1.clone(), p2.clone()];
        let (datove, vsetky) = oddiely_karty(&p1, &korene, &disk, &|_| 2);
        assert_eq!((datove.clone(), vsetky), (vec![p2.clone()], true));
        let r = na_pripojenu_kartu(Some(&d), &p1, &datove, vsetky);
        assert!(r.ends_with("→ zapísané na kartu (2. oddiel, skontrolované čítaním)"), "{r}");
        assert!(!r.contains("Kino"));
        let pam = p2.join("ORCHIDEA").join("NASTAVENIA").join("DOMOV");
        assert_eq!(kd::citaj_pamat(&pam).unwrap().0, d.balik);
        // druhý raz rovnaký odtlačok – nič sa nezapisuje
        let pred = obsah(&pam);
        assert!(na_pripojenu_kartu(Some(&d), &p1, &datove, vsetky).ends_with("→ na karte už je (2. oddiel)"));
        assert_eq!(obsah(&pam), pred);
        // vlastník zmenil meno na PC; výpadok uprostred zápisu (zmenený slot polovičatý) → ostáva predošlý celý
        fs::write(m.join("_domov").join("S3").join("APLIKACIA.TXT"), "meno=Skúška Druhá\r\n").unwrap();
        let d2 = DomovZPc::z_adresara(&m).unwrap();
        assert_ne!(d2.odtlacok, d.odtlacok);
        assert!(na_pripojenu_kartu(Some(&d2), &p1, &datove, vsetky).contains("zapísané na kartu"));
        let po = obsah(&pam);
        let (zmeneny, bajty) = po.iter().find(|x| !pred.contains(x)).expect("zapísaný slot").clone();
        fs::write(&zmeneny, &bajty[..bajty.len() / 2]).unwrap();
        assert_eq!(kd::citaj_pamat(&pam).unwrap().0, d.balik, "výpadok: predošlý balík celý");
        assert!(na_pripojenu_kartu(Some(&d2), &p1, &datove, vsetky).contains("zapísané na kartu"));
        assert_eq!(kd::citaj_pamat(&pam).unwrap().0, d2.balik);
        // bez `_domov` nič – pamäť na karte ostáva
        let pred = obsah(&pam);
        assert_eq!(na_pripojenu_kartu(None, &p1, &datove, vsetky), bez_priecinka());
        assert_eq!(obsah(&pam), pred);
        // karta bez 2. oddielu (všetky zväzky disku majú písmeno) → DOMOV na 1. oddiele
        let (datove1, vsetky1) = oddiely_karty(&p1, &[p1.clone(), ina.clone()], &disk, &|_| 1);
        assert_eq!((datove1.len(), vsetky1), (0, true));
        let r = na_pripojenu_kartu(Some(&d), &p1, &datove1, vsetky1);
        assert!(r.ends_with("(1. oddiel, skontrolované čítaním)"), "{r}");
        assert_eq!(kd::citaj_pamat(&p1.join("DOMOV")).unwrap().0, d.balik);
        // 2. oddiel bez písmena (2 zväzky, písmeno len 1.) alebo disk sa nedá zistiť → nič
        let (dz, vz) = oddiely_karty(&p1, std::slice::from_ref(&p1), &disk, &|_| 2);
        assert!(na_pripojenu_kartu(Some(&d), &p1, &dz, vz).contains("nezapísané: 2. oddiel karty nemá"));
        assert_eq!(oddiely_karty(&p1, &korene, &|_| Vec::new(), &|_| 2), (Vec::new(), false));
        // koreň s `ORCHIDEA` má prednosť (ako KLÍČ), inak prvý podľa mena
        let bez = k.join("A");
        fs::create_dir_all(&bez).unwrap();
        assert!(ciel(&p1, &[ina.clone(), bez.clone()], true).unwrap().starts_with(&bez));
        fs::create_dir_all(ina.join("ORCHIDEA")).unwrap();
        assert!(ciel(&p1, &[bez.clone(), ina.clone()], true).unwrap().starts_with(&ina));
        // meno na karte (S3/APLIKACIA.TXT) sa nikdy nemení
        assert_eq!(fs::read_to_string(p1.join("S3").join("APLIKACIA.TXT")).unwrap(), "meno=Skúška Karta\r\n");
        let _ = fs::remove_dir_all(&k);
    }

    /// Windows: cesty po častiach (`F:\ORCHIDEA\NASTAVENIA\DOMOV`) – zostava a skúška len v CI Windows.
    #[cfg(windows)]
    #[test]
    fn h165_cesty_windows() {
        assert_eq!(
            ciel(Path::new("E:\\"), &[PathBuf::from("F:\\")], true).unwrap(),
            PathBuf::from(r"F:\ORCHIDEA\NASTAVENIA\DOMOV")
        );
        assert_eq!(ciel(Path::new("E:\\"), &[], true).unwrap(), PathBuf::from(r"E:\DOMOV"));
    }

    // ---- malý čítač FAT32 len pre skúšky (8.3 aj dlhé mená VFAT, fatgen103) ----

    fn citaj<D: Read + Seek>(d: &mut D, kde: u64, n: usize) -> Vec<u8> {
        let mut b = vec![0u8; n];
        d.seek(SeekFrom::Start(kde)).unwrap();
        d.read_exact(&mut b).unwrap();
        b
    }

    /// Obsah súboru `cesta` (po častiach, bez ohľadu na veľkosť písmen) na oddiele FAT32 od bajtu `zaklad`.
    pub(crate) fn citaj_subor_fat32<D: Read + Seek>(
        d: &mut D,
        zaklad: u64,
        cesta: &[&str],
    ) -> Option<Vec<u8>> {
        let bpb = citaj(d, zaklad, 512);
        let u16_ = |i: usize| u64::from(u16::from_le_bytes([bpb[i], bpb[i + 1]]));
        let u32_ = |i: usize| u64::from(u32::from_le_bytes(bpb[i..i + 4].try_into().unwrap()));
        let (sektor, na_klaster, vyhradene, fat, koren) =
            (u16_(11), u64::from(bpb[13]), u16_(14), u32_(36), u32_(44));
        let klaster_b = sektor * na_klaster;
        let data = zaklad + (vyhradene + 2 * fat) * sektor;
        let fat0 = zaklad + vyhradene * sektor;
        let retaz = |d: &mut D, k0: u64| -> Vec<u64> {
            let mut v = vec![k0];
            loop {
                let k = *v.last().unwrap();
                let e = citaj(d, fat0 + 4 * k, 4);
                let n = u64::from(u32::from_le_bytes(e[..].try_into().unwrap()) & 0x0FFF_FFFF);
                if !(2..0x0FFF_FFF8).contains(&n) || v.len() > 1 << 16 {
                    return v;
                }
                v.push(n);
            }
        };
        let mut klaster = koren;
        for (i, meno) in cesta.iter().enumerate() {
            let mut obsah = Vec::new();
            for k in retaz(d, klaster) {
                obsah.extend(citaj(d, data + (k - 2) * klaster_b, klaster_b as usize));
            }
            let mut dlhe: Vec<u16> = Vec::new();
            let mut najdene = None;
            for e in obsah.chunks(32) {
                if e[0] == 0 {
                    break;
                }
                if e[0] == 0xE5 {
                    dlhe.clear();
                    continue;
                }
                if e[11] == 0x0F {
                    let mut kus: Vec<u16> = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30]
                        .iter()
                        .map(|&p| u16::from_le_bytes([e[p], e[p + 1]]))
                        .take_while(|&c| c != 0 && c != 0xFFFF)
                        .collect();
                    kus.extend(dlhe);
                    dlhe = kus;
                    continue;
                }
                let kratke = {
                    let z = String::from_utf8_lossy(&e[..8]).trim_end().to_string();
                    let p = String::from_utf8_lossy(&e[8..11]).trim_end().to_string();
                    if p.is_empty() { z } else { format!("{z}.{p}") }
                };
                let dlhe_meno = String::from_utf16_lossy(&dlhe);
                dlhe.clear();
                if e[11] & 0x08 != 0 {
                    continue;
                }
                if kratke.eq_ignore_ascii_case(meno) || dlhe_meno.eq_ignore_ascii_case(meno) {
                    let k = (u64::from(u16::from_le_bytes([e[20], e[21]])) << 16)
                        | u64::from(u16::from_le_bytes([e[26], e[27]]));
                    let dlzka = u64::from(u32::from_le_bytes(e[28..32].try_into().unwrap()));
                    najdene = Some((k, dlzka, e[11] & 0x10 != 0));
                    break;
                }
            }
            let (k, dlzka, je_priecinok) = najdene?;
            if i + 1 == cesta.len() {
                if je_priecinok {
                    return Some(Vec::new());
                }
                let mut b = Vec::new();
                for kl in retaz(d, k) {
                    b.extend(citaj(d, data + (kl - 2) * klaster_b, klaster_b as usize));
                }
                b.truncate(dlzka as usize);
                return Some(b);
            }
            klaster = k;
        }
        None
    }
}
