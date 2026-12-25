//! **LÝRA – fotka na celej obrazovke a prezentácia** (H424). Čierne pozadie, fotka v strede v pomere strán (hostiteľ
//! ju pripraví zmenšenú na rozmer obrazovky a natočenú podľa Exif), dole riadok s poradím, menom a dátumom a
//! s nápovedou. **◀ ▶** predošlá a ďalšia fotka (▲ ▼ tiež), **OK** alebo tlačidlo Prehrať spustí či zastaví
//! **prezentáciu**, Späť zavrie.
//!
//! Obrazovka nemá časovač (chladný systém): ďalšiu fotku prezentácie pošle hostiteľ ([`UdalostFotky::Dalsia`]).
//! Kým sa ďalšia fotka číta, ostáva na obrazovke predošlá (žiadna čierna medzi fotkami). Počas prezentácie je
//! obrazovka čistá – riadok „Prezentácia beží“ je len na fotke, pri ktorej sa prezentácia spustila.

use crate::kreslenie::Vzhlad;
use crate::s3::Plagat;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, rozstup_riadkov};

const H: f32 = 1080.0;

/// Popis fotky, ktorá je (alebo bude) na obrazovke.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PopisFotky {
    /// poradie od 1 a počet fotiek v prehliadanom zozname
    pub poradie: usize,
    pub pocet: usize,
    pub nazov: String,
    /// dátum snímania (Exif) alebo zmeny súboru
    pub datum: Option<(u16, u8, u8)>,
}

/// Prečo sa fotka neukázala.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChybaFotky {
    /// poškodený súbor alebo formát, ktorý krabička nevie
    Nezobrazitelna,
    /// priveľká na pamäť krabičky
    Privelka,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostFotky {
    Kluc(Kluc),
    /// tlačidlo Prehrať / Pauza na ovládači – prezentácia
    Prehraj,
    /// hostiteľ prešiel na inú fotku (číta ju) – popis hneď, obraz príde
    Popis(PopisFotky),
    /// pripravená fotka pre terajší popis
    Obraz(Plagat),
    /// terajšia fotka sa nedá ukázať
    Chyba(ChybaFotky),
    /// čas prezentácie: ďalšia fotka
    Dalsia,
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazFotky {
    /// ďalšia (`1`) alebo predošlá (`-1`) fotka
    Posun(i32),
    /// prvá alebo posledná fotka
    Prva,
    Posledna,
    /// prezentácia sa spustila alebo zastavila (hostiteľ podľa toho budí obrazovku)
    Prezentacia(bool),
    Zavriet,
}

/// Odozva: príkaz a či prekresliť.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OdozvaFotky {
    pub prikaz: Option<PrikazFotky>,
    pub prekresli: bool,
}

/// Prehliadač fotiek.
#[derive(Debug, Clone)]
pub struct PrehliadacFotiek {
    stupnica: StupnicaTv,
    popis: PopisFotky,
    /// fotka na obrazovke (pri čítaní ďalšej ostáva predošlá)
    obraz: Option<Plagat>,
    /// obraz patrí terajšiemu popisu
    aktualny: bool,
    chyba: Option<ChybaFotky>,
    prezentacia: bool,
    /// riadok s popisom je vidno (pri prezentácii len na fotke, kde sa spustila)
    s_popisom: bool,
}

impl PrehliadacFotiek {
    pub fn novy(st: StupnicaTv, popis: PopisFotky) -> PrehliadacFotiek {
        PrehliadacFotiek {
            stupnica: st,
            popis,
            obraz: None,
            aktualny: false,
            chyba: None,
            prezentacia: false,
            s_popisom: true,
        }
    }

    pub fn popis(&self) -> &PopisFotky {
        &self.popis
    }

    pub fn prezentacia(&self) -> bool {
        self.prezentacia
    }

    /// Na obrazovke je fotka terajšieho popisu (prezentácia počíta čas až od nej).
    pub fn ma_obraz(&self) -> bool {
        self.aktualny && self.obraz.is_some()
    }

    fn prepni_prezentaciu(&mut self) -> OdozvaFotky {
        self.prezentacia = !self.prezentacia;
        self.s_popisom = true;
        OdozvaFotky { prikaz: Some(PrikazFotky::Prezentacia(self.prezentacia)), prekresli: true }
    }

