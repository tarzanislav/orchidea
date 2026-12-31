//! **H136 (A, 9. 12. 2026) – chladná pauza: ticho slučky a spánok dekodéra.**
//!
//! Zistenie H133 (denník 8. 12., 02 X96): v pauze stála teplota 65,6–66,5 °C pri CPU 0 % a slučka prehrávača sa
//! budila ~50× za sekundu (`kol=1500` za 30 s). Teplo mimo procesora (~0,95 W) – dekodér a obvod obrazu.
//!
//! 1. **Ticho slučky** ([`ticho`]): v pauze po [`TICHO_PO`] bez činnosti (pauza, posun, nová snímka) prehrávač
//!    nežiada udalosť pri každom obnovení displeja (`DRM_IOCTL_WAIT_VBLANK`) – budí sa len na príkaz (budík
//!    [`budik`] – vlákno príkazov po každom riadku štandardného vstupu), na dekodér alebo raz za
//!    [`BUDENIE_V_TICHU_MS`] (hlásenie S3, meranie teploty).
//! 2. **Spánok dekodéra** ([`uspat`]): v pauze po [`SPANOK_PO`] (H497: 10 min) pri meson-vdec (S905X3) sa posledná snímka
//!    skopíruje do vlastnej snímky v pamäti obrazu (rovina videa ju ukazuje ďalej) a fronta toku sa zastaví
//!    (`VIDIOC_STREAMOFF` OUTPUT – dokumentácia jadra Linux `dev-decoder.rst`). Ovládač meson-vdec pri zastavení
//!    bežiacej relácie volá `vdec_poweroff` → `vdec_1_stop` / `vdec_hevc_stop`: izolácia a vypnutie napájania
//!    obvodu dekodéra (`AO_RTI_GEN_PWR_SLEEP0`), pamäte dekodéra vypnuté (`DOS_MEM_PD_*`) a takt
//!    `clk_disable_unprepare` (drivers/staging/media/meson/vdec/vdec.c, vdec_1.c, vdec_hevc.c). Pokračovať =
//!    posun na miesto pauzy (od predošlej kľúčovej snímky; H497: zobrazí a hrá sa od nej, najviac 1 s pred miestom
//!    pauzy – `crate::pokracovanie`); rovina videa ukazuje kópiu, kým nepríde prvá nová snímka (bez čiernej).
//!    **H497:** horúcu krabičku uspí skôr – po [`SPANOK_PO_HORUCO`], film zo siete po [`SPANOK_PO_HORUCO_SIET`]
//!    (H141: obnova po spánku musí znova stiahnuť miesto pauzy).
//!
//! Riadky denníka (krátke, raz za pauzu):
//! ```text
//! FILM_SPANOK uspany=ano po_ms=<od pauzy> kopia_ms=<kópia snímky> osd=ano|nie hlavna=<vypnuta|priehladna|…> zdroj=siet|subor
//! FILM_SPANOK uspany=nie dovod=<prečo – dekodér beží ako doteraz>
//! FILM_SPANOK prebudenie=pokracuj|posun spal_ms=<n> zdroj=siet|subor
//! FILM_SPANOK obnova_ms=<od prebudenia po prvú novú snímku na obrazovke>
//! ```

use std::io;
use std::time::Duration;

