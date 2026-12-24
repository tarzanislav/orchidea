//! H33 (A, 6. 12. 2026): **zavádzacie súbory Raspberry Pi po sieti** – jadro, systém v pamäti (initramfs), popisy
//! hardvéru (DTB), prekrytia a `cmdline.txt` – s **jednorazovým skúšobným štartom firmvéru (tryboot)** a návratom.
//!
//! Aktualizácia R264 mení len KLÍČ a súbory systému v pamäti; jadro na zavádzacom oddiele karty ostávalo staré
//! (05 RPi 400, 04 RPi 3 B+, 06 RPi 5: „hybrid – jadro: squashfs ✗ overlay ✗ uinput ✗“) a vlastník musel kartu
//! prepísať Zapisovačom. Tento modul to robí po sieti, **predvolene vypnutý** ([`zapnute`]).
//!
//! **Firmvér Raspberry Pi (dokumentácia raspberrypi.com, „Fail-safe OS updates (tryboot)“ a „config.txt“):**
//! - príznak `tryboot` je jednorazový – firmvér ho pri štarte zmaže a namiesto `config.txt` načíta `tryboot.txt`;
//!   pád alebo reštart počas skúšky = ďalší štart so starým `config.txt`. Podporujú ho všetky modely (RPi 4 B
//!   rev. 1.0 a 1.1 len s EEPROM bez ochrany proti zápisu);
//! - z Linuxu: reštart s argumentom `"0 tryboot"` (`LINUX_REBOOT_CMD_RESTART2`) – jadro Raspberry Pi pošle
//!   firmvéru `RPI_FIRMWARE_SET_REBOOT_FLAGS` (0x00038064) s hodnotou 1; KLÍČ ho pre istotu pošle aj sám ([`crate::vcio`]);
//! - `os_prefix` sa pridá pred mená súborov systému (jadro, initramfs, `cmdline.txt`, DTB, prekrytia); ak v novom
//!   priečinku nie je očakávané jadro a DTB, firmvér predponu **ignoruje** (štart zo súborov v koreni); prekrytia
//!   berie z priečinka sady len vtedy, keď je v ňom `overlays/README`; absolútna cesta (`/…`) predponu obíde.
//!
//! **Postup** (krabička nečinná, aktualizácia R264 potvrdená, nebeží hybrid ani film – ako sťahovanie médií):
//! 1. Popis balíka `zavadzanie-aarch64` tej istej verzie ako bežiaci KLÍČ (zberač, R264) → porovnanie s aktívnou
//!    sadou na karte (koreň karty, alebo priečinok `zavadzanie-a/` / `zavadzanie-b/`).
//!    Spúšťa ju len iné jadro, DTB, prekrytie, `config.txt` alebo `cmdline.txt` – nie systém v pamäti (initramfs mení
//!    každá verzia KLÍČA, ten prináša R264). Balík CI initramfs nenesie: sada ho berie z koreňa karty absolútnou
//!    cestou `/initramfs8.cpio.gz` (ak by ho balík niesol a zmestil sa, zapíše sa do sady).
//! 2. Pri rozdiele: stiahnu sa len súbory pre tento model; zapíšu sa do **druhej sady** (nikdy nie do aktívnej),
//!    každý so `fsync` a overením odtlačku BLAKE3 čítaním z karty; v sade aj `popis.txt`, `config-sady.txt`,
//!    `cmdline.txt` so značkou `sklenik.sada=<a|b>` a `overlays/README`. Nakoniec `tryboot.txt` (nový súbor +
//!    overenie + premenovanie). Staré súbory (koreň, aktívna sada, `config.txt`) sa nemenia.
//! 3. Reštart s príznakom tryboot (pokus sa zapíše pred reštartom).
//! 4. Po štarte: značka v `/proc/cmdline` = skúšaná sada → beží nová sada; **potvrdí ju overená odpoveď zberača**
//!    (rovnako ako „aktualizácia potvrdená“, R264) → `config.txt` sa prepíše na nastavenie sady (nový súbor +
//!    overenie + premenovanie; pôvodný `config.txt` sa raz odloží do `zavadzanie/config-z-karty.txt`), `tryboot.txt`
//!    preč. Bez potvrdenia do 15 min bežný reštart → starý `config.txt`.
//! 5. Značka nesedí (firmvér sa vrátil sám, pád, strážny časovač, vypnutie) → ďalší pokus; po
//!    [`NAJVIAC_POKUSOV`] zlyhaná verzia („aktualizácia jadra zlyhala – návrat“), sada a `tryboot.txt` preč.
//!
//! X96 (S905X3), Odroid C4 a Allwinner sa ho netýkajú (iný zavádzač; do vnútornej pamäte X96 sa nezapisuje nič; Amlogic
//! rieši H262 cez náš U-Boot – [`crate::jadro_amlogic`]) –
//! pracuje len na modeloch Raspberry Pi so 64-bitovým systémom ([`Model`]).

use sklenik_korene::aktualizacia::{self as balik, Balik, Subor};
use std::io;
use std::path::PathBuf;

/// Druh balíka na zberači (`_aktualizacia/zavadzanie-aarch64`); procesor = procesor KLÍČA v identite krabičky.
pub const DRUH: &str = "zavadzanie";
/// Prepínač na zavádzacom oddiele karty (koreň): súbor zapne funkciu na tejto krabičke.
pub const PREPINAC: &str = "JADRO-PO-SIETI.TXT";
/// Prepínač pre všetky krabičky (A rozhodne po prvej skúške s vlastníkom).
pub const ZAPNUTE_VSADE: bool = false;
/// Prepínač podľa čísla krabičky (začiatok mena z nastavenia karty, napr. `"05"`) – bez vyberania karty.
pub const ZAPNUTE_KRABICKY: &[&str] = &[];
/// Prepínač podľa modelu dosky – vlastník 6. 12. 2026 16:35 schválil prvú skúšku na **06 RPi 5** (jediná RPi 5
/// medzi krabičkami; meno na karte nemusí začínať číslom).
pub const ZAPNUTE_MODELY: &[Model] = &[Model::Rpi5];
/// Stav na karte (priečinok `zavadzanie/`).
const STAV: &str = "zavadzanie/stav.txt";
const ZALOHA_CONFIG: &str = "zavadzanie/config-z-karty.txt";
pub const TRYBOOT: &str = "tryboot.txt";
pub const CONFIG: &str = "config.txt";
pub const CMDLINE: &str = "cmdline.txt";
/// Popis firmvéru vydania (formát popisu balíka – cesty, veľkosti, odtlačky BLAKE3; súbory firmvéru v balíku nie sú).
pub const FIRMVER: &str = "firmver.txt";
/// Popis sady (súbory s odtlačkami) a jej nastavenie firmvéru (budúci `tryboot.txt` a `config.txt`).
const POPIS_SADY: &str = "popis.txt";
const CONFIG_SADY: &str = "config-sady.txt";
const README_PREKRYTI: &str = "overlays/README";
/// Značka sady v príkazovom riadku jadra (parameter s bodkou jadro nepošle procesu 1, len do `/proc/cmdline`).
pub const ZNACKA: &str = "sklenik.sada=";
/// Najviac skúšobných štartov jednej verzie (vypnutie počas skúšky je tiež pokus – ako R264).
pub const NAJVIAC_POKUSOV: u32 = 2;
/// Po toľkých zlyhaných verziách bez jedinej úspešnej sa na tomto modeli už neskúša (tryboot zrejme nefunguje).
pub const NAJVIAC_ZLYHANI: usize = 3;
/// Voľné miesto, ktoré musí na oddiele po zápise sady ostať (merania, aktualizácia R264).
pub const REZERVA: u64 = 8 << 20;
/// Systém v pamäti 64-bitových RPi.
pub const INITRAMFS: &str = "initramfs8.cpio.gz";

// ---------------------------------------------------------------- model a súbory

/// Model dosky podľa `/proc/device-tree/model`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// RPi 3 B, 3 A+, Compute Module 3/3+.
    Rpi3,
    /// RPi 3 B+.
    Rpi3Plus,
    Rpi02,
    /// RPi 4 B (`stara` – rev. 1.0 alebo 1.1).
    Rpi4 {
        stara: bool,
    },
    Rpi400,
    Cm4,
    Rpi5,
    Rpi500,
    Cm5,
    /// Iná doska (RPi 1, 2, Zero, Amlogic, Allwinner …) – modul nič nerobí.
    Ina,
}

/// Rodina čipu – určuje jadro, DTB a firmvér na karte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rodina {
    /// BCM2837 (RPi 3, Zero 2 W): `kernel8.img`, `bcm2710-*.dtb`, firmvér `bootcode.bin`, `start.elf`, `fixup.dat`.
    Bcm2837,
    /// BCM2711 (RPi 4, 400, CM4): `kernel8.img`, `bcm2711-*.dtb`, firmvér `start4.elf`, `fixup4.dat`.
    Bcm2711,
    /// BCM2712 (RPi 5, 500, CM5): `kernel_2712.img`, `bcm2712*.dtb`; firmvér je v EEPROM, nie na karte.
    Bcm2712,
}

pub fn model_z_textu(t: &str) -> Model {
    let t = t.trim_end_matches('\0').trim();
    let Some(z) = t.strip_prefix("Raspberry Pi ") else { return Model::Ina };
    let rev = z.rsplit_once(" Rev ").map(|(_, r)| r.trim()).unwrap_or("");
    if z.starts_with("400") {
        Model::Rpi400
    } else if z.starts_with("500") {
        Model::Rpi500
    } else if z.starts_with("4 Model B") {
        Model::Rpi4 { stara: rev == "1.0" || rev == "1.1" }
    } else if z.starts_with("5 Model B") {
        Model::Rpi5
    } else if z.starts_with("3 Model B Plus") {
        Model::Rpi3Plus
    } else if z.starts_with("3 Model") {
        Model::Rpi3
    } else if z.starts_with("Zero 2") {
        Model::Rpi02
    } else if z.starts_with("Compute Module 4") {
        Model::Cm4
    } else if z.starts_with("Compute Module 5") {
        Model::Cm5
    } else if z.starts_with("Compute Module 3") {
        Model::Rpi3
    } else {
        Model::Ina
    }
}

impl Model {
    pub fn rodina(self) -> Option<Rodina> {
        match self {
            Model::Rpi3 | Model::Rpi3Plus | Model::Rpi02 => Some(Rodina::Bcm2837),
            Model::Rpi4 { .. } | Model::Rpi400 | Model::Cm4 => Some(Rodina::Bcm2711),
            Model::Rpi5 | Model::Rpi500 | Model::Cm5 => Some(Rodina::Bcm2712),
            Model::Ina => None,
        }
    }
}

/// Podpora skúšobného štartu (tryboot) podľa dokumentácie Raspberry Pi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Podpora {
    /// Dokumentovaná a bežná cesta (RPi 4, 400, 5 – zavádzač v EEPROM).
    Ano,
    /// Podľa dokumentácie áno, na krabičke ešte neoverené – dôvod.
    Overit(&'static str),
    Nie(&'static str),
}

pub fn podpora(m: Model) -> Podpora {
    match m {
        Model::Rpi4 { stara: true } => Podpora::Overit(
            "RPi 4 B rev. 1.0/1.1 – tryboot len s EEPROM bez ochrany proti zápisu (dokumentácia Raspberry Pi)",
        ),
        Model::Rpi4 { .. } | Model::Rpi400 | Model::Cm4 | Model::Rpi5 | Model::Rpi500 | Model::Cm5 => {
            Podpora::Ano
        }
        Model::Rpi3 | Model::Rpi3Plus | Model::Rpi02 => Podpora::Overit(
            "RPi 3/Zero 2 W – podľa dokumentácie áno (firmvér start.elf), na krabičke ešte neoverené",
        ),
        Model::Ina => Podpora::Nie("nie je Raspberry Pi so 64-bitovým systémom"),
    }
}

/// Čo je súbor balíka pre daný model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    Jadro,
    Initramfs,
    Dtb,
    Prekrytie,
    Config,
    Cmdline,
    /// Firmvér na karte – porovná sa a ohlási, po sieti sa zatiaľ nemení (neprejde skúšobným štartom).
    Firmver,
    /// Súbor pre iný model.
    Iny,
}

