//! Na Windows: údaje o programe v `orchidea.exe` (Vlastnosti › Podrobnosti – názov, výrobca, verzia, licencia),
//! moderný vzhľad systémových okien a bežné práva používateľa (bez žiadosti o práva správcu).
//!
//! Program bez údajov o sebe je pre antivírusy aj pre človeka „neznámy súbor“ (28. 12. 2026 ho antivírus vlastníka
//! zmazal pri prvom sťahovaní). Zdroj `VERSIONINFO` skladá vlastný kód podľa opisu štruktúr v dokumentácii Windows
//! (VS_VERSIONINFO, formát súboru `.res`) – bez cudzích nástrojov; linker `.res` pripojí sám.

use std::path::PathBuf;

/// UTF-16 LE zakončené nulou.
fn text(t: &str) -> Vec<u8> {
    t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// Zarovnanie na 4 bajty.
fn zarovnaj(v: &mut Vec<u8>) {
    while v.len() % 4 != 0 {
        v.push(0);
    }
}

/// Blok `VERSIONINFO`: dĺžka, dĺžka hodnoty, druh (1 = text), kľúč, hodnota, deti.
fn blok(kluc: &str, dlzka_hodnoty: usize, textovy: bool, hodnota: &[u8], deti: &[Vec<u8>]) -> Vec<u8> {
    let mut v = vec![0u8; 2];
    v.extend((dlzka_hodnoty as u16).to_le_bytes());
    v.extend(u16::from(textovy).to_le_bytes());
    v.extend(text(kluc));
    zarovnaj(&mut v);
    v.extend(hodnota);
    for d in deti {
        zarovnaj(&mut v);
        v.extend(d);
    }
    let n = v.len() as u16;
    v[..2].copy_from_slice(&n.to_le_bytes());
    v
}

/// Údaje o programe (VS_VERSIONINFO) verzie `cisla`.
fn verzia(cisla: [u16; 4], texty: &[(&str, &str)]) -> Vec<u8> {
    let hore = (u32::from(cisla[0]) << 16) | u32::from(cisla[1]);
    let dole = (u32::from(cisla[2]) << 16) | u32::from(cisla[3]);
    // podpis, verzia štruktúry, verzia súboru a výrobku, maska a príznaky, systém (NT, Windows), druh (program), …
    let pevne: Vec<u8> =
        [0xFEEF_04BD, 0x0001_0000, hore, dole, hore, dole, 0x3F, 0, 0x0004_0004, 1, 0, 0, 0]
            .iter()
            .flat_map(|x: &u32| x.to_le_bytes())
            .collect();
    let retazce: Vec<Vec<u8>> = texty
        .iter()
        .map(|(k, h)| blok(k, h.encode_utf16().count() + 1, true, &text(h), &[]))
        .collect();
    // slovenčina 0x041B, Unicode 1200 (0x04B0)
    let tabulka = blok("041B04B0", 0, true, &[], &retazce);
    let sfi = blok("StringFileInfo", 0, true, &[], &[tabulka]);
    let preklad = blok("Translation", 4, false, &[0x1B, 0x04, 0xB0, 0x04], &[]);
    let vfi = blok("VarFileInfo", 0, true, &[], &[preklad]);
    blok("VS_VERSION_INFO", pevne.len(), false, &pevne, &[sfi, vfi])
}

/// Súbor `.res`: prázdny úvodný zdroj a zdroj druhu 16 (RT_VERSION) s menom 1.
fn res(udaje: &[u8]) -> Vec<u8> {
    let zdroj = |druh: u16, meno: u16, jazyk: u16, d: &[u8]| {
        let mut v = Vec::new();
        v.extend((d.len() as u32).to_le_bytes());
        v.extend(32u32.to_le_bytes());
        for x in [0xFFFF, druh, 0xFFFF, meno] {
            v.extend(u16::to_le_bytes(x));
        }
        v.extend(0u32.to_le_bytes());
        v.extend(if druh == 0 { 0u16 } else { 0x30 }.to_le_bytes());
        v.extend(jazyk.to_le_bytes());
        v.extend([0u8; 8]);
        v.extend(d);
        zarovnaj(&mut v);
        v
    };
    let mut v = zdroj(0, 0, 0, &[]);
    v.extend(zdroj(16, 1, 0x041B, udaje));
    v
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let v = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let mut cisla = [0u16; 4];
    for (c, t) in cisla.iter_mut().zip(v.split('.')) {
        *c = t.parse().unwrap_or(0);
    }
    let udaje = verzia(
        cisla,
        &[
            ("CompanyName", "Projekt ORCHIDEA"),
            ("FileDescription", "ORCHIDEA – televízia, filmy a sťahovanie"),
            ("FileVersion", &v),
            ("InternalName", "orchidea"),
            ("LegalCopyright", "Projekt ORCHIDEA, licencia Apache 2.0"),
            ("OriginalFilename", "orchidea.exe"),
            ("ProductName", "ORCHIDEA"),
            ("ProductVersion", &v),
            ("Comments", "https://github.com/tarzanislav/orchidea"),
        ],
    );
    let subor = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default()).join("orchidea.res");
    if let Err(e) = std::fs::write(&subor, res(&udaje)) {
        println!("cargo:warning=údaje o programe sa nepodarilo zapísať: {e}");
        return;
    }
    if std::env::var("TARGET").unwrap_or_default().contains("windows-msvc") {
        println!("cargo:rustc-link-arg-bins={}", subor.display());
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:level='asInvoker'");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' \
             version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
}
