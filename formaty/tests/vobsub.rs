//! Obrazové titulky DVD: vlastný kodér jednotiek podľa verejného opisu (všetky tvary behov) → dekodér: body, polia,
//! farby, krytie, časy, posun, poškodené dáta bez pádu.

use orchidea_formaty::vobsub::{DekoderVobSub, ZmenaDvd};

const IDX: &str = "size: 720x576\norg: 0, 0\npalette: 000000, 0000ff, 00ff00, ff0000, ffffff, 111111, 222222, 333333, 444444, 555555, 666666, 777777, 888888, 999999, aaaaaa, bbbbbb\nforced subs: OFF\n";

/// Riadok bodov (kódy 0 až 3) ako behy; dopĺňa sa na celý bajt.
fn riadok(r: &[u8], von: &mut Vec<u8>) {
    let (mut stvorice, mut x) = (Vec::new(), 0);
    while x < r.len() {
        let n = r[x..].iter().take_while(|k| **k == r[x]).count();
        // po koniec riadka má vlastný tvar, použije sa od 64 bodov
        let (n, v) = match n {
            _ if n >= 64 && x + n == r.len() => (n, 0),
            _ => (n.min(255), n.min(255)),
        };
        let v = v << 2 | usize::from(r[x]);
        let stvoric = match v {
            0..=3 | 0x100.. => 4,
            4..=0xf => 1,
            0x10..=0x3f => 2,
            _ => 3,
        };
        stvorice.extend((0..stvoric).rev().map(|i| (v >> (4 * i) & 15) as u8));
        x += n;
    }
    if stvorice.len() % 2 == 1 {
        stvorice.push(0);
    }
    von.extend(stvorice.chunks(2).map(|d| d[0] << 4 | d[1]));
}

struct Jednotka {
    miesto: [usize; 2],
    sirka: usize,
    body: Vec<u8>,
}

impl Jednotka {
    /// `skupiny` = čas a príkazy; na `X` sa dosadí miesto a poloha riadkov.
    fn zapis(&self, skupiny: &[(u16, &[u8])]) -> Vec<u8> {
        let mut d = vec![0; 4];
        let mut zaciatky = [0; 2];
        for (pole, zaciatok) in zaciatky.iter_mut().enumerate() {
            *zaciatok = d.len() as u16;
            for r in self.body.chunks(self.sirka).skip(pole).step_by(2) {
                riadok(r, &mut d);
            }
        }
        let tabulka = d.len() as u16;
        for (i, (cas, prikazy)) in skupiny.iter().enumerate() {
            let kde = d.len();
            d.extend(cas.to_be_bytes());
            d.extend([0, 0]);
            for p in *prikazy {
                if *p != b'X' {
                    d.push(*p);
                    continue;
                }
                let ([x, y], v) = (self.miesto, self.body.len() / self.sirka);
                d.push(5);
                for (a, b) in [(x, x + self.sirka - 1), (y, y + v - 1)] {
                    d.extend([(a >> 4) as u8, ((a & 15) << 4 | b >> 8) as u8, b as u8]);
                }
                d.push(6);
                d.extend(zaciatky.iter().flat_map(|z| z.to_be_bytes()));
            }
            d.push(0xff);
            let dalsia = if i + 1 < skupiny.len() { d.len() } else { kde } as u16;
            d[kde + 2..kde + 4].copy_from_slice(&dalsia.to_be_bytes());
        }
        let velkost = d.len() as u16;
        d[..2].copy_from_slice(&velkost.to_be_bytes());
        d[2..4].copy_from_slice(&tabulka.to_be_bytes());
        d
    }
}

/// Kód 0 priehľadný, 1 biela, 2 zelená, 3 červená s polovičným krytím.
const FARBY: &[u8] = &[3, 0x32, 0x40, 4, 0x8f, 0xf0, b'X', 1];
const VYPNI: &[u8] = &[2];

fn argb(k: u8) -> u32 {
    [0, 0xffff_ffff, 0xff00_ff00, 0x88ff_0000][usize::from(k)]
}

