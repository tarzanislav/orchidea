//! **H263 – „Zachovať nastavenia“ pri prepísaní karty** (vlastník 14. 12. 2026: všetky jeho karty sa jednorazovo
//! prepíšu novým obrazom s prvým oddielom 4 GiB – krabičky si majú nechať nastavenia, spárovanie S3, Album …).
//!
//! Postup Zapisovača (predvolene zapnutý; `zachovat=nie` ho vypne):
//!
//! 1. **Pred zápisom** – na karte je náš 2. oddiel (MBR záznam č. 2, FAT32 s menovkou ORCHIDEA/MERANIA): zoznam
//!    súborov a pravidlo, čo sa zachová, sú v KORENIACH ([`sklenik_korene::zaloha_karty`]). Overí sa miesto na PC
//!    aj na novej karte (2. oddiel novej karty je pri prvom oddiele 4 GiB menší) – **nestačí → nič sa nezačne**.
//! 2. **Záloha na PC** do `%APPDATA%\ORCHIDEA\ZALOHA-KARIET\<kód karty>\<dátum_čas>\` – `2-oddiel\…` (súbory s
//!    rovnakými cestami), `1-oddiel\` (SKLENIK.TXT, API-TOKENY.TXT, HYBRID.TXT) a zoznam [`ZOZNAM`] s odtlačkom
//!    BLAKE3 každého súboru. Každý súbor sa po zápise na PC prečíta späť a porovná odtlačkom; až potom sa karta
//!    prepíše. Hneď po zálohe vznikne [`NEDOKONCENA`] (Zapisovač tak zálohu nájde, aj keby zápis zlyhal či PC
//!    vypadlo).
//! 3. **Zápis obrazu** ako doteraz, potom 2. oddiel spoločným kódom KORENÍ (`oddiel::vytvor_s` – rovnako ako KLÍČ)
//!    a naň súbory zo zálohy – **pred** záznamom oddielu v tabuľke; každý sa prečíta z karty späť a porovná
//!    odtlačkom. Súbor nového zdroja (hybrid zo ZIP-u, pamäť `_domov` z priečinka meraní) má prednosť.
//! 4. Na 1. oddiel sa vráti `SKLENIK.TXT` (ak v okne nie je zadané meno ani Wi-Fi) a `API-TOKENY.TXT` (ak sa
//!    nezapisujú nové z PC).
//! 5. Hotovo → v zálohe [`HOTOVO`] a `NEDOKONCENA.TXT` preč. Záloha na PC **ostáva** (nič sa nemaže).
//!    Zlyhanie kdekoľvek → záloha ostane a Zapisovač napíše presnú cestu; ďalší zápis tej istej karty (rovnaký disk,
//!    karta už bez 2. oddielu) zálohu použije sám, alebo `sadic zapis … zachovat-z=<priečinok>`.
//!
//! **H499:** kľúč hlásení krabičky (`ORCHIDEA/HLASENIA/KLUC.TXT`) sa medzi ostatné súbory zálohy nekopíruje – v zálohe je
//! chránený Windows ([`KLUCE`]) a na kartu ho vráti [`crate::kluc_hlaseni`].
//!
//! Súkromie: do okna, výstupu a `zapisane.txt` len počty, veľkosti a cesta zálohy – nikdy mená súborov ani obsah.

use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

use crate::kluc_hlaseni::{NaStarejKarte, je_kluc};
use orchidea_jadro::Hasovac;
use sklenik_korene::hlasenia::{KlucKrabicky, kluce_pc};
use sklenik_korene::oddiel;
use sklenik_korene::zaloha_karty::{self as zk, Rozhodnutie};

/// Priečinok záloh v priečinku nastavení ORCHIDEA (`%APPDATA%\ORCHIDEA`).
pub const PRIECINOK: &str = "ZALOHA-KARIET";
/// Zoznam súborov zálohy (odtlačky BLAKE3).
pub const ZOZNAM: &str = "ZOZNAM.TXT";
/// Značka úspešného vrátenia na kartu.
pub const HOTOVO: &str = "HOTOVO.TXT";
/// V priečinku záloh: záloha, ktorá sa na kartu ešte nevrátila (cesta, disk).
pub const NEDOKONCENA: &str = "NEDOKONCENA.TXT";
const ZNACKA: &str = "# ORCHIDEA Zapisovač – záloha údajov karty (H263); kým je tu, nič sa nemaže";
const DRUHY: &str = "2-oddiel";
const PRVY: &str = "1-oddiel";
/// H499: priečinok s chráneným kľúčom hlásení v zálohe.
const KLUCE: &str = "KLUC-HLASENI";
/// Rezerva na PC (MiB) nad veľkosť zálohy.
const REZERVA_PC: u64 = 256 << 20;

/// Voľba „Zachovať nastavenia“.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Zachovat {
    /// Predvolené: údaje starej karty na PC a späť.
    #[default]
    Ano,
    Nie,
    /// Údaje zo zálohy v priečinku (napr. po zlyhaní predošlého zápisu).
    Zo(PathBuf),
}

impl Zachovat {
    /// Z volieb príkazového riadka (`zachovat=nie`, `zachovat-z=<priečinok>`) – vráti voľbu a zvyšné voľby.
    pub fn z_volieb(volby: &[String]) -> Result<(Zachovat, Vec<String>), String> {
        let mut z = Zachovat::Ano;
        let mut zvysok = Vec::new();
        for v in volby {
            if let Some(h) = v.strip_prefix("zachovat=") {
                z = match sklenik_karta::ano_nie(h) {
                    Some(true) => Zachovat::Ano,
                    Some(false) => Zachovat::Nie,
                    None => return Err("zachovat: ano alebo nie".into()),
                };
            } else if let Some(p) = v.strip_prefix("zachovat-z=") {
                z = Zachovat::Zo(PathBuf::from(p));
            } else {
                zvysok.push(v.clone());
            }
        }
        Ok((z, zvysok))
    }
}

/// H263: voľby zápisu karty – zachovať údaje karty a záložné rozloženie prvého oddielu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct VolbyZapisu {
    pub zachovat: Zachovat,
    /// `Some(sektorov)` = prvý oddiel kratší ako v obraze (1 GiB – A19); `None` = ako v obraze (4 GiB).
    pub prvy_sektorov: Option<u64>,
}

impl VolbyZapisu {
    /// Z volieb príkazového riadka: `zachovat=ano|nie`, `zachovat-z=<priečinok>`, `prvy-oddiel=4gib|1gib`; vráti aj
    /// zvyšné voľby (nastavenie krabičky).
    pub fn z_volieb(volby: &[String]) -> Result<(VolbyZapisu, Vec<String>), String> {
        let (zachovat, zvysok) = Zachovat::z_volieb(volby)?;
        let mut v = VolbyZapisu { zachovat, prvy_sektorov: None };
        let mut ostatne = Vec::new();
        for x in zvysok {
            match x.strip_prefix("prvy-oddiel=").map(str::to_ascii_lowercase).as_deref() {
                Some("1gib") => v.prvy_sektorov = Some(sklenik_karta::PRVY_1_GIB),
                Some("4gib") => v.prvy_sektorov = None,
                Some(_) => return Err("prvy-oddiel: 4gib alebo 1gib".into()),
                None => ostatne.push(x),
            }
        }
        Ok((v, ostatne))
    }
}

/// Čo je na starej karte a čo sa zachová.
#[derive(Debug, Clone)]
pub struct Plan {
    /// Kód karty do mena priečinka: meno krabičky zo SKLENIK.TXT a číslo zväzku 2. oddielu.
    pub kod: String,
    pub zachovat: Vec<zk::Polozka>,
    /// Vynechané súbory: počet a bajty (merania a dočasné súbory).
    pub vynechanych: (usize, u64),
    /// Súbory z koreňa 1. oddielu ([`zk::SUBORY_PRVEHO`]).
    pub prvy: Vec<(String, Vec<u8>)>,
    /// H499: kľúč hlásení krabičky (nie je medzi `zachovat`)
    pub kluc: NaStarejKarte,
}

impl Plan {
    /// Súbory, ktoré nový zdroj prinesie (`nove` – cesty, napr. hybridný obraz zo ZIP-u karty s hybridom), sa
    /// nezálohujú – na novej karte budú nové (ušetrí čas aj miesto na PC).
    pub fn bez_novych(&mut self, nove: &[&str]) {
        let nove: std::collections::HashSet<String> = nove.iter().map(|c| c.to_lowercase()).collect();
        let (zostanu, nahradi): (Vec<_>, Vec<_>) =
            self.zachovat.drain(..).partition(|p| !nove.contains(&p.cesta.to_lowercase()));
        self.zachovat = zostanu;
        self.vynechanych.0 += nahradi.len();
        self.vynechanych.1 += nahradi.iter().map(|p| p.dlzka).sum::<u64>();
    }

