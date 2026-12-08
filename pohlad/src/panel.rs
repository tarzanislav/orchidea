//! Lišta nástrojov (toolbar) v dizajnovom systéme `vzhlad` (variant A, C2 F1), riadok hodnotenia a nápoveda
//! klávesov – kreslí ich jadro na plátno, okno len odovzdá kliknutie a polohu myši. Chladne: pohyb myši prekreslí
//! len vtedy, keď sa zmení tlačidlo pod kurzorom.

use crate::orezanie::Pomer;
use crate::prehliadac::Povel;
use orchidea_pismo::{Farba, Pismo, Platno};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{
    IKONA, LISTA, NADPIS, POPIS as POPIS_REZ, TEXT as TEXT_REZ, TEXT_SILNY, TLACIDLO as TL, TLACIDLO_REZ,
};
use orchidea_vzhlad::prvky::{self, Druh, Stav};
use orchidea_vzhlad::tema::Tema;
use orchidea_vzhlad::znak::{self, Znak};

/// Výška lišty v bodoch (dizajnový systém `vzhlad`: `miery::LISTA`).
pub const VYSKA: usize = LISTA as usize;
/// Starý typ písma riadku hodnotenia a nápovedy (prejdú na `vzhlad` vo fáze F1b).
const VELKOST: f32 = 12.0;
const OKRAJ: f32 = 5.0;
/// Horný okraj tlačidiel lišty.
pub const Y_TLACIDLA: f32 = (LISTA - TL) / 2.0;
/// Výška tlačidla lišty.
pub const VYSKA_TLACIDLA: f32 = TL;
/// Medzera medzi skupinami tlačidiel (s oddeľovačom v strede).
const SKUPINA: f32 = 21.0;
/// Ľavý okraj mena súboru (za znakom programu).
const X_NAZVU: f32 = 48.0;

/// Kde na lište tlačidlo stojí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Miesto {
    /// v strede nad plochou fotky (nástroje)
    Stred,
    /// vpravo (nápoveda, Uložiť)
    Vpravo,
}

/// Tlačidlo lišty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tlacidlo {
    /// Stále meno (skúšky, samotest).
    pub id: &'static str,
    /// Text tlačidla (prázdny = len ikona).
    pub text: &'static str,
    /// Text pri úzkom okne.
    pub kratky: &'static str,
    /// Bublina.
    pub tip: &'static str,
    /// Klávesová skratka v bubline.
    pub klaves: Option<&'static str>,
    pub ikona: Option<Ikona>,
    pub druh: Druh,
    pub miesto: Miesto,
    pub povel: Povel,
}

/// Prvok lišty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prvok {
    Tlacidlo(Tlacidlo),
    /// Nadpis skupiny (pri úzkom okne sa vynechá).
    Popis(&'static str),
    /// Oddeľovač skupín.
    Medzera,
}

/// Nástroj s ikonou v strede lišty.
const fn ik(
    id: &'static str,
    ikona: Ikona,
    tip: &'static str,
    klaves: Option<&'static str>,
    povel: Povel,
) -> Prvok {
    Prvok::Tlacidlo(Tlacidlo {
        id,
        text: "",
        kratky: "",
        tip,
        klaves,
        ikona: Some(ikona),
        druh: Druh::Ikona,
        miesto: Miesto::Stred,
        povel,
    })
}

/// Tlačidlo s textom (režim orezania, katalóg).
const fn tx(
    id: &'static str,
    text: &'static str,
    kratky: &'static str,
    tip: &'static str,
    klaves: Option<&'static str>,
    povel: Povel,
) -> Prvok {
    Prvok::Tlacidlo(Tlacidlo {
        id,
        text,
        kratky,
        tip,
        klaves,
        ikona: None,
        druh: Druh::Druhe,
        miesto: Miesto::Stred,
        povel,
    })
}

/// Nápoveda vpravo (vo všetkých režimoch).
const NAPOVEDA_TL: Prvok = Prvok::Tlacidlo(Tlacidlo {
    id: "napoveda",
    text: "",
    kratky: "",
    tip: "Nápoveda klávesov",
    klaves: Some("F1"),
    ikona: Some(Ikona::Napoveda),
    druh: Druh::Ikona,
    miesto: Miesto::Vpravo,
    povel: Povel::Napoveda,
});

/// Nastavenia vpravo pred nápovedou (prehliadač a katalóg).
const NASTAVENIA_TL: Prvok = Prvok::Tlacidlo(Tlacidlo {
    id: "nastavenia",
    text: "",
    kratky: "",
    tip: "Nastavenia – téma vzhľadu, prezentácia, kvalita JPEG",
    klaves: Some("N"),
    ikona: Some(Ikona::Nastavenia),
    druh: Druh::Ikona,
    miesto: Miesto::Vpravo,
    povel: Povel::Nastavenia,
});