/// Ticho slučky: pauza a žiadna činnosť (pauza, posun, snímka z dekodéra) aspoň toľko.
pub const TICHO_PO: Duration = Duration::from_secs(1);
/// Spánok dekodéra: pauza bez činnosti aspoň toľko, zo súboru aj zo siete. **H497 (vlastník 31. 12.: „sekundu čaká a až
/// potom sa spustí“):** 10 min (bolo 10 s, zo siete 60 s) – pokračovanie po spánku znamená reštart dekodéra
/// a dekódovanie od kľúčovej snímky; bežná pauza ho už nestojí. Procesor v tichu slučky nerobí viac (4 kolá za
/// sekundu ako pri spiacom dekodéri), zapnutý ostáva len obvod dekodéra.
pub const SPANOK_PO: Duration = Duration::from_secs(600);
/// **H497:** horúca krabička (`crate::pokracovanie::Horuco`) – dekodér zaspí ako predtým: A 9. 12. po 10 s.
pub const SPANOK_PO_HORUCO: Duration = Duration::from_secs(10);
/// **H141 (nález H140 D3), H497:** horúca krabička a film zo siete (S3, stanica s trvaním) – až po 60 s: pokračovanie
/// po spánku pri HLS znova stiahne segment s miestom pauzy (sieť, TLS) a bez údajov do 6 s strážca posunu S3 spustí
/// nový plán (nový prehrávač).
pub const SPANOK_PO_HORUCO_SIET: Duration = Duration::from_secs(60);

/// Po akom tichu v pauze sa dekodér uspí.
pub fn spanok_po(siet: bool, horuco: bool) -> Duration {
    match (horuco, siet) {
        (false, _) => SPANOK_PO,
        (true, false) => SPANOK_PO_HORUCO,
        (true, true) => SPANOK_PO_HORUCO_SIET,
    }
}
/// Najdlhšie čakanie slučky v tichu (ms) – hlásenie S3, meranie teploty, lehoty.
pub const BUDENIE_V_TICHU_MS: u64 = 250;

/// Je slučka v tichu? `pauza` – prehrávač stojí; `od_cinnosti` – od pauzy alebo posunu počas nej; `od_snimky` – od
/// poslednej snímky z dekodéra; `prepina` – rozpracované prepnutie snímky (udalosť karty príde sama); `posun_caka`
/// – zbierané pretáčanie alebo posun v tomto kole.
pub fn ticho(
    pauza: bool,
    od_cinnosti: Duration,
    od_snimky: Duration,
    prepina: bool,
    posun_caka: bool,
) -> bool {
    pauza && !prepina && !posun_caka && od_cinnosti >= TICHO_PO && od_snimky >= TICHO_PO
}

/// Podmienky spánku dekodéra v jednom kole slučky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Podmienky {
    /// Slučka je v tichu ([`ticho`]) – a ako dlho trvá pauza bez činnosti.
    pub ticho: bool,
    pub od_cinnosti: Duration,
    pub od_snimky: Duration,
    /// Ovládač vracia snímky v poradí indexov (meson-vdec) – zastavenie fronty toku vypne obvod dekodéra.
    pub meson: bool,
    /// Film má trvanie (súbor, S3) – živý prúd sa neuspáva (pokračovanie posunom by preskočilo vysielanie).
    pub posunutelny: bool,
    /// H141 (nález H140 D3): film zo siete (S3, stanica) – horúca krabička ho uspí až po [`SPANOK_PO_HORUCO_SIET`].
    pub siet: bool,
    /// **H497:** krabička je horúca – dekodér zaspí skôr ([`spanok_po`]).
    pub horuco: bool,
    /// Prvá snímka už bola na obrazovke a hodiny majú čas (miesto pauzy je známe).
    pub obraz_a_cas: bool,
    /// V tejto pauze sa už uspávanie nepodarilo (neskúšať znova každé kolo).
    pub zlyhalo: bool,
}

/// Uspať dekodér teraz? `Ok(())` = áno; `Err(dôvod)` = nie (dôvod do denníka, len keď by inak spal).
pub fn uspat(p: &Podmienky) -> Result<(), &'static str> {
    let po = spanok_po(p.siet, p.horuco);
    if !p.ticho || p.od_cinnosti < po || p.od_snimky < po || p.zlyhalo {
        return Err("caka");
    }
    if !p.meson {
        return Err("iny_dekoder");
    }
    if !p.posunutelny {
        return Err("zivy_prud");
    }
    if !p.obraz_a_cas {
        return Err("bez_obrazu");
    }
    Ok(())
}

/// Prečo sa dekodér budí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prebudenie {
    Pokracuj,
    Posun,
}

