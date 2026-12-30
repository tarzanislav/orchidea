//! **H424 – LÝRA – Moje médiá** (posudok Fable 25. 12., časť 8): vlastné fotky, videá a hudba z USB kľúčov a
//! diskov, z pamäťovej karty a z krabičky samotnej (rodinný album a priečinky nahraté z telefónu či počítača).
//! Dlaždica LÝRA na Domove (`Akcia::Spusti` s `Aplikacia::Lyra`) otvorí túto reláciu; obrazovky sú modely C
//! (`orchidea_tv::lyra`), tu je všetko, čo siaha na krabičku.
//!
//! - **Miesta** ([`zdroje`]): zariadenia zo `sysfs` (nosič systému a vnútorná pamäť eMMC nikdy), pozerá sa po nich
//!   raz za [`KONTROLA_ZARIADENI`] – len kým je LÝRA otvorená a obraz svieti. Zariadenie sa pripojí **len na
//!   čítanie**, až keď ho človek otvorí, a prejde sa raz ([`praca`]).
//! - **Video** hrá existujúci prehrávač filmu ([`super::prehraj_s3`], `klic --prehraj --s3`) s adresou miestneho
//!   súboru (`lyra_prud::subor`) – ten istý panel, pretáčanie, voľba zvuku a titulkov ako pri filme zo siete;
//!   titulky aj zo súboru vedľa videa ([`titulky`]). **Pamäť polohy je len LÝRY** ([`stav`]) – so serverom médií
//!   ani s IPTV sa nemieša.
//! - **Fotky**: mriežka s náhľadmi ([`obrazky`] – rýchly z údajov fotoaparátu hneď, ostrý pri nečinnosti a v chlade),
//!   fotka na celej obrazovke a prezentácia ([`Lyra::fotky`]).
//! - **Hudba**: skladby priečinka za sebou; prehrávač hrá bez obrazovky a relácia ukazuje pokojnú stmavenú
//!   obrazovku, ktorá po chvíli zhasne úplne ([`Lyra::hudba`]).
//! - **Rádiá** ([`radia`], H430 – vlákno D): záložka Rádiá so zabudovaným zoznamom staníc a prehrávaním živého
//!   prúdu (`klic --prehraj --prud`) na stmavenej obrazovke hudby.
//! - **Nikdy ticho:** čo sa nedá prehrať alebo prečítať, povie okno s hlásením ([`Hlasenie`]).
//!
//! **Chladný systém:** mimo otvorenej LÝRY nebeží nič (žiadne vlákno, časovač ani pripojené zariadenie). Do
//! vnútornej pamäte krabičky sa nezapisuje; na cudzie zariadenia tiež nie. Na kartu ORCHIDEA ide len malý súbor
//! stavu (posledné miesto, polohy videí – odtlačky, žiadne mená).
//!
//! **Súkromie:** do denníka len počty a časy – nikdy mená súborov, priečinkov ani zariadení.

mod hry;
mod obrazky;
mod praca;
mod radia;
mod stav;
mod titulky;
mod zdroje;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::lyra::{
    DruhMiesta, Hlasenie, KrokCesty, Miesto, MojeMedia, Obsah, Odozva, PopisFotky, PopisSkladby,
    PrehliadacFotiek, PrehravaHudbu, Prekreslenie, Prikaz, PrikazFotky, PrikazHudby, StavHudby, Udalost,
    UdalostFotky, Zalozka, Ziadost,
};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;

use self::praca::{ChybaKopie, Odkial, Praca, Uloha, Vysledok};
use self::stav::StavLyry;
use self::zdroje::{BIT_PRIECINKA, Druh, Index, Subor, Zariadenie};
use super::{
    KoniecRelacie, KoniecSetrica, KrokObrazu, KrokPoistky, Obrazovka, PoistkaPrehravaca, StavObrazu,
    Tlacidlo, Vstup, chyba_prehravaca, citaj_vystup_prehravaca, domov_po_filme, je_domov, kluce_vstupu,
    ovladac, pozbieraj_prehravac, prehraj_s3, prijmi, prijmi_do, prostredie_prehravaca,
    riadok_prehravaca_do_zaznamu, setric_nad_relaciou, zaznam_opusteneho, zhasni_relaciu,
};

/// Meno relácie v denníku.
const MENO: &str = "LÝRA";
/// Ako často sa pozrie, či pribudlo alebo zmizlo zariadenie (len pri otvorenej LÝRE a svietiacom obraze; čítajú
/// sa len malé súbory `sysfs`, zo zariadení nič).
const KONTROLA_ZARIADENI: Duration = Duration::from_secs(3);
/// Práve zasunuté zariadenie sa pridá, keď po tomto čase vyzerá v `sysfs` rovnako (tabuľka oddielov je prečítaná).
const POTVRDENIE_ZARIADENIA: Duration = Duration::from_secs(1);
/// Ako často si slučka chodí po výsledky, kým vlákno práce pracuje (inak spí do klávesu).
const KROK_VYSLEDKOV: Duration = Duration::from_millis(40);
/// Najdlhšie čakanie prvého kreslenia na prehľad zariadenia (potom „Prehľadávam zariadenie…“).
const CAKANIE_PRVEHO_OBRAZU: Duration = Duration::from_millis(700);
/// Fotka prezentácie je na obrazovke toľko.
const FOTKA_PREZENTACIE: Duration = Duration::from_secs(6);
/// Ostré náhľady si slučka vypýta po takom pokoji od posledného klávesu.
const POKOJ_ZAOSTRENIA: Duration = Duration::from_millis(500);
/// Ako často si slučka chodí po výsledky, keď vo fronte čakajú len ostré náhľady (na pokoj alebo na chlad).
const KROK_CAKAJUCICH: Duration = Duration::from_millis(500);
/// Obrazovka hudby po takom čase bez klávesu zhasne úplne (hudba hrá ďalej).
const ZHASNUTIE_HUDBY: Duration = Duration::from_secs(20);
/// Pozastavená hudba po takom čase prestane hlásiť prehrávanie (televízor smie zaspať ako pri nečinnosti).
const PAUZA_BEZ_HLASENIA: Duration = Duration::from_secs(600);
/// Koľko skladieb za sebou sa smie preskočiť pre chybu, kým hudba skončí s hlásením.
const NAJVIAC_CHYB_ZA_SEBOU: u32 = 3;
/// Najväčšia skladba z krabičky (kopíruje sa do pamäte); k tomu najviac osmina voľnej pamäte.
const NAJVIAC_SKLADBA: u64 = 64 << 20;
/// Totožnosť miesta „V krabičke“ pre posledné miesto.
const TOTOZNOST_KRABICKY: &str = "krabicka";

/// Prípony, ktoré prehrávač neotvorí – hlásenie hneď, bez spúšťania prehrávača (meno formátu pre človeka).
const NEHRATELNE_VIDEO: [&str; 10] = ["avi", "mpg", "mpeg", "wmv", "flv", "vob", "divx", "asf", "rm", "rmvb"];
const NEHRATELNY_ZVUK: [&str; 4] = ["wav", "wma", "ape", "aiff"];

/// Stav prehľadu miesta.
enum StavMiesta {
    /// ešte ho nikto neotvoril
    Nove,
    Prehladava,
    /// `bod` = kde je zariadenie pripojené (`None` = médiá v krabičke – čítajú sa cez kartu)
    Hotove {
        index: Arc<Index>,
        bod: Option<PathBuf>,
    },
    Necitatelne,
}

/// Miesto s médiami v relácii.
struct MiestoLyry {
    id: u32,
    /// zariadenie zo `sysfs`; `None` = médiá v krabičke
    zariadenie: Option<Zariadenie>,
    stav: StavMiesta,
    /// je v rade miest na obrazovke (médiá v krabičke až vtedy, keď nejaké sú)
    na_obrazovke: bool,
}

impl MiestoLyry {
    /// Odtlačok totožnosti pre „posledné miesto“.
    fn totoznost(&self) -> u64 {
        stav::odtlacok(self.zariadenie.as_ref().map_or(TOTOZNOST_KRABICKY, |z| &z.totoznost).as_bytes())
    }

    fn pre_obrazovku(&self) -> Miesto {
        match &self.zariadenie {
            Some(z) => Miesto { id: self.id, druh: z.druh, podrobnost: z.podrobnost.clone() },
            None => Miesto { id: self.id, druh: DruhMiesta::Krabicka, podrobnost: String::new() },
        }
    }

    fn index(&self) -> Option<&Arc<Index>> {
        match &self.stav {
            StavMiesta::Hotove { index, .. } => Some(index),
            _ => None,
        }
    }

    /// Odkiaľ sa číta súbor prehľadu.
    fn odkial(&self, s: &Subor) -> Option<Odkial> {
        match &self.stav {
            StavMiesta::Hotove { bod: Some(b), .. } => Some(Odkial::Cesta(b.join(&s.cesta))),
            StavMiesta::Hotove { bod: None, .. } => Some(Odkial::Krabicka(s.cesta.clone())),
            _ => None,
        }
    }
}

/// Čo relácia urobí po klávese.
enum Akcia {
    Zavriet,
    /// OK alebo tlačidlo Prehrať (`prehrat`) na položke
    Otvor {
        ziadost: Ziadost,
        id: u32,
        prehrat: bool,
    },
}

/// Čo zistila sonda súboru pred prehrávaním.
struct Sonda {
    dlzka_ms: Option<u64>,
}

