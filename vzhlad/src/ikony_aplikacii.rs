//! Veľké ikony aplikácií, zdrojov a systému pre domovskú obrazovku TV krabičky – „pekné veľké ikonky, nech to
//! vyzerá profesionálne“ (vlastník 28. 11. 2026). Jeden štýl: zaoblená dlaždica s uhlopriečnym prechodom farby,
//! biely plný symbol, kreslené naším kódom na mriežke 100 × 100. **Žiadne cudzie logá** – živá TV a mediálny server
//! majú vlastné všeobecné symboly, meno služby je len v popise. Súkromné doplnky vlastníka majú všeobecnú ikonu.

use crate::kreslic::Kreslic;
use orchidea_pismo::{Farba, zmiesaj};

/// Aplikácia, zdroj alebo systémová položka domovskej obrazovky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aplikacia {
    /// prehrávač médií LÝRA
    Lyra,
    /// živá televízia (prehrávač IPTV)
    ZivaTv,
    /// prehliadač a editor fotografií (Pohľad)
    Fotografie,
    Subory,
    WebovyPrehliadac,
    /// domáci mediálny server (napr. Jellyfin – len ak je server)
    MedialnyServer,
    /// súkromný doplnok vlastníka – všeobecná ikona, meno sa neuvádza
    Doplnok,
    /// filmy a seriály z doplnkov LÝRY (katalógy doplnkov – A, H34)
    FilmySerialy,
    Nastavenia,
    StavKrabicky,
    Aktualizacie,
    /// USB zariadenie – kľúč alebo pevný disk (H242: text „USB zariadenie“, meno typu ostáva)
    UsbKluc,
    Karta,
    DomacaSiet,
    Stiahnute,
    /// **H410:** zdroje (USB zariadenie, karta, stiahnuté) – ikona v Aplikáciách Domova pod Živou TV, otvorí podmenu
    /// zdrojov (vlastník 24. 12. 22:39: „Blok Zdroje dajme ako ikonu pod Živá TV, vymysli mu ikonu“)
    Zdroje,
    Vypnut,
    /// všetky aplikácie – posledná dlaždica, keď sa aplikácie nezmestia
    VsetkyAplikacie,
}

/// Všetky položky (list ikon a skúšky).
pub const VSETKY: [Aplikacia; 18] = [
    Aplikacia::Lyra,
    Aplikacia::ZivaTv,
    Aplikacia::Fotografie,
    Aplikacia::Subory,
    Aplikacia::WebovyPrehliadac,
    Aplikacia::MedialnyServer,
    Aplikacia::Doplnok,
    Aplikacia::FilmySerialy,
    Aplikacia::Nastavenia,
    Aplikacia::StavKrabicky,
    Aplikacia::Aktualizacie,
    Aplikacia::UsbKluc,
    Aplikacia::Karta,
    Aplikacia::DomacaSiet,
    Aplikacia::Stiahnute,
    Aplikacia::Zdroje,
    Aplikacia::Vypnut,
    Aplikacia::VsetkyAplikacie,
];

/// Poradie aplikácií na domovskej obrazovke TV (Domov) – **jediné miesto**, podľa ktorého radí Domov (C) aj KLÍČ
/// (A, dlaždica aplikácie hybridu): LÝRA → server médií (S3) → Živá TV (IPTV) → doplnok vlastníka (aplikácia
/// hybridu S2) → Web (budúci prehliadač internetu); ostatné za nimi v poradí od hostiteľa (**H253 – vlastník 12. 12.
/// 2026 skúška 16:22–17:40: S2 a Živú TV vymeniť** – nahrádza H242 z 11:07 LÝRA → S3 → S2 → Živá TV → Web; skôr
/// 9. 12. 14:42 a 6. 12.).
pub const PORADIE_DOMOVA: [Aplikacia; 5] = [
    Aplikacia::Lyra,
    Aplikacia::MedialnyServer,
    Aplikacia::ZivaTv,
    Aplikacia::Doplnok,
    Aplikacia::WebovyPrehliadac,
];

/// Zoradí aplikácie pre Domov podľa [`PORADIE_DOMOVA`]: najprv tie z neho (ktoré v zozname sú), potom ostatné
/// v doterajšom poradí. Zoradený zoznam sa nezmení (rovnaké údaje v inom poradí = tie isté údaje).
pub fn zorad_pre_domov(v: &mut Vec<Aplikacia>) {
    let mut nove: Vec<Aplikacia> = PORADIE_DOMOVA.iter().copied().filter(|a| v.contains(a)).collect();
    nove.extend(v.iter().copied().filter(|a| !PORADIE_DOMOVA.contains(a)));
    *v = nove;
}

