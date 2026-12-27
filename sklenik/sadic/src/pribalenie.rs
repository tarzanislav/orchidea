//! **H384 (vlákno A, 23. 12. 2026) – súkromné údaje zo zberača v obraze pre používateľa** (návrh: nezávislý posudok
//! `h380-fable-zoznamy-krajiny-setrice.md`). Krabička u používateľa nemá zberač – „Pre používateľa“ preto do obrazu
//! pribalí z priečinka meraní vedľa Zapisovača (**len čítanie** – v priečinku meraní sa nič nezapisuje ani nemaže),
//! aby mala všetko hneď pri prvom štarte:
//!
//! | v obraze | zdroj na PC | obsah |
//! |---|---|---|
//! | [`SUBOR_OZNACENI`] (koreň 1. oddielu) | `_krajiny\OZNACENIA-S3.TXT` (spoločná pamäť H252) | len riadky servera S3 z okna – kľúč H254 osolený kľúčom domácnosti tohto PC; `v1`, `server=` (kľúč servera bez soli), `vyrobene=`, `o=id⇥tmdb⇥imdb⇥0` ([`text_oznaceni`]) |
//! | [`SUBOR_KRAJIN`] (koreň 1. oddielu) | `_krajiny\KRAJINY.TXT` | riadky pamäte krajín len pre tituly z vybraných označení a **len zdroja `wikidata`** – riadky zdroja `tmdb` nie (podmienky TMDB) ([`text_krajin`]) |
//! | [`SUBOR_JAZYKOV`] (koreň 1. oddielu) | `_krajiny\JAZYKY.TXT` | **H428:** jazyk originálu a anglický názov – tie isté tituly a tiež **len zdroj `wikidata`** ([`text_jazykov`]) |
//! | `ORCHIDEA/PAMAT/SETRICE/<balík>/` (2. oddiel) | `_setrice\<balík>\` | výber pre krabičku tento mesiac ako od zberača (`setrice::vyber`, stratégia z `ROZVRH.TXT`), len celé obrázky (veľkosť a odtlačok), `ZOZNAM.TXT` len s nimi ([`setrice`]) |
//! | `ORCHIDEA/PAMAT/POZADIA-TMDB/` (2. oddiel – číta ho šetrič Filmy H483) | `_setric-pozadia\` | **H484:** pozadia šetriča Filmy zo servera zberača – **najnovšie tituly najprv**, všetky, ktoré sa zmestia do [`NAJVIAC_POZADI_B`] a [`NAJVIAC_POZADI`], len celé (veľkosť, začiatok JPEG) a čerstvé (podmienky TMDB – nie tie, ktorým o týždeň vyprší 120 dní); `ZOZNAM.TXT` len s nimi ([`pozadia`]) |
//!
//! KLÍČ súbory z 1. oddielu pri prvom štarte prevezme do pamäte párovania a krajín (overí `server=` proti svojej
//! adrese S3) a zmaže ich (`klic/src/s3/prevzatie_obrazu.rs`); šetriče na 2. oddiele už sú tam, kde ich krabička má.
//! Nič nesedí (iný server, kľúč domácnosti chýba) → okno to povie s počtami a označenia ani krajiny sa nepribalia.
//!
//! **Súkromie:** obraz s týmito údajmi je súkromný (inventár súkromnej knižnice) – nikdy do repozitára, CI ani
//! verejného odkazu. Do okna a denníka len počty; `Debug` bez obsahu.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use sklenik_korene::{krajiny as kk, oddiel, oznacenia_s3 as os3, pozadia_tmdb as kp, setrice as st};

use crate::obraz_s2::NovySubor;

/// Označenia S3 pre krabičku v koreni 1. oddielu (meno 8.3).
pub const SUBOR_OZNACENI: &str = "S3OZNAC.TXT";
/// Krajiny pôvodu pre krabičku v koreni 1. oddielu (meno 8.3).
pub const SUBOR_KRAJIN: &str = "S3KRAJIN.TXT";
/// **H428:** jazyk originálu a anglický názov pre krabičku v koreni 1. oddielu (meno 8.3).
pub const SUBOR_JAZYKOV: &str = "S3JAZYK.TXT";
/// Najviac označení (ako pamäť párovania KLÍČA `s3_parovanie::NAJVIAC_V_PAMATI`).
pub const NAJVIAC_OZNACENI: usize = 40_000;
/// **H484:** najviac bajtov pozadí šetriča v obraze (kľúč 8 GB: systém, pozadia a viac ako 2 GB voľných).
pub const NAJVIAC_POZADI_B: u64 = 3 << 30;
/// **H484:** najviac pozadí (dlhé mená – položky priečinka FAT32 nesmú presiahnuť 65 536).
pub const NAJVIAC_POZADI: usize = 10_000;
/// Najviac bajtov prečítaného súboru zberača.
const NAJVIAC_CITAT: u64 = 64 << 20;

/// Čo pribaliť (bez hodnôt v `Debug`).
#[derive(Default)]
pub struct Pribalenie {
    /// text [`SUBOR_OZNACENI`]; `None` = nepribaliť
    pub oznacenia: Option<String>,
    /// text [`SUBOR_KRAJIN`]; `None` = nepribaliť
    pub krajiny: Option<String>,
    /// **H428:** text [`SUBOR_JAZYKOV`]; `None` = nepribaliť
    pub jazyky: Option<String>,
    /// súbory šetričov na 2. oddiel (cesta, dĺžka, zdroj)
    pub setrice: Vec<(String, u64, NovySubor)>,
    /// **H484:** pozadia šetriča Filmy na 2. oddiel (cesta, dĺžka, zdroj)
    pub pozadia: Vec<(String, u64, NovySubor)>,
    /// riadky do okna (len počty)
    pub riadky: Vec<String>,
}

impl std::fmt::Debug for Pribalenie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Pribalenie(označenia {}, krajiny {}, jazyky {}, súborov šetričov {}, pozadí {})",
            self.oznacenia.is_some(),
            self.krajiny.is_some(),
            self.jazyky.is_some(),
            self.setrice.len(),
            self.pozadia.len()
        )
    }
}

/// Súbor najviac [`NAJVIAC_CITAT`] bajtov (`None` = nie je alebo je väčší).
fn citaj(p: &Path) -> Option<String> {
    let f = File::open(p).ok()?;
    if f.metadata().ok()?.len() > NAJVIAC_CITAT {
        return None;
    }
    let mut d = Vec::new();
    f.take(NAJVIAC_CITAT).read_to_end(&mut d).ok()?;
    Some(String::from_utf8_lossy(&d).into_owned())
}

