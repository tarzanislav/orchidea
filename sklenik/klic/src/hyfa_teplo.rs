//! **H317 – tepelná rezerva Hýfy a odomykanie zdrojov so štítom.**
//!
//! Hýfa z modelu tepla odhadne **tepelnú rezervu** (koľko °C chýba ustálenej teplote do cieľa profilu) a keď je
//! chladenie **zjavne lepšie** (chladič, chladiaca podložka – zmeraný pokles ustálenej teploty pri rovnakej záťaži),
//! povolí **postupne, vždy o jeden stupeň** zdroje, ktoré dnes šetríme kvôli teplu. Pri zhoršení sa **okamžite**
//! vráti na základ (stupeň 0).
//!
//! **Model tepla** (H133, H299a): doska ako jeden uzol RC – T(t) = T∞ + (T₀ − T∞)·e^(−t/τ), τ ≈ 840 s, tepelný odpor
//! ≈ 15,5 °C/W. **Kalmanov filter** s dvoma stavmi (teplota čipu T, ustálená teplota T∞ pri terajšej záťaži) – návrh
//! E z H299a (na denníkoch 02 chyba predpovede o 10 min 2,84 → 1,59 °C). Okolie (izba) berie z odhadu okolia
//! (`orchidea_teplo::okolie`, R123–R125) alebo z teplomera (`izba=`); bez neho rátá s 22 °C.
//!
//! **Štít** (shield – Alshiekh a kol., AAAI 2018, H299a kap. 4.2): pevné pravidlá, ktoré Hýfa nesmie obísť –
//! - odomyká sa len pri **lepšom chladení** (2 ustálené merania po sebe aspoň o [`ZLEPSENIE_C`] nižšie ako základ
//!   pri rovnakej záťaži), len o **jeden stupeň**, až po [`POZOROVANIE_S`] na predošlom stupni a len keď rezerva
//!   pokryje odhadnutú cenu stupňa (prepočítanú lepším chladením) + [`ISTOTA_C`];
//! - späť na stupeň 0 **hneď**: núdza strážcu, teplota na cieli, rezerva pod [`ISTOTA_DOLE_C`], chladenie už nie je
//!   lepšie, alebo ohrev po odomknutí väčší, ako model čakal (+[`NAVYSE_C`]);
//! - **najprv len v tieni** – zapisuje, čo by urobila (`vysledok=tien`); gombíky KLÍČA sa menia až s prepínačom
//!   `hyfa_odomykanie=ano` v SKLENIK.TXT (predvolene nie). Každá zmena je riadok `HYFA rozhodnutie …` a je vratná
//!   (stupeň 0 = dnešné správanie).
//!
//! Poradie stupňov je podľa **ceny v teple** (najlacnejší prvý) – [`ZDROJE`]. Ceny sú odhad [H] okrem gigabitu
//! na 02 (nočný pokus 17. 12.: ≥ +9 °C bez EEE [F]).

use std::collections::{BTreeMap, VecDeque};

/// Časová konštanta dosky TV krabičky (s) – H133.
pub const TAU_S: f64 = 840.0;
/// Okolie, keď ho nepoznáme (°C).
pub const OKOLIE_PREDVOLENE: f64 = 22.0;
/// Pokles ustálenej teploty pri rovnakej záťaži, od ktorého je chladenie „zjavne lepšie“ (°C). Denný chod izby
/// je ~3 °C (H299a 2.3) – bez známeho okolia sa žiada viac ([`ZLEPSENIE_BEZ_OKOLIA_C`]).
pub const ZLEPSENIE_C: f64 = 3.0;
pub const ZLEPSENIE_BEZ_OKOLIA_C: f64 = 4.5;
/// Koľko ustálených meraní po sebe musí byť lepších.
pub const LEPSICH_PO_SEBE: u32 = 2;
/// Najkratší čas na stupni pred ďalším (s) – ~2 τ.
pub const POZOROVANIE_S: f64 = 1800.0;
/// Rezerva navyše nad cenu stupňa (°C).
pub const ISTOTA_C: f64 = 3.0;
/// Rezerva, pod ktorou sa hneď zamyká (°C).
pub const ISTOTA_DOLE_C: f64 = 1.0;
/// O koľko smie ustálená teplota po odomknutí prekročiť očakávanie (°C).
pub const NAVYSE_C: f64 = 2.0;
/// Rozhodnutie raz za toľko sekúnd.
const ROZHODNUTIE_S: f64 = 60.0;
/// Riadok `HYFA rezerva` raz za toľko sekúnd.
const STAV_S: f64 = 600.0;
/// Hodnotenie presnosti predpovedí raz za toľko sekúnd.
const HODNOTENIE_S: f64 = 3600.0;
/// Ustálené meranie: záťaž bez zmeny aspoň toľko (s) – 2 τ.
const USTALENE_PO_S: f64 = 2.0 * TAU_S;

