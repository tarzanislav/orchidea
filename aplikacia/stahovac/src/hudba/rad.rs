//! **Rad skladieb:** čo hrá a čo príde potom. Čistá logika bez zvuku; kto ju volá, pustí skladbu, ktorú vráti.
//!
//! - Každá položka má vlastné číslo `k`, lebo tá istá skladba môže byť v rade viac ráz.
//! - Náhodné poradie zamieša len to, čo ešte nehralo. Pôvodné poradie si rad pamätá a po vypnutí sa k nemu vráti; hrá
//!   sa ďalej od tej istej skladby. Čo človek zaradil medzitým, ostane za skladbou, za ktorú to zaradil.
//! - Skladbu, ktorá sa nedá prehrať, rad označí a preskočí. Keď sa nedá prehrať nič, skončí a netočí sa dookola.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};

/// Predchádzajúca skladba po tomto čase pustí tú istú od začiatku.
pub const OD_ZACIATKU_MS: i64 = 4000;
const NAJVIAC: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Polozka {
    pub k: u64,
    /// číslo skladby v knižnici
    pub skladba: u64,
    /// nedala sa prehrať
    pub chyba: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Opakovat {
    #[default]
    Nie,
    Vsetko,
    Jednu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kam {
    /// hneď za hrajúcu
    Dalsie,
    Koniec,
}

/// Čo má prehrávač po kroku urobiť.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Krok {
    Hraj(Polozka),
    /// tú istú od začiatku
    OdZaciatku,
    /// rad sa skončil
    Koniec,
}

#[derive(Debug)]
pub struct RadSkladieb {
    polozky: Vec<Polozka>,
    teraz: usize,
    nahodne: bool,
    /// čísla položiek v poradí pred zamiešaním; prázdne, keď náhodné poradie nie je zapnuté
    povodne: Vec<u64>,
    pub opakovat: Opakovat,
    posledne_k: u64,
    nahoda: u64,
}

impl Default for RadSkladieb {
    fn default() -> RadSkladieb {
        RadSkladieb::so_semienkom(RandomState::new().hash_one(0))
    }
}

impl RadSkladieb {
    /// Prázdny rad; semienko určuje náhodné poradie.
    pub fn so_semienkom(nahoda: u64) -> RadSkladieb {
        RadSkladieb {
            polozky: Vec::new(),
            teraz: 0,
            nahodne: false,
            povodne: Vec::new(),
            opakovat: Opakovat::Nie,
            posledne_k: 0,
            nahoda,
        }
    }

    pub fn polozky(&self) -> &[Polozka] {
        &self.polozky
    }

    /// Poradie hrajúcej položky.
    pub fn teraz(&self) -> Option<usize> {
        (!self.polozky.is_empty()).then_some(self.teraz)
    }

    pub fn hrajuca(&self) -> Option<Polozka> {
        self.polozky.get(self.teraz).copied()
    }

    pub fn nahodne(&self) -> bool {
        self.nahodne
    }

    /// Náhodné číslo menšie ako `n` (SplitMix64, Steele a kol. 2014).
    fn hod(&mut self, n: usize) -> usize {
        self.nahoda = self.nahoda.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.nahoda;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        // horná polovica súčinu: rovnomerne bez delenia
        ((u128::from(z ^ (z >> 31)) * n as u128) >> 64) as usize
    }

    /// Náhodné miesto v zozname s `n` prvkami (`n` > 0).
    pub fn nahodne_z(&mut self, n: usize) -> usize {
        self.hod(n.max(1))
    }

    /// Zamieša položky od miesta `od` (Fisher a Yates).
    fn zamiesaj(&mut self, od: usize) {
        for i in (od + 1..self.polozky.len()).rev() {
            let j = od + self.hod(i - od + 1);
            self.polozky.swap(i, j);
        }
    }

    fn nove(&mut self, skladby: &[u64]) -> Vec<Polozka> {
        let v = skladby.iter().take(NAJVIAC.saturating_sub(self.polozky.len()));
        v.map(|s| {
            self.posledne_k += 1;
            Polozka { k: self.posledne_k, skladba: *s, chyba: false }
        })
        .collect()
    }

    /// Nový rad od miesta `od`; bez neho od prvej, pri náhodnom poradí od náhodnej. `None` = nie je čo hrať.
    pub fn hraj(&mut self, skladby: &[u64], od: Option<usize>, nahodne: Option<bool>) -> Option<Polozka> {
        if skladby.is_empty() {
            return None;
        }
        self.polozky.clear();
        self.polozky = self.nove(skladby);
        self.nahodne = nahodne.unwrap_or(self.nahodne);
        let predvolene = if self.nahodne { self.hod(self.polozky.len()) } else { 0 };
        self.teraz = od.unwrap_or(predvolene).min(self.polozky.len() - 1);
        self.povodne.clear();
        if self.nahodne {
            self.povodne = self.polozky.iter().map(|p| p.k).collect();
            self.polozky[..=self.teraz].rotate_right(1);
            self.teraz = 0;
            self.zamiesaj(1);
        }
        self.hrajuca()
    }

    /// Zaradí skladby. Prázdny rad začne hneď hrať: vtedy vráti, čo.
    pub fn zarad(&mut self, skladby: &[u64], kam: Kam) -> Option<Polozka> {
        if self.polozky.is_empty() {
            return self.hraj(skladby, None, None);
        }
        let hra = self.polozky[self.teraz].k;
        let nove = self.nove(skladby);
        let k: Vec<u64> = nove.iter().map(|p| p.k).collect();
        let miesto = if kam == Kam::Dalsie { self.teraz + 1 } else { self.polozky.len() };
        self.polozky.splice(miesto..miesto, nove);
        if self.nahodne {
            let za = self.povodne.iter().position(|x| *x == hra).filter(|_| kam == Kam::Dalsie);
            let miesto = za.map_or(self.povodne.len(), |i| i + 1);
            self.povodne.splice(miesto..miesto, k);
        }
        None
    }

    fn miesto(&self, k: u64) -> Option<usize> {
        self.polozky.iter().position(|p| p.k == k)
    }

    /// Prejde na položku; skúsi sa aj tá, ktorá sa predtým prehrať nedala.
    pub fn pusti(&mut self, k: u64) -> Option<Polozka> {
        self.teraz = self.miesto(k)?;
        self.polozky[self.teraz].chyba = false;
        self.hrajuca()
    }

    /// Presunie položku na miesto `na` v celom rade; hrajúca hrá ďalej.
    pub fn presun(&mut self, k: u64, na: usize) -> bool {
        let Some(od) = self.miesto(k) else { return false };
        let na = na.min(self.polozky.len() - 1);
        let hra = self.polozky[self.teraz].k;
        if od < na {
            self.polozky[od..=na].rotate_left(1)
        } else {
            self.polozky[na..=od].rotate_right(1)
        }
        self.teraz = self.miesto(hra).unwrap_or(0);
        true
    }

    /// Odoberie položku. Hrajúca sa odobrať nedá, tú treba najprv preskočiť.
    pub fn odober(&mut self, k: u64) -> bool {
        let Some(i) = self.miesto(k).filter(|i| *i != self.teraz) else { return false };
        self.polozky.remove(i);
        self.povodne.retain(|x| *x != k);
        if i < self.teraz {
            self.teraz -= 1;
        }
        true
    }

    /// Ostane len to, čo hrá.
    pub fn vyprazdni(&mut self) {
        if let Some(p) = self.hrajuca() {
            self.polozky = vec![p];
            self.teraz = 0;
            self.povodne.retain(|k| *k == p.k);
        }
    }

    pub fn nastav_nahodne(&mut self, ano: bool) {
        if self.nahodne == ano {
            return;
        }
        self.nahodne = ano;
        let Some(hra) = self.hrajuca() else { return };
        if ano {
            self.povodne = self.polozky.iter().map(|p| p.k).collect();
            self.zamiesaj(self.teraz + 1);
        } else {
            let povodne = std::mem::take(&mut self.povodne);
            let poradie: HashMap<u64, usize> = povodne.into_iter().enumerate().map(|(i, k)| (k, i)).collect();
            self.polozky.sort_by_key(|p| poradie.get(&p.k).copied().unwrap_or(usize::MAX));
            self.teraz = self.miesto(hra.k).unwrap_or(0);
        }
    }

    /// Najbližšia hrateľná položka v smere; na konci sa pri opakovaní všetkého ide od začiatku.
    fn hladaj(&self, dopredu: bool, dookola: bool) -> Option<usize> {
        let n = self.polozky.len();
        let krokov = if dookola {
            n
        } else if dopredu {
            n.saturating_sub(self.teraz + 1)
        } else {
            self.teraz
        };
        (1..=krokov)
            .map(|x| if dopredu { (self.teraz + x) % n } else { (self.teraz + n - x) % n })
            .find(|i| !self.polozky[*i].chyba)
    }

    /// Nasledujúca skladba, keď človek klikne na Ďalšiu.
    pub fn dalsia(&mut self) -> Krok {
        let Some(i) = self.hladaj(true, self.opakovat == Opakovat::Vsetko) else { return Krok::Koniec };
        if i <= self.teraz && self.nahodne && self.polozky.len() > 2 {
            // nové kolo má nové poradie, nezačne však skladbou, ktorá práve dohrala
            let hrala = self.polozky[self.teraz].k;
            self.zamiesaj(0);
            if self.polozky[0].k == hrala {
                self.polozky.swap(0, 1);
            }
            self.teraz = self.polozky.iter().position(|p| !p.chyba).unwrap_or(0);
        } else {
            self.teraz = i;
        }
        Krok::Hraj(self.polozky[self.teraz])
    }

    /// Skladba dohrala.
    pub fn dohrala(&mut self) -> Krok {
        match self.hrajuca() {
            Some(p) if self.opakovat == Opakovat::Jednu && !p.chyba => Krok::OdZaciatku,
            _ => self.dalsia(),
        }
    }

    /// Predchádzajúca: po štyroch sekundách a na prvej skladbe tá istá od začiatku.
    pub fn predosla(&mut self, poloha_ms: i64) -> Krok {
        if self.polozky.is_empty() {
            return Krok::Koniec;
        }
        match self.hladaj(false, false).filter(|_| poloha_ms <= OD_ZACIATKU_MS) {
            Some(i) => {
                self.teraz = i;
                Krok::Hraj(self.polozky[i])
            }
            None => Krok::OdZaciatku,
        }
    }

    /// Hrajúca skladba sa nedá prehrať: označí sa a ide sa ďalej.
    pub fn nejde(&mut self) -> Krok {
        if let Some(p) = self.polozky.get_mut(self.teraz) {
            p.chyba = true;
        }
        self.dalsia()
    }

    /// Čo zaznie potom, ak sa rad nezmení; prehrávač si to pripraví, aby medzi skladbami albumu nebola medzera.
    /// Po poslednej skladbe náhodného radu sa to ešte nevie.
    pub fn potom(&self) -> Option<Polozka> {
        match self.opakovat {
            Opakovat::Jednu => self.hrajuca().filter(|p| !p.chyba),
            Opakovat::Vsetko if self.nahodne && self.hladaj(true, false).is_none() => None,
            o => self.hladaj(true, o == Opakovat::Vsetko).map(|i| self.polozky[i]),
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn rad(n: u64, od: usize) -> RadSkladieb {
        let mut r = RadSkladieb::so_semienkom(7);
        r.hraj(&(1..=n).collect::<Vec<_>>(), Some(od), None);
        r
    }
    fn skladby(r: &RadSkladieb) -> Vec<u64> {
        r.polozky().iter().map(|p| p.skladba).collect()
    }
    fn hra(r: &RadSkladieb) -> u64 {
        r.hrajuca().map_or(0, |p| p.skladba)
    }
    fn hraj(k: Krok) -> u64 {
        match k {
            Krok::Hraj(p) => p.skladba,
            Krok::OdZaciatku => 1000,
            Krok::Koniec => 0,
        }
    }
    fn k(r: &RadSkladieb, skladba: u64) -> u64 {
        r.polozky().iter().find(|p| p.skladba == skladba).unwrap().k
    }

    #[test]
    fn po_poradi_a_koniec() {
        let mut r = rad(3, 1);
        assert_eq!((hra(&r), r.teraz(), r.potom().map(|p| p.skladba)), (2, Some(1), Some(3)));
        assert_eq!(hraj(r.dohrala()), 3);
        assert_eq!((r.potom(), hraj(r.dohrala()), hra(&r)), (None, 0, 3), "po konci ostane posledná");
        assert_eq!(hraj(r.predosla(4001)), 1000);
        assert_eq!(hraj(r.predosla(4000)), 2);
        assert_eq!((hraj(r.predosla(0)), hraj(r.predosla(0))), (1, 1000), "pred prvou nie je nič");
        let mut p = RadSkladieb::default();
        assert_eq!((p.hrajuca(), p.teraz(), p.potom()), (None, None, None));
        assert_eq!([p.dalsia(), p.dohrala(), p.predosla(0), p.nejde()], [Krok::Koniec; 4]);
        assert!(p.hraj(&[], None, None).is_none() && !p.odober(1) && !p.presun(1, 0));
        p.vyprazdni();
        p.nastav_nahodne(true);
        assert!(p.polozky().is_empty());
    }

    #[test]
    fn opakovanie() {
        let mut r = rad(2, 1);
        r.opakovat = Opakovat::Vsetko;
        assert_eq!((r.potom().unwrap().skladba, hraj(r.dohrala()), hraj(r.dohrala())), (1, 1, 2));
        r.opakovat = Opakovat::Jednu;
        assert_eq!((r.potom().unwrap().skladba, hraj(r.dohrala()), hra(&r)), (2, 1000, 2));
        assert_eq!(hraj(r.predosla(0)), 1);
        assert_eq!(hraj(r.dalsia()), 2, "tlačidlo Ďalšia ide ďalej aj pri opakovaní jednej");
        assert_eq!(hraj(r.dalsia()), 0);
        let mut r = rad(1, 0);
        r.opakovat = Opakovat::Vsetko;
        assert_eq!(hraj(r.dohrala()), 1);
    }

    #[test]
    fn zaradenie_presun_a_odobratie() {
        let mut r = rad(3, 1);
        assert!(r.zarad(&[8, 9], Kam::Dalsie).is_none());
        r.zarad(&[2], Kam::Koniec);
        assert_eq!(skladby(&r), [1, 2, 8, 9, 3, 2]);
        let cisla: std::collections::HashSet<u64> = r.polozky().iter().map(|p| p.k).collect();
        assert_eq!(cisla.len(), 6, "rovnaká skladba má dve čísla");
        assert!(r.presun(k(&r, 1), 4));
        assert_eq!((skladby(&r), hra(&r), r.teraz()), (vec![2, 8, 9, 3, 1, 2], 2, Some(0)));
        assert!(r.presun(k(&r, 9), 0) && r.presun(k(&r, 3), 99));
        assert_eq!((skladby(&r), r.teraz()), (vec![9, 2, 8, 1, 2, 3], Some(1)));
        // presun hrajúcej: hrá ďalej, len je inde
        assert!(r.presun(r.hrajuca().unwrap().k, 3));
        assert_eq!((skladby(&r), r.teraz()), (vec![9, 8, 1, 2, 2, 3], Some(3)));
        assert!(!r.odober(r.hrajuca().unwrap().k), "hrajúca ostane");
        assert!(r.odober(k(&r, 9)));
        assert_eq!((skladby(&r), hra(&r), r.teraz()), (vec![8, 1, 2, 2, 3], 2, Some(2)));
        assert_eq!(r.pusti(k(&r, 3)).unwrap().skladba, 3);
        assert!(r.pusti(12345).is_none() && hra(&r) == 3);
        r.vyprazdni();
        assert_eq!((skladby(&r), r.teraz()), (vec![3], Some(0)));
        // prázdny rad začne hneď hrať
        let mut p = RadSkladieb::default();
        assert_eq!(p.zarad(&[5, 6], Kam::Dalsie).unwrap().skladba, 5);
    }

    #[test]
    fn nahodne_zamiesa_len_co_este_nehralo() {
        let mut r = rad(50, 9);
        r.nastav_nahodne(true);
        let v = skladby(&r);
        assert_eq!(v[..10], (1..=10).collect::<Vec<_>>()[..], "čo hralo a čo hrá, ostane");
        assert_ne!(v[10..], (11..=50).collect::<Vec<_>>()[..]);
        let mut zoradene = v;
        zoradene.sort_unstable();
        assert_eq!(zoradene, (1..=50).collect::<Vec<_>>(), "nič sa nestratí");
        // medzitým pribudne skladba za hrajúcu, jedna na koniec a jedna zmizne
        r.zarad(&[100], Kam::Dalsie);
        r.zarad(&[200], Kam::Koniec);
        assert!(r.odober(k(&r, 30)));
        assert_eq!(hraj(r.dalsia()), 100);
        let hra_k = r.hrajuca().unwrap().k;
        r.nastav_nahodne(false);
        let mut cakane: Vec<u64> = (1..=10).chain([100]).chain((11..=50).filter(|x| *x != 30)).collect();
        cakane.push(200);
        assert_eq!((skladby(&r), r.hrajuca().unwrap().k), (cakane, hra_k));
        assert_eq!(hraj(r.dalsia()), 11, "ďalej sa ide v pôvodnom poradí");
    }

    #[test]
    fn nahodny_rad_od_zaciatku() {
        let mut r = RadSkladieb::so_semienkom(1);
        let v: Vec<u64> = (1..=30).collect();
        assert_eq!(r.hraj(&v, Some(4), Some(true)).unwrap().skladba, 5, "začne tou, na ktorú človek klikol");
        assert_eq!((r.teraz(), r.nahodne()), (Some(0), true));
        r.nastav_nahodne(false);
        assert_eq!((skladby(&r), r.teraz()), (v.clone(), Some(4)));
        // Náhodne bez miesta začína zakaždým inou
        let prve: std::collections::HashSet<u64> =
            (0..20).map(|_| r.hraj(&v, None, Some(true)).unwrap().skladba).collect();
        assert!(prve.len() > 5);
        // celý rad raz dookola: každá raz, nové kolo má iné poradie a nezačína poslednou
        r.opakovat = Opakovat::Vsetko;
        let kolo = |r: &mut RadSkladieb| {
            let mut z = vec![hra(r)];
            (1..30).for_each(|_| z.push(hraj(r.dohrala())));
            z
        };
        let prve = kolo(&mut r);
        assert!(r.potom().is_none(), "nové kolo sa ešte len zamieša");
        assert_ne!(hraj(r.dohrala()), prve[29]);
        let druhe = kolo(&mut r);
        assert_ne!(prve, druhe);
        for mut z in [prve, druhe] {
            z.sort_unstable();
            assert_eq!(z, v);
        }
        r.nastav_nahodne(false);
        assert_eq!(skladby(&r), v);
    }

    #[test]
    fn rucne_poradie_prezije_nahodne() {
        let mut r = rad(5, 0);
        r.presun(k(&r, 5), 1);
        r.nastav_nahodne(true);
        r.nastav_nahodne(true);
        r.nastav_nahodne(false);
        assert_eq!(skladby(&r), [1, 5, 2, 3, 4]);
    }

    #[test]
    fn chybna_skladba_sa_preskoci() {
        let mut r = rad(4, 1);
        assert_eq!(hraj(r.nejde()), 3);
        assert_eq!(r.polozky().iter().map(|p| p.chyba).collect::<Vec<_>>(), [false, true, false, false]);
        assert_eq!(hraj(r.predosla(0)), 1, "chybná sa preskočí aj dozadu");
        assert_eq!(r.potom().unwrap().skladba, 3);
        // klik ju skúsi znova
        assert!(!r.pusti(k(&r, 2)).unwrap().chyba);
        // keď nejde nič, rad skončí aj pri opakovaní
        for opakovat in [Opakovat::Vsetko, Opakovat::Jednu] {
            let mut r = rad(3, 0);
            r.opakovat = opakovat;
            assert_eq!([hraj(r.nejde()), hraj(r.nejde()), hraj(r.nejde()), hraj(r.dohrala())], [2, 3, 0, 0]);
            assert_eq!(r.potom(), None);
        }
        let mut r = RadSkladieb::so_semienkom(3);
        r.opakovat = Opakovat::Vsetko;
        r.hraj(&[1, 2, 3], None, Some(true));
        assert_eq!([r.nejde(), r.nejde(), r.nejde()].map(|k| k == Krok::Koniec), [false, false, true]);
    }

    /// Dlhý rad: každý úkon musí byť hneď.
    #[test]
    fn dvadsattisic_skladieb() {
        let mut r = rad(20_000, 10_000);
        let od = std::time::Instant::now();
        for i in 0..20 {
            r.nastav_nahodne(i % 2 == 0);
            r.presun(r.polozky()[15_000].k, 3);
            r.odober(r.polozky()[19_000].k);
            r.zarad(&[1, 2, 3], Kam::Dalsie);
            r.dalsia();
        }
        assert!(od.elapsed().as_millis() < 1000, "{:?}", od.elapsed());
        assert_eq!(r.polozky().len(), 20_000 + 40);
    }
}
