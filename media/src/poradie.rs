//! **Časy obrazov v poradí zobrazenia** pre súbory, kde má obraz len poradie alebo čas v toku (AVI a staré MKV
//! prevedené z AVI).
//!
//! - MPEG-4 časť 2, MPEG-1 a MPEG-2: obraz B sa zobrazí hneď, obraz I alebo P až tesne pred ďalším takým.
//! - DivX niekedy uloží dva obrazy do jedného bloku a za ne prázdny (packed bitstream), tu sa rozdelia.
//! - H.264: poradie zobrazenia nesie hlavička rezu (pic_order_cnt).

use crate::paket::Paket;
use crate::sps::{PoradieH264, jednotky_nal};
use crate::stopa::Kodek;
use crate::ts::za_pociatocnymi_kodmi;
use std::collections::VecDeque;

/// O viac obrazov sa poradie toku a zobrazenia nelíši.
const NAJVIAC_POSUN: i64 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Druh {
    I,
    P,
    B,
    /// opakuje predošlý obraz, nesie len hlavičku
    Prazdny,
}

#[derive(Debug, Clone)]
pub(crate) struct Poradie {
    kodek: Kodek,
    /// dva obrazy v jednom bloku
    spolu: bool,
    /// posledný obraz I alebo P čaká na svoj čas a za ním obrazy B
    cakaju: VecDeque<Paket>,
    h264: H264,
}

#[derive(Debug, Default, Clone)]
struct H264 {
    udaje: Option<PoradieH264>,
    /// obraz, od ktorého sa ráta: číslo jeho bloku a poradie zobrazenia; a poradie predošlého obrazu
    zaklad: Option<(i64, i64, i64)>,
    /// poradie rastie po jednej, nie po dvoch
    po_jednej: bool,
}

/// Obrazy (VOP) MPEG-4 v jednom bloku; hlavičky pred nimi patria k prvému.
fn rozdel_vop(d: &[u8]) -> Vec<&[u8]> {
    let zaciatky: Vec<_> = (0..d.len()).filter(|&i| d[i..].starts_with(&[0, 0, 1, 0xB6])).collect();
    let mut hranice = vec![0];
    hranice.extend(zaciatky.into_iter().skip(1));
    hranice.push(d.len());
    hranice.windows(2).map(|h| &d[h[0]..h[1]]).collect()
}

fn druh(kodek: &Kodek, d: &[u8]) -> Druh {
    za_pociatocnymi_kodmi(d, |k| match (kodek, k[0]) {
        (Kodek::Mpeg4Cast2, 0xB6) => Some(match *k.get(1)? >> 6 {
            0 => Druh::I,
            2 => Druh::B,
            1 if d.len() <= 8 => Druh::Prazdny,
            _ => Druh::P,
        }),
        (Kodek::Mpeg2Video, 0) => Some(match k.get(2)? >> 3 & 7 {
            1 => Druh::I,
            3 => Druh::B,
            _ => Druh::P,
        }),
        _ => None,
    })
    .unwrap_or(Druh::P)
}

impl Poradie {
    /// Má kodek obrazy v inom poradí, než sa zobrazia?
    pub fn pre(kodek: &Kodek) -> Option<Poradie> {
        matches!(kodek, Kodek::Mpeg4Cast2 | Kodek::Mpeg2Video | Kodek::H264).then(|| Poradie {
            kodek: kodek.clone(),
            spolu: false,
            cakaju: VecDeque::new(),
            h264: H264::default(),
        })
    }

    /// Po posune sa začína odznova; čo sa o toku zistilo, platí.
    pub fn vynuluj(&mut self) {
        self.cakaju.clear();
        self.h264.zaklad = None;
    }

