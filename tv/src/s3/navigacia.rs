//! **Bočný panel servera médií** (predstava vlastníka 6. 12., A 7455574613, 7455579234): zvislý sklenený panel
//! vľavo s položkami **Domov · Filmy · Seriály · Moje zoznamy · Hľadať**, oddelene **Nastavenia** a dole
//! **Odhlásiť**. Položka = tenká čiarová ikona a krátky text; **aktívna** (obrazovka, ktorá je otvorená) má ikonu
//! a text v akcente témy a tmavšiu akcentovú „pilulku“ cez celú šírku; **zameraná** akcentovú plochu a rámik ako
//! ostatné prvky TV. Vlastný dizajn ORCHIDEE – z webovej aplikácie len rozloženie a princíp.
//!
//! Panel sa kreslí **nad** obrazovku S3 (`kresli_na`): hostiteľ ho otvorí klávesom Ponuka (alebo ◀ na ľavom okraji
//! obrazovky), obsah vpravo sa stlmí. Šípky hore a dole, OK = otvoriť položku (`PrikazNavigacie::Otvor`), ▶ alebo
//! Späť = zavrieť. Myš: kurzor nad položkou = zameranie, klik = otvoriť, klik mimo panela = zavrieť. Šírka podľa
//! stupnice TV a najdlhšieho textu (každý jazyk), výška položiek tak, aby sa zmestili aj pri najväčšom písme.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::{Kluc, Mys};
use orchidea_pismo::{DOLE, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv;

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Položka panela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolozkaNavigacie {
    Domov,
    Filmy,
    Serialy,
    MojeZoznamy,
    /// **H172 (vlastník 9. 12., bod 4):** Obľúbené – zoznam obľúbených servera S3 (pozreté sa skryjú)
    Oblubene,
    /// H121: náhodný titul podľa filtrov náhodného výberu (akcia – len ľavé menu)
    NahodnyVyber,
    /// H121: panel filtrov náhodného výberu (podpoložka menším písmom pod Náhodným výberom – len ľavé menu)
    FiltreNahodneho,
    Hladat,
    /// **H206 (vlastník 10. 12. 19:34):** tematický zoznam – index v práve platných tematických zoznamoch relácie
    /// (nadpis z pravidla, tučne; len ľavé menu – blok pod Hľadať)
    Tematicky(u8),
    Nastavenia,
    Odhlasit,
}

impl PolozkaNavigacie {
    /// Položky v poradí zhora (Odhlásiť je dole, oddelene).
    pub const VSETKY: [PolozkaNavigacie; 7] = [
        PolozkaNavigacie::Domov,
        PolozkaNavigacie::Filmy,
        PolozkaNavigacie::Serialy,
        PolozkaNavigacie::MojeZoznamy,
        PolozkaNavigacie::Hladat,
        PolozkaNavigacie::Nastavenia,
        PolozkaNavigacie::Odhlasit,
    ];

    fn kluc(self) -> &'static str {
        match self {
            PolozkaNavigacie::Domov => "s3.nav.domov",
            PolozkaNavigacie::Filmy => "s3.kniznica.filmy",
            PolozkaNavigacie::Serialy => "s3.kniznica.serialy",
            PolozkaNavigacie::MojeZoznamy => "s3.zoznamy.nadpis",
            PolozkaNavigacie::Oblubene => "menu.oblubene",
            PolozkaNavigacie::NahodnyVyber => "s3.kniznica.nahodne",
            PolozkaNavigacie::FiltreNahodneho => "s3.kniznica.filtre",
            PolozkaNavigacie::Hladat => "s3.kniznica.hladat",
            PolozkaNavigacie::Tematicky(_) => "s3.tematicke.nadpis",
            PolozkaNavigacie::Nastavenia => "s3.nastavenia.nadpis",
            PolozkaNavigacie::Odhlasit => "s3.nav.odhlasit",
        }
    }

    fn ikona(self) -> Ikona {
        match self {
            PolozkaNavigacie::Domov => Ikona::Domov,
            PolozkaNavigacie::Filmy => Ikona::Film,
            PolozkaNavigacie::Serialy => Ikona::Serial,
            PolozkaNavigacie::MojeZoznamy => Ikona::Zoznam,
            PolozkaNavigacie::Oblubene => Ikona::Hviezda,
            PolozkaNavigacie::NahodnyVyber => Ikona::Nahodne,
            PolozkaNavigacie::FiltreNahodneho => Ikona::Upravy,
            PolozkaNavigacie::Hladat => Ikona::Hladat,
            PolozkaNavigacie::Tematicky(_) => Ikona::Zoznam,
            PolozkaNavigacie::Nastavenia => Ikona::Nastavenia,
            PolozkaNavigacie::Odhlasit => Ikona::Dozadu,
        }
    }
}