impl Aplikacia {
    /// Popis pod ikonou (tradičný pojem; tvorivý názov len pri produktoch).
    pub fn meno(self) -> &'static str {
        match self {
            Aplikacia::Lyra => "LÝRA",
            Aplikacia::ZivaTv => "Živá TV",
            Aplikacia::Fotografie => "Fotografie",
            Aplikacia::Subory => "Súbory",
            Aplikacia::WebovyPrehliadac => "Web",
            Aplikacia::MedialnyServer => "Server médií",
            Aplikacia::Doplnok => "Doplnok",
            Aplikacia::FilmySerialy => "Filmy a seriály",
            Aplikacia::Nastavenia => "Nastavenia",
            Aplikacia::StavKrabicky => "Stav krabičky",
            Aplikacia::Aktualizacie => "Aktualizácie",
            Aplikacia::UsbKluc => "USB zariadenie",
            Aplikacia::Karta => "Karta",
            Aplikacia::DomacaSiet => "Domáca sieť",
            Aplikacia::Stiahnute => "Stiahnuté",
            Aplikacia::Zdroje => "Zdroje",
            Aplikacia::Vypnut => "Vypnúť",
            Aplikacia::VsetkyAplikacie => "Všetky",
        }
    }

    /// Farby dlaždice (ľavý horný a pravý dolný roh) – tlmené, rovnako tmavé, aby biely symbol mal ≥ 3 : 1.
    /// **H237 (vlastník 12. 12.: „zmeň farbu ikony IPTV – na krajšiu, výraznejšiu“):** Živá TV karmínová (zvyk
    /// „naživo“ = červená) namiesto tlmenej modrozelenej – sýta, odtieň ďaleko od fialovej LÝRY, indigovej servera
    /// médií, modrého Webu, zeleného doplnku aj modrozelenej Domácej siete a od fialovej žiary pozadia Domova; biely
    /// symbol ≥ 4,5 : 1.
    pub fn farby(self) -> (Farba, Farba) {
        match self {
            Aplikacia::Lyra => (0x5A32C2, 0x8156E1),
            Aplikacia::ZivaTv => (0xA3103F, 0xD8325A),
            Aplikacia::Fotografie => (0x9C3A24, 0xB65826),
            Aplikacia::Subory => (0x2C4775, 0x46669F),
            Aplikacia::WebovyPrehliadac => (0x1C4AC9, 0x3372D9),
            Aplikacia::MedialnyServer => (0x3F35B8, 0x5C5FDB),
            Aplikacia::Doplnok => (0x355E45, 0x4C7D5D),
            Aplikacia::FilmySerialy => (0x6E2350, 0x8F3268),
            Aplikacia::Nastavenia => (0x353A42, 0x555C67),
            Aplikacia::StavKrabicky => (0x165B31, 0x1E8541),
            Aplikacia::Aktualizacie => (0x5B25B8, 0x7E4FE0),
            Aplikacia::UsbKluc => (0x343B47, 0x4D5563),
            Aplikacia::Karta => (0x7A2E12, 0xA34A0B),
            Aplikacia::DomacaSiet => (0x13566B, 0x0F6E87),
            Aplikacia::Stiahnute => (0x1E3A86, 0x2759D6),
            // H410: hlboká modrozelená – v druhom rade mriežky medzi červeným Vypnúť a fialovosivým Všetky
            Aplikacia::Zdroje => (0x0C5560, 0x157A86),
            Aplikacia::Vypnut => (0x7A1D1D, 0xA61B1B),
            Aplikacia::VsetkyAplikacie => (0x3A3550, 0x575078),
        }
    }
}

/// Body elipsy (stred, polosy, uhol v stupňoch) – na tvary symbolov.
fn elipsa(cx: f32, cy: f32, a: f32, b: f32) -> Vec<(f32, f32)> {
    (0..40)
        .map(|i| {
            let u = i as f32 / 40.0 * std::f32::consts::TAU;
            (cx + a * u.cos(), cy + b * u.sin())
        })
        .collect()
}

