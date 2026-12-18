//! **H310 (A, 17. 12. 2026): rozbor toku videa v prehrávači** – podklad pre pruhy a kocky filmu H.264 1080p na 02 X96
//! Max Plus (S905X3, meson-vdec), 16. a 17. 12.: „vodorovné pruhy celý čas, kocky rastú od pruhu, potom zmiznú
//! a cyklicky sa vracajú“, kým iný film H.264 (1920 × 816) hral bez pruhov a denník oboch filmov bol rovnaký
//! (`chybnych=0` – hardvérový dekodér chybu nehlási).
//!
//! Tri merania, ktoré denník doteraz nemal:
//!
//! * **`FILM_TOK_H264`, `FILM_TOK_REZY`** – čo v toku je (ITU-T H.264 §7.3.2.1.1 SPS, §7.3.2.2 PPS, §7.3.3 hlavička
//!   rezu): profil, úroveň, CABAC/CAVLC, referencie, polia/MBAFF, transformácia 8 × 8, vážená predikcia, skupiny rezov
//!   (FMO), počet rezov v obraze, typy rezov, **disable_deblocking_filter_idc** (0/1/2) a posuny filtra, MMCO, vzdialenosť
//!   kľúčových obrazov. Na SM1 je dokázané (R242, 26.–27. 11.), že pri vypnutom filtri (idc 1) dekodér kazí spodné
//!   4 riadky každého radu makroblokov – riadok ukáže, či to film má (a či idc 2 alebo viac rezov).
//! * **`FILM_FPS`** – snímková frekvencia z časov paketov (medián rozdielu) proti frekvencii z kontajnera, ktorou sa
//!   volí obnova TV. 17. 12. film B: kontajner `fps=24.000`, ale 9358 dekódovaných snímok za 374 s média (25,0/s)
//!   a `vynechanych=378` (≈ 1/s) – obnova 24 Hz nestačí na 25 snímok/s. **H323:** režim a takt sa už volia podľa
//!   časov prvých paketov (`crate::fps_paketov`, riadok `FILM_FPS_START`); `zhoda=` teraz porovnáva časy
//!   s frekvenciou, podľa ktorej sa režim volil (`pouzite=`), a `zhoda=nie` zakáže ochrane taktu zápis do pamäte.
//! * **`FILM_JADRO_VDEC`** – hlásenia ovládača meson-vdec v `/dev/kmsg` počas filmu: „decoder error(s) happened,
//!   count N“ (firmvér našiel chybu v toku a ukryl ju), „unable to pad start code“ (paket bez výplne parsera) a iné.
//!
//! Len čítanie a počty; hlavička rezu sa číta z prvých [`NAJVIAC_HLAVICKA`] bajtov jednotky NAL (mikrosekundy na
//! snímku). Vlastný kód podľa normy – syntax z balíka `orchidea-h264` (vlastný rozbor, vlákno B).

use orchidea_h264::nal::typ;
use orchidea_h264::rez::Oznacovanie;
use orchidea_h264::{HlavickaNal, HlavickaRezu, Pps, Sady, Sps, TypRezu};
use std::fs::File;

/// Z jednotky NAL rezu sa na hlavičku číta najviac toľko bajtov (hlavička s váhami 32 referencií má pod 1 KB).
pub const NAJVIAC_HLAVICKA: usize = 2048;
/// Koľko časov paketov stačí na `FILM_FPS` (≈ 10 s pri 24 snímkach/s).
const VZORIEK_FPS: usize = 240;
/// Hlásenia jadra sa čítajú po toľkých paketoch (≈ 10 s) – kruh jadra sa medzitým nezaplní.
const KMSG_PO_PAKETOCH: u64 = 256;

/// **H323:** časy a použitá frekvencia sa zhodujú, keď sa líšia menej ako o 0,5 % (24 a 25 o 4 %).
const ZHODA_FPS: f64 = 0.005;

