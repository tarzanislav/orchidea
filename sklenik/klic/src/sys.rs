//! Volania jadra Linux, ktoré štandardná knižnica Rustu nemá (pripojenie súborových systémov, vypnutie,
//! zber ukončených procesov, zapnutie sieťového rozhrania, obrazovka, meno zariadenia). Jediné miesto KLÍČA s nebezpečným kódom.

#![allow(unsafe_code)]

use std::ffi::{CString, c_char, c_int, c_ulong, c_void};
use std::io;

unsafe extern "C" {
    fn mount(
        zdroj: *const c_char,
        ciel: *const c_char,
        typ: *const c_char,
        priznaky: c_ulong,
        data: *const c_void,
    ) -> c_int;
    fn umount2(ciel: *const c_char, priznaky: c_int) -> c_int;
    fn reboot(prikaz: c_int) -> c_int;
    fn sync();
    fn waitpid(pid: c_int, stav: *mut c_int, volby: c_int) -> c_int;
    fn socket(domena: c_int, typ: c_int, protokol: c_int) -> c_int;
    fn ioctl(fd: c_int, poziadavka: c_ulong, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn dup2(stary: c_int, novy: c_int) -> c_int;
    fn sethostname(meno: *const u8, dlzka: usize) -> c_int;
    fn swapon(cesta: *const c_char, priznaky: c_int) -> c_int;
    fn sched_setaffinity(pid: c_int, velkost: usize, maska: *const u64) -> c_int;
    fn sysconf(meno: c_int) -> core::ffi::c_long;
    fn setpriority(druh: c_int, kto: u32, priorita: c_int) -> c_int;
    fn bind(fd: c_int, adresa: *const c_void, dlzka: u32) -> c_int;
    fn poll(fds: *mut PollFd, pocet: c_ulong, cakanie_ms: c_int) -> c_int;
    fn recv(fd: c_int, buf: *mut c_void, dlzka: usize, priznaky: c_int) -> isize;
    fn read(fd: c_int, buf: *mut c_void, dlzka: usize) -> isize;
    fn mmap(
        adresa: *mut c_void,
        dlzka: usize,
        ochrana: c_int,
        priznaky: c_int,
        fd: c_int,
        posun: i64,
    ) -> *mut c_void;
    fn munmap(adresa: *mut c_void, dlzka: usize) -> c_int;
    fn lseek(fd: c_int, posun: i64, odkial: c_int) -> i64;
    fn syscall(cislo: std::ffi::c_long, ...) -> std::ffi::c_long;
    fn prctl(volba: c_int, ...) -> c_int;
    fn fcntl(fd: c_int, prikaz: c_int, ...) -> c_int;
    fn setsockopt(fd: c_int, uroven: c_int, volba: c_int, hodnota: *const c_void, dlzka: u32) -> c_int;
    fn posix_fadvise(fd: c_int, posun: i64, dlzka: i64, rada: c_int) -> c_int;
    fn sendmsg(fd: c_int, sprava: *const Msghdr, priznaky: c_int) -> isize;
}

/// `struct iovec`
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
#[repr(C)]
struct Iovec {
    zaciatok: *const c_void,
    dlzka: usize,
}

/// `struct msghdr` (glibc aj musl: na 64-bitových little-endian doskách `int msg_iovlen, __pad1` = `size_t`)
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
#[repr(C)]
struct Msghdr {
    meno: *const c_void,
    dlzka_mena: u32,
    iov: *const Iovec,
    pocet_iov: usize,
    riadenie: *const c_void,
    dlzka_riadenia: usize,
    priznaky: c_int,
}

/// `struct pollfd`
#[repr(C)]
struct PollFd {
    fd: c_int,
    udalosti: i16,
    vratene: i16,
}

/// R264: len na čítanie – hľadanie aktualizácie nič nezapíše (ani príznak „použitý“ oddielu FAT).
pub const MS_RDONLY: c_ulong = 1;
pub const MS_NOSUID: c_ulong = 2;
pub const MS_NODEV: c_ulong = 4;
pub const MS_NOEXEC: c_ulong = 8;
pub const MS_NOATIME: c_ulong = 1024;
/// Voľby pripojenia oddielu FAT karty: zápis hneď (`flush`) a dlhé mená v UTF-8 (`utf8`) – bez `utf8` jadro prekladá
/// mená cez ISO 8859-1 a súbor s „č“, „ľ“, „ž“ … sa nedá vytvoriť (EINVAL; server zberača 28. 11. 2026: priečinok
/// „03 RPi 3 B+ kovový chladič“).
pub const VOLBY_FAT: &str = "flush,utf8";

const RB_POWER_OFF: c_int = 0x4321_fedc_u32 as c_int;
const RB_AUTOBOOT: c_int = 0x0123_4567;
const WNOHANG: c_int = 1;

const AF_INET: c_int = 2;
const SOCK_DGRAM: c_int = 2;
const SOCK_CLOEXEC: c_int = 0o2000000;
const SIOCGIFFLAGS: c_ulong = 0x8913;
const SIOCSIFFLAGS: c_ulong = 0x8914;
const IFF_UP: i16 = 1;
const FBIOGET_VSCREENINFO: c_ulong = 0x4600;
const KDSETMODE: c_ulong = 0x4B3A;
const KD_GRAPHICS: c_ulong = 1;

/// `struct ifreq`: meno (16 B) + spoločná časť; 40 B stačí na 32- aj 64-bitovom jadre.
const IFREQ: usize = 40;
const SIOCETHTOOL: c_ulong = 0x8946;
const ETHTOOL_GEEE: u32 = 0x44;
const ETHTOOL_SEEE: u32 = 0x45;
const SC_PAGESIZE: c_int = 30;
const SWAP_FLAG_PREFER: c_int = 0x8000;
const WDIOC_SETTIMEOUT: c_ulong = 0xC004_5706;
/// H343: skutočne nastavený čas strážneho časovača (`_IOR('W', 7, int)`).
const WDIOC_GETTIMEOUT: c_ulong = 0x8004_5707;
/// H343: stav po štarte (`_IOR('W', 2, int)`) – bit `WDIOF_CARDRESET` = posledný reštart urobil časovač.
const WDIOC_GETBOOTSTATUS: c_ulong = 0x8004_5702;
const AF_NETLINK: u16 = 16;
const SOCK_RAW: c_int = 3;
const SOCK_NONBLOCK: c_int = 0o4000;
const NETLINK_ROUTE: c_int = 0;
const NETLINK_KOBJECT_UEVENT: c_int = 15;
/// Skupina správ o sieťových rozhraniach (kábel pripojený/odpojený).
const RTMGRP_LINK: u32 = 1;
/// Skupina udalostí jadra o zariadeniach (pripojené/odpojené USB, karta, obrazovka …).
const UEVENT_JADRA: u32 = 1;
const POLLIN: i16 = 1;
const MSG_DONTWAIT: c_int = 0x40;
const SOL_SOCKET: c_int = 1;
const SO_BINDTODEVICE: c_int = 25;

/// Pripojí súborový systém.
pub fn pripoj(zdroj: &str, ciel: &str, typ: &str, priznaky: c_ulong) -> io::Result<()> {
    let (z, c, t) = (cstr(zdroj)?, cstr(ciel)?, cstr(typ)?);
    // SAFETY: všetky reťazce sú platné C reťazce žijúce počas volania, data je NULL.
    let r = unsafe { mount(z.as_ptr(), c.as_ptr(), t.as_ptr(), priznaky, std::ptr::null()) };
    if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Pripojí súborový systém s voľbami ovládača (napr. `flush` pre FAT – R122).
pub fn pripoj_s_volbami(
    zdroj: &str,
    ciel: &str,
    typ: &str,
    priznaky: c_ulong,
    volby: &str,
) -> io::Result<()> {
    let (z, c, t, v) = (cstr(zdroj)?, cstr(ciel)?, cstr(typ)?, cstr(volby)?);
    // SAFETY: všetky reťazce sú platné C reťazce žijúce počas volania; volby sú text ukončený nulou.
    let r = unsafe { mount(z.as_ptr(), c.as_ptr(), t.as_ptr(), priznaky, v.as_ptr() as *const c_void) };
    if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Odpojí súborový systém (jadro pritom zapíše všetko, čo ešte nebolo zapísané).
pub fn odpoj(ciel: &str) -> io::Result<()> {
    let c = cstr(ciel)?;
    // SAFETY: platný C reťazec žijúci počas volania; bez príznakov.
    if unsafe { umount2(c.as_ptr(), 0) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Najnižšia priorita pre volajúce vlákno (nice 19) – práca na pozadí nepredbehne nič iné (R122).
pub fn nizka_priorita() -> io::Result<()> {
    // SAFETY: PRIO_PROCESS (0) s kto = 0 je na Linuxe volajúce vlákno; len celé čísla.
    if unsafe { setpriority(0, 0, 19) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Zapíše všetky vyrovnávacie pamäte jadra na disky.
pub fn zapis_vyrovnavacie() {
    // SAFETY: sync nemá parametre ani výsledok.
    unsafe { sync() }
}

/// Zapíše vyrovnávacie pamäte na disk a vypne zariadenie (alebo reštartuje).
pub fn vypni(restart: bool) -> io::Error {
    // SAFETY: sync nemá parametre; reboot sa volá s platnou konštantou jadra.
    unsafe {
        sync();
        reboot(if restart { RB_AUTOBOOT } else { RB_POWER_OFF });
    }
    io::Error::last_os_error()
}

/// H33: reštart s argumentom `"0 tryboot"` (`reboot(2)` s `LINUX_REBOOT_CMD_RESTART2`) – jadro Raspberry Pi pošle
/// firmvéru jednorazový príznak tryboot (`RPI_FIRMWARE_SET_REBOOT_FLAGS`), firmvér potom načíta `tryboot.txt`
/// namiesto `config.txt`. Číslo `0` = predvolený oddiel. Vráti sa len pri chybe.
pub fn restart_tryboot() -> io::Error {
    // jadro berie `int` a `unsigned int` – na 32-bitových systémoch je `c_long` 32-bitový (rovnaké bity)
    const MAGIC1: std::ffi::c_long = 0xfee1_dead_u32 as std::ffi::c_long;
    const MAGIC2: std::ffi::c_long = 0x2812_1969;
    const RESTART2: std::ffi::c_long = 0xa1b2_c3d4_u32 as std::ffi::c_long;
    #[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
    const CISLO: std::ffi::c_long = 142;
    #[cfg(target_arch = "arm")]
    const CISLO: std::ffi::c_long = 88;
    #[cfg(target_arch = "x86_64")]
    const CISLO: std::ffi::c_long = 169;
    #[cfg(not(any(
        target_arch = "aarch64",
        target_arch = "riscv64",
        target_arch = "arm",
        target_arch = "x86_64"
    )))]
    {
        return io::Error::new(io::ErrorKind::Unsupported, "reštart s príznakom tryboot len na ARM");
    }
    #[cfg(any(
        target_arch = "aarch64",
        target_arch = "riscv64",
        target_arch = "arm",
        target_arch = "x86_64"
    ))]
    {
        let argument = c"0 tryboot";
        // SAFETY: sync nemá parametre; reboot dostane magické čísla jadra, platný príkaz a C reťazec žijúci počas
        // volania (konštanta programu).
        unsafe {
            sync();
            syscall(CISLO, MAGIC1, MAGIC2, RESTART2, argument.as_ptr());
        }
        io::Error::last_os_error()
    }
}

/// Zozbiera všetky ukončené procesy (úloha PID 1). Vráti ich počet.
pub fn zber_procesov() -> usize {
    let mut n = 0;
    loop {
        let mut stav: c_int = 0;
        // SAFETY: stav je platná premenná; WNOHANG – volanie neblokuje.
        let pid = unsafe { waitpid(-1, &mut stav, WNOHANG) };
        if pid <= 0 {
            return n;
        }
        n += 1;
    }
}

/// Zapne sieťové rozhranie (ako `ip link set <meno> up`). Vráti `true`, ak bolo vypnuté a zaplo sa.
pub fn zapni_rozhranie(meno: &str) -> io::Result<bool> {
    nastav_rozhranie(meno, true)
}

