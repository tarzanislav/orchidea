//! **Živá TV v novom rozložení** (vlastník 6. 12. 14:08–14:09, A 7457931621): vľavo spoločné **ľavé menu**
//! (Hľadať · Obľúbené · História | Živá TV · Filmy · Seriály | Zdroje, prepínač ikony / názvy), vedľa **stĺpec
//! kategórií** s počtami (Obľúbené, Všetky, skupiny zdroja, pri hľadaní Výsledky) a vpravo **mriežka staníc**.
//! **H202 (vlastník 10. 12. 19:14):** Mriežka má **dva stĺpce** kariet – číslo, logo 2 : 1, meno s ikonami archívu
//! a obľúbenej, pod ním **názov práve vysielanej relácie** (EPG) a tenký priebeh; Riadky jeden stĺpec aj s časom
//! a ďalšou reláciou (relácia a ďalšia relácia zameranej stanice sú aj v riadku pod mriežkou). Hore nadpis kategórie
//! s počtom, vpravo meno zdroja. V ľavom menu **Obľúbené stanice** a **Obľúbené filmy a seriály** zvlášť (H202).
//! **H452** (vlastník 25. 12., 02 X96: „stredný pruh s podkategóriami orezáva názvy“): v ľavom menu jedna položka
//! **Obľúbené**; stĺpec kategórií pri nej ukáže záložky **Filmy · Seriály · TV** ([`ZalozkaOblubenych`] – Filmy
//! a Seriály len pri zdroji s VOD). Najdlhší názov menu („Obľúbené filmy a seriály“) zmizol – menu s názvami je užšie
//! a uvoľnenú šírku dostane stĺpec kategórií ([`ZivaTv::sirka_stlpca`]); zameraný dlhý názov kategórie sa zmenší,
//! aby sa zmestil celý (`StlpecKategorii`).
//!
//! Rozhranie je rovnaké ako pri [`super::stanice::ZoznamStanic`] – údaje [`UdajeStanic`], udalosti
//! [`UdalostStanic`], príkazy [`PrikazStanic`]; hostiteľ obrazovku len vymení. Navyše príkazy menu
//! (`Zdroje`, `MenuRozbalene`), kategória **História** z [`UdajeStanic::historia`] a myš ([`ZivaTv::mys`]).
//!
//! Pohyb: šípky v mriežke, ◀ v prvom stĺpci = kategórie, ◀ v kategóriách = menu, ▶ späť; OK = prehrať, Ponuka =
//! obľúbená; skok na písmeno, Page Up / Down o stranu mriežky, Home / End. **Chladný systém:** bez časovača,
//! program a logá len pre viditeľné stanice, každé raz.

use super::stanice::{PrikazStanic, RelaciaZoznamu, UdajeStanic, UdalostStanic};
use super::vod::{DruhVod, KniznicaVod, PolozkaKategorii, PrikazVod, UdajeVod, UdalostVod};
use crate::kreslenie::Vzhlad;
use crate::lave_menu::{LaveMenu, PolozkaMenu, PrikazMenu, UdalostMenu};
use crate::navigacia::Obdlznik;
use crate::s3::Plagat;
use crate::s3::detail::skrat;
use crate::stlpec_kategorii::{Kategoria, PrikazStlpca, StlpecKategorii, UdalostStlpca};
use crate::texty;
use crate::udalosti::{Kluc, Mys};
use crate::zadanie::{DruhKlavesnice, OdozvaZadania, Pole, UdalostZadania, ZadanieTextu};
use orchidea_pismo::{DOLE, HORE, Platno, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{Rez, StupnicaTv, tucny};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};
use std::collections::{BTreeMap, BTreeSet};

const H: f32 = 1080.0;
// H116 (vlastník 8. 12.: „nevyužité pásy vľavo a vpravo – rovnako ako v S3“): pravý okraj obsahu na hranici
// bezpečnej plochy akcie (3,5 %, ako knižnica S3 – `kniznica::pravy`, H130 na šírke plochy); ľavé menu leží na nej tiež.
use crate::s3::kniznica::pravy;

/// H116 (vlastník 8. 12.: „nadpisy v zobrazení Mriežka / Riadky strašne veľké – zásadne zmenšiť, skúsiť o 1/2,
/// aby sa zmestili celé názvy programov“): nadpis kategórie ako nadpis stĺpca kategórií (TV text × 2/3, tučne),
/// prvky hlavičky (počet, Mriežka · Riadky, zdroj) rezom názvu karty.
fn rez_nadpisu(st: &StupnicaTv) -> Rez {
    tucny(st.kategoria())
}

/// H116: meno stanice na karte (o 1/3 menšie – TV popis × 2/3, najviac dva riadky), riadok zobrazenia Riadky
/// (meno tučne, relácie) a riadok pod mriežkou (meno · teraz · ďalej) – rez názvu karty (z TV textu takmer 1/2).
fn rez_mena(st: &StupnicaTv) -> Rez {
    st.nazov_karty()
}

/// Časť ľavého menu IPTV.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastIptv {
    Hladat,
    /// **H452:** Obľúbené – záložky Filmy · Seriály · TV v stĺpci kategórií (do H452 zvlášť Obľúbené stanice
    /// a Obľúbené filmy a seriály – H202)
    Oblubene,
    Historia,
    ZivaTv,
    Filmy,
    Serialy,
    Zdroje,
    /// **H469:** Návrh k stiahnutiu, Sťahovanie a Nastavenia – len v aplikácii ORCHIDEA pre Windows
    /// ([`ZivaTv::so_stahovanim`]; namiesto Zdrojov)
    Navrh,
    Stahovanie,
    Nastavenia,
    /// **H473:** TV program (Večernica) – len v aplikácii ORCHIDEA pre Windows (pod Živou TV)
    TvProgram,
}

/// Položky ľavého menu IPTV. **H170** (vlastník 9. 12. na 02): blok Živá TV · Filmy · Seriály hore, pod ním
/// Hľadať · Obľúbené · História (bod 30), dole Zdroje; písmo o 1/3 menšie, tučné ostáva (bod 29). **H202** (10. 12.
/// 19:59: „živé stanice zvlášť, filmy a seriály zvlášť – nemiešať“): v strednom bloku Obľúbené stanice a Obľúbené
/// filmy a seriály. **H452:** jedna položka Obľúbené (stanice, filmy a seriály ostávajú oddelené – záložky v stĺpci).
pub fn menu_iptv(st: StupnicaTv, aktivna: CastIptv, rozbalene: bool) -> LaveMenu<CastIptv> {
    menu_iptv_s(st, aktivna, rozbalene, false)
}

/// Menu IPTV; **H469:** `stahovanie` = dole Návrh k stiahnutiu, Sťahovanie a Nastavenia namiesto Zdrojov
/// (aplikácia ORCHIDEA pre Windows).
fn menu_iptv_s(st: StupnicaTv, aktivna: CastIptv, rozbalene: bool, stahovanie: bool) -> LaveMenu<CastIptv> {
    let p = |id, ikona, kluc, skupina, dole| PolozkaMenu { id, ikona, kluc, skupina, dole };
    let mut polozky = vec![p(CastIptv::ZivaTv, Ikona::ZivaTv, "menu.ziva_tv", 0, false)];
    // H473: TV program pod Živou TV (len aplikácia pre Windows – krabička bez zmeny, kým ho KLÍČ nezapne)
    if stahovanie {
        polozky.push(p(CastIptv::TvProgram, Ikona::Zoznam, "menu.tv_program", 0, false));
    }
    polozky.extend([
        p(CastIptv::Filmy, Ikona::Film, "menu.filmy", 0, false),
        p(CastIptv::Serialy, Ikona::Serial, "menu.serialy", 0, false),
        p(CastIptv::Hladat, Ikona::Hladat, "menu.hladat", 1, false),
        p(CastIptv::Oblubene, Ikona::Hviezda, "menu.oblubene", 1, false),
        p(CastIptv::Historia, Ikona::Historia, "menu.historia", 1, false),
    ]);
    if stahovanie {
        polozky.push(p(CastIptv::Navrh, Ikona::Zoznam, "menu.navrh", 2, true));
        polozky.push(p(CastIptv::Stahovanie, Ikona::Ulozit, "menu.stahovanie", 2, true));
        polozky.push(p(CastIptv::Nastavenia, Ikona::Nastavenia, "menu.nastavenia", 2, true));
    } else {
        polozky.push(p(CastIptv::Zdroje, Ikona::Nastavenia, "menu.zdroje", 2, true));
    }
    LaveMenu::nove(st, polozky, aktivna, rozbalene).s_pismom(crate::lave_menu::PismoMenu::MensieTucne)
}

/// **H452:** záložka stĺpca kategórií pri položke menu Obľúbené (poradie podľa vlastníka: Filmy · Seriály · TV).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZalozkaOblubenych {
    Filmy,
    Serialy,
    /// obľúbené stanice (živé TV)
    Tv,
}

impl ZalozkaOblubenych {
    fn kluc(self) -> &'static str {
        match self {
            ZalozkaOblubenych::Filmy => "iptv.vod.filmy",
            ZalozkaOblubenych::Serialy => "iptv.vod.serialy",
            ZalozkaOblubenych::Tv => "iptv.oblubene.tv",
        }
    }

    fn druh(self) -> Option<DruhVod> {
        match self {
            ZalozkaOblubenych::Filmy => Some(DruhVod::Filmy),
            ZalozkaOblubenych::Serialy => Some(DruhVod::Serialy),
            ZalozkaOblubenych::Tv => None,
        }
    }
}

/// Kategória stĺpca.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KategoriaStanic {
    Vysledky,
    Oblubene,
    /// naposledy pozerané ([`UdajeStanic::historia`]); v stĺpci len keď nie je prázdna alebo je otvorená
    Historia,
    Vsetky,
    Skupina(usize),
}

/// Časť so zameraním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonaZivej {
    Menu,
    Kategorie,
    Mriezka,
    /// prepínač zobrazenia Mriežka · Riadky v hlavičke (vlastník 7. 12. 21:15)
    Zobrazenie,
}

/// Program stanice: teraz, ďalej.
type ProgramStanice = (Option<RelaciaZoznamu>, Option<RelaciaZoznamu>);

const POLE_HLADANIA: Pole = Pole {
    nadpis: "iptv.stanice.hladat_nadpis",
    navod: Some("iptv.stanice.hladat_navod"),
    napoveda: None,
    klavesnica: DruhKlavesnice::Text,
    skryte: false,
    povinne: true,
    udaje: false,
    potvrdit: "iptv.stanice.hladat",
    spat: "s3.spat_zrusit",
};

/// Najmenšia šírka karty stanice v bodoch × mierka. 6. 12. 16:35 chcel vlastník hustejšiu mriežku (140 – 8 stĺpcov),
/// 7. 12. 21:15 menej stĺpcov, H116 (8. 12.) šesť stĺpcov kariet s logom. **H202 (10. 12. 19:14):** Mriežka v dvoch
/// stĺpcoch s názvom práve vysielanej relácie – karta (číslo, logo 2 : 1, meno a relácia) aspoň takto široká, inak
/// jeden stĺpec.
const KARTA_MIN: f32 = 400.0;
/// **H452:** o toľko bodov (× mierka) je stĺpec kategórií širší – približne o toľko je užšie menu s názvami bez
/// položky „Obľúbené filmy a seriály“ (najdlhší text menu; teraz „Zobraziť názvy“ / „Favourites“).
const SIRKA_NAVYSE_STLPCA: f32 = 80.0;
/// Medzera medzi kartami (bodov × mierka); medzi stĺpcami Mriežky dvojnásobná.
const MEDZERA_KARIET: f32 = 10.0;

/// Rozloženie obsahu (za menu a stĺpcom kategórií).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mriezka {
    x: f32,
    w: f32,
    nadpis_z: f32,
    y: f32,
    stlpcov: usize,
    radov: usize,
    karta_w: f32,
    karta_h: f32,
    logo_h: f32,
    /// medzera medzi radmi a (H202) medzi stĺpcami
    medzera: f32,
    medzera_x: f32,
    dalej_z: f32,
}

/// Živá TV – ľavé menu, kategórie, mriežka staníc.
#[derive(Debug, Clone)]
pub struct ZivaTv {
    /// H62: verzia obrazu – nová pri každej zmene, ktorá môže zmeniť obraz ([`ZivaTv::verzia_obrazu`])
    verzia: u64,
    stupnica: StupnicaTv,
    u: UdajeStanic,
    oblubene: Vec<usize>,
    historia: Vec<usize>,
    menu: LaveMenu<CastIptv>,
    stlpec: StlpecKategorii,
    kategorie: Vec<KategoriaStanic>,
    aktivna: KategoriaStanic,
    filter: Vec<usize>,
    vysledky: Option<Vec<usize>>,
    zona: ZonaZivej,
    stanica_i: usize,
    prvy_rad: usize,
    teraz: i64,
    posun_s: i32,
    program: BTreeMap<usize, ProgramStanice>,
    vyziadany_program: BTreeSet<usize>,
    loga: BTreeMap<usize, Plagat>,
    vyziadane_loga: BTreeSet<usize>,
    hladanie: Option<Box<ZadanieTextu>>,
    cislo: Option<super::cislo::RozpisaneCislo>,
    /// H57: časti poslednej oblasti `prekresli` (prázdne = celá oblasť) – [`ZivaTv::casti_prekreslenia`]
    casti: Vec<Obdlznik>,
    /// stanice v riadkoch (logo, číslo, meno, práve beží s časom a priebehom) namiesto mriežky
    riadky: bool,
    /// H120 (vlastník 8. 12., bod 20): kategórie VOD od hostiteľa (pamäť RAM a karta) – Filmy a Seriály v tej istej
    /// obrazovke bez OK
    vod_udaje: Option<UdajeVod>,
    /// H120: vložená knižnica VOD (`Some` = v stĺpci kategórie VOD, vpravo plagáty titulov)
    vod: Option<Box<KniznicaVod>>,
    /// H120: knižnica z minulého náhľadu – načítané položky a plagáty ostanú (návrat bez siete)
    vod_odlozena: Option<Box<KniznicaVod>>,
    /// **H237:** po druhom pokoji v ľavom menu na Filmoch či Seriáloch smie hostiteľ vypýtať položky aktívnej
    /// kategórie aj so zameraním v menu ([`POKOJ_POLOZIEK_V_MENU_MS`]); kláves to zruší
    vod_polozky_v_menu: bool,
    /// H120: položky stĺpca kategórií pri VOD
    vod_kategorie: Vec<PolozkaKategorii>,
    /// **H202:** obľúbené filmy a seriály (druh, id) – pre knižnicu VOD, aj keď ešte nie je
    oblubene_vod: Vec<(DruhVod, u64)>,
    /// **H452:** na obrazovke je časť Obľúbené – stĺpec so záložkami Filmy · Seriály · TV
    oblubene_spolu: bool,
    /// **H452:** naposledy vybraná záložka Obľúbených (v tomto behu obrazovky) – Obľúbené sa otvoria na nej
    posledna_zalozka: Option<ZalozkaOblubenych>,
}

impl ZivaTv {
    /// H62 (A 7488953200): verzia obrazu – mení sa pri každej udalosti a nastavení, ktoré môžu zmeniť obraz.
    /// Hostiteľ si pri odchode do zásobníka uloží obraz s verziou; pri návrate s rovnakou verziou ho len prenesie.
    pub fn verzia_obrazu(&self) -> u64 {
        self.verzia
    }

