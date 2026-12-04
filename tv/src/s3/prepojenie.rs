//! Prepojenie účtu služby kódom (S3-7, rozhranie servera 2.9): server ponúkne službu (rozšírenie), TV ukáže kód,
//! adresu overenia a **kód QR s adresou** – vlastník ju otvorí v telefóne a kód zadá tam; heslo sa na TV nepíše.
//! Meno služby dodá server (v kóde nie je).
//!
//! Hostiteľ: `POST /me/integrations/{group}/account` → [`UdalostPrepojenia::Kod`]; každých `interval` s
//! `POST …/account/poll` → [`UdalostPrepojenia::Stav`]; raz za minútu [`UdalostPrepojenia::Cas`] (odpočet v minútach
//! – prekreslí sa len riadok odpočtu). Obrazovka vráti [`AkciaS3`]: nový kód, zavrieť alebo čo prekresliť.
//! Kód QR kóduje vlastný kodér `orchidea_formaty::qr` (ISO/IEC 18004).

use super::AkciaS3;
use super::detail::skrat;
use super::parovanie::dlazdice_kodu;
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty;
use crate::udalosti::Kluc;
use lyra_s3::typy::{KodPrepojenia, PrepojenieUctu, StavPrepojenia};
use orchidea_formaty::qr::{KodQr, Uroven, zakoduj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova};

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Tichá zóna okolo kódu QR (moduly, §6.3.8 normy).
const TICHA_ZONA: usize = 4;

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostPrepojenia {
    /// nový kód zo servera; `teraz_ms` – monotónny čas hostiteľa (pre odpočet platnosti)
    Kod(KodPrepojenia, u64),
    /// odpoveď na otázku o stave
    Stav(PrepojenieUctu),
    /// server nedostupný alebo chyba odpovede (text sa nezobrazuje)
    Chyba,
    /// čas hostiteľa (stačí raz za minútu)
    Cas(u64),
    Kluc(Kluc),
}

/// Čo obrazovka práve ukazuje.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StavObrazovkyPrepojenia {
    ZiadamKod,
    Kod {
        kod: String,
        adresa: String,
        qr: Option<KodQr>,
        plati_do_ms: Option<u64>,
        zostava_min: Option<u64>,
    },
    /// prepojené – meno účtu v službe, ak ho server uviedol
    Prepojene(Option<String>),
    /// vlastník prepojenie odmietol – OK = nový kód
    Odmietnute,
    /// server neodpovedá – OK = nový kód
    Chyba,
}

/// Rozloženie obrazovky (body).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RozlozeniePrepojenia {
    pub panel: Obdlznik,
    /// ľavý stĺpec (kód, odpočet, návod, adresa)
    pub stlpec: Obdlznik,
    pub kod: Obdlznik,
    pub odpocet: Obdlznik,
    /// štvorec kódu QR vrátane tichej zóny
    pub qr: Obdlznik,
}

fn okraj(st: &StupnicaTv) -> f32 {
    st.rozmer(56.0).min(64.0)
}

/// Rozloženie pre stupnicu `st`: kód a texty vľavo, kód QR vpravo (pri veľkom písme menší).
pub fn rozlozenie(st: &StupnicaTv) -> RozlozeniePrepojenia {
    let r = |b: f32| st.rozmer(b);
    let w = r(1480.0).min(W - 2.0 * TV_OKRAJ_X);
    let h = r(780.0).min(H - 2.0 * TV_OKRAJ_Y);
    let panel = Obdlznik::novy((W - w) / 2.0, (H - h) / 2.0, w, h);
    let p = okraj(st);
    let hore = panel.y + p + 1.32 * st.nadpis.velkost + r(16.0) + 1.32 * st.text.velkost + r(32.0);
    let dole = panel.y + panel.h - p - st.popis.velkost - r(24.0);
    // QR: najviac r(400), najviac polovica šírky a celá výška pod nadpisom
    let q = r(400.0).min((w - 2.0 * p) * 0.4).min(dole - hore);
    let qr = Obdlznik::novy(panel.x + w - p - q, hore, q, q);
    let stlpec = Obdlznik::novy(panel.x + p, hore, qr.x - r(48.0) - (panel.x + p), dole - hore);
    let kod_h = if st.mierka > crate::domov::MIERKA_RIADKOV { r(100.0) } else { r(150.0) };
    let kod = Obdlznik::novy(stlpec.x, hore, stlpec.w, kod_h);
    let odpocet = Obdlznik::novy(stlpec.x, kod.y + kod.h + r(24.0), stlpec.w, st.popis.velkost + r(24.0));
    RozlozeniePrepojenia { panel, stlpec, kod, odpocet, qr }
}