/// Lišta prehliadača a editora fotografií (variant A návrhu, `vzhlad/navrh/varianty/pohlad_a.png`). Jas, kontrast,
/// gama a zmenšenie sú v pravom paneli úprav.
pub const PREHLIADAC: &[Prvok] = &[
    ik(
        "otvorit",
        Ikona::Otvorit,
        "Otvoriť obrázok – otvorí sa celý jeho priečinok",
        Some("Ctrl+O"),
        Povel::Otvorit,
    ),
    Prvok::Medzera,
    ik("otoc_vlavo", Ikona::OtocVlavo, "Otočiť vľavo", Some("Shift+R"), Povel::OtocVlavo),
    ik("otoc_vpravo", Ikona::OtocVpravo, "Otočiť vpravo", Some("R"), Povel::OtocVpravo),
    ik("zrkadlo", Ikona::Zrkadlit, "Zrkadliť vodorovne", Some("F"), Povel::Zrkadlo),
    ik(
        "orezat",
        Ikona::Orezat,
        "Orezať – alebo nakreslite výber ťahaním po obraze",
        Some("X"),
        Povel::Orezat,
    ),
    Prvok::Medzera,
    ik("spat", Ikona::Vratit, "Späť", Some("Ctrl+Z"), Povel::Spat),
    ik("znova", Ikona::Znova, "Znova", Some("Ctrl+Y"), Povel::Znova),
    Prvok::Medzera,
    Prvok::Tlacidlo(Tlacidlo {
        id: "oznac",
        text: "A",
        kratky: "A",
        tip: "Označiť obraz A na porovnanie",
        klaves: Some("M"),
        ikona: None,
        druh: Druh::Ikona,
        miesto: Miesto::Stred,
        povel: Povel::Oznac,
    }),
    ik(
        "porovnat",
        Ikona::Porovnat,
        "Porovnať A s aktuálnym: delený pohľad, rozdiel",
        Some("C"),
        Povel::Rezim,
    ),
    ik("prezentacia", Ikona::Prezentacia, "Prezentácia na celú obrazovku", Some("F5"), Povel::Prezentacia),
    ik(
        "katalog",
        Ikona::Katalog,
        "Katalóg fotografií (Herbár) – hľadanie vo fotkách",
        Some("F3"),
        Povel::Katalog,
    ),
    NASTAVENIA_TL,
    NAPOVEDA_TL,
    Prvok::Tlacidlo(Tlacidlo {
        id: "ulozit",
        text: "Uložiť",
        kratky: "",
        tip: "Uložiť vedľa originálu ako „…_upravene“ – originál ostáva",
        klaves: Some("Ctrl+S"),
        ikona: Some(Ikona::Ulozit),
        druh: Druh::Hlavne,
        miesto: Miesto::Vpravo,
        povel: Povel::Ulozit,
    }),
];

/// Lišta v režime orezania (panel orezania vpravo príde vo fáze F2).
pub const OREZANIE: &[Prvok] = &[
    Prvok::Popis("Pomer strán"),
    tx("orez_volny", "Voľný", "Voľný", "Ľubovoľný pomer strán", None, Povel::OrezPomer(Pomer::Volny)),
    tx("orez_1x1", "1:1", "1:1", "Štvorec", None, Povel::OrezPomer(Pomer::Stvorec)),
    tx("orez_4x3", "4:3", "4:3", "4:3 – znova kliknúť = na výšku", None, Povel::OrezPomer(Pomer::P4x3)),
    tx(
        "orez_3x2",
        "3:2",
        "3:2",
        "3:2 ako fotoaparát – znova kliknúť = na výšku",
        None,
        Povel::OrezPomer(Pomer::P3x2),
    ),
    tx(
        "orez_16x9",
        "16:9",
        "16:9",
        "16:9 ako obrazovka – znova kliknúť = na výšku",
        None,
        Povel::OrezPomer(Pomer::P16x9),
    ),
    tx(
        "orez_otoc",
        "Na výšku / na šírku",
        "Otočiť",
        "Vymeniť pomer na výšku a na šírku",
        None,
        Povel::OrezOtocPomer,
    ),
    Prvok::Medzera,
    tx("orez_zrus", "Zrušiť", "Zrušiť", "Zrušiť orezanie, obraz ostane", Some("Esc"), Povel::OrezZrus),
    NAPOVEDA_TL,
    Prvok::Tlacidlo(Tlacidlo {
        id: "orez_potvrd",
        text: "Orezať",
        kratky: "",
        tip: "Orezať na výber",
        klaves: Some("Enter"),
        ikona: Some(Ikona::Orezat),
        druh: Druh::Hlavne,
        miesto: Miesto::Vpravo,
        povel: Povel::OrezPotvrd,
    }),
];

/// Lišta katalógu fotografií (Herbár).
pub const KATALOG: &[Prvok] = &[
    tx(
        "katalog_pridaj",
        "Pridať priečinok",
        "Pridať",
        "Pridá priečinok aj s podpriečinkami – fotky ostanú na mieste",
        None,
        Povel::KatalogPridaj,
    ),
    tx(
        "katalog_obnov",
        "Obnoviť",
        "Obnoviť",
        "Prečíta nové a zmenené súbory, zmazané vynechá",
        None,
        Povel::KatalogObnov,
    ),
    Prvok::Medzera,
    tx(
        "katalog_zavriet",
        "Zavrieť katalóg",
        "Zavrieť",
        "Späť na prehliadanie priečinka",
        Some("Esc"),
        Povel::Katalog,
    ),
    NASTAVENIA_TL,
    NAPOVEDA_TL,
];

/// Umiestnený prvok.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Umiestnenie {
    pub prvok: Prvok,
    pub x: f32,
    pub sirka: f32,
    pub text: &'static str,
}

/// Šírka tlačidla lišty (ako `prvky::tlacidlo`).
fn sirka_tlacidla(pismo: &Pismo, ikona: bool, text: &str) -> f32 {
    let tw = pismo.sirka(text, TLACIDLO_REZ.velkost, TLACIDLO_REZ.hrubka);
    match (ikona, text.is_empty()) {
        (true, true) | (false, true) => TL,
        (false, false) => tw + 32.0,
        (true, false) => tw + IKONA + 8.0 + 28.0,
    }
}