/// Zapne alebo vypne sieťové rozhranie (`ip link set <meno> up/down`). Vypnuté rozhranie odpojí čip siete
/// (PHY prejde do úsporného stavu) a vypne takty radiča. Vráti `true`, ak sa stav zmenil.
pub fn nastav_rozhranie(meno: &str, zapnute: bool) -> io::Result<bool> {
    if meno.is_empty() || meno.len() >= 16 || meno.contains('\0') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "neplatné meno rozhrania"));
    }
    // SAFETY: obyčajné volanie jadra s konštantami; výsledok sa kontroluje.
    let fd = unsafe { socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut ifr = [0u8; IFREQ];
    ifr[..meno.len()].copy_from_slice(meno.as_bytes());
    let vysledok = (|| {
        // SAFETY: ifr je platná vyrovnávacia pamäť veľkosti struct ifreq, žije počas volania.
        if unsafe { ioctl(fd, SIOCGIFFLAGS, ifr.as_mut_ptr()) } < 0 {
            return Err(io::Error::last_os_error());
        }
        let priznaky = i16::from_ne_bytes([ifr[16], ifr[17]]);
        if (priznaky & IFF_UP != 0) == zapnute {
            return Ok(false);
        }
        let nove = if zapnute { priznaky | IFF_UP } else { priznaky & !IFF_UP };
        ifr[16..18].copy_from_slice(&nove.to_ne_bytes());
        // SAFETY: ako vyššie.
        if unsafe { ioctl(fd, SIOCSIFFLAGS, ifr.as_mut_ptr()) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(true)
    })();
    // SAFETY: fd je náš otvorený deskriptor, zatvára sa raz.
    unsafe { close(fd) };
    vysledok
}

/// Popis obrazovky od jadra (`struct fb_var_screeninfo` ako 40 slov po 32 bitoch).
pub fn fb_vlastnosti(fb: &std::fs::File) -> io::Result<[u32; 40]> {
    use std::os::fd::AsRawFd;
    let mut v = [0u32; 40];
    // SAFETY: v má presne veľkosť fb_var_screeninfo (160 B), deskriptor je platný počas volania.
    if unsafe { ioctl(fb.as_raw_fd(), FBIOGET_VSCREENINFO, v.as_mut_ptr()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(v)
}

/// Prepne konzolu do grafického režimu – jadro potom do obrazovky nekreslí text.
pub fn graficka_konzola(tty: &std::fs::File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: KDSETMODE berie celé číslo hodnotou; deskriptor je platný.
    if unsafe { ioctl(tty.as_raw_fd(), KDSETMODE, KD_GRAPHICS) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// **H236:** štandardný výstup procesu (deskriptor 1) do súboru `f` – výpisy KLÍČA na tty1, keď je konzola jadra
/// len sériová linka.
pub fn presmeruj_vystup(f: &std::fs::File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: oba deskriptory sú platné; dup2 len zdvojí deskriptor `f` na číslo 1 (starý výstup sa zatvorí).
    if unsafe { dup2(f.as_raw_fd(), 1) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Nastaví meno zariadenia v sieti (ako `hostname`).
pub fn nastav_meno(meno: &str) -> io::Result<()> {
    // SAFETY: ukazovateľ a dĺžka pochádzajú z platného reťazca.
    if unsafe { sethostname(meno.as_ptr(), meno.len()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn cstr(s: &str) -> io::Result<CString> {
    CString::new(s).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "reťazec obsahuje nulový znak"))
}

/// Veľkosť stránky pamäte (4 kB; RPi 5 má 16 kB).
pub fn velkost_stranky() -> usize {
    // SAFETY: sysconf len číta nastavenie systému.
    let v = unsafe { sysconf(SC_PAGESIZE) };
    if v > 0 { v as usize } else { 4096 }
}

/// Zapne odkladaciu pamäť (zram) s prednosťou `priorita`.
pub fn zapni_odkladanie(cesta: &str, priorita: c_int) -> io::Result<()> {
    let c = CString::new(cesta).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    // SAFETY: platný reťazec ukončený nulou, žije počas volania.
    if unsafe { swapon(c.as_ptr(), SWAP_FLAG_PREFER | (priorita & 0x7fff)) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

const ETHTOOL_GSET: u32 = 0x1;
const ETHTOOL_SSET: u32 = 0x2;
/// Ponúkané režimy, ktoré ostanú bez gigabitu: 10/100 Mb/s (bity 0–3), samočinné dohodnutie, druhy
/// rozhraní a riadenie toku (bity 6–11, 13, 14).
pub const BEZ_GIGABITU: u32 = 0x0000_6FCF;

/// R126: Ethernet ponúkne len 10/100 Mb/s (gigabitový čip siete berie v pokoji viac energie). Spojenie sa
/// znova dohodne (asi 2–3 s). Vráti `Ok(true)`, ak sa ponuka zmenila.
pub fn ethernet_bez_gigabitu(meno: &str) -> io::Result<bool> {
    // len gigabit preč, 10/100 ostáva (ako pred R170)
    ethernet_rychlost(meno, 100)
}

/// Ponúkané režimy najviac do `max_mbs` (10, 100, 1000) z podporovaných; ostatné bity (autoneg, pauza)
/// ostávajú. `None`, ak sa nič nemení alebo by nezostal žiadny režim.
pub fn ponuka_do(podporovane: u32, ponuka: u32, max_mbs: u32) -> Option<u32> {
    let rychlosti = match max_mbs {
        0..=10 => 0x03,
        11..=100 => 0x0F,
        _ => 0x3F,
    };
    let nova = if max_mbs > 100 {
        (ponuka & !0x3F) | (podporovane & rychlosti)
    } else {
        // bez gigabitu aj bez rýchlejších režimov (2,5/10 Gb/s)
        (ponuka & BEZ_GIGABITU & !0x0F) | (podporovane & rychlosti)
    };
    (nova != ponuka && nova & 0x3F != 0).then_some(nova)
}

/// R170: sieť v troch stupňoch – ponuka najviac 10, 100 alebo 1000 Mb/s. Vráti `Ok(true)`, ak sa zmenila
/// (spojenie sa znova dohodne, asi 2–3 s).
pub fn ethernet_rychlost(meno: &str, max_mbs: u32) -> io::Result<bool> {
    if meno.is_empty() || meno.len() >= 16 || meno.contains('\0') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "neplatné meno rozhrania"));
    }
    // struct ethtool_cmd: 44 bajtov – cmd, supported, advertising (posun 8), …, autoneg (posun 18)
    let mut cmd = [0u32; 11];
    cmd[0] = ETHTOOL_GSET;
    // SAFETY: obyčajné volanie jadra s konštantami; výsledok sa kontroluje.
    let fd = unsafe { socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut ifr = [0u8; IFREQ];
    ifr[..meno.len()].copy_from_slice(meno.as_bytes());
    let vysledok = (|| {
        let mut volaj = |cmd: &mut [u32; 11]| {
            let ukazovatel = cmd.as_mut_ptr() as usize;
            ifr[16..16 + size_of::<usize>()].copy_from_slice(&ukazovatel.to_ne_bytes());
            // SAFETY: ifr obsahuje meno a ukazovateľ na cmd (44 B); obe žijú počas volania.
            if unsafe { ioctl(fd, SIOCETHTOOL, ifr.as_mut_ptr()) } < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        };
        volaj(&mut cmd)?;
        let autoneg = cmd[4].to_ne_bytes()[2];
        let nova = ponuka_do(cmd[1], cmd[2], max_mbs);
        let Some(nova) = nova.filter(|_| autoneg == 1) else {
            return Ok(false);
        };
        cmd[0] = ETHTOOL_SSET;
        cmd[2] = nova;
        volaj(&mut cmd)?;
        Ok(true)
    })();
    // SAFETY: fd je náš otvorený deskriptor, zatvára sa raz.
    unsafe { close(fd) };
    vysledok
}

/// **H307:** schopnosti linky len čítaním (`ETHTOOL_GSET`, nič nemení): (režimy, ktoré čip siete vie – `supported`,
/// režimy, ktoré ponúka druhá strana kábla – `lp_advertising`; 0 = ovládač ich nehlási alebo linka nemá spojenie).
/// Bity ako `SUPPORTED_*` (1000BASE-T = bity 4 a 5). **H309:** tretia hodnota = ponuka krabičky (`advertising`) –
/// keď v nej 1000BASE-T chýba (H300 – len 100 Mb/s, sieť podľa potreby 10 Mb/s), PHY si s druhou stranou nevymení
/// stránky 1000BASE-T a `lp_advertising` gigabit neukáže, aj keď ho router vie.
pub fn ethernet_schopnosti(meno: &str) -> io::Result<(u32, u32, u32)> {
    if meno.is_empty() || meno.len() >= 16 || meno.contains('\0') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "neplatné meno rozhrania"));
    }
    // struct ethtool_cmd: 44 bajtov – supported (posun 4), lp_advertising (posun 32)
    let mut cmd = [0u32; 11];
    cmd[0] = ETHTOOL_GSET;
    // SAFETY: obyčajné volanie jadra s konštantami; výsledok sa kontroluje.
    let fd = unsafe { socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut ifr = [0u8; IFREQ];
    ifr[..meno.len()].copy_from_slice(meno.as_bytes());
    let ukazovatel = cmd.as_mut_ptr() as usize;
    ifr[16..16 + size_of::<usize>()].copy_from_slice(&ukazovatel.to_ne_bytes());
    // SAFETY: ifr obsahuje meno a ukazovateľ na cmd (44 B); obe žijú počas volania.
    let vysledok = if unsafe { ioctl(fd, SIOCETHTOOL, ifr.as_mut_ptr()) } < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok((cmd[1], cmd[8], cmd[2]))
    };
    // SAFETY: fd je náš otvorený deskriptor, zatvára sa raz.
    unsafe { close(fd) };
    vysledok
}

/// Vypne úsporný režim Ethernetu (EEE) na rozhraní – na RPi 3 B+, 4 a 400 známa príčina výpadkov spojenia.
/// Vráti `Ok(false)`, ak EEE nebolo zapnuté.
pub fn vypni_eee(meno: &str) -> io::Result<bool> {
    if meno.is_empty() || meno.len() >= 16 || meno.contains('\0') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "neplatné meno rozhrania"));
    }
    // struct ethtool_eee: cmd, supported, advertised, lp_advertised, eee_active, eee_enabled,
    // tx_lpi_enabled, tx_lpi_timer, reserved[2] – 10 slov po 32 bitoch
    let mut eee = [0u32; 10];
    eee[0] = ETHTOOL_GEEE;
    // SAFETY: obyčajné volanie jadra s konštantami; výsledok sa kontroluje.
    let fd = unsafe { socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut ifr = [0u8; IFREQ];
    ifr[..meno.len()].copy_from_slice(meno.as_bytes());
    let vysledok = (|| {
        let mut volaj = |eee: &mut [u32; 10]| {
            let ukazovatel = eee.as_mut_ptr() as usize;
            ifr[16..16 + size_of::<usize>()].copy_from_slice(&ukazovatel.to_ne_bytes());
            // SAFETY: ifr obsahuje meno a ukazovateľ na eee; obe žijú počas volania.
            if unsafe { ioctl(fd, SIOCETHTOOL, ifr.as_mut_ptr()) } < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        };
        volaj(&mut eee)?;
        if eee[5] == 0 && eee[6] == 0 {
            return Ok(false);
        }
        eee[0] = ETHTOOL_SEEE;
        eee[5] = 0;
        eee[6] = 0;
        volaj(&mut eee)?;
        Ok(true)
    })();
    // SAFETY: fd je náš otvorený deskriptor, zatvára sa raz.
    unsafe { close(fd) };
    vysledok
}

/// **H275:** počítadlá ovládača siete ako `ethtool -S` (uapi `linux/ethtool.h`: ETHTOOL_GDRVINFO – meno ovládača
/// a počet počítadiel, ETHTOOL_GSTRINGS s množinou ETH_SS_STATS – mená po 32 bajtoch, ETHTOOL_GSTATS – hodnoty u64).
/// Pri stmmac ukážu, či karta rámce prijíma (`mmc_rx_framecount_gb`), či ich ovládač spracúva (`rx_pkt_n`) a či chýbali
/// buffre (`rx_buf_unav_irq`). Vráti (ovládač, [(meno, hodnota)]).
pub fn ethtool_statistiky(meno: &str) -> io::Result<(String, Vec<(String, u64)>)> {
    const ETHTOOL_GDRVINFO: u32 = 0x03;
    const ETHTOOL_GSTRINGS: u32 = 0x1b;
    const ETHTOOL_GSTATS: u32 = 0x1d;
    const ETH_SS_STATS: u32 = 1;
    const DLZKA_MENA: usize = 32;
    /// Rezerva navyše: jadro zapíše toľko položiek, koľko má samo (nie koľko sme pýtali).
    const REZERVA: usize = 64;
    if meno.is_empty() || meno.len() >= 16 || meno.contains('\0') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "neplatné meno rozhrania"));
    }
    // SAFETY: obyčajné volanie jadra s konštantami; výsledok sa kontroluje.
    let fd = unsafe { socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut ifr = [0u8; IFREQ];
    ifr[..meno.len()].copy_from_slice(meno.as_bytes());
    let vysledok = (|| {
        let mut volaj = |data: *mut u8| {
            ifr[16..16 + size_of::<usize>()].copy_from_slice(&(data as usize).to_ne_bytes());
            // SAFETY: ifr obsahuje meno a ukazovateľ na vyrovnávaciu pamäť volajúceho, ktorá žije počas volania a je
            // dosť veľká pre odpoveď jadra (počet položiek + rezerva).
            if unsafe { ioctl(fd, SIOCETHTOOL, ifr.as_mut_ptr()) } < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        };
        // struct ethtool_drvinfo (196 B): cmd, driver[32] … reserved2[12], n_priv_flags (176), n_stats (180) …
        let mut info = [0u8; 196];
        info[..4].copy_from_slice(&ETHTOOL_GDRVINFO.to_ne_bytes());
        volaj(info.as_mut_ptr())?;
        let ovladac = String::from_utf8_lossy(&info[4..36]).trim_end_matches('\0').to_string();
        let n = u32::from_ne_bytes([info[180], info[181], info[182], info[183]]) as usize;
        if n == 0 || n > 4096 {
            return Ok((ovladac, Vec::new()));
        }
        // struct ethtool_gstrings: cmd, string_set, len, data[len × 32]
        let mut mena = vec![0u8; 12 + (n + REZERVA) * DLZKA_MENA];
        mena[..4].copy_from_slice(&ETHTOOL_GSTRINGS.to_ne_bytes());
        mena[4..8].copy_from_slice(&ETH_SS_STATS.to_ne_bytes());
        mena[8..12].copy_from_slice(&(n as u32).to_ne_bytes());
        volaj(mena.as_mut_ptr())?;
        let n_mien = (u32::from_ne_bytes([mena[8], mena[9], mena[10], mena[11]]) as usize).min(n + REZERVA);
        // struct ethtool_stats: cmd, n_stats, data[n_stats] (u64 – pole u64 kvôli zarovnaniu)
        let mut hodnoty = vec![0u64; 1 + n + REZERVA];
        let h = ETHTOOL_GSTATS.to_ne_bytes();
        let p = (n as u32).to_ne_bytes();
        hodnoty[0] = u64::from_ne_bytes([h[0], h[1], h[2], h[3], p[0], p[1], p[2], p[3]]);
        volaj(hodnoty.as_mut_ptr() as *mut u8)?;
        let b = hodnoty[0].to_ne_bytes();
        let n_hodnot = (u32::from_ne_bytes([b[4], b[5], b[6], b[7]]) as usize).min(n + REZERVA);
        let pocet = n_mien.min(n_hodnot);
        let v = (0..pocet)
            .map(|i| {
                let m = &mena[12 + i * DLZKA_MENA..12 + (i + 1) * DLZKA_MENA];
                let koniec = m.iter().position(|&b| b == 0).unwrap_or(DLZKA_MENA);
                (String::from_utf8_lossy(&m[..koniec]).to_string(), hodnoty[1 + i])
            })
            .collect();
        Ok((ovladac, v))
    })();
    // SAFETY: fd je náš otvorený deskriptor, zatvára sa raz.
    unsafe { close(fd) };
    vysledok
}

/// Pripne aktuálne vlákno na jedno jadro procesora.
pub fn pripni_na_jadro(jadro: usize) -> io::Result<()> {
    let mut maska = [0u64; 16];
    if jadro >= 1024 {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    maska[jadro / 64] = 1 << (jadro % 64);
    // SAFETY: maska je platné pole 128 bajtov, žije počas volania.
    if unsafe { sched_setaffinity(0, size_of_val(&maska), maska.as_ptr()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Hardvérový strážny časovač (R99): ak ho KLÍČ do `sekund` nenakŕmi, doska sa sama reštartuje.
pub fn otvor_strazny_casovac(sekund: c_int) -> io::Result<std::fs::File> {
    let f = std::fs::OpenOptions::new().write(true).open("/dev/watchdog")?;
    nastav_strazny_casovac(&f, sekund)?;
    Ok(f)
}

/// Čas strážneho časovača otvoreného `f` (R264: aj prevzatého po spustení novej verzie KLÍČA).
pub fn nastav_strazny_casovac(f: &std::fs::File, sekund: c_int) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let mut t = sekund;
    // SAFETY: ukazovateľ na c_int, žije počas volania; deskriptor patrí f.
    if unsafe { ioctl(f.as_raw_fd(), WDIOC_SETTIMEOUT, &mut t as *mut c_int) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// **H396:** nový čas strážneho časovača cez deskriptor hlavnej slučky (reštart s poistkou zo svojho vlákna –
/// zariadenie sa nedá otvoriť druhýkrát). `WDIOC_SETTIMEOUT` časovač zároveň nakŕmi (odpočet začína teraz)
/// a vráti čas, ktorý ovládač skutočne nastavil.
pub fn strazny_cas_fd(fd: c_int, sekund: c_int) -> io::Result<c_int> {
    if fd < 0 {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    let mut t = sekund;
    // SAFETY: ukazovateľ na c_int, žije počas volania; deskriptor patrí otvorenému strážnemu časovaču hlavnej
    // slučky (súbor sa nezatvára do konca procesu), neplatný deskriptor jadro odmietne (EBADF).
    if unsafe { ioctl(fd, WDIOC_SETTIMEOUT, &mut t as *mut c_int) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(t)
}

/// **H343:** čas, ktorý ovládač strážneho časovača skutočne nastavil (s), a stav po štarte (`WDIOC_GETBOOTSTATUS`) –
/// ovládač smie žiadaný čas zmeniť (hranice hardvéru); `None` = ovládač údaj nedá.
pub fn stav_strazneho_casovaca(f: &std::fs::File) -> (Option<c_int>, Option<u32>) {
    use std::os::fd::AsRawFd;
    let citaj = |poziadavka: c_ulong| {
        let mut h: c_int = 0;
        // SAFETY: ukazovateľ na c_int, žije počas volania; deskriptor patrí f.
        (unsafe { ioctl(f.as_raw_fd(), poziadavka, &mut h as *mut c_int) } >= 0).then_some(h)
    };
    (citaj(WDIOC_GETTIMEOUT), citaj(WDIOC_GETBOOTSTATUS).map(|b| b as u32))
}

/// R264: má deskriptor prežiť spustenie iného programu (exec)? Strážny časovač sa takto odovzdá novej verzii
/// KLÍČA – zariadenie /dev/watchdog sa nedá otvoriť dvakrát a zavretý bez „V“ by dosku reštartoval.
pub fn dedi_pri_exec(fd: c_int, dedi: bool) -> io::Result<()> {
    const F_SETFD: c_int = 2;
    const FD_CLOEXEC: c_int = 1;
    // SAFETY: fcntl s číselným argumentom, deskriptor kontroluje jadro (neplatný → EBADF).
    if unsafe { fcntl(fd, F_SETFD, if dedi { 0 } else { FD_CLOEXEC }) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// **H205 D2:** zápis do rúry bez čakania (`O_NONBLOCK`) – plná rúra vráti `WouldBlock` namiesto zablokovania.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn bez_cakania(fd: c_int) -> io::Result<()> {
    const F_GETFL: c_int = 3;
    const F_SETFL: c_int = 4;
    const O_NONBLOCK: c_int = 0o4000;
    // SAFETY: fcntl s číselným argumentom, deskriptor kontroluje jadro (neplatný → EBADF).
    let priznaky = unsafe { fcntl(fd, F_GETFL) };
    if priznaky < 0 || unsafe { fcntl(fd, F_SETFL, priznaky | O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// **H205 D2:** voľné miesto v rúre (bajty): kapacita (`F_GETPIPE_SZ`) mínus to, čo v nej čaká (`FIONREAD`).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn volne_v_rure(fd: c_int) -> io::Result<usize> {
    const F_GETPIPE_SZ: c_int = 1032;
    const FIONREAD: c_ulong = 0x541B;
    // SAFETY: fcntl s číselným argumentom, deskriptor kontroluje jadro.
    let kapacita = unsafe { fcntl(fd, F_GETPIPE_SZ) };
    if kapacita < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut v: c_int = 0;
    ioctl_struct(fd, FIONREAD, &mut v)?;
    Ok((kapacita as usize).saturating_sub(v.max(0) as usize))
}

/// R264: súbor zdedený cez exec podľa čísla deskriptora (`None`, ak taký deskriptor nie je otvorený).
pub fn zdedeny_subor(fd: c_int) -> Option<std::fs::File> {
    use std::os::fd::FromRawFd;
    const F_GETFD: c_int = 1;
    // SAFETY: F_GETFD len overí, že deskriptor je otvorený.
    if fd < 3 || unsafe { fcntl(fd, F_GETFD) } < 0 {
        return None;
    }
    // SAFETY: deskriptor je otvorený a odovzdaný práve tomuto programu (premenná prostredia od štartéra);
    // nikto iný ho nevlastní.
    Some(unsafe { std::fs::File::from_raw_fd(fd) })
}

/// R264: zahodí stránky súboru z vyrovnávacej pamäte (po `sync_all`) – ďalšie čítanie ide z karty, takže
/// overenie odtlačku po zápise naozaj overí kartu.
pub fn zabudni_v_pamati(f: &std::fs::File) {
    use std::os::fd::AsRawFd;
    const POSIX_FADV_DONTNEED: c_int = 4;
    // SAFETY: obyčajné volanie s platným deskriptorom; výsledok je len rada jadru.
    unsafe { posix_fadvise(f.as_raw_fd(), 0, 0, POSIX_FADV_DONTNEED) };
}

/// Stav úsporného režimu Ethernetu (EEE): (zapnutý, práve aktívny so súperom na druhej strane kábla).
/// `Ok(None)`, ak ho rozhranie nepodporuje.
pub fn eee_stav(meno: &str) -> io::Result<Option<(bool, bool)>> {
    if meno.is_empty() || meno.len() >= 16 || meno.contains('\0') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "neplatné meno rozhrania"));
    }
    let mut eee = [0u32; 10];
    eee[0] = ETHTOOL_GEEE;
    // SAFETY: obyčajné volanie jadra s konštantami; výsledok sa kontroluje.
    let fd = unsafe { socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut ifr = [0u8; IFREQ];
    ifr[..meno.len()].copy_from_slice(meno.as_bytes());
    let ukazovatel = eee.as_mut_ptr() as usize;
    ifr[16..16 + size_of::<usize>()].copy_from_slice(&ukazovatel.to_ne_bytes());
    // SAFETY: ifr obsahuje meno a ukazovateľ na eee; obe žijú počas volania.
    let r = unsafe { ioctl(fd, SIOCETHTOOL, ifr.as_mut_ptr()) };
    let chyba = io::Error::last_os_error();
    // SAFETY: fd je náš otvorený deskriptor, zatvára sa raz.
    unsafe { close(fd) };
    if r < 0 {
        // EOPNOTSUPP – ovládač EEE nepozná
        return if chyba.raw_os_error() == Some(95) { Ok(None) } else { Err(chyba) };
    }
    if eee[1] == 0 {
        return Ok(None);
    }
    Ok(Some((eee[5] != 0, eee[4] != 0)))
}

/// **H285:** jedno volanie ethtool (SIOCETHTOOL) so štruktúrou zo slov u32 (`buf[0]` = príkaz).
fn ethtool_slova(meno: &str, buf: &mut [u32]) -> io::Result<()> {
    if meno.is_empty() || meno.len() >= 16 || meno.contains('\0') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "neplatné meno rozhrania"));
    }
    // SAFETY: obyčajné volanie jadra s konštantami; výsledok sa kontroluje.
    let fd = unsafe { socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut ifr = [0u8; IFREQ];
    ifr[..meno.len()].copy_from_slice(meno.as_bytes());
    let ukazovatel = buf.as_mut_ptr() as usize;
    ifr[16..16 + size_of::<usize>()].copy_from_slice(&ukazovatel.to_ne_bytes());
    // SAFETY: ifr obsahuje meno a ukazovateľ na buf (celá štruktúra príkazu); obe žijú počas volania.
    let r = unsafe { ioctl(fd, SIOCETHTOOL, ifr.as_mut_ptr()) };
    let chyba = io::Error::last_os_error();
    // SAFETY: fd je náš otvorený deskriptor, zatvára sa raz.
    unsafe { close(fd) };
    if r < 0 { Err(chyba) } else { Ok(()) }
}

/// **H285:** úplný stav úsporného režimu Ethernetu (EEE) – aj režimy druhej strany kábla a časovač LPI.
/// `Ok(None)`, ak ho ovládač nepozná (EOPNOTSUPP – napr. stmmac s MAC bez EEE pod phylink) alebo čip nemá režimy EEE.
pub fn eee_podrobne(meno: &str) -> io::Result<Option<crate::siet_teplo::StavEee>> {
    // struct ethtool_eee: 10 slov (cmd, supported, advertised, lp_advertised, eee_active, eee_enabled,
    // tx_lpi_enabled, tx_lpi_timer, reserved[2])
    let mut eee = [0u32; 10];
    eee[0] = ETHTOOL_GEEE;
    match ethtool_slova(meno, &mut eee) {
        Err(e) if e.raw_os_error() == Some(95) => Ok(None),
        Err(e) => Err(e),
        Ok(()) if eee[1] == 0 => Ok(None),
        Ok(()) => Ok(crate::siet_teplo::StavEee::zo_slov(&eee)),
    }
}

/// **H285:** časovač vstupu vysielača do LPI (µs) – ostatné nastavenia EEE ostávajú (najprv GEEE, potom SEEE).
/// Jadro 6.18 pri zmene len časovača linku softvérovo vypne a zapne (`phy_ethtool_set_eee_noneg`), nové dohodnutie
/// rýchlosti nie je. Vráti `Ok(false)`, ak EEE nie je aktívne alebo časovač už má túto hodnotu.
pub fn nastav_lpi_casovac(meno: &str, us: u32) -> io::Result<bool> {
    let mut eee = [0u32; 10];
    eee[0] = ETHTOOL_GEEE;
    ethtool_slova(meno, &mut eee)?;
    if eee[4] == 0 || eee[5] == 0 || eee[7] == us {
        return Ok(false);
    }
    eee[0] = ETHTOOL_SEEE;
    eee[7] = us;
    ethtool_slova(meno, &mut eee)?;
    Ok(true)
}

/// **H285:** zlučovanie prerušení (`ethtool -c`): príjem µs a rámce, odosielanie µs a rámce. Len čítanie.
pub fn zlucovanie(meno: &str) -> io::Result<Option<crate::siet_teplo::Zlucovanie>> {
    const ETHTOOL_GCOALESCE: u32 = 0x0e;
    // struct ethtool_coalesce: 23 slov – cmd, rx_coalesce_usecs, rx_max_coalesced_frames, … tx_coalesce_usecs (5),
    // tx_max_coalesced_frames (6) …
    let mut c = [0u32; 23];
    c[0] = ETHTOOL_GCOALESCE;
    match ethtool_slova(meno, &mut c) {
        Err(e) if e.raw_os_error() == Some(95) => Ok(None),
        Err(e) => Err(e),
        Ok(()) => Ok(Some(crate::siet_teplo::Zlucovanie {
            rx_us: c[1],
            rx_ramce: c[2],
            tx_us: c[5],
            tx_ramce: c[6],
        })),
    }
}

/// Udalosti jadra (R113): pripojené a odpojené zariadenia (uevent) a zmeny sieťových rozhraní (kábel).
/// KLÍČ na ne čaká v spánku – nemusí sa sám prebúdzať a prehľadávať `/sys`.
pub struct Udalosti {
    fds: Vec<c_int>,
}

impl Udalosti {
    pub fn otvor() -> io::Result<Udalosti> {
        let mut u = Udalosti { fds: Vec::new() };
        for (protokol, skupiny) in [(NETLINK_KOBJECT_UEVENT, UEVENT_JADRA), (NETLINK_ROUTE, RTMGRP_LINK)] {
            // SAFETY: obyčajné volanie jadra s konštantami; výsledok sa kontroluje.
            let fd =
                unsafe { socket(AF_NETLINK as c_int, SOCK_RAW | SOCK_CLOEXEC | SOCK_NONBLOCK, protokol) };
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            u.fds.push(fd);
            // struct sockaddr_nl: rodina, výplň, pid (0 = pridelí jadro), skupiny
            let mut adresa = [0u8; 12];
            adresa[..2].copy_from_slice(&AF_NETLINK.to_ne_bytes());
            adresa[8..12].copy_from_slice(&skupiny.to_ne_bytes());
            // SAFETY: adresa je platná struct sockaddr_nl (12 B), žije počas volania.
            if unsafe { bind(fd, adresa.as_ptr() as *const c_void, 12) } < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(u)
    }

    /// **H236:** dávka udalostí jadra dobehne (najviac `najviac`, koniec po `krok_ms` bez udalosti) – vráti, či v nej
    /// bola zmena výstupu obrazu ([`je_hotplug_drm`]). Skúška 12. 12. na 02 X96 Max Plus [F]: odpojenie HDMI Domov
    /// dostal (08:00:46), pripojenie televízora už nie – udalosti počas utíchania dávky sa predtým zahodili aj
    /// s `HOTPLUG=1` (pri pripojení ich jadro pošle niekoľko za sebou).
    pub fn dobehni(&self, krok_ms: u64, najviac: std::time::Duration) -> bool {
        dobehni_davku(
            || {
                let (bola, _, d) = self.cakaj_so_vstupmi(krok_ms, &mut [], &[]);
                (bola, d.hdmi)
            },
            najviac,
        )
    }

    /// Čaká na udalosti jadra aj na vstupné zariadenia (`/dev/input/event*` – klávesnica, myš, diaľkový
    /// ovládač; R158 – prebudenie obrazu); všetko sa vyberie. `ine` sa len sledujú (napr. CEC) – čítanie je na
    /// volajúcom. Vráti (udalosť jadra, iný popisovač pripravený, dávka vstupu – činnosť človeka, počet stlačení
    /// R185, klávesy `KEY_*` (A8, H35), čakanie v jadre H27, H70 zlúčené stlačenia prijímača IR).
    pub fn cakaj_so_vstupmi(
        &self,
        ms: u64,
        vstupy: &mut [VstupneZariadenie],
        ine: &[c_int],
    ) -> (bool, bool, DavkaVstupu) {
        let mut p: Vec<PollFd> = self
            .fds
            .iter()
            .copied()
            .chain(vstupy.iter().map(|v| v.fd))
            .chain(ine.iter().copied())
            .map(|fd| PollFd { fd, udalosti: POLLIN, vratene: 0 })
            .collect();
        let ms = ms.min(i32::MAX as u64) as c_int;
        // SAFETY: p je platné pole struct pollfd s dĺžkou p.len(), žije počas volania.
        let n = unsafe { poll(p.as_mut_ptr(), p.len() as c_ulong, ms) };
        if n <= 0 {
            return (false, false, DavkaVstupu::default());
        }
        let ine_pripravene = p[self.fds.len() + vstupy.len()..].iter().any(|x| x.vratene != 0);
        let mut buf = [0u8; 8192];
        let mut bolo = false;
        let mut hdmi = false;
        for fd in &self.fds {
            loop {
                // SAFETY: buf je platná vyrovnávacia pamäť; MSG_DONTWAIT – nečaká sa.
                let n = unsafe { recv(*fd, buf.as_mut_ptr() as *mut c_void, buf.len(), MSG_DONTWAIT) };
                if n <= 0 {
                    break;
                }
                bolo = true;
                // H225: zmena výstupu obrazu (len text uevent – správy rtnetlink ju neobsahujú)
                hdmi |= je_hotplug_drm(&buf[..(n as usize).min(buf.len())]);
            }
        }
        let mut d = DavkaVstupu { hdmi, ..DavkaVstupu::default() };
        // čas udalostí vstupu je CLOCK_REALTIME (predvolený v evdev)
        let teraz = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        for (i, v) in vstupy.iter_mut().enumerate() {
            if p[self.fds.len() + i].vratene == 0 {
                continue;
            }
            loop {
                // SAFETY: buf je platná vyrovnávacia pamäť; zariadenie je otvorené bez čakania (O_NONBLOCK).
                let n = unsafe { read(v.fd, buf.as_mut_ptr() as *mut c_void, buf.len()) };
                if n <= 0 {
                    break;
                }
                match v.ir.as_mut() {
                    Some(ir) => d.pridaj_ir(&buf[..n as usize], teraz, ir),
                    None => d.pridaj(&buf[..n as usize], teraz),
                }
            }
        }
        (bolo, ine_pripravene, d)
    }
}

/// H70: vstupné zariadenie pre [`Udalosti::cakaj_so_vstupmi`] – popisovač a pri prijímači IR (rc-core, napr.
/// meson-ir na X96) jeho stav medzi dávkami ([`StavIr`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VstupneZariadenie {
    pub fd: c_int,
    pub ir: Option<StavIr>,
}

/// H70: stav prijímača IR (rc-core) medzi dávkami udalostí.
///
/// Jadro (rc-core, `ir_do_keydown`) pri protokole NEC – ovládač X96, mapa `rc-x96max` – nové stlačenie toho istého
/// tlačidla, kým kláves ešte drží (do 125 ms časového limitu prijímača + 110 ms opakovania NEC po poslednom kóde),
/// **nepošle ako stlačenie**: NEC nemá prepínací bit, takže rýchle druhé stlačenie vyzerá ako držanie – príde len
/// kód ovládača (`EV_MSC`/`MSC_SCAN`) bez `EV_KEY`. Pri držaní prichádzajú kódy opakovania každých ~108 ms; kód po
/// medzere dlhšej ako [`MEDZERA_NOVEHO_STLACENIA_US`] bez nového `EV_KEY` je preto nové stlačenie, ktoré jadro
/// zlúčilo – KLÍČ ho pošle ako stlačenie (postreh vlastníka 7. 12. na 02: „občas musím dvakrát kliknúť“).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StavIr {
    /// kláves stlačený a ešte nepustený (kód po preklade – [`kod_ir`])
    drzany: Option<u16>,
    /// čas (µs od 1970) posledného kódu ovládača
    posledny_kod_us: Option<u64>,
    /// kód ovládača po dlhej medzere v rozpracovanom ráme (do `EV_SYN`) – ak v ňom nepríde `EV_KEY` 1, je to zlúčené
    /// stlačenie
    kandidat: bool,
}

/// H70: medzera medzi kódmi ovládača NEC (µs), nad ktorou je kód nové stlačenie, nie držanie: kódy opakovania
/// prichádzajú každých 108 ms (prvý ~52 ms po ráme), 160 ms je s rezervou nad nimi a pod hranicou zlúčenia jadrom
/// (235 ms + 67,5 ms rámu).
pub const MEDZERA_NOVEHO_STLACENIA_US: u64 = 160_000;

/// H70: kód klávesu z prijímača IR pre Domov – tlačidlo s domčekom ovládača X96 posiela `KEY_HOME` (102, mapa
/// jadra `rc-x96max` 0x111), ktorý je na klávesnici „prvá položka“ (H41); z ovládača IR je to Domov (`KEY_HOMEPAGE`).
pub fn kod_ir(kod: u16) -> u16 {
    if kod == 102 { 172 } else { kod }
}

/// Čas udalosti vstupu v µs od 1970 (polia `struct input_event`: sekundy, mikrosekundy).
fn cas_udalosti_us(u: &[u8]) -> Option<u64> {
    let n = size_of::<usize>();
    let cislo = |b: &[u8]| -> Option<u64> {
        let mut x = [0u8; 8];
        if cfg!(target_endian = "little") {
            x[..n].copy_from_slice(b.get(..n)?);
            Some(u64::from_le_bytes(x))
        } else {
            x[8 - n..].copy_from_slice(b.get(..n)?);
            Some(u64::from_be_bytes(x))
        }
    };
    Some(cislo(u)?.saturating_mul(1_000_000).saturating_add(cislo(u.get(n..)?)?))
}

/// Rozbor udalostí vstupných zariadení (`struct input_event`) z jedného prebudenia.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DavkaVstupu {
    /// stlačenie, pohyb alebo iná činnosť (nie len `EV_SYN`)
    pub cinnost: bool,
    /// R185: počet stlačení (opakovanie pri držaní sa nepočíta)
    pub stlacene: u32,
    /// A8: klávesy `KEY_*` – (kód, `true` = opakovanie pri podržaní, H35, **H420:** stav modifikátorov pred
    /// stlačením – `orchidea_lokalizacia::klavesnica::Modifikatory`); najviac 32
    pub klavesy: Vec<(u16, bool, u8)>,
    /// H27: najdlhšie čakanie stlačenia v jadre (ms)
    pub cakanie: Option<u64>,
    /// H70: stlačenia z prijímača IR, ktoré jadro zlúčilo s držaním (sú aj v `klavesy` ako stlačenia) – volajúci
    /// po nich chvíľu nepustí opakovanie pri držaní toho klávesu (inak by bol krok dvakrát)
    pub zlucene: Vec<u16>,
    /// **H225:** udalosť jadra – zmena výstupu obrazu (DRM `HOTPLUG=1`: kábel HDMI, iný televízor) – [`je_hotplug_drm`]
    pub hdmi: bool,
}

/// **H225:** správa uevent (polia oddelené nulou: `change@/devices/…/drm/card0`, `ACTION=change`, `SUBSYSTEM=drm`,
/// `HOTPLUG=1` …) je zmena výstupu obrazu – jadro ju posiela pri zmene stavu konektora (`drm_kms_helper_hotplug_event`,
/// drivers/gpu/drm/drm_probe_helper.c), aj pri inom EDID (epoch konektora).
pub fn je_hotplug_drm(sprava: &[u8]) -> bool {
    let mut drm = false;
    let mut hotplug = false;
    for pole in sprava.split(|&b| b == 0) {
        drm |= pole == b"SUBSYSTEM=drm";
        hotplug |= pole == b"HOTPLUG=1";
    }
    drm && hotplug
}

/// **H236:** dávka udalostí dobehne – `cakaj` vráti (prišla udalosť, bola v nej zmena výstupu obrazu); koniec po
/// prvom čakaní bez udalosti alebo po `najviac`. Vráti, či v dávke bola zmena výstupu obrazu (nezahodí sa).
pub fn dobehni_davku(mut cakaj: impl FnMut() -> (bool, bool), najviac: std::time::Duration) -> bool {
    let zaciatok = std::time::Instant::now();
    let mut hdmi = false;
    while zaciatok.elapsed() < najviac {
        let (bola, h) = cakaj();
        hdmi |= h;
        if !bola {
            break;
        }
    }
    hdmi
}

impl DavkaVstupu {
    /// Pridá prečítané udalosti (`struct input_event`: čas – 16 B na 64-bitovom, 8 B na 32-bitovom jadre, typ, kód,
    /// hodnota); `teraz` = čas prečítania od 1. 1. 1970.
    pub fn pridaj(&mut self, udalosti: &[u8], teraz: std::time::Duration) {
        self.pridaj_zo(udalosti, teraz, None);
    }

    /// H70: ako [`Self::pridaj`] pre prijímač IR – domček = Domov ([`kod_ir`]) a zlúčené stlačenia ([`StavIr`]).
    pub fn pridaj_ir(&mut self, udalosti: &[u8], teraz: std::time::Duration, ir: &mut StavIr) {
        self.pridaj_zo(udalosti, teraz, Some(ir));
    }

    fn pridaj_zo(&mut self, udalosti: &[u8], teraz: std::time::Duration, mut ir: Option<&mut StavIr>) {
        let dlzka = 2 * size_of::<usize>() + 8;
        for u in udalosti.chunks_exact(dlzka) {
            let typ = u16::from_ne_bytes([u[dlzka - 8], u[dlzka - 7]]);
            let kod = u16::from_ne_bytes([u[dlzka - 6], u[dlzka - 5]]);
            // EV_SYN (0) len oddeľuje dávky; EV_KEY, EV_REL, EV_ABS, EV_MSC (ovládač) sú činnosť
            if typ != 0 {
                self.cinnost = true;
            }
            if let Some(s) = ir.as_deref_mut() {
                match (typ, kod) {
                    // EV_MSC / MSC_SCAN: kód ovládača (nové stlačenie, opakovanie pri držaní alebo zlúčené stlačenie)
                    (4, 4) => {
                        let t = cas_udalosti_us(u).unwrap_or(0);
                        s.kandidat = s.drzany.is_some()
                            && s.posledny_kod_us
                                .is_some_and(|p| t.saturating_sub(p) > MEDZERA_NOVEHO_STLACENIA_US);
                        s.posledny_kod_us = Some(t);
                    }
                    // EV_SYN / SYN_REPORT: koniec rámu – kód po dlhej medzere bez nového EV_KEY = zlúčené stlačenie
                    (0, 0) => {
                        if std::mem::take(&mut s.kandidat)
                            && let Some(k) = s.drzany
                        {
                            // H73: hlasitosť ani zlúčená sa do R185 nepočíta (ako pri EV_KEY nižšie)
                            if !matches!(k, 113..=115) {
                                self.stlacene += 1;
                            }
                            if self.klavesy.len() < 32 {
                                self.klavesy.push((
                                    k,
                                    false,
                                    MODIFIKATORY.load(std::sync::atomic::Ordering::Relaxed),
                                ));
                            }
                            self.zlucene.push(k);
                        }
                    }
                    _ => {}
                }
            }
            if typ != 1 {
                continue;
            }
            // EV_KEY: hodnota 1 = stlačenie, 0 = pustenie, 2 = opakovanie pri držaní (autorepeat jadra, H35)
            let kod = if ir.is_some() { kod_ir(kod) } else { kod };
            let hodnota = i32::from_ne_bytes([u[dlzka - 4], u[dlzka - 3], u[dlzka - 2], u[dlzka - 1]]);
            if let Some(s) = ir.as_deref_mut() {
                match hodnota {
                    1 => {
                        s.drzany = Some(kod);
                        s.kandidat = false;
                    }
                    0 => {
                        if s.drzany == Some(kod) {
                            s.drzany = None;
                        }
                        s.kandidat = false;
                    }
                    _ => {}
                }
            }
            // H420: stav modifikátorov (Shift, Ctrl, Alt, AltGr, Caps Lock) cez všetky dávky – ide so stlačením
            let pred = modifikatory_klavesnice(kod, hodnota);
            // H73: pustené +, − alebo stlmiť – koniec podržania hlasitosti na zbernici CEC
            if hodnota == 0 && matches!(kod, 113..=115) {
                PUSTENA_HLASITOST.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            match hodnota {
                1 => {
                    // H73: +, − a stlmiť sa do R185 (5× tlačidlo do 4 s = reštart linky HDMI) nepočítajú – rýchle
                    // stíšenie piatimi stlačeniami nesmie na 1,5 s zhasnúť obraz
                    if !matches!(kod, 113..=115) {
                        self.stlacene += 1;
                    }
                    if self.klavesy.len() < 32 {
                        self.klavesy.push((kod, false, pred));
                    }
                    if let Some(ms) = cakanie_udalosti(u, teraz) {
                        self.cakanie = Some(self.cakanie.map_or(ms, |c| c.max(ms)));
                    }
                }
                2 if self.klavesy.len() < 32 => self.klavesy.push((kod, true, pred)),
                // H35: kláves pustený v tej istej dávke – jeho čakajúce opakovania už neplatia (zoznam by po
                // pustení ešte bežal)
                0 => self.klavesy.retain(|&(k, opakovanie, _)| !(opakovanie && k == kod)),
                _ => {}
            }
        }
    }
}

/// H73: od posledného [`vezmi_pustenie_hlasitosti`] bol pustený kláves hlasitosti (`KEY_MUTE` 113,
/// `KEY_VOLUMEDOWN` 114, `KEY_VOLUMEUP` 115).
static PUSTENA_HLASITOST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// H73: bol od posledného volania pustený kláves hlasitosti? (podržané + / − → `<User Control Released>`)
pub fn vezmi_pustenie_hlasitosti() -> bool {
    PUSTENA_HLASITOST.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// **H420:** stav modifikátorov klávesnice (Shift, Ctrl, Alt, AltGr) a Caps Lock cez všetky dávky a zariadenia
/// (`orchidea_lokalizacia::klavesnica::Modifikatory`). Ide Domovu s každým stlačením (`KLAVES <kód> <stav>`) –
/// Domov podľa neho a podľa zvoleného rozloženia (SK, CZ, EN) preloží kláves na znak. Predtým (A, 6. 12.) KLÍČ
/// pred každým znakom zopakoval Shift; pustenie Domov nepoznal, AltGr ani mŕtve klávesy nešli.
static MODIFIKATORY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// **H420:** zmena stavu modifikátorov udalosťou `EV_KEY`; vráti stav **pred** ňou (ten ide so stlačením).
fn modifikatory_klavesnice(kod: u16, hodnota: i32) -> u8 {
    use orchidea_lokalizacia::klavesnica::Modifikatory;
    use std::sync::atomic::Ordering::Relaxed;
    let mut pred = 0;
    let _ = MODIFIKATORY.fetch_update(Relaxed, Relaxed, |m| {
        pred = m;
        let mut n = Modifikatory(m);
        n.udalost(kod, hodnota);
        Some(n.0)
    });
    pred
}

/// H27: ako dlho čakala udalosť vstupu (`struct input_event` – čas v sekundách a mikrosekundách veľkosti `usize`)
/// v jadre do času `teraz` (od 1. 1. 1970), v ms; `None`, ak je čas z budúcnosti alebo starší ako minúta (posun
/// hodín pri nastavení času).
pub fn cakanie_udalosti(u: &[u8], teraz: std::time::Duration) -> Option<u64> {
    let n = size_of::<usize>();
    let cislo = |b: &[u8]| -> Option<u64> {
        let mut x = [0u8; 8];
        if cfg!(target_endian = "little") {
            x[..n].copy_from_slice(b.get(..n)?);
            Some(u64::from_le_bytes(x))
        } else {
            x[8 - n..].copy_from_slice(b.get(..n)?);
            Some(u64::from_be_bytes(x))
        }
    };
    let (s, us) = (cislo(u)?, cislo(u.get(n..)?)?);
    let cas = std::time::Duration::from_secs(s).checked_add(std::time::Duration::from_micros(us))?;
    let d = teraz.checked_sub(cas)?;
    (d <= std::time::Duration::from_secs(60)).then_some(d.as_millis() as u64)
}

impl Drop for Udalosti {
    fn drop(&mut self) {
        for &fd in &self.fds {
            // SAFETY: fd sú naše otvorené deskriptory, každý sa zatvára raz.
            unsafe { close(fd) };
        }
    }
}

/// Volanie ioctl s jednou štruktúrou (DRM/KMS – vlastný ovládač obrazovky, R158).
///
/// `T` musí byť štruktúra `#[repr(C)]` presne podľa hlavičky jadra (veľkosť je zakódovaná v `poziadavka`)
/// a polia s ukazovateľmi (`*_ptr`) musia ukazovať na pamäť, ktorá žije počas volania. Jadro môže volanie
/// prerušiť signálom alebo požiadať o opakovanie – opakuje sa ako v knižnici libdrm.
pub fn ioctl_struct<T: Copy>(fd: c_int, poziadavka: c_ulong, s: &mut T) -> io::Result<()> {
    loop {
        // SAFETY: s je platná štruktúra s veľkosťou z požiadavky; ukazovatele v nej zaručuje volajúci.
        if unsafe { ioctl(fd, poziadavka, s as *mut T as *mut c_void) } >= 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if !matches!(e.raw_os_error(), Some(4) | Some(11)) {
            return Err(e);
        }
    }
}

/// Adresa poľa pre polia `*_ptr` v štruktúrach jadra.
pub fn adresa<T>(pole: &mut [T]) -> u64 {
    pole.as_mut_ptr() as usize as u64
}

/// Pamäť zariadenia namapovaná do procesu (obrazový buffer KMS) – uvoľní sa pri zániku.
pub struct Mapa {
    ptr: *mut u8,
    dlzka: usize,
}

// SAFETY: mapa patrí jednému vlastníkovi; prístup len cez &mut self.
unsafe impl Send for Mapa {}

impl Mapa {
    /// Namapuje `dlzka` bajtov zariadenia `fd` od posunu `posun` na čítanie aj zápis (zdieľane).
    pub fn otvor(fd: c_int, dlzka: usize, posun: u64) -> io::Result<Mapa> {
        // SAFETY: jadro vráti novú oblasť alebo MAP_FAILED; dĺžka a posun sú od ovládača.
        let p = unsafe { mmap(std::ptr::null_mut(), dlzka, 3, 1, fd, posun as i64) };
        if p as isize == -1 || p.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Mapa { ptr: p as *mut u8, dlzka })
    }

    pub fn bajty(&mut self) -> &mut [u8] {
        // SAFETY: oblasť je namapovaná s dĺžkou `dlzka` a žije, kým žije Mapa.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.dlzka) }
    }
}

impl Drop for Mapa {
    fn drop(&mut self) {
        // SAFETY: odmapuje sa presne oblasť, ktorú vrátil mmap, raz.
        unsafe { munmap(self.ptr as *mut c_void, self.dlzka) };
    }
}

/// **H127:** pamäť zariadenia namapovaná **len na čítanie** (snímka dekodéra cez dmabuf exportovaný `O_RDONLY` –
/// vzorka obrazu na začiatku filmu, `zaciatok_obrazu`) – uvoľní sa pri zániku. Zápis do nej sa nedá ani omylom
/// (`PROT_READ`, prístup len cez `&[u8]`).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub struct MapaCitania {
    ptr: *const u8,
    dlzka: usize,
}

#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
impl MapaCitania {
    /// Namapuje `dlzka` bajtov zariadenia `fd` od posunu `posun` (násobok stránky) len na čítanie (zdieľane).
    pub fn otvor(fd: c_int, dlzka: usize, posun: u64) -> io::Result<MapaCitania> {
        if dlzka == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "mapa dĺžky 0"));
        }
        // SAFETY: jadro vráti novú oblasť alebo MAP_FAILED; PROT_READ (1), MAP_SHARED (1).
        let p = unsafe { mmap(std::ptr::null_mut(), dlzka, 1, 1, fd, posun as i64) };
        if p as isize == -1 || p.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(MapaCitania { ptr: p as *const u8, dlzka })
    }

    pub fn bajty(&self) -> &[u8] {
        // SAFETY: oblasť je namapovaná na čítanie s dĺžkou `dlzka` a žije, kým žije MapaCitania.
        unsafe { std::slice::from_raw_parts(self.ptr, self.dlzka) }
    }
}

/// **H127:** dĺžka súboru alebo buffra za deskriptorom (`lseek` na koniec – dmabuf vráti veľkosť buffra, jadro Linux
/// `dma_buf_llseek`); pred mapovaním, aby sa nečítalo za koncom (SIGBUS).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn dlzka_za_deskriptorom(fd: c_int) -> io::Result<u64> {
    // SAFETY: lseek len číta stav deskriptora (SEEK_END = 2, posun 0); chyba = -1.
    let n = unsafe { lseek(fd, 0, 2) };
    if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n as u64) }
}