impl Prebudenie {
    pub fn slovo(self) -> &'static str {
        match self {
            Prebudenie::Pokracuj => "pokracuj",
            Prebudenie::Posun => "posun",
        }
    }
}

/// Riadok denníka po uspaní. H141: `siet` – zdroj filmu (`zdroj=siet|subor`).
pub fn riadok_uspania(po: Duration, kopia: Option<Duration>, osd: bool, hlavna: &str, siet: bool) -> String {
    format!(
        "FILM_SPANOK uspany=ano po_ms={} kopia_ms={} osd={} hlavna={hlavna} zdroj={}",
        po.as_millis(),
        kopia.map_or("-".into(), |k| k.as_millis().to_string()),
        if osd { "ano" } else { "nie" },
        zdroj(siet)
    )
}

/// H141: slovo zdroja filmu do riadkov `FILM_SPANOK`.
fn zdroj(siet: bool) -> &'static str {
    if siet { "siet" } else { "subor" }
}

/// Riadok denníka, keď sa uspať nepodarilo (dekodér beží ďalej ako doteraz). Dôvod bez medzier.
pub fn riadok_bez_spanku(dovod: &str) -> String {
    let d: String = dovod.chars().map(|c| if c.is_whitespace() { '_' } else { c }).take(120).collect();
    format!("FILM_SPANOK uspany=nie dovod={d}")
}

/// Riadok denníka pri prebudení. H141: so zdrojom filmu (obnova zo siete trvá dlhšie).
pub fn riadok_prebudenia(ako: Prebudenie, spal: Duration, siet: bool) -> String {
    format!("FILM_SPANOK prebudenie={} spal_ms={} zdroj={}", ako.slovo(), spal.as_millis(), zdroj(siet))
}

/// Riadok denníka – posun na miesto pauzy po spánku zlyhal (obraz pokračuje od ďalšieho bodu prístupu).
pub fn riadok_chyby_posunu(chyba: &str) -> String {
    let c: String = chyba.chars().map(|c| if c.is_whitespace() { '_' } else { c }).take(120).collect();
    format!("FILM_SPANOK posun=chyba obraz=od_bodu_pristupu dovod={c}")
}

/// Riadok denníka – prvá nová snímka na obrazovke po prebudení.
pub fn riadok_obnovy(obnova: Duration) -> String {
    format!("FILM_SPANOK obnova_ms={}", obnova.as_millis())
}

/// Takty VDEC_1, ktoré dávajú delidlá pevných PLL čipu (MHz) – ako parameter jadra `sklenik_takt_vdec1_mhz`.
pub const TAKTY_VDEC1_MHZ: [u32; 4] = [250, 333, 400, 500];
/// Predpoklad [H]: VDEC_1 pri 666 MHz dekóduje H.264 4K30 (4096 × 2176, 1 044 480 makroblokov/s) → ~1568
/// makroblokov/s na MHz. Treba overiť meraním (FILM_VYSLEDOK vynechaných snímok pri nižšom takte).
pub const MAKROBLOKOV_NA_MHZ: u64 = 1568;
/// **H270:** rezerva taktu VDEC_1 nad odhad potreby (1080p24/25 → 400 MHz, 1080p30 → 500, 1080p50 → 666).
pub const REZERVA_TAKTU: f64 = 3.0;