pub fn druh_suboru(r: Rodina, cesta: &str) -> Druh {
    let (jadro, dtb, firmver): (&str, &str, &[&str]) = match r {
        Rodina::Bcm2837 => ("kernel8.img", "bcm2710-", &["bootcode.bin", "start.elf", "fixup.dat"]),
        Rodina::Bcm2711 => ("kernel8.img", "bcm2711-", &["start4.elf", "fixup4.dat"]),
        Rodina::Bcm2712 => ("kernel_2712.img", "bcm2712", &[]),
    };
    if cesta == jadro {
        Druh::Jadro
    } else if cesta == INITRAMFS {
        Druh::Initramfs
    } else if cesta.starts_with(dtb) && cesta.ends_with(".dtb") && !cesta.contains('/') {
        Druh::Dtb
    } else if cesta.starts_with("overlays/") && cesta.ends_with(".dtbo") {
        Druh::Prekrytie
    } else if cesta == CONFIG {
        Druh::Config
    } else if cesta == CMDLINE {
        Druh::Cmdline
    } else if firmver.contains(&cesta) {
        Druh::Firmver
    } else {
        Druh::Iny
    }
}

/// Patrí súbor do sady (zapisuje sa do priečinka sady)?
fn do_sady(d: Druh) -> bool {
    matches!(d, Druh::Jadro | Druh::Initramfs | Druh::Dtb | Druh::Prekrytie)
}

// ---------------------------------------------------------------- sady a texty

/// Sada zavádzacích súborov na karte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sada {
    /// Súbory v koreni karty (zapísané Zapisovačom) – vždy poistka, nikdy sa nemenia.
    Koren,
    A,
    B,
}

impl Sada {
    pub fn priecinok(self) -> Option<&'static str> {
        match self {
            Sada::Koren => None,
            Sada::A => Some("zavadzanie-a"),
            Sada::B => Some("zavadzanie-b"),
        }
    }

    pub fn znak(self) -> &'static str {
        match self {
            Sada::Koren => "koren",
            Sada::A => "a",
            Sada::B => "b",
        }
    }

    pub fn z_textu(t: &str) -> Option<Sada> {
        match t.trim() {
            "koren" => Some(Sada::Koren),
            "a" => Some(Sada::A),
            "b" => Some(Sada::B),
            _ => None,
        }
    }

    /// Sada, do ktorej sa zapisuje nová verzia (nikdy nie aktívna).
    pub fn druha(self) -> Sada {
        match self {
            Sada::A => Sada::B,
            Sada::Koren | Sada::B => Sada::A,
        }
    }

    /// Cesta súboru sady na karte.
    pub fn cesta(self, subor: &str) -> String {
        match self.priecinok() {
            Some(p) => format!("{p}/{subor}"),
            None => subor.to_string(),
        }
    }
}

/// Sada podľa značky v príkazovom riadku jadra (`/proc/cmdline`); bez značky koreň karty.
pub fn sada_z_cmdline(cmdline: &str) -> Sada {
    cmdline
        .split_whitespace()
        .find_map(|w| w.strip_prefix(ZNACKA))
        .and_then(Sada::z_textu)
        .unwrap_or(Sada::Koren)
}

/// `cmdline.txt` sady: jeden riadok z balíka + značka sady.
pub fn cmdline_sady(zaklad: &str, s: Sada) -> String {
    let riadok: Vec<&str> = zaklad.split_whitespace().filter(|w| !w.starts_with(ZNACKA)).collect::<Vec<_>>();
    match s {
        Sada::Koren => format!("{}\n", riadok.join(" ")),
        _ => format!("{} {ZNACKA}{}\n", riadok.join(" "), s.znak()),
    }
}

/// Nastavenie firmvéru pre sadu (`tryboot.txt`, po potvrdení `config.txt`): `config.txt` z balíka, na konci
/// `os_prefix` sady. `initramfs_z_korena` – systém v pamäti z koreňa karty (absolútna cesta obíde predponu;
/// keď sa nový initramfs na kartu nezmestí).
pub fn config_sady(zaklad: &str, s: Sada, initramfs_z_korena: bool) -> String {
    let Some(p) = s.priecinok() else { return zaklad.to_string() };
    let mut t = String::new();
    for r in zaklad.lines() {
        let o = r.trim_start();
        if o.starts_with("os_prefix=") {
            continue;
        }
        let mut casti = o.split_whitespace();
        if initramfs_z_korena
            && casti.next() == Some("initramfs")
            && let Some(meno) = casti.next()
            && !meno.starts_with('/')
        {
            t += &r.replacen(meno, &format!("/{meno}"), 1);
        } else {
            t += r;
        }
        t.push('\n');
    }
    // firmvér číta z riadku najviac 98 znakov – krátke riadky bez diakritiky
    t += &format!(
        "\n[all]\n# ORCHIDEA OS (H33): zavadzacie subory zo sady {} - spravuje KLIC, rucne nemenit\n\
         # navrat na subory z korena karty: zavadzanie/config-z-karty.txt -> config.txt\nos_prefix={p}/\n",
        s.znak().to_uppercase()
    );
    t
}

// ---------------------------------------------------------------- stav

/// `zavadzanie/stav.txt` na karte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stav {
    /// Sada, z ktorej štartuje `config.txt`.
    pub aktivna: Sada,
    /// Verzia aktívnej sady (`None` – súbory zo Zapisovača).
    pub verzia: Option<String>,
    /// Sada na skúške a jej verzia.
    pub skusana: Option<(Sada, String)>,
    /// Skúšobné štarty skúšanej sady (zapíše sa pred reštartom).
    pub pokusov: u32,
    pub zlyhane: Vec<String>,
}

impl Default for Stav {
    fn default() -> Stav {
        Stav { aktivna: Sada::Koren, verzia: None, skusana: None, pokusov: 0, zlyhane: Vec::new() }
    }
}

impl Stav {
    pub fn z_textu(t: &str) -> Stav {
        let mut s = Stav::default();
        let verzia = |h: &str| Some(h.trim().to_string()).filter(|v| balik::platna_verzia(v));
        let mut skusana = None;
        let mut verzia_skusanej = None;
        for r in t.lines() {
            match r.split_once('=') {
                Some(("aktivna", h)) => s.aktivna = Sada::z_textu(h).unwrap_or(Sada::Koren),
                Some(("verzia", h)) => s.verzia = verzia(h),
                Some(("skusana", h)) => skusana = Sada::z_textu(h).filter(|x| *x != Sada::Koren),
                Some(("verzia_skusanej", h)) => verzia_skusanej = verzia(h),
                Some(("pokusov", h)) => s.pokusov = h.trim().parse().unwrap_or(NAJVIAC_POKUSOV),
                Some(("zlyhane", h)) => {
                    s.zlyhane =
                        h.split_whitespace().filter(|v| balik::platna_verzia(v)).map(String::from).collect()
                }
                _ => {}
            }
        }
        s.skusana = skusana.zip(verzia_skusanej).filter(|(x, _)| *x != s.aktivna);
        s
    }

    pub fn do_textu(&self) -> String {
        let (sk, vs) = match &self.skusana {
            Some((s, v)) => (s.znak(), v.as_str()),
            None => ("", ""),
        };
        format!(
            "# ORCHIDEA OS – zavádzacie súbory Raspberry Pi po sieti (H33). Nemeniť ručne.\n\
             aktivna={}\nverzia={}\nskusana={sk}\nverzia_skusanej={vs}\npokusov={}\nzlyhane={}\n",
            self.aktivna.znak(),
            self.verzia.as_deref().unwrap_or(""),
            self.pokusov,
            self.zlyhane.join(" ")
        )
    }

    /// Skúšanie na tomto modeli vzdať (opakovane zlyhalo a nikdy neuspelo – tryboot zrejme nefunguje)?
    pub fn vzdat(&self) -> bool {
        self.verzia.is_none() && self.zlyhane.len() >= NAJVIAC_ZLYHANI
    }
}

// ---------------------------------------------------------------- karta (súborový systém)

/// Zavádzací oddiel karty – skúšky dajú falošný v pamäti. Cesty sú relatívne ku koreňu oddielu, oddeľovač `/`.
pub trait Karta {
    fn citaj(&self, cesta: &str) -> Option<Vec<u8>>;
    /// Zapíše celý súbor (aj priečinky), `fsync` a zahodí ho z vyrovnávacej pamäte (ďalšie čítanie ide z karty).
    fn zapis(&mut self, cesta: &str, data: &[u8]) -> io::Result<()>;
    /// Premenuje súbor (aj na miesto existujúceho).
    fn premenuj(&mut self, z: &str, na: &str) -> io::Result<()>;
    fn zmaz(&mut self, cesta: &str);
    fn zmaz_priecinok(&mut self, cesta: &str);
    /// Voľné bajty na oddiele (`None` – nezistené).
    fn volne(&self) -> Option<u64>;
    fn je(&self, cesta: &str) -> bool {
        self.citaj(cesta).is_some()
    }
}

/// Karta pripojená v priečinku `koren`.
pub struct KartaNaDisku {
    pub koren: PathBuf,
}

impl KartaNaDisku {
    fn p(&self, cesta: &str) -> PathBuf {
        cesta.split('/').fold(self.koren.clone(), |p, k| p.join(k))
    }
}

impl Karta for KartaNaDisku {
    fn citaj(&self, cesta: &str) -> Option<Vec<u8>> {
        std::fs::read(self.p(cesta)).ok()
    }

    fn zapis(&mut self, cesta: &str, data: &[u8]) -> io::Result<()> {
        use std::io::Write;
        let p = self.p(cesta);
        if let Some(r) = p.parent() {
            std::fs::create_dir_all(r)?;
        }
        let mut f = std::fs::File::create(&p)?;
        f.write_all(data)?;
        f.sync_all()?;
        #[cfg(target_os = "linux")]
        crate::sys::zabudni_v_pamati(&f);
        Ok(())
    }

    fn premenuj(&mut self, z: &str, na: &str) -> io::Result<()> {
        std::fs::rename(self.p(z), self.p(na))
    }

    fn zmaz(&mut self, cesta: &str) {
        let _ = std::fs::remove_file(self.p(cesta));
    }

    fn zmaz_priecinok(&mut self, cesta: &str) {
        let _ = std::fs::remove_dir_all(self.p(cesta));
    }

    fn volne(&self) -> Option<u64> {
        #[cfg(target_os = "linux")]
        {
            crate::sys::volne_bajty(&self.koren.to_string_lossy()).ok()
        }
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
    }
}

fn citaj_stav(k: &dyn Karta) -> Stav {
    k.citaj(STAV).map(|d| Stav::z_textu(&String::from_utf8_lossy(&d))).unwrap_or_default()
}

/// Zapíše súbor a overí ho čítaním z karty.
pub(crate) fn zapis_overene(k: &mut dyn Karta, cesta: &str, data: &[u8]) -> Result<(), String> {
    k.zapis(cesta, data).map_err(|e| format!("zápis {cesta}: {e}"))?;
    match k.citaj(cesta) {
        Some(d) if balik::odtlacok(&d) == balik::odtlacok(data) => Ok(()),
        _ => Err(format!("{cesta}: po zápise na kartu nesedí odtlačok (karta?)")),
    }
}