/// Rozbor toku jedného filmu (dekodér meson-vdec, V4L2).
pub struct RozborToku {
    h264: bool,
    fps_kontajnera: Option<f64>,
    /// H323: frekvencia, podľa ktorej sa volil režim TV a takt (kontajner alebo časy prvých paketov)
    fps_pouzite: Option<f64>,
    obnova_hz: f64,
    sady: Sady,
    /// popis SPS a PPS prvého rezu (aktuálny) a počet zmien
    popis_sad: Option<String>,
    zmien_sad: u32,
    paketov: u64,
    jednotiek: u64,
    rezov: u64,
    rezov_na_jednotku: Option<(u32, u32)>,
    /// I, P, B, SP, SI
    typy: [u64; 5],
    idr: u64,
    nereferencnych: u64,
    odblokovanie: [u64; 3],
    posun_filtra: u64,
    poli: u64,
    vahy: u64,
    mmco: u64,
    chyb_hlavicky: u64,
    prva_chyba: Option<String>,
    najvacsia: usize,
    od_kluca: Option<u64>,
    kluc_kazdych: Option<(u64, u64)>,
    pts: Vec<i64>,
    fps_hlasene: bool,
    jadro: JadroVdec,
}

impl RozborToku {
    /// `h264` – tok je H.264 (inak len `FILM_FPS` a `FILM_JADRO_VDEC`); `fps_kontajnera` – frekvencia z kontajnera;
    /// `fps_pouzite` – frekvencia, podľa ktorej sa volila obnova a takt (H323: kontajner alebo časy prvých paketov);
    /// `obnova_hz` – nastavená obnova TV.
    pub fn novy(
        h264: bool,
        fps_kontajnera: Option<f64>,
        fps_pouzite: Option<f64>,
        obnova_hz: f64,
    ) -> RozborToku {
        RozborToku {
            h264,
            fps_kontajnera,
            fps_pouzite,
            obnova_hz,
            sady: Sady::nove(),
            popis_sad: None,
            zmien_sad: 0,
            paketov: 0,
            jednotiek: 0,
            rezov: 0,
            rezov_na_jednotku: None,
            typy: [0; 5],
            idr: 0,
            nereferencnych: 0,
            odblokovanie: [0; 3],
            posun_filtra: 0,
            poli: 0,
            vahy: 0,
            mmco: 0,
            chyb_hlavicky: 0,
            prva_chyba: None,
            najvacsia: 0,
            od_kluca: None,
            kluc_kazdych: None,
            pts: Vec::with_capacity(VZORIEK_FPS),
            fps_hlasene: false,
            jadro: JadroVdec::nove(),
        }
    }

    /// Paket (prístupová jednotka Annex B) poslaný do dekodéra. Vráti riadok `FILM_FPS`, keď je prvýkrát dosť časov.
    pub fn pridaj(&mut self, au: &[u8], pts_ns: Option<i64>) -> Option<String> {
        self.paketov += 1;
        self.najvacsia = self.najvacsia.max(au.len());
        if self.h264 {
            self.rozober_h264(au);
        }
        if self.paketov.is_multiple_of(KMSG_PO_PAKETOCH) {
            self.jadro.citaj();
        }
        if let Some(t) = pts_ns
            && self.pts.len() < VZORIEK_FPS
        {
            self.pts.push(t);
        }
        if !self.fps_hlasene && self.pts.len() >= VZORIEK_FPS {
            self.fps_hlasene = true;
            return Some(self.riadok_fps());
        }
        None
    }

    fn chyba(&mut self, e: String) {
        self.chyb_hlavicky += 1;
        if self.prva_chyba.is_none() {
            self.prva_chyba = Some(e);
        }
    }

