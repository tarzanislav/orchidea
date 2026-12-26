//! **Surový tok AAC v rámcoch ADTS** (`.aac`, internetové rádio AAC cez HTTP) ako kontajner – LÝRA otvorí súbor
//! alebo živý prúd priamo (žiadosť A5 #23 7342815496, bod 4).
//!
//! - Rámce podľa `adts_fixed_header` a `adts_variable_header` (`ramce::adts`). **Prvý rámec** sa prijme, len ak za
//!   ním hneď nasleduje ďalšia platná hlavička s tou istou frekvenciou a počtom kanálov (náhodné 0xFFF v údajoch
//!   tak rámec nevytvorí); na začiatku smie byť značka ID3v2 alebo iné údaje (hľadá sa najviac 4 MB).
//! - **Paket = celý rámec ADTS vrátane hlavičky** – rovnako ako pri AAC vyrezanom z MPEG-TS (`ts.rs`), dekodér
//!   dostane rovnaké pakety z oboch kontajnerov; `Stopa::konfiguracia` je prázdna (parametre nesie hlavička).
//! - Formát nemá časové značky – čas je počet vzoriek (1024 × počet blokov rámca, základňa 1/frekvencia, presne).
//!   Posun podľa priemernej dĺžky rámca s novou synchronizáciou na platný rámec.
//! - Konfigurácia kanálov 0 (rozloženie v PCE vnútri rámca) zatiaľ nie – chyba pri otvorení.
use crate::cas::{na_ns, z_ns, zakladna_z_frekvencie};
use crate::kontajner::{FormatKontajnera, Kontajner, Posun};
use crate::limity::Limity;
use crate::paket::Paket;
use crate::ramce::{self, HlavickaRamca};
use crate::stopa::{Kodek, ParametreZvuku, Stopa};
use crate::zdroj::{Citac, ZdrojBajtov};
use orchidea_jadro::{Chyba, Vysledok};

/// Koľko bajtov najviac prehľadať pri hľadaní prvého alebo ďalšieho rámca.
const NAJVIAC_HLADANIA: u64 = 4 << 20;

/// Hlavička rámca ADTS.
#[derive(Debug, Clone, Copy)]
struct Ramec {
    hl: HlavickaRamca,
}

impl Ramec {
    fn z(b: &[u8]) -> Option<Ramec> {
        ramce::adts(b).map(|hl| Ramec { hl })
    }

    /// Dva rámce patria do toho istého toku (frekvencia a kanály sa v toku nemenia).
    fn rovnaky_tok(&self, b: &Ramec) -> bool {
        self.hl.frekvencia == b.hl.frekvencia && self.hl.kanalov == b.hl.kanalov
    }
}

/// Synchronizácia ADTS: 12 jednotiek a vrstva 00 (`ramce::adts` overí zvyšok).
fn synchronizacia(b: &[u8]) -> bool {
    b.len() >= 2 && b[0] == 0xFF && b[1] & 0xF6 == 0xF0
}

/// Rozpozná začiatok surového toku ADTS (pre `kontajner::rozpoznaj`).
pub fn je_tok(zaciatok: &[u8]) -> bool {
    let Some(h) = Ramec::z(zaciatok) else { return false };
    match zaciatok.get(h.hl.dlzka..h.hl.dlzka + ramce::NAJMENEJ_HLAVICKY) {
        Some(dalsi) => Ramec::z(dalsi).is_some_and(|d| h.rovnaky_tok(&d)),
        None => true,
    }
}

/// Koľko zhodných rámcov ADTS ide za sebou od začiatku `d` (najviac `najviac`).
pub fn ramcov_za_sebou(d: &[u8], najviac: usize) -> usize {
    let Some(prvy) = Ramec::z(d) else { return 0 };
    let mut p = 0usize;
    let mut n = 0;
    while n < najviac {
        let Some(r) = d.get(p..).and_then(Ramec::z) else { break };
        if !prvy.rovnaky_tok(&r) {
            break;
        }
        n += 1;
        p += r.hl.dlzka;
    }
    n
}

/// Výsledok hľadania rámca.
enum Najdeny {
    /// rámec overený ďalšou hlavičkou (alebo posledný v súbore)
    Ramec(u64, Ramec),
    /// živý prúd: kandidát na `q`, ďalšia hlavička ešte neprišla
    Cakat(u64),
    Nic,
}

