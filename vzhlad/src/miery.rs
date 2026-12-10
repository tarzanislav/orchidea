//! Spoločné návrhové hodnoty všetkých tém: mriežka 4 bodov, rozostupy, zaoblenia, výšky prvkov a typografická
//! stupnica písma STONKA. Hodnoty sú v **bodoch**; na obrazovke s mierkou (HiDPI) sa násobia mierkou
//! (`Kreslic::mierka`) – 100 % = 1 bod na 1 obrazový bod, 200 % = 2 obrazové body.

/// Základ mriežky – každý rozostup a rozmer je jej násobkom.
pub const MRIEZKA: f32 = 4.0;
/// Povolené rozostupy (násobky mriežky).
pub const ROZOSTUPY: [f32; 9] = [4.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0, 40.0, 48.0];

/// Zaoblenie malých prvkov (tlačidlá, polia).
pub const R_MALE: f32 = 6.0;
/// Zaoblenie kariet, náhľadov, panelov.
pub const R: f32 = 8.0;
/// Zaoblenie veľkých plôch (dialógy, dlaždice TV).
pub const R_VELKE: f32 = 12.0;

/// Výška hornej lišty.
pub const LISTA: f32 = 52.0;
/// Tlačidlo s ikonou (štvorec) a výška tlačidla s textom.
pub const TLACIDLO: f32 = 36.0;
/// Malé tlačidlo (v paneli).
pub const TLACIDLO_MALE: f32 = 28.0;
/// Výška poľa na zadanie hodnoty.
pub const POLE: f32 = 32.0;
/// Výška štítku (zaoblenie = polovica výšky).
pub const STITOK: f32 = 28.0;
/// Šírka pravého panelu úprav.
pub const PANEL: f32 = 320.0;
/// Stopa posuvníka a priemer jeho úchopu.
pub const STOPA: f32 = 4.0;
pub const UCHOP: f32 = 16.0;
/// Rámik zamerania: hrúbka a medzera od prvku (na TV dvojnásobok – viditeľný z gauča).
pub const ZAMERANIE_HRUBKA: f32 = 2.0;
pub const ZAMERANIE_ODSTUP: f32 = 2.0;
pub const TV_ZAMERANIE_HRUBKA: f32 = 4.0;
pub const TV_ZAMERANIE_ODSTUP: f32 = 4.0;
/// Výška tlačidla a riadku zoznamu na TV.
pub const TV_TLACIDLO: f32 = 72.0;
/// Zväčšenie zameraného prvku na TV (okolo stredu; prechod ≤ 150 ms len pri pohybe zamerania)
pub const TV_ZAMERANE_ZVACSENIE: f32 = 1.05;
/// Bezpečná plocha grafiky na TV (EBU R 95: 5 % šírky a výšky od okraja – niektoré televízory obraz orežú).
pub const TV_OKRAJ_X: f32 = 96.0;
pub const TV_OKRAJ_Y: f32 = 56.0;
/// H116: bezpečná plocha **akcie** (ITU-R BT.1848-1, EBU R 95: 3,5 % šírky a výšky od okraja) – obrazovky s ľavým
/// menu a mriežkou plagátov (knižnica a domov S3, menu IPTV a Doplnkov) ňou využijú plochu, ktorú doteraz nechával
/// väčší okraj grafiky [`TV_OKRAJ_X`] (5 %; vlastník 8. 12.: „priestor, s ktorým musíme narábať ako so zlatom“).
/// Odporúčanie uvádza, že spotrebiče dnes obraz väčšinou neorezávajú (bez overscanu); pri orezaní predpokladá
/// spolu 7 ± 1 % a najviac 4 % na jednom okraji – sklenené podložky a plagáty ležia na hranici 3,5 %, texty v nich
/// majú vlastný vnútorný okraj. Hodnoty pre plochu 1920 × 1080 bodov ([`okraj_akcie`]) na mriežke 4 bodov.
pub const TV_PODIEL_AKCIE: f32 = 0.035;
pub const TV_AKCIA_X: f32 = 68.0;
pub const TV_AKCIA_Y: f32 = 40.0;

/// H116: okraj bezpečnej plochy akcie pre plochu `sirka` × `vyska` bodov (hore na mriežku 4 bodov) – 1920 × 1080
/// → 68 × 40, H130: 21 : 9 (2560 × 1080) → 92 × 40 ([`StupnicaTv::akcia_x`]).
pub fn okraj_akcie(sirka: f32, vyska: f32) -> (f32, f32) {
    let k = |x: f32| (x * TV_PODIEL_AKCIE / MRIEZKA).ceil() * MRIEZKA;
    (k(sirka), k(vyska))
}

/// H130: plocha obrazoviek TV 16 : 9 v bodoch – výška je vždy 1080 bodov (režim obrazu mení len mierku kreslenia:
/// 720p 2/3, 4K 2), šírka podľa pomeru strán rozhrania ([`sirka_plochy`]).
pub const TV_PLOCHA_16_9: (f32, f32) = (1920.0, 1080.0);

/// **H130** (vlastník 8. 12.: „prispôsobiť celej obrazovke … percentuálne sa prepočíta samo“): šírka plochy
/// obrazoviek TV v bodoch pre rozhranie `sirka` × `vyska` obrazových bodov (snímka KMS) – výška ostáva 1080 bodov,
/// šírka = 1080 × pomer strán: **16 : 9 (± 2 %, aj 1366 × 768) presne 1920** (rozloženie bez zmeny), širšie
/// (21 : 9 – 2560 × 1080 → 2560, 3440 × 1440 → 2580, 3840 × 1600 → 2592) dole na mriežku 4 bodov; užšie ako 16 : 9
/// (a neznáme) 1920.
pub fn sirka_plochy(sirka: u32, vyska: u32) -> f32 {
    let (w16, h) = TV_PLOCHA_16_9;
    if vyska == 0 {
        return w16;
    }
    let w = h * sirka as f32 / vyska as f32;
    if w <= w16 * 1.02 {
        return w16;
    }
    (w / MRIEZKA).floor() * MRIEZKA
}
/// Ikony: mriežka 20 × 20 bodov, ťah 1,7 bodu s okrúhlymi koncami (pri inej veľkosti v pomere).
pub const IKONA: f32 = 20.0;
pub const TAH_IKONY: f32 = 1.7;

/// Rez písma STONKA: výška veľkého písmena a hrúbka ťahu (v bodoch).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rez {
    pub meno: &'static str,
    pub velkost: f32,
    pub hrubka: f32,
}