/// Rozloží lištu do šírky okna. Nástroje sú v strede nad plochou fotky (`sirka_plochy`), vpravo nápoveda a hlavná
/// akcia; vľavo ostane `nazov` bodov na meno súboru. Pri úzkom okne krátke texty, potom vypadnú menej potrebné.
pub fn rozloz(
    prvky: &[Prvok],
    pismo: &Pismo,
    sirka: usize,
    sirka_plochy: usize,
    nazov: f32,
) -> Vec<Umiestnenie> {
    let pokus = |prvky: &[Prvok], kratke: bool| -> Option<Vec<Umiestnenie>> {
        // pravá strana od okraja doľava
        let mut v = Vec::new();
        let mut xp = sirka as f32 - 16.0;
        for p in prvky.iter().rev() {
            if let Prvok::Tlacidlo(t) = *p
                && t.miesto == Miesto::Vpravo
            {
                let text = if kratke && t.ikona.is_some() { t.kratky } else { t.text };
                let w = sirka_tlacidla(pismo, t.ikona.is_some(), text);
                xp -= w;
                v.push(Umiestnenie { prvok: *p, x: xp, sirka: w, text });
                xp -= 8.0;
            }
        }
        // stred: celková šírka
        let mut stred = Vec::new();
        let mut w_spolu = 0.0f32;
        let mut predosly_tl = false;
        for p in prvky {
            match *p {
                Prvok::Tlacidlo(t) if t.miesto == Miesto::Stred => {
                    let text = if kratke { t.kratky } else { t.text };
                    let w = sirka_tlacidla(pismo, t.ikona.is_some(), text);
                    if predosly_tl {
                        w_spolu += 4.0;
                    }
                    stred.push((*p, w_spolu, w, text));
                    w_spolu += w;
                    predosly_tl = true;
                }
                Prvok::Popis(text) if !kratke => {
                    let w = pismo.sirka(text, TEXT_REZ.velkost, TEXT_REZ.hrubka);
                    if predosly_tl {
                        w_spolu += 8.0;
                    }
                    stred.push((*p, w_spolu, w, text));
                    w_spolu += w + 8.0;
                    predosly_tl = false;
                }
                Prvok::Medzera if !stred.is_empty() => {
                    w_spolu += SKUPINA;
                    predosly_tl = false;
                }
                _ => {}
            }
        }
        let lavy = X_NAZVU + nazov + 16.0;
        let pravy = xp - 8.0;
        let x0 = ((sirka_plochy as f32 - w_spolu) / 2.0).round().max(lavy);
        if x0 + w_spolu > pravy {
            return None;
        }
        for (p, dx, w, text) in stred {
            v.push(Umiestnenie { prvok: p, x: x0 + dx, sirka: w, text });
        }
        v.sort_by(|a, b| a.x.total_cmp(&b.x));
        Some(v)
    };
    if let Some(v) = pokus(prvky, false) {
        return v;
    }
    // úzke okno: krátke texty bez nadpisov, potom vypadnú menej potrebné tlačidlá (nápoveda ostane vždy)
    let mut prvky = prvky.to_vec();
    let mut vypadnu = VYPADNU.iter();
    loop {
        if let Some(v) = pokus(&prvky, true) {
            return v;
        }
        match vypadnu.next() {
            Some(id) => prvky.retain(|p| !matches!(p, Prvok::Tlacidlo(t) if t.id == *id)),
            None => {
                // stále široké: od konca vypadne posledné tlačidlo v strede
                match prvky.iter().rposition(|p| matches!(p, Prvok::Tlacidlo(t) if t.miesto == Miesto::Stred))
                {
                    Some(i) => {
                        prvky.remove(i);
                    }
                    None => return pokus(&prvky, true).unwrap_or_default(),
                }
            }
        }
    }
}

/// Poradie, v akom tlačidlá vypadnú pri úzkom okne.
const VYPADNU: &[&str] = &["oznac", "porovnat", "zrkadlo", "znova", "prezentacia", "katalog"];

/// Tlačidlo na bode (x, y v súradniciach okna).
pub fn na_bode(u: &[Umiestnenie], x: f32, y: f32) -> Option<Tlacidlo> {
    if !(Y_TLACIDLA..Y_TLACIDLA + TL).contains(&y) {
        return None;
    }
    u.iter().find_map(|u| match u.prvok {
        Prvok::Tlacidlo(t) if x >= u.x && x < u.x + u.sirka => Some(t),
        _ => None,
    })
}

/// Stred tlačidla (na skúšky a samotest okna).
pub fn stred_tlacidla(u: &[Umiestnenie], id: &str) -> Option<(f32, f32)> {
    u.iter().find_map(|u| match u.prvok {
        Prvok::Tlacidlo(t) if t.id == id => Some((u.x + u.sirka / 2.0, Y_TLACIDLA + TL / 2.0)),
        _ => None,
    })
}

/// Meno a údaje súboru vľavo na lište.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Nazov {
    pub meno: String,
    pub udaje: String,
}

/// Šírka ľavého bloku s menom (najviac `max`).
pub fn sirka_nazvu(pismo: &Pismo, n: &Nazov, max: f32) -> f32 {
    let a = pismo.sirka(&n.meno, TEXT_SILNY.velkost, TEXT_SILNY.hrubka);
    let b = pismo.sirka(&n.udaje, POPIS_REZ.velkost, POPIS_REZ.hrubka);
    a.max(b).min(max)
}

