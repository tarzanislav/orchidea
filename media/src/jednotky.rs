//! **Obrazy z toku videa.** V súboroch MPG a VOB sa PES začína kdekoľvek, preto sa obrazy (prístupové jednotky)
//! vyrežú podľa počiatočných kódov: MPEG-1 a MPEG-2 (ISO/IEC 13818-2), MPEG-4 časť 2, H.264 a HEVC. Dve polia
//! jedného obrazu MPEG-2 idú spolu.
//!
//! Časovú značku tam má len niektorý obraz, často jeden z polsekundy. [`Casovac`] dopočíta ostatné: obrazy B sa
//! zobrazia hneď, obraz I alebo P až po nich, každý trvá toľko polí, koľko tok udáva (aj pri filme 3 : 2).

use crate::paket::Paket;
use crate::sps;
use crate::stopa::Kodek;
use crate::ts::za_pociatocnymi_kodmi;
use std::collections::VecDeque;

/// Koľko bajtov od počiatočného kódu treba vidieť.
const NAHLAD: usize = 8;

/// Obraz vyrezaný z toku a značka PES, v ktorom začína.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Jednotka {
    pub data: Vec<u8>,
    pub pts: Option<i64>,
    pub pozicia: u64,
}

/// Delenie toku na obrazy.
#[derive(Debug)]
pub(crate) struct Delic {
    kodek: Kodek,
    tok: Vec<u8>,
    /// začiatky PES: (miesto v toku, PTS, poloha v súbore)
    znacky: VecDeque<(usize, Option<i64>, u64)>,
    /// značka rozpracovaného obrazu
    znacka: (Option<i64>, u64),
    prezrete: usize,
    /// obraz sa už začal (na začiatku toku), už má rez, počet polí (0 = celá snímka)
    zacaty: bool,
    ma_rez: bool,
    poli: u8,
}

impl Delic {
    pub fn novy(kodek: Kodek) -> Self {
        Self {
            kodek,
            tok: Vec::new(),
            znacky: VecDeque::new(),
            znacka: (None, 0),
            prezrete: 0,
            zacaty: false,
            ma_rez: false,
            poli: 0,
        }
    }

    pub fn vynuluj(&mut self) {
        *self = Self::novy(self.kodek.clone());
    }

    /// Pridá údaje jedného PES; `false` = obraz by prerástol `najviac` bajtov, začalo sa odznova.
    pub fn pridaj(&mut self, data: &[u8], pts: Option<i64>, pozicia: u64, najviac: usize) -> bool {
        let zmesti = self.tok.len() + data.len() <= najviac;
        if !zmesti {
            self.vynuluj();
        }
        self.znacky.push_back((self.tok.len(), pts, pozicia));
        self.tok.extend_from_slice(data);
        zmesti
    }

    /// Začína tu nový obraz (hlavička pred ním alebo prvý rez)? A je to rez?
    fn druh(&self, i: usize) -> (bool, bool) {
        let bajt = |k: usize| self.tok.get(i + 3 + k).copied().unwrap_or(0);
        let c = bajt(0);
        match self.kodek {
            Kodek::H264 => match c & 0x1F {
                1 | 5 => (bajt(1) & 0x80 != 0, true),
                2..=4 => (false, true),
                6..=9 | 14..=18 => (true, false),
                _ => (false, false),
            },
            Kodek::Hevc => match c >> 1 & 0x3F {
                0..=31 => (bajt(2) & 0x80 != 0, true),
                32..=35 | 39 | 41..=44 | 48..=55 => (true, false),
                _ => (false, false),
            },
            Kodek::Mpeg4Cast2 => (c == 0xB6 || c == 0xB3 || c == 0xB0 || c < 0x30, c == 0xB6),
            _ => (matches!(c, 0x00 | 0xB3 | 0xB8), (0x01..=0xAF).contains(&c)),
        }
    }

