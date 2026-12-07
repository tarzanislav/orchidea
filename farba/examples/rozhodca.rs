//! Pomocník nezávislého overenia (CI): číta čísla zo štandardného vstupu, vypíše výsledky.
//!
//! `rozhodca aces` – trojice ACES2065-1 → XYZ D65 výstupu SDR (RRT + ODT pred kódovaním)
//! `rozhodca prenos <meno> <do|z>` – jednotlivé hodnoty
//! `rozhodca matica <zdroj> <ciel>` – matica lineárne RGB → RGB (Bradford), 9 čísel
//! `rozhodca icc <zdroj.icc|srgb> <ciel.icc|srgb> <zamer> <kanalov_vstup>` – 8-bitové bajty zo vstupu → výstup
//! `rozhodca planck` – teploty (K) zo vstupu → x y bodu Planckovej krivky (Kang a kol. 2002)
//! `rozhodca teplota` – teploty (K) zo vstupu → pre každú x y bieleho bodu denného svetla a 9 čísel matice
//! vyváženia bielej v lineárnom sRGB (Bradford)
//! `rozhodca bob <sirka> <vyska> <tff|bff>` – prekladané snímky yuv420p (8 b) zo vstupu → dvojnásobok progresívnych
//! snímok yuv420p (odstránenie prekladania, bob)

use orchidea_farba::prekladanie::{Rovina, bob_snimky};
use orchidea_farba::{Adaptacia, Prenos, Prevod, Priestor, Zamer, aces, primarne, teplota};
use std::io::{Read, Write};

fn prenos(m: &str) -> Prenos {
    match m {
        "srgb" => Prenos::Srgb,
        "bt709" => Prenos::Bt709,
        "pq" => Prenos::Pq,
        "hlg" => Prenos::Hlg,
        "prophoto" => Prenos::ProPhoto,
        "acescc" => Prenos::Acescc,
        "acescct" => Prenos::Acescct,
        "gama22" => Prenos::Gama(2.2),
        _ => panic!("neznámy prenos {m}"),
    }
}

fn zakladne(m: &str) -> primarne::Primarne {
    match m {
        "srgb" => primarne::SRGB,
        "bt2020" => primarne::BT2020,
        "dcip3" => primarne::DCI_P3,
        "p3" => primarne::DISPLAY_P3,
        "adobe" => primarne::ADOBE_RGB,
        "prophoto" => primarne::PROPHOTO,
        "ap0" => primarne::ACES_AP0,
        "ap1" => primarne::ACES_AP1,
        _ => panic!("neznáme základné farby {m}"),
    }
}

fn priestor(m: &str) -> Priestor {
    if m == "srgb" {
        Priestor::srgb()
    } else {
        Priestor::z_icc(&std::fs::read(m).expect("profil")).expect("profil ICC")
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut vstup = Vec::new();
    std::io::stdin().read_to_end(&mut vstup).expect("vstup");
    let cisla = || -> Vec<f64> {
        String::from_utf8_lossy(&vstup).split_whitespace().map(|s| s.parse().expect("číslo")).collect()
    };
    let mut von = std::io::BufWriter::new(std::io::stdout());
    match a[0].as_str() {
        "aces" => {
            for t in cisla().chunks_exact(3) {
                let x = aces::odt_xyz(aces::rrt([t[0], t[1], t[2]]));
                writeln!(von, "{:.9e} {:.9e} {:.9e}", x[0], x[1], x[2]).unwrap();
            }
        }
        "prenos" => {
            let p = prenos(&a[1]);
            for v in cisla() {
                let r = if a[2] == "do" { p.do_linearneho(v) } else { p.z_linearneho(v) };
                writeln!(von, "{r:.12e}").unwrap();
            }
        }
        "planck" => {
            for t in cisla() {
                let xy = teplota::planckova_krivka(t).expect("teplota mimo 1667–25 000 K");
                writeln!(von, "{:.12e} {:.12e}", xy.0, xy.1).unwrap();
            }
        }
        "teplota" => {
            for t in cisla() {
                let xy = teplota::denne_svetlo(t).expect("teplota mimo 4000–25 000 K");
                let m = teplota::vyvazenie_bielej(&primarne::SRGB, xy);
                write!(von, "{:.12e} {:.12e}", xy.0, xy.1).unwrap();
                for r in m {
                    write!(von, " {:.12e} {:.12e} {:.12e}", r[0], r[1], r[2]).unwrap();
                }
                writeln!(von).unwrap();
            }
        }
        "matica" => {
            let m = primarne::rgb_na_rgb(&zakladne(&a[1]), &zakladne(&a[2]), Adaptacia::Bradford);
            for r in m {
                writeln!(von, "{:.12e} {:.12e} {:.12e}", r[0], r[1], r[2]).unwrap();
            }
        }
        "icc" => {
            let zamer = match a[3].as_str() {
                "0" => Zamer::Percepcny,
                "2" => Zamer::Sytost,
                "3" => Zamer::AbsolutnyKolorimetricky,
                _ => Zamer::RelativnyKolorimetricky,
            };
            // voľby za počtom kanálov: „presne“ (po bodoch bez mriežky), „bpc“ (kompenzácia čierneho bodu)
            let volby = orchidea_farba::Volby { kompenzacia_ciernej: a[5..].iter().any(|x| x == "bpc") };
            let p = Prevod::s_volbami(&priestor(&a[1]), &priestor(&a[2]), zamer, volby).expect("prevod");
            let k: usize = a[4].parse().unwrap();
            let o = if a[5..].iter().any(|x| x == "presne") {
                // presne po bodoch (bez mriežky), zaokrúhlené na 8 bitov
                let mut o = Vec::new();
                let mut b = vec![0.0; p.vystupov()];
                for t in vstup.chunks_exact(k) {
                    let v: Vec<f64> = t.iter().map(|&x| x as f64 / 255.0).collect();
                    p.bod(&v, &mut b);
                    o.extend(b.iter().map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8));
                }
                o
            } else {
                p.preved_u8(&vstup, k, p.vystupov()).expect("prevod bajtov")
            };
            von.write_all(&o).unwrap();
        }
        "bob" => {
            let (w, h): (usize, usize) = (a[1].parse().expect("šírka"), a[2].parse().expect("výška"));
            let horne_skor = a[3] == "tff";
            let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
            let velkost = w * h + 2 * cw * ch;
            for s in vstup.chunks_exact(velkost) {
                let (y, uv) = s.split_at(w * h);
                let (u, v) = uv.split_at(cw * ch);
                let roviny = [
                    Rovina { vzorky: y, sirka: w, vyska: h, krok: w },
                    Rovina { vzorky: u, sirka: cw, vyska: ch, krok: cw },
                    Rovina { vzorky: v, sirka: cw, vyska: ch, krok: cw },
                ];
                for snimka in bob_snimky(&roviny, horne_skor) {
                    for r in snimka {
                        von.write_all(&r).unwrap();
                    }
                }
            }
        }
        _ => panic!("neznámy režim"),
    }
}