    fn rozober_h264(&mut self, au: &[u8]) {
        let (mut rezov, mut kluc, mut len_i, mut referencny) = (0u32, false, true, false);
        for nal in orchidea_hevc::jednotky_annex_b(au) {
            let Ok(h) = HlavickaNal::citaj(nal) else {
                self.chyba("hlavička NAL".into());
                continue;
            };
            match h.typ {
                typ::SPS | typ::PPS => {
                    let r = orchidea_hevc::rbsp(&nal[1..]);
                    if let Err(e) = self.sady.pridaj(&h, &r) {
                        self.chyba(format!("sada {}: {e}", h.typ));
                    }
                }
                _ if h.je_rez() => {
                    let telo = &nal[h.dlzka().min(nal.len())..nal.len().min(NAJVIAC_HLAVICKA)];
                    let r = orchidea_hevc::rbsp(telo);
                    match HlavickaRezu::citaj(&r, h, &self.sady) {
                        Ok(hr) => {
                            rezov += 1;
                            kluc |= h.je_idr();
                            len_i &= matches!(hr.typ, TypRezu::I | TypRezu::Si);
                            referencny |= h.ref_idc != 0;
                            self.rez(&hr);
                        }
                        Err(e) => self.chyba(format!("rez: {e}")),
                    }
                }
                _ => {}
            }
        }
        if rezov == 0 {
            return;
        }
        self.jednotiek += 1;
        self.rezov += u64::from(rezov);
        self.rezov_na_jednotku = Some(match self.rezov_na_jednotku {
            Some((a, b)) => (a.min(rezov), b.max(rezov)),
            None => (rezov, rezov),
        });
        if !referencny {
            self.nereferencnych += 1;
        }
        if kluc || len_i {
            if let Some(n) = self.od_kluca {
                self.kluc_kazdych = Some(match self.kluc_kazdych {
                    Some((a, b)) => (a.min(n), b.max(n)),
                    None => (n, n),
                });
            }
            self.od_kluca = Some(1);
        } else if let Some(n) = self.od_kluca.as_mut() {
            *n += 1;
        }
    }

    fn rez(&mut self, h: &HlavickaRezu) {
        let i = match h.typ {
            TypRezu::I => 0,
            TypRezu::P => 1,
            TypRezu::B => 2,
            TypRezu::Sp => 3,
            TypRezu::Si => 4,
        };
        self.typy[i] += 1;
        if h.nal.je_idr() && h.prvy_mb == 0 {
            self.idr += 1;
        }
        self.odblokovanie[h.odblokovanie.min(2) as usize] += 1;
        if h.odblokovanie != 1 && (h.alfa_div2 != 0 || h.beta_div2 != 0) {
            self.posun_filtra += 1;
        }
        self.poli += u64::from(h.pole);
        self.vahy += u64::from(h.vahy.is_some());
        self.mmco += u64::from(matches!(h.oznacovanie, Some(Oznacovanie::Adaptivne(_))));
        if let Ok((s, p)) = self.sady.pre_rez(h.pps_id) {
            let popis = popis_sad(s, p);
            if self.popis_sad.as_ref() != Some(&popis) {
                if self.popis_sad.is_some() {
                    self.zmien_sad += 1;
                }
                self.popis_sad = Some(popis);
            }
        }
    }

    /// Snímková frekvencia z časov paketov (zoradené časy, priemer rozdielov blízko mediánu – H323,
    /// [`crate::fps_paketov::fps_z_casov`]; poradie dekódovania pri obrazoch B nevadí, posun alebo nespojitosť sa
    /// nepočíta).
    pub fn fps_z_casov(&self) -> Option<f64> {
        fps_z_casov(&self.pts)
    }

    /// **H323:** zhoda frekvencie z časov paketov s frekvenciou, podľa ktorej sa volil režim TV a takt: `Some(true)`
    /// áno, `Some(false)` nie, `None` neznáme (málo časov alebo frekvencia neznáma).
    pub fn zhoda_fps(&self) -> Option<bool> {
        let c = self.fps_z_casov()?;
        let k = self.fps_pouzite.filter(|k| *k > 0.0)?;
        Some(((c - k) / k).abs() < ZHODA_FPS)
    }

    /// **H323 (opatrenie 1b):** vynechané snímky vysvetľuje frekvencia, nie dekodér – časy paketov nesúhlasia
    /// s frekvenciou režimu (`FILM_FPS zhoda=nie`) alebo obnova TV je nižšia ako snímky za sekundu z časov (film 25
    /// snímok/s na 24 Hz vynechá snímku každú sekundu pri akomkoľvek takte). Ochrana taktu potom nezapisuje do pamäte.
    pub fn nezhoda_fps(&self) -> bool {
        let pomala_obnova = self
            .fps_z_casov()
            .is_some_and(|c| self.obnova_hz > 0.0 && self.obnova_hz < c * (1.0 - ZHODA_FPS));
        self.zhoda_fps() == Some(false) || pomala_obnova
    }

