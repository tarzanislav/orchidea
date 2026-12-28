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

/// Rozloženie úlohy na obrazovke.
struct RozlozenieUlohy {
    rez_z: Rez,
    zadanie: Vec<String>,
    rez_o: Rez,
    /// riadky každej viditeľnej odpovede
    odpovede: Vec<Vec<String>>,
    /// indexy viditeľných odpovedí
    viditelne: Vec<usize>,
    stlpce: usize,
    vysky_radov: Vec<f32>,
    preco: Vec<String>,
    spolu: f32,
    /// medzera medzi radmi odpovedí a pod zadaním (tesné rozloženie má menšie)
    medzera: f32,
    medzera_zad: f32,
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

/// Najviac tímov v tímovom režime.
pub const NAJVIAC_TIMOV: usize = 4;
/// Farby tímov podľa farebných tlačidiel ovládača (červená = tím 1, zelená, žltá, modrá – H421); na obrazovke
/// vždy aj s číslom tímu (farba nikdy sama, WCAG 1.4.1).
pub const FARBY_TIMOV: [u32; NAJVIAC_TIMOV] = [0xE0605A, 0x4FB06E, 0xE0C04F, 0x5A8AE0];

/// **Tímový režim bez telefónov** (kap. 3.3, bod 4): tímy odpovedajú nahlas alebo kartičkou A–D, učiteľ OK ukáže
/// správnu odpoveď a číslicami 1–4 dá bod tímom, ktoré mali pravdu. Nič sa neukladá.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Timy {
    pocet: usize,
    body: [u32; NAJVIAC_TIMOV],
    /// body v tejto otázke (pripočítajú sa pri prechode na ďalšiu)
    teraz: [bool; NAJVIAC_TIMOV],
}

/// Kvíz s pevným počtom úloh.
#[derive(Clone, Debug)]
pub struct Kviz {
    stupnica: StupnicaTv,
    ramec: Ramec,
    profil: Profil,
    nazov: String,
    pravidla: String,
    ulohy: Vec<Uloha>,
    poradie: usize,
    zamerana: usize,
    zvolena: Option<usize>,
    skore: Skore,
    casovac: Casovac,
    cas_kola_ms: u32,
    volba_casu: VolbaCasu,
    timy: Option<Timy>,
}

impl Kviz {
    /// Kvíz hry s menom a pravidlami (hotové texty – vstavaná hra alebo sada učiteľa), úlohami a časom kola
    /// (ms pri normálnom čase).
    pub fn novy(
        st: StupnicaTv,
        nazov: String,
        pravidla: String,
        ulohy: Vec<Uloha>,
        profil: Profil,
        cas_kola_ms: u32,
        volba_casu: VolbaCasu,
    ) -> Kviz {
        Kviz {
            stupnica: st,
            ramec: Ramec::novy(st),
            profil,
            nazov,
            pravidla,
            ulohy,
            poradie: 0,
            zamerana: 0,
            zvolena: None,
            skore: Skore::default(),
            casovac: Casovac::novy(cas_kola_ms, volba_casu, profil.cas_povoleny()),
            cas_kola_ms,
            volba_casu,
            timy: None,
        }
    }

    /// Tímový kvíz bez telefónov: bez času (tempo dáva učiteľ), 2 tímy (na úvode vľavo/vpravo 2–4).
    pub fn timovy(st: StupnicaTv, nazov: String, pravidla: String, ulohy: Vec<Uloha>) -> Kviz {
        let mut k = Kviz::novy(st, nazov, pravidla, ulohy, Profil::Zaklad, 0, VolbaCasu::Vypnuty);
        k.timy = Some(Timy { pocet: 2, body: [0; NAJVIAC_TIMOV], teraz: [false; NAJVIAC_TIMOV] });
        k
    }

