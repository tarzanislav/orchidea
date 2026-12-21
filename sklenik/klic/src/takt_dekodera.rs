//! **H260 (A, 13. 12. 2026) – chladný dekodér: takt VDEC_1 podľa filmu** (zapnutie H136).
//!
//! Denník 02 X96 Max Plus 13. 12. [F]: Živá TV (IPTV) 70–72 °C pri CPU 1000 MHz a 1 jadre – teplo je vo video časti
//! čipu. Hlavné jadro púšťa dekodér VDEC_1 (H.264 cez meson-vdec) vždy na 666 MHz, hoci stanica SD (720 × 576 @ 25)
//! potrebuje ~4 % výkonu 4K30. Prehrávač (`klic --prehraj`) preto pred otvorením dekodéra zapíše do parametra jadra
//! `sklenik_takt_vdec1_mhz` (úprava `sklenik-vdec1.patch`, H136) najnižší takt s rezervou 2×
//! ([`crate::spanok_dekodera::takt_vdec1_mhz`]); jadro ho uplatní pri každom spustení VDEC_1 (štart, posun, prebudenie
//! po spánku v pauze). Po filme (stanici) vráti `0` = 666 MHz ako hlavné jadro.
//!
//! **Ochrana** ([`Strazca`]): keď pri nižšom takte jadro prehrávania vynecháva snímky (prišli neskoro –
//! `vynechanych` z `FILM_VYSLEDOK`) dve okná po sebe, prehrávač vráti 666 MHz (H270: dekodér sa počas filmu
//! **nereštartuje** – po reštarte pri zmene taktu 02 X96 Max Plus 14. 12. už nevrátil obraz; takt platí od ďalšieho
//! spustenia VDEC_1: posun, prebudenie z pauzy, ďalší film) a druh obsahu (kodek, rozmer, snímky/s) si zapamätá – v procese
//! (ďalšie stanice) aj na karte (`DOMOV/takt-dekodera`, ako pamäť zlyhaní priechodu H239). Nabudúce ten druh ide
//! hneď na 666 MHz.
//!
//! Riadky denníka (prehrávač, raz za film/stanicu, ochrana len pri zásahu):
//! ```text
//! FILM_CHLAD vdec1_mhz=<250|333|400|500|666> druh=<h264_720x576@25> dovod=vypocet|vela_vykonu|pamat|vypnute|bez_parametra|chyba_zapisu
//! FILM_CHLAD vdec1_mhz=666 dovod=nestiha druh=<…> vynechanych=<n> zobrazenych=<n> okno_s=<s> pamat=karta|proces
//! FILM_CHLAD vdec1_mhz=666 dovod=nestiha druh=<…> … pamat=nie dovod_pamate=fps_nezhoda   (H323)
//! FILM_CHLAD vpu_mhz=666 pred=<333|500> dovod=film
//! ```
//!
//! **H323 (posudok H320, opatrenie 1):** 14. a 17. 12. ochrana na 02 zasiahla pri filme 25 snímok/s, ktorý kontajner
//! hlási ako 24 – vynechávanie bolo od obnovy 24 Hz, nie od taktu. Teraz (a) prehrávač volí režim a druh podľa časov
//! prvých paketov (`crate::fps_paketov`), (b) pri `FILM_FPS zhoda=nie` ochrana do pamäte nezapisuje a (c) KLÍČ pri
//! štarte raz zmaže staré záznamy [`FALOSNY_DRUH`] bez značky [`ZNACKA_H323`] ([`zmaz_falosne`]).

use std::time::{Duration, Instant};

/// **H347 (vlastník 21. 12.: „brzdiť s tým brzdením“; H345 [F]: ochrana hlási 666 MHz, dekodér však ostane na
/// 401 MHz):** takt VDEC_1 podľa filmu je **vypnutý** na všetkých krabičkách – dekodér vždy na plnom takte 666 MHz
/// ako hlavné jadro (parameter `0`). Jediné miesto na návrat (`true`); potom ešte platí novinka `takt_dekodera`
/// a obraz u používateľa (`rezim=pouzivatel`) ostáva vždy na plnom takte.
pub const PODLA_FILMU: bool = false;

