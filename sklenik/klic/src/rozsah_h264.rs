//! **H322 (A, 18. 12. 2026) – „H.264 vydanie 2005“ v prehrávači** (rozhodnutie vlastníka 18. 12.; podklad H315).
//!
//! Prehrávač pustí do dekodéra H.264 – hardvérového (02 X96 a 01 ODROID: meson-vdec, aj vlastný kodek jadra
//! `sklenik_h264`; RPi: bcm2835-codec) aj softvérového (`h264-dekoder`) – len tok v rozsahu **ITU-T H.264 (03/2005)**:
//! profily Baseline, Main a High, 8 bitov, 4:2:0 (`orchidea_h264::rozsah`, dokument `h264-dekoder/ROZSAH.md`).
//!
//! - **SEI (príloha D) sa do dekodéra neposielajú** – jednotky NAL typu 6 sa z každej prístupovej jednotky
//!   odstránia ešte pred bránou dekodéra; z jednotky sa číta len prvý bajt (hlavička NAL). Mikrokód hardvérového
//!   dekodéra preto SEI nedostane vôbec (ovládač `sklenik_h264` ich ani doteraz nepoužíval). Norma: SEI nie sú
//!   potrebné na výpočet vzoriek (D.1 vydania 03/2005) – obraz je bitovo rovnaký.
//! - **Tok mimo rozsahu** (profil mimo 66/77/100, 10 bitov, nie 4:2:0, VUI s hodnotou, ktorú vydanie 2005 nemá –
//!   napr. prenos PQ 16 a HLG 18, jednotky NAL SVC/MVC 14, 15, 20) sa do dekodéra nepošle vôbec: riadok
//!   `FILM_H264_ROZSAH … vysledok=mimo dovod=…`, pri filme S3 `S3_NEPODPOROVANE kodek=h264 dovod=…` (vlákno S3
//!   ukáže okno detailu s ponukou inej verzie – mechanizmus H309) a film skončí chybou (`FILM_CHYBA`) – nie čierny
//!   obraz ani pád. Rozhoduje sa už z konfigurácie kodeku kontajnera (avcC) pred otvorením obrazovky a dekodéra,
//!   inak pri prvej sade v toku.
//! - Riadok na overenie na krabičke: `FILM_H264_ROZSAH cast=start …` pri prvej sade a `cast=koniec …` pred
//!   `FILM_VYSLEDOK` (`sei_preskocene` = koľko jednotiek SEI sa do dekodéra neposlalo).

use orchidea_h264::rozsah::{Mimo, Plot};

/// Rozsah H.264 jedného filmu (stav plotu a riadky záznamu).
#[derive(Debug, Clone, Default)]
pub struct RozsahFilmu {
    plot: Plot,
    /// film zo servera S3 – pri toku mimo rozsahu aj riadok pre vlákno S3 ([`riadok_s3`])
    s3: bool,
    /// odkiaľ bola prvá sekvenčná sada: `konfiguracia` (avcC kontajnera) alebo `tok`
    zdroj: Option<&'static str>,
    /// riadok `cast=start` už bol
    hlaseny: bool,
}

impl RozsahFilmu {
    /// `s3` = film zo servera S3 (pri toku mimo rozsahu aj riadok [`riadok_s3`]).
    pub fn novy(s3: bool) -> RozsahFilmu {
        RozsahFilmu { s3, ..RozsahFilmu::default() }
    }

    /// Konfigurácia kodeku z kontajnera (Matroska `CodecPrivate`, MP4 `avcC` – ISO/IEC 14496-15, alebo Annex B).
    /// `Ok(Some(riadok))` = sady v rozsahu, riadok `FILM_H264_ROZSAH cast=start`; `Ok(None)` = bez sady (MPEG-TS) –
    /// rozhodne prvá sada v toku; `Err` = mimo rozsahu. Poškodená konfigurácia rozsah neurčuje (rozhodne tok).
    pub fn konfiguracia(&mut self, k: &[u8]) -> Result<Option<String>, Mimo> {
        let Ok(mut sady) = orchidea_media::r5::avcc(k).map(|x| x.sady) else { return Ok(None) };
        if let Err(m) = self.plot.prepusti(&mut sady) {
            self.zdroj.get_or_insert("konfiguracia");
            return Err(m);
        }
        Ok(self.start("konfiguracia"))
    }

