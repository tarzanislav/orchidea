//! **Výstup zvuku pre prehrávanie** (jadro LÝRA, R5d): nájdenie výstupu HDMI (formáty, frekvencie, kanály podľa
//! toho, čo ovládač prijme – `HW_REFINE`), zvuk z EDID (CTA-861 Short Audio Descriptors, oneskorenie z bloku
//! dodávateľa HDMI), prúd PCM s neblokujúcim zápisom, pauzou, zahodením pri posune a meraním oneskorenia
//! zariadenia pre hodiny prehrávania ([`MeranieZvuku`], R5c).
//!
//! Prevzaté z KLÍČA (`sklenik/klic/src/zvuk.rs`, modul `film`); pribudlo [`PrudZvuku::zapis_hdmi`].

use crate::alsa::*;
use crate::sys;
use orchidea_media::r5::{FormatVzoriekHdmi, MeranieZvuku, NastavenieHdmi, ZvukHdmi};
use std::ffi::c_ulong;
use std::fs::OpenOptions;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

const HW_REFINE: c_ulong = io(CITAJ_PIS, 0x10, size_of::<HwParams>());
const DROP: c_ulong = io(0, 0x43, 0);
const PAUSE: c_ulong = io(PIS, 0x45, size_of::<i32>());

/// Zvuk televízora z EDID (CTA-861-G, 7.5.2 – krátke popisy zvuku; bez nich príznak „základný zvuk“ =
/// 2 kanály LPCM 32, 44,1 a 48 kHz, 16 bitov).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZvukEdid {
    pub lpcm_kanalov: u8,
    pub frekvencie: Vec<u32>,
    pub max_bitov: u8,
    pub ac3: bool,
    pub eac3: bool,
    /// Oneskorenie zvuku televízora (ms) z HDMI VSDB, ak ho udáva.
    pub oneskorenie_ms: Option<u32>,
}

/// Rozoberie EDID (základný blok + rozšírenia CTA-861). `None` = televízor zvuk nemá (DVI, žiadny blok CTA).
pub fn zvuk_z_edid(edid: &[u8]) -> Option<ZvukEdid> {
    const FREKVENCIE: [u32; 7] = [32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000];
    let mut z = ZvukEdid::default();
    let mut cta = false;
    for blok in edid.chunks_exact(128).skip(1) {
        if blok[0] != 0x02 {
            continue;
        }
        cta = true;
        let zakladny = blok[3] & 0x40 != 0;
        let koniec = (blok[2] as usize).clamp(4, 127);
        let mut i = 4;
        let mut sad = false;
        while i < koniec {
            let (tag, dlzka) = (blok[i] >> 5, (blok[i] & 0x1F) as usize);
            let data = blok.get(i + 1..(i + 1 + dlzka).min(koniec)).unwrap_or(&[]);
            if tag == 1 {
                for d in data.chunks_exact(3) {
                    sad = true;
                    match (d[0] >> 3) & 0x0F {
                        1 => {
                            z.lpcm_kanalov = z.lpcm_kanalov.max((d[0] & 7) + 1);
                            for (b, f) in FREKVENCIE.iter().enumerate() {
                                if d[1] & (1 << b) != 0 && !z.frekvencie.contains(f) {
                                    z.frekvencie.push(*f);
                                }
                            }
                            let bity = if d[2] & 4 != 0 {
                                24
                            } else if d[2] & 2 != 0 {
                                20
                            } else {
                                16
                            };
                            z.max_bitov = z.max_bitov.max(bity);
                        }
                        2 => z.ac3 = true,
                        10 => z.eac3 = true,
                        _ => {}
                    }
                }
            }
            // HDMI VSDB (OUI 00-0C-03): bajt 8 bit 7 = polia oneskorenia; zvuk = (hodnota − 1) × 2 ms
            if tag == 3 && data.len() >= 10 && data[..3] == [0x03, 0x0C, 0x00] && data[7] & 0x80 != 0 {
                let a = data[9];
                if (1..=251).contains(&a) {
                    z.oneskorenie_ms = Some((a as u32 - 1) * 2);
                }
            }
            i += 1 + dlzka;
        }
        if !sad && zakladny && z.lpcm_kanalov == 0 {
            z.lpcm_kanalov = 2;
            z.frekvencie = vec![32_000, 44_100, 48_000];
            z.max_bitov = 16;
        }
    }
    z.frekvencie.sort_unstable();
    (cta && (z.lpcm_kanalov > 0 || z.ac3 || z.eac3)).then_some(z)
}