/// Oblúk (body) so stredom, polomerom a uhlami v stupňoch (0 = doprava, 90 = nadol).
fn obluk(cx: f32, cy: f32, r: f32, od: f32, po: f32) -> Vec<(f32, f32)> {
    let n = (((po - od).abs() / 8.0).ceil() as usize).max(4);
    (0..=n)
        .map(|i| {
            let u = (od + (po - od) * i as f32 / n as f32).to_radians();
            (cx + r * u.cos(), cy + r * u.sin())
        })
        .collect()
}

/// Kreslenie symbolu v súradniciach dlaždice 100 × 100.
struct Symbol<'a> {
    k: &'a mut Kreslic,
    x: f32,
    y: f32,
    q: f32,
    biela: Farba,
    tlmena: Farba,
}

impl Symbol<'_> {
    fn b(&self, p: (f32, f32)) -> (f32, f32) {
        (self.x + p.0 * self.q, self.y + p.1 * self.q)
    }
    fn plocha(&mut self, body: &[(f32, f32)], tlmene: bool) {
        let b: Vec<(f32, f32)> = body.iter().map(|&p| self.b(p)).collect();
        let f = if tlmene { self.tlmena } else { self.biela };
        self.k.mnohouholnik(&b, f);
    }
    fn tah(&mut self, body: &[(f32, f32)], hrubka: f32) {
        for w in body.windows(2) {
            let (a, b) = (self.b(w[0]), self.b(w[1]));
            self.k.ciara(a, b, hrubka * self.q, self.biela);
        }
    }
    fn kruh(&mut self, cx: f32, cy: f32, r: f32) {
        let c = self.b((cx, cy));
        self.k.kruh(c.0, c.1, r * self.q, self.biela);
    }
    /// H410: kruh inou farbou (výrez farbou dlaždice).
    fn kruh_farbou(&mut self, cx: f32, cy: f32, r: f32, f: Farba) {
        let c = self.b((cx, cy));
        self.k.kruh(c.0, c.1, r * self.q, f);
    }
    /// H410: ťah inou farbou (delenie tvaru farbou dlaždice).
    fn tah_farbou(&mut self, body: &[(f32, f32)], hrubka: f32, f: Farba) {
        for w in body.windows(2) {
            let (a, b) = (self.b(w[0]), self.b(w[1]));
            self.k.ciara(a, b, hrubka * self.q, f);
        }
    }
    fn obdlznik(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, f: Farba) {
        let p = self.b((x, y));
        self.k.obdlznik(p.0, p.1, w * self.q, h * self.q, r * self.q, f);
    }
    fn ram(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, hrubka: f32) {
        let p = self.b((x, y));
        let biela = self.biela;
        self.k.ram_dnu(p.0, p.1, w * self.q, h * self.q, r * self.q, hrubka * self.q, biela);
    }
}

/// Nakreslí ikonu `a` – dlaždicu veľkosti `s` bodov s ľavým horným rohom v (x, y). Hĺbka **len tieňovaním**
/// (vlastník 28. 11. 2026: „3D vzhľad … tieňovaním, jemným, ktoré ikony položí do priestoru“): jedno svetlo zhora
/// zľava – svetlejší horný ľavý roh, tenký svetlý lem hore, mäkký vrhnutý tieň pod dlaždicou a jemný tieň symbolu.
/// `zdvihnuta` (zameraná) má väčší a nižší tieň – „leží vyššie“. V programe sa ikona vykreslí raz a uloží
/// (chladný systém – tiene a prechody sa nepočítajú pri každom snímku).
pub fn kresli(k: &mut Kreslic, a: Aplikacia, x: f32, y: f32, s: f32, zdvihnuta: bool) {
    let (tmava, svetla) = a.farby();
    let r = s * 0.24;
    // mäkký vrhnutý tieň: vrstvy čiernej s malým krytím, posunuté nadol
    let (posun, rozsah, sila) =
        if zdvihnuta { (s * 0.10, s * 0.18, 7.0) } else { (s * 0.05, s * 0.105, 7.0) };
    let n = (rozsah.round() as usize).clamp(3, 24);
    // n vrstiev naraz (bod po bode ako n zaoblených obdĺžnikov za sebou – `Kreslic::vrstvy_tiena`)
    k.vrstvy_tiena(x, y, s, r, posun, rozsah, n, sila);
    k.obdlznik_s_prechodom(x, y, s, s, r, svetla, tmava);
    k.lem_svetla(x, y, s, s, r, (s * 0.014).max(1.0), 0xFFFFFF, 110);
    let stred = zmiesaj(tmava, svetla, 128);
    // symbol: najprv jemný tieň (tmavší odtieň dlaždice, o kúsok nižšie), potom biely
    for (farba, dy) in [(zmiesaj(tmava, 0x000000, 110), s * 0.016), (0xFFFFFF, 0.0)] {
        let mut sy =
            Symbol { k, x, y: y + dy, q: s / 100.0, biela: farba, tlmena: zmiesaj(stred, farba, 150) };
        symbol(&mut sy, a, stred);
    }
}