    fn riadok_fps(&self) -> String {
        let casy = self.fps_z_casov();
        let zhoda = match self.zhoda_fps() {
            Some(true) => "ano",
            Some(false) => "nie",
            None => "?",
        };
        let f = |x: Option<f64>| x.map_or("?".into(), |f| format!("{f:.3}"));
        format!(
            "FILM_FPS kontajner={} casy={} zhoda={zhoda} vzoriek={} obnova_hz={:.3} pouzite={} (H310, H323)",
            f(self.fps_kontajnera),
            f(casy),
            self.pts.len(),
            self.obnova_hz,
            f(self.fps_pouzite),
        )
    }

    /// Riadky na koniec filmu (pred `FILM_VYSLEDOK`).
    pub fn riadky(&mut self) -> Vec<String> {
        let mut v = Vec::new();
        if !self.fps_hlasene {
            v.push(self.riadok_fps());
        }
        if self.h264 {
            v.push(format!(
                "FILM_TOK_H264 {} zmien_sad={} (H310)",
                self.popis_sad.as_deref().unwrap_or("sady=?"),
                self.zmien_sad
            ));
            let rozsah = |r: Option<(u64, u64)>| r.map_or("-".into(), |(a, b)| format!("{a}-{b}"));
            v.push(format!(
                "FILM_TOK_REZY jednotiek={} rezov={} na_jednotku={} I={} P={} B={} SP={} SI={} idr={} \
                 nereferencnych={} odblokovanie=0:{}/1:{}/2:{} posun_filtra={} poli={} vahy={} mmco={} \
                 kluc_kazdych={} najvacsi_kb={} chyb_hlavicky={} prva_chyba={}",
                self.jednotiek,
                self.rezov,
                rozsah(self.rezov_na_jednotku.map(|(a, b)| (u64::from(a), u64::from(b)))),
                self.typy[0],
                self.typy[1],
                self.typy[2],
                self.typy[3],
                self.typy[4],
                self.idr,
                self.nereferencnych,
                self.odblokovanie[0],
                self.odblokovanie[1],
                self.odblokovanie[2],
                self.posun_filtra,
                self.poli,
                self.vahy,
                self.mmco,
                rozsah(self.kluc_kazdych),
                self.najvacsia.div_ceil(1024),
                self.chyb_hlavicky,
                self.prva_chyba.as_deref().map_or("-".into(), bez_medzier),
            ));
        }
        self.jadro.citaj();
        v.push(self.jadro.riadok());
        v
    }
}

/// Riadok bez medzier (pole riadku denníka), najviac 80 znakov.
fn bez_medzier(t: &str) -> String {
    t.chars().take(80).map(|c| if c.is_whitespace() { '_' } else { c }).collect()
}

/// Popis SPS a PPS (ITU-T H.264 §7.4.2.1.1, §7.4.2.2, príloha A – profil a úroveň).
fn popis_sad(s: &Sps, p: &Pps) -> String {
    let obraz = if s.len_snimky {
        "snimky"
    } else if s.mbaff {
        "mbaff"
    } else {
        "polia"
    };
    let vui = s.vui.as_ref();
    let fps = vui
        .and_then(|v| v.casovanie.as_ref())
        .filter(|c| c.cas_jednotky > 0)
        .map_or("?".into(), |c| format!("{:.3}", f64::from(c.mierka) / (2.0 * f64::from(c.cas_jednotky))));
    let dpb = vui.and_then(|v| v.preusporiadanie).map_or("?".into(), |(r, d)| format!("{d}/{r}"));
    let farby = vui.and_then(|v| v.farby).map_or("?".into(), |(a, b, c)| format!("{a}/{b}/{c}"));
    let [l, r, h, d] = s.orezanie;
    format!(
        "profil={} uroven={}.{} entropia={} ref={} dpb/preusp={} obraz={} 8x8={} vazena={}/{} skupin={} \
         rozmer={}x{} orezanie={l},{r},{h},{d} matice={} bity={} vui_fps={fps} farby={farby}",
        s.profil,
        s.uroven / 10,
        s.uroven % 10,
        if p.cabac { "cabac" } else { "cavlc" },
        s.max_referencii,
        dpb,
        obraz,
        if p.transformacia_8x8 { "ano" } else { "nie" },
        u8::from(p.vazena_predikcia),
        p.vazena_bipredikcia,
        p.skupiny_rezov.as_ref().map_or(1, |g| g.pocet),
        s.sirka_mb * 16,
        s.vyska_mb() * 16,
        if s.matice.is_some() || p.matice.is_some() { "ano" } else { "nie" },
        s.bity_jasu,
    )
}