/// Parameter jadra (úprava `sklenik-vdec1.patch`, H136): želaný takt VDEC_1 v MHz, `0` = 666 MHz.
pub const PARAMETER: &str = "/sys/module/meson_vdec/parameters/sklenik_takt_vdec1_mhz";
/// Súbor v pamäti RAM: KLÍČ ho vytvorí, keď je novinka `takt_dekodera` v SKLENIK.TXT vypnutá.
pub const VYPNUTE: &str = "/run/sklenik/takt-dekodera-vypnuty";
/// Slot pamäte zlyhaní v priečinku `DOMOV/` na karte (`s3::zapis_slot`).
pub const SLOT: &str = "takt-dekodera";
/// Najviac zapamätaných druhov obsahu – staršie vypadnú.
pub const NAJVIAC_DRUHOV: usize = 32;
/// Takt hlavného jadra (MHz) – do denníka pri `0`.
pub const PLNY_MHZ: u32 = 666;
/// Snímky/s, keď ich prúd nehlási (fMP4 z HLS, „fps=?“) – najhorší bežný prípad, radšej vyšší takt [H].
pub const FPS_NEZNAMA: f64 = 60.0;

/// Ochrana: prvé sekundy po štarte (rozbeh, sivé snímky, plnenie fronty) sa nehodnotia.
pub const ROZBEH: Duration = Duration::from_secs(5);
/// Ochrana: dĺžka okna merania.
pub const OKNO: Duration = Duration::from_secs(10);
/// Ochrana: toľko zlých okien po sebe = dekodér nestíha (krátky výpadok siete jedno okno nepokazí dvakrát).
pub const ZLYCH_OKIEN: u32 = 2;
/// Ochrana: zlé okno = aspoň toľko vynechaných…
pub const VYNECHANYCH_NAJMENEJ: u64 = 3;
/// …a vynechané sú viac ako 1/`PODIEL` všetkých snímok okna (2 %).
pub const PODIEL: u64 = 50;

/// Druh obsahu – kľúč pamäte zlyhaní a pole `druh=` v denníku: `h264_720x576@25` (snímky/s zaokrúhlené,
/// neznáme `?`).
pub fn druh(kodek: &str, sirka: u32, vyska: u32, fps: Option<f64>) -> String {
    let f = fps.filter(|f| f.is_finite() && *f > 0.0).map_or("?".into(), |f| format!("{:.0}", f.round()));
    format!("{}_{sirka}x{vyska}@{f}", kodek.to_ascii_lowercase())
}

/// Takt VDEC_1 (MHz) pre video – `0` = 666 MHz (bez zmeny). Neznáma frekvencia ráta s [`FPS_NEZNAMA`].
pub fn takt_pre(sirka: u32, vyska: u32, fps: Option<f64>) -> u32 {
    let fps = fps.filter(|f| f.is_finite() && *f > 0.0).unwrap_or(FPS_NEZNAMA);
    crate::spanok_dekodera::takt_vdec1_mhz(sirka, vyska, Some(fps))
}

/// Rozhodnutie pred otvorením dekodéra: (MHz pre parameter, dôvod do denníka). `zapnute` – novinka
/// `takt_dekodera`; `parameter` – jadro má úpravu H136; `zlyhalo` – druh je v pamäti zlyhaní.
pub fn rozhodni(
    zapnute: bool,
    parameter: bool,
    zlyhalo: bool,
    sirka: u32,
    vyska: u32,
    fps: Option<f64>,
) -> (u32, &'static str) {
    if !zapnute {
        return (0, "vypnute");
    }
    if !parameter {
        return (0, "bez_parametra");
    }
    if zlyhalo {
        return (0, "pamat");
    }
    match takt_pre(sirka, vyska, fps) {
        0 => (0, "vela_vykonu"),
        t => (t, "vypocet"),
    }
}

