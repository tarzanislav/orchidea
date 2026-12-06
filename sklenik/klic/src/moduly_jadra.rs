//! H30: moduly jadra pre hybrid – grafický procesor V3D na RPi 4, 400 a 5.
//!
//! Na RPi 3 B+ kreslí Mesa cez ovládač obrazu vc4 (V3D 2.1 je jeho súčasť). Na RPi 4, 400 a 5 je 3D grafika
//! samostatný ovládač `v3d`, ktorý v jadre karty ostáva modulom (`sklenik/jadro.config`: správca systému moduly
//! inak nenahráva – GPU nehreje). Bez neho Mesa v hybride kreslí softvérovo (llvmpipe): aplikácia je pomalá
//! a krabička sa hreje. Preto (claude/hybrid-s2.md 3.2, 3.6 bod 1):
//!
//! - CI zostaví `v3d.ko` a jeho závislosti (`gpu-sched`, `drm_shmem_helper`) presne pre jadrá karty a dá ich do
//!   systému v pamäti (initramfs8) aj do balíka aktualizácie (R264) – vždy do
//!   `/usr/lib/orchidea/moduly/<jadro>/` s poradím nahrávania v `poradie.txt`;
//!   `kernel8` = RPi 4/400 (stránky 4 kB), `kernel_2712` = RPi 5 (stránky 16 kB). Obe jadrá majú rovnaké meno
//!   verzie (`6.12.x-sklenik`), preto sa priečinok vyberá podľa veľkosti stránky bežiaceho jadra.
//! - KLÍČ moduly nahrá vlastným volaním `finit_module` (bez modprobe) **až tesne pred štartom hybridu**, počká na
//!   uzol `/dev/dri/renderD*` ovládača v3d (devtmpfs ho vytvorí sám, udev netreba) – vrstva /dev hybridu (R402) ho
//!   potom skopíruje – a **po skončení hybridu ich uvoľní** (`delete_module`), aby GPU nebežalo.
//! - Hybrid ide aj bez modulov: len riadok do záznamu a Mesa kreslí softvérovo.

use crate::sys;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Moduly jadra v systéme v pamäti (initramfs na karte aj balík aktualizácie R264 – rovnaká cesta).
pub const PRIECINOK: &str = "usr/lib/orchidea/moduly";
/// Zoznam a poradie nahrávania (zapisuje CI): `jadro=`, `stranka=`, riadky `modul=<súbor>.ko`.
pub const PORADIE: &str = "poradie.txt";
/// Modul, kvôli ktorému sa to celé robí.
const V3D: &str = "v3d";
/// Najdlhšie čakanie na uzol renderD po nahratí (sonda ovládača môže čakať na takt alebo napájanie).
const CAKANIE_NA_ZARIADENIE: Duration = Duration::from_secs(3);
/// Ako dlho po skončení hybridu sa ešte skúša uvoľniť používaný modul (procesy hybridu práve zanikajú).
const CAKANIE_NA_UVOLNENIE: Duration = Duration::from_secs(30);

/// Potrebuje doska samostatný ovládač V3D? Podľa `/proc/device-tree/compatible` (zoznam oddelený nulami):
/// BCM2711 (RPi 4, 400, CM4) a BCM2712 (RPi 5, CM5). RPi 0–3 majú V3D v ovládači vc4.
pub fn potrebuje_v3d(compatible: &[u8]) -> bool {
    compatible.split(|&b| b == 0).any(|c| c == b"brcm,bcm2711" || c == b"brcm,bcm2712")
}

/// Priečinok modulov pre bežiace jadro podľa veľkosti stránky (obe jadrá RPi majú to isté meno verzie).
pub fn jadro_podla_stranky(stranka: usize) -> Option<&'static str> {
    match stranka {
        4096 => Some("kernel8"),
        16384 => Some("kernel_2712"),
        _ => None,
    }
}

/// Obsah `poradie.txt`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Poradie {
    /// verzia jadra, pre ktoré sú moduly zostavené (`uname -r`)
    pub jadro: Option<String>,
    /// veľkosť stránky jadra v bajtoch
    pub stranka: Option<usize>,
    /// súbory modulov v poradí nahrávania (závislosti najprv)
    pub moduly: Vec<String>,
}

/// Bezpečné meno súboru modulu: písmená, číslice, `_`, `-` a prípona `.ko` (žiadne cesty).
fn platne_meno_suboru(s: &str) -> bool {
    s.strip_suffix(".ko").is_some_and(|m| {
        !m.is_empty() && m.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    })
}

