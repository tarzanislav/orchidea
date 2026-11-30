//! R277: **dohľad servera zberača** (vlastník 29. 11. 2026, 17:39: „merať parametre aj Server zberača (RPi 3 B+) –
//! akú námahu jednotlivé činnosti robia … čo mu robí najväčšiu námahu, či niečo funguje, nefunguje, porovnať
//! parametre … či sa dá niečo zlepšovať“).
//!
//! Raz za minútu jeden riadok `kľúč=hodnota` do `MERANIA/_server/RRRR-MM-DD.txt` (miestny dátum; priečinok `_…` sa
//! synchronizuje na PC, okno zberača z neho urobí kartu Server). Len čítanie `/proc` a `/sys` – asi milisekunda za
//! minútu (chladný systém).
//!
//! **Námaha činností** = čas procesora vlákien zberača podľa mena vlákna (`/proc/<pid>/task/<tid>/comm`, `stat`
//! utime + stime v tikoch 10 ms): `stahovanie` (GitHub, TLS, rozbalenie), `prenos` a `spojenie` (krabičky a záložný
//! zberač na PC – synchronizácia, záznamy, aktualizácie), `hladanie` (odpovede na hľadanie), `dennik` (zápis
//! riadkov), `aktualizacia`; vlákna, ktoré počas minúty skončili (krátke spojenia), = rozdiel procesu a živých vlákien.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// PID procesu zberača (`orchidea-zberac --server`), 0 = nebeží.
pub static PID_ZBERACA: AtomicU32 = AtomicU32::new(0);

/// Tiky jadra za sekundu (USER_HZ – na Linuxe ARM a x86 100).
const TIKY_S: u64 = 100;
const KAZDYCH: Duration = Duration::from_secs(60);

/// Činnosť zberača podľa mena vlákna (meno v jadre má najviac 15 znakov).
pub fn cinnost(meno_vlakna: &str) -> &'static str {
    match meno_vlakna {
        "stahovanie" => "stahovanie",
        "pocasie" => "pocasie",
        "prenos" | "spojenie" => "prenos",
        "hladanie" => "hladanie",
        "okno" => "dennik",
        "samoaktualizaci" | "samoaktualizacia" => "aktualizacia",
        "spojenia" => "dohlad_spojeni",
        m if m.starts_with("orchidea-zbera") => "hlavne",
        _ => "ine",
    }
}

/// Jeden pohľad na systém.
#[derive(Debug, Clone, Default)]
pub struct Pohlad {
    /// `/proc/stat` riadok `cpu`: user nice system idle iowait irq softirq steal.
    pub cpu: [u64; 8],
    pub jadier: u64,
    /// Proces zberača: utime + stime (tiky) a vlákna tid → (meno, tiky).
    pub zberac: u64,
    pub vlakna: HashMap<u32, (String, u64)>,
    /// Správca systému (KLÍČ, tento proces).
    pub klic: u64,
    pub siet: (u64, u64),
    /// Karta: prečítané a zapísané sektory (512 B).
    pub karta: (u64, u64),
}

/// Utime + stime z riadku `/proc/…/stat` (polia 14 a 15 za názvom v zátvorke).
pub fn tiky_zo_stat(t: &str) -> Option<u64> {
    let za = t.rsplit_once(')')?.1;
    let p: Vec<&str> = za.split_whitespace().collect();
    // za „)“: stav(3) ppid(4) … utime je 14. pole celkovo = index 11 za zátvorkou, stime index 12
    Some(p.get(11)?.parse::<u64>().ok()? + p.get(12)?.parse::<u64>().ok()?)
}

/// Súhrnný riadok `cpu` z `/proc/stat` a počet jadier.
pub fn cpu_zo_stat(t: &str) -> ([u64; 8], u64) {
    let mut c = [0u64; 8];
    if let Some(r) = t.lines().find(|r| r.starts_with("cpu ")) {
        for (i, x) in r.split_whitespace().skip(1).take(8).enumerate() {
            c[i] = x.parse().unwrap_or(0);
        }
    }
    let jadier = t
        .lines()
        .filter(|r| r.starts_with("cpu") && r.as_bytes().get(3).is_some_and(u8::is_ascii_digit))
        .count();
    (c, jadier.max(1) as u64)
}

