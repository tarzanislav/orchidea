//! H368: `kontrola_win` – kontrola typov kódu okna pre Windows aj v Linuxe (bez prekladu pre Windows):
//! `cargo rustc -p orchidea-windows --profile check --bin orchidea -- --cfg kontrola_win`. Nič sa nelinkuje.
//! Vo Windows (MSVC) vložený manifest s moderným vzhľadom prvkov (Common Controls 6, ako SADIČ); mierku každého
//! monitora (Per-Monitor V2) zapne program sám pri štarte (`SetProcessDpiAwarenessContext`, ako Pohľad).

fn main() {
    println!("cargo::rustc-check-cfg=cfg(kontrola_win)");
    let ciel = std::env::var("TARGET").unwrap_or_default();
    if ciel.contains("windows-msvc") {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' \
             version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
}
