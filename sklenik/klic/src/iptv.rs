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

use crate::s3::{MiestoS3, OddielKarty, Otvorene, citaj_slot, zapis_slot, zmaz_slot};

/// Priečinok IPTV na oddiele karty (vedľa `S3/` a `DOMOV/`).
pub const PRIECINOK_IPTV: &str = "IPTV";
/// Najdlhšia menovka zdroja odvodená z adresy (keď ju vlastník nezadal).
const NAJDLHSIA_MENOVKA: usize = 40;
/// Najväčšie logo stanice (bajty).
const NAJVIAC_BAJTOV_LOGA: usize = 1 << 20;
/// Stanice zdroja v pamäti vlákna platia pri opätovnom otvorení Živej TV (chladne – zoznam M3U môže mať MB).
const PLATNOST_STANIC: std::time::Duration = std::time::Duration::from_secs(30 * 60);
/// Číslo stanice z ovládača: po tejto pauze bez ďalšej číslice sa stanica vyberie.
const PAUZA_CISLA: std::time::Duration = std::time::Duration::from_millis(1500);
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
fn menovka_z_adresy(z: &Zdroj) -> String {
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
    /// H80: vlastník prepol jazyk zvuku stanice (index) – zapamätať (zapíše sa s ostatným stavom pri odchode)
    JazykZvuku(usize, String),
    /// odchod z IPTV – zapísať stav, ak sa zmenil
    Odchod,
    /// teraz a ďalej pre stanice (indexy) v čase `teraz` (s od 1970, UTC)
    Program { stanice: Vec<usize>, teraz: i64 },
    /// správa zdrojov: zoznam zdrojov z karty → `SpravaIptv::Zdroje` (obrazovka C b804e59)
    Zdroje,
    /// otvoriť stanice zvoleného zdroja (id)
    OtvorZdroj(String),
    /// odobrať zdroj (id) – z karty aj zo stavu
    OdoberZdroj(String),
    /// logá staníc (indexy, v poradí priority), obdĺžnik loga v pixeloch (H45: služba plagátov ho dodrží, starý
    /// spôsob zmenšuje na šírku)
    Loga { stanice: Vec<usize>, sirka: usize, vyska: usize },
    /// VOD: kategórie filmov a seriálov zdroja Xtream → `SpravaIptv::Vod`
    VodOtvor,
    /// VOD: položky kategórie (`None` = všetky)
    VodPolozky(orchidea_tv::iptv::ZiadostVod),
    /// VOD: hľadanie v menách celého druhu
    VodHladaj(orchidea_tv::iptv::DruhVod, String),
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
    /// VOD: úloha prehrávača S3 bez servera (adresa skrytá v `Debug`) a titul pre hlásenie pozretého
    UlohaVod(Box<lyra_prud::UlohaS3>, Option<crate::pozrete::Titul>),
    /// riadok do záznamu (bez adries a hesiel)
    Zaznam(String),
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
pub type VytvorKlientaIptv = Box<dyn Fn() -> lyra_iptv::Klient + Send>;

/// Klient cez sieť: `https://` len s časom zo siete a zoznamom autorít (R435), inak len `http://`.
pub fn klient_siete() -> lyra_iptv::Klient {
    let overenie = crate::s3::cakaj_na_cas().map(|t| {
        let (o, _) = orchidea_siet::x509::Overenie::mozilla(t);
        Box::new(o) as Box<dyn orchidea_siet::tls::Overovac + Send + Sync>
    });
    lyra_iptv::Klient::cez_siet(overenie)
}

/// Spustí vlákno IPTV; správy idú cez `posli` (hostiteľ ich vloží do svojho jediného kanála).
pub fn spusti_vlakno(
    u: Box<dyn UlozenieZdrojov + Send>,
    vytvor: VytvorKlientaIptv,
    posli: Box<dyn Fn(SpravaIptv) + Send>,
) -> io::Result<Sender<PrikazIptv>> {
    spusti_vlakno_so_sluzbou(u, vytvor, posli, crate::plagaty::sluzba().cloned())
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
    vytvor: VytvorKlientaIptv,
    posli: Box<dyn Fn(SpravaIptv) + Send>,
    plagaty: Option<crate::plagaty::Plagaty>,
) -> io::Result<Sender<PrikazIptv>> {
    let (tx, rx) = std::sync::mpsc::channel();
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
    let posli: Box<dyn Fn(SpravaIptv) + Send> =
        Box::new(move |s| (posli.lock().unwrap_or_else(|e| e.into_inner()))(s));
    let adresy_v = plagaty.is_some().then(|| std::sync::Arc::clone(&adresy));
    std::thread::Builder::new().name("iptv".into()).spawn(move || {
        let mut v = VlaknoIptv::nove(u, vytvor, posli);
        v.dorucenie = Some(dorucenie);
        v.adresy_log = adresy_v;
        v.slucka(&rx);
    })?;
    let Some(sl) = plagaty else { return Ok(tx) };
    let (tx_p, rx_p) = std::sync::mpsc::channel::<PrikazIptv>();
    std::thread::Builder::new().name("iptv-predsien".into()).spawn(move || {
        while let Ok(p) = rx_p.recv() {
            match p {
                PrikazIptv::Loga { stanice, sirka, vyska } => {
                    loga_sluzbou(&sl, &adresy, &dorucenie_log, &stanice, sirka, vyska)
                }
                p => {
                    // odchod z IPTV: čakajúce logá zrušiť
                    if matches!(p, PrikazIptv::Odchod) {
                        loga_sluzbou(&sl, &adresy, &dorucenie_log, &[], 1, 1);
                    }
                    if tx.send(p).is_err() {
                        break;
                    }
                }
            }
        }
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

struct VlaknoIptv {
    u: Box<dyn UlozenieZdrojov + Send>,
    vytvor: VytvorKlientaIptv,
    posli: Box<dyn Fn(SpravaIptv) + Send>,
    zdroje: ZoznamZdrojov,
    stav: StavIptv,
    /// stav zmenený od posledného zápisu
    zmeneny: bool,
    /// stanice otvoreného zdroja
    zoznam: Option<ZoznamIptv>,
    /// otvorený zdroj (prihlásenie Xtream pre krátky program)
    zdroj: Option<lyra_iptv::ZdrojIptv>,
    /// program XMLTV zdroja M3U a koniec jeho okna (s od 1970)
    program: Option<(lyra_iptv::Program, i64)>,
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
    /// H80: zapamätaný jazyk zvuku staníc (najnovší prvý, najviac [`NAJVIAC_JAZYKOV_ZVUKU`]) a či sa zmenil
    jazyky_zvuku: Vec<(KlucStanice, String)>,
    zmenene_jazyky: bool,
}

/// Najviac staníc v Histórii Živej TV.
const NAJVIAC_HISTORIE: usize = 50;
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

/// H80: jazyk stanice navrch zoznamu; `false` = už bol rovnaký.
fn zapamataj_jazyk(j: &mut Vec<(KlucStanice, String)>, k: &KlucStanice, jazyk: &str) -> bool {
    if j.first().is_some_and(|(x, l)| x == k && l == jazyk) {
        return false;
    }
    j.retain(|(x, _)| x != k);
    j.insert(0, (k.clone(), jazyk.to_string()));
    j.truncate(NAJVIAC_JAZYKOV_ZVUKU);
    true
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

/// VOD v pamäti vlákna – zoznamy podľa kategórie (`None` = všetky) a otvorený detail.
#[derive(Default)]
struct Vod {
    filmy: HashMap<Option<String>, Vec<lyra_iptv::FilmXtream>>,
    serialy: HashMap<Option<String>, Vec<lyra_iptv::SerialXtream>>,
    detail_filmu: Option<lyra_iptv::DetailFilmu>,
    detail_serialu: Option<lyra_iptv::DetailSerialu>,
}

impl VlaknoIptv {
    fn nove(
        u: Box<dyn UlozenieZdrojov + Send>,
        vytvor: VytvorKlientaIptv,
        posli: Box<dyn Fn(SpravaIptv) + Send>,
    ) -> VlaknoIptv {
        VlaknoIptv {
            u,
            vytvor,
            posli,
            zdroje: ZoznamZdrojov::default(),
            stav: StavIptv::default(),
            zmeneny: false,
            zoznam: None,
            zdroj: None,
            program: None,
            nacitane: None,
            vod: Vod::default(),
            dorucenie: None,
            adresy_log: None,
            historia: Vec::new(),
            zmenena_historia: false,
            jazyky_zvuku: Vec::new(),
            zmenene_jazyky: false,
        }
    }

    fn slucka(&mut self, rx: &Receiver<PrikazIptv>) {
        while let Ok(p) = rx.recv() {
            self.prikaz(p);
        }
        // hostiteľ skončil bez odchodu – stav aj tak zapísať
        self.uloz_stav();
    }

    fn zaznam(&self, t: String) {
        (self.posli)(SpravaIptv::Zaznam(t));
    }

    fn prikaz(&mut self, p: PrikazIptv) {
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
                        Ok(_) => self.zmeneny = true,
                        Err(e) => self.zaznam(format!("IPTV: obľúbené – chyba ({})", druh_chyby(&e))),
                    }
                }
            }
            PrikazIptv::Prehraj(i) => {
                let Some(s) = self.zoznam.as_ref().and_then(|z| z.stanice.get(i)) else { return };
                let mut u = lyra_prud::UlohaPrudu::nova(s.adresa.odkaz(), Vec::new());
                u.nazov = Some(s.meno.clone());
                let k = s.kluc.clone();
                // H80: zapamätaný jazyk zvuku stanice (inak prehrávač cs → sk → en)
                u.jazyk_zvuku = self.jazyky_zvuku.iter().find(|(x, _)| *x == k).map(|(_, j)| j.clone());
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
                self.zaznam(format!("IPTV: stanica {} ({})", s.cislo, if u.hls { "HLS" } else { "prúd" }));
                (self.posli)(SpravaIptv::Uloha(Box::new(u)));
            }
            PrikazIptv::JazykZvuku(i, j) => {
                let Some(s) = self.zoznam.as_ref().and_then(|z| z.stanice.get(i)) else { return };
                let (k, cislo) = (s.kluc.clone(), s.cislo);
                let j = lyra_prud::volba_zvuku::zakladny_jazyk(&j);
                if !j.is_empty() && zapamataj_jazyk(&mut self.jazyky_zvuku, &k, &j) {
                    self.zmenene_jazyky = true;
                    self.zaznam(format!("IPTV: jazyk zvuku stanice {cislo} zapamätaný – {j}"));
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
            PrikazIptv::Program { stanice, teraz } => self.program_stanic(&stanice, teraz),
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
            PrikazIptv::VodOtvor => self.vod_otvor(),
            PrikazIptv::VodPolozky(z) => {
                let p = self.vod_zoznam(z.druh, z.kategoria.clone());
                (self.posli)(SpravaIptv::VodPolozky(z, p));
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
            PrikazIptv::VodPrehraj(diel) => match self.uloha_vod(diel.as_deref()) {
                Some((u, titul)) => {
                    self.zaznam(format!("IPTV: VOD – {u:?}"));
                    (self.posli)(SpravaIptv::UlohaVod(Box::new(u), titul));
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

    /// VOD: kategórie filmov a seriálov.
    fn vod_otvor(&mut self) {
        use orchidea_tv::iptv::{DruhChybyIptv, KategoriaVod, UdajeVod};
        let Some(p) = self.prihlasenie() else {
            self.zaznam("IPTV: VOD – zdroj nie je Xtream".into());
            return (self.posli)(SpravaIptv::VodChyba(DruhChybyIptv::Zoznam));
        };
        let mut k = (self.vytvor)();
        let kat = |v: Vec<lyra_iptv::KategoriaXtream>| {
            v.into_iter().map(|c| KategoriaVod { id: c.id, meno: c.meno }).collect::<Vec<_>>()
        };
        let filmy = k.xtream_kategorie(&p, lyra_iptv::DruhObsahu::Filmy);
        let serialy = k.xtream_kategorie(&p, lyra_iptv::DruhObsahu::Serialy);
        match (filmy, serialy) {
            (Err(e), _) | (_, Err(e)) => {
                self.zaznam(format!("IPTV: VOD kategórie – chyba ({})", druh_chyby(&e)));
                (self.posli)(SpravaIptv::VodChyba(druh_chyby_iptv(&e)));
            }
            (Ok(f), Ok(s)) => {
                self.zaznam(format!(
                    "IPTV: VOD – {} kategórií filmov, {} seriálov{}",
                    f.len(),
                    s.len(),
                    crate::doplnky::text_spojeni(k.spojenia())
                ));
                let zdroj = self.zdroj.as_ref().map(|d| d.menovka.clone()).unwrap_or_default();
                let u = UdajeVod { zdroj, kategorie_filmov: kat(f), kategorie_serialov: kat(s) };
                (self.posli)(SpravaIptv::Vod(Box::new(u)));
            }
        }
    }

    /// VOD: zoznam druhu a kategórie (z pamäte, inak zo siete) ako položky mriežky; chyba → `None`.
    fn vod_zoznam(
        &mut self,
        druh: orchidea_tv::iptv::DruhVod,
        kategoria: Option<String>,
    ) -> Option<Vec<orchidea_tv::iptv::PolozkaVod>> {
        use orchidea_tv::iptv::{DruhVod, PolozkaVod};
        let p = self.prihlasenie()?;
        let mut chyba = None;
        match druh {
            DruhVod::Filmy if !self.vod.filmy.contains_key(&kategoria) => {
                match (self.vytvor)().xtream_filmy(&p, kategoria.as_deref()) {
                    Ok(v) => {
                        self.vod.filmy.insert(kategoria.clone(), v);
                    }
                    Err(e) => chyba = Some(e),
                }
            }
            DruhVod::Serialy if !self.vod.serialy.contains_key(&kategoria) => {
                match (self.vytvor)().xtream_serialy(&p, kategoria.as_deref()) {
                    Ok(v) => {
                        self.vod.serialy.insert(kategoria.clone(), v);
                    }
                    Err(e) => chyba = Some(e),
                }
            }
            _ => {}
        }
        if let Some(e) = chyba {
            self.zaznam(format!("IPTV: VOD položky – chyba ({})", druh_chyby(&e)));
            return None;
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
            hls: false,
            // bez dĺžky ju prehrávač vezme z kontajnera (D b978ca5)
            dlzka_ms: trvanie_s.map(|s| u64::from(s) * 1000),
            pokracovat_ms: None,
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: lyra_prud::PopisUlohy { nazov, podnazov, ..Default::default() },
            velkost_titulkov: 1,
        };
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
            DruhVod::Filmy => k.xtream_film(&p, id).map(|d| {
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

    /// Teraz a ďalej: Xtream krátky program po staniciach, M3U program XMLTV raz na okno (v pamäti).
    fn program_stanic(&mut self, stanice: &[usize], teraz: i64) {
        let Some(z) = self.zoznam.as_ref() else { return };
        let prihlasenie = self.zdroj.as_ref().and_then(|d| d.zdroj.prihlasenie());
        let mut vysledky = Vec::new();
        let mut chyb = 0usize;
        if let Some(p) = prihlasenie {
            let mut k = (self.vytvor)();
            for &i in stanice {
                let Some(s) = z.stanice.get(i) else { continue };
                let relacie = match s.kluc.stanica.strip_prefix('x').and_then(|x| x.parse::<u64>().ok()) {
                    Some(id) => k.xtream_kratke_epg(&p, id, Some(4)).unwrap_or_else(|_| {
                        chyb += 1;
                        Vec::new()
                    }),
                    None => Vec::new(),
                };
                vysledky.push((i, teraz_a_dalej(&relacie, teraz)));
            }
        } else {
            if !z.program.is_empty() && self.program.as_ref().is_none_or(|(_, po)| teraz + 3600 > *po) {
                let f = lyra_iptv::FiltrProgramu::okolo(teraz);
                let po = f.po;
                let mut k = (self.vytvor)();
                match k.program_zdroja(z, &f) {
                    Ok(p) => {
                        self.zaznam(format!(
                            "IPTV: program – {} relácií{}",
                            p.pocet_relacii(),
                            crate::doplnky::text_spojeni(k.spojenia())
                        ));
                        self.program = Some((p, po));
                    }
                    Err(e) => {
                        self.zaznam(format!("IPTV: program – chyba ({})", druh_chyby(&e)));
                        // znova najskôr o pol hodiny (chladne – nie pri každom posune zoznamu)
                        self.program = Some((lyra_iptv::Program::z_relacii(Vec::new()), teraz + 5400));
                    }
                }
            }
            for &i in stanice {
                let Some(s) = z.stanice.get(i) else { continue };
                let par = match (self.program.as_ref(), s.epg_id.as_deref()) {
                    (Some((p, _)), Some(id)) => {
                        let (t, d) = p.teraz_a_dalej(id, teraz);
                        (t.map(relacia_zoznamu), d.map(relacia_zoznamu))
                    }
                    _ => (None, None),
                };
                vysledky.push((i, par));
            }
        }
        if chyb > 0 {
            self.zaznam(format!("IPTV: krátky program – {chyb} chýb"));
        }
        for (stanica, (teraz, dalej)) in vysledky {
            (self.posli)(SpravaIptv::Program { stanica, teraz, dalej });
        }
    }

    /// Logá staníc – stiahnuť a zmenšiť; chyby len spočítať do jedného riadka.
    fn loga(&mut self, stanice: &[usize], sirka: usize) {
        let Some(z) = self.zoznam.as_ref() else { return };
        let mut k = (self.vytvor)();
        let mut hotove = Vec::new();
        let mut chyb = 0usize;
        for &i in stanice {
            let Some(adresa) = z.stanice.get(i).and_then(|s| s.logo.clone()) else { continue };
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
        match self.u.citaj(Zaznam::JazykyZvuku) {
            Ok(b) => {
                self.jazyky_zvuku =
                    b.map(|b| jazyky_z_textu(&String::from_utf8_lossy(&b))).unwrap_or_default()
            }
            Err(_) => self.zaznam("IPTV: jazyky zvuku z karty – chyba (karta)".into()),
        }
        self.zmeneny = false;
        self.zmenena_historia = false;
        self.zmenene_jazyky = false;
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
                menovka: d.menovka.clone(),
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
            self.program = None;
            self.vod = Vod::default();
        }
        (self.posli)(SpravaIptv::Zdroje(self.zdroje_vyberu()));
    }

    /// Stanice zdroja – z pamäte, ak je ten istý zdroj stiahnutý nedávno, inak zo siete.
    fn otvor_zdroj(&mut self, zdroj: lyra_iptv::ZdrojIptv) {
        // ten istý zdroj stiahnutý nedávno → stanice z pamäte (bez siete)
        if let (Some(z), Some(d), Some(t)) = (&self.zoznam, &self.zdroj, self.nacitane)
            && d.id == zdroj.id
            && t.elapsed() < PLATNOST_STANIC
        {
            let mut u = udaje_stanic(
                &zdroj.menovka,
                z,
                &self.stav,
                &self.historia,
                zdroj.zdroj.prihlasenie().is_some(),
            );
            skry_skupiny(&mut u, &self.skryte_skupiny());
            self.zaznam(format!("IPTV: stanice z pamäte (pred {} min)", t.elapsed().as_secs() / 60));
            return (self.posli)(SpravaIptv::Stanice(Box::new(u)));
        }
        let mut k = (self.vytvor)();
        match k.stanice(&zdroj) {
            // prázdny zoznam = chyba zoznamu (C: „zoznam je prázdny alebo sa nedá prečítať“)
            Ok(z) if z.stanice.is_empty() => {
                self.zaznam(format!("IPTV: stanice zdroja {} – prázdny zoznam", zdroj.id));
                let druh = orchidea_tv::iptv::DruhChybyIptv::Zoznam;
                (self.posli)(SpravaIptv::ChybaStanic { druh, zdroj: zdroj.menovka });
            }
            Ok(z) => self.nove_stanice(zdroj, z, k.spojenia()),
            Err(e) => {
                let d = druh_chyby(&e);
                self.zaznam(format!("IPTV: stanice zdroja {} – chyba ({d})", zdroj.id));
                (self.posli)(SpravaIptv::ChybaStanic { druh: druh_chyby_iptv(&e), zdroj: zdroj.menovka });
            }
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
        let stanice = match k.stanice(&novy) {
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
        self.nove_stanice(novy, stanice, k.spojenia());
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
        let mut u =
            udaje_stanic(&zdroj.menovka, &z, &self.stav, &self.historia, zdroj.zdroj.prihlasenie().is_some());
        skry_skupiny(&mut u, &self.skryte_skupiny());
        // H45: adresy log nového zoznamu (pred správou so stanicami – relácia si logá vypýta hneď)
        if let Some(a) = &self.adresy_log {
            let mut a = adresy_log(a);
            a.0 += 1;
            a.1 = z.stanice.iter().map(|s| s.logo.clone()).collect();
        }
        self.zdroj = Some(zdroj);
        self.zoznam = Some(z);
        self.program = None;
        self.vod = Vod::default();
        self.nacitane = Some(std::time::Instant::now());
        (self.posli)(SpravaIptv::Stanice(Box::new(u)));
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
    /// VOD: knižnica filmov a seriálov (C 7186e27)
    Vod(Box<orchidea_tv::iptv::KniznicaVod>),
    /// VOD: detail filmu alebo seriálu (C 25cce2f)
    DetailVod(Box<orchidea_tv::iptv::DetailVod>),
    /// správa zdrojov (C b804e59): otvoriť, odobrať, pridať
    Zdroje(Box<orchidea_tv::iptv::SpravaZdrojov>),
}

/// H57-3: tieň podložiek ľavého menu za jeho šírkou (body; C 1235af3 – `LaveMenu::oblast` pri názvoch).
const TIEN_MENU: f32 = 40.0;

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
    /// VOD – film alebo diel v prehrávači S3 (`klic --prehraj --s3`) a titul pre hlásenie pozretého
    PrehrajVod(Box<lyra_prud::UlohaS3>, Option<crate::pozrete::Titul>),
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
    /// čísla a mená staníc (index → číslo, meno) pre voľbu číslom z ovládača
    cisla: Vec<u32>,
    mena: Vec<String>,
    /// rozpísané číslo stanice: hodnota, počet číslic, čas poslednej číslice
    cislo: Option<(u32, u8, std::time::Instant)>,
    /// obrazovky pod VOD (zoznam staníc, knižnica pod detailom) – Späť sa vráti
    spat: Vec<ObrazovkaIptv>,
    /// druh VOD zo záložky (Filmy, Seriály)
    vod_druh: orchidea_tv::iptv::DruhVod,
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
}

impl RelaciaIptv {
    /// Nová relácia – vlákno načíta zdroje a stanice.
    pub fn nova(st: orchidea_vzhlad::miery::StupnicaTv, mierka: f32) -> (RelaciaIptv, Vec<PrikazIptv>) {
        let r = RelaciaIptv {
            obrazovka: ObrazovkaIptv::Ziadna,
            stupnica: st,
            mierka,
            cas: None,
            prehravana: None,
            cisla: Vec::new(),
            mena: Vec::new(),
            cislo: None,
            spat: Vec::new(),
            poslane_plagaty: Vec::new(),
            poslane_predcitanie: Vec::new(),
            loga_sluzbou: crate::plagaty::sluzba().is_some(),
            poslane_loga: Vec::new(),
            vod_druh: orchidea_tv::iptv::DruhVod::Filmy,
            id_zdrojov: Vec::new(),
            pas_menu: None,
            kreslic: None,
            obraz: None,
            obraz_meta: None,
            cakajuci_meta: None,
            obrazy: Vec::new(),
            navrat: None,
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
            ObrazovkaIptv::Vod(kn) => {
                let mut k = self
                    .kreslic
                    .take()
                    .unwrap_or_else(|| orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, m, 0));
                kn.kresli_do(&mut k, v);
                Some(k)
            }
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
            ObrazovkaIptv::Vod(k) => Some(k.verzia_obrazu()),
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
            ObrazovkaIptv::Vod(k) => Some(k.kresli_casti_do(kr, v, casti)),
            _ => None,
        }
    }

    /// Píše sa text (pole zdroja alebo hľadanie) – kláves je znak, číslica ako v SMS.
    pub fn pise_text(&self) -> bool {
        match &self.obrazovka {
            ObrazovkaIptv::Pridanie(p) => p.zadanie().is_some(),
            ObrazovkaIptv::Stanice(z) => z.hladanie().is_some(),
            ObrazovkaIptv::Vod(k) => k.hladanie().is_some(),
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
                    }
                    Some(PrikazZdroja::ZrusOverenie) => v.zaznam.push("IPTV: overenie zrušené".into()),
                    Some(PrikazZdroja::Zavriet) => self.zavri(&mut v),
                    None => {}
                }
            }
            ObrazovkaIptv::Vod(kn) => {
                if k == orchidea_tv::Kluc::Domov {
                    self.zavri(&mut v);
                    return v;
                }
                let o = kn.udalost(orchidea_tv::iptv::UdalostVod::Kluc(k));
                // H57-3 (C e2b4f43): pohyb v mriežke VOD bez príkazu – len časti (stará a nová karta)
                if let Some(p) = o.prekresli {
                    v.krok = match (o.prikaz.is_none(), kn.casti_prekreslenia()) {
                        (true, []) => KrokIptv::KresliOblast(vec![p]),
                        (true, c) => KrokIptv::KresliOblast(c.to_vec()),
                        _ => KrokIptv::Kresli,
                    };
                }
                match o.prikaz {
                    Some(orchidea_tv::iptv::PrikazVod::Otvor(druh, id)) => {
                        v.prikazy.push(PrikazIptv::VodDetail(druh, id))
                    }
                    Some(orchidea_tv::iptv::PrikazVod::Hladaj(druh, t)) => {
                        v.prikazy.push(PrikazIptv::VodHladaj(druh, t))
                    }
                    Some(orchidea_tv::iptv::PrikazVod::Zavriet) => self.spat_vod(&mut v),
                    None => {}
                }
                self.ziadosti_vod(&mut v);
                // nová strana mení mriežku mimo častí – celé kreslenie
                if matches!(v.krok, KrokIptv::KresliOblast(_))
                    && v.prikazy.iter().any(|p| matches!(p, PrikazIptv::VodPolozky(_)))
                {
                    v.krok = KrokIptv::Kresli;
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
                // číslica mimo hľadania = číslo stanice
                if let orchidea_tv::Kluc::Cislica(c) = k
                    && z.hladanie().is_none()
                {
                    return self.cislica(c, std::time::Instant::now());
                }
                // H57-4: ▲/▼ v zameranom menu mení len menu (výber položky OK, ◀/▶ a ostatné kreslia celé)
                let menu_pred = z.menu().v_menu();
                let len_menu = menu_pred && matches!(k, orchidea_tv::Kluc::Hore | orchidea_tv::Kluc::Dole);
                let o = z.udalost(UdalostStanic::Kluc(k));
                if let Some(p) = o.prekresli {
                    v.krok = if len_menu && o.prikaz.is_none() && z.menu().v_menu() {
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
                match prikaz {
                    Some(PrikazStanic::Prehraj(i)) => {
                        self.prehravana = Some(i);
                        v.prikazy.push(PrikazIptv::Prehraj(i));
                    }
                    Some(PrikazStanic::Oblubena(i, ano)) => v.prikazy.push(PrikazIptv::Oblubena(i, ano)),
                    Some(PrikazStanic::Hladaj(t)) => v.prikazy.push(PrikazIptv::Hladaj(t)),
                    // záložky Filmy a Seriály (C 07aea24) → knižnica VOD
                    Some(PrikazStanic::Vod(druh)) => {
                        let o = self.otvor_vod(druh);
                        v.zaznam.extend(o.zaznam);
                        v.prikazy.extend(o.prikazy);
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
            }
        }
        v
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
        let program = z.potrebny_program();
        if !program.is_empty() {
            v.prikazy.push(PrikazIptv::Program { stanice: program, teraz });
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

    /// VOD: knižnica filmov alebo seriálov nad zoznamom staníc (vlákno načíta kategórie).
    pub fn otvor_vod(&mut self, druh: orchidea_tv::iptv::DruhVod) -> VysledokIptv {
        let mut v = VysledokIptv::nic();
        self.vod_druh = druh;
        v.zaznam.push(format!("IPTV: VOD – {druh:?}"));
        v.prikazy.push(PrikazIptv::VodOtvor);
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
        let ObrazovkaIptv::Vod(k) = &mut self.obrazovka else { return };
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
        if let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka
            && z.udalost(orchidea_tv::iptv::UdalostStanic::Cas { teraz, posun_s }).prekresli.is_some()
        {
            v.krok = KrokIptv::Kresli;
        }
        self.ziadosti(&mut v);
        v
    }

    /// Číslica čísla stanice (zoznam aj prehrávanie). Po [`NAJVIAC_CISLIC`] sa stanica vyberie hneď, inak po
    /// [`PAUZA_CISLA`] ([`RelaciaIptv::termin`], [`RelaciaIptv::cas_vyprsal`]).
    pub fn cislica(&mut self, c: u8, teraz: std::time::Instant) -> VysledokIptv {
        self.pas_menu = None;
        let c = u32::from(c.min(9));
        let (n, pocet) = match self.cislo {
            Some((n, p, _)) => (n.saturating_mul(10).saturating_add(c), p + 1),
            None => (c, 1),
        };
        if pocet >= NAJVIAC_CISLIC {
            self.cislo = None;
            return self.vyber_cislo(n);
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

    /// Rozpísané číslo pre panel nad obrazom (D 80b046d, `PRUD_CISLO`): číslo, počet číslic a meno stanice s týmto
    /// číslom (`None` = nie je v zozname); `None` = nič sa nepíše.
    pub fn rozpisane_cislo(&self) -> Option<(u32, u8, Option<&str>)> {
        let (n, pocet, _) = self.cislo?;
        let meno = self.cisla.iter().position(|&x| x == n).and_then(|i| self.mena.get(i)).map(String::as_str);
        Some((n, pocet, meno))
    }

    /// Kedy sa vyberie rozpísané číslo stanice.
    pub fn termin(&self) -> Option<std::time::Instant> {
        self.cislo.map(|(_, _, t)| t + PAUZA_CISLA)
    }

    /// Čas prešiel – rozpísané číslo stanice sa vyberie.
    pub fn cas_vyprsal(&mut self, teraz: std::time::Instant) -> VysledokIptv {
        self.pas_menu = None;
        match self.cislo {
            Some((n, _, t)) if teraz >= t + PAUZA_CISLA => {
                self.cislo = None;
                self.vyber_cislo(n)
            }
            _ => VysledokIptv::nic(),
        }
    }

    fn vyber_cislo(&mut self, n: u32) -> VysledokIptv {
        let mut v = VysledokIptv::nic();
        self.ukaz_cislo(None, &mut v);
        match self.cisla.iter().position(|&x| x == n) {
            Some(i) => {
                self.prehravana = Some(i);
                v.zaznam.push(format!("IPTV: stanica číslo {n}"));
                v.prikazy.push(PrikazIptv::Prehraj(i));
            }
            None => v.zaznam.push(format!("IPTV: stanica číslo {n} nie je")),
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
        let i = self.prehravana.and_then(|p| s.iter().position(|&x| x == p)).unwrap_or(0) as isize;
        Some(s[(i + krok).rem_euclid(s.len() as isize) as usize])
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
            SpravaIptv::BezZdroja => {
                self.obrazovka =
                    ObrazovkaIptv::Pridanie(Box::new(orchidea_tv::iptv::PridanieZdroja::nova(self.stupnica)));
                v.krok = KrokIptv::Kresli;
            }
            SpravaIptv::Stanice(u) => {
                // overenie zrušené (Späť počas „Overujem…“) – výsledok zahodiť; vlákno zdroj už uložilo
                if let ObrazovkaIptv::Pridanie(p) = &self.obrazovka
                    && p.stav() != orchidea_tv::iptv::StavZdroja::Overujem
                {
                    v.zaznam.push("IPTV: stanice po zrušenom overení – zahodené".into());
                    return v;
                }
                self.cisla = u.stanice.iter().map(|x| x.cislo).collect();
                self.mena = u.stanice.iter().map(|x| x.meno.clone()).collect();
                let mut z = orchidea_tv::iptv::ZivaTv::nova(self.stupnica, *u);
                if let Some((teraz, posun_s)) = self.cas {
                    z.udalost(UdalostStanic::Cas { teraz, posun_s });
                }
                self.obrazovka = ObrazovkaIptv::Stanice(Box::new(z));
                v.krok = KrokIptv::Kresli;
                self.poslane_loga.clear();
                self.ziadosti(&mut v);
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
            SpravaIptv::Program { stanica, teraz, dalej } => {
                if let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka
                    && z.udalost(UdalostStanic::Program { stanica, teraz, dalej }).prekresli.is_some()
                {
                    v.krok = KrokIptv::Kresli;
                }
            }
            SpravaIptv::Logo(i, p) => {
                self.poslane_loga.retain(|&x| x != i);
                if let ObrazovkaIptv::Stanice(z) = &mut self.obrazovka
                    && z.udalost(UdalostStanic::Logo(i, p)).prekresli.is_some()
                {
                    v.krok = KrokIptv::Kresli;
                }
            }
            SpravaIptv::Uloha(u) => v.krok = KrokIptv::Prehraj(u),
            SpravaIptv::Zdroje(z) => {
                use orchidea_tv::iptv::{DruhZdroja, UdalostSpravyZdrojov, ZdrojZoznamu};
                self.id_zdrojov = z.iter().map(|x| x.id.clone()).collect();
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
            SpravaIptv::Vod(u) => {
                // záložky Živé · Filmy · Seriály aj v knižnici (OK na Živé = Zavriet → stanice)
                let k = orchidea_tv::iptv::KniznicaVod::nova(self.stupnica, *u, self.vod_druh).so_zivymi();
                self.do_zasobnika(ObrazovkaIptv::Vod(Box::new(k)));
                v.krok = KrokIptv::Kresli;
                self.ziadosti_vod(&mut v);
            }
            SpravaIptv::VodChyba(d) => v.zaznam.push(format!("IPTV: VOD sa nedá otvoriť ({d:?})")),
            SpravaIptv::VodPolozky(ziadost, polozky) => {
                if let ObrazovkaIptv::Vod(k) = &mut self.obrazovka {
                    let u = match polozky {
                        Some(polozky) => orchidea_tv::iptv::UdalostVod::Polozky { ziadost, polozky },
                        None => orchidea_tv::iptv::UdalostVod::Chyba(ziadost),
                    };
                    if k.udalost(u).prekresli.is_some() {
                        v.krok = KrokIptv::Kresli;
                    }
                }
                self.ziadosti_vod(&mut v);
            }
            SpravaIptv::VodVysledky(druh, polozky) => {
                if let ObrazovkaIptv::Vod(k) = &mut self.obrazovka
                    && k.udalost(orchidea_tv::iptv::UdalostVod::Vysledky(druh, polozky)).prekresli.is_some()
                {
                    v.krok = KrokIptv::Kresli;
                }
                self.ziadosti_vod(&mut v);
            }
            SpravaIptv::VodPlagat(druh, id, p) => {
                self.poslane_plagaty.retain(|x| *x != (druh, id));
                if let ObrazovkaIptv::Vod(k) = &mut self.obrazovka
                    && k.udalost(orchidea_tv::iptv::UdalostVod::Plagat(druh, id, p)).prekresli.is_some()
                {
                    v.krok = KrokIptv::Kresli;
                }
            }
            SpravaIptv::VodDetail(Some(u)) => {
                if matches!(self.obrazovka, ObrazovkaIptv::Vod(_)) {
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
            SpravaIptv::UlohaVod(u, titul) => v.krok = KrokIptv::PrehrajVod(u, titul),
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
        // VOD: kategórie → knižnica nad zoznamom staníc; knižnica si pýta položky
        let mut prikazy = r.otvor_vod(DruhVod::Filmy).prikazy;
        let mut kolo = 0;
        while let Some(p0) = prikazy.pop() {
            tx.send(p0).unwrap();
            let v = r.sprava(dalsia());
            prikazy.extend(v.prikazy);
            kolo += 1;
            if matches!(r.obrazovka, ObrazovkaIptv::Vod(_)) && prikazy.is_empty() || kolo > 6 {
                break;
            }
        }
        let ObrazovkaIptv::Vod(k) = &r.obrazovka else { panic!("knižnica VOD") };
        assert_eq!(k.druh(), DruhVod::Filmy);
        assert!(k.polozky().is_some_and(|p| p.len() == 2 && p[0].rok == Some(2019) && p[0].plagat));
        // hľadanie bez diakritiky v celom druhu
        tx.send(PrikazIptv::VodHladaj(DruhVod::Filmy, "cierny".into())).unwrap();
        assert!(
            matches!(dalsia(), SpravaIptv::VodVysledky(DruhVod::Filmy, v) if v.len() == 1 && v[0].id == 102)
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
            SpravaIptv::UlohaVod(u, _) => {
                assert_eq!(u.adresa, "http://tv.test/series/ja/tajne/301.mp4");
                assert!(!u.hls && u.dlzka_ms == Some(2_700_000));
                assert_eq!(u.popis.podnazov.as_deref(), Some("S1 E1 · Pilot"));
                assert!(!format!("{u:?}").contains("tajne"));
                assert!(matches!(
                    r.sprava(SpravaIptv::UlohaVod(u, None)).krok,
                    KrokIptv::PrehrajVod(_, None)
                ));
            }
            x => panic!("{x:?}"),
        }
        r.kluc(orchidea_tv::Kluc::Spat);
        assert!(matches!(r.obrazovka, ObrazovkaIptv::Vod(_)));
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

    /// H80: jazyky zvuku staníc – najnovší prvý, bez opakovania, tam a späť cez kartu.
    #[test]
    fn jazyky_zvuku_stanic() {
        let k = |z: &str, s: &str| KlucStanice { zdroj: z.into(), stanica: s.into() };
        let mut j = Vec::new();
        assert!(zapamataj_jazyk(&mut j, &k("z1", "hbo"), "cs"));
        assert!(zapamataj_jazyk(&mut j, &k("z1", "cinemax"), "en"));
        assert!(!zapamataj_jazyk(&mut j, &k("z1", "cinemax"), "en"), "bez zmeny");
        assert!(zapamataj_jazyk(&mut j, &k("z1", "hbo"), "en"));
        assert_eq!(j, [(k("z1", "hbo"), "en".to_string()), (k("z1", "cinemax"), "en".to_string())]);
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
        }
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
        use orchidea_tv::iptv::{DruhVod, KniznicaVod, PolozkaVod, UdajeVod, UdalostVod};
        let v = vzhlad();
        for mierka in [2.0 / 3.0, 1.0] {
            let nova = || {
                let (mut r, _) = RelaciaIptv::nova(stupnica(), mierka);
                let mut k = KniznicaVod::nova(
                    stupnica(),
                    UdajeVod { zdroj: "Doma".into(), ..Default::default() },
                    DruhVod::Filmy,
                );
                let ziadost = k.potrebne_polozky().expect("žiadosť o položky");
                let polozky = (0..30)
                    .map(|i| PolozkaVod {
                        id: i,
                        meno: format!("Film {i}"),
                        rok: Some(2000 + i as u32),
                        plagat: false,
                    })
                    .collect();
                k.udalost(UdalostVod::Polozky { ziadost, polozky });
                r.obrazovka = ObrazovkaIptv::Vod(Box::new(k));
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
        // knižnica VOD nad Živou TV (Živá TV do zásobníka aj s obrazom)
        r.otvor_vod(orchidea_tv::iptv::DruhVod::Filmy);
        let u = orchidea_tv::iptv::UdajeVod { zdroj: "Doma".into(), ..Default::default() };
        assert!(matches!(r.sprava(SpravaIptv::Vod(Box::new(u))).krok, KrokIptv::Kresli));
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
        let t0 = std::time::Instant::now();
        assert!(r.kluc(Kluc::Cislica(2)).prikazy.is_empty());
        assert!(r.termin().is_some());
        assert!(r.cas_vyprsal(t0).prikazy.is_empty(), "pred pauzou nič");
        let v = r.cas_vyprsal(t0 + std::time::Duration::from_secs(2));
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
        let v = r.cas_vyprsal(t0 + std::time::Duration::from_secs(2));
        assert_eq!(r.rozpisane_cislo(), None);
        assert!(v.prikazy.is_empty() && v.zaznam[0].contains("9 nie je"));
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
        // obľúbená a prehratie – úloha s adresou (skrytou v Debug), stav na kartu až pri odchode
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
        // H80: vlastník prepol jazyk zvuku – ďalšie otvorenie stanice ho nesie v úlohe, na kartu pri odchode
        tx.send(PrikazIptv::JazykZvuku(1, "eng".into())).unwrap();
        assert!(
            matches!(dalsia(), SpravaIptv::Zaznam(z) if z.starts_with("IPTV: jazyk zvuku stanice ") && z.ends_with("– en"))
        );
        tx.send(PrikazIptv::Prehraj(1)).unwrap();
        match preskoc_zaznam() {
            SpravaIptv::Uloha(u) => assert_eq!(u.jazyk_zvuku.as_deref(), Some("en")),
            x => panic!("{x:?}"),
        }
        assert_eq!(StavIptv::nacitaj(&mut UlozenieIptv(p.clone())).unwrap(), StavIptv::default());
        tx.send(PrikazIptv::Odchod).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::Zaznam(z) if z == "IPTV: stav uložený"));
        let j = UlozenieIptv(p.clone()).citaj(Zaznam::JazykyZvuku).unwrap().unwrap();
        assert!(String::from_utf8(j).unwrap().ends_with("\ten"), "jazyk na karte");
        // R I4: teraz/ďalej z XMLTV (raz na okno) a logo – len pre stanice s programom a logom
        let t = 1_796_470_200; // 5. 12. 2026 11:30 UTC
        tx.send(PrikazIptv::Program { stanice: vec![0, 1], teraz: t }).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::Zaznam(z) if z == "IPTV: program – 2 relácií"));
        match dalsia() {
            SpravaIptv::Program { stanica: 0, teraz: Some(a), dalej: Some(b) } => {
                assert_eq!((a.nazov.as_str(), b.nazov.as_str()), ("Spravy", "Pocasie"))
            }
            x => panic!("{x:?}"),
        }
        assert!(matches!(dalsia(), SpravaIptv::Program { stanica: 1, teraz: None, dalej: None }));
        tx.send(PrikazIptv::Program { stanice: vec![0], teraz: t + 60 }).unwrap();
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
                    assert!(viditelne.contains(&i) == matches!(rv.krok, KrokIptv::Kresli), "{i}");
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