    /// Ďalší celý obraz; `koniec` = za tokom už nič nepríde.
    pub fn dalsia(&mut self, koniec: bool) -> Option<Jednotka> {
        let mpeg = self.kodek == Kodek::Mpeg2Video;
        let nahlad = if koniec { 3 } else { NAHLAD };
        while self.prezrete + nahlad < self.tok.len() {
            let i = self.prezrete;
            if self.tok[i + 2] > 1 {
                self.prezrete += 3;
                continue;
            }
            if self.tok[i..i + 3] != [0, 0, 1] {
                self.prezrete += 1;
                continue;
            }
            let (zacina, rez) = self.druh(i);
            let mut hotovy = None;
            if zacina && self.ma_rez && self.poli == 1 && self.tok[i + 3] == 0 {
                // druhé pole toho istého obrazu
                (self.ma_rez, self.poli) = (false, 2);
            } else if zacina && (self.ma_rez || !self.zacaty) {
                // nula pred počiatočným kódom H.264 a HEVC patrí k nemu
                let nula = usize::from(!mpeg && i > 0 && self.tok[i - 1] == 0);
                hotovy = self.odrez(i - nula, i);
            }
            let i = self.prezrete;
            self.ma_rez |= rez;
            if mpeg && self.poli == 0 && self.tok.get(i + 3) == Some(&0xB5) {
                // rozšírenie obrazu (8): picture_structure 1 a 2 sú polia
                let snimka = |d: &[u8]| d[0] >> 4 != 8 || d[2] & 3 == 3;
                self.poli = u8::from(self.tok.get(i + 4..i + 7).is_some_and(|d| !snimka(d)));
            }
            self.prezrete += 3;
            if hotovy.is_some() {
                return hotovy;
            }
        }
        if koniec && self.zacaty && self.ma_rez {
            return self.odrez(self.tok.len(), usize::MAX);
        }
        None
    }

    /// Ukončí obraz pred miestom `kde` a začne ďalší, ktorého počiatočný kód je na `kod`.
    fn odrez(&mut self, kde: usize, kod: usize) -> Option<Jednotka> {
        let zvysok = self.tok.split_off(kde);
        let data = std::mem::replace(&mut self.tok, zvysok);
        let (pts, pozicia) = self.znacka;
        let hotovy = (self.zacaty && self.ma_rez).then_some(Jednotka { data, pts, pozicia });
        // čas PES platí pre prvý obraz, ktorý v ňom začína
        self.znacka.0 = None;
        while let Some((_, pts, pozicia)) = self.znacky.pop_front_if(|z| z.0 <= kod) {
            self.znacka = (pts, pozicia);
        }
        for z in &mut self.znacky {
            z.0 -= kde;
        }
        (self.zacaty, self.ma_rez, self.poli) = (true, false, 0);
        self.prezrete = kod.saturating_sub(kde).min(self.tok.len());
        hotovy
    }
}

/// Čo treba o obraze MPEG-1 a MPEG-2 vedieť na výpočet času.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Obraz {
    /// obraz B sa zobrazí hneď
    b: bool,
    /// poradie zobrazenia v skupine
    poradie: i64,
    /// ako dlho svieti, v poliach
    poli: i64,
}

/// Dopočítanie časov obrazov MPEG-1 a MPEG-2 v tikoch 90 kHz.
#[derive(Debug, Default)]
pub(crate) struct Casovac {
    /// polí za sekundu ako zlomok; snímky vždy celé
    poli_za_s: Option<(i64, i64)>,
    progresivne: bool,
    /// čas ďalšieho zobrazeného obrazu: základ a polia od neho
    dalsi: Option<(i64, i64)>,
    /// posledný obraz I alebo P, ktorý sa ešte nezobrazil, a jeho čas z toku
    drzany: Option<(Obraz, Option<i64>)>,
    /// pakety, ktoré čakajú na čas držaného obrazu
    cakaju: VecDeque<Paket>,
}

impl Casovac {
    pub fn vynuluj(&mut self) {
        *self = Self { poli_za_s: self.poli_za_s, progresivne: self.progresivne, ..Self::default() };
    }

    fn tiky(&self, poli: i64) -> i64 {
        let (n, d) = self.poli_za_s.unwrap_or((50, 1));
        (poli * 90_000 * d + n / 2).div_euclid(n)
    }

    fn rozober(&mut self, d: &[u8]) -> Option<Obraz> {
        let (mut obraz, mut obrazov, mut opakovat, mut horne) = (None, 0, false, false);
        za_pociatocnymi_kodmi(d, |k| -> Option<()> {
            let e = k.get(1..5)?;
            match k[0] {
                0xB3 => {
                    let f = sps::mpeg2(e).and_then(|v| v.snimkova_frekvencia);
                    self.poli_za_s = f.map(|f| (2 * f.citatel(), f.menovatel() as i64)).or(self.poli_za_s);
                    self.progresivne = false;
                }
                0xB5 if e[0] >> 4 == 1 => self.progresivne = e[1] & 8 != 0,
                0xB5 if e[0] >> 4 == 8 && obrazov == 1 => {
                    (horne, opakovat) = (e[3] & 0x80 != 0, e[3] & 2 != 0);
                }
                0x00 => {
                    obrazov += 1;
                    let poradie = i64::from(e[0]) << 2 | i64::from(e[1] >> 6);
                    obraz.get_or_insert((e[1] >> 3 & 7 == 3, poradie));
                }
                _ => {}
            }
            None
        });
        let (b, poradie) = obraz?;
        let poli = match (self.progresivne, opakovat) {
            (true, true) if horne => 6,
            (true, true) => 4,
            (false, true) => 3,
            _ => 2,
        };
        Some(Obraz { b, poradie, poli })
    }