/// Výstup zvuku HDMI a čo prijme ovládač.
#[derive(Debug, Clone, PartialEq)]
pub struct VystupZvuku {
    pub zariadenie: String,
    pub meno: String,
    pub formaty: Vec<FormatVzoriekHdmi>,
    pub frekvencie: Vec<u32>,
    pub max_kanalov: u8,
}

fn format_alsa(f: FormatVzoriekHdmi) -> Format {
    match f {
        FormatVzoriekHdmi::S16Le => Format::S16Le,
        FormatVzoriekHdmi::S32Le => Format::S32Le,
        FormatVzoriekHdmi::Iec958PodramecLe => Format::Iec958,
    }
}

fn prijme(fd: i32, f: Format, kanalov: u32, takt: u32) -> bool {
    let mut p = hw_params_s(f, kanalov, takt, None);
    sys::ioctl_raz(fd, HW_REFINE, &mut p).is_ok()
}

/// Nájde výstup zvuku HDMI: karty s „hdmi“ v mene najprv; na Amlogicu nastaví cestu (R230), na RPi preskočí
/// port bez monitora (R263). Vyskúša (bez prehrávania) formáty, frekvencie a kanály, ktoré ovládač prijme.
/// Volať až keď beží obraz (vc4 inak zvuk neotvorí – R229).
pub fn najdi_vystup() -> Result<VystupZvuku, String> {
    let mut zariadenia = zariadenia();
    zariadenia.sort_by_key(|(_, meno)| !meno.to_lowercase().contains("hdmi"));
    let mut karty = std::collections::BTreeSet::new();
    let mut chyby = Vec::new();
    for (z, meno) in zariadenia {
        let Some((karta, dev)) = z
            .strip_prefix("pcmC")
            .and_then(|x| x.strip_suffix('p'))
            .and_then(|x| x.split_once('D'))
            .map(|(k, d)| (k.to_string(), d.parse::<u32>().unwrap_or(0)))
        else {
            continue;
        };
        if !karty.insert(karta.clone()) {
            continue;
        }
        if crate::cesta::stav_portu_hdmi_vc4(&meno).is_some_and(|s| s != "connected") {
            chyby.push(format!("{z} ({meno}): port bez monitora"));
            continue;
        }
        let _ = crate::cesta::nastav_cestu(&karta, dev);
        let subor = match OpenOptions::new()
            .write(true)
            .custom_flags(0o2000000 | 0o4000)
            .open(format!("/dev/snd/{z}"))
        {
            Ok(f) => f,
            Err(e) => {
                chyby.push(format!("{z} ({meno}): {e}"));
                continue;
            }
        };
        let fd = subor.as_raw_fd();
        let formaty: Vec<FormatVzoriekHdmi> =
            [FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le, FormatVzoriekHdmi::Iec958PodramecLe]
                .into_iter()
                .filter(|&f| prijme(fd, format_alsa(f), 2, TAKT))
                .collect();
        let Some(&prvy) = formaty.first() else {
            chyby.push(format!("{z} ({meno}): ovládač neprijal 48 kHz stereo v žiadnom formáte"));
            continue;
        };
        let frekvencie: Vec<u32> = [32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000]
            .into_iter()
            .filter(|&t| prijme(fd, format_alsa(prvy), 2, t))
            .collect();
        // IEC 60958 (vc4): zatiaľ len 2 kanály – viackanálové podrámce HDMI ešte nie sú overené
        let max_kanalov = if prvy == FormatVzoriekHdmi::Iec958PodramecLe {
            2
        } else {
            [8u8, 6, 2].into_iter().find(|&k| prijme(fd, format_alsa(prvy), k as u32, TAKT)).unwrap_or(2)
        };
        return Ok(VystupZvuku { zariadenie: z, meno, formaty, frekvencie, max_kanalov });
    }
    Err(if chyby.is_empty() { "žiadny výstup zvuku".into() } else { chyby.join("; ") })
}

