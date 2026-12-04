//! **Dočasný dekodér AAC cez FFmpeg z obrazu** (rozhodnutie vlastníka 2. 12. 2026: AAC dočasne cez FFmpeg
//! z obrazu Debianu, len v hybride; vlastný dekodér neskôr). Knižnica sa **nelinkuje** – otvorí sa až za behu
//! (`dlopen` `libavcodec.so.62/61/60/59`); kde nie je (ORCHIDEA OS na krabičkách, CI bez FFmpeg), AAC ostane
//! nepodporované ako doteraz. Používa sa len dekodér `aac` a len verejné funkcie libavcodec/libavutil.
//!
//! Z polí štruktúr FFmpeg sa čítajú len **začiatky**, ktoré sú rovnaké od FFmpeg 5 po 7
//! (`AVCodecParameters`: codec_type, codec_id, codec_tag, extradata, extradata_size; `AVPacket`: buf, pts, dts,
//! data, size; `AVFrame`: data[8], linesize[8], extended_data, width, height, nb_samples, format); frekvencia a
//! kanály cez voľby objektu (`av_opt_get_int` „ar“, `av_opt_get_chlayout` „ch_layout“) – nie podľa posunov.

#![allow(unsafe_code)]

/// Výstup jedného paketu: frekvencia, kanály a prekladané vzorky f32 (rámec po rámci).
#[derive(Debug, Clone, PartialEq)]
pub struct Vzorky {
    pub frekvencia: u32,
    pub kanalov: u8,
    pub data: Vec<f32>,
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub use skutocny::DekoderAac;

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub use nahrada::DekoderAac;

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
mod nahrada {
    use super::Vzorky;

    /// Mimo Linuxu s glibc FFmpeg z obrazu nie je.
    #[derive(Debug)]
    pub struct DekoderAac;