/// **Označenia servera** zo spoločného súboru zberača: riadky s kľúčom `osolene(kľúč domácnosti, kluc_servera(adresa))`
/// – neskorší riadok toho istého id dopĺňa (čísla, ktoré starší nemal, ostanú), poradie podľa prvého výskytu, najviac
/// [`NAJVIAC_OZNACENI`]. Vráti aj (platných riadkov, riadkov iných serverov).
pub fn oznacenia_servera(
    text: &str,
    kluc_domacnosti: &[u8; 32],
    adresa: &str,
) -> (Vec<os3::OznacenieS3>, usize, usize) {
    let kluc = os3::osolene(kluc_domacnosti, &os3::kluc_servera(adresa));
    let mut v: Vec<os3::OznacenieS3> = Vec::new();
    let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let (mut platnych, mut inych) = (0, 0);
    for (k, o) in text.lines().filter_map(os3::z_riadku_suboru) {
        platnych += 1;
        if k != kluc {
            inych += 1;
            continue;
        }
        match index.get(&o.id) {
            Some(&i) => {
                let s = &mut v[i];
                s.druh = o.druh;
                s.tmdb = o.tmdb.or(s.tmdb);
                s.imdb = o.imdb.or(s.imdb.take());
            }
            None if v.len() < NAJVIAC_OZNACENI => {
                index.insert(o.id.clone(), v.len());
                v.push(o);
            }
            None => {}
        }
    }
    (v, platnych, inych)
}

/// **Text [`SUBOR_OZNACENI`]:** `v1`, `server=<kluc_servera(adresa)>`, `vyrobene=RRRR-MM-DD`, potom
/// `o=<id>\t<tmdb|->\t<imdb|->\t0` (riadok pamäte párovania KLÍČA; deň 0 = mimo denného limitu ako pri zberači H252).
pub fn text_oznaceni(adresa: &str, den: u32, v: &[os3::OznacenieS3]) -> String {
    let mut t = format!("v1\nserver={}\nvyrobene={}\n", os3::kluc_servera(adresa), kk::datum(den));
    for o in v {
        t += &format!(
            "o={}\t{}\t{}\t0\n",
            o.id,
            o.tmdb.map_or("-".to_string(), |n| n.to_string()),
            o.imdb.as_deref().unwrap_or("-")
        );
    }
    t
}

/// **Text [`SUBOR_KRAJIN`]:** riadky pamäte zberača ([`kk::Pamat`] – neskorší riadok titulu platí) pre tituly
/// označení `v`, len keď platný záznam titulu je zo zdroja `wikidata` (riadky zdroja `tmdb` nie – podmienky TMDB).
/// Vráti text a počet titulov.
pub fn text_krajin(krajiny: &str, v: &[os3::OznacenieS3]) -> (String, usize) {
    let p = kk::Pamat::z_textu(krajiny);
    let mut riadky = std::collections::BTreeSet::new();
    for o in v {
        if let Some(z) = kk::Titul::novy(o.druh, o.imdb.as_deref(), o.tmdb).and_then(|t| p.najdi(&t))
            && z.zdroj == kk::Zdroj::Wikidata.text()
        {
            riadky.insert(z.riadok());
        }
    }
    let n = riadky.len();
    let mut t = String::from("# ORCHIDEA – krajiny pôvodu pre krabičku (H384, len zdroj wikidata)\n");
    for r in riadky {
        t += &r;
        t.push('\n');
    }
    (t, n)
}

/// **H428 – text [`SUBOR_JAZYKOV`]:** riadky pamäte jazykov zberača ([`sklenik_korene::jazyky::PamatJazykov`])
/// pre tituly označení `v`, len keď platný záznam titulu je **celý zo zdroja `wikidata`** (jazyk či anglický názov
/// z TMDB nie – podmienky TMDB, ako pri krajinách). Vráti text a počet titulov.
pub fn text_jazykov(jazyky: &str, v: &[os3::OznacenieS3]) -> (String, usize) {
    let p = sklenik_korene::jazyky::PamatJazykov::z_textu(jazyky);
    let mut riadky = std::collections::BTreeSet::new();
    for o in v {
        if let Some(z) = kk::Titul::novy(o.druh, o.imdb.as_deref(), o.tmdb).and_then(|t| p.najdi(&t))
            && z.zdroj == kk::Zdroj::Wikidata.text()
            && (!z.jazyky.is_empty() || z.anglicky.is_some())
        {
            riadky.insert(z.riadok());
        }
    }
    let n = riadky.len();
    let mut t = String::from(
        "# ORCHIDEA – jazyk originálu a anglický názov pre krabičku (H428, len zdroj wikidata)\n",
    );
    for r in riadky {
        t += &r;
        t.push('\n');
    }
    (t, n)
}

/// Fotky z Wikimedia Commons v balíku `slovenske-umenie` sa nepribaľujú (kontrola Fable 23. 12.): H386 vyradil
/// kategórie s fotkami moderných sôch (sloboda panorámy nie je istá), no záznam v `ZOZNAM.TXT` na PC kategóriu nenesie –
/// staršie stiahnuté fotky by inak prešli. Diela z Webu umenia ostávajú; krabička si Commons podľa nových
/// `BALIKY.TXT` dotiahne sama.
fn bez_istej_licencie(balik: &str, id: &str) -> bool {
    balik == "slovenske-umenie" && id.starts_with("commons:")
}

