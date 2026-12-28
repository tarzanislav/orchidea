// SPDX-License-Identifier: Apache-2.0
//! **Skúška prehrávača** – človek vyberie film zo svojho počítača a program ho prehrá pod priehľadnou stránkou.
//!
//! Nič neposiela, nič nesťahuje a názov ani obsah filmu nikam nezapisuje.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod dialog;
#[cfg(windows)]
mod okno;
#[cfg(windows)]
mod samo;

#[cfg(windows)]
fn main() {
    okno::spusti();
}

#[cfg(not(windows))]
fn main() {
    println!("Skúška prehrávania je len pre Windows.");
}
