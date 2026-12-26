//! **EBML** (Extensible Binary Meta Language, RFC 8794) – zápis prvkov a jednoduché čítanie.
//!
//! Prvok = ID (VINT so značkou dĺžky ponechanou v hodnote, RFC 8794 §5) + dĺžka údajov (VINT, §6) + údaje.
//! - **VINT** (§4): počet úvodných nulových bitov prvého bajtu + 1 = šírka v bajtoch (1 až 8), za značkou
//!   (bit 1) nasleduje hodnota. Hodnota zo samých jednotiek je vyhradená – pri dĺžke znamená **neznámu dĺžku**
//!   (§6.2), ktorú smie mať len hlavný prvok (Matroska: `Segment` a `Cluster` pri živom zápise).
//! - **Typy údajov** (§7): celé číslo bez znamienka a so znamienkom (0 až 8 bajtov, big-endian), desatinné
//!   (4 alebo 8 bajtov IEEE 754), reťazec ASCII, reťazec UTF-8, dátum (ns od 2001-01-01T00:00:00 UTC,
//!   8 bajtov so znamienkom), binárne údaje a hlavný prvok (údaje = ďalšie prvky).
//!
//! Čítanie je zámerne jednoduché – na skúšky zapisovača a na pokračovanie prerušeného sťahovania (súbor môže
//! končiť uprostred prvku a hlavné prvky môžu mať neznámu dĺžku).

/// Dĺžka „neznáma“ v 8-bajtovom tvare (RFC 8794 §6.2) – značka šírky 8 a samé jednotky.
pub const NEZNAMA_DLZKA: [u8; 8] = [0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];

/// Najväčšia hodnota, ktorú unesie VINT danej šírky (samé jednotky sú vyhradené).
fn najviac_vint(sirka: usize) -> u64 {
    (1u64 << (7 * sirka as u32)) - 2
}

/// VINT najmenšej šírky pre hodnotu (do 2^56 − 2).
pub fn vint(hodnota: u64) -> Vec<u8> {
    let sirka = (1..=8).find(|&s| hodnota <= najviac_vint(s)).unwrap_or(8);
    vint_sirky(hodnota, sirka).unwrap_or_else(|| NEZNAMA_DLZKA.to_vec())
}

/// VINT pevnej šírky (1 až 8 bajtov) – na miesta, ktoré sa neskôr prepíšu. `None`, ak sa hodnota nezmestí.
pub fn vint_sirky(hodnota: u64, sirka: usize) -> Option<Vec<u8>> {
    if !(1..=8).contains(&sirka) || hodnota > najviac_vint(sirka) {
        return None;
    }
    let mut v = vec![0u8; sirka];
    for (i, b) in v.iter_mut().enumerate() {
        *b = (hodnota >> (8 * (sirka - 1 - i))) as u8;
    }
    v[0] |= 0x80 >> (sirka - 1);
    Some(v)
}

/// Bajty ID prvku (ID sa udáva so značkou šírky, napr. `0x1A45DFA3` = 4 bajty).
pub fn id_bajty(id: u32) -> Vec<u8> {
    let sirka = match id {
        0..=0xFF => 1,
        0x100..=0xFFFF => 2,
        0x1_0000..=0xFF_FFFF => 3,
        _ => 4,
    };
    id.to_be_bytes()[4 - sirka..].to_vec()
}

/// Bajty celého čísla bez znamienka v najmenšej dĺžke (aspoň 1 bajt).
pub fn uint_bajty(v: u64) -> Vec<u8> {
    let n = (8 - v.leading_zeros() as usize / 8).max(1);
    v.to_be_bytes()[8 - n..].to_vec()
}

/// Bajty celého čísla so znamienkom v najmenšej dĺžke (dvojkový doplnok, aspoň 1 bajt).
pub fn sint_bajty(v: i64) -> Vec<u8> {
    let b = v.to_be_bytes();
    let mut od = 0;
    // vynechá úvodné bajty, ktoré len opakujú znamienko
    while od < 7 && ((b[od] == 0 && b[od + 1] & 0x80 == 0) || (b[od] == 0xFF && b[od + 1] & 0x80 != 0)) {
        od += 1;
    }
    b[od..].to_vec()
}

/// Sekundy medzi 1970-01-01 a 2001-01-01 (počiatok dátumu EBML, RFC 8794 §7.6).
pub const POCIATOK_2001_UNIX_S: i64 = 978_307_200;

/// Zapíše hlavičku prvku (ID + dĺžka) a údaje.
pub fn prvok(buf: &mut Vec<u8>, id: u32, obsah: &[u8]) {
    buf.extend_from_slice(&id_bajty(id));
    buf.extend_from_slice(&vint(obsah.len() as u64));
    buf.extend_from_slice(obsah);
}

/// Celé číslo bez znamienka.
pub fn uint(buf: &mut Vec<u8>, id: u32, v: u64) {
    prvok(buf, id, &uint_bajty(v));
}

