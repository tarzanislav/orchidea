//! **Archív stanice IPTV** (H469, A – aplikácia ORCHIDEA IPTV pre Windows; krabička ho zatiaľ neotvára): hore meno
//! stanice a dĺžka archívu, pod ním **dni ako záložky** (Dnes, Včera, ut 22. 12. …) a **zoznam relácií dňa** z programu
//! EPG – čas, názov a stav (práve beží, ešte nebolo, mimo archívu, v rade). OK na dostupnej relácii =
//! [`PrikazArchivu::Stiahni`] (hostiteľ zostaví plán archívu – `lyra_stiahnutie::plan_archivu`).
//!
//! Rozloženie a ovládanie ako sezóny a diely v detaile seriálu ([`super::detail`]): ◀ ▶ deň, ▼ do zoznamu, ▲ na
//! prvej relácii späť na dni, Page Up / Down a Home / End o stranu a na kraj. **Chladné:** bez časovača, stav relácií
//! (čo už je v archíve) dodá hostiteľ pri otvorení a po zmene.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const H: f32 = 1080.0;

/// Stav relácie v archíve (určí hostiteľ podľa času, dĺžky archívu a radu sťahovaní).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavRelacieArchivu {
    /// skončená a v archíve – dá sa stiahnuť
    Dostupna,
    /// práve beží (stiahnuť sa dá až po konci)
    Bezi,
    /// ešte nezačala
    Buduca,
    /// staršia než archív stanice
    MimoArchivu,
    /// už je v rade sťahovaní alebo stiahnutá
    VRade,
}

/// Relácia dňa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelaciaArchivu {
    pub nazov: String,
    /// začiatok a koniec (s od 1970, UTC)
    pub od: i64,
    pub koniec: Option<i64>,
    pub stav: StavRelacieArchivu,
}

/// Deň archívu: číslo dňa (dni od 1970 v miestnom čase) a relácie, ktoré v ňom začínajú.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DenArchivu {
    pub den: i64,
    pub relacie: Vec<RelaciaArchivu>,
}

/// Údaje obrazovky od hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UdajeArchivu {
    pub stanica: String,
    /// dĺžka archívu stanice v dňoch
    pub archiv_dni: u32,
    /// dni od najnovšieho (dnes) po najstarší
    pub dni: Vec<DenArchivu>,
    /// dnešný deň (dni od 1970, miestne) – pre texty Dnes, Včera
    pub dnes: i64,
    /// posun miestneho času v sekundách (časy relácií)
    pub posun_s: i32,
    /// program sa ešte načítava
    pub nacitava: bool,
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazArchivu {
    /// stiahnuť reláciu (index dňa, index relácie v dni)
    Stiahni(usize, usize),
    Zavriet,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaArchivu {
    pub prikaz: Option<PrikazArchivu>,
    pub prekresli: Option<Obdlznik>,
}

/// Časť so zameraním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonaArchivu {
    Dni,
    Relacie,
}

/// Archív stanice.
#[derive(Debug, Clone)]
pub struct ArchivStanice {
    stupnica: StupnicaTv,
    u: UdajeArchivu,
    zona: ZonaArchivu,
    den_i: usize,
    rel_i: usize,
    prva: usize,
}

/// Dátum (rok, mesiac, deň) z čísla dňa od 1. 1. 1970 – po rokoch a mesiacoch (kalendár z `orchidea-lokalizacia`).
fn datum_z_dni(den: i64) -> (i32, u8, u8) {
    let (mut rok, mut zvysok) = (1970i32, den.max(0));
    loop {
        let dni_roka = if orchidea_lokalizacia::datum::je_priestupny(rok) { 366 } else { 365 };
        if zvysok < dni_roka {
            break;
        }
        zvysok -= dni_roka;
        rok += 1;
    }
    let mut mesiac = 1u8;
    loop {
        let d = i64::from(orchidea_lokalizacia::datum::dni_v_mesiaci(rok, mesiac));
        if zvysok < d || mesiac == 12 {
            break;
        }
        zvysok -= d;
        mesiac += 1;
    }
    (rok, mesiac, zvysok as u8 + 1)
}

/// Čas `hh:mm` v miestnom čase.
fn hodiny(t: i64, posun_s: i32) -> String {
    let s = (t + i64::from(posun_s)).rem_euclid(86_400);
    format!("{:02}:{:02}", s / 3600, s / 60 % 60)
}