    /// Paket videa (prístupová jednotka Annex B) pred bránou a dekodérom: SEI preč, jednotky NAL a sady v rozsahu.
    /// `Ok(Some(riadok))` = prvá sada filmu (riadok `cast=start`), `Err` = tok mimo rozsahu – paket nesmie ísť ďalej.
    pub fn paket(&mut self, au: &mut Vec<u8>) -> Result<Option<String>, Mimo> {
        if let Err(m) = self.plot.prepusti(au) {
            self.zdroj.get_or_insert("tok");
            return Err(m);
        }
        Ok(self.start("tok"))
    }

    fn start(&mut self, zdroj: &'static str) -> Option<String> {
        if self.hlaseny || self.plot.sps.is_none() {
            return None;
        }
        self.hlaseny = true;
        self.zdroj.get_or_insert(zdroj);
        Some(self.riadok("start", None))
    }

    /// `FILM_H264_ROZSAH cast=<start|koniec> zdroj=… profil=… obmedzenia=… uroven=… bity=… farba=… vui=p/t/m
    /// vui_ok=ano|nie sei_preskocene=… sps_overenych=… vysledok=ok|mimo [dovod=…] (H322)`.
    fn riadok(&self, cast: &str, mimo: Option<&Mimo>) -> String {
        let s = self.plot.sps;
        let pole = |f: &dyn Fn(&orchidea_h264::rozsah::SuhrnSps) -> String| s.as_ref().map_or("?".into(), f);
        let vui_ok = match mimo {
            Some(Mimo::Vui { .. }) => "nie",
            _ if s.is_some() => "ano",
            _ => "?",
        };
        format!(
            "FILM_H264_ROZSAH cast={cast} vydanie=2005 zdroj={} profil={} obmedzenia={} uroven={} bity={} farba={} \
             vui={} vui_ok={vui_ok} sei_preskocene={} sps_overenych={} vysledok={} (H322)",
            self.zdroj.unwrap_or("-"),
            // profil mimo rozsahu sa rozhodne z pevných bajtov SPS ešte pred jej rozborom – súhrn sady vtedy nie je
            match (s, mimo) {
                (None, Some(Mimo::Profil { profil, .. })) => profil.to_string(),
                _ => pole(&|s| s.profil.to_string()),
            },
            match (s, mimo) {
                (None, Some(Mimo::Profil { obmedzenia, .. })) => format!("0x{obmedzenia:02x}"),
                _ => pole(&|s| format!("0x{:02x}", s.obmedzenia)),
            },
            pole(&|s| format!("{}.{}", s.uroven / 10, s.uroven % 10)),
            pole(&|s| s.bity.to_string()),
            pole(&|s| match s.chroma_format_idc {
                0 => "4:0:0".into(),
                1 => "4:2:0".into(),
                2 => "4:2:2".into(),
                _ => "4:4:4".into(),
            }),
            s.map_or("?".into(), |s| s.farby.map_or("-".into(), |(p, t, m)| format!("{p}/{t}/{m}"))),
            self.plot.sei_preskocene,
            self.plot.sps_overenych,
            mimo.map_or("ok".into(), |m| format!("mimo dovod={}", m.slovo())),
        )
    }

    /// Riadok na koniec filmu (pred `FILM_VYSLEDOK`).
    pub fn riadok_konca(&self) -> String {
        self.riadok("koniec", self.plot.mimo.as_ref())
    }

