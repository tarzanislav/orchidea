//! Súbory s umelým zvukom a vlastnými značkami pre skúšky LÝRY.

const VZOR_FLAC: &[u8] = include_bytes!("../../../../media/tests/data/stereo16_lpc.flac");

/// Súbor FLAC s vlastnými značkami a obrázkom; zvuk je zo skúšobného súboru.
pub fn flac(znacky: &[(&str, &str)], obrazok: Option<&[u8]>) -> Vec<u8> {
    let blok = |druh: u8, telo: &[u8]| {
        let mut v = (telo.len() as u32).to_be_bytes().to_vec();
        v[0] = druh;
        v.extend_from_slice(telo);
        v
    };
    // ktorá časť vzoru je zvuk
    let mut p = 4;
    loop {
        let n = u32::from_be_bytes([0, VZOR_FLAC[p + 1], VZOR_FLAC[p + 2], VZOR_FLAC[p + 3]]) as usize;
        let posledny = VZOR_FLAC[p] & 0x80 != 0;
        p += 4 + n;
        if posledny {
            break;
        }
    }
    let mut v = b"fLaC".to_vec();
    v.extend(blok(0, &VZOR_FLAC[8..42]));
    if let Some(o) = obrazok {
        let mut t = 3u32.to_be_bytes().to_vec();
        for x in [&b"image/jpeg"[..], b""] {
            t.extend((x.len() as u32).to_be_bytes());
            t.extend(x);
        }
        t.extend([0; 16]);
        t.extend((o.len() as u32).to_be_bytes());
        t.extend(o);
        v.extend(blok(6, &t));
    }
    let mut t = 0u32.to_le_bytes().to_vec();
    t.extend((znacky.len() as u32).to_le_bytes());
    for (k, h) in znacky {
        let z = format!("{k}={h}");
        t.extend((z.len() as u32).to_le_bytes());
        t.extend(z.as_bytes());
    }
    v.extend(blok(4 | 0x80, &t));
    v.extend(&VZOR_FLAC[p..]);
    v
}

/// MP3 so stálym tokom 128 kb/s a značkou ID3v2.3 s textami v Latin-1.
pub fn mp3(texty: &[(&[u8; 4], &[u8])], ramcov: usize) -> Vec<u8> {
    let mut telo = Vec::new();
    for (id, t) in texty {
        telo.extend(*id);
        telo.extend((t.len() as u32 + 1).to_be_bytes());
        telo.extend([0, 0, 0]);
        telo.extend(*t);
    }
    let n = telo.len() as u32;
    let mut v = b"ID3\x03\0\0".to_vec();
    v.extend([(n >> 21) as u8 & 0x7F, (n >> 14) as u8 & 0x7F, (n >> 7) as u8 & 0x7F, n as u8 & 0x7F]);
    v.extend(telo);
    for _ in 0..ramcov {
        let mut r = vec![0u8; 417];
        r[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0]);
        v.extend(r);
    }
    v
}