/// **H136 – takt VDEC_1 podľa obsahu (H260: zapnuté, `takt_dekodera`):** najnižší povolený takt (MHz), pri ktorom
/// dekodér zvládne video `sirka` × `vyska` pri `fps` s rezervou 2× (makroblokov 16 × 16 za sekundu); `0` = bez zmeny
/// (666 MHz ako hlavné jadro – nároky nad 500 MHz alebo neznáma frekvencia). 1080p25 → 333, 1080p50 → 0, 720p50
/// → 250. Prehrávač ho zapíše do `/sys/module/meson_vdec/parameters/sklenik_takt_vdec1_mhz` pred otvorením
/// dekodéra; keď dekodér nestíha, vráti 666 a druh obsahu si zapamätá (`takt_dekodera::Strazca`).
pub fn takt_vdec1_mhz(sirka: u32, vyska: u32, fps: Option<f64>) -> u32 {
    let Some(fps) = fps.filter(|f| f.is_finite() && *f > 0.0 && *f <= 120.0) else { return 0 };
    let mb = u64::from(sirka.div_ceil(16)) * u64::from(vyska.div_ceil(16));
    // H270: rezerva 3× (bola 2×) – 02 X96 Max Plus 14. 12. [F]: 1080p24 pri 250 MHz vynechával snímky a v obraze
    // boli vodorovné pruhy; odhad MAKROBLOKOV_NA_MHZ je hypotéza a náročný tok potrebuje viac
    let treba = (mb as f64 * fps * REZERVA_TAKTU / MAKROBLOKOV_NA_MHZ as f64).ceil() as u64;
    TAKTY_VDEC1_MHZ.iter().copied().find(|&t| u64::from(t) >= treba).unwrap_or(0)
}

/// Skopíruje viditeľnú časť snímky NV12 (`sirka` × `vyska`) z roviny jasu `y` (riadok `riadok_y` B) a farby `uv`
/// (riadok `riadok_uv` B) do cieľa (`cy`, krok `krok_cy`, `cuv`, krok `krok_cuv`). Chyba, keď je zdroj alebo cieľ
/// kratší ako rozmer.
#[allow(clippy::too_many_arguments)]
pub fn kopiruj_nv12(
    y: &[u8],
    riadok_y: usize,
    uv: &[u8],
    riadok_uv: usize,
    sirka: u32,
    vyska: u32,
    (cy, krok_cy, cuv, krok_cuv): (&mut [u8], usize, &mut [u8], usize),
) -> io::Result<()> {
    let w = sirka as usize;
    let h = vyska as usize;
    let hc = h.div_ceil(2);
    let wc = w.next_multiple_of(2);
    let kratke = || io::Error::other("kópia snímky: rovina je kratšia ako rozmer");
    if riadok_y < w || krok_cy < w || riadok_uv < wc || krok_cuv < wc {
        return Err(kratke());
    }
    if h == 0
        || y.len() < riadok_y * (h - 1) + w
        || cy.len() < krok_cy * (h - 1) + w
        || uv.len() < riadok_uv * (hc - 1) + wc
        || cuv.len() < krok_cuv * (hc - 1) + wc
    {
        return Err(kratke());
    }
    for r in 0..h {
        cy[r * krok_cy..r * krok_cy + w].copy_from_slice(&y[r * riadok_y..r * riadok_y + w]);
    }
    for r in 0..hc {
        cuv[r * krok_cuv..r * krok_cuv + wc].copy_from_slice(&uv[r * riadok_uv..r * riadok_uv + wc]);
    }
    Ok(())
}