/// **H121:** položky ľavého menu S3 v poradí zhora: blok Domov · Filmy · Seriály · Moje zoznamy, samostatný blok
/// **Náhodný výber** s podpoložkou **Filtre** (vlastník 8. 12. 21:01), blok Hľadať, dole Nastavenia a Odhlásiť.
pub const POLOZKY_MENU: [PolozkaNavigacie; 10] = [
    PolozkaNavigacie::Domov,
    PolozkaNavigacie::Filmy,
    PolozkaNavigacie::Serialy,
    PolozkaNavigacie::MojeZoznamy,
    PolozkaNavigacie::Oblubene,
    PolozkaNavigacie::NahodnyVyber,
    PolozkaNavigacie::FiltreNahodneho,
    PolozkaNavigacie::Hladat,
    PolozkaNavigacie::Nastavenia,
    PolozkaNavigacie::Odhlasit,
];

/// **Ľavé menu servera médií** (spoločné `LaveMenu` ako IPTV a Doplnky – vlastník 6. 12. 14:08): Domov · Filmy
/// · Seriály · Moje zoznamy, Náhodný výber s Filtrami (H121), Hľadať, dole Nastavenia a Odhlásiť, prepínač ikony /
/// názvy. Obrazovky S3 (domov, knižnica, Moje zoznamy) dostanú `nastav_lavy_okraj(menu.sirka())`; tento panel
/// (`NavigaciaS3`, bez Náhodného výberu) ostáva len dočasne, kým hostiteľ neprejde na trvalé menu.
pub fn menu_s3(
    st: StupnicaTv,
    aktivna: PolozkaNavigacie,
    rozbalene: bool,
) -> crate::lave_menu::LaveMenu<PolozkaNavigacie> {
    menu_s3_s_tematickymi(st, aktivna, rozbalene, &[])
}

/// **H206 – ľavé menu S3 s blokom tematických zoznamov** (vlastník 10. 12. 19:34): pod blokom Hľadať samostatný
/// orámovaný blok s nadpismi `tematicke` (práve platné tematické zoznamy – `super::tematicke::aktivne`, najviac
/// [`super::tematicke::NAJVIAC_V_MENU`]) **tučne**; položka `PolozkaNavigacie::Tematicky(i)`. Bez nadpisov je menu
/// rovnaké ako [`menu_s3`].
pub fn menu_s3_s_tematickymi(
    st: StupnicaTv,
    aktivna: PolozkaNavigacie,
    rozbalene: bool,
    tematicke: &[String],
) -> crate::lave_menu::LaveMenu<PolozkaNavigacie> {
    menu_s3_so_stalymi(st, aktivna, rozbalene, tematicke, 0)
}

/// **H359 (vlastník 22. 12. 2026 – stále zoznamy v menu vždy):** ako [`menu_s3_s_tematickymi`], posledných
/// `stalych` nadpisov sú stále zoznamy (`super::tematicke::aktivne` ich dáva na koniec). Keď sa blok nezmestí nad
/// Nastavenia (najväčšie písmo na malom TV), ubúdajú najprv sezónne zoznamy odzadu – stále ostanú. Položka
/// `PolozkaNavigacie::Tematicky(i)` má aj tak index `i` nadpisu v `tematicke` (nie poradie v menu).
pub fn menu_s3_so_stalymi(
    st: StupnicaTv,
    aktivna: PolozkaNavigacie,
    rozbalene: bool,
    tematicke: &[String],
    stalych: usize,
) -> crate::lave_menu::LaveMenu<PolozkaNavigacie> {
    let n = tematicke.len();
    let stalych = stalych.min(n);
    let (ns, nt) = super::tematicke::pocty_v_menu(n - stalych, stalych);
    let mut vyber: Vec<usize> = (0..ns).chain(n - stalych..n - stalych + nt).collect();
    loop {
        let m = menu_s3_n(st, aktivna, rozbalene, tematicke, &vyber);
        // H206: blok len toľko zoznamov, koľko sa zmestí nad Nastavenia (najväčšie písmo na malom TV) – inak by sa
        // skupiny prekrývali; ostatné sa neukážu. H359: najprv ubúdajú sezónne (odzadu), stále až nakoniec
        if vyber.is_empty() || horne_nad_dolnymi(&m, &st) {
            return m;
        }
        match vyber.iter().rposition(|&i| i < n - stalych) {
            Some(p) => vyber.remove(p),
            None => vyber.remove(vyber.len() - 1),
        };
    }
}