impl Drop for MapaCitania {
    fn drop(&mut self) {
        // SAFETY: odmapuje sa presne oblasť, ktorú vrátil mmap, raz.
        unsafe { munmap(self.ptr as *mut c_void, self.dlzka) };
    }
}

/// Číslo volania perf_event_open (R162 – merač pamäte).
#[cfg(target_arch = "aarch64")]
const PERF_EVENT_OPEN: std::ffi::c_long = 241;
#[cfg(target_arch = "arm")]
const PERF_EVENT_OPEN: std::ffi::c_long = 364;
#[cfg(not(any(target_arch = "aarch64", target_arch = "arm")))]
const PERF_EVENT_OPEN: std::ffi::c_long = 298;

/// Otvorí počítadlo jadra (perf) typu `typ` s udalosťou `config` a filtrom `config1` na procesore `cpu`
/// (počítadlá radiča pamäte sú „uncore“ – jedno pre celý čip). Vráti deskriptor; čítanie dá 8 bajtov.
pub fn perf_pocitadlo(typ: u32, config: u64, config1: u64, cpu: i32) -> io::Result<std::fs::File> {
    use std::os::fd::FromRawFd;
    // struct perf_event_attr vo verzii 1 (72 bajtov): typ, veľkosť, config, …, config1 (posun 56), config2
    let mut attr = [0u8; 72];
    attr[0..4].copy_from_slice(&typ.to_ne_bytes());
    attr[4..8].copy_from_slice(&72u32.to_ne_bytes());
    attr[8..16].copy_from_slice(&config.to_ne_bytes());
    attr[56..64].copy_from_slice(&config1.to_ne_bytes());
    // SAFETY: attr je platná štruktúra s uvedenou veľkosťou; pid −1 = celý systém, bez skupiny, bez príznakov.
    let fd = unsafe {
        syscall(PERF_EVENT_OPEN, attr.as_mut_ptr(), -1 as c_int, cpu as c_int, -1 as c_int, 8 as c_ulong)
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: jadro vrátilo nový deskriptor, ktorý odteraz vlastní File (O_CLOEXEC = príznak 8).
    Ok(unsafe { std::fs::File::from_raw_fd(fd as c_int) })
}

/// R169: väčšia tolerancia časovačov procesu (jadro môže budenia zlúčiť s inými) – menej prebudení čipu.
/// Dedia ju nové vlákna aj procesy: prehrávač videa spustený z KLÍČA si musí nastaviť späť 50 µs.
pub fn tolerancia_casovacov(ns: u64) {
    // SAFETY: PR_SET_TIMERSLACK (29) s číselným argumentom; výsledok netreba.
    unsafe { prctl(29, ns as c_ulong) };
}

/// **H308:** meno procesu v jadre (`comm`, najviac 15 bajtov) – `ps`, `top` a záznamník pádov ukážu napr. `hyfa`
/// namiesto `exe` (proces spustený cez `/proc/self/exe`).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn nastav_meno_procesu(meno: &str) {
    let mut b = [0u8; 16];
    let n = meno.len().min(15);
    b[..n].copy_from_slice(&meno.as_bytes()[..n]);
    // SAFETY: PR_SET_NAME (15) s ukazovateľom na pole 16 bajtov ukončené nulou; pole žije počas volania.
    unsafe { prctl(15, b.as_ptr() as c_ulong) };
}