/// Skopíruje snímku dekodéra (`roviny` = (dmabuf, posun, riadok) jasu a farby – ako `roviny_kms`) do snímky
/// v pamäti obrazu. Mapuje len na čítanie; snímku musí držať volajúci (dekodér do nej nepíše).
pub fn kopiruj_snimku(
    roviny: [(i32, u32, u32); 2],
    sirka: u32,
    vyska: u32,
    ciel: &mut crate::kms::SnimkaVPamati,
) -> io::Result<()> {
    let [(fd_y, posun_y, riadok_y), (fd_uv, posun_uv, riadok_uv)] = roviny;
    let dlzka_y = posun_y as usize + riadok_y as usize * vyska as usize;
    let dlzka_uv = posun_uv as usize + riadok_uv as usize * vyska.div_ceil(2) as usize;
    let spolu = fd_y == fd_uv;
    let kratky =
        |fd: i32, treba: usize| crate::sys::dlzka_za_deskriptorom(fd).is_ok_and(|n| n < treba as u64);
    if kratky(fd_y, if spolu { dlzka_y.max(dlzka_uv) } else { dlzka_y })
        || (!spolu && kratky(fd_uv, dlzka_uv))
    {
        return Err(io::Error::other("kópia snímky: dmabuf je kratší ako rozmer"));
    }
    let mapa_y =
        crate::sys::MapaCitania::otvor(fd_y, if spolu { dlzka_y.max(dlzka_uv) } else { dlzka_y }, 0)?;
    let mapa_uv = if spolu { None } else { Some(crate::sys::MapaCitania::otvor(fd_uv, dlzka_uv, 0)?) };
    crate::zaciatok_obrazu::synchronizuj_citanie(fd_y, true);
    if !spolu {
        crate::zaciatok_obrazu::synchronizuj_citanie(fd_uv, true);
    }
    let b_y = mapa_y.bajty();
    let b_uv = mapa_uv.as_ref().map_or(b_y, |m| m.bajty());
    let r = kopiruj_nv12(
        b_y.get(posun_y as usize..).unwrap_or_default(),
        riadok_y as usize,
        b_uv.get(posun_uv as usize..).unwrap_or_default(),
        riadok_uv as usize,
        sirka,
        vyska,
        ciel.roviny(),
    );
    crate::zaciatok_obrazu::synchronizuj_citanie(fd_y, false);
    if !spolu {
        crate::zaciatok_obrazu::synchronizuj_citanie(fd_uv, false);
    }
    r
}

/// **Budík slučky prehrávača:** vlákno príkazov po každom riadku štandardného vstupu zapíše bajt do páru
/// soketov (`UnixStream::pair` zo štandardnej knižnice); slučka v tichu čaká aj na druhý koniec – príkaz ovládača
/// ju zobudí hneď, nie až po [`BUDENIE_V_TICHU_MS`].
pub mod budik {
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;
    use std::sync::OnceLock;

    static PAR: OnceLock<Option<(UnixStream, UnixStream)>> = OnceLock::new();