fn zostava_min(plati_do_ms: Option<u64>, teraz_ms: u64) -> Option<u64> {
    plati_do_ms.map(|d| d.saturating_sub(teraz_ms).div_ceil(60_000))
}

/// Obrazovka prepojenia služby.
#[derive(Debug, Clone)]
pub struct ObrazovkaPrepojenia {
    stupnica: StupnicaTv,
    sluzba: String,
    stav: StavObrazovkyPrepojenia,
}

impl ObrazovkaPrepojenia {
    /// Nová obrazovka pre službu `sluzba` (meno zo servera) – hostiteľ hneď požiada o kód (`AkciaS3::NovyKod`).
    pub fn nova(st: StupnicaTv, sluzba: String) -> (ObrazovkaPrepojenia, AkciaS3) {
        (
            ObrazovkaPrepojenia { stupnica: st, sluzba, stav: StavObrazovkyPrepojenia::ZiadamKod },
            AkciaS3::NovyKod,
        )
    }

    pub fn stav(&self) -> &StavObrazovkyPrepojenia {
        &self.stav
    }

    fn cela() -> AkciaS3 {
        AkciaS3::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
    }

    fn ziadaj_kod(&mut self) -> AkciaS3 {
        self.stav = StavObrazovkyPrepojenia::ZiadamKod;
        AkciaS3::NovyKod
    }

