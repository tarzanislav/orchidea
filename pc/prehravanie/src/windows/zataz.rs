// SPDX-License-Identifier: Apache-2.0
//! Spotreba procesora celého programu aj s procesmi stránky (WebView2), bez prezerania cudzích procesov.
//!
//! Program sa hneď po spustení zaradí do vlastnej skupiny (job); procesy, ktoré spustí, do nej patria tiež a systém ich
//! čas sčítava sám.

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JobObjectBasicAccountingInformation, QueryInformationJobObject,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetProcessTimes, GetThreadTimes,
};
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
    /// z toho samotný program bez procesov stránky
    pub program_s: f64,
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
            program_s: cas_programu_ns() as f64 / 1e9,
            procesov: u.ActiveProcesses,
        })
    }
}

/// Súčet času v programe a v jadre systému; systém počíta po 100 ns.
fn spolu_ns(jadro: FILETIME, program: FILETIME) -> u64 {
    [jadro, program]
        .map(|t| (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) * 100)
        .iter()
        .sum()
}

/// Čas procesora, ktorý doteraz spotreboval tento program.
pub fn cas_programu_ns() -> u64 {
    let [mut a, mut b, mut jadro, mut program] = [FILETIME::default(); 4];
    // SAFETY: výstupy sú platné premenné
    let _ = unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut jadro, &mut program) };
    spolu_ns(jadro, program)
}

/// Čas procesora, ktorý doteraz spotrebovalo toto vlákno.
pub fn cas_vlakna_ns() -> u64 {
    let [mut a, mut b, mut jadro, mut program] = [FILETIME::default(); 4];
    // SAFETY: ako vyššie
    let _ = unsafe { GetThreadTimes(GetCurrentThread(), &mut a, &mut b, &mut jadro, &mut program) };
    spolu_ns(jadro, program)
}

impl Drop for Skupina {
    fn drop(&mut self) {
        // SAFETY: vlastné platné číslo; procesy skupiny bežia ďalej
        let _ = unsafe { CloseHandle(self.0) };
    }
}
