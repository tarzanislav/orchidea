// SPDX-License-Identifier: Apache-2.0
//! Kým hrá obraz, počítač nemá zhasnúť obrazovku ani zaspať.

use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};

/// Platí pre volajúce vlákno; keď skončí, systém sa vráti k svojim nastaveniam sám.
pub fn obrazovka(nechat_svietit: bool) {
    let chcem =
        if nechat_svietit { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
    // SAFETY: jednoduchá žiadosť systému bez ukazovateľov
    unsafe { SetThreadExecutionState(chcem) };
}
