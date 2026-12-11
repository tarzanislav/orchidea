//! Zoznam prúdov doplnkov pre film alebo diel (`claude/lyra-doplnky.md`, časť 4 – C): riadok = názov (zvyčajne
//! kvalita), popis a meno doplnku; **nepodporované prúdy sivo s dôvodom** (torrent, YouTube, Usenet, archív,
//! otvoriť inde, iný protokol, miestna či neplatná adresa) – nedajú sa zamerať (ako nepripojený zdroj na Domove).
//! OK na prehrateľnom prúde = prehrať. Adresu prúdu obrazovka nedostane (prehrá ju hostiteľ, D/F). Pri dlhom
//! zozname vpravo posuvník (náznak, že zoznam pokračuje).

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::texty;
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Prečo sa prúd neprehrá (z `lyra_doplnky::Nepodporovane`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DovodPrudu {
    Torrent,
    YouTube,
    Usenet,
    Archiv,
    OtvoritInde,
    InyProtokol,
    MiestnaAdresa,
    NeplatnaAdresa,
    Neznamy,
}

impl DovodPrudu {
    fn kluc(self) -> &'static str {
        match self {
            DovodPrudu::Torrent => "doplnky.prud.torrent",
            DovodPrudu::YouTube => "doplnky.prud.youtube",
            DovodPrudu::Usenet => "doplnky.prud.usenet",
            DovodPrudu::Archiv => "doplnky.prud.archiv",
            DovodPrudu::OtvoritInde => "doplnky.prud.inde",
            DovodPrudu::InyProtokol => "doplnky.prud.protokol",
            DovodPrudu::MiestnaAdresa => "doplnky.prud.miestna",
            DovodPrudu::NeplatnaAdresa => "doplnky.prud.neplatna",
            DovodPrudu::Neznamy => "doplnky.prud.neznamy",
        }
    }
}

