//! A14 – počasie na domovskej obrazovke TV (Domov) v procese `klic --tv` (4. 12. 2026).
//!
//! - **Súhlas:** služby počasia sa krabička pýta až potom, čo používateľ v okne Domov → Počasie zadá miesto (kraj →
//!   obec z miestneho zoznamu `data/obce-sk-cz.tsv`). Voľba „Bez počasia“ sa uloží tiež, aby sa okno pri ďalšom
//!   štarte Domova neotvorilo samo znova ([`VolbaPocasia::Bez`]).
//! - **Uloženie voľby** na karte rovnakým spôsobom ako S3 (R429): priečinok `DOMOV/` na druhom oddiele FAT32
//!   spúšťacieho disku, inak na prvom (X96 = USB kľúč, vnútorná pamäť nikdy); oddiel je pripojený len na čas čítania
//!   alebo zápisu. FAT nemá premenovanie odolné voči výpadku, preto **dva sloty** s poradovým číslom a CRC-32
//!   (`DOMOV/pocasie-1`, `DOMOV/pocasie-2`, [`crate::s3::zapis_slot`]) – výpadok napájania počas zápisu nechá
//!   predošlú voľbu celú. Obsah slotu je krátky text ([`VolbaPocasia::text`]).
//! - **Von ide len** otázka na Open-Meteo (údaje CC BY 4.0) cez HTTPS so súradnicami zaokrúhlenými na 0,1° (~10 km)
//!   – adresa a rozbor odpovede sú spoločné so serverom zberača ([`sklenik_korene::pocasie`]). Server sa overuje
//!   zoznamom autorít Mozilla s časom zo siete (R435, [`crate::s3::cas_pre_overenie`]); bez času sa nič nepošle.
//! - **Súkromie záznamu:** výstup procesu ide správcovi systému a zberaču – kraj, obec ani súradnice sa nikdy
//!   nevypíšu (ani text chyby služby, ktorý môže súradnice zopakovať). Len „miesto uložené“, „bez počasia“,
//!   „údaje obnovené (3 dni)“, druh chyby. [`MiestoPocasia`] v `{:?}` obsah skryje.
//! - **Chladný systém:** vlákno `pocasie` spí na kanáli do ďalšieho času otázky (6, 12, 15, 18, 22 h – rovnako ako
//!   server zberača, [`sklenik_korene::pocasie::CASY`]), po chybe najskôr o 30 min; bez zadaného miesta spí, kým
//!   nepríde voľba. Domov sa prekreslí len pri zmene údajov.
//! - **Stav počasia** z kódu WMO (tabuľka 4677) – [`stav_z_kodu`].
//!
//! H162: v tom istom priečinku `DOMOV/` sú aj sloty `zberac-1`, `zberac-2` – meno a ikona dlaždíc S2 a S3 zo zberača
//! ([`crate::domov_zberaca`]).
//!
//! **H337 (vlastník 20. 12. 09:25 – „netreba na každej krabičke preklikávať kraj → obec“): miesto domácnosti zo
//! zberača** (`_poloha.txt` na PC – [`sklenik_korene::poloha`], proces 1 ho dá do `/run/sklenik/domov/poloha`) sa
//! uloží ako voľba samo: pri štarte Domova ešte pred prečítaním voľby ([`citaj_pri_starte`] – okno výberu sa
//! neotvorí), počas behu cez vlákno počasia ([`PrikazPocasia::Domacnost`]). Pravidlo [`pouzit_domacnost`]: voľba
//! nezadaná → áno; „Bez počasia“ → len raz (kým miesto domácnosti nebolo použité); predošlé miesto domácnosti a iné
//! na PC → nahradí sa; voľba používateľa → nikdy. Rozlíši to značka `DOMOV/pocasie-domacnost-1|2` (odtlačok miesta
//! domácnosti a odtlačok voľby, ktorá sa vtedy uložila – [`ZnackaDomacnosti`]). Na kartu zapisuje len proces TV.
//! Do záznamu len „miesto domácnosti zo zberača použité“, „bez miesta domácnosti“ a odtlačok 8 znakov.
//!
//! **H339 (20. 12. 2026) – miesto domácnosti z kľúča** (kľúč pre rodinu kamaráta bez zberača): Zapisovač zapíše na
//! prvý oddiel súbor [`SUBOR_POLOHY_KLUCA`] (`POLOHA.TXT`, riadok v tvare `_poloha.txt`). Pri štarte Domova, keď
//! zberač nedal miesto (nič v `/run` alebo „nič“), sa prečíta ([`poloha_z_kluca`]) a použije **tým istým pravidlom**
//! [`pouzit_domacnost`] – okno výberu sa neotvorí; voľba používateľa platí. Zberač s miestom má prednosť
//! ([`domacnost_pri_starte`]); jeho neskoršie miesto nahradí miesto z kľúča (značka má odtlačok miesta z kľúča).
//! Súbor sa nemení ani nemaže (len čítanie; najviac [`sklenik_korene::poloha::NAJVIAC_CITANIE`] bajtov). Do záznamu
//! len „miesto domácnosti z kľúča použité · odtlačok 1a2b3c4d“.

use crate::s3::{MiestoS3, OddielKarty, Otvorene};
use orchidea_tv::udalosti::{DenPredpovede, Pocasie, StavPocasia};
use sklenik_korene::pocasie as om;
use std::io;
use std::sync::mpsc;
use std::time::Duration;

/// Priečinok Domova na oddiele karty (vedľa `S3/`).
pub const PRIECINOK: &str = "DOMOV";
/// Slot s voľbou miesta (`DOMOV/pocasie-1`, `DOMOV/pocasie-2`).
const SLOT: &str = "pocasie";
/// Najdlhší názov kraja alebo obce (zoznam má najviac desiatky znakov).
const NAJDLHSI_NAZOV: usize = 100;
/// Dní predpovede na Domove (za dneškom – dnešok ukazuje „teraz“; ako návrh C, `tv/examples/navrh_domova`).
/// **H238** (vlastník 12. 12. 11:14 – „viac dní (5–7)“ z tej istej otázky): 6 (do H238 3). **H383** (Nastavenia →
/// Počasie → Počet dní 3 / 5 / 7): 7 – koľko ukázať, vyberie obrazovka.
pub const DNI_PREDPOVEDE: usize = 7;
/// **H238:** najviac hodín predpovede pre Domov (od polnoci dňa otázky – najbližšie vyberie obrazovka podľa času).
pub const HODIN_PREDPOVEDE: usize = 48;
/// Prvé čakanie na čas zo siete (potom dvojnásobné, najviac [`om::PO_CHYBE_S`]).
const CAKANIE_NA_CAS: Duration = Duration::from_secs(15);

// ---------------------------------------------------------------------------------------------------------------
// voľba miesta a jej uloženie
// ---------------------------------------------------------------------------------------------------------------

/// Miesto pre počasie: kraj a obec z miestneho zoznamu a súradnice zaokrúhlené na 0,1°. `{:?}` obsah skryje.
#[derive(Clone, PartialEq)]
pub struct MiestoPocasia {
    pub kraj: String,
    pub obec: String,
    pub sirka: f64,
    pub dlzka: f64,
}

impl std::fmt::Debug for MiestoPocasia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MiestoPocasia(skryté)")
    }
}

fn platny_nazov(t: &str) -> bool {
    !t.is_empty() && t.chars().count() <= NAJDLHSI_NAZOV && !t.chars().any(char::is_control)
}

impl MiestoPocasia {
    /// Nové miesto – súradnice sa zaokrúhlia na 0,1° (~10 km). Prázdny alebo priveľký názov, riadiaci znak
    /// v názve alebo súradnice mimo Zeme → `None`.
    pub fn nove(kraj: &str, obec: &str, sirka: f64, dlzka: f64) -> Option<MiestoPocasia> {
        let (kraj, obec) = (kraj.trim(), obec.trim());
        (platny_nazov(kraj)
            && platny_nazov(obec)
            && (-90.0..=90.0).contains(&sirka)
            && (-180.0..=180.0).contains(&dlzka))
        .then(|| MiestoPocasia {
            kraj: kraj.into(),
            obec: obec.into(),
            sirka: om::zaokruhli(sirka),
            dlzka: om::zaokruhli(dlzka),
        })
    }
}

/// Voľba používateľa v okne Počasia – uložená na karte.
#[derive(Debug, Clone, PartialEq)]
pub enum VolbaPocasia {
    Miesto(MiestoPocasia),
    /// „Bez počasia“ – okno sa samo neotvorí, služby sa krabička nepýta
    Bez,
}

const HLAVICKA: &str =
    "# ORCHIDEA OS – počasie na Domove (A14): voľba z okna na TV; súradnice zaokrúhlené na 0,1° (~10 km)";

impl VolbaPocasia {
    /// Text na kartu: hlavička a `bez`, alebo riadky `kraj=`, `obec=`, `sirka=`, `dlzka=` (čísla s bodkou).
    pub fn text(&self) -> String {
        match self {
            VolbaPocasia::Bez => format!("{HLAVICKA}\nbez\n"),
            VolbaPocasia::Miesto(m) => format!(
                "{HLAVICKA}\nkraj={}\nobec={}\nsirka={:.1}\ndlzka={:.1}\n",
                m.kraj, m.obec, m.sirka, m.dlzka
            ),
        }
    }

