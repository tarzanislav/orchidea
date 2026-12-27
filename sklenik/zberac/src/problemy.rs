//! **H477 – hlásenia problému z krabičiek v domácej sieti** (Nastavenia → Systém → Nahlásiť problém). Krabička pošle
//! hlásenie šifrovane kľúčom domácnosti (žiadosť `sklenik_korene::problem::ZIADOST`, obsah = text ‖ fotka JPEG,
//! dĺžka textu v poli `text_b`); zberač ho uloží do `MERANIA/_problemy/RRRR-MM/PROBLEM_<krabička>_<čas>.txt` a fotku
//! vedľa (`.jpg`) – synchronizácia ich prenesie na PC vlastníka. Nikdy na GitHub ani do dokumentov; do okna a denníka
//! len štruktúra (krabička, dĺžka textu, veľkosť fotky), nikdy text.

use crate::siet::Zberac;
use sklenik_korene::problem as pr;
use sklenik_korene::zber::{self, Sprava};

/// Obslúži žiadosť: (zašifrovaná odpoveď, riadok do okna).
pub fn obsluz(z: &Zberac, kluc: &[u8; 32], nonce: &[u8; 12], s: &Sprava) -> (Vec<u8>, Option<String>) {
    let kto = z.sklad.kto(s);
    let r = uloz(z, &kto, s);
    let popis = match &r {
        Ok(t) => format!("{kto}: hlásenie problému (H477) uložené – {t}"),
        Err(e) => format!("{kto}: hlásenie problému (H477) sa neuložilo – {e}"),
    };
    let odpoved =
        zber::odpoved_bajty(kluc, nonce, r.as_ref().map(|_| b"ok".as_slice()).map_err(String::as_str));
    (odpoved, Some(popis))
}

fn uloz(z: &Zberac, kto: &str, s: &Sprava) -> Result<String, String> {
    let text_b: usize = s.pole("text_b").and_then(|n| n.parse().ok()).ok_or("bez dĺžky textu")?;
    if text_b > s.obsah.len() || s.obsah.len() - text_b > pr::NAJVIAC_FOTKA_B + (64 << 10) {
        return Err("zlé dĺžky".into());
    }
    let (text, fotka) = s.obsah.split_at(text_b);
    let text = std::str::from_utf8(text).map_err(|_| "text nie je UTF-8")?;
    // fotka len JPEG (krabička ju zmenšila a prekódovala)
    let fotka = (!fotka.is_empty()).then_some(fotka);
    if fotka.is_some_and(|f| !f.starts_with(&[0xFF, 0xD8])) {
        return Err("fotka nie je JPEG".into());
    }
    let c = (z.cas)();
    let mesiac = format!("{:04}-{:02}", c.0, c.1);
    let cas = format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", c.0, c.1, c.2, c.3, c.4, c.5);
    pr::uloz_v_zberaci(&z.sklad.koren, &mesiac, kto, &cas, text, fotka).map_err(|e| e.to_string())?;
    Ok(format!(
        "text {} B, fotka {}",
        text.len(),
        fotka.map_or("nie".into(), |f| format!("{} kB", f.len().div_ceil(1024)))
    ))
}
