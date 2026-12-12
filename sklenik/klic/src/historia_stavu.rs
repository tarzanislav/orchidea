//! **H242 (vlastník 12. 12. 2026 11:07) – minútová história teploty a vyťaženia** pre obrazovku Stav krabičky.
//!
//! Kruhová vyrovnávacia pamäť v RAM: [`VZORIEK`] = 24 h × 60 minútových vzoriek (u16 teplota a u16 vyťaženie –
//! 5,6 KiB). **Plní ju to, čo teplotu už meria – krok tepelného strážcu v procese 1** ([`HistoriaStavu::krok`]):
//! žiadne nové vlákno ani časovač; vzorka minúty = priemer krokov strážcu v nej. Pri novej vzorke (raz za
//! minútu) proces 1 zapíše celé okno do [`SUBOR`] v `/run` (tmpfs – len pamäť, ~6 KiB, premenovaním – čitateľ
//! nikdy nevidí polovicu). Domov (`klic --tv`) ho prečíta len pri otvorení obrazovky Stav krabičky a potom
//! najviac raz za 10 s, kým je otvorená ([`z_bajtov`]); po zatvorení nič nebeží.
//!
//! Do denníka nejde nič (história je len na obrazovku).

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

/// História v pamäti (`/run`) – zapíše proces 1, číta Domov.
pub const SUBOR: &str = "/run/sklenik/stav-historia";
/// Najviac vzoriek (24 h po minúte).
pub const VZORIEK: usize = 24 * 60;
/// Dĺžka jednej vzorky.
pub const MINUTA: Duration = Duration::from_secs(60);
/// Značka a verzia formátu súboru.
const ZNACKA: &[u8; 4] = b"SKH1";
/// Chýbajúca hodnota.
const ZIADNA: u16 = u16::MAX;

/// Teplota (°C) do u16: stotiny stupňa od −50 °C (rozsah −50 až 605 °C); mimo alebo neznáma = [`ZIADNA`].
fn kod_teploty(t: Option<f64>) -> u16 {
    match t.filter(|t| t.is_finite()) {
        Some(t) => ((t + 50.0) * 100.0).round().clamp(0.0, (ZIADNA - 1) as f64) as u16,
        None => ZIADNA,
    }
}

fn teplota_z_kodu(k: u16) -> Option<f32> {
    (k != ZIADNA).then(|| k as f32 / 100.0 - 50.0)
}

/// Vyťaženie 0–1 do u16 (desaťtisíciny).
fn kod_vytazenia(v: Option<f64>) -> u16 {
    match v.filter(|v| v.is_finite()) {
        Some(v) => (v.clamp(0.0, 1.0) * 10_000.0).round() as u16,
        None => ZIADNA,
    }
}

fn vytazenie_z_kodu(k: u16) -> Option<f32> {
    (k != ZIADNA).then(|| k as f32 / 10_000.0)
}

/// Kruhová vyrovnávacia pamäť minútových vzoriek a súčty bežiacej minúty.
#[derive(Debug, Clone)]
pub struct HistoriaStavu {
    teploty: Vec<u16>,
    vytazenia: Vec<u16>,
    /// index najstaršej vzorky
    zaciatok: usize,
    pocet: usize,
    /// začiatok bežiacej minúty
    minuta_od: Option<Instant>,
    sucet_t: (f64, u32),
    sucet_v: (f64, u32),
}

impl Default for HistoriaStavu {
    fn default() -> Self {
        Self::nova()
    }
}

impl HistoriaStavu {
    pub fn nova() -> HistoriaStavu {
        HistoriaStavu {
            teploty: vec![ZIADNA; VZORIEK],
            vytazenia: vec![ZIADNA; VZORIEK],
            zaciatok: 0,
            pocet: 0,
            minuta_od: None,
            sucet_t: (0.0, 0),
            sucet_v: (0.0, 0),
        }
    }

