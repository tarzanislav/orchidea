//! Kontrola karty pri štarte (1. 12. 2026, vlastník 22:31: „daj skontrolovať kartu … pri všetkých kartách“): po
//! dobehnutí merania, vo vlákne – oddiely FAT spúšťacieho nosiča (1.–4. oddiel): základná kontrola
//! ([`sklenik_korene::kontrola_fat`] – značky, kópie FAT, voľné miesto) a úplná podľa stromu priečinkov
//! ([`sklenik_korene::oprava_fat`] – reťaze súborov, stratené reťaze, krížové odkazy, slučky). Jeden riadok do
//! záznamu a zberaču. Server zberača ju robí raz za štart pred pripojením oddielov (2. 12. 2026,
//! [`crate::server_zberaca`]).
//!
//! **Oprava (vlastník 1. 12. 23:53: „aby sa karty, ak sú tam chyby, opravili na samotných krabičkách“):** len
//! oddiel, ktorý **nie je pripojený**, a nikdy vstavaná pamäť (eMMC – napr. X96). Krok 1: značka nečistého
//! odpojenia pri bezchybnom súborovom systéme. Krok 2 (2. 12.): skutočné chyby opatrne ako `fsck.fat -a`
//! ([`oprava_fat::oprav`] – uvoľní stratené reťaze a chvosty, skráti veľkosti podľa reťazí, ukončí chybné reťaze,
//! zjednotí kópie FAT, opraví FSInfo; obsah súborov nemení). Pri poškodenej štruktúre priečinkov alebo stratenom
//! neprázdnom priečinku sa nezapíše nič – len hlásenie, oprava v PC. Zariadenie sa otvára výlučne (`O_EXCL` –
//! pripojený oddiel jadro nepustí), drží sa [`ZAPIS`] (hybrid a ostatné pripájania nosiča počkajú –
//! [`pred_pripojenim`]), po zápise fsync, vyprázdnenie vyrovnávacej pamäte a nová kontrola priamo z karty. Riadok
//! záznamu presne opíše, čo sa zmenilo.
//!
//! Pripojený oddiel na zápis má v zavádzacom sektore značku stavu nastavenú vždy (Linux ju nastaví pri pripojení
//! a zmaže pri odpojení) – vtedy rozhoduje hlásenie jadra pri pripojení „Volume was not properly unmounted“.
//! Pripojený oddiel sa len hlási, nikdy sa doň nezapisuje.

use sklenik_korene::kontrola_fat::{self, Vysledok};
use sklenik_korene::oprava_fat::{self, Analyza, Oprava};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

/// Zámok zápisu na oddiely nosiča: oprava ho drží počas výlučného otvorenia, kontroly a zápisu (~1–3 s), hybrid
/// pri pripájaní nosiča (R420) a ostatné pripájania cez [`pred_pripojenim`] – aby sa oddiel nepripojil uprostred
/// opravy.
pub static ZAPIS: Mutex<()> = Mutex::new(());

/// Najdlhšie čakanie pripojenia na koniec opravy (potom sa pripája aj tak – výlučne otvorený oddiel jadro
/// nepripojí, chyba sa ohlási ako doteraz). Krátko – pripája aj hlavná slučka.
const ZAPIS_CAKANIE: Duration = Duration::from_secs(5);

/// `O_EXCL` pre blokové zariadenie: otvorenie zlyhá (EBUSY), ak je oddiel pripojený.
const O_EXCL: i32 = 0o200;

/// Pred pripojením oddielu nosiča: počká (najviac [`ZAPIS_CAKANIE`]), kým nebeží oprava karty. Zámok sa drží len
/// počas samotného pripojenia (potom ho oprava nedostane – výlučné otvorenie pripojeného oddielu zlyhá).
pub fn pred_pripojenim() -> Option<MutexGuard<'static, ()>> {
    let od = Instant::now();
    loop {
        match ZAPIS.try_lock() {
            Ok(z) => return Some(z),
            Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
            Err(TryLockError::WouldBlock) if od.elapsed() < ZAPIS_CAKANIE => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(TryLockError::WouldBlock) => return None,
        }
    }
}

/// Pripojí oddiel FAT nosiča (`vfat`, [`crate::sys::VOLBY_FAT`]) až po prípadnej oprave karty – zámok sa drží len
/// počas samotného pripojenia.
pub fn pripoj_fat(zdroj: &str, ciel: &str, priznaky: std::ffi::c_ulong) -> std::io::Result<()> {
    let _z = pred_pripojenim();
    crate::sys::pripoj_s_volbami(zdroj, ciel, "vfat", priznaky, crate::sys::VOLBY_FAT)
}

/// Je `/dev/<oddiel>` pripojený na zápis? (`/proc/mounts`)
fn pripojeny_na_zapis(mounts: &str, oddiel: &str) -> bool {
    let zar = format!("/dev/{oddiel}");
    mounts.lines().any(|r| {
        let mut c = r.split_whitespace();
        c.next() == Some(zar.as_str()) && c.nth(2).is_some_and(|v| v.split(',').any(|x| x == "rw"))
    })
}