/// Nakreslí lištu; `aktivne` povie, či tlačidlo práve niečo urobí, `zapnute`, či je nástroj zapnutý.
#[allow(clippy::too_many_arguments)]
pub fn kresli(
    k: &mut Kreslic,
    t: &Tema,
    u: &[Umiestnenie],
    nazov: &Nazov,
    // `None` = tlačidlá kreslí niekto iný (Lupeň); `Some(pod myšou)` = aj tlačidlá
    pod_mysou: Option<Option<&str>>,
    aktivne: impl Fn(Povel) -> bool,
    zapnute: impl Fn(Povel) -> bool,
) {
    let w = k.rozmer().0;
    k.obdlznik(0.0, 0.0, w, LISTA, 0.0, t.plocha);
    k.obdlznik(0.0, LISTA - 1.0, w, 1.0, 0.0, t.okraj);
    znak::kresli(k, Znak::Orchidea, t, 16.0, 16.0, 20.0);
    // meno súboru a údaje – skrátené, aby nezasiahli do nástrojov
    let prvy = u.iter().map(|u| u.x).fold(w, f32::min);
    let max = (prvy - 16.0 - X_NAZVU).max(0.0);
    if max > 24.0 {
        let meno = k.pismo.skrat(&nazov.meno, max, TEXT_SILNY.velkost, TEXT_SILNY.hrubka);
        let udaje = k.pismo.skrat(&nazov.udaje, max, POPIS_REZ.velkost, POPIS_REZ.hrubka);
        let y_mena = if udaje.is_empty() { zakladna_v_strede(0.0, LISTA, TEXT_SILNY) } else { 23.0 };
        k.text(&meno, X_NAZVU, y_mena, TEXT_SILNY, t.text);
        k.cisla(&udaje, X_NAZVU, 40.0, POPIS_REZ, t.text_druhy);
    }
    let mut predosly: Option<f32> = None;
    for m in u {
        match m.prvok {
            Prvok::Tlacidlo(tl) => {
                // oddeľovač skupín pred prvým tlačidlom skupiny (medzera väčšia ako bežná)
                if let Some(koniec) = predosly
                    && m.x - koniec > 12.0
                    && tl.miesto == Miesto::Stred
                {
                    k.obdlznik(((koniec + m.x) / 2.0).round(), 16.0, 1.0, 20.0, 0.0, t.okraj);
                }
                // tlačidlá kreslí Lupeň (`Prehliadac::plocha_listy`), ak sa dá; inak tu (skúšky bez Lupeňa)
                if let Some(pod_mysou) = pod_mysou {
                    let stav = if !aktivne(tl.povel) {
                        Stav::Vypnuty
                    } else if pod_mysou == Some(tl.id) {
                        Stav::PodMysou
                    } else {
                        Stav::Bezny
                    };
                    let text = (!m.text.is_empty()).then_some(m.text);
                    prvky::tlacidlo(
                        k,
                        t,
                        tl.druh,
                        stav,
                        zapnute(tl.povel),
                        m.x,
                        Y_TLACIDLA,
                        TL,
                        tl.ikona,
                        text,
                    );
                }
                predosly = (tl.miesto == Miesto::Stred).then_some(m.x + m.sirka);
            }
            Prvok::Popis(_) => {
                k.text(m.text, m.x, zakladna_v_strede(0.0, LISTA, TEXT_REZ), TEXT_REZ, t.text_druhy);
                predosly = None;
            }
            Prvok::Medzera => {}
        }
    }
}

/// Bublina s popisom a klávesom pod tlačidlom lišty (vnútri okna).
pub fn kresli_tip(k: &mut Kreslic, t: &Tema, u: &[Umiestnenie], id: &str) {
    let Some((cx, tl)) = u.iter().find_map(|u| match u.prvok {
        Prvok::Tlacidlo(tl) if tl.id == id => Some((u.x + u.sirka / 2.0, tl)),
        _ => None,
    }) else {
        return;
    };
    let tw = k.sirka(tl.tip, TEXT_REZ);
    let kw = tl.klaves.map(|s| k.sirka(s, POPIS_REZ) + 12.0 + 8.0).unwrap_or(0.0);
    let w = tw + 20.0 + kw;
    let sirka = k.rozmer().0;
    let cx = cx.min(sirka - 4.0 - w / 2.0).max(4.0 + w / 2.0);
    prvky::bublina(k, t, cx, LISTA + 6.0 + 28.0, tl.tip, tl.klaves);
}