    /// Prijme obraz v poradí toku (čas = značka z toku) a hotové pakety pridá do `von`.
    pub fn pridaj(&mut self, mut p: Paket, von: &mut VecDeque<Paket>) {
        let Some(o) = self.rozober(&p.data) else {
            self.cakaju.push_back(p);
            return self.vydaj(von);
        };
        p.trvanie = Some(self.tiky(o.poli));
        if o.b {
            let podla_drzaneho = || {
                let (d, cas) = self.drzany.as_ref()?;
                Some((*cas)? - self.tiky(2 * (d.poradie - o.poradie)))
            };
            let znacka = p.pts;
            p.pts = znacka.or_else(|| self.cas()).or_else(podla_drzaneho);
            self.zobraz(p.pts, znacka.is_some(), o.poli);
        } else {
            self.koniec(von);
            self.drzany = Some((o, p.pts));
        }
        self.cakaju.push_back(p);
        if self.drzany.is_none_or(|d| d.1.is_some()) || self.cakaju.len() > 100 {
            self.vydaj(von);
        }
    }

    pub fn koniec(&mut self, von: &mut VecDeque<Paket>) {
        self.zobraz_drzany();
        self.vydaj(von);
    }

    fn vydaj(&mut self, von: &mut VecDeque<Paket>) {
        von.append(&mut self.cakaju);
    }

    fn cas(&self) -> Option<i64> {
        self.dalsi.map(|(zaklad, poli)| zaklad + self.tiky(poli))
    }

    /// Obraz sa zobrazil v čase `pts`; značka z toku je nový základ.
    fn zobraz(&mut self, pts: Option<i64>, znacka: bool, poli: i64) {
        self.dalsi = match (self.dalsi, pts) {
            (Some((zaklad, od)), _) if !znacka => Some((zaklad, od + poli)),
            (_, Some(t)) => Some((t, poli)),
            _ => None,
        };
    }

    fn zobraz_drzany(&mut self) {
        let Some((o, znacka)) = self.drzany.take() else { return };
        let pts = znacka.or_else(|| self.cas());
        if znacka.is_none()
            && let Some(p) = self.cakaju.front_mut()
        {
            p.pts = pts;
        }
        self.zobraz(pts, znacka.is_some(), o.poli);
    }
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;

    /// Obraz MPEG-2: hlavička (poradie, druh 1 = I, 2 = P, 3 = B), rozšírenie so štruktúrou, dva rezy.
    pub(crate) fn obraz(poradie: u16, druh: u8, struktura: u8, opakovat: bool) -> Vec<u8> {
        let mut v = vec![0, 0, 1, 0, (poradie >> 2) as u8, (poradie << 6) as u8 | druh << 3, 0xFF, 0xF8];
        v.extend([0, 0, 1, 0xB5, 0x8F, 0xFF, 0xF0 | struktura, 0x80 | u8::from(opakovat) << 1, 0x80]);
        v.extend([0, 0, 1, 1, 9, 9, 9, 0, 0, 1, 2, 8, 8, 8]);
        v
    }

    /// Sekvencia 720 × 480, 30000/1001 snímok, s rozšírením.
    pub(crate) fn sekvencia() -> Vec<u8> {
        let mut v = vec![0, 0, 1, 0xB3, 0x2D, 0x01, 0xE0, 0x24, 0xFF, 0xFF, 0xE0, 0x18];
        v.extend([0, 0, 1, 0xB5, 0x14, 0x82, 0x00, 0x01, 0x00, 0x00]);
        v
    }

    fn vsetky(d: &mut Delic) -> Vec<Jednotka> {
        std::iter::from_fn(|| d.dalsia(true)).collect()
    }

