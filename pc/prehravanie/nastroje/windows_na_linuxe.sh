#!/bin/bash
# Preklad, clippy a skúšky pre Windows priamo na Linuxe (Ubuntu 24.04), bez čakania na CI.
#
#   ./windows_na_linuxe.sh priprav              raz: prekladač 1.97, mingw, Wine a zdrojový kód štandardnej knižnice
#   ./windows_na_linuxe.sh cargo build --release   cargo s cieľom Windows (build, clippy, test --no-run)
#   ./windows_na_linuxe.sh wine program.exe     spustí program vo Wine
#
# Hotovú knižnicu pre Windows prostredie nevie stiahnuť (static.rust-lang.org je zavretý), preto sa zostaví zo zdrojového
# kódu. Balík rust-src z Ubuntu má časť pre Windows vyňatú, treba pôvodný z GitHubu.
# Wine 9 nemá WebView2, DirectComposition ani čakaciu reťaz snímok: okno a obraz overí len CI, zvuk a výpočty aj Wine.
set -euo pipefail
R=/usr/lib/rust-1.97
D="${ORCHIDEA_WIN:-$HOME/orchidea-win}"

case "${1:-}" in
priprav)
  apt-get update -qq
  DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    rustc-1.97 cargo-1.97 rust-1.97-src rust-1.97-clippy gcc-mingw-w64-x86-64 wine wine64
  mkdir -p "$D"
  v="$("$R/bin/rustc" --version | cut -d' ' -f2)"
  [ -d "$D/rust" ] || git clone --depth 1 --filter=blob:none --sparse -b "$v" https://github.com/rust-lang/rust "$D/rust"
  git -C "$D/rust" sparse-checkout set library
  git -C "$D/rust" submodule update --init --depth 1 library/backtrace
  ln -sfn "$D/rust" "$R/lib/rustlib/src/rust"
  ;;
cargo)
  shift
  prikaz="$1"
  shift
  unset RUSTUP_TOOLCHAIN
  export PATH="$R/bin:$PATH" RUSTC="$R/bin/rustc" RUSTC_BOOTSTRAP=1 CARGO_INCREMENTAL=0
  export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
  exec cargo "$prikaz" --target x86_64-pc-windows-gnu -Zbuild-std=std,panic_abort,panic_unwind "$@"
  ;;
wine)
  shift
  # čisté prostredie: nastavenia pamäte z pracovného prostredia Wine zhodia
  exec env -i HOME="$HOME" PATH=/usr/bin:/bin DISPLAY="${DISPLAY:-}" WINEPREFIX="$D/wine" WINEDEBUG=-all \
    PULSE_SERVER="${PULSE_SERVER:-}" /usr/lib/wine/wine64 "$@"
  ;;
*)
  sed -n '2,12p' "$0"
  exit 1
  ;;
esac