    /// **H513:** karta po nepodarenom zápise – údaje 2. oddielu už vrátené, `SKLENIK.TXT` ešte z nového obrazu (bez
    /// nastavení). Súbory 1. oddielu sa vezmú z nedokončenej zálohy `stara` – len keď je to tá istá karta (má všetky
    /// súbory zálohy s rovnakou dĺžkou). `true` = prevzaté.
    pub fn nastavenia_z(&mut self, stara: &Zaloha) -> bool {
        let prazdny = |v: &[(String, Vec<u8>)]| {
            v.iter().find(|p| p.0 == "SKLENIK.TXT").is_none_or(|p| {
                let t = String::from_utf8_lossy(&p.1);
                sklenik_karta::NastavenieZariadenia::z_textu(&t).0 == Default::default()
            })
        };
        let na_karte: std::collections::HashSet<(&str, u64)> =
            self.zachovat.iter().map(|p| (p.cesta.as_str(), p.dlzka)).collect();
        // nastavenia Domova prináša aj počítač – ich dĺžka sa pri nepodarenom zápise mohla zmeniť
        let mut stare =
            stara.subory.iter().filter(|s| !s.cesta.starts_with("ORCHIDEA/NASTAVENIA/DOMOV/")).peekable();
        let ta_ista =
            stare.peek().is_some() && stare.all(|s| na_karte.contains(&(s.cesta.as_str(), s.dlzka)));
        if !prazdny(&self.prvy) || prazdny(&stara.prvy) || !ta_ista {
            return false;
        }
        self.prvy = stara.prvy.clone();
        true
    }

    /// Bajtov zálohy.
    pub fn bajtov(&self) -> u64 {
        self.zachovat.iter().map(|p| p.dlzka).sum::<u64>()
            + self.prvy.iter().map(|p| p.1.len() as u64).sum::<u64>()
    }
}

/// Dá sa meno časti cesty uložiť vo Windows (FAT dlhé mená dovolia aj `.` a medzeru na konci, Windows nie)?
fn platne_vo_windows(cast: &str) -> bool {
    const VYHRADENE: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
    let zaklad = cast.split('.').next().unwrap_or("").to_ascii_uppercase();
    let zariadenie = VYHRADENE.contains(&zaklad.as_str())
        || ((zaklad.starts_with("COM") || zaklad.starts_with("LPT"))
            && zaklad.len() == 4
            && zaklad.as_bytes()[3].is_ascii_digit());
    !cast.is_empty()
        && cast != "."
        && cast != ".."
        && !cast.ends_with(['.', ' '])
        && !cast.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c))
        && !zariadenie
}

/// Meno krabičky z textu SKLENIK.TXT (`meno=…`), len povolené znaky.
fn meno_krabicky(sklenik: &[u8]) -> Option<String> {
    let t = String::from_utf8_lossy(sklenik);
    let m = t.lines().find_map(|r| r.trim().strip_prefix("meno="))?.trim();
    sklenik_karta::platne_meno(m).then(|| m.to_string())
}

/// H499: kľúč hlásení zo súboru `p` na karte.
fn kluc_z_karty<D: Read + Seek>(disk: &mut D, zv: &zk::Zvazok, p: &zk::Polozka) -> NaStarejKarte {
    let mut b = Vec::new();
    if p.dlzka > 4096 || !zv.je_cely(p) || zv.citaj_subor(disk, p, &mut b).is_err() {
        return NaStarejKarte::Poskodeny;
    }
    let k = KlucKrabicky::z_textu(&b);
    sklenik_korene::hlasenia::kluc::vymaz_text(&mut b);
    k.map_or(NaStarejKarte::Poskodeny, NaStarejKarte::Je)
}

/// **Krok 1:** čo je na karte `disk` (2. oddiel, súbory na zachovanie); `None` = karta bez nášho 2. oddielu.
pub fn zisti<D: Read + Seek>(disk: &mut D) -> Result<Option<Plan>, String> {
    let Some(z) = zk::druhy_oddiel(disk) else { return Ok(None) };
    let zv = zk::Zvazok::otvor(disk, &z)?;
    let mut zachovat = Vec::new();
    let mut vynechanych = (0usize, 0u64);
    let mut kluc = NaStarejKarte::Nie;
    for p in zv.subory(disk)? {
        if je_kluc(&p.cesta) {
            kluc = kluc_z_karty(disk, &zv, &p);
            continue;
        }
        // poškodený súbor (reťaz klastrov kratšia než dĺžka) sa vynechá – nezastaví zachovanie ostatných
        let ok = matches!(zk::rozhodni(&p.cesta), Rozhodnutie::Zachovat)
            && p.cesta.split('/').all(platne_vo_windows)
            && zv.je_cely(&p);
        if ok {
            zachovat.push(p);
        } else {
            vynechanych = (vynechanych.0 + 1, vynechanych.1 + p.dlzka);
        }
    }
    let prvy: Vec<(String, Vec<u8>)> = zk::SUBORY_PRVEHO
        .iter()
        .filter_map(|(m, _)| zk::subor_prveho(disk, m).map(|b| ((*m).to_string(), b)))
        .collect();
    let meno = prvy.iter().find(|p| p.0 == "SKLENIK.TXT").and_then(|p| meno_krabicky(&p.1));
    let cislo = zk::cislo_zvazku(disk, &z).unwrap_or(0);
    let kod = format!("{}-{cislo:08X}", meno.as_deref().unwrap_or("karta"));
    Ok(Some(Plan { kod, zachovat, vynechanych, prvy, kluc }))
}

/// Priečinok záloh `%APPDATA%\ORCHIDEA\ZALOHA-KARIET` (inde priečinok nastavení ORCHIDEA).
pub fn priecinok_zaloh() -> Option<PathBuf> {
    sklenik_korene::zber::priecinok_nastavenia().map(|p| p.join(PRIECINOK))
}

/// **Na novú kartu sa zmestí?** (`zachovat` – dĺžky súborov zo starej karty) 2. oddiel novej karty (za prvým oddielom obrazu, koniec `koniec_prveho` bajtov, po
/// koniec karty s `velkost` bajtmi) musí uniesť zálohu aj súbory nového zdroja (`zdroj` – dĺžky). Chyba = nič
/// nezapisovať.
pub fn over_miesto_karty(
    zachovat: &[u64],
    zdroj: &[u64],
    koniec_prveho: u64,
    velkost: u64,
) -> Result<(), String> {
    let zarovnanie = 4u64 << 20;
    let od = koniec_prveho.div_ceil(zarovnanie) * zarovnanie;
    let do_ = (velkost.min(2 << 40) / zarovnanie) * zarovnanie;
    let gb = |b: u64| format!("{:.1} GB", b as f64 / 1e9);
    let treba_b: u64 = zachovat.iter().sum::<u64>() + zdroj.iter().sum::<u64>();
    // KORENE vytvoria 2. oddiel len s aspoň 2 GiB (`oddiel::NAJMENEJ_SEKTOROV`); H434: najviac 8 GiB, ale aspoň
    // na zálohu a súbory zdroja (`oddiel::dlzka_druheho` – rovnako ako `zip::druhy_oddiel_s_hybridom`)
    let najmenej = oddiel::sektorov_pre_subory(zachovat.iter().chain(zdroj).copied());
    let f = (do_ >= od + oddiel::NAJMENEJ_SEKTOROV * oddiel::SEKTOR)
        .then(|| {
            let dlzka = oddiel::dlzka_druheho((do_ - od) / oddiel::SEKTOR, najmenej);
            oddiel::rozvrh(dlzka, (od / oddiel::SEKTOR) as u32).ok()
        })
        .flatten();
    let Some(f) = f else {
        return Err(format!(
            concat!(
                "na novej karte nebude 2. oddiel (karta {}, prvý oddiel obrazu po ",
                "{}) – údaje starej karty (",
                "{}) by sa nemali kam vrátiť; použite kartu aspoň 8 GB – nič sa nezapísalo"
            ),
            gb(velkost),
            gb(koniec_prveho),
            gb(treba_b)
        ));
    };
    let kb = u64::from(f.na_klaster) * oddiel::SEKTOR;
    // súbory po celých klastroch, priečinky a rezerva 64 MiB
    let klastrov: u64 = zachovat.iter().map(|d| d.div_ceil(kb)).sum::<u64>()
        + zdroj.iter().map(|d| d.div_ceil(kb)).sum::<u64>()
        + (64 << 20) / kb;
    if klastrov > u64::from(f.klastrov()) {
        return Err(format!(
            concat!(
                "údaje starej karty ({}) a nového obrazu sa na 2. oddiel novej karty (",
                "{}) nezmestia – použite väčšiu kartu alebo vypnite „Zachovať nastavenia“ – nič sa nezapísalo"
            ),
            gb(treba_b),
            gb(u64::from(f.klastrov()) * kb)
        ));
    }
    Ok(())
}