    /// Nová obrazovka: aktívne Obľúbené (ak nejaké sú; H452: kategória v stĺpci Živej TV), inak Všetky; zameraná
    /// posledná pozeraná stanica.
    pub fn nova(st: StupnicaTv, u: UdajeStanic) -> ZivaTv {
        Self::nova_s(st, u, false)
    }

    /// **H469:** Živá TV s položkami menu Návrh k stiahnutiu, Sťahovanie a Nastavenia (aplikácia ORCHIDEA pre
    /// Windows) – OK na nich pošle [`PrikazStanic::Navrh`], [`PrikazStanic::Stahovanie`],
    /// [`PrikazStanic::Nastavenia`]. Krabička volá [`ZivaTv::nova`] (bez nich, so Zdrojmi).
    pub fn so_stahovanim(st: StupnicaTv, u: UdajeStanic) -> ZivaTv {
        Self::nova_s(st, u, true)
    }

    fn nova_s(st: StupnicaTv, u: UdajeStanic, stahovanie: bool) -> ZivaTv {
        let n = u.stanice.len();
        let oblubene: Vec<usize> = u.oblubene.iter().copied().filter(|&i| i < n).collect();
        let mut historia: Vec<usize> = Vec::new();
        for &i in u.historia.iter().filter(|&&i| i < n) {
            if !historia.contains(&i) {
                historia.push(i);
            }
        }
        let aktivna = if oblubene.is_empty() { KategoriaStanic::Vsetky } else { KategoriaStanic::Oblubene };
        let oblubene_vod = u.oblubene_vod.clone();
        let mut menu = menu_iptv_s(st, CastIptv::ZivaTv, u.menu_rozbalene, stahovanie);
        menu.nastav_uzke(Self::malo_miesta(&st, &menu));
        let stlpec = StlpecKategorii::novy(st, menu.sirka(), Self::sirka_stlpca(&st), "", Vec::new());
        let mut z = ZivaTv {
            verzia: crate::domov::nova_verzia(),
            stupnica: st,
            oblubene,
            historia,
            u,
            menu,
            stlpec,
            kategorie: Vec::new(),
            aktivna,
            filter: Vec::new(),
            vysledky: None,
            zona: ZonaZivej::Mriezka,
            stanica_i: 0,
            prvy_rad: 0,
            teraz: 0,
            posun_s: 0,
            program: BTreeMap::new(),
            vyziadany_program: BTreeSet::new(),
            loga: BTreeMap::new(),
            vyziadane_loga: BTreeSet::new(),
            hladanie: None,
            cislo: None,
            casti: Vec::new(),
            riadky: false,
            vod_udaje: None,
            vod: None,
            vod_odlozena: None,
            vod_polozky_v_menu: false,
            vod_kategorie: Vec::new(),
            oblubene_vod,
            oblubene_spolu: false,
            posledna_zalozka: None,
        };
        z.obnov_kategorie();
        z.obnov_filter();
        if let Some(p) = z.u.posledna.and_then(|p| z.filter.iter().position(|&i| i == p)) {
            z.stanica_i = p;
        }
        if z.filter.is_empty() {
            z.zona = ZonaZivej::Kategorie;
            z.stlpec.zameraj(true);
        }
        z.posun_do_pohladu();
        // H120: aktívna časť menu = to, čo obsah ukazuje (Obľúbené pri obľúbených) – náhľad Živej TV funguje
        z.menu.nastav_aktivnu(z.cast_obsahu());
        z
    }