/// Prípona súboru malými písmenami.
fn pripona(cesta: &Path) -> String {
    cesta.extension().and_then(|p| p.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// **Sonda videa** pred prehrávaním: otvorí kontajner (číta len hlavičky), zistí dĺžku a či krabička video vie
/// (H.264 alebo HEVC). Čo nevie, vráti ako hlásenie pre človeka – prehrávač sa nespúšťa a obraz nezhasne nadarmo.
fn sonda_videa(cesta: &Path) -> Result<Sonda, Hlasenie> {
    use orchidea_media::kontajner::{self, Kontajner};
    use orchidea_media::{DruhStopy, Kodek};
    let p = pripona(cesta);
    if NEHRATELNE_VIDEO.contains(&p.as_str()) {
        return Err(Hlasenie::NepodporovaneVideo(Some(p.to_ascii_uppercase())));
    }
    let zdroj = orchidea_media::zdroj::SuborovyZdroj::otvor(cesta).map_err(|_| Hlasenie::Necitatelny)?;
    let k: Box<dyn Kontajner> = kontajner::otvor(zdroj, orchidea_media::Limity::default())
        .map_err(|_| Hlasenie::NepodporovaneVideo((!p.is_empty()).then(|| p.to_ascii_uppercase())))?;
    let videa: Vec<&Kodek> =
        k.stopy().iter().filter(|s| s.druh == DruhStopy::Video).map(|s| &s.kodek).collect();
    if let Some(prve) = videa.first()
        && !videa.iter().any(|k| matches!(k, Kodek::H264 | Kodek::Hevc))
    {
        let meno: String = prve.meno().chars().filter(|c| !c.is_control()).take(24).collect();
        return Err(Hlasenie::NepodporovaneVideo(Some(meno).filter(|m| !m.trim().is_empty())));
    }
    Ok(Sonda { dlzka_ms: k.trvanie_ns().filter(|ns| *ns > 0).map(|ns| ns as u64 / 1_000_000) })
}

/// Úloha prehrávača pre miestny súbor (bez servera – zvuk a titulky vyberá prehrávač sám z kontajnera).
fn uloha_suboru(
    adresa: String,
    nazov: &str,
    dlzka_ms: Option<u64>,
    pokracovat_ms: Option<u64>,
    titulky: Vec<lyra_prud::StopaUlohy>,
) -> lyra_prud::UlohaS3 {
    lyra_prud::UlohaS3 {
        adresa,
        hls: false,
        dlzka_ms,
        pokracovat_ms,
        posun_prudu_ms: None,
        useky: Vec::new(),
        dalsi_diel: false,
        popis: lyra_prud::PopisUlohy { nazov: Some(nazov.to_string()), titulky, ..Default::default() },
        velkost_titulkov: 1,
        inteligentne_titulky: true,
        dalsi_automaticky: false,
        pozeras_este: false,
        predosly_diel: false,
        adresa_suboru: None,
        bez_servera: true,
        vyber: crate::nastavenia_krabicky::vyber_bez_servera_domova(),
    }
}

fn teraz_s() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Prehrávač skladby: proces `klic --prehraj --s3` bez obrazovky (obrazovku drží relácia).
struct Prehravac {
    dieta: std::process::Child,
    vstup: std::process::ChildStdin,
    opusteny: Arc<AtomicBool>,
    poistka: PoistkaPrehravaca,
}

/// H433: prostredie prehrávača pre úpravu zvuku LÝRY – pri zapnutom ladení 432 Hz premenná pre
/// `lyra_ladenie::uprava::z_prostredia` (prehrávač ju zapne cez `Prehravanie::nastav_upravu_zvuku`); inak nič.
pub(super) fn prostredie_upravy(ladenie_432: bool) -> Vec<(&'static str, &'static str)> {
    if ladenie_432 { vec![(lyra_ladenie::uprava::PREMENNA_UPRAVY, "432")] } else { Vec::new() }
}

impl Prehravac {
    fn spusti(
        uloha: &lyra_prud::UlohaS3,
        odosli: &mpsc::Sender<Vstup>,
        ladenie_432: bool,
    ) -> Option<Prehravac> {
        use std::process::{Command, Stdio};
        let mut dieta = Command::new("/proc/self/exe")
            .args(["--prehraj", "--s3"])
            .envs(prostredie_prehravaca())
            .envs(prostredie_upravy(ladenie_432))
            // obrazovku drží relácia: prehrávač zvuku kartu obrazu neotvára (ako rádio IPTV)
            .env(crate::prehravac_prud::PREMENNA_OBRAZOVKY, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let zabi = |mut d: std::process::Child| {
            let _ = d.kill();
            let _ = d.wait();
        };
        let (Some(mut vstup), Some(vystup)) = (dieta.stdin.take(), dieta.stdout.take()) else {
            zabi(dieta);
            return None;
        };
        if uloha.zapis(&mut vstup).is_err() {
            zabi(dieta);
            return None;
        }
        let Ok(opusteny) = citaj_vystup_prehravaca(vystup, odosli.clone(), "lyra-hudba") else {
            zabi(dieta);
            return None;
        };
        Some(Prehravac { dieta, vstup, opusteny, poistka: PoistkaPrehravaca::default() })
    }

    fn posli(&mut self, p: ovladac::Prikaz) {
        let _ = writeln!(self.vstup, "{}", ovladac::riadok(p));
    }

    fn riadok(&mut self, r: &str) {
        let _ = writeln!(self.vstup, "{r}");
    }

    /// Stop; keď prehrávač neskončí, poistka ho po chvíli ukončí.
    fn zastav(&mut self) {
        self.posli(ovladac::Prikaz::Stop);
        self.poistka.zastav(Instant::now());
    }

    /// Termín poistky prešiel: `true` = prehrávač je opustený (neskončil ani po SIGKILL) – relácia naň nečaká.
    fn krok_poistky(&mut self) -> bool {
        match self.poistka.krok(Instant::now()) {
            KrokPoistky::Zabi => {
                println!("TV {MENO}: prehrávač hudby neskončil po Stop – ukončený (poistka)");
                let _ = self.dieta.kill();
                false
            }
            KrokPoistky::Opusti => {
                self.opusteny.store(true, Ordering::Relaxed);
                zaznam_opusteneho(MENO, self.dieta.id());
                true
            }
            KrokPoistky::Nic => false,
        }
    }

    fn pozbieraj(self, opusteny: bool) {
        drop(self.vstup);
        pozbieraj_prehravac(self.dieta, opusteny);
    }
}

/// Čo sa stane, keď prehrávač skladby skončí.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PoSkladbe {
    /// o toľko skladieb ďalej (záporné = späť)
    Posun(isize),
    Zavriet,
    Domov,
    KoniecVstupu,
}

/// Relácia LÝRY.
struct Lyra {
    st: StupnicaTv,
    s: MojeMedia,
    praca: Praca,
    miesta: Vec<MiestoLyry>,
    dalsie_id: u32,
    /// disk, z ktorého krabička beží (neponúka sa)
    nosic: Option<String>,
    karta: Option<stav::KartaLyry>,
    stav: StavLyry,
    /// stav tak, ako je na karte (zapisuje sa len zmena)
    na_karte: StavLyry,
    /// žiadosť obrazovky, ktorá čaká na prehľad miesta
    cakajuca: Option<Ziadost>,
    /// zariadenia videné pri poslednej kontrole, ktoré ešte nie sú miestami (čakajú na potvrdenie)
    kandidati: Vec<Zariadenie>,
    /// posledné miesto z karty: jeho priečinky a položky sa obnovia raz, keď je prehľad hotový
    obnov_miesto: Option<u64>,
    obnov_polozky: BTreeMap<Zalozka, u64>,
    /// miesto, ktorému patria zoznamy náhľadov nižšie
    miesto_nahladov: Option<u32>,
    /// fotky, ktoré sa nedajú dekódovať (náhľad sa už nepýta)
    bez_nahladu: BTreeSet<u32>,
    /// fotky bez náhľadu z fotoaparátu (pýta sa rovno ostrý – začiatok súboru sa nečíta znova)
    bez_rychleho: BTreeSet<u32>,
    ostre_ziadane: BTreeSet<u32>,
    /// na obrazovke je iný výrez zoznamu – čakajúce náhľady zrušiť a vypýtať viditeľné
    novy_pohlad: bool,
    posledny_klaves: Instant,
    pokoj_menu: Option<Instant>,
    dalsia_kontrola: Instant,
    kreslic: Kreslic,
    kresli: Prekreslenie,
    mierka: f32,
    /// H430: zoznam staníc a pamäť rádií (posledná stanica, obľúbené)
    radia: radia::Radia,
}

impl Lyra {
    fn otvor(st: StupnicaTv, v: &Vzhlad, mierka: f32) -> std::io::Result<Lyra> {
        // disk, z ktorého krabička beží: neponúka sa ako zariadenie a je na ňom karta ORCHIDEA (stav, médiá v krabičke)
        let nosic = crate::s3::disk_karty();
        let karta = nosic.as_deref().and_then(stav::karta_disku);
        let ulozeny = karta.as_ref().and_then(|k| stav::nacitaj(k).ok()).unwrap_or_default();
        let praca = Praca::spusti(v.jazyk, karta.as_ref().map(|k| k.0.clone()))?;
        let s =
            MojeMedia::nove(st, &radia::ZALOZKY, ulozeny.zalozka, ulozeny.zoradenie, ulozeny.menu_rozbalene);
        let mut l = Lyra {
            st,
            s,
            praca,
            miesta: Vec::new(),
            dalsie_id: 1,
            nosic,
            obnov_miesto: ulozeny.miesto,
            na_karte: ulozeny.clone(),
            stav: ulozeny,
            cakajuca: None,
            kandidati: Vec::new(),
            obnov_polozky: BTreeMap::new(),
            miesto_nahladov: None,
            bez_nahladu: BTreeSet::new(),
            bez_rychleho: BTreeSet::new(),
            ostre_ziadane: BTreeSet::new(),
            novy_pohlad: false,
            posledny_klaves: Instant::now(),
            pokoj_menu: None,
            dalsia_kontrola: Instant::now() + KONTROLA_ZARIADENI,
            kreslic: Kreslic::novy(st.sirka_plochy, 1080.0, mierka, v.tema.okolie),
            kresli: Prekreslenie::Vsetko,
            mierka,
            radia: radia::Radia::otvor(karta.as_ref(), v.jazyk),
            karta,
        };
        // médiá v krabičke: prehľad hneď (miesto sa ukáže, len ak v ňom niečo je)
        if l.karta.as_ref().is_some_and(|k| k.0.ma_datovy()) {
            let id = l.nove_id();
            l.miesta.push(MiestoLyry {
                id,
                zariadenie: None,
                stav: StavMiesta::Prehladava,
                na_obrazovke: false,
            });
            l.praca.pridaj(Uloha::PrehladKrabicky { miesto: id });
        }
        l.skontroluj_zariadenia(true);
        // oprava 26. 12. (žiadosť A): bez zariadenia sa LÝRA otvorí na Rádiách (hrajú aj bez USB kľúča)
        if l.s.bez_zariadenia_na_radia() {
            println!("TV {MENO}: bez zariadenia – otvorené Rádiá");
        }
        Ok(l)
    }

    fn nove_id(&mut self) -> u32 {
        let id = self.dalsie_id;
        self.dalsie_id += 1;
        id
    }

    fn miesto(&self, id: u32) -> Option<&MiestoLyry> {
        self.miesta.iter().find(|m| m.id == id)
    }

    /// Miesta v rade obrazovky: USB zariadenia, karty, médiá v krabičke.
    fn miesta_obrazovky(&self) -> Vec<Miesto> {
        let poradie = |m: &MiestoLyry| match m.zariadenie.as_ref().map(|z| z.druh) {
            Some(DruhMiesta::Usb) => 0,
            Some(_) => 1,
            None => 2,
        };
        let mut v: Vec<&MiestoLyry> = self.miesta.iter().filter(|m| m.na_obrazovke).collect();
        v.sort_by_key(|m| (poradie(m), m.id));
        v.into_iter().map(MiestoLyry::pre_obrazovku).collect()
    }

    /// Pošle obrazovke terajšie miesta; pri otvorení vyberie posledné použité.
    fn posli_miesta(&mut self) {
        let o = self.s.udalost(Udalost::Miesta(self.miesta_obrazovky()));
        self.zluc(o.prekresli);
        if let Some(t) = self.obnov_miesto
            && let Some(id) = self.miesta.iter().find(|m| m.na_obrazovke && m.totoznost() == t).map(|m| m.id)
            && self.s.vyber_miesto(id)
        {
            self.zluc(Prekreslenie::Vsetko);
        }
    }

    /// Porovná zariadenia zo `sysfs` s tými, čo relácia pozná: odpojené zmiznú (a uvoľní sa ich pripojenie), nové
    /// pribudnú. Zo zariadení sa pritom nič nečíta. `prva` = otvorenie LÝRY (nič sa neotvára samo).
    fn skontroluj_zariadenia(&mut self, prva: bool) {
        self.dalsia_kontrola = Instant::now() + KONTROLA_ZARIADENI;
        let teraz = zdroje::zariadenia_v(Path::new("/sys/block"), self.nosic.as_deref());
        let mut zmena = prva;
        // odpojené
        let mut odpojit = Vec::new();
        self.miesta.retain(|m| match &m.zariadenie {
            Some(z) if !teraz.contains(z) => {
                if let StavMiesta::Hotove { bod: Some(b), .. } = &m.stav {
                    odpojit.push(b.clone());
                }
                zmena = true;
                false
            }
            _ => true,
        });
        for bod in odpojit {
            self.praca.pridaj(Uloha::Odpoj { bod });
        }
        // nové: práve zasunuté zariadenie sa pridá až pri druhej kontrole, keď vyzerá rovnako (jadro ešte môže
        // čítať tabuľku oddielov – disk by sa na chvíľu ukázal ako jeden nečitateľný oddiel); druhá kontrola je skoro
        let mut nove = None;
        let mut kandidati = Vec::new();
        for z in teraz {
            if self.miesta.iter().any(|m| m.zariadenie.as_ref() == Some(&z)) {
                continue;
            }
            if !prva && !self.kandidati.contains(&z) {
                kandidati.push(z);
                continue;
            }
            let id = self.nove_id();
            self.miesta.push(MiestoLyry {
                id,
                zariadenie: Some(z),
                stav: StavMiesta::Nove,
                na_obrazovke: true,
            });
            nove = Some(id);
            zmena = true;
        }
        if !kandidati.is_empty() {
            self.dalsia_kontrola = Instant::now() + POTVRDENIE_ZARIADENIA;
        }
        self.kandidati = kandidati;
        if !zmena {
            return;
        }
        self.posli_miesta();
        // práve zasunuté zariadenie sa otvorí samo, keď človek nie je vnútri priečinka (zasunul ho, aby ho videl)
        if !prva
            && let Some(id) = nove
            && self.s.cesta().is_empty()
            && self.s.hlasenie().is_none()
            && self.s.vyber_miesto(id)
        {
            self.obnov_miesto = None;
            self.obnov_polozky.clear();
            self.zluc(Prekreslenie::Vsetko);
        }
        if !prva {
            println!(
                "TV {MENO}: zariadenia sa zmenili (teraz {})",
                self.miesta.iter().filter(|m| m.zariadenie.is_some()).count()
            );
        }
    }

    fn zluc(&mut self, p: Prekreslenie) {
        match (&mut self.kresli, p) {
            (_, Prekreslenie::Nic) | (Prekreslenie::Vsetko, _) => {}
            (_, Prekreslenie::Vsetko) => {
                self.kresli = Prekreslenie::Vsetko;
                self.novy_pohlad = true;
            }
            (Prekreslenie::Casti(a), Prekreslenie::Casti(b)) => a.extend(b),
            (k @ Prekreslenie::Nic, c) => *k = c,
        }
    }

    /// Prenesie na obrazovku, čo sa od posledného kreslenia zmenilo.
    fn prenes(&mut self, o: &mut Obrazovka, v: &Vzhlad) {
        match std::mem::take(&mut self.kresli) {
            Prekreslenie::Nic => {}
            Prekreslenie::Vsetko => {
                self.s.kresli_do(&mut self.kreslic, v);
                o.prenes(&self.kreslic);
            }
            Prekreslenie::Casti(casti) => {
                let m = self.mierka;
                for c in casti {
                    let (r, _) = self.s.kresli_cast_do(&mut self.kreslic, v, c);
                    let b = |x: f32| (x * m).round().max(0.0) as usize;
                    o.prenes_obdlznik(&self.kreslic.p, (b(r.x), b(r.y), b(r.x + r.w), b(r.y + r.h)));
                }
            }
        }
    }

    /// Rozmer v obrazových bodoch.
    fn body(&self, w: f32, h: f32) -> (usize, usize) {
        (((w * self.mierka).round() as usize).max(1), ((h * self.mierka).round() as usize).max(1))
    }

    /// Položky zoznamu pre žiadosť z hotového prehľadu a položka, na ktorú sa má zamerať (posledná z karty).
    fn zoznam(&mut self, z: &Ziadost, index: &Index) -> (Vec<orchidea_tv::lyra::Polozka>, Option<u32>) {
        let ulozeny = &self.stav;
        let priebeh = |s: &Subor| ulozeny.priebeh(stav::kluc_suboru(&s.cesta, s.velkost, s.zmeneny));
        let polozky = index.zoznam(z.zalozka, z.priecinok, z.zoradenie, &priebeh);
        let zamerat = self.obnov_polozky.remove(&z.zalozka).and_then(|h| {
            polozky
                .iter()
                .map(|p| p.id)
                .find(|id| cesta_polozky(index, *id).is_some_and(|c| stav::odtlacok_cesty(c) == h))
        });
        (polozky, zamerat)
    }

    /// Odpovie obrazovke na žiadosť o obsah – z prehľadu miesta; ak ešte nie je, prehľad sa spustí a žiadosť počká.
    fn odpovedz(&mut self, z: Ziadost) {
        // H436: Hry nepotrebujú zariadenie – katalóg je v systéme
        if z.zalozka == Zalozka::Hry {
            let polozky = hry::obsah(&z, self.radia.jazyk(), self.stav.profil_hier);
            let o =
                self.s.udalost(Udalost::Obsah { ziadost: z, obsah: Obsah::Polozky(polozky), zamerat: None });
            self.zluc(o.prekresli);
            return;
        }
        // H430: Rádiá nepotrebujú zariadenie – zoznam staníc je v systéme
        if z.zalozka == Zalozka::Radia {
            let (polozky, zamerat) = self.radia.obsah(&z);
            let o = self.s.udalost(Udalost::Obsah { ziadost: z, obsah: Obsah::Polozky(polozky), zamerat });
            self.zluc(o.prekresli);
            return;
        }
        let obsah = match self.miesta.iter_mut().find(|m| m.id == z.miesto) {
            None => Obsah::Odpojene,
            Some(m) => match &m.stav {
                StavMiesta::Nove => {
                    if let Some(zar) = &m.zariadenie {
                        self.praca
                            .pridaj(Uloha::PrehladZariadenia { miesto: m.id, oddiel: zar.oddiel.clone() });
                    }
                    m.stav = StavMiesta::Prehladava;
                    self.cakajuca = Some(z);
                    let o = self.s.udalost(Udalost::Prehladava(true));
                    self.zluc(o.prekresli);
                    return;
                }
                StavMiesta::Prehladava => {
                    self.cakajuca = Some(z);
                    return;
                }
                StavMiesta::Necitatelne => Obsah::Necitatelne,
                StavMiesta::Hotove { index, .. } => {
                    let index = Arc::clone(index);
                    let (polozky, zamerat) = self.zoznam(&z, &index);
                    let o = self.s.udalost(Udalost::Obsah {
                        ziadost: z,
                        obsah: Obsah::Polozky(polozky),
                        zamerat,
                    });
                    self.zluc(o.prekresli);
                    return;
                }
            },
        };
        let o = self.s.udalost(Udalost::Obsah { ziadost: z, obsah, zamerat: None });
        self.zluc(o.prekresli);
    }

    /// Dodá obrazovke, čo si pýta: obsah a náhľady viditeľných fotiek.
    fn obsluz(&mut self) {
        while let Some(z) = self.s.potrebny_obsah() {
            self.odpovedz(z);
        }
        // náhľady patria miestu
        if self.miesto_nahladov != self.s.miesto() {
            self.miesto_nahladov = self.s.miesto();
            self.bez_nahladu.clear();
            self.bez_rychleho.clear();
            self.novy_pohlad = true;
        }
        if std::mem::take(&mut self.novy_pohlad) {
            self.praca.zrus_nahlady();
            self.s.zabudni_ziadosti();
            self.ostre_ziadane.clear();
        }
        // rýchly náhľad z fotoaparátu; fotkám, o ktorých sa už vie, že ho nemajú, rovno ostrý
        let (ostre, rychle): (Vec<u32>, Vec<u32>) =
            self.s.potrebne_nahlady().into_iter().partition(|id| self.bez_rychleho.contains(id));
        self.pridaj_nahlady(&rychle, false);
        self.pridaj_nahlady(&ostre, true);
        self.ostre_ziadane.extend(ostre);
    }

    fn pridaj_nahlady(&mut self, fotky: &[u32], ostry: bool) {
        if fotky.is_empty() {
            return;
        }
        let Some(m) = self.s.miesto().and_then(|id| self.miesto(id)) else { return };
        let Some(index) = m.index() else { return };
        let (w, h) = self.s.rozmer_nahladu();
        let rozmer = self.body(w as f32, h as f32);
        for id in fotky {
            if self.bez_nahladu.contains(id) {
                continue;
            }
            if let Some(odkial) = index.subor(*id).and_then(|s| m.odkial(s)) {
                self.praca.pridaj(Uloha::Nahlad { miesto: m.id, id: *id, odkial, rozmer, ostry });
            }
        }
    }

    /// Ostré náhľady viditeľných fotiek, ktoré majú len rýchly – po pokoji od posledného klávesu. Vráti, koľko ešte
    /// čakať, ak sú také a pokoj ešte nenastal.
    fn zaostri(&mut self) -> Option<Duration> {
        let treba: Vec<u32> = self
            .s
            .nahlady_na_zaostrenie()
            .into_iter()
            .filter(|id| !self.ostre_ziadane.contains(id))
            .collect();
        if treba.is_empty() {
            return None;
        }
        let pokoj = self.posledny_klaves.elapsed();
        if pokoj < POKOJ_ZAOSTRENIA {
            return Some(POKOJ_ZAOSTRENIA - pokoj);
        }
        self.pridaj_nahlady(&treba, true);
        self.ostre_ziadane.extend(treba);
        None
    }

    /// Posledné miesto z karty: keď je prehľad toho zariadenia hotový a je otvorené, obnovia sa priečinky záložiek;
    /// položky sa obnovia pri prvom zozname záložky.
    fn obnov_posledne(&mut self, id: u32) {
        let Some(m) = self.miesto(id) else { return };
        if self.obnov_miesto != Some(m.totoznost()) || self.s.miesto() != Some(id) {
            return;
        }
        let Some(index) = m.index().cloned() else { return };
        self.obnov_miesto = None;
        for z in Zalozka::MIESTNE {
            if let Some(h) = self.stav.priecinky.get(&z).copied()
                && let Some(p) = index.priecinok_podla(|c| stav::odtlacok_cesty(c) == h)
            {
                self.s.nastav_cestu(z, cesta_k_priecinku(&index, z, p));
            }
            if let Some(h) = self.stav.polozky.get(&z) {
                self.obnov_polozky.insert(z, *h);
            }
        }
    }

    /// Výsledok vlákna práce: prehľad a náhľady vybaví, fotku na celú obrazovku a kópiu skladby vráti volajúcemu
    /// (prehliadač, hudba).
    fn vysledok(&mut self, v: Vysledok) -> Option<Vysledok> {
        match v {
            Vysledok::Prehlad { miesto, index, bod, ms } => {
                let Some(m) = self.miesta.iter_mut().find(|m| m.id == miesto) else {
                    // zariadenie medzitým odpojili – pripojenie uvoľniť
                    if let Some(bod) = bod {
                        self.praca.pridaj(Uloha::Odpoj { bod });
                    }
                    return None;
                };
                let krabicka = m.zariadenie.is_none();
                match index {
                    Some(ix) => {
                        println!(
                            "TV {MENO}: prehľad {} za {ms} ms – fotiek {}, videí {}, skladieb {}, priečinkov {}{}{}",
                            if krabicka { "médií v krabičke" } else { "zariadenia" },
                            ix.pocet(Druh::Fotka),
                            ix.pocet(Druh::Video),
                            ix.pocet(Druh::Hudba),
                            ix.priecinky.len().saturating_sub(1),
                            if ix.nad_limit { ", nad limit" } else { "" },
                            if ix.chyby > 0 {
                                format!(", nečitateľných priečinkov {}", ix.chyby)
                            } else {
                                String::new()
                            },
                        );
                        // médiá v krabičke sa ukážu, len keď nejaké sú
                        let ukazat = krabicka && !ix.je_prazdny() && !m.na_obrazovke;
                        m.na_obrazovke |= ukazat;
                        m.stav = StavMiesta::Hotove { index: ix, bod };
                        if ukazat {
                            self.posli_miesta();
                        }
                    }
                    None => {
                        println!(
                            "TV {MENO}: {} sa nedá prečítať ({ms} ms)",
                            if krabicka { "karta" } else { "zariadenie" }
                        );
                        m.stav = StavMiesta::Necitatelne;
                    }
                }
                self.obnov_posledne(miesto);
                if let Some(z) = self.cakajuca.filter(|z| z.miesto == miesto) {
                    self.cakajuca = None;
                    let o = self.s.udalost(Udalost::Prehladava(false));
                    self.zluc(o.prekresli);
                    if self.s.ziadost() == Some(z) {
                        self.odpovedz(z);
                    }
                }
                None
            }
            Vysledok::Nahlad { miesto, id, obraz, ostry } => {
                if self.s.miesto() != Some(miesto) {
                    return None;
                }
                match obraz {
                    Some(obraz) => {
                        let o = self.s.udalost(Udalost::Nahlad { miesto, id, obraz, ostry });
                        self.zluc(o.prekresli);
                    }
                    // rýchly náhľad súbor nemá – ostrý (pri nečinnosti a v chlade)
                    None if !ostry => {
                        self.bez_rychleho.insert(id);
                        if self.ostre_ziadane.insert(id) {
                            self.pridaj_nahlady(&[id], true);
                        }
                    }
                    // fotka sa nedá dekódovať – dlaždica ostane s ikonou a náhľad sa už nepýta
                    None => {
                        self.bez_nahladu.insert(id);
                    }
                }
                None
            }
            v @ (Vysledok::Fotka { .. } | Vysledok::Kopia { .. }) => Some(v),
        }
    }

    /// Vybaví čakajúce výsledky práce; vráti tie, ktoré patria volajúcemu.
    fn vysledky(&mut self) -> Vec<Vysledok> {
        let mut v = Vec::new();
        while let Ok(x) = self.praca.vysledky.try_recv() {
            v.extend(self.vysledok(x));
        }
        v
    }

    /// Ako dlho smie hlavná slučka spať.
    fn cakanie(&mut self) -> Duration {
        // najprv ostré náhľady (môžu pribudnúť úlohy), až potom čas do ďalšieho budenia
        let zaostrenie = self.zaostri();
        let teraz = Instant::now();
        let mut d = self.dalsia_kontrola.saturating_duration_since(teraz);
        if self.praca.pracuje() {
            d = d.min(KROK_VYSLEDKOV);
        } else if self.praca.caka() {
            d = d.min(KROK_CAKAJUCICH);
        }
        if let Some(t) = self.pokoj_menu {
            d = d.min(t.saturating_duration_since(teraz));
        }
        if let Some(z) = zaostrenie {
            d = d.min(z);
        }
        d.max(Duration::from_millis(5))
    }

    /// Čas hlavnej slučky: pokoj v ľavom menu a kontrola zariadení.
    fn cas(&mut self) {
        let teraz = Instant::now();
        if self.pokoj_menu.is_some_and(|t| teraz >= t) {
            self.pokoj_menu = None;
            let o = self.s.udalost(Udalost::Pokoj);
            self.zluc(o.prekresli);
        }
        if teraz >= self.dalsia_kontrola {
            self.skontroluj_zariadenia(false);
        }
    }

    fn odozva(&mut self, o: Odozva) -> Option<Akcia> {
        self.zluc(o.prekresli);
        match o.prikaz? {
            Prikaz::Zavriet => Some(Akcia::Zavriet),
            Prikaz::MenuRozbalene(b) => {
                self.stav.menu_rozbalene = b;
                None
            }
            Prikaz::HladajZariadenia => {
                self.skontroluj_zariadenia(false);
                None
            }
            Prikaz::Otvor { ziadost, id } => Some(Akcia::Otvor { ziadost, id, prehrat: false }),
            Prikaz::Prehraj { ziadost, id } => Some(Akcia::Otvor { ziadost, id, prehrat: true }),
        }
    }

    /// Kláves hlavnej obrazovky.
    fn klaves(&mut self, x: &Vstup) -> Option<Akcia> {
        self.praca.cinnost();
        self.posledny_klaves = Instant::now();
        let udalosti: Vec<Udalost> =
            if matches!(tlacidlo(x), Some(Tlacidlo::Prehraj | Tlacidlo::PrehrajPauza)) {
                vec![Udalost::Prehraj]
            } else {
                kluce_vstupu(x, false, None).into_iter().map(Udalost::Kluc).collect()
            };
        let miesto_pred = self.s.miesto();
        let mut akcia = None;
        for u in udalosti {
            let o = self.s.udalost(u);
            akcia = self.odozva(o).or(akcia);
        }
        // človek si vybral iné miesto – posledné miesto z karty sa už neobnovuje
        if self.s.miesto() != miesto_pred {
            self.obnov_miesto = None;
            self.obnov_polozky.clear();
        }
        self.pokoj_menu =
            self.s.potrebny_pokoj().map(|ms| Instant::now() + Duration::from_millis(u64::from(ms)));
        akcia
    }

    fn hlas(&mut self, h: Hlasenie) {
        let o = self.s.udalost(Udalost::Hlasenie(Some(h)));
        self.zluc(o.prekresli);
    }

    /// Zapíše stav na kartu, ak sa zmenil.
    fn uloz_stav(&mut self) {
        if self.stav == self.na_karte {
            return;
        }
        let Some(k) = &self.karta else { return };
        match stav::uloz(k, &self.stav) {
            Ok(()) => self.na_karte = self.stav.clone(),
            Err(e) => println!("TV {MENO}: stav sa neuložil ({})", e.kind()),
        }
    }

    /// Posledné miesto do stavu (záložka, zoradenie, zariadenie, priečinok a položka každej záložky) a na kartu.
    fn zapamataj(&mut self) {
        self.stav.zalozka = self.s.zalozka();
        self.stav.zoradenie = self.s.zoradenie();
        self.stav.menu_rozbalene = self.s.menu_rozbalene();
        if let Some(m) = self.s.miesto().and_then(|id| self.miesto(id))
            && let Some(index) = m.index()
        {
            let (mut priecinky, mut polozky) = (BTreeMap::new(), BTreeMap::new());
            for z in self.s.zalozky() {
                if let Some(c) = self.s.cesta_zalozky(*z).last().and_then(|k| cesta_polozky(index, k.id)) {
                    priecinky.insert(*z, stav::odtlacok_cesty(c));
                }
                if let Some(c) = self.s.zamerana_zalozky(*z).and_then(|id| cesta_polozky(index, id)) {
                    polozky.insert(*z, stav::odtlacok_cesty(c));
                } else if let Some(h) = self.obnov_polozky.get(z) {
                    // záložka, do ktorej človek tentoraz nevošiel, si drží poslednú položku z karty
                    polozky.insert(*z, *h);
                }
            }
            self.stav.miesto = Some(m.totoznost());
            self.stav.priecinky = priecinky;
            self.stav.polozky = polozky;
        }
        self.uloz_stav();
    }

    /// Prvé kreslenie počká chvíľu na prehľad (krátky prehľad neblikne hlásením „Prehľadávam“).
    fn prve_vysledky(&mut self) {
        let do_kedy = Instant::now() + CAKANIE_PRVEHO_OBRAZU;
        loop {
            self.obsluz();
            if self.s.polozky().is_some() || !self.praca.pracuje() {
                break;
            }
            let zvysok = do_kedy.saturating_duration_since(Instant::now());
            if zvysok.is_zero() {
                break;
            }
            if let Ok(v) = self.praca.vysledky.recv_timeout(zvysok.min(KROK_VYSLEDKOV)) {
                self.vysledok(v);
            }
        }
        self.obsluz();
    }

    // ---------------------------------------------------------------------------------------------------- video

    /// Prehrá video `id` miesta `miesto` v prehrávači filmu. Obrazovku na ten čas pustí a potom otvorí znova.
    #[allow(clippy::too_many_arguments)]
    fn video(
        &mut self,
        o: Obrazovka,
        vstup: &mpsc::Receiver<Vstup>,
        odosli: &mpsc::Sender<Vstup>,
        v: &Vzhlad,
        ine: &mut Vec<Vstup>,
        miesto: u32,
        id: u32,
    ) -> Result<(Obrazovka, Option<KoniecRelacie>), String> {
        let udaje = self.miesto(miesto).and_then(|m| {
            let s = m.index()?.subor(id)?;
            match m.odkial(s)? {
                Odkial::Cesta(c) => {
                    Some((c, stav::kluc_suboru(&s.cesta, s.velkost, s.zmeneny), s.nazov.clone()))
                }
                // videá z krabičky sa neponúkajú (prehrávač potrebuje súbor pripojený celý čas)
                Odkial::Krabicka(_) => None,
            }
        });
        let Some((cesta, kluc, nazov)) = udaje else {
            self.hlas(Hlasenie::Necitatelny);
            return Ok((o, None));
        };
        let sonda = match sonda_videa(&cesta) {
            Ok(s) => s,
            Err(h) => {
                println!("TV {MENO}: video sa nespustilo – {}", dovod(&h));
                self.hlas(h);
                return Ok((o, None));
            }
        };
        let Some(adresa) = lyra_prud::subor::adresa_suboru(&cesta) else {
            self.hlas(Hlasenie::Necitatelny);
            return Ok((o, None));
        };
        let vedla = titulky::najdi(&cesta, v.jazyk);
        // prvé titulky zo súboru vedľa videa sú zapnuté hneď – súbor ide prehrávaču s úlohou
        let mut vopred: Vec<crate::s3::SuborTitulkov> = vedla
            .first()
            .and_then(|t| Some(crate::s3::SuborTitulkov { id: t.id.clone(), bajty: titulky::citaj(t)? }))
            .into_iter()
            .collect();
        let pokracovat = self.stav.pokracovat_ms(kluc);
        let uloha = uloha_suboru(adresa, &nazov, sonda.dlzka_ms, pokracovat, titulky::stopy(&vedla));
        println!(
            "TV {MENO}: video – dĺžka {} s, pokračovať od {} s, titulkov vedľa {}",
            sonda.dlzka_ms.map_or("?".into(), |d| (d / 1000).to_string()),
            pokracovat.unwrap_or(0) / 1000,
            vedla.len()
        );
        // počas filmu sa na pozadí nič nepripravuje
        self.praca.zrus_nahlady();
        self.novy_pohlad = true;
        drop(o);
        // film = činnosť pre správcu systému (nezhasína, podržané šípky pretáčajú)
        println!("PREHRAVANIE 1");
        // riadky prehrávača: poloha (pamäť polohy LÝRY) a žiadosť o titulky zo súboru vedľa videa
        let (tx, rx) = mpsc::channel::<crate::s3::PrikazS3>();
        let odosli_titulky = odosli.clone();
        let pomocnik = std::thread::Builder::new().name("lyra-video".into()).spawn(move || {
            let (mut poloha, mut teplo) = (None, false);
            for p in rx {
                match p {
                    crate::s3::PrikazS3::Prehravac(r) => {
                        if let Some(ms) = super::poloha_z_priebehu(&r) {
                            poloha = Some(ms);
                        }
                        if let Some(t) =
                            titulky::ziadane_z_riadku(&r).and_then(|id| vedla.iter().find(|t| t.id == id))
                            && let Some(bajty) = titulky::citaj(t)
                        {
                            let subor = crate::s3::SuborTitulkov { id: t.id.clone(), bajty };
                            let _ = odosli_titulky.send(Vstup::S3(crate::s3::SpravaS3::Titulky(subor)));
                        }
                    }
                    crate::s3::PrikazS3::Teplo4kFilmu => teplo = true,
                    _ => {}
                }
            }
            (poloha, teplo)
        });
        let mut ine_filmu = Vec::new();
        let (koniec_vstupu, s3, _, _, beh) =
            prehraj_s3(&uloha, vstup, odosli, Some(&tx), &mut ine_filmu, &mut vopred, false);
        println!("PREHRAVANIE 0");
        drop(tx);
        let (poloha, teplo) = pomocnik.ok().and_then(|h| h.join().ok()).unwrap_or((None, false));
        for x in s3 {
            let _ = odosli.send(Vstup::S3(x));
        }
        ine.extend(ine_filmu);
        let mut o = Obrazovka::otvor()?;
        o.meno = MENO;
        println!(
            "TV {MENO}: video skončilo – poloha {} s{}{}",
            poloha.map_or("?".into(), |p| (p / 1000).to_string()),
            if beh.hralo { "" } else { ", nehralo" },
            if beh.chyba.is_some() { ", chyba prehrávača" } else { "" }
        );
        if let Some(ms) = poloha
            && self.stav.po_prehravani(kluc, ms, sonda.dlzka_ms, teraz_s())
        {
            // poloha hneď na kartu (krabičku môžu vypnúť) a pásik v zozname
            self.uloz_stav();
            self.s.obnov_obsah();
        }
        if teplo {
            self.hlas(Hlasenie::Teplo);
        } else if beh.chyba.is_some() {
            self.hlas(if beh.hralo {
                Hlasenie::ChybaPrehravania
            } else {
                Hlasenie::NepodporovaneVideo(None)
            });
        }
        self.zluc(Prekreslenie::Vsetko);
        let koniec = if koniec_vstupu {
            Some(KoniecRelacie::KoniecVstupu)
        } else if domov_po_filme() {
            Some(KoniecRelacie::Domov)
        } else {
            None
        };
        Ok((o, koniec))
    }

    // ---------------------------------------------------------------------------------------------------- fotky

    fn popis_fotky(&self, index: &Index, zoznam: &[u32], i: usize) -> PopisFotky {
        let s = index.subor(zoznam[i]);
        PopisFotky {
            poradie: i + 1,
            pocet: zoznam.len(),
            nazov: s.map(|s| s.nazov.clone()).unwrap_or_default(),
            datum: s.filter(|s| s.zmeneny > 0).map(|s| {
                let (d, _) = super::miestny_cas(s.zmeneny);
                (d.rok, d.mesiac, d.den)
            }),
        }
    }

    /// Fotka na celej obrazovke a prezentácia: fotky `zoznam` miesta `miesto` od poradia `od`. Vráti poslednú
    /// zobrazenú fotku (zameranie v mriežke) a dôvod konca relácie, ak sa má LÝRA zavrieť celá.
    #[allow(clippy::too_many_arguments)]
    fn fotky(
        &mut self,
        o: &mut Obrazovka,
        vstup: &mpsc::Receiver<Vstup>,
        v: &Vzhlad,
        ine: &mut Vec<Vstup>,
        miesto: u32,
        zoznam: &[u32],
        od: usize,
        prezentacia: bool,
    ) -> (u32, Option<KoniecRelacie>) {
        let Some(index) = self.miesto(miesto).and_then(|m| m.index()).cloned() else {
            return (zoznam[od], None);
        };
        let rozmer = self.body(self.st.sirka_plochy, 1080.0);
        let mut i = od;
        let mut f = PrehliadacFotiek::novy(self.st, self.popis_fotky(&index, zoznam, i));
        // fotka pripravená vopred (ďalšia v poradí): (id, výsledok)
        let mut vopred: Option<(u32, Result<orchidea_tv::s3::Plagat, orchidea_tv::lyra::ChybaFotky>)> = None;
        let mut dalsia_o: Option<Instant> = None;
        // terajšia fotka je vybavená (ukázaná alebo s chybou) – prezentácia počíta čas až od toho
        let mut hotova = false;
        let (mut ukazanych, zaciatok) = (0u32, Instant::now());
        // náhľady mriežky počkajú – prednosť má fotka
        self.praca.zrus_nahlady();
        self.novy_pohlad = true;
        self.ziadaj_fotku(miesto, &index, zoznam[i], rozmer);
        // fotka, na ktorej vlákno práce práve robí (alebo ju má vo fronte) – nepýta sa druhý raz
        let mut ziadana = Some(zoznam[i]);
        if prezentacia {
            f.udalost(UdalostFotky::Prehraj);
        }
        o.prenes(&f.kresli(v, o.mierka));
        let koniec = loop {
            let mut kresli = false;
            for vys in self.vysledky() {
                let Vysledok::Fotka { miesto: m, id, obraz } = vys else { continue };
                if m != miesto {
                    continue;
                }
                if ziadana == Some(id) {
                    ziadana = None;
                }
                if id == zoznam[i] && !hotova {
                    hotova = true;
                    kresli |= f.udalost(z_vysledku(obraz)).prekresli;
                    ukazanych += 1;
                    dalsia_o = f.prezentacia().then(|| Instant::now() + FOTKA_PREZENTACIE);
                    // ďalšia fotka vopred (listovanie aj prezentácia bez čakania)
                    if let Some(dalsia) = zoznam.get(i + 1) {
                        self.ziadaj_fotku(miesto, &index, *dalsia, rozmer);
                        ziadana = Some(*dalsia);
                    }
                } else if zoznam.get(i + 1) == Some(&id) {
                    vopred = Some((id, obraz));
                }
            }
            if kresli {
                o.prenes(&f.kresli(v, o.mierka));
            }
            let svieti = o.obraz() == StavObrazu::Zapnuty;
            let mut cakaj = Duration::from_secs(3600);
            if self.praca.pracuje() {
                cakaj = cakaj.min(KROK_VYSLEDKOV);
            }
            if let Some(t) = dalsia_o {
                cakaj = cakaj.min(t.saturating_duration_since(Instant::now()));
            }
            let prijate = if svieti {
                prijmi_do(vstup, cakaj.max(Duration::from_millis(5)))
            } else {
                prijmi(vstup).map_err(|_| mpsc::RecvTimeoutError::Disconnected)
            };
            match o.krok_obrazu(&prijate) {
                KrokObrazu::Spracuj => {}
                KrokObrazu::Nic => continue,
                KrokObrazu::Prebud => {
                    o.prenes(&f.kresli(v, o.mierka));
                    o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                    continue;
                }
                // bežiaca prezentácia je činnosť – šetrič ju nepreruší
                KrokObrazu::Setric if f.prezentacia() => continue,
                KrokObrazu::Setric => {
                    match setric_nad_relaciou(o, self.st, v, vstup, MENO, false) {
                        KoniecSetrica::Prebud { klaves } => {
                            o.meno = MENO;
                            o.prenes(&f.kresli(v, o.mierka));
                            o.zapni(klaves);
                        }
                        KoniecSetrica::Zhasnuty => {}
                        KoniecSetrica::KoniecVstupu => break Some(KoniecRelacie::KoniecVstupu),
                    }
                    continue;
                }
                KrokObrazu::Zhasni(z) => {
                    // obraz zhasína (vypnutie pri nečinnosti) – prezentácia končí
                    if f.prezentacia() {
                        f.udalost(UdalostFotky::Prehraj);
                        dalsia_o = None;
                    }
                    zhasni_relaciu(o, z, MENO);
                    continue;
                }
            }
            let odozva = match prijate {
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if dalsia_o.is_some_and(|t| Instant::now() >= t) {
                        dalsia_o = None;
                        f.udalost(UdalostFotky::Dalsia)
                    } else {
                        continue;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => {
                    break Some(KoniecRelacie::KoniecVstupu);
                }
                Ok(Vstup::Obraz(_) | Vstup::Setric) => continue,
                Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..))) => {
                    if je_domov(&x) {
                        break Some(KoniecRelacie::Domov);
                    }
                    self.praca.cinnost();
                    match tlacidlo(&x) {
                        Some(Tlacidlo::Prehraj | Tlacidlo::PrehrajPauza | Tlacidlo::Pauza) => {
                            f.udalost(UdalostFotky::Prehraj)
                        }
                        Some(Tlacidlo::Dalsi | Tlacidlo::Dopredu) => {
                            f.udalost(UdalostFotky::Kluc(orchidea_tv::Kluc::Vpravo))
                        }
                        Some(Tlacidlo::Predosly | Tlacidlo::Dozadu) => {
                            f.udalost(UdalostFotky::Kluc(orchidea_tv::Kluc::Vlavo))
                        }
                        Some(Tlacidlo::Stop) => f.udalost(UdalostFotky::Kluc(orchidea_tv::Kluc::Spat)),
                        _ => match kluce_vstupu(&x, false, None).first() {
                            Some(k) => f.udalost(UdalostFotky::Kluc(*k)),
                            None => continue,
                        },
                    }
                }
                Ok(x) => {
                    ine.push(x);
                    continue;
                }
            };
            let mut kresli = odozva.prekresli;
            let novy = match odozva.prikaz {
                Some(PrikazFotky::Zavriet) => break None,
                Some(PrikazFotky::Prezentacia(b)) => {
                    dalsia_o = (b && hotova).then(|| Instant::now() + FOTKA_PREZENTACIE);
                    None
                }
                Some(PrikazFotky::Posun(d)) => {
                    Some((i as i64 + i64::from(d)).clamp(0, zoznam.len() as i64 - 1) as usize)
                }
                Some(PrikazFotky::Prva) => Some(0),
                Some(PrikazFotky::Posledna) => Some(zoznam.len() - 1),
                None => None,
            };
            match novy {
                Some(n) if n != i => {
                    i = n;
                    dalsia_o = None;
                    kresli |= f.udalost(UdalostFotky::Popis(self.popis_fotky(&index, zoznam, i))).prekresli;
                    hotova = false;
                    match vopred.take().filter(|(id, _)| *id == zoznam[i]) {
                        Some((_, obraz)) => {
                            hotova = true;
                            kresli |= f.udalost(z_vysledku(obraz)).prekresli;
                            ukazanych += 1;
                            dalsia_o = f.prezentacia().then(|| Instant::now() + FOTKA_PREZENTACIE);
                            if let Some(dalsia) = zoznam.get(i + 1) {
                                self.ziadaj_fotku(miesto, &index, *dalsia, rozmer);
                                ziadana = Some(*dalsia);
                            }
                        }
                        // na tejto fotke sa už pracuje (pripravovala sa vopred) – stačí počkať
                        None if ziadana == Some(zoznam[i]) => {}
                        None => {
                            self.praca.zrus_fotky();
                            self.ziadaj_fotku(miesto, &index, zoznam[i], rozmer);
                            ziadana = Some(zoznam[i]);
                        }
                    }
                }
                // na konci zoznamu prezentácia skončí (riadok s popisom sa vráti – je vidno, že stojí)
                Some(_) if f.prezentacia() && i + 1 == zoznam.len() => {
                    kresli |= f.udalost(UdalostFotky::Prehraj).prekresli;
                    dalsia_o = None;
                }
                _ => {}
            }
            if kresli {
                o.prenes(&f.kresli(v, o.mierka));
            }
        };
        self.praca.zrus_fotky();
        println!("TV {MENO}: fotky – ukázaných {ukazanych} za {} s", zaciatok.elapsed().as_secs());
        (zoznam[i], koniec)
    }

    fn ziadaj_fotku(&mut self, miesto: u32, index: &Index, id: u32, rozmer: (usize, usize)) {
        let odkial = self.miesto(miesto).and_then(|m| m.odkial(index.subor(id)?));
        if let Some(odkial) = odkial {
            self.praca.pridaj(Uloha::Fotka { miesto, id, odkial, rozmer });
        }
    }

    // ---------------------------------------------------------------------------------------------------- hudba

    fn popis_skladby(index: &Index, zoznam: &[u32], i: usize) -> PopisSkladby {
        PopisSkladby {
            nazov: index.subor(zoznam[i]).map(|s| s.nazov.clone()).unwrap_or_default(),
            album: index.album_suboru(zoznam[i]),
            poradie: i + 1,
            pocet: zoznam.len(),
        }
    }

    /// Spustí prehrávač skladby zo súboru `cesta` (už na zariadení alebo v pamäti).
    fn spusti_skladbu(&self, cesta: &Path, nazov: &str, odosli: &mpsc::Sender<Vstup>) -> Option<Prehravac> {
        let adresa = lyra_prud::subor::adresa_suboru(cesta)?;
        // H433: ladenie 432 Hz (prepínač v Rádiách) platí aj pre hudbu
        Prehravac::spusti(
            &uloha_suboru(adresa, nazov, None, None, Vec::new()),
            odosli,
            self.radia.ladenie_432(),
        )
    }

    /// Hudba: skladby `zoznam` miesta `miesto` od poradia `od`, jedna za druhou. Obrazovku drží relácia – pokojná
    /// stmavená obrazovka, ktorá po [`ZHASNUTIE_HUDBY`] zhasne úplne; tlačidlá ⏯ ⏭ ⏮ ⏹ fungujú aj potme.
    /// Vráti poslednú skladbu (zameranie v zozname) a dôvod konca relácie, ak sa má LÝRA zavrieť celá.
    #[allow(clippy::too_many_arguments)]
    fn hudba(
        &mut self,
        o: &mut Obrazovka,
        vstup: &mpsc::Receiver<Vstup>,
        odosli: &mpsc::Sender<Vstup>,
        v: &Vzhlad,
        ine: &mut Vec<Vstup>,
        miesto: u32,
        zoznam: &[u32],
        od: usize,
    ) -> (u32, Option<KoniecRelacie>) {
        let Some(index) = self.miesto(miesto).and_then(|m| m.index()).cloned() else {
            return (zoznam[od], None);
        };
        let mut i = od;
        let mut h = PrehravaHudbu::nova(self.st, Lyra::popis_skladby(&index, zoznam, i));
        let mut p: Option<Prehravac> = None;
        // skladba z krabičky sa kopíruje do pamäte (id)
        let mut caka_kopiu: Option<u32> = None;
        let mut po_skladbe: Option<PoSkladbe> = None;
        // treba spustiť skladbu `i`; `vybrana` = vybral ju človek (chyba = hlásenie), inak prišla po rade (preskočí sa)
        let (mut spustit, mut vybrana) = (true, true);
        let (mut chyba_skladby, mut hrala, mut chyb_za_sebou) = (false, false, 0u32);
        let mut hlasenie: Option<Hlasenie> = None;
        let mut koniec: Option<KoniecRelacie> = None;
        let mut tma_o = Some(Instant::now() + ZHASNUTIE_HUDBY);
        let mut zhasla_relacia = false;
        let mut pauza_od: Option<Instant> = None;
        let (mut odohranych, zaciatok) = (0u32, Instant::now());
        self.praca.zrus_nahlady();
        self.novy_pohlad = true;
        o.prenes(&h.kresli(v, o.mierka));
        // hudba = činnosť pre správcu systému (televízor nezaspí, podržané šípky pretáčajú)
        println!("PREHRAVANIE 1");
        let mut hlasi = true;
        'hudba: loop {
            // ---- spustenie skladby
            while spustit {
                spustit = false;
                (chyba_skladby, hrala) = (false, false);
                if !hlasi {
                    println!("PREHRAVANIE 1");
                    hlasi = true;
                }
                if h.nastav_skladbu(Lyra::popis_skladby(&index, zoznam, i))
                    && o.obraz() == StavObrazu::Zapnuty
                {
                    o.prenes(&h.kresli(v, o.mierka));
                }
                let nazov = h.skladba().nazov.clone();
                let subor = index.subor(zoznam[i]);
                let odkial = subor.and_then(|s| self.miesto(miesto)?.odkial(s));
                let pr = subor.map(|s| pripona(&s.cesta)).unwrap_or_default();
                let chyba = if NEHRATELNY_ZVUK.contains(&pr.as_str()) {
                    Some(Hlasenie::NepodporovanyZvuk(Some(pr.to_ascii_uppercase())))
                } else {
                    match odkial {
                        Some(Odkial::Cesta(c)) => {
                            p = self.spusti_skladbu(&c, &nazov, odosli);
                            p.is_none().then_some(Hlasenie::Necitatelny)
                        }
                        Some(Odkial::Krabicka(c)) => {
                            let najviac = obrazky::volna_pamat()
                                .map_or(NAJVIAC_SKLADBA, |v| (v / 8).min(NAJVIAC_SKLADBA));
                            self.praca.pridaj(Uloha::Kopia { miesto, id: zoznam[i], cesta: c, najviac });
                            caka_kopiu = Some(zoznam[i]);
                            None
                        }
                        None => Some(Hlasenie::Odpojene),
                    }
                };
                if let Some(ch) = chyba {
                    chyb_za_sebou += 1;
                    if vybrana || chyb_za_sebou >= NAJVIAC_CHYB_ZA_SEBOU || i + 1 >= zoznam.len() {
                        hlasenie = Some(ch);
                        break 'hudba;
                    }
                    i += 1;
                    spustit = true;
                }
            }
            // ---- výsledky práce: kópia skladby z krabičky
            for vys in self.vysledky() {
                let Vysledok::Kopia { miesto: m, id, subor } = vys else { continue };
                if m != miesto || caka_kopiu != Some(id) {
                    continue;
                }
                caka_kopiu = None;
                let chyba = match subor {
                    Ok(c) => {
                        p = self.spusti_skladbu(&c, &h.skladba().nazov.clone(), odosli);
                        p.is_none().then_some(Hlasenie::Necitatelny)
                    }
                    Err(ChybaKopie::Privelka) => Some(Hlasenie::Privelky),
                    Err(ChybaKopie::Necitatelna) => Some(Hlasenie::Necitatelny),
                };
                if let Some(ch) = chyba {
                    chyb_za_sebou += 1;
                    if vybrana || chyb_za_sebou >= NAJVIAC_CHYB_ZA_SEBOU || i + 1 >= zoznam.len() {
                        hlasenie = Some(ch);
                        break 'hudba;
                    }
                    i += 1;
                    vybrana = false;
                    spustit = true;
                    continue 'hudba;
                }
            }
            // ---- čakanie na vstup
            let teraz = Instant::now();
            let mut cakaj = Duration::from_secs(3600);
            if let Some(t) = p.as_ref().and_then(|p| p.poistka.termin()) {
                cakaj = cakaj.min(t.saturating_duration_since(teraz));
            }
            if caka_kopiu.is_some() {
                cakaj = cakaj.min(KROK_VYSLEDKOV);
            }
            if let Some(t) = tma_o.filter(|_| o.obraz() == StavObrazu::Zapnuty) {
                cakaj = cakaj.min(t.saturating_duration_since(teraz));
            }
            if let Some(t) = pauza_od.filter(|_| hlasi) {
                cakaj = cakaj.min((t + PAUZA_BEZ_HLASENIA).saturating_duration_since(teraz));
            }
            let prijate = prijmi_do(vstup, cakaj.max(Duration::from_millis(5)));
            // kláves pri zhasnutej obrazovke ju len rozsvieti; tlačidlá prehrávania sa vykonajú aj tak
            let mut len_media = false;
            match o.krok_obrazu(&prijate) {
                KrokObrazu::Spracuj => {}
                KrokObrazu::Nic => continue,
                KrokObrazu::Prebud => {
                    o.prenes(&h.kresli(v, o.mierka));
                    o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                    zhasla_relacia = false;
                    tma_o = Some(Instant::now() + ZHASNUTIE_HUDBY);
                    len_media = true;
                }
                KrokObrazu::Setric => {
                    zhasni_relaciu(o, StavObrazu::Cierny, "LÝRA – hudba");
                    continue;
                }
                KrokObrazu::Zhasni(z) => {
                    zhasni_relaciu(o, z, "LÝRA – hudba");
                    continue;
                }
            }
            let prikaz: Option<PoSkladbe> = match prijate {
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let teraz = Instant::now();
                    // poistka prehrávača po Stop
                    if p.as_ref().and_then(|p| p.poistka.termin()).is_some_and(|t| teraz >= t)
                        && p.as_mut().is_some_and(Prehravac::krok_poistky)
                        && let Some(x) = p.take()
                    {
                        x.pozbieraj(true);
                        // ďalej ako po konci prehrávača
                        match po_skladbe.take() {
                            Some(PoSkladbe::Posun(d)) => {
                                i = (i as isize + d).clamp(0, zoznam.len() as isize - 1) as usize;
                                (spustit, vybrana) = (true, true);
                            }
                            Some(PoSkladbe::Domov) => {
                                koniec = Some(KoniecRelacie::Domov);
                                break 'hudba;
                            }
                            Some(PoSkladbe::KoniecVstupu) => {
                                koniec = Some(KoniecRelacie::KoniecVstupu);
                                break 'hudba;
                            }
                            Some(PoSkladbe::Zavriet) | None => break 'hudba,
                        }
                    }
                    // obrazovka zhasne úplne (hudba hrá ďalej)
                    if tma_o.is_some_and(|t| teraz >= t) && o.obraz() == StavObrazu::Zapnuty {
                        tma_o = None;
                        zhasla_relacia = o.stav(StavObrazu::Cierny);
                    }
                    // dlhá pauza: televízor smie zaspať ako pri nečinnosti
                    if hlasi && pauza_od.is_some_and(|t| teraz >= t + PAUZA_BEZ_HLASENIA) {
                        println!("PREHRAVANIE 0");
                        hlasi = false;
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => {
                    Some(PoSkladbe::KoniecVstupu)
                }
                Ok(Vstup::Obraz(_) | Vstup::Setric) => continue,
                Ok(Vstup::Prehravac(r)) => {
                    if riadok_prehravaca_do_zaznamu(&r) {
                        println!("TV {r}");
                    }
                    if chyba_prehravaca(&r) {
                        chyba_skladby = true;
                        if let Some(x) = p.as_mut() {
                            x.zastav();
                        }
                    } else if r.starts_with("FILM verzia=") {
                        hrala = true;
                        odohranych += 1;
                        if h.nastav_stav(StavHudby::Hra) && o.obraz() == StavObrazu::Zapnuty {
                            o.prenes(&h.kresli(v, o.mierka));
                        }
                    } else if r.trim() == crate::prehravac_prud::RIADOK_ZIADOST_OBRAZOVKY {
                        // súbor má aj obraz – v hudbe sa obrazovka prehrávaču nedáva
                        chyba_skladby = true;
                        if let Some(x) = p.as_mut() {
                            x.riadok(crate::prehravac_prud::RIADOK_OBRAZOVKA_NIE);
                            x.zastav();
                        }
                    }
                    continue;
                }
                Ok(Vstup::PrehravacKoniec) => {
                    if let Some(x) = p.take() {
                        x.pozbieraj(false);
                    }
                    match po_skladbe.take() {
                        Some(PoSkladbe::Posun(d)) => {
                            i = (i as isize + d).clamp(0, zoznam.len() as isize - 1) as usize;
                            (spustit, vybrana) = (true, true);
                        }
                        Some(PoSkladbe::Zavriet) => break 'hudba,
                        Some(PoSkladbe::Domov) => {
                            koniec = Some(KoniecRelacie::Domov);
                            break 'hudba;
                        }
                        Some(PoSkladbe::KoniecVstupu) => {
                            koniec = Some(KoniecRelacie::KoniecVstupu);
                            break 'hudba;
                        }
                        // skladba skončila sama: ďalšia; po chybe hlásenie (vybraná skladba) alebo preskočenie
                        None => {
                            if chyba_skladby {
                                chyb_za_sebou += 1;
                                if vybrana || chyb_za_sebou >= NAJVIAC_CHYB_ZA_SEBOU {
                                    hlasenie = Some(if hrala {
                                        Hlasenie::ChybaPrehravania
                                    } else {
                                        Hlasenie::NepodporovanyZvuk(None)
                                    });
                                    break 'hudba;
                                }
                            } else {
                                chyb_za_sebou = 0;
                            }
                            if i + 1 >= zoznam.len() {
                                break 'hudba;
                            }
                            i += 1;
                            (spustit, vybrana) = (true, false);
                        }
                    }
                    continue;
                }
                Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..))) => {
                    if !len_media {
                        tma_o = Some(Instant::now() + ZHASNUTIE_HUDBY);
                    }
                    let t = tlacidlo(&x);
                    let z_obrazovky = || kluce_vstupu(&x, false, None).first().and_then(|k| h.kluc(*k));
                    let ph = match t {
                        _ if je_domov(&x) => None,
                        Some(Tlacidlo::Stop) => Some(PrikazHudby::Zastav),
                        Some(Tlacidlo::PrehrajPauza | Tlacidlo::Prehraj | Tlacidlo::Pauza) => {
                            Some(PrikazHudby::PrehrajPauza)
                        }
                        Some(Tlacidlo::Dalsi) => Some(PrikazHudby::Dalsia),
                        Some(Tlacidlo::Predosly) => Some(PrikazHudby::Predosla),
                        // podržaná šípka počas prehrávania prichádza ako pretáčanie: o 10 s
                        Some(Tlacidlo::Dopredu | Tlacidlo::Dozadu) => {
                            if let Some(x) = p.as_mut() {
                                let ns = ovladac::KROK_POSUNU_NS;
                                x.posli(ovladac::Prikaz::Posun(if t == Some(Tlacidlo::Dopredu) {
                                    ns
                                } else {
                                    -ns
                                }));
                            }
                            continue;
                        }
                        // ostatné klávesy pri zhasnutej obrazovke ju len rozsvietili
                        _ if len_media => continue,
                        _ => z_obrazovky(),
                    };
                    if je_domov(&x) {
                        Some(PoSkladbe::Domov)
                    } else {
                        match ph {
                            Some(PrikazHudby::Zastav) => Some(PoSkladbe::Zavriet),
                            // za poslednou skladbou už nič nie je (skladba hrá ďalej)
                            Some(PrikazHudby::Dalsia) if i + 1 >= zoznam.len() && po_skladbe.is_none() => {
                                None
                            }
                            Some(PrikazHudby::Dalsia) => Some(PoSkladbe::Posun(1)),
                            Some(PrikazHudby::Predosla) => Some(PoSkladbe::Posun(-1)),
                            Some(PrikazHudby::PrehrajPauza) => {
                                // kým sa skladba otvára, pauza nič nerobí
                                if let Some(x) = p.as_mut().filter(|_| h.stav() != StavHudby::Otvara) {
                                    let pauza = h.stav() == StavHudby::Hra;
                                    // tlačidlá Prehrať a Pauza len svojím smerom
                                    let smie = match t {
                                        Some(Tlacidlo::Prehraj) => !pauza,
                                        Some(Tlacidlo::Pauza) => pauza,
                                        _ => true,
                                    };
                                    if smie {
                                        x.posli(if pauza {
                                            ovladac::Prikaz::Pauza
                                        } else {
                                            ovladac::Prikaz::Pokracuj
                                        });
                                        h.nastav_stav(if pauza { StavHudby::Pauza } else { StavHudby::Hra });
                                        pauza_od = pauza.then(Instant::now);
                                        if !pauza && !hlasi {
                                            println!("PREHRAVANIE 1");
                                            hlasi = true;
                                        }
                                        if o.obraz() == StavObrazu::Zapnuty {
                                            o.prenes(&h.kresli(v, o.mierka));
                                        }
                                    }
                                }
                                None
                            }
                            None => None,
                        }
                    }
                }
                Ok(x) => {
                    ine.push(x);
                    continue;
                }
            };
            let Some(prikaz) = prikaz else { continue };
            // posuny sa sčítajú (dvakrát ⏭ kým prehrávač končí = o dve skladby)
            let prikaz = match (po_skladbe, prikaz) {
                (Some(PoSkladbe::Posun(a)), PoSkladbe::Posun(b)) => PoSkladbe::Posun(a + b),
                (_, x) => x,
            };
            pauza_od = None;
            match p.as_mut() {
                Some(x) => {
                    po_skladbe = Some(prikaz);
                    x.zastav();
                }
                // nič nehrá (kópia sa pripravuje alebo skladba práve skončila)
                None => {
                    caka_kopiu = None;
                    match prikaz {
                        PoSkladbe::Posun(d) => {
                            i = (i as isize + d).clamp(0, zoznam.len() as isize - 1) as usize;
                            (spustit, vybrana) = (true, true);
                        }
                        PoSkladbe::Domov => {
                            koniec = Some(KoniecRelacie::Domov);
                            break 'hudba;
                        }
                        PoSkladbe::KoniecVstupu => {
                            koniec = Some(KoniecRelacie::KoniecVstupu);
                            break 'hudba;
                        }
                        PoSkladbe::Zavriet => break 'hudba,
                    }
                }
            }
        }
        // prehrávač, ktorý ešte beží (koniec po chybe inej skladby), zastaviť a pozbierať
        if let Some(mut x) = p.take() {
            x.zastav();
            let opusteny = loop {
                match prijmi_do(vstup, Duration::from_millis(200)) {
                    Ok(Vstup::PrehravacKoniec) | Err(mpsc::RecvTimeoutError::Disconnected) => break false,
                    Ok(Vstup::Prehravac(_)) => {}
                    Ok(Vstup::Koniec) => koniec = Some(KoniecRelacie::KoniecVstupu),
                    Ok(y) => ine.push(y),
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if x.krok_poistky() {
                            break true;
                        }
                    }
                }
            };
            x.pozbieraj(opusteny);
        }
        if hlasi {
            println!("PREHRAVANIE 0");
        }
        println!("TV {MENO}: hudba – odohraných skladieb {odohranych} za {} s", zaciatok.elapsed().as_secs());
        if let Some(h) = hlasenie {
            println!("TV {MENO}: hudba skončila – {}", dovod(&h));
            self.hlas(h);
        }
        // obrazovku zhasla relácia (nie správca systému) – po návrate do zoznamu ju zasa rozsvieti
        if zhasla_relacia && koniec.is_none() {
            self.zluc(Prekreslenie::Vsetko);
            self.prenes(o, v);
            o.zapni(false);
        }
        (zoznam[i], koniec)
    }

    // ------------------------------------------------------------------------------------------------- otvorenie

    /// OK alebo tlačidlo Prehrať na položke: video prehrá, fotku ukáže, hudbu hrá od skladby; priečinok tlačidlom
    /// Prehrať celý (prezentácia fotiek, hudba, prvé video).
    #[allow(clippy::too_many_arguments)]
    fn otvor_polozku(
        &mut self,
        mut o: Obrazovka,
        vstup: &mpsc::Receiver<Vstup>,
        odosli: &mpsc::Sender<Vstup>,
        v: &Vzhlad,
        ine: &mut Vec<Vstup>,
        ziadost: Ziadost,
        id: u32,
        prehrat: bool,
    ) -> Result<(Obrazovka, Option<KoniecRelacie>), String> {
        // H433: prepínač ladenia 432 Hz v koreni Rádií – prepne, obsah sa obnoví (nový text riadku), nič nehrá
        if ziadost.zalozka == Zalozka::Radia && id == radia::ID_LADENIE {
            let z = self.radia.prepni_ladenie();
            println!("TV {MENO}: LYRA_LADENIE 432={}", if z { "ano" } else { "nie" });
            self.odpovedz(ziadost);
            return Ok((o, None));
        }
        // H436: riadok profilu hráča – prepne na ďalší profil, obsah sa obnoví, nič nespúšťa
        if ziadost.zalozka == Zalozka::Hry && id == orchidea_tv::hry::katalog::ID_PROFILU {
            self.stav.profil_hier = orchidea_tv::hry::katalog::dalsi_profil(self.stav.profil_hier);
            println!("TV {MENO}: HRY_PROFIL {}", self.stav.profil_hier.kod());
            self.odpovedz(ziadost);
            return Ok((o, None));
        }
        // H436: hra (kategóriu otvorí obrazovka sama ako priečinok)
        if ziadost.zalozka == Zalozka::Hry {
            let koniec = self.hra(&mut o, vstup, v, ine, id);
            self.posledny_klaves = Instant::now();
            self.zluc(Prekreslenie::Vsetko);
            return Ok((o, koniec));
        }
        // H430: stanica rádia (priečinok skupiny otvorí obrazovka sama; tlačidlo Prehrať na skupine = jej prvá stanica)
        if ziadost.zalozka == Zalozka::Radia {
            let koniec = self.radio(&mut o, vstup, odosli, v, ine, ziadost, id);
            self.posledny_klaves = Instant::now();
            self.zluc(Prekreslenie::Vsetko);
            return Ok((o, koniec));
        }
        let Some(index) = self.miesto(ziadost.miesto).and_then(|m| m.index()).cloned() else {
            self.hlas(Hlasenie::Odpojene);
            return Ok((o, None));
        };
        let priecinok = id & BIT_PRIECINKA != 0;
        let (druh, zoznam, od) = if priecinok {
            match index.obsah_priecinka(ziadost.zalozka, id, ziadost.zoradenie) {
                Some((d, s)) if !s.is_empty() => (d, s, 0),
                _ => return Ok((o, None)),
            }
        } else {
            let Some(druh) = index.subor(id).map(|s| s.druh) else { return Ok((o, None)) };
            // zoznam na listovanie: súbory toho istého druhu v poradí na obrazovke
            let zoznam: Vec<u32> = index
                .subory_zoznamu(ziadost.zalozka, ziadost.priecinok, ziadost.zoradenie)
                .into_iter()
                .filter(|i| index.subor(*i).is_some_and(|s| s.druh == druh))
                .collect();
            let od = zoznam.iter().position(|i| *i == id).unwrap_or(0);
            (druh, if zoznam.is_empty() { vec![id] } else { zoznam }, od)
        };
        let (posledna, koniec) = match druh {
            Druh::Video => {
                let (o2, koniec) = self.video(o, vstup, odosli, v, ine, ziadost.miesto, zoznam[od])?;
                o = o2;
                (zoznam[od], koniec)
            }
            Druh::Fotka => self.fotky(&mut o, vstup, v, ine, ziadost.miesto, &zoznam, od, prehrat),
            Druh::Hudba => self.hudba(&mut o, vstup, odosli, v, ine, ziadost.miesto, &zoznam, od),
        };
        // zameranie na poslednú fotku či skladbu (v priečinku prehranom celý ostáva na priečinku)
        if !priecinok {
            self.s.zameraj(posledna);
        }
        self.posledny_klaves = Instant::now();
        self.dalsia_kontrola = Instant::now();
        self.zluc(Prekreslenie::Vsetko);
        Ok((o, koniec))
    }
}

