//! Skúšky dekodéra na malých tokoch z x264 (48 × 32, Baseline, CAVLC): `skusky/mini_i.264` (2 obrazy I, bez
//! odblokovania), `skusky/mini_p.264` (I + 3 × P, 2 referencie, všetky delenia, bez odblokovania),
//! `skusky/mini_d.264` (I + 3 × P s odblokovaním – mení 5134 z 9216 bajtov výstupu), `skusky/mini_b.264`
//! (Main s CAVLC: I B B P B B P, časová priama predikcia, implicitné váhy B, explicitné váhy P),
//! `skusky/mini_h.264` (High s CAVLC: transformácia 8 × 8, Intra 8 × 8, vlastná matica 8 × 8, rezy B),
//! `skusky/mini_c.264` (CABAC), `skusky/mini_m.264` (MBAFF, rezy I) a `skusky/mini_mb.264` (MBAFF, I/P/B).
//! Odtlačky výstupu overil nezávislý rozhodca (FFmpeg); úplné porovnanie beží v CI (h264.yml).

use crate::Dekoder;
use orchidea_hevc::nal::jednotky_annex_b;

const MINI: &[u8] = include_bytes!("../skusky/mini_i.264");
const MINI_P: &[u8] = include_bytes!("../skusky/mini_p.264");
const MINI_D: &[u8] = include_bytes!("../skusky/mini_d.264");
const MINI_B: &[u8] = include_bytes!("../skusky/mini_b.264");
const MINI_H: &[u8] = include_bytes!("../skusky/mini_h.264");
/// MINI_C: High s CABAC (I B B P B B P, transformácia 8 × 8, priama predikcia, váhy).
const MINI_C: &[u8] = include_bytes!("../skusky/mini_c.264");
/// MINI_M: MBAFF (prekladané páry makroblokov), High s CABAC, 64 × 64, 2 obrazy I bez odblokovania – 3 zo 16 párov
/// sú páry polí (výrez z testsrc2 po tinterlace).
const MINI_M: &[u8] = include_bytes!("../skusky/mini_m.264");
/// MINI_MB: MBAFF s rezmi I, P a B (I B B P B P), časová priama predikcia, odblokovanie, CABAC, 64 × 64 – 62 z 96
/// makroblokov sú makrobloky poľa.
const MINI_MB: &[u8] = include_bytes!("../skusky/mini_mb.264");

/// FNV-1a 64.
fn odtlacok(d: &[u8]) -> u64 {
    d.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn dekoduj(tok: &[u8]) -> (Vec<u8>, usize, bool) {
    let mut d = Dekoder::novy();
    let (mut out, mut n, mut chyba) = (Vec::new(), 0, false);
    for j in jednotky_annex_b(tok) {
        chyba |= d.spracuj(j).is_err();
        while let Some(o) = d.obraz() {
            o.zapis_yuv(&mut out);
            n += 1;
        }
    }
    chyba |= d.dokonci_tok().is_err();
    while let Some(o) = d.obraz() {
        o.zapis_yuv(&mut out);
        n += 1;
    }
    (out, n, chyba)
}

#[test]
fn mini_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI);
    assert!(!chyba);
    assert_eq!((n, out.len()), (2, 2 * 48 * 32 * 3 / 2));
    assert_eq!(odtlacok(&out), 0x8975_223b_8b5d_020d);
}

#[test]
fn mini_p_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI_P);
    assert!(!chyba);
    assert_eq!((n, out.len()), (4, 4 * 48 * 32 * 3 / 2));
    assert_eq!(odtlacok(&out), 0xef74_027a_4f7a_b07d);
}

#[test]
fn mini_odblokovanie_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI_D);
    assert!(!chyba);
    assert_eq!((n, out.len()), (4, 4 * 48 * 32 * 3 / 2));
    assert_eq!(odtlacok(&out), 0x56de_426d_25cf_d476);
}

#[test]
fn mini_b_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI_B);
    assert!(!chyba);
    assert_eq!((n, out.len()), (7, 7 * 48 * 32 * 3 / 2));
    assert_eq!(odtlacok(&out), 0x3de3_1d85_cd85_24b7);
}

#[test]
fn mini_high_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI_H);
    assert!(!chyba);
    assert_eq!((n, out.len()), (6, 6 * 48 * 32 * 3 / 2));
    assert_eq!(odtlacok(&out), 0x6149_70b4_88ac_5f32);
}

#[test]
fn mini_cabac_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI_C);
    assert!(!chyba);
    assert_eq!((n, out.len()), (7, 7 * 48 * 32 * 3 / 2));
    assert_eq!(odtlacok(&out), 0xdc5b_dc9d_a964_2968);
}