    /// Tok mimo rozsahu: riadky do záznamu (`FILM_H264_ROZSAH cast=start|tok … vysledok=mimo` – `tok`, keď
    /// riadok `cast=start` už bol, napr. rez MVC za základným pohľadom; pri filme S3 aj `S3_NEPODPOROVANE kodek=h264
    /// dovod=…` pre vlákno S3 – okno s ponukou inej verzie) a text chyby filmu.
    pub fn odmietnutie(&mut self, m: &Mimo) -> (Vec<String>, String) {
        let cast = if std::mem::replace(&mut self.hlaseny, true) { "tok" } else { "start" };
        let mut v = vec![self.riadok(cast, Some(m))];
        if self.s3 {
            v.push(riadok_s3(m));
        }
        (v, m.to_string())
    }
}

/// Predpona riadku prehrávača pre vlákno S3: verzia filmu je mimo rozsahu dekodéra – ponúknuť inú.
pub const RIADOK_S3: &str = "S3_NEPODPOROVANE ";

/// `S3_NEPODPOROVANE kodek=h264 dovod=<slovo> (H322)`.
pub fn riadok_s3(m: &Mimo) -> String {
    format!("{RIADOK_S3}kodek=h264 dovod={} (H322)", m.slovo())
}

/// Dôvod z riadku [`riadok_s3`] (`profil_110`, `vui_prenos_16` …); `None` = iný riadok.
pub fn dovod_z_riadku_s3(r: &str) -> Option<&str> {
    let t = r.strip_prefix(RIADOK_S3)?;
    t.split_whitespace().find_map(|p| p.strip_prefix("dovod="))
}

#[cfg(test)]
mod testy {
    use super::*;

    /// SPS High 48 × 32 s VUI opisom farieb (p, t, m) – rovnaký vlastný zapisovač ako skúšky `h264-dekoder`.
    const SPS_709: [u8; 13] = [0x67, 0x64, 0x00, 0x0A, 0xAC, 0xB4, 0x6B, 0x4D, 0x40, 0x40, 0x40, 0x40, 0x80];
    const SPS_PQ: [u8; 13] = [0x67, 0x64, 0x00, 0x0A, 0xAC, 0xB4, 0x6B, 0x4D, 0x40, 0x44, 0x00, 0x40, 0x80];
    const PPS: [u8; 4] = [0x68, 0xEB, 0xEF, 0x2C];

    fn avcc(sps: &[u8]) -> Vec<u8> {
        let mut v = vec![1, sps[1], sps[2], sps[3], 0xFF, 0xE1, 0, sps.len() as u8];
        v.extend_from_slice(sps);
        v.extend_from_slice(&[1, 0, PPS.len() as u8]);
        v.extend_from_slice(&PPS);
        v
    }

    #[test]
    fn h322_konfiguracia_v_rozsahu() {
        let mut r = RozsahFilmu::novy(false);
        let riadok = r.konfiguracia(&avcc(&SPS_709)).unwrap().unwrap();
        assert_eq!(
            riadok,
            "FILM_H264_ROZSAH cast=start vydanie=2005 zdroj=konfiguracia profil=100 obmedzenia=0x00 uroven=1.0 \
             bity=8 farba=4:2:0 vui=1/1/1 vui_ok=ano sei_preskocene=0 sps_overenych=1 vysledok=ok (H322)"
        );
        // pakety: SEI preč, riadok start už nie
        let mut au = [&[0, 0, 0, 1, 0x06, 0x05, 0x01, 0x00, 0x80][..], &[0, 0, 1, 0x65, 0x88, 0x80]].concat();
        assert_eq!(r.paket(&mut au), Ok(None));
        assert_eq!(au, [0, 0, 0, 1, 0x65, 0x88, 0x80]);
        assert!(r.riadok_konca().starts_with("FILM_H264_ROZSAH cast=koniec "));
        assert!(r.riadok_konca().contains(" sei_preskocene=1 sps_overenych=1 vysledok=ok (H322)"));
        // bez konfigurácie (MPEG-TS): riadok pri prvej sade v toku
        let mut r = RozsahFilmu::novy(false);
        assert_eq!(r.konfiguracia(&[]), Ok(None));
        let mut au =
            [&[0, 0, 0, 1][..], &SPS_709, &[0, 0, 0, 1], &PPS, &[0, 0, 1, 0x06, 0x01, 0x01, 0x10, 0x80]]
                .concat();
        let riadok = r.paket(&mut au).unwrap().unwrap();
        assert!(
            riadok.contains(" zdroj=tok profil=100 ") && riadok.contains(" sei_preskocene=1 "),
            "{riadok}"
        );
    }

