//! H81 (A, 8. 12. 2026): **meranie počas prehrávania filmu** – takt jadier procesora (cpufreq), zásah tepelného
//! strážcu (strop taktu `scaling_max_freq` pod najvyšším taktom čipu, vypnuté jadrá), čas procesora prehrávača
//! (`utime`/`stime` z `/proc/self/stat`, hlavné vlákno slučky z `/proc/thread-self/stat`), vyťaženie všetkých jadier
//! (`/proc/stat`) a práca jadra prehrávania (čítanie kontajnera, dekódovanie a zmiešanie zvuku –
//! [`orchidea_media::prehravanie::PracaJadra`]).
//!
//! Prečo: 02 X96 7. 12. (S3, priamy MKV H.264 1080p24, zvuk 5.1 → stereo): 693 zo 4062 snímok zahodených, teplota
//! 61,4 → 64,5 °C (strop X96 65 °C) a takt procesora denník nezapisoval – nedalo sa povedať, či snímky padali pre
//! výkon a teplo, alebo pre pretáčanie (posun zahodí snímky pred cieľom). Riadok každých [`USEK`]:
//!
//! ```text
//! FILM_TEPLO cast=usek|celok cas_s=<s> teplota=<od>-<do> takt_mhz=<min>/<priemer>/<max> strop_mhz=<najnižší>/<čipu>
//!   jadier=<najmenej>/<všetkých> strazca=ano|nie cpu_pct=<proces> hlavne_pct=<slučka> system_pct=<všetky jadrá>
//!   cpu_ms=<utime>/<stime> demux_ms=<n> demux_najviac_ms=<n> bez_udajov=<n> dekod_zvuku_ms=<n> zmiesanie_ms=<n>
//!   blokov_zvuku=<n> kol=<n> praca_ms=<n> kolo_najviac_ms=<n> osd_ms=<n> osd_najviac_ms=<n> posunov=<n>
//!   dekodovanych=<n> zobrazenych=<n>
//!   vynechanych=<n> bez_snimky=<n> pauza=ano|nie zahodenych=<n> zahodenych_posun=<n> zahodenych_plna=<n> zahodenych_dvojitych=<n>
//!   zahodenych_neznamych=<n> zahodenych_brana=<n> chladne=<úroveň>/<normál>|-
//! ```
//!
//! - `cast=usek` – za posledných ~30 s; `cast=celok` – za celý film (pred `FILM_VYSLEDOK`).
//! - `takt_mhz` zo vzoriek `scaling_cur_freq` (raz za [`VZORKA`]); `strop_mhz` najnižší `scaling_max_freq` (strážca
//!   KLÍČA alebo tepelná ochrana jadra) proti `cpuinfo_max_freq`; `strazca=ano`, keď strop alebo počet jadier
//!   klesol pod plný výkon.
//! - `cpu_pct` – čas procesora procesu prehrávača (všetky vlákna: slučka, sieť, dekodér zvuku) na jedno jadro;
//!   `hlavne_pct` – len vlákno slučky; `system_pct` – priemer všetkých jadier celého systému.
//! - `zmiesanie_ms` – prevod zvuku pre HDMI (pri 5.1 na stereo zmiešanie ITU-R BS.775, inak poradie kanálov).
//! - `praca_ms`, `kolo_najviac_ms` – čas slučky mimo čakania (`poll`); dlhé kolo = zmeškané obnovenie displeja.
//! - `osd_ms`, `osd_najviac_ms` – z toho kolo hostiteľa v slučke (S3: OSD, titulky, hlásenie priebehu; IPTV: číslo
//!   stanice, správa o zvuku, názov skladby ICY). Do H84 sa OSD a titulky S3 (do H85 aj OSD IPTV) pri každej zmene
//!   kreslili na celú rovinu 1920 × 1080 dvakrát (`argb_roviny`); od H84/H85 len zmenený výrez do trvalej roviny
//!   (`RovinaArgb`) – tu sa ukáže, koľko to trvá na krabičke. H87: meria aj slučka softvérového dekodéra
//!   (`prehravac_sw`, HEVC a H.264) – `FILM_TEPLO cast=usek` každých 30 s aj tam; doteraz mala `osd_ms=0`.
//! - `pauza` (H141, nález H140 D2) – v úseku bola pauza (začala, trvala alebo skončila): od H136 slučka v tichu pauzy
//!   nežiada udalosti obnovenia, takže `bez_snimky` takého úseku je nižšie ako pri hraní – strážca z neho základ
//!   obnovení bez snímky neberie.
//! - `zahodenych_posun` – snímky pred cieľom presného posunu (pretáčanie), `zahodenych_brana` – vedúce obrazy po
//!   bode prístupu (H74). Snímky, ktoré nestihli svoj čas, sú `vynechanych` (výkon), nie `zahodenych`.
//! - `chladne` (H86) – úroveň chladného prehrávania strážcu KLÍČA (`0` = dno, `<normál>` = bez obmedzenia) zo súboru
//!   [`crate::strazca::SUBOR_CHLADNEHO`]; `-` = chladné prehrávanie nebeží (vypnuté, softvérový dekodér). Strážca
//!   tento riadok číta (preposlaný hostiteľom) a podľa úseku strop zvýši alebo zníži.
//!
//! **H128 – cena procesora podľa častí** raz za [`USEK_CPU`] (každý druhý úsek), riadok hneď za `FILM_TEPLO`:
//!
//! ```text
//! FILM_CPU cas_s=<s> takt_mhz=<priemer> cpu_ms=<proces> zvuk_ms=<dekodér> prevod_ms=<HDMI> demux_ms=<n> osd_ms=<n>
//!   vlakna=<meno>:<ms>:<ms_jadra>/<meno>:<ms>:<ms_jadra>/…
//! ```
//!
//! - `cpu_ms` – čas procesora procesu (utime + stime) za úsek; `zvuk_ms`, `prevod_ms`, `demux_ms`, `osd_ms` – časti
//!   práce slučky (ako `dekod_zvuku_ms`, `zmiesanie_ms`, `demux_ms`, `osd_ms` v `FILM_TEPLO`, ale za ten istý úsek);
//! - `vlakna` – najdrahšie vlákna procesu (najviac [`VLAKIEN_CPU`], podľa mena z `/proc/self/task/*/stat`, vlákna
//!   s rovnakým menom spolu, len s nenulovým časom): slučka prehrávača, čítanie prúdu (sieť, TLS, HTTP), titulky;
//!   `<ms>` = utime + stime, `<ms_jadra>` = z toho stime (jadro – napr. príjem TCP a kopírovanie zo soketu).
//!   Delené taktom = podiel jadra: pri 1000 MHz je 600 ms za 60 s 1 % jadra.
//!
//! Chladný systém: vzorka = 4–6 malých súborov sysfs a procfs raz za sekundu, v slučke len porovnanie času; čas
//! vlákien = jeden malý súbor na vlákno raz za minútu.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use orchidea_media::prehravanie::PracaJadra;