/// Riadok denníka s rozhodnutím (`0` sa píše ako 666 – skutočný takt hlavného jadra).
pub fn riadok(mhz: u32, druh: &str, dovod: &str) -> String {
    format!("FILM_CHLAD vdec1_mhz={} druh={druh} dovod={dovod}", if mhz == 0 { PLNY_MHZ } else { mhz })
}

/// Riadok denníka – ochrana vrátila 666 MHz.
pub fn riadok_nestiha(druh: &str, z: &Nestiha, pamat: &str) -> String {
    format!(
        "FILM_CHLAD vdec1_mhz={PLNY_MHZ} dovod=nestiha druh={druh} vynechanych={} zobrazenych={} okno_s={} pamat={pamat}",
        z.vynechanych,
        z.zobrazenych,
        z.okno.as_secs()
    )
}

/// Je druh v pamäti zlyhaní (riadky `<druh> <MHz>`)?
pub fn zlyhalo_z_textu(t: &str, druh: &str) -> bool {
    t.lines().any(|r| r.split_whitespace().next() == Some(druh))
}

/// **H271:** zlyhal druh pri takte aspoň `mhz`? Zlyhanie pri nižšom takte (H260 s rezervou 2× – napr. 1080p24 pri
/// 250 MHz 14. 12.) nový vyšší takt (H270: 400 MHz) neblokuje; riadok bez čísla = zlyhanie pri akomkoľvek takte.
pub fn zlyhalo_pri_takte(t: &str, druh: &str, mhz: u32) -> bool {
    t.lines().any(|r| {
        let mut c = r.split_whitespace();
        c.next() == Some(druh) && c.next().and_then(|m| m.parse::<u32>().ok()).is_none_or(|m| m >= mhz)
    })
}

/// **H323:** značka (tretie pole riadku) záznamu, ktorý zapísala ochrana s kontrolou snímkovej frekvencie
/// (`FILM_FPS zhoda` nebola `nie`). Starší záznam bez značky mohol byť falošný poplach (film 25 snímok/s na 24 Hz).
pub const ZNACKA_H323: &str = "h323";

/// **H323:** druh obsahu falošných poplachov 14. 12. (250 MHz) a 17. 12. (400 MHz) na 02 – film B (25 snímok/s,
/// kontajner 24): `vynechanych=10 zobrazenych=240` za 10 s je presne 25 snímok/s na obnove 24 Hz, nie pomalý dekodér.
pub const FALOSNY_DRUH: &str = "h264_1920x1080@24";

/// Text pamäte s novým zlyhaním druhu pri takte `mhz` (`None` = už tam je); najviac [`NAJVIAC_DRUHOV`] riadkov –
/// najstaršie vypadnú. H323: riadok má značku [`ZNACKA_H323`] (čítanie berie len prvé dve polia).
pub fn text_so_zlyhanim(t: &str, druh: &str, mhz: u32) -> Option<String> {
    if zlyhalo_z_textu(t, druh) {
        return None;
    }
    let novy = format!("{druh} {mhz} {ZNACKA_H323}");
    let mut riadky: Vec<&str> = t.lines().map(str::trim).filter(|r| !r.is_empty()).collect();
    riadky.push(&novy);
    let od = riadky.len().saturating_sub(NAJVIAC_DRUHOV);
    Some(riadky[od..].iter().map(|r| format!("{r}\n")).collect())
}

/// Pamäť zlyhaní z karty (nič zapamätané alebo karta nejde = prázdny text).
pub fn citaj_pamat<M: crate::s3::MiestoS3>(m: &M) -> std::io::Result<String> {
    let o = m.otvor()?;
    Ok(crate::s3::citaj_slot(o.priecinok(), SLOT)?
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default())
}