#[test]
fn vsetky_tvary_behov_a_obe_polia() {
    // šírka 700: krátke, stredné aj dlhé behy, behy po koniec riadka, nepárny počet riadkov
    let sirka = 700;
    let mut body = Vec::new();
    let (mut n, mut kod) = (1usize, 1u8);
    while body.len() < sirka * 41 {
        body.extend(std::iter::repeat_n(kod, n));
        (n, kod) = ((n * 7 + 3) % 331 + 1, (kod + n as u8 % 3 + 1) % 4);
    }
    body.truncate(sirka * 41);
    // krajné body viditeľné, aby sa obrázok neorezal
    let posledny = body.len() - 1;
    (body[0], body[posledny]) = (1, 2);
    let j = Jednotka { miesto: [10, 480], sirka, body };
    let z = DekoderVobSub::novy(IDX.as_bytes()).paket(&j.zapis(&[(0, FARBY), (176, VYPNI)]));
    let [a, b] = &z[..] else { panic!("{} zmien", z.len()) };
    // 176 · 1024 / 90 000 s
    assert_eq!((a.po_ns, b.po_ns), (0, 2_002_488_888));
    assert!(b.zobrazenie.obrazky.is_empty());
    let o = &a.zobrazenie.obrazky[0];
    assert_eq!(a.zobrazenie.video, (720, 576));
    assert_eq!((o.x, o.y, o.sirka, o.vyska), (10, 480, 700, 41));
    let ma: Vec<u32> = j.body.iter().map(|k| argb(*k)).collect();
    assert!(o.argb == ma, "prvý zlý bod {:?}", o.argb.iter().zip(&ma).position(|(a, b)| a != b));
}

#[test]
fn oreze_priehladne_okraje_a_posunie() {
    // 6 × 4 body, viditeľné len dva uprostred
    let mut body = vec![0; 24];
    (body[8], body[15]) = (1, 2);
    let j = Jednotka { miesto: [100, 200], sirka: 6, body };
    let idx = IDX.replace("org: 0, 0", "org: 5, -3");
    let z = DekoderVobSub::novy(idx.as_bytes()).paket(&j.zapis(&[(0, FARBY)]));
    let o = &z[0].zobrazenie.obrazky[0];
    assert_eq!((o.x, o.y, o.sirka, o.vyska), (107, 198, 2, 2));
    assert_eq!(o.argb, [0xffff_ffff, 0, 0, 0xff00_ff00]);
}

#[test]
fn casy_a_zmeny_krytia() {
    let j = Jednotka { miesto: [0, 0], sirka: 2, body: vec![1, 2, 2, 1] };
    let d = DekoderVobSub::novy(IDX.as_bytes());
    let krytie = |z: &ZmenaDvd| z.zobrazenie.obrazky.first().map(|o| o.argb[0] >> 24);
    // začne až po chvíli, zosvetlí sa, príkaz bez účinku nič nezmení, zhasne
    let nic: &[u8] = &[1];
    let z =
        d.paket(&j.zapis(&[(0, &FARBY[..7]), (88, nic), (90, nic), (100, &[4, 0x00, 0x50]), (200, VYPNI)]));
    let v: Vec<_> = z.iter().map(|z| (z.po_ns / 1_000_000, krytie(z))).collect();
    assert_eq!(v, [(1_001, Some(255)), (1_137, Some(85)), (2_275, None)]);
    // celé priehľadné titulky nie sú obrázok; zmena farieb uprostred sa preskočí
    assert!(d.paket(&j.zapis(&[(0, &[3, 0x32, 0x40, 4, 0, 0, b'X', 1])])).is_empty());
    let karaoke: &[u8] = &[3, 0x32, 0x40, 4, 0x8f, 0xf0, b'X', 7, 0, 6, 0x0f, 0xff, 0xff, 0xff, 1];
    assert_eq!(d.paket(&j.zapis(&[(0, karaoke)])).len(), 1);
}

#[test]
fn konfiguracia_bez_udajov() {
    let j = Jednotka { miesto: [0, 0], sirka: 2, body: vec![1, 1, 1, 1] };
    let farba = |idx: &str| {
        let z = DekoderVobSub::novy(idx.as_bytes()).paket(&j.zapis(&[(0, FARBY)]));
        (z[0].zobrazenie.video, z[0].zobrazenie.obrazky[0].argb[0])
    };
    assert_eq!(farba(""), ((720, 576), 0xff44_4444));
    assert_eq!(farba("size: 720x480\r\npalette: 0, 1, 2, 3, abcdef\r\n"), ((720, 480), 0xffab_cdef));
    assert_eq!(farba("size: 0x99999\npalette: zle, , , , 10000ff"), ((720, 576), 0xff00_00ff));
}

#[test]
fn poskodene_data_bez_padu() {
    let sirka = 33;
    let j = Jednotka { miesto: [7, 9], sirka, body: (0..sirka * 9).map(|i| (i % 7 % 4) as u8).collect() };
    let d = DekoderVobSub::novy(IDX.as_bytes());
    let dobre = j.zapis(&[(0, FARBY), (50, &[4, 0xff, 0xff]), (90, VYPNI)]);
    assert_eq!(d.paket(&dobre).len(), 3);
    for n in 0..dobre.len() {
        let _ = d.paket(&dobre[..n]);
        for hodnota in [0, 1, 0x7f, 0xff, dobre[n] ^ 0x10] {
            let mut zle = dobre.clone();
            zle[n] = hodnota;
            for z in d.paket(&zle) {
                for o in z.zobrazenie.obrazky {
                    assert_eq!(o.argb.len(), usize::from(o.sirka) * usize::from(o.vyska));
                }
            }
        }
    }
}
