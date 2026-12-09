//! Párovanie televízora so serverom S3 kódom (rozhranie servera 2.2): vlastník nepíše heslo na TV – kód na
//! obrazovke potvrdí v telefóne alebo na webe.
//!
//! Hostiteľ: `POST /auth/pair/start` → [`UdalostParovania::Kod`]; každých `interval` s `POST /auth/pair/poll` →
//! [`UdalostParovania::Stav`] (410 = [`StavParovania::Prepadol`]); raz za minútu [`UdalostParovania::Cas`] (odpočet
//! platnosti – v minútach, aby sa obrazovka prekresľovala len raz za minútu). Obrazovka vráti [`AkciaS3`]:
//! nový kód, prihlásený, zavrieť alebo čo prekresliť.

use super::AkciaS3;
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty;
use crate::udalosti::Kluc;
use lyra_s3::typy::{Parovanie, StavParovania};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, Rez, StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostParovania {
    /// nový kód zo servera; `teraz_ms` – monotónny čas hostiteľa (pre odpočet platnosti)
    Kod(Parovanie, u64),
    /// odpoveď na otázku o stave
    Stav(StavParovania),
    /// server nedostupný alebo chyba odpovede (text sa nezobrazuje – môže obsahovať adresu)
    Chyba,
    /// čas hostiteľa (stačí raz za minútu)
    Cas(u64),
    Kluc(Kluc),
}

/// Čo obrazovka práve ukazuje.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StavObrazovkyParovania {
    /// čaká sa na kód zo servera
    ZiadamKod,
    /// kód na obrazovke; `plati_do_ms` – koniec platnosti v čase hostiteľa (ak ho server uviedol)
    Kod { kod: String, plati_do_ms: Option<u64>, zostava_min: Option<u64> },
    /// server neodpovedá – OK skúsi znova
    Chyba,
    /// **H163 (nález H159 D2):** karta s tokenmi sa nedá prečítať (2. oddiel sa nedá pripojiť) – krabička nemusí byť
    /// odhlásená: hláška, **žiadny nový kód** (každé schválenie = ďalšie zariadenie na serveri); OK nič, Späť zavrie
    Karta,
}

/// Obrazovka párovania.
#[derive(Debug, Clone)]
pub struct ObrazovkaParovania {
    stupnica: StupnicaTv,
    stav: StavObrazovkyParovania,
}

/// Rozloženie obrazovky (body): panel, dlaždice kódu, riadok odpočtu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RozlozenieParovania {
    pub panel: Obdlznik,
    pub kod: Obdlznik,
    pub odpocet: Obdlznik,
}

/// Vnútorný okraj panela – pri väčšom písme rastie menej (viac miesta pre text).
fn okraj(st: &StupnicaTv) -> f32 {
    st.rozmer(56.0).min(64.0)
}

/// Rozloženie pre stupnicu `st`.
pub fn rozlozenie(st: &StupnicaTv) -> RozlozenieParovania {
    let r = |b: f32| st.rozmer(b);
    let w = r(1200.0).min(W - 2.0 * TV_OKRAJ_X);
    let h = r(760.0).min(H - 2.0 * TV_OKRAJ_Y);
    let panel = Obdlznik::novy((W - w) / 2.0, (H - h) / 2.0, w, h);
    let p = okraj(st);
    let kod_y = panel.y + p + st.nadpis.velkost + r(40.0);
    // pri väčšom písme nižšie dlaždice kódu, aby sa návod zmestil
    let kod_h = if st.mierka > crate::domov::MIERKA_RIADKOV { r(100.0) } else { r(168.0) };
    let kod = Obdlznik::novy(panel.x + p, kod_y, w - 2.0 * p, kod_h);
    let odpocet_y = kod.y + kod.h + r(40.0);
    let odpocet = Obdlznik::novy(panel.x + p, odpocet_y, w - 2.0 * p, st.popis.velkost + r(24.0));
    RozlozenieParovania { panel, kod, odpocet }
}

/// Zostávajúce celé minúty (zaokrúhlené nahor); `None` bez platnosti.
fn zostava_min(plati_do_ms: Option<u64>, teraz_ms: u64) -> Option<u64> {
    plati_do_ms.map(|d| d.saturating_sub(teraz_ms).div_ceil(60_000))
}

impl ObrazovkaParovania {
    /// Nová obrazovka – hostiteľ hneď požiada o kód (`AkciaS3::NovyKod`).
    pub fn nova(st: StupnicaTv) -> (ObrazovkaParovania, AkciaS3) {
        (ObrazovkaParovania { stupnica: st, stav: StavObrazovkyParovania::ZiadamKod }, AkciaS3::NovyKod)
    }