/// Miesto na PC: `volne` bajtov (ak sa dá zistiť) musí uniesť zálohu s rezervou. Chyba = nič nezapisovať.
pub fn over_miesto_pc(plan: &Plan, volne: Option<u64>, kde: &Path) -> Result<(), String> {
    match volne {
        Some(v) if v < plan.bajtov() + REZERVA_PC => Err(format!(
            concat!(
                "na disku PC nie je miesto na zálohu údajov karty: treba {} MB, voľných je {} MB (",
                "{}) – uvoľnite miesto alebo vypnite „Zachovať nastavenia“ – nič sa nezapísalo"
            ),
            (plan.bajtov() + REZERVA_PC).div_ceil(1_000_000),
            v / 1_000_000,
            kde.display()
        )),
        _ => Ok(()),
    }
}

/// Súbor zálohy (na 2. oddiel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuborZalohy {
    /// Cesta na karte (s `/`).
    pub cesta: String,
    pub dlzka: u64,
    /// Dátum a čas zmeny vo formáte FAT.
    pub cas: (u16, u16),
    /// Odtlačok BLAKE3 (64 šestnástkových znakov).
    pub odtlacok: String,
}

/// Záloha na PC.
#[derive(Debug, Clone)]
pub struct Zaloha {
    pub priecinok: PathBuf,
    pub subory: Vec<SuborZalohy>,
    /// Súbory 1. oddielu (meno, obsah).
    pub prvy: Vec<(String, Vec<u8>)>,
    /// H499: kľúč hlásení krabičky (v priečinku zálohy chránený Windows)
    pub kluc: NaStarejKarte,
}

impl Zaloha {
    /// Súbor zálohy na PC.
    pub fn na_pc(&self, s: &SuborZalohy) -> PathBuf {
        s.cesta.split('/').fold(self.priecinok.join(DRUHY), |p, c| p.join(c))
    }
    pub fn bajtov(&self) -> u64 {
        self.subory.iter().map(|s| s.dlzka).sum()
    }
    /// Obsah súboru 1. oddielu zo zálohy.
    pub fn prvy(&self, meno: &str) -> Option<&[u8]> {
        self.prvy.iter().find(|p| p.0.eq_ignore_ascii_case(meno)).map(|p| p.1.as_slice())
    }
}

/// Zápis so súčasným odtlačkom.
struct SOdtlackom<W: Write> {
    w: W,
    h: Hasovac,
    n: u64,
    hotovo: u64,
}

/// Odtlačok súboru na PC (čítanie po 4 MiB).
pub fn odtlacok_suboru(p: &Path) -> std::io::Result<(String, u64)> {
    let mut f = File::open(p)?;
    let mut h = Hasovac::novy();
    let mut b = vec![0u8; 4 << 20];
    let mut n = 0u64;
    loop {
        let k = f.read(&mut b)?;
        if k == 0 {
            break;
        }
        h.pridaj(&b[..k]);
        n += k as u64;
    }
    Ok((h.dokonci().to_string(), n))
}

/// Dátum a čas do mena priečinka (`2026-12-14_19-05-33`, miestny čas ako mená obrazov – KORENE `cas::miestny`).
fn datum_cas(unix_s: u64) -> String {
    let (r, m, d, h, mi) = sklenik_korene::cas::miestny(unix_s as i64);
    format!("{r:04}-{m:02}-{d:02}_{h:02}-{mi:02}-{:02}", unix_s % 60)
}

/// **Krok 2:** záloha karty `disk` podľa `plan` do `koren\<kód>\<dátum_čas>\`; každý súbor sa po zápise prečíta z PC
/// späť a porovná odtlačkom. `priebeh(hotovo, spolu)` v bajtoch (zápis + kontrola).
pub fn zalohuj<D: Read + Seek>(
    disk: &mut D,
    plan: &Plan,
    koren: &Path,
    unix_s: u64,
    priebeh: &mut dyn FnMut(u64, u64),
) -> Result<Zaloha, String> {
    let z = zk::druhy_oddiel(disk).ok_or("na karte už nie je 2. oddiel")?;
    let zv = zk::Zvazok::otvor(disk, &z)?;
    let mut priecinok = koren.join(&plan.kod).join(datum_cas(unix_s));
    for i in 2.. {
        if !priecinok.exists() {
            break;
        }
        priecinok = koren.join(&plan.kod).join(format!("{}-{i}", datum_cas(unix_s)));
    }
    let pc = |e: std::io::Error, p: &Path| format!("{}: {e}", p.display());
    std::fs::create_dir_all(priecinok.join(DRUHY)).map_err(|e| pc(e, &priecinok))?;
    let mut zaloha = Zaloha {
        priecinok: priecinok.clone(),
        subory: Vec::new(),
        prvy: plan.prvy.clone(),
        kluc: plan.kluc.clone(),
    };
    let spolu = 2 * plan.zachovat.iter().map(|p| p.dlzka).sum::<u64>();
    let mut hotovo = 0u64;
    for p in &plan.zachovat {
        let s = SuborZalohy { cesta: p.cesta.clone(), dlzka: p.dlzka, cas: p.cas, odtlacok: String::new() };
        let ciel = zaloha.na_pc(&s);
        if let Some(r) = ciel.parent() {
            std::fs::create_dir_all(r).map_err(|e| pc(e, r))?;
        }
        let f = File::create(&ciel).map_err(|e| pc(e, &ciel))?;
        let mut w =
            SOdtlackom { w: std::io::BufWriter::with_capacity(4 << 20, f), h: Hasovac::novy(), n: 0, hotovo };
        let mut pr = |h: u64| priebeh(h, spolu);
        zv.citaj_subor(disk, p, &mut ZapisSPriebehom { w: &mut w, priebeh: &mut pr })?;
        let SOdtlackom { w: buf, h, n, hotovo: h2, .. } = w;
        hotovo = h2;
        let f = buf.into_inner().map_err(|e| pc(e.into_error(), &ciel))?;
        f.sync_all().map_err(|e| pc(e, &ciel))?;
        if n != p.dlzka {
            return Err(format!("záloha: súbor má {n} B namiesto {} B", p.dlzka));
        }
        let odtlacok = h.dokonci().to_string();
        // kontrola čítaním z PC
        let (na_pc, dlzka) = odtlacok_suboru(&ciel).map_err(|e| pc(e, &ciel))?;
        if na_pc != odtlacok || dlzka != p.dlzka {
            return Err(format!(
                "záloha na PC sa nezhoduje s kartou ({}) – disk PC môže byť chybný",
                ciel.display()
            ));
        }
        hotovo += p.dlzka;
        priebeh(hotovo, spolu);
        zaloha.subory.push(SuborZalohy { odtlacok, ..s });
    }
    if !plan.prvy.is_empty() {
        std::fs::create_dir_all(priecinok.join(PRVY)).map_err(|e| pc(e, &priecinok))?;
    }
    for (m, b) in &plan.prvy {
        let ciel = priecinok.join(PRVY).join(m);
        std::fs::write(&ciel, b).map_err(|e| pc(e, &ciel))?;
        if std::fs::read(&ciel).map_err(|e| pc(e, &ciel))? != *b {
            return Err(format!("záloha na PC sa nezhoduje s kartou ({})", ciel.display()));
        }
    }
    let mut t = format!("{ZNACKA}\r\nkod={}\r\ncas_unix={unix_s}\r\n", plan.kod);
    t += &format!(
        "vynechane={} súborov, {} B (merania a dočasné súbory)\r\n",
        plan.vynechanych.0, plan.vynechanych.1
    );
    for (m, _) in &plan.prvy {
        t += &format!("prvy={m}\r\n");
    }
    if let NaStarejKarte::Je(k) = &zaloha.kluc {
        kluce_pc::uloz(&priecinok.join(KLUCE), k)?;
        t += &format!("kluc_hlaseni={}\r\n", k.pseudonym());
    }
    for s in &zaloha.subory {
        t += &format!("subor={}\t{}\t{}\t{}\t{}\r\n", s.odtlacok, s.dlzka, s.cas.0, s.cas.1, s.cesta);
    }
    let zoznam = priecinok.join(ZOZNAM);
    File::create(&zoznam)
        .and_then(|mut f| f.write_all(t.as_bytes()).and_then(|()| f.sync_all()))
        .map_err(|e| pc(e, &zoznam))?;
    Ok(zaloha)
}

/// Zápis s priebehom (bajty od začiatku zálohy).
struct ZapisSPriebehom<'a, W: Write> {
    w: &'a mut SOdtlackom<W>,
    priebeh: &'a mut dyn FnMut(u64),
}

impl<W: Write> Write for ZapisSPriebehom<'_, W> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.w.w.write_all(b)?;
        self.w.h.pridaj(b);
        self.w.n += b.len() as u64;
        self.w.hotovo += b.len() as u64;
        (self.priebeh)(self.w.hotovo);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.w.w.flush()
    }
}