/// Ako často `FILM_TEPLO cast=usek`.
pub const USEK: Duration = Duration::from_secs(30);
/// Ako často vzorka taktu, stropu, jadier a teploty.
pub const VZORKA: Duration = Duration::from_secs(1);
/// H128: `FILM_CPU` každý druhý úsek.
pub const USEK_CPU: Duration = Duration::from_secs(60);
/// H128: najviac vlákien v `FILM_CPU`.
const VLAKIEN_CPU: usize = 6;
/// `utime`/`stime` v `/proc/*/stat` sú v tikoch USER_HZ – v ABI Linuxu (arm, arm64, x86) vždy 100 za sekundu.
const TIK_MS: u64 = 10;

/// Čas procesora z `/proc/<pid>/stat` alebo `/proc/<pid>/task/<tid>/stat`: (`utime`, `stime`) v tikoch. Meno
/// procesu (pole 2) je v zátvorkách a môže obsahovať medzery aj zátvorky – polia sa čítajú za poslednou `)`.
pub fn cas_cpu(stat: &str) -> Option<(u64, u64)> {
    let za = &stat[stat.rfind(')')? + 1..];
    // za zátvorkou: pole 3 (stav) má index 0 → utime (pole 14) index 11, stime (pole 15) index 12
    let mut p = za.split_whitespace().skip(11);
    Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
}

/// Vyťaženie všetkých jadier z prvého riadku `/proc/stat` (`cpu  user nice system idle iowait irq softirq steal …`):
/// (zaneprázdnené, spolu) v tikoch. Hosť (guest) je už v `user`.
pub fn zataz_systemu(stat: &str) -> Option<(u64, u64)> {
    let riadok = stat.lines().next()?.strip_prefix("cpu ")?;
    let c: Vec<u64> = riadok.split_whitespace().take(8).map(|x| x.parse().unwrap_or(0)).collect();
    if c.len() < 4 {
        return None;
    }
    let pole = |i: usize| c.get(i).copied().unwrap_or(0);
    let necinne = pole(3) + pole(4);
    let zaneprazdnene = pole(0) + pole(1) + pole(2) + pole(5) + pole(6) + pole(7);
    Some((zaneprazdnene, zaneprazdnene + necinne))
}

/// H135: čas vlákna – (TID, meno, (utime, stime) v tikoch).
type CasVlakna = (u64, String, (u64, u64));

/// H128: čas procesora vlákien z obsahov `/proc/self/task/<tid>/stat`. **H135 (nález H134 d6):** po TID (pole 1),
/// nie po mene – (TID, meno vlákna, (utime, stime) v tikoch), zoradené podľa TID; súčet podľa mena až pri výpise
/// ([`vlakna_usek`]). Meno je pole 2 v zátvorkách (najviac 15 znakov, môže obsahovať medzery a zátvorky – berie sa
/// po poslednú `)`); znaky mimo písmen, číslic, `-` a `_` → `_`.
fn cas_vlakien<'a>(staty: impl IntoIterator<Item = &'a str>) -> Vec<CasVlakna> {
    let mut v: Vec<CasVlakna> = Vec::new();
    for stat in staty {
        let (Some(od), Some(do_)) = (stat.find('('), stat.rfind(')')) else { continue };
        let Some(cas) = cas_cpu(stat) else { continue };
        let Ok(tid) = stat[..od].trim().parse::<u64>() else { continue };
        let meno: String = stat[od + 1..do_.max(od + 1)]
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        if let Err(i) = v.binary_search_by_key(&tid, |x| x.0) {
            v.insert(i, (tid, meno, cas));
        }
    }
    v
}

/// H128: najdrahšie vlákna za úsek – `meno:ms:ms_jadra/…`, najviac [`VLAKIEN_CPU`], bez nulových; nič = `-`.
/// **H135 (nález H134 d6):** rozdiel po TID – vlákno, ktoré medzi vzorkami vzniklo (aj s menom skončeného), od nuly;
/// TID použité znova (iné meno alebo menší čas) tiež od nuly; skončené vlákno sa nepočíta (jeho čas po `od` sa už
/// nedá zistiť). Vlákna s rovnakým menom sa sčítajú až potom (predtým súčet podľa mena – skončené vlákno zrušilo
/// čas nového).
fn vlakna_usek(od: &[CasVlakna], po: &[CasVlakna]) -> String {
    let mut podla_mena: Vec<(&str, u64, u64)> = Vec::new();
    for (tid, m, (u, s)) in po {
        let (pu, ps) = match od.binary_search_by_key(tid, |x| x.0) {
            Ok(i) if od[i].1 == *m && od[i].2.0 <= *u && od[i].2.1 <= *s => od[i].2,
            _ => (0, 0),
        };
        let (du, ds) = (u - pu, s - ps);
        match podla_mena.iter_mut().find(|x| x.0 == m.as_str()) {
            Some(x) => (x.1, x.2) = (x.1 + du, x.2 + ds),
            None => podla_mena.push((m.as_str(), du, ds)),
        }
    }
    let mut d: Vec<(&str, u64, u64)> = podla_mena
        .into_iter()
        .map(|(m, du, ds)| (m, (du + ds) * TIK_MS, ds * TIK_MS))
        .filter(|&(_, ms, _)| ms > 0)
        .collect();
    d.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let casti: Vec<String> =
        d.iter().take(VLAKIEN_CPU).map(|(m, ms, jadro)| format!("{m}:{ms}:{jadro}")).collect();
    if casti.is_empty() { "-".to_string() } else { casti.join("/") }
}

/// Počet jadier zo zoznamu sysfs (`0-3`, `0,2-3`, `0`).
pub fn pocet_jadier(zoznam: &str) -> u32 {
    zoznam
        .trim()
        .split(',')
        .filter(|c| !c.is_empty())
        .map(|c| match c.split_once('-') {
            Some((a, b)) => match (a.parse::<u32>(), b.parse::<u32>()) {
                (Ok(a), Ok(b)) if b >= a => b - a + 1,
                _ => 0,
            },
            None => u32::from(c.parse::<u32>().is_ok()),
        })
        .sum()
}

fn citaj(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok()
}

fn cislo(p: &Path) -> Option<u64> {
    citaj(p)?.trim().parse().ok()
}

/// Počítadlá filmu z prehrávača (kumulatívne od začiatku) – rozdiel za úsek ide do riadku.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PoctyFilmu {
    pub posunov: u64,
    pub dekodovanych: u64,
    pub zobrazenych: u64,
    pub vynechanych: u64,
    pub bez_snimky: u64,
    /// všetky zahodené pri príchode z dekodéra (`Vysledok::zahodenych` – brána H74 aj jadro prehrávania)
    pub zahodenych: u64,
    /// **H141 (nález H140 D2):** počet páuz (príkaz Pauza) od začiatku filmu
    pub pauz: u64,
    /// H141: prehrávanie práve stojí v pauze (v rozdiele za úsek: na začiatku alebo na konci úseku)
    pub pauza: bool,
}