    fn zastav(&mut self) -> bool {
        std::mem::replace(&mut self.prezentacia, false)
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostFotky) -> OdozvaFotky {
        let prikaz = |p| OdozvaFotky { prikaz: Some(p), prekresli: false };
        match u {
            UdalostFotky::Kluc(k) => match k {
                Kluc::Ok => self.prepni_prezentaciu(),
                Kluc::Vpravo | Kluc::Dole | Kluc::StranaDole => prikaz(PrikazFotky::Posun(1)),
                Kluc::Vlavo | Kluc::Hore | Kluc::StranaHore => prikaz(PrikazFotky::Posun(-1)),
                Kluc::Zaciatok => prikaz(PrikazFotky::Prva),
                Kluc::Koniec => prikaz(PrikazFotky::Posledna),
                // Späť počas prezentácie ju len zastaví (fotka ostáva), druhé Späť zavrie
                Kluc::Spat if self.zastav() => {
                    self.s_popisom = true;
                    OdozvaFotky { prikaz: Some(PrikazFotky::Prezentacia(false)), prekresli: true }
                }
                Kluc::Spat => prikaz(PrikazFotky::Zavriet),
                _ => OdozvaFotky::default(),
            },
            UdalostFotky::Prehraj => self.prepni_prezentaciu(),
            UdalostFotky::Popis(p) => {
                if p == self.popis && self.aktualny {
                    return OdozvaFotky::default();
                }
                self.popis = p;
                self.aktualny = false;
                self.chyba = None;
                // popis novej fotky sa ukáže hneď (mimo prezentácie), obraz ostáva predošlý
                OdozvaFotky { prikaz: None, prekresli: self.s_popisom && !self.prezentacia }
            }
            UdalostFotky::Obraz(o) => {
                self.obraz = Some(o);
                self.aktualny = true;
                self.chyba = None;
                // ďalšia fotka prezentácie je už bez riadku „Prezentácia beží“
                if self.prezentacia {
                    self.s_popisom = false;
                }
                OdozvaFotky { prikaz: None, prekresli: true }
            }
            UdalostFotky::Chyba(c) => {
                self.obraz = None;
                self.aktualny = true;
                self.chyba = Some(c);
                OdozvaFotky { prikaz: None, prekresli: true }
            }
            UdalostFotky::Dalsia if self.prezentacia => prikaz(PrikazFotky::Posun(1)),
            UdalostFotky::Dalsia => OdozvaFotky::default(),
        }
    }

    /// Text riadku popisu: „12 / 132 · meno · 12. 8. 2026“.
    pub fn text_popisu(&self, j: Jazyk) -> String {
        let p = &self.popis;
        let mut casti = Vec::new();
        if p.pocet > 0 {
            casti.push(texty::text_s(
                j,
                "lyra.poradie",
                &[("i", &p.poradie.to_string()), ("n", &p.pocet.to_string())],
            ));
        }
        if !p.nazov.trim().is_empty() {
            casti.push(p.nazov.trim().to_string());
        }
        if let Some((r, m, d)) = p.datum {
            casti.push(orchidea_lokalizacia::datum_cislami(i32::from(r), m, d, j));
        }
        casti.join(" · ")
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (st, j) = (&self.stupnica, v.jazyk);
        let w_plochy = st.sirka_plochy;
        let mut k = Kreslic::novy(w_plochy, H, mierka, 0x000000);
        if let Some(o) = self.obraz.as_ref().filter(|o| o.w > 0 && o.h > 0) {
            // fotka je pripravená v obrazových bodoch obrazovky – 1 : 1, v strede
            let (w, h) = (o.w as f32 / mierka, o.h as f32 / mierka);
            let m = (w_plochy / w).min(H / h).min(1.0);
            let (w, h) = (w * m, h * m);
            let x = ((w_plochy - w) / 2.0 * mierka).round() / mierka;
            let y = ((H - h) / 2.0 * mierka).round() / mierka;
            k.obraz(&o.body, o.w, o.h, x, y, w, h, 0.0);
        }
        let biela = 0xF2F2F2;
        if let Some(c) = self.chyba {
            let kluc = match c {
                ChybaFotky::Nezobrazitelna => "lyra.fotka.chyba",
                ChybaFotky::Privelka => "lyra.fotka.velka",
            };
            let sirka = w_plochy - 2.0 * st.okraj_x();
            let riadky = prvky_tv::zalom(&k, texty::text(j, kluc), sirka, st.text);
            let mut z = H / 2.0 - (riadky.len() as f32 - 1.0) * rozstup_riadkov(st.text) / 2.0;
            for r in &riadky {
                k.text_v_strede(&skrat(&k, r, sirka, st.text), st.okraj_x(), sirka, z, st.text, biela);
                z += rozstup_riadkov(st.text);
            }
        }
        if !self.s_popisom {
            return k;
        }
        // spodný riadok: popis vľavo a nápoveda vpravo; keď sa vedľa seba nezmestia (veľké písmo), nápoveda je vo
        // vlastnom riadku pod popisom – kto potrebuje veľké písmo, potrebuje aj nápovedu
        let z = H - st.okraj_y() + DOLE * st.popis.velkost;
        let sirka = w_plochy - 2.0 * st.okraj_x();
        let napoveda = texty::text(
            j,
            if self.prezentacia { "lyra.napoveda.prezentacia" } else { "lyra.napoveda.fotka" },
        );
        let wn = k.sirka(napoveda, st.popis);
        let popis = self.text_popisu(j);
        let vedla = wn <= if popis.is_empty() { sirka } else { sirka * 0.5 };
        let z_popisu = if vedla || popis.is_empty() { z } else { z - rozstup_riadkov(st.popis) };
        // pás pod textom: tmavá clona cez spodok fotky (text je čitateľný na každej fotke)
        let hore = z_popisu - HORE * st.popis.velkost - st.rozmer(16.0);
        k.clona(0.0, hore, w_plochy, H - hore, 0x000000, 190);
        if vedla {
            k.text_vpravo(napoveda, w_plochy - st.okraj_x(), z, st.popis, 0xC8C8C8);
        } else {
            k.text(&skrat(&k, napoveda, sirka, st.popis), st.okraj_x(), z, st.popis, 0xC8C8C8);
        }
        if !popis.is_empty() {
            let w = if vedla { sirka - wn - st.rozmer(32.0) } else { sirka };
            k.text(&skrat(&k, &popis, w.max(0.0), st.popis), st.okraj_x(), z_popisu, st.popis, biela);
        }
        k
    }
}
