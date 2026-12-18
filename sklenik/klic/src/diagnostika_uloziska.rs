//! **H317 – diagnostika karty a USB kľúča Hýfou** (`HYFA ulozisko …` → zberač `HYFA_DENNIK_*`).
//!
//! Raz za štart (po dobehnutí merania, vo vlákne kontroly karty) a len pri `hyfa=ano`:
//! - **registre karty SD** CID (výrobca, OEM, meno, revízia, dátum – sériové číslo sa nepíše) a CSD (kapacita podľa
//!   karty, ochrana proti zápisu) – `sklenik_korene::skuska_uloziska::{cid, csd}`; pri USB kľúči výrobca a model;
//! - **chyby V/V z jadra** od štartu (`I/O error`, `Buffer I/O error`, chyby FAT, prechod na len čítanie);
//! - **len na čítanie**: jadro (`/sys/block/*/ro`), CSD a pripojenia (`/proc/mounts`);
//! - **rýchlosť čítania** (16 MiB z dátovej časti, vyrovnávacia pamäť jadra zahodená) a **zápisu** (4 MiB do voľného
//!   miesta dátovej časti, pôvodný obsah sa vráti);
//! - **falošná kapacita** – bezpečná skúška **len na voľnom mieste dátovej časti** (podľa oboch kópií FAT, oddiel
//!   výlučne otvorený = nepripojený, pod zámkom zápisu karty, pôvodný obsah sa vráti); systémová (1.) časť nikdy;
//! - **opotrebenie** – karty SD ani USB kľúče ho štandardne nehlásia (eMMC áno, ale tú nečítame) → `nedostupne`;
//! - **teplota kľúča** – len ak ju jadro dáva (hwmon pri disku), inak `-`.
//!
//! **Vnútorná pamäť (eMMC – X96) sa nikdy nečíta ani nezapisuje** (pokyny projektu) – riadok `vynechane_vnutorna`.

use sklenik_korene::skuska_uloziska::{self as su, Kapacita, MIB, Zapis};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// `O_EXCL` pre blokové zariadenie: otvorenie zlyhá, ak je oddiel pripojený.
const O_EXCL: i32 = 0o200;
/// Koľko sa číta na rýchlosť (bajtov).
const CITANIE_B: u64 = 16 * MIB;
/// Koľko sa zapisuje na rýchlosť (bajtov) – do voľného miesta, s vrátením.
const ZAPIS_B: u64 = 4 * MIB;
/// Rovnomerných vzoriek falošnej kapacity (plus mocniny dvoch).
const VZORIEK: u64 = 96;
/// Pomalšie čítanie/zápis = odporúčanie výmeny (MB/s).
const POMALE_MBS: f64 = 2.0;

/// Blokové zariadenie s čítaním priamo z média: `flush` = `fdatasync` + zahodenie vyrovnávacej pamäte jadra
/// (`POSIX_FADV_DONTNEED`), takže čítanie po zápise ide z karty, nie z RAM.
pub struct PriamyDisk {
    f: File,
}

impl PriamyDisk {
    /// Výlučne (`O_EXCL` – pripojený oddiel jadro nepustí) na čítanie aj zápis.
    pub fn vylucne(cesta: &str) -> io::Result<PriamyDisk> {
        use std::os::unix::fs::OpenOptionsExt;
        let f = OpenOptions::new().read(true).write(true).custom_flags(O_EXCL).open(cesta)?;
        crate::sys::zabudni_v_pamati(&f);
        Ok(PriamyDisk { f })
    }
}

impl Read for PriamyDisk {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.f.read(b)
    }
}

impl Write for PriamyDisk {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.f.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.f.sync_data()?;
        crate::sys::zabudni_v_pamati(&self.f);
        Ok(())
    }
}

impl Seek for PriamyDisk {
    fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
        self.f.seek(p)
    }
}