/// Typografická stupnica – obrazovky počítača (vzdialenosť ~60 cm).
pub const POPIS: Rez = Rez { meno: "popis", velkost: 11.0, hrubka: 1.05 };
pub const TEXT: Rez = Rez { meno: "text", velkost: 12.0, hrubka: 1.1 };
pub const TEXT_SILNY: Rez = Rez { meno: "text silný", velkost: 12.0, hrubka: 1.5 };
pub const TLACIDLO_REZ: Rez = Rez { meno: "tlačidlo", velkost: 13.0, hrubka: 1.5 };
pub const NADPIS: Rez = Rez { meno: "nadpis panelu", velkost: 13.0, hrubka: 1.65 };
pub const PODTITUL: Rez = Rez { meno: "podtitul", velkost: 15.0, hrubka: 1.3 };
pub const NADPIS_VELKY: Rez = Rez { meno: "nadpis", velkost: 18.0, hrubka: 1.9 };
pub const TITUL: Rez = Rez { meno: "titul", velkost: 28.0, hrubka: 2.4 };
/// Stupnica pre obrazovku na diaľku (TV krabička, ~3 m) – overená uhlom znaku (`uhol_znaku`). **Menšie UI**
/// (vlastník 5. 12. 2026 na 05: „menšie ponuky aj Domov“, rozhodnutie A #22 7445167353): text 32 → 28 bodov,
/// nadpis 44 → 38, titul 64 → 56, popis 26 → 24; rozmery rozloženia × [`TV_MIERKA_ROZLOZENIA`].
pub const TV_POPIS: Rez = Rez { meno: "TV popis", velkost: 24.0, hrubka: 2.05 };
pub const TV_TEXT: Rez = Rez { meno: "TV text", velkost: 28.0, hrubka: 2.35 };
pub const TV_NADPIS: Rez = Rez { meno: "TV nadpis", velkost: 38.0, hrubka: 3.15 };
pub const TV_TITUL: Rez = Rez { meno: "TV titul", velkost: 56.0, hrubka: 4.4 };
/// H116 (vlastník 8. 12. na 02: „pri filmoch sú písmená veľmi veľké – zmenšiť skúšobne o 1/3“): názov pod plagátom
/// (TV popis × 2/3) a rok či sezóna pod ním – o stupeň menší (rok bol rovnako veľký ako názov). Na malom televízore
/// rastú s mierkou ako ostatné rezy, pod referenciu sa nezmenšujú ([`StupnicaTv::nazov_karty`]).
pub const TV_NAZOV_KARTY: Rez = Rez { meno: "TV názov karty", velkost: 16.0, hrubka: 1.45 };
pub const TV_ROK_KARTY: Rez = Rez { meno: "TV rok karty", velkost: 14.0, hrubka: 1.3 };
/// H116 (vlastník 8. 12., IPTV: „druhé menu – kategórie – o 1/3 užšie, menšie“): riadky stĺpca kategórií
/// (TV text × 2/3); na malom televízore rastú s mierkou, pod referenciu nie ([`StupnicaTv::kategoria`]).
pub const TV_KATEGORIA: Rez = Rez { meno: "TV kategória", velkost: 18.0, hrubka: 1.6 };
/// H130: mierka, pod ktorou sa názov a rok pod plagátom a riadky stĺpca kategórií zmenšujú s mierkou (do H130
/// dolná hranica mierky – tam mali najmenšiu veľkosť [`TV_NAZOV_KARTY`], [`TV_ROK_KARTY`], [`TV_KATEGORIA`]).
/// Pod ňou je televízor väčší ako ~60″ (alebo voľba Menšie): menší rez má na ňom uhol znaku aspoň taký ako
/// [`TV_NAZOV_KARTY`] na referenčnom 50″ (skúška `h130_nazov_karty_na_velkom_televizore`).
pub const TV_MIERKA_PLNEHO_NAZVU: f32 = 0.75;
/// H116: tučný rez (vlastník 8. 12.: „texty v menu daj hrubým písmom“) – hrubší ťah, pomer ako TEXT → TEXT SILNÝ.
pub const TUCNE: f32 = 1.4;

/// Tučná podoba rezu `r` (rovnaká výška písmen, hrubší ťah – text je o málo širší).
pub fn tucny(r: Rez) -> Rez {
    Rez { hrubka: r.hrubka * TUCNE, ..r }
}

/// Ľavé menu TV: ešte hrubší ťah (vlastník 8. 12. „hrubým písmom“; posúdenie H116 – [`TUCNE`] je z 3 m sotva vidno).
pub const TUCNE_MENU: f32 = 1.75;

/// Mierka rozloženia pri referenčnom televízore: rozmery obrazoviek TV sú v bodoch pôvodného návrhu (text 32)
/// a pri referencii sa násobia 0,875 – celé rozhranie je o 1/8 menšie (dlaždice, okraje, riadky), písmo podľa
/// rezov `TV_*`.
pub const TV_MIERKA_ROZLOZENIA: f32 = 0.875;

/// Celá stupnica (na list dizajnového systému).
pub const STUPNICA: [Rez; 12] = [
    POPIS,
    TEXT,
    TEXT_SILNY,
    TLACIDLO_REZ,
    NADPIS,
    PODTITUL,
    NADPIS_VELKY,
    TITUL,
    TV_POPIS,
    TV_TEXT,
    TV_NADPIS,
    TV_TITUL,
];

/// Obrazovka na diaľku: vzdialenosť diváka a referenčný televízor (16 : 9, 1080 riadkov). Stupnica sa prispôsobí
/// rozmeru televízora z EDID a voľbe „veľkosť písma“ (`StupnicaTv::pre`).
pub const TV_VZDIALENOST_M: f32 = 3.0;
pub const TV_UHLOPRIECKA_PALCE: f32 = 50.0;
pub const TV_RIADKY: f32 = 1080.0;
/// Výška veľkého písmena v oblúkových minútach. Ergonomická zásada pre čítanie z obrazovky (ISO 9241-303 – hodnoty
/// podľa verejných zhrnutí normy, text normy projekt zatiaľ nemá) uvádza najmenej 16′, odporúčané 20′ a viac. Po
/// rozhodnutí vlastníka o menšom UI (5. 12. 2026) má referenčný televízor popis 15,9′ a text 18,5′ – prahy sú
/// preto 15′ (popis) a 17,5′ (text a väčšie) – pri zaokrúhlení veľkosti na 2 body vyjde na niektorom televízore
/// popis až 15,3′ a text 17,8′; pod dolnou hranicou zásady je to vedomá voľba vlastníka.
pub const UHOL_NAJMENEJ: f32 = 15.0;
pub const UHOL_ODPORUCANY: f32 = 17.5;
/// H116: vplyv fyzickej veľkosti **menšieho** televízora než referenčný na stupnicu (exponent pomeru výšok obrazu):
/// 1 = rovnaký uhol znaku ako referencia z 3 m (do 8. 12.: 43″ mal písmo aj rozloženie o 15 % väčšie, 32″ o 56 %),
/// 0,5 = polovičný vplyv (odmocnina) – zodpovedá divákovi, ktorý pri menšom televízore sedí bližšie (vzdialenosť
/// rastie s odmocninou výšky obrazu: 43″ 2,8 m, 32″ 2,4 m). Väčší televízor ako referencia ostáva s plným vplyvom
/// (väčšia obrazovka = viac plagátov). Voľba „veľkosť písma“ (vzdialenosť) ostáva ako výnimka.
pub const TV_VPLYV_MENSIEHO: f32 = 0.5;

