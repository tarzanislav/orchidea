//! Správa zdrojov IPTV (F #22 7441023537): zoznam pridaných zdrojov (menovka, druh – zoznam M3U alebo Xtream
//! Codes, otvorený zdroj vyznačený plným krúžkom), dole **Pridať zdroj**. OK na zdroji ho otvorí, **Ponuka**
//! na zdroji otvorí potvrdenie odobratia (predvolene zamerané Zrušiť – heslo sa zmaže z karty), Späť zavrie.
//!
//! Obrazovka nič neukladá ani neodoberá: vráti príkaz ([`PrikazSpravyZdrojov`]) a hostiteľ (KLÍČ – F) ho vykoná
//! a pošle nový zoznam ([`UdalostSpravyZdrojov::Zdroje`]). Adresa, meno ani heslo zdroja sem nechodia – len
//! menovka, ktorú zdroju dal používateľ. **H452** (vlastník 25. 12.: adresa servera na TV mýli a je súkromná):
//! zdroj bez menovky (hostiteľ menovku odvodenú z adresy nepošle) sa ukáže všeobecne „Server IPTV“, pri viacerých
//! takých s poradovým číslom.

use super::zdroj::DruhZdroja;
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Zdroj v zozname.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZdrojZoznamu {
    /// meno zdroja (napríklad „Doma“) – nie adresa; prázdne = všeobecný text „Server IPTV“ (H452)
    pub menovka: String,
    pub druh: DruhZdroja,
    /// práve otvorený zdroj
    pub aktivny: bool,
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazSpravyZdrojov {
    /// otvoriť zdroj `i` (zoznam staníc)
    Otvor(usize),
    /// otvoriť pridanie zdroja (`PridanieZdroja`)
    Pridaj,
    /// odobrať zdroj `i` (potvrdené) – hostiteľ zmaže aj heslo z karty
    Odober(usize),
    Zavriet,
}

/// Odozva na udalosť.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OdozvaSpravyZdrojov {
    pub prikaz: Option<PrikazSpravyZdrojov>,
    pub prekresli: Option<Obdlznik>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostSpravyZdrojov {
    /// nový zoznam (po pridaní, odobratí alebo otvorení)
    Zdroje(Vec<ZdrojZoznamu>),
    Kluc(Kluc),
}

/// Čo je otvorené nad zoznamom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OknoSpravyZdrojov {
    Ziadne,
    /// potvrdenie odobratia zdroja `i`; `true` = zamerané Odobrať
    Odobratie(usize, bool),
}

/// Obrazovka správy zdrojov IPTV.
#[derive(Debug, Clone)]
pub struct SpravaZdrojov {
    stupnica: StupnicaTv,
    zdroje: Vec<ZdrojZoznamu>,
    /// zameraný riadok: `0..n` zdroje, `n` = Pridať zdroj
    zamerany: usize,
    okno: OknoSpravyZdrojov,
    posun_y: f32,
}

fn text_druhu(j: Jazyk, d: DruhZdroja) -> &'static str {
    texty::text(
        j,
        match d {
            DruhZdroja::M3u => "iptv.sprava.m3u",
            DruhZdroja::Xtream => "iptv.sprava.xtream",
        },
    )
}

/// **H452:** menovka zdroja `i` na obrazovku – prázdna = „Server IPTV“, pri viacerých zdrojoch bez menovky
/// s poradovým číslom medzi nimi („Server IPTV 2“).
pub fn menovka_zdroja(j: Jazyk, zdroje: &[ZdrojZoznamu], i: usize) -> String {
    let Some(z) = zdroje.get(i) else { return String::new() };
    if !z.menovka.trim().is_empty() {
        return z.menovka.clone();
    }
    let vseobecny = texty::text(j, "iptv.sprava.bez_mena");
    let bez_mena = zdroje.iter().filter(|z| z.menovka.trim().is_empty()).count();
    if bez_mena < 2 {
        return vseobecny.to_string();
    }
    let poradie = zdroje[..i].iter().filter(|z| z.menovka.trim().is_empty()).count() + 1;
    format!("{vseobecny} {poradie}")
}