/// **Šetriče pre krabičku** z `_setrice` priečinka meraní: pre každý známy balík výber ako od zberača
/// ([`st::vyber`], [`st::Vyber::podla`] – strop a výmena zo stratégie, mesiac podľa `unix_s`) zo záznamov, ktorých súbor
/// je celý; súbory a nový `ZOZNAM.TXT` (len vybrané) do `ORCHIDEA/PAMAT/SETRICE/<balík>/`. Priečinok `balicky/`
/// a cudzie priečinky sa preskočia. Vráti súbory a riadky do okna (počty).
pub fn setrice(
    koren: &Path,
    strategia: &sklenik_korene::rozvrh::Strategia,
    unix_s: i64,
) -> (Vec<(String, u64, NovySubor)>, Vec<String>) {
    let (rok, mesiac, ..) = sklenik_korene::cas::miestny(unix_s);
    let vyber = st::Vyber::podla(strategia.na_krabicke, strategia.vymena_mesacne, rok, mesiac);
    let (mut subory, mut riadky) = (Vec::new(), Vec::new());
    let (mut balikov, mut obrazkov, mut bajtov) = (0, 0, 0u64);
    for b in st::baliky() {
        let dir = koren.join(&b.meno);
        if !dir.is_dir() {
            continue;
        }
        // záznamy so súborom správnej veľkosti; výber; potom odtlačok len vybraných
        let mut zoznam = st::Zoznam::citaj(&dir);
        zoznam.zaznamy.retain(|z| {
            st::je_meno_obrazka(&z.subor)
                && std::fs::metadata(dir.join(&z.subor)).is_ok_and(|m| m.is_file() && m.len() == z.bajtov)
                && !bez_istej_licencie(&b.meno, &z.polozka.id)
        });
        let vybrane: Vec<st::Zaznam> = st::vyber(&zoznam.zaznamy, &vyber)
            .into_iter()
            .filter(|z| st::je_cely(&dir, z))
            .cloned()
            .collect();
        if vybrane.is_empty() {
            continue;
        }
        let ciel = format!("{}/{}", st::PRIECINOK_KARTY, b.meno);
        for z in &vybrane {
            subory.push((format!("{ciel}/{}", z.subor), z.bajtov, NovySubor::Subor(dir.join(&z.subor))));
            bajtov += z.bajtov;
        }
        let text = st::Zoznam { zaznamy: vybrane.clone() }.text(b.nadpis("sk")).into_bytes();
        subory.push((format!("{ciel}/{}", st::ZOZNAM), text.len() as u64, NovySubor::Pamat(text)));
        balikov += 1;
        obrazkov += vybrane.len();
    }
    riadky.push(if balikov == 0 {
        format!("šetriče: v priečinku {} nič celé – nepribalené", st::PRIECINOK_ZBERACA)
    } else {
        format!(
            "šetriče: {balikov} balíkov, {obrazkov} obrázkov ({:.1} MB) na 2. oddiel – výber ako od zberača \
             (najviac {} na balík)",
            bajtov as f64 / 1e6,
            strategia.na_krabicke
        )
    });
    (subory, riadky)
}

/// **H484 – pozadia šetriča Filmy** z `_setric-pozadia` priečinka meraní (len čítanie): v poradí ZOZNAM.TXT zberača
/// (najnovšie tituly najprv) všetky celé a čerstvé obrázky, kým sa zmestia do `najviac_b` a [`NAJVIAC_POZADI`];
/// súbory a nový ZOZNAM.TXT (len pribalené riadky – s názvami: obraz je súkromný) do [`kp::PRIECINOK_KARTY`].
/// Vráti súbory a riadky do okna (len počty).
pub fn pozadia(dir: &Path, dnes: u32, najviac_b: u64) -> (Vec<(String, u64, NovySubor)>, Vec<String>) {
    let zoznam = kp::citaj_zoznam(dir);
    if zoznam.is_empty() {
        return (
            Vec::new(),
            vec![format!("pozadia šetriča: v priečinku {} nič – nepribalené", kp::PRIECINOK_ZBERACA)],
        );
    }
    let cely = |z: &kp::Zaznam| {
        let mut hlava = [0u8; 3];
        std::fs::metadata(dir.join(&z.subor)).is_ok_and(|m| m.is_file() && m.len() == z.bajtov)
            && File::open(dir.join(&z.subor)).and_then(|mut f| f.read_exact(&mut hlava)).is_ok()
            && hlava == [0xFF, 0xD8, 0xFF]
    };
    let (mut vybrane, mut bajtov, mut nezmestilo) = (Vec::new(), 0u64, 0usize);
    for z in zoznam.iter().filter(|z| kp::cerstvy(z.den, dnes) && cely(z)) {
        if vybrane.len() >= NAJVIAC_POZADI || bajtov + z.bajtov > najviac_b {
            nezmestilo += 1;
            continue;
        }
        bajtov += z.bajtov;
        vybrane.push(z.clone());
    }
    let mut subory: Vec<(String, u64, NovySubor)> = vybrane
        .iter()
        .map(|z| {
            (format!("{}/{}", kp::PRIECINOK_KARTY, z.subor), z.bajtov, NovySubor::Subor(dir.join(&z.subor)))
        })
        .collect();
    let mut riadky = Vec::new();
    if vybrane.is_empty() {
        riadky.push("pozadia šetriča: nič celé a čerstvé – nepribalené".into());
        return (Vec::new(), riadky);
    }
    let text = kp::zoznam_do_textu(&vybrane).into_bytes();
    subory.push((
        format!("{}/{}", kp::PRIECINOK_KARTY, kp::ZOZNAM),
        text.len() as u64,
        NovySubor::Pamat(text),
    ));
    riadky.push(format!(
        "pozadia šetriča Filmy: {} obrázkov ({:.1} MB) na 2. oddiel – najnovšie tituly najprv{}",
        vybrane.len(),
        bajtov as f64 / 1e6,
        if nezmestilo > 0 {
            format!(
                ", ďalších {nezmestilo} sa nezmestilo (najviac {:.1} GB)",
                najviac_b as f64 / f64::from(1u32 << 30)
            )
        } else {
            String::new()
        }
    ));
    (subory, riadky)
}