    /// Blok číslo `n` s obrazom; `vzor` je paket bez údajov.
    pub fn pridaj(&mut self, d: &[u8], n: i64, vzor: &Paket, von: &mut VecDeque<Paket>) {
        if self.kodek == Kodek::H264 {
            let klucovy = crate::ts::klucova_jednotka(&self.kodek, d).unwrap_or(false);
            von.push_back(Paket {
                data: d.to_vec(),
                pts: Some(self.h264.cas(d, n)),
                klucovy,
                ..vzor.clone()
            });
            return;
        }
        let casti = if self.kodek == Kodek::Mpeg4Cast2 { rozdel_vop(d) } else { vec![d] };
        self.spolu |= casti.len() > 1;
        for (i, d) in casti.into_iter().enumerate() {
            let druh = druh(&self.kodek, d);
            let mut p = Paket { data: d.to_vec(), klucovy: druh == Druh::I, ..vzor.clone() };
            p.prerusenie &= i == 0;
            match druh {
                Druh::B => p.pts = Some(n - i64::from(!self.spolu)),
                Druh::Prazdny if self.spolu => continue,
                Druh::I | Druh::P | Druh::Prazdny => self.uzavri(n, von),
            }
            if druh != Druh::Prazdny {
                self.cakaju.push_back(p);
            }
        }
    }

    /// V bloku `n` je ďalší obraz I alebo P (alebo koniec): predošlý sa zobrazí tesne pred ním.
    pub fn uzavri(&mut self, n: i64, von: &mut VecDeque<Paket>) {
        if let Some(p) = self.cakaju.front_mut() {
            p.pts = p.pts.or(Some(n - 1));
        }
        von.append(&mut self.cakaju);
    }
}

/// To isté pre súbor, ktorý má pri každom bloku čas: obraz dostane čas toho bloku, na mieste ktorého sa zobrazí.
#[derive(Debug, Clone)]
pub(crate) struct PodlaCasu {
    poradie: Poradie,
    /// číslo ďalšieho bloku a časy posledných blokov
    dalsi: i64,
    casy: VecDeque<i64>,
}

impl PodlaCasu {
    pub fn pre(kodek: &Kodek) -> Option<PodlaCasu> {
        Poradie::pre(kodek).map(|poradie| PodlaCasu { poradie, dalsi: 0, casy: VecDeque::new() })
    }

    pub fn vynuluj(&mut self) {
        self.poradie.vynuluj();
        self.casy.clear();
    }

    pub fn pridaj(&mut self, p: Paket, von: &mut VecDeque<Paket>) {
        let predosly = self.casy.back().copied().unwrap_or(0);
        self.casy.push_back(p.pts.unwrap_or(predosly));
        if self.casy.len() > 64 {
            self.casy.pop_front();
        }
        let vzor = Paket { data: Vec::new(), dts: p.pts, pts: None, ..p };
        let mut nove = VecDeque::new();
        self.poradie.pridaj(&p.data, self.dalsi, &vzor, &mut nove);
        self.dalsi += 1;
        self.s_casom(nove, von);
    }

    /// Koniec súboru.
    pub fn uzavri(&mut self, von: &mut VecDeque<Paket>) {
        let mut nove = VecDeque::new();
        self.poradie.uzavri(self.dalsi, &mut nove);
        self.s_casom(nove, von);
    }

    fn s_casom(&self, nove: VecDeque<Paket>, von: &mut VecDeque<Paket>) {
        let prvy = self.dalsi - self.casy.len() as i64;
        von.extend(nove.into_iter().map(|mut p| {
            let i = usize::try_from(p.pts.unwrap_or(0) - prvy).ok();
            p.pts = i.and_then(|i| self.casy.get(i)).copied().or(p.dts);
            p
        }));
    }
}

