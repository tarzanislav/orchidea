//! Pokusné varianty pre porovnanie A/B priamo na doske (`hevc_meranie --varianty`). Serverový behúň CI nie je
//! Cortex-A53, preto niektoré rozhodnutia (napr. prednačítanie z pamäte) rozhodne len meranie na RPi 3 B+;
//! s variantmi sa dá v jednom meraní porovnať viac možností striedavo (rovnaká teplota a takt).
//!
//! Predvolený variant 0 je vždy doterajšie správanie; každý variant je bitovo rovnaký (mení len rýchlosť).
//!
//! **Otvorené pokusy** (claude/hevc-riadky.md):
//! - **v1 – súbežné riadky CTB v obraze** (od 3. 12., riadky.rs, A #21 7381612069): 2 vlákna riadkov na obraz a
//!   `n / 2` súbežných obrazov pri `n` vláknach. Na 03 RPi 3 B+ bez zisku (Main 10 −2 až −5 %), meria sa ešte na
//!   01 a 05.
//! - **v2 – filtre po CTB** (od 4. 12., A #21 7403645591): odblokovanie a SAO hneď po CTB (oneskorenie 1, resp.
//!   2 CTB), kým sú vzorky vo vyrovnávacej pamäti, nie po celom riadku CTB. (Do 4. 12. bolo v2 = 3 vlákna riadkov
//!   na obraz – všade pomalšie, zrušené.)
//! - **v3 – len odblokovanie po CTB** (od 4. 12.): SAO po celých riadkoch ako v0 (výstup sa vynuluje a zapíše
//!   naraz) – simulácia vyrovnávacej pamäte ukázala pri v2 viac chýbaní pri zápise výstupu. Na 03 4. 12.: v3
//!   21,3 obr./s, v0 20,8, v1 20,6, v2 19,7 (film1080_10b, 4 vlákna).
//! - **v4 – SAO v páse a zverejnenie pásu bez kópie** (od 5. 12., A #21 7409702309): ako v3, ale SAO po riadkoch
//!   priamo v pracovnom páse (riadkové vyrovnávače) a pás sa zverejní bez kópie do vynulovaného výstupu; pamäť
//!   pásov uvoľnených obrazov sa recykluje. Počítadlá na 03: pri 4 vláknach rovnaká práca, takty +48 % – čakanie
//!   na pamäť; v simulácii tvorí kopírovanie pásu do výstupu 37 % chýbaní LL.
//!
//! Predvolené ostáva v0, kým meranie na 03 (štart ≤ 45 °C) neukáže zisk.
//!
//! **Uzavreté pokusy (03 RPi 3 B+ kovový chladič, 6 vlákien, striedavé behy):**
//! - prednačítanie riadkov referencie (30. 11., E #21 7302960707): pri čítaní do L1 najlepšie (predvolené),
//!   vopred do L1 o 1–2 % horšie, bez prednačítania o 1,5–3 % horšie, do L2 horšie,
//! - SAO po riadkoch vzoriek naprieč obrazom bez vynulovania pásu (1.–2. 12., A #21 7348662104): +0,2 obr./s
//!   (≈ +0,8 %, v rozptyle) – zlepšenie nedokázané, odstránené 2. 12.

use std::sync::atomic::{AtomicU8, Ordering};

/// Počet zmysluplných variantov súčasného pokusu (0 … POCET − 1); `hevc_meranie --varianty` ostatné preskočí –
/// riadok merania na doske môže ostať rovnaký a nové behy sa nemerajú zbytočne (chladný systém).
pub const POCET: u8 = 5;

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