    fn par() -> Option<&'static (UnixStream, UnixStream)> {
        PAR.get_or_init(|| {
            let (a, b) = UnixStream::pair().ok()?;
            a.set_nonblocking(true).ok()?;
            b.set_nonblocking(true).ok()?;
            Some((a, b))
        })
        .as_ref()
    }

    /// Zobudí slučku (z vlákna príkazov). Plný soket = slučka sa už aj tak zobudí – chyba sa ignoruje.
    pub fn zobud() {
        if let Some((a, _)) = par() {
            let _ = (&*a).write(&[1]);
        }
    }

    /// Deskriptor na čakanie (POLLIN = prišiel príkaz).
    pub fn fd() -> Option<i32> {
        par().map(|(_, b)| b.as_raw_fd())
    }

    /// Prečíta všetko, čo je v sokete (po prebudení) – inak by čakanie vracalo hneď.
    pub fn vyprazdni() {
        if let Some((_, b)) = par() {
            let mut buf = [0u8; 64];
            while matches!((&*b).read(&mut buf), Ok(n) if n > 0) {}
        }
    }

    /// Pri zahodení zobudí slučku – vlákno príkazov ho drží počas spracovania jedného riadku (aj pri `continue`).
    pub struct PoRiadku;

    impl Drop for PoRiadku {
        fn drop(&mut self) {
            zobud();
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn podmienky() -> Podmienky {
        Podmienky {
            ticho: true,
            od_cinnosti: SPANOK_PO + Duration::from_secs(1),
            od_snimky: SPANOK_PO + Duration::from_secs(1),
            meson: true,
            posunutelny: true,
            siet: false,
            horuco: false,
            obraz_a_cas: true,
            zlyhalo: false,
        }
    }

    /// H136: ticho slučky len v pauze, bez rozpracovaného prepnutia a posunu, po 1 s bez činnosti aj bez snímky.
    #[test]
    fn h136_ticho_slucky() {
        let s = Duration::from_secs;
        assert!(ticho(true, s(1), s(1), false, false));
        assert!(!ticho(false, s(10), s(10), false, false), "hrá – slučka ide podľa obnovenia displeja");
        assert!(!ticho(true, Duration::from_millis(999), s(5), false, false), "práve pauza alebo posun");
        assert!(!ticho(true, s(5), Duration::from_millis(300), false, false), "dekodér práve vrátil snímku");
        assert!(!ticho(true, s(5), s(5), true, false), "prepnutie snímky čaká na udalosť");
        assert!(!ticho(true, s(5), s(5), false, true), "zbierané pretáčanie");
    }

    /// H136: dekodér sa uspí po [`SPANOK_PO`] ticha len pri meson-vdec, súbore s trvaním a známom mieste pauzy.
    #[test]
    fn h136_kedy_uspat_dekoder() {
        assert_eq!(uspat(&podmienky()), Ok(()));
        let p = Podmienky { od_cinnosti: SPANOK_PO - Duration::from_millis(1), ..podmienky() };
        assert_eq!(uspat(&p), Err("caka"), "krátka pauza (dvojklik OK) dekodér nezastaví");
        assert_eq!(uspat(&Podmienky { od_snimky: Duration::from_secs(1), ..podmienky() }), Err("caka"));
        assert_eq!(uspat(&Podmienky { ticho: false, ..podmienky() }), Err("caka"));
        assert_eq!(
            uspat(&Podmienky { zlyhalo: true, ..podmienky() }),
            Err("caka"),
            "po zlyhaní nie každé kolo"
        );
        assert_eq!(uspat(&Podmienky { meson: false, ..podmienky() }), Err("iny_dekoder"));
        assert_eq!(uspat(&Podmienky { posunutelny: false, ..podmienky() }), Err("zivy_prud"));
        assert_eq!(uspat(&Podmienky { obraz_a_cas: false, ..podmienky() }), Err("bez_obrazu"));
    }

    /// H497: dekodér zaspí až po 10 min pauzy (súbor aj sieť); horúca krabička ho uspí skôr – súbor po 10 s, film zo
    /// siete po 60 s (H141 – pokračovanie po spánku musí znova stiahnuť miesto pauzy).
    #[test]
    fn h497_dekoder_zaspi_po_10_minutach_horuci_skor() {
        let s = Duration::from_secs;
        let p = |siet: bool, horuco: bool, po: u64| Podmienky {
            siet,
            horuco,
            od_cinnosti: s(po),
            od_snimky: s(po),
            ..podmienky()
        };
        for siet in [false, true] {
            assert_eq!(uspat(&p(siet, false, 599)), Err("caka"), "sieť {siet}");
            assert_eq!(uspat(&p(siet, false, 600)), Ok(()));
        }
        assert_eq!((uspat(&p(false, true, 9)), uspat(&p(false, true, 10))), (Err("caka"), Ok(())));
        assert_eq!((uspat(&p(true, true, 59)), uspat(&p(true, true, 60))), (Err("caka"), Ok(())));
    }

    /// H136: riadky denníka sú krátke, v pevnom tvare a bez medzier v hodnotách.
    #[test]
    fn h136_riadky_dennika() {
        let ms = Duration::from_millis;
        assert_eq!(
            riadok_uspania(ms(2140), Some(ms(18)), true, "vypnuta", false),
            "FILM_SPANOK uspany=ano po_ms=2140 kopia_ms=18 osd=ano hlavna=vypnuta zdroj=subor"
        );
        assert_eq!(
            riadok_uspania(ms(60_000), None, false, "-", true),
            "FILM_SPANOK uspany=ano po_ms=60000 kopia_ms=- osd=nie hlavna=- zdroj=siet"
        );
        assert_eq!(riadok_bez_spanku("kopia: zlý rozmer"), "FILM_SPANOK uspany=nie dovod=kopia:_zlý_rozmer");
        assert_eq!(
            riadok_prebudenia(Prebudenie::Pokracuj, ms(61_500), true),
            "FILM_SPANOK prebudenie=pokracuj spal_ms=61500 zdroj=siet"
        );
        assert_eq!(
            riadok_prebudenia(Prebudenie::Posun, ms(3), false),
            "FILM_SPANOK prebudenie=posun spal_ms=3 zdroj=subor"
        );
        assert_eq!(riadok_obnovy(ms(412)), "FILM_SPANOK obnova_ms=412");
    }

    /// H136, H270: takt VDEC_1 podľa makroblokov za sekundu s rezervou 3× – 1080p24/25 400 MHz, 1080p30 500,
    /// 1080p50/60 a 4K bez zmeny (666), 720p50 400, SD 250, neznáma frekvencia bez zmeny.
    #[test]
    fn h136_takt_vdec1_podla_obsahu() {
        assert_eq!(takt_vdec1_mhz(1920, 1080, Some(24.0)), 400, "H270: 1080p24 nie 250 (02 14. 12. pruhy)");
        assert_eq!(takt_vdec1_mhz(1920, 1080, Some(25.0)), 400);
        assert_eq!(takt_vdec1_mhz(1920, 1080, Some(30000.0 / 1001.0)), 500);
        assert_eq!(
            takt_vdec1_mhz(1920, 1080, Some(50.0)),
            0,
            "1080p50 potrebuje viac ako 500 MHz s rezervou"
        );
        assert_eq!(takt_vdec1_mhz(3840, 2160, Some(24.0)), 0);
        assert_eq!(takt_vdec1_mhz(1280, 720, Some(50.0)), 400);
        assert_eq!(takt_vdec1_mhz(720, 576, Some(25.0)), 250);
        assert_eq!(takt_vdec1_mhz(1920, 1080, None), 0);
        assert_eq!(takt_vdec1_mhz(1920, 1080, Some(f64::NAN)), 0);
    }

    /// H136: kópia NV12 – viditeľná časť po riadkoch (rôzne kroky zdroja a cieľa), krátky zdroj = chyba.
    #[test]
    fn h136_kopia_nv12() {
        // 4 × 3 body (farba 2 riadky, nepárna výška), zdroj s krokom 6, cieľ s krokom 8
        let y: Vec<u8> = (0..18).collect();
        let uv: Vec<u8> = (100..112).collect();
        let mut cy = vec![0u8; 24];
        let mut cuv = vec![0u8; 16];
        kopiruj_nv12(&y, 6, &uv, 6, 4, 3, (&mut cy, 8, &mut cuv, 8)).unwrap();
        assert_eq!(&cy[0..4], &[0, 1, 2, 3]);
        assert_eq!(&cy[8..12], &[6, 7, 8, 9]);
        assert_eq!(&cy[16..20], &[12, 13, 14, 15]);
        assert_eq!(&cy[4..8], &[0, 0, 0, 0], "za viditeľnou časťou sa nepíše");
        assert_eq!(&cuv[0..4], &[100, 101, 102, 103]);
        assert_eq!(&cuv[8..12], &[106, 107, 108, 109]);
        assert!(kopiruj_nv12(&y[..10], 6, &uv, 6, 4, 3, (&mut cy, 8, &mut cuv, 8)).is_err());
        assert!(
            kopiruj_nv12(&y, 3, &uv, 6, 4, 3, (&mut cy, 8, &mut cuv, 8)).is_err(),
            "riadok kratší ako šírka"
        );
        assert!(kopiruj_nv12(&y, 6, &uv, 6, 4, 0, (&mut cy, 8, &mut cuv, 8)).is_err());
    }

    /// H136: budík – zobudenie je vidieť na deskriptore, vyprázdnenie ho stíši; strážca riadku zobudí pri zahodení.
    #[test]
    fn h136_budik_slucky() {
        const POLLIN: i16 = 1;
        let Some(fd) = budik::fd() else { return };
        budik::vyprazdni();
        let caka = || crate::sys::cakaj_na_viac(&[(fd, POLLIN)], 0).unwrap()[0] & POLLIN != 0;
        assert!(!caka());
        budik::zobud();
        assert!(caka());
        budik::vyprazdni();
        assert!(!caka());
        drop(budik::PoRiadku);
        assert!(caka());
        budik::vyprazdni();
    }
}
