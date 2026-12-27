//! **Program staníc na celý večer a pripomienka relácie** (fronta C bod 8; posudok Fable 25. 12. – „archív staníc
//! a program na večer“, tvorivý nápad 5 „pripomienka relácie s programom na večer“).
//!
//! - [`ProgramVecera`] – okno: vľavo stanice (obľúbené – vyberie hostiteľ), vpravo relácie zvolenej stanice od
//!   18:00 do polnoci (čas miestny), práve bežiaca označená „teraz“, minulé tlmene. OK na budúcej relácii zapne
//!   alebo vypne pripomienku (záložka pri relácii).
//! - [`Pripomienky`] – zoznam pripomienok; hostiteľ sa budí len na najbližšiu ([`Pripomienky::dalsie_zobudenie`] –
//!   minútu pred začiatkom), [`Pripomienky::krok`] vráti tie, ktoré treba ukázať.
//! - [`kresli_oznam`] – panel dole „O minútu začína … – OK prepnúť“ (hostiteľ prepne stanicu).
//!
//! Program aj pripomienky dodá a drží hostiteľ (IPTV); tu nič nesťahuje ani neukladá.

use crate::iptv::RelaciaZoznamu;
use crate::kreslenie::Vzhlad;
use crate::napoveda::{self, Tlacidlo};
use crate::navigacia::Obdlznik;
use crate::texty;
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv};
use orchidea_vzhlad::prvky_tv;

/// Výška plochy obrazovky TV v bodoch návrhu.
const H: f32 = 1080.0;
/// Pripomienka sa ukáže toľko sekúnd pred začiatkom relácie.
pub const PRIPOMENUT_S: i64 = 60;
/// Pripomienka, ktorej relácia začala pred viac ako toľkými sekundami (krabička spala), sa zahodí.
pub const NESKORO_S: i64 = 5 * 60;
/// Najviac pripomienok (staršie sa nezapnú).
pub const NAJVIAC_PRIPOMIENOK: usize = 32;

/// Texty (cs/sk/en).
pub const KATALOG: &[(&str, &str, &str, &str)] = &[
    ("program.nadpis", "Program na večer", "Program na večer", "Tonight's schedule"),
    ("program.teraz", "teď", "teraz", "now"),
    ("program.ziadny", "Stanice program nemá.", "Stanica program nemá.", "No schedule for this channel."),
    ("program.oznam", "Za minutu začíná", "O minútu začína", "Starting in a minute"),
];

/// Stanica s reláciami na večer (poradie relácií podľa začiatku).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StanicaVecera {
    pub meno: String,
    pub relacie: Vec<RelaciaZoznamu>,
}

/// Pripomienka relácie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pripomienka {
    pub stanica: String,
    pub nazov: String,
    /// začiatok (sekundy od 1970, UTC)
    pub od: i64,
}

/// Pripomienky, ktoré drží hostiteľ.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pripomienky {
    v: Vec<Pripomienka>,
}

impl Pripomienky {
    pub fn je(&self, stanica: &str, od: i64) -> bool {
        self.v.iter().any(|p| p.stanica == stanica && p.od == od)
    }

    pub fn pocet(&self) -> usize {
        self.v.len()
    }

    /// Zapne alebo vypne pripomienku; `true` = je zapnutá. Nad [`NAJVIAC_PRIPOMIENOK`] sa nová nezapne.
    pub fn prepni(&mut self, p: Pripomienka) -> bool {
        if let Some(i) = self.v.iter().position(|x| x.stanica == p.stanica && x.od == p.od) {
            self.v.remove(i);
            return false;
        }
        if self.v.len() >= NAJVIAC_PRIPOMIENOK {
            return false;
        }
        self.v.push(p);
        self.v.sort_by_key(|p| p.od);
        true
    }

    /// Kedy sa má hostiteľ zobudiť (sekundy od 1970) – minútu pred najbližšou reláciou; `None` = žiadna.
    pub fn dalsie_zobudenie(&self) -> Option<i64> {
        self.v.iter().map(|p| p.od - PRIPOMENUT_S).min()
    }

    /// Pripomienky na ukázanie v čase `teraz` (vyberú sa zo zoznamu); príliš neskoré sa zahodia.
    pub fn krok(&mut self, teraz: i64) -> Vec<Pripomienka> {
        let (hotove, ostatne): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.v).into_iter().partition(|p| teraz >= p.od - PRIPOMENUT_S);
        self.v = ostatne;
        hotove.into_iter().filter(|p| teraz <= p.od + NESKORO_S).collect()
    }
}