impl ArchivStanice {
    /// Nová obrazovka: dnešný deň, zameraná posledná dostupná relácia (najnovšia, ktorá sa dá stiahnuť).
    pub fn nova(st: StupnicaTv, u: UdajeArchivu) -> ArchivStanice {
        let mut a =
            ArchivStanice { stupnica: st, u, zona: ZonaArchivu::Relacie, den_i: 0, rel_i: 0, prva: 0 };
        a.zamer_poslednu_dostupnu();
        a
    }

    fn zamer_poslednu_dostupnu(&mut self) {
        let rel = self.relacie();
        let prazdny = rel.is_empty();
        self.rel_i = rel.iter().rposition(|r| r.stav == StavRelacieArchivu::Dostupna).unwrap_or(0);
        if prazdny {
            self.zona = ZonaArchivu::Dni;
        }
        self.posun();
    }

    /// Nové údaje (program prišiel, zmena stavu) – deň a relácia ostanú, ak ešte sú.
    pub fn vymen_udaje(&mut self, u: UdajeArchivu) {
        let nacitaval = self.u.nacitava;
        let den = self.u.dni.get(self.den_i).map(|d| d.den);
        self.u = u;
        self.den_i = den.and_then(|d| self.u.dni.iter().position(|x| x.den == d)).unwrap_or(0);
        if nacitaval {
            self.zona = ZonaArchivu::Relacie;
            self.zamer_poslednu_dostupnu();
        } else {
            self.rel_i = self.rel_i.min(self.relacie().len().saturating_sub(1));
            self.posun();
        }
    }

    /// Zmena stavu jednej relácie (napr. pridaná do radu).
    pub fn nastav_stav(&mut self, den: usize, relacia: usize, stav: StavRelacieArchivu) -> Option<Obdlznik> {
        let r = self.u.dni.get_mut(den)?.relacie.get_mut(relacia)?;
        r.stav = stav;
        Some(self.oblast_zoznamu())
    }

    pub fn udaje(&self) -> &UdajeArchivu {
        &self.u
    }

    /// Zameraná časť, deň a relácia.
    pub fn zameranie(&self) -> (ZonaArchivu, usize, usize) {
        (self.zona, self.den_i, self.rel_i)
    }

    fn relacie(&self) -> &[RelaciaArchivu] {
        self.u.dni.get(self.den_i).map_or(&[], |d| d.relacie.as_slice())
    }

    fn w(&self) -> f32 {
        self.stupnica.sirka_plochy
    }

    fn riadok(&self) -> f32 {
        self.stupnica.text.velkost * (HORE - DOLE) + self.stupnica.rozmer(24.0)
    }

    fn dni_obdlznik(&self) -> Obdlznik {
        let st = &self.stupnica;
        let y =
            st.okraj_y() + (HORE - DOLE) * st.nadpis.velkost + st.rozmer(12.0) + rozstup_riadkov(st.popis);
        let h = st.text.velkost * (1.0 - 2.0 * DOLE) + st.rozmer(20.0);
        Obdlznik::novy(st.okraj_x(), y + st.rozmer(24.0), self.w() - 2.0 * st.okraj_x(), h)
    }

    fn zoznam_y(&self) -> f32 {
        let d = self.dni_obdlznik();
        d.y + d.h + self.stupnica.rozmer(28.0)
    }

    fn na_obrazovke(&self) -> usize {
        (((H - self.stupnica.okraj_y() - self.zoznam_y()) / self.riadok()).floor() as usize).max(1)
    }

    fn oblast_zoznamu(&self) -> Obdlznik {
        let y = self.dni_obdlznik().y - 24.0;
        Obdlznik::novy(0.0, y, self.w(), H - y)
    }

    fn posun(&mut self) {
        let n = self.na_obrazovke();
        if self.rel_i < self.prva {
            self.prva = self.rel_i;
        } else if self.rel_i >= self.prva + n {
            self.prva = self.rel_i + 1 - n;
        }
    }

    fn odozva(&self) -> OdozvaArchivu {
        OdozvaArchivu { prikaz: None, prekresli: Some(self.oblast_zoznamu()) }
    }