/// Zoradené časy (ns) → snímky za sekundu. **H323:** priemer rozdielov blízko mediánu, nie medián – časy Matroska
/// sú v ms a medián 23,976 snímok/s (rozdiely 41 a 42 ms) by bol 23,81 (`zhoda=nie` pri každom bežnom filme MKV).
fn fps_z_casov(pts: &[i64]) -> Option<f64> {
    crate::fps_paketov::fps_z_casov(pts)
}

/// Hlásenia ovládača meson-vdec v kruhu jadra (`/dev/kmsg`) od otvorenia – len počty a prvý príklad.
pub struct JadroVdec {
    subor: Option<File>,
    start_us: i64,
    chyb: u64,
    hlaseni_chyb: u64,
    prva_s: Option<f64>,
    posledna_s: Option<f64>,
    vypln: u64,
    ine: u64,
    stratenych: u64,
    priklad: Option<String>,
}

impl JadroVdec {
    fn nove() -> JadroVdec {
        use std::io::Seek;
        use std::os::unix::fs::OpenOptionsExt;
        // O_NONBLOCK: čítanie skončí, keď nové hlásenie nie je
        let subor = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(0o4000)
            .open("/dev/kmsg")
            .ok()
            .and_then(|mut f| f.seek(std::io::SeekFrom::End(0)).ok().map(|_| f));
        JadroVdec {
            subor,
            start_us: crate::sys::monotonny_ns() / 1000,
            chyb: 0,
            hlaseni_chyb: 0,
            prva_s: None,
            posledna_s: None,
            vypln: 0,
            ine: 0,
            stratenych: 0,
            priklad: None,
        }
    }

