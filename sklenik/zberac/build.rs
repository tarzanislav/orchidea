//! Na Windows: moderný vzhľad prvkov okna zberača (Common Controls 6 – Windows 10 a 11) a bežné práva
//! používateľa (bez žiadosti o práva správcu) – manifest v programe, rovnako ako ORCHIDEA Zapisovač.

fn main() {
    let ciel = std::env::var("TARGET").unwrap_or_default();
    if ciel.contains("windows-msvc") {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:level='asInvoker'");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' \
             version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
}
