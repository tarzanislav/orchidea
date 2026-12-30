//! Zoznam zariadení (HERBÁR, R254) – čítanie súboru `_zariadenia.txt`: stále číslo a názov každej krabičky podľa MAC
//! adresy siete LAN. Zapisuje ho len zberač (`sklenik/zberac/src/zoznam.rs`).

/// Súbor zoznamu v koreni priečinka MERANIA.
pub const SUBOR: &str = "_zariadenia.txt";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zariadenie {
    pub cislo: u32,
    /// Malé písmená, dvojbodky (`00:1e:06:00:00:01`).
    pub mac: String,
    pub nazov: String,
    /// R258: sériové číslo dosky (RPi), ak ho má – druhý spôsob, ako krabičku spoznať.
    pub seriove: Option<String>,
}

impl Zariadenie {
    /// Meno priečinka zariadenia: `01 ODROID C4 (00-1e-06-00-00-01)` (dvojbodku Windows v mene nedovolí).
    pub fn priecinok(&self) -> String {
        crate::subory::bezpecne_meno(&format!(
            "{:02} {} ({})",
            self.cislo,
            self.nazov,
            self.mac.replace(':', "-")
        ))
    }
}

/// MAC adresa v ľubovoľnom zápise (`:`, `-`, `_` alebo bez oddeľovačov) → `aa:bb:cc:dd:ee:ff`; nuly a iné texty
/// (sériové číslo, meno) vrátia `None`.
pub fn mac(t: &str) -> Option<String> {
    let hex: String = t.trim().chars().filter(|c| !matches!(c, ':' | '-' | '_')).collect();
    if hex.len() != 12 || !hex.chars().all(|c| c.is_ascii_hexdigit()) || hex.chars().all(|c| c == '0') {
        return None;
    }
    let h = hex.to_ascii_lowercase();
    Some((0..6).map(|i| &h[i * 2..i * 2 + 2]).collect::<Vec<_>>().join(":"))
}

/// Riadky zoznamu (komentáre `#` a prázdne riadky sa preskočia, chybné tiež).
pub fn citaj(text: &str) -> Vec<Zariadenie> {
    text.lines()
        .filter_map(|r| {
            let r = r.trim();
            if r.is_empty() || r.starts_with('#') {
                return None;
            }
            let mut c = r.splitn(4, '|').map(str::trim);
            let cislo = c.next()?.parse().ok()?;
            let mac = mac(c.next()?)?;
            let nazov = c.next().unwrap_or("").to_string();
            let seriove = c.next().map(|x| x.to_ascii_lowercase()).filter(|x| !x.is_empty());
            Some(Zariadenie {
                cislo,
                mac,
                nazov: if nazov.is_empty() { format!("zariadenie {cislo}") } else { nazov },
                seriove,
            })
        })
        .collect()
}

/// R258: sériové číslo zo správy (pole `id`, keď nie je MAC adresou) – malé písmená.
pub fn seriove(t: &str) -> Option<String> {
    let t = t.trim();
    (t.len() >= 8 && t.chars().all(|c| c.is_ascii_hexdigit()) && mac(t).is_none())
        .then(|| t.to_ascii_lowercase())
}