    /// **H163 (nález H159 D2):** obrazovka s hláškou „karta sa nedá prečítať“ ([`StavObrazovkyParovania::Karta`]) –
    /// hostiteľ ju ukáže namiesto párovania, keď tokeny na karte nejdú prečítať; o kód nežiada.
    pub fn karta(st: StupnicaTv) -> ObrazovkaParovania {
        ObrazovkaParovania { stupnica: st, stav: StavObrazovkyParovania::Karta }
    }

    pub fn stav(&self) -> &StavObrazovkyParovania {
        &self.stav
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    fn cela() -> AkciaS3 {
        AkciaS3::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostParovania) -> AkciaS3 {
        // H163: hláška o karte – len Späť; kód, stav ani chyba servera ju neprepíšu (párovanie nebeží)
        if self.stav == StavObrazovkyParovania::Karta {
            return match u {
                UdalostParovania::Kluc(Kluc::Spat) => AkciaS3::Zavriet,
                _ => AkciaS3::Nic,
            };
        }
        match u {
            UdalostParovania::Kod(p, teraz) => {
                let plati_do_ms = p.plati_s.map(|s| teraz + s * 1000);
                self.stav = StavObrazovkyParovania::Kod {
                    kod: p.kod,
                    plati_do_ms,
                    zostava_min: zostava_min(plati_do_ms, teraz),
                };
                Self::cela()
            }
            UdalostParovania::Stav(StavParovania::Caka) => AkciaS3::Nic,
            UdalostParovania::Stav(StavParovania::Schvalene(_)) => AkciaS3::Prihlaseny,
            UdalostParovania::Stav(StavParovania::Prepadol) => self.ziadaj_kod(),
            UdalostParovania::Stav(StavParovania::Iny(_)) | UdalostParovania::Chyba => {
                if self.stav == StavObrazovkyParovania::Chyba {
                    return AkciaS3::Nic;
                }
                self.stav = StavObrazovkyParovania::Chyba;
                Self::cela()
            }
            UdalostParovania::Cas(teraz) => {
                let StavObrazovkyParovania::Kod { plati_do_ms, zostava_min: z, .. } = &mut self.stav else {
                    return AkciaS3::Nic;
                };
                if plati_do_ms.is_some_and(|d| teraz >= d) {
                    // kód prepadol aj bez otázky – rovno nový
                    return self.ziadaj_kod();
                }
                let nova = zostava_min(*plati_do_ms, teraz);
                if nova == *z {
                    return AkciaS3::Nic;
                }
                *z = nova;
                AkciaS3::Prekresli(rozlozenie(&self.stupnica).odpocet)
            }
            UdalostParovania::Kluc(Kluc::Spat) => AkciaS3::Zavriet,
            UdalostParovania::Kluc(Kluc::Ok) if self.stav == StavObrazovkyParovania::Chyba => {
                self.ziadaj_kod()
            }
            UdalostParovania::Kluc(_) => AkciaS3::Nic,
        }
    }

    fn ziadaj_kod(&mut self) -> AkciaS3 {
        self.stav = StavObrazovkyParovania::ZiadamKod;
        AkciaS3::NovyKod
    }

    /// Nakreslí obrazovku v mierke `mierka` (1 = 1920 × 1080, 2 = 4K).
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None);
        let roz = rozlozenie(st);
        let pn = roz.panel;
        let p = okraj(st);
        prvky_tv::panel(&mut k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        // H163: hláška o karte nie je párovanie – nadpis „Server médií“
        let nadpis = if self.stav == StavObrazovkyParovania::Karta {
            "s3.domov.nadpis"
        } else {
            "s3.parovanie.nadpis"
        };
        k.text(texty::text(j, nadpis), pn.x + p, pn.y + p + st.nadpis.velkost, st.nadpis, t.text);
        match &self.stav {
            StavObrazovkyParovania::Kod { kod, zostava_min, .. } => {
                dlazdice_kodu(&mut k, v, st, kod, roz.kod);
                // odpočet a čakanie v jednom riadku (prekreslí sa raz za minútu)
                let caka = texty::text(j, "s3.parovanie.caka");
                let odpocet = match zostava_min {
                    Some(m) if *m > 1 => format!(
                        "{} · {caka}",
                        texty::text_s(j, "s3.parovanie.plati_min", &[("min", &m.to_string())])
                    ),
                    Some(_) => format!("{} · {caka}", texty::text(j, "s3.parovanie.plati_menej")),
                    None => caka.to_string(),
                };
                // dlhý preklad pri veľkom písme – len odpočet (čakanie je zrejmé z návodu)
                let odpocet = if k.sirka(&odpocet, st.popis) > roz.odpocet.w {
                    odpocet.split(" · ").next().unwrap_or_default().to_string()
                } else {
                    odpocet
                };
                let z = zakladna_v_strede(roz.odpocet.y, roz.odpocet.h, st.popis);
                k.text_v_strede(&odpocet, roz.odpocet.x, roz.odpocet.w, z, st.popis, t.text_druhy);
                let mut y = roz.odpocet.y + roz.odpocet.h + r(24.0) + st.text.velkost;
                for riadok in
                    prvky_tv::zalom(&k, texty::text(j, "s3.parovanie.navod"), pn.w - 2.0 * p, st.text)
                {
                    k.text_v_strede(&riadok, pn.x + p, pn.w - 2.0 * p, y, st.text, t.text);
                    y += st.text.velkost + r(14.0);
                }
            }
            StavObrazovkyParovania::ZiadamKod => {
                let z = zakladna_v_strede(roz.kod.y, roz.kod.h, st.text);
                let s = texty::text(j, "s3.parovanie.ziadam_kod");
                k.text_v_strede(s, roz.kod.x, roz.kod.w, z, st.text, t.text_druhy);
            }
            StavObrazovkyParovania::Chyba => {
                let mut y = roz.kod.y + st.text.velkost;
                for riadok in
                    prvky_tv::zalom(&k, texty::text(j, "s3.parovanie.chyba"), pn.w - 2.0 * p, st.text)
                {
                    k.text_v_strede(&riadok, pn.x + p, pn.w - 2.0 * p, y, st.text, t.text);
                    y += st.text.velkost + r(16.0);
                }
                let s = texty::text(j, "s3.parovanie.znova");
                k.text_v_strede(s, pn.x + p, pn.w - 2.0 * p, y + r(24.0), st.popis, t.text_druhy);
            }
            StavObrazovkyParovania::Karta => {
                let mut y = roz.kod.y + st.text.velkost;
                for riadok in
                    prvky_tv::zalom(&k, texty::text(j, "s3.parovanie.karta"), pn.w - 2.0 * p, st.text)
                {
                    k.text_v_strede(&riadok, pn.x + p, pn.w - 2.0 * p, y, st.text, t.text);
                    y += st.text.velkost + r(16.0);
                }
            }
        }
        let spat = texty::text(j, "s3.spat_zrusit");
        k.text_v_strede(spat, pn.x + p, pn.w - 2.0 * p, pn.y + pn.h - p, st.popis, t.text_druhy);
        k
    }
}