/// Uhol (oblúkové minúty), pod ktorým divák vidí veľké písmeno výšky `body` na televízore
/// s uhlopriečkou `palce` (16 : 9, `riadky` obrazových riadkov) zo vzdialenosti `metre`.
pub fn uhol_znaku(body: f32, riadky: f32, palce: f32, metre: f32) -> f32 {
    uhol_znaku_vyska(body, riadky, vyska_obrazu_16_9(palce), metre)
}

/// Uhol (oblúkové minúty) veľkého písmena výšky `body` na obrazovke s výškou obrazu `vyska_obrazu_m` a `riadky`
/// obrazovými riadkami zo vzdialenosti `metre`.
pub fn uhol_znaku_vyska(body: f32, riadky: f32, vyska_obrazu_m: f32, metre: f32) -> f32 {
    let vyska_m = body / riadky * vyska_obrazu_m;
    2.0 * (vyska_m / (2.0 * metre)).atan().to_degrees() * 60.0
}

/// Výška obrazu (m) televízora 16 : 9 s uhlopriečkou `palce`.
pub fn vyska_obrazu_16_9(palce: f32) -> f32 {
    palce * 0.0254 * 9.0 / (16.0f32 * 16.0 + 9.0 * 9.0).sqrt()
}

/// Voľba **„veľkosť písma“** v Nastaveniach obrazovky TV krabičky – vyjadruje vzdialenosť diváka; rýchle
/// prispôsobenie bez znalosti čísel (vlastník 28. 11. 2026: „aby sa to dalo rýchlo prispôsobiť rôznym veľkostiam“).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VelkostPisma {
    Mensie,
    Bezne,
    Vacsie,
    Najvacsie,
}

impl VelkostPisma {
    pub const VSETKY: [VelkostPisma; 4] =
        [VelkostPisma::Mensie, VelkostPisma::Bezne, VelkostPisma::Vacsie, VelkostPisma::Najvacsie];

    /// Vzdialenosť diváka (m), ktorej voľba zodpovedá.
    pub fn vzdialenost_m(self) -> f32 {
        match self {
            VelkostPisma::Mensie => 2.0,
            VelkostPisma::Bezne => 3.0,
            VelkostPisma::Vacsie => 4.0,
            VelkostPisma::Najvacsie => 5.0,
        }
    }

    /// Text voľby v Nastaveniach.
    pub fn text(self) -> &'static str {
        match self {
            VelkostPisma::Mensie => "menšie",
            VelkostPisma::Bezne => "bežné",
            VelkostPisma::Vacsie => "väčšie",
            VelkostPisma::Najvacsie => "najväčšie",
        }
    }
}

/// Fyzický rozmer obrazu a vzdialenosť diváka – z nich sa počíta stupnica písma obrazovky TV krabičky.
/// Rozmer dodá správca systému (KLÍČ) z EDID; vzdialenosť voľba „veľkosť písma“.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeraniaObrazovky {
    /// šírka a výška obrazu v cm (EDID, základný blok, bajty 21 a 22); `None` = neznáme
    pub sirka_cm: Option<u16>,
    pub vyska_cm: Option<u16>,
    pub vzdialenost_m: f32,
}

impl MeraniaObrazovky {
    /// Z bajtov 21 a 22 základného bloku EDID (VESA E-EDID 1.4): oba nenulové = rozmer v cm; oba nulové = neurčený
    /// (projektor); **len jeden nulový = druhý je pomer strán, nie rozmer** → tiež neznáme.
    pub fn z_edid(bajt_21: u8, bajt_22: u8, velkost: VelkostPisma) -> MeraniaObrazovky {
        let znamy = bajt_21 != 0 && bajt_22 != 0;
        MeraniaObrazovky {
            sirka_cm: znamy.then_some(bajt_21 as u16),
            vyska_cm: znamy.then_some(bajt_22 as u16),
            vzdialenost_m: velkost.vzdialenost_m(),
        }
    }

    /// **H170** (02, 9. 12.: „EDID 79 × 0 cm“): stupnica z celého základného bloku EDID. Bajty 21 a 22 ako
    /// [`Self::z_edid`]; keď rozmer nedajú (E-EDID 1.4, odd. 3.6.2: bajt 21 = 79 a bajt 22 = 0 je **pomer strán
    /// na šírku** (79 + 99) / 100 = 1,78 = 16 : 9, nie rozmer), rozmer obrazu z **prvého podrobného časovača**
    /// (DTD, bajty 54–71: bajty 12–14 = šírka a výška obrazu v mm, 12 bitov) – len keď je hodnoverný (oba aspoň
    /// 10 cm, pomer strán 1 : 1 až 4 : 1 a pri známom pomere z bajtu 21 s ním zhodný na ± 0,1). Inak neznámy
    /// (referenčný 50″).
    ///
    /// **D3 kontroly H179:** najprv hlavička a kontrolný súčet základného bloku ([`platny_edid`] – ako
    /// `samomeranie::rozloz_edid` KLÍČa); neplatný blok (napr. samé 0xFF pri zlom čítaní DDC) = neznámy rozmer.
    pub fn z_edid_bloku(edid: &[u8], velkost: VelkostPisma) -> MeraniaObrazovky {
        if !platny_edid(edid) {
            return Self::z_edid(0, 0, velkost);
        }
        let m = Self::z_edid(edid[21], edid[22], velkost);
        if m.vyska_cm.is_some() {
            return m;
        }
        match rozmer_z_dtd(edid, pomer_stran_bloku(edid)) {
            Some((w, h)) => MeraniaObrazovky { sirka_cm: Some(w), vyska_cm: Some(h), ..m },
            None => m,
        }
    }

    /// Výška obrazu v m; pri neznámom rozmere referenčný televízor 50″ 16 : 9.
    pub fn vyska_obrazu_m(&self) -> f32 {
        match self.vyska_cm {
            Some(v) if v > 0 => v as f32 / 100.0,
            _ => vyska_obrazu_16_9(TV_UHLOPRIECKA_PALCE),
        }
    }
}