/// Čo má hostiteľ urobiť po klávese v okne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AkciaProgramu {
    Nic,
    Prekresli,
    Zavriet,
    /// zapnúť alebo vypnúť pripomienku ([`Pripomienky::prepni`]) a prekresliť
    Pripomienka(Pripomienka),
}

/// Kde je zameranie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonaProgramu {
    Stanice,
    Relacie,
}

/// Okno programu na večer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramVecera {
    stanice: Vec<StanicaVecera>,
    stanica: usize,
    relacia: usize,
    zona: ZonaProgramu,
}

impl ProgramVecera {
    /// `teraz` – zameraná je práve bežiaca (alebo najbližšia) relácia prvej stanice.
    pub fn nove(stanice: Vec<StanicaVecera>, teraz: i64) -> ProgramVecera {
        let mut p = ProgramVecera { stanice, stanica: 0, relacia: 0, zona: ZonaProgramu::Stanice };
        p.relacia = p.prva_aktualna(teraz);
        p
    }

    pub fn stanica(&self) -> usize {
        self.stanica
    }

    pub fn relacia(&self) -> usize {
        self.relacia
    }

    pub fn zona(&self) -> ZonaProgramu {
        self.zona
    }

    fn relacie(&self) -> &[RelaciaZoznamu] {
        self.stanice.get(self.stanica).map(|s| s.relacie.as_slice()).unwrap_or(&[])
    }

    /// Prvá relácia, ktorá ešte neskončila (bežiaca alebo budúca).
    fn prva_aktualna(&self, teraz: i64) -> usize {
        let r = self.relacie();
        r.iter().position(|x| x.koniec.map_or(x.od >= teraz, |k| k > teraz)).unwrap_or(0)
    }

    pub fn kluc(&mut self, k: Kluc, teraz: i64) -> AkciaProgramu {
        match (self.zona, k) {
            (_, Kluc::Domov) | (ZonaProgramu::Stanice, Kluc::Spat) => AkciaProgramu::Zavriet,
            (ZonaProgramu::Stanice, Kluc::Hore) if self.stanica > 0 => {
                self.stanica -= 1;
                self.relacia = self.prva_aktualna(teraz);
                AkciaProgramu::Prekresli
            }
            (ZonaProgramu::Stanice, Kluc::Dole) if self.stanica + 1 < self.stanice.len() => {
                self.stanica += 1;
                self.relacia = self.prva_aktualna(teraz);
                AkciaProgramu::Prekresli
            }
            (ZonaProgramu::Stanice, Kluc::Vpravo | Kluc::Ok) if !self.relacie().is_empty() => {
                self.zona = ZonaProgramu::Relacie;
                AkciaProgramu::Prekresli
            }
            (ZonaProgramu::Relacie, Kluc::Vlavo | Kluc::Spat) => {
                self.zona = ZonaProgramu::Stanice;
                AkciaProgramu::Prekresli
            }
            (ZonaProgramu::Relacie, Kluc::Hore) if self.relacia > 0 => {
                self.relacia -= 1;
                AkciaProgramu::Prekresli
            }
            (ZonaProgramu::Relacie, Kluc::Dole) if self.relacia + 1 < self.relacie().len() => {
                self.relacia += 1;
                AkciaProgramu::Prekresli
            }
            // pripomienka len pre reláciu, ktorá ešte nezačala
            (ZonaProgramu::Relacie, Kluc::Ok) => match self.relacie().get(self.relacia) {
                Some(r) if r.od > teraz => AkciaProgramu::Pripomienka(Pripomienka {
                    stanica: self.stanice[self.stanica].meno.clone(),
                    nazov: r.nazov.clone(),
                    od: r.od,
                }),
                _ => AkciaProgramu::Nic,
            },
            _ => AkciaProgramu::Nic,
        }
    }

    pub fn riadok_napovedy(&self) -> Vec<(Tlacidlo, &'static str)> {
        match self.zona {
            ZonaProgramu::Stanice => vec![
                (Tlacidlo::HoreDole, "napoveda.vybrat"),
                (Tlacidlo::Ok, "napoveda.otvorit"),
                (Tlacidlo::Spat, "napoveda.zavriet"),
            ],
            ZonaProgramu::Relacie => vec![
                (Tlacidlo::HoreDole, "napoveda.posun"),
                (Tlacidlo::Ok, "napoveda.pripomenut"),
                (Tlacidlo::Spat, "napoveda.spat"),
            ],
        }
    }