/// Zapamätá zlyhanie druhu na karte (`Ok(false)` = už bolo zapamätané).
pub fn zapamataj<M: crate::s3::MiestoS3>(m: &M, druh: &str, mhz: u32) -> std::io::Result<bool> {
    let o = m.otvor()?;
    let t = crate::s3::citaj_slot(o.priecinok(), SLOT)?
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    match text_so_zlyhanim(&t, druh, mhz) {
        Some(n) => crate::s3::zapis_slot(o.priecinok(), SLOT, n.as_bytes()).map(|_| true),
        None => Ok(false),
    }
}

/// **H323 (opatrenie 1c):** text pamäte bez falošných záznamov – riadky druhu [`FALOSNY_DRUH`] **bez** značky
/// [`ZNACKA_H323`] (zapísané pred opravou frekvencie). Vráti (nový text, zmazané riadky); `None` = nie je čo mazať.
/// Záznam s novou značkou ostáva – mazanie je teda jednorazové aj bez ďalšej značky na karte.
pub fn text_bez_falosnych(t: &str) -> Option<(String, Vec<String>)> {
    let falosny = |r: &str| {
        let mut c = r.split_whitespace();
        c.next() == Some(FALOSNY_DRUH) && c.nth(1).is_none()
    };
    let zmazane: Vec<String> = t.lines().map(str::trim).filter(|r| falosny(r)).map(String::from).collect();
    if zmazane.is_empty() {
        return None;
    }
    let novy =
        t.lines().map(str::trim).filter(|r| !r.is_empty() && !falosny(r)).map(|r| format!("{r}\n")).collect();
    Some((novy, zmazane))
}

/// **H323:** jednorazovo zmaže falošné záznamy z pamäte zlyhaní na karte (`DOMOV/takt-dekodera`); vráti zmazané
/// riadky (prázdne = nebolo čo mazať, karta sa nezapisuje).
pub fn zmaz_falosne<M: crate::s3::MiestoS3>(m: &M) -> std::io::Result<Vec<String>> {
    let o = m.otvor()?;
    let t = crate::s3::citaj_slot(o.priecinok(), SLOT)?
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let Some((novy, zmazane)) = text_bez_falosnych(&t) else { return Ok(Vec::new()) };
    if novy.is_empty() {
        crate::s3::zmaz_slot(o.priecinok(), SLOT)?;
    } else {
        crate::s3::zapis_slot(o.priecinok(), SLOT, novy.as_bytes())?;
    }
    Ok(zmazane)
}

/// Ochrana zasiahla – čísla posledného okna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nestiha {
    pub vynechanych: u64,
    pub zobrazenych: u64,
    pub okno: Duration,
}

/// Začiatok okna: čas a počty (zobrazené, vynechané, posuny).
#[derive(Debug, Clone, Copy)]
struct Okno {
    od: Instant,
    zobrazenych: u64,
    vynechanych: u64,
    posunov: u64,
}

/// **Ochrana nižšieho taktu:** okná po [`OKNO`] počas hrania (nie pauza, nie posun v okne, po [`ROZBEH`]); zlé okno =
/// aspoň [`VYNECHANYCH_NAJMENEJ`] vynechaných snímok a viac ako 1/[`PODIEL`] všetkých; [`ZLYCH_OKIEN`] po sebe =
/// nestíha (raz za film). Pri 666 MHz (`mhz` 0) nehodnotí nič.
#[derive(Debug, Clone)]
pub struct Strazca {
    mhz: u32,
    start: Instant,
    okno: Option<Okno>,
    zlych: u32,
    zasiahol: bool,
}

impl Strazca {
    pub fn novy(mhz: u32, teraz: Instant) -> Strazca {
        Strazca { mhz, start: teraz, okno: None, zlych: 0, zasiahol: false }
    }

    /// Takt, ktorý stráži (MHz; 0 = 666).
    pub fn mhz(&self) -> u32 {
        self.mhz
    }

