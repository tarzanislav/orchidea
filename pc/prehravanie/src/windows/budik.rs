// SPDX-License-Identifier: Apache-2.0
//! Čakanie vlákna prehrávača: zobudí ho príkaz, dekodér alebo presný čas.

use super::grafika::Grafika;
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D11::ID3D11Device4;
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateEventW, CreateWaitableTimerExW, INFINITE, SetEvent,
    SetWaitableTimer, TIMER_ALL_ACCESS, WaitForMultipleObjects,
};
use windows::core::{Interface, Result};

struct Drzadlo(HANDLE);

// SAFETY: objekty jadra systému sa smú používať z ktoréhokoľvek vlákna
unsafe impl Send for Drzadlo {}
// SAFETY: ako vyššie
unsafe impl Sync for Drzadlo {}

impl Drop for Drzadlo {
    fn drop(&mut self) {
        // SAFETY: vlastný objekt, zatvára sa raz
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Zvonček, ktorým sa vlákno zobudí. Kópia zvoní na to isté.
#[derive(Clone)]
pub struct Zvonec(Arc<Drzadlo>);

impl Zvonec {
    pub fn novy() -> Result<Self> {
        // SAFETY: nepomenovaná udalosť, ktorá sa po prebudení sama vypne
        Ok(Self(Arc::new(Drzadlo(unsafe { CreateEventW(None, false, false, None)? }))))
    }

    pub fn zazvon(&self) {
        // SAFETY: platná udalosť
        let _ = unsafe { SetEvent(self.0.0) };
    }
}

/// Kým žije, systém pri strate grafickej karty zazvoní.
pub struct HlasenieStraty {
    zariadenie: ID3D11Device4,
    cislo: u32,
    /// udalosť musí prežiť prihlásenie
    _zvonec: Zvonec,
}

impl Zvonec {
    /// Zazvoní aj vtedy, keď karta zmizne (reštart ovládača, odpojenie).
    pub fn pri_strate(&self, g: &Grafika) -> Result<HlasenieStraty> {
        let zariadenie: ID3D11Device4 = g.zariadenie.cast()?;
        // SAFETY: platná udalosť; odhlási sa v Drop
        let cislo = unsafe { zariadenie.RegisterDeviceRemovedEvent(self.0.0)? };
        Ok(HlasenieStraty { zariadenie, cislo, _zvonec: self.clone() })
    }
}

impl Drop for HlasenieStraty {
    fn drop(&mut self) {
        // SAFETY: číslo z úspešného prihlásenia, odhlasuje sa raz
        unsafe { self.zariadenie.UnregisterDeviceRemoved(self.cislo) };
    }
}

pub struct Budik {
    zvonec: Zvonec,
    casovac: Drzadlo,
}

/// Čo vlákno zobudilo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prebudenie {
    Zvonec,
    /// nastal čas z `o`
    Cas,
}

impl Budik {
    pub fn novy(zvonec: Zvonec) -> Result<Self> {
        let prava = TIMER_ALL_ACCESS.0;
        // SAFETY: nepomenovaný časovač; staršie Windows presný nepoznajú, potom obyčajný
        let casovac = unsafe {
            CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, prava)
                .or_else(|_| CreateWaitableTimerExW(None, None, 0, prava))?
        };
        Ok(Self { zvonec, casovac: Drzadlo(casovac) })
    }

    /// Spí, kým nezazvoní zvonček alebo neprejde čas `o`; `None` = len zvonček.
    pub fn spi(&self, o: Option<Duration>) -> Prebudenie {
        let v = [self.zvonec.0.0, self.casovac.0];
        // SAFETY: oba objekty sú platné; záporný čas znamená odteraz
        unsafe {
            let n = match o {
                Some(d) => {
                    let stoviek = i64::try_from(d.as_nanos() / 100).unwrap_or(i64::MAX).max(1);
                    if SetWaitableTimer(self.casovac.0, &-stoviek, 0, None, None, false).is_err() {
                        std::thread::sleep(d.min(Duration::from_millis(10)));
                        return Prebudenie::Cas;
                    }
                    2
                }
                None => 1,
            };
            if WaitForMultipleObjects(&v[..n], false, INFINITE) == WAIT_OBJECT_0 {
                Prebudenie::Zvonec
            } else {
                Prebudenie::Cas
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;
    use std::time::Instant;

    #[test]
    fn zobudi_cas_aj_zvonec() {
        let z = Zvonec::novy().unwrap();
        let b = Budik::novy(z.clone()).unwrap();
        let od = Instant::now();
        assert_eq!(b.spi(Some(Duration::from_millis(30))), Prebudenie::Cas);
        assert!(od.elapsed() >= Duration::from_millis(29), "{:?}", od.elapsed());
        z.zazvon();
        assert_eq!(b.spi(None), Prebudenie::Zvonec, "zazvonenie pred spánkom sa nestratí");
        assert_eq!(b.spi(Some(Duration::from_millis(5))), Prebudenie::Cas, "a platí len raz");
        let z2 = z.clone();
        let v = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            z2.zazvon();
        });
        assert_eq!(b.spi(Some(Duration::from_secs(10))), Prebudenie::Zvonec);
        v.join().unwrap();
    }
}
