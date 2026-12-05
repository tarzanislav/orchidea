//! Skúšobný súbor obrazových titulkov Blu-ray (PGS, SUP) vlastným kodérom podľa verejného opisu a jeho vykreslenie
//! naším dekodérom – pre nezávislého rozhodcu FFmpeg v CI (`formaty/nastroje/pgs_rozhodca.py`).
//!
//! Použitie: `pgs_vzorka <výstup.sup> <náš_bt709.rgb> <náš_bt601.rgb>` – súbor SUP (1920 × 1080, jedna skupina
//! zobrazenia od 0 s do 2 s) a obraz 1920 × 1080 RGB 8 b na čiernom podklade s maticou BT.709 a BT.601.

use orchidea_formaty::pgs::{DekoderPgs, END, ODS, PCS, PDS, WDS, segmenty_sup, ycbcr_na_argb};

/// Paleta: (číslo, Y, Cr, Cb, priehľadnosť). Sivé (Cb = Cr = 128) nezávisia od matice, farebné áno.
const PALETA: [(u8, u8, u8, u8, u8); 8] = [
    (1, 235, 128, 128, 255),
    (2, 16, 128, 128, 160),
    (3, 126, 128, 128, 96),
    (4, 63, 240, 102, 255),
    (5, 173, 42, 42, 255),
    (6, 32, 118, 240, 255),
    (7, 219, 138, 16, 255),
    (8, 180, 128, 128, 40),
];

fn obrazok(w: usize, h: usize) -> Vec<u8> {
    (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            if x < 4 || y < 4 || x >= w - 4 || y >= h - 4 {
                2
            } else if y < h / 2 {
                [1, 3, 8, 0][(x / 60) % 4]
            } else {
                [4, 5, 6, 7][(x / 60) % 4]
            }
        })
        .collect()
}

fn rle(ind: &[u8], w: usize) -> Vec<u8> {
    let mut v = Vec::new();
    for r in ind.chunks(w) {
        let mut i = 0;
        while i < r.len() {
            let c = r[i];
            let mut n = 1;
            while i + n < r.len() && r[i + n] == c && n < 16383 {
                n += 1;
            }
            match (c, n) {
                (0, n) if n < 64 => v.extend([0, n as u8]),
                (0, n) => v.extend([0, 0x40 | (n >> 8) as u8, n as u8]),
                (c, 1) => v.push(c),
                (c, 2) => v.extend([c, c]),
                (c, n) if n < 64 => v.extend([0, 0x80 | n as u8, c]),
                (c, n) => v.extend([0, 0xC0 | (n >> 8) as u8, n as u8, c]),
            }
            i += n;
        }
        v.extend([0, 0]);
    }
    v
}

fn seg(druh: u8, pts_90k: u32, data: &[u8]) -> Vec<u8> {
    let mut v = b"PG".to_vec();
    v.extend(pts_90k.to_be_bytes());
    v.extend(0u32.to_be_bytes());
    v.push(druh);
    v.extend((data.len() as u16).to_be_bytes());
    v.extend(data);
    v
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 4 {
        eprintln!("použitie: pgs_vzorka <výstup.sup> <náš_bt709.rgb> <náš_bt601.rgb>");
        std::process::exit(2);
    }
    let (w, h, x, y) = (480u16, 120u16, 720u16, 880u16);
    let data = rle(&obrazok(w as usize, h as usize), w as usize);
    let mut pcs = Vec::new();
    for c in [1920u16, 1080] {
        pcs.extend(c.to_be_bytes());
    }
    pcs.extend([0x10, 0, 1, 0x80, 0, 0, 1, 0, 0, 0, 0]);
    pcs.extend(x.to_be_bytes());
    pcs.extend(y.to_be_bytes());
    let mut wds = vec![1, 0];
    for c in [x, y, w, h] {
        wds.extend(c.to_be_bytes());
    }
    let mut pds = vec![0, 0];
    for (i, yy, cr, cb, al) in PALETA {
        pds.extend([i, yy, cr, cb, al]);
    }
    let mut ods = vec![0, 0, 0, 0xC0];
    ods.extend(&((data.len() + 4) as u32).to_be_bytes()[1..]);
    ods.extend(w.to_be_bytes());
    ods.extend(h.to_be_bytes());
    ods.extend(&data);
    let mut sup = Vec::new();
    for (druh, d) in [(PCS, &pcs), (WDS, &wds), (PDS, &pds), (ODS, &ods), (END, &Vec::new())] {
        sup.extend(seg(druh, 0, d));
    }
    // zmazanie po 2 s
    let mut zmaz = Vec::new();
    for c in [1920u16, 1080] {
        zmaz.extend(c.to_be_bytes());
    }
    zmaz.extend([0x10, 0, 2, 0x00, 0, 0, 0]);
    sup.extend(seg(PCS, 180_000, &zmaz));
    sup.extend(seg(END, 180_000, &[]));
    std::fs::write(&a[1], &sup).expect("zápis SUP");
    // náš dekodér: BT.709 (video 1080 riadkov), pre porovnanie aj BT.601 (paleta prepočítaná rovnako)
    let mut d = DekoderPgs::novy();
    let mut z = None;
    for s in segmenty_sup(&sup).expect("SUP") {
        if let Some(q) = d.segment(s.druh, s.data, s.pts_90k as u64 / 90).expect("PGS") {
            z.get_or_insert(q);
        }
    }
    let z = z.expect("zobrazenie");
    let indexy = obrazok(w as usize, h as usize);
    for (subor, bt709) in [(&a[2], true), (&a[3], false)] {
        let mut rgb = vec![0u8; 1920 * 1080 * 3];
        for o in &z.obrazky {
            for r in 0..o.vyska as usize {
                for s in 0..o.sirka as usize {
                    let mut c = o.argb[r * o.sirka as usize + s];
                    if !bt709 {
                        // tá istá farba palety s maticou BT.601
                        let i = indexy[r * w as usize + s];
                        if let Some(&(_, yy, cr, cb, al)) = PALETA.iter().find(|p| p.0 == i) {
                            c = ycbcr_na_argb(yy, cb, cr, al, false);
                        }
                    }
                    let al = c >> 24;
                    let i = ((o.y as usize + r) * 1920 + o.x as usize + s) * 3;
                    for (k, sh) in [16, 8, 0].into_iter().enumerate() {
                        rgb[i + k] = (((c >> sh) & 0xFF) * al / 255) as u8;
                    }
                }
            }
        }
        std::fs::write(subor, rgb).expect("zápis RGB");
    }
}
