//! **Tabuľka vlastností a volieb** – mená, typy a druh (voľba / len na čítanie / zápis s činnosťou) podľa
//! dokumentácie mpv (DOCS/man/options.rst, input.rst) v rozsahu, ktorý používa media_kit (inventár #23 §3) a bežní
//! klienti. Voľby a vlastnosti sú v mpv jeden priestor mien (`options/<meno>` = `<meno>`).
//!
//! Neznáme meno pri **zápise** sa uloží a zapíše do záznamu (aplikácia môže používať „únikové“ rozhranie, §3.7 –
//! jedno spustenie ukáže skutočnú množinu), pri **čítaní** dá `MPV_ERROR_PROPERTY_NOT_FOUND`.

use crate::hodnota::{Hodnota, Typ};

/// Čo robí zápis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    /// Voľba – hodnota sa uloží (prehrávač ju prečíta pri ďalšom súbore alebo hneď).
    Volba,
    /// Len na čítanie (počíta prehrávač).
    Citanie,
    /// Zápis spustí činnosť prehrávača (pauza, posun, výber položky zoznamu, rýchlosť …).
    Cinnost,
}

/// Popis jednej vlastnosti.
#[derive(Debug, Clone, Copy)]
pub struct Popis {
    pub meno: &'static str,
    pub typ: Typ,
    pub druh: Druh,
}

const fn v(meno: &'static str, typ: Typ) -> Popis {
    Popis { meno, typ, druh: Druh::Volba }
}
const fn c(meno: &'static str, typ: Typ) -> Popis {
    Popis { meno, typ, druh: Druh::Citanie }
}
const fn a(meno: &'static str, typ: Typ) -> Popis {
    Popis { meno, typ, druh: Druh::Cinnost }
}

const ANO_NIE: Typ = Typ::Volba(&["yes", "no"]);
const STOPA: Typ = Typ::VolbaAleboCislo(&["auto", "no"]);
const OPAKOVANIE: Typ = Typ::VolbaAleboCislo(&["inf", "no", "yes", "force"]);
const CAS: Typ = Typ::CasAleboVolba(&["none"]);

