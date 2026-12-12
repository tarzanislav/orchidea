//! **Profil schopností zariadenia** (`PUT /devices/{id}/capabilities`) – srdce priameho prehrávania: podľa neho
//! server rozhodne, či súbor pošle bez zmeny, zmení len kontajner (remux do HLS fMP4) alebo prekóduje či
//! vygeneruje zvuk. Server **video neprekóduje** – čo krabička nedekóduje, sa neprehrá. Preto musí byť profil
//! pravdivý: dekodéry dodá volajúci (LÝRA, KLÍČ) podľa toho, čo krabička naozaj má; tento balík dosku nezisťuje.
//!
//! Mená kodekov sú ako v ffprobe (`hevc`, `h264`, `aac`, `ac3`, `eac3`, `flac`, `opus` …), malými písmenami.

use orchidea_media::json::Json;

/// Predvolené meno prehrávača v profile. **\[H\]** Popis rozhrania vymenúva mená známych implementácií (medzi nimi
/// `mpv`); či server prijme aj iné meno (napr. vlastné meno LÝRY), overí až skúšobné pripojenie – dovtedy `mpv`
/// (LÝRA sa správa ako mpv: prehrá kontajnery a kodeky, ktoré profil uvádza).
pub const PREDVOLENY_PREHRAVAC: &str = "mpv";

/// Dekodér obrazu: kodek a najväčší obraz, ktorý zvládne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoSchopnost {
    pub kodek: String,
    pub max_sirka: u32,
    pub max_vyska: u32,
    pub max_bitova_hlbka: u32,
    /// formáty HDR, ktoré zariadenie zobrazí (alebo prevedie na SDR), napr. `hdr10`, `hlg`
    pub hdr: Vec<String>,
    /// profily Dolby Vision – prázdne (DV profil 5 bez vrstvy HDR10 LÝRA neprehrá)
    pub dv_profily: Vec<u32>,
}

/// Dekodér zvuku: kodek a najviac kanálov.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZvukSchopnost {
    pub kodek: String,
    pub max_kanalov: u32,
}

/// Titulky, ktoré prehrávač vykreslí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitulkySchopnost {
    /// prehrávač vie čítať titulky vložené v kontajneri; `false` = server ich pošle ako samostatný súbor
    /// (predvolené – **\[H\]** vložené titulky LÝRA zatiaľ nečíta)
    pub vlozene: bool,
    /// textové formáty (`render_text`) – predvolené `webvtt`, `srt`, `ass`
    pub text: Vec<String>,
    /// obrazové formáty (`render_image`) – `pgs`, `dvb`, `vobsub`; predvolené žiadne
    pub obraz: Vec<String>,
}

/// Profil schopností zariadenia – staviteľ. Predvolené: prehrávač `mpv`, kontajnery `mkv`, `mp4`, `webm`, `ts`,
/// textové titulky `webvtt`, `srt`, `ass`, doručenie priamo aj HLS, bez obmedzenia dátového toku; dekodéry
/// obrazu a zvuku žiadne (pridá ich volajúci podľa krabičky).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schopnosti {
    /// `player`
    pub prehravac: String,
    /// `containers`
    pub kontajnery: Vec<String>,
    pub video: Vec<VideoSchopnost>,
    pub zvuk: Vec<ZvukSchopnost>,
    /// `audio_passthrough` – kodeky, ktoré idú bez dekódovania do televízora alebo zosilňovača (HDMI)
    pub priechod_zvuku: Vec<String>,
    pub titulky: TitulkySchopnost,
    /// `delivery.direct` – súbor bez zmeny cez HTTP s rozsahmi
    pub priamo: bool,
    /// `delivery.hls` – HLS fMP4 (remux, prekódovaný zvuk)
    pub hls: bool,
    /// `max_bitrate` v b/s – podľa merania siete; `None` = bez obmedzenia
    pub max_bitrate: Option<u64>,
}

impl Default for Schopnosti {
    fn default() -> Self {
        Schopnosti::nove()
    }
}

fn meno_kodeku(k: &str) -> String {
    k.trim().to_ascii_lowercase()
}