/// Riadky nápovedy (kláves, čo robí).
pub const NAPOVEDA: &[(&str, &str)] = &[
    ("", "Prehliadanie"),
    ("šípky, medzera, Page Up/Down", "ďalší a predošlý obraz"),
    ("Home / End", "prvý a posledný obraz"),
    ("koliesko, + / -", "priblížiť a oddialiť okolo kurzora"),
    ("ťahanie ľavým tlačidlom", "nakresliť výber na orezanie (Enter oreže, Esc zruší)"),
    ("ťahanie pravým / stredným", "posun priblíženého obrazu (pri porovnaní ľavým; pravým deliaca čiara)"),
    ("0  /  1", "zmestiť do okna  /  skutočná veľkosť"),
    ("T  /  I  /  Tab", "pás náhľadov  /  riadok s údajmi  /  lišta a panel úprav"),
    ("M, C, pravé tlačidlo", "označiť A, porovnať (delený, rozdiel), posun deliacej čiary"),
    ("F5 alebo F11", "prezentácia na celú obrazovku (P pauza, Esc koniec)"),
    ("", "Úpravy (originál sa neprepíše)"),
    ("R  /  Shift+R", "otočiť vpravo  /  vľavo"),
    ("F  /  X", "zrkadliť  /  orezať: rámik celého obrazu – ťahať rohy a okraje, vnútri posun"),
    (
        "J  K  G  S  (Shift = menej)",
        "jas, kontrast, gama, sýtosť – aj posuvníky v pravom paneli (Obnoviť vráti)",
    ),
    ("W  (Shift = chladnejšie)", "teplota farby – vyváženie bielej, teplejšie"),
    ("Z", "zmenšiť na polovicu"),
    ("Ctrl+Z  /  Ctrl+Y", "späť  /  znova"),
    ("Ctrl+S", "uložiť vedľa originálu (JPEG s otočením a orezaním bezstratovo)"),
    ("Ctrl+O", "otvoriť obrázok (otvorí sa celý jeho priečinok)"),
    ("", "Hodnotenie a kľúčové slová – do súboru XMP vedľa fotky (foto.jpg.xmp), fotka sa nemení"),
    ("Ctrl+1 … Ctrl+5, Ctrl+0", "hviezdičky (aj kliknutím); Ctrl+0 zruší hodnotenie"),
    ("Ctrl+−", "odmietnuť fotku (hodnotenie −1); v katalógu hľadať „odmietnute“"),
    ("Delete", "presunúť fotku do koša (s potvrdením, aj súbor XMP vedľa nej)"),
    ("Ctrl+K", "pridať kľúčové slovo (Enter uloží, Esc zruší); × slovo odoberie"),
    ("", "Katalóg fotografií (Herbár) – bez importu, fotky ostanú na mieste"),
    ("F3 alebo Katalóg", "otvoriť a zavrieť katalóg; písanie hneď hľadá"),
    ("šípky, Enter, kliknutie", "vybrať a otvoriť fotku; pretiahnutý priečinok sa pridá"),
    ("dotaz", "kvet -vianoce  datum:2024-05  fotoaparat:canon  iso>=800  gps:ano"),
    ("", "Ostatné"),
    ("F1 alebo ?", "táto nápoveda (zavrie ju Esc alebo kliknutie)"),
    ("N alebo koleso", "nastavenia: téma vzhľadu, čas prezentácie, kvalita JPEG"),
    ("Esc", "zavrieť nastavenia, nápovedu, prezentáciu, inak koniec"),
    ("pretiahnutie do okna", "otvoriť súbor alebo priečinok (aj Ctrl+O)"),
];

/// Nakreslí nápovedu do stredu plátna.
pub fn kresli_napovedu(k: &mut Kreslic, t: &Tema, riadky: &[(&str, &str)]) {
    use orchidea_vzhlad::miery::{NADPIS_VELKY, R_VELKE};
    let (sirka, vyska) = k.rozmer();
    let kluce =
        riadky.iter().filter(|(c, _)| !c.is_empty()).map(|(c, _)| k.sirka(c, TEXT_REZ)).fold(0.0, f32::max);
    let opis = riadky.iter().map(|(_, o)| k.sirka(o, TEXT_REZ)).fold(0.0, f32::max);
    let w = (kluce + opis + 88.0).min(sirka - 24.0);
    let h = riadky.len() as f32 * 22.0 + 72.0;
    let x0 = ((sirka - w) / 2.0).max(12.0).round();
    let y0 = ((vyska - h) / 2.0).max(12.0).round();
    // karta vo vyššej vrstve s tieňom a okrajom (modálne okno nad prehliadačom)
    k.tien(x0, y0, w, h, R_VELKE, 18.0, t.tien.max(4));
    k.obdlznik(x0, y0, w, h, R_VELKE, t.plocha_vyssia);
    k.ram_dnu(x0, y0, w, h, R_VELKE, 1.0, t.okraj_silny);
    k.text("Nápoveda klávesov", x0 + 24.0, y0 + 36.0, NADPIS_VELKY, t.text);
    let mut y = y0 + 66.0;
    for (c, o) in riadky {
        if c.is_empty() {
            let o = k.pismo.skrat(o, w - 48.0, NADPIS.velkost, NADPIS.hrubka);
            k.text(&o, x0 + 24.0, y, NADPIS, t.akcent_v_texte);
        } else {
            let o = k.pismo.skrat(o, (w - 56.0 - kluce).max(40.0), TEXT_REZ.velkost, TEXT_REZ.hrubka);
            k.text(c, x0 + 32.0, y, TEXT_REZ, t.text);
            k.text(&o, x0 + 56.0 + kluce, y, TEXT_REZ, t.text_druhy);
        }
        y += 22.0;
    }
}
#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozlozenie_podla_sirky() {
        let p = Pismo::stonka();
        let pocet = |u: &[Umiestnenie]| u.iter().filter(|u| matches!(u.prvok, Prvok::Tlacidlo(_))).count();
        let vsetky = PREHLIADAC.iter().filter(|p| matches!(p, Prvok::Tlacidlo(_))).count();
        let ma = |u: &[Umiestnenie], id: &str| {
            u.iter().any(|u| matches!(u.prvok, Prvok::Tlacidlo(t) if t.id == id))
        };
        // okno 1440 bodov, plocha fotky 1120 (pravý panel 320): všetko, nástroje v strede plochy fotky
        let u = rozloz(PREHLIADAC, &p, 1440, 1120, 160.0);
        assert_eq!(pocet(&u), vsetky);
        let ot = u.iter().find(|u| matches!(u.prvok, Prvok::Tlacidlo(t) if t.id == "otvorit")).unwrap();
        let kat = u.iter().find(|u| matches!(u.prvok, Prvok::Tlacidlo(t) if t.id == "katalog")).unwrap();
        assert!(((ot.x + kat.x + kat.sirka) / 2.0 - 560.0).abs() < 2.0, "{} {}", ot.x, kat.x);
        // Uložiť vpravo, nápoveda pred ním
        let ul = u.iter().find(|u| matches!(u.prvok, Prvok::Tlacidlo(t) if t.id == "ulozit")).unwrap();
        assert!((ul.x + ul.sirka - 1424.0).abs() < 0.5);
        for (s, plocha) in [(1000, 680), (800, 480), (600, 600), (400, 400)] {
            let u = rozloz(PREHLIADAC, &p, s, plocha, 120.0);
            for (a, b) in u.iter().zip(u.iter().skip(1)) {
                assert!(a.x + a.sirka <= b.x, "{s}: prekryv");
            }
            let l = u.last().unwrap();
            assert!(l.x + l.sirka <= s as f32 - 16.0 + 0.01, "{s}");
            assert!(ma(&u, "napoveda") && ma(&u, "ulozit"), "{s}");
            if s >= 600 {
                assert!(ma(&u, "spat") && ma(&u, "otoc_vpravo"), "{s}");
            }
        }
        // tlačidlo na bode a jeho stred
        let u = rozloz(PREHLIADAC, &p, 1440, 1120, 160.0);
        let (x, y) = stred_tlacidla(&u, "ulozit").unwrap();
        assert_eq!(na_bode(&u, x, y).map(|t| t.id), Some("ulozit"));
        assert_eq!(na_bode(&u, x, VYSKA as f32 + 1.0), None);
        // režimy orezania a katalógu sa zmestia aj do 800 bodov
        for prvky in [OREZANIE, KATALOG] {
            let u = rozloz(prvky, &p, 800, 800, 120.0);
            assert!(ma(&u, "napoveda"));
        }
    }
}