    /// Text z karty → voľba. Riadky `#` sa preskočia, neznáme kľúče tiež; `bez` spolu s miestom, chýbajúci kľúč,
    /// neplatné číslo alebo názov → `None` (okno sa ukáže znova).
    pub fn z_textu(t: &str) -> Option<VolbaPocasia> {
        let (mut bez, mut kraj, mut obec, mut sirka, mut dlzka) = (false, None, None, None, None);
        for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
            match r.split_once('=') {
                None if r == "bez" => bez = true,
                None => return None,
                Some(("kraj", x)) => kraj = Some(x),
                Some(("obec", x)) => obec = Some(x),
                Some(("sirka", x)) => sirka = Some(x.trim().parse::<f64>().ok()?),
                Some(("dlzka", x)) => dlzka = Some(x.trim().parse::<f64>().ok()?),
                Some(_) => {}
            }
        }
        let miesto = kraj.is_some() || obec.is_some() || sirka.is_some() || dlzka.is_some();
        match (bez, miesto) {
            (true, false) => Some(VolbaPocasia::Bez),
            (false, true) => MiestoPocasia::nove(kraj?, obec?, sirka?, dlzka?).map(VolbaPocasia::Miesto),
            _ => None,
        }
    }
}

/// Karta krabičky – priečinok `DOMOV/` (oddiel sa pripojí len na čas čítania alebo zápisu, ako `S3/`); H76:
/// `ORCHIDEA/NASTAVENIA/DOMOV/` na 2. oddiele ([`crate::nastavenia_oddiel`]).
#[derive(Debug, Clone)]
pub struct KartaDomova(pub OddielKarty);

impl MiestoS3 for KartaDomova {
    fn otvor(&self) -> io::Result<Otvorene> {
        crate::nastavenia_oddiel::otvor(&self.0, PRIECINOK)
    }
}

/// Karta tohto procesu – disk s nastavením ORCHIDEA (ako S3, [`crate::s3::disk_karty`]).
pub fn karta() -> Option<KartaDomova> {
    let disk = crate::s3::disk_karty()?;
    OddielKarty::spustacieho_disku(&disk).ok().map(KartaDomova)
}

/// Uložená voľba; `Ok(None)` = nič uložené (prvé spustenie) alebo nečitateľný obsah.
pub fn citaj<M: MiestoS3>(m: &M) -> io::Result<Option<VolbaPocasia>> {
    let o = m.otvor()?;
    let obsah = crate::s3::citaj_slot(o.priecinok(), SLOT)?;
    Ok(obsah.and_then(|b| VolbaPocasia::z_textu(&String::from_utf8_lossy(&b))))
}

/// Uloží voľbu (do staršieho slotu, `fsync`).
pub fn uloz<M: MiestoS3>(m: &M, v: &VolbaPocasia) -> io::Result<()> {
    let o = m.otvor()?;
    crate::s3::zapis_slot(o.priecinok(), SLOT, v.text().as_bytes()).map(|_| ())
}

/// Riadok záznamu po štarte Domova (bez miesta): `None` = karta nedostupná, `Some(None)` = nič uložené.
pub fn popis_volby(v: Option<Option<&VolbaPocasia>>) -> &'static str {
    match v {
        None => "karta nedostupná – voľba miesta sa neuloží",
        Some(None) => "miesto nezadané – okno výberu",
        Some(Some(VolbaPocasia::Miesto(_))) => "miesto uložené",
        Some(Some(VolbaPocasia::Bez)) => "bez počasia (uložené)",
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H337: miesto domácnosti zo zberača
// ---------------------------------------------------------------------------------------------------------------

/// **H337:** slot značky miesta domácnosti (`DOMOV/pocasie-domacnost-1`, `-2`) – vedľa voľby, rovnaký zápis.
const SLOT_DOMACNOSTI: &str = "pocasie-domacnost";
/// **H337:** kraj miesta domácnosti, keď obec v miestnom zozname nie je (kraj sa na Domove neukazuje – okno výberu
/// začína vždy prvým krajom).
pub const KRAJ_DOMACNOSTI: &str = "Domácnosť";

const HLAVICKA_DOMACNOSTI: &str =
    "# ORCHIDEA OS – počasie na Domove (H337): miesto domácnosti zo zberača použité (odtlačky, nie miesto)";

/// **H337 – značka na karte:** miesto domácnosti s odtlačkom `domacnost` ([`sklenik_korene::poloha`]) bolo použité
/// a voľba, ktorá sa vtedy uložila, má odtlačok textu `volba` ([`odtlacok_volby`]). Voľba na karte s iným odtlačkom
/// je voľba používateľa – tú miesto domácnosti nikdy neprepíše. Na kartu len odtlačky (miesto je vo voľbe).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZnackaDomacnosti {
    pub domacnost: String,
    pub volba: String,
}

fn je_odtlacok(t: &str) -> bool {
    t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit())
}

impl ZnackaDomacnosti {
    /// Text na kartu: hlavička, `domacnost=<odtlačok>`, `volba=<odtlačok>`.
    pub fn text(&self) -> String {
        format!("{HLAVICKA_DOMACNOSTI}\ndomacnost={}\nvolba={}\n", self.domacnost, self.volba)
    }

    /// Text z karty → značka; chýbajúci alebo neplatný odtlačok → `None` (ako bez značky).
    pub fn z_textu(t: &str) -> Option<ZnackaDomacnosti> {
        let (mut domacnost, mut volba) = (None, None);
        for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
            match r.split_once('=') {
                Some(("domacnost", x)) => domacnost = Some(x.trim()),
                Some(("volba", x)) => volba = Some(x.trim()),
                _ => {}
            }
        }
        let (d, v) = (domacnost.filter(|x| je_odtlacok(x))?, volba.filter(|x| je_odtlacok(x))?);
        Some(ZnackaDomacnosti { domacnost: d.into(), volba: v.into() })
    }
}

/// **H337:** odtlačok BLAKE3 kanonického textu voľby ([`VolbaPocasia::text`]).
pub fn odtlacok_volby(v: &VolbaPocasia) -> String {
    sklenik_korene::domov::odtlacok(v.text().as_bytes())
}

/// **H337 – pravidlo:** použiť miesto domácnosti s odtlačkom `odtlacok`? Áno, keď voľba na karte nie je (nezadané),
/// keď je „Bez počasia“ a miesto domácnosti ešte nikdy nebolo použité (bez značky – vlastník 20. 12.: aj tam, kde
/// zvolil „Bez“, ale len raz), a keď je na karte stále predošlé miesto domácnosti (voľba so značkou) a miesto na PC
/// sa zmenilo (iný odtlačok). Voľba používateľa (iné miesto alebo „Bez“ po použití) platí.
pub fn pouzit_domacnost(
    volba: Option<&VolbaPocasia>,
    znacka: Option<&ZnackaDomacnosti>,
    odtlacok: &str,
) -> bool {
    match volba {
        None => true,
        Some(VolbaPocasia::Bez) => znacka.is_none(),
        Some(v @ VolbaPocasia::Miesto(_)) => {
            znacka.is_some_and(|z| z.domacnost != odtlacok && z.volba == odtlacok_volby(v))
        }
    }
}

/// **H337:** kraj obce z miestneho zoznamu (`data/obce-sk-cz.tsv`: krajina, kraj, obec, šírka, dĺžka) – obec podľa
/// mena (presne, inak bez ohľadu na veľkosť písmen), pri viacerých krajoch najbližšia k súradniciam domácnosti.
pub fn kraj_obce(obce: &str, obec: &str, sirka: f64, dlzka: f64) -> Option<String> {
    let mut najblizsi: Option<(bool, f64, &str)> = None;
    let mala = obec.to_lowercase();
    for r in obce.lines().filter(|r| !r.starts_with('#')) {
        let c: Vec<&str> = r.split('\t').collect();
        let &[_, kraj, o, s, d] = c.as_slice() else { continue };
        let presne = o == obec;
        if !presne && o.to_lowercase() != mala {
            continue;
        }
        let (Ok(s), Ok(d)) = (s.parse::<f64>(), d.parse::<f64>()) else { continue };
        let vzdialenost = (s - sirka).powi(2) + (d - dlzka).powi(2);
        // presná zhoda mena má prednosť pred zhodou bez veľkosti písmen, potom najbližšia
        if najblizsi.is_none_or(|(p, v, _)| (presne, -vzdialenost) > (p, -v)) {
            najblizsi = Some((presne, vzdialenost, kraj));
        }
    }
    najblizsi.map(|(_, _, k)| k.to_string())
}

/// **H337:** miesto domácnosti → miesto počasia: obec a súradnice domácnosti (už zaokrúhlené na 0,1°), kraj
/// z miestneho zoznamu ([`kraj_obce`]), inak [`KRAJ_DOMACNOSTI`].
pub fn miesto_domacnosti(p: &sklenik_korene::poloha::Poloha, obce: &str) -> Option<MiestoPocasia> {
    let kraj = kraj_obce(obce, &p.obec, p.sirka, p.dlzka).unwrap_or_else(|| KRAJ_DOMACNOSTI.into());
    MiestoPocasia::nove(&kraj, &p.obec, p.sirka, p.dlzka)
}

/// **H337:** voľba a značka miesta domácnosti jedným otvorením karty (nečitateľný obsah = nič).
pub fn citaj_so_znackou<M: MiestoS3>(m: &M) -> io::Result<(Option<VolbaPocasia>, Option<ZnackaDomacnosti>)> {
    let o = m.otvor()?;
    let text = |slot: &str| -> io::Result<Option<String>> {
        Ok(crate::s3::citaj_slot(o.priecinok(), slot)?.map(|b| String::from_utf8_lossy(&b).into_owned()))
    };
    let volba = text(SLOT)?.and_then(|t| VolbaPocasia::z_textu(&t));
    let znacka = text(SLOT_DOMACNOSTI)?.and_then(|t| ZnackaDomacnosti::z_textu(&t));
    Ok((volba, znacka))
}