    impl DekoderAac {
        pub fn novy(_konfiguracia: &[u8]) -> Result<DekoderAac, String> {
            Err("dekodér AAC (FFmpeg z obrazu) je len na Linuxe s glibc".into())
        }
        pub fn novy_latm() -> Result<DekoderAac, String> {
            Err("dekodér AAC (FFmpeg z obrazu) je len na Linuxe s glibc".into())
        }
        pub fn popis(&self) -> String {
            String::new()
        }
        pub fn dekoduj(&mut self, _data: &[u8]) -> Result<Option<Vzorky>, String> {
            Err("bez dekodéra".into())
        }
        pub fn reset(&mut self) {}
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod skutocny {
    use super::Vzorky;
    use std::ffi::{CString, c_char, c_int, c_void};
    use std::sync::OnceLock;

    // Objekty FFmpeg sú pre nás nepriehľadné.
    type Ukaz = *mut c_void;

    #[link(name = "dl")]
    unsafe extern "C" {
        fn dlopen(subor: *const c_char, priznaky: c_int) -> *mut c_void;
        fn dlsym(kniznica: *mut c_void, meno: *const c_char) -> *mut c_void;
    }
    const RTLD_NOW: c_int = 2;

    /// Začiatok `AVCodecParameters` (FFmpeg 5–7).
    #[repr(C)]
    struct ParametreZaciatok {
        codec_type: c_int,
        codec_id: c_int,
        codec_tag: u32,
        extradata: *mut u8,
        extradata_size: c_int,
    }

    /// Začiatok `AVPacket` (FFmpeg 5–7).
    #[repr(C)]
    struct PaketZaciatok {
        buf: Ukaz,
        pts: i64,
        dts: i64,
        data: *mut u8,
        size: c_int,
    }

    /// Začiatok `AVFrame` (FFmpeg 1–7).
    #[repr(C)]
    struct SnimkaZaciatok {
        data: [*mut u8; 8],
        linesize: [c_int; 8],
        extended_data: *mut *mut u8,
        width: c_int,
        height: c_int,
        nb_samples: c_int,
        format: c_int,
    }

    /// `AVChannelLayout` (FFmpeg 5.1+).
    #[repr(C)]
    struct RozlozenieC {
        order: c_int,
        nb_channels: c_int,
        u: u64,
        opaque: Ukaz,
    }

    const AVMEDIA_TYPE_AUDIO: c_int = 1;
    const AV_CODEC_ID_AAC: c_int = 0x15002;
    const AV_SAMPLE_FMT_FLT: c_int = 3;
    const AV_SAMPLE_FMT_FLTP: c_int = 8;
    const AVERROR_EAGAIN: c_int = -11;
    const AVERROR_EOF: c_int = -0x2046_4F45;
    const VYPLN: usize = 64; // AV_INPUT_BUFFER_PADDING_SIZE

    /// Funkcie libavcodec a libavutil (cez závislosti libavcodec).
    struct Ffmpeg {
        meno: String,
        find_decoder_by_name: unsafe extern "C" fn(*const c_char) -> Ukaz,
        alloc_context3: unsafe extern "C" fn(Ukaz) -> Ukaz,
        free_context: unsafe extern "C" fn(*mut Ukaz),
        parameters_alloc: unsafe extern "C" fn() -> Ukaz,
        parameters_free: unsafe extern "C" fn(*mut Ukaz),
        parameters_to_context: unsafe extern "C" fn(Ukaz, Ukaz) -> c_int,
        open2: unsafe extern "C" fn(Ukaz, Ukaz, *mut Ukaz) -> c_int,
        send_packet: unsafe extern "C" fn(Ukaz, Ukaz) -> c_int,
        receive_frame: unsafe extern "C" fn(Ukaz, Ukaz) -> c_int,
        flush_buffers: unsafe extern "C" fn(Ukaz),
        packet_alloc: unsafe extern "C" fn() -> Ukaz,
        new_packet: unsafe extern "C" fn(Ukaz, c_int) -> c_int,
        packet_unref: unsafe extern "C" fn(Ukaz),
        packet_free: unsafe extern "C" fn(*mut Ukaz),
        frame_alloc: unsafe extern "C" fn() -> Ukaz,
        frame_unref: unsafe extern "C" fn(Ukaz),
        frame_free: unsafe extern "C" fn(*mut Ukaz),
        mallocz: unsafe extern "C" fn(usize) -> Ukaz,
        opt_get_int: unsafe extern "C" fn(Ukaz, *const c_char, c_int, *mut i64) -> c_int,
        opt_get_chlayout: unsafe extern "C" fn(Ukaz, *const c_char, c_int, *mut RozlozenieC) -> c_int,
        chlayout_uninit: unsafe extern "C" fn(*mut RozlozenieC),
    }

    // SAFETY: len ukazovatele na funkcie knižnice, ktorá ostane otvorená do konca procesu
    unsafe impl Send for Ffmpeg {}
    // SAFETY: ako vyššie
    unsafe impl Sync for Ffmpeg {}

    fn nacitaj() -> Result<Ffmpeg, String> {
        for meno in ["libavcodec.so.62", "libavcodec.so.61", "libavcodec.so.60", "libavcodec.so.59"] {
            let c = CString::new(meno).map_err(|e| e.to_string())?;
            // SAFETY: platný reťazec; knižnica ostane otvorená do konca procesu
            let k = unsafe { dlopen(c.as_ptr(), RTLD_NOW) };
            if k.is_null() {
                continue;
            }
            let s = |m: &str| -> Result<*mut c_void, String> {
                let c = CString::new(m).map_err(|e| e.to_string())?;
                // SAFETY: platná rukoväť a reťazec; dlsym hľadá aj v závislostiach (libavutil)
                let p = unsafe { dlsym(k, c.as_ptr()) };
                if p.is_null() { Err(format!("{meno}: chýba {m}")) } else { Ok(p) }
            };
            macro_rules! f {
                ($m:literal) => {
                    // SAFETY: symbol verejného rozhrania FFmpeg so signatúrou podľa jeho hlavičiek
                    unsafe { std::mem::transmute_copy::<*mut c_void, _>(&s($m)?) }
                };
            }
            return Ok(Ffmpeg {
                meno: meno.into(),
                find_decoder_by_name: f!("avcodec_find_decoder_by_name"),
                alloc_context3: f!("avcodec_alloc_context3"),
                free_context: f!("avcodec_free_context"),
                parameters_alloc: f!("avcodec_parameters_alloc"),
                parameters_free: f!("avcodec_parameters_free"),
                parameters_to_context: f!("avcodec_parameters_to_context"),
                open2: f!("avcodec_open2"),
                send_packet: f!("avcodec_send_packet"),
                receive_frame: f!("avcodec_receive_frame"),
                flush_buffers: f!("avcodec_flush_buffers"),
                packet_alloc: f!("av_packet_alloc"),
                new_packet: f!("av_new_packet"),
                packet_unref: f!("av_packet_unref"),
                packet_free: f!("av_packet_free"),
                frame_alloc: f!("av_frame_alloc"),
                frame_unref: f!("av_frame_unref"),
                frame_free: f!("av_frame_free"),
                mallocz: f!("av_mallocz"),
                opt_get_int: f!("av_opt_get_int"),
                opt_get_chlayout: f!("av_opt_get_chlayout"),
                chlayout_uninit: f!("av_channel_layout_uninit"),
            });
        }
        Err("FFmpeg (libavcodec.so.59–62) v obraze nie je".into())
    }

    fn ffmpeg() -> Result<&'static Ffmpeg, String> {
        static F: OnceLock<Result<Ffmpeg, String>> = OnceLock::new();
        F.get_or_init(nacitaj).as_ref().map_err(Clone::clone)
    }

