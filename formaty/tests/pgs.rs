//! Obrazové titulky Blu-ray (PGS): vlastný kodér skúšobných segmentov podľa verejného opisu (vzory RLE, polia
//! PCS, WDS, PDS, ODS, END) → dekodér: body, farby BT.709 a BT.601, výrez, okno, objekt v dvoch kusoch, epocha,
//! zmazanie, zmena palety, poškodené dáta bez pádu.

use orchidea_formaty::pgs::{
    DekoderPgs, END, ODS, PCS, PDS, WDS, Zobrazenie, dekoduj_rle, segmenty_bloku, segmenty_sup, ycbcr_na_argb,
};

/// RLE podľa opisu: jeden bod nenulovej farby, behy farby 0 a farby C (krátke a dlhé), koniec riadku.
fn rle(indexy: &[u8], sirka: usize) -> Vec<u8> {
    let mut v = Vec::new();
    for riadok in indexy.chunks(sirka) {
        let mut i = 0;
        while i < riadok.len() {
            let c = riadok[i];
            let mut n = 1;
            while i + n < riadok.len() && riadok[i + n] == c && n < 16383 {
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

/// Objekt zloženia: id, okno, x, y, výrez.
type ObjektPcs = (u16, u8, u16, u16, Option<[u16; 4]>);

/// PCS: video, číslo zloženia, stav, paleta, objekty.
fn pcs(video: (u16, u16), stav: u8, paleta: u8, objekty: &[ObjektPcs]) -> Vec<u8> {
    let mut d = Vec::new();
    d.extend(video.0.to_be_bytes());
    d.extend(video.1.to_be_bytes());
    d.push(0x10);
    d.extend(1u16.to_be_bytes());
    d.push(stav);
    d.push(0);
    d.push(paleta);
    d.push(objekty.len() as u8);
    for &(id, okno, x, y, vyrez) in objekty {
        d.extend(id.to_be_bytes());
        d.push(okno);
        d.push(if vyrez.is_some() { 0x40 } else { 0 });
        d.extend(x.to_be_bytes());
        d.extend(y.to_be_bytes());
        if let Some(v) = vyrez {
            for c in v {
                d.extend(c.to_be_bytes());
            }
        }
    }
    d
}

fn wds(okna: &[(u8, u16, u16, u16, u16)]) -> Vec<u8> {
    let mut d = vec![okna.len() as u8];
    for &(id, x, y, w, h) in okna {
        d.push(id);
        for c in [x, y, w, h] {
            d.extend(c.to_be_bytes());
        }
    }
    d
}

/// PDS: (číslo, Y, Cr, Cb, priehľadnosť) – poradie podľa opisu.
fn pds(id: u8, farby: &[(u8, u8, u8, u8, u8)]) -> Vec<u8> {
    let mut d = vec![id, 0];
    for &(i, y, cr, cb, a) in farby {
        d.extend([i, y, cr, cb, a]);
    }
    d
}

/// ODS v `kusov` kusoch (prvý s dĺžkou a rozmerom, ďalšie len s dátami).
fn ods(id: u16, sirka: u16, vyska: u16, data: &[u8], kusov: usize) -> Vec<Vec<u8>> {
    let dlzka = data.len() + 4;
    let mut kusy: Vec<&[u8]> = data.chunks(data.len().div_ceil(kusov).max(1)).collect();
    if kusy.is_empty() {
        kusy.push(&[]);
    }
    kusy.iter()
        .enumerate()
        .map(|(k, kus)| {
            let mut d = id.to_be_bytes().to_vec();
            d.push(0);
            let poradie = (if k == 0 { 0x80 } else { 0 }) | (if k + 1 == kusy.len() { 0x40 } else { 0 });
            d.push(poradie);
            if k == 0 {
                d.extend(&(dlzka as u32).to_be_bytes()[1..]);
                d.extend(sirka.to_be_bytes());
                d.extend(vyska.to_be_bytes());
            }
            d.extend(*kus);
            d
        })
        .collect()
}

/// Skúšobný obrázok: rám farby 2, vnútri farba 1, v strede priehľadný pruh dlhší ako 64 bodov.
fn obrazok(w: usize, h: usize) -> Vec<u8> {
    let mut v = vec![1u8; w * h];
    for y in 0..h {
        for x in 0..w {
            if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                v[y * w + x] = 2;
            } else if y == h / 2 && (20..w - 20).contains(&x) {
                v[y * w + x] = 0;
            }
        }
    }
    v
}

const BIELA: (u8, u8, u8, u8, u8) = (1, 235, 128, 128, 255);
const POLO_CIERNA: (u8, u8, u8, u8, u8) = (2, 16, 128, 128, 128);

fn dekoduj_sup(sup: &[u8]) -> Vec<Zobrazenie> {
    let mut d = DekoderPgs::novy();
    segmenty_sup(sup)
        .unwrap()
        .into_iter()
        .filter_map(|s| d.segment(s.druh, s.data, s.pts_90k as u64 / 90).unwrap())
        .collect()
}

#[test]
fn farby_bt709_a_bt601() {
    // biela a čierna obmedzeného rozsahu
    assert_eq!(ycbcr_na_argb(235, 128, 128, 255, true), 0xFFFF_FFFF);
    assert_eq!(ycbcr_na_argb(16, 128, 128, 0, false), 0x0000_0000);
    // červená: BT.709 (Y 63, Cb 102, Cr 240), BT.601 (Y 81, Cb 90, Cr 240) – zložky do 2/255
    for (y, cb, cr, bt709) in [(63, 102, 240, true), (81, 90, 240, false)] {
        let c = ycbcr_na_argb(y, cb, cr, 255, bt709);
        let (r, g, b) = ((c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF);
        assert!(r >= 253 && g <= 2 && b <= 2, "{c:08x} {bt709}");
    }
}

#[test]
fn rle_vzory_opisu() {
    let w = 300;
    let i = obrazok(w, 40);
    assert_eq!(dekoduj_rle(&rle(&i, w), w, 40).unwrap(), i);
    // krátky riadok sa doplní farbou 0, chýbajúce riadky ostanú 0
    let d = dekoduj_rle(&[5, 5, 0, 0], 4, 2).unwrap();
    assert_eq!(d, vec![5, 5, 0, 0, 0, 0, 0, 0]);
    // dlhý beh farby 0 a farby C
    let d = dekoduj_rle(&[0, 0x40 | 1, 0x2C, 0, 0xC0 | 1, 0x00, 7, 0, 0], 600, 1).unwrap();
    assert!(
        d[..300].iter().all(|&c| c == 0)
            && d[300..556].iter().all(|&c| c == 7)
            && d[556..].iter().all(|&c| c == 0)
    );
    assert!(dekoduj_rle(&[], 0, 1).is_err() && dekoduj_rle(&[], 5000, 1).is_err());
}

#[test]
fn skupina_zobrazenia_okno_vyrez_a_kusy() {
    let (w, h) = (300u16, 40u16);
    let ind = obrazok(w as usize, h as usize);
    let data = rle(&ind, w as usize);
    let mut sup = Vec::new();
    sup.extend(seg(PCS, 90_000, &pcs((1920, 1080), 0x80, 0, &[(0, 0, 810, 950, None)])));
    sup.extend(seg(WDS, 90_000, &wds(&[(0, 810, 950, 300, 40)])));
    sup.extend(seg(PDS, 90_000, &pds(0, &[BIELA, POLO_CIERNA])));
    for k in ods(0, w, h, &data, 3) {
        sup.extend(seg(ODS, 90_000, &k));
    }
    sup.extend(seg(END, 90_000, &[]));
    // zmazanie: Normal bez objektov
    sup.extend(seg(PCS, 360_000, &pcs((1920, 1080), 0x00, 0, &[])));
    sup.extend(seg(END, 360_000, &[]));
    let z = dekoduj_sup(&sup);
    assert_eq!(z.len(), 2);
    assert_eq!((z[0].pts_ms, z[0].video), (1000, (1920, 1080)));
    let o = &z[0].obrazky[0];
    assert_eq!((o.x, o.y, o.sirka, o.vyska), (810, 950, 300, 40));
    assert_eq!(o.argb[0], 0x80_00_00_00 | ycbcr_na_argb(16, 128, 128, 128, true) & 0xFF_FFFF);
    assert_eq!(o.argb[300 + 41], 0xFFFF_FFFF);
    assert_eq!(o.argb[20 * 300 + 150] >> 24, 0, "priehľadný pruh");
    assert!(z[1].obrazky.is_empty() && z[1].pts_ms == 4000);

    // výrez (časť objektu) a orezanie menším oknom
    let mut sup = Vec::new();
    sup.extend(seg(PCS, 0, &pcs((1920, 1080), 0x80, 0, &[(7, 1, 100, 200, Some([10, 5, 50, 20]))])));
    sup.extend(seg(WDS, 0, &wds(&[(1, 100, 200, 30, 20)])));
    sup.extend(seg(PDS, 0, &pds(0, &[BIELA, POLO_CIERNA])));
    for k in ods(7, w, h, &data, 1) {
        sup.extend(seg(ODS, 0, &k));
    }
    sup.extend(seg(END, 0, &[]));
    let z = dekoduj_sup(&sup);
    let o = &z[0].obrazky[0];
    assert_eq!((o.x, o.y, o.sirka, o.vyska), (100, 200, 30, 20));
    // bod (0, 0) výrezu je bod (10, 5) objektu – vnútri, biely
    assert_eq!(o.argb[0], 0xFFFF_FFFF);
    // riadok 15 výrezu = riadok 20 objektu = priehľadný pruh od x 20
    assert_eq!(o.argb[15 * 30 + 12] >> 24, 0);
}

#[test]
fn zmena_palety_a_bloky_bez_hlavicky() {
    let ind = obrazok(80, 20);
    let data = rle(&ind, 80);
    let mut d = DekoderPgs::novy();
    let mut blok = Vec::new();
    let mut pridaj = |druh: u8, x: &[u8]| {
        blok.push(druh);
        blok.extend((x.len() as u16).to_be_bytes());
        blok.extend(x);
    };
    pridaj(PCS, &pcs((720, 576), 0x80, 0, &[(0, 0, 10, 500, None)]));
    pridaj(PDS, &pds(0, &[BIELA]));
    for k in ods(0, 80, 20, &data, 2) {
        pridaj(ODS, &k);
    }
    pridaj(END, &[]);
    let mut zobr = Vec::new();
    for (druh, x) in segmenty_bloku(&blok).unwrap() {
        zobr.extend(d.segment(druh, x, 500).unwrap());
    }
    // SD video: BT.601; farba 2 v palete nie je → priehľadná
    assert_eq!(zobr[0].obrazky[0].argb[0] >> 24, 0);
    assert_eq!(zobr[0].obrazky[0].argb[81], ycbcr_na_argb(235, 128, 128, 255, false));
    // len nová paleta (bez objektov) – ten istý obrázok inou farbou (prechod)
    d.segment(PCS, &pcs((720, 576), 0x00, 0, &[(0, 0, 10, 500, None)]), 900).unwrap();
    d.segment(PDS, &pds(0, &[(1, 235, 128, 128, 64)]), 900).unwrap();
    let z = d.segment(END, &[], 900).unwrap().unwrap();
    assert_eq!(z.obrazky[0].argb[81] >> 24, 64);
    // nová epocha zmaže objekty: zloženie so starým objektom nič neukáže
    d.segment(PCS, &pcs((720, 576), 0x80, 0, &[(0, 0, 10, 500, None)]), 1500).unwrap();
    assert!(d.segment(END, &[], 1500).unwrap().unwrap().obrazky.is_empty());
}

#[test]
fn poskodene_data_bez_padu() {
    // náhodné bajty (vlastný generátor) aj orezané platné segmenty: chyba alebo prázdne zobrazenie, nikdy pád
    let mut x = 0x2545_F491u32;
    let mut nahodne = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    let ind = obrazok(64, 16);
    let platne = rle(&ind, 64);
    for k in 0..2000 {
        let mut d = DekoderPgs::novy();
        let n = (nahodne() % 300) as usize;
        let data: Vec<u8> = (0..n).map(|_| nahodne() as u8).collect();
        let druh = [PCS, WDS, PDS, ODS, END][k % 5];
        let _ = d.segment(PCS, &pcs((1920, 1080), 0x80, 0, &[(0, 0, 0, 0, None)]), 0);
        let _ = d.segment(druh, &data, 0);
        let _ = d.segment(ODS, &ods(0, 64, 16, &platne[..platne.len() * (k % 7) / 7], 1)[0], 0);
        let _ = d.segment(END, &[], 0);
        let _ = segmenty_sup(&data);
        let _ = segmenty_bloku(&data);
        let _ = dekoduj_rle(&data, 64, 16);
    }
}