    /// Počet vzoriek v pamäti.
    #[cfg(test)]
    pub fn pocet(&self) -> usize {
        self.pocet
    }

    /// **Krok strážcu** (každú 1–4 s): teplota a vyťaženie sa pripočítajú k bežiacej minúte; po minúte sa jej
    /// priemer uloží ako vzorka (minúta bez platnej teploty = medzera). Vráti `true`, keď pribudla vzorka.
    pub fn krok(&mut self, teraz: Instant, teplota: Option<f64>, vytazenie: Option<f64>) -> bool {
        let od = *self.minuta_od.get_or_insert(teraz);
        if let Some(t) = teplota.filter(|t| t.is_finite()) {
            self.sucet_t.0 += t;
            self.sucet_t.1 += 1;
        }
        if let Some(v) = vytazenie.filter(|v| v.is_finite()) {
            self.sucet_v.0 += v;
            self.sucet_v.1 += 1;
        }
        if teraz.saturating_duration_since(od) < MINUTA {
            return false;
        }
        let priemer = |s: (f64, u32)| (s.1 > 0).then(|| s.0 / s.1 as f64);
        self.pridaj(priemer(self.sucet_t), priemer(self.sucet_v));
        self.sucet_t = (0.0, 0);
        self.sucet_v = (0.0, 0);
        // ďalšia minúta od teraz (po dlhšom spánku slučky sa nedobiehajú prázdne minúty)
        self.minuta_od = Some(teraz);
        true
    }

    /// Pridá minútovú vzorku (najstaršia vypadne po 24 h).
    pub fn pridaj(&mut self, teplota: Option<f64>, vytazenie: Option<f64>) {
        let i = (self.zaciatok + self.pocet) % VZORIEK;
        self.teploty[i] = kod_teploty(teplota);
        self.vytazenia[i] = kod_vytazenia(vytazenie);
        if self.pocet < VZORIEK {
            self.pocet += 1;
        } else {
            self.zaciatok = (self.zaciatok + 1) % VZORIEK;
        }
    }

    /// Súbor: značka, počet (u16 LE), potom dvojice (teplota, vyťaženie) u16 LE od najstaršej.
    pub fn do_bajtov(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(6 + 4 * self.pocet);
        b.extend_from_slice(ZNACKA);
        b.extend_from_slice(&(self.pocet as u16).to_le_bytes());
        for n in 0..self.pocet {
            let i = (self.zaciatok + n) % VZORIEK;
            b.extend_from_slice(&self.teploty[i].to_le_bytes());
            b.extend_from_slice(&self.vytazenia[i].to_le_bytes());
        }
        b
    }

    /// Zapíše históriu do `cesta` (nový súbor a premenovanie – čitateľ nevidí polovicu).
    pub fn zapis(&self, cesta: &Path) -> std::io::Result<()> {
        if let Some(p) = cesta.parent() {
            std::fs::create_dir_all(p)?;
        }
        let novy = cesta.with_extension("novy");
        let mut f = std::fs::File::create(&novy)?;
        f.write_all(&self.do_bajtov())?;
        drop(f);
        std::fs::rename(&novy, cesta)
    }
}

/// Minútové vzorky teploty (°C) a vyťaženia (0–1) od najstaršej; `None` = vzorka chýba.
pub type Vzorky = (Vec<Option<f32>>, Vec<Option<f32>>);

