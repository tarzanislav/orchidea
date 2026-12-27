//! **H242 (vlastník 12. 12. 2026 11:07) – obrazovka Stav krabičky** (Domov → Systém → Stav krabičky; obrazovka C
//! `orchidea_tv::stav_krabicky`). Údaje zbiera len táto relácia – len kým je obrazovka otvorená:
//!
//! - **pri otvorení raz:** meno krabičky (meno zariadenia zo `SKLENIK.TXT`, ak je, a model dosky), doska (čip
//!   z `compatible`, jadrá z `/proc/cpuinfo`), verzia, obraz HDMI (režim a EDID Domova), cesta zvuku (voľba karty),
//!   posledná aktualizácia (štartér) a voľné miesto na karte a USB zariadení (vo vlákne – oddiel sa pripojí len
//!   na čas `statvfs`, USB len na čítanie; prvé kreslenie naň čaká najviac 1,5 s);
//! - **najviac raz za [`OBNOVA`] (10 s), len pri svietiacom obraze:** teplota (snímač), cieľ strážcu a takt
//!   (`/run/sklenik/teplo`, `cpufreq`), čas od štartu, RAM (`/proc/meminfo`), sieť (`sys/class/net`) a minútová
//!   história teploty a vyťaženia (`/run/sklenik/stav-historia` – plní ju krok strážcu v procese 1,
//!   [`crate::historia_stavu`]). Obrazovka sa prekreslí, len keď sa zobrazené hodnoty zmenili.
//!
//! **H470:** tlačidlo Nainštalovať teraz – stav aktualizácie z `/run/sklenik/aktualizacia` (zapisuje ho vlákno kanála
//! v procese 1 – `aktualizacia_pouzivatel::hned::SUBOR_STAVU`) pri každej obnove údajov; po potvrdení otázky na
//! obrazovke riadok `hned::RIADOK_INSTALUJ` správcovi systému.
//!
//! Po zatvorení nič nebeží (žiadne vlákno ani časovač). Do denníka len „otvorené / zatvorené“ – lokálna adresa IP je
//! len na obrazovke.

use super::{
    KoniecSetrica, KrokObrazu, Obrazovka, StavObrazu, VolbyTv, Vstup, kluce_vstupu, nt, prijmi, prijmi_do,
    setric_nad_relaciou, sys, zhasni_relaciu,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::stav_krabicky::{
    Aktualizacia, CestaZvuku, DruhUloziska, InstalaciaStavu, ObrazStavu, OdozvaStavu, SietStavu,
    StavKrabicky, UdajeStavu, Ulozisko,
};
use orchidea_vzhlad::miery::StupnicaTv;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Najkratší čas medzi dvoma obnoveniami údajov (vlastník: „prekreslí najviac raz za 10 s“).
pub(super) const OBNOVA: Duration = Duration::from_secs(10);
/// Bod pripojenia USB zariadenia pre `statvfs` (len na čítanie, hneď sa odpojí).
const BOD_USB: &str = "/run/tv-stav-usb";
/// H250: vlákno voľného miesta beží – najviac jedno naraz (opakované otváranie obrazovky ich nehromadí).
static MIESTO_BEZI: AtomicBool = AtomicBool::new(false);

/// Údaje, ktoré sa počas otvorenej obrazovky nemenia (zistia sa raz pri otvorení).
#[derive(Debug, Clone)]
struct Pevne {
    krabicka: String,
    doska: String,
    obraz: Option<ObrazStavu>,
    zvuk: Option<CestaZvuku>,
    aktualizacia: Aktualizacia,
    uloziska: Vec<Ulozisko>,
}

/// Čip z `/proc/device-tree/compatible` (reťazce oddelené nulou, posledný = SoC): známe mená, inak „Výrobca ČIP“.
pub(super) fn cip(compatible: &[u8]) -> Option<String> {
    let posledny = compatible
        .split(|b| *b == 0)
        .rfind(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).trim().to_string())?;
    let zname = [
        ("amlogic,sm1", "Amlogic S905X3"),
        ("amlogic,g12a", "Amlogic S905X2"),
        ("amlogic,g12b", "Amlogic S922X"),
        ("amlogic,gxl", "Amlogic S905X"),
        ("brcm,bcm2712", "Broadcom BCM2712"),
        ("brcm,bcm2711", "Broadcom BCM2711"),
        ("brcm,bcm2837", "Broadcom BCM2837"),
        ("brcm,bcm2836", "Broadcom BCM2836"),
        ("brcm,bcm2835", "Broadcom BCM2835"),
        ("allwinner,sun50i-h618", "Allwinner H618"),
        ("allwinner,sun50i-h616", "Allwinner H616"),
        ("allwinner,sun50i-h6", "Allwinner H6"),
    ];
    if let Some((_, m)) = zname.iter().find(|(k, _)| *k == posledny) {
        return Some(m.to_string());
    }
    let (vyrobca, cip) = posledny.split_once(',')?;
    let mut v = vyrobca.chars();
    let vyrobca: String = v.next().map(|c| c.to_uppercase().chain(v).collect()).unwrap_or_default();
    Some(format!("{vyrobca} {}", cip.to_uppercase()).chars().filter(|c| !c.is_control()).take(40).collect())
}

