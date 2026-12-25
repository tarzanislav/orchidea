//! KLÍČ na Linuxe: štart systému, periférie a sieť, tepelný strážca nad súbormi jadra (`/sys`) a stav na
//! obrazovke.

use crate::cec;
use crate::chlad::{self, Ciel, SietPodlaPotreby, StavObrazu, Zhasinanie};
use crate::hdmi;
use crate::kms;
use crate::obrazovka::{self, Eee, FormatBodu, Jazyk, MeranieKarty, Stav};
use crate::pamat;
use crate::periferie::{Supis, Ulozisko};
use crate::pokoj;
use crate::radice;
use crate::samomeranie::{self, NL, ZNACKA_NOSICA, ZNACKA_PORADIA, nadpis};
use crate::strazca::{
    ChladnePrehravanie, Hardver, Profil, Regulator, TAU_DOSKY_S, TAU_TV_KRABICKY_S, Uroven, je_tv_krabicka,
    ma_chladnu_sadu, smie_parkovat, stupen_ventilatora, takty_politiky, urovne,
};
use crate::sys;
use crate::uloziska;
use crate::zaznam;
use orchidea_pismo::{Pismo, Platno};
use orchidea_teplo::okolie::{self, Okolie};
use orchidea_zariadenie::ProfilHardveru;
use sklenik_karta::NastavenieZariadenia;
use std::fs;
use std::io::Write;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CPU: &str = "/sys/devices/system/cpu";
/// Súbor, z ktorého ORCHIDEA číta tepelný rozpočet (koľko vlákien smie použiť a ako rýchlo).
const ROZPOCET: &str = "/run/sklenik/teplo";
/// Po koľkých ms nečinnosti zaspí USB úložisko (R159).
const USB_SPANOK_MS: u32 = 2000;

/// Cieľ obrazu z nastavenia (R158): `obraz=povodny` – ako pred R158, inak chladný.
fn ciel_obrazu(n: &Option<(String, NastavenieZariadenia)>) -> Ciel {
    match n.as_ref().and_then(|(_, n)| n.obraz.as_deref()) {
        Some("povodny") => Ciel::Povodny,
        _ => Ciel::Chladny,
    }
}

/// `obraz=ostry` – plné rozlíšenie (16 bitov, najnižšia obnova), bez zväčšovania.
fn ostry_obraz(n: &Option<(String, NastavenieZariadenia)>) -> bool {
    n.as_ref().and_then(|(_, n)| n.obraz.as_deref()) == Some("ostry")
}

fn slovo_stavu(s: StavObrazu) -> &'static str {
    match s {
        StavObrazu::Zapnuty => "zapnutý",
        StavObrazu::Cierny => "čierny",
        StavObrazu::Vypnuty => "vypnutý",
    }
}

/// Zápis na štandardný výstup (konzola jadra; H236: pri konzole len na sériovej linke tty1, nekreslí sa), do denníka
/// jadra (`/dev/kmsg` – samomeranie, hlásenia) a do záznamníka pádov. Zberaču idú riadky zvlášť (`zber::hlasenie`).
pub(crate) fn hlas(sprava: &str) {
    println!("KLÍČ: {sprava}");
    // H378: prevzatia obrazu pri štarte (zmeny režimu, čierne medzisnímky) do súhrnu
    if sprava.contains("START_OBRAZ krok=") {
        crate::start_obraz::zaznamenaj(sprava);
    }
    // H357: čierna skrinka (len režim používateľa) – dôležité riadky prečistené do kruhu na 2. oddiele
    crate::cierna_skrinka::riadok(sprava);
    // jeden zápis = jeden záznam denníka jadra
    if let Ok(mut k) = fs::OpenOptions::new().write(true).open("/dev/kmsg") {
        let _ = k.write_all(format!("<6>KLÍČ: {sprava}\n").as_bytes());
    }
    // R216: záznamník pádov – pamäť, ktorá prežije reštart (pstore/ramoops), ak ju doska má
    if let Ok(mut p) = fs::OpenOptions::new().write(true).open("/dev/pmsg0") {
        let s = uptime().unwrap_or(0.0) as u64;
        let _ = p.write_all(format!("[{}:{:02}:{:02}] {sprava}\n", s / 3600, s / 60 % 60, s % 60).as_bytes());
    }
}

/// Riadok na obrazovku a do denníka jadra (`hlas`) aj zberaču ako hlásenie (denník servera, `_prehlad.txt`).
fn hlas_aj_zberacu(sprava: &str) {
    hlas(sprava);
    crate::zber::hlasenie(sprava);
}

/// H187 (O1): riadok do denníka (`hlas`) a zberaču najviac raz za 10 min (`obmedzenie`) – s počtom opakovaní medzitým.
fn hlas_zberacu_raz_za_okno(sprava: &str, obmedzenie: &mut crate::usb_kluc::RazZaOkno) {
    hlas(sprava);
    if let Some(n) = obmedzenie.pust(Instant::now()) {
        crate::zber::hlasenie(&crate::usb_kluc::s_opakovanim(sprava, n));
    }
}

/// H187 (O1, O2): disk spúšťacieho USB kľúča z nastavenia (`sda` …); karta SD alebo neznámy nosič – `None`.
fn spustaci_usb_disk(n: &Option<(String, NastavenieZariadenia)>) -> Option<String> {
    n.as_ref().map(|(c, _)| c.trim_start_matches("/dev/")).filter(|d| d.starts_with("sd")).map(str::to_string)
}

/// R159 + **O2 (H187):** spánok USB úložísk podľa periférií (`spat`) – spúšťací USB kľúč bdie, kým `usb_kluc_spi=ano`
/// v SKLENIK.TXT nevráti jeho spánok. D3 (H189): kľúč sa pozná podľa disku z nastavenia aj podľa zariadenia USB
/// `kluc_usb` (napr. `1-2`) – po resete sa môže ohlásiť ako `sdb`. Vráti (nastavené zariadenia USB, zariadenie
/// spúšťacieho kľúča, ktoré bdie).
fn nastav_usb_uloziska(
    spat: bool,
    n: &Option<(String, NastavenieZariadenia)>,
    kluc_usb: Option<&str>,
) -> (Vec<String>, Option<String>) {
    let spi_kluc = n.as_ref().is_some_and(|(_, n)| n.usb_kluc_spi == Some(true));
    let bdie = crate::usb_kluc::disk_bdie(spustaci_usb_disk(n).as_deref(), spi_kluc);
    let zariadenie = bdie.as_ref().and(kluc_usb);
    chlad::nastav_spanok_usb_okrem(Path::new("/"), spat, USB_SPANOK_MS, bdie.as_deref(), zariadenie)
}

/// H86: riadok prehrávača od hostiteľa (Domov, skúška A6) pre chladné prehrávanie – zmena do denníka aj zberaču
/// a stav do súboru pre prehrávač (`FILM_TEPLO … chladne=`). **H400:** `poznamka` – dovetok riadku (režim
/// používateľa: chladné prehrávanie sa pri filme človeka pod 90 °C neuplatní, [`crate::strazca::POZNAMKA_H400`]).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // prehrávač je len na 64-bitových doskách
fn chladne_riadok(
    c: &mut Option<ChladnePrehravanie>,
    r: &str,
    teplota: Option<f64>,
    profil: Profil,
    poznamka: Option<&str>,
) {
    if let Some(c) = c.as_mut()
        && let Some(z) = c.riadok(r, teplota, profil, Instant::now())
    {
        match poznamka {
            Some(p) => hlas_aj_zberacu(&format!("{z} ({p})")),
            None => hlas_aj_zberacu(&z),
        }
        zapis_chladne(c);
    }
}

/// H86: stav chladného prehrávania pre prehrávač (`/run/sklenik/chladne`, tmpfs) – `<úroveň>/<normál>`, bez filmu
/// súbor nie je.
fn zapis_chladne(c: &ChladnePrehravanie) {
    let cesta = format!("/{}", crate::strazca::SUBOR_CHLADNEHO);
    match c.stav_pre_prehravac() {
        Some(s) => {
            let _ = fs::create_dir_all("/run/sklenik");
            let _ = fs::write(&cesta, s);
        }
        None => {
            let _ = fs::remove_file(&cesta);
        }
    }
}

/// R238: riadok len do záznamníka pádov (nie na obrazovku ani do merania) – tep hlavnej slučky raz za minútu.
/// Po zamrznutí a reštarte ukáže, čo KLÍČ robil v posledných minútach (či slučka žila, či stál zápis).
fn tep(sprava: &str) {
    do_zaznamnika(&format!("tep: {sprava}"));
}

/// **H396:** riadok len do záznamníka pádov (pstore pmsg) vo formáte `hlas` – značky života pri reštarte
/// (`strazca_zivota::restartuj`); nie do denníka ani čiernej skrinky.
pub(crate) fn do_zaznamnika(sprava: &str) {
    if let Ok(mut p) = fs::OpenOptions::new().write(true).open("/dev/pmsg0") {
        let s = uptime().unwrap_or(0.0) as u64;
        let _ = p.write_all(format!("[{}:{:02}:{:02}] {sprava}\n", s / 3600, s / 60 % 60, s % 60).as_bytes());
    }
}

/// R238: čo hovorí koniec predošlého štartu – posledný riadok KLÍČA pred reštartom (bez tepu) a či reštartu
/// predchádzala panika jadra. Odroid C4 24. aj 26. 11.: posledný riadok „hlboký spánok jadier: zapnutý“.
pub(crate) fn vyklad_predosleho(riadky: &[String]) -> Option<String> {
    if riadky.is_empty() {
        return None;
    }
    // R239: aj riadky konzoly – detektor zaseknutia (R238) píše „hard LOCKUP“, „soft lockup“, „hung_task“
    let zaseknutie =
        riadky.iter().filter(|r| r.starts_with("console") || r.starts_with("dmesg")).find_map(|r| {
            let t = r.split_once(": ").map_or(r.as_str(), |(_, t)| t);
            ["hard LOCKUP", "soft lockup", "blocked for more than", "hung_task", "Kernel panic"]
                .iter()
                .any(|k| t.contains(k))
                .then(|| t.to_string())
        });
    let panika = zaseknutie.is_some()
        || riadky
            .iter()
            .any(|r| r.starts_with("dmesg") && (r.contains("Kernel panic") || r.contains("panic")));
    let posledny = riadky
        .iter()
        .rev()
        .filter(|r| r.starts_with("pmsg"))
        .map(|r| r.split_once(": ").map_or(r.as_str(), |(_, t)| t))
        .find(|t| !t.contains("] tep: "));
    let posledny_tep = riadky
        .iter()
        .rev()
        .filter(|r| r.starts_with("pmsg"))
        .map(|r| r.split_once(": ").map_or(r.as_str(), |(_, t)| t))
        .find(|t| t.contains("] tep: "));
    // H275: reštart urobil strážca siete (sieť stála, KLÍČ žil) – dôkaz je v bloku STRAZCA_SIETE vyššie
    let strazca_siete = riadky.iter().filter(|r| r.starts_with("pmsg")).find_map(|r| {
        let t = crate::strazca_siete::obsah_pmsg(r.split_once(": ").map_or(r.as_str(), |(_, t)| t));
        t.strip_prefix(crate::strazca_siete::ZNACKA_PRED_RESTARTOM)
            .map(|d| d.trim_start_matches(": ").to_string())
    });
    let mut t = if let Some(z) = &zaseknutie {
        format!("pred reštartom jadro zachytilo zaseknutie: {z}")
    } else if let Some(d) = &strazca_siete {
        format!(
            "pred reštartom strážca siete (H275) reštartoval krabičku – sieť stála ({d}); dôkaz v bloku STRAZCA_SIETE"
        )
    } else if panika {
        "pred reštartom panika jadra (výpis zásobníka vyššie)".to_string()
    } else {
        "pred reštartom bez paniky jadra – zamrznutie, ktoré ukončil strážny časovač".to_string()
    };
    if let Some(p) = posledny {
        t += &format!("; posledná činnosť KLÍČA: {p}");
        if p.contains("hlboký spánok jadier: zapnutý") {
            t += " – zamrzlo hneď po zapnutí hlbokého spánku jadier (R167); poistka ho na tejto karte už nezapne";
        }
    }
    if let Some(p) = posledny_tep {
        t += &format!("; posledný tep: {p}");
    }
    Some(t)
}

/// R238: posledných `kolko` riadkov – tep (raz za minútu) ich nevytlačí: z tepu len posledných 5, ostatné
/// riadky KLÍČA a jadra v plnom počte, všetko v pôvodnom poradí. **H275:** navyše celé bloky dôkazu strážcu siete
/// (`STRAZCA_SIETE zaciatok … koniec`, najviac `v_blokoch` riadkov, novšie bloky prednostne) – blok sa nerozseká ani
/// nevytlačí posledných `kolko` riadkov mimo neho.
fn posledne_riadky_s_blokmi<'a>(vsetky: &[&'a str], kolko: usize, v_blokoch: usize) -> Vec<&'a str> {
    let bloky = crate::strazca_siete::riadky_blokov(vsetky, v_blokoch);
    let je_tep = |r: &str| r.contains("] tep: ");
    let mut tepy = 0;
    let mut ostatne = 0;
    let mut vybrane: Vec<usize> = bloky.clone();
    for (i, r) in vsetky.iter().enumerate().rev() {
        if bloky.binary_search(&i).is_ok() {
            continue;
        }
        if je_tep(r) {
            if tepy < 5 {
                tepy += 1;
                vybrane.push(i);
            }
        } else if ostatne < kolko {
            ostatne += 1;
            vybrane.push(i);
        }
    }
    vybrane.sort_unstable();
    vybrane.into_iter().map(|i| vsetky[i]).collect()
}

/// R216: posledné riadky predošlého štartu zo záznamníka pádov (pstore) – po nečakanom reštarte
/// ukážu, čo sa dialo tesne pred ním. Súbory sa potom zmažú, aby sa uvoľnila pamäť pre ďalší záznam.
fn predosly_start() -> Vec<String> {
    const KOREN: &str = "/sys/fs/pstore";
    let _ = fs::create_dir_all(KOREN);
    let _ = sys::pripoj("pstore", KOREN, "pstore", sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC);
    let mut subory: Vec<_> = fs::read_dir(KOREN).into_iter().flatten().flatten().map(|z| z.path()).collect();
    subory.sort();
    let mut riadky = Vec::new();
    for cesta in subory {
        let meno = cesta.file_name().and_then(|m| m.to_str()).unwrap_or("").to_string();
        let Ok(obsah) = fs::read(&cesta) else { continue };
        let text = String::from_utf8_lossy(&obsah);
        // z KLÍČA (pmsg) posledných 25 riadkov, z konzoly jadra 15; R238: pri páde (dmesg) 60 – výpis zásobníka
        let kolko = if meno.starts_with("pmsg") {
            25
        } else if meno.starts_with("dmesg") {
            60
        } else {
            15
        };
        let vsetky: Vec<&str> = text.lines().filter(|r| !r.trim().is_empty()).collect();
        // H275: z KLÍČA aj celé bloky dôkazu strážcu siete (najviac 300 riadkov) – výpis jadra v nich je dlhší ako 25
        let v_blokoch = if meno.starts_with("pmsg") { 300 } else { 0 };
        for r in posledne_riadky_s_blokmi(&vsetky, kolko, v_blokoch) {
            riadky.push(format!("{meno}: {}", r.chars().take(200).collect::<String>()));
        }
        let _ = fs::remove_file(&cesta);
    }
    riadky
}

/// R183: je novinka zapnutá podľa SKLENIK.TXT? (bez nastavenia áno)
/// **H317:** základ chladenia Hýfy na karte (MERANIA – prežije reštart do novej verzie).
#[cfg(target_pointer_width = "64")]
const SUBOR_CHLADENIA_HYFY: &str = "HYFA_CHLADENIE.TXT";

fn novinka(n: &Option<(String, NastavenieZariadenia)>, kluc: &str) -> bool {
    n.as_ref().is_none_or(|(_, n)| n.novinka(kluc))
}

/// **H347:** smú úspory siete meniť linku (uspanie čipu siete R170/R191, 10 Mb/s v pokoji, prepínanie rýchlosti
/// R159/H281/H300/H303, kratší časovač EEE H285)? Predvolene nie – `siet_uspora=ano` v SKLENIK.TXT ich vráti
/// (jediné miesto pre všetky: [`sklenik_karta::SIET_USPORA_PREDVOLENA`]).
fn siet_uspora(n: &Option<(String, NastavenieZariadenia)>) -> bool {
    n.as_ref().map_or(sklenik_karta::SIET_USPORA_PREDVOLENA, |(_, n)| n.siet_uspora())
}

/// **H347:** strop linky pri pripojení (Mb/s) – plná ponuka čipu (1000), `siet_rychlost=100` = 100.
fn strop_linky(n: &Option<(String, NastavenieZariadenia)>, cip: Option<&str>) -> u32 {
    // H348 (Fable + H300 meranie 17. 12.): IC Plus IP1001 (X96) natrvalo 100 Mb/s – nastaví sa raz, nemení sa; na
    // gigabite podľa CoreELEC/ophub nestabilný a +9 °C za 17 min. Výslovné `siet_rychlost=1000` má prednosť.
    n.as_ref().and_then(|(_, n)| n.siet_rychlost).unwrap_or_else(|| {
        if crate::siet_teplo::dovod_bez_gigabitu(cip, None) == Some("cip_ip1001") { 100 } else { 1000 }
    })
}

/// R183: vypnuté novinky pre záznam.
fn vypnute_novinky(n: &Option<(String, NastavenieZariadenia)>) -> String {
    let v: Vec<&str> = sklenik_karta::NOVINKY
        .iter()
        .chain(sklenik_karta::NOVINKY_BEZ_SABLONY.iter())
        .map(|(k, _)| *k)
        .filter(|k| !novinka(n, k))
        .collect();
    if v.is_empty() { "všetky zapnuté".into() } else { format!("vypnuté: {}", v.join(", ")) }
}

/// R183: dekodér videa vypnutý – ovládač meson-vdec sa odpojí od zariadenia (ako by v jadre nebol).
fn odpoj_dekoder() -> Vec<String> {
    let d = Path::new("/sys/bus/platform/drivers/meson-vdec");
    let mut v = Vec::new();
    for z in fs::read_dir(d).into_iter().flatten().flatten() {
        let meno = z.file_name().to_string_lossy().to_string();
        if meno.contains('.') && fs::write(d.join("unbind"), &meno).is_ok() {
            v.push(meno);
        }
    }
    v
}

fn citaj(cesta: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(cesta).ok().map(|s| s.trim().trim_end_matches('\0').to_string())
}

fn zapis(cesta: impl AsRef<Path>, hodnota: &str) -> bool {
    fs::write(cesta, hodnota).is_ok()
}

/// Hardvér Raspberry Pi (a každého Linuxu) cez `/sys`.
struct Sysfs {
    snimace: Vec<PathBuf>,
    takty: Vec<u32>,
    jadier: u32,
    vypinatelne: Vec<PathBuf>,
    /// R194: jadrá, ktoré sa po vypnutí nevrátili – už sa neparkujú ani nespúšťajú.
    nefunkcne: Vec<PathBuf>,
    uplatnena: Option<(u32, u32)>,
    /// Ventilátory jadra (`cooling_device` typu *fan*): cesta a najvyšší stupeň; riadi ich strážca.
    ventilatory: Vec<(PathBuf, u32, u32)>,
}

impl Sysfs {
    fn najdi(parkovanie: bool) -> Sysfs {
        let snimace: Vec<PathBuf> = fs::read_dir("/sys/class/thermal")
            .into_iter()
            .flatten()
            .flatten()
            .map(|z| z.path().join("temp"))
            .filter(|p| p.exists())
            .collect();
        let politika = format!("{CPU}/cpufreq/policy0");
        // H86: čítanie dostupných taktov v strážcovi (skúšky nad vzorovými súbormi sysfs)
        let takty = takty_politiky(Path::new(&politika));
        let jadier = citaj(format!("{CPU}/present"))
            .and_then(|s| s.rsplit('-').next()?.parse::<u32>().ok())
            .map_or(1, |n| n + 1);
        let vypinatelne = (1..jadier)
            .map(|i| PathBuf::from(format!("{CPU}/cpu{i}/online")))
            .filter(|p| parkovanie && p.exists())
            .collect();
        // regulátor taktu jadra: schedutil (rýchla odozva, úspora v nečinnosti), inak ondemand
        if let Some(dostupne) = citaj(format!("{politika}/scaling_available_governors")) {
            for g in ["schedutil", "ondemand"] {
                if dostupne.split_whitespace().any(|x| x == g) {
                    zapis(format!("{politika}/scaling_governor"), g);
                    break;
                }
            }
        }
        // ventilátory: strážca ich riadi sám (zóny prepne na user_space, aby ich jadro nezapínalo naplno)
        let ventilatory: Vec<(PathBuf, u32, u32)> = fs::read_dir("/sys/class/thermal")
            .into_iter()
            .flatten()
            .flatten()
            .map(|z| z.path())
            .filter(|p| citaj(p.join("type")).is_some_and(|t| t.contains("fan")))
            .filter_map(|p| Some((p.join("cur_state"), citaj(p.join("max_state"))?.parse().ok()?, 0)))
            .collect();
        if !ventilatory.is_empty() {
            for z in &snimace {
                if let Some(zona) = z.parent() {
                    zapis(zona.join("policy"), "user_space");
                }
            }
        }
        Sysfs { snimace, takty, jadier, vypinatelne, nefunkcne: Vec::new(), uplatnena: None, ventilatory }
    }

    fn ventiluj(&mut self, teplota: f64, profil: Profil) {
        for (cesta, najvyssi, terajsi) in &mut self.ventilatory {
            let novy = stupen_ventilatora(teplota, profil, *najvyssi, *terajsi);
            if novy != *terajsi && zapis(&*cesta, &novy.to_string()) {
                *terajsi = novy;
            }
        }
    }
}

impl Hardver for Sysfs {
    fn teplota(&mut self) -> Option<f64> {
        self.snimace.iter().filter_map(|p| citaj(p)?.parse::<f64>().ok()).map(|m| m / 1000.0).reduce(f64::max)
    }

    fn takty(&self) -> Vec<u32> {
        self.takty.clone()
    }

    fn jadier(&self) -> u32 {
        self.jadier
    }

    fn uplatni(&mut self, u: &Uroven) {
        if self.uplatnena == Some((u.jadra, u.takt_khz)) {
            return;
        }
        if u.takt_khz > 0 {
            zapis(format!("{CPU}/cpufreq/policy0/scaling_max_freq"), &u.takt_khz.to_string());
        }
        // jadro 0 zostáva vždy; ďalšie sa vypnú, ak to platforma dovolí (inak platí rozpočet pre ORCHIDEU)
        let mut zlyhane = Vec::new();
        for (i, p) in self.vypinatelne.iter().enumerate() {
            let chce = (i as u32) + 1 < u.jadra;
            let ok = zapis(p, if chce { "1" } else { "0" });
            // R194: jadro sa nevrátilo – firmvér ho nespustí; ďalšie pokusy by len zahlcovali denník jadra
            if chce && (!ok || citaj(p).as_deref() == Some("0")) {
                zlyhane.push(p.clone());
            }
        }
        for p in zlyhane {
            self.vypinatelne.retain(|x| *x != p);
            hlas(&format!(
                "jadro {} sa po vypnutí nevrátilo – už sa nebude parkovať ani spúšťať (R194)",
                p.parent()
                    .and_then(|x| x.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            ));
            self.nefunkcne.push(p);
            self.jadier = self.jadier.saturating_sub(1).max(1);
        }
        // tepelný rozpočet pre ORCHIDEU zapisuje hlavná slučka (úplný, s predpoveďou – R127)
        self.uplatnena = Some((u.jadra, u.takt_khz));
    }
}

fn pripoj_systemove() {
    for (zdroj, ciel, typ, priznaky) in [
        ("proc", "/proc", "proc", sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC),
        ("sysfs", "/sys", "sysfs", sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC),
        ("devtmpfs", "/dev", "devtmpfs", sys::MS_NOSUID),
        ("tmpfs", "/run", "tmpfs", sys::MS_NOSUID | sys::MS_NODEV),
        ("tmpfs", "/tmp", "tmpfs", sys::MS_NOSUID | sys::MS_NODEV),
        // merač taktov čipu Amlogic (R166) a ďalšie meradlá jadra sú v debugfs
        ("debugfs", "/sys/kernel/debug", "debugfs", sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC),
    ] {
        let _ = fs::create_dir_all(ciel);
        if let Err(e) = sys::pripoj(zdroj, ciel, typ, priznaky) {
            // devtmpfs už môže byť pripojený jadrom (CONFIG_DEVTMPFS_MOUNT)
            if e.raw_os_error() != Some(16) {
                hlas(&format!("nepodarilo sa pripojiť {ciel}: {e}"));
            }
        }
    }
}

/// Zapne všetky sieťové rozhrania (ovládače sú v jadre, rozhrania však jadro necháva vypnuté).
/// Zapne sieťové rozhrania. Vráti mená rozhraní, ktoré sa zapnúť nedali (čip siete neodpovedá – R120).
fn zapni_siet() -> Vec<String> {
    let mut chyby = Vec::new();
    for z in fs::read_dir("/sys/class/net").into_iter().flatten().flatten() {
        // lo a skutočné sieťové karty; virtuálne tunely jadra (sit0 …) sa nezapínajú
        if let Some(meno) = z.file_name().to_str()
            && (meno == "lo" || z.path().join("device").exists())
        {
            match sys::zapni_rozhranie(meno) {
                Ok(true) => hlas(&format!("sieť: rozhranie {meno} zapnuté")),
                Ok(false) => {}
                Err(e) => {
                    hlas(&format!("sieť: rozhranie {meno} sa nepodarilo zapnúť: {e} – čip siete neodpovedá"));
                    chyby.push(meno.to_string());
                }
            }
        }
    }
    chyby
}

/// Kam sa kreslí: framebuffer jadra alebo vlastný ovládač KMS (R158).
enum Vystup {
    Fb(fs::File),
    Kms(Box<kms::Kms>),
}

/// Grafická obrazovka – zapisujú sa len zmenené riadky.
struct Displej {
    vystup: Vystup,
    sirka: usize,
    vyska: usize,
    riadok_bajtov: u64,
    zaciatok: u64,
    format: FormatBodu,
    predosle: Option<Platno>,
    _tty: Option<fs::File>,
    /// Vlastný ovládač: režim a kreslenie (pre riadok Chlad a záznam).
    kms_nastavenie: Option<(kms::Rezim, kms::Kreslenie)>,
}

/// H38: strážca grafickej karty – otvorenie bez vlastníctva obrazu, ktoré správca systému drží od prvého obrazu
/// cez KMS. Vlastník 6. 12. 2026 (02 X96, S905X3): pred filmom zo S3 krátko čierna obrazovka s textom konzoly
/// Linuxu. Príčina: Domov kartu zatvoril, prehrávač ju ešte neotvoril a správca systému ju pri odovzdaní tiež
/// zatvoril – kartu nemal otvorenú nikto, jadro (drm_fb_helper, „lastclose“) obnovilo svoju konzolu fbdev a v jej
/// pamäti bol text zo štartu (pred grafickým režimom konzoly). Kým je strážca otvorený, jadro konzolu neobnoví;
/// obraz ostane čierny (`kms::Kms` pri zatvorení) až do ďalšieho procesu.
static STRAZCA_KARTY: Mutex<Option<fs::File>> = Mutex::new(None);
/// H38: pamäť konzoly fbdev už je čierna (raz za beh – v grafickom režime do nej jadro nepíše).
static FB_VYMAZANE: AtomicBool = AtomicBool::new(false);
/// **H459:** na obrazovke jadra (fbdev) je logo ORCHIDEA – od štartéra (KLÍČ z karty pred `exec` novej verzie) alebo
/// z [`obrazovka_startu_jadra`]; kým ho nevymení vlastný ovládač (KMS), pamäť fbdev sa nemaže (čierna na TV) a na
/// konzolu sa nepíše `ESC[2J`.
static LOGO_NA_FB: AtomicBool = AtomicBool::new(false);
/// **H459:** kedy (ms od štartu jadra) sa pamäť fbdev vymazala, 0 = v tomto procese nie – meranie čiernej medzi logom
/// štartéra a logom novej verzie (riadok `START_OBRAZ krok=novy_klic`).
static FB_VYMAZANE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// **H459:** po aktualizácii (KLÍČ spustený štartérom) na TV krabičke je na obrazovke jadra logo štartéra – nová
/// verzia ho nesmie zmazať, kým ho neprekreslí (na obraze bez aktualizácie štartér nie je – vymaže sa text jadra ako
/// doteraz, H236).
fn logo_startera_na_fb(spusteny_starterom: bool, tv_krabicka: bool, skuska: bool) -> bool {
    spusteny_starterom && tv_krabicka && !skuska
}

/// H38: strážcu otvorí raz (pri obraze cez KMS – karta patrí správcovi systému, strážca vlastníkom nie je).
fn drz_strazcu(k: &kms::Kms) {
    let mut s = crate::posledna_sanca::zamkni(&STRAZCA_KARTY);
    if s.is_none() {
        match k.otvor_strazcu() {
            Ok(f) => *s = Some(f),
            Err(e) => hlas(&format!(
                "obraz: strážca karty sa neotvoril ({e}) – pri odovzdaní môže byť text konzoly"
            )),
        }
    }
}

/// H38: strážcu pustí – pred obyčajnou obrazovkou `/dev/fb0` (záloha, keď KMS nejde): jadro po zatvorení karty
/// obnoví svoju konzolu ako doteraz, takže stavová obrazovka správcu systému je vidieť.
fn pust_strazcu() {
    {
        let mut s = crate::posledna_sanca::zamkni(&STRAZCA_KARTY);
        s.take();
    }
}

/// H38: veľkosť pamäte konzoly fbdev v bajtoch – riadok (`stride` zo sysfs, inak šírka × bity) × virtuálna výška.
fn velkost_fb(v: &[u32; 40], riadok: Option<u64>) -> u64 {
    let riadok = riadok.unwrap_or(v[2] as u64 * (v[6] as u64).div_ceil(8));
    riadok * v[3] as u64
}

/// H38: pamäť konzoly fbdev načierno (raz) – keby ju jadro predsa obnovilo (zapojenie HDMI medzi procesmi, chyba
/// strážcu), ukáže čiernu, nie text zo štartu. Volá sa až v grafickom režime konzoly (jadro do nej nepíše).
fn vymaz_fb_konzoly() {
    // H459: logo na obrazovke jadra – mazanie by ukázalo čiernu (štartér → nová verzia: čierna medzi dvoma logami)
    if FB_VYMAZANE.load(Ordering::Relaxed) || LOGO_NA_FB.load(Ordering::Relaxed) {
        return;
    }
    // bez /dev/fb0 (konzola fbdev sa ešte nevytvorila) sa skúsi pri ďalšom otvorení obrazu
    let Ok(fb) = fs::OpenOptions::new().read(true).write(true).open("/dev/fb0") else { return };
    let Ok(v) = sys::fb_vlastnosti(&fb) else { return };
    FB_VYMAZANE.store(true, Ordering::Relaxed);
    FB_VYMAZANE_MS.store(hore_ms().max(1), Ordering::Relaxed);
    let riadok = citaj("/sys/class/graphics/fb0/stride").and_then(|s| s.trim().parse().ok());
    // najviac 64 MB (8K × 2 obrazovky × 32 b) – pri nezmyselnom popise sa nezapisuje donekonečna
    let spolu = velkost_fb(&v, riadok).min(64 << 20);
    let nuly = vec![0u8; 1 << 20];
    let mut posun = 0u64;
    while posun < spolu {
        let n = ((spolu - posun) as usize).min(nuly.len());
        match fb.write_at(&nuly[..n], posun) {
            Ok(0) | Err(_) => break,
            Ok(z) => posun += z as u64,
        }
    }
}

/// **H236:** čierna konzola zapnutá (PID 1 na zariadení, nie skúška v emulátore) – opakuje sa pri otvorení obrazu.
static CIERNA_KONZOLA: AtomicBool = AtomicBool::new(false);

/// **H236** (vlastník 12. 12.: „predtým, ako nabehne Domov, vidieť na obrazovke linuxový kód … nech tam je čierna
/// obrazovka“): výpisy jadra na konzolu len núdzové (ako `dmesg -n 1`: `/proc/sys/kernel/printk`), textová konzola
/// odpojená od obrazovky (fbcon: `/sys/class/vtconsole/vtcon*/bind` = 0 – text na tty1 už nikto nekreslí), kurzor
/// vypnutý (aj blikanie) a obraz načierno. Pár zápisov do /proc a /sys a jeden prechod pamäte obrazu – štart
/// nespomalí; opakovať sa smie (nová konzola fbdev po ovládači grafiky sa odpojí tiež). Vráti, koľko konzol fbcon
/// odpojilo.
fn cierna_konzola() -> usize {
    let _ = zapis("/proc/sys/kernel/printk", "1");
    // kurzor preč a obrazovka zmazaná, kým konzolu ešte kreslí fbcon (potom už nie je čo kresliť); H459: s logom na
    // obrazovke jadra len kurzor (konzolu odpojil už ten, kto logo kreslil)
    if let Ok(mut t) = fs::OpenOptions::new().write(true).open("/dev/tty1") {
        let _ = t.write_all(if LOGO_NA_FB.load(Ordering::Relaxed) {
            b"\x1b[?25l".as_slice()
        } else {
            b"\x1b[?25l\x1b[2J\x1b[H".as_slice()
        });
    }
    let _ = zapis("/sys/class/graphics/fbcon/cursor_blink", "0");
    let (mut odpojene, mut viazana) = (0, false);
    for z in fs::read_dir("/sys/class/vtconsole").into_iter().flatten().flatten() {
        let p = z.path();
        if konzola_obrazovky(citaj(p.join("name")).as_deref().unwrap_or(""))
            && citaj(p.join("bind")).as_deref() == Some("1")
        {
            if zapis(p.join("bind"), "0") {
                odpojene += 1;
            } else {
                viazana = true;
            }
        }
    }
    // pamäť obrazu načierno, len keď do nej konzola už nekreslí (inak to urobí otvorenie obrazu v grafickom režime)
    if !viazana {
        vymaz_fb_konzoly();
    }
    odpojene
}

/// **H236:** konzola, ktorá kreslí text do obrazovky (fbcon – meno „(M) frame buffer device“); nie „dummy device“.
fn konzola_obrazovky(meno: &str) -> bool {
    meno.contains("frame buffer")
}

/// **H236:** konzola jadra (`/dev/console` = posledné `console=`) je len sériová linka – parametre jadra bez
/// `console=tty<číslo>` na konci (karta zapísaná po H236: `quiet loglevel=1 … logo.nologo`, konzola len sériová).
/// Bez `console=` je konzolou tty0 (obrazovka).
fn konzola_len_seriova(cmdline: &str) -> bool {
    let Some(posledna) = cmdline.split_whitespace().filter_map(|x| x.strip_prefix("console=")).next_back()
    else {
        return false;
    };
    let meno = posledna.split(',').next().unwrap_or("");
    let vt = meno.strip_prefix("tty").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    !vt
}

/// **H236:** hneď po štarte PID 1 – čierna konzola ([`cierna_konzola`]); pri konzole len na sériovej linke (karta po
/// H236) idú výpisy KLÍČA na tty1 (neviditeľné, rýchle), nie na sériovú linku – 115 200 b/s by pri dávke riadkov
/// (štart, Domov) zápis zdržali. Jadro píše na sériovú linku ďalej; riadky KLÍČA sú aj v denníku jadra (`hlas`).
fn cierna_konzola_pri_starte(cmdline: &str) {
    CIERNA_KONZOLA.store(true, Ordering::Relaxed);
    let odpojene = cierna_konzola();
    let presmerovane = konzola_len_seriova(cmdline)
        && fs::OpenOptions::new().write(true).open("/dev/tty1").is_ok_and(|t| {
            let _ = std::io::stdout().flush();
            sys::presmeruj_vystup(&t).is_ok()
        });
    hlas(&format!(
        "konzola (H236): čierna – výpisy jadra len núdzové, odpojené konzoly obrazovky {odpojene}, kurzor vypnutý{}",
        if presmerovane { ", výpisy KLÍČA na tty1 (konzola jadra je len sériová)" } else { "" }
    ));
}

/// Konzola v grafickom režime: jadro do obrazovky nepíše.
fn graficka_konzola() -> Option<fs::File> {
    // H236: konzola fbdev, ktorá vznikla až s ovládačom grafiky (po štarte), sa odpojí tiež
    if CIERNA_KONZOLA.load(Ordering::Relaxed) {
        cierna_konzola();
    }
    let tty = fs::OpenOptions::new().read(true).write(true).open("/dev/tty1").ok();
    if let Some(t) = &tty
        && let Err(e) = sys::graficka_konzola(t)
    {
        hlas(&format!("obrazovka: grafický režim konzoly sa nepodaril: {e}"));
    }
    tty
}

pub(crate) fn format_kms(f: u32) -> FormatBodu {
    if f == kms::RGB565 {
        FormatBodu { bajtov: 2, r: (11, 5), g: (5, 6), b: (0, 5), a: (0, 0) }
    } else {
        FormatBodu { bajtov: 4, r: (16, 8), g: (8, 8), b: (0, 8), a: (24, 0) }
    }
}

/// **H378:** KLÍČ drží obrazovku štartu a po nej príde Domov – obrazovka KLÍČA sa otvára rovno v režime Domova
/// ([`kms::vyber_rezim_startu`]); Domov ju potom prevezme bez zmeny režimu. Nastavuje hlavná slučka (a štart pred
/// prvým otvorením obrazovky); vývojové krabičky po prvom Domove (tepelný pokus, meranie) chladne ako doteraz.
static REZIM_DOMOVA: AtomicBool = AtomicBool::new(false);

/// **H378:** obrázok, ktorý sa nakreslí do nového buffra KMS ešte pred jeho ukázaním (šírka, výška → plátno).
type ObrazPredUkazanim<'a> = &'a dyn Fn(usize, usize) -> Platno;

/// **H378:** plátno (0xRRGGBB) do pamäte buffra KMS vo formáte `f` (`riadok` bajtov na riadok) – celé, pred
/// ukázaním; pri inom rozmere len prekryv. Vráti počet zapísaných riadkov.
pub(crate) fn zapis_platno(p: &Platno, f: &FormatBodu, pamat: &mut [u8], riadok: usize) -> usize {
    let mut bajty = Vec::with_capacity(p.sirka * f.bajtov);
    let mut zapisane = 0;
    for y in 0..p.vyska {
        f.preved(&p.body[y * p.sirka..(y + 1) * p.sirka], &mut bajty);
        let n = bajty.len().min(riadok);
        let Some(ciel) = pamat.get_mut(y * riadok..y * riadok + n) else { break };
        ciel.copy_from_slice(&bajty[..n]);
        zapisane += 1;
    }
    zapisane
}

/// Nastaví režim a kreslenie podľa cieľa; skúša od najchladnejšieho, kým ovládač jadra niečo neprijme.
/// **H378:** `obraz` = obrázok (obrazovka štartu) do nového buffra ešte pred ukázaním – vráti aj jeho plátno.
fn nastav_kms(
    k: &mut kms::Kms,
    ciel: Ciel,
    ostre: bool,
    obraz: Option<ObrazPredUkazanim>,
) -> Option<((kms::Rezim, kms::Kreslenie), Option<Platno>)> {
    let rezimy = k.rezimy();
    let i = kms::vyber_rezim_startu(&rezimy, ciel, REZIM_DOMOVA.load(Ordering::Relaxed), k.rezim_crtc())?;
    let r = rezimy[i];
    // H445: obrazovka štartu pred Domovom v snímke rozhrania Domova (nie chladne 960 × 540 × 16 b – rozmazaná)
    for kr in kms::poradie_kreslenia(&r, ciel, ostre, obraz.is_some()) {
        let mut platno = None;
        let mut kresli = |pamat: &mut [u8], riadok: usize, w: u32, h: u32, f: u32| {
            if let Some(o) = obraz {
                let p = o(w as usize, h as usize);
                zapis_platno(&p, &format_kms(f), pamat, riadok);
                platno = Some(p);
            }
        };
        match k.nastav_s(i, kr, &mut kresli) {
            Ok(()) => return Some(((r, kr), platno)),
            Err(e) => hlas(&format!(
                "obraz: {} s kreslením {}×{} ({} b) ovládač neprijal: {e}",
                r.popis(),
                kr.sirka,
                kr.vyska,
                kr.bitov
            )),
        }
    }
    None
}

impl Displej {
    fn otvor() -> Option<Displej> {
        // H38: bez strážcu – po zatvorení karty jadro obnoví konzolu fbdev (inak by kreslenie do /dev/fb0 nebolo vidieť)
        pust_strazcu();
        let fb = fs::OpenOptions::new().read(true).write(true).open("/dev/fb0").ok()?;
        let v = sys::fb_vlastnosti(&fb).ok()?;
        let format = FormatBodu::z_jadra(&v)?;
        let (sirka, vyska) = (v[0] as usize, v[1] as usize);
        if sirka < 160 || vyska < 120 {
            return None;
        }
        let riadok_bajtov = citaj("/sys/class/graphics/fb0/stride")
            .and_then(|s| s.parse().ok())
            .unwrap_or(v[2] as u64 * format.bajtov as u64);
        let zaciatok = v[5] as u64 * riadok_bajtov + v[4] as u64 * format.bajtov as u64;
        let tty = graficka_konzola();
        hlas(&format!("obrazovka: {sirka}×{vyska}, {} bitov na bod", format.bajtov * 8));
        Some(Displej {
            vystup: Vystup::Fb(fb),
            sirka,
            vyska,
            riadok_bajtov,
            zaciatok,
            format,
            predosle: None,
            _tty: tty,
            kms_nastavenie: None,
        })
    }

    /// R158: vlastný ovládač obrazovky cez KMS (TV krabičky). `None` = ostane sa pri `/dev/fb0`.
    /// **H378:** `obraz` = obrazovka štartu nakreslená do nového buffra pred ukázaním (bez čierneho medzisnímku);
    /// riadok `START_OBRAZ krok=klic_kms` – režim pred a po, zmena režimu áno/nie, čas bez obrázka.
    fn otvor_kms(ciel: Ciel, ostre: bool, obraz: Option<ObrazPredUkazanim>) -> Option<Displej> {
        let mut k = match kms::Kms::otvor() {
            Ok(k) => k,
            Err(e) => {
                hlas(&format!("obraz: vlastný ovládač KMS nie je k dispozícii ({e}) – obyčajná obrazovka"));
                return None;
            }
        };
        let pred = k.rezim_jadra();
        let t = Instant::now();
        let (nastavenie, platno) = nastav_kms(&mut k, ciel, ostre, obraz)?;
        if obraz.is_some() {
            hlas(&crate::start_obraz::riadok_obrazu(
                "klic_kms",
                pred.as_ref(),
                &nastavenie.0,
                k.posledne_nastavenie(),
                Some(nastavenie.1),
                platno.is_some(),
                t.elapsed(),
            ));
        }
        // H38: strážca karty (odovzdanie obrazovky Domovu a prehrávaču bez textu konzoly) a čierna pamäť fbdev; H459:
        // obraz už ukazuje vlastný buffer (KMS) – logo v pamäti fbdev sa smie zmazať
        LOGO_NA_FB.store(false, Ordering::Relaxed);
        drz_strazcu(&k);
        let tty = graficka_konzola();
        vymaz_fb_konzoly();
        let mut d = Displej {
            vystup: Vystup::Kms(Box::new(k)),
            sirka: 0,
            vyska: 0,
            riadok_bajtov: 0,
            zaciatok: 0,
            format: format_kms(kms::XRGB8888),
            predosle: None,
            _tty: tty,
            kms_nastavenie: None,
        };
        d.prevezmi_kms(nastavenie);
        // H378: obrázok je v buffri celý – ďalšie kreslenie zapíše len zmenené riadky (pás priebehu)
        if platno.is_some() {
            d.predosle = platno;
        }
        Some(d)
    }

    /// **H378:** zatvorí obrazovku a obraz (obrazovku štartu) nechá na televízore, kým ho Domov nevymení svojím
    /// (CLOSEFB). `false` = nedá sa – zatvorí sa ako doteraz (čierna bez zmeny režimu). Riadok `START_OBRAZ`.
    fn zatvor_s_obrazom(self) -> bool {
        let Displej { vystup, .. } = self;
        let vysledok = match vystup {
            Vystup::Kms(k) => k.zatvor_s_obrazom().map_err(|e| e.to_string()),
            Vystup::Fb(_) => Err("obyčajná obrazovka fbdev".into()),
        };
        hlas(&match &vysledok {
            Ok(()) => "START_OBRAZ krok=odovzdanie_domovu obraz_ostava=ano cierna=nie – obrazovka štartu ostáva, kým Domov neukáže svoj obraz (H378)".to_string(),
            Err(e) => format!("START_OBRAZ krok=odovzdanie_domovu obraz_ostava=nie cierna=ano – {e} (H378)"),
        });
        vysledok.is_ok()
    }

    fn prevezmi_kms(&mut self, nastavenie: (kms::Rezim, kms::Kreslenie)) {
        let Vystup::Kms(k) = &mut self.vystup else { return };
        let Some((_, riadok, w, h, f)) = k.pamat() else { return };
        self.sirka = w as usize;
        self.vyska = h as usize;
        self.riadok_bajtov = riadok as u64;
        self.zaciatok = 0;
        self.format = format_kms(f);
        self.predosle = None;
        let (r, kr) = nastavenie;
        let video = if k.video.is_some() { "áno" } else { "nie" };
        if k.stav == StavObrazu::Zapnuty {
            CITANIE_OBRAZU.store(kr.citanie_mb_s(r.obnova).round() as u32, Ordering::Relaxed);
        }
        // H66: či sa režim menil (televízor sa znova synchronizuje) – po Domove v rovnakom režime nie
        let modeset = k.posledne_nastavenie().map(|n| format!(" · {}", n.popis())).unwrap_or_default();
        hlas(&format!(
            "obraz: vlastný ovládač KMS – {}, kreslí {}×{} v {} bitoch{}, z pamäte {:.0} MB/s (pôvodne 1080p60 32 b: 498 MB/s); rovina videa NV12: {video}{modeset}",
            r.popis(),
            kr.sirka,
            kr.vyska,
            kr.bitov,
            if kr.sirka < r.sirka as u32 { " (zväčšuje obvod obrazu)" } else { "" },
            kr.citanie_mb_s(r.obnova)
        ));
        self.kms_nastavenie = Some(nastavenie);
    }

    /// R160: iný cieľ obrazu (fáza tepelného pokusu) bez znovuotvorenia karty.
    fn prestav(&mut self, ciel: Ciel, ostre: bool) -> bool {
        let Vystup::Kms(k) = &mut self.vystup else { return false };
        match nastav_kms(k, ciel, ostre, None) {
            Some((n, _)) => {
                self.prevezmi_kms(n);
                true
            }
            None => false,
        }
    }

    fn je_kms(&self) -> bool {
        matches!(self.vystup, Vystup::Kms(_))
    }

    /// Takt bodov režimu (kHz) – R185 (nad 340 MHz televízor čaká zakódovaný signál).
    fn takt_khz(&self) -> u32 {
        self.kms_nastavenie.as_ref().map_or(148_500, |(r, _)| r.takt_khz)
    }

    fn stav_obrazu(&self) -> StavObrazu {
        match &self.vystup {
            Vystup::Kms(k) => k.stav,
            Vystup::Fb(_) => StavObrazu::Zapnuty,
        }
    }

    fn nastav_stav_obrazu(&mut self, stav: StavObrazu) {
        let Vystup::Kms(k) = &mut self.vystup else { return };
        let pred = k.stav;
        let citanie = match stav {
            StavObrazu::Zapnuty => {
                self.kms_nastavenie.as_ref().map(|(r, kr)| kr.citanie_mb_s(r.obnova).round() as u32)
            }
            _ => Some(0),
        };
        let Vystup::Kms(k) = &mut self.vystup else { return };
        match k.stav_obrazu(stav) {
            Ok(()) if pred != stav => {
                if let Some(c) = citanie {
                    CITANIE_OBRAZU.store(c, Ordering::Relaxed);
                }
                hlas(&format!(
                    "obraz: {}",
                    match stav {
                        StavObrazu::Zapnuty => "zapnutý",
                        StavObrazu::Cierny if k.cierny_cez_buffer() =>
                            "čierny (malý čierny obraz zväčšený 5× – ovládač nedovolil vypnúť rovinu)",
                        StavObrazu::Cierny => "čierny – z pamäte sa nečíta nič, signál HDMI beží",
                        StavObrazu::Vypnuty => "vypnutý – stojí kódovač obrazu aj vysielač HDMI",
                    }
                ))
            }
            Ok(()) => {}
            Err(e) => hlas(&format!("obraz: zmena stavu sa nepodarila: {e}")),
        }
    }

    /// Zväčšuje obvod obrazu obraz (rovina menšia ako režim) – R175.
    fn zvacsuje(&self, stav: StavObrazu) -> bool {
        match (&self.vystup, &self.kms_nastavenie) {
            (Vystup::Kms(k), _) if stav == StavObrazu::Cierny => k.cierny_cez_buffer(),
            (_, Some((r, kr))) => stav == StavObrazu::Zapnuty && kr.sirka < r.sirka as u32,
            _ => false,
        }
    }

    /// Popis pre riadok Chlad a záznam.
    fn popis(&self) -> String {
        match &self.kms_nastavenie {
            Some((r, k)) if k.sirka < r.sirka as u32 => {
                format!("obraz {} · {} b · kreslí {}×{}", r.popis(), k.bitov, k.sirka, k.vyska)
            }
            Some((r, k)) => format!("obraz {} · {} b", r.popis(), k.bitov),
            None => format!("obraz {}×{} (obyčajná obrazovka)", self.sirka, self.vyska),
        }
    }

    fn zapis(&mut self, posun: u64, bajty: &[u8]) -> bool {
        match &mut self.vystup {
            Vystup::Fb(f) => f.write_at(bajty, posun).is_ok(),
            Vystup::Kms(k) => match k.pamat() {
                Some((pamat, ..)) => {
                    let od = posun as usize;
                    match pamat.get_mut(od..od + bajty.len()) {
                        Some(ciel) => {
                            ciel.copy_from_slice(bajty);
                            true
                        }
                        None => false,
                    }
                }
                None => false,
            },
        }
    }

    /// Zapíše plátno; vráti počet zapísaných riadkov.
    fn ukaz(&mut self, p: Platno) -> usize {
        let mut bajty = Vec::with_capacity(self.sirka * self.format.bajtov);
        let mut zapisane = 0;
        for y in 0..self.vyska {
            let riadok = &p.body[y * self.sirka..(y + 1) * self.sirka];
            if self.predosle.as_ref().is_some_and(|q| &q.body[y * self.sirka..(y + 1) * self.sirka] == riadok)
            {
                continue;
            }
            self.format.preved(riadok, &mut bajty);
            let posun = self.zaciatok + y as u64 * self.riadok_bajtov;
            if self.zapis(posun, &bajty) {
                zapisane += 1;
            }
        }
        self.predosle = Some(p);
        zapisane
    }

    /// Zapíše na obrazovku len obdĺžnik z posledného plátna (R109 – hodiny).
    fn ukaz_obdlznik(&mut self, x: usize, y: usize, w: usize, v: usize) {
        let Some(p) = self.predosle.take() else { return };
        if x < self.sirka {
            let mut bajty = Vec::with_capacity(w * self.format.bajtov);
            for yy in y..(y + v).min(self.vyska) {
                let od = yy * self.sirka + x;
                let riadok = &p.body[od..od + w.min(self.sirka - x)];
                self.format.preved(riadok, &mut bajty);
                let posun = self.zaciatok + yy as u64 * self.riadok_bajtov + (x * self.format.bajtov) as u64;
                self.zapis(posun, &bajty);
            }
        }
        self.predosle = Some(p);
    }
}

/// Takt obvodu obrazu VPU cez vlastný ovládač jadra `sklenik-vpu` (R166).
struct TaktVpu {
    cesta: PathBuf,
    teraz: Option<u32>,
    /// **14. 12.:** kedy hlavná slučka zistila, že takt zvýšil prehrávač sám ([`TaktVpu::zosuladi`]).
    zvyseny_prehravacom: Option<Instant>,
}

impl TaktVpu {
    /// **14. 12.:** po zvýšení prehrávačom sa takt toľko času neznižuje – film sa ešte len spúšťa a Domov o ňom
    /// nevie (13. 12. 20:00:09 na 02: prehrávač 666 → hlavná slučka 333 → o sekundu znova 666).
    const OCHRANA_PO_ZVYSENI: Duration = Duration::from_secs(10);

    fn otvor() -> Option<TaktVpu> {
        let cesta = PathBuf::from("/sys/bus/platform/devices/sklenik-vpu/takt_mhz");
        let teraz = citaj(&cesta)?.parse().ok();
        Some(TaktVpu { cesta, teraz, zvyseny_prehravacom: None })
    }

    /// **H260:** prehrávač zvýšil takt na plný sám (pred filmom) – pamätaný takt podľa skutočného.
    fn zosuladi(&mut self) {
        let skutocny: Option<u32> = citaj(&self.cesta).and_then(|v| v.parse().ok());
        if skutocny.is_some_and(|s| s >= chlad::VPU_PLNY) && self.teraz.is_some_and(|t| t < chlad::VPU_PLNY) {
            self.teraz = Some(chlad::VPU_PLNY);
            self.zvyseny_prehravacom = Some(Instant::now());
        }
    }

    /// **14. 12.:** smie hlavná slučka takt znížiť? Nie počas [`TaktVpu::OCHRANA_PO_ZVYSENI`] po zvýšení
    /// prehrávačom.
    fn smie_znizit(&self) -> bool {
        Self::smie_znizit_po(self.zvyseny_prehravacom.map(|t| t.elapsed()))
    }

    fn smie_znizit_po(od_zvysenia: Option<Duration>) -> bool {
        od_zvysenia.is_none_or(|d| d >= Self::OCHRANA_PO_ZVYSENI)
    }

    /// Nastaví takt; vráti `true`, ak sa zmenil. H260: riadok `TAKT_VPU mhz=… pred=… dovod=…` (aj zberaču).
    fn nastav(&mut self, mhz: u32, dovod: &str) -> bool {
        if self.teraz == Some(mhz) {
            return false;
        }
        match fs::write(&self.cesta, mhz.to_string()) {
            Ok(()) => {
                let skutocny = citaj(&self.cesta).and_then(|v| v.parse().ok());
                hlas_aj_zberacu(&format!(
                    "{} skutocny={}",
                    crate::takt_obrazu::riadok(mhz, self.teraz, dovod),
                    skutocny.map_or("?".into(), |t: u32| t.to_string())
                ));
                // pamätá sa želaný takt (skutočný sa líši zaokrúhlením deliteľa)
                self.teraz = Some(mhz);
                true
            }
            Err(e) => {
                hlas(&format!("takt VPU: {mhz} MHz sa nepodaril: {e}"));
                self.teraz = Some(mhz);
                false
            }
        }
    }
}

/// **H260:** stav rovín z `debugfs` pre takt VPU – číta sa najviac raz za [`StavRovinVpu::PLATI`], pri zmene
/// (stav obrazu, šetrič, film) hneď (návrat zo šetriča nesmie znížiť takt podľa stavu spred šetriča).
#[derive(Default)]
struct StavRovinVpu {
    posledne: Option<(Instant, KlucRovinVpu, Option<crate::takt_obrazu::StavObrazovky>)>,
}

/// H260: kedy treba stav rovín prečítať hneď – (stav obrazu, šetrič, film).
type KlucRovinVpu = (StavObrazu, bool, bool);

impl StavRovinVpu {
    const PLATI: Duration = Duration::from_secs(5);

    fn citaj(&mut self, kluc: KlucRovinVpu) -> Option<crate::takt_obrazu::StavObrazovky> {
        match &self.posledne {
            Some((kedy, k, s)) if *k == kluc && kedy.elapsed() < Self::PLATI => s.clone(),
            _ => {
                let s = crate::takt_obrazu::citaj();
                self.posledne = Some((Instant::now(), kluc, s.clone()));
                s
            }
        }
    }
}

/// Merané takty čipu Amlogic (merač taktov v čipe, debugfs): VPU, PLL pamäte DDR, bod HDMI.
fn takty_merane() -> Option<String> {
    let d = Path::new("/sys/kernel/debug/meson-clk-msr/clks");
    let mhz = |n: &str| citaj(d.join(n)).and_then(|v| v.parse::<f64>().ok()).map(|hz| hz / 1e6);
    let casti: Vec<String> =
        [("VPU", "vpu"), ("PLL pamäte DDR", "ddr_dpll_pt"), ("bod HDMI", "hdmi_tx_pixel")]
            .iter()
            .filter_map(|(popis, n)| mhz(n).map(|v| format!("{popis} {v:.0} MHz")))
            .collect();
    (!casti.is_empty()).then(|| casti.join(" · "))
}

/// H133: takty zmerané meračom v čipe Amlogic (debugfs) počas filmu – procesor (`sys_cpu_div16` × 16), dekodéry
/// VDEC a HEVC, GPU, VPU a pamäť; čo čip nemá, vynechá. Do `FILM_CHLAD merane_mhz=` raz za minútu – ukáže, či
/// dekodér beží na plnom takte aj v pauze a čo okrem procesora hreje (02 X96 8. 12.: 1000 MHz a 1 jadro, aj tak 70 °C).
/// Súbor merača má tvar `<Hz>\t+/-<presnosť>Hz` – berie sa prvé číslo.
fn takty_filmu() -> Option<String> {
    let d = Path::new("/sys/kernel/debug/meson-clk-msr/clks");
    let casti: Vec<String> = [
        ("cpu", "sys_cpu_div16", 16.0),
        ("vdec", "vdec", 1.0),
        ("hevcf", "hevcf", 1.0),
        ("hevcb", "hevcb", 1.0),
        ("mali", "mali", 1.0),
        ("vpu", "vpu", 1.0),
        ("ddr", "ddr_dpll_pt", 1.0),
    ]
    .iter()
    .filter_map(|(kluc, meno, nasobok)| {
        let hz: f64 = citaj(d.join(meno))?.split_whitespace().next()?.parse().ok()?;
        Some(format!("{kluc}:{:.0}", hz * nasobok / 1e6))
    })
    .collect();
    (!casti.is_empty()).then(|| casti.join(","))
}

fn rychlost_siete(mbs: u32) -> String {
    if mbs >= 1000 { "1 Gb/s".into() } else { format!("{mbs} Mb/s") }
}

/// R165: dekodér videa vo vlastnom vlákne – zoznam formátov a (s nastavením `video=ano`) skúška vlastnými
/// tokmi H.264 a HEVC s presne známym obrazom. Každý krok sa hneď oznámi (keby dekodér zamrzol, v denníku
/// ostane, pri ktorom formáte).
/// Poistka skúšky videa na karte: vznikne pred skúškou, zmizne po nej. Ak ju KLÍČ pri štarte nájde, predošlá
/// skúška nedobehla (krabička zamrzla alebo sa reštartovala) – skúška sa vynechá, aby sa štart nezacyklil.
#[cfg(target_pointer_width = "64")]
const POISTKA_VIDEA: &str = "VIDEO-BEZI.TXT";
/// A13: skutočné toky H.264 z x264 a odtlačky ich snímok z CI (`<meno>.h264` + `<meno>.odtlacky`) – priečinok medzi
/// skúšobnými médiami (A18: v pamäti alebo kópie z 2. oddielu karty, [`crate::media::priecinok`]).
#[cfg(target_pointer_width = "64")]
const TOKY_H264: &str = "h264";

/// R244: tepelný pokus (9 fáz po 15 min, 2 h 15 min) robí karta sama len vtedy, keď ho táto verzia potrebuje
/// (zmena chladu, ovládačov obrazu alebo periférií) – inak **rýchla skúška**: video, zvuk, HEVC a záverečný záznam
/// hneď po nich (3–15 min). Vlastník 27. 11. 2026: „na aký čas sa dá skrátiť to testovanie“. Funkčné skúšky
/// dobehnú do ~2,5 min po štarte (Odroid C4 27. 11.: video 21–86 s, HEVC 91–134 s); pokus ich len predlžoval
/// na 2 h 20 min. Zapína ho relácia A pre kartu, ktorá meria teplo; vlastník kedykoľvek riadkom `pokus=ano`.
const TEPELNY_POKUS_KARTY: bool = false;

/// **H331:** tok x264 s rozbehovou snímkou pred prvým IDR na hardvérovom dekodéri – bod po bode proti vlastnému
/// dekodéru B na tom istom (upravenom) toku. Riadok `H.264 x264 <meno> s rozbehovou snímkou (H331): …`.
#[cfg(target_pointer_width = "64")]
fn x264_s_rozbehom(dekoder: &str, meno: &str, jednotky: &[Vec<u8>], snimok: usize, pridaj: &dyn Fn(String)) {
    use crate::rebrik_h264::{Stupen, Zdroj, uprav};
    use crate::{v4l2, video};
    let stupen = Stupen { cislo: "-", nastroj: "x264+rozbeh", zdroj: Zdroj::X264 };
    let vysledok = uprav(&stupen, jednotky.to_vec()).and_then(|j| {
        let sw = video::h264_sw_obrazy(&j.concat())?;
        if sw.len() != snimok + 1 {
            return Err(format!("B dekódoval {} snímok, čakaných {}", sw.len(), snimok + 1));
        }
        v4l2::skus(dekoder, v4l2::H264, &j, &sw, Duration::from_secs(30), true)
            .map(|v| v.popis(sw.len()))
            .map_err(|e| e.to_string())
    });
    match vysledok {
        Ok(popis) => pridaj(format!("H.264 x264 {meno} s rozbehovou snímkou (H331): {popis}")),
        Err(e) => pridaj(format!("H.264 x264 {meno} s rozbehovou snímkou (H331): chyba – {e}")),
    }
}

/// **H323:** kalibrácia taktu VDEC_1 – tok x264 1920 × 1080 naplno pri každom takte ([`crate::kalibracia_vdec1`]).
#[cfg(target_pointer_width = "64")]
fn kalibracia_vdec1(
    dekoder: &str,
    priecinok: Option<&Path>,
    pridaj: &dyn Fn(String),
    prerusena: &dyn Fn() -> bool,
) {
    use crate::kalibracia_vdec1 as kal;
    let Some(data) = priecinok.and_then(|p| fs::read(p.join("x264_1920x1080.h264")).ok()) else {
        pridaj(format!(
            "KALIBRACIA_VDEC1 stav=vynechane dovod={} (H323)",
            crate::media::NESTIAHNUTE.replace(' ', "_")
        ));
        return;
    };
    let jednotky = crate::video::jednotky_h264(&data);
    // rozmer a počet snímok z vlastného dekodéra B (tok je malý – 24 snímok)
    let Ok(obrazy) = crate::video::h264_sw_obrazy(&data) else {
        pridaj("KALIBRACIA_VDEC1 stav=vynechane dovod=tok_sa_nedá_dekódovať (H323)".into());
        return;
    };
    let Some(rozmer) = obrazy.first().map(|o| (o.sirka, o.vyska)) else { return };
    let snimok = obrazy.len();
    drop(obrazy);
    for mhz in kal::TAKTY_MHZ {
        if prerusena() {
            break;
        }
        let parameter = if mhz == crate::takt_dekodera::PLNY_MHZ { 0 } else { mhz };
        if crate::takt_dekodera::zapis_parameter(parameter).is_err() {
            pridaj(kal::riadok(
                mhz,
                None,
                0,
                snimok * kal::KOL,
                None,
                (None, None),
                Some("parameter sa nedal zapísať"),
            ));
            continue;
        }
        let mut jadro = kmsg_od_konca();
        let pred = crate::hevc_meranie::teplota();
        let (vydanych, poslanych, vykon, chyba) = kal::zmeraj(dekoder, mhz, &jednotky, rozmer, snimok);
        let po = crate::hevc_meranie::teplota();
        let takt = kal::takt_z_jadra(&jadro.as_mut().map(kmsg_nove).unwrap_or_default());
        pridaj(kal::riadok(mhz, takt, vydanych, poslanych, vykon, (pred, po), chyba.as_deref()));
    }
    // vždy späť na 666 MHz (aj po prerušení) – film si takt pred spustením dekodéra nastaví sám
    let _ = crate::takt_dekodera::zapis_parameter(0);
}

fn spusti_skusku_videa(
    skusat: bool,
    spustaci: Option<String>,
    riadky: Arc<Mutex<Vec<String>>>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let pridaj = |r: String| {
            hlas(&format!("video: {r}"));
            {
                let mut v = crate::posledna_sanca::zamkni(&riadky);
                v.push(r);
            }
        };
        #[cfg(target_pointer_width = "64")]
        {
            use crate::{v4l2, video};
            let Some(d) = v4l2::najdi() else {
                pridaj("hardvérový dekodér nenájdený".into());
                return;
            };
            pridaj(format!("dekodér {}", d.popis()));
            if !skusat {
                pridaj("skúška vlastnými tokmi vypnutá (zapne ju riadok video=ano v SKLENIK.TXT)".into());
                return;
            }
            let nosic = zaznam::nosic_spustaciho(spustaci.as_deref());
            match nosic.as_ref().map(|n| {
                zaznam::poistka(
                    n,
                    POISTKA_VIDEA,
                    zaznam::Poistka::Vytvor(
                        "Skúška dekodéra videa práve beží. Ak tento súbor zostal na karte, skúška nedobehla\r\n\
                         (krabička zamrzla alebo sa reštartovala) a KLÍČ ju pri ďalšom štarte vynechá.\r\n\
                         Znova ju zapneš zmazaním tohto súboru.\r\n",
                    ),
                )
            }) {
                Some(Ok(true)) => {
                    pridaj(format!(
                        "predošlá skúška NEDOBEHLA (zamrznutie alebo reštart) – skúška vynechaná; znova ju zapne \
                         zmazanie MERANIA/{POISTKA_VIDEA} na karte"
                    ));
                    return;
                }
                Some(Ok(false)) => {}
                Some(Err(e)) => pridaj(format!("poistka na karte sa nezapísala ({e}) – skúška beží bez nej")),
                None => pridaj("karta s FAT nenájdená – skúška beží bez poistky".into()),
            }
            // H67: kláves počas merania pri nečinnosti (krabička s Domovom) – ďalšie toky až pri ďalšej nečinnosti;
            // poistka sa zmaže (skúška nezamrzla)
            let prerusena = crate::odklad_merania::prerusene;
            // 320×240 a 720×576 (šírka nie je násobkom 32 – overí aj zarovnanie riadkov NV12)
            for (sirka, vyska) in [(320, 240), (720, 576)] {
                if prerusena() {
                    break;
                }
                let snimky: Vec<video::Obraz> = (0..8).map(|n| video::vzor(sirka, vyska, n)).collect();
                // R202: H.264 aj bez PCM (Intra 16×16 s DC) – hlavné jadro I_PCM nevie, overí sa bežná cesta
                let (dc_toky, dc_cakane) = video::h264_dc(sirka, vyska, 8);
                // R249 zodpovedané 27. 11. (X96 aj Odroid): SPS zvlášť nepomohol, tá istá snímka 2× → 1. kópia zlá,
                // 2. presná. R255 (návrh A, B súhlasí): (a) 1. obraz celý PCM, ďalšie DC; (b) 1. rad MB v PCM.
                let vsetky: Vec<usize> = (0..8).collect();
                let (dc_pcm1_toky, dc_pcm1_cakane) =
                    video::h264_dc_pcm(sirka, vyska, &vsetky, false, &|p, _| p == 0);
                let (dc_rad_toky, dc_rad_cakane) =
                    video::h264_dc_pcm(sirka, vyska, &vsetky, false, &|_, r| r == 0);
                for (f, meno, toky, cakane, druh) in [
                    // R242: filter vypnutý – dekodér SM1 kazí spodné 4 riadky každého radu makroblokov (dôkaz chyby)
                    (
                        v4l2::H264,
                        "H.264 bez filtra",
                        video::h264_pcm(&snimky),
                        &snimky,
                        "bloky PCM, odblokovanie vypnuté",
                    ),
                    // R239: len príznak filtra iný – pri PCM filter nič nemení (FFmpeg: bitovo zhodné);
                    // Odroid 27. 11.: všetky dekódované snímky presne – chyba H.264 bola len vypnutý filter
                    (
                        v4l2::H264,
                        "H.264",
                        video::h264_pcm_odblokovanie(&snimky, true),
                        &snimky,
                        "bloky PCM, odblokovanie zapnuté – pri PCM nič nezmení",
                    ),
                    // R242: to isté s jednotkou NAL „koniec toku“ – vydá dekodér aj posledné 2 snímky?
                    (
                        v4l2::H264,
                        "H.264 s koncom toku",
                        video::s_koncom_toku(video::h264_pcm_odblokovanie(&snimky, true)),
                        &snimky,
                        "bloky PCM, odblokovanie zapnuté, NAL koniec toku",
                    ),
                    // H310 (pruhy a kocky filmu H.264 1080p 16. a 17. 12.): 4 rezy po radoch makroblokov – filter aj cez
                    // hranu rezu (idc 0) a bez nej (idc 2); pri PCM filter nič nezmení, výstup musí byť presne vzor
                    (
                        v4l2::H264,
                        "H.264 4 rezy",
                        video::h264_pcm_rezy(&snimky, 0, 4),
                        &snimky,
                        "bloky PCM, 4 rezy, odblokovanie aj cez hrany rezov (idc 0)",
                    ),
                    (
                        v4l2::H264,
                        "H.264 4 rezy idc 2",
                        video::h264_pcm_rezy(&snimky, 2, 4),
                        &snimky,
                        "bloky PCM, 4 rezy, odblokovanie bez hrán rezov (idc 2)",
                    ),
                    (v4l2::H264, "H.264 bez PCM", dc_toky, &dc_cakane, "Intra 16×16 s DC, filter bez účinku"),
                    (
                        v4l2::H264,
                        "H.264 DC, 1. obraz PCM",
                        dc_pcm1_toky,
                        &dc_pcm1_cakane,
                        "1. obraz celý I_PCM, ďalšie Intra 16×16 s DC (R255a)",
                    ),
                    (
                        v4l2::H264,
                        "H.264 DC, 1. rad MB PCM",
                        dc_rad_toky,
                        &dc_rad_cakane,
                        "horný rad makroblokov I_PCM, ostatné Intra 16×16 s DC (R255b)",
                    ),
                    (v4l2::HEVC, "HEVC", video::hevc_pcm(&snimky), &snimky, "bloky PCM"),
                ] {
                    if !d.vie(f) {
                        if sirka == 320 {
                            pridaj(format!("{meno}: dekodér tento formát nepozná"));
                        }
                        continue;
                    }
                    if prerusena() {
                        break;
                    }
                    pridaj(format!(
                        "{meno} {sirka}×{vyska}: skúška – {} snímok ({druh}, presne známy obraz)",
                        cakane.len()
                    ));
                    let mut jadro = kmsg_od_konca();
                    // R225: pri H.264 aj ladiace hlásenia ovládača (časové značky, posuny v toku, DPB, orezanie,
                    // chyby dekódovania) – len počas skúšky
                    let ladenie = f == v4l2::H264 && ladenie_vdec(true);
                    // R246: H.264 s výstupmi až po zmene zdroja, HEVC zatiaľ po starom (B mení koniec toku)
                    match v4l2::skus(&d.cesta, f, &toky, cakane, Duration::from_secs(10), f != v4l2::HEVC) {
                        Ok(v) => pridaj(format!("{meno} {sirka}×{vyska}: {}", v.popis(cakane.len()))),
                        Err(e) => pridaj(format!("{meno} {sirka}×{vyska}: chyba – {e}")),
                    }
                    if ladenie {
                        ladenie_vdec(false);
                    }
                    let nove = jadro.as_mut().map(kmsg_nove).unwrap_or_default();
                    let vynechane = nove.len().saturating_sub(40);
                    for r in nove.into_iter().take(40) {
                        pridaj(format!("  jadro: {r}"));
                    }
                    if vynechane > 0 {
                        pridaj(format!("  jadro: … a ďalších {vynechane} hlásení"));
                    }
                }
            }
            // H323 (posudok H320, časť 4): „rebrík“ jednosnímkových tokov H.264 – každý stupeň pridá jeden nástroj
            // dekodéra (PCM → predikcia → CAVLC → filter → CABAC → 8 × 8 → P a B), hardvér bod po bode proti B
            if d.vie(v4l2::H264) && !prerusena() {
                let h264 = crate::media::priecinok(TOKY_H264);
                crate::rebrik_h264::spusti(&d.cesta, h264.cesta.as_deref(), &pridaj, &prerusena);
            }
            // A13 (žiadosť B, #20): skutočné toky x264 (High, B-snímky, CABAC, odblokovanie) – každá snímka proti
            // odtlačku z dekódovania nezávislým dekodérom v CI; ukáže prvú chybnú snímku a rady makroblokov s rozdielom
            if d.vie(v4l2::H264) && !prerusena() {
                // A18: toky z pamäti (starší balík) alebo overené kópie z 2. oddielu karty; chýbajúce sa vynechajú
                let h264 = crate::media::priecinok(TOKY_H264);
                if let Some(t) = h264.popis_vynechanych() {
                    pridaj(format!("H.264 x264: {t}"));
                }
                for (tok, odt) in h264.cesta.as_deref().map(video::toky_x264).unwrap_or_default() {
                    if prerusena() {
                        break;
                    }
                    let meno = tok.file_stem().map(|m| m.to_string_lossy().to_string()).unwrap_or_default();
                    // H323: toky rebríka majú vlastnú skúšku vyššie
                    if crate::rebrik_h264::je_tok_rebrika(&meno) {
                        continue;
                    }
                    let (Ok(data), Some(cakane)) = (
                        fs::read(&tok),
                        fs::read_to_string(&odt).ok().and_then(|t| video::OdtlackyToku::z_textu(&t)),
                    ) else {
                        pridaj(format!("H.264 x264 {meno}: súbor toku alebo odtlačkov sa nedá prečítať"));
                        continue;
                    };
                    let jednotky = video::jednotky_h264(&data);
                    pridaj(format!(
                        "H.264 x264 {meno} {}×{}: skúška – {} snímok, {} prístupových jednotiek ({} B), odtlačky \
                         snímok z FFmpeg",
                        cakane.sirka,
                        cakane.vyska,
                        cakane.snimky.len(),
                        jednotky.len(),
                        data.len()
                    ));
                    let mut jadro = kmsg_od_konca();
                    let ladenie = ladenie_vdec(true);
                    match v4l2::skus_s(
                        &d.cesta,
                        v4l2::H264,
                        &jednotky,
                        &cakane,
                        Duration::from_secs(30),
                        true,
                    ) {
                        Ok(v) => pridaj(format!("H.264 x264 {meno}: {}", v.popis(cakane.snimky.len()))),
                        Err(e) => pridaj(format!("H.264 x264 {meno}: chyba – {e}")),
                    }
                    if ladenie {
                        ladenie_vdec(false);
                    }
                    let nove = jadro.as_mut().map(kmsg_nove).unwrap_or_default();
                    let vynechane = nove.len().saturating_sub(20);
                    for r in nove.into_iter().take(20) {
                        pridaj(format!("  jadro: {r}"));
                    }
                    if vynechane > 0 {
                        pridaj(format!("  jadro: … a ďalších {vynechane} hlásení"));
                    }
                    // H310: čakané snímky bod po bode z vlastného dekodéra B (v CI bitovo zhodný s FFmpeg – B sa tu
                    // overí aj proti odtlačkom FFmpeg) – ktoré riadky makroblokov hardvér mení, o koľko a či chyba
                    // rastie zo snímky na snímku cez referencie (pruhy a kocky filmu H.264 1080p 16. a 17. 12.)
                    if !prerusena() {
                        match video::h264_sw_obrazy(&data) {
                            Ok(sw) => {
                                let zhoda = sw
                                    .iter()
                                    .enumerate()
                                    .filter(|(i, o)| cakane.porovnaj_snimku(*i, &o.y, &o.cb, &o.cr, false).0)
                                    .count();
                                pridaj(format!(
                                    "H.264 x264 {meno} bod po bode: vlastný dekodér B = FFmpeg {zhoda}/{} snímok \
                                     (čakaný obraz pre hardvér)",
                                    cakane.snimky.len()
                                ));
                                if zhoda == cakane.snimky.len() && zhoda == sw.len() {
                                    match v4l2::skus(
                                        &d.cesta,
                                        v4l2::H264,
                                        &jednotky,
                                        &sw,
                                        Duration::from_secs(30),
                                        true,
                                    ) {
                                        Ok(v) => pridaj(format!(
                                            "H.264 x264 {meno} bod po bode: {}",
                                            v.popis(sw.len())
                                        )),
                                        Err(e) => {
                                            pridaj(format!("H.264 x264 {meno} bod po bode: chyba – {e}"))
                                        }
                                    }
                                    // hlásenia jadra bez ladenia (napr. „decoder error(s) happened“)
                                    for r in
                                        jadro.as_mut().map(kmsg_nove).unwrap_or_default().into_iter().take(10)
                                    {
                                        pridaj(format!("  jadro: {r}"));
                                    }
                                    // H331: ten istý tok s rozbehovou snímkou pred prvým IDR (SM1: prvý obraz po spustení
                                    // dekodéra má zlý jas – R249, R255 – a tok s jediným IDR je potom zlý celý); čakané:
                                    // rozbehová snímka (čierna) a za ňou všetky snímky bod po bode presne
                                    if !prerusena() {
                                        x264_s_rozbehom(&d.cesta, &meno, &jednotky, sw.len(), &pridaj);
                                    }
                                }
                            }
                            Err(e) => {
                                pridaj(format!("H.264 x264 {meno} bod po bode: B tok nedekódoval – {e}"))
                            }
                        }
                    }
                }
                // H323 (posudok H320, opatrenie 3): výkon VDEC_1 pri 250 až 666 MHz na tom istom toku – len meranie,
                // takt filmu sa nemení; parameter jadra sa vždy vráti na 0 (666 MHz)
                if d.ovladac == "meson-vdec" && crate::takt_dekodera::parameter_je() && !prerusena() {
                    kalibracia_vdec1(&d.cesta, h264.cesta.as_deref(), &pridaj, &prerusena);
                }
                crate::media::uvolni(TOKY_H264);
            }
            // R237 (pokusné zápisy do registrov VDEC_1) vyvrátené 27. 11. na Odroide: hodiny podblokov, GCLK_EN ani
            // MDEC_PIC_DC_MUX_CTRL chybu nezmenili. Parameter jadra sklenik_zapisy ostáva na ďalšie pokusy.
            // R177: HEVC so skupinami snímok – P-snímky kopírujú predošlú snímku cez referenciu (RPS, zoznam L0,
            // kompenzácia pohybu, vektory, správa snímok); časovanie 25 snímok/s – dekodér znižuje takt
            if d.vie(v4l2::HEVC) && !prerusena() {
                let obrazy: Vec<video::Obraz> = (0..96).map(|n| video::vzor(320, 240, n)).collect();
                let (toky, cakane) = video::hevc_gop(&obrazy, 8, Some(25));
                pridaj(format!(
                    "HEVC skupiny 320×240: skúška – {} snímok (každá 8. IDR s PCM, ostatné P cez referenciu)",
                    cakane.len()
                ));
                let mut jadro = kmsg_od_konca();
                match v4l2::skus(&d.cesta, v4l2::HEVC, &toky, &cakane, Duration::from_secs(20), false) {
                    Ok(v) => pridaj(format!("HEVC skupiny 320×240: {}", v.popis(cakane.len()))),
                    Err(e) => pridaj(format!("HEVC skupiny 320×240: chyba – {e}")),
                }
                for r in jadro.as_mut().map(kmsg_nove).unwrap_or_default() {
                    pridaj(format!("  jadro: {r}"));
                }
            }
            // H304: ten istý tok v Main 10 (komprimované referencie s MMU, NV12 8 b druhým zápisom) – len keď jadro
            // Main 10 vie (parameter sklenik_hevc_main10); čakaný obraz je ten istý (PCM 8 b v 10-bitovom toku)
            if d.vie(v4l2::HEVC) && !prerusena() {
                if crate::s3::jadro_vie_hevc_main10(Path::new("/")) {
                    let obrazy: Vec<video::Obraz> = (0..96).map(|n| video::vzor(320, 240, n)).collect();
                    let (toky, cakane) = video::hevc_gop_10(&obrazy, 8, Some(25));
                    pridaj(format!(
                        "HEVC Main 10 skupiny 320×240: skúška – {} snímok (10 bitov, každá 8. IDR s PCM, P cez referenciu)",
                        cakane.len()
                    ));
                    let mut jadro = kmsg_od_konca();
                    match v4l2::skus(&d.cesta, v4l2::HEVC, &toky, &cakane, Duration::from_secs(20), false) {
                        Ok(v) => pridaj(format!("HEVC Main 10 skupiny 320×240: {}", v.popis(cakane.len()))),
                        Err(e) => pridaj(format!("HEVC Main 10 skupiny 320×240: chyba – {e}")),
                    }
                    for r in jadro.as_mut().map(kmsg_nove).unwrap_or_default() {
                        pridaj(format!("  jadro: {r}"));
                    }
                } else {
                    pridaj("HEVC Main 10: jadro ho nevie (parameter sklenik_hevc_main10 chýba) – skúška vynechaná".into());
                }
            }
            // H305: 4K 3840×2160 ako skutočný film – CTB 64 delený na PCM 16×16 (2 bity), P preskočené celé CTB;
            // 8 bitov a s Main 10 aj 10 bitov (čakaný obraz ten istý). Len jadro s parametrom sklenik_hevc_4k.
            if d.vie(v4l2::HEVC) && !prerusena() && crate::s3::jadro_vie_hevc_4k(Path::new("/")) {
                let obrazy: Vec<video::Obraz> = (0..6).map(|n| video::vzor(3840, 2160, n)).collect();
                let hlbky: &[bool] =
                    if crate::s3::jadro_vie_hevc_main10(Path::new("/")) { &[false, true] } else { &[false] };
                for &desat in hlbky {
                    if prerusena() {
                        break;
                    }
                    let meno = if desat { "HEVC 4K Main 10" } else { "HEVC 4K" };
                    let (toky, cakane) = video::hevc_tok(&obrazy, &video::NastavenieHevc::film_4k(desat));
                    pridaj(format!(
                        "{meno} 3840×2160: skúška – {} snímok (CTB 64, PCM 2 b, každá 3. IDR, P cez referenciu)",
                        cakane.len()
                    ));
                    let mut jadro = kmsg_od_konca();
                    match v4l2::skus(&d.cesta, v4l2::HEVC, &toky, &cakane, Duration::from_secs(30), false) {
                        Ok(v) => {
                            pridaj(format!("{meno} 3840×2160: {}", v.popis(cakane.len())));
                            // H319 (posudok H314 K3): 2160 nie je násobok CTB 64 – píše obvod celé rady CTB (po riadok
                            // 2176)? Pamäť buffrov za obrazom bola pred skúškou vyplnená vzorom.
                            if let Some(z) = &v.za_koncom {
                                pridaj(format!(
                                    "{meno} 3840×2160 za koncom obrazu (H319 K3): {}",
                                    z.popis(64)
                                ));
                            }
                        }
                        Err(e) => pridaj(format!("{meno} 3840×2160: chyba – {e}")),
                    }
                    for r in jadro.as_mut().map(kmsg_nove).unwrap_or_default() {
                        pridaj(format!("  jadro: {r}"));
                    }
                }
            }
            if d.vie(v4l2::HEVC) && !prerusena() {
                skuska_hevc_h319(&d.cesta, &pridaj, &prerusena);
            }
            if prerusena() {
                pridaj("skúška prerušená klávesom – zopakuje sa pri nečinnosti (H67)".into());
            }
            if let Some(n) = nosic.as_ref() {
                match zaznam::poistka(n, POISTKA_VIDEA, zaznam::Poistka::Zmaz) {
                    Ok(_) => pridaj("skúška dobehla – poistka z karty zmazaná".into()),
                    Err(e) => pridaj(format!("poistku sa nepodarilo zmazať ({e})")),
                }
            }
        }
        #[cfg(not(target_pointer_width = "64"))]
        {
            let _ = (skusat, spustaci);
            pridaj("dekodér videa: len s 64-bitovým jadrom".into());
        }
    })
}

/// **H319 (A, 18. 12. 2026): skúšky hardvérového HEVC podľa posudku H314** – jedna spoločná skúška pre nálezy
/// K1 až K4 a D4, bez zásahu vlastníka (asi 10 minút):
///
/// * **K3** – výška so zvyškom 32 po delení 64 (1920 × 800, CTB 64 → rady CTB po riadok 832): čo obvod zapíše za
///   koniec obrazu (vzor v pamäti buffrov) – s opravou jadra je buffer dosť veľký, bez nej (staré jadro) nie;
/// * **K1** – skutočné toky x265 (`film720`, `film1080`, `film1080_tazky`, `film1080_10b`) proti vlastnému
///   softvérovému dekodéru bod po bode (MD5 zo SEI overuje softvér); pri nezhode riadky v rámci CTB; pri 10 bitoch,
///   či obvod odrezáva alebo zaokrúhľuje ([`crate::hevc_skutocne`]);
/// * **K2 + D4** – tok 4K z blokov PCM dookola až po 4,3 GiB (pretečenie 32-bitovej polohy v toku po 4 GiB): každá
///   snímka musí mať značku svojej jednotky a prívod sa nesmie zaseknúť;
/// * **K4** (súbeh pri zastavení) – každá skúška dekodér otvára a zastavuje; dlhý tok ho zastaví v plnej práci.
///   Chyba by sa ukázala pádom jadra (poistka na karte skúšku nabudúce vynechá) – samostatný riadok nemá.
#[cfg(target_pointer_width = "64")]
fn skuska_hevc_h319(cesta: &str, pridaj: &dyn Fn(String), prerusena: &dyn Fn() -> bool) {
    use crate::hevc_skutocne::{CakaneSw, jednotky_hevc};
    use crate::{v4l2, video};
    /// dlhý tok: 4,3 GiB (nad 2^32 bajtov)
    const DLHY_TOK: u64 = 4_617_089_843;
    /// dlhý tok sa preruší nad touto teplotou čipu (chladný systém – nie výsledok za každú cenu)
    const NAJVIAC_TEPLOTA: f64 = 80.0;
    let jadro_riadky = |jadro: &mut Option<fs::File>, najviac: usize| {
        let nove = jadro.as_mut().map(kmsg_nove).unwrap_or_default();
        let vynechane = nove.len().saturating_sub(najviac);
        for r in nove.into_iter().take(najviac) {
            pridaj(format!("  jadro: {r}"));
        }
        if vynechane > 0 {
            pridaj(format!("  jadro: … a ďalších {vynechane} hlásení"));
        }
    };
    let opravy = fs::read_to_string("/sys/module/meson_vdec/parameters/sklenik_hevc_opravy")
        .ok()
        .map(|t| t.trim().to_string());
    pridaj(match &opravy {
        Some(v) => format!("HEVC H319: jadro má opravy posudku H314 (sklenik_hevc_opravy = {v})"),
        None => {
            "HEVC H319: jadro je BEZ opráv posudku H314 (parameter sklenik_hevc_opravy chýba) – skúšky ukážu \
                 stav pred opravou"
                .into()
        }
    });
    let jadro_4k = crate::s3::jadro_vie_hevc_4k(Path::new("/"));
    let main10 = crate::s3::jadro_vie_hevc_main10(Path::new("/"));

    // K3: 1920 × 800 – výška, pri ktorej zarovnanie na 32 nestačí na celé rady CTB 64 (800 = 12 radov + 32 riadkov,
    // celé rady CTB končia na riadku 832). Len s opraveným jadrom: tam je buffer dosť veľký a vzor za obrazom ukáže,
    // či obvod naozaj píše celé rady CTB. Na jadre bez opravy by skúška sama mohla vyvolať zápis mimo buffra.
    if opravy.is_none() {
        pridaj("HEVC 1920×800 (H319 K3): vynechané – jadro bez opravy má pri tejto výške malý buffer".into());
    } else if !prerusena() {
        let obrazy: Vec<video::Obraz> = (0..6).map(|n| video::vzor(1920, 800, n)).collect();
        let (toky, cakane) = video::hevc_tok(&obrazy, &video::NastavenieHevc::film_4k(false));
        pridaj(format!(
            "HEVC 1920×800 (H319 K3): skúška – {} snímok (CTB 64; 800 riadkov = 12 radov CTB + 32, rady CTB končia \
             na riadku 832)",
            cakane.len()
        ));
        let mut jadro = kmsg_od_konca();
        match v4l2::skus(cesta, v4l2::HEVC, &toky, &cakane, Duration::from_secs(30), false) {
            Ok(v) => {
                pridaj(format!("HEVC 1920×800: {}", v.popis(cakane.len())));
                if let Some(z) = &v.za_koncom {
                    pridaj(format!("HEVC 1920×800 za koncom obrazu (H319 K3): {}", z.popis(64)));
                }
            }
            Err(e) => pridaj(format!("HEVC 1920×800: chyba – {e}")),
        }
        jadro_riadky(&mut jadro, 20);
    }

    // K1: skutočné toky x265 proti vlastnému softvérovému dekodéru
    let toky = crate::media::priecinok(crate::hevc_meranie::TOKY);
    if let Some(t) = toky.popis_vynechanych() {
        pridaj(format!("HEVC x265: {t}"));
    }
    if toky.cesta.is_none() {
        pridaj("HEVC x265: skúšobné toky chýbajú – skúška skutočného obsahu vynechaná".into());
    }
    for meno in ["film720", "film1080", "film1080_tazky", "film1080_10b"] {
        let Some(priecinok) = toky.cesta.as_deref() else { break };
        if prerusena() {
            break;
        }
        let Ok(data) = fs::read(priecinok.join(format!("{meno}.hevc"))) else {
            pridaj(format!("HEVC x265 {meno}: tok nie je na karte – vynechaný"));
            continue;
        };
        // softvér popri hardvéri len v 2 vláknach (chladný systém)
        let Some(sw) = CakaneSw::novy(&data, 2) else {
            pridaj(format!("HEVC x265 {meno}: tok sa nedá rozobrať (bez SPS alebo obrazu)"));
            continue;
        };
        let p = sw.popis();
        if p.bitov > 8 && !main10 {
            pridaj(format!("HEVC x265 {meno}: {} bitov – jadro Main 10 nevie, vynechaný", p.bitov));
            continue;
        }
        // pred každým tokom doska vychladne pod 60 °C (najviac 5 min) – ako meranie R223
        let teplota = crate::hevc_meranie::ochlad();
        let jednotky = video::hevc_s_koncom(jednotky_hevc(&data));
        pridaj(format!(
            "HEVC x265 {meno} {}×{} {} b: skúška – {} snímok v {} jednotkách ({} B, CTB {}), čakaný obraz z vlastného \
             softvérového dekodéra bod po bode{}",
            p.sirka,
            p.vyska,
            p.bitov,
            p.obrazov,
            jednotky.len(),
            data.len(),
            p.ctb,
            teplota.map_or(String::new(), |t| format!(", čip {t:.0} °C"))
        ));
        let mut jadro = kmsg_od_konca();
        match v4l2::skus_s(cesta, v4l2::HEVC, &jednotky, &sw, Duration::from_secs(180), false) {
            Ok(v) => pridaj(format!("HEVC x265 {meno}: {}", v.popis(p.obrazov))),
            Err(e) => pridaj(format!("HEVC x265 {meno}: chyba – {e}")),
        }
        for r in sw.zaver() {
            pridaj(format!("HEVC x265 {meno}: {r}"));
        }
        jadro_riadky(&mut jadro, 20);
    }
    // toky ostávajú pre meranie R223, ktoré ide po skúške videa a po sebe ich uvoľní

    // K2 + D4: tok 4K dookola nad 4 GiB
    if jadro_4k && !prerusena() {
        let obrazy: Vec<video::Obraz> = (0..6).map(|n| video::vzor(3840, 2160, n)).collect();
        let (toky, cakane) = video::hevc_tok(&obrazy, &video::NastavenieHevc::film_4k(false));
        let toky = video::hevc_bez_konca(toky);
        let kolo: usize = toky.iter().map(Vec::len).sum();
        let teplota = crate::hevc_meranie::ochlad();
        pridaj(format!(
            "HEVC 4K dlhý tok (H319 K2, D4): skúška – {} jednotiek ({:.1} MB) dookola až po {:.1} GiB, 32-bitová \
             poloha v toku pretečie po 4 GiB{}",
            toky.len(),
            kolo as f64 / 1e6,
            DLHY_TOK as f64 / (1u64 << 30) as f64,
            teplota.map_or(String::new(), |t| format!(", čip {t:.0} °C"))
        ));
        let mut jadro = kmsg_od_konca();
        let najviac = std::cell::Cell::new(teplota.unwrap_or(0.0));
        // teplota sa číta raz za 2 s (pýta sa pri každej snímke)
        let citane = std::cell::Cell::new(std::time::Instant::now());
        let pokracovat = || {
            if citane.get().elapsed() >= Duration::from_secs(2) {
                citane.set(std::time::Instant::now());
                najviac.set(najviac.get().max(crate::hevc_meranie::teplota().unwrap_or(0.0)));
            }
            !prerusena() && najviac.get() < NAJVIAC_TEPLOTA
        };
        match v4l2::skus_dlhy(cesta, &toky, &cakane, DLHY_TOK, 8, Duration::from_secs(600), &pokracovat) {
            Ok(v) => pridaj(format!(
                "HEVC 4K dlhý tok: {} – {}; najvyššia teplota čipu {:.0} °C",
                if v.v_poriadku() { "V PORIADKU" } else { "CHYBA" },
                v.popis(),
                najviac.get()
            )),
            Err(e) => pridaj(format!("HEVC 4K dlhý tok: chyba – {e}")),
        }
        jadro_riadky(&mut jadro, 30);
    }
}

/// Popis odpojených radičov kariet (R178).
fn popis_radicov(r: &[radice::Radic], odpojene: bool) -> String {
    match (r.is_empty(), odpojene) {
        (true, _) => "nič na odpojenie".into(),
        (false, true) => {
            format!("odpojené – {}", r.iter().map(radice::Radic::riadok).collect::<Vec<_>>().join(", "))
        }
        (false, false) => "pripojené".into(),
    }
}

/// R184: počty dlhého testu hardvéru (zdieľané s vláknami záťaže).
#[derive(Default)]
struct StatZataze {
    vypoctov: AtomicU64,
    chyb_jadier: AtomicU64,
    mb_pamate: AtomicU64,
    chyb_pamate: AtomicU64,
}

/// R184: bežiaca záťaž – vlákna s najnižšou prioritou (KLÍČ a strážny časovač majú vždy prednosť).
struct Zataznik {
    druh: chlad::Zataz,
    stop: Arc<AtomicBool>,
    vlakna: Vec<std::thread::JoinHandle<()>>,
}

impl Zataznik {
    fn spusti(druh: chlad::Zataz, stat: &Arc<StatZataze>) -> Zataznik {
        let stop = Arc::new(AtomicBool::new(false));
        let pocet = match druh {
            chlad::Zataz::Jadra => std::thread::available_parallelism().map_or(4, |n| n.get()),
            chlad::Zataz::Pamat => 2,
            chlad::Zataz::Ziadna => 0,
        };
        let vlakna = (0..pocet)
            .map(|_| {
                let (stop, stat) = (stop.clone(), stat.clone());
                std::thread::spawn(move || {
                    let _ = sys::nizka_priorita();
                    while !stop.load(Ordering::Relaxed) {
                        match druh {
                            chlad::Zataz::Jadra => {
                                // úloha so známym výsledkom – jadro, ktoré v teple počíta zle, sa prejaví
                                let r = crate::test_jadier::vypocet();
                                stat.vypoctov.fetch_add(1, Ordering::Relaxed);
                                if r != crate::test_jadier::OCAKAVANE {
                                    stat.chyb_jadier.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                            chlad::Zataz::Pamat => match crate::test_pamate::otestuj(256) {
                                Ok(_) => {
                                    stat.mb_pamate.fetch_add(256, Ordering::Relaxed);
                                }
                                Err(_) => {
                                    stat.chyb_pamate.fetch_add(1, Ordering::Relaxed);
                                }
                            },
                            chlad::Zataz::Ziadna => break,
                        }
                    }
                })
            })
            .collect();
        Zataznik { druh, stop, vlakna }
    }

    fn zastav(self) {
        self.stop.store(true, Ordering::Relaxed);
        for v in self.vlakna {
            let _ = v.join();
        }
    }
}

fn popis_zataze(s: &StatZataze, max_teplota: Option<f64>) -> String {
    format!(
        "jadrá – výpočtov {} (každý so známym výsledkom), chýb {} · pamäť – {:.1} GB zapísaných a overených, chýb {} · najvyššia teplota pri záťaži {}",
        s.vypoctov.load(Ordering::Relaxed),
        s.chyb_jadier.load(Ordering::Relaxed),
        s.mb_pamate.load(Ordering::Relaxed) as f64 / 1024.0,
        s.chyb_pamate.load(Ordering::Relaxed),
        max_teplota.map_or("–".into(), |t| format!("{t:.1} °C"))
    )
}

/// R190: obsah súboru `sklenik-obraz.txt` na karte RPi (vkladá ho `config.txt`) – obraz cez KMS (vc4) alebo od
/// firmvéru. Spravuje ho KLÍČ podľa prepínača `obraz_kms` v SKLENIK.TXT, platí od ďalšieho štartu.
const OBRAZ_KMS: &str = include_str!("../../boot/sklenik-obraz.txt");

/// R218: značka v sklenik-obraz.txt – vlastný ovládač obrazu sa s touto verziou karty nespustil.
fn obraz_kms_zlyhal_text() -> String {
    format!("# R218: vlastný ovládač obrazu sa nespustil – verzia {}", crate::VERZIA)
}

/// R218: obsah sklenik-obraz.txt po zlyhaní vlastného ovládača – obraz od firmvéru so značkou verzie.
fn obraz_po_zlyhani() -> String {
    format!(
        "{}\n# Obraz kreslí firmvér. Nová verzia karty skúsi vlastný ovládač znova; hneď ho skúsiš zmazaním tohto \
         súboru.\n[all]\n",
        obraz_kms_zlyhal_text()
    )
}

/// R218: zapol firmvér vlastný ovládač obrazu (prekrytie vc4-kms) a jadro ho nespustilo? Ovládač vc4 pri každom
/// pokuse o spustenie najprv odstráni obrazovku firmvéru – keď sa nedokončí, na HDMI nejde nič („žiadny signál“).
fn kms_rpi_zlyhal() -> bool {
    let zapnuty = fs::read("/proc/device-tree/soc/gpu/status").is_ok_and(|s| s.starts_with(b"okay"));
    if !zapnuty {
        return false;
    }
    let vc4 = fs::read_dir("/sys/class/drm").into_iter().flatten().flatten().any(|z| {
        fs::read_link(z.path().join("device/driver"))
            .ok()
            .and_then(|c| c.file_name().map(|m| m.to_string_lossy().contains("vc4")))
            .unwrap_or(false)
    });
    !vc4
}
/// R227: RPi – vc4 nemá na vývod HPD prerušenie (rozširovač firmvéru), jadro sa preto každých 10 s pýta monitora
/// a pri zapojenom monitore zakaždým prečíta celý popis EDID cez I2C (3f805000.i2c, ~2,5 budenia/s). KLÍČ dopyt
/// jadra vypne a pýta sa sám raz za 2 min; keď monitor zmizne, dopyt jadra zapne späť (zapojenie sa zachytí hneď).
/// Takt v kHz ako MHz s čiarkou („12,5“).
fn cislo_mhz(khz: u32) -> String {
    if khz.is_multiple_of(1000) {
        (khz / 1000).to_string()
    } else {
        format!("{},{}", khz / 1000, (khz % 1000) / 100)
    }
}

/// R231: kontrolky, ktoré blikajú časovačom („tep srdca“ na Odroide C4, „timer“, „activity“), budia procesor
/// niekoľkokrát za sekundu – namiesto blikania svietia trvalo (zariadenie stále ukazuje, že je zapnuté).
/// R239: kontrolky, ktoré R231 rozsvietil trvalo – po skončení merania krátko blikajú.
static POKOJNE_KONTROLKY: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// R239: meranie hotové → kontrolka krátko blikne každé 2 s (spúšťač timer, 1 budenie za sekundu). Aj pri zhasnutom
/// obraze (Odroid 27. 11.: vlastník nevedel, či je HOTOVÉ) je vidieť, že meranie skončilo a krabička žije.
fn blikaj_po_merani() -> Vec<String> {
    let cesty = crate::posledna_sanca::zamkni(&POKOJNE_KONTROLKY).clone();
    cesty
        .iter()
        .map(|p| {
            let ok = fs::write(p.join("trigger"), "timer").is_ok()
                && fs::write(p.join("delay_on"), "100").is_ok()
                && fs::write(p.join("delay_off"), "1900").is_ok();
            format!(
                "{}: {}",
                p.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default(),
                if ok { "meranie hotové – krátko blikne každé 2 s" } else { "nedá sa zmeniť" }
            )
        })
        .collect()
}

fn pokojne_kontrolky() -> Vec<String> {
    let mut v = Vec::new();
    for z in fs::read_dir("/sys/class/leds").into_iter().flatten().flatten() {
        let p = z.path();
        let Some(spustac) = fs::read_to_string(p.join("trigger")).ok().and_then(|t| {
            t.split_whitespace().find(|w| w.starts_with('[')).map(|w| w.trim_matches(['[', ']']).to_string())
        }) else {
            continue;
        };
        if !matches!(spustac.as_str(), "heartbeat" | "timer" | "activity" | "pattern") {
            continue;
        }
        let jas = citaj(p.join("max_brightness")).unwrap_or_else(|| "1".into());
        let ok =
            fs::write(p.join("trigger"), "none").is_ok() && fs::write(p.join("brightness"), &jas).is_ok();
        if ok && let Ok(mut z) = POKOJNE_KONTROLKY.lock() {
            z.push(p.clone());
        }
        v.push(format!(
            "{}: {spustac} → {}",
            z.file_name().to_string_lossy(),
            if ok { "svieti trvalo" } else { "nedá sa zmeniť" }
        ));
    }
    v
}

/// R232: koľko MB/s práve číta obvod obrazu z pamäte (u32::MAX = nevie sa) – pre meranie HEVC, ktoré je citlivé
/// na pamäť (RPi 3 B+: 1080p60 32 b ≈ 498 MB/s spomalí dekodér o ~10 % oproti chladnému obrazu 52 MB/s).
static CITANIE_OBRAZU: AtomicU32 = AtomicU32::new(u32::MAX);

pub(crate) fn citanie_obrazu_mb_s() -> Option<u32> {
    let v = CITANIE_OBRAZU.load(Ordering::Relaxed);
    (v != u32::MAX).then_some(v)
}

const DOPYT_JADRA: &str = "/sys/module/drm_kms_helper/parameters/poll";
const DOPYT_KLICA: Duration = Duration::from_secs(120);

struct DopytMonitora {
    vypnuty: bool,
    posledny: Instant,
    /// jadro voľbu nemá (iná verzia) – KLÍČ to skúsi len raz
    nejde: bool,
}

/// Výstupy HDMI grafického ovládača (`/sys/class/drm/card*-HDMI-A-*`).
fn vystupy_hdmi() -> Vec<std::path::PathBuf> {
    fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|z| z.file_name().to_string_lossy().contains("-HDMI-A-"))
        .map(|z| z.path())
        .collect()
}

fn hdmi_zapojene() -> bool {
    vystupy_hdmi().iter().any(|p| citaj(p.join("status")).is_some_and(|s| s == "connected"))
}

impl DopytMonitora {
    fn novy() -> Self {
        DopytMonitora { vypnuty: false, posledny: Instant::now(), nejde: false }
    }

    fn krok(&mut self) {
        if self.nejde {
            return;
        }
        if !self.vypnuty {
            if !hdmi_zapojene() {
                return;
            }
            match fs::write(DOPYT_JADRA, "N") {
                Ok(()) => {
                    self.vypnuty = true;
                    self.posledny = Instant::now();
                    hlas(
                        "obraz (R227): jadro sa už nepýta monitora každých 10 s (popis EDID cez I2C) – KLÍČ sa pýta \
                         sám raz za 2 min",
                    );
                }
                Err(e) => {
                    self.nejde = true;
                    hlas(&format!(
                        "obraz (R227): dopyt jadra na monitor sa nedá vypnúť ({e}) – ostáva po 10 s"
                    ));
                }
            }
            return;
        }
        if self.posledny.elapsed() < DOPYT_KLICA {
            return;
        }
        self.posledny = Instant::now();
        for v in vystupy_hdmi() {
            let _ = fs::write(v.join("status"), "detect");
        }
        if !hdmi_zapojene() && fs::write(DOPYT_JADRA, "Y").is_ok() {
            self.vypnuty = false;
            hlas("obraz (R227): monitor odpojený – dopyt jadra späť zapnutý (zapojenie sa zachytí do 10 s)");
        }
    }
}

const OBRAZ_FIRMVER: &str = "# ORCHIDEA OS (R190) – obrazovka od firmvéru (prepínač obraz_kms=nie v SKLENIK.TXT). Súbor spravuje KLÍČ –\n# zmena platí od ďalšieho štartu. Ručne neupravovať.\n[all]\n";

/// R199: zariadenia, na ktorých už táto verzia karty urobila tepelný pokus (riadok „sériové číslo verzia model“).
const POKUSY: &str = "POKUSY.TXT";
/// H284: výsledky nočného tepelného pokusu (riadok `dátum čas NOCNY_POKUS_VYSLEDOK …`) v priečinku `MERANIA`.
const NOCNE_POKUSY: &str = "NOCNE_POKUSY.TXT";
/// R215: po koľkých sekundách sa úloha s úložiskom ohlási ako zaseknutá.
const ZASEKNUTE_ULOZISKO: Duration = Duration::from_secs(30);

/// Značka na karte: krabička sa po dlhom teste vypla (R184).
const VYPNUTE_PO_TESTE: &str = "VYPNUTE.TXT";

/// Poistka hlbokého spánku jadier na karte (R167) a ako dlho po zapnutí ostane.
const POISTKA_JADIER: &str = "JADRA-SPANOK.TXT";
const POISTKA_JADIER_S: u64 = 300;

/// R167: hlboký spánok jadier – vlastný ovládač jadra `sklenik_jadra` (cpuidle cez PSCI CPU_SUSPEND).
/// Zapína sa len so strážnym časovačom a s poistkou na karte: ak by firmvér pri vypnutí jadra zamrzol,
/// strážny časovač krabičku do 15 s reštartuje, KLÍČ nájde poistku a hlboký spánok už nezapne.
/// Poistka sa zmaže po 5 min bez problému (chyba firmvéru sa prejaví hneď – jadrá spia tisíckrát za sekundu).
enum SpanokJadier {
    Vypnuty,
    Zapnuty { od: Instant, poistka: Option<zaznam::Nosic>, stav: String, zaciatok: radice::Spanok },
    Zakazany(String),
}

impl SpanokJadier {
    /// Jeden krok; vráti `true`, ak sa stav zmenil (zmena tepla).
    fn krok(&mut self, chce: bool, spustaci: Option<&str>, casovac: bool) -> bool {
        let koren = Path::new("/");
        match self {
            SpanokJadier::Vypnuty if chce => {
                *self = SpanokJadier::zapni(koren, spustaci, casovac);
                matches!(self, SpanokJadier::Zapnuty { .. })
            }
            SpanokJadier::Zapnuty { od, poistka, .. } if chce => {
                if poistka.is_some()
                    && od.elapsed() >= Duration::from_secs(POISTKA_JADIER_S)
                    && let Some(n) = poistka.take()
                {
                    match zaznam::poistka(&n, POISTKA_JADIER, zaznam::Poistka::Zmaz) {
                        Ok(_) => hlas("hlboký spánok jadier: 5 min bez problému – poistka z karty zmazaná"),
                        Err(e) => hlas(&format!("hlboký spánok jadier: poistku sa nepodarilo zmazať ({e})")),
                    }
                }
                false
            }
            SpanokJadier::Zapnuty { poistka, .. } => {
                let _ = radice::nastav_spanok_jadier(koren, false);
                if let Some(n) = poistka.take() {
                    let _ = zaznam::poistka(&n, POISTKA_JADIER, zaznam::Poistka::Zmaz);
                }
                hlas("hlboký spánok jadier: vypnutý (tepelný pokus)");
                *self = SpanokJadier::Vypnuty;
                true
            }
            _ => false,
        }
    }

    fn zapni(koren: &Path, spustaci: Option<&str>, casovac: bool) -> SpanokJadier {
        if !radice::spanok_jadier_je(koren) {
            return SpanokJadier::Zakazany("jadro nemá ovládač sklenik_jadra".into());
        }
        const TEXT: &str = "Hlboký spánok jadier (R167) bol zapnutý a ešte neprešlo 5 minút bez problému.\r\n\
                    Ak tento súbor zostal na karte, krabička medzitým zamrzla alebo sa reštartovala\r\n\
                    a KLÍČ hlboký spánok jadier už nezapne. Znova ho zapneš zmazaním tohto súboru.\r\n";
        // R215: poistka na pozadí s limitom – zaseknutý nosič nezastaví hlavnú slučku
        let spustaci = spustaci.map(str::to_string);
        let poistka = uloziska::na_pozadi("poistka-spanku", move || {
            let n = zaznam::nosic_spustaciho(spustaci.as_deref())?;
            let r = zaznam::poistka(&n, POISTKA_JADIER, zaznam::Poistka::Vytvor(TEXT));
            Some((n, r))
        })
        .pockaj(Duration::from_secs(5));
        let Some(Some((n, poistka))) = poistka else {
            return SpanokJadier::Zakazany(
                "nezapnutý – chýba karta s FAT na poistku alebo neodpovedá".into(),
            );
        };
        match poistka {
            Ok(true) => {
                let d = format!(
                    "nezapnutý – predošlý hlboký spánok nedobehol (zamrznutie alebo reštart); zapne ho zmazanie \
                     MERANIA/{POISTKA_JADIER}"
                );
                hlas(&format!("hlboký spánok jadier: {d}"));
                SpanokJadier::Zakazany(d)
            }
            Ok(false) => {
                // R186: spoločný časovač budenia mimo jadier – až s ním smie hlboko spať aj cpu0 (v pokoji jediné
                // bežiace jadro); zapína sa pod tou istou poistkou ako spánok jadier
                if casovac && radice::casovac_budenia_je(koren) {
                    match radice::zapni_casovac_budenia(koren) {
                        Ok(s) | Err(s) => hlas(&format!("časovač budenia (R186): {s}")),
                    }
                }
                SpanokJadier::zapni_spanok(koren, n)
            }
            Err(e) => SpanokJadier::Zakazany(format!("nezapnutý – poistka sa nezapísala ({e})")),
        }
    }

    fn zapni_spanok(koren: &Path, n: zaznam::Nosic) -> SpanokJadier {
        match radice::nastav_spanok_jadier(koren, true) {
            Ok(stav) => {
                hlas(&format!(
                    "hlboký spánok jadier: {stav} – poistka na karte {} min",
                    POISTKA_JADIER_S / 60
                ));
                SpanokJadier::Zapnuty {
                    od: Instant::now(),
                    poistka: Some(n),
                    stav,
                    zaciatok: radice::Spanok::nacitaj(koren).unwrap_or_default(),
                }
            }
            Err(e) => {
                let _ = zaznam::poistka(&n, POISTKA_JADIER, zaznam::Poistka::Zmaz);
                hlas(&format!("hlboký spánok jadier: {e}"));
                SpanokJadier::Zakazany(e)
            }
        }
    }

    fn popis(&self) -> String {
        match self {
            SpanokJadier::Vypnuty => "vypnutý".into(),
            SpanokJadier::Zakazany(d) => d.clone(),
            SpanokJadier::Zapnuty { od, poistka, stav, zaciatok } => {
                let stat = radice::Spanok::nacitaj(Path::new("/"))
                    .map(|s| s.od(zaciatok).popis(od.elapsed().as_secs_f64()))
                    .unwrap_or_default();
                format!("{stav} · {stat}{}", if poistka.is_some() { " · poistka na karte" } else { "" })
            }
        }
    }
}

/// `/dev/kmsg` od tejto chvíle (staršie hlásenia sa preskočia) – na hlásenia dekodéra počas skúšky.
#[cfg(target_pointer_width = "64")]
fn kmsg_od_konca() -> Option<fs::File> {
    use std::io::Seek;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = fs::OpenOptions::new().read(true).custom_flags(0o4000).open("/dev/kmsg").ok()?;
    f.seek(std::io::SeekFrom::End(0)).ok()?;
    Some(f)
}

/// R225: ladiace hlásenia ovládača meson-vdec zapnuté/vypnuté (dynamické ladenie jadra); `true`, ak sa podarilo.
#[cfg(target_pointer_width = "64")]
fn ladenie_vdec(zapni: bool) -> bool {
    let prikaz = format!("file *meson/vdec/* {}p", if zapni { '+' } else { '-' });
    fs::write("/proc/dynamic_debug/control", prikaz).is_ok()
}

/// Nové hlásenia jadra o dekodéri (vlastný kodek HEVC, meson-vdec) od otvorenia.
#[cfg(target_pointer_width = "64")]
fn kmsg_nove(f: &mut fs::File) -> Vec<String> {
    use std::io::Read;
    let mut v = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let z = String::from_utf8_lossy(&buf[..n]);
                let Some((_, text)) = z.split_once(';') else { continue };
                // R245: diakritika späť z \xNN a celý riadok stavu dekodéra (stav, buffre, polohy v toku)
                let text = bez_escape(text.lines().next().unwrap_or("").trim());
                if text.contains("sklenik-hevc") || text.contains("vdec") {
                    v.push(text.chars().take(dlzka_riadka_jadra(&text)).collect());
                }
            }
            // EPIPE: záznam medzitým prepísaný – ďalší
            Err(e) if e.raw_os_error() == Some(32) => continue,
            Err(_) => break,
        }
    }
    v
}

/// Teplota snímača pamäte DDR (zóna „ddr-thermal“), ak ho čip má.
fn teplota_pamate() -> Option<f64> {
    // H137: cesta k snímaču pamäte sa hľadá len raz (predtým pri každom prebudení slučky celý /sys/class/thermal);
    // kým sa nenájde (ovládač ešte nenabehol), hľadá sa ďalej
    static CESTA: Mutex<Option<PathBuf>> = Mutex::new(None);
    let mut c = crate::posledna_sanca::zamkni(&CESTA);
    if c.is_none() {
        *c = fs::read_dir("/sys/class/thermal")
            .ok()?
            .flatten()
            .find(|z| citaj(z.path().join("type")).is_some_and(|t| t.contains("ddr")))
            .map(|z| z.path().join("temp"));
    }
    citaj(c.as_ref()?)?.parse::<f64>().ok().map(|m| m / 1000.0)
}

/// R236: grafická karta držaná otvorená (KLÍČ je jej vlastníkom – DRM master), kým nie je zapojený monitor.
static DRZANA_KARTA: Mutex<Option<fs::File>> = Mutex::new(None);
static BEZ_MONITORA_OHLASENE: AtomicBool = AtomicBool::new(false);

/// R236: X96 26. 11. (monitor zapojený až po štarte): jadro samo nastavilo obraz na nezapojený výstup
/// (režim z `video=` mimo CEA – „User-defined mode not supported“), zatvorenie karty KLÍČOM ho obnovilo
/// („vblank wait timed out“, 3 s) a kreslenie cez `/dev/fb0` potom čakalo na snímky, ktoré neprišli
/// („flip_done timed out“) – hlavná slučka stála a strážny časovač dosku reštartoval. Kým nie je monitor
/// zapojený, KLÍČ kartu drží (jadro na ňu nesiahne) a nekreslí nič; obraz otvorí, keď sa monitor ozve.
fn drz_kartu(drzat: bool) {
    let mut d = crate::posledna_sanca::zamkni(&DRZANA_KARTA);
    if !drzat {
        d.take();
        return;
    }
    if d.is_none() {
        *d = fs::OpenOptions::new().read(true).write(true).open("/dev/dri/card0").ok();
    }
}

/// Otvorí obrazovku: na TV krabičke vlastný ovládač KMS (chladný obraz), inak a pri chybe `/dev/fb0`.
fn otvor_displej(chlad: bool, ciel: Ciel, ostre: bool) -> Option<Displej> {
    otvor_displej_s(chlad, ciel, ostre, None)
}

/// **H378:** [`otvor_displej`] s obrázkom (obrazovka štartu) nakresleným do buffra KMS ešte pred ukázaním.
fn otvor_displej_s(
    chlad: bool,
    ciel: Ciel,
    ostre: bool,
    obraz: Option<ObrazPredUkazanim>,
) -> Option<Displej> {
    if chlad {
        // R236: výstup HDMI je, monitor nie – bez obrazu, karta držaná
        if !vystupy_hdmi().is_empty() && !hdmi_zapojene() {
            drz_kartu(true);
            if !BEZ_MONITORA_OHLASENE.swap(true, Ordering::Relaxed) {
                hlas("obraz: monitor nie je zapojený – nič sa nekreslí, kým sa neozve (R236)");
            }
            return None;
        }
        if BEZ_MONITORA_OHLASENE.swap(false, Ordering::Relaxed) {
            hlas("obraz: monitor sa ozval (R236)");
        }
        drz_kartu(false);
        if let Some(d) = Displej::otvor_kms(ciel, ostre, obraz) {
            return Some(d);
        }
    }
    Displej::otvor()
}

/// Vstupné zariadenia (klávesnica, myš, diaľkový ovládač) – stlačenie prebudí obraz (R158).
struct Vstupy {
    /// otvorené súbory zariadení – držia popisovače v `zariadenia` platné (zatvoria sa s nimi)
    _subory: Vec<fs::File>,
    /// H70: popisovače a pri prijímači IR (rc-core) jeho stav medzi dávkami – `sys::StavIr`
    zariadenia: Vec<sys::VstupneZariadenie>,
}

impl Vstupy {
    fn otvor() -> Vstupy {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::OpenOptionsExt;
        let mut subory = Vec::new();
        let mut zariadenia = Vec::new();
        for z in fs::read_dir("/dev/input").into_iter().flatten().flatten() {
            let meno = z.file_name().to_string_lossy().into_owned();
            if meno.starts_with("event")
                && let Ok(f) = fs::OpenOptions::new().read(true).custom_flags(0o4000).open(z.path())
            {
                let ir = prijimac_ir(&meno).then(sys::StavIr::default);
                zariadenia.push(sys::VstupneZariadenie { fd: f.as_raw_fd(), ir });
                subory.push(f);
            }
        }
        Vstupy { _subory: subory, zariadenia }
    }

    fn zariadenia(&mut self) -> &mut [sys::VstupneZariadenie] {
        &mut self.zariadenia
    }

    /// H70: počet prijímačov IR (do záznamu pri štarte).
    fn prijimacov_ir(&self) -> usize {
        self.zariadenia.iter().filter(|z| z.ir.is_some()).count()
    }
}

/// H70: je vstupné zariadenie `eventN` prijímač diaľkového ovládača IR jadra (rc-core – napr. meson-ir na X96)?
/// Vstupné zariadenie rc-core je v sysfs pod zariadením triedy `rc` (`…/rc/rcN/inputM`).
fn prijimac_ir(event: &str) -> bool {
    fs::canonicalize(format!("/sys/class/input/{event}/device"))
        .is_ok_and(|p| je_cesta_rc(&p.to_string_lossy()))
}

/// H70: cesta zariadenia v sysfs je pod triedou `rc` (prijímač IR).
fn je_cesta_rc(cesta: &str) -> bool {
    cesta.split('/').collect::<Vec<_>>().windows(2).any(|w| w[0] == "rc" && w[1].starts_with("rc"))
}

/// R174: firmvér dekodéra videa Amlogic (mikrokód jeho procesora, linux-firmware) je na karte ako samostatné
/// súbory v `amlogic/vdec/` – licencia Amlogic nedovoľuje vložiť ho do jadra. KLÍČ ho pri štarte skopíruje
/// do `/lib/firmware` v pamäti, odkiaľ si ho ovládač meson-vdec načíta pri prvom videu.
fn nahraj_firmver_videa(zariadenie: &str) {
    const SUBORY: [(&str, &str); 4] = [
        ("amlogic/vdec/g12ah264.bin", "g12a_h264.bin"),
        ("amlogic/vdec/sm1vp9.bin", "sm1_vp9_mmu.bin"),
        ("amlogic/vdec/gxlmpg12.bin", "gxl_mpeg12.bin"),
        ("amlogic/vdec/sm1hevc.bin", "sm1_hevc_mmu.bin"),
    ];
    let ciel = Path::new("/lib/firmware/meson/vdec");
    if !Path::new("/sys/bus/platform/drivers/meson-vdec").exists() || ciel.join(SUBORY[3].1).exists() {
        return;
    }
    let Ok(mut f) = fs::File::open(zariadenie) else { return };
    let _ = fs::create_dir_all(ciel);
    let mut nahrane = Vec::new();
    for (na_karte, meno) in SUBORY {
        match sklenik_karta::citaj_subor(&mut f, na_karte) {
            Ok(data) if fs::write(ciel.join(meno), &data).is_ok() => {
                nahrane.push(format!("{meno} ({} KB)", data.len() / 1024))
            }
            Ok(_) => hlas(&format!("video: firmvér {meno} sa nedal zapísať do /lib/firmware")),
            Err(e) => hlas(&format!("video: firmvér {meno}: {e}")),
        }
    }
    if !nahrane.is_empty() {
        hlas(&format!("video: firmvér dekodéra z karty – {}", nahrane.join(", ")));
    }
}

/// **H334b:** Domov je predvolený – TV krabička bez riadku `domov=` (staršie karty „len na meranie“) sa správa ako
/// s `domov=ano` (šablóna SADIČA ho má); výslovné `domov=nie` platí. Server zberača Domov nemá. Riadok sa dopíše
/// aj na kartu ([`crate::jednotne_nastavenie`]).
fn predvol_domov(n: &mut NastavenieZariadenia) {
    if n.domov.is_none() && !crate::server_zberaca::je_server(n) {
        n.domov = Some(true);
    }
}

fn nacitaj_nastavenie(supis: &Supis) -> Option<(String, NastavenieZariadenia)> {
    let mena: Vec<String> = supis.ulozisko.iter().map(|u| u.meno.clone()).collect();
    nacitaj_nastavenie_z(&mena)
}

/// R215: nastavenie z diskov podľa mien; disk s chybou vstupu/výstupu sa označí a ďalej neskúša.
fn nacitaj_nastavenie_z(mena: &[String]) -> Option<(String, NastavenieZariadenia)> {
    for meno in mena {
        if zaznam::je_chybny(meno) {
            continue;
        }
        let cesta = format!("/dev/{meno}");
        let Ok(mut f) = fs::File::open(&cesta) else { continue };
        // R221: chyba sa ohlási a disk sa na chvíľu vyradí až pri opakovaní (citaj_prvy_sektor)
        if zaznam::citaj_prvy_sektor(&f, meno).is_err() {
            continue;
        }
        if let Ok(text) = sklenik_karta::citaj_nastavenie(&mut f) {
            let (mut n, upozornenia) = NastavenieZariadenia::z_textu(&text);
            for up in upozornenia {
                hlas(&format!("nastavenie ({cesta}): {up}"));
            }
            predvol_domov(&mut n);
            if n.pouzivatel {
                hlas(
                    "obraz u používateľa (H340, rezim=pouzivatel): bez zberača a meraní, aktualizácie len z \
                     podpísaného kanála (H350), Hýfa len sleduje, bez S2",
                );
            }
            return Some((cesta, n));
        }
    }
    None
}

/// Rýchlosť karty: súvislé čítanie (MB/s) a náhodné čítanie po 4 KB (operácií za sekundu).
/// Len číta – z oblasti, ktorú systém pri štarte nečítal, na karte nič nemení.
/// Každá časť má časový strop, takže aj pomalá karta sa zmeria za pár sekúnd.
fn zmeraj_kartu(zariadenie: &str, bajtov: u64, priebeh: &dyn Fn(u64)) -> std::io::Result<(f64, f64)> {
    let f = fs::File::open(zariadenie)?;
    const KUS: usize = 1 << 20;
    let celkom: u64 = (64u64 << 20).min(bajtov / 4);
    let start = (bajtov / 2) & !0xFFFFF;
    let mut buf = vec![0u8; KUS];
    let t = Instant::now();
    let mut precitane = 0u64;
    while precitane < celkom && t.elapsed() < Duration::from_secs(4) {
        let n = f.read_at(&mut buf, start + precitane)?;
        if n == 0 {
            break;
        }
        precitane += n as u64;
        priebeh(precitane >> 20);
    }
    let suvisle = precitane as f64 / 1e6 / t.elapsed().as_secs_f64().max(1e-6);
    // náhodné 4 KB v hornej štvrtine karty
    let mut x = 0x9E37_79B9_7F4A_7C15u64 ^ bajtov;
    let oblast = (bajtov / 4).max(1 << 20) / 4096;
    let zaciatok = bajtov - oblast * 4096;
    let t = Instant::now();
    let mut pocet = 0u32;
    while t.elapsed() < Duration::from_secs(2) && pocet < 4000 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        f.read_exact_at(&mut buf[..4096], zaciatok + (x % oblast) * 4096)?;
        pocet += 1;
    }
    Ok((suvisle, pocet as f64 / t.elapsed().as_secs_f64().max(1e-6)))
}

/// Karta, ktorej rýchlosť sa meria: tá, z ktorej SKLENÍK štartoval (má SKLENIK.TXT), inak prvá SD/eMMC.
fn vyber_kartu(supis: &Supis, nastavenie: &Option<(String, NastavenieZariadenia)>) -> Option<Ulozisko> {
    // nosič, z ktorého SKLENÍK naštartoval (karta alebo USB kľúč – X96 Max Plus vie oboje); inak prvá karta
    nastavenie
        .as_ref()
        .and_then(|(cesta, _)| supis.ulozisko.iter().find(|u| format!("/dev/{}", u.meno) == *cesta))
        .filter(|u| u.meno.starts_with("mmcblk") || u.meno.starts_with("sd"))
        .or_else(|| supis.ulozisko.iter().find(|u| u.meno.starts_with("mmcblk")))
        .cloned()
}

/// Spustí meranie karty vo vlastnom vlákne; priebeh a výsledok zapisuje do `meranie`.
fn spusti_meranie(u: Ulozisko, meranie: Arc<Mutex<MeranieKarty>>) {
    let nastav = move |v: MeranieKarty| {
        let mut g = crate::posledna_sanca::zamkni(&meranie);
        *g = v;
    };
    std::thread::spawn(move || {
        // pár sekúnd po štarte, aby meranie nebrzdilo štart
        std::thread::sleep(Duration::from_secs(3));
        // H187 (O3): USB kľúč najprv jemne zobudiť – 1 sektor, potom pauza; až potom 64 MB a záznamy (záznamy čakajú
        // na koniec merania karty). Značka rýchlosti len pre USB kľúč – karty SD sa merajú ako doteraz.
        // d2 (H189): stav „meria sa“ už pred zobudením – stráž „meranie karty stojí“ (20 s) pokryje aj zobudenie a
        // čítanie značky
        nastav(MeranieKarty::Bezi(0));
        let usb = u.meno.starts_with("sd");
        let mut znacka: Option<(zaznam::Nosic, String)> = None;
        if usb {
            let Some(ms) = zobud_usb_kluc(&u.meno) else {
                // neodpovedá – meranie rýchlosti by len čakalo; riadok zberaču poslalo zobudenie
                nastav(MeranieKarty::Chyba("USB kľúč pred meraním neodpovedá".into()));
                return;
            };
            let nosic = zaznam::Nosic {
                oddiel: format!("{}1", u.meno),
                popis: "USB kľúč".into(),
                skratka: "USB".into(),
            };
            let seriove = zaznam::seriove_cislo().unwrap_or_else(|| "-".into());
            let kluc = crate::usb_kluc::kluc_rychlosti(&seriove, crate::VERZIA, &u.meno, u.bajtov);
            // H187 (O3): rýchlosť kľúča (čítanie 64 MB) raz za verziu – inak hodnota zo značky
            let zmerane = kluc.as_deref().and_then(|k| {
                zaznam::znacka_merani(&nosic, crate::usb_kluc::SUBOR_RYCHLOSTI, None)
                    .ok()
                    .flatten()
                    .and_then(|t| crate::usb_kluc::rychlost_z_textu(&t, k))
            });
            // d4 (H189): zobudenie a rýchlosť jedným riadkom zberaču (menej budení čipu siete)
            hlas_aj_zberacu(&crate::usb_kluc::riadok_zobudenia(&u.meno, ms, zmerane));
            if let Some((mbs, iops)) = zmerane {
                nastav(MeranieKarty::Prevzate(mbs, iops));
                return;
            }
            znacka = kluc.map(|k| (nosic, k));
        }
        hlas(&format!("meriam rýchlosť karty {}", u.meno));
        match zmeraj_kartu(&format!("/dev/{}", u.meno), u.bajtov, &|mb| nastav(MeranieKarty::Bezi(mb))) {
            Ok(v) => {
                nastav(MeranieKarty::Hotovo(v.0, v.1));
                hlas(&format!("karta {}: čítanie {:.1} MB/s, náhodne 4 KB {:.0}/s", u.meno, v.0, v.1));
                if let Some((nosic, kluc)) = znacka {
                    let riadok = crate::usb_kluc::riadok_rychlosti(&kluc, v.0, v.1);
                    if let Err(e) =
                        zaznam::znacka_merani(&nosic, crate::usb_kluc::SUBOR_RYCHLOSTI, Some(&riadok))
                    {
                        hlas(&format!(
                            "rýchlosť kľúča (H187): značku sa nepodarilo zapísať ({e}) – zmeria sa znova"
                        ));
                    }
                }
            }
            Err(e) => {
                nastav(MeranieKarty::Chyba(e.to_string()));
                hlas(&format!("meranie karty sa nepodarilo: {e}"));
            }
        }
    });
}

/// **H187 (O3):** jemné zobudenie USB kľúča pred prvým veľkým prístupom merania – zabudne vyrovnávaciu pamäť disku
/// (inak by čítanie kľúč neoslovilo), prečíta 1 sektor a počká [`crate::usb_kluc::PAUZA_PO_ZOBUDENI`]. 9. 12. 2026 sa
/// spúšťací kľúč 02 X96 stratil pri prvom prístupe merania po 10 min spánku (H184). Len čítanie. Vráti čas čítania
/// sektora (ms); `None` = kľúč neodpovedá (riadok hneď aj zberaču).
fn zobud_usb_kluc(disk: &str) -> Option<u128> {
    let t = Instant::now();
    let vysledok = fs::File::open(format!("/dev/{disk}")).and_then(|f| {
        sys::zabudni_v_pamati(&f);
        let mut sektor = [0u8; 512];
        f.read_exact_at(&mut sektor, 0)
    });
    let ms = t.elapsed().as_millis();
    if let Err(e) = vysledok {
        hlas_aj_zberacu(&format!("USB kľúč {disk}: pred meraním neodpovedá ({e}) – po {ms} ms (H187)"));
        return None;
    }
    std::thread::sleep(crate::usb_kluc::PAUZA_PO_ZOBUDENI);
    Some(ms)
}

/// Stlačená pamäť zram na zariadeniach s ≤ 1 GB RAM (R94): stránky, ktoré sa práve nepoužívajú, sa stlačia
/// v pamäti (lz4 – rýchly a nenáročný, procesor sa nezohreje) – použiteľnej pamäte je zhruba o tretinu viac.
/// Na kartu sa nič nezapisuje. Vráti veľkosť v MB.
/// **H277 (A, 16. 12. 2026): rezerva voľnej pamäte jadra** (`vm.min_free_kbytes`) podľa veľkosti RAM.
///
/// [H, H275 – `claude/h275-siet.md`] 02 X96 Max Plus 15. 12. 21:33:38 stratila sieť pri štarte filmu: ovládač
/// Ethernetu stmmac v 6.18.64 pri zlyhaní pridelenia stránky `GFP_ATOMIC` kruh príjmu nedoplní a už sa o to nepokúsi
/// (oprava jadra Linux 4/2026 v ňom nie je). Väčšia rezerva voľných stránok znižuje šancu, že pridelenie v prerušení
/// zlyhá, keď sa pri štarte filmu naraz berie veľa pamäte (dekodér, zvuk, vyrovnávacia pamäť S3). Jadro má predvolene
/// ~ odmocninu z RAM (pri 3,6 GiB asi 7,6 MB); tu 1/128 RAM, najmenej 8 MB, najviac 32 MB – nikdy nie menej, ako
/// jadro samo nastavilo. Platí pre všetky dosky (aj RPi so sieťou na USB).
pub(crate) fn rezerva_pamate_kb(pamat_kb: u64, jadro_kb: u64) -> u64 {
    (pamat_kb / 128).clamp(8 * 1024, 32 * 1024).max(jadro_kb)
}

fn nastav_rezervu_pamate(pamat_kb: u64) {
    const SUBOR: &str = "/proc/sys/vm/min_free_kbytes";
    let Some(jadro_kb) = citaj(SUBOR).and_then(|t| t.trim().parse::<u64>().ok()) else { return };
    let ciel = rezerva_pamate_kb(pamat_kb, jadro_kb);
    if ciel == jadro_kb {
        return;
    }
    match fs::write(SUBOR, ciel.to_string()) {
        Ok(()) => hlas(&format!(
            "pamäť (H277): rezerva jadra min_free_kbytes {jadro_kb} → {ciel} kB (RAM {} MB) – sieť pri štarte filmu",
            pamat_kb >> 10
        )),
        Err(e) => hlas(&format!("pamäť (H277): rezervu jadra min_free_kbytes sa nepodarilo nastaviť: {e}")),
    }
}

/// **H302 (H291 #7):** nastavenia jadra pri štarte – (súbor, hodnota, meno do denníka).
/// - `kernel.io_uring_disabled=2` (Linux 6.6+): io_uring nepoužívame, menšia plocha útoku (ChromeOS, kCTF);
/// - THP `madvise`: veľké stránky len pre program, ktorý o ne požiada (jadro Amlogic má predvolené „always“);
/// - MGLRU zapnuté (aj keď ho nové jadro zapína samo – `CONFIG_LRU_GEN_ENABLED`).
pub(crate) const NASTAVENIA_JADRA: [(&str, &str, &str); 3] = [
    ("/proc/sys/kernel/io_uring_disabled", "2", "io_uring_disabled=2"),
    ("/sys/kernel/mm/transparent_hugepage/enabled", "madvise", "THP=madvise"),
    ("/sys/kernel/mm/lru_gen/enabled", "y", "MGLRU=zapnuté"),
];

/// H302: riadok denníka – čo sa nastavilo a čo jadro nemá (`súbor nie je` = staré jadro bez voľby).
pub(crate) fn riadok_nastaveni_jadra(vysledky: &[(&str, bool)]) -> String {
    let (ok, nie): (Vec<_>, Vec<_>) = vysledky.iter().partition(|(_, v)| *v);
    let ok: Vec<&str> = ok.iter().map(|(m, _)| *m).collect();
    let nie: Vec<&str> = nie.iter().map(|(m, _)| *m).collect();
    format!(
        "jadro (H302): nastavené {}; jadro nemá {}",
        if ok.is_empty() { "nič".to_string() } else { ok.join(", ") },
        if nie.is_empty() { "nič".to_string() } else { nie.join(", ") }
    )
}

fn nastav_jadro_pri_starte() -> String {
    let v: Vec<(&str, bool)> = NASTAVENIA_JADRA
        .iter()
        .map(|(cesta, hodnota, meno)| (*meno, fs::write(cesta, hodnota).is_ok()))
        .collect();
    riadok_nastaveni_jadra(&v)
}

fn zapni_zram(poda: &ProfilHardveru) -> Option<u64> {
    if !poda.mala_pamat() {
        return None;
    }
    let z = Path::new("/sys/block/zram0");
    if !z.exists() {
        hlas("zram: jadro ho nemá");
        return None;
    }
    let _ = fs::write(z.join("comp_algorithm"), "lz4");
    let stranka = sys::velkost_stranky() as u64;
    let velkost = (poda.pamat_kb * 1024 / 2) / stranka * stranka;
    let vysledok = (|| -> std::io::Result<()> {
        fs::write(z.join("disksize"), velkost.to_string())?;
        // hlavička odkladacej pamäte (ako mkswap): verzia 1, posledná stránka, menovka, podpis na konci stránky
        let mut h = vec![0u8; stranka as usize];
        h[1024..1028].copy_from_slice(&1u32.to_ne_bytes());
        h[1028..1032].copy_from_slice(&((velkost / stranka - 1) as u32).to_ne_bytes());
        h[1052..1059].copy_from_slice(b"SKLENIK");
        let n = h.len();
        h[n - 10..].copy_from_slice(b"SWAPSPACE2");
        fs::OpenOptions::new().write(true).open("/dev/zram0")?.write_all_at(&h, 0)?;
        sys::zapni_odkladanie("/dev/zram0", 100)
    })();
    if let Err(e) = vysledok {
        hlas(&format!("zram sa nepodarilo zapnúť: {e}"));
        return None;
    }
    // stlačená pamäť je rýchla – jadro ju smie používať ochotne a bez čítania dopredu
    let _ = fs::write("/proc/sys/vm/swappiness", "100");
    let _ = fs::write("/proc/sys/vm/page-cluster", "0");
    let algoritmus = citaj(z.join("comp_algorithm"))
        .and_then(|a| a.split('[').nth(1).and_then(|x| x.split(']').next()).map(str::to_string))
        .unwrap_or_else(|| "?".into());
    hlas(&format!(
        "zram: {} MB stlačenej pamäte ({algoritmus}, stránka {} kB)",
        velkost >> 20,
        stranka / 1024
    ));
    Some(velkost >> 20)
}

/// Strážca pravdy (R100): každé zapnuté jadro spočíta úlohu so známym výsledkom (súbežne, pár milisekúnd).
fn test_jadier(poda: &mut ProfilHardveru) {
    let zapnute: Vec<usize> = citaj("/sys/devices/system/cpu/online")
        .map(|s| {
            s.split(',')
                .flat_map(|cast| {
                    let (a, b) = cast.split_once('-').unwrap_or((cast, cast));
                    let (a, b) = (a.trim().parse().unwrap_or(0), b.trim().parse().unwrap_or(0));
                    a..=b
                })
                .collect()
        })
        .unwrap_or_else(|| vec![0]);
    let t = Instant::now();
    let vlakna: Vec<_> = zapnute
        .iter()
        .map(|&j| {
            (j, std::thread::spawn(move || sys::pripni_na_jadro(j).map(|_| crate::test_jadier::vypocet())))
        })
        .collect();
    for (j, v) in vlakna {
        match v.join() {
            Ok(Ok(r)) if r == crate::test_jadier::OCAKAVANE => poda.overene_jadra += 1,
            Ok(Ok(r)) => {
                hlas(&format!("test jadier: jadro {j} počíta chybne ({r:#x})"));
                poda.chybne_jadra.push(j);
            }
            Ok(Err(e)) => hlas(&format!("test jadier: jadro {j} sa nedalo vybrať: {e}")),
            Err(_) => poda.chybne_jadra.push(j),
        }
    }
    hlas(&format!(
        "test jadier: {}/{} v poriadku ({:.0} ms)",
        poda.overene_jadra,
        zapnute.len(),
        t.elapsed().as_secs_f64() * 1000.0
    ));
}

fn uptime() -> Option<f64> {
    citaj("/proc/uptime")?.split_whitespace().next()?.parse().ok()
}

/// H373: milisekundy od štartu jadra (riadky `START_FAZA`).
/// **H418:** riadok o nastavení nájdenom až v slučke (značka `NASTAVENIE_NESKORO` – do čiernej skrinky): kedy od
/// štartu a či sa čierna skrinka a hlásenia zapli až teraz (režim používateľa) – rozhodnutia pri štarte padli bez
/// nastavenia.
fn riadok_neskoreho_nastavenia(pouzivatel: bool, hore_ms: u64) -> String {
    format!(
        "NASTAVENIE_NESKORO po_s={:.1} rezim={} – štart sa rozhodol bez nastavenia{} (H418)",
        hore_ms as f64 / 1000.0,
        if pouzivatel { "pouzivatel" } else { "vyvojovy" },
        if pouzivatel {
            "; zber chýb a hlásenia zapnuté teraz, teplotný profil vývojový (chladnejší) do reštartu"
        } else {
            ""
        }
    )
}

fn hore_ms() -> u64 {
    (uptime().unwrap_or(0.0) * 1000.0) as u64
}

/// Stavová obrazovka – prekreslí sa len pri zmene (žiadne zbytočné prebúdzanie).
fn ukaz_stav(model: &str, teplota: Option<f64>, r: &Regulator, cas_startu: Duration, p: &Supis) {
    let t = teplota.map_or("bez snímača".to_string(), |t| format!("{t:.1} °C"));
    let u = r.uroven();
    let text = format!(
        "\x1b[2J\x1b[H  ORCHIDEA OS - spravca systemu\n\n  {model}\n  start: {:.1} s\n\n  teplota: {t}  (ciel {:.0}, strop {:.0})\n  vykon: uroven {}/{}  jadra {}  takt {} MHz\n",
        cas_startu.as_secs_f64(),
        r.profil().ciel,
        r.profil().strop,
        r.index() + 1,
        r.pocet_urovni(),
        u.jadra,
        u.takt_khz / 1000
    );
    let mut text = text;
    text.push('\n');
    for riadok in p.obrazovka() {
        text.push_str(&format!("  {riadok}\n"));
    }
    if let Ok(mut tty) = fs::OpenOptions::new().write(true).open("/dev/tty1") {
        let _ = tty.write_all(text.as_bytes());
    }
}

/// H67: kedy sa meria – Domov hneď a meranie pri nečinnosti len na TV krabičke s Domovom (`tv` = proces 1 na TV
/// krabičke mimo skúšky; 64-bitový systém – Domov; nie len sledovanie, nie server zberača), inak po starom.
fn rezim_merania(
    tv: bool,
    len_sledovanie: bool,
    nastavenie: &Option<(String, NastavenieZariadenia)>,
    hore: f64,
) -> crate::odklad_merania::Rezim {
    crate::odklad_merania::rezim(
        cfg!(target_pointer_width = "64") && tv && !len_sledovanie,
        nastavenie.as_ref().map(|(_, n)| (n.domov == Some(true), crate::server_zberaca::je_server(n))),
        hore,
    )
}

/// H373/H378: logo ORCHIDEA na obrazovke jadra (fbdev) hneď po štarte TV krabičky. **H445:** `kreslenie=ŠxVxBb`
/// v riadku `START_OBRAZ` (KLÍČ a Domov kreslia tú istú snímku – súhrn `zmien_snimky`); presunuté zo `spusti` (H423).
///
/// **H459:** `po_starteri` – KLÍČ spustil štartér (aktualizácia) a jeho logo je na obrazovke: kreslí sa ten istý obraz
/// bod po bode na miesto loga štartéra (pamäť fbdev sa predtým nemaže); riadok `START_OBRAZ krok=novy_klic`.
fn obrazovka_startu_jadra(po_starteri: bool) -> Option<Displej> {
    let mut d = Displej::otvor()?;
    let t = Instant::now();
    let p = crate::start_obraz::nakresli(
        d.sirka,
        d.vyska,
        crate::start_obraz::TextStartu::Startuje,
        None,
        1,
        crate::start_obraz::FAZY.len(),
        0,
    );
    d.ukaz(p);
    hlas(&format!(
        "obrazovka štartu (H373): logo ORCHIDEA na obrazovke jadra {}×{} ({}) za {} ms",
        d.sirka,
        d.vyska,
        if crate::start_obraz::ma_obrazok() { "obrázok štartu" } else { "kvet kódom" },
        t.elapsed().as_millis()
    ));
    hlas(&format!(
        "START_OBRAZ krok=jadro_fbdev rozmer={w}x{h} kreslenie={w}x{h}x{}b kreslenie_ms={} (H378)",
        d.format.bajtov * 8,
        t.elapsed().as_millis(),
        w = d.sirka,
        h = d.vyska
    ));
    // H459: prevzatie od štartéra – čierna, ak sa pamäť fbdev s jeho logom v tomto procese vymazala
    if po_starteri {
        let vymazane = FB_VYMAZANE_MS.load(Ordering::Relaxed);
        let cierna = (vymazane > 0).then(|| hore_ms().saturating_sub(vymazane));
        hlas(&crate::start_obraz::riadok_noveho_klica(cierna, t.elapsed().as_millis() as u64));
    }
    LOGO_NA_FB.store(true, Ordering::Relaxed);
    Some(d)
}

pub fn spusti() {
    let start = Instant::now();
    let pid1 = std::process::id() == 1;
    // H302 (N0): panika ktoréhokoľvek vlákna procesu 1 do denníka jadra a záznamníka pádov (predtým len sériová linka)
    crate::posledna_sanca::zapni();
    // H343: stav záznamníka pádov a výklad predošlého štartu pre riadok `STRAZCA_ZIVOTA start` (zberaču)
    let mut zaznamnik_startu: (crate::strazca_zivota::Zaznamnik, Option<String>) =
        (crate::strazca_zivota::Zaznamnik::Prazdny, None);
    // H373: fázy štartu od jadra po Domov (riadky `START_FAZA`) a obrazovka štartu na TV krabičke hneď po jadre (obyčajná
    // obrazovka fbdev – kým KLÍČ nemá nastavenie a vlastný ovládač KMS)
    let mut fazy_startu = crate::start_obraz::FazyStartu::default();
    let mut displej_startu: Option<Displej> = None;
    if pid1 {
        let nova_verzia = crate::aktualizacia::spusteny_starterom();
        if !nova_verzia {
            pripoj_systemove();
        }
        // H373: jadro a systém v pamäti až po KLÍČ (čas od štartu jadra – /proc je už pripojený)
        if let Some(r) = fazy_startu.faza("jadro", hore_ms()) {
            hlas(&r);
        }
        // H236: čierna obrazovka namiesto textu Linuxu hneď po štarte (nie pri skúške v emulátore – CI číta konzolu)
        let cmdline = citaj("/proc/cmdline").unwrap_or_default();
        let skuska_ci = cmdline.split_whitespace().any(|x| x == "sklenik.skuska=1");
        let tv_krabicka = je_tv_krabicka(&citaj("/proc/device-tree/model").unwrap_or_default());
        // H459: po aktualizácii je na obrazovke logo štartéra (KLÍČ z karty) – čierna konzola ho nesmie zmazať
        let po_starteri = logo_startera_na_fb(nova_verzia, tv_krabicka, skuska_ci);
        if po_starteri {
            LOGO_NA_FB.store(true, Ordering::Relaxed);
        }
        if !skuska_ci {
            cierna_konzola_pri_starte(&cmdline);
            // H373: logo ORCHIDEA a „Štartuje…“ namiesto čiernej obrazovky (len TV krabička – na RPi obraz firmvéru)
            if tv_krabicka {
                displej_startu = obrazovka_startu_jadra(po_starteri);
            }
        }
        if let Some(r) = fazy_startu.faza("systemove", hore_ms()) {
            hlas(&r);
        }
        // R264: štartér – overená aktualizácia z karty sa spustí hneď (exec); nová verzia prevezme strážny časovač
        if nova_verzia {
            crate::aktualizacia::prevezmi_strazcu();
            crate::aktualizacia::zacni_skusku();
        } else if !citaj("/proc/cmdline")
            .is_some_and(|c| c.split_whitespace().any(|x| x == "sklenik.skuska=1"))
        {
            crate::aktualizacia::startuj();
        }
        hlas(&format!("KLÍČ (R264): {}", crate::aktualizacia::popis_rezimu()));
        // H373: štartér aktualizácie čaká na spúšťací nosič (USB kľúč X96 najviac 20 s)
        if let Some(r) = fazy_startu.faza("aktualizacia", hore_ms()) {
            hlas(&r);
        }
        // R216: čo sa dialo pred predošlým (nečakaným) reštartom
        let predosly = predosly_start();
        if !Path::new("/dev/pmsg0").exists() {
            hlas("záznamník pádov (R216): doska ho nemá – po reštarte nebude vidno, čo mu predchádzalo");
            zaznamnik_startu = (crate::strazca_zivota::Zaznamnik::Nema, None);
        } else if predosly.is_empty() {
            hlas(
                "záznamník pádov (R216): zapnutý, z predošlého štartu nič (prvý štart alebo vypnutie napájania)",
            );
        } else {
            hlas(&format!("záznamník pádov (R216): PREDOŠLÝ ŠTART – posledných {} riadkov:", predosly.len()));
            // H396: plánovaný reštart správcu (posledný riadok `RESTART_VOLANY`) nie je pád – pamäť záznamníka
            // prežije každý teplý reštart, takže doteraz sa aj bežný reštart vykladal ako „zamrznutie, ktoré ukončil
            // strážny časovač“ (PAD_PREDOSLEHO_STARTU, pády KLÍČA, kritické hlásenie)
            let planovany = crate::strazca_zivota::predosly_restart(&predosly);
            let vyklad = match &planovany {
                Some(p) => Some(p.riadok()),
                None => vyklad_predosleho(&predosly),
            };
            // H343: výklad aj zberaču (doteraz len v miestnom denníku – po nečakanom štarte zberač dôvod nevidel)
            zaznamnik_startu = (crate::strazca_zivota::Zaznamnik::Riadky(predosly.len()), vyklad.clone());
            // H275: blok dôkazu strážcu siete pôjde aj zberaču, keď sa zapne
            crate::strazca_siete::zapamataj_predosly(&predosly);
            for r in predosly {
                hlas(&format!("  predošlý štart: {r}"));
            }
            if let Some(p) = &planovany {
                hlas(&p.riadok());
                crate::strazca_zivota::cakaj_na_trvanie(p);
            } else if let Some(v) = vyklad {
                crate::cierna_skrinka::udalost(crate::cierna_skrinka::Udalost::PadPredosleho(v.clone()));
                hlas(&format!("záznamník pádov (R238): {v}"));
            }
        }
    }
    let prikazovy_riadok = citaj("/proc/cmdline").unwrap_or_default();
    let skuska = prikazovy_riadok.split_whitespace().any(|x| x == "sklenik.skuska=1")
        || std::env::args().any(|a| a == "--skuska");
    let len_sledovanie = !pid1 && !std::env::args().any(|a| a == "--riadit");
    let model = citaj("/proc/device-tree/model").unwrap_or_else(|| "neznáme zariadenie".into());
    let mut poda = orchidea_zariadenie::nacitaj(Path::new("/"));
    test_jadier(&mut poda);
    // H30: v emulátore (CI) skutočné jadro karty overí moduly hybridu – nahratie a hneď uvoľnenie; na krabičke nie
    if pid1
        && skuska
        && let Some(t) = crate::moduly_jadra::skuska_pri_starte()
    {
        hlas(&t);
    }
    // R120: skúška pamäte vo vlastnom vlákne (zlomok sekundy) – výsledok sa ukáže, keď dobehne
    let test_pamate: Arc<Mutex<Option<Result<usize, usize>>>> = Arc::new(Mutex::new(None));
    {
        let vysledok = test_pamate.clone();
        let mb = crate::test_pamate::velkost_mb(poda.dostupna_kb);
        std::thread::spawn(move || {
            let r = match crate::test_pamate::otestuj(mb) {
                Ok(t) => {
                    hlas(&format!("test pamäte: {mb} MB v poriadku ({:.2} s)", t.as_secs_f64()));
                    Ok(mb)
                }
                Err(c) => {
                    hlas(&format!(
                        "test pamäte: CHYBA na {} MB – zapísané {:#018x}, prečítané {:#018x}",
                        c.bajt >> 20,
                        c.ocakavane,
                        c.precitane
                    ));
                    Err(c.bajt >> 20)
                }
            };
            {
                let mut g = crate::posledna_sanca::zamkni(&vysledok);
                *g = Some(r);
            }
        });
    }
    let mut siet_chyby = if pid1 { zapni_siet() } else { Vec::new() };
    let mut supis = Supis::nacitaj(Path::new("/"));
    let mut podpatie_bolo = supis.podpatie == Some(true);
    let mut nastavenie = nacitaj_nastavenie(&supis);
    // R183: prepínače noviniek musia platiť od štartu – TV krabička chvíľu počká na USB kľúč s nastavením
    if pid1 && !skuska && ma_chladnu_sadu(&model) && nastavenie.is_none() {
        let t = Instant::now();
        while nastavenie.is_none() && t.elapsed() < Duration::from_secs(8) {
            std::thread::sleep(Duration::from_millis(250));
            supis = Supis::nacitaj(Path::new("/"));
            nastavenie = nacitaj_nastavenie(&supis);
        }
        hlas(&format!(
            "nastavenie {} po {:.1} s čakania na kľúč",
            if nastavenie.is_some() { "nájdené" } else { "nenájdené" },
            t.elapsed().as_secs_f64()
        ));
    }
    if pid1 && let Some(r) = fazy_startu.faza("nastavenie", hore_ms()) {
        hlas(&r);
    }
    // H373: prvý štart kľúča? (značka na 2. oddiele – vo vlákne, pripája oddiel; text obrazovky štartu)
    #[cfg(target_pointer_width = "64")]
    if pid1
        && !skuska
        && let Some((cesta, _)) = nastavenie.as_ref()
    {
        let disk = cesta.trim_start_matches("/dev/").to_string();
        let _ = std::thread::Builder::new().name("prvy-start".into()).spawn(move || {
            match crate::start_obraz::zisti_prvy_start(&disk) {
                Ok(p) => {
                    crate::start_obraz::nastav_prvy_start(p);
                    hlas(&format!(
                        "START_PRVY prvy={} (H373 – značka na 2. oddiele)",
                        if p { "ano" } else { "nie" }
                    ));
                }
                Err(e) => {
                    hlas(&format!("START_PRVY prvy=nezname – 2. oddiel sa nedal prečítať ({e}) (H373)"))
                }
            }
        });
    }
    let nastav_zariadenie = |n: &Option<(String, NastavenieZariadenia)>| {
        if let Some((cesta, nz)) = n
            && pid1
            && nz.novinka("dekoder")
        {
            nahraj_firmver_videa(cesta);
        }
        if let Some((cesta, n)) = n {
            hlas(&format!(
                "nastavenie z {cesta}: meno {}, jazyk {}, Wi-Fi {}",
                n.meno.as_deref().unwrap_or("–"),
                n.jazyk.as_deref().unwrap_or("–"),
                n.wifi.as_deref().unwrap_or("–")
            ));
            if pid1
                && let Some(m) = &n.meno
                && let Err(e) = sys::nastav_meno(m)
            {
                hlas(&format!("meno zariadenia sa nepodarilo nastaviť: {e}"));
            }
        }
    };
    nastav_zariadenie(&nastavenie);
    // R187: Full HD bez kódovania signálu (ako RPi) – jadro to má predvolené; prepínač hdmi_bez_kodovania=nie
    // vráti správanie hlavného jadra (kódovanie aj pri Full HD, keď ho televízor podporuje). Pred prvým obrazom KLÍČA.
    if pid1 && !novinka(&nastavenie, "hdmi_bez_kodovania") && hdmi::krabicka_koduje(Path::new("/")).is_some()
    {
        match hdmi::nastav_kodovanie(Path::new("/"), true) {
            Ok(()) => hlas("HDMI (R187): Full HD s kódovaním signálu (prepínač hdmi_bez_kodovania=nie)"),
            Err(e) => hlas(&format!("HDMI (R187): kódovanie sa nepodarilo zapnúť ({e})")),
        }
    }
    // R122: samomeranie – len ako PID 1 (pripája kartu); vypne sa nastavením `meranie=nie` v SKLENIK.TXT
    // R244: bez tepelného pokusu rýchla skúška (záznam pri štarte a po skúškach), inak 30-minútové samomeranie
    let mut merania = pid1
        .then(|| if TEPELNY_POKUS_KARTY { zaznam::Riadenie::default() } else { zaznam::Riadenie::rychla() });
    let predpona_merania = samomeranie::predpona(&model, "", zaznam::seriove_cislo().as_deref());
    let mut vytazenie_teraz: Option<f64> = None;
    let pismo = Pismo::stonka();
    // R158–R161: správca chladu na TV krabičkách – vlastný ovládač obrazu, USB, sieť, jadrá, tepelný pokus
    let tv = ma_chladnu_sadu(&model) && pid1 && !skuska;
    // R198: nižšie napätie v pokoji len na RPi 2, 3 a Zero 2 W (na RPi 4/5 riadi napätie DVFS firmvéru)
    let pokoj_model = pid1
        && !skuska
        && ["Raspberry Pi 2", "Raspberry Pi 3", "Raspberry Pi Zero 2", "Compute Module 3"]
            .iter()
            .any(|m| model.contains(m));
    let mut pokoj_stav: Option<(pokoj::Stav, bool, zaznam::Nosic)> = None;
    // R199: tepelný pokus sám raz na každom zariadení (pre každú verziu karty) – vlastník nič nepíše
    let pokus_kluc =
        format!("{} {}", zaznam::seriove_cislo().unwrap_or_else(|| model.replace(' ', "_")), crate::VERZIA);
    let mut pokus_hotovy_tu = false;
    // R218: vlastný ovládač obrazu na tomto zariadení s touto kartou zlyhal (obraz od firmvéru)
    let mut kms_zlyhal_tu = false;
    let mut kms_kontrola = false;
    // R227: dopyt na monitor (RPi s vlastným ovládačom obrazu)
    let mut dopyt_monitora: Option<DopytMonitora> = None;
    // R231: kontrolky bez blikania
    let mut kontrolky_hotove = false;
    let mut pokus_bez_kms_ohlaseny = false;
    let mut pokus_hotovy_text: Option<String> = None;
    // R192: fázy tepelného pokusu podľa zariadenia (RPi: spánok siete zvlášť, bez fáz taktu VPU)
    let je_rpi = model.contains("Raspberry Pi");
    let fazy = chlad::fazy(je_rpi);
    // R169: časovače KLÍČA smú meškať až 50 ms – jadro ich zlúči s inými budeniami
    if tv && novinka(&nastavenie, "casovace") {
        sys::tolerancia_casovacov(50_000_000);
    }
    // H281: prehľad úsporných stavov čipu S905X3 – nepoužité pamäte VPU, brány taktov, analógový výstup (len čítanie,
    // ešte pred prípadným odpojením debugfs)
    if pid1 && !skuska && novinka(&nastavenie, "prehlad_cipu") {
        let compatible = fs::read("/proc/device-tree/compatible").unwrap_or_default();
        if let Some(r) = crate::prehlad_cipu::zisti(&compatible, Path::new("/sys/kernel/debug/regmap")) {
            hlas_aj_zberacu(&r);
        }
    }
    // R183: vypnuté novinky, ktoré pôsobia už pri štarte
    if pid1 && !skuska {
        if !novinka(&nastavenie, "merac_taktov") && sys::odpoj("/sys/kernel/debug").is_ok() {
            hlas("prepínače: merač taktov vypnutý – debugfs odpojený");
        }
        if !novinka(&nastavenie, "dekoder") {
            let d = odpoj_dekoder();
            hlas(&format!(
                "prepínače: dekodér videa vypnutý – odpojené: {}",
                if d.is_empty() { "nič".into() } else { d.join(", ") }
            ));
        }
        hlas(&format!("prepínače (R183): {}", vypnute_novinky(&nastavenie)));
        // R190: obraz RPi cez KMS alebo od firmvéru – súbor sklenik-obraz.txt na karte podľa prepínača obraz_kms
        if model.contains("Raspberry Pi") && nastavenie.is_some() {
            let spustaci = nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string());
            let obsah = if novinka(&nastavenie, "obraz_kms") { OBRAZ_KMS } else { OBRAZ_FIRMVER };
            if let Some(n) = zaznam::nosic_spustaciho(spustaci.as_deref()) {
                // R218: vlastný ovládač obrazu na tomto zariadení s touto verziou karty zlyhal – ostáva obraz od
                // firmvéru (nová verzia karty skúsi KMS znova)
                let zlyhal = obraz_kms_zlyhal_text();
                match zaznam::uprav_v_koreni(&n, "sklenik-obraz.txt", |stary| {
                    if stary.is_some_and(|t| t.contains(&zlyhal)) {
                        stary.unwrap_or_default().to_string()
                    } else {
                        obsah.to_string()
                    }
                }) {
                    Ok((_, novy)) if novy.contains(&zlyhal) => {
                        kms_zlyhal_tu = true;
                        hlas(
                            "obraz (R218): vlastný ovládač obrazu sa na tomto zariadení s touto kartou nespustil – \
                             obraz od firmvéru (skúsi sa znova s novou verziou karty)",
                        )
                    }
                    Ok((Some(stary), novy)) if stary == novy => {}
                    Ok(_) => hlas(&format!(
                        "obraz (R190): od ďalšieho štartu {} (prepínač obraz_kms)",
                        if obsah == OBRAZ_KMS { "vlastný ovládač KMS" } else { "obrazovka od firmvéru" }
                    )),
                    Err(e) => {
                        hlas(&format!("obraz (R190): súbor sklenik-obraz.txt sa nepodarilo zapísať ({e})"))
                    }
                }
            }
        }
        // R199: urobila už táto verzia karty tepelný pokus na tomto zariadení?
        if tv && nastavenie.is_some() {
            let spustaci = nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string());
            if let Some(n) = zaznam::nosic_spustaciho(spustaci.as_deref())
                && let Ok(Some(t)) = zaznam::subor_merani(&n, POKUSY, None)
            {
                pokus_hotovy_tu = t.lines().any(|r| r.starts_with(&format!("{pokus_kluc} ")));
            }
            let p = nastavenie.as_ref().and_then(|(_, n)| n.pokus);
            hlas(&format!(
                "tepelný pokus (R199): {}",
                match (p, pokus_hotovy_tu) {
                    (Some(false), _) => "vypnutý (pokus=nie)".to_string(),
                    (Some(true), _) => "pri každom štarte (pokus=ano)".into(),
                    (None, _) if !TEPELNY_POKUS_KARTY => "táto karta ho nerobí – rýchla skúška (R244): video, zvuk, \
                                                          HEVC a záverečný záznam hneď po nich (3–15 min); pokus \
                                                          zapne pokus=ano"
                        .into(),
                    (None, true) => "na tomto zariadení s touto kartou už hotový – bežný režim".into(),
                    (None, false) => "prvý štart tejto karty na zariadení – urobí sa sám (2 h 15 min) aj so \
                                      skúškou videa, ak beží vlastný ovládač obrazu"
                        .into(),
                }
            ));
        }
        // R198: chladný pokoj – nižšie napätie v pokoji (RPi 2, 3, Zero 2 W) s poistkou v súbore na karte
        if pokoj_model && nastavenie.is_some() {
            let spustaci = nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string());
            if let Some(n) = zaznam::nosic_spustaciho(spustaci.as_deref()) {
                let zapnute = novinka(&nastavenie, "pokoj_napatie");
                let mut bezi = false;
                match zaznam::uprav_v_koreni(&n, pokoj::SUBOR, |t| {
                    let (novy, b) = pokoj::pri_starte(pokoj::stav(t), zapnute);
                    bezi = b;
                    pokoj::obsah(novy)
                }) {
                    Ok((_, novy)) => {
                        let st = pokoj::stav(Some(&novy));
                        pokoj_stav = Some((st, bezi, n));
                        hlas(&format!(
                            "podpätie v nečinnosti (chladný pokoj, R198): tento štart {} · nastavenie {}",
                            if bezi {
                                "s nižším napätím v pokoji (−50 mV)"
                            } else {
                                "s pôvodným napätím"
                            },
                            st.popis()
                        ));
                    }
                    Err(e) => hlas(&format!(
                        "podpätie v nečinnosti (chladný pokoj, R198): súbor sa nepodarilo upraviť ({e})"
                    )),
                }
            }
        }
        // R184: predošlý beh sa po dlhom teste vypol? (značku zapísal pred vypnutím)
        let spustaci = nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string());
        if let Some(n) = zaznam::nosic_spustaciho(spustaci.as_deref())
            && zaznam::poistka(&n, VYPNUTE_PO_TESTE, zaznam::Poistka::Zmaz) == Ok(true)
        {
            hlas("predošlý beh: po dlhom teste hardvéru sa krabička sama vypla (R184) ✓");
        }
    }
    // H373: obrazovka štartu na fbdev sa zatvorí pred vlastným ovládačom obrazu (vlastník karty KMS je len jeden);
    // H378: zatvorenie /dev/fb0 obraz nemení – rovina ukazuje obraz konzoly jadra, kým ho nevymení KLÍČ
    drop(displej_startu.take());
    // H373: na TV krabičke s Domovom (aj v režime používateľa) hneď obrazovka štartu na vlastnom ovládači – prvý krok
    // slučky môže trvať. H378: nakreslená do buffra ešte pred ukázaním a v režime Domova (jediná zmena režimu)
    let start_s_domovom =
        pid1 && tv && nastavenie.as_ref().is_some_and(|(_, n)| n.pouzivatel || n.domov == Some(true));
    REZIM_DOMOVA.store(start_s_domovom, Ordering::Relaxed);
    // po fáze „obrazovka“ (pás priebehu ju už ukazuje – nemení sa hneď po ukázaní)
    let hotovych_po_obrazovke = fazy_startu.hotovych() + 1;
    let text_startu = crate::start_obraz::vyber_textu(crate::start_obraz::prvy_start(), start.elapsed());
    let obraz_startu = |w: usize, h: usize| {
        crate::start_obraz::nakresli(
            w,
            h,
            text_startu,
            nastavenie.as_ref().and_then(|(_, n)| n.jazyk.as_deref()),
            hotovych_po_obrazovke,
            crate::start_obraz::FAZY.len(),
            0,
        )
    };
    let mut displej = if len_sledovanie {
        None
    } else {
        otvor_displej_s(
            tv,
            ciel_obrazu(&nastavenie),
            ostry_obraz(&nastavenie),
            start_s_domovom.then_some(&obraz_startu as ObrazPredUkazanim),
        )
    };
    if pid1 && let Some(r) = fazy_startu.faza("obrazovka", hore_ms()) {
        hlas(&r);
    }
    // obyčajná obrazovka (fbdev – bez obrázka pred ukázaním): obrazovka štartu hneď po otvorení ako doteraz
    if start_s_domovom && let Some(d) = displej.as_mut().filter(|d| d.predosle.is_none()) {
        let p = obraz_startu(d.sirka, d.vyska);
        d.ukaz(p);
    }
    // H378: obrazovka štartu je na TV od otvorenia – Domov sa môže spustiť už v prvom kroku slučky (skôr, ako ju slučka
    // nakreslí) a odovzdanie s obrazom (CLOSEFB) to musí vedieť, inak by bola čierna
    let start_pri_otvoreni =
        (start_s_domovom && displej.is_some()).then_some((text_startu, hotovych_po_obrazovke, 0));
    let mut obraz_teraz = displej.as_ref().filter(|d| d.je_kms()).map(|_| ciel_obrazu(&nastavenie));
    // H353: S905X3 v režime používateľa (`rezim=pouzivatel`, H340) – cieľ 65 °C, strop 82 °C, riadi max(čip, DDR),
    // dno filmu 1000 MHz aj pri brzdení a poistka 90 °C/60 s; vývojové krabičky presne ako H347 (60/72).
    // H400 (23. 12.): film človeka bez jemného brzdenia – pod 90 °C plný výkon; profil (prahy mimo filmu) bez zmeny
    let teplo_pouzivatela =
        crate::strazca::je_s905x3(&model) && nastavenie.as_ref().is_some_and(|(_, n)| n.pouzivatel);
    let profil = Profil::pre_model_v_rezime(&model, teplo_pouzivatela);
    // H357: čierna skrinka – len správca (PID 1) v `rezim=pouzivatel` (vývojový režim bez zmeny); po páde predošlého
    // štartu zápis hneď
    {
        crate::cierna_skrinka::zapni(
            pid1 && nastavenie.as_ref().is_some_and(|(_, n)| n.pouzivatel),
            crate::VERZIA,
            &model,
            nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string()),
            zaznamnik_startu.1.is_some(),
        );
        // H360: hlásenia k vlastníkovi – len PID 1 v režime používateľa; H364: odosiela len so súhlasom urobeným na
        // krabičke (otázka pri prvom štarte, Nastavenia); podrobné meranie prvých 14 dní do čiernej skrinky
        crate::hlasenia_von::zapni(
            pid1 && nastavenie.as_ref().is_some_and(|(_, n)| n.pouzivatel),
            nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string()),
        );
    }
    let mut hw = Sysfs::najdi(smie_parkovat(&model));
    let mut regulator = Regulator::novy(urovne(&hw.takty(), hw.jadier()), profil);
    // R194: parkovať jadrá sa dá len tam, kde ich platforma vie vypnúť (RPi 1–3 nie, RPi 5 zle)
    let parkovat_mozno = !hw.vypinatelne.is_empty();
    // H86: chladné prehrávanie – počas filmu s hardvérovým dekodérom nižší strop taktu a najviac 2 jadrá (TV krabičky,
    // Odroid C4 a RPi s chladnou sadou; SKLENIK.TXT `chladne_prehravanie=nie` vypne)
    let chladne_zapnute = ma_chladnu_sadu(&model) && novinka(&nastavenie, "chladne_prehravanie");
    // H260: takt dekodéra VDEC_1 podľa filmu (prehrávač) – pri štarte 666 MHz ako hlavné jadro; SKLENIK.TXT
    // `takt_dekodera=nie` vypne (prehrávač nájde súbor v /run)
    #[cfg(target_pointer_width = "64")]
    if crate::takt_dekodera::parameter_je() {
        let _ = crate::takt_dekodera::zapis_parameter(0);
        // H347: vypnuté v kóde (`takt_dekodera::PODLA_FILMU`) a vždy v obraze u používateľa – plný takt 666 MHz
        let pouzivatel = nastavenie.as_ref().is_some_and(|(_, n)| n.pouzivatel);
        let zapnute =
            crate::takt_dekodera::PODLA_FILMU && novinka(&nastavenie, "takt_dekodera") && !pouzivatel;
        if zapnute {
            let _ = fs::remove_file(crate::takt_dekodera::VYPNUTE);
        } else {
            let _ = fs::create_dir_all("/run/sklenik");
            let _ = fs::write(crate::takt_dekodera::VYPNUTE, "nie\n");
        }
        hlas(&format!(
            "takt dekodéra VDEC_1: {} (H260, parameter jadra H136)",
            if zapnute {
                "podľa filmu – IPTV SD 250 MHz, 1080p25/30 333 MHz"
            } else {
                "vypnuté – vždy 666 MHz (H347)"
            }
        ));
        // H323 (posudok H320, opatrenie 1c): falošné zlyhania 14. a 17. 12. (film 25 snímok/s s kontajnerom 24) preč
        // z pamäte na karte – raz; nový záznam so značkou H323 ostáva
        if let Some(karta) = crate::pocasie_domova::karta() {
            match crate::takt_dekodera::zmaz_falosne(&karta) {
                Ok(z) if z.is_empty() => {}
                Ok(z) => hlas(&format!(
                    "takt dekodéra VDEC_1: z pamäte zlyhaní zmazané falošné záznamy {} (H323 – film 25 snímok/s \
                     s kontajnerom 24 nebol pomalý dekodér)",
                    z.join(", ")
                )),
                Err(e) => {
                    hlas(&format!("takt dekodéra VDEC_1: pamäť zlyhaní sa nedala vyčistiť ({e}) (H323)"))
                }
            }
        }
    }
    let mut chladne = if chladne_zapnute {
        ChladnePrehravanie::nove(&hw.takty(), hw.jadier(), parkovat_mozno)
    } else {
        None
    };
    // H133: časová konštanta dosky pre predpoveď filmu (TV krabička 840 s z merania 02 X96 8. 12.; zmeraná okolím
    // R123 má prednosť)
    let tau_predvolena = if je_tv_krabicka(&model) { TAU_TV_KRABICKY_S } else { TAU_DOSKY_S };
    let _ = fs::remove_file(format!("/{}", crate::strazca::SUBOR_CHLADNEHO));
    // R123–R128: odhad okolia, zdroj tepla, predpoveď, úspora v horúcom okolí, tepelný rozpočet
    // R234: posun prvého merania nad izbou podľa zariadenia (zmerané s teplomerom 25. a 26. 11.)
    let posun_startu =
        if model.contains("Raspberry Pi 3") || model.contains("Raspberry Pi 2") || model.contains("Zero 2") {
            5.5
        } else if model.contains("ODROID-C4") {
            2.5
        } else {
            0.5
        };
    let mut okolie = if je_tv_krabicka(&model) { Okolie::s_dlhym_startom() } else { Okolie::nove() }
        .s_posunom_startu(posun_startu);
    // R195: teplota v izbe z teplomera (SKLENIK.TXT izba=) – presné okolie a vlastný ohrev
    if let Some(t) = nastavenie.as_ref().and_then(|(_, n)| n.izba).map(|d| d as f64 / 10.0) {
        okolie.nastav_izbu(t);
        hlas(&format!("okolie: izba {t:.1} °C z teplomera (SKLENIK.TXT) – R195"));
    }
    let mut uspora = false;
    let mut posledny_rozpocet: Option<(Instant, u32, u32)> = None;
    let cas_startu = start.elapsed();
    hlas(&format!(
        "{model}; jadier {}, takty {:?} kHz, snímačov teploty {}, vypínateľných jadier {}, ventilátorov {}; cieľ {:.0} °C, strop {:.0} °C{}",
        hw.jadier(),
        hw.takty(),
        hw.snimace.len(),
        hw.vypinatelne.len(),
        hw.ventilatory.len(),
        profil.ciel,
        profil.strop,
        if len_sledovanie { " (len sledovanie)" } else { "" }
    ));
    hlas(&poda.riadok());
    hlas(&supis.riadok());
    hlas(&match &chladne {
        Some(c) => {
            let (stupne, zaciatok, jadra) = c.stupne();
            format!(
                "strážca: chladné prehrávanie (H86) – pri hardvérovom dekodéri strop {} MHz, jadrá najviac {jadra}; \
                 stupne {} MHz, potom normál; H133: teplá krabička začína na dne, na dne jadier {}, predpoveď τ {:.0} s{}",
                stupne[zaciatok] / 1000,
                stupne.iter().map(|t| (t / 1000).to_string()).collect::<Vec<_>>().join("/"),
                c.jadier_dno(),
                tau_predvolena,
                if teplo_pouzivatela {
                    format!(" ({})", crate::strazca::POZNAMKA_H400)
                } else {
                    String::new()
                }
            )
        }
        None if !ma_chladnu_sadu(&model) => {
            "strážca: chladné prehrávanie nie – doska bez chladnej sady (H86)".into()
        }
        None if !chladne_zapnute => {
            "strážca: chladné prehrávanie vypnuté (SKLENIK.TXT chladne_prehravanie=nie) – H86".into()
        }
        None => "strážca: chladné prehrávanie nie – takt sa nedá znížiť (H86)".into(),
    });
    let pripravene = uptime();
    let zram_mb = if pid1 { zapni_zram(&poda) } else { None };
    if pid1 {
        nastav_rezervu_pamate(poda.pamat_kb);
        // H302 (H291 #7): io_uring vypnuté, THP len na požiadanie – aj na starom jadre, kde voľby existujú
        hlas(&nastav_jadro_pri_starte());
    }
    // meranie rýchlosti karty na pozadí (pár sekúnd po štarte, aby nebrzdilo štart)
    // meranie rýchlosti karty na pozadí – spustí sa, keď je karta v systéme (na RPi 3 sa karta objaví
    // až chvíľu po štarte KLÍČA, preto sa to skúša pri každej zmene periférií)
    let meranie = Arc::new(Mutex::new(MeranieKarty::Caka));
    let mut merana_karta = String::new();
    // H67: Domov hneď po štarte, meranie až pri nečinnosti (TV krabička s `domov=ano`) – inak po starom; bez
    // nastavenia sa rozhodne v slučke (najneskôr minútu po štarte)
    let mut odklad = crate::odklad_merania::OdkladMerania::nove(Instant::now());
    // riadok o odklade aj zberaču – až keď je zberač zapnutý (nastavenie s kľúčom domácnosti, prvý krok slučky)
    let mut odklad_zberacu = odklad
        .rozhodni(rezim_merania(tv, len_sledovanie, &nastavenie, uptime().unwrap_or(0.0)), Instant::now());
    if let Some(t) = odklad_zberacu {
        hlas(t);
    }
    // H67: pri odklade sa rýchlosť karty meria až pri nečinnosti (čítanie 64 MB by brzdilo štart Domova z tej istej
    // karty)
    let mut karta_odlozena: Option<Ulozisko> = None;
    if let Some(u) = vyber_kartu(&supis, &nastavenie) {
        if odklad.odlozene() {
            karta_odlozena = Some(u);
        } else {
            merana_karta = u.meno.clone();
            spusti_meranie(u, meranie.clone());
        }
    }
    let mut zobrazene_meranie = MeranieKarty::Caka;
    let mut zmena_merania = Instant::now();
    let mut posledne_mb = None;

    let mut zobrazene: Option<(i64, usize)> = None;
    let mut zobrazeny_cas: Option<u64> = None;
    #[allow(clippy::type_complexity)]
    let mut zobrazene_ine: Option<(
        Option<Eee>,
        Vec<String>,
        Option<Result<usize, usize>>,
        Vec<String>,
        Option<obrazovka::Samomeranie>,
        (Option<i64>, &'static str, Option<bool>, Option<i64>, Option<i64>, bool),
        Vec<String>,
    )> = None;
    let mut krokov = 0u32;
    let mut tep_posledny: Option<Instant> = None;
    let mut kontrolky_merania_hotove = false;
    // R239: strom USB spí až od 20. s – zariadenia zapojené pri štarte sa stihnú ohlásiť
    let mut usb_strom_po_starte = false;
    // R99: hardvérový strážny časovač – ak sa KLÍČ zasekne na 15 s, doska sa sama reštartuje
    // v emulátore QEMU sa časovač nespráva ako na doske (reštartuje hneď) – v skúške sa vynechá
    let mut strazny = if pid1 && skuska {
        hlas("strážny časovač: v skúške vynechaný");
        None
    } else if pid1 {
        // R264: po aktualizácii prevzatý od štartéra (zariadenie sa nedá otvoriť dvakrát)
        match crate::aktualizacia::strazny_casovac(15) {
            Ok(f) => {
                // H396: reštart s poistkou nastaví z vlákna reštartu krátky čas cez ten istý deskriptor
                {
                    use std::os::fd::AsRawFd;
                    crate::strazca_zivota::zaregistruj_strazny(f.as_raw_fd());
                }
                // H343: čas, ktorý ovládač skutočne nastavil (smie žiadaný zmeniť), a či posledný reštart urobil
                // časovač – do denníka aj zberaču (overenie na každej doske bez sériovej linky)
                let (nastaveny_s, bootstatus) = sys::stav_strazneho_casovaca(&f);
                let c = crate::strazca_zivota::Casovac {
                    ziadany_s: 15,
                    nastaveny_s,
                    identita: citaj("/sys/class/watchdog/watchdog0/identity").unwrap_or_default(),
                    bootstatus,
                };
                let r = crate::strazca_zivota::riadok_startu(
                    Some(&c),
                    zaznamnik_startu.0,
                    zaznamnik_startu.1.as_deref(),
                );
                hlas(&r);
                crate::strazca_zivota::zapamataj(r);
                Some(f)
            }
            Err(e) => {
                hlas(&format!("strážny časovač nie je k dispozícii: {e}"));
                let r = crate::strazca_zivota::riadok_startu(
                    None,
                    zaznamnik_startu.0,
                    zaznamnik_startu.1.as_deref(),
                );
                crate::strazca_zivota::zapamataj(format!("{r} chyba_casovaca: {e}"));
                None
            }
        }
    } else {
        None
    };
    // H343: kŕmenie strážneho časovača zastavené (zaseknutý riadený reštart) – riadok raz
    let mut krmenie_zastavene = false;
    // R113: udalosti jadra – KLÍČ spí, kým sa niečo nepripojí, alebo kým nie je čas na krok strážcu
    let udalosti = match sys::Udalosti::otvor() {
        Ok(u) => {
            hlas("udalosti jadra: sledované (pripojenie zariadení a kábla bez prehľadávania)");
            Some(u)
        }
        Err(e) => {
            hlas(&format!("udalosti jadra nie sú k dispozícii ({e}) – prehľadávanie každé 2 s"));
            None
        }
    };
    // R119: bez obrazovky (Tanix TX68 – jadro zatiaľ nemá HDMI pre H618) hovorí SKLENÍK kontrolkami klávesnice
    let kontrolky = Arc::new(Mutex::new(StavKontroliek {
        slepy: false,
        porucha: false,
        teplota: None,
        ciel: profil.ciel,
        strop: profil.strop,
    }));
    if pid1 && !len_sledovanie {
        spusti_kontrolky(kontrolky.clone());
    }
    let mut slepy_hlaseny = false;
    let mut eee = SledovanieEee::nove(&supis);
    // H347: pevná linka – rýchlosť dohodnutá raz pri pripojení, EEE vypnuté (overenie pri každom novom spojení)
    let mut pevna_linka = crate::siet_pevna::PevnaLinka::default();
    let mut pevna_linka_strop_ohlaseny: Vec<String> = Vec::new();
    // H285: úsporný režim Ethernetu (stav zberaču, kratší časovač LPI) a meranie siete počas filmu
    let mut siet_teplo = crate::siet_teplo::SietTeplo::nove();
    let mut vstupy = Vstupy::otvor();
    // H70: prijímač IR rozpoznaný (domček ovládača = Domov, zlúčené rýchle stlačenia NEC)
    if vstupy.prijimacov_ir() > 0 {
        hlas(&format!(
            "vstup: prijímač diaľkového ovládača IR (rc-core) {}× – domček = Domov, rýchle opakované stlačenie \
             sa nestratí (H70)",
            vstupy.prijimacov_ir()
        ));
    }
    let mut posledna_aktivita = Instant::now();
    // H173 (Q2): strop šetriča pri `vypni=0` ohlásený (riadok raz pri prechode); N1: skúška A6 (S4: aj tepelný pokus)
    // čaká na koniec šetriča
    let mut strop_setrica_ohlaseny = false;
    #[cfg(target_pointer_width = "64")]
    let mut a6_caka_na_setric = false;
    #[cfg(target_pointer_width = "64")]
    let mut pokus_caka_na_setric = false;
    // S4: kedy bol šetrič na TV naposledy – tepelný pokus naň čaká (`cakat_na_obrazovku_pokusu`)
    let mut setric_naposledy: Option<Instant> = None;
    // H187 (O3): od kedy je šetrič na TV – meranie pri nečinnosti začne až minútu po ňom
    let mut setric_od: Option<Instant> = None;
    let mut alr = SietPodlaPotreby::nova();
    // H300: čip siete bez úsporného režimu EEE – rozhodnutie raz za štart na rozhranie (dôvod alebo nič)
    let mut siet_strop: std::collections::HashMap<String, Option<&'static str>> =
        std::collections::HashMap::new();
    let mut siet_bez_gigabitu = false;
    // H300: televízor ukazuje iný vstup (CEC) – Domov čierny, kým sa televízor nevráti alebo nepríde kláves
    let mut iny_vstup = cec::InyVstup::default();
    let mut alr_vzorka: Option<(String, u64, u64)> = None;
    let mut alr_prepnuti = 0u32;
    // H303: poistka siete počas filmu (zásobník sa vyprázdňuje pri strope 100 Mb/s) a či gigabit zapol film
    let mut poistka_4k = crate::siet_4k::Poistka::default();
    let mut gigabit_filmu = false;
    let mut chyba_4k_ohlasena = false;
    // R170: čip siete bez kábla spí (podľa mena rozhrania)
    let mut kable: std::collections::HashMap<String, chlad::Kabel> = std::collections::HashMap::new();
    let mut kabel_hladani = 0u32;
    // R191: či je kábel zapojený, kým čip siete spí (zistené pri poslednom overení)
    let mut kabel_zapojeny: std::collections::HashMap<String, bool> = std::collections::HashMap::new();
    let mut periferie_teraz: Option<bool> = None;
    // R178: nepoužité radiče kariet odpojené od ovládača; R167: hlboký spánok jadier
    let mut radice_odpojene: Vec<radice::Radic> = Vec::new();
    let mut radice_stav: Option<bool> = None;
    // R239: Odroid C4 – jadro z hlbokého spánku nevstane: 24., 26. a 27. 11. zakaždým zamrzol do minúty po
    // zapnutí; 27. 11. detektor jadra: „Watchdog detected hard LOCKUP on cpu 3“ 22 s po zapnutí (firmvér BL31
    // Odroidu jadro nezobudí).
    // R262: X96 Max Plus (ten istý čip S905X3, iný firmvér) 27. 11. 21:18 rovnako: hlboký spánok zapnutý v 3:33,
    // o 15 s „Watchdog detected hard LOCKUP on cpu 0“, strážny časovač reštartoval, poistka na karte spánok
    // vypla. Spánok jadier je preto zakázaný na celom S905X3 (popis hardvéru amlogic,sm1).
    let sm1 = fs::read("/proc/device-tree/compatible")
        .is_ok_and(|c| c.split(|&b| b == 0).any(|x| x == b"amlogic,sm1"));
    let mut spanok_jadier = if model.contains("ODROID-C4") {
        SpanokJadier::Zakazany(
            "vypnutý na Odroid C4 – jadro z neho nevstane (3× zamrzol, jadro 3 neprebudené – hard LOCKUP; R239)"
                .into(),
        )
    } else if sm1 {
        SpanokJadier::Zakazany(
            "vypnutý na S905X3 – jadro z neho nevstane (X96 27. 11.: hard LOCKUP na jadre 0 15 s po zapnutí; R262)"
                .into(),
        )
    } else {
        SpanokJadier::Vypnuty
    };
    // R184: dlhý test hardvéru – záťaž, jej počty, najvyššia teplota a vypnutie po teste
    let stat_zataze = Arc::new(StatZataze::default());
    let mut zataznik: Option<Zataznik> = None;
    let mut max_teplota_zataze: Option<f64> = None;
    let mut vypnutie_po_teste = false;
    // R185: strážca linky HDMI (SCDC televízora) a ručný reštart linky (5× tlačidlo do 4 s)
    let mut ddc: Option<hdmi::Ddc> = None;
    let mut ddc_dalsi_pokus = Instant::now();
    let mut hdmi_stav: Option<hdmi::StavTv> = None;
    let mut hdmi_chyba: Option<String> = None;
    let mut hdmi_kontrola = Instant::now();
    let mut linka_stav = StavObrazu::Vypnuty;
    let mut linka_od = Instant::now();
    let mut restarty_linky: Vec<Instant> = Vec::new();
    let (mut hdmi_restartov, mut hdmi_oprav) = (0u32, 0u32);
    let mut stlacenia: std::collections::VecDeque<Instant> = std::collections::VecDeque::new();
    // H27: odozva ovládača v správcovi systému (čakanie stlačenia v jadre)
    let mut meranie_vstupu = crate::ovladac::MeranieVstupu::default();
    let mut rucny_restart = false;
    let (mut limit_hlaseny, mut hdmi_zamknuty) = (false, false);
    let straz_hdmi = novinka(&nastavenie, "straz_hdmi");
    // R184: človek sa krabičky dotkol (ovládač, klávesnica, ovládač TV) – až potom smie dlhý test zapnúť TV
    let mut clovek_bol = false;
    // H382: obraz u používateľa naštartoval do skúšanej verzie (reštart po nočnej aktualizácii, často z pohotovosti) –
    // televízor zapne (CEC `<Image View On>`) až človek, nie krabička sama o 3. v noci
    // (kontrola Fable 23. 12.): nastavenie z kľúča môže prísť až po 8 s (hľadá sa na pozadí v slučke) – preto sa
    // tichý štart rozhoduje v slučke znova (`po_aktualizacii` + nastavenie v tej chvíli, bez nastavenia = tichý)
    let po_aktualizacii = matches!(crate::aktualizacia::rezim(), crate::aktualizacia::Rezim::NaSkuske { .. });
    let tichy_start = nastavenie.as_ref().is_some_and(|(_, n)| n.pouzivatel) && po_aktualizacii;
    if tichy_start {
        hlas(
            "TV (H382): štart po aktualizácii – televízor zapne až človek (ovládač, televízor), nie krabička sama",
        );
    }
    let mut rusene = [false; chlad::FAZY.len()];
    let mut usb_spanok_od: Option<(u64, u64)> = None;
    let mut usb_nastavene: Vec<String> = Vec::new();
    let mut usb_spanok_zakazany = false;
    // H187 (O2): zariadenie USB spúšťacieho kľúča, ktoré pri úspore bdie; riadok o tom zberaču raz za štart
    let mut usb_kluc_bdie: Option<String> = None;
    let mut bdie_ohlasene = false;
    // H187 (O1): riadky jadra o USB a SCSI zberaču s obmedzením, stav spúšťacieho disku raz za 10 min, opakované
    // „meranie karty stojí“ a „záznam sa nepodarilo zapísať“ zberaču raz za 10 min
    let mut jadro_usb = crate::usb_kluc::Obmedzenie::default();
    let mut stav_kluca = crate::usb_kluc::SledovanieDisku::default();
    let mut stoji_zberacu = crate::usb_kluc::RazZaOkno::default();
    let mut zapis_zberacu = crate::usb_kluc::RazZaOkno::default();
    // R191: koľko zariadení stromu USB smie spať a stav času spánku pri zapnutí
    let mut usb_strom = 0usize;
    // R191 počas hybridu: klávesnica a myš bdia (03 RPi 3 B+ 30. 11.: lacná USB klávesnica sa z uspania po 4 s
    // nezobudila, ale odpojila – nový event už hybrid nevidí; s `usb_strom=nie` písanie išlo)
    let mut usb_strom_hybrid = false;
    let mut usb_strom_od: Option<(u64, u64)> = None;
    // R192: zariadenia priamo na koreňovom porte – keď spia, radič USB neposiela mikrorámce
    let mut usb_zbernica_od: Option<(u64, u64)> = None;
    // R201: koreňové rozbočovače (xHCI) – spia, keď stojí celá zbernica
    let mut usb_koren_od: Option<(u64, u64)> = None;
    let mut obrazovka_zmenena = false;
    let mut pokus = false;
    // R192: fáza pokusu dovoľuje spánok siete s káblom (mimo pokusu vždy)
    let mut siet_spi_faza = true;
    // R224: posledná vlastná zmena siete (rýchlosť, periférie) – zmeny spojenia vtedy nie sú výpadky
    let mut zmena_siete: Option<Instant> = None;
    let mut periferie_pre_eee: Option<bool> = None;
    // R215: práca s úložiskami na pozadí – hlavná slučka (strážny časovač) nikdy nečaká na kartu ani kľúč
    let mut hladanie_nastavenia: Option<uloziska::Cakanie<Option<(String, NastavenieZariadenia)>>> = None;
    // H418: nastavenie sa našlo až v slučke (raz za beh)
    let mut neskore_nastavenie = false;
    let mut hladanie_nosicov: Option<uloziska::Cakanie<Vec<String>>> = None;
    let mut nosice: Option<Vec<String>> = None;
    let mut pozadie: Vec<uloziska::Cakanie<()>> = Vec::new();
    let mut pokus_zastaveny = false;
    let mut faza_teraz: Option<usize> = None;
    let mut zobrazeny_chlad: Option<obrazovka::Chlad> = None;
    let mut prekreslit = false;
    // R162, R163: merač pamäte (počítadlá radiča DDR) a merač budení
    // merač sa otvára len na krátke okná (R176) – tu sa len zistí, či ho jadro má
    // R183: merač pamäte sa pri štarte neotvára (otvorenie a zatvorenie zapne a vypne monitor radiča pamäte
    // DDR, ktorý ovplyvňuje čítanie obrazu); stačí, že ho jadro má – otvorí sa len v oknách tepelného pokusu
    let merac_pamate_je = novinka(&nastavenie, "merac_pamate")
        && Path::new("/sys/bus/event_source/devices/meson_ddr_bw").exists();
    hlas(&format!(
        "merač pamäte: {}",
        if merac_pamate_je {
            "áno – tok DDR podľa častí čipu, okno 2 s raz za minútu (nie pri plnom obraze)"
        } else {
            "nie je (iný čip alebo jadro bez neho)"
        }
    ));
    let mut okno_pamate: Option<(pamat::MeracPamate, Instant, [u64; 5])> = None;
    let mut posledne_okno: Option<Instant> = None;
    let mut tok_pamate: Option<pamat::Tok> = None;
    let mut tok_zobrazeny: Option<(Instant, pamat::Tok)> = None;
    let mut pamat_pri_zazname = pamat::SumaToku::default();
    let mut pamat_fazy: Vec<(usize, pamat::SumaToku)> = Vec::new();
    let mut budenia_pri_zazname: Option<(Instant, Vec<(String, u64)>)> = None;
    let mut ochrana_pamate = false;
    // R181: vlastný ovládač CEC – televízor a krabička sa dohovoria cez HDMI (otvára sa v slučke, keď je
    // známe nastavenie a jadro má adaptér /dev/cec0)
    let mut cec: Option<cec::Cec> = None;
    let mut cec_stav = String::from("zatiaľ neotvorené");
    let mut cec_dalsi_pokus_s = 5.0;
    let mut cec_obraz: Option<StavObrazu> = None;
    // R203: kedy krabička naposledy budila televízor (kontrola, či sa ozval)
    let mut tv_budenie_od: Option<Instant> = None;
    // televízor išiel spať – obraz krabičky sa vypne, kým sa niekto neozve
    let mut tv_spi = false;
    // A8 (4. 12. 2026): kedy prišlo tlačidlo Vypnúť z Domova – obraz vypnutý ako po nečinnosti, kým sa niekto neozve
    let mut vypnute_z_domova: Option<Instant> = None;
    // H382: posledné nové stlačenie (ovládač, klávesnica, ovládač TV, kláves robota, výber vstupu na TV, nové
    // zariadenie) – nie pustenie klávesu, opakovanie pri držaní ani kód prijímača IR bez stlačenia; tie predtým
    // vypnutý obraz hneď znova zapli (skúška 23. 12.: po „Jen vypnout obraz“ ostal Domov)
    let mut posledne_stlacenie: Option<Instant> = None;
    // R166: takt obvodu obrazu podľa potreby (vlastný ovládač jadra)
    let mut takt_vpu = if tv && novinka(&nastavenie, "takt_obrazu") { TaktVpu::otvor() } else { None };
    // H260: stav rovín z debugfs pre takt VPU pri zapnutom obraze (najviac raz za 5 s, pri zmene obrazu hneď)
    let mut stav_rovin = StavRovinVpu::default();
    if let Some(t) = &takt_vpu {
        hlas(&format!("takt VPU: {} MHz – riadi ho KLÍČ (R166)", t.teraz.unwrap_or(0)));
    }
    let mut vytazenie = Vytazenie::nove();
    let mut kmsg = Hlasenia::otvor(&model);
    let mut straz_sd = radice::StrazSd::default();
    // R235: chyby čítania z karty SD – nižší takt
    let mut straz_citania = radice::StrazCitania::default();
    kmsg.citaj();
    let mut usb_ozivene = false;
    // R165: hardvérový dekodér videa – výsledky skúšky (vlákno) a či už bežala
    let video_riadky: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    // R223: meranie vlastného dekodéra HEVC (spolu s prvým pokusom na zariadení)
    let hevc_riadky: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    // A13, R6: samomeranie dekódovania zvuku (prúd D) – po meraní HEVC v tom istom vlákne
    let meranie_zvuku_riadky: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let mut internet_spusteny = false;
    let mut server_spusteny = false;
    // R279: druhý oddiel karty na krabičkách – raz za štart, po dobehnutí merania
    let mut druhy_oddiel_skuseny = false;
    // R244: vlákna skúšok (video, zvuk, HEVC) – záverečný záznam rýchlej skúšky počká, kým dobehnú; H67: pri odklade
    // ich kláves preruší a zopakujú sa pri ďalšej nečinnosti
    // H281: strop na energeticky najúčinnejšom takte (TV krabičky; prepínač najucinnejsi_takt)
    let ucinny_tv = je_tv_krabicka(&model);
    let takty_ucinne = hw.takty();
    // H347: S905X3 (X96 Max Plus, Odroid C4) – dno filmu človeka (2 jadrá, pod 68 °C aspoň 1608 MHz)
    let s905x3 = crate::strazca::je_s905x3(&model);
    let mut dno_filmu = if teplo_pouzivatela {
        crate::strazca::DnoFilmuCloveka::pre_pouzivatela()
    } else {
        crate::strazca::DnoFilmuCloveka::default()
    };
    // H400: film človeka bez jemného brzdenia (len režim používateľa na S905X3) – plný výkon pod 90 °C
    let mut plny_vykon = crate::strazca::PlnyVykonFilmu::default();
    // H353: poistka horúčavy (len režim používateľa) a riadok zdroja regulácie `TEPLO_RIADI`
    // H357: tvrdá brzda nad poistkou (3. zásah za 30 min alebo ≥ 100 °C → stop a 10 min chladenia, ≥ 105 °C vypnutie)
    let mut poistka_horucavy = crate::strazca::BrzdaHorucavy::default();
    let mut teplo_riadi_posledny: Option<(Instant, &'static str)> = None;
    let mut poistka_zasahov: u64 = 0;
    let mut otazka_horucavy: Option<u64> = None;
    // H355: oznam „krabička nemá pripojenie k sieti“ (len režim používateľa, Domov len na 64-bitových doskách)
    #[cfg(target_pointer_width = "64")]
    let (mut oznam_bez_siete, mut otazka_bez_siete, mut oznamov_bez_siete, mut bez_siete_na_kluci) =
        (crate::siet_bez_spojenia::OznamBezSiete::default(), None::<u64>, 0u64, false);
    // H364: otázka „Posielať hlásenia o poruchách?“ pri úplne prvom štarte – len PID 1 s televízorom v režime
    // používateľa, keď Zapisovač otázku zapol (`hlasenia_von=ano` v SKLENIK.TXT) a na krabičke ešte nikto neodpovedal
    #[cfg(target_pointer_width = "64")]
    let mut otazka_hlaseni = {
        let (o, r) = crate::hlasenia_von::OtazkaSuhlasu::pri_starte(
            tv && nastavenie.as_ref().is_some_and(|(_, n)| n.pouzivatel),
            nastavenie.as_ref().and_then(|(_, n)| n.hlasenia_von),
            nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/")),
            ID_OTAZKY_HLASENI,
        );
        r.iter().for_each(|r| hlas_aj_zberacu(r));
        o
    };
    // H359: automatická voľba sieťového popisu hardvéru X96 (gbit / 100 Mb/s) – raz za štart, v každom režime
    #[cfg(target_pointer_width = "64")]
    let mut popis_x96 = crate::siet_popis_x96::Automat::default();
    #[cfg(target_pointer_width = "64")]
    let sada_h262 =
        crate::jadro_amlogic::sada_z_cmdline(&prikazovy_riadok) != crate::jadro_amlogic::Sada::Koren;
    if teplo_pouzivatela {
        // H400: brzdenie od 78 °C a núdza od 79 °C platia len mimo filmu človeka; film pod 90 °C na plnom výkone
        hlas_aj_zberacu(&format!(
            "TEPLO_RIADI riadi=max(cip,ddr) ciel={:.0} strop={:.0} brzdenie_od={:.0} nudza_od={:.0} \
             dno_mhz=1608/{} poistka={:.0}C/{:.0}s film_cloveka=plny_vykon_pod_{:.0}C navrat_pod={:.0}C \
             (H353 – režim používateľa; H400 – brzdenie a núdza len mimo filmu)",
            profil.ciel,
            profil.strop,
            profil.strop - crate::strazca::BRZDENIE_POD_STROPOM,
            profil.strop - 3.0,
            crate::strazca::DNO_BRZDENIA_POUZIVATEL_KHZ / 1000,
            crate::strazca::POISTKA_HORUCAVY_C,
            crate::strazca::POISTKA_HORUCAVY_S,
            crate::strazca::POISTKA_HORUCAVY_C,
            crate::strazca::NAVRAT_PLNEHO_VYKONU_C
        ));
        // H357: kritický bod jadra (dtb `cpu-critical`, `ddr-critical`) – do denníka, čo krabička naozaj má
        let body = crate::strazca::kriticke_body(Path::new("/sys/class/thermal"));
        let body = if body.is_empty() {
            "ziadny".to_string()
        } else {
            body.iter().map(|(z, t)| format!("{z}:{t:.0}")).collect::<Vec<_>>().join(",")
        };
        // H400: aj do čiernej skrinky (značka TEPLO_BRZDA) – jemné brzdenie filmu človeka vypnuté
        hlas_aj_zberacu(&format!(
            "TEPLO_BRZDA kriticky_bod_jadra={body} stop={:.0}C|{}x/{:.0}min chladenie={:.0}min vypnutie={:.0}C \
             jemne_brzdenie=vypnute plny_vykon_pod={:.0}C brzda_4k=vypnuta (H357, H400)",
            crate::strazca::BRZDA_HNED_C,
            crate::strazca::BRZDA_ZASAHOV,
            crate::strazca::BRZDA_OKNO_S / 60.0,
            crate::strazca::BRZDA_CHLADENIE_S / 60.0,
            crate::strazca::VYPNUTIE_HORUCAVOU_C,
            crate::strazca::POISTKA_HORUCAVY_C
        ));
    }
    let mut ucinny_hlaseny = false;
    let mut skuska_videa = crate::odklad_merania::Skuska::default();
    let mut skuska_zvuku = crate::odklad_merania::Skuska::default();
    let mut skuska_hevc = crate::odklad_merania::Skuska::default();
    // R247: zberač meraní zapnutý (alebo ohlásené, že karta nemá kľúč)
    let mut zber_ohlaseny = false;
    // R226: skúšobný tón cez HDMI
    let zvuk_riadky: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    // H67: stav obrazu TV podľa nečinnosti z posledného kroku správcu chladu (vypnutý obraz = nečinnosť pre meranie)
    let mut stav_obrazu_tv: Option<StavObrazu> = None;
    let mut bez_teploty_hlasene = false;
    let mut teplota = hw.teplota();
    let mut posledny_krok = Instant::now();
    let mut dalsi_krok = Instant::now();
    let mut posledny_supis = Instant::now();
    let mut udalost = false;
    // vlákno F (R409–R411): hybridný obraz – cudzia aplikácia zo súboru HYBRID.TXT na nosiči (dočasne do Domova)
    let mut hybrid = crate::hybrid::Riadenie::nove();
    // F7 (1. 12.): riadok strážcu počas hybridu – kedy naposledy a od kedy hybrid beží
    let mut strazca_hybridu: Option<(Instant, Instant)> = None;
    // A6: skúška prehrávania filmu (obraz na KMS bez kopírovania) – raz po štarte, v samostatnom procese
    #[cfg(target_pointer_width = "64")]
    let mut film = crate::prehravac::Riadenie::nove();
    #[cfg(not(target_pointer_width = "64"))]
    let mut film = BezFilmu;
    // A8: domovská obrazovka TV (Domov) – `domov=ano` v SKLENIK.TXT, samostatný proces `klic --tv`
    #[cfg(target_pointer_width = "64")]
    let mut tv_domov = crate::tv_obrazovka::RiadenieTv::nove();
    #[cfg(not(target_pointer_width = "64"))]
    let mut tv_domov = BezFilmu;
    // H318: klon karty priamo v krabičke – nový disk USB, otázka v Domove, kópia s kontrolným súčtom (len pri Domove)
    #[cfg(target_pointer_width = "64")]
    let mut klon = crate::klon::linux::KlonVKlici::novy(nastavenie.as_ref().map(|(c, _)| c.as_str()));
    // H376: vypnutie krabičky človekom – tlačidlo napájania (ponuka) a Nastavenia → Vypnúť krabičku (otázky v Domove);
    // `napajanie_stlacene` = stlačené tlačidlo napájania od posledného kroku (bol obraz zapnutý?)
    #[cfg(target_pointer_width = "64")]
    let mut vypnutie = crate::vypnutie::Vypnutie::default();
    #[cfg(target_pointer_width = "64")]
    let mut napajanie_stlacene: Option<bool> = None;
    // H322: otázka na TV pred skutočnou opravou FAT, ktorú našla kontrola karty pri štarte
    #[cfg(target_pointer_width = "64")]
    let mut otazka_karty = crate::kontrola_karty::OtazkaOpravy::nova();
    // H301, H308: Hýfa (`hyfa=ano`, `robot=ano`) – samostatný proces `hyfa`, klávesy cez Domov ako ovládač TV
    #[cfg(target_pointer_width = "64")]
    let mut hyfa = crate::hyfa::RiadenieHyfy::nove();
    #[cfg(target_pointer_width = "64")]
    hyfa.strazny_casovac(strazny.is_some());
    // H334: Hýfa na diaľku (`hyfa_krabicky=` v HYFA.TXT) – účinný režim, strážca obrazu (bez TV a umelého monitora
    // len sledovanie), riadok `HYFA rezim` pri zmene
    #[cfg(target_pointer_width = "64")]
    let mut straz_obrazu = crate::hyfa::StrazObrazu::default();
    #[cfg(target_pointer_width = "64")]
    let mut zmena_rezimu = crate::hyfa::ZmenaRezimu::default();
    // H317: tepelná rezerva Hýfy a odomykanie zdrojov so štítom (v tieni, riadi len `hyfa_odomykanie=ano`)
    #[cfg(target_pointer_width = "64")]
    let mut hyfa_teplo = crate::hyfa_teplo::TepelnaRezerva::nova();
    #[cfg(target_pointer_width = "64")]
    let start_hyfa_teplo = Instant::now();
    // H317: základ chladenia na karte (MERANIA/HYFA_CHLADENIE.TXT) – načíta sa raz, zapíše pri zmene.
    // H396: čítanie karty vo vlákne (hlavná slučka kartu nepripája – pripojenie, odpojenie a sync), výsledok
    // prevezme ďalší krok slučky
    #[cfg(target_pointer_width = "64")]
    let mut hyfa_zaklad_nacitany = false;
    #[cfg(target_pointer_width = "64")]
    let mut hyfa_zaklad_z_karty: Option<std::sync::mpsc::Receiver<Option<String>>> = None;
    // H334b: jednotné nastavenie karty – chýbajúce `domov=ano` a `hyfa=ano` (zapnutá zberačom) do SKLENIK.TXT
    #[cfg(target_pointer_width = "64")]
    let mut jednotne = crate::jednotne_nastavenie::Jednotne::nove(start);
    // H317: denný súhrn zdravia Hýfou (`HYFA zdravie …`)
    #[cfg(target_pointer_width = "64")]
    let mut hyfa_zdravie = crate::hyfa_zdravie::ZdravieDna::novy();
    #[cfg(target_pointer_width = "64")]
    let mut hyfa_zdravie_krok = Instant::now();
    #[cfg(target_pointer_width = "64")]
    let verzia_jadra = crate::hyfa_zdravie::verzia_jadra();
    // H317: servis aktualizácií Hýfou (chladný čas, zdravie pred a po, návrat k predošlej verzii)
    #[cfg(target_pointer_width = "64")]
    let mut hyfa_servis = crate::hyfa_aktualizacia::ServisAktualizacii::novy();
    // H328: posudok zdravia skúšanej verzie (Domov beží, obraz, bez pádu) – potvrdenie R264 naň čaká
    #[cfg(target_pointer_width = "64")]
    let mut zdravie_verzie = crate::zdravie_verzie::Posudzovatel::novy();
    #[cfg(target_pointer_width = "64")]
    let mut zdravie_verzie_krok = Instant::now();
    // H328: odkedy Domov beží súvisle (stav „pred“ pre najbližšiu aktualizáciu)
    #[cfg(target_pointer_width = "64")]
    let mut domov_bezi_od: Option<Instant> = None;
    #[cfg(target_pointer_width = "64")]
    let mut s_servis_krok = Instant::now();
    #[cfg(target_pointer_width = "64")]
    let mut hyfa_pady = 0u32;
    #[cfg(target_pointer_width = "64")]
    let mut hyfa_chyby_io = crate::diagnostika_uloziska::ChybyIo::default();
    // H317: denná záloha nastavení a kontrola dátovej časti (oprava len po potvrdení človekom)
    #[cfg(target_pointer_width = "64")]
    let mut hyfa_udrzba = crate::hyfa_oprava::UdrzbaUloziska::nova();
    #[cfg_attr(not(target_pointer_width = "64"), allow(unused_mut))]
    let mut hyfa_odomknute = crate::hyfa_teplo::Povolene::default();
    // H35: opakovanie podržaného klávesu (evdev hodnota 2) – len navigačné, bez hromadenia
    let mut opakovanie_klavesov = crate::ovladac::OpakovanieKlavesov::default();
    // H70: stlačenia z prijímača IR zlúčené jadrom (počet od štartu a posledný riadok záznamu)
    let mut zlucenych_ir: u64 = 0;
    let mut posledne_hlasenie_ir: Option<Instant> = None;
    // H73: tlačidlá hlasitosti – CEC na TV (AV prijímač), inak softvér v prehrávači (Domov)
    let mut hlasitost = crate::hlasitost::RiadenieHlasitosti::new(novinka(&nastavenie, "hlasitost_cec"));
    // H137: Domov v pokoji – riadok DOMOV_POKOJ (teplota, takt, jadrá, prebudenia, roviny) raz za 60 s
    let mut domov_pokoj = crate::domov_pokoj::DomovPokoj::nove();
    // H242: minútová história teploty a vyťaženia (obrazovka Stav krabičky) – plní ju krok strážcu nižšie, žiadny
    // časovač navyše; pri novej vzorke (raz za minútu) zápis do `/run` (tmpfs, ~6 KiB)
    let mut historia = crate::historia_stavu::HistoriaStavu::nova();
    // H284: nočný tepelný pokus (návrh H281) – voľba, automat, zásah do hardvéru, stav obrazu a nový bod strážcu
    let mut nocny: Option<crate::nocny_pokus::NocnyPokus> = None;
    let mut nocny_zasah: Option<crate::nocny_zasah::Zasah> = None;
    let mut nocny_volba: Option<crate::nocny_pokus::Volba> = None;
    let mut nocny_obraz_tmavy = false;
    let mut nocny_nova_teplota = false;
    let nocny_od = Instant::now();
    // H287: plánovanie práce podľa tepla (predchladenie) – po filme a pri detaile filmu práca Domova na pozadí čaká
    // (súbor v `/run`), potom ide v dávkach; riadky PREDCHLADENIE (aj teplota štartu každého filmu); SKLENIK.TXT
    // `predchladenie=nie` vypne držanie (riadok štartu filmu ostáva – porovnanie A/B)
    let mut predchladenie = crate::predchladenie::Predchladenie::nove(profil.ciel);
    let mut predchladenie_drzi: Option<u32> = None;
    if tv {
        let _ = crate::predchladenie::zapis_v(Path::new(crate::predchladenie::SUBOR), None);
    }
    if pid1 && let Some(r) = fazy_startu.faza("slucka", hore_ms()) {
        hlas(&r);
    }
    // H373: pomalé úseky hlavnej slučky, kým nenabehne Domov (riadky `START_FAZA faza=slucka_…`)
    let mut stopky = crate::start_obraz::StopkyKroku::nove(hore_ms());
    if !pid1 || skuska {
        stopky.vypni();
    }
    // H373: obrazovka štartu – posledné nakreslené (text, hotových fáz, tep)
    let mut zobrazeny_start: Option<(crate::start_obraz::TextStartu, usize, u64)> = start_pri_otvoreni;
    loop {
        stopky.zaciatok(hore_ms());
        // H137: prebudenia hlavnej slučky (riadok DOMOV_POKOJ `slucka_s`)
        domov_pokoj.prebudenie();
        // krok strážcu: v pokoji každé 4 s, inak každú sekundu (udalosti ho neurýchľujú – sklon teploty
        // sa počíta z rovnomerných krokov)
        if Instant::now() >= dalsi_krok {
            let dt = posledny_krok.elapsed().as_secs_f64().max(0.001);
            posledny_krok = Instant::now();
            teplota = hw.teplota();
            // H353: režim používateľa – riadiaca teplota max(čip, DDR); `hw.teplota()` je už najvyššia zo všetkých
            // zón (aj ddr-thermal), čip zvlášť (thermal_zone0) len pre riadok `TEPLO_RIADI`
            if teplo_pouzivatela {
                let ddr = teplota_pamate();
                teplota = crate::strazca::riadiaca_teplota(teplota, ddr);
                crate::cierna_skrinka::teplota(teplota, dt);
                let cip = citaj("/sys/class/thermal/thermal_zone0/temp")
                    .and_then(|t| t.parse::<f64>().ok())
                    .map(|m| m / 1000.0);
                // H360: hodinové teploty čipu a DDR – podrobné meranie prvých 14 dní (čierna skrinka)
                crate::hlasenia_von::teploty(cip, ddr);
                let zdroj = crate::strazca::zdroj_riadenia(cip, ddr);
                let perioda = if tv_domov.prehrava() { 60 } else { 600 };
                let treba = teplo_riadi_posledny.is_none_or(|(kedy, z)| {
                    kedy.elapsed() >= Duration::from_secs(perioda)
                        || (z != zdroj && kedy.elapsed().as_secs() >= 60)
                });
                if treba {
                    teplo_riadi_posledny = Some((Instant::now(), zdroj));
                    let c = |x: Option<f64>| x.map_or("-".to_string(), |v| format!("{v:.1}"));
                    hlas_aj_zberacu(&format!(
                        "TEPLO_RIADI riadi=max(cip,ddr) cip={} ddr={} riadiaca={} zdroj={zdroj} film={} \
                         nad90_s={} (H353)",
                        c(cip),
                        c(ddr),
                        c(teplota),
                        if tv_domov.prehrava() { "ano" } else { "nie" },
                        c(poistka_horucavy.nad_prahom_s(start.elapsed().as_secs_f64()))
                    ));
                }
            }
            // H357: čierna skrinka – zápis najviac raz za 10 min a len mimo filmu; H405: naliehavý riadok (chyba, pád,
            // poistka) do minúty
            crate::cierna_skrinka::krok(film.bezi() || hybrid.bezi() || tv_domov.prehrava());
            // H378: jemnejšie úseky kroku strážcu (vlastník 23. 12.: úsek „strazca“ prvého kroku trval 5 s)
            if let Some(r) = stopky.bod("strazca_teplota_skrinka", hore_ms()) {
                hlas(&r);
            }
            // H287: predchladenie – krok automatu (film z Domova, z USB kľúča aj hybrid; teplota strážcu)
            if tv {
                let k = predchladenie.krok(
                    posledny_krok,
                    teplota,
                    film.bezi() || hybrid.bezi() || tv_domov.prehrava(),
                    novinka(&nastavenie, "predchladenie"),
                );
                for r in &k.riadky {
                    hlas_aj_zberacu(r);
                }
                if k.drzat != predchladenie_drzi {
                    let cesta = Path::new(crate::predchladenie::SUBOR);
                    if let Err(e) = crate::predchladenie::zapis_v(cesta, k.drzat) {
                        hlas(&format!("PREDCHLADENIE chyba_zapisu={e}"));
                    }
                    predchladenie_drzi = k.drzat;
                }
            }
            let v = vytazenie.krok();
            vytazenie_teraz = v;
            if historia.krok(posledny_krok, teplota, v) {
                let _ = historia.zapis(Path::new(crate::historia_stavu::SUBOR));
            }
            // R123: odhad okolia z minútových priemerov; R125: predpoveď ustálenej teploty pre strážcu
            if let Some(t) = teplota {
                okolie.krok(uptime().unwrap_or(0.0), t, v);
            }
            let stav_okolia = okolie.stav();
            regulator.nastav_predpoved(stav_okolia.ustalena);
            // R126: horúce okolie – šetrí sa aj nečinnosť (raz za beh; nečinný príkon sa zmení → prepočet)
            // počas tepelného pokusu sa nemení nič okrem fáz (R160 – porovnanie musí byť čisté)
            // H284: ani počas nočného tepelného pokusu
            let pokus_bezi =
                (pokus && faza_teraz.is_some()) || nocny_zasah.as_ref().is_some_and(|z| z.aktivny());
            if pid1 && !skuska && !uspora && !pokus_bezi && stav_okolia.prostredie.horuce() {
                uspora = true;
                regulator.nastav_usporu(true);
                hlas(&format!(
                    "okolie {}: {} – úsporný režim (nečinnosť na úspornej úrovni{})",
                    stav_okolia.okolie.map_or("?".into(), |o| format!("≈ {o:.0} °C")),
                    stav_okolia.prostredie.slovo(),
                    if siet_uspora(&nastavenie) {
                        ", Ethernet bez gigabitu"
                    } else {
                        "; linka bez zmeny – H347"
                    }
                ));
                // TV krabička má sieť podľa potreby (R159) – rýchlosť riadi tá
                for r in supis.siet.iter().filter(|r| {
                    siet_uspora(&nastavenie)
                        && !tv
                        && !r.bezdrotove
                        && r.rychlost_mbs.is_some_and(|v| v >= 1000)
                }) {
                    // H347: bez `siet_uspora=ano` sa linka za behu nemení
                    match sys::ethernet_bez_gigabitu(&r.meno) {
                        Ok(true) => {
                            hlas(&format!("sieť {}: ponúka už len 10/100 Mb/s (menej tepla)", r.meno))
                        }
                        Ok(false) => {}
                        Err(e) => {
                            hlas(&format!("sieť {}: obmedzenie na 100 Mb/s sa nepodarilo: {e}", r.meno))
                        }
                    }
                }
                okolie.prekalibruj();
            }
            let uroven = match teplota {
                Some(t) => regulator.krok_s_vytazenim(t, dt, v),
                // R99: snímač teploty bol, ale nedá sa prečítať (napr. zlyhal firmvér) – nevieme, že je
                // chladno, preto bezpečný režim: strážca znižuje výkon, akoby bolo nad stropom
                None if !hw.snimace.is_empty() => {
                    if !bez_teploty_hlasene {
                        hlas("teplotu sa nepodarilo prečítať – bezpečný režim (nižší výkon)");
                        bez_teploty_hlasene = true;
                    }
                    regulator.krok(regulator.profil().strop + 5.0, dt)
                }
                None => regulator.uroven(),
            };
            // H86: chladné prehrávanie – poistka (hostiteľ už neprehráva, prehrávač mlčí), strop a dno počas filmu;
            // v núdzi pod stropom (teplota pri strope − 3 °C alebo neznáma) len strop – bezpečnosť má prednosť
            if let Some(c) = chladne.as_mut()
                && let Some(t) = c.poistka(film.bezi() || tv_domov.prehrava(), Instant::now())
            {
                hlas_aj_zberacu(&t);
                zapis_chladne(c);
            }
            // H317: 4 jadrá pri filme – len odomknuté Hýfou (inak `JADIER_PRI_FILME`)
            if let Some(c) = chladne.as_mut() {
                c.nastav_vsetky_jadra(hyfa_odomknute.jadra4);
            }
            // H347: film človeka (Domov prehráva) – nie počas skúšok ani záťaže dlhého testu
            let film_cloveka = tv_domov.prehrava()
                && zataznik.is_none()
                && !(skuska_videa.bezi() | skuska_zvuku.bezi() | skuska_hevc.bezi());
            // H357: počas chladenia po tvrdej brzde dno filmu neplatí – strážca smie ísť na minimum
            let chladi = teplo_pouzivatela && poistka_horucavy.chladi(start.elapsed().as_secs_f64());
            // H400 (vlastník 23. 12. 21:37 „vypni“): režim používateľa na S905X3 – film človeka pri známej riadiacej
            // teplote pod 90 °C na plnom výkone (regulátor ani chladné prehrávanie neuberú, dno filmu nič nemení); od
            // 90 °C a pri neznámej teplote doterajšie brzdenie, späť pod 88 °C. Netepelný strop H281 nižšie ostáva.
            let plny = teplo_pouzivatela && plny_vykon.krok(film_cloveka, chladi, teplota);
            let uroven = crate::strazca::uroven_filmu(plny, &regulator, uroven, chladne.as_ref());
            // H281 (návrh H283 #1): strop na energeticky najúčinnejšom takte 1608 MHz – TV krabička, mimo odozvy klávesu (2 s), nie
            // počas skúšok (R248 naplno) ani záťaže dlhého testu (porovnateľnosť meraní)
            // H317: Hýfa smie strop odomknúť len pri zmerane lepšom chladení a `hyfa_odomykanie=ano`
            let uroven = if ucinny_tv
                && novinka(&nastavenie, "najucinnejsi_takt")
                && !hyfa_odomknute.takt1908
                && zataznik.is_none()
                && !(skuska_videa.bezi() | skuska_zvuku.bezi() | skuska_hevc.bezi())
            {
                let k = crate::strazca::strop_najucinnejsieho_taktu(
                    uroven,
                    &takty_ucinne,
                    hw.jadier(),
                    posledna_aktivita.elapsed().as_secs_f64(),
                );
                if k.takt_khz != uroven.takt_khz && !ucinny_hlaseny {
                    ucinny_hlaseny = true;
                    hlas(&format!(
                        "strážca: energeticky najúčinnejší takt – mimo odozvy klávesu najviac {} MHz namiesto {} MHz (H281)",
                        k.takt_khz / 1000,
                        uroven.takt_khz / 1000
                    ));
                }
                k
            } else {
                uroven
            };
            // H347: S905X3 – film človeka (Domov prehráva) nikdy pod 2 jadrá a pod začiatkom brzdenia (strop − 4 °C =
            // 68 °C) aspoň 1608 MHz; nie počas skúšok ani záťaže dlhého testu. H400: v režime používateľa len od 90 °C
            // a pri neznámej teplote (pod 90 °C má film najvyššiu úroveň – `plny`)
            let uroven = if s905x3 {
                let brzdi_pred = dno_filmu.brzdi();
                // H400: pri plnom výkone dno filmu nič nemení (a jeho brzdenie od 78 °C sa nezačne)
                let k = dno_filmu.obmedz(
                    uroven,
                    &takty_ucinne,
                    hw.jadier(),
                    teplota,
                    profil,
                    film_cloveka && !chladi && !plny,
                );
                if film_cloveka && dno_filmu.brzdi() != brzdi_pred {
                    let pravidlo = if teplo_pouzivatela {
                        format!(
                            "{}, plný výkon späť pod {:.0} °C",
                            crate::strazca::POZNAMKA_H400,
                            crate::strazca::NAVRAT_PLNEHO_VYKONU_C
                        )
                    } else {
                        format!(
                            "H347 – dno 1608 MHz pod {:.0} °C",
                            profil.strop - crate::strazca::BRZDENIE_POD_STROPOM
                        )
                    };
                    hlas_aj_zberacu(&format!(
                        "FILM_DNO brzdi={} teplota={} jadra={} takt_mhz={} ({pravidlo})",
                        if dno_filmu.brzdi() { "ano" } else { "nie" },
                        teplota.map_or("-".to_string(), |t| format!("{t:.1}")),
                        k.jadra,
                        k.takt_khz / 1000,
                    ));
                }
                // H353: poistka horúčavy – 90 °C dlhšie ako 60 s → film na pauzu (kláves Pauza – len pozastaví,
                // nikdy nepustí) a oznam na TV (panel Domova). H357: tvrdá brzda – 3. zásah za 30 min alebo ≥ 100 °C →
                // film stop (kláves Domov – Domov film vždy zastaví, aj živú stanicu) a 10 min chladenia; ≥ 105 °C
                // riadené vypnutie; kritický bod jadra (110 °C) ostáva
                if teplo_pouzivatela {
                    let teraz_s = start.elapsed().as_secs_f64();
                    let t_txt = teplota.map_or("-".to_string(), |t| format!("{t:.1}"));
                    match poistka_horucavy.krok(teplota, film_cloveka, teraz_s) {
                        crate::strazca::ZasahHorucavy::Nic => {}
                        crate::strazca::ZasahHorucavy::Pauza => {
                            poistka_zasahov += 1;
                            tv_domov.klaves(KLAVES_PAUZA);
                            // otvorený (alebo ešte neukázaný) oznam sa len obnoví – to isté id
                            let id = *otazka_horucavy.get_or_insert(ID_OZNAMU_HORUCAVY + poistka_zasahov);
                            tv_domov.otazka(
                                &crate::otazka::Otazka::nova(id, crate::strazca::DRUH_OZNAMU_HORUCAVY)
                                    .riadok(),
                            );
                            hlas_aj_zberacu(&format!(
                                "TEPLO_POISTKA teplota={t_txt} nad={:.0}C dlhsie_ako={:.0}s film=pauza oznam=TV \
                                 zasah={} za_30_min={} (H353)",
                                crate::strazca::POISTKA_HORUCAVY_C,
                                crate::strazca::POISTKA_HORUCAVY_S,
                                poistka_zasahov,
                                poistka_horucavy.zasahov_v_okne(teraz_s)
                            ));
                            crate::cierna_skrinka::udalost(crate::cierna_skrinka::Udalost::ZasahPoistky);
                        }
                        crate::strazca::ZasahHorucavy::Stop(dovod) => {
                            poistka_zasahov += 1;
                            tv_domov.klaves(KLAVES_DOMOV);
                            // starý oznam (pauza) zavrieť, nový oznam chladenia so zostávajúcimi minútami
                            if let Some(id) = otazka_horucavy.take() {
                                tv_domov.otazka(&crate::otazka::riadok_zavri(id));
                            }
                            let minut = poistka_horucavy.zostava_min(teraz_s).unwrap_or(1);
                            let id = ID_OZNAMU_HORUCAVY + poistka_zasahov;
                            otazka_horucavy = Some(id);
                            tv_domov.otazka(
                                &crate::otazka::Otazka::nova(id, crate::strazca::DRUH_OZNAMU_CHLADENIA)
                                    .s("minut", minut)
                                    .riadok(),
                            );
                            hlas_aj_zberacu(&format!(
                                "TEPLO_BRZDA teplota={t_txt} dovod={} film=stop chladenie_min={minut} oznam=TV \
                                 zasah={poistka_zasahov} (H357)",
                                dovod.slovo()
                            ));
                            crate::cierna_skrinka::udalost(crate::cierna_skrinka::Udalost::StopBrzdy);
                        }
                        crate::strazca::ZasahHorucavy::KoniecChladenia => {
                            if let Some(id) = otazka_horucavy.take() {
                                tv_domov.otazka(&crate::otazka::riadok_zavri(id));
                            }
                            hlas_aj_zberacu(&format!(
                                "TEPLO_BRZDA teplota={t_txt} chladenie skončilo – normál (H357)"
                            ));
                        }
                        crate::strazca::ZasahHorucavy::Vypnut => {
                            let d = format!(
                                "TEPLO_BRZDA teplota={t_txt} nad={:.0}C – riadené vypnutie krabičky (H357)",
                                crate::strazca::VYPNUTIE_HORUCAVOU_C
                            );
                            hlas_aj_zberacu(&d);
                            crate::cierna_skrinka::udalost(crate::cierna_skrinka::Udalost::VypnutieHorucavou);
                            crate::aktualizacia::riadene_vypnutie(&d);
                        }
                    }
                }
                k
            } else {
                uroven
            };
            // H285: sieť počas filmu – riadok `FILM_SIET_TEPLO` raz za minútu (bajty, zhluky, prerušenia, vstupy do LPI)
            if pid1 && novinka(&nastavenie, "siet_meranie") {
                let teraz = Instant::now();
                let rozhranie = supis.siet.iter().find(|r| !r.bezdrotove && r.spojenie == Some(true));
                match rozhranie {
                    Some(r) if tv_domov.prehrava() || film.bezi() => {
                        if siet_teplo.treba_zaciatok() {
                            if let Some(v) = crate::siet_teplo::vzorka(&r.meno) {
                                siet_teplo.zaciatok_filmu(v, teraz);
                            }
                        } else if siet_teplo.cas_riadku(teraz)
                            && let Some(v) = crate::siet_teplo::vzorka(&r.meno)
                            && let Some(riadok) = siet_teplo.riadok_filmu(v, teraz)
                        {
                            hlas_aj_zberacu(&riadok);
                        }
                    }
                    _ => siet_teplo.koniec_filmu(),
                }
            }
            // H133: teplota pre predpoveď filmu (sklon krivky) a riadok rozhodnutí `FILM_CHLAD` raz za 60 s počas filmu
            if let Some(c) = chladne.as_mut() {
                let teraz = Instant::now();
                c.nastav_tau(tau_predvolena, stav_okolia.tau_s);
                if let Some(t) = teplota {
                    c.teplota(t, teraz);
                }
                let r = c.riadok_stavu(
                    teraz,
                    teplota,
                    &uroven,
                    (regulator.index(), regulator.pocet_urovni()),
                    regulator.nudza(),
                    takty_filmu,
                );
                if let Some(r) = r {
                    // H281: rýchlosť linky počas filmu – či film nebeží zbytočne na gigabite
                    let linka = chlad::rychlost_linky(Path::new("/sys/class/net"))
                        .map_or_else(|| "-".to_string(), |m| m.to_string());
                    // H400: režim používateľa – či film beží na plnom výkone (chladné prehrávanie sa neuplatnilo), alebo
                    // brzdí od 90 °C či pri neznámej teplote (inak nie je film človeka alebo beží chladenie)
                    let plny_txt = if teplo_pouzivatela {
                        let stav = match (plny, plny_vykon.brzdi()) {
                            (true, _) => "ano",
                            (false, true) => "nie_od_90C",
                            (false, false) => "nie",
                        };
                        format!(" plny_vykon={stav} (H400)")
                    } else {
                        String::new()
                    };
                    hlas_aj_zberacu(&format!("{r} siet_mbs={linka}{plny_txt}"));
                }
            }
            // H284: nočný tepelný pokus – pevná úroveň pri jeho záťaži (takt_cpu: 2 jadrá a strop A/B, ddr: 1 jadro na
            // najnižšom takte); teplotu stráži pokus sám (cieľ + 3 °C → koniec), núdza strážcu ho tiež ukončí
            let uroven = nocny_zasah.as_ref().map_or(uroven, |z| z.uroven(uroven, hw.jadier()));
            nocny_nova_teplota = true;
            // KLÍČ žije – nakŕmiť strážny časovač. H343: nie, keď prijatý riadený reštart dosku do minúty
            // nereštartoval (zaseknuté vypínanie zariadení aj núdzový sysrq) – dokončí ho hardvér do 15 s.
            // H396: nie od volania reštartu (`strazca_zivota::restartuj` – časovač na poistke 3 s)
            if let Some(f) = strazny.as_mut() {
                let prijaty = crate::aktualizacia::restart_prijaty_pred();
                let restart_volany = crate::strazca_zivota::krmenie_zastavene();
                if !restart_volany && crate::strazca_zivota::smie_krmit(prijaty) {
                    let _ = f.write_all(b"\0");
                } else if !restart_volany && !krmenie_zastavene {
                    krmenie_zastavene = true;
                    hlas_aj_zberacu(&format!(
                        "STRAZCA_ZIVOTA krmenie=zastavene dovod=riadeny_restart_uviazol po_s={} – dosku reštartuje \
                         strážny časovač (H343)",
                        prijaty.map_or(0, |d| d.as_secs())
                    ));
                }
            }
            // H396: po plánovanom reštarte – od volania po toto jadro (raz, keď sú hodiny zo siete)
            if let Some(r) = crate::strazca_zivota::trvanie_restartu(hore_ms()) {
                hlas_aj_zberacu(&r);
            }
            if let Some(r) = stopky.bod("strazca_regulator", hore_ms()) {
                hlas(&r);
            }
            if !len_sledovanie {
                hw.uplatni(&uroven);
                if let Some(r) = stopky.bod("strazca_uplatni", hore_ms()) {
                    hlas(&r);
                }
                // R162, R176: tok pamäte v krátkom okne raz za minútu – nie pri obraze s veľkým tokom (pôvodný
                // alebo ostrý obraz na celej ploche), lebo merač by rušil HDMI
                // R177: len počas tepelného pokusu – v bežnom režime sa merač nespúšťa vôbec
                let smie_merat = merac_pamate_je
                    && pokus
                    && faza_teraz.is_some()
                    && displej.as_ref().is_some_and(|d| {
                        d.stav_obrazu() != StavObrazu::Zapnuty || d.zvacsuje(StavObrazu::Zapnuty)
                    });
                match okno_pamate.take() {
                    Some((mut m, t0, s0)) if !smie_merat || t0.elapsed().as_secs_f64() >= pamat::OKNO_S => {
                        if smie_merat && let Some(s1) = m.stav() {
                            let t = pamat::Tok::z_rozdielu(&s0, &s1, t0.elapsed().as_secs_f64());
                            tok_pamate = Some(t);
                            pamat_pri_zazname.pridaj(&t);
                            if let Some((_, f)) = pamat_fazy.last_mut() {
                                f.pridaj(&t);
                            }
                        }
                        drop(m);
                        posledne_okno = Some(Instant::now());
                    }
                    Some(o) => okno_pamate = Some(o),
                    None if smie_merat
                        && posledne_okno
                            .is_none_or(|t| t.elapsed().as_secs_f64() >= pamat::OKNO_KAZDYCH_S) =>
                    {
                        if let Some(mut m) = pamat::MeracPamate::otvor()
                            && let Some(s0) = m.stav()
                        {
                            okno_pamate = Some((m, Instant::now(), s0));
                        }
                    }
                    None => {}
                }
                if !smie_merat {
                    tok_pamate = None;
                }
                // H284: nočný pokus drží sieť (čip siete bdie, rýchlosť riadi zásah) – sieť podľa potreby stojí a po pokuse
                // začne s novou vzorkou prenosu
                let nocny_drzi_siet = nocny_zasah.as_ref().is_some_and(|z| z.drzi_siet());
                if nocny_drzi_siet {
                    alr_vzorka = None;
                }
                // H300: čip siete bez EEE (IP1001 na 02 X96) natrvalo 100 Mb/s – gigabit hreje plným príkonom aj
                // v tichu (17. 12. nočný pokus: +9 °C za 17 min a stúpala); film potrebuje < 50 Mb/s. EEE sa číta len
                // pri spojení (pri vypnutom rozhraní ovládač PHY nemusí byť pripojený a EEE by vyzeralo nepodporované).
                // H347: len pri `siet_uspora=ano` – inak plná autonegociácia (alebo pevný strop `siet_rychlost=100`)
                if tv && siet_uspora(&nastavenie) && novinka(&nastavenie, "siet_bez_gigabitu") {
                    for r in supis.siet.iter().filter(|r| !r.bezdrotove) {
                        if siet_strop.contains_key(&r.meno) {
                            continue;
                        }
                        let eee =
                            if r.spojenie == Some(true) { sys::eee_podrobne(&r.meno).ok() } else { None };
                        let dovod = crate::siet_teplo::dovod_bez_gigabitu(
                            r.cip.as_deref(),
                            eee.as_ref().map(|e| e.as_ref()),
                        );
                        if dovod.is_none() && eee.is_none() {
                            continue; // ešte nevedno – znova pri spojení
                        }
                        if let Some(d) = dovod {
                            hlas_aj_zberacu(&crate::siet_teplo::riadok_bez_gigabitu(
                                &r.meno,
                                r.cip.as_deref(),
                                d,
                            ));
                            if r.rychlost_mbs.is_some_and(|v| v >= 1000)
                                && let Err(e) = sys::ethernet_rychlost(&r.meno, 100)
                            {
                                hlas(&format!(
                                    "sieť {}: obmedzenie na 100 Mb/s sa nepodarilo: {e} (H300)",
                                    r.meno
                                ));
                            }
                        }
                        siet_strop.insert(r.meno.clone(), dovod);
                    }
                }
                siet_bez_gigabitu = tv
                    && siet_uspora(&nastavenie)
                    && novinka(&nastavenie, "siet_bez_gigabitu")
                    && !hyfa_odomknute.gigabit
                    && !nastavenie.as_ref().is_some_and(|(_, n)| crate::server_zberaca::je_server(n))
                    && supis
                        .siet
                        .iter()
                        .any(|r| !r.bezdrotove && siet_strop.get(&r.meno).is_some_and(|d| d.is_some()));
                let strop = if siet_bez_gigabitu { 100 } else { 1000 };
                if alr.strop() != strop {
                    alr = alr.so_stropom(strop);
                }
                // R159: sieť podľa potreby – prenos za posledný krok rozhodne o gigabite
                // A11: server zberača nie – plná rýchlosť stále (RPi č. 7 28. 11. 2026: 10 Mb/s po 5 min pokoja;
                // každá zmena rýchlosti preruší linku na 1–3 s, server má byť rýchly a stále dostupný)
                if tv
                    && periferie_teraz == Some(true)
                    && novinka(&nastavenie, "siet")
                    && !nastavenie.as_ref().is_some_and(|(_, n)| crate::server_zberaca::je_server(n))
                    && !hybrid.bezi()
                    && !nocny_drzi_siet
                    && let Some(r) = supis.siet.iter().find(|r| !r.bezdrotove && r.spojenie == Some(true))
                {
                    let cesta = format!("/sys/class/net/{}/statistics", r.meno);
                    let bajty = |f: &str| citaj(format!("{cesta}/{f}")).and_then(|v| v.parse::<u64>().ok());
                    if let (Some(rx), Some(tx)) = (bajty("rx_bytes"), bajty("tx_bytes")) {
                        if let Some((_, rx0, tx0)) = alr_vzorka.as_ref().filter(|v| v.0 == r.meno) {
                            let bajtov = rx.saturating_sub(*rx0).max(tx.saturating_sub(*tx0));
                            let mbit = bajtov as f64 * 8.0 / dt / 1e6;
                            // H285: zhluky prenosu počas filmu (aktívne sekundy, najvyššia rýchlosť)
                            siet_teplo.prenos(dt, mbit);
                            // H281: počas filmu gigabit len pri trvalej potrebe (nie pri plnení zásobníka)
                            let film_bezi = tv_domov.prehrava() || film.bezi();
                            let film_siet = novinka(&nastavenie, "siet_film") && film_bezi;
                            // H303: gigabit len keď ho film potrebuje – žiadosť Domova pred štartom (tok nad 60 Mb/s)
                            // alebo poistka (zásobník sa vyprázdňuje pri strope 100 Mb/s); aj nad stropom H300, len
                            // na čas filmu, po filme hneď späť na 100 Mb/s. Prepínač `siet_4k=nie`.
                            // H347: prepínanie rýchlosti za behu len pri `siet_uspora=ano` (meranie prenosu ostáva)
                            let uspora_linky = siet_uspora(&nastavenie);
                            let siet_4k = uspora_linky && novinka(&nastavenie, "siet_4k");
                            let ziadost = if siet_4k {
                                crate::siet_4k::citaj_v(Path::new(crate::siet_4k::SUBOR))
                            } else {
                                None
                            };
                            if !film_bezi {
                                poistka_4k.zrus();
                            } else if siet_4k {
                                let prijem = rx.saturating_sub(*rx0) as f64 * 8.0 / dt / 1e6;
                                let dopredu = ziadost
                                    .as_ref()
                                    .filter(|(_, vek)| *vek < crate::siet_4k::STAV_PLATI)
                                    .and_then(|(z, _)| z.dopredu_ms);
                                if let Some(riadok) = poistka_4k.krok(dt, prijem, alr.mbs, dopredu) {
                                    hlas_aj_zberacu(&riadok);
                                }
                            }
                            let gigabit_4k = crate::siet_4k::gigabit_pre_film(
                                ziadost.as_ref(),
                                film_bezi,
                                poistka_4k.drzi,
                            );
                            if let Some(dovod) = gigabit_4k {
                                if alr.mbs < 1000 {
                                    match sys::ethernet_rychlost(&r.meno, 1000) {
                                        Ok(_) => {
                                            alr.vynut(1000);
                                            gigabit_filmu = true;
                                            alr_prepnuti += 1;
                                            zmena_siete = Some(Instant::now());
                                            hlas_aj_zberacu(&format!(
                                                "SIET_FILM_4K tok_mbs={} rozhodnutie=gigabit dovod={dovod} \
                                                 udalost=linka_1000 rozhranie={} (H303)",
                                                ziadost
                                                    .as_ref()
                                                    .and_then(|(z, _)| z.tok_mbs)
                                                    .map_or("-".to_string(), |t| format!("{t:.1}")),
                                                r.meno
                                            ));
                                        }
                                        Err(e) if !chyba_4k_ohlasena => {
                                            chyba_4k_ohlasena = true;
                                            hlas(&format!(
                                                "SIET_FILM_4K rozhodnutie=gigabit dovod={dovod} udalost=chyba \
                                                 rozhranie={}: {e} (H303)",
                                                r.meno
                                            ))
                                        }
                                        Err(_) => {}
                                    }
                                }
                            } else if gigabit_filmu {
                                // film skončil (alebo žiadosť zmizla) – hneď späť na 100 Mb/s
                                gigabit_filmu = false;
                                match sys::ethernet_rychlost(&r.meno, 100) {
                                    Ok(_) => {
                                        alr.vynut(100);
                                        alr_prepnuti += 1;
                                        zmena_siete = Some(Instant::now());
                                        hlas_aj_zberacu(&format!(
                                            "SIET_FILM_4K tok_mbs=- rozhodnutie=100 dovod={} udalost=linka_100 \
                                             rozhranie={} (H303)",
                                            if film_bezi { "bez_ziadosti" } else { "koniec_filmu" },
                                            r.meno
                                        ));
                                    }
                                    Err(e) => hlas(&format!(
                                        "SIET_FILM_4K rozhodnutie=100 udalost=chyba rozhranie={}: {e} (H303)",
                                        r.meno
                                    )),
                                }
                            } else if uspora_linky && let Some(g) = alr.krok_pri_filme(dt, mbit, film_siet) {
                                match sys::ethernet_rychlost(&r.meno, g) {
                                    Ok(_) => {
                                        alr_prepnuti += 1;
                                        zmena_siete = Some(Instant::now());
                                        hlas(&format!(
                                            "sieť {}: najviac {g} Mb/s (prenos {mbit:.1} Mb/s) – sieť podľa potreby{}",
                                            r.meno,
                                            if film_siet { " pri filme (H281)" } else { "" }
                                        ));
                                    }
                                    Err(e) => {
                                        hlas(&format!("sieť {}: zmena rýchlosti sa nepodarila: {e}", r.meno))
                                    }
                                }
                            }
                        }
                        alr_vzorka = Some((r.meno.clone(), rx, tx));
                    }
                }
                // R170: čip siete bez kábla spí; raz za 30 s sa na chvíľu zobudí a hľadá kábel
                // R191: sieť zatiaľ nič nepotrebuje (SKLENÍK nemá sieťové služby) – spí aj s káblom
                // R247: zberač meraní práve posiela – sieť je potrebná a spiaci čip siete sa zobudí hneď
                // R268: internet hľadá alebo obnovuje adresu – čip siete sa zobudí tiež
                // A11: server zberača meraní potrebuje sieť stále (RPi č. 7 28. 11. 2026, 21:48: čip siete zaspal
                // 3 min po štarte a server prestal odpovedať záložnému zberaču aj krabičkám)
                // H137: Domov používa sieť sám (S3, IPTV, plagáty, sledovanie – vlastný proces, KLÍČ o tom nevie) – počas
                // filmu a [`crate::domov_pokoj::SIET_PO_CINNOSTI`] po poslednom stlačení čip siete nespí (02 X96 8. 12.
                // 20:29 po Stop filmu 3× „S3: priebeh – chyba (sieť nedostupná)“, o 7 s v poriadku; 7. 12. IPTV „výpadok
                // siete“ 4× – [H] rozhranie vypnuté R191); v hlbokom pokoji Domova (šetrič, vypnutý obraz) spí ako doteraz
                // H252/H254 N1: aj keď proces Domova žiada sieť pre prácu na pozadí (výťah, párovanie S3, token) – súbor
                // v pamäti RAM čerstvejší ako 120 s (jeden `stat` za krok)
                let domov_treba = crate::domov_pokoj::siet_treba_domovu(
                    tv_domov.prehrava() || film.bezi(),
                    tv_domov.bezi(),
                    posledna_aktivita.elapsed(),
                ) || crate::domov_pokoj::siet_ziadana_domovom();
                let zber_treba = crate::zber::treba_siet()
                    || crate::internet::treba_siet()
                    || hybrid.bezi()
                    || nocny_drzi_siet
                    || domov_treba
                    || nastavenie.as_ref().is_some_and(|(_, n)| crate::server_zberaca::je_server(n));
                let siet_potrebna = !(novinka(&nastavenie, "siet_spi") && siet_spi_faza) || zber_treba;
                // H347: čip siete sa uspáva len pri `siet_uspora=ano`; inak bdie stále (aj čip uspaný pred zmenou
                // nastavenia sa hneď zobudí)
                if !siet_uspora(&nastavenie) {
                    for (meno, k) in kable.drain() {
                        if k.riadeny() {
                            let _ = sys::zapni_rozhranie(&meno);
                        }
                    }
                }
                if tv
                    && periferie_teraz == Some(true)
                    && novinka(&nastavenie, "siet")
                    && siet_uspora(&nastavenie)
                {
                    for r in supis.siet.iter().filter(|r| !r.bezdrotove && !siet_chyby.contains(&r.meno)) {
                        let k = kable.entry(r.meno.clone()).or_insert_with(chlad::Kabel::novy);
                        if zber_treba {
                            k.zobud();
                        }
                        let spojenie =
                            citaj(format!("/sys/class/net/{}/carrier", r.meno)).as_deref() == Some("1");
                        let Some(p) = k.krok_s_potrebou(dt, spojenie, siet_potrebna) else { continue };
                        let zapnut = matches!(p, chlad::PrechodKabla::Hladaj);
                        match p {
                            chlad::PrechodKabla::Najdeny | chlad::PrechodKabla::Overeny => {
                                kabel_zapojeny.insert(r.meno.clone(), true);
                            }
                            chlad::PrechodKabla::Spat => {
                                kabel_zapojeny.insert(r.meno.clone(), false);
                            }
                            chlad::PrechodKabla::Uspi => {
                                kabel_zapojeny.insert(r.meno.clone(), spojenie);
                            }
                            chlad::PrechodKabla::Hladaj => {}
                        }
                        if p != chlad::PrechodKabla::Najdeny
                            && let Err(e) = sys::nastav_rozhranie(&r.meno, zapnut)
                        {
                            hlas(&format!("sieť {}: {e} – čip siete ostáva zapnutý", r.meno));
                            *k = chlad::Kabel::novy();
                            continue;
                        }
                        match p {
                            chlad::PrechodKabla::Uspi if spojenie => hlas(&format!(
                                "sieť {}: kábel zapojený, ale sieť zatiaľ nič nepotrebuje – čip siete spí, kábel sa \
                                 overí raz za {} min (R191)",
                                r.meno,
                                chlad::SPANOK_NEPOTREBNEJ_S as u32 / 60
                            )),
                            chlad::PrechodKabla::Uspi => hlas(&format!(
                                "sieť {}: bez kábla – čip siete spí, kábel sa hľadá raz za {} s",
                                r.meno,
                                if siet_potrebna { chlad::SPANOK_PHY_S } else { chlad::SPANOK_NEPOTREBNEJ_S }
                                    as u32
                            )),
                            chlad::PrechodKabla::Overeny => {}
                            chlad::PrechodKabla::Najdeny => {
                                hlas(&format!("sieť {}: kábel pripojený – čip siete zapnutý", r.meno))
                            }
                            chlad::PrechodKabla::Hladaj => kabel_hladani += 1,
                            chlad::PrechodKabla::Spat => {}
                        }
                    }
                }
                // H275: strážca siete – film alebo hybrid (reštart počká) a čip siete uspaný správcom (R170/R191 – nie
                // porucha)
                crate::strazca_siete::nastav_stav(
                    film.bezi() || tv_domov.prehrava() || hybrid.bezi(),
                    kable.values().any(|k| k.riadeny()),
                    nastavenie.as_ref().and_then(|(_, n)| n.robot) == Some(true),
                );
                if let Some(t) = teplota {
                    // R129: v horúcom okolí sa ventilátor zapína o 5 °C skôr
                    hw.ventiluj(if stav_okolia.prostredie.horuce() { t + 5.0 } else { t }, profil);
                }
                // R127: tepelný rozpočet pre programy – pri zmene úrovne a raz za 30 s (len zápis do pamäte)
                if posledny_rozpocet.is_none_or(|(kedy, j, f)| {
                    kedy.elapsed() >= Duration::from_secs(30) || (j, f) != (uroven.jadra, uroven.takt_khz)
                }) {
                    let _ = fs::create_dir_all("/run/sklenik");
                    let _ = fs::write(
                        ROZPOCET,
                        okolie::rozpocet(
                            &stav_okolia,
                            teplota,
                            profil.ciel,
                            regulator.predpoved_30s(),
                            uroven.jadra,
                            uroven.takt_khz,
                        ),
                    );
                    posledny_rozpocet = Some((Instant::now(), uroven.jadra, uroven.takt_khz));
                }
            }
            if pid1 {
                sys::zber_procesov();
                // R224 (RPi 25. 11.): aj vlastné prepnutie rýchlosti siete a zmena periférií (fáza pokusu) mení
                // spojenie – minútu potom to nie sú výpadky
                if periferie_teraz != periferie_pre_eee {
                    periferie_pre_eee = periferie_teraz;
                    zmena_siete = Some(Instant::now());
                }
                // H347: bez `siet_uspora=ano` – plná ponuka čipu (alebo `siet_rychlost=100`) a EEE vypnuté, overené pri
                // každom novom spojení; ioctl len keď treba (inak by linku zbytočne znova dohodol)
                if !siet_uspora(&nastavenie) {
                    eee.vypnute_natrvalo();
                    for r in supis.siet.iter().filter(|r| !r.bezdrotove) {
                        let strop = strop_linky(&nastavenie, r.cip.as_deref());
                        let z = format!("/sys/class/net/{}", r.meno);
                        let spojenie = citaj(format!("{z}/carrier")).as_deref() == Some("1");
                        let zmien = citaj(format!("{z}/carrier_changes")).and_then(|c| c.parse::<u64>().ok());
                        if !pevna_linka.treba_overit(&r.meno, spojenie, zmien) {
                            continue;
                        }
                        let ponuka = sys::ethernet_rychlost(&r.meno, strop).map_err(|e| e.to_string());
                        let vysledok_eee = sys::vypni_eee(&r.meno).map_err(|e| e.to_string());
                        if matches!(ponuka, Ok(true)) || matches!(vysledok_eee, Ok(true)) {
                            // linka sa znova dohodne (2–3 s) – minútu to nie sú výpadky (R224, strážca siete)
                            zmena_siete = Some(Instant::now());
                        }
                        if pevna_linka.overene(&r.meno, zmien.unwrap_or(0), &ponuka, &vysledok_eee) {
                            hlas_aj_zberacu(&crate::siet_pevna::riadok(
                                &r.meno,
                                strop,
                                &ponuka,
                                &vysledok_eee,
                            ));
                        }
                        if pevna_linka.strop_dosiahnuty(&r.meno)
                            && !pevna_linka_strop_ohlaseny.contains(&r.meno)
                        {
                            pevna_linka_strop_ohlaseny.push(r.meno.clone());
                            hlas_aj_zberacu(&format!(
                                "SIET_LINKA rozhranie={} zasahy=strop – ovládač zmenu neudrží, linka sa ďalej necháva tak (H348)",
                                r.meno
                            ));
                        }
                    }
                }
                let vlastna_zmena = zmena_siete.is_some_and(|t| t.elapsed() < Duration::from_secs(60));
                // H347: strážca siete – vlastná zmena linky (minútu) nie je „kábel“
                crate::strazca_siete::nastav_vlastnu_zmenu(vlastna_zmena);
                // R191: zmeny spojenia, ktoré spôsobuje uspávanie čipu siete, nie sú výpadky
                eee.krok(
                    vlastna_zmena
                        || (tv
                            && periferie_teraz == Some(true)
                            && novinka(&nastavenie, "siet")
                            && novinka(&nastavenie, "siet_spi")
                            && siet_spi_faza),
                );
                // H285: úsporný režim Ethernetu – stav zberaču pri zmene (vie ho MAC, router, časovač LPI) a kratší
                // časovač LPI (1 s → 50 ms), len keď je EEE aktívne na oboch stranách, nie počas filmu, hybridu ani
                // na serveri zberača; jadro pri tom linku len softvérovo vypne a zapne (minútu to nie sú výpadky)
                if novinka(&nastavenie, "siet_meranie")
                    && let Some(r) = supis.siet.iter().find(|r| !r.bezdrotove && r.spojenie == Some(true))
                    && siet_teplo.cas_kontroly(Instant::now())
                {
                    let stav = crate::siet_teplo::zisti(&r.meno, r.cip.clone());
                    let smie = siet_uspora(&nastavenie)
                        && novinka(&nastavenie, "siet_lpi")
                        && !(tv_domov.prehrava() || film.bezi())
                        && !hybrid.bezi()
                        && eee.stav() != Some(Eee::VypnutyPreVypadky)
                        && !nastavenie.as_ref().is_some_and(|(_, n)| crate::server_zberaca::je_server(n));
                    if stav.rychlost_mbs.is_some() {
                        match siet_teplo.rozhodni(&stav, smie, Instant::now()) {
                            crate::siet_teplo::Rozhodnutie::Nic => {}
                            crate::siet_teplo::Rozhodnutie::Ohlas => hlas_aj_zberacu(&stav.riadok("-")),
                            crate::siet_teplo::Rozhodnutie::Skrat(us) => {
                                match sys::nastav_lpi_casovac(&r.meno, us) {
                                    Ok(true) => {
                                        zmena_siete = Some(Instant::now());
                                        hlas_aj_zberacu(&stav.riadok(&format!("skracuje_na_{us}")));
                                    }
                                    Ok(false) => {}
                                    Err(e) => hlas(&format!(
                                        "sieť {}: časovač LPI sa nepodarilo skrátiť: {e} (H285)",
                                        r.meno
                                    )),
                                }
                            }
                        }
                    }
                }
            }
            // R215: výsledky práce s úložiskami na pozadí; zaseknuté úložisko sa len ohlási
            if let Some(c) = hladanie_nastavenia.as_mut() {
                match c.vyzdvihni(ZASEKNUTE_ULOZISKO) {
                    uloziska::Stav::Hotovo(n) => {
                        hladanie_nastavenia = None;
                        if n.is_some() {
                            nastavenie = n;
                            nastav_zariadenie(&nastavenie);
                            // H418 (audit Fable): nastavenie prišlo až po čakaní pri štarte (pomalý kľúč > 8 s) –
                            // čierna skrinka a hlásenia sa pri štarte rozhodli bez neho (vypnuté); v režime
                            // používateľa sa zapnú teraz a riadok to povie. Teplotný profil ostáva vývojový (prísnejší
                            // – chladnejší) do reštartu
                            if pid1
                                && !skuska
                                && !neskore_nastavenie
                                && let Some((c, n)) = nastavenie.as_ref()
                            {
                                neskore_nastavenie = true;
                                if n.pouzivatel {
                                    let disk = c.trim_start_matches("/dev/").to_string();
                                    crate::cierna_skrinka::zapni(
                                        true,
                                        crate::VERZIA,
                                        &model,
                                        Some(disk.clone()),
                                        zaznamnik_startu.1.is_some(),
                                    );
                                    crate::hlasenia_von::zapni(true, Some(disk));
                                }
                                hlas(&riadok_neskoreho_nastavenia(n.pouzivatel, hore_ms()));
                            }
                            // spúšťací disk je teraz známy – poradie nosičov sa zistí znova
                            nosice = None;
                            // O2 (H187): úspora USB bežala bez nastavenia – spúšťací kľúč teraz bdie
                            if tv && periferie_teraz == Some(true) && !usb_spanok_zakazany {
                                (usb_nastavene, usb_kluc_bdie) =
                                    nastav_usb_uloziska(true, &nastavenie, kmsg.kluc_usb.as_deref());
                                usb_spanok_od =
                                    chlad::cas_spanku_usb(Path::new("/"), usb_kluc_bdie.as_deref());
                            }
                        }
                    }
                    uloziska::Stav::Zaseknuta(t) => hlas(&format!(
                        "úložisko neodpovedá {} s (hľadanie nastavenia) – hlavný program pokračuje (R215)",
                        t.as_secs()
                    )),
                    uloziska::Stav::Stratena => hladanie_nastavenia = None,
                    uloziska::Stav::Bezi => {}
                }
            }
            if nosice.is_none() && hladanie_nosicov.is_none() {
                let spustaci = nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string());
                hladanie_nosicov = Some(uloziska::na_pozadi("nosice", move || {
                    // H327: chráni sa len radič spúšťacieho disku – iné disky s FAT nie sú „naše“
                    zaznam::nosic_spustaciho(spustaci.as_deref()).into_iter().map(|n| n.oddiel).collect()
                }));
            }
            if let Some(c) = hladanie_nosicov.as_mut() {
                match c.vyzdvihni(ZASEKNUTE_ULOZISKO) {
                    uloziska::Stav::Hotovo(v) => {
                        hladanie_nosicov = None;
                        nosice = Some(v);
                    }
                    uloziska::Stav::Zaseknuta(t) => hlas(&format!(
                        "úložisko neodpovedá {} s (zoznam nosičov) – hlavný program pokračuje (R215)",
                        t.as_secs()
                    )),
                    uloziska::Stav::Stratena => hladanie_nosicov = None,
                    uloziska::Stav::Bezi => {}
                }
            }
            pozadie.retain_mut(|c| match c.vyzdvihni(ZASEKNUTE_ULOZISKO) {
                uloziska::Stav::Hotovo(()) | uloziska::Stav::Stratena => false,
                uloziska::Stav::Zaseknuta(t) => {
                    hlas(&format!(
                        "úložisko neodpovedá {} s ({}) – hlavný program pokračuje (R215)",
                        t.as_secs(),
                        c.meno()
                    ));
                    true
                }
                uloziska::Stav::Bezi => true,
            });
            {
                let mut k = crate::posledna_sanca::zamkni(&kontrolky);
                k.teplota = teplota;
                k.porucha = !poda.chybne_jadra.is_empty()
                    || matches!(*crate::posledna_sanca::zamkni(&test_pamate), Some(Err(_)));
                // H137: obrazovku má Domov, film alebo hybrid (KLÍČ ju pustil) – doska nie je slepá; predtým kontrolky
                // počas Domova blikali (Num Lock každé 2 s, teplota každú minútu) a vlákno sa budilo každú sekundu
                let obrazovka_inde = tv_domov.bezi() || tv_domov.bezal() || film.bezi() || hybrid.bezi();
                k.slepy = pid1 && displej.is_none() && !obrazovka_inde;
                if k.slepy && !slepy_hlaseny {
                    hlas(
                        "bez obrazovky – stav na kontrolkách klávesnice (Num Lock bliká = beží; každú minútu teplota: Scroll Lock desiatky, Caps Lock jednotky)",
                    );
                    slepy_hlaseny = true;
                }
            }
            // R122: bod krivky teploty – z hodnôt, ktoré strážca práve odčítal (nič sa nemeria navyše)
            if let Some(m) = merania.as_mut() {
                m.bod(teplota, uroven.vykon, uroven.takt_khz / 1000, v, stav_okolia.okolie);
            }
            // F7 (03 RPi 3 B+ 30. 11.: filmy H.264 v aplikácii trhané aj v HD) – počas hybridu riadok strážcu do
            // záznamu a zberaču: prvých 10 min každých 30 s, potom každých 5 min; ukáže takt, jadrá a vyťaženie
            if hybrid.bezi() {
                let teraz = Instant::now();
                let (od, posledny) =
                    *strazca_hybridu.get_or_insert((teraz, teraz - Duration::from_secs(3600)));
                let krok = if od.elapsed() < Duration::from_secs(600) { 30 } else { 300 };
                if posledny.elapsed() >= Duration::from_secs(krok) {
                    strazca_hybridu = Some((od, teraz));
                    let r = riadok_strazcu_hybridu(
                        od.elapsed().as_secs(),
                        teplota,
                        &uroven,
                        crate::zaznam::takt_mhz(),
                        v,
                        regulator.zaparkovane(),
                    );
                    hlas(&r);
                    crate::zber::hlasenie(&r);
                }
            } else {
                strazca_hybridu = None;
            }
            if let Some(r) = stopky.bod("strazca_siet_okolie", hore_ms()) {
                hlas(&r);
            }
            // H137: Domov v pokoji (beží, nehrá film, minútu bez stlačenia) – riadok DOMOV_POKOJ raz za 60 s z hodnôt
            // tohto kroku a z počítadiel jadra (čítajú sa raz za okno – žiadne nové prebúdzanie)
            let domov_bezi = tv && tv_domov.bezi() && !tv_domov.prehrava() && !film.bezi() && !hybrid.bezi();
            if domov_pokoj
                .treba_zacat(domov_bezi && posledna_aktivita.elapsed() >= crate::domov_pokoj::POKOJ_PO)
            {
                domov_pokoj.zacni(Instant::now(), crate::domov_pokoj::citaj_pocitadla(tv_domov.pid()));
            }
            domov_pokoj.teplota(teplota);
            if domov_pokoj.cas_riadku(Instant::now()) {
                let mhz = |subor: &str| {
                    citaj(format!("{CPU}/cpufreq/policy0/{subor}"))
                        .and_then(|t| t.parse::<u32>().ok())
                        .map(|khz| khz / 1000)
                };
                let okamih = crate::domov_pokoj::Okamih {
                    obraz: tv_domov.obraz_slovo(),
                    teplota,
                    takt_mhz: mhz("scaling_cur_freq"),
                    strop_mhz: mhz("scaling_max_freq"),
                    jadra: citaj(format!("{CPU}/online")).and_then(|t| crate::domov_pokoj::pocet_jadier(&t)),
                    jadier: hw.jadier(),
                    park: regulator.zaparkovane(),
                    vpu_mhz: takt_vpu.as_ref().and_then(|t| t.teraz),
                    rovina: crate::domov_pokoj::citaj_roviny(),
                    // čip siete spí alebo len hľadá kábel (R170, R191) – riadi ho správca chladu
                    siet_spi: (tv && periferie_teraz == Some(true))
                        .then(|| kable.values().any(|k| k.riadeny())),
                    gpu: crate::domov_pokoj::citaj_gpu(),
                };
                let p = crate::domov_pokoj::citaj_pocitadla(tv_domov.pid());
                if let Some(r) = domov_pokoj.uzavri(Instant::now(), p, &okamih) {
                    // H141 (nález H140 D4): zberaču len raz za 10 min – správa zberaču zobudí čip siete (R191)
                    if domov_pokoj.zberacu() {
                        hlas_aj_zberacu(&r);
                    } else {
                        hlas(&r);
                    }
                }
            }
            // v pokoji sa strážca prebúdza zriedkavejšie
            // H137: aj Domov na dne – strážca na najnižšej úrovni (1 jadro, najnižší takt), procesor nečinný, 10 s bez
            // stlačenia a mimo núdze pod stropom: regulátor už nemá kam znížiť, krok po 4 s (02 X96 v Domove ~57 °C –
            // pokoj podľa teploty pod 45 °C tam nebol nikdy); stlačenie vráti krok do 1 s (nižšie, po čakaní)
            let na_dne = crate::domov_pokoj::strazca_na_dne(
                domov_bezi,
                regulator.index(),
                regulator.nudza(),
                v,
                posledna_aktivita.elapsed(),
            );
            let pokoj = teplota.unwrap_or(0.0) < regulator.profil().ciel - 10.0 || na_dne;
            dalsi_krok = posledny_krok + Duration::from_secs(if pokoj { 4 } else { 1 });
        }

        // periférie: pri udalosti jadra, inak raz za 10 s (podpätie, ktoré udalosť nemá); bez udalostí 2 s
        if let Some(r) = stopky.bod("strazca", hore_ms()) {
            hlas(&r);
        }
        let interval = if udalosti.is_some() { 10 } else { 2 };
        let zmena_periferii = if udalost || posledny_supis.elapsed() >= Duration::from_secs(interval) {
            posledny_supis = Instant::now();
            let mut novy = Supis::nacitaj(Path::new("/"));
            // R170: rozhranie, ktoré správca uspal alebo práve hľadá kábel, je „kábel nepripojený“ – nie zmena
            for r in novy.siet.iter_mut() {
                if r.spojenie != Some(true) && kable.get(&r.meno).is_some_and(|k| k.riadeny()) {
                    r.spojenie = Some(false);
                    r.rychlost_mbs = None;
                    if let Some(stary) = supis.siet.iter().find(|x| x.meno == r.meno) {
                        r.cip.clone_from(&stary.cip);
                    }
                }
            }
            let zmena = novy != supis;
            if zmena {
                if pid1 && novy.siet.len() != supis.siet.len() {
                    siet_chyby = zapni_siet();
                }
                // obrazovka sa môže objaviť až po štarte (ovládač grafiky Odroidu) alebo zmeniť rozlíšenie
                if !len_sledovanie
                    && novy.obrazovky != supis.obrazovky
                    && !hybrid.bezi()
                    && !film.bezi()
                    && !tv_domov.bezi()
                {
                    // zhasnutý obraz: televízor v pohotovosti môže hlásiť odpojenie – znova sa otvorí až po prebudení
                    if displej.as_ref().is_some_and(|d| d.je_kms() && d.stav_obrazu() != StavObrazu::Zapnuty)
                    {
                        obrazovka_zmenena = true;
                    } else {
                        // starú kartu treba zatvoriť skôr – vlastníkom obrazu (DRM master) je len prvý otvárajúci
                        drop(displej.take());
                        displej = otvor_displej(tv, ciel_obrazu(&nastavenie), ostry_obraz(&nastavenie));
                        obraz_teraz =
                            displej.as_ref().filter(|d| d.je_kms()).map(|_| ciel_obrazu(&nastavenie));
                        prekreslit = true;
                    }
                }
                // nové vstupné zariadenie sa sleduje hneď; pripojenie zariadenia je činnosť človeka
                if novy.vstupy != supis.vstupy {
                    vstupy = Vstupy::otvor();
                }
                if novy.usb != supis.usb || novy.vstupy != supis.vstupy {
                    posledna_aktivita = Instant::now();
                    posledne_stlacenie = Some(Instant::now());
                    tv_spi = false;
                }
                hlas(&novy.riadok());
                supis = novy;
                podpatie_bolo |= supis.podpatie == Some(true);
                // nový USB kľúč tiež spí medzi zápismi (R159) – spúšťací nie (O2, H187); nové zariadenia stromu USB
                // tiež (R191)
                if tv && periferie_teraz == Some(true) {
                    (usb_nastavene, usb_kluc_bdie) =
                        nastav_usb_uloziska(!usb_spanok_zakazany, &nastavenie, kmsg.kluc_usb.as_deref());
                    if novinka(&nastavenie, "usb_strom") && usb_strom_po_starte && !usb_strom_hybrid {
                        usb_strom = chlad::nastav_spanok_usb_stromu(Path::new("/"), true);
                    }
                }
                eee.obnov(&supis);
                // karta sa môže objaviť až chvíľu po štarte – hľadá sa na pozadí (R215)
                if nastavenie.is_none() && hladanie_nastavenia.is_none() {
                    let mena: Vec<String> = supis.ulozisko.iter().map(|u| u.meno.clone()).collect();
                    hladanie_nastavenia =
                        Some(uloziska::na_pozadi("nastavenie", move || nacitaj_nastavenie_z(&mena)));
                }
                // nosiče záznamov sa po zmene periférií zistia znova (na pozadí)
                nosice = None;
                if merana_karta.is_empty()
                    && karta_odlozena.is_none()
                    && let Some(u) = vyber_kartu(&supis, &nastavenie)
                {
                    // H67: pri odklade až pri nečinnosti
                    if odklad.odlozene() && !odklad.bezi() {
                        karta_odlozena = Some(u);
                    } else {
                        merana_karta = u.meno.clone();
                        spusti_meranie(u, meranie.clone());
                    }
                }
            }
            kmsg.citaj();
            // H187 (O1): problémy spúšťacieho USB kľúča zberaču aj z RAM – riadky jadra o USB a SCSI (najviac 10 za
            // 10 min, potom „ďalších N“; správa zberaču budí čip siete – R191) a raz za 10 min stav disku v /sys
            if pid1 {
                let spustaci = spustaci_usb_disk(&nastavenie);
                if let Some(d) = spustaci.as_deref()
                    && (zmena || kmsg.kluc_usb.is_none())
                    && let Some(u) = chlad::usb_zariadenie_disku(Path::new("/"), d)
                {
                    kmsg.kluc_usb = Some(u);
                }
                let zahodene = std::mem::take(&mut kmsg.usb_zahodene);
                for t in jadro_usb.prijmi(std::mem::take(&mut kmsg.usb_problemy), zahodene, Instant::now()) {
                    hlas_aj_zberacu(&t);
                }
                if let Some(d) = spustaci.as_deref()
                    && let Some(t) =
                        stav_kluca.krok(Instant::now(), d, || crate::usb_kluc::stav_disku(Path::new("/"), d))
                {
                    hlas_aj_zberacu(&t);
                }
            }
            zmena
        } else {
            false
        };
        // R235: karta sa rozpozná, ale čítanie dát má chyby (Odroid C4 + karta pri 50 MHz) – nižší takt a radič
        // nanovo (karta sa znova rozpozná), najviac 2 kroky (25 a 12,5 MHz); záznam sa potom skúsi hneď
        if pid1 && !skuska && radice::sd_strop_je(Path::new("/")) {
            for disk in std::mem::take(&mut kmsg.sd_chyby_citania) {
                let Some(host) = radice::host_disku(Path::new("/"), &disk) else { continue };
                let Some(khz) = straz_citania.chyba(&host) else { continue };
                let Some((rd, _)) = radice::radic_sd(Path::new("/"), &host) else { continue };
                let ok = radice::nastav_sd_strop(Path::new("/"), khz).is_ok()
                    && radice::odpoj(&rd).is_ok()
                    && radice::pripoj(&rd).is_ok();
                zaznam::disk_v_poriadku(&disk);
                hlas(&format!(
                    "karta SD ({host}, {disk}): chyby čítania – takt karty najviac {} MHz, radič nanovo (R235){}",
                    cislo_mhz(khz),
                    if ok { "" } else { " – nepodarilo sa" }
                ));
            }
        } else {
            kmsg.sd_chyby_citania.clear();
        }
        // R189: karta SD, ktorú jadro opakovane nevie spustiť – nižší takt, potom odpojený radič
        if pid1 && !skuska {
            for host in std::mem::take(&mut kmsg.sd_zlyhania) {
                let strop = radice::sd_strop_je(Path::new("/"));
                // R240: nevymeniteľná karta (Odroid) – jadro ju spúšťa raz, dávku hlásení berie ako jedno zlyhanie
                let nevymenna = radice::sd_nevymenna(Path::new("/"), &host);
                let Some(krok) = straz_sd.zlyhanie_karty(&host, strop, nevymenna, uptime().unwrap_or(0.0))
                else {
                    continue;
                };
                let Some((rd, _)) = radice::radic_sd(Path::new("/"), &host) else { continue };
                let text = match krok {
                    radice::KrokSd::Pomalsie(_) => {
                        let ok = radice::nastav_sd_strop(Path::new("/"), radice::SD_POMALY_KHZ).is_ok()
                            && radice::odpoj(&rd).is_ok()
                            && radice::pripoj(&rd).is_ok();
                        format!(
                            "karta SD ({host}): {}× zlyhala – skúša sa takt {} MHz (R189){}",
                            radice::SD_ZLYHANI,
                            radice::SD_POMALY_KHZ / 1000,
                            if ok { "" } else { " – nepodarilo sa" }
                        )
                    }
                    radice::KrokSd::Odpoj(_) => match radice::odpoj(&rd) {
                        Ok(()) => {
                            straz_sd.odpojene.push(rd);
                            format!(
                                "karta SD ({host}): jadro ju nevie spustiť ani pomalšie – radič odpojený, už sa \
                                 neskúša (R189); záznamy idú na USB kľúč"
                            )
                        }
                        Err(e) => format!("karta SD ({host}): radič sa nepodarilo odpojiť ({e})"),
                    },
                };
                hlas(&text);
                straz_sd.hlasenie = Some(text);
            }
        }
        // R114: rozbočovač USB Odroidu C4 sa pri štarte občas nezobudí (klávesnica a myš chýbajú, kým sa
        // nevytiahnu a nezasunú) – KLÍČ ho raz „zasunie znova“ sám: odpojí a znova pripojí koreňové rozbočovače
        if pid1 && !skuska && !usb_ozivene && uptime().unwrap_or(0.0) >= 8.0 {
            usb_ozivene = true;
            let cerstvy = Supis::nacitaj(Path::new("/"));
            if cerstvy.usb.is_empty() && cerstvy.vstupy.is_empty() {
                let n = ozivi_usb();
                if n > 0 {
                    hlas(&format!("USB: žiadne zariadenie – rozbočovače ({n}) znova pripojené"));
                    posledny_supis = Instant::now() - Duration::from_secs(60);
                }
            }
        }

        // R165: dekodér videa – zoznam formátov vždy; s nastavením video=ano aj skúška vlastnými tokmi s presne
        // známym obrazom (H.264 a HEVC). Raz, 20 s po štarte (po načítaní nastavenia, najneskôr po minúte).
        let hore = uptime().unwrap_or(0.0);
        // R198: štart s nižším napätím bežal 5 min – overený
        if let Some((st @ pokoj::Stav::Skuska(_), true, n)) = pokoj_stav.as_ref()
            && hore >= pokoj::OVERENIE_S
        {
            let (st, n) = (*st, n.clone());
            let nosic = n.clone();
            // R215: zápis na kartu na pozadí
            pozadie.push(uloziska::na_pozadi("pokoj", move || {
                match zaznam::subor_v_koreni(&nosic, pokoj::SUBOR, &pokoj::obsah(pokoj::Stav::Overene)) {
                    Ok(_) => hlas(&format!(
                        "podpätie v nečinnosti (chladný pokoj, R198): {} min s nižším napätím bez chyby – overený",
                        pokoj::OVERENIE_S as u32 / 60
                    )),
                    Err(e) => hlas(&format!(
                        "podpätie v nečinnosti (chladný pokoj, R198): overenie sa nepodarilo zapísať ({e}) – {}",
                        st.popis()
                    )),
                }
            }));
            pokoj_stav = Some((pokoj::Stav::Overene, true, n));
        }
        // R268 (A9): internet – adresa z routera, preklad mien, čas zo siete (vlákno spí, kým nie je čo robiť)
        if pid1 && !skuska && !internet_spusteny && nastavenie.is_some() && novinka(&nastavenie, "internet") {
            internet_spusteny = true;
            crate::internet::spusti(hlas);
        }
        // A11: rola server zberača meraní (RPi č. 7) – zberač na tejto krabičke, karta pripojená na zápis
        if pid1
            && !skuska
            && !server_spusteny
            && let Some((disk, n)) = nastavenie.as_ref()
            && crate::server_zberaca::je_server(n)
        {
            server_spusteny = true;
            match crate::zaznam::nosic_spustaciho(Some(disk)) {
                Some(nosic) => crate::server_zberaca::spusti(&nosic.oddiel, n.zberac, hlas),
                None => hlas("server zberača: karta na zápis sa nenašla"),
            }
            // R264: server nemeria, takže meranie nikdy nedobehne – na nové verzie sa pýta hneď (vlastného zberača)
            // (28. 11. 2026: krabičky 01–06 dostali 457a024 o 22:49, server ostal na 70c86f6)
            crate::aktualizacia::meranie_hotove();
        }
        // R247: zberač meraní – karta s kľúčom domácnosti (zapísaná ORCHIDEA Zapisovačom od R247)
        if pid1
            && !skuska
            && !zber_ohlaseny
            && let Some((_, n)) = nastavenie.as_ref()
        {
            zber_ohlaseny = true;
            match n.zberac {
                Some(k) => {
                    // R264: aktualizácia sa ukladá na disk, z ktorého krabička štartovala (nastavenie)
                    crate::aktualizacia::nastav_spustaci(
                        nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string()),
                    );
                    // H302: režim kontroly novej verzie (vývoj 10 min, bežný pri štarte a raz za 12 h)
                    crate::aktualizacia::nastav_kontrolu(n.aktualizacie_bezne == Some(true));
                    // H317: skúšanú verziu potvrdí zberač až po posudku zdravia Hýfou (len `hyfa=ano` na TV)
                    if tv && n.robot == Some(true) {
                        crate::aktualizacia::hyfa_zacni_posudok();
                    }
                    hlas(crate::aktualizacia::popis_kontroly());
                    crate::zber::zapni(k, identita_zberaca(&model, n));
                    // H198: dôvod riadeného reštartu z karty zberaču (raz)
                    crate::aktualizacia::dovod_restartu_po_starte();
                    // H275: dôkaz strážcu siete z predošlého štartu zberaču a strážca siete (nie na serveri zberača –
                    // ten je zberačom sám)
                    crate::strazca_siete::posli_predosly_zberacu();
                    // H343: strážny časovač (skutočný čas) a výklad predošlého štartu zberaču (raz)
                    for r in crate::strazca_zivota::vezmi() {
                        crate::zber::hlasenie(&r);
                    }
                    if !crate::server_zberaca::je_server(n) {
                        crate::strazca_siete::spusti();
                    }
                    // H33: zavádzacie súbory RPi po sieti – stav skúšobného štartu (tryboot), prepínač
                    crate::zavadzanie::pri_starte(
                        nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string()),
                        n.meno.clone(),
                        crate::server_zberaca::je_server(n),
                    );
                    // H262: jadro Amlogic po sieti (X96, C4) – stav skúšky nového jadra, zavádzač s háčikom
                    crate::jadro_amlogic::pri_starte(
                        nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string()),
                        crate::server_zberaca::je_server(n),
                    );
                    hlas("zberač meraní (R247): zapnutý – záznamy pôjdu aj do počítača v miestnej sieti");
                }
                // H350: obraz u používateľa – bez zberača; aktualizácie z podpísaného kanála GitHubu (predvolené
                // zapnuté, `aktualizacie_pouzivatel=nie` vypne), skúška a návrat R264, reštart len keď sa nepozerá
                None if n.pouzivatel => {
                    crate::aktualizacia::rezim_bez_zberaca(
                        nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string()),
                    );
                    if n.aktualizacie_pouzivatel == Some(false) {
                        hlas(
                            "aktualizácie (H350): obraz u používateľa – kanál vypnutý (aktualizacie_pouzivatel=nie)",
                        );
                    } else {
                        // H356: `kanal_pouzivatel=skuska` – skúšobné vydanie (vlastníkova 02 pred vydaním rodine)
                        crate::aktualizacia_pouzivatel::spusti(n.kanal_pouzivatel_skuska == Some(true));
                    }
                }
                None => hlas("zberač meraní (R247): karta nemá kľúč domácnosti – výsledky len na karte"),
            }
        }
        if let Some(r) = stopky.bod("periferie_siet_zberac", hore_ms()) {
            hlas(&r);
        }
        // H67: Domov hneď, meranie pri nečinnosti – rozhodnutie (najneskôr minútu po štarte) a riadok aj zberaču
        if !odklad.rozhodnute() {
            let r = rezim_merania(tv, len_sledovanie, &nastavenie, hore);
            odklad_zberacu = odklad.rozhodni(r, Instant::now());
            if let Some(t) = odklad_zberacu {
                hlas(t);
            }
        }
        if zber_ohlaseny && let Some(t) = odklad_zberacu.take() {
            crate::zber::hlasenie(t);
        }
        // H187 (O2): spúšťací USB kľúč pri úspore bdie – riadok aj zberaču raz za štart (až keď je zberač zapnutý)
        if zber_ohlaseny
            && !bdie_ohlasene
            && let Some(b) = usb_kluc_bdie.as_deref()
        {
            bdie_ohlasene = true;
            hlas_aj_zberacu(&crate::usb_kluc::riadok_bdie_zberacu(b));
        }
        // R231: blikajúce kontrolky (tep srdca) → trvalo svietia – raz, keď je známe nastavenie
        if pid1 && !kontrolky_hotove && hore >= 15.0 {
            kontrolky_hotove = true;
            if novinka(&nastavenie, "kontrolka_pokojna") {
                for k in pokojne_kontrolky() {
                    hlas(&format!("kontrolka (R231): {k}"));
                }
            }
        }
        // R239: strom USB smie spať od 20. s po štarte
        if !usb_strom_po_starte && hore >= 20.0 {
            usb_strom_po_starte = true;
            if tv && periferie_teraz == Some(true) && novinka(&nastavenie, "usb_strom") && !usb_strom_hybrid {
                usb_strom = chlad::nastav_spanok_usb_stromu(Path::new("/"), true);
                usb_strom_od = chlad::cas_spanku_usb_stromu(Path::new("/"));
                usb_zbernica_od = chlad::cas_spanku_zbernice_usb(Path::new("/"));
                usb_koren_od = chlad::cas_spanku_korenov_usb(Path::new("/"));
            }
        }
        // R239: meranie hotové → kontrolka bliká (vidno aj pri zhasnutom obraze)
        if pid1
            && !kontrolky_merania_hotove
            && merania.as_ref().is_some_and(|m| matches!(m.stav(), obrazovka::Samomeranie::Hotove { .. }))
        {
            kontrolky_merania_hotove = true;
            for k in blikaj_po_merani() {
                hlas(&format!("kontrolka (R239): {k}"));
            }
            // R247: zberaču aj správu o konci merania
            crate::zber::hotove();
            // R264: po meraní smie krabička reštartovať do novej verzie a pýta sa na ponuky
            crate::aktualizacia::meranie_hotove();
            // A18: skúšobné médiá na 2. oddiel – o 3 min, keď je krabička nečinná (po ponuke zberača)
            if !skuska {
                crate::media::meranie_hotove();
            }
            // A17: staré merania z 1. oddielu na 2. oddiel (nič sa nemaže) – miesto pre aktualizácie
            if !skuska {
                crate::archiv_merani::spusti(
                    nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string()),
                );
            }
        }
        // R227: RPi s vc4 – menej čítaní popisu monitora (budenia I2C)
        if pid1
            && !skuska
            && hore >= 45.0
            && model.contains("Raspberry Pi")
            && novinka(&nastavenie, "hdmi_bez_dopytu")
        {
            if dopyt_monitora.is_none()
                && fs::read_to_string("/proc/device-tree/soc/gpu/status").is_ok_and(|s| s.starts_with("okay"))
                && !kms_rpi_zlyhal()
            {
                dopyt_monitora = Some(DopytMonitora::novy());
            }
            if let Some(d) = dopyt_monitora.as_mut() {
                d.krok();
            }
        }
        // R218: vlastný ovládač obrazu sa na RPi nespustil → obraz od firmvéru a reštart (raz pre verziu karty)
        if pid1
            && !skuska
            && tv
            && !kms_kontrola
            && !kms_zlyhal_tu
            && hore >= 30.0
            && model.contains("Raspberry Pi")
            && nastavenie.is_some()
            && novinka(&nastavenie, "obraz_kms")
        {
            kms_kontrola = true;
            if kms_rpi_zlyhal() {
                hlas(
                    "obraz (R218): vlastný ovládač obrazu sa po 30 s nespustil a obrazovku firmvéru už odstránil – \
                     na HDMI nie je signál; prepínam na obraz od firmvéru a reštartujem",
                );
                let spustaci = nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string());
                let zapisane = uloziska::na_pozadi("obraz-zlyhal", move || {
                    let n = zaznam::nosic_spustaciho(spustaci.as_deref())?;
                    zaznam::subor_v_koreni(&n, "sklenik-obraz.txt", &obraz_po_zlyhani()).ok()
                })
                .pockaj(Duration::from_secs(10));
                // zapísané = nosič sa našiel a zápis prešiel
                if matches!(zapisane, Some(Some(_))) {
                    std::thread::sleep(Duration::from_secs(1));
                    let e = sys::vypni(true);
                    hlas(&format!("obraz (R218): reštart sa nepodaril ({e})"));
                } else {
                    hlas("obraz (R218): súbor sklenik-obraz.txt sa nepodarilo zapísať – bez reštartu");
                }
            }
        }
        // H67: hodiny skúšok – po starom od štartu, pri odklade od začiatku merania pri nečinnosti (`None` = nie teraz)
        let cas_skusok = odklad.cas_skusok(hore, Instant::now());
        // A11: server zberača skúšku videa nerobí (poistka VIDEO-BEZI.TXT by vznikla v priečinku zberača)
        let video_treba = pid1
            && !skuska
            && !nastavenie.as_ref().is_some_and(|(_, n)| crate::server_zberaca::je_server(n))
            && novinka(&nastavenie, "dekoder");
        if video_treba
            && !skuska_videa.spustena()
            && cas_skusok.is_some_and(|t| t >= 20.0)
            && (nastavenie.is_some() || hore >= 60.0)
        {
            // H67: opakovanie po prerušení klávesom – výsledok len z celej skúšky
            {
                let mut v = crate::posledna_sanca::zamkni(&video_riadky);
                v.clear();
            }
            let skusat = nastavenie.as_ref().and_then(|(_, n)| n.video) == Some(true)
                || nastavenie.as_ref().and_then(|(_, n)| n.dlhy_test) == Some(true)
                // R199: pri prvom (automatickom) pokuse na zariadení aj skúška videa
                || (tv && !pokus_hotovy_tu && nastavenie.as_ref().is_some_and(|(_, n)| n.pokus.is_none()));
            let spustaci = nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string());
            skuska_videa.spusti(Some(spusti_skusku_videa(skusat, spustaci, video_riadky.clone())));
        }
        // R226: zvuk cez HDMI – krátky tón (1,5 s, −20 dBFS) pri každom štarte, keď je obraz hore; v zázname,
        // čo zvuková karta prijala. Vlastné vlákno – zápis čaká na zvukovú kartu.
        let zvuk_treba = pid1 && !skuska && novinka(&nastavenie, "zvuk_hdmi");
        if zvuk_treba && !skuska_zvuku.spustena() && cas_skusok.is_some_and(|t| t >= 30.0) {
            let riadky = zvuk_riadky.clone();
            let vlakno = std::thread::Builder::new().name("zvuk".into()).spawn(move || {
                let mut v = Vec::new();
                let karty = std::fs::read_to_string("/proc/asound/cards").unwrap_or_default();
                // riadky „N [id]: ovládač – meno“ (druhý riadok každej karty je len dlhé meno)
                for r in karty.lines().filter(|r| r.trim_start().starts_with(|c: char| c.is_ascii_digit())) {
                    v.push(format!("karta: {}", r.trim()));
                }
                let zariadenia = crate::zvuk::zariadenia();
                if zariadenia.is_empty() {
                    v.push(if karty.trim().is_empty() || karty.contains("no soundcards") {
                        "zvukové zariadenie nenájdené (jadro bez zvuku alebo karta HDMI nenabehla)".into()
                    } else {
                        "karta je, ale bez výstupu PCM".into()
                    });
                }
                // R230: na každej karte len prvý výstup (jeden tón, nie tri)
                let mut karty_hotove = std::collections::BTreeSet::new();
                for (z, meno) in zariadenia {
                    // H67: kláves počas merania pri nečinnosti – tón až pri ďalšej nečinnosti
                    if crate::odklad_merania::prerusene() {
                        v.push("skúška prerušená klávesom – zopakuje sa pri nečinnosti (H67)".into());
                        break;
                    }
                    let Some((karta, dev)) = z
                        .strip_prefix("pcmC")
                        .and_then(|x| x.strip_suffix('p'))
                        .and_then(|x| x.split_once('D'))
                        .map(|(k, d)| (k.to_string(), d.parse::<u32>().unwrap_or(0)))
                    else {
                        continue;
                    };
                    if !karty_hotove.insert(karta.clone()) {
                        continue;
                    }
                    // R230: cesta zvuku na kartách s prepínačmi (Amlogic: FRDDR → TDM → HDMI)
                    if let Some(c) = crate::zvuk_cesta::nastav_cestu(&karta, dev) {
                        hlas(&format!("zvuk: {c}"));
                        v.push(c);
                    }
                    // R263: vc4 (RPi) – port HDMI tejto karty bez monitora → zvuk sa ani neotvorí (ENOTSUPP); netreba
                    // 5 pokusov po minúte (RPi 5 27. 11. bez rozpoznaného monitora: 2 karty × 4 min čakania)
                    if let Some(stav) = stav_portu_hdmi_vc4(&meno)
                        && stav != "connected"
                    {
                        let t = format!(
                            "{z} ({meno}): port HDMI bez monitora (stav {stav}) – zvuk HDMI sa neskúša (R263)"
                        );
                        hlas(&format!("zvuk (R226): {t}"));
                        v.push(t);
                        continue;
                    }
                    // R229: vc4 na RPi zvuk neotvorí, kým nebeží obraz (ENOTSUPP) – skúsiť znova o minútu, najviac 5×
                    let mut pokus = 1;
                    let t = loop {
                        match crate::zvuk::skuska_tonu(&z) {
                            Ok(t) => break format!("{z} ({meno}): {t}"),
                            Err(e) if pokus < 5 && e.contains("sa nedá otvoriť") => {
                                pokus += 1;
                                // H67: čakanie preruší kláves (meranie pri nečinnosti)
                                if !crate::odklad_merania::pockaj(Duration::from_secs(60)) {
                                    break format!("{z} ({meno}): prerušené klávesom – zopakuje sa (H67)");
                                }
                            }
                            Err(e) => break format!("{z} ({meno}): CHYBA – {e}"),
                        }
                    };
                    let t = if pokus > 1 { format!("{t} (pokus {pokus})") } else { t };
                    hlas(&format!("zvuk (R226): {t}"));
                    v.push(t);
                }
                {
                    let mut r = crate::posledna_sanca::zamkni(&riadky);
                    *r = v;
                }
            });
            skuska_zvuku.spusti(vlakno.ok());
        }
        // R223: meranie vlastného dekodéra HEVC – pri prvom pokuse na zariadení (alebo hevc=ano), po skúške videa
        let hevc_treba = pid1
            && !skuska
            && novinka(&nastavenie, "hevc_meranie")
            && nastavenie.is_some()
            && (Path::new(crate::hevc_meranie::PROGRAM).exists()
                || Path::new(crate::media_meranie::PROGRAM).exists());
        // H319: skúška videa je dlhšia (skutočné toky x265, dlhý tok 4K) – meranie HEVC až po nej, nie súčasne
        // (teplo a súbeh by obe skreslili; meranie po sebe uvoľňuje toky, ktoré skúška videa číta)
        if hevc_treba
            && !skuska_hevc.spustena()
            && cas_skusok.is_some_and(|t| t >= 90.0)
            && !skuska_videa.bezi()
        {
            let n = nastavenie.as_ref().map(|(_, n)| n);
            let merat = n.and_then(|n| n.dlhy_test) == Some(true)
                || n.and_then(|n| n.video) == Some(true)
                || (!pokus_hotovy_tu && n.is_some_and(|n| n.pokus.is_none()))
                || n.and_then(|n| n.pokus) == Some(true);
            if merat {
                for r in [&hevc_riadky, &meranie_zvuku_riadky] {
                    {
                        let mut v = crate::posledna_sanca::zamkni(r);
                        v.clear();
                    }
                }
            }
            skuska_hevc.spusti(merat.then(|| {
                crate::hevc_meranie::spusti(
                    profil.strop,
                    hevc_riadky.clone(),
                    meranie_zvuku_riadky.clone(),
                    hlas,
                    citanie_obrazu_mb_s,
                )
            }));
        }
        // H67: skúšky dobehli celé (alebo ich netreba); bežia ešte (aj prerušené, ktoré dobiehajú)?
        let skusky_hotove = (!video_treba || skuska_videa.hotova())
            && (!zvuk_treba || skuska_zvuku.hotova())
            && (!hevc_treba || skuska_hevc.hotova());
        let skusky_bezia = skuska_videa.bezi() | skuska_zvuku.bezi() | skuska_hevc.bezi();

        // H284 (návrh H281 kap. 7): nočný tepelný pokus – jedno opatrenie za noc (SKLENIK.TXT `nocny_pokus=`, na X96
        // predvolene `siet`), fázy A B B A A B B A po 30 min v okne 01:30–05:30 miestneho času. Kláves, CEC, film,
        // prebudený obraz, iné meranie, núdza strážcu, porucha zásahu alebo cieľ + 3 °C → hneď pôvodný stav a koniec
        // (ešte pred obrazom nižšie). Riadky každú minútu a výsledok zberaču, výsledok aj na kartu (NOCNE_POKUSY.TXT).
        if tv {
            let volba = crate::nocny_pokus::volba(
                nastavenie.as_ref().and_then(|(_, n)| n.nocny_pokus.as_deref()),
                model.contains("X96"),
            );
            if nocny_volba.as_ref() != Some(&volba) && nocny.as_ref().is_none_or(|p| !p.bezi()) {
                hlas(&crate::nocny_pokus::riadok_volby(&volba));
                nocny_zasah = None;
                nocny = match volba {
                    crate::nocny_pokus::Volba::Opatrenie(o, _) => {
                        Some(crate::nocny_pokus::NocnyPokus::novy(o))
                    }
                    _ => None,
                };
                nocny_volba = Some(volba);
            }
            // miestny čas len s hodinami zo siete (SNTP) – nie skorší než zostavenie KLÍČA
            let unix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            let miestne = (unix
                >= (crate::aktualizacia::cas() as i64).max(crate::nocny_pokus::NAJSKORSI_CAS_S))
            .then(|| unix + orchidea_lokalizacia::kalendar::posun_miestneho_casu(unix));
            if let Some(p) = nocny.as_mut().filter(|p| p.treba_krok(miestne)) {
                let zasah = nocny_zasah.get_or_insert_with(|| {
                    crate::nocny_zasah::Zasah::novy(p.opatrenie, Path::new("/"), hw.takty())
                });
                let eth = supis.siet.iter().find(|r| !r.bezdrotove && !siet_chyby.contains(&r.meno));
                let spojenie = eth.is_some_and(|r| {
                    citaj(format!("/sys/class/net/{}/carrier", r.meno)).as_deref() == Some("1")
                });
                let kontext = crate::nocny_zasah::Kontext {
                    rozhranie: eth.map(|r| (r.meno.as_str(), spojenie)),
                    kabel_znamy: spojenie || eth.is_some_and(|r| kabel_zapojeny.get(&r.meno) == Some(&true)),
                    alr_mbs: alr.mbs,
                    bez_gigabitu: siet_bez_gigabitu,
                    linka_smie_menit: siet_uspora(&nastavenie),
                };
                let nova = std::mem::take(&mut nocny_nova_teplota);
                let vstup = crate::nocny_pokus::Vstup {
                    miestne_s: miestne,
                    mono_s: nocny_od.elapsed().as_secs_f64(),
                    teplota,
                    nova_teplota: nova,
                    necinnost_s: posledna_aktivita.elapsed().as_secs(),
                    film: film.bezi() || hybrid.bezi() || tv_domov.prehrava(),
                    obraz_tmavy: nocny_obraz_tmavy,
                    domov_praca: nova && crate::domov_pokoj::siet_ziadana_domovom(),
                    ine_meranie: odklad.bezi()
                        || skusky_bezia
                        || (pokus && faza_teraz.is_some())
                        || zataznik.is_some(),
                    nudza: regulator.nudza(),
                    ciel_c: profil.ciel,
                    pripravene: if p.bezi() {
                        zasah.porucha().map_or(Ok(()), Err)
                    } else {
                        zasah.pred_zaciatkom(&kontext)
                    },
                    metrika: if nova { zasah.metrika() } else { None },
                };
                let k = p.krok(&vstup);
                for r in &k.riadky {
                    hlas_aj_zberacu(r);
                }
                let zmena = zasah.uplatni(k.stav, &kontext);
                for r in &zmena.riadky {
                    hlas(r);
                }
                if zmena.zmena_siete {
                    zmena_siete = Some(Instant::now());
                }
                if let Some(m) = k.minuta {
                    let okamih = crate::nocny_pokus::Okamih {
                        takt_mhz: citaj(format!("{CPU}/cpufreq/policy0/scaling_cur_freq"))
                            .and_then(|t| t.parse::<u32>().ok())
                            .map(|khz| khz / 1000),
                        jadra: citaj(format!("{CPU}/online"))
                            .and_then(|t| crate::domov_pokoj::pocet_jadier(&t)),
                        vpu_mhz: takt_vpu.as_ref().and_then(|t| t.teraz),
                        siet_mbs: eth
                            .and_then(|r| crate::nocny_zasah::rychlost_linky(Path::new("/"), &r.meno)),
                    };
                    hlas_aj_zberacu(&crate::nocny_pokus::riadok_minuty(p.opatrenie, &m, &okamih));
                }
                // výsledok aj na spúšťací nosič (USB kľúč / karta – nikdy vnútorná pamäť), keď zberač v noci nebeží
                if let Some(r) = k.vysledok
                    && let Some(spustaci) =
                        nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string())
                {
                    let (d, h, m) = orchidea_lokalizacia::kalendar::miestny_cas(unix);
                    let riadok = format!("{}-{:02}-{:02} {h:02}:{m:02} {r}", d.rok, d.mesiac, d.den);
                    pozadie.push(uloziska::na_pozadi("nocny_pokus", move || {
                        if let Some(n) = zaznam::nosic_spustaciho(Some(&spustaci))
                            && let Err(e) = zaznam::subor_merani(&n, NOCNE_POKUSY, Some(&riadok))
                        {
                            hlas(&format!(
                                "nočný pokus (H284): výsledok sa nepodarilo zapísať na kartu ({e})"
                            ))
                        }
                    }));
                }
            }
        }
        // R158–R161: správca chladu – obraz, periférie a fázy tepelného pokusu
        // bezpečnosť: pokus nesmie krabičku prehriať – pôvodný stav (fázy 1 a 6) v teplej izbe hreje nad
        // strop a strážca procesorom neochladí, čo hreje obraz a periférie (meranie 23. 11.: 71,5 °C)
        if pokus
            && !pokus_zastaveny
            && faza_teraz.is_some()
            && teplota.is_some_and(|t| t >= profil.strop + 5.0)
        {
            pokus_zastaveny = true;
            hlas(&format!(
                "tepelný pokus: zastavený pri {:.1} °C (strop {:.0} °C + 5) – ďalej chladný režim",
                teplota.unwrap_or(0.0),
                profil.strop
            ));
        }
        // R184: dlhý test hardvéru = tepelný pokus s tromi fázami navyše (záťaž jadier, pamäte, chladnutie)
        if let Some(r) = stopky.bod("skusky_kontrolky", hore_ms()) {
            hlas(&r);
        }
        let dlhy = nastavenie.as_ref().and_then(|(_, n)| n.dlhy_test) == Some(true);
        let pocet_faz = chlad::pocet_faz(dlhy);
        let pokus_s =
            if pokus && !pokus_zastaveny { merania.as_ref().and_then(|m| m.uplynulo_s()) } else { None };
        if tv {
            let n = nastavenie.as_ref().map(|(_, n)| n);
            // H89: šetrič rodinný album v Domove – „čierny“ obraz je album po zvolených minútach
            let zh = tv_domov
                .zhasinanie(Zhasinanie::pre_tv(n.and_then(|n| n.zhasni_min), n.and_then(|n| n.vypni_min)));
            let necinnost = posledna_aktivita.elapsed().as_secs();
            let mut r = chlad::rozhodni(pokus_s, pocet_faz, fazy, necinnost, ciel_obrazu(&nastavenie), &zh);
            siet_spi_faza = r.siet_spi;
            // R184: záťaž podľa fázy dlhého testu – vlákna sa spustia a zastavia pri zmene fázy
            let chce_zataz = if pid1 && !skuska { r.zataz } else { chlad::Zataz::Ziadna };
            if zataznik.as_ref().map_or(chlad::Zataz::Ziadna, |z| z.druh) != chce_zataz {
                if let Some(z) = zataznik.take() {
                    z.zastav();
                    hlas(&format!(
                        "dlhý test: záťaž skončila – {}",
                        popis_zataze(&stat_zataze, max_teplota_zataze)
                    ));
                }
                // R184: pri záťaži jadier sa jadrá neparkujú – strážca ich pustí naplno, kým to teplota dovolí
                // (noc 23./24. 11.: s parkovaním počítalo len 1 jadro pri 1 GHz)
                regulator
                    .nastav_parkovanie(parkovat_mozno && chce_zataz != chlad::Zataz::Jadra && r.periferie);
                if chce_zataz != chlad::Zataz::Ziadna {
                    zataznik = Some(Zataznik::spusti(chce_zataz, &stat_zataze));
                    hlas(&format!(
                        "dlhý test: záťaž – {}",
                        if chce_zataz == chlad::Zataz::Jadra { "všetky jadrá" } else { "pamäť RAM" }
                    ));
                }
                okolie.prekalibruj();
            }
            if zataznik.is_some()
                && let Some(t) = teplota
            {
                max_teplota_zataze = Some(max_teplota_zataze.map_or(t, |m: f64| m.max(t)));
            }
            // R181: televízor zaspal (CEC) – krabička vypne obraz hneď, nečaká na nečinnosť (ak ho vypínať smie);
            // H101 (nález 5): pri `vypni=0` aspoň čierny – šetrič do spiaceho televízora nekreslí
            if tv_spi && r.faza.is_none() {
                r.stav = chlad::obraz_pri_spiacom_tv(&zh);
            }
            // A8 (4. 12. 2026): tlačidlo Vypnúť na Domove – to isté ako nečinnosť: vypnutý obraz a CEC nižšie podľa
            // `cec=` (Standby nie pri `cec=zapni` ani `cec=nie` a len keď televízor ukazuje krabičku); platí do prvej
            // činnosti po stlačení (ovládač, klávesnica, CEC) – potom zapnutý obraz a Domov
            // H382: len nové stlačenie neskôr ako `ODKLAD_PREBUDENIA` po vypnutí (nie pustenie OK, ktorým sa vypínalo)
            if vypnute_z_domova.is_some_and(|t| {
                posledne_stlacenie.is_some_and(|s| s > t + crate::vypnutie::ODKLAD_PREBUDENIA)
            }) {
                vypnute_z_domova = None;
            }
            if vypnute_z_domova.is_some() && r.faza.is_none() {
                r.stav = StavObrazu::Vypnuty;
            }
            // H382: pohotovosť (Vypnúť z ponuky tlačidla napájania) – obraz aj HDMI vypnuté až do prebudenia
            // ovládačom alebo televízorom (`vypnutie::Vypnutie::prebud`), nie do prvej činnosti
            #[cfg(target_pointer_width = "64")]
            let pohotovost = vypnutie.v_pohotovosti();
            #[cfg(not(target_pointer_width = "64"))]
            let pohotovost = false;
            if pohotovost && r.faza.is_none() {
                r.stav = StavObrazu::Vypnuty;
            }
            // R181: CEC – otvorí sa podľa nastavenia; keď jadro adaptér ešte nemá, skúsi sa znova o 30 s
            // R183: hlavný vypínač noviniek vypne aj CEC (novinka od karty 4edb1db)
            let cec_rezim = if n.is_some_and(|n| n.novinky == Some(false)) {
                cec::Rezim::Nic
            } else {
                cec::Rezim::z_nastavenia(n.and_then(|n| n.cec.as_deref()))
            };
            if cec_rezim == cec::Rezim::Nic {
                if cec.take().is_some() || cec_stav != "vypnuté (cec=nie)" {
                    cec_stav = "vypnuté (cec=nie)".into();
                }
            } else if let Some(c) = cec.as_mut() {
                c.rezim = cec_rezim;
                // R181 (4. 12.): televízor na druhom výstupe HDMI (RPi 4, 400, 5) – prepnúť adaptér
                if hore >= cec_dalsi_pokus_s {
                    cec_dalsi_pokus_s = hore + 30.0;
                    if let Some(riadok) = c.prepni_na_pripojeny() {
                        hlas(&riadok);
                    }
                }
            } else if pid1 && !skuska && hore >= cec_dalsi_pokus_s && (nastavenie.is_some() || hore >= 60.0) {
                match cec::Cec::otvor(cec_rezim) {
                    Ok(c) => {
                        hlas(&format!(
                            "CEC: adaptér {} otvorený – krabička ovláda televízor cez HDMI (R181)",
                            c.cesta()
                        ));
                        cec_stav = "otvorené".into();
                        cec = Some(c);
                        cec_obraz = None;
                    }
                    Err(e) => {
                        cec_stav = format!("nedostupné ({e})");
                        cec_dalsi_pokus_s = hore + 30.0;
                    }
                }
            }
            // R164: pamäť pod 85 °C – nad ňou DDR obnovuje 2× častejšie (viac tepla → ešte viac obnovy)
            if r.faza.is_none()
                && let Some(d) = teplota_pamate()
            {
                let chran = d >= 75.0 || (ochrana_pamate && d >= 72.0);
                if chran != ochrana_pamate {
                    ochrana_pamate = chran;
                    hlas(&format!(
                        "pamäť DDR {d:.1} °C: {}",
                        if chran {
                            "ochrana – úsporný displej (chladný obraz), v nečinnosti čierny"
                        } else {
                            "ochrana skončila"
                        }
                    ));
                }
                if chran {
                    r.obraz = Ciel::Chladny;
                    // v pokoji (minúta bez stlačenia) aj čierny obraz – pamäť sa nečíta vôbec
                    if r.stav == StavObrazu::Zapnuty && necinnost >= 60 {
                        r.stav = StavObrazu::Cierny;
                    }
                }
            }
            // H67: skúška zvuku HDMI pri nečinnosti – obraz nie vypnutý, len čierny (linka HDMI beží; vc4 na RPi
            // zvuk bez obrazu neotvorí – R229); po skúške zase vypnutý. Televízor sa kvôli tomu nebudí (CEC nie).
            if r.faza.is_none()
                && r.stav == StavObrazu::Vypnuty
                && !pohotovost
                && odklad.bezi()
                && zvuk_treba
                && !skuska_zvuku.hotova()
            {
                r.stav = StavObrazu::Cierny;
            }
            match r.faza {
                Some(f) => {
                    rusene[f] |= r.rusi;
                    if faza_teraz != Some(f) {
                        faza_teraz = Some(f);
                        pamat_fazy.push((f, pamat::SumaToku::default()));
                        hlas(&format!("tepelný pokus: fáza {}/{} – {}", f + 1, pocet_faz, fazy[f].nazov));
                    }
                }
                None => {
                    if faza_teraz.take().is_some() {
                        hlas("tepelný pokus: hotový – ďalej bežný chladný režim");
                        // R199: zapísať, že toto zariadenie má pokus s touto verziou karty hotový
                        let spustaci =
                            nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string());
                        if !pokus_hotovy_tu {
                            // R215: zápis značky na pozadí – zaseknutý nosič nezastaví hlavnú slučku
                            let riadok = format!("{pokus_kluc} {model}");
                            pozadie.push(uloziska::na_pozadi("pokus", move || {
                                if let Some(n) = zaznam::nosic_spustaciho(spustaci.as_deref())
                                    && let Err(e) = zaznam::subor_merani(&n, POKUSY, Some(&riadok))
                                {
                                    hlas(&format!("tepelný pokus (R199): značku sa nepodarilo zapísať ({e})"))
                                }
                            }));
                            pokus_hotovy_tu = true;
                        }
                        pokus_hotovy_text = Some(
                            "tepelný pokus hotový – výsledok je na karte, zariadenie môžeš vypnúť".into(),
                        );
                    }
                }
            }
            // R166: takt VPU – zvýšiť pred zapnutím/zmenou obrazu, znížiť až po nej (R182: mimo pokusu len
            // pri vypnutom obraze). H260: aj pri zapnutom obraze podľa stavu rovín – Domov Full HD bez zväčšovania
            // 333 MHz, šetrič a zväčšovaná rovina 500 MHz, film, video a 4K 666 MHz (`takt_obrazu`); šetrič ide na
            // 500 ešte pred príkazom `OBRAZ setric`
            let (ciel_vpu, dovod_vpu) = match (r.vpu_mhz, takt_vpu.as_mut()) {
                (Some(m), _) => (m, "pokus"),
                (None, Some(t)) if novinka(&nastavenie, "takt_obrazu_pri_obraze") => {
                    // prehrávač si pred filmom VPU zvýši sám (`takt_dekodera::vpu_pre_film`) – pamätaný takt podľa
                    // skutočného, inak by po krátkom filme ostal 666
                    t.zosuladi();
                    let film_teraz = film.bezi() || hybrid.bezi() || tv_domov.prehrava();
                    let setric = chlad::cierny_je_setric(&r, &zh, necinnost, ochrana_pamate, tv_spi);
                    let obrazovka = (r.stav != StavObrazu::Vypnuty && !film_teraz)
                        .then(|| stav_rovin.citaj((r.stav, setric, film_teraz)))
                        .flatten();
                    match crate::takt_obrazu::takt_vpu(r.stav, film_teraz, setric, obrazovka.as_ref()) {
                        // H276: film v režime do 30 Hz (1080p23,976/24/25/30) – 500 MHz podľa riadku `FILM rezim=`
                        // (hybrid nie); prehrávač pred kartou zvýši na 666 sám, zníženie až po 10 s ochrany
                        (_, "film")
                            if !hybrid.bezi()
                                && (film.bezi() || tv_domov.prehrava())
                                && crate::takt_obrazu::TAKT_VPU_FILM_POVOLENY
                                && novinka(&nastavenie, "takt_vpu_film") =>
                        {
                            crate::takt_obrazu::takt_vpu_pri_filme(
                                chladne.as_ref().and_then(ChladnePrehravanie::rezim_filmu),
                            )
                        }
                        v => v,
                    }
                }
                (None, _) => (chlad::takt_vpu(r.stav), "r182"),
            };
            if let Some(t) = takt_vpu.as_mut()
                && t.teraz.is_none_or(|x| ciel_vpu > x)
                && t.nastav(ciel_vpu, dovod_vpu)
            {
                okolie.prekalibruj();
            }
            // obraz sa po prebudení znova otvorí, ak sa medzitým zmenil televízor
            if r.stav == StavObrazu::Zapnuty
                && obrazovka_zmenena
                && !hybrid.bezi()
                && !film.bezi()
                && !tv_domov.bezi()
            {
                obrazovka_zmenena = false;
                drop(displej.take());
                displej = otvor_displej(tv, r.obraz, ostry_obraz(&nastavenie));
                obraz_teraz = displej.as_ref().filter(|d| d.je_kms()).map(|_| r.obraz);
                prekreslit = true;
            }
            if let Some(d) = displej.as_mut().filter(|d| d.je_kms()) {
                if obraz_teraz != Some(r.obraz) {
                    if d.prestav(r.obraz, ostry_obraz(&nastavenie)) {
                        prekreslit = true;
                        okolie.prekalibruj();
                    }
                    obraz_teraz = Some(r.obraz);
                }
                let pred = d.stav_obrazu();
                d.nastav_stav_obrazu(r.stav);
                if d.stav_obrazu() != pred {
                    // nečinný príkon sa zmenil – okolie sa drží, vlastný ohrev sa prepočíta
                    okolie.prekalibruj();
                }
            }
            // A8 (4. 12. 2026): obraz patrí Domovu (vlastný proces) – zhasne a rozsvieti sa rovnako (`OBRAZ …`);
            // H101: šetrič len pri „čiernom“ z nečinnosti – pri ochrane pamäte (R164), skúške zvuku (H67) a spiacom
            // televízore (R181) zhasne rovina
            // H300: kým televízor ukazuje iný vstup (CEC), Domov čierny – stav KLÍČA (CEC, zhasínanie) sa nemení
            let setric_teraz = chlad::cierny_je_setric(&r, &zh, necinnost, ochrana_pamate, tv_spi);
            let (stav_domova, setric_domova) = if novinka(&nastavenie, "cierny_iny_vstup") {
                iny_vstup.pre_domov(r.stav, setric_teraz, tv_domov.prehrava() || film.bezi() || hybrid.bezi())
            } else {
                (r.stav, setric_teraz)
            };
            tv_domov.obraz(stav_domova, setric_domova);
            // H173 (Q2, odporúčanie A): pri `vypni=0` po 2 h šetriča len čierny obraz – riadok raz pri prechode; D1
            // kontroly H180: aj pri „Čiernej obrazovke“ (obraz ostáva čierny, meranie pri nečinnosti potom smie)
            let po_strope =
                r.faza.is_none() && r.stav == StavObrazu::Cierny && zh.po_strope_setrica(necinnost);
            if po_strope && !strop_setrica_ohlaseny {
                hlas(&format!(
                    "TV (A8): šetrič {} h pri vypni=0 (obraz sa nevypína) – ďalej len čierny obraz, skúška A6 \
                     a tepelný pokus pri nečinnosti smú (H173)",
                    chlad::SETRIC_STROP_S / 3600
                ));
            }
            strop_setrica_ohlaseny = po_strope;
            // H67: vypnutý obraz TV (nečinnosť, Vypnúť, televízor zaspal) – meranie smie začať skôr
            stav_obrazu_tv = Some(r.stav);
            // H284: nočný pokus – obraz vypnutý alebo čierny bez šetriča (nič sa nekreslí)
            nocny_obraz_tmavy = r.stav == StavObrazu::Vypnuty
                || (r.stav == StavObrazu::Cierny
                    && !chlad::cierny_je_setric(&r, &zh, necinnost, ochrana_pamate, tv_spi));
            // R181: televízor ide s obrazom krabičky – zapne sa s ním a zaspí s ním
            if let Some(c) = cec.as_mut()
                && cec_obraz != Some(r.stav)
            {
                // R203: preskočené zapnutie sa nezapíše – keď príde človek, televízor sa zapne (predtým si KLÍČ
                // myslel, že televízor už zapol, a po pokuse ho stlačenie nezobudilo)
                let spracovane = match r.stav {
                    // počas pokusu (aj v noci) krabička televízor sama nezapína – len keď ju človek zobudí
                    StavObrazu::Zapnuty if r.faza.is_some() && !r.rusi && necinnost >= 60 => false,
                    // dlhý test (aj po nečakanom reštarte v noci) zapne televízor len pre človeka; H382: aj štart po
                    // aktualizácii v obraze u používateľa
                    StavObrazu::Zapnuty
                        if (dlhy || (po_aktualizacii && n.is_none_or(|n| n.pouzivatel))) && !clovek_bol =>
                    {
                        false
                    }
                    StavObrazu::Zapnuty => {
                        c.obraz_zapnuty();
                        tv_budenie_od = Some(Instant::now());
                        true
                    }
                    // dlhý test na noc: televízor ide spať vždy, keď krabička vypne obraz (vlastník tak chcel)
                    StavObrazu::Vypnuty if dlhy => {
                        c.uspi_tv_hned();
                        true
                    }
                    StavObrazu::Vypnuty => {
                        c.obraz_vypnuty();
                        true
                    }
                    StavObrazu::Cierny => true,
                };
                if spracovane {
                    cec_obraz = Some(r.stav);
                }
            }
            // R203: televízor sa ani 5 s po prebudení neozval (spí bez HPD, krabička nemá adresu CEC) – reštart
            // linky HDMI, rovnako ako 5× tlačidlo (vlastník 24. 11.: až to televízor zobudilo); raz za prebudenie
            if let Some(t) = tv_budenie_od
                && t.elapsed() >= Duration::from_secs(5)
            {
                tv_budenie_od = None;
                if cec.as_ref().is_some_and(|c| c.caka_na_televizor())
                    && displej.as_ref().is_some_and(|d| d.stav_obrazu() == StavObrazu::Zapnuty)
                {
                    hlas("CEC: televízor sa po prebudení neozval – reštart linky HDMI (R203)");
                    rucny_restart = true;
                }
            }
            // R185: strážca linky HDMI – televízor cez SCDC hlási, či signál prijíma; keď sa zasekne, krabička
            // mu vráti nezakódovaný režim alebo reštartuje linku (vypne a zapne obraz)
            if pid1
                && !skuska
                && straz_hdmi
                && let Some(d) = displej.as_mut()
                && d.je_kms()
            {
                let teraz = Instant::now();
                let signal = d.stav_obrazu() != StavObrazu::Vypnuty;
                if d.stav_obrazu() != linka_stav {
                    linka_stav = d.stav_obrazu();
                    linka_od = teraz;
                }
                if ddc.is_none() && signal && teraz >= ddc_dalsi_pokus {
                    match hdmi::Ddc::otvor(Path::new("/")) {
                        Ok(x) => ddc = Some(x),
                        Err(e) => {
                            hdmi_chyba = Some(e.to_string());
                            ddc_dalsi_pokus = teraz + Duration::from_secs(60);
                        }
                    }
                }
                let rucny = std::mem::take(&mut rucny_restart);
                let mut restart = rucny;
                if signal
                    && hdmi_kontrola.elapsed() >= Duration::from_secs(5)
                    && let Some(x) = ddc.as_ref()
                {
                    hdmi_kontrola = teraz;
                    match x.stav() {
                        Ok(st) => {
                            if st.caka_kodovanie(d.takt_khz(), hdmi::krabicka_koduje(Path::new("/"))) {
                                if x.zrus_kodovanie().is_ok() {
                                    hdmi_oprav += 1;
                                    hlas(&format!(
                                        "HDMI: televízor čakal zakódovaný signál, krabička nekóduje ({}) – vrátený",
                                        st.popis()
                                    ));
                                    restart = true;
                                }
                            } else if !st.zamknuty()
                                && !tv_spi
                                && linka_od.elapsed() >= Duration::from_secs(8)
                            {
                                restart = true;
                                if restarty_linky.len() < 3 {
                                    hlas(&format!(
                                        "HDMI: televízor signál nezamkol ({}) – reštart linky",
                                        st.popis()
                                    ));
                                } else if !limit_hlaseny {
                                    hlas(&format!(
                                        "HDMI: televízor signál nezamkol ({}) – už 3 reštarty za 10 min, strážca čaká \
                                         (ručne 5× tlačidlo; inak televízor na 1 min zo zásuvky)",
                                        st.popis()
                                    ));
                                    limit_hlaseny = true;
                                }
                            } else if st.zamknuty() && !hdmi_zamknuty {
                                hlas(&format!("HDMI: televízor signál prijíma ({})", st.popis()));
                            }
                            hdmi_zamknuty = st.zamknuty();
                            hdmi_stav = Some(st);
                            hdmi_chyba = None;
                        }
                        Err(e) => {
                            // monitor cez redukciu alebo televízor HDMI 1.4 – SCDC nemá, skúsi sa až o minútu
                            hdmi_chyba = Some(format!("televízor bez SCDC alebo neodpovedá ({e})"));
                            hdmi_kontrola = teraz + Duration::from_secs(55);
                        }
                    }
                }
                restarty_linky.retain(|t| t.elapsed() < Duration::from_secs(600));
                if restarty_linky.len() < 3 {
                    limit_hlaseny = false;
                }
                if restart && signal && (rucny || restarty_linky.len() < 3) {
                    let stav = d.stav_obrazu();
                    d.nastav_stav_obrazu(StavObrazu::Vypnuty);
                    std::thread::sleep(Duration::from_millis(1500));
                    d.nastav_stav_obrazu(stav);
                    restarty_linky.push(Instant::now());
                    hdmi_restartov += 1;
                    linka_od = Instant::now();
                    hlas(&format!(
                        "HDMI: linka reštartovaná ({})",
                        if rucny { "ručne – 5× tlačidlo" } else { "strážca" }
                    ));
                }
            }
            if let Some(t) = takt_vpu.as_mut()
                && t.teraz.is_some_and(|x| ciel_vpu < x)
                && (t.smie_znizit() || dovod_vpu == "pokus")
                && t.nastav(ciel_vpu, dovod_vpu)
            {
                okolie.prekalibruj();
            }
            if periferie_teraz != Some(r.periferie) {
                let p = r.periferie;
                // R159; O2 (H187): spúšťací USB kľúč bdie
                (usb_nastavene, usb_kluc_bdie) =
                    nastav_usb_uloziska(p && !usb_spanok_zakazany, &nastavenie, kmsg.kluc_usb.as_deref());
                // R191: celý strom USB (klávesnica, myš, čip siete, rozbočovače) spí, keď sa nič nedeje
                if novinka(&nastavenie, "usb_strom") {
                    // R239: Odroid 27. 11. – USB kľúč za rozbočovačom VL817 sa pri štarte vôbec neohlásil; strom
                    // USB spal od 1,6 s. Rozbočovače smú spať až od 20. s (potom ich prebudí nové zariadenie).
                    usb_strom = chlad::nastav_spanok_usb_stromu(
                        Path::new("/"),
                        p && usb_strom_po_starte && !usb_strom_hybrid,
                    );
                    usb_strom_od = if p { chlad::cas_spanku_usb_stromu(Path::new("/")) } else { None };
                    usb_zbernica_od = if p { chlad::cas_spanku_zbernice_usb(Path::new("/")) } else { None };
                    usb_koren_od = if p { chlad::cas_spanku_korenov_usb(Path::new("/")) } else { None };
                }
                regulator.nastav_parkovanie(parkovat_mozno && p);
                alr = SietPodlaPotreby::nova();
                alr_vzorka = None;
                for (meno, k) in kable.drain() {
                    if k.riadeny() {
                        let _ = sys::zapni_rozhranie(&meno);
                    }
                }
                let mut siete = Vec::new();
                for rz in supis.siet.iter().filter(|x| !x.bezdrotove) {
                    // H300: čip siete bez EEE ani pri pôvodných perifériách gigabit nedostane
                    // H347: bez `siet_uspora=ano` plná ponuka čipu (alebo `siet_rychlost=100`) – ako pri pripojení
                    let mbs = if siet_uspora(&nastavenie) {
                        if !p && !siet_bez_gigabitu { 1000 } else { 100 }
                    } else {
                        strop_linky(&nastavenie, rz.cip.as_deref())
                    };
                    if let Ok(true) = sys::ethernet_rychlost(&rz.meno, mbs) {
                        siete.push(rz.meno.clone());
                    }
                }
                usb_spanok_od = if p && !usb_spanok_zakazany {
                    chlad::cas_spanku_usb(Path::new("/"), usb_kluc_bdie.as_deref())
                } else {
                    None
                };
                hlas(&format!(
                    "periférie {}: {} · jadrá v pokoji {} · sieť {}{}",
                    if p { "úsporné" } else { "pôvodné" },
                    crate::usb_kluc::popis_uloziska(
                        p && !usb_spanok_zakazany,
                        &usb_nastavene,
                        usb_kluc_bdie.as_deref()
                    ),
                    if p { "zaparkované" } else { "pracujú" },
                    if !siet_uspora(&nastavenie) {
                        "pevná linka – dohodnutá raz pri pripojení, EEE vypnuté (H347)"
                    } else if siet_bez_gigabitu {
                        "100 Mb/s bez gigabitu (H300)"
                    } else if p {
                        "100 Mb/s, gigabit podľa potreby"
                    } else {
                        "s gigabitom"
                    },
                    if siete.is_empty() {
                        String::new()
                    } else {
                        format!(" (zmenené: {})", siete.join(", "))
                    }
                ));
                periferie_teraz = Some(p);
                okolie.prekalibruj();
            }
            // R178: nepoužité radiče kariet (eMMC Androidu, Wi-Fi bez ovládača) – odpojené pri úsporných
            // perifériách; až minútu po štarte, keď dobehne meranie úložiska
            let chce_odpojit =
                pid1 && !skuska && r.periferie && r.radice && hore >= 60.0 && novinka(&nastavenie, "radice");
            // R215: nosiče záznamov sa zisťujú na pozadí – kým nie sú známe, nič sa neodpája
            if chce_odpojit
                && radice_stav != Some(true)
                && let Some(zname) = nosice.as_ref()
            {
                // R188: chránené sú aj nosiče záznamov (Odroid zo vstavanej eMMC má na nej nastavenie aj záznamy)
                let mut chranene: Vec<String> =
                    nastavenie.as_ref().map(|(c, _)| c.clone()).into_iter().collect();
                chranene.extend(zname.iter().cloned());
                for rd in radice::nepouzite_radice(Path::new("/"), &chranene) {
                    match radice::odpoj(&rd) {
                        Ok(()) => radice_odpojene.push(rd),
                        Err(e) => hlas(&format!("radič {} sa nepodarilo odpojiť: {e}", rd.riadok())),
                    }
                }
                hlas(&format!("nepoužité radiče kariet (R178): {}", popis_radicov(&radice_odpojene, true)));
                radice_stav = Some(true);
                okolie.prekalibruj();
            } else if radice_stav == Some(true) && !(r.periferie && r.radice) {
                for rd in radice_odpojene.drain(..) {
                    if let Err(e) = radice::pripoj(&rd) {
                        hlas(&format!("radič {} sa nepodarilo znova pripojiť: {e}", rd.riadok()));
                    }
                }
                hlas("nepoužité radiče kariet (R178): znova pripojené");
                radice_stav = Some(false);
                okolie.prekalibruj();
            }
            // R167: hlboký spánok jadier – vlastný ovládač jadra; len pri bežiacom strážnom časovači, s poistkou
            // na karte a nie počas tepelného pokusu (fázy sa porovnávajú s predošlými pokusmi)
            // R238: až keď je meranie celé zapísané a nič nečaká na kartu – Odroid C4 24. aj 26. 11. zamrzol
            // hneď po zapnutí hlbokého spánku, keď sa ešte zapisoval posledný záznam pokusu (stratil sa)
            let meranie_dobehlo = merania.as_ref().is_none_or(|m| match m.stav() {
                obrazovka::Samomeranie::Hotove { .. } => true,
                obrazovka::Samomeranie::Pripravuje => nastavenie
                    .as_ref()
                    .is_some_and(|(_, n)| n.meranie == Some(false) || crate::server_zberaca::je_server(n)),
                _ => false,
            });
            let chce_spanok = pid1
                && !skuska
                && r.jadra_spia
                && strazny.is_some()
                && hore >= 120.0
                && meranie_dobehlo
                && pozadie.is_empty()
                && novinka(&nastavenie, "spanok_jadier");
            let spustaci = nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string());
            if spanok_jadier.krok(chce_spanok, spustaci.as_deref(), novinka(&nastavenie, "casovac_budenia")) {
                okolie.prekalibruj();
            }
        }
        if let Some(r) = stopky.bod("tv_chlad_cec", hore_ms()) {
            hlas(&r);
        }
        let chlad_stav = tv.then(|| {
            let mut casti = Vec::new();
            if let Some(d) = displej.as_ref() {
                casti.push(d.popis());
            }
            // tok pamäte na obrazovke najviac raz za minútu (prekreslenie by meranie samo ovplyvnilo)
            if let Some(t) = tok_pamate
                && tok_zobrazeny.is_none_or(|(k, _)| k.elapsed() >= Duration::from_secs(60))
            {
                tok_zobrazeny = Some((Instant::now(), t));
            }
            if let Some((_, t)) = tok_zobrazeny {
                casti.push(t.popis());
            }
            if periferie_teraz == Some(true) {
                if let (Some(od), Some(teraz)) =
                    (usb_spanok_od, chlad::cas_spanku_usb(Path::new("/"), usb_kluc_bdie.as_deref()))
                {
                    let (spi, bdie) = (teraz.0.saturating_sub(od.0), teraz.1.saturating_sub(od.1));
                    if spi + bdie > 10_000 {
                        casti.push(format!(
                            "USB kľúč spí {:.0} %",
                            (spi as f64 / (spi + bdie) as f64 * 10.0).round() * 10.0
                        ));
                    }
                }
                if kable.values().any(|k| k.riadeny()) {
                    // R191: čip siete spí (bez kábla alebo sieť zatiaľ nič nepotrebuje)
                    casti.push(if kabel_zapojeny.values().any(|z| *z) {
                        "sieť spí – kábel zapojený, zatiaľ ju nič nepotrebuje".to_string()
                    } else {
                        "čip siete spí – bez kábla".to_string()
                    });
                } else if !siet_uspora(&nastavenie) {
                    casti.push("sieť pevná (H347)".to_string());
                } else {
                    casti.push(format!("sieť {} podľa potreby", rychlost_siete(alr.mbs)));
                }
                if usb_strom > 0
                    && let (Some(od), Some(t)) = (usb_strom_od, chlad::cas_spanku_usb_stromu(Path::new("/")))
                {
                    let (spi, bdie) = (t.0.saturating_sub(od.0), t.1.saturating_sub(od.1));
                    if spi + bdie > 10_000 {
                        let zbernica = match (usb_zbernica_od, chlad::cas_spanku_zbernice_usb(Path::new("/")))
                        {
                            (Some(od), Some(t)) => {
                                let (s, b) = (t.0.saturating_sub(od.0), t.1.saturating_sub(od.1));
                                format!(" (zbernica {:.0} %)", s as f64 * 100.0 / (s + b).max(1) as f64)
                            }
                            _ => String::new(),
                        };
                        casti.push(format!(
                            "USB spí {:.0} %{zbernica}",
                            (spi as f64 / (spi + bdie) as f64 * 10.0).round() * 10.0
                        ));
                    }
                }
                if regulator.zaparkovane() {
                    casti.push("jadrá zaparkované".into());
                }
            }
            if faza_teraz.is_none() {
                let n = nastavenie.as_ref().map(|(_, n)| n);
                let zh = Zhasinanie::pre_tv(n.and_then(|n| n.zhasni_min), n.and_then(|n| n.vypni_min));
                if let Some(c) = zh.cierny_po_s.or(zh.vypnuty_po_s) {
                    casti.push(format!("zhasne po {} min – prebudí ho ovládač", c / 60));
                }
            }
            obrazovka::Chlad {
                text: casti.join(" · "),
                pokus: faza_teraz
                    .map(|f| {
                        let koniec = merania.as_ref().and_then(|m| m.zaciatok_s()).unwrap_or(0)
                            + (f as u64 + 1) * chlad::FAZA_S;
                        format!(
                            "pokus {}/{} {} – do {}",
                            f + 1,
                            pocet_faz,
                            fazy[f].nazov,
                            samomeranie::cas(koniec)
                        )
                    })
                    .or_else(|| pokus_hotovy_text.clone()),
            }
        });
        let stav = (teplota.map_or(-1000, |t| (t * 2.0).round() as i64), regulator.index());
        let mut meranie_karty = crate::posledna_sanca::zamkni(&meranie).clone();
        if let MeranieKarty::Bezi(mb) = meranie_karty {
            // ak karta 20 s neposunie meranie ďalej, povieme to otvorene
            if posledne_mb != Some(mb) {
                posledne_mb = Some(mb);
                zmena_merania = Instant::now();
            } else if zmena_merania.elapsed() > Duration::from_secs(20) {
                meranie_karty = MeranieKarty::Zaseknute(mb);
            }
        }
        if let MeranieKarty::Zaseknute(mb) = meranie_karty
            && !matches!(zobrazene_meranie, MeranieKarty::Zaseknute(_))
        {
            // H187 (O1): aj zberaču (najviac raz za 10 min) – 9. 12. stratený kľúč videl len miestny denník
            hlas_zberacu_raz_za_okno(
                &format!("meranie karty {merana_karta} stojí pri {mb} MB – karta neodpovedá"),
                &mut stoji_zberacu,
            );
        }
        let nove_meranie = meranie_karty != zobrazene_meranie;
        let pamat_vysledok = *crate::posledna_sanca::zamkni(&test_pamate);
        // aj na skúšku pamäte (R120)
        let pamat_bezi = pamat_vysledok.is_none();
        // R122: samomeranie začne, keď je systém pripravený – skúška pamäte a meranie karty (ktoré procesor
        // na chvíľu zaťažia) sú hotové, takže meranie teploty neovplyvnia
        // A11: server zberača nemeria
        let vypnute = nastavenie
            .as_ref()
            .is_some_and(|(_, n)| n.meranie == Some(false) || crate::server_zberaca::je_server(n));
        // H67: meranie pri nečinnosti (krabička s Domovom) – začiatok, prerušenie klávesom, koniec
        let pokus_chce =
            nastavenie.as_ref().and_then(|(_, n)| n.pokus).unwrap_or(TEPELNY_POKUS_KARTY && !pokus_hotovy_tu)
                || dlhy;
        // H373: v režime používateľa žiadne meranie pri nečinnosti – skúšobný film A6 ani skúška zvuku HDMI (čierny
        // obraz) by sa rodine po 11 min nečinnosti ukázali na televízore; meranie karty tiež nie (výsledok netreba)
        let merat_pri_necinnosti = crate::start_obraz::merat_pri_necinnosti(
            pid1 && tv && nastavenie.as_ref().is_some_and(|(_, n)| n.pouzivatel),
        );
        let film_treba = cfg!(target_pointer_width = "64")
            && merat_pri_necinnosti
            && tv
            && !model.contains("ODROID-C4")
            && novinka(&nastavenie, "dekoder")
            && !nastavenie.as_ref().is_some_and(|(_, n)| crate::server_zberaca::je_server(n));
        let zaznam_hotovy = vypnute
            || merania.as_ref().is_none_or(|m| matches!(m.stav(), obrazovka::Samomeranie::Hotove { .. }));
        let pokus_aktivny = pokus && !pokus_zastaveny && pokus_hotovy_text.is_none();
        let udalost_merania = odklad.krok(
            &crate::odklad_merania::Necinnost {
                bez_klavesu: posledna_aktivita.elapsed(),
                obraz_vypnuty: stav_obrazu_tv == Some(StavObrazu::Vypnuty),
                pouziva_sa: tv_domov.prehrava() || hybrid.bezi(),
                setric: setric_od.map(|t| t.elapsed()),
                chladno: teplota.is_none_or(|t| t < profil.ciel),
                pripravene: hore >= 60.0 && !pamat_bezi && !skusky_bezia && !film.bezi(),
                hotovo: !merat_pri_necinnosti
                    || (zaznam_hotovy
                        && skusky_hotove
                        && !skusky_bezia
                        && (!film_treba || film.hotovo())
                        && !pokus_aktivny),
            },
            Instant::now(),
        );
        if let Some(u) = udalost_merania {
            hlas_aj_zberacu(&u.riadok());
            match u {
                crate::odklad_merania::Udalost::Spustene { .. } => {
                    crate::odklad_merania::nastav_prerusenie(false);
                    if let Some(u) = karta_odlozena.take() {
                        merana_karta = u.meno.clone();
                        spusti_meranie(u, meranie.clone());
                    }
                    if let Some(m) = merania.as_mut() {
                        m.skusky_spustene(Instant::now());
                    }
                }
                crate::odklad_merania::Udalost::Prerusene { .. } => {
                    // najprv čo sa zopakuje (vlákno, ktoré dobehlo celé, ostane hotové), potom príznak pre vlákna
                    let mut co: Vec<&str> = Vec::new();
                    if skuska_videa.prerus() {
                        co.push("video");
                    }
                    if skuska_zvuku.prerus() {
                        co.push("zvuk");
                    }
                    if skuska_hevc.prerus() {
                        co.push("HEVC a zvuk (R6)");
                    }
                    crate::odklad_merania::nastav_prerusenie(true);
                    if !co.is_empty() {
                        hlas(&format!(
                            "meranie (H67): skúšky na pozadí končia – {} (zopakujú sa)",
                            co.join(", ")
                        ));
                    }
                    if let Some(t) = film.prerus() {
                        hlas_aj_zberacu(&t);
                    }
                    // tepelný pokus nikdy počas používania – ďalej chladný režim, obrazovku dostane Domov
                    if pokus_aktivny {
                        pokus_zastaveny = true;
                        hlas_aj_zberacu(
                            "tepelný pokus: zastavený klávesom (H67) – ďalej chladný režim, Domov",
                        );
                    }
                }
                _ => {}
            }
        }
        // v skúške sa počká aj na koniec merania karty (najviac 60 s); H67: meranie karty mohlo práve začať (meranie
        // pri nečinnosti) – samomeranie počká naň
        let meranie_bezi =
            matches!(meranie_karty, MeranieKarty::Caka | MeranieKarty::Bezi(_)) && !merana_karta.is_empty();
        // R160: na TV krabičke s vlastným ovládačom obrazu sa namiesto 30-minútového merania robí tepelný
        // pokus (9 fáz po 15 min); R199: sám raz na každom zariadení, `pokus=ano` vždy, `pokus=nie` nikdy
        // H67: na krabičke s Domovom len pri nečinnosti
        if tv
            && !pokus
            && (!odklad.odlozene() || odklad.bezi())
            && !vypnute
            && merania.as_ref().is_some_and(|m| m.zaciatok_s().is_none())
            && (nastavenie
                .as_ref()
                .and_then(|(_, n)| n.pokus)
                .unwrap_or(TEPELNY_POKUS_KARTY && !pokus_hotovy_tu)
                || dlhy)
            && displej.as_ref().is_some_and(|d| d.je_kms())
        {
            merania = Some(zaznam::Riadenie::s_milnikmi(chlad::milniky_pokusu(pocet_faz)));
            pokus = true;
        }
        // R218: pokus potrebuje vlastný ovládač obrazu (fázy menia obraz) – bez neho len 30-minútové samomeranie;
        // hlásenie pri štarte („urobí sa sám“) sa tu opraví, aby záznam hovoril pravdu
        if tv
            && !pokus
            && !pokus_bez_kms_ohlaseny
            && !vypnute
            && merania.as_ref().is_some_and(|m| m.zaciatok_s().is_some())
            && nastavenie
                .as_ref()
                .and_then(|(_, n)| n.pokus)
                .unwrap_or(TEPELNY_POKUS_KARTY && !pokus_hotovy_tu)
        {
            pokus_bez_kms_ohlaseny = true;
            hlas(
                "tepelný pokus (R199): nespustený – vlastný ovládač obrazu nebeží (obraz od firmvéru); namiesto neho \
                 30-minútové samomeranie",
            );
        }
        // R244: rýchla skúška – záverečný záznam až po skúškach; R248: počas skúšok strážca naplno; H67: skúšky
        // odložené do nečinnosti (alebo prerušené klávesom) – záverečný záznam (HOTOVÉ) počká na ne
        if let Some(m) = merania.as_mut() {
            m.skusky_bezia(skusky_bezia);
            m.odlozene_skusky(odklad.odlozene() && !skusky_hotove && !skusky_bezia);
        }
        regulator.nastav_naplno(skusky_bezia);
        // H173 (N1, skúška 9. 12. 19:12 na 02; S4 kontroly H180): šetrič na TV (aj „Čierna obrazovka“) meranie pri
        // nečinnosti neprerušuje – skúška A6 ani tepelný pokus obrazovku nepreberú pred očami človeka; počkajú na
        // vypnutý obraz, spiaci televízor (CEC) alebo strop 2 h pri `vypni=0` (Q2, D1). Na 32-bitových doskách šetrič
        // nie je (`BezFilmu`).
        let setric_na_tv = tv_domov.setric_na_obrazovke() && !tv_spi && !strop_setrica_ohlaseny;
        if setric_na_tv {
            setric_naposledy = Some(Instant::now());
        }
        // H187 (O3): začiatok šetriča (prechod na menšiu rovinu) – meranie pri nečinnosti nie v tej istej sekunde
        if tv_domov.setric_na_obrazovke() {
            setric_od.get_or_insert_with(Instant::now);
        } else {
            setric_od = None;
        }
        // vlákno F (R409–R411): hybridný obraz z HYBRID.TXT – až keď meranie a skúšky dobehli, nie počas tepelného
        // pokusu ani na serveri zberača. Strážca teploty, strážny časovač a zber procesov bežia ďalej; počas
        // hybridu sa krabička nepýta na aktualizácie ani nereštartuje (aktualizacia::hybrid_bezi).
        {
            let meranie_dobehlo = merania.as_ref().is_none_or(|m| match m.stav() {
                obrazovka::Samomeranie::Hotove { .. } => true,
                obrazovka::Samomeranie::Pripravuje => {
                    nastavenie.as_ref().is_some_and(|(_, n)| n.meranie == Some(false))
                }
                _ => false,
            });
            let smie_zaklad = pid1
                && !skuska
                && !len_sledovanie
                && hore >= 60.0
                && meranie_dobehlo
                && !skusky_bezia
                && !(pokus && faza_teraz.is_some())
                && !nastavenie.as_ref().is_some_and(|(_, n)| crate::server_zberaca::je_server(n));
            // H67: na krabičke s Domovom nič z toho nečaká na meranie – Domov hneď, hybrid (HYBRID.TXT, dlaždica)
            // hneď; meranie pri nečinnosti
            let odlozene = odklad.odlozene();
            let smie_bez_merania = pid1
                && !skuska
                && !len_sledovanie
                && !(pokus && faza_teraz.is_some())
                && !nastavenie.as_ref().is_some_and(|(_, n)| crate::server_zberaca::je_server(n));
            // H67: tepelný pokus pri nečinnosti potrebuje obrazovku KLÍČA (fázy menia obraz) – Domov ju odovzdá a kým
            // pokus beží, nevracia sa (kláves pokus zastaví)
            let drzi_pokus = odlozene
                && ((pokus && !pokus_zastaveny && pokus_hotovy_text.is_none())
                    || (odklad.bezi()
                        && pokus_chce
                        && !pokus
                        && merania.as_ref().is_some_and(|m| m.zaciatok_s().is_none())));
            // A6: skúška prehrávania filmu – na TV krabičkách, keď nebeží hybrid; obrazovku preberie prehrávač
            #[cfg(target_pointer_width = "64")]
            {
                // H67: na krabičke s Domovom film len pri meraní pri nečinnosti – obrazovku mu najprv odovzdá Domov
                // (obraz do `/run`, po skúške Domov z pamäte)
                // H173 (N1): počas šetriča (`setric_na_tv`) nie – skúšobný film by ho prerušil
                let a6_chce = odlozene
                    && odklad.bezi()
                    && smie_zaklad
                    && film_treba
                    && !hybrid.bezi()
                    && film.chce_obrazovku();
                if a6_chce && setric_na_tv {
                    if !a6_caka_na_setric {
                        hlas("meranie pri nečinnosti: skúška prehrávania A6 počká – na TV je šetrič (H173)");
                    }
                } else if a6_chce {
                    tv_domov.odovzdaj_meraniu(false);
                }
                // S3 kontroly H180: po prerušení klávesom (alebo konci čakania) znova od začiatku – riadok pri ďalšej
                // nečinnosti znova
                a6_caka_na_setric = a6_chce && setric_na_tv;
                // R273: na Odroide C4 zatiaľ nie – 29. 11. 2026 po HOTOVÉ merania (12:28, a77f37f – prvá verzia
                // so skúškou filmu) sa Odroid odmlčal a do večera sa neozval (hypotéza: zamrznutie pri prehrávaní);
                // X96 (ten istý čip) skúšku prešiel (15:27, stav=ok). Kým sa príčina nezmeria, film len na X96.
                let smie_film = smie_zaklad
                    && tv
                    && !model.contains("ODROID-C4")
                    && !hybrid.bezi()
                    && novinka(&nastavenie, "dekoder")
                    && if odlozene {
                        // bez dekodéra sa skúška vybaví hneď (riadok „nespustí sa“) – Domov ostáva
                        odklad.bezi() && !(tv_domov.bezi() && film.chce_obrazovku())
                    } else {
                        !tv_domov.bezi()
                    };
                let (krok, hlasenia) = film.krok(smie_film);
                // A8: film je činnosť – obraz ani televízor nezhasnú uprostred filmu; H67: skúška pri nečinnosti nie
                // (kláves ju preruší, televízor sa kvôli nej nebudí cez CEC)
                if !odlozene && (film.bezi() || krok == crate::prehravac::Krok::ObnovObrazovku) {
                    posledna_aktivita = Instant::now();
                }
                // výsledok skúšky prehráva až po HOTOVÉ merania – do záznamu sa nedostane, preto aj zberaču
                // (riadok v denníku servera a v _prehlad.txt na PC)
                for t in hlasenia {
                    hlas(&t);
                    crate::zber::hlasenie(&t);
                    // H86: začiatok filmu, úsek FILM_TEPLO, koniec – chladné prehrávanie
                    chladne_riadok(&mut chladne, &t, teplota, profil, None);
                }
                match krok {
                    crate::prehravac::Krok::UvolniObrazovku => {
                        drop(displej.take());
                        obraz_teraz = None;
                    }
                    crate::prehravac::Krok::ObnovObrazovku => {
                        displej = otvor_displej(tv, ciel_obrazu(&nastavenie), ostry_obraz(&nastavenie));
                        obraz_teraz =
                            displej.as_ref().filter(|d| d.je_kms()).map(|_| ciel_obrazu(&nastavenie));
                        prekreslit = true;
                    }
                    crate::prehravac::Krok::Nic => {}
                }
            }
            // R279: druhý oddiel karty ORCHIDEA aj na krabičkách (vlastník 29. 11. 2026, 18:07–18:08: „nech sa
            // automatizujú úlohy“) – po dobehnutí merania (zápis ~16 MB nesmie ovplyvniť meranie), vo vlákne, len na
            // spúšťacom disku (na X96 USB kľúč – nikdy vnútorná pamäť). Server ho robí sám pri štarte (R271).
            if smie_zaklad
                && !druhy_oddiel_skuseny
                && let Some((disk, n_karty)) = nastavenie.as_ref()
            {
                druhy_oddiel_skuseny = true;
                // H317: diagnostika karty a kľúča Hýfou (len pri `hyfa=ano`)
                let hyfa_ulozisko = tv && n_karty.robot == Some(true);
                let disk = disk.trim_start_matches("/dev/").to_string();
                if let Some(nosic) = crate::zaznam::nosic_spustaciho(Some(&disk)) {
                    let _ = std::thread::Builder::new().name("druhy-oddiel".into()).spawn(move || {
                        // kontrola karty (1. 12. 2026), oprava nepripojených oddielov (2. 12.) – pred prípadným
                        // zakladaním druhého oddielu
                        hlas_aj_zberacu(&crate::kontrola_karty::riadok(&disk, &nosic.popis));
                        let _ = crate::oddiel_merani::zaisti_druhy(
                            &nosic.oddiel,
                            crate::oddiel_merani::MENOVKA_KARTY,
                            hlas_aj_zberacu,
                        );
                        // H317: CID/CSD, chyby V/V, rýchlosť, falošná kapacita len na voľnom mieste dátovej časti
                        if hyfa_ulozisko {
                            let r = crate::diagnostika_uloziska::riadok(&disk, &nosic.popis);
                            crate::hyfa_zdravie::zapamataj_ulozisko(&r);
                            hlas_aj_zberacu(&r);
                        }
                    });
                }
            }
            // H396: jemnejšie stopky úseku Domov – hybrid – Hýfa (pri štarte X96 stál 5 s; riadky START_FAZA
            // faza=slucka_… len pri pomalom úseku pred Domovom)
            if let Some(r) = stopky.bod("film_oddiel", hore_ms()) {
                hlas(&r);
            }
            // A8: Domov – až keď je za nami skúška prehrávania aj hybrid (HYBRID.TXT má prednosť)
            #[cfg(target_pointer_width = "64")]
            {
                let domov = nastavenie.as_ref().and_then(|(_, n)| n.domov) == Some(true);
                // H173 (S4 kontroly H180): tepelný pokus pri nečinnosti počas šetriča počká ako skúška A6
                if drzi_pokus && setric_na_tv {
                    if !pokus_caka_na_setric {
                        hlas("meranie pri nečinnosti: tepelný pokus počká – na TV je šetrič (H173)");
                    }
                } else if drzi_pokus {
                    tv_domov.odovzdaj_meraniu(true);
                }
                pokus_caka_na_setric = drzi_pokus && setric_na_tv;
                // H67: pri odklade Domov hneď – nečaká na meranie ani skúšky (tie čakajú na nečinnosť); HYBRID.TXT má
                // prednosť ako doteraz
                let smie_tv = crate::odklad_merania::smie_domov(
                    odlozene,
                    &crate::odklad_merania::BranaDomova {
                        zaklad: smie_bez_merania,
                        domov: tv && domov,
                        meranie_dobehlo: smie_zaklad,
                        film_bezi: film.bezi(),
                        hybrid_bezi: hybrid.bezi(),
                        hybrid_hotovo: hybrid.hotovo(),
                        drzi_pokus,
                    },
                );
                let (krok, hlasenia) = tv_domov.krok(smie_tv);
                if let Some(r) = stopky.bod("domov_krok", hore_ms()) {
                    hlas(&r);
                }
                // H162: nový balík `_domov` od zberača (proces 1 ho dal do `/run`) – bežiaci Domov ho prevezme a dlaždice
                // prekreslí; Domov, ktorý nebeží, si ho prečíta pri štarte
                #[cfg(target_pointer_width = "64")]
                if crate::domov_zberaca::vezmi_novy() {
                    tv_domov.domov_zo_zberaca();
                }
                // H373: fázy štartu – Domov dostal obrazovku, Domov nakreslil prvý obraz (riadok `TV štart Domova`)
                if pid1
                    && krok == crate::prehravac::Krok::UvolniObrazovku
                    && let Some(r) = fazy_startu.faza("domov_spusteny", hore_ms())
                {
                    hlas(&r);
                }
                let domov_nakresleny = pid1 && hlasenia.iter().any(|t| t.contains("TV štart Domova"));
                // H443: nový proces Domova nakreslil prvý obraz (štart, návrat po hybride či meraní) – otázka hlásení
                // chýb pri prvom štarte o 2 s, nie až 20 s po štarte KLÍČA
                if hlasenia.iter().any(|t| crate::hlasenia_von::prvy_obraz_domova(t)) {
                    otazka_hlaseni.domov_nakresleny(start.elapsed().as_secs_f64());
                }
                for t in hlasenia {
                    hlas(&t);
                    crate::zber::hlasenie(&t);
                    // H86: riadky prehrávača preposlané Domovom (`TV FILM …`) – chladné prehrávanie; H400: v režime
                    // používateľa sa pod 90 °C neuplatní (dovetok riadku)
                    chladne_riadok(
                        &mut chladne,
                        &t,
                        teplota,
                        profil,
                        teplo_pouzivatela.then_some(crate::strazca::POZNAMKA_H400),
                    );
                }
                if domov_nakresleny && let Some(r) = fazy_startu.faza("domov", hore_ms()) {
                    hlas(&r);
                    // H378: koľkokrát obraz od jadra po Domov preblikol (zmeny režimu, čierne medzisnímky)
                    hlas(&crate::start_obraz::suhrn().riadok());
                    stopky.vypni();
                    // obrázok štartu v pamäti (až 8 MB) späť systému – KLÍČ beží stále
                    crate::start_obraz::uvolni();
                    // H373: riadky START_FAZA hneď do čiernej skrinky na kľúči (inak až o 10 min) a značka prvého štartu
                    let disk = nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string());
                    let _ = std::thread::Builder::new().name("start-hotovy".into()).spawn(move || {
                        crate::cierna_skrinka::zapis_hned();
                        if let Some(d) = disk {
                            match crate::start_obraz::zapis_znacku(&d, crate::VERZIA) {
                                Ok(true) => {
                                    hlas("START_PRVY značka zapísaná – ďalší štart bude bežný (H373)")
                                }
                                Ok(false) => {}
                                Err(e) => hlas(&format!("START_PRVY značka sa nezapísala ({e}) (H373)")),
                            }
                        }
                    });
                }
                // H318: klon karty – prehľad diskov po udalosti jadra, odpovede Domova (brána človeka), vlákno a otázky
                // pre Domov. Ponuka len pri Domove bez filmu, hybridu, sťahovania a reštartu; počas klonu je to činnosť
                // (obraz nezhasne, meranie pri nečinnosti a Hýfa počkajú) a aktualizácia čaká
                if udalost {
                    klon.udalost_jadra();
                }
                let domov_moze = tv
                    && domov
                    && tv_domov.bezi()
                    && !tv_domov.prehrava()
                    && !film.bezi()
                    && !hybrid.bezi()
                    && !crate::aktualizacia::zapisuje_alebo_restartuje();
                let odpovede_domova = tv_domov.vezmi_odpovede();
                // H353: oznam poistky horúčavy – človek ho potvrdil (OK, Späť) → zavrieť panel
                if let Some(id) = otazka_horucavy
                    && odpovede_domova
                        .iter()
                        .filter_map(|r| crate::otazka::odpoved_z_riadku(r))
                        .any(|(i, _)| i == id)
                {
                    tv_domov.otazka(&crate::otazka::riadok_zavri(id));
                    otazka_horucavy = None;
                    hlas_aj_zberacu(&format!("TEPLO_POISTKA oznam id={id} potvrdený – zavretý (H353)"));
                }
                // H355: režim používateľa (H340) – 60 s po štarte (alebo po strate siete) bez spojenia (linka a adresa
                // IP z routera) → oznam na TV mimo filmu a jeden riadok do denníka aj na kľúč; krabičky vlastníka nič
                if crate::siet_bez_spojenia::sledovat(
                    nastavenie.as_ref().is_some_and(|(_, n)| n.pouzivatel),
                    tv,
                    internet_spusteny,
                ) {
                    use crate::siet_bez_spojenia as sbs;
                    let eth = supis.siet.iter().find(|r| !r.bezdrotove);
                    let linka = supis.siet.iter().any(|r| !r.bezdrotove && r.spojenie == Some(true));
                    let ip = crate::internet::ma_adresu();
                    if let Some(id) = otazka_bez_siete
                        && odpovede_domova
                            .iter()
                            .filter_map(|r| crate::otazka::odpoved_z_riadku(r))
                            .any(|(i, _)| i == id)
                    {
                        tv_domov.otazka(&crate::otazka::riadok_zavri(id));
                        otazka_bez_siete = None;
                        oznam_bez_siete.potvrdeny();
                        hlas_aj_zberacu(&format!(
                            "SIET_BEZ_SPOJENIA oznam id={id} potvrdený (OK) – zavretý (H355)"
                        ));
                    }
                    let a = oznam_bez_siete.krok(sbs::Pozorovanie {
                        teraz_s: start.elapsed().as_secs_f64(),
                        linka,
                        ip,
                        domov_moze,
                    });
                    if let Some(po_s) = a.riadok_po_s {
                        let r = sbs::riadok(
                            po_s,
                            eth.map(|r| r.meno.as_str()),
                            eth.and_then(|r| r.cip.as_deref()),
                            linka,
                            ip,
                        );
                        hlas_aj_zberacu(&r);
                        // na kľúč (MERANIA spúšťacieho disku) najviac raz za štart – mimo hlavnej slučky
                        if !bez_siete_na_kluci {
                            bez_siete_na_kluci = true;
                            std::thread::spawn(move || {
                                if let Err(e) =
                                    crate::aktualizacia::subor_merani_na_karte(sbs::SUBOR_NA_KLUCI, Some(&r))
                                {
                                    hlas(&format!(
                                        "SIET_BEZ_SPOJENIA: zápis na kľúč sa nepodaril: {e} (H355)"
                                    ));
                                }
                            });
                        }
                    }
                    if a.zavri
                        && let Some(id) = otazka_bez_siete.take()
                    {
                        tv_domov.otazka(&crate::otazka::riadok_zavri(id));
                        hlas_aj_zberacu(&format!(
                            "SIET_BEZ_SPOJENIA oznam id={id} zavretý – spojenie je (linka a adresa IP) (H355)"
                        ));
                    }
                    if a.ukaz {
                        oznamov_bez_siete += 1;
                        let id = ID_OZNAMU_BEZ_SIETE + oznamov_bez_siete;
                        if tv_domov.otazka(&crate::otazka::Otazka::nova(id, sbs::DRUH_OZNAMU).riadok()) {
                            otazka_bez_siete = Some(id);
                            hlas_aj_zberacu(&format!(
                                "SIET_BEZ_SPOJENIA oznam id={id} na TV: krabička nemá pripojenie k sieti (H355)"
                            ));
                        } else {
                            oznam_bez_siete.neukazany();
                        }
                    }
                }
                // H364: otázka na hlásenia chýb pri prvom štarte – mimo filmu, nie cez iný panel (poistka horúčavy, bez
                // siete, klon, oprava karty); odpoveď áno/nie uložil Domov na kartu → pamäť súhlasu preč (platí hneď);
                // Späť nič neuloží (otázka príde pri ďalšom štarte)
                {
                    let iny_panel = otazka_horucavy.is_some()
                        || otazka_bez_siete.is_some()
                        || klon.automat.aktivny()
                        || otazka_karty.termin().is_some()
                        // H376, H382: otvorená ponuka vypnutia, prebiehajúci reštart človekom
                        || vypnutie.pyta_sa()
                        || vypnutie.restartuje();
                    let a = otazka_hlaseni.krok(
                        start.elapsed().as_secs_f64(),
                        domov_moze,
                        iny_panel,
                        &odpovede_domova,
                    );
                    for r in &a.dennik {
                        hlas_aj_zberacu(r);
                    }
                    if a.zabudni_suhlas {
                        crate::hlasenia_von::zabudni_suhlas();
                    }
                    if let Some(r) = &a.zavri {
                        tv_domov.otazka(r);
                    }
                    if let Some(r) = &a.ukaz
                        && !tv_domov.otazka(r)
                    {
                        otazka_hlaseni.neukazana();
                    }
                }
                // H359: X96 – 60 s po štarte s popisom gbit čip siete (PHY) na zbernici MDIO neodpovedá (rozhranie sa
                // nedalo zapnúť a nemá pripojený čip) → raz popis 100 Mb/s (x96-100m.conf) a riadený reštart; ani tak
                // nie → späť gbit a už nikdy nič. Nie počas filmu, hybridu, zápisu aktualizácie, nie so sadou H262.
                if pid1 && !skuska {
                    use crate::siet_popis_x96 as spx;
                    let eth = supis.siet.iter().find(|r| !r.bezdrotove);
                    let krok = popis_x96.krok(spx::Pozorovanie {
                        teraz_s: start.elapsed().as_secs_f64(),
                        popis: spx::popis_z_modelu(&model),
                        phy: spx::phy(
                            eth.is_some(),
                            eth.and_then(|r| r.cip.as_deref()),
                            eth.is_some_and(|r| siet_chyby.contains(&r.meno)),
                        ),
                        film: film.bezi()
                            || hybrid.bezi()
                            || tv_domov.prehrava()
                            || crate::aktualizacia::zapisuje_alebo_restartuje(),
                        sada_h262,
                    });
                    match krok {
                        spx::Krok::Koniec(Some(r)) => hlas_aj_zberacu(&r),
                        spx::Krok::Over(popis) => {
                            if let Some(e) = eth {
                                hlas_aj_zberacu(&format!(
                                    "{} popis={} cip_odpoveda=nie rozhranie={} – overujem znova a čítam značku na kľúči \
                                     (H359)",
                                    spx::RIADOK,
                                    popis.text(),
                                    e.meno
                                ));
                                spx::spusti(popis, e.meno.clone(), e.cip.clone());
                            }
                        }
                        spx::Krok::Caka | spx::Krok::Koniec(None) => {}
                    }
                }
                // H322: kontrola karty pri štarte – skutočná oprava FAT (2.–4. oddiel) len po otázke na TV a odpovedi
                // človeka (tá istá brána človeka ako klon – Hýfa nič nepotvrdí); nie počas otázok klonu karty
                for c in crate::kontrola_karty::vezmi_cakajuce() {
                    otazka_karty.pridaj(c);
                }
                for x in otazka_karty.krok(
                    Instant::now(),
                    domov_moze && !klon.automat.aktivny(),
                    &odpovede_domova,
                    klon.brana.od_cloveka(Instant::now()),
                ) {
                    match x {
                        crate::kontrola_karty::Vystup::Domovu(r) => {
                            tv_domov.otazka(&r);
                        }
                        crate::kontrola_karty::Vystup::Dennik(r) => hlas_aj_zberacu(&r),
                        crate::kontrola_karty::Vystup::Oprav(oddiel) => {
                            let _ =
                                std::thread::Builder::new().name("oprava-karty".into()).spawn(move || {
                                    hlas_aj_zberacu(&crate::kontrola_karty::oprav_potvrdeny(&oddiel));
                                });
                        }
                    }
                }
                // H453: Stav krabičky → Skontrolovať teraz – tá istá cesta ako automatická kontrola (H350)
                if let Some(r) =
                    crate::aktualizacia_pouzivatel::rucna::krok(tv_domov.vezmi_kontrolu_aktualizacie())
                {
                    tv_domov.vysledok_aktualizacie(&r);
                }
                // H327: žiadosť z Nastavení – jediná cesta ku kópii na disk, na ktorom sú údaje (sama sa ponúkne len
                // pri úplne prázdnom disku); počas filmu, hybridu, sťahovania a reštartu sa zahodí
                let mut vystupy_klonu = Vec::new();
                if tv_domov.vezmi_klon_ziadost() {
                    if domov_moze {
                        vystupy_klonu = klon.z_nastaveni();
                    } else {
                        hlas_aj_zberacu(
                            "KLON žiadosť z Nastavení zahodená – Domov teraz nemôže ukázať otázku",
                        );
                    }
                }
                // H376, H382: vypnutie krabičky – jedna ponuka po tlačidle napájania (aj počas filmu: najprv kláves
                // Domov) alebo z Nastavení: Vypnúť (pohotovosť) · Reštartovať · Vypnúť obraz · Späť; voľby platia len od
                // človeka (brána H318); panely počas reštartu; nie počas hybridu (vstupy má aplikácia) ani skúšobného
                // filmu správcu
                {
                    let teraz = Instant::now();
                    let moze = tv && domov && tv_domov.bezi() && !film.bezi() && !hybrid.bezi();
                    vypnutie.tv_ukazuje(cec.as_ref().is_some_and(|c| c.aktivny));
                    let mut v = Vec::new();
                    if let Some(obraz_zapnuty) = napajanie_stlacene.take() {
                        v.extend(vypnutie.tlacidlo_napajania(
                            obraz_zapnuty,
                            moze,
                            tv_domov.prehrava(),
                            teraz,
                        ));
                    }
                    if let Some(odkial) = tv_domov.vezmi_vypnut_krabicku() {
                        v.extend(vypnutie.ziadost_domova(odkial, moze, teraz));
                    }
                    v.extend(vypnutie.odpovede(&odpovede_domova, klon.brana.od_cloveka(teraz), teraz));
                    v.extend(vypnutie.krok(crate::vypnutie::faza(), teraz));
                    // H405: po pohotovosti alebo „len obraz“ čierna skrinka hneď (po spracovaní – riadky POHOTOVOST
                    // a VYPNUTIE už budú v nej); človek po vypnutí často vytiahne zdroj (X96 24. 12.)
                    let skrinka_hned = v.iter().any(crate::vypnutie::Vystup::zapisat_skrinku);
                    let mut i = 0;
                    while i < v.len() {
                        match v[i].clone() {
                            crate::vypnutie::Vystup::Domovu(r) => {
                                tv_domov.otazka(&r);
                            }
                            crate::vypnutie::Vystup::Dennik(r) => hlas_aj_zberacu(&r),
                            crate::vypnutie::Vystup::KlavesDomov => tv_domov.klaves(KLAVES_DOMOV),
                            // ako Domov → Vypnúť (A8): vypnutý obraz do nového stlačenia, televízor podľa `cec=`
                            crate::vypnutie::Vystup::VypniObraz => {
                                vypnute_z_domova = Some(Instant::now());
                                hlas(&format!(
                                    "TV (H382): Vypnúť obraz – {}",
                                    crate::tv_obrazovka::popis_vypnutia(cec.as_ref().map(|c| c.rezim))
                                ));
                            }
                            // pohotovosť: film stop (ak medzitým začal), televízor do pohotovosti – len pri `cec=`
                            // Všetko a keď neukazuje iný vstup (krabička nevypína televízor, na ktorom sa pozerá
                            // anténa); obraz vypne krok obrazu (`v_pohotovosti`)
                            crate::vypnutie::Vystup::Pohotovost => {
                                if tv_domov.prehrava() {
                                    tv_domov.klaves(KLAVES_DOMOV);
                                }
                                vypnute_z_domova = None;
                                let tv_stav = match cec.as_mut() {
                                    Some(c)
                                        if c.rezim == crate::cec::Rezim::Vsetko && !iny_vstup.aktivny() =>
                                    {
                                        c.uspi_tv_hned();
                                        "do pohotovosti (CEC <Standby> 0x36)"
                                    }
                                    Some(c) if c.rezim == crate::cec::Rezim::Vsetko => {
                                        "nechaný – ukazuje iný vstup"
                                    }
                                    Some(_) => "nechaný (cec=zapni)",
                                    None => "bez CEC",
                                };
                                hlas_aj_zberacu(&format!("POHOTOVOST televízor {tv_stav} (H382)"));
                            }
                            crate::vypnutie::Vystup::Restart => {
                                if !crate::aktualizacia::restart_pouzivatelom() {
                                    v.extend(vypnutie.nezacalo());
                                }
                            }
                        }
                        i += 1;
                    }
                    if skrinka_hned {
                        crate::cierna_skrinka::zapis_pri_vypnuti();
                    }
                    // počas reštartu je krabička v činnosti – obraz nezhasne, meranie ani Hýfa nezačnú; v pohotovosti
                    // Hýfa ustúpi (nič nespúšťa), kým krabičku človek neprebudí
                    if vypnutie.restartuje() {
                        posledna_aktivita = Instant::now();
                    }
                    if vypnutie.restartuje() || vypnutie.v_pohotovosti() {
                        hyfa.clovek(Instant::now());
                    }
                }
                vystupy_klonu.extend(klon.krok(domov_moze, odpovede_domova));
                for x in vystupy_klonu {
                    match x {
                        crate::klon::Vystup::Domovu(r) => {
                            tv_domov.otazka(&r);
                        }
                        crate::klon::Vystup::Dennik(r) => hlas_aj_zberacu(&r),
                        crate::klon::Vystup::Prikaz(_) => {}
                    }
                }
                crate::aktualizacia::klon_bezi(klon.automat.aktivny());
                if let Some(r) = stopky.bod("domov_otazky_klon_vypnutie", hore_ms()) {
                    hlas(&r);
                }
                if klon.automat.aktivny() {
                    posledna_aktivita = Instant::now();
                    hyfa.clovek(Instant::now());
                }
                // H301, H308: Hýfa – stav a riadky Domova jej, jej klávesy Domovu cez bránu (človek, núdza tepla, okno
                // domácnosti 17:00–23:00, čakajúca aktualizácia) presne ako tlačidlo ovládača TV (CEC); jej riadky
                // zberaču, pri výpadku zberača do odkladu (po návrate odídu s časom vzniku)
                {
                    // H334: účinný režim – karta (`hyfa=nie` má prednosť), diaľka (pokyn zberača), obraz
                    let karta_hyfa = nastavenie.as_ref().and_then(|(_, n)| n.robot);
                    let n_hyfy = crate::hyfa::nastavenie();
                    crate::hyfa::KRABICKA_TV.store(tv, std::sync::atomic::Ordering::Relaxed);
                    let obraz = straz_obrazu.krok(Instant::now(), domov);
                    // H340: obraz u používateľa – Hýfa len sleduje (bez zberača, bez pokynu)
                    let rezim_hyfy = if nastavenie.as_ref().is_some_and(|(_, n)| n.pouzivatel) {
                        crate::hyfa::ucinny_rezim_pouzivatela(karta_hyfa, tv)
                    } else {
                        crate::hyfa::ucinny_rezim(karta_hyfa, n_hyfy.dialka, tv, obraz)
                    };
                    let riadok_rezimu = zmena_rezimu.krok(rezim_hyfy, karta_hyfa, n_hyfy.dialka, obraz);
                    if riadok_rezimu.is_some() {
                        // nový režim – zberač sa dozvie hneď (plná Hýfa do poradia koordinácie)
                        crate::domov_zberaca::pytaj_sa_hned_na_hyfu();
                    }
                    let rezim_hyfy = rezim_hyfy.0;
                    // H334b: na kartu sa dopíše `domov=ano` (TV krabička mimo servera zberača) a `hyfa=ano`, keď ju
                    // zberač domácnosti zapol na diaľku – riadok `NASTAVENIE_KARTY` pri každom pokuse
                    {
                        use sklenik_korene::hyfa::RezimHyfy as R;
                        let server =
                            nastavenie.as_ref().is_some_and(|(_, n)| crate::server_zberaca::je_server(n));
                        let chce_domov = tv && !server && nastavenie.is_some();
                        let chce_hyfu = chce_domov
                            && karta_hyfa.is_none()
                            && matches!(n_hyfy.dialka, Some(R::Plna | R::Sledovanie));
                        let film_teraz = tv_domov.prehrava() || film.bezi();
                        if let Some(r) = jednotne.krok(Instant::now(), film_teraz, chce_domov, chce_hyfu) {
                            hlas_aj_zberacu(&r);
                        }
                    }
                    crate::hyfa::REZIM
                        .store(crate::hyfa::rezim_do_cisla(rezim_hyfy), std::sync::atomic::Ordering::Relaxed);
                    let plna_hyfa = rezim_hyfy == sklenik_korene::hyfa::RezimHyfy::Plna;
                    let zapnuty = rezim_hyfy != sklenik_korene::hyfa::RezimHyfy::Vypnuta;
                    tv_domov.pre_robota(zapnuty);
                    let unix = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_secs() as i64);
                    let miestne = (unix
                        >= (crate::aktualizacia::cas() as i64).max(crate::nocny_pokus::NAJSKORSI_CAS_S))
                    .then(|| unix + orchidea_lokalizacia::kalendar::posun_miestneho_casu(unix));
                    let s = crate::hyfa::StavKlica {
                        domov_bezi: tv_domov.domov_pre_robota(),
                        film: tv_domov.prehrava(),
                        obraz_zapnuty: tv_domov.obraz_zapnuty() && !tv_spi,
                        nudza: regulator.nudza(),
                        teplota,
                        miestne_s: miestne,
                        // H334: aj ponúknutá verzia – skúšobné filmy Hýfy nesmú aktualizáciu odkladať donekonečna
                        aktualizacia: crate::aktualizacia::nova_verzia_caka(),
                        gigabit: gigabit_filmu,
                        sledovanie: rezim_hyfy == sklenik_korene::hyfa::RezimHyfy::Sledovanie,
                        // H338: prvé párovanie verejných zoznamov S3 (značka vlákna S3 v RAM) má prednosť
                        s3_priprava: crate::s3_krajiny::priprava_s3(),
                    };
                    let mut k = hyfa.krok(Instant::now(), zapnuty, &s, &n_hyfy, tv_domov.vezmi_pre_robota());
                    if let Some(r) = riadok_rezimu {
                        k.riadky.insert(0, r);
                    }
                    // H317: tepelná rezerva a odomykanie zdrojov (štít; v tieni, kým nie je `hyfa_odomykanie=ano`);
                    // H334: odomyká len plná Hýfa – sledovanie len zapisuje (tieň)
                    let odomykanie = crate::hyfa_teplo::NastavenieOdomykania {
                        riadi: plna_hyfa
                            && nastavenie.as_ref().and_then(|(_, n)| n.hyfa_odomykanie) == Some(true),
                        ciel: regulator.profil().ciel,
                    };
                    if zapnuty && !hyfa_zaklad_nacitany {
                        hyfa_zaklad_nacitany = true;
                        // H396: vo vlákne (pri štarte tu hlavná slučka stála 5 s – `kontrola_karty::zamkni_zapis`);
                        // keď sa vlákno nespustí, prečíta sa tu ako doteraz
                        let (tx, rx) = std::sync::mpsc::channel();
                        let vlakno =
                            std::thread::Builder::new().name("hyfa-zaklad".into()).spawn(move || {
                                let t = crate::aktualizacia::znacka_na_karte(SUBOR_CHLADENIA_HYFY, None)
                                    .ok()
                                    .flatten();
                                let _ = tx.send(t);
                            });
                        if vlakno.is_ok() {
                            hyfa_zaklad_z_karty = Some(rx);
                        } else if let Ok(Some(t)) =
                            crate::aktualizacia::znacka_na_karte(SUBOR_CHLADENIA_HYFY, None)
                        {
                            let n = hyfa_teplo.nacitaj_zaklad(&t);
                            k.riadky.push(format!("HYFA chladenie udalost=zaklad_z_karty zataze={n} (H317)"));
                        }
                    }
                    if let Some(rx) = hyfa_zaklad_z_karty.as_ref() {
                        match rx.try_recv() {
                            Ok(t) => {
                                hyfa_zaklad_z_karty = None;
                                if let Some(t) = t {
                                    let n = hyfa_teplo.nacitaj_zaklad(&t);
                                    k.riadky.push(format!(
                                        "HYFA chladenie udalost=zaklad_z_karty zataze={n} (H317)"
                                    ));
                                }
                            }
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => hyfa_zaklad_z_karty = None,
                            Err(std::sync::mpsc::TryRecvError::Empty) => {}
                        }
                    }
                    if zapnuty {
                        let zataz = if s.film {
                            crate::hyfa_teplo::Zataz::Film
                        } else if s.obraz_zapnuty {
                            crate::hyfa_teplo::Zataz::Pokoj
                        } else {
                            crate::hyfa_teplo::Zataz::Vypnuty
                        };
                        let v = crate::hyfa_teplo::VstupTepla {
                            teplota,
                            zataz,
                            okolie: okolie.stav().okolie,
                            nudza: s.nudza,
                        };
                        let riadky_tepla =
                            hyfa_teplo.krok(start_hyfa_teplo.elapsed().as_secs_f64(), &v, &odomykanie);
                        // nový alebo upravený základ chladenia na kartu (najviac raz za τ na záťaž), vo vlákne
                        if riadky_tepla.iter().any(|r| r.starts_with("HYFA chladenie udalost=")) {
                            let t = hyfa_teplo.zaklad_do_textu();
                            let _ =
                                std::thread::Builder::new().name("hyfa-chladenie".into()).spawn(move || {
                                    let _ =
                                        crate::aktualizacia::znacka_na_karte(SUBOR_CHLADENIA_HYFY, Some(&t));
                                });
                        }
                        k.riadky.extend(riadky_tepla);
                        hyfa_odomknute = hyfa_teplo.povolene(&odomykanie);
                        // H317: denný súhrn zdravia (teplota, pády, sieť, úložisko, verzie)
                        hyfa_zdravie.riadky(&k.riadky);
                        let (ok_z, chyba_z) = crate::zber::spojenie();
                        let v = crate::hyfa_zdravie::Vzorka {
                            dt_s: hyfa_zdravie_krok.elapsed().as_secs_f64(),
                            teplota,
                            ciel: odomykanie.ciel,
                            zberac: ok_z.is_some() && chyba_z.is_none(),
                            miestne_s: miestne,
                            rezerva: hyfa_teplo.rezerva(odomykanie.ciel),
                            stupen: hyfa_teplo.stupen(),
                        };
                        hyfa_zdravie_krok = Instant::now();
                        if let Some(r) = hyfa_zdravie.krok(
                            &v,
                            crate::aktualizacia::verzia(),
                            &verzia_jadra,
                            crate::hyfa_zdravie::ulozisko().as_deref(),
                        ) {
                            k.riadky.push(r);
                        }
                    } else {
                        hyfa_odomknute = crate::hyfa_teplo::Povolene::default();
                    }
                    // H317: servis aktualizácií – aj keď Domov ešte nebeží (posudok skúšanej verzie)
                    {
                        hyfa_pady +=
                            k.riadky.iter().filter(|r| r.starts_with("HYFA stav_hyfy udalost=pad")).count()
                                as u32;
                        // H334: servis aktualizácií, záloha a oprava dátovej časti len pri plnej Hýfe (sledovanie
                        // nič nemení)
                        let zapnuta = plna_hyfa;
                        let disk_io = crate::aktualizacia::spustaci_disk().unwrap_or_default();
                        let vs = crate::hyfa_aktualizacia::VstupServisu {
                            dt_s: s_servis_krok.elapsed().as_secs_f64(),
                            zapnuta,
                            na_skuske: crate::aktualizacia::na_skuske_nepotvrdena(),
                            pripravena: crate::aktualizacia::pripravena_caka(),
                            teplota,
                            ciel: odomykanie.ciel,
                            nudza: s.nudza,
                            film: s.film,
                            v_okne_domacnosti: s.miestne_s.is_some_and(|m| {
                                crate::hyfa::v_okne(
                                    (m.rem_euclid(86_400) / 60) as u32,
                                    crate::hyfa::nastavenie().domacnost,
                                )
                            }),
                            domov_ocakavany: domov,
                            domov_bezi: s.domov_bezi,
                            pady_hyfy: hyfa_pady,
                            chyby_io: if zapnuta && !disk_io.is_empty() {
                                hyfa_chyby_io.pocet(&disk_io)
                            } else {
                                0
                            },
                        };
                        let dt_servis = vs.dt_s;
                        s_servis_krok = Instant::now();
                        // H317: záloha nastavení a kontrola dátovej časti v chladnom čase (len `hyfa=ano`)
                        if zapnuta {
                            let chladne =
                                crate::hyfa_aktualizacia::ServisAktualizacii::prekazka(&vs).is_none();
                            k.riadky.extend(hyfa_udrzba.krok(
                                dt_servis,
                                start_hyfa_teplo.elapsed().as_secs_f64(),
                                chladne,
                                nastavenie.as_ref().and_then(|(_, n)| n.hyfa_oprava) == Some(true),
                                crate::aktualizacia::spustaci_disk(),
                                hlas_aj_zberacu,
                            ));
                        }
                        for o in hyfa_servis.krok(&vs) {
                            match o {
                                crate::hyfa_aktualizacia::Vystup::Odklad(b) => {
                                    crate::aktualizacia::hyfa_odklad(b)
                                }
                                crate::hyfa_aktualizacia::Vystup::Posudok(p, d) => {
                                    crate::aktualizacia::hyfa_posudok(p, &d)
                                }
                                crate::hyfa_aktualizacia::Vystup::Riadok(r) => k.riadky.push(r),
                            }
                        }
                    }
                    for kod in k.cec {
                        // H318: kláves robota – brána potvrdení klonu ho nepustí
                        klon.brana.robot(Instant::now());
                        tv_domov.tlacidlo_cec(kod);
                        // ako tlačidlo Domov ovládača TV aj pre poistku Domova (H43)
                        tv_domov.tlacidlo_poistky(crate::ovladac::z_cec(kod), false);
                        // kláves robota je činnosť pre obraz (nezhasne pod ním) – nie pre bránu človeka; H382:
                        // z pohotovosti krabičku neprebudí (len človek alebo televízor)
                        posledna_aktivita = Instant::now();
                        posledne_stlacenie = Some(Instant::now());
                        tv_spi = false;
                    }
                    let (ok, chyba) = crate::zber::spojenie();
                    let zberac = ok.is_some() && chyba.is_none();
                    let mut odklad = crate::posledna_sanca::zamkni(&crate::hyfa::ODKLAD);
                    for r in k.riadky {
                        if zberac && odklad.je_prazdny() {
                            hlas_aj_zberacu(&r);
                        } else {
                            hlas(&r);
                            let cas = miestne.map_or("-".into(), |m| {
                                let d = m.rem_euclid(86_400);
                                format!("{:02}:{:02}:{:02}", d / 3600, d / 60 % 60, d % 60)
                            });
                            odklad.pridaj(&r, &cas);
                        }
                    }
                    if zberac && zapnuty {
                        crate::hyfa::odklad_z_karty(hlas);
                    }
                    if zberac && !odklad.je_prazdny() {
                        for r in odklad.vyber(crate::hyfa::ODOSLAT_ZA_KROK) {
                            crate::zber::hlasenie(&r);
                        }
                    }
                }
                if let Some(r) = stopky.bod("hyfa", hore_ms()) {
                    hlas(&r);
                }
                // H328: posudok zdravia skúšanej verzie – potvrdí sa, len keď krabička naozaj funguje (hlavná slučka
                // beží, Domov beží a má obraz); nezdravá sa vráti na predošlú potvrdenú verziu
                // Domov sa vyžaduje, len keď pred aktualizáciou preukázateľne bežal a televízor je pripojený – inak by
                // krabička bez obrazovky alebo s vypnutým televízorom vracala každú verziu
                if tv_domov.domov_pre_robota() {
                    domov_bezi_od.get_or_insert_with(Instant::now);
                } else {
                    domov_bezi_od = None;
                }
                crate::aktualizacia::domov_stabilny(
                    domov_bezi_od.is_some_and(|t| {
                        t.elapsed().as_secs_f64() >= crate::zdravie_verzie::DOMOV_STABILNE_S
                    }),
                );
                if crate::aktualizacia::zdravie_sa_posudzuje() {
                    let v = crate::zdravie_verzie::Vstup {
                        dt_s: zdravie_verzie_krok.elapsed().as_secs_f64(),
                        domov_ocakavany: tv
                            && domov
                            && crate::aktualizacia::domov_bezal_pred()
                            && hdmi_zapojene(),
                        domov_smie: smie_tv,
                        domov_bezi: tv_domov.domov_pre_robota(),
                        pady_domova: tv_domov.pady_domova(),
                        paniky: crate::posledna_sanca::pocet(),
                    };
                    if let Some(p) = zdravie_verzie.krok(&v) {
                        crate::aktualizacia::zdravie_posudok(p);
                    }
                }
                zdravie_verzie_krok = Instant::now();
                // A8 (4. 12. 2026): film v Domove je činnosť – obraz ani televízor nezhasnú uprostred filmu
                if tv_domov.prehrava() {
                    posledna_aktivita = Instant::now();
                }
                // A (6. 12. 2026): kým človek používa Domov, reštart do novej verzie počká. H51: podľa toho, či je
                // Domov obrazovkou krabičky (`domov=ano` na TV), nie či jeho proces práve beží – počas obnovy
                // poistkou (2 s), po páde (10 s) a pri odovzdaní hybridu proces nebeží, človek však pri TV je
                // (05 RPi 400, 6. 12. 16:39:50: obnova Domova → reštart do 52af06a 88 s po poslednom klávese)
                crate::aktualizacia::pouzivatel_aktivny(crate::aktualizacia::je_pouzivatel_aktivny(
                    tv && domov,
                    tv_domov.prehrava(),
                    posledna_aktivita.elapsed(),
                ));
                // H350: obraz u používateľa – kanál sťahuje mimo filmu a tepla, reštart do novej verzie len keď sa
                // nepozerá (TV v pohotovosti alebo vypnutý obraz, noc 3–5 h); krabičiek vlastníka sa to netýka
                crate::aktualizacia_pouzivatel::stav(crate::aktualizacia_pouzivatel::Stav {
                    film: tv_domov.prehrava() || film.bezi() || hybrid.bezi(),
                    obraz_vypnuty: tv_spi || stav_obrazu_tv == Some(StavObrazu::Vypnuty),
                    necinnost: posledna_aktivita.elapsed(),
                    miestne_s: crate::aktualizacia_pouzivatel::miestny_cas(),
                    teplota,
                });
                // A8 (4. 12. 2026): Vypnúť na Domove – v ďalšom kroku ako nečinnosť (vyššie: vypnutý obraz, CEC)
                // H196 D3, H198 N1: opustený prehrávač v stave D drží obrazovku a dekodér – rozhoduje správca (aj keď
                // Domov medzitým skončil)
                if let Some(d) =
                    tv_domov.restart_po_opusteni(Instant::now(), crate::tv_obrazovka::proces_zije)
                {
                    crate::aktualizacia::riadeny_restart(&d);
                }
                // H287: predchladenie – detail filmu a odložená práca z Domova
                for u in tv_domov.vezmi_predchladenie() {
                    predchladenie.udalost(u, Instant::now());
                }
                if tv_domov.vezmi_vypnut() {
                    vypnute_z_domova = Some(Instant::now());
                    let t = format!(
                        "TV (A8): {}",
                        crate::tv_obrazovka::popis_vypnutia(cec.as_ref().map(|c| c.rezim))
                    );
                    hlas(&t);
                    crate::zber::hlasenie(&t);
                    // H405: Domov → Vypnúť – čierna skrinka hneď (24. 12.: po Vypnúť a vytiahnutí zdroja ostalo v nej
                    // len prvých 6 s)
                    crate::cierna_skrinka::zapis_pri_vypnuti();
                }
                // H37: dlaždica aplikácie hybridu na Domove – Domov skončil, hybrid sa spustí v kroku nižšie (R410);
                // po jeho konci je hybrid znova „hotovo“ a Domov sa spustí sám
                if let Some(jazyk) = tv_domov.vezmi_hybrid() {
                    hybrid.spusti_z_domova(&jazyk);
                }
                match krok {
                    crate::prehravac::Krok::UvolniObrazovku => {
                        // H378: obrazovka štartu ostane na televízore, kým Domov neukáže svoj obraz (CLOSEFB) – Domov
                        // ju dostane (premenná prostredia) a ukáže ako prvú; inak čierna ako doteraz
                        let na_tv =
                            zobrazeny_start.take().filter(|_| displej.as_ref().is_some_and(|d| d.je_kms()));
                        let ostava = match (displej.take(), na_tv) {
                            (Some(d), Some(_)) => d.zatvor_s_obrazom(),
                            (d, _) => {
                                drop(d);
                                false
                            }
                        };
                        // pás priebehu s fázou „domov_spusteny“ (zapísaná vyššie v tomto kroku)
                        let hotovych = fazy_startu.hotovych();
                        crate::tv_obrazovka::obraz_startu_pre_domov(na_tv.filter(|_| ostava).map(
                            |(text, _, _)| {
                                crate::start_obraz::premenna_startu(
                                    text,
                                    hotovych,
                                    nastavenie.as_ref().and_then(|(_, n)| n.jazyk.as_deref()),
                                )
                            },
                        ));
                        obraz_teraz = None;
                    }
                    crate::prehravac::Krok::ObnovObrazovku => {
                        // H378: v režime používateľa (obrazovka štartu medzi pádom a novým štartom Domova) obrázok do
                        // buffra pred ukázaním
                        let jazyk = nastavenie.as_ref().and_then(|(_, n)| n.jazyk.clone());
                        let hotovych = fazy_startu.hotovych();
                        let obraz = |w: usize, h: usize| {
                            crate::start_obraz::nakresli(
                                w,
                                h,
                                crate::start_obraz::vyber_textu(
                                    crate::start_obraz::prvy_start(),
                                    start.elapsed(),
                                ),
                                jazyk.as_deref(),
                                hotovych,
                                crate::start_obraz::FAZY.len(),
                                0,
                            )
                        };
                        let pouzivatel = pid1 && nastavenie.as_ref().is_some_and(|(_, n)| n.pouzivatel);
                        displej = otvor_displej_s(
                            tv,
                            ciel_obrazu(&nastavenie),
                            ostry_obraz(&nastavenie),
                            pouzivatel.then_some(&obraz as ObrazPredUkazanim),
                        );
                        obraz_teraz =
                            displej.as_ref().filter(|d| d.je_kms()).map(|_| ciel_obrazu(&nastavenie));
                        prekreslit = true;
                    }
                    crate::prehravac::Krok::Nic => {}
                }
            }
            // H336: na krabičke s Domovom sa HYBRID.TXT pri štarte nespúšťa sám (predbehol Domov a posudok zdravia
            // vrátil dobrú verziu – 05, 20. 12.); hybrid ide len z dlaždice na Domove
            if nastavenie.as_ref().and_then(|(_, n)| n.domov) == Some(true)
                && hybrid.bez_automatickeho_startu()
            {
                hlas(
                    "hybrid: krabička má Domov – HYBRID.TXT sa sám nespúšťa, aplikácia ide z dlaždice na Domove (H336)",
                );
            }
            // H67: na krabičke s Domovom hybrid nečaká na meranie (dlaždica na Domove hneď) – len nie počas merania
            // pri nečinnosti
            let smie = if odlozene { smie_bez_merania && !odklad.bezi() && !drzi_pokus } else { smie_zaklad }
                && !film.bezi()
                && !tv_domov.bezi();
            let (krok, hlasenia) = hybrid.krok(smie, nastavenie.as_ref().map(|(c, _)| c.as_str()));
            // vstupy počas hybridu číta aplikácia, nie KLÍČ – krabička je v činnosti (inak by zhasínanie po
            // nečinnosti vypínalo obraz cez CEC alebo celú krabičku uprostred filmu)
            if hybrid.bezi() || krok == crate::hybrid::Krok::ObnovObrazovku {
                posledna_aktivita = Instant::now();
            }
            for (t, na_obrazovku) in hlasenia {
                hlas(&t);
                if na_obrazovku {
                    kmsg.zoznam.push(t);
                    prekreslit = true;
                }
            }
            match krok {
                crate::hybrid::Krok::UvolniObrazovku => {
                    // DRM master preberie Weston – vlastníkom obrazu je len prvý otvárajúci
                    drop(displej.take());
                    obraz_teraz = None;
                    // dátový obraz môže byť na USB kľúči – do konca behu nespí (R159: zápis do spiaceho kľúča zlyhal)
                    if !usb_spanok_zakazany {
                        usb_spanok_zakazany = true;
                        usb_spanok_od = None;
                        usb_nastavene = chlad::nastav_spanok_usb(Path::new("/"), false, USB_SPANOK_MS);
                        usb_kluc_bdie = None;
                    }
                    // klávesnica, myš a ovládač USB nespia do konca hybridu (R191 – uspanie HID by ich odpojilo)
                    usb_strom_hybrid = true;
                    usb_strom = chlad::nastav_spanok_usb_stromu(Path::new("/"), false);
                    hlas("hybrid: zariadenia USB (klávesnica, myš) bdia do konca hybridu (R191)");
                    // sieť naplno – zmena rýchlosti počas prehrávania by prerušila linku na 1–3 s
                    for r in supis.siet.iter().filter(|r| tv && !r.bezdrotove && r.spojenie == Some(true)) {
                        // H300: čip siete bez EEE ostáva na 100 Mb/s
                        let mbs = if !siet_uspora(&nastavenie) {
                            strop_linky(&nastavenie, r.cip.as_deref())
                        } else if siet_bez_gigabitu {
                            100
                        } else {
                            1000
                        };
                        let _ = sys::ethernet_rychlost(&r.meno, mbs);
                    }
                }
                crate::hybrid::Krok::ObnovObrazovku => {
                    usb_strom_hybrid = false;
                    if tv
                        && periferie_teraz == Some(true)
                        && novinka(&nastavenie, "usb_strom")
                        && usb_strom_po_starte
                    {
                        usb_strom = chlad::nastav_spanok_usb_stromu(Path::new("/"), true);
                    }
                    displej = otvor_displej(tv, ciel_obrazu(&nastavenie), ostry_obraz(&nastavenie));
                    obraz_teraz = displej.as_ref().filter(|d| d.je_kms()).map(|_| ciel_obrazu(&nastavenie));
                    alr = SietPodlaPotreby::nova();
                    alr_vzorka = None;
                    prekreslit = true;
                }
                crate::hybrid::Krok::Nic => {}
            }
        }
        // H396: koniec úseku (predtým `domov_hybrid_hyfa` – celý úsek od CEC po hybrid)
        if let Some(r) = stopky.bod("zdravie_hybrid", hore_ms()) {
            hlas(&r);
        }
        let merania_teraz = merania.as_mut().filter(|_| !vypnute);
        if let Some(m) = merania_teraz {
            if let Some(sprava) = m.dokonci() {
                // H187 (O1): záznam, ktorý sa nedá zapísať (stratený kľúč), sa skúša každú minútu – zberaču raz za
                // 10 min s počtom opakovaní, inak len do denníka
                if sprava.contains("nepodarilo") {
                    hlas_zberacu_raz_za_okno(&format!("samomeranie: {sprava}"), &mut zapis_zberacu);
                } else {
                    hlas(&format!("samomeranie: {sprava}"));
                }
                // R159: zápis zlyhal pri spiacom USB kľúči – kľúč sa po prebudení možno nespamätal; do konca
                // behu už nespí (overiť a ustúpiť, nie riskovať merania)
                if sprava.contains("nepodarilo") && periferie_teraz == Some(true) && !usb_spanok_zakazany {
                    usb_spanok_zakazany = true;
                    usb_spanok_od = None;
                    usb_nastavene = chlad::nastav_spanok_usb(Path::new("/"), false, USB_SPANOK_MS);
                    // H187 (O1): aj zberaču (raz za štart – potom už úložisko nespí); D2 (H189): ak spúšťací kľúč bdel
                    // (O2), príčina nie je jeho uspanie – text to povie a riadok „bdie (spúšťací kľúč …)“ ostáva
                    hlas_aj_zberacu(&crate::usb_kluc::riadok_zapis_zlyhal(usb_kluc_bdie.as_deref()));
                }
            }
            let up = uptime().unwrap_or(0.0);
            // R233: monitor ešte nie je zapojený/zapnutý (výstup HDMI je, vlastný ovládač obrazu ešte nie) –
            // počkať najviac 3 min, aby sa namiesto 30-min samomerania urobil tepelný pokus (RPi 3 B+ v kove
            // 26. 11.: monitor sa ozval v 53. s, pokus sa už nespustil)
            let cakat_na_obraz = tv
                && up < 180.0
                && nastavenie
                    .as_ref()
                    .and_then(|(_, n)| n.pokus)
                    .unwrap_or(TEPELNY_POKUS_KARTY && !pokus_hotovy_tu)
                && !displej.as_ref().is_some_and(|d| d.je_kms())
                && !vystupy_hdmi().is_empty();
            // H67: pri odklade samomeranie až pri nečinnosti (strop 3 min od jej začiatku, nie od štartu); tepelný
            // pokus počká, kým Domov odovzdá obrazovku KLÍČU (najviac 30 s – potom rýchla skúška); H173 (S4): kým je na
            // TV šetrič, Domov obrazovku neodovzdá – pokus čaká ďalej a po konci šetriča má Domov znova 30 s (inak by
            // namiesto pokusu bežala rýchla skúška so šetričom)
            let od_merania = odklad.od_zaciatku(Instant::now()).map_or(up, |d| d.as_secs_f64());
            let po_setrici = setric_naposledy.map_or(f64::MAX, |t| t.elapsed().as_secs_f64());
            let cakat_na_obrazovku_pokusu = odklad.odlozene()
                && pokus_chce
                && !pokus
                && !displej.as_ref().is_some_and(|d| d.je_kms())
                && od_merania.min(po_setrici) < 30.0;
            if odklad.smie_merat()
                && !cakat_na_obraz
                && !cakat_na_obrazovku_pokusu
                && ((!pamat_bezi && !meranie_bezi && (skuska || up >= 10.0)) || od_merania >= 180.0)
                && m.zacni(up as u64)
            {
                // R252: minúty záznamov podľa skutočného riadenia (rýchla skúška 0. a 3., pokus 0., 5., 10., 30.)
                let minuty: Vec<String> = m.milniky().iter().map(|x| format!("{x}.")).collect();
                let posledna = minuty.len().saturating_sub(1);
                let zoznam = match minuty.len() {
                    0 => String::from("–"),
                    1 => minuty[0].clone(),
                    _ => format!("{} a {}", minuty[..posledna].join(", "), minuty[posledna]),
                };
                hlas(&format!(
                    "samomeranie: začiatok – záznamy v {zoznam} minúte, krivka teploty každých 30 s"
                ));
                let u = regulator.uroven();
                m.bod(teplota, u.vykon, u.takt_khz / 1000, vytazenie_teraz, okolie.stav().okolie);
            }
        }
        let stav_merania = merania.as_ref().filter(|_| !vypnute).map(|m| m.stav());
        let stav_okolia = okolie.stav();
        // riadok Okolie sa prekreslí len pri zmene toho, čo ukazuje (celé stupne, prostredie, úspora)
        let kluc_okolia = (
            stav_okolia.okolie.map(|o| o.round() as i64),
            stav_okolia.prostredie.slovo(),
            stav_okolia.studeny_start,
            stav_okolia.samohrev.map(|x| x.round() as i64),
            stav_okolia.tau_s.map(|t| (t / 60.0).round() as i64),
            uspora,
        );
        // R253: kábel zapojený, čip siete spí (R191) – obrazovka nepíše „bez kábla“
        let mut siet_spi: Vec<String> = kable
            .iter()
            .filter(|(m, k)| k.riadeny() && kabel_zapojeny.get(*m) == Some(&true))
            .map(|(m, _)| m.clone())
            .collect();
        siet_spi.sort();
        let ine = (
            eee.stav(),
            kmsg.posledne(2),
            pamat_vysledok,
            siet_chyby.clone(),
            stav_merania,
            kluc_okolia,
            siet_spi,
        );
        let nove_ine = zobrazene_ine.as_ref() != Some(&ine);
        let bezi_s = uptime().unwrap_or(0.0) as u64;
        let novy_cas = Some(bezi_s) != zobrazeny_cas;
        let n = nastavenie.as_ref().map(|(_, n)| n);
        let jazyk = Jazyk::z_kodu(n.and_then(|n| n.jazyk.as_deref()));
        let nove_chlad = zobrazeny_chlad != chlad_stav;
        let vsetko = zobrazene != Some(stav)
            || zmena_periferii
            || nove_meranie
            || nove_ine
            || nove_chlad
            || prekreslit;
        let postav_stav = || Stav {
            model: &model,
            meno: n.and_then(|n| n.meno.as_deref()),
            teplota,
            ciel: profil.ciel,
            strop: profil.strop,
            vykon: regulator.uroven().vykon,
            podpatie: supis.podpatie,
            podpatie_bolo,
            supis: &supis,
            pripravene_s: pripravene,
            server_zberaca: n.is_some_and(crate::server_zberaca::je_server),
            verzia: crate::VERZIA,
            bezi_s,
            meranie_karty: &meranie_karty,
            merana_karta: &merana_karta,
            poda: &poda,
            zram_mb,
            strazny_casovac: strazny.is_some(),
            eee: ine.0,
            hlasenia: &ine.1,
            test_pamate: ine.2,
            siet_chyby: &ine.3,
            siet_spi: &ine.6,
            samomeranie: ine.4.as_ref(),
            okolie: (!hw.snimace.is_empty()).then_some(&stav_okolia),
            chlad: chlad_stav.as_ref(),
            uspora,
        };
        // R122: záznam samomerania – hlavná slučka len odčíta, čo už má; snímku stlačí a zapíše vlákno s
        // najnižšou prioritou
        if let Some(m) = merania.as_mut().filter(|_| !vypnute)
            && let Some(uloha) = m.na_rade()
        {
            let p = match uloha {
                zaznam::Uloha::Zaznam(minuta) => {
                    // bod krivky v tejto minúte, ak ho krok strážcu ešte nezapísal (prebudenie udalosťou)
                    let u = regulator.uroven();
                    m.bod(teplota, u.vykon, u.takt_khz / 1000, vytazenie_teraz, stav_okolia.okolie);
                    let st = postav_stav();
                    // obraz: presne to, čo je na obrazovke; bez obrazovky (Tanix) sa nakreslí 1280×720
                    let (platno, opis) = match displej.as_ref().and_then(|d| d.predosle.clone()) {
                        Some(p) => (Some(p), obrazovka::nakresli_s_opisom(&pismo, 320, 240, &st, jazyk).1),
                        None => {
                            let (p, o) = obrazovka::nakresli_s_opisom(&pismo, 1280, 720, &st, jazyk);
                            (Some(p), o)
                        }
                    };
                    let posledna = minuta == *m.milniky().last().unwrap_or(&30);
                    let mut text = format!("{}{NL}", "═".repeat(66));
                    text += &format!(
                        "ORCHIDEA OS – samomeranie č. {ZNACKA_PORADIA} · záznam {minuta}. minúty{NL}"
                    );
                    text += &format!(
                        "zariadenie: {model} · meno: {} · verzia ORCHIDEA OS {}{NL}",
                        st.meno.unwrap_or("–"),
                        crate::VERZIA
                    );
                    text += &format!("zapísané na: {ZNACKA_NOSICA}{NL}");
                    text += &format!(
                        "čas: {} od zapnutia · {minuta}. minúta merania (začiatok pri „beží {}“){NL}",
                        samomeranie::cas(bezi_s),
                        samomeranie::cas(m.zaciatok_s().unwrap_or(0))
                    );
                    text += &nadpis("OBRAZOVKA (všetky riadky)");
                    for r in &opis {
                        text += &format!("  {r}{NL}");
                    }
                    text += &nadpis("TEPELNÝ REGULÁTOR (STRÁŽCA)");
                    text += &format!(
                        "  teplota {} · cieľ {:.0} °C, strop {:.0} °C · úroveň {}/{} · jadrá {} · strop taktu {} MHz · výkon {:.0} % · vyťaženie {}{NL}",
                        teplota.map_or("–".into(), |t| format!("{t:.1} °C")),
                        profil.ciel,
                        profil.strop,
                        regulator.index() + 1,
                        regulator.pocet_urovni(),
                        u.jadra,
                        u.takt_khz / 1000,
                        u.vykon * 100.0,
                        vytazenie_teraz.map_or("–".into(), |v| format!("{:.0} %", v * 100.0)),
                    );
                    text += &format!("  {}{NL}", rozpoznanie(&model, &poda, profil));
                    {
                        let v = crate::posledna_sanca::zamkni(&video_riadky);
                        if !v.is_empty() {
                            text += &nadpis("VIDEO – HARDVÉROVÝ DEKODÉR (R165)");
                            for r in v.iter() {
                                text += &format!("  {r}{NL}");
                            }
                        }
                    }
                    {
                        let v = crate::posledna_sanca::zamkni(&hevc_riadky);
                        if !v.is_empty() {
                            text += &nadpis("HEVC – VLASTNÝ DEKODÉR (R223)");
                            for r in v.iter() {
                                text += &format!("  {r}{NL}");
                            }
                        }
                    }
                    {
                        let v = crate::posledna_sanca::zamkni(&meranie_zvuku_riadky);
                        if !v.is_empty() {
                            text += &nadpis("ZVUK – SAMOMERANIE DEKÓDOVANIA (R6, prúd D)");
                            for r in v.iter() {
                                text += &format!("  {r}{NL}");
                            }
                        }
                    }
                    {
                        let v = crate::posledna_sanca::zamkni(&zvuk_riadky);
                        if !v.is_empty() {
                            text += &nadpis("ZVUK – HDMI (R226)");
                            for r in v.iter() {
                                text += &format!("  {r}{NL}");
                            }
                        }
                    }
                    if tv {
                        text += &nadpis("SPRÁVCA CHLADU (R158–R164)");
                        // R162: priemerný tok pamäte od posledného záznamu
                        if merac_pamate_je {
                            match pamat_pri_zazname.priemer() {
                                Some(t) => {
                                    text += &format!(
                                        "  {} – priemer {} okien po 2 s od posledného záznamu{NL}",
                                        t.popis(),
                                        pamat_pri_zazname.okien
                                    )
                                }
                                None => {
                                    text += &format!(
                                        "  pamäť: nemerala sa – plný obraz (merač by rušil HDMI, R176){NL}"
                                    )
                                }
                            }
                            pamat_pri_zazname = pamat::SumaToku::default();
                        }
                        if novinka(&nastavenie, "merac_taktov")
                            && let Some(t) = takty_merane()
                        {
                            text += &format!(
                                "  takty (merané v čipe): {t} · takt VPU riadi KLÍČ: {}{NL}",
                                takt_vpu
                                    .as_ref()
                                    .and_then(|v| v.teraz)
                                    .map_or("nie".into(), |v| format!("{v} MHz"))
                            );
                        }
                        if let Some(d) = teplota_pamate() {
                            text += &format!(
                                "  pamäť DDR {d:.1} °C (dvojnásobná obnova nad 85 °C) · ochrana {}{NL}",
                                if ochrana_pamate { "zapnutá" } else { "netreba" }
                            );
                        }
                        // R163: čo budí čip
                        if let Some(teraz) = citaj("/proc/interrupts").map(|t| pamat::prerusenia(&t)) {
                            if let Some((t0, p)) = budenia_pri_zazname.as_ref() {
                                let v = pamat::budenia(p, &teraz, t0.elapsed().as_secs_f64(), 8);
                                let spolu: f64 = v.iter().map(|x| x.1).sum();
                                let zoznam: Vec<String> =
                                    v.iter().map(|(m, r)| format!("{m} {r:.1}")).collect();
                                text += &format!("  budenia: {spolu:.0}/s – {}{NL}", zoznam.join(" · "));
                            }
                            budenia_pri_zazname = Some((Instant::now(), teraz));
                        }
                        let d = displej.as_ref();
                        text += &format!(
                            "  {} · stav: {} · vlastný ovládač KMS: {}{NL}",
                            d.map_or("bez obrazovky".into(), |d| d.popis()),
                            slovo_stavu(d.map_or(StavObrazu::Zapnuty, |d| d.stav_obrazu())),
                            if d.is_some_and(|d| d.je_kms()) { "áno" } else { "nie – /dev/fb0" }
                        );
                        if usb_strom > 0 {
                            text += &format!(
                                "  strom USB (R191): {} zariadení smie spať · {}{NL}",
                                usb_strom,
                                match (usb_strom_od, chlad::cas_spanku_usb_stromu(Path::new("/"))) {
                                    (Some(od), Some(t)) => {
                                        let (spi, bdie) =
                                            (t.0.saturating_sub(od.0), t.1.saturating_sub(od.1));
                                        format!(
                                            "spali {:.0} % času",
                                            spi as f64 * 100.0 / (spi + bdie).max(1) as f64
                                        )
                                    }
                                    // R201: v strome nie je nič okrem koreňových rozbočovačov a úložísk
                                    (Some(_), None) | (None, None)
                                        if usb_strom_od.is_none() && periferie_teraz == Some(true) =>
                                    {
                                        "okrem koreňových rozbočovačov a úložísk nič – meria sa zbernica"
                                            .into()
                                    }
                                    _ => "zatiaľ bez merania".into(),
                                }
                            );
                            // R192: zbernica – port na koreni uspaný = bez mikrorámcov (RPi 1–3: bez 8000 FIQ/s)
                            let bdiace = chlad::usb_bdiace(Path::new("/"));
                            let podiel = |od: Option<(u64, u64)>, t: Option<(u64, u64)>| match (od, t) {
                                (Some(od), Some(t)) => {
                                    let (s, b) = (t.0.saturating_sub(od.0), t.1.saturating_sub(od.1));
                                    (s + b > 0).then(|| format!("{:.0} %", s as f64 * 100.0 / (s + b) as f64))
                                }
                                _ => None,
                            };
                            text += &format!(
                                "  zbernica USB (R192, R201): port na koreni uspaný {} · koreňový rozbočovač spal {} · teraz bdejú: {}{NL}",
                                podiel(usb_zbernica_od, chlad::cas_spanku_zbernice_usb(Path::new("/")))
                                    .map_or("– (nič na koreni)".into(), |p| format!(
                                        "{p} času (vtedy port bez mikrorámcov)"
                                    )),
                                podiel(usb_koren_od, chlad::cas_spanku_korenov_usb(Path::new("/")))
                                    .map_or("– (nemeria sa)".into(), |p| format!(
                                        "{p} (vtedy stojí celá zbernica)"
                                    )),
                                if bdiace.is_empty() { "nič".to_string() } else { bdiace.join(", ") }
                            );
                        }
                        if let Some((st, bezi, _)) = pokoj_stav.as_ref() {
                            text += &format!(
                                "  podpätie v nečinnosti (chladný pokoj, R198): tento štart {} · nastavenie {} (napätie jadra v riadku VideoCore)                                 {NL}",
                                if *bezi {
                                    "s nižším napätím v pokoji (−50 mV)"
                                } else {
                                    "s pôvodným napätím"
                                },
                                st.popis()
                            );
                        }
                        let spanok = match (
                            usb_spanok_od,
                            chlad::cas_spanku_usb(Path::new("/"), usb_kluc_bdie.as_deref()),
                        ) {
                            (Some(od), Some(t)) if periferie_teraz == Some(true) => {
                                let (spi, bdie) = (t.0.saturating_sub(od.0), t.1.saturating_sub(od.1));
                                format!(
                                    "spí {:.0} % času ({} s spánku, {} s činnosti)",
                                    spi as f64 * 100.0 / (spi + bdie).max(1) as f64,
                                    spi / 1000,
                                    bdie / 1000
                                )
                            }
                            _ => "bdie (pôvodne)".into(),
                        };
                        // O2 (H187): spúšťací USB kľúč, ktorý bdie, zvlášť (v podiele spánku nie je)
                        let ostatne: Vec<&str> = usb_nastavene
                            .iter()
                            .map(String::as_str)
                            .filter(|m| Some(*m) != usb_kluc_bdie.as_deref())
                            .collect();
                        text += &format!(
                            "  USB úložisko ({}): {spanok}{NL}",
                            if ostatne.is_empty() { "žiadne".into() } else { ostatne.join(", ") }
                        );
                        if let Some(b) = usb_kluc_bdie.as_deref() {
                            text += &format!(
                                "  {} {b}) – neuspáva sa (H187); spánok vráti usb_kluc_spi=ano{NL}",
                                crate::usb_kluc::RIADOK_BDIE
                            );
                        }
                        text += &format!(
                            "  sieť: {} · prepnutí {alr_prepnuti} · bez kábla: {} · jadrá: {}{NL}",
                            if !siet_uspora(&nastavenie) {
                                "pevná – dohodnutá raz pri pripojení, EEE vypnuté (H347)".to_string()
                            } else if periferie_teraz == Some(true) {
                                format!("podľa potreby – teraz {}", rychlost_siete(alr.mbs))
                            } else {
                                "s gigabitom (pôvodne)".into()
                            },
                            if kable.values().any(|k| k.riadeny()) {
                                format!(
                                    "čip spí{}, hľadaní kábla {kabel_hladani}",
                                    if kabel_zapojeny.values().any(|z| *z) {
                                        " – kábel zapojený, sieť zatiaľ nič nepotrebuje (R191)"
                                    } else {
                                        ""
                                    }
                                )
                            } else {
                                format!("kábel zapojený, hľadaní {kabel_hladani}")
                            },
                            if regulator.zaparkovane() { "zaparkované (1 jadro)" } else { "pracujú" }
                        );
                        text += &format!(
                            "  radiče kariet (R178): {} · spánok jadier (R167): {}{NL}",
                            match radice_stav {
                                Some(true) => popis_radicov(&radice_odpojene, true),
                                Some(false) => "pripojené (pokus)".into(),
                                None => "zatiaľ pripojené".into(),
                            },
                            spanok_jadier.popis()
                        );
                        if let Some(h) = straz_sd.hlasenie.as_ref() {
                            text += &format!("  {h}{NL}");
                        }
                        // R235: znížený takt karty po chybách čítania
                        for host in ["mmc0", "mmc1", "mmc2"] {
                            if let Some(khz) = straz_citania.strop(host) {
                                text += &format!(
                                    "  karta SD {host}: po chybách čítania takt najviac {} MHz (R235){NL}",
                                    cislo_mhz(khz)
                                );
                            }
                        }
                        if radice::casovac_budenia_je(Path::new("/")) {
                            text += &format!(
                                "  časovač budenia (R186): {}{NL}",
                                radice::stav_casovaca_budenia(Path::new("/"))
                            );
                        }
                        text += &format!("  prepínače (R183): {}{NL}", vypnute_novinky(&nastavenie));
                        text += &format!(
                            "  linka HDMI (R185): {} · krabička kóduje Full HD: {} (R187) · opravy kódovania {} · reštarty linky {}{NL}",
                            match (&hdmi_stav, &hdmi_chyba) {
                                (_, Some(e)) => e.clone(),
                                (Some(st), None) => st.popis(),
                                (None, None) => "zatiaľ nečítaná".into(),
                            },
                            match hdmi::krabicka_koduje(Path::new("/")) {
                                Some(true) => "áno",
                                Some(false) => "nie",
                                None => "?",
                            },
                            hdmi_oprav,
                            hdmi_restartov
                        );
                        if dlhy {
                            text += &format!(
                                "  dlhý test (R184): {}{NL}",
                                popis_zataze(&stat_zataze, max_teplota_zataze)
                            );
                        }
                        text += &format!(
                            "  CEC (R181): {}{NL}",
                            cec.as_ref().map_or_else(|| cec_stav.clone(), |c| c.popis())
                        );
                        text += &format!("  zberač meraní (R247): {}{NL}", crate::zber::popis());
                        text += &format!("  internet (R268): {}{NL}", crate::internet::popis());
                        if pokus {
                            let r: Vec<String> =
                                (0..pocet_faz).filter(|&i| rusene[i]).map(|i| (i + 1).to_string()).collect();
                            text += &format!(
                                "  tepelný pokus: {} · rušené fázy (ovládač): {}{NL}",
                                match faza_teraz {
                                    Some(f) if minuta > 0 => format!(
                                        "koniec fázy {}, začína {}/{} – {}",
                                        f,
                                        f + 1,
                                        pocet_faz,
                                        fazy[f].nazov
                                    ),
                                    Some(f) => format!("fáza {}/{} – {}", f + 1, pocet_faz, fazy[f].nazov),
                                    None if minuta == 0 => "začína".into(),
                                    None => "hotový".into(),
                                },
                                if r.is_empty() { "žiadne".into() } else { r.join(", ") }
                            );
                        }
                    }
                    text += &format!("  {}{NL}", popis_okolia(&stav_okolia, uspora));
                    text += &format!(
                        "  {}{NL}  Inventár periférií (SÚPIS) – {}{NL}",
                        poda.riadok(),
                        supis.riadok()
                    );
                    let mut dovetok = nadpis(if minuta == 0 {
                        "VAROVANIA A CHYBY JADRA OD ŠTARTU"
                    } else {
                        "NOVÉ VAROVANIA A CHYBY JADRA"
                    });
                    kmsg.citaj();
                    let varovania = kmsg.nenahlasene();
                    if varovania.is_empty() {
                        dovetok += &format!("  žiadne{NL}");
                    }
                    for v in varovania {
                        dovetok += &format!("  {v}{NL}");
                    }
                    // R183: čo sa dialo s obrazom a HDMI a čo robil KLÍČ – na hľadanie chyby
                    dovetok += &nadpis(if minuta == 0 {
                        "OBRAZ, HDMI, USB A KLÍČ OD ŠTARTU (R183, R256)"
                    } else {
                        "OBRAZ, HDMI, USB A KLÍČ – NOVÉ (R183, R256)"
                    });
                    for v in kmsg.obraz_nenahlasene() {
                        dovetok += &format!("  {v}{NL}");
                    }
                    if posledna {
                        dovetok += &nadpis("KRIVKA TEPLOTY (každých 30 s)");
                        dovetok += &samomeranie::tabulka(m.krivka());
                        dovetok += &nadpis("SÚHRN MERANIA");
                        dovetok += &samomeranie::suhrn(m.krivka(), m.milniky());
                        if dlhy {
                            dovetok += &nadpis("VYHODNOTENIE HARDVÉRU (R184)");
                            let (v, cj) = (
                                stat_zataze.vypoctov.load(Ordering::Relaxed),
                                stat_zataze.chyb_jadier.load(Ordering::Relaxed),
                            );
                            let (mb, cp) = (
                                stat_zataze.mb_pamate.load(Ordering::Relaxed),
                                stat_zataze.chyb_pamate.load(Ordering::Relaxed),
                            );
                            dovetok += &format!(
                                "  procesor: {}{NL}",
                                match (v, cj) {
                                    (0, _) => "záťaž jadier neprebehla".to_string(),
                                    (v, 0) => format!("✓ {v} výpočtov pri plnej záťaži, všetky správne"),
                                    (v, c) =>
                                        format!("✗ {c} z {v} výpočtov chybných – jadro v teple počíta zle"),
                                }
                            );
                            dovetok += &format!(
                                "  pamäť RAM: {}{NL}",
                                match (mb, cp) {
                                    (0, 0) => "záťaž pamäte neprebehla".to_string(),
                                    (mb, 0) => format!(
                                        "✓ {:.1} GB zapísaných a overených bez chyby",
                                        mb as f64 / 1024.0
                                    ),
                                    (mb, c) => format!(
                                        "✗ {c} chýb pri {:.1} GB – pamäť v teple chybuje",
                                        mb as f64 / 1024.0
                                    ),
                                }
                            );
                            dovetok += &format!(
                                "  teplota pri plnej záťaži: najviac {} (strop regulátora {:.0} °C){NL}",
                                max_teplota_zataze.map_or("–".into(), |t| format!("{t:.1} °C")),
                                profil.strop
                            );
                            dovetok += &format!(
                                "  dekodér videa: časť VIDEO · obraz, HDMI a CEC: riadky CEC a časť OBRAZ, HDMI, USB A KLÍČ · spánok jadier: riadok R167{NL}"
                            );
                        }
                        if pokus {
                            dovetok += &nadpis("TEPELNÝ POKUS (R160)");
                            let krivka: Vec<(u64, f64)> =
                                m.krivka().iter().filter_map(|b| Some((b.s, b.teplota?))).collect();
                            dovetok += &chlad::vysledok_pokusu(&krivka, &rusene, pocet_faz, je_rpi, NL);
                            // R162: tok pamäte v každej fáze
                            if merac_pamate_je {
                                dovetok += &format!("  tok pamäte po fázach (MB/s, okná 2 s):{NL}");
                                for (f, suma) in &pamat_fazy {
                                    dovetok += &format!(
                                        "    {} {:<26} {}{NL}",
                                        f + 1,
                                        fazy[*f].nazov,
                                        suma.priemer()
                                            .map_or("nemerané – plný obraz (R176)".to_string(), |t| t
                                                .popis())
                                    );
                                }
                            }
                        }
                    }
                    zaznam::Priprava {
                        text,
                        dovetok,
                        platno,
                        identifikovat: minuta == 0,
                        spustaci_disk: nastavenie
                            .as_ref()
                            .map(|(c, _)| c.trim_start_matches("/dev/").to_string()),
                        predpona: predpona_merania.clone(),
                    }
                }
                zaznam::Uloha::Opakovanie => zaznam::Priprava {
                    text: String::new(),
                    dovetok: String::new(),
                    platno: None,
                    identifikovat: false,
                    spustaci_disk: nastavenie
                        .as_ref()
                        .map(|(c, _)| c.trim_start_matches("/dev/").to_string()),
                    predpona: predpona_merania.clone(),
                },
            };
            m.spusti(uloha, p);
        }
        // H67: pri štarte krabičky s Domovom sa stavová obrazovka merača neukáže – obrazovku hneď preberie Domov
        // (po HYBRID.TXT); keby Domov do minúty nenabehol alebo sa vzdal, stavová obrazovka ako doteraz. Kým Domov
        // beží (aj keď sa spúšťa alebo končí), KLÍČ nekreslí ani na textovú konzolu (tty1).
        let domov_sa_spusta = odklad.odlozene()
            && nastavenie.as_ref().and_then(|(_, n)| n.domov) == Some(true)
            && !tv_domov.bezal()
            && !tv_domov.vzdany()
            && hore < 60.0;
        let skryt_stav = domov_sa_spusta || (odklad.odlozene() && tv_domov.bezi());
        // H373: čo kreslí KLÍČ – v režime používateľa nikdy stavovú obrazovku merača (ani po minúte, ani medzi pádom
        // a novým štartom Domova), len obrazovku štartu; vývojové krabičky obrazovku štartu namiesto čiernej, kým sa
        // spúšťa Domov
        // nastavenie sa môže nájsť až v slučke (kľúč sa ohlásil neskoro) – režim sa číta v každom kroku
        let pouzivatel_tv = pid1 && tv && nastavenie.as_ref().is_some_and(|(_, n)| n.pouzivatel);
        let tv_s_domovom = pid1 && tv && nastavenie.as_ref().and_then(|(_, n)| n.domov) == Some(true);
        // H378: obrazovka KLÍČA (obrazovka štartu, aj medzi pádom a novým štartom Domova) v režime Domova – Domov ju
        // prevezme bez zmeny režimu; vývojové krabičky po prvom Domove (tepelný pokus, meranie) chladne ako doteraz
        REZIM_DOMOVA.store(
            tv_s_domovom && !skuska && !tv_domov.vzdany() && (pouzivatel_tv || !tv_domov.bezal()),
            Ordering::Relaxed,
        );
        let jazyk_startu = nastavenie.as_ref().and_then(|(_, n)| n.jazyk.as_deref());
        let co_kreslit = crate::start_obraz::vyber_obrazovky(&crate::start_obraz::StavObrazovky {
            pouzivatel: pouzivatel_tv && !skuska,
            tv_s_domovom: tv_s_domovom && !skuska,
            domov_sa_spusta,
            skryt_stav,
            drzi_obrazovku: displej.is_some(),
            domov_bezal: tv_domov.bezal(),
        });
        if co_kreslit == crate::start_obraz::Obrazovka::Start
            && let Some(d) = displej.as_mut()
        {
            // prekreslenie najviac raz za sekundu (tep), na obrazovku len zmenené riadky
            let text = crate::start_obraz::vyber_textu(crate::start_obraz::prvy_start(), start.elapsed());
            let kluc = (text, fazy_startu.hotovych(), bezi_s);
            if zobrazeny_start != Some(kluc) {
                let p = crate::start_obraz::nakresli(
                    d.sirka,
                    d.vyska,
                    text,
                    jazyk_startu,
                    kluc.1,
                    crate::start_obraz::FAZY.len(),
                    bezi_s,
                );
                d.ukaz(p);
                zobrazeny_start = Some(kluc);
                // stavová obrazovka (ak príde) sa potom nakreslí celá, nie len hodiny do obrazovky štartu
                zobrazene = None;
                zobrazeny_cas = None;
            }
        } else if co_kreslit != crate::start_obraz::Obrazovka::Start {
            zobrazeny_start = None;
        }
        if (vsetko || novy_cas) && co_kreslit == crate::start_obraz::Obrazovka::Stav {
            match displej.as_mut() {
                // R109: zmenili sa len hodiny – prekreslí sa len ich obdĺžnik (zlomok práce)
                Some(d) if !vsetko && d.predosle.is_some() => {
                    if let Some(platno) = d.predosle.as_mut() {
                        let (x, y, w, v) = obrazovka::nakresli_hodiny(&pismo, platno, bezi_s, jazyk);
                        d.ukaz_obdlznik(x, y, w, v);
                    }
                }
                Some(d) => {
                    let stav = postav_stav();
                    let platno = obrazovka::nakresli(&pismo, d.sirka, d.vyska, &stav, jazyk);
                    let riadkov = d.ukaz(platno);
                    if skuska {
                        hlas(&format!(
                            "obrazovka nakreslená: {}×{}, zapísaných riadkov {riadkov}",
                            d.sirka, d.vyska
                        ));
                    }
                }
                None if vsetko => ukaz_stav(&model, teplota, &regulator, cas_startu, &supis),
                None => {}
            }
            if vsetko && (!pid1 || skuska) {
                let u = regulator.uroven();
                hlas(&format!(
                    "teplota {}, úroveň {}/{} (jadrá {}, takt {} MHz)",
                    teplota.map_or("–".into(), |t| format!("{t:.1} °C")),
                    regulator.index() + 1,
                    regulator.pocet_urovni(),
                    u.jadra,
                    u.takt_khz / 1000
                ));
            }
            zobrazene = Some(stav);
            zobrazeny_cas = Some(bezi_s);
            zobrazene_meranie = meranie_karty.clone();
            zobrazene_ine = Some(ine);
            zobrazeny_chlad = chlad_stav.clone();
            prekreslit = false;
        }
        krokov += 1;
        // R238: tep do záznamníka pádov raz za minútu – po zamrznutí ukáže posledné minúty
        if pid1 && tep_posledny.is_none_or(|t: Instant| t.elapsed() >= Duration::from_secs(60)) {
            tep_posledny = Some(Instant::now());
            let zaznam_stav = merania.as_ref().map_or("–".to_string(), |m| match m.stav() {
                obrazovka::Samomeranie::Pripravuje if odklad.odlozene() => {
                    "odložené do nečinnosti (H67)".into()
                }
                obrazovka::Samomeranie::Pripravuje => "pripravuje sa".into(),
                obrazovka::Samomeranie::Bezi { zaznamy, .. } => {
                    let z: Vec<String> =
                        zaznamy.iter().map(|(m, ok)| format!("{m}{}", if *ok { "✓" } else { "✗" })).collect();
                    format!("beží ({})", z.join(" "))
                }
                obrazovka::Samomeranie::Hotove { .. } => "hotové".into(),
                obrazovka::Samomeranie::Nezapisane(d) => format!("nezapísané ({d})"),
            });
            // H302: panika vlákna (zapísaná hookom do denníka a záznamníka pádov) aj zberaču – až tu, nie z hooku
            if let Some(r) = crate::posledna_sanca::vyber_pre_zberaca() {
                crate::zber::hlasenie(&r);
            }
            let ulohy: Vec<&str> = pozadie.iter().map(|c| c.meno()).collect();
            tep(&format!(
                "teplota {} · pokus fáza {} · obraz {} · meranie {zaznam_stav} · úlohy na pozadí {}",
                teplota.map_or("–".into(), |t| format!("{t:.1} °C")),
                faza_teraz.map_or("–".into(), |f| (f + 1).to_string()),
                displej.as_ref().map_or("–", |d| slovo_stavu(d.stav_obrazu())),
                if ulohy.is_empty() { "žiadne".to_string() } else { ulohy.join(", ") }
            ));
        }
        // R184: po dlhom teste (všetky záznamy zapísané, 10 min bez človeka) uspí televízor a vypne krabičku
        if dlhy
            && pid1
            && !skuska
            && !vypnutie_po_teste
            && posledna_aktivita.elapsed() >= Duration::from_secs(600)
            && merania.as_ref().is_some_and(|m| {
                matches!(
                    m.stav(),
                    obrazovka::Samomeranie::Hotove { .. } | obrazovka::Samomeranie::Nezapisane(_)
                )
            })
        {
            vypnutie_po_teste = true;
            if let Some(z) = zataznik.take() {
                z.zastav();
            }
            hlas("dlhý test hardvéru hotový – televízor ide spať a krabička sa vypína");
            let spustaci = nastavenie.as_ref().map(|(c, _)| c.trim_start_matches("/dev/").to_string());
            // R215: zápis značky na pozadí s limitom (kratším ako strážny časovač)
            let _ = uloziska::na_pozadi("vypnutie-po-teste", move || {
                if let Some(n) = zaznam::nosic_spustaciho(spustaci.as_deref()) {
                    let _ = zaznam::poistka(
                        &n,
                        VYPNUTE_PO_TESTE,
                        zaznam::Poistka::Vytvor(
                            "Krabička sa po dlhom teste hardvéru (R184) vypla. KLÍČ to pri ďalšom štarte zapíše do záznamu a súbor zmaže.\r\n",
                        ),
                    );
                }
            })
            .pockaj(Duration::from_secs(10));
            if let Some(c) = cec.as_mut() {
                c.uspi_tv_hned();
            }
            std::thread::sleep(Duration::from_secs(3));
            let e = sys::vypni(false);
            hlas(&format!("vypnutie zlyhalo: {e} – krabička ostáva zapnutá s vypnutým obrazom"));
        }
        // R122: v skúške sa počká aj na prvý záznam samomerania (zápis na kartu emulátora)
        let zaznam_bezi = merania.as_ref().is_some_and(|m| !vypnute && !m.prvy_vybaveny());
        if skuska
            && krokov >= 3
            && (!(meranie_bezi || pamat_bezi || zaznam_bezi) || start.elapsed() > Duration::from_secs(150))
        {
            hlas(&format!(
                "ORCHIDEA OS pripravený (štart správcu systému {:.2} s, verzia {})",
                cas_startu.as_secs_f64(),
                crate::VERZIA
            ));
            if pid1 {
                // čas na snímku obrazovky v skúške (emulátor)
                if displej.is_some() {
                    std::thread::sleep(Duration::from_secs(6));
                }
                let e = sys::vypni(false);
                hlas(&format!("vypnutie zlyhalo: {e}"));
                loop {
                    std::thread::sleep(Duration::from_secs(3600));
                }
            }
            return;
        }

        // spánok do ďalšieho kroku strážcu alebo do udalosti jadra; hodiny na obrazovke sa posunú pri
        // každom prebudení (v pokoji po 4 s – zbytočné prebúdzanie by doskou len hrialo)
        let cakat = dalsi_krok.saturating_duration_since(Instant::now());
        // H67: kým Domov po štarte nenabehne (HYBRID.TXT, uvoľnenie obrazovky), slučka sa budí často – Domov hneď,
        // nie až po kroku strážcu (v pokoji 4 s); koniec prehrávača skúšky A6 načas (kláves → Domov)
        let cakat = if domov_sa_spusta { cakat.min(Duration::from_millis(100)) } else { cakat };
        let cakat = film.termin().map_or(cakat, |t| cakat.min(t.saturating_duration_since(Instant::now())));
        // H43: poistka Domova čaká na odpoveď alebo ukončuje jeho procesy – prebudiť sa načas (inak nič navyše)
        let cakat =
            tv_domov.termin().map_or(cakat, |t| cakat.min(t.saturating_duration_since(Instant::now())));
        // H318: klon karty – priebeh a opakovanie otázky pre Domov načas
        #[cfg(target_pointer_width = "64")]
        let cakat = klon
            .automat
            .termin(Instant::now())
            .map_or(cakat, |t| cakat.min(t.saturating_duration_since(Instant::now())));
        // H322: otázka opravy karty – opakovanie a lehota načas
        #[cfg(target_pointer_width = "64")]
        let cakat =
            otazka_karty.termin().map_or(cakat, |t| cakat.min(t.saturating_duration_since(Instant::now())));
        // H443: otázka hlásení chýb pri prvom štarte – 2 s po prvom obraze Domova načas (v pokoji by slučka spala 4 s)
        #[cfg(target_pointer_width = "64")]
        let cakat = otazka_hlaseni
            .cakat_najviac_s(start.elapsed().as_secs_f64())
            .map_or(cakat, |s| cakat.min(Duration::from_secs_f64(s)));
        // H376: lehota otázok vypnutia a panely počas vypínania (CEC načas)
        #[cfg(target_pointer_width = "64")]
        let cakat = vypnutie
            .termin(Instant::now())
            .map_or(cakat, |t| cakat.min(t.saturating_duration_since(Instant::now())));
        // H137: činnosť človeka počas čakania (ovládač, klávesnica, CEC) – ďalší krok strážcu najneskôr o 1 s (po kroku
        // 4 s v Domove na dne sa práca po stlačení zistí rovnako rýchlo ako doteraz)
        let aktivita_pred = posledna_aktivita;
        udalost = match &udalosti {
            Some(u) => {
                let ine: Vec<i32> = cec.as_ref().map(|c| vec![c.fd()]).unwrap_or_default();
                let (bola, _, davka) = u.cakaj_so_vstupmi(
                    cakat.as_millis() as u64,
                    if hybrid.bezi() { &mut [] } else { vstupy.zariadenia() },
                    &ine,
                );
                let sys::DavkaVstupu { cinnost: vstup, stlacene, klavesy, cakanie, zlucene, hdmi } = davka;
                // H70: stlačenie, ktoré jadro (rc-core, NEC) zlúčilo s držaním – ide ďalej ako stlačenie (je
                // v `klavesy`); opakovanie toho klávesu pri držaní chvíľu nie (krok by bol dvakrát)
                for k in &zlucene {
                    opakovanie_klavesov.zlucene(*k, Instant::now());
                    // H73: aj + a − – opakovanie jadra po zlúčení nie je ďalší krok hlasitosti
                    if let Some(krok) = crate::hlasitost::Krok::z_klavesu(*k) {
                        hlasitost.zlucene(krok, Instant::now());
                    }
                    zlucenych_ir += 1;
                    if posledne_hlasenie_ir.is_none_or(|t: Instant| t.elapsed() >= Duration::from_secs(10)) {
                        posledne_hlasenie_ir = Some(Instant::now());
                        hlas(&format!(
                            "TV vstup (IR): rýchle opakované stlačenie {k} – jadro (rc-core, NEC) ho zlúčilo s \
                             predošlým, KLÍČ ho posiela ako nové (H70; od štartu {zlucenych_ir}×)"
                        ));
                    }
                }
                // H27: čakanie stlačenia v jadre (časť odozvy pred Domovom) – do záznamu po 10 a pri pomalom
                if let Some(ms) = cakanie
                    && tv_domov.bezi()
                    && let Some(r) = meranie_vstupu.stlacenie("klávesnica/IR", ms, Instant::now())
                {
                    hlas(&r);
                }
                // A8: tlačidlá ovládača (IR, klávesnica) počas filmu → príkazy prehrávača
                let teraz = Instant::now();
                // H382: nové stlačenie (nie pustenie, opakovanie pri držaní ani kód IR bez stlačenia) – prebúdza
                // z pohotovosti a z „Vypnúť obraz“
                let nove_stlacenie = stlacene > 0 || klavesy.iter().any(|&(_, opakovanie, _)| !opakovanie);
                for (k, opakovanie, modifikatory) in klavesy {
                    // H73: + / − / stlmiť ovládača krabičky (IR, USB) – televízoru (AV prijímaču) cez CEC, inak
                    // softvérová hlasitosť prehrávača cez Domov; podržané + a − najviac 4× za sekundu
                    if let Some(krok) = crate::hlasitost::Krok::z_klavesu(k)
                        && hlasitost.prijmi(krok, opakovanie, teraz)
                        && let Some(r) = crate::hlasitost::vykonaj(
                            &mut hlasitost,
                            krok,
                            opakovanie,
                            cec.as_mut(),
                            &mut |kr| tv_domov.hlasitost(kr),
                        )
                    {
                        hlas(&r);
                    }
                    // H43: Domov a podržané Späť idú aj poistke Domova (neodpovedajúci Domov sa obnoví)
                    tv_domov.tlacidlo_poistky(crate::ovladac::z_klavesu(k), opakovanie);
                    // H376: tlačidlo napájania – ponuka vypnutia v kroku Domova (pri zapnutom obraze; inak len prebudí)
                    #[cfg(target_pointer_width = "64")]
                    if k == crate::vypnutie::KEY_POWER && !opakovanie {
                        napajanie_stlacene = Some(stav_obrazu_tv == Some(StavObrazu::Zapnuty) && !tv_spi);
                    }
                    if !opakovanie {
                        opakovanie_klavesov.stlacenie(k, teraz);
                        film.klaves(k);
                        // H420: so stavom modifikátorov pred stlačením (Shift, AltGr, Caps Lock …) – Domov podľa neho
                        // a zvoleného rozloženia (SK, CZ, EN) preloží kláves na znak; predtým KLÍČ pred znakom
                        // zopakoval Shift (A, 6. 12.)
                        tv_domov.klaves_s(k, modifikatory);
                    } else if tv_domov.prehrava() || film.bezi() {
                        // H119: počas filmu len podržané ◀ ▶, najviac raz za 200 ms a ako ⏪ ⏩ – zberač pretáčania
                        // prehrávača z nich urobí súvislé pretáčanie so zrýchľovaním (predtým film opakovanie
                        // nedostal vôbec: držanie = jedno stlačenie); živá stanica IPTV ⏪ ⏩ ignoruje (podržaná
                        // šípka tam nie je ďalší jazyk zvuku); ▲ ▼ OK Späť sa vo filme neopakujú
                        if opakovanie_klavesov.opakovanie_vo_filme(k, teraz)
                            && let Some(p) = crate::ovladac::pretacanie_drzanim(k)
                        {
                            film.klaves(p);
                            tv_domov.klaves(p);
                        }
                    } else if opakovanie_klavesov.opakovanie(k, teraz) {
                        // H35: podržaná šípka (autorepeat jadra) = ďalšie stlačenie – len pre zoznamy Domova; OK,
                        // Späť, Domov opakovanie nedostanú
                        tv_domov.klaves_s(k, modifikatory);
                    }
                }
                // H73: pustené podržané + / − – televízoru (AV prijímaču) `<User Control Released>`
                if sys::vezmi_pustenie_hlasitosti() {
                    hlasitost.pustenie(cec.as_mut());
                }
                // R158: stlačenie na ovládači, klávesnici alebo pohyb myši prebudí obraz
                if vstup {
                    // H301: človek – Hýfa ustúpi (30 min nič nestlačí)
                    #[cfg(target_pointer_width = "64")]
                    hyfa.clovek(Instant::now());
                    // H318: kláves človeka – brána potvrdení klonu (Hýfa nič nepotvrdí)
                    #[cfg(target_pointer_width = "64")]
                    klon.brana.clovek(Instant::now());
                    posledna_aktivita = Instant::now();
                    tv_spi = false;
                    clovek_bol = true;
                    // H382: nové stlačenie ovládača krabičky prebudí z pohotovosti (aj tlačidlo napájania – ponuku pri
                    // vypnutom obraze neotvorí)
                    if nove_stlacenie {
                        posledne_stlacenie = Some(Instant::now());
                        #[cfg(target_pointer_width = "64")]
                        if let Some(r) = vypnutie.prebud(crate::vypnutie::Prebudenie::Ovladac, Instant::now())
                        {
                            hlas_aj_zberacu(&r);
                        }
                    }
                    // H300: kláves pri čiernom obraze iného vstupu – Domov hneď späť (presne ako bol)
                    if iny_vstup.klaves() {
                        hlas("TV (H300): kláves – Domov späť z čierneho obrazu iného vstupu");
                        if stav_obrazu_tv == Some(StavObrazu::Zapnuty) {
                            tv_domov.obraz(StavObrazu::Zapnuty, false);
                        }
                    }
                    // R185: 5× tlačidlo do 4 s = ručný reštart linky HDMI (keď televízor ukazuje „Nie je signál“);
                    // počítajú sa len stlačenia (nie pohyb myši ani držanie tlačidla)
                    let t = Instant::now();
                    stlacenia.extend(std::iter::repeat_n(t, stlacene as usize));
                    while stlacenia.front().is_some_and(|x| t.duration_since(*x) > Duration::from_secs(4)) {
                        stlacenia.pop_front();
                    }
                    if stlacenia.len() >= 5 {
                        stlacenia.clear();
                        rucny_restart = true;
                    }
                }
                // R181: správy z televízora – ovládač TV a výber vstupu krabičky ju zobudia, vypnutý TV ju uspí
                if let Some(c) = cec.as_mut() {
                    for ud in c.prijmi(cec_obraz == Some(StavObrazu::Zapnuty)) {
                        // F4 (R412–R414): počas hybridu tlačidlá ovládača TV dostane aplikácia (uinput)
                        match &ud {
                            cec::Udalost::Tlacidlo(k) => {
                                hybrid.tlacidlo_cec(*k);
                                film.tlacidlo_cec(*k);
                                tv_domov.tlacidlo_cec(*k);
                                // H43: Domov (Root Menu) aj pre poistku Domova
                                tv_domov.tlacidlo_poistky(crate::ovladac::z_cec(*k), false);
                            }
                            // H35: podržané tlačidlo TV – hybrid dostane každé opakovanie ako doteraz (R413, R425);
                            // prehrávač a Domov len šípky a CH± (OK, Späť, Domov by sa opakovali)
                            cec::Udalost::Opakovanie(k) => {
                                hybrid.tlacidlo_cec(*k);
                                // H43: podržané Späť (Exit) – poistka Domova
                                tv_domov.tlacidlo_poistky(crate::ovladac::z_cec(*k), true);
                                // H119: počas filmu podržaná ◀ ▶ = ⏪ ⏩ (pretáčanie; IPTV ich ignoruje – nie ďalší
                                // a ďalší jazyk zvuku); H126: číslice vždy ako nové stlačenie („11“ bez Released)
                                let vo_filme = tv_domov.prehrava() || film.bezi();
                                if let Some(p) = crate::ovladac::opakovanie_cec(*k, vo_filme) {
                                    film.tlacidlo_cec(p);
                                    tv_domov.tlacidlo_cec(p);
                                }
                            }
                            cec::Udalost::TvSpi => hybrid.tv_spi(),
                            _ => {}
                        }
                        match ud {
                            cec::Udalost::Tlacidlo(_)
                            | cec::Udalost::Opakovanie(_)
                            | cec::Udalost::ChceMa => {
                                // H301: človek (ovládač TV) – Hýfa ustúpi
                                #[cfg(target_pointer_width = "64")]
                                hyfa.clovek(Instant::now());
                                // H318: ovládač TV (CEC) – kláves človeka pre bránu potvrdení klonu
                                #[cfg(target_pointer_width = "64")]
                                klon.brana.clovek(Instant::now());
                                posledna_aktivita = Instant::now();
                                tv_spi = false;
                                clovek_bol = true;
                            }
                            cec::Udalost::TvSpi => {
                                hlas("CEC: televízor zaspal – krabička vypína obraz");
                                tv_spi = true;
                            }
                            cec::Udalost::InyZdroj | cec::Udalost::TvSaPyta => {}
                        }
                        // H382: tlačidlo ovládača TV, výber vstupu krabičky, zapnutý televízor (ak pred pohotovosťou
                        // ukazoval krabičku) – prebudenie z pohotovosti; obraz sa potom zapne a televízor dostane
                        // `<Image View On>` a `<Active Source>` (krok obrazu nižšie)
                        if let Some(p) = cec::prebudenie(&ud) {
                            if p != crate::vypnutie::Prebudenie::TvZapnuty {
                                posledne_stlacenie = Some(Instant::now());
                            }
                            #[cfg(target_pointer_width = "64")]
                            if let Some(r) = vypnutie.prebud(p, Instant::now()) {
                                hlas_aj_zberacu(&r);
                                posledna_aktivita = Instant::now();
                                tv_spi = false;
                                clovek_bol = true;
                            }
                        }
                        // H300: televízor prepol na iný vstup alebo sa vrátil na krabičku – Domov čierny / hneď späť
                        if tv
                            && novinka(&nastavenie, "cierny_iny_vstup")
                            && let Some(zacal) = iny_vstup.udalost(&ud)
                        {
                            hlas(if zacal {
                                "TV (H300): televízor ukazuje iný vstup (CEC) – Domov čierny, buffer Domova ostáva"
                            } else {
                                "TV (H300): televízor späť na krabičke alebo kláves (CEC) – Domov späť, ako bol"
                            });
                            if stav_obrazu_tv == Some(StavObrazu::Zapnuty) {
                                let film_teraz = tv_domov.prehrava() || film.bezi() || hybrid.bezi();
                                let (s, st) = iny_vstup.pre_domov(StavObrazu::Zapnuty, false, film_teraz);
                                tv_domov.obraz(s, st);
                            }
                        }
                    }
                    // H73: potvrdenie hlasitosti (ACK) do denníka; NACK alebo odmietnutie – posledný krok ešte raz
                    // ďalšou cestou (raz)
                    if let Some((komu, ack)) = c.vezmi_vysledok_hlasitosti()
                        && let Some(r) =
                            hlasitost.vysledok(komu, ack, Instant::now(), c, &mut |kr| tv_domov.hlasitost(kr))
                    {
                        hlas(&r);
                    }
                    // H135 (H131 d8): časy opakovaní číslic z ovládača TV (podržaná číslica vs. „11“)
                    for r in c.vezmi_opakovania_cislic() {
                        hlas_aj_zberacu(&r);
                    }
                    // H27: čakanie tlačidla ovládača TV v jadre – do záznamu po 10 a pri pomalom
                    if let Some(ms) = c.vezmi_cakanie()
                        && tv_domov.bezi()
                        && let Some(r) = meranie_vstupu.stlacenie("CEC", ms, Instant::now())
                    {
                        hlas(&r);
                    }
                }
                // pripojenie zariadenia je dávka udalostí – počká sa, kým utíchne (najviac 1 s); H236: zmena výstupu
                // obrazu z celej dávky ostáva (predtým sa počas utíchania zahodila – pripojenie TV Domov nedostal)
                let hdmi = hdmi | (bola && u.dobehni(200, Duration::from_secs(1)));
                // H225 (skúška 11. 12. na 02 – kábel HDMI prepnutý z umelého monitora na televízor počas behu): zmena
                // výstupu obrazu – bežiaci Domov znova prečíta EDID a prepočíta stupnicu (bez reštartu); H236: až po
                // utíchnutí dávky (stav konektora je ustálený), jedna správa za dávku
                if hdmi && tv_domov.bezi() {
                    tv_domov.hdmi_hotplug();
                    hlas("TV (A8): HDMI – zmena výstupu obrazu (udalosť jadra) → Domov");
                }
                bola
            }
            None => {
                std::thread::sleep(cakat);
                false
            }
        };
        if posledna_aktivita != aktivita_pred {
            dalsi_krok = dalsi_krok.min(Instant::now() + Duration::from_secs(1));
        }
    }
}

/// A6: na 32-bitových systémoch prehrávač filmu nie je (klient V4L2 je len pre 64-bitové jadro).
#[cfg(not(target_pointer_width = "64"))]
struct BezFilmu;

/// **H353:** kláves Pauza (`KEY_PAUSE`) – poistka horúčavy ním film len pozastaví (nikdy nepustí).
const KLAVES_PAUZA: u16 = 119;
/// **H357:** kláves Domov (`KEY_HOMEPAGE`) – tvrdá brzda ním film zastaví (Domov film vždy zastaví, aj živú stanicu).
const KLAVES_DOMOV: u16 = 172;
/// **H353:** id oznamov poistky horúčavy (kontrola karty má 1 000 000 000+, klon malé čísla).
const ID_OZNAMU_HORUCAVY: u64 = 2_000_000_000;
/// **H355:** id oznamov „krabička nemá pripojenie k sieti“ (poistka horúčavy má 2 000 000 000+).
#[cfg(target_pointer_width = "64")]
const ID_OZNAMU_BEZ_SIETE: u64 = 2_100_000_000;
/// **H364:** id otázky „Posielať hlásenia o poruchách?“ (oznamy bez siete majú 2 100 000 000+).
#[cfg(target_pointer_width = "64")]
const ID_OTAZKY_HLASENI: u64 = 2_200_000_001;

#[cfg(not(target_pointer_width = "64"))]
impl BezFilmu {
    fn bezi(&self) -> bool {
        false
    }
    fn klaves(&mut self, _kod: u16) {}
    fn tlacidlo_cec(&mut self, _kod: u8) {}
    fn prehrava(&self) -> bool {
        false
    }
    // H353: oznam poistky horúčavy – Domov je len na 64-bitových doskách
    fn otazka(&mut self, _riadok: &str) -> bool {
        false
    }
    // A8: Domov (stav obrazu) je len na 64-bitových doskách (H101: aj šetrič)
    fn obraz(&mut self, _stav: StavObrazu, _setric: bool) {}
    fn hdmi_hotplug(&mut self) {}
    // H43: poistka Domova – len na 64-bitových doskách
    fn tlacidlo_poistky(&mut self, _t: Option<crate::ovladac::Tlacidlo>, _opakovanie: bool) {}
    // H73: softvérová hlasitosť je v prehrávači Domova – na 32-bitových doskách len CEC
    fn hlasitost(&mut self, _k: crate::hlasitost::Krok) -> bool {
        false
    }
    fn termin(&self) -> Option<Instant> {
        None
    }
    // H67: meranie pri nečinnosti je len na krabičke s Domovom (64-bitové dosky) – tu nikdy
    fn hotovo(&self) -> bool {
        true
    }
    fn prerus(&mut self) -> Option<String> {
        None
    }
    fn bezal(&self) -> bool {
        false
    }
    fn vzdany(&self) -> bool {
        false
    }
    // H89: šetrič (album, Nočná orchidea) je len v Domove na 64-bitových doskách – tu zhasínanie ostane
    fn zhasinanie(&self, z: Zhasinanie) -> Zhasinanie {
        z
    }
    // H173 (N1, S4): šetrič na obrazovke – tu nikdy (meranie pri nečinnosti je len pri Domove)
    fn setric_na_obrazovke(&self) -> bool {
        false
    }
    // H137: riadok DOMOV_POKOJ – Domov je len na 64-bitových doskách
    fn pid(&self) -> Option<i32> {
        None
    }
    fn obraz_slovo(&self) -> &'static str {
        "domov"
    }
}

/// Čo ukazujú kontrolky klávesnice v slepom režime (R119).
struct StavKontroliek {
    /// Doska nemá obrazovku – kontrolky hovoria.
    slepy: bool,
    /// Porucha (chybné jadro alebo pamäť, R100/R120) – všetky tri kontrolky rýchlo blikajú.
    porucha: bool,
    teplota: Option<f64>,
    ciel: f64,
    strop: f64,
}

/// Kontrolky (LED) Num/Caps/Scroll Lock.
const LED_NUM: u16 = 0;
const LED_CAPS: u16 = 1;
const LED_SCROLL: u16 = 2;

/// Klávesnice, ktoré majú kontrolky (`/dev/input/eventN` s schopnosťou LED).
fn klavesnice_s_kontrolkami() -> Vec<fs::File> {
    let mut v = Vec::new();
    for z in fs::read_dir("/sys/class/input").into_iter().flatten().flatten() {
        let meno = z.file_name().to_string_lossy().into_owned();
        if !meno.starts_with("event") {
            continue;
        }
        let led = citaj(z.path().join("device/capabilities/led")).unwrap_or_default();
        if led.trim().is_empty() || led.trim() == "0" {
            continue;
        }
        if let Ok(f) = fs::OpenOptions::new().write(true).open(format!("/dev/input/{meno}")) {
            v.push(f);
        }
    }
    v
}

/// Udalosť `struct input_event` (čas, typ, kód, hodnota) v pamäťovom tvare jadra danej architektúry.
fn udalost_vstupu(typ: u16, kod: u16, hodnota: i32) -> Vec<u8> {
    let mut b = Vec::with_capacity(24);
    b.extend_from_slice(&(0 as core::ffi::c_long).to_ne_bytes());
    b.extend_from_slice(&(0 as core::ffi::c_long).to_ne_bytes());
    b.extend_from_slice(&typ.to_ne_bytes());
    b.extend_from_slice(&kod.to_ne_bytes());
    b.extend_from_slice(&hodnota.to_ne_bytes());
    b
}

fn nastav_kontrolky(klavesnice: &mut [fs::File], num: bool, caps: bool, scroll: bool) {
    let mut b = Vec::new();
    for (kod, zapnuta) in [(LED_NUM, num), (LED_CAPS, caps), (LED_SCROLL, scroll)] {
        b.extend(udalost_vstupu(0x11, kod, zapnuta as i32)); // EV_LED
    }
    b.extend(udalost_vstupu(0, 0, 0)); // EV_SYN
    for k in klavesnice.iter_mut() {
        let _ = k.write_all(&b);
    }
}

/// Teplota v bliknutiach: (desiatky, jednotky) zaokrúhlené na celé stupne; 0 jednotiek = jedno dlhé bliknutie.
fn teplota_v_bliknutiach(t: f64) -> (u32, u32) {
    let c = t.round().clamp(0.0, 99.0) as u32;
    (c / 10, c % 10)
}

/// R119: vlákno kontroliek – Num Lock krátko blikne každé 2 s (žijem), Caps Lock svieti nad cieľom, Scroll
/// Lock pri strope; raz za minútu sa ohlási teplota (Scroll Lock desiatky, Caps Lock jednotky).
fn spusti_kontrolky(stav: Arc<Mutex<StavKontroliek>>) {
    std::thread::spawn(move || {
        let pauza = |ms| std::thread::sleep(Duration::from_millis(ms));
        let mut posledna_teplota = Instant::now();
        let mut zhasnute = true;
        loop {
            let (slepy, porucha, teplota, ciel, strop) = match stav.lock() {
                Ok(s) => (s.slepy, s.porucha, s.teplota, s.ciel, s.strop),
                Err(_) => return,
            };
            // H137: s obrazovkou sa klávesnice neotvárajú (otvorenie `/dev/input/eventN` zobudí spiacu klávesnicu USB –
            // R191; predtým každých 5 s) – len raz zhasnúť, ak kontrolky predtým svietili
            if !slepy {
                if !zhasnute {
                    nastav_kontrolky(&mut klavesnice_s_kontrolkami(), false, false, false);
                    zhasnute = true;
                }
                pauza(5000);
                continue;
            }
            let mut k = klavesnice_s_kontrolkami();
            if k.is_empty() {
                zhasnute = true;
                pauza(5000);
                continue;
            }
            zhasnute = false;
            // porucha: všetky tri kontrolky rýchlo blikajú (5 s), potom ďalej bežné hlásenia
            if porucha {
                for _ in 0..10 {
                    nastav_kontrolky(&mut k, true, true, true);
                    pauza(250);
                    nastav_kontrolky(&mut k, false, false, false);
                    pauza(250);
                }
            }
            let teple = teplota.is_some_and(|t| t >= ciel);
            let horuce = teplota.is_some_and(|t| t >= strop - 3.0);
            if let Some(t) = teplota
                && posledna_teplota.elapsed() >= Duration::from_secs(60)
            {
                posledna_teplota = Instant::now();
                let (desiatky, jednotky) = teplota_v_bliknutiach(t);
                nastav_kontrolky(&mut k, false, false, false);
                pauza(1500);
                for _ in 0..desiatky {
                    nastav_kontrolky(&mut k, false, false, true);
                    pauza(350);
                    nastav_kontrolky(&mut k, false, false, false);
                    pauza(350);
                }
                pauza(1000);
                if jednotky == 0 {
                    nastav_kontrolky(&mut k, false, true, false);
                    pauza(1500);
                    nastav_kontrolky(&mut k, false, false, false);
                } else {
                    for _ in 0..jednotky {
                        nastav_kontrolky(&mut k, false, true, false);
                        pauza(350);
                        nastav_kontrolky(&mut k, false, false, false);
                        pauza(350);
                    }
                }
                pauza(1500);
            }
            // žijem: Num Lock krátko blikne
            nastav_kontrolky(&mut k, true, teple, horuce);
            pauza(200);
            nastav_kontrolky(&mut k, false, teple, horuce);
            pauza(1800);
        }
    });
}

/// Vyťaženie procesora z `/proc/stat` (podiel času, keď zapnuté jadrá pracovali) – pre strážcu (R110).
struct Vytazenie {
    posledne: Option<(u64, u64)>,
}

impl Vytazenie {
    fn nove() -> Vytazenie {
        Vytazenie { posledne: Self::cas() }
    }

    /// (spolu, nečinne) v tikoch jadra za všetky jadrá.
    fn cas() -> Option<(u64, u64)> {
        let text = fs::read_to_string("/proc/stat").ok()?;
        rozloz_stat(text.lines().next()?)
    }

    fn krok(&mut self) -> Option<f64> {
        let teraz = Self::cas()?;
        let predtym = self.posledne.replace(teraz)?;
        let spolu = teraz.0.saturating_sub(predtym.0);
        let necinne = teraz.1.saturating_sub(predtym.1);
        (spolu > 0).then(|| 1.0 - necinne as f64 / spolu as f64)
    }
}

/// Riadok `cpu  user nice system idle iowait irq softirq steal …` → (spolu, nečinné vrátane čakania na disk).
fn rozloz_stat(riadok: &str) -> Option<(u64, u64)> {
    let mut casti = riadok.split_whitespace();
    if casti.next()? != "cpu" {
        return None;
    }
    let cisla: Vec<u64> = casti.take(8).filter_map(|x| x.parse().ok()).collect();
    if cisla.len() < 5 {
        return None;
    }
    Some((cisla.iter().sum(), cisla[3] + cisla[4]))
}

/// R111: úsporný režim Ethernetu (EEE) zostáva zapnutý (Ethernet v pokoji menej hreje), kým spojenie
/// nezačne vypadávať – vtedy ho KLÍČ vypne (známy problém RPi 3 B+ a 4 s niektorými prepínačmi).
struct SledovanieEee {
    rozhranie: Option<String>,
    posledny_pocet: Option<u64>,
    vypadky: Vec<Instant>,
    vypnute: bool,
    aktivne: bool,
    /// H347: EEE vypnuté natrvalo (bez `siet_uspora=ano`) – výpadky sa nepočítajú, stav [`Eee::Vypnuty`]
    natrvalo: bool,
}

/// Koľko zmien spojenia (odpojenie + pripojenie = 2) za 10 minút znamená nestabilné spojenie.
const EEE_ZMIEN: usize = 4;

impl SledovanieEee {
    fn nove(supis: &Supis) -> SledovanieEee {
        let mut s = SledovanieEee {
            rozhranie: None,
            posledny_pocet: None,
            vypadky: Vec::new(),
            vypnute: false,
            aktivne: false,
            natrvalo: false,
        };
        s.obnov(supis);
        s
    }

    /// Po zmene periférií: prvé káblové rozhranie a jeho stav EEE.
    fn obnov(&mut self, supis: &Supis) {
        let meno = supis.siet.iter().find(|r| !r.bezdrotove).map(|r| r.meno.clone());
        if meno != self.rozhranie {
            self.rozhranie = meno;
            self.posledny_pocet = None;
            self.vypadky.clear();
        }
        let Some(meno) = &self.rozhranie else { return };
        let aktivne = matches!(sys::eee_stav(meno), Ok(Some((true, true))));
        if aktivne != self.aktivne {
            self.aktivne = aktivne;
            hlas(&format!(
                "sieť: {meno} – úsporný režim EEE {}",
                if aktivne { "aktívny" } else { "neaktívny" }
            ));
        }
    }

    /// **H347:** EEE vypína pevná linka pri každom spojení – sledovanie výpadkov pre EEE netreba.
    fn vypnute_natrvalo(&mut self) {
        self.natrvalo = true;
        self.aktivne = false;
    }

    /// `uspavane`: sieť uspáva sám správca systému (R191) – zmeny spojenia sú vtedy zámerné, nie výpadky (R215).
    fn krok(&mut self, uspavane: bool) {
        let Some(meno) = self.rozhranie.clone() else { return };
        if self.vypnute || self.natrvalo {
            return;
        }
        if uspavane {
            self.posledny_pocet = None;
            self.vypadky.clear();
            return;
        }
        let Some(pocet) =
            citaj(format!("/sys/class/net/{meno}/carrier_changes")).and_then(|c| c.parse::<u64>().ok())
        else {
            return;
        };
        let predtym = self.posledny_pocet.replace(pocet);
        // prvé spojenie po štarte sa nepočíta
        if let Some(p) = predtym
            && pocet > p
            && uptime().unwrap_or(0.0) > 30.0
        {
            let teraz = Instant::now();
            self.vypadky.extend(std::iter::repeat_n(teraz, (pocet - p).min(16) as usize));
        }
        self.vypadky.retain(|t| t.elapsed() < Duration::from_secs(600));
        if self.vypadky.len() >= EEE_ZMIEN {
            match sys::vypni_eee(&meno) {
                Ok(_) => hlas(&format!(
                    "sieť: {meno} – spojenie vypadávalo ({} zmien za 10 min), úsporný režim EEE vypnutý",
                    self.vypadky.len()
                )),
                Err(e) => hlas(&format!("sieť: {meno} – EEE sa nepodarilo vypnúť: {e}")),
            }
            self.vypnute = true;
            self.aktivne = false;
        }
    }

    fn stav(&self) -> Option<Eee> {
        if self.natrvalo {
            Some(Eee::Vypnuty)
        } else if self.vypnute {
            Some(Eee::VypnutyPreVypadky)
        } else if self.aktivne {
            Some(Eee::Aktivny)
        } else {
            None
        }
    }
}

/// R247: kto posiela záznamy zberaču – model, meno zo Zapisovača, sériové číslo (inak MAC drôtovej siete),
/// verzia karty a identita tohto štartu (boot_id jadra – nové meranie = nový priečinok u zberača).
fn identita_zberaca(model: &str, n: &NastavenieZariadenia) -> crate::zber::Identita {
    // R254: MAC adresa drôtovej siete (typ 1 = Ethernet, nie Wi-Fi, nie nulová); prednosť má eth*/en*
    let mac = || {
        let mut mena: Vec<String> = fs::read_dir("/sys/class/net")
            .ok()?
            .flatten()
            .map(|z| z.file_name().to_string_lossy().to_string())
            .filter(|m| {
                m != "lo"
                    && !m.starts_with("wl")
                    && !Path::new(&format!("/sys/class/net/{m}/wireless")).exists()
                    && citaj(format!("/sys/class/net/{m}/type")).as_deref() == Some("1")
            })
            .collect();
        mena.sort_by_key(|m| (!m.starts_with('e'), m.clone()));
        mena.iter()
            .filter_map(|m| citaj(format!("/sys/class/net/{m}/address")))
            .find(|a| a.len() == 17 && a != "00:00:00:00:00:00")
    };
    let mac_lan = mac().unwrap_or_default();
    crate::zber::Identita {
        zariadenie: model.to_string(),
        meno: n.meno.clone().unwrap_or_default(),
        id: zaznam::seriove_cislo().filter(|s| !s.is_empty() && s != "–").unwrap_or_else(|| mac_lan.clone()),
        mac: mac_lan,
        verzia: crate::VERZIA.rsplit(' ').next().unwrap_or(crate::VERZIA).to_string(),
        beh: citaj("/proc/sys/kernel/random/boot_id").unwrap_or_default(),
    }
}

/// R114: odpojí a znova pripojí koreňové rozbočovače USB (ako vytiahnutie a zasunutie). Vráti ich počet.
fn ozivi_usb() -> usize {
    let mut n = 0;
    for z in fs::read_dir("/sys/bus/usb/devices").into_iter().flatten().flatten() {
        let meno = z.file_name().to_string_lossy().into_owned();
        if meno.starts_with("usb") && zapis(z.path().join("authorized"), "0") {
            std::thread::sleep(Duration::from_millis(200));
            if zapis(z.path().join("authorized"), "1") {
                n += 1;
            }
        }
    }
    n
}

/// R115: hlásenia jadra o chybách zariadení (karta, USB, obrazovka) z `/dev/kmsg` – na obrazovku, aby sa
/// dali odfotiť (doska nemusí mať sériovú linku ani sieť).
struct Hlasenia {
    subor: Option<fs::File>,
    zoznam: Vec<String>,
    /// Všetky varovania a chyby jadra od štartu (aj neškodné a z iných častí) – pre správu samomerania
    /// (R122). Najviac 120: prvých 60 (štart) a najnovšie.
    vsetky: Vec<String>,
    /// Koľko z `vsetky` už bolo v správe samomerania.
    nahlasene: usize,
    /// R183: hlásenia o obraze, HDMI a CEC (všetky úrovne) a hlásenia KLÍČA – najviac 160 (prvých 80 a najnovšie).
    obraz: Vec<String>,
    /// R189: radiče kariet SD, ktoré ohlásili zlyhanie pri rozpoznaní karty (od posledného prevzatia).
    sd_zlyhania: Vec<String>,
    /// R235: chyby čítania z kariet (blokové zariadenie mmcblkN)
    sd_chyby_citania: Vec<String>,
    obraz_nahlasene: usize,
    /// Najvyššia (najmenej závažná) úroveň, ktorá sa ešte ukáže: na RPi len chyby (ovládač USB RPi 1–3
    /// pri každom štarte píše neškodné varovanie), inde aj varovania.
    uroven: u32,
    /// H187 (O1): zariadenie USB spúšťacieho kľúča (napr. `1-2`) – jeho riadky jadra idú zberaču.
    kluc_usb: Option<String>,
    /// H187 (O1): riadky jadra o problémoch USB a SCSI pre zberač (hlavná slučka ich odoberá s obmedzením).
    usb_problemy: Vec<String>,
    /// d1 (H189): koľko takých riadkov sa do radu nezmestilo (búrka) – do súhrnu „ďalších N“.
    usb_zahodene: u32,
}

impl Hlasenia {
    fn otvor(model: &str) -> Hlasenia {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NONBLOCK – čítanie skončí, keď sú prečítané všetky záznamy
        let subor = fs::OpenOptions::new().read(true).custom_flags(0o4000).open("/dev/kmsg").ok();
        Hlasenia {
            subor,
            zoznam: Vec::new(),
            vsetky: Vec::new(),
            nahlasene: 0,
            obraz: Vec::new(),
            obraz_nahlasene: 0,
            sd_zlyhania: Vec::new(),
            sd_chyby_citania: Vec::new(),
            uroven: if model.contains("Raspberry Pi") { 3 } else { 4 },
            kluc_usb: None,
            usb_problemy: Vec::new(),
            usb_zahodene: 0,
        }
    }

    fn citaj(&mut self) {
        use std::io::Read;
        let Some(f) = self.subor.as_mut() else { return };
        let mut buf = vec![0u8; 8192];
        for _ in 0..10_000 {
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let zaznam = String::from_utf8_lossy(&buf[..n]);
                    if let Some(host) =
                        zaznam.split_once(';').and_then(|(_, sprava)| radice::zlyhanie_sd(sprava.trim_end()))
                    {
                        self.sd_zlyhania.push(host);
                    }
                    if let Some(disk) = zaznam
                        .split_once(';')
                        .and_then(|(_, sprava)| radice::chyba_citania_mmc(sprava.trim_end()))
                    {
                        self.sd_chyby_citania.push(disk);
                    }
                    // H187 (O1): problémy USB kľúča a diskov SCSI – zberaču aj bez kľúča (systém beží z RAM)
                    if let Some(r) = crate::usb_kluc::riadok_jadra(&zaznam, self.kluc_usb.as_deref()) {
                        if self.usb_problemy.len() < crate::usb_kluc::NAJVIAC_V_RADE {
                            self.usb_problemy.push(r);
                        } else {
                            self.usb_zahodene = self.usb_zahodene.saturating_add(1);
                        }
                    }
                    if let Some(h) = hlasenie_obrazu(&zaznam) {
                        if self.obraz.len() >= 160 {
                            self.obraz.remove(80);
                            if self.obraz_nahlasene > 80 {
                                self.obraz_nahlasene -= 1;
                            }
                        }
                        self.obraz.push(h);
                    }
                    if let Some(h) = varovanie_jadra(&zaznam) {
                        if self.vsetky.len() >= 120 {
                            self.vsetky.remove(60);
                            if self.nahlasene > 60 {
                                self.nahlasene -= 1;
                            }
                        }
                        self.vsetky.push(h);
                    }
                    if let Some(h) = dolezite_hlasenie(&zaznam, self.uroven)
                        && self.zoznam.last() != Some(&h)
                    {
                        self.zoznam.push(h);
                        if self.zoznam.len() > 8 {
                            self.zoznam.remove(0);
                        }
                    }
                }
                // záznamy medzitým prepísané novšími – čítanie pokračuje
                Err(e) if e.raw_os_error() == Some(32) => continue,
                Err(_) => break,
            }
        }
    }

    fn posledne(&self, n: usize) -> Vec<String> {
        self.zoznam[self.zoznam.len().saturating_sub(n)..].to_vec()
    }

    /// R183: hlásenia o obraze a KLÍČA, ktoré ešte neboli v správe samomerania.
    fn obraz_nenahlasene(&mut self) -> Vec<String> {
        let v = self.obraz[self.obraz_nahlasene.min(self.obraz.len())..].to_vec();
        self.obraz_nahlasene = self.obraz.len();
        v
    }

    /// Varovania a chyby, ktoré ešte neboli v správe samomerania (R122).
    fn nenahlasene(&mut self) -> Vec<String> {
        let v = self.vsetky[self.nahlasene.min(self.vsetky.len())..].to_vec();
        self.nahlasene = self.vsetky.len();
        v
    }
}

/// Okolie pre správu samomerania (R123–R126).
fn popis_okolia(o: &okolie::StavOkolia, uspora: bool) -> String {
    let c = |x: Option<f64>, d: usize| x.map_or("?".to_string(), |v| format!("{v:.d$}"));
    format!(
        "okolie ≈ {} °C ({}) · na začiatku {} °C · štart {} · vlastný ohrev {} °C · τ {} s · ustáli sa pri {} °C · ohrev pri práci {} °C/min · prostredie {} · úsporný režim {}",
        c(o.okolie, 1),
        match o.zdroj {
            Some(okolie::Zdroj::Start) => "zo štartu",
            Some(okolie::Zdroj::Model) => "z modelu",
            Some(okolie::Zdroj::Izba) => "z teplomera – izba= v SKLENIK.TXT",
            None => "neznáme",
        },
        c(o.okolie_start, 1),
        match o.studeny_start {
            Some(true) => "studený",
            Some(false) => "teplý (okolie zo štartu neplatí)",
            None => "?",
        },
        c(o.samohrev, 1),
        c(o.tau_s, 0),
        c(o.ustalena, 1),
        c(o.ohrev_pri_praci.map(|r| r * 60.0), 2),
        o.prostredie.slovo(),
        if uspora { "áno" } else { "nie" }
    )
}

/// Rozpoznal KLÍČ zariadenie? (R122 – riadok správy samomerania)
fn rozpoznanie(model: &str, poda: &ProfilHardveru, profil: Profil) -> String {
    let rodina = if model.contains("Raspberry Pi") {
        Some("Raspberry Pi")
    } else if model.contains("ODROID-C4") {
        Some("Odroid C4")
    } else if model.contains("X96") {
        Some("X96 Max Plus (TV krabička)")
    } else if model.contains("Tanix") || model.contains("TX68") {
        Some("Tanix TX68 (TV krabička)")
    } else {
        None
    };
    let strazca = format!(
        "profil tepelného regulátora (strážcu): cieľ {:.0} °C, strop {:.0} °C",
        profil.ciel, profil.strop
    );
    match (rodina, poda.cip.as_deref()) {
        (Some(r), Some(c)) => format!("rozpoznanie: ✓ {r}, čip {c} – {strazca}"),
        (Some(r), None) => format!("rozpoznanie: ⚠ {r}, ale čip nerozpoznaný – {strazca}"),
        (None, c) => format!(
            "rozpoznanie: ⚠ neznáme zariadenie (čip {}) – všeobecný {strazca}",
            c.unwrap_or("nerozpoznaný")
        ),
    }
}

/// Neškodné hlásenia, ktoré sa na obrazovke neukazujú (v správe samomerania zostanú): napr. bezdrôtový
/// prijímač klávesnice a myši má rozhranie bez prerušení, ktoré jadro preskočí – zariadenia fungujú.
const NESKODNE: [&str; 1] = ["couldn't find an input interrupt endpoint"];

/// Záznam `/dev/kmsg` s úrovňou varovanie alebo chyba – pre správu samomerania (čas od štartu, úroveň, text).
fn varovanie_jadra(zaznam: &str) -> Option<String> {
    let (hlavicka, text) = zaznam.split_once(';')?;
    let mut h = hlavicka.split(',');
    let uroven = h.next()?.parse::<u32>().ok()? & 7;
    let cas_us = h.nth(1).and_then(|c| c.parse::<u64>().ok()).unwrap_or(0);
    let text = text.lines().next()?.trim();
    if uroven > 4 || text.starts_with("KLÍČ") {
        return None;
    }
    let druh = match uroven {
        0..=2 => "KRITICKÉ",
        3 => "chyba",
        _ => "varovanie",
    };
    let text: String = text.chars().take(200).collect();
    Some(format!("[{:>8.3} s] {druh}: {text}", cas_us as f64 / 1e6))
}

/// R245: najdlhší riadok jadra v zázname – stav vlastného dekodéra HEVC (sklenik-hevc) celý (polohy v toku sú na
/// konci riadka; Odroid C4 27. 11. ich orezanie na 200 znakov skrylo), ostatné 200 znakov.
fn dlzka_riadka_jadra(text: &str) -> usize {
    if text.contains("sklenik-hevc") { 700 } else { 200 }
}

/// `/dev/kmsg` zapisuje bajty mimo ASCII ako `\xNN` – späť na UTF-8 (diakritika v hláseniach KLÍČA).
pub(crate) fn bez_escape(t: &str) -> String {
    let b = t.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\'
            && i + 3 < b.len()
            && b[i + 1] == b'x'
            && let Ok(x) = u8::from_str_radix(&t[i + 2..i + 4], 16)
        {
            v.push(x);
            i += 4;
        } else {
            v.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&v).into_owned()
}

/// R183: hlásenie jadra o obraze, HDMI, CEC, VPU alebo dekodéri (každá úroveň) a každé hlásenie KLÍČA.
/// R263: koncovka mena konektora DRM pre zvukovú kartu vc4: `vc4hdmi` (RPi 1–3) a `vc4hdmi0` → `-HDMI-A-1`,
/// `vc4hdmi1` → `-HDMI-A-2`; iné karty `None`.
fn konektor_vc4(meno_karty: &str) -> Option<String> {
    let zvysok = meno_karty.trim().strip_prefix("vc4hdmi")?;
    let n: u32 = if zvysok.is_empty() { 0 } else { zvysok.parse().ok()? };
    Some(format!("-HDMI-A-{}", n + 1))
}

/// R263: stav konektora HDMI zvukovej karty vc4 (`vc4hdmiN` → `card*-HDMI-A-(N+1)`), napr. „connected“ alebo
/// „disconnected“; `None` pre iné karty alebo bez ovládača KMS.
pub(crate) fn stav_portu_hdmi_vc4(meno_karty: &str) -> Option<String> {
    let konektor = konektor_vc4(meno_karty)?;
    fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .find(|z| z.file_name().to_string_lossy().ends_with(&konektor))
        .and_then(|z| fs::read_to_string(z.path().join("status")).ok())
        .map(|s| s.trim().to_string())
}

fn hlasenie_obrazu(zaznam: &str) -> Option<String> {
    let (hlavicka, text) = zaznam.split_once(';')?;
    let cas_us = hlavicka.split(',').nth(2).and_then(|c| c.parse::<u64>().ok()).unwrap_or(0);
    let text = bez_escape(text.lines().next()?.trim());
    let text = text.as_str();
    let male = text.to_lowercase();
    let o_obraze = ["drm", "hdmi", "cec", "vpu", "fbcon", "fb0", "vdec", "dw-hdmi", "canvas", "edid"]
        .iter()
        .any(|k| male.contains(k));
    // R256: pripojenie zariadení USB a radič xHCI („usb 1-2: new high-speed USB device …“, „Host supports USB 3.0“)
    // – ukáže, či sa zariadenie v porte USB 3.0 skúšalo pripojiť rýchlosťou SuperSpeed
    let o_usb = (male.starts_with("usb ") && (male.contains("new ") || male.contains("reset")))
        || male.starts_with("usb usb")
        || male.starts_with("xhci-hcd");
    if !(o_obraze || o_usb || text.starts_with("KLÍČ")) {
        return None;
    }
    let text: String = text.chars().take(dlzka_riadka_jadra(text)).collect();
    Some(format!("[{:>8.3} s] {text}", cas_us as f64 / 1e6))
}

/// Záznam `/dev/kmsg` (`úroveň,poradie,čas,príznaky;text`) – vráti text, ak je to varovanie alebo chyba
/// zariadenia, ktoré SKLENÍK ukazuje (karta, USB, obrazovka, napájanie zariadení, odložené ovládače).
fn dolezite_hlasenie(zaznam: &str, najvyssia_uroven: u32) -> Option<String> {
    let (hlavicka, text) = zaznam.split_once(';')?;
    let uroven = hlavicka.split(',').next()?.parse::<u32>().ok()? & 7;
    let text = text.lines().next()?.trim();
    if uroven > najvyssia_uroven || text.starts_with("KLÍČ") || NESKODNE.iter().any(|n| text.contains(n)) {
        return None;
    }
    let maly = text.to_lowercase();
    const SLOVA: [&str; 16] = [
        "mmc",
        "sdhci",
        "usb",
        "hub",
        "dwc",
        "xhci",
        "hdmi",
        "drm",
        "edid",
        "regulator",
        "deferred",
        "phy",
        "stmmac",
        "ethernet",
        "mdio",
        "eth0",
    ];
    if !SLOVA.iter().any(|s| maly.contains(s)) {
        return None;
    }
    let mut t: String = text.chars().take(100).collect();
    if text.chars().count() > 100 {
        t.push('…');
    }
    Some(t)
}

#[cfg(test)]
mod skusky {
    /// **H459:** logo štartéra sa zachová len po aktualizácii (KLÍČ spustený štartérom) na TV krabičke mimo skúšky
    /// v emulátore; bez aktualizácie sa pamäť fbdev s textom jadra vymaže ako doteraz (H236).
    #[test]
    fn h459_logo_startera_na_fb() {
        assert!(super::logo_startera_na_fb(true, true, false), "po aktualizácii na TV krabičke");
        assert!(!super::logo_startera_na_fb(false, true, false), "obraz bez aktualizácie – štartér nie je");
        assert!(
            !super::logo_startera_na_fb(true, false, false),
            "RPi – obraz firmvéru, logo štartér nekreslí"
        );
        assert!(!super::logo_startera_na_fb(true, true, true), "skúška v emulátore");
    }

    /// **H418:** nastavenie nájdené až v slučke – riadok ide do čiernej skrinky (dôležitý) a prejde filtrom celý.
    #[test]
    fn h418_neskore_nastavenie() {
        let r = super::riadok_neskoreho_nastavenia(true, 12_345);
        assert!(r.starts_with("NASTAVENIE_NESKORO po_s=12.3 rezim=pouzivatel"), "{r}");
        assert!(crate::cierna_skrinka::je_dolezity(&r));
        assert_eq!(crate::cierna_skrinka::cisti(&r), r);
        assert!(!super::riadok_neskoreho_nastavenia(false, 9_000).contains("zber chýb"));
    }

    /// **H236** (vlastník 12. 12.: „pri štarte čierna obrazovka namiesto textu Linuxu“): zavádzacie súbory karty
    /// (RPi `cmdline.txt`, Odroid a X96 `extlinux.conf`, X96 `x96.conf`, Tanix `allwinner/extlinux.conf`) – jadro
    /// tiché (`quiet loglevel=1`), bez kurzora a loga, konzola len sériová linka; KLÍČ to pozná (výpisy na tty1).
    /// Konzola obrazovky je fbcon, nie „dummy“. **H245:** `loglevel=1`, nie 0 – pri 0 jadro neukáže na sériovej linke
    /// ani paniku (`console_verbose` zvýši úroveň len z nenulovej); obrazovka konzolou jadra nie je (bez `console=tty`).
    /// **H378:** obrazovka štartu do pamäte buffra KMS pred ukázaním – každý riadok (XRGB8888 aj RGB565, riadok
    /// buffra širší ako plátno), nič mimo; poradie „nakresli, potom ukáž“ zaručuje `Kms::nastav_s`.
    #[test]
    fn h378_obraz_do_buffra_pred_ukazanim() {
        let mut p = Platno::nove(4, 3, 0);
        p.body
            .copy_from_slice(&[0xFF0000, 0x00FF00, 0x0000FF, 0xFFFFFF, 0, 0, 0, 0, 0x123456, 0, 0, 0x010203]);
        for (f, bajtov) in [(kms::XRGB8888, 4), (kms::RGB565, 2)] {
            let riadok = 4 * bajtov + 8;
            let mut pamat = vec![0xEEu8; riadok * 3];
            assert_eq!(zapis_platno(&p, &format_kms(f), &mut pamat, riadok), 3);
            // výplň za riadkom ostáva
            for y in 0..3 {
                assert!(pamat[y * riadok + 4 * bajtov..(y + 1) * riadok].iter().all(|&b| b == 0xEE), "{f:x}");
            }
            if f == kms::XRGB8888 {
                assert_eq!(&pamat[0..4], &[0x00, 0x00, 0xFF, 0x00][..], "červená");
                assert_eq!(&pamat[2 * riadok..2 * riadok + 4], &[0x56, 0x34, 0x12, 0x00][..]);
            } else {
                assert_eq!(u16::from_le_bytes([pamat[0], pamat[1]]), 0xF800, "červená RGB565");
                assert_eq!(u16::from_le_bytes([pamat[6], pamat[7]]), 0xFFFF, "biela RGB565");
            }
        }
        // menší buffer – nič mimo pamäte
        let mut male = vec![0u8; 16 * 2];
        assert_eq!(zapis_platno(&p, &format_kms(kms::XRGB8888), &mut male, 16), 2);
    }

    #[test]
    fn h236_cierna_konzola_pri_starte() {
        use super::{konzola_len_seriova, konzola_obrazovky};
        for (meno, subor) in [
            ("cmdline.txt", include_str!("../../boot/cmdline.txt")),
            ("extlinux.conf", include_str!("../../boot/extlinux/extlinux.conf")),
            ("x96.conf", include_str!("../../boot/extlinux/x96.conf")),
            ("x96-100m.conf", include_str!("../../boot/extlinux/x96-100m.conf")),
            ("allwinner/extlinux.conf", include_str!("../../boot/allwinner/extlinux.conf")),
        ] {
            let riadok = subor
                .lines()
                .map(str::trim)
                .find_map(|r| r.strip_prefix("APPEND ").or((meno == "cmdline.txt").then_some(r)))
                .expect("parametre jadra");
            let p: Vec<&str> = riadok.split_whitespace().collect();
            for x in ["quiet", "loglevel=1", "vt.global_cursor_default=0", "logo.nologo", "rdinit=/init"] {
                assert!(p.contains(&x), "{meno}: chýba {x}");
            }
            assert!(
                !p.iter()
                    .any(|x| x.starts_with("console=tty") && x[11..].bytes().all(|b| b.is_ascii_digit()))
            );
            assert!(konzola_len_seriova(riadok), "{meno}: konzola len sériová");
        }
        // H245: firmvér RPi číta z cmdline.txt len prvý riadok
        assert_eq!(include_str!("../../boot/cmdline.txt").lines().count(), 1, "cmdline.txt – jeden riadok");
        assert!(!konzola_len_seriova("console=ttyAML0,115200 console=tty1 quiet"), "karta pred H236");
        assert!(konzola_len_seriova("console=tty1 console=ttyAML0,115200"));
        assert!(!konzola_len_seriova("quiet rdinit=/init"), "bez console= je konzolou obrazovka");
        assert!(konzola_len_seriova("console=serial0,115200 quiet"));
        assert!(konzola_obrazovky("(M) frame buffer device"));
        assert!(!konzola_obrazovky("(S) dummy device"));
    }

    /// **H355:** náhradná voľba `extlinux/x96-100m.conf` pre X96 so sieťou 100 Mb/s – kópia `x96.conf` (jadro,
    /// systém v pamäti, riadok jadra), len pevný popis `meson-sm1-x96-air.dtb` namiesto `FDTDIR`; na začiatku návod
    /// (premenovať na `x96.conf` po záloha pôvodného), len ASCII ako ostatné nastavenia zavádzača.
    #[test]
    fn h355_x96_100m_conf() {
        let gbit = include_str!("../../boot/extlinux/x96.conf");
        let m100 = include_str!("../../boot/extlinux/x96-100m.conf");
        let pole = |t: &str, k: &str| -> Vec<String> {
            t.lines()
                .map(str::trim)
                .filter(|r| !r.starts_with('#'))
                .filter_map(|r| r.split_once(' ').filter(|(a, _)| *a == k).map(|(_, b)| b.trim().to_string()))
                .collect()
        };
        for k in ["TIMEOUT", "DEFAULT", "LABEL", "LINUX", "INITRD", "APPEND"] {
            assert_eq!(pole(m100, k), pole(gbit, k), "{k}");
        }
        assert_eq!(pole(gbit, "FDTDIR"), ["/dtb"]);
        assert!(pole(m100, "FDTDIR").is_empty());
        assert_eq!(pole(m100, "FDT"), ["/dtb/amlogic/meson-sm1-x96-air.dtb"]);
        assert!(m100.is_ascii());
        let uvod: String = m100.lines().take_while(|r| r.starts_with('#')).collect::<Vec<_>>().join(" ");
        for x in ["100 Mb/s", "x96.conf", "premenujte", "H359", "x96-siet.txt", "x96-gbit.conf"] {
            assert!(uvod.contains(x), "úvod: chýba {x}");
        }
    }

    #[test]
    fn h38_velkost_pamate_konzoly_fbdev() {
        // fb_var_screeninfo: [0] xres, [1] yres, [2] xres_virtual, [3] yres_virtual, [6] bits_per_pixel
        let mut v = [0u32; 40];
        (v[0], v[1], v[2], v[3], v[6]) = (1920, 1080, 1920, 2160, 32);
        // stride zo sysfs má prednosť (zarovnaný riadok), inak šírka × bajty na bod
        assert_eq!(super::velkost_fb(&v, Some(7680)), 7680 * 2160);
        assert_eq!(super::velkost_fb(&v, Some(8192)), 8192 * 2160);
        assert_eq!(super::velkost_fb(&v, None), 1920 * 4 * 2160);
        (v[2], v[3], v[6]) = (1366, 768, 16);
        assert_eq!(super::velkost_fb(&v, None), 1366 * 2 * 768);
        // prázdny popis – nič sa nezapisuje
        assert_eq!(super::velkost_fb(&[0u32; 40], None), 0);
    }

    #[test]
    fn r238_vyklad_zamrznutia_po_spanku() {
        // Odroid C4 26. 11.: posledné riadky predošlého štartu
        let riadky: Vec<String> = [
            "console-ramoops-0: [    3.278941] Buffer I/O error on dev mmcblk0, logical block 0, async page read",
            "pmsg-ramoops-0: [2:14:20] tep: teplota 36.2 °C · pokus fáza 9 · obraz zapnutý · meranie beží (0✓) · úlohy na pozadí žiadne",
            "pmsg-ramoops-0: [2:15:21] tepelný pokus: hotový – ďalej bežný chladný režim",
            "pmsg-ramoops-0: [2:15:21] hlboký spánok jadier: zapnutý – PSCI 1.0, pôvodný formát, stav 0x00010000 – poistka na karte 5 min",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let v = vyklad_predosleho(&riadky).expect("výklad");
        assert!(v.contains("bez paniky"), "{v}");
        // R239: Odroid 27. 11. – detektor jadra zachytil neprebudené jadro
        let mut s_detektorom = riadky.clone();
        s_detektorom.insert(
            1,
            "console-ramoops-0: [ 8143.102451] watchdog: CPU2: Watchdog detected hard LOCKUP on cpu 3".into(),
        );
        let d = vyklad_predosleho(&s_detektorom).expect("výklad");
        assert!(d.contains("zachytilo zaseknutie") && d.contains("hard LOCKUP on cpu 3"), "{d}");
        assert!(d.contains("hneď po zapnutí hlbokého spánku"), "{d}");
        assert!(v.contains("hneď po zapnutí hlbokého spánku"), "{v}");
        assert!(v.contains("posledný tep: [2:14:20]"), "{v}");
        let mut s_panikou = riadky.clone();
        s_panikou.push("dmesg-ramoops-0: Kernel panic - not syncing: hung_task: blocked tasks".into());
        let pv = vyklad_predosleho(&s_panikou).expect("výklad");
        assert!(pv.contains("zachytilo zaseknutie") && pv.contains("hung_task"), "{pv}");
        assert!(vyklad_predosleho(&[]).is_none());
    }

    #[test]
    fn r238_tep_nevytlaci_riadky() {
        let mut v: Vec<String> = (0..10).map(|i| format!("[0:0{i}:00] riadok {i}")).collect();
        for i in 0..100 {
            v.push(format!("[1:{:02}:00] tep: {i}", i % 60));
        }
        v.push("[2:15:21] hlboký spánok jadier: zapnutý".into());
        let r: Vec<&str> = v.iter().map(|s| s.as_str()).collect();
        let vyber = posledne_riadky_s_blokmi(&r, 5, 0);
        assert_eq!(vyber.len(), 10);
        assert_eq!(vyber.iter().filter(|r| r.contains("] tep: ")).count(), 5);
        assert_eq!(vyber.last(), Some(&"[2:15:21] hlboký spánok jadier: zapnutý"));
        assert!(vyber.contains(&"[0:09:00] riadok 9"));
    }

    /// **H275:** blok dôkazu strážcu siete z pmsg prejde celý (aj 90 riadkov), posledných 25 riadkov mimo neho tiež
    /// (tep najviac 5); výklad predošlého štartu povie, že reštartoval strážca siete, nie strážny časovač.
    #[test]
    fn h275_blok_strazcu_v_predoslom_starte() {
        let mut v: Vec<String> = (0..40).map(|i| format!("[0:{:02}:00] riadok {i}", i % 60)).collect();
        let telo: Vec<String> = (0..90).map(|i| format!("jadro [ {i}.000] <6> riadok jadra {i}")).collect();
        v.extend(crate::strazca_siete::blok("0:42:10", "faza=restart", &telo).lines().map(String::from));
        for i in 0..20 {
            v.push(format!("[0:43:{i:02}] tep: {i}"));
        }
        v.push("[0:43:30] STRAZCA_SIETE restart: zberač bez odozvy 10 min · príjem stojí 600 s".into());
        v.push("[0:43:31] riadený reštart krabičky (H196): strážca siete (H275): …".into());
        let r: Vec<&str> = v.iter().map(|s| s.as_str()).collect();
        let vyber = posledne_riadky_s_blokmi(&r, 25, 300);
        assert_eq!(vyber.iter().filter(|x| x.contains("SIET| ")).count(), 90, "celý blok");
        assert!(
            vyber.iter().any(|x| x.contains("STRAZCA_SIETE zaciatok"))
                && vyber.iter().any(|x| x.contains("koniec"))
        );
        assert_eq!(vyber.iter().filter(|x| x.contains("] tep: ")).count(), 5);
        assert!(vyber.contains(&"[0:39:00] riadok 39") && !vyber.contains(&"[0:00:00] riadok 0"));
        let predosly: Vec<String> = vyber.iter().map(|x| format!("pmsg-ramoops-0: {x}")).collect();
        let t = vyklad_predosleho(&predosly).expect("výklad");
        assert!(t.contains("strážca siete (H275) reštartoval") && t.contains("príjem stojí 600 s"), "{t}");
        assert!(!t.contains("strážny časovač"), "{t}");
    }

    use super::*;

    #[test]
    fn hlasenia_klica_s_diakritikou() {
        assert_eq!(bez_escape("KL\\xc3\\x8d\\xc4\\x8c: perif\\xc3\\xa9rie"), "KLÍČ: periférie");
        // R245: stav dekodéra HEVC celý, ostatné riadky 200 znakov
        let dlhy = format!(
            "6,1,2,-;meson-vdec x: sklenik-hevc: poistka – stav 0x8; {}tok: parser 527",
            "a".repeat(300)
        );
        assert!(hlasenie_obrazu(&dlhy).is_some_and(|t| t.ends_with("tok: parser 527")));
        let iny = format!("6,1,2,-;meson-drm: {}", "b".repeat(300));
        assert!(hlasenie_obrazu(&iny).is_some_and(|t| t.chars().count() < 230));
        assert!(hlasenie_obrazu("6,10,3039000,-;KL\\xc3\\x8d\\xc4\\x8c: takt").is_some());
        // R256: pripojenie USB áno (rýchlosť pri pripojení), podrobnosti o zariadení nie
        assert!(
            hlasenie_obrazu("6,11,3039000,-;usb 1-2: new high-speed USB device number 2 using xhci-hcd")
                .is_some()
        );
        assert!(
            hlasenie_obrazu("6,12,3039000,-;xhci-hcd xhci-hcd.0.auto: Host supports USB 3.0 SuperSpeed")
                .is_some()
        );
        assert!(hlasenie_obrazu("6,13,3039000,-;usb 1-2: Product: Ultra").is_none());
        assert!(
            hlasenie_obrazu("6,14,3039000,-;usb-storage 1-2:1.0: USB Mass Storage device detected").is_none()
        );
    }

    #[test]
    fn r263_konektor_karty_vc4() {
        assert_eq!(konektor_vc4("vc4hdmi").as_deref(), Some("-HDMI-A-1"));
        assert_eq!(konektor_vc4("vc4hdmi0").as_deref(), Some("-HDMI-A-1"));
        assert_eq!(konektor_vc4("vc4hdmi1").as_deref(), Some("-HDMI-A-2"));
        assert_eq!(konektor_vc4("X96AIR"), None);
        assert_eq!(konektor_vc4("ODROIDC4"), None);
    }

    #[test]
    fn kontrolky_klavesnice() {
        // 53 °C = 5× Scroll Lock, 3× Caps Lock; 60 °C = 6× a jedno dlhé
        assert_eq!(teplota_v_bliknutiach(53.4), (5, 3));
        assert_eq!(teplota_v_bliknutiach(59.6), (6, 0));
        assert_eq!(teplota_v_bliknutiach(-3.0), (0, 0));
        assert_eq!(teplota_v_bliknutiach(140.0), (9, 9));
        // struct input_event: 2× long (čas) + typ + kód + hodnota
        let u = udalost_vstupu(0x11, LED_CAPS, 1);
        assert_eq!(u.len(), 2 * size_of::<core::ffi::c_long>() + 8);
        let o = 2 * size_of::<core::ffi::c_long>();
        assert_eq!(
            (u16::from_ne_bytes([u[o], u[o + 1]]), u16::from_ne_bytes([u[o + 2], u[o + 3]])),
            (0x11, 1)
        );
    }

    #[test]
    fn ethernet_bez_gigabitu() {
        // R126: 10/100 a gigabit (bity 0–5), samočinné dohodnutie, TP, MII, riadenie toku
        let ponuka = 0x3F | 1 << 6 | 1 << 7 | 1 << 9 | 1 << 13;
        let vsetko = 0x3F | 1 << 6 | 1 << 7 | 1 << 9 | 1 << 13;
        assert_eq!(sys::ponuka_do(vsetko, ponuka, 100), Some(0x0F | 1 << 6 | 1 << 7 | 1 << 9 | 1 << 13));
        assert_eq!(sys::ponuka_do(vsetko, 0x0F | 1 << 6, 100), None, "už bez gigabitu");
        assert_eq!(sys::ponuka_do(0x0F | 1 << 15, 0x0F | 1 << 15, 100), Some(0x0F), "aj 2,5 Gb/s preč");
        // R170: tri stupne
        assert_eq!(
            sys::ponuka_do(vsetko, 0x0F | 1 << 6, 10),
            Some(0x03 | 1 << 6),
            "10 Mb/s v hlbokom pokoji"
        );
        assert_eq!(sys::ponuka_do(vsetko, 0x03 | 1 << 6, 1000), Some(0x3F | 1 << 6), "späť s gigabitom");
        assert_eq!(sys::ponuka_do(0x30, 0x30, 10), None, "bez 10/100 by spojenie zaniklo");
    }

    #[test]
    fn vytazenie_z_proc_stat() {
        assert_eq!(rozloz_stat("cpu  100 0 50 800 50 0 0 0 0 0"), Some((1000, 850)));
        assert_eq!(rozloz_stat("cpu0 1 2 3 4 5"), None);
        assert_eq!(rozloz_stat("cpu  1 2"), None);
    }

    #[test]
    fn hlasenia_jadra_len_o_zariadeniach() {
        assert_eq!(
            dolezite_hlasenie(
                "3,812,4211000,-;mmc0: error -110 whilst initialising SD card\n SUBSYSTEM=mmc",
                4
            ),
            Some("mmc0: error -110 whilst initialising SD card".into())
        );
        assert_eq!(
            dolezite_hlasenie("4,900,9000000,-;platform ffe05000.mmc: deferred probe pending: regulator", 4),
            Some("platform ffe05000.mmc: deferred probe pending: regulator".into())
        );
        // informácie, cudzie témy a vlastné správy KLÍČA sa neukazujú
        assert_eq!(dolezite_hlasenie("6,1,1,-;usb 1-1: new high-speed USB device", 4), None);
        assert_eq!(dolezite_hlasenie("3,2,2,-;random: crng init done", 4), None);
        assert_eq!(dolezite_hlasenie("4,3,3,-;KLÍČ: usb", 4), None);
        // úroveň s príznakom zariadenia (facility) v horných bitoch
        assert!(dolezite_hlasenie("11,4,4,-;usb 1-1: device descriptor read/64, error -71", 4).is_some());
        // na RPi len chyby: varovanie ovládača USB pri štarte sa neukazuje
        assert_eq!(dolezite_hlasenie("4,6,6,-;WARN::dwc_otg_hcd_init:1074: FIQ DMA bounce buffers", 3), None);
        // neškodné hlásenie bezdrôtového prijímača sa na obrazovke neukáže, v správe áno (R122)
        let prijimac = "3,7,1500000,-;usbhid 1-1.3:1.1: couldn't find an input interrupt endpoint";
        assert_eq!(dolezite_hlasenie(prijimac, 4), None);
        assert_eq!(
            varovanie_jadra(prijimac).as_deref(),
            Some("[   1.500 s] chyba: usbhid 1-1.3:1.1: couldn't find an input interrupt endpoint")
        );
        assert_eq!(varovanie_jadra("6,1,1,-;usb 1-1: new high-speed USB device"), None);
        assert!(varovanie_jadra("4,2,2,-;random: warning").is_some_and(|t| t.contains("varovanie")));
        let dlhy = format!("3,5,5,-;usb {}", "x".repeat(200));
        assert_eq!(dolezite_hlasenie(&dlhy, 4).map(|t| t.chars().count()), Some(101));
    }
}

/// Riadok strážcu počas hybridu (F7): čas od štartu, teplota, výkon a strop taktu od strážcu, skutočný takt,
/// povolené jadrá, vyťaženie celého procesora; „ZAPARKOVANÉ“, ak strážca jadrá zaparkoval (R161).
fn riadok_strazcu_hybridu(
    bezi_s: u64,
    teplota: Option<f64>,
    u: &Uroven,
    takt_mhz: Option<u32>,
    vytazenie: Option<f64>,
    zaparkovane: bool,
) -> String {
    format!(
        "hybrid: strážca {} – teplota {} · výkon {:.0} % · takt {} / {} MHz · jadrá {} · vyťaženie {}{}",
        samomeranie::cas(bezi_s),
        teplota.map_or("–".into(), |t| format!("{t:.1} °C")),
        u.vykon * 100.0,
        u.takt_khz / 1000,
        takt_mhz.map_or("–".into(), |m| m.to_string()),
        u.jadra,
        vytazenie.map_or("–".into(), |v| format!("{:.0} %", v * 100.0)),
        if zaparkovane { " · ZAPARKOVANÉ" } else { "" }
    )
}

#[cfg(test)]
mod skusky_taktu_vpu {
    use super::TaktVpu;
    use std::time::Duration;

    /// **14. 12.:** po zvýšení taktu VPU prehrávačom hlavná slučka takt 10 s neznižuje (závod pri štarte filmu
    /// 13. 12. 20:00:09 na 02).
    #[test]
    fn takt_vpu_neznizi_hned_po_zvyseni_prehravacom() {
        assert!(TaktVpu::smie_znizit_po(None), "prehrávač takt nezvýšil");
        assert!(!TaktVpu::smie_znizit_po(Some(Duration::from_secs(1))));
        assert!(!TaktVpu::smie_znizit_po(Some(Duration::from_millis(9_999))));
        assert!(TaktVpu::smie_znizit_po(Some(TaktVpu::OCHRANA_PO_ZVYSENI)));
    }
}

#[cfg(test)]
mod skusky_strazcu_hybridu {
    use super::*;

    /// H277: rezerva voľnej pamäte jadra – 1/128 RAM v medziach 8–32 MB, nikdy menej, ako má jadro.
    #[test]
    fn h277_rezerva_pamate() {
        assert_eq!(rezerva_pamate_kb(3_800_000, 7_600), 29_687); // X96 Max Plus / C4 ~3,6 GiB
        assert_eq!(rezerva_pamate_kb(8_000_000, 11_000), 32 * 1024); // RPi 5 8 GB – strop
        assert_eq!(rezerva_pamate_kb(948_000, 3_800), 8 * 1024); // RPi 3 B+ 1 GB – spodok
        assert_eq!(rezerva_pamate_kb(948_000, 45_056), 45_056); // jadro má viac – bez zmeny
    }

    /// H302: nastavenia jadra pri štarte – riadok denníka (staré jadro bez io_uring_disabled a MGLRU).
    #[test]
    fn h302_riadok_nastaveni_jadra() {
        assert_eq!(NASTAVENIA_JADRA[0], ("/proc/sys/kernel/io_uring_disabled", "2", "io_uring_disabled=2"));
        let r = riadok_nastaveni_jadra(&[
            ("io_uring_disabled=2", false),
            ("THP=madvise", true),
            ("MGLRU=zapnuté", false),
        ]);
        assert_eq!(r, "jadro (H302): nastavené THP=madvise; jadro nemá io_uring_disabled=2, MGLRU=zapnuté");
        let r = riadok_nastaveni_jadra(&[("a", true)]);
        assert_eq!(r, "jadro (H302): nastavené a; jadro nemá nič");
    }

    #[test]
    fn riadok_strazcu_pocas_hybridu() {
        let u = Uroven { jadra: 1, takt_khz: 600_000, prikon: 0.2, vykon: 0.25 };
        let r = riadok_strazcu_hybridu(95, Some(41.26), &u, Some(600), Some(0.97), true);
        assert_eq!(
            r,
            "hybrid: strážca 1:35 – teplota 41.3 °C · výkon 25 % · takt 600 / 600 MHz · jadrá 1 · vyťaženie 97 % · ZAPARKOVANÉ"
        );
        let r = riadok_strazcu_hybridu(30, None, &u, None, None, false);
        assert!(r.ends_with("takt 600 / – MHz · jadrá 1 · vyťaženie –"), "{r}");
    }

    /// H70: prijímač IR (rc-core) podľa cesty zariadenia v sysfs – vstup pod triedou `rc`; klávesnica USB nie.
    #[test]
    fn h70_prijimac_ir_podla_cesty() {
        assert!(je_cesta_rc("/sys/devices/platform/soc/ff800000.bus/ff808000.ir/rc/rc0/input0"));
        assert!(je_cesta_rc("/sys/devices/virtual/rc/rc1/input5"));
        assert!(!je_cesta_rc("/sys/devices/platform/soc/usb/1-1/1-1:1.0/0003:046D:C31C.0001/input/input2"));
        assert!(!je_cesta_rc("/sys/devices/platform/gpio-keys/input/input1"));
        assert!(!je_cesta_rc("/sys/devices/virtual/input/input3"));
    }
}