/// Prúd zvuku filmu do HDMI: zápis bez blokovania (udalostná slučka prehrávača), buffer ~0,5 s s dopĺňaním pri
/// polovici (≈ 4 budenia za sekundu – chladné, R306), meranie oneskorenia pre hodiny prehrávania (R5c).
#[derive(Debug)]
pub struct PrudZvuku {
    subor: std::fs::File,
    format: Format,
    kanalov: usize,
    takt: u32,
    stav_kanala: [u8; 24],
    /// Rámce zapísané do zariadenia (pre R5c a pre preambulu bloku IEC 60958).
    pub zapisanych: u64,
    pub podteceni: u32,
    pub buffer: u32,
    pub perioda: u32,
    prevod: Vec<u8>,
}

impl PrudZvuku {
    /// Otvorí zariadenie podľa nastavenia z jadra prehrávania (R5b).
    pub fn otvor(zariadenie: &str, n: &NastavenieHdmi) -> Result<PrudZvuku, String> {
        let subor = OpenOptions::new()
            .write(true)
            .custom_flags(0o2000000 | 0o4000)
            .open(format!("/dev/snd/{zariadenie}"))
            .map_err(|e| format!("{zariadenie} sa nedá otvoriť ({e})"))?;
        let fd = subor.as_raw_fd();
        let format = format_alsa(n.format);
        let (kanalov, takt) = (n.kanalov as u32, n.frekvencia);
        // buffer 0,4–1 s; H231 (H229): perióda 100–250 ms (jadro berie najkratšiu povolenú – 20 ms = 50 prerušení za
        // sekundu), inak 20–250 ms ako doteraz, inak nech rozhodne ovládač
        let mut p = hw_params_s(format, kanalov, takt, Some(((100_000, 250_000), (400_000, 1_000_000))));
        if sys::ioctl_raz(fd, HW_PARAMS, &mut p).is_err() {
            p = hw_params_s(format, kanalov, takt, Some(((20_000, 250_000), (400_000, 1_000_000))));
            if sys::ioctl_raz(fd, HW_PARAMS, &mut p).is_err() {
                p = hw_params_s(format, kanalov, takt, None);
                sys::ioctl_raz(fd, HW_PARAMS, &mut p).map_err(|e| {
                    format!("{} {takt} Hz {kanalov} k.: ovládač neprijal ({e})", format.popis())
                })?;
            }
        }
        let iv = |i: usize| p.intervaly[i - P_PRVY_INTERVAL].min;
        let (buffer, perioda) = (iv(P_BUFFER), iv(P_PERIODA).max(1));
        let mut sw = SwParams {
            tstamp_mode: 0,
            period_step: 1,
            sleep_min: 0,
            // dopĺňanie pri polovici buffra; štart po prvej perióde (R5d: zvuk sa spúšťa prvým blokom)
            avail_min: (buffer / 2).max(perioda) as c_ulong,
            xfer_align: 1,
            start_threshold: perioda as c_ulong,
            stop_threshold: buffer as c_ulong,
            silence_threshold: 0,
            silence_size: 0,
            boundary: 0,
            proto: 0,
            tstamp_type: 0,
            _vyhradene: [0; 56],
        };
        let _ = sys::ioctl_raz(fd, SW_PARAMS, &mut sw);
        let mut nic = 0u32;
        sys::ioctl_raz(fd, PREPARE, &mut nic).map_err(|e| format!("príprava zvuku zlyhala ({e})"))?;
        Ok(PrudZvuku {
            subor,
            format,
            kanalov: kanalov as usize,
            takt,
            stav_kanala: n.stav_kanala,
            zapisanych: 0,
            podteceni: 0,
            buffer,
            perioda,
            prevod: Vec::new(),
        })
    }

    pub fn fd(&self) -> i32 {
        self.subor.as_raw_fd()
    }

    pub fn takt(&self) -> u32 {
        self.takt
    }

    /// Bajty jedného rámca na vstupe (od jadra prehrávania: S16Le 2 B, S32Le aj pre IEC 60958 4 B na kanál).
    pub fn bajtov_na_ramec(&self) -> usize {
        self.kanalov * if self.format == Format::S16Le { 2 } else { 4 }
    }