    fn vyber_den(&mut self, i: usize) -> OdozvaArchivu {
        self.den_i = i;
        self.rel_i = 0;
        self.prva = 0;
        self.odozva()
    }

    /// Odozva na kláves.
    pub fn kluc(&mut self, k: Kluc) -> OdozvaArchivu {
        let nic = OdozvaArchivu::default();
        let n = self.relacie().len();
        match (self.zona, k) {
            (_, Kluc::Spat) => OdozvaArchivu { prikaz: Some(PrikazArchivu::Zavriet), prekresli: None },
            (ZonaArchivu::Dni, Kluc::Vlavo) if self.den_i > 0 => self.vyber_den(self.den_i - 1),
            (ZonaArchivu::Dni, Kluc::Vpravo) if self.den_i + 1 < self.u.dni.len() => {
                self.vyber_den(self.den_i + 1)
            }
            (ZonaArchivu::Dni, Kluc::Dole | Kluc::Ok) if n > 0 => {
                self.zona = ZonaArchivu::Relacie;
                self.odozva()
            }
            (ZonaArchivu::Relacie, Kluc::Hore) if self.rel_i == 0 => {
                self.zona = ZonaArchivu::Dni;
                self.odozva()
            }
            (ZonaArchivu::Relacie, Kluc::Hore) => {
                self.rel_i -= 1;
                self.posun();
                self.odozva()
            }
            (ZonaArchivu::Relacie, Kluc::Dole) if self.rel_i + 1 < n => {
                self.rel_i += 1;
                self.posun();
                self.odozva()
            }
            // ◀ ▶ v zozname – predošlý a ďalší deň (zameranie ostane v zozname)
            (ZonaArchivu::Relacie, Kluc::Vlavo) if self.den_i > 0 => {
                let o = self.vyber_den(self.den_i - 1);
                self.zona = if self.relacie().is_empty() { ZonaArchivu::Dni } else { ZonaArchivu::Relacie };
                o
            }
            (ZonaArchivu::Relacie, Kluc::Vpravo) if self.den_i + 1 < self.u.dni.len() => {
                let o = self.vyber_den(self.den_i + 1);
                self.zona = if self.relacie().is_empty() { ZonaArchivu::Dni } else { ZonaArchivu::Relacie };
                o
            }
            (ZonaArchivu::Relacie, k) if crate::zoznam::je_presun(k) => {
                match crate::zoznam::presun(k, self.rel_i, n, self.na_obrazovke()) {
                    Some(i) if i != self.rel_i => {
                        self.rel_i = i;
                        self.posun();
                        self.odozva()
                    }
                    _ => nic,
                }
            }
            (ZonaArchivu::Relacie, Kluc::Ok) => match self.relacie().get(self.rel_i) {
                Some(r) if r.stav == StavRelacieArchivu::Dostupna => OdozvaArchivu {
                    prikaz: Some(PrikazArchivu::Stiahni(self.den_i, self.rel_i)),
                    prekresli: None,
                },
                _ => nic,
            },
            _ => nic,
        }
    }

    fn meno_dna(&self, j: Jazyk, den: i64) -> String {
        match self.u.dnes - den {
            0 => texty::text(j, "stiahnutie.archiv.dnes").to_string(),
            1 => texty::text(j, "stiahnutie.archiv.vcera").to_string(),
            _ => {
                let (r, m, d) = datum_z_dni(den);
                let dvt = orchidea_lokalizacia::datum::den_v_tyzdni(r, m, d);
                format!("{} {d}. {m}.", texty::den_kratko(j, dvt))
            }
        }
    }