/// **Čo pribaliť z priečinka meraní `meranie`** (len čítanie): označenia a krajiny pre server `adresa` (kľúč
/// domácnosti `kluc`), šetriče. Bez adresy alebo kľúča – označenia a krajiny nie (riadok povie prečo).
pub fn zber(meranie: &Path, kluc: Option<&[u8; 32]>, adresa: Option<&str>, unix_s: i64) -> Pribalenie {
    let mut p = Pribalenie::default();
    let priecinok = meranie.join(kk::PRIECINOK);
    match (adresa, kluc) {
        (None, _) => {
            p.riadky.push("zoznamy a krajiny: adresa servera S3 nie je vyplnená – nepribalené".into())
        }
        (_, None) => p
            .riadky
            .push("zoznamy a krajiny: na tomto PC nie je kľúč domácnosti (zberač) – nepribalené".into()),
        (Some(a), Some(k)) => match citaj(&priecinok.join(os3::SUBOR)) {
            None => p.riadky.push(format!(
                "zoznamy a krajiny: súbor {}\\{} nie je – nepribalené",
                kk::PRIECINOK,
                os3::SUBOR
            )),
            Some(t) => {
                let (v, platnych, inych) = oznacenia_servera(&t, k, a);
                if v.is_empty() {
                    p.riadky.push(format!(
                        "zoznamy a krajiny: pre tento server S3 nič nesedí (riadkov {platnych}, iných serverov \
                         {inych}) – nepribalené"
                    ));
                } else {
                    let den = u32::try_from(unix_s.max(0) / 86_400).unwrap_or(0);
                    p.oznacenia = Some(text_oznaceni(a, den, &v));
                    p.riadky.push(format!(
                        "{SUBOR_OZNACENI}: označení {} (z riadkov {platnych}, iných serverov {inych})",
                        v.len()
                    ));
                    match citaj(&priecinok.join(kk::SUBOR)) {
                        Some(kt) => {
                            let (t, n) = text_krajin(&kt, &v);
                            p.krajiny = (n > 0).then_some(t);
                            p.riadky.push(format!("{SUBOR_KRAJIN}: titulov {n} (len zdroj wikidata)"));
                        }
                        None => p.riadky.push(format!(
                            "{SUBOR_KRAJIN}: súbor {}\\{} nie je – krajiny nepribalené",
                            kk::PRIECINOK,
                            kk::SUBOR
                        )),
                    }
                    // H428: jazyk originálu a anglický názov (súbor nemusí byť – starší zberač)
                    if let Some(jt) = citaj(&priecinok.join(sklenik_korene::jazyky::SUBOR)) {
                        let (t, n) = text_jazykov(&jt, &v);
                        p.jazyky = (n > 0).then_some(t);
                        p.riadky.push(format!("{SUBOR_JAZYKOV}: titulov {n} (len zdroj wikidata)"));
                    }
                }
            }
        },
    }
    let strategia = sklenik_korene::rozvrh::zo_suboru(meranie).0.rozvrh().strategia;
    let (s, r) = setrice(&meranie.join(st::PRIECINOK_ZBERACA), &strategia, unix_s);
    p.setrice = s;
    p.riadky.extend(r);
    // H484: pozadia šetriča Filmy (krabička si ich sama nesťahuje – vlastník 27. 12. 17:50)
    let dnes = u32::try_from(unix_s.max(0) / 86_400).unwrap_or(0);
    let (s, r) = pozadia(&meranie.join(kp::PRIECINOK_ZBERACA), dnes, NAJVIAC_POZADI_B);
    p.pozadia = s;
    p.riadky.extend(r);
    p
}

/// **Zapíše `p` do obrazu `f`** (súbor obrazu u používateľa, 1. oddiel od `zaklad`): súbory 1. oddielu (`None` =
/// zmazať starý z predošlej prípravy), šetriče na 2. oddiel ([`crate::obraz_s2::dopln_druhy`] – staré šetriče
/// z obrazu preč). Vráti riadky do okna (počty).
pub fn zapis(f: &mut File, zaklad: u64, p: Pribalenie, unix_s: i64) -> Result<Vec<String>, String> {
    let mut riadky = p.riadky;
    for (meno, obsah) in
        [(SUBOR_OZNACENI, &p.oznacenia), (SUBOR_KRAJIN, &p.krajiny), (SUBOR_JAZYKOV, &p.jazyky)]
    {
        oddiel::zapis_do_korena(f, zaklad, meno, obsah.as_ref().map(|t| t.as_bytes()), unix_s)
            .map_err(|e| format!("{meno}: {e}"))?;
    }
    if !p.setrice.is_empty() || !p.pozadia.is_empty() {
        // H484: šetriče aj pozadia z predošlej prípravy sa nahradia novými
        let mut nove = p.setrice;
        nove.extend(p.pozadia);
        let (n, b) = crate::obraz_s2::dopln_druhy(
            f,
            nove,
            &[st::PRIECINOK_KARTY, kp::PRIECINOK_KARTY],
            crate::obraz_pouzivatela::MIESTO_DRUHEHO_B,
            unix_s,
        )?;
        riadky.push(format!(
            "2. oddiel obrazu: súborov {n}, šetriče a pozadia {:.1} MB – skontrolované čítaním (CRC-32)",
            b as f64 / 1e6
        ));
    }
    Ok(riadky)
}

/// **H389 – odkiaľ je priečinok meraní** (riadok v okne – len toto, nikdy cesta).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdkialMerani {
    /// priečinok Zapisovača má údaje zberača (Zapisovač leží v priečinku meraní – H165)
    VedlaZapisovaca,
    /// priečinok zberača z príkazu Po spustení (alebo `priecinok=` jeho nastavenia) má údaje zberača
    PodlaZberaca,
    /// nenašiel sa – platí priečinok Zapisovača ako pred H389
    Nenasiel,
}

impl OdkialMerani {
    /// Kľúč textu okna (`okno.merania.…`).
    pub fn kluc_textu(self) -> &'static str {
        match self {
            OdkialMerani::VedlaZapisovaca => "okno.merania.vedla",
            OdkialMerani::PodlaZberaca => "okno.merania.zberac",
            OdkialMerani::Nenasiel => "okno.merania.nie",
        }
    }
}

/// Meno príkazu, ktorý zberač meraní píše do priečinka Po spustení (`zberac::zapni_spustanie`).
pub const PRIKAZ_ZBERACA: &str = "ORCHIDEA zberac.cmd";

/// Je v `d` priečinok `meno` (bez ohľadu na veľkosť písmen, nie skrytý)?
fn ma_priecinok(d: &Path, meno: &str) -> bool {
    std::fs::read_dir(d).into_iter().flatten().flatten().any(|e| {
        let m = e.file_name().to_string_lossy().into_owned();
        !m.starts_with('.') && m.eq_ignore_ascii_case(meno) && e.file_type().is_ok_and(|t| t.is_dir())
    })
}

/// **H389:** sú v `d` údaje zberača – priečinok `_krajiny`, `_setrice`, `_domov` alebo `domov`? (Len čítanie.)
pub fn ma_udaje_merani(d: &Path) -> bool {
    [
        kk::PRIECINOK,
        st::PRIECINOK_ZBERACA,
        sklenik_korene::domov::PRIECINOK,
        crate::domov_karta::PRIECINOK_BEZ_PODCIARKNIKA,
    ]
    .iter()
    .any(|m| ma_priecinok(d, m))
}

/// **H389:** cesta k programu zberača z textu príkazu Po spustení – riadok
/// `start "ORCHIDEA zberac" "<cesta k orchidea-zberac.exe>" --skryte` (píše ho `zberac::zapni_spustanie`).
pub fn zberac_z_prikazu(text: &str) -> Option<PathBuf> {
    text.lines().map(str::trim).find_map(|r| {
        if !r.get(..6).is_some_and(|z| z.eq_ignore_ascii_case("start ")) {
            return None;
        }
        // „start "nadpis" "cesta" voľby“ → úseky medzi úvodzovkami: nadpis (1), cesta (3)
        let cesta = r.split('"').nth(3)?.trim();
        (!cesta.is_empty()).then(|| PathBuf::from(cesta))
    })
}

/// **H389:** priečinok meraní z nastavenia zberača (`zberac.txt`, riadok `priecinok=`).
pub fn priecinok_z_nastavenia_zberaca(text: &str) -> Option<PathBuf> {
    text.lines()
        .find_map(|r| r.trim().strip_prefix("priecinok="))
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
}