/// Čítačka surového toku ADTS (súbor aj živý prúd).
#[derive(Debug)]
pub struct SuborAdts<Z> {
    c: Citac<Z>,
    stopy: Vec<Stopa>,
    prvy: u64,
    koniec: u64,
    /// vzoriek na kanál v rámci (1024 × počet blokov)
    vzoriek_paketu: u64,
    /// priemerná dĺžka rámca v bajtoch (z prvého rámca)
    priemer_paketu: f64,
    p: u64,
    vzorka: u64,
    prerusenie: bool,
    /// živý prúd zo siete ([`crate::zivy::ZivyZdroj`])
    zivy: bool,
    cakam: bool,
    uvolnene: u64,
    /// živý prúd: rámec na `p` sa musí overiť ďalšou hlavičkou (kandidát po strate synchronizácie)
    overit: bool,
    /// začiatok straty synchronizácie (poloha, vzorka) – stratené rámce sa odhadnú od neho naraz, aj keď živý
    /// prúd medzitým čakal (rovnaký výsledok ako zo súboru)
    strata: Option<(u64, u64)>,
}

impl<Z: ZdrojBajtov> SuborAdts<Z> {
    pub fn otvor(zdroj: Z, limity: Limity) -> Vysledok<SuborAdts<Z>> {
        SuborAdts::otvor_s(zdroj, limity, false)
    }

    /// Živý prúd (internetové rádio AAC): zdroj rastie ([`ZdrojBajtov::rastie`]); otvoriť, keď je prijatý aspoň
    /// prvý rámec a hlavička ďalšieho.
    pub fn otvor_zivy(zdroj: Z, limity: Limity) -> Vysledok<SuborAdts<Z>> {
        SuborAdts::otvor_s(zdroj, limity, true)
    }

    fn otvor_s(zdroj: Z, limity: Limity, zivy: bool) -> Vysledok<SuborAdts<Z>> {
        let _ = limity;
        let mut c = Citac::novy(zdroj, if zivy { 64 << 10 } else { Citac::<Z>::PREDVOLENA_DAVKA });
        let koniec = c.dlzka();
        // živý prúd: polohy začínajú od 0 a pred otvorením sa nič neuvoľnilo (ako pri MP3)
        let od = 0;
        let hlava = c.bajty(od, 10)?.to_vec();
        let za_id3 = if hlava.len() >= 10 && &hlava[..3] == b"ID3" {
            let v = hlava[6..10].iter().fold(0u64, |x, &b| (x << 7) | (b & 0x7F) as u64);
            od + 10 + v + if hlava[5] & 0x10 != 0 { 10 } else { 0 }
        } else {
            od
        };
        let mut s = SuborAdts {
            c,
            stopy: Vec::new(),
            prvy: 0,
            koniec,
            vzoriek_paketu: 1024,
            priemer_paketu: 1.0,
            p: 0,
            vzorka: 0,
            prerusenie: true,
            zivy: false,
            cakam: false,
            uvolnene: 0,
            overit: false,
            strata: None,
        };
        // pri otvorení aj živý prúd: rámec musí byť overený ďalšou hlavičkou v tom, čo už prišlo
        // živý prúd (rádio) môže začať uprostred rámca: prvý rámec overia dve ďalšie hlavičky (spolu tri)
        let overit = if zivy { crate::kontajner::OVERENIE_ZIVEHO - 1 } else { 1 };
        let (q, h) =
            match s.hladaj_ramec_s(za_id3, koniec.min(za_id3.saturating_add(NAJVIAC_HLADANIA)), overit)? {
                Najdeny::Ramec(q, h) => (q, h),
                _ => return Err(Chyba::PoskodeneData("ADTS: súbor nemá ani jeden platný rámec".into())),
            };
        s.zivy = zivy;
        s.prvy = q;
        s.p = q;
        s.uvolnene = q;
        s.vzoriek_paketu = h.hl.vzoriek as u64;
        s.priemer_paketu = h.hl.dlzka as f64;
        let zakladna = zakladna_z_frekvencie(h.hl.frekvencia as u64)
            .ok_or_else(|| Chyba::PoskodeneData("ADTS: frekvencia".into()))?;
        let mut stopa = Stopa::nova(1, Kodek::Aac, zakladna);
        stopa.predvolena = true;
        let rozlozenie = h.hl.rozlozenie.ok_or_else(|| {
            Chyba::Chybajuce(
                "ADTS: rozloženie kanálov v PCE (konfigurácia 0) zatiaľ nie je podporované".into(),
            )
        })?;
        stopa.zvuk = Some(ParametreZvuku {
            frekvencia: h.hl.frekvencia,
            kanalov: h.hl.kanalov,
            rozlozenie,
            bitov: None,
        });
        s.stopy.push(stopa);
        Ok(s)
    }