impl PoctyFilmu {
    fn minus(self, o: PoctyFilmu) -> PoctyFilmu {
        PoctyFilmu {
            posunov: self.posunov.saturating_sub(o.posunov),
            dekodovanych: self.dekodovanych.saturating_sub(o.dekodovanych),
            zobrazenych: self.zobrazenych.saturating_sub(o.zobrazenych),
            vynechanych: self.vynechanych.saturating_sub(o.vynechanych),
            bez_snimky: self.bez_snimky.saturating_sub(o.bez_snimky),
            zahodenych: self.zahodenych.saturating_sub(o.zahodenych),
            pauz: self.pauz.saturating_sub(o.pauz),
            pauza: self.pauza || o.pauza,
        }
    }

    /// **H141 (nález H140 D2):** v úseku (rozdiel [`PoctyFilmu::minus`]) bola pauza – začala, trvala alebo skončila.
    fn s_pauzou(self) -> bool {
        self.pauz > 0 || self.pauza
    }
}

fn praca_minus(a: PracaJadra, b: PracaJadra) -> PracaJadra {
    PracaJadra {
        demux_ns: a.demux_ns.saturating_sub(b.demux_ns),
        // najdlhšie volanie je od začiatku filmu – v úseku sa berie z úseku samostatne ([`Usek::demux_najviac_ns`])
        demux_najviac_ns: a.demux_najviac_ns,
        paketov: a.paketov.saturating_sub(b.paketov),
        bez_udajov: a.bez_udajov.saturating_sub(b.bez_udajov),
        dekodovanie_zvuku_ns: a.dekodovanie_zvuku_ns.saturating_sub(b.dekodovanie_zvuku_ns),
        prevod_zvuku_ns: a.prevod_zvuku_ns.saturating_sub(b.prevod_zvuku_ns),
        blokov_zvuku: a.blokov_zvuku.saturating_sub(b.blokov_zvuku),
        zahodenych_pred_cielom: a.zahodenych_pred_cielom.saturating_sub(b.zahodenych_pred_cielom),
        zahodenych_plna_fronta: a.zahodenych_plna_fronta.saturating_sub(b.zahodenych_plna_fronta),
        zahodenych_dvojitych: a.zahodenych_dvojitych.saturating_sub(b.zahodenych_dvojitych),
        zahodenych_neznamych: a.zahodenych_neznamych.saturating_sub(b.zahodenych_neznamych),
    }
}

/// Stav kumulatívnych počítadiel v okamihu (začiatok úseku alebo filmu).
#[derive(Debug, Clone, Copy)]
struct Snimok {
    cas: Instant,
    cpu: Option<(u64, u64)>,
    hlavne: Option<(u64, u64)>,
    system: Option<(u64, u64)>,
    praca: PracaJadra,
    film: PoctyFilmu,
    kol: u64,
    praca_slucky_ns: u64,
    hostitel_ns: u64,
}

/// Vzorky taktu, stropu, jadier a teploty v úseku (alebo za celý film) a najdlhšie kolo slučky.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Usek {
    pub takt_min_khz: Option<u64>,
    pub takt_max_khz: Option<u64>,
    takt_sucet_khz: u64,
    takt_vzoriek: u64,
    pub strop_min_khz: Option<u64>,
    pub jadier_min: Option<u32>,
    pub teplota: (Option<f64>, Option<f64>),
    pub kolo_najviac_ns: u64,
    pub demux_najviac_ns: u64,
    pub hostitel_najviac_ns: u64,
}

impl Usek {
    fn pridaj(&mut self, v: &Vzorka) {
        if let Some(t) = v.takt_khz {
            self.takt_min_khz = Some(self.takt_min_khz.map_or(t, |m| m.min(t)));
            self.takt_max_khz = Some(self.takt_max_khz.map_or(t, |m| m.max(t)));
            self.takt_sucet_khz += t;
            self.takt_vzoriek += 1;
        }
        if let Some(s) = v.strop_khz {
            self.strop_min_khz = Some(self.strop_min_khz.map_or(s, |m| m.min(s)));
        }
        if let Some(j) = v.jadier {
            self.jadier_min = Some(self.jadier_min.map_or(j, |m| m.min(j)));
        }
        if let Some(t) = v.teplota {
            self.teplota.0 = Some(self.teplota.0.map_or(t, |m| m.min(t)));
            self.teplota.1 = Some(self.teplota.1.map_or(t, |m| m.max(t)));
        }
    }

    pub fn takt_priemer_khz(&self) -> Option<u64> {
        (self.takt_vzoriek > 0).then(|| self.takt_sucet_khz / self.takt_vzoriek)
    }
}

/// Jedna vzorka zo sysfs: najvyšší terajší takt spomedzi skupín jadier, najnižší strop, zapnuté jadrá, teplota.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vzorka {
    pub takt_khz: Option<u64>,
    pub strop_khz: Option<u64>,
    pub jadier: Option<u32>,
    pub teplota: Option<f64>,
}

/// Meranie jedného filmu (vytvára ho prehrávač pred slučkou, volá [`MeranieFilmu::kolo`] v každom kole).
pub struct MeranieFilmu {
    koren: PathBuf,
    /// adresáre skupín jadier cpufreq (`…/cpufreq/policy*`)
    politiky: Vec<PathBuf>,
    /// najvyšší takt čipu (`cpuinfo_max_freq`) a všetky jadrá (`present`)
    takt_cipu_khz: Option<u64>,
    jadier: Option<u32>,
    film: Snimok,
    usek_od: Snimok,
    usek: Usek,
    celok: Usek,
    posledna_vzorka: Option<Instant>,
    kol: u64,
    praca_slucky_ns: u64,
    hostitel_ns: u64,
    /// H128: začiatok úseku `FILM_CPU`, čas vlákien vtedy a súčet taktu vzoriek úseku
    cpu_od: Snimok,
    vlakna_od: Vec<CasVlakna>,
    cpu_takt: (u64, u64),
}

impl MeranieFilmu {
    /// Meranie so systémovými súbormi (`/sys`, `/proc`).
    pub fn nove(teraz: Instant, praca: PracaJadra, film: PoctyFilmu) -> MeranieFilmu {
        MeranieFilmu::s_korenom(Path::new("/"), teraz, praca, film)
    }