/// **H389 – kde je priečinok meraní** (vlastník 23. 12.: „maximálna automatizácia“), len čítanie:
/// 1. priečinok programu `program`, ak má údaje zberača ([`ma_udaje_merani`]) – [`OdkialMerani::VedlaZapisovaca`];
/// 2. priečinok programu zberača z príkazu Po spustení `prikaz` ([`zberac_z_prikazu`]), potom `priecinok=`
///    z nastavenia zberača `nastavenie_zberaca`, ak majú údaje zberača – [`OdkialMerani::PodlaZberaca`];
/// 3. inak priečinok programu ako pred H389 – [`OdkialMerani::Nenasiel`].
pub fn najdi_priecinok_merani(
    program: Option<&Path>,
    prikaz: Option<&str>,
    nastavenie_zberaca: Option<&str>,
) -> (Option<PathBuf>, OdkialMerani) {
    if let Some(p) = program.filter(|p| ma_udaje_merani(p)) {
        return (Some(p.to_path_buf()), OdkialMerani::VedlaZapisovaca);
    }
    let zo_zberaca = prikaz
        .and_then(zberac_z_prikazu)
        .and_then(|e| e.parent().map(Path::to_path_buf))
        .into_iter()
        .chain(nastavenie_zberaca.and_then(priecinok_z_nastavenia_zberaca))
        .find(|d| !d.as_os_str().is_empty() && ma_udaje_merani(d));
    match zo_zberaca {
        Some(d) => (Some(d), OdkialMerani::PodlaZberaca),
        None => (program.map(Path::to_path_buf), OdkialMerani::Nenasiel),
    }
}

/// **H389:** [`najdi_priecinok_merani`] na tomto PC – priečinok Zapisovača, príkaz zberača v priečinku Po spustení
/// (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup`, len Windows) a nastavenie zberača (`zberac.txt`).
pub fn priecinok_merani_na_pc() -> (Option<PathBuf>, OdkialMerani) {
    let program = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    let prikaz = std::env::var_os("APPDATA")
        .filter(|_| cfg!(windows))
        .map(|a| {
            PathBuf::from(a)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup")
                .join(PRIKAZ_ZBERACA)
        })
        .and_then(|p| std::fs::read_to_string(p).ok());
    let nastavenie = sklenik_korene::zber::priecinok_nastavenia()
        .and_then(|p| std::fs::read_to_string(p.join("zberac.txt")).ok());
    najdi_priecinok_merani(program.as_deref(), prikaz.as_deref(), nastavenie.as_deref())
}

/// Priečinok meraní – **H389:** vedľa Zapisovača, inak podľa zberača ([`priecinok_merani_na_pc`]); H165, H384.
pub fn priecinok_merani() -> Option<PathBuf> {
    priecinok_merani_na_pc().0
}

#[cfg(test)]
mod skusky {
    use super::*;

    const KD: [u8; 32] = [7; 32];

    /// **Kontrola Fable 23. 12.:** fotky z Commons v balíku slovenske-umenie sa nepribalia (licencia sôch nie je istá),
    /// diela Webu umenia a Commons iných balíkov áno.
    #[test]
    fn h384_setrice_bez_fotiek_commons_slovenskeho_umenia() {
        assert!(bez_istej_licencie("slovenske-umenie", "commons:File:Socha.jpg"));
        assert!(!bez_istej_licencie("slovenske-umenie", "webumenia:SVK:SNG.O_123"));
        assert!(!bez_istej_licencie("priroda", "commons:File:Tatry.jpg"));
    }

    fn riadok(kd: &[u8; 32], adresa: &str, id: &str, druh: &str, tmdb: &str, imdb: &str) -> String {
        let k = os3::osolene(kd, &os3::kluc_servera(adresa));
        format!("{k}|{id}|{druh}|{tmdb}|{imdb}|2026-12-20\n")
    }

    /// **H384 – výber riadkov podľa kľúča:** len riadky servera z okna (osolené kľúčom domácnosti), iný server a iná
    /// domácnosť nie; neskorší riadok id dopĺňa; formát `S3OZNAC.TXT`.
    #[test]
    fn h384_oznacenia_len_pre_server_a_domacnost() {
        let a = "http://server.example:8096/";
        let mut t = String::from("poškodený riadok\n");
        t += &riadok(&KD, a, "a1", "film", "603", "-");
        t += &riadok(&KD, "http://iny.example:8096", "b1", "film", "1", "tt0000001");
        t += &riadok(&[8; 32], a, "c1", "film", "2", "tt0000002");
        t += &riadok(&KD, "HTTP://SERVER.example:8096", "a1", "film", "-", "tt0133093");
        t += &riadok(&KD, a, "s9", "serial", "1399", "tt0944947");
        let (v, platnych, inych) = oznacenia_servera(&t, &KD, a);
        assert_eq!((v.len(), platnych, inych), (2, 5, 2));
        assert_eq!(v[0].id, "a1");
        assert_eq!((v[0].tmdb, v[0].imdb.as_deref()), (Some(603), Some("tt0133093")));
        assert_eq!(v[1].druh, kk::Druh::Serial);
        let s = text_oznaceni(a, 20_810, &v);
        let r: Vec<&str> = s.lines().collect();
        assert_eq!(r[0], "v1");
        assert_eq!(r[1], format!("server={}", os3::kluc_servera("http://server.example:8096")));
        assert_eq!(r[2], format!("vyrobene={}", kk::datum(20_810)));
        assert_eq!(r[3], "o=a1\t603\ttt0133093\t0");
        assert_eq!(r[4], "o=s9\t1399\ttt0944947\t0");
        assert_eq!(r.len(), 5);
        // adresa ani osolený kľúč v texte nie
        assert!(!s.contains("example") && !s.contains(&os3::osolene(&KD, &os3::kluc_servera(a))));
        // nič nesedí – prázdne
        assert!(oznacenia_servera(&t, &[9; 32], a).0.is_empty());
    }