pub fn poradie_z_textu(t: &str) -> Result<Poradie, String> {
    let mut p = Poradie::default();
    for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
        match r.split_once('=') {
            Some(("jadro", v)) => p.jadro = Some(v.trim().to_string()),
            Some(("stranka", v)) => {
                p.stranka = Some(v.trim().parse().map_err(|_| format!("neplatná stránka „{v}“"))?)
            }
            Some(("modul", v)) if platne_meno_suboru(v.trim()) => p.moduly.push(v.trim().to_string()),
            Some(("modul", v)) => return Err(format!("neplatné meno modulu „{v}“")),
            _ => {} // neznáme riadky – novšie CI
        }
    }
    if p.moduly.is_empty() {
        return Err("zoznam modulov je prázdny".into());
    }
    Ok(p)
}

/// Meno modulu v jadre zo súboru: `gpu-sched.ko` → `gpu_sched` (jadro mení „-“ na „_“).
pub fn meno_modulu(subor: &str) -> String {
    subor.trim_end_matches(".ko").replace('-', "_")
}

/// `vermagic` z časti `.modinfo` modulu (`vermagic=6.12.47-sklenik SMP preempt mod_unload modversions aarch64`).
pub fn vermagic(modul: &[u8]) -> Option<String> {
    const KLUC: &[u8] = b"vermagic=";
    let i = modul.windows(KLUC.len()).position(|w| w == KLUC)? + KLUC.len();
    let koniec = modul[i..].iter().position(|&b| b == 0)? + i;
    std::str::from_utf8(&modul[i..koniec]).ok().map(str::to_string)
}

/// Sedí modul na bežiace jadro? Prvé slovo `vermagic` = verzia jadra (`/proc/sys/kernel/osrelease`). Verzie
/// symbolov (modversions) overí jadro samo pri nahratí.
pub fn over_modul(modul: &[u8], jadro: &str) -> Result<(), String> {
    let v = vermagic(modul).ok_or("modul bez vermagic")?;
    match v.split_whitespace().next() {
        Some(j) if j == jadro => Ok(()),
        j => Err(format!("modul je pre jadro {}, beží {jadro}", j.unwrap_or("?"))),
    }
}

/// Moduly na nahratie pre bežiace jadro: priečinok podľa stránky, kontrola `jadro=` a `stranka=` zo zoznamu.
/// `Ok(None)` = pre toto jadro moduly nie sú (32-bitové jadro, iná doska, starší systém v pamäti).
pub fn plan(
    koren: &Path,
    stranka: usize,
    jadro: &str,
) -> Result<Option<(&'static str, Vec<PathBuf>)>, String> {
    let Some(meno) = jadro_podla_stranky(stranka) else { return Ok(None) };
    let d = koren.join(PRIECINOK).join(meno);
    let Ok(t) = fs::read_to_string(d.join(PORADIE)) else { return Ok(None) };
    let p = poradie_z_textu(&t)?;
    if let Some(j) = p.jadro.as_deref().filter(|j| *j != jadro) {
        return Err(format!("moduly {meno} sú pre jadro {j}, beží {jadro}"));
    }
    if let Some(s) = p.stranka.filter(|s| *s != stranka) {
        return Err(format!("moduly {meno} sú pre stránky {s} B, jadro má {stranka} B"));
    }
    Ok(Some((meno, p.moduly.iter().map(|m| d.join(m)).collect())))
}

/// Počítadlo použitia modulu z `/proc/modules` (`v3d 270336 1 - Live 0x…` → 1).
pub fn pocitadlo(proc_modules: &str, meno: &str) -> Option<u32> {
    proc_modules.lines().find_map(|r| {
        let mut s = r.split_whitespace();
        (s.next() == Some(meno)).then(|| s.nth(1).and_then(|c| c.parse().ok())).flatten()
    })
}

/// Uzol renderD ovládača v3d podľa `/sys/class/drm/renderD*/device/driver` (napr. `renderD128`).
pub fn render_v3d(sys_drm: &Path) -> Option<String> {
    let mut mena: Vec<String> = fs::read_dir(sys_drm)
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|m| m.starts_with("renderD"))
        .collect();
    mena.sort();
    mena.into_iter().find(|m| {
        fs::read_link(sys_drm.join(m).join("device/driver"))
            .is_ok_and(|c| c.file_name().is_some_and(|n| n == V3D))
    })
}

