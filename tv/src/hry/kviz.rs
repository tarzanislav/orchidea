//! **Kvízové kolo** (H436, kap. 5.1 – 5.5) – jedno kreslenie pre všetky kvízové hry: úloha hore, odpovede A–D
//! v mriežke 2 × 2 (alebo 3 pod sebou v Pokojnom tempe), každá s **písmenom a tvarom** (A ●, B ▲, C ■, D ◆ –
//! farba nikdy sama, WCAG 1.4.1), body a poradie v rohu, pruh času, ak beží. Odpoveď šípkami + OK alebo priamo
//! číslicou 1–4. Po odpovedi **vyhodnotenie** – trvalý rámik a ✓ pri správnej odpovedi, ✗ pri zvolenej zlej,
//! a krátke **prečo** (učí aj chyba); OK pokračuje. Nič nebliká (WCAG 2.3.1).

use super::casovac::{Casovac, Tik, VolbaCasu};
use super::profil::Profil;
use super::ramec::{Faza, Odozva, Ramec};
use super::skore::Skore;
use crate::kreslenie::Vzhlad;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{rozstup_riadkov, zalom};

const H: f32 = 1080.0;
/// Písmená odpovedí.
pub const PISMENA: [&str; 4] = ["A", "B", "C", "D"];

/// Jedna úloha kvízu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Uloha {
    pub zadanie: String,
    pub moznosti: Vec<String>,
    /// index správnej možnosti
    pub spravna: usize,
    /// krátke vysvetlenie po odpovedi (môže byť prázdne)
    pub preco: String,
}

/// Odozva kvízu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct OdozvaKvizu {
    pub prekreslit: bool,
    /// hostiteľ zahrá zvuk (správne / nesprávne / koniec) – vlastné krátke zvuky, nikdy posmešné
    pub zvuk: Option<ZvukKvizu>,
    pub odchod: bool,
}

/// Krátky zvuk kvízu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZvukKvizu {
    Spravne,
    Nespravne,
    Koniec,
}

/// Kvíz s pevným počtom úloh.
#[derive(Clone, Debug)]
pub struct Kviz {
    stupnica: StupnicaTv,
    ramec: Ramec,
    profil: Profil,
    nazov_kluc: &'static str,
    pravidla_kluc: &'static str,
    ulohy: Vec<Uloha>,
    poradie: usize,
    zamerana: usize,
    zvolena: Option<usize>,
    skore: Skore,
    casovac: Casovac,
    cas_kola_ms: u32,
    volba_casu: VolbaCasu,
}

impl Kviz {
    /// Kvíz hry s menom a pravidlami (kľúče textov), úlohami a časom kola (ms pri normálnom čase).
    pub fn novy(
        st: StupnicaTv,
        nazov_kluc: &'static str,
        pravidla_kluc: &'static str,
        ulohy: Vec<Uloha>,
        profil: Profil,
        cas_kola_ms: u32,
        volba_casu: VolbaCasu,
    ) -> Kviz {
        Kviz {
            stupnica: st,
            ramec: Ramec::novy(st),
            profil,
            nazov_kluc,
            pravidla_kluc,
            ulohy,
            poradie: 0,
            zamerana: 0,
            zvolena: None,
            skore: Skore::default(),
            casovac: Casovac::novy(cas_kola_ms, volba_casu, profil.cas_povoleny()),
            cas_kola_ms,
            volba_casu,
        }
    }

    pub fn faza(&self) -> Faza {
        self.ramec.faza()
    }

    pub fn skore(&self) -> &Skore {
        &self.skore
    }

    pub fn uloha(&self) -> Option<&Uloha> {
        self.ulohy.get(self.poradie)
    }

    /// (poradie úlohy od 0, počet úloh)
    pub fn pozicia(&self) -> (usize, usize) {
        (self.poradie, self.ulohy.len())
    }

    pub fn zamerana(&self) -> usize {
        self.zamerana
    }

    /// Posiela hostiteľ tiky? Len keď beží čas kola (nie pri pauze ani vyhodnotení).
    pub fn potrebuje_tiky(&self) -> bool {
        self.ramec.faza() == Faza::Kolo && !self.ramec.v_pauze() && self.casovac.bezi()
    }

    fn nove_kolo(&mut self) {
        self.zamerana = 0;
        self.zvolena = None;
        self.casovac = Casovac::novy(self.cas_kola_ms, self.volba_casu, self.profil.cas_povoleny());
        self.ramec.nastav_fazu(Faza::Kolo);
    }