/// **H206:** horné skupiny (posledná položka nad Nastaveniami) sa nestretnú s dolnou skupinou – medzi podložkami
/// ostane medzera.
fn horne_nad_dolnymi(m: &crate::lave_menu::LaveMenu<PolozkaNavigacie>, st: &StupnicaTv) -> bool {
    let Some(d) = (0..m.pocet()).find(|&i| m.id(i) == Some(PolozkaNavigacie::Nastavenia)) else {
        return true;
    };
    let (a, b) = (m.polozka(d - 1), m.polozka(d));
    a.y + a.h + 2.0 * st.rozmer(10.0) + st.rozmer(4.0) <= b.y
}

/// Menu s nadpismi `tematicke[i]` pre `i` z `vyber` (položka `Tematicky(i)`).
fn menu_s3_n(
    st: StupnicaTv,
    aktivna: PolozkaNavigacie,
    rozbalene: bool,
    tematicke: &[String],
    vyber: &[usize],
) -> crate::lave_menu::LaveMenu<PolozkaNavigacie> {
    use crate::lave_menu::{LaveMenu, PolozkaMenu};
    use PolozkaNavigacie as P;
    let idy: Vec<P> = vyber.iter().map(|&i| P::Tematicky(i as u8)).collect();
    let mut poradie: Vec<P> = Vec::with_capacity(POLOZKY_MENU.len() + idy.len());
    for p in POLOZKY_MENU {
        // H206: blok tematických zoznamov za Hľadať (pred dolnou skupinou Nastavenia, Odhlásiť)
        if p == P::Nastavenia {
            poradie.extend(idy.iter().copied());
        }
        poradie.push(p);
    }
    let polozky = poradie
        .into_iter()
        .map(|p| PolozkaMenu {
            id: p,
            ikona: p.ikona(),
            kluc: p.kluc(),
            // H121: Náhodný výber s Filtrami je samostatný orámovaný blok medzi zoznamami a Hľadať
            skupina: match p {
                P::NahodnyVyber | P::FiltreNahodneho => 1,
                P::Hladat => 2,
                P::Tematicky(_) => 3,
                _ => 0,
            },
            dole: matches!(p, P::Nastavenia | P::Odhlasit),
        })
        .collect();
    let aktivna = match aktivna {
        P::Tematicky(i) if !vyber.contains(&usize::from(i)) => P::Domov,
        a => a,
    };
    let nazvy: Vec<(P, String)> =
        vyber.iter().map(|&i| (P::Tematicky(i as u8), tematicke[i].clone())).collect();
    // H170 (vlastník 9. 12., bod 5): písmo menu o 1/3 menšie a nie tučné
    let mut m = LaveMenu::nove(st, polozky, aktivna, rozbalene)
        // H206: nadpisy tematických zoznamov z pravidiel, tučne
        .s_vlastnymi_nazvami(nazvy)
        .s_tucnymi(&idy)
        // H172 (vlastník 9. 12., bod 3a): Náhodný výber je obrazovka (náhľad po pokoji, OK = ďalšie návrhy),
        // Filtre ostávajú akcia (len OK)
        .s_podpolozkami(&[P::FiltreNahodneho], &[P::FiltreNahodneho])
        .s_pismom(crate::lave_menu::PismoMenu::MensieBezne);
    // hlavička knižnice (záložky a triedenie) a karty potrebujú aspoň takúto šírku – inak názvy len pri zameraní
    // H206: podľa menu bez bloku tematických zoznamov – nižšie riadky ani dlhší nadpis nesmú prepnúť režim (obsah by
    // sa po načítaní zoznamov posunul o celý pás názvov alebo by menu ostalo len s ikonami)
    let s_nazvami = if tematicke.is_empty() {
        m.sirka_s_nazvami()
    } else {
        menu_s3(st, P::Domov, rozbalene).sirka_s_nazvami()
    };
    m.nastav_uzke(crate::s3::kniznica::pravy(&st) - s_nazvami < st.rozmer(1150.0));
    m
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UdalostNavigacie {
    Kluc(Kluc),
    Mys(Mys),
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazNavigacie {
    /// otvoriť obrazovku položky (pri Odhlásiť hostiteľ najprv potvrdí v nastaveniach S3)
    Otvor(PolozkaNavigacie),
    /// zavrieť panel – späť do obrazovky pod ním
    Zavriet,
}

/// Odozva panela.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaNavigacie {
    pub prikaz: Option<PrikazNavigacie>,
    pub prekresli: Option<Obdlznik>,
}

/// Bočný panel servera médií.
#[derive(Debug, Clone)]
pub struct NavigaciaS3 {
    stupnica: StupnicaTv,
    /// otvorená obrazovka (zvýraznená položka)
    aktivna: PolozkaNavigacie,
    zamerana: usize,
    /// šírka panela od ľavého okraja obrazovky (podľa najdlhšieho textu vo všetkých jazykoch)
    sirka: f32,
}

impl NavigaciaS3 {
    /// Panel nad obrazovkou `aktivna`; zameraná je aktívna položka.
    pub fn nova(st: StupnicaTv, aktivna: PolozkaNavigacie) -> NavigaciaS3 {
        let zamerana = PolozkaNavigacie::VSETKY.iter().position(|p| *p == aktivna).unwrap_or(0);
        let mut n = NavigaciaS3 { stupnica: st, aktivna, zamerana, sirka: 0.0 };
        n.sirka = n.zmeraj_sirku();
        n
    }

    /// Šírka panela: najdlhší text položky vo všetkých jazykoch (rovnaká pre každý jazyk – panel sa pri zmene
    /// jazyka nemení), ikona a okraje; najviac polovica obrazovky.
    fn zmeraj_sirku(&self) -> f32 {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        // kresliča treba len na šírku textu (písmo), plátno 1 × 1
        let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
        let najdlhsi = Jazyk::VSETKY
            .iter()
            .flat_map(|&j| PolozkaNavigacie::VSETKY.iter().map(move |p| texty::text(j, p.kluc())))
            .map(|t| k.sirka(t, st.text))
            .fold(0.0, f32::max);
        let h = self.vyska_polozky();
        // položka od okraja grafiky (`StupnicaTv::okraj_x`) − 16 po šírku − 24 + 16; vnútri 16 + ikona + 16 + text + 16
        let obsah = r(16.0) + h * 0.5 + r(16.0) + najdlhsi + r(16.0);
        (st.okraj_x() + obsah + r(24.0) - r(16.0) + 2.0).min(W * 0.5)
    }

    pub fn aktivna(&self) -> PolozkaNavigacie {
        self.aktivna
    }

    pub fn zamerana(&self) -> PolozkaNavigacie {
        PolozkaNavigacie::VSETKY[self.zamerana]
    }

    /// Šírka panela od ľavého okraja obrazovky.
    pub fn sirka(&self) -> f32 {
        self.sirka
    }

    /// Výška položky: text s okrajmi, pri malom TV a veľkom písme menšia, aby sa sedem položiek s oddeľovačom
    /// zmestilo do bezpečnej plochy (aspoň text s malým okrajom).
    fn vyska_polozky(&self) -> f32 {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let text = st.text.velkost * (1.0 - 2.0 * DOLE);
        let miesto = H - 2.0 * st.okraj_y() - r(8.0) - r(36.0) - 6.0 * r(6.0);
        (text + r(28.0)).min(miesto / 7.0).max(text + r(8.0))
    }

    /// Obdĺžnik položky `i` na obrazovke (Odhlásiť pri dolnom okraji, Nastavenia oddelené medzerou).
    pub fn polozka(&self, i: usize) -> Obdlznik {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let h = self.vyska_polozky();
        let (x, w) = (st.okraj_x() - r(16.0), self.sirka() - st.okraj_x() - r(24.0) + r(16.0));
        let medzera = r(6.0);
        let y = match i {
            // Odhlásiť dole
            6 => H - st.okraj_y() - h,
            // Nastavenia za oddeľovačom
            5 => st.okraj_y() + r(8.0) + 5.0 * (h + medzera) + r(36.0),
            i => st.okraj_y() + r(8.0) + i as f32 * (h + medzera),
        };
        Obdlznik::novy(x, y, w, h)
    }

    fn oblast(&self) -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, self.sirka() + 16.0, H))
    }

    /// Položka na súradniciach (myš); `None` = mimo položiek.
    pub fn na_bode(&self, x: f32, y: f32) -> Option<usize> {
        (0..PolozkaNavigacie::VSETKY.len()).find(|&i| {
            let o = self.polozka(i);
            x >= o.x && x <= o.x + o.w && y >= o.y && y <= o.y + o.h
        })
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostNavigacie) -> OdozvaNavigacie {
        let n = PolozkaNavigacie::VSETKY.len();
        let pred = self.zamerana;
        match u {
            UdalostNavigacie::Kluc(k) => match k {
                Kluc::Hore if self.zamerana > 0 => self.zamerana -= 1,
                Kluc::Dole if self.zamerana + 1 < n => self.zamerana += 1,
                Kluc::Ok => {
                    return OdozvaNavigacie {
                        prikaz: Some(PrikazNavigacie::Otvor(self.zamerana())),
                        prekresli: None,
                    };
                }
                Kluc::Vpravo | Kluc::Spat | Kluc::Ponuka => {
                    return OdozvaNavigacie { prikaz: Some(PrikazNavigacie::Zavriet), prekresli: None };
                }
                k if crate::zoznam::je_skok(k) => {
                    let mena: Vec<String> = PolozkaNavigacie::VSETKY
                        .iter()
                        .map(|p| texty::text(Jazyk::Sk, p.kluc()).to_string())
                        .collect();
                    match crate::zoznam::skok(mena.iter().map(String::as_str), self.zamerana, k) {
                        Some(i) => self.zamerana = i,
                        None => return OdozvaNavigacie::default(),
                    }
                }
                _ => return OdozvaNavigacie::default(),
            },
            UdalostNavigacie::Mys(m) => match m {
                Mys::Pohyb { x, y } => match self.na_bode(x, y) {
                    Some(i) => self.zamerana = i,
                    None => return OdozvaNavigacie::default(),
                },
                Mys::Stlacenie { x, y } => {
                    let prikaz = match self.na_bode(x, y) {
                        Some(i) => PrikazNavigacie::Otvor(PolozkaNavigacie::VSETKY[i]),
                        None if x > self.sirka() => PrikazNavigacie::Zavriet,
                        None => return OdozvaNavigacie::default(),
                    };
                    return OdozvaNavigacie { prikaz: Some(prikaz), prekresli: None };
                }
                _ => return OdozvaNavigacie::default(),
            },
        }
        if self.zamerana == pred {
            return OdozvaNavigacie::default();
        }
        OdozvaNavigacie { prikaz: None, prekresli: self.oblast() }
    }

    /// Nakreslí panel nad obrazovku `k` (obrazovka S3, ktorú hostiteľ práve nakreslil); obsah vpravo sa stlmí.
    pub fn kresli_na(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let sw = self.sirka();
        // stlmenie obsahu vpravo, panel cez celú výšku od ľavého okraja (aj do bezpečného okraja – je to len plocha)
        k.obdlznik_a(sw, 0.0, W - sw, H, 0.0, 0x000000, if t.tmava { 150.0 } else { 110.0 });
        k.tien_mimo(-40.0, -40.0, sw + 40.0, H + 80.0, 40.0, 0.0, 36.0, if t.tmava { 120 } else { 60 });
        k.obdlznik(-40.0, -40.0, sw + 40.0, H + 80.0, 40.0, zmiesaj(t.okolie, t.plocha, 200));
        k.lem_svetla(-40.0, -40.0, sw + 40.0, H + 80.0, 40.0, 1.5, 0xFFFFFF, if t.tmava { 50 } else { 140 });
        // oddeľovač pred Nastaveniami
        let o5 = self.polozka(5);
        k.obdlznik(o5.x + r(16.0), o5.y - r(21.0), o5.w - r(32.0), 1.5, 0.75, t.okraj);
        for (i, p) in PolozkaNavigacie::VSETKY.iter().enumerate() {
            let o = self.polozka(i);
            let aktivna = *p == self.aktivna;
            let zamerana = i == self.zamerana;
            let rp = o.h / 2.0;
            if zamerana {
                k.obdlznik(o.x, o.y, o.w, o.h, rp, zmiesaj(t.plocha_vyssia, t.akcent, 70));
            } else if aktivna {
                // aktívna obrazovka: tmavšia akcentová pilulka cez celú šírku
                k.obdlznik(o.x, o.y, o.w, o.h, rp, zmiesaj(t.plocha, t.akcent, 55));
            }
            let farba = if zamerana {
                t.text
            } else if aktivna {
                t.akcent_v_texte
            } else {
                t.text_druhy
            };
            let is = o.h * 0.5;
            let ix = o.x + r(16.0);
            k.ikona(p.ikona(), ix, o.y + (o.h - is) / 2.0, is, farba);
            let tx = ix + is + r(16.0);
            let text = skrat(k, texty::text(j, p.kluc()), o.x + o.w - r(16.0) - tx, st.text);
            k.text(&text, tx, zakladna_v_strede(o.y, o.h, st.text), st.text, farba);
            if zamerana {
                prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, rp);
            }
        }
    }
}
