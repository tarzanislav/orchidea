//! **H459 (A, 26. 12. 2026):** logo ORCHIDEA na obrazovke jadra (fbdev) pri štarte po aktualizácii – štartér (KLÍČ
//! z karty) ho nakreslí pred `exec` novej verzie a nová verzia ho nesmie zmazať (čierna medzi dvoma logami), kým obraz
//! neprevezme vlastný ovládač (KMS). Presunuté z `linux.rs` (strážca veľkosti).

use super::{Displej, Vystup, cierna_konzola_pri_starte, citaj, hlas, hore_ms, je_tv_krabicka};
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

/// Na obrazovke jadra je logo – kým ho nevymení KMS, pamäť fbdev sa nemaže a na konzolu sa nepíše `ESC[2J`.
pub(super) static LOGO_NA_FB: AtomicBool = AtomicBool::new(false);
/// Kedy (ms od štartu jadra) sa pamäť fbdev vymazala, 0 = v tomto procese nie (riadok `START_OBRAZ krok=novy_klic`).
static FB_VYMAZANE_MS: AtomicU64 = AtomicU64::new(0);

/// Logo štartéra sa zachová len po aktualizácii (KLÍČ spustený štartérom) na TV krabičke mimo skúšky v emulátore; bez
/// aktualizácie sa text jadra maže ako doteraz (H236).
fn logo_startera_na_fb(spusteny_starterom: bool, tv_krabicka: bool, skuska: bool) -> bool {
    spusteny_starterom && tv_krabicka && !skuska
}

/// Rozhodnutie pri štarte (`spusti`): `true` = logo štartéra je na obrazovke a ostáva.
fn po_starteri(spusteny_starterom: bool, tv_krabicka: bool, skuska: bool) -> bool {
    let p = logo_startera_na_fb(spusteny_starterom, tv_krabicka, skuska);
    if p {
        LOGO_NA_FB.store(true, Ordering::Relaxed);
    }
    p
}

/// Povel pre `/dev/tty1`: s logom len skrytie kurzora, inak aj zmazanie obrazovky.
pub(super) fn povel_konzoly() -> &'static [u8] {
    if LOGO_NA_FB.load(Ordering::Relaxed) { b"\x1b[?25l" } else { b"\x1b[?25l\x1b[2J\x1b[H" }
}

/// Pamäť fbdev sa práve vymazala (čas od štartu jadra).
pub(super) fn vymazane(teraz_ms: u64) {
    FB_VYMAZANE_MS.store(teraz_ms.max(1), Ordering::Relaxed);
}

/// Čierna medzi logom štartéra a novým logom (ms), ak sa pamäť fbdev v tomto procese vymazala.
pub(super) fn cierna_ms(teraz_ms: u64) -> Option<u64> {
    let v = FB_VYMAZANE_MS.load(Ordering::Relaxed);
    (v > 0).then(|| teraz_ms.saturating_sub(v))
}

/// H236/H373 (presunuté zo `spusti`, H459): čierna obrazovka namiesto textu Linuxu hneď po štarte (nie pri skúške
/// v emulátore – CI číta konzolu) a na TV krabičke logo ORCHIDEA a „Štartuje…“ (na RPi obraz firmvéru). Po aktualizácii
/// je na obrazovke logo štartéra (KLÍČ z karty) – čierna konzola ho nesmie zmazať.
pub(super) fn obraz_pri_starte(spusteny_starterom: bool) -> Option<Displej> {
    let cmdline = citaj("/proc/cmdline").unwrap_or_default();
    let skuska_ci = cmdline.split_whitespace().any(|x| x == "sklenik.skuska=1");
    let tv_krabicka = je_tv_krabicka(&citaj("/proc/device-tree/model").unwrap_or_default());
    let po_starteri = po_starteri(spusteny_starterom, tv_krabicka, skuska_ci);
    if skuska_ci {
        return None;
    }
    cierna_konzola_pri_starte(&cmdline);
    if tv_krabicka { obrazovka_startu_jadra(po_starteri) } else { None }
}