// ---------------------------------------------------------------- riadok hodnotenia a kľúčových slov

/// Výška riadku s hodnotením a kľúčovými slovami.
pub const VYSKA_META: usize = 30;
const HVIEZDA: f32 = 20.0;

/// Prvok riadku hodnotenia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrvokMeta {
    /// Hviezdička 1–5.
    Hviezda(i8),
    /// Kľúčové slovo (poradie medzi zobrazenými).
    Kluc(usize),
    /// Odobrať kľúčové slovo.
    Odober(usize),
    /// Pridať kľúčové slovo.
    Pridaj,
    /// Pole na písanie nového slova.
    Vstup,
}

/// Umiestnený prvok riadku hodnotenia.
#[derive(Debug, Clone, PartialEq)]
pub struct UmiestnenieMeta {
    pub prvok: PrvokMeta,
    pub x: f32,
    pub sirka: f32,
    pub text: String,
}

/// Rozloží riadok: „Hodnotenie ☆☆☆☆☆   Kľúčové slová: [slovo ×] … [+ Pridať]“ (čo sa nezmestí, vypadne).
pub fn rozloz_meta(
    pismo: &Pismo,
    sirka: usize,
    kluce: &[String],
    vstup: Option<&str>,
) -> Vec<UmiestnenieMeta> {
    let mut v = Vec::new();
    let max = sirka as f32 - 8.0;
    let mut x = 10.0 + pismo.sirka("Hodnotenie", VELKOST, 1.0) + 8.0;
    for n in 1..=5 {
        v.push(UmiestnenieMeta { prvok: PrvokMeta::Hviezda(n), x, sirka: HVIEZDA, text: String::new() });
        x += HVIEZDA;
    }
    // odmietnuť fotku (hodnotenie −1)
    x += 6.0;
    v.push(UmiestnenieMeta { prvok: PrvokMeta::Hviezda(-1), x, sirka: HVIEZDA, text: String::new() });
    x += HVIEZDA;
    x += 18.0 + pismo.sirka("Kľúčové slová", VELKOST, 1.0) + 8.0;
    // pole na písanie alebo „+ Pridať“ má prednosť pred ďalšími slovami
    let koncove = match vstup {
        Some(t) => {
            let t = format!("{t}_");
            (PrvokMeta::Vstup, (pismo.sirka(&t, VELKOST, 1.0) + 16.0).max(160.0), t)
        }
        None => {
            (PrvokMeta::Pridaj, pismo.sirka("+ Pridať", VELKOST, 1.0) + 2.0 * OKRAJ, "+ Pridať".to_string())
        }
    };
    let mut vynechane = 0;
    for (i, k) in kluce.iter().enumerate() {
        let w = pismo.sirka(k, VELKOST, 1.0) + 2.0 * OKRAJ;
        if x + w + 16.0 + 4.0 + koncove.1 > max {
            vynechane = kluce.len() - i;
            break;
        }
        v.push(UmiestnenieMeta { prvok: PrvokMeta::Kluc(i), x, sirka: w, text: k.clone() });
        v.push(UmiestnenieMeta { prvok: PrvokMeta::Odober(i), x: x + w, sirka: 16.0, text: "×".into() });
        x += w + 16.0 + 4.0;
    }
    if vynechane > 0 {
        let t = format!("+{vynechane}");
        let w = pismo.sirka(&t, VELKOST, 1.0) + 8.0;
        v.push(UmiestnenieMeta { prvok: PrvokMeta::Kluc(usize::MAX), x, sirka: w, text: t });
        x += w + 4.0;
    }
    if x + koncove.1 <= max {
        v.push(UmiestnenieMeta { prvok: koncove.0, x, sirka: koncove.1, text: koncove.2 });
    }
    v
}

/// Prvok riadku hodnotenia na bode (x; y vo vnútri riadku).
pub fn na_bode_meta(u: &[UmiestnenieMeta], x: f32) -> Option<PrvokMeta> {
    u.iter()
        .find(|u| x >= u.x && x < u.x + u.sirka && !matches!(u.prvok, PrvokMeta::Kluc(usize::MAX)))
        .map(|u| u.prvok)
}