/// Hlásilo jadro pri pripojení `oddiel` nečisté odpojenie? (záznamy `/dev/kmsg`)
fn necisty_pri_pripojeni(kmsg: &str, oddiel: &str) -> bool {
    let hladane = format!("FAT-fs ({oddiel}): Volume was not properly unmounted");
    kmsg.lines().any(|r| r.contains(&hladane))
}

/// Všetky záznamy `/dev/kmsg` od štartu (neblokujúce čítanie).
pub fn kmsg_od_startu() -> String {
    use std::os::unix::fs::OpenOptionsExt;
    let mut text = String::new();
    let Ok(mut f) = fs::OpenOptions::new().read(true).custom_flags(0o4000).open("/dev/kmsg") else {
        return text;
    };
    let mut buf = vec![0u8; 8192];
    for _ in 0..20_000 {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                text.push_str(&String::from_utf8_lossy(&buf[..n]));
                text.push('\n');
            }
            // EPIPE = záznam sa medzitým prepísal – čítať ďalej; EAGAIN = koniec
            Err(e) if e.raw_os_error() == Some(32) => continue,
            Err(_) => break,
        }
    }
    text
}

/// Výsledok kontroly oddielu len čítaním: základná a úplná (`Err` – úplná sa nedala, napr. tabuľka FAT nad
/// 64 MiB alebo nejednoznačný typ FAT).
type Kontrola = (Vysledok, Result<Analyza, String>);

fn skontroluj_oddiel(oddiel: &str) -> Option<std::io::Result<Kontrola>> {
    let mut f = fs::File::open(format!("/dev/{oddiel}")).ok()?;
    let mut s = [0u8; 512];
    f.read_exact(&mut s).ok()?;
    // len oddiely FAT: podpis a typ v rozšírenom bloku parametrov (FAT32 posun 82, FAT12/16 posun 54)
    let fat = s[510..512] == [0x55, 0xAA] && (&s[82..85] == b"FAT" || &s[54..57] == b"FAT");
    fat.then(|| {
        let v = kontrola_fat::skontroluj(&mut f)?;
        let a = oprava_fat::analyzuj(&mut f).map_err(|e| e.to_string());
        Ok((v, a))
    })
}

/// Oprava nepripojeného oddielu (krok 1 aj 2) pod zámkom [`ZAPIS`], výlučne otvoreného; po zápise fsync,
/// vyprázdnenie vyrovnávacej pamäte a nová kontrola priamo z karty. Vráti opravu a základnú kontrolu po nej.
fn oprav_oddiel(oddiel: &str) -> Result<(Oprava, Vysledok), String> {
    use std::os::unix::fs::OpenOptionsExt;
    let _z = ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(O_EXCL)
        .open(format!("/dev/{oddiel}"))
        .map_err(|e| format!("výlučné otvorenie: {e}"))?;
    let mut o = oprava_fat::oprav(&mut f).map_err(|e| e.to_string())?;
    if o.zapisanych_sektorov > 0 {
        f.sync_all().map_err(|e| format!("zápis na kartu: {e}"))?;
        crate::sys::zabudni_v_pamati(&f);
        o.po = oprava_fat::analyzuj(&mut f).map_err(|e| format!("kontrola po oprave: {e}"))?;
    }
    let v = kontrola_fat::skontroluj(&mut f).map_err(|e| format!("kontrola po oprave: {e}"))?;
    Ok((o, v))
}