/// Záťaž krabičky – ustálené teploty sa porovnávajú len pri rovnakej.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Zataz {
    /// obraz vypnutý (pokoj, najstálejšia záťaž)
    Vypnuty,
    /// Domov alebo šetrič na obrazovke
    Pokoj,
    Film,
}

impl Zataz {
    pub fn slovo(self) -> &'static str {
        match self {
            Zataz::Vypnuty => "vypnuty",
            Zataz::Pokoj => "pokoj",
            Zataz::Film => "film",
        }
    }
}

/// Zdroj, ktorý Hýfa smie odomknúť.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zdroj {
    /// rýchlejšie plagáty (viac súbežných sťahovaní a dekódovaní v Domove)
    Plagaty,
    /// 4 jadrá pri filme (dnes 2 – `JADIER_PRI_FILME`)
    Jadra4,
    /// strop procesora 1908 MHz (dnes 1608 MHz – H281)
    Takt1908,
    /// gigabit (dnes 100 Mb/s mimo veľkých prenosov)
    Gigabit,
}

/// Stupne v poradí ceny: (zdroj, cena v °C pri základnom chladení).
pub const ZDROJE: [(Zdroj, f64); 4] =
    [(Zdroj::Plagaty, 0.5), (Zdroj::Jadra4, 1.0), (Zdroj::Takt1908, 2.0), (Zdroj::Gigabit, 9.0)];

impl Zdroj {
    pub fn meno(self) -> &'static str {
        match self {
            Zdroj::Plagaty => "plagaty_rychlejsie",
            Zdroj::Jadra4 => "jadra_4",
            Zdroj::Takt1908 => "takt_1908",
            Zdroj::Gigabit => "gigabit",
        }
    }
}

/// Čo je odomknuté (pre gombíky KLÍČA). Všetko `false` = dnešné správanie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Povolene {
    pub plagaty: bool,
    pub jadra4: bool,
    pub takt1908: bool,
    pub gigabit: bool,
}

// ------------------------------------------------------------------ Kalmanov filter

/// Kalmanov filter so stavom (T, T∞): T' = a·T + (1 − a)·T∞, a = e^(−dt/τ); T∞ sa mení náhodnou prechádzkou.
#[derive(Debug, Clone)]
pub struct Kalman {
    pub t: f64,
    pub t_inf: f64,
    p: [[f64; 2]; 2],
    tau: f64,
}

/// Šum procesu T (°C²/s) – rýchly čip nad doskou, skoky snímača.
const Q_T: f64 = 0.002;
/// Šum procesu T∞ (°C²/s) – pomalé zmeny záťaže a okolia.
const Q_INF: f64 = 0.0002;
/// Rozptyl merania (°C²).
const R_MERANIA: f64 = 0.25;

impl Kalman {
    pub fn novy(t0: f64, tau: f64) -> Kalman {
        Kalman { t: t0, t_inf: t0, p: [[R_MERANIA, 0.0], [0.0, 100.0]], tau }
    }