fn je_v_jadre(meno: &str) -> bool {
    Path::new("/sys/module").join(meno).exists()
}

fn verzia_jadra() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().to_string()
}

/// Nahrá moduly v poradí; vráti mená tých, ktoré nahral tento volajúci (už prítomné preskočí). Pri chybe uvoľní,
/// čo nahral, a vráti dôvod.
fn nahraj_vsetky(subory: &[PathBuf], jadro: &str) -> Result<Vec<String>, String> {
    let mut nahrate: Vec<String> = Vec::new();
    for s in subory {
        let subor = s.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let meno = meno_modulu(&subor);
        if je_v_jadre(&meno) {
            continue;
        }
        let r = fs::read(s)
            .map_err(|e| format!("{subor}: {e}"))
            .and_then(|d| over_modul(&d, jadro).map_err(|e| format!("{subor}: {e}")))
            .and_then(|()| {
                let f = fs::File::open(s).map_err(|e| format!("{subor}: {e}"))?;
                match sys::nahraj_modul(&f) {
                    Ok(()) => Ok(true),
                    Err(e) if e.raw_os_error() == Some(17) => Ok(false), // EEXIST – medzitým nahratý
                    Err(e) => Err(format!("{subor}: jadro ho odmietlo ({e})")),
                }
            });
        match r {
            Ok(true) => nahrate.push(meno),
            Ok(false) => {}
            Err(e) => {
                uvolni_vsetky(&mut nahrate);
                return Err(e);
            }
        }
    }
    Ok(nahrate)
}

/// Uvoľní moduly v opačnom poradí; v zozname ostanú tie, ktoré sa uvoľniť nedali (používané).
fn uvolni_vsetky(nahrate: &mut Vec<String>) -> Option<io::Error> {
    while let Some(m) = nahrate.last() {
        match sys::uvolni_modul(m) {
            Ok(()) => {
                nahrate.pop();
            }
            Err(e) if e.raw_os_error() == Some(2) => {
                nahrate.pop(); // ENOENT – už nie je v jadre
            }
            Err(e) => return Some(e),
        }
    }
    None
}

/// Riadok do záznamu po nahratí.
pub fn riadok_nahraty(ms: u128, render: Option<&str>) -> String {
    match render {
        Some(r) => format!("hybrid – grafika: v3d nahratý ({ms} ms, {r})"),
        None => format!(
            "hybrid – grafika: v3d nahratý, ale zariadenie renderD sa za {} s neobjavilo (popis hardvéru, \
             prekrytie vc4-kms-v3d?) – uvoľnený, Mesa kreslí softvérovo (llvmpipe)",
            CAKANIE_NA_ZARIADENIE.as_secs()
        ),
    }
}

/// Riadok do záznamu, keď sa v3d nenahral – hybrid ide ďalej so softvérovým kreslením.
pub fn riadok_bez_v3d(dovod: &str) -> String {
    format!("hybrid – grafika: v3d sa nenahral – {dovod}; Mesa kreslí softvérovo (llvmpipe)")
}

/// Stav grafiky hybridu v hlavnej slučke KLÍČA.
#[derive(Debug, Default)]
pub struct Grafika {
    /// moduly nahraté pred hybridom (v poradí nahratia) – po hybride sa uvoľnia
    nahrate: Vec<String>,
    /// od kedy sa po skončení hybridu skúša uvoľniť
    uvolnovanie_od: Option<Instant>,
}