    pub fn popis(&self) -> String {
        format!(
            "{} · {} Hz · {} k. · buffer {} rámcov ({:.0} ms), perióda {}",
            self.format.popis(),
            self.takt,
            self.kanalov,
            self.buffer,
            self.buffer as f64 * 1000.0 / self.takt.max(1) as f64,
            self.perioda
        )
    }

    /// Zapíše čo najviac celých rámcov z `data`; vráti počet zapísaných rámcov (0 = zariadenie je plné).
    /// Podtečenie (EPIPE) sa započíta, zariadenie sa pripraví znova a zápis sa zopakuje.
    pub fn zapis(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let na_ramec = self.bajtov_na_ramec();
        let ramcov = data.len() / na_ramec;
        if ramcov == 0 {
            return Ok(0);
        }
        // IEC 60958: vzorky (24 bitov hore v 32-bitovom slove) → podrámce so stavom kanála; preambula bloku
        // podľa poradia rámca v zariadení – prevádza sa až pri zápise, od prvého nezapísaného rámca
        let buf: &[u8] = if self.format == Format::Iec958 {
            self.prevod.clear();
            for (i, ramec) in data[..ramcov * na_ramec].chunks_exact(na_ramec).enumerate() {
                let r = (self.zapisanych as usize + i) % 192;
                for (k, v) in ramec.chunks_exact(4).enumerate() {
                    let s = i32::from_le_bytes([v[0], v[1], v[2], v[3]]) >> 8;
                    self.prevod
                        .extend_from_slice(&podramec(s, r, k % 2 == 1, &self.stav_kanala).to_le_bytes());
                }
            }
            &self.prevod
        } else {
            &data[..ramcov * na_ramec]
        };
        let fd = self.subor.as_raw_fd();
        for _ in 0..2 {
            let mut x = Xferi {
                vysledok: 0,
                buf: buf.as_ptr() as *mut std::ffi::c_void,
                ramcov: ramcov as std::ffi::c_ulong,
            };
            match sys::ioctl_raz(fd, WRITEI, &mut x) {
                Ok(()) => {
                    let n = x.vysledok.max(0) as usize;
                    self.zapisanych += n as u64;
                    return Ok(n);
                }
                Err(e) if je_skus_znova(&e) => return Ok(0),
                Err(e) if e.raw_os_error() == Some(32) => {
                    self.podteceni += 1;
                    let mut nic = 0u32;
                    sys::ioctl_raz(fd, PREPARE, &mut nic)?;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(0)
    }

    /// Pauza zariadenia (A8); `false` = ovládač pauzu nevie (vtedy prehrávač po pauze posunie na to isté miesto).
    /// Zapíše zvuk z jadra prehrávania od rámca `od_ramca` (neblokujúco – vráti počet zapísaných rámcov; zvyšok
    /// zapíše volajúci, keď `poll` na [`PrudZvuku::fd`] ohlási POLLOUT). Jadro prehrávania dáva `ZvukHdmi`
    /// v nastavení, s ktorým sa prúd otvoril (`NastavenieHdmi`).
    pub fn zapis_hdmi(&mut self, z: &ZvukHdmi, od_ramca: usize) -> std::io::Result<usize> {
        let na_ramec = self.bajtov_na_ramec();
        let od = od_ramca.min(z.ramcov).saturating_mul(na_ramec).min(z.data.len());
        let do_ = z.ramcov.saturating_mul(na_ramec).min(z.data.len());
        self.zapis(&z.data[od..do_])
    }

    /// H118: argument PAUSE **hodnotou** – jadro ho berie priamo ako `push`; doteraz ukazovateľ (nikdy 0) → aj
    /// „pustiť“ bolo „zastaviť“ a zariadenie po pauze ostalo stáť (KLÍČ na X96 8. 12.: po pokračovaní bez zvuku).
    pub fn pauza(&mut self, zapni: bool) -> bool {
        sys::ioctl_hodnotou(self.subor.as_raw_fd(), PAUSE, zapni as c_ulong).is_ok()
    }

    /// Posun (A8): zahodí nezahraté rámce a pripraví zariadenie znova; ďalšie merania rátajú rámce od nuly (R5d).
    pub fn zahod(&mut self) {
        let fd = self.subor.as_raw_fd();
        let mut nic = 0u32;
        let _ = sys::ioctl_raz(fd, DROP, &mut nic);
        let _ = sys::ioctl_raz(fd, PREPARE, &mut nic);
        self.zapisanych = 0;
    }

    /// Rámce v zariadení, ktoré ešte nezazneli.
    pub fn oneskorenie(&self) -> Option<i64> {
        let mut d: std::ffi::c_long = 0;
        sys::ioctl_raz(self.subor.as_raw_fd(), DELAY, &mut d).ok().map(|_| d as i64)
    }

    /// Meranie pre hodiny prehrávania (R5c).
    pub fn meranie(&self) -> Option<MeranieZvuku> {
        let d = self.oneskorenie()?;
        Some(MeranieZvuku {
            odovzdanych_ramcov: self.zapisanych,
            oneskorenie_ramcov: d.max(0) as u64,
            monotonny_ns: sys::monotonny_ns(),
        })
    }
}

impl Drop for PrudZvuku {
    fn drop(&mut self) {
        let mut nic = 0u32;
        let _ = sys::ioctl_raz(self.subor.as_raw_fd(), DROP, &mut nic);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// EDID s blokom CTA-861: základný blok (128 B) + rozšírenie s dátovými blokmi.
    fn edid(bloky: &[&[u8]], priznaky: u8) -> Vec<u8> {
        let mut e = vec![0u8; 128];
        e[126] = 1;
        let mut x = vec![0x02, 0x03, 0, priznaky];
        for b in bloky {
            x.extend_from_slice(b);
        }
        x[2] = x.len() as u8;
        x.resize(128, 0);
        e.extend_from_slice(&x);
        e
    }

    #[test]
    fn zvuk_televizora_z_edid() {
        // LPCM 2 k. 32/44,1/48 kHz 16/20/24 b; LPCM 8 k. 48/96 kHz 24 b; AC-3 6 k.; E-AC-3; HDMI VSDB s latenciou
        let zvuk = [0x2C, 0x09, 0x07, 0x07, 0x0F, 0x14, 0x04, 0x15, 0x07, 0x50, 0x57, 0x06, 0x01];
        let vsdb = [0x6A, 0x03, 0x0C, 0x00, 0x10, 0x00, 0x00, 0x00, 0x80, 0x15, 0x0B];
        let z = zvuk_z_edid(&edid(&[&zvuk, &vsdb], 0x40)).unwrap();
        assert_eq!(z.lpcm_kanalov, 8);
        assert_eq!(z.frekvencie, vec![32_000, 44_100, 48_000, 96_000]);
        assert_eq!(z.max_bitov, 24);
        assert!(z.ac3 && z.eac3);
        assert_eq!(z.oneskorenie_ms, Some(20));
        // len príznak „základný zvuk“ bez krátkych popisov
        let z = zvuk_z_edid(&edid(&[], 0x40)).unwrap();
        assert_eq!((z.lpcm_kanalov, z.max_bitov), (2, 16));
        assert_eq!(z.frekvencie, vec![32_000, 44_100, 48_000]);
        // bez zvuku (monitor DVI, alebo CTA bez zvuku)
        assert_eq!(zvuk_z_edid(&[0u8; 128]), None);
        assert_eq!(zvuk_z_edid(&edid(&[], 0x00)), None);
        // poškodená dĺžka bloku nespôsobí pád
        assert_eq!(zvuk_z_edid(&edid(&[&[0x3F, 0x09]], 0)), None);
    }

    #[test]
    fn struktury_a_volania_ako_v_jadre() {
        assert_eq!(HW_REFINE, 0xC260_4110);
        assert_eq!(HW_PARAMS, 0xC260_4111);
        assert_eq!(WRITEI, 0x4018_4150);
        assert_eq!(DELAY, 0x8008_4121);
        assert_eq!(DROP, 0x0000_4143);
        assert_eq!(PAUSE, 0x4004_4145);
    }
}