    /// H82 (A 7502245377): nový zoznam staníc z obnovy zo siete bez straty miesta – ostane aktívna kategória
    /// (skupina podľa mena; prázdne Obľúbené, História alebo výsledky hľadania → Všetky), zameraná časť a ľavé menu,
    /// zameraná stanica podľa kľúča (číslo a meno; keď zmizla, stanica na tej istej pozícii), rad mriežky, čas a logá
    /// a program staníc, ktoré ostali (podľa kľúča – nepýtajú sa znova). Hostiteľ ju zavolá namiesto [`ZivaTv::nova`],
    /// keď obrazovka už existuje; potom prekreslí celú obrazovku.
    pub fn vymen_udaje(&mut self, u: UdajeStanic) {
        let kluc = |s: &super::StanicaZoznamu| (s.cislo, s.meno.clone());
        let nove: BTreeMap<(u32, String), usize> =
            u.stanice.iter().enumerate().map(|(i, s)| (kluc(s), i)).collect();
        let prevod = |i: usize| self.u.stanice.get(i).and_then(|s| nove.get(&kluc(s)).copied());
        let zamerana = self.filter.get(self.stanica_i).and_then(|&i| prevod(i));
        let skupina = match self.aktivna {
            KategoriaStanic::Skupina(g) => self.u.skupiny.get(g).map(|s| s.meno.clone()),
            _ => None,
        };
        let loga: BTreeMap<usize, Plagat> =
            std::mem::take(&mut self.loga).into_iter().filter_map(|(i, p)| Some((prevod(i)?, p))).collect();
        let program: BTreeMap<usize, ProgramStanice> = std::mem::take(&mut self.program)
            .into_iter()
            .filter_map(|(i, p)| Some((prevod(i)?, p)))
            .collect();
        let vyziadane_loga: BTreeSet<usize> = self.vyziadane_loga.iter().filter_map(|&i| prevod(i)).collect();
        let vyziadany_program: BTreeSet<usize> =
            self.vyziadany_program.iter().filter_map(|&i| prevod(i)).collect();
        let (aktivna, zona, pozicia, prvy_rad) = (self.aktivna, self.zona, self.stanica_i, self.prvy_rad);
        // H452: Obľúbené (záložky) ostanú – aj prázdne obľúbené stanice na záložke TV
        let (spolu, posledna) = (self.oblubene_spolu, self.posledna_zalozka);
        let mut z = ZivaTv::nova(self.stupnica, u);
        z.oblubene_spolu = spolu;
        z.posledna_zalozka = posledna;
        z.riadky = self.riadky;
        z.menu = self.menu.clone();
        // H120: Filmy a Seriály (vložená knižnica) ostanú; H202: obľúbené tituly z nových údajov
        z.vod_udaje = self.vod_udaje.take();
        z.vod = self.vod.take();
        z.vod_odlozena = self.vod_odlozena.take();
        let oblubene_vod = z.oblubene_vod.clone();
        for kn in [z.vod.as_mut(), z.vod_odlozena.as_mut()].into_iter().flatten() {
            kn.nastav_oblubene(&oblubene_vod);
        }
        z.teraz = self.teraz;
        z.posun_s = self.posun_s;
        z.loga = loga;
        z.program = program;
        z.vyziadane_loga = vyziadane_loga;
        z.vyziadany_program = vyziadany_program;
        z.aktivna = match aktivna {
            KategoriaStanic::Skupina(_) => skupina
                .and_then(|m| z.u.skupiny.iter().position(|s| s.meno == m))
                .map_or(KategoriaStanic::Vsetky, KategoriaStanic::Skupina),
            KategoriaStanic::Oblubene if z.oblubene.is_empty() && !spolu => KategoriaStanic::Vsetky,
            KategoriaStanic::Historia if z.historia.is_empty() => KategoriaStanic::Vsetky,
            KategoriaStanic::Vysledky => KategoriaStanic::Vsetky,
            a => a,
        };
        z.obnov_kategorie();
        z.obnov_filter();
        z.stanica_i = zamerana
            .and_then(|n| z.filter.iter().position(|&i| i == n))
            .unwrap_or(pozicia.min(z.filter.len().saturating_sub(1)));
        z.prvy_rad = prvy_rad;
        z.do_zony(if zona == ZonaZivej::Mriezka && z.filter.is_empty() {
            ZonaZivej::Kategorie
        } else {
            zona
        });
        z.posun_do_pohladu();
        // H120: Filmy a Seriály (kategórie VOD v stĺpci) a aktívna časť menu podľa obsahu
        z.obnov_kategorie();
        z.menu.nastav_aktivnu(z.cast_obsahu());
        *self = z;
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    /// Stanice v riadkoch (prepínač Mriežka · Riadky v hlavičke). Voľbu si hostiteľ môže uložiť a pri ďalšom
    /// otvorení nastaviť [`ZivaTv::nastav_riadky`].
    pub fn riadky(&self) -> bool {
        self.riadky
    }

    /// Zobrazenie v riadkoch (`true`) alebo v mriežke; zameraná stanica ostane viditeľná.
    pub fn nastav_riadky(&mut self, riadky: bool) {
        self.verzia = crate::domov::nova_verzia();
        self.riadky = riadky;
        self.posun_do_pohladu();
    }

    /// Zameraná časť a zameraná stanica (index v zozname hostiteľa).
    pub fn zameranie(&self) -> (ZonaZivej, Option<usize>) {
        (self.zona, self.filter.get(self.stanica_i).copied())
    }

    pub fn aktivna_kategoria(&self) -> KategoriaStanic {
        self.aktivna
    }

    /// Stanice aktívnej kategórie (indexy).
    pub fn stanice(&self) -> &[usize] {
        &self.filter
    }

    pub fn menu(&self) -> &LaveMenu<CastIptv> {
        &self.menu
    }

    pub fn kategorie(&self) -> &[KategoriaStanic] {
        &self.kategorie
    }

    /// Je otvorené hľadanie (zadanie textu)?
    pub fn hladanie(&self) -> Option<&ZadanieTextu> {
        self.hladanie.as_deref()
    }

    /// Rozpísané číslo stanice (na skúšky).
    pub fn cislo(&self) -> Option<&super::cislo::RozpisaneCislo> {
        self.cislo.as_ref()
    }

    /// Stanica `s` (index v zozname hostiteľa) do Obľúbených staníc alebo z nich (☰ na karte; **H202** aj ☰ počas
    /// vysielania – hostiteľ); vráti nový stav (`true` = obľúbená), `None` = stanica nie je. Hostiteľ zmenu uloží.
    pub fn prepni_oblubenu(&mut self, s: usize) -> Option<bool> {
        if s >= self.u.stanice.len() {
            return None;
        }
        self.verzia = crate::domov::nova_verzia();
        let pridat = !self.oblubene.contains(&s);
        if pridat {
            self.oblubene.push(s);
        } else {
            self.oblubene.retain(|&x| x != s);
        }
        let k = self.aktivna;
        self.obnov_kategorie();
        if k == KategoriaStanic::Oblubene {
            self.obnov_filter();
            self.posun_do_pohladu();
            // posledná obľúbená odobratá: zameranie do kategórií
            if self.filter.is_empty() && self.zona == ZonaZivej::Mriezka {
                self.do_zony(ZonaZivej::Kategorie);
            }
        }
        Some(pridat)
    }

    /// **H202:** logo stanice `i` (index v zozname hostiteľa), ak je načítané – panel stanice po prepnutí.
    pub fn logo_stanice(&self, i: usize) -> Option<&Plagat> {
        self.loga.get(&i)
    }

    /// **H237:** stanica `i` má adresu loga, ale logo obrazovka ešte nemá (panel stanice po prepnutí CH± na stanicu
    /// mimo viditeľnej časti zoznamu) – hostiteľ si ho vypýta.
    pub fn chyba_logo(&self, i: usize) -> bool {
        self.u.stanice.get(i).is_some_and(|s| s.logo) && !self.loga.contains_key(&i)
    }

    /// **H202:** relácia stanice `i`, ktorá beží v čase `teraz` (sekundy od 1970, UTC) – z programu, ktorý obrazovka
    /// má (práve beží, alebo už ďalšia); `None` = program nie je.
    pub fn relacia_v_case(&self, i: usize, teraz: i64) -> Option<&RelaciaZoznamu> {
        let (t, d) = self.program.get(&i)?;
        let bezi = |r: &&RelaciaZoznamu| r.od <= teraz && r.koniec.is_none_or(|k| k > teraz);
        t.as_ref().filter(bezi).or_else(|| d.as_ref().filter(bezi))
    }

    fn text_kategorie(&self, j: texty::Jazyk, k: KategoriaStanic) -> String {
        match k {
            KategoriaStanic::Vysledky => texty::text(j, "iptv.stanice.vysledky").to_string(),
            KategoriaStanic::Oblubene => texty::text(j, "iptv.stanice.oblubene").to_string(),
            KategoriaStanic::Historia => texty::text(j, "menu.historia").to_string(),
            KategoriaStanic::Vsetky => texty::text(j, "iptv.stanice.vsetky").to_string(),
            KategoriaStanic::Skupina(s) => self.u.skupiny[s].meno.clone(),
        }
    }

    fn pocet_kategorie(&self, k: KategoriaStanic) -> Option<u32> {
        let n = match k {
            KategoriaStanic::Vysledky => self.vysledky.as_ref()?.len(),
            KategoriaStanic::Oblubene => self.oblubene.len(),
            KategoriaStanic::Historia => self.historia.len(),
            KategoriaStanic::Vsetky => self.u.stanice.len(),
            KategoriaStanic::Skupina(s) => self.u.skupiny[s].pocet,
        };
        u32::try_from(n).ok()
    }

    /// Kategórie stĺpca (jazyk stĺpca: mená skupín sú zo zdroja, ostatné texty sa prekreslia pri kreslení).
    fn obnov_kategorie(&mut self) {
        // H452: Obľúbené – záložky Filmy · Seriály · TV (stanice aj VOD)
        if self.oblubene_spolu {
            self.vod_kategorie.clear();
            self.nastav_stlpec(texty::Jazyk::Sk);
            return;
        }
        // H120: pri Filmoch a Seriáloch kategórie VOD
        if let Some(kn) = &self.vod {
            self.vod_kategorie = kn.polozky_kategorii();
            self.nastav_stlpec(texty::Jazyk::Sk);
            return;
        }
        self.vod_kategorie.clear();
        let mut k = Vec::new();
        if self.vysledky.is_some() || self.aktivna == KategoriaStanic::Vysledky {
            k.push(KategoriaStanic::Vysledky);
        }
        k.push(KategoriaStanic::Oblubene);
        if !self.historia.is_empty() || self.aktivna == KategoriaStanic::Historia {
            k.push(KategoriaStanic::Historia);
        }
        k.push(KategoriaStanic::Vsetky);
        k.extend((0..self.u.skupiny.len()).map(KategoriaStanic::Skupina));
        self.kategorie = k;
        self.nastav_stlpec(texty::Jazyk::Sk);
    }

    /// Položky stĺpca v jazyku `j` (vybraná = aktívna kategória; zameranie a posun ostanú).
    fn nastav_stlpec(&mut self, j: texty::Jazyk) {
        let polozky = self.polozky_stlpca(j);
        let zalozka = self.zalozka_oblubenych();
        let vybrana = match &self.vod {
            _ if self.oblubene_spolu => {
                self.zalozky_oblubenych().iter().position(|&z| Some(z) == zalozka).unwrap_or(0)
            }
            Some(kn) => {
                let a = kn.aktivna_kategoria();
                self.vod_kategorie.iter().position(|&p| p == a).unwrap_or(0)
            }
            None => self.kategorie.iter().position(|&k| k == self.aktivna).unwrap_or(0),
        };
        self.stlpec.nastav_polozky_s_vyberom(polozky, vybrana);
        self.stlpec.nastav_nadpis(texty::text(j, "menu.kategorie"));
    }

    fn obnov_filter(&mut self) {
        self.filter = match self.aktivna {
            KategoriaStanic::Vysledky => self.vysledky.clone().unwrap_or_default(),
            // H202 (zadanie A podľa skúšky 10. 12.: „v poradí pridania alebo podľa čísla – vyber rozumne“): podľa
            // čísla stanice – ako na ovládači, CH± v Obľúbených ide po číslach
            KategoriaStanic::Oblubene => {
                let mut v = self.oblubene.clone();
                v.sort_by_key(|&i| (self.u.stanice[i].cislo, i));
                v
            }
            KategoriaStanic::Historia => self.historia.clone(),
            KategoriaStanic::Vsetky => (0..self.u.stanice.len()).collect(),
            KategoriaStanic::Skupina(s) => {
                let meno = &self.u.skupiny[s].meno;
                (0..self.u.stanice.len())
                    .filter(|&i| self.u.stanice[i].skupina.as_ref() == Some(meno))
                    .collect()
            }
        };
        self.stanica_i = self.stanica_i.min(self.filter.len().saturating_sub(1));
    }

    // ------------------------------------------------------------------------------------- rozloženie

    fn mriezka(&self) -> Mriezka {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let x = self.stlpec.koniec();
        let w = pravy(&self.stupnica) - x - r(prvky_tv::SIRKA_POSUVNIKA + 16.0);
        // H116: nadpis ako nadpis stĺpca kategórií (rovnaká účarie), meno a relácie rezom názvu karty
        let (nv, mv) = (rez_nadpisu(st).velkost, rez_mena(st).velkost);
        let nadpis_z = st.akcia_y() + r(18.0) + HORE * nv - nv * 0.3;
        let y = nadpis_z - DOLE * nv + r(16.0) + 12.0;
        let dalej_z = H - st.akcia_y() + DOLE * mv;
        let dole = dalej_z - HORE * mv - r(10.0);
        // H202 (vlastník 10. 12. 19:14: „stanice v 2 stĺpcoch; pri súčasnom písme vojde aj názov práve
        // vysielaného programu“): Mriežka = karty v dvoch stĺpcoch – logo 2 : 1, číslo a meno, pod nimi názov práve
        // vysielanej relácie (EPG) a tenký priebeh; Riadky = jeden stĺpec aj s časom a ďalšou reláciou. Karta má
        // výšku riadka (dva riadky textu rezom názvu karty), logo 2 : 1 vo výške karty.
        let karta_h = r(10.0) + (HORE - DOLE) * mv + r(6.0) + (HORE - DOLE) * mv + r(14.0);
        let medzera = r(8.0);
        let medzera_x = r(MEDZERA_KARIET * 2.0);
        let radov = (((dole - y + medzera) / (karta_h + medzera)).floor() as usize).max(1);
        // pri veľkom písme a úzkej ploche (karta užšia ako `KARTA_MIN`) jeden stĺpec
        let stlpcov = if !self.riadky && w >= 2.0 * r(KARTA_MIN) + medzera_x { 2 } else { 1 };
        let karta_w = (w - (stlpcov as f32 - 1.0) * medzera_x) / stlpcov as f32;
        Mriezka {
            x,
            w,
            nadpis_z,
            y,
            stlpcov,
            radov,
            karta_w,
            karta_h,
            logo_h: karta_h - 2.0 * r(10.0),
            medzera,
            medzera_x,
            dalej_z,
        }
    }

    /// Karta stanice č. `i` (poradie vo filtri) na obrazovke.
    fn karta(&self, i: usize) -> Obdlznik {
        let m = self.mriezka();
        let (rad, s) = (i / m.stlpcov, i % m.stlpcov);
        let y = m.y + (rad as f32 - self.prvy_rad as f32) * (m.karta_h + m.medzera);
        Obdlznik::novy(m.x + s as f32 * (m.karta_w + m.medzera_x), y, m.karta_w, m.karta_h)
    }

    /// Mriežka staníc: (stĺpcov, celých radov) – koľko staníc vidno naraz (skúšky hustoty).
    pub fn rozmer_mriezky(&self) -> (usize, usize) {
        let m = self.mriezka();
        (m.stlpcov, m.radov)
    }

    /// Zameraná karta stanice (pre skúšky a myš).
    pub fn zamerana_karta(&self) -> Option<Obdlznik> {
        (self.zona == ZonaZivej::Mriezka && self.stanica_i < self.filter.len())
            .then(|| self.karta(self.stanica_i))
    }

    fn posun_do_pohladu(&mut self) {
        let m = self.mriezka();
        let rad = self.stanica_i / m.stlpcov;
        if rad < self.prvy_rad {
            self.prvy_rad = rad;
        } else if rad >= self.prvy_rad + m.radov {
            self.prvy_rad = rad + 1 - m.radov;
        }
        let radov = self.filter.len().div_ceil(m.stlpcov);
        self.prvy_rad = self.prvy_rad.min(radov.saturating_sub(m.radov));
    }

    /// Viditeľné stanice (indexy v zozname hostiteľa).
    pub fn viditelne(&self) -> Vec<usize> {
        // H120: pri Filmoch a Seriáloch stanice nie sú na obrazovke
        if self.hladanie.is_some() || self.vod.is_some() {
            return Vec::new();
        }
        let m = self.mriezka();
        self.filter.iter().skip(self.prvy_rad * m.stlpcov).take(m.radov * m.stlpcov).copied().collect()
    }

    /// Stanice, ktorým treba program (viditeľné bez programu alebo s reláciou, ktorá skončila) – každá raz.
    pub fn potrebny_program(&mut self) -> Vec<usize> {
        self.verzia = crate::domov::nova_verzia();
        let v: Vec<usize> = self
            .viditelne()
            .into_iter()
            .filter(|i| !self.vyziadany_program.contains(i))
            .filter(|i| match self.program.get(i) {
                None => true,
                Some((Some(t), _)) => t.koniec.is_some_and(|k| k <= self.teraz),
                Some((None, Some(d))) => d.od <= self.teraz,
                Some((None, None)) => false,
            })
            .collect();
        self.vyziadany_program.extend(&v);
        v
    }

    /// Stanice s logom, ktoré treba (viditeľné, ešte nie sú) – každá raz.
    pub fn potrebne_loga(&mut self) -> Vec<usize> {
        self.verzia = crate::domov::nova_verzia();
        let v: Vec<usize> = self
            .viditelne()
            .into_iter()
            .filter(|&i| {
                self.u.stanice[i].logo && !self.loga.contains_key(&i) && !self.vyziadane_loga.contains(&i)
            })
            .collect();
        self.vyziadane_loga.extend(&v);
        v
    }

    /// H45 (A): zabudne, ktoré logá si už vypýtala – ďalšie [`potrebne_loga`](Self::potrebne_loga) vráti všetky
    /// chýbajúce viditeľné v poradí obrazovky (služba plagátov KLÍČA dostane celý zoznam s prioritou).
    pub fn zabudni_ziadosti_log(&mut self) {
        self.verzia = crate::domov::nova_verzia();
        self.vyziadane_loga.clear();
    }

    /// H45 (A): stanice s logom, ktoré ešte nie je, na strane mriežky **pod** a **nad** viditeľnou (v tomto poradí)
    /// – hostiteľ ich načíta za viditeľnými. Nič neoznačí ako vypýtané.
    pub fn loga_okolia(&self) -> Vec<usize> {
        if self.hladanie.is_some() || self.vod.is_some() {
            return Vec::new();
        }
        let m = self.mriezka();
        let strana = m.radov * m.stlpcov;
        let od = (self.prvy_rad * m.stlpcov).min(self.filter.len());
        let po = (od + strana).min(self.filter.len());
        let pod = self.filter.iter().skip(po).take(strana);
        let nad = self.filter[od.saturating_sub(strana)..od].iter().rev();
        pod.chain(nad).copied().filter(|&i| self.u.stanice[i].logo && !self.loga.contains_key(&i)).collect()
    }

    /// H45 (A): obdĺžnik loga na karte mriežky (body 1920 × 1080: šírka, výška) – plocha 2 : 1 vo výške karty (H202).
    pub fn rozmer_loga(&self) -> (f32, f32) {
        let m = self.mriezka();
        (m.logo_h * 2.0, m.logo_h)
    }

    fn cela(&self) -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, H))
    }

    /// Oblasť obsahu (nadpis, mriežka, posuvník, „ďalej“).
    fn oblast_obsahu(&self) -> Option<Obdlznik> {
        let x = self.stlpec.koniec() - 40.0;
        Some(Obdlznik::novy(x, 0.0, self.stupnica.sirka_plochy - x, H))
    }

    fn spoj(a: Option<Obdlznik>, b: Option<Obdlznik>) -> Option<Obdlznik> {
        match (a, b) {
            (Some(a), Some(b)) => Some(a.spoj(&b)),
            (a, None) => a,
            (None, b) => b,
        }
    }

    /// Otvorí kategóriu (aktívna, prvá stanica, zameranie do mriežky, ak nie je prázdna).
    fn otvor_kategoriu(&mut self, k: KategoriaStanic, do_mriezky: bool) -> Option<Obdlznik> {
        if k != self.aktivna {
            let bola_historia = self.aktivna == KategoriaStanic::Historia;
            self.aktivna = k;
            self.stanica_i = 0;
            self.prvy_rad = 0;
            self.obnov_filter();
            // prázdna História je v stĺpci, len kým je otvorená
            if !self.kategorie.contains(&k) || (bola_historia && self.historia.is_empty()) {
                self.obnov_kategorie();
            }
        }
        if let Some(i) = self.kategorie.iter().position(|&q| q == k) {
            self.stlpec.vyber(i);
        }
        if do_mriezky && !self.filter.is_empty() {
            self.do_zony(ZonaZivej::Mriezka);
        }
        self.posun_do_pohladu();
        self.cela()
    }

    /// Presun zamerania do časti (menu, stĺpec a mriežka vedia, kde je zameranie).
    fn do_zony(&mut self, z: ZonaZivej) {
        self.zona = z;
        self.menu.zameraj(z == ZonaZivej::Menu);
        self.stlpec.zameraj(z == ZonaZivej::Kategorie);
    }

    /// **H452:** šírka stĺpca kategórií – odporúčaná ([`StlpecKategorii::odporucana_sirka`]) a k nej šírka, o ktorú
    /// je menu s názvami užšie, odkedy v ňom nie je „Obľúbené filmy a seriály“ ([`SIRKA_NAVYSE_STLPCA`]); najviac
    /// 24 % obrazovky.
    pub fn sirka_stlpca(st: &StupnicaTv) -> f32 {
        (StlpecKategorii::odporucana_sirka(st) + st.rozmer(SIRKA_NAVYSE_STLPCA))
            .min((1920.0 * 0.24f32).round())
    }

    /// Menu s názvami by mriežke nechalo menej ako dva stĺpce (H202; predtým tri) – názvy len pri zameranom menu.
    fn malo_miesta(st: &StupnicaTv, menu: &LaveMenu<CastIptv>) -> bool {
        let r = |b: f32| st.rozmer(b);
        let x = menu.sirka_s_nazvami() + Self::sirka_stlpca(st) + r(28.0);
        let w = pravy(st) - x - r(prvky_tv::SIRKA_POSUVNIKA + 16.0);
        w < 2.0 * r(KARTA_MIN) + 2.0 * r(MEDZERA_KARIET)
    }

    /// Po prepnutí menu (ikony / názvy) sa stĺpec a mriežka posunú.
    fn po_zmene_menu(&mut self) {
        let w = Self::sirka_stlpca(&self.stupnica);
        self.stlpec.umiestni(self.menu.sirka(), w);
        self.posun_do_pohladu();
        // H120: mriežka plagátov vloženej knižnice za stĺpcom
        let o = self.obdlznik_vod();
        for kn in [self.vod.as_mut(), self.vod_odlozena.as_mut()].into_iter().flatten() {
            kn.umiestni_vlozenu(o);
        }
    }

    // ------------------------------------------------------------------------------------- udalosti

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostStanic) -> OdozvaStanic {
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        let nic = OdozvaStanic::default();
        match u {
            UdalostStanic::Pokoj => {
                if self.potrebny_pokoj().is_none() {
                    return nic;
                }
                // H225: kategória Filmov a Seriálov zameraná šípkou – obsah hneď (bez OK)
                if let Some(p) = self.kategoria_vod_na_nahlad() {
                    return self.nahlad_kategorie_vod(p);
                }
                // H452: záložka Obľúbených zameraná šípkou – obsah hneď (zameranie ostane v stĺpci)
                if let Some(z) = self.zalozka_na_nahlad() {
                    return self.ukaz_zalozku(z, false);
                }
                // H237: druhý pokoj na Filmoch či Seriáloch v menu – položky (Všetky) smie hostiteľ vypýtať
                if self.caka_polozky_v_menu() && self.menu.potrebny_pokoj().is_none() {
                    self.vod_polozky_v_menu = true;
                    return nic;
                }
                let o = self.menu.udalost(UdalostMenu::Pokoj);
                match o.prikaz {
                    Some(p) => self.prikaz_menu(p, o.prekresli),
                    None => nic,
                }
            }
            UdalostStanic::Kluc(k) if self.hladanie.is_some() => {
                let z = self.hladanie.as_mut().expect("hľadanie");
                match z.udalost(UdalostZadania::Kluc(k)) {
                    // H70 (vlastník 7. 12. 21:01 na 02: „aby sa dalo šípkou doľava presunúť späť do ľavého menu“):
                    // ◀ na ľavom okraji klávesnice (pole sa nepohlo) zavrie hľadanie a zameria menu na Hľadať
                    OdozvaZadania::Nic if k == Kluc::Vlavo => {
                        self.hladanie = None;
                        self.menu.nastav_aktivnu(CastIptv::Hladat);
                        self.do_zony(ZonaZivej::Menu);
                        // H120: aktívna časť = obsah (napr. Obľúbené)
                        self.menu.nastav_aktivnu(self.cast_obsahu());
                        OdozvaStanic { prikaz: None, prekresli: self.cela() }
                    }
                    OdozvaZadania::Nic => nic,
                    OdozvaZadania::Prekresli(o) => OdozvaStanic { prikaz: None, prekresli: Some(o) },
                    OdozvaZadania::Hotovo(t) => {
                        self.hladanie = None;
                        self.vysledky = None;
                        self.aktivna = KategoriaStanic::Vysledky;
                        self.obnov_kategorie();
                        self.obnov_filter();
                        self.stanica_i = 0;
                        self.prvy_rad = 0;
                        self.do_zony(ZonaZivej::Kategorie);
                        self.posun_do_pohladu();
                        OdozvaStanic { prikaz: Some(PrikazStanic::Hladaj(t)), prekresli: self.cela() }
                    }
                    OdozvaZadania::Spat => {
                        self.hladanie = None;
                        OdozvaStanic { prikaz: None, prekresli: self.cela() }
                    }
                }
            }
            UdalostStanic::Kluc(k) => self.kluc(k),
            UdalostStanic::Cas { teraz, posun_s } => {
                let minuta = |t: i64| (t + i64::from(posun_s)).div_euclid(60);
                let zmena = minuta(teraz) != minuta(self.teraz) || posun_s != self.posun_s;
                self.teraz = teraz;
                self.posun_s = posun_s;
                let skoncene: Vec<usize> = self
                    .program
                    .iter()
                    .filter(|(_, (t, d))| match (t, d) {
                        (Some(t), _) => t.koniec.is_some_and(|k| k <= teraz),
                        (None, Some(d)) => d.od <= teraz,
                        _ => false,
                    })
                    .map(|(&i, _)| i)
                    .collect();
                for i in skoncene {
                    self.vyziadany_program.remove(&i);
                }
                // H120: Filmy a Seriály priebeh relácií nemajú – minúta ich neprekresľuje
                if zmena && self.hladanie.is_none() && self.vod.is_none() {
                    OdozvaStanic { prikaz: None, prekresli: self.oblast_obsahu() }
                } else {
                    nic
                }
            }
            UdalostStanic::Program { stanica, teraz, dalej } => {
                self.vyziadany_program.remove(&stanica);
                let novy = (teraz, dalej);
                if self.program.get(&stanica) == Some(&novy) {
                    return nic;
                }
                self.program.insert(stanica, novy);
                self.prekresli_stanicu(stanica)
            }
            UdalostStanic::Logo(i, p) => {
                self.vyziadane_loga.remove(&i);
                self.loga.insert(i, p);
                self.prekresli_stanicu(i)
            }
            UdalostStanic::Vysledky(v) => {
                let n = self.u.stanice.len();
                self.vysledky = Some(v.into_iter().filter(|&i| i < n).collect());
                self.obnov_kategorie();
                if self.aktivna != KategoriaStanic::Vysledky {
                    return OdozvaStanic { prikaz: None, prekresli: Some(self.stlpec.oblast()) };
                }
                self.obnov_filter();
                self.posun_do_pohladu();
                if self.hladanie.is_some() {
                    nic
                } else {
                    OdozvaStanic { prikaz: None, prekresli: self.cela() }
                }
            }
            UdalostStanic::Cislo(c) => {
                let nove = c.map(|(cislo, cislic)| super::cislo::RozpisaneCislo {
                    cislo,
                    cislic,
                    meno: self.u.stanice.iter().find(|s| s.cislo == cislo).map(|s| s.meno.clone()),
                });
                if nove == self.cislo {
                    return nic;
                }
                let stara = super::cislo::oblast(&self.stupnica, self.cislo.as_ref());
                self.cislo = nove;
                if self.hladanie.is_some() {
                    return nic;
                }
                let nova = super::cislo::oblast(&self.stupnica, self.cislo.as_ref());
                OdozvaStanic { prikaz: None, prekresli: Self::spoj(stara, nova) }
            }
            // H171 (A): hlásenie o stanici (nedostupná) v paneli čísla – text pripravil hostiteľ
            UdalostStanic::Hlasenie(h) => {
                let nove = h.map(|(cislo, text)| super::cislo::RozpisaneCislo {
                    cislo,
                    // H176 d1: hotové číslo – bez núl na začiatku a bez podčiarkovníka
                    cislic: 0,
                    meno: Some(text),
                });
                if nove == self.cislo {
                    return nic;
                }
                let stara = super::cislo::oblast(&self.stupnica, self.cislo.as_ref());
                self.cislo = nove;
                if self.hladanie.is_some() {
                    return nic;
                }
                let nova = super::cislo::oblast(&self.stupnica, self.cislo.as_ref());
                OdozvaStanic { prikaz: None, prekresli: Self::spoj(stara, nova) }
            }
        }
    }

    /// Príkaz menu → príkaz pre hostiteľa (a zmena obrazovky). H120: aktívna časť menu je tá, ktorú obsah ukazuje
    /// (Obľúbené, História, Živá TV, Filmy, Seriály – [`Self::cast_obsahu`]); predtým ostávala Živá TV a náhľad
    /// späť na Živú TV po Obľúbených sa nespustil (menu ho pri aktívnej časti nepýta – „nefunguje všade“).
    fn prikaz_menu(&mut self, p: PrikazMenu<CastIptv>, prekresli: Option<Obdlznik>) -> OdozvaStanic {
        match p {
            PrikazMenu::Otvor(c) => {
                // H452: Obľúbené – záložky v stĺpci, zameranie do stĺpca
                if c == CastIptv::Oblubene {
                    return self.otvor_oblubene(true);
                }
                if !matches!(
                    c,
                    CastIptv::Zdroje
                        | CastIptv::Navrh
                        | CastIptv::Stahovanie
                        | CastIptv::Nastavenia
                        | CastIptv::TvProgram
                ) {
                    self.zrus_oblubene_spolu();
                }
                let prikaz = match c {
                    CastIptv::Hladat => {
                        self.zatvor_vod();
                        self.menu.nastav_aktivnu(self.cast_obsahu());
                        // H437: slovník mien staníc – číslice ovládača píšu prediktívne (voľba Nastavení)
                        let slovnik =
                            crate::pisanie::Slovnik::novy(self.u.stanice.iter().map(|s| s.meno.as_str()));
                        self.hladanie = Some(Box::new(
                            ZadanieTextu::nove(self.stupnica, POLE_HLADANIA, None)
                                .so_slovnikom(std::sync::Arc::new(slovnik))
                                .s_vychodom_vlavo(),
                        ));
                        return OdozvaStanic { prikaz: None, prekresli: self.cela() };
                    }
                    CastIptv::Oblubene | CastIptv::Historia | CastIptv::ZivaTv => {
                        self.zatvor_vod();
                        let p = self.otvor_kategoriu(Self::kategoria_casti(c), true);
                        self.menu.nastav_aktivnu(self.cast_obsahu());
                        return OdozvaStanic { prikaz: None, prekresli: p };
                    }
                    // H120: Filmy a Seriály v tej istej obrazovke – zameranie do stĺpca kategórií VOD
                    CastIptv::Filmy | CastIptv::Serialy => return self.otvor_vod(Self::druh_casti(c), true),
                    CastIptv::Zdroje => PrikazStanic::Zdroje,
                    CastIptv::Navrh => PrikazStanic::Navrh,
                    CastIptv::Stahovanie => PrikazStanic::Stahovanie,
                    CastIptv::Nastavenia => PrikazStanic::Nastavenia,
                    CastIptv::TvProgram => PrikazStanic::TvProgram,
                };
                self.menu.nastav_aktivnu(self.cast_obsahu());
                OdozvaStanic { prikaz: Some(prikaz), prekresli: self.cela() }
            }
            PrikazMenu::DoObsahu => {
                self.do_zony(ZonaZivej::Kategorie);
                OdozvaStanic { prikaz: None, prekresli: Self::spoj(prekresli, Some(self.stlpec.oblast())) }
            }
            PrikazMenu::Rozbalene(b) => {
                self.po_zmene_menu();
                OdozvaStanic { prikaz: Some(PrikazStanic::MenuRozbalene(b)), prekresli: self.cela() }
            }
            PrikazMenu::Spat => OdozvaStanic { prikaz: Some(PrikazStanic::Zavriet), prekresli: None },
            // menu bez OK: časť tejto obrazovky sa ukáže hneď, zameranie ostane v menu; Hľadať (klávesnica by
            // vzala klávesy) len cez OK. H120: Filmy a Seriály tiež – v stĺpci kategórie VOD, vpravo plagáty
            PrikazMenu::Nahlad(c) => match c {
                CastIptv::Filmy | CastIptv::Serialy => {
                    self.zrus_oblubene_spolu();
                    let o = self.otvor_vod(Self::druh_casti(c), false);
                    OdozvaStanic { prikaz: o.prikaz, prekresli: Self::spoj(o.prekresli, prekresli) }
                }
                // H452: Obľúbené so záložkami (zameranie ostane v menu)
                CastIptv::Oblubene => {
                    let o = self.otvor_oblubene(false);
                    OdozvaStanic { prikaz: o.prikaz, prekresli: Self::spoj(o.prekresli, prekresli) }
                }
                CastIptv::Hladat
                | CastIptv::Zdroje
                | CastIptv::Navrh
                | CastIptv::Stahovanie
                | CastIptv::Nastavenia
                | CastIptv::TvProgram => {
                    self.menu.nastav_aktivnu(self.cast_obsahu());
                    OdozvaStanic { prikaz: None, prekresli }
                }
                c => {
                    self.zrus_oblubene_spolu();
                    self.zatvor_vod();
                    let p = self.otvor_kategoriu(Self::kategoria_casti(c), false);
                    self.menu.nastav_aktivnu(self.cast_obsahu());
                    OdozvaStanic { prikaz: None, prekresli: Self::spoj(p, prekresli) }
                }
            },
        }
    }

    /// Menu bez OK: `Some(ms)` – hostiteľ po `ms` bez ďalšieho klávesu pošle [`UdalostStanic::Pokoj`]
    /// ([`LaveMenu::potrebny_pokoj`]).
    pub fn potrebny_pokoj(&self) -> Option<u32> {
        // H225 (skúška 11. 12.: „keď zájdem šípkou nižšie na inú kategóriu, musím kliknúť OK – zobraziť ihneď“)
        if self.kategoria_vod_na_nahlad().is_some() || self.zalozka_na_nahlad().is_some() {
            return Some(POKOJ_KATEGORIE_VOD_MS);
        }
        if self.zona != ZonaZivej::Menu || self.hladanie.is_some() {
            return None;
        }
        // H120 (bod 20 – „pôsobí pomaly“): časti sú v pamäti (stanice, kategórie VOD) – kratší pokoj
        match self.menu.potrebny_pokoj() {
            Some(ms) => Some(ms.min(POKOJ_NAHLADU_MS)),
            // H237: náhľad Filmov či Seriálov už je, položky nie – po ďalšom pokoji ich hostiteľ vypýta
            None => self.caka_polozky_v_menu().then_some(POKOJ_POLOZIEK_V_MENU_MS),
        }
    }

    /// **H237 (vlastník 12. 12.: „Všetky sa načíta nesmierne dlho – kým sa kurzorom nepresuniem na inú položku a
    /// potom nevrátim, tak ich ani nenačíta“):** zameranie v ľavom menu stojí na Filmoch či Seriáloch, ktorých náhľad
    /// je na obrazovke, a položky aktívnej kategórie (Všetky = celý katalóg) ešte nie sú ani vypýtané – mriežka
    /// ukazuje „Načítavam…“, ale hostiteľ ich v menu nepýta (H129/H131: kto len prechádza menu, nič nesťahuje).
    fn caka_polozky_v_menu(&self) -> bool {
        if self.zona != ZonaZivej::Menu || self.hladanie.is_some() || self.vod_polozky_v_menu {
            return false;
        }
        let Some(kn) = self.vod.as_ref() else { return false };
        kn.hladanie().is_none()
            && self.menu.zamerana() == Some(self.cast_obsahu())
            && kn.polozky().is_none()
            && kn.caka_na_polozky()
    }

    /// **H237:** hostiteľ smie vypýtať položky Filmov či Seriálov aj so zameraním v ľavom menu (po druhom pokoji na
    /// nich – [`POKOJ_POLOZIEK_V_MENU_MS`]).
    pub fn polozky_vod_v_menu(&self) -> bool {
        self.vod_polozky_v_menu
    }

    /// **H225:** kategória Filmov a Seriálov, na ktorej stojí zameranie v stĺpci a ktorej obsah ešte nie je ukázaný
    /// (nie Hľadať – to otvára klávesnicu, len OK).
    fn kategoria_vod_na_nahlad(&self) -> Option<PolozkaKategorii> {
        if self.zona != ZonaZivej::Kategorie || self.hladanie.is_some() {
            return None;
        }
        let kn = self.vod.as_ref().filter(|kn| kn.hladanie().is_none())?;
        let p = *self.vod_kategorie.get(self.stlpec.zamerana()?)?;
        (p != PolozkaKategorii::Hladat && p != kn.aktivna_kategoria()).then_some(p)
    }

    /// **H225:** obsah kategórie VOD po pokoji v stĺpci – zameranie ostáva v stĺpci; položky z pamäte knižnice,
    /// inak ich hostiteľ vypýta (`KniznicaVod::potrebne_polozky`).
    fn nahlad_kategorie_vod(&mut self, p: PolozkaKategorii) -> OdozvaStanic {
        let Some(kn) = self.vod.as_mut() else { return OdozvaStanic::default() };
        kn.vyber_kategoriu(p);
        kn.zameraj_mriezku(false);
        self.obnov_kategorie();
        OdozvaStanic { prikaz: None, prekresli: self.cela() }
    }

    /// Príkaz stĺpca kategórií.
    fn prikaz_stlpca(&mut self, p: PrikazStlpca, prekresli: Option<Obdlznik>) -> OdozvaStanic {
        // H452: Obľúbené – výber záložky Filmy · Seriály · TV
        if self.oblubene_spolu
            && let PrikazStlpca::Vyber(i) = p
        {
            let Some(&z) = self.zalozky_oblubenych().get(i) else { return OdozvaStanic::default() };
            return self.ukaz_zalozku(z, true);
        }
        if self.vod.is_some() {
            return self.prikaz_stlpca_vod(p, prekresli);
        }
        match p {
            PrikazStlpca::Vyber(i) => {
                let k = self.kategorie[i];
                let p = self.otvor_kategoriu(k, true);
                self.menu.nastav_aktivnu(self.cast_obsahu());
                OdozvaStanic { prikaz: None, prekresli: Self::spoj(p, Some(self.menu.oblast())) }
            }
            PrikazStlpca::DoMenu => {
                self.do_zony(ZonaZivej::Menu);
                OdozvaStanic { prikaz: None, prekresli: Self::spoj(prekresli, Some(self.menu.oblast())) }
            }
            PrikazStlpca::DoObsahu => {
                if self.filter.is_empty() {
                    self.do_zony(ZonaZivej::Kategorie);
                    return OdozvaStanic::default();
                }
                self.do_zony(ZonaZivej::Mriezka);
                OdozvaStanic { prikaz: None, prekresli: Self::spoj(prekresli, self.oblast_obsahu()) }
            }
            PrikazStlpca::Spat => OdozvaStanic { prikaz: Some(PrikazStanic::Zavriet), prekresli: None },
        }
    }

    fn kluc(&mut self, k: Kluc) -> OdozvaStanic {
        // H237: každý kláves – položky v menu až po ďalšom pokoji
        self.vod_polozky_v_menu = false;
        // H120: hľadanie vo Filmoch a Seriáloch – klávesnica knižnice
        if self.vod.as_ref().is_some_and(|kn| kn.hladanie().is_some()) {
            return self.kluc_hladania_vod(k);
        }
        if self.zona == ZonaZivej::Mriezka && self.vod.is_some() {
            return self.kluc_vod(k);
        }
        match self.zona {
            ZonaZivej::Menu => {
                let o = self.menu.udalost(UdalostMenu::Kluc(k));
                match o.prikaz {
                    Some(p) => self.prikaz_menu(p, o.prekresli),
                    None => OdozvaStanic { prikaz: None, prekresli: o.prekresli },
                }
            }
            ZonaZivej::Kategorie => {
                let o = self.stlpec.udalost(UdalostStlpca::Kluc(k));
                match o.prikaz {
                    Some(p) => self.prikaz_stlpca(p, o.prekresli),
                    None => OdozvaStanic { prikaz: None, prekresli: o.prekresli },
                }
            }
            ZonaZivej::Mriezka => self.kluc_mriezky(k),
            ZonaZivej::Zobrazenie => self.kluc_zobrazenia(k),
        }
    }

    /// Prepínač Mriežka · Riadky: OK prepne, ▼ do staníc, ◀ do kategórií.
    fn kluc_zobrazenia(&mut self, k: Kluc) -> OdozvaStanic {
        let obsah = OdozvaStanic { prikaz: None, prekresli: self.oblast_obsahu() };
        match k {
            Kluc::Ok => {
                self.nastav_riadky(!self.riadky);
                OdozvaStanic { prikaz: None, prekresli: self.oblast_obsahu() }
            }
            Kluc::Dole if !self.filter.is_empty() => {
                self.do_zony(ZonaZivej::Mriezka);
                self.posun_do_pohladu();
                obsah
            }
            Kluc::Vlavo => {
                self.do_zony(ZonaZivej::Kategorie);
                OdozvaStanic {
                    prikaz: None,
                    prekresli: Self::spoj(self.oblast_obsahu(), Some(self.stlpec.oblast())),
                }
            }
            Kluc::Spat => OdozvaStanic { prikaz: Some(PrikazStanic::Zavriet), prekresli: None },
            _ => OdozvaStanic::default(),
        }
    }

    fn kluc_mriezky(&mut self, k: Kluc) -> OdozvaStanic {
        let nic = OdozvaStanic::default();
        let n = self.filter.len();
        if n == 0 {
            if k == Kluc::Vlavo {
                self.do_zony(ZonaZivej::Kategorie);
                return OdozvaStanic { prikaz: None, prekresli: self.cela() };
            }
            return if k == Kluc::Spat {
                OdozvaStanic { prikaz: Some(PrikazStanic::Zavriet), prekresli: None }
            } else {
                nic
            };
        }
        let m = self.mriezka();
        let i = self.stanica_i;
        let nove = match k {
            Kluc::Vlavo if i.is_multiple_of(m.stlpcov) => {
                self.do_zony(ZonaZivej::Kategorie);
                return OdozvaStanic {
                    prikaz: None,
                    prekresli: Self::spoj(self.oblast_obsahu(), Some(self.stlpec.oblast())),
                };
            }
            Kluc::Vlavo => Some(i - 1),
            Kluc::Vpravo => Some(i + 1).filter(|&x| x < n && x / m.stlpcov == i / m.stlpcov),
            Kluc::Hore if i < m.stlpcov => {
                self.do_zony(ZonaZivej::Zobrazenie);
                return OdozvaStanic { prikaz: None, prekresli: self.oblast_obsahu() };
            }
            Kluc::Hore => i.checked_sub(m.stlpcov),
            Kluc::Dole => Some(i + m.stlpcov).filter(|&x| x < n).or_else(|| {
                // posledný rad je neúplný: na poslednú stanicu
                let posledny_rad = (n - 1) / m.stlpcov;
                (i / m.stlpcov < posledny_rad).then_some(n - 1)
            }),
            Kluc::Ok => {
                return OdozvaStanic { prikaz: Some(PrikazStanic::Prehraj(self.filter[i])), prekresli: None };
            }
            Kluc::Ponuka => {
                let s = self.filter[i];
                let v_oblubenych = self.aktivna == KategoriaStanic::Oblubene;
                let pridat = self.prepni_oblubenu(s).unwrap_or(false);
                let prikaz = Some(PrikazStanic::Oblubena(s, pridat));
                if !v_oblubenych {
                    // H205 d10: ★ na karte a počet Obľúbených v stĺpci – nie celá Živá TV
                    let (karta, stlpec) = (self.rozsah_karty(i), self.stlpec.oblast());
                    self.casti = vec![karta, stlpec];
                    return OdozvaStanic { prikaz, prekresli: Some(karta.spoj(&stlpec)) };
                }
                return OdozvaStanic { prikaz, prekresli: self.cela() };
            }
            Kluc::Spat => return OdozvaStanic { prikaz: Some(PrikazStanic::Zavriet), prekresli: None },
            k if crate::zoznam::je_skok(k) => {
                let mena: Vec<&str> = self.filter.iter().map(|&s| self.u.stanice[s].meno.as_str()).collect();
                crate::zoznam::skok(mena, i, k)
            }
            k if crate::zoznam::je_presun(k) => crate::zoznam::presun(k, i, n, m.radov * m.stlpcov),
            _ => None,
        };
        let Some(x) = nove.filter(|&x| x != i) else { return nic };
        let prvy = self.prvy_rad;
        self.stanica_i = x;
        self.posun_do_pohladu();
        if self.prvy_rad != prvy {
            return OdozvaStanic { prikaz: None, prekresli: self.oblast_obsahu() };
        }
        // H57: bez posunu mriežky sa mení len stará a nová karta a riadok pod mriežkou – dve časti
        // (`casti_prekreslenia`), `prekresli` je ich spoločný obdĺžnik
        let karty = self.rozsah_karty(i).spoj(&self.rozsah_karty(x));
        self.casti = vec![karty, self.oblast_dalej()];
        OdozvaStanic { prikaz: None, prekresli: Some(karty.spoj(&self.oblast_dalej())) }
    }

    /// Myš (H39): menu, stĺpec a karty staníc – kurzor zameria, klik = OK, koliesko posunie.
    pub fn mys(&mut self, m: Mys) -> OdozvaStanic {
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        if self.hladanie.is_some() {
            return OdozvaStanic::default();
        }
        let (x, y) = match m {
            Mys::Pohyb { x, y } | Mys::Stlacenie { x, y } | Mys::Pustenie { x, y } => (x, y),
            Mys::Koliesko { riadky } => {
                return match self.zona {
                    ZonaZivej::Menu => {
                        let o = self.menu.udalost(UdalostMenu::Mys(m));
                        OdozvaStanic { prikaz: None, prekresli: o.prekresli }
                    }
                    ZonaZivej::Kategorie => {
                        let o = self.stlpec.udalost(UdalostStlpca::Mys(m));
                        OdozvaStanic { prikaz: None, prekresli: o.prekresli }
                    }
                    ZonaZivej::Mriezka | ZonaZivej::Zobrazenie => {
                        self.kluc_mriezky(if riadky > 0 { Kluc::Dole } else { Kluc::Hore })
                    }
                };
            }
        };
        if x < self.menu.sirka() {
            let o = self.menu.udalost(UdalostMenu::Mys(m));
            if self.menu.v_menu() && self.zona != ZonaZivej::Menu {
                self.do_zony(ZonaZivej::Menu);
            }
            return match o.prikaz {
                Some(p) => self.prikaz_menu(p, o.prekresli),
                None => OdozvaStanic {
                    prikaz: None,
                    prekresli: Self::spoj(o.prekresli, Some(self.stlpec.oblast())),
                },
            };
        }
        if x < self.stlpec.koniec() {
            let o = self.stlpec.udalost(UdalostStlpca::Mys(m));
            if self.stlpec.v_stlpci() && self.zona != ZonaZivej::Kategorie {
                self.zona = ZonaZivej::Kategorie;
                self.menu.zameraj(false);
            }
            return match o.prikaz {
                Some(p) => self.prikaz_stlpca(p, o.prekresli),
                None => OdozvaStanic {
                    prikaz: None,
                    prekresli: Self::spoj(o.prekresli, Some(self.menu.oblast())),
                },
            };
        }
        // H120: plagáty VOD myšou nie (len menu a stĺpec)
        if self.vod.is_some() {
            return OdozvaStanic::default();
        }
        let mr = self.mriezka();
        let od = self.prvy_rad * mr.stlpcov;
        let po = (od + mr.radov * mr.stlpcov).min(self.filter.len());
        let Some(i) = (od..po).find(|&i| {
            let o = self.karta(i);
            x >= o.x && x <= o.x + o.w && y >= o.y && y <= o.y + o.h
        }) else {
            return OdozvaStanic::default();
        };
        let zmena = self.zona != ZonaZivej::Mriezka || self.stanica_i != i;
        self.stanica_i = i;
        if self.zona != ZonaZivej::Mriezka {
            self.do_zony(ZonaZivej::Mriezka);
        }
        match m {
            Mys::Stlacenie { .. } => OdozvaStanic {
                prikaz: Some(PrikazStanic::Prehraj(self.filter[i])),
                prekresli: zmena.then(|| self.cela()).flatten(),
            },
            _ if zmena => OdozvaStanic { prikaz: None, prekresli: self.cela() },
            _ => OdozvaStanic::default(),
        }
    }

    // ------------------------------------------------------------------------------------- kreslenie

    fn cas(&self, t: i64) -> String {
        let m = (t + i64::from(self.posun_s)).rem_euclid(86_400) / 60;
        format!("{}:{:02}", m / 60, m % 60)
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        self.kresli_s(v, mierka, true, None)
    }

    /// H57 (A 7483156962 bod 3): nakreslí len oblasť `o` (z `prekresli`, body) – podklad a prvky, ktoré do nej
    /// zasahujú (s rezervou na tieň a zväčšenie zameranej karty), v pôvodnom poradí. Vráti skutočný obdĺžnik
    /// výrezu (body, na celé obrazové body) a jeho obraz – bod po bode rovnaký ako ten istý kus z [`Self::kresli`].
    /// `s_menu = false` ako [`Self::kresli_bez_menu`].
    pub fn kresli_oblast(&self, v: &Vzhlad, mierka: f32, o: Obdlznik, s_menu: bool) -> (Obdlznik, Platno) {
        let k = self.kresli_s(v, mierka, s_menu, Some(&[o]));
        crate::kreslenie::vyrez(&k, o)
    }

    /// H57: časti poslednej oblasti `prekresli` – zmenené body ležia len v nich (pri pohybe v mriežke stará a nová
    /// karta a riadok pod mriežkou, ktoré sú od seba ďaleko). Prázdne = celá oblasť `prekresli`. Platí do
    /// ďalšej udalosti.
    pub fn casti_prekreslenia(&self) -> &[Obdlznik] {
        &self.casti
    }

    /// H57: nakreslí naraz len časti `casti` (napr. [`Self::casti_prekreslenia`]) a vráti výrez každej z nich
    /// (ako [`Self::kresli_oblast`]).
    pub fn kresli_casti(
        &self,
        v: &Vzhlad,
        mierka: f32,
        casti: &[Obdlznik],
        s_menu: bool,
    ) -> Vec<(Obdlznik, Platno)> {
        let mut k = Kreslic::novy(self.stupnica.sirka_plochy, H, mierka, v.tema.okolie);
        self.kresli_casti_do(&mut k, v, casti, s_menu)
    }

    /// H57 (A 7483156962 bod 4): obrazovka **bez ľavého menu** – menu ([`Self::menu`]) nakreslí hostiteľ na
    /// obsah sám (pás menu z pamäte ako pri S3 a Doplnkoch: `kresli_podlozky` + `kresli_polozky`). S menu
    /// nakresleným hostiteľom je obraz bod po bode rovnaký ako [`Self::kresli`].
    pub fn kresli_bez_menu(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        self.kresli_s(v, mierka, false, None)
    }

    fn kresli_s(&self, v: &Vzhlad, mierka: f32, s_menu: bool, oblast: Option<&[Obdlznik]>) -> Kreslic {
        let mut k = Kreslic::novy(self.stupnica.sirka_plochy, H, mierka, v.tema.okolie);
        self.kresli_s_do(&mut k, v, s_menu, oblast);
        k
    }

    /// H57 (A 7483156962 bod 6): nakreslí obrazovku do kresliča `k` (jeho mierka) – plátno a písmo (pamäť znakov) sa
    /// znova použijú, nová pamäť len pri inom rozmere. Bod po bode ako [`Self::kresli`] / [`Self::kresli_bez_menu`].
    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad, s_menu: bool) {
        k.priprav(self.stupnica.sirka_plochy, H, v.tema.okolie);
        self.kresli_s_do(k, v, s_menu, None);
    }

    /// H57: ako [`Self::kresli_casti`], ale do kresliča `k` (bez novej pamäte).
    pub fn kresli_casti_do(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        casti: &[Obdlznik],
        s_menu: bool,
    ) -> Vec<(Obdlznik, Platno)> {
        k.priprav(self.stupnica.sirka_plochy, H, v.tema.okolie);
        // H120 (vlastník 8. 12., bod 24): každá časť zvlášť s orezaním (H84 `nastav_orez` – body vnútri bod po bode
        // rovnako) – karty, ktoré do časti len zasahujú (rezerva na zväčšenie a tieň zameranej), kreslia len body
        // v nej; predtým sa pri kroku v mriežke kreslilo celých ~12 kariet okolo a riadok kariet nad riadkom pod
        // mriežkou
        let (pw, ph, m) = (k.p.sirka, k.p.vyska, k.mierka);
        let vysledok = casti
            .iter()
            .map(|&o| {
                let x0 = ((o.x * m).floor().max(0.0) as usize).min(pw);
                let y0 = ((o.y * m).floor().max(0.0) as usize).min(ph);
                let x1 = (((o.x + o.w) * m).ceil().max(0.0) as usize).min(pw).max(x0);
                let y1 = (((o.y + o.h) * m).ceil().max(0.0) as usize).min(ph).max(y0);
                k.nastav_orez(Some((x0, y0, x1, y1)));
                self.kresli_s_do(k, v, s_menu, Some(&[o]));
                crate::kreslenie::vyrez(k, o)
            })
            .collect();
        k.nastav_orez(None);
        vysledok
    }

    /// `oblast` = kresliť len prvky, ktoré do nej zasahujú (zvyšok plátna je len podklad).
    fn kresli_s_do(&self, k: &mut Kreslic, v: &Vzhlad, s_menu: bool, oblast: Option<&[Obdlznik]>) {
        let dnu = |r: Obdlznik| oblast.is_none_or(|o| o.iter().any(|o| o.prekryva(&r)));
        if let Some(z) = &self.hladanie {
            z.kresli_namiesto(k, v, oblast);
            return;
        }
        // H120: hľadanie vo Filmoch alebo Seriáloch – klávesnica knižnice
        if let Some(z) = self.vod.as_ref().and_then(|kn| kn.hladanie()) {
            z.kresli_namiesto(k, v, oblast);
            return;
        }
        // stĺpec v jazyku obrazovky (texty Obľúbené, Všetky, Výsledky a nadpis)
        let mut s = self.stlpec.clone();
        s.prepis_mena(self.polozky_stlpca(v.jazyk));
        s.nastav_nadpis(texty::text(v.jazyk, "menu.kategorie"));
        // H57: pozadie a sklenené podložky stĺpca a menu (tieň, lem) sa nemenia s obsahom – podklad v pamäti
        let menu_v_podklade = s_menu && !self.menu.nad_obsahom();
        podklad(k, v, &s, menu_v_podklade.then_some(&self.menu), oblast);
        if dnu(rozsirene(s.oblast(), REZERVA)) {
            s.kresli_polozky(k, v);
        }
        match &self.vod {
            Some(kn) => self.obsah_vod(k, v, kn, &dnu),
            None => self.obsah(k, v, &dnu),
        }
        if s_menu && (!menu_v_podklade || dnu(rozsirene(self.menu.oblast(), REZERVA))) {
            if self.menu.nad_obsahom()
                && let Some(m) = k.merania.as_mut()
            {
                // obsah pod menu je stlmený a zakrytý – merajú sa len texty menu
                m.clear();
            }
            if menu_v_podklade {
                self.menu.kresli_polozky(k, v);
            } else {
                self.menu.kresli_na(k, v);
            }
        }
        if let Some(c) = &self.cislo
            && super::cislo::oblast(&self.stupnica, Some(c)).is_some_and(dnu)
        {
            super::cislo::kresli(k, v, &self.stupnica, c);
        }
    }

    /// Rozsah karty `i` na obrazovke aj so zväčšením a tieňom pri zameraní (pre čiastočné prekreslenie).
    fn rozsah_karty(&self, i: usize) -> Obdlznik {
        rozsirene(self.karta(i), REZERVA)
    }

    /// Kam karta `i` naozaj kreslí: zameraná so zväčšením a tieňom, inak len lem a vyhladenie okraja.
    fn kresba_karty(&self, i: usize, zamerana: bool) -> Obdlznik {
        rozsirene(self.karta(i), if zamerana { REZERVA } else { 2.0 })
    }

    /// Riadok pod mriežkou s celým menom zameranej stanice a reláciami (body).
    fn oblast_dalej(&self) -> Obdlznik {
        let (m, st) = (self.mriezka(), &self.stupnica);
        let v = rez_mena(st).velkost;
        rozsirene(Obdlznik::novy(m.x, m.dalej_z - 1.3 * v, m.w, 1.8 * v), 4.0)
    }

    fn obsah(&self, k: &mut Kreslic, v: &Vzhlad, dnu: &dyn Fn(Obdlznik) -> bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let m = self.mriezka();
        // nadpis kategórie, počet a zdroj (pás nad mriežkou)
        if dnu(Obdlznik::novy(m.x - REZERVA, 0.0, self.stupnica.sirka_plochy - m.x + REZERVA, m.y)) {
            self.hlavicka(k, v, &m);
        }
        if self.filter.is_empty() {
            if dnu(Obdlznik::novy(
                m.x - REZERVA,
                m.y - REZERVA,
                self.stupnica.sirka_plochy - m.x + REZERVA,
                H - m.y + REZERVA,
            )) {
                self.prazdna(k, v, &m);
            }
            return;
        }
        let od = self.prvy_rad * m.stlpcov;
        let po = (od + m.radov * m.stlpcov).min(self.filter.len());
        let zam = (self.zona == ZonaZivej::Mriezka).then_some(self.stanica_i);
        for i in od..po {
            if dnu(self.kresba_karty(i, zam == Some(i))) {
                self.riadok_stanice(k, v, &m, i, zam == Some(i));
            }
        }
        // posuvník
        let radov = self.filter.len().div_ceil(m.stlpcov);
        let sw = r(prvky_tv::SIRKA_POSUVNIKA);
        let vyska = m.radov as f32 * (m.karta_h + m.medzera) - m.medzera;
        if dnu(rozsirene(Obdlznik::novy(pravy(&self.stupnica) - sw, m.y, sw, vyska), 4.0)) {
            prvky_tv::posuvnik(
                k,
                t,
                pravy(&self.stupnica) - sw,
                m.y,
                sw,
                vyska,
                self.prvy_rad as f32,
                m.radov as f32,
                radov as f32,
            );
        }
        // zameraná stanica: celé meno (na karte býva skrátené), práve beží · ďalej
        if let Some(i) = zam
            && dnu(self.oblast_dalej())
        {
            let s_i = self.filter[i];
            let mut c: Vec<String> = vec![self.u.stanice[s_i].meno.clone()];
            match self.program.get(&s_i) {
                Some((None, None)) => c.push(texty::text(j, "iptv.stanice.bez_programu").to_string()),
                Some((teraz, dalej)) => {
                    if let Some(rel) = teraz {
                        c.push(texty::text_s(
                            j,
                            "iptv.stanice.teraz",
                            &[("cas", &self.cas(rel.od)), ("nazov", &rel.nazov)],
                        ));
                    }
                    if let Some(d) = dalej {
                        c.push(texty::text_s(
                            j,
                            "iptv.stanice.dalej",
                            &[("cas", &self.cas(d.od)), ("nazov", &d.nazov)],
                        ));
                    }
                }
                None => {}
            }
            let txt = skrat(k, &c.join(" · "), m.w, rez_mena(st));
            k.text(&txt, m.x, m.dalej_z, rez_mena(st), t.text_druhy);
        }
    }

    /// Nadpis kategórie s počtom, vpravo zdroj so stavom.
    fn hlavicka(&self, k: &mut Kreslic, v: &Vzhlad, m: &Mriezka) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let nadpis = self.text_kategorie(j, self.aktivna);
        // H116: nadpis tučne o 1/3 menší, prvky hlavičky rezom názvu karty
        let (rn, rp) = (rez_nadpisu(st), rez_mena(st));
        let zdroj_w = (k.sirka(&self.u.zdroj, rp) + r(28.0)).min(m.w * 0.3);
        let pocet = self.filter.len().to_string();
        let ph = rp.velkost * (1.0 - 2.0 * DOLE) + r(8.0);
        let pw = k.sirka(&pocet, rp) + 2.0 * r(10.0);
        let py0 = m.nadpis_z - rn.velkost * 0.5 - ph / 2.0 + rn.velkost * 0.1;
        // prepínač Mriežka · Riadky vľavo od zdroja; keď by sa nadpis kategórie nezmestil celý, meno zdroja sa
        // vynechá (prednosť: nadpis, prepínač, zdroj – pri veľkom písme a menu s názvami)
        let (_, sw0) = self.prepinac(k, j, self.stupnica.sirka_plochy, py0, ph);
        let celok = k.sirka(&nadpis, rn) + pw + r(40.0) + sw0[0] + sw0[1] + r(36.0) + zdroj_w;
        let so_zdrojom = !self.u.zdroj.is_empty() && celok <= m.w;
        let x1 = if so_zdrojom { pravy(&self.stupnica) - zdroj_w - r(36.0) } else { pravy(&self.stupnica) };
        let (po, sw) = self.prepinac(k, j, x1, py0, ph);
        let zam = self.zona == ZonaZivej::Zobrazenie;
        let fill = if zam { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
        k.obdlznik(po.x, po.y, po.w, po.h, po.h / 2.0, fill);
        let mut sx = po.x;
        for (n, kl) in ["iptv.ziva.mriezka", "iptv.ziva.riadky"].iter().enumerate() {
            let vybrany = (n == 1) == self.riadky;
            let farba = if vybrany || zam { t.text } else { t.text_druhy };
            k.text_v_strede(texty::text(j, kl), sx, sw[n], zakladna_v_strede(po.y, po.h, rp), rp, farba);
            if vybrany {
                // zvolené zobrazenie: pásik pod textom (stav tvarom, nie len farbou)
                k.obdlznik(sx + r(12.0), po.y + po.h - r(5.0), sw[n] - r(24.0), r(3.0), r(1.5), t.text);
            }
            sx += sw[n];
        }
        if zam {
            prvky_tv::zameranie(k, t, po.x, po.y, po.w, po.h, po.h / 2.0);
        }
        let nadpis = skrat(k, &nadpis, po.x - m.x - pw - r(40.0), rn);
        let nx = k.text(&nadpis, m.x, m.nadpis_z, rn, t.text).max(m.x + k.sirka(&nadpis, rn));
        let py = py0;
        k.obdlznik(nx + r(14.0), py, pw, ph, ph / 2.0, t.plocha_vyssia);
        k.text(&pocet, nx + r(14.0) + r(10.0), zakladna_v_strede(py, ph, rp), rp, t.text_druhy);
        if so_zdrojom {
            let zdroj = skrat(k, &self.u.zdroj, zdroj_w - r(28.0), rp);
            let zw = k.sirka(&zdroj, rp);
            let zx = pravy(&self.stupnica) - zw;
            let zz = zakladna_v_strede(py, ph, rp);
            k.text(&zdroj, zx, zz, rp, t.text_druhy);
            // bodka stavu (zdroj načítaný)
            let d = rp.velkost * 0.45;
            k.kruh(zx - r(10.0) - d / 2.0, py + ph / 2.0, d / 2.0, t.uspech);
        }
    }

    /// Prázdna kategória: hlásenie namiesto mriežky.
    fn prazdna(&self, k: &mut Kreslic, v: &Vzhlad, m: &Mriezka) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let kl = match self.aktivna {
            KategoriaStanic::Oblubene => "iptv.stanice.ziadne_oblubene",
            KategoriaStanic::Historia => "iptv.stanice.ziadna_historia",
            KategoriaStanic::Vysledky if self.vysledky.is_none() => "iptv.stanice.hladam",
            KategoriaStanic::Vysledky => "iptv.stanice.nic",
            _ => "iptv.stanice.nic",
        };
        for (n, riadok) in prvky_tv::zalom(k, texty::text(j, kl), m.w, st.text).iter().take(3).enumerate() {
            k.text(
                riadok,
                m.x,
                m.y + HORE * st.text.velkost + n as f32 * rozstup_riadkov(st.text),
                st.text,
                t.text_druhy,
            );
        }
    }

    /// Riadok stanice (zobrazenie Riadky): číslo, logo 2 : 1, meno s ikonami archívu a obľúbenej, práve beží
    /// s časom od–do a tenký priebeh; zameraný má akcentovú plochu a rámik (bez zväčšenia – zoznam).
    /// **H202:** to isté je karta Mriežky v dvoch stĺpcoch – pod menom len názov práve vysielanej relácie (EPG; čas
    /// ukazuje priebeh, ďalšia relácia je v riadku pod mriežkou).
    fn riadok_stanice(&self, k: &mut Kreslic, v: &Vzhlad, m: &Mriezka, i: usize, zamerana: bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let o = self.karta(i);
        let s_i = self.filter[i];
        let s = &self.u.stanice[s_i];
        let (x, y, w, h) = (o.x, o.y, o.w, o.h);
        let fill = if zamerana { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha };
        k.obdlznik(x, y, w, h, r(12.0), fill);
        k.lem_svetla(x, y, w, h, r(12.0), 1.0, 0xFFFFFF, if t.tmava { 45 } else { 130 });
        let farba2 = if zamerana { t.text } else { t.text_druhy };
        // H116: meno tučne a relácie rezom názvu karty (nadpisy riadkov boli „strašne veľké“ – TV text)
        let (rm, rr) = (tucny(rez_mena(st)), rez_mena(st));
        // číslo vpravo zarovnané v stĺpci na štyri číslice; H202: v Mriežke (dva stĺpce) pred menom – na meno
        // a reláciu ostane viac miesta
        let c = s.cislo.to_string();
        let zz = y + r(10.0) + HORE * rm.velkost;
        let x0 = x + r(16.0);
        let lx = if self.riadky {
            let cw = k.sirka_cisel("0000", rm);
            k.cisla(&c, x0 + cw - k.sirka_cisel(&c, rm), zz, rm, farba2);
            x0 + cw + r(16.0)
        } else {
            x0 - r(6.0)
        };
        // logo 2 : 1 vo výške riadku
        let lh = m.logo_h;
        let (ly, lw) = (y + r(10.0), m.logo_h * 2.0);
        k.obdlznik(lx, ly, lw, lh, r(8.0), zmiesaj(fill, t.okolie, 90));
        if let Some(p) = self.loga.get(&s_i) {
            let pad = r(4.0);
            let mm = ((lw - 2.0 * pad) / p.w as f32).min((lh - 2.0 * pad) / p.h as f32);
            let (pw, phh) = (p.w as f32 * mm, p.h as f32 * mm);
            k.obraz(&p.body, p.w, p.h, lx + (lw - pw) / 2.0, ly + (lh - phh) / 2.0, pw, phh, 0.0);
        }
        // meno (vpravo ikony archívu a obľúbenej), pod ním práve beží s časom
        let tx = lx + lw + r(20.0);
        let koniec = x + w - r(16.0);
        let si = rm.velkost * 1.1;
        let mut ikony_x = koniec;
        if self.oblubene.contains(&s_i) {
            ikony_x -= si;
            k.ikona(Ikona::Hviezda, ikony_x, zz - si * 0.85, si, if zamerana { t.text } else { t.hviezda });
            ikony_x -= r(10.0);
        }
        if s.archiv {
            ikony_x -= si;
            k.ikona(Ikona::Historia, ikony_x, zz - si * 0.85, si, farba2);
            ikony_x -= r(10.0);
        }
        let mut nx = tx;
        if !self.riadky {
            k.cisla(&c, tx, zz, rm, farba2);
            nx += k.sirka_cisel(&c, rm) + r(10.0);
        }
        let meno = skrat(k, &s.meno, ikony_x - nx - r(8.0), rm);
        k.text(&meno, nx, zz, rm, t.text);
        let z2 = zz - DOLE * rm.velkost + r(6.0) + HORE * rr.velkost;
        let tw = koniec - tx;
        match self.program.get(&s_i) {
            Some((Some(rel), dalej)) => {
                let cas = match rel.koniec {
                    Some(kn) => format!("{}–{}", self.cas(rel.od), self.cas(kn)),
                    None => self.cas(rel.od),
                };
                // H116: celý názov relácie; ďalšia relácia za ňou, keď sa zmestí celá (EPG v riadku). H202: v Mriežke
                // (dva stĺpce) len názov relácie – čas ukazuje priebeh
                let txt = if self.riadky {
                    let teraz = format!("{cas} · {}", rel.nazov);
                    let dalej = dalej.as_ref().map(|d| {
                        texty::text_s(
                            j,
                            "iptv.stanice.dalej",
                            &[("cas", &self.cas(d.od)), ("nazov", &d.nazov)],
                        )
                    });
                    match dalej {
                        Some(d) if k.sirka(&format!("{teraz} · {d}"), rr) <= tw => format!("{teraz} · {d}"),
                        _ => skrat(k, &teraz, tw, rr),
                    }
                } else {
                    skrat(k, &rel.nazov, tw, rr)
                };
                k.text(&txt, tx, z2, rr, farba2);
                if let Some(kn) = rel.koniec.filter(|&kn| kn > rel.od) {
                    let minuta = self.teraz - (self.teraz + i64::from(self.posun_s)).rem_euclid(60);
                    let podiel = ((minuta - rel.od) as f32 / (kn - rel.od) as f32).clamp(0.0, 1.0);
                    let by = y + h - r(9.0);
                    k.obdlznik(tx, by, tw, r(4.0), r(2.0), zmiesaj(fill, t.text, 30));
                    k.obdlznik(tx, by, tw * podiel, r(4.0), r(2.0), t.akcent);
                }
            }
            Some((None, _)) => {
                let txt = skrat(k, texty::text(j, "iptv.stanice.bez_programu"), tw, rr);
                k.text(&txt, tx, z2, rr, farba2);
            }
            None => {}
        }
        if zamerana {
            prvky_tv::zameranie(k, t, x, y, w, h, r(12.0));
        }
    }

    /// Prepínač Mriežka · Riadky v hlavičke: obdĺžnik pri pravom okraji `x1` (body) a šírky segmentov.
    fn prepinac(&self, k: &Kreslic, j: texty::Jazyk, x1: f32, py: f32, ph: f32) -> (Obdlznik, [f32; 2]) {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let w = ["iptv.ziva.mriezka", "iptv.ziva.riadky"]
            .map(|kl| k.sirka(texty::text(j, kl), rez_mena(st)) + r(28.0));
        let spolu = w[0] + w[1];
        (Obdlznik::novy(x1 - spolu, py, spolu, ph), w)
    }
}