#[test]
fn mini_mbaff_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI_M);
    assert!(!chyba);
    assert_eq!((n, out.len()), (2, 2 * 64 * 64 * 3 / 2));
    assert_eq!(odtlacok(&out), 0xec0e_d4c2_4b0b_102f);
}

/// Priebežná štatistika: pri preskakovaní nereferenčných obrazov sa každý obraz toku buď začne, alebo preskočí
/// (počet obrazov je ten istý ako bez preskakovania); bez chýb.
#[test]
fn statistika_teraz_nereferencne() {
    let obrazy = |preskakovat: bool| {
        let mut d = Dekoder::novy();
        d.preskakuj_nereferencne(preskakovat);
        let mut vydane = 0;
        for j in jednotky_annex_b(MINI_MB) {
            vydane += d.nal(j).len();
        }
        vydane += d.koniec().len();
        (vydane, d.statistika_teraz())
    };
    let (vsetky, s0) = obrazy(false);
    let (bez_neref, s1) = obrazy(true);
    assert_eq!((s0.chyb, s1.chyb), (0, 0), "{s0:?} {s1:?}");
    assert_eq!((s0.obrazov, s0.preskocene_nereferencne), (vsetky, 0));
    assert!(s1.preskocene_nereferencne > 0, "MINI_MB má nereferenčné obrazy B: {s1:?}");
    assert_eq!(s1.obrazov, bez_neref);
    assert_eq!(s1.obrazov + s1.preskocene_nereferencne, s0.obrazov);
}

/// Režim len kľúčových obrazov (MINI_O: IDR a dva obrazy I s otvorenou skupinou): vydajú sa len kľúčové obrazy,
/// každý hneď pri začiatku ďalšieho obrazu, bitovo rovnaké ako pri úplnom dekódovaní; ostatné sa preskočia.
#[test]
fn len_klucove_vydava_hned() {
    let jednotky = jednotky_annex_b(MINI_O);
    let uplne = snimky(&prehraj(&mut Dekoder::novy(), &jednotky));
    let mut d = Dekoder::novy();
    d.len_klucove(true);
    let mut obrazy = Vec::new();
    let mut hned = 0;
    for j in &jednotky {
        let v = d.nal(j);
        hned += v.len();
        obrazy.extend(v);
    }
    obrazy.extend(d.koniec());
    let s = d.statistika_teraz();
    assert_eq!((s.chyb, s.obrazov, s.preskocene_len_klucove), (0, 3, 9), "{s:?}");
    assert_eq!(
        (obrazy.len(), hned),
        (3, 3),
        "aj posledný kľúčový obraz hneď (po ňom ešte prídu obrazy B a P)"
    );
    let mut zvysok = uplne.iter();
    for (poc, o) in snimky(&obrazy) {
        assert!(
            zvysok.any(|(_, u)| *u == o),
            "kľúčový obraz POC {poc} nie je podmnožinou úplného výstupu v poradí"
        );
    }

    // vypnutie po druhom kľúčovom obraze: ďalšie obrazy až od vstupného bodu (tretí obraz I), potom ako úplne
    let mut d = Dekoder::novy();
    d.len_klucove(true);
    let mut obrazy = Vec::new();
    let mut vypnute = false;
    for j in &jednotky {
        if d.statistika_teraz().obrazov == 2 && !vypnute {
            vypnute = true;
            d.len_klucove(false);
        }
        obrazy.extend(d.nal(j));
    }
    obrazy.extend(d.koniec());
    let s = d.statistika_teraz();
    assert_eq!(s.chyb, 0, "{s:?}");
    let obrazy = snimky(&obrazy);
    assert!(obrazy.len() > 3, "po vypnutí sa dekóduje ďalej: {s:?}");
    let mut zvysok = uplne.iter();
    for (poc, o) in &obrazy {
        assert!(zvysok.any(|(_, u)| u == o), "obraz POC {poc} nie je podmnožinou úplného výstupu v poradí");
    }
    assert_eq!(
        obrazy.last().map(|o| &o.1),
        uplne.last().map(|o| &o.1),
        "koniec toku ako pri úplnom dekódovaní"
    );
}

/// Príznak prekladaného obrazu: MBAFF s horným poľom skôr (x264 tff) – Some(true), progresívny tok – None.
#[test]
fn prekladane_polia() {
    let polia = |tok: &[u8]| {
        let mut d = Dekoder::novy();
        let mut v = Vec::new();
        for j in jednotky_annex_b(tok) {
            d.spracuj(j).expect("tok");
            while let Some(o) = d.obraz() {
                v.push(o.polia);
            }
        }
        d.dokonci_tok().expect("koniec");
        while let Some(o) = d.obraz() {
            v.push(o.polia);
        }
        v
    };
    assert_eq!(polia(MINI_MB), vec![Some(true); 6]);
    assert_eq!(polia(MINI_B), vec![None; polia(MINI_B).len()]);
    assert!(!polia(MINI_B).is_empty());
}