impl SpravaZdrojov {
    pub fn nova(st: StupnicaTv, zdroje: Vec<ZdrojZoznamu>) -> SpravaZdrojov {
        // zameraný je otvorený zdroj, inak prvý riadok
        let zamerany = zdroje.iter().position(|z| z.aktivny).unwrap_or(0);
        let mut s =
            SpravaZdrojov { stupnica: st, zdroje, zamerany, okno: OknoSpravyZdrojov::Ziadne, posun_y: 0.0 };
        s.posun();
        s
    }

    pub fn zdroje(&self) -> &[ZdrojZoznamu] {
        &self.zdroje
    }

    /// Zameraný zdroj (`None` = Pridať zdroj).
    pub fn zameranie(&self) -> Option<usize> {
        (self.zamerany < self.zdroje.len()).then_some(self.zamerany)
    }

    pub fn okno(&self) -> OknoSpravyZdrojov {
        self.okno
    }

    // ------------------------------------------------------------------------------------------ rozloženie

    fn vyska_riadku(&self) -> f32 {
        let st = &self.stupnica;
        st.rozmer(88.0).max((HORE - DOLE) * st.text.velkost + st.rozmer(28.0))
    }

    fn hore(&self) -> f32 {
        self.stupnica.okraj_y() + (HORE - DOLE) * self.stupnica.nadpis.velkost + self.stupnica.rozmer(32.0)
    }

    /// Spodný okraj zoznamu – pod ním je riadok nápovedy (Ponuka – odobrať).
    fn dole(&self) -> f32 {
        H - self.stupnica.okraj_y() - (HORE - DOLE) * self.stupnica.popis.velkost - self.stupnica.rozmer(24.0)
    }

    fn sirka(&self) -> f32 {
        self.stupnica.rozmer(1100.0).min(W - 2.0 * self.stupnica.okraj_x())
    }

    /// Riadok `i` (pred posunom); `n` = Pridať zdroj (oddelený medzerou).
    fn riadok(&self, i: usize) -> Obdlznik {
        let h = self.vyska_riadku();
        let krok = h + self.stupnica.rozmer(8.0);
        let mut y = self.hore() + i as f32 * krok;
        if i == self.zdroje.len() && i > 0 {
            y += self.stupnica.rozmer(24.0);
        }
        Obdlznik::novy(self.stupnica.okraj_x(), y, self.sirka(), h)
    }

    fn na_obrazovke(&self, i: usize) -> Obdlznik {
        let o = self.riadok(i);
        Obdlznik::novy(o.x, o.y - self.posun_y, o.w, o.h)
    }

    fn posun(&mut self) {
        let o = self.riadok(self.zamerany);
        if o.y - self.posun_y < self.hore() {
            self.posun_y = (o.y - self.hore()).max(0.0);
        } else if o.y + o.h - self.posun_y > self.dole() {
            self.posun_y = o.y + o.h - self.dole();
        }
    }