impl Schopnosti {
    /// Profil s predvolenými hodnotami (pozri [`Schopnosti`]).
    pub fn nove() -> Schopnosti {
        Schopnosti {
            prehravac: PREDVOLENY_PREHRAVAC.to_string(),
            kontajnery: ["mkv", "mp4", "webm", "ts"].map(String::from).to_vec(),
            video: Vec::new(),
            zvuk: Vec::new(),
            priechod_zvuku: Vec::new(),
            titulky: TitulkySchopnost {
                vlozene: false,
                text: ["webvtt", "srt", "ass"].map(String::from).to_vec(),
                obraz: Vec::new(),
            },
            priamo: true,
            hls: true,
            max_bitrate: None,
        }
    }

    /// Meno prehrávača (`player`).
    pub fn prehravac(mut self, meno: &str) -> Self {
        self.prehravac = meno.trim().to_string();
        self
    }

    /// Kontajnery, ktoré prehrávač otvorí (nahradí predvolené).
    pub fn kontajnery(mut self, k: &[&str]) -> Self {
        self.kontajnery = k.iter().map(|x| meno_kodeku(x)).collect();
        self
    }

    /// Dekodér obrazu; ten istý kodek znova nahradí predošlý záznam.
    pub fn video(mut self, kodek: &str, max_sirka: u32, max_vyska: u32, max_bitova_hlbka: u32) -> Self {
        let kodek = meno_kodeku(kodek);
        self.video.retain(|v| v.kodek != kodek);
        self.video.push(VideoSchopnost {
            kodek,
            max_sirka,
            max_vyska,
            max_bitova_hlbka,
            hdr: Vec::new(),
            dv_profily: Vec::new(),
        });
        self
    }

    /// Formáty HDR pre už pridaný dekodér obrazu `kodek` (inak sa nič nezmení).
    pub fn hdr(mut self, kodek: &str, formaty: &[&str]) -> Self {
        let kodek = meno_kodeku(kodek);
        if let Some(v) = self.video.iter_mut().find(|v| v.kodek == kodek) {
            v.hdr = formaty.iter().map(|f| meno_kodeku(f)).collect();
        }
        self
    }

    /// Dekodér zvuku; ten istý kodek znova nahradí predošlý záznam.
    pub fn zvuk(mut self, kodek: &str, max_kanalov: u32) -> Self {
        let kodek = meno_kodeku(kodek);
        self.zvuk.retain(|z| z.kodek != kodek);
        self.zvuk.push(ZvukSchopnost { kodek, max_kanalov });
        self
    }

    /// Kodek zvuku, ktorý ide bez dekódovania cez HDMI (priechod).
    pub fn priechod(mut self, kodek: &str) -> Self {
        let kodek = meno_kodeku(kodek);
        if !self.priechod_zvuku.contains(&kodek) {
            self.priechod_zvuku.push(kodek);
        }
        self
    }

    /// Obrazové titulky, ktoré prehrávač vykreslí (`pgs`, `dvb`, `vobsub`).
    pub fn titulky_obraz(mut self, formaty: &[&str]) -> Self {
        self.titulky.obraz = formaty.iter().map(|f| meno_kodeku(f)).collect();
        self
    }

    /// Najväčší dátový tok v b/s (meranie siete); `None` = bez obmedzenia.
    pub fn max_bitrate(mut self, b: Option<u64>) -> Self {
        self.max_bitrate = b;
        self
    }

