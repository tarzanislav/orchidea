//! Zvyšok (Vorbis I, časť 8): jemná štruktúra spektra. Pásmo je rozdelené na rovnaké úseky, každý úsek má triedu
//! a tá určuje, ktorá kniha k nemu v ktorom z ôsmich prechodov pridá hodnoty.

use super::bity::Bity;
use super::kniha::Kniha;
use super::zle;
use orchidea_jadro::Vysledok;

const PRECHODOV: usize = 8;

#[derive(Debug, Clone)]
pub(super) struct Zvysok {
    druh: u32,
    od: usize,
    po: usize,
    usek: usize,
    kniha_tried: usize,
    triedy: Vec<[Option<usize>; PRECHODOV]>,
}

impl Zvysok {
    pub fn citaj(b: &mut Bity, knihy: &[Kniha]) -> Vysledok<Self> {
        Self::rozober(b, knihy).ok_or_else(|| zle("nastavenie zvyšku"))
    }

    fn rozober(b: &mut Bity, knihy: &[Kniha]) -> Option<Self> {
        let druh = b.citaj(16).filter(|d| *d <= 2)?;
        let (od, po, usek) = (b.cislo(24)?, b.cislo(24)?, b.cislo(24)? + 1);
        let (tried, kniha_tried) = (b.cislo(6)? + 1, b.cislo(8)?);
        let mut maska = Vec::new();
        for _ in 0..tried {
            let nizke = b.citaj(3)?;
            maska.push(nizke | if b.bit()? { b.citaj(5)? << 3 } else { 0 });
        }
        let mut triedy = vec![[None; PRECHODOV]; tried];
        for (t, m) in triedy.iter_mut().zip(maska) {
            for (_, kniha) in t.iter_mut().enumerate().filter(|(i, _)| m >> i & 1 == 1) {
                *kniha = Some(b.cislo(8).filter(|k| knihy.get(*k).is_some_and(Kniha::ma_vektory))?);
            }
        }
        // jedno číslo knihy tried nesie triedy toľkých úsekov, koľko má rozmerov
        let k = knihy.get(kniha_tried).filter(|k| k.rozmer > 0)?;
        let moznosti = tried.checked_pow(u32::try_from(k.rozmer).ok()?)?;
        (od <= po && moznosti <= k.poloziek).then_some(Self { druh, od, po, usek, kniha_tried, triedy })
    }

    /// Pripočíta zvyšok do vektorov kanálov, ktoré hrajú. Koniec paketu je v poriadku: platí, čo sa stihlo.
    pub fn dekoduj(&self, b: &mut Bity, knihy: &[Kniha], kanaly: &mut [(bool, &mut [f32])]) {
        if self.druh < 2 {
            let mut hraju: Vec<&mut [f32]> = kanaly.iter_mut().filter(|k| k.0).map(|k| &mut *k.1).collect();
            let _ = self.prechody(b, knihy, &mut hraju);
        } else if kanaly.iter().any(|k| k.0) {
            // druh 2: všetky kanály striedavo v jednom vektore
            let (n, dlzka) = (kanaly.len(), kanaly[0].1.len());
            let mut spolu = vec![0.0; n * dlzka];
            let _ = self.prechody(b, knihy, &mut [&mut spolu]);
            for (i, k) in kanaly.iter_mut().enumerate() {
                k.1.iter_mut().zip(spolu[i..].iter().step_by(n)).for_each(|(a, x)| *a = *x);
            }
        }
    }

    fn prechody(&self, b: &mut Bity, knihy: &[Kniha], v: &mut [&mut [f32]]) -> Option<()> {
        let dlzka = v.first()?.len();
        let (od, po) = (self.od.min(dlzka), self.po.min(dlzka));
        let usekov = (po - od) / self.usek;
        let (kniha, tried) = (&knihy[self.kniha_tried], self.triedy.len());
        let naraz = kniha.rozmer;
        let mut triedy = vec![0u8; v.len() * (usekov + naraz)];
        for prechod in 0..PRECHODOV {
            if prechod > 0 && self.triedy.iter().all(|t| t[prechod].is_none()) {
                continue;
            }
            for u in 0..usekov {
                if prechod == 0 && u % naraz == 0 {
                    for t in triedy.chunks_exact_mut(usekov + naraz) {
                        let mut c = kniha.polozka(b)?;
                        for t in t[u..u + naraz].iter_mut().rev() {
                            *t = (c % tried) as u8;
                            c /= tried;
                        }
                    }
                }
                for (v, t) in v.iter_mut().zip(triedy.chunks_exact(usekov + naraz)) {
                    if let Some(k) = self.triedy[usize::from(t[u])][prechod] {
                        let zac = od + u * self.usek;
                        self.usek_do(b, &knihy[k], &mut v[zac..zac + self.usek])?;
                    }
                }
            }
        }
        Some(())
    }

    #[inline]
    fn usek_do(&self, b: &mut Bity, kniha: &Kniha, von: &mut [f32]) -> Option<()> {
        if self.druh == 0 {
            let krok = von.len() / kniha.rozmer;
            for i in 0..krok {
                let hodnoty = kniha.vektor(b)?;
                von[i..].iter_mut().step_by(krok).zip(hodnoty).for_each(|(a, x)| *a += x);
            }
        } else {
            for cast in von.chunks_mut(kniha.rozmer) {
                cast.iter_mut().zip(kniha.vektor(b)?).for_each(|(a, x)| *a += x);
            }
        }
        Some(())
    }
}