/// Jadrá z `/proc/cpuinfo`: „4× Cortex-A55“ (najčastejšia časť „CPU part“ ARM), inak „4 jadrá“ bez mena.
pub(super) fn jadra(cpuinfo: &str) -> Option<String> {
    let pocet = cpuinfo.lines().filter(|r| r.starts_with("processor")).count();
    if pocet == 0 {
        return None;
    }
    let mut casti: Vec<&str> = cpuinfo
        .lines()
        .filter_map(|r| r.strip_prefix("CPU part"))
        .filter_map(|r| r.split(':').nth(1))
        .map(str::trim)
        .collect();
    casti.sort_unstable();
    let najcastejsia = casti.chunk_by(|a, b| a == b).max_by_key(|s| s.len()).and_then(|s| s.first().copied());
    let meno = match najcastejsia {
        Some("0xb76") => "ARM1176",
        Some("0xc07") => "Cortex-A7",
        Some("0xd03") => "Cortex-A53",
        Some("0xd04") => "Cortex-A35",
        Some("0xd05") => "Cortex-A55",
        Some("0xd08") => "Cortex-A72",
        Some("0xd0b") => "Cortex-A76",
        _ => "",
    };
    Some(if meno.is_empty() { format!("{pocet}×") } else { format!("{pocet}× {meno}") })
}

/// Meno zariadenia (`SKLENIK.TXT` `meno=` → jadro): prázdne a predvolené mená jadra sa neukazujú.
fn meno_zariadenia() -> Option<String> {
    let m = std::fs::read_to_string("/proc/sys/kernel/hostname").ok()?;
    let m: String = m.trim().chars().filter(|c| !c.is_control()).take(32).collect();
    (!m.is_empty() && m != "(none)" && m != "localhost").then_some(m)
}

/// Voľné miesto oddielu `zariadenie` (pripojí ho len na čítanie do [`BOD_USB`], `statvfs`, odpojí).
fn miesto_usb(zariadenie: &str) -> Option<(u64, u64)> {
    let _ = std::fs::create_dir_all(BOD_USB);
    for typ in ["vfat", "exfat", "ntfs3", "ext4"] {
        let priznaky = sys::MS_RDONLY | sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC;
        // H432 (vedľajší nález): cudzí ext4 len na čítanie s `noload` – jadro inak môže prehrať žurnál a zapísať na disk (H327).
        let volby = if typ == "ext4" { super::VOLBY_EXT4_CITANIE } else { "" };
        if sys::pripoj_s_volbami(zariadenie, BOD_USB, typ, priznaky, volby).is_ok() {
            let r = sys::velkost_a_volne(BOD_USB).ok();
            let _ = sys::odpoj(BOD_USB);
            return r;
        }
    }
    None
}

