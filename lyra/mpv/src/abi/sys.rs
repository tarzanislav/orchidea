//! Pamäť pre aplikáciu a volania jadra, ktoré štandardná knižnica Rustu nemá:
//! - bloky pre reťazce a uzly, ktoré aplikácia uvoľní cez `mpv_free` a `mpv_free_node_contents` – z alokátora
//!   Rustu s hlavičkou dĺžky (16 B, zarovnanie 16); aplikácia ich nesmie uvoľniť cez `free()` knižnice C – ani pri
//!   mpv nie (tam je to talloc, client.h: „mpv_free“),
//! - mapovanie snímky dekodéra (dmabuf) len na čítanie so synchronizáciou vyrovnávacej pamäte procesora
//!   (`DMA_BUF_IOCTL_SYNC`, Documentation/driver-api/dma-buf.rst).

#![allow(unsafe_code)]

use std::alloc::{Layout, alloc, alloc_zeroed, dealloc};
use std::ffi::c_void;

/// Hlavička bloku (dĺžka) – 16 B, aby za ňou boli zarovnané aj `double` a `int64_t` na každej platforme.
const HLAVICKA: usize = 16;

fn rozlozenie(n: usize) -> Option<Layout> {
    Layout::from_size_align(n.checked_add(HLAVICKA)?, HLAVICKA).ok()
}

unsafe fn blok(n: usize, nuly: bool) -> *mut c_void {
    let Some(l) = rozlozenie(n.max(1)) else { return std::ptr::null_mut() };
    // SAFETY: rozloženie má nenulovú veľkosť; do hlavičky sa zapíše dĺžka
    unsafe {
        let p = if nuly { alloc_zeroed(l) } else { alloc(l) };
        if p.is_null() {
            return std::ptr::null_mut();
        }
        (p as *mut usize).write(n.max(1));
        p.add(HLAVICKA) as *mut c_void
    }
}

/// Blok `n` bajtov pre aplikáciu.
pub(super) unsafe fn malloc(n: usize) -> *mut c_void {
    // SAFETY: nový blok
    unsafe { blok(n, false) }
}

/// Vynulovaný blok `pocet` × `velkost` bajtov.
pub(super) unsafe fn calloc(pocet: usize, velkost: usize) -> *mut c_void {
    match pocet.checked_mul(velkost) {
        // SAFETY: nový blok
        Some(n) => unsafe { blok(n, true) },
        None => std::ptr::null_mut(),
    }
}

/// Uvoľní blok z `malloc`/`calloc` tohto modulu (NULL sa ignoruje).
///
/// # Safety
/// `p` je NULL alebo blok z tohto modulu, ešte neuvoľnený.
pub(super) unsafe fn free(p: *mut c_void) {
    if p.is_null() {
        return;
    }
    // SAFETY: pred blokom je hlavička s dĺžkou, ktorú zapísal `blok`
    unsafe {
        let z = (p as *mut u8).sub(HLAVICKA);
        let n = (z as *const usize).read();
        if let Some(l) = rozlozenie(n) {
            dealloc(z, l);
        }
    }
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub use dmabuf::MapaDmabuf;

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod dmabuf {
    use std::ffi::{c_int, c_ulong, c_void};
    use std::io;

    unsafe extern "C" {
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
        fn ioctl(fd: c_int, poziadavka: c_ulong, ...) -> c_int;
        fn dup(fd: c_int) -> c_int;
        fn close(fd: c_int) -> c_int;
    }

    const PROT_READ: c_int = 1;
    const MAP_SHARED: c_int = 1;
    const SEEK_SET: c_int = 0;
    const SEEK_END: c_int = 2;
    /// `DMA_BUF_IOCTL_SYNC` = _IOW('b', 0, struct dma_buf_sync { __u64 flags; })
    const DMA_BUF_IOCTL_SYNC: c_ulong = 0x4008_6200;
    const DMA_BUF_SYNC_READ: u64 = 1;
    const DMA_BUF_SYNC_START: u64 = 0;
    const DMA_BUF_SYNC_END: u64 = 4;

    /// Snímka dekodéra (dmabuf) namapovaná len na čítanie; vlastní kópiu deskriptora (na synchronizáciu).
    #[derive(Debug)]
    pub struct MapaDmabuf {
        ptr: *const u8,
        dlzka: usize,
        fd: c_int,
    }

    // SAFETY: oblasť je len na čítanie a nemení sa jej adresa ani dĺžka; zápis do nej robí len dekodér (DMA).
    unsafe impl Send for MapaDmabuf {}
    // SAFETY: ako vyššie – súbežné čítanie z viacerých vlákien je bezpečné.
    unsafe impl Sync for MapaDmabuf {}

    impl MapaDmabuf {
        /// Namapuje celý dmabuf `fd` (dĺžka z `lseek(SEEK_END)` – dma-buf ju tak udáva).
        pub fn otvor(fd: c_int) -> io::Result<MapaDmabuf> {
            // SAFETY: dup/lseek/mmap s platným deskriptorom; chyby sa kontrolujú
            unsafe {
                let vlastny = dup(fd);
                if vlastny < 0 {
                    return Err(io::Error::last_os_error());
                }
                let dlzka = lseek(vlastny, 0, SEEK_END);
                lseek(vlastny, 0, SEEK_SET);
                if dlzka <= 0 {
                    close(vlastny);
                    return Err(io::Error::other("dmabuf bez dĺžky"));
                }
                let p = mmap(std::ptr::null_mut(), dlzka as usize, PROT_READ, MAP_SHARED, vlastny, 0);
                if p as isize == -1 || p.is_null() {
                    let e = io::Error::last_os_error();
                    close(vlastny);
                    return Err(e);
                }
                Ok(MapaDmabuf { ptr: p as *const u8, dlzka: dlzka as usize, fd: vlastny })
            }
        }

        pub fn bajty(&self) -> &[u8] {
            // SAFETY: oblasť je namapovaná s dĺžkou `dlzka` a žije, kým žije mapa
            unsafe { std::slice::from_raw_parts(self.ptr, self.dlzka) }
        }

        /// Začiatok (`true`) alebo koniec čítania procesorom.
        pub fn synchronizuj(&self, zaciatok: bool) {
            let priznaky = DMA_BUF_SYNC_READ | if zaciatok { DMA_BUF_SYNC_START } else { DMA_BUF_SYNC_END };
            let mut s: u64 = priznaky;
            // SAFETY: struct dma_buf_sync má jedno pole u64; ukazovateľ žije počas volania
            unsafe { ioctl(self.fd, DMA_BUF_IOCTL_SYNC, &mut s as *mut u64 as *mut c_void) };
        }
    }

    impl Drop for MapaDmabuf {
        fn drop(&mut self) {
            // SAFETY: odmapuje sa presne oblasť z mmap a zatvorí vlastná kópia deskriptora, raz
            unsafe {
                munmap(self.ptr as *mut c_void, self.dlzka);
                close(self.fd);
            }
        }
    }
}