/// **H170:** pomer strán (šírka / výška) z bajtov 21 a 22 základného bloku EDID 1.4 (odd. 3.6.2): bajt 22 = 0
/// a bajt 21 ≠ 0 → na šírku (bajt 21 + 99) / 100 (79 → 1,78 = 16 : 9); bajt 21 = 0 a bajt 22 ≠ 0 → na výšku
/// 100 / (bajt 22 + 99); inak (rozmer v cm alebo neurčený) `None`.
pub fn pomer_stran_edid(bajt_21: u8, bajt_22: u8) -> Option<f32> {
    match (bajt_21, bajt_22) {
        (0, 0) => None,
        (a, 0) => Some((a as f32 + 99.0) / 100.0),
        (0, b) => Some(100.0 / (b as f32 + 99.0)),
        _ => None,
    }
}

/// **H170 (D3 kontroly H179):** základný blok EDID je platný – aspoň 128 bajtov, hlavička 00 FF FF FF FF FF FF 00
/// a súčet prvých 128 bajtov deliteľný 256 (VESA E-EDID, odd. 3.3 a 3.11).
pub fn platny_edid(edid: &[u8]) -> bool {
    edid.len() >= 128
        && edid[..8] == [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]
        && edid[..128].iter().fold(0u8, |a, &b| a.wrapping_add(b)) == 0
}

/// **H170 (D3):** pomer strán z bajtov 21 a 22 platného bloku, len pri EDID 1.4 a novšom (bajt 18 = 1, bajt 19 ≥ 4) –
/// EDID 1.3 pomer strán takto nezapisuje (jeden nulový bajt tam nie je pomer).
pub fn pomer_stran_bloku(edid: &[u8]) -> Option<f32> {
    if !platny_edid(edid) || edid[18] != 1 || edid[19] < 4 {
        return None;
    }
    pomer_stran_edid(edid[21], edid[22])
}

/// **H170:** rozmer obrazu (šírka, výška v cm) z prvého podrobného časovača (DTD) základného bloku EDID – bajty
/// 54 + 12, 13 (dolných 8 bitov šírky a výšky v mm) a 54 + 14 (horné 4 bity: šírka vľavo, výška vpravo); len
/// hodnoverný (oba aspoň 100 mm, šírka najviac 3 m – asi 130″, pomer 1,2 až 2,5 – d4 kontroly H179; pri známom
/// pomere `pomer` zhodný na ± 0,1), inak `None`.
pub fn rozmer_z_dtd(edid: &[u8], pomer: Option<f32>) -> Option<(u16, u16)> {
    let d = edid.get(54..72)?;
    // podrobný časovač má nenulovú frekvenciu bodov (bajty 0–1); inak je to popisovač (meno, sériové číslo …)
    if d[0] == 0 && d[1] == 0 {
        return None;
    }
    let w = d[12] as u16 | ((d[14] as u16 >> 4) << 8);
    let h = d[13] as u16 | ((d[14] as u16 & 0x0F) << 8);
    if w < 100 || h < 100 || w > 3000 {
        return None;
    }
    let p = w as f32 / h as f32;
    if !(1.2..=2.5).contains(&p) || pomer.is_some_and(|q| (p - q).abs() > 0.1) {
        return None;
    }
    Some(((w + 5) / 10, (h + 5) / 10))
}

/// Stupnica obrazovky TV krabičky pre konkrétny televízor a vzdialenosť: každý rez má **rovnaký uhol znaku ako pri
/// referenčnom 50″ z 3 m** (popis 17,2′, text 21,1′) – pri menšom televízore z menšej vzdialenosti
/// ([`TV_VPLYV_MENSIEHO`], H116) –, veľkosti na celé 2 body. `mierka` násobí aj rozmery rozloženia
/// (dlaždice, okraje medzi prvkami) – rozloženie sa prispôsobí (menej dlaždíc v rade). Bezpečná plocha ostáva.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StupnicaTv {
    pub mierka: f32,
    pub popis: Rez,
    pub text: Rez,
    pub nadpis: Rez,
    pub titul: Rez,
    /// H130: šírka plochy obrazoviek v bodoch ([`sirka_plochy`]; 16 : 9 = 1920) – obrazovky s ľavým menu
    /// a mriežkou (knižnica a domov S3, Moje zoznamy, Živá TV, VOD, Doplnky) sa rozložia do celej šírky.
    pub sirka_plochy: f32,
}

impl StupnicaTv {
    /// Dolná hranica – veľký televízor zblízka. Do H130 3/4 (prázdna plocha by pôsobila stratene): 65″ až 85″
    /// mali rovnaké rozloženie. **H130** (vlastník 8. 12.: „väčšia obrazovka = viac ikon, filmov – dynamický
    /// systém“): 0,55 – mierka sleduje výšku obrazu až po ~80″ pri bežnom písme (65″ 0,67, 75″ 0,59, 85″ 0,55),
    /// uhol znaku ostáva ako pri referencii; názov pod plagátom sa pod mierkou [`TV_MIERKA_PLNEHO_NAZVU`] zmenšuje
    /// s ňou ([`StupnicaTv::nazov_karty`]) – stĺpec (aspoň vzorový názov) je užší a stĺpcov viac.
    pub const NAJMENSIA_MIERKA: f32 = 0.55;
    /// Horná hranica: obrazovky TV sú navrhnuté a skúšané do mierky 1,67 (text 54 bodov) – pri malom televízore
    /// zďaleka je písmo menšie, než by chcel uhol znaku (rozhodnutie A #22 7445167353; pri mierke 2,08 zlyhalo
    /// 13 obrazoviek – text mimo bezpečnej plochy, prekrytie).
    pub const NAJVACSIA_MIERKA: f32 = 1.67;

    /// Referenčná stupnica (50″, 3 m) – rezy `TV_*`, rozloženie × [`TV_MIERKA_ROZLOZENIA`].
    pub const REFERENCNA: StupnicaTv = StupnicaTv {
        mierka: TV_MIERKA_ROZLOZENIA,
        popis: TV_POPIS,
        text: TV_TEXT,
        nadpis: TV_NADPIS,
        titul: TV_TITUL,
        sirka_plochy: TV_PLOCHA_16_9.0,
    };

    /// Stupnica pre obrazovku `m` s `riadky` obrazovými riadkami (návrh sa kreslí v 1080 bodoch; 4K = mierka 2
    /// kresliča, nie stupnice).
    pub fn pre(m: &MeraniaObrazovky) -> StupnicaTv {
        let s = (m.vzdialenost_m / TV_VZDIALENOST_M
            * Self::pomer_rozmeru(m.vyska_obrazu_m())
            * TV_MIERKA_ROZLOZENIA)
            .clamp(Self::NAJMENSIA_MIERKA, Self::NAJVACSIA_MIERKA);
        let p = s / TV_MIERKA_ROZLOZENIA;
        StupnicaTv {
            mierka: s,
            popis: Self::rez_v(TV_POPIS, p),
            text: Self::rez_v(TV_TEXT, p),
            nadpis: Self::rez_v(TV_NADPIS, p),
            titul: Self::rez_v(TV_TITUL, p),
            sirka_plochy: TV_PLOCHA_16_9.0,
        }
    }