/// Karta (nosič systému – na X96 spúšťací USB kľúč) a prvé ďalšie USB zariadenie s čitateľným oddielom.
fn uloziska() -> Vec<Ulozisko> {
    let mut v = Vec::new();
    if let Some(k) = crate::pocasie_domova::karta()
        && let Ok(o) = crate::s3::MiestoS3::otvor(&k)
        && let Ok((celkom, volne)) = sys::velkost_a_volne(&o.priecinok().to_string_lossy())
    {
        v.push(Ulozisko { druh: DruhUloziska::Karta, volne, celkom });
    }
    let nosic = crate::s3::disk_karty();
    for o in super::oddiely_usb() {
        let disk = o.trim_start_matches("/dev/").trim_end_matches(|c: char| c.is_ascii_digit());
        if nosic.as_deref() == Some(disk) {
            continue;
        }
        if let Some((celkom, volne)) = miesto_usb(&o) {
            v.push(Ulozisko { druh: DruhUloziska::Usb, volne, celkom });
            break;
        }
    }
    v
}

impl Pevne {
    fn zisti(o: &Obrazovka) -> Pevne {
        let model = nt::krabicka(&std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default());
        let krabicka = match meno_zariadenia() {
            Some(m) if !model.is_empty() => format!("{m} · {model}"),
            Some(m) => m,
            None => model,
        };
        let doska = [
            cip(&std::fs::read("/proc/device-tree/compatible").unwrap_or_default()),
            jadra(&std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let obraz = o.rezimy.get(o.rezim).map(|r| {
            let m = orchidea_vzhlad::miery::MeraniaObrazovky::z_edid_bloku(
                &o.edid,
                orchidea_vzhlad::miery::VelkostPisma::Bezne,
            );
            let palcov = match (m.sirka_cm, m.vyska_cm) {
                (Some(w), Some(h)) if w > 0 && h > 0 => {
                    Some(((w as f32).hypot(h as f32) / 2.54).round() as u16)
                }
                _ => None,
            };
            ObrazStavu { sirka: r.sirka, vyska: r.vyska, mhz: nt::obnovovanie_mhz(r), palcov }
        });
        let zvuk = Some(match super::volba_zvuku_karty() {
            // H331: výslovný priechod sa v stave krabičky ukáže ako Automaticky (priechod podľa EDID zapnutý)
            sklenik_karta::ZvukVystup::Automaticky | sklenik_karta::ZvukVystup::Priechod => {
                CestaZvuku::Automaticky
            }
            sklenik_karta::ZvukVystup::Stereo => CestaZvuku::Stereo,
            sklenik_karta::ZvukVystup::PriechodVypnuty => CestaZvuku::BezPriechodu,
        });
        let aktualizacia = match crate::aktualizacia::rezim() {
            crate::aktualizacia::Rezim::ZKarty => Aktualizacia::ZKarty,
            crate::aktualizacia::Rezim::Potvrdena(v) => Aktualizacia::Potvrdena(v),
            // 27. 12.: po potvrdení na karte už „potvrdená“ (nie „na skúške“ až do reštartu)
            crate::aktualizacia::Rezim::NaSkuske { verzia, .. }
                if crate::aktualizacia::potvrdena_na_karte() =>
            {
                Aktualizacia::Potvrdena(verzia)
            }
            crate::aktualizacia::Rezim::NaSkuske { verzia, .. } => Aktualizacia::NaSkuske(verzia),
        };
        Pevne { krabicka, doska, obraz, zvuk, aktualizacia, uloziska: Vec::new() }
    }
}

/// Najdlhšie čakanie na voľné miesto pred prvým kreslením (USB disk sa môže práve roztáčať) – potom sa obrazovka
/// nakreslí bez neho a miesto pribudne pri najbližšej obnove.
const CAKANIE_NA_MIESTO: Duration = Duration::from_millis(1500);

/// Hodnota `kluc=` z tepelného rozpočtu procesu 1 (`/run/sklenik/teplo`).
pub(super) fn z_rozpoctu(text: &str, kluc: &str) -> Option<f32> {
    text.lines().find_map(|r| r.strip_prefix(kluc)?.strip_prefix('=')?.trim().parse().ok())
}

/// Pamäť RAM z `/proc/meminfo`: (použitá, celková) v bajtoch – použitá = celková − dostupná.
pub(super) fn ram(meminfo: &str) -> Option<(u64, u64)> {
    let kb = |k: &str| -> Option<u64> {
        meminfo.lines().find_map(|r| r.strip_prefix(k)?.trim().trim_end_matches("kB").trim().parse().ok())
    };
    let celkom = kb("MemTotal:")?;
    let dostupna = kb("MemAvailable:").unwrap_or(0).min(celkom);
    // na 10 MB – obrazovka sa neprekresľuje pre každú stránku pamäte
    let zaokruhli = |b: u64| (b * 1024).div_ceil(10_000_000) * 10_000_000;
    Some((zaokruhli(celkom - dostupna), celkom * 1024))
}

/// **H470:** tlačidlo inštalácie zo stavu vlákna kanála (`/run` – v pamäti; bez súboru žiadne).
fn instalacia() -> Option<InstalaciaStavu> {
    use crate::aktualizacia_pouzivatel::hned::{self, Tlacidlo};
    let t = std::fs::read_to_string(hned::SUBOR_STAVU).ok()?;
    hned::tlacidlo_z_textu(&t).map(|t| match t {
        Tlacidlo::Nainstalovat(_) => InstalaciaStavu::Nainstalovat,
        Tlacidlo::Stiahnut(_) => InstalaciaStavu::Stiahnut,
    })
}

/// Živé údaje (každých [`OBNOVA`]) spolu s pevnými.
fn udaje(p: &Pevne, volby: &VolbyTv) -> UdajeStavu {
    let rozpocet = std::fs::read_to_string("/run/sklenik/teplo").unwrap_or_default();
    let od_startu_s = std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok())
        .map(|s| (s as u64) / 60 * 60);
    let takt_mhz = std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
        .ok()
        .and_then(|t| t.trim().parse::<u32>().ok())
        .map(|khz| khz / 1000);
    let s = nt::stav_siete(Path::new("/"), volby.wifi.as_deref());
    let siet = Some(match &s.pripojenie {
        orchidea_tv::nastavenia::Pripojenie::Ziadne => SietStavu::default(),
        orchidea_tv::nastavenia::Pripojenie::Ethernet { rychlost_mbit } => SietStavu {
            wifi: false,
            rychlost_mbs: *rychlost_mbit,
            pripojene: true,
            adresa: s.rozhranie.as_deref().and_then(nt::adresa_ipv4).map(|a| a.to_string()),
        },
        orchidea_tv::nastavenia::Pripojenie::Wifi { .. } => SietStavu {
            wifi: true,
            rychlost_mbs: None,
            pripojene: true,
            adresa: s.rozhranie.as_deref().and_then(nt::adresa_ipv4).map(|a| a.to_string()),
        },
    });
    let (teploty, vytazenia) = std::fs::read(crate::historia_stavu::SUBOR)
        .ok()
        .and_then(|b| crate::historia_stavu::z_bajtov(&b))
        .unwrap_or_default();
    UdajeStavu {
        krabicka: p.krabicka.clone(),
        doska: p.doska.clone(),
        verzia: crate::VERZIA.to_string(),
        od_startu_s,
        // celé stupne – obrazovka ukazuje celé (desatiny by prekresľovali bez zmeny obrazu)
        teplota_c: nt::teplota(Path::new("/")).map(f32::round),
        ciel_c: z_rozpoctu(&rozpocet, "ciel"),
        vytazenie: vytazenia.last().copied().flatten(),
        takt_mhz,
        ram: ram(&std::fs::read_to_string("/proc/meminfo").unwrap_or_default()),
        uloziska: p.uloziska.clone(),
        siet,
        obraz: p.obraz,
        zvuk: p.zvuk,
        aktualizacia: p.aktualizacia.clone(),
        instalacia: instalacia(),
        teploty,
        vytazenia,
    }
}

/// **Relácia Stav krabičky** nad Domovom – vlastná slučka: kreslenie pri otvorení, obnova údajov najviac raz za
/// [`OBNOVA`] pri svietiacom obraze, šetrič a zhasnutie ako ostatné relácie (H70, H173). Ostatné vstupy odloží do
/// `ine` pre Domov. Vráti `true`, ak správca systému zavrel vstup.
pub(super) fn relacia_stavu(
    o: &mut Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    v: &Vzhlad,
    volby: &VolbyTv,
    ine: &mut Vec<Vstup>,
) -> bool {
    o.meno = "Stav krabičky";
    let zaciatok = Instant::now();
    // voľné miesto vo vlákne (pripojenie karty a USB môže trvať – roztáčanie disku); hlavná slučka nečaká dlhšie
    // ako CAKANIE_NA_MIESTO, inak ho vezme pri najbližšej obnove (jedno vlákno na otvorenie, skončí samo)
    let (tx, miesto) = mpsc::channel();
    // H250: predošlé vlákno ešte beží (napr. zaseknuté pripojenie USB disku) – nové sa nespustí, obrazovka bez úložísk
    if MIESTO_BEZI.swap(true, Ordering::AcqRel) {
        drop(tx);
    } else if std::thread::Builder::new()
        .name("stav-miesto".into())
        .spawn(move || {
            let _ = sys::nizka_priorita();
            let _ = tx.send(uloziska());
            MIESTO_BEZI.store(false, Ordering::Release);
        })
        .is_err()
    {
        MIESTO_BEZI.store(false, Ordering::Release);
    }
    let mut pevne = Pevne::zisti(o);
    let mut caka_miesto = match miesto.recv_timeout(CAKANIE_NA_MIESTO) {
        Ok(u) => {
            pevne.uloziska = u;
            false
        }
        Err(_) => true,
    };
    let mut s = StavKrabicky::nova(st, udaje(&pevne, volby));
    o.prenes(&s.kresli(v, o.mierka));
    println!("TV stav krabičky: otvorené ({} ms)", zaciatok.elapsed().as_millis());
    let meno = o.meno;
    let mut dalsia = Instant::now() + OBNOVA;
    loop {
        let prijate = if o.obraz() == StavObrazu::Zapnuty {
            prijmi_do(vstup, dalsia.saturating_duration_since(Instant::now()).max(Duration::from_millis(20)))
        } else {
            prijmi(vstup).map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        match o.krok_obrazu(&prijate) {
            KrokObrazu::Spracuj => {}
            KrokObrazu::Nic => continue,
            KrokObrazu::Prebud => {
                s.nastav_udaje(udaje(&pevne, volby));
                dalsia = Instant::now() + OBNOVA;
                o.prenes(&s.kresli(v, o.mierka));
                o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                continue;
            }
            KrokObrazu::Setric => {
                match setric_nad_relaciou(o, st, v, vstup, "Stav krabičky", false) {
                    KoniecSetrica::Prebud { klaves } => {
                        o.meno = meno;
                        s.nastav_udaje(udaje(&pevne, volby));
                        dalsia = Instant::now() + OBNOVA;
                        o.prenes(&s.kresli(v, o.mierka));
                        o.zapni(klaves);
                    }
                    KoniecSetrica::Zhasnuty => {}
                    KoniecSetrica::KoniecVstupu => return true,
                }
                continue;
            }
            KrokObrazu::Zhasni(z) => {
                zhasni_relaciu(o, z, "Stav krabičky");
                continue;
            }
        }
        match prijate {
            Err(mpsc::RecvTimeoutError::Timeout) => {
                dalsia = Instant::now() + OBNOVA;
                if caka_miesto && let Ok(u) = miesto.try_recv() {
                    pevne.uloziska = u;
                    caka_miesto = false;
                }
                if s.nastav_udaje(udaje(&pevne, volby)) {
                    o.prenes(&s.kresli(v, o.mierka));
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => return true,
            // vybavené vyššie (H70 – `krok_obrazu`)
            Ok(Vstup::Obraz(_) | Vstup::Setric) => {}
            Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..))) => {
                let k = kluce_vstupu(&x, false, None);
                match k.first().map(|&k| s.kluc(k)) {
                    Some(OdozvaStavu::Zavriet) => {
                        println!("TV stav krabičky: zatvorené");
                        return false;
                    }
                    // H453: Skontrolovať teraz – žiadosť správcovi systému (tá istá cesta ako automatická
                    // kontrola H350), na obrazovke „Kontrolujem…“
                    Some(OdozvaStavu::Skontrolovat) => {
                        println!("{}", crate::aktualizacia_pouzivatel::rucna::RIADOK_ZIADOST);
                        println!("TV stav krabičky: Skontrolovať teraz (H453)");
                        o.prenes(&s.kresli(v, o.mierka));
                    }
                    // H470: Áno v otázke Nainštalovať teraz – žiadosť správcovi systému (vlákno kanála zapíše verziu,
                    // prípadne ju najprv stiahne, a krabička sa reštartuje); na obrazovke „Pripravujem inštaláciu…“
                    Some(OdozvaStavu::Nainstalovat) => {
                        println!("{}", crate::aktualizacia_pouzivatel::hned::RIADOK_INSTALUJ);
                        println!("TV stav krabičky: Nainštalovať teraz – potvrdené (H470)");
                        o.prenes(&s.kresli(v, o.mierka));
                    }
                    // Novinky (C), H470: zameranie, otázka, okno noviniek – prekresliť
                    Some(OdozvaStavu::Prekreslit) => o.prenes(&s.kresli(v, o.mierka)),
                    _ => {}
                }
            }
            // H453: výsledok ručnej kontroly – jedna veta (prekreslí sa len pri zmene); po zatvorení obrazovky sa
            // zahodí (výsledok je aj v denníku)
            Ok(Vstup::Aktualizacia(slovo)) => {
                println!("TV stav krabičky: výsledok kontroly aktualizácie {slovo} (H453)");
                if s.nastav_vysledok_kontroly(&slovo) {
                    o.prenes(&s.kresli(v, o.mierka));
                }
            }
            Ok(x) => ine.push(x),
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn cip_jadra_rozpocet_a_pamat() {
        assert_eq!(cip(b"hk1box,x96-max-plus\0amlogic,sm1\0").as_deref(), Some("Amlogic S905X3"));
        assert_eq!(cip(b"raspberrypi,4-model-b\0brcm,bcm2711\0").as_deref(), Some("Broadcom BCM2711"));
        assert_eq!(cip(b"x\0rockchip,rk3566\0").as_deref(), Some("Rockchip RK3566"));
        assert_eq!(cip(b""), None);
        let cpu = "processor\t: 0\nCPU part\t: 0xd05\n\nprocessor\t: 1\nCPU part\t: 0xd05\n\n\
                   processor\t: 2\nCPU part\t: 0xd05\n\nprocessor\t: 3\nCPU part\t: 0xd05\n";
        assert_eq!(jadra(cpu).as_deref(), Some("4× Cortex-A55"));
        assert_eq!(jadra("processor : 0\nprocessor : 1\n").as_deref(), Some("2×"));
        assert_eq!(jadra(""), None);
        let r = "vlakna=4\ntakt_khz=1908000\nciel=55\nteplota=48.2\n";
        assert_eq!(z_rozpoctu(r, "ciel"), Some(55.0));
        assert_eq!(z_rozpoctu(r, "teplota"), Some(48.2));
        assert_eq!(z_rozpoctu(r, "okolie"), None);
        let m = "MemTotal:        3884432 kB\nMemFree:          123 kB\nMemAvailable:    2884432 kB\n";
        let (pouzita, celkom) = ram(m).unwrap();
        assert_eq!(celkom, 3_884_432 * 1024);
        assert_eq!(pouzita % 10_000_000, 0);
        assert!((1_000_000 * 1024..1_000_000 * 1024 + 10_000_000).contains(&pouzita));
        assert_eq!(ram("nič"), None);
    }
}