/// Známe vlastnosti a voľby.
pub static TABULKA: &[Popis] = &[
    // --- prehrávanie (zápis = činnosť)
    a("pause", Typ::Priznak),
    a("time-pos", Typ::Desatinne),
    a("percent-pos", Typ::Desatinne),
    a("playlist-pos", Typ::Cislo),
    a("speed", Typ::Desatinne),
    a("vid", STOPA),
    a("aid", STOPA),
    a("sid", STOPA),
    a("secondary-sid", STOPA),
    a("video", STOPA),
    a("audio", STOPA),
    a("sub", STOPA),
    // --- voľby, ktoré prehrávač používa
    v("volume", Typ::Desatinne),
    v("volume-max", Typ::Desatinne),
    v("mute", Typ::Priznak),
    v("keep-open", Typ::Volba(&["yes", "no", "always"])),
    v("idle", Typ::Volba(&["yes", "no", "once"])),
    v("loop-file", OPAKOVANIE),
    v("loop", OPAKOVANIE),
    v("loop-playlist", OPAKOVANIE),
    v("start", CAS),
    v("end", CAS),
    v("hr-seek", Typ::Volba(&["yes", "no", "absolute", "default", "always"])),
    v("http-header-fields", Typ::Uzol),
    v("user-agent", Typ::Text),
    v("referrer", Typ::Text),
    v("network-timeout", Typ::Desatinne),
    v("hwdec", Typ::Text),
    v("vo", Typ::Text),
    v("ao", Typ::Text),
    v("audio-device", Typ::Text),
    // H98: `sw` – vlastný softvérový dekodér HEVC a H.264 (vlákno B), `auto` ho použije, keď V4L2 kodek nevie
    v("lyra-dekoder", Typ::Volba(&["auto", "v4l2", "sw", "skuska", "prazdny"])),
    // AAC dočasne cez FFmpeg z obrazu (vlastník 2. 12.): auto = ak je libavcodec, no = nikdy
    v("lyra-aac", Typ::Volba(&["auto", "no"])),
    // --- voľby bez účinku v LÝRE (uložia sa; media_kit ich nastavuje, §3.2)
    v("audio-display", ANO_NIE),
    v("scale", Typ::Text),
    v("dscale", Typ::Text),
    v("cscale", Typ::Text),
    v("dither", Typ::Text),
    v("correct-downscaling", Typ::Priznak),
    v("linear-downscaling", Typ::Priznak),
    v("sigmoid-upscaling", Typ::Priznak),
    v("hdr-compute-peak", Typ::Text),
    v("cache", Typ::Text),
    v("cache-on-disk", Typ::Priznak),
    v("cache-secs", Typ::Desatinne),
    v("hr-seek-framedrop", Typ::Priznak),
    v("subs-fallback", Typ::Text),
    v("subs-with-matching-audio", Typ::Text),
    v("osc", Typ::Priznak),
    v("osd-level", Typ::Cislo),
    v("title", Typ::Text),
    v("demuxer-max-bytes", Typ::Text),
    v("demuxer-max-back-bytes", Typ::Text),
    v("demuxer-lavf-o", Typ::Text),
    v("demuxer-readahead-secs", Typ::Desatinne),
    v("sub-ass", Typ::Priznak),
    // --- titulky (kreslenie a čas – crate::titulky)
    v("sub-visibility", Typ::Priznak),
    v("secondary-sub-visibility", Typ::Priznak),
    v("sub-delay", Typ::Desatinne),
    v("sub-scale", Typ::Desatinne),
    v("sub-pos", Typ::Desatinne),
    v("sub-auto", Typ::Text),
    v("video-sync", Typ::Text),
    v("video-timing-offset", Typ::Desatinne),
    v("audio-pitch-correction", Typ::Priznak),
    v("af", Typ::Text),
    v("vf", Typ::Text),
    v("terminal", Typ::Priznak),
    v("msg-level", Typ::Text),
    v("config", Typ::Priznak),
    v("input-default-bindings", Typ::Priznak),
    v("input-vo-keyboard", Typ::Priznak),
    v("force-window", Typ::Text),
    v("ytdl", Typ::Priznak),
    v("tls-verify", Typ::Priznak),
    v("audio-channels", Typ::Text),
    v("audio-samplerate", Typ::Cislo),
    v("audio-exclusive", Typ::Priznak),
    v("gpu-context", Typ::Text),
    v("gpu-api", Typ::Text),
    v("opengl-es", Typ::Text),
    v("profile", Typ::Text),
    v("framedrop", Typ::Text),
    v("deinterlace", Typ::Text),
    v("prefetch-playlist", Typ::Priznak),
    v("save-position-on-quit", Typ::Priznak),
    v("screenshot-format", Typ::Text),
    // --- len na čítanie
    c("idle-active", Typ::Priznak),
    c("core-idle", Typ::Priznak),
    c("paused-for-cache", Typ::Priznak),
    c("eof-reached", Typ::Priznak),
    c("seeking", Typ::Priznak),
    c("seekable", Typ::Priznak),
    c("partially-seekable", Typ::Priznak),
    c("duration", Typ::Desatinne),
    c("time-remaining", Typ::Desatinne),
    c("playtime-remaining", Typ::Desatinne),
    c("time-start", Typ::Desatinne),
    c("demuxer-cache-time", Typ::Desatinne),
    c("demuxer-cache-duration", Typ::Desatinne),
    c("cache-buffering-state", Typ::Cislo),
    c("playlist-playing-pos", Typ::Cislo),
    c("playlist-count", Typ::Cislo),
    c("playlist", Typ::Uzol),
    c("path", Typ::Text),
    c("filename", Typ::Text),
    c("stream-open-filename", Typ::Text),
    c("media-title", Typ::Text),
    c("file-format", Typ::Text),
    c("file-size", Typ::Cislo),
    c("track-list", Typ::Uzol),
    c("current-tracks", Typ::Uzol),
    c("chapter-list", Typ::Uzol),
    c("chapters", Typ::Cislo),
    c("metadata", Typ::Uzol),
    c("video-params", Typ::Uzol),
    c("video-out-params", Typ::Uzol),
    c("video-dec-params", Typ::Uzol),
    c("audio-params", Typ::Uzol),
    c("audio-out-params", Typ::Uzol),
    c("width", Typ::Cislo),
    c("height", Typ::Cislo),
    c("dwidth", Typ::Cislo),
    c("dheight", Typ::Cislo),
    c("video-codec", Typ::Text),
    c("video-format", Typ::Text),
    c("audio-codec", Typ::Text),
    c("audio-codec-name", Typ::Text),
    c("container-fps", Typ::Desatinne),
    c("estimated-vf-fps", Typ::Desatinne),
    c("estimated-frame-count", Typ::Cislo),
    c("estimated-frame-number", Typ::Cislo),
    c("frame-drop-count", Typ::Cislo),
    c("decoder-frame-drop-count", Typ::Cislo),
    c("vo-configured", Typ::Priznak),
    c("audio-bitrate", Typ::Desatinne),
    c("video-bitrate", Typ::Desatinne),
    c("hwdec-current", Typ::Text),
    c("decoder-list", Typ::Uzol),
    c("audio-device-list", Typ::Uzol),
    c("sub-text", Typ::Text),
    c("secondary-sub-text", Typ::Text),
    c("sub-start", Typ::Desatinne),
    c("sub-end", Typ::Desatinne),
    c("mpv-version", Typ::Text),
    c("ffmpeg-version", Typ::Text),
    c("lyra-verzia", Typ::Text),
    c("lyra-snimok", Typ::Cislo),
];

