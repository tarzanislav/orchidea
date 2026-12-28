// SPDX-License-Identifier: Apache-2.0
//! Spotreba procesora celého programu aj s procesmi stránky (WebView2), bez prezerania cudzích procesov.
//!
//! Program sa hneď po spustení zaradí do vlastnej skupiny (job); procesy, ktoré spustí, do nej patria tiež a systém ich
//! čas sčítava sám.

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JobObjectBasicAccountingInformation, QueryInformationJobObject,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::core::{PCWSTR, Result};

pub struct Skupina(HANDLE);

// SAFETY: číslo objektu jadra smie používať ktorékoľvek vlákno procesu
unsafe impl Send for Skupina {}
// SAFETY: ako vyššie; čítanie súčtu nič nemení
unsafe impl Sync for Skupina {}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Spotreba {
    /// čas procesora všetkých procesov skupiny spolu, v sekundách
    pub procesor_s: f64,
    /// koľko procesov skupiny práve beží
    pub procesov: u32,
}

impl Skupina {
    /// Založí skupinu a zaradí do nej tento program. Volať pred vytvorením okna so stránkou.
    pub fn nova() -> Result<Self> {
        // SAFETY: nepomenovaná skupina bez zvláštnych práv; vlastný proces do nej smie vstúpiť (Windows 8+ aj vnorene)
        unsafe {
            let s = Self(CreateJobObjectW(None, PCWSTR::null())?);
            AssignProcessToJobObject(s.0, GetCurrentProcess())?;
            Ok(s)
        }
    }

    pub fn spotreba(&self) -> Result<Spotreba> {
        let mut u = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: veľkosť zodpovedá štruktúre, ktorá žije počas volania
        unsafe {
            QueryInformationJobObject(
                Some(self.0),
                JobObjectBasicAccountingInformation,
                (&raw mut u).cast(),
                size_of_val(&u) as u32,
                None,
            )?;
        }
        // systém počíta po 100 ns
        Ok(Spotreba {
            procesor_s: (u.TotalUserTime + u.TotalKernelTime) as f64 / 1e7,
            procesov: u.ActiveProcesses,
        })
    }
}

impl Drop for Skupina {
    fn drop(&mut self) {
        // SAFETY: vlastné platné číslo; procesy skupiny bežia ďalej
        let _ = unsafe { CloseHandle(self.0) };
    }
}