/// Celé číslo so znamienkom.
pub fn sint(buf: &mut Vec<u8>, id: u32, v: i64) {
    prvok(buf, id, &sint_bajty(v));
}

/// Desatinné číslo (vždy 8 bajtov – presnosť a pevná dĺžka na neskoršie prepísanie).
pub fn float(buf: &mut Vec<u8>, id: u32, v: f64) {
    prvok(buf, id, &v.to_bits().to_be_bytes());
}

/// Reťazec ASCII (znaky mimo 0x20 až 0x7E sa nahradia otáznikom – RFC 8794 §7.4).
pub fn retazec(buf: &mut Vec<u8>, id: u32, s: &str) {
    let b: Vec<u8> = s.bytes().map(|c| if (0x20..=0x7E).contains(&c) { c } else { b'?' }).collect();
    prvok(buf, id, &b);
}

/// Reťazec UTF-8.
pub fn utf8(buf: &mut Vec<u8>, id: u32, s: &str) {
    prvok(buf, id, s.as_bytes());
}

/// Dátum: nanosekundy od 2001-01-01T00:00:00 UTC (8 bajtov so znamienkom).
pub fn datum(buf: &mut Vec<u8>, id: u32, ns_od_2001: i64) {
    prvok(buf, id, &ns_od_2001.to_be_bytes());
}

/// Dátum z unixového času v sekundách.
pub fn datum_unix(buf: &mut Vec<u8>, id: u32, unix_s: i64) {
    datum(buf, id, (unix_s - POCIATOK_2001_UNIX_S).saturating_mul(1_000_000_000));
}

/// Binárne údaje.
pub fn binarne(buf: &mut Vec<u8>, id: u32, d: &[u8]) {
    prvok(buf, id, d);
}

/// Hlavný prvok so známou dĺžkou – obsah poskladá `f`.
pub fn hlavny(buf: &mut Vec<u8>, id: u32, f: impl FnOnce(&mut Vec<u8>)) {
    let mut obsah = Vec::new();
    f(&mut obsah);
    prvok(buf, id, &obsah);
}