/// Zapíše súbor celý nanovo pod dočasným menom, overí ho a premenuje na `cesta` (súbor je vždy celý starý alebo
/// celý nový – FAT pri premenovaní na existujúce meno prepíše jeho položku v priečinku).
pub(crate) fn zapis_atomicky(k: &mut dyn Karta, cesta: &str, data: &[u8]) -> Result<(), String> {
    let novy = format!("{cesta}.novy");
    zapis_overene(k, &novy, data)?;
    k.premenuj(&novy, cesta).map_err(|e| format!("premenovanie {novy}: {e}"))?;
    match k.citaj(cesta) {
        Some(d) if d == data => Ok(()),
        _ => Err(format!("{cesta}: po premenovaní nesedí obsah")),
    }
}

fn zapis_stav(k: &mut dyn Karta, s: &Stav) -> Result<(), String> {
    zapis_atomicky(k, STAV, s.do_textu().as_bytes())
}

// ---------------------------------------------------------------- porovnanie

/// Výsledok porovnania balíka s aktívnou sadou karty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Porovnanie {
    /// Súbory (cesty), ktoré sa líšia alebo chýbajú – neprázdne = treba novú sadu.
    pub rozdiely: Vec<String>,
    /// Firmvér na karte iný ako v balíku (len hlásenie – zapíše ho Zapisovač).
    pub firmver: Vec<String>,
    /// Súbory balíka, ktoré tento model potrebuje v sade (na stiahnutie).
    pub do_sady: Vec<Subor>,
}

/// Porovná balík `b` (s textami `config.txt` a `cmdline.txt` z balíka) s aktívnou sadou karty. `firmver` – popis
/// firmvéru z vydania ([`FIRMVER`], len odtlačky – súbory firmvéru balík nenesie). Iný systém v pamäti (initramfs)
/// sám novú sadu nevyžaduje – mení sa s každou verziou KLÍČA a ten prináša aktualizácia R264.
pub fn porovnaj(
    k: &dyn Karta,
    b: &Balik,
    r: Rodina,
    stav: &Stav,
    config: &str,
    cmdline: &str,
    firmver: Option<&Balik>,
) -> Porovnanie {
    let mut p = Porovnanie::default();
    let a = stav.aktivna;
    let rovnake = |cesta: &str, s: &Subor| {
        k.citaj(cesta).is_some_and(|d| d.len() as u64 == s.velkost && balik::odtlacok(&d) == s.odtlacok)
    };
    for s in &b.subory {
        match druh_suboru(r, &s.cesta) {
            d if do_sady(d) => {
                p.do_sady.push(s.clone());
                if d != Druh::Initramfs && !rovnake(&a.cesta(&s.cesta), s) {
                    p.rozdiely.push(s.cesta.clone());
                }
            }
            _ => {}
        }
    }
    for s in firmver.map(|f| f.subory.as_slice()).unwrap_or_default() {
        if druh_suboru(r, &s.cesta) == Druh::Firmver && !rovnake(&s.cesta, s) {
            p.firmver.push(s.cesta.clone());
        }
    }
    // nastavenie firmvéru: config.txt karty = nastavenie aktívnej sady z balíka (s ľubovoľným initramfs)
    let karta_config = k.citaj(CONFIG).map(|d| String::from_utf8_lossy(&d).to_string()).unwrap_or_default();
    if karta_config != config_sady(config, a, false) && karta_config != config_sady(config, a, true) {
        p.rozdiely.push(CONFIG.into());
    }
    let karta_cmdline = k.citaj(&a.cesta(CMDLINE)).map(|d| String::from_utf8_lossy(&d).to_string());
    if karta_cmdline.map(|t| cmdline_sady(&t, a)) != Some(cmdline_sady(cmdline, a)) {
        p.rozdiely.push(CMDLINE.into());
    }
    p
}

// ---------------------------------------------------------------- zápis sady

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chyba {
    /// Na oddiele nie je miesto: treba / voľných.
    Miesto {
        treba: u64,
        volne: u64,
    },
    Ina(String),
}

impl std::fmt::Display for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mb = |b: u64| b as f64 / 1_048_576.0;
        match self {
            Chyba::Miesto { treba, volne } => {
                write!(f, "treba {:.1} MB, voľných {:.1} MB", mb(*treba), mb(*volne))
            }
            Chyba::Ina(e) => f.write_str(e),
        }
    }
}

/// Pripravená sada (na hlásenie).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pripravena {
    pub sada: Sada,
    pub bajtov: u64,
    /// Systém v pamäti z koreňa karty (nový sa nezmestil).
    pub initramfs_z_korena: bool,
}

/// Zapíše stiahnuté súbory `subory` (súbor balíka, obsah) do druhej sady, overí ich, zapíše `tryboot.txt` a stav
/// „skúšaná, 0 pokusov“. Aktívna sada, koreň karty ani `config.txt` sa nemenia. Pri chybe sa nová sada aj
/// `tryboot.txt` zmažú.
pub fn priprav_sadu(
    k: &mut dyn Karta,
    b: &Balik,
    subory: &[(Subor, Vec<u8>)],
    config: &str,
    cmdline: &str,
) -> Result<Pripravena, Chyba> {
    let mut stav = citaj_stav(k);
    let sada = stav.aktivna.druha();
    let p = sada.priecinok().ok_or_else(|| Chyba::Ina("druhá sada nemá priečinok".into()))?;
    // predošlá (aj napoly zapísaná) druhá sada preč ešte pred meraním miesta
    k.zmaz(TRYBOOT);
    k.zmaz_priecinok(p);
    let spolu: u64 = subory.iter().map(|(s, _)| s.velkost).sum();
    let initramfs_b = subory.iter().find(|(s, _)| s.cesta == INITRAMFS).map_or(0, |(s, _)| s.velkost);
    // balík bez initramfs (predvolené v CI) → systém v pamäti z koreňa karty (absolútna cesta v nastavení sady)
    let mut initramfs_z_korena = initramfs_b == 0;
    if initramfs_z_korena && !k.je(INITRAMFS) {
        return Err(Chyba::Ina(format!("na karte chýba {INITRAMFS} a balík ho nemá")));
    }
    if let Some(volne) = k.volne() {
        let treba = spolu + REZERVA;
        if volne < treba {
            // bez nového initramfs (systém v pamäti z koreňa karty), ak tam je
            if initramfs_b > 0 && k.je(INITRAMFS) && volne >= treba - initramfs_b {
                initramfs_z_korena = true;
            } else {
                return Err(Chyba::Miesto { treba, volne });
            }
        }
    }
    let r = (|| -> Result<Pripravena, String> {
        let mut popis = Balik {
            druh: DRUH.into(),
            arch: b.arch.clone(),
            verzia: b.verzia.clone(),
            cas: b.cas,
            subory: Vec::new(),
        };
        let mut zapis = |k: &mut dyn Karta, cesta: &str, data: &[u8]| -> Result<(), String> {
            if !balik::bezpecna_cesta(cesta) {
                return Err(format!("nebezpečná cesta {cesta}"));
            }
            zapis_overene(k, &sada.cesta(cesta), data)?;
            popis.subory.push(Subor {
                cesta: cesta.into(),
                velkost: data.len() as u64,
                odtlacok: balik::odtlacok(data),
            });
            Ok(())
        };
        let mut bajtov = 0;
        for (s, data) in subory {
            if data.len() as u64 != s.velkost || balik::odtlacok(data) != s.odtlacok {
                return Err(format!("{}: obsah nesedí s popisom balíka", s.cesta));
            }
            if s.cesta == INITRAMFS && initramfs_z_korena {
                continue;
            }
            zapis(k, &s.cesta, data)?;
            bajtov += s.velkost;
        }
        zapis(
            k,
            README_PREKRYTI,
            b"ORCHIDEA OS (H33): prekrytia tejto sady - firmver ich berie odtialto (os_prefix + overlays/README).\n",
        )?;
        zapis(k, CMDLINE, cmdline_sady(cmdline, sada).as_bytes())?;
        let cfg = config_sady(config, sada, initramfs_z_korena);
        zapis(k, CONFIG_SADY, cfg.as_bytes())?;
        zapis_overene(k, &sada.cesta(POPIS_SADY), popis.do_textu().as_bytes())?;
        zapis_atomicky(k, TRYBOOT, cfg.as_bytes())?;
        stav.skusana = Some((sada, b.verzia.clone()));
        stav.pokusov = 0;
        zapis_stav(k, &stav)?;
        Ok(Pripravena { sada, bajtov, initramfs_z_korena })
    })();
    r.map_err(|e| {
        k.zmaz(TRYBOOT);
        k.zmaz_priecinok(p);
        Chyba::Ina(e)
    })
}

/// Overí súbory sady podľa jej popisu (pred každým skúšobným štartom a pred potvrdením). Vráti nastavenie sady.
pub fn over_sadu(k: &dyn Karta, sada: Sada) -> Result<String, String> {
    let d = k.citaj(&sada.cesta(POPIS_SADY)).ok_or("sada nemá popis")?;
    let popis = Balik::z_textu(&String::from_utf8_lossy(&d))?;
    for s in &popis.subory {
        let d = k.citaj(&sada.cesta(&s.cesta)).ok_or_else(|| format!("{} chýba", s.cesta))?;
        if d.len() as u64 != s.velkost || balik::odtlacok(&d) != s.odtlacok {
            return Err(format!("{}: nesedí s popisom sady (karta?)", s.cesta));
        }
    }
    let cfg = k.citaj(&sada.cesta(CONFIG_SADY)).ok_or("sada nemá nastavenie")?;
    Ok(String::from_utf8_lossy(&cfg).to_string())
}

/// Tesne pred reštartom s príznakom tryboot: overí sadu a `tryboot.txt` a zapíše pokus. Vráti číslo pokusu.
pub fn pred_skusobnym_startom(k: &mut dyn Karta) -> Result<u32, String> {
    let mut stav = citaj_stav(k);
    let (sada, _) = stav.skusana.clone().ok_or("nič sa neskúša")?;
    if stav.pokusov >= NAJVIAC_POKUSOV {
        return Err("pokusy sú vyčerpané".into());
    }
    let cfg = over_sadu(k, sada)?;
    if k.citaj(TRYBOOT).as_deref() != Some(cfg.as_bytes()) {
        zapis_atomicky(k, TRYBOOT, cfg.as_bytes())?;
    }
    stav.pokusov += 1;
    zapis_stav(k, &stav)?;
    Ok(stav.pokusov)
}

/// H44: reštart po [`pred_skusobnym_startom`] sa nekoná (človek začal používať Domov, spustil sa hybrid alebo film) –
/// zapísaný pokus sa vráti, aby ho ďalší bežný štart nepočítal ako nevydarený skúšobný štart. Sada a `tryboot.txt`
/// ostávajú (bez príznaku tryboot ich firmvér nepoužije).
pub fn zrus_pokus(k: &mut dyn Karta) -> Result<u32, String> {
    let mut stav = citaj_stav(k);
    if stav.skusana.is_none() {
        return Err("nič sa neskúša".into());
    }
    stav.pokusov = stav.pokusov.saturating_sub(1);
    zapis_stav(k, &stav)?;
    Ok(stav.pokusov)
}