    fn citaj(&mut self) {
        use std::io::Read;
        let Some(mut f) = self.subor.take() else { return };
        let mut buf = [0u8; 8192];
        loop {
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => self.zaznam(&String::from_utf8_lossy(&buf[..n])),
                // EPIPE: záznamy medzitým prepísané (kruh plný) – započítať a ďalej
                Err(e) if e.raw_os_error() == Some(32) => self.stratenych += 1,
                Err(_) => break,
            }
        }
        self.subor = Some(f);
    }

    /// Jeden záznam `/dev/kmsg`: „úroveň,poradie,čas_µs,príznaky;text“ (+ riadky pokračovania).
    fn zaznam(&mut self, z: &str) {
        let Some((hlavicka, text)) = z.split_once(';') else { return };
        let text = text.lines().next().unwrap_or("").trim();
        if !text.contains("vdec") {
            return;
        }
        let cas_s = hlavicka
            .split(',')
            .nth(2)
            .and_then(|t| t.parse::<i64>().ok())
            .map(|us| (us - self.start_us) as f64 / 1e6);
        if let Some(i) = text.find("decoder error(s) happened, count ") {
            let n = text[i + 33..].trim().parse::<u64>().unwrap_or(1);
            self.chyb += n;
            self.hlaseni_chyb += 1;
            if self.prva_s.is_none() {
                self.prva_s = cas_s;
            }
            self.posledna_s = cas_s.or(self.posledna_s);
        } else if text.contains("unable to pad start code") {
            self.vypln += 1;
        } else {
            self.ine += 1;
            if self.priklad.is_none() {
                // bez mena ovládača a zariadenia („meson-vdec ff620000.video-decoder: “)
                let t = text.split_once(": ").map_or(text, |(_, t)| t);
                self.priklad = Some(bez_medzier(t));
            }
        }
    }

    fn riadok(&self) -> String {
        let s = |x: Option<f64>| x.map_or("-".into(), |x| format!("{x:.1}"));
        format!(
            "FILM_JADRO_VDEC chyb_dekodera={} hlaseni_chyb={} prva_s={} posledna_s={} vypln={} ine={} stratenych={} \
             kmsg={} priklad={} (H310)",
            self.chyb,
            self.hlaseni_chyb,
            s(self.prva_s),
            s(self.posledna_s),
            self.vypln,
            self.ine,
            self.stratenych,
            if self.subor.is_some() { "ano" } else { "nie" },
            self.priklad.as_deref().unwrap_or("-"),
        )
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    fn nal(hlavicka: u8, rbsp: &[u8]) -> Vec<u8> {
        let mut v = vec![0, 0, 0, 1, hlavicka];
        v.extend_from_slice(rbsp);
        v
    }

    #[test]
    fn h310_fps_z_casov_25_namiesto_24() {
        // film B 17. 12.: kontajner 24.000, časy paketov po 40 ms v poradí dekódovania (obrazy B prehodené)
        let mut pts: Vec<i64> = (0..240).map(|i| i * 40_000_000).collect();
        for k in (1..238).step_by(3) {
            pts.swap(k, k + 1);
        }
        let f = fps_z_casov(&pts).unwrap();
        assert!((f - 25.0).abs() < 1e-9, "{f}");
        // 23,976: 41 708 333 ns
        let pts: Vec<i64> = (0..100).map(|i| i * 41_708_333).collect();
        assert!((fps_z_casov(&pts).unwrap() - 23.976).abs() < 0.001);
        assert_eq!(fps_z_casov(&[0, 1, 2]), None);
        // H323: 23,976 v časoch Matroska (ms) – medián by dal 23,81
        let pts: Vec<i64> =
            (0..240).map(|i| ((i as f64 * 1001.0 / 24.0).round() as i64) * 1_000_000).collect();
        assert!((fps_z_casov(&pts).unwrap() - 23.976).abs() < 0.002);
        let mut r = RozborToku::novy(false, Some(24.0), Some(24.0), 24.0);
        assert_eq!(r.zhoda_fps(), None);
        assert!(!r.nezhoda_fps(), "bez časov nič");
        let mut riadok = None;
        for i in 0..VZORIEK_FPS as i64 {
            riadok = riadok.or(r.pridaj(&[], Some(i * 40_000_000)));
        }
        assert_eq!(
            riadok.as_deref(),
            Some(
                "FILM_FPS kontajner=24.000 casy=25.000 zhoda=nie vzoriek=240 obnova_hz=24.000 pouzite=24.000 \
                 (H310, H323)"
            )
        );
        assert_eq!(r.zhoda_fps(), Some(false));
        assert!(r.nezhoda_fps());
    }

    /// H323: film B po oprave – kontajner 24, režim a takt podľa časov (25) → `zhoda=ano`; obnova 50 Hz pri 25
    /// snímkach/s nevynecháva; obnova nižšia ako snímky za sekundu je nezhoda aj pri neznámej použitej frekvencii.
    #[test]
    fn h323_zhoda_s_pouzitou_frekvenciou() {
        let mut r = RozborToku::novy(false, Some(24.0), Some(25.0), 25.0);
        let mut riadok = None;
        for i in 0..VZORIEK_FPS as i64 {
            riadok = riadok.or(r.pridaj(&[], Some(i * 40_000_000)));
        }
        assert_eq!(
            riadok.as_deref(),
            Some(
                "FILM_FPS kontajner=24.000 casy=25.000 zhoda=ano vzoriek=240 obnova_hz=25.000 pouzite=25.000 \
                 (H310, H323)"
            )
        );
        assert!(!r.nezhoda_fps());
        let mut r = RozborToku::novy(false, Some(25.0), Some(25.0), 50.0);
        for i in 0..20 {
            r.pridaj(&[], Some(i * 40_000_000));
        }
        assert_eq!(r.zhoda_fps(), Some(true));
        assert!(!r.nezhoda_fps(), "25 snímok/s na 50 Hz");
        let mut r = RozborToku::novy(false, None, None, 24.0);
        for i in 0..20 {
            r.pridaj(&[], Some(i * 40_000_000));
        }
        assert_eq!(r.zhoda_fps(), None);
        assert!(r.nezhoda_fps(), "25 snímok/s na 24 Hz");
    }

    #[test]
    fn h310_rozbor_pcm_rezy() {
        // vlastný tok KLÍČA: 3 snímky IDR, 4 rezy (5 radov MB → 3 rezy po 2 radoch), odblokovanie idc 2
        let snimky: Vec<crate::video::Obraz> = (0..3).map(|n| crate::video::vzor(64, 80, n)).collect();
        let mut r = RozborToku::novy(true, Some(25.0), Some(25.0), 50.0);
        for (i, au) in crate::video::h264_pcm_rezy(&snimky, 2, 4).iter().enumerate() {
            r.pridaj(au, Some(i as i64 * 40_000_000));
        }
        let riadky = r.riadky();
        assert!(riadky[0].starts_with("FILM_FPS kontajner=25.000 casy=? "), "{riadky:?}");
        assert_eq!(
            riadky[1],
            "FILM_TOK_H264 profil=66 uroven=4.0 entropia=cavlc ref=1 dpb/preusp=1/0 obraz=snimky 8x8=nie vazena=0/0 \
             skupin=1 rozmer=64x80 orezanie=0,0,0,0 matice=nie bity=8 vui_fps=25.000 farby=? zmien_sad=0 (H310)"
        );
        assert!(
            riadky[2].starts_with(
                "FILM_TOK_REZY jednotiek=3 rezov=9 na_jednotku=3-3 I=9 P=0 B=0 SP=0 SI=0 idr=3 nereferencnych=0 \
                 odblokovanie=0:0/1:0/2:9 posun_filtra=0 poli=0 vahy=0 mmco=0 kluc_kazdych=1-1 "
            ),
            "{riadky:?}"
        );
        assert!(riadky[2].ends_with(" chyb_hlavicky=0 prva_chyba=-"), "{riadky:?}");
        assert!(riadky[3].starts_with("FILM_JADRO_VDEC chyb_dekodera=0 "), "{riadky:?}");
    }

    #[test]
    fn h310_rozbor_chybny_rez_bez_sad() {
        // rez bez SPS a PPS – chyba hlavičky sa započíta, nič nepadne
        let mut r = RozborToku::novy(true, None, None, 50.0);
        r.pridaj(&nal(0x65, &[0x88, 0x84, 0x00]), None);
        r.pridaj(&[0, 0, 1], None);
        let riadky = r.riadky();
        assert!(
            riadky[2].contains(" chyb_hlavicky=1 prva_chyba=rez:_poškodené_dáta:_H.264:_chýba_PPS_0"),
            "{riadky:?}"
        );
        assert!(riadky[1].starts_with("FILM_TOK_H264 sady=? "), "{riadky:?}");
    }

    #[test]
    fn h310_kmsg_hlasenia_vdec() {
        let mut j = JadroVdec {
            subor: None,
            start_us: 1_000_000,
            chyb: 0,
            hlaseni_chyb: 0,
            prva_s: None,
            posledna_s: None,
            vypln: 0,
            ine: 0,
            stratenych: 0,
            priklad: None,
        };
        j.zaznam("4,812,13500000,-;meson-vdec ff620000.video-decoder: decoder error(s) happened, count 3\n");
        j.zaznam("4,813,21000000,-;meson-vdec ff620000.video-decoder: decoder error(s) happened, count 2\n");
        j.zaznam("4,814,22000000,-;meson-vdec ff620000.video-decoder: esparser_pad_start_code: unable to pad start code\n");
        j.zaznam("6,815,23000000,-;usb 1-1: new device\n");
        j.zaznam("3,816,24000000,-;meson-vdec ff620000.video-decoder: H.264 decoder fatal error\n SUBSYSTEM=platform\n");
        assert_eq!(
            j.riadok(),
            "FILM_JADRO_VDEC chyb_dekodera=5 hlaseni_chyb=2 prva_s=12.5 posledna_s=20.0 vypln=1 ine=1 stratenych=0 \
             kmsg=nie priklad=H.264_decoder_fatal_error (H310)"
        );
    }
}