/// Odozva obrazovky (rovnaká ako pri zozname staníc).
pub type OdozvaStanic = super::stanice::OdozvaStanic;

/// H57: rezerva okolo prvku pri čiastočnom prekreslení (body) – zväčšenie zameranej karty o 5 % a mäkký tieň
/// (rozsah 24 bodov).
const REZERVA: f32 = 40.0;

/// Obdĺžnik rozšírený o `d` bodov na každú stranu.
fn rozsirene(o: Obdlznik, d: f32) -> Obdlznik {
    Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d)
}

/// H57: od čoho podklad Živej TV závisí – téma, mierka, rozmer plátna, stĺpec kategórií a podložky menu.
#[derive(Debug, Clone, PartialEq)]
struct KlucPodkladu {
    tema: orchidea_vzhlad::tema::Tema,
    mierka: u32,
    rozmer: (usize, usize),
    stlpec: (StupnicaTv, u32, u32),
    menu: Option<crate::lave_menu::KlucPodkladuMenu>,
}

thread_local! {
    /// Posledný podklad Živej TV (jeden – pri 1920 × 1080 je to 8 MB).
    static PODKLAD: std::cell::RefCell<Option<(KlucPodkladu, Vec<u32>)>> = const { std::cell::RefCell::new(None) };
}