    /// Dekodér AAC (FFmpeg `aac`) – výstup prekladané f32.
    #[derive(Debug)]
    pub struct DekoderAac {
        ctx: Ukaz,
        paket: Ukaz,
        snimka: Ukaz,
        meno: String,
        /// `aac` alebo `aac_latm`
        kodek: String,
    }

    // SAFETY: objekty FFmpeg patria jednému vlastníkovi (vlákno prehrávača), prístup len cez &mut self
    unsafe impl Send for DekoderAac {}

    impl DekoderAac {
        /// Nový dekodér s konfiguráciou `AudioSpecificConfig` (MP4 esds, Matroska CodecPrivate); prázdna =
        /// rámce ADTS s hlavičkou (MPEG-TS, rádiá).
        pub fn novy(konfiguracia: &[u8]) -> Result<DekoderAac, String> {
            DekoderAac::otvor(c"aac", Some(konfiguracia))
        }

        /// Dekodér `aac_latm` pre rámce LOAS (MPEG-TS `stream_type` 0x11) – konfigurácia je v toku.
        pub fn novy_latm() -> Result<DekoderAac, String> {
            DekoderAac::otvor(c"aac_latm", None)
        }

        fn otvor(meno_kodeku: &std::ffi::CStr, konfiguracia: Option<&[u8]>) -> Result<DekoderAac, String> {
            let f = ffmpeg()?;
            let kod = meno_kodeku.to_string_lossy();
            // SAFETY: postup podľa dokumentácie libavcodec; každý objekt sa pri chybe uvoľní
            unsafe {
                let kodek = (f.find_decoder_by_name)(meno_kodeku.as_ptr());
                if kodek.is_null() {
                    return Err(format!("{}: dekodér {kod} nie je", f.meno));
                }
                let mut ctx = (f.alloc_context3)(kodek);
                if ctx.is_null() {
                    return Err("FFmpeg: nedostatok pamäte".into());
                }
                // bez konfigurácie (LATM) ostane druh a kodek kontextu z alloc_context3
                let r = match konfiguracia {
                    None => 0,
                    Some(konfiguracia) => {
                        let mut par = (f.parameters_alloc)();
                        if par.is_null() {
                            (f.free_context)(&mut ctx);
                            return Err("FFmpeg: nedostatok pamäte".into());
                        }
                        let p = par as *mut ParametreZaciatok;
                        (*p).codec_type = AVMEDIA_TYPE_AUDIO;
                        (*p).codec_id = AV_CODEC_ID_AAC;
                        if !konfiguracia.is_empty() && konfiguracia.len() < 1 << 16 {
                            let e = (f.mallocz)(konfiguracia.len() + VYPLN) as *mut u8;
                            if !e.is_null() {
                                std::ptr::copy_nonoverlapping(konfiguracia.as_ptr(), e, konfiguracia.len());
                                (*p).extradata = e;
                                (*p).extradata_size = konfiguracia.len() as c_int;
                            }
                        }
                        let r = (f.parameters_to_context)(ctx, par);
                        (f.parameters_free)(&mut par);
                        r
                    }
                };
                if r < 0 || (f.open2)(ctx, kodek, std::ptr::null_mut()) < 0 {
                    (f.free_context)(&mut ctx);
                    return Err(format!("{}: dekodér {kod} sa nedá otvoriť ({r})", f.meno));
                }
                let mut paket = (f.packet_alloc)();
                let mut snimka = (f.frame_alloc)();
                if paket.is_null() || snimka.is_null() {
                    (f.packet_free)(&mut paket);
                    (f.frame_free)(&mut snimka);
                    (f.free_context)(&mut ctx);
                    return Err("FFmpeg: nedostatok pamäte".into());
                }
                Ok(DekoderAac { ctx, paket, snimka, meno: f.meno.clone(), kodek: kod.into_owned() })
            }
        }

