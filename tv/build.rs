//! **H383:** ikony počasia zo súborov `grafika/pocasie/NN-meno.png` (NN = 01–29) sa zabudujú do programu pri
//! zostavení – vygeneruje sa pole `PNG` (index NN − 1, `None` = súbor nie je; ikonu vtedy nakreslí kód). Program ich
//! zmenší raz pre každý rozmer (`tv::ikony_pocasia`), nie pri každom snímku.

use std::fmt::Write as _;
use std::path::Path;

fn main() {
    let koren = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("grafika").join("pocasie");
    println!("cargo:rerun-if-changed={}", koren.display());
    let mut subory: [Option<String>; 29] = Default::default();
    if let Ok(citac) = std::fs::read_dir(&koren) {
        for z in citac.flatten() {
            let cesta = z.path();
            println!("cargo:rerun-if-changed={}", cesta.display());
            let Some(meno) = cesta.file_name().and_then(|m| m.to_str()) else { continue };
            if !meno.ends_with(".png") {
                continue;
            }
            let Some(n) = meno.get(..2).and_then(|c| c.parse::<usize>().ok()) else { continue };
            if (1..=29).contains(&n) && meno.as_bytes().get(2) == Some(&b'-') {
                subory[n - 1] = Some(cesta.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut kod =
        String::from("/// Bajty PNG ikon počasia v poradí `IkonaPocasia::VSETKY` (vygenerované build.rs).\n");
    kod += "pub static PNG: [Option<&[u8]>; 29] = [\n";
    for s in &subory {
        match s {
            Some(c) => {
                let _ = writeln!(kod, "    Some(include_bytes!({c:?})),");
            }
            None => kod += "    None,\n",
        }
    }
    kod += "];\n";
    kod += "/// Mená zabudovaných súborov (na skúšku mien).\npub static MENA: [Option<&str>; 29] = [\n";
    for s in &subory {
        match s.as_deref().and_then(|c| Path::new(c).file_stem()).and_then(|m| m.to_str()) {
            Some(m) => {
                let _ = writeln!(kod, "    Some({m:?}),");
            }
            None => kod += "    None,\n",
        }
    }
    kod += "];\n";
    let von = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("ikony_pocasia_png.rs");
    std::fs::write(von, kod).expect("zápis ikony_pocasia_png.rs");
}