/// H373/H378: logo ORCHIDEA na obrazovke jadra (fbdev) hneď po štarte TV krabičky. **H445:** `kreslenie=ŠxVxBb`
/// v riadku `START_OBRAZ` (KLÍČ a Domov kreslia tú istú snímku – súhrn `zmien_snimky`); presunuté zo `spusti` (H423).
///
/// **H459:** `po_starteri` – KLÍČ spustil štartér (aktualizácia) a jeho logo je na obrazovke: kreslí sa ten istý obraz
/// bod po bode na miesto loga štartéra (pamäť fbdev sa predtým nemaže); riadok `START_OBRAZ krok=novy_klic`.
/// **H495:** text štartéra (staršie písmo na karte) sa z obrazovky prečíta a ostáva – riadok `START_OBRAZ text_startera=`.
fn obrazovka_startu_jadra(po_starteri: bool) -> Option<Displej> {
    let mut d = Displej::otvor()?;
    let t = Instant::now();
    let precitany = po_starteri && precitaj_text_startera(&d);
    let citanie_ms = t.elapsed().as_millis();
    let p = crate::start_obraz::nakresli(
        d.sirka,
        d.vyska,
        crate::start_obraz::TextStartu::Startuje,
        None,
        1,
        crate::start_obraz::FAZY.len(),
        0,
    );
    d.ukaz(p);
    hlas(&format!(
        "obrazovka štartu (H373): logo ORCHIDEA na obrazovke jadra {}×{} ({}) za {} ms",
        d.sirka,
        d.vyska,
        if crate::start_obraz::ma_obrazok() { "obrázok štartu" } else { "kvet kódom" },
        t.elapsed().as_millis()
    ));
    hlas(&format!(
        "START_OBRAZ krok=jadro_fbdev rozmer={w}x{h} kreslenie={w}x{h}x{}b kreslenie_ms={} (H378)",
        d.format.bajtov * 8,
        t.elapsed().as_millis(),
        w = d.sirka,
        h = d.vyska
    ));
    // H459: prevzatie od štartéra – čierna, ak sa pamäť fbdev s jeho logom v tomto procese vymazala
    if po_starteri {
        hlas(&crate::start_obraz::riadok_noveho_klica(cierna_ms(hore_ms()), t.elapsed().as_millis() as u64));
        hlas(&riadok_textu(precitany, crate::start_obraz::prevzaty::prevzaty(), citanie_ms));
    }
    LOGO_NA_FB.store(true, Ordering::Relaxed);
    Some(d)
}

/// H495: riadok denníka – text štartéra ostal (`prevzaty`), na obrazovke bolo niečo iné (`iny`), nedá sa prečítať.
fn riadok_textu(precitany: bool, prevzaty: bool, citanie_ms: u128) -> String {
    let text = match (precitany, prevzaty) {
        (_, true) => "prevzaty",
        (true, false) => "iny",
        (false, _) => "necitatelny",
    };
    format!("START_OBRAZ text_startera={text} citanie_ms={citanie_ms} (H495)")
}

/// H495: text, ktorý na obrazovku jadra nakreslil štartér, sa prečíta skôr, ako ho nová verzia prekreslí.
fn precitaj_text_startera(d: &Displej) -> bool {
    let Vystup::Fb(fb) = &d.vystup else { return false };
    crate::start_obraz::prevzaty::precitaj(d.sirka, d.vyska, |x, y, w| {
        let mut bajty = vec![0u8; w * d.format.bajtov];
        let posun = d.zaciatok + y as u64 * d.riadok_bajtov + (x * d.format.bajtov) as u64;
        fb.read_exact_at(&mut bajty, posun).ok()?;
        d.format.spat(&bajty)
    })
}

#[cfg(test)]
mod skusky {
    /// Logo štartéra sa zachová len po aktualizácii na TV krabičke mimo skúšky v emulátore.
    #[test]
    fn h459_logo_startera_na_fb() {
        assert!(super::logo_startera_na_fb(true, true, false), "po aktualizácii na TV krabičke");
        assert!(!super::logo_startera_na_fb(false, true, false), "obraz bez aktualizácie – štartér nie je");
        assert!(
            !super::logo_startera_na_fb(true, false, false),
            "RPi – obraz firmvéru, logo štartér nekreslí"
        );
        assert!(!super::logo_startera_na_fb(true, true, true), "skúška v emulátore");
    }

    /// H495: riadok o texte štartéra príde do čiernej skrinky celý.
    #[test]
    fn h495_riadok_textu() {
        let r = super::riadok_textu(true, true, 3);
        assert_eq!(r, "START_OBRAZ text_startera=prevzaty citanie_ms=3 (H495)");
        assert!(crate::cierna_skrinka::je_dolezity(&r));
        assert!(crate::cierna_skrinka::cisti(&r).contains("text_startera=prevzaty citanie_ms=3"));
        assert!(super::riadok_textu(true, false, 3).contains("text_startera=iny "));
        assert!(super::riadok_textu(false, false, 0).contains("text_startera=necitatelny "));
    }
}