/// Prúd v zozname (z `lyra_doplnky::Prud` – bez adresy a hlavičiek).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PrudZoznamu {
    /// `name` (zvyčajne kvalita); bez neho „Prúd N“
    pub nazov: Option<String>,
    pub popis: Option<String>,
    /// meno doplnku, od ktorého prúd je
    pub doplnok: String,
    /// počet titulkov pri prúde
    pub titulkov: usize,
    /// `None` = prehrá sa
    pub nepodporovany: Option<DovodPrudu>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostPrudov {
    Kluc(Kluc),
    /// ďalšie prúdy (od ďalšieho doplnku) – pridajú sa na koniec
    Dalsie(Vec<PrudZoznamu>),
    /// všetky doplnky odpovedali
    Hotovo,
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikazPrudov {
    /// prehrať prúd (index v zozname)
    Prehraj(usize),
    Zavriet,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaPrudov {
    pub prikaz: Option<PrikazPrudov>,
    pub prekresli: Option<Obdlznik>,
}

/// Text od doplnku bez riadiacich znakov (aj nový riadok v popise → medzera).
pub(super) fn ocisti(t: &str) -> String {
    t.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Zoznam prúdov.
#[derive(Debug, Clone)]
pub struct ZoznamPrudov {
    /// H62: verzia obrazu – nová pri každej zmene, ktorá môže zmeniť obraz ([`ZoznamPrudov::verzia_obrazu`])
    verzia: u64,
    stupnica: StupnicaTv,
    /// nadpis: film alebo „seriál · S1 · D3 · názov“
    nadpis: String,
    prudy: Vec<PrudZoznamu>,
    hotovo: bool,
    /// zameraný prúd (index), `None` = žiadny prehrateľný
    zamerany: Option<usize>,
    prvy: usize,
}

impl ZoznamPrudov {
    /// H62 (A 7488953200): verzia obrazu – mení sa pri každej udalosti a nastavení, ktoré môžu zmeniť obraz.
    /// Hostiteľ si pri odchode do zásobníka uloží obraz s verziou; pri návrate s rovnakou verziou ho len prenesie.
    pub fn verzia_obrazu(&self) -> u64 {
        self.verzia
    }

    /// Nová obrazovka; prúdy prídu postupne (`Dalsie`), `Hotovo` = všetky doplnky odpovedali.
    pub fn novy(st: StupnicaTv, nadpis: &str) -> ZoznamPrudov {
        ZoznamPrudov {
            verzia: crate::domov::nova_verzia(),
            stupnica: st,
            nadpis: ocisti(nadpis),
            prudy: Vec::new(),
            hotovo: false,
            zamerany: None,
            prvy: 0,
        }
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    pub fn zamerany(&self) -> Option<usize> {
        self.zamerany
    }

    pub fn prudy(&self) -> &[PrudZoznamu] {
        &self.prudy
    }

    fn riadok_h(&self) -> f32 {
        let st = &self.stupnica;
        st.rozmer(12.0) + HORE * st.text.velkost - DOLE * st.text.velkost
            + HORE * st.popis.velkost
            + st.rozmer(4.0)
            - DOLE * st.popis.velkost
            + st.rozmer(14.0)
    }

    fn hore(&self) -> f32 {
        let st = &self.stupnica;
        st.okraj_y() + HORE * st.nadpis.velkost - DOLE * st.nadpis.velkost + st.rozmer(24.0)
    }

    fn riadkov(&self) -> usize {
        let g = self.stupnica.rozmer(8.0);
        let dole = H - self.stupnica.okraj_y() - rozstup_riadkov(self.stupnica.popis);
        (((dole - self.hore() + g) / (self.riadok_h() + g)).floor() as usize).max(1)
    }

    fn posun(&mut self) {
        let Some(z) = self.zamerany else { return };
        let n = self.riadkov();
        if z < self.prvy {
            self.prvy = z;
        } else if z >= self.prvy + n {
            self.prvy = z + 1 - n;
        }
    }

    fn oblast(&self) -> Option<Obdlznik> {
        let y = self.hore() - 24.0;
        Some(Obdlznik::novy(0.0, y, W, H - y))
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostPrudov) -> OdozvaPrudov {
        self.verzia = crate::domov::nova_verzia();
        let nic = OdozvaPrudov::default();
        match u {
            UdalostPrudov::Dalsie(v) => {
                self.prudy.extend(v.into_iter().map(|p| PrudZoznamu {
                    nazov: p.nazov.as_deref().map(ocisti).filter(|n| !n.is_empty()),
                    popis: p.popis.as_deref().map(ocisti).filter(|n| !n.is_empty()),
                    doplnok: ocisti(&p.doplnok),
                    ..p
                }));
                if self.zamerany.is_none() {
                    self.zamerany = self.prudy.iter().position(|p| p.nepodporovany.is_none());
                    self.posun();
                }
                OdozvaPrudov { prikaz: None, prekresli: self.oblast() }
            }
            UdalostPrudov::Hotovo => {
                self.hotovo = true;
                OdozvaPrudov { prikaz: None, prekresli: self.oblast() }
            }
            UdalostPrudov::Kluc(k) => {
                let Some(z) = self.zamerany else {
                    return if k == Kluc::Spat {
                        OdozvaPrudov { prikaz: Some(PrikazPrudov::Zavriet), prekresli: None }
                    } else {
                        nic
                    };
                };
                // ďalší prehrateľný smerom hore alebo dole (nepodporované sa preskočia)
                let dalsi = |od: usize, dole: bool| -> Option<usize> {
                    if dole {
                        (od + 1..self.prudy.len()).find(|&i| self.prudy[i].nepodporovany.is_none())
                    } else {
                        (0..od).rev().find(|&i| self.prudy[i].nepodporovany.is_none())
                    }
                };
                match k {
                    Kluc::Hore | Kluc::Dole => match dalsi(z, k == Kluc::Dole) {
                        Some(n) => {
                            self.zamerany = Some(n);
                            self.posun();
                            OdozvaPrudov { prikaz: None, prekresli: self.oblast() }
                        }
                        None => nic,
                    },
                    Kluc::Ok => OdozvaPrudov { prikaz: Some(PrikazPrudov::Prehraj(z)), prekresli: None },
                    Kluc::Spat => OdozvaPrudov { prikaz: Some(PrikazPrudov::Zavriet), prekresli: None },
                    _ => nic,
                }
            }
        }
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let (x0, x1) = (st.okraj_x(), W - st.okraj_x());
        let sirka = x1 - x0;
        let nadpis = skrat(&k, &self.nadpis, sirka, st.nadpis);
        k.text(&nadpis, x0, st.okraj_y() + HORE * st.nadpis.velkost, st.nadpis, t.text);
        let hore = self.hore();
        let (rh, g) = (self.riadok_h(), r(8.0));
        let n = self.riadkov();
        // vpravo miesto na posuvník (náznak, že zoznam pokračuje – vlastník 5. 12.); kreslí sa len pri dlhom zozname
        let pw = r(prvky_tv::SIRKA_POSUVNIKA);
        let sirka = sirka - pw - r(16.0);
        let x1 = x0 + sirka;
        for (riadok, i) in (self.prvy..self.prudy.len()).take(n).enumerate() {
            let p = &self.prudy[i];
            let y = hore + riadok as f32 * (rh + g);
            let zamerany = self.zamerany == Some(i);
            let fill = if zamerany {
                zmiesaj(t.plocha_vyssia, t.akcent, 70)
            } else if p.nepodporovany.is_some() {
                zmiesaj(t.okolie, t.plocha, 50)
            } else {
                t.plocha
            };
            k.obdlznik(x0, y, sirka, rh, r(12.0), fill);
            let tx = x0 + r(24.0);
            let vpravo = x1 - r(24.0);
            let z1 = y + r(12.0) + HORE * st.text.velkost;
            let z2 = z1 - DOLE * st.text.velkost + HORE * st.popis.velkost + r(4.0);
            // nepodporovaný: tlmený text (aj tak čitateľný – text druhý), dôvod vpravo
            let (hlavny, druhy) = match (zamerany, p.nepodporovany) {
                (true, _) => (t.text, t.text),
                (false, Some(_)) => (t.text_druhy, t.text_druhy),
                (false, None) => (t.text, t.text_druhy),
            };
            let vpravo_text = match p.nepodporovany {
                Some(d) => texty::text(j, d.kluc()).to_string(),
                None => p.doplnok.clone(),
            };
            let wv = k.sirka(&vpravo_text, st.popis).min(sirka * 0.45);
            let vpravo_text = skrat(&k, &vpravo_text, wv, st.popis);
            k.text_vpravo(&vpravo_text, vpravo, z1, st.popis, druhy);
            let nazov = p
                .nazov
                .clone()
                .unwrap_or_else(|| texty::text_s(j, "doplnky.prud.bez_mena", &[("n", &(i + 1).to_string())]));
            let nazov = skrat(&k, &nazov, vpravo - wv - r(32.0) - tx, st.text);
            k.text(&nazov, tx, z1, st.text, hlavny);
            let mut druhy_riadok = p.popis.clone().unwrap_or_default();
            if p.titulkov > 0 {
                let tit = texty::text_s(j, "doplnky.prud.titulky", &[("n", &p.titulkov.to_string())]);
                druhy_riadok = if druhy_riadok.is_empty() { tit } else { format!("{druhy_riadok} · {tit}") };
            }
            if !druhy_riadok.is_empty() {
                let d = skrat(&k, &druhy_riadok, vpravo - tx, st.popis);
                k.text(&d, tx, z2, st.popis, druhy);
            }
            if zamerany {
                prvky_tv::zameranie(&mut k, t, x0, y, sirka, rh, r(12.0));
            }
        }
        prvky_tv::posuvnik(
            &mut k,
            t,
            W - st.okraj_x() - pw,
            hore,
            pw,
            n as f32 * (rh + g) - g,
            self.prvy as f32,
            n as f32,
            self.prudy.len() as f32,
        );
        // stav dole: hľadám ďalšie / žiadny prehrateľný / nič
        let stav = if !self.hotovo {
            Some("doplnky.prud.hladam")
        } else if self.prudy.is_empty() {
            Some("doplnky.prud.ziadne")
        } else if self.zamerany.is_none() {
            Some("doplnky.prud.ziadny_prehratelny")
        } else {
            None
        };
        if let Some(kl) = stav {
            let h = skrat(&k, texty::text(j, kl), sirka, st.popis);
            k.text(&h, x0, H - st.okraj_y() + DOLE * st.popis.velkost, st.popis, t.text_druhy);
        }
        k
    }
}