fn citaj(p: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(p).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

fn bez_medzier(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join("_")
}

/// Chyby V/V disku `disk` v zázname jadra od štartu: (počet, prechod na len čítanie).
pub fn chyby_jadra(kmsg: &str, disk: &str) -> (u32, bool) {
    let (mut n, mut ro) = (0, false);
    for r in kmsg.lines() {
        let t = r.split_once(';').map_or(r, |(_, t)| t);
        let m = t.to_lowercase();
        if !m.contains(disk) || m.contains("klíč") {
            continue;
        }
        if m.contains("i/o error")
            || m.contains("blk_update_request")
            || m.contains("fat-fs") && m.contains("error")
            || m.contains("ext4-fs error")
            || (m.starts_with("mmc")
                && (m.contains("timeout") || m.contains("error -110") || m.contains("error -84")))
        {
            n += 1;
        }
        if m.contains("write protect is on")
            || (m.contains("read-only") && (m.contains("remount") || m.contains("set read-only")))
        {
            ro = true;
        }
    }
    (n, ro)
}

/// Chyby V/V spúšťacieho disku od štartu – záznam jadra sa číta najviac raz za [`ChybyIo::OBNOVA`] (chladne).
#[derive(Debug, Default)]
pub struct ChybyIo {
    kedy: Option<std::time::Instant>,
    pocet: u32,
}

impl ChybyIo {
    pub const OBNOVA: std::time::Duration = std::time::Duration::from_secs(120);

    pub fn pocet(&mut self, disk: &str) -> u32 {
        if self.kedy.is_none_or(|k| k.elapsed() >= Self::OBNOVA) {
            self.kedy = Some(std::time::Instant::now());
            self.pocet = chyby_jadra(&crate::kontrola_karty::kmsg_od_startu(), disk).0;
        }
        self.pocet
    }
}

/// Pripojený oddiel disku len na čítanie (`/proc/mounts`).
pub fn pripojeny_len_citanie(mounts: &str, disk: &str) -> bool {
    mounts.lines().any(|r| {
        let mut c = r.split_whitespace();
        let (zdroj, _, _, volby) = (c.next(), c.next(), c.next(), c.next());
        zdroj.is_some_and(|z| z.trim_start_matches("/dev/").starts_with(disk))
            && volby.is_some_and(|v| v.split(',').any(|x| x == "ro"))
    })
}

/// Výsledok diagnostiky (pre riadok, súhrn zdravia a odporúčanie).
#[derive(Debug, Clone, Default)]
pub struct Diagnostika {
    pub disk: String,
    pub druh: &'static str,
    pub hlasena: u64,
    pub popis: String,
    pub csd_kapacita: Option<u64>,
    pub ro: bool,
    pub chyby_io: u32,
    pub citanie_mbs: Option<f64>,
    pub zapis_mbs: Option<f64>,
    pub kapacita: Option<Result<Kapacita, String>>,
    pub zapisovatelnost: Option<Zapis>,
    pub teplota: Option<f64>,
    pub poznamka: Vec<String>,
}

impl Diagnostika {
    /// Treba kartu (kľúč) vymeniť?
    pub fn vymenit(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if matches!(&self.kapacita, Some(Ok(k)) if k.falosna(k.hlasena)) {
            v.push("falosna_kapacita");
        }
        if matches!(&self.kapacita, Some(Ok(k)) if !k.v_poriadku() && !k.falosna(k.hlasena)) {
            v.push("chybne_miesta");
        }
        if self.ro || matches!(self.zapisovatelnost, Some(Zapis::LenCitanie)) {
            v.push("len_citanie");
        }
        if self.chyby_io > 0 {
            v.push("chyby_io");
        }
        if self.citanie_mbs.is_some_and(|r| r < POMALE_MBS) || self.zapis_mbs.is_some_and(|r| r < POMALE_MBS)
        {
            v.push("pomala");
        }
        if self.csd_kapacita.is_some_and(|c| c + 64 * MIB < self.hlasena) {
            v.push("csd_mensia_ako_hlasena");
        }
        v
    }

    /// Riadok denníka `HYFA ulozisko …`.
    pub fn riadok(&self) -> String {
        let f1 = |x: Option<f64>| x.map_or("-".into(), |x| format!("{x:.1}"));
        let kap = match &self.kapacita {
            Some(Ok(k)) => su::riadok_kapacity(k),
            Some(Err(e)) => format!("falosna=nezistene dovod={}", bez_medzier(e)),
            None => "falosna=nezistene".into(),
        };
        let vym = self.vymenit();
        format!(
            "HYFA ulozisko disk={} druh={} hlasena_mib={} csd_mib={} {} ro={} chyby_io={} citanie_mbs={} \
             zapis_mbs={} {kap} zapisovatelnost={} opotrebenie=nedostupne teplota={} odporucanie={}{} (H317)",
            self.disk,
            self.druh,
            self.hlasena / MIB,
            self.csd_kapacita.map_or("-".into(), |c| (c / MIB).to_string()),
            self.popis,
            if self.ro { "ano" } else { "nie" },
            self.chyby_io,
            f1(self.citanie_mbs),
            f1(self.zapis_mbs),
            self.zapisovatelnost.as_ref().map_or("-", Zapis::slovo),
            f1(self.teplota),
            if vym.is_empty() { "ziadne".to_string() } else { format!("vymenit:{}", vym.join(",")) },
            if self.poznamka.is_empty() {
                String::new()
            } else {
                format!(" poznamka={}", self.poznamka.join(","))
            }
        )
    }
}

/// Teplota disku z hwmon (°C), ak ju jadro dáva (napr. ovládač `drivetemp`).
fn teplota_disku(disk: &str) -> Option<f64> {
    let d = fs::read_dir(format!("/sys/block/{disk}/device/hwmon")).ok()?;
    d.flatten()
        .find_map(|e| citaj(e.path().join("temp1_input")))
        .and_then(|t| t.parse::<f64>().ok())
        .map(|m| m / 1000.0)
}

/// Rýchlosť čítania: `CITANIE_B` od `od` (vyrovnávacia pamäť jadra zahodená pred čítaním).
fn rychlost_citania(cesta: &str, od: u64) -> io::Result<f64> {
    let mut f = File::open(cesta)?;
    crate::sys::zabudni_v_pamati(&f);
    let t = su::zmeraj_citanie(&mut f, od, CITANIE_B, MIB, &mut |_, _| true)?;
    Ok(su::rychlost_mbs(CITANIE_B, t))
}

/// Skúšky na voľnom mieste dátovej časti `oddiel` (nepripojenej, pod zámkom zápisu karty): falošná kapacita,
/// zapisovateľnosť a rýchlosť zápisu – všetko s vrátením pôvodného obsahu.
fn skusky_volneho(oddiel: &str, zaciatok: u64, velkost: u64, d: &mut Diagnostika) {
    let _z = crate::kontrola_karty::ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
    let mut disk = match PriamyDisk::vylucne(&format!("/dev/{oddiel}")) {
        Ok(x) => x,
        Err(e) if e.raw_os_error() == Some(16) => {
            d.kapacita = Some(Err("oddiel_pripojeny".into()));
            return;
        }
        Err(e) => {
            d.kapacita = Some(Err(format!("otvorenie_{e}")));
            return;
        }
    };
    let useky = match su::volne_useky_fat(&mut disk) {
        Ok(u) => u,
        Err(e) => {
            d.kapacita = Some(Err(format!("fat_{e}")));
            return;
        }
    };
    let semeno =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |t| t.as_nanos() as u64);
    let body = su::body_vo_volnom(&useky, zaciatok, velkost, 4096, VZORIEK);
    if body.is_empty() {
        d.kapacita = Some(Err("bez_volneho_miesta".into()));
        return;
    }
    d.kapacita = Some(
        su::falosna_kapacita_v_bodoch(&mut disk, &body, velkost, 4096, semeno, true, &mut |_, _| true)
            .map(|mut k| {
                // adresy na celý disk
                k.hlasena = zaciatok + velkost;
                k.overene_do = if k.prvy_zly.is_some() { zaciatok + k.overene_do } else { k.hlasena };
                k
            })
            .map_err(|e| e.to_string()),
    );
    d.zapisovatelnost = Some(su::zapisovatelnost(&mut disk, body[0], 4096, semeno ^ 1, true));
    // rýchlosť zápisu: prvý voľný úsek s ZAPIS_B, obsah sa prečíta a vráti
    if let Some(&(od, _)) = useky.iter().find(|(od, do_)| do_ - od.div_ceil(MIB) * MIB >= ZAPIS_B) {
        let od = od.div_ceil(MIB) * MIB;
        let mut povodne = vec![0u8; ZAPIS_B as usize];
        let vysledok = disk
            .seek(SeekFrom::Start(od))
            .and_then(|_| disk.read_exact(&mut povodne))
            .and_then(|()| su::zmeraj_zapis(&mut disk, od, ZAPIS_B, MIB, semeno ^ 2, &mut |_, _| true));
        // vrátiť vždy, keď sa podarilo prečítať (aj po chybe zápisu)
        let vratene =
            disk.seek(SeekFrom::Start(od)).and_then(|_| disk.write_all(&povodne)).and_then(|()| disk.flush());
        match (vysledok, vratene) {
            (Ok(t), Ok(())) => d.zapis_mbs = Some(su::rychlost_mbs(ZAPIS_B, t)),
            (Err(e), _) | (_, Err(e)) => d.poznamka.push(format!("zapis_{}", bez_medzier(&e.to_string()))),
        }
    }
}