pub fn popis(meno: &str) -> Option<&'static Popis> {
    TABULKA.iter().find(|p| p.meno == meno)
}

/// Verzia knižnice pre človeka (dátum a čas zostavenia, odtlačok v zátvorke – build.rs).
pub const VERZIA: &str = env!("LYRA_VERZIA");

/// Značka verzie v knižnici pre spúšťač hybridu (R426, dohoda F): `ORCHIDEA-LYRA-VERZIA: …` ukončená nulou.
/// Je to statický reťazec v .rodata; vlastnosť `lyra-verzia` ho číta, takže ho zostavenie nikdy nezahodí.
pub static ZNACKA_VERZIE: &str = concat!("ORCHIDEA-LYRA-VERZIA: ", env!("LYRA_VERZIA"), "\0");

/// Zoznam dekodérov (`decoder-list`): media_kit vyžaduje položku s `codec = "h264"` (inventár §1 bod 8).
pub fn zoznam_dekoderov() -> Hodnota {
    let d = |codec: &str, driver: &str, popis: &str| {
        Hodnota::mapa([
            ("codec", Hodnota::text(codec)),
            ("driver", Hodnota::text(driver)),
            ("description", Hodnota::text(popis)),
        ])
    };
    Hodnota::Pole(vec![
        d("h264", "h264_v4l2m2m", "H.264 – hardvérový dekodér V4L2 (LÝRA)"),
        d("hevc", "hevc_v4l2m2m", "HEVC – hardvérový dekodér V4L2 (LÝRA)"),
        d("flac", "flac", "FLAC (LÝRA)"),
        d("opus", "opus", "Opus (LÝRA)"),
        d("mp3", "mp3", "MPEG audio vrstva 3 (LÝRA)"),
        d("mp2", "mp2", "MPEG audio vrstva 2 (LÝRA)"),
        d("ac3", "ac3", "AC-3 (LÝRA)"),
        d("eac3", "eac3", "E-AC-3 (LÝRA)"),
        d("pcm_s16le", "pcm_s16le", "PCM (LÝRA)"),
    ])
}