/// H57 (A 7483156962 bod 2): farebné pozadie, podložka stĺpca kategórií a podložky ľavého menu – tiene, lemy
/// a sklo boli ~85 % kreslenia Živej TV a s obsahom sa nemenia; nakreslia sa raz a potom sa len skopírujú.
/// H120 (bod 24): pri čiastočnom kreslení (`oblast`) sa z pamäte skopírujú len riadky a stĺpce častí (pri pohybe
/// v mriežke dve karty a riadok pod ňou namiesto celých 8 MB) – zvyšok plátna sa z výrezov nepoužije.
fn podklad(
    k: &mut Kreslic,
    v: &Vzhlad,
    s: &StlpecKategorii,
    menu: Option<&LaveMenu<CastIptv>>,
    oblast: Option<&[Obdlznik]>,
) {
    let kluc = KlucPodkladu {
        tema: *v.tema,
        mierka: k.mierka.to_bits(),
        rozmer: (k.p.sirka, k.p.vyska),
        stlpec: s.kluc_podlozky(),
        menu: menu.map(|m| m.kluc_podkladu()),
    };
    let hotove = PODKLAD.with(|c| match &*c.borrow() {
        Some((kl, body)) if *kl == kluc => {
            match oblast {
                Some(casti) => {
                    let (pw, ph, m) = (k.p.sirka, k.p.vyska, k.mierka);
                    for o in casti {
                        // H131 (nález H129 d5): zápornú šírku či výšku zdola obmedziť – inak panika výrezu
                        let x0 = ((o.x * m).floor().max(0.0) as usize).min(pw);
                        let x1 = (((o.x + o.w) * m).ceil().max(0.0) as usize).min(pw).max(x0);
                        let y0 = ((o.y * m).floor().max(0.0) as usize).min(ph);
                        let y1 = (((o.y + o.h) * m).ceil().max(0.0) as usize).min(ph).max(y0);
                        for y in y0..y1 {
                            let r = y * pw;
                            k.p.body[r + x0..r + x1].copy_from_slice(&body[r + x0..r + x1]);
                        }
                    }
                }
                None => k.p.body.copy_from_slice(body),
            }
            true
        }
        _ => false,
    });
    if hotove {
        return;
    }
    // H120: podklad do pamäte vždy celý (pri čiastočnom kreslení s orezaním by inak ostal nedokreslený)
    let orez = k.orez();
    k.nastav_orez(None);
    prvky_tv::pozadie_domova(k, v.tema, PozadieDomova::Farebne, None, s.kluc_podlozky().0.okraje);
    s.kresli_podlozku(k, v);
    if let Some(m) = menu {
        m.kresli_podlozky(k, v);
    }
    PODKLAD.with(|c| *c.borrow_mut() = Some((kluc, k.p.body.clone())));
    k.nastav_orez(orez);
}