    /// Čítač (štatistika čítaní – chladné čítanie).
    pub fn citac(&self) -> &Citac<Z> {
        &self.c
    }

    /// Najbližší rámec od `od`, za ktorým nasleduje ďalšia zhodná hlavička (alebo koniec súboru).
    fn hladaj_ramec(&mut self, od: u64, do_: u64) -> Vysledok<Najdeny> {
        self.hladaj_ramec_s(od, do_, 1)
    }

    /// Ako [`Self::hladaj_ramec`], ale za rámcom musí ísť `overit` ďalších zhodných hlavičiek (živý štart).
    fn hladaj_ramec_s(&mut self, od: u64, do_: u64, overit: usize) -> Vysledok<Najdeny> {
        const KUS: usize = 64 << 10;
        let rastie = self.zivy && self.c.zdroj().rastie();
        let mut p = od;
        while p < do_ {
            let kus = self.c.bajty(p, KUS + ramce::NAJMENEJ_HLAVICKY)?.to_vec();
            if kus.len() < ramce::NAJMENEJ_HLAVICKY {
                break;
            }
            let hranica = kus.len().saturating_sub(ramce::NAJMENEJ_HLAVICKY).max(1);
            for i in 0..hranica {
                if !synchronizacia(&kus[i..]) || p + i as u64 >= do_ {
                    continue;
                }
                let Some(h) = Ramec::z(&kus[i..]) else { continue };
                let q = p + i as u64;
                let dalsi = q + h.hl.dlzka as u64;
                if dalsi + ramce::NAJMENEJ_HLAVICKY as u64 > self.koniec {
                    if rastie {
                        return Ok(Najdeny::Cakat(q));
                    }
                    if dalsi <= self.koniec {
                        return Ok(Najdeny::Ramec(q, h));
                    }
                    continue;
                }
                let hl2 = self.c.bajty(dalsi, ramce::NAJMENEJ_HLAVICKY)?.to_vec();
                if let Some(d2) = Ramec::z(&hl2).filter(|d| h.rovnaky_tok(d)) {
                    if overit <= 1 {
                        return Ok(Najdeny::Ramec(q, h));
                    }
                    let mut r = dalsi + d2.hl.dlzka as u64;
                    let mut dobre = true;
                    for _ in 1..overit {
                        if r + ramce::NAJMENEJ_HLAVICKY as u64 > self.koniec {
                            if rastie || self.c.zdroj().rastie() {
                                return Ok(Najdeny::Cakat(q));
                            }
                            break;
                        }
                        let hl = self.c.bajty(r, ramce::NAJMENEJ_HLAVICKY)?.to_vec();
                        match Ramec::z(&hl).filter(|d| h.rovnaky_tok(d)) {
                            Some(dn) => r += dn.hl.dlzka as u64,
                            None => {
                                dobre = false;
                                break;
                            }
                        }
                    }
                    if dobre {
                        return Ok(Najdeny::Ramec(q, h));
                    }
                }
            }
            p += hranica as u64;
        }
        Ok(Najdeny::Nic)
    }

    /// Živý prúd čaká na údaje: všetko pred `p` sa uvoľní, aby sa okno zdroja nezaplnilo.
    fn cakaj(&mut self, rastie: bool) {
        self.cakam = rastie;
        if rastie && self.p > self.uvolnene {
            self.uvolnene = self.p;
            self.c.zdroj().uvolni_pred(self.p);
        }
    }
}