    pub fn oblast(st: &StupnicaTv, sirka: f32) -> Obdlznik {
        Obdlznik {
            x: st.okraj_x(),
            y: st.okraj_y(),
            w: sirka - 2.0 * st.okraj_x(),
            h: H - 2.0 * st.okraj_y(),
        }
    }

    /// Celá obrazovka; `posun_s` – posun miestneho času (sekundy), `pripomienky` – záložky pri reláciách.
    #[allow(clippy::too_many_arguments)]
    pub fn kresli(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        st: &StupnicaTv,
        sirka: f32,
        (teraz, posun_s): (i64, i32),
        pripomienky: &Pripomienky,
    ) {
        let (t, j) = (v.tema, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        k.obdlznik(0.0, 0.0, sirka, H, 0.0, t.okolie);
        let o = Self::oblast(st, sirka);
        let zn = o.y + HORE * st.nadpis.velkost;
        let nadpis = texty::text(j, "program.nadpis");
        k.text(nadpis, o.x, zn, st.nadpis, t.text);
        let polozky = self.riadok_napovedy();
        let wn = napoveda::sirka_riadku_pri_nadpise(k, j, st, &polozky);
        let hore = zn - DOLE * st.nadpis.velkost + r(32.0);
        let mut dno = o.y + o.h;
        // nápoveda v riadku nadpisu; keď sa nezmestí celá (najväčšie písmo), dole pod zoznamami
        if k.sirka(nadpis, st.nadpis) + r(48.0) + wn <= o.w {
            let x_nap = o.x + k.sirka(nadpis, st.nadpis) + r(48.0);
            napoveda::kresli_pri_nadpise(k, v, st, x_nap, o.x + o.w, zn, st.nadpis, &polozky);
        } else {
            let p: Vec<orchidea_vzhlad::napoveda::Polozka> = polozky
                .iter()
                .map(|(tl, kl)| orchidea_vzhlad::napoveda::Polozka::nova(*tl, texty::text(j, kl)))
                .collect();
            let z = orchidea_vzhlad::napoveda::zakladna_v_pase(st, dno);
            orchidea_vzhlad::napoveda::kresli(
                k,
                t,
                st,
                o.x,
                o.x + o.w,
                z,
                &p,
                orchidea_vzhlad::napoveda::Zarovnanie::Vpravo,
            );
            dno -= napoveda::vyska_pasu(st) + r(16.0);
        }
        // stanice
        let sw = (o.w * 0.3).min(r(560.0)).max(o.w * 0.24);
        k.obdlznik(o.x, hore, sw, dno - hore, R_VELKE, t.plocha);
        let rh = (HORE - DOLE) * st.text.velkost + r(28.0);
        let vyber = zmiesaj(t.plocha, t.akcent, 70);
        let vid = (((dno - hore) - r(32.0)) / rh).floor().max(1.0) as usize;
        let prvy = (self.stanica + 1).saturating_sub(vid);
        for (i, s) in self.stanice.iter().enumerate().skip(prvy).take(vid) {
            let y = hore + r(16.0) + (i - prvy) as f32 * rh;
            let (x, w, h) = (o.x + r(12.0), sw - r(24.0), rh - r(6.0));
            if i == self.stanica {
                k.obdlznik(x, y, w, h, r(12.0), vyber);
            }
            let meno = prvky_tv::skrat_na(k, &s.meno, w - r(32.0), st.text);
            k.text(&meno, x + r(16.0), zakladna_v_strede(y, h, st.text), st.text, t.text);
            if i == self.stanica && self.zona == ZonaProgramu::Stanice {
                prvky_tv::zameranie(k, t, x, y, w, h, r(12.0));
            }
        }
        // relácie zvolenej stanice
        let px = o.x + sw + r(24.0);
        let pw = o.x + o.w - px;
        k.obdlznik(px, hore, pw, dno - hore, R_VELKE, t.plocha);
        let relacie = self.relacie();
        if relacie.is_empty() {
            let z = hore + r(32.0) + HORE * st.text.velkost;
            k.text(texty::text(j, "program.ziadny"), px + r(32.0), z, st.text, t.text_druhy);
            return;
        }
        let cw = k.sirka("00:00", st.text) + r(32.0);
        let ik = (st.text.velkost * 1.1).round();
        let prvy = (self.relacia + 1).saturating_sub(vid);
        for (i, rel) in relacie.iter().enumerate().skip(prvy).take(vid) {
            let y = hore + r(16.0) + (i - prvy) as f32 * rh;
            let (x, w, h) = (px + r(12.0), pw - r(24.0), rh - r(6.0));
            let zamerana = i == self.relacia && self.zona == ZonaProgramu::Relacie;
            if zamerana {
                k.obdlznik(x, y, w, h, r(12.0), vyber);
            }
            let bezi = rel.od <= teraz && rel.koniec.is_some_and(|kon| kon > teraz);
            let minula = rel.koniec.map_or(rel.od < teraz, |kon| kon <= teraz);
            let farba = if minula { t.text_druhy } else { t.text };
            let z = zakladna_v_strede(y, h, st.text);
            k.text(&cas_miestny(rel.od, posun_s), x + r(16.0), z, st.text, farba);
            // vpravo „teraz“ alebo záložka pripomienky
            let mut xp = x + w - r(16.0);
            if bezi {
                let s = texty::text(j, "program.teraz");
                xp -= k.sirka(s, st.popis);
                // na zvýraznenom riadku text témy (akcent na akcentovej podložke by bol málo čitateľný)
                let f = if zamerana { t.text } else { t.akcent_v_texte };
                k.text(s, xp, zakladna_v_strede(y, h, st.popis), st.popis, f);
                xp -= r(16.0);
            } else if pripomienky.je(&self.stanice[self.stanica].meno, rel.od) {
                xp -= ik;
                k.ikona(Ikona::ZalozkaPlna, xp, y + (h - ik) / 2.0, ik, t.akcent_v_texte);
                xp -= r(16.0);
            }
            let tx = x + r(16.0) + cw;
            let nazov = prvky_tv::skrat_na(k, &rel.nazov, xp - tx, st.text);
            k.text(&nazov, tx, z, st.text, farba);
            if zamerana {
                prvky_tv::zameranie(k, t, x, y, w, h, r(12.0));
            }
        }
    }
}

/// Čas `HH:MM` miestne (`posun_s` od UTC).
pub fn cas_miestny(t: i64, posun_s: i32) -> String {
    let s = (t + i64::from(posun_s)).rem_euclid(86_400);
    orchidea_lokalizacia::cas((s / 3600) as u8, ((s % 3600) / 60) as u8)
}

/// Oblasť oznamu pripomienky (dole v strede, v ploche akcie).
pub fn oblast_oznamu(st: &StupnicaTv, sirka: f32) -> Obdlznik {
    let r = |b: f32| st.rozmer(b);
    let h = r(40.0)
        + (HORE - DOLE) * st.popis.velkost
        + r(8.0)
        + 2.0 * prvky_tv::rozstup_riadkov(st.text)
        + napoveda::vyska_pasu(st)
        + r(24.0);
    let w = r(1000.0).min(sirka - 2.0 * st.okraj_x());
    Obdlznik { x: (sirka - w) / 2.0, y: H - st.akcia_y() - h, w, h }
}

/// Oznam pripomienky: „O minútu začína“, čas, relácia a stanica; OK prepnúť, Späť zavrieť (nepriehľadný).
pub fn kresli_oznam(k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, sirka: f32, p: &Pripomienka, posun_s: i32) {
    let (t, j) = (v.tema, v.jazyk);
    let r = |b: f32| st.rozmer(b);
    let o = oblast_oznamu(st, sirka);
    k.tien(o.x, o.y, o.w, o.h, R_VELKE, 32.0, t.tien.max(6));
    k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, t.plocha_vyssia);
    let p0 = r(40.0);
    let (x0, w) = (o.x + p0, o.w - 2.0 * p0);
    let z = o.y + p0 + HORE * st.popis.velkost;
    k.text(texty::text(j, "program.oznam"), x0, z, st.popis, t.akcent_v_texte);
    let z = z - DOLE * st.popis.velkost + r(8.0) + HORE * st.text.velkost;
    let riadok = format!("{} {}", cas_miestny(p.od, posun_s), p.nazov);
    k.text(&prvky_tv::skrat_na(k, &riadok, w, st.text), x0, z, st.text, t.text);
    let z = z + prvky_tv::rozstup_riadkov(st.text);
    k.text(&prvky_tv::skrat_na(k, &p.stanica, w, st.text), x0, z, st.text, t.text_druhy);
    let polozky: Vec<orchidea_vzhlad::napoveda::Polozka> =
        [(Tlacidlo::Ok, "napoveda.prepnut"), (Tlacidlo::Spat, "napoveda.zavriet")]
            .iter()
            .map(|(tl, kl)| orchidea_vzhlad::napoveda::Polozka::nova(*tl, texty::text(j, kl)))
            .collect();
    let zp = orchidea_vzhlad::napoveda::zakladna_v_pase(st, o.y + o.h - r(24.0));
    orchidea_vzhlad::napoveda::kresli(
        k,
        t,
        st,
        x0,
        x0 + w,
        zp,
        &polozky,
        orchidea_vzhlad::napoveda::Zarovnanie::Vpravo,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(nazov: &str, od: i64, koniec: i64) -> RelaciaZoznamu {
        RelaciaZoznamu { nazov: nazov.into(), od, koniec: Some(koniec) }
    }

    fn vecer() -> Vec<StanicaVecera> {
        let h = |x: i64| x * 3600;
        vec![
            StanicaVecera {
                meno: "Jednotka".into(),
                relacie: vec![
                    rel("Správy", h(18), h(19)),
                    rel("Film", h(19), h(21)),
                    rel("Šport", h(21), h(22)),
                ],
            },
            StanicaVecera { meno: "Dvojka".into(), relacie: Vec::new() },
        ]
    }

    #[test]
    fn c8_klavesy_a_pripomienka() {
        let teraz = 19 * 3600 + 600; // beží Film
        let mut p = ProgramVecera::nove(vecer(), teraz);
        assert_eq!(p.relacia(), 1, "zameraná bežiaca relácia");
        assert_eq!(p.kluc(Kluc::Ok, teraz), AkciaProgramu::Prekresli);
        assert_eq!(p.zona(), ZonaProgramu::Relacie);
        assert_eq!(p.kluc(Kluc::Ok, teraz), AkciaProgramu::Nic, "bežiaca relácia – bez pripomienky");
        assert_eq!(p.kluc(Kluc::Dole, teraz), AkciaProgramu::Prekresli);
        assert_eq!(
            p.kluc(Kluc::Ok, teraz),
            AkciaProgramu::Pripomienka(Pripomienka {
                stanica: "Jednotka".into(),
                nazov: "Šport".into(),
                od: 21 * 3600
            })
        );
        assert_eq!(p.kluc(Kluc::Dole, teraz), AkciaProgramu::Nic, "na konci");
        assert_eq!(p.kluc(Kluc::Spat, teraz), AkciaProgramu::Prekresli);
        assert_eq!(p.kluc(Kluc::Dole, teraz), AkciaProgramu::Prekresli);
        assert_eq!(p.kluc(Kluc::Ok, teraz), AkciaProgramu::Nic, "stanica bez programu – do relácií nie");
        assert_eq!(p.kluc(Kluc::Spat, teraz), AkciaProgramu::Zavriet);
    }

    #[test]
    fn c8_pripomienky_budenie_a_krok() {
        let mut z = Pripomienky::default();
        let a = Pripomienka { stanica: "Jednotka".into(), nazov: "Šport".into(), od: 21 * 3600 };
        let b = Pripomienka { stanica: "Dvojka".into(), nazov: "Koncert".into(), od: 20 * 3600 };
        assert!(z.prepni(a.clone()) && z.prepni(b.clone()));
        assert_eq!(z.dalsie_zobudenie(), Some(20 * 3600 - PRIPOMENUT_S));
        assert!(z.krok(20 * 3600 - 120).is_empty());
        assert_eq!(z.krok(20 * 3600 - 30), vec![b]);
        assert!(!z.prepni(a.clone()), "druhé OK vypne");
        assert_eq!(z.pocet(), 0);
        z.prepni(a.clone());
        assert!(z.krok(21 * 3600 + NESKORO_S + 1).is_empty(), "príliš neskoro – zahodí sa");
        assert_eq!(z.pocet(), 0);
        for i in 0..NAJVIAC_PRIPOMIENOK as i64 + 3 {
            z.prepni(Pripomienka { stanica: "X".into(), nazov: "Y".into(), od: i });
        }
        assert_eq!(z.pocet(), NAJVIAC_PRIPOMIENOK);
    }

    #[test]
    fn c8_cas_miestny() {
        assert_eq!(cas_miestny(18 * 3600, 3600), "19:00");
        assert_eq!(cas_miestny(23 * 3600 + 30 * 60, 3600), "00:30");
        assert_eq!(cas_miestny(0, -3600), "23:00");
    }
}