impl H264 {
    fn cas(&mut self, d: &[u8], n: i64) -> i64 {
        let mut rez = None;
        for nal in jednotky_nal(d) {
            match nal.first().map(|b| b & 0x1F) {
                Some(7) => self.udaje = PoradieH264::zo_sps(nal),
                Some(typ @ (1 | 5)) => {
                    // na hlavičku rezu stačí začiatok
                    rez = Some((typ == 5, &nal[..nal.len().min(64)]));
                    break;
                }
                _ => {}
            }
        }
        let (Some(u), Some((idr, rez))) = (self.udaje, rez) else { return n };
        let Some(dolne) = u.z_rezu(rez) else { return n };
        let (n0, p0, predosle) = self.zaklad.filter(|_| !idr).unwrap_or((n, dolne, dolne));
        // celé poradie je to s danými dolnými bitmi, ktoré je najbližšie k predošlému
        let m = u.modul();
        let poradie = predosle + (dolne - predosle + m / 2).rem_euclid(m) - m / 2;
        self.po_jednej |= (poradie - p0) % 2 != 0;
        let krok = if self.po_jednej { 1 } else { 2 };
        let cas = n0 + (poradie - p0).div_euclid(krok);
        // vynechané obrazy (prázdne bloky) poradie nezväčšia, potom sa ráta odznova
        let (n0, p0, cas) = if (cas - n).abs() > NAJVIAC_POSUN { (n, poradie, n) } else { (n0, p0, cas) };
        self.zaklad = Some((n0, p0, poradie));
        cas
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn vop(druh: u8, bajtov: usize) -> Vec<u8> {
        [&[0, 0, 1, 0xB6, druh << 6 | 5][..], &vec![0x55; bajtov]].concat()
    }

    fn casy(bloky: &[Vec<u8>], kodek: Kodek) -> Vec<(i64, usize)> {
        let mut o = Poradie::pre(&kodek).unwrap();
        let mut von = VecDeque::new();
        for (n, d) in bloky.iter().enumerate() {
            o.pridaj(d, n as i64, &Paket::default(), &mut von);
        }
        o.uzavri(bloky.len() as i64, &mut von);
        von.iter().map(|p| (p.pts.unwrap(), p.data.len())).collect()
    }

    #[test]
    fn podla_casu_blokov() {
        // I0 P3 B1 B2 P4 s nerovnomernými časmi v poradí toku
        let casy = [0, 40, 83, 120, 170];
        let bloky = [vop(0, 100), vop(1, 90), vop(2, 10), vop(2, 11), vop(1, 80)];
        let mut o = PodlaCasu::pre(&Kodek::Mpeg4Cast2).unwrap();
        let mut von = VecDeque::new();
        for _ in 0..2 {
            for (t, d) in casy.iter().zip(&bloky) {
                o.pridaj(Paket { pts: Some(*t), data: d.clone(), ..Paket::default() }, &mut von);
            }
            o.uzavri(&mut von);
            let nase: Vec<_> =
                von.drain(..).map(|p| (p.pts.unwrap(), p.dts.unwrap(), p.data.len())).collect();
            assert_eq!(nase, [(0, 0, 105), (120, 40, 95), (40, 83, 15), (83, 120, 16), (170, 170, 85)]);
            o.vynuluj();
        }
        assert!(PodlaCasu::pre(&Kodek::Vp8).is_none());
    }

    #[test]
    fn mpeg4_bezne_a_spolu() {
        // I0 P3 B1 B2 P4 (bez B) a prázdny
        let bloky = [vop(0, 100), vop(1, 90), vop(2, 10), vop(2, 11), vop(1, 80), vop(1, 2), vop(1, 70)];
        let ocak = [(0, 105), (3, 95), (1, 15), (2, 16), (4, 85), (6, 75)];
        assert_eq!(casy(&bloky, Kodek::Mpeg4Cast2), ocak);
        // to isté spolu: [I0] [P3 B1] [B2] [prázdny] [P6 B4] [B5] [prázdny]
        let spolu = |a: Vec<u8>, b| [a, b].concat();
        let prazdny = || vop(1, 2);
        let bloky = [
            vop(0, 100),
            spolu(vop(1, 90), vop(2, 10)),
            vop(2, 11),
            prazdny(),
            spolu(vop(1, 80), vop(2, 12)),
            vop(2, 13),
            prazdny(),
        ];
        let ocak = [(0, 105), (3, 95), (1, 15), (2, 16), (6, 85), (4, 17), (5, 18)];
        assert_eq!(casy(&bloky, Kodek::Mpeg4Cast2), ocak);
    }
}