/// Tlačidlo ovládača zo vstupu (tlačidlo CEC alebo kláves vstupného zariadenia).
fn tlacidlo(x: &Vstup) -> Option<Tlacidlo> {
    match x {
        Vstup::Tlacidlo(t) => Some(*t),
        Vstup::Klaves(k, _) => ovladac::z_klavesu(*k),
        _ => None,
    }
}

fn z_vysledku(obraz: Result<orchidea_tv::s3::Plagat, orchidea_tv::lyra::ChybaFotky>) -> UdalostFotky {
    match obraz {
        Ok(p) => UdalostFotky::Obraz(p),
        Err(c) => UdalostFotky::Chyba(c),
    }
}

/// Cesta položky obrazovky (súbor alebo priečinok) vzhľadom na koreň zariadenia.
fn cesta_polozky(index: &Index, id: u32) -> Option<&Path> {
    if id & BIT_PRIECINKA != 0 {
        index.priecinok(id).map(|p| p.cesta.as_path())
    } else {
        index.subor(id).map(|s| s.cesta.as_path())
    }
}

/// Otvorené priečinky záložky `z` vedúce k priečinku `id`: záložky druhu majú albumy sploštené (jeden krok),
/// Priečinky celú cestu od koreňa.
fn cesta_k_priecinku(index: &Index, z: Zalozka, id: u32) -> Vec<KrokCesty> {
    let krok = |i: u32| KrokCesty { id: i | BIT_PRIECINKA, nazov: index.priecinky[i as usize].nazov.clone() };
    let i = id & !BIT_PRIECINKA;
    if i == 0 || index.priecinky.get(i as usize).is_none() {
        return Vec::new();
    }
    if z != Zalozka::Priecinky {
        return vec![krok(i)];
    }
    let mut v = Vec::new();
    let mut p = Some(i);
    while let Some(x) = p.filter(|x| *x != 0) {
        v.push(krok(x));
        p = index.priecinky[x as usize].rodic;
    }
    v.reverse();
    v
}