    /// Profil ako JSON pre server.
    pub fn json(&self) -> Json {
        let texty = |v: &[String]| Json::Pole(v.iter().map(|t| Json::from(t.as_str())).collect());
        let video = self
            .video
            .iter()
            .map(|v| {
                Json::Objekt(vec![
                    ("codec".into(), v.kodek.as_str().into()),
                    ("max_width".into(), v.max_sirka.into()),
                    ("max_height".into(), v.max_vyska.into()),
                    ("max_bit_depth".into(), v.max_bitova_hlbka.into()),
                    ("hdr".into(), texty(&v.hdr)),
                    ("dv_profiles".into(), Json::Pole(v.dv_profily.iter().map(|&p| p.into()).collect())),
                ])
            })
            .collect();
        let zvuk = self
            .zvuk
            .iter()
            .map(|z| {
                Json::Objekt(vec![
                    ("codec".into(), z.kodek.as_str().into()),
                    ("max_channels".into(), z.max_kanalov.into()),
                ])
            })
            .collect();
        Json::Objekt(vec![
            ("player".into(), self.prehravac.as_str().into()),
            ("containers".into(), texty(&self.kontajnery)),
            ("video".into(), Json::Pole(video)),
            ("audio".into(), Json::Pole(zvuk)),
            ("audio_passthrough".into(), texty(&self.priechod_zvuku)),
            (
                "subtitles".into(),
                Json::Objekt(vec![
                    ("embedded".into(), self.titulky.vlozene.into()),
                    ("render_text".into(), texty(&self.titulky.text)),
                    ("render_image".into(), texty(&self.titulky.obraz)),
                ]),
            ),
            (
                "delivery".into(),
                Json::Objekt(vec![("direct".into(), self.priamo.into()), ("hls".into(), self.hls.into())]),
            ),
            ("max_bitrate".into(), self.max_bitrate.map_or(Json::Null, Json::from)),
        ])
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn predvoleny_profil() {
        assert_eq!(
            Schopnosti::nove().json().zapis(),
            r#"{"player":"mpv","containers":["mkv","mp4","webm","ts"],"video":[],"audio":[],"audio_passthrough":[],"subtitles":{"embedded":false,"render_text":["webvtt","srt","ass"],"render_image":[]},"delivery":{"direct":true,"hls":true},"max_bitrate":null}"#
        );
    }

    #[test]
    fn profil_krabicky() {
        // napr. RPi 3 B+: HEVC 8/10 b do 1080p (náš dekodér), H.264 do 1080p (hardvér); zvuk bez AAC
        let s = Schopnosti::nove()
            .video("HEVC", 1920, 1080, 10)
            .video("h264", 1920, 1080, 8)
            .video("h264", 1920, 1088, 8)
            .hdr("hevc", &["HDR10"])
            .hdr("vp9", &["hlg"])
            .zvuk("flac", 8)
            .zvuk("opus", 2)
            .zvuk("ac3", 6)
            .priechod("eac3")
            .priechod("eac3")
            .titulky_obraz(&["pgs"])
            .max_bitrate(Some(40_000_000))
            .prehravac("lyra");
        assert_eq!(s.video.len(), 2, "ten istý kodek sa nahradí");
        assert_eq!(s.video[1].max_vyska, 1088);
        assert_eq!(s.video[0].hdr, ["hdr10"]);
        assert_eq!(s.priechod_zvuku, ["eac3"]);
        let j = orchidea_media::json::rozober(s.json().zapis().as_bytes()).unwrap();
        assert_eq!(j.kluc("player").and_then(Json::text).as_deref(), Some("lyra"));
        assert_eq!(j.kluc("max_bitrate").and_then(Json::cele), Some(40_000_000));
        let v = &j.kluc("video").unwrap().prvky()[0];
        assert_eq!(v.kluc("codec").and_then(Json::text).as_deref(), Some("hevc"));
        assert_eq!(v.kluc("max_bit_depth").and_then(Json::cele), Some(10));
        assert_eq!(v.kluc("dv_profiles").map(|p| p.prvky().len()), Some(0));
        assert_eq!(j.kluc("audio").unwrap().prvky().len(), 3);
        let t = j.kluc("subtitles").unwrap();
        assert_eq!(t.kluc("render_image").unwrap().prvky()[0].text().as_deref(), Some("pgs"));
    }

    /// **H229:** E-AC-3 dekódovaný krabičkou (nie priechod) – v `audio` do 8 kanálov, `audio_passthrough` prázdny;
    /// server potom pošle súbor s E-AC-3 priamo (bez `audio_transcode`).
    #[test]
    fn h229_eac3_v_profile() {
        let s = Schopnosti::nove().zvuk("aac", 8).zvuk("ac3", 6).zvuk("EAC3", 8);
        assert!(s.zvuk.contains(&ZvukSchopnost { kodek: "eac3".into(), max_kanalov: 8 }));
        assert!(s.priechod_zvuku.is_empty());
        assert!(s.json().zapis().contains(
            r#""audio":[{"codec":"aac","max_channels":8},{"codec":"ac3","max_channels":6},{"codec":"eac3","max_channels":8}],"audio_passthrough":[]"#
        ));
    }
}
