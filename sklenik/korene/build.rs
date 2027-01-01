//! H505: skúška skutočného podpisu vydavateľa sa zapne, keď je v repozitári jeho vzorka (`cfg(vzorka_podpisu)`).

fn main() {
    let d = "tests/vzory/podpis-vydavatela";
    println!("cargo::rustc-check-cfg=cfg(vzorka_podpisu)");
    println!("cargo::rerun-if-changed={d}");
    if ["popis.txt", "popis.podpis"].iter().all(|s| std::path::Path::new(d).join(s).is_file()) {
        println!("cargo::rustc-cfg=vzorka_podpisu");
    }
}