/// Ako [`ioctl_struct`], ale „skús znova“ (EAGAIN) vráti volajúcemu – pre neblokujúce zariadenia (V4L2: ešte
/// nie je hotový buffer). Opakuje sa len prerušenie signálom.
pub fn ioctl_raz<T: Copy>(fd: c_int, poziadavka: c_ulong, s: &mut T) -> io::Result<()> {
    loop {
        // SAFETY: ako pri ioctl_struct – štruktúra s veľkosťou z požiadavky, ukazovatele zaručuje volajúci.
        if unsafe { ioctl(fd, poziadavka, s as *mut T as *mut c_void) } >= 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if e.raw_os_error() != Some(4) {
            return Err(e);
        }
    }
}

/// `SOL_IP` a `IP_PKTINFO` (ip(7)) – H101: len objavenie v Nastaveniach Domova (64-bitové dosky).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const SOL_IP: c_int = 0;
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const IP_PKTINFO: c_int = 8;

/// **H101 (nález kontroly 9):** riadiaca správa `IP_PKTINFO` (`struct cmsghdr` + `struct in_pktinfo`) s adresou
/// odosielateľa `zdroj` (`ipi_spec_dst`, rozhranie 0) – dĺžky ako `CMSG_LEN` a `CMSG_SPACE` (zarovnanie na `size_t`).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
fn riadenie_pktinfo(zdroj: std::net::Ipv4Addr) -> ([u64; 4], usize) {
    let w = std::mem::size_of::<usize>();
    let hlavicka = (w + 8).div_ceil(w) * w;
    let dlzka = hlavicka + 12;
    let miesto = hlavicka + 12usize.div_ceil(w) * w;
    let mut b = [0u8; 32];
    b[..w].copy_from_slice(&dlzka.to_ne_bytes()[..w]);
    b[w..w + 4].copy_from_slice(&SOL_IP.to_ne_bytes());
    b[w + 4..w + 8].copy_from_slice(&IP_PKTINFO.to_ne_bytes());
    // in_pktinfo: ipi_ifindex 0, ipi_spec_dst = zdroj (sieťové poradie), ipi_addr 0
    b[hlavicka + 4..hlavicka + 8].copy_from_slice(&zdroj.octets());
    let mut z = [0u64; 4];
    for (i, k) in b.chunks_exact(8).enumerate() {
        z[i] = u64::from_ne_bytes(k.try_into().unwrap_or_default());
    }
    (z, miesto)
}