/// Súčet prijatých a odoslaných bajtov všetkých rozhraní okrem `lo` z `/proc/net/dev`.
pub fn siet_z_dev(t: &str) -> (u64, u64) {
    t.lines().filter_map(|r| r.split_once(':')).filter(|(meno, _)| meno.trim() != "lo").fold(
        (0, 0),
        |(p, o), (_, h)| {
            let v: Vec<u64> = h.split_whitespace().map(|x| x.parse().unwrap_or(0)).collect();
            (p + v.first().copied().unwrap_or(0), o + v.get(8).copied().unwrap_or(0))
        },
    )
}

/// Prečítané a zapísané sektory disku `disk` z `/proc/diskstats`.
pub fn karta_z_diskstats(t: &str, disk: &str) -> (u64, u64) {
    t.lines().map(|r| r.split_whitespace().collect::<Vec<_>>()).find(|p| p.get(2) == Some(&disk)).map_or(
        (0, 0),
        |p| {
            (
                p.get(5).and_then(|x| x.parse().ok()).unwrap_or(0),
                p.get(9).and_then(|x| x.parse().ok()).unwrap_or(0),
            )
        },
    )
}

fn citaj(p: &str) -> String {
    fs::read_to_string(p).unwrap_or_default()
}

fn pohlad(disk: &str) -> Pohlad {
    let (cpu, jadier) = cpu_zo_stat(&citaj("/proc/stat"));
    let pid = PID_ZBERACA.load(Ordering::Relaxed);
    let mut vlakna = HashMap::new();
    let mut zberac = 0;
    if pid != 0 {
        zberac = tiky_zo_stat(&citaj(&format!("/proc/{pid}/stat"))).unwrap_or(0);
        if let Ok(it) = fs::read_dir(format!("/proc/{pid}/task")) {
            for e in it.flatten() {
                let Ok(tid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
                let meno = citaj(&format!("/proc/{pid}/task/{tid}/comm")).trim().to_string();
                if let Some(t) = tiky_zo_stat(&citaj(&format!("/proc/{pid}/task/{tid}/stat"))) {
                    vlakna.insert(tid, (meno, t));
                }
            }
        }
    }
    Pohlad {
        cpu,
        jadier,
        zberac,
        vlakna,
        klic: tiky_zo_stat(&citaj("/proc/self/stat")).unwrap_or(0),
        siet: siet_z_dev(&citaj("/proc/net/dev")),
        karta: karta_z_diskstats(&citaj("/proc/diskstats"), disk),
    }
}

/// Riadok za interval medzi dvoma pohľadmi (`s` sekúnd): čas procesora v ms podľa činností, vyťaženie celého
/// procesora v %, prenosy v kB a stav (teplota, takt, voľná pamäť).
pub fn riadok(a: &Pohlad, b: &Pohlad, s: f64, cas: &str, stav: &str) -> String {
    let d = |i: usize| b.cpu[i].saturating_sub(a.cpu[i]);
    let spolu: u64 = (0..8).map(d).sum::<u64>().max(1);
    let pct = |t: u64| 100.0 * t as f64 / spolu as f64;
    let ms = |t: u64| t * 1000 / TIKY_S;
    let mut cinnosti: Vec<(&str, u64)> = Vec::new();
    let mut zive = 0;
    for (tid, (meno, t)) in &b.vlakna {
        let pred = a.vlakna.get(tid).filter(|(m, _)| m == meno).map_or(0, |(_, t)| *t);
        let dt = t.saturating_sub(pred);
        zive += dt;
        let c = cinnost(meno);
        match cinnosti.iter_mut().find(|(k, _)| *k == c) {
            Some((_, v)) => *v += dt,
            None => cinnosti.push((c, dt)),
        }
    }
    let proces = if a.zberac > 0 { b.zberac.saturating_sub(a.zberac) } else { zive };
    cinnosti.push(("kratke_spojenia", proces.saturating_sub(zive)));
    cinnosti.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(y.0)));
    let v: String = cinnosti.iter().map(|(k, t)| format!(" v_{k}={}", ms(*t))).collect();
    let jadro = d(2) + d(5) + d(6);
    format!(
        "{cas} interval_s={s:.0} cpu={:.1} uzivatel={:.1} jadro={:.1} iowait={:.1} zberac_ms={}{v} klic_ms={} \
         jadro_ms={} siet_prijate_kb={} siet_odoslane_kb={} karta_citanie_kb={} karta_zapis_kb={}{stav}",
        pct(spolu - d(3) - d(4)),
        pct(d(0) + d(1)),
        pct(jadro),
        pct(d(4)),
        ms(proces),
        ms(b.klic.saturating_sub(a.klic)),
        ms(jadro) / b.jadier.max(1),
        b.siet.0.saturating_sub(a.siet.0) / 1024,
        b.siet.1.saturating_sub(a.siet.1) / 1024,
        b.karta.0.saturating_sub(a.karta.0) / 2,
        b.karta.1.saturating_sub(a.karta.1) / 2,
    )
}

