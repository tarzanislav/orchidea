//! **I4 – IPTV v procese `klic --tv`** (vlákno F, pokyn A #27 7433232613, 5. 12. 2026).
//!
//! Hostiteľ obrazoviek IPTV od C (`orchidea_tv::iptv`: pridanie zdroja, zoznam staníc) nad klientom `lyra-iptv`
//! od A (I1) a prehrávačom živého prúdu od D (I2, `klic --prehraj --prud`, úloha `UlohaPrudu` na vstupe).
//!
//! ```text
//! Živá TV ──▶ RelaciaIptv (obrazovky C) ──▶ vlákno IPTV ──▶ lyra_iptv::Klient ──▶ M3U / Xtream
//!                                             │
//!                                             ├─▶ karta IPTV/ (R429: dva sloty, CRC-32): zdroje, stav
//!                                             └─▶ UlohaPrudu ──▶ klic --prehraj --prud (D)
//! ```
//!
//! - **Uloženie (R429):** priečinok `IPTV/` na oddiele karty, záznamy `zdroje` a `stav` po dvoch slotoch
//!   s poradovým číslom a CRC-32 (`s3::zapis_slot`) – po výpadku ostane starý alebo nový obsah.
//! - **Stav (obľúbené, posledná stanica) sa zapíše až pri odchode z IPTV** (návrh A) – menej zápisov na kartu.
//! - **Heslá a adresy nikdy do záznamu:** do záznamu ide len druh chyby a počty; `ZadanyZdroj`, `Zdroj`,
//!   `TajnaAdresa` aj `UlohaPrudu` ich v `Debug` skryjú.
//! - **Chladne:** žiadne dopytovanie na pozadí – vlákno pracuje len na príkaz. **H59:** spojenia z bazéna procesu
//!   (`orchidea_siet::bazen`) – účet, kategórie, stanice, VOD a krátky program na ten istý server bez nového TCP
//!   a výmeny TLS; riadky „IPTV: … staníc …“, „IPTV: VOD – …“ a „IPTV: program – …“ končia
//!   „spojenia nové X, znova Y“ (len čísla).
//! - **Teraz/ďalej a logá** len pre viditeľné stanice, každé raz (obrazovka C si ich pýta): Xtream krátky program
//!   (`get_short_epg`) po staniciach, M3U program XMLTV prúdom raz na okno ±hodiny (`FiltrProgramu::okolo`) a v pamäti
//!   vlákna; logo stiahnuté a zmenšené (`plagat_z_bajtov`, PNG/JPEG).
//! - **VOD (Xtream filmy a seriály, obrazovky C `KniznicaVod`, `DetailVod`):** kategórie, položky kategórie (v pamäti
//!   vlákna – hľadanie v celom zozname druhu), plagáty viditeľných položiek, detail filmu alebo seriálu (sezóny,
//!   diely). Film a diel hrá prehrávač S3 (`klic --prehraj --s3`) s úlohou bez servera (D #27 7437586592): priama
//!   adresa, názov, dĺžka z detailu. Pozreté: štart a koniec s percentami z dĺžky (`pozrete::nahlas`, titul podľa
//!   `tmdb` filmu alebo seriálu, sezóny a dielu); bez `tmdb` alebo dĺžky sa nehlási.
//! - Mená prekladá systémový prekladač (`/etc/resolv.conf`, ktorý pripraví KLÍČ) – ako klient S3; H52: cez
//!   spoločnú pamäť prekladov procesu (posledná známa adresa po dočasnom zlyhaní servera DNS), v zázname
//!   „DNS dočasne“ alebo „DNS trvalo“.
//! - **H42:** plagáty VOD (mriežka, detail) v procese TV sťahuje spoločná služba plagátov ([`crate::plagaty`] –
//!   priorita viditeľných, súbežne, pamäť RAM a karta); relácia posiela celý zoznam mriežky len pri zmene.
//! - **H45:** logá staníc tiež cez službu plagátov (druh `Logo` – obdĺžnik riadka C, alfa ostane): relácia pošle
//!   celý zoznam (viditeľné, potom strana pod a nad) len pri zmene; `PrikazIptv::Loga` vybaví **predsieň** vlákna
//!   ([`spusti_vlakno`]) hneď, bez čakania za programom a VOD vo vlákne IPTV – a program na logá nečaká.

use std::collections::HashMap;
use std::io;
use std::sync::mpsc::{Receiver, Sender};

use lyra_iptv::{Chyba, KlucStanice, StavIptv, UlozenieZdrojov, Zaznam, Zdroj, ZoznamIptv, ZoznamZdrojov};
use orchidea_tv::iptv::{ChybaZdroja, SkupinaZoznamu, StanicaZoznamu, UdajeStanic, ZadanyZdroj};

pub use crate::iptv_menovka::menovka_na_tv;
use crate::s3::{MiestoS3, OddielKarty, Otvorene, citaj_slot, zapis_slot, zmaz_slot};

/// Priečinok IPTV na oddiele karty (vedľa `S3/` a `DOMOV/`).
pub const PRIECINOK_IPTV: &str = "IPTV";
/// Najdlhšia menovka zdroja odvodená z adresy (keď ju vlastník nezadal).
const NAJDLHSIA_MENOVKA: usize = 40;
/// Najväčšie logo stanice (bajty).
const NAJVIAC_BAJTOV_LOGA: usize = 1 << 20;
/// Stanice zdroja v pamäti vlákna platia pri opätovnom otvorení Živej TV (chladne – zoznam M3U môže mať MB).
const PLATNOST_STANIC: std::time::Duration = std::time::Duration::from_secs(30 * 60);
/// Číslo stanice z ovládača: po tejto pauze bez ďalšej číslice sa stanica vyberie. **14. 12.:** 2,5 s (vlastník
/// 13. 12.: pri dvojmiestnom čísle 1,5 s nestačí – 19:32 dvakrát „15“ → stanica 1, potom 5); jednoznačné číslo
/// sa vyberie hneď ako doteraz (H171).
const PAUZA_CISLA: std::time::Duration = std::time::Duration::from_millis(2500);
/// H120 (bod 23): ako dlho ostane hlásenie „číslo nie je v zozname“ (v zozname staníc aj nad obrazom).
const HLASENIE_CISLA: std::time::Duration = std::time::Duration::from_millis(2000);
/// **H171:** ako dlho ostane hlásenie „stanica nedostupná (server odmietol)“ v zozname staníc.
const HLASENIE_STANICE: std::time::Duration = std::time::Duration::from_secs(4);
/// **H418:** hlásenie o obsadenom účte IPTV je dlhšie – človek si ho musí stihnúť prečítať.
const HLASENIE_UCTU: std::time::Duration = std::time::Duration::from_secs(12);
/// Najviac číslic čísla stanice (po štvrtej sa vyberie hneď).
const NAJVIAC_CISLIC: u8 = 4;
/// Najviac výsledkov hľadania VOD (mriežka ich viac neukáže).
const NAJVIAC_VYSLEDKOV_VOD: usize = 200;
/// Najväčší plagát VOD (bajty).
const NAJVIAC_BAJTOV_PLAGATU: usize = 2 << 20;
/// Šírka loga v bodoch 1920 × 1080 (riadok zoznamu C má logo 16 : 9 výšky riadka; zmenší sa ešte pri kreslení).
const SIRKA_LOGA: f32 = 200.0;

/// Miesto nastavení IPTV na karte – H76: `ORCHIDEA/NASTAVENIA/IPTV/` na 2. oddiele ([`crate::nastavenia_oddiel`]).
#[derive(Debug, Clone)]
pub struct MiestoIptv(pub OddielKarty);

impl MiestoS3 for MiestoIptv {
    fn otvor(&self) -> io::Result<Otvorene> {
        crate::nastavenia_oddiel::otvor(&self.0, PRIECINOK_IPTV)
    }

    /// H82: pamäť staníc na 2. oddiele `ORCHIDEA/PAMAT/IPTV/`, bez neho vedľa nastavení.
    fn otvor_pamat(&self) -> io::Result<Otvorene> {
        if self.0.ma_datovy() { self.0.otvor_na_datovom(PRIECINOK_PAMATE_IPTV) } else { self.otvor() }
    }
}

/// `UlozenieZdrojov` (A, I1) nad dvoma slotmi R429 – karta sa pripojí len na čas jedného čítania alebo zápisu.
#[derive(Debug, Clone)]
pub struct UlozenieIptv<M>(pub M);

impl<M: MiestoS3> UlozenieZdrojov for UlozenieIptv<M> {
    fn citaj(&mut self, z: Zaznam) -> io::Result<Option<Vec<u8>>> {
        let o = self.0.otvor()?;
        citaj_slot(o.priecinok(), z.meno())
    }

    fn zapis(&mut self, z: Zaznam, udaje: &[u8]) -> io::Result<()> {
        let o = self.0.otvor()?;
        zapis_slot(o.priecinok(), z.meno(), udaje).map(|_| ())
    }

    fn zmaz(&mut self, z: Zaznam) -> io::Result<()> {
        let o = self.0.otvor()?;
        zmaz_slot(o.priecinok(), z.meno())
    }
}

/// Zadanie z obrazovky C → menovka a zdroj. Adresa M3U tvaru Xtream (`get.php?username=…`) sa uloží ako Xtream
/// (kategórie a program navyše). Prázdna menovka = server z adresy (bez prihlasovacích údajov).
pub fn zdroj_zo_zadania(z: &ZadanyZdroj) -> Result<(String, Zdroj), ChybaZdroja> {
    let (zdroj, nazov) = match z {
        ZadanyZdroj::M3u { adresa, nazov } => {
            let zdroj = match Zdroj::xtream_z_adresy(adresa) {
                Some(x) => x,
                None => Zdroj::m3u(adresa, None).map_err(|_| ChybaZdroja::Adresa)?,
            };
            (zdroj, nazov)
        }
        ZadanyZdroj::Xtream { server, meno, heslo, nazov } => {
            let zdroj = Zdroj::xtream(server, meno, heslo).map_err(|e| match e {
                // meno alebo heslo prázdne či pridlhé → krok mena
                Chyba::Nastavenia(t) if t.contains("meno") || t.contains("heslo") => ChybaZdroja::Prihlasenie,
                _ => ChybaZdroja::Adresa,
            })?;
            (zdroj, nazov)
        }
    };
    let menovka = match nazov.trim() {
        "" => menovka_z_adresy(&zdroj),
        n => n.to_string(),
    };
    Ok((menovka, zdroj))
}

/// Server z adresy zdroja (bez schémy, prihlasovacích údajov a cesty), najviac [`NAJDLHSIA_MENOVKA`] znakov.
pub(crate) fn menovka_z_adresy(z: &Zdroj) -> String {
    let t = z.na_zobrazenie();
    let adresa = t.split_once(' ').map_or(t.as_str(), |(_, a)| a);
    let bez_schemy = adresa.split_once("://").map_or(adresa, |(_, a)| a);
    let server = bez_schemy.split(['/', '?', '#']).next().unwrap_or_default();
    let server = server.rsplit_once('@').map_or(server, |(_, s)| s);
    let m: String = server.chars().take(NAJDLHSIA_MENOVKA).collect();
    if m.is_empty() { "IPTV".into() } else { m }
}

/// Chyba klienta → krok obrazovky pridania zdroja, na ktorý sa vráti.
pub fn chyba_zdroja(e: &Chyba) -> ChybaZdroja {
    match e {
        Chyba::Prihlasenie(_) | Chyba::Stav(401 | 403) => ChybaZdroja::Prihlasenie,
        Chyba::Odpoved(_) | Chyba::Limit(_) | Chyba::Xml { .. } | Chyba::Ulozenie(_) => ChybaZdroja::Zoznam,
        _ => ChybaZdroja::Adresa,
    }
}

/// Chyba klienta → druh obrazovky chyby IPTV (C 77331f3).
pub fn druh_chyby_iptv(e: &Chyba) -> orchidea_tv::iptv::DruhChybyIptv {
    use orchidea_tv::iptv::DruhChybyIptv as D;
    match e {
        Chyba::Prihlasenie(_) | Chyba::Stav(401 | 403) => D::Prihlasenie,
        Chyba::Odpoved(_) | Chyba::Limit(_) | Chyba::Xml { .. } => D::Zoznam,
        _ => D::Siet,
    }
}

/// Druh chyby do záznamu – nikdy text (môže niesť adresu).
pub fn druh_chyby(e: &Chyba) -> &'static str {
    match e {
        Chyba::Adresa(_) => "adresa",
        Chyba::Siet(t) => druh_siete(t),
        Chyba::Stav(_) => "stav HTTP",
        Chyba::Prihlasenie(_) => "prihlásenie",
        Chyba::Odpoved(_) => "odpoveď",
        Chyba::Limit(_) => "limit",
        Chyba::Xml { .. } => "XML",
        Chyba::Nastavenia(_) => "nastavenia",
        Chyba::Ulozenie(_) => "karta",
    }
}

/// Rok z dátumu Xtream (`2019-05-01`, `2019`) – prvé štyri číslice.
fn rok_z_datumu(d: Option<&str>) -> Option<u32> {
    let d = d?.trim();
    d.get(..4).filter(|r| r.bytes().all(|b| b.is_ascii_digit())).and_then(|r| r.parse().ok())
}

/// **H171:** číslo `n` (napísaných `pocet` číslic) už ďalšia číslica nezmení na iné číslo stanice zo zoznamu `cisla`
/// – žiadne číslo stanice nezačína číslicami `n` a nie je dlhšie (stanica 64 a nie 640–649, 6400–6499). Nula na
/// začiatku („03“) nie – počet číslic nesedí s číslom.
fn jednoznacne_cislo(cisla: &[u32], n: u32, pocet: u8) -> bool {
    let cifier = |x: u32| x.checked_ilog10().map_or(1, |l| l + 1);
    let predpona = |m: u32| {
        let mut x = m;
        while x > n {
            x /= 10;
        }
        x == n
    };
    n > 0 && cifier(n) == u32::from(pocet) && !cisla.iter().any(|&m| m > n && predpona(m))
}

/// Relácia programu → relácia pre obrazovku C.
fn relacia_zoznamu(r: &lyra_iptv::Relacia) -> orchidea_tv::iptv::RelaciaZoznamu {
    orchidea_tv::iptv::RelaciaZoznamu { nazov: r.nazov.clone(), od: r.zaciatok, koniec: r.koniec }
}

/// Teraz a ďalej z krátkeho programu (relácie v čase).
fn teraz_a_dalej(
    relacie: &[lyra_iptv::Relacia],
    teraz: i64,
) -> (Option<orchidea_tv::iptv::RelaciaZoznamu>, Option<orchidea_tv::iptv::RelaciaZoznamu>) {
    let mut r: Vec<&lyra_iptv::Relacia> = relacie.iter().collect();
    r.sort_by_key(|x| x.zaciatok);
    let t = r.iter().position(|x| x.bezi(teraz));
    let d = match t {
        Some(i) => r.get(i + 1),
        None => r.iter().find(|x| x.zaciatok > teraz),
    };
    (t.map(|i| relacia_zoznamu(r[i])), d.map(|x| relacia_zoznamu(x)))
}

/// Presný druh chyby siete z textu `lyra_iptv::Chyba::Siet` (texty `orchidea_siet` – DNS, spojenie, TLS) – ako pri S3
/// (H29), aby na skúške stačil jeden pokus. Do záznamu len druh, nikdy text (môže niesť meno servera).
fn druh_siete(t: &str) -> &'static str {
    let io = |t: &str| {
        let t = t.to_ascii_lowercase();
        if t.contains("refused") {
            "sieť – spojenie odmietnuté (port, server nebeží)"
        } else if t.contains("timed out") || t.contains("would block") {
            "sieť – čas vypršal"
        } else if t.contains("unreachable") {
            "sieť – sieť alebo server nedostupný"
        } else if t.contains("reset") || t.contains("broken pipe") || t.contains("aborted") {
            "sieť – server spojenie prerušil"
        } else {
            "sieť – spojenie zlyhalo"
        }
    };
    if t.contains("server DNS") {
        "DNS – krabička nemá server DNS (DHCP)"
    } else if t.contains("preklad zlyhal")
        || t.contains("neexistuje alebo nemá adresu")
        || t.contains("neplatné meno")
        || t.contains("lookup address")
        || t.contains("name resolution")
    {
        // H52: dočasne (server DNS neodpovedal) a trvalo (meno neexistuje) – ako pri S3; systémový prekladač
        // (`ToSocketAddrs`) predtým padol do „sieť – spojenie zlyhalo“
        if orchidea_siet::odolnost::trvaly_text(t) { crate::s3::DNS_TRVALO } else { crate::s3::DNS_DOCASNE }
    } else if t.contains("ešte neplatí") || t.contains("platnosť skončila") {
        "TLS – certifikát mimo platnosti (čas krabičky?)"
    } else if t.contains("nepatrí menu") {
        "TLS – certifikát nepatrí zadanému menu"
    } else if t.contains("autorit") {
        "TLS – certifikát nevydala známa autorita"
    } else if t.contains("server sa neoveril") {
        "TLS – server sa neoveril"
    } else if t.contains("server nepodporuje") {
        "TLS – server nepodporuje nič z ponuky"
    } else if t.contains("upozornenie TLS") || t.contains("protokol TLS") {
        "TLS – server ukončil výmenu"
    } else if t.contains("zabezpečené spojenie") {
        "TLS – presmerovanie z https:// na http:// odmietnuté"
    } else if t.contains("poškodená odpoveď") || t.contains("kódovanie") {
        "zlá odpoveď HTTP"
    } else if t.contains("presmerovaní") {
        "priveľa presmerovaní"
    } else if let Some(zvysok) = t.split_once("spojenie: ").map(|(_, z)| z) {
        io(zvysok)
    } else {
        io(t)
    }
}

/// Údaje obrazovky staníc (C) zo zoznamu A a stavu – adresy obrazovka nedostane.
/// `vod` = zdroj Xtream (záložky Živé · Filmy · Seriály, C 07aea24).
pub fn udaje_stanic(
    menovka: &str,
    z: &ZoznamIptv,
    stav: &StavIptv,
    historia: &[KlucStanice],
    vod: bool,
) -> UdajeStanic {
    let index: HashMap<_, usize> = z.stanice.iter().enumerate().map(|(i, s)| (&s.kluc, i)).collect();
    UdajeStanic {
        zdroj: menovka.to_string(),
        skupiny: z.skupiny.iter().map(|g| SkupinaZoznamu { meno: g.meno.clone(), pocet: g.pocet }).collect(),
        stanice: z
            .stanice
            .iter()
            .map(|s| StanicaZoznamu {
                cislo: s.cislo,
                meno: s.meno.clone(),
                skupina: s.skupina.clone(),
                logo: s.logo.is_some(),
                // C 52af06a: ikona archívu na karte – zdroj hlási archív (M3U catchup, Xtream tv_archive)
                archiv: s.archiv.is_some(),
            })
            .collect(),
        oblubene: stav.oblubene.iter().filter_map(|k| index.get(k).copied()).collect(),
        posledna: stav.posledna.as_ref().and_then(|k| index.get(k).copied()),
        // H202: obľúbené filmy a seriály doplní vlákno (podľa zdroja – `VlaknoIptv::nastav_stanice`)
        oblubene_vod: Vec::new(),
        // záložky Živé · Filmy · Seriály pri zdroji Xtream (C 07aea24)
        vod,
        // C 52af06a: voľba ľavého menu – jedna pre všetky naše aplikácie (karta DOMOV/MENU)
        menu_rozbalene: crate::s3::lave_menu_rozbalene(),
        // História Živej TV (C b5dc64f): posledné pozerané stanice otvoreného zdroja, najnovšia prvá
        historia: historia.iter().filter_map(|k| index.get(k).copied()).collect(),
    }
}

/// **H83:** skryté skupiny (H79 – zadanie z telefónu alebo PC, slot `IPTV/skryte`) preč zo zoznamu kategórií
/// obrazovky. Stanice a ich indexy ostávajú (obrazovka C, obľúbené, história, CH± a hľadanie ich adresujú pozíciou
/// v zozname hostiteľa) – zmizne len kategória. Mená sa porovnávajú bez ohľadu na veľkosť písmen a medzery okolo.
pub fn skry_skupiny(u: &mut UdajeStanic, skryte: &[String]) {
    if skryte.is_empty() {
        return;
    }
    let skryte: Vec<String> = skryte.iter().map(|s| s.trim().to_lowercase()).collect();
    u.skupiny.retain(|g| !skryte.contains(&g.meno.trim().to_lowercase()));
}

/// H83: skryté skupiny z textu slotu (mená po riadkoch, prázdne riadky preč).
fn skupiny_z_textu(b: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(b).lines().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

// ---------------------------------------------------------------------------------------------------------------
// Vlákno IPTV
// ---------------------------------------------------------------------------------------------------------------

/// Príkaz pre vlákno IPTV.
#[derive(Debug, Clone, PartialEq)]
pub enum PrikazIptv {
    /// načítať zdroje a stav z karty a stanice zdroja poslednej stanice (inak prvého)
    Otvor,
    /// C 52af06a: uložiť voľbu ľavého menu (ikony s názvami / len ikony) – spoločná pre všetky aplikácie
    LaveMenu(bool),
    /// overiť zdroj (stiahnuť stanice) a až potom uložiť
    Pridaj(ZadanyZdroj),
    /// hľadať v menách staníc (bez ohľadu na diakritiku)
    Hladaj(String),
    /// pridať (`true`) alebo odobrať obľúbenú stanicu (index v zozname)
    Oblubena(usize, bool),
    /// úloha prehrávača pre stanicu; stanica sa stane poslednou
    Prehraj(usize),
    /// **H418:** stanica (index) sa nespustila – pri zdroji Xtream overiť účet (`user_info`): ak sú všetky spojenia
    /// obsadené (`active_cons >= max_connections`), [`SpravaIptv::UcetObsadeny`]; vždy riadok `IPTV_UCET` do záznamu
    OverUcet(usize),
    /// H80: vlastník prepol jazyk zvuku stanice (index) – zapamätať (zapíše sa s ostatným stavom pri odchode)
    JazykZvuku(usize, String),
    /// odchod z IPTV – zapísať stav, ak sa zmenil
    Odchod,
    /// teraz a ďalej pre stanice (indexy) v čase `teraz` (s od 1970, UTC); H82: `viditelne` = stanice, ktoré
    /// sú teraz vidno – program sa sťahuje len pre ne (vypýtané mimo nich počkajú, kým budú vidno)
    Program { stanice: Vec<usize>, teraz: i64, viditelne: Vec<usize> },
    /// správa zdrojov: zoznam zdrojov z karty → `SpravaIptv::Zdroje` (obrazovka C b804e59)
    Zdroje,
    /// otvoriť stanice zvoleného zdroja (id)
    OtvorZdroj(String),
    /// odobrať zdroj (id) – z karty aj zo stavu
    OdoberZdroj(String),
    /// logá staníc (indexy, v poradí priority), obdĺžnik loga v pixeloch (H45: služba plagátov ho dodrží, starý
    /// spôsob zmenšuje na šírku)
    Loga { stanice: Vec<usize>, sirka: usize, vyska: usize },
    /// VOD: kategórie filmov a seriálov zdroja Xtream → `SpravaIptv::Vod`. H120: z pamäte RAM hneď (bez siete);
    /// z pamäte karty hneď a potom zo siete (zmena = znova); inak zo siete
    VodOtvor,
    /// H120: kategórie VOD vopred (po otvorení Živej TV) – len z pamäte RAM alebo karty, sieť nie
    VodPredcitaj,
    /// VOD: položky kategórie (`None` = všetky)
    VodPolozky(orchidea_tv::iptv::ZiadostVod),
    /// VOD: hľadanie v menách celého druhu
    VodHladaj(orchidea_tv::iptv::DruhVod, String),
    /// **H202:** titul pridaný (`true`) do Obľúbených filmov a seriálov alebo odobratý – hneď na kartu
    VodOblubeny(orchidea_tv::iptv::DruhVod, u64, bool),
    /// VOD: plagáty položiek, šírka výstupu v pixeloch; H58: `predcitanie` – ďalšie rady (C
    /// `predcitanie_plagatov`) s nižšou prioritou, len do pamäte služby plagátov
    VodPlagaty {
        polozky: Vec<(orchidea_tv::iptv::DruhVod, u64)>,
        sirka: usize,
        predcitanie: Vec<(orchidea_tv::iptv::DruhVod, u64)>,
    },
    /// VOD: detail filmu alebo seriálu
    VodDetail(orchidea_tv::iptv::DruhVod, u64),
    /// VOD: plagát otvoreného detailu
    VodPlagatDetailu { sirka: usize },
    /// VOD: úloha prehrávača pre otvorený film (`None`) alebo diel seriálu (id dielu)
    VodPrehraj(Option<String>),
    /// **H406:** pokus navyše (HLS) pri filme alebo dieli prehral – zapamätať pre server zdroja do konca behu;
    /// **H413:** zapamätaná cesta zlyhala – zabudnúť
    VodCesta(lyra_prud::s3::ZmenaCestyVod),
    /// H82 (vnútorný): výsledok obnovy staníc zo siete na pozadí, koniec hostiteľa
    #[doc(hidden)]
    Obnova(Obnova),
}

/// Správa z vlákna IPTV pre hostiteľa.
#[derive(Debug)]
pub enum SpravaIptv {
    /// žiadny zdroj – obrazovka pridania zdroja
    BezZdroja,
    /// stanice zdroja
    Stanice(Box<UdajeStanic>),
    /// stanice uloženého zdroja sa nenačítali – obrazovka chyby C (meno zdroja, nie adresa)
    ChybaStanic { druh: orchidea_tv::iptv::DruhChybyIptv, zdroj: String },
    /// pridanie zdroja zlyhalo – krok obrazovky
    ChybaZdroja(ChybaZdroja),
    /// výsledky hľadania (indexy staníc)
    Vysledky(Vec<usize>),
    /// úloha prehrávača (adresa skrytá v `Debug`)
    Uloha(Box<lyra_prud::UlohaPrudu>),
    /// teraz a ďalej stanice (oboje `None` = program nemá)
    Program {
        stanica: usize,
        teraz: Option<orchidea_tv::iptv::RelaciaZoznamu>,
        dalej: Option<orchidea_tv::iptv::RelaciaZoznamu>,
    },
    /// logo stanice
    Logo(usize, orchidea_tv::s3::Plagat),
    /// zdroje pre správu zdrojov (bez adries a hesiel)
    Zdroje(Vec<ZdrojVyberu>),
    /// VOD: kategórie (zdroj nie je Xtream alebo chyba → `VodChyba`)
    Vod(Box<orchidea_tv::iptv::UdajeVod>),
    /// VOD sa nedá otvoriť (zdroj M3U, sieť, prihlásenie)
    VodChyba(orchidea_tv::iptv::DruhChybyIptv),
    /// VOD: položky žiadosti, alebo `None` = chyba
    VodPolozky(orchidea_tv::iptv::ZiadostVod, Option<Vec<orchidea_tv::iptv::PolozkaVod>>),
    /// VOD: výsledky hľadania
    VodVysledky(orchidea_tv::iptv::DruhVod, Vec<orchidea_tv::iptv::PolozkaVod>),
    /// VOD: plagát položky
    VodPlagat(orchidea_tv::iptv::DruhVod, u64, orchidea_tv::s3::Plagat),
    /// VOD: detail (`None` = chyba)
    VodDetail(Option<Box<orchidea_tv::iptv::UdajeDetailuVod>>),
    /// VOD: plagát detailu
    VodPlagatDetailu(orchidea_tv::s3::Plagat),
    /// VOD: priama úloha prehrávača S3 bez servera (adresa skrytá v `Debug`), titul pre hlásenie pozretého a
    /// zapamätaná cesta servera zdroja (H406/H413 – hostiteľ ju uplatní a pri jej chybe skúsi priamu úlohu)
    UlohaVod(Box<lyra_prud::UlohaS3>, Option<crate::pozrete::Titul>, Option<lyra_prud::s3::PokusVod>),
    /// riadok do záznamu (bez adries a hesiel)
    Zaznam(String),
    /// **H418:** stanica (index) sa nespustila a účet Xtream má obsadené všetky spojenia (povolené: `najviac`)
    UcetObsadeny { stanica: usize, najviac: u32 },
}

/// **H418:** sú všetky spojenia účtu Xtream obsadené? Vráti povolený počet (`max_connections`), keď `active_cons`
/// je aspoň toľko; neuvedené alebo 0 (neobmedzene) = `None`.
pub fn ucet_obsadeny(aktivnych: Option<u32>, najviac: Option<u32>) -> Option<u32> {
    match (aktivnych, najviac) {
        (Some(a), Some(n)) if n > 0 && a >= n => Some(n),
        _ => None,
    }
}

/// **H418:** riadok účtu do záznamu – len počty spojení a stav účtu (slovo poskytovateľa, napr. `Active`),
/// nikdy meno, heslo ani adresa.
pub fn riadok_uctu(kedy: &str, u: &lyra_iptv::UcetXtream) -> String {
    let c = |x: Option<u32>| x.map_or("-".to_string(), |v| v.to_string());
    let stav: String =
        u.stav.as_deref().unwrap_or("-").chars().filter(|c| c.is_ascii_alphanumeric()).take(16).collect();
    format!(
        "IPTV_UCET {kedy} spojenia_aktivne={} spojenia_najviac={} stav={} obsadeny={} (H418)",
        c(u.aktivnych_spojeni),
        c(u.najviac_spojeni),
        if stav.is_empty() { "-" } else { &stav },
        if ucet_obsadeny(u.aktivnych_spojeni, u.najviac_spojeni).is_some() { "ano" } else { "nie" }
    )
}

/// Zdroj v správe zdrojov: id, menovka, druh, otvorený teraz – adresa ani heslo nie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZdrojVyberu {
    pub id: String,
    pub menovka: String,
    pub xtream: bool,
    pub aktivny: bool,
}

/// Klient pre jednu prácu (nový pri každom načítaní – overenie `https://` s aktuálnym časom).
pub type VytvorKlientaIptv = Box<dyn Fn() -> lyra_iptv::Klient + Send + Sync>;

/// Klient cez sieť: `https://` len s časom zo siete a zoznamom autorít (R435), inak len `http://`.
pub fn klient_siete() -> lyra_iptv::Klient {
    let overenie = crate::s3::cakaj_na_cas().map(|t| {
        let (o, _) = orchidea_siet::x509::Overenie::mozilla(t);
        Box::new(o) as Box<dyn orchidea_siet::tls::Overovac + Send + Sync>
    });
    lyra_iptv::Klient::cez_siet(overenie)
}

/// Spustí vlákno IPTV; správy idú cez `posli` (hostiteľ ich vloží do svojho jediného kanála).
#[cfg_attr(not(test), allow(dead_code))]
pub fn spusti_vlakno(
    u: Box<dyn UlozenieZdrojov + Send>,
    vytvor: VytvorKlientaIptv,
    posli: Box<dyn Fn(SpravaIptv) + Send>,
) -> io::Result<Sender<PrikazIptv>> {
    spusti_vlakno_so_sluzbou(u, None, vytvor, posli, crate::plagaty::sluzba().cloned())
}

/// H82: [`spusti_vlakno`] s pamäťou staníc na karte – Živá TV sa otvorí hneď zo zoznamu minulého otvorenia a zoznam
/// sa obnoví zo siete na pozadí.
pub fn spusti_vlakno_s_pamatou(
    u: Box<dyn UlozenieZdrojov + Send>,
    pamat: Box<dyn PamatStanic>,
    vytvor: VytvorKlientaIptv,
    posli: Box<dyn Fn(SpravaIptv) + Send>,
) -> io::Result<Sender<PrikazIptv>> {
    spusti_vlakno_so_sluzbou(u, Some(pamat), vytvor, posli, crate::plagaty::sluzba().cloned())
}

/// H45: adresy log staníc otvoreného zdroja (index = stanica) a generácia zoznamu – vlákno IPTV ich nastaví pri
/// nových staniciach, predsieň z nich robí žiadosti; logo starého zoznamu sa nedoručí.
type AdresyLog = std::sync::Arc<std::sync::Mutex<(u64, Vec<Option<String>>)>>;

fn adresy_log(a: &AdresyLog) -> std::sync::MutexGuard<'_, (u64, Vec<Option<String>>)> {
    a.lock().unwrap_or_else(|e| e.into_inner())
}

/// Skupina log v službe plagátov.
const SKUPINA_LOG: crate::plagaty::Skupina = "iptv-loga";

/// Vlákno IPTV; so službou plagátov (`plagaty`) aj **predsieň** (H45): vlákno, ktoré spí na kanáli príkazov, logá
/// vybaví hneď (žiadosti službe – len zámok a fronta) a ostatné príkazy podá vláknu IPTV. Logo tak nečaká za
/// programom ani VOD (Xtream krátky program je požiadavka na stanicu) a program nečaká za logami.
fn spusti_vlakno_so_sluzbou(
    u: Box<dyn UlozenieZdrojov + Send>,
    pamat: Option<Box<dyn PamatStanic>>,
    vytvor: VytvorKlientaIptv,
    posli: Box<dyn Fn(SpravaIptv) + Send>,
    plagaty: Option<crate::plagaty::Plagaty>,
) -> io::Result<Sender<PrikazIptv>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let vytvor: ZdielanyVytvor = std::sync::Arc::from(vytvor);
    // H42: plagáty VOD doručuje služba plagátov z vlastných vlákien – posielanie je spoločné
    let posli = std::sync::Arc::new(std::sync::Mutex::new(posli));
    let posli_plagatov = std::sync::Arc::clone(&posli);
    let dorucenie: crate::plagaty::Dorucenie = std::sync::Arc::new(move |kluc: &str, p| {
        let posli = posli_plagatov.lock().unwrap_or_else(|e| e.into_inner());
        match kluc_plagatu(kluc) {
            Some((druh, id)) => posli(SpravaIptv::VodPlagat(druh, id, p)),
            None => posli(SpravaIptv::VodPlagatDetailu(p)),
        }
    });
    // H45: logá – kľúč „generácia:stanica“, logo zoznamu, ktorý už neplatí, sa zahodí
    let adresy: AdresyLog = std::sync::Arc::default();
    let posli_log = std::sync::Arc::clone(&posli);
    let adresy_d = std::sync::Arc::clone(&adresy);
    let dorucenie_log: crate::plagaty::Dorucenie = std::sync::Arc::new(move |kluc: &str, p| {
        let Some((g, i)) = kluc.split_once(':').and_then(|(g, i)| Some((g.parse().ok()?, i.parse().ok()?)))
        else {
            return;
        };
        if adresy_log(&adresy_d).0 == g {
            (posli_log.lock().unwrap_or_else(|e| e.into_inner()))(SpravaIptv::Logo(i, p));
        }
    });
    // H82: krátky program – vlastní pracovníci (posielanie spoločné)
    let posli_epg = std::sync::Arc::clone(&posli);
    let epg = Epg::novy(
        std::sync::Arc::clone(&vytvor),
        std::sync::Arc::new(move |s| (posli_epg.lock().unwrap_or_else(|e| e.into_inner()))(s)),
    );
    let posli: Box<dyn Fn(SpravaIptv) + Send> =
        Box::new(move |s| (posli.lock().unwrap_or_else(|e| e.into_inner()))(s));
    let adresy_v = plagaty.is_some().then(|| std::sync::Arc::clone(&adresy));
    let ja = tx.clone();
    let epg_v = std::sync::Arc::clone(&epg);
    std::thread::Builder::new().name("iptv".into()).spawn(move || {
        let mut v = VlaknoIptv::nove(u, vytvor, posli, epg_v);
        v.dorucenie = Some(dorucenie);
        v.adresy_log = adresy_v;
        v.pamat = pamat;
        v.ja = Some(ja);
        v.slucka(&rx);
    })?;
    // predsieň (H45, H82): spí na kanáli hostiteľa; logá (so službou plagátov) a program vybaví hneď, ostatné podá
    // vláknu IPTV – vstup tak nikdy nečaká za sieťou. Koniec hostiteľa = koniec vlákna IPTV (to drží kanál sebe).
    let (tx_p, rx_p) = std::sync::mpsc::channel::<PrikazIptv>();
    std::thread::Builder::new().name("iptv-predsien".into()).spawn(move || {
        while let Ok(p) = rx_p.recv() {
            match (p, &plagaty) {
                (PrikazIptv::Loga { stanice, sirka, vyska }, Some(sl)) => {
                    loga_sluzbou(sl, &adresy, &dorucenie_log, &stanice, sirka, vyska)
                }
                (PrikazIptv::Program { stanice, teraz, viditelne }, _) => {
                    epg.ziadost(&stanice, viditelne, teraz)
                }
                (p, sl) => {
                    // odchod z IPTV: čakajúce logá zrušiť
                    if let (PrikazIptv::Odchod, Some(sl)) = (&p, sl) {
                        loga_sluzbou(sl, &adresy, &dorucenie_log, &[], 1, 1);
                    }
                    if tx.send(p).is_err() {
                        break;
                    }
                }
            }
        }
        let _ = tx.send(PrikazIptv::Obnova(Obnova::nova(KrokObnovy::Koniec)));
    })?;
    Ok(tx_p)
}

/// H45: logá staníc (v poradí priority) službe plagátov – nový zoznam nahradí starý (čo už netreba, sa zruší).
fn loga_sluzbou(
    sl: &crate::plagaty::Plagaty,
    adresy: &AdresyLog,
    dorucenie: &crate::plagaty::Dorucenie,
    stanice: &[usize],
    sirka: usize,
    vyska: usize,
) {
    let ziadosti = {
        let a = adresy_log(adresy);
        stanice
            .iter()
            .filter_map(|&i| {
                let adresa = a.1.get(i)?.clone()?;
                Some(crate::plagaty::Ziadost {
                    kluc: format!("{}:{i}", a.0),
                    adresy: vec![adresa],
                    sirka,
                    povolena: None,
                    titul: None,
                })
            })
            .collect()
    };
    // zámok adries pustený – doručenie z pamäte RAM ide hneď v tomto vlákne a zámok berie tiež
    sl.nastav_druh(
        SKUPINA_LOG,
        std::sync::Arc::clone(dorucenie),
        crate::plagaty::Druh::Logo { vyska },
        ziadosti,
    );
}

// ---------------------------------------------------------------------------------------------------------------
// H82: krátky program (teraz/ďalej) mimo vlákna IPTV – len viditeľné stanice, raz za 5 min, najviac 2 súbežne
// ---------------------------------------------------------------------------------------------------------------

/// H82: krátky program stanice platí v pamäti toľko – potom sa pri ďalšej žiadosti stiahne znova.
const PLATNOST_EPG: std::time::Duration = std::time::Duration::from_secs(5 * 60);
/// H82: najviac súbežných požiadaviek na krátky program (vlastník: chladne, server nezahltiť).
const EPG_SUBEZNE: usize = 2;
/// H82: koľko relácií krátkeho programu na stanicu (teraz, ďalej a rezerva na ďalšie minúty z pamäte).
const EPG_RELACII: u32 = 4;

/// H82: odkiaľ je program otvoreného zoznamu – Xtream (prihlásenie, `stream_id` podľa indexu) alebo M3U (XMLTV).
struct ZdrojEpg {
    /// generácia zoznamu staníc (indexy platia len pre ňu)
    generacia: u64,
    prihlasenie: Option<lyra_iptv::PrihlasenieXtream>,
    idy: Vec<Option<u64>>,
    /// M3U: zoznam (adresy XMLTV a EPG id staníc); `None` = program nie je (napr. zoznam len z pamäte karty)
    zoznam: Option<std::sync::Arc<ZoznamIptv>>,
}

/// Program M3U v pamäti: relácie okna a koniec okna (s od 1970).
type ProgramM3u = (std::sync::Arc<lyra_iptv::Program>, i64);

#[derive(Default)]
struct StavEpg {
    zdroj: Option<std::sync::Arc<ZdrojEpg>>,
    /// vypýtané obrazovkou, ešte bez odpovede (mimo viditeľných čakajú – stiahnu sa, až keď budú vidno)
    ziadane: std::collections::BTreeSet<usize>,
    /// viditeľné stanice v poradí obrazovky (priorita)
    viditelne: Vec<usize>,
    teraz: i64,
    /// stiahnuté relácie stanice a kedy
    hotove: HashMap<usize, (std::time::Instant, std::sync::Arc<Vec<lyra_iptv::Relacia>>)>,
    beziace: std::collections::BTreeSet<usize>,
    program_m3u: Option<ProgramM3u>,
    stahuje_m3u: bool,
    chyb: usize,
    koniec: bool,
}

/// Odpoveď na program: (stanica, teraz, ďalej).
type OdpovedEpg =
    (usize, Option<orchidea_tv::iptv::RelaciaZoznamu>, Option<orchidea_tv::iptv::RelaciaZoznamu>);

/// H82: služba krátkeho programu – dva pracovníci spia na `cv`, kým nie je viditeľná stanica bez programu.
struct Epg {
    stav: std::sync::Mutex<StavEpg>,
    cv: std::sync::Condvar,
    vytvor: ZdielanyVytvor,
    posli: ZdielanePosielanie,
}

/// Vytvorenie klienta zdieľané vláknami IPTV (obnova staníc, program).
type ZdielanyVytvor = std::sync::Arc<dyn Fn() -> lyra_iptv::Klient + Send + Sync>;
/// Posielanie správ hostiteľovi zdieľané vláknami IPTV.
type ZdielanePosielanie = std::sync::Arc<dyn Fn(SpravaIptv) + Send + Sync>;

impl Epg {
    fn novy(vytvor: ZdielanyVytvor, posli: ZdielanePosielanie) -> std::sync::Arc<Epg> {
        let e = std::sync::Arc::new(Epg {
            stav: std::sync::Mutex::new(StavEpg::default()),
            cv: std::sync::Condvar::new(),
            vytvor,
            posli,
        });
        for n in 1..=EPG_SUBEZNE {
            let e2 = std::sync::Arc::clone(&e);
            let _ = std::thread::Builder::new().name(format!("iptv-epg-{n}")).spawn(move || e2.pracovnik());
        }
        e
    }

    fn stav(&self) -> std::sync::MutexGuard<'_, StavEpg> {
        self.stav.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Nový zoznam staníc (alebo ten istý s inými adresami – `generacia` sa nemení): žiadosti a pamäť starej generácie preč.
    fn nastav_zdroj(&self, z: Option<ZdrojEpg>) {
        let mut s = self.stav();
        let rovnaka = matches!((&s.zdroj, &z), (Some(a), Some(b)) if a.generacia == b.generacia);
        if !rovnaka {
            s.ziadane.clear();
            s.hotove.clear();
            s.viditelne.clear();
            s.program_m3u = None;
        }
        s.zdroj = z.map(std::sync::Arc::new);
        drop(s);
        self.cv.notify_all();
    }

    fn skonci(&self) {
        self.stav().koniec = true;
        self.cv.notify_all();
    }

    /// Žiadosť obrazovky: `stanice` = nové bez programu, `viditelne` = čo je teraz vidno. Z pamäte (do 5 min, M3U
    /// okno) sa odpovie hneď, ostatné viditeľné stiahnu pracovníci.
    fn ziadost(&self, stanice: &[usize], viditelne: Vec<usize>, teraz: i64) {
        let mut odpovede: Vec<OdpovedEpg> = Vec::new();
        {
            let mut s = self.stav();
            s.teraz = teraz;
            s.viditelne = viditelne;
            let Some(zdroj) = s.zdroj.clone() else { return };
            for &i in stanice {
                if zdroj.prihlasenie.is_some() {
                    match (zdroj.idy.get(i).copied().flatten(), s.hotove.get(&i)) {
                        (None, _) => odpovede.push((i, None, None)),
                        (Some(_), Some((kedy, r))) if kedy.elapsed() < PLATNOST_EPG => {
                            let (t, d) = teraz_a_dalej(r, teraz);
                            odpovede.push((i, t, d));
                        }
                        _ => {
                            s.ziadane.insert(i);
                        }
                    }
                } else {
                    match &s.program_m3u {
                        Some((p, po)) if teraz + 3600 <= *po => {
                            odpovede.push(odpoved_m3u(&zdroj, p, i, teraz))
                        }
                        // zdroj programu nemá (zoznam M3U z pamäte karty: adresa programu príde s obnovou zo siete)
                        _ if zdroj.zoznam.as_ref().is_some_and(|z| z.program.is_empty()) => {
                            odpovede.push((i, None, None))
                        }
                        _ => {
                            s.ziadane.insert(i);
                        }
                    }
                }
            }
        }
        self.cv.notify_all();
        for (stanica, teraz, dalej) in odpovede {
            (self.posli)(SpravaIptv::Program { stanica, teraz, dalej });
        }
    }

    /// Ďalšia práca pracovníka: Xtream stanica (viditeľná, vypýtaná, nebeží) alebo program M3U.
    fn dalsia(s: &mut StavEpg) -> Option<(std::sync::Arc<ZdrojEpg>, Option<usize>, i64)> {
        let zdroj = s.zdroj.clone()?;
        let i = s.viditelne.iter().copied().find(|i| s.ziadane.contains(i) && !s.beziace.contains(i))?;
        if zdroj.prihlasenie.is_some() {
            s.beziace.insert(i);
            return Some((zdroj, Some(i), s.teraz));
        }
        if s.stahuje_m3u || zdroj.zoznam.is_none() {
            return None;
        }
        s.stahuje_m3u = true;
        Some((zdroj, None, s.teraz))
    }

    fn pracovnik(&self) {
        let mut klient: Option<lyra_iptv::Klient> = None;
        loop {
            let (zdroj, stanica, teraz) = {
                let mut s = self.stav();
                loop {
                    if s.koniec {
                        return;
                    }
                    if let Some(x) = Self::dalsia(&mut s) {
                        break x;
                    }
                    // nič na práci: riadok o chybách raz za dávku, klient preč (spojenia späť do bazéna)
                    let chyb = std::mem::take(&mut s.chyb);
                    if chyb > 0 {
                        drop(s);
                        (self.posli)(SpravaIptv::Zaznam(format!("IPTV: krátky program – {chyb} chýb")));
                        s = self.stav();
                        continue;
                    }
                    klient = None;
                    s = self.cv.wait(s).unwrap_or_else(|e| e.into_inner());
                }
            };
            let k = klient.get_or_insert_with(|| (self.vytvor)());
            match (stanica, &zdroj.prihlasenie) {
                (Some(i), Some(p)) => {
                    let id = zdroj.idy.get(i).copied().flatten().unwrap_or_default();
                    let (relacie, chyba) = match k.xtream_kratke_epg(p, id, Some(EPG_RELACII)) {
                        Ok(r) => (r, false),
                        Err(_) => (Vec::new(), true),
                    };
                    let relacie = std::sync::Arc::new(relacie);
                    let odpoved = {
                        let mut s = self.stav();
                        s.beziace.remove(&i);
                        if s.zdroj.as_ref().is_none_or(|z| z.generacia != zdroj.generacia) {
                            continue;
                        }
                        s.chyb += usize::from(chyba);
                        s.ziadane.remove(&i);
                        s.hotove.insert(i, (std::time::Instant::now(), std::sync::Arc::clone(&relacie)));
                        let (t, d) = teraz_a_dalej(&relacie, s.teraz);
                        (i, t, d)
                    };
                    (self.posli)(SpravaIptv::Program {
                        stanica: odpoved.0,
                        teraz: odpoved.1,
                        dalej: odpoved.2,
                    });
                }
                _ => self.program_m3u(k, &zdroj, teraz),
            }
        }
    }

    /// M3U: program XMLTV raz na okno ±hodiny (prúdom, len stanice zoznamu), potom odpovede všetkým vypýtaným
    /// viditeľným staniciam.
    fn program_m3u(&self, k: &mut lyra_iptv::Klient, zdroj: &ZdrojEpg, teraz: i64) {
        let (program, riadok) = match zdroj.zoznam.as_deref() {
            Some(z) => {
                let f = lyra_iptv::FiltrProgramu::okolo(teraz);
                let po = f.po;
                match k.program_zdroja(z, &f) {
                    Ok(p) => {
                        let r = format!(
                            "IPTV: program – {} relácií{}",
                            p.pocet_relacii(),
                            crate::doplnky::text_spojeni(k.spojenia())
                        );
                        ((std::sync::Arc::new(p), po), r)
                    }
                    // znova najskôr o pol hodiny (chladne – nie pri každom posune zoznamu)
                    Err(e) => (
                        (std::sync::Arc::new(lyra_iptv::Program::default()), teraz + 5400),
                        format!("IPTV: program – chyba ({})", druh_chyby(&e)),
                    ),
                }
            }
            None => ((std::sync::Arc::new(lyra_iptv::Program::default()), teraz + 5400), String::new()),
        };
        let odpovede: Vec<OdpovedEpg> = {
            let mut s = self.stav();
            s.stahuje_m3u = false;
            if s.zdroj.as_ref().is_none_or(|z| z.generacia != zdroj.generacia) {
                drop(s);
                self.cv.notify_all();
                return;
            }
            s.program_m3u = Some(program.clone());
            let teraz = s.teraz;
            let vidno: Vec<usize> = s.viditelne.iter().copied().filter(|i| s.ziadane.contains(i)).collect();
            for i in &vidno {
                s.ziadane.remove(i);
            }
            vidno.into_iter().map(|i| odpoved_m3u(zdroj, &program.0, i, teraz)).collect()
        };
        self.cv.notify_all();
        if !riadok.is_empty() {
            (self.posli)(SpravaIptv::Zaznam(riadok));
        }
        for (stanica, teraz, dalej) in odpovede {
            (self.posli)(SpravaIptv::Program { stanica, teraz, dalej });
        }
    }
}

/// Teraz a ďalej stanice M3U z programu XMLTV (podľa EPG id stanice).
fn odpoved_m3u(zdroj: &ZdrojEpg, p: &lyra_iptv::Program, i: usize, teraz: i64) -> OdpovedEpg {
    let id = zdroj.zoznam.as_ref().and_then(|z| z.stanice.get(i)).and_then(|s| s.epg_id.as_deref());
    match id {
        Some(id) => {
            let (t, d) = p.teraz_a_dalej(id, teraz);
            (i, t.map(relacia_zoznamu), d.map(relacia_zoznamu))
        }
        None => (i, None, None),
    }
}

/// H82: zdroj programu pre zoznam staníc; `zo_siete` = zoznam M3U má adresy programu (z pamäte karty nie – program
/// počká na obnovu zo siete).
fn zdroj_epg(
    generacia: u64,
    zdroj: &lyra_iptv::ZdrojIptv,
    z: &std::sync::Arc<ZoznamIptv>,
    zo_siete: bool,
) -> ZdrojEpg {
    let prihlasenie = zdroj.zdroj.prihlasenie();
    ZdrojEpg {
        generacia,
        idy: z
            .stanice
            .iter()
            .map(|s| s.kluc.stanica.strip_prefix('x').and_then(|x| x.parse().ok()))
            .collect(),
        zoznam: (prihlasenie.is_none() && zo_siete).then(|| std::sync::Arc::clone(z)),
        prihlasenie,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H82: pamäť staníc na karte (`ORCHIDEA/PAMAT/IPTV/`) – len to, čo treba na kreslenie, bez hesiel a adries prúdov
// ---------------------------------------------------------------------------------------------------------------

/// H82: priečinok pamäte IPTV na 2. oddiele karty (vedľa `PAMAT/PLAGATY/` – H60 a `PAMAT/S3/` – H71).
pub const PRIECINOK_PAMATE_IPTV: &str = "ORCHIDEA/PAMAT/IPTV";
/// H120: platnosť kategórií VOD zo siete v pamäti RAM (potom sa pri otvorení Filmov obnovia zo siete).
const PLATNOST_VOD: std::time::Duration = std::time::Duration::from_secs(6 * 3600);
/// H120: prvý riadok pamäte kategórií VOD na karte.
const ZNACKA_PAMATE_VOD: &str = "orchidea-iptv-vod v1";

/// H120: kľúč pamäte kategórií VOD zdroja (súbor `stanice-vod-<id>` vedľa pamäte staníc).
fn kluc_pamate_vod(zdroj: &str) -> String {
    format!("vod-{zdroj}")
}

/// **H131 (nález H129 d7):** zmaže pamäť staníc zdroja aj jeho kategórie VOD – obe, aj keď prvé zlyhá (predtým
/// `||` skratovalo a kategórie VOD odobratého zdroja ostali na karte); chyba = prvá z nich.
fn zmaz_pamat_zdroja(p: &mut dyn PamatStanic, id: &str) -> io::Result<()> {
    let stanice = p.zmaz(id);
    let vod = p.zmaz(&kluc_pamate_vod(id));
    stanice.and(vod)
}

/// **H131 (nález H129 d2):** prepísať pamäť staníc zoznamom zo siete? Nie, keď staníc výrazne ubudlo (pod
/// polovicu doterajších) – skrátený zoznam (telo bez close_notify, výpadok servera) by pamäť pokazil do ďalšej
/// obnovy; zoznam na obrazovke sa mení aj tak.
fn prepisat_pamat(predtym: Option<usize>, teraz: usize) -> bool {
    predtym.is_none_or(|p| teraz.saturating_mul(2) >= p)
}

/// **H135 (nález H134 d1):** čo s pamäťou staníc po obnove zo siete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PamatPoObnove {
    /// uložiť zoznam na kartu
    Ulozit,
    /// neprepísať – možno skrátený zoznam (telo bez close_notify a staníc ubudlo pod polovicu); zapamätať si ho
    /// ako kandidáta
    Odlozit,
    /// bez zmeny (rovnaký text ako pamäť)
    Nic,
}

/// **H135 (nález H134 d1):** rozhodnutie o pamäti staníc. Ochrana pred skráteným zoznamom (H131) len pri tele bez
/// close_notify (`mozno_skrateny`); riadne ukončené telo (close_notify, dĺžka tela) sa uloží aj pri veľkom úbytku –
/// skutočné zmenšenie balíka. Odložený zoznam sa uloží, keď príde rovnaký druhý raz po sebe (`opakovany`), aj keď
/// je už na obrazovke (predtým ostal na karte navždy starý väčší zoznam).
fn pamat_po_obnove(
    iny_text: bool,
    predtym: Option<usize>,
    teraz: usize,
    mozno_skrateny: bool,
    opakovany: bool,
) -> PamatPoObnove {
    if opakovany {
        PamatPoObnove::Ulozit
    } else if !iny_text {
        PamatPoObnove::Nic
    } else if !mozno_skrateny || prepisat_pamat(predtym, teraz) {
        PamatPoObnove::Ulozit
    } else {
        PamatPoObnove::Odlozit
    }
}

/// **H139 (nález H138 d2):** s koľkými stanicami porovnať zoznam po obnove – s pamäťou na karte (načítanou alebo
/// uloženou v tejto relácii), nie so zobrazeným zoznamom: ten môže byť už skrátený (prvé telo bez close_notify –
/// odložené), druhé skrátené telo s iným miestom odrezania by sa inak uložilo (karta 1200 → obrazovka 500 → 490).
fn pocet_pred_obnovou(v_pamati: Option<usize>, na_obrazovke: Option<usize>) -> Option<usize> {
    v_pamati.or(na_obrazovke)
}

/// H135: odtlačok textu pamäte (odložený zoznam – bez kópie celého textu v pamäti vlákna).
fn odtlacok_pamate(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// H120: kategórie VOD na kartu – značka, potom riadky `F|S<TAB>id<TAB>meno` (bez adries a hesiel; meno zdroja nie).
fn vod_na_text(u: &orchidea_tv::iptv::UdajeVod) -> String {
    let riadky = |d: char, v: &[orchidea_tv::iptv::KategoriaVod]| {
        v.iter().map(move |k| format!("{d}\t{}\t{}", pole(&k.id), pole(&k.meno))).collect::<Vec<_>>()
    };
    std::iter::once(ZNACKA_PAMATE_VOD.to_string())
        .chain(riadky('F', &u.kategorie_filmov))
        .chain(riadky('S', &u.kategorie_serialov))
        .collect::<Vec<_>>()
        .join("\n")
}

/// H120: kategórie VOD z karty (iná značka = nič; poškodené riadky sa vynechajú).
fn vod_z_pamate(b: &[u8]) -> Option<orchidea_tv::iptv::UdajeVod> {
    let t = std::str::from_utf8(b).ok()?;
    let mut r = t.lines();
    if r.next()? != ZNACKA_PAMATE_VOD {
        return None;
    }
    let mut u = orchidea_tv::iptv::UdajeVod::default();
    for l in r {
        let mut c = l.splitn(3, '\t');
        let (d, id, meno) = (c.next(), c.next(), c.next());
        let (Some(d), Some(id), Some(meno)) = (d, id, meno) else { continue };
        let k = orchidea_tv::iptv::KategoriaVod { id: id.to_string(), meno: meno.to_string() };
        match d {
            "F" => u.kategorie_filmov.push(k),
            "S" => u.kategorie_serialov.push(k),
            _ => {}
        }
    }
    Some(u)
}

/// Prvý riadok pamäte staníc (verzia formátu); za ním CRC-32 a dĺžka zvyšku.
const ZNACKA_PAMATE: &str = "orchidea-iptv-stanice v1";
/// Najväčšia pamäť staníc jedného zdroja (bajty) – väčší zoznam sa neuloží.
const NAJVIAC_PAMATE: usize = 16 << 20;

/// H82: pamäť staníc zdrojov (súbor na zdroj). Obsah: menovka, druh, prípona prúdu Xtream, skupiny, stanice (kľúč,
/// číslo, meno, skupina, logo, archív, EPG id) – **nikdy heslo ani adresa prúdu**.
pub trait PamatStanic: Send {
    fn citaj(&mut self, zdroj: &str) -> io::Result<Option<Vec<u8>>>;
    fn zapis(&mut self, zdroj: &str, udaje: &[u8]) -> io::Result<()>;
    fn zmaz(&mut self, zdroj: &str) -> io::Result<()>;
}

/// H82: pamäť staníc v priečinku [`MiestoS3::otvor_pamat`] (na krabičke `ORCHIDEA/PAMAT/IPTV/` na 2. oddiele).
#[derive(Debug, Clone)]
pub struct PamatNaKarte<M>(pub M);

/// Meno súboru pamäte zdroja (id zdroja `z1`, `z2` … – len bezpečné znaky).
fn subor_pamate(zdroj: &str) -> String {
    let id: String =
        zdroj.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(32).collect();
    format!("stanice-{id}")
}

impl<M: MiestoS3 + Send> PamatStanic for PamatNaKarte<M> {
    fn citaj(&mut self, zdroj: &str) -> io::Result<Option<Vec<u8>>> {
        let o = self.0.otvor_pamat()?;
        let cesta = o.priecinok().join(subor_pamate(zdroj));
        match std::fs::metadata(&cesta) {
            Ok(m) if m.len() > NAJVIAC_PAMATE as u64 => Ok(None),
            Ok(_) => std::fs::read(&cesta).map(Some),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn zapis(&mut self, zdroj: &str, udaje: &[u8]) -> io::Result<()> {
        let o = self.0.otvor_pamat()?;
        crate::nastavenia_oddiel::zapis_atomicky(o.priecinok(), &subor_pamate(zdroj), udaje)
    }

    fn zmaz(&mut self, zdroj: &str) -> io::Result<()> {
        let o = self.0.otvor_pamat()?;
        match std::fs::remove_file(o.priecinok().join(subor_pamate(zdroj))) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Text bez tabulátorov a koncov riadkov (pole pamäte).
fn pole(t: &str) -> String {
    t.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect()
}

/// H82: adresa loga sa do pamäte zapíše len bez prihlasovacích údajov zdroja (meno a heslo Xtream, `user@`,
/// parametre `username=`, `password=`, `token=`). Inak sa zapíše len to, že logo je (`*`).
fn logo_bez_tajomstiev(adresa: &str, zdroj: &Zdroj) -> bool {
    let a = adresa.to_ascii_lowercase();
    if ["username=", "password=", "token=", "pass=", "user="].iter().any(|p| a.contains(p)) {
        return false;
    }
    let autorita =
        adresa.split_once("://").map_or(adresa, |(_, z)| z).split(['/', '?', '#']).next().unwrap_or("");
    if autorita.contains('@') {
        return false;
    }
    match zdroj {
        Zdroj::Xtream { meno, heslo, .. } => {
            !(heslo.len() >= 3 && adresa.contains(heslo.as_str()))
                && !adresa.contains(&format!("/{meno}/"))
                && !adresa.contains(&format!("={meno}"))
        }
        Zdroj::M3u { adresa: zoznam, .. } => {
            // heslo z adresy zoznamu (`user:heslo@`, `password=`) – adresa loga ho nesmie mať
            let heslo = zoznam
                .split_once("://")
                .and_then(|(_, z)| z.split(['/', '?']).next()?.split_once('@'))
                .and_then(|(u, _)| u.split_once(':').map(|(_, h)| h.to_string()));
            heslo.is_none_or(|h| h.len() < 3 || !adresa.contains(h.as_str()))
        }
    }
}

/// H82: zoznam staníc → text pamäte (bez hlavičky s CRC). `pripona` = prípona prúdu Xtream (`ts`, `m3u8`).
fn pamat_na_text(zdroj: &lyra_iptv::ZdrojIptv, z: &ZoznamIptv, pripona: Option<&str>) -> String {
    let mut t = String::with_capacity(64 + z.stanice.len() * 96);
    let druh = if zdroj.zdroj.prihlasenie().is_some() { "x" } else { "m" };
    t.push_str(&format!("z\t{}\t{druh}\t{}\n", pole(&zdroj.menovka), pole(pripona.unwrap_or(""))));
    for g in &z.skupiny {
        t.push_str(&format!("g\t{}\t{}\t{}\n", pole(g.id.as_deref().unwrap_or("")), g.pocet, pole(&g.meno)));
    }
    for s in &z.stanice {
        let logo = match &s.logo {
            Some(a) if logo_bez_tajomstiev(a, &zdroj.zdroj) => pole(a),
            Some(_) => "*".into(),
            None => String::new(),
        };
        t.push_str(&format!(
            "s\t{}\t{}\t{logo}\t{}\t{}\t{}\t{}\n",
            pole(&s.kluc.stanica),
            s.cislo,
            u8::from(s.archiv.is_some()),
            pole(s.epg_id.as_deref().unwrap_or("")),
            pole(s.skupina.as_deref().unwrap_or("")),
            pole(&s.meno)
        ));
    }
    t
}

/// H82: text pamäte → súbor (značka, CRC-32 a dĺžka – poškodený súbor sa nepoužije).
fn pamat_na_subor(text: &str) -> Vec<u8> {
    let crc = orchidea_formaty::kontrola::crc32(text.as_bytes());
    format!("{ZNACKA_PAMATE} {crc:08x} {}\n{text}", text.len()).into_bytes()
}

/// H82: súbor pamäte → text (overená značka, dĺžka a CRC-32).
fn pamat_zo_suboru(b: &[u8]) -> Option<String> {
    let t = std::str::from_utf8(b).ok()?;
    let (hlavicka, text) = t.split_once('\n')?;
    let zvysok = hlavicka.strip_prefix(ZNACKA_PAMATE)?.trim();
    let (crc, dlzka) = zvysok.split_once(' ')?;
    let ok = dlzka.parse::<usize>().ok()? == text.len()
        && u32::from_str_radix(crc, 16).ok()? == orchidea_formaty::kontrola::crc32(text.as_bytes());
    ok.then(|| text.to_string())
}

/// H82: zoznam z pamäte – stanice bez adresy prúdu (prázdna; prehrá sa po doplnení zo siete alebo cez Xtream),
/// a prípona prúdu Xtream. `None` = iný zdroj alebo poškodený text.
fn zoznam_z_pamate(text: &str, zdroj: &lyra_iptv::ZdrojIptv) -> Option<(ZoznamIptv, Option<String>)> {
    let mut riadky = text.lines();
    let z: Vec<&str> = riadky.next()?.split('\t').collect();
    let druh = if zdroj.zdroj.prihlasenie().is_some() { "x" } else { "m" };
    if z.len() != 4 || z[0] != "z" || z[2] != druh {
        return None;
    }
    let pripona = (!z[3].is_empty()).then(|| z[3].to_string());
    let mut v = ZoznamIptv { zdroj: zdroj.id.clone(), ..ZoznamIptv::default() };
    for r in riadky {
        let p: Vec<&str> = r.split('\t').collect();
        match p.first() {
            Some(&"g") if p.len() == 4 => v.skupiny.push(lyra_iptv::Skupina {
                id: (!p[1].is_empty()).then(|| p[1].to_string()),
                meno: p[3].to_string(),
                pocet: p[2].parse().ok()?,
            }),
            Some(&"s") if p.len() == 8 => v.stanice.push(lyra_iptv::StanicaIptv {
                kluc: KlucStanice { zdroj: zdroj.id.clone(), stanica: p[1].to_string() },
                cislo: p[2].parse().ok()?,
                meno: p[7].to_string(),
                skupina: (!p[6].is_empty()).then(|| p[6].to_string()),
                // „*“ = logo je, adresa sa nezapísala (mala prihlasovacie údaje) – prázdna, doplní sa zo siete
                logo: match p[3] {
                    "" => None,
                    "*" => Some(String::new()),
                    a => Some(a.to_string()),
                },
                epg_id: (!p[5].is_empty()).then(|| p[5].to_string()),
                archiv: (p[4] == "1").then(lyra_iptv::Archiv::default),
                adresa: lyra_iptv::TajnaAdresa::nova(String::new()),
                user_agent: None,
                referer: None,
            }),
            _ => return None,
        }
    }
    Some((v, pripona))
}

/// H82: výsledok obnovy staníc zo siete (vlákno `iptv-obnova` → vlákno IPTV); obsah sa vyberie raz.
#[derive(Clone)]
pub struct Obnova(std::sync::Arc<std::sync::Mutex<Option<KrokObnovy>>>);

impl PartialEq for Obnova {
    fn eq(&self, o: &Obnova) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &o.0)
    }
}

impl std::fmt::Debug for Obnova {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Obnova")
    }
}

impl Obnova {
    fn nova(k: KrokObnovy) -> Obnova {
        Obnova(std::sync::Arc::new(std::sync::Mutex::new(Some(k))))
    }

    fn vezmi(&self) -> Option<KrokObnovy> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

/// Stanice zo siete a prípona prúdu Xtream.
type StaniceZoSiete = Result<(ZoznamIptv, Option<&'static str>), Chyba>;

/// Krok obnovy: kategórie (Xtream – kým sa sťahujú stanice) a celý zoznam.
enum KrokObnovy {
    Kategorie {
        generacia: u64,
        skupiny: Vec<lyra_iptv::Skupina>,
    },
    /// hostiteľ skončil (predsieň) – vlákno IPTV zapíše stav a skončí
    Koniec,
    Stanice {
        generacia: u64,
        zdroj: lyra_iptv::ZdrojIptv,
        vysledok: Box<StaniceZoSiete>,
        kategorie_ms: u64,
        stanice_ms: u64,
        spojenia: (usize, usize),
    },
    /// **H248 (nález H243 S1):** katalóg VOD „Všetky“ druhu zo siete (vlákno `iptv-vod`) – zdroj (id), čas,
    /// pokusov; iný zdroj medzitým = zahodiť
    Vod {
        zdroj: String,
        druh: orchidea_tv::iptv::DruhVod,
        vysledok: Result<KatalogVod, Chyba>,
        ms: u128,
        pokusov: u32,
        /// **H253:** posledný pokus – čas siete (ms, celá odpoveď) a veľkosť odpovede (bajty); zvyšok `ms` = rozbor
        siet: Option<(u128, usize)>,
    },
}

/// **H248:** celý katalóg druhu („Všetky“) zo siete.
enum KatalogVod {
    Filmy(Vec<lyra_iptv::FilmXtream>),
    Serialy(Vec<lyra_iptv::SerialXtream>),
}

/// H82: stanice zdroja zo siete s časmi (kategórie, stanice) – Xtream po krokoch, kategórie sa pošlú hneď.
fn obnov_stanice(
    k: &mut lyra_iptv::Klient,
    zdroj: &lyra_iptv::ZdrojIptv,
    kategorie: &dyn Fn(Vec<lyra_iptv::Skupina>),
) -> (StaniceZoSiete, u64, u64) {
    let t0 = std::time::Instant::now();
    let ms = |t: std::time::Instant| t.elapsed().as_millis() as u64;
    let Some(p) = zdroj.zdroj.prihlasenie() else {
        let r = k.stanice(zdroj).map(|z| (z, None));
        let t = ms(t0);
        return (r, t, t);
    };
    let kroky = (|| {
        let u = k.xtream_ucet(&p)?;
        let kat = k.xtream_kategorie(&p, lyra_iptv::DruhObsahu::Zive)?;
        Ok::<_, Chyba>((u, kat))
    })();
    let kategorie_ms = ms(t0);
    let (u, kat) = match kroky {
        Ok(x) => x,
        Err(e) => return (Err(e), kategorie_ms, kategorie_ms),
    };
    kategorie(
        kat.iter()
            .map(|x| lyra_iptv::Skupina { id: Some(x.id.clone()), meno: x.meno.clone(), pocet: 0 })
            .collect(),
    );
    let t1 = std::time::Instant::now();
    let r = k.xtream_zive(&p, None).map(|s| {
        let pripona = u.pripona();
        (ZoznamIptv::z_xtream(&zdroj.id, &p, pripona, &kat, &s), Some(pripona))
    });
    (r, kategorie_ms, kategorie_ms + ms(t1))
}

struct VlaknoIptv {
    u: Box<dyn UlozenieZdrojov + Send>,
    vytvor: ZdielanyVytvor,
    posli: Box<dyn Fn(SpravaIptv) + Send>,
    zdroje: ZoznamZdrojov,
    stav: StavIptv,
    /// stav zmenený od posledného zápisu
    zmeneny: bool,
    /// stanice otvoreného zdroja (H82: zdieľané so službou programu)
    zoznam: Option<std::sync::Arc<ZoznamIptv>>,
    /// otvorený zdroj (prihlásenie Xtream pre krátky program)
    zdroj: Option<lyra_iptv::ZdrojIptv>,
    /// kedy sa stanice otvoreného zdroja stiahli
    nacitane: Option<std::time::Instant>,
    /// VOD otvoreného zdroja (zoznamy kategórií, otvorený detail)
    vod: Vod,
    /// H42: doručenie plagátov zo služby plagátov (`None` = skúšky – sťahuje vlákno po jednom)
    dorucenie: Option<crate::plagaty::Dorucenie>,
    /// H45: adresy log pre predsieň (služba plagátov), `None` = logá po starom
    adresy_log: Option<AdresyLog>,
    /// História Živej TV: posledné pozerané stanice (najnovšia prvá, najviac [`NAJVIAC_HISTORIE`]) a či sa zmenila
    historia: Vec<KlucStanice>,
    zmenena_historia: bool,
    /// **H202:** obľúbené filmy a seriály (zdroj, druh, id v poradí pridania) a či sa zmenili od zápisu na kartu
    oblubene_vod: Vec<(String, orchidea_tv::iptv::DruhVod, u64)>,
    zmenene_oblubene_vod: bool,
    /// H80: zapamätaný jazyk zvuku staníc z karty a či sa zmenil. **H193:** už sa nepoužíva ani nepribúda – pri
    /// načítaní sa zahodí (na karte ostane prázdny zoznam)
    jazyky_zvuku: Vec<(KlucStanice, String)>,
    zmenene_jazyky: bool,
    /// **H193 (vlastník 10. 12. 19:46: „IPTV si pamätá jazyk zvuku natrvalo“):** ručne zvolený jazyk zvuku platí len
    /// pre práve pozeranú stanicu do jej prepnutia (aj pri jej opätovnom otvorení prehrávačom); iná stanica =
    /// inteligentný výber (poradie jazykov Domova CZ → SK → EN → pôvodný)
    jazyk_pozeranej: Option<(KlucStanice, String)>,
    /// H82: služba krátkeho programu (pracovníci mimo tohto vlákna)
    epg: std::sync::Arc<Epg>,
    /// H82: pamäť staníc na karte (`None` = bez pamäte)
    pamat: Option<Box<dyn PamatStanic>>,
    /// H82: príkazy sebe (výsledok obnovy zo siete z vlákna `iptv-obnova`)
    ja: Option<Sender<PrikazIptv>>,
    /// **H248 (nález H243 S1):** katalóg „Všetky“ druhu sa sťahuje vo vlákne `iptv-vod` – žiadosti obrazovky, ktoré
    /// naň čakajú (vlákno IPTV medzitým vybavuje ďalšie príkazy – stanica má prednosť)
    vod_na_pozadi: Vec<(orchidea_tv::iptv::DruhVod, Vec<orchidea_tv::iptv::ZiadostVod>)>,
    /// H82: generácia zoznamu staníc (indexy programu) a obnovy zo siete (starší výsledok sa zahodí)
    generacia: u64,
    obnova_gen: u64,
    obnovuje: bool,
    /// H82: zoznam je z pamäte karty (adresy prúdov ešte nie sú) / na obrazovke sú len kategórie
    z_pamate: bool,
    len_kategorie: bool,
    /// H82: text pamäte zobrazeného zoznamu (zmena = porovnanie) a prípona prúdu Xtream
    pamat_text: Option<String>,
    /// H135 (nález H134 d1): odtlačok zoznamu, ktorý pamäť neprepísal (možno skrátený) – rovnaký znova = uložiť
    odlozena_pamat: Option<u64>,
    /// H139 (nález H138 d2): počet staníc pamäte zdroja na karte (načítanej alebo uloženej v tejto relácii)
    pocet_v_pamati: Option<usize>,
    pripona: Option<String>,
    /// H82: stanica z pamäte M3U čaká na adresu zo siete; H105: zruší ju odchod alebo iný výber
    cakajuci_prehraj: Option<KlucStanice>,
    /// **H406:** úspešný pokus navyše pri filme alebo dieli (HLS podľa obsahu alebo prípona `.m3u8`) podľa servera
    /// Xtream – ďalšie filmy toho servera idú touto cestou hneď, do konca behu (len v pamäti RAM, nikam sa nezapisuje)
    cesta_vod: HashMap<String, lyra_prud::s3::PokusVod>,
}

/// Najviac staníc v Histórii Živej TV.
const NAJVIAC_HISTORIE: usize = 50;
/// H202: najviac obľúbených filmov a seriálov (všetky zdroje spolu).
const NAJVIAC_OBLUBENYCH_VOD: usize = 500;

/// **H202:** obľúbené filmy a seriály na kartu: „v1“, potom riadky `zdroj<TAB>f|s<TAB>id` v poradí pridania.
fn oblubene_vod_na_text(v: &[(String, orchidea_tv::iptv::DruhVod, u64)]) -> String {
    use orchidea_tv::iptv::DruhVod;
    std::iter::once("v1".to_string())
        .chain(
            v.iter().map(|(z, d, id)| format!("{z}\t{}\t{id}", if *d == DruhVod::Filmy { 'f' } else { 's' })),
        )
        .collect::<Vec<_>>()
        .join("\n")
}

/// H202: obľúbené filmy a seriály z karty (neznámy tvar alebo poškodené riadky = vynechať).
fn oblubene_vod_z_textu(t: &str) -> Vec<(String, orchidea_tv::iptv::DruhVod, u64)> {
    use orchidea_tv::iptv::DruhVod;
    let mut r = t.lines();
    if r.next() != Some("v1") {
        return Vec::new();
    }
    r.filter_map(|l| {
        let mut c = l.split('\t');
        let (z, d, id) = (c.next()?, c.next()?, c.next()?.parse().ok()?);
        let d = match d {
            "f" => DruhVod::Filmy,
            "s" => DruhVod::Serialy,
            _ => return None,
        };
        (!z.is_empty() && c.next().is_none()).then(|| (z.to_string(), d, id))
    })
    .take(NAJVIAC_OBLUBENYCH_VOD)
    .collect()
}
/// H80: najviac staníc so zapamätaným jazykom zvuku.
const NAJVIAC_JAZYKOV_ZVUKU: usize = 500;

/// H80: jazyky zvuku na kartu: „v1“, potom riadky `zdroj<TAB>stanica<TAB>jazyk`.
fn jazyky_na_text(j: &[(KlucStanice, String)]) -> String {
    std::iter::once("v1".to_string())
        .chain(j.iter().map(|(k, l)| format!("{}\t{}\t{l}", k.zdroj, k.stanica)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// H80: jazyky zvuku z karty (neznámy tvar alebo poškodené riadky = vynechať; jazyk len písmená).
fn jazyky_z_textu(t: &str) -> Vec<(KlucStanice, String)> {
    let mut r = t.lines();
    if r.next() != Some("v1") {
        return Vec::new();
    }
    r.filter_map(|l| {
        let mut c = l.split('\t');
        let (z, s, j) = (c.next()?, c.next()?, c.next()?);
        let j = lyra_prud::volba_zvuku::zakladny_jazyk(j);
        (!z.is_empty() && !s.is_empty() && !j.is_empty())
            .then(|| (KlucStanice { zdroj: z.to_string(), stanica: s.to_string() }, j))
    })
    .take(NAJVIAC_JAZYKOV_ZVUKU)
    .collect()
}

/// História na kartu: „v1“, potom riadky `zdroj<TAB>stanica` (kľúče sú bez riadiacich znakov – lyra-iptv).
fn historia_na_text(h: &[KlucStanice]) -> String {
    std::iter::once("v1".to_string())
        .chain(h.iter().map(|k| format!("{}\t{}", k.zdroj, k.stanica)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// História z karty (neznámy tvar alebo poškodené riadky = vynechať).
fn historia_z_textu(t: &str) -> Vec<KlucStanice> {
    let mut r = t.lines();
    if r.next() != Some("v1") {
        return Vec::new();
    }
    r.filter_map(|l| l.split_once('\t'))
        .filter(|(z, s)| !z.is_empty() && !s.is_empty())
        .map(|(z, s)| KlucStanice { zdroj: z.to_string(), stanica: s.to_string() })
        .take(NAJVIAC_HISTORIE)
        .collect()
}

/// Pridá stanicu na začiatok histórie (bez opakovania, najviac [`NAJVIAC_HISTORIE`]); `false` = už bola prvá.
fn pridaj_do_historie(h: &mut Vec<KlucStanice>, k: &KlucStanice) -> bool {
    if h.first() == Some(k) {
        return false;
    }
    h.retain(|x| x != k);
    h.insert(0, k.clone());
    h.truncate(NAJVIAC_HISTORIE);
    true
}

/// H42: kľúč plagátu VOD pre službu plagátov – `f<id>` film, `s<id>` seriál, inak plagát detailu.
fn kluc_plagatu(k: &str) -> Option<(orchidea_tv::iptv::DruhVod, u64)> {
    use orchidea_tv::iptv::DruhVod;
    let druh = match k.as_bytes().first()? {
        b'f' => DruhVod::Filmy,
        b's' => DruhVod::Serialy,
        _ => return None,
    };
    Some((druh, k[1..].parse().ok()?))
}

/// **H406:** chýbajúcu príponu detailu filmu doplní z tej istej položky v načítaných zoznamoch (`get_vod_streams` ju
/// uvádza ako `container_extension`). Ak ju nemá ani zoznam, ostane `None` – adresa potom dostane `mp4`.
fn dopln_priponu(
    d: &mut lyra_iptv::DetailFilmu,
    filmy: &HashMap<Option<String>, Vec<lyra_iptv::FilmXtream>>,
) {
    if d.film.pripona.as_deref().is_some_and(|p| !p.trim().is_empty()) {
        return;
    }
    let id = d.film.id;
    d.film.pripona = filmy
        .values()
        .flatten()
        .filter(|f| f.id == id)
        .find_map(|f| f.pripona.clone().filter(|p| !p.trim().is_empty()));
}

/// VOD v pamäti vlákna – zoznamy podľa kategórie (`None` = všetky) a otvorený detail.
#[derive(Default)]
struct Vod {
    /// H120 (bod 20): kategórie VOD zdroja (id zdroja, kategórie, zo siete v tomto behu, kedy) – náhľad Filmov
    /// a Seriálov bez siete
    kategorie: Option<(String, orchidea_tv::iptv::UdajeVod, bool, std::time::Instant)>,
    filmy: HashMap<Option<String>, Vec<lyra_iptv::FilmXtream>>,
    serialy: HashMap<Option<String>, Vec<lyra_iptv::SerialXtream>>,
    detail_filmu: Option<lyra_iptv::DetailFilmu>,
    detail_serialu: Option<lyra_iptv::DetailSerialu>,
}

impl VlaknoIptv {
    fn nove(
        u: Box<dyn UlozenieZdrojov + Send>,
        vytvor: ZdielanyVytvor,
        posli: Box<dyn Fn(SpravaIptv) + Send>,
        epg: std::sync::Arc<Epg>,
    ) -> VlaknoIptv {
        VlaknoIptv {
            u,
            vytvor,
            posli,
            epg,
            pamat: None,
            ja: None,
            vod_na_pozadi: Vec::new(),
            generacia: 0,
            obnova_gen: 0,
            obnovuje: false,
            z_pamate: false,
            len_kategorie: false,
            pamat_text: None,
            odlozena_pamat: None,
            pocet_v_pamati: None,
            pripona: None,
            cakajuci_prehraj: None,
            cesta_vod: HashMap::new(),
            zdroje: ZoznamZdrojov::default(),
            stav: StavIptv::default(),
            zmeneny: false,
            zoznam: None,
            zdroj: None,
            nacitane: None,
            vod: Vod::default(),
            dorucenie: None,
            adresy_log: None,
            historia: Vec::new(),
            zmenena_historia: false,
            oblubene_vod: Vec::new(),
            zmenene_oblubene_vod: false,
            jazyky_zvuku: Vec::new(),
            zmenene_jazyky: false,
            jazyk_pozeranej: None,
        }
    }

    fn slucka(&mut self, rx: &Receiver<PrikazIptv>) {
        while let Ok(p) = rx.recv() {
            if let PrikazIptv::Obnova(o) = &p
                && let Some(KrokObnovy::Koniec) = o.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
            {
                break;
            }
            self.prikaz(p);
        }
        // hostiteľ skončil bez odchodu – stav aj tak zapísať
        self.uloz_stav();
        self.epg.skonci();
    }

    fn zaznam(&self, t: String) {
        (self.posli)(SpravaIptv::Zaznam(t));
    }

    /// **H418:** stanica `i` sa nespustila – účet Xtream znova (`player_api.php`, `user_info`): počty spojení do
    /// záznamu (aj do čiernej skrinky – značka `IPTV_UCET`) a pri obsadenom účte hlásenie na obrazovku. Zdroj M3U
    /// účet nemá – nič.
    fn over_ucet(&mut self, i: usize) {
        let Some(p) = self.zdroj.as_ref().and_then(|z| z.zdroj.prihlasenie()) else { return };
        let mut k = (self.vytvor)();
        match k.xtream_ucet(&p) {
            Ok(u) => {
                self.zaznam(riadok_uctu("po_chybe_stanice", &u));
                if let Some(najviac) = ucet_obsadeny(u.aktivnych_spojeni, u.najviac_spojeni) {
                    (self.posli)(SpravaIptv::UcetObsadeny { stanica: i, najviac });
                }
            }
            Err(e) => {
                self.zaznam(format!("IPTV_UCET po_chybe_stanice nenacitany ({}) (H418)", druh_chyby(&e)))
            }
        }
    }

    fn prikaz(&mut self, p: PrikazIptv) {
        // H105 (nález 7 H103): čakajúce prehratie stanice (zoznam M3U z pamäte karty – adresa príde s obnovou zo
        // siete) platí, len kým vlastník nevybral nič iné: odchod, iná stanica, film VOD alebo iný zdroj ho zrušia
        // (predtým sa stanica po obnove spustila sama, aj keď vlastník IPTV medzitým opustil)
        let dovod = match &p {
            PrikazIptv::Odchod => Some("odchod z IPTV"),
            PrikazIptv::Prehraj(_) => Some("iná stanica"),
            PrikazIptv::VodPrehraj(_) => Some("film VOD"),
            PrikazIptv::Pridaj(_) | PrikazIptv::OtvorZdroj(_) | PrikazIptv::OdoberZdroj(_) => {
                Some("iný zdroj")
            }
            _ => None,
        };
        if let Some(d) = dovod
            && self.cakajuci_prehraj.take().is_some()
        {
            self.zaznam(format!("IPTV: čakajúca stanica zrušená – {d}"));
        }
        match p {
            PrikazIptv::Otvor => self.otvor(),
            PrikazIptv::Pridaj(z) => self.pridaj(&z),
            PrikazIptv::Hladaj(t) => {
                let v = self.zoznam.as_ref().map_or_else(Vec::new, |z| {
                    let najdene: std::collections::HashSet<_> =
                        z.hladaj(&t).into_iter().map(|s| &s.kluc).collect();
                    z.stanice
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| najdene.contains(&s.kluc))
                        .map(|(i, _)| i)
                        .collect()
                });
                (self.posli)(SpravaIptv::Vysledky(v));
            }
            PrikazIptv::Oblubena(i, ano) => {
                let Some(k) = self.zoznam.as_ref().and_then(|z| z.stanice.get(i)).map(|s| s.kluc.clone())
                else {
                    return;
                };
                if self.stav.je_oblubena(&k) != ano {
                    match self.stav.prepni_oblubenu(&k) {
                        Ok(_) => {
                            self.zmeneny = true;
                            // H202: obľúbené hneď na kartu (nie až pri odchode z IPTV – výpadok napájania)
                            self.uloz_stav();
                        }
                        Err(e) => self.zaznam(format!("IPTV: obľúbené – chyba ({})", druh_chyby(&e))),
                    }
                }
            }
            PrikazIptv::Prehraj(i) => {
                let Some(s) = self.zoznam.as_ref().and_then(|z| z.stanice.get(i)) else { return };
                let k = s.kluc.clone();
                // H193: ručný jazyk zvuku platí len do prepnutia stanice
                if self.jazyk_pozeranej.as_ref().is_some_and(|(x, _)| *x != k) {
                    self.jazyk_pozeranej = None;
                }
                let Some(u) = self.uloha_stanice(s) else {
                    // H82: zoznam M3U z pamäte karty – adresa prúdu príde s obnovou zo siete
                    self.zaznam(format!("IPTV: stanica {} čaká na zoznam zo siete", s.cislo));
                    self.cakajuci_prehraj = Some(k);
                    return;
                };
                let cislo = s.cislo;
                // História Živej TV (C b5dc64f)
                if pridaj_do_historie(&mut self.historia, &k) {
                    self.zmenena_historia = true;
                }
                if self.stav.posledna.as_ref() != Some(&k) {
                    match self.stav.nastav_poslednu(&k) {
                        Ok(()) => self.zmeneny = true,
                        Err(e) => self.zaznam(format!("IPTV: posledná stanica – chyba ({})", druh_chyby(&e))),
                    }
                }
                self.zaznam(format!("IPTV: stanica {cislo} ({})", if u.hls { "HLS" } else { "prúd" }));
                (self.posli)(SpravaIptv::Uloha(Box::new(u)));
            }
            PrikazIptv::OverUcet(i) => self.over_ucet(i),
            PrikazIptv::JazykZvuku(i, j) => {
                let Some(s) = self.zoznam.as_ref().and_then(|z| z.stanice.get(i)) else { return };
                let (k, cislo) = (s.kluc.clone(), s.cislo);
                let j = lyra_prud::volba_zvuku::zakladny_jazyk(&j);
                // H193: len pre pozeranú stanicu do jej prepnutia (nie natrvalo)
                if !j.is_empty() && self.jazyk_pozeranej.as_ref() != Some(&(k.clone(), j.clone())) {
                    self.zaznam(format!("IPTV: jazyk zvuku stanice {cislo} – {j} (do prepnutia stanice)"));
                    self.jazyk_pozeranej = Some((k, j));
                }
            }
            PrikazIptv::Odchod => {
                // H58: obrazovka zavretá – predčítanie plagátov VOD preč (chladne)
                if let Some(sl) = crate::plagaty::sluzba() {
                    sl.predcitaj("iptv", crate::plagaty::Druh::Plagat, Vec::new());
                }
                self.uloz_stav()
            }
            PrikazIptv::LaveMenu(b) => {
                let ok = crate::s3::uloz_lave_menu(b).is_ok();
                self.zaznam(format!(
                    "IPTV: ľavé menu – {}{}",
                    if b { "ikony s názvami" } else { "len ikony" },
                    if ok { "" } else { " (na kartu sa neuložilo)" }
                ));
            }
            // H82: program vybaví predsieň službou programu – sem príde len, keby predsieň nebola
            PrikazIptv::Program { stanice, teraz, viditelne } => self.epg.ziadost(&stanice, viditelne, teraz),
            PrikazIptv::Obnova(o) => {
                if let Some(k) = o.vezmi() {
                    self.po_obnove(k);
                }
            }
            PrikazIptv::Zdroje => {
                self.nacitaj_z_karty();
                (self.posli)(SpravaIptv::Zdroje(self.zdroje_vyberu()));
            }
            PrikazIptv::OtvorZdroj(id) => match self.zdroje.zdroj(&id).cloned() {
                Some(z) => self.otvor_zdroj(z),
                None => (self.posli)(SpravaIptv::Zdroje(self.zdroje_vyberu())),
            },
            PrikazIptv::OdoberZdroj(id) => self.odober_zdroj(&id),
            PrikazIptv::Loga { stanice, sirka, .. } => self.loga(&stanice, sirka),
            PrikazIptv::VodOtvor => self.vod_otvor(true),
            PrikazIptv::VodPredcitaj => self.vod_otvor(false),
            // H248 (nález H243 S1): katalóg „Všetky“ (aj pre obľúbené), ktorý nie je v pamäti, sťahuje vlákno
            // `iptv-vod` – vlákno IPTV na neho nečaká (Prehraj stanice a iné príkazy idú hneď)
            PrikazIptv::VodPolozky(z) if self.vsetky_na_pozadi(&z) => {}
            PrikazIptv::VodPolozky(z) => {
                // H202: obľúbené tituly – z celého zoznamu druhu (pamäť RAM, inak sieť), v poradí od posledného
                let p = if z.kategoria.as_deref() == Some(orchidea_tv::iptv::KATEGORIA_OBLUBENYCH) {
                    let id: Vec<u64> = self
                        .oblubene_vod_zdroja()
                        .into_iter()
                        .filter(|x| x.0 == z.druh)
                        .map(|x| x.1)
                        .collect();
                    if id.is_empty() {
                        Some(Vec::new())
                    } else {
                        self.vod_zoznam(z.druh, None).map(|v| {
                            let mut v: Vec<_> = v.into_iter().filter(|p| id.contains(&p.id)).collect();
                            v.sort_by_key(|p| std::cmp::Reverse(id.iter().position(|&x| x == p.id)));
                            v
                        })
                    }
                } else {
                    self.vod_zoznam(z.druh, z.kategoria.clone())
                };
                (self.posli)(SpravaIptv::VodPolozky(z, p));
            }
            PrikazIptv::VodOblubeny(druh, id, ano) => {
                let Some(zdroj) = self.zdroj.as_ref().map(|z| z.id.clone()) else { return };
                let k = (zdroj, druh, id);
                let je = self.oblubene_vod.contains(&k);
                if ano && !je {
                    if self.oblubene_vod.len() >= NAJVIAC_OBLUBENYCH_VOD {
                        self.zaznam(format!(
                            "IPTV: obľúbené filmy a seriály – najviac {NAJVIAC_OBLUBENYCH_VOD}"
                        ));
                        return;
                    }
                    self.oblubene_vod.push(k);
                    self.zmenene_oblubene_vod = true;
                } else if !ano && je {
                    self.oblubene_vod.retain(|x| *x != k);
                    self.zmenene_oblubene_vod = true;
                }
                // obľúbené hneď na kartu (nie až pri odchode z IPTV)
                self.uloz_stav();
            }
            PrikazIptv::VodHladaj(druh, t) => {
                let slova: Vec<String> =
                    lyra_iptv::bez_diakritiky(&t).split_whitespace().map(String::from).collect();
                let v = self
                    .vod_zoznam(druh, None)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|p| {
                        let m = lyra_iptv::bez_diakritiky(&p.meno);
                        !slova.is_empty() && slova.iter().all(|w| m.contains(w.as_str()))
                    })
                    .take(NAJVIAC_VYSLEDKOV_VOD)
                    .collect();
                (self.posli)(SpravaIptv::VodVysledky(druh, v));
            }
            PrikazIptv::VodPlagaty { polozky, sirka, predcitanie } => {
                self.vod_plagaty(&polozky, sirka, &predcitanie)
            }
            PrikazIptv::VodDetail(druh, id) => self.vod_detail(druh, id),
            PrikazIptv::VodCesta(z) => {
                let Some(server) = self.prihlasenie().map(|p| p.server.clone()) else { return };
                match z {
                    lyra_prud::s3::ZmenaCestyVod::Zapamataj(c) => {
                        if self.cesta_vod.insert(server, c) != Some(c) {
                            self.zaznam(format!(
                                "IPTV: VOD – cesta filmov zdroja pokus={} (do konca behu)",
                                c.slovo()
                            ));
                        }
                    }
                    // H413: zapamätaná cesta zlyhala – ďalší film znova priamo (s poistkou H406)
                    lyra_prud::s3::ZmenaCestyVod::Zabudni => {
                        if let Some(c) = self.cesta_vod.remove(&server) {
                            self.zaznam(format!(
                                "IPTV: VOD – cesta filmov zdroja pokus={} zabudnutá (zlyhala)",
                                c.slovo()
                            ));
                        }
                    }
                }
            }
            PrikazIptv::VodPrehraj(diel) => match self.uloha_vod(diel.as_deref()) {
                Some((u, titul)) => {
                    self.zaznam(format!("IPTV: VOD – {u:?}"));
                    // H413: zapamätaná cesta servera ide hostiteľovi zvlášť – uplatní ju a pri jej chybe skúsi
                    // priamu úlohu
                    let cesta = self.prihlasenie().and_then(|p| self.cesta_vod.get(&p.server).copied());
                    (self.posli)(SpravaIptv::UlohaVod(Box::new(u), titul, cesta));
                }
                None => self.zaznam("IPTV: VOD – film alebo diel nie je v otvorenom detaile".into()),
            },
            PrikazIptv::VodPlagatDetailu { sirka } => {
                let (adresa, titul) = match (&self.vod.detail_filmu, &self.vod.detail_serialu) {
                    (Some(f), _) => (
                        f.plagat_velky.clone().or_else(|| f.film.plagat.clone()),
                        f.film.tmdb.as_deref().and_then(|t| crate::plagaty::titul_tmdb(false, t)),
                    ),
                    (None, Some(s)) => (
                        s.serial.obal.clone(),
                        s.serial.tmdb.as_deref().and_then(|t| crate::plagaty::titul_tmdb(true, t)),
                    ),
                    _ => (None, None),
                };
                // H42: cez službu plagátov (pamäť RAM a karta), inak po starom; H60: spoločný kľúč titulu (TMDB)
                if let (Some(sl), Some(d), Some(a)) = (crate::plagaty::sluzba(), &self.dorucenie, &adresa) {
                    let z = crate::plagaty::Ziadost {
                        kluc: "d".into(),
                        adresy: vec![a.clone()],
                        sirka,
                        povolena: None,
                        titul,
                    };
                    sl.nastav("iptv-detail", std::sync::Arc::clone(d), vec![z]);
                } else if let Some(p) = adresa.and_then(|a| self.obrazok(&a, sirka, NAJVIAC_BAJTOV_PLAGATU)) {
                    (self.posli)(SpravaIptv::VodPlagatDetailu(p));
                }
            }
        }
    }

    /// Prihlásenie Xtream otvoreného zdroja (VOD má len Xtream).
    fn prihlasenie(&self) -> Option<lyra_iptv::PrihlasenieXtream> {
        self.zdroj.as_ref().and_then(|d| d.zdroj.prihlasenie())
    }

    /// Obrázok (logo, plagát) zo siete, zmenšený; chyba → `None`.
    fn obrazok(&self, adresa: &str, sirka: usize, najviac: usize) -> Option<orchidea_tv::s3::Plagat> {
        let b = (self.vytvor)().otvor(adresa).and_then(|mut o| o.cele(najviac)).ok()?;
        orchidea_tv::s3::plagat_z_bajtov(&b, sirka)
    }

    /// VOD: kategórie filmov a seriálov. **H120 (bod 20):** pamäť RAM (zo siete v tomto behu, platí
    /// [`PLATNOST_VOD`]) → hneď bez siete; pamäť karty → hneď a potom zo siete (zmena = znova, na kartu); inak zo
    /// siete. `sietou = false` (vopred po otvorení Živej TV) – len pamäť, sieť nie. Chyba siete sa skúsi raz znova
    /// (denník 8. 12. 21:09:07: „VOD kategórie – chyba (sieť…)“ a hneď znova úspešne – staré spojenie).
    fn vod_otvor(&mut self, sietou: bool) {
        use orchidea_tv::iptv::{DruhChybyIptv, KategoriaVod, UdajeVod};
        let Some(p) = self.prihlasenie() else {
            if sietou {
                self.zaznam("IPTV: VOD – zdroj nie je Xtream".into());
                (self.posli)(SpravaIptv::VodChyba(DruhChybyIptv::Zoznam));
            }
            return;
        };
        let Some((id, zdroj)) = self.zdroj.as_ref().map(|d| (d.id.clone(), menovka_na_tv(d))) else {
            return;
        };
        let t0 = std::time::Instant::now();
        // pamäť RAM, inak karta
        let mut poslane: Option<UdajeVod> = None;
        let v_ram =
            self.vod.kategorie.as_ref().filter(|(z, ..)| *z == id).map(|(_, u, s, t)| (u.clone(), *s, *t));
        match v_ram {
            Some((u, zo_siete, kedy)) => {
                let cerstve = zo_siete && kedy.elapsed() < PLATNOST_VOD;
                self.zaznam(format!(
                    "IPTV: VOD kategórie z pamäte – {} filmov, {} seriálov{}",
                    u.kategorie_filmov.len(),
                    u.kategorie_serialov.len(),
                    if cerstve || !sietou { "" } else { "; obnova zo siete" }
                ));
                (self.posli)(SpravaIptv::Vod(Box::new(UdajeVod { zdroj: zdroj.clone(), ..u.clone() })));
                if cerstve || !sietou {
                    return;
                }
                poslane = Some(u);
            }
            None => {
                let ulozene = self.pamat.as_mut().and_then(|m| m.citaj(&kluc_pamate_vod(&id)).ok().flatten());
                if let Some(u) = ulozene.as_deref().and_then(vod_z_pamate) {
                    self.zaznam(format!(
                        "IPTV: VOD kategórie z pamäte karty – {} filmov, {} seriálov, {} ms{}",
                        u.kategorie_filmov.len(),
                        u.kategorie_serialov.len(),
                        t0.elapsed().as_millis(),
                        if sietou { "; obnova zo siete" } else { "" }
                    ));
                    self.vod.kategorie = Some((id.clone(), u.clone(), false, std::time::Instant::now()));
                    (self.posli)(SpravaIptv::Vod(Box::new(UdajeVod { zdroj: zdroj.clone(), ..u.clone() })));
                    poslane = Some(u);
                }
                if !sietou {
                    return;
                }
            }
        }
        let kat = |v: Vec<lyra_iptv::KategoriaXtream>| {
            v.into_iter().map(|c| KategoriaVod { id: c.id, meno: c.meno }).collect::<Vec<_>>()
        };
        let mut pokus = 0;
        let vysledok = loop {
            pokus += 1;
            let mut k = (self.vytvor)();
            let r = k
                .xtream_kategorie(&p, lyra_iptv::DruhObsahu::Filmy)
                .and_then(|f| Ok((f, k.xtream_kategorie(&p, lyra_iptv::DruhObsahu::Serialy)?)));
            match r {
                Err(e) if pokus == 1 && druh_chyby_iptv(&e) == DruhChybyIptv::Siet => {
                    self.zaznam(format!("IPTV: VOD kategórie – chyba ({}), skúšam znova", druh_chyby(&e)));
                }
                r => break r.map(|x| (x, k.spojenia())),
            }
        };
        match vysledok {
            Err(e) => {
                self.zaznam(format!("IPTV: VOD kategórie – chyba ({})", druh_chyby(&e)));
                // z pamäte už prišli – ostávajú
                if poslane.is_none() {
                    (self.posli)(SpravaIptv::VodChyba(druh_chyby_iptv(&e)));
                }
            }
            Ok(((f, s), spojenia)) => {
                self.zaznam(format!(
                    "IPTV: VOD – {} kategórií filmov, {} seriálov{}",
                    f.len(),
                    s.len(),
                    crate::doplnky::text_spojeni(spojenia)
                ));
                let u =
                    UdajeVod { zdroj: String::new(), kategorie_filmov: kat(f), kategorie_serialov: kat(s) };
                self.vod.kategorie = Some((id.clone(), u.clone(), true, std::time::Instant::now()));
                if poslane.as_ref() == Some(&u) {
                    return;
                }
                (self.posli)(SpravaIptv::Vod(Box::new(UdajeVod { zdroj, ..u.clone() })));
                if let Some(m) = self.pamat.as_mut()
                    && m.zapis(&kluc_pamate_vod(&id), vod_na_text(&u).as_bytes()).is_err()
                {
                    self.zaznam("IPTV: VOD kategórie – pamäť karty sa nezapísala".into());
                }
            }
        }
    }

    /// **H248 (nález H243 S1 – vlastník 12. 12.: „Všetky sa načíta nesmierne dlho“, medzitým nešla spustiť
    /// stanica):** žiadosť `z` potrebuje celý katalóg druhu (Všetky alebo neprázdne obľúbené), ktorý nie je v pamäti
    /// → stiahne ho vlákno `iptv-vod` (jedna žiadosť ako doteraz, pri chybe siete ešte jeden pokus) a výsledok príde
    /// ako [`PrikazIptv::Obnova`]; ďalšie žiadosti toho istého druhu počkajú naň. `false` = vybaviť hneď (v pamäti,
    /// kategória, bez Xtream či kanála sebe – po starom).
    fn vsetky_na_pozadi(&mut self, z: &orchidea_tv::iptv::ZiadostVod) -> bool {
        use orchidea_tv::iptv::DruhVod;
        let oblubene = z.kategoria.as_deref() == Some(orchidea_tv::iptv::KATEGORIA_OBLUBENYCH);
        if z.kategoria.is_some() && !oblubene {
            return false;
        }
        if oblubene && !self.oblubene_vod_zdroja().iter().any(|x| x.0 == z.druh) {
            return false;
        }
        let v_pamati = match z.druh {
            DruhVod::Filmy => self.vod.filmy.contains_key(&None),
            DruhVod::Serialy => self.vod.serialy.contains_key(&None),
        };
        if v_pamati {
            return false;
        }
        if let Some((_, cakajuce)) = self.vod_na_pozadi.iter_mut().find(|x| x.0 == z.druh) {
            if !cakajuce.contains(z) {
                cakajuce.push(z.clone());
            }
            return true;
        }
        let (Some(ja), Some(p), Some(zdroj)) =
            (self.ja.clone(), self.prihlasenie(), self.zdroj.as_ref().map(|d| d.id.clone()))
        else {
            return false;
        };
        let vytvor = std::sync::Arc::clone(&self.vytvor);
        let druh = z.druh;
        let spustene = std::thread::Builder::new().name("iptv-vod".into()).spawn(move || {
            let t0 = std::time::Instant::now();
            let mut pokusov = 0;
            let mut siet = None;
            let vysledok = loop {
                pokusov += 1;
                let mut k = vytvor();
                // H253 (vlastník 12. 12.: Filmy → Všetky 9–10 s): čas siete a veľkosť odpovede zvlášť od rozboru
                let r = k.xtream_katalog_s_casom(&p, druh == DruhVod::Filmy).map(|(k, ms, bajtov)| {
                    siet = Some((ms, bajtov));
                    match k {
                        lyra_iptv::Katalog::Filmy(v) => KatalogVod::Filmy(v),
                        lyra_iptv::Katalog::Serialy(v) => KatalogVod::Serialy(v),
                    }
                });
                match r {
                    // chyba siete – ešte raz (staré spojenie, ako doteraz)
                    Err(e)
                        if pokusov == 1 && druh_chyby_iptv(&e) == orchidea_tv::iptv::DruhChybyIptv::Siet => {}
                    r => break r,
                }
            };
            let krok = KrokObnovy::Vod { zdroj, druh, vysledok, ms: t0.elapsed().as_millis(), pokusov, siet };
            let _ = ja.send(PrikazIptv::Obnova(Obnova::nova(krok)));
        });
        if spustene.is_err() {
            self.zaznam("IPTV: VOD položky – vlákno sťahovania sa nespustilo".into());
            return false;
        }
        self.vod_na_pozadi.push((druh, vec![z.clone()]));
        true
    }

    /// **H248:** katalóg „Všetky“ z vlákna `iptv-vod` – do pamäte (len zdroj, ktorý je stále otvorený), riadok do
    /// denníka (počet a čas) a odpovede čakajúcim žiadostiam; chyba = „chyba“ na obrazovke; iný zdroj medzitým =
    /// žiadosti znova (pre otvorený zdroj).
    fn po_vsetkych(
        &mut self,
        zdroj: String,
        druh: orchidea_tv::iptv::DruhVod,
        vysledok: Result<KatalogVod, Chyba>,
        (ms, pokusov, siet): (u128, u32, Option<(u128, usize)>),
    ) {
        let cakajuce = match self.vod_na_pozadi.iter().position(|x| x.0 == druh) {
            Some(i) => self.vod_na_pozadi.remove(i).1,
            None => Vec::new(),
        };
        let co = if druh == orchidea_tv::iptv::DruhVod::Filmy { "filmy" } else { "seriály" };
        let pokus = if pokusov > 1 { ", 2. pokus" } else { "" };
        // H253: rozpis – sieť (celá odpoveď), rozbor JSON a veľkosť odpovede
        let pokus = match siet {
            Some((s, b)) => format!(
                "{pokus}; sieť {s} ms, rozbor {} ms, odpoveď {:.1} MB",
                ms.saturating_sub(s),
                b as f64 / 1_048_576.0
            ),
            None => pokus.to_string(),
        };
        if self.zdroj.as_ref().is_none_or(|d| d.id != zdroj) {
            self.zaznam(format!("IPTV: VOD položky – {co} Všetky: iný zdroj medzitým, zahodené"));
            for z in cakajuce {
                self.prikaz(PrikazIptv::VodPolozky(z));
            }
            return;
        }
        match vysledok {
            Ok(k) => {
                let n = match k {
                    KatalogVod::Filmy(v) => {
                        let n = v.len();
                        self.vod.filmy.insert(None, v);
                        n
                    }
                    KatalogVod::Serialy(v) => {
                        let n = v.len();
                        self.vod.serialy.insert(None, v);
                        n
                    }
                };
                self.zaznam(format!(
                    "IPTV: VOD položky – {co} Všetky: {n} titulov zo siete za {ms} ms (na pozadí{pokus})"
                ));
                for z in cakajuce {
                    self.prikaz(PrikazIptv::VodPolozky(z));
                }
            }
            Err(e) => {
                self.zaznam(format!(
                    "IPTV: VOD položky – {co} Všetky: chyba ({}) po {ms} ms (na pozadí{pokus})",
                    druh_chyby(&e)
                ));
                for z in cakajuce {
                    (self.posli)(SpravaIptv::VodPolozky(z, None));
                }
            }
        }
    }

    /// VOD: zoznam druhu a kategórie (z pamäte, inak zo siete) ako položky mriežky; chyba → `None`.
    fn vod_zoznam(
        &mut self,
        druh: orchidea_tv::iptv::DruhVod,
        kategoria: Option<String>,
    ) -> Option<Vec<orchidea_tv::iptv::PolozkaVod>> {
        use orchidea_tv::iptv::{DruhChybyIptv, DruhVod, PolozkaVod};
        let Some(p) = self.prihlasenie() else {
            // H237: predtým bez riadku – obrazovka len „chyba“
            self.zaznam("IPTV: VOD položky – zdroj nie je Xtream (bez prihlásenia)".into());
            return None;
        };
        let v_pamati = match druh {
            DruhVod::Filmy => self.vod.filmy.contains_key(&kategoria),
            DruhVod::Serialy => self.vod.serialy.contains_key(&kategoria),
        };
        if !v_pamati {
            // H237 (vlastník 12. 12.: „Všetky sa načíta nesmierne dlho“): čas a počet do denníka (Všetky = celý
            // katalóg poskytovateľa); chyba siete sa skúsi raz znova – staré spojenie (ako kategórie, 8. 12. 21:09)
            let t0 = std::time::Instant::now();
            let mut pokus = 0;
            let r = loop {
                pokus += 1;
                let mut k = (self.vytvor)();
                let r = match druh {
                    DruhVod::Filmy => k.xtream_filmy(&p, kategoria.as_deref()).map(|v| {
                        let n = v.len();
                        self.vod.filmy.insert(kategoria.clone(), v);
                        n
                    }),
                    DruhVod::Serialy => k.xtream_serialy(&p, kategoria.as_deref()).map(|v| {
                        let n = v.len();
                        self.vod.serialy.insert(kategoria.clone(), v);
                        n
                    }),
                };
                match r {
                    Err(e) if pokus == 1 && druh_chyby_iptv(&e) == DruhChybyIptv::Siet => {
                        self.zaznam(format!("IPTV: VOD položky – chyba ({}), skúšam znova", druh_chyby(&e)));
                    }
                    r => break r,
                }
            };
            let co = format!(
                "{} {}",
                if druh == DruhVod::Filmy { "filmy" } else { "seriály" },
                if kategoria.is_some() { "kategória" } else { "Všetky" }
            );
            match r {
                Ok(n) => self.zaznam(format!(
                    "IPTV: VOD položky – {co}: {n} titulov zo siete za {} ms",
                    t0.elapsed().as_millis()
                )),
                Err(e) => {
                    self.zaznam(format!(
                        "IPTV: VOD položky – {co}: chyba ({}) po {} ms",
                        druh_chyby(&e),
                        t0.elapsed().as_millis()
                    ));
                    return None;
                }
            }
        }
        Some(match druh {
            DruhVod::Filmy => self.vod.filmy[&kategoria]
                .iter()
                .map(|f| PolozkaVod {
                    id: f.id,
                    meno: f.meno.clone(),
                    rok: f.rok,
                    plagat: f.plagat.is_some(),
                })
                .collect(),
            DruhVod::Serialy => self.vod.serialy[&kategoria]
                .iter()
                .map(|x| PolozkaVod {
                    id: x.id,
                    meno: x.meno.clone(),
                    rok: rok_z_datumu(x.datum.as_deref()),
                    plagat: x.obal.is_some(),
                })
                .collect(),
        })
    }

    /// VOD: plagáty položiek (adresa z niektorého zoznamu v pamäti); chyby spočítané do jedného riadka.
    fn vod_plagaty(
        &mut self,
        polozky: &[(orchidea_tv::iptv::DruhVod, u64)],
        sirka: usize,
        predcitanie: &[(orchidea_tv::iptv::DruhVod, u64)],
    ) {
        use orchidea_tv::iptv::DruhVod;
        // H60: adresa a spoločný kľúč titulu (TMDB) – ten istý film z Mojich zoznamov či doplnkov sa nesťahuje znova
        let adresa_titul = |druh, id| match druh {
            DruhVod::Filmy => self.vod.filmy.values().flatten().find(|f| f.id == id).and_then(|f| {
                Some((
                    f.plagat.clone()?,
                    f.tmdb.as_deref().and_then(|t| crate::plagaty::titul_tmdb(false, t)),
                ))
            }),
            DruhVod::Serialy => self.vod.serialy.values().flatten().find(|x| x.id == id).and_then(|x| {
                Some((x.obal.clone()?, x.tmdb.as_deref().and_then(|t| crate::plagaty::titul_tmdb(true, t))))
            }),
        };
        let adresa = |druh, id| adresa_titul(druh, id).map(|(a, _)| a);
        // H42: celý zoznam obrazovky službe plagátov (priorita, súbežne, pamäť; nepotrebné zruší)
        if let (Some(sl), Some(d)) = (crate::plagaty::sluzba(), &self.dorucenie) {
            let ziadosti = |polozky: &[(DruhVod, u64)]| -> Vec<crate::plagaty::Ziadost> {
                polozky
                    .iter()
                    .filter_map(|&(druh, id)| {
                        let (a, titul) = adresa_titul(druh, id)?;
                        let k = format!("{}{id}", if druh == DruhVod::Filmy { 'f' } else { 's' });
                        Some(crate::plagaty::Ziadost {
                            kluc: k,
                            adresy: vec![a],
                            sirka,
                            povolena: None,
                            titul,
                        })
                    })
                    .collect()
            };
            sl.nastav("iptv", std::sync::Arc::clone(d), ziadosti(polozky));
            // H58: predčítanie ďalších radov – len do pamäte služby
            sl.predcitaj("iptv", crate::plagaty::Druh::Plagat, ziadosti(predcitanie));
            return;
        }
        let mut chyb = 0usize;
        for &(druh, id) in polozky {
            match adresa(druh, id).and_then(|a| self.obrazok(&a, sirka, NAJVIAC_BAJTOV_PLAGATU)) {
                Some(p) => (self.posli)(SpravaIptv::VodPlagat(druh, id, p)),
                None => chyb += 1,
            }
        }
        if chyb > 0 {
            self.zaznam(format!("IPTV: VOD plagáty – {chyb} sa nenačítalo"));
        }
    }

    /// VOD: úloha prehrávača S3 bez servera (D b978ca5) pre film alebo diel otvoreného detailu a titul pre
    /// hlásenie pozretého (podľa `tmdb`).
    fn uloha_vod(&self, diel: Option<&str>) -> Option<(lyra_prud::UlohaS3, Option<crate::pozrete::Titul>)> {
        let p = self.prihlasenie()?;
        let (adresa, nazov, podnazov, trvanie_s, titul) =
            match (diel, &self.vod.detail_filmu, &self.vod.detail_serialu) {
                (None, Some(f), _) => (
                    lyra_iptv::adresa_filmu(&p, &f.film),
                    Some(f.film.meno.clone()),
                    f.film.rok.map(|r| r.to_string()),
                    f.trvanie_s,
                    f.film.tmdb.as_deref().and_then(crate::pozrete::Titul::film_tmdb),
                ),
                (Some(id), _, Some(s)) => {
                    let d = s.diely.iter().find(|d| d.id == id)?;
                    let oznacenie = match d.cislo {
                        Some(c) => format!("S{} E{c} · {}", d.sezona, d.meno),
                        None => format!("S{} · {}", d.sezona, d.meno),
                    };
                    let titul = match (s.serial.tmdb.as_deref(), d.cislo) {
                        (Some(t), Some(c)) => crate::pozrete::Titul::diel_tmdb(t, d.sezona, c),
                        _ => None,
                    };
                    (
                        lyra_iptv::adresa_dielu(&p, d),
                        Some(s.serial.meno.clone()),
                        Some(oznacenie),
                        d.trvanie_s,
                        titul,
                    )
                }
                _ => return None,
            };
        let u = lyra_prud::UlohaS3 {
            adresa: adresa.odkaz().to_string(),
            // H406: prípona `.m3u8`/`.m3u` (cesta bez query) = zoznam HLS – film aj diel hneď ako HLS
            hls: lyra_prud::s3::je_adresa_hls(adresa.odkaz()),
            // bez dĺžky ju prehrávač vezme z kontajnera (D b978ca5)
            dlzka_ms: trvanie_s.map(|s| u64::from(s) * 1000),
            pokracovat_ms: None,
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: lyra_prud::PopisUlohy { nazov, podnazov, ..Default::default() },
            velkost_titulkov: 1,
            // H450: Inteligentný výber titulkov z nastavení krabičky (predvolene zapnutý) – určuje, či sa pri cudzom
            // zvuku zapnú plné titulky HLS v jazyku krabičky
            inteligentne_titulky: crate::nastavenia_krabicky::poradie_jazykov_domova().inteligentny().1,
            dalsi_automaticky: true,
            pozeras_este: false,
            adresa_suboru: None,
            // H406: bez servera S3 – nevydarený posun HLS sa nepýta nový plán; hostiteľ smie skúsiť poistku HLS
            bez_servera: true,
            // H408: zvuk a variant HLS vyberá prehrávač sám – poradie jazykov zvuku krabičky (ako živá stanica)
            // a voľba „Kvalita filmov“ (predvolene Full HD)
            vyber: crate::nastavenia_krabicky::vyber_bez_servera_domova(),
        };
        // H406/H413: zapamätanú cestu servera zdroja uplatní hostiteľ (`lyra_prud::s3::prva_uloha_vod`) – tu priama
        // úloha, na ktorú sa pri chybe zapamätanej cesty vráti
        Some((u, titul))
    }

    /// VOD: detail filmu alebo seriálu → údaje obrazovky C; detail ostáva v pamäti (plagát, spustenie).
    fn vod_detail(&mut self, druh: orchidea_tv::iptv::DruhVod, id: u64) {
        use orchidea_tv::iptv::{DielVod, DruhVod, UdajeDetailuVod};
        self.vod.detail_filmu = None;
        self.vod.detail_serialu = None;
        let Some(p) = self.prihlasenie() else { return (self.posli)(SpravaIptv::VodDetail(None)) };
        let mut k = (self.vytvor)();
        let u = match druh {
            DruhVod::Filmy => k.xtream_film(&p, id).map(|mut d| {
                // H406: detail bez prípony (`movie_data` bez `container_extension`) – prípona z položky zoznamu,
                // až potom predvolená `mp4` (pri zostavení adresy)
                dopln_priponu(&mut d, &self.vod.filmy);
                let u = UdajeDetailuVod {
                    nazov: d.film.meno.clone(),
                    rok: d.film.rok,
                    trvanie_min: d.trvanie_s.map(|s| s / 60),
                    zaner: d.zaner.clone(),
                    hodnotenie: d.film.hodnotenie.map(|h| h as f32),
                    popis: d.popis.clone(),
                    reziser: d.reziser.clone(),
                    herci: d.herci.clone(),
                    plagat: d.plagat_velky.is_some() || d.film.plagat.is_some(),
                    sezony: Vec::new(),
                    diely: Vec::new(),
                };
                self.vod.detail_filmu = Some(d);
                u
            }),
            DruhVod::Serialy => k.xtream_serial(&p, id).map(|d| {
                let mut sezony: Vec<u32> = d.diely.iter().map(|x| x.sezona).collect();
                sezony.sort_unstable();
                sezony.dedup();
                let u = UdajeDetailuVod {
                    nazov: d.serial.meno.clone(),
                    rok: rok_z_datumu(d.serial.datum.as_deref()),
                    trvanie_min: None,
                    zaner: d.serial.zaner.clone(),
                    hodnotenie: d.serial.hodnotenie.map(|h| h as f32),
                    popis: d.serial.popis.clone(),
                    reziser: d.serial.reziser.clone(),
                    herci: d.serial.herci.clone(),
                    plagat: d.serial.obal.is_some(),
                    sezony,
                    diely: d
                        .diely
                        .iter()
                        .map(|x| DielVod {
                            id: x.id.clone(),
                            sezona: x.sezona,
                            cislo: x.cislo,
                            meno: x.meno.clone(),
                            trvanie_min: x.trvanie_s.map(|s| s / 60),
                        })
                        .collect(),
                };
                self.vod.detail_serialu = Some(d);
                u
            }),
        };
        match u {
            Ok(u) => (self.posli)(SpravaIptv::VodDetail(Some(Box::new(u)))),
            Err(e) => {
                self.zaznam(format!("IPTV: VOD detail – chyba ({})", druh_chyby(&e)));
                (self.posli)(SpravaIptv::VodDetail(None));
            }
        }
    }

    /// H82: úloha prehrávača pre stanicu – adresa zo zoznamu; zoznam z pamäte karty (bez adries): Xtream z prihlásenia
    /// a prípony prúdu, M3U `None` (počká na obnovu zo siete).
    fn uloha_stanice(&self, s: &lyra_iptv::StanicaIptv) -> Option<lyra_prud::UlohaPrudu> {
        let adresa = match s.adresa.odkaz() {
            "" => {
                let p = self.prihlasenie()?;
                let id: u64 = s.kluc.stanica.strip_prefix('x')?.parse().ok()?;
                p.adresa_prudu(id, self.pripona.as_deref().unwrap_or("ts"))
            }
            a => a.to_string(),
        };
        let mut u = lyra_prud::UlohaPrudu::nova(&adresa, Vec::new());
        u.nazov = Some(s.meno.clone());
        // H193: ručne zvolený jazyk pozeranej stanice (do jej prepnutia), inak inteligentný výber – poradie jazykov
        // Domova (predtým H80: jazyk zapamätaný natrvalo)
        u.jazyk_zvuku = self.jazyk_pozeranej.as_ref().filter(|(x, _)| *x == s.kluc).map(|(_, j)| j.clone());
        Some(u)
    }

    /// Logá staníc – stiahnuť a zmenšiť; chyby len spočítať do jedného riadka.
    fn loga(&mut self, stanice: &[usize], sirka: usize) {
        let Some(z) = self.zoznam.as_ref() else { return };
        let mut k = (self.vytvor)();
        let mut hotove = Vec::new();
        let mut chyb = 0usize;
        for &i in stanice {
            let Some(adresa) = z.stanice.get(i).and_then(|s| s.logo.clone()).filter(|a| !a.is_empty()) else {
                continue;
            };
            let plagat = k
                .otvor(&adresa)
                .and_then(|mut o| o.cele(NAJVIAC_BAJTOV_LOGA))
                .ok()
                .and_then(|b| orchidea_tv::s3::plagat_z_bajtov(&b, sirka));
            match plagat {
                Some(p) => hotove.push((i, p)),
                None => chyb += 1,
            }
        }
        if chyb > 0 {
            self.zaznam(format!("IPTV: logá – {chyb} sa nenačítalo"));
        }
        for (i, p) in hotove {
            (self.posli)(SpravaIptv::Logo(i, p));
        }
    }

    /// Zdroje a stav z karty; stanice zdroja poslednej stanice, inak prvého.
    fn otvor(&mut self) {
        self.nacitaj_z_karty();
        let posledny = self.stav.posledna.as_ref().map(|k| k.zdroj.clone());
        let zdroj = posledny
            .and_then(|id| self.zdroje.zdroj(&id).cloned())
            .or_else(|| self.zdroje.zdroje.first().cloned());
        let Some(zdroj) = zdroj else {
            self.zaznam("IPTV: žiadny zdroj".into());
            return (self.posli)(SpravaIptv::BezZdroja);
        };
        self.otvor_zdroj(zdroj);
    }

    /// Zdroje a stav z karty (stav sa zapíše pred načítaním, ak sa zmenil – nič sa nestratí).
    fn nacitaj_z_karty(&mut self) {
        self.uloz_stav();
        match ZoznamZdrojov::nacitaj(self.u.as_mut()) {
            Ok(z) => self.zdroje = z,
            Err(e) => self.zaznam(format!("IPTV: zdroje z karty – chyba ({})", druh_chyby(&e))),
        }
        match StavIptv::nacitaj(self.u.as_mut()) {
            Ok(s) => self.stav = s,
            Err(e) => self.zaznam(format!("IPTV: stav z karty – chyba ({})", druh_chyby(&e))),
        }
        match self.u.citaj(Zaznam::Historia) {
            Ok(b) => {
                self.historia = b.map(|b| historia_z_textu(&String::from_utf8_lossy(&b))).unwrap_or_default()
            }
            Err(_) => self.zaznam("IPTV: história z karty – chyba (karta)".into()),
        }
        match self.u.citaj(Zaznam::OblubeneVod) {
            Ok(b) => {
                self.oblubene_vod =
                    b.map(|b| oblubene_vod_z_textu(&String::from_utf8_lossy(&b))).unwrap_or_default()
            }
            Err(_) => self.zaznam("IPTV: obľúbené filmy a seriály z karty – chyba (karta)".into()),
        }
        self.zmenene_oblubene_vod = false;
        match self.u.citaj(Zaznam::JazykyZvuku) {
            Ok(b) => {
                self.jazyky_zvuku =
                    b.map(|b| jazyky_z_textu(&String::from_utf8_lossy(&b))).unwrap_or_default()
            }
            Err(_) => self.zaznam("IPTV: jazyky zvuku z karty – chyba (karta)".into()),
        }
        self.zmeneny = false;
        self.zmenena_historia = false;
        // H193: trvalé jazyky zvuku staníc (H80) preč – pri odchode sa na kartu zapíše prázdny zoznam
        self.zmenene_jazyky = !self.jazyky_zvuku.is_empty();
        if self.zmenene_jazyky {
            self.zaznam(format!(
                "IPTV: zapamätané jazyky zvuku staníc ({}) zrušené – ručná voľba platí len do prepnutia stanice",
                self.jazyky_zvuku.len()
            ));
            self.jazyky_zvuku.clear();
        }
    }

    /// H83: skryté skupiny z karty (pri každom poslaní staníc – zmena z telefónu platí hneď; chyba = žiadne).
    fn skryte_skupiny(&mut self) -> Vec<String> {
        self.u.citaj(Zaznam::SkryteSkupiny).ok().flatten().map(|b| skupiny_z_textu(&b)).unwrap_or_default()
    }

    /// Zdroje pre obrazovku správy zdrojov (bez adries a hesiel).
    fn zdroje_vyberu(&self) -> Vec<ZdrojVyberu> {
        let aktivny = self.zdroj.as_ref().map(|d| d.id.as_str());
        self.zdroje
            .zdroje
            .iter()
            .map(|d| ZdrojVyberu {
                id: d.id.clone(),
                menovka: menovka_na_tv(d),
                xtream: d.zdroj.prihlasenie().is_some(),
                aktivny: aktivny == Some(d.id.as_str()),
            })
            .collect()
    }

    /// Odobratie zdroja: zo zoznamu aj zo stavu (obľúbené, posledná); zoznam sa zapíše **do oboch slotov**, aby
    /// heslo nezostalo v staršom slote na karte.
    fn odober_zdroj(&mut self, id: &str) {
        self.nacitaj_z_karty();
        if self.zdroje.odober(id).is_none() {
            return (self.posli)(SpravaIptv::Zdroje(self.zdroje_vyberu()));
        }
        self.stav.odober_zdroj(id);
        self.zmeneny = true;
        let zapis = self.zdroje.uloz(self.u.as_mut()).and_then(|()| self.zdroje.uloz(self.u.as_mut()));
        match zapis {
            Ok(()) => self.zaznam(format!("IPTV: zdroj {id} odobratý")),
            Err(e) => self.zaznam(format!("IPTV: odobratie zdroja – chyba ({})", druh_chyby(&e))),
        }
        self.uloz_stav();
        if self.zdroj.as_ref().is_some_and(|d| d.id == id) {
            self.zdroj = None;
            self.zoznam = None;
            if let Some(a) = &self.adresy_log {
                let mut a = adresy_log(a);
                a.0 += 1;
                a.1.clear();
            }
            self.nacitane = None;
            self.vod = Vod::default();
            // H82: program a obnova tohto zdroja preč
            self.epg.nastav_zdroj(None);
            self.obnova_gen += 1;
            self.obnovuje = false;
            self.pamat_text = None;
            self.odlozena_pamat = None;
            self.pocet_v_pamati = None;
            self.len_kategorie = false;
        }
        // H82: pamäť staníc odobratého zdroja z karty preč (H120: aj kategórie VOD; H131: obe, aj keď prvé zlyhá)
        if let Some(p) = self.pamat.as_mut()
            && zmaz_pamat_zdroja(p.as_mut(), id).is_err()
        {
            self.zaznam("IPTV: pamäť staníc – chyba (karta)".into());
        }
        (self.posli)(SpravaIptv::Zdroje(self.zdroje_vyberu()));
    }

    /// Stanice zdroja – z pamäte RAM, ak je ten istý zdroj stiahnutý nedávno; H82: inak hneď z pamäte karty
    /// a zo siete **na pozadí** (vlákno `iptv-obnova`) – vlákno IPTV ani obrazovka na sieť nečakajú.
    fn otvor_zdroj(&mut self, zdroj: lyra_iptv::ZdrojIptv) {
        // ten istý zdroj v pamäti RAM → stanice hneď (po platnosti obnova zo siete na pozadí)
        if let (Some(z), Some(d)) = (&self.zoznam, &self.zdroj)
            && d.id == zdroj.id
        {
            let mut u = udaje_stanic(
                &menovka_na_tv(&zdroj),
                z,
                &self.stav,
                &self.historia,
                zdroj.zdroj.prihlasenie().is_some(),
            );
            let pred = self.nacitane.map(|t| t.elapsed());
            match pred {
                Some(t) => self.zaznam(format!("IPTV: stanice z pamäte (pred {} min)", t.as_secs() / 60)),
                // H82: kategórie bez staníc – stanice sa ešte sťahujú (obnova beží, druhá sa nespustí)
                None if self.len_kategorie => {
                    self.zaznam("IPTV: kategórie z pamäte – stanice sa sťahujú".into())
                }
                None => self.zaznam("IPTV: stanice z pamäte karty".into()),
            }
            skry_skupiny(&mut u, &self.skryte_skupiny());
            (self.posli)(SpravaIptv::Stanice(Box::new(u)));
            if pred.is_none_or(|t| t >= PLATNOST_STANIC) && !self.obnovuje {
                self.spusti_obnovu(zdroj);
            }
            return;
        }
        // H139 (nález H138 d7): odložený zoznam patrí zdroju – pri inom zdroji preč (ten istý zdroj z karty ho drží,
        // H135: rovnaký menší zoznam po návrate sa uloží)
        if self.zdroj.as_ref().is_none_or(|d| d.id != zdroj.id) {
            self.odlozena_pamat = None;
        }
        // H82: pamäť karty (zoznam minulého otvorenia) → obrazovka hneď, obnova zo siete na pozadí
        let t0 = std::time::Instant::now();
        let ulozene = self.pamat.as_mut().and_then(|p| p.citaj(&zdroj.id).ok().flatten());
        let pamat = ulozene.as_deref().and_then(pamat_zo_suboru).and_then(|t| {
            let (z, pripona) = zoznam_z_pamate(&t, &zdroj)?;
            Some((z, pripona, t))
        });
        // H139 (d2): počet staníc pamäte na karte – s ním sa porovná obnova zo siete
        self.pocet_v_pamati = pamat.as_ref().map(|(z, _, _)| z.stanice.len()).filter(|n| *n > 0);
        match pamat {
            Some((z, pripona, text)) if !z.stanice.is_empty() => {
                self.zaznam(format!(
                    "IPTV: stanice z pamäte karty – {} staníc, {} skupín, {} ms; obnova zo siete na pozadí",
                    z.stanice.len(),
                    z.skupiny.len(),
                    t0.elapsed().as_millis()
                ));
                self.pripona = pripona;
                self.nastav_stanice(zdroj.clone(), z, Some(text), true);
                self.nacitane = None;
            }
            _ => {
                // nič na kreslenie – obrazovka čaká (kategórie Xtream prídu hneď po svojej požiadavke); logá
                // a program staršieho zoznamu preč
                if let Some(a) = &self.adresy_log {
                    let mut a = adresy_log(a);
                    a.0 += 1;
                    a.1.clear();
                }
                self.epg.nastav_zdroj(None);
                self.zdroj = Some(zdroj.clone());
                self.zoznam = None;
                self.pamat_text = None;
                self.len_kategorie = false;
                self.vod = Vod::default();
            }
        }
        self.spusti_obnovu(zdroj);
    }

    /// H82: stanice zdroja zo siete vo vlákne `iptv-obnova`; výsledok (aj kategórie Xtream vopred) príde ako
    /// [`PrikazIptv::Obnova`]. Starší výsledok (iný zdroj medzitým) sa zahodí podľa generácie.
    fn spusti_obnovu(&mut self, zdroj: lyra_iptv::ZdrojIptv) {
        self.obnova_gen += 1;
        self.obnovuje = true;
        let generacia = self.obnova_gen;
        let (Some(ja), vytvor) = (self.ja.clone(), std::sync::Arc::clone(&self.vytvor)) else {
            // bez kanála sebe (nemá nastať) – po starom v tomto vlákne
            let mut k = (self.vytvor)();
            let (vysledok, kategorie_ms, stanice_ms) = obnov_stanice(&mut k, &zdroj, &|_| {});
            let spojenia = k.spojenia();
            return self.po_obnove(KrokObnovy::Stanice {
                generacia,
                zdroj,
                vysledok: Box::new(vysledok),
                kategorie_ms,
                stanice_ms,
                spojenia,
            });
        };
        let spustene = std::thread::Builder::new().name("iptv-obnova".into()).spawn(move || {
            let mut k = vytvor();
            let ja_k = ja.clone();
            let (vysledok, kategorie_ms, stanice_ms) = obnov_stanice(&mut k, &zdroj, &|skupiny| {
                let _ =
                    ja_k.send(PrikazIptv::Obnova(Obnova::nova(KrokObnovy::Kategorie { generacia, skupiny })));
            });
            let spojenia = k.spojenia();
            drop(k);
            let vysledok = Box::new(vysledok);
            let krok = KrokObnovy::Stanice { generacia, zdroj, vysledok, kategorie_ms, stanice_ms, spojenia };
            let _ = ja.send(PrikazIptv::Obnova(Obnova::nova(krok)));
        });
        if spustene.is_err() {
            self.obnovuje = false;
            self.zaznam("IPTV: obnova staníc – vlákno sa nespustilo".into());
        }
    }

    /// H82: výsledok obnovy zo siete. Zoznam bez zmeny na obrazovke = žiadne kreslenie (len adresy prúdov
    /// a programu do pamäte vlákna); zmena = nové stanice na obrazovku a do pamäte karty.
    fn po_obnove(&mut self, k: KrokObnovy) {
        match k {
            KrokObnovy::Koniec => {}
            KrokObnovy::Vod { zdroj, druh, vysledok, ms, pokusov, siet } => {
                self.po_vsetkych(zdroj, druh, vysledok, (ms, pokusov, siet))
            }
            KrokObnovy::Kategorie { generacia, skupiny } => {
                // kategórie najprv – len keď obrazovka ešte nič nemá
                if generacia != self.obnova_gen || self.zoznam.is_some() || skupiny.is_empty() {
                    return;
                }
                let Some(zdroj) = self.zdroj.clone() else { return };
                let z = ZoznamIptv { zdroj: zdroj.id.clone(), skupiny, ..ZoznamIptv::default() };
                self.zaznam(format!("IPTV: kategórie zo siete ({}) – stanice sa sťahujú", z.skupiny.len()));
                let mut u = udaje_stanic(&menovka_na_tv(&zdroj), &z, &self.stav, &self.historia, true);
                skry_skupiny(&mut u, &self.skryte_skupiny());
                self.zoznam = Some(std::sync::Arc::new(z));
                self.len_kategorie = true;
                (self.posli)(SpravaIptv::Stanice(Box::new(u)));
            }
            KrokObnovy::Stanice { generacia, zdroj, vysledok, kategorie_ms, stanice_ms, spojenia } => {
                if generacia != self.obnova_gen {
                    return;
                }
                self.obnovuje = false;
                let nic_na_obrazovke = self.zoznam.is_none() || self.len_kategorie;
                match *vysledok {
                    // prázdny zoznam = chyba zoznamu (C: „zoznam je prázdny alebo sa nedá prečítať“)
                    Ok((z, _)) if z.stanice.is_empty() => {
                        self.zaznam(format!("IPTV: stanice zdroja {} – prázdny zoznam", zdroj.id));
                        if nic_na_obrazovke {
                            self.zoznam = None;
                            self.len_kategorie = false;
                            let druh = orchidea_tv::iptv::DruhChybyIptv::Zoznam;
                            (self.posli)(SpravaIptv::ChybaStanic { druh, zdroj: menovka_na_tv(&zdroj) });
                        }
                    }
                    Ok((z, pripona)) => {
                        let text = pamat_na_text(&zdroj, &z, pripona);
                        let zmena = nic_na_obrazovke || self.pamat_text.as_deref() != Some(text.as_str());
                        self.zaznam(format!(
                            "IPTV: obnova zo siete – kategórie {kategorie_ms} ms, stanice {stanice_ms} ms ({}), \
                             zmena {}",
                            z.stanice.len(),
                            if zmena { "áno" } else { "nie" }
                        ));
                        if let Some(p) = pripona {
                            self.pripona = Some(p.to_string());
                        }
                        // H131 (nález H129 d2): zoznam s výrazne menej stanicami (skrátený – telo bez
                        // close_notify) na obrazovku ide, ale pamäť staníc na karte neprepíše; H135 (nález H134
                        // d1): len pri tele bez close_notify, a rovnaký zoznam druhý raz po sebe sa uloží
                        let iny_text = self.pamat_text.as_deref() != Some(text.as_str());
                        // H139 (nález H138 d2): s pamäťou na karte, nie so zobrazeným (možno skráteným) zoznamom
                        let predtym = pocet_pred_obnovou(
                            self.pocet_v_pamati,
                            self.zoznam.as_ref().map(|z| z.stanice.len()),
                        );
                        let pocet = z.stanice.len();
                        let odtlacok = odtlacok_pamate(&text);
                        let opakovany = self.odlozena_pamat == Some(odtlacok);
                        let rozhodnutie = pamat_po_obnove(
                            iny_text,
                            predtym,
                            z.stanice.len(),
                            z.bez_close_notify,
                            opakovany,
                        );
                        let ulozit = rozhodnutie == PamatPoObnove::Ulozit;
                        if rozhodnutie == PamatPoObnove::Odlozit {
                            self.zaznam(format!(
                                "IPTV: pamäť staníc sa neprepíše – staníc ubudlo ({} → {}), telo bez \
                                 close_notify; rovnaký zoznam pri ďalšej obnove sa uloží",
                                predtym.unwrap_or(0),
                                z.stanice.len()
                            ));
                        } else if opakovany {
                            self.zaznam(format!(
                                "IPTV: pamäť staníc – menší zoznam ({}) prišiel druhý raz po sebe, ukladá sa",
                                z.stanice.len()
                            ));
                        }
                        self.odlozena_pamat = (rozhodnutie == PamatPoObnove::Odlozit).then_some(odtlacok);
                        if zmena {
                            self.nove_stanice(zdroj, z, spojenia);
                        } else {
                            // bez zmeny na obrazovke: adresy prúdov a programu (z pamäte karty neboli), logá
                            self.zaznam(format!(
                                "IPTV: {} staníc, {} skupín, odchýlok {}{}",
                                z.stanice.len(),
                                z.skupiny.len(),
                                z.odchylky.len(),
                                crate::doplnky::text_spojeni(spojenia)
                            ));
                            let z = std::sync::Arc::new(z);
                            if let Some(a) = &self.adresy_log {
                                adresy_log(a).1 = z
                                    .stanice
                                    .iter()
                                    .map(|s| s.logo.clone().filter(|x| !x.is_empty()))
                                    .collect();
                            }
                            self.epg.nastav_zdroj(Some(zdroj_epg(self.generacia, &zdroj, &z, true)));
                            self.zdroj = Some(zdroj);
                            self.zoznam = Some(z);
                            self.z_pamate = false;
                            self.nacitane = Some(std::time::Instant::now());
                        }
                        if ulozit {
                            self.uloz_pamat(&text);
                            self.pocet_v_pamati = Some(pocet);
                        }
                        self.pamat_text = Some(text);
                        if let Some(k) = self.cakajuci_prehraj.take()
                            && let Some(i) =
                                self.zoznam.as_ref().and_then(|z| z.stanice.iter().position(|s| s.kluc == k))
                        {
                            self.prikaz(PrikazIptv::Prehraj(i));
                        }
                    }
                    Err(e) => {
                        let d = druh_chyby(&e);
                        if nic_na_obrazovke {
                            self.zaznam(format!("IPTV: stanice zdroja {} – chyba ({d})", zdroj.id));
                            self.zoznam = None;
                            self.len_kategorie = false;
                            (self.posli)(SpravaIptv::ChybaStanic {
                                druh: druh_chyby_iptv(&e),
                                zdroj: menovka_na_tv(&zdroj),
                            });
                        } else {
                            // obrazovka ostáva so zoznamom z pamäte; znova pri ďalšom otvorení
                            self.zaznam(format!(
                                "IPTV: obnova zo siete – chyba ({d}), ostáva zoznam z pamäte karty"
                            ));
                            if self.cakajuci_prehraj.take().is_some() {
                                self.zaznam("IPTV: stanica sa neprehrá – zoznam zo siete nie je".into());
                            }
                        }
                    }
                }
            }
        }
    }

    /// H82: pamäť staníc zdroja na kartu (len pri zmene obsahu).
    fn uloz_pamat(&mut self, text: &str) {
        let Some(id) = self.zdroj.as_ref().map(|d| d.id.clone()) else { return };
        let Some(p) = self.pamat.as_mut() else { return };
        let b = pamat_na_subor(text);
        if b.len() > NAJVIAC_PAMATE {
            return self.zaznam("IPTV: pamäť staníc – zoznam je priveľký, neuloží sa".into());
        }
        let t0 = std::time::Instant::now();
        match p.zapis(&id, &b) {
            Ok(()) => self.zaznam(format!(
                "IPTV: pamäť staníc uložená ({} KiB, {} ms)",
                b.len().div_ceil(1024),
                t0.elapsed().as_millis()
            )),
            Err(_) => self.zaznam("IPTV: pamäť staníc – chyba (karta)".into()),
        }
    }

    /// Overí zdroj stiahnutím staníc; až potom ho uloží na kartu.
    fn pridaj(&mut self, z: &ZadanyZdroj) {
        let (menovka, zdroj) = match zdroj_zo_zadania(z) {
            Ok(x) => x,
            Err(c) => return (self.posli)(SpravaIptv::ChybaZdroja(c)),
        };
        let mut zdroje = self.zdroje.clone();
        let novy = match zdroje.pridaj(&menovka, zdroj) {
            Ok(n) => n.clone(),
            Err(e) => {
                self.zaznam(format!("IPTV: pridanie zdroja – chyba ({})", druh_chyby(&e)));
                return (self.posli)(SpravaIptv::ChybaZdroja(chyba_zdroja(&e)));
            }
        };
        let mut k = (self.vytvor)();
        let (stanice, pripona) = match obnov_stanice(&mut k, &novy, &|_| {}).0 {
            Ok(s) => s,
            Err(e) => {
                self.zaznam(format!("IPTV: overenie zdroja – chyba ({})", druh_chyby(&e)));
                return (self.posli)(SpravaIptv::ChybaZdroja(chyba_zdroja(&e)));
            }
        };
        if let Err(e) = zdroje.uloz(self.u.as_mut()) {
            self.zaznam(format!("IPTV: uloženie zdroja – chyba ({})", druh_chyby(&e)));
            return (self.posli)(SpravaIptv::ChybaZdroja(ChybaZdroja::Zoznam));
        }
        self.zdroje = zdroje;
        self.zaznam(format!("IPTV: zdroj {} pridaný", novy.id));
        // H82: iná obnova (starší zdroj) sa zahodí; zoznam aj do pamäte karty
        self.obnova_gen += 1;
        self.obnovuje = false;
        self.pripona = pripona.map(String::from);
        let text = pamat_na_text(&novy, &stanice, pripona);
        let pocet = stanice.stanice.len();
        self.odlozena_pamat = None;
        self.nove_stanice(novy, stanice, k.spojenia());
        self.uloz_pamat(&text);
        self.pocet_v_pamati = Some(pocet);
        self.pamat_text = Some(text);
    }

    /// `spojenia` – H59: odpovede na novom a znovu použitom spojení pri načítaní staníc (do záznamu len čísla).
    fn nove_stanice(&mut self, zdroj: lyra_iptv::ZdrojIptv, z: ZoznamIptv, spojenia: (usize, usize)) {
        let skupin = z.skupiny.len();
        self.zaznam(format!(
            "IPTV: {} staníc, {skupin} skupín, odchýlok {}{}",
            z.stanice.len(),
            z.odchylky.len(),
            crate::doplnky::text_spojeni(spojenia)
        ));
        self.nastav_stanice(zdroj, z, None, false);
        self.nacitane = Some(std::time::Instant::now());
    }

    /// H82: nový zoznam staníc na obrazovku (zo siete alebo z pamäte karty): nová generácia log a programu.
    fn nastav_stanice(
        &mut self,
        zdroj: lyra_iptv::ZdrojIptv,
        z: ZoznamIptv,
        text: Option<String>,
        z_pamate: bool,
    ) {
        let vod = zdroj.zdroj.prihlasenie().is_some();
        let mut u = udaje_stanic(&menovka_na_tv(&zdroj), &z, &self.stav, &self.historia, vod);
        skry_skupiny(&mut u, &self.skryte_skupiny());
        // H202: obľúbené filmy a seriály tohto zdroja
        u.oblubene_vod =
            self.oblubene_vod.iter().filter(|(z, _, _)| *z == zdroj.id).map(|&(_, d, id)| (d, id)).collect();
        let z = std::sync::Arc::new(z);
        // H45: adresy log nového zoznamu (pred správou so stanicami – relácia si logá vypýta hneď)
        if let Some(a) = &self.adresy_log {
            let mut a = adresy_log(a);
            a.0 += 1;
            a.1 = z.stanice.iter().map(|s| s.logo.clone().filter(|x| !x.is_empty())).collect();
        }
        self.generacia += 1;
        self.epg.nastav_zdroj(Some(zdroj_epg(self.generacia, &zdroj, &z, !z_pamate)));
        if text.is_some() {
            self.pamat_text = text;
        }
        // **H253 (vlastník 12. 12.: VOD Filmy → Všetky 9–10 s):** obnova staníc toho istého zdroja (zo siete po
        // pamäti karty, každé otvorenie Živej TV) už nezahodí VOD v pamäti – katalóg „Všetky“ (41 247 titulov,
        // denník 12. 12. 17:10: 8540 ms) sa v behu stiahne raz a platí [`PLATNOST_VOD`] ako kategórie; iný zdroj
        // alebo staršia pamäť = preč ako doteraz
        let ten_isty = self.zdroj.as_ref().is_some_and(|d| d.id == zdroj.id)
            && self
                .vod
                .kategorie
                .as_ref()
                .is_none_or(|(z, _, _, t)| *z == zdroj.id && t.elapsed() < PLATNOST_VOD);
        self.zdroj = Some(zdroj);
        self.zoznam = Some(z);
        self.z_pamate = z_pamate;
        self.len_kategorie = false;
        if !ten_isty {
            self.vod = Vod::default();
        }
        (self.posli)(SpravaIptv::Stanice(Box::new(u)));
    }

    /// H202: obľúbené filmy a seriály otvoreného zdroja (druh, id v poradí pridania).
    fn oblubene_vod_zdroja(&self) -> Vec<(orchidea_tv::iptv::DruhVod, u64)> {
        let Some(zdroj) = self.zdroj.as_ref().map(|z| z.id.as_str()) else { return Vec::new() };
        self.oblubene_vod.iter().filter(|(z, _, _)| z == zdroj).map(|&(_, d, id)| (d, id)).collect()
    }

    /// Stav na kartu len pri zmene (odchod z IPTV, koniec hostiteľa).
    fn uloz_stav(&mut self) {
        if self.zmenene_jazyky {
            let t = jazyky_na_text(&self.jazyky_zvuku);
            match self.u.zapis(Zaznam::JazykyZvuku, t.as_bytes()) {
                Ok(()) => self.zmenene_jazyky = false,
                Err(_) => self.zaznam("IPTV: jazyky zvuku – chyba (karta)".into()),
            }
        }
        if self.zmenene_oblubene_vod {
            let t = oblubene_vod_na_text(&self.oblubene_vod);
            match self.u.zapis(Zaznam::OblubeneVod, t.as_bytes()) {
                Ok(()) => self.zmenene_oblubene_vod = false,
                Err(_) => self.zaznam("IPTV: obľúbené filmy a seriály – chyba (karta)".into()),
            }
        }
        if self.zmenena_historia {
            let t = historia_na_text(&self.historia);
            match self.u.zapis(Zaznam::Historia, t.as_bytes()) {
                Ok(()) => self.zmenena_historia = false,
                Err(_) => self.zaznam("IPTV: história – chyba (karta)".into()),
            }
        }
        if !self.zmeneny {
            return;
        }
        match self.stav.uloz(self.u.as_mut()) {
            Ok(()) => {
                self.zmeneny = false;
                self.zaznam("IPTV: stav uložený".into());
            }
            Err(e) => self.zaznam(format!("IPTV: stav – chyba ({})", druh_chyby(&e))),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Relácia obrazoviek IPTV (C) v procese `klic --tv`
// ---------------------------------------------------------------------------------------------------------------

/// Obrazovka IPTV.
pub enum ObrazovkaIptv {
    /// čaká na vlákno (zdroje z karty, stanice zo siete)
    Ziadna,
    Pridanie(Box<orchidea_tv::iptv::PridanieZdroja>),
    /// C 52af06a: Živá TV v novom rozložení (ľavé menu, stĺpec kategórií, mriežka staníc)
    Stanice(Box<orchidea_tv::iptv::ZivaTv>),
    /// stanice uloženého zdroja sa nenačítali (C 77331f3): Skúsiť znova · Pridať zdroj · Späť
    Chyba(Box<orchidea_tv::iptv::ChybaIptv>),
    /// VOD: detail filmu alebo seriálu (C 25cce2f)
    DetailVod(Box<orchidea_tv::iptv::DetailVod>),
    /// správa zdrojov (C b804e59): otvoriť, odobrať, pridať
    Zdroje(Box<orchidea_tv::iptv::SpravaZdrojov>),
}

/// H57-3: tieň podložiek ľavého menu za jeho šírkou (body; C 1235af3 – `LaveMenu::oblast` pri názvoch).
const TIEN_MENU: f32 = 40.0;

/// **H96 – menu bez OK** (vlastník 7. 12. 21:01, C 745fcec): pokoj Živej TV (`ZivaTv::potrebny_pokoj`) okrem Hľadať
/// (klávesnica by vzala klávesy – C). H120 (vlastník 8. 12., bod 20): aj Filmy a Seriály – sú v tej istej obrazovke
/// (kategórie VOD v stĺpci, zameranie ostáva v menu).
fn pokoj_zivej(z: &orchidea_tv::iptv::ZivaTv) -> Option<u32> {
    use orchidea_tv::iptv::CastIptv as C;
    if matches!(z.menu().zamerana(), Some(C::Hladat)) {
        return None;
    }
    z.potrebny_pokoj()
}

/// H120 (bod 24): krok s časťami Živej TV po udalosti (časti obrazovky, inak celá oblasť `p`).
fn krok_casti(z: &orchidea_tv::iptv::ZivaTv, p: orchidea_tv::navigacia::Obdlznik) -> KrokIptv {
    KrokIptv::KresliOblast(match z.casti_prekreslenia() {
        [] => vec![p],
        c => c.to_vec(),
    })
}

/// Čo má hostiteľ urobiť po kroku relácie.
#[derive(Debug)]
pub enum KrokIptv {
    Nic,
    Kresli,
    /// H57-4: len ľavé menu Živej TV sa pohlo – pás menu na uloženom obsahu ([`RelaciaIptv::kresli_menu`]); keď
    /// ho relácia nedá, celé kreslenie
    KresliMenu,
    /// H57-3 (C 1f9de5d, e2b4f43): v Živej TV alebo knižnici VOD sa zmenili len časti (body; z obrazovky po každom
    /// klávese – zlúčené klávesy ich spoja) – výrezy z [`RelaciaIptv::kresli_casti`]
    KresliOblast(Vec<orchidea_tv::navigacia::Obdlznik>),
    /// živá stanica – prehrávač (`klic --prehraj --prud`), alebo ďalšia úloha bežiacemu prehrávaču
    Prehraj(Box<lyra_prud::UlohaPrudu>),
    /// VOD – film alebo diel v prehrávači S3 (`klic --prehraj --s3`), titul pre hlásenie pozretého a zapamätaná
    /// cesta servera zdroja (H413)
    PrehrajVod(Box<lyra_prud::UlohaS3>, Option<crate::pozrete::Titul>, Option<lyra_prud::s3::PokusVod>),
    /// späť na Domov
    Zavriet,
}

/// Výsledok kroku relácie: príkazy pre vlákno, riadky do záznamu a krok hostiteľa.
#[derive(Debug)]
pub struct VysledokIptv {
    pub krok: KrokIptv,
    pub prikazy: Vec<PrikazIptv>,
    pub zaznam: Vec<String>,
}

impl VysledokIptv {
    fn nic() -> VysledokIptv {
        VysledokIptv { krok: KrokIptv::Nic, prikazy: Vec::new(), zaznam: Vec::new() }
    }
}

/// Relácia IPTV: obrazovky C, čas pre „teraz/ďalej“ a posledná prehrávaná stanica (prepínanie CH+/CH−).
pub struct RelaciaIptv {
    pub obrazovka: ObrazovkaIptv,
    stupnica: orchidea_vzhlad::miery::StupnicaTv,
    mierka: f32,
    /// čas (s od 1970, UTC) a posun miestneho času – raz za minútu od hostiteľa
    cas: Option<(i64, i32)>,
    /// index prehrávanej stanice (pre CH+/CH−)
    pub prehravana: Option<usize>,
    /// **H202:** titul posledného vypýtaného detailu VOD (druh, id) – ☰ v detaile (Obľúbené filmy a seriály)
    detail_vod: Option<(orchidea_tv::iptv::DruhVod, u64)>,
    /// H120: stanica práve hrá (hostiteľ – `prehraj_prud`); číslo hrajúcej stanice ju nespúšťa znova
    pub hra: bool,
    /// čísla a mená staníc (index → číslo, meno) pre voľbu číslom z ovládača
    cisla: Vec<u32>,
    mena: Vec<String>,
    /// rozpísané číslo stanice: hodnota, počet číslic, čas poslednej číslice
    cislo: Option<(u32, u8, std::time::Instant)>,
    /// obrazovky pod VOD (zoznam staníc, knižnica pod detailom) – Späť sa vráti
    spat: Vec<ObrazovkaIptv>,
    /// id zdrojov v poradí obrazovky správy zdrojov
    id_zdrojov: Vec<String>,
    /// H57-4 (C 1faeb5e): obsah Živej TV pod pásom ľavého menu a podložky menu – len kým je menu zamerané
    /// (`crate::pas_menu`, ako S3 a Doplnky)
    pas_menu: Option<crate::pas_menu::PasMenu>,
    /// H57-6 (C c3e3007): kreslič Živej TV a knižnice VOD – plátno a písmo sa znova použijú
    kreslic: Option<orchidea_vzhlad::kreslic::Kreslic>,
    /// H62: obraz na televízore (hostiteľ ho po prenose vráti – [`RelaciaIptv::vrat_kreslic`]; výrezy a pás menu
    /// sa doň dopĺňajú) a (verzia obrazovky, vzhľad), pre ktoré platí; meta čakajúca na vrátenie
    obraz: Option<orchidea_vzhlad::kreslic::Kreslic>,
    obraz_meta: Option<(u64, String)>,
    cakajuci_meta: Option<(u64, String)>,
    /// H62 (A 7488953200, C 5020d9f): obrazy obrazoviek v zásobníku (verzia, vzhľad, obraz) – najviac
    /// [`OBRAZOV_V_ZASOBNIKU`]; pri návrate s rovnakou verziou sa len prenesú
    obrazy: Vec<(u64, String, orchidea_vzhlad::kreslic::Kreslic)>,
    /// H62: návrat na obrazovku so zhodným obrazom – najbližšie kreslenie ho len vráti
    navrat: Option<(String, orchidea_vzhlad::kreslic::Kreslic)>,
    /// H42: plagáty VOD poslané vláknu, ktoré ešte neprišli (nový zoznam sa pošle len pri zmene)
    poslane_plagaty: Vec<(orchidea_tv::iptv::DruhVod, u64)>,
    /// H58: predčítanie VOD poslané vláknu
    poslane_predcitanie: Vec<(orchidea_tv::iptv::DruhVod, u64)>,
    /// H45: logá cez službu plagátov (celý zoznam s prioritou, len pri zmene); `false` = po starom (každé raz)
    loga_sluzbou: bool,
    /// H45: logá poslané službe, ktoré ešte neprišli
    poslane_loga: Vec<usize>,
    /// H82: viditeľné stanice poslané službe programu (program sa sťahuje len pre ne)
    poslane_viditelne: Vec<usize>,
    /// H82: zoznam staníc práve prišiel na obrazovku – (len kategórie, počet staníc) pre riadok hostiteľa
    nacitanie: Option<(bool, usize)>,
    /// H120 (bod 20): kategórie VOD v pamäti relácie – náhľad Filmov a Seriálov bez čakania na sieť
    vod_udaje: Option<orchidea_tv::iptv::UdajeVod>,
    /// H120: kategórie VOD vypýtané od vlákna (`VodOtvor`), ešte neprišli
    vod_caka: bool,
    /// H120: kategórie VOD vopred (`VodPredcitaj`) už vypýtané v tejto relácii
    vod_predcitane: bool,
    /// H120 (bod 23): hlásenie „číslo nie je v zozname“ (číslo, počet číslic, do kedy)
    cislo_hlasenie: Option<(u32, u8, std::time::Instant)>,
    /// **H171:** hlásenie „stanica nedostupná (server odmietol)“ v paneli čísla zoznamu – do kedy
    hlasenie_stanice: Option<std::time::Instant>,
    /// **H418:** jazyk posledného hlásenia o stanici – pre hlásenie, ktoré príde neskôr z vlákna (obsadený účet)
    jazyk_hlaseni: orchidea_tv::texty::Jazyk,
    /// **H171:** jednoznačné číslo stanice sa vyberie hneď, bez [`PAUZA_CISLA`] ([`jednoznacne_cislo`])
    cislo_hned: bool,
    /// **H131 (nález H129 D1):** zdroj (menovka) staníc v Živej TV – obnova toho istého zdroja vymení len údaje
    zdroj_stanic: Option<String>,
    /// H131: relácia poslala zmenu zdroja (`OtvorZdroj`, `Pridaj`, `OdoberZdroj` aktívneho) – ďalšie stanice sú
    /// iného zdroja (aj s tou istou menovkou): nová Živá TV, nie výmena údajov
    iny_zdroj: bool,
    /// H131: id aktívneho zdroja zo zoznamu zdrojov (odobratie aktívneho = iný zdroj)
    aktivny_zdroj: Option<String>,
    /// **H253 (vlastník 12. 12.: voľba IPTV „Spustiť stanicu automaticky“):** prvý zoznam staníc tejto relácie
    /// hneď spustí stanicu – poslednú pozeranú, inak prvú v poradí (najnižšie číslo); raz za otvorenie Živej TV
    spustit_automaticky: bool,
    /// **H421:** predošlá a terajšia prehrávaná stanica podľa čísla (tlačidlo Predošlá stanica – prepínanie medzi
    /// dvoma; číslo, nie index – nový zoznam staníc môže mať iné poradie)
    stanica_pred: Option<u32>,
    stanica_teraz: Option<u32>,
}

impl RelaciaIptv {
    /// **H421:** zapamätá zmenu prehrávanej stanice (CH±, číslo, výber zo zoznamu) – hostiteľ volá pri štarte
    /// vysielania a pred každým tlačidlom; predošlá je stanica pred poslednou zmenou.
    pub fn sleduj_stanicu(&mut self) {
        let teraz = self.prehravana.and_then(|i| self.cisla.get(i).copied());
        if teraz.is_some() && teraz != self.stanica_teraz {
            if self.stanica_teraz.is_some() {
                self.stanica_pred = self.stanica_teraz;
            }
            self.stanica_teraz = teraz;
        }
    }

    /// **H421:** tlačidlo Predošlá stanica (CEC Previous Channel, `KEY_LAST`) – index poslednej pozeranej stanice,
    /// ktorá sa stane prehrávanou (opätovné stlačenie vráti terajšiu); `None` = žiadna iná ešte nehrala alebo už nie je
    /// v zozname.
    pub fn predosla_stanica(&mut self) -> Option<usize> {
        self.sleduj_stanicu();
        let c = self.stanica_pred?;
        let i = self.cisla.iter().position(|&x| x == c)?;
        if self.prehravana == Some(i) {
            return None;
        }
        self.prehravana = Some(i);
        self.sleduj_stanicu();
        Some(i)
    }

    /// **H253:** voľba „Spustiť stanicu automaticky“ pre túto reláciu (otvorenie Živej TV z Domova).
    pub fn nastav_automaticky(&mut self, zapnute: bool) {
        self.spustit_automaticky = zapnute;
    }

    /// Nová relácia – vlákno načíta zdroje a stanice.
    pub fn nova(st: orchidea_vzhlad::miery::StupnicaTv, mierka: f32) -> (RelaciaIptv, Vec<PrikazIptv>) {
        let r = RelaciaIptv {
            obrazovka: ObrazovkaIptv::Ziadna,
            stupnica: st,
            mierka,
            cas: None,
            prehravana: None,
            stanica_pred: None,
            stanica_teraz: None,
            detail_vod: None,
            hra: false,
            cisla: Vec::new(),
            mena: Vec::new(),
            cislo: None,
            spat: Vec::new(),
            poslane_plagaty: Vec::new(),
            poslane_predcitanie: Vec::new(),
            loga_sluzbou: crate::plagaty::sluzba().is_some(),
            poslane_loga: Vec::new(),
            poslane_viditelne: Vec::new(),
            nacitanie: None,
            vod_udaje: None,
            vod_caka: false,
            vod_predcitane: false,
            cislo_hlasenie: None,
            hlasenie_stanice: None,
            jazyk_hlaseni: orchidea_tv::texty::Jazyk::default(),
            cislo_hned: true,
            zdroj_stanic: None,
            iny_zdroj: false,
            aktivny_zdroj: None,
            id_zdrojov: Vec::new(),
            pas_menu: None,
            kreslic: None,
            obraz: None,
            obraz_meta: None,
            cakajuci_meta: None,
            obrazy: Vec::new(),
            navrat: None,
            spustit_automaticky: false,
        };
        (r, vec![PrikazIptv::Otvor])
    }

    /// Obraz obrazovky (`None` = čaká sa na vlákno – ostáva Domov). H57-4: Živá TV bez menu (C
    /// `kresli_bez_menu`), menu nakreslí relácia; keď je menu zamerané, uloží obsah pod jeho pásom pre
    /// [`RelaciaIptv::kresli_menu`].
    pub fn kresli(
        &mut self,
        v: &orchidea_tv::kreslenie::Vzhlad,
    ) -> Option<orchidea_vzhlad::kreslic::Kreslic> {
        let vzhlad = crate::s3::kluc_vzhladu(v);
        // H62: návrat zo zásobníka s nezmeneným obrazom – len ho vrátiť (bez kreslenia)
        if let Some((vz, k)) = self.navrat.take()
            && vz == vzhlad
            && let Some(verzia) = self.verzia_obrazovky()
        {
            self.pas_menu = None;
            if let Some(stary) = self.obraz.take() {
                self.kreslic.get_or_insert(stary);
            }
            self.cakajuci_meta = Some((verzia, vzhlad));
            return Some(k);
        }
        if !matches!(self.obrazovka, ObrazovkaIptv::Stanice(_)) {
            self.pas_menu = None;
        }
        let m = self.mierka;
        let k = match &self.obrazovka {
            ObrazovkaIptv::Ziadna => None,
            ObrazovkaIptv::Pridanie(p) => Some(p.kresli(v, m)),
            ObrazovkaIptv::Stanice(z) => {
                // H57-6: bez menu do znova použitého kresliča (ten istý podklad v pamäti ako výrezy)
                let mut k = self
                    .kreslic
                    .take()
                    .unwrap_or_else(|| orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, m, 0));
                z.kresli_do(&mut k, v, false);
                let menu = z.menu();
                self.pas_menu = if menu.v_menu() {
                    crate::pas_menu::PasMenu::z_obrazovky(&k, menu.oblast(), self.pas_menu.take())
                } else {
                    None
                };
                menu.kresli_na(&mut k, v);
                Some(k)
            }
            ObrazovkaIptv::Chyba(c) => Some(c.kresli(v, m)),
            ObrazovkaIptv::DetailVod(d) => Some(d.kresli(v, m)),
            ObrazovkaIptv::Zdroje(z) => Some(z.kresli(v, m)),
        }?;
        // H62: nový obraz platí, keď ho hostiteľ vráti; dovtedy žiadny
        if let Some(stary) = self.obraz.take() {
            self.kreslic.get_or_insert(stary);
        }
        self.obraz_meta = None;
        self.cakajuci_meta = self.verzia_obrazovky().map(|x| (x, vzhlad));
        Some(k)
    }

    /// H62: hostiteľ vráti kreslič z [`RelaciaIptv::kresli`] po prenose – relácia ho drží ako obraz na televízore
    /// (výrezy a pás menu sa doň dopĺňajú; pri odchode do zásobníka sa uloží), predošlý obraz je kreslič na ďalšie
    /// kreslenie (H57-6).
    pub fn vrat_kreslic(&mut self, k: orchidea_vzhlad::kreslic::Kreslic) {
        if let Some(stary) = self.obraz.replace(k) {
            self.kreslic = Some(stary);
        }
        self.obraz_meta = self.cakajuci_meta.take();
    }

    /// H62: verzia obrazu aktuálnej obrazovky (C 5020d9f); `None` = obrazovka ju nemá (obraz sa neukladá).
    fn verzia_obrazovky(&self) -> Option<u64> {
        match &self.obrazovka {
            ObrazovkaIptv::Stanice(z) => Some(z.verzia_obrazu()),
            ObrazovkaIptv::DetailVod(d) => Some(d.verzia_obrazu()),
            _ => None,
        }
    }

    /// H62: výrez alebo pás menu aj do obrazu na televízore.
    fn dopln_obraz(&mut self, x0: usize, y0: usize, p: &orchidea_pismo::Platno) {
        let Some(k) = self.obraz.as_mut() else { return };
        let pw = k.p.sirka;
        if x0 + p.sirka > pw || y0 + p.vyska > k.p.vyska {
            self.obraz = None;
            self.obraz_meta = None;
            return;
        }
        for y in 0..p.vyska {
            let i = (y0 + y) * pw + x0;
            k.p.body[i..i + p.sirka].copy_from_slice(&p.body[y * p.sirka..(y + 1) * p.sirka]);
        }
    }

    /// H62: nová obrazovka nad aktuálnou – aktuálna ide do zásobníka, jej obraz (ak zodpovedá jej verzii) tiež.
    fn do_zasobnika(&mut self, nova: ObrazovkaIptv) {
        let verzia = self.verzia_obrazovky();
        if let (Some(k), Some((ver, vz))) = (self.obraz.take(), self.obraz_meta.take()) {
            if verzia == Some(ver) {
                if self.obrazy.len() >= crate::s3::OBRAZOV_V_ZASOBNIKU {
                    let (_, _, stary) = self.obrazy.remove(0);
                    self.kreslic.get_or_insert(stary);
                }
                self.obrazy.push((ver, vz, k));
            } else {
                self.kreslic.get_or_insert(k);
            }
        }
        let pod = std::mem::replace(&mut self.obrazovka, nova);
        if !matches!(pod, ObrazovkaIptv::Ziadna) {
            self.spat.push(pod);
        }
    }

    /// H57-4: po pohybe v zameranom ľavom menu Živej TV (obsah sa nezmenil) – menu na uloženom obsahu, len pás
    /// menu, podložky s tieňom z pamäte. Bod po bode rovnaké ako ten istý kus z [`RelaciaIptv::kresli`]. `None` =
    /// treba celé kreslenie.
    pub fn kresli_menu(
        &mut self,
        v: &orchidea_tv::kreslenie::Vzhlad,
    ) -> Option<(&orchidea_pismo::Platno, usize, usize)> {
        let ObrazovkaIptv::Stanice(z) = &self.obrazovka else { return None };
        if !z.menu().v_menu() {
            return None;
        }
        let (p, x0, y0) = self.pas_menu.as_mut()?.kresli(z.menu(), v)?;
        // H62: pás menu aj do obrazu na televízore
        if let Some(k) = self.obraz.as_mut() {
            let pw = k.p.sirka;
            if x0 + p.sirka <= pw && y0 + p.vyska <= k.p.vyska {
                for y in 0..p.vyska {
                    let i = (y0 + y) * pw + x0;
                    k.p.body[i..i + p.sirka].copy_from_slice(&p.body[y * p.sirka..(y + 1) * p.sirka]);
                }
            } else {
                self.obraz = None;
                self.obraz_meta = None;
            }
        }
        Some((p, x0, y0))
    }

    /// H57-3 (C 1f9de5d, e2b4f43): po kroku [`KrokIptv::KresliOblast`] len zmenené časti Živej TV alebo knižnice VOD
    /// – (obdĺžnik v bodoch, obraz) bod po bode ako tie isté kusy celého kreslenia. Časť cez pás ľavého menu Živej
    /// TV, zamerané menu alebo menu nad obsahom → `None` (celé kreslenie); Živá TV bez menu má ten istý podklad
    /// v pamäti ako celé kreslenie.
    pub fn kresli_casti(
        &mut self,
        v: &orchidea_tv::kreslenie::Vzhlad,
        casti: &[orchidea_tv::navigacia::Obdlznik],
    ) -> Option<Vec<(orchidea_tv::navigacia::Obdlznik, orchidea_pismo::Platno)>> {
        if casti.is_empty() {
            return None;
        }
        let m = self.mierka;
        // H57-6: do znova použitého kresliča (plátno a písmo)
        let mut kr = self
            .kreslic
            .take()
            .unwrap_or_else(|| orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, m, 0));
        let vyrezy = self.vyrezy(&mut kr, v, casti);
        self.kreslic = Some(kr);
        let vyrezy = vyrezy?;
        // H62: výrezy aj do obrazu na televízore – ten potom zodpovedá aktuálnej verzii obrazovky
        if self.obraz_meta.is_some() {
            for (r, p) in &vyrezy {
                self.dopln_obraz((r.x * m).round().max(0.0) as usize, (r.y * m).round().max(0.0) as usize, p);
            }
            let verzia = self.verzia_obrazovky();
            match (&mut self.obraz_meta, verzia) {
                (Some(meta), Some(x)) if self.obraz.is_some() => meta.0 = x,
                _ => self.obraz_meta = None,
            }
        }
        Some(vyrezy)
    }

    fn vyrezy(
        &self,
        kr: &mut orchidea_vzhlad::kreslic::Kreslic,
        v: &orchidea_tv::kreslenie::Vzhlad,
        casti: &[orchidea_tv::navigacia::Obdlznik],
    ) -> Option<Vec<(orchidea_tv::navigacia::Obdlznik, orchidea_pismo::Platno)>> {
        match &self.obrazovka {
            ObrazovkaIptv::Stanice(z) => {
                // nezamerané menu kreslí len svoj pás s tieňom podložiek (C 1235af3: `sirka() + 40`; `oblast()` je
                // pri ikonách široká kvôli bubline zameraného menu); menu nad obsahom (celá obrazovka) → celé
                let menu = z.menu();
                if menu.v_menu() || menu.oblast().w >= 1920.0 {
                    return None;
                }
                let pas = orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, menu.sirka() + TIEN_MENU, 1080.0);
                if casti.iter().any(|c| c.prekryva(&pas)) {
                    return None;
                }
                Some(z.kresli_casti_do(kr, v, casti, false))
            }
            _ => None,
        }
    }

    /// Píše sa text (pole zdroja alebo hľadanie) – kláves je znak, číslica ako v SMS.
    pub fn pise_text(&self) -> bool {
        match &self.obrazovka {
            ObrazovkaIptv::Pridanie(p) => p.zadanie().is_some(),
            ObrazovkaIptv::Stanice(z) => z.pise_text(),
            ObrazovkaIptv::Ziadna
            | ObrazovkaIptv::Chyba(_)
            | ObrazovkaIptv::DetailVod(_)
            | ObrazovkaIptv::Zdroje(_) => false,
        }
    }

    /// Kláves ovládača alebo klávesnice.
    pub fn kluc(&mut self, k: orchidea_tv::Kluc) -> VysledokIptv {
        // H62: návrat platí len pre kreslenie hneď po ňom
        self.navrat = None;
        let pred = self.verzia_obrazovky();
        let druh = std::mem::discriminant(&self.obrazovka);
        let zasobnik = self.spat.len();
        let v = self.kluc_obrazovky(k);
        // H62: kláves bez kreslenia (OK otvorí detail, Prehrať) obraz nezmenil – obraz na televízore platí ďalej
        let teraz = self.verzia_obrazovky();
        if matches!(v.krok, KrokIptv::Nic)
            && druh == std::mem::discriminant(&self.obrazovka)
            && zasobnik == self.spat.len()
            && let (Some(meta), Some(pred), Some(teraz)) = (self.obraz_meta.as_mut(), pred, teraz)
            && meta.0 == pred
        {
            meta.0 = teraz;
        }
        v
    }

    fn kluc_obrazovky(&mut self, k: orchidea_tv::Kluc) -> VysledokIptv {
        use orchidea_tv::iptv::{PrikazStanic, PrikazZdroja, UdalostStanic, UdalostZdroja};
        let mut v = VysledokIptv::nic();
        match &mut self.obrazovka {
            // čaká sa na vlákno – Späť a Domov odídu
            ObrazovkaIptv::Ziadna => {
                if matches!(k, orchidea_tv::Kluc::Spat | orchidea_tv::Kluc::Domov) {
                    self.zavri(&mut v);
                }
            }
            ObrazovkaIptv::Pridanie(p) => {
                let o = p.udalost(UdalostZdroja::Kluc(k));
                if o.prekresli.is_some() {
                    v.krok = KrokIptv::Kresli;
                }
                match o.prikaz {
                    Some(PrikazZdroja::Uloz(z)) => {
                        v.zaznam.push(format!("IPTV: overujem zdroj ({z:?})"));
                        v.prikazy.push(PrikazIptv::Pridaj(z));
                        self.iny_zdroj = true;
                        self.zabudni_vod();
                    }
                    Some(PrikazZdroja::ZrusOverenie) => v.zaznam.push("IPTV: overenie zrušené".into()),
                    Some(PrikazZdroja::Zavriet) => self.zavri(&mut v),
                    None => {}
                }
            }
            ObrazovkaIptv::DetailVod(d) => {
                if k == orchidea_tv::Kluc::Domov {
                    self.zavri(&mut v);
                    return v;
                }
                let o = d.udalost(orchidea_tv::iptv::UdalostDetailuVod::Kluc(k));
                if o.prekresli.is_some() {
                    v.krok = KrokIptv::Kresli;
                }
                match o.prikaz {
                    Some(orchidea_tv::iptv::PrikazDetailuVod::Prehraj) => {
                        v.prikazy.push(PrikazIptv::VodPrehraj(None))
                    }
                    Some(orchidea_tv::iptv::PrikazDetailuVod::PrehrajDiel(id)) => {
                        v.prikazy.push(PrikazIptv::VodPrehraj(Some(id)))
                    }
                    Some(orchidea_tv::iptv::PrikazDetailuVod::Zavriet) => self.spat_vod(&mut v),
                    // H202: ☰ v detaile – titul do Obľúbených filmov a seriálov (Živá TV pod detailom aj karta)
                    Some(orchidea_tv::iptv::PrikazDetailuVod::Oblubeny(ano)) => {
                        if let Some((druh, id)) = self.detail_vod {
                            self.oblubeny_vod(druh, id, ano);
                            v.prikazy.push(PrikazIptv::VodOblubeny(druh, id, ano));
                        }
                    }
                    None => {}
                }
            }
            ObrazovkaIptv::Zdroje(z) => {
                if k == orchidea_tv::Kluc::Domov {
                    self.zavri(&mut v);
                    return v;
                }
                let o = z.udalost(orchidea_tv::iptv::UdalostSpravyZdrojov::Kluc(k));
                if o.prekresli.is_some() {
                    v.krok = KrokIptv::Kresli;
                }
                use orchidea_tv::iptv::PrikazSpravyZdrojov as P;
                match o.prikaz {
                    // otvorený zdroj nahradí všetko pod správou (zoznam staníc sa načíta znova)
                    Some(P::Otvor(i)) => {
                        if let Some(id) = self.id_zdrojov.get(i).cloned() {
                            v.zaznam.push(format!("IPTV: otvoriť zdroj {id}"));
                            v.prikazy.push(PrikazIptv::OtvorZdroj(id));
                            self.spat.clear();
                            self.obrazovka = ObrazovkaIptv::Ziadna;
                            self.iny_zdroj = true;
                            self.zabudni_vod();
                        }
                    }
                    Some(P::Pridaj) => {
                        let p = orchidea_tv::iptv::PridanieZdroja::nova(self.stupnica);
                        self.do_zasobnika(ObrazovkaIptv::Pridanie(Box::new(p)));
                        v.krok = KrokIptv::Kresli;
                    }
                    Some(P::Odober(i)) => {
                        if let Some(id) = self.id_zdrojov.get(i).cloned() {
                            v.zaznam.push(format!("IPTV: odobrať zdroj {id}"));
                            // H131: odobratý aktívny zdroj – ďalšie stanice sú iného zdroja
                            self.iny_zdroj |= self.aktivny_zdroj.as_ref() == Some(&id);
                            self.zabudni_vod();
                            v.prikazy.push(PrikazIptv::OdoberZdroj(id));
                        }
                    }
                    Some(P::Zavriet) => self.spat_vod(&mut v),
                    None => {}
                }
            }
            ObrazovkaIptv::Chyba(c) => {
                if k == orchidea_tv::Kluc::Domov {
                    self.zavri(&mut v);
                    return v;
                }
                let o = c.kluc(k);
                if o.prekresli.is_some() {
                    v.krok = KrokIptv::Kresli;
                }
                match o.prikaz {
                    // znova načítať zdroje a stanice; obrazovka chyby ostáva, kým vlákno neodpovie
                    Some(orchidea_tv::iptv::PrikazChybyIptv::SkusitZnova) => {
                        v.zaznam.push("IPTV: skúsiť znova".into());
                        v.prikazy.push(PrikazIptv::Otvor);
                    }
                    Some(orchidea_tv::iptv::PrikazChybyIptv::PridatZdroj) => {
                        self.obrazovka = ObrazovkaIptv::Pridanie(Box::new(
                            orchidea_tv::iptv::PridanieZdroja::nova(self.stupnica),
                        ));
                        v.krok = KrokIptv::Kresli;
                    }
                    Some(orchidea_tv::iptv::PrikazChybyIptv::Spat) => self.zavri(&mut v),
                    None => {}
                }
            }
            ObrazovkaIptv::Stanice(z) => {
                if k == orchidea_tv::Kluc::Domov {
                    self.zavri(&mut v);
                    return v;
                }
                // číslica mimo hľadania = číslo stanice (H120: pri Filmoch a Seriáloch skok na písmeno v mriežke)
                if let orchidea_tv::Kluc::Cislica(c) = k
                    && !z.pise_text()
                    && z.vod().is_none()
                {
                    return self.cislica(c, std::time::Instant::now());
                }
                // H120 (bod 23): OK počas písania čísla = stanica s týmto číslom hneď
                if k == orchidea_tv::Kluc::Ok && self.cislo.is_some() {
                    return self.potvrd_cislo();
                }
                // H96 (menu bez OK): ▶ pred uplynutím pokoja – najprv náhľad zameranej časti, potom do obsahu
                // (H120: Filmy a Seriály bez kategórií VOD si ich vypýtajú)
                let mut prikaz_nahladu = None;
                let nahlad = k == orchidea_tv::Kluc::Vpravo && pokoj_zivej(z).is_some() && {
                    let o = z.udalost(UdalostStanic::Pokoj);
                    prikaz_nahladu = o.prikaz;
                    o.prekresli.is_some()
                };
                // H57-4: ▲/▼ v zameranom menu mení len menu (výber položky OK, ◀/▶ a ostatné kreslia celé)
                let menu_pred = z.menu().v_menu();
                let len_menu = menu_pred && matches!(k, orchidea_tv::Kluc::Hore | orchidea_tv::Kluc::Dole);
                let o = z.udalost(UdalostStanic::Kluc(k));
                if nahlad {
                    v.krok = KrokIptv::Kresli;
                }
                if let Some(p) = o.prekresli {
                    v.krok = if nahlad {
                        KrokIptv::Kresli
                    } else if len_menu && o.prikaz.is_none() && z.menu().v_menu() {
                        KrokIptv::KresliMenu
                    } else if o.prikaz.is_none() && !menu_pred && !z.menu().v_menu() {
                        // H57-3: pohyb v mriežke a kategóriách – len zmenená oblasť (menu zamerané alebo zameranie
                        // do menu či z neho: celé, kvôli pásu menu)
                        KrokIptv::KresliOblast(match z.casti_prekreslenia() {
                            [] => vec![p],
                            c => c.to_vec(),
                        })
                    } else {
                        KrokIptv::Kresli
                    };
                }
                let prikaz = o.prikaz;
                self.ziadosti(&mut v);
                if let Some(PrikazStanic::Vod(druh)) = prikaz_nahladu {
                    self.kategorie_vod(druh, &mut v);
                }
                match prikaz {
                    Some(PrikazStanic::Prehraj(i)) => {
                        self.prehravana = Some(i);
                        v.prikazy.push(PrikazIptv::Prehraj(i));
                    }
                    Some(PrikazStanic::Oblubena(i, ano)) => v.prikazy.push(PrikazIptv::Oblubena(i, ano)),
                    Some(PrikazStanic::Hladaj(t)) => v.prikazy.push(PrikazIptv::Hladaj(t)),
                    // H120: Filmy a Seriály v Živej TV bez kategórií VOD – z pamäte relácie, inak od vlákna
                    Some(PrikazStanic::Vod(druh)) => self.kategorie_vod(druh, &mut v),
                    Some(PrikazStanic::VodDetail(druh, id)) => {
                        // H202: ktorý titul je v detaile (☰ – Obľúbené)
                        self.detail_vod = Some((druh, id));
                        v.prikazy.push(PrikazIptv::VodDetail(druh, id))
                    }
                    Some(PrikazStanic::VodHladaj(druh, t)) => v.prikazy.push(PrikazIptv::VodHladaj(druh, t)),
                    Some(PrikazStanic::VodOblubeny(druh, id, ano)) => {
                        v.prikazy.push(PrikazIptv::VodOblubeny(druh, id, ano))
                    }
                    // C 52af06a: príkazy ľavého menu Živej TV
                    // História otvára obrazovka sama (C b5dc64f) – príkaz už nechodí
                    Some(PrikazStanic::Historia) => {}
                    Some(PrikazStanic::Zdroje) => {
                        let o = self.otvor_spravu_zdrojov();
                        v.zaznam.extend(o.zaznam);
                        v.prikazy.extend(o.prikazy);
                    }
                    // ikony / názvy – jedna voľba pre všetky aplikácie; na kartu ju uloží vlákno
                    Some(PrikazStanic::MenuRozbalene(b)) => v.prikazy.push(PrikazIptv::LaveMenu(b)),
                    Some(PrikazStanic::Zavriet) => self.zavri(&mut v),
                    None => {}
                }
                // H120: položky a plagáty vloženej knižnice VOD; nová strana mení mriežku mimo častí – celé
                self.ziadosti_vod(&mut v);
                if matches!(v.krok, KrokIptv::KresliOblast(_))
                    && v.prikazy.iter().any(|p| matches!(p, PrikazIptv::VodPolozky(_)))
                {
                    v.krok = KrokIptv::Kresli;
                }
            }
        }
        v
    }

    /// H120: údaje knižnice VOD (položky, výsledky, plagát) – samostatná knižnica alebo vložená v Živej TV; `true` =
    /// prekresliť.
    fn udalost_vod(&mut self, u: orchidea_tv::iptv::UdalostVod) -> bool {
        match &mut self.obrazovka {
            ObrazovkaIptv::Stanice(z) => z.vod_udalost(u).prekresli.is_some(),
            _ => false,
        }
    }

    /// H120: Živá TV ukazuje Filmy alebo Seriály a nemá kategórie VOD – z pamäte relácie hneď, inak ich vypýta od
    /// vlákna (raz; vlákno ich dá z pamäte RAM alebo karty, inak zo siete).
    fn kategorie_vod(&mut self, druh: orchidea_tv::iptv::DruhVod, v: &mut VysledokIptv) {
        if let (Some(u), ObrazovkaIptv::Stanice(z)) = (&self.vod_udaje, &mut self.obrazovka) {
            if z.nastav_vod_udaje(u.clone()).is_some() {
                v.krok = KrokIptv::Kresli;
            }
            return;
        }
        if !self.vod_caka {
            self.vod_caka = true;
            v.zaznam.push(format!("IPTV: VOD – {druh:?}, kategórie sa načítajú"));
            v.prikazy.push(PrikazIptv::VodOtvor);
        }
    }

    /// **H131 (nález H129 D2):** zmena zdroja (otvorenie, pridanie, odobratie) – kategórie VOD v pamäti relácie
    /// patria predošlému zdroju: preč, nový zdroj si ich vypýta znova (z pamäte vlákna alebo karty).
    fn zabudni_vod(&mut self) {
        self.vod_udaje = None;
        self.vod_caka = false;
        self.vod_predcitane = false;
    }

    /// Program a logá, ktoré si zoznam staníc pýta (viditeľné, každé raz).
    fn ziadosti(&mut self, v: &mut VysledokIptv) {
        let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka else { return };
        let teraz = self.cas.map_or_else(
            || {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() as i64)
            },
            |c| c.0,
        );
        // H82: program len pre viditeľné stanice – službe ide aj zmena viditeľných (posun), aby stanice vypýtané
        // skôr a medzitým odsunuté čakali a po návrate na obrazovku sa stiahli
        let program = z.potrebny_program();
        let viditelne = z.viditelne();
        if !program.is_empty() || viditelne != self.poslane_viditelne {
            self.poslane_viditelne.clone_from(&viditelne);
            v.prikazy.push(PrikazIptv::Program { stanice: program, teraz, viditelne });
        }
        if self.loga_sluzbou {
            // H45: celý zoznam chýbajúcich log – viditeľné, potom strana pod a nad – v obdĺžniku riadka; služba
            // plagátov nahradí predošlý a nepotrebné zruší; pošle sa len pri zmene
            z.zabudni_ziadosti_log();
            let mut loga = z.potrebne_loga();
            loga.extend(z.loga_okolia());
            if loga != self.poslane_loga {
                self.poslane_loga.clone_from(&loga);
                let (w, h) = z.rozmer_loga();
                let px = |b: f32| (b * self.mierka).round().max(1.0) as usize;
                v.prikazy.push(PrikazIptv::Loga { stanice: loga, sirka: px(w), vyska: px(h) });
            }
            return;
        }
        let loga = z.potrebne_loga();
        if !loga.is_empty() {
            let sirka = (SIRKA_LOGA * self.mierka).ceil().max(1.0) as usize;
            v.prikazy.push(PrikazIptv::Loga { stanice: loga, sirka, vyska: sirka });
        }
    }

    /// H120: Filmy alebo Seriály v Živej TV (ako OK v ľavom menu – zameranie do stĺpca kategórií VOD); skúšky.
    #[cfg(test)]
    pub fn otvor_vod(&mut self, druh: orchidea_tv::iptv::DruhVod) -> VysledokIptv {
        let mut v = VysledokIptv::nic();
        let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka else { return v };
        let o = z.ukaz_vod(druh, true);
        v.krok = KrokIptv::Kresli;
        if let Some(orchidea_tv::iptv::PrikazStanic::Vod(d)) = o.prikaz {
            self.kategorie_vod(d, &mut v);
        }
        self.ziadosti(&mut v);
        self.ziadosti_vod(&mut v);
        v
    }

    /// Správa zdrojov IPTV (C b804e59) nad aktuálnou obrazovkou – vlákno pošle zoznam zdrojov.
    pub fn otvor_spravu_zdrojov(&mut self) -> VysledokIptv {
        let mut v = VysledokIptv::nic();
        v.zaznam.push("IPTV: správa zdrojov".into());
        v.prikazy.push(PrikazIptv::Zdroje);
        v
    }

    /// VOD: Späť – predošlá obrazovka (knižnica pod detailom, zoznam staníc pod knižnicou).
    fn spat_vod(&mut self, v: &mut VysledokIptv) {
        match self.spat.pop() {
            Some(o) => {
                self.obrazovka = o;
                // H62: obraz tejto obrazovky v zásobníku s tou istou verziou – pred otázkami na plagáty (aj tie
                // menia verziu, nie obraz)
                if let Some(ver) = self.verzia_obrazovky()
                    && let Some(i) = self.obrazy.iter().position(|u| u.0 == ver)
                {
                    let (_, vz, k) = self.obrazy.remove(i);
                    self.navrat = Some((vz, k));
                }
                v.krok = KrokIptv::Kresli;
                // H42: knižnica pod detailom vypýta plagáty, ktoré ešte nemá (H45: zoznam staníc logá)
                self.ziadosti_vod(v);
                self.ziadosti(v);
            }
            None => self.zavri(v),
        }
    }

    /// VOD: položky a plagáty, ktoré si knižnica pýta.
    fn ziadosti_vod(&mut self, v: &mut VysledokIptv) {
        // H120: aj knižnica vložená do Živej TV (Filmy, Seriály bez prechodu do inej obrazovky)
        let k = match &mut self.obrazovka {
            // H131 (nález H129 D4, bod 20): náhľad Filmov a Seriálov (zameranie v ľavom menu, bez OK) – len
            // kategórie VOD; položky (pri „Všetky“ celý katalóg poskytovateľa) a plagáty až po vstupe do stĺpca
            // kategórií alebo mriežky (▶, OK) – chladný systém. H237: alebo po druhom pokoji na nich v menu
            ObrazovkaIptv::Stanice(z)
                if z.vod().is_some() && z.menu().v_menu() && !z.polozky_vod_v_menu() =>
            {
                return;
            }
            ObrazovkaIptv::Stanice(z) => match z.vod_mut() {
                Some(k) => k,
                None => {
                    // H120: Filmy a Seriály preč z obrazovky – čakajúce plagáty zrušiť (chladne)
                    if !self.poslane_plagaty.is_empty() || !self.poslane_predcitanie.is_empty() {
                        self.poslane_plagaty.clear();
                        self.poslane_predcitanie.clear();
                        v.prikazy.push(PrikazIptv::VodPlagaty {
                            polozky: Vec::new(),
                            sirka: 1,
                            predcitanie: Vec::new(),
                        });
                    }
                    return;
                }
            },
            _ => return,
        };
        if let Some(z) = k.potrebne_polozky() {
            v.prikazy.push(PrikazIptv::VodPolozky(z));
        }
        // H42: celý zoznam chýbajúcich plagátov v poradí obrazovky (služba plagátov nahradí predošlý, nepotrebné
        // zruší); pošle sa len pri zmene
        k.zabudni_ziadosti();
        let plagaty = k.potrebne_plagaty();
        // H58: predčítanie ďalších radov (nižšia priorita, len do pamäte služby)
        let predcitanie = if self.loga_sluzbou { k.predcitanie_plagatov() } else { Vec::new() };
        if plagaty != self.poslane_plagaty || predcitanie != self.poslane_predcitanie {
            self.poslane_plagaty.clone_from(&plagaty);
            self.poslane_predcitanie.clone_from(&predcitanie);
            // C 4cb644a: presná šírka karty (mení sa s písmom a menu) × mierka režimu – nie viac bodov, než sa kreslí
            let sirka = (k.sirka_karty() as f32 * self.mierka).ceil().max(1.0) as usize;
            v.prikazy.push(PrikazIptv::VodPlagaty { polozky: plagaty, sirka, predcitanie });
        }
    }

    /// Odchod z IPTV – vlákno zapíše stav.
    fn zavri(&mut self, v: &mut VysledokIptv) {
        v.prikazy.push(PrikazIptv::Odchod);
        v.zaznam.push("IPTV: zatvorené".into());
        v.krok = KrokIptv::Zavriet;
    }

    /// Čas raz za minútu (s od 1970, UTC; posun miestneho času v s) – „teraz“ v zozname staníc.
    pub fn minuta(&mut self, teraz: i64, posun_s: i32) -> VysledokIptv {
        // H57-4: obsah sa mohol zmeniť (teraz/ďalej) – pás menu z pamäte už nie, najbližšie celé kreslenie
        self.pas_menu = None;
        self.navrat = None;
        self.cas = Some((teraz, posun_s));
        let mut v = VysledokIptv::nic();
        // H120 (bod 24): minúta mení len obsah (priebeh relácií) – výrez bez menu
        if let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka
            && let Some(p) = z.udalost(orchidea_tv::iptv::UdalostStanic::Cas { teraz, posun_s }).prekresli
        {
            v.krok = krok_casti(z, p);
        }
        self.ziadosti(&mut v);
        v
    }

    /// Číslica čísla stanice (zoznam aj prehrávanie). Po [`NAJVIAC_CISLIC`] sa stanica vyberie hneď, inak po
    /// [`PAUZA_CISLA`] ([`RelaciaIptv::termin`], [`RelaciaIptv::cas_vyprsal`]).
    pub fn cislica(&mut self, c: u8, teraz: std::time::Instant) -> VysledokIptv {
        self.pas_menu = None;
        // H120: nové číslo zruší hlásenie „nie je v zozname“ predošlého (H171: aj hlásenie o nedostupnej stanici)
        self.cislo_hlasenie = None;
        self.hlasenie_stanice = None;
        let c = u32::from(c.min(9));
        let (n, pocet) = match self.cislo {
            Some((n, p, _)) => (n.saturating_mul(10).saturating_add(c), p + 1),
            None => (c, 1),
        };
        if pocet >= NAJVIAC_CISLIC {
            self.cislo = None;
            return self.vyber_cislo(n, pocet, "4 číslice", teraz);
        }
        // H171 (bod 33 – stanica číslom ~5 s, z toho 1,5 s pauza po poslednej číslici): číslo, ktoré ďalšia číslica
        // nemôže zmeniť na iné číslo stanice v zozname (napr. „64“, keď stanice 640–649 ani 6400–6499 nie sú), sa
        // vyberie hneď; nula na začiatku (počet číslic nesedí) čaká ako doteraz
        if self.cislo_hned && jednoznacne_cislo(&self.cisla, n, pocet) {
            self.cislo = None;
            return self.vyber_cislo(n, pocet, "jednoznačné", teraz);
        }
        self.cislo = Some((n, pocet, teraz));
        let mut v = VysledokIptv::nic();
        self.ukaz_cislo(Some((n, pocet)), &mut v);
        v
    }

    /// Rozpísané číslo v hlavičke zoznamu staníc (C 3860064) – „12_“ a meno stanice; `None` skryje.
    fn ukaz_cislo(&mut self, c: Option<(u32, u8)>, v: &mut VysledokIptv) {
        if let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka
            && z.udalost(orchidea_tv::iptv::UdalostStanic::Cislo(c)).prekresli.is_some()
        {
            v.krok = KrokIptv::Kresli;
        }
    }

    /// **H202:** titul do Obľúbených filmov a seriálov Živej TV (pod detailom) alebo z nich – ★ na plagáte hneď.
    fn oblubeny_vod(&mut self, druh: orchidea_tv::iptv::DruhVod, id: u64, ano: bool) {
        for o in std::iter::once(&mut self.obrazovka).chain(self.spat.iter_mut()) {
            if let ObrazovkaIptv::Stanice(z) = o {
                let mut v = z.oblubene_vod().to_vec();
                v.retain(|&x| x != (druh, id));
                if ano {
                    v.push((druh, id));
                }
                z.nastav_oblubene_vod(v);
            }
        }
        self.pas_menu = None;
        self.navrat = None;
    }

    /// **H202:** ☰ počas vysielania – prehrávaná stanica do Obľúbených staníc alebo z nich (Živá TV hneď, vlákno ju
    /// uloží – príkaz vo výsledku); (stanica, nový stav).
    pub fn prepni_oblubenu_prehravanej(&mut self) -> Option<(usize, bool, VysledokIptv)> {
        let i = self.prehravana?;
        let z = std::iter::once(&mut self.obrazovka).chain(self.spat.iter_mut()).find_map(|o| match o {
            ObrazovkaIptv::Stanice(z) => Some(z),
            _ => None,
        })?;
        let ano = z.prepni_oblubenu(i)?;
        // obsah Živej TV sa zmenil – pás menu a obraz zo zásobníka už nie
        self.pas_menu = None;
        self.navrat = None;
        let mut v = VysledokIptv::nic();
        v.prikazy.push(PrikazIptv::Oblubena(i, ano));
        v.zaznam.push(format!(
            "IPTV: ☰ počas vysielania – stanica {} {}",
            self.cisla.get(i).copied().unwrap_or(0),
            if ano { "do Obľúbených" } else { "z Obľúbených" }
        ));
        Some((i, ano, v))
    }

    /// **H202 (vlastník 10. 12. 19:59):** panel stanice `i` po spustení či prepnutí – číslo, meno, práve vysielaná
    /// relácia (program, ktorý Živá TV má) a logo (ak je načítané; zmenšené na [`orchidea_tv::iptv::LOGO_PANELA`]).
    pub fn panel_stanice(&self, i: usize, teraz: i64) -> Option<orchidea_tv::iptv::PanelStanice> {
        let (&cislo, meno) = (self.cisla.get(i)?, self.mena.get(i)?);
        let z = std::iter::once(&self.obrazovka).chain(self.spat.iter()).find_map(|o| match o {
            ObrazovkaIptv::Stanice(z) => Some(z),
            _ => None,
        });
        let relacia = z.and_then(|z| z.relacia_v_case(i, teraz)).map(|r| r.nazov.clone());
        let logo = z.and_then(|z| z.logo_stanice(i)).filter(|l| l.w > 0 && l.h > 0).map(|l| {
            let (mw, mh) = orchidea_tv::iptv::LOGO_PANELA;
            let m = (mw as f32 / l.w as f32).min(mh as f32 / l.h as f32).min(1.0);
            let (w, h) =
                (((l.w as f32 * m).round() as usize).max(1), ((l.h as f32 * m).round() as usize).max(1));
            if (w, h) == (l.w, l.h) { l.clone() } else { orchidea_tv::s3::na_rozmer(l, w, h) }
        });
        Some(orchidea_tv::iptv::PanelStanice { cislo, meno: meno.clone(), relacia, logo })
    }

    /// **H237 (vlastník 12. 12.: „logo stanice zobraz pri každej stanici“):** logo prehrávanej stanice pre panel po
    /// prepnutí, keď ho zoznam staníc ešte nemá (CH± na stanicu mimo viditeľnej časti zoznamu – logá sa pýtajú len
    /// pre viditeľné): žiadosť službe log (z karty, inak zo siete) v rozmere log zoznamu; po príchode
    /// ([`SpravaIptv::Logo`]) hostiteľ panel pošle znova. `None` = nič nehrá, logo už je, alebo stanica logo nemá.
    pub fn ziadost_loga_panela(&mut self) -> Option<PrikazIptv> {
        let i = self.prehravana?;
        let ObrazovkaIptv::Stanice(z) = &self.obrazovka else { return None };
        if !z.chyba_logo(i) {
            return None;
        }
        let (w, h) = z.rozmer_loga();
        let px = |b: f32| (b * self.mierka).round().max(1.0) as usize;
        let (sirka, vyska) = if self.loga_sluzbou {
            (px(w), px(h))
        } else {
            let s = (SIRKA_LOGA * self.mierka).ceil().max(1.0) as usize;
            (s, s)
        };
        // zoznam staníc po prehrávaní pošle svoje viditeľné logá znova (iný zoznam ako tento)
        self.poslane_loga = vec![i];
        Some(PrikazIptv::Loga { stanice: vec![i], sirka, vyska })
    }

    /// Rozpísané číslo pre panel nad obrazom (D 80b046d, `PRUD_CISLO`): číslo, počet číslic a meno stanice s týmto
    /// číslom (`None` = nie je v zozname); `None` = nič sa nepíše.
    pub fn rozpisane_cislo(&self) -> Option<(u32, u8, Option<&str>)> {
        // H120: po výbere neexistujúceho čísla ostane chvíľu hlásenie „nie je v zozname“ (meno `None`)
        if self.cislo.is_none()
            && let Some((n, pocet, _)) = self.cislo_hlasenie
        {
            return Some((n, pocet, None));
        }
        let (n, pocet, _) = self.cislo?;
        let meno = self.cisla.iter().position(|&x| x == n).and_then(|i| self.mena.get(i)).map(String::as_str);
        Some((n, pocet, meno))
    }

    /// H82: zoznam staníc práve prišiel na obrazovku – (len kategórie, počet staníc); vezme sa raz.
    pub fn vezmi_nacitanie(&mut self) -> Option<(bool, usize)> {
        self.nacitanie.take()
    }

    /// H82: údaje (logá, program) zmenili obsah, ktorý sa ešte nekreslil – obraz na televízore nezodpovedá verzii
    /// obrazovky (výrezy a návrat zo zásobníka ho nesmú vydávať za aktuálny).
    pub fn obraz_neplatny(&mut self) {
        self.obraz_meta = None;
        self.cakajuci_meta = None;
        self.navrat = None;
    }

    /// Kedy sa vyberie rozpísané číslo stanice.
    pub fn termin(&self) -> Option<std::time::Instant> {
        self.cislo
            .map(|(_, _, t)| t + PAUZA_CISLA)
            .or(self.cislo_hlasenie.map(|(_, _, t)| t))
            .or(self.hlasenie_stanice)
    }

    /// **H171 (skúška 9. 12., stanica 23 [F]: 4× `server odpovedal 400` a len návrat do zoznamu):** stanica `i` sa
    /// neotvorila, lebo server žiadosť odmietol (HTTP 4xx) – v paneli čísla (hlavička zoznamu) „<meno> –
    /// Nedostupná (server odmietol)“ na [`HLASENIE_STANICE`]; v jazyku `j`. Vráti krok (prekresliť). **H202:** text
    /// „<meno> – Stanica teraz nevysiela“ (stanica vysiela len niekedy – server odpovie HTTP 400).
    pub fn stanica_nedostupna(
        &mut self,
        i: usize,
        j: orchidea_tv::texty::Jazyk,
        teraz: std::time::Instant,
    ) -> VysledokIptv {
        // H202 (vlastník 10. 12. 20:03 – stanica vysiela len niekedy, server odpovie HTTP 400): „Stanica teraz nevysiela“
        self.hlasenie_o_stanici(i, "iptv.stanica.nevysiela", j, teraz)
    }

    /// **H205 D1:** hlásenie o stanici `i` v paneli čísla („<meno> – <text>“, kľúč textu `kluc`) na
    /// [`HLASENIE_STANICE`]; v jazyku `j`. Vráti krok (prekresliť).
    pub fn hlasenie_o_stanici(
        &mut self,
        i: usize,
        kluc: &str,
        j: orchidea_tv::texty::Jazyk,
        teraz: std::time::Instant,
    ) -> VysledokIptv {
        self.jazyk_hlaseni = j;
        let Some(meno) = self.mena.get(i) else { return VysledokIptv::nic() };
        let text = format!("{meno} – {}", orchidea_tv::texty::text(j, kluc));
        self.hlasenie_textom(i, text, HLASENIE_STANICE, teraz)
    }

    /// Hlásenie `text` o stanici `i` v paneli čísla na `trvanie`. Vráti krok (prekresliť).
    fn hlasenie_textom(
        &mut self,
        i: usize,
        text: String,
        trvanie: std::time::Duration,
        teraz: std::time::Instant,
    ) -> VysledokIptv {
        let mut v = VysledokIptv::nic();
        let Some(&n) = self.cisla.get(i) else { return v };
        self.cislo = None;
        self.cislo_hlasenie = None;
        self.hlasenie_stanice = Some(teraz + trvanie);
        if let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka
            && z.udalost(orchidea_tv::iptv::UdalostStanic::Hlasenie(Some((n, text)))).prekresli.is_some()
        {
            v.krok = KrokIptv::Kresli;
        }
        v
    }

    /// **H202:** stanica `i` sa otvára a zoznam staníc ostáva na obrazovke (prehrávač si obrazovku vypýta až
    /// s otvorenou stanicou) – v paneli čísla „<meno> – Spúšťa sa…“, aby bolo vidieť, že sa niečo deje. Vráti
    /// oblasť na prekreslenie (len panel).
    pub fn stanica_sa_otvara(
        &mut self,
        i: usize,
        j: orchidea_tv::texty::Jazyk,
        teraz: std::time::Instant,
    ) -> Option<orchidea_tv::navigacia::Obdlznik> {
        let (Some(&n), Some(meno)) = (self.cisla.get(i), self.mena.get(i)) else { return None };
        self.jazyk_hlaseni = j;
        let text = format!("{meno} – {}", orchidea_tv::texty::text(j, "iptv.stanica.spusta"));
        self.cislo = None;
        self.cislo_hlasenie = None;
        // kým sa stanica otvára – skryje ho prehrávač (obrazovka, rádio), chyba alebo koniec; H205 d11: termín až za
        // najdlhším otváraním a čakaním na obrazovku (hlásenie nezmizne, kým OK ešte nič nerobí)
        self.hlasenie_stanice = Some(teraz + 2 * crate::prehravac_prud::OTVORENIE);
        self.pas_menu = None;
        self.navrat = None;
        let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka else { return None };
        z.udalost(orchidea_tv::iptv::UdalostStanic::Hlasenie(Some((n, text)))).prekresli
    }

    /// **H202:** hlásenie o stanici v paneli čísla preč (prehrávač zobral obrazovku, rádio hrá, koniec otvárania);
    /// vráti oblasť na prekreslenie, keď sa zmenil obraz zoznamu.
    pub fn skry_hlasenie(&mut self) -> Option<orchidea_tv::navigacia::Obdlznik> {
        self.hlasenie_stanice.take()?;
        self.pas_menu = None;
        self.navrat = None;
        let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka else { return None };
        z.udalost(orchidea_tv::iptv::UdalostStanic::Hlasenie(None)).prekresli
    }

    /// Čas prešiel – rozpísané číslo stanice sa vyberie; H120: hlásenie „nie je v zozname“ sa skryje.
    pub fn cas_vyprsal(&mut self, teraz: std::time::Instant) -> VysledokIptv {
        self.pas_menu = None;
        // H171: hlásenie o nedostupnej stanici preč
        if self.cislo.is_none()
            && self.cislo_hlasenie.is_none()
            && self.hlasenie_stanice.is_some_and(|t| teraz >= t)
        {
            self.hlasenie_stanice = None;
            let mut v = VysledokIptv::nic();
            if let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka
                && z.udalost(orchidea_tv::iptv::UdalostStanic::Hlasenie(None)).prekresli.is_some()
            {
                v.krok = KrokIptv::Kresli;
            }
            return v;
        }
        match (self.cislo, self.cislo_hlasenie) {
            (Some((n, pocet, t)), _) if teraz >= t + PAUZA_CISLA => {
                self.cislo = None;
                self.vyber_cislo(n, pocet, "po pauze", teraz)
            }
            (None, Some((_, _, t))) if teraz >= t => {
                self.cislo_hlasenie = None;
                let mut v = VysledokIptv::nic();
                self.ukaz_cislo(None, &mut v);
                v
            }
            _ => VysledokIptv::nic(),
        }
    }

    /// H120 (bod 23): píše sa číslo stanice?
    pub fn pise_cislo(&self) -> bool {
        self.cislo.is_some()
    }

    /// H120: číslica z ovládača je teraz číslo stanice (zoznam staníc bez písania textu a bez Filmov a Seriálov)?
    pub fn cislica_je_stanica(&self) -> bool {
        matches!(&self.obrazovka, ObrazovkaIptv::Stanice(z) if !z.pise_text() && z.vod().is_none())
    }

    /// H120 (bod 23): OK počas písania čísla – stanica s týmto číslom hneď (nečaká sa na pauzu).
    pub fn potvrd_cislo(&mut self) -> VysledokIptv {
        self.pas_menu = None;
        match self.cislo.take() {
            Some((n, pocet, _)) => self.vyber_cislo(n, pocet, "OK", std::time::Instant::now()),
            None => VysledokIptv::nic(),
        }
    }

    /// **H96 – menu bez OK:** `Some(ms)` – hostiteľ po `ms` bez ďalšieho klávesu zavolá [`RelaciaIptv::pokoj`]
    /// (Živá TV, [`pokoj_zivej`]).
    pub fn potrebny_pokoj(&self) -> Option<u32> {
        match &self.obrazovka {
            ObrazovkaIptv::Stanice(z) => pokoj_zivej(z),
            _ => None,
        }
    }

    /// **H96 – menu bez OK:** pokoj po pohybe v ľavom menu Živej TV – kategória (Obľúbené, História, Živá TV) sa ukáže
    /// hneď zo staníc v pamäti, zameranie ostáva v menu; program a logá novej kategórie cez službu (len viditeľné).
    pub fn pokoj(&mut self) -> VysledokIptv {
        use orchidea_tv::iptv::PrikazStanic;
        let mut v = VysledokIptv::nic();
        if self.potrebny_pokoj().is_none() {
            return v;
        }
        let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka else { return v };
        let cast = z.menu().zamerana();
        // H225: pokoj v stĺpci kategórií Filmov a Seriálov – obsah zameranej kategórie (bez OK)
        let stlpec = z.zameranie().0 == orchidea_tv::iptv::ZonaZivej::Kategorie;
        let polozky_pred = z.polozky_vod_v_menu();
        let o = z.udalost(orchidea_tv::iptv::UdalostStanic::Pokoj);
        v.zaznam.push(if stlpec {
            "IPTV: náhľad kategórie VOD (bez OK)".to_string()
        } else if !polozky_pred && z.polozky_vod_v_menu() {
            // H237: druhý pokoj na Filmoch či Seriáloch v menu – položky aktívnej kategórie (Všetky)
            format!("IPTV: položky VOD v menu po pokoji – {}", cast.map_or("?".into(), |c| format!("{c:?}")))
        } else {
            format!("IPTV: náhľad menu – {}", cast.map_or("?".into(), |c| format!("{c:?}")))
        });
        if o.prekresli.is_some() {
            self.navrat = None;
            self.pas_menu = None;
            v.krok = KrokIptv::Kresli;
        }
        // H120: Filmy a Seriály – kategórie VOD z pamäte relácie, inak od vlákna; položky a plagáty mriežky
        match o.prikaz {
            Some(PrikazStanic::Vod(druh)) => self.kategorie_vod(druh, &mut v),
            Some(p) => v.zaznam.push(format!("IPTV: náhľad menu – príkaz {p:?} sa nevykoná")),
            None => {}
        }
        self.ziadosti(&mut v);
        self.ziadosti_vod(&mut v);
        v
    }

    /// Vyberie stanicu s číslom `n` (`ako` = po pauze, OK, 4 číslice – do záznamu). H120: číslo, ktoré v zozname
    /// nie je, ostane [`HLASENIE_CISLA`] na obrazovke s hlásením „nie je v zozname“ (predtým sa panel len skryl);
    /// stanica, ktorá už hrá, sa nespúšťa znova.
    fn vyber_cislo(&mut self, n: u32, pocet: u8, ako: &str, teraz: std::time::Instant) -> VysledokIptv {
        let mut v = VysledokIptv::nic();
        match self.cisla.iter().position(|&x| x == n) {
            Some(i) => {
                self.ukaz_cislo(None, &mut v);
                v.zaznam.push(format!("IPTV: číslo {n} → stanica ({ako})"));
                if self.prehravana == Some(i) && self.hra {
                    v.zaznam.push(format!("IPTV: číslo {n} – stanica už hrá"));
                    return v;
                }
                self.prehravana = Some(i);
                v.prikazy.push(PrikazIptv::Prehraj(i));
            }
            None => {
                v.zaznam.push(format!("IPTV: číslo {n} → stanica nie je v zozname ({ako})"));
                self.cislo_hlasenie = Some((n, pocet, teraz + HLASENIE_CISLA));
                self.ukaz_cislo(Some((n, pocet)), &mut v);
            }
        }
        v
    }

    /// Stanica vedľa prehrávanej v aktívnej skupine zoznamu (`krok` +1 = CH+, −1 = CH−), dookola.
    pub fn susedna(&self, krok: isize) -> Option<usize> {
        let ObrazovkaIptv::Stanice(z) = &self.obrazovka else { return None };
        let s = z.stanice();
        if s.is_empty() {
            return None;
        }
        let n = s.len() as isize;
        let i = match self.prehravana {
            Some(p) => match s.iter().position(|&x| x == p) {
                Some(i) => i as isize,
                // H205 d8: prehrávaná stanica v zozname nie je (☰ ju odobral z Obľúbených) – susedná podľa čísla:
                // ďalšia = prvá s vyšším číslom, predošlá = posledná s nižším
                None => {
                    let cislo = |x: usize| self.cisla.get(x).copied().unwrap_or(0);
                    let za = s.iter().position(|&x| cislo(x) > cislo(p)).unwrap_or(s.len()) as isize;
                    let j = if krok > 0 { za + krok - 1 } else { za + krok };
                    return Some(s[j.rem_euclid(n) as usize]);
                }
            },
            None => 0,
        };
        Some(s[(i + krok).rem_euclid(n) as usize])
    }

    /// Správa z vlákna IPTV.
    pub fn sprava(&mut self, s: SpravaIptv) -> VysledokIptv {
        use orchidea_tv::iptv::{UdalostStanic, UdalostZdroja};
        // H57-4: správa vlákna (logo, program, stanice) mení obsah – pás menu z pamäte už nie
        self.pas_menu = None;
        self.navrat = None;
        let mut v = VysledokIptv::nic();
        match s {
            SpravaIptv::Zaznam(t) => v.zaznam.push(t),
            // H418: obsadený účet – len kým zoznam ukazuje hlásenie o tej istej stanici (prehrávač nehrá)
            SpravaIptv::UcetObsadeny { stanica, najviac } => {
                if !self.hra && self.prehravana == Some(stanica) && self.hlasenie_stanice.is_some() {
                    let text = orchidea_tv::texty::text_s(
                        self.jazyk_hlaseni,
                        "iptv.ucet.obsadeny",
                        &[("n", &najviac.to_string())],
                    );
                    v = self.hlasenie_textom(stanica, text, HLASENIE_UCTU, std::time::Instant::now());
                    v.zaznam.push(format!(
                        "IPTV: účet obsadený (povolené {najviac}) – hlásenie v zozname (H418)"
                    ));
                }
            }
            SpravaIptv::BezZdroja => {
                self.obrazovka =
                    ObrazovkaIptv::Pridanie(Box::new(orchidea_tv::iptv::PridanieZdroja::nova(self.stupnica)));
                v.krok = KrokIptv::Kresli;
            }
            SpravaIptv::Stanice(u) => {
                // H131 (nález H129 D1): stanice iného zdroja (zmena, pridanie, odobratie aktívneho – alebo iná
                // menovka) nikdy do Živej TV predošlého zdroja
                let iny_zdroj = std::mem::take(&mut self.iny_zdroj)
                    || self.zdroj_stanic.as_ref().is_some_and(|z| *z != u.zdroj);
                self.zdroj_stanic = Some(u.zdroj.clone());
                // H253: posledná pozeraná stanica (pre automatické spustenie)
                let posledna = u.posledna.filter(|&i| i < u.stanice.len());
                // H131 (nález H129 D2): kategórie VOD predošlého zdroja preč
                if iny_zdroj {
                    self.zabudni_vod();
                }
                // overenie zrušené (Späť počas „Overujem…“) – výsledok zahodiť; vlákno zdroj už uložilo
                if let ObrazovkaIptv::Pridanie(p) = &self.obrazovka
                    && p.stav() != orchidea_tv::iptv::StavZdroja::Overujem
                {
                    v.zaznam.push("IPTV: stanice po zrušenom overení – zahodené".into());
                    return v;
                }
                // H131: pridanie zdroja („Overujem…“) dokončí svoj tok – nový zoznam staníc na obrazovku
                let pridanie = matches!(self.obrazovka, ObrazovkaIptv::Pridanie(_));
                self.cisla = u.stanice.iter().map(|x| x.cislo).collect();
                self.mena = u.stanice.iter().map(|x| x.meno.clone()).collect();
                self.nacitanie = Some((u.stanice.is_empty(), u.stanice.len()));
                // H120: kategórie VOD vopred (len z pamäte RAM alebo karty) – prvý náhľad Filmov bez siete
                let vod = u.vod;
                if vod && self.vod_udaje.is_none() && !self.vod_predcitane {
                    self.vod_predcitane = true;
                    v.prikazy.push(PrikazIptv::VodPredcitaj);
                }
                // H120: obnova zoznamu (zo siete po pamäti) na obrazovke so stanicami – miesto ostane (kategória,
                // zameraná stanica, Filmy a Seriály; H82 `vymen_udaje`); prvý zoznam (len kategórie) nanovo.
                // H131: len ten istý zdroj a nie pri pridávaní zdroja
                let stara = match &mut self.obrazovka {
                    _ if iny_zdroj || pridanie => None,
                    ObrazovkaIptv::Stanice(z) if z.ma_stanice() => Some(z),
                    _ => self.spat.iter_mut().find_map(|o| match o {
                        ObrazovkaIptv::Stanice(z) if z.ma_stanice() => Some(z),
                        _ => None,
                    }),
                };
                if let Some(z) = stara {
                    z.vymen_udaje(*u);
                    if let Some((teraz, posun_s)) = self.cas {
                        z.udalost(UdalostStanic::Cas { teraz, posun_s });
                    }
                    self.poslane_loga.clear();
                    self.poslane_viditelne.clear();
                    if matches!(self.obrazovka, ObrazovkaIptv::Stanice(_)) {
                        v.krok = KrokIptv::Kresli;
                        self.ziadosti(&mut v);
                    }
                    return v;
                }
                let mut z = orchidea_tv::iptv::ZivaTv::nova(self.stupnica, *u);
                if let Some((teraz, posun_s)) = self.cas {
                    z.udalost(UdalostStanic::Cas { teraz, posun_s });
                }
                if let Some(d) = &self.vod_udaje {
                    z.nastav_vod_udaje(d.clone());
                }
                self.poslane_loga.clear();
                self.poslane_viditelne.clear();
                // H82: obnova zo siete (zmenený zoznam), kým je vlastník vo VOD alebo správe zdrojov – zoznam pod
                // nimi sa vymení, obrazovka ostane
                let pod = matches!(self.obrazovka, ObrazovkaIptv::DetailVod(_) | ObrazovkaIptv::Zdroje(_));
                if pod && let Some(o) = self.spat.iter_mut().find(|o| matches!(o, ObrazovkaIptv::Stanice(_)))
                {
                    *o = ObrazovkaIptv::Stanice(Box::new(z));
                    return v;
                }
                // H131: nový zdroj z pridávania – zásobník predošlého zdroja preč (ako pri otvorení zdroja)
                if pridanie {
                    self.spat.clear();
                }
                self.obrazovka = ObrazovkaIptv::Stanice(Box::new(z));
                v.krok = KrokIptv::Kresli;
                self.ziadosti(&mut v);
                // H253: Spustiť stanicu automaticky – posledná pozeraná, pri prvom spustení po nastavení IPTV prvá
                // v poradí (najnižšie číslo); zvuk podľa poradia jazykov ako pri OK na stanici (úloha vlákna).
                // Raz za otvorenie Živej TV a nie pri pridávaní zdroja
                if std::mem::take(&mut self.spustit_automaticky)
                    && !pridanie
                    && let Some(i) =
                        posledna.or_else(|| (0..self.cisla.len()).min_by_key(|&i| (self.cisla[i], i)))
                {
                    v.zaznam.push(format!(
                        "IPTV: spustiť stanicu automaticky – stanica {} ({})",
                        self.cisla[i],
                        if posledna.is_some() { "posledná pozeraná" } else { "prvá v poradí" }
                    ));
                    self.prehravana = Some(i);
                    v.prikazy.push(PrikazIptv::Prehraj(i));
                }
            }
            SpravaIptv::ChybaStanic { druh, zdroj } => {
                v.zaznam.push(format!("IPTV: stanice sa nenačítali ({druh:?}) – obrazovka chyby"));
                self.obrazovka = ObrazovkaIptv::Chyba(Box::new(orchidea_tv::iptv::ChybaIptv::nova(
                    self.stupnica,
                    druh,
                    &zdroj,
                )));
                v.krok = KrokIptv::Kresli;
            }
            SpravaIptv::ChybaZdroja(c) => {
                // H131: overenie nového zdroja zlyhalo – stanice ostávajú zo starého
                self.iny_zdroj = false;
                if let ObrazovkaIptv::Pridanie(p) = &mut self.obrazovka
                    && p.udalost(UdalostZdroja::Chyba(c)).prekresli.is_some()
                {
                    v.krok = KrokIptv::Kresli;
                }
            }
            SpravaIptv::Vysledky(i) => {
                if let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka
                    && z.udalost(UdalostStanic::Vysledky(i)).prekresli.is_some()
                {
                    v.krok = KrokIptv::Kresli;
                }
                self.ziadosti(&mut v);
            }
            // H120 (bod 24): program a logo menia len kartu stanice – časti, nie celá obrazovka
            SpravaIptv::Program { stanica, teraz, dalej } => {
                if let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka
                    && let Some(p) = z.udalost(UdalostStanic::Program { stanica, teraz, dalej }).prekresli
                {
                    v.krok = krok_casti(z, p);
                }
            }
            SpravaIptv::Logo(i, p) => {
                self.poslane_loga.retain(|&x| x != i);
                if let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka
                    && let Some(p) = z.udalost(UdalostStanic::Logo(i, p)).prekresli
                {
                    v.krok = krok_casti(z, p);
                }
            }
            SpravaIptv::Uloha(u) => v.krok = KrokIptv::Prehraj(u),
            SpravaIptv::Zdroje(z) => {
                use orchidea_tv::iptv::{DruhZdroja, UdalostSpravyZdrojov, ZdrojZoznamu};
                self.id_zdrojov = z.iter().map(|x| x.id.clone()).collect();
                self.aktivny_zdroj = z.iter().find(|x| x.aktivny).map(|x| x.id.clone());
                let zoznam: Vec<ZdrojZoznamu> = z
                    .into_iter()
                    .map(|x| ZdrojZoznamu {
                        menovka: x.menovka,
                        druh: if x.xtream { DruhZdroja::Xtream } else { DruhZdroja::M3u },
                        aktivny: x.aktivny,
                    })
                    .collect();
                if let ObrazovkaIptv::Zdroje(s) = &mut self.obrazovka {
                    if s.udalost(UdalostSpravyZdrojov::Zdroje(zoznam)).prekresli.is_some() {
                        v.krok = KrokIptv::Kresli;
                    }
                } else {
                    let s = orchidea_tv::iptv::SpravaZdrojov::nova(self.stupnica, zoznam);
                    self.do_zasobnika(ObrazovkaIptv::Zdroje(Box::new(s)));
                    v.krok = KrokIptv::Kresli;
                }
            }
            // H120 (bod 20): kategórie VOD do pamäte relácie a do Živej TV (aj pod detailom) – Filmy a Seriály v tej
            // istej obrazovke; samostatná knižnica (záložky Živé · Filmy · Seriály) sa už neotvára
            SpravaIptv::Vod(u) => {
                self.vod_caka = false;
                // H131 (nález H129 D2): kategórie VOD vypýtané pred zmenou zdroja (prišli po nej, pred stanicami
                // nového zdroja) – zahodiť
                if self.iny_zdroj {
                    v.zaznam.push("IPTV: VOD kategórie predošlého zdroja – zahodené".into());
                    return v;
                }
                let u = *u;
                if let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka
                    && z.nastav_vod_udaje(u.clone()).is_some()
                {
                    v.krok = KrokIptv::Kresli;
                }
                for o in &mut self.spat {
                    if let ObrazovkaIptv::Stanice(z) = o {
                        z.nastav_vod_udaje(u.clone());
                    }
                }
                self.vod_udaje = Some(u);
                self.ziadosti_vod(&mut v);
            }
            SpravaIptv::VodChyba(d) => {
                self.vod_caka = false;
                v.zaznam.push(format!("IPTV: VOD sa nedá otvoriť ({d:?})"));
            }
            SpravaIptv::VodPolozky(ziadost, polozky) => {
                let u = match polozky {
                    Some(polozky) => orchidea_tv::iptv::UdalostVod::Polozky { ziadost, polozky },
                    None => orchidea_tv::iptv::UdalostVod::Chyba(ziadost),
                };
                if self.udalost_vod(u) {
                    v.krok = KrokIptv::Kresli;
                }
                self.ziadosti_vod(&mut v);
            }
            SpravaIptv::VodVysledky(druh, polozky) => {
                if self.udalost_vod(orchidea_tv::iptv::UdalostVod::Vysledky(druh, polozky)) {
                    v.krok = KrokIptv::Kresli;
                }
                self.ziadosti_vod(&mut v);
            }
            SpravaIptv::VodPlagat(druh, id, p) => {
                self.poslane_plagaty.retain(|x| *x != (druh, id));
                // H120 (bod 24): plagát vo vloženej knižnici – len mriežka
                let u = orchidea_tv::iptv::UdalostVod::Plagat(druh, id, p);
                if let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka {
                    if let Some(p) = z.vod_udalost(u).prekresli {
                        v.krok = krok_casti(z, p);
                    }
                } else if self.udalost_vod(u) {
                    v.krok = KrokIptv::Kresli;
                }
            }
            SpravaIptv::VodDetail(Some(u)) => {
                let s_vod = matches!(&self.obrazovka, ObrazovkaIptv::Stanice(z) if z.vod().is_some());
                if s_vod {
                    // H42: plagáty mriežky, ktoré ešte neprišli, sa zrušia (po návrate sa vypýtajú znova)
                    if !self.poslane_plagaty.is_empty() || !self.poslane_predcitanie.is_empty() {
                        self.poslane_plagaty.clear();
                        self.poslane_predcitanie.clear();
                        v.prikazy.push(PrikazIptv::VodPlagaty {
                            polozky: Vec::new(),
                            sirka: 1,
                            predcitanie: Vec::new(),
                        });
                    }
                    let mut d = orchidea_tv::iptv::DetailVod::novy(self.stupnica, *u);
                    // H202: ★ a ☰ v detaile podľa obľúbených Živej TV
                    if let (Some((druh, id)), ObrazovkaIptv::Stanice(z)) = (self.detail_vod, &self.obrazovka)
                    {
                        d.nastav_oblubeny(Some(z.oblubene_vod().contains(&(druh, id))));
                    }
                    // C 4cb644a: šírka plagátu detailu × mierka; pri veľkom písme sa plagát nekreslí – nesťahovať
                    if d.potrebny_plagat()
                        && let Some(w) = d.sirka_plagatu()
                    {
                        let sirka = (w as f32 * self.mierka).ceil().max(1.0) as usize;
                        v.prikazy.push(PrikazIptv::VodPlagatDetailu { sirka });
                    }
                    self.do_zasobnika(ObrazovkaIptv::DetailVod(Box::new(d)));
                    v.krok = KrokIptv::Kresli;
                }
            }
            SpravaIptv::VodDetail(None) => v.zaznam.push("IPTV: VOD detail sa nenačítal".into()),
            SpravaIptv::UlohaVod(u, titul, cesta) => v.krok = KrokIptv::PrehrajVod(u, titul, cesta),
            SpravaIptv::VodPlagatDetailu(p) => {
                if let ObrazovkaIptv::DetailVod(d) = &mut self.obrazovka
                    && d.udalost(orchidea_tv::iptv::UdalostDetailuVod::Plagat(p)).prekresli.is_some()
                {
                    v.krok = KrokIptv::Kresli;
                }
            }
        }
        v
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// **H418:** obsadený účet = `active_cons >= max_connections` (0 alebo neuvedené = neobmedzene); riadok účtu
    /// bez mena, hesla a adresy, celý prejde filtrom čiernej skrinky a je dôležitý.
    #[test]
    fn h418_obsadeny_ucet() {
        assert_eq!(ucet_obsadeny(Some(1), Some(1)), Some(1));
        assert_eq!(ucet_obsadeny(Some(3), Some(2)), Some(2));
        assert_eq!(ucet_obsadeny(Some(0), Some(1)), None);
        assert_eq!(ucet_obsadeny(Some(5), Some(0)), None, "0 = neobmedzene");
        assert_eq!(ucet_obsadeny(None, Some(1)), None);
        assert_eq!(ucet_obsadeny(Some(1), None), None);
        let u = orchidea_media::xtream::rozober_ucet(
            br#"{"user_info":{"username":"tajne_meno","password":"tajne_heslo","auth":1,"status":"Active",
            "active_cons":"1","max_connections":"1"},"server_info":{"url":"tajny.server.example","port":"8080"}}"#,
        )
        .unwrap();
        let r = riadok_uctu("po_chybe_stanice", &u);
        assert_eq!(
            r,
            "IPTV_UCET po_chybe_stanice spojenia_aktivne=1 spojenia_najviac=1 stav=Active obsadeny=ano (H418)"
        );
        assert!(crate::cierna_skrinka::je_dolezity(&r));
        assert_eq!(crate::cierna_skrinka::cisti(&r), r);
        for t in [orchidea_tv::texty::Jazyk::Cs, orchidea_tv::texty::Jazyk::Sk, orchidea_tv::texty::Jazyk::En]
        {
            assert!(orchidea_tv::texty::text_s(t, "iptv.ucet.obsadeny", &[("n", "2")]).contains('2'));
        }
    }

    /// **H406:** detail filmu bez prípony (`movie_data` bez `container_extension`) vezme príponu z položky zoznamu;
    /// prípona detailu má prednosť; bez oboch ostane `None` (adresa dostane `mp4`).
    #[test]
    fn h406_pripona_detailu_zo_zoznamu() {
        use lyra_iptv::xtream::{rozober_detail_filmu, rozober_filmy};
        let filmy = rozober_filmy(
            br#"[{"stream_id":101,"name":"A","container_extension":"mkv"},{"stream_id":102,"name":"B"}]"#,
        )
        .unwrap();
        let zoznam = HashMap::from([(Some("5".to_string()), filmy)]);
        let mut d =
            rozober_detail_filmu(br#"{"info":{},"movie_data":{"stream_id":101,"name":"A"}}"#, 101).unwrap();
        assert_eq!(d.film.pripona, None);
        dopln_priponu(&mut d, &zoznam);
        assert_eq!(d.film.pripona.as_deref(), Some("mkv"));
        let mut d = rozober_detail_filmu(
            br#"{"info":{},"movie_data":{"stream_id":101,"name":"A","container_extension":"avi"}}"#,
            101,
        )
        .unwrap();
        dopln_priponu(&mut d, &zoznam);
        assert_eq!(d.film.pripona.as_deref(), Some("avi"), "prípona detailu má prednosť");
        let mut d = rozober_detail_filmu(br#"{"info":{}}"#, 102).unwrap();
        dopln_priponu(&mut d, &zoznam);
        assert_eq!(d.film.pripona, None);
        // H406 bod 1: prípona `m3u8` → úloha HLS hneď (`uloha_vod` – `je_adresa_hls` z adresy filmu)
        let p = lyra_iptv::PrihlasenieXtream {
            server: "http://tv.test".into(),
            meno: "ja".into(),
            heslo: "x".into(),
        };
        d.film.pripona = Some("m3u8".into());
        assert!(lyra_prud::s3::je_adresa_hls(lyra_iptv::adresa_filmu(&p, &d.film).odkaz()));
        d.film.pripona = None;
        assert!(lyra_iptv::adresa_filmu(&p, &d.film).odkaz().ends_with("/102.mp4"), "predvolená mp4");
        assert!(!lyra_prud::s3::je_adresa_hls(lyra_iptv::adresa_filmu(&p, &d.film).odkaz()));
    }

    /// Skúšobný prenos: M3U na `http://iptv.test/zoznam.m3u`, ostatné 404; zapisuje žiadané cesty.
    struct Prenos(Arc<Mutex<Vec<String>>>);

    impl lyra_iptv::Prenos for Prenos {
        fn posli(
            &mut self,
            url: &orchidea_siet::http::Url,
            _polia: &[(&str, &str)],
        ) -> Result<lyra_iptv::Odpoved, Chyba> {
            self.0.lock().unwrap().push(url.cesta.clone());
            let png = orchidea_pismo::Platno::nove(32, 18, 0x10_20_30).png();
            let (stav, telo): (u16, &[u8]) = match url.cesta.as_str() {
                "/j.png" => (200, &png),
                "/epg.xml" => (
                    200,
                    br#"<?xml version="1.0"?><tv><channel id="j1"><display-name>Jednotka</display-name></channel>
<programme start="20261205110000 +0000" stop="20261205120000 +0000" channel="j1"><title>Spravy</title></programme>
<programme start="20261205120000 +0000" stop="20261205130000 +0000" channel="j1"><title>Pocasie</title></programme>
</tv>"#,
                ),
                "/zoznam.m3u" => (
                    200,
                    b"#EXTM3U url-tvg=\"http://iptv.test/epg.xml\"\n#EXTINF:-1 tvg-id=\"j1\" tvg-logo=\"http://iptv.test/j.png\" group-title=\"Spravy\",Jednotka\nhttp://iptv.test/p/1.ts\n#EXTINF:-1 group-title=\"Sport\",\xc5\xa0port HD\nhttp://iptv.test/p/2.m3u8\n",
                ),
                _ => (404, b""),
            };
            Ok(lyra_iptv::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka { stav, dovod: String::new(), polia: Vec::new() },
                telo: Box::new(io::Cursor::new(telo.to_vec())),
            })
        }
    }

    /// Skúšobný server Xtream: účet, živé, kategórie, filmy, seriály, detaily, plagát.
    struct PrenosXtream(Arc<Mutex<Vec<String>>>);

    impl lyra_iptv::Prenos for PrenosXtream {
        fn posli(
            &mut self,
            url: &orchidea_siet::http::Url,
            _polia: &[(&str, &str)],
        ) -> Result<lyra_iptv::Odpoved, Chyba> {
            let c = url.cesta.clone();
            self.0.lock().unwrap().push(c.clone());
            let akcia = c.split(['?', '&']).find_map(|x| x.strip_prefix("action=")).unwrap_or("");
            let png = orchidea_pismo::Platno::nove(20, 30, 0x30_20_10).png();
            let telo: Vec<u8> = if c.starts_with("/p.png") {
                png
            } else {
                match akcia {
                    "" => br#"{"user_info":{"auth":1,"status":"Active"},"server_info":{}}"#.to_vec(),
                    "get_live_categories" => br#"[{"category_id":"1","category_name":"Spravy"}]"#.to_vec(),
                    "get_live_streams" => {
                        br#"[{"stream_id":11,"num":1,"name":"Jednotka","category_id":"1"}]"#.to_vec()
                    }
                    "get_vod_categories" => br#"[{"category_id":"5","category_name":"Akcia"}]"#.to_vec(),
                    "get_series_categories" => br#"[{"category_id":"7","category_name":"Drama"}]"#.to_vec(),
                    "get_vod_streams" => {
                        r#"[{"stream_id":101,"name":"Film Jeden","year":"2019","category_id":"5",
                        "stream_icon":"http://tv.test/p.png","container_extension":"mkv"},
                        {"stream_id":102,"name":"Čierny les","category_id":"5"}]"#
                            .as_bytes()
                            .to_vec()
                    }
                    "get_series" => r#"[{"series_id":201,"name":"Seriál Dva","cover":"http://tv.test/p.png",
                        "releaseDate":"2020-01-02","category_id":"7"}]"#
                        .as_bytes()
                        .to_vec(),
                    "get_vod_info" => {
                        br#"{"info":{"plot":"Dej","duration_secs":5400,"genre":"Akcia","director":"R",
                        "cast":"H","movie_image":"http://tv.test/p.png"},
                        "movie_data":{"stream_id":101,"name":"Film Jeden","container_extension":"mkv"}}"#
                            .to_vec()
                    }
                    "get_series_info" => {
                        br#"{"info":{"name":"Serial Dva","plot":"P","cover":"http://tv.test/p.png"},
                        "seasons":[{"season_number":1}],
                        "episodes":{"1":[{"id":"301","episode_num":1,"title":"Pilot","season":1,
                        "container_extension":"mp4","info":{"duration_secs":2700}}]}}"#
                            .to_vec()
                    }
                    _ => b"[]".to_vec(),
                }
            };
            Ok(lyra_iptv::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav: 200,
                    dovod: String::new(),
                    polia: Vec::new(),
                },
                telo: Box::new(io::Cursor::new(telo)),
            })
        }
    }

    fn priecinok(meno: &str) -> crate::s3::Priecinok {
        let d = std::env::temp_dir().join(format!("iptv-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::s3::Priecinok(d)
    }

    /// H59: prenos s počítadlom spojení ako bazén – prvá odpoveď na novom spojení, ďalšie na znovu použitom
    /// (počet odpovedí spoločný pre všetkých klientov vlákna, ako spoločný bazén procesu).
    struct SBazenom(PrenosXtream, Arc<Mutex<usize>>, (usize, usize));

    impl lyra_iptv::Prenos for SBazenom {
        fn posli(
            &mut self,
            url: &orchidea_siet::http::Url,
            polia: &[(&str, &str)],
        ) -> Result<lyra_iptv::Odpoved, Chyba> {
            let o = self.0.posli(url, polia)?;
            let mut n = self.1.lock().unwrap();
            if *n == 0 {
                self.2.0 += 1;
            } else {
                self.2.1 += 1;
            }
            *n += 1;
            Ok(o)
        }

        fn spojenia(&mut self) -> (usize, usize) {
            std::mem::take(&mut self.2)
        }
    }

    #[test]
    fn stanice_a_vod_so_spojeniami_v_zazname() {
        // H59: riadky „IPTV: … staníc …“ a „IPTV: VOD – …“ končia počtami spojení (len čísla)
        let p = priecinok("h59");
        let (cesty, odpovedi) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(0)));
        let vytvor: VytvorKlientaIptv = Box::new(move || {
            let prenos = SBazenom(PrenosXtream(cesty.clone()), odpovedi.clone(), (0, 0));
            lyra_iptv::Klient::novy(Box::new(prenos))
        });
        let (stx, srx) = std::sync::mpsc::channel();
        let tx = spusti_vlakno(
            Box::new(UlozenieIptv(p.clone())),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let zaznam_po = |kym: &dyn Fn(&SpravaIptv) -> bool| {
            let mut z = Vec::new();
            loop {
                match srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna IPTV") {
                    SpravaIptv::Zaznam(t) => {
                        assert!(!t.contains("tajne") && !t.contains("tv.test"), "{t}");
                        z.push(t);
                    }
                    s if kym(&s) => return z,
                    _ => {}
                }
            }
        };
        tx.send(PrikazIptv::Pridaj(ZadanyZdroj::Xtream {
            server: "http://tv.test".into(),
            meno: "ja".into(),
            heslo: "tajne".into(),
            nazov: "Doma".into(),
        }))
        .unwrap();
        let z = zaznam_po(&|s| matches!(s, SpravaIptv::Stanice(_)));
        assert!(
            z.iter().any(|t| t == "IPTV: 1 staníc, 1 skupín, odchýlok 0, spojenia nové 1, znova 2"),
            "{z:?}"
        );
        tx.send(PrikazIptv::VodOtvor).unwrap();
        let z = zaznam_po(&|s| matches!(s, SpravaIptv::Vod(_)));
        assert!(
            z.iter().any(|t| t == "IPTV: VOD – 1 kategórií filmov, 1 seriálov, spojenia nové 0, znova 2"),
            "{z:?}"
        );
        drop(tx);
        let _ = std::fs::remove_dir_all(&p.0);
    }

    /// **H248 (nález H243 S1 – vlastník 12. 12.: „Všetky sa načíta nesmierne dlho“):** katalóg VOD „Všetky“ sťahuje
    /// vlákno `iptv-vod` – stanica (Prehraj) počas neho nečaká; obľúbené toho istého druhu počkajú na to isté
    /// sťahovanie (jedna žiadosť na sieť), potom už z pamäte bez siete.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna ani dočasný priečinok")]
    fn h248_vsetky_na_pozadi_stanica_ma_prednost() {
        use orchidea_tv::iptv::{DruhVod, ZiadostVod, ziadost_oblubenych};
        struct Pomaly(PrenosXtream);
        impl lyra_iptv::Prenos for Pomaly {
            fn posli(
                &mut self,
                url: &orchidea_siet::http::Url,
                polia: &[(&str, &str)],
            ) -> Result<lyra_iptv::Odpoved, Chyba> {
                if url.cesta.contains("action=get_vod_streams") && !url.cesta.contains("category_id") {
                    std::thread::sleep(Duration::from_millis(1500));
                }
                self.0.posli(url, polia)
            }
        }
        let p = priecinok("h248-vsetky");
        let cesty = Arc::new(Mutex::new(Vec::new()));
        let c = cesty.clone();
        let vytvor: VytvorKlientaIptv =
            Box::new(move || lyra_iptv::Klient::novy(Box::new(Pomaly(PrenosXtream(c.clone())))));
        let (stx, srx) = std::sync::mpsc::channel();
        let tx = spusti_vlakno(
            Box::new(UlozenieIptv(p.clone())),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || loop {
            match srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna IPTV") {
                SpravaIptv::Zaznam(z) => assert!(!z.contains("password") && !z.contains("tajne"), "{z}"),
                s => break s,
            }
        };
        tx.send(PrikazIptv::Pridaj(ZadanyZdroj::Xtream {
            server: "http://tv.test".into(),
            meno: "ja".into(),
            heslo: "tajne".into(),
            nazov: "Doma".into(),
        }))
        .unwrap();
        assert!(matches!(dalsia(), SpravaIptv::Stanice(_)));
        tx.send(PrikazIptv::VodOblubeny(DruhVod::Filmy, 101, true)).unwrap();
        let vsetky = ZiadostVod { druh: DruhVod::Filmy, kategoria: None };
        let t0 = std::time::Instant::now();
        tx.send(PrikazIptv::VodPolozky(vsetky.clone())).unwrap();
        tx.send(PrikazIptv::VodPolozky(ziadost_oblubenych(DruhVod::Filmy))).unwrap();
        tx.send(PrikazIptv::Prehraj(0)).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::Uloha(_)), "stanica prvá");
        assert!(
            t0.elapsed() < Duration::from_millis(1200),
            "stanica nečakala na katalóg: {:?}",
            t0.elapsed()
        );
        match dalsia() {
            SpravaIptv::VodPolozky(z, Some(v)) => assert!(z == vsetky && v.len() == 2, "{z:?} {v:?}"),
            x => panic!("{x:?}"),
        }
        match dalsia() {
            SpravaIptv::VodPolozky(z, Some(v)) => {
                assert!(z == ziadost_oblubenych(DruhVod::Filmy) && v.len() == 1 && v[0].id == 101)
            }
            x => panic!("{x:?}"),
        }
        // znova – z pamäte (bez siete a bez čakania)
        tx.send(PrikazIptv::VodPolozky(vsetky.clone())).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::VodPolozky(z, Some(_)) if z == vsetky));
        let katalog = cesty
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.contains("action=get_vod_streams") && !c.contains("category_id"))
            .count();
        assert_eq!(katalog, 1, "jedna žiadosť na katalóg");
        tx.send(PrikazIptv::Odchod).unwrap();
        drop(tx);
        let _ = std::fs::remove_dir_all(&p.0);
    }

    #[test]
    fn vlakno_a_relacia_vod() {
        use orchidea_tv::iptv::DruhVod;
        let p = priecinok("vod");
        let cesty = Arc::new(Mutex::new(Vec::new()));
        let c = cesty.clone();
        let vytvor: VytvorKlientaIptv =
            Box::new(move || lyra_iptv::Klient::novy(Box::new(PrenosXtream(c.clone()))));
        let (stx, srx) = std::sync::mpsc::channel();
        let tx = spusti_vlakno(
            Box::new(UlozenieIptv(p.clone())),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || loop {
            match srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna IPTV") {
                SpravaIptv::Zaznam(z) => assert!(!z.contains("password") && !z.contains("tajne"), "{z}"),
                s => break s,
            }
        };
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        tx.send(PrikazIptv::Pridaj(ZadanyZdroj::Xtream {
            server: "http://tv.test".into(),
            meno: "ja".into(),
            heslo: "tajne".into(),
            nazov: "Doma".into(),
        }))
        .unwrap();
        // zdroj Xtream pridaný; zoznam staníc so záložkami Živé · Filmy · Seriály
        let stanice = dalsia();
        assert!(matches!(&stanice, SpravaIptv::Stanice(u) if u.vod), "{stanice:?}");
        r.sprava(stanice);
        assert!(matches!(r.obrazovka, ObrazovkaIptv::Stanice(_)));
        // H120: Filmy v Živej TV (kategórie VOD v stĺpci, plagáty vpravo) – kategórie a položky od vlákna (plagáty
        // nižšie zvlášť)
        let mut prikazy: Vec<PrikazIptv> = r.otvor_vod(DruhVod::Filmy).prikazy;
        assert!(prikazy.contains(&PrikazIptv::VodOtvor), "{prikazy:?}");
        let mut kolo = 0;
        while let Some(p0) = prikazy.pop() {
            // len kategórie a položky (jedna odpoveď na príkaz); plagáty nižšie zvlášť
            if !matches!(p0, PrikazIptv::VodOtvor | PrikazIptv::VodPolozky(_)) {
                continue;
            }
            tx.send(p0).unwrap();
            let v = r.sprava(dalsia());
            prikazy.extend(v.prikazy);
            kolo += 1;
            if kolo > 6 {
                break;
            }
        }
        let ObrazovkaIptv::Stanice(z) = &r.obrazovka else { panic!("Živá TV") };
        assert!(z.ma_vod_udaje(), "kategórie VOD v Živej TV");
        let k = z.vod().expect("Filmy v Živej TV");
        assert_eq!(k.druh(), DruhVod::Filmy);
        assert!(k.polozky().is_some_and(|p| p.len() == 2 && p[0].rok == Some(2019) && p[0].plagat));
        // hľadanie bez diakritiky v celom druhu
        tx.send(PrikazIptv::VodHladaj(DruhVod::Filmy, "cierny".into())).unwrap();
        assert!(
            matches!(dalsia(), SpravaIptv::VodVysledky(DruhVod::Filmy, v) if v.len() == 1 && v[0].id == 102)
        );
        // H202: Obľúbené filmy a seriály – z celého zoznamu druhu, najnovší prvý; odobratý zmizne; na kartu pri
        // odchode (zvlášť od obľúbených staníc)
        use orchidea_tv::iptv::ziadost_oblubenych;
        let oblubene = |d: DruhVod| -> Vec<u64> {
            tx.send(PrikazIptv::VodPolozky(ziadost_oblubenych(d))).unwrap();
            match dalsia() {
                SpravaIptv::VodPolozky(z, Some(v)) if z == ziadost_oblubenych(d) => {
                    v.iter().map(|p| p.id).collect()
                }
                x => panic!("{x:?}"),
            }
        };
        assert!(oblubene(DruhVod::Filmy).is_empty());
        tx.send(PrikazIptv::VodOblubeny(DruhVod::Filmy, 102, true)).unwrap();
        tx.send(PrikazIptv::VodOblubeny(DruhVod::Filmy, 101, true)).unwrap();
        assert_eq!(oblubene(DruhVod::Filmy), [101, 102]);
        tx.send(PrikazIptv::VodOblubeny(DruhVod::Filmy, 102, false)).unwrap();
        assert_eq!(oblubene(DruhVod::Filmy), [101]);
        assert!(oblubene(DruhVod::Serialy).is_empty());
        tx.send(PrikazIptv::Odchod).unwrap();
        tx.send(PrikazIptv::VodPolozky(ziadost_oblubenych(DruhVod::Serialy))).unwrap();
        let _ = dalsia();
        let karta =
            UlozenieIptv(p.clone()).citaj(Zaznam::OblubeneVod).unwrap().expect("obľúbené VOD na karte");
        let karta = String::from_utf8(karta).unwrap();
        assert!(
            karta.starts_with("v1\n") && karta.ends_with("\tf\t101") && karta.lines().count() == 2,
            "{karta}"
        );
        // detail filmu → obrazovka detailu nad knižnicou, plagát detailu; Späť → knižnica → zoznam staníc
        tx.send(PrikazIptv::VodDetail(DruhVod::Filmy, 101)).unwrap();
        match dalsia() {
            SpravaIptv::VodDetail(Some(u)) => {
                assert_eq!((u.nazov.as_str(), u.trvanie_min, u.plagat), ("Film Jeden", Some(90), true));
                let v = r.sprava(SpravaIptv::VodDetail(Some(u)));
                assert!(v.prikazy.iter().any(|p| matches!(p, PrikazIptv::VodPlagatDetailu { .. })));
            }
            x => panic!("{x:?}"),
        }
        assert!(matches!(r.obrazovka, ObrazovkaIptv::DetailVod(_)));
        tx.send(PrikazIptv::VodPlagatDetailu { sirka: 100 }).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::VodPlagatDetailu(p) if p.w > 0));
        // detail seriálu: sezóny a diely
        tx.send(PrikazIptv::VodDetail(DruhVod::Serialy, 201)).unwrap();
        match dalsia() {
            SpravaIptv::VodDetail(Some(u)) => {
                assert_eq!(u.sezony, vec![1]);
                assert_eq!((u.diely[0].id.as_str(), u.diely[0].trvanie_min), ("301", Some(45)));
            }
            x => panic!("{x:?}"),
        }
        // spustenie dielu: úloha S3 bez servera s adresou dielu (skrytou), názvom seriálu a „S1 E1 · Pilot“
        tx.send(PrikazIptv::VodPrehraj(Some("301".into()))).unwrap();
        match dalsia() {
            SpravaIptv::UlohaVod(u, _, cesta) => {
                assert_eq!(u.adresa, "http://tv.test/series/ja/tajne/301.mp4");
                assert!(!u.hls && u.dlzka_ms == Some(2_700_000));
                // H406: bez servera S3 (posun HLS bez nového plánu, poistka HLS hostiteľa)
                assert!(u.bez_servera);
                assert_eq!(u.popis.podnazov.as_deref(), Some("S1 E1 · Pilot"));
                assert!(!format!("{u:?}").contains("tajne"));
                assert_eq!(cesta, None, "cesta ešte nie je zapamätaná");
                assert!(matches!(
                    r.sprava(SpravaIptv::UlohaVod(u, None, None)).krok,
                    KrokIptv::PrehrajVod(_, None, None)
                ));
            }
            x => panic!("{x:?}"),
        }
        // H406: pokus `.m3u8` prehral – ďalší diel toho servera dostane zapamätanú cestu (do konca behu); hostiteľ ju
        // uplatní (`prva_uloha_vod` → HLS s príponou `.m3u8`), priama úloha ostáva pre spätnú cestu (H413)
        // (riadok denníka `pokus=pripona_m3u8` `dalsia` preskočí – overí len, že v ňom nie je heslo)
        use lyra_prud::s3::{PokusVod, ZmenaCestyVod};
        tx.send(PrikazIptv::VodCesta(ZmenaCestyVod::Zapamataj(PokusVod::PriponaM3u8))).unwrap();
        tx.send(PrikazIptv::VodPrehraj(Some("301".into()))).unwrap();
        match dalsia() {
            SpravaIptv::UlohaVod(u, _, cesta) => {
                assert_eq!(u.adresa, "http://tv.test/series/ja/tajne/301.mp4");
                assert_eq!(cesta, Some(PokusVod::PriponaM3u8));
                let (prva, c) = lyra_prud::s3::prva_uloha_vod(&u, cesta);
                assert_eq!(prva.adresa, "http://tv.test/series/ja/tajne/301.m3u8");
                assert!(prva.hls && prva.bez_servera && c == cesta);
                assert!(matches!(
                    r.sprava(SpravaIptv::UlohaVod(u, None, cesta)).krok,
                    KrokIptv::PrehrajVod(_, None, Some(PokusVod::PriponaM3u8))
                ));
            }
            x => panic!("{x:?}"),
        }
        // H413: zapamätaná cesta zlyhala – hostiteľ ju dá zabudnúť; ďalší diel znova priamo, bez cesty
        tx.send(PrikazIptv::VodCesta(ZmenaCestyVod::Zabudni)).unwrap();
        tx.send(PrikazIptv::VodPrehraj(Some("301".into()))).unwrap();
        match dalsia() {
            SpravaIptv::UlohaVod(u, _, cesta) => {
                assert_eq!(u.adresa, "http://tv.test/series/ja/tajne/301.mp4");
                assert!(!u.hls);
                assert_eq!(cesta, None, "cesta zabudnutá");
            }
            x => panic!("{x:?}"),
        }
        // zabudnúť znova (nič zapamätané) – bez chyby
        tx.send(PrikazIptv::VodCesta(ZmenaCestyVod::Zabudni)).unwrap();
        r.kluc(orchidea_tv::Kluc::Spat);
        assert!(matches!(&r.obrazovka, ObrazovkaIptv::Stanice(z) if z.vod().is_some()), "späť na Filmy");
        // plagáty položiek
        tx.send(PrikazIptv::VodPlagaty {
            polozky: vec![(DruhVod::Filmy, 101), (DruhVod::Filmy, 102)],
            sirka: 50,
            predcitanie: Vec::new(),
        })
        .unwrap();
        assert!(matches!(dalsia(), SpravaIptv::VodPlagat(DruhVod::Filmy, 101, _)));
        assert_eq!(rok_z_datumu(Some("2020-01-02")), Some(2020));
        assert_eq!(rok_z_datumu(Some("n/a")), None);
        // správa zdrojov: zoznam (aktívny Xtream) → obrazovka C nad knižnicou; OK na zdroji → otvoriť;
        // odobratie – heslo zmizne z oboch slotov karty
        let p0 = r.otvor_spravu_zdrojov().prikazy;
        assert_eq!(p0, vec![PrikazIptv::Zdroje]);
        tx.send(PrikazIptv::Zdroje).unwrap();
        let id = match dalsia() {
            SpravaIptv::Zdroje(z) => {
                assert_eq!(z.len(), 1);
                assert!(z[0].xtream && z[0].aktivny && z[0].menovka == "Doma");
                let id = z[0].id.clone();
                assert!(matches!(r.sprava(SpravaIptv::Zdroje(z)).krok, KrokIptv::Kresli));
                id
            }
            x => panic!("{x:?}"),
        };
        assert!(matches!(r.obrazovka, ObrazovkaIptv::Zdroje(_)) && r.kresli(&vzhlad()).is_some());
        assert_eq!(r.kluc(orchidea_tv::Kluc::Ok).prikazy, vec![PrikazIptv::OtvorZdroj(id.clone())]);
        assert!(matches!(r.obrazovka, ObrazovkaIptv::Ziadna), "čaká na stanice zvoleného zdroja");
        // otvorenie zvoleného zdroja – stanice z pamäte
        tx.send(PrikazIptv::OtvorZdroj(id.clone())).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::Stanice(u) if u.vod));
        tx.send(PrikazIptv::OdoberZdroj(id.clone())).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::Zdroje(z) if z.is_empty()));
        for f in std::fs::read_dir(&p.0).unwrap().flatten() {
            let b = std::fs::read(f.path()).unwrap_or_default();
            assert!(!String::from_utf8_lossy(&b).contains("tajne"), "heslo ostalo v {:?}", f.file_name());
        }
        tx.send(PrikazIptv::Otvor).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::BezZdroja));
        drop(tx);
        let _ = std::fs::remove_dir_all(&p.0);
    }

    #[test]
    fn ulozenie_na_karte_dva_sloty() {
        let p = priecinok("ulozenie");
        let mut u = UlozenieIptv(p.clone());
        assert_eq!(u.citaj(Zaznam::Zdroje).unwrap(), None);
        let mut z = ZoznamZdrojov::default();
        z.pridaj("Doma", Zdroj::m3u("http://iptv.test/zoznam.m3u", None).unwrap()).unwrap();
        z.uloz(&mut u).unwrap();
        z.uloz(&mut u).unwrap();
        assert_eq!(ZoznamZdrojov::nacitaj(&mut u).unwrap(), z);
        u.zmaz(Zaznam::Zdroje).unwrap();
        assert_eq!(ZoznamZdrojov::nacitaj(&mut u).unwrap(), ZoznamZdrojov::default());
        let _ = std::fs::remove_dir_all(&p.0);
    }

    #[test]
    fn kratky_program_teraz_a_dalej() {
        let r = |n: &str, od: i64, po: i64| lyra_iptv::Relacia {
            kanal: "k".into(),
            zaciatok: od,
            koniec: Some(po),
            nazov: n.into(),
            podnazov: None,
            popis: None,
            kategorie: Vec::new(),
            epizoda: None,
            ikona: None,
            archiv: false,
        };
        let v = vec![r("b", 200, 300), r("a", 100, 200)];
        let (t, d) = teraz_a_dalej(&v, 150);
        assert_eq!((t.unwrap().nazov, d.unwrap().nazov), ("a".to_string(), "b".to_string()));
        let (t, d) = teraz_a_dalej(&v, 50);
        assert!(t.is_none() && d.unwrap().nazov == "a", "pred programom: len ďalej");
        assert_eq!(teraz_a_dalej(&v, 400), (None, None));
    }

    #[test]
    fn druh_chyby_siete_iptv() {
        let d = |t: &str| druh_chyby(&Chyba::Siet(t.into()));
        assert_eq!(d("nie je známy server DNS"), "DNS – krabička nemá server DNS (DHCP)");
        assert_eq!(d("preklad zlyhal: tv.test"), crate::s3::DNS_DOCASNE);
        // H52: systémový prekladač (musl EAI_AGAIN, EAI_NONAME) a vlastné DNS (NXDOMAIN)
        assert_eq!(d("spojenie: failed to lookup address information: Try again"), crate::s3::DNS_DOCASNE);
        assert_eq!(
            d("spojenie: failed to lookup address information: Name does not resolve"),
            crate::s3::DNS_TRVALO
        );
        assert_eq!(d("meno tv.test neexistuje alebo nemá adresu"), crate::s3::DNS_TRVALO);
        assert_eq!(
            d("spojenie: Connection refused (os error 111)"),
            "sieť – spojenie odmietnuté (port, server nebeží)"
        );
        assert_eq!(d("spojenie: operation timed out"), "sieť – čas vypršal");
        assert_eq!(
            d("server sa neoveril: certifikát nepatrí menu tv.test"),
            "TLS – certifikát nepatrí zadanému menu"
        );
        assert_eq!(d("server nepodporuje TLS 1.3"), "TLS – server nepodporuje nič z ponuky");
        assert!(!d("preklad zlyhal: tajny.server.test").contains("tajny"), "meno servera nie");
    }

    #[test]
    fn historia_zivej_tv() {
        let k = |z: &str, s: &str| KlucStanice { zdroj: z.into(), stanica: s.into() };
        let mut h = Vec::new();
        assert!(pridaj_do_historie(&mut h, &k("z1", "a")));
        assert!(pridaj_do_historie(&mut h, &k("z1", "b")));
        assert!(!pridaj_do_historie(&mut h, &k("z1", "b")), "tá istá stanica znova – bez zmeny");
        assert!(pridaj_do_historie(&mut h, &k("z1", "a")));
        assert_eq!(h, [k("z1", "a"), k("z1", "b")], "najnovšia prvá, bez opakovania");
        for i in 0..60 {
            pridaj_do_historie(&mut h, &k("z2", &format!("s{i}")));
        }
        assert_eq!(h.len(), NAJVIAC_HISTORIE);
        assert_eq!(h[0], k("z2", "s59"));
        // karta: tam a späť; poškodené riadky a iná verzia vynechané
        assert_eq!(historia_z_textu(&historia_na_text(&h)), h);
        assert_eq!(historia_z_textu("v1\nz1\ta\nzle\n\tb\nz1\t"), [k("z1", "a")]);
        assert!(historia_z_textu("v2\nz1\ta").is_empty());
    }

    /// **H202:** obľúbené filmy a seriály na kartu a späť (poradie pridania, zdroj); poškodené riadky vynechané.
    #[test]
    fn h202_oblubene_vod_na_karte() {
        use orchidea_tv::iptv::DruhVod::{Filmy, Serialy};
        let v = vec![
            ("z1".to_string(), Filmy, 5),
            ("z2".to_string(), Serialy, 7),
            ("z1".to_string(), Serialy, 9),
        ];
        assert_eq!(oblubene_vod_z_textu(&oblubene_vod_na_text(&v)), v);
        assert_eq!(
            oblubene_vod_z_textu("v1\nz1\tf\t3\nz1\tx\t4\n\tf\t5\nz1\ts\tnie\nz1\ts\t6\t7"),
            [("z1".to_string(), Filmy, 3)]
        );
        assert!(oblubene_vod_z_textu("v2\nz1\tf\t3").is_empty());
    }

    /// **H202:** panel stanice po prepnutí – číslo a meno zo zoznamu, relácia, ktorá práve beží (aj keď je to už
    /// „ďalej“), logo zmenšené na `LOGO_PANELA` (pomer strán ostane); bez programu a loga len číslo a meno.
    /// **H253:** Spustiť stanicu automaticky – prvý zoznam staníc spustí poslednú pozeranú, bez nej prvú v poradí;
    /// raz za otvorenie (obnova zoznamu nespúšťa znova); vypnutá voľba = len zoznam.
    #[test]
    fn h253_spustit_stanicu_automaticky() {
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.nastav_automaticky(true);
        let mut u = udaje(5);
        u.stanice.reverse();
        let v = r.sprava(SpravaIptv::Stanice(Box::new(u.clone())));
        assert_eq!(v.prikazy.iter().filter(|p| matches!(p, PrikazIptv::Prehraj(_))).count(), 1);
        assert!(v.prikazy.contains(&PrikazIptv::Prehraj(4)), "prvá v poradí = číslo 1: {:?}", v.prikazy);
        assert_eq!(r.prehravana, Some(4));
        let v = r.sprava(SpravaIptv::Stanice(Box::new(u.clone())));
        assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazIptv::Prehraj(_))), "raz za otvorenie");
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.nastav_automaticky(true);
        u.posledna = Some(2);
        let v = r.sprava(SpravaIptv::Stanice(Box::new(u.clone())));
        assert!(v.prikazy.contains(&PrikazIptv::Prehraj(2)), "posledná pozeraná");
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        let v = r.sprava(SpravaIptv::Stanice(Box::new(u)));
        assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazIptv::Prehraj(_))), "vypnuté – zoznam");
    }

    #[test]
    fn h202_panel_stanice_z_relacie() {
        use orchidea_tv::iptv::{RelaciaZoznamu, UdalostStanic};
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.sprava(SpravaIptv::Stanice(Box::new(udaje(12))));
        assert!(r.panel_stanice(99, 0).is_none(), "stanica nie je");
        let p = r.panel_stanice(2, 1_800_000_000).unwrap();
        assert_eq!((p.cislo, p.meno.as_str(), p.relacia, p.logo), (3, "S2", None, None));
        let ObrazovkaIptv::Stanice(z) = &mut r.obrazovka else { panic!("Živá TV") };
        let t = 1_800_000_000;
        let rel = |n: &str, od: i64, ko: i64| Some(RelaciaZoznamu { nazov: n.into(), od, koniec: Some(ko) });
        z.udalost(UdalostStanic::Program {
            stanica: 2,
            teraz: rel("Správy", t - 600, t),
            dalej: rel("Film", t, t + 600),
        });
        z.udalost(UdalostStanic::Logo(
            2,
            orchidea_tv::s3::Plagat { body: vec![0xFF00_FF00; 400 * 100], w: 400, h: 100 },
        ));
        let p = r.panel_stanice(2, t + 60).unwrap();
        assert_eq!(p.relacia.as_deref(), Some("Film"), "Správy skončili – beží Film");
        let l = p.logo.unwrap();
        assert_eq!((l.w, l.h), (128, 32), "zmenšené do 128 × 64, pomer 4 : 1");
        assert_eq!(r.panel_stanice(2, t - 60).unwrap().relacia.as_deref(), Some("Správy"));
        assert_eq!(r.panel_stanice(2, t + 900).unwrap().relacia, None, "program už nesedí");
        // ☰ počas vysielania: prehrávaná stanica do Obľúbených staníc a späť (vlákno ju uloží)
        assert!(r.prepni_oblubenu_prehravanej().is_none(), "nič nehrá");
        r.prehravana = Some(2);
        let (i, ano, v) = r.prepni_oblubenu_prehravanej().unwrap();
        assert_eq!((i, ano, v.prikazy), (2, true, vec![PrikazIptv::Oblubena(2, true)]));
        let ObrazovkaIptv::Stanice(z) = &r.obrazovka else { panic!("Živá TV") };
        assert!(z.kategorie().contains(&orchidea_tv::iptv::KategoriaStanic::Oblubene));
        assert!(!r.prepni_oblubenu_prehravanej().unwrap().1);
    }

    /// **H237** (vlastník 12. 12.: „logo stanice zobraz pri každej stanici – dnes ho má napr. ČT1“): panel po
    /// prepnutí na stanicu, ktorej logo zoznam ešte nemá (mimo viditeľnej časti) – žiadosť o logo len tejto stanice
    /// v rozmere log zoznamu; po príchode loga ho panel má a ďalšia žiadosť nie je; stanica bez loga nič.
    #[test]
    fn h237_logo_panela_kazdej_stanice() {
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.loga_sluzbou = true;
        let mut u = udaje(300);
        u.stanice = u.stanice.into_iter().map(|s| StanicaZoznamu { logo: s.cislo != 7, ..s }).collect();
        r.sprava(SpravaIptv::Stanice(Box::new(u)));
        assert_eq!(r.ziadost_loga_panela(), None, "nič nehrá");
        r.prehravana = Some(250);
        assert!(r.panel_stanice(250, 0).unwrap().logo.is_none(), "mimo viditeľnej časti logo nie je");
        let Some(PrikazIptv::Loga { stanice, sirka, vyska }) = r.ziadost_loga_panela() else {
            panic!("žiadosť o logo")
        };
        assert_eq!(stanice, [250]);
        assert!(sirka == 2 * vyska || sirka.abs_diff(2 * vyska) <= 1, "{sirka}×{vyska} – rozmer log zoznamu");
        let v = r.sprava(SpravaIptv::Logo(
            250,
            orchidea_tv::s3::Plagat { body: vec![0xFF00_FF00; 120 * 60], w: 120, h: 60 },
        ));
        assert!(v.prikazy.is_empty(), "{:?}", v.prikazy);
        assert!(r.panel_stanice(250, 0).unwrap().logo.is_some(), "panel s logom");
        assert_eq!(r.ziadost_loga_panela(), None, "logo už je");
        r.prehravana = Some(6);
        assert_eq!(r.ziadost_loga_panela(), None, "stanica 7 logo nemá");
    }

    /// **H421:** tlačidlo Predošlá stanica – posledná pozeraná stanica (po CH± aj po čísle), opätovné stlačenie späť;
    /// bez inej stanice nič; podľa čísla, nie indexu.
    #[test]
    fn h421_predosla_stanica() {
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.sprava(SpravaIptv::Stanice(Box::new(udaje(12))));
        assert_eq!(r.predosla_stanica(), None, "nič nehrá");
        r.prehravana = Some(2);
        r.sleduj_stanicu();
        assert_eq!(r.predosla_stanica(), None, "iná ešte nehrala");
        // CH+ dvakrát (2 → 3 → 4): predošlá je 3
        r.prehravana = Some(3);
        r.sleduj_stanicu();
        r.prehravana = Some(4);
        assert_eq!(r.predosla_stanica(), Some(3));
        assert_eq!(r.prehravana, Some(3));
        assert_eq!(r.predosla_stanica(), Some(4), "znova = späť (prepínanie medzi dvoma)");
        assert_eq!(r.predosla_stanica(), Some(3));
        // nový zoznam bez tejto stanice – nič
        r.stanica_pred = Some(9999);
        assert_eq!(r.predosla_stanica(), None);
    }

    /// **H205 d8:** ☰ počas vysielania odoberie prehrávanú stanicu z Obľúbených – CH± potom ide na susednú podľa čísla
    /// (nie na začiatok zoznamu).
    #[test]
    fn h205_ch_po_odobrati_z_oblubenych() {
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.sprava(SpravaIptv::Stanice(Box::new(UdajeStanic { oblubene: vec![1, 3, 5, 7], ..udaje(12) })));
        r.prehravana = Some(5);
        assert_eq!((r.susedna(1), r.susedna(-1)), (Some(7), Some(3)));
        assert!(!r.prepni_oblubenu_prehravanej().unwrap().1, "odobratá");
        assert_eq!((r.susedna(1), r.susedna(-1)), (Some(7), Some(3)), "susedné podľa čísla");
        r.prehravana = Some(8);
        assert_eq!((r.susedna(1), r.susedna(-1)), (Some(1), Some(7)), "za poslednou dookola");
    }

    /// **H202:** ☰ v detaile filmu – ★ podľa obľúbených Živej TV, zmena aj do Živej TV pod detailom a vláknu.
    #[test]
    fn h202_oblubeny_v_detaile() {
        use orchidea_tv::iptv::DruhVod;
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.sprava(SpravaIptv::Stanice(Box::new(UdajeStanic {
            vod: true,
            oblubene_vod: vec![(DruhVod::Filmy, 101)],
            ..udaje(4)
        })));
        let _ = r.otvor_vod(DruhVod::Filmy);
        r.detail_vod = Some((DruhVod::Filmy, 101));
        let u = orchidea_tv::iptv::UdajeDetailuVod { nazov: "Prvý sneh".into(), ..Default::default() };
        r.sprava(SpravaIptv::VodDetail(Some(Box::new(u))));
        let ObrazovkaIptv::DetailVod(d) = &r.obrazovka else { panic!("detail") };
        assert_eq!(d.oblubeny(), Some(true));
        let v = r.kluc(orchidea_tv::Kluc::Ponuka);
        assert!(v.prikazy.contains(&PrikazIptv::VodOblubeny(DruhVod::Filmy, 101, false)), "{:?}", v.prikazy);
        let z = r.spat.iter().find_map(|o| match o {
            ObrazovkaIptv::Stanice(z) => Some(z),
            _ => None,
        });
        assert_eq!(z.map(|z| z.oblubene_vod().len()), Some(0), "Živá TV pod detailom bez titulu");
    }

    /// H80: jazyky zvuku staníc tam a späť cez kartu (H193: len čítanie starého zoznamu, ktorý sa zruší).
    #[test]
    fn jazyky_zvuku_stanic() {
        let k = |z: &str, s: &str| KlucStanice { zdroj: z.into(), stanica: s.into() };
        let j = vec![(k("z1", "hbo"), "en".to_string()), (k("z1", "cinemax"), "en".to_string())];
        assert_eq!(jazyky_z_textu(&jazyky_na_text(&j)), j);
        assert_eq!(jazyky_z_textu("v1\nz\ts\tces\nzle\nz\t\tcs\nz\tt\t"), [(k("z", "s"), "cs".to_string())]);
        assert!(jazyky_z_textu("v2\nz\ts\tcs").is_empty());
    }

    #[test]
    fn zdroj_zo_zadania_a_chyby() {
        let m3u = |a: &str, n: &str| ZadanyZdroj::M3u { adresa: a.into(), nazov: n.into() };
        let (m, z) = zdroj_zo_zadania(&m3u("http://iptv.test/zoznam.m3u", "")).unwrap();
        assert_eq!(m, "iptv.test");
        assert!(matches!(z, Zdroj::M3u { .. }));
        // adresa Xtream (get.php) → zdroj Xtream; menovka bez mena a hesla
        let (m, z) =
            zdroj_zo_zadania(&m3u("http://tv.test:8080/get.php?username=ja&password=tajne", "")).unwrap();
        assert!(matches!(z, Zdroj::Xtream { .. }) && m == "tv.test:8080", "{m}");
        assert_eq!(zdroj_zo_zadania(&m3u("http://iptv.test/z.m3u", " Doma ")).unwrap().0, "Doma");
        assert_eq!(zdroj_zo_zadania(&m3u("", "")).unwrap_err(), ChybaZdroja::Adresa);
        let xt = |m: &str| ZadanyZdroj::Xtream {
            server: "http://tv.test".into(),
            meno: m.into(),
            heslo: "h".into(),
            nazov: String::new(),
        };
        assert_eq!(zdroj_zo_zadania(&xt("")).unwrap_err(), ChybaZdroja::Prihlasenie);
        assert_eq!(chyba_zdroja(&Chyba::Prihlasenie(None)), ChybaZdroja::Prihlasenie);
        assert_eq!(chyba_zdroja(&Chyba::Odpoved("x".into())), ChybaZdroja::Zoznam);
        assert_eq!(chyba_zdroja(&Chyba::Siet("x".into())), ChybaZdroja::Adresa);
    }

    /// **H171:** jednoznačné číslo stanice – ďalšia číslica ho nezmení na iné číslo stanice zo zoznamu.
    #[test]
    fn h171_jednoznacne_cislo() {
        // 356 staníc 1–356 (02 X96 9. 12.)
        let cisla: Vec<u32> = (1..=356).collect();
        for (n, pocet, hned) in [
            (1, 1, false),  // 10–19, 100–199
            (3, 1, false),  // 30–39, 300–356
            (4, 1, false),  // 40–49
            (11, 2, false), // 110–119
            (35, 2, false), // 350–356
            (36, 2, true),  // 360+ nie je
            (64, 2, true),  // „HBO“ – 640+ nie je
            (99, 2, true),
            (120, 3, true),
            (356, 3, true),
            (400, 3, true), // nie je v zozname – hneď hlásenie
            (0, 1, false),  // nula na začiatku čaká
            (3, 2, false),  // „03“ – počet číslic nesedí
        ] {
            assert_eq!(jednoznacne_cislo(&cisla, n, pocet), hned, "{n} ({pocet} číslic)");
        }
        // medzery v číslovaní: 5 a 50 – „5“ čaká, „50“ hneď; 7 bez 70–79 hneď
        assert!(!jednoznacne_cislo(&[5, 7, 50], 5, 1));
        assert!(jednoznacne_cislo(&[5, 7, 50], 50, 2));
        assert!(jednoznacne_cislo(&[5, 7, 50], 7, 1));
        assert!(jednoznacne_cislo(&[], 7, 1), "prázdny zoznam – nič nečaká");
    }

    fn stupnica() -> orchidea_vzhlad::miery::StupnicaTv {
        orchidea_vzhlad::miery::StupnicaTv::pre(&orchidea_vzhlad::miery::MeraniaObrazovky::z_edid(
            110,
            62,
            orchidea_vzhlad::miery::VelkostPisma::Bezne,
        ))
    }

    fn vzhlad() -> orchidea_tv::kreslenie::Vzhlad<'static> {
        orchidea_tv::kreslenie::Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: orchidea_tv::texty::Jazyk::default(),
        }
    }

    fn udaje(n: usize) -> UdajeStanic {
        UdajeStanic {
            zdroj: "Doma".into(),
            skupiny: vec![SkupinaZoznamu { meno: "Spravy".into(), pocet: n }],
            stanice: (0..n)
                .map(|i| StanicaZoznamu {
                    cislo: i as u32 + 1,
                    meno: format!("S{i}"),
                    skupina: Some("Spravy".into()),
                    logo: false,
                    archiv: false,
                })
                .collect(),
            oblubene: Vec::new(),
            posledna: None,
            vod: false,
            menu_rozbalene: false,
            historia: Vec::new(),
            oblubene_vod: Vec::new(),
        }
    }

    /// H129 (kontrola): pridanie zdroja zo správy zdrojov nad zoznamom staníc – po overení (stanice nového zdroja)
    /// má byť na obrazovke zoznam staníc, nie „Overujem…“.
    #[test]
    fn h129_pridanie_zdroja_pod_zoznamom_stanic() {
        use orchidea_tv::Kluc;
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.sprava(SpravaIptv::Stanice(Box::new(udaje(20))));
        r.otvor_spravu_zdrojov();
        let z = vec![ZdrojVyberu { id: "z1".into(), menovka: "Doma".into(), xtream: false, aktivny: true }];
        r.sprava(SpravaIptv::Zdroje(z));
        assert!(matches!(r.obrazovka, ObrazovkaIptv::Zdroje(_)));
        // ako `P::Pridaj` v správe zdrojov
        let p = orchidea_tv::iptv::PridanieZdroja::nova(r.stupnica);
        r.do_zasobnika(ObrazovkaIptv::Pridanie(Box::new(p)));
        r.kluc(Kluc::Ok);
        for c in "http://iptv.test/druhy.m3u".chars() {
            r.kluc(Kluc::Znak(c));
        }
        r.kluc(Kluc::Ok);
        for c in "Druhy".chars() {
            r.kluc(Kluc::Znak(c));
        }
        let v = r.kluc(Kluc::Ok);
        assert!(v.prikazy.iter().any(|p| matches!(p, PrikazIptv::Pridaj(_))), "{:?}", v.prikazy);
        let mut u = udaje(3);
        u.zdroj = "Druhy".into();
        let v = r.sprava(SpravaIptv::Stanice(Box::new(u)));
        eprintln!(
            "H129 pridanie: krok {:?}, obrazovka Pridanie={}, Stanice={}",
            v.krok,
            matches!(r.obrazovka, ObrazovkaIptv::Pridanie(_)),
            matches!(r.obrazovka, ObrazovkaIptv::Stanice(_))
        );
        assert!(
            matches!(r.obrazovka, ObrazovkaIptv::Stanice(_)),
            "po overení nového zdroja ostala obrazovka pridania (Overujem…)"
        );
    }

    /// H129 (kontrola): zmena zdroja v tej istej relácii – kategórie VOD predošlého zdroja nesmú ostať.
    #[test]
    fn h129_zmena_zdroja_kategorie_vod() {
        use orchidea_tv::Kluc;
        use orchidea_tv::iptv::{DruhVod, KategoriaVod, UdajeVod};
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        let mut u = udaje(20);
        u.vod = true;
        r.sprava(SpravaIptv::Stanice(Box::new(u)));
        let stare = UdajeVod {
            zdroj: "Prvy".into(),
            kategorie_filmov: vec![KategoriaVod { id: "10".into(), meno: "Akcne".into() }],
            ..Default::default()
        };
        r.sprava(SpravaIptv::Vod(Box::new(stare)));
        r.otvor_spravu_zdrojov();
        let z = vec![ZdrojVyberu { id: "z2".into(), menovka: "Druhy".into(), xtream: true, aktivny: false }];
        r.sprava(SpravaIptv::Zdroje(z));
        assert_eq!(r.kluc(Kluc::Ok).prikazy, vec![PrikazIptv::OtvorZdroj("z2".into())]);
        let mut u2 = udaje(5);
        u2.vod = true;
        let v = r.sprava(SpravaIptv::Stanice(Box::new(u2)));
        eprintln!("H129 po zmene zdroja: {:?}", v.prikazy);
        let v = r.otvor_vod(DruhVod::Filmy);
        let ObrazovkaIptv::Stanice(zt) = &r.obrazovka else { panic!("Živá TV") };
        eprintln!(
            "H129 Filmy nového zdroja: príkazy {:?}, zdroj v hlavičke {:?}, kategórie {:?}",
            v.prikazy,
            zt.vod().map(|k| k.zdroj().to_string()),
            zt.vod_kategorie()
        );
        assert!(
            v.prikazy.contains(&PrikazIptv::VodOtvor) || v.prikazy.contains(&PrikazIptv::VodPredcitaj),
            "kategórie VOD nového zdroja sa nevypýtali – ostali staré: {:?}",
            v.prikazy
        );
    }

    /// H131 (nález H129 D2): kategórie VOD predošlého zdroja, ktoré prišli po zmene zdroja (pred stanicami
    /// nového), sa zahodia; nový zdroj si ich vypýta znova a Živá TV nového zdroja staré nemá.
    #[test]
    fn h131_neskore_kategorie_vod_po_zmene_zdroja() {
        use orchidea_tv::Kluc;
        use orchidea_tv::iptv::{KategoriaVod, UdajeVod};
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        let mut u = udaje(20);
        u.vod = true;
        r.sprava(SpravaIptv::Stanice(Box::new(u)));
        r.otvor_spravu_zdrojov();
        let z = vec![ZdrojVyberu { id: "z2".into(), menovka: "Druhy".into(), xtream: true, aktivny: false }];
        r.sprava(SpravaIptv::Zdroje(z));
        assert_eq!(r.kluc(Kluc::Ok).prikazy, vec![PrikazIptv::OtvorZdroj("z2".into())]);
        let stare = UdajeVod {
            zdroj: "Prvy".into(),
            kategorie_filmov: vec![KategoriaVod { id: "10".into(), meno: "Akcne".into() }],
            ..Default::default()
        };
        r.sprava(SpravaIptv::Vod(Box::new(stare)));
        let mut u2 = udaje(5);
        u2.vod = true;
        let v = r.sprava(SpravaIptv::Stanice(Box::new(u2)));
        assert!(v.prikazy.contains(&PrikazIptv::VodPredcitaj), "{:?}", v.prikazy);
        let ObrazovkaIptv::Stanice(zt) = &r.obrazovka else { panic!("Živá TV") };
        assert!(!zt.ma_vod_udaje(), "kategórie VOD predošlého zdroja v Živej TV nového");
    }

    /// H129 (kontrola, chladný systém): náhľad Filmov v ľavom menu (pokoj bez OK) – čo sa vypýta zo siete.
    #[test]
    fn h129_nahlad_filmov_bez_ok() {
        use orchidea_tv::Kluc;
        use orchidea_tv::iptv::{CastIptv as C, DruhVod, KategoriaVod, UdajeVod, ZiadostVod};
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        let mut u = udaje(20);
        u.vod = true;
        r.sprava(SpravaIptv::Stanice(Box::new(u)));
        let k = vec![KategoriaVod { id: "10".into(), meno: "Akcne".into() }];
        r.sprava(SpravaIptv::Vod(Box::new(UdajeVod {
            zdroj: "Doma".into(),
            kategorie_filmov: k,
            ..Default::default()
        })));
        let menu = |r: &RelaciaIptv| match &r.obrazovka {
            ObrazovkaIptv::Stanice(z) => (z.menu().zamerana(), z.menu().v_menu()),
            _ => panic!("Živá TV"),
        };
        let mut n = 0;
        while !menu(&r).1 && n < 10 {
            r.kluc(Kluc::Vlavo);
            n += 1;
        }
        r.kluc(Kluc::Zaciatok);
        let mut n = 0;
        while menu(&r).0 != Some(C::Filmy) && n < 12 {
            r.kluc(Kluc::Dole);
            n += 1;
        }
        assert_eq!(menu(&r), (Some(C::Filmy), true));
        let v = r.pokoj();
        eprintln!("H129 náhľad Filmov bez OK: {:?}", v.prikazy);
        assert!(
            !v.prikazy
                .contains(&PrikazIptv::VodPolozky(ZiadostVod { druh: DruhVod::Filmy, kategoria: None })),
            "náhľad Filmov (len prechod šípkou) sťahuje celý katalóg Všetky: {:?}",
            v.prikazy
        );
    }

    /// H131 (nález H129 D4): po náhľade (len kategórie) ▶ do stĺpca kategórií – až teraz položky VOD.
    #[test]
    fn h131_polozky_vod_az_po_vstupe() {
        use orchidea_tv::Kluc;
        use orchidea_tv::iptv::{CastIptv as C, DruhVod, KategoriaVod, UdajeVod, ZiadostVod};
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        let mut u = udaje(20);
        u.vod = true;
        r.sprava(SpravaIptv::Stanice(Box::new(u)));
        let k = vec![KategoriaVod { id: "10".into(), meno: "Akcne".into() }];
        r.sprava(SpravaIptv::Vod(Box::new(UdajeVod {
            zdroj: "Doma".into(),
            kategorie_filmov: k,
            ..Default::default()
        })));
        let menu = |r: &RelaciaIptv| match &r.obrazovka {
            ObrazovkaIptv::Stanice(z) => (z.menu().zamerana(), z.menu().v_menu()),
            _ => panic!("Živá TV"),
        };
        let mut n = 0;
        while !menu(&r).1 && n < 10 {
            r.kluc(Kluc::Vlavo);
            n += 1;
        }
        r.kluc(Kluc::Zaciatok);
        let mut n = 0;
        while menu(&r).0 != Some(C::Filmy) && n < 12 {
            r.kluc(Kluc::Dole);
            n += 1;
        }
        let v = r.pokoj();
        let ObrazovkaIptv::Stanice(zt) = &r.obrazovka else { panic!("Živá TV") };
        assert!(
            zt.vod_kategorie().len() >= 3,
            "kategórie VOD z pamäte hneď (bod 20): {:?}",
            zt.vod_kategorie()
        );
        assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazIptv::VodPolozky(_))), "{:?}", v.prikazy);
        let v = r.kluc(Kluc::Vpravo);
        assert!(!menu(&r).1, "▶ – zameranie v stĺpci kategórií");
        assert!(
            v.prikazy.contains(&PrikazIptv::VodPolozky(ZiadostVod { druh: DruhVod::Filmy, kategoria: None })),
            "po vstupe do stĺpca položky: {:?}",
            v.prikazy
        );
    }

    /// **H237** (vlastník 12. 12.: „Všetky sa načíta nesmierne dlho – kým sa kurzorom nepresuniem na inú položku a
    /// potom nevrátim, tak ich ani nenačíta“; denník 02: náhľad Seriálov 09:06:08, prvý pohyb až 09:06:54): náhľad
    /// Filmov v menu položky nepýta (H129 – prechádzanie menu), ďalší pokoj na nich áno – Všetky bez ▶; kláves medzi
    /// tým druhý pokoj zruší (prechádzanie nič nesťahuje); po vstupe do stĺpca sa nepýtajú druhý raz.
    #[test]
    fn h237_vsetky_po_pokoji_v_menu() {
        use orchidea_tv::Kluc;
        use orchidea_tv::iptv::{CastIptv as C, DruhVod, KategoriaVod, UdajeVod, ZiadostVod};
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        let mut u = udaje(20);
        u.vod = true;
        r.sprava(SpravaIptv::Stanice(Box::new(u)));
        let k = vec![KategoriaVod { id: "10".into(), meno: "Akcne".into() }];
        r.sprava(SpravaIptv::Vod(Box::new(UdajeVod {
            zdroj: "Doma".into(),
            kategorie_filmov: k.clone(),
            kategorie_serialov: k,
        })));
        let menu = |r: &RelaciaIptv| match &r.obrazovka {
            ObrazovkaIptv::Stanice(z) => (z.menu().zamerana(), z.menu().v_menu()),
            _ => panic!("Živá TV"),
        };
        let mut n = 0;
        while !menu(&r).1 && n < 10 {
            r.kluc(Kluc::Vlavo);
            n += 1;
        }
        r.kluc(Kluc::Zaciatok);
        let mut n = 0;
        while menu(&r).0 != Some(C::Filmy) && n < 12 {
            r.kluc(Kluc::Dole);
            n += 1;
        }
        let vsetky = |d| PrikazIptv::VodPolozky(ZiadostVod { druh: d, kategoria: None });
        let v = r.pokoj();
        assert!(!v.prikazy.contains(&vsetky(DruhVod::Filmy)), "prvý pokoj – len náhľad: {:?}", v.prikazy);
        assert_eq!(r.potrebny_pokoj(), Some(orchidea_tv::iptv::ziva::POKOJ_POLOZIEK_V_MENU_MS));
        let v = r.pokoj();
        assert!(v.prikazy.contains(&vsetky(DruhVod::Filmy)), "druhý pokoj – Všetky: {:?}", v.prikazy);
        assert!(
            v.zaznam.iter().any(|z| z.starts_with("IPTV: položky VOD v menu po pokoji")),
            "{:?}",
            v.zaznam
        );
        assert!(menu(&r).1, "zameranie ostáva v menu");
        assert_eq!(r.potrebny_pokoj(), None, "nič ďalšie");
        // ▶ do stĺpca – Všetky sa už nepýtajú znova
        let v = r.kluc(Kluc::Vpravo);
        assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazIptv::VodPolozky(_))), "{:?}", v.prikazy);
        // Seriály: náhľad, kláves (prechádzanie) – druhý pokoj sa ruší, Všetky seriálov sa nepýtajú
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Dole);
        assert_eq!(menu(&r), (Some(C::Serialy), true));
        let v = r.pokoj();
        assert!(!v.prikazy.contains(&vsetky(DruhVod::Serialy)), "{:?}", v.prikazy);
        assert!(r.potrebny_pokoj().is_some());
        r.kluc(Kluc::Hore);
        let v = r.pokoj();
        assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazIptv::VodPolozky(_))), "{:?}", v.prikazy);
    }

    /// H131 (nález H129 d2): pamäť staníc sa neprepíše zoznamom, v ktorom staníc ubudlo pod polovicu.
    #[test]
    fn h131_pamat_stanic_pri_ubudnuti() {
        assert!(!prepisat_pamat(Some(400), 150), "400 → 150 (skrátený zoznam)");
        assert!(!prepisat_pamat(Some(1), 0));
        assert!(prepisat_pamat(Some(400), 200));
        assert!(prepisat_pamat(Some(400), 900));
        assert!(prepisat_pamat(None, 3), "prvý zoznam");
        assert!(prepisat_pamat(Some(0), 0));
        assert!(prepisat_pamat(Some(usize::MAX), usize::MAX), "bez pretečenia");
    }

    /// H135 (nález H134 d1): skutočné zmenšenie balíka (riadne ukončené telo) sa do pamäte staníc uloží hneď;
    /// pri tele bez close_notify sa veľký úbytok odloží a rovnaký zoznam druhý raz po sebe sa uloží – aj keď je
    /// už na obrazovke (rovnaký text ako `pamat_text`). Predtým ostal na karte navždy starý väčší zoznam.
    #[test]
    fn h135_pamat_stanic_skutocne_zmensenie() {
        use PamatPoObnove as P;
        // 1200 → 500, riadne ukončené telo: uložiť (skutočné zmenšenie balíka)
        assert_eq!(pamat_po_obnove(true, Some(1200), 500, false, false), P::Ulozit);
        // to isté bez close_notify: odložiť (možno skrátené)
        assert_eq!(pamat_po_obnove(true, Some(1200), 500, true, false), P::Odlozit);
        // ďalšia obnova s rovnakým zoznamom (už na obrazovke, `iny_text == false`): uložiť
        assert_eq!(pamat_po_obnove(false, Some(500), 500, true, true), P::Ulozit);
        // po návrate z pamäte karty (zasa 1200 na obrazovke) a rovnakom menšom zozname: uložiť
        assert_eq!(pamat_po_obnove(true, Some(1200), 500, true, true), P::Ulozit);
        // bez zmeny textu a bez odloženého: nič; malý úbytok bez close_notify: uložiť
        assert_eq!(pamat_po_obnove(false, Some(500), 500, false, false), P::Nic);
        assert_eq!(pamat_po_obnove(true, Some(400), 300, true, false), P::Ulozit);
        assert_eq!(pamat_po_obnove(true, None, 3, true, false), P::Ulozit, "prvý zoznam");
        // odtlačok: rovnaký text = rovnaký, iný text = iný
        assert_eq!(odtlacok_pamate("z\ta\n"), odtlacok_pamate("z\ta\n"));
        assert_ne!(odtlacok_pamate("z\ta\n"), odtlacok_pamate("z\tb\n"));
    }

    /// H138 (d2) → H139 regresná: karta 1200 → obnova 1 bez close_notify 500 (odložiť) → obnova 2 bez close_notify 490
    /// (iný odtlačok): porovnáva sa s pamäťou na karte (1200), nie so zobrazeným zoznamom (500) – znova odložiť,
    /// nie uložiť 490 z 1200.
    #[test]
    fn h138_druhe_skratene_telo_sa_neulozi() {
        use PamatPoObnove as P;
        let karta = Some(1200);
        assert_eq!(
            pamat_po_obnove(true, pocet_pred_obnovou(karta, Some(1200)), 500, true, false),
            P::Odlozit
        );
        assert_eq!(
            pocet_pred_obnovou(karta, Some(500)),
            Some(1200),
            "zobrazený (skrátený) zoznam sa neberie"
        );
        assert_eq!(pamat_po_obnove(true, pocet_pred_obnovou(karta, Some(500)), 490, true, false), P::Odlozit);
        // rovnaký menší zoznam druhý raz po sebe – uložiť (H135)
        assert_eq!(pamat_po_obnove(true, pocet_pred_obnovou(karta, Some(490)), 490, true, true), P::Ulozit);
        // bez pamäte na karte – zobrazený zoznam ako doteraz; nič – prvý zoznam
        assert_eq!(pocet_pred_obnovou(None, Some(700)), Some(700));
        assert_eq!(pamat_po_obnove(true, pocet_pred_obnovou(None, None), 3, true, false), P::Ulozit);
    }

    /// H131 (nález H129 d7): odobratie zdroja zmaže pamäť staníc aj kategórie VOD, aj keď prvé zmazanie zlyhá.
    #[test]
    fn h131_odobratie_zdroja_zmaze_obe_pamate() {
        struct Pamat(Vec<String>);
        impl PamatStanic for Pamat {
            fn citaj(&mut self, _: &str) -> io::Result<Option<Vec<u8>>> {
                Ok(None)
            }
            fn zapis(&mut self, _: &str, _: &[u8]) -> io::Result<()> {
                Ok(())
            }
            fn zmaz(&mut self, z: &str) -> io::Result<()> {
                self.0.push(z.to_string());
                if self.0.len() == 1 { Err(io::Error::other("karta")) } else { Ok(()) }
            }
        }
        let mut p = Pamat(Vec::new());
        assert!(zmaz_pamat_zdroja(&mut p, "z1").is_err());
        assert_eq!(p.0, vec!["z1".to_string(), kluc_pamate_vod("z1")]);
    }

    /// H57-4: pohyb v zameranom ľavom menu Živej TV kreslí len pás menu na uloženom obsahu – bod po bode rovnako
    /// ako celé kreslenie; po správe vlákna (logo, program) a po návrate do obsahu celé kreslenie.
    #[test]
    fn h57_4_pas_menu_zivej_tv_ako_cele_kreslenie() {
        use orchidea_tv::Kluc;
        let v = vzhlad();
        for mierka in [2.0 / 3.0, 1.0] {
            let nova = || {
                let (mut r, _) = RelaciaIptv::nova(stupnica(), mierka);
                r.minuta(1_800_000_000, 3600);
                r.sprava(SpravaIptv::Stanice(Box::new(udaje(12))));
                r
            };
            let (mut r, mut vzor) = (nova(), nova());
            // do menu: ◀ do kategórií, ◀ do menu (celé kreslenie)
            for kl in [Kluc::Vlavo, Kluc::Vlavo, Kluc::Vlavo] {
                let (a, b) = (r.kluc(kl), vzor.kluc(kl));
                assert!(!matches!(a.krok, KrokIptv::KresliMenu) && !matches!(b.krok, KrokIptv::KresliMenu));
            }
            let ObrazovkaIptv::Stanice(z) = &r.obrazovka else { panic!("Živá TV") };
            assert!(z.menu().v_menu(), "menu zamerané");
            let k = r.kresli(&v).unwrap();
            let sirka = k.p.sirka;
            let mut tv = k.p.body;
            let mut pasov = 0;
            for kl in [Kluc::Dole, Kluc::Dole, Kluc::Hore, Kluc::Dole] {
                let krok = r.kluc(kl).krok;
                vzor.kluc(kl);
                match krok {
                    KrokIptv::Nic => continue,
                    KrokIptv::KresliMenu => {}
                    x => panic!("{mierka} {kl:?}: pohyb v menu {x:?}"),
                }
                let (pas, x0, y0) = r.kresli_menu(&v).expect("pás menu z pamäte");
                assert_eq!((x0, y0), (0, 0));
                for y in 0..pas.vyska {
                    let i = (y0 + y) * sirka + x0;
                    tv[i..i + pas.sirka].copy_from_slice(&pas.body[y * pas.sirka..(y + 1) * pas.sirka]);
                }
                pasov += 1;
                let cele = vzor.kresli(&v).unwrap().p.body;
                let rozdiel = tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count();
                assert_eq!(rozdiel, 0, "{mierka} {kl:?}: {rozdiel} bodov iných ako celé kreslenie");
            }
            assert!(pasov >= 2, "{mierka}: pohybov v menu {pasov}");
            // správa vlákna mení obsah – pás z pamäte už nie
            r.sprava(SpravaIptv::Zaznam("x".into()));
            assert!(r.kresli_menu(&v).is_none());
            assert!(r.kresli(&v).is_some() && r.kresli_menu(&v).is_some());
            // ▶ späť do obsahu – celé kreslenie, pás sa zahodí
            assert!(matches!(r.kluc(Kluc::Vpravo).krok, KrokIptv::Kresli));
            assert!(r.kresli(&v).is_some() && r.kresli_menu(&v).is_none() && r.pas_menu.is_none());
        }
    }

    /// H96 (vlastník 7. 12. 21:01, C 745fcec): menu bez OK v Živej TV – po pokoji (hostiteľ: `potrebny_pokoj` →
    /// `pokoj`) sa kategória (História, Obľúbené) ukáže zo staníc v pamäti a zameranie ostáva v menu; ▶ pred
    /// pokojom najprv náhľad, potom do obsahu; Hľadať, Filmy a Seriály (VOD bez ľavého menu) a Zdroje bez náhľadu.
    #[test]
    fn h96_menu_bez_ok_v_zivej_tv() {
        use orchidea_tv::Kluc;
        use orchidea_tv::iptv::{CastIptv as C, KategoriaStanic as K};
        use orchidea_tv::lave_menu::POKOJ_MENU_MS;
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.minuta(1_800_000_000, 3600);
        r.sprava(SpravaIptv::Stanice(Box::new(UdajeStanic {
            oblubene: vec![1, 3],
            historia: vec![2, 5],
            ..udaje(12)
        })));
        let ziva_tv = |r: &RelaciaIptv| match &r.obrazovka {
            ObrazovkaIptv::Stanice(z) => (z.menu().zamerana(), z.menu().v_menu(), z.aktivna_kategoria()),
            _ => panic!("Živá TV"),
        };
        assert_eq!(r.potrebny_pokoj(), None, "zameranie v obsahu");
        while !ziva_tv(&r).1 {
            r.kluc(Kluc::Vlavo);
        }
        assert_eq!(r.potrebny_pokoj(), None, "zameraná otvorená časť");
        // H120: zameranie na aktívnej časti (obsah – Obľúbené) – na Históriu od začiatku
        r.kluc(Kluc::Zaciatok);
        while ziva_tv(&r).0 != Some(C::Historia) {
            r.kluc(Kluc::Dole);
        }
        // H120: kratší pokoj Živej TV (časti z pamäte)
        assert_eq!(r.potrebny_pokoj(), Some(POKOJ_MENU_MS.min(orchidea_tv::iptv::ziva::POKOJ_NAHLADU_MS)));
        let v = r.pokoj();
        assert!(matches!(v.krok, KrokIptv::Kresli), "{:?}", v.krok);
        assert!(v.zaznam.iter().any(|z| z == "IPTV: náhľad menu – Historia"), "{:?}", v.zaznam);
        assert_eq!(
            ziva_tv(&r),
            (Some(C::Historia), true, K::Historia),
            "kategória ukázaná, zameranie v menu"
        );
        assert_eq!(r.potrebny_pokoj(), None, "raz po pohybe");
        assert!(matches!(r.pokoj().krok, KrokIptv::Nic));
        // ▶ pred pokojom: najprv Obľúbené (H452: jedna položka nad Históriou, záložka TV), potom do obsahu
        r.kluc(Kluc::Hore);
        assert_eq!(ziva_tv(&r).2, K::Historia, "pohyb bez pokoja kategóriu nemení");
        assert!(matches!(r.kluc(Kluc::Vpravo).krok, KrokIptv::Kresli));
        let (_, v_menu, k) = ziva_tv(&r);
        assert!(!v_menu && k == K::Oblubene, "{k:?}");
        assert_eq!(r.potrebny_pokoj(), None);
        // Hľadať, Filmy, Seriály a Zdroje (dolná skupina) bez náhľadu
        while !ziva_tv(&r).1 {
            r.kluc(Kluc::Vlavo);
        }
        while ziva_tv(&r).0 != Some(C::Hladat) {
            r.kluc(Kluc::Hore);
        }
        assert_eq!(r.potrebny_pokoj(), None, "Hľadať");
        for _ in 0..8 {
            r.kluc(Kluc::Dole);
            let (c, ..) = ziva_tv(&r);
            let ma = r.potrebny_pokoj().is_some();
            // H120: aktívne sú Obľúbené (obsah) – náhľad aj na Živú TV, Filmy a Seriály
            assert_eq!(ma, matches!(c, Some(C::Historia | C::ZivaTv | C::Filmy | C::Serialy)), "{c:?}");
            if c == Some(C::Filmy) {
                // Filmy bez OK v tej istej obrazovke – kategórie VOD sa vypýtajú, zameranie ostáva v menu
                let v = r.pokoj();
                assert!(matches!(v.krok, KrokIptv::Kresli) && ziva_tv(&r).1, "{v:?}");
                assert!(v.prikazy.contains(&PrikazIptv::VodOtvor), "{:?}", v.prikazy);
            }
        }
    }

    /// H57-3 (C 1f9de5d): pohyb v mriežke a kategóriách Živej TV prenesie len zmenené časti – obraz po nich je bod
    /// po bode rovnaký ako celé kreslenie; aj dva kroky naraz (spoločný obdĺžnik).
    #[test]
    fn h57_3_casti_zivej_tv_ako_cele_kreslenie() {
        use orchidea_tv::Kluc;
        let v = vzhlad();
        for (mierka, rozbalene) in [(2.0 / 3.0, false), (1.0, false), (1.0, true)] {
            let nova = || {
                let (mut r, _) = RelaciaIptv::nova(stupnica(), mierka);
                r.minuta(1_800_000_000, 3600);
                r.sprava(SpravaIptv::Stanice(Box::new(UdajeStanic {
                    menu_rozbalene: rozbalene,
                    ..udaje(40)
                })));
                r
            };
            let (mut r, mut vzor) = (nova(), nova());
            let k = r.kresli(&v).unwrap();
            let (sirka, vyska) = (k.p.sirka, k.p.vyska);
            let mut tv = k.p.body;
            let prenes =
                |tv: &mut Vec<u32>, casti: &[(orchidea_tv::navigacia::Obdlznik, orchidea_pismo::Platno)]| {
                    for (c, p) in casti {
                        let x0 = (c.x * mierka).round() as usize;
                        let y0 = (c.y * mierka).round() as usize;
                        assert!(x0 + p.sirka <= sirka && y0 + p.vyska <= vyska);
                        for y in 0..p.vyska {
                            let i = (y0 + y) * sirka + x0;
                            tv[i..i + p.sirka].copy_from_slice(&p.body[y * p.sirka..(y + 1) * p.sirka]);
                        }
                    }
                };
            let mut casti_spolu = 0;
            // jednotlivé kroky
            for kl in
                [Kluc::Vpravo, Kluc::Vpravo, Kluc::Dole, Kluc::Vlavo, Kluc::Dole, Kluc::Dole, Kluc::Hore]
            {
                let krok = r.kluc(kl).krok;
                vzor.kluc(kl);
                match krok {
                    KrokIptv::Nic => continue,
                    KrokIptv::KresliOblast(c) => match r.kresli_casti(&v, &c) {
                        Some(c) => {
                            casti_spolu += 1;
                            prenes(&mut tv, &c);
                        }
                        None => tv = r.kresli(&v).unwrap().p.body,
                    },
                    KrokIptv::Kresli => tv = r.kresli(&v).unwrap().p.body,
                    x => panic!("{mierka} {kl:?}: {x:?}"),
                }
                let cele = vzor.kresli(&v).unwrap().p.body;
                let rozdiel = tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count();
                assert_eq!(rozdiel, 0, "{mierka} {kl:?}: {rozdiel} bodov iných ako celé kreslenie");
            }
            assert!(casti_spolu >= 4, "{mierka}: krokov len s časťami {casti_spolu}");
            // dva kroky naraz (podržaná šípka) – spoločný obdĺžnik
            let (a, b) = (r.kluc(Kluc::Vpravo).krok, r.kluc(Kluc::Dole).krok);
            vzor.kluc(Kluc::Vpravo);
            vzor.kluc(Kluc::Dole);
            let (KrokIptv::KresliOblast(mut pa), KrokIptv::KresliOblast(pb)) = (a, b) else {
                panic!("dva kroky")
            };
            pa.extend(pb);
            let c = r.kresli_casti(&v, &pa).expect("časti oboch klávesov");
            prenes(&mut tv, &c);
            let cele = vzor.kresli(&v).unwrap().p.body;
            assert_eq!(tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count(), 0, "{mierka}: dva kroky");
        }
    }

    /// H57-3 (C e2b4f43): pohyb v mriežke knižnice VOD prenesie len zmenené časti – obraz po nich je bod po bode
    /// rovnaký ako celé kreslenie.
    #[test]
    fn h57_3_casti_kniznice_vod_ako_cele_kreslenie() {
        use orchidea_tv::Kluc;
        use orchidea_tv::iptv::{DruhVod, PolozkaVod, UdajeVod, ZiadostVod};
        let v = vzhlad();
        for mierka in [2.0 / 3.0, 1.0] {
            // H120: knižnica vložená do Živej TV (Filmy v stĺpci kategórií), zameranie do mriežky
            let nova = || {
                let (mut r, _) = RelaciaIptv::nova(stupnica(), mierka);
                r.sprava(SpravaIptv::Stanice(Box::new(udaje(20))));
                let p = r.otvor_vod(DruhVod::Filmy).prikazy;
                let ziadost = ZiadostVod { druh: DruhVod::Filmy, kategoria: None };
                assert!(p.contains(&PrikazIptv::VodPolozky(ziadost.clone())), "{p:?}");
                r.sprava(SpravaIptv::Vod(Box::new(UdajeVod { zdroj: "Doma".into(), ..Default::default() })));
                let polozky = (0..30)
                    .map(|i| PolozkaVod {
                        id: i,
                        meno: format!("Film {i}"),
                        rok: Some(2000 + i as u32),
                        plagat: false,
                    })
                    .collect();
                r.sprava(SpravaIptv::VodPolozky(ziadost, Some(polozky)));
                r.kluc(Kluc::Vpravo);
                let ObrazovkaIptv::Stanice(z) = &r.obrazovka else { panic!("Živá TV") };
                assert_eq!(z.zameranie().0, orchidea_tv::iptv::ZonaZivej::Mriezka, "mriežka plagátov");
                r
            };
            let (mut r, mut vzor) = (nova(), nova());
            let mut tv = r.kresli(&v).unwrap().p.body;
            let sirka = (1920.0 * mierka).round() as usize;
            let mut s_castami = 0;
            for kl in
                [Kluc::Vpravo, Kluc::Vpravo, Kluc::Dole, Kluc::Vlavo, Kluc::Dole, Kluc::Hore, Kluc::Vpravo]
            {
                let krok = r.kluc(kl).krok;
                vzor.kluc(kl);
                match krok {
                    KrokIptv::Nic => continue,
                    KrokIptv::KresliOblast(c) => match r.kresli_casti(&v, &c) {
                        Some(c) => {
                            s_castami += 1;
                            for (o, p) in &c {
                                let (x0, y0) =
                                    ((o.x * mierka).round() as usize, (o.y * mierka).round() as usize);
                                for y in 0..p.vyska {
                                    let i = (y0 + y) * sirka + x0;
                                    tv[i..i + p.sirka]
                                        .copy_from_slice(&p.body[y * p.sirka..(y + 1) * p.sirka]);
                                }
                            }
                        }
                        None => tv = r.kresli(&v).unwrap().p.body,
                    },
                    KrokIptv::Kresli => tv = r.kresli(&v).unwrap().p.body,
                    x => panic!("{mierka} {kl:?}: {x:?}"),
                }
                let cele = vzor.kresli(&v).unwrap().p.body;
                let rozdiel = tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count();
                assert_eq!(rozdiel, 0, "{mierka} {kl:?}: {rozdiel} bodov iných ako celé kreslenie");
            }
            assert!(s_castami >= 3, "{mierka}: krokov len s časťami {s_castami}");
        }
    }

    /// H62: Živá TV (pohyb výrezmi) → knižnica VOD → Späť: obraz Živej TV z pamäte relácie bez kreslenia, bod po
    /// bode ako nové kreslenie aj ako obraz na televízore.
    #[test]
    fn h62_navrat_iptv_z_pamate() {
        use orchidea_tv::Kluc;
        let v = vzhlad();
        let nakresli = |r: &mut RelaciaIptv| {
            let k = r.kresli(&v).unwrap();
            let body = k.p.body.clone();
            r.vrat_kreslic(k);
            body
        };
        let nova = || {
            let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
            r.minuta(1_800_000_000, 3600);
            r.sprava(SpravaIptv::Stanice(Box::new(udaje(20))));
            r
        };
        let (mut r, mut vzor) = (nova(), nova());
        let mut tv = nakresli(&mut r);
        for kl in [Kluc::Vpravo, Kluc::Dole, Kluc::Vpravo] {
            vzor.kluc(kl);
            match r.kluc(kl).krok {
                KrokIptv::KresliOblast(c) => match r.kresli_casti(&v, &c) {
                    Some(c) => {
                        for (o, p) in &c {
                            let (x0, y0) = (o.x.round() as usize, o.y.round() as usize);
                            for y in 0..p.vyska {
                                let i = (y0 + y) * 1920 + x0;
                                tv[i..i + p.sirka].copy_from_slice(&p.body[y * p.sirka..(y + 1) * p.sirka]);
                            }
                        }
                    }
                    None => tv = nakresli(&mut r),
                },
                KrokIptv::Kresli => tv = nakresli(&mut r),
                KrokIptv::Nic => {}
                x => panic!("{x:?}"),
            }
        }
        // správa zdrojov nad Živou TV (Živá TV do zásobníka aj s obrazom; H120: Filmy a Seriály sú v Živej TV)
        r.otvor_spravu_zdrojov();
        let z = vec![ZdrojVyberu { id: "z1".into(), menovka: "Doma".into(), xtream: true, aktivny: true }];
        assert!(matches!(r.sprava(SpravaIptv::Zdroje(z)).krok, KrokIptv::Kresli));
        assert_eq!(r.obrazy.len(), 1, "obraz Živej TV v zásobníku");
        nakresli(&mut r);
        // Späť → obraz Živej TV z pamäte
        assert!(matches!(r.kluc(Kluc::Spat).krok, KrokIptv::Kresli));
        assert!(matches!(r.obrazovka, ObrazovkaIptv::Stanice(_)) && r.navrat.is_some());
        let z_pamate = nakresli(&mut r);
        let cele = vzor.kresli(&v).unwrap().p.body;
        assert_eq!(
            z_pamate.iter().zip(cele.iter()).filter(|(a, b)| a != b).count(),
            0,
            "obraz z pamäte = celé"
        );
        assert_eq!(z_pamate, tv, "to isté, čo bolo na televízore");
    }

    #[test]
    fn relacia_iptv_obrazovky_a_prepinanie() {
        use orchidea_tv::Kluc;
        let (mut r, p) = RelaciaIptv::nova(stupnica(), 1.0);
        assert_eq!(p, vec![PrikazIptv::Otvor]);
        assert!(r.kresli(&vzhlad()).is_none(), "kým vlákno neodpovie, ostáva Domov");
        // bez zdroja → pridanie zdroja; zdroj vybraný a overenie
        assert!(matches!(r.sprava(SpravaIptv::BezZdroja).krok, KrokIptv::Kresli));
        assert!(matches!(r.obrazovka, ObrazovkaIptv::Pridanie(_)) && !r.pise_text());
        r.kluc(Kluc::Ok);
        assert!(r.pise_text(), "pole adresy");
        // chyba zdroja od vlákna vráti obrazovku na krok s hlásením
        assert!(matches!(
            r.sprava(SpravaIptv::ChybaZdroja(ChybaZdroja::Adresa)).krok,
            KrokIptv::Nic | KrokIptv::Kresli
        ));
        // stanice prídu, keď sa overuje – inak (zrušené) sa zahodia
        assert!(matches!(r.sprava(SpravaIptv::Stanice(Box::new(udaje(3)))).krok, KrokIptv::Nic));
        assert!(matches!(r.obrazovka, ObrazovkaIptv::Pridanie(_)));
        // priamo zo stavu Ziadna (Otvor so zdrojom) → zoznam staníc s časom
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.minuta(1_800_000_000, 3600);
        assert!(matches!(r.sprava(SpravaIptv::Stanice(Box::new(udaje(3)))).krok, KrokIptv::Kresli));
        assert!(r.kresli(&vzhlad()).is_some());
        // OK na zameranej stanici → úloha od vlákna; stanica je prehrávaná (CH+/CH−)
        let v = r.kluc(Kluc::Vpravo);
        let v2 = r.kluc(Kluc::Ok);
        assert!(
            v.prikazy.iter().chain(&v2.prikazy).any(|p| matches!(p, PrikazIptv::Prehraj(_))),
            "{v:?} {v2:?}"
        );
        assert!(r.prehravana.is_some());
        // CH+/CH− dookola v aktívnej skupine
        r.prehravana = Some(2);
        assert_eq!((r.susedna(1), r.susedna(-1)), (Some(0), Some(1)));
        // číslo stanice z ovládača: po pauze alebo hneď po štvrtej číslici; neexistujúce len do záznamu
        // (H171: stanice 1–3 – každé číslo je jednoznačné; tu skúška cesty s pauzou, jednoznačné v h171_cislo_hned)
        r.cislo_hned = false;
        let t0 = std::time::Instant::now();
        assert!(r.kluc(Kluc::Cislica(2)).prikazy.is_empty());
        assert!(r.termin().is_some());
        assert!(r.cas_vyprsal(t0).prikazy.is_empty(), "pred pauzou nič");
        assert!(
            r.cas_vyprsal(t0 + std::time::Duration::from_secs(2)).prikazy.is_empty(),
            "14. 12.: pauza 2,5 s"
        );
        // kláves berie čas `Instant::now()` (o chvíľu po t0) – rezerva 0,5 s
        let v = r.cas_vyprsal(t0 + PAUZA_CISLA + std::time::Duration::from_millis(500));
        assert_eq!((v.prikazy, r.prehravana), (vec![PrikazIptv::Prehraj(1)], Some(1)));
        for c in [0, 0] {
            r.cislica(c, t0);
        }
        assert!(matches!(r.cislica(0, t0).krok, KrokIptv::Kresli), "rozpísané číslo v hlavičke");
        assert_eq!(r.rozpisane_cislo(), Some((0, 3, None)), "000 nie je v zozname");
        let v = r.cislica(3, t0);
        assert_eq!(v.prikazy, vec![PrikazIptv::Prehraj(2)], "číslo 0003 po štvrtej číslici");
        assert_eq!(r.rozpisane_cislo(), None);
        r.cislica(1, t0);
        assert_eq!(r.rozpisane_cislo(), Some((1, 1, Some("S0"))));
        r.cislica(9, t0);
        let v = r.cas_vyprsal(t0 + PAUZA_CISLA);
        // H120 (bod 23): číslo, ktoré nie je v zozname – hlásenie ostane 2 s, potom sa skryje
        assert_eq!(r.rozpisane_cislo(), Some((19, 2, None)));
        assert!(v.prikazy.is_empty() && v.zaznam[0].contains("číslo 19 → stanica nie je v zozname"), "{v:?}");
        let t = r.termin().expect("termín skrytia hlásenia");
        assert!(t >= t0 + std::time::Duration::from_secs(4));
        assert!(matches!(r.cas_vyprsal(t).krok, KrokIptv::Kresli), "hlásenie preč z hlavičky");
        assert_eq!((r.rozpisane_cislo(), r.termin()), (None, None));
        // H171: stanica odmietnutá serverom (HTTP 4xx) – hlásenie v paneli čísla zoznamu 4 s, potom preč
        assert!(matches!(r.stanica_nedostupna(1, orchidea_tv::texty::Jazyk::Sk, t0).krok, KrokIptv::Kresli));
        let meno = |r: &RelaciaIptv| match &r.obrazovka {
            ObrazovkaIptv::Stanice(z) => z.cislo().and_then(|c| c.meno.clone()),
            _ => None,
        };
        assert_eq!(meno(&r).as_deref(), Some("S1 – Stanica teraz nevysiela"));
        assert_eq!(r.termin(), Some(t0 + HLASENIE_STANICE));
        assert!(
            r.cas_vyprsal(t0 + HLASENIE_STANICE - std::time::Duration::from_millis(1)).prikazy.is_empty()
        );
        assert!(meno(&r).is_some(), "pred lehotou ostáva");
        assert!(matches!(r.cas_vyprsal(t0 + HLASENIE_STANICE).krok, KrokIptv::Kresli), "hlásenie preč");
        assert_eq!((meno(&r), r.termin()), (None, None));
        // H418: obsadený účet Xtream – presnejšie hlásenie (12 s), len kým zoznam ukazuje hlásenie o tej istej stanici
        let predtym = (r.prehravana, r.hra);
        (r.prehravana, r.hra) = (Some(1), false);
        let obsadeny = || SpravaIptv::UcetObsadeny { stanica: 1, najviac: 2 };
        assert!(r.sprava(obsadeny()).zaznam.is_empty(), "bez hlásenia o stanici nič");
        assert_eq!(meno(&r), None);
        r.stanica_nedostupna(1, orchidea_tv::texty::Jazyk::Cs, t0);
        let v = r.sprava(obsadeny());
        assert!(matches!(v.krok, KrokIptv::Kresli) && v.zaznam[0].contains("účet obsadený"), "{v:?}");
        assert_eq!(
            meno(&r).as_deref(),
            Some(
                "Účet IPTV se právě používá na jiném zařízení (povoleno: 2). Ukončete sledování jinde a zkuste znovu."
            )
        );
        let koniec = r.termin().expect("termín hlásenia účtu");
        assert!(koniec >= t0 + HLASENIE_UCTU);
        assert!(matches!(r.cas_vyprsal(koniec).krok, KrokIptv::Kresli));
        // iná stanica medzitým – staré hlásenie účtu sa neukáže
        r.stanica_nedostupna(1, orchidea_tv::texty::Jazyk::Sk, t0);
        r.prehravana = Some(2);
        assert!(r.sprava(obsadeny()).zaznam.is_empty());
        assert_eq!(meno(&r).as_deref(), Some("S1 – Stanica teraz nevysiela"));
        let koniec = r.termin().unwrap();
        r.cas_vyprsal(koniec);
        (r.prehravana, r.hra) = predtym;
        // H120: OK počas písania čísla = stanica hneď; číslo hrajúcej stanice ju nespúšťa znova
        r.cislica(2, t0);
        assert!(r.pise_cislo());
        let v = r.kluc(Kluc::Ok);
        assert_eq!(v.prikazy, vec![PrikazIptv::Prehraj(1)]);
        assert!(v.zaznam.iter().any(|z| z == "IPTV: číslo 2 → stanica (OK)"), "{:?}", v.zaznam);
        assert!(!r.pise_cislo() && r.termin().is_none());
        r.hra = true;
        r.cislica(2, t0);
        let v = r.potvrd_cislo();
        assert!(v.prikazy.is_empty() && v.zaznam.iter().any(|z| z.contains("už hrá")), "{v:?}");
        r.hra = false;
        // H171: jednoznačné číslo (stanice 1–3: „2“ sa ďalšou číslicou nezmení na inú stanicu) – hneď, bez pauzy
        r.cislo_hned = true;
        let v = r.cislica(2, t0);
        assert_eq!(v.prikazy, vec![PrikazIptv::Prehraj(1)]);
        assert!(v.zaznam.iter().any(|z| z == "IPTV: číslo 2 → stanica (jednoznačné)"), "{:?}", v.zaznam);
        assert!(!r.pise_cislo() && r.termin().is_none());
        // nula na začiatku čaká ďalej
        assert!(r.cislica(0, t0).prikazy.is_empty() && r.pise_cislo());
        r.cas_vyprsal(t0 + std::time::Duration::from_secs(10));
        r.cas_vyprsal(t0 + std::time::Duration::from_secs(20));
        // Domov aj Späť zo zoznamu → odchod (stav na kartu)
        let v = r.kluc(Kluc::Domov);
        assert!(matches!(v.krok, KrokIptv::Zavriet) && v.prikazy == vec![PrikazIptv::Odchod]);
        // chyba staníc uloženého zdroja → obrazovka chyby C: Skúsiť znova (zameraná) → Otvor; Pridať zdroj; Späť
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        let chyba =
            || SpravaIptv::ChybaStanic { druh: orchidea_tv::iptv::DruhChybyIptv::Siet, zdroj: "Doma".into() };
        assert!(matches!(r.sprava(chyba()).krok, KrokIptv::Kresli));
        assert!(matches!(r.obrazovka, ObrazovkaIptv::Chyba(_)) && r.kresli(&vzhlad()).is_some());
        assert_eq!(r.kluc(Kluc::Ok).prikazy, vec![PrikazIptv::Otvor]);
        let v = r.kluc(Kluc::Spat);
        assert!(matches!(v.krok, KrokIptv::Zavriet) && v.prikazy == vec![PrikazIptv::Odchod]);
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.sprava(chyba());
        let mut pridat = None;
        for _ in 0..3 {
            let v = r.kluc(Kluc::Vpravo);
            let v2 = r.kluc(Kluc::Dole);
            let _ = (v, v2);
            if let ObrazovkaIptv::Chyba(c) = &r.obrazovka
                && c.zamerane() == orchidea_tv::iptv::PrikazChybyIptv::PridatZdroj
            {
                pridat = Some(());
                break;
            }
        }
        assert!(pridat.is_some(), "Pridať zdroj sa dá zamerať");
        r.kluc(Kluc::Ok);
        assert!(matches!(r.obrazovka, ObrazovkaIptv::Pridanie(_)));
        assert_eq!(druh_chyby_iptv(&Chyba::Stav(401)), orchidea_tv::iptv::DruhChybyIptv::Prihlasenie);
        assert_eq!(druh_chyby_iptv(&Chyba::Odpoved("x".into())), orchidea_tv::iptv::DruhChybyIptv::Zoznam);
    }

    #[test]
    fn vlakno_iptv_pridanie_hladanie_prehratie_stav() {
        let p = priecinok("vlakno");
        let cesty = Arc::new(Mutex::new(Vec::new()));
        let c = cesty.clone();
        let vytvor: VytvorKlientaIptv =
            Box::new(move || lyra_iptv::Klient::novy(Box::new(Prenos(c.clone()))));
        let (stx, srx) = std::sync::mpsc::channel();
        let tx = spusti_vlakno(
            Box::new(UlozenieIptv(p.clone())),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna IPTV");
        let preskoc_zaznam = || loop {
            match dalsia() {
                SpravaIptv::Zaznam(z) => assert!(!z.contains("tajne") && !z.contains("/p/"), "{z}"),
                s => break s,
            }
        };
        // prázdna karta → pridanie zdroja
        tx.send(PrikazIptv::Otvor).unwrap();
        assert!(matches!(preskoc_zaznam(), SpravaIptv::BezZdroja));
        // zlý zoznam (404) → krok adresy, nič sa neuloží
        tx.send(PrikazIptv::Pridaj(ZadanyZdroj::M3u {
            adresa: "http://iptv.test/nie.m3u".into(),
            nazov: String::new(),
        }))
        .unwrap();
        assert!(matches!(preskoc_zaznam(), SpravaIptv::ChybaZdroja(ChybaZdroja::Adresa)));
        assert_eq!(ZoznamZdrojov::nacitaj(&mut UlozenieIptv(p.clone())).unwrap().zdroje.len(), 0);
        // dobrý zoznam → stanice a zdroj na karte
        tx.send(PrikazIptv::Pridaj(ZadanyZdroj::M3u {
            adresa: "http://iptv.test/zoznam.m3u".into(),
            nazov: "Doma".into(),
        }))
        .unwrap();
        match preskoc_zaznam() {
            SpravaIptv::Stanice(u) => {
                assert_eq!(u.zdroj, "Doma");
                assert_eq!(u.stanice.len(), 2);
                assert!(u.stanice[0].logo && !u.stanice[1].logo);
                assert!(u.oblubene.is_empty() && u.posledna.is_none());
            }
            x => panic!("{x:?}"),
        }
        assert_eq!(ZoznamZdrojov::nacitaj(&mut UlozenieIptv(p.clone())).unwrap().zdroje.len(), 1);
        // hľadanie bez diakritiky
        tx.send(PrikazIptv::Hladaj("sport".into())).unwrap();
        assert!(matches!(preskoc_zaznam(), SpravaIptv::Vysledky(v) if v == vec![1]));
        // obľúbená a prehratie – úloha s adresou (skrytou v Debug); H202: obľúbená hneď na kartu, posledná stanica
        // až pri odchode
        tx.send(PrikazIptv::Oblubena(1, true)).unwrap();
        tx.send(PrikazIptv::Prehraj(1)).unwrap();
        match preskoc_zaznam() {
            SpravaIptv::Uloha(u) => {
                assert_eq!(u.adresa, "http://iptv.test/p/2.m3u8");
                assert!(u.hls && u.nazov.as_deref() == Some("Šport HD"));
                assert!(!format!("{u:?}").contains("/p/2"), "{u:?}");
                assert_eq!(u.jazyk_zvuku, None, "jazyk zvuku ešte nezapamätaný");
            }
            x => panic!("{x:?}"),
        }
        // H80/H193: vlastník prepol jazyk zvuku – opätovné otvorenie tej istej stanice ho nesie v úlohe, iná
        // stanica nie (inteligentný výber – poradie jazykov) a po prepnutí ani tá istá; na kartu nič
        tx.send(PrikazIptv::JazykZvuku(1, "eng".into())).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::Zaznam(z) if z.starts_with("IPTV: jazyk zvuku stanice ")
            && z.ends_with("– en (do prepnutia stanice)")));
        tx.send(PrikazIptv::Prehraj(1)).unwrap();
        match preskoc_zaznam() {
            SpravaIptv::Uloha(u) => assert_eq!(u.jazyk_zvuku.as_deref(), Some("en")),
            x => panic!("{x:?}"),
        }
        tx.send(PrikazIptv::Prehraj(0)).unwrap();
        match preskoc_zaznam() {
            SpravaIptv::Uloha(u) => assert_eq!(u.jazyk_zvuku, None, "iná stanica – inteligentný výber"),
            x => panic!("{x:?}"),
        }
        tx.send(PrikazIptv::Prehraj(1)).unwrap();
        match preskoc_zaznam() {
            SpravaIptv::Uloha(u) => assert_eq!(u.jazyk_zvuku, None, "po prepnutí stanice voľba neplatí"),
            x => panic!("{x:?}"),
        }
        // H202: obľúbená stanica hneď na karte, posledná stanica až pri odchode
        let s = StavIptv::nacitaj(&mut UlozenieIptv(p.clone())).unwrap();
        assert_eq!((s.oblubene.len(), s.posledna), (1, None));
        tx.send(PrikazIptv::Odchod).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::Zaznam(z) if z == "IPTV: stav uložený"));
        let j = UlozenieIptv(p.clone()).citaj(Zaznam::JazykyZvuku).unwrap();
        assert!(j.is_none_or(|j| !String::from_utf8(j).unwrap().contains("\ten")), "jazyk na karte nie");
        // R I4: teraz/ďalej z XMLTV (raz na okno) a logo – len pre stanice s programom a logom
        let t = 1_796_470_200; // 5. 12. 2026 11:30 UTC
        tx.send(PrikazIptv::Program { stanice: vec![0, 1], teraz: t, viditelne: vec![0, 1] }).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::Zaznam(z) if z == "IPTV: program – 2 relácií"));
        match dalsia() {
            SpravaIptv::Program { stanica: 0, teraz: Some(a), dalej: Some(b) } => {
                assert_eq!((a.nazov.as_str(), b.nazov.as_str()), ("Spravy", "Pocasie"))
            }
            x => panic!("{x:?}"),
        }
        assert!(matches!(dalsia(), SpravaIptv::Program { stanica: 1, teraz: None, dalej: None }));
        tx.send(PrikazIptv::Program { stanice: vec![0], teraz: t + 60, viditelne: vec![0, 1] }).unwrap();
        assert!(
            matches!(dalsia(), SpravaIptv::Program { stanica: 0, .. }),
            "program z pamäte bez nového sťahovania"
        );
        tx.send(PrikazIptv::Loga { stanice: vec![0, 1], sirka: 64, vyska: 36 }).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::Logo(0, p) if p.w > 0));
        assert_eq!(cesty.lock().unwrap().iter().filter(|c| *c == "/epg.xml").count(), 1);
        // znova otvoriť: posledná stanica a obľúbená zo stavu
        tx.send(PrikazIptv::Otvor).unwrap();
        match preskoc_zaznam() {
            SpravaIptv::Stanice(u) => assert_eq!((u.oblubene.clone(), u.posledna), (vec![1], Some(1))),
            x => panic!("{x:?}"),
        }
        // stanice z pamäte – zoznam sa nesťahoval znova
        assert_eq!(cesty.lock().unwrap().iter().filter(|c| *c == "/zoznam.m3u").count(), 1);
        drop(tx);
        let _ = std::fs::remove_dir_all(&p.0);
    }

    /// H45: skúšobné logo PNG s alfou (priehľadné pozadie, biely obdĺžnik v strede).
    fn logo_s_alfou(w: usize, h: usize) -> Vec<u8> {
        use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
        let v: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let (x, y) = (i % w, i / w);
                let vnutri = (w / 4..w * 3 / 4).contains(&x) && (h / 4..h * 3 / 4).contains(&y);
                if vnutri { [255, 255, 255, 255] } else { [0, 0, 0, 0] }
            })
            .collect();
        let o = Obraz::novy(w, h, Model::Rgb, true, Vzorky::U8(v)).unwrap();
        orchidea_formaty::png::zapis(&o, &Default::default()).unwrap()
    }

    /// H45: skúšobný server Xtream s `n` stanicami (logo každej `http://tv.test/l<i>.png`, krátky program) a
    /// oneskorením každej požiadavky; počíta žiadosti log.
    struct PrenosStanic {
        n: usize,
        oneskorenie: Duration,
        logo: Arc<Vec<u8>>,
        loga: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl lyra_iptv::Prenos for PrenosStanic {
        fn posli(
            &mut self,
            url: &orchidea_siet::http::Url,
            _polia: &[(&str, &str)],
        ) -> Result<lyra_iptv::Odpoved, Chyba> {
            let c = url.cesta.clone();
            std::thread::sleep(self.oneskorenie);
            let akcia = c.split(['?', '&']).find_map(|x| x.strip_prefix("action=")).unwrap_or("");
            let telo: Vec<u8> = if c.starts_with("/l") && c.ends_with(".png") {
                self.loga.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                self.logo.to_vec()
            } else {
                match akcia {
                    "" => br#"{"user_info":{"auth":1,"status":"Active"},"server_info":{}}"#.to_vec(),
                    "get_live_categories" => br#"[{"category_id":"1","category_name":"Vsetko"}]"#.to_vec(),
                    "get_live_streams" => {
                        let v: Vec<String> = (0..self.n)
                            .map(|i| {
                                format!(
                                    r#"{{"stream_id":{},"num":{},"name":"Stanica {i}","category_id":"1","stream_icon":"http://tv.test/l{i}.png"}}"#,
                                    1000 + i,
                                    i + 1
                                )
                            })
                            .collect();
                        format!("[{}]", v.join(",")).into_bytes()
                    }
                    "get_short_epg" => br#"{"epg_listings":[{"title":"Spravy","start_timestamp":"1796470000","stop_timestamp":"1796473600"},{"title":"Film","start_timestamp":"1796473600","stop_timestamp":"1796480800"}]}"#.to_vec(),
                    _ => b"[]".to_vec(),
                }
            };
            Ok(lyra_iptv::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav: 200,
                    dovod: String::new(),
                    polia: Vec::new(),
                },
                telo: Box::new(io::Cursor::new(telo)),
            })
        }
    }

    /// H45: sťahovač služby plagátov nad tým istým skúšobným serverom (oneskorenie, počítadlo log).
    struct StahovacStanic(Arc<Vec<u8>>, Duration, Arc<std::sync::atomic::AtomicUsize>);

    impl crate::plagaty::Stahovac for StahovacStanic {
        fn stiahni(
            &mut self,
            a: &str,
            _: usize,
            _: Option<fn(&str) -> bool>,
        ) -> Result<Vec<u8>, &'static str> {
            std::thread::sleep(self.1);
            if a.starts_with("http://tv.test/l") && a.ends_with(".png") {
                self.2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(self.0.to_vec())
            } else {
                Err("HTTP")
            }
        }
    }

    fn sluzba_stanic(
        logo: &Arc<Vec<u8>>,
        oneskorenie: Duration,
        loga: &Arc<std::sync::atomic::AtomicUsize>,
    ) -> crate::plagaty::Plagaty {
        let (l, n) = (Arc::clone(logo), Arc::clone(loga));
        crate::plagaty::Plagaty::spusti(
            crate::plagaty::VLAKIEN,
            Arc::new(move || {
                Box::new(StahovacStanic(Arc::clone(&l), oneskorenie, Arc::clone(&n)))
                    as Box<dyn crate::plagaty::Stahovac>
            }),
            None,
            Box::new(|r| assert!(!r.contains("http"), "{r}")),
        )
    }

    /// Vlákno IPTV (so službou plagátov alebo po starom) nad serverom `PrenosStanic` – stanice zdroja Xtream.
    fn vlakno_stanic(
        meno: &str,
        n: usize,
        oneskorenie: Duration,
        sluzba: Option<crate::plagaty::Plagaty>,
        loga: &Arc<std::sync::atomic::AtomicUsize>,
    ) -> (Sender<PrikazIptv>, Receiver<SpravaIptv>, Box<UdajeStanic>, crate::s3::Priecinok) {
        let p = priecinok(meno);
        let logo = Arc::new(logo_s_alfou(160, 90));
        let loga = Arc::clone(loga);
        let vytvor: VytvorKlientaIptv = Box::new(move || {
            lyra_iptv::Klient::novy(Box::new(PrenosStanic {
                n,
                oneskorenie,
                logo: Arc::clone(&logo),
                loga: Arc::clone(&loga),
            }))
        });
        let (stx, srx) = std::sync::mpsc::channel();
        let tx = spusti_vlakno_so_sluzbou(
            Box::new(UlozenieIptv(p.clone())),
            None,
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
            sluzba,
        )
        .unwrap();
        tx.send(PrikazIptv::Pridaj(ZadanyZdroj::Xtream {
            server: "http://tv.test".into(),
            meno: "m".into(),
            heslo: "h".into(),
            nazov: "Skuska".into(),
        }))
        .unwrap();
        loop {
            match srx.recv_timeout(Duration::from_secs(30)).expect("stanice") {
                SpravaIptv::Stanice(u) => return (tx, srx, u, p),
                SpravaIptv::Zaznam(_) => {}
                x => panic!("{x:?}"),
            }
        }
    }

    #[test]
    fn loga_cez_sluzbu_plagatov_predsien_a_relacia() {
        let logo = Arc::new(logo_s_alfou(160, 90));
        let pocet = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let sl = sluzba_stanic(&logo, Duration::ZERO, &pocet);
        let (tx, srx, u, p) = vlakno_stanic("loga-sluzba", 40, Duration::ZERO, Some(sl), &pocet);
        assert_eq!(u.stanice.len(), 40);
        assert!(u.stanice.iter().all(|s| s.logo));
        // relácia: celý zoznam – viditeľné, potom strana pod (nad prvou stranou nič), v obdĺžniku riadka; len pri zmene
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        r.loga_sluzbou = true;
        let v = r.sprava(SpravaIptv::Stanice(u));
        let ObrazovkaIptv::Stanice(z) = &r.obrazovka else { panic!() };
        let viditelne = z.viditelne();
        let (lw, lh) = z.rozmer_loga();
        let loga = v.prikazy.iter().find_map(|p| match p {
            PrikazIptv::Loga { stanice, sirka, vyska } => Some((stanice.clone(), *sirka, *vyska)),
            _ => None,
        });
        let (stanice, sirka, vyska) = loga.expect("príkaz log");
        assert_eq!(stanice[..viditelne.len()], viditelne[..]);
        assert_eq!(stanice.len(), (2 * viditelne.len()).min(40), "viditeľné + strana pod");
        assert_eq!((sirka, vyska), (lw.round() as usize, lh.round() as usize));
        assert!(v.prikazy.iter().any(|p| matches!(p, PrikazIptv::Program { .. })), "program po starom");
        let v = r.kluc(orchidea_tv::Kluc::Vpravo);
        assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazIptv::Loga { .. })), "bez zmeny sa neposiela");
        // predsieň: logá zo služby (s alfou, v obdĺžniku), program z vlákna
        for p in v.prikazy {
            tx.send(p).unwrap();
        }
        tx.send(PrikazIptv::Loga { stanice: stanice.clone(), sirka, vyska }).unwrap();
        let mut prisli = std::collections::BTreeSet::new();
        while prisli.len() < stanice.len() {
            match srx.recv_timeout(Duration::from_secs(10)).expect("logo") {
                SpravaIptv::Logo(i, l) => {
                    // malé logo sa nezväčšuje (mriežka staníc C 52af06a má väčšie karty ako pôvodný riadok)
                    assert!(l.w <= sirka && l.h <= vyska, "{}×{}", l.w, l.h);
                    assert!(orchidea_tv::s3::ma_priehladnost(&l));
                    let rv = r.sprava(SpravaIptv::Logo(i, l));
                    // H120: logo prekreslí len kartu (časti)
                    assert!(viditelne.contains(&i) == matches!(rv.krok, KrokIptv::KresliOblast(_)), "{i}");
                    prisli.insert(i);
                }
                SpravaIptv::Zaznam(_) | SpravaIptv::Program { .. } => {}
                x => panic!("{x:?}"),
            }
        }
        assert!(r.poslane_loga.is_empty());
        assert_eq!(pocet.load(std::sync::atomic::Ordering::SeqCst), stanice.len());
        // kreslenie s logami s alfou
        assert!(r.kresli(&vzhlad()).is_some());
        drop(tx);
        let _ = std::fs::remove_dir_all(&p.0);
    }

    /// H82: skúšobný server Xtream – `n` staníc (logo stanice 0 má v adrese prihlasovacie údaje), živé stanice
    /// s oneskorením, krátky program s oneskorením; zapisuje požiadavky (`akcia` a `stream_id`) a najviac súbežných
    /// požiadaviek na program.
    #[derive(Clone, Default)]
    struct ServerH82 {
        poziadavky: Arc<Mutex<Vec<String>>>,
        naraz: Arc<std::sync::atomic::AtomicUsize>,
        najviac_naraz: Arc<std::sync::atomic::AtomicUsize>,
    }

    struct PrenosH82 {
        n: usize,
        zive: Duration,
        epg: Duration,
        s: ServerH82,
    }

    impl lyra_iptv::Prenos for PrenosH82 {
        fn posli(
            &mut self,
            url: &orchidea_siet::http::Url,
            _polia: &[(&str, &str)],
        ) -> Result<lyra_iptv::Odpoved, Chyba> {
            use std::sync::atomic::Ordering::SeqCst;
            let c = url.cesta.clone();
            let pole =
                |m: &str| c.split(['?', '&']).find_map(|x| x.strip_prefix(m)).unwrap_or("").to_string();
            let akcia = pole("action=");
            self.s.poziadavky.lock().unwrap().push(format!("{akcia}{}", pole("stream_id=")));
            let telo: Vec<u8> = match akcia.as_str() {
                "" => br#"{"user_info":{"auth":1,"status":"Active","allowed_output_formats":["m3u8"]},"server_info":{}}"#
                    .to_vec(),
                "get_live_categories" => {
                    br#"[{"category_id":"1","category_name":"Vsetko"},{"category_id":"2","category_name":"Sport"}]"#
                        .to_vec()
                }
                "get_live_streams" => {
                    std::thread::sleep(self.zive);
                    let v: Vec<String> = (0..self.n)
                        .map(|i| {
                            let logo = if i == 0 {
                                "http://tv.test/l0.png?username=m&password=tajne".to_string()
                            } else {
                                format!("http://tv.test/l{i}.png")
                            };
                            format!(
                                r#"{{"stream_id":{},"num":{},"name":"Stanica {i}","category_id":"{}","stream_icon":"{logo}"}}"#,
                                1000 + i,
                                i + 1,
                                1 + i % 2
                            )
                        })
                        .collect();
                    format!("[{}]", v.join(",")).into_bytes()
                }
                "get_short_epg" => {
                    let n = self.s.naraz.fetch_add(1, SeqCst) + 1;
                    self.s.najviac_naraz.fetch_max(n, SeqCst);
                    std::thread::sleep(self.epg);
                    self.s.naraz.fetch_sub(1, SeqCst);
                    br#"{"epg_listings":[{"title":"Spravy","start_timestamp":"1796470000","stop_timestamp":"1796473600"},{"title":"Film","start_timestamp":"1796473600","stop_timestamp":"1796480800"}]}"#.to_vec()
                }
                // H120: kategórie VOD
                "get_vod_categories" => {
                    br#"[{"category_id":"10","category_name":"Akcne"},{"category_id":"11","category_name":"Komedie"}]"#
                        .to_vec()
                }
                "get_series_categories" => br#"[{"category_id":"20","category_name":"Krimi"},{"category_id":"21","category_name":"Drama"},{"category_id":"22","category_name":"Deti"}]"#.to_vec(),
                _ => b"[]".to_vec(),
            };
            Ok(lyra_iptv::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav: 200,
                    dovod: String::new(),
                    polia: Vec::new(),
                },
                telo: Box::new(io::Cursor::new(telo)),
            })
        }
    }

    /// H82: vlákno IPTV s pamäťou staníc v priečinku `p` nad serverom [`PrenosH82`].
    fn vlakno_h82(
        p: &crate::s3::Priecinok,
        n: usize,
        zive: Duration,
        epg: Duration,
        s: &ServerH82,
    ) -> (Sender<PrikazIptv>, Receiver<SpravaIptv>) {
        let s = s.clone();
        let vytvor: VytvorKlientaIptv =
            Box::new(move || lyra_iptv::Klient::novy(Box::new(PrenosH82 { n, zive, epg, s: s.clone() })));
        let (stx, srx) = std::sync::mpsc::channel();
        let tx = spusti_vlakno_so_sluzbou(
            Box::new(UlozenieIptv(p.clone())),
            Some(Box::new(PamatNaKarte(p.clone()))),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
            None,
        )
        .unwrap();
        (tx, srx)
    }

    /// Ďalšia správa okrem riadkov denníka (tie sa overia – bez hesla a adries) do `zaznam`.
    fn bez_zaznamu(
        srx: &Receiver<SpravaIptv>,
        zaznam: &mut Vec<String>,
        cakaj: Duration,
    ) -> Option<SpravaIptv> {
        let koniec = std::time::Instant::now() + cakaj;
        loop {
            match srx.recv_timeout(koniec.saturating_duration_since(std::time::Instant::now())) {
                Ok(SpravaIptv::Zaznam(t)) => {
                    assert!(!t.contains("tajne") && !t.contains("tv.test"), "{t}");
                    zaznam.push(t);
                }
                Ok(s) => return Some(s),
                Err(_) => return None,
            }
        }
    }

    /// H120 (bod 20): kategórie VOD – prvé zo siete (na kartu, bez hesla), ďalšie z pamäte RAM bez siete; po
    /// „reštarte“ vopred len z karty (sieť nie); vopred bez pamäte nič.
    #[test]
    fn h120_vod_kategorie_z_pamate_ram_a_karty() {
        let p = priecinok("h120-vod");
        let server = ServerH82::default();
        let (tx, srx) = vlakno_h82(&p, 4, Duration::ZERO, Duration::ZERO, &server);
        let mut z = Vec::new();
        tx.send(PrikazIptv::Pridaj(ZadanyZdroj::Xtream {
            server: "http://tv.test".into(),
            meno: "m".into(),
            heslo: "tajne".into(),
            nazov: "Doma".into(),
        }))
        .unwrap();
        let Some(SpravaIptv::Stanice(_)) = bez_zaznamu(&srx, &mut z, Duration::from_secs(20)) else {
            panic!()
        };
        let pocet = || {
            server.poziadavky.lock().unwrap().iter().filter(|a| a.starts_with("get_vod_categories")).count()
        };
        // vopred bez pamäte: nič, sieť nie
        tx.send(PrikazIptv::VodPredcitaj).unwrap();
        tx.send(PrikazIptv::VodOtvor).unwrap();
        let Some(SpravaIptv::Vod(u)) = bez_zaznamu(&srx, &mut z, Duration::from_secs(10)) else { panic!() };
        assert_eq!((u.kategorie_filmov.len(), u.kategorie_serialov.len(), u.zdroj.as_str()), (2, 3, "Doma"));
        assert_eq!(pocet(), 1);
        // druhé otvorenie: z pamäte RAM bez siete
        tx.send(PrikazIptv::VodOtvor).unwrap();
        let Some(SpravaIptv::Vod(u2)) = bez_zaznamu(&srx, &mut z, Duration::from_secs(10)) else { panic!() };
        assert_eq!(*u2, *u);
        assert_eq!(pocet(), 1, "z pamäte RAM");
        assert!(z.iter().any(|t| t.starts_with("IPTV: VOD kategórie z pamäte – 2 filmov")), "{z:?}");
        let subor = std::fs::read_to_string(p.0.join("stanice-vod-z1")).expect("pamäť kategórií VOD");
        assert!(subor.starts_with(ZNACKA_PAMATE_VOD) && subor.contains("F\t10\tAkcne"), "{subor}");
        assert!(!subor.contains("tajne") && !subor.contains("tv.test"), "{subor}");
        drop(tx);
        // „reštart“: vopred len z karty, hneď a bez siete
        let (tx, srx) = vlakno_h82(&p, 4, Duration::ZERO, Duration::ZERO, &server);
        tx.send(PrikazIptv::Otvor).unwrap();
        let Some(SpravaIptv::Stanice(_)) = bez_zaznamu(&srx, &mut z, Duration::from_secs(10)) else {
            panic!()
        };
        tx.send(PrikazIptv::VodPredcitaj).unwrap();
        let t0 = std::time::Instant::now();
        let x = loop {
            match bez_zaznamu(&srx, &mut z, Duration::from_secs(10)) {
                Some(SpravaIptv::Vod(u)) => break u,
                Some(_) => continue,
                None => panic!("kategórie VOD z karty neprišli"),
            }
        };
        assert!(t0.elapsed() < Duration::from_secs(2));
        assert_eq!(x.kategorie_serialov, u.kategorie_serialov);
        assert_eq!(pocet(), 1, "vopred len z karty");
        drop(tx);
    }

    #[test]
    fn h82_pamat_stanic_bez_hesla_otvorenie_hned_a_vstup_pocas_nacitania() {
        let p = priecinok("h82-pamat");
        let server = ServerH82::default();
        let tri_s = Duration::from_secs(3);
        let (tx, srx) = vlakno_h82(&p, 30, tri_s, Duration::ZERO, &server);
        let mut z = Vec::new();
        tx.send(PrikazIptv::Pridaj(ZadanyZdroj::Xtream {
            server: "http://tv.test".into(),
            meno: "m".into(),
            heslo: "tajne".into(),
            nazov: "Doma".into(),
        }))
        .unwrap();
        let Some(SpravaIptv::Stanice(u)) = bez_zaznamu(&srx, &mut z, Duration::from_secs(20)) else {
            panic!()
        };
        assert_eq!(u.stanice.len(), 30);
        // pamäť sa zapíše po správe so stanicami (obraz nečaká na kartu)
        assert!(bez_zaznamu(&srx, &mut z, Duration::from_millis(1500)).is_none());
        assert!(z.iter().any(|t| t.starts_with("IPTV: pamäť staníc uložená")), "{z:?}");
        // pamäť na karte: mená, kategórie a logá na kreslenie – bez hesla, mena a adries prúdov
        let subor = std::fs::read_to_string(p.0.join("stanice-z1")).expect("pamäť staníc");
        assert!(subor.starts_with(ZNACKA_PAMATE), "{subor}");
        for tajne in ["tajne", "username", "password", "/live/", "/m/"] {
            assert!(!subor.contains(tajne), "{tajne} v pamäti:\n{subor}");
        }
        assert!(
            subor.contains("http://tv.test/l1.png")
                && subor.contains("Stanica 29")
                && subor.contains("Sport")
        );
        assert!(subor.contains("\ns\tx1000\t1\t*\t"), "logo s prihlasovacími údajmi len ako „*“:\n{subor}");
        drop(tx);

        // „reštart“: nové vlákno – stanice hneď z pamäte karty, hoci server odpovedá na zoznam až po 3 s
        let (tx, srx) = vlakno_h82(&p, 30, tri_s, Duration::ZERO, &server);
        let t0 = std::time::Instant::now();
        tx.send(PrikazIptv::Otvor).unwrap();
        let Some(SpravaIptv::Stanice(u)) = bez_zaznamu(&srx, &mut z, Duration::from_secs(10)) else {
            panic!()
        };
        let z_pamate = t0.elapsed();
        assert!(z_pamate < Duration::from_millis(1500), "z pamäte za {z_pamate:?}");
        assert_eq!(u.stanice.len(), 30);
        assert!(u.stanice[0].logo && u.stanice[1].logo && u.skupiny.len() == 2);
        // obrazovka odpovedá hneď (kláves → obraz), vlákno tiež: prehratie stanice zo zoznamu z pamäte (Xtream
        // – adresa z prihlásenia a prípony prúdu, ktorú si pamäť pamätá) skôr, ako príde zoznam zo siete
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        let v = r.sprava(SpravaIptv::Stanice(u));
        assert!(matches!(v.krok, KrokIptv::Kresli));
        assert!(r.kresli(&vzhlad()).is_some());
        let t = std::time::Instant::now();
        let v = r.kluc(orchidea_tv::Kluc::Vpravo);
        assert!(!matches!(v.krok, KrokIptv::Nic));
        assert!(t.elapsed() < Duration::from_millis(500));
        tx.send(PrikazIptv::Prehraj(1)).unwrap();
        match bez_zaznamu(&srx, &mut z, Duration::from_secs(10)) {
            Some(SpravaIptv::Uloha(u)) => {
                assert_eq!(u.adresa, "http://tv.test/live/m/tajne/1001.m3u8");
                assert!(u.hls);
            }
            x => panic!("{x:?}"),
        }
        assert!(t0.elapsed() < tri_s, "prehratie nečakalo na sieť: {:?}", t0.elapsed());
        // obnova zo siete na pozadí: rovnaký zoznam → žiadne nové kreslenie
        let x = bez_zaznamu(&srx, &mut z, Duration::from_secs(6));
        assert!(x.is_none(), "{x:?}");
        assert!(
            z.iter().any(|t| t.starts_with("IPTV: obnova zo siete – kategórie") && t.ends_with("zmena nie")),
            "{z:?}"
        );
        drop(tx);

        // bez pamäte: kategórie najprv (hneď po ich požiadavke), stanice po 3 s
        std::fs::remove_file(p.0.join("stanice-z1")).unwrap();
        let (tx, srx) = vlakno_h82(&p, 30, tri_s, Duration::ZERO, &server);
        let t0 = std::time::Instant::now();
        tx.send(PrikazIptv::Otvor).unwrap();
        let Some(SpravaIptv::Stanice(u)) = bez_zaznamu(&srx, &mut z, Duration::from_secs(10)) else {
            panic!()
        };
        assert!(t0.elapsed() < Duration::from_millis(1500), "kategórie za {:?}", t0.elapsed());
        assert!(u.stanice.is_empty() && u.skupiny.len() == 2, "{u:?}");
        let Some(SpravaIptv::Stanice(u)) = bez_zaznamu(&srx, &mut z, Duration::from_secs(10)) else {
            panic!()
        };
        assert!(t0.elapsed() >= tri_s);
        assert_eq!(u.stanice.len(), 30);
        // zápis pamäte ide po správe so stanicami
        assert!(bez_zaznamu(&srx, &mut z, Duration::from_millis(1500)).is_none());
        // relácia: najprv kategórie (zoznam prázdny), potom stanice – oboje „načítanie“ pre riadok hostiteľa
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        drop(tx);
        r.sprava(SpravaIptv::Stanice(Box::new(UdajeStanic { stanice: Vec::new(), ..(*u).clone() })));
        assert_eq!(r.vezmi_nacitanie(), Some((true, 0)));
        r.sprava(SpravaIptv::Stanice(u));
        assert_eq!(r.vezmi_nacitanie(), Some((false, 30)));
        assert!(std::fs::read_to_string(p.0.join("stanice-z1")).is_ok(), "pamäť znova uložená");
        let _ = std::fs::remove_dir_all(&p.0);
    }

    /// H105: skúšobný zoznam M3U (2 stanice), odpoveď po `cakaj` ms (obnova zo siete na pozadí).
    struct PrenosM3uPomaly(Arc<std::sync::atomic::AtomicU64>);

    impl lyra_iptv::Prenos for PrenosM3uPomaly {
        fn posli(
            &mut self,
            url: &orchidea_siet::http::Url,
            _polia: &[(&str, &str)],
        ) -> Result<lyra_iptv::Odpoved, Chyba> {
            let (stav, telo): (u16, &[u8]) = match url.cesta.as_str() {
                "/zoznam.m3u" => {
                    let ms = self.0.load(std::sync::atomic::Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(ms));
                    (200, b"#EXTM3U\n#EXTINF:-1,Jednotka\nhttp://iptv.test/p/1.ts\n#EXTINF:-1,Dvojka\nhttp://iptv.test/p/2.ts\n")
                }
                _ => (404, b""),
            };
            Ok(lyra_iptv::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka { stav, dovod: String::new(), polia: Vec::new() },
                telo: Box::new(io::Cursor::new(telo.to_vec())),
            })
        }
    }

    /// H105 (nález 7 H103): stanica zo zoznamu M3U z pamäte karty čaká na adresu zo siete – odchod z IPTV ju zruší
    /// (predtým sa po obnove spustila sama), iná stanica ju nahradí; bez odchodu sa po obnove prehrá.
    #[test]
    fn h105_cakajuca_stanica_m3u_zrusena_odchodom() {
        use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
        let p = priecinok("h105-cakajuca");
        let oneskorenie = Arc::new(AtomicU64::new(0));
        let vlakno = || {
            let o = oneskorenie.clone();
            let vytvor: VytvorKlientaIptv =
                Box::new(move || lyra_iptv::Klient::novy(Box::new(PrenosM3uPomaly(o.clone()))));
            let (stx, srx) = std::sync::mpsc::channel();
            let tx = spusti_vlakno_so_sluzbou(
                Box::new(UlozenieIptv(p.clone())),
                Some(Box::new(PamatNaKarte(p.clone()))),
                vytvor,
                Box::new(move |s| {
                    let _ = stx.send(s);
                }),
                None,
            )
            .unwrap();
            (tx, srx)
        };
        let mut z = Vec::new();
        // zdroj M3U a pamäť staníc na karte
        let (tx, srx) = vlakno();
        tx.send(PrikazIptv::Pridaj(ZadanyZdroj::M3u {
            adresa: "http://iptv.test/zoznam.m3u".into(),
            nazov: "Doma".into(),
        }))
        .unwrap();
        let Some(SpravaIptv::Stanice(u)) = bez_zaznamu(&srx, &mut z, Duration::from_secs(10)) else {
            panic!()
        };
        assert_eq!(u.stanice.len(), 2);
        assert!(bez_zaznamu(&srx, &mut z, Duration::from_millis(1500)).is_none());
        assert!(z.iter().any(|t| t.starts_with("IPTV: pamäť staníc uložená")), "{z:?}");
        drop(tx);
        // ďalšie otvorenia: stanice z pamäte hneď, zoznam zo siete až po 1,5 s
        oneskorenie.store(1500, SeqCst);
        let otvor = |tx: &Sender<PrikazIptv>, srx: &Receiver<SpravaIptv>, z: &mut Vec<String>| {
            tx.send(PrikazIptv::Otvor).unwrap();
            let Some(SpravaIptv::Stanice(u)) = bez_zaznamu(srx, z, Duration::from_secs(10)) else { panic!() };
            assert_eq!(u.stanice.len(), 2);
        };
        // 1. výber stanice, potom odchod pred obnovou → po obnove sa nič nespustí
        let (tx, srx) = vlakno();
        otvor(&tx, &srx, &mut z);
        z.clear();
        tx.send(PrikazIptv::Prehraj(1)).unwrap();
        tx.send(PrikazIptv::Odchod).unwrap();
        let x = bez_zaznamu(&srx, &mut z, Duration::from_secs(4));
        assert!(x.is_none(), "po odchode sa stanica nespustí: {x:?}");
        assert!(z.iter().any(|t| t.ends_with("čaká na zoznam zo siete")), "{z:?}");
        assert!(z.iter().any(|t| t == "IPTV: čakajúca stanica zrušená – odchod z IPTV"), "{z:?}");
        assert!(z.iter().any(|t| t.starts_with("IPTV: obnova zo siete – ")), "obnova prebehla: {z:?}");
        drop(tx);
        // 2. bez odchodu: iná stanica nahradí čakajúcu, po obnove sa prehrá len tá
        let (tx, srx) = vlakno();
        otvor(&tx, &srx, &mut z);
        z.clear();
        tx.send(PrikazIptv::Prehraj(0)).unwrap();
        tx.send(PrikazIptv::Prehraj(1)).unwrap();
        match bez_zaznamu(&srx, &mut z, Duration::from_secs(10)) {
            Some(SpravaIptv::Uloha(u)) => assert_eq!(u.adresa, "http://iptv.test/p/2.ts"),
            x => panic!("{x:?} {z:?}"),
        }
        assert!(z.iter().any(|t| t == "IPTV: čakajúca stanica zrušená – iná stanica"), "{z:?}");
        let x = bez_zaznamu(&srx, &mut z, Duration::from_secs(2));
        assert!(x.is_none(), "len jedna úloha: {x:?}");
        drop(tx);
        let _ = std::fs::remove_dir_all(&p.0);
    }

    #[test]
    fn h82_program_len_viditelne_najviac_2_naraz_raz_za_5_min_a_neblokuje() {
        let p = priecinok("h82-epg");
        let server = ServerH82::default();
        let (tx, srx) = vlakno_h82(&p, 300, Duration::ZERO, Duration::from_millis(150), &server);
        let mut z = Vec::new();
        tx.send(PrikazIptv::Pridaj(ZadanyZdroj::Xtream {
            server: "http://tv.test".into(),
            meno: "m".into(),
            heslo: "tajne".into(),
            nazov: String::new(),
        }))
        .unwrap();
        let Some(SpravaIptv::Stanice(u)) = bez_zaznamu(&srx, &mut z, Duration::from_secs(20)) else {
            panic!()
        };
        let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
        // čas relácie v okne skúšobného programu (5. 12. 2026 11:35 UTC)
        r.minuta(1_796_470_500, 3600);
        let v = r.sprava(SpravaIptv::Stanice(u));
        let ObrazovkaIptv::Stanice(zt) = &r.obrazovka else { panic!() };
        let viditelne = zt.viditelne();
        assert!(viditelne.len() >= 8 && viditelne.len() < 300);
        let prikaz =
            v.prikazy.iter().find(|p| matches!(p, PrikazIptv::Program { .. })).cloned().expect("program");
        let PrikazIptv::Program { stanice, viditelne: vid, .. } = &prikaz else { panic!() };
        assert_eq!((stanice, vid), (&viditelne, &viditelne));
        let t0 = std::time::Instant::now();
        tx.send(prikaz.clone()).unwrap();
        // vlákno IPTV na program nečaká – prehratie hneď (program viditeľných trvá ~150 ms × n / 2)
        tx.send(PrikazIptv::Prehraj(5)).unwrap();
        let mut program = std::collections::BTreeSet::new();
        let mut uloha = None;
        while program.len() < viditelne.len() {
            match bez_zaznamu(&srx, &mut z, Duration::from_secs(30)).expect("program") {
                SpravaIptv::Program { stanica, teraz, .. } => {
                    assert!(teraz.is_some());
                    assert!(program.insert(stanica), "dvakrát {stanica}");
                    let rv = r.sprava(SpravaIptv::Program { stanica, teraz, dalej: None });
                    assert!(!matches!(rv.krok, KrokIptv::Nic));
                }
                SpravaIptv::Uloha(_) => uloha = Some(t0.elapsed()),
                x => panic!("{x:?}"),
            }
        }
        let uloha = uloha.expect("úloha");
        let vsetko = t0.elapsed();
        assert!(uloha < vsetko / 2, "prehratie {uloha:?}, program {vsetko:?}");
        use std::sync::atomic::Ordering::SeqCst;
        assert_eq!(server.najviac_naraz.load(SeqCst), EPG_SUBEZNE, "súbežne najviac 2");
        let epg = |s: &ServerH82| -> Vec<usize> {
            s.poziadavky
                .lock()
                .unwrap()
                .iter()
                .filter_map(|x| x.strip_prefix("get_short_epg")?.parse::<usize>().ok())
                .map(|id| id - 1000)
                .collect()
        };
        let mut e = epg(&server);
        e.sort_unstable();
        assert_eq!(e, viditelne, "program len pre viditeľné, každá raz");
        // tie isté stanice znova (do 5 min) – z pamäte, bez siete
        tx.send(PrikazIptv::Program {
            stanice: viditelne.clone(),
            teraz: 1_796_470_500,
            viditelne: viditelne.clone(),
        })
        .unwrap();
        for _ in 0..viditelne.len() {
            assert!(matches!(
                bez_zaznamu(&srx, &mut z, Duration::from_secs(5)),
                Some(SpravaIptv::Program { .. })
            ));
        }
        assert_eq!(epg(&server).len(), viditelne.len(), "do 5 min bez novej požiadavky");
        // vypýtané, ale už nie viditeľné: čakajú; po návrate na obrazovku sa stiahnu
        let mimo: Vec<usize> = (250..254).collect();
        tx.send(PrikazIptv::Program { stanice: mimo.clone(), teraz: 1_796_470_500, viditelne: vec![0, 1] })
            .unwrap();
        let x = bez_zaznamu(&srx, &mut z, Duration::from_millis(800));
        assert!(x.is_none(), "{x:?}");
        assert_eq!(epg(&server).len(), viditelne.len(), "neviditeľné sa nesťahujú");
        tx.send(PrikazIptv::Program { stanice: Vec::new(), teraz: 1_796_470_500, viditelne: mimo.clone() })
            .unwrap();
        let mut prisli = std::collections::BTreeSet::new();
        while prisli.len() < mimo.len() {
            match bez_zaznamu(&srx, &mut z, Duration::from_secs(10)).expect("program po návrate") {
                SpravaIptv::Program { stanica, .. } => {
                    prisli.insert(stanica);
                }
                x => panic!("{x:?}"),
            }
        }
        assert_eq!(prisli.into_iter().collect::<Vec<_>>(), mimo);
        // relácia: pohyb, ktorý zmení viditeľné, pošle službe nové viditeľné (aj bez nových žiadostí)
        let mut posun = None;
        for _ in 0..20 {
            let v = r.kluc(orchidea_tv::Kluc::Dole);
            if let Some(p) = v.prikazy.into_iter().find(|p| matches!(p, PrikazIptv::Program { .. })) {
                posun = Some(p);
                break;
            }
        }
        let Some(PrikazIptv::Program { viditelne: nove, .. }) = posun else { panic!("posun bez programu") };
        assert_ne!(nove, viditelne);
        drop(tx);
        let _ = std::fs::remove_dir_all(&p.0);
    }

    /// H45 meranie (ručne, x86): `cargo test --release -p sklenik-klic meranie_log_iptv -- --ignored --nocapture`.
    /// 356 staníc Xtream, server s oneskorením (`IPTV_ONESKORENIE_MS`, predvolene 50 ms) na každú požiadavku: čas,
    /// kým sú logá a program viditeľnej strany hotové – po otvorení a po rýchlom pohybe (držaný ▼, 40 × po 60 ms);
    /// práca slučky obrazovky na kláves (relácia + kreslenie). Po starom (vlákno IPTV po jednom) a so službou.
    #[test]
    #[ignore]
    fn meranie_log_iptv() {
        let ms: u64 = std::env::var("IPTV_ONESKORENIE_MS").ok().and_then(|x| x.parse().ok()).unwrap_or(50);
        let oneskorenie = Duration::from_millis(ms);
        for sluzbou in [false, true] {
            let logo = Arc::new(logo_s_alfou(160, 90));
            let pocet = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let sl = sluzbou.then(|| sluzba_stanic(&logo, oneskorenie, &pocet));
            let meno = if sluzbou { "meranie-nove" } else { "meranie-stare" };
            let (tx, srx, u, p) = vlakno_stanic(meno, 356, oneskorenie, sl, &pocet);
            let (mut r, _) = RelaciaIptv::nova(stupnica(), 1.0);
            r.loga_sluzbou = sluzbou;
            let vz = vzhlad();
            let mut loga = std::collections::BTreeSet::new();
            let mut program = std::collections::BTreeSet::new();
            let mut klavesy: Vec<Duration> = Vec::new();
            let mut sprav = 0usize;
            let mut praca_sprav = Duration::ZERO;
            let od = std::time::Instant::now();
            let v = r.sprava(SpravaIptv::Stanice(u));
            r.kresli(&vz);
            for p in v.prikazy {
                tx.send(p).unwrap();
            }
            let viditelne = |r: &RelaciaIptv| match &r.obrazovka {
                ObrazovkaIptv::Stanice(z) => z.viditelne(),
                _ => Vec::new(),
            };
            // fáza 0: otvorenie; fáza 1: rýchly pohyb (40 × ▼ po 60 ms); fáza 2: po poslednom klávese
            let mut faza = 0;
            let mut stlacenych = 0;
            let mut dalsi_klaves = od;
            let mut hotove_loga: [Option<Duration>; 2] = [None; 2];
            let mut hotovy_program: [Option<Duration>; 2] = [None; 2];
            let mut od_fazy = od;
            loop {
                let teraz = std::time::Instant::now();
                if faza == 1 && teraz >= dalsi_klaves {
                    let t = std::time::Instant::now();
                    let v = r.kluc(orchidea_tv::Kluc::Dole);
                    if matches!(v.krok, KrokIptv::Kresli) {
                        r.kresli(&vz);
                    }
                    for p in v.prikazy {
                        tx.send(p).unwrap();
                    }
                    klavesy.push(t.elapsed());
                    stlacenych += 1;
                    dalsi_klaves += Duration::from_millis(60);
                    if stlacenych == 40 {
                        faza = 2;
                        od_fazy = std::time::Instant::now();
                    }
                    continue;
                }
                let cakaj = if faza == 1 {
                    dalsi_klaves.saturating_duration_since(teraz)
                } else {
                    Duration::from_millis(5)
                };
                match srx.recv_timeout(cakaj) {
                    Ok(s) => {
                        match &s {
                            SpravaIptv::Logo(i, _) => {
                                loga.insert(*i);
                            }
                            SpravaIptv::Program { stanica, .. } => {
                                program.insert(*stanica);
                            }
                            _ => {}
                        }
                        let t = std::time::Instant::now();
                        let v = r.sprava(s);
                        if matches!(v.krok, KrokIptv::Kresli) {
                            r.kresli(&vz);
                        }
                        for p in v.prikazy {
                            tx.send(p).unwrap();
                        }
                        praca_sprav += t.elapsed();
                        sprav += 1;
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(e) => panic!("{e:?}"),
                }
                let vid = viditelne(&r);
                let f = if faza == 0 { 0 } else { 1 };
                if faza != 1 {
                    if hotove_loga[f].is_none() && vid.iter().all(|i| loga.contains(i)) {
                        hotove_loga[f] = Some(od_fazy.elapsed());
                    }
                    if hotovy_program[f].is_none() && vid.iter().all(|i| program.contains(i)) {
                        hotovy_program[f] = Some(od_fazy.elapsed());
                    }
                    if hotove_loga[f].is_some() && hotovy_program[f].is_some() {
                        if faza == 2 {
                            break;
                        }
                        faza = 1;
                        dalsi_klaves = std::time::Instant::now();
                    }
                }
                assert!(od.elapsed() < Duration::from_secs(120), "meranie trvá priveľa");
            }
            let mut k = klavesy.clone();
            k.sort();
            // kreslenie zoznamu s logami (všetky viditeľné už sú) a zloženie jedného loga na podklad
            let t = std::time::Instant::now();
            for _ in 0..50 {
                std::hint::black_box(r.kresli(&vz));
            }
            let kreslenie = t.elapsed().as_secs_f64() * 1000.0 / 50.0;
            println!("  kreslenie zoznamu s logami {kreslenie:.2} ms");
            let ms = |d: Option<Duration>| d.map_or(-1.0, |d| d.as_secs_f64() * 1000.0);
            println!(
                "{}: viditeľných {}, otvorenie – logá {:.0} ms, program {:.0} ms; po rýchlom pohybe (40 × ▼) – logá \
                 {:.0} ms, program {:.0} ms; kláves (relácia + kreslenie) medián {:.1} ms, najviac {:.1} ms; správ {sprav} \
                 (priemer {:.2} ms); stiahnutých log {}",
                if sluzbou { "služba plagátov" } else { "po starom" },
                viditelne(&r).len(),
                ms(hotove_loga[0]),
                ms(hotovy_program[0]),
                ms(hotove_loga[1]),
                ms(hotovy_program[1]),
                k[k.len() / 2].as_secs_f64() * 1000.0,
                k[k.len() - 1].as_secs_f64() * 1000.0,
                praca_sprav.as_secs_f64() * 1000.0 / sprav.max(1) as f64,
                pocet.load(std::sync::atomic::Ordering::SeqCst),
            );
            drop(tx);
            let _ = std::fs::remove_dir_all(&p.0);
        }
    }

    /// H83: skryté skupiny zmiznú zo zoznamu kategórií; stanice a indexy ostanú. Slot je ten istý ako pri zadaní
    /// z telefónu alebo PC (H79, `nastavenia_krabicky::skryte_skupiny`).
    #[test]
    fn h83_skryte_skupiny_len_z_kategorii() {
        let mut u = udaje(3);
        u.skupiny.push(SkupinaZoznamu { meno: "Šport".into(), pocet: 1 });
        u.skupiny.push(SkupinaZoznamu { meno: "Deti".into(), pocet: 1 });
        u.stanice[2].skupina = Some("Šport".into());
        u.oblubene = vec![2];
        let pred = u.clone();
        skry_skupiny(&mut u, &[]);
        assert_eq!(u, pred, "bez skrytých nič");
        skry_skupiny(&mut u, &[" šPORT ".into(), "Neznáma".into()]);
        let mena: Vec<&str> = u.skupiny.iter().map(|g| g.meno.as_str()).collect();
        assert_eq!(mena, ["Spravy", "Deti"]);
        assert_eq!((u.stanice, u.oblubene), (pred.stanice, pred.oblubene), "stanice a indexy ostávajú");
        // slot karty: zapísaný ako pri H79 → vlákno IPTV ho prečíta rovnako
        let p = priecinok("h83-skryte");
        let mut ul = UlozenieIptv(p.clone());
        ul.zapis(Zaznam::SkryteSkupiny, "Šport\n\nDeti\n".as_bytes()).unwrap();
        let b = ul.citaj(Zaznam::SkryteSkupiny).unwrap().unwrap();
        assert_eq!(skupiny_z_textu(&b), ["Šport", "Deti"]);
        assert_eq!(crate::nastavenia_krabicky::skryte_skupiny(&p), ["Šport", "Deti"]);
        let _ = std::fs::remove_dir_all(&p.0);
    }
}