    fn odpovedz(&mut self, i: usize, o: &mut OdozvaKvizu) {
        let Some(u) = self.ulohy.get(self.poradie) else { return };
        if i >= u.moznosti.len() {
            return;
        }
        self.zvolena = Some(i);
        if i == u.spravna {
            self.skore.spravne(100, self.profil);
            o.zvuk = Some(ZvukKvizu::Spravne);
        } else {
            self.skore.nespravne();
            o.zvuk = Some(ZvukKvizu::Nespravne);
        }
        self.casovac.pauza(true);
        self.ramec.nastav_fazu(Faza::Vyhodnotenie);
        o.prekreslit = true;
    }

    pub fn kluc(&mut self, k: Kluc, j: Jazyk) -> OdozvaKvizu {
        let mut o = OdozvaKvizu::default();
        let n = self.uloha().map_or(0, |u| u.moznosti.len());
        let stlpce = if n == 4 { 2 } else { 1 };
        match self.ramec.kluc(k, j) {
            Odozva::Skonci => o.odchod = true,
            Odozva::Pauza => {
                self.casovac.pauza(true);
                o.prekreslit = true;
            }
            Odozva::Pokracuj => {
                if self.ramec.faza() == Faza::Kolo {
                    self.casovac.pauza(false);
                }
                o.prekreslit = true;
            }
            Odozva::Pohyb => o.prekreslit = true,
            Odozva::Nic => {}
            Odozva::Hra(k) => match (self.ramec.faza(), k) {
                (Faza::Uvod, Kluc::Ok) => {
                    self.nove_kolo();
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Cislica(c)) if (1..=n as u8).contains(&c) => {
                    self.odpovedz(usize::from(c - 1), &mut o)
                }
                (Faza::Kolo, Kluc::Ok) => self.odpovedz(self.zamerana, &mut o),
                (Faza::Kolo, Kluc::Vlavo | Kluc::Vpravo | Kluc::Hore | Kluc::Dole) if n > 0 => {
                    let z = self.zamerana;
                    let nova = match k {
                        Kluc::Vlavo if stlpce == 2 && z % 2 == 1 => z - 1,
                        Kluc::Vpravo if stlpce == 2 && z.is_multiple_of(2) && z + 1 < n => z + 1,
                        Kluc::Hore if z >= stlpce => z - stlpce,
                        Kluc::Dole if z + stlpce < n => z + stlpce,
                        _ => z,
                    };
                    o.prekreslit = nova != z;
                    self.zamerana = nova;
                }
                (Faza::Vyhodnotenie, Kluc::Ok) => {
                    self.poradie += 1;
                    if self.poradie >= self.ulohy.len() {
                        self.ramec.nastav_fazu(Faza::Vysledok);
                        o.zvuk = Some(ZvukKvizu::Koniec);
                    } else {
                        self.nove_kolo();
                    }
                    o.prekreslit = true;
                }
                (Faza::Vysledok, Kluc::Ok) => {
                    // znova tie isté úlohy (hra môže dodať nové cez `nastav_ulohy`)
                    self.poradie = 0;
                    self.skore = Skore::default();
                    self.nove_kolo();
                    o.prekreslit = true;
                }
                _ => {}
            },
        }
        o
    }

    /// Nové úlohy (napr. nový výber z generátora pre „znova“); kvíz začne od prvej úlohy.
    pub fn nastav_ulohy(&mut self, ulohy: Vec<Uloha>) {
        self.ulohy = ulohy;
        self.poradie = 0;
        self.zamerana = 0;
        self.zvolena = None;
    }

    /// Tik času kola (ms): vypršaný čas = nesprávna odpoveď bez voľby.
    pub fn tik(&mut self, ms: u32) -> OdozvaKvizu {
        let mut o = OdozvaKvizu::default();
        if !self.potrebuje_tiky() {
            return o;
        }
        match self.casovac.tik(ms) {
            Tik::Nic => {}
            Tik::Pruh => o.prekreslit = true,
            Tik::Koniec => {
                self.skore.nespravne();
                self.zvolena = None;
                self.ramec.nastav_fazu(Faza::Vyhodnotenie);
                o.zvuk = Some(ZvukKvizu::Nespravne);
                o.prekreslit = true;
            }
        }
        o
    }