    /// Jedno kolo slučky prehrávača s počtami od začiatku filmu. `Some` = dekodér nestíha – vrátiť 666 MHz.
    pub fn kolo(
        &mut self,
        teraz: Instant,
        zobrazenych: u64,
        vynechanych: u64,
        posunov: u64,
        pauza: bool,
    ) -> Option<Nestiha> {
        if self.mhz == 0 || self.zasiahol || teraz.saturating_duration_since(self.start) < ROZBEH {
            return None;
        }
        let nove = Okno { od: teraz, zobrazenych, vynechanych, posunov };
        if pauza {
            // pauza preruší okno aj sériu zlých okien
            self.okno = None;
            self.zlych = 0;
            return None;
        }
        let Some(o) = self.okno else {
            self.okno = Some(nove);
            return None;
        };
        if posunov != o.posunov || zobrazenych < o.zobrazenych || vynechanych < o.vynechanych {
            // posun (rozbeh odznova) – nové okno, séria od nuly
            self.okno = Some(nove);
            self.zlych = 0;
            return None;
        }
        let dlzka = teraz.saturating_duration_since(o.od);
        if dlzka < OKNO {
            return None;
        }
        let dv = vynechanych - o.vynechanych;
        let dz = zobrazenych - o.zobrazenych;
        let zle = dv >= VYNECHANYCH_NAJMENEJ && dv * PODIEL > dz + dv;
        self.zlych = if zle { self.zlych + 1 } else { 0 };
        self.okno = Some(nove);
        if self.zlych >= ZLYCH_OKIEN {
            self.zasiahol = true;
            return Some(Nestiha { vynechanych: dv, zobrazenych: dz, okno: dlzka });
        }
        None
    }
}

/// Zápis parametra jadra; `Err` = jadro bez úpravy H136 alebo chyba zápisu.
#[cfg(target_os = "linux")]
pub fn zapis_parameter(mhz: u32) -> std::io::Result<()> {
    std::fs::write(PARAMETER, mhz.to_string())
}

/// Má jadro parameter H136?
#[cfg(target_os = "linux")]
pub fn parameter_je() -> bool {
    std::path::Path::new(PARAMETER).exists()
}

/// **Strážca parametra:** po filme (stanici) – aj pri chybe a skoršom návrate – vráti `0` (666 MHz ako hlavné jadro),
/// aby iné použitie VDEC_1 (skúška videa KLÍČA, ďalší film) nedostalo cudzí takt.
#[cfg(target_os = "linux")]
pub struct PoFilme {
    pub zapisane: bool,
}

#[cfg(target_os = "linux")]
impl Drop for PoFilme {
    fn drop(&mut self) {
        if self.zapisane {
            let _ = zapis_parameter(0);
        }
    }
}