/// Diagnostika disku `disk` (`mmcblk0`, `sda`); `popis` – „SD karta“, „USB kľúč“, „vstavaná eMMC“.
pub fn diagnostikuj(disk: &str, popis: &str) -> Diagnostika {
    let sys = format!("/sys/block/{disk}");
    let mut d = Diagnostika {
        disk: disk.to_string(),
        druh: crate::zaznam::druh_disku(disk).1,
        hlasena: citaj(format!("{sys}/size")).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0) * 512,
        ..Diagnostika::default()
    };
    // vnútorná pamäť sa nikdy nedotýka (X96 – Android ostáva nedotknutý)
    if popis.contains("eMMC") || d.druh == "eMMC" {
        d.poznamka.push("vynechane_vnutorna".into());
        return d;
    }
    if disk.starts_with("mmcblk") {
        let cid = citaj(format!("{sys}/device/cid")).and_then(|t| su::cid(&t));
        let csd = citaj(format!("{sys}/device/csd")).and_then(|t| su::csd(&t));
        d.popis = cid.map_or("karta=-".into(), |c| {
            format!(
                "vyrobca=0x{:02x} oem={} meno={} revizia={}.{} vyrobena={}-{:02}",
                c.vyrobca,
                bez_medzier(&c.oem),
                bez_medzier(&c.meno),
                c.revizia.0,
                c.revizia.1,
                c.vyrobena.0,
                c.vyrobena.1
            )
        });
        if let Some(c) = csd {
            d.csd_kapacita = Some(c.kapacita);
            d.ro |= c.trvalo_len_citanie || c.docasne_len_citanie;
        }
    } else {
        let v = citaj(format!("{sys}/device/vendor")).map_or("-".into(), |t| bez_medzier(&t));
        let m = citaj(format!("{sys}/device/model")).map_or("-".into(), |t| bez_medzier(&t));
        d.popis = format!("vyrobca={v} model={m}");
        d.teplota = teplota_disku(disk);
    }
    d.ro |= citaj(format!("{sys}/ro")).as_deref() == Some("1");
    let (chyby, ro_jadro) = chyby_jadra(&crate::kontrola_karty::kmsg_od_startu(), disk);
    d.chyby_io = chyby;
    d.ro |= ro_jadro || pripojeny_len_citanie(&fs::read_to_string("/proc/mounts").unwrap_or_default(), disk);
    // dátová časť = 2. oddiel (1. – systémová – sa nikdy nezapisuje)
    let oddiel = sklenik_korene::oddiel::meno_oddielu(disk, 2);
    let blok = format!("/sys/class/block/{oddiel}");
    let zaciatok = citaj(format!("{blok}/start")).and_then(|s| s.parse::<u64>().ok()).map(|s| s * 512);
    let velkost = citaj(format!("{blok}/size")).and_then(|s| s.parse::<u64>().ok()).map(|s| s * 512);
    let (Some(zaciatok), Some(velkost)) = (zaciatok, velkost) else {
        d.poznamka.push("bez_datovej_casti".into());
        return d;
    };
    match rychlost_citania(&format!("/dev/{disk}"), zaciatok) {
        Ok(r) => d.citanie_mbs = Some(r),
        Err(e) => d.poznamka.push(format!("citanie_{}", bez_medzier(&e.to_string()))),
    }
    if d.ro {
        d.kapacita = Some(Err("len_citanie".into()));
    } else {
        skusky_volneho(&oddiel, zaciatok, velkost, &mut d);
    }
    d
}