/// Záloha z priečinka (zoznam [`ZOZNAM`]); skontroluje, že každý súbor na PC je a má svoju dĺžku (odtlačok sa
/// overí pri vrátení na kartu).
pub fn nacitaj(priecinok: &Path) -> Result<Zaloha, String> {
    let zoznam = priecinok.join(ZOZNAM);
    let t = std::fs::read_to_string(&zoznam).map_err(|e| format!("{}: {e}", zoznam.display()))?;
    if !t.starts_with(ZNACKA) {
        return Err(format!("{} nie je zoznam zálohy karty", zoznam.display()));
    }
    let mut z = Zaloha {
        priecinok: priecinok.to_path_buf(),
        subory: Vec::new(),
        prvy: Vec::new(),
        kluc: NaStarejKarte::Nie,
    };
    for r in t.lines() {
        if let Some(m) = r.strip_prefix("prvy=") {
            let p = priecinok.join(PRVY).join(m);
            let b = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            z.prvy.push((m.to_string(), b));
        } else if let Some(p) = r.strip_prefix("kluc_hlaseni=") {
            let k = kluce_pc::nacitaj(&priecinok.join(KLUCE), p)?;
            z.kluc = NaStarejKarte::Je(k.ok_or("v zálohe chýba kľúč hlásení krabičky")?);
        } else if let Some(v) = r.strip_prefix("subor=") {
            let c: Vec<&str> = v.splitn(5, '\t').collect();
            let zle = || format!("{}: zlý riadok zoznamu", zoznam.display());
            if c.len() != 5 || c[0].len() != 64 {
                return Err(zle());
            }
            let cislo = |s: &str| s.parse::<u64>().map_err(|_| zle());
            let s = SuborZalohy {
                cesta: c[4].to_string(),
                dlzka: cislo(c[1])?,
                cas: (cislo(c[2])? as u16, cislo(c[3])? as u16),
                odtlacok: c[0].to_string(),
            };
            if s.cesta.split('/').any(|x| !platne_vo_windows(x)) {
                return Err(zle());
            }
            let na_pc = z.na_pc(&s);
            let d = std::fs::metadata(&na_pc).map_err(|e| format!("{}: {e}", na_pc.display()))?.len();
            if d != s.dlzka {
                return Err(format!("{}: má {d} B, v zozname {} B", na_pc.display(), s.dlzka));
            }
            z.subory.push(s);
        }
    }
    Ok(z)
}

/// Základ mena slotu (R429: `meno-1`, `meno-2` sú dva sloty toho istého zápisu) – bez ohľadu na veľkosť písmen.
fn zaklad_slotu(cesta: &str) -> String {
    let c = cesta.to_lowercase();
    match c.strip_suffix("-1").or_else(|| c.strip_suffix("-2")) {
        Some(z) => z.to_string(),
        None => c,
    }
}

/// Súbor zálohy na vrátenie na kartu: cesta na PC a údaje zo zoznamu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NaVratenie {
    pub na_pc: PathBuf,
    pub s: SuborZalohy,
}

/// **Krok 3:** súbory zálohy, ktoré sa vrátia na 2. oddiel – bez tých, ktoré prináša nový zdroj (`nove` – cesty;
/// aj druhý slot toho istého zápisu, R429).
pub fn na_vratenie(z: &Zaloha, nove: &[&str]) -> Vec<NaVratenie> {
    let nove: std::collections::HashSet<String> = nove.iter().map(|c| zaklad_slotu(c)).collect();
    z.subory
        .iter()
        .filter(|s| !nove.contains(&zaklad_slotu(&s.cesta)))
        .map(|s| NaVratenie { na_pc: z.na_pc(s), s: s.clone() })
        .collect()
}

/// **H364:** súhlas s hláseniami chýb sa dáva na krabičke – odpoveď z TV (`hlasenia_von=` v slote nastavení Domova
/// `ORCHIDEA/NASTAVENIA/DOMOV/nastavenia-1|2`) sa na prepísaný kľúč **neprenesie** (krabička sa pri prvom štarte
/// opýta znova, ak to Zapisovač zapol). Vráti oba sloty zo zálohy na PC ako súbory z pamäte – bez riadku
/// `hlasenia_von=` (KORENE [`zk::bez_odpovede_hlaseni`]), ostatné nastavenia na TV ostanú; nič, keď v nich riadok nie
/// je (potom sa vrátia bajt po bajte ako doteraz) alebo keď ich prináša nový zdroj (`nove`).
pub fn bez_odpovede_tv(z: &Zaloha, nove: &[&str]) -> Vec<(String, Vec<u8>)> {
    const SLOT: &str = "orchidea/nastavenia/domov/nastavenia";
    if nove.iter().any(|c| zaklad_slotu(c) == SLOT) {
        return Vec::new();
    }
    let mut zmena = false;
    let mut v = Vec::new();
    for s in z.subory.iter().filter(|s| zaklad_slotu(&s.cesta) == SLOT && s.dlzka <= 1 << 20) {
        let Ok(d) = std::fs::read(z.na_pc(s)) else { return Vec::new() };
        match zk::bez_odpovede_hlaseni(&s.cesta, &d) {
            Some(n) => {
                zmena = true;
                v.push((s.cesta.clone(), n));
            }
            None => v.push((s.cesta.clone(), d)),
        }
    }
    if zmena { v } else { Vec::new() }
}

/// **Krok 4:** `SKLENIK.TXT` (ak `aj_sklenik` – v okne nie je nové meno ani Wi-Fi), `API-TOKENY.TXT` (ak
/// `aj_tokeny` – nezapisujú sa nové z PC) a **H357** `POLOHA.TXT` (obec kľúča u používateľa – vždy) zo zálohy do koreňa 1. oddielu karty (KORENE `zapis_do_korena` – disk po
/// sektoroch, kontrola čítaním). `rele` – vlastné relé hlásení do `SKLENIK.TXT` karty pre používateľa (H501). Vráti mená
/// vrátených súborov.
pub fn vrat_prvy<D: Read + Write + Seek>(
    disk: &mut D,
    z: &Zaloha,
    aj_sklenik: bool,
    aj_tokeny: bool,
    rele: Option<&sklenik_karta::ReleHlaseni>,
    unix_s: i64,
) -> Result<Vec<&'static str>, String> {
    let zaklad = oddiel::citaj_sektor(disk, 0)
        .ok()
        .and_then(|m| oddiel::zaznamy(&m))
        .map(|t| u64::from(t[0].zaciatok) * oddiel::SEKTOR)
        .ok_or("karta nemá tabuľku oddielov")?;
    let mut v = Vec::new();
    for (meno, vratit) in zk::SUBORY_PRVEHO {
        // H357: obec (POLOHA.TXT) vždy – nová obec z okna sa zapíše až po zápise obrazu a starú prepíše
        let chce = vratit
            && match meno {
                "SKLENIK.TXT" => aj_sklenik,
                "API-TOKENY.TXT" => aj_tokeny,
                _ => true,
            };
        if let (true, Some(b)) = (chce, z.prvy(meno)) {
            // H501: do zachovaného SKLENIK.TXT karty pre používateľa patrí terajšie relé hlásení z počítača
            let text = String::from_utf8_lossy(b);
            let s_rele = rele
                .filter(|_| meno == "SKLENIK.TXT" && sklenik_karta::rezim_pouzivatela_v_texte(&text))
                .map(|r| r.do_textu(&text));
            let b = s_rele.as_deref().map_or(b, str::as_bytes);
            oddiel::zapis_do_korena(disk, zaklad, meno, Some(b), unix_s)
                .map_err(|e| format!("{meno}: {e}"))?;
            v.push(meno);
        }
    }
    Ok(v)
}

/// Riadok do okna a výstupu (bez mien súborov).
pub fn popis(z: &Zaloha, vratene: usize, prvy: &[&str]) -> String {
    format!(
        concat!(
            "zachované údaje starej karty: súborov {} ({}), na 1. oddiel ",
            "{} – skontrolované odtlačkom; záloha na PC: {}"
        ),
        vratene,
        crate::disk::velkost(z.bajtov()),
        if prvy.is_empty() { "–".to_string() } else { prvy.join(", ") },
        z.priecinok.display()
    )
}

/// Text pri zlyhaní – kde je záloha a čo robiť.
pub fn text_ostala(priecinok: &Path) -> String {
    format!(
        concat!(
            "Záloha údajov starej karty ostala na PC: ",
            "{0} – kartu zapíšte znova (Zapisovač zálohu použije sám; príkaz: sadic zapis <obraz> <disk> zachovat-z=",
            "\"{0}\")"
        ),
        priecinok.display()
    )
}

/// Zapamätá nedokončenú zálohu pre disk (`model`, `velkost`) v priečinku záloh.
pub fn zapamataj_nedokoncenu(koren: &Path, z: &Zaloha, model: &str, velkost: u64) -> std::io::Result<()> {
    let t = format!("priecinok={}\r\nmodel={model}\r\nvelkost={velkost}\r\n", z.priecinok.display());
    std::fs::write(koren.join(NEDOKONCENA), t)
}

/// Nedokončená záloha pre ten istý disk (model a veľkosť), ak je.
pub fn nedokoncena(koren: &Path, model: &str, velkost: u64) -> Option<PathBuf> {
    let t = std::fs::read_to_string(koren.join(NEDOKONCENA)).ok()?;
    let hodnota = |k: &str| t.lines().find_map(|r| r.strip_prefix(k)).map(str::trim);
    (hodnota("model=")? == model.trim() && hodnota("velkost=")? == velkost.to_string())
        .then(|| PathBuf::from(hodnota("priecinok=").unwrap_or_default()))
        .filter(|p| p.join(ZOZNAM).is_file())
}

