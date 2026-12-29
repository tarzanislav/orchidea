//! Vymyslené vysielanie: súvislý prúd MPEG-TS a zoznam HLS s tromi jazykmi v samostatných prúdoch.

use super::ts::{Zapisovac, adts, h264};

pub const SEGMENTOV: u64 = 6;
const ZACIATOK: u64 = 900_000; // 10 s
/// rámec AAC v tikoch 90 kHz
const RAMEC: u64 = 1920;
/// jazyky a výplň ich rámcov
pub const JAZYKY: [(&str, u8); 3] = [("en", 0xE7), ("cs", 0xC5), ("de", 0xDE)];

fn segment(od_s: u64, sekund: u64, obraz: bool, zvuk: Option<u8>) -> Vec<u8> {
    let mut z = Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    let mut toky = Vec::new();
    if obraz {
        toky.push((0x1B, 0x100, vec![]));
    }
    if zvuk.is_some() {
        toky.push((0x0F, 0x101, vec![]));
    }
    z.pmt(0x1000, 1, &[], &toky);
    for s in od_s..od_s + sekund {
        if obraz {
            for i in 0..25 {
                let t = ZACIATOK + (s * 25 + i) * 3600;
                z.pes(0x100, 0xE0, Some(t), Some(t), i == 0, &h264(i == 0, 3000, i as u8), false);
            }
        }
        if let Some(v) = zvuk {
            for f in (s * 48_000).div_ceil(1024)..((s + 1) * 48_000).div_ceil(1024) {
                z.pes(0x101, 0xC0, Some(ZACIATOK + f * RAMEC), None, true, &adts(200, v), true);
            }
        }
    }
    z.data
}

/// Súvislý prúd s jedným zvukom.
pub fn prud(sekund: u64) -> Vec<u8> {
    segment(0, sekund, true, Some(0xAA))
}

/// Súbor zoznamu HLS podľa konca cesty; `od` = čas prvého segmentu (`RRRR-MM-DDThh:mm:ssZ`) a zoznam je ukončený.
pub fn hls(cesta: &str, od: Option<&str>) -> Option<Vec<u8>> {
    let meno = cesta.rsplit('/').next()?;
    if let Some(m) = meno.strip_suffix(".m3u8") {
        let predpona =
            if m == "obraz" { "o".to_string() } else { format!("z-{}-", m.strip_prefix("zvuk-")?) };
        let mut t =
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n".to_string();
        t += &od.map(|c| format!("#EXT-X-PROGRAM-DATE-TIME:{c}\n")).unwrap_or_default();
        for k in 0..SEGMENTOV {
            t += &format!("#EXTINF:1.000,\n/hls/{predpona}{k}.ts\n");
        }
        return Some((t + if od.is_some() { "#EXT-X-ENDLIST\n" } else { "" }).into_bytes());
    }
    let m = meno.strip_suffix(".ts")?;
    if let Some(k) = m.strip_prefix('o') {
        return Some(segment(k.parse().ok()?, 1, true, None));
    }
    let (jazyk, k) = m.strip_prefix("z-")?.split_once('-')?;
    let v = JAZYKY.iter().find(|j| j.0 == jazyk)?.1;
    Some(segment(k.parse().ok()?, 1, false, Some(v)))
}

/// Hlavný zoznam; `cesta` je priečinok jeho častí.
pub fn hlavny(cesta: &str) -> Vec<u8> {
    let mut t = String::from("#EXTM3U\n");
    for (j, _) in JAZYKY {
        let d = if j == "en" { "YES" } else { "NO" };
        t += &format!(
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"z\",LANGUAGE=\"{j}\",NAME=\"Zvuk {j}\",DEFAULT={d},AUTOSELECT=YES,CHANNELS=\"2\",URI=\"{cesta}/zvuk-{j}.m3u8\"\n"
        );
    }
    t += "#EXT-X-STREAM-INF:BANDWIDTH=2560000,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"z\"\n";
    (t + &format!("{cesta}/obraz.m3u8\n")).into_bytes()
}