/// Teplota procesora (°C).
fn teplota() -> Option<f64> {
    citaj("/sys/class/thermal/thermal_zone0/temp").trim().parse::<f64>().ok().map(|c| c / 1000.0)
}

/// R281 (vlastník 30. 11. 2026 9:48): upozornenie, keď je server zberača teplejší ako [`PRAH_UPOZORNENIA`] –
/// raz pri prekročení (riadok do denníka servera, okno zberača ho ukáže červeno), po vychladnutí pod
/// [`PRAH_VYCHLADNUTIA`] (rozdiel, aby sa hlásenie neopakovalo pri teplote okolo prahu) raz „vychladol“.
pub const PRAH_UPOZORNENIA: f64 = 55.0;
pub const PRAH_VYCHLADNUTIA: f64 = 52.0;

fn upozornenie(teplota: f64, upozornene: &mut bool) -> Option<String> {
    let c = format!("{teplota:.1}").replace('.', ",");
    if !*upozornene && teplota > PRAH_UPOZORNENIA {
        *upozornene = true;
        Some(format!("UPOZORNENIE: server zberača je teplý – {c} °C (prah {PRAH_UPOZORNENIA:.0} °C)"))
    } else if *upozornene && teplota < PRAH_VYCHLADNUTIA {
        *upozornene = false;
        Some(format!("server zberača vychladol – {c} °C"))
    } else {
        None
    }
}

/// Teplota, takt a voľná pamäť – ` teplota=41.2 takt_mhz=600 pamat_volna_mb=412`.
fn stav() -> String {
    let mut t = String::new();
    if let Some(c) = teplota() {
        t += &format!(" teplota={c:.1}");
    }
    if let Ok(k) = citaj("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq").trim().parse::<u64>() {
        t += &format!(" takt_mhz={}", k / 1000);
    }
    if let Some(kb) = citaj("/proc/meminfo")
        .lines()
        .find_map(|r| r.strip_prefix("MemAvailable:"))
        .and_then(|r| r.split_whitespace().next()?.parse::<u64>().ok())
    {
        t += &format!(" pamat_volna_mb={}", kb / 1024);
    }
    t
}

/// Hlavička nového denného súboru.
pub const HLAVICKA: &str = "# ORCHIDEA – dohľad servera zberača (R277): raz za minútu. cpu/uzivatel/jadro/iowait = % celého \
procesora; zberac_ms = čas procesora zberača za interval, v_<činnosť>_ms podľa vlákien (stahovanie = GitHub, prenos = \
krabičky a PC, hladanie, dennik, aktualizacia, kratke_spojenia = vlákna, ktoré počas minúty skončili); klic_ms = \
správca systému; jadro_ms = jadro na jedno jadro procesora; siet a karta v kB za interval.\n";