    /// **H384 – krajiny len zdroja wikidata** a len pre tituly z označení.
    #[test]
    fn h384_krajiny_len_wikidata() {
        let oz = |id: &str, tmdb: Option<u64>, imdb: Option<&str>| os3::OznacenieS3 {
            id: id.into(),
            druh: kk::Druh::Film,
            tmdb,
            imdb: imdb.map(str::to_string),
        };
        let v = [
            oz("a", Some(603), Some("tt0133093")),
            oz("b", Some(11), None),
            oz("c", None, Some("tt0000003")),
        ];
        let k = "tt0133093|603-film|US|2026-12-01|wikidata\n\
                 -|11-film|US|2026-12-01|tmdb\n\
                 tt0000003|-film|CZ|2026-11-01|wikidata\n\
                 tt0000003|-film|SK|2026-12-02|tmdb\n\
                 tt0000009|-film|FR|2026-12-02|wikidata\n";
        let (t, n) = text_krajin(k, &v);
        assert_eq!(n, 1, "{t}");
        assert!(t.contains("tt0133093|603-film|US|2026-12-01|wikidata"));
        assert!(!t.contains("tmdb\n") && !t.contains("tt0000009") && !t.contains("|SK|"));
        // krabička text prečíta
        let p = kk::Pamat::z_textu(&t);
        assert_eq!(p.pocet(), (1, 1));
    }

    /// **H428 – jazyky len zdroja wikidata** a len pre tituly z označení (vymyslené tituly a názvy).
    #[test]
    fn h428_jazyky_len_wikidata() {
        let oz = |id: &str, tmdb: Option<u64>, imdb: Option<&str>| os3::OznacenieS3 {
            id: id.into(),
            druh: kk::Druh::Film,
            tmdb,
            imdb: imdb.map(str::to_string),
        };
        let v = [
            oz("a", Some(11), Some("tt0000001")),
            oz("b", Some(12), None),
            oz("c", None, Some("tt0000003")),
            oz("d", Some(14), None),
        ];
        let j = "tt0000001|11-film|ko|Invented Title|2026-12-25|wikidata\n\
                 -|12-film|ja|TMDB Title|2026-12-25|tmdb\n\
                 tt0000003|-film|fr|Third|2026-12-01|wikidata\n\
                 tt0000003|-film|fr|Third|2026-12-02|wikidata+tmdb\n\
                 -|14-film|-|-|2026-12-02|wikidata\n\
                 tt0000009|-film|de|Not Here|2026-12-02|wikidata\n";
        let (t, n) = text_jazykov(j, &v);
        assert_eq!(n, 1, "{t}");
        assert!(t.contains("tt0000001|11-film|ko|Invented Title|2026-12-25|wikidata\n"));
        assert!(
            !t.contains("TMDB Title")
                && !t.contains("Third")
                && !t.contains("Not Here")
                && !t.contains("|14-")
        );
        let p = sklenik_korene::jazyky::PamatJazykov::z_textu(&t);
        assert_eq!(p.pocet(), (1, 1));
    }

