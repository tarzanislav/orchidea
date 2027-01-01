//! H505 – náhrada programu `gh` pre skúšku `PODPISAT-DOMACE.bat` bez siete (CI vo Windows, Wine). Len skúšky.
//!
//! Preklad: `rustc nastroje/windows/gh_nahrada.rs -o gh.exe`. Priečinok `%GH_NAHRADA%` má `behy\<balík>\…` (súbory behu
//! CI), `vydania\<značka>\…` (súbory vydania) a `commit.txt` (celý odtlačok). Nahratie je kópia do vydania.

use std::fs;
use std::path::{Path, PathBuf};

fn kopiruj(z: &Path, kam: &Path) {
    fs::create_dir_all(kam).unwrap();
    for s in fs::read_dir(z).unwrap().flatten() {
        let ciel = kam.join(s.file_name());
        if s.path().is_dir() {
            kopiruj(&s.path(), &ciel);
        } else {
            fs::copy(s.path(), &ciel).unwrap();
        }
    }
}

fn main() {
    let koren = PathBuf::from(std::env::var_os("GH_NAHRADA").expect("GH_NAHRADA"));
    let a: Vec<String> = std::env::args().skip(1).collect();
    let za = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned().unwrap_or_default();
    let slovo = |i: usize| a.get(i).map_or("", String::as_str);
    let sha = fs::read_to_string(koren.join("commit.txt")).unwrap().trim().to_string();
    let vydanie = koren.join("vydania").join(slovo(2));
    let kod = match (slovo(0), slovo(1)) {
        ("auth", "status") => 0,
        ("api", _) | ("run", "view") => {
            println!("{sha}");
            0
        }
        ("release", "view") if vydanie.is_dir() => {
            println!("{sha}");
            0
        }
        ("run", "list") => {
            assert_eq!((za("--commit"), za("--branch"), za("--event")), (sha, "main".into(), "push".into()));
            println!("42");
            0
        }
        ("run", "download") if koren.join("behy").join(za("-n")).is_dir() => {
            kopiruj(&koren.join("behy").join(za("-n")), Path::new(&za("-D")));
            0
        }
        ("release", "download") => {
            let kam = PathBuf::from(za("-D"));
            let vzory = || a.windows(2).filter(|d| d[0] == "-p").map(|d| d[1].as_str());
            let patri = |meno: &str| {
                vzory().any(|v| match v.split_once('*') {
                    Some((od, po)) => meno.starts_with(od) && meno.ends_with(po),
                    None => meno == v,
                })
            };
            fs::create_dir_all(&kam).unwrap();
            let mut n = 0;
            for s in fs::read_dir(&vydanie).unwrap().flatten() {
                let meno = s.file_name().to_string_lossy().to_string();
                if patri(&meno) {
                    fs::copy(s.path(), kam.join(&meno)).unwrap();
                    n += 1;
                }
            }
            i32::from(n == 0)
        }
        ("release", "upload") => {
            let subor = PathBuf::from(slovo(3));
            fs::copy(&subor, vydanie.join(subor.file_name().unwrap())).unwrap();
            0
        }
        _ => 1,
    };
    std::process::exit(kod);
}