    /// H130: tá istá stupnica pre plochu širokú `sirka` bodov ([`sirka_plochy`] od správcu systému podľa
    /// rozhrania) – písmo a rozmery sa nemenia, len šírka plochy (viac stĺpcov).
    pub fn na_plochu(self, sirka: f32) -> StupnicaTv {
        StupnicaTv { sirka_plochy: sirka.max(TV_PLOCHA_16_9.0), ..self }
    }

    /// H130: vodorovný okraj bezpečnej plochy akcie (3,5 % šírky plochy – 1920: [`TV_AKCIA_X`] 68, 2560: 92).
    pub fn akcia_x(&self) -> f32 {
        okraj_akcie(self.sirka_plochy, TV_PLOCHA_16_9.1).0
    }

    /// H116: pomer výšky obrazu referenčného televízora k výške obrazu `vyska_m` – pri menšom televízore s vplyvom
    /// [`TV_VPLYV_MENSIEHO`], pri väčšom plný.
    pub fn pomer_rozmeru(vyska_m: f32) -> f32 {
        let q = vyska_obrazu_16_9(TV_UHLOPRIECKA_PALCE) / vyska_m;
        if q > 1.0 && TV_VPLYV_MENSIEHO != 1.0 { q.powf(TV_VPLYV_MENSIEHO) } else { q }
    }

    /// Rez `r` (platí pri referencii, mierka rozloženia 0,875) v pomere `p` k referencii – písmo rastie s mierkou
    /// rovnako ako rozloženie; veľkosť na celé 2 body.
    fn rez_v(r: Rez, p: f32) -> Rez {
        Rez { meno: r.meno, velkost: (r.velkost * p / 2.0).round() * 2.0, hrubka: r.hrubka * p }
    }

    /// H116: rez názvu pod plagátom ([`TV_NAZOV_KARTY`]) – rastie s mierkou, pod referenciu nie (16 bodov);
    /// H130: pod mierkou [`TV_MIERKA_PLNEHO_NAZVU`] (televízor nad ~60″) sa zmenšuje s mierkou.
    pub fn nazov_karty(&self) -> Rez {
        self.rez_karty(TV_NAZOV_KARTY)
    }

    /// H116: rez roku (sezóny, dielu) pod názvom karty ([`TV_ROK_KARTY`]).
    pub fn rok_karty(&self) -> Rez {
        self.rez_karty(TV_ROK_KARTY)
    }

    /// H116: rez riadkov stĺpca kategórií ([`TV_KATEGORIA`]) – rastie s mierkou, pod referenciu nie.
    pub fn kategoria(&self) -> Rez {
        self.rez_karty(TV_KATEGORIA)
    }

    /// H116 a H130: rez `zaklad` (veľkosť pri referencii) v tejto stupnici – nad referenciou rastie s mierkou, medzi
    /// [`TV_MIERKA_PLNEHO_NAZVU`] a referenciou ostáva `zaklad`, pod ňou sa zmenšuje s mierkou (na celé 2 body).
    fn rez_karty(&self, zaklad: Rez) -> Rez {
        let r = Self::rez_v(zaklad, self.mierka / TV_MIERKA_ROZLOZENIA);
        if r.velkost >= zaklad.velkost {
            return r;
        }
        let mensi = Self::rez_v(zaklad, (self.mierka / TV_MIERKA_PLNEHO_NAZVU).min(1.0));
        if mensi.velkost < zaklad.velkost { mensi } else { zaklad }
    }

    /// **H170** (vlastník 9. 12. na 02, bod 38: „Nastavenia systému – písmo o 1/3 menšie, všetko príliš veľké,
    /// čo najviac nastavení na obrazovke“): **hustá stupnica** obrazovky so zoznamom nastavení – vlastná, nie
    /// globálna veľkosť písma (voľba „veľkosť písma“ ju mení rovnako ako ostatné obrazovky). Rozloženie × 2/3, rezy
    /// × 2/3 s pravidlami rezu karty ([`Self::nazov_karty`], [`Self::kategoria`]): nad referenciou rastú
    /// s mierkou, pod referenciu sa nezmenšujú (televízor nad ~60″ – pod [`TV_MIERKA_PLNEHO_NAZVU`] áno) – popis
    /// = názov karty (16 bodov pri referencii), text = kategória (18), nadpis 26, titul 38. Najmenší rez ostáva
    /// rok pod plagátom ([`TV_ROK_KARTY`]).
    pub fn husta(&self) -> StupnicaTv {
        let tretina = |r: Rez| Rez {
            meno: r.meno,
            velkost: (r.velkost * 2.0 / 3.0 / 2.0).round() * 2.0,
            hrubka: r.hrubka * 2.0 / 3.0,
        };
        StupnicaTv {
            mierka: self.mierka * 2.0 / 3.0,
            popis: self.nazov_karty(),
            text: self.kategoria(),
            nadpis: self.rez_karty(tretina(TV_NADPIS)),
            titul: self.rez_karty(tretina(TV_TITUL)),
            sirka_plochy: self.sirka_plochy,
        }
    }

    /// H116: rez textov ľavého menu – text stupnice tučne (vlastník 8. 12.).
    pub fn menu(&self) -> Rez {
        Rez { hrubka: self.text.hrubka * TUCNE_MENU, ..self.text }
    }

    /// Rozmer rozloženia (body pri referencii) v tejto stupnici, zaokrúhlený na mriežku 4 bodov.
    pub fn rozmer(&self, body: f32) -> f32 {
        (body * self.mierka / MRIEZKA).round() * MRIEZKA
    }
}

/// Je hodnota na mriežke 4 bodov?
pub fn na_mriezke(x: f32) -> bool {
    (x / MRIEZKA - (x / MRIEZKA).round()).abs() < 1e-4
}

