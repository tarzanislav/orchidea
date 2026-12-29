//! Teletextové titulky: vlastný kodér riadkov podľa noriem EN 300 706 a EN 300 472 → dekodér: rámčeky, farby, dvojitá
//! výška, doplnky X/26, zmazanie strany, ukončenie strany, výber strany, chyby prenosu. Všetky sady znakov porovnáva
//! s nezávislým dekodérom `pc/prehravanie/nastroje/teletext_rozhodca.py`.

use orchidea_formaty::teletext::{DekoderTeletextu, StranaTeletextu, strana_titulkov};

fn h8(n: u8) -> u8 {
    // tabuľka 8/4 z normy ako hotové bajty
    [0x15, 0x02, 0x49, 0x5E, 0x64, 0x73, 0x38, 0x2F, 0xD0, 0xC7, 0x8C, 0x9B, 0xA1, 0xB6, 0xFD, 0xEA]
        [usize::from(n & 15)]
}

fn h24(v: u32) -> [u8; 3] {
    let mut b = [0u32; 25];
    let miesta = (1..24usize).filter(|i| !i.is_power_of_two());
    for (n, i) in miesta.enumerate() {
        b[i] = v >> n & 1;
    }
    for p in [1usize, 2, 4, 8, 16] {
        b[p] = 1 ^ ((1..24).filter(|i| i & p != 0 && *i != p).map(|i| b[i]).sum::<u32>() % 2);
    }
    b[24] = 1 ^ (b[1..24].iter().sum::<u32>() % 2);
    let v = (1..25).fold(0u32, |s, i| s | b[i] << (i - 1)).to_le_bytes();
    [v[0], v[1], v[2]]
}

fn parita(b: u8) -> u8 {
    if b.count_ones().is_multiple_of(2) { b | 0x80 } else { b }
}

type R = [u8; 42];

fn riadok(magazin: u8, y: u8, data: &[u8]) -> R {
    let mut r = [parita(b' '); 42];
    (r[0], r[1]) = (h8(magazin & 7 | (y & 1) << 3), h8(y >> 1));
    r[2..2 + data.len()].copy_from_slice(data);
    r
}

fn text(y: u8, kody: &[u8]) -> R {
    riadok(0, y, &kody.iter().map(|&b| parita(b)).collect::<Vec<_>>())
}

/// Hlavička strany; `priznaky` = zmazať, titulky, sériovo. Národná voľba je česká a slovenská.
fn hlavicka(magazin: u8, strana: u8, [zmaz, titulky, seriovo]: [u8; 3]) -> R {
    let n = [strana & 15, strana >> 4, 0, zmaz << 3, 0, titulky << 3, 0, seriovo | 0b0110];
    riadok(magazin, 0, &n.map(h8))
}

const T: [u8; 3] = [1, 1, 0];
const VYPLN: u8 = 0xFF;

fn ram(t: &str) -> Vec<u8> {
    [&[0x0B, 0x0B][..], t.as_bytes(), &[0x0A, 0x0A]].concat()
}

/// Obsah paketu PES.
fn pes(riadky: &[R]) -> Vec<u8> {
    let mut v = vec![0x10];
    for r in riadky {
        v.extend([3, 0x2C, 0xE7, 0xE4]);
        v.extend(r.iter().map(|b| b.reverse_bits()));
    }
    v.extend([0xFF, 0x2C]);
    v.extend([0xFF; 0x2C]);
    v
}

/// Text riadkov strany.
fn vypis(s: &StranaTeletextu) -> Vec<String> {
    s.riadky.iter().map(|r| r.useky.iter().map(|u| u.1.as_str()).collect()).collect()
}

fn jedna(riadky: &[R]) -> StranaTeletextu {
    let v = DekoderTeletextu::novy(&[]).paket(&pes(&[riadky, &[hlavicka(0, VYPLN, T)]].concat()));
    assert_eq!(v.len(), 1, "{v:?}");
    v.into_iter().next().unwrap()
}

#[test]
fn ramcek_farby_a_dvojita_vyska() {
    let s = jedna(&[
        hlavicka(0, 0x88, T),
        text(20, &[b"mimo ", &ram("v ramceku")[..], b" mimo"].concat()),
        text(21, &ram("\x06Kto je \x02\x02tam?\x07 Ja. \x18tajne\x07 !")),
        text(22, &[&[0x0D, 0x03][..], &ram("velke")].concat()),
        text(23, &ram("spodna polovica")),
        text(24, &ram("  \x11!##$\x07  posledny  ")),
    ]);
    assert_eq!(s.cislo, 888);
    // národná sada: ! ostáva, mozaika sa nekreslí
    assert_eq!(vypis(&s), ["v ramceku", "Kto je tam? Ja. !", "velke", "posledny"]);
    assert_eq!(s.riadky.iter().map(|r| r.cislo).collect::<Vec<_>>(), [20, 21, 22, 24]);
    let u = &s.riadky[1].useky;
    assert_eq!(u[..], [(6, "Kto je ".into()), (2, "tam? ".into()), (7, "Ja. !".into())]);
    assert_eq!(s.riadky[2].useky[0].0, 3);
}