/// **H337:** uloží miesto domácnosti ako voľbu a značku (jedno otvorenie karty; najprv voľba – výpadok medzi
/// zápismi nechá miesto bez značky, počasie funguje).
pub fn uloz_domacnost<M: MiestoS3>(m: &M, miesto: &MiestoPocasia, odtlacok: &str) -> io::Result<()> {
    let v = VolbaPocasia::Miesto(miesto.clone());
    let z = ZnackaDomacnosti { domacnost: odtlacok.into(), volba: odtlacok_volby(&v) };
    let o = m.otvor()?;
    crate::s3::zapis_slot(o.priecinok(), SLOT, v.text().as_bytes())?;
    crate::s3::zapis_slot(o.priecinok(), SLOT_DOMACNOSTI, z.text().as_bytes()).map(|_| ())
}

/// **H339:** odkiaľ je miesto domácnosti pri štarte Domova (len do riadka záznamu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZdrojDomacnosti {
    /// zberač (`/run/sklenik/domov/poloha`, H337)
    Zberac,
    /// `POLOHA.TXT` na 1. oddiele kľúča (Zapisovač, H339)
    Kluc,
}

impl ZdrojDomacnosti {
    fn text(self) -> &'static str {
        match self {
            ZdrojDomacnosti::Zberac => "zo zberača",
            ZdrojDomacnosti::Kluc => "z kľúča",
        }
    }
}

/// **H339:** súbor s miestom domácnosti na 1. oddiele kľúča (zapísal Zapisovač; tvar `_poloha.txt`).
pub const SUBOR_POLOHY_KLUCA: &str = "POLOHA.TXT";
/// Windows pri skrytých príponách pridá ešte „.txt“.
const SUBOR_POLOHY_KLUCA_WINDOWS: &str = "POLOHA.TXT.txt";

/// **H339:** miesto domácnosti z [`SUBOR_POLOHY_KLUCA`] v koreni 1. oddielu `koren` a odtlačok jeho kanonického
/// zápisu (ten istý ako zo zberača pre to isté miesto). Súbor nie je, nie je obyčajný súbor (odkaz, priečinok) alebo
/// nemá platný riadok → `None` (nič – nie „nič“ zberača). Len čítanie.
pub fn poloha_z_kluca<M: MiestoS3>(koren: &M) -> Option<(sklenik_korene::poloha::MiestoDomacnosti, String)> {
    use std::io::{Read, Seek, SeekFrom};
    let o = koren.otvor().ok()?;
    let p = [SUBOR_POLOHY_KLUCA, SUBOR_POLOHY_KLUCA_WINDOWS]
        .iter()
        .map(|n| o.priecinok().join(n))
        .find(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_file()))?;
    let mut f = std::fs::File::open(p).ok()?;
    let najviac = sklenik_korene::poloha::NAJVIAC_CITANIE;
    let od = f.metadata().ok()?.len().saturating_sub(najviac);
    f.seek(SeekFrom::Start(od)).ok()?;
    let mut d = Vec::new();
    f.take(najviac).read_to_end(&mut d).ok()?;
    if od > 0 {
        let zaciatok = d.iter().position(|&b| b == b'\n').map_or(d.len(), |i| i + 1);
        d.drain(..zaciatok);
    }
    let poloha = sklenik_korene::poloha::z_textu(&String::from_utf8_lossy(&d))?;
    let m = sklenik_korene::poloha::MiestoDomacnosti { poloha: Some(poloha) };
    let odtlacok = m.odtlacok();
    Some((m, odtlacok))
}

/// **H339 – štart Domova:** miesto domácnosti zo zberača, keď má miesto (zberač má prednosť); inak z kľúča
/// (`z_kluca` sa zavolá len vtedy – 1. oddiel sa pripojí len bez miesta zo zberača); inak to, čo dal zberač.
pub fn domacnost_pri_starte(
    zo_zberaca: Option<(sklenik_korene::poloha::MiestoDomacnosti, String)>,
    z_kluca: impl FnOnce() -> Option<(sklenik_korene::poloha::MiestoDomacnosti, String)>,
) -> (Option<(sklenik_korene::poloha::MiestoDomacnosti, String)>, ZdrojDomacnosti) {
    match zo_zberaca {
        Some(z) if z.0.poloha.is_some() => (Some(z), ZdrojDomacnosti::Zberac),
        z => match z_kluca() {
            Some(k) => (Some(k), ZdrojDomacnosti::Kluc),
            None => (z, ZdrojDomacnosti::Zberac),
        },
    }
}

/// **H337:** riadok záznamu – nikdy obec ani súradnice, odtlačok 8 znakov.
fn riadok_domacnosti(co: &str, odtlacok: &str) -> String {
    format!("počasie: {co} · odtlačok {}", sklenik_korene::domov::kratky(odtlacok))
}

/// **H337 – štart Domova:** voľba z karty (`Ok(None)` = nič uložené); keď proces 1 dal do `/run` miesto domácnosti
/// (`domacnost` – miesto a odtlačok zápisu) a [`pouzit_domacnost`] dovolí, uloží sa na kartu ešte pred prečítaním
/// voľby Domovom – okno výberu sa neotvorí a vlákno počasia sa hneď pýta. Druhá hodnota: riadok záznamu. **H339:**
/// `zdroj` – zberač alebo kľúč (`POLOHA.TXT`); pravidlo rovnaké, líši sa len riadok.
pub fn citaj_pri_starte<M: MiestoS3>(
    m: &M,
    domacnost: Option<&(sklenik_korene::poloha::MiestoDomacnosti, String)>,
    zdroj: ZdrojDomacnosti,
    obce: &str,
) -> io::Result<(Option<VolbaPocasia>, Option<String>)> {
    let (volba, znacka) = citaj_so_znackou(m)?;
    let Some((md, odtlacok)) = domacnost else { return Ok((volba, None)) };
    let Some(miesto) = md.poloha.as_ref().and_then(|p| miesto_domacnosti(p, obce)) else {
        return Ok((volba, None));
    };
    if !pouzit_domacnost(volba.as_ref(), znacka.as_ref(), odtlacok) {
        return Ok((volba, None));
    }
    let z = zdroj.text();
    let r = match uloz_domacnost(m, &miesto, odtlacok) {
        Ok(()) => riadok_domacnosti(&format!("miesto domácnosti {z} použité"), odtlacok),
        Err(e) => riadok_domacnosti(
            &format!("miesto domácnosti {z} použité len do vypnutia (karta: {:?})", e.kind()),
            odtlacok,
        ),
    };
    Ok((Some(VolbaPocasia::Miesto(miesto)), Some(r)))
}