#[test]
fn mini_mbaff_pb_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI_MB);
    assert!(!chyba);
    assert_eq!((n, out.len()), (6, 6 * 64 * 64 * 3 / 2));
    assert_eq!(odtlacok(&out), 0x549a_0676_060d_e32a);
}

/// Poškodené toky: dekodér nesmie spadnúť (chyba je v poriadku).
#[test]
fn poskodene_bez_padu() {
    let mut x = 0x2545_f491_4f6c_dd1du64;
    let mut nahoda = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for k in 0..2700 {
        let mut t = [MINI, MINI_P, MINI_D, MINI_B, MINI_H, MINI_O, MINI_C, MINI_M, MINI_MB][k % 9].to_vec();
        for _ in 0..1 + nahoda() % 6 {
            let i = 4 + (nahoda() as usize) % (t.len() - 4);
            t[i] ^= 1 << (nahoda() % 8);
        }
        if k % 3 != 2 {
            let _ = dekoduj(&t);
            continue;
        }
        // prehrávacie rozhranie s prepínaním stupňov chladu uprostred toku
        let mut d = Dekoder::novy();
        for j in jednotky_annex_b(&t) {
            match nahoda() % 8 {
                0 => d.len_klucove(true),
                1 => d.len_klucove(false),
                2 => d.preskakuj_nereferencne(nahoda() % 2 == 0),
                _ => {}
            }
            let _ = d.nal(j);
        }
        let _ = d.koniec();
        let _ = d.statistika_teraz();
    }
}

/// MINI_O: Main s CAVLC, 12 obrazov, I každých 5 obrazov s otvorenou skupinou obrazov (I bez IDR, vedúce obrazy B),
/// SPS a PPS pred každým obrazom I.
const MINI_O: &[u8] = include_bytes!("../skusky/mini_o.264");

/// Obrazy prehrávacieho rozhrania ako YUV a POC.
fn snimky(o: &[crate::Obraz]) -> Vec<(i32, Vec<u8>)> {
    o.iter()
        .map(|o| {
            let mut v = Vec::new();
            o.zapis_yuv(&mut v);
            (o.poc(), v)
        })
        .collect()
}

fn prehraj(d: &mut Dekoder, jednotky: &[&[u8]]) -> Vec<crate::Obraz> {
    let mut out = Vec::new();
    for (i, j) in jednotky.iter().enumerate() {
        out.extend(d.nal_s_id(j, i as u64));
    }
    out.extend(d.koniec());
    out
}

#[test]
fn mini_o_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI_O);
    assert!(!chyba);
    assert_eq!((n, odtlacok(&out)), (12, 0x14a8_9629_6237_1454));
}

/// Prehrávacie rozhranie dáva tie isté obrazy ako prísne; NV12 s krokom zodpovedá YUV; značky paketov sedia.
#[test]
fn prehravanie_nv12_a_znacky() {
    let jednotky = jednotky_annex_b(MINI_O);
    let mut d = Dekoder::novy();
    let obrazy = prehraj(&mut d, &jednotky);
    assert_eq!(d.chyb(), 0);
    let (cely, n, _) = dekoduj(MINI_O);
    assert_eq!(obrazy.len(), n);
    assert_eq!(snimky(&obrazy).into_iter().flat_map(|(_, v)| v).collect::<Vec<_>>(), cely);
    let mut idcka: Vec<u64> = obrazy.iter().map(|o| o.id_paketu().expect("značka paketu")).collect();
    idcka.sort_unstable();
    idcka.dedup();
    assert_eq!(idcka.len(), obrazy.len());
    for o in &obrazy {
        let (w, v) = (o.sirka_okna(), o.vyska_okna());
        let (ky, kuv) = (w + 8, w + 6);
        let (mut y, mut uv) = (vec![0u8; ky * v], vec![0u8; kuv * v / 2]);
        o.zapis_nv12(&mut y, ky, &mut uv, kuv).unwrap();
        let mut yuv = Vec::new();
        o.zapis_yuv(&mut yuv);
        for r in 0..v {
            assert_eq!(&y[r * ky..r * ky + w], &yuv[r * w..(r + 1) * w]);
        }
        let (cb, cr) = yuv[w * v..].split_at(w * v / 4);
        for r in 0..v / 2 {
            for x in 0..w / 2 {
                assert_eq!(
                    (uv[r * kuv + 2 * x], uv[r * kuv + 2 * x + 1]),
                    (cb[r * w / 2 + x], cr[r * w / 2 + x])
                );
            }
        }
        assert!(o.zapis_nv12(&mut y, w - 1, &mut uv, kuv).is_err());
    }
}

