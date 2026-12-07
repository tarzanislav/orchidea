//! Presun fotky do koša (plán `e1-obraz.md`, Ďalej 3 – mazanie súborov) a karta potvrdenia.
//!
//! **Nikdy trvalé zmazanie:** keď kôš na danom disku nie je, súbor ostane a ukáže sa chyba.
//! - **Linux a ďalšie systémy Unix:** kôš podľa špecifikácie freedesktop.org (Trash Specification 1.0): domovský
//!   kôš `$XDG_DATA_HOME/Trash` (predvolene `~/.local/share/Trash`) s priečinkami `files` a `info`; súbor na inom
//!   disku do `$topdir/.Trash-$uid`. Najprv sa výlučne vytvorí `info/meno.trashinfo` (vyhradí meno), potom sa súbor
//!   premiestni (`rename` – bez kopírovania). Čas zmazania v `DeletionDate` je v UTC (miestne pásmo by potrebovalo
//!   databázu časových pásiem; čitatelia koša ho berú len na zobrazenie).
//! - **Windows:** kôš systému (`SHFileOperationW` s `FOF_ALLOWUNDO`) len na pevných diskoch – na vymeniteľných
//!   a sieťových by Windows zmazal natrvalo, preto sa tam presun odmietne.

use orchidea_pismo::Pismo;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{NADPIS_VELKY, R_VELKE, TEXT, TLACIDLO};
use orchidea_vzhlad::prvky::{self, Druh, Stav};
use orchidea_vzhlad::tema::Tema;
use std::io;
use std::path::{Path, PathBuf};

/// Súbory, ktoré idú do koša s fotkou: fotka a súbory XMP vedľa nej (`foto.jpg.xmp` od Pohľadu a `foto.xmp`
/// iných programov), ak existujú.
pub fn subory_fotky(foto: &Path) -> Vec<PathBuf> {
    let mut v = vec![foto.to_path_buf()];
    let mut s = foto.as_os_str().to_os_string();
    s.push(".xmp");
    for xmp in [PathBuf::from(s), foto.with_extension("xmp")] {
        if xmp != foto && xmp.is_file() && !v.contains(&xmp) {
            v.push(xmp);
        }
    }
    v
}

/// Presunie súbor do koša systému.
pub fn do_kosa(cesta: &Path) -> io::Result<()> {
    #[cfg(all(unix, not(target_os = "android")))]
    {
        let domovsky = domovsky_kos().ok_or_else(|| io::Error::other("priečinok koša nie je známy"))?;
        return unix::do_kosa(cesta, &domovsky);
    }
    #[cfg(windows)]
    {
        return windows::do_kosa(cesta);
    }
    #[allow(unreachable_code)]
    {
        let _ = cesta;
        Err(io::Error::new(io::ErrorKind::Unsupported, "kôš na tomto systéme nie je"))
    }
}

/// Domovský kôš: `$XDG_DATA_HOME/Trash`, inak `~/.local/share/Trash`.
#[cfg(all(unix, not(target_os = "android")))]
fn domovsky_kos() -> Option<PathBuf> {
    match std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        Some(d) => Some(PathBuf::from(d).join("Trash")),
        None => std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(|h| PathBuf::from(h).join(".local/share/Trash")),
    }
}