    #[test]
    fn h322_pq_a_profil_110_nepodporovane() {
        // PQ vo VUI v konfigurácii – rozhodne sa pred obrazovkou a dekodérom
        let mut r = RozsahFilmu::novy(true);
        let m = r.konfiguracia(&avcc(&SPS_PQ)).unwrap_err();
        let (riadky, chyba) = r.odmietnutie(&m);
        assert_eq!(
            riadky,
            [
                "FILM_H264_ROZSAH cast=start vydanie=2005 zdroj=konfiguracia profil=100 obmedzenia=0x00 uroven=1.0 bity=8 \
                 farba=4:2:0 vui=1/16/1 vui_ok=nie sei_preskocene=0 sps_overenych=0 vysledok=mimo \
                 dovod=vui_prenos_16 (H322)",
                "S3_NEPODPOROVANE kodek=h264 dovod=vui_prenos_16 (H322)",
            ]
        );
        assert!(
            chyba.contains("ITU-T H.264 (03/2005)") && chyba.contains("prenosová krivka VUI 16"),
            "{chyba}"
        );
        assert_eq!(dovod_z_riadku_s3(&riadky[1]), Some("vui_prenos_16"));
        // profil 110 až v toku (MPEG-TS), mimo S3 bez riadku S3
        let mut sps = SPS_709;
        sps[1] = 110;
        let mut r = RozsahFilmu::novy(false);
        let mut au = [&[0, 0, 0, 1][..], &sps, &[0, 0, 1, 0x65, 0x88]].concat();
        let m = r.paket(&mut au).unwrap_err();
        assert_eq!(m.slovo(), "profil_110");
        let (riadky, _) = r.odmietnutie(&m);
        assert_eq!(riadky.len(), 1);
        assert!(
            riadky[0].contains(" profil=110 ")
                && riadky[0].ends_with("vysledok=mimo dovod=profil_110 (H322)")
        );
        // ďalší paket – stále mimo (nič nejde do dekodéra)
        let mut au = vec![0, 0, 0, 1, 0x41, 0x9A];
        assert_eq!(r.paket(&mut au), Err(m));
        // MVC: rez rozšírenia (NAL 20) za základným pohľadom v rozsahu
        let mut r = RozsahFilmu::novy(true);
        assert!(r.konfiguracia(&avcc(&SPS_709)).unwrap().is_some());
        let mut au = [&[0, 0, 0, 1, 0x65, 0x88][..], &[0, 0, 1, 0x74, 0x80]].concat();
        let m = r.paket(&mut au).unwrap_err();
        assert_eq!(riadok_s3(&m), "S3_NEPODPOROVANE kodek=h264 dovod=nal_20 (H322)");
        let (riadky, _) = r.odmietnutie(&m);
        assert!(
            riadky[0].starts_with("FILM_H264_ROZSAH cast=tok vydanie=2005 zdroj=konfiguracia profil=100 ")
        );
        assert!(r.riadok_konca().ends_with("vysledok=mimo dovod=nal_20 (H322)"));
        assert_eq!(dovod_z_riadku_s3("S3_PRIEBEH x"), None);
    }
}