    /// Meranie so súbormi pod `koren` (skúšky: ukážkové `/proc` a `/sys`).
    pub fn s_korenom(koren: &Path, teraz: Instant, praca: PracaJadra, film: PoctyFilmu) -> MeranieFilmu {
        let cpu = koren.join("sys/devices/system/cpu");
        let mut politiky: Vec<PathBuf> = std::fs::read_dir(cpu.join("cpufreq"))
            .map(|d| {
                d.flatten()
                    .map(|z| z.path())
                    .filter(|p| p.file_name().is_some_and(|m| m.to_string_lossy().starts_with("policy")))
                    .collect()
            })
            .unwrap_or_default();
        politiky.sort();
        let takt_cipu_khz = politiky.iter().filter_map(|p| cislo(&p.join("cpuinfo_max_freq"))).max();
        let jadier = citaj(&cpu.join("present")).map(|t| pocet_jadier(&t)).filter(|&n| n > 0);
        let mut m = MeranieFilmu {
            koren: koren.to_path_buf(),
            politiky,
            takt_cipu_khz,
            jadier,
            film: Snimok {
                cas: teraz,
                cpu: None,
                hlavne: None,
                system: None,
                praca,
                film,
                kol: 0,
                praca_slucky_ns: 0,
                hostitel_ns: 0,
            },
            usek_od: Snimok {
                cas: teraz,
                cpu: None,
                hlavne: None,
                system: None,
                praca,
                film,
                kol: 0,
                praca_slucky_ns: 0,
                hostitel_ns: 0,
            },
            usek: Usek::default(),
            celok: Usek::default(),
            posledna_vzorka: None,
            kol: 0,
            praca_slucky_ns: 0,
            hostitel_ns: 0,
            cpu_od: Snimok {
                cas: teraz,
                cpu: None,
                hlavne: None,
                system: None,
                praca,
                film,
                kol: 0,
                praca_slucky_ns: 0,
                hostitel_ns: 0,
            },
            vlakna_od: Vec::new(),
            cpu_takt: (0, 0),
        };
        let s = m.snimok(teraz, praca, film);
        m.film = s;
        m.usek_od = s;
        m.cpu_od = s;
        m.vlakna_od = m.vlakna();
        m
    }

    /// H128: čas vlákien procesu teraz (jeden malý súbor na vlákno). H135: meno skrátené jadrom uprostred
    /// viacbajtového znaku nevadí (bajty → text s náhradou; predtým sa také vlákno ticho vynechalo).
    fn vlakna(&self) -> Vec<CasVlakna> {
        let staty: Vec<String> = std::fs::read_dir(self.koren.join("proc/self/task"))
            .map(|d| {
                d.flatten()
                    .filter_map(|z| std::fs::read(z.path().join("stat")).ok())
                    .map(|b| String::from_utf8_lossy(&b).into_owned())
                    .collect()
            })
            .unwrap_or_default();
        cas_vlakien(staty.iter().map(String::as_str))
    }

    /// H128: riadok `FILM_CPU` za úsek od `cpu_od` po `po` (pozri hlavičku modulu).
    fn riadok_cpu(&self, po: &Snimok, vlakna: &[CasVlakna]) -> String {
        let p = praca_minus(po.praca, self.cpu_od.praca);
        let ms = |ns: u64| ns / 1_000_000;
        let cpu_ms = self.cpu_od.cpu.zip(po.cpu).map_or("-".to_string(), |((u0, s0), (u1, s1))| {
            ((u1.saturating_sub(u0) + s1.saturating_sub(s0)) * TIK_MS).to_string()
        });
        format!(
            "FILM_CPU cas_s={:.0} takt_mhz={} cpu_ms={cpu_ms} zvuk_ms={} prevod_ms={} demux_ms={} osd_ms={} vlakna={}",
            po.cas.duration_since(self.cpu_od.cas).as_secs_f64(),
            self.cpu_takt.0.checked_div(self.cpu_takt.1).map_or("-".to_string(), |k| (k / 1000).to_string()),
            ms(p.dekodovanie_zvuku_ns),
            ms(p.prevod_zvuku_ns),
            ms(p.demux_ns),
            ms(po.hostitel_ns.saturating_sub(self.cpu_od.hostitel_ns)),
            vlakna_usek(&self.vlakna_od, vlakna),
        )
    }

    fn snimok(&self, teraz: Instant, praca: PracaJadra, film: PoctyFilmu) -> Snimok {
        let proc_ = self.koren.join("proc");
        Snimok {
            cas: teraz,
            cpu: citaj(&proc_.join("self/stat")).and_then(|t| cas_cpu(&t)),
            hlavne: citaj(&proc_.join("thread-self/stat")).and_then(|t| cas_cpu(&t)),
            system: citaj(&proc_.join("stat")).and_then(|t| zataz_systemu(&t)),
            praca,
            film,
            kol: self.kol,
            praca_slucky_ns: self.praca_slucky_ns,
            hostitel_ns: self.hostitel_ns,
        }
    }

    /// Vzorka sysfs teraz.
    pub fn vzorka(&self) -> Vzorka {
        let takt_khz = self.politiky.iter().filter_map(|p| cislo(&p.join("scaling_cur_freq"))).max();
        let strop_khz = self.politiky.iter().filter_map(|p| cislo(&p.join("scaling_max_freq"))).min();
        let jadier = citaj(&self.koren.join("sys/devices/system/cpu/online")).map(|t| pocet_jadier(&t));
        let teplota =
            cislo(&self.koren.join("sys/class/thermal/thermal_zone0/temp")).map(|m| m as f64 / 1000.0);
        Vzorka { takt_khz, strop_khz, jadier, teplota }
    }

    /// Jedno kolo slučky prehrávača trvalo `praca` mimo čakania.
    pub fn kolo_slucky(&mut self, praca: Duration) {
        let ns = praca.as_nanos().min(u64::MAX as u128) as u64;
        self.kol += 1;
        self.praca_slucky_ns += ns;
        self.usek.kolo_najviac_ns = self.usek.kolo_najviac_ns.max(ns);
        self.celok.kolo_najviac_ns = self.celok.kolo_najviac_ns.max(ns);
    }

    /// Kolo hostiteľa (S3: OSD, titulky, hlásenie) trvalo `d` – časť práce kola.
    pub fn hostitel(&mut self, d: Duration) {
        let ns = d.as_nanos().min(u64::MAX as u128) as u64;
        self.hostitel_ns += ns;
        self.usek.hostitel_najviac_ns = self.usek.hostitel_najviac_ns.max(ns);
        self.celok.hostitel_najviac_ns = self.celok.hostitel_najviac_ns.max(ns);
    }