impl<Z: ZdrojBajtov> Kontajner for SuborAdts<Z> {
    fn format(&self) -> FormatKontajnera {
        FormatKontajnera::Adts
    }

    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        if self.zivy {
            return None;
        }
        let paketov = ((self.koniec - self.prvy) as f64 / self.priemer_paketu).round() as u64;
        na_ns((paketov * self.vzoriek_paketu) as i64, self.stopy[0].zakladna)
    }

    fn caka_na_udaje(&self) -> bool {
        self.zivy && self.cakam && self.c.zdroj().rastie()
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        loop {
            let rastie = self.zivy && self.c.zdroj().rastie();
            if self.zivy {
                self.koniec = self.c.dlzka();
                // prečítané uvoľniť po 64 KiB (všetko ďalšie čítanie je od `p` ďalej)
                if self.p >= self.uvolnene + (64 << 10) {
                    self.uvolnene = self.p;
                    self.c.zdroj().uvolni_pred(self.p);
                }
            }
            if self.p + ramce::NAJMENEJ_HLAVICKY as u64 > self.koniec {
                self.cakaj(rastie);
                return Ok(None);
            }
            let p = self.p;
            let hl = self.c.bajty(p, ramce::NAJMENEJ_HLAVICKY)?.to_vec();
            let h = if self.overit {
                None
            } else {
                Ramec::z(&hl).filter(|h| self.stopy[0].zvuk.is_some_and(|z| z.frekvencia == h.hl.frekvencia))
            };
            match h {
                Some(h) if p + h.hl.dlzka as u64 <= self.koniec => {
                    let data = self.c.presne(p, h.hl.dlzka)?.to_vec();
                    self.p = p + h.hl.dlzka as u64;
                    let paket = Paket {
                        stopa: 0,
                        data,
                        pts: Some(self.vzorka as i64),
                        dts: None,
                        trvanie: Some(h.hl.vzoriek as i64),
                        klucovy: true,
                        prerusenie: std::mem::take(&mut self.prerusenie),
                        orezat_zaciatok: 0,
                        orezat_koniec: 0,
                        pozicia: p,
                    };
                    self.vzorka += h.hl.vzoriek as u64;
                    self.cakam = false;
                    return Ok(Some(paket));
                }
                // živý prúd: rámec ešte nie je celý prijatý
                Some(_) if rastie => {
                    self.cakaj(true);
                    return Ok(None);
                }
                _ => {
                    // poškodenie alebo neúplný posledný rámec: ďalší platný rámec; čas podľa priemernej dĺžky
                    // (časová os ostane súvislá)
                    self.prerusenie = true;
                    let od = if std::mem::take(&mut self.overit) { p } else { p + 1 };
                    let do_ = self.koniec.min(p.saturating_add(NAJVIAC_HLADANIA));
                    let (p0, v0) = *self.strata.get_or_insert((p, self.vzorka));
                    match self.hladaj_ramec(od, do_)? {
                        Najdeny::Ramec(q, _) => {
                            let stratenych = ((q - p0) as f64 / self.priemer_paketu).round() as u64;
                            self.vzorka = v0 + stratenych * self.vzoriek_paketu;
                            self.p = q;
                            self.strata = None;
                        }
                        Najdeny::Cakat(q) if rastie => {
                            // kandidát sa overí, keď príde ďalšia hlavička
                            self.p = q;
                            self.overit = true;
                            self.cakaj(true);
                            return Ok(None);
                        }
                        _ if rastie => {
                            // nič platné: čakať na posledných bajtoch (môžu byť začiatkom hlavičky)
                            self.p = self.koniec.saturating_sub(ramce::NAJMENEJ_HLAVICKY as u64 - 1).max(od);
                            self.overit = true;
                            self.cakaj(true);
                            return Ok(None);
                        }
                        _ => {
                            self.p = self.koniec;
                            return Ok(None);
                        }
                    }
                }
            }
        }
    }

    fn posun(&mut self, ciel_ns: i64, _sposob: Posun) -> Vysledok<i64> {
        if self.zivy {
            return Err(Chyba::Chybajuce("živý prúd AAC – posun v čase nie je možný".into()));
        }
        let zakladna = self.stopy[0].zakladna;
        let ciel = z_ns(ciel_ns.max(0), zakladna).unwrap_or(0).max(0) as u64;
        // o rámec skôr: nájdený rámec potom nie je za cieľom (prekrytie MDCT dobehne dekodér pri predbehu)
        let paket = (ciel / self.vzoriek_paketu).saturating_sub(1);
        let poloha = (self.prvy + (paket as f64 * self.priemer_paketu) as u64)
            .clamp(self.prvy, self.koniec.saturating_sub(1).max(self.prvy));
        let davka = self.c.davka();
        self.c.nastav_davku(64 << 10);
        let najdeny = self.hladaj_ramec(poloha, self.koniec.min(poloha.saturating_add(NAJVIAC_HLADANIA)))?;
        self.c.nastav_davku(davka);
        let (q, cislo) = match najdeny {
            Najdeny::Ramec(q, _) if paket > 0 => {
                (q, ((q - self.prvy) as f64 / self.priemer_paketu).round() as u64)
            }
            _ => (self.prvy, 0),
        };
        self.p = q;
        self.vzorka = cislo * self.vzoriek_paketu;
        self.prerusenie = true;
        self.strata = None;
        Ok(na_ns(self.vzorka as i64, zakladna).unwrap_or(0))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::zdroj::PametovyZdroj;

    /// Rámec ADTS: MPEG-4, bez CRC, profil LC, 48 kHz (index 3), 2 kanály, dĺžka `dlzka`, 1 blok; obsah `znak`.
    pub(crate) fn ramec(dlzka: usize, znak: u8) -> Vec<u8> {
        let mut r = vec![znak; dlzka];
        r[0] = 0xFF;
        r[1] = 0xF1;
        r[2] = (1 << 6) | (3 << 2); // profil 1 (LC), frekvencia 3, súkromný bit 0, kanály – najvyšší bit 0
        r[3] = (2 << 6) | ((dlzka >> 11) as u8 & 3);
        r[4] = (dlzka >> 3) as u8;
        r[5] = ((dlzka as u8 & 7) << 5) | 0x1F;
        r[6] = 0xFC; // plnosť zásobníka 0x7FF, 1 blok
        r
    }

    #[test]
    fn surovy_adts_s_id3_a_odpadom() {
        let mut d = b"ID3\x03\0\0\0\0\0\x05ABCDE".to_vec();
        d.extend_from_slice(&[0xFF, 0xF1, 0x4C, 0x80, 0, 0]); // falošná synchronizácia v odpade
        for k in 0..10 {
            d.extend(ramec(300 + k as usize, k));
        }
        assert!(je_tok(&d[15 + 6..]));
        let mut s = SuborAdts::otvor(PametovyZdroj::novy(d), Limity::default()).unwrap();
        assert_eq!(s.format(), FormatKontajnera::Adts);
        assert_eq!(s.stopy()[0].kodek, Kodek::Aac);
        let z = s.stopy()[0].zvuk.unwrap();
        assert_eq!((z.frekvencia, z.kanalov), (48_000, 2));
        let mut casy = Vec::new();
        while let Some(p) = s.dalsi_paket().unwrap() {
            assert_eq!(p.data[..2], [0xFF, 0xF1], "paket je celý rámec ADTS");
            assert_eq!(p.data.len(), 300 + casy.len());
            casy.push(p.pts.unwrap());
        }
        assert_eq!(casy, (0..10).map(|k| k * 1024).collect::<Vec<_>>());
        // 10 rámcov × 1024 vzoriek pri 48 kHz ≈ 213,3 ms (počet z priemernej dĺžky prvého rámca)
        assert_eq!(s.trvanie_ns(), na_ns(10 * 1024, s.stopy()[0].zakladna));
        let t = s.posun(100_000_000, Posun::KlucovyPred).unwrap();
        assert!((50_000_000..=100_000_000).contains(&t), "posun {t}");
    }

    #[test]
    fn poskodenie_a_neuplny_koniec() {
        let mut d = Vec::new();
        for k in 0..4 {
            d.extend(ramec(400, k));
        }
        d[400 * 2] = 0; // zničená synchronizácia tretieho rámca
        d.extend(&ramec(400, 9)[..100]); // neúplný posledný rámec
        let mut s = SuborAdts::otvor(PametovyZdroj::novy(d), Limity::default()).unwrap();
        let mut pakety = Vec::new();
        while let Some(p) = s.dalsi_paket().unwrap() {
            pakety.push((p.pts.unwrap(), p.prerusenie));
        }
        assert_eq!(pakety, vec![(0, true), (1024, false), (3072, true)]);
    }

    #[test]
    fn rozpoznanie() {
        let mut d = ramec(300, 0);
        d.extend(ramec(310, 1));
        assert!(je_tok(&d));
        assert_eq!(crate::kontajner::rozpoznaj(&d), Some(FormatKontajnera::Adts));
        let mut zly = ramec(300, 0);
        zly.extend([0u8; 16]);
        assert!(!je_tok(&zly), "za rámcom nie je ďalšia hlavička");
        assert!(!crate::mpa_subor::je_tok(&d), "ADTS nie je MPEG audio (vrstva 00)");
    }
}