/// **H101 (nález kontroly 9):** datagram UDP zo zásuvky `u` (z jej portu) na `komu` s adresou odosielateľa `zdroj`
/// (`IP_PKTINFO`, ip(7): `ipi_spec_dst` – adresa odosielateľa pri hľadaní cesty). Objavenie tak odpovedá z portu, na
/// ktorý prišla otázka (Windows Firewall pustí odpoveď na otázku na konkrétnu adresu len z adresy a portu, kam
/// otázka išla), a z adresy, ktorú ukazuje TV (H92), hoci zásuvka prijíma na všetkých adresách (vysielanie).
/// Len objavenie v Nastaveniach Domova (64-bitové dosky).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn posli_z_adresy(
    u: &std::net::UdpSocket,
    data: &[u8],
    komu: std::net::SocketAddrV4,
    zdroj: std::net::Ipv4Addr,
) -> io::Result<usize> {
    use std::os::fd::AsRawFd;
    // struct sockaddr_in: rodina (poradie stroja), port a adresa (sieťové poradie), 8 B nuly
    let mut adresa = [0u8; 16];
    adresa[..2].copy_from_slice(&(AF_INET as u16).to_ne_bytes());
    adresa[2..4].copy_from_slice(&komu.port().to_be_bytes());
    adresa[4..8].copy_from_slice(&komu.ip().octets());
    let iov = Iovec { zaciatok: data.as_ptr() as *const c_void, dlzka: data.len() };
    let (riadenie, dlzka_riadenia) = riadenie_pktinfo(zdroj);
    let sprava = Msghdr {
        meno: adresa.as_ptr() as *const c_void,
        dlzka_mena: 16,
        iov: &iov,
        pocet_iov: 1,
        riadenie: riadenie.as_ptr() as *const c_void,
        dlzka_riadenia,
        priznaky: 0,
    };
    // SAFETY: sprava, adresa, iov, údaje a riadiaca správa sú platné a žijú počas volania; jadro z nich len číta.
    let n = unsafe { sendmsg(u.as_raw_fd(), &sprava, 0) };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(n as usize)
}