    pub fn predikuj(&mut self, dt: f64) {
        if dt <= 0.0 {
            return;
        }
        let a = (-dt / self.tau).exp();
        let b = 1.0 - a;
        self.t = a * self.t + b * self.t_inf;
        let [[p00, p01], [p10, p11]] = self.p;
        // P = F P Fᵀ + Q, F = [[a, b], [0, 1]]
        let n00 = a * a * p00 + a * b * (p01 + p10) + b * b * p11 + Q_T * dt;
        let n01 = a * p01 + b * p11;
        let n10 = a * p10 + b * p11;
        let n11 = p11 + Q_INF * dt;
        self.p = [[n00, n01], [n10, n11]];
    }

    pub fn oprav(&mut self, z: f64) {
        let [[p00, p01], [p10, p11]] = self.p;
        let s = p00 + R_MERANIA;
        let (k0, k1) = (p00 / s, p10 / s);
        let y = z - self.t;
        self.t += k0 * y;
        self.t_inf += k1 * y;
        self.p = [[(1.0 - k0) * p00, (1.0 - k0) * p01], [p10 - k1 * p00, p11 - k1 * p01]];
    }

    /// Zmena záťaže: ustálená teplota je zrazu neistá; `prior` = odhad novej ustálenej teploty, ak ho máme.
    pub fn zmena_zataze(&mut self, prior: Option<f64>) {
        if let Some(u) = prior {
            self.t_inf = u;
            self.p[1][1] = 16.0;
        } else {
            self.p[1][1] += 25.0;
        }
        self.p[0][1] = 0.0;
        self.p[1][0] = 0.0;
    }

    /// Predpoveď teploty o `za_s` sekúnd.
    pub fn predpoved(&self, za_s: f64) -> f64 {
        self.t_inf + (self.t - self.t_inf) * (-za_s / self.tau).exp()
    }

    /// Smerodajná odchýlka ustálenej teploty (°C).
    pub fn neistota(&self) -> f64 {
        self.p[1][1].max(0.0).sqrt()
    }
}

// ------------------------------------------------------------------ tepelná rezerva a štít

/// Základ chladenia pre jednu záťaž: nárast ustálenej teploty nad okolie.
#[derive(Debug, Clone, Copy)]
struct Zaklad {
    narast: f64,
    vzoriek: u32,
}

/// Nastavenie odomykania (SKLENIK.TXT `hyfa_odomykanie=`) a profil tepla krabičky.
#[derive(Debug, Clone, Copy)]
pub struct NastavenieOdomykania {
    /// `hyfa_odomykanie=ano` – riadi gombíky; inak len tieň
    pub riadi: bool,
    /// cieľ profilu (°C) – dlhodobá teplota pri plnej práci (TV krabička 55 °C)
    pub ciel: f64,
}

/// Vstup jedného kroku.
#[derive(Debug, Clone, Copy)]
pub struct VstupTepla {
    pub teplota: Option<f64>,
    pub zataz: Zataz,
    pub okolie: Option<f64>,
    /// núdza strážcu tepla (strop − 3 °C)
    pub nudza: bool,
}

/// Tepelná rezerva a odomykanie zdrojov (stav medzi krokmi KLÍČA).
#[derive(Debug, Clone, Default)]
pub struct TepelnaRezerva {
    kalman: Option<Kalman>,
    zataz: Option<Zataz>,
    od_zmeny_s: f64,
    teraz_s: f64,
    posledne_rozhodnutie_s: f64,
    posledny_stav_s: Option<f64>,
    posledne_hodnotenie_s: Option<f64>,
    /// posledné ustálené meranie pre záťaž (čas)
    ustalene_s: BTreeMap<Zataz, f64>,
    zaklad: BTreeMap<Zataz, Zaklad>,
    lepsich: u32,
    lepsie: bool,
    /// pomer nárastu nad okolie: terajšie chladenie / základ (1 = základ, 0,6 = o 40 % lepšie)
    pomer: f64,
    stupen: usize,
    od_stupna_s: f64,
    /// ustálená teplota, ktorú model čaká po poslednom odomknutí
    ocakavana: Option<f64>,
    /// predpovede o 10 min: (čas overenia, predpoveď, záťaž)
    predpovede: VecDeque<(f64, f64, Zataz)>,
    chyby: Vec<f64>,
}