#[cfg(all(unix, not(target_os = "android")))]
pub(crate) mod unix {
    use super::*;
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};

    /// Presun do koša; `domovsky` – domovský kôš (skúšky ho dajú do dočasného priečinka).
    pub fn do_kosa(cesta: &Path, domovsky: &Path) -> io::Result<()> {
        let cesta = std::path::absolute(cesta)?;
        let meta = fs::symlink_metadata(&cesta)?;
        // domovský kôš, keď je na tom istom disku; inak kôš na disku súboru ($topdir/.Trash-$uid)
        let rodic_domovskeho = domovsky.ancestors().find(|p| p.exists()).unwrap_or(Path::new("/"));
        let (kos, cesta_v_info) = if fs::metadata(rodic_domovskeho).is_ok_and(|m| m.dev() == meta.dev()) {
            (domovsky.to_path_buf(), cesta.clone())
        } else {
            let vrch = vrch_disku(&cesta, meta.dev());
            let uid = fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(meta.uid());
            let relativna = cesta.strip_prefix(&vrch).map(Path::to_path_buf).unwrap_or(cesta.clone());
            (vrch.join(format!(".Trash-{uid}")), relativna)
        };
        let (subory, info) = (kos.join("files"), kos.join("info"));
        for p in [&kos, &subory, &info] {
            if !p.is_dir() {
                fs::DirBuilder::new().recursive(true).mode(0o700).create(p)?;
            }
        }
        let meno = cesta
            .file_name()
            .ok_or_else(|| io::Error::other("súbor bez mena"))?
            .to_string_lossy()
            .into_owned();
        // vyhradiť meno výlučným vytvorením .trashinfo (pri zhode „meno (2).jpg“ …)
        let (stem, pripona) = match meno.rsplit_once('.') {
            Some((s, p)) if !s.is_empty() => (s.to_string(), format!(".{p}")),
            _ => (meno.clone(), String::new()),
        };
        for n in 1..10_000u32 {
            let kandidat = if n == 1 { meno.clone() } else { format!("{stem} ({n}){pripona}") };
            let info_subor = info.join(format!("{kandidat}.trashinfo"));
            if subory.join(&kandidat).exists() {
                continue;
            }
            let mut f = match OpenOptions::new().write(true).create_new(true).open(&info_subor) {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            };
            f.set_permissions(fs::Permissions::from_mode(0o600))?;
            let obsah = format!(
                "[Trash Info]\nPath={}\nDeletionDate={}\n",
                percentom(&cesta_v_info.to_string_lossy()),
                cas_utc(std::time::SystemTime::now())
            );
            f.write_all(obsah.as_bytes())?;
            drop(f);
            return match fs::rename(&cesta, subory.join(&kandidat)) {
                Ok(()) => Ok(()),
                Err(e) => {
                    // súbor ostal na mieste – vyhradené meno uvoľniť
                    let _ = fs::remove_file(&info_subor);
                    Err(e)
                }
            };
        }
        Err(io::Error::other("v koši nie je voľné meno"))
    }

    /// Najvyšší priečinok na tom istom disku (zariadení) ako súbor – vrch disku.
    fn vrch_disku(cesta: &Path, dev: u64) -> PathBuf {
        let mut vrch = cesta.parent().unwrap_or(Path::new("/")).to_path_buf();
        while let Some(r) = vrch.parent() {
            if fs::metadata(r).map(|m| m.dev()).ok() != Some(dev) {
                break;
            }
            vrch = r.to_path_buf();
        }
        vrch
    }

    /// Kódovanie cesty percentami (RFC 2396 ako v špecifikácii koša): okrem písmen, číslic a `-_.!~*'()/` sa
    /// každý bajt UTF-8 zapíše ako `%XX`.
    pub fn percentom(t: &str) -> String {
        let mut s = String::new();
        for b in t.bytes() {
            if b.is_ascii_alphanumeric() || b"-_.!~*'()/".contains(&b) {
                s.push(b as char);
            } else {
                s.push_str(&format!("%{b:02X}"));
            }
        }
        s
    }

    /// RRRR-MM-DDThh:mm:ss (UTC) z času systému.
    pub fn cas_utc(t: std::time::SystemTime) -> String {
        let s = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let (dni, v_dni) = (s.div_euclid(86_400), s.rem_euclid(86_400));
        // občiansky dátum z počtu dní od 1. 1. 1970 (algoritmus H. Hinnanta, „days_from_civil“ naopak)
        let z = dni + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let r = yoe + era * 400 + i64::from(m <= 2);
        format!("{r:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", v_dni / 3600, v_dni % 3600 / 60, v_dni % 60)
    }
}