/// Minútové vzorky teploty a vyťaženia od najstaršej (Domov); poškodený súbor = `None`.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn z_bajtov(b: &[u8]) -> Option<Vzorky> {
    if b.len() < 6 || &b[..4] != ZNACKA {
        return None;
    }
    let n = u16::from_le_bytes([b[4], b[5]]) as usize;
    if n > VZORIEK || b.len() != 6 + 4 * n {
        return None;
    }
    let u = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let teploty = (0..n).map(|k| teplota_z_kodu(u(6 + 4 * k))).collect();
    let vytazenia = (0..n).map(|k| vytazenie_z_kodu(u(8 + 4 * k))).collect();
    Some((teploty, vytazenia))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn minutove_vzorky_z_krokov_strazcu() {
        let mut h = HistoriaStavu::nova();
        let t0 = Instant::now();
        // prvá minúta: kroky po 4 s, teplota 50 a 52, vyťaženie 0,1 a 0,3
        let mut nove = 0;
        for i in 0..=15 {
            let t = if i % 2 == 0 { 50.0 } else { 52.0 };
            let v = if i % 2 == 0 { 0.1 } else { 0.3 };
            if h.krok(t0 + Duration::from_secs(4 * i), Some(t), Some(v)) {
                nove += 1;
            }
        }
        assert_eq!(nove, 1);
        assert_eq!(h.pocet(), 1);
        let (t, v) = z_bajtov(&h.do_bajtov()).unwrap();
        assert!((t[0].unwrap() - 51.0).abs() < 0.2, "{t:?}");
        assert!((v[0].unwrap() - 0.2).abs() < 0.02, "{v:?}");
        // minúta bez teploty (snímač zlyhal) = medzera
        let mut s = t0 + Duration::from_secs(60);
        for _ in 0..16 {
            s += Duration::from_secs(4);
            h.krok(s, None, Some(0.5));
        }
        let (t, v) = z_bajtov(&h.do_bajtov()).unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!(t[1], None);
        assert!((v[1].unwrap() - 0.5).abs() < 1e-3);
    }

    #[test]
    fn kruh_24_hodin_a_poskodeny_subor() {
        let mut h = HistoriaStavu::nova();
        for i in 0..VZORIEK + 100 {
            h.pridaj(Some(i as f64 / 100.0), Some(1.5));
        }
        assert_eq!(h.pocet(), VZORIEK);
        let b = h.do_bajtov();
        assert_eq!(b.len(), 6 + 4 * VZORIEK);
        let (t, v) = z_bajtov(&b).unwrap();
        // najstaršia = 100. vzorka, najnovšia posledná; vyťaženie orezané na 1
        assert!((t[0].unwrap() - 1.0).abs() < 0.01, "{:?}", t[0]);
        assert!((t[VZORIEK - 1].unwrap() - (VZORIEK + 99) as f32 / 100.0).abs() < 0.01);
        assert!(v.iter().all(|x| *x == Some(1.0)));
        // extrémne hodnoty sa uložia orezané, NaN = medzera
        let mut h = HistoriaStavu::nova();
        h.pridaj(Some(-80.0), None);
        h.pridaj(Some(f64::NAN), Some(f64::NAN));
        h.pridaj(Some(9999.0), Some(-1.0));
        let (t, v) = z_bajtov(&h.do_bajtov()).unwrap();
        assert_eq!(t[0], Some(-50.0));
        assert_eq!(t[1], None);
        assert!(t[2].unwrap() > 600.0);
        assert_eq!(v, vec![None, None, Some(0.0)]);
        // poškodené
        assert!(z_bajtov(b"SKH1").is_none());
        assert!(z_bajtov(b"XXXX\x01\x00\x00\x00\x00\x00").is_none());
        assert!(z_bajtov(b"SKH1\x02\x00\x00\x00\x00\x00").is_none());
        assert_eq!(z_bajtov(b"SKH1\x00\x00"), Some((vec![], vec![])));
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok na WASI nie je")]
    fn zapis_premenovanim() {
        let d = std::env::temp_dir().join(format!("h242-historia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let c = d.join("stav-historia");
        let mut h = HistoriaStavu::nova();
        h.pridaj(Some(48.0), Some(0.25));
        h.zapis(&c).unwrap();
        let (t, v) = z_bajtov(&std::fs::read(&c).unwrap()).unwrap();
        assert_eq!((t.len(), v.len()), (1, 1));
        assert!(!c.with_extension("novy").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