/// H120 (vlastník 8. 12., bod 20 – náhľad „pôsobí pomaly“): pokoj v ľavom menu pred náhľadom časti. Stanice aj
/// kategórie VOD sú v pamäti, kreslenie ~180–210 ms (02 X96) – 300 ms pokoja ([`crate::lave_menu::POKOJ_MENU_MS`])
/// sa skracuje; pri držanej šípke (opakovanie ≤ 125 ms) náhľad stále nepríde.
pub const POKOJ_NAHLADU_MS: u32 = 200;
/// **H225:** pokoj po pohybe v stĺpci kategórií Filmov a Seriálov, kým sa ukáže obsah zameranej kategórie (rýchle
/// prechádzanie šípkou nežiada každú kategóriu).
pub const POKOJ_KATEGORIE_VOD_MS: u32 = 300;
/// **H237:** ďalší pokoj po náhľade Filmov či Seriálov v ľavom menu (spolu ~1,4 s od zastavenia na nich), kým hostiteľ
/// vypýta položky aktívnej kategórie (Všetky – celý katalóg poskytovateľa). Prechádzanie menu nič nesťahuje (H131),
/// zastavenie a pozeranie áno – bez ▶ a bez pohybu v stĺpci.
pub const POKOJ_POLOZIEK_V_MENU_MS: u32 = 1200;

