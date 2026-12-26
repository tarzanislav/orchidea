//! Skúšobný multiplex MPEG-TS poskladaný po bajtoch podľa ISO/IEC 13818-1: PAT, PMT, PES s PTS, pakety
//! 188 B s adaptačným poľom (výplň, random_access_indicator). Obsah tokov je syntetický – sady parametrov
//! H.264 sú platné (320 × 240, profil Baseline), rezy a zvuk sú len vzorky bajtov so správnymi hlavičkami.

#![allow(dead_code)]

/// CRC-32 sekcií PSI (príloha A normy).
pub fn crc32_mpeg(d: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in d {
        c ^= (b as u32) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04C1_1DB7 } else { c << 1 };
        }
    }
    c
}

/// Zapisovač bitov (sady parametrov).
pub struct Bity {
    v: Vec<u8>,
    n: u32,
}

impl Bity {
    pub fn novy() -> Bity {
        Bity { v: Vec::new(), n: 0 }
    }
    pub fn bity(&mut self, hodnota: u64, n: u32) {
        for i in (0..n).rev() {
            if self.n.is_multiple_of(8) {
                self.v.push(0);
            }
            let b = ((hodnota >> i) & 1) as u8;
            *self.v.last_mut().unwrap() |= b << (7 - self.n % 8);
            self.n += 1;
        }
    }
    pub fn ue(&mut self, x: u32) {
        let v = x as u64 + 1;
        let n = 64 - v.leading_zeros();
        self.bity(0, n - 1);
        self.bity(v, n);
    }
    pub fn koniec(mut self) -> Vec<u8> {
        self.bity(1, 1);
        while !self.n.is_multiple_of(8) {
            self.bity(0, 1);
        }
        self.v
    }
}

/// SPS H.264 Baseline 320 × 240.
pub fn sps_h264() -> Vec<u8> {
    let mut b = Bity::novy();
    b.bity(0x67, 8);
    b.bity(66, 8);
    b.bity(0xC0, 8);
    b.bity(30, 8);
    b.ue(0); // seq_parameter_set_id
    b.ue(0); // log2_max_frame_num_minus4
    b.ue(2); // pic_order_cnt_type
    b.ue(1); // max_num_ref_frames
    b.bity(0, 1); // gaps_in_frame_num_value_allowed_flag
    b.ue(19); // pic_width_in_mbs_minus1 → 320
    b.ue(14); // pic_height_in_map_units_minus1 → 240
    b.bity(1, 1); // frame_mbs_only_flag
    b.bity(1, 1); // direct_8x8_inference_flag
    b.bity(0, 1); // frame_cropping_flag
    b.bity(0, 1); // vui_parameters_present_flag
    b.koniec()
}

/// PPS H.264.
pub fn pps_h264() -> Vec<u8> {
    let mut b = Bity::novy();
    b.bity(0x68, 8);
    b.ue(0);
    b.ue(0);
    b.bity(0, 2);
    b.ue(0);
    b.ue(0);
    b.ue(0);
    b.bity(0, 3);
    b.ue(0);
    b.ue(0);
    b.ue(0);
    b.bity(0, 3);
    b.koniec()
}

/// Prístupová jednotka H.264 v tvare Annex B: AUD, pri kľúčovej snímke SPS a PPS, rez IDR alebo P.
pub fn snimka_h264(kluc: bool, cislo: usize) -> Vec<u8> {
    let mut d = vec![0, 0, 0, 1, 0x09, 0xF0];
    if kluc {
        d.extend_from_slice(&[0, 0, 0, 1]);
        d.extend_from_slice(&sps_h264());
        d.extend_from_slice(&[0, 0, 0, 1]);
        d.extend_from_slice(&pps_h264());
    }
    d.extend_from_slice(&[0, 0, 1, if kluc { 0x65 } else { 0x41 }, 0x88]);
    let n = if kluc { 1500 } else { 300 + cislo % 50 };
    // vzorka bez nulových bajtov – v rezoch nevznikne počiatočný kód
    d.extend((0..n).map(|i| ((i * 7 + cislo * 13) % 255) as u8 | 1));
    d
}

/// Rámec ADTS: AAC LC, 48 kHz, 2 kanály, `n` bajtov údajov.
pub fn ramec_adts(n: usize, vzor: u8) -> Vec<u8> {
    let dlzka = 7 + n;
    let mut d = vec![
        0xFF,
        0xF1,
        (1 << 6) | (3 << 2),
        (2 << 6) | ((dlzka >> 11) & 3) as u8,
        ((dlzka >> 3) & 0xFF) as u8,
        (((dlzka & 7) << 5) as u8) | 0x1F,
        0xFC,
    ];
    d.extend((0..n).map(|i| vzor.wrapping_add(i as u8) | 1));
    d
}