/// Dlaždica s vlastným obrazom (`o` – štvorec `ow × oh`, napr. ikona z karty vlastníka). **H170** (vlastník 9. 12.,
/// Domov: „ikona S3/S2 cez celú plochu dlaždice“): obraz **vyplní celú dlaždicu** so zaoblením dlaždice, bez tieňa
/// – body 0xTTRRGGBB s priehľadnosťou TT ([`Kreslic::obraz_s_priehladnostou`]: priehľadné časti ukážu pozadie
/// Domova); svetlý lem len pri nepriehľadnom obraze (rohy kryté – okraj dlaždice). **D1 kontroly H179:** logo
/// priehľadnej ikony musí byť na pozadí vidno – pri kontraste pod 3 : 1 (WCAG 2.2, 1.4.11) leží pod ním podložka
/// dlaždice ([`podlozka_pod_logo`]). Zameraná dlaždica (`_zdvihnuta`) je väčšia a má rámik – to kreslí volajúci.
#[allow(clippy::too_many_arguments)]
pub fn kresli_obraz(
    k: &mut Kreslic,
    a: Aplikacia,
    o: &[Farba],
    ow: usize,
    oh: usize,
    x: f32,
    y: f32,
    s: f32,
    _zdvihnuta: bool,
) {
    if ow == 0 || oh == 0 || o.len() < ow * oh {
        return;
    }
    let r = s * 0.24;
    let nepriehladny = [o[0], o[ow - 1], o[(oh - 1) * ow], o[oh * ow - 1]].iter().all(|b| b >> 24 == 0);
    if !nepriehladny {
        podlozka_pod_logo(k, a, o, ow, oh, (x, y, s, r));
    }
    k.obraz_s_priehladnostou(o, ow, oh, x, y, s, s, r);
    if nepriehladny {
        k.lem_svetla(x, y, s, s, r, (s * 0.014).max(1.0), 0xFFFFFF, 110);
    }
}

/// Najmenší kontrast loga priehľadnej ikony voči tomu, na čom leží (WCAG 2.2, 1.4.11 – grafika).
pub const KONTRAST_LOGA: f64 = 3.0;

/// **H170 (D1 kontroly H179):** farba loga – priemer krytých bodov ikony (vzorky 32 × 32, vážené krytím);
/// `None` = ikona je celá priehľadná.
pub fn farba_loga(o: &[Farba], ow: usize, oh: usize) -> Option<Farba> {
    if ow == 0 || oh == 0 || o.len() < ow * oh {
        return None;
    }
    let (mut vaha, mut c) = (0u64, [0u64; 3]);
    for j in 0..32 {
        for i in 0..32 {
            let b = o[(j * oh / 32) * ow + i * ow / 32];
            let kr = 255 - (b >> 24) as u64;
            vaha += kr;
            for (n, z) in c.iter_mut().enumerate() {
                *z += ((b >> (16 - 8 * n)) & 0xFF) as u64 * kr;
            }
        }
    }
    (vaha > 0).then(|| (((c[0] / vaha) << 16) | ((c[1] / vaha) << 8) | (c[2] / vaha)) as Farba)
}