#[test]
fn slovenske_pismena() {
    // #$@[\]^_`{|}~ v českej a slovenskej voľbe
    let s = jedna(&[hlavicka(0, 0x88, T), text(5, &ram("#$@[\\]^_`{|}~"))]);
    assert_eq!(vypis(&s), ["#ůčťžýířéáěúš"]);
    // ostatné prídu v doplnkoch: ľ (mäkčeň 15), ĺ (dĺžeň 2), ô (vokáň 3), ä (8), Ď a znak € z G2
    let zapis = |a: u32, sposob: u32, udaj: u8| h24(a | sposob << 6 | u32::from(udaj) << 11);
    let doplnky = [
        zapis(40 + 7, 4, 0),
        zapis(2, 31, b'l'),
        zapis(3, 18, b'l'),
        zapis(4, 19, b'o'),
        zapis(5, 24, b'a'),
        zapis(6, 31, b'D'),
        zapis(7, 15, 0x56),
        zapis(8, 17, b'x'),
        zapis(63, 31, 7),
        // za koncom už nič neplatí
        zapis(40 + 7, 4, 0),
        zapis(9, 31, b'Z'),
    ];
    let mut d = vec![h8(0)];
    d.extend(doplnky.concat());
    let x26 = riadok(0, 26, &d);
    let s = jedna(&[hlavicka(0, 0x88, T), text(7, &ram("lloaDExz")), x26]);
    assert_eq!(vypis(&s), ["ľĺôäĎ€x\u{300}z"]);
    // jeden zlý bit doplnku sa opraví, dva ho vynechajú
    let mut zly = x26;
    zly[6] ^= 0x10;
    assert_eq!(vypis(&jedna(&[hlavicka(0, 0x88, T), text(7, &ram("lloaDExz")), zly])), ["ľĺôäĎ€x\u{300}z"]);
    zly[7] ^= 0x02;
    let s = jedna(&[hlavicka(0, 0x88, T), text(7, &ram("lloaDExz")), zly]);
    assert_eq!(vypis(&s), ["lĺôäĎ€x\u{300}z"]);
}

#[test]
fn zmazanie_a_koniec_strany() {
    let mut d = DekoderTeletextu::novy(b"slk\x10\x88");
    // prvá strana nemá príznak titulkov, vybraná je podľa deskriptora; iný magazín ju neukončí
    assert!(d.paket(&pes(&[hlavicka(0, 0x88, [1, 0, 0]), text(20, &ram("jeden"))])).is_empty());
    assert!(d.paket(&pes(&[hlavicka(3, 0x50, T), riadok(3, 21, &[parita(b'x'); 40])])).is_empty());
    let v = d.paket(&pes(&[text(22, &ram("dva")), hlavicka(0, 0x89, T), text(20, &ram("cudzia"))]));
    assert_eq!(vypis(&v[0]), ["jeden", "dva"]);
    // bez príznaku zmazania ostávajú riadky z predošlého vysielania
    let v = d.paket(&pes(&[hlavicka(0, 0x88, [0, 1, 0]), text(22, &ram("tri")), hlavicka(0, 0x88, T)]));
    assert_eq!(vypis(&v[0]), ["jeden", "tri"]);
    // prázdna strana titulky zmaže; pri sériovom vysielaní ju ukončí aj iný magazín
    let v = d.paket(&pes(&[hlavicka(5, 0x10, [1, 0, 1])]));
    assert_eq!(v.iter().map(vypis).collect::<Vec<_>>(), [Vec::<String>::new()]);
    d.paket(&pes(&[hlavicka(0, 0x88, T), text(3, &ram("zabudnute"))]));
    d.zabudni();
    assert!(d.paket(&pes(&[hlavicka(0, VYPLN, T)])).is_empty());
}

#[test]
fn vyber_strany() {
    let popis = [&b"slk\x09\x00"[..], b"CES\x10\x88", b"slk\x28\x77"].concat();
    assert_eq!(strana_titulkov(&popis), Some((888, "ces".into())));
    assert_eq!(strana_titulkov(b"slk\x09\x00"), None, "len bežný teletext");
    assert_eq!(strana_titulkov(b"slk\x29\x50"), Some((150, "slk".into())), "pre nepočujúcich");
    // bez zoznamu prvá strana s príznakom titulkov
    let mut d = DekoderTeletextu::novy(&[]);
    let v = d.paket(&pes(&[
        hlavicka(1, 0x00, [1, 0, 0]),
        riadok(1, 5, &[parita(b'x'); 40]),
        hlavicka(2, 0x34, T),
        riadok(2, 5, &ram("ano").iter().map(|&b| parita(b)).collect::<Vec<_>>()),
        hlavicka(2, 0x35, T),
    ]));
    assert_eq!((v[0].cislo, vypis(&v[0])), (234, vec!["ano".to_string()]));
    // poľská sada podľa jazyka
    let mut d = DekoderTeletextu::novy(b"pol\x10\x88");
    let mut h = hlavicka(0, 0x88, T);
    h[9] = h8(0);
    let v = d.paket(&pes(&[h, text(9, &ram("$@[\\]^_`{|}~")), hlavicka(0, VYPLN, T)]));
    assert_eq!(vypis(&v[0]), ["ńąƵŚŁćóężśłź"]);
}

#[test]
fn chyby_prenosu() {
    // zlá parita = medzera, jeden zlý bit hlavičky sa opraví
    let mut r = text(20, &ram("dobry text"));
    r[7] ^= 1;
    let mut h = hlavicka(0, 0x88, T);
    h[2] ^= 0x20;
    h[0] ^= 0x01;
    assert_eq!(vypis(&jedna(&[h, r])), ["dob y text"]);
    // náhodné poškodenie nespôsobí pád
    let dobre = pes(&[hlavicka(0, 0x88, T), text(20, &ram("abc")), text(26, &[1; 40]), hlavicka(0, 0x88, T)]);
    for n in 0..dobre.len() {
        DekoderTeletextu::novy(&[]).paket(&dobre[..n]);
    }
    let mut semeno = 5u32;
    let mut d = DekoderTeletextu::novy(&[]);
    for _ in 0..5000 {
        let mut zle = dobre.clone();
        for _ in 0..3 {
            semeno = semeno.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let kde = (semeno >> 8) as usize % zle.len();
            zle[kde] = semeno as u8;
        }
        d.paket(&zle);
    }
}