/// Prvok `Void` (ID 0xEC) presnej celkovej dĺžky `celkom` (aspoň 2 bajty) – výplň vyhradeného miesta.
pub fn vypln(buf: &mut Vec<u8>, celkom: usize) {
    if celkom < 2 {
        return;
    }
    // dĺžka údajov + šírka VINT dĺžky = celkom − 1 (ID); šírka sa vyberie tak, aby súčet sedel
    for sirka in 1..=8usize {
        let udaje = celkom - 1 - sirka.min(celkom - 1);
        if let Some(v) = vint_sirky(udaje as u64, sirka)
            && 1 + sirka + udaje == celkom
        {
            buf.push(0xEC);
            buf.extend_from_slice(&v);
            buf.resize(buf.len() + udaje, 0);
            return;
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// čítanie

/// Prečíta ID prvku: (ID so značkou, šírka). `None` pri neplatnom prvom bajte alebo krátkych údajoch.
pub fn citaj_id(d: &[u8]) -> Option<(u32, usize)> {
    let prvy = *d.first()?;
    let sirka = prvy.leading_zeros() as usize + 1;
    if sirka > 4 || d.len() < sirka {
        return None;
    }
    Some((d[..sirka].iter().fold(0u32, |a, &b| (a << 8) | b as u32), sirka))
}

/// Prečíta VINT dĺžky: (hodnota – `None` pri neznámej dĺžke, šírka).
pub fn citaj_vint(d: &[u8]) -> Option<(Option<u64>, usize)> {
    let prvy = *d.first()?;
    let sirka = prvy.leading_zeros() as usize + 1;
    if sirka > 8 || d.len() < sirka {
        return None;
    }
    let mut v = (prvy as u64) & (0xFF >> sirka);
    for &b in &d[1..sirka] {
        v = (v << 8) | b as u64;
    }
    let jednotky = (1u64 << (7 * sirka as u32)) - 1;
    Some(((v != jednotky).then_some(v), sirka))
}

/// Hlavička prvku na polohe `poloha` (poloha je len zapamätaná, `d` začína hlavičkou).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hlavicka {
    pub id: u32,
    /// Poloha začiatku prvku (ID).
    pub poloha: u64,
    /// Dĺžka ID + VINT dĺžky.
    pub dlzka_hlavicky: usize,
    /// Dĺžka údajov; `None` = neznáma.
    pub dlzka: Option<u64>,
}

impl Hlavicka {
    /// Poloha začiatku údajov.
    pub fn udaje_od(&self) -> u64 {
        self.poloha + self.dlzka_hlavicky as u64
    }
}

/// Prečíta hlavičku prvku zo začiatku `d`.
pub fn citaj_hlavicku(d: &[u8], poloha: u64) -> Option<Hlavicka> {
    let (id, a) = citaj_id(d)?;
    let (dlzka, b) = citaj_vint(&d[a..])?;
    Some(Hlavicka { id, poloha, dlzka_hlavicky: a + b, dlzka })
}

/// Celé číslo bez znamienka z údajov (0 bajtov = 0).
pub fn uint_z(d: &[u8]) -> u64 {
    d.iter().take(8).fold(0u64, |a, &b| (a << 8) | b as u64)
}

/// Celé číslo so znamienkom z údajov.
pub fn sint_z(d: &[u8]) -> i64 {
    if d.is_empty() {
        return 0;
    }
    let n = d.len().min(8);
    let v = uint_z(&d[..n]);
    let posun = 64 - 8 * n as u32;
    ((v << posun) as i64) >> posun
}

/// Desatinné číslo (4 alebo 8 bajtov; iná dĺžka = 0).
pub fn float_z(d: &[u8]) -> f64 {
    match d.len() {
        4 => f32::from_bits(uint_z(d) as u32) as f64,
        8 => f64::from_bits(uint_z(d)),
        _ => 0.0,
    }
}

/// Deti hlavného prvku so známou dĺžkou: (hlavička, údaje). Neúplný posledný prvok sa vynechá.
pub fn deti(d: &[u8], poloha_udajov: u64) -> Vec<(Hlavicka, &[u8])> {
    let mut v = Vec::new();
    let mut i = 0usize;
    while i < d.len() {
        let Some(h) = citaj_hlavicku(&d[i..], poloha_udajov + i as u64) else { break };
        let Some(n) = h.dlzka else { break };
        let od = i + h.dlzka_hlavicky;
        let Some(po) = od.checked_add(n as usize).filter(|&p| p <= d.len()) else { break };
        v.push((h, &d[od..po]));
        i = po;
    }
    v
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn vint_najmensia_sirka_a_vyhradena_hodnota() {
        assert_eq!(vint(0), vec![0x80]);
        assert_eq!(vint(126), vec![0xFE]);
        // 127 = samé jednotky v 1 bajte – vyhradené, preto 2 bajty
        assert_eq!(vint(127), vec![0x40, 0x7F]);
        assert_eq!(vint_sirky(5, 8).unwrap(), vec![0x01, 0, 0, 0, 0, 0, 0, 5]);
        assert_eq!(citaj_vint(&[0x40, 0x7F]), Some((Some(127), 2)));
        assert_eq!(citaj_vint(&NEZNAMA_DLZKA), Some((None, 8)));
        assert_eq!(citaj_vint(&[0xFF]), Some((None, 1)));
        for v in [0u64, 1, 300, 16_383, 16_384, 1 << 40] {
            let b = vint(v);
            assert_eq!(citaj_vint(&b), Some((Some(v), b.len())));
        }
    }

    #[test]
    fn id_a_cisla() {
        assert_eq!(id_bajty(0x1A45DFA3), vec![0x1A, 0x45, 0xDF, 0xA3]);
        assert_eq!(id_bajty(0xA3), vec![0xA3]);
        assert_eq!(citaj_id(&[0x1A, 0x45, 0xDF, 0xA3]), Some((0x1A45DFA3, 4)));
        assert_eq!(uint_bajty(0), vec![0]);
        assert_eq!(uint_bajty(1_000_000), vec![0x0F, 0x42, 0x40]);
        for v in [0i64, 1, -1, 127, 128, -128, -129, 32_767, -32_768, i64::MIN, i64::MAX] {
            assert_eq!(sint_z(&sint_bajty(v)), v, "{v}");
        }
        assert_eq!(sint_bajty(-1), vec![0xFF]);
        assert_eq!(sint_bajty(128), vec![0x00, 0x80]);
    }

    #[test]
    fn vypln_ma_presnu_dlzku() {
        for n in 2..300 {
            let mut b = Vec::new();
            vypln(&mut b, n);
            assert_eq!(b.len(), n, "dĺžka {n}");
            let h = citaj_hlavicku(&b, 0).unwrap();
            assert_eq!(h.id, 0xEC);
            assert_eq!(h.dlzka_hlavicky as u64 + h.dlzka.unwrap(), n as u64);
        }
    }

    #[test]
    fn prvky_a_deti() {
        let mut b = Vec::new();
        hlavny(&mut b, 0x1A45DFA3, |h| {
            uint(h, 0x4286, 1);
            retazec(h, 0x4282, "matroska");
            float(h, 0x4489, 1234.5);
            datum_unix(h, 0x4461, POCIATOK_2001_UNIX_S + 1);
        });
        let h = citaj_hlavicku(&b, 0).unwrap();
        let d = &b[h.dlzka_hlavicky..];
        let deti = deti(d, h.udaje_od());
        assert_eq!(deti.len(), 4);
        assert_eq!(uint_z(deti[0].1), 1);
        assert_eq!(deti[1].1, b"matroska");
        assert_eq!(float_z(deti[2].1), 1234.5);
        assert_eq!(sint_z(deti[3].1), 1_000_000_000);
    }
}