/// Riadok kontroly nosiča `disk` (napr. `mmcblk0`, `sda`); `popis` – „SD karta“, „USB kľúč“, „vstavaná eMMC“.
pub fn riadok(disk: &str, popis: &str) -> String {
    // nikdy nič nezapisovať do vstavanej pamäte (X96 – pokyny projektu)
    let smie_opravit = !popis.contains("eMMC");
    let mounts = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let kmsg = kmsg_od_startu();
    let mut casti = Vec::new();
    let (mut chyba, mut necisty) = (false, false);
    let zle = |k: &Kontrola| k.0.chyba() || k.1.as_ref().is_ok_and(Analyza::chyba);
    for c in 1..=4 {
        let o = crate::oddiel_merani::meno_oddielu(disk, c);
        if !Path::new("/sys/class/block").join(&o).exists() {
            continue;
        }
        let rw = pripojeny_na_zapis(&mounts, &o);
        let mut v = skontroluj_oddiel(&o);
        // pripojený oddiel: chyba môže byť len zápis práve teraz – ešte raz o 5 s
        if rw && matches!(&v, Some(Ok(k)) if zle(k)) {
            std::thread::sleep(Duration::from_secs(5));
            v = skontroluj_oddiel(&o);
        }
        let (x, a) = match v {
            None => continue,
            Some(Err(e)) => {
                chyba = true;
                casti.push(format!("{c}. oddiel: POZOR – nedá sa prečítať ({e})"));
                continue;
            }
            Some(Ok(k)) => k,
        };
        let pri_pripojeni = necisty_pri_pripojeni(&kmsg, &o);
        let a = match a {
            Ok(a) => a,
            Err(e) => {
                // úplná kontrola sa nedala – len základná ako doteraz, nič sa neopravuje
                chyba |= x.chyba();
                necisty |= if rw { pri_pripojeni || x.fat_necisty } else { x.necisty() };
                casti.push(format!(
                    "{c}. oddiel {} (úplná kontrola: {e})",
                    kontrola_fat::popis(&x, rw, pri_pripojeni)
                ));
                continue;
            }
        };
        if !rw && smie_opravit && (a.treba_zapisat() || x.necisty()) && a.smie_opravit() {
            match oprav_oddiel(&o) {
                Ok((op, po)) if op.uspesna() => casti.push(format!(
                    "{c}. oddiel {} ({})",
                    oprava_fat::popis(&po, &op.po, false, false),
                    oprava_fat::popis_opravy(&op)
                )),
                Ok((op, po)) => {
                    // nezapísalo sa nič (poistka, skúšobná oprava v pamäti) alebo po oprave ostali chyby
                    chyba |= op.po.chyba();
                    necisty |= po.necisty() || op.po.necisty;
                    let dovod = if op.zapisanych_sektorov == 0 {
                        format!("oprava sa nerobí: {}", oprava_fat::popis_prekazok(&op.pred))
                    } else {
                        format!("po oprave ostali chyby – {}", oprava_fat::popis_opravy(&op))
                    };
                    casti.push(format!(
                        "{c}. oddiel {} ({dovod})",
                        oprava_fat::popis(&po, &op.po, false, false)
                    ));
                }
                Err(e) => {
                    chyba |= a.chyba();
                    necisty |= x.necisty() || a.necisty;
                    casti.push(format!(
                        "{c}. oddiel {} (oprava nešla: {e})",
                        oprava_fat::popis(&x, &a, false, false)
                    ));
                }
            }
            continue;
        }
        chyba |= a.chyba();
        necisty |= if rw { pri_pripojeni || x.fat_necisty } else { x.necisty() || a.necisty };
        let mut t = format!("{c}. oddiel {}", oprava_fat::popis(&x, &a, rw, pri_pripojeni));
        if a.chyba() {
            if rw {
                t += " (pripojený na zápis – neopravuje sa)";
            } else if !smie_opravit {
                t += " (vstavaná pamäť – neopravuje sa)";
            } else if !a.smie_opravit() {
                t += &format!(" (oprava sa nerobí: {})", oprava_fat::popis_prekazok(&a));
            }
        }
        casti.push(t);
    }
    let rada = if chyba {
        " – POZOR: kartu vložiť do PC a vo Windows „Skenovať a opraviť“"
    } else if necisty {
        " – nie je to naliehavé: pri najbližšom vložení do PC „Skenovať a opraviť“"
    } else {
        ""
    };
    if casti.is_empty() {
        format!("kontrola karty – {popis}: žiadny oddiel FAT")
    } else {
        format!("kontrola karty – {popis}: {}{rada}", casti.join("; "))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn pripojenie_a_hlasenie_jadra() {
        let m =
            "/dev/mmcblk0p1 /boot vfat rw,relatime,fmask=0022 0 0\n/dev/mmcblk0p2 /x vfat ro,relatime 0 0\n";
        assert!(pripojeny_na_zapis(m, "mmcblk0p1"));
        assert!(!pripojeny_na_zapis(m, "mmcblk0p2"));
        assert!(!pripojeny_na_zapis(m, "mmcblk0p3"));
        let k =
            "4,512,1234,-;FAT-fs (mmcblk0p2): Volume was not properly unmounted. Some data may be corrupt.";
        assert!(necisty_pri_pripojeni(k, "mmcblk0p2"));
        assert!(!necisty_pri_pripojeni(k, "mmcblk0p1"));
    }

    /// Ignorovaná skúška pre CI: celý riadok kontroly na skutočnom blokovom zariadení s oddielmi
    /// (`SKLENIK_KARTA_DISK`, napr. `loop3` – slučka `losetup -P` s poškodenými obrazmi z KORENÍ). CI potom oddiely
    /// nezávisle skontroluje (`fsck.fat -n`) a porovná tie, ktoré sa meniť nesmeli.
    #[test]
    #[ignore]
    fn riadok_na_skutocnom_disku() {
        let disk = std::env::var("SKLENIK_KARTA_DISK").expect("SKLENIK_KARTA_DISK");
        println!("KARTA {}", riadok(&disk, "SD karta"));
    }

    #[test]
    fn pripojenie_pocka_na_opravu() {
        // oprava drží zámok ~0,3 s – pripojenie počká a potom ho dostane
        let z = ZAPIS.lock().unwrap();
        let h = std::thread::spawn(|| {
            let od = Instant::now();
            let g = pred_pripojenim();
            (g.is_some(), od.elapsed())
        });
        std::thread::sleep(Duration::from_millis(300));
        drop(z);
        let (dostal, cakal) = h.join().unwrap();
        assert!(dostal && cakal >= Duration::from_millis(200) && cakal < ZAPIS_CAKANIE, "{cakal:?}");
        assert!(pred_pripojenim().is_some());
    }
}