    /// Nakreslí obrazovku (pauzu zvlášť – [`Self::kresli_pauzu`]).
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let w = st.sirka_plochy;
        let pozadie = zmiesaj(0x000000, t.okolie, 120);
        let mut k = Kreslic::novy(w, H, mierka, pozadie);
        let text = zmiesaj(pozadie, 0xFFFFFF, 225);
        let druhy = zmiesaj(pozadie, 0xFFFFFF, 160);
        let x = st.okraj_x();
        let sirka = w - 2.0 * x;
        let zakladna = |y: f32, rez: Rez| y + HORE * rez.velkost;
        let faza = self.ramec.faza();
        let z_napovedy = H - st.okraj_y() + DOLE * st.popis.velkost;
        let napoveda_kluc = match faza {
            Faza::Uvod => "hry.kviz.napoveda_uvod",
            Faza::Kolo => "hry.kviz.napoveda_kolo",
            Faza::Vyhodnotenie => "hry.kviz.napoveda_vyhodnotenie",
            Faza::Vysledok => "hry.kviz.napoveda_vysledok",
        };
        let napoveda = skrat(&k, texty::text(j, napoveda_kluc), sirka, st.popis);
        k.text_v_strede(&napoveda, x, sirka, z_napovedy, st.popis, druhy);
        let dole = z_napovedy - HORE * st.popis.velkost - r(24.0);
        // hlavička: názov hry, vpravo poradie a body
        let mut y = st.okraj_y();
        let (i, n) = self.pozicia();
        let vpravo = match faza {
            Faza::Kolo | Faza::Vyhodnotenie => {
                format!(
                    "{} / {n} · {}",
                    (i + 1).min(n),
                    texty::text(j, "hry.kviz.body").replace("{body}", &self.skore.body.to_string())
                )
            }
            _ => texty::text(j, self.profil.kluc_textu()).to_string(),
        };
        let w_vpravo = k.sirka(&vpravo, st.popis) + r(32.0);
        let nazov = skrat(&k, texty::text(j, self.nazov_kluc), sirka - w_vpravo, st.text);
        k.text(&nazov, x, zakladna(y, st.text), st.text, text);
        k.text_vpravo(&vpravo, x + sirka, zakladna(y, st.text), st.popis, druhy);
        y += rozstup_riadkov(st.text) + r(16.0);
        // pruh času (malý obdĺžnik, ≤ 2× za sekundu)
        if matches!(faza, Faza::Kolo | Faza::Vyhodnotenie) && self.casovac.ma_cas() {
            let hp = r(8.0);
            k.obdlznik(x, y, sirka, hp, hp / 2.0, zmiesaj(pozadie, 0xFFFFFF, 40));
            let wz = sirka * self.casovac.zvysok();
            if wz > 0.5 {
                k.obdlznik(x, y, wz, hp, hp / 2.0, zmiesaj(pozadie, t.akcent_v_texte, 170));
            }
        }
        y += r(24.0);
        match faza {
            Faza::Uvod => {
                for riadok in zalom(&k, texty::text(j, self.pravidla_kluc), sirka, st.text) {
                    if y + rozstup_riadkov(st.text) > dole {
                        break;
                    }
                    k.text(&riadok, x, zakladna(y, st.text), st.text, text);
                    y += rozstup_riadkov(st.text);
                }
            }
            Faza::Vysledok => {
                let hv = self.skore.hviezdicky();
                let pochvala = texty::text(
                    j,
                    ["hry.kviz.pochvala0", "hry.kviz.pochvala1", "hry.kviz.pochvala2", "hry.kviz.pochvala3"]
                        [usize::from(hv.min(3))],
                );
                let p = skrat(&k, pochvala, sirka, st.nadpis);
                k.text(&p, x, zakladna(y, st.nadpis), st.nadpis, text);
                y += rozstup_riadkov(st.nadpis) + r(16.0);
                let riadky = [
                    texty::text(j, "hry.kviz.spravne")
                        .replace("{n}", &self.skore.spravne.to_string())
                        .replace("{spolu}", &n.to_string()),
                    texty::text(j, "hry.kviz.body").replace("{body}", &self.skore.body.to_string()),
                ];
                for riadok in riadky {
                    if y + rozstup_riadkov(st.text) > dole {
                        break;
                    }
                    let s = skrat(&k, &riadok, sirka, st.text);
                    k.text(&s, x, zakladna(y, st.text), st.text, druhy);
                    y += rozstup_riadkov(st.text);
                }
                // hviezdičky ako tvary (trvalé, bez blikania)
                let rr = r(28.0);
                if y + 2.5 * rr < dole {
                    for s in 0..3u8 {
                        let f = if s < hv { t.hviezda } else { zmiesaj(pozadie, 0xFFFFFF, 50) };
                        super::klaviatura::kresli_tvar(
                            &mut k,
                            super::klaviatura::Tvar::Hviezda,
                            x + rr * 1.3 + f32::from(s) * rr * 3.0,
                            y + rr * 1.3,
                            rr,
                            f,
                        );
                    }
                }
            }
            Faza::Kolo | Faza::Vyhodnotenie => {
                if let Some(u) = self.uloha() {
                    self.kresli_ulohu(&mut k, v, u, y, dole);
                }
            }
        }
        k
    }

    fn kresli_ulohu(&self, k: &mut Kreslic, v: &Vzhlad, u: &Uloha, hore: f32, dole: f32) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let pozadie = zmiesaj(0x000000, t.okolie, 120);
        let text = zmiesaj(pozadie, 0xFFFFFF, 225);
        let druhy = zmiesaj(pozadie, 0xFFFFFF, 160);
        let x = st.okraj_x();
        let sirka = st.sirka_plochy - 2.0 * x;
        let vyhodnotenie = self.ramec.faza() == Faza::Vyhodnotenie;
        // zadanie veľkým písmom (najviac dva riadky); celý blok úlohy v strede voľnej výšky
        let rez_zad = st.titul;
        let riadky_zad: Vec<String> = zalom(k, &u.zadanie, sirka, rez_zad).into_iter().take(2).collect();
        let n_odp = u.moznosti.len();
        let rady_odp = n_odp.div_ceil(if n_odp == 4 { 2 } else { 1 });
        let blok = riadky_zad.len() as f32 * rozstup_riadkov(rez_zad)
            + r(24.0)
            + rady_odp as f32 * r(140.0)
            + (rady_odp as f32 - 1.0) * r(24.0)
            + if vyhodnotenie && !u.preco.is_empty() {
                r(16.0) + 2.0 * rozstup_riadkov(st.text)
            } else {
                0.0
            };
        let mut y = hore + ((dole - hore - blok) / 2.0).max(0.0);
        for riadok in riadky_zad {
            k.text_v_strede(&riadok, x, sirka, y + HORE * rez_zad.velkost, rez_zad, text);
            y += rozstup_riadkov(rez_zad);
        }
        y += r(24.0);
        // vysvetlenie pri vyhodnotení (pod odpoveďami) – rezervovať miesto
        let preco: Vec<String> = if vyhodnotenie && !u.preco.is_empty() {
            zalom(k, &u.preco, sirka, st.text).into_iter().take(2).collect()
        } else {
            Vec::new()
        };
        let v_preco =
            preco.len() as f32 * rozstup_riadkov(st.text) + if preco.is_empty() { 0.0 } else { r(16.0) };
        // odpovede: 2 × 2, alebo pod sebou pri 3 a menej
        let n = u.moznosti.len();
        let stlpce = if n == 4 { 2 } else { 1 };
        let rady = n.div_ceil(stlpce);
        let medzera = r(24.0);
        let v_odp = ((dole - v_preco - y - (rady as f32 - 1.0) * medzera) / rady as f32).min(r(140.0));
        let w_odp = (sirka - (stlpce as f32 - 1.0) * medzera) / stlpce as f32;
        let tvary = [
            super::klaviatura::Tvar::Kruh,
            super::klaviatura::Tvar::Trojuholnik,
            super::klaviatura::Tvar::Stvorec,
            super::klaviatura::Tvar::Kosostvorec,
        ];
        for (i, m) in u.moznosti.iter().enumerate() {
            let (sx, sy) = (i % stlpce, i / stlpce);
            let xo = x + sx as f32 * (w_odp + medzera);
            let yo = y + sy as f32 * (v_odp + medzera);
            let spravna = vyhodnotenie && i == u.spravna;
            let zla = vyhodnotenie && self.zvolena == Some(i) && i != u.spravna;
            let plocha =
                if spravna { zmiesaj(pozadie, t.uspech, 70) } else { zmiesaj(pozadie, 0xFFFFFF, 22) };
            k.obdlznik(xo, yo, w_odp, v_odp, r(14.0), plocha);
            if (!vyhodnotenie && i == self.zamerana) || spravna {
                k.ram(
                    xo,
                    yo,
                    w_odp,
                    v_odp,
                    r(14.0),
                    r(4.0),
                    if spravna { t.uspech } else { t.akcent_v_texte },
                );
            }
            // písmeno a tvar vľavo
            let rr = (v_odp * 0.22).min(r(26.0));
            let xt = xo + r(24.0) + rr;
            super::klaviatura::kresli_tvar(k, tvary[i % 4], xt, yo + v_odp / 2.0, rr, druhy);
            let pismeno = PISMENA[i % 4];
            let zx = xt + rr + r(16.0);
            let zak = yo + (v_odp - (HORE - DOLE) * st.text.velkost) / 2.0 + HORE * st.text.velkost;
            let zx = k.text(pismeno, zx, zak, st.text, druhy) + r(16.0);
            let znacka = if spravna {
                " ✓"
            } else if zla {
                " ✗"
            } else {
                ""
            };
            let s = skrat(k, &format!("{m}{znacka}"), xo + w_odp - r(24.0) - zx, st.text);
            k.text(&s, zx, zak, st.text, text);
        }
        if !preco.is_empty() {
            let mut yp = y + rady as f32 * v_odp + (rady as f32 - 1.0) * medzera + r(16.0);
            for riadok in &preco {
                k.text(riadok, x, yp + HORE * st.text.velkost, st.text, druhy);
                yp += rozstup_riadkov(st.text);
            }
        }
        let _ = j;
    }

    pub fn kresli_pauzu(&self, v: &Vzhlad, mierka: f32) -> Option<Kreslic> {
        self.ramec.kresli_pauzu(v, mierka)
    }
}
