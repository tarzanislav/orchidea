//! Strih MKV proti nezávislému rozhodcovi (ffmpeg, ffprobe): snímky, zvuk aj titulky po strihu sú tie isté a na
//! rovnakom mieste voči sebe. Film je vymyslený, vyrobí ho ffmpeg.
#![cfg(not(target_family = "wasm"))]

use lyra_stiahnutie::strih::{Priebeh, SkutocnyUsek, SuhrnStrihu, Usek, strihaj};
use orchidea_media::zdroj::SuborovyZdroj;
use std::path::{Path, PathBuf};
use std::process::Command;

fn spusti(program: &str, a: &[&str]) -> String {
    let o = Command::new(program).args(a).output().unwrap();
    assert!(o.status.success(), "{program}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

/// 60 s, 25 snímok/s, otvorené skupiny po 2 s so snímkami B, dva zvuky a titulok „c. N“ v čase 4N + 1 až 4N + 3 s.
fn film(d: &Path, (meno, enkoder, format, navyse): (&str, &str, &str, &str)) -> PathBuf {
    let parametre = if enkoder == "libx265" { "-x265-params" } else { "-x264-params" };
    let cas = |s: u32| format!("00:00:{s:02},000");
    let srt: String = (0..15)
        .map(|n| format!("{}\n{} --> {}\nc. {n}\n\n", n + 1, cas(4 * n + 1), cas(4 * n + 3)))
        .collect();
    let (titulky, film) = (d.join("t.srt"), d.join(format!("{meno}.mkv")));
    std::fs::write(&titulky, srt).unwrap();
    let volby = [
        "-c:v",
        enkoder,
        "-pix_fmt",
        format,
        parametre,
        &format!("keyint=50:min-keyint=50:open-gop=1:{navyse}"),
    ]
    .map(String::from);
    let vstup = ["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25:duration=60"];
    let zvuky = [
        "-f",
        "lavfi",
        "-i",
        "sine=440:duration=60",
        "-f",
        "lavfi",
        "-i",
        "sine=880:duration=60",
        "-i",
        titulky.to_str().unwrap(),
        "-map",
        "0:v",
        "-map",
        "1:a",
        "-map",
        "2:a",
        "-map",
        "3:s",
        "-c:a",
        "aac",
        "-c:s",
        "srt",
        "-metadata",
        "title=Vymyslený film",
        "-metadata:s:a:0",
        "language=slk",
        "-metadata:s:a:1",
        "language=eng",
        "-metadata:s:s:0",
        "language=ces",
        "-preset",
        "ultrafast",
    ];
    let mut a: Vec<&str> = vstup.to_vec();
    a.extend(zvuky);
    a.extend(volby.iter().map(String::as_str));
    a.push(film.to_str().unwrap());
    spusti("ffmpeg", &a);
    film
}

fn strih(film: &Path, useky: &[(i64, i64)]) -> (PathBuf, SuhrnStrihu) {
    let kam = film.with_extension("strih.mkv");
    let useky: Vec<_> = useky.iter().map(|&(od_ms, do_ms)| Usek { od_ms, do_ms }).collect();
    let vystup = std::fs::File::create(&kam).unwrap();
    let (_, s) = strihaj(SuborovyZdroj::otvor(film).unwrap(), vystup, &useky, &Priebeh::default()).unwrap();
    (kam, s)
}

/// Odtlačok každej snímky po dekódovaní.
fn snimky(f: &Path) -> Vec<String> {
    let t =
        spusti("ffmpeg", &["-v", "error", "-i", f.to_str().unwrap(), "-map", "0:v", "-f", "framemd5", "-"]);
    t.lines().filter(|r| !r.starts_with('#')).map(|r| r.rsplit(',').next().unwrap().trim().into()).collect()
}

/// (začiatok, koniec, text) titulkov v ms od prvej snímky obrazu.
fn titulky(f: &Path) -> Vec<(i64, i64, String)> {
    let casy = |stopa: &str| -> Vec<(i64, i64)> {
        let polia = "packet=pts_time,duration_time";
        let a = ["-v", "error", "-select_streams", stopa, "-show_entries", polia, "-of", "csv=p=0"];
        let t = spusti("ffprobe", &[&a[..], &[f.to_str().unwrap()]].concat());
        let ms = |x: &str| (x.parse::<f64>().unwrap() * 1000.0).round() as i64;
        t.lines()
            .filter_map(|r| r.split_once(','))
            .map(|(a, b)| (ms(a), ms(b.trim_end_matches(','))))
            .collect()
    };
    let obraz = casy("v:0").iter().map(|c| c.0).min().unwrap();
    let t = spusti("ffmpeg", &["-v", "error", "-i", f.to_str().unwrap(), "-map", "0:s", "-f", "srt", "-"]);
    let texty = t.lines().filter(|r| r.starts_with("c. "));
    casy("s:0").iter().zip(texty).map(|(c, t)| (c.0 - obraz, c.0 + c.1 - obraz, t.to_string())).collect()
}

/// Titulky, ktoré má nový súbor mať, spočítané z pôvodných a zo skutočných úsekov.
fn cakane(p: &[(i64, i64, String)], useky: &[SkutocnyUsek]) -> Vec<(i64, i64, String)> {
    let v = useky.iter().flat_map(|u| {
        p.iter().filter(|t| t.0 < u.do_ms && t.1 > u.od_ms).map(|t| {
            let posun = u.na_ms - u.od_ms;
            (t.0.max(u.od_ms) + posun, t.1.min(u.do_ms) + posun, t.2.clone())
        })
    });
    v.collect()
}

#[test]
#[ignore = "potrebuje ffmpeg a ffprobe"]
fn strih_podla_nezavisleho_rozhodcu() {
    let d = std::env::temp_dir().join(format!("orchidea-strih-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let filmy = [
        ("hevc", "libx265", "yuv420p", "bframes=4:log-level=none"),
        (
            "hevc-rezy-10b",
            "libx265",
            "yuv420p10le",
            "bframes=8:b-pyramid=1:rc-lookahead=20:slices=3:ctu=16:log-level=none",
        ),
        ("hevc-bez-b", "libx265", "yuv420p", "bframes=0:ref=4:log-level=none"),
        ("h264", "libx264", "yuv420p", "bframes=4"),
    ];
    for z in filmy {
        let kodek = z.0;
        let hevc = kodek != "h264";
        let f = film(&d, z);
        let (povodne, povodne_t) = (snimky(&f), titulky(&f));
        let mut skusky = vec![vec![(13_340, 45_600)], vec![(10_000, 20_000)], vec![(0, 60_000)]];
        if hevc {
            skusky.push(vec![(0, 9_000), (21_100, 33_333), (50_000, 90_000)]);
            skusky.push((0..20).map(|i| (i * 2_840 + 120, i * 2_840 + 1_480)).collect());
        }
        for useky in skusky {
            let (n, s) = strih(&f, &useky);
            assert_eq!(s.useky.len(), useky.len());
            // obraz: presne tie isté snímky, žiadna navyše, žiadna pokazená
            let ma: Vec<String> = (s.useky.iter())
                .flat_map(|u| povodne[(u.od_ms / 40) as usize..(u.do_ms / 40) as usize].to_vec())
                .collect();
            let je = snimky(&n);
            let zle = je.iter().zip(&ma).position(|(a, b)| a != b);
            assert!(je == ma, "{kodek} {useky:?}: snímok {} z {}, iná {zle:?}, {s:?}", je.len(), ma.len());
            for (u, z) in s.useky.iter().zip(&useky) {
                let (od, po) = (z.0 - u.od_ms, z.1.min(60_000) - u.do_ms);
                // HEVC na snímku presne, inak od kľúčovej snímky a najviac o pár snímok skôr
                assert!(
                    if hevc { od.abs() <= 20 } else { (0..=2_000).contains(&od) },
                    "začiatok {u:?} {z:?}"
                );
                assert!(if hevc { po.abs() <= 20 } else { (0..=240).contains(&po) }, "koniec {u:?} {z:?}");
            }
            // titulky na tom istom mieste voči obrazu
            assert_eq!(titulky(&n), cakane(&povodne_t, &s.useky), "{kodek} {useky:?}");
            // popis stôp a názov ostali, zvuky sú rovnako dlhé ako obraz
            let i = spusti(
                "ffprobe",
                &[
                    "-v",
                    "error",
                    "-show_entries",
                    "stream=codec_type:stream_tags=language:format_tags=title",
                    "-of",
                    "csv=p=0",
                    n.to_str().unwrap(),
                ],
            );
            assert_eq!(
                i.split_whitespace().collect::<Vec<_>>().join(" "),
                "video audio,slo audio,eng subtitle,cze Vymyslený film"
            );
            for a in ["a:0", "a:1"] {
                let t = spusti(
                    "ffprobe",
                    &[
                        "-v",
                        "error",
                        "-select_streams",
                        a,
                        "-show_entries",
                        "packet=pts_time",
                        "-of",
                        "csv=p=0",
                        n.to_str().unwrap(),
                    ],
                );
                let c: Vec<f64> = t.lines().filter_map(|r| r.trim_end_matches(',').parse().ok()).collect();
                assert!(
                    c[0] < 0.12 && c.windows(2).all(|x| x[1] > x[0] && x[1] - x[0] < 0.15),
                    "diera vo zvuku"
                );
                assert!(
                    (c[c.len() - 1] * 1000.0 - s.trvanie_ms as f64).abs() < 80.0,
                    "{} {}",
                    c[c.len() - 1],
                    s.trvanie_ms
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}