/// Dôvod hlásenia do denníka (bez mien).
fn dovod(h: &Hlasenie) -> &'static str {
    match h {
        Hlasenie::NepodporovaneVideo(_) => "video krabička nevie",
        Hlasenie::NepodporovanyZvuk(_) => "zvuk krabička nevie",
        Hlasenie::Necitatelny => "súbor sa nedá prečítať",
        Hlasenie::ChybaPrehravania => "chyba prehrávania",
        Hlasenie::Privelky => "súbor je na pamäť priveľký",
        Hlasenie::Odpojene => "zariadenie odpojené",
        Hlasenie::Teplo => "teplo pri 4K",
        Hlasenie::StanicaNehra => "stanica sa nedá naladiť",
    }
}

/// **Relácia LÝRA – Moje médiá** nad Domovom: vlastná slučka (klávesy, výsledky vlákna práce, kontrola zariadení),
/// šetrič a zhasnutie ako ostatné relácie. Obrazovku vráti (po videu nanovo otvorenú); ostatné vstupy odloží do
/// `ine` pre Domov.
pub(super) fn relacia_lyry(
    mut o: Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    v: &Vzhlad,
    ine: &mut Vec<Vstup>,
) -> Result<(Obrazovka, KoniecRelacie), String> {
    o.meno = MENO;
    let zaciatok = Instant::now();
    let mut l = match Lyra::otvor(st, v, o.mierka) {
        Ok(l) => l,
        Err(e) => {
            println!("TV {MENO}: neotvorená – vlákno práce sa nespustilo ({})", e.kind());
            return Ok((o, KoniecRelacie::Zatvorena));
        }
    };
    l.prve_vysledky();
    l.prenes(&mut o, v);
    println!(
        "TV {MENO}: otvorené ({} ms, zariadení {})",
        zaciatok.elapsed().as_millis(),
        l.miesta.iter().filter(|m| m.zariadenie.is_some()).count()
    );
    let koniec = loop {
        for _ in l.vysledky() {}
        l.obsluz();
        let svieti = o.obraz() == StavObrazu::Zapnuty;
        if svieti {
            l.prenes(&mut o, v);
        }
        let prijate = if svieti {
            prijmi_do(vstup, l.cakanie())
        } else {
            prijmi(vstup).map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        match o.krok_obrazu(&prijate) {
            KrokObrazu::Spracuj => {}
            KrokObrazu::Nic => continue,
            KrokObrazu::Prebud => {
                l.zluc(Prekreslenie::Vsetko);
                l.prenes(&mut o, v);
                o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                l.dalsia_kontrola = Instant::now();
                continue;
            }
            KrokObrazu::Setric => {
                match setric_nad_relaciou(&mut o, st, v, vstup, MENO, false) {
                    KoniecSetrica::Prebud { klaves } => {
                        o.meno = MENO;
                        l.zluc(Prekreslenie::Vsetko);
                        l.prenes(&mut o, v);
                        o.zapni(klaves);
                        l.dalsia_kontrola = Instant::now();
                    }
                    KoniecSetrica::Zhasnuty => {}
                    KoniecSetrica::KoniecVstupu => break KoniecRelacie::KoniecVstupu,
                }
                continue;
            }
            KrokObrazu::Zhasni(z) => {
                zhasni_relaciu(&mut o, z, MENO);
                continue;
            }
        }
        let akcia = match prijate {
            Err(mpsc::RecvTimeoutError::Timeout) => {
                l.cas();
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => {
                break KoniecRelacie::KoniecVstupu;
            }
            // vybavené vyššie (`krok_obrazu`)
            Ok(Vstup::Obraz(_) | Vstup::Setric) => continue,
            Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..))) => {
                if je_domov(&x) {
                    break KoniecRelacie::Domov;
                }
                l.klaves(&x)
            }
            Ok(x) => {
                ine.push(x);
                continue;
            }
        };
        match akcia {
            None => {}
            Some(Akcia::Zavriet) => break KoniecRelacie::Zatvorena,
            Some(Akcia::Otvor { ziadost, id, prehrat }) => {
                match l.otvor_polozku(o, vstup, odosli, v, ine, ziadost, id, prehrat) {
                    Ok((o2, None)) => o = o2,
                    Ok((o2, Some(k))) => {
                        o = o2;
                        break k;
                    }
                    Err(e) => {
                        l.zapamataj();
                        return Err(e);
                    }
                }
            }
        }
    };
    l.zapamataj();
    println!("TV {MENO}: zatvorené po {} s", zaciatok.elapsed().as_secs());
    Ok((o, koniec))
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lyra-relacia-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Sonda videa: prípona, ktorú prehrávač neotvorí, a súbor, ktorý nie je kontajner, dajú hlásenie pre človeka
    /// (nie ticho); súbor, ktorý nie je, „nedá sa prečítať“.
    #[test]
    fn h424_sonda_videa_hlasi_co_krabicka_nevie() {
        let d = docasny("sonda");
        std::fs::write(d.join("stare.AVI"), b"RIFF....AVI LIST").unwrap();
        std::fs::write(d.join("zle.mkv"), b"toto nie je video").unwrap();
        let avi = sonda_videa(&d.join("stare.AVI")).err();
        assert_eq!(avi, Some(Hlasenie::NepodporovaneVideo(Some("AVI".into()))));
        let zle = sonda_videa(&d.join("zle.mkv")).err();
        assert_eq!(zle, Some(Hlasenie::NepodporovaneVideo(Some("MKV".into()))));
        assert_eq!(sonda_videa(&d.join("nie-je.mp4")).err(), Some(Hlasenie::Necitatelny));
        // každé hlásenie má dôvod do denníka bez mien
        for h in [avi.unwrap(), zle.unwrap(), Hlasenie::Necitatelny, Hlasenie::Teplo, Hlasenie::Privelky] {
            assert!(!dovod(&h).is_empty() && !dovod(&h).contains("stare"));
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Úloha prehrávača pre miestny súbor: adresa `subor:`, bez servera, titulky zo súboru vedľa videa zapnuté.
    #[test]
    fn h424_uloha_miestneho_suboru() {
        let d = docasny("uloha");
        std::fs::write(d.join("Výlet.mkv"), b"x").unwrap();
        std::fs::write(d.join("Výlet.sk.srt"), b"1\n00:00:01,000 --> 00:00:02,000\nAhoj\n").unwrap();
        let cesta = d.join("Výlet.mkv");
        let vedla = titulky::najdi(&cesta, orchidea_tv::texty::Jazyk::Sk);
        let adresa = lyra_prud::subor::adresa_suboru(&cesta).unwrap();
        let u = uloha_suboru(adresa, "Výlet", Some(600_000), Some(120_000), titulky::stopy(&vedla));
        assert!(u.bez_servera && !u.hls && !u.dalsi_diel);
        assert_eq!((u.dlzka_ms, u.pokracovat_ms), (Some(600_000), Some(120_000)));
        assert_eq!(lyra_prud::subor::cesta_z_adresy(&u.adresa).as_deref(), Some(cesta.as_path()));
        assert_eq!(u.popis.titulky.len(), 1);
        assert!(u.popis.titulky[0].vybrana && u.popis.titulky[0].jazyk.as_deref() == Some("sk"));
        // úloha prejde zápisom pre prehrávač a výpis do denníka neukáže meno ani cestu
        let mut riadky = Vec::new();
        u.zapis(&mut riadky).unwrap();
        assert!(lyra_prud::UlohaS3::citaj(&mut std::io::Cursor::new(riadky)).is_ok());
        let vypis = format!("{u:?}");
        assert!(!vypis.contains("Výlet") && !vypis.contains("lyra-relacia"), "{vypis}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Cesta k priečinku: záložky druhu majú albumy sploštené, Priečinky celú cestu.
    #[test]
    fn h424_cesta_k_priecinku_a_polozky() {
        let d = docasny("cesta");
        for s in ["Dovolenka/Den 1/a.jpg", "Dovolenka/b.jpg", "c.jpg"] {
            let p = d.join(s);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let ix = zdroje::prehladaj(&d, &zdroje::CastPrehladu::cele(), &AtomicBool::new(false));
        let den = ix.priecinok_podla(|c| c == Path::new("Dovolenka/Den 1")).unwrap();
        let mena = |z| cesta_k_priecinku(&ix, z, den).into_iter().map(|k| k.nazov).collect::<Vec<_>>();
        assert_eq!(mena(Zalozka::Fotky), ["Den 1"]);
        assert_eq!(mena(Zalozka::Priecinky), ["Dovolenka", "Den 1"]);
        assert!(cesta_k_priecinku(&ix, Zalozka::Priecinky, BIT_PRIECINKA).is_empty(), "koreň");
        assert!(cesta_k_priecinku(&ix, Zalozka::Fotky, 999 | BIT_PRIECINKA).is_empty(), "neznámy");
        // cesta položky: priečinok aj súbor; kroky cesty majú identifikátor priečinka obrazovky
        assert_eq!(cesta_polozky(&ix, den), Some(Path::new("Dovolenka/Den 1")));
        let c = ix.subor_podla(|c| c == Path::new("c.jpg")).unwrap();
        assert_eq!(cesta_polozky(&ix, c), Some(Path::new("c.jpg")));
        assert!(cesta_k_priecinku(&ix, Zalozka::Priecinky, den).iter().all(|k| k.id & BIT_PRIECINKA != 0));
        let _ = std::fs::remove_dir_all(&d);
    }
}