// Volania kôša systému Windows (shell32, kernel32) – bez nich sa kôš nedá použiť; balík inak `unsafe` zakazuje.
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use super::*;
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    struct ShFileOpStructW {
        hwnd: *mut core::ffi::c_void,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: *mut core::ffi::c_void,
        lpsz_progress_title: *const u16,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHFileOperationW(op: *mut ShFileOpStructW) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(koren: *const u16) -> u32;
    }

    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;
    const DRIVE_FIXED: u32 = 3;

    pub fn do_kosa(cesta: &Path) -> io::Result<()> {
        let cesta = std::path::absolute(cesta)?;
        // koreň disku („C:\“); na vymeniteľnom a sieťovom disku by Windows zmazal natrvalo
        let koren: Vec<u16> = cesta
            .components()
            .next()
            .map(|c| {
                let mut p = PathBuf::from(c.as_os_str());
                p.push("\\");
                p
            })
            .unwrap_or_default()
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        // SAFETY: `koren` je reťazec UTF-16 ukončený nulou, platný počas volania.
        if unsafe { GetDriveTypeW(koren.as_ptr()) } != DRIVE_FIXED {
            return Err(io::Error::other("kôš je len na pevnom disku – súbor ostal"));
        }
        // zoznam ciest končí dvoma nulami
        let od: Vec<u16> = cesta.as_os_str().encode_wide().chain([0, 0]).collect();
        let mut op = ShFileOpStructW {
            hwnd: core::ptr::null_mut(),
            w_func: FO_DELETE,
            p_from: od.as_ptr(),
            p_to: core::ptr::null(),
            f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI,
            f_any_operations_aborted: 0,
            h_name_mappings: core::ptr::null_mut(),
            lpsz_progress_title: core::ptr::null(),
        };
        // SAFETY: `op` je platná štruktúra SHFILEOPSTRUCTW, `od` (zoznam ciest ukončený dvoma nulami) žije dlhšie
        // ako volanie; ostatné ukazovatele sú nulové, ako dovoľuje dokumentácia funkcie.
        let r = unsafe { SHFileOperationW(&mut op) };
        if r != 0 || op.f_any_operations_aborted != 0 {
            return Err(io::Error::other(format!("kôš systému odmietol presun (kód {r})")));
        }
        Ok(())
    }
}

// ----------------------------------------------------------------------------------- karta potvrdenia

/// Rozloženie karty potvrdenia (body okna).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KartaKosa {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// tlačidlá Presunúť do koša a Zrušiť: [x, y, w, h]
    pub presunut: [f32; 4],
    pub zrusit: [f32; 4],
}

const OKRAJ: f32 = 24.0;
const NADPIS_KARTY: &str = "Presunúť do koša?";
const VYSVETLENIE: &str = "Fotka aj súbor XMP vedľa nej sa presunú do koša systému – dajú sa z neho obnoviť.";
pub const PRESUNUT: &str = "Presunúť do koša";
pub const ZRUSIT: &str = "Zrušiť";

/// Rozloží kartu v strede okna.
pub fn rozloz(pismo: &Pismo, sirka: f32, vyska: f32) -> KartaKosa {
    let w = 520.0f32.min(sirka - 24.0).max(240.0);
    let h = 196.0;
    let (x, y) = (((sirka - w) / 2.0).round(), ((vyska - h) / 2.0).round());
    let sirka_tl = |t: &str| pismo.sirka(t, TEXT.velkost, TEXT.hrubka.max(1.5)) + 2.0 * 16.0;
    let (wp, wz) = (sirka_tl(PRESUNUT), sirka_tl(ZRUSIT));
    let ty = y + h - OKRAJ - TLACIDLO;
    let zrusit = [x + w - OKRAJ - wz, ty, wz, TLACIDLO];
    let presunut = [zrusit[0] - 12.0 - wp, ty, wp, TLACIDLO];
    KartaKosa { x, y, w, h, presunut, zrusit }
}