/// **H337 – počas behu Domova** (nové miesto domácnosti v `/run`): rozhodne podľa voľby a značky na karte, nič
/// nezapisuje – miesto (ak sa má použiť) ide cez Domov vláknu počasia ([`PrikazPocasia::Domacnost`]), ktoré je počas
/// behu jediným zapisovačom voľby. Druhá hodnota: riadok záznamu, keď sa miesto nepoužije.
pub fn domacnost_pocas_behu<M: MiestoS3>(
    m: &M,
    md: &sklenik_korene::poloha::MiestoDomacnosti,
    odtlacok: &str,
    obce: &str,
) -> (Option<MiestoPocasia>, Option<String>) {
    let Some(miesto) = md.poloha.as_ref().and_then(|p| miesto_domacnosti(p, obce)) else {
        return (None, Some(riadok_domacnosti("bez miesta domácnosti (zberač)", odtlacok)));
    };
    match citaj_so_znackou(m) {
        Ok((v, z)) if pouzit_domacnost(v.as_ref(), z.as_ref(), odtlacok) => (Some(miesto), None),
        Ok(_) => {
            (None, Some(riadok_domacnosti("miesto domácnosti zo zberača – platí voľba na karte", odtlacok)))
        }
        Err(e) => (None, Some(format!("počasie: karta sa nedá prečítať ({:?})", e.kind()))),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// odpoveď služby → údaje Domova
// ---------------------------------------------------------------------------------------------------------------

/// Kód počasia WMO (tabuľka 4677 „present weather“, ww 00–99) → zjednodušený stav na Domove.
///
/// Open-Meteo posiela podmnožinu podľa svojej dokumentácie („WMO Weather interpretation codes“):
///
/// | kód | význam (Open-Meteo) | stav |
/// |---|---|---|
/// | 0 | jasno | Jasno |
/// | 1 | prevažne jasno | Jasno |
/// | 2 | polojasno | Polojasno |
/// | 3 | zamračené | Zamracene |
/// | 45, 48 | hmla, hmla s námrazou | Hmla |
/// | 51, 53, 55 · 56, 57 | mrholenie · mrznúce mrholenie | Dazd |
/// | 61, 63, 65 · 66, 67 | dážď · mrznúci dážď | Dazd |
/// | 71, 73, 75 · 77 | sneženie · snehové zrná | Sneh |
/// | 80, 81, 82 | dažďové prehánky | Dazd |
/// | 85, 86 | snehové prehánky | Sneh |
/// | 95 · 96, 99 | búrka · búrka s krupobitím | Burka |
///
/// Ostatné kódy tabuľky 4677 (služba ich dnes neposiela) podľa skupín tabuľky: 04–12 a 40–49 zákal, dym, prach,
/// hmla → Hmla; 13, 17, 19, 29 a 91–99 blesky, búrka, lievik → Burka; 20–27 zrážky v poslednej hodine podľa druhu
/// (22, 26 sneh → Sneh, 27 krúpy → Burka, inak Dazd); 28 hmla v poslednej hodine → Hmla; 30–35 prachová búrka →
/// Hmla, 36–39 snehová fujavica → Sneh; 50–67 → Dazd, 68–79 (dážď so snehom, sneh, krúpky) → Sneh; 80–84 → Dazd
/// (83, 84 dážď so snehom → Sneh), 85–90 → Sneh, krúpy 89, 90 → Burka; 14–16, 18 (zrážky na obzore, húlavy) a kódy
/// mimo tabuľky → Zamracene (neutrálny stav).
pub fn stav_z_kodu(kod: u8) -> StavPocasia {
    use StavPocasia::*;
    match kod {
        0 | 1 => Jasno,
        2 => Polojasno,
        3 => Zamracene,
        4..=12 | 28 | 30..=35 | 40..=49 => Hmla,
        13 | 17 | 19 | 27 | 29 | 89 | 90 | 91..=99 => Burka,
        22 | 26 | 36..=39 | 68..=79 | 83..=88 => Sneh,
        20 | 21 | 23..=25 | 50..=67 | 80..=82 => Dazd,
        _ => Zamracene,
    }
}

/// Stupne Celzia na celé číslo, polovica od nuly (−0,4 → 0 – celé číslo nemá „−0“).
fn stupne(x: f64) -> i16 {
    x.round().clamp(-99.0, 99.0) as i16
}

/// Deň v týždni z dátumu „RRRR-MM-DD“ (1 = pondelok … 7 = nedeľa, ISO 8601).
fn den_v_tyzdni(datum: &str) -> Option<u8> {
    let mut c = datum.split('-').map(|x| x.parse::<u32>().ok());
    let (r, m, d) = (c.next()??, c.next()??, c.next()??);
    if c.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let dni = sklenik_korene::cas::dni_z_datumu(r as i32, m, d);
    // 1. 1. 1970 bol štvrtok
    Some(((dni + 3).rem_euclid(7) + 1) as u8)
}

/// Odpoveď služby → počasie pre Domov: teraz (teplota a stav sú povinné) a [`DNI_PREDPOVEDE`] dní po dnešku
/// (`dnes` = miestny dátum „RRRR-MM-DD“); deň bez kódu alebo teplôt sa preskočí.
pub fn pocasie_z_odpovede(o: &om::Odpoved, obec: &str, dnes: &str) -> Option<Pocasie> {
    let predpoved = o
        .dni
        .iter()
        .filter(|d| d.datum.as_str() > dnes)
        .filter_map(|d| {
            Some(DenPredpovede {
                den_v_tyzdni: den_v_tyzdni(&d.datum)?,
                stav: stav_z_kodu(d.kod?),
                max_c: stupne(d.max?),
                min_c: stupne(d.min?),
                // H383: kód WMO pre ikonu z 29 druhov
                kod: d.kod,
            })
        })
        .take(DNI_PREDPOVEDE)
        .collect();
    // H238: hodiny od dnešnej polnoci („RRRR-MM-DDTHH:MM“), bez teploty alebo kódu sa preskočia
    let hodiny = o
        .hodiny
        .iter()
        .filter(|h| h.cas.get(..10).is_some_and(|d| d >= dnes))
        .filter_map(|h| {
            let (d, c) = h.cas.split_once('T')?;
            let mut x = d.split('-').map(|p| p.parse::<u16>().ok());
            let (r, m, den) = (x.next()??, x.next()??, x.next()??);
            let hodina = c.get(..2)?.parse::<u8>().ok().filter(|h| *h < 24)?;
            Some(orchidea_tv::udalosti::HodinaPredpovede {
                datum: (r, u8::try_from(m).ok()?, u8::try_from(den).ok()?),
                hodina,
                stav: stav_z_kodu(h.kod?),
                teplota_c: stupne(h.teplota?),
            })
        })
        .take(HODIN_PREDPOVEDE)
        .collect();
    let t = &o.teraz;
    // H383: východ a západ slnka dnes (prázdne = služba neposlala)
    let dnes_den = o.dni.iter().find(|d| d.datum == dnes);
    let cas_slnka = |s: Option<&String>| s.filter(|s| !s.is_empty()).cloned();
    Some(Pocasie {
        obec: obec.into(),
        teplota_c: stupne(t.teplota?),
        stav: stav_z_kodu(t.kod?),
        predpoved,
        pocitova_c: t.pocitova.map(stupne),
        vietor_kmh: t.vietor_kmh.filter(|v| v.is_finite() && *v >= 0.0).map(|v| v.round().min(999.0) as u16),
        zrazky_mm: t.zrazky_mm.filter(|z| z.is_finite() && *z >= 0.0).map(|z| z as f32),
        hodiny,
        kod: t.kod,
        je_den: t.je_den,
        vychod: cas_slnka(dnes_den.map(|d| &d.vychod)),
        zapad: cas_slnka(dnes_den.map(|d| &d.zapad)),
    })
}

/// „1 deň“, „3 dni“, „5 dní“.
fn dni(n: usize) -> String {
    match n {
        1 => "1 deň".into(),
        2..=4 => format!("{n} dni"),
        _ => format!("{n} dní"),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// vlákno `pocasie`
// ---------------------------------------------------------------------------------------------------------------

/// Príkaz pre vlákno počasia.
#[derive(Debug, Clone, PartialEq)]
pub enum PrikazPocasia {
    /// nová voľba z okna – uloží sa na kartu; miesto → hneď otázka, bez → koniec otázok a Domov bez počasia
    Volba(VolbaPocasia),
    /// **H337:** miesto domácnosti zo zberača a odtlačok jeho zápisu – vlákno pravidlo [`pouzit_domacnost`] overí
    /// znova na karte (medzitým mohol používateľ zvoliť sám), uloží voľbu so značkou a hneď sa pýta služby
    Domacnost(MiestoPocasia, String),
}

/// Druh chyby – jediné, čo o neúspechu ide do záznamu. **H452** (čierna skrinka 25. 12., obraz pre používateľa:
/// „počasie: chyba (odpoveď)“ bez ďalšieho – príčina sa nedala určiť): „odpoveď“ rozlíšená na stav HTTP, nečitateľný
/// JSON, chýbajúce údaje a poškodenú odpoveď HTTP. Stále bez textu služby (môže zopakovať súradnice).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DruhChyby {
    Siet,
    Tls,
    /// stav HTTP iný ako 200 (a nie presmerovanie s `Location`)
    Stav(u16),
    /// telo nie je JSON v tvare odpovede (alebo `{"error": true}`)
    Json,
    /// odpoveď bez teploty alebo stavu teraz
    BezUdajov,
    /// poškodená odpoveď HTTP, kódovanie, adresa presmerovania, priveľa presmerovaní
    Http,
}

impl DruhChyby {
    fn slovo(self) -> String {
        match self {
            DruhChyby::Siet => "sieť".into(),
            DruhChyby::Tls => "tls".into(),
            DruhChyby::Stav(s) => format!("odpoveď HTTP {s}"),
            DruhChyby::Json => "odpoveď – nečitateľný JSON".into(),
            DruhChyby::BezUdajov => "odpoveď bez teploty alebo stavu".into(),
            DruhChyby::Http => "odpoveď – poškodená HTTP".into(),
        }
    }
}

fn druh(e: &orchidea_siet::http::Chyba) -> DruhChyby {
    use orchidea_siet::http::Chyba;
    match e {
        Chyba::Tls(_) | Chyba::Zabezpecene(_) => DruhChyby::Tls,
        Chyba::Preklad(_) | Chyba::Spojenie(_) => DruhChyby::Siet,
        // poškodená odpoveď HTTP, kódovanie, presmerovania
        _ => DruhChyby::Http,
    }
}

fn teraz_s() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Najviac presmerovaní otázky na službu počasia.
const PRESMEROVANI: usize = 2;
/// H59: najväčší zvyšok tela presmerovania alebo chybovej odpovede, ktorý sa dočíta (spojenie ostane v bazéne).
const ZVYSOK_TELA: u64 = 16 << 10;

/// Jedna otázka na službu (HTTPS s overením servera časom `teraz_s`). Text chyby sa nevracia – môže obsahovať
/// adresu so súradnicami. H59: spojenie z bazéna procesu (`orchidea_siet::bazen`) – otázky sú hodiny od seba
/// (spojenie dovtedy zanikne), znova sa použije len pri rýchlej zmene miesta.
fn stiahni(m: &MiestoPocasia, teraz_s: i64) -> Result<om::Odpoved, DruhChyby> {
    use orchidea_siet::{bazen, http};
    let (overenie, _) = orchidea_siet::x509::Overenie::mozilla(teraz_s);
    let nastavenie = http::Nastavenie {
        cakanie: Duration::from_secs(15),
        necinnost: Duration::from_secs(30),
        presmerovani: 0,
        overenie: Some(&overenie),
    };
    let mut preloz = |meno: &str| http::preloz_systemom(meno).map_err(http::Chyba::Spojenie);
    let mut url = http::Url::rozober(&om::adresa(m.sirka, m.dlzka)).map_err(|e| druh(&e))?;
    for _ in 0..=PRESMEROVANI {
        let mut odp =
            bazen::ziadaj(bazen::spolocny(), http::Metoda::Get, &url, &[], None, &mut preloz, &nastavenie)
                .map_err(|z| druh(&z.chyba))?;
        match (odp.hlavicka.stav, odp.hlavicka.pole("location")) {
            (200, _) => {
                let telo = odp.telo.cele(1 << 20).map_err(|_| DruhChyby::Siet)?;
                return om::rozober_odpoved(&String::from_utf8_lossy(&telo)).map_err(|_| DruhChyby::Json);
            }
            // nikdy zo zabezpečeného na nezabezpečené (`Url::spoj`)
            (301 | 302 | 303 | 307 | 308, Some(kam)) => {
                let novy = url.spoj(kam).map_err(|e| druh(&e))?;
                odp.telo.zahod_zvysok(ZVYSOK_TELA);
                url = novy;
            }
            (stav, _) => {
                odp.telo.zahod_zvysok(ZVYSOK_TELA);
                return Err(DruhChyby::Stav(stav));
            }
        }
    }
    Err(druh(&http::Chyba::PrilisVelaPresmerovani))
}

/// **H489:** opakované čítanie voľby z karty, ktorá bola pri štarte Domova zaneprázdnená ([`citaj_pri_starte`]).
pub type CitajZnova = Box<dyn FnMut() -> io::Result<(Option<VolbaPocasia>, Option<String>)> + Send>;

/// H489: jeden pokus o voľbu z karty; prečítaná (alebo iná chyba ako zaneprázdnená karta) → `citaj` sa už nevolá.
fn docitaj_volbu(citaj: &mut Option<CitajZnova>) -> Option<MiestoPocasia> {
    let (v, riadok) = match citaj.as_mut()?() {
        Err(e) if crate::karta_pripojenie::je_zaneprazdnena(&e) => return None,
        Err(_) => (None, None),
        Ok(x) => x,
    };
    *citaj = None;
    println!("TV počasie: karta prečítaná dodatočne – {}", popis_volby(Some(v.as_ref())));
    if let Some(r) = riadok {
        println!("TV {r}");
    }
    match v {
        Some(VolbaPocasia::Miesto(m)) => Some(m),
        _ => None,
    }
}

/// Spustí vlákno počasia: `karta` = kam sa ukladá voľba, `miesto` = uložené miesto (alebo `None`), `posli` = vloží
/// počasie do kanála Domova (`None` = bez počasia). Vlákno skončí, keď Domov zahodí odosielač príkazov.
/// **H489:** `znova` = voľba sa pri štarte nedala prečítať – vlákno ju prečíta samo, keď sa karta uvoľní (riedke
/// pokusy), a hneď sa pýta služby.
pub fn spusti_vlakno<M: MiestoS3 + Send + 'static>(
    karta: Option<M>,
    miesto: Option<MiestoPocasia>,
    mut znova: Option<CitajZnova>,
    posli: Box<dyn Fn(Option<Pocasie>) + Send>,
) -> io::Result<mpsc::Sender<PrikazPocasia>> {
    let (tx, rx) = mpsc::channel::<PrikazPocasia>();
    std::thread::Builder::new().name("pocasie".into()).spawn(move || {
        let mut pokusov = 0;
        let zostavene = crate::aktualizacia::cas() as i64;
        let mut miesto = miesto;
        // čas otázky z CASY, pre ktorý sú údaje; čas posledného neúspechu a jeho druh (do záznamu len pri zmene)
        let mut hotovy: Option<(i64, usize)> = None;
        let mut chyba: Option<(i64, DruhChyby)> = None;
        let mut cakanie_na_cas = CAKANIE_NA_CAS;
        let mut posledne: Option<Pocasie> = None;
        loop {
            // spánok do ďalšej otázky (bez miesta do príkazu); bez času zo siete čakanie 15 s, 30 s, … najviac 30 min
            let cakaj = miesto.as_ref().map(|_| {
                let t = teraz_s();
                match crate::s3::cas_pre_overenie(t, zostavene) {
                    Some(t) => {
                        let kedy = om::kedy_sa_pytat(t, hotovy, chyba.map(|c| c.0));
                        Duration::from_secs((kedy - t).max(0) as u64)
                    }
                    None => {
                        let c = cakanie_na_cas;
                        cakanie_na_cas = (c * 2).min(Duration::from_secs(om::PO_CHYBE_S as u64));
                        c
                    }
                }
            });
            let prikaz = match cakaj {
                Some(c) => rx.recv_timeout(c),
                None if znova.is_some() => {
                    let r = rx.recv_timeout(crate::karta_pripojenie::dalsi_pokus(pokusov));
                    if matches!(r, Err(mpsc::RecvTimeoutError::Timeout)) {
                        pokusov += 1;
                        miesto = docitaj_volbu(&mut znova);
                        continue;
                    }
                    r
                }
                None => rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            };
            match prikaz {
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Ok(PrikazPocasia::Volba(v)) => {
                    znova = None; // voľba človeka platí – stará z karty ju neprepíše
                    match karta.as_ref().map(|k| uloz(k, &v)) {
                        Some(Ok(())) => println!("TV počasie: voľba uložená na kartu"),
                        Some(Err(e)) => println!("TV počasie: voľba sa neuložila na kartu ({e})"),
                        None => println!("TV počasie: voľba sa neuložila – karta nedostupná"),
                    }
                    hotovy = None;
                    chyba = None;
                    posledne = None;
                    cakanie_na_cas = CAKANIE_NA_CAS;
                    miesto = match v {
                        VolbaPocasia::Miesto(m) => Some(m),
                        VolbaPocasia::Bez => {
                            posli(None);
                            None
                        }
                    };
                }
                Ok(PrikazPocasia::Domacnost(m, odtlacok)) => {
                    // H337: pravidlo znova na karte – voľba používateľa, ktorá prišla skôr, platí
                    let co = match karta.as_ref().map(|k| {
                        citaj_so_znackou(k).map(|(v, z)| pouzit_domacnost(v.as_ref(), z.as_ref(), &odtlacok))
                    }) {
                        Some(Ok(false)) => {
                            println!(
                                "TV {}",
                                riadok_domacnosti(
                                    "miesto domácnosti zo zberača – platí voľba na karte",
                                    &odtlacok
                                )
                            );
                            continue;
                        }
                        Some(Ok(true)) => match karta.as_ref().map(|k| uloz_domacnost(k, &m, &odtlacok)) {
                            Some(Err(e)) => format!(
                                "miesto domácnosti zo zberača použité len do vypnutia (karta: {:?})",
                                e.kind()
                            ),
                            _ => "miesto domácnosti zo zberača použité".into(),
                        },
                        Some(Err(e)) => format!(
                            "miesto domácnosti zo zberača použité len do vypnutia (karta: {:?})",
                            e.kind()
                        ),
                        None => {
                            "miesto domácnosti zo zberača použité len do vypnutia (karta nedostupná)".into()
                        }
                    };
                    println!("TV {}", riadok_domacnosti(&co, &odtlacok));
                    hotovy = None;
                    chyba = None;
                    posledne = None;
                    cakanie_na_cas = CAKANIE_NA_CAS;
                    miesto = Some(m);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let Some(m) = miesto.as_ref() else { continue };
                    // čas zo siete ešte nie je – nič sa nepošle, čakanie pokračuje
                    let Some(t) = crate::s3::cas_pre_overenie(teraz_s(), zostavene) else { continue };
                    cakanie_na_cas = CAKANIE_NA_CAS;
                    let (r, mes, d, ..) = sklenik_korene::cas::miestny(t);
                    let dnes = format!("{r:04}-{mes:02}-{d:02}");
                    match stiahni(m, t).map(|o| pocasie_z_odpovede(&o, &m.obec, &dnes)) {
                        Ok(Some(p)) => {
                            hotovy = Some(om::cas_otazky(t));
                            chyba = None;
                            println!("TV počasie: údaje obnovené ({})", dni(p.predpoved.len()));
                            if posledne.as_ref() != Some(&p) {
                                posledne = Some(p.clone());
                                posli(Some(p));
                            }
                        }
                        vysledok => {
                            let druh_chyby = match vysledok {
                                Err(x) => x,
                                // odpoveď bez teploty alebo stavu teraz
                                Ok(_) => DruhChyby::BezUdajov,
                            };
                            if chyba.map(|c| c.1) != Some(druh_chyby) {
                                println!(
                                    "TV počasie: chyba ({}) – ďalší pokus najskôr o 30 min",
                                    druh_chyby.slovo()
                                );
                            }
                            chyba = Some((t, druh_chyby));
                        }
                    }
                }
            }
        }
    })?;
    Ok(tx)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn miesto() -> MiestoPocasia {
        MiestoPocasia::nove("Kraj Skúšobný", "Obec Skúšobná nad Riekou", 12.3456, 45.6789).unwrap()
    }

    /// **H452:** druh chyby do čiernej skrinky rozlíši stav HTTP, JSON, chýbajúce údaje a poškodenú HTTP (namiesto
    /// jedného „odpoveď“); bez obce ani prázdnej obce sa miesto nevytvorí – vlákno sa nepýta, Domov ukáže výzvu.
    #[test]
    fn h452_druh_chyby_a_miesto_bez_obce() {
        assert_eq!(DruhChyby::Stav(429).slovo(), "odpoveď HTTP 429");
        assert_eq!(DruhChyby::Json.slovo(), "odpoveď – nečitateľný JSON");
        assert_eq!(DruhChyby::BezUdajov.slovo(), "odpoveď bez teploty alebo stavu");
        assert_eq!(druh(&orchidea_siet::http::Chyba::Poskodena("x")), DruhChyby::Http);
        assert_eq!(druh(&orchidea_siet::http::Chyba::PrilisVelaPresmerovani), DruhChyby::Http);
        assert!(MiestoPocasia::nove("Kraj", "", 48.1, 17.1).is_none());
        assert!(MiestoPocasia::nove("Kraj", "  ", 48.1, 17.1).is_none());
        assert_eq!(VolbaPocasia::z_textu("kraj=Kraj\nobec=\nsirka=48.1\ndlzka=17.1\n"), None);
    }

    #[test]
    fn miesto_zaokruhlene_a_skryte_v_zazname() {
        let m = miesto();
        assert_eq!((m.sirka, m.dlzka), (12.3, 45.7));
        assert_eq!(format!("{m:?}"), "MiestoPocasia(skryté)");
        assert_eq!(format!("{:?}", VolbaPocasia::Miesto(m)), "Miesto(MiestoPocasia(skryté))");
        assert!(MiestoPocasia::nove(" ", "Obec", 1.0, 1.0).is_none());
        assert!(MiestoPocasia::nove("Kraj", "Obec\nobec=iná", 1.0, 1.0).is_none());
        assert!(MiestoPocasia::nove("Kraj", &"x".repeat(101), 1.0, 1.0).is_none());
        assert!(MiestoPocasia::nove("Kraj", "Obec", 90.1, 1.0).is_none());
        assert!(MiestoPocasia::nove("Kraj", "Obec", 1.0, -180.5).is_none());
        assert!(MiestoPocasia::nove("Kraj", "Obec", f64::NAN, 1.0).is_none());
    }

    #[test]
    fn text_volby_tam_a_spat() {
        let v = VolbaPocasia::Miesto(miesto());
        let t = v.text();
        assert!(t.starts_with("# ORCHIDEA OS"));
        assert!(t.contains("\nobec=Obec Skúšobná nad Riekou\nsirka=12.3\ndlzka=45.7\n"), "{t}");
        assert_eq!(VolbaPocasia::z_textu(&t), Some(v));
        assert_eq!(VolbaPocasia::z_textu(&VolbaPocasia::Bez.text()), Some(VolbaPocasia::Bez));
        // poradie kľúčov, medzery, neznámy kľúč a CRLF nevadia; súradnice sa zaokrúhlia znova
        let t = "dlzka=45.67\r\nnieco=1\r\n  obec=Obec Skúšobná nad Riekou\r\nkraj=Kraj Skúšobný\r\nsirka= 12.34\r\n";
        assert_eq!(VolbaPocasia::z_textu(t), Some(VolbaPocasia::Miesto(miesto())));
    }

    #[test]
    fn zly_text_volby_sa_odmietne() {
        for zly in [
            "",
            "# len hlavička\n",
            "kraj=K\nobec=O\nsirka=12.3\n",
            "kraj=K\nobec=O\nsirka=x\ndlzka=45.7\n",
            "kraj=K\nobec=\nsirka=12.3\ndlzka=45.7\n",
            "kraj=K\nobec=O\nsirka=91\ndlzka=45.7\n",
            "bez\nkraj=K\nobec=O\nsirka=12.3\ndlzka=45.7\n",
            "bez\nzle\n",
            "ano\n",
            "\u{fffd}\u{fffd}",
        ] {
            assert_eq!(VolbaPocasia::z_textu(zly), None, "{zly:?}");
        }
    }

    #[test]
    fn volba_na_karte_tam_a_spat_aj_poskodena() {
        let d = std::env::temp_dir().join(format!("orchidea-domov-pocasie-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let k = crate::s3::Priecinok(d.clone());
        assert_eq!(citaj(&k).unwrap(), None, "prvé spustenie – nič uložené");
        let v = VolbaPocasia::Miesto(miesto());
        uloz(&k, &v).unwrap();
        assert_eq!(citaj(&k).unwrap(), Some(v));
        uloz(&k, &VolbaPocasia::Bez).unwrap();
        assert_eq!(citaj(&k).unwrap(), Some(VolbaPocasia::Bez));
        // poškodený novší slot (výpadok počas zápisu) – platí predošlá voľba
        let novsi = if d.join("pocasie-2").exists() { "pocasie-2" } else { "pocasie-1" };
        std::fs::write(d.join(novsi), b"OS3\x01rozbite").unwrap();
        assert_eq!(citaj(&k).unwrap(), Some(VolbaPocasia::Miesto(miesto())));
        // platný slot s nečitateľným textom = nič uložené (okno sa ukáže znova)
        crate::s3::zapis_slot(&d, SLOT, b"nezmysel").unwrap();
        assert_eq!(citaj(&k).unwrap(), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn kody_wmo_na_stav() {
        use StavPocasia::*;
        let ocakavane = [
            (0, Jasno),
            (1, Jasno),
            (2, Polojasno),
            (3, Zamracene),
            (45, Hmla),
            (48, Hmla),
            (51, Dazd),
            (53, Dazd),
            (55, Dazd),
            (56, Dazd),
            (57, Dazd),
            (61, Dazd),
            (63, Dazd),
            (65, Dazd),
            (66, Dazd),
            (67, Dazd),
            (71, Sneh),
            (73, Sneh),
            (75, Sneh),
            (77, Sneh),
            (80, Dazd),
            (81, Dazd),
            (82, Dazd),
            (85, Sneh),
            (86, Sneh),
            (95, Burka),
            (96, Burka),
            (99, Burka),
        ];
        for (kod, stav) in ocakavane {
            assert_eq!(stav_z_kodu(kod), stav, "kód {kod} (Open-Meteo)");
        }
        // ostatné kódy tabuľky 4677 a mimo nej
        assert_eq!(stav_z_kodu(10), Hmla, "dymno (mist)");
        assert_eq!(stav_z_kodu(17), Burka, "búrka bez zrážok");
        assert_eq!(stav_z_kodu(22), Sneh, "sneženie v poslednej hodine");
        assert_eq!(stav_z_kodu(25), Dazd, "prehánky v poslednej hodine");
        assert_eq!(stav_z_kodu(38), Sneh, "snehová fujavica");
        assert_eq!(stav_z_kodu(68), Sneh, "dážď so snehom");
        assert_eq!(stav_z_kodu(83), Sneh);
        assert_eq!(stav_z_kodu(89), Burka, "krúpy");
        assert_eq!(stav_z_kodu(15), Zamracene);
        assert_eq!(stav_z_kodu(100), Zamracene);
        assert_eq!(stav_z_kodu(255), Zamracene);
    }

    /// Odpoveď v tvare Open-Meteo (vlastná vzorka podľa dokumentácie služby, hodnoty vymyslené): piatok 4. 12. 2026
    /// a 3 dni za ním.
    const ODPOVED: &str = r#"{"latitude":12.3,"longitude":45.7,"generationtime_ms":0.07,"utc_offset_seconds":3600,
        "timezone":"Europe/Bratislava","timezone_abbreviation":"GMT+1","elevation":100.0,
        "current_units":{"time":"iso8601","interval":"seconds","temperature_2m":"°C","weather_code":"wmo code"},
        "current":{"time":"2026-12-04T10:45","interval":900,"temperature_2m":-0.4,"relative_humidity_2m":91,
        "weather_code":45,"wind_speed_10m":3.2,"apparent_temperature":-3.6,"precipitation":0.0},
        "hourly":{"time":["2026-12-03T23:00","2026-12-04T00:00","2026-12-04T01:00","2026-12-05T13:00"],
        "temperature_2m":[0.1,-0.6,-1.4,4.4],"weather_code":[45,45,null,3]},
        "daily_units":{"time":"iso8601","weather_code":"wmo code","temperature_2m_max":"°C"},
        "daily":{"time":["2026-12-04","2026-12-05","2026-12-06","2026-12-07"],"weather_code":[45,3,61,71],
        "temperature_2m_max":[2.6,4.5,5.5,1.4],"temperature_2m_min":[-3.4,-1.5,2.5,-2.6],
        "precipitation_sum":[0.0,0.0,4.2,1.8],
        "sunrise":["2026-12-04T07:00","2026-12-05T07:01","2026-12-06T07:02","2026-12-07T07:03"],
        "sunset":["2026-12-04T16:00","2026-12-05T16:00","2026-12-06T16:00","2026-12-07T16:00"]}}"#;

    #[test]
    fn odpoved_open_meteo_na_pocasie_domova() {
        let o = om::rozober_odpoved(ODPOVED).unwrap();
        let p = pocasie_z_odpovede(&o, "Obec", "2026-12-04").unwrap();
        assert_eq!(p.obec, "Obec");
        assert_eq!((p.teplota_c, p.stav), (0, StavPocasia::Hmla), "−0,4 °C → 0 (nie −0)");
        let den = |d, stav, max, min, kod| DenPredpovede {
            den_v_tyzdni: d,
            stav,
            max_c: max,
            min_c: min,
            kod: Some(kod),
        };
        assert_eq!(
            p.predpoved,
            vec![
                den(6, StavPocasia::Zamracene, 5, -2, 3), // sobota, 4,5 → 5 a −1,5 → −2 (od nuly)
                den(7, StavPocasia::Dazd, 6, 3, 61),
                den(1, StavPocasia::Sneh, 1, -3, 71),
            ]
        );
        // H383: kód WMO teraz, deň či noc (vzorka bez `is_day`), východ a západ slnka dnes
        assert_eq!((p.kod, p.je_den), (Some(45), None));
        assert_eq!((p.vychod.as_deref(), p.zapad.as_deref()), (Some("07:00"), Some("16:00")));
        // H238: pocitová, vietor, zrážky a hodiny od dnešnej polnoci (bez kódu sa preskočí)
        assert_eq!((p.pocitova_c, p.vietor_kmh, p.zrazky_mm), (Some(-4), Some(3), Some(0.0)));
        let h: Vec<_> = p.hodiny.iter().map(|h| (h.datum, h.hodina, h.teplota_c)).collect();
        assert_eq!(h, vec![((2026, 12, 4), 0, -1), ((2026, 12, 5), 13, 4)]);
        // večer pred polnocou miestneho dňa: dnešok sa nepočíta ani keď je prvý v odpovedi
        let p = pocasie_z_odpovede(&o, "Obec", "2026-12-05").unwrap();
        assert_eq!(p.predpoved.len(), 2);
        // bez teploty alebo stavu teraz nič (Domov ostane bez počasia)
        let mut bez = o.clone();
        bez.teraz.kod = None;
        assert_eq!(pocasie_z_odpovede(&bez, "Obec", "2026-12-04"), None);
        // deň bez kódu sa preskočí
        let mut dira = o.clone();
        dira.dni[1].kod = None;
        let p = pocasie_z_odpovede(&dira, "Obec", "2026-12-04").unwrap();
        assert_eq!(p.predpoved.iter().map(|d| d.den_v_tyzdni).collect::<Vec<_>>(), vec![7, 1]);
    }

    #[test]
    fn den_v_tyzdni_a_teploty() {
        assert_eq!(den_v_tyzdni("2026-12-04"), Some(5), "piatok");
        assert_eq!(den_v_tyzdni("1970-01-01"), Some(4), "štvrtok");
        assert_eq!(den_v_tyzdni("2024-02-29"), Some(4));
        assert_eq!(den_v_tyzdni("2026-13-01"), None);
        assert_eq!(den_v_tyzdni("2026-12"), None);
        assert_eq!(den_v_tyzdni("2026-12-04-1"), None);
        assert_eq!((stupne(-0.4), stupne(0.5), stupne(-12.6), stupne(400.0)), (0, 1, -13, 99));
        assert_eq!((dni(1), dni(3), dni(0)), ("1 deň".to_string(), "3 dni".to_string(), "0 dní".to_string()));
        assert_eq!(popis_volby(Some(None)), "miesto nezadané – okno výberu");
        assert_eq!(popis_volby(Some(Some(&VolbaPocasia::Miesto(miesto())))), "miesto uložené");
    }

    // -------------------------------------------------------------------------------------------------- H337

    /// Miestny zoznam na skúšky (tvar `data/obce-sk-cz.tsv`, obce vymyslené okrem trojice „Trnava“).
    const OBCE_SKUSKA: &str = "# krajina\tkraj\tobec\tsirka\tdlzka\n\
        CZ\tKraj Vysočina\tTrnava\t49.3\t15.9\n\
        CZ\tZlínský kraj\tTrnava\t49.3\t17.8\n\
        SK\tTrnavský kraj\tTrnava\t48.4\t17.6\n\
        SK\tKraj Skúšobný\tobec malá\t48.0\t18.0\n";

    fn domacnost(obec: &str, sirka: f64, dlzka: f64) -> (sklenik_korene::poloha::MiestoDomacnosti, String) {
        let m = sklenik_korene::poloha::MiestoDomacnosti {
            poloha: sklenik_korene::poloha::Poloha::nova(obec, sirka, dlzka),
        };
        let o = m.odtlacok();
        (m, o)
    }

    fn docasna_karta(meno: &str) -> crate::s3::Priecinok {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("orchidea-h337-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        crate::s3::Priecinok(d)
    }

    /// Kraj z miestneho zoznamu podľa mena a najbližších súradníc; neznáma obec → „Domácnosť“; súradnice
    /// domácnosti ostávajú (nie zo zoznamu).
    #[test]
    fn h337_kraj_z_miestneho_zoznamu() {
        assert_eq!(kraj_obce(OBCE_SKUSKA, "Trnava", 48.4, 17.6).as_deref(), Some("Trnavský kraj"));
        assert_eq!(kraj_obce(OBCE_SKUSKA, "Trnava", 49.2, 17.7).as_deref(), Some("Zlínský kraj"));
        assert_eq!(kraj_obce(OBCE_SKUSKA, "Trnava", 49.4, 16.0).as_deref(), Some("Kraj Vysočina"));
        assert_eq!(kraj_obce(OBCE_SKUSKA, "Obec Malá", 40.0, 10.0).as_deref(), Some("Kraj Skúšobný"));
        assert_eq!(kraj_obce(OBCE_SKUSKA, "Vymyslená", 48.4, 17.6), None);
        let p = sklenik_korene::poloha::Poloha::nova("Vymyslená", 48.44, 17.56).unwrap();
        let m = miesto_domacnosti(&p, OBCE_SKUSKA).unwrap();
        assert_eq!(
            (m.kraj.as_str(), m.obec.as_str(), m.sirka, m.dlzka),
            (KRAJ_DOMACNOSTI, "Vymyslená", 48.4, 17.6)
        );
        // skutočný zoznam Domova: slovenská Trnava podľa súradníc
        let p = sklenik_korene::poloha::Poloha::nova("Trnava", 48.37, 17.58).unwrap();
        assert_eq!(miesto_domacnosti(&p, crate::tv_obrazovka::OBCE).unwrap().kraj, "Trnavský kraj");
    }

    /// Pravidlo: nič → použije; Bez bez značky → použije; Bez so značkou → nie; voľba používateľa → nie; predošlé
    /// miesto domácnosti a iné na PC → nahradí; to isté miesto domácnosti → nie.
    #[test]
    fn h337_rozhodnutie() {
        let (_, o1) = domacnost("Trnava", 48.4, 17.6);
        let (_, o2) = domacnost("Nitra", 48.3, 18.1);
        let m1 = VolbaPocasia::Miesto(
            miesto_domacnosti(&domacnost("Trnava", 48.4, 17.6).0.poloha.unwrap(), "").unwrap(),
        );
        let znacka1 = ZnackaDomacnosti { domacnost: o1.clone(), volba: odtlacok_volby(&m1) };
        let pouzivatel = VolbaPocasia::Miesto(miesto());
        assert!(pouzit_domacnost(None, None, &o1), "nič → použije");
        assert!(pouzit_domacnost(None, Some(&znacka1), &o1), "nič (napr. poškodený slot) → použije");
        assert!(pouzit_domacnost(Some(&VolbaPocasia::Bez), None, &o1), "Bez bez značky → raz použije");
        assert!(!pouzit_domacnost(Some(&VolbaPocasia::Bez), Some(&znacka1), &o1), "Bez so značkou → nie");
        assert!(
            !pouzit_domacnost(Some(&VolbaPocasia::Bez), Some(&znacka1), &o2),
            "Bez po použití – aj nové nie"
        );
        assert!(!pouzit_domacnost(Some(&pouzivatel), None, &o1), "voľba používateľa → nie");
        assert!(
            !pouzit_domacnost(Some(&pouzivatel), Some(&znacka1), &o2),
            "voľba používateľa po použití → nie"
        );
        assert!(!pouzit_domacnost(Some(&m1), Some(&znacka1), &o1), "to isté miesto domácnosti → nie");
        assert!(pouzit_domacnost(Some(&m1), Some(&znacka1), &o2), "zmena miesta domácnosti → nahradí");
        // značka tam a späť, neplatná = bez značky; v texte len odtlačky
        assert_eq!(ZnackaDomacnosti::z_textu(&znacka1.text()), Some(znacka1.clone()));
        assert!(!znacka1.text().contains("Trnava"));
        assert_eq!(ZnackaDomacnosti::z_textu("domacnost=abc\nvolba=def\n"), None);
        assert_eq!(ZnackaDomacnosti::z_textu(&format!("domacnost={o1}\n")), None);
    }

    /// Štart Domova a beh na karte (priečinok): nič → miesto domácnosti so značkou, riadok bez obce; druhý štart
    /// nič nemení; používateľ zvolí Bez → ostáva aj pri novom mieste domácnosti; Bez bez značky → raz; predošlé
    /// miesto domácnosti a iné na PC → nahradí; voľba používateľa → nie; „nič“ zo zberača → nič.
    #[test]
    fn h337_pri_starte_a_pocas_behu_na_karte() {
        let k = docasna_karta("start");
        let d1 = domacnost("Trnava", 48.37, 17.58);
        let d2 = domacnost("Nitra", 48.31, 18.09);
        let nic = domacnost("", 0.0, 0.0);
        assert_eq!(nic.0.poloha, None);
        // bez miesta v `/run` a bez voľby: ako doteraz (okno výberu)
        assert_eq!(citaj_pri_starte(&k, None, ZdrojDomacnosti::Zberac, OBCE_SKUSKA).unwrap(), (None, None));
        assert_eq!(
            citaj_pri_starte(&k, Some(&nic), ZdrojDomacnosti::Zberac, OBCE_SKUSKA).unwrap(),
            (None, None)
        );
        // nič uložené → miesto domácnosti, značka; riadok bez obce a súradníc
        let (v, r) = citaj_pri_starte(&k, Some(&d1), ZdrojDomacnosti::Zberac, OBCE_SKUSKA).unwrap();
        let Some(VolbaPocasia::Miesto(m)) = &v else { panic!("bez miesta") };
        assert_eq!(
            (m.kraj.as_str(), m.obec.as_str(), m.sirka, m.dlzka),
            ("Trnavský kraj", "Trnava", 48.4, 17.6)
        );
        let r = r.unwrap();
        assert_eq!(r, format!("počasie: miesto domácnosti zo zberača použité · odtlačok {}", &d1.1[..8]));
        assert!(!r.contains("Trnava") && !r.contains("48.4") && !r.contains("17.6"), "{r}");
        assert_eq!(citaj(&k).unwrap(), v, "na karte");
        // druhý štart (Domov po hybride): nič nové
        assert_eq!(
            citaj_pri_starte(&k, Some(&d1), ZdrojDomacnosti::Zberac, OBCE_SKUSKA).unwrap(),
            (v.clone(), None)
        );
        // počas behu: to isté → nie; iné miesto domácnosti pri predošlom → nahradí (zapíše vlákno počasia)
        assert_eq!(domacnost_pocas_behu(&k, &d1.0, &d1.1, OBCE_SKUSKA).0, None);
        let (nove, r) = domacnost_pocas_behu(&k, &d2.0, &d2.1, OBCE_SKUSKA);
        assert_eq!((nove.as_ref().map(|m| m.obec.as_str()), r), (Some("Nitra"), None));
        uloz_domacnost(&k, &nove.unwrap(), &d2.1).unwrap();
        assert_eq!(citaj_pri_starte(&k, Some(&d2), ZdrojDomacnosti::Zberac, OBCE_SKUSKA).unwrap().1, None);
        // „nič“ zo zberača (súbor na PC zmazaný) – miesto ostáva
        let (nove, r) = domacnost_pocas_behu(&k, &nic.0, &nic.1, OBCE_SKUSKA);
        assert_eq!(nove, None);
        assert!(r.unwrap().starts_with("počasie: bez miesta domácnosti (zberač) · odtlačok "));
        // používateľ zvolí Bez → platí aj pri novom mieste domácnosti
        uloz(&k, &VolbaPocasia::Bez).unwrap();
        assert_eq!(
            citaj_pri_starte(&k, Some(&d1), ZdrojDomacnosti::Zberac, OBCE_SKUSKA).unwrap(),
            (Some(VolbaPocasia::Bez), None)
        );
        let (nove, r) = domacnost_pocas_behu(&k, &d1.0, &d1.1, OBCE_SKUSKA);
        assert_eq!(nove, None);
        assert!(r.unwrap().contains("platí voľba na karte"));
        // používateľ zvolí iné miesto → platí
        uloz(&k, &VolbaPocasia::Miesto(miesto())).unwrap();
        assert_eq!(
            citaj_pri_starte(&k, Some(&d1), ZdrojDomacnosti::Zberac, OBCE_SKUSKA).unwrap().0,
            Some(VolbaPocasia::Miesto(miesto()))
        );
        // krabička, kde vlastník zvolil „Bez“ pred H337 (bez značky) → miesto domácnosti raz
        let k2 = docasna_karta("bez");
        uloz(&k2, &VolbaPocasia::Bez).unwrap();
        let (v, r) = citaj_pri_starte(&k2, Some(&d1), ZdrojDomacnosti::Zberac, OBCE_SKUSKA).unwrap();
        assert!(matches!(v, Some(VolbaPocasia::Miesto(_))) && r.is_some());
        uloz(&k2, &VolbaPocasia::Bez).unwrap();
        assert_eq!(
            citaj_pri_starte(&k2, Some(&d2), ZdrojDomacnosti::Zberac, OBCE_SKUSKA).unwrap(),
            (Some(VolbaPocasia::Bez), None)
        );
        let _ = std::fs::remove_dir_all(&k.0);
        let _ = std::fs::remove_dir_all(&k2.0);
    }

    // -------------------------------------------------------------------------------------------------- H339

    /// `POLOHA.TXT` zo Zapisovača na „kľúči“ (priečinok 1. oddielu): prečíta sa ako miesto domácnosti s tým istým
    /// odtlačkom ako zo zberača; chýba, je chybný alebo nie je obyčajný súbor → nič; aj „POLOHA.TXT.txt“.
    #[test]
    fn h339_poloha_z_kluca() {
        let k = docasna_karta("kluc");
        assert_eq!(poloha_z_kluca(&k), None, "bez súboru nič");
        std::fs::create_dir_all(&k.0).unwrap();
        let p = k.0.join(SUBOR_POLOHY_KLUCA);
        std::fs::write(&p, "# zlý\r\nobec= sirka=x dlzka=1\r\n").unwrap();
        assert_eq!(poloha_z_kluca(&k), None, "bez platného riadka nič");
        // presne to, čo zapíše Zapisovač (`kluc_pouzivatela::text_polohy`)
        std::fs::write(
            &p,
            "# ORCHIDEA – obec pre počasie na Domove (zapísal ORCHIDEA Zapisovač)\r\n\
             # Krabička ju pri štarte použije, kým v Domove nevyberiete iné miesto.\r\n\
             obec=Trnava sirka=48.4 dlzka=17.6\r\n",
        )
        .unwrap();
        let d1 = domacnost("Trnava", 48.4, 17.6);
        let pred = std::fs::read(&p).unwrap();
        assert_eq!(poloha_z_kluca(&k), Some(d1.clone()), "ten istý odtlačok ako zo zberača");
        assert_eq!(std::fs::read(&p).unwrap(), pred, "súbor sa nemení");
        std::fs::remove_file(&p).unwrap();
        std::fs::write(k.0.join(SUBOR_POLOHY_KLUCA_WINDOWS), "obec=Trnava sirka=48.4 dlzka=17.6\n").unwrap();
        assert_eq!(poloha_z_kluca(&k), Some(d1), "Windows so skrytou príponou");
        std::fs::remove_file(k.0.join(SUBOR_POLOHY_KLUCA_WINDOWS)).unwrap();
        std::fs::create_dir_all(&p).unwrap();
        assert_eq!(poloha_z_kluca(&k), None, "priečinok s tým menom sa nečíta");
        // Debug bez obsahu
        let d = domacnost("Trnava", 48.4, 17.6);
        assert!(!format!("{:?}", d.0).contains("Trnava"));
        let _ = std::fs::remove_dir_all(&k.0);
    }

    /// Pravidlo zdroja: zberač s miestom má prednosť (kľúč sa ani nečíta); bez miesta zo zberača (nič v `/run` alebo
    /// „nič“) platí kľúč; bez kľúča to, čo dal zberač.
    #[test]
    fn h339_zberac_ma_prednost_pred_klucom() {
        let zberac = domacnost("Nitra", 48.3, 18.1);
        let kluc = domacnost("Trnava", 48.4, 17.6);
        let nic = domacnost("", 0.0, 0.0);
        let (d, z) = domacnost_pri_starte(Some(zberac.clone()), || panic!("kľúč sa nečíta"));
        assert_eq!((d, z), (Some(zberac), ZdrojDomacnosti::Zberac));
        assert_eq!(
            domacnost_pri_starte(None, || Some(kluc.clone())),
            (Some(kluc.clone()), ZdrojDomacnosti::Kluc)
        );
        assert_eq!(
            domacnost_pri_starte(Some(nic.clone()), || Some(kluc.clone())),
            (Some(kluc), ZdrojDomacnosti::Kluc)
        );
        assert_eq!(domacnost_pri_starte(Some(nic.clone()), || None), (Some(nic), ZdrojDomacnosti::Zberac));
        assert_eq!(domacnost_pri_starte(None, || None), (None, ZdrojDomacnosti::Zberac));
    }

    /// Štart Domova s miestom z kľúča: nezadané → miesto a značka (okno výberu sa neotvorí), riadok „z kľúča“ bez
    /// obce; voľba používateľa platí; neskoršie iné miesto zo zberača nahradí miesto z kľúča.
    #[test]
    fn h339_pri_starte_z_kluca() {
        let k = docasna_karta("start-kluc");
        let kluc = domacnost("Trnava", 48.4, 17.6);
        let (v, r) = citaj_pri_starte(&k, Some(&kluc), ZdrojDomacnosti::Kluc, OBCE_SKUSKA).unwrap();
        assert!(matches!(&v, Some(VolbaPocasia::Miesto(m)) if m.kraj == "Trnavský kraj"), "{v:?}");
        assert_eq!(
            r.as_deref(),
            Some(format!("počasie: miesto domácnosti z kľúča použité · odtlačok {}", &kluc.1[..8]).as_str())
        );
        assert!(!r.unwrap().contains("Trnava"));
        assert_eq!(popis_volby(Some(v.as_ref())), "miesto uložené", "okno výberu sa neotvorí");
        // ďalší štart s tým istým kľúčom – nič nové
        let (v2, r) = citaj_pri_starte(&k, Some(&kluc), ZdrojDomacnosti::Kluc, OBCE_SKUSKA).unwrap();
        assert_eq!((v2, r), (v, None));
        // zberač neskôr s iným miestom (počas behu) – nahradí miesto z kľúča
        let zberac = domacnost("Nitra", 48.3, 18.1);
        assert!(domacnost_pocas_behu(&k, &zberac.0, &zberac.1, OBCE_SKUSKA).0.is_some());
        // voľba používateľa platí aj pri kľúči
        uloz(&k, &VolbaPocasia::Miesto(miesto())).unwrap();
        let (v, r) = citaj_pri_starte(&k, Some(&kluc), ZdrojDomacnosti::Kluc, OBCE_SKUSKA).unwrap();
        assert_eq!((v, r), (Some(VolbaPocasia::Miesto(miesto())), None));
        let _ = std::fs::remove_dir_all(&k.0);
    }
}