    fn cela() -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, W, H))
    }

    // ------------------------------------------------------------------------------------------ udalosti

    pub fn udalost(&mut self, u: UdalostSpravyZdrojov) -> OdozvaSpravyZdrojov {
        match u {
            UdalostSpravyZdrojov::Zdroje(z) => {
                let bol_pridat = self.zameranie().is_none();
                self.zdroje = z;
                // po odobratí ostane zameranie na tom istom mieste (posledný zdroj, ak bol odobratý posledný)
                self.zamerany = if bol_pridat {
                    self.zdroje.len()
                } else {
                    self.zamerany.min(self.zdroje.len().saturating_sub(1))
                };
                if self.zdroje.is_empty() {
                    self.zamerany = 0;
                }
                if matches!(self.okno, OknoSpravyZdrojov::Odobratie(i, _) if i >= self.zdroje.len()) {
                    self.okno = OknoSpravyZdrojov::Ziadne;
                }
                self.posun_y = 0.0;
                self.posun();
                OdozvaSpravyZdrojov { prikaz: None, prekresli: Self::cela() }
            }
            UdalostSpravyZdrojov::Kluc(k) => self.kluc(k),
        }
    }

    fn kluc(&mut self, k: Kluc) -> OdozvaSpravyZdrojov {
        let nic = OdozvaSpravyZdrojov::default();
        if let OknoSpravyZdrojov::Odobratie(i, odobrat) = self.okno {
            return match k {
                Kluc::Vlavo | Kluc::Vpravo => {
                    self.okno = OknoSpravyZdrojov::Odobratie(i, !odobrat);
                    OdozvaSpravyZdrojov { prikaz: None, prekresli: Self::cela() }
                }
                Kluc::Ok | Kluc::Spat => {
                    self.okno = OknoSpravyZdrojov::Ziadne;
                    let prikaz = (k == Kluc::Ok && odobrat).then_some(PrikazSpravyZdrojov::Odober(i));
                    OdozvaSpravyZdrojov { prikaz, prekresli: Self::cela() }
                }
                _ => nic,
            };
        }
        let stary = (self.zamerany, self.posun_y);
        match k {
            Kluc::Hore if self.zamerany > 0 => self.zamerany -= 1,
            Kluc::Dole if self.zamerany < self.zdroje.len() => self.zamerany += 1,
            // H41: o stranu (CH±, Page Up / Page Down) a prvý / posledný riadok (Home / End; posledný je Pridať
            // zdroj) – `tv::zoznam`
            k if crate::zoznam::je_presun(k) => {
                let strana = ((self.dole() - self.hore()) / (self.vyska_riadku() + self.stupnica.rozmer(8.0)))
                    .floor() as usize;
                match crate::zoznam::presun(k, self.zamerany, self.zdroje.len() + 1, strana) {
                    Some(i) if i != self.zamerany => self.zamerany = i,
                    _ => return nic,
                }
            }
            Kluc::Ok => {
                let prikaz = match self.zameranie() {
                    Some(i) => PrikazSpravyZdrojov::Otvor(i),
                    None => PrikazSpravyZdrojov::Pridaj,
                };
                return OdozvaSpravyZdrojov { prikaz: Some(prikaz), prekresli: None };
            }
            Kluc::Ponuka => {
                let Some(i) = self.zameranie() else { return nic };
                self.okno = OknoSpravyZdrojov::Odobratie(i, false);
                return OdozvaSpravyZdrojov { prikaz: None, prekresli: Self::cela() };
            }
            Kluc::Spat => {
                return OdozvaSpravyZdrojov { prikaz: Some(PrikazSpravyZdrojov::Zavriet), prekresli: None };
            }
            // napísané písmeno skočí na ďalší zdroj, ktorý ním začína (vlastník 6. 12., `tv::zoznam`)
            k if crate::zoznam::je_skok(k) && !self.zdroje.is_empty() => {
                let od = self.zamerany.min(self.zdroje.len() - 1);
                match crate::zoznam::skok(self.zdroje.iter().map(|z| z.menovka.as_str()), od, k) {
                    Some(i) if i != self.zamerany => self.zamerany = i,
                    _ => return nic,
                }
            }
            _ => return nic,
        }
        self.posun();
        if self.posun_y != stary.1 {
            return OdozvaSpravyZdrojov { prikaz: None, prekresli: Self::cela() };
        }
        let a = self.na_obrazovke(stary.0);
        let b = self.na_obrazovke(self.zamerany);
        let d = 12.0;
        let o = a.spoj(&b);
        // nápoveda dole sa mení podľa toho, či je zameraný zdroj alebo Pridať
        let napoveda = Obdlznik::novy(0.0, self.dole(), W, H - self.dole());
        OdozvaSpravyZdrojov {
            prikaz: None,
            prekresli: Some(Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d).spoj(&napoveda)),
        }
    }

    // ------------------------------------------------------------------------------------------ kreslenie

    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        k.text(
            texty::text(j, "iptv.sprava.nadpis"),
            st.okraj_x(),
            st.okraj_y() + HORE * st.nadpis.velkost,
            st.nadpis,
            t.text,
        );
        let p = r(28.0);
        for i in 0..=self.zdroje.len() {
            let o = self.na_obrazovke(i);
            if o.y < self.hore() - 0.5 || o.y + o.h > self.dole() + 0.5 {
                continue;
            }
            let zamerany = i == self.zamerany && self.okno == OknoSpravyZdrojov::Ziadne;
            let fill = if zamerany { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, fill);
            let z = zakladna_v_strede(o.y, o.h, st.text);
            let rk = (st.text.velkost * 0.42).round();
            let (cx, cy) = (o.x + p + rk, o.y + o.h / 2.0);
            match self.zdroje.get(i) {
                Some(zdroj) => {
                    // otvorený zdroj: plný krúžok (tvar), ostatné obrys – ako výber hodnoty
                    if zdroj.aktivny {
                        k.kruh(cx, cy, rk, t.text);
                    } else {
                        let hr = r(4.0).max(3.0);
                        k.ram(
                            cx - rk + hr / 2.0,
                            cy - rk + hr / 2.0,
                            2.0 * rk - hr,
                            2.0 * rk - hr,
                            rk - hr / 2.0,
                            hr,
                            t.text,
                        );
                    }
                    let tx = cx + rk + r(20.0);
                    let druh = skrat(&k, text_druhu(j, zdroj.druh), (o.w - 2.0 * p) * 0.4, st.text);
                    let w_d = k.sirka(&druh, st.text) + r(24.0);
                    k.text(
                        &skrat(&k, &menovka_zdroja(j, &self.zdroje, i), o.x + o.w - p - w_d - tx, st.text),
                        tx,
                        z,
                        st.text,
                        t.text,
                    );
                    // na ploche riadku má sivý text malý kontrast – druh v plnej farbe textu
                    k.text_vpravo(&druh, o.x + o.w - p, z, st.text, t.text);
                }
                None => {
                    // Pridať zdroj: znamienko plus z dvoch pásikov
                    let hr = r(4.0).max(3.0);
                    k.obdlznik(cx - rk, cy - hr / 2.0, 2.0 * rk, hr, hr / 2.0, t.text);
                    k.obdlznik(cx - hr / 2.0, cy - rk, hr, 2.0 * rk, hr / 2.0, t.text);
                    let tx = cx + rk + r(20.0);
                    let s = skrat(&k, texty::text(j, "iptv.sprava.pridat"), o.x + o.w - p - tx, st.text);
                    k.text(&s, tx, z, st.text, t.text);
                }
            }
            if zamerany {
                prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, R_VELKE);
            }
        }
        if self.zdroje.is_empty() {
            // prázdny zoznam: vysvetlenie pod riadkom Pridať zdroj
            let o = self.na_obrazovke(0);
            let riadky = prvky_tv::zalom(&k, texty::text(j, "iptv.sprava.ziadny"), self.sirka(), st.text);
            let mut z = o.y + o.h + r(32.0) + HORE * st.text.velkost;
            for riadok in riadky {
                if z - DOLE * st.text.velkost > self.dole() {
                    break;
                }
                k.text(&riadok, st.okraj_x(), z, st.text, t.text);
                z += prvky_tv::rozstup_riadkov(st.text);
            }
        }
        // posuvník vpravo od zoznamu – zoznam pokračuje (vlastník 5. 12.)
        let koniec = {
            let o = self.riadok(self.zdroje.len());
            o.y + o.h
        };
        prvky_tv::posuvnik(
            &mut k,
            t,
            st.okraj_x() + self.sirka() + r(16.0),
            self.hore(),
            r(prvky_tv::SIRKA_POSUVNIKA),
            self.dole() - self.hore(),
            self.posun_y,
            self.dole() - self.hore(),
            koniec - self.hore(),
        );
        // nápoveda: Ponuka odoberie zameraný zdroj
        if self.zameranie().is_some() && self.okno == OknoSpravyZdrojov::Ziadne {
            let z = H - st.okraj_y() + DOLE * st.popis.velkost;
            let n = skrat(&k, texty::text(j, "iptv.sprava.napoveda"), W - 2.0 * st.okraj_x(), st.popis);
            k.text(&n, st.okraj_x(), z, st.popis, t.text);
        }
        if let OknoSpravyZdrojov::Odobratie(i, odobrat) = self.okno {
            self.kresli_odobratie(&mut k, v, i, odobrat);
        }
        k
    }

    fn kresli_odobratie(&self, k: &mut Kreslic, v: &Vzhlad, i: usize, odobrat: bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        k.obdlznik_a(0.0, 0.0, W, H, 0.0, 0x000000, 140.0);
        let w = r(1000.0).min(W - 2.0 * st.okraj_x());
        let p = r(48.0);
        let menovka = menovka_zdroja(j, &self.zdroje, i);
        let otazka = texty::text_s(j, "iptv.sprava.odobrat_otazka", &[("meno", &menovka)]);
        let mut riadky = prvky_tv::zalom(k, &otazka, w - 2.0 * p, st.text);
        riadky.truncate(3);
        let popis = prvky_tv::zalom(k, texty::text(j, "iptv.sprava.odobrat_popis"), w - 2.0 * p, st.text);
        let rh = prvky_tv::rozstup_riadkov(st.text);
        let th = r(72.0).max((HORE - DOLE) * st.text.velkost + r(16.0));
        let h = (2.0 * p + (riadky.len() + popis.len()) as f32 * rh + r(16.0) + r(32.0) + th)
            .min(H - 2.0 * st.okraj_y());
        let (x, y) = ((W - w) / 2.0, (H - h) / 2.0);
        // nepriehľadný panel – sklo nad stmaveným obrazom by text stlmilo
        k.obdlznik(x, y, w, h, R_VELKE, t.plocha);
        k.ram_dnu(x, y, w, h, R_VELKE, 2.0, t.okraj_silny);
        let mut z = y + p + HORE * st.text.velkost;
        for riadok in &riadky {
            k.text(riadok, x + p, z, st.text, t.text);
            z += rh;
        }
        z += r(16.0);
        for riadok in &popis {
            k.text(riadok, x + p, z, st.text, t.text);
            z += rh;
        }
        let ty = y + h - p - th;
        let mut tx = x + p;
        for (n, kl) in ["iptv.sprava.odobrat", "iptv.sprava.zrusit"].iter().enumerate() {
            let s = texty::text(j, kl);
            let tw = k.sirka(s, st.text) + r(64.0);
            let zamerany = (n == 0) == odobrat;
            let fill = if zamerany { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            k.obdlznik(tx, ty, tw, th, th / 2.0, fill);
            k.text_v_strede(s, tx, tw, zakladna_v_strede(ty, th, st.text), st.text, t.text);
            if zamerany {
                prvky_tv::zameranie(k, t, tx, ty, tw, th, th / 2.0);
            }
            tx += tw + r(24.0);
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H452:** zdroj bez menovky = „Server IPTV“, viac takých s poradím medzi nimi; vlastné meno ostáva.
    #[test]
    fn h452_menovka_bez_adresy() {
        let z = |m: &str| ZdrojZoznamu { menovka: m.into(), druh: DruhZdroja::M3u, aktivny: false };
        let j = Jazyk::Sk;
        assert_eq!(menovka_zdroja(j, &[z("")], 0), "Server IPTV");
        assert_eq!(menovka_zdroja(Jazyk::En, &[z("")], 0), "IPTV server");
        let zdroje = [z(""), z("Doma"), z("")];
        let mena: Vec<String> = (0..3).map(|i| menovka_zdroja(j, &zdroje, i)).collect();
        assert_eq!(mena, ["Server IPTV 1", "Doma", "Server IPTV 2"]);
        assert_eq!(menovka_zdroja(j, &zdroje, 7), "");
    }
}
