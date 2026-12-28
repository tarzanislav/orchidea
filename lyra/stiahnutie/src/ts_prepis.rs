//! **Zjednotenie čísiel tokov MPEG-TS** – keď sa uprostred záznamu zmení tabuľka programu (PMT; ISO/IEC 13818-1
//! §2.4.4.8), napríklad pri reklamnom bloku z iného zdroja, obraz a zvuk pokračujú pod inými PID. Demultiplexer aj
//! hlavička Matrosky vychádzajú z prvej tabuľky, takže by celý zvyšok ticho zmizol. Prepis za behu vráti tokom PID,
//! ktorý mali na začiatku: rovnaký typ toku a jazyk, inak rovnaký typ v poradí. Tok, ktorý na začiatku nebol, sa
//! zahodí (nulový PID), aby sa nepomiešal s iným.
//!
//! Pozná pakety 188 B a jeden program; iné prúdy nechá bez zmeny.

use crate::psi::{TokSondy, sekcia_pmt};
use std::collections::HashMap;

const PAKET: usize = 188;
const NULOVY: u16 = 0x1FFF;

/// Prepis PID nad prúdom po kúskoch.
#[derive(Debug, Default)]
pub struct PrepisTs {
    zvysok: Vec<u8>,
    pmt_pid: Option<u16>,
    viac_programov: bool,
    /// rozpracovaná sekcia (PID, bajty)
    sekcia: Option<(u16, Vec<u8>)>,
    prve: Option<Vec<TokSondy>>,
    terajsie: Vec<TokSondy>,
    mapa: HashMap<u16, u16>,
    zmien: u32,
    /// užitočné bajty podľa (pôvodného) PID; tok, ktorý sa zahodil, pod nulovým
    bajty: HashMap<u16, u64>,
    /// bajty mimo synchronizácie (poškodený prúd)
    mimo: u64,
}

impl PrepisTs {
    /// Koľko ráz sa tabuľka programu zmenila tak, že bolo treba prepisovať.
    pub fn zmien(&self) -> u32 {
        self.zmien
    }

    /// Užitočné bajty (bez výplne a tabuliek), ktoré mali skončiť v súbore: všetky toky okrem `vynechane` a aj
    /// to, v čom sa nedali nájsť pakety.
    pub fn uzitocnych(&self, vynechane: &[u16]) -> u64 {
        self.bajty.iter().filter(|(p, _)| !vynechane.contains(p)).map(|(_, b)| b).sum::<u64>() + self.mimo
    }

    /// Ďalšie bajty prúdu → bajty na spracovanie (neúplný paket na konci počká).
    pub fn pridaj(&mut self, d: &[u8]) -> Vec<u8> {
        let mut v = std::mem::take(&mut self.zvysok);
        v.extend_from_slice(d);
        let mut i = 0;
        while i + PAKET <= v.len() {
            if v[i] != 0x47 || v.get(i + PAKET).is_some_and(|&b| b != 0x47) {
                // mimo synchronizácie: bajt prejde bez zmeny, poradí si demultiplexer
                self.mimo += 1;
                i += 1;
                continue;
            }
            self.paket(&mut v[i..i + PAKET]);
            i += PAKET;
        }
        self.zvysok = v.split_off(i);
        v
    }

    /// Koniec prúdu alebo hranica segmentu – zvyšok bez zmeny.
    pub fn zvysok(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.zvysok)
    }

    fn paket(&mut self, p: &mut [u8]) {
        let pid = (u16::from(p[1] & 0x1F) << 8) | u16::from(p[2]);
        if pid == 0 || Some(pid) == self.pmt_pid {
            if p[1] & 0x80 == 0 {
                self.tabulka(pid, p);
            }
            return;
        }
        if pid == NULOVY {
            return;
        }
        let ciel = self.mapa.get(&pid).copied();
        let udaje = match (p[3] >> 4) & 3 {
            1 => PAKET - 4,
            3 => (PAKET - 5).saturating_sub(p[4] as usize),
            _ => 0,
        };
        *self.bajty.entry(ciel.unwrap_or(pid)).or_default() += udaje as u64;
        if let Some(novy) = ciel {
            p[1] = (p[1] & 0xE0) | (novy >> 8) as u8;
            p[2] = novy as u8;
        }
    }

    fn tabulka(&mut self, pid: u16, p: &[u8]) {
        let riadenie = (p[3] >> 4) & 3;
        if riadenie & 1 == 0 {
            return;
        }
        let od = if riadenie & 2 != 0 { 5 + p[4] as usize } else { 4 };
        let Some(data) = p.get(od..) else { return };
        if p[1] & 0x40 != 0 {
            let u = *data.first().unwrap_or(&0) as usize;
            let Some(nove) = data.get(1 + u..) else { return };
            self.sekcia = Some((pid, nove.to_vec()));
        } else if let Some((s, b)) = self.sekcia.as_mut()
            && *s == pid
        {
            b.extend_from_slice(data);
        } else {
            return;
        }
        let Some((_, b)) = self.sekcia.as_ref() else { return };
        if b.len() < 3 {
            return;
        }
        let n = 3 + (u16::from_be_bytes([b[1], b[2]]) & 0x0FFF) as usize;
        if b.len() < n {
            return;
        }
        let s = b[..n].to_vec();
        self.sekcia = None;
        if s.len() < 12 || crate::psi::crc32_mpeg(&s) != 0 || s[5] & 1 == 0 {
            return;
        }
        if pid == 0 {
            let programy: Vec<u16> = s[8..s.len() - 4]
                .chunks_exact(4)
                .filter(|z| z[0] != 0 || z[1] != 0)
                .map(|z| u16::from_be_bytes([z[2], z[3]]) & 0x1FFF)
                .collect();
            self.viac_programov |= programy.len() > 1;
            if let [jediny] = programy[..] {
                self.pmt_pid = Some(jediny);
            }
        } else if let Some(toky) = sekcia_pmt(&s) {
            self.nova_tabulka(toky);
        }
    }

    fn nova_tabulka(&mut self, toky: Vec<TokSondy>) {
        let Some(prve) = &self.prve else {
            self.terajsie = toky.clone();
            self.prve = Some(toky);
            return;
        };
        if self.viac_programov || toky == self.terajsie {
            return;
        }
        let mut volne: Vec<&TokSondy> = prve.iter().collect();
        let mut mapa = HashMap::new();
        let mut zostava: Vec<&TokSondy> = Vec::new();
        // najprv rovnaký PID a typ, potom typ a jazyk, nakoniec typ v poradí
        for t in &toky {
            match volne.iter().position(|x| x.pid == t.pid && x.typ_toku == t.typ_toku) {
                Some(i) => {
                    volne.remove(i);
                }
                None => zostava.push(t),
            }
        }
        for presne in [true, false] {
            zostava.retain(|t| {
                let sedi = |x: &&TokSondy| x.typ_toku == t.typ_toku && (!presne || x.jazyk == t.jazyk);
                match volne.iter().position(sedi) {
                    Some(i) => {
                        mapa.insert(t.pid, volne.remove(i).pid);
                        false
                    }
                    None => true,
                }
            });
        }
        for t in zostava {
            mapa.insert(t.pid, NULOVY);
        }
        if mapa != self.mapa {
            self.zmien += 1;
        }
        self.mapa = mapa;
        self.terajsie = toky;
    }
}