/// Riadok `HYFA ulozisko …` pre disk (volá vlákno kontroly karty raz za štart pri `hyfa=ano`).
pub fn riadok(disk: &str, popis: &str) -> String {
    let t = std::time::Instant::now();
    let d = diagnostikuj(disk, popis);
    let mut r = d.riadok();
    r.insert_str(r.len() - " (H317)".len(), &format!(" trvanie_s={:.1}", t.elapsed().as_secs_f64()));
    r
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn chyby_jadra_a_len_citanie() {
        let kmsg = "3,100,5000,-;blk_update_request: I/O error, dev mmcblk0, sector 123 op 0x1:(WRITE)\n\
                    3,101,5001,-;Buffer I/O error on dev mmcblk0p2, logical block 9\n\
                    3,102,5002,-;FAT-fs (mmcblk0p2): error, fat_get_cluster: invalid cluster chain\n\
                    3,103,5003,-;FAT-fs (mmcblk0p2): Filesystem has been set read-only\n\
                    6,104,5004,-;sd 0:0:0:0: [sda] Write Protect is on\n\
                    3,105,5005,-;Buffer I/O error on dev sda1, logical block 1\n";
        assert_eq!(chyby_jadra(kmsg, "mmcblk0"), (3, true));
        assert_eq!(chyby_jadra(kmsg, "sda"), (1, true));
        assert_eq!(chyby_jadra("", "sda"), (0, false));
        let mounts = "/dev/mmcblk0p1 /mnt/a vfat ro,relatime 0 0\n/dev/sda1 /mnt/b vfat rw,relatime 0 0\n";
        assert!(pripojeny_len_citanie(mounts, "mmcblk0"));
        assert!(!pripojeny_len_citanie(mounts, "sda"));
    }

    #[test]
    fn riadok_a_odporucanie() {
        let mut d = Diagnostika {
            disk: "mmcblk0".into(),
            druh: "SD",
            hlasena: 32 << 30,
            popis: "vyrobca=0x03 oem=SD meno=SC32G revizia=8.0 vyrobena=2023-04".into(),
            csd_kapacita: Some(32 << 30),
            citanie_mbs: Some(21.5),
            zapis_mbs: Some(9.0),
            zapisovatelnost: Some(Zapis::Ano),
            kapacita: Some(Ok(Kapacita {
                hlasena: 32 << 30,
                overene_do: 32 << 30,
                vzoriek: 120,
                zlych: 0,
                zabalenych: 0,
                prvy_zly: None,
                zrkadlo: None,
            })),
            ..Diagnostika::default()
        };
        let r = d.riadok();
        assert!(
            r.starts_with("HYFA ulozisko disk=mmcblk0 druh=SD hlasena_mib=32768 csd_mib=32768 vyrobca=0x03"),
            "{r}"
        );
        assert!(
            r.contains(" falosna=nie ") && r.contains("odporucanie=ziadne") && r.ends_with("(H317)"),
            "{r}"
        );
        d.kapacita = Some(Ok(Kapacita {
            hlasena: 32 << 30,
            overene_do: 8 << 30,
            vzoriek: 120,
            zlych: 40,
            zabalenych: 40,
            prvy_zly: Some(8 << 30),
            zrkadlo: Some((8 << 30, 0)),
        }));
        d.chyby_io = 2;
        let r = d.riadok();
        assert!(
            r.contains("falosna=ano") && r.contains("odporucanie=vymenit:falosna_kapacita,chyby_io"),
            "{r}"
        );
        // vnútorná pamäť sa nedotkne – ani čítanie sysfs okrem veľkosti
        let e = diagnostikuj("mmcblk9", "vstavaná eMMC");
        assert_eq!(e.poznamka, vec!["vynechane_vnutorna".to_string()]);
        assert!(e.kapacita.is_none() && e.citanie_mbs.is_none());
    }
}
