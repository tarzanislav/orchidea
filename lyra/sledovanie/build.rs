//! Meno pre zavádzač (soname) `libmpv.so.2` – aplikácia a jej doplnok ju načítajú namiesto libmpv Debianu.

fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if matches!(os.as_str(), "linux" | "android") {
        println!("cargo:rustc-link-arg-cdylib=-Wl,-soname,libmpv.so.2");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