/// Domovská obrazovka TV (Domov), návrh 2 – mozaika dlaždíc (Mozaika): panely Aplikácie, Dnes, Počasie, Pokračovať,
/// Zdroje, Systém ako (x, y, šírka, výška) v bodoch 1920 × 1080 pri bežnej veľkosti písma. Jeden zdroj pre návrh
/// (`examples/navrh/domov.rs`) aj program obrazovky (balík `tv`).
pub fn panely_mozaiky() -> [(f32, f32, f32, f32); 6] {
    let (xl, xp, yh, yd) = (TV_OKRAJ_X, 1920.0 - TV_OKRAJ_X, TV_OKRAJ_Y, 1080.0 - TV_OKRAJ_Y);
    let g = 24.0;
    let pravy_w = 640.0;
    let lavy_w = xp - xl - g - pravy_w;
    let px = xl + lavy_w + g;
    let (ah, dh) = (528.0, 248.0);
    let ky = yh + ah + g;
    let kh = yd - ky;
    let zh = (kh - g) / 2.0;
    [
        (xl, yh, lavy_w, ah),
        (px, yh, pravy_w, dh),
        (px, yh + dh + g, pravy_w, ah - dh - g),
        (xl, ky, lavy_w, kh),
        (px, ky, pravy_w, zh),
        (px, ky + zh + g, pravy_w, zh),
    ]
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozmery_su_na_mriezke() {
        for x in ROZOSTUPY.iter().chain(&[
            R,
            R_VELKE,
            LISTA,
            TLACIDLO,
            TLACIDLO_MALE,
            POLE,
            STITOK,
            PANEL,
            STOPA,
            UCHOP,
            IKONA,
        ]) {
            assert!(na_mriezke(*x), "{x} nie je na mriežke 4 bodov");
        }
    }

    #[test]
    fn tv_pismo_je_citatelne_z_gauca() {
        let uhol = |r: Rez| uhol_znaku(r.velkost, TV_RIADKY, TV_UHLOPRIECKA_PALCE, TV_VZDIALENOST_M);
        assert!(uhol(TV_POPIS) >= UHOL_NAJMENEJ, "TV popis {:.1}′", uhol(TV_POPIS));
        for r in [TV_TEXT, TV_NADPIS, TV_TITUL] {
            assert!(uhol(r) >= UHOL_ODPORUCANY, "{} {:.1}′", r.meno, uhol(r));
        }
    }

    #[test]
    fn uhol_znaku_sedi_s_vypoctom_na_papieri() {
        // 43″ 16 : 9 → výška obrazu 0,5355 m; 36 bodov z 1080 = 17,85 mm; z 3 m ≈ 20,5′
        let u = uhol_znaku(36.0, 1080.0, 43.0, 3.0);
        assert!((u - 20.45).abs() < 0.1, "{u}");
        // 50″ → 0,6227 m; 32 bodov = 18,45 mm → 21,1′
        let u = uhol_znaku(32.0, 1080.0, 50.0, 3.0);
        assert!((u - 21.14).abs() < 0.1, "{u}");
    }

    #[test]
    fn tv_obsah_je_v_bezpecnej_ploche() {
        const { assert!(TV_OKRAJ_X >= 0.05 * 1920.0 && TV_OKRAJ_Y >= 0.05 * 1080.0) };
        assert!(na_mriezke(TV_OKRAJ_X) && na_mriezke(TV_OKRAJ_Y) && na_mriezke(TV_TLACIDLO));
    }

    #[test]
    fn stupnica_tv_je_citatelna_na_kazdom_televizore() {
        // 32″–85″ a vzdialenosť 1,5–5 m: rozmer v cm tak, ako ho zapíše EDID (celé cm)
        for palce in [32.0f32, 40.0, 43.0, 50.0, 55.0, 65.0, 75.0, 85.0] {
            for d in [1.5f32, 2.0, 3.0, 4.0, 5.0] {
                let v = vyska_obrazu_16_9(palce);
                let m = MeraniaObrazovky {
                    sirka_cm: Some((v * 16.0 / 9.0 * 100.0).round() as u16),
                    vyska_cm: Some((v * 100.0).round() as u16),
                    vzdialenost_m: d,
                };
                let st = StupnicaTv::pre(&m);
                // H116: pri menšom televízore ako referencia sedí divák bližšie (vzdialenosť × (h / h_ref)^(1 − vplyv))
                let h_ref = vyska_obrazu_16_9(TV_UHLOPRIECKA_PALCE);
                let d_div = d * (m.vyska_obrazu_m() / h_ref).min(1.0).powf(1.0 - TV_VPLYV_MENSIEHO);
                let u = |r: Rez| uhol_znaku_vyska(r.velkost, TV_RIADKY, m.vyska_obrazu_m(), d_div);
                // pri hornej hranici mierky (malý televízor zďaleka) je písmo vedome menšie
                if st.mierka < StupnicaTv::NAJVACSIA_MIERKA {
                    assert!(u(st.popis) >= UHOL_NAJMENEJ, "{palce}″ {d} m: popis {:.1}′", u(st.popis));
                    for r in [st.text, st.nadpis, st.titul] {
                        assert!(u(r) >= UHOL_ODPORUCANY, "{palce}″ {d} m: {} {:.1}′", r.meno, u(r));
                    }
                }
                assert!(st.mierka <= 1.67 && st.text.velkost <= 54.0, "{palce}″ {d} m: {st:?}");
                assert!(st.popis.velkost < st.text.velkost && st.text.velkost < st.nadpis.velkost);
                assert!(na_mriezke(st.rozmer(TV_TLACIDLO)));
            }
        }
    }

    #[test]
    fn stupnica_tv_referencia_a_edid() {
        // 50″ z EDID (111 × 62 cm) a z 3 m = referenčné rezy (menšie UI 5. 12.: 24 · 28 · 38 · 56)
        let m = MeraniaObrazovky::z_edid(111, 62, VelkostPisma::Bezne);
        let st = StupnicaTv::pre(&m);
        assert_eq!(
            (st.popis.velkost, st.text.velkost, st.nadpis.velkost, st.titul.velkost),
            (24.0, 28.0, 38.0, 56.0)
        );
        assert!((st.mierka - TV_MIERKA_ROZLOZENIA).abs() < 0.01, "{st:?}");
        // EDID 1.4: jeden nulový bajt = pomer strán, nie rozmer → neznáme → 50″ (aj „79 × 0 cm“ z denníka KLÍČA)
        let pomer = MeraniaObrazovky::z_edid(0, 79, VelkostPisma::Bezne);
        assert_eq!((pomer.sirka_cm, pomer.vyska_cm), (None, None));
        assert_eq!(MeraniaObrazovky::z_edid(79, 0, VelkostPisma::Bezne), pomer);
        assert_eq!(
            StupnicaTv::pre(&pomer),
            StupnicaTv::pre(&MeraniaObrazovky::z_edid(0, 0, VelkostPisma::Bezne))
        );
        // väčšie písmo = väčšia stupnica; televízor pri 05 (95 × 54 cm, ≈ 43″): H116 – polovičný vplyv menšieho
        // televízora (Bežné 0,94 namiesto 1,01; Najväčšie 1,57 namiesto hornej hranice 1,67)
        let v = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::Najvacsie));
        assert!(v.text.velkost > st.text.velkost && v.mierka > 1.4);
        let n = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Najvacsie));
        assert!((n.mierka - 1.566).abs() < 0.01, "{n:?}");
        let b = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
        assert!((b.mierka - 0.94).abs() < 0.01, "{b:?}");
        assert_eq!((b.text.velkost, b.popis.velkost), (30.0, 26.0));
        // väčší televízor ako referencia: plný vplyv (55″ 0,80 – ako doteraz)
        let v55 = StupnicaTv::pre(&MeraniaObrazovky::z_edid(122, 68, VelkostPisma::Bezne));
        assert!((v55.mierka - 0.801).abs() < 0.01, "{v55:?}");
    }

    /// H170: „EDID 79 × 0 cm“ (02, 9. 12.) = pomer strán 16 : 9 (E-EDID 1.4) – rozmer z prvého podrobného
    /// časovača, keď je hodnoverný; inak referenčný 50″ ako doteraz.
    #[test]
    fn h170_edid_pomer_stran_a_rozmer_z_dtd() {
        assert!((pomer_stran_edid(79, 0).unwrap() - 1.78).abs() < 1e-4);
        assert!((pomer_stran_edid(0, 79).unwrap() - 100.0 / 178.0).abs() < 1e-4);
        assert_eq!((pomer_stran_edid(95, 54), pomer_stran_edid(0, 0)), (None, None));
        // platný základný blok EDID 1.4: hlavička, verzia, bajty 21, 22 a DTD (frekvencia bodov 148,5 MHz, obraz
        // šírka × výška mm), kontrolný súčet
        let sucet = |e: &mut Vec<u8>| {
            e[127] = 0;
            e[127] = 0u8.wrapping_sub(e[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b)));
        };
        let blok = |b21: u8, b22: u8, w_mm: u16, h_mm: u16| {
            let mut e = vec![0u8; 128];
            e[..8].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
            e[18] = 1;
            e[19] = 4;
            e[21] = b21;
            e[22] = b22;
            e[54] = 0x02;
            e[55] = 0x3A;
            e[54 + 12] = (w_mm & 0xFF) as u8;
            e[54 + 13] = (h_mm & 0xFF) as u8;
            e[54 + 14] = (((w_mm >> 8) as u8) << 4) | (h_mm >> 8) as u8;
            sucet(&mut e);
            e
        };
        let vp = VelkostPisma::Bezne;
        let m = MeraniaObrazovky::z_edid_bloku(&blok(79, 0, 950, 540), vp);
        assert_eq!(m, MeraniaObrazovky::z_edid(95, 54, vp));
        assert!((StupnicaTv::pre(&m).mierka - 0.94).abs() < 0.01);
        // rozmer v bajtoch 21 a 22 má prednosť pred DTD
        assert_eq!(
            MeraniaObrazovky::z_edid_bloku(&blok(111, 62, 950, 540), vp),
            MeraniaObrazovky::z_edid(111, 62, vp)
        );
        // DTD s pomerom namiesto rozmeru (16 × 9 mm), s iným pomerom ako bajt 21, popisovač bez časovača, krátky
        // EDID – neznámy rozmer (50″)
        let nezname = MeraniaObrazovky::z_edid(79, 0, vp);
        assert_eq!(MeraniaObrazovky::z_edid_bloku(&blok(79, 0, 16, 9), vp), nezname);
        assert_eq!(MeraniaObrazovky::z_edid_bloku(&blok(79, 0, 950, 950), vp), nezname);
        let mut bez = blok(79, 0, 950, 540);
        bez[54] = 0;
        bez[55] = 0;
        sucet(&mut bez);
        assert_eq!(MeraniaObrazovky::z_edid_bloku(&bez, vp), nezname);
        assert_eq!(MeraniaObrazovky::z_edid_bloku(&[], vp), MeraniaObrazovky::z_edid(0, 0, vp));
        assert_eq!(rozmer_z_dtd(&blok(0, 0, 1210, 680), None), Some((121, 68)));
        // d4: DTD 4000 × 1000 mm (pomer 4) a šírka nad 3 m – nie
        assert_eq!(rozmer_z_dtd(&blok(0, 0, 4000, 1000), None), None);
        assert_eq!(rozmer_z_dtd(&blok(0, 0, 3200, 1800), None), None);
        // D3 kontroly H179: neplatný blok (samé 0xFF pri zlom čítaní DDC, samé 0, zlý súčet) = neznámy rozmer
        // (50″), nie 255 × 255 cm
        let neznamy = MeraniaObrazovky::z_edid(0, 0, vp);
        assert!(!platny_edid(&[0xFF; 128]) && !platny_edid(&[0; 256]));
        assert_eq!(MeraniaObrazovky::z_edid_bloku(&[0xFF; 128], vp), neznamy);
        assert_eq!(MeraniaObrazovky::z_edid_bloku(&[0; 128], vp), neznamy);
        let mut zly = blok(111, 62, 0, 0);
        zly[127] = zly[127].wrapping_add(1);
        assert_eq!(MeraniaObrazovky::z_edid_bloku(&zly, vp), neznamy);
        assert!(platny_edid(&blok(111, 62, 0, 0)));
        // EDID 1.3: jeden nulový bajt nie je pomer strán – rozmer z DTD bez porovnania pomeru
        let mut e13 = blok(79, 0, 950, 540);
        e13[19] = 3;
        sucet(&mut e13);
        assert_eq!(pomer_stran_bloku(&e13), None);
        assert!((pomer_stran_bloku(&blok(79, 0, 950, 540)).unwrap() - 1.78).abs() < 1e-4);
        assert_eq!(MeraniaObrazovky::z_edid_bloku(&e13, vp), MeraniaObrazovky::z_edid(95, 54, vp));
    }

    #[test]
    fn h116_okraj_akcie_nazov_karty_a_tucne() {
        // ITU-R BT.1848-1: 3,5 % – 1920 × 1080 → 68 × 40 bodov (hore na mriežku 4), 21 : 9 širší okraj
        assert_eq!(okraj_akcie(1920.0, 1080.0), (TV_AKCIA_X, TV_AKCIA_Y));
        const { assert!(TV_AKCIA_X >= 0.035 * 1920.0 && TV_AKCIA_Y >= 0.035 * 1080.0 && TV_AKCIA_X < TV_OKRAJ_X) };
        assert_eq!(okraj_akcie(2560.0, 1080.0), (92.0, 40.0));
        // názov karty = TV popis × 2/3, rok o stupeň menší, pod referenciu nie
        assert_eq!(TV_NAZOV_KARTY.velkost, TV_POPIS.velkost * 2.0 / 3.0);
        for palce in [32.0f32, 43.0, 50.0, 55.0, 65.0, 85.0] {
            for vp in VelkostPisma::VSETKY {
                let v = vyska_obrazu_16_9(palce);
                let m = MeraniaObrazovky {
                    sirka_cm: Some((v * 160.0 / 9.0).round() as u16),
                    vyska_cm: Some((v * 100.0).round() as u16),
                    vzdialenost_m: vp.vzdialenost_m(),
                };
                let st = StupnicaTv::pre(&m);
                let (n, r) = (st.nazov_karty(), st.rok_karty());
                assert!(
                    r.velkost < n.velkost && n.velkost < st.popis.velkost,
                    "{palce}″ {vp:?}: {n:?} {r:?}"
                );
                // H130: pod mierkou plného názvu (televízor nad ~60″) menšie
                if st.mierka >= TV_MIERKA_PLNEHO_NAZVU {
                    assert!(n.velkost >= TV_NAZOV_KARTY.velkost && r.velkost >= TV_ROK_KARTY.velkost);
                }
                // stĺpec kategórií IPTV: TV text × 2/3 (pod referenciu nie)
                let kat = st.kategoria();
                let plny = st.mierka >= TV_MIERKA_PLNEHO_NAZVU;
                assert!(
                    kat.velkost < st.text.velkost && (kat.velkost >= TV_KATEGORIA.velkost || !plny),
                    "{palce}″ {vp:?}"
                );
                // pod mierkou plného názvu (H130) v pomere, aký mali pri nej (kategória 18 : text 24, názov 16 :
                // popis 20) – na celé 2 body
                let (pk, pn) = if plny { (2.0 / 3.0, 2.0 / 3.0) } else { (0.75, 0.8) };
                assert!(
                    kat == TV_KATEGORIA || (kat.velkost - st.text.velkost * pk).abs() <= 2.0,
                    "{palce}″ {vp:?}: {kat:?}"
                );
                assert!(
                    n == TV_NAZOV_KARTY || (n.velkost - st.popis.velkost * pn).abs() <= 2.0,
                    "{palce}″ {vp:?}: {n:?} {:?}",
                    st.popis
                );
            }
        }
        let st = StupnicaTv::REFERENCNA;
        assert_eq!((st.nazov_karty(), st.rok_karty()), (TV_NAZOV_KARTY, TV_ROK_KARTY));
        assert!(st.menu().hrubka > st.text.hrubka && st.menu().velkost == st.text.velkost);
    }

    /// H130: dolná hranica mierky 0,55 – 65″, 75″ a 85″ pri bežnom písme majú každý menšiu mierku (väčšia obrazovka
    /// = viac plagátov); názov pod plagátom má na veľkom televízore uhol znaku aspoň ako [`TV_NAZOV_KARTY`] na
    /// referenčnom 50″ z 3 m (10,6′) a nie menší ako 12 bodov; televízory do 55″ bez zmeny (mierka ≥ 0,75).
    #[test]
    fn h130_nazov_karty_na_velkom_televizore() {
        let st = |sw: u8, sh: u8, vp| StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
        let (m65, m75, m85) = (
            st(144, 81, VelkostPisma::Bezne).mierka,
            st(166, 93, VelkostPisma::Bezne).mierka,
            st(188, 106, VelkostPisma::Bezne).mierka,
        );
        assert!(m65 > m75 && m75 > m85 && m85 >= StupnicaTv::NAJMENSIA_MIERKA, "{m65} {m75} {m85}");
        let h_ref = vyska_obrazu_16_9(TV_UHLOPRIECKA_PALCE);
        let referencia = uhol_znaku_vyska(TV_NAZOV_KARTY.velkost, TV_RIADKY, h_ref, TV_VZDIALENOST_M);
        for (sw, sh) in [(144u8, 81u8), (166, 93), (188, 106), (210, 118)] {
            for vp in VelkostPisma::VSETKY {
                let s = st(sw, sh, vp);
                let m = MeraniaObrazovky::z_edid(sw, sh, vp);
                let u =
                    uhol_znaku_vyska(s.nazov_karty().velkost, TV_RIADKY, m.vyska_obrazu_m(), m.vzdialenost_m);
                // zaokrúhlenie na celé 2 body (aj nad referenciou, ako H116) – najviac o 5 % menej
                assert!(u >= referencia * 0.95, "{sw}×{sh} {vp:?}: {u:.1}′ < {referencia:.1}′");
                assert!(s.nazov_karty().velkost >= 12.0 && s.rok_karty().velkost >= 10.0, "{s:?}");
            }
        }
        // do 55″ (mierka ≥ 0,75) rovnako ako H116
        let s55 = st(122, 68, VelkostPisma::Bezne);
        assert_eq!(
            (s55.nazov_karty(), s55.rok_karty(), s55.kategoria()),
            (TV_NAZOV_KARTY, TV_ROK_KARTY, TV_KATEGORIA)
        );
    }

    /// H130: šírka plochy z pomeru strán – 16 : 9 (aj 720p, 4K, 1366 × 768) presne 1920 (rozloženie bez zmeny),
    /// 21 : 9 širšia; stupnica pre 1920 je tá istá (obrazovky dostanú rovnaké vstupy – rovnaký obraz).
    #[test]
    fn h130_sirka_plochy_z_pomeru_stran() {
        for (w, h) in [
            (1920, 1080),
            (1280, 720),
            (3840, 2160),
            (1366, 768),
            (1360, 768),
            (1024, 768),
            (0, 0),
            (1920, 0),
        ] {
            assert_eq!(sirka_plochy(w, h), 1920.0, "{w}×{h}");
        }
        assert_eq!(sirka_plochy(2560, 1080), 2560.0);
        assert_eq!(sirka_plochy(3440, 1440), 2580.0);
        assert_eq!(sirka_plochy(3840, 1600), 2592.0);
        // Úsporná pri 3440 × 1440 a 3840 × 1600: snímka 2580 × 1080 a 2592 × 1080 (mierka 1)
        assert_eq!((sirka_plochy(2580, 1080), sirka_plochy(2592, 1080)), (2580.0, 2592.0));
        let st = StupnicaTv::REFERENCNA;
        assert_eq!(st.akcia_x(), TV_AKCIA_X);
        assert_eq!(st.na_plochu(sirka_plochy(1920, 1080)), st);
        assert_eq!(
            StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne)).sirka_plochy,
            1920.0
        );
        assert_eq!(st.na_plochu(2560.0).akcia_x(), 92.0);
        assert_eq!(st.na_plochu(1500.0).sirka_plochy, 1920.0);
    }

    #[test]
    fn stupnica_rastie() {
        for w in STUPNICA[..8].windows(2) {
            assert!(
                w[1].velkost >= w[0].velkost && (w[1].velkost > w[0].velkost || w[1].hrubka > w[0].hrubka)
            );
        }
    }
}