/// Spustí dohľad vo vlastnom vlákne (najnižšia priorita nie je potrebná – číta raz za minútu).
pub fn spusti(merania: PathBuf, disk: String) {
    let _ = std::thread::Builder::new().name("dohlad-servera".into()).spawn(move || {
        let mut a = pohlad(&disk);
        let mut od = Instant::now();
        let mut upozornene = false;
        loop {
            std::thread::sleep(KAZDYCH);
            if let Some(t) = teplota().and_then(|t| upozornenie(t, &mut upozornene)) {
                crate::linux::hlas(&format!("dohľad servera: {t}"));
                crate::zber::hlasenie(&t);
            }
            let b = pohlad(&disk);
            let s = od.elapsed().as_secs_f64();
            od = Instant::now();
            let teraz = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |t| t.as_secs() as i64);
            // hodiny pred nastavením zo siete (rok 1970) – nezapisovať
            if teraz < 1_700_000_000 {
                a = b;
                continue;
            }
            let (r, m, d, h, mi) = sklenik_korene::cas::miestny(teraz);
            let riadok = riadok(&a, &b, s, &format!("{h:02}:{mi:02}"), &stav());
            a = b;
            let p = merania.join("_server");
            let _ = fs::create_dir_all(&p);
            let subor = p.join(format!("{r:04}-{m:02}-{d:02}.txt"));
            let novy = !subor.exists();
            if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&subor) {
                if novy {
                    let _ = f.write_all(HLAVICKA.as_bytes());
                }
                let _ = f.write_all(format!("{riadok}\n").as_bytes());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn upozornenie_na_teplotu() {
        let mut u = false;
        assert_eq!(super::upozornenie(46.2, &mut u), None);
        assert_eq!(
            super::upozornenie(55.4, &mut u).as_deref(),
            Some("UPOZORNENIE: server zberača je teplý – 55,4 °C (prah 55 °C)")
        );
        assert_eq!(super::upozornenie(57.0, &mut u), None, "len raz");
        assert_eq!(super::upozornenie(53.0, &mut u), None, "medzi prahmi nič");
        assert_eq!(super::upozornenie(51.9, &mut u).as_deref(), Some("server zberača vychladol – 51,9 °C"));
        assert!(!u);
    }

    use super::*;

    #[test]
    fn citanie_proc() {
        let stat = "1234 (orchidea-zberac) S 1 1234 1234 0 -1 4194560 100 0 0 0 250 50 0 0 20 0 9 0 100 \
                    1000 200 18446744073709551615";
        assert_eq!(tiky_zo_stat(stat), Some(300));
        // meno s medzerou a zátvorkou
        assert_eq!(tiky_zo_stat("7 (a b) c) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14"), Some(23));
        let (c, j) = cpu_zo_stat(
            "cpu  100 0 50 1000 10 0 5 0 0 0\ncpu0 25 0 12 250 2 0 1 0\ncpu1 25 0 13 250 3 0 1 0\n",
        );
        assert_eq!(c, [100, 0, 50, 1000, 10, 0, 5, 0]);
        assert_eq!(j, 2);
        let dev = "Inter-|   Receive\n face |bytes packets\n    lo: 999 1 0 0 0 0 0 0 999 1 0 0 0 0 0 0\n  eth0: 2048 10 0 0 0 0 0 0 1024 5 0 0 0 0 0 0\n";
        assert_eq!(siet_z_dev(dev), (2048, 1024));
        let ds = " 179       0 mmcblk0 100 0 800 50 200 0 1600 90 0 0 0\n 179       1 mmcblk0p1 1 0 8 0 0 0 0 0 0 0 0\n";
        assert_eq!(karta_z_diskstats(ds, "mmcblk0"), (800, 1600));
        assert_eq!(cinnost("samoaktualizaci"), "aktualizacia");
        assert_eq!(cinnost("orchidea-zberac"), "hlavne");
    }

    #[test]
    fn riadok_cinnosti_a_kratke_spojenia() {
        let mut a = Pohlad {
            cpu: [100, 0, 50, 1000, 10, 0, 5, 0],
            jadier: 4,
            zberac: 1000,
            klic: 500,
            ..Default::default()
        };
        a.vlakna.insert(10, ("stahovanie".into(), 400));
        a.vlakna.insert(11, ("prenos".into(), 100));
        let mut b = Pohlad {
            cpu: [160, 0, 70, 1800, 12, 0, 7, 0],
            jadier: 4,
            zberac: 1150,
            klic: 510,
            ..Default::default()
        };
        b.vlakna.insert(10, ("stahovanie".into(), 500));
        b.vlakna.insert(11, ("prenos".into(), 110));
        b.vlakna.insert(12, ("spojenie".into(), 15));
        b.siet = (4096, 2048);
        b.karta = (0, 96);
        let r = riadok(&a, &b, 60.0, "17:42", " teplota=41.2");
        assert!(r.starts_with("17:42 interval_s=60 cpu="), "{r}");
        // stahovanie 100 tikov = 1000 ms; prenos 10 + spojenie 15 = 250 ms; proces 150 − živé 125 = 25 tikov = 250 ms
        assert!(r.contains(" zberac_ms=1500 v_stahovanie=1000 v_kratke_spojenia=250 v_prenos=250"), "{r}");
        assert!(r.contains(" klic_ms=100 "), "{r}");
        assert!(
            r.contains(
                "siet_prijate_kb=4 siet_odoslane_kb=2 karta_citanie_kb=0 karta_zapis_kb=48 teplota=41.2"
            ),
            "{r}"
        );
    }
}