// ---------------------------------------------------------------- po štarte, potvrdenie, návrat

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoStarte {
    /// Nič sa neskúša (aktívna sada).
    Nic(Sada),
    /// Sada je zapísaná, skúšobný štart ešte nebol.
    Pripravena(Sada),
    /// Beží skúšaná sada – čaká na potvrdenie (overená odpoveď zberača).
    NaSkuske(Sada, String),
    /// Skúšobný štart nevyšiel (firmvér sa vrátil, pád, vypnutie) – skúsi sa znova (pokus).
    Znova(Sada, u32),
    /// Pokusy vyčerpané – návrat na aktívnu sadu; sada a `tryboot.txt` zmazané.
    Zlyhala(Sada, String),
}

/// Rozhodnutie pri štarte podľa stavu na karte a značky v `/proc/cmdline` (zmení kartu len pri zlyhaní a pri
/// zatúlanom `tryboot.txt`).
pub fn po_starte(k: &mut dyn Karta, cmdline: &str) -> PoStarte {
    let mut stav = citaj_stav(k);
    let bezi = sada_z_cmdline(cmdline);
    let Some((sada, verzia)) = stav.skusana.clone() else {
        // tryboot.txt bez skúšky (napr. stav zmazaný ručne) – nech ho žiadny ďalší príznak nepoužije
        if k.je(TRYBOOT) {
            k.zmaz(TRYBOOT);
        }
        return PoStarte::Nic(stav.aktivna);
    };
    if bezi == sada {
        return PoStarte::NaSkuske(sada, verzia);
    }
    if stav.pokusov == 0 {
        return PoStarte::Pripravena(sada);
    }
    if stav.pokusov < NAJVIAC_POKUSOV {
        return PoStarte::Znova(sada, stav.pokusov);
    }
    zlyhala(k, &mut stav);
    PoStarte::Zlyhala(sada, verzia)
}

/// Skúšaná sada zlyhala: verzia sa už neskúsi, sada a `tryboot.txt` preč (aktívna ostáva).
fn zlyhala(k: &mut dyn Karta, stav: &mut Stav) {
    k.zmaz(TRYBOOT);
    if let Some((sada, v)) = stav.skusana.take() {
        if !stav.zlyhane.contains(&v) {
            stav.zlyhane.push(v);
        }
        let n = stav.zlyhane.len();
        if n > 16 {
            stav.zlyhane.drain(..n - 16);
        }
        if let Some(p) = sada.priecinok() {
            k.zmaz_priecinok(p);
        }
    }
    stav.pokusov = 0;
    let _ = zapis_stav(k, stav);
}

/// Potvrdenie bežiacej skúšanej sady: `config.txt` = nastavenie sady (atomicky; pôvodný sa raz odloží),
/// `tryboot.txt` preč, stav „aktívna“, predošlá sada (nie koreň) preč. Opakované volanie nič nepokazí.
pub fn potvrd(k: &mut dyn Karta, cmdline: &str) -> Result<Sada, String> {
    let mut stav = citaj_stav(k);
    let (sada, verzia) = stav.skusana.clone().ok_or("nič sa neskúša")?;
    if sada_z_cmdline(cmdline) != sada {
        return Err(format!("beží iná sada ako skúšaná ({})", sada.znak()));
    }
    let cfg = over_sadu(k, sada)?;
    if !k.je(ZALOHA_CONFIG)
        && let Some(stary) = k.citaj(CONFIG)
    {
        zapis_overene(k, ZALOHA_CONFIG, &stary)?;
    }
    if k.citaj(CONFIG).as_deref() != Some(cfg.as_bytes()) {
        zapis_atomicky(k, CONFIG, cfg.as_bytes())?;
    }
    k.zmaz(TRYBOOT);
    let predosla = stav.aktivna;
    stav.aktivna = sada;
    stav.verzia = Some(verzia);
    stav.skusana = None;
    stav.pokusov = 0;
    zapis_stav(k, &stav)?;
    if predosla != sada
        && let Some(p) = predosla.priecinok()
    {
        k.zmaz_priecinok(p);
    }
    Ok(sada)
}

/// Má balík jadro a popis hardvéru (DTB) pre túto rodinu čipu?
pub fn je_pre_model(b: &Balik, r: Rodina) -> bool {
    b.subory.iter().any(|s| druh_suboru(r, &s.cesta) == Druh::Jadro)
        && b.subory.iter().any(|s| druh_suboru(r, &s.cesta) == Druh::Dtb)
}

/// Je funkcia zapnutá? Konštanta, číslo krabičky (začiatok mena z nastavenia karty) alebo prepínač na karte.
pub fn zapnute(meno: Option<&str>, model: Model, prepinac_na_karte: bool) -> bool {
    ZAPNUTE_VSADE
        || prepinac_na_karte
        || ZAPNUTE_MODELY.contains(&model)
        || meno.is_some_and(|m| {
            let cislo: String = m.trim().chars().take_while(char::is_ascii_digit).collect();
            !cislo.is_empty() && ZAPNUTE_KRABICKY.contains(&cislo.as_str())
        })
}

// ---------------------------------------------------------------- Linux: pripojenie, sieť, reštart

#[cfg(target_os = "linux")]
pub use beh::{po_odpovedi, pri_starte};

#[cfg(target_os = "linux")]
mod beh {
    use super::*;
    use crate::linux::hlas;
    use crate::sys;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    const BOD: &str = "/run/karta-zavadzanie";
    /// Do kedy musí skúšaná sada dostať overenú odpoveď zberača.
    const LEHOTA_POTVRDENIA: Duration = Duration::from_secs(15 * 60);
    /// Po chybe (sieť, karta) ďalšia kontrola o toľko.
    const ZNOVA_PO_CHYBE: Duration = Duration::from_secs(30 * 60);

    /// Zapnuté na tejto krabičke (model, prepínač, nie server) – nastaví [`pri_starte`].
    static ZAPNUTE: AtomicBool = AtomicBool::new(false);
    static PRACUJE: AtomicBool = AtomicBool::new(false);
    /// Sada zapísaná, čaká na reštart s príznakom tryboot.
    static CAKA_NA_RESTART: AtomicBool = AtomicBool::new(false);
    /// Beží skúšaná sada (čaká na potvrdenie).
    static NA_SKUSKE: AtomicBool = AtomicBool::new(false);
    static POTVRDZUJE: AtomicBool = AtomicBool::new(false);
    /// Verzia, pre ktorú je kontrola hotová (zhodné, zlyhaná, nezmestí sa), a čas poslednej chyby.
    static HOTOVA: Mutex<Option<String>> = Mutex::new(None);
    static CHYBA_OD: Mutex<Option<Instant>> = Mutex::new(None);
    static NOSIC: Mutex<Option<String>> = Mutex::new(None);
    static ZAMOK: Mutex<()> = Mutex::new(());

    fn cmdline() -> String {
        std::fs::read_to_string("/proc/cmdline").unwrap_or_default()
    }

    /// Pripojí zavádzací oddiel karty, zavolá `f` a odpojí ho (so zápisom vyrovnávacej pamäte).
    fn s_kartou<T>(f: impl FnOnce(&mut KartaNaDisku) -> T) -> Result<T, String> {
        s_kartou_s(0, f)
    }

    /// Ako [`s_kartou`], s ďalšími príznakmi pripojenia (`MS_RDONLY` – len pozrieť, nič sa nezapíše).
    fn s_kartou_s<T>(
        priznaky: std::ffi::c_ulong,
        f: impl FnOnce(&mut KartaNaDisku) -> T,
    ) -> Result<T, String> {
        let _z = ZAMOK.lock();
        let oddiel = crate::posledna_sanca::zamkni(&NOSIC).clone().ok_or("zavádzací oddiel nie je známy")?;
        let _ = std::fs::create_dir_all(BOD);
        crate::kontrola_karty::pripoj_fat(
            &format!("/dev/{oddiel}"),
            BOD,
            priznaky | sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
        )
        .map_err(|e| format!("pripojenie {oddiel}: {e}"))?;
        let mut k = KartaNaDisku { koren: PathBuf::from(BOD) };
        let r = f(&mut k);
        let _ = sys::odpoj(BOD);
        sys::zapis_vyrovnavacie();
        Ok(r)
    }

    fn ohlas(t: &str) {
        hlas(&format!("zavádzacie súbory (H33): {t}"));
        crate::zber::hlasenie(&format!("zavádzacie súbory RPi (H33): {t}"));
    }

    /// Pri štarte (proces 1, keď je známy spúšťací disk a nastavenie karty): model, prepínač, stav skúšky.
    pub fn pri_starte(spustaci: Option<String>, meno: Option<String>, server: bool) {
        let _ = std::thread::Builder::new().name("zavadzanie".into()).spawn(move || {
            let model_text = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
            let model = model_z_textu(&model_text);
            if model.rodina().is_none() {
                return;
            }
            // len zavádzací oddiel disku, z ktorého krabička štartovala (nie USB kľúč ani iný disk)
            let Some(disk) = spustaci else { return };
            let Some(n) = crate::zaznam::nosic_spustaciho(Some(&disk)) else {
                return;
            };
            {
                let mut x = crate::posledna_sanca::zamkni(&NOSIC);
                *x = Some(n.oddiel.clone());
            }
            let cmd = cmdline();
            // najprv len na čítanie: bez stavu, tryboot.txt a prepínača (a s vypnutou konštantou) sa nezapíše nič.
            // Oddiel pripojený inde na zápis jadro len na čítanie znova nepripojí (EBUSY) – vtedy na zápis; pri
            // chybe ešte 4 pokusy po 10 s (potvrdenie skúšanej sady sa nesmie stratiť)
            let pozri = |k: &mut KartaNaDisku| (k.je(PREPINAC), k.je(STAV) || k.je(TRYBOOT));
            let mut pokus = 0;
            let (prepinac, stav_je) = loop {
                match s_kartou_s(sys::MS_RDONLY, pozri).or_else(|_| s_kartou(pozri)) {
                    Ok(x) => break x,
                    Err(e) if pokus >= 4 => {
                        hlas(&format!("zavádzacie súbory (H33): zavádzací oddiel sa nedá pripojiť ({e})"));
                        return;
                    }
                    Err(_) => {
                        pokus += 1;
                        std::thread::sleep(Duration::from_secs(10));
                    }
                }
            };
            let zap = zapnute(meno.as_deref(), model, prepinac);
            if !zap && !stav_je {
                return;
            }
            let Ok(po) = s_kartou(|k| po_starte(k, &cmd)) else { return };
            match &po {
                PoStarte::NaSkuske(s, v) => {
                    NA_SKUSKE.store(true, Ordering::SeqCst);
                    ohlas(&format!(
                        "beží skúšaná sada {} (verzia {v}, tryboot) – potvrdí ju odpoveď zberača do 15 min",
                        s.znak().to_uppercase()
                    ));
                    let _ = std::thread::Builder::new().name("zavadzanie-lehota".into()).spawn(|| {
                        std::thread::sleep(LEHOTA_POTVRDENIA);
                        // H44: ani návrat nereštartuje uprostred Domova, filmu či hybridu – počká na nečinnosť
                        let mut ohlasene = false;
                        while NA_SKUSKE.load(Ordering::SeqCst) && crate::aktualizacia::pouziva_sa() {
                            if !ohlasene {
                                ohlas("skúšaná sada sa do 15 min nespojila so zberačom – návrat počká, kým sa \
                                       krabička nepoužíva");
                                ohlasene = true;
                            }
                            std::thread::sleep(Duration::from_secs(30));
                        }
                        if NA_SKUSKE.load(Ordering::SeqCst) {
                            ohlas("skúšaná sada sa do 15 min nespojila so zberačom – reštart so starým config.txt");
                            std::thread::sleep(Duration::from_secs(2));
                            let _ = sys::vypni(true);
                        }
                    });
                }
                PoStarte::Zlyhala(s, v) => ohlas(&format!(
                    "aktualizácia jadra zlyhala – návrat (verzia {v}, sada {} po {NAJVIAC_POKUSOV} skúšobných \
                     štartoch nenaštartovala; beží predošlá sada, verzia sa už neskúsi)",
                    s.znak().to_uppercase()
                )),
                PoStarte::Znova(s, p) => {
                    ohlas(&format!(
                        "skúšobný štart sady {} nevyšiel (pokus {p} z {NAJVIAC_POKUSOV}) – beží predošlá sada, skúsi \
                         sa znova",
                        s.znak().to_uppercase()
                    ));
                    CAKA_NA_RESTART.store(true, Ordering::SeqCst);
                }
                PoStarte::Pripravena(_) => CAKA_NA_RESTART.store(true, Ordering::SeqCst),
                PoStarte::Nic(_) => {}
            }
            let podpora = podpora(model);
            let dovod = if server {
                Some("server zberača – zatiaľ nie (reštart by prerušil zber)")
            } else if let Podpora::Nie(d) = podpora {
                Some(d)
            } else {
                None
            };
            match (zap, dovod) {
                (true, None) => {
                    ZAPNUTE.store(true, Ordering::SeqCst);
                    let pozn = match podpora {
                        Podpora::Overit(d) => format!(" – {d}"),
                        _ => String::new(),
                    };
                    hlas(&format!(
                        "zavádzacie súbory (H33): aktualizácia jadra po sieti zapnutá ({}, {}){pozn}",
                        model_text.trim_end_matches('\0').trim(),
                        sada_z_cmdline(&cmd).znak()
                    ));
                }
                (true, Some(d)) => hlas(&format!("zavádzacie súbory (H33): prepínač zapnutý, ale {d}")),
                (false, _) => {}
            }
            // skúšaná sada beží aj bez prepínača (prepínač zmazaný počas skúšky) – potvrdenie ju dokončí
        });
    }