/// Bublina k prvku riadku hodnotenia.
pub fn tip_meta(p: PrvokMeta, hodnotenie: Option<i8>) -> String {
    match p {
        PrvokMeta::Hviezda(-1) if hodnotenie == Some(-1) => {
            "Zrušiť odmietnutie (Ctrl+0) – zapíše sa do súboru XMP vedľa fotky".to_string()
        }
        PrvokMeta::Hviezda(-1) => {
            "Odmietnuť fotku (Ctrl+−) – hodnotenie −1 do súboru XMP vedľa fotky, fotka sa nemení".to_string()
        }
        PrvokMeta::Hviezda(n) if hodnotenie == Some(n) => {
            "Zrušiť hodnotenie (Ctrl+0) – zapíše sa do súboru XMP vedľa fotky".to_string()
        }
        PrvokMeta::Hviezda(n) => {
            format!("Hodnotenie {n} (Ctrl+{n}) – zapíše sa do súboru XMP vedľa fotky, fotka sa nemení")
        }
        PrvokMeta::Kluc(_) => "Kľúčové slovo zo súboru XMP alebo z fotky".into(),
        PrvokMeta::Odober(_) => "Odobrať kľúčové slovo".into(),
        PrvokMeta::Pridaj => "Pridať kľúčové slovo (Ctrl+K), Enter uloží".into(),
        PrvokMeta::Vstup => "Enter uloží, Esc zruší".into(),
    }
}

/// Plátno v pixeloch s kreslením v bodoch rozhrania (mierka prostredia, HiDPI) – pre kreslenie priamo do plátna
/// (riadok hodnotenia, riadok údajov). Pri mierke 1 bod po bode rovnaké ako kreslenie priamo.
#[derive(Debug)]
pub struct PlatnoVMierke<'a> {
    pub p: &'a mut Platno,
    /// Pixelov na bod.
    pub m: f32,
}

impl PlatnoVMierke<'_> {
    /// Súradnica v bodoch → pixel.
    pub fn px(&self, v: i32) -> i32 {
        (v as f32 * self.m).round() as i32
    }

    /// Šírka plátna v bodoch.
    pub fn sirka(&self) -> f32 {
        self.p.sirka as f32 / self.m
    }

    /// Obdĺžnik v bodoch (okraje zaokrúhlené na pixely – susedné obdĺžniky sa nestretnú medzerou).
    pub fn vypln(&mut self, x: i32, y: i32, w: i32, h: i32, f: Farba) {
        let (x0, y0) = (self.px(x), self.px(y));
        let (x1, y1) = (self.px(x + w), self.px(y + h));
        self.p.vypln(x0, y0, x1 - x0, y1 - y0, f);
    }

    /// Pás cez celú šírku plátna (aj posledné pixely za celým bodom).
    pub fn vypln_riadok(&mut self, y: i32, h: i32, f: Farba) {
        let (y0, y1) = (self.px(y), self.px(y + h));
        let w = self.p.sirka as i32;
        self.p.vypln(0, y0, w, y1 - y0, f);
    }

    /// Text v bodoch (x, základná čiara, veľkosť a hrúbka písma).
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, pismo: &Pismo, t: &str, x: f32, z: f32, velkost: f32, hrubka: f32, f: Farba) {
        let m = self.m;
        self.p.text(pismo, t, x * m, z * m, velkost * m, hrubka * m, f);
    }
}

/// Nakreslí hviezdu (päť cípov) so stredom (cx, cy) a polomerom r – vyplnený mnohouholník po riadkoch.
pub fn hviezda(p: &mut Platno, cx: f32, cy: f32, r: f32, farba: Farba) {
    let body: Vec<(f32, f32)> = (0..10)
        .map(|i| {
            let uhol = std::f32::consts::PI * (i as f32) / 5.0 - std::f32::consts::FRAC_PI_2;
            let rr = if i % 2 == 0 { r } else { r * 0.42 };
            (cx + rr * uhol.cos(), cy + rr * uhol.sin())
        })
        .collect();
    let (y0, y1) = ((cy - r).floor().max(0.0) as i32, (cy + r).ceil().min(p.vyska as f32 - 1.0) as i32);
    for y in y0..=y1 {
        let yc = y as f32 + 0.5;
        let mut xs: Vec<f32> = Vec::new();
        for i in 0..10 {
            let (a, b) = (body[i], body[(i + 1) % 10]);
            if (a.1 <= yc && b.1 > yc) || (b.1 <= yc && a.1 > yc) {
                xs.push(a.0 + (yc - a.1) / (b.1 - a.1) * (b.0 - a.0));
            }
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        for d in xs.chunks(2) {
            if let [od, po] = d {
                let (od, po) = (od.round() as i32, po.round() as i32);
                if po > od {
                    p.vypln(od, y, po - od, 1, farba);
                }
            }
        }
    }
}

/// Znak odmietnutej fotky – kruh a priečka zľava hore doprava dole (hrúbka `h` pixelov – 1,6 bodu, okraje
/// vyhladené).
pub fn odmietnut(p: &mut Platno, cx: f32, cy: f32, r: f32, h: f32, farba: Farba) {
    let (x0, x1) =
        ((cx - r - 1.0).floor().max(0.0) as i32, (cx + r + 1.0).ceil().min(p.sirka as f32 - 1.0) as i32);
    let (y0, y1) =
        ((cy - r - 1.0).floor().max(0.0) as i32, (cy + r + 1.0).ceil().min(p.vyska as f32 - 1.0) as i32);
    let k = std::f32::consts::FRAC_1_SQRT_2;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let d = (dx * dx + dy * dy).sqrt();
            // vzdialenosť od kružnice a od priečky (len vo vnútri kruhu)
            let kruh = (d - (r - h / 2.0)).abs();
            let priecka = if d <= r { ((dx - dy) * k).abs() } else { f32::MAX };
            let pokrytie = (h / 2.0 + 0.5 - kruh.min(priecka)).clamp(0.0, 1.0);
            if pokrytie > 0.0 {
                let i = y as usize * p.sirka + x as usize;
                p.body[i] = orchidea_pismo::zmiesaj(p.body[i], farba, (pokrytie * 255.0) as u8);
            }
        }
    }
}