    /// V každom kole slučky: vzorka raz za [`VZORKA`], riadok `FILM_TEPLO cast=usek` raz za [`USEK`] (vráti ho).
    /// Počty filmu (`film`) sa zistia len pri riadku.
    pub fn kolo(
        &mut self,
        teraz: Instant,
        praca: PracaJadra,
        film: impl FnOnce() -> PoctyFilmu,
    ) -> Option<String> {
        if self.posledna_vzorka.is_none_or(|t| teraz.duration_since(t) >= VZORKA) {
            self.posledna_vzorka = Some(teraz);
            let v = self.vzorka();
            self.usek.pridaj(&v);
            self.celok.pridaj(&v);
            if let Some(t) = v.takt_khz {
                self.cpu_takt = (self.cpu_takt.0 + t, self.cpu_takt.1 + 1);
            }
        }
        // najdlhšie čítanie paketu v úseku: najdlhšie od začiatku sa zmenilo → bolo v tomto úseku
        if praca.demux_najviac_ns > self.usek_od.praca.demux_najviac_ns {
            self.usek.demux_najviac_ns = praca.demux_najviac_ns;
        }
        self.celok.demux_najviac_ns = praca.demux_najviac_ns;
        if teraz.duration_since(self.usek_od.cas) < USEK {
            return None;
        }
        let s = self.snimok(teraz, praca, film());
        let mut r = self.riadok("usek", &self.usek_od, &s, &self.usek);
        self.usek_od = s;
        self.usek = Usek::default();
        // H128: každý druhý úsek aj `FILM_CPU` (samostatný riadok výstupu prehrávača)
        if teraz.duration_since(self.cpu_od.cas) + USEK / 2 >= USEK_CPU {
            let vlakna = self.vlakna();
            r.push('\n');
            r.push_str(&self.riadok_cpu(&s, &vlakna));
            self.cpu_od = s;
            self.vlakna_od = vlakna;
            self.cpu_takt = (0, 0);
        }
        Some(r)
    }

    /// Koniec filmu: riadok `FILM_TEPLO cast=celok` za celý film a súhrn do `FILM_VYSLEDOK`.
    pub fn koniec(&mut self, teraz: Instant, praca: PracaJadra, film: PoctyFilmu) -> (String, SuhrnZataze) {
        let v = self.vzorka();
        self.celok.pridaj(&v);
        self.celok.demux_najviac_ns = praca.demux_najviac_ns;
        let s = self.snimok(teraz, praca, film);
        let riadok = self.riadok("celok", &self.film, &s, &self.celok);
        let suhrn = SuhrnZataze {
            takt_mhz: self
                .celok
                .takt_min_khz
                .zip(self.celok.takt_priemer_khz())
                .zip(self.celok.takt_max_khz)
                .map(|((a, b), c)| (a / 1000, b / 1000, c / 1000)),
            strazca: self.zasah(&self.celok),
            cpu_pct: pct_cpu(self.film.cpu, s.cpu, s.cas.duration_since(self.film.cas)),
        };
        (riadok, suhrn)
    }

    /// Strážca (alebo tepelná ochrana jadra) znížil strop taktu pod takt čipu alebo vypol jadrá; `None` = nevedno.
    fn zasah(&self, u: &Usek) -> Option<bool> {
        let strop = self.takt_cipu_khz.zip(u.strop_min_khz).map(|(cip, s)| s < cip);
        let jadra = self.jadier.zip(u.jadier_min).map(|(vsetky, j)| j < vsetky);
        match (strop, jadra) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(false) || b.unwrap_or(false)),
        }
    }

    fn riadok(&self, cast: &str, od: &Snimok, po: &Snimok, u: &Usek) -> String {
        let trvanie = po.cas.duration_since(od.cas);
        let mhz = |k: Option<u64>| k.map_or("-".to_string(), |k| (k / 1000).to_string());
        let t = |x: Option<f64>| x.map_or("?".to_string(), |t| format!("{t:.1}"));
        let pct = |x: Option<f64>| x.map_or("-".to_string(), |p| format!("{p:.0}"));
        let p = praca_minus(po.praca, od.praca);
        let f = po.film.minus(od.film);
        let ms = |ns: u64| ns / 1_000_000;
        let cpu_ms = od.cpu.zip(po.cpu).map_or("-".to_string(), |((u0, s0), (u1, s1))| {
            format!("{}/{}", u1.saturating_sub(u0) * TIK_MS, s1.saturating_sub(s0) * TIK_MS)
        });
        let system_pct = od.system.zip(po.system).and_then(|((b0, c0), (b1, c1))| {
            let spolu = c1.saturating_sub(c0);
            (spolu > 0).then(|| b1.saturating_sub(b0) as f64 * 100.0 / spolu as f64)
        });
        let zahodene_jadrom = p.zahodenych_pred_cielom
            + p.zahodenych_plna_fronta
            + p.zahodenych_dvojitych
            + p.zahodenych_neznamych;
        format!(
            "FILM_TEPLO cast={cast} cas_s={:.0} teplota={}-{} takt_mhz={}/{}/{} strop_mhz={}/{} jadier={}/{} \
             strazca={} cpu_pct={} hlavne_pct={} system_pct={} cpu_ms={cpu_ms} demux_ms={} demux_najviac_ms={} \
             bez_udajov={} dekod_zvuku_ms={} zmiesanie_ms={} blokov_zvuku={} kol={} praca_ms={} \
             kolo_najviac_ms={} osd_ms={} osd_najviac_ms={} posunov={} dekodovanych={} zobrazenych={} vynechanych={} bez_snimky={} \
             pauza={} zahodenych={} zahodenych_posun={} zahodenych_plna={} zahodenych_dvojitych={} zahodenych_neznamych={} \
             zahodenych_brana={} chladne={}",
            trvanie.as_secs_f64(),
            t(u.teplota.0),
            t(u.teplota.1),
            mhz(u.takt_min_khz),
            mhz(u.takt_priemer_khz()),
            mhz(u.takt_max_khz),
            mhz(u.strop_min_khz),
            mhz(self.takt_cipu_khz),
            u.jadier_min.map_or("-".to_string(), |j| j.to_string()),
            self.jadier.map_or("-".to_string(), |j| j.to_string()),
            match self.zasah(u) {
                Some(true) => "ano",
                Some(false) => "nie",
                None => "-",
            },
            pct(pct_cpu(od.cpu, po.cpu, trvanie)),
            pct(pct_cpu(od.hlavne, po.hlavne, trvanie)),
            pct(system_pct),
            ms(p.demux_ns),
            ms(u.demux_najviac_ns),
            p.bez_udajov,
            ms(p.dekodovanie_zvuku_ns),
            ms(p.prevod_zvuku_ns),
            p.blokov_zvuku,
            po.kol.saturating_sub(od.kol),
            ms(po.praca_slucky_ns.saturating_sub(od.praca_slucky_ns)),
            ms(u.kolo_najviac_ns),
            ms(po.hostitel_ns.saturating_sub(od.hostitel_ns)),
            ms(u.hostitel_najviac_ns),
            f.posunov,
            f.dekodovanych,
            f.zobrazenych,
            f.vynechanych,
            f.bez_snimky,
            if f.s_pauzou() { "ano" } else { "nie" },
            f.zahodenych,
            p.zahodenych_pred_cielom,
            p.zahodenych_plna_fronta,
            p.zahodenych_dvojitych,
            p.zahodenych_neznamych,
            f.zahodenych.saturating_sub(zahodene_jadrom),
            self.chladne(),
        )
    }

    /// H86: úroveň chladného prehrávania zo súboru strážcu (`<úroveň>/<normál>`), inak `-`. Do riadku ide len tvar
    /// dvoch čísel – nič iné zo súboru.
    fn chladne(&self) -> String {
        citaj(&self.koren.join(crate::strazca::SUBOR_CHLADNEHO))
            .map(|t| t.trim().to_string())
            .filter(|t| {
                t.split_once('/').is_some_and(|(a, b)| {
                    [a, b]
                        .iter()
                        .all(|x| !x.is_empty() && x.len() <= 3 && x.bytes().all(|c| c.is_ascii_digit()))
                })
            })
            .unwrap_or_else(|| "-".to_string())
    }
}

