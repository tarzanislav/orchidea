//! Pokusné varianty pre porovnanie A/B priamo na doske (`hevc_meranie --varianty`). Serverový behúň CI nie je
//! Cortex-A53, preto niektoré rozhodnutia (napr. prednačítanie z pamäte) rozhodne len meranie na RPi 3 B+;
//! s variantmi sa dá v jednom meraní porovnať viac možností striedavo (rovnaká teplota a takt).
//!
//! Predvolený variant 0 je vždy doterajšie správanie; každý variant je bitovo rovnaký (mení len rýchlosť).
//!
//! **Otvorený pokus (od 3. 12.): súbežné riadky CTB v obraze** (riadky.rs, claude/hevc-riadky.md krok 2c, A #21
//! 7381612069). Variant v ≥ 1 = v + 1 vlákien riadkov na obraz a `n / (v + 1)` súbežných obrazov pri `n`
//! vláknach (napr. 6 vlákien: v0 = 6 obrazov × 1, v1 = 3 × 2, v2 = 2 × 3). Predvolené ostáva v0, kým meranie na
//! 03 RPi 3 B+ (štart ≤ 45 °C) neukáže zisk.
//!
//! **Uzavreté pokusy (03 RPi 3 B+ kovový chladič, 6 vlákien, striedavé behy):**
//! - prednačítanie riadkov referencie (30. 11., E #21 7302960707): pri čítaní do L1 najlepšie (predvolené),
//!   vopred do L1 o 1–2 % horšie, bez prednačítania o 1,5–3 % horšie, do L2 horšie,
//! - SAO po riadkoch vzoriek naprieč obrazom bez vynulovania pásu (1.–2. 12., A #21 7348662104): +0,2 obr./s
//!   (≈ +0,8 %, v rozptyle) – zlepšenie nedokázané, odstránené 2. 12.

use std::sync::atomic::{AtomicU8, Ordering};

/// Počet zmysluplných variantov súčasného pokusu (0 … POCET − 1); `hevc_meranie --varianty` ostatné preskočí –
/// riadok merania na doske môže ostať rovnaký a nové behy sa nemerajú zbytočne (chladný systém).
pub const POCET: u8 = 3;

static VARIANT: AtomicU8 = AtomicU8::new(0);

/// Nastaví variant pre všetky ďalšie dekódovania (celý proces; len na meranie).
pub fn nastav(v: u8) {
    VARIANT.store(v, Ordering::Relaxed);
}

/// Aktuálny variant.
#[inline(always)]
pub fn variant() -> u8 {
    VARIANT.load(Ordering::Relaxed)
}
