//! **Sonda PSI** (ISO/IEC 13818-1 §2.4.4) – z PAT a PMT vyberie podrobnosti, ktoré demultiplexer
//! `orchidea_media::ts` nedrží a Matroska ich potrebuje:
//! - deskriptor titulkov DVB 0x59 (ETSI EN 300 468 §6.2.41): jazyk, subtitling_type, composition_page_id,
//!   ancillary_page_id → `CodecPrivate` stopy `S_DVBSUB`,
//! - deskriptor jazyka ISO 639 0x0A (ISO/IEC 13818-1 §2.6.18): audio_type (1 čisté efekty, 2 pre
//!   nepočujúcich, 3 komentár pre nevidiacich).
//!
//! Sonda dostáva ten istý prúd bajtov ako demultiplexer (po kúskoch) a po prvej úplnej PMT prestane
//! pracovať. Pozná len pakety 188 B (IPTV); pri inom tvare sa podrobnosti doplnia náhradou z obsahu toku.

/// Titulky DVB z deskriptora 0x59 (prvá položka).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitulkyDvb {
    pub jazyk: String,
    pub typ: u8,
    pub kompozicia: u16,
    pub doplnkova: u16,
}

/// Elementárny tok z PMT.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TokSondy {
    pub pid: u16,
    pub typ_toku: u8,
    /// jazyk z deskriptora 0x0A
    pub jazyk: Option<String>,
    pub typ_zvuku: Option<u8>,
    pub titulky: Option<TitulkyDvb>,
    pub teletext: bool,
}

/// Koľko bajtov najviac sonda prehľadá.
const NAJVIAC_BAJTOV: u64 = 32 << 20;

/// Sonda PAT a PMT nad prúdom po kúskoch.
#[derive(Debug, Default)]
pub struct Sonda {
    zvysok: Vec<u8>,
    pmt_pid: Option<u16>,
    /// Rozpracovaná sekcia: (PID, bajty).
    sekcia: Option<(u16, Vec<u8>)>,
    toky: Option<Vec<TokSondy>>,
    prejdenych: u64,
}

/// CRC-32 sekcií PSI (ISO/IEC 13818-1 príloha A: polynóm 0x04C11DB7, začiatok 0xFFFFFFFF, bez zrkadlenia).
pub(crate) fn crc32_mpeg(d: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in d {
        c ^= (b as u32) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04C1_1DB7 } else { c << 1 };
        }
    }
    c
}

impl Sonda {
    pub fn nova() -> Sonda {
        Sonda::default()
    }

    /// PMT je prečítaná alebo sa sonda vzdala.
    pub fn hotova(&self) -> bool {
        self.toky.is_some() || self.prejdenych > NAJVIAC_BAJTOV
    }

    /// Tok podľa PID.
    pub fn tok(&self, pid: u16) -> Option<&TokSondy> {
        self.toky.as_ref()?.iter().find(|t| t.pid == pid)
    }

    /// Spracuje ďalší kúsok prúdu.
    pub fn pridaj(&mut self, d: &[u8]) {
        if self.hotova() {
            return;
        }
        self.prejdenych += d.len() as u64;
        self.zvysok.extend_from_slice(d);
        let mut i = 0;
        while i + 188 <= self.zvysok.len() && self.toky.is_none() {
            if self.zvysok[i] != 0x47 || self.zvysok.get(i + 188).is_some_and(|&b| b != 0x47) {
                i += 1;
                continue;
            }
            let mut p = [0u8; 188];
            p.copy_from_slice(&self.zvysok[i..i + 188]);
            self.paket(&p);
            i += 188;
        }
        self.zvysok.drain(..i);
        if self.toky.is_some() {
            self.zvysok = Vec::new();
        }
    }