/// Percento jedného jadra: čas procesora (tiky) za `trvanie`.
fn pct_cpu(od: Option<(u64, u64)>, po: Option<(u64, u64)>, trvanie: Duration) -> Option<f64> {
    let ((u0, s0), (u1, s1)) = od.zip(po)?;
    let ms = trvanie.as_millis() as f64;
    let cpu_ms = (u1.saturating_sub(u0) + s1.saturating_sub(s0)) * TIK_MS;
    (ms > 0.0).then(|| cpu_ms as f64 * 100.0 / ms)
}

/// Súhrn záťaže za film do `FILM_VYSLEDOK` (` takt_mhz=<min>/<priemer>/<max> strazca=ano|nie cpu_pct=<n>`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SuhrnZataze {
    pub takt_mhz: Option<(u64, u64, u64)>,
    pub strazca: Option<bool>,
    pub cpu_pct: Option<f64>,
}

impl SuhrnZataze {
    /// Polia do `FILM_VYSLEDOK` (s medzerou na začiatku).
    pub fn polia(&self) -> String {
        format!(
            " takt_mhz={} strazca={} cpu_pct={}",
            self.takt_mhz.map_or("-".to_string(), |(a, b, c)| format!("{a}/{b}/{c}")),
            match self.strazca {
                Some(true) => "ano",
                Some(false) => "nie",
                None => "-",
            },
            self.cpu_pct.map_or("-".to_string(), |p| format!("{p:.0}")),
        )
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Ukážkové `/proc/self/stat` (meno s medzerou a zátvorkou ako `klic --prehraj` s menom vlákna).
    const STAT_PROCESU: &str = "1234 (klic (prehr) x) S 1 1234 1234 0 -1 4194560 2163 0 0 0 \
        7340 615 0 0 20 0 5 0 4171 123456789 2345 18446744073709551615 1 1 0 0 0 0 0 0 0 0 0 0 17 2 0 0 0 0 0";
    const STAT_SYSTEMU: &str = "cpu  10132153 290696 3084719 46828483 16683 0 25195 0 175628 0\n\
        cpu0 1393280 32966 572056 13343292 6130 0 17875 0 23933 0\nintr 1462898 0 0\n";

    #[test]
    fn cas_cpu_z_proc_stat() {
        assert_eq!(cas_cpu(STAT_PROCESU), Some((7340, 615)));
        assert_eq!(cas_cpu("5 (a) R 1 2 3 4 5 6 7 8 9 10 11 12"), Some((11, 12)));
        assert_eq!(cas_cpu("5 (a) R 1 2"), None);
        assert_eq!(cas_cpu("bez zátvorky"), None);
    }

    #[test]
    fn zataz_z_proc_stat() {
        // zaneprázdnené = user + nice + system + irq + softirq + steal; nečinné = idle + iowait
        let b = 10132153 + 290696 + 3084719 + 25195;
        assert_eq!(zataz_systemu(STAT_SYSTEMU), Some((b, b + 46828483 + 16683)));
        assert_eq!(zataz_systemu("cpu0 1 2 3 4\n"), None);
        assert_eq!(zataz_systemu("cpu  1 2 3 4\n"), Some((6, 10)));
    }

    #[test]
    fn zoznam_jadier() {
        assert_eq!(pocet_jadier("0-3\n"), 4);
        assert_eq!(pocet_jadier("0,2-3"), 3);
        assert_eq!(pocet_jadier("0"), 1);
        assert_eq!(pocet_jadier(""), 0);
    }

    /// Ukážkový strom `/proc` a `/sys` (X96: 4 jadrá v jednej skupine cpufreq, strop strážcu 1416 MHz).
    fn strom(meno: &str) -> PathBuf {
        let k = std::env::temp_dir().join(format!("h81-meranie-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&k);
        let cpu = k.join("sys/devices/system/cpu");
        let p = cpu.join("cpufreq/policy0");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::create_dir_all(k.join("sys/class/thermal/thermal_zone0")).unwrap();
        std::fs::create_dir_all(k.join("proc/self")).unwrap();
        std::fs::create_dir_all(k.join("proc/thread-self")).unwrap();
        for (s, t) in [
            (p.join("cpuinfo_max_freq"), "1908000\n"),
            (p.join("scaling_cur_freq"), "1416000\n"),
            (p.join("scaling_max_freq"), "1416000\n"),
            (cpu.join("present"), "0-3\n"),
            (cpu.join("online"), "0-3\n"),
            (k.join("sys/class/thermal/thermal_zone0/temp"), "64500\n"),
            (k.join("proc/self/stat"), "9 (klic) S 1 2 3 4 5 6 7 8 9 10 100 20 0"),
            (k.join("proc/thread-self/stat"), "9 (klic) S 1 2 3 4 5 6 7 8 9 10 60 5 0"),
            (k.join("proc/stat"), "cpu  100 0 50 800 50 0 0 0 0 0\n"),
        ] {
            std::fs::write(s, t).unwrap();
        }
        k
    }

    fn pole<'a>(r: &'a str, k: &str) -> &'a str {
        r.split_whitespace().find_map(|x| x.strip_prefix(k).and_then(|x| x.strip_prefix('='))).unwrap_or("?")
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn usek_a_celok_z_ukazkovych_suborov() {
        let k = strom("usek");
        let t0 = Instant::now();
        let mut m = MeranieFilmu::s_korenom(&k, t0, PracaJadra::default(), PoctyFilmu::default());
        assert_eq!(
            m.vzorka(),
            Vzorka {
                takt_khz: Some(1_416_000),
                strop_khz: Some(1_416_000),
                jadier: Some(4),
                teplota: Some(64.5)
            }
        );
        assert!(m.kolo(t0, PracaJadra::default(), PoctyFilmu::default).is_none());
        m.kolo_slucky(Duration::from_millis(3));
        m.hostitel(Duration::from_millis(35));
        m.kolo_slucky(Duration::from_millis(40));
        // po 2 s: takt klesol na 1000 MHz, proces 1,2 s CPU, systém 50 % zaneprázdnený
        std::fs::write(k.join("sys/devices/system/cpu/cpufreq/policy0/scaling_cur_freq"), "1000000").unwrap();
        assert!(m.kolo(t0 + Duration::from_secs(2), PracaJadra::default(), PoctyFilmu::default).is_none());
        std::fs::write(k.join("proc/self/stat"), "9 (klic) S 1 2 3 4 5 6 7 8 9 10 3080 40 0").unwrap();
        std::fs::write(k.join("proc/thread-self/stat"), "9 (klic) S 1 2 3 4 5 6 7 8 9 10 1560 5 0").unwrap();
        std::fs::write(k.join("proc/stat"), "cpu  700 0 50 1200 50 0 0 0 0 0\n").unwrap();
        let praca = PracaJadra {
            demux_ns: 120_000_000,
            demux_najviac_ns: 7_000_000,
            dekodovanie_zvuku_ns: 900_000_000,
            prevod_zvuku_ns: 40_000_000,
            blokov_zvuku: 937,
            zahodenych_pred_cielom: 150,
            ..PracaJadra::default()
        };
        let film = PoctyFilmu {
            posunov: 2,
            dekodovanych: 900,
            zobrazenych: 700,
            vynechanych: 3,
            bez_snimky: 4,
            zahodenych: 160,
            pauz: 0,
            pauza: false,
        };
        let r = m.kolo(t0 + USEK, praca, || film).expect("riadok po 30 s");
        assert!(r.starts_with("FILM_TEPLO cast=usek cas_s=30 "), "{r}");
        assert_eq!(pole(&r, "teplota"), "64.5-64.5");
        // vzorky 1416 (t0), 1000 (2 s), 1000 (30 s)
        assert_eq!(pole(&r, "takt_mhz"), "1000/1138/1416");
        assert_eq!(pole(&r, "strop_mhz"), "1416/1908");
        assert_eq!(pole(&r, "jadier"), "4/4");
        assert_eq!(pole(&r, "strazca"), "ano");
        // (2980 + 20) tikov · 10 ms = 30 s CPU za 30 s → 100 % jedného jadra; slučka 1500 tikov → 50 %
        assert_eq!(pole(&r, "cpu_ms"), "29800/200");
        assert_eq!(pole(&r, "cpu_pct"), "100");
        assert_eq!(pole(&r, "hlavne_pct"), "50");
        // systém: zaneprázdnené 600 z 1000 tikov
        assert_eq!(pole(&r, "system_pct"), "60");
        assert_eq!(pole(&r, "demux_ms"), "120");
        assert_eq!(pole(&r, "demux_najviac_ms"), "7");
        assert_eq!(pole(&r, "dekod_zvuku_ms"), "900");
        assert_eq!(pole(&r, "zmiesanie_ms"), "40");
        assert_eq!(pole(&r, "kol"), "2");
        assert_eq!(pole(&r, "praca_ms"), "43");
        assert_eq!(pole(&r, "kolo_najviac_ms"), "40");
        assert_eq!((pole(&r, "osd_ms"), pole(&r, "osd_najviac_ms")), ("35", "35"));
        assert_eq!(pole(&r, "posunov"), "2");
        assert_eq!(pole(&r, "zahodenych"), "160");
        assert_eq!(pole(&r, "pauza"), "nie");
        assert_eq!(pole(&r, "zahodenych_posun"), "150");
        // brána H74: zahodené prehrávačom mimo jadra prehrávania
        assert_eq!(pole(&r, "zahodenych_brana"), "10");
        // H86: chladné prehrávanie nebeží – súbor strážcu nie je
        assert_eq!(pole(&r, "chladne"), "-");
        std::fs::create_dir_all(k.join("run/sklenik")).unwrap();
        std::fs::write(k.join(crate::strazca::SUBOR_CHLADNEHO), "1/3").unwrap();
        // ďalší úsek začína odznova (najdlhšie kolo aj takt)
        assert!(m.kolo(t0 + USEK + Duration::from_secs(1), praca, || film).is_none());
        let (celok, suhrn) = m.koniec(t0 + Duration::from_secs(40), praca, film);
        assert!(celok.starts_with("FILM_TEPLO cast=celok cas_s=40 "), "{celok}");
        assert_eq!(pole(&celok, "chladne"), "1/3", "H86: úroveň strážcu zo súboru");
        // nič iné než dve čísla zo súboru do riadku nejde
        std::fs::write(k.join(crate::strazca::SUBOR_CHLADNEHO), "1/3 navyse=x\n").unwrap();
        assert_eq!(m.chladne(), "-");
        std::fs::write(k.join(crate::strazca::SUBOR_CHLADNEHO), "2/3\n").unwrap();
        assert_eq!(m.chladne(), "2/3");
        assert_eq!(pole(&celok, "kolo_najviac_ms"), "40");
        assert_eq!(pole(&celok, "zahodenych_posun"), "150");
        assert_eq!(suhrn.strazca, Some(true));
        assert_eq!(suhrn.takt_mhz.map(|t| (t.0, t.2)), Some((1000, 1416)));
        assert!(suhrn.polia().starts_with(" takt_mhz=1000/"), "{}", suhrn.polia());
        let _ = std::fs::remove_dir_all(&k);
    }

    /// H128: čas vlákien podľa mena – rovnaké mená spolu, meno so zátvorkou a medzerou, poškodený riadok vynechaný.
    #[test]
    fn vlakna_podla_mena() {
        let v = cas_vlakien([
            "9 (klic) S 1 2 3 4 5 6 7 8 9 10 400 20 0",
            "10 (prehravac-s3) S 1 2 3 4 5 6 7 8 9 10 90 30 0",
            "11 (plagaty-0) S 1 2 3 4 5 6 7 8 9 10 1 1 0",
            "12 (plagaty-0) S 1 2 3 4 5 6 7 8 9 10 2 2 0",
            "13 (a (b) c) S 1 2 3 4 5 6 7 8 9 10 0 0 0",
            "poškodený",
        ]);
        // H135: po TID (zoradené), mená ako predtým
        let mena: Vec<(u64, &str)> = v.iter().map(|(t, m, _)| (*t, m.as_str())).collect();
        assert_eq!(
            mena,
            [(9, "klic"), (10, "prehravac-s3"), (11, "plagaty-0"), (12, "plagaty-0"), (13, "a__b__c")]
        );
        assert_eq!((v[2].2, v[3].2), ((1, 1), (2, 2)));
        // úsek: klic +200 tikov (jadro 0), prehravac-s3 +30 (jadro 20), nové vlákno 5 (jadro 1), skončené
        // (plagaty-0) a nulové sa nepočítajú
        let po = cas_vlakien([
            "9 (klic) S 1 2 3 4 5 6 7 8 9 10 600 20 0",
            "10 (prehravac-s3) S 1 2 3 4 5 6 7 8 9 10 100 50 0",
            "13 (a (b) c) S 1 2 3 4 5 6 7 8 9 10 0 0 0",
            "14 (lyra-titulky) S 1 2 3 4 5 6 7 8 9 10 4 1 0",
        ]);
        assert_eq!(vlakna_usek(&v, &po), "klic:2000:0/prehravac-s3:300:200/lyra-titulky:50:10");
        assert_eq!(vlakna_usek(&po, &po), "-");
    }

    /// H135 (nález H134 d6): vlákna s rovnakým menom, z ktorých jedno medzi vzorkami skončí a nové vznikne – rozdiel
    /// podľa TID (nové od nuly), súčet podľa mena až pri výpise; predtým skončené vlákno zrušilo čas nového (0 ms).
    /// Opätovne použité TID s iným menom alebo menším časom = nové vlákno.
    #[test]
    fn h135_vlakna_podla_tid() {
        let od = cas_vlakien([
            "9 (klic) S 1 2 3 4 5 6 7 8 9 10 400 20 0",
            "20 (plagaty-0) S 1 2 3 4 5 6 7 8 9 10 300 10 0",
            "30 (plagaty-1) S 1 2 3 4 5 6 7 8 9 10 50 0 0",
        ]);
        let po = cas_vlakien([
            "9 (klic) S 1 2 3 4 5 6 7 8 9 10 400 20 0",
            // TID 20 skončilo, nové plagaty-0 (TID 21) pracovalo 100 tikov
            "21 (plagaty-0) S 1 2 3 4 5 6 7 8 9 10 100 0 0",
            // TID 30 opätovne použité iným vláknom
            "30 (lyra-titulky) S 1 2 3 4 5 6 7 8 9 10 7 0 0",
        ]);
        assert_eq!(vlakna_usek(&od, &po), "plagaty-0:1000:0/lyra-titulky:70:0");
        // TID opätovne použité vláknom s rovnakým menom a menším časom – od nuly
        let po2 = cas_vlakien(["30 (plagaty-1) S 1 2 3 4 5 6 7 8 9 10 4 2 0"]);
        assert_eq!(vlakna_usek(&od, &po2), "plagaty-1:60:20");
        // dve živé vlákna s rovnakým menom – spolu v jednej položke
        let po3 = cas_vlakien([
            "20 (plagaty-0) S 1 2 3 4 5 6 7 8 9 10 310 10 0",
            "22 (plagaty-0) S 1 2 3 4 5 6 7 8 9 10 5 5 0",
        ]);
        assert_eq!(vlakna_usek(&od, &po3), "plagaty-0:200:50");
    }

    /// H128: `FILM_CPU` až po druhom úseku (60 s), časti práce a vlákna za celých 60 s.
    /// H141 (nález H140 D2): `pauza=ano` v úseku, kde pauza začala, trvala alebo skončila.
    #[test]
    fn h141_usek_s_pauzou() {
        let p = |pauz, pauza| PoctyFilmu { pauz, pauza, ..PoctyFilmu::default() };
        assert!(!p(2, false).minus(p(2, false)).s_pauzou(), "bez pauzy");
        assert!(p(3, false).minus(p(2, false)).s_pauzou(), "začala aj skončila v úseku");
        assert!(p(3, true).minus(p(2, false)).s_pauzou(), "začala");
        assert!(p(2, true).minus(p(2, true)).s_pauzou(), "trvala celý úsek");
        assert!(p(2, false).minus(p(2, true)).s_pauzou(), "skončila");
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn riadok_cpu_kazdu_minutu() {
        let k = strom("cpu");
        let ulohy = k.join("proc/self/task");
        for (tid, t) in [
            (9, "9 (klic) S 1 2 3 4 5 6 7 8 9 10 100 20 0"),
            (10, "10 (prehravac-s3) S 1 2 3 4 5 6 7 8 9 10 0 0 0"),
        ] {
            std::fs::create_dir_all(ulohy.join(tid.to_string())).unwrap();
            std::fs::write(ulohy.join(format!("{tid}/stat")), t).unwrap();
        }
        let t0 = Instant::now();
        let mut m = MeranieFilmu::s_korenom(&k, t0, PracaJadra::default(), PoctyFilmu::default());
        let r = m.kolo(t0 + USEK, PracaJadra::default(), PoctyFilmu::default).unwrap();
        assert!(!r.contains("FILM_CPU"), "{r}");
        std::fs::write(ulohy.join("9/stat"), "9 (klic) S 1 2 3 4 5 6 7 8 9 10 400 20 0").unwrap();
        std::fs::write(ulohy.join("10/stat"), "10 (prehravac-s3) S 1 2 3 4 5 6 7 8 9 10 150 40 0").unwrap();
        std::fs::write(k.join("proc/self/stat"), "9 (klic) S 1 2 3 4 5 6 7 8 9 10 100 20 0").unwrap();
        let praca = PracaJadra {
            demux_ns: 3_000_000,
            dekodovanie_zvuku_ns: 250_000_000,
            prevod_zvuku_ns: 9_000_000,
            ..PracaJadra::default()
        };
        let r = m.kolo(t0 + 2 * USEK, praca, PoctyFilmu::default).unwrap();
        let (teplo, cpu) = r.split_once('\n').expect("dva riadky");
        assert!(teplo.starts_with("FILM_TEPLO cast=usek ") && !teplo.contains("vlakna="), "{teplo}");
        assert!(cpu.starts_with("FILM_CPU cas_s=60 takt_mhz=1416 "), "{cpu}");
        assert_eq!(pole(cpu, "zvuk_ms"), "250");
        assert_eq!(pole(cpu, "prevod_ms"), "9");
        assert_eq!(pole(cpu, "demux_ms"), "3");
        assert_eq!(pole(cpu, "vlakna"), "klic:3000:0/prehravac-s3:1900:400");
        // ďalší FILM_CPU až o minútu
        assert!(!m.kolo(t0 + 3 * USEK, praca, PoctyFilmu::default).unwrap().contains("FILM_CPU"));
        let _ = std::fs::remove_dir_all(&k);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn bez_suborov_pomlcky() {
        let k = std::env::temp_dir().join(format!("h81-meranie-prazdny-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&k);
        let t0 = Instant::now();
        let mut m = MeranieFilmu::s_korenom(&k, t0, PracaJadra::default(), PoctyFilmu::default());
        let r = m.kolo(t0 + USEK, PracaJadra::default(), PoctyFilmu::default).unwrap();
        assert_eq!(pole(&r, "takt_mhz"), "-/-/-");
        assert_eq!(pole(&r, "strazca"), "-");
        assert_eq!(pole(&r, "cpu_pct"), "-");
        let (_, s) = m.koniec(t0 + USEK, PracaJadra::default(), PoctyFilmu::default());
        assert_eq!(s.polia(), " takt_mhz=- strazca=- cpu_pct=-");
    }
}