impl Grafika {
    /// Pred štartom hybridu: na RPi 4/400/5 nahrá v3d, ak ešte nie je. Vráti riadok do záznamu (`None` = doska ho
    /// nepotrebuje – RPi 0–3, TV krabičky).
    pub fn pred_hybridom(&mut self) -> Option<String> {
        let compatible = fs::read("/proc/device-tree/compatible").unwrap_or_default();
        if !potrebuje_v3d(&compatible) {
            return None;
        }
        let sys_drm = Path::new("/sys/class/drm");
        if let Some(r) = render_v3d(sys_drm) {
            return Some(format!("hybrid – grafika: v3d už je v jadre ({r})"));
        }
        let jadro = verzia_jadra();
        let stranka = sys::velkost_stranky();
        let subory = match plan(Path::new("/"), stranka, &jadro) {
            Ok(Some((_, s))) => s,
            Ok(None) => {
                return Some(riadok_bez_v3d(&format!(
                    "modul pre toto jadro ({jadro}, stránky {stranka} B) nie je v systéme (staršia karta – príde \
                     aktualizáciou)"
                )));
            }
            Err(e) => return Some(riadok_bez_v3d(&e)),
        };
        let t = Instant::now();
        let mut nahrate = match nahraj_vsetky(&subory, &jadro) {
            Ok(n) => n,
            Err(e) => return Some(riadok_bez_v3d(&e)),
        };
        let mut render = render_v3d(sys_drm);
        while render.is_none() && t.elapsed() < CAKANIE_NA_ZARIADENIE {
            std::thread::sleep(Duration::from_millis(20));
            render = render_v3d(sys_drm);
        }
        let ms = t.elapsed().as_millis();
        if render.is_none() {
            // GPU nepoužiteľné – hneď späť (chladný systém); čo sa nedá uvoľniť, skúsi sa znova po hybride
            uvolni_vsetky(&mut nahrate);
        }
        self.nahrate = nahrate;
        self.uvolnovanie_od = None;
        Some(riadok_nahraty(ms, render.as_deref()))
    }

    /// Po skončení hybridu (volá sa v každom kroku hlavnej slučky mimo hybridu): uvoľní nahraté moduly. Vráti
    /// riadok do záznamu, keď sú uvoľnené alebo keď to po 30 s vzdá; `None` = nič nenahral alebo sa ešte skúša
    /// (procesy hybridu práve zanikajú a držia zariadenie).
    pub fn po_hybride(&mut self) -> Option<String> {
        if self.nahrate.is_empty() {
            return None;
        }
        let od = *self.uvolnovanie_od.get_or_insert_with(Instant::now);
        let mena = self.nahrate.join(", ");
        match uvolni_vsetky(&mut self.nahrate) {
            None => {
                self.uvolnovanie_od = None;
                Some(riadok_uvolneny(&mena, od.elapsed().as_millis()))
            }
            Some(_) if od.elapsed() < CAKANIE_NA_UVOLNENIE => None,
            Some(e) => {
                let proc_modules = fs::read_to_string("/proc/modules").unwrap_or_default();
                let zvysok = std::mem::take(&mut self.nahrate);
                self.uvolnovanie_od = None;
                let p = zvysok.last().and_then(|m| pocitadlo(&proc_modules, m));
                Some(riadok_neuvolneny(&zvysok.join(", "), &e.to_string(), p))
            }
        }
    }
}

/// Riadok do záznamu po uvoľnení modulov.
pub fn riadok_uvolneny(mena: &str, ms: u128) -> String {
    format!("hybrid – grafika: v3d uvoľnený – GPU vypnuté (moduly {mena}; {ms} ms po konci hybridu)")
}

/// Riadok do záznamu, keď jadro moduly neuvoľnilo ani po 30 s.
pub fn riadok_neuvolneny(mena: &str, chyba: &str, pocitadlo: Option<u32>) -> String {
    let p = pocitadlo.map_or_else(String::new, |p| format!(", počítadlo použitia {p}"));
    format!(
        "hybrid – grafika: moduly {mena} ostávajú nahraté – jadro ich neuvoľnilo ({chyba}{p}); GPU nečinné"
    )
}

