fn main() {
    // mimo Windows sa prekladajú len výpočty a ich skúšky
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        tauri_build::build();
    }
}