    /// **H384 – šetriče:** výber len celých obrázkov známych balíkov, `ZOZNAM.TXT` len s nimi; `balicky/`
    /// a poškodený obrázok nie.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h384_setrice_vyber() {
        let d = std::env::temp_dir().join(format!("sadic-h384-set-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let b = st::baliky().into_iter().next().unwrap();
        let dir = d.join(&b.meno);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(d.join(st::PRIECINOK_BALICKOV)).unwrap();
        std::fs::write(d.join(st::PRIECINOK_BALICKOV).join("x.zip"), b"zip").unwrap();
        let mut zoznam = String::from("# hlavička\n");
        for i in 0..3u8 {
            let data = vec![i; 1000 + usize::from(i)];
            let meno = format!("{:016x}.jpg", 0xa0 + u64::from(i));
            std::fs::write(dir.join(&meno), &data).unwrap();
            let o = st::odtlacok(if i == 2 { b"iny obsah" } else { &data });
            zoznam += &format!(
                "{meno}|commons:File:X{i}.jpg|{}|{o}|Autor|CC0|Názov|2020|commons|https://commons.wikimedia.org/x{i}\n",
                data.len()
            );
        }
        std::fs::write(dir.join(st::ZOZNAM), &zoznam).unwrap();
        let precitany = st::Zoznam::citaj(&dir);
        assert_eq!(precitany.zaznamy.len(), 3, "skúšobný zoznam");
        let (s, r) = setrice(&d, &sklenik_korene::rozvrh::Strategia::default(), 1_797_000_000);
        assert_eq!(s.len(), 3, "{r:?}");
        assert!(r[0].contains("1 balíkov, 2 obrázkov"), "{r:?}");
        let pred = format!("{}/{}/", st::PRIECINOK_KARTY, b.meno);
        assert!(s.iter().all(|(c, _, _)| c.starts_with(&pred)));
        let (_, _, NovySubor::Pamat(z)) = s.iter().find(|(c, _, _)| c.ends_with(st::ZOZNAM)).unwrap() else {
            panic!("zoznam v pamäti")
        };
        let z = st::Zoznam::z_textu(&String::from_utf8_lossy(z));
        assert_eq!(z.zaznamy.len(), 2);
        assert!(z.zaznamy.iter().all(|x| st::je_cely(&dir, x)));
        let _ = std::fs::remove_dir_all(&d);
    }
    /// **H384 – zápis do obrazu:** zoznamy a krajiny v koreni 1. oddielu, šetriče na 2. oddiele (nový aj existujúci
    /// 2. oddiel – súbory, ktoré už mal, ostanú, staré šetriče sa nahradia); obraz prejde kontrolou pred prípravou aj
    /// pred zápisom kľúča; vypnuté pribalenie súbory z 1. oddielu zmaže.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h384_zapis_do_obrazu_a_druhy_oddiel() {
        use std::io::{Seek, SeekFrom, Write};
        let d = std::env::temp_dir().join(format!("sadic-h384-obraz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let cesta = d.join("obraz.img");
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&cesta)
            .unwrap();
        f.write_all(&sklenik_karta::skusobny_obraz(80)).unwrap();
        let zaklad = 2048 * oddiel::SEKTOR;
        let obr = |n: u8| (0..5000u32).map(|i| (i as u8) ^ n).collect::<Vec<u8>>();
        let setric = |n: u8| {
            vec![(
                format!("{}/slovensko/{:016x}.jpg", st::PRIECINOK_KARTY, u64::from(n)),
                5000u64,
                NovySubor::Pamat(obr(n)),
            )]
        };
        let p = Pribalenie {
            oznacenia: Some("v1\nserver=0123456789abcdef\n".into()),
            krajiny: Some("# k\n".into()),
            jazyky: Some("# j\n".into()),
            setrice: setric(1),
            pozadia: vec![],
            riadky: vec!["x".into()],
        };
        let r = zapis(&mut f, zaklad, p, 1_797_000_000).unwrap();
        assert!(r.iter().any(|r| r.contains("súborov 1")), "{r:?}");
        assert_eq!(
            sklenik_karta::citaj_subor(&mut f, SUBOR_OZNACENI).unwrap(),
            b"v1\nserver=0123456789abcdef\n"
        );
        assert_eq!(sklenik_karta::citaj_subor(&mut f, SUBOR_KRAJIN).unwrap(), b"# k\n");
        assert_eq!(sklenik_karta::citaj_subor(&mut f, SUBOR_JAZYKOV).unwrap(), b"# j\n");
        let o = crate::obraz_s2::rozpoznaj(&mut f).unwrap().unwrap();
        assert_eq!(o.subory.len(), 1);
        assert!(o.dlzka_prveho <= o.koniec_prveho && !o.so_s2);
        // pred prípravou ďalšieho obrazu: voľné miesto na 2. oddiele stačí
        let v = crate::obraz_pouzivatela::volne_na_druhom(&mut f).unwrap().unwrap();
        assert!(v >= crate::obraz_pouzivatela::MIESTO_DRUHEHO_B, "{v}");
        // existujúci 2. oddiel: iný súbor ostane, starý šetrič sa nahradí
        crate::obraz_s2::dopln_druhy(
            &mut f,
            vec![("ORCHIDEA/PAMAT/DOMOV/meno".into(), 3, NovySubor::Pamat(b"abc".to_vec()))],
            &[],
            0,
            1_797_000_000,
        )
        .unwrap();
        let p = Pribalenie { setrice: setric(2), ..Default::default() };
        zapis(&mut f, zaklad, p, 1_797_000_100).unwrap();
        let o = crate::obraz_s2::rozpoznaj(&mut f).unwrap().unwrap();
        let mena: Vec<&str> = o.subory.iter().map(|p| p.cesta.as_str()).collect();
        assert_eq!(mena.len(), 2, "{mena:?}");
        assert!(mena.contains(&"ORCHIDEA/PAMAT/DOMOV/meno"));
        assert!(mena.iter().any(|m| m.ends_with("0000000000000002.jpg")));
        let mbr = oddiel::citaj_sektor(&mut f, 0).unwrap();
        let z2 = oddiel::zaznamy(&mbr).unwrap()[1];
        // obsah na mieste zo zoznamu (dlhé mená – čítačka 8.3 ich nevie; Zapisovač kopíruje podľa zoznamu)
        let p = o.subory.iter().find(|p| p.cesta.ends_with("0000000000000002.jpg")).unwrap();
        let mut b = vec![0u8; p.dlzka as usize];
        f.seek(SeekFrom::Start(p.posun)).unwrap();
        std::io::Read::read_exact(&mut f, &mut b).unwrap();
        assert_eq!(b, obr(2));
        // oba oddiely bez chýb súborového systému (fatgen103 – úplná kontrola KORENÍ), v strome 2. oddielu
        // priečinky ORCHIDEA/PAMAT/SETRICE/slovensko a DOMOV
        crate::obraz_s2::skusky::bez_chyb(&mut f, 0);
        let zaklad2 = crate::obraz_s2::skusky::bez_chyb(&mut f, 1);
        assert_eq!(zaklad2, u64::from(z2.zaciatok) * oddiel::SEKTOR);
        // súbor obrazu končí presne 2. oddielom (zápis kľúča číta súbory zo zoznamu)
        let dlzka = f.seek(SeekFrom::End(0)).unwrap();
        assert_eq!(dlzka, (u64::from(z2.zaciatok) + u64::from(z2.dlzka)) * oddiel::SEKTOR);
        // pribalenie vypnuté: súbory z 1. oddielu preč, 2. oddiel ostane
        zapis(&mut f, zaklad, Pribalenie::default(), 1_797_000_200).unwrap();
        assert!(sklenik_karta::citaj_subor(&mut f, SUBOR_OZNACENI).is_err());
        assert!(sklenik_karta::citaj_subor(&mut f, SUBOR_KRAJIN).is_err());
        assert!(sklenik_karta::citaj_subor(&mut f, SUBOR_JAZYKOV).is_err());
        assert_eq!(crate::obraz_s2::rozpoznaj(&mut f).unwrap().unwrap().subory.len(), 2);
        drop(f);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H484 – pozadia šetriča Filmy v súkromnom obraze:** najnovšie tituly najprv (poradie ZOZNAM.TXT zberača), len
    /// celé a čerstvé (podmienky TMDB), kým sa zmestia; ZOZNAM.TXT len s pribalenými; pri ďalšej príprave sa staré
    /// pozadia nahradia; v priečinku meraní sa nič nezmení; do okna len počty.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h484_pozadia_najnovsie_najprv_do_obrazu() {
        use std::io::Write;
        let d = std::env::temp_dir().join(format!("sadic-h484-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let dir = d.join(kp::PRIECINOK_ZBERACA);
        std::fs::create_dir_all(&dir).unwrap();
        let dnes = 20_600;
        let mut zoznam = Vec::new();
        for (i, den) in [(1u64, dnes - 10), (2, dnes - 116), (3, dnes - 5), (4, dnes - 3), (5, dnes - 1)] {
            let cesta = format!("/vymysl{i}.jpg");
            let mut data = vec![0xFF, 0xD8, 0xFF, 0xE0];
            data.resize(1000 * i as usize, i as u8);
            let subor = kp::meno_suboru(kk::Druh::Film, 100 + i, &cesta).unwrap();
            // 4. obrázok je poškodený (iná dĺžka) – nepribalí sa
            let na_disku = if i == 4 { &data[..10] } else { &data[..] };
            std::fs::write(dir.join(&subor), na_disku).unwrap();
            zoznam.push(kp::Zaznam {
                subor,
                druh: kk::Druh::Film,
                tmdb: 100 + i,
                id_s3: format!("t{i}"),
                rok: Some(2030 - i as u32),
                nazov: format!("Vymyslený {i}"),
                povodny: String::new(),
                den,
                sha256: kp::sha256(&data),
                cesta,
                bajtov: data.len() as u64,
                kniznica: "0123456789abcdef".into(),
            });
        }
        std::fs::write(dir.join(kp::ZOZNAM), kp::zoznam_do_textu(&zoznam)).unwrap();
        let pred = std::fs::read_dir(&dir).unwrap().count();
        // miesto na 1. a 3. (2. – o týždeň 120 dní, 4. poškodený, 5. sa nezmestí)
        let (s, r) = pozadia(&dir, dnes, 4500);
        let mena: Vec<&str> = s.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(
            mena,
            [
                format!("{}/tmdb-f-101-vymysl1.jpg", kp::PRIECINOK_KARTY),
                format!("{}/tmdb-f-103-vymysl3.jpg", kp::PRIECINOK_KARTY),
                format!("{}/{}", kp::PRIECINOK_KARTY, kp::ZOZNAM)
            ]
        );
        assert!(r[0].contains("2 obrázkov") && r[0].contains("ďalších 1 sa nezmestilo"), "{r:?}");
        assert!(!r.iter().any(|x| x.contains("Vymyslený")), "do okna bez mien");
        let NovySubor::Pamat(z) = &s[2].2 else { panic!() };
        assert_eq!(kp::zoznam_z_textu(&String::from_utf8_lossy(z)).len(), 2);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), pred, "priečinok meraní bez zmeny");
        // zápis do obrazu a ďalšia príprava – staré pozadia preč, nové na 2. oddiele
        let cesta = d.join("obraz.img");
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&cesta)
            .unwrap();
        f.write_all(&sklenik_karta::skusobny_obraz(80)).unwrap();
        let zaklad = 2048 * oddiel::SEKTOR;
        zapis(&mut f, zaklad, Pribalenie { pozadia: s, ..Default::default() }, 1_797_000_000).unwrap();
        let (s2, _) = pozadia(&dir, dnes, 100_000);
        zapis(&mut f, zaklad, Pribalenie { pozadia: s2, ..Default::default() }, 1_797_000_100).unwrap();
        let o = crate::obraz_s2::rozpoznaj(&mut f).unwrap().unwrap();
        let mut na_oddiele: Vec<&str> = o.subory.iter().map(|p| p.cesta.as_str()).collect();
        na_oddiele.sort();
        assert_eq!(na_oddiele.len(), 4, "1, 3, 5 a ZOZNAM.TXT – nič dvakrát: {na_oddiele:?}");
        assert!(na_oddiele.iter().all(|c| c.starts_with(kp::PRIECINOK_KARTY)));
        crate::obraz_s2::skusky::bez_chyb(&mut f, 1);
        drop(f);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H389 – priečinok meraní sa nájde sám** (dočasné priečinky, len čítanie): vedľa Zapisovača s údajmi zberača
    /// (`_krajiny`, `_setrice`, `_domov`, `domov`) má prednosť; inak priečinok programu zberača z príkazu Po spustení,
    /// potom `priecinok=` z nastavenia zberača; inak priečinok programu (nenašiel sa). V priečinkoch sa nič nezmení.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h389_priecinok_merani_sam() {
        let d = std::env::temp_dir().join(format!("sadic-h389-merania-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (program, merania, druhe) = (d.join("Zapisovac"), d.join("ZBER MERANI"), d.join("ine merania"));
        for p in [&program, &merania, &druhe] {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::create_dir_all(merania.join("_Krajiny")).unwrap();
        std::fs::create_dir_all(druhe.join("_setrice")).unwrap();
        let exe = merania.join("orchidea-zberac.exe");
        let prikaz = format!("@echo off\r\nstart \"ORCHIDEA zberac\" \"{}\" --skryte\r\n", exe.display());
        assert_eq!(zberac_z_prikazu(&prikaz), Some(exe.clone()));
        assert_eq!(zberac_z_prikazu("@echo off\r\nSTART \"x\" \"\" --skryte\r\n"), None);
        assert_eq!(zberac_z_prikazu("rem nič\n"), None);
        let nastavenie =
            format!("# ORCHIDEA – zberač meraní (R247)\npriecinok={}\ntema=tmava\n", druhe.display());
        assert_eq!(priecinok_z_nastavenia_zberaca(&nastavenie), Some(druhe.clone()));
        let pred = format!("{:?}", obsah(&d));
        // (c) Zapisovač bez údajov, bez zberača → priečinok programu, „nenašiel sa“
        assert_eq!(
            najdi_priecinok_merani(Some(&program), None, None),
            (Some(program.clone()), OdkialMerani::Nenasiel)
        );
        // (b) podľa príkazu zberača
        assert_eq!(
            najdi_priecinok_merani(Some(&program), Some(&prikaz), Some(&nastavenie)),
            (Some(merania.clone()), OdkialMerani::PodlaZberaca)
        );
        // (b) príkaz ukazuje na priečinok bez údajov → priečinok z nastavenia zberača
        let zly = format!(
            "start \"ORCHIDEA zberac\" \"{}\" --skryte\r\n",
            program.join("orchidea-zberac.exe").display()
        );
        assert_eq!(
            najdi_priecinok_merani(Some(&program), Some(&zly), Some(&nastavenie)),
            (Some(druhe.clone()), OdkialMerani::PodlaZberaca)
        );
        // (a) vedľa Zapisovača s údajmi má prednosť (aj „domov“ bez podčiarknika – ZIP pre kamaráta)
        std::fs::create_dir_all(program.join("domov")).unwrap();
        assert_eq!(
            najdi_priecinok_merani(Some(&program), Some(&prikaz), Some(&nastavenie)),
            (Some(program.clone()), OdkialMerani::VedlaZapisovaca)
        );
        assert!(ma_udaje_merani(&program) && ma_udaje_merani(&merania) && !ma_udaje_merani(&d.join("nie")));
        // súbor „_domov“ nie je priečinok
        let s = d.join("subor");
        std::fs::create_dir_all(&s).unwrap();
        std::fs::write(s.join("_domov"), b"x").unwrap();
        assert!(!ma_udaje_merani(&s));
        // len čítanie: v priečinkoch meraní sa nič nezmenilo (okrem toho, čo pridala skúška)
        std::fs::remove_dir(program.join("domov")).unwrap();
        std::fs::remove_file(s.join("_domov")).unwrap();
        std::fs::remove_dir(&s).unwrap();
        assert_eq!(format!("{:?}", obsah(&d)), pred);
        // texty riadka okna sú v katalógu (bez cesty)
        for o in [OdkialMerani::VedlaZapisovaca, OdkialMerani::PodlaZberaca, OdkialMerani::Nenasiel] {
            for j in crate::texty::Jazyk::VSETKY {
                let t = crate::texty::text(j, o.kluc_textu());
                assert!(t != "?" && !t.contains('\\') && !t.contains('/'), "{o:?} {j:?}: {t}");
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Mená a dĺžky všetkého pod `d` (zoradené) – kontrola, že sa nič nezmenilo.
    fn obsah(d: &Path) -> Vec<(PathBuf, u64)> {
        let mut v = Vec::new();
        let mut zasobnik = vec![d.to_path_buf()];
        while let Some(p) = zasobnik.pop() {
            for e in std::fs::read_dir(&p).into_iter().flatten().flatten() {
                let m = e.metadata().unwrap();
                if m.is_dir() {
                    zasobnik.push(e.path());
                }
                v.push((e.path(), if m.is_dir() { 0 } else { m.len() }));
            }
        }
        v.sort();
        v
    }
}