/// Úspech: značka v zálohe a nedokončená preč.
pub fn oznac_hotovo(koren: &Path, z: &Zaloha, text: &str) {
    let _ = std::fs::write(z.priecinok.join(HOTOVO), format!("{text}\r\n"));
    if nedokoncena_cesta(koren).is_some_and(|p| p == z.priecinok) {
        let _ = std::fs::remove_file(koren.join(NEDOKONCENA));
    }
}

fn nedokoncena_cesta(koren: &Path) -> Option<PathBuf> {
    let t = std::fs::read_to_string(koren.join(NEDOKONCENA)).ok()?;
    t.lines().find_map(|r| r.strip_prefix("priecinok=")).map(|p| PathBuf::from(p.trim()))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::io::SeekFrom;

    /// H263: záložné rozloženie 1 GiB zo skutočného obrazu karty z CI (sklenik.yml – nezávislí rozhodcovia fsck.fat,
    /// mtools a sfdisk skontrolujú výstup): záplaty ako v Zapisovači, výstup = obraz so záplatami.
    #[test]
    #[ignore]
    fn h263_zalozne_rozlozenie_z_obrazu() {
        let (Ok(o), Ok(v)) = (std::env::var("SADIC_H263_OBRAZ"), std::env::var("SADIC_H263_VYSTUP")) else {
            return;
        };
        let mut b = std::fs::read(&o).unwrap();
        let z =
            sklenik_karta::zaplaty_prveho_oddielu(&mut std::io::Cursor::new(&b), sklenik_karta::PRVY_1_GIB)
                .unwrap();
        sklenik_karta::uplatni(&z, 0, &mut b);
        std::fs::write(&v, &b).unwrap();
        println!("H263 záložné rozloženie 1 GiB: {} záplat, obraz {} MiB", z.len(), b.len() >> 20);
    }

    /// Karta „8 GB“ (skutočne 7,4 GiB).
    const KARTA: u64 = 15_523_840;
    const UNIX: u64 = 1_797_250_000;

    fn docasny(meno: &str) -> PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("sadic-h263-{meno}-{n}"));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn obsah(cesta: &str, n: u64) -> Vec<u8> {
        let s = cesta.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
        (0..n).map(|i| ((i as u32).wrapping_mul(2_654_435_761) ^ s).to_le_bytes()[1]).collect()
    }

    /// Súbory 2. oddielu starej karty (cesta, dĺžka).
    const STARE: [(&str, u64); 10] = [
        ("ORCHIDEA/NASTAVENIA/S3/prihlasenie-1", 700),
        ("ORCHIDEA/NASTAVENIA/DOMOV/zberac-1", 300),
        ("ORCHIDEA/NASTAVENIA/DOMOV/zberac-2", 310),
        ("ORCHIDEA/REGISTER/TITULY.TXT", 20_000),
        ("ORCHIDEA/ALBUM/sukromne/0123456789abcdef.jpg", 150_000),
        ("ORCHIDEA/PAMAT/PLAGATY/f-123.jpg", 30_000),
        ("HYBRID/data.img", 3 << 20),
        ("HYBRID/debian13-arm64.sqfs", 2 << 20),
        ("MERANIA/03 X96 – meranie č. 1.txt", 99),
        ("Čítaj ma – prázdny súbor.txt", 0),
    ];

    /// **Skúška celého postupu na virtuálnom disku** (riedky súbor ako karta 8 GB): stará karta 256 MiB alebo
    /// 1 GiB s 2. oddielom → záloha na PC → obraz 4 GiB (aj záložné rozloženie 1 GiB) → 2. oddiel s údajmi zo
    /// zálohy (KORENE) → SKLENIK.TXT a API-TOKENY.TXT na 1. oddiel; aj karta s hybridom (ZIP s novým hybridným
    /// obrazom – ten má prednosť pred starým). Nakoniec úplná kontrola FAT oboch oddielov.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h263_prepisanie_karty_so_zachovanim() {
        // (prvý oddiel starej karty, klaster, karta s hybridom, záložné rozloženie 1 GiB)
        for (stara, klaster, hybrid, zalozne) in [
            (524_288u64, 1u64, false, false),
            (2_097_152, 8, false, false),
            (2_097_152, 8, true, false),
            (524_288, 1, true, true),
        ] {
            let k = docasny(&format!("{stara}-{hybrid}-{zalozne}"));
            let cesta = k.join("karta.img");
            let mut f = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(&cesta)
                .unwrap();
            // stará karta: 1. oddiel so SKLENIK.TXT (meno) a API-TOKENY.TXT, 2. oddiel so súbormi krabičky
            let mut o = sklenik_karta::skusobny_obraz_skrateny(8192, stara, klaster);
            let mut c = std::io::Cursor::new(&mut o);
            for z in sklenik_karta::zaplaty_nastavenia(&mut c, "meno=03-x96\nwifi=Domov\n").unwrap() {
                let n = z.data.len();
                o[z.posun as usize..z.posun as usize + n].copy_from_slice(&z.data);
            }
            f.write_all(&o).unwrap();
            #[cfg(target_os = "windows")]
            crate::windows::riedky(&f);
            f.set_len(KARTA * 512).unwrap();
            oddiel::zapis_do_korena(
                &mut f,
                8192 * 512,
                "API-TOKENY.TXT",
                Some(b"tmdb=tajne\n"),
                1_797_000_000,
            )
            .unwrap();
            let z = oddiel::vytvor(&mut f, KARTA, 0x0300_0001, oddiel::MENOVKA_KARTY, &mut |f| f.sync_all())
                .unwrap();
            let subory: Vec<oddiel::SuborNaOddiel> = STARE
                .iter()
                .map(|(c, n)| oddiel::SuborNaOddiel {
                    cesta: (*c).into(),
                    dlzka: *n,
                    cas: Some((0x5B8E, 0x9C20)),
                })
                .collect();
            oddiel::zapis_subory(&mut f, &z, 1_797_000_000, &subory, &mut |i, w| {
                w.write_all(&obsah(STARE[i].0, STARE[i].1))
            })
            .unwrap();
            // 1. zistenie
            let plan = zisti(&mut f).unwrap().expect("stará karta má 2. oddiel");
            assert_eq!(plan.kod, "03-x96-03000001");
            assert_eq!(plan.zachovat.len(), 9, "aj plagáty (H511), bez meraní");
            assert_eq!(plan.vynechanych, (1, 99));
            // karta s hybridom: starý hybridný obraz sa nezálohuje (ZIP prinesie nový)
            let mut plan = plan;
            if hybrid {
                plan.bez_novych(&["hybrid/DEBIAN13-arm64.sqfs", "HYBRID/doplnky/balik_2.0_arm64.deb"]);
                assert_eq!((plan.zachovat.len(), plan.vynechanych.0), (8, 2));
            }
            assert_eq!(
                plan.prvy.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(),
                ["SKLENIK.TXT", "API-TOKENY.TXT"]
            );
            assert!(over_miesto_pc(&plan, Some(100 << 20), &k).unwrap_err().contains("nič sa nezapísalo"));
            assert!(
                over_miesto_pc(&plan, Some(1 << 30), &k).is_ok() && over_miesto_pc(&plan, None, &k).is_ok()
            );
            let novy_koniec = if zalozne { 1028u64 << 20 } else { 4100 << 20 };
            let dlzky: Vec<u64> = plan.zachovat.iter().map(|p| p.dlzka).collect();
            over_miesto_karty(&dlzky, &[2 << 20], novy_koniec, KARTA * 512).unwrap();
            assert!(
                over_miesto_karty(&dlzky, &[], 4100 << 20, 6144 << 20).unwrap_err().contains("aspoň 8 GB")
            );
            assert!(
                over_miesto_karty(&dlzky, &[4_000_000_000], 4100 << 20, KARTA * 512)
                    .unwrap_err()
                    .contains("nezmestia")
            );
            // 2. záloha na PC (a znova načítaná zo zoznamu)
            let koren = k.join(PRIECINOK);
            let mut posledny = (0, 0);
            let zal = zalohuj(&mut f, &plan, &koren, UNIX, &mut |h, n| posledny = (h, n)).unwrap();
            assert_eq!(posledny.0, posledny.1, "priebeh do 100 %");
            assert!(zal.priecinok.starts_with(koren.join("03-x96-03000001")));
            assert_eq!(
                std::fs::read(zal.priecinok.join(PRVY).join("API-TOKENY.TXT")).unwrap(),
                b"tmdb=tajne\n"
            );
            let znova = nacitaj(&zal.priecinok).unwrap();
            assert_eq!((znova.subory.clone(), znova.prvy.clone()), (zal.subory.clone(), zal.prvy.clone()));
            zapamataj_nedokoncenu(&koren, &zal, "Kingston SD", KARTA * 512).unwrap();
            assert_eq!(nedokoncena(&koren, "Kingston SD", KARTA * 512), Some(zal.priecinok.clone()));
            assert_eq!(nedokoncena(&koren, "iná karta", KARTA * 512), None);
            // 3. nový obraz s prvým oddielom 4 GiB (zápis Zapisovača: len použitá časť; záložne skrátený na 1 GiB)
            let mut novy = sklenik_karta::skusobny_obraz_skrateny(8192, 8_388_608, 8);
            if zalozne {
                let z = sklenik_karta::zaplaty_prveho_oddielu(&mut std::io::Cursor::new(&novy), 2_097_152)
                    .unwrap();
                sklenik_karta::uplatni(&z, 0, &mut novy);
            }
            f.seek(SeekFrom::Start(0)).unwrap();
            f.write_all(&novy).unwrap();
            assert!(zisti(&mut f).unwrap().is_none(), "nový obraz – 2. oddiel ešte nie je");
            let zdroj = if hybrid {
                let z = crate::obraz_s2::skusky::zip_ulozeny(&[
                    ("HYBRID/debian13-arm64.sqfs", &obsah("nový hybrid", 1 << 20)),
                    ("HYBRID/doplnky/balik_2.0_arm64.deb", &obsah("balík", 5000)),
                ]);
                std::fs::write(k.join("karta.zip"), z).unwrap();
                k.join("karta.zip")
            } else {
                std::fs::write(k.join("obraz.img"), &novy).unwrap();
                k.join("obraz.img")
            };
            let z_pc = vec![("ORCHIDEA/NASTAVENIA/DOMOV/zberac-1".to_string(), b"novsie z PC".to_vec())];
            let v = crate::zip::druhy_oddiel_s_hybridom(
                &mut f,
                KARTA,
                0x4263_0001,
                &zdroj,
                &z_pc,
                Some(&zal),
                UNIX as i64,
                &mut |_, _| {},
                &mut |f| f.sync_all(),
            );
            assert_eq!(v.chyba(), None);
            assert_eq!(
                v.zachovane,
                Some(Ok(if hybrid { 6 } else { 7 })),
                "bez slotov DOMOV (z PC) a starého hybridu"
            );
            let z2 = v.oddiel.unwrap();
            assert_eq!(z2.zaciatok, if zalozne { 2_105_344 } else { 8_396_800 });
            // H513: zápis zlyhal pred krokom 4 – ďalší pokus vezme nastavenia z prvej zálohy, nie prázdne z obrazu
            if !hybrid {
                let mut po = zisti(&mut f).unwrap().unwrap();
                let mut ina = zal.clone();
                ina.subory.iter_mut().for_each(|s| s.dlzka += 1);
                assert!(!po.nastavenia_z(&ina), "iná karta");
                assert!(po.nastavenia_z(&zal) && po.prvy == zal.prvy);
                assert!(!po.nastavenia_z(&zal), "nastavenia už má");
            }
            // 4. 1. oddiel: SKLENIK.TXT a API-TOKENY.TXT zo starej karty
            assert_eq!(
                vrat_prvy(&mut f, &zal, true, true, None, UNIX as i64).unwrap(),
                ["SKLENIK.TXT", "API-TOKENY.TXT"]
            );
            assert!(
                zk::subor_prveho(&mut f, "SKLENIK.TXT").unwrap().starts_with(b"meno=03-x96\nwifi=Domov\n")
            );
            assert_eq!(zk::subor_prveho(&mut f, "API-TOKENY.TXT").unwrap(), b"tmdb=tajne\n");
            // obsah novej karty: údaje starej karty bajt po bajte, nový zdroj má prednosť
            let zv = zk::Zvazok::otvor(&mut f, &z2).unwrap();
            let na_karte = zv.subory(&mut f).unwrap();
            let citaj = |f: &mut File, c: &str| {
                let p = na_karte.iter().find(|p| p.cesta == c)?;
                let mut w = Vec::new();
                zv.citaj_subor(f, p, &mut w).unwrap();
                Some((w, p.cas))
            };
            for (c, n) in STARE {
                let ocakavane = match c {
                    "MERANIA/03 X96 – meranie č. 1.txt" => None,
                    "ORCHIDEA/NASTAVENIA/DOMOV/zberac-2" => None,
                    "ORCHIDEA/NASTAVENIA/DOMOV/zberac-1" => Some(b"novsie z PC".to_vec()),
                    "HYBRID/debian13-arm64.sqfs" if hybrid => Some(obsah("nový hybrid", 1 << 20)),
                    _ => Some(obsah(c, n)),
                };
                let skutocne = citaj(&mut f, c);
                assert_eq!(skutocne.as_ref().map(|s| &s.0), ocakavane.as_ref(), "{c}");
                if ocakavane.as_ref().is_some_and(|o| *o == obsah(c, n)) {
                    assert_eq!(skutocne.unwrap().1, (0x5B8E, 0x9C20), "{c}: pôvodný čas zmeny");
                }
            }
            assert_eq!(citaj(&mut f, "HYBRID/doplnky/balik_2.0_arm64.deb").is_some(), hybrid);
            crate::obraz_s2::skusky::bez_chyb(&mut f, 0);
            crate::obraz_s2::skusky::bez_chyb(&mut f, 1);
            oznac_hotovo(&koren, &zal, "hotovo");
            assert!(zal.priecinok.join(HOTOVO).is_file() && !koren.join(NEDOKONCENA).exists());
            drop(f);
            let _ = std::fs::remove_dir_all(&k);
        }
    }

    /// **H357:** „Zachovať nastavenia“ s kľúčom u používateľa (`rezim=pouzivatel`): po prepísaní novým obrazom
    /// u používateľa ostane IPTV a adresa S3 (`API-TOKENY.TXT`), obec (`POLOHA.TXT` – vráti sa vždy, aj keď sa
    /// zapisujú nové tokeny), `rezim=pouzivatel` a `hlasenia_von=ano` (`SKLENIK.TXT`) aj spárovanie S3 a nastavenia
    /// IPTV a Domova na 2. oddiele.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h357_zachovanie_kluca_pouzivatela() {
        let k = docasny("pouzivatel");
        let cesta = k.join("kluc.img");
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&cesta)
            .unwrap();
        let s_nastavenim = |prvy: u64, n: &sklenik_karta::Nastavenie| {
            let mut o = sklenik_karta::skusobny_obraz_skrateny(8192, prvy, 8);
            let mut c = std::io::Cursor::new(&mut o);
            for z in sklenik_karta::zaplaty_nastavenia(&mut c, &n.text()).unwrap() {
                let d = z.data.len();
                o[z.posun as usize..z.posun as usize + d].copy_from_slice(&z.data);
            }
            o
        };
        // starý kľúč u používateľa: súhlas s hláseniami áno, IPTV a S3, obec, 2. oddiel so spárovaním S3
        let stary =
            sklenik_karta::Nastavenie { pouzivatel: true, hlasenia_von: Some(true), ..Default::default() };
        f.write_all(&s_nastavenim(2_097_152, &stary)).unwrap();
        #[cfg(target_os = "windows")]
        crate::windows::riedky(&f);
        f.set_len(KARTA * 512).unwrap();
        let tokeny = b"iptv_server=http://iptv.example:8080\niptv_meno=rodina\niptv_heslo=tajne\ns3_adresa=http://s3.example\n";
        let poloha = b"obec=Trnava sirka=48.4 dlzka=17.6\n";
        oddiel::zapis_do_korena(&mut f, 8192 * 512, "API-TOKENY.TXT", Some(tokeny), 1_797_000_000).unwrap();
        oddiel::zapis_do_korena(&mut f, 8192 * 512, "POLOHA.TXT", Some(poloha), 1_797_000_000).unwrap();
        let z =
            oddiel::vytvor(&mut f, KARTA, 0x0357_0001, oddiel::MENOVKA_KARTY, &mut |f| f.sync_all()).unwrap();
        const DRUHE: [(&str, u64); 4] = [
            ("ORCHIDEA/NASTAVENIA/S3/prihlasenie-1", 700),
            ("ORCHIDEA/NASTAVENIA/S3/server-1", 60),
            ("ORCHIDEA/NASTAVENIA/IPTV/zdroj-1", 400),
            ("ORCHIDEA/NASTAVENIA/DOMOV/pocasie-1", 120),
        ];
        // H499: kľúč hlásení krabičky a číslo poslednej správy
        let kluc = KlucKrabicky::novy(&std::array::from_fn(|i| (i as u8).wrapping_mul(67) ^ 0x4e)).unwrap();
        let text_kluca = kluc.do_textu();
        let cislo: &[u8] = b"pocitadlo=1798718400\n";
        let hlasenia =
            [("ORCHIDEA/HLASENIA/KLUC.TXT", &text_kluca[..]), ("ORCHIDEA/HLASENIA/POCITADLO.TXT", cislo)];
        let dlzky = DRUHE.into_iter().chain(hlasenia.iter().map(|(c, d)| (*c, d.len() as u64)));
        let subory: Vec<oddiel::SuborNaOddiel> = dlzky
            .map(|(c, n)| oddiel::SuborNaOddiel { cesta: c.into(), dlzka: n, cas: Some((0x5B8E, 0x9C20)) })
            .collect();
        oddiel::zapis_subory(&mut f, &z, 1_797_000_000, &subory, &mut |i, w| match DRUHE.get(i) {
            Some((c, n)) => w.write_all(&obsah(c, *n)),
            None => w.write_all(hlasenia[i - DRUHE.len()].1),
        })
        .unwrap();
        // 1. zistenie a záloha
        let plan = zisti(&mut f).unwrap().expect("kľúč má 2. oddiel");
        assert_eq!(
            plan.prvy.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(),
            ["SKLENIK.TXT", "API-TOKENY.TXT", "POLOHA.TXT"]
        );
        assert_eq!(plan.zachovat.len(), DRUHE.len() + 1, "kľúč hlásení nie je medzi obyčajnými súbormi");
        assert!(matches!(&plan.kluc, NaStarejKarte::Je(k) if k.rovnaky(&kluc)));
        let koren = k.join(PRIECINOK);
        let zal = zalohuj(&mut f, &plan, &koren, UNIX, &mut |_, _| {}).unwrap();
        // H499: v zálohe je kľúč len v chránenom priečinku a dá sa z nej načítať (ďalší zápis po zlyhaní)
        assert!(!zal.priecinok.join(DRUHY).join("ORCHIDEA").join("HLASENIA").join("KLUC.TXT").exists());
        let zal = nacitaj(&zal.priecinok).unwrap();
        assert!(matches!(&zal.kluc, NaStarejKarte::Je(k) if k.rovnaky(&kluc)));
        let na_pc = k.join("KLUCE");
        let kluc_na_kartu = crate::kluc_hlaseni::pre_zapis(Some(&zal), true, Some(&na_pc), || unreachable!());
        assert!(crate::kluc_hlaseni::bude_pouzivatel(Some(&zal), true, false));
        assert!(!crate::kluc_hlaseni::bude_pouzivatel(Some(&zal), false, false));
        assert!(kluce_pc::nacitaj(&na_pc, kluc.pseudonym()).unwrap().unwrap().rovnaky(&kluc));
        // 2. nový obraz u používateľa (súhlas nie – predvolené) cez celý kľúč
        let novy =
            s_nastavenim(8_388_608, &sklenik_karta::Nastavenie { pouzivatel: true, ..Default::default() });
        f.seek(SeekFrom::Start(0)).unwrap();
        f.write_all(&novy).unwrap();
        std::fs::write(k.join("obraz.img"), &novy).unwrap();
        let v = crate::zip::druhy_oddiel_s_hybridom(
            &mut f,
            KARTA,
            0x0357_0002,
            &k.join("obraz.img"),
            &[kluc_na_kartu.subor().unwrap()],
            Some(&zal),
            UNIX as i64,
            &mut |_, _| {},
            &mut |f| f.sync_all(),
        );
        assert_eq!(v.chyba(), None);
        assert_eq!((v.zachovane, v.dalsie), (Some(Ok(DRUHE.len() + 1)), Some(Ok(1))));
        // 3. 1. oddiel: nové tokeny z okna → API-TOKENY.TXT sa nevráti, obec áno
        assert_eq!(
            vrat_prvy(&mut f, &zal, true, false, None, UNIX as i64).unwrap(),
            ["SKLENIK.TXT", "POLOHA.TXT"]
        );
        // bez nových tokenov všetko
        assert_eq!(
            vrat_prvy(&mut f, &zal, true, true, None, UNIX as i64).unwrap(),
            ["SKLENIK.TXT", "API-TOKENY.TXT", "POLOHA.TXT"]
        );
        let sk = zk::subor_prveho(&mut f, "SKLENIK.TXT").unwrap();
        let (n, _) = sklenik_karta::NastavenieZariadenia::z_textu(&String::from_utf8_lossy(&sk));
        assert!(n.pouzivatel, "rezim=pouzivatel ostal");
        // H501: relé z počítača sa doplní do zachovaného SKLENIK.TXT, ostatné ostane
        let r = sklenik_karta::ReleHlaseni::nove("https://rele.example.org", "skusobna_tema-0123456789ABCD")
            .unwrap();
        vrat_prvy(&mut f, &zal, true, false, Some(&r), UNIX as i64).unwrap();
        let s_rele = zk::subor_prveho(&mut f, "SKLENIK.TXT").unwrap();
        assert!(s_rele.starts_with(sk.trim_ascii_end()));
        let (m, _) = sklenik_karta::NastavenieZariadenia::z_textu(&String::from_utf8_lossy(&s_rele));
        assert_eq!(m, sklenik_karta::NastavenieZariadenia { hlasenia_rele2: Some(r), ..n.clone() });
        assert_eq!(n.hlasenia_von, Some(true), "súhlas s hláseniami ostal");
        assert_eq!(zk::subor_prveho(&mut f, "API-TOKENY.TXT").unwrap(), tokeny);
        assert_eq!(zk::subor_prveho(&mut f, "POLOHA.TXT").unwrap(), poloha);
        // 2. oddiel: spárovanie S3, IPTV a Domov bajt po bajte
        let z2 = v.oddiel.unwrap();
        let zv = zk::Zvazok::otvor(&mut f, &z2).unwrap();
        let na_karte = zv.subory(&mut f).unwrap();
        for (c, d) in hlasenia {
            let p = na_karte.iter().find(|p| p.cesta == c).unwrap_or_else(|| panic!("{c}"));
            let mut b = Vec::new();
            zv.citaj_subor(&mut f, p, &mut b).unwrap();
            assert_eq!(b, d, "{c}");
        }
        for (c, d) in DRUHE {
            let p = na_karte.iter().find(|p| p.cesta == c).unwrap_or_else(|| panic!("{c} chýba"));
            let mut w = Vec::new();
            zv.citaj_subor(&mut f, p, &mut w).unwrap();
            assert_eq!(w, obsah(c, d), "{c}");
        }
        crate::obraz_s2::skusky::bez_chyb(&mut f, 0);
        crate::obraz_s2::skusky::bez_chyb(&mut f, 1);
        drop(f);
        let _ = std::fs::remove_dir_all(&k);
    }

    /// **H364:** „Zachovať nastavenia“ **neprenesie odpoveď z TV** na hlásenia chýb – oba sloty nastavení Domova
    /// sa vrátia bez riadku `hlasenia_von=` (ostatné voľby na TV ostanú), ostatné súbory bajt po bajte; SKLENIK.TXT
    /// (`hlasenia_von=ano` = len „pri prvom štarte sa opýtať“) sa vráti ako doteraz.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h364_zachovanie_bez_odpovede_z_tv() {
        let slot = |poradie: u64, t: &str| {
            let mut v = b"OS3\x01".to_vec();
            v.extend_from_slice(&poradie.to_le_bytes());
            v.extend_from_slice(&(t.len() as u32).to_le_bytes());
            v.extend_from_slice(t.as_bytes());
            let c = sklenik_korene::zip::crc32(&v);
            v.extend_from_slice(&c.to_le_bytes());
            v
        };
        let k = docasny("h364");
        let cesta = k.join("kluc.img");
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&cesta)
            .unwrap();
        let s_nastavenim = |prvy: u64, n: &sklenik_karta::Nastavenie| {
            let mut o = sklenik_karta::skusobny_obraz_skrateny(8192, prvy, 8);
            let mut c = std::io::Cursor::new(&mut o);
            for z in sklenik_karta::zaplaty_nastavenia(&mut c, &n.text()).unwrap() {
                let d = z.data.len();
                o[z.posun as usize..z.posun as usize + d].copy_from_slice(&z.data);
            }
            o
        };
        let stary =
            sklenik_karta::Nastavenie { pouzivatel: true, hlasenia_von: Some(true), ..Default::default() };
        f.write_all(&s_nastavenim(2_097_152, &stary)).unwrap();
        #[cfg(target_os = "windows")]
        crate::windows::riedky(&f);
        f.set_len(KARTA * 512).unwrap();
        let z =
            oddiel::vytvor(&mut f, KARTA, 0x0364_0001, oddiel::MENOVKA_KARTY, &mut |f| f.sync_all()).unwrap();
        // na TV: novší slot s odpoveďou áno, starší bez nej (jazyk), počasie Domova
        let druhe: Vec<(&str, Vec<u8>)> = vec![
            ("ORCHIDEA/NASTAVENIA/DOMOV/nastavenia-1", slot(3, "# x\njazyk=cs\n")),
            (
                "ORCHIDEA/NASTAVENIA/DOMOV/nastavenia-2",
                slot(4, "# x\njazyk=cs\nhlasenia_von=ano\nvelkost_pisma=vacsie\n"),
            ),
            ("ORCHIDEA/NASTAVENIA/DOMOV/pocasie-1", obsah("ORCHIDEA/NASTAVENIA/DOMOV/pocasie-1", 120)),
        ];
        let subory: Vec<oddiel::SuborNaOddiel> = druhe
            .iter()
            .map(|(c, d)| oddiel::SuborNaOddiel { cesta: (*c).into(), dlzka: d.len() as u64, cas: None })
            .collect();
        oddiel::zapis_subory(&mut f, &z, 1_797_000_000, &subory, &mut |i, w| w.write_all(&druhe[i].1))
            .unwrap();
        let plan = zisti(&mut f).unwrap().expect("kľúč má 2. oddiel");
        let zal = zalohuj(&mut f, &plan, &k.join(PRIECINOK), UNIX, &mut |_, _| {}).unwrap();
        let novy = s_nastavenim(
            8_388_608,
            &sklenik_karta::Nastavenie { pouzivatel: true, hlasenia_von: Some(true), ..Default::default() },
        );
        f.seek(SeekFrom::Start(0)).unwrap();
        f.write_all(&novy).unwrap();
        std::fs::write(k.join("obraz.img"), &novy).unwrap();
        let v = crate::zip::druhy_oddiel_s_hybridom(
            &mut f,
            KARTA,
            0x0364_0002,
            &k.join("obraz.img"),
            &[],
            Some(&zal),
            UNIX as i64,
            &mut |_, _| {},
            &mut |f| f.sync_all(),
        );
        assert_eq!(v.chyba(), None);
        assert_eq!(v.zachovane, Some(Ok(3)), "všetky 3 súbory sa vrátili");
        assert_eq!(v.dalsie, None, "súbory z pamäte PC nepribudli");
        let z2 = v.oddiel.unwrap();
        let zv = zk::Zvazok::otvor(&mut f, &z2).unwrap();
        let na_karte = zv.subory(&mut f).unwrap();
        let citaj = |f: &mut std::fs::File, c: &str| {
            let p = na_karte.iter().find(|p| p.cesta == c).unwrap_or_else(|| panic!("{c} chýba"));
            let mut w = Vec::new();
            zv.citaj_subor(f, p, &mut w).unwrap();
            w
        };
        assert_eq!(
            citaj(&mut f, "ORCHIDEA/NASTAVENIA/DOMOV/nastavenia-2"),
            slot(4, "# x\njazyk=cs\nvelkost_pisma=vacsie\n"),
            "odpoveď z TV preč, ostatné voľby ostali"
        );
        assert_eq!(citaj(&mut f, "ORCHIDEA/NASTAVENIA/DOMOV/nastavenia-1"), slot(3, "# x\njazyk=cs\n"));
        assert_eq!(citaj(&mut f, "ORCHIDEA/NASTAVENIA/DOMOV/pocasie-1"), druhe[2].1, "ostatné bajt po bajte");
        // SKLENIK.TXT: `hlasenia_von=ano` ostane – znamená len „pri prvom štarte sa opýtať“
        vrat_prvy(&mut f, &zal, true, true, None, UNIX as i64).unwrap();
        let sk = zk::subor_prveho(&mut f, "SKLENIK.TXT").unwrap();
        let (n, _) = sklenik_karta::NastavenieZariadenia::z_textu(&String::from_utf8_lossy(&sk));
        assert_eq!(n.hlasenia_von, Some(true));
        crate::obraz_s2::skusky::bez_chyb(&mut f, 1);
        drop(f);
        let _ = std::fs::remove_dir_all(&k);
    }

    /// Záloha bez súborov na 2. oddiel (napr. len merania): 0 vrátených, nie `None` – inak sa SKLENIK.TXT nevráti.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h263_zaloha_bez_suborov_druheho() {
        let k = docasny("prazdna");
        let (o, c) = (k.join("obraz.img"), k.join("karta.img"));
        std::fs::write(&o, sklenik_karta::skusobny_obraz_skrateny(8192, 8_388_608, 8)).unwrap();
        std::fs::copy(&o, &c).unwrap();
        let mut f = std::fs::OpenOptions::new().read(true).write(true).open(&c).unwrap();
        #[cfg(target_os = "windows")]
        crate::windows::riedky(&f);
        f.set_len(KARTA * 512).unwrap();
        let zal = Zaloha { priecinok: k.clone(), subory: vec![], prvy: vec![], kluc: NaStarejKarte::Nie };
        let s = &mut |f: &mut File| f.sync_all();
        let v =
            crate::zip::druhy_oddiel_s_hybridom(&mut f, KARTA, 1, &o, &[], Some(&zal), 0, &mut |_, _| {}, s);
        assert_eq!((v.chyba(), v.zachovane), (None, Some(Ok(0))));
        let _ = std::fs::remove_dir_all(&k);
    }

    #[test]
    fn mena_vo_windows_a_sloty() {
        assert!(platne_vo_windows("prihlasenie-1") && platne_vo_windows("Čítaj ma.txt"));
        for zle in ["", ".", "..", "a:b", "x?", "CON", "nul.txt", "COM1", "lpt9.log", "koniec.", "medzera "] {
            assert!(!platne_vo_windows(zle), "{zle}");
        }
        assert!(platne_vo_windows("COM10") && platne_vo_windows("console"));
        assert_eq!(zaklad_slotu("ORCHIDEA/NASTAVENIA/DOMOV/zberac-2"), "orchidea/nastavenia/domov/zberac");
        assert_eq!(meno_krabicky(b"# x\nmeno=03-x96\nwifi=a\n").as_deref(), Some("03-x96"));
        assert_eq!(meno_krabicky(b"meno=../zle\n"), None);
        let (z, v) = Zachovat::z_volieb(&["meno=a".into(), "zachovat=nie".into()]).unwrap();
        assert_eq!((z, v), (Zachovat::Nie, vec!["meno=a".to_string()]));
        let (z, _) = Zachovat::z_volieb(&["zachovat-z=C:\\x".into()]).unwrap();
        assert_eq!(z, Zachovat::Zo(PathBuf::from("C:\\x")));
        assert_eq!(Zachovat::z_volieb(&[]).unwrap().0, Zachovat::Ano);
        let (v, z) = VolbyZapisu::z_volieb(&["prvy-oddiel=1GiB".into(), "jazyk=sk".into()]).unwrap();
        assert_eq!(
            (v.prvy_sektorov, v.zachovat, z),
            (Some(2_097_152), Zachovat::Ano, vec!["jazyk=sk".to_string()])
        );
        assert!(VolbyZapisu::z_volieb(&["prvy-oddiel=2gib".into()]).is_err());
        // texty pre okno v troch jazykoch (katalóg `jadro.zachov*`)
        use crate::texty::{Jazyk, preloz};
        let z = Zaloha {
            priecinok: PathBuf::from("C:\\Z\\03-x96-1A2B3C4D\\2026-12-14_19-05-33"),
            subory: Vec::new(),
            prvy: Vec::new(),
            kluc: NaStarejKarte::Nie,
        };
        let t = popis(&z, 7, &["SKLENIK.TXT", "API-TOKENY.TXT"]);
        assert!(
            preloz(Jazyk::En, &t)
                .starts_with("old card data kept: 7 files (1 kB), to the 1st partition SKLENIK.TXT"),
            "{}",
            preloz(Jazyk::En, &t)
        );
        assert!(preloz(Jazyk::Cs, &t).starts_with("zachována data staré karty: souborů 7"));
        let o = format!("KARTA NIE JE HOTOVÁ: x\n{}", text_ostala(&z.priecinok));
        let en = preloz(Jazyk::En, &o);
        assert!(en.contains("The old card's data backup stayed on the PC: C:\\Z\\03-x96-1A2B3C4D"), "{en}");
        let plan = Plan {
            kod: String::new(),
            zachovat: Vec::new(),
            vynechanych: (0, 0),
            prvy: vec![("A".into(), vec![0; 10])],
            kluc: NaStarejKarte::Nie,
        };
        let e = over_miesto_pc(&plan, Some(1000), Path::new("C:\\Z")).unwrap_err();
        assert!(
            preloz(Jazyk::En, &e).starts_with("there is no room on the PC disk"),
            "{}",
            preloz(Jazyk::En, &e)
        );
        let e = over_miesto_karty(&[5_000_000_000], &[], 4100 << 20, 15_523_840 * 512).unwrap_err();
        assert!(preloz(Jazyk::Cs, &e).starts_with("data staré karty (5.0 GB)"), "{}", preloz(Jazyk::Cs, &e));
        // H434: kľúč 64 GB – 2. oddiel má 8 GiB, ale pri väčšej zálohe sa zväčší (ako `zip::druhy_oddiel_s_hybridom`)
        over_miesto_karty(&[7_000_000_000, 5_000_000_000], &[1_500_000_000], 4100 << 20, 64_000_000_000)
            .unwrap();
        assert!(over_miesto_karty(&[60_000_000_000], &[], 4100 << 20, 64_000_000_000).is_err());
        assert_eq!(datum_cas(1_796_000_000), "2026-11-30_01-53-20", "SEČ = UTC + 1 h");
    }
}
