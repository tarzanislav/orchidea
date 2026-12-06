//! Hodnoty (m, n) na inicializáciu kontextov CABAC (tab. 9-12 až 9-33): pre rezy I a pre cabac_init_idc 0, 1, 2
//! v rezoch P a B. **Zatiaľ prázdne** – doplnia sa z výpisu normy (ručný postup h264-zdroje); do vtedy dekodér
//! toky s CABAC odmietne.

/// (m, n) pre ctxIdx 0 … 1023: [0] rez I, [1 + cabac_init_idc] rezy P a B. `None` = tabuľky ešte nie sú.
pub fn tabulka() -> Option<&'static [[(i8, i8); 4]]> {
    None
}