/// **H170 (D1):** podložka pod priehľadnú ikonu, keď logo na tom, čo je pod dlaždicou (priemer plátna – vzorky
/// 16 × 16), nemá kontrast [`KONTRAST_LOGA`]: náš prechod farieb aplikácie `a`, ak s ním logo kontrast má, inak
/// neutrálna tmavá alebo svetlá plocha (tá s väčším kontrastom – aspoň 3 : 1 pri každej farbe loga).
pub fn podlozka_pod_logo(
    k: &mut Kreslic,
    a: Aplikacia,
    o: &[Farba],
    ow: usize,
    oh: usize,
    (x, y, s, r): (f32, f32, f32, f32),
) {
    let Some(logo) = farba_loga(o, ow, oh) else { return };
    let m = k.mierka;
    let (w, h) = (k.p.sirka, k.p.vyska);
    let (mut c, mut n) = ([0u64; 3], 0u64);
    for j in 0..16 {
        for i in 0..16 {
            let px = ((x + s * (i as f32 + 0.5) / 16.0) * m) as usize;
            let py = ((y + s * (j as f32 + 0.5) / 16.0) * m) as usize;
            if px < w && py < h {
                let b = k.p.body[py * w + px];
                for (q, z) in c.iter_mut().enumerate() {
                    *z += ((b >> (16 - 8 * q)) & 0xFF) as u64;
                }
                n += 1;
            }
        }
    }
    if n == 0 {
        return;
    }
    let pozadie = (((c[0] / n) << 16) | ((c[1] / n) << 8) | (c[2] / n)) as Farba;
    if crate::kontrast::pomer(logo, pozadie) >= KONTRAST_LOGA {
        return;
    }
    let (tmava, svetla) = a.farby();
    if crate::kontrast::pomer(logo, zmiesaj(tmava, svetla, 128)) >= KONTRAST_LOGA
        && crate::kontrast::pomer(logo, tmava).min(crate::kontrast::pomer(logo, svetla)) >= KONTRAST_LOGA
    {
        k.obdlznik_s_prechodom(x, y, s, s, r, svetla, tmava);
        return;
    }
    let (tmava, svetla) = (0x1C1E28, 0xECEEF4);
    let f = if crate::kontrast::pomer(logo, tmava) >= crate::kontrast::pomer(logo, svetla) {
        tmava
    } else {
        svetla
    };
    k.obdlznik(x, y, s, s, r, f);
}