    fn paket(&mut self, p: &[u8; 188]) {
        let pid = (((p[1] & 0x1F) as u16) << 8) | p[2] as u16;
        if p[1] & 0x80 != 0 || !(pid == 0 || Some(pid) == self.pmt_pid) {
            return;
        }
        let riadenie = (p[3] >> 4) & 3;
        if riadenie & 1 == 0 {
            return;
        }
        let od = if riadenie & 2 != 0 { 5 + p[4] as usize } else { 4 };
        let Some(data) = p.get(od..) else { return };
        if p[1] & 0x40 != 0 {
            let ukazovatel = *data.first().unwrap_or(&0) as usize;
            let Some(nove) = data.get(1 + ukazovatel..) else { return };
            self.sekcia = Some((pid, nove.to_vec()));
        } else if let Some((spid, buf)) = self.sekcia.as_mut()
            && *spid == pid
        {
            buf.extend_from_slice(data);
        } else {
            return;
        }
        let Some((spid, buf)) = self.sekcia.as_ref() else { return };
        if buf.len() < 3 {
            return;
        }
        let dlzka = 3 + (u16::from_be_bytes([buf[1], buf[2]]) & 0x0FFF) as usize;
        if buf.len() < dlzka {
            return;
        }
        let (spid, s) = (*spid, buf[..dlzka].to_vec());
        self.sekcia = None;
        if s.len() < 12 || crc32_mpeg(&s) != 0 || s[1] & 0x80 == 0 {
            return;
        }
        let telo = &s[8..s.len() - 4];
        match (s[0], spid) {
            (0x00, 0) => {
                self.pmt_pid = telo
                    .chunks_exact(4)
                    .find(|z| u16::from_be_bytes([z[0], z[1]]) != 0)
                    .map(|z| u16::from_be_bytes([z[2], z[3]]) & 0x1FFF);
            }
            (0x02, _) => self.toky = Some(rozober_pmt(telo)),
            _ => {}
        }
    }
}

/// Toky z celej overenej sekcie PMT (table_id 2).
pub(crate) fn sekcia_pmt(s: &[u8]) -> Option<Vec<TokSondy>> {
    (s.first() == Some(&0x02) && s.len() >= 12).then(|| rozober_pmt(&s[8..s.len() - 4]))
}

/// Toky z tela PMT (za hlavičkou sekcie, bez CRC).
fn rozober_pmt(telo: &[u8]) -> Vec<TokSondy> {
    let mut toky = Vec::new();
    if telo.len() < 4 {
        return toky;
    }
    let info = (u16::from_be_bytes([telo[2], telo[3]]) & 0x0FFF) as usize;
    let mut i = 4 + info;
    while i + 5 <= telo.len() {
        let typ_toku = telo[i];
        let pid = u16::from_be_bytes([telo[i + 1], telo[i + 2]]) & 0x1FFF;
        let n = (u16::from_be_bytes([telo[i + 3], telo[i + 4]]) & 0x0FFF) as usize;
        let d = telo.get(i + 5..i + 5 + n).unwrap_or(&[]);
        let mut tok = TokSondy { pid, typ_toku, ..TokSondy::default() };
        let mut k = 0;
        while k + 2 <= d.len() {
            let (tag, m) = (d[k], d[k + 1] as usize);
            let Some(o) = d.get(k + 2..k + 2 + m) else { break };
            match tag {
                0x0A if m >= 4 => {
                    tok.typ_zvuku = Some(o[3]);
                    tok.jazyk = Some(String::from_utf8_lossy(&o[..3]).to_ascii_lowercase());
                }
                0x59 if m >= 8 && tok.titulky.is_none() => {
                    tok.titulky = Some(TitulkyDvb {
                        jazyk: String::from_utf8_lossy(&o[..3]).to_ascii_lowercase(),
                        typ: o[3],
                        kompozicia: u16::from_be_bytes([o[4], o[5]]),
                        doplnkova: u16::from_be_bytes([o[6], o[7]]),
                    });
                }
                0x56 => tok.teletext = true,
                _ => {}
            }
            k += 2 + m;
        }
        toky.push(tok);
        i += 5 + n;
    }
    toky
}