/// PES titulkov DVB: segment zloženia stránky (page_time_out) a koniec zobrazovanej sady.
pub fn pes_dvb(stranka: u16, cas_s: u8) -> Vec<u8> {
    let p = stranka.to_be_bytes();
    vec![0x20, 0x00, 0x0F, 0x10, p[0], p[1], 0x00, 0x02, cas_s, 0x04, 0x0F, 0x80, p[0], p[1], 0, 0, 0xFF]
}

/// Multiplex transportných paketov.
pub struct Mux {
    pub out: Vec<u8>,
    cc: Vec<u8>,
}

impl Default for Mux {
    fn default() -> Self {
        Mux { out: Vec::new(), cc: vec![0; 8192] }
    }
}

impl Mux {
    /// Jeden transportný paket; vráti počet použitých bajtov užitočných údajov.
    fn paket(&mut self, pid: u16, pusi: bool, rai: bool, udaje: &[u8]) -> usize {
        let miesto = if rai { 182 } else { 184 };
        let n = udaje.len().min(miesto);
        let cc = self.cc[pid as usize];
        self.cc[pid as usize] = (cc + 1) & 0x0F;
        let mut p = vec![0x47, ((pusi as u8) << 6) | (pid >> 8) as u8, pid as u8];
        if n == 184 {
            p.push(0x10 | cc);
        } else {
            p.push(0x30 | cc);
            let af = 184 - n; // celé adaptačné pole vrátane bajtu dĺžky
            p.push((af - 1) as u8);
            if af >= 2 {
                p.push(if rai { 0x40 } else { 0 });
                p.resize(p.len() + af - 2, 0xFF);
            }
        }
        p.extend_from_slice(&udaje[..n]);
        assert_eq!(p.len(), 188);
        self.out.extend_from_slice(&p);
        n
    }

    /// Sekcia PSI v jednom pakete (ukazovateľ 0, zvyšok výplň 0xFF).
    pub fn psi(&mut self, pid: u16, sekcia: &[u8]) {
        let mut d = vec![0];
        d.extend_from_slice(sekcia);
        d.resize(184, 0xFF);
        self.paket(pid, true, false, &d);
    }

    /// PES s PTS; `ohraniceny` = PES_packet_length vyplnená (zvuk, titulky), inak 0 (video).
    pub fn pes(&mut self, pid: u16, id: u8, pts: u64, data: &[u8], ohraniceny: bool, rai: bool) {
        let pts = pts & ((1 << 33) - 1);
        let mut d = vec![0, 0, 1, id, 0, 0, 0x80, 0x80, 5];
        d.push(0x21 | (((pts >> 30) & 7) << 1) as u8);
        d.push((pts >> 22) as u8);
        d.push(((((pts >> 15) & 0x7F) << 1) | 1) as u8);
        d.push((pts >> 7) as u8);
        d.push((((pts & 0x7F) << 1) | 1) as u8);
        d.extend_from_slice(data);
        if ohraniceny {
            let n = (d.len() - 6) as u16;
            d[4..6].copy_from_slice(&n.to_be_bytes());
        }
        let mut i = 0;
        let mut prvy = true;
        while i < d.len() {
            i += self.paket(pid, prvy, prvy && rai, &d[i..]);
            prvy = false;
        }
    }
}

/// Sekcia PSI s CRC.
fn sekcia(tabulka: u8, cislo: u16, telo: &[u8]) -> Vec<u8> {
    let dlzka = (5 + telo.len() + 4) as u16;
    let mut s = vec![tabulka, 0xB0 | (dlzka >> 8) as u8, dlzka as u8];
    s.extend_from_slice(&cislo.to_be_bytes());
    s.extend_from_slice(&[0xC1, 0, 0]);
    s.extend_from_slice(telo);
    let c = crc32_mpeg(&s);
    s.extend_from_slice(&c.to_be_bytes());
    s
}

pub const PID_PMT: u16 = 0x1000;
pub const PID_VIDEO: u16 = 0x100;

pub fn pat() -> Vec<u8> {
    let mut t = 1u16.to_be_bytes().to_vec();
    t.extend_from_slice(&(0xE000 | PID_PMT).to_be_bytes());
    sekcia(0x00, 1, &t)
}

/// PMT: (typ toku, PID, deskriptory).
pub fn pmt(toky: &[(u8, u16, Vec<u8>)]) -> Vec<u8> {
    let mut t = (0xE000 | PID_VIDEO).to_be_bytes().to_vec();
    t.extend_from_slice(&[0xF0, 0x00]);
    for (typ, pid, desk) in toky {
        t.push(*typ);
        t.extend_from_slice(&(0xE000 | pid).to_be_bytes());
        t.extend_from_slice(&(0xF000 | desk.len() as u16).to_be_bytes());
        t.extend_from_slice(desk);
    }
    sekcia(0x02, 1, &t)
}

/// Zvuková stopa skúšobného prúdu.
#[derive(Clone)]
pub struct Zvuk {
    pub pid: u16,
    pub jazyk: &'static str,
    pub typ_zvuku: u8,
}