    fn text_stavu(j: Jazyk, s: StavRelacieArchivu) -> Option<&'static str> {
        Some(texty::text(
            j,
            match s {
                StavRelacieArchivu::Dostupna => return None,
                StavRelacieArchivu::Bezi => "stiahnutie.archiv.bezi",
                StavRelacieArchivu::Buduca => "stiahnutie.archiv.buduca",
                StavRelacieArchivu::MimoArchivu => "stiahnutie.archiv.mimo",
                StavRelacieArchivu::VRade => "stiahnutie.archiv.v_rade",
            },
        ))
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let w = self.w();
        let mut k = Kreslic::novy(w, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let x = st.okraj_x();
        let sirka = w - 2.0 * x;
        let mut y = st.okraj_y() + HORE * st.nadpis.velkost;
        k.text(&skrat(&k, &self.u.stanica, sirka, st.nadpis), x, y, st.nadpis, t.text);
        y += -DOLE * st.nadpis.velkost + r(12.0) + HORE * st.popis.velkost;
        let pod = texty::text_s(j, "stiahnutie.archiv.podnadpis", &[("dni", &self.u.archiv_dni.to_string())]);
        k.text(&skrat(&k, &pod, sirka, st.popis), x, y, st.popis, t.text_druhy);
        // dni ako záložky (posúvajú sa, aby zamerané bolo vidno)
        let so = self.dni_obdlznik();
        let mena: Vec<String> = self.u.dni.iter().map(|d| self.meno_dna(j, d.den)).collect();
        let sirky: Vec<f32> = mena.iter().map(|m| k.sirka(m, st.text) + 2.0 * r(24.0)).collect();
        let mut od = 0;
        while od < self.den_i {
            let spolu: f32 = sirky[od..=self.den_i].iter().map(|s| s + r(12.0)).sum();
            if spolu <= so.w {
                break;
            }
            od += 1;
        }
        let mut dx = so.x;
        for i in od..mena.len() {
            let dw = sirky[i];
            if dx + dw > so.x + so.w {
                break;
            }
            let zamerany = self.zona == ZonaArchivu::Dni && i == self.den_i;
            if zamerany {
                k.obdlznik(dx, so.y, dw, so.h, r(12.0), zmiesaj(t.plocha_vyssia, t.akcent, 70));
            }
            k.text_v_strede(&mena[i], dx, dw, zakladna_v_strede(so.y, so.h, st.text), st.text, t.text);
            if i == self.den_i {
                let tw = k.sirka(&mena[i], st.text);
                k.obdlznik(dx + (dw - tw) / 2.0, so.y + so.h - r(8.0), tw, r(4.0), r(2.0), t.akcent);
            }
            if zamerany {
                prvky_tv::zameranie(&mut k, t, dx, so.y, dw, so.h, r(12.0));
            }
            dx += dw + r(12.0);
        }
        // relácie dňa
        let y0 = self.zoznam_y();
        let rel = self.relacie();
        if self.u.nacitava || rel.is_empty() {
            let kl =
                if self.u.nacitava { "stiahnutie.archiv.nacitavam" } else { "stiahnutie.archiv.prazdny" };
            k.text(texty::text(j, kl), so.x, y0 + HORE * st.text.velkost, st.text, t.text_druhy);
            return k;
        }
        let n = self.na_obrazovke();
        let pw = r(prvky_tv::SIRKA_POSUVNIKA);
        let sw = so.w - pw - r(16.0);
        let rh = self.riadok();
        prvky_tv::posuvnik(
            &mut k,
            t,
            so.x + so.w - pw,
            y0,
            pw,
            n as f32 * rh - r(6.0),
            self.prva as f32,
            n as f32,
            rel.len() as f32,
        );
        let sirka_casu = k.sirka("00:00–00:00", st.text) + r(32.0);
        for (riadok, (i, rl)) in rel.iter().enumerate().skip(self.prva).take(n).enumerate() {
            let ry = y0 + riadok as f32 * rh;
            let h = rh - r(6.0);
            let zamerana = self.zona == ZonaArchivu::Relacie && i == self.rel_i;
            let fill = if zamerana { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha };
            k.obdlznik(so.x, ry, sw, h, r(12.0), fill);
            let z = zakladna_v_strede(ry, h, st.text);
            let dostupna = rl.stav == StavRelacieArchivu::Dostupna;
            let farba = if dostupna || zamerana { t.text } else { t.text_druhy };
            let cas = match rl.koniec {
                Some(kn) => format!("{}–{}", hodiny(rl.od, self.u.posun_s), hodiny(kn, self.u.posun_s)),
                None => hodiny(rl.od, self.u.posun_s),
            };
            k.text(&cas, so.x + r(24.0), z, st.text, t.text_druhy);
            let mut koniec = so.x + sw - r(24.0);
            if let Some(s) = Self::text_stavu(j, rl.stav) {
                k.text_vpravo(s, koniec, z, st.popis, t.text_druhy);
                koniec -= k.sirka(s, st.popis) + r(24.0);
            } else if zamerana {
                // nápoveda na zameranej dostupnej relácii: OK stiahne
                let s = texty::text(j, "stiahnutie.archiv.ok_stiahnut");
                k.text_vpravo(s, koniec, z, st.popis, t.text);
                koniec -= k.sirka(s, st.popis) + r(24.0);
            }
            let nx = so.x + r(24.0) + sirka_casu;
            k.text(&skrat(&k, &rl.nazov, (koniec - nx).max(0.0), st.text), nx, z, st.text, farba);
            if zamerana {
                prvky_tv::zameranie(&mut k, t, so.x, ry, sw, h, r(12.0));
            }
        }
        k
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn udaje() -> UdajeArchivu {
        let rel =
            |n: &str, od: i64, stav| RelaciaArchivu { nazov: n.into(), od, koniec: Some(od + 3600), stav };
        let dnes = 20_000;
        UdajeArchivu {
            stanica: "Skúšobná stanica".into(),
            archiv_dni: 3,
            dni: vec![
                DenArchivu {
                    den: dnes,
                    relacie: vec![
                        rel("Ranná", dnes * 86_400 + 8 * 3600, StavRelacieArchivu::Dostupna),
                        rel("Obedná", dnes * 86_400 + 12 * 3600, StavRelacieArchivu::Bezi),
                        rel("Večerná", dnes * 86_400 + 20 * 3600, StavRelacieArchivu::Buduca),
                    ],
                },
                DenArchivu {
                    den: dnes - 1,
                    relacie: vec![rel("Včerajšia", (dnes - 1) * 86_400, StavRelacieArchivu::Dostupna)],
                },
                DenArchivu { den: dnes - 2, relacie: Vec::new() },
            ],
            dnes,
            posun_s: 3600,
            nacitava: false,
        }
    }

    #[test]
    fn pohyb_a_stiahnutie() {
        let mut a = ArchivStanice::nova(StupnicaTv::REFERENCNA, udaje());
        // zameraná posledná dostupná relácia dneška
        assert_eq!(a.zameranie(), (ZonaArchivu::Relacie, 0, 0));
        assert_eq!(a.kluc(Kluc::Ok).prikaz, Some(PrikazArchivu::Stiahni(0, 0)));
        // bežiaca relácia sa stiahnuť nedá
        a.kluc(Kluc::Dole);
        assert_eq!(a.kluc(Kluc::Ok).prikaz, None);
        // ▶ = včera, OK stiahne
        a.kluc(Kluc::Vpravo);
        assert_eq!(a.zameranie(), (ZonaArchivu::Relacie, 1, 0));
        assert_eq!(a.kluc(Kluc::Ok).prikaz, Some(PrikazArchivu::Stiahni(1, 0)));
        // prázdny deň – zameranie na dňoch
        a.kluc(Kluc::Vpravo);
        assert_eq!(a.zameranie().0, ZonaArchivu::Dni);
        assert_eq!(a.kluc(Kluc::Spat).prikaz, Some(PrikazArchivu::Zavriet));
        a.nastav_stav(1, 0, StavRelacieArchivu::VRade).unwrap();
        assert_eq!(a.udaje().dni[1].relacie[0].stav, StavRelacieArchivu::VRade);
        assert_eq!(hodiny(20_000 * 86_400 + 8 * 3600, 3600), "09:00");
        assert_eq!(datum_z_dni(0), (1970, 1, 1));
        assert_eq!(datum_z_dni(20_000), (2024, 10, 4));
        assert_eq!(datum_z_dni(20_819), (2027, 1, 1));
    }

    #[test]
    fn kreslenie() {
        let v = Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: PozadieDomova::Farebne,
            jazyk: Jazyk::Sk,
        };
        let a = ArchivStanice::nova(StupnicaTv::REFERENCNA, udaje());
        let k = a.kresli(&v, 0.5);
        assert_eq!((k.p.sirka, k.p.vyska), (960, 540));
        assert_eq!(a.meno_dna(Jazyk::Sk, 20_000), "Dnes");
        assert_eq!(a.meno_dna(Jazyk::Sk, 19_999), "Včera");
        // 20 000 dní od 1970 = 4. 10. 2024 (piatok)
        assert_eq!(a.meno_dna(Jazyk::Sk, 19_998), "st 2. 10.");
    }
}