    fn nastav(&mut self, s: StavObrazovkyPrepojenia) -> AkciaS3 {
        if self.stav == s {
            return AkciaS3::Nic;
        }
        self.stav = s;
        Self::cela()
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostPrepojenia) -> AkciaS3 {
        match u {
            UdalostPrepojenia::Kod(k, teraz) => {
                let plati_do_ms = k.plati_s.map(|s| teraz + s * 1000);
                // kód QR len s adresou overenia (http/https); úroveň M znesie ~15 % poškodenia
                let qr = (k.adresa_overenia.starts_with("https://")
                    || k.adresa_overenia.starts_with("http://"))
                .then(|| zakoduj(k.adresa_overenia.as_bytes(), Uroven::M).ok())
                .flatten();
                self.stav = StavObrazovkyPrepojenia::Kod {
                    kod: k.kod,
                    adresa: k.adresa_overenia,
                    qr,
                    plati_do_ms,
                    zostava_min: zostava_min(plati_do_ms, teraz),
                };
                Self::cela()
            }
            UdalostPrepojenia::Stav(p) => match p.stav {
                StavPrepojenia::Caka | StavPrepojenia::Odpojene => AkciaS3::Nic,
                StavPrepojenia::Prepojene => self.nastav(StavObrazovkyPrepojenia::Prepojene(p.ucet)),
                StavPrepojenia::Prepadol => self.ziadaj_kod(),
                StavPrepojenia::Zamietnute => self.nastav(StavObrazovkyPrepojenia::Odmietnute),
                _ => self.nastav(StavObrazovkyPrepojenia::Chyba),
            },
            UdalostPrepojenia::Chyba => match self.stav {
                StavObrazovkyPrepojenia::Prepojene(_) => AkciaS3::Nic,
                _ => self.nastav(StavObrazovkyPrepojenia::Chyba),
            },
            UdalostPrepojenia::Cas(teraz) => {
                let StavObrazovkyPrepojenia::Kod { plati_do_ms, zostava_min: z, .. } = &mut self.stav else {
                    return AkciaS3::Nic;
                };
                if plati_do_ms.is_some_and(|d| teraz >= d) {
                    return self.ziadaj_kod();
                }
                let nova = zostava_min(*plati_do_ms, teraz);
                if nova == *z {
                    return AkciaS3::Nic;
                }
                *z = nova;
                AkciaS3::Prekresli(rozlozenie(&self.stupnica).odpocet)
            }
            UdalostPrepojenia::Kluc(Kluc::Spat) => AkciaS3::Zavriet,
            UdalostPrepojenia::Kluc(Kluc::Ok) => match self.stav {
                StavObrazovkyPrepojenia::Prepojene(_) => AkciaS3::Zavriet,
                StavObrazovkyPrepojenia::Odmietnute | StavObrazovkyPrepojenia::Chyba => self.ziadaj_kod(),
                _ => AkciaS3::Nic,
            },
            UdalostPrepojenia::Kluc(_) => AkciaS3::Nic,
        }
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
        let sirka = pn.w - 2.0 * p;
        prvky_tv::panel(&mut k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let z = pn.y + p + 1.32 * st.nadpis.velkost - 0.32 * st.nadpis.velkost;
        let nadpis = texty::text(j, "s3.prepojenie.nadpis");
        k.text(&skrat(&k, nadpis, sirka, st.nadpis), pn.x + p, z, st.nadpis, t.text);
        let z2 = z + 0.32 * st.nadpis.velkost + r(16.0) + 1.3 * st.text.velkost;
        k.text(&skrat(&k, &self.sluzba, sirka, st.text), pn.x + p, z2, st.text, t.text_druhy);
        let s = roz.stlpec;
        let riadky = |k: &mut Kreslic, text: &str, y0: f32, rez, farba, najviac: usize| -> f32 {
            let mut y = y0;
            for riadok in prvky_tv::zalom(k, text, s.w, rez).into_iter().take(najviac) {
                let riadok = skrat(k, &riadok, s.w, rez);
                k.text(&riadok, s.x, y, rez, farba);
                y += prvky_tv::rozstup_riadkov(rez);
            }
            y
        };
        match &self.stav {
            StavObrazovkyPrepojenia::Kod { kod, adresa, qr, zostava_min, .. } => {
                dlazdice_kodu(&mut k, v, st, kod, roz.kod);
                let caka = texty::text(j, "s3.parovanie.caka");
                let odpocet = match zostava_min {
                    Some(m) if *m > 1 => format!(
                        "{} · {caka}",
                        texty::text_s(j, "s3.parovanie.plati_min", &[("min", &m.to_string())])
                    ),
                    Some(_) => format!("{} · {caka}", texty::text(j, "s3.parovanie.plati_menej")),
                    None => caka.to_string(),
                };
                let odpocet = if k.sirka(&odpocet, st.popis) > roz.odpocet.w {
                    odpocet.split(" · ").next().unwrap_or_default().to_string()
                } else {
                    odpocet
                };
                let zo = zakladna_v_strede(roz.odpocet.y, roz.odpocet.h, st.popis);
                k.text_v_strede(&odpocet, roz.odpocet.x, roz.odpocet.w, zo, st.popis, t.text_druhy);
                // návod a adresa (dlhá adresa v dvoch riadkoch, inak skrátená); pri veľkom písme má prednosť
                // adresa – návod dostane, koľko riadkov ostane (najviac tri)
                let y = roz.odpocet.y + roz.odpocet.h + r(24.0) + 1.3 * st.text.velkost;
                let rh = prvky_tv::rozstup_riadkov(st.text);
                let adresa_r = zalom_adresu(&k, adresa, s.w, st.text);
                let adresa_riadkov = adresa_r.len().clamp(1, 2);
                let volne =
                    ((s.y + s.h - (y - 1.3 * st.text.velkost) - r(8.0)) / rh).floor().max(0.0) as usize;
                let navod_riadkov = volne.saturating_sub(adresa_riadkov).min(3);
                let navod = prvky_tv::zalom(&k, texty::text(j, "s3.prepojenie.navod"), s.w, st.text);
                let mut y = y;
                for (i, riadok) in navod.iter().take(navod_riadkov).enumerate() {
                    let riadok = if i + 1 == navod_riadkov && navod.len() > navod_riadkov {
                        skrat(&k, &format!("{riadok} …"), s.w, st.text)
                    } else {
                        riadok.clone()
                    };
                    k.text(&riadok, s.x, y, st.text, t.text);
                    y += rh;
                }
                let mut y = y + if navod_riadkov > 0 { r(8.0) } else { 0.0 };
                for (i, riadok) in adresa_r.iter().take(adresa_riadkov).enumerate() {
                    let riadok = if i + 1 == adresa_riadkov && adresa_r.len() > adresa_riadkov {
                        skrat(&k, &format!("{riadok}{}", adresa_r[i + 1..].concat()), s.w, st.text)
                    } else {
                        riadok.clone()
                    };
                    k.text(&riadok, s.x, y, st.text, t.akcent_v_texte);
                    y += rh;
                }
                if let Some(q) = qr {
                    kresli_qr(&mut k, q, roz.qr, mierka);
                    let pod = texty::text(j, "s3.prepojenie.qr");
                    let zq = roz.qr.y + roz.qr.h + r(16.0) + st.popis.velkost;
                    if zq <= pn.y + pn.h - p - st.popis.velkost - r(24.0) {
                        k.text_v_strede(
                            &skrat(&k, pod, roz.qr.w, st.popis),
                            roz.qr.x,
                            roz.qr.w,
                            zq,
                            st.popis,
                            t.text_druhy,
                        );
                    }
                }
            }
            StavObrazovkyPrepojenia::ZiadamKod => {
                let z = zakladna_v_strede(roz.kod.y, roz.kod.h, st.text);
                k.text(texty::text(j, "s3.parovanie.ziadam_kod"), s.x, z, st.text, t.text_druhy);
            }
            StavObrazovkyPrepojenia::Prepojene(ucet) => {
                let text = match ucet {
                    Some(u) => texty::text_s(j, "s3.prepojenie.prepojene", &[("ucet", u)]),
                    None => texty::text(j, "s3.prepojenie.prepojene_bez").to_string(),
                };
                let y = riadky(&mut k, &text, s.y + st.text.velkost, st.text, t.text, 3);
                riadky(
                    &mut k,
                    texty::text(j, "s3.prepojenie.hotovo"),
                    y + r(24.0),
                    st.popis,
                    t.text_druhy,
                    1,
                );
            }
            StavObrazovkyPrepojenia::Odmietnute | StavObrazovkyPrepojenia::Chyba => {
                let kluc = if self.stav == StavObrazovkyPrepojenia::Odmietnute {
                    "s3.prepojenie.odmietnute"
                } else {
                    "s3.parovanie.chyba"
                };
                let y = riadky(&mut k, texty::text(j, kluc), s.y + st.text.velkost, st.text, t.text, 3);
                riadky(
                    &mut k,
                    texty::text(j, "s3.prepojenie.novy_kod"),
                    y + r(24.0),
                    st.popis,
                    t.text_druhy,
                    1,
                );
            }
        }
        let spat = texty::text(j, "s3.spat_zrusit");
        k.text_v_strede(spat, pn.x + p, sirka, pn.y + pn.h - p, st.popis, t.text_druhy);
        k
    }
}

/// Adresa zalomená do šírky `w`: prednostne za `/`, `.`, `-`, `?`, `&`, `=`, inak kdekoľvek (adresa nemá medzery).
fn zalom_adresu(k: &Kreslic, adresa: &str, w: f32, rez: orchidea_vzhlad::miery::Rez) -> Vec<String> {
    let znaky: Vec<char> = adresa.chars().collect();
    let mut riadky = Vec::new();
    let mut od = 0;
    while od < znaky.len() {
        // najdlhší kus od `od`, ktorý sa zmestí
        let mut po = od + 1;
        while po < znaky.len() && k.sirka(&znaky[od..=po].iter().collect::<String>(), rez) <= w {
            po += 1;
        }
        if po < znaky.len() {
            // späť na posledný oddeľovač v kuse (nie na začiatok)
            if let Some(i) =
                (od + 1..po).rev().find(|&i| matches!(znaky[i - 1], '/' | '.' | '-' | '?' | '&' | '='))
            {
                po = i;
            }
        }
        riadky.push(znaky[od..po].iter().collect());
        od = po;
    }
    riadky
}

/// Kód QR na bielom štvorci s tichou zónou; modul je celé číslo obrazových bodov (ostré hrany aj v 4K).
fn kresli_qr(k: &mut Kreslic, q: &KodQr, o: Obdlznik, mierka: f32) {
    let n = q.strana + 2 * TICHA_ZONA;
    let modul_px = ((o.w * mierka) / n as f32).floor().max(1.0);
    let modul = modul_px / mierka;
    let strana = modul * n as f32;
    let (x0, y0) =
        (((o.x + (o.w - strana) / 2.0) * mierka).round() / mierka, ((o.y) * mierka).round() / mierka);
    k.obdlznik(x0, y0, strana, strana, 0.0, 0xFFFFFF);
    for y in 0..q.strana {
        let mut x = 0;
        while x < q.strana {
            if !q.tmavy(x, y) {
                x += 1;
                continue;
            }
            // súvislý rad tmavých modulov jedným obdĺžnikom
            let od = x;
            while x < q.strana && q.tmavy(x, y) {
                x += 1;
            }
            let (px, py) = (x0 + (od + TICHA_ZONA) as f32 * modul, y0 + (y + TICHA_ZONA) as f32 * modul);
            k.obdlznik(px, py, (x - od) as f32 * modul, modul, 0.0, 0x000000);
        }
    }
}
