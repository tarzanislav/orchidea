//! Prednačítanie riadkov referencie do vyrovnávacej pamäte – len rada pamäťovému systému, výsledok dekódovania
//! nemení. Cortex-A53 (RPi 3 B+) je in-order: pri čítaní oblasti bloku po riadkoch čaká na každý chýbajúci riadok
//! vyrovnávacej pamäte zvlášť; rady PRFM pre celú oblasť vopred nechajú pamäť načítavať viac riadkov naraz
//! (meranie RPi 3 B+ 29. 11. 2026: +2 až +4 % pri 8 bitoch). Spoločné pre 8 aj 10 bitov (typ vzorky `T`).
//! Na aarch64 jediné `unsafe` mimo modulu `neon`: inštrukcia PRFM.

#![cfg_attr(target_arch = "aarch64", allow(unsafe_code))]

/// Prednačítanie je na tejto architektúre (inak sú funkcie prázdne).
pub(crate) const MA: bool = cfg!(target_arch = "aarch64");

/// Veľkosť riadka vyrovnávacej pamäte (Cortex-A53/A55/A72/A76: 64 B).
const RIADOK_VP: usize = 64;

/// PRFM PLDL1KEEP (alebo PLDL2KEEP – pokus, `crate::pokus`) na adresu `p`.
#[inline(always)]
fn prfm<T>(p: *const T, l2: bool) {
    #[cfg(target_arch = "aarch64")]
    // SAFETY: PRFM je len rada pamäťovému systému – nečíta do registra, nemení pamäť ani príznaky a nevyvolá
    // výnimku ani pri neplatnej adrese (ARM ARM, C6.2.248).
    unsafe {
        if l2 {
            core::arch::asm!("prfm pldl2keep, [{0}]", in(reg) p, options(nostack, preserves_flags, readonly))
        } else {
            core::arch::asm!("prfm pldl1keep, [{0}]", in(reg) p, options(nostack, preserves_flags, readonly))
        }
    };
    #[cfg(not(target_arch = "aarch64"))]
    let _ = (p, l2);
}

/// Všetky riadky vyrovnávacej pamäte, ktoré zasahuje rez `r`.
#[inline(always)]
fn rez<T>(r: &[T]) {
    let Some(posledny) = r.last() else { return };
    let a = r.as_ptr();
    let (od, po) = (a as usize / RIADOK_VP, posledny as *const T as usize / RIADOK_VP);
    let l2 = crate::pokus::do_l2();
    for i in 0..=po - od {
        prfm(a.wrapping_byte_add(i * RIADOK_VP), l2);
    }
}

/// Prednačíta `riadkov` riadkov po `dlzka` vzoriek od stĺpca `od` z pásu `data` s krokom `krok`.
#[inline]
pub(crate) fn pas<T>(data: &[T], krok: usize, od: usize, dlzka: usize, riadkov: usize) {
    if !MA || dlzka == 0 || riadkov == 0 {
        return;
    }
    assert!((riadkov - 1) * krok + od + dlzka <= data.len());
    for j in 0..riadkov {
        rez(&data[j * krok + od..j * krok + od + dlzka]);
    }
}

/// Prednačíta prvých `dlzka` vzoriek každého riadka (alebo celý riadok, ak je kratší).
#[inline]
pub(crate) fn riadky<T>(riadky: &[&[T]], dlzka: usize) {
    if !MA {
        return;
    }
    for r in riadky {
        rez(&r[..dlzka.min(r.len())]);
    }
}