impl KartaKosa {
    /// Tlačidlo na bode: `Some(true)` = Presunúť, `Some(false)` = Zrušiť.
    pub fn na_bode(&self, x: f32, y: f32) -> Option<bool> {
        let v = |[bx, by, bw, bh]: [f32; 4]| x >= bx && x < bx + bw && y >= by && y < by + bh;
        if v(self.presunut) {
            Some(true)
        } else if v(self.zrusit) {
            Some(false)
        } else {
            None
        }
    }

    pub fn obsahuje(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// Nakreslí kartu: nadpis, meno súboru, vysvetlenie, Presunúť do koša a Zrušiť (zamerané tlačidlo s rámikom,
/// predvolené Zrušiť).
pub fn kresli(
    k: &mut Kreslic,
    t: &Tema,
    karta: &KartaKosa,
    meno: &str,
    presunut: bool,
    pod_mysou: Option<bool>,
) {
    let (x0, y0, w, h) = (karta.x, karta.y, karta.w, karta.h);
    k.tien(x0, y0, w, h, R_VELKE, 18.0, t.tien.max(4));
    k.obdlznik(x0, y0, w, h, R_VELKE, t.plocha_vyssia);
    k.ram_dnu(x0, y0, w, h, R_VELKE, 1.0, t.okraj_silny);
    k.ikona(orchidea_vzhlad::ikony::Ikona::Odstranit, x0 + OKRAJ, y0 + 22.0, 20.0, t.text);
    k.text(NADPIS_KARTY, x0 + OKRAJ + 30.0, y0 + 38.0, NADPIS_VELKY, t.text);
    let vnutri = w - 2.0 * OKRAJ;
    let m = k.pismo.skrat(meno, vnutri, TEXT.velkost, TEXT.hrubka);
    k.text(&m, x0 + OKRAJ, y0 + 76.0, TEXT, t.text);
    let mut yy = y0 + 104.0;
    for riadok in orchidea_vzhlad::prvky_tv::zalom(k, VYSVETLENIE, vnutri, TEXT).iter().take(2) {
        k.text(riadok, x0 + OKRAJ, yy, TEXT, t.text_druhy);
        yy += 20.0;
    }
    for (je_presun, [bx, by, _, bh], druh, text) in
        [(true, karta.presunut, Druh::Druhe, PRESUNUT), (false, karta.zrusit, Druh::Hlavne, ZRUSIT)]
    {
        let stav = if presunut == je_presun {
            Stav::Zamerany
        } else if pod_mysou == Some(je_presun) {
            Stav::PodMysou
        } else {
            Stav::Bezny
        };
        prvky::tlacidlo(k, t, druh, stav, false, bx, by, bh, None, Some(text));
    }
}

#[cfg(all(test, unix, not(target_os = "android")))]
mod skusky {
    use super::*;

    #[test]
    fn kos_podla_freedesktop() {
        let cas =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap();
        let koren = std::env::temp_dir().join(format!("pohlad_kos_{cas}"));
        let fotky = koren.join("Fotky leto");
        std::fs::create_dir_all(&fotky).unwrap();
        let kos = koren.join("data/Trash");
        let foto = fotky.join("more č.1.jpg");
        std::fs::write(&foto, b"jpeg").unwrap();
        std::fs::write(fotky.join("more č.1.jpg.xmp"), b"xmp").unwrap();
        let subory = subory_fotky(&foto);
        assert_eq!(subory.len(), 2, "fotka a jej XMP");
        for s in &subory {
            unix::do_kosa(s, &kos).unwrap();
        }
        assert!(!foto.exists());
        assert_eq!(std::fs::read(kos.join("files/more č.1.jpg")).unwrap(), b"jpeg");
        let info = std::fs::read_to_string(kos.join("info/more č.1.jpg.trashinfo")).unwrap();
        assert!(info.starts_with("[Trash Info]\nPath=/"), "{info}");
        assert!(info.contains("Fotky%20leto/more%20%C4%8D.1.jpg\n"), "{info}");
        assert!(info.contains("DeletionDate=2"), "{info}");
        // rovnaké meno znova: „meno (2).jpg“
        std::fs::write(&foto, b"druha").unwrap();
        unix::do_kosa(&foto, &kos).unwrap();
        assert_eq!(std::fs::read(kos.join("files/more č.1 (2).jpg")).unwrap(), b"druha");
        assert!(kos.join("info/more č.1 (2).jpg.trashinfo").exists());
        // neexistujúci súbor: chyba, vyhradené meno sa neponechá
        assert!(unix::do_kosa(&fotky.join("nie.jpg"), &kos).is_err());
        assert!(!kos.join("info/nie.jpg.trashinfo").exists());
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// Prehliadač: Delete otvorí kartu (predvolené Zrušiť), Esc ju zavrie, ◀▶ prepne na Presunúť, Enter presunie
    /// fotku aj jej XMP do koša a ukáže ďalšiu.
    #[test]
    fn prehliadac_kos_s_potvrdenim() {
        use crate::prehliadac::{Povel, Prehliadac, Vstup};
        use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
        use std::sync::Arc;
        let cas =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap();
        let koren = std::env::temp_dir().join(format!("pohlad_kos_okno_{cas}"));
        let fotky = koren.join("fotky");
        std::fs::create_dir_all(&fotky).unwrap();
        for (i, m) in ["a.png", "b.png", "c.png"].iter().enumerate() {
            let o = Obraz::novy(8, 6, Model::Rgb, false, Vzorky::U8(vec![40 * i as u8 + 20; 144])).unwrap();
            std::fs::write(
                fotky.join(m),
                orchidea_formaty::zapis(&o, orchidea_formaty::Format::Png).unwrap(),
            )
            .unwrap();
        }
        std::fs::write(fotky.join("b.png.xmp"), b"<x:xmpmeta/>").unwrap();
        let mut p = Prehliadac::novy(Arc::new(|| {}));
        p.nastav_kos(koren.join("Trash"));
        let cakaj = |p: &mut Prehliadac| {
            let start = std::time::Instant::now();
            while p.pracuje() && start.elapsed() < std::time::Duration::from_secs(30) {
                p.spracuj_pozadie();
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            p.spracuj_pozadie();
        };
        p.vstup(Vstup::Velkost { sirka: 1000, vyska: 700 });
        p.vstup(Vstup::Otvor(fotky.join("b.png")));
        cakaj(&mut p);
        assert!(p.vstup(Vstup::Povel(Povel::DoKosa)));
        assert!(p.karta_kosa());
        assert!(p.esc() && !p.karta_kosa(), "Esc zavrie kartu");
        // Enter na predvolenom Zrušiť nič nezmaže
        p.vstup(Vstup::Povel(Povel::DoKosa));
        p.vstup(Vstup::Znak('\r'));
        assert!(!p.karta_kosa() && fotky.join("b.png").exists());
        // ▶ na Presunúť a Enter
        p.vstup(Vstup::Povel(Povel::DoKosa));
        let mut pl = orchidea_pismo::Platno::nove(1000, 700, 0);
        p.vykresli(&mut pl);
        p.vstup(Vstup::Povel(Povel::Dalsi));
        p.vstup(Vstup::Znak('\r'));
        cakaj(&mut p);
        assert!(!fotky.join("b.png").exists() && !fotky.join("b.png.xmp").exists());
        assert!(koren.join("Trash/files/b.png").exists() && koren.join("Trash/files/b.png.xmp").exists());
        assert!(fotky.join("a.png").exists() && fotky.join("c.png").exists());
        assert!(p.titulok().contains("c.png"), "ďalšia fotka: {}", p.titulok());
        assert_eq!(p.pocet(), 2);
        let _ = std::fs::remove_dir_all(&koren);
    }

    #[test]
    fn cas_a_percenta() {
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_765_100_000);
        assert_eq!(unix::cas_utc(t), "2025-12-07T09:33:20");
        assert_eq!(unix::cas_utc(std::time::UNIX_EPOCH), "1970-01-01T00:00:00");
        assert_eq!(unix::percentom("/a b/č.jpg"), "/a%20b/%C4%8D.jpg");
    }
}