    /// Overená odpoveď zberača (po R264): potvrdenie skúšanej sady, inak kontrola balíka alebo reštart do sady.
    pub fn po_odpovedi() {
        if NA_SKUSKE.load(Ordering::SeqCst) {
            if !POTVRDZUJE.swap(true, Ordering::SeqCst) {
                let _ = std::thread::Builder::new().name("zavadzanie-potvrd".into()).spawn(|| {
                    let cmd = cmdline();
                    match s_kartou(|k| potvrd(k, &cmd)).and_then(|r| r) {
                        Ok(s) => {
                            NA_SKUSKE.store(false, Ordering::SeqCst);
                            ohlas(&format!(
                                "sada {} potvrdená – zberač odpovedá; config.txt štartuje z nej (jadro {})",
                                s.znak().to_uppercase(),
                                jadro_teraz()
                            ));
                        }
                        Err(e) => {
                            POTVRDZUJE.store(false, Ordering::SeqCst);
                            ohlas(&format!(
                                "potvrdenie sa nedá zapísať – {e} (skúsi sa pri ďalšej odpovedi)"
                            ));
                        }
                    }
                });
            }
            return;
        }
        if !ZAPNUTE.load(Ordering::SeqCst) || !crate::aktualizacia::smu_media() {
            return;
        }
        if CAKA_NA_RESTART.load(Ordering::SeqCst) {
            restartuj_do_sady();
            return;
        }
        let v = crate::aktualizacia::verzia().to_string();
        if crate::posledna_sanca::zamkni(&HOTOVA).as_deref() == Some(v.as_str())
            || crate::posledna_sanca::zamkni(&CHYBA_OD).is_some_and(|t| t.elapsed() < ZNOVA_PO_CHYBE)
            || PRACUJE.swap(true, Ordering::SeqCst)
        {
            return;
        }
        let _ = std::thread::Builder::new().name("zavadzanie".into()).spawn(move || {
            let _ = sys::nizka_priorita();
            let r = skontroluj(&v);
            PRACUJE.store(false, Ordering::SeqCst);
            match r {
                // zberač balík tejto verzie (ešte) nemá – ticho, znova o 30 min (server ho sťahuje po balíku KLÍČA)
                Ok(Some(t)) if t.is_empty() => {
                    let mut c = crate::posledna_sanca::zamkni(&CHYBA_OD);
                    *c = Some(Instant::now());
                }
                Ok(Some(t)) => {
                    {
                        let mut h = crate::posledna_sanca::zamkni(&HOTOVA);
                        *h = Some(v);
                    }
                    ohlas(&t);
                }
                Ok(None) => {
                    CAKA_NA_RESTART.store(true, Ordering::SeqCst);
                    restartuj_do_sady();
                }
                Err(e) => {
                    {
                        let mut c = crate::posledna_sanca::zamkni(&CHYBA_OD);
                        *c = Some(Instant::now());
                    }
                    ohlas(&format!("{e} (znova o 30 min)"));
                }
            }
        });
    }

    fn jadro_teraz() -> String {
        std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().to_string()
    }

    /// Kontrola verzie `v`: `Ok(Some(hlásenie))` – nič netreba (prázdne = nehlásiť), `Ok(None)` – sada pripravená.
    fn skontroluj(v: &str) -> Result<Option<String>, String> {
        let model = model_z_textu(&std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default());
        let r = model.rodina().ok_or("model bez rodiny")?;
        let mut ziadaj = |s: sklenik_korene::zber::Sprava| crate::zber::poziadaj(s);
        let zaklad = crate::zber::identita_spravy();
        let (b, _) = match balik::stiahni_popis(&mut ziadaj, &zaklad, DRUH, crate::aktualizacia::arch(), v) {
            Ok(x) => x,
            // zberač balík nemá (vydanie bez neho, server ho nesťahuje) alebo ponúka inú verziu – ticho, do novej
            Err(e) if e.contains("balík už nie je") || e.contains("ponúkaná je už") => {
                return Ok(Some(String::new()));
            }
            Err(e) => return Err(format!("popis balíka {DRUH}: {e}")),
        };
        if !je_pre_model(&b, r) {
            return Ok(Some(format!("balík {v} nemá jadro alebo popis hardvéru (DTB) pre tento model")));
        }
        let mut male: Vec<Subor> = [CONFIG, CMDLINE].iter().filter_map(|c| b.subor(c).cloned()).collect();
        if male.len() != 2 {
            return Ok(Some(format!("balík {v} nemá config.txt a cmdline.txt")));
        }
        male.extend(b.subor(FIRMVER).cloned());
        let texty = balik::stiahni_subory(&mut ziadaj, &zaklad, &b, &male, &mut |_, _| {})?;
        let config = String::from_utf8_lossy(&texty[0]).to_string();
        let cmdline = String::from_utf8_lossy(&texty[1]).to_string();
        let firmver = texty.get(2).and_then(|t| Balik::z_textu(&String::from_utf8_lossy(t)).ok());
        let (stav, p) = s_kartou(|k| {
            let stav = citaj_stav(k);
            let p = porovnaj(k, &b, r, &stav, &config, &cmdline, firmver.as_ref());
            (stav, p)
        })?;
        if stav.zlyhane.iter().any(|z| z == v) {
            return Ok(Some(format!("verzia {v} predtým zlyhala – neskúša sa")));
        }
        if stav.vzdat() {
            return Ok(Some(format!(
                "{} verzie po sebe nenaštartovali – na tomto modeli sa už neskúša (tryboot?)",
                stav.zlyhane.len()
            )));
        }
        let firmver = if p.firmver.is_empty() {
            String::new()
        } else {
            format!(
                "; firmvér na karte sa líši ({}) – po sieti sa nemení, zapíše ho Zapisovač",
                p.firmver.join(", ")
            )
        };
        if p.rozdiely.is_empty() {
            return Ok(Some(format!(
                "sada {} zhodná s verziou {v} (jadro {}){firmver}",
                stav.aktivna.znak(),
                jadro_teraz()
            )));
        }
        if stav.skusana.as_ref().is_some_and(|(_, x)| x == v) {
            // tá istá verzia je už zapísaná a čaká na skúšobný štart
            return Ok(None);
        }
        hlas(&format!(
            "zavádzacie súbory (H33): verzia {v} sa líši od sady {} ({}){firmver} – sťahujem {} súborov",
            stav.aktivna.znak(),
            p.rozdiely.join(", "),
            p.do_sady.len()
        ));
        let t = Instant::now();
        let data = balik::stiahni_subory(&mut ziadaj, &zaklad, &b, &p.do_sady, &mut |_, _| {})?;
        let subory: Vec<(Subor, Vec<u8>)> = p.do_sady.iter().cloned().zip(data).collect();
        match s_kartou(|k| priprav_sadu(k, &b, &subory, &config, &cmdline))? {
            Ok(x) => {
                ohlas(&format!(
                    "verzia {v} zapísaná a overená do sady {} ({:.1} MB, {:.0} s{}) – reštart so skúšobným štartom \
                     (tryboot), keď bude krabička nečinná",
                    x.sada.znak().to_uppercase(),
                    x.bajtov as f64 / 1_048_576.0,
                    t.elapsed().as_secs_f64(),
                    if x.initramfs_z_korena { ", initramfs z koreňa karty" } else { "" }
                ));
                Ok(None)
            }
            Err(e @ Chyba::Miesto { .. }) => Ok(Some(format!("verzia {v} sa nezmestí na kartu ({e})"))),
            Err(e) => Err(e.to_string()),
        }
    }

    /// H44: reštart sa nekoná – človek začal používať Domov, alebo beží hybrid či film. Vyhradenie sa uvoľní, sada
    /// ostáva pripravená a reštart sa skúsi pri ďalšej odpovedi zberača (`CAKA_NA_RESTART` ostáva).
    fn odloz_restart(pokus_zapisany: bool) {
        if pokus_zapisany {
            let _ = s_kartou(|k| zrus_pokus(k));
        }
        crate::aktualizacia::zrus_vyhradeny_restart();
        hlas(
            "zavádzacie súbory (H33): krabička sa práve používa (Domov, film, hybrid) – reštart s tryboot počká",
        );
    }