/// H30: skúška v emulátore (QEMU, `sklenik.skuska=1`): moduly pre bežiace jadro sa nahrajú a hneď uvoľnia –
/// skutočné jadro karty tak samo overí vermagic a verzie symbolov (bez zariadenia V3D sa ovládač len zaregistruje).
/// `None` = pre toto jadro moduly nie sú.
pub fn skuska_pri_starte() -> Option<String> {
    let jadro = verzia_jadra();
    let stranka = sys::velkost_stranky();
    let (meno, subory) = match plan(Path::new("/"), stranka, &jadro) {
        Ok(Some(p)) => p,
        Ok(None) => return None,
        Err(e) => return Some(format!("moduly jadra (H30): {e} – skúška preskočená")),
    };
    let t = Instant::now();
    match nahraj_vsetky(&subory, &jadro) {
        Ok(mut nahrate) => {
            let mena = nahrate.join(", ");
            let ms = t.elapsed().as_millis();
            match uvolni_vsetky(&mut nahrate) {
                None => {
                    Some(format!("moduly jadra (H30): skúška {meno} – {mena} nahraté a uvoľnené ({ms} ms)"))
                }
                Some(e) => Some(format!(
                    "moduly jadra (H30): skúška {meno} – {mena} nahraté, ale neuvoľnené ({e}; ostáva {})",
                    nahrate.join(", ")
                )),
            }
        }
        Err(e) => Some(format!("moduly jadra (H30): skúška {meno} – CHYBA: {e}")),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h30_doska_s_vlastnym_v3d() {
        assert!(potrebuje_v3d(b"raspberrypi,4-model-b\0brcm,bcm2711\0"));
        assert!(potrebuje_v3d(b"raspberrypi,400\0brcm,bcm2711\0"));
        assert!(potrebuje_v3d(b"raspberrypi,5-model-b\0brcm,bcm2712\0"));
        assert!(!potrebuje_v3d(b"raspberrypi,3-model-b-plus\0brcm,bcm2837\0"), "RPi 3: V3D vo vc4");
        assert!(!potrebuje_v3d(b"amediatech,x96-air\0amlogic,sm1\0"));
        assert!(!potrebuje_v3d(b"brcm,bcm2711x\0"), "len celé položky");
        assert!(!potrebuje_v3d(b""));
    }

    #[test]
    fn h30_priecinok_podla_stranky() {
        assert_eq!(jadro_podla_stranky(4096), Some("kernel8"));
        assert_eq!(jadro_podla_stranky(16384), Some("kernel_2712"));
        assert_eq!(jadro_podla_stranky(65536), None);
    }

    #[test]
    fn h30_poradie_z_textu() {
        let t = "# H30\njadro=6.12.47-sklenik\nstranka=16384\nmodul=gpu-sched.ko\nmodul=drm_shmem_helper.ko\n\
                 modul=v3d.ko\nnove=nieco\n";
        let p = poradie_z_textu(t).unwrap();
        assert_eq!(p.jadro.as_deref(), Some("6.12.47-sklenik"));
        assert_eq!(p.stranka, Some(16384));
        assert_eq!(p.moduly, ["gpu-sched.ko", "drm_shmem_helper.ko", "v3d.ko"]);
        assert!(poradie_z_textu("modul=../v3d.ko\n").is_err(), "žiadne cesty");
        assert!(poradie_z_textu("modul=v3d\n").is_err(), "len .ko");
        assert!(poradie_z_textu("jadro=6.12\n").is_err(), "bez modulov");
        assert!(poradie_z_textu("stranka=x\nmodul=v3d.ko\n").is_err());
        assert_eq!(meno_modulu("gpu-sched.ko"), "gpu_sched");
        assert_eq!(meno_modulu("v3d.ko"), "v3d");
    }

    fn modul(vermagic: &str) -> Vec<u8> {
        let mut d = b"\x7fELF....license=GPL\0".to_vec();
        d.extend_from_slice(format!("vermagic={vermagic}\0name=v3d\0").as_bytes());
        d
    }

    #[test]
    fn h30_vermagic_a_jadro() {
        let m = modul("6.12.47-sklenik SMP preempt mod_unload modversions aarch64");
        assert_eq!(
            vermagic(&m).as_deref(),
            Some("6.12.47-sklenik SMP preempt mod_unload modversions aarch64")
        );
        assert!(over_modul(&m, "6.12.47-sklenik").is_ok());
        let e = over_modul(&m, "6.18.64-sklenik").unwrap_err();
        assert!(e.contains("6.12.47-sklenik") && e.contains("6.18.64-sklenik"), "{e}");
        assert!(over_modul(b"\x7fELF bez popisu", "6.12.47-sklenik").is_err());
        assert!(vermagic(b"vermagic=bez konca").is_none());
    }

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("h30-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn h30_plan_podla_jadra_a_stranky() {
        let k = docasny("plan");
        assert_eq!(plan(&k, 4096, "6.12.47-sklenik"), Ok(None), "bez modulov v systéme");
        for (meno, stranka) in [("kernel8", 4096), ("kernel_2712", 16384)] {
            let d = k.join(PRIECINOK).join(meno);
            fs::create_dir_all(&d).unwrap();
            fs::write(
                d.join(PORADIE),
                format!("jadro=6.12.47-sklenik\nstranka={stranka}\nmodul=gpu-sched.ko\nmodul=v3d.ko\n"),
            )
            .unwrap();
        }
        let (meno, s) = plan(&k, 16384, "6.12.47-sklenik").unwrap().unwrap();
        assert_eq!(meno, "kernel_2712");
        assert_eq!(
            s,
            [
                k.join("usr/lib/orchidea/moduly/kernel_2712/gpu-sched.ko"),
                k.join("usr/lib/orchidea/moduly/kernel_2712/v3d.ko")
            ]
        );
        assert_eq!(plan(&k, 4096, "6.12.47-sklenik").unwrap().unwrap().0, "kernel8");
        // jadro Amlogic (rovnaký systém v pamäti initramfs8, stránky 4 kB) – iná verzia jadra
        assert!(plan(&k, 4096, "6.18.64-sklenik").unwrap_err().contains("6.18.64"));
        assert_eq!(plan(&k, 65536, "6.12.47-sklenik"), Ok(None));
        // zlý priečinok (stránka v zozname nesedí)
        fs::write(k.join(PRIECINOK).join("kernel8").join(PORADIE), "stranka=16384\nmodul=v3d.ko\n").unwrap();
        assert!(plan(&k, 4096, "6.12.47-sklenik").unwrap_err().contains("16384"));
        let _ = fs::remove_dir_all(&k);
    }

    #[test]
    fn h30_pocitadlo_pouzitia() {
        let p = "v3d 270336 1 - Live 0xffffffc000a00000\ngpu_sched 49152 1 v3d, Live 0xffffffc000980000\n";
        assert_eq!(pocitadlo(p, "v3d"), Some(1));
        assert_eq!(pocitadlo(p, "gpu_sched"), Some(1));
        assert_eq!(pocitadlo(p, "drm_shmem_helper"), None);
    }

    #[test]
    fn h30_render_podla_ovladaca() {
        let k = docasny("drm");
        let ovladace = k.join("ovladace");
        for o in ["vc4", "v3d"] {
            fs::create_dir_all(ovladace.join(o)).unwrap();
        }
        assert_eq!(render_v3d(&k), None);
        for (uzol, o) in [("card0", "vc4"), ("renderD128", "vc4"), ("renderD129", "v3d")] {
            let d = k.join(uzol).join("device");
            fs::create_dir_all(&d).unwrap();
            std::os::unix::fs::symlink(ovladace.join(o), d.join("driver")).unwrap();
        }
        assert_eq!(render_v3d(&k).as_deref(), Some("renderD129"));
        let _ = fs::remove_dir_all(&k);
    }

    /// Vlastné volania jadra bez skutočného modulu: neexistujúci modul sa neuvoľní, prázdny súbor sa nenahrá
    /// (bez práv EPERM, s právami ENOENT/EINVAL – v žiadnom prípade sa nič nezmení).
    #[test]
    fn h30_volania_jadra_bez_modulu() {
        assert!(sys::uvolni_modul("h30_neexistujuci_modul").is_err());
        let d = docasny("volania");
        let prazdny = d.join("prazdny.ko");
        fs::write(&prazdny, b"").unwrap();
        assert!(sys::nahraj_modul(&fs::File::open(&prazdny).unwrap()).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn h30_riadky_zaznamu() {
        assert_eq!(
            riadok_nahraty(42, Some("renderD128")),
            "hybrid – grafika: v3d nahratý (42 ms, renderD128)"
        );
        assert!(riadok_nahraty(3000, None).contains("llvmpipe"));
        let r = riadok_bez_v3d("v3d.ko: jadro ho odmietlo (Exec format error)");
        assert!(
            r.starts_with("hybrid – grafika: v3d sa nenahral – v3d.ko") && r.ends_with("(llvmpipe)"),
            "{r}"
        );
        // bez nahratých modulov nič neuvoľňuje a nič nepíše
        assert_eq!(
            riadok_uvolneny("gpu_sched, drm_shmem_helper, v3d", 12),
            "hybrid – grafika: v3d uvoľnený – GPU vypnuté (moduly gpu_sched, drm_shmem_helper, v3d; 12 ms po konci \
             hybridu)"
        );
        let r = riadok_neuvolneny("v3d", "Resource temporarily unavailable (os error 11)", Some(1));
        assert!(r.contains("v3d ostávajú") && r.contains("počítadlo použitia 1"), "{r}");
        // bez nahratých modulov nič neuvoľňuje a nič nepíše
        let mut g = Grafika::default();
        assert_eq!(g.po_hybride(), None);
    }
}