/// **H120 (vlastník 8. 12., bod 20): Filmy a Seriály bez OK a bez prechodu do inej obrazovky.** Náhľad (alebo OK)
/// Filmov či Seriálov v ľavom menu nechá tú istú obrazovku: stĺpec kategórií sa hneď zmení na kategórie VOD (z
/// pamäte hostiteľa, [`ZivaTv::nastav_vod_udaje`]) a vpravo je mriežka plagátov vloženej knižnice
/// ([`KniznicaVod::vlozena`]). Živá TV vybavuje menu, stĺpec a prechody (◀ v prvom stĺpci mriežky do stĺpca, Späť
/// späť na stanice); pohyb v mriežke, položky a plagáty knižnica. Hostiteľ dodáva údaje cez
/// [`ZivaTv::vod_udalost`] a pýta si ich z [`ZivaTv::vod_mut`] (`potrebne_polozky`, `potrebne_plagaty`).
impl ZivaTv {
    /// Kategórie VOD (filmy, seriály) od hostiteľa – náhľad Filmov a Seriálov ich ukáže hneď. Vráti oblasť na
    /// prekreslenie, keď sú Filmy alebo Seriály na obrazovke.
    pub fn nastav_vod_udaje(&mut self, u: UdajeVod) -> Option<Obdlznik> {
        self.verzia = crate::domov::nova_verzia();
        for kn in [self.vod.as_mut(), self.vod_odlozena.as_mut()].into_iter().flatten() {
            kn.nastav_udaje(u.clone());
        }
        self.vod_udaje = Some(u);
        self.vod.as_ref()?;
        self.obnov_kategorie();
        self.cela()
    }

    /// Filmy alebo Seriály na obrazovke ako po OK v ľavom menu (`do_stlpca`) alebo po náhľade (zameranie ostane).
    /// Príkaz [`PrikazStanic::Vod`] = kategórie VOD ešte nie sú.
    pub fn ukaz_vod(&mut self, druh: DruhVod, do_stlpca: bool) -> OdozvaStanic {
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        self.zrus_oblubene_spolu();
        self.otvor_vod(druh, do_stlpca)
    }

    /// Má obrazovka stanice (nie len kategórie zdroja – H82)?
    pub fn ma_stanice(&self) -> bool {
        !self.u.stanice.is_empty()
    }

    /// Položky stĺpca kategórií pri Filmoch a Seriáloch (prázdne pri staniciach).
    pub fn vod_kategorie(&self) -> &[PolozkaKategorii] {
        &self.vod_kategorie
    }

    /// Má obrazovka kategórie VOD (náhľad bez čakania)?
    pub fn ma_vod_udaje(&self) -> bool {
        self.vod_udaje.is_some()
    }

    /// Vložená knižnica, keď sú na obrazovke Filmy alebo Seriály.
    pub fn vod(&self) -> Option<&KniznicaVod> {
        self.vod.as_deref()
    }

    /// Vložená knižnica (hostiteľ si z nej pýta položky a plagáty – obraz sa tým nemení).
    pub fn vod_mut(&mut self) -> Option<&mut KniznicaVod> {
        self.vod.as_deref_mut()
    }

    /// Píše sa text (hľadanie staníc alebo titulov)?
    pub fn pise_text(&self) -> bool {
        self.hladanie.is_some() || self.vod.as_ref().is_some_and(|kn| kn.hladanie().is_some())
    }

    /// Údaje knižnice od hostiteľa (položky, chyba, plagát, výsledky hľadania). Plagát odloženej knižnice (náhľad
    /// skončil) sa len uloží.
    pub fn vod_udalost(&mut self, u: UdalostVod) -> OdozvaStanic {
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        let nic = OdozvaStanic::default();
        let Some(kn) = self.vod.as_mut() else {
            if let Some(kn) = self.vod_odlozena.as_mut() {
                kn.udalost(u);
            }
            return nic;
        };
        let plagat = matches!(u, UdalostVod::Plagat(..));
        if kn.udalost(u).prekresli.is_none() {
            return nic;
        }
        if plagat {
            // H120 (bod 24): plagát mení len mriežku – výrez, nie celá obrazovka
            return OdozvaStanic { prikaz: None, prekresli: Some(kn.oblast_vlozenej()) };
        }
        // položky alebo výsledky: počty v stĺpci a mriežka (zameranie v mriežke len tam, kde bolo)
        if self.zona != ZonaZivej::Mriezka {
            kn.zameraj_mriezku(false);
        }
        self.obnov_kategorie();
        OdozvaStanic { prikaz: None, prekresli: Self::spoj(self.oblast_obsahu(), Some(self.stlpec.oblast())) }
    }

    /// H120 (vlastník 8. 12., bod 24 – „rýchle ako blesk“): logo alebo program viditeľnej stanice `s` menia len jej
    /// kartu (a riadok pod mriežkou pri zameranej) – časti ([`Self::casti_prekreslenia`]) namiesto celého obsahu
    /// (predtým každé logo prekreslilo celú mriežku a kláves čakal za ňou).
    fn prekresli_stanicu(&mut self, s: usize) -> OdozvaStanic {
        if self.hladanie.is_some() || self.vod.is_some() {
            return OdozvaStanic::default();
        }
        let m = self.mriezka();
        let od = (self.prvy_rad * m.stlpcov).min(self.filter.len());
        let po = (od + m.radov * m.stlpcov).min(self.filter.len());
        let Some(i) = (od..po).find(|&i| self.filter[i] == s) else { return OdozvaStanic::default() };
        let karta = self.rozsah_karty(i);
        self.casti = vec![karta];
        if self.zona == ZonaZivej::Mriezka && i == self.stanica_i {
            self.casti.push(self.oblast_dalej());
        }
        let p = self.casti.iter().fold(karta, |a, b| a.spoj(b));
        OdozvaStanic { prikaz: None, prekresli: Some(p) }
    }

    /// Časť menu, ktorú obsah ukazuje.
    fn cast_obsahu(&self) -> CastIptv {
        match (&self.vod, self.aktivna) {
            _ if self.oblubene_spolu => CastIptv::Oblubene,
            (Some(kn), _) if kn.druh() == DruhVod::Filmy => CastIptv::Filmy,
            (Some(_), _) => CastIptv::Serialy,
            // H452: kategória Obľúbené v stĺpci Živej TV patrí Živej TV (časť Obľúbené má záložky)
            (None, KategoriaStanic::Oblubene) => CastIptv::ZivaTv,
            (None, KategoriaStanic::Historia) => CastIptv::Historia,
            (None, _) => CastIptv::ZivaTv,
        }
    }

    /// Kategória staníc časti menu (Obľúbené, História, Živá TV = Všetky).
    fn kategoria_casti(c: CastIptv) -> KategoriaStanic {
        match c {
            CastIptv::Oblubene => KategoriaStanic::Oblubene,
            CastIptv::Historia => KategoriaStanic::Historia,
            _ => KategoriaStanic::Vsetky,
        }
    }

    fn druh_casti(c: CastIptv) -> DruhVod {
        if c == CastIptv::Serialy { DruhVod::Serialy } else { DruhVod::Filmy }
    }

    /// Obdĺžnik mriežky plagátov – od mriežky staníc po spodný okraj bezpečnej plochy.
    fn obdlznik_vod(&self) -> Obdlznik {
        let m = self.mriezka();
        Obdlznik::novy(m.x, m.y, m.w, (H - self.stupnica.akcia_y() - m.y).max(1.0))
    }

    /// Položky stĺpca kategórií v jazyku `j` (stanice alebo VOD).
    fn polozky_stlpca(&self, j: texty::Jazyk) -> Vec<Kategoria> {
        if self.oblubene_spolu {
            return self
                .zalozky_oblubenych()
                .into_iter()
                .map(|z| Kategoria {
                    nazov: texty::text(j, z.kluc()).to_string(),
                    pocet: u32::try_from(self.pocet_zalozky(z)).ok(),
                })
                .collect();
        }
        match &self.vod {
            Some(kn) => self
                .vod_kategorie
                .iter()
                .map(|&p| Kategoria { nazov: kn.text_polozky(j, p), pocet: kn.pocet_polozky(p) })
                .collect(),
            None => self
                .kategorie
                .iter()
                .map(|&k| Kategoria { nazov: self.text_kategorie(j, k), pocet: self.pocet_kategorie(k) })
                .collect(),
        }
    }

    /// Filmy alebo Seriály na obrazovke (náhľad – zameranie ostáva v menu; OK – do stĺpca kategórií). Bez kategórií
    /// v pamäti ich hostiteľ načíta ([`PrikazStanic::Vod`]); stĺpec dovtedy ukáže Hľadať a Všetky.
    fn otvor_vod(&mut self, druh: DruhVod, do_stlpca: bool) -> OdozvaStanic {
        self.otvor_vod_s(druh, do_stlpca, false)
    }

    /// **H452:** záložky Obľúbených v poradí Filmy · Seriály · TV – Filmy a Seriály len pri zdroji s VOD (Xtream).
    pub fn zalozky_oblubenych(&self) -> Vec<ZalozkaOblubenych> {
        let mut v = Vec::with_capacity(3);
        if self.u.vod {
            v.extend([ZalozkaOblubenych::Filmy, ZalozkaOblubenych::Serialy]);
        }
        v.push(ZalozkaOblubenych::Tv);
        v
    }

    /// **H452:** záložka Obľúbených na obrazovke (`None` = Obľúbené nie sú otvorené).
    pub fn zalozka_oblubenych(&self) -> Option<ZalozkaOblubenych> {
        if !self.oblubene_spolu {
            return None;
        }
        Some(match self.vod.as_ref().map(|kn| kn.druh()) {
            Some(DruhVod::Filmy) => ZalozkaOblubenych::Filmy,
            Some(DruhVod::Serialy) => ZalozkaOblubenych::Serialy,
            None => ZalozkaOblubenych::Tv,
        })
    }