/// **H260 – VPU pred filmom:** prehrávač zvýši takt obvodu obrazu na plný (666 MHz) ešte pred otvorením karty –
/// v Domove môže byť VPU na 333/500 MHz (KLÍČ, `takt_obrazu`) a rovina videa so zväčšovaním na nižšom takte overená
/// nie je (R175). Vráti riadok denníka, keď sa takt menil; bez ovládača `sklenik-vpu` nič.
#[cfg(target_os = "linux")]
pub fn vpu_pre_film() -> Option<String> {
    let cesta = "/sys/bus/platform/devices/sklenik-vpu/takt_mhz";
    let pred: u32 = std::fs::read_to_string(cesta).ok()?.trim().parse().ok()?;
    if pred >= crate::chlad::VPU_PLNY {
        return None;
    }
    let ok = std::fs::write(cesta, crate::chlad::VPU_PLNY.to_string()).is_ok();
    Some(format!(
        "FILM_CHLAD vpu_mhz={} pred={pred} dovod=film{}",
        crate::chlad::VPU_PLNY,
        if ok { "" } else { " chyba=zapis" }
    ))
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// H260: druh obsahu – kodek malými písmenami, rozmer, snímky/s zaokrúhlené, neznáme `?`.
    #[test]
    fn h260_druh_obsahu() {
        assert_eq!(druh("H264", 720, 576, Some(25.0)), "h264_720x576@25");
        assert_eq!(druh("H264", 1920, 1080, Some(30000.0 / 1001.0)), "h264_1920x1080@30");
        assert_eq!(druh("H264", 1920, 1080, Some(23.976)), "h264_1920x1080@24");
        assert_eq!(druh("H264", 1280, 720, None), "h264_1280x720@?");
        assert_eq!(druh("H264", 1280, 720, Some(f64::NAN)), "h264_1280x720@?");
    }

    /// H260: takt podľa výpočtu H136 – IPTV SD a 720p50 250 MHz, 1080p25/30 333 MHz, 1080p50 a 4K 666 (0);
    /// neznáma frekvencia ako 60 snímok/s (SD ostáva 250, 720p 500, 1080p 666) – H270 rezerva 3×.
    #[test]
    fn h260_takt_podla_obsahu() {
        assert_eq!(takt_pre(720, 576, Some(25.0)), 250);
        assert_eq!(takt_pre(720, 576, Some(50.0)), 250);
        assert_eq!(takt_pre(1280, 720, Some(50.0)), 400);
        assert_eq!(takt_pre(1920, 1080, Some(25.0)), 400);
        assert_eq!(takt_pre(1920, 1080, Some(30.0)), 500);
        assert_eq!(takt_pre(1920, 1080, Some(50.0)), 0);
        assert_eq!(takt_pre(3840, 2160, Some(25.0)), 0);
        assert_eq!(takt_pre(720, 576, None), 250);
        assert_eq!(takt_pre(1280, 720, None), 500);
        assert_eq!(takt_pre(1920, 1080, None), 0);
    }

    /// H260: rozhodnutie pred dekodérom – vypnutá novinka, jadro bez parametra a pamäť zlyhaní majú prednosť.
    #[test]
    fn h260_rozhodnutie() {
        assert_eq!(rozhodni(true, true, false, 720, 576, Some(25.0)), (250, "vypocet"));
        assert_eq!(rozhodni(false, true, false, 720, 576, Some(25.0)), (0, "vypnute"));
        assert_eq!(rozhodni(true, false, false, 720, 576, Some(25.0)), (0, "bez_parametra"));
        assert_eq!(rozhodni(true, true, true, 720, 576, Some(25.0)), (0, "pamat"));
        assert_eq!(rozhodni(true, true, false, 1920, 1080, Some(50.0)), (0, "vela_vykonu"));
        assert_eq!(
            riadok(250, "h264_720x576@25", "vypocet"),
            "FILM_CHLAD vdec1_mhz=250 druh=h264_720x576@25 dovod=vypocet"
        );
        assert_eq!(
            riadok(0, "h264_1920x1080@50", "vela_vykonu"),
            "FILM_CHLAD vdec1_mhz=666 druh=h264_1920x1080@50 dovod=vela_vykonu"
        );
        let n = Nestiha { vynechanych: 12, zobrazenych: 238, okno: Duration::from_secs(10) };
        assert_eq!(
            riadok_nestiha("h264_720x576@25", &n, "karta"),
            "FILM_CHLAD vdec1_mhz=666 dovod=nestiha druh=h264_720x576@25 vynechanych=12 zobrazenych=238 okno_s=10 pamat=karta"
        );
    }

    /// H260: pamäť zlyhaní – riadok na druh, druhýkrát nie, najviac 32 druhov, slot na karte (priečinok).
    #[test]
    fn h260_pamat_zlyhani() {
        let t = text_so_zlyhanim("", "h264_720x576@25", 250).unwrap();
        assert_eq!(t, "h264_720x576@25 250 h323\n");
        assert!(zlyhalo_z_textu(&t, "h264_720x576@25"));
        assert!(!zlyhalo_z_textu(&t, "h264_720x576@50"), "iný druh");
        assert_eq!(text_so_zlyhanim(&t, "h264_720x576@25", 333), None, "už zapamätané");
        let mut t = t;
        for i in 0..NAJVIAC_DRUHOV + 3 {
            t = text_so_zlyhanim(&t, &format!("h264_{i}x576@25"), 250).unwrap();
        }
        assert_eq!(t.lines().count(), NAJVIAC_DRUHOV);
        assert!(!zlyhalo_z_textu(&t, "h264_720x576@25"), "najstaršie vypadlo");
        let d = std::env::temp_dir().join(format!("orchidea-h260-takt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = crate::s3::Priecinok(d.clone());
        assert_eq!(citaj_pamat(&m).unwrap(), "");
        assert!(zapamataj(&m, "h264_1920x1080@25", 333).unwrap());
        assert!(!zapamataj(&m, "h264_1920x1080@25", 333).unwrap(), "druhýkrát sa nezapisuje");
        assert!(zlyhalo_z_textu(&citaj_pamat(&m).unwrap(), "h264_1920x1080@25"));
        // H271: zlyhanie pri 333 blokuje 333 a nižšie, nie vyšší takt; riadok bez čísla blokuje všetko
        let t = citaj_pamat(&m).unwrap();
        assert!(zlyhalo_pri_takte(&t, "h264_1920x1080@25", 333));
        assert!(zlyhalo_pri_takte(&t, "h264_1920x1080@25", 250));
        assert!(!zlyhalo_pri_takte(&t, "h264_1920x1080@25", 400));
        assert!(!zlyhalo_pri_takte(&t, "h264_1920x1080@24", 250), "iný druh");
        assert!(zlyhalo_pri_takte("h264_1920x1080@24\n", "h264_1920x1080@24", 400));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H323: falošné záznamy `h264_1920x1080@24` bez značky (14. 12. pri 250, 17. 12. pri 400 MHz) sa zmažú raz;
    /// iné druhy a záznam so značkou H323 ostávajú; karta sa zapisuje len vtedy, keď je čo mazať.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h323_zmazanie_falosneho_zaznamu() {
        let t = "h264_720x576@25 250\nh264_1920x1080@24 250\n\nh264_1920x1080@24 400\n";
        let (novy, zmazane) = text_bez_falosnych(t).unwrap();
        assert_eq!(novy, "h264_720x576@25 250\n");
        assert_eq!(zmazane, ["h264_1920x1080@24 250", "h264_1920x1080@24 400"]);
        assert_eq!(text_bez_falosnych(&novy), None, "druhýkrát nič");
        assert_eq!(text_bez_falosnych("h264_1920x1080@24 400 h323\n"), None, "nový záznam ostáva");
        assert!(text_bez_falosnych("h264_1920x1080@24\n").is_some(), "riadok bez čísla");
        // nový záznam má značku a čítanie ju ignoruje
        let t = text_so_zlyhanim("", FALOSNY_DRUH, 400).unwrap();
        assert!(zlyhalo_pri_takte(&t, FALOSNY_DRUH, 400));
        assert!(!zlyhalo_pri_takte(&t, FALOSNY_DRUH, 500));

        use crate::s3::MiestoS3;
        let d = std::env::temp_dir().join(format!("orchidea-h323-takt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = crate::s3::Priecinok(d.clone());
        assert_eq!(zmaz_falosne(&m).unwrap(), Vec::<String>::new(), "prázdna pamäť");
        {
            let o = m.otvor().unwrap();
            crate::s3::zapis_slot(o.priecinok(), SLOT, b"h264_1920x1080@24 250\nh264_720x576@25 250\n")
                .unwrap();
        }
        assert_eq!(zmaz_falosne(&m).unwrap(), ["h264_1920x1080@24 250"]);
        assert_eq!(citaj_pamat(&m).unwrap(), "h264_720x576@25 250\n");
        assert_eq!(zmaz_falosne(&m).unwrap(), Vec::<String>::new(), "jednorazovo");
        {
            let o = m.otvor().unwrap();
            crate::s3::zapis_slot(o.priecinok(), SLOT, b"h264_1920x1080@24 400\n").unwrap();
        }
        assert_eq!(zmaz_falosne(&m).unwrap(), ["h264_1920x1080@24 400"]);
        assert_eq!(citaj_pamat(&m).unwrap(), "", "jediný záznam – slot prázdny");
        assert!(zapamataj(&m, FALOSNY_DRUH, 400).unwrap(), "po zmazaní sa dá zapísať skutočné zlyhanie");
        assert_eq!(zmaz_falosne(&m).unwrap(), Vec::<String>::new(), "záznam H323 ostáva");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H260: ochrana – dve zlé okná po sebe = nestíha (raz); jedno zlé okno, pauza a posun sériu prerušia;
    /// pri 666 MHz nič; rozbeh sa nehodnotí.
    #[test]
    fn h260_ochrana_nestiha() {
        let t0 = Instant::now();
        let s = |n: u64| t0 + Duration::from_secs(n);
        // 25 snímok/s, 10 % vynechaných
        let mut st = Strazca::novy(250, t0);
        assert_eq!(st.kolo(s(1), 0, 0, 0, false), None, "rozbeh");
        assert_eq!(st.kolo(s(5), 100, 0, 0, false), None, "začiatok okna");
        assert_eq!(st.kolo(s(10), 200, 10, 0, false), None, "okno ešte nie je celé");
        assert_eq!(st.kolo(s(15), 325, 25, 0, false), None, "1. zlé okno");
        let n = st.kolo(s(25), 550, 50, 0, false).expect("2. zlé okno po sebe");
        assert_eq!(n, Nestiha { vynechanych: 25, zobrazenych: 225, okno: Duration::from_secs(10) });
        assert_eq!(st.kolo(s(35), 775, 75, 0, false), None, "raz za film");

        // zlé, dobré, zlé – nie
        let mut st = Strazca::novy(333, t0);
        st.kolo(s(5), 0, 0, 0, false);
        assert_eq!(st.kolo(s(15), 225, 25, 0, false), None);
        assert_eq!(st.kolo(s(25), 475, 26, 0, false), None, "dobré okno (1 vynechaná)");
        assert_eq!(st.kolo(s(35), 700, 51, 0, false), None, "séria od nuly");
        assert!(st.kolo(s(45), 925, 76, 0, false).is_some());

        // posun a pauza prerušia sériu
        let mut st = Strazca::novy(250, t0);
        st.kolo(s(5), 0, 0, 0, false);
        assert_eq!(st.kolo(s(15), 225, 25, 0, false), None);
        assert_eq!(st.kolo(s(16), 230, 30, 1, false), None, "posun");
        assert_eq!(st.kolo(s(26), 455, 55, 1, false), None, "1. zlé po posune");
        assert_eq!(st.kolo(s(27), 455, 55, 1, true), None, "pauza");
        assert_eq!(st.kolo(s(28), 455, 55, 1, false), None);
        assert_eq!(st.kolo(s(38), 680, 80, 1, false), None, "po pauze znova 1. zlé");

        // 2 % hranica: 4 vynechané z 250 (1,6 %) nie sú zlé okno, menej ako 3 tiež nie
        let mut st = Strazca::novy(250, t0);
        st.kolo(s(5), 0, 0, 0, false);
        assert_eq!(st.kolo(s(15), 246, 4, 0, false), None);
        assert_eq!(st.kolo(s(25), 492, 8, 0, false), None);
        assert_eq!(st.kolo(s(35), 494, 10, 0, false), None, "2 vynechané z 4 – pod najmenej 3");
        assert_eq!(st.kolo(s(45), 496, 12, 0, false), None);

        // 666 MHz – nehodnotí
        let mut st = Strazca::novy(0, t0);
        st.kolo(s(5), 0, 0, 0, false);
        assert_eq!(st.kolo(s(15), 100, 100, 0, false), None);
        assert_eq!(st.kolo(s(25), 200, 200, 0, false), None);
        assert_eq!(st.mhz(), 0);
    }
}