    /// Reštart do skúšanej sady (príznak tryboot), keď je krabička nečinná, zberač má všetky záznamy a nikto ju
    /// nepoužíva (H44: nikdy počas Domova, filmu ani hybridu – rovnako ako reštart R264).
    fn restartuj_do_sady() {
        if !crate::aktualizacia::vyhrad_restart() {
            return;
        }
        let _ = std::thread::Builder::new().name("zavadzanie-restart".into()).spawn(|| {
            // ako R264: 3 s na to, či človek práve nezačal používať Domov
            std::thread::sleep(Duration::from_secs(3));
            if crate::aktualizacia::pouziva_sa() {
                odloz_restart(false);
                return;
            }
            match s_kartou(|k| pred_skusobnym_startom(k)).and_then(|r| r) {
                Ok(pokus) => {
                    // hlásenie zberaču stihne odísť (najviac 10 s)
                    let od = Instant::now();
                    std::thread::sleep(Duration::from_secs(1));
                    while !crate::zber::rad_prazdny() && od.elapsed() < Duration::from_secs(10) {
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    // H44: posledná kontrola tesne pred reštartom – medzitým stlačený kláves alebo film v Domove
                    if crate::aktualizacia::pouziva_sa() {
                        odloz_restart(true);
                        return;
                    }
                    ohlas(&format!(
                        "reštart so skúšobným štartom (tryboot), pokus {pokus} z {NAJVIAC_POKUSOV} – pri zlyhaní \
                         firmvér sám naštartuje predošlú sadu"
                    ));
                    // H405 (24. 12.): čierna skrinka pred reštartom (ako riadený reštart H196) – chyby od posledného zápisu sa nestratia
                    crate::cierna_skrinka::zapis_hned();
                    crate::media::pred_restartom();
                    std::thread::sleep(Duration::from_secs(1));
                    let pf = crate::vcio::Schranka::otvor().ok().map(|s| s.nastav_priznak_tryboot());
                    let e = sys::restart_tryboot();
                    hlas(&format!(
                        "zavádzacie súbory (H33): reštart s príznakom tryboot zlyhal ({e}; príznak cez schránku \
                         firmvéru: {pf:?}) – bežný reštart"
                    ));
                    let _ = sys::vypni(true);
                }
                Err(e) => {
                    CAKA_NA_RESTART.store(false, Ordering::SeqCst);
                    crate::aktualizacia::zrus_vyhradeny_restart();
                    let _ = s_kartou(|k| {
                        let mut s = citaj_stav(k);
                        zlyhala(k, &mut s);
                    });
                    ohlas(&format!("skúšobný štart sa nedá pripraviť – {e}; sada zahodená"));
                }
            }
        });
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::collections::BTreeMap;

    /// Falošná karta v pamäti: voliteľne pokazí zápis jedného súboru, má obmedzené miesto, zlyhá premenovanie.
    #[derive(Default)]
    struct Falosna {
        s: BTreeMap<String, Vec<u8>>,
        pokaz: Option<String>,
        volne: Option<u64>,
        zlyhaj_premenovanie: bool,
        zapisov: usize,
    }

    impl Karta for Falosna {
        fn citaj(&self, c: &str) -> Option<Vec<u8>> {
            self.s.get(c).cloned()
        }
        fn zapis(&mut self, c: &str, d: &[u8]) -> io::Result<()> {
            self.zapisov += 1;
            let mut d = d.to_vec();
            if self.pokaz.as_deref() == Some(c) && !d.is_empty() {
                d[0] ^= 0x55;
            }
            if let Some(v) = self.volne {
                if (d.len() as u64) > v {
                    return Err(io::Error::from_raw_os_error(28));
                }
                self.volne = Some(v - d.len() as u64);
            }
            self.s.insert(c.into(), d);
            Ok(())
        }
        fn premenuj(&mut self, z: &str, na: &str) -> io::Result<()> {
            if self.zlyhaj_premenovanie {
                return Err(io::Error::other("premenovanie zlyhalo"));
            }
            let d = self.s.remove(z).ok_or_else(|| io::Error::from_raw_os_error(2))?;
            self.s.insert(na.into(), d);
            Ok(())
        }
        fn zmaz(&mut self, c: &str) {
            self.s.remove(c);
        }
        fn zmaz_priecinok(&mut self, c: &str) {
            let p = format!("{c}/");
            self.s.retain(|k, _| !k.starts_with(&p));
        }
        fn volne(&self) -> Option<u64> {
            self.volne
        }
    }

    const CONFIG_V1: &str = "[pi4]\nkernel=kernel8.img\ninitramfs initramfs8.cpio.gz followkernel\n[all]\n";
    const CONFIG_V2: &str =
        "[pi4]\nkernel=kernel8.img\ninitramfs initramfs8.cpio.gz followkernel\ngpu_mem=128\n[all]\n";
    const CMD: &str = "console=tty1 quiet rdinit=/init\n";

    /// Karta zo Zapisovača (verzia 1) pre RPi 400.
    fn karta_v1() -> Falosna {
        let mut k = Falosna::default();
        for (c, d) in [
            ("kernel8.img", &b"JADRO-1"[..]),
            ("initramfs8.cpio.gz", b"SYSTEM-1"),
            ("bcm2711-rpi-400.dtb", b"DTB400-1"),
            ("bcm2711-rpi-4-b.dtb", b"DTB4-1"),
            ("overlays/disable-bt.dtbo", b"BT-1"),
            ("start4.elf", b"FW4-1"),
            ("fixup4.dat", b"FX4-1"),
            ("config.txt", CONFIG_V1.as_bytes()),
            ("cmdline.txt", CMD.as_bytes()),
            ("sklenik-obraz.txt", b"obraz"),
            ("aktualizacia/stav.txt", b"dobra=abc1234\n"),
        ] {
            k.s.insert(c.into(), d.to_vec());
        }
        k
    }

    /// Balík vydania: (popis, súbory s obsahom).
    fn balik_s(verzia: &str, subory: &[(&str, &[u8])]) -> (Balik, BTreeMap<String, Vec<u8>>) {
        let b = Balik {
            druh: DRUH.into(),
            arch: "aarch64".into(),
            verzia: verzia.into(),
            cas: 7,
            subory: subory
                .iter()
                .map(|(c, d)| Subor {
                    cesta: c.to_string(),
                    velkost: d.len() as u64,
                    odtlacok: balik::odtlacok(d),
                })
                .collect(),
        };
        (b, subory.iter().map(|(c, d)| (c.to_string(), d.to_vec())).collect())
    }

    fn balik_v2() -> (Balik, BTreeMap<String, Vec<u8>>) {
        balik_s(
            "def5678",
            &[
                ("kernel8.img", b"JADRO-2"),
                ("kernel_2712.img", b"JADRO5-2"),
                ("initramfs8.cpio.gz", b"SYSTEM-2"),
                ("bcm2711-rpi-400.dtb", b"DTB400-2"),
                ("bcm2711-rpi-4-b.dtb", b"DTB4-1"),
                ("bcm2712-rpi-5-b.dtb", b"DTB5-2"),
                ("bcm2710-rpi-3-b-plus.dtb", b"DTB3-2"),
                ("overlays/disable-bt.dtbo", b"BT-1"),
                ("config.txt", CONFIG_V2.as_bytes()),
                ("cmdline.txt", CMD.as_bytes()),
            ],
        )
    }

    /// Popis firmvéru vydania (firmver.txt): start4.elf nový, fixup4.dat rovnaký, start.elf (RPi 3) nový.
    fn firmver_v2() -> Balik {
        balik_s("def5678", &[("start4.elf", b"FW4-2"), ("fixup4.dat", b"FX4-1"), ("start.elf", b"FW-2")]).0
    }

    fn priprav(k: &mut Falosna, b: &Balik, d: &BTreeMap<String, Vec<u8>>) -> Result<Pripravena, Chyba> {
        let st = citaj_stav(k);
        let p = porovnaj(k, b, Rodina::Bcm2711, &st, CONFIG_V2, CMD, None);
        let subory: Vec<(Subor, Vec<u8>)> =
            p.do_sady.iter().map(|s| (s.clone(), d[&s.cesta].clone())).collect();
        priprav_sadu(k, b, &subory, CONFIG_V2, CMD)
    }

    /// Súbory, ktoré sa nikdy nesmú zmeniť (koreň karty zo Zapisovača a súbory iných častí KLÍČA).
    fn nemenne(k: &Falosna, povodna: &Falosna) {
        for c in ["kernel8.img", "initramfs8.cpio.gz", "bcm2711-rpi-400.dtb", "start4.elf", "cmdline.txt"] {
            assert_eq!(k.s.get(c), povodna.s.get(c), "{c} sa nesmie zmeniť");
        }
        assert_eq!(k.s.get("sklenik-obraz.txt"), povodna.s.get("sklenik-obraz.txt"));
        assert_eq!(k.s.get("aktualizacia/stav.txt"), povodna.s.get("aktualizacia/stav.txt"));
    }

    #[test]
    fn h33_model_a_podpora() {
        assert_eq!(model_z_textu("Raspberry Pi 400 Rev 1.0\0"), Model::Rpi400);
        assert_eq!(model_z_textu("Raspberry Pi 4 Model B Rev 1.1"), Model::Rpi4 { stara: true });
        assert_eq!(model_z_textu("Raspberry Pi 4 Model B Rev 1.4"), Model::Rpi4 { stara: false });
        assert_eq!(model_z_textu("Raspberry Pi 5 Model B Rev 1.0"), Model::Rpi5);
        assert_eq!(model_z_textu("Raspberry Pi 500 Rev 1.0"), Model::Rpi500);
        assert_eq!(model_z_textu("Raspberry Pi 3 Model B Plus Rev 1.3"), Model::Rpi3Plus);
        assert_eq!(model_z_textu("Raspberry Pi 3 Model B Rev 1.2"), Model::Rpi3);
        assert_eq!(model_z_textu("Raspberry Pi Zero 2 W Rev 1.0"), Model::Rpi02);
        assert_eq!(model_z_textu("Raspberry Pi Compute Module 4 Rev 1.0"), Model::Cm4);
        assert_eq!(model_z_textu("Raspberry Pi 2 Model B Rev 1.1"), Model::Ina);
        assert_eq!(model_z_textu("Raspberry Pi Zero W Rev 1.1"), Model::Ina);
        assert_eq!(model_z_textu("Amediatech X96 Max Plus"), Model::Ina);
        assert_eq!(model_z_textu("Hardkernel ODROID-C4"), Model::Ina);
        assert_eq!(podpora(Model::Rpi400), Podpora::Ano);
        assert_eq!(podpora(Model::Rpi5), Podpora::Ano);
        assert!(matches!(podpora(Model::Rpi3Plus), Podpora::Overit(_)));
        assert!(matches!(podpora(Model::Rpi4 { stara: true }), Podpora::Overit(_)));
        assert!(matches!(podpora(Model::Ina), Podpora::Nie(_)));
        assert_eq!(Model::Rpi5.rodina(), Some(Rodina::Bcm2712));
        assert_eq!(druh_suboru(Rodina::Bcm2712, "kernel_2712.img"), Druh::Jadro);
        assert_eq!(druh_suboru(Rodina::Bcm2712, "bcm2712d0-rpi-5-b.dtb"), Druh::Dtb);
        assert_eq!(druh_suboru(Rodina::Bcm2712, "kernel8.img"), Druh::Iny);
        assert_eq!(druh_suboru(Rodina::Bcm2712, "start4.elf"), Druh::Iny, "RPi 5 má firmvér v EEPROM");
        assert_eq!(druh_suboru(Rodina::Bcm2837, "bcm2710-rpi-3-b-plus.dtb"), Druh::Dtb);
        assert_eq!(druh_suboru(Rodina::Bcm2837, "bcm2711-rpi-400.dtb"), Druh::Iny);
        assert_eq!(druh_suboru(Rodina::Bcm2837, "bootcode.bin"), Druh::Firmver);
        assert_eq!(druh_suboru(Rodina::Bcm2711, "overlays/disable-bt.dtbo"), Druh::Prekrytie);
    }

    #[test]
    fn h33_prepinac_predvolene_vypnuty() {
        // predvolene vypnuté (ZAPNUTE_VSADE = false, ZAPNUTE_KRABICKY prázdny) – zapína A po skúške na 05
        let pre_05 = ZAPNUTE_VSADE || ZAPNUTE_KRABICKY.contains(&"05");
        assert_eq!(zapnute(Some("05 RPi 400"), Model::Rpi400, false), pre_05);
        assert_eq!(zapnute(Some(" 05"), Model::Rpi400, false), pre_05);
        assert_eq!(zapnute(Some("RPi 400"), Model::Rpi400, false), ZAPNUTE_VSADE, "meno bez čísla");
        assert_eq!(zapnute(None, Model::Rpi400, false), ZAPNUTE_VSADE);
        assert!(zapnute(Some("05 RPi 400"), Model::Rpi400, true), "súbor na karte zapne");
        assert!(zapnute(None, Model::Rpi400, true));
        assert!(zapnute(Some("rpi5"), Model::Rpi5, false), "06 RPi 5 – prvá skúška (vlastník 6. 12.)");
    }

    #[test]
    fn h33_texty_sady() {
        assert_eq!(sada_z_cmdline("console=tty1 sklenik.sada=a quiet"), Sada::A);
        assert_eq!(sada_z_cmdline("console=tty1 sklenik.sada=x"), Sada::Koren);
        assert_eq!(sada_z_cmdline("console=tty1"), Sada::Koren);
        assert_eq!(cmdline_sady(CMD, Sada::B), "console=tty1 quiet rdinit=/init sklenik.sada=b\n");
        assert_eq!(cmdline_sady("a sklenik.sada=a\n", Sada::B), "a sklenik.sada=b\n", "stará značka preč");
        assert_eq!(config_sady(CONFIG_V2, Sada::Koren, false), CONFIG_V2);
        let a = config_sady(CONFIG_V2, Sada::A, false);
        assert!(a.starts_with(CONFIG_V2) && a.ends_with("os_prefix=zavadzanie-a/\n"), "{a}");
        assert_eq!(a.matches("os_prefix=").count(), 1);
        // firmvér: najviac 98 znakov v riadku (dokumentácia config.txt)
        assert!(a[CONFIG_V2.len()..].lines().all(|r| r.len() <= 98), "{a}");
        let a2 = config_sady(&a, Sada::B, false);
        assert_eq!(a2.matches("\nos_prefix=").count(), 1, "stará predpona preč: {a2}");
        assert!(a2.ends_with("os_prefix=zavadzanie-b/\n"));
        let k = config_sady(CONFIG_V2, Sada::A, true);
        assert!(k.contains("initramfs /initramfs8.cpio.gz followkernel"), "{k}");
        assert!(!k.contains("initramfs initramfs8"));
        assert_eq!(config_sady(&k, Sada::A, true).matches("initramfs //").count(), 0);
    }

    #[test]
    fn h33_stav_tam_a_spat() {
        let s = Stav {
            aktivna: Sada::A,
            verzia: Some("abc1234".into()),
            skusana: Some((Sada::B, "def5678".into())),
            pokusov: 1,
            zlyhane: vec!["0000001".into()],
        };
        assert_eq!(Stav::z_textu(&s.do_textu()), s);
        assert_eq!(Stav::z_textu(""), Stav::default());
        // skúšaná = aktívna alebo koreň je nezmysel → nič sa neskúša; poškodený počet = vyčerpané pokusy
        let z = Stav::z_textu("aktivna=a\nskusana=a\nverzia_skusanej=abc1234\npokusov=?\n");
        assert_eq!((z.skusana, z.pokusov), (None, NAJVIAC_POKUSOV));
        assert_eq!(Stav::z_textu("skusana=koren\nverzia_skusanej=abc1234\n").skusana, None);
        assert_eq!(Stav::z_textu("skusana=b\nverzia_skusanej=../x\n").skusana, None);
    }

    /// Celý život: porovnanie → zápis do sady A → tryboot → beží A → potvrdenie → config.txt z A; ďalšia verzia
    /// ide do B, po potvrdení sa A zmaže. Koreň karty sa nikdy nezmení.
    #[test]
    fn h33_zivot_sady_s_potvrdenim() {
        let povodna = karta_v1();
        let mut k = karta_v1();
        let (b, d) = balik_v2();
        let st = citaj_stav(&k);
        let p = porovnaj(&k, &b, Rodina::Bcm2711, &st, CONFIG_V2, CMD, Some(&firmver_v2()));
        assert_eq!(
            p.rozdiely,
            ["kernel8.img", "bcm2711-rpi-400.dtb", "config.txt"],
            "initramfs sám nespúšťa"
        );
        assert_eq!(p.firmver, ["start4.elf"]);
        assert_eq!(
            p.do_sady.iter().map(|s| s.cesta.as_str()).collect::<Vec<_>>(),
            [
                "kernel8.img",
                "initramfs8.cpio.gz",
                "bcm2711-rpi-400.dtb",
                "bcm2711-rpi-4-b.dtb",
                "overlays/disable-bt.dtbo"
            ],
            "len súbory pre RPi 4/400 – nie RPi 5, RPi 3 ani firmvér"
        );
        let x = priprav(&mut k, &b, &d).unwrap();
        assert_eq!((x.sada, x.initramfs_z_korena), (Sada::A, false));
        nemenne(&k, &povodna);
        assert_eq!(k.s["config.txt"], CONFIG_V1.as_bytes(), "config.txt sa pred potvrdením nemení");
        assert_eq!(k.s["zavadzanie-a/kernel8.img"], b"JADRO-2");
        assert_eq!(k.s["zavadzanie-a/cmdline.txt"], b"console=tty1 quiet rdinit=/init sklenik.sada=a\n");
        assert!(k.je("zavadzanie-a/overlays/README") && k.je("zavadzanie-a/overlays/disable-bt.dtbo"));
        assert!(!k.je("zavadzanie-a/kernel_2712.img") && !k.je("zavadzanie-a/start4.elf"));
        let tryboot = String::from_utf8(k.s[TRYBOOT].clone()).unwrap();
        assert!(tryboot.starts_with(CONFIG_V2) && tryboot.ends_with("os_prefix=zavadzanie-a/\n"));
        // štart pred skúšobným reštartom (napr. reštart do novej verzie R264) – len čaká
        assert_eq!(po_starte(&mut k, CMD), PoStarte::Pripravena(Sada::A));
        assert_eq!(pred_skusobnym_startom(&mut k), Ok(1));
        // firmvér načítal tryboot.txt → beží sada A
        let cmd_a = "coherent_pool=1M console=tty1 quiet rdinit=/init sklenik.sada=a";
        assert_eq!(po_starte(&mut k, cmd_a), PoStarte::NaSkuske(Sada::A, "def5678".into()));
        assert!(potvrd(&mut k, CMD).is_err(), "potvrdiť sa dá len bežiacu skúšanú sadu");
        assert_eq!(potvrd(&mut k, cmd_a), Ok(Sada::A));
        assert_eq!(k.s["config.txt"], tryboot.as_bytes());
        assert_eq!(k.s[ZALOHA_CONFIG], CONFIG_V1.as_bytes(), "pôvodný config.txt odložený");
        assert!(!k.je(TRYBOOT));
        nemenne(&k, &povodna);
        let s = citaj_stav(&k);
        assert_eq!((s.aktivna, s.verzia.as_deref(), s.skusana), (Sada::A, Some("def5678"), None));
        assert_eq!(potvrd(&mut k, cmd_a), Err("nič sa neskúša".into()), "opakované potvrdenie nič nezmení");
        assert_eq!(po_starte(&mut k, cmd_a), PoStarte::Nic(Sada::A));
        // tá istá verzia je zhodná s aktívnou sadou A
        let p = porovnaj(&k, &b, Rodina::Bcm2711, &citaj_stav(&k), CONFIG_V2, CMD, None);
        assert!(p.rozdiely.is_empty(), "{:?}", p.rozdiely);
        // ďalšia verzia (nové jadro) → sada B; po potvrdení A preč, zálohu config.txt zo Zapisovača nechá
        let (mut b3, mut d3) = balik_v2();
        b3.verzia = "ffe0123".into();
        d3.insert("kernel8.img".into(), b"JADRO-3".to_vec());
        b3.subory[0] =
            Subor { cesta: "kernel8.img".into(), velkost: 7, odtlacok: balik::odtlacok(b"JADRO-3") };
        let p = porovnaj(&k, &b3, Rodina::Bcm2711, &citaj_stav(&k), CONFIG_V2, CMD, None);
        assert_eq!(p.rozdiely, ["kernel8.img"]);
        assert_eq!(priprav(&mut k, &b3, &d3).unwrap().sada, Sada::B);
        assert!(k.je("zavadzanie-a/kernel8.img"), "aktívna sada A sa počas prípravy B nemení");
        assert_eq!(pred_skusobnym_startom(&mut k), Ok(1));
        let cmd_b = "console=tty1 quiet rdinit=/init sklenik.sada=b";
        assert_eq!(potvrd(&mut k, cmd_b), Ok(Sada::B));
        assert!(!k.je("zavadzanie-a/kernel8.img") && k.je("zavadzanie-b/kernel8.img"));
        assert_eq!(k.s[ZALOHA_CONFIG], CONFIG_V1.as_bytes());
        assert!(String::from_utf8_lossy(&k.s["config.txt"]).ends_with("os_prefix=zavadzanie-b/\n"));
        nemenne(&k, &povodna);
    }

    /// H44: reštart po zapísaní pokusu sa nekonal (človek začal používať Domov) – pokus sa vráti, ďalší bežný štart
    /// nie je nevydarený skúšobný štart; sada a tryboot.txt ostávajú, neskorší reštart je znova pokus 1.
    #[test]
    fn h44_odlozeny_restart_vrati_pokus() {
        let povodna = karta_v1();
        let mut k = karta_v1();
        assert_eq!(zrus_pokus(&mut k), Err("nič sa neskúša".into()), "bez skúšky nič nezapíše");
        assert_eq!(k.s, povodna.s);
        let (b, d) = balik_v2();
        let x = priprav(&mut k, &b, &d).unwrap();
        assert_eq!(pred_skusobnym_startom(&mut k), Ok(1));
        assert_eq!(zrus_pokus(&mut k), Ok(0));
        assert_eq!(po_starte(&mut k, CMD), PoStarte::Pripravena(x.sada), "bežný štart len čaká");
        assert!(k.je(TRYBOOT) && k.je("zavadzanie-a/kernel8.img"));
        assert_eq!(pred_skusobnym_startom(&mut k), Ok(1));
        assert_eq!(zrus_pokus(&mut k), Ok(0));
        assert_eq!(zrus_pokus(&mut k), Ok(0), "nikdy pod nulu");
        nemenne(&k, &povodna);
    }

    /// Firmvér sa vrátil sám (alebo pád, strážny časovač, vypnutie): 2 pokusy, potom zlyhaná verzia, sada a
    /// tryboot.txt preč; config.txt a koreň karty nedotknuté.
    #[test]
    fn h33_navrat_po_zlyhani() {
        let povodna = karta_v1();
        let mut k = karta_v1();
        let (b, d) = balik_v2();
        priprav(&mut k, &b, &d).unwrap();
        assert_eq!(pred_skusobnym_startom(&mut k), Ok(1));
        assert_eq!(po_starte(&mut k, CMD), PoStarte::Znova(Sada::A, 1));
        assert!(k.je(TRYBOOT) && k.je("zavadzanie-a/kernel8.img"), "sada ostáva na ďalší pokus");
        assert_eq!(pred_skusobnym_startom(&mut k), Ok(2));
        assert!(pred_skusobnym_startom(&mut k).is_err(), "viac ako 2 pokusy nie");
        assert_eq!(po_starte(&mut k, CMD), PoStarte::Zlyhala(Sada::A, "def5678".into()));
        assert!(!k.je(TRYBOOT) && !k.je("zavadzanie-a/kernel8.img"));
        assert_eq!(k.s["config.txt"], CONFIG_V1.as_bytes());
        nemenne(&k, &povodna);
        let s = citaj_stav(&k);
        assert_eq!((s.aktivna, &s.skusana, &s.zlyhane), (Sada::Koren, &None, &vec!["def5678".to_string()]));
        assert!(!s.vzdat());
        // po troch zlyhaných verziách bez úspechu sa na modeli vzdá
        let s = Stav { zlyhane: vec!["a1".into(), "b2".into(), "c3".into()], ..Default::default() };
        assert!(s.vzdat());
        assert!(!Stav { verzia: Some("d4".into()), ..s }.vzdat());
        // zatúlaný tryboot.txt bez skúšky sa zmaže
        k.s.insert(TRYBOOT.into(), b"x".to_vec());
        assert_eq!(po_starte(&mut k, CMD), PoStarte::Nic(Sada::Koren));
        assert!(!k.je(TRYBOOT));
    }

    /// Pokazený zápis, plná karta, zlyhané premenovanie: nič napoly zapísané neostane, tryboot.txt nevznikne
    /// (alebo sa zmaže), koreň karty a config.txt nedotknuté.
    #[test]
    fn h33_chyby_zapisu_nenechaju_nic() {
        let povodna = karta_v1();
        let (b, d) = balik_v2();
        let mut k = karta_v1();
        k.pokaz = Some("zavadzanie-a/bcm2711-rpi-400.dtb".into());
        let e = priprav(&mut k, &b, &d).unwrap_err();
        assert!(e.to_string().contains("nesedí odtlačok"), "{e}");
        assert!(!k.s.keys().any(|c| c.starts_with("zavadzanie-a/")) && !k.je(TRYBOOT));
        assert_eq!(citaj_stav(&k).skusana, None);
        nemenne(&k, &povodna);
        // plná karta: nezmestí sa ani bez initramfs
        let mut k = karta_v1();
        k.volne = Some(1000);
        assert!(matches!(priprav(&mut k, &b, &d), Err(Chyba::Miesto { .. })));
        assert!(!k.je(TRYBOOT) && k.zapisov == 0, "pri nedostatku miesta sa nezapíše nič");
        // zmestí sa len bez nového initramfs → initramfs z koreňa karty (absolútna cesta)
        let mut k = karta_v1();
        k.volne = Some(REZERVA + 30); // súbory sady 33 B, z toho initramfs 8 B
        let x = priprav(&mut k, &b, &d).unwrap();
        assert!(x.initramfs_z_korena);
        assert!(!k.je("zavadzanie-a/initramfs8.cpio.gz"));
        assert!(
            String::from_utf8_lossy(&k.s[TRYBOOT]).contains("initramfs /initramfs8.cpio.gz followkernel")
        );
        assert_eq!(over_sadu(&k, Sada::A).map(|c| c.len()), Ok(k.s[TRYBOOT].len()));
        // aktívna sada bez vlastného initramfs: iný initramfs v balíku sám novú sadu nevyžaduje
        let cmd_a = "console=tty1 quiet rdinit=/init sklenik.sada=a";
        assert_eq!(pred_skusobnym_startom(&mut k), Ok(1));
        k.volne = None;
        assert_eq!(potvrd(&mut k, cmd_a), Ok(Sada::A));
        let p = porovnaj(&k, &b, Rodina::Bcm2711, &citaj_stav(&k), CONFIG_V2, CMD, None);
        assert!(p.rozdiely.is_empty(), "{:?}", p.rozdiely);
        // zlyhané premenovanie tryboot.txt → sada zmazaná
        let mut k = karta_v1();
        k.zlyhaj_premenovanie = true;
        assert!(priprav(&mut k, &b, &d).is_err());
        assert!(!k.s.keys().any(|c| c.starts_with("zavadzanie-a/")) && !k.je(TRYBOOT));
        nemenne(&k, &povodna);
        // karta medzi zápisom a skúšobným štartom pokazila súbor sady → skúšobný štart sa nespustí
        let mut k = karta_v1();
        priprav(&mut k, &b, &d).unwrap();
        k.s.insert("zavadzanie-a/kernel8.img".into(), b"JADRO-X".to_vec());
        assert!(pred_skusobnym_startom(&mut k).unwrap_err().contains("kernel8.img"));
        assert_eq!(citaj_stav(&k).pokusov, 0);
    }

    /// Predvolený balík CI je bez initramfs (mení sa s každou verziou KLÍČA): sada berie systém v pamäti z koreňa
    /// karty (absolútna cesta obíde os_prefix); iný initramfs sám novú sadu nespustí.
    #[test]
    fn h33_balik_bez_initramfs() {
        let (mut b, mut d) = balik_v2();
        b.subory.retain(|s| s.cesta != INITRAMFS);
        d.remove(INITRAMFS);
        let mut k = karta_v1();
        let x = priprav(&mut k, &b, &d).unwrap();
        assert!(x.initramfs_z_korena && !k.je("zavadzanie-a/initramfs8.cpio.gz"));
        let t = String::from_utf8_lossy(&k.s[TRYBOOT]).to_string();
        assert!(
            t.contains("initramfs /initramfs8.cpio.gz followkernel")
                && t.ends_with("os_prefix=zavadzanie-a/\n")
        );
        pred_skusobnym_startom(&mut k).unwrap();
        assert_eq!(potvrd(&mut k, "q sklenik.sada=a"), Ok(Sada::A));
        // nový initramfs v koreni (karta prepísaná len čiastočne) ani v balíku nič nespustí
        let (b2, _) = balik_v2();
        let p = porovnaj(&k, &b2, Rodina::Bcm2711, &citaj_stav(&k), CONFIG_V2, CMD, None);
        assert!(p.rozdiely.is_empty(), "{:?}", p.rozdiely);
        // karta bez initramfs v koreni a balík bez neho → nič sa nezapíše
        let mut k = karta_v1();
        k.s.remove(INITRAMFS);
        assert!(matches!(priprav(&mut k, &b, &d), Err(Chyba::Ina(_))));
        assert!(!k.je(TRYBOOT) && k.zapisov == 0);
    }

    /// Prerušené potvrdenie (config.txt už z A, stav ešte „skúšaná A“): ďalší štart beží z A → znova na skúške,
    /// potvrdenie dobehne bez nového zápisu config.txt.
    #[test]
    fn h33_prerusene_potvrdenie() {
        let mut k = karta_v1();
        let (b, d) = balik_v2();
        priprav(&mut k, &b, &d).unwrap();
        pred_skusobnym_startom(&mut k).unwrap();
        let cfg = k.s[TRYBOOT].clone();
        k.s.insert("config.txt".into(), cfg.clone());
        let cmd_a = "console=tty1 sklenik.sada=a";
        assert_eq!(po_starte(&mut k, cmd_a), PoStarte::NaSkuske(Sada::A, "def5678".into()));
        let pred = k.zapisov;
        assert_eq!(potvrd(&mut k, cmd_a), Ok(Sada::A));
        assert_eq!(k.s["config.txt"], cfg);
        // zapísala sa len záloha config.txt a stav (nový + premenovanie), config.txt nie
        assert_eq!(k.zapisov - pred, 2);
    }

    /// Skutočný súborový systém (priečinok na disku): ten istý postup cez [`KartaNaDisku`].
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn h33_na_disku() {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let koren = std::env::temp_dir().join(format!("orchidea-h33-{n}"));
        let mut k = KartaNaDisku { koren: koren.clone() };
        for (c, d) in karta_v1().s {
            k.zapis(&c, &d).unwrap();
        }
        let (b, d) = balik_v2();
        let st = citaj_stav(&k);
        let p = porovnaj(&k, &b, Rodina::Bcm2711, &st, CONFIG_V2, CMD, None);
        let subory: Vec<(Subor, Vec<u8>)> =
            p.do_sady.iter().map(|s| (s.clone(), d[&s.cesta].clone())).collect();
        assert_eq!(priprav_sadu(&mut k, &b, &subory, CONFIG_V2, CMD).unwrap().sada, Sada::A);
        assert!(koren.join("zavadzanie-a").join("overlays").join("README").exists());
        assert_eq!(pred_skusobnym_startom(&mut k), Ok(1));
        assert_eq!(potvrd(&mut k, "x sklenik.sada=a"), Ok(Sada::A));
        assert!(
            std::fs::read_to_string(koren.join("config.txt")).unwrap().ends_with("os_prefix=zavadzanie-a/\n")
        );
        assert!(!koren.join(TRYBOOT).exists() && !koren.join("config.txt.novy").exists());
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// CI (H33): skutočná karta – zavádzací oddiel obrazu pripojený jadrom (vfat) v `ORCHIDEA_H33_KARTA`, balík
    /// z behu karty v `ORCHIDEA_H33_BALIK`. Zápis sady pre RPi 400, overenie, tryboot.txt, potvrdenie.
    #[test]
    #[ignore]
    fn h33_skutocna_karta() {
        let (Ok(karta), Ok(bd)) = (std::env::var("ORCHIDEA_H33_KARTA"), std::env::var("ORCHIDEA_H33_BALIK"))
        else {
            return;
        };
        let bd = PathBuf::from(bd);
        let b = Balik::z_textu(&std::fs::read_to_string(bd.join(balik::POPIS)).unwrap()).unwrap();
        let citaj = |c: &str| std::fs::read(c.split('/').fold(bd.clone(), |p, x| p.join(x))).unwrap();
        let config = String::from_utf8(citaj(CONFIG)).unwrap();
        let cmdline = String::from_utf8(citaj(CMDLINE)).unwrap();
        let mut k = KartaNaDisku { koren: PathBuf::from(&karta) };
        let model = std::env::var("ORCHIDEA_H33_MODEL").unwrap_or_else(|_| "Raspberry Pi 400 Rev 1.0".into());
        let r = model_z_textu(&model).rodina().unwrap();
        assert!(je_pre_model(&b, r));
        let firmver = std::fs::read_to_string(bd.join(FIRMVER)).ok().and_then(|t| Balik::z_textu(&t).ok());
        let p = porovnaj(&k, &b, r, &citaj_stav(&k), &config, &cmdline, firmver.as_ref());
        println!(
            "H33 porovnanie ({model}): rozdiely {:?}, firmvér {:?}, do sady {}",
            p.rozdiely,
            p.firmver,
            p.do_sady.len()
        );
        assert!(p.rozdiely.is_empty(), "čerstvá karta z toho istého behu musí byť zhodná s balíkom");
        // nový balík (iné jadro) → sada A na skutočnej karte
        let mut b2 = b.clone();
        b2.verzia = "h33skus".into();
        let mut subory = Vec::new();
        for s in &p.do_sady {
            let mut d = citaj(&s.cesta);
            if druh_suboru(r, &s.cesta) == Druh::Jadro {
                d.extend_from_slice(b"H33");
            }
            let n = Subor { cesta: s.cesta.clone(), velkost: d.len() as u64, odtlacok: balik::odtlacok(&d) };
            if let Some(x) = b2.subory.iter_mut().find(|x| x.cesta == s.cesta) {
                *x = n.clone();
            }
            subory.push((n, d));
        }
        let p2 = porovnaj(&k, &b2, r, &citaj_stav(&k), &config, &cmdline, None);
        assert_eq!(p2.rozdiely.len(), 1, "{:?}", p2.rozdiely);
        let x = priprav_sadu(&mut k, &b2, &subory, &config, &cmdline).unwrap();
        println!(
            "H33 sada {} zapísaná: {} B, initramfs z koreňa: {}",
            x.sada.znak(),
            x.bajtov,
            x.initramfs_z_korena
        );
        assert_eq!(over_sadu(&k, x.sada).unwrap().as_bytes(), k.citaj(TRYBOOT).unwrap().as_slice());
        assert_eq!(pred_skusobnym_startom(&mut k), Ok(1));
        let cmd = format!("{} {ZNACKA}a", cmdline.trim());
        assert_eq!(po_starte(&mut k, &cmd), PoStarte::NaSkuske(Sada::A, "h33skus".into()));
        assert_eq!(potvrd(&mut k, &cmd), Ok(Sada::A));
        println!(
            "H33 potvrdené: config.txt končí „{}“",
            String::from_utf8_lossy(&k.citaj(CONFIG).unwrap()).lines().last().unwrap_or("")
        );
    }
}