/// R268 (A9): zásuvka bude posielať a prijímať len cez rozhranie `meno` – klient DHCP pred pridelením adresy
/// (správy na 255.255.255.255 musia ísť cez káblové rozhranie, nie inam).
pub fn viaz_na_rozhranie(fd: c_int, meno: &str) -> io::Result<()> {
    if meno.is_empty() || meno.len() >= 16 || meno.contains('\0') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "neplatné meno rozhrania"));
    }
    let mut m = [0u8; 16];
    m[..meno.len()].copy_from_slice(meno.as_bytes());
    // SAFETY: m je platné pole 16 B (IFNAMSIZ) s menom ukončeným nulou, žije počas volania.
    if unsafe { setsockopt(fd, SOL_SOCKET, SO_BINDTODEVICE, m.as_ptr() as *const c_void, 16) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// R268 (A9): zásuvka rtnetlink (NETLINK_ROUTE) ako súbor – zápis = požiadavka jadru, čítanie = odpoveď alebo
/// udalosť. `skupiny` = odber udalostí (1 = rozhrania – kábel pripojený/odpojený), 0 = len príkazy.
pub fn netlink_route(skupiny: u32) -> io::Result<std::fs::File> {
    use std::os::fd::FromRawFd;
    // SAFETY: obyčajné volanie jadra s konštantami; výsledok sa kontroluje.
    let fd = unsafe { socket(AF_NETLINK as c_int, SOCK_RAW | SOCK_CLOEXEC, NETLINK_ROUTE) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut adresa = [0u8; 12];
    adresa[..2].copy_from_slice(&AF_NETLINK.to_ne_bytes());
    adresa[8..12].copy_from_slice(&skupiny.to_ne_bytes());
    // SAFETY: adresa je platná struct sockaddr_nl (12 B), žije počas volania.
    if unsafe { bind(fd, adresa.as_ptr() as *const c_void, 12) } < 0 {
        let e = io::Error::last_os_error();
        // SAFETY: fd je náš otvorený deskriptor, zatvára sa raz.
        unsafe { close(fd) };
        return Err(e);
    }
    // SAFETY: fd je platný otvorený deskriptor, ktorý odteraz vlastní len File.
    Ok(unsafe { std::fs::File::from_raw_fd(fd) })
}

/// R268 (A9): čaká, kým bude niektorý deskriptor pripravený na čítanie; `ms` = `None` čaká bez limitu (spánok
/// bez budenia). Vráti príznak pre každý deskriptor (všetky `false` = vypršal čas alebo prerušenie signálom).
pub fn cakaj_na_citanie(fds: &[c_int], ms: Option<u64>) -> io::Result<Vec<bool>> {
    let mut p: Vec<PollFd> = fds.iter().map(|&fd| PollFd { fd, udalosti: POLLIN, vratene: 0 }).collect();
    let ms = ms.map_or(-1, |m| m.min(i32::MAX as u64) as c_int);
    // SAFETY: p je platné pole struct pollfd s dĺžkou p.len(), žije počas volania.
    let n = unsafe { poll(p.as_mut_ptr(), p.len() as c_ulong, ms) };
    if n < 0 {
        let e = io::Error::last_os_error();
        return if e.raw_os_error() == Some(4) { Ok(vec![false; fds.len()]) } else { Err(e) };
    }
    Ok(p.iter().map(|x| x.vratene != 0).collect())
}

/// R268 (A9): nastaví systémový čas (CLOCK_REALTIME) na `cas` od 1. 1. 1970. Volá sa priamo jadro
/// (`clock_settime`, na 32-bitovom ARM `clock_settime64`) – 64-bitové sekundy aj na 32-bitových doskách (rok 2038).
pub fn nastav_cas(cas: std::time::Duration) -> io::Result<()> {
    #[cfg(target_arch = "aarch64")]
    const CISLO: std::ffi::c_long = 112;
    #[cfg(target_arch = "arm")]
    const CISLO: std::ffi::c_long = 404;
    #[cfg(target_arch = "x86_64")]
    const CISLO: std::ffi::c_long = 227;
    #[cfg(not(any(target_arch = "aarch64", target_arch = "arm", target_arch = "x86_64")))]
    {
        let _ = cas;
        return Err(io::Error::new(io::ErrorKind::Unsupported, "nastavenie času nie je pre tento procesor"));
    }
    #[cfg(any(target_arch = "aarch64", target_arch = "arm", target_arch = "x86_64"))]
    {
        // struct __kernel_timespec: 64-bitové sekundy a nanosekundy na každom procesore
        let ts: [i64; 2] = [cas.as_secs() as i64, cas.subsec_nanos() as i64];
        // SAFETY: CLOCK_REALTIME (0) a ukazovateľ na platnú štruktúru 16 B, ktorá žije počas volania.
        if unsafe { syscall(CISLO, 0 as std::ffi::c_long, ts.as_ptr()) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Hybridný obraz (vlákno F, F3 – `hybrid.rs`): menné priestory, zníženie práv, vlastné /dev, zariadenia loop,
// signály a čakanie na procesy. Len doplnené funkcie – nič vyššie sa nemení.
// ---------------------------------------------------------------------------------------------------------------

unsafe extern "C" {
    fn unshare(priznaky: c_int) -> c_int;
    fn setgroups(pocet: usize, skupiny: *const u32) -> c_int;
    fn setresgid(r: u32, e: u32, s: u32) -> c_int;
    fn setresuid(r: u32, e: u32, s: u32) -> c_int;
    fn geteuid() -> u32;
    fn kill(pid: c_int, signal: c_int) -> c_int;
    fn mknod(cesta: *const c_char, rezim: u32, zariadenie: u64) -> c_int;
}

/// Nový menný priestor pripojení (mount), mien (UTS), IPC a procesov (PID) – `unshare(2)`.
pub const CLONE_NEWNS: c_int = 0x0002_0000;
pub const CLONE_NEWUTS: c_int = 0x0400_0000;
pub const CLONE_NEWIPC: c_int = 0x0800_0000;
pub const CLONE_NEWPID: c_int = 0x2000_0000;
/// Ďalšie príznaky `mount(2)`: pripojenie priečinka inde, rekurzívne, súkromné (bez šírenia do iných priestorov).
pub const MS_BIND: c_ulong = 4096;
pub const MS_REC: c_ulong = 16384;
pub const MS_PRIVATE: c_ulong = 1 << 18;
/// R418: presun pripojenia inam (`mount --move`) – relácia hybridu ním položí koreň hybridu na „/“ (ako switch_root).
pub const MS_MOVE: c_ulong = 8192;
/// Signály (rovnaké čísla na ARM, ARM64 aj x86-64).
pub const SIGKILL: c_int = 9;
pub const SIGTERM: c_int = 15;

/// Hybrid (F3): volajúci proces dostane nové menné priestory podľa `priznaky` (`CLONE_NEW*`). Pri `CLONE_NEWPID`
/// sa presunie až prvý nový potomok – ten bude v novom priestore procesom 1.
pub fn oddel_priestory(priznaky: c_int) -> io::Result<()> {
    // SAFETY: obyčajné volanie jadra s celým číslom.
    if unsafe { unshare(priznaky) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Hybrid (F3): pripojí súborový systém s voľbami a ľubovoľnými príznakmi; `zdroj` môže byť prázdny (zmena šírenia).
pub fn pripoj_volby(
    zdroj: &str,
    ciel: &str,
    typ: &str,
    priznaky: c_ulong,
    volby: Option<&str>,
) -> io::Result<()> {
    let (z, c, t) = (cstr(zdroj)?, cstr(ciel)?, cstr(typ)?);
    let v = volby.map(cstr).transpose()?;
    let data = v.as_ref().map_or(std::ptr::null(), |v| v.as_ptr() as *const c_void);
    // SAFETY: všetky reťazce sú platné C reťazce žijúce počas volania; data je NULL alebo text ukončený nulou.
    let r = unsafe { mount(z.as_ptr(), c.as_ptr(), t.as_ptr(), priznaky, data) };
    if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Hybrid (F3): odpojí súborový systém; `lenivo` = MNT_DETACH (odpojí hneď, uvoľní, až ho nikto nepoužíva).
pub fn odpoj_s(ciel: &str, lenivo: bool) -> io::Result<()> {
    const MNT_DETACH: c_int = 2;
    let c = cstr(ciel)?;
    // SAFETY: platný C reťazec žijúci počas volania; príznak je konštanta jadra.
    if unsafe { umount2(c.as_ptr(), if lenivo { MNT_DETACH } else { 0 }) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// **H78:** zapíše na nosič všetko, čo čaká v pamäti pre súborový systém otvoreného súboru `f` (`syncfs(2)`) –
/// plagáty držia oddiel karty počas obrazovky (`plagaty::DrzanaKarta`) a odpojenie bodu S3 vtedy nič nezapíše.
/// Plagáty sú len na 64-bitovom Linuxe – inde sa funkcia nepoužije.
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
pub fn zapis_suborovy_system(f: &std::fs::File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn syncfs(fd: c_int) -> c_int;
    }
    // SAFETY: platný popisovač otvoreného súboru, žije počas volania; len celé číslo.
    if unsafe { syncfs(f.as_raw_fd()) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Hybrid (F3): trvalé zníženie práv volajúceho procesu – doplnkové skupiny, skupina a používateľ (všetky tri
/// identity: skutočná, účinná, uložená), potom `no_new_privs` (ani program so setuid už práva nezíska).
pub fn zniz_prava(uid: u32, gid: u32, skupiny: &[u32]) -> io::Result<()> {
    const PR_SET_NO_NEW_PRIVS: c_int = 38;
    // SAFETY: ukazovateľ a dĺžka pochádzajú z platného rezu; ostatné sú celé čísla. Poradie: skupiny a gid, kým má
    // proces ešte práva roota, nakoniec uid.
    unsafe {
        if setgroups(skupiny.len(), skupiny.as_ptr()) != 0
            || setresgid(gid, gid, gid) != 0
            || setresuid(uid, uid, uid) != 0
        {
            return Err(io::Error::last_os_error());
        }
        if prctl(PR_SET_NO_NEW_PRIVS, 1 as c_ulong, 0 as c_ulong, 0 as c_ulong, 0 as c_ulong) != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Hybrid (F3): keď skončí rodič, jadro tomuto procesu pošle SIGKILL (pomocník nesmie prežiť správcu systému).
pub fn skonci_s_rodicom() -> io::Result<()> {
    const PR_SET_PDEATHSIG: c_int = 1;
    // SAFETY: prctl s celými číslami.
    if unsafe { prctl(PR_SET_PDEATHSIG, SIGKILL as c_ulong) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Účinný používateľ procesu (0 = root).
pub fn ucinny_pouzivatel() -> u32 {
    // SAFETY: geteuid nemá parametre a nezlyhá.
    unsafe { geteuid() }
}

/// Hybrid (F3): pošle signál procesu `pid` (pri `-1` všetkým procesom, ktorým smie – v novom priestore PID všetkým
/// okrem seba).
pub fn posli_signal(pid: i32, signal: c_int) -> io::Result<()> {
    // SAFETY: obyčajné volanie jadra s celými číslami.
    if unsafe { kill(pid, signal) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Hybrid (F3): počká na ukončenie ľubovoľného potomka (`blokovat = false` – len zistí). `Ok(Some((pid, stav)))` =
/// potomok skončil (surový stav `waitpid`), `Ok(None)` = žiadny ešte neskončil, chyba ECHILD (10) = žiadny potomok
/// už nie je.
pub fn cakaj_na_potomka(blokovat: bool) -> io::Result<Option<(i32, i32)>> {
    loop {
        let mut stav: c_int = 0;
        // SAFETY: stav je platná premenná; volby sú konštanty jadra.
        let pid = unsafe { waitpid(-1, &mut stav, if blokovat { 0 } else { WNOHANG }) };
        if pid > 0 {
            return Ok(Some((pid, stav)));
        }
        if pid == 0 {
            return Ok(None);
        }
        let e = io::Error::last_os_error();
        if e.raw_os_error() != Some(4) {
            return Err(e); // ECHILD alebo iná chyba; EINTR (4) – prerušené signálom, znova
        }
    }
}

/// Hybrid (F3): vytvorí súbor zariadenia (`rezim` = typ a práva, napr. `0o020660` znakové; `zariadenie` = `st_rdev`
/// zo zariadenia správcu systému – kódovanie dev_t knižnice C).
pub fn vytvor_zariadenie(cesta: &str, rezim: u32, zariadenie: u64) -> io::Result<()> {
    let c = cstr(cesta)?;
    // SAFETY: platný C reťazec žijúci počas volania; ostatné sú celé čísla.
    if unsafe { mknod(c.as_ptr(), rezim, zariadenie) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Hybrid (F3): ioctl s celým číslom ako argumentom; vráti výsledok volania (napr. číslo voľného zariadenia loop).
pub fn ioctl_cislo(fd: c_int, poziadavka: c_ulong, argument: c_ulong) -> io::Result<c_int> {
    loop {
        // SAFETY: argument sa odovzdáva hodnotou (nie ukazovateľ); deskriptor kontroluje jadro.
        let r = unsafe { ioctl(fd, poziadavka, argument) };
        if r >= 0 {
            return Ok(r);
        }
        let e = io::Error::last_os_error();
        if e.raw_os_error() != Some(4) {
            return Err(e);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Prehrávanie filmu (A6, A7 – `prehravac.rs`): monotónny čas, čakanie na viac zariadení naraz, deskriptory
// z ovládačov (dmabuf). Len doplnené funkcie – nič vyššie sa nemení.
// ---------------------------------------------------------------------------------------------------------------

/// A6: monotónny čas systému v ns (CLOCK_MONOTONIC) – ten istý čas, aký dávajú udalosti obnovenia DRM a časové
/// značky ALSA; `Instant` ho von nedá. Priamo jadro (64-bitové sekundy aj na 32-bitovom ARM – `clock_gettime64`).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn monotonny_ns() -> i64 {
    #[cfg(target_arch = "aarch64")]
    const CISLO: std::ffi::c_long = 113;
    #[cfg(target_arch = "arm")]
    const CISLO: std::ffi::c_long = 403;
    #[cfg(target_arch = "x86_64")]
    const CISLO: std::ffi::c_long = 228;
    #[cfg(not(any(target_arch = "aarch64", target_arch = "arm", target_arch = "x86_64")))]
    {
        return 0;
    }
    #[cfg(any(target_arch = "aarch64", target_arch = "arm", target_arch = "x86_64"))]
    {
        // struct __kernel_timespec: 64-bitové sekundy a nanosekundy
        let mut ts: [i64; 2] = [0, 0];
        // SAFETY: CLOCK_MONOTONIC (1) a ukazovateľ na platnú štruktúru 16 B, ktorá žije počas volania.
        if unsafe { syscall(CISLO, 1 as std::ffi::c_long, ts.as_mut_ptr()) } < 0 {
            return 0;
        }
        ts[0].saturating_mul(1_000_000_000).saturating_add(ts[1])
    }
}

/// A6: čaká na udalosti viacerých deskriptorov naraz – (deskriptor, udalosti POLLIN 1 | POLLPRI 2 | POLLOUT 4)
/// najviac `ms` milisekúnd; vráti, čo nastalo pri každom (všetky 0 = vypršal čas alebo prerušenie signálom).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn cakaj_na_viac(fds: &[(c_int, i16)], ms: u64) -> io::Result<Vec<i16>> {
    let mut p: Vec<PollFd> = fds.iter().map(|&(fd, udalosti)| PollFd { fd, udalosti, vratene: 0 }).collect();
    let ms = ms.min(i32::MAX as u64) as c_int;
    // SAFETY: p je platné pole struct pollfd s dĺžkou p.len(), žije počas volania.
    let n = unsafe { poll(p.as_mut_ptr(), p.len() as c_ulong, ms) };
    if n < 0 {
        let e = io::Error::last_os_error();
        return if e.raw_os_error() == Some(4) { Ok(vec![0; fds.len()]) } else { Err(e) };
    }
    Ok(p.iter().map(|x| x.vratene).collect())
}

/// Hybrid (R415): voľné miesto pre bežného používateľa na súborovom systéme s cestou `cesta` (bajty) – `statvfs(3)`.
/// Hybrid je len na 64-bitových krabičkách; na 32-bitových systémoch `Unsupported` ([`velkost_a_volne`]).
pub fn volne_bajty(cesta: &str) -> io::Result<u64> {
    velkost_a_volne(cesta).map(|(_, volne)| volne)
}

/// H63: veľkosť súborového systému s cestou `cesta` a voľné miesto pre bežného používateľa (bajty) – jedno volanie
/// `statvfs(3)`: (`f_frsize × f_blocks`, `f_frsize × f_bavail`). Na 64-bitových systémoch majú glibc aj musl prvých
/// päť polí `struct statvfs` po 8 B (f_bsize, f_frsize, f_blocks, f_bfree, f_bavail). Na 32-bitových systémoch
/// `Unsupported`.
pub fn velkost_a_volne(cesta: &str) -> io::Result<(u64, u64)> {
    #[cfg(target_pointer_width = "64")]
    {
        unsafe extern "C" {
            fn statvfs(cesta: *const c_char, vysledok: *mut u64) -> c_int;
        }
        let c = cstr(cesta)?;
        // struct statvfs má na 64-bitových systémoch 112 B (glibc) alebo menej – 32 slov stačí s rezervou
        let mut b = [0u64; 32];
        // SAFETY: platný C reťazec a vyrovnávacia pamäť väčšia ako struct statvfs, obe žijú počas volania.
        if unsafe { statvfs(c.as_ptr(), b.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((b[1].saturating_mul(b[2]), b[1].saturating_mul(b[4])))
    }
    #[cfg(not(target_pointer_width = "64"))]
    {
        let _ = cesta;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "veľkosť a voľné miesto oddielu zisťuje KLÍČ len na 64-bitových systémoch",
        ))
    }
}

// ---------------------------------------------------------------- R271: oddiel meraní servera zberača

/// `struct blkpg_partition` (`include/uapi/linux/blkpg.h`): začiatok a dĺžka v bajtoch, číslo oddielu.
#[repr(C)]
#[derive(Clone, Copy)]
struct OddielBlkpg {
    zaciatok: i64,
    dlzka: i64,
    cislo: c_int,
    meno_zariadenia: [u8; 64],
    meno_zvazku: [u8; 64],
}

/// `struct blkpg_ioctl_arg`.
#[repr(C)]
#[derive(Clone, Copy)]
struct ArgBlkpg {
    op: c_int,
    priznaky: c_int,
    dlzka_dat: c_int,
    data: *mut c_void,
}

/// `BLKPG` = `_IO(0x12, 105)`.
const BLKPG: c_ulong = 0x1269;
const BLKPG_ADD_PARTITION: c_int = 1;

/// Ohlási jadru nový oddiel disku (BLKPG_ADD_PARTITION) bez opätovného čítania celej tabuľky – funguje aj pri
/// pripojenom prvom oddiele. Začiatok a dĺžka v bajtoch.
pub fn pridaj_oddiel(disk: &std::fs::File, cislo: u32, zaciatok: u64, dlzka: u64) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let mut o = OddielBlkpg {
        zaciatok: zaciatok as i64,
        dlzka: dlzka as i64,
        cislo: cislo as c_int,
        meno_zariadenia: [0; 64],
        meno_zvazku: [0; 64],
    };
    let mut a = ArgBlkpg {
        op: BLKPG_ADD_PARTITION,
        priznaky: 0,
        dlzka_dat: size_of::<OddielBlkpg>() as c_int,
        data: &mut o as *mut OddielBlkpg as *mut c_void,
    };
    ioctl_struct(disk.as_raw_fd(), BLKPG, &mut a)
}

unsafe extern "C" {
    fn inotify_init1(priznaky: c_int) -> c_int;
    fn inotify_add_watch(fd: c_int, cesta: *const c_char, maska: u32) -> c_int;
}

/// R423 (hybrid): sledovanie priečinka cez inotify(7) – `maska` napr. IN_CREATE | IN_DELETE | IN_ATTRIB.
/// Deskriptor je neblokujúci (IN_NONBLOCK) a zavrie sa so súborom; udalosti stačí prečítať a zahodiť.
pub fn sleduj_priecinok(cesta: &str, maska: u32) -> io::Result<std::fs::File> {
    use std::os::fd::FromRawFd;
    const IN_NONBLOCK: c_int = 0o4000;
    const IN_CLOEXEC: c_int = 0o2000000;
    // SAFETY: len príznaky; vráti nový deskriptor alebo -1.
    let fd = unsafe { inotify_init1(IN_NONBLOCK | IN_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fd je náš platný deskriptor; odteraz ho vlastní len File (zavrie ho aj pri chybe nižšie).
    let f = unsafe { std::fs::File::from_raw_fd(fd) };
    let c = cstr(cesta)?;
    // SAFETY: platný C reťazec žijúci počas volania.
    if unsafe { inotify_add_watch(fd, c.as_ptr(), maska) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(f)
}

// ---------------------------------------------------------------------------------------------------------------
// H30: moduly jadra pre hybrid (`moduly_jadra.rs`) – grafický procesor V3D (RPi 4, 400, 5) sa nahrá len počas
// hybridu a potom uvoľní (chladný systém). Vlastné volania jadra bez modprobe. Len doplnené funkcie.
// ---------------------------------------------------------------------------------------------------------------

/// Čísla volaní `finit_module` a `delete_module` (unistd.h jadra: arm64 generické, ARM EABI, x86-64).
#[cfg(target_arch = "aarch64")]
const VOLANIA_MODULOV: Option<(std::ffi::c_long, std::ffi::c_long)> = Some((273, 106));
#[cfg(target_arch = "arm")]
const VOLANIA_MODULOV: Option<(std::ffi::c_long, std::ffi::c_long)> = Some((379, 129));
#[cfg(target_arch = "x86_64")]
const VOLANIA_MODULOV: Option<(std::ffi::c_long, std::ffi::c_long)> = Some((313, 176));
#[cfg(not(any(target_arch = "aarch64", target_arch = "arm", target_arch = "x86_64")))]
const VOLANIA_MODULOV: Option<(std::ffi::c_long, std::ffi::c_long)> = None;

fn bez_volani_modulov() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "moduly jadra nie sú pre tento procesor")
}

/// H30: nahrá modul jadra z otvoreného súboru (`finit_module(fd, "", 0)` – jadro samo overí vermagic a verzie
/// symbolov). Chyba EEXIST (17) = modul už je v jadre.
pub fn nahraj_modul(subor: &std::fs::File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let (cislo, _) = VOLANIA_MODULOV.ok_or_else(bez_volani_modulov)?;
    let parametre = c"";
    // SAFETY: platný deskriptor (žije počas volania), prázdny C reťazec parametrov a príznaky 0.
    let r = unsafe {
        syscall(cislo, subor.as_raw_fd() as std::ffi::c_long, parametre.as_ptr(), 0 as std::ffi::c_long)
    };
    if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// H30: uvoľní modul jadra (`delete_module(meno, O_NONBLOCK)`) – nečaká: používaný modul vráti EWOULDBLOCK/EBUSY.
pub fn uvolni_modul(meno: &str) -> io::Result<()> {
    const O_NONBLOCK: std::ffi::c_long = 0o4000;
    let (_, cislo) = VOLANIA_MODULOV.ok_or_else(bez_volani_modulov)?;
    let c = cstr(meno)?;
    // SAFETY: platný C reťazec žijúci počas volania; príznak je konštanta jadra.
    let r = unsafe { syscall(cislo, c.as_ptr(), O_NONBLOCK) };
    if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::time::Duration;

    /// **H420:** klávesy dávky bez stavu modifikátorov (ten je spoločný pre celý proces – iné skúšky ho menia).
    fn kl(v: &[(u16, bool, u8)]) -> Vec<(u16, bool)> {
        v.iter().map(|&(k, o, _)| (k, o)).collect()
    }

    /// **H236** (skúška 12. 12. na 02 X96 Max Plus: odpojenie HDMI zachytené, pripojenie nie): zmena výstupu obrazu
    /// počas utíchania dávky udalostí jadra sa nezahodí – pripojenie televízora (`HOTPLUG=1` za inou udalosťou
    /// v dávke) Domov dostane; dávka končí prvým čakaním bez udalosti alebo po lehote.
    #[test]
    fn h236_hotplug_pocas_utichania_davky() {
        let davka = |kola: Vec<(bool, bool)>| {
            let mut i = 0;
            let mut kol = 0;
            let h = dobehni_davku(
                || {
                    kol += 1;
                    let x = kola.get(i).copied().unwrap_or((false, false));
                    i += 1;
                    x
                },
                Duration::from_secs(1),
            );
            (h, kol)
        };
        // odpojenie: HDMI hneď v prvej dávke (to volajúci má), utíchanie bez ďalšej zmeny
        assert_eq!(davka(vec![(true, false)]), (false, 2));
        // pripojenie: najprv iná udalosť (CEC, USB), HOTPLUG až v utíchaní – predtým sa stratil
        assert_eq!(davka(vec![(true, false), (true, true), (true, false)]), (true, 4));
        // ticho – jedno čakanie
        assert_eq!(davka(vec![]), (false, 1));
        // nekončiaca dávka – najviac lehota (nie nekonečná slučka)
        let t = std::time::Instant::now();
        assert!(dobehni_davku(|| (true, true), Duration::from_millis(20)));
        assert!(t.elapsed() < Duration::from_secs(1));
    }

    /// H27: čakanie udalosti vstupu v jadre z času v `struct input_event`.
    #[test]
    fn cakanie_udalosti_vstupu() {
        let n = size_of::<usize>();
        let udalost = |s: usize, us: usize| {
            let mut u = vec![0u8; 2 * n + 8];
            u[..n].copy_from_slice(&s.to_ne_bytes());
            u[n..2 * n].copy_from_slice(&us.to_ne_bytes());
            u
        };
        let teraz = Duration::from_secs(1_000_000) + Duration::from_millis(250);
        assert_eq!(cakanie_udalosti(&udalost(1_000_000, 10_000), teraz), Some(240));
        assert_eq!(cakanie_udalosti(&udalost(999_999, 500_000), teraz), Some(750));
        assert_eq!(cakanie_udalosti(&udalost(1_000_001, 0), teraz), None, "z budúcnosti");
        assert_eq!(cakanie_udalosti(&udalost(1, 0), teraz), None, "posun hodín");
        assert_eq!(cakanie_udalosti(&[0u8; 3], teraz), None);
    }

    /// H70: udalosť vstupu s časom v ms (od 1000 s) – typ, kód, hodnota.
    fn udalost_ms(ms: u64, typ: u16, kod: u16, hodnota: i32) -> Vec<u8> {
        let n = size_of::<usize>();
        let (s, us) = ((1000 + ms / 1000) as usize, ((ms % 1000) * 1000) as usize);
        let mut u = vec![0u8; 2 * n + 8];
        u[..n].copy_from_slice(&s.to_ne_bytes());
        u[n..2 * n].copy_from_slice(&us.to_ne_bytes());
        u[2 * n..2 * n + 2].copy_from_slice(&typ.to_ne_bytes());
        u[2 * n + 2..2 * n + 4].copy_from_slice(&kod.to_ne_bytes());
        u[2 * n + 4..].copy_from_slice(&hodnota.to_ne_bytes());
        u
    }

    /// H70: rámy jadra rc-core (NEC) – `ir_do_keydown`: MSC_SCAN, pri novom stlačení EV_KEY 1, EV_SYN; opakovanie pri
    /// držaní (`rc_repeat`) a zlúčené stlačenie: len MSC_SCAN a EV_SYN; pustenie (časovač) EV_KEY 0 a EV_SYN.
    fn ram_nec(ms: u64, kod: Option<u16>) -> Vec<u8> {
        let mut v = udalost_ms(ms, 4, 4, 0x11a);
        if let Some(k) = kod {
            v.extend(udalost_ms(ms, 1, k, 1));
        }
        v.extend(udalost_ms(ms, 0, 0, 0));
        v
    }

    fn pustenie(ms: u64, kod: u16) -> Vec<u8> {
        let mut v = udalost_ms(ms, 1, kod, 0);
        v.extend(udalost_ms(ms, 0, 0, 0));
        v
    }

    /// **H101 (nález kontroly 9):** riadiaca správa `IP_PKTINFO` ako `CMSG_LEN`/`CMSG_SPACE` (64-bit: hlavička 16 B,
    /// `in_pktinfo` 12 B → dĺžka 28, miesto 32) – `ipi_spec_dst` na mieste adresy odosielateľa.
    #[test]
    fn h101_riadenie_pktinfo() {
        let (z, miesto) = riadenie_pktinfo(std::net::Ipv4Addr::new(192, 168, 1, 23));
        let b: Vec<u8> = z.iter().flat_map(|x| x.to_ne_bytes()).collect();
        let w = std::mem::size_of::<usize>();
        let h = if w == 8 { 16 } else { 12 };
        assert_eq!(miesto, h + if w == 8 { 16 } else { 12 });
        assert_eq!(usize::from_ne_bytes(b[..w].try_into().unwrap()), h + 12);
        assert_eq!(i32::from_ne_bytes(b[w..w + 4].try_into().unwrap()), 0, "SOL_IP");
        assert_eq!(i32::from_ne_bytes(b[w + 4..w + 8].try_into().unwrap()), 8, "IP_PKTINFO");
        assert_eq!(&b[h..h + 12], &[0, 0, 0, 0, 192, 168, 1, 23, 0, 0, 0, 0], "ifindex 0, spec_dst, addr 0");
    }

    /// H70 (vlastník 7. 12. na 02: „občas musím dvakrát kliknúť“): ovládač X96 (NEC) – rýchle druhé stlačenie toho
    /// istého tlačidla jadro zlúči s držaním (len kód bez EV_KEY po medzere 230 ms) a KLÍČ ho pošle ako stlačenie;
    /// držanie (kódy opakovania každých 108 ms) ostane jedno stlačenie s opakovaniami jadra; iné tlačidlo, kód po
    /// pustení a klávesnica nič navyše. Domček ovládača (KEY_HOME) z prijímača IR = KEY_HOMEPAGE (Domov).
    #[test]
    fn h70_zlucene_stlacenie_nec_a_domcek() {
        let teraz = Duration::from_secs(1010);
        // rýchle dvojité stlačenie ▼: rám (0 ms), kód opakovania (120 ms), druhé stlačenie (350 ms – zlúčené), pustenie
        let mut ir = StavIr::default();
        let mut d = DavkaVstupu::default();
        for b in [ram_nec(0, Some(108)), ram_nec(120, None), ram_nec(350, None), pustenie(585, 108)] {
            d.pridaj_ir(&b, teraz, &mut ir);
        }
        assert_eq!(kl(&d.klavesy), vec![(108, false), (108, false)], "dve stlačenia");
        assert_eq!((d.stlacene, d.zlucene.clone()), (2, vec![108]));
        // dávky môžu prísť po jednej (KLÍČ číta, keď príde rám)
        let mut ir = StavIr::default();
        let mut spolu = Vec::new();
        for b in [ram_nec(0, Some(108)), ram_nec(60, None), ram_nec(350, None), pustenie(585, 108)] {
            let mut d = DavkaVstupu::default();
            d.pridaj_ir(&b, teraz, &mut ir);
            spolu.extend(kl(&d.klavesy));
        }
        assert_eq!(spolu, vec![(108, false), (108, false)]);
        // držanie 1 s: kódy opakovania každých 108 ms, opakovania jadra (EV_KEY 2) – jedno stlačenie
        let mut ir = StavIr::default();
        let mut d = DavkaVstupu::default();
        d.pridaj_ir(&ram_nec(0, Some(108)), teraz, &mut ir);
        let mut t = 52;
        while t < 1000 {
            d.pridaj_ir(&ram_nec(t, None), teraz, &mut ir);
            if t > 500 {
                let mut r = udalost_ms(t + 5, 1, 108, 2);
                r.extend(udalost_ms(t + 5, 0, 0, 0));
                d.pridaj_ir(&r, teraz, &mut ir);
            }
            t += 108;
        }
        d.pridaj_ir(&pustenie(t + 235, 108), teraz, &mut ir);
        assert_eq!(d.stlacene, 1, "{:?}", d.klavesy);
        assert!(d.zlucene.is_empty() && d.klavesy.iter().skip(1).all(|&(k, o, _)| k == 108 && o));
        // ▼ a hneď ▶: jadro pustí ▼ a pošle nové stlačenie ▶ – nič navyše
        let mut ir = StavIr::default();
        let mut d = DavkaVstupu::default();
        let mut b = ram_nec(0, Some(108));
        b.extend(udalost_ms(300, 1, 108, 0));
        b.extend(ram_nec(300, Some(106)));
        d.pridaj_ir(&b, teraz, &mut ir);
        assert_eq!(kl(&d.klavesy), vec![(108, false), (106, false)]);
        assert!(d.zlucene.is_empty());
        // kód po pustení (jadro ho už nedrží) – nič
        let mut d = DavkaVstupu::default();
        d.pridaj_ir(&pustenie(500, 106), teraz, &mut ir);
        d.pridaj_ir(&ram_nec(900, None), teraz, &mut ir);
        assert!(d.klavesy.is_empty() && d.zlucene.is_empty());
        // domček X96 (KEY_HOME 102) z prijímača IR = KEY_HOMEPAGE (172) aj pri pustení; z klávesnice ostáva 102 (H41)
        let mut ir = StavIr::default();
        let mut d = DavkaVstupu::default();
        d.pridaj_ir(&ram_nec(0, Some(102)), teraz, &mut ir);
        d.pridaj_ir(&pustenie(300, 102), teraz, &mut ir);
        assert_eq!(kl(&d.klavesy), vec![(172, false)]);
        assert_eq!(ir, StavIr { drzany: None, posledny_kod_us: ir.posledny_kod_us, kandidat: false });
        let mut d = DavkaVstupu::default();
        d.pridaj(&ram_nec(0, Some(102)), teraz);
        assert_eq!(kl(&d.klavesy), vec![(102, false)]);
        // H73: rýchle dvojité − ovládača X96 (KEY_VOLUMEDOWN 114) – dva kroky hlasitosti, ale do R185 (5× tlačidlo =
        // reštart linky HDMI) sa nepočíta ani zlúčené stlačenie (bez pustenia – príznak pustenia hlasitosti je
        // spoločný a skúšky bežia súbežne)
        let mut ir = StavIr::default();
        let mut d = DavkaVstupu::default();
        for b in [ram_nec(0, Some(114)), ram_nec(120, None), ram_nec(350, None)] {
            d.pridaj_ir(&b, teraz, &mut ir);
        }
        assert_eq!(kl(&d.klavesy), vec![(114, false), (114, false)]);
        assert_eq!((d.stlacene, d.zlucene.clone(), d.cinnost), (0, vec![114], true));
    }

    /// **H420:** stav modifikátorov ide s každým stlačením – stav **pred** ním, aj keď je Shift stlačený, písmeno
    /// a pustenie Shiftu v jednej dávke (rýchle písanie); pustenie platí pre ďalší kláves; Caps Lock sa prepne
    /// pri stlačení a ostane do ďalšieho. Jediná skúška, ktorá stav (spoločný pre proces) mení – na konci je 0.
    #[test]
    fn h420_modifikatory_so_stlacenim() {
        use orchidea_lokalizacia::klavesnica::Modifikatory as M;
        let n = size_of::<usize>();
        let udalost = |kod: u16, hodnota: i32| {
            let mut u = vec![0u8; 2 * n + 8];
            u[2 * n..2 * n + 2].copy_from_slice(&1u16.to_ne_bytes());
            u[2 * n + 2..2 * n + 4].copy_from_slice(&kod.to_ne_bytes());
            u[2 * n + 4..].copy_from_slice(&hodnota.to_ne_bytes());
            u
        };
        let teraz = Duration::from_secs(1000);
        // Shift, A, Shift pustený, B – v jednej dávke; potom AltGr + V, Caps Lock, A, Caps Lock
        let mut buf = Vec::new();
        for (k, h) in
            [(42, 1), (30, 1), (30, 0), (42, 0), (48, 1), (48, 0), (100, 1), (47, 1), (47, 2), (100, 0)]
        {
            buf.extend(udalost(k, h));
        }
        let mut d = DavkaVstupu::default();
        d.pridaj(&buf, teraz);
        assert_eq!(
            d.klavesy,
            vec![
                (42, false, 0),
                (30, false, M::SHIFT_L),
                (48, false, 0),
                (100, false, 0),
                (47, false, M::ALTGR),
                (47, true, M::ALTGR),
            ],
            "stav pred stlačením"
        );
        let mut buf = Vec::new();
        for (k, h) in [(58, 1), (58, 0), (30, 1), (30, 0), (58, 1), (58, 0), (30, 1)] {
            buf.extend(udalost(k, h));
        }
        let mut d = DavkaVstupu::default();
        d.pridaj(&buf, teraz);
        assert_eq!(
            d.klavesy,
            vec![(58, false, 0), (30, false, M::CAPS), (58, false, M::CAPS), (30, false, 0)]
        );
        assert_eq!(MODIFIKATORY.load(std::sync::atomic::Ordering::Relaxed), 0);
    }

    /// H35: opakovanie pri podržaní (`EV_KEY` hodnota 2) sa už nezahadzuje – ide ďalej označené; pustenie v tej istej
    /// dávke zruší čakajúce opakovania toho klávesu. R185 (počet stlačení) a H27 (čakanie) ho nepočítajú.
    #[test]
    fn davka_vstupu_s_opakovanim() {
        let n = size_of::<usize>();
        let udalost = |s: usize, typ: u16, kod: u16, hodnota: i32| {
            let mut u = vec![0u8; 2 * n + 8];
            u[..n].copy_from_slice(&s.to_ne_bytes());
            u[2 * n..2 * n + 2].copy_from_slice(&typ.to_ne_bytes());
            u[2 * n + 2..2 * n + 4].copy_from_slice(&kod.to_ne_bytes());
            u[2 * n + 4..].copy_from_slice(&hodnota.to_ne_bytes());
            u
        };
        let teraz = Duration::from_secs(1000);
        // šípka dole: stlačenie, dve opakovania, EV_SYN medzi nimi
        let mut buf = Vec::new();
        for (typ, kod, h) in [(1, 108, 1), (0, 0, 0), (1, 108, 2), (0, 0, 0), (1, 108, 2), (0, 0, 0)] {
            buf.extend(udalost(1000, typ, kod, h));
        }
        let mut d = DavkaVstupu::default();
        d.pridaj(&buf, teraz);
        assert_eq!(kl(&d.klavesy), vec![(108, false), (108, true), (108, true)]);
        assert_eq!(
            d,
            DavkaVstupu {
                cinnost: true,
                stlacene: 1,
                klavesy: d.klavesy.clone(),
                cakanie: Some(0),
                zlucene: Vec::new(),
                hdmi: false,
            }
        );
        // H225: uevent zmeny výstupu obrazu (kábel HDMI) – iné udalosti nie
        assert!(je_hotplug_drm(b"change@/devices/platform/soc/d0000000.apb/drm/card0\0ACTION=change\0DEVPATH=/x\0SUBSYSTEM=drm\0HOTPLUG=1\0DEVNAME=dri/card0\0SEQNUM=2041\0"));
        assert!(!je_hotplug_drm(b"add@/devices/usb1\0ACTION=add\0SUBSYSTEM=usb\0HOTPLUG=1\0"));
        assert!(!je_hotplug_drm(b"change@/x\0ACTION=change\0SUBSYSTEM=drm\0"));
        // opakovanie a pustenie v jednej dávke – opakovanie zanikne, iný kláves ostane
        let mut buf = Vec::new();
        for (typ, kod, h) in [(1, 103, 2), (1, 108, 2), (1, 108, 0), (0, 0, 0)] {
            buf.extend(udalost(1000, typ, kod, h));
        }
        let mut d = DavkaVstupu::default();
        d.pridaj(&buf, teraz);
        assert_eq!((d.stlacene, kl(&d.klavesy), d.cakanie), (0, vec![(103, true)], None));
        // H73: hlasitosť – stlačenia idú ďalej, ale R185 ich nepočíta; pustenie sa zapamätá
        let _ = vezmi_pustenie_hlasitosti();
        let mut buf = Vec::new();
        for (typ, kod, h) in [(1, 114, 1), (0, 0, 0), (1, 114, 0), (1, 115, 1), (1, 113, 1), (1, 108, 1)] {
            buf.extend(udalost(1000, typ, kod, h));
        }
        let mut d = DavkaVstupu::default();
        d.pridaj(&buf, teraz);
        assert_eq!(
            (d.stlacene, kl(&d.klavesy)),
            (1, vec![(114, false), (115, false), (113, false), (108, false)])
        );
        assert!(vezmi_pustenie_hlasitosti());
        assert!(!vezmi_pustenie_hlasitosti(), "raz");
        // len EV_SYN – žiadna činnosť
        let mut d = DavkaVstupu::default();
        d.pridaj(&udalost(1000, 0, 0, 0), teraz);
        assert_eq!(d, DavkaVstupu::default());
    }

    /// H63: veľkosť a voľné miesto súborového systému jedným `statvfs` (na 32-bitových systémoch `Unsupported`).
    #[test]
    fn velkost_a_volne_miesto_oddielu() {
        let r = velkost_a_volne("/");
        if cfg!(target_pointer_width = "64") {
            let (velkost, volne) = r.unwrap();
            assert!(velkost > 0 && volne <= velkost, "{velkost} {volne}");
            assert!(volne_bajty("/").unwrap().abs_diff(volne) < 1 << 30, "to isté voľné miesto");
            assert_eq!(velkost_a_volne("/neexistuje-h63").unwrap_err().kind(), io::ErrorKind::NotFound);
        } else {
            assert_eq!(r.unwrap_err().kind(), io::ErrorKind::Unsupported);
        }
    }
}