/// Nakreslí riadok hodnotenia na výšku `y0`.
#[allow(clippy::too_many_arguments)]
pub fn kresli_meta(
    p: &mut PlatnoVMierke,
    pismo: &Pismo,
    t: &Tema,
    y0: i32,
    u: &[UmiestnenieMeta],
    hodnotenie: Option<i8>,
    pod_mysou: Option<PrvokMeta>,
    sprava: Option<&str>,
) {
    let (pozadie, popis, text, chyba) = (t.plocha, t.text_druhy, t.text, t.chyba);
    let (zlata, zlata_svetla) = (t.hviezda, orchidea_pismo::zmiesaj(t.hviezda, 0xFFFFFF, 70));
    p.vypln_riadok(y0, VYSKA_META as i32, pozadie);
    let z = y0 as f32 + VYSKA_META as f32 / 2.0 + VELKOST * 0.36;
    p.text(pismo, "Hodnotenie", 10.0, z, VELKOST, 1.0, popis);
    let mut koniec = 0.0f32;
    let nahlad = match pod_mysou {
        Some(PrvokMeta::Hviezda(n)) => Some(n),
        _ => None,
    };
    for m in u {
        koniec = koniec.max(m.x + m.sirka);
        match m.prvok {
            PrvokMeta::Hviezda(-1) => {
                let (cx, cy) = (m.x + HVIEZDA / 2.0, y0 as f32 + VYSKA_META as f32 / 2.0);
                let zapnute = nahlad.map_or(hodnotenie == Some(-1), |h| h == -1);
                let f = match (zapnute, nahlad.is_some()) {
                    (true, false) => chyba,
                    (true, true) => orchidea_pismo::zmiesaj(chyba, 0xFFFFFF, 70),
                    _ => t.okraj_silny,
                };
                let k = p.m;
                odmietnut(p.p, cx * k, cy * k, 7.5 * k, 1.6 * k, f);
                let x = m.x + HVIEZDA + 18.0;
                p.text(pismo, "Kľúčové slová", x, z, VELKOST, 1.0, popis);
            }
            PrvokMeta::Hviezda(n) => {
                let (cx, cy) = (m.x + HVIEZDA / 2.0, y0 as f32 + VYSKA_META as f32 / 2.0);
                let plna = nahlad.map_or(hodnotenie.unwrap_or(0) >= n, |h| h >= n);
                let (k, (cx, cy)) = (p.m, (cx * p.m, cy * p.m));
                if plna {
                    hviezda(p.p, cx, cy, 8.0 * k, if nahlad.is_some() { zlata_svetla } else { zlata });
                } else {
                    hviezda(p.p, cx, cy, 8.0 * k, t.okraj_silny);
                    hviezda(p.p, cx, cy, 6.2 * k, pozadie);
                }
            }
            PrvokMeta::Kluc(usize::MAX) => {
                p.text(pismo, &m.text, m.x + 4.0, z, VELKOST, 1.0, popis);
            }
            PrvokMeta::Kluc(_) => {
                p.vypln(m.x as i32, y0 + 5, m.sirka as i32 + 16, VYSKA_META as i32 - 10, t.prvok);
                p.text(pismo, &m.text, m.x + OKRAJ, z, VELKOST, 1.0, text);
            }
            PrvokMeta::Odober(_) => {
                let f = if pod_mysou == Some(m.prvok) { chyba } else { popis };
                p.text(pismo, "×", m.x + 3.0, z, VELKOST, 1.0, f);
            }
            PrvokMeta::Pridaj => {
                let f = if pod_mysou == Some(m.prvok) { t.prvok_pod_mysou } else { t.prvok };
                p.vypln(m.x as i32, y0 + 5, m.sirka as i32, VYSKA_META as i32 - 10, f);
                p.text(pismo, &m.text, m.x + OKRAJ, z, VELKOST, 1.0, text);
            }
            PrvokMeta::Vstup => {
                p.vypln(m.x as i32, y0 + 4, m.sirka as i32, VYSKA_META as i32 - 8, t.okolie);
                p.vypln(m.x as i32, y0 + VYSKA_META as i32 - 5, m.sirka as i32, 1, zlata);
                p.text(pismo, &m.text, m.x + 6.0, z, VELKOST, 1.0, text);
            }
        }
    }
    if let Some(t) = sprava {
        let w = pismo.sirka(t, VELKOST, 1.0);
        let x = (p.sirka() - w - 10.0).max(koniec + 12.0);
        let t = pismo.skrat(t, p.sirka() - x - 6.0, VELKOST, 1.0);
        p.text(pismo, &t, x, z, VELKOST, 1.0, chyba);
    }
}

/// Bublina nad riadkom hodnotenia.
pub fn kresli_tip_meta(
    p: &mut PlatnoVMierke,
    pismo: &Pismo,
    t: &Tema,
    u: &[UmiestnenieMeta],
    prvok: PrvokMeta,
    y0: i32,
    text: &str,
) {
    let Some(m) = u.iter().find(|m| m.prvok == prvok) else { return };
    let w = pismo.sirka(text, VELKOST, 1.0) + 16.0;
    let x = m.x.min(p.sirka() - w - 4.0).max(4.0);
    let y = y0 - 28;
    p.vypln(x as i32, y, w as i32, 24, t.plocha_vyssia);
    p.text(pismo, text, x + 8.0, y as f32 + 16.5, VELKOST, 1.0, t.text);
}