/// Nastavenie skúšobného prúdu.
#[derive(Clone)]
pub struct Nastavenie {
    pub zaciatok_pts: u64,
    pub sekund: u32,
    pub video: bool,
    pub zvuky: Vec<Zvuk>,
    /// PID, jazyk, subtitling_type, composition a ancillary page titulkov DVB.
    pub titulky: Option<(u16, &'static str, u8, u16, u16)>,
    pub teletext: Option<(u16, &'static str)>,
}

impl Default for Nastavenie {
    fn default() -> Self {
        Nastavenie {
            zaciatok_pts: 900_000,
            sekund: 4,
            video: true,
            zvuky: vec![
                Zvuk { pid: 0x101, jazyk: "slk", typ_zvuku: 0 },
                Zvuk { pid: 0x102, jazyk: "eng", typ_zvuku: 0 },
            ],
            titulky: Some((0x103, "ces", 0x10, 1, 2)),
            teletext: Some((0x104, "slk")),
        }
    }
}

/// Udalosť multiplexu.
enum Udalost {
    Video(usize),
    Zvuk(usize, usize),
    Titulky(usize),
    Teletext(usize),
}

/// Poskladá prúd: video 25 snímok/s s kľúčovou snímkou každú sekundu, zvuk AAC po dvoch rámcoch v PES
/// (2 × 1024 vzoriek pri 48 kHz), titulky a teletext raz za sekundu; PAT a PMT každých 0,4 s.
pub fn prud(n: &Nastavenie) -> Vec<u8> {
    let mut toky = Vec::new();
    if n.video {
        toky.push((0x1B, PID_VIDEO, vec![]));
    }
    for z in &n.zvuky {
        let j = z.jazyk.as_bytes();
        toky.push((0x0F, z.pid, vec![0x0A, 4, j[0], j[1], j[2], z.typ_zvuku]));
    }
    if let Some((pid, jazyk, typ, komp, dopl)) = n.titulky {
        let j = jazyk.as_bytes();
        let (k, d) = (komp.to_be_bytes(), dopl.to_be_bytes());
        toky.push((0x06, pid, vec![0x59, 8, j[0], j[1], j[2], typ, k[0], k[1], d[0], d[1]]));
    }
    if let Some((pid, jazyk)) = n.teletext {
        let j = jazyk.as_bytes();
        toky.push((0x06, pid, vec![0x56, 5, j[0], j[1], j[2], 0x09, 0x00]));
    }
    let pmt = pmt(&toky);
    let pat = pat();
    let mut udalosti: Vec<(u64, u8, Udalost)> = Vec::new();
    let koniec = n.sekund as u64 * 90_000;
    if n.video {
        for i in 0..(n.sekund as usize * 25) {
            udalosti.push((i as u64 * 3600, 0, Udalost::Video(i)));
        }
    }
    for (k, _) in n.zvuky.iter().enumerate() {
        let mut i = 0usize;
        while (i as u64 * 3840) < koniec {
            udalosti.push((i as u64 * 3840, 1, Udalost::Zvuk(k, i)));
            i += 1;
        }
    }
    for s in 0..n.sekund as usize {
        if n.titulky.is_some() {
            udalosti.push((s as u64 * 90_000 + 45_000, 2, Udalost::Titulky(s)));
        }
        if n.teletext.is_some() {
            udalosti.push((s as u64 * 90_000 + 45_000, 3, Udalost::Teletext(s)));
        }
    }
    udalosti.sort_by_key(|u| (u.0, u.1));
    let mut m = Mux::default();
    let mut posledne_psi = None;
    for (t, _, u) in udalosti {
        if posledne_psi.is_none_or(|p| t >= p + 36_000) {
            m.psi(0, &pat);
            m.psi(PID_PMT, &pmt);
            posledne_psi = Some(t);
        }
        let pts = n.zaciatok_pts + t;
        match u {
            Udalost::Video(i) => {
                let kluc = i % 25 == 0;
                m.pes(PID_VIDEO, 0xE0, pts, &snimka_h264(kluc, i), false, kluc);
            }
            Udalost::Zvuk(k, i) => {
                let mut d = ramec_adts(90 + i % 7, (k * 50 + i) as u8);
                d.extend_from_slice(&ramec_adts(91 + i % 5, (k * 50 + i + 1) as u8));
                m.pes(n.zvuky[k].pid, 0xC0 + k as u8, pts, &d, true, true);
            }
            Udalost::Titulky(_) => {
                let (pid, _, _, komp, _) = n.titulky.unwrap();
                m.pes(pid, 0xBD, pts, &pes_dvb(komp, 5), true, true);
            }
            Udalost::Teletext(s) => {
                let (pid, _) = n.teletext.unwrap();
                let mut d = vec![0x10];
                for _ in 0..2 {
                    d.extend_from_slice(&[0x02, 44]);
                    d.extend((0..44).map(|i| (i as u8).wrapping_add(s as u8) | 0x80));
                }
                m.pes(pid, 0xBD, pts, &d, true, true);
            }
        }
    }
    m.out
}