fn c1(x: f64) -> String {
    format!("{x:.1}")
}

impl TepelnaRezerva {
    pub fn nova() -> TepelnaRezerva {
        TepelnaRezerva { pomer: 1.0, ..TepelnaRezerva::default() }
    }

    /// Terajší stupeň (0 = základ).
    pub fn stupen(&self) -> usize {
        self.stupen
    }

    /// Je chladenie zjavne lepšie ako základ?
    #[cfg(test)]
    pub fn chladenie_lepsie(&self) -> bool {
        self.lepsie
    }

    /// Základ chladenia do súboru na karte (prežije reštart – aktualizácie R264 reštartujú často):
    /// `vypnuty=28.0:3 pokoj=31.2:2` (nárast nad okolie : počet meraní).
    pub fn zaklad_do_textu(&self) -> String {
        self.zaklad
            .iter()
            .map(|(z, x)| format!("{}={:.2}:{}", z.slovo(), x.narast, x.vzoriek))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Základ chladenia zo súboru na karte (neplatné časti sa vynechajú; existujúci základ sa neprepíše).
    pub fn nacitaj_zaklad(&mut self, t: &str) -> usize {
        let mut n = 0;
        for p in t.split_whitespace() {
            let Some((z, h)) = p.split_once('=') else { continue };
            let zataz = match z {
                "vypnuty" => Zataz::Vypnuty,
                "pokoj" => Zataz::Pokoj,
                "film" => Zataz::Film,
                _ => continue,
            };
            let Some((a, b)) = h.split_once(':') else { continue };
            if let (Ok(narast), Ok(vzoriek)) = (a.parse::<f64>(), b.parse::<u32>())
                && (0.5..80.0).contains(&narast)
                && !self.zaklad.contains_key(&zataz)
            {
                self.zaklad.insert(zataz, Zaklad { narast, vzoriek: vzoriek.clamp(1, 10) });
                n += 1;
            }
        }
        n
    }

    /// Tepelná rezerva (°C): cieľ − max(ustálená, predpoveď o 10 min).
    pub fn rezerva(&self, ciel: f64) -> Option<f64> {
        self.kalman.as_ref().map(|k| ciel - k.t_inf.max(k.predpoved(600.0)))
    }

    /// Odomknuté zdroje pre gombíky KLÍČA – len pri `riadi` (inak všetko zamknuté = dnešné správanie).
    pub fn povolene(&self, n: &NastavenieOdomykania) -> Povolene {
        if !n.riadi {
            return Povolene::default();
        }
        let je = |z: Zdroj| ZDROJE.iter().take(self.stupen).any(|(x, _)| *x == z);
        Povolene {
            plagaty: je(Zdroj::Plagaty),
            jadra4: je(Zdroj::Jadra4),
            takt1908: je(Zdroj::Takt1908),
            gigabit: je(Zdroj::Gigabit),
        }
    }

    /// Jeden krok (`teraz_s` – monotónny čas v s). Vráti riadky `HYFA …` do denníka.
    pub fn krok(&mut self, teraz_s: f64, v: &VstupTepla, n: &NastavenieOdomykania) -> Vec<String> {
        let mut out = Vec::new();
        let dt = if self.kalman.is_some() { (teraz_s - self.teraz_s).clamp(0.0, 60.0) } else { 0.0 };
        self.teraz_s = teraz_s;
        let Some(t) = v.teplota else { return out };
        let k = self.kalman.get_or_insert_with(|| Kalman::novy(t, TAU_S));
        k.predikuj(dt);
        if self.zataz != Some(v.zataz) {
            if self.zataz.is_some() {
                // prior: základ tejto záťaže (nárast nad okolie · pomer chladenia), inak neistota
                let prior = self.zaklad.get(&v.zataz).map(|z| {
                    v.okolie.unwrap_or(OKOLIE_PREDVOLENE)
                        + z.narast * if self.lepsie { self.pomer } else { 1.0 }
                });
                k.zmena_zataze(prior);
            }
            self.zataz = Some(v.zataz);
            self.od_zmeny_s = 0.0;
        } else {
            self.od_zmeny_s += dt;
        }
        k.oprav(t);
        self.od_stupna_s += dt;
        let k = k.clone();
        self.hodnot_predpovede(teraz_s, t, v.zataz, &k, &mut out);
        self.ustalene(teraz_s, v, &k, &mut out);
        if teraz_s - self.posledne_rozhodnutie_s >= ROZHODNUTIE_S || v.nudza {
            self.posledne_rozhodnutie_s = teraz_s;
            self.rozhodni(t, v, n, &k, &mut out);
        }
        if self.posledny_stav_s.is_none_or(|s| teraz_s - s >= STAV_S) {
            self.posledny_stav_s = Some(teraz_s);
            out.push(self.riadok_stavu(t, v, n, &k));
        }
        out
    }

    fn riadok_stavu(&self, t: f64, v: &VstupTepla, n: &NastavenieOdomykania, k: &Kalman) -> String {
        format!(
            "HYFA rezerva t={} t_ust={} neistota={} o10min={} ciel={} rezerva={} zataz={} okolie={} chladenie={} \
             pomer={:.2} stupen={} rezim={} (H317)",
            c1(t),
            c1(k.t_inf),
            c1(k.neistota()),
            c1(k.predpoved(600.0)),
            c1(n.ciel),
            c1(n.ciel - k.t_inf.max(k.predpoved(600.0))),
            v.zataz.slovo(),
            v.okolie.map_or("-".into(), c1),
            if self.lepsie {
                "lepsie"
            } else if self.zaklad.is_empty() {
                "nezname"
            } else {
                "zakladne"
            },
            self.pomer,
            self.stupen,
            if n.riadi { "riadi" } else { "tien" }
        )
    }

    /// Ustálené meranie: záťaž bez zmeny 2 τ, teplota pri ustálenej, malá neistota – raz za τ na záťaž.
    fn ustalene(&mut self, teraz_s: f64, v: &VstupTepla, k: &Kalman, out: &mut Vec<String>) {
        if self.od_zmeny_s < USTALENE_PO_S
            || (k.t - k.t_inf).abs() > 0.7
            || k.neistota() > 1.0
            || self.ustalene_s.get(&v.zataz).is_some_and(|s| teraz_s - s < TAU_S)
        {
            return;
        }
        self.ustalene_s.insert(v.zataz, teraz_s);
        let okolie = v.okolie.unwrap_or(OKOLIE_PREDVOLENE);
        let narast = (k.t_inf - okolie).max(0.5);
        let prah = if v.okolie.is_some() { ZLEPSENIE_C } else { ZLEPSENIE_BEZ_OKOLIA_C };
        let Some(z) = self.zaklad.get_mut(&v.zataz) else {
            self.zaklad.insert(v.zataz, Zaklad { narast, vzoriek: 1 });
            out.push(format!(
                "HYFA chladenie udalost=zaklad zataz={} narast={} t_ust={} okolie={} (H317)",
                v.zataz.slovo(),
                c1(narast),
                c1(k.t_inf),
                v.okolie.map_or("-".into(), c1)
            ));
            return;
        };
        let pokles = z.narast - narast;
        let bolo = self.lepsie;
        if pokles >= prah {
            self.lepsich += 1;
            if self.lepsich >= LEPSICH_PO_SEBE {
                self.lepsie = true;
                self.pomer = (narast / z.narast).clamp(0.3, 1.0);
            }
        } else {
            self.lepsich = 0;
            if pokles < prah - 2.0 {
                self.lepsie = false;
                self.pomer = 1.0;
            }
            // základ sa pomaly prispôsobí (ročné obdobia), len keď je blízko a chladenie nie je lepšie
            if !self.lepsie && pokles.abs() < 1.5 && z.vzoriek < 10 {
                z.narast = (z.narast * z.vzoriek as f64 + narast) / (z.vzoriek + 1) as f64;
                z.vzoriek += 1;
            }
        }
        let udalost = match (bolo, self.lepsie) {
            (false, true) => "lepsie",
            (true, false) => "uz_nie_lepsie",
            _ => "meranie",
        };
        out.push(format!(
            "HYFA chladenie udalost={udalost} zataz={} narast={} zaklad={} pokles={} lepsich_po_sebe={} pomer={:.2} \
             okolie={} (H317)",
            v.zataz.slovo(),
            c1(narast),
            c1(z.narast),
            c1(pokles),
            self.lepsich,
            self.pomer,
            v.okolie.map_or("-".into(), c1)
        ));
    }

    fn rozhodni(
        &mut self,
        t: f64,
        v: &VstupTepla,
        n: &NastavenieOdomykania,
        k: &Kalman,
        out: &mut Vec<String>,
    ) {
        let rezerva = n.ciel - k.t_inf.max(k.predpoved(600.0));
        let vysledok = if n.riadi { "vykonane" } else { "tien" };
        let udaje = |s: &TepelnaRezerva| {
            format!(
                "t:{},t_ust:{},rezerva:{},zataz:{},pomer:{:.2},stupen:{},od_stupna_min:{:.0}",
                c1(t),
                c1(k.t_inf),
                c1(rezerva),
                v.zataz.slovo(),
                s.pomer,
                s.stupen,
                s.od_stupna_s / 60.0
            )
        };
        // štít: späť na základ hneď
        if self.stupen > 0 {
            let preco = if v.nudza {
                Some("nudza_strazcu")
            } else if t >= n.ciel {
                Some("teplota_na_cieli")
            } else if rezerva < ISTOTA_DOLE_C {
                Some("mala_rezerva")
            } else if !self.lepsie {
                Some("chladenie_uz_nie_lepsie")
            } else if self.ocakavana.is_some_and(|o| k.t_inf > o + NAVYSE_C && k.neistota() < 2.0) {
                Some("ohrev_vacsi_ako_model")
            } else {
                None
            };
            if let Some(preco) = preco {
                out.push(format!(
                    "HYFA rozhodnutie co=zamknut_vsetko preco={preco} udaje={} vysledok={vysledok}",
                    udaje(self)
                ));
                self.stupen = 0;
                self.od_stupna_s = 0.0;
                self.ocakavana = None;
                return;
            }
        }
        if !self.lepsie || self.stupen >= ZDROJE.len() || self.od_stupna_s < POZOROVANIE_S || v.nudza {
            return;
        }
        let (zdroj, cena) = ZDROJE[self.stupen];
        let cena = cena * self.pomer;
        if rezerva >= cena + ISTOTA_C && t < n.ciel - 2.0 {
            out.push(format!(
                "HYFA rozhodnutie co=odomknut zdroj={} preco=lepsie_chladenie_rezerva_{}_nad_{} udaje={} \
                 vysledok={vysledok}",
                zdroj.meno(),
                c1(rezerva),
                c1(cena + ISTOTA_C),
                udaje(self)
            ));
            self.stupen += 1;
            self.od_stupna_s = 0.0;
            self.ocakavana = Some(k.t_inf + cena);
        }
    }

    /// Dohľad: predpoveď o 10 min sa po 10 min porovná so skutočnosťou (len pri rovnakej záťaži); raz za hodinu
    /// riadok `HYFA hodnotenie co=predpoved_o10min …` (priemer chyby, 9 z 10, posun).
    fn hodnot_predpovede(&mut self, teraz_s: f64, t: f64, zataz: Zataz, k: &Kalman, out: &mut Vec<String>) {
        while let Some(&(kedy, p, z)) = self.predpovede.front() {
            if kedy > teraz_s {
                break;
            }
            self.predpovede.pop_front();
            if z == zataz && teraz_s - kedy < 30.0 {
                self.chyby.push(t - p);
            }
        }
        if self.predpovede.back().is_none_or(|&(kedy, _, _)| teraz_s + 600.0 - kedy >= 60.0) {
            self.predpovede.push_back((teraz_s + 600.0, k.predpoved(600.0), zataz));
        }
        let od = *self.posledne_hodnotenie_s.get_or_insert(teraz_s);
        if teraz_s - od >= HODNOTENIE_S {
            self.posledne_hodnotenie_s = Some(teraz_s);
            if !self.chyby.is_empty() {
                let mut a: Vec<f64> = self.chyby.iter().map(|e| e.abs()).collect();
                a.sort_by(f64::total_cmp);
                let n = a.len();
                let priemer = a.iter().sum::<f64>() / n as f64;
                let p90 = a[((n * 9) / 10).min(n - 1)];
                let posun = self.chyby.iter().sum::<f64>() / n as f64;
                out.push(format!(
                    "HYFA hodnotenie co=predpoved_o10min model=kalman n={n} priemer_chyby={} chyba_9z10={} posun={} \
                     (H317)",
                    c1(priemer),
                    c1(p90),
                    c1(posun)
                ));
                self.chyby.clear();
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Doska RC: dT/dt = (T∞ − T)/τ (krok 4 s) so šumom snímača ±0,3 °C (pílka – deterministicky).
    struct Sim {
        r: TepelnaRezerva,
        t: f64,
        s: f64,
        i: u64,
    }

    impl Sim {
        fn nova(t: f64) -> Sim {
            Sim { r: TepelnaRezerva::nova(), t, s: 0.0, i: 0 }
        }

        fn bez(
            &mut self,
            trvanie_s: f64,
            t_inf: f64,
            zataz: Zataz,
            n: &NastavenieOdomykania,
            nudza: bool,
        ) -> Vec<String> {
            let mut out = Vec::new();
            let koniec = self.s + trvanie_s;
            while self.s < koniec {
                self.t += (t_inf - self.t) * (4.0 / TAU_S);
                let sum = ((self.i % 7) as f64 - 3.0) * 0.1;
                out.extend(self.r.krok(
                    self.s,
                    &VstupTepla { teplota: Some(self.t + sum), zataz, okolie: Some(22.0), nudza },
                    n,
                ));
                self.s += 4.0;
                self.i += 1;
            }
            out
        }
    }

    const TIEN: NastavenieOdomykania = NastavenieOdomykania { riadi: false, ciel: 55.0 };
    const RIADI: NastavenieOdomykania = NastavenieOdomykania { riadi: true, ciel: 55.0 };

    #[test]
    fn kalman_najde_ustalenu_teplotu_skor_ako_sa_ustali() {
        let mut k = Kalman::novy(30.0, TAU_S);
        let mut t = 30.0;
        // po 10 min ohrevu k 50 °C (T ≈ 39 °C) má T∞ vedieť zhruba
        for i in 0..150 {
            t += (50.0 - t) * (4.0 / TAU_S);
            k.predikuj(4.0);
            k.oprav(t + ((i % 5) as f64 - 2.0) * 0.1);
        }
        assert!(t < 42.0, "ešte sa neustálila: {t}");
        assert!((k.t_inf - 50.0).abs() < 3.0, "T∞ {}", k.t_inf);
        assert!((k.predpoved(600.0) - (50.0 + (t - 50.0) * (-600.0 / TAU_S).exp())).abs() < 2.0);
    }

    #[test]
    fn lepsie_chladenie_odomyka_po_stupnoch_v_tieni_aj_naostro() {
        for n in [TIEN, RIADI] {
            let mut s = Sim::nova(30.0);
            // základ: vypnutý obraz, okolie 22, ustálená 50 °C (2 h)
            let out = s.bez(7200.0, 50.0, Zataz::Vypnuty, &n, false);
            assert!(out.iter().any(|l| l.contains("HYFA chladenie udalost=zaklad zataz=vypnuty")), "{out:?}");
            assert!(!s.r.chladenie_lepsie());
            assert_eq!(s.r.stupen(), 0);
            // podložka: ustálená 40 °C (nárast 18 namiesto 28)
            let out = s.bez(4.0 * 3600.0, 40.0, Zataz::Vypnuty, &n, false);
            assert!(s.r.chladenie_lepsie(), "{out:?}");
            assert!(out.iter().any(|l| l.contains("udalost=lepsie")), "{out:?}");
            let odomknute: Vec<&String> = out.iter().filter(|l| l.contains("co=odomknut ")).collect();
            assert!(!odomknute.is_empty(), "{out:?}");
            // vždy o jeden stupeň a s pozorovaním medzi nimi
            assert!(odomknute[0].contains("zdroj=plagaty_rychlejsie"), "{}", odomknute[0]);
            assert!(odomknute.len() <= (4.0 * 3600.0 / POZOROVANIE_S) as usize + 1);
            let vysledok = if n.riadi { "vysledok=vykonane" } else { "vysledok=tien" };
            assert!(odomknute.iter().all(|l| l.ends_with(vysledok)), "{odomknute:?}");
            assert_eq!(s.r.povolene(&n).plagaty, n.riadi, "v tieni sa gombíky nemenia");
            assert!(s.r.stupen() >= 2, "stupeň {}", s.r.stupen());
            // zhoršenie: núdza → hneď späť na základ
            let out = s.bez(8.0, 40.0, Zataz::Vypnuty, &n, true);
            assert!(out.iter().any(|l| l.contains("co=zamknut_vsetko preco=nudza_strazcu")), "{out:?}");
            assert_eq!(s.r.stupen(), 0);
            assert_eq!(s.r.povolene(&n), Povolene::default());
        }
    }

    #[test]
    fn bez_lepsieho_chladenia_sa_neodomyka_a_teplo_zamyka() {
        let mut s = Sim::nova(30.0);
        let out = s.bez(6.0 * 3600.0, 50.0, Zataz::Vypnuty, &RIADI, false);
        assert!(out.iter().all(|l| !l.contains("co=odomknut")), "{out:?}");
        assert!(out.iter().any(|l| l.starts_with("HYFA rezerva ") && l.contains("rezim=riadi")));
        assert_eq!(s.r.povolene(&RIADI), Povolene::default());
        // odomknutý stupeň a teplota stúpne na cieľ → zamknúť
        s.r.stupen = 3;
        s.r.lepsie = true;
        let out = s.bez(1800.0, 60.0, Zataz::Vypnuty, &RIADI, false);
        assert_eq!(s.r.stupen(), 0, "{out:?}");
        assert!(out.iter().any(|l| l.contains("co=zamknut_vsetko")), "{out:?}");
    }

    #[test]
    fn zaklad_prezije_restart() {
        let mut s = Sim::nova(30.0);
        let _ = s.bez(7200.0, 50.0, Zataz::Vypnuty, &TIEN, false);
        let t = s.r.zaklad_do_textu();
        assert!(t.starts_with("vypnuty=28."), "{t}");
        // po reštarte: základ z karty, podložka – lepšie chladenie bez nového základu
        let mut p = Sim::nova(40.0);
        assert_eq!(p.r.nacitaj_zaklad(&format!("{t} zle=1 film=x:1")), 1);
        let out = p.bez(3.0 * 3600.0, 40.0, Zataz::Vypnuty, &TIEN, false);
        assert!(!out.iter().any(|l| l.contains("udalost=zaklad")), "{out:?}");
        assert!(p.r.chladenie_lepsie(), "{out:?}");
    }

    #[test]
    fn hodnotenie_predpovedi_raz_za_hodinu() {
        let mut s = Sim::nova(45.0);
        let out = s.bez(2.5 * 3600.0, 48.0, Zataz::Pokoj, &TIEN, false);
        let h: Vec<&String> =
            out.iter().filter(|l| l.contains("HYFA hodnotenie co=predpoved_o10min")).collect();
        assert_eq!(h.len(), 2, "{h:?}");
        assert!(h[1].contains("model=kalman n="), "{}", h[1]);
    }
}
