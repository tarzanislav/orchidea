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
//! - **v3 – doterajšie filtre po riadkoch CTB** (do 5. 12. predvolené v0): odblokovanie aj SAO až po celom riadku
//!   CTB. **Od 5. 12. je predvolené (v0) odblokovanie po CTB a SAO po riadkoch** (do 5. 12. pokus v3; A #21
//!   7433229480) – na 03 4. 12.: 21,3 obr./s oproti 20,8 (film1080_10b, 4 vlákna), menej taktov aj doplnení L2.
//!   Pri porovnaní so záznamami pred 5. 12. sú v0 a v3 vymenené.
//! - **Od 5. 12. večer je predvolené (v0) SAO priamo v páse a zverejnenie pásu bez kópie** (do 5. 12. pokus v4;
//!   A #21 7444532823): odblokovanie po CTB, SAO po riadkoch priamo v pracovnom páse (riadkové vyrovnávače), pás
//!   sa zverejní bez kópie do vynulovaného výstupu, pamäť pásov uvoľnených obrazov sa recykluje. Na 03
//!   (film1080_10b, 4 vlákna) 25,9 obr./s oproti 21,2 – takty −17 %, doplnenia L2 −18 %, inštrukcie rovnaké.
//!   Podmienka A: 8 bitov nesmie byť na 03 pomalšie ako v4 (inak sa predvolené vráti).
//! - **v4 – SAO po riadkoch do nového výstupu** (predvolené v0 5. 12. 11:35 – 21:30): odblokovanie po CTB, SAO
//!   celého riadka CTB do vynulovaného pásu výstupu. **Pri porovnaní so záznamami pred 5. 12. 21:30 sú v0 a v4
//!   vymenené.**
//!
//! Predvolené sa mení len po meraní na 03 (štart ≤ 45 °C) a so súhlasom A.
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