        pub fn popis(&self) -> String {
            format!("{} (FFmpeg z obrazu, {})", self.kodek, self.meno)
        }

        /// Dekóduje jeden paket; `None` = dekodér zatiaľ nič nevydal.
        pub fn dekoduj(&mut self, data: &[u8]) -> Result<Option<Vzorky>, String> {
            let f = ffmpeg()?;
            if data.is_empty() || data.len() > 1 << 20 {
                return Err("paket AAC prázdny alebo priveľký".into());
            }
            let mut von: Option<Vzorky> = None;
            // SAFETY: paket a snímka patria tomuto dekodéru; dĺžky sa kontrolujú; čítajú sa len začiatky štruktúr
            unsafe {
                if (f.new_packet)(self.paket, data.len() as c_int) < 0 {
                    return Err("FFmpeg: paket sa nedá pripraviť".into());
                }
                let pk = self.paket as *mut PaketZaciatok;
                std::ptr::copy_nonoverlapping(data.as_ptr(), (*pk).data, data.len());
                let r = (f.send_packet)(self.ctx, self.paket);
                (f.packet_unref)(self.paket);
                if r < 0 && r != AVERROR_EAGAIN {
                    return Err(format!("AAC: chybný paket ({r})"));
                }
                loop {
                    let r = (f.receive_frame)(self.ctx, self.snimka);
                    if r == AVERROR_EAGAIN || r == AVERROR_EOF {
                        break;
                    }
                    if r < 0 {
                        return Err(format!("AAC: dekódovanie ({r})"));
                    }
                    let s = &*(self.snimka as *const SnimkaZaciatok);
                    let mut ar = 0i64;
                    (f.opt_get_int)(self.ctx, c"ar".as_ptr(), 0, &mut ar);
                    let mut l = RozlozenieC { order: 0, nb_channels: 0, u: 0, opaque: std::ptr::null_mut() };
                    let kanalov = if (f.opt_get_chlayout)(self.ctx, c"ch_layout".as_ptr(), 0, &mut l) >= 0 {
                        let k = l.nb_channels;
                        (f.chlayout_uninit)(&mut l);
                        k
                    } else {
                        0
                    };
                    let n = s.nb_samples.max(0) as usize;
                    if !(1..=8).contains(&kanalov) || !(1000..=384_000).contains(&ar) || n > 1 << 16 {
                        (f.frame_unref)(self.snimka);
                        return Err(format!(
                            "AAC: neočakávaný výstup ({ar} Hz, {kanalov} kanálov, {n} rámcov)"
                        ));
                    }
                    let k = kanalov as usize;
                    let v = von.get_or_insert_with(|| Vzorky {
                        frekvencia: ar as u32,
                        kanalov: k as u8,
                        data: Vec::with_capacity(n * k),
                    });
                    if v.kanalov as usize != k || v.frekvencia != ar as u32 {
                        (f.frame_unref)(self.snimka);
                        return Err("AAC: zmena formátu uprostred paketu".into());
                    }
                    match s.format {
                        AV_SAMPLE_FMT_FLTP => {
                            let roviny: Vec<&[f32]> = (0..k)
                                .map(|c| std::slice::from_raw_parts(*s.extended_data.add(c) as *const f32, n))
                                .collect();
                            for i in 0..n {
                                for r in &roviny {
                                    v.data.push(r[i]);
                                }
                            }
                        }
                        AV_SAMPLE_FMT_FLT => {
                            let d = std::slice::from_raw_parts(*s.extended_data as *const f32, n * k);
                            v.data.extend_from_slice(d);
                        }
                        x => {
                            (f.frame_unref)(self.snimka);
                            return Err(format!("AAC: formát vzoriek {x} (čakal sa f32)"));
                        }
                    }
                    (f.frame_unref)(self.snimka);
                }
            }
            Ok(von)
        }

        /// Po posune: zabudnúť stav dekodéra.
        pub fn reset(&mut self) {
            if let Ok(f) = ffmpeg() {
                // SAFETY: kontext patrí tomuto dekodéru
                unsafe { (f.flush_buffers)(self.ctx) };
            }
        }
    }

    impl Drop for DekoderAac {
        fn drop(&mut self) {
            if let Ok(f) = ffmpeg() {
                // SAFETY: objekty vytvoril tento dekodér, uvoľnia sa raz
                unsafe {
                    (f.packet_free)(&mut self.paket);
                    (f.frame_free)(&mut self.snimka);
                    (f.free_context)(&mut self.ctx);
                }
            }
        }
    }
}