/// Kód po znakoch v dlaždiciach (ľahko sa odpíše); medzera alebo spojovník v kóde = väčšia medzera medzi skupinami.
pub(crate) fn dlazdice_kodu(k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, kod: &str, o: Obdlznik) {
    let t = v.tema;
    let r = |b: f32| st.rozmer(b);
    let znaky: Vec<char> = kod.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    let skupiny: Vec<usize> = kod.split(['-', ' ']).map(|s| s.chars().count()).filter(|n| *n > 0).collect();
    let n = znaky.len().max(1) as f32;
    let medzery_skupin = skupiny.len().saturating_sub(1) as f32;
    // dlaždica 112 × 168 bodov pri referencii; pri dlhom kóde sa zmenší, aby sa zmestil
    let (mut dw, mut medzera, mut medzera_skupiny) = (r(112.0), r(16.0), r(40.0));
    let sirka = |dw: f32, m: f32, ms: f32| n * dw + (n - 1.0 - medzery_skupin) * m + medzery_skupin * ms;
    let q = (o.w / sirka(dw, medzera, medzera_skupiny)).min(1.0);
    (dw, medzera, medzera_skupiny) = (dw * q, medzera * q, medzera_skupiny * q);
    let dh = o.h.min(dw * 1.5);
    let rez = Rez {
        meno: "kód",
        velkost: (dh * 0.42 / 2.0).round() * 2.0,
        hrubka: (dh * 0.42 * 0.11).max(st.titul.hrubka),
    };
    let mut x = o.x + (o.w - sirka(dw, medzera, medzera_skupiny)) / 2.0;
    let y = o.y + (o.h - dh) / 2.0;
    let mut v_skupine = 0;
    let mut skupina = 0;
    for c in znaky {
        k.obdlznik(x, y, dw, dh, R_VELKE, t.plocha_vyssia);
        k.ram_dnu(x, y, dw, dh, R_VELKE, 2.0, t.okraj_silny);
        let s = c.to_string();
        k.text_v_strede(&s, x, dw, zakladna_v_strede(y, dh, rez), rez, t.text);
        v_skupine += 1;
        x += dw;
        if skupiny.get(skupina).is_some_and(|&d| v_skupine == d) && skupina + 1 < skupiny.len() {
            x += medzera_skupiny;
            skupina += 1;
            v_skupine = 0;
        } else {
            x += medzera;
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use lyra_s3::typy::{Prihlasenie, Tokeny};

    fn par(kod: &str, plati: Option<u64>) -> Parovanie {
        Parovanie { kod: kod.into(), plati_s: plati, interval_s: 5 }
    }

    #[test]
    fn kod_odpocet_a_prepadnutie() {
        let (mut o, a) = ObrazovkaParovania::nova(StupnicaTv::REFERENCNA);
        assert_eq!(a, AkciaS3::NovyKod);
        assert!(matches!(
            o.udalost(UdalostParovania::Kod(par("ABCD-1234", Some(600)), 1_000)),
            AkciaS3::Prekresli(_)
        ));
        assert!(matches!(o.stav(), StavObrazovkyParovania::Kod { zostava_min: Some(10), .. }));
        // v tej istej minúte sa nič neprekresľuje (chladný systém); inak len riadok odpočtu
        assert_eq!(o.udalost(UdalostParovania::Cas(30_000)), AkciaS3::Nic);
        assert_eq!(
            o.udalost(UdalostParovania::Cas(61_001 + 1_000)),
            AkciaS3::Prekresli(rozlozenie(o.stupnica()).odpocet)
        );
        assert_eq!(o.udalost(UdalostParovania::Stav(StavParovania::Caka)), AkciaS3::Nic);
        // čas vypršal → nový kód bez čakania na odpoveď 410
        assert_eq!(o.udalost(UdalostParovania::Cas(601_000)), AkciaS3::NovyKod);
        assert_eq!(o.stav(), &StavObrazovkyParovania::ZiadamKod);
        o.udalost(UdalostParovania::Kod(par("XYZ", None), 0));
        assert_eq!(o.udalost(UdalostParovania::Stav(StavParovania::Prepadol)), AkciaS3::NovyKod);
    }

    #[test]
    fn chyba_schvalenie_a_spat() {
        let (mut o, _) = ObrazovkaParovania::nova(StupnicaTv::REFERENCNA);
        assert!(matches!(o.udalost(UdalostParovania::Chyba), AkciaS3::Prekresli(_)));
        assert_eq!(o.udalost(UdalostParovania::Chyba), AkciaS3::Nic);
        assert_eq!(o.udalost(UdalostParovania::Kluc(Kluc::Ok)), AkciaS3::NovyKod);
        o.udalost(UdalostParovania::Kod(par("1234", Some(300)), 0));
        assert_eq!(o.udalost(UdalostParovania::Kluc(Kluc::Ok)), AkciaS3::Nic);
        let tokeny = Tokeny { pristupovy: "a".into(), obnovovaci: "b".into(), ..Tokeny::default() };
        let s = StavParovania::Schvalene(Box::new(Prihlasenie { tokeny, pouzivatel: None }));
        assert_eq!(o.udalost(UdalostParovania::Stav(s)), AkciaS3::Prihlaseny);
        assert_eq!(o.udalost(UdalostParovania::Kluc(Kluc::Spat)), AkciaS3::Zavriet);
    }

    /// **H163 (nález H159 D2):** hláška o karte – bez nového kódu; OK, chyba ani kód ju nezmenia, Späť zavrie;
    /// nakreslí sa vo všetkých jazykoch.
    #[test]
    fn h163_karta_nedostupna_bez_kodu() {
        let mut o = ObrazovkaParovania::karta(StupnicaTv::REFERENCNA);
        assert_eq!(o.stav(), &StavObrazovkyParovania::Karta);
        assert_eq!(o.udalost(UdalostParovania::Kluc(Kluc::Ok)), AkciaS3::Nic);
        assert_eq!(o.udalost(UdalostParovania::Chyba), AkciaS3::Nic);
        assert_eq!(o.udalost(UdalostParovania::Kod(par("1234", Some(60)), 0)), AkciaS3::Nic);
        assert_eq!(o.udalost(UdalostParovania::Cas(120_000)), AkciaS3::Nic);
        assert_eq!(o.stav(), &StavObrazovkyParovania::Karta);
        for j in [crate::texty::Jazyk::Cs, crate::texty::Jazyk::Sk, crate::texty::Jazyk::En] {
            let v = Vzhlad { tema: &orchidea_vzhlad::tema::NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
            let _ = o.kresli(&v, 1.0);
        }
        assert_eq!(o.udalost(UdalostParovania::Kluc(Kluc::Spat)), AkciaS3::Zavriet);
    }
}