/// Vstup do toku v strede (pred druhým obrazom I bez IDR): vedúce obrazy B sa nevydajú, ostatné sú zhodné s
/// koncom úplného dekódovania; po reset() to isté.
#[test]
fn prehravanie_od_stredu_a_reset() {
    let jednotky = jednotky_annex_b(MINI_O);
    // druhá SPS = začiatok druhej skupiny obrazov
    let k = jednotky.iter().enumerate().filter(|(_, j)| j[0] & 0x1f == 7).nth(1).map(|(i, _)| i).unwrap();
    let cele = snimky(&prehraj(&mut Dekoder::novy(), &jednotky));
    let mut d = Dekoder::na_prehravanie();
    let od_stredu = snimky(&prehraj(&mut d, &jednotky[k..]));
    assert!(!od_stredu.is_empty() && od_stredu.len() < cele.len());
    let koniec: Vec<_> = cele[cele.len() - od_stredu.len()..].iter().map(|(_, v)| v.clone()).collect();
    assert_eq!(od_stredu.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(), koniec);
    // reset uprostred a znova od vstupného bodu
    let mut d = Dekoder::na_prehravanie();
    let _ = prehraj(&mut d, &jednotky[..k + 3]);
    d.reset();
    let po_resete = snimky(&prehraj(&mut d, &jednotky[k..]));
    assert_eq!(po_resete.len(), od_stredu.len());
    assert!(po_resete.iter().zip(&od_stredu).all(|(a, b)| a.1 == b.1));
}

/// Preskakovanie nereferenčných obrazov: menej obrazov, každý zhodný s obrazom s rovnakým POC.
#[test]
fn preskakovanie_nereferencnych() {
    let jednotky = jednotky_annex_b(MINI_B);
    let cele = snimky(&prehraj(&mut Dekoder::novy(), &jednotky));
    let mut d = Dekoder::novy();
    d.preskakuj_nereferencne(true);
    let vybrane = snimky(&prehraj(&mut d, &jednotky));
    assert!(!vybrane.is_empty() && vybrane.len() < cele.len());
    for (poc, v) in &vybrane {
        assert_eq!(&cele.iter().find(|c| c.0 == *poc).unwrap().1, v);
    }
}

/// Ukrývanie chýb: skrátený najdlhší rez P (tok MINI_B) – chýbajúce makrobloky sa skopírujú z iného obrazu
/// (nie sivá 128) a započítajú sa; počet obrazov sa nezmení.
#[test]
fn ukryvanie_chyb() {
    let jednotky = jednotky_annex_b(MINI_B);
    let (k, _) = jednotky
        .iter()
        .enumerate()
        .filter(|(_, j)| j[0] & 0x1f == 1 && j[0] & 0x60 != 0)
        .max_by_key(|(_, j)| j.len())
        .unwrap();
    let mut d = Dekoder::novy();
    let mut obrazy = Vec::new();
    for (i, j) in jednotky.iter().enumerate() {
        let j: &[u8] = if i == k { &j[..j.len() / 3] } else { j };
        obrazy.extend(d.nal(j));
    }
    obrazy.extend(d.koniec());
    assert_eq!(obrazy.len(), 7);
    assert!(d.chyb() > 0 && d.ukrytych_mb() > 0);
    // žiadny obraz nemá posledný riadok makroblokov celý sivý
    for o in &obrazy {
        let s = &o.snimka();
        assert!(s.y[(s.vyska - 16) * s.sirka..].iter().any(|&v| v != 128));
    }
}

/// Súbežné dekódovanie obrazov (3 vlákna) dáva tie isté obrazy ako jedno vlákno (aj s B-obrazmi, priamou
/// predikciou, CABAC a otvorenou skupinou obrazov).
#[test]
fn subezne_ako_jedno_vlakno() {
    for tok in [MINI_P, MINI_D, MINI_B, MINI_H, MINI_O, MINI_C] {
        let jednotky = jednotky_annex_b(tok);
        let jedno = snimky(&prehraj(&mut Dekoder::novy(), &jednotky));
        for n in [2, 3] {
            let mut d = Dekoder::novy().s_vlaknami(n);
            let viac = snimky(&prehraj(&mut d, &jednotky));
            assert_eq!(d.chyb(), 0);
            assert_eq!(viac, jedno, "{n} vlákna");
        }
    }
}