/// Počiatočné hodnoty (predvoľby libmpv: `idle=yes`, bez konfiguračných súborov – client.h, inventár §3.1).
pub fn predvolene() -> Vec<(&'static str, Hodnota)> {
    let t = |x: &str| Hodnota::text(x);
    vec![
        ("pause", Hodnota::Priznak(false)),
        ("speed", Hodnota::Desatinne(1.0)),
        ("volume", Hodnota::Desatinne(100.0)),
        ("volume-max", Hodnota::Desatinne(130.0)),
        ("mute", Hodnota::Priznak(false)),
        ("vid", t("auto")),
        ("aid", t("auto")),
        ("sid", t("auto")),
        ("secondary-sid", t("no")),
        ("keep-open", t("no")),
        ("idle", t("yes")),
        ("loop-file", t("no")),
        ("loop-playlist", t("no")),
        ("start", t("none")),
        ("end", t("none")),
        ("hr-seek", t("default")),
        ("http-header-fields", Hodnota::Pole(Vec::new())),
        ("user-agent", t("libmpv")),
        ("referrer", t("")),
        ("network-timeout", Hodnota::Desatinne(60.0)),
        ("hwdec", t("no")),
        ("vo", t("")),
        ("ao", t("")),
        ("audio-device", t("auto")),
        ("lyra-dekoder", t("auto")),
        ("lyra-aac", t("auto")),
        ("terminal", Hodnota::Priznak(false)),
        ("config", Hodnota::Priznak(false)),
        ("osc", Hodnota::Priznak(false)),
        ("idle-active", Hodnota::Priznak(true)),
        ("core-idle", Hodnota::Priznak(true)),
        ("paused-for-cache", Hodnota::Priznak(false)),
        ("eof-reached", Hodnota::Nic),
        ("seeking", Hodnota::Priznak(false)),
        ("seekable", Hodnota::Nic),
        ("partially-seekable", Hodnota::Nic),
        ("duration", Hodnota::Nic),
        ("time-pos", Hodnota::Nic),
        ("percent-pos", Hodnota::Nic),
        ("time-remaining", Hodnota::Nic),
        ("playtime-remaining", Hodnota::Nic),
        ("time-start", Hodnota::Nic),
        ("demuxer-cache-time", Hodnota::Nic),
        ("demuxer-cache-duration", Hodnota::Nic),
        ("cache-buffering-state", Hodnota::Nic),
        ("playlist-playing-pos", Hodnota::Cislo(-1)),
        ("playlist-pos", Hodnota::Cislo(-1)),
        ("playlist-count", Hodnota::Cislo(0)),
        ("playlist", Hodnota::Pole(Vec::new())),
        ("path", Hodnota::Nic),
        ("filename", Hodnota::Nic),
        ("stream-open-filename", Hodnota::Nic),
        ("media-title", Hodnota::Nic),
        ("file-format", Hodnota::Nic),
        ("file-size", Hodnota::Nic),
        ("track-list", Hodnota::Pole(Vec::new())),
        ("current-tracks", Hodnota::Mapa(Vec::new())),
        ("chapter-list", Hodnota::Pole(Vec::new())),
        ("chapters", Hodnota::Nic),
        ("metadata", Hodnota::Nic),
        ("video-params", Hodnota::Nic),
        ("video-out-params", Hodnota::Nic),
        ("video-dec-params", Hodnota::Nic),
        ("audio-params", Hodnota::Nic),
        ("audio-out-params", Hodnota::Nic),
        ("width", Hodnota::Nic),
        ("height", Hodnota::Nic),
        ("dwidth", Hodnota::Nic),
        ("dheight", Hodnota::Nic),
        ("video-codec", Hodnota::Nic),
        ("video-format", Hodnota::Nic),
        ("audio-codec", Hodnota::Nic),
        ("audio-codec-name", Hodnota::Nic),
        ("container-fps", Hodnota::Nic),
        ("estimated-vf-fps", Hodnota::Nic),
        ("estimated-frame-count", Hodnota::Nic),
        ("estimated-frame-number", Hodnota::Nic),
        ("frame-drop-count", Hodnota::Nic),
        ("decoder-frame-drop-count", Hodnota::Nic),
        ("vo-configured", Hodnota::Priznak(false)),
        ("audio-bitrate", Hodnota::Nic),
        ("video-bitrate", Hodnota::Nic),
        ("hwdec-current", Hodnota::Nic),
        ("decoder-list", zoznam_dekoderov()),
        (
            "audio-device-list",
            Hodnota::Pole(vec![Hodnota::mapa([
                ("name", t("auto")),
                ("description", t("Predvolené zariadenie (LÝRA – zatiaľ bez zvukového výstupu)")),
            ])]),
        ),
        ("sub-text", Hodnota::Nic),
        ("secondary-sub-text", Hodnota::Nic),
        ("sub-start", Hodnota::Nic),
        ("sub-end", Hodnota::Nic),
        ("sub-visibility", Hodnota::Priznak(true)),
        ("secondary-sub-visibility", Hodnota::Priznak(true)),
        ("sub-delay", Hodnota::Desatinne(0.0)),
        ("sub-scale", Hodnota::Desatinne(1.0)),
        ("sub-pos", Hodnota::Desatinne(100.0)),
        ("mpv-version", Hodnota::Text(format!("mpv 0.40.0 (ORCHIDEA LÝRA {VERZIA})"))),
        ("ffmpeg-version", t("bez FFmpeg (ORCHIDEA LÝRA)")),
        // verzia priamo zo značky (bez ďalšieho výskytu predpony v knižnici – spúšťač berie prvý výskyt)
        ("lyra-verzia", t(ZNACKA_VERZIE.trim_end_matches('\0').split_once(": ").map_or("", |x| x.1))),
        ("lyra-snimok", Hodnota::Cislo(0)),
    ]
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn tabulka_bez_dvojitych_mien_a_predvolene_su_zname() {
        let mut m: Vec<&str> = TABULKA.iter().map(|p| p.meno).collect();
        m.sort();
        let n = m.len();
        m.dedup();
        assert_eq!(m.len(), n, "dvojité meno v tabuľke");
        for (meno, h) in predvolene() {
            let p = popis(meno).unwrap_or_else(|| panic!("predvolená hodnota bez popisu: {meno}"));
            if h != Hodnota::Nic {
                assert_eq!(h.clone().podla_typu(p.typ).as_ref(), Ok(&h), "{meno}: typ predvolenej hodnoty");
            }
        }
        assert!(ZNACKA_VERZIE.starts_with("ORCHIDEA-LYRA-VERZIA: ") && ZNACKA_VERZIE.ends_with('\0'));
        let dek = zoznam_dekoderov();
        let Hodnota::Pole(p) = &dek else { panic!() };
        assert!(p.iter().any(|d| d.kluc("codec") == Some(&Hodnota::text("h264"))));
    }
}
