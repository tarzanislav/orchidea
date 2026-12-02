//! Štruktúry a čísla volaní V4L2 podľa `include/uapi/linux/videodev2.h` pre 64-bitové jadro (aarch64, x86-64).
//!
//! Na 32-bitových systémoch má `struct v4l2_buffer` iné rozloženie (únia `m` s ukazovateľom a `unsigned long`,
//! `struct timeval`), a preto aj iné čísla volaní – modul sa tam neprekladá. Číslo volania kóduje smer, veľkosť
//! štruktúry, typ 'V' a poradové číslo (`_IOR`, `_IOW`, `_IOWR` z `include/uapi/asm-generic/ioctl.h`).

use std::ffi::c_ulong;

const fn io(smer: u32, nr: u32, velkost: usize) -> c_ulong {
    ((smer << 30) | ((velkost as u32) << 16) | (0x56 << 8) | nr) as c_ulong
}
const R: u32 = 2;
const W: u32 = 1;
const RW: u32 = 3;

/// `struct v4l2_capability`
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Schopnosti {
    pub(crate) ovladac: [u8; 16],
    pub(crate) karta: [u8; 32],
    pub(crate) zbernica: [u8; 32],
    pub(crate) verzia: u32,
    pub(crate) schopnosti: u32,
    pub(crate) schopnosti_zariadenia: u32,
    pub(crate) rezerva: [u32; 3],
}

/// `struct v4l2_fmtdesc`
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PopisFormatu {
    pub(crate) index: u32,
    pub(crate) typ: u32,
    pub(crate) priznaky: u32,
    pub(crate) popis: [u8; 32],
    pub(crate) fourcc: u32,
    pub(crate) mbus: u32,
    pub(crate) rezerva: [u32; 3],
}

/// `struct v4l2_frmsizeenum` (spojitý rozsah: min šírka, max šírka, krok, min výška, max výška, krok)
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Velkosti {
    pub(crate) index: u32,
    pub(crate) fourcc: u32,
    pub(crate) typ: u32,
    pub(crate) hodnoty: [u32; 6],
    pub(crate) rezerva: [u32; 2],
}

/// `struct v4l2_plane_pix_format`
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct FormatRoviny {
    pub(crate) velkost: u32,
    pub(crate) riadok: u32,
    pub(crate) rezerva: [u16; 6],
}

/// `struct v4l2_pix_format_mplane`
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct FormatObrazu {
    pub(crate) sirka: u32,
    pub(crate) vyska: u32,
    pub(crate) fourcc: u32,
    pub(crate) pole: u32,
    pub(crate) farby: u32,
    pub(crate) roviny: [FormatRoviny; 8],
    pub(crate) pocet_rovin: u8,
    pub(crate) priznaky: u8,
    pub(crate) ycbcr: u8,
    pub(crate) kvantovanie: u8,
    pub(crate) prenos: u8,
    pub(crate) rezerva: [u8; 7],
}

/// `struct v4l2_format` (únia formátov má 200 bajtov a zarovnanie 8)
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Format {
    pub(crate) typ: u32,
    pub(crate) _vypln: u32,
    pub(crate) mp: FormatObrazu,
    pub(crate) zvysok: [u8; 8],
}

/// `struct v4l2_requestbuffers`
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Ziadost {
    pub(crate) pocet: u32,
    pub(crate) typ: u32,
    pub(crate) pamat: u32,
    pub(crate) schopnosti: u32,
    pub(crate) priznaky: u8,
    pub(crate) rezerva: [u8; 3],
}

/// `struct v4l2_plane`
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Rovina {
    pub(crate) pouzite: u32,
    pub(crate) dlzka: u32,
    pub(crate) posun: u64,
    pub(crate) posun_dat: u32,
    pub(crate) rezerva: [u32; 11],
}

/// `struct v4l2_buffer` (64-bitové jadro – čas ako dve 64-bitové čísla)
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Buffer {
    pub(crate) index: u32,
    pub(crate) typ: u32,
    pub(crate) pouzite: u32,
    pub(crate) priznaky: u32,
    pub(crate) pole: u32,
    pub(crate) _vypln: u32,
    pub(crate) cas_s: i64,
    pub(crate) cas_us: i64,
    pub(crate) casovy_kod: [u32; 4],
    pub(crate) poradie: u32,
    pub(crate) pamat: u32,
    pub(crate) roviny: u64,
    pub(crate) pocet_rovin: u32,
    pub(crate) rezerva2: u32,
    pub(crate) poziadavka: u32,
    pub(crate) _vypln2: u32,
}

/// `struct v4l2_event_subscription`
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Odber {
    pub(crate) typ: u32,
    pub(crate) id: u32,
    pub(crate) priznaky: u32,
    pub(crate) rezerva: [u32; 5],
}

/// `struct v4l2_event`
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Udalost {
    pub(crate) typ: u32,
    pub(crate) _vypln: u32,
    pub(crate) data: [u64; 8],
    pub(crate) cakajuce: u32,
    pub(crate) poradie: u32,
    pub(crate) cas_s: i64,
    pub(crate) cas_ns: i64,
    pub(crate) id: u32,
    pub(crate) rezerva: [u32; 8],
    pub(crate) _vypln2: u32,
}