    /// **H452:** počet obľúbených v záložke `z`.
    fn pocet_zalozky(&self, z: ZalozkaOblubenych) -> usize {
        match z.druh() {
            Some(d) => self.oblubene_vod.iter().filter(|&&(x, _)| x == d).count(),
            None => self.oblubene.len(),
        }
    }

    /// **H452:** Obľúbené z ľavého menu – naposledy vybraná záložka, inak prvá neprázdna v poradí Filmy · Seriály ·
    /// TV (všetky prázdne = prvá). `do_stlpca` (OK) – zameranie do stĺpca záložiek; náhľad ho nechá v menu.
    fn otvor_oblubene(&mut self, do_stlpca: bool) -> OdozvaStanic {
        let zalozky = self.zalozky_oblubenych();
        let z = self
            .posledna_zalozka
            .filter(|z| zalozky.contains(z))
            .or_else(|| zalozky.iter().copied().find(|&z| self.pocet_zalozky(z) > 0))
            .unwrap_or(zalozky[0]);
        self.oblubene_spolu = true;
        let o = self.ukaz_zalozku(z, false);
        if do_stlpca {
            self.do_zony(ZonaZivej::Kategorie);
        }
        if let Some(i) = self.zalozky_oblubenych().iter().position(|&x| x == z) {
            self.stlpec.vyber(i);
        }
        OdozvaStanic { prikaz: o.prikaz, prekresli: self.cela() }
    }

    /// **H452:** záložka `z` Obľúbených na obrazovke – Filmy či Seriály = knižnica VOD len s obľúbenými (H202),
    /// TV = obľúbené stanice. `do_obsahu` (OK v stĺpci) – zameranie do mriežky, keď nie je prázdna.
    fn ukaz_zalozku(&mut self, z: ZalozkaOblubenych, do_obsahu: bool) -> OdozvaStanic {
        self.oblubene_spolu = true;
        self.posledna_zalozka = Some(z);
        let prikaz = match z.druh() {
            Some(d) => {
                let o = self.otvor_vod_s(d, false, true);
                if do_obsahu
                    && let Some(kn) = self.vod.as_mut()
                    && kn.zameraj_mriezku(true)
                {
                    self.do_zony(ZonaZivej::Mriezka);
                }
                o.prikaz
            }
            None => {
                self.zatvor_vod();
                if self.aktivna != KategoriaStanic::Oblubene {
                    self.aktivna = KategoriaStanic::Oblubene;
                    self.stanica_i = 0;
                    self.prvy_rad = 0;
                    self.obnov_filter();
                }
                if do_obsahu && !self.filter.is_empty() {
                    self.do_zony(ZonaZivej::Mriezka);
                }
                self.posun_do_pohladu();
                None
            }
        };
        self.obnov_kategorie();
        self.menu.nastav_aktivnu(CastIptv::Oblubene);
        OdozvaStanic { prikaz, prekresli: self.cela() }
    }

    /// **H452:** zameraná záložka Obľúbených v stĺpci, ktorej obsah ešte nie je na obrazovke (náhľad po pokoji).
    fn zalozka_na_nahlad(&self) -> Option<ZalozkaOblubenych> {
        if !self.oblubene_spolu || self.zona != ZonaZivej::Kategorie || self.pise_text() {
            return None;
        }
        let z = *self.zalozky_oblubenych().get(self.stlpec.zamerana()?)?;
        (Some(z) != self.zalozka_oblubenych()).then_some(z)
    }

    /// **H452:** iná časť ako Obľúbené – stĺpec znova so skupinami staníc alebo kategóriami VOD.
    fn zrus_oblubene_spolu(&mut self) {
        if std::mem::take(&mut self.oblubene_spolu) {
            if let Some(kn) = self.vod.as_mut() {
                kn.nastav_len_oblubene(false);
            }
            self.obnov_kategorie();
        }
    }

    /// **H202:** obľúbené filmy a seriály od hostiteľa (z karty) – ★ na plagátoch a zobrazenie obľúbených. Vráti
    /// oblasť na prekreslenie, keď sú filmy alebo seriály na obrazovke.
    pub fn nastav_oblubene_vod(&mut self, v: Vec<(DruhVod, u64)>) -> Option<Obdlznik> {
        if v == self.oblubene_vod {
            return None;
        }
        self.verzia = crate::domov::nova_verzia();
        for kn in [self.vod.as_mut(), self.vod_odlozena.as_mut()].into_iter().flatten() {
            kn.nastav_oblubene(&v);
        }
        self.oblubene_vod = v;
        self.vod.as_ref()?;
        self.obnov_kategorie();
        self.cela()
    }

    /// H202: obľúbené filmy a seriály (druh, id v poradí pridania).
    pub fn oblubene_vod(&self) -> &[(DruhVod, u64)] {
        &self.oblubene_vod
    }

    fn otvor_vod_s(&mut self, druh: DruhVod, do_stlpca: bool, oblubene: bool) -> OdozvaStanic {
        let ramec = self.obdlznik_vod();
        self.hladanie = None;
        let kn = match self.vod.take().or_else(|| self.vod_odlozena.take()) {
            Some(mut kn) => {
                kn.umiestni_vlozenu(ramec);
                kn
            }
            None => {
                let u = self
                    .vod_udaje
                    .clone()
                    .unwrap_or_else(|| UdajeVod { zdroj: self.u.zdroj.clone(), ..UdajeVod::default() });
                Box::new(KniznicaVod::nova(self.stupnica, u, druh).vlozena(ramec))
            }
        };
        self.vod = Some(kn);
        let kn = self.vod.as_mut().expect("knižnica VOD");
        // H202: obľúbené tituly a zobrazenie obľúbených (alebo Filmy či Seriály s kategóriami)
        kn.nastav_oblubene(&self.oblubene_vod);
        kn.nastav_len_oblubene(oblubene);
        kn.nastav_druh(druh);
        kn.zameraj_mriezku(false);
        self.obnov_kategorie();
        // OK – do stĺpca; náhľad nechá zameranie v menu (zameranie v mriežke staníc ide do stĺpca)
        if do_stlpca || matches!(self.zona, ZonaZivej::Mriezka | ZonaZivej::Zobrazenie) {
            self.do_zony(ZonaZivej::Kategorie);
        }
        self.menu.nastav_aktivnu(self.cast_obsahu());
        let prikaz = self.vod_udaje.is_none().then_some(PrikazStanic::Vod(druh));
        OdozvaStanic { prikaz, prekresli: self.cela() }
    }

    /// Filmy a Seriály preč z obrazovky (knižnica sa odloží s položkami a plagátmi) – stĺpec so skupinami staníc.
    fn zatvor_vod(&mut self) {
        if let Some(kn) = self.vod.take() {
            self.vod_odlozena = Some(kn);
            self.obnov_kategorie();
            if self.zona == ZonaZivej::Mriezka && self.filter.is_empty() {
                self.do_zony(ZonaZivej::Kategorie);
            }
            self.posun_do_pohladu();
        }
    }

    /// Späť vo Filmoch a Seriáloch – späť na stanice, zameranie v menu na aktívnej časti.
    fn spat_z_vod(&mut self) -> OdozvaStanic {
        // H452: v Obľúbených Späť len do menu – obsah (záložka Filmy či Seriály) ostane
        if self.oblubene_spolu {
            if let Some(kn) = self.vod.as_mut() {
                kn.zameraj_mriezku(false);
            }
            self.do_zony(ZonaZivej::Menu);
            return OdozvaStanic { prikaz: None, prekresli: self.cela() };
        }
        self.zatvor_vod();
        self.menu.nastav_aktivnu(self.cast_obsahu());
        self.do_zony(ZonaZivej::Menu);
        OdozvaStanic { prikaz: None, prekresli: self.cela() }
    }

    /// Stĺpec kategórií pri Filmoch a Seriáloch: OK vyberie kategóriu (Hľadať otvorí klávesnicu), ▶ do mriežky,
    /// ◀ do menu, Späť na stanice.
    fn prikaz_stlpca_vod(&mut self, p: PrikazStlpca, prekresli: Option<Obdlznik>) -> OdozvaStanic {
        let Some(kn) = self.vod.as_mut() else { return OdozvaStanic::default() };
        match p {
            PrikazStlpca::Vyber(i) => {
                let Some(&p) = self.vod_kategorie.get(i) else { return OdozvaStanic::default() };
                kn.vyber_kategoriu(p);
                if kn.hladanie().is_none() && kn.zameraj_mriezku(true) {
                    self.do_zony(ZonaZivej::Mriezka);
                } else {
                    kn.zameraj_mriezku(false);
                }
                self.obnov_kategorie();
                OdozvaStanic { prikaz: None, prekresli: self.cela() }
            }
            PrikazStlpca::DoMenu => {
                self.do_zony(ZonaZivej::Menu);
                OdozvaStanic { prikaz: None, prekresli: Self::spoj(prekresli, Some(self.menu.oblast())) }
            }
            PrikazStlpca::DoObsahu => {
                if !kn.zameraj_mriezku(true) && !kn.mriezka_zamerana() {
                    self.do_zony(ZonaZivej::Kategorie);
                    return OdozvaStanic { prikaz: None, prekresli };
                }
                self.do_zony(ZonaZivej::Mriezka);
                OdozvaStanic { prikaz: None, prekresli: Self::spoj(prekresli, self.oblast_obsahu()) }
            }
            PrikazStlpca::Spat => self.spat_z_vod(),
        }
    }

    /// Kláves v mriežke plagátov: ◀ v prvom stĺpci do stĺpca kategórií, ▲ v prvom rade nič, Späť na stanice;
    /// ostatné knižnica (pohyb, OK = detail, skok na písmeno, o stranu).
    fn kluc_vod(&mut self, k: Kluc) -> OdozvaStanic {
        let Some(kn) = self.vod.as_mut() else { return OdozvaStanic::default() };
        let (i, n) = kn.poloha();
        match k {
            Kluc::Vlavo if i.is_multiple_of(n.max(1)) => {
                kn.zameraj_mriezku(false);
                self.do_zony(ZonaZivej::Kategorie);
                return OdozvaStanic {
                    prikaz: None,
                    prekresli: Self::spoj(self.oblast_obsahu(), Some(self.stlpec.oblast())),
                };
            }
            Kluc::Hore if i < n => return OdozvaStanic::default(),
            Kluc::Spat => return self.spat_z_vod(),
            _ => {}
        }
        let o = kn.udalost(UdalostVod::Kluc(k));
        self.casti = kn.casti_prekreslenia().to_vec();
        let prikaz = match o.prikaz {
            Some(PrikazVod::Otvor(d, id)) => Some(PrikazStanic::VodDetail(d, id)),
            Some(PrikazVod::Hladaj(d, t)) => Some(PrikazStanic::VodHladaj(d, t)),
            Some(PrikazVod::Oblubeny(d, id, pridat)) => {
                return self.po_zmene_oblubeneho(d, id, pridat, o.prekresli);
            }
            Some(PrikazVod::Zavriet) => return self.spat_z_vod(),
            None => None,
        };
        OdozvaStanic { prikaz, prekresli: o.prekresli }
    }

    /// **H202:** titul pridaný do Obľúbených alebo odobratý (☰ na plagáte) – ★ hneď (karta), v zobrazení obľúbených
    /// počty v stĺpci a mriežka; prázdne obľúbené = zameranie do stĺpca. Hostiteľ zmenu uloží na kartu.
    fn po_zmene_oblubeneho(
        &mut self,
        d: DruhVod,
        id: u64,
        pridat: bool,
        prekresli: Option<Obdlznik>,
    ) -> OdozvaStanic {
        if pridat {
            if !self.oblubene_vod.contains(&(d, id)) {
                self.oblubene_vod.push((d, id));
            }
        } else {
            self.oblubene_vod.retain(|&x| x != (d, id));
        }
        let prikaz = Some(PrikazStanic::VodOblubeny(d, id, pridat));
        let Some(kn) = self.vod.as_mut() else { return OdozvaStanic { prikaz, prekresli } };
        if !kn.len_oblubene() {
            return OdozvaStanic { prikaz, prekresli };
        }
        if kn.pocet_titulov() == Some(0) {
            kn.zameraj_mriezku(false);
            self.do_zony(ZonaZivej::Kategorie);
        }
        self.obnov_kategorie();
        self.casti.clear();
        OdozvaStanic { prikaz, prekresli: self.cela() }
    }

    /// Klávesnica hľadania titulov (knižnica): po zatvorení (hotovo, Späť, ◀ na okraji) zameranie do stĺpca.
    fn kluc_hladania_vod(&mut self, k: Kluc) -> OdozvaStanic {
        let Some(kn) = self.vod.as_mut() else { return OdozvaStanic::default() };
        let o = kn.udalost(UdalostVod::Kluc(k));
        let prikaz = match o.prikaz {
            Some(PrikazVod::Hladaj(d, t)) => Some(PrikazStanic::VodHladaj(d, t)),
            _ => None,
        };
        if kn.hladanie().is_some() {
            return OdozvaStanic { prikaz, prekresli: o.prekresli };
        }
        kn.zameraj_mriezku(false);
        self.obnov_kategorie();
        self.do_zony(ZonaZivej::Kategorie);
        OdozvaStanic { prikaz, prekresli: self.cela() }
    }

    /// Obsah pri Filmoch a Seriáloch: nadpis kategórie s počtom titulov a menom zdroja (rezy a okraje ako hlavička
    /// staníc – H116), pod ním mriežka plagátov.
    fn obsah_vod(&self, k: &mut Kreslic, v: &Vzhlad, kn: &KniznicaVod, dnu: &dyn Fn(Obdlznik) -> bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let m = self.mriezka();
        if dnu(Obdlznik::novy(m.x - REZERVA, 0.0, self.stupnica.sirka_plochy - m.x + REZERVA, m.y)) {
            let (rn, rp) = (rez_nadpisu(st), rez_mena(st));
            let nadpis = kn.nadpis_kategorie(j);
            let pocet = kn.pocet_titulov().map(|n| n.to_string());
            let ph = rp.velkost * (1.0 - 2.0 * DOLE) + r(8.0);
            let py = m.nadpis_z - rn.velkost * 0.5 - ph / 2.0 + rn.velkost * 0.1;
            let zdroj_w =
                if kn.zdroj().is_empty() { 0.0 } else { (k.sirka(kn.zdroj(), rp) + r(28.0)).min(m.w * 0.3) };
            let pw = pocet.as_ref().map_or(0.0, |p| k.sirka(p, rp) + 2.0 * r(10.0));
            let nadpis = skrat(k, &nadpis, (m.w - zdroj_w - pw - r(54.0)).max(r(40.0)), rn);
            let nx = k.text(&nadpis, m.x, m.nadpis_z, rn, t.text).max(m.x + k.sirka(&nadpis, rn));
            if let Some(p) = &pocet {
                k.obdlznik(nx + r(14.0), py, pw, ph, ph / 2.0, t.plocha_vyssia);
                k.text(p, nx + r(14.0) + r(10.0), zakladna_v_strede(py, ph, rp), rp, t.text_druhy);
            }
            if zdroj_w > 0.0 {
                let zdroj = skrat(k, kn.zdroj(), zdroj_w - r(28.0), rp);
                let zw = k.sirka(&zdroj, rp);
                k.text(&zdroj, pravy(&self.stupnica) - zw, zakladna_v_strede(py, ph, rp), rp, t.text_druhy);
            }
        }
        kn.kresli_vlozenu(k, v, dnu);
    }
}