/// Symbol ikony `a` (bez dlaždice).
fn symbol(sy: &mut Symbol, a: Aplikacia, stred: Farba) {
    match a {
        Aplikacia::Lyra => {
            // lýra: dve prehnuté ramená, priečka, štyri struny a podstavec
            // ramená sa dole zbiehajú k podstavcu a hore roztvárajú do rohov – tvar lýry, nie koša
            let lave = [
                (45.0, 75.0),
                (36.0, 70.0),
                (30.0, 60.0),
                (31.0, 48.0),
                (35.0, 39.0),
                (33.0, 30.0),
                (27.0, 23.0),
                (22.0, 22.0),
            ];
            let prave: Vec<(f32, f32)> = lave.iter().map(|&(px, py)| (100.0 - px, py)).collect();
            sy.tah(&lave, 6.0);
            sy.tah(&prave, 6.0);
            sy.tah(&[(34.0, 36.0), (66.0, 36.0)], 5.0);
            for sx in [44.0, 50.0, 56.0] {
                sy.tah(&[(sx, 36.0), (sx, 72.0)], 2.6);
            }
            let b = sy.biela;
            sy.obdlznik(38.0, 72.0, 24.0, 8.0, 4.0, b);
        }
        Aplikacia::ZivaTv => {
            sy.ram(20.0, 30.0, 60.0, 40.0, 7.0, 6.0);
            sy.tah(&[(40.0, 79.0), (60.0, 79.0)], 6.0);
            sy.tah(&[(50.0, 71.0), (50.0, 78.0)], 5.0);
            // vysielanie naživo: bod a dve vlny
            sy.kruh(50.0, 50.0, 5.0);
            sy.tah(&obluk(50.0, 50.0, 11.0, 210.0, 330.0), 4.0);
            sy.tah(&obluk(50.0, 50.0, 11.0, 30.0, 150.0), 4.0);
        }
        Aplikacia::Fotografie => {
            sy.ram(20.0, 24.0, 60.0, 52.0, 8.0, 6.0);
            sy.plocha(&[(27.0, 69.0), (43.0, 48.0), (53.0, 60.0), (61.0, 51.0), (73.0, 69.0)], false);
            sy.kruh(63.0, 38.0, 6.0);
        }
        Aplikacia::Subory => {
            sy.plocha(
                &[(20.0, 30.0), (40.0, 30.0), (46.0, 36.0), (80.0, 36.0), (80.0, 74.0), (20.0, 74.0)],
                true,
            );
            sy.plocha(&[(20.0, 44.0), (80.0, 44.0), (80.0, 74.0), (20.0, 74.0)], false);
        }
        Aplikacia::WebovyPrehliadac => {
            sy.tah(&obluk(50.0, 50.0, 28.0, 0.0, 360.0), 5.0);
            sy.tah(
                &elipsa(50.0, 50.0, 12.0, 28.0).into_iter().chain([(62.0, 50.0)]).collect::<Vec<_>>(),
                4.5,
            );
            sy.tah(&[(23.0, 50.0), (77.0, 50.0)], 4.5);
            sy.tah(&[(28.0, 36.0), (72.0, 36.0)], 4.0);
            sy.tah(&[(28.0, 64.0), (72.0, 64.0)], 4.0);
        }
        Aplikacia::MedialnyServer => {
            // domov (strecha a steny) a v ňom prehrať – domáci server s filmami a hudbou
            sy.tah(&[(20.0, 48.0), (50.0, 23.0), (80.0, 48.0)], 6.0);
            sy.tah(&[(28.0, 42.0), (28.0, 77.0), (72.0, 77.0), (72.0, 42.0)], 6.0);
            sy.plocha(&[(44.0, 47.0), (61.0, 58.0), (44.0, 69.0)], false);
        }
        Aplikacia::Doplnok => {
            let b = sy.biela;
            sy.obdlznik(28.0, 38.0, 36.0, 36.0, 5.0, b);
            sy.kruh(46.0, 31.0, 8.5);
            sy.kruh(71.0, 56.0, 8.5);
        }
        Aplikacia::FilmySerialy => {
            // filmová klapka: telo s „prehrať“ a šikmá klapka so šikmými pruhmi – filmy a seriály z doplnkov
            let b = sy.biela;
            sy.obdlznik(22.0, 44.0, 56.0, 34.0, 5.0, b);
            sy.plocha(&[(22.0, 30.0), (74.0, 22.0), (76.0, 32.0), (24.0, 40.0)], false);
            // horná hrana klapky y = 30 − 8 (x − 22) / 52, dolná y = 40 − 8 (x − 24) / 52
            let hore = |x: f32| 30.0 - 8.0 * (x - 22.0) / 52.0;
            let dole = |x: f32| 40.0 - 8.0 * (x - 24.0) / 52.0;
            let vyrez = |sy: &mut Symbol, body: &[(f32, f32)]| {
                let b: Vec<(f32, f32)> = body.iter().map(|&p| sy.b(p)).collect();
                sy.k.mnohouholnik(&b, stred);
            };
            for i in 0..3 {
                let x = 32.0 + i as f32 * 14.0;
                vyrez(
                    sy,
                    &[
                        (x, hore(x)),
                        (x + 7.0, hore(x + 7.0)),
                        (x + 11.0, dole(x + 11.0)),
                        (x + 4.0, dole(x + 4.0)),
                    ],
                );
            }
            vyrez(sy, &[(44.0, 52.0), (59.0, 61.0), (44.0, 70.0)]);
        }
        Aplikacia::Nastavenia => {
            let (r_paty, r_hlavy) = (20.0, 30.0);
            let mut obrys = Vec::new();
            for i in 0..8 {
                let st = i as f32 * 45.0;
                let bod = |r: f32, u: f32| {
                    let u = (u - 90.0f32).to_radians();
                    (50.0 + r * u.cos(), 50.0 + r * u.sin())
                };
                obrys.extend([bod(r_paty, st - 14.0), bod(r_hlavy, st - 8.0), bod(r_hlavy, st + 8.0)]);
                obrys.push(bod(r_paty, st + 14.0));
            }
            sy.plocha(&obrys, false);
            let c = sy.b((50.0, 50.0));
            let q = sy.q;
            sy.k.kruh(c.0, c.1, 9.0 * q, stred);
        }
        Aplikacia::StavKrabicky => {
            let b = sy.biela;
            sy.obdlznik(22.0, 58.0, 56.0, 16.0, 6.0, b);
            sy.obdlznik(28.0, 64.0, 6.0, 4.0, 2.0, stred);
            sy.tah(
                &[
                    (22.0, 42.0),
                    (36.0, 42.0),
                    (42.0, 28.0),
                    (50.0, 50.0),
                    (56.0, 36.0),
                    (62.0, 42.0),
                    (78.0, 42.0),
                ],
                5.0,
            );
        }
        Aplikacia::Aktualizacie => {
            sy.tah(&obluk(50.0, 50.0, 24.0, -60.0, 225.0), 6.0);
            sy.plocha(&[(56.0, 18.0), (72.0, 26.0), (58.0, 36.0)], false);
            sy.tah(&[(50.0, 38.0), (50.0, 60.0)], 6.0);
            sy.tah(&[(41.0, 52.0), (50.0, 61.0), (59.0, 52.0)], 6.0);
        }
        Aplikacia::UsbKluc => {
            let b = sy.biela;
            sy.obdlznik(37.0, 42.0, 26.0, 38.0, 7.0, b);
            sy.ram(41.0, 20.0, 18.0, 24.0, 3.0, 4.5);
            sy.obdlznik(45.0, 27.0, 4.0, 5.0, 1.0, b);
            sy.obdlznik(51.0, 27.0, 4.0, 5.0, 1.0, b);
        }
        Aplikacia::Karta => {
            sy.plocha(&[(33.0, 20.0), (61.0, 20.0), (69.0, 28.0), (69.0, 80.0), (33.0, 80.0)], false);
            for i in 0..4 {
                sy.obdlznik(38.0 + i as f32 * 7.0, 25.0, 4.0, 11.0, 1.0, stred);
            }
        }
        Aplikacia::DomacaSiet => {
            sy.tah(&[(50.0, 30.0), (30.0, 68.0), (70.0, 68.0), (50.0, 30.0)], 5.0);
            sy.kruh(50.0, 30.0, 10.0);
            sy.kruh(30.0, 68.0, 10.0);
            sy.kruh(70.0, 68.0, 10.0);
        }
        Aplikacia::Stiahnute => {
            sy.tah(&[(50.0, 20.0), (50.0, 58.0)], 6.0);
            sy.tah(&[(37.0, 46.0), (50.0, 59.0), (63.0, 46.0)], 6.0);
            sy.tah(&[(23.0, 62.0), (23.0, 77.0), (77.0, 77.0), (77.0, 62.0)], 6.0);
        }
        // H410: vlastný symbol Zdrojov – tri úložiská na sebe (valec rozdelený na tri kotúče, ako disky v stĺpci)
        // a vpravo dole v krúžku šípka von (zdroj sa otvorí); jednoduché plné tvary, čitateľné aj pri 44 bodoch
        Aplikacia::Zdroje => {
            let (cx, rx, ry) = (44.0, 22.0, 7.5);
            let oval = |cy: f32, od: f32, po: f32| -> Vec<(f32, f32)> {
                obluk(0.0, 0.0, 1.0, od, po).into_iter().map(|(x, y)| (cx + rx * x, cy + ry * y)).collect()
            };
            // telo: horná polovica hornej elipsy (zľava cez vrch doprava), dolná polovica dolnej (sprava cez spodok)
            let mut telo = oval(28.0, 180.0, 360.0);
            telo.extend(oval(72.0, 0.0, 180.0));
            sy.plocha(&telo, false);
            // delenie na tri kotúče a vrchný lem farbou dlaždice
            for cy in [42.5, 57.0] {
                sy.tah_farbou(&oval(cy, 0.0, 180.0), 3.5, stred);
            }
            sy.tah_farbou(&oval(28.0, 0.0, 360.0), 3.0, stred);
            // šípka von vpravo dole v krúžku
            sy.kruh(72.0, 72.0, 16.0);
            sy.kruh_farbou(72.0, 72.0, 12.5, stred);
            sy.tah(&[(66.0, 78.0), (78.0, 66.0)], 4.5);
            sy.tah(&[(70.0, 66.0), (78.0, 66.0), (78.0, 74.0)], 4.5);
        }
        Aplikacia::Vypnut => {
            sy.tah(&obluk(50.0, 53.0, 24.0, -50.0, 230.0), 6.5);
            sy.tah(&[(50.0, 22.0), (50.0, 50.0)], 6.5);
        }
        Aplikacia::VsetkyAplikacie => {
            let b = sy.biela;
            for r in 0..3 {
                for c in 0..3 {
                    sy.obdlznik(24.0 + c as f32 * 19.0, 24.0 + r as f32 * 19.0, 14.0, 14.0, 4.0, b);
                }
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::kontrast::pomer;

    #[test]
    fn biely_symbol_ma_kontrast_na_celej_dlazdici() {
        for a in VSETKY {
            let (f1, f2) = a.farby();
            for f in [f1, f2, zmiesaj(f1, f2, 128)] {
                assert!(
                    pomer(0xFFFFFF, f) >= 4.5,
                    "{a:?}: biela na #{f:06X} len {:.2} : 1",
                    pomer(0xFFFFFF, f)
                );
            }
        }
    }

    /// Odtieň (stupne 0–360) a sýtosť (chroma 0–1: rozdiel najsilnejšej a najslabšej zložky) farby.
    fn odtien_a_sytost(f: Farba) -> (f32, f32) {
        let (r, g, b) = (((f >> 16) & 0xFF) as f32, ((f >> 8) & 0xFF) as f32, (f & 0xFF) as f32);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let d = max - min;
        let h = if d == 0.0 {
            0.0
        } else if max == r {
            60.0 * ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        (h, d / 255.0)
    }

    /// **H237:** Živá TV na Domove výraznejšia – sýtejšia ako predtým (tlmená modrozelená) a odtieňom aspoň 40° od
    /// dlaždíc Domova ([`PORADIE_DOMOVA`]) a Domácej siete; od fialového akcentu témy Noc (žiara pozadia Domova)
    /// tiež; voči tmavému okoliu Domova svetlejší roh ≥ 3 : 1 (predtým 3,9 : 1 tiež len svetlejší roh).
    #[test]
    fn h237_ziva_tv_vyrazna_a_odlisna() {
        let (t, s) = Aplikacia::ZivaTv.farby();
        let (h, sat) = odtien_a_sytost(s);
        let (_, stara) = odtien_a_sytost(0x128085);
        assert!(sat >= stara + 0.15, "sýtosť {sat:.2} (predtým {stara:.2})");
        let rozdiel = |a: f32, b: f32| (a - b).abs().min(360.0 - (a - b).abs());
        for a in
            PORADIE_DOMOVA.iter().copied().chain([Aplikacia::DomacaSiet]).filter(|&a| a != Aplikacia::ZivaTv)
        {
            let (ha, _) = odtien_a_sytost(a.farby().1);
            assert!(rozdiel(h, ha) >= 40.0, "{a:?}: odtieň {ha:.0}° pri Živej TV {h:.0}°");
        }
        let (akcent, _) = odtien_a_sytost(crate::tema::NOC.akcent);
        assert!(rozdiel(h, akcent) >= 40.0, "akcent témy {akcent:.0}°");
        assert!(pomer(s, crate::tema::NOC.okolie) >= 3.0 && pomer(t, crate::tema::NOC.okolie) >= 2.0);
    }

    /// H253: poradie Domova (vlastník 12. 12. večer, nahrádza H242 z 11:07) – LÝRA, server médií, Živá TV,
    /// doplnok (S2), Web, potom ostatné v doterajšom poradí; chýbajúce sa preskočia, dvakrát zoradené = raz zoradené.
    #[test]
    fn poradie_domova_h253() {
        use Aplikacia as A;
        let mut v = vec![A::Nastavenia, A::WebovyPrehliadac, A::ZivaTv, A::FilmySerialy, A::Doplnok, A::Lyra];
        v.push(A::MedialnyServer);
        zorad_pre_domov(&mut v);
        let cakane = [
            A::Lyra,
            A::MedialnyServer,
            A::ZivaTv,
            A::Doplnok,
            A::WebovyPrehliadac,
            A::Nastavenia,
            A::FilmySerialy,
        ];
        assert_eq!(v, cakane);
        zorad_pre_domov(&mut v);
        assert_eq!(v, cakane);
        let mut v = vec![A::Subory, A::ZivaTv, A::Lyra];
        zorad_pre_domov(&mut v);
        assert_eq!(v, [A::Lyra, A::ZivaTv, A::Subory]);
    }

    #[test]
    fn mena_su_jedinecne_a_symbol_sa_nakreslil() {
        for (i, a) in VSETKY.iter().enumerate() {
            assert!(VSETKY[i + 1..].iter().all(|b| b.meno() != a.meno()), "{a:?}");
            let mut k = Kreslic::novy(120.0, 120.0, 1.0, 0x000000);
            kresli(&mut k, *a, 10.0, 10.0, 100.0, false);
            let biele = k.p.body.iter().filter(|&&b| b == 0xFFFFFF).count();
            assert!(biele > 300, "{a:?}: symbol má len {biele} bielych bodov");
        }
    }
}