/// `struct v4l2_decoder_cmd`
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct PrikazDekodera {
    pub(crate) prikaz: u32,
    pub(crate) priznaky: u32,
    pub(crate) data: [u32; 16],
}

/// `struct v4l2_control`
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Ovladanie {
    pub(crate) id: u32,
    pub(crate) hodnota: i32,
}

/// `struct v4l2_exportbuffer`
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Export {
    pub(crate) typ: u32,
    pub(crate) index: u32,
    pub(crate) rovina: u32,
    pub(crate) priznaky: u32,
    pub(crate) fd: i32,
    pub(crate) rezerva: [u32; 11],
}

pub(crate) const QUERYCAP: c_ulong = io(R, 0, size_of::<Schopnosti>());
pub(crate) const ENUM_FMT: c_ulong = io(RW, 2, size_of::<PopisFormatu>());
pub(crate) const G_FMT: c_ulong = io(RW, 4, size_of::<Format>());
pub(crate) const S_FMT: c_ulong = io(RW, 5, size_of::<Format>());
pub(crate) const REQBUFS: c_ulong = io(RW, 8, size_of::<Ziadost>());
pub(crate) const QUERYBUF: c_ulong = io(RW, 9, size_of::<Buffer>());
pub(crate) const QBUF: c_ulong = io(RW, 15, size_of::<Buffer>());
pub(crate) const EXPBUF: c_ulong = io(RW, 16, size_of::<Export>());
pub(crate) const DQBUF: c_ulong = io(RW, 17, size_of::<Buffer>());
pub(crate) const STREAMON: c_ulong = io(W, 18, size_of::<i32>());
pub(crate) const STREAMOFF: c_ulong = io(W, 19, size_of::<i32>());
pub(crate) const G_CTRL: c_ulong = io(RW, 27, size_of::<Ovladanie>());
pub(crate) const ENUM_FRAMESIZES: c_ulong = io(RW, 74, size_of::<Velkosti>());
pub(crate) const DQEVENT: c_ulong = io(R, 89, size_of::<Udalost>());
pub(crate) const SUBSCRIBE_EVENT: c_ulong = io(W, 90, size_of::<Odber>());
pub(crate) const DECODER_CMD: c_ulong = io(RW, 96, size_of::<PrikazDekodera>());

pub(crate) const VYSTUP: u32 = 9; // V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE – snímky z dekodéra
pub(crate) const VSTUP: u32 = 10; // V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE – tok do dekodéra
pub(crate) const MMAP: u32 = 1;
pub(crate) const POLE_ZIADNE: u32 = 1;
pub(crate) const CAP_M2M_MPLANE: u32 = 0x4000;
pub(crate) const CAP_DEVICE_CAPS: u32 = 0x8000_0000;
pub(crate) const UDALOST_EOS: u32 = 2;
pub(crate) const UDALOST_ZMENA_ZDROJA: u32 = 5;
pub(crate) const BUF_POSLEDNY: u32 = 0x0010_0000;
pub(crate) const BUF_CHYBA: u32 = 0x40;
pub(crate) const MIN_BUFFROV_VYSTUPU: u32 = 0x0098_0927;
pub(crate) const PRIKAZ_STOP: u32 = 1;
pub(crate) const PRIKAZ_START: u32 = 0;
/// dmabuf len na čítanie, zatvorí sa pri exec (O_RDONLY | O_CLOEXEC)
pub(crate) const EXPORT_PRIZNAKY: u32 = 0o2_000_000;

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn struktury_a_volania_ako_v_jadre() {
        // include/uapi/linux/videodev2.h, 64-bitové jadro
        assert_eq!(size_of::<Schopnosti>(), 104);
        assert_eq!(size_of::<PopisFormatu>(), 64);
        assert_eq!(size_of::<Velkosti>(), 44);
        assert_eq!(size_of::<Format>(), 208);
        assert_eq!(size_of::<Buffer>(), 88);
        assert_eq!(size_of::<Rovina>(), 64);
        assert_eq!(size_of::<Ziadost>(), 20);
        assert_eq!(size_of::<Odber>(), 32);
        assert_eq!(size_of::<Udalost>(), 136);
        assert_eq!(size_of::<Export>(), 64);
        assert_eq!(size_of::<PrikazDekodera>(), 72);
        assert_eq!(size_of::<Ovladanie>(), 8);
        assert_eq!(QUERYCAP, 0x8068_5600);
        assert_eq!(ENUM_FMT, 0xC040_5602);
        assert_eq!(G_FMT, 0xC0D0_5604);
        assert_eq!(QUERYBUF, 0xC058_5609);
        assert_eq!(QBUF, 0xC058_560F);
        assert_eq!(DQBUF, 0xC058_5611);
        assert_eq!(EXPBUF, 0xC040_5610);
        assert_eq!(S_FMT, 0xC0D0_5605);
        assert_eq!(REQBUFS, 0xC014_5608);
        assert_eq!(G_CTRL, 0xC008_561B);
        assert_eq!(ENUM_FRAMESIZES, 0xC02C_564A);
        assert_eq!(DQEVENT, 0x8088_5659);
        assert_eq!(SUBSCRIBE_EVENT, 0x4020_565A);
        assert_eq!(DECODER_CMD, 0xC048_5660);
        assert_eq!(STREAMON, 0x4004_5612);
        assert_eq!(STREAMOFF, 0x4004_5613);
    }
}