    #[test]
    fn delenie_mpeg2_po_kuskoch() {
        let casti = [
            [sekvencia(), obraz(2, 1, 3, false)].concat(),
            // dve polia jedného obrazu, potom samostatná snímka
            [obraz(0, 3, 1, false), obraz(0, 3, 2, false)].concat(),
            obraz(1, 3, 3, false),
            [vec![0, 0, 1, 0xB8, 0, 0, 0, 0], obraz(0, 1, 3, false)].concat(),
        ];
        // pred prvým začiatkom je zvyšok predošlého obrazu
        let tok = [vec![7, 7, 0, 0, 1, 5, 7], casti.concat()].concat();
        for kus in [1, 3, 10, 1000] {
            let mut d = Delic::novy(Kodek::Mpeg2Video);
            let mut von = Vec::new();
            for (i, k) in tok.chunks(kus).enumerate() {
                assert!(d.pridaj(k, Some(i as i64), (i * kus) as u64, 1 << 20));
                von.extend(std::iter::from_fn(|| d.dalsia(false)));
            }
            von.extend(vsetky(&mut d));
            assert_eq!(von.iter().map(|j| &j.data).collect::<Vec<_>>(), casti.iter().collect::<Vec<_>>());
            // značka PES, v ktorom obraz začína; druhý obraz v tom istom PES je bez nej
            let zaciatky = [7, 7 + casti[0].len(), 7 + casti[0].len() + casti[1].len()];
            for (j, z) in von.iter().zip(zaciatky).take(if kus < 1000 { 3 } else { 1 }) {
                assert_eq!((j.pts, j.pozicia), (Some((z / kus) as i64), (z / kus * kus) as u64), "{kus}");
            }
            assert!(kus < 1000 || von[1..].iter().all(|j| j.pts.is_none()));
        }
    }

    #[test]
    fn delenie_h264_a_hevc() {
        let nal = |b: &[u8]| [&[0, 0, 0, 1][..], b].concat();
        let a = [nal(&[0x67, 1, 2]), nal(&[0x68, 1]), nal(&[0x65, 0x88, 5]), nal(&[0x65, 0x20, 5])].concat();
        let b = nal(&[0x41, 0x9A, 1]);
        let mut d = Delic::novy(Kodek::H264);
        d.pridaj(&[a.clone(), b.clone()].concat(), None, 0, 1000);
        assert_eq!(vsetky(&mut d).into_iter().map(|j| j.data).collect::<Vec<_>>(), [a, b]);
        let a = [nal(&[0x40, 1, 2]), nal(&[0x26, 1, 0x80, 5]), nal(&[0x26, 1, 0x40, 5])].concat();
        let b = nal(&[0x02, 1, 0x80, 1]);
        let mut d = Delic::novy(Kodek::Hevc);
        d.pridaj(&[a.clone(), b.clone()].concat(), None, 0, 1000);
        assert_eq!(vsetky(&mut d).into_iter().map(|j| j.data).collect::<Vec<_>>(), [a, b]);
    }

    /// Časy z jednej značky: poradie toku I0 P3 B1 B2 P6 B4 B5, film 3 : 2 (opakované pole pri každom druhom).
    #[test]
    fn casy_z_jednej_znacky() {
        let mut c = Casovac::default();
        let mut von = VecDeque::new();
        // (poradie, druh, opakované pole); prvé má v toku značku 9000
        let tok = [
            (0, 1, true),
            (3, 2, false),
            (1, 3, false),
            (2, 3, true),
            (6, 2, true),
            (4, 3, true),
            (5, 3, false),
        ];
        for (i, (poradie, druh, opakovat)) in tok.into_iter().enumerate() {
            let mut data = if i == 0 { sekvencia() } else { Vec::new() };
            data.extend(obraz(poradie, druh, 3, opakovat));
            c.pridaj(Paket { data, pts: (i == 0).then_some(9000), ..Paket::default() }, &mut von);
        }
        c.koniec(&mut von);
        let pole = 1501.5;
        let cas = |poli: i32| (9000.0 + f64::from(poli) * pole + 0.5) as i64;
        let ocak = [0, 8, 3, 5, 15, 10, 13].map(|p| Some(cas(p)));
        assert_eq!(von.iter().map(|p| p.pts).collect::<Vec<_>>(), ocak);
        assert_eq!(von[0].trvanie, Some(4505));
        // po posune: značka až na obraze I, obrazy B pred ním dostanú čas podľa poradia
        c.vynuluj();
        for (poradie, druh, pts) in [(2, 1, Some(90_000)), (0, 3, None), (1, 3, None)] {
            c.pridaj(Paket { data: obraz(poradie, druh, 3, false), pts, ..Paket::default() }, &mut von);
        }
        assert_eq!(von.iter().skip(7).map(|p| p.pts.unwrap()).collect::<Vec<_>>(), [90_000, 83_994, 86_997]);
    }
}
