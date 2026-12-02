//! Volania jadra Linux pre klienta V4L2, ktoré štandardná knižnica Rustu nemá: ioctl so štruktúrou, mapovanie
//! pamäte buffrov (mmap, munmap), čakanie na deskriptor (poll) a prevzatie deskriptora dmabuf od ovládača.
//! Jediné miesto balíka s nebezpečným kódom (rovnako ako `sys.rs` správcu systému KLÍČ).

#![allow(unsafe_code)]

use std::ffi::{c_int, c_ulong, c_void};
use std::io;
use std::os::fd::{FromRawFd, OwnedFd};

unsafe extern "C" {
    fn ioctl(fd: c_int, poziadavka: c_ulong, ...) -> c_int;
    fn poll(fds: *mut PollFd, pocet: c_ulong, cakanie_ms: c_int) -> c_int;
    fn mmap(
        adresa: *mut c_void,
        dlzka: usize,
        ochrana: c_int,
        priznaky: c_int,
        fd: c_int,
        posun: i64,
    ) -> *mut c_void;
    fn munmap(adresa: *mut c_void, dlzka: usize) -> c_int;
}

/// `struct pollfd`
#[repr(C)]
struct PollFd {
    fd: c_int,
    udalosti: i16,
    vratene: i16,
}

/// Volanie ioctl s jednou štruktúrou.
///
/// `T` musí byť štruktúra `#[repr(C)]` presne podľa hlavičky jadra (veľkosť je zakódovaná v `poziadavka`)
/// a polia s ukazovateľmi musia ukazovať na pamäť, ktorá žije počas volania. Jadro môže volanie prerušiť
/// signálom alebo požiadať o opakovanie – opakuje sa.
pub(crate) fn ioctl_struct<T: Copy>(fd: c_int, poziadavka: c_ulong, s: &mut T) -> io::Result<()> {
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

/// Ako [`ioctl_struct`], ale „skús znova“ (EAGAIN) vráti volajúcemu – pre neblokujúce zariadenia (V4L2: ešte
/// nie je hotový buffer). Opakuje sa len prerušenie signálom.
pub(crate) fn ioctl_raz<T: Copy>(fd: c_int, poziadavka: c_ulong, s: &mut T) -> io::Result<()> {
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

/// Adresa poľa pre polia s ukazovateľom v štruktúrach jadra (`v4l2_buffer.m.planes`).
pub(crate) fn adresa<T>(pole: &mut [T]) -> u64 {
    pole.as_mut_ptr() as usize as u64
}

/// Pamäť zariadenia namapovaná do procesu (rovina buffra V4L2) – uvoľní sa pri zániku.
#[derive(Debug)]
pub(crate) struct Mapa {
    ptr: *mut u8,
    dlzka: usize,
}

// SAFETY: mapa patrí jednému vlastníkovi; prístup len cez &mut self.
unsafe impl Send for Mapa {}

impl Mapa {
    /// Namapuje `dlzka` bajtov zariadenia `fd` od posunu `posun` na čítanie aj zápis (zdieľane).
    pub(crate) fn otvor(fd: c_int, dlzka: usize, posun: u64) -> io::Result<Mapa> {
        // SAFETY: jadro vráti novú oblasť alebo MAP_FAILED; dĺžka a posun sú od ovládača.
        let p = unsafe { mmap(std::ptr::null_mut(), dlzka, 3, 1, fd, posun as i64) };
        if p as isize == -1 || p.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Mapa { ptr: p as *mut u8, dlzka })
    }

    pub(crate) fn bajty(&mut self) -> &mut [u8] {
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

/// Čaká na udalosti `udalosti` (POLLIN 1, POLLPRI 2, POLLOUT 4) jedného deskriptora najviac `ms` milisekúnd;
/// vráti, čo nastalo (0 = vypršal čas).
pub(crate) fn cakaj_na(fd: c_int, udalosti: i16, ms: u64) -> io::Result<i16> {
    let mut p = [PollFd { fd, udalosti, vratene: 0 }];
    let ms = ms.min(i32::MAX as u64) as c_int;
    // SAFETY: p je platné pole struct pollfd s dĺžkou 1, žije počas volania.
    let n = unsafe { poll(p.as_mut_ptr(), 1, ms) };
    if n < 0 {
        let e = io::Error::last_os_error();
        return if e.raw_os_error() == Some(4) { Ok(0) } else { Err(e) };
    }
    Ok(p[0].vratene)
}

/// Prevezme deskriptor, ktorý práve vytvoril ovládač (dmabuf z `VIDIOC_EXPBUF`) – zatvorí sa pri zániku.
pub(crate) fn novy_deskriptor(fd: c_int) -> io::Result<OwnedFd> {
    if fd < 0 {
        return Err(io::Error::other("ovládač nevrátil deskriptor"));
    }
    // SAFETY: deskriptor práve vrátilo jadro tomuto procesu a nikto iný ho nevlastní.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}