    /// Body tímov (tímový režim), inak prázdne.
    pub fn body_timov(&self) -> Vec<u32> {
        self.timy.as_ref().map_or(Vec::new(), |t| t.body[..t.pocet].to_vec())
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

    /// Stĺpce odpovedí: 2 × 2 pri štyroch krátkych odpovediach, inak pod sebou (dlhé odpovede sa neorežú).
    pub fn stlpce(&self) -> usize {
        let Some(u) = self.uloha() else { return 1 };
        if u.moznosti.len() != 4 {
            return 1;
        }
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
        let sirka = st.sirka_plochy - 2.0 * st.okraj_x();
        let w_odp = (sirka - r(24.0)) / 2.0;
        // miesto pre tvar a písmeno vľavo (ako pri kreslení), rezerva na ✓
        let miesto = w_odp
            - r(24.0)
            - 2.0 * r(26.0)
            - r(16.0)
            - k.sirka("D", st.text)
            - r(16.0)
            - r(24.0)
            - k.sirka(" ✓", st.text);
        if u.moznosti.iter().all(|m| k.sirka(m, st.text) <= miesto) { 2 } else { 1 }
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
        let stlpce = self.stlpce();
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
            Odozva::Hra(k) if self.timy.is_some() => self.kluc_timov(k, &mut o),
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

    /// Kláves tímového režimu: úvod vľavo/vpravo počet tímov, kolo OK = ukázať správnu odpoveď, vyhodnotenie
    /// 1–4 = bod tímu (znova = späť), OK = ďalšia otázka; výsledok OK = znova od nuly.
    fn kluc_timov(&mut self, k: Kluc, o: &mut OdozvaKvizu) {
        let faza = self.ramec.faza();
        let n = self.ulohy.len();
        let Some(t) = self.timy.as_mut() else { return };
        match (faza, k) {
            (Faza::Uvod, Kluc::Vlavo) if t.pocet > 2 => {
                t.pocet -= 1;
                o.prekreslit = true;
            }
            (Faza::Uvod, Kluc::Vpravo) if t.pocet < NAJVIAC_TIMOV => {
                t.pocet += 1;
                o.prekreslit = true;
            }
            (Faza::Uvod, Kluc::Ok) if n > 0 => {
                self.nove_kolo();
                o.prekreslit = true;
            }
            (Faza::Kolo, Kluc::Ok) => {
                self.zvolena = None;
                self.ramec.nastav_fazu(Faza::Vyhodnotenie);
                o.prekreslit = true;
            }
            (Faza::Vyhodnotenie, Kluc::Cislica(c)) if (1..=t.pocet as u8).contains(&c) => {
                let i = usize::from(c - 1);
                t.teraz[i] = !t.teraz[i];
                o.zvuk = t.teraz[i].then_some(ZvukKvizu::Spravne);
                o.prekreslit = true;
            }
            (Faza::Vyhodnotenie, Kluc::Ok) => {
                for (b, &z) in t.body.iter_mut().zip(&t.teraz) {
                    *b += u32::from(z);
                }
                t.teraz = [false; NAJVIAC_TIMOV];
                self.poradie += 1;
                if self.poradie >= n {
                    self.ramec.nastav_fazu(Faza::Vysledok);
                    o.zvuk = Some(ZvukKvizu::Koniec);
                } else {
                    self.nove_kolo();
                }
                o.prekreslit = true;
            }
            (Faza::Vysledok, Kluc::Ok) => {
                t.body = [0; NAJVIAC_TIMOV];
                self.poradie = 0;
                self.nove_kolo();
                o.prekreslit = true;
            }
            _ => {}
        }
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
        let napoveda_kluc = match (faza, self.timy.is_some()) {
            (Faza::Uvod, false) => "hry.kviz.napoveda_uvod",
            (Faza::Kolo, false) => "hry.kviz.napoveda_kolo",
            (Faza::Vyhodnotenie, false) => "hry.kviz.napoveda_vyhodnotenie",
            (Faza::Vysledok, _) => "hry.kviz.napoveda_vysledok",
            (Faza::Uvod, true) => "hry.timy.napoveda_uvod",
            (Faza::Kolo, true) => "hry.timy.napoveda_kolo",
            (Faza::Vyhodnotenie, true) => "hry.timy.napoveda_vyhodnotenie",
        };
        let napoveda = skrat(&k, texty::text(j, napoveda_kluc), sirka, st.popis);
        k.text_v_strede(&napoveda, x, sirka, z_napovedy, st.popis, druhy);
        let mut dole = z_napovedy - HORE * st.popis.velkost - r(24.0);
        // pás tímov nad nápovedou (tímový režim, mimo úvodu a výsledku)
        if let Some(tm) = &self.timy
            && matches!(faza, Faza::Kolo | Faza::Vyhodnotenie)
        {
            let h_pasu = rozstup_riadkov(st.text) + r(16.0);
            let y_pasu = dole - h_pasu;
            let medzera = r(16.0);
            let w_bunky = (sirka - (tm.pocet as f32 - 1.0) * medzera) / tm.pocet as f32;
            for (i, &f) in FARBY_TIMOV.iter().enumerate().take(tm.pocet) {
                let xb = x + i as f32 * (w_bunky + medzera);
                k.obdlznik(xb, y_pasu, w_bunky, h_pasu, r(12.0), zmiesaj(pozadie, f, 70));
                if tm.teraz[i] {
                    k.ram(xb, y_pasu, w_bunky, h_pasu, r(12.0), r(4.0), f);
                }
                let mut popis = texty::text(j, "hry.timy.tim")
                    .replace("{n}", &(i + 1).to_string())
                    .replace("{body}", &tm.body[i].to_string());
                if tm.teraz[i] {
                    popis.push_str(" +1");
                }
                let s = skrat(&k, &popis, w_bunky - r(24.0), st.text);
                k.text_v_strede(&s, xb, w_bunky, y_pasu + r(8.0) + HORE * st.text.velkost, st.text, text);
            }
            dole = y_pasu - r(16.0);
        }
        // hlavička: názov hry, vpravo poradie a body
        let mut y = st.okraj_y();
        let (i, n) = self.pozicia();
        let vpravo = match faza {
            Faza::Kolo | Faza::Vyhodnotenie if self.timy.is_some() => format!("{} / {n}", (i + 1).min(n)),
            Faza::Uvod | Faza::Vysledok if self.timy.is_some() => {
                texty::text(j, "hry.timy.rezim").to_string()
            }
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
        let nazov = skrat(&k, &self.nazov, sirka - w_vpravo, st.text);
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
                for riadok in zalom(&k, &self.pravidla, sirka, st.text) {
                    if y + rozstup_riadkov(st.text) > dole {
                        break;
                    }
                    k.text(&riadok, x, zakladna(y, st.text), st.text, text);
                    y += rozstup_riadkov(st.text);
                }
                if let Some(tm) = &self.timy
                    && y + rozstup_riadkov(st.text) + r(16.0) <= dole
                {
                    y += r(16.0);
                    let s = texty::text(j, "hry.timy.pocet").replace("{n}", &tm.pocet.to_string());
                    let s = skrat(&k, &s, sirka, st.text);
                    k.text(&s, x, zakladna(y, st.text), st.text, zmiesaj(pozadie, t.akcent_v_texte, 230));
                }
            }
            Faza::Vysledok if self.timy.is_some() => {
                let tm = self.timy.as_ref().expect("tímy");
                let mut poradie: Vec<usize> = (0..tm.pocet).collect();
                poradie.sort_by(|&a, &b| tm.body[b].cmp(&tm.body[a]).then(a.cmp(&b)));
                let najviac = tm.body[poradie[0]];
                let vitazi: Vec<String> =
                    poradie.iter().filter(|&&i| tm.body[i] == najviac).map(|i| (i + 1).to_string()).collect();
                let nadpis = if vitazi.len() == tm.pocet {
                    texty::text(j, "hry.timy.remiza").to_string()
                } else {
                    texty::text(j, "hry.timy.vitaz").replace("{n}", &vitazi.join(", "))
                };
                let p = skrat(&k, &nadpis, sirka, st.nadpis);
                k.text(&p, x, zakladna(y, st.nadpis), st.nadpis, text);
                y += rozstup_riadkov(st.nadpis) + r(16.0);
                // stĺpce bodov (trvalé, bez animácie), farba + číslo tímu
                let h_riadku = rozstup_riadkov(st.text) + r(12.0);
                let w_popisu = k.sirka("4. 00", st.text) + k.sirka(texty::text(j, "hry.timy.tim"), st.text);
                for (miesto, &i) in poradie.iter().enumerate() {
                    if y + h_riadku > dole {
                        break;
                    }
                    let popis = format!(
                        "{}. {}",
                        miesto + 1,
                        texty::text(j, "hry.timy.tim")
                            .replace("{n}", &(i + 1).to_string())
                            .replace("{body}", &tm.body[i].to_string())
                    );
                    k.text(&popis, x, zakladna(y + r(6.0), st.text), st.text, text);
                    let xs = x + w_popisu + r(24.0);
                    let w_max = (x + sirka - xs).max(0.0);
                    let w = if najviac == 0 { 0.0 } else { w_max * tm.body[i] as f32 / najviac as f32 };
                    k.obdlznik(
                        xs,
                        y + r(6.0),
                        w_max,
                        h_riadku - r(12.0),
                        r(8.0),
                        zmiesaj(pozadie, 0xFFFFFF, 22),
                    );
                    if w > 0.5 {
                        k.obdlznik(xs, y + r(6.0), w, h_riadku - r(12.0), r(8.0), FARBY_TIMOV[i]);
                    }
                    y += h_riadku + r(8.0);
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

    /// Rozloženie úlohy: najväčšie písmo, pri ktorom sa celá úloha zmestí bez orezania. Postupne: zadanie titul →
    /// nadpis → text; odpovede dva riadky → jeden; pri vyhodnotení len správna a zvolená odpoveď; odpovede menším
    /// rezom (popis). Keď nič nestačí, posledná (najmenšia) možnosť s „…“.
    fn rozloz(&self, k: &Kreslic, u: &Uloha, vyska: f32) -> RozlozenieUlohy {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let sirka = st.sirka_plochy - 2.0 * st.okraj_x();
        let vyhodnotenie = self.ramec.faza() == Faza::Vyhodnotenie;
        let stlpce = self.stlpce();
        let medzera = r(24.0);
        let w_odp = (sirka - (stlpce as f32 - 1.0) * medzera) / stlpce as f32;
        let znacka = |i: usize| {
            if vyhodnotenie && i == u.spravna {
                " ✓"
            } else if vyhodnotenie && self.zvolena == Some(i) {
                " ✗"
            } else {
                ""
            }
        };
        let riadky = |t: &str, w: f32, rez: Rez, n: usize| -> (Vec<String>, bool) {
            let mut v = zalom(k, t, w, rez);
            let orez = v.len() > n;
            if orez {
                v.truncate(n);
                if let Some(p) = v.last_mut() {
                    *p = skrat(k, &format!("{p}…"), w, rez);
                }
            }
            (v, orez)
        };
        let vsetky: Vec<usize> = (0..u.moznosti.len()).collect();
        let len_dolezite: Vec<usize> =
            vsetky.iter().copied().filter(|&i| i == u.spravna || self.zvolena == Some(i)).collect();
        let mut kandidati: Vec<(Rez, usize, Rez, usize, Vec<usize>)> = Vec::new();
        for (rez_z, n_z) in [(st.titul, 2usize), (st.nadpis, 3), (st.text, 4)] {
            for (rez_o, n_o) in [(st.text, 2usize), (st.text, 1)] {
                kandidati.push((rez_z, n_z, rez_o, n_o, vsetky.clone()));
            }
        }
        if vyhodnotenie {
            for (rez_z, n_z) in [(st.text, 4usize), (st.text, 6)] {
                kandidati.push((rez_z, n_z, st.text, 2, len_dolezite.clone()));
            }
        }
        for n_o in [2usize, 1] {
            kandidati.push((
                st.text,
                6,
                st.popis,
                n_o,
                if vyhodnotenie { len_dolezite.clone() } else { vsetky.clone() },
            ));
        }
        if vyhodnotenie {
            // najväčšie písmo na malom televízore: pri vyhodnotení stačí správna odpoveď a vysvetlenie
            for n_o in [2usize, 1] {
                kandidati.push((st.text, 6, st.popis, n_o, vec![u.spravna]));
            }
        }
        // tesné okraje (veľké písmo na malom televízore): posledné štyri kandidáty ešte raz bez vzduchu
        let tesne_od = kandidati.len();
        let tesne: Vec<_> = kandidati[kandidati.len().saturating_sub(4)..].to_vec();
        kandidati.extend(tesne);
        let mut posledne = None;
        for (c, (rez_z, n_z, rez_o, n_o, viditelne)) in kandidati.into_iter().enumerate() {
            let tesny = c >= tesne_od;
            let (pad, medzera, medzera_zad) =
                if tesny { (r(8.0), r(8.0), r(8.0)) } else { (r(28.0), medzera, r(24.0)) };
            let (zadanie, orez_z) = riadky(&u.zadanie, sirka, rez_z, n_z);
            let stl = if viditelne.len() == u.moznosti.len() { stlpce } else { 1 };
            let w = if stl == stlpce { w_odp } else { sirka };
            let rr = r(26.0).min(rozstup_riadkov(rez_o) * 0.3);
            let w_textu = w - r(24.0) - 2.0 * rr - r(16.0) - k.sirka("D", rez_o) - r(16.0) - r(24.0);
            let mut orez = orez_z;
            let odpovede: Vec<Vec<String>> = viditelne
                .iter()
                .map(|&i| {
                    let (v, o) = riadky(&format!("{}{}", u.moznosti[i], znacka(i)), w_textu, rez_o, n_o);
                    orez |= o;
                    v
                })
                .collect();
            let rady = viditelne.len().div_ceil(stl);
            let vysky_radov: Vec<f32> = (0..rady)
                .map(|rad| {
                    let n =
                        (0..stl).filter_map(|c| odpovede.get(rad * stl + c)).map(Vec::len).max().unwrap_or(1);
                    n as f32 * rozstup_riadkov(rez_o) + pad
                })
                .collect();
            let (preco, orez_p) = if vyhodnotenie && !u.preco.is_empty() {
                riadky(&u.preco, sirka, st.text, 3)
            } else {
                (Vec::new(), false)
            };
            orez |= orez_p;
            let spolu = zadanie.len() as f32 * rozstup_riadkov(rez_z)
                + medzera_zad
                + vysky_radov.iter().sum::<f32>()
                + (rady as f32 - 1.0).max(0.0) * medzera
                + if preco.is_empty() {
                    0.0
                } else {
                    medzera_zad + preco.len() as f32 * rozstup_riadkov(st.text)
                };
            let roz = RozlozenieUlohy {
                rez_z,
                zadanie,
                rez_o,
                odpovede,
                viditelne,
                stlpce: stl,
                vysky_radov,
                preco,
                spolu,
                medzera,
                medzera_zad,
            };
            if !orez && spolu <= vyska {
                return roz;
            }
            posledne = Some(roz);
        }
        // posledná záchrana: skrátiť vysvetlenie a zadanie tak, aby sa zmestili (riadok končí „…“)
        let mut roz = posledne.expect("aspoň jedna možnosť rozloženia");
        let skrat_riadky = |v: &mut Vec<String>, rez: Rez| {
            v.pop();
            if let Some(p) = v.last_mut() {
                *p = skrat(k, &format!("{p}…"), sirka, rez);
            }
        };
        while roz.spolu > vyska && (roz.preco.len() > 1 || roz.zadanie.len() > 1) {
            if roz.preco.len() > 1 {
                skrat_riadky(&mut roz.preco, st.text);
                roz.spolu -= rozstup_riadkov(st.text);
            } else {
                skrat_riadky(&mut roz.zadanie, roz.rez_z);
                roz.spolu -= rozstup_riadkov(roz.rez_z);
            }
        }
        roz
    }

    fn kresli_ulohu(&self, k: &mut Kreslic, v: &Vzhlad, u: &Uloha, hore: f32, dole: f32) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let pozadie = zmiesaj(0x000000, t.okolie, 120);
        let text = zmiesaj(pozadie, 0xFFFFFF, 225);
        let druhy = zmiesaj(pozadie, 0xFFFFFF, 160);
        let x = st.okraj_x();
        let sirka = st.sirka_plochy - 2.0 * x;
        let vyhodnotenie = self.ramec.faza() == Faza::Vyhodnotenie;
        let roz = self.rozloz(k, u, dole - hore);
        // blok v strede voľnej výšky; rady odpovedí môžu byť vyššie (do 140 bodov), ak je miesto
        let navyse = ((dole - hore - roz.spolu) / roz.vysky_radov.len().max(1) as f32)
            .clamp(0.0, (r(140.0) - roz.vysky_radov.iter().cloned().fold(0.0, f32::max)).max(0.0));
        let spolu = roz.spolu + navyse * roz.vysky_radov.len() as f32;
        let mut y = hore + ((dole - hore - spolu) / 2.0).max(0.0);
        for riadok in &roz.zadanie {
            k.text_v_strede(riadok, x, sirka, y + HORE * roz.rez_z.velkost, roz.rez_z, text);
            y += rozstup_riadkov(roz.rez_z);
        }
        y += roz.medzera_zad;
        let medzera = roz.medzera;
        let stl = roz.stlpce;
        let w_odp = (sirka - (stl as f32 - 1.0) * medzera) / stl as f32;
        let tvary = [
            super::klaviatura::Tvar::Kruh,
            super::klaviatura::Tvar::Trojuholnik,
            super::klaviatura::Tvar::Stvorec,
            super::klaviatura::Tvar::Kosostvorec,
        ];
        let rez_o = roz.rez_o;
        let rr = r(26.0).min(rozstup_riadkov(rez_o) * 0.3);
        for (poradie, &i) in roz.viditelne.iter().enumerate() {
            let (sx, rad) = (poradie % stl, poradie / stl);
            let v_radu = roz.vysky_radov[rad] + navyse;
            let xo = x + sx as f32 * (w_odp + medzera);
            let yo = y + (0..rad).map(|q| roz.vysky_radov[q] + navyse + medzera).sum::<f32>();
            let spravna = vyhodnotenie && i == u.spravna;
            let plocha =
                if spravna { zmiesaj(pozadie, t.uspech, 70) } else { zmiesaj(pozadie, 0xFFFFFF, 22) };
            k.obdlznik(xo, yo, w_odp, v_radu, r(14.0), plocha);
            if (!vyhodnotenie && i == self.zamerana && self.timy.is_none()) || spravna {
                k.ram(
                    xo,
                    yo,
                    w_odp,
                    v_radu,
                    r(14.0),
                    r(4.0),
                    if spravna { t.uspech } else { t.akcent_v_texte },
                );
            }
            let riadky = &roz.odpovede[poradie];
            let v_textu = riadky.len() as f32 * rozstup_riadkov(rez_o);
            let y_textu = yo + (v_radu - v_textu) / 2.0;
            let xt = xo + r(24.0) + rr;
            super::klaviatura::kresli_tvar(
                k,
                tvary[i % 4],
                xt,
                y_textu + rozstup_riadkov(rez_o) / 2.0,
                rr,
                druhy,
            );
            let zx = xt + rr + r(16.0);
            let zak = y_textu + HORE * rez_o.velkost;
            let zx = k.text(PISMENA[i % 4], zx, zak, rez_o, druhy) + r(16.0);
            for (n, riadok) in riadky.iter().enumerate() {
                k.text(riadok, zx, zak + n as f32 * rozstup_riadkov(rez_o), rez_o, text);
            }
        }
        if !roz.preco.is_empty() {
            let mut yp = y
                + roz.vysky_radov.iter().map(|h| h + navyse).sum::<f32>()
                + (roz.vysky_radov.len() as f32 - 1.0) * medzera
                + roz.medzera_zad;
            for riadok in &roz.preco {
                k.text(riadok, x, yp + HORE * st.text.velkost, st.text, druhy);
                yp += rozstup_riadkov(st.text);
            }
        }
    }

    pub fn kresli_pauzu(&self, v: &Vzhlad, mierka: f32) -> Option<Kreslic> {
        self.ramec.kresli_pauzu(v, mierka)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};

    fn ulohy(n: usize) -> Vec<Uloha> {
        (0..n)
            .map(|i| Uloha {
                zadanie: format!("Otázka {i}"),
                moznosti: vec!["a".into(), "b".into(), "c".into(), "d".into()],
                spravna: i % 4,
                preco: "Lebo.".into(),
            })
            .collect()
    }

    #[test]
    fn timovy_rezim_bez_telefonov() {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
        let mut k = Kviz::timovy(st, "Tímy".into(), "Pravidlá".into(), ulohy(3));
        let j = Jazyk::Sk;
        // úvod: počet tímov 2–4
        k.kluc(Kluc::Vlavo, j);
        assert_eq!(k.body_timov().len(), 2, "najmenej 2");
        for _ in 0..5 {
            k.kluc(Kluc::Vpravo, j);
        }
        assert_eq!(k.body_timov(), [0, 0, 0, 0], "najviac 4");
        k.kluc(Kluc::Vlavo, j);
        k.kluc(Kluc::Ok, j);
        assert_eq!(k.faza(), Faza::Kolo);
        assert!(!k.potrebuje_tiky(), "bez času – tempo dáva učiteľ");
        // číslica v kole nič nevyberie, OK ukáže správnu odpoveď
        k.kluc(Kluc::Cislica(2), j);
        assert_eq!(k.faza(), Faza::Kolo);
        k.kluc(Kluc::Ok, j);
        assert_eq!(k.faza(), Faza::Vyhodnotenie);
        assert_eq!(k.skore().spravne + k.skore().nespravne, 0, "osobné skóre sa v tímoch nepočíta");
        // body tímom 1 a 3, tím 2 dostane a stratí (oprava omylu), tím 4 neexistuje
        k.kluc(Kluc::Cislica(1), j);
        k.kluc(Kluc::Cislica(3), j);
        k.kluc(Kluc::Cislica(2), j);
        k.kluc(Kluc::Cislica(2), j);
        k.kluc(Kluc::Cislica(4), j);
        k.kluc(Kluc::Ok, j);
        assert_eq!(k.body_timov(), [1, 0, 1]);
        k.kluc(Kluc::Ok, j);
        k.kluc(Kluc::Cislica(3), j);
        k.kluc(Kluc::Ok, j);
        k.kluc(Kluc::Ok, j);
        k.kluc(Kluc::Ok, j);
        assert_eq!(k.faza(), Faza::Vysledok);
        assert_eq!(k.body_timov(), [1, 0, 2]);
        // kreslenie všetkých fáz
        let v = Vzhlad {
            tema: &orchidea_vzhlad::tema::NOC,
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: j,
        };
        k.kresli(&v, 0.5);
        k.kluc(Kluc::Ok, j);
        assert_eq!((k.faza(), k.body_timov()), (Faza::Kolo, vec![0, 0, 0]), "znova od nuly");
        k.kresli(&v, 0.5);
        k.kluc(Kluc::Ok, j);
        k.kluc(Kluc::Cislica(1), j);
        k.kresli(&v, 0.5);
        // pauza funguje ako v každej hre
        assert!(k.kluc(Kluc::Spat, j).prekreslit);
        assert!(k.kresli_pauzu(&v, 0.5).is_some());
    }
}
