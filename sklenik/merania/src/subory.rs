//! Mená súborov v priečinku meraní a bezpečné mená priečinkov.

/// Súbor prehľadu v koreni priečinka MERANIA.
pub const PREHLAD: &str = "_prehlad.txt";
/// Spotreba limitu (zapisuje ju vlastník v okne zberača pre vlákno A) – v koreni MERANIA, **len na tomto PC**:
/// synchronizácia ju neprenáša na server ani späť.
pub const SPOTREBA_LIMITU: &str = "_spotreba-limitu.txt";
/// Denník zberača v priečinku meraní (R266).
pub const DENNIK_ZBERACA: &str = "_dennik-zberaca.txt";
/// Verzie balíkov (R275): odtlačok, čas zostavenia a druh – pripisuje server, okno podľa neho píše dátum verzie.
pub const VERZIE: &str = "_verzie.txt";

/// Meno súboru alebo priečinka bezpečné vo Windows (bez ciest, rezervovaných znakov a koncových bodiek).
pub fn bezpecne_meno(t: &str) -> String {
    let posledne = t.rsplit(['/', '\\']).next().unwrap_or("");
    let mut v: String = posledne
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if "<>:\"|?*".contains(c) { '_' } else { c })
        .take(100)
        .collect();
    while v.ends_with(['.', ' ']) {
        v.pop();
    }
    while v.starts_with('.') {
        v.remove(0);
    }
    if v.is_empty() { "subor.txt".into() } else { v }
}

pub fn cas_text(c: crate::cas::Cas) -> String {
    format!("{:04}-{:02}-{:02} {:02}:{:02}", c.0, c.1, c.2, c.3, c.4)
}
