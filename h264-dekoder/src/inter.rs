//! Medzisnímková predikcia vzoriek (8.4.2.2): jas so šesťbodovým filtrom (1, −5, 20, 20, −5, 1) a štvrťvzorkovými
//! polohami (tab. 8-12), farba 4:2:0 bilineárne v osminách vzorky. Súradnice mimo obrazu sa orezávajú na okraj
//! (8-228, 8-229). Po blokoch do 16 × 16: okno referenčných vzoriek sa načíta raz, polovičné polohy b, h, j sa
//! počítajú len tie, ktoré daná poloha potrebuje (krok H5a).

#[cfg(test)]
use crate::makroblok::Snimka;
use crate::obraz::Rovina;
#[cfg(test)]
use crate::obraz::RovinaSnimky;

/// Najväčší blok (makroblok).
const N: usize = 16;

#[inline]
fn filter(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) -> i32 {
    a - 5 * b + 20 * c + 20 * d - 5 * e + f
}

#[inline]
fn orez8(v: i32) -> i32 {
    v.clamp(0, 255)
}

/// Okno vzoriek roviny `p` od (x0, y0) s rozmermi `w × h` – súradnice mimo roviny sa orezávajú na okraj.
/// `okno[r][c]` = p[x0 + c, y0 + r].
#[inline]
fn nacitaj<P: Rovina + ?Sized, T: Copy + From<u8>, const R: usize, const C: usize>(
    p: &P,
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    okno: &mut [[T; C]; R],
) {
    let (sirka, vyska) = (p.sirka(), p.vyska());
    let vnutri_x = x0 >= 0 && x0 as usize + w <= sirka;
    // posledný súvislý úsek riadkov (pás) – hľadá sa len pri prechode do ďalšieho
    let mut usek: (&[u8], usize, usize) = (&[], 0, 0);
    for (r, riadok) in okno.iter_mut().enumerate().take(h) {
        let yy = (y0 + r as i32).clamp(0, vyska as i32 - 1) as usize;
        if yy < usek.1 || yy >= usek.1 + usek.2 {
            usek = p.usek(yy);
        }
        let zdroj = &usek.0[(yy - usek.1) * sirka..(yy - usek.1 + 1) * sirka];
        if vnutri_x {
            for (v, &z) in riadok.iter_mut().zip(&zdroj[x0 as usize..x0 as usize + w]) {
                *v = T::from(z);
            }
        } else {
            for (c, v) in riadok.iter_mut().enumerate().take(w) {
                *v = T::from(zdroj[(x0 + c as i32).clamp(0, sirka as i32 - 1) as usize]);
            }
        }
    }
}

/// Šesťbodový filter v 16 bitoch: pre vzorky 0–255 je výsledok v rozsahu −2550 … 10710.
#[inline(always)]
fn filter16(a: i16, b: i16, c: i16, d: i16, e: i16, f: i16) -> i16 {
    a - 5 * b + 20 * c + 20 * d - 5 * e + f
}

/// Rovina medzivýsledkov s posunom: riadok `y` predikcie = `a[y + riadok][stlpec ..]`.
type RovinaPos<'a, const C: usize> = (&'a [[i16; C]], usize, usize);

/// Výstup ako zaokrúhlený priemer dvoch rovín (8-243 až 8-261: (x + y + 1) >> 1).
#[allow(clippy::needless_range_loop)]
#[inline(always)]
fn spoj2<const W: usize, const C1: usize, const C2: usize>(
    out: &mut [i32],
    krok: usize,
    h: usize,
    a: RovinaPos<'_, C1>,
    b: RovinaPos<'_, C2>,
) {
    for y in 0..h {
        let ra = &a.0[y + a.1][a.2..a.2 + W];
        let rb = &b.0[y + b.1][b.2..b.2 + W];
        let o = &mut out[y * krok..y * krok + W];
        for x in 0..W {
            o[x] = (i32::from(ra[x]) + i32::from(rb[x]) + 1) >> 1;
        }
    }
}

/// Výstup priamo z jednej roviny.
#[allow(clippy::needless_range_loop)]
#[inline(always)]
fn spoj1<const W: usize, const C: usize>(out: &mut [i32], krok: usize, h: usize, a: RovinaPos<'_, C>) {
    for y in 0..h {
        let ra = &a.0[y + a.1][a.2..a.2 + W];
        let o = &mut out[y * krok..y * krok + W];
        for x in 0..W {
            o[x] = i32::from(ra[x]);
        }
    }
}

/// Vzorky roviny `p` od (x0, y0) s rozmermi `W × h` priamo do `out` s krokom `krok` (celá vzorka – bez okna).
#[inline]
fn nacitaj_do<P: Rovina + ?Sized, const W: usize>(
    p: &P,
    x0: i32,
    y0: i32,
    h: usize,
    out: &mut [i32],
    krok: usize,
) {
    let (sirka, vyska) = (p.sirka(), p.vyska());
    let vnutri_x = x0 >= 0 && x0 as usize + W <= sirka;
    let mut usek: (&[u8], usize, usize) = (&[], 0, 0);
    for y in 0..h {
        let yy = (y0 + y as i32).clamp(0, vyska as i32 - 1) as usize;
        if yy < usek.1 || yy >= usek.1 + usek.2 {
            usek = p.usek(yy);
        }
        let zdroj = &usek.0[(yy - usek.1) * sirka..(yy - usek.1 + 1) * sirka];
        let o = &mut out[y * krok..y * krok + W];
        if vnutri_x {
            for (v, &z) in o.iter_mut().zip(&zdroj[x0 as usize..x0 as usize + W]) {
                *v = i32::from(z);
            }
        } else {
            for (c, v) in o.iter_mut().enumerate() {
                *v = i32::from(zdroj[(x0 + c as i32).clamp(0, sirka as i32 - 1) as usize]);
            }
        }
    }
}

/// Predikcia bloku jasu `w × h` (najviac 16 × 16) na polohe (x0, y0) s vektorom `mv` (štvrtiny vzorky) do
/// `out` s krokom `krok`. Šírky oblastí makrobloku (16, 8, 4) majú vlastnú verziu s pevnou šírkou – cykly bez
/// kontrol hraníc, ktoré prekladač vektorizuje; iné šírky počíta všeobecná verzia.
#[allow(clippy::too_many_arguments)]
pub fn predikcia_jasu<P: Rovina + ?Sized>(
    r: &P,
    x0: i32,
    y0: i32,
    mv: [i16; 2],
    w: usize,
    h: usize,
    out: &mut [i32],
    krok: usize,
) {
    match w {
        16 => jas_w::<P, 16, 22, 17>(r, x0, y0, mv, h, out, krok),
        8 => jas_w::<P, 8, 14, 9>(r, x0, y0, mv, h, out, krok),
        4 => jas_w::<P, 4, 10, 5>(r, x0, y0, mv, h, out, krok),
        _ => jas_obecne(r, x0, y0, mv, w, h, out, krok),
    }
}

/// Predikcia jasu s pevnou šírkou `W` (16, 8 alebo 4) – výpočet ten istý ako [`jas_obecne`]. `G` = W + 6 (šírka
/// okna), `H` = W + 1 (stĺpce h); medzivýsledky sa počítajú (a pamäť nuluje) len pre roviny, ktoré poloha potrebuje.
#[allow(clippy::needless_range_loop)]
fn jas_w<P: Rovina + ?Sized, const W: usize, const G: usize, const H: usize>(
    r: &P,
    x0: i32,
    y0: i32,
    mv: [i16; 2],
    h: usize,
    out: &mut [i32],
    krok: usize,
) {
    let (mx, my) = (i32::from(mv[0]), i32::from(mv[1]));
    let (xi, yi, fx, fy) = (x0 + (mx >> 2), y0 + (my >> 2), mx & 3, my & 3);
    if fx == 0 && fy == 0 {
        nacitaj_do::<P, W>(r, xi, yi, h, out, krok);
        return;
    }
    // okno G v 16 bitoch: riadky −2 … h + 2, stĺpce −2 … W + 3 (index posunutý o 2)
    let mut g = [[0i16; G]; N + 5];
    nacitaj(r, xi - 2, yi - 2, W + 6, h + 5, &mut g);
    // potrebné roviny: b pri fx ≠ 0 a fy ≠ 2, h pri fy ≠ 0 a fx ≠ 2, j pri polovici v oboch smeroch alebo
    // polovici v jednom a štvrtine v druhom
    let treba_b = fx != 0 && fy != 2;
    let treba_h = fy != 0 && fx != 2;
    let treba_j = (fx == 2 && fy != 0) || (fy == 2 && fx != 0);
    let vodorovne = |rr: usize, c: usize| {
        let s = &g[rr];
        filter16(s[c], s[c + 1], s[c + 2], s[c + 3], s[c + 4], s[c + 5])
    };
    // b1: vodorovný medzivýsledok (8-241) v riadkoch −2 … h + 2 (−2550 … 10710) – len pre j
    let b1_pam;
    let b1 = if treba_j {
        let mut b1 = [[0i16; W]; N + 5];
        for rr in 0..h + 5 {
            for c in 0..W {
                b1[rr][c] = vodorovne(rr, c);
            }
        }
        b1_pam = b1;
        Some(&b1_pam)
    } else {
        None
    };
    // b orezané na 0–255 v riadkoch 0 … h (index + 2)
    let bc_pam;
    let bc = if treba_b {
        let mut bc = [[0i16; W]; N + 5];
        for rr in 2..h + 3 {
            for c in 0..W {
                let v = match b1 {
                    Some(b1) => b1[rr][c],
                    None => vodorovne(rr, c),
                };
                bc[rr][c] = ((v + 16) >> 5).clamp(0, 255);
            }
        }
        bc_pam = bc;
        Some(&bc_pam)
    } else {
        None
    };
    // h: zvislá polovica (8-242) v stĺpcoch 0 … W (stĺpec W pre m), orezaná na 0–255
    let hh_pam;
    let hh = if treba_h {
        let mut hh = [[0i16; H]; N];
        for rr in 0..h {
            let (g0, g1, g2, g3, g4, g5) =
                (&g[rr], &g[rr + 1], &g[rr + 2], &g[rr + 3], &g[rr + 4], &g[rr + 5]);
            let d = &mut hh[rr];
            for c in 0..H {
                let v = filter16(g0[c + 2], g1[c + 2], g2[c + 2], g3[c + 2], g4[c + 2], g5[c + 2]);
                d[c] = ((v + 16) >> 5).clamp(0, 255);
            }
        }
        hh_pam = hh;
        Some(&hh_pam)
    } else {
        None
    };
    // j: zvislý filter medzivýsledkov b1 (8-244) v 32 bitoch, orezaný na 0–255
    let jj_pam;
    let jj = match b1 {
        Some(b1) => {
            let mut jj = [[0i16; W]; N];
            for y in 0..h {
                let (c0, c1, c2, c3, c4, c5) =
                    (&b1[y], &b1[y + 1], &b1[y + 2], &b1[y + 3], &b1[y + 4], &b1[y + 5]);
                let d = &mut jj[y];
                for x in 0..W {
                    let v = filter(
                        i32::from(c0[x]),
                        i32::from(c1[x]),
                        i32::from(c2[x]),
                        i32::from(c3[x]),
                        i32::from(c4[x]),
                        i32::from(c5[x]),
                    );
                    d[x] = orez8((v + 512) >> 10) as i16;
                }
            }
            jj_pam = jj;
            Some(&jj_pam)
        }
        None => None,
    };
    // roviny s posunom: G = g(y, x), H = g(y, x + 1), M = g(y + 1, x); b(y, x), s = b(y + 1, x); h, m = h(y, x + 1)
    let (gg, gh, gm) = ((&g[..], 2, 2), (&g[..], 2, 3), (&g[..], 3, 2));
    let b = |r: usize| (&bc.expect("rovina b")[..], r, 0);
    let hv = |c: usize| (&hh.expect("rovina h")[..], 0, c);
    let j0 = || (&jj.expect("rovina j")[..], 0, 0);
    match (fx, fy) {
        (0, 1) => spoj2::<W, _, _>(out, krok, h, gg, hv(0)),
        (0, 2) => spoj1::<W, _>(out, krok, h, hv(0)),
        (0, 3) => spoj2::<W, _, _>(out, krok, h, gm, hv(0)),
        (1, 0) => spoj2::<W, _, _>(out, krok, h, gg, b(2)),
        (2, 0) => spoj1::<W, _>(out, krok, h, b(2)),
        (3, 0) => spoj2::<W, _, _>(out, krok, h, gh, b(2)),
        (1, 1) => spoj2::<W, _, _>(out, krok, h, b(2), hv(0)),
        (3, 1) => spoj2::<W, _, _>(out, krok, h, b(2), hv(1)),
        (1, 3) => spoj2::<W, _, _>(out, krok, h, hv(0), b(3)),
        (3, 3) => spoj2::<W, _, _>(out, krok, h, hv(1), b(3)),
        (2, 1) => spoj2::<W, _, _>(out, krok, h, b(2), j0()),
        (2, 3) => spoj2::<W, _, _>(out, krok, h, j0(), b(3)),
        (1, 2) => spoj2::<W, _, _>(out, krok, h, hv(0), j0()),
        (3, 2) => spoj2::<W, _, _>(out, krok, h, j0(), hv(1)),
        _ => spoj1::<W, _>(out, krok, h, j0()),
    }
}

/// Predikcia jasu pre ľubovoľnú šírku `w` (najviac 16) – vzor pre [`jas_w`].
#[allow(clippy::too_many_arguments)]
fn jas_obecne<P: Rovina + ?Sized>(
    r: &P,
    x0: i32,
    y0: i32,
    mv: [i16; 2],
    w: usize,
    h: usize,
    out: &mut [i32],
    krok: usize,
) {
    let (mx, my) = (i32::from(mv[0]), i32::from(mv[1]));
    let (xi, yi, fx, fy) = (x0 + (mx >> 2), y0 + (my >> 2), mx & 3, my & 3);
    if fx == 0 && fy == 0 {
        let mut o = [[0i32; N]; N];
        nacitaj(r, xi, yi, w, h, &mut o);
        for y in 0..h {
            out[y * krok..y * krok + w].copy_from_slice(&o[y][..w]);
        }
        return;
    }
    // okno G: riadky −2 … h + 2, stĺpce −2 … w + 3 (index posunutý o 2)
    let mut g = [[0i32; N + 6]; N + 5];
    nacitaj(r, xi - 2, yi - 2, w + 6, h + 5, &mut g);
    let gg = |rr: usize, cc: usize| g[rr + 2][cc + 2];
    // b1: vodorovný medzivýsledok (8-241) v riadkoch −2 … h + 2 pre stĺpce 0 … w − 1
    let treba_j = fx == 2 || (fy == 2 && fx != 0);
    let treba_b = fx != 0;
    let treba_h = fy != 0 && fx != 2;
    let mut b1 = [[0i32; N]; N + 5];
    if treba_b || treba_j {
        let (r0, r1) = if treba_j { (0, h + 5) } else { (2, h + 3) };
        for (rr, riadok) in b1.iter_mut().enumerate().take(r1).skip(r0) {
            let s = &g[rr];
            for (c, v) in riadok.iter_mut().enumerate().take(w) {
                *v = filter(s[c], s[c + 1], s[c + 2], s[c + 3], s[c + 4], s[c + 5]);
            }
        }
    }
    let b = |rr: usize, cc: usize| orez8((b1[rr + 2][cc] + 16) >> 5);
    // h: zvislá polovica (8-242) v stĺpcoch 0 … w (stĺpec w pre m)
    let mut hh = [[0i32; N + 1]; N];
    if treba_h {
        for (rr, riadok) in hh.iter_mut().enumerate().take(h) {
            for (c, v) in riadok.iter_mut().enumerate().take(w + 1) {
                let h1 = filter(
                    g[rr][c + 2],
                    g[rr + 1][c + 2],
                    g[rr + 2][c + 2],
                    g[rr + 3][c + 2],
                    g[rr + 4][c + 2],
                    g[rr + 5][c + 2],
                );
                *v = orez8((h1 + 16) >> 5);
            }
        }
    }
    let j = |rr: usize, cc: usize| {
        let c = |k: usize| b1[rr + k][cc];
        orez8((filter(c(0), c(1), c(2), c(3), c(4), c(5)) + 512) >> 10)
    };
    for y in 0..h {
        let o = &mut out[y * krok..y * krok + w];
        for (x, v) in o.iter_mut().enumerate() {
            // G = gg(y, x), H = gg(y, x + 1), M = gg(y + 1, x); m = hh[y][x + 1], s = b(y + 1, x)
            *v = match (fx, fy) {
                (0, 1) => (gg(y, x) + hh[y][x] + 1) >> 1,
                (0, 2) => hh[y][x],
                (0, 3) => (gg(y + 1, x) + hh[y][x] + 1) >> 1,
                (1, 0) => (gg(y, x) + b(y, x) + 1) >> 1,
                (2, 0) => b(y, x),
                (3, 0) => (gg(y, x + 1) + b(y, x) + 1) >> 1,
                (1, 1) => (b(y, x) + hh[y][x] + 1) >> 1,
                (3, 1) => (b(y, x) + hh[y][x + 1] + 1) >> 1,
                (1, 3) => (hh[y][x] + b(y + 1, x) + 1) >> 1,
                (3, 3) => (hh[y][x + 1] + b(y + 1, x) + 1) >> 1,
                (2, 1) => (b(y, x) + j(y, x) + 1) >> 1,
                (2, 3) => (j(y, x) + b(y + 1, x) + 1) >> 1,
                (1, 2) => (hh[y][x] + j(y, x) + 1) >> 1,
                (3, 2) => (j(y, x) + hh[y][x + 1] + 1) >> 1,
                _ => j(y, x),
            };
        }
    }
}

/// Predikcia bloku farby `w × h` (najviac 8 × 8) z roviny farby `rov` na polohe (x0, y0) vo vzorkách farby do
/// `out` s krokom `krok`; `mv` je vektor jasu – pri 4:2:0 v osminách vzorky farby (8-229, 8-266). Šírky 8, 4, 2
/// majú verziu s pevnou šírkou (cykly bez kontrol hraníc).
#[allow(clippy::too_many_arguments)]
pub fn predikcia_farby<P: Rovina + ?Sized>(
    rov: &P,
    x0: i32,
    y0: i32,
    mv: [i16; 2],
    w: usize,
    h: usize,
    out: &mut [i32],
    krok: usize,
) {
    match w {
        8 => farba_w::<P, 8>(rov, x0, y0, mv, h, out, krok),
        4 => farba_w::<P, 4>(rov, x0, y0, mv, h, out, krok),
        2 => farba_w::<P, 2>(rov, x0, y0, mv, h, out, krok),
        _ => farba_obecne(rov, x0, y0, mv, w, h, out, krok),
    }
}

/// Predikcia farby s pevnou šírkou `W` (8, 4 alebo 2); celá vzorka (osminy 0, 0) je kópia.
#[allow(clippy::needless_range_loop)]
fn farba_w<P: Rovina + ?Sized, const W: usize>(
    rov: &P,
    x0: i32,
    y0: i32,
    mv: [i16; 2],
    h: usize,
    out: &mut [i32],
    krok: usize,
) {
    let (mx, my) = (i32::from(mv[0]), i32::from(mv[1]));
    let (xi, yi, fx, fy) = (x0 + (mx >> 3), y0 + (my >> 3), mx & 7, my & 7);
    if fx == 0 && fy == 0 {
        nacitaj_do::<P, W>(rov, xi, yi, h, out, krok);
        return;
    }
    let mut o = [[0i32; N / 2 + 1]; N / 2 + 1];
    nacitaj(rov, xi, yi, W + 1, h + 1, &mut o);
    let (a, b, c, d) = ((8 - fx) * (8 - fy), fx * (8 - fy), (8 - fx) * fy, fx * fy);
    for y in 0..h {
        let (r0, r1) = (&o[y], &o[y + 1]);
        let riadok = &mut out[y * krok..y * krok + W];
        for x in 0..W {
            riadok[x] = (a * r0[x] + b * r0[x + 1] + c * r1[x] + d * r1[x + 1] + 32) >> 6;
        }
    }
}

/// Predikcia farby pre ľubovoľnú šírku `w` (najviac 8) – vzor pre [`farba_w`].
#[allow(clippy::too_many_arguments)]
fn farba_obecne<P: Rovina + ?Sized>(
    rov: &P,
    x0: i32,
    y0: i32,
    mv: [i16; 2],
    w: usize,
    h: usize,
    out: &mut [i32],
    krok: usize,
) {
    let (mx, my) = (i32::from(mv[0]), i32::from(mv[1]));
    let (xi, yi, fx, fy) = (x0 + (mx >> 3), y0 + (my >> 3), mx & 7, my & 7);
    let mut o = [[0i32; N / 2 + 1]; N / 2 + 1];
    nacitaj(rov, xi, yi, w + 1, h + 1, &mut o);
    let (a, b, c, d) = ((8 - fx) * (8 - fy), fx * (8 - fy), (8 - fx) * fy, fx * fy);
    for y in 0..h {
        let (r0, r1) = (&o[y], &o[y + 1]);
        for (x, v) in out[y * krok..y * krok + w].iter_mut().enumerate() {
            *v = (a * r0[x] + b * r0[x + 1] + c * r1[x] + d * r1[x + 1] + 32) >> 6;
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn rampa() -> Snimka {
        let mut s = Snimka::nova(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                s.y[y * 32 + x] = ((x * 4 + y) ^ (x * y)) as u8;
            }
        }
        for (i, v) in s.cb.iter_mut().enumerate() {
            *v = (i * 7 % 251) as u8;
        }
        s
    }

    /// Priamočiary výpočet po vzorkách podľa normy (8-241 až 8-261) – nezávislá kontrola blokovej verzie.
    fn jas_po_vzorkach(r: &Snimka, x0: i32, y0: i32, mv: [i16; 2], w: usize, h: usize) -> Vec<i32> {
        let (mx, my) = (i32::from(mv[0]), i32::from(mv[1]));
        let (xi, yi, fx, fy) = (x0 + (mx >> 2), y0 + (my >> 2), mx & 3, my & 3);
        let p = |x: i32, y: i32| {
            i32::from(
                r.y[y.clamp(0, r.vyska as i32 - 1) as usize * r.sirka
                    + x.clamp(0, r.sirka as i32 - 1) as usize],
            )
        };
        let b1 =
            |x: i32, y: i32| filter(p(x - 2, y), p(x - 1, y), p(x, y), p(x + 1, y), p(x + 2, y), p(x + 3, y));
        let h1 =
            |x: i32, y: i32| filter(p(x, y - 2), p(x, y - 1), p(x, y), p(x, y + 1), p(x, y + 2), p(x, y + 3));
        let b = |x: i32, y: i32| orez8((b1(x, y) + 16) >> 5);
        let hh = |x: i32, y: i32| orez8((h1(x, y) + 16) >> 5);
        let j = |x: i32, y: i32| {
            orez8(
                (filter(b1(x, y - 2), b1(x, y - 1), b1(x, y), b1(x, y + 1), b1(x, y + 2), b1(x, y + 3))
                    + 512)
                    >> 10,
            )
        };
        let mut o = Vec::new();
        for yy in 0..h as i32 {
            for xx in 0..w as i32 {
                let (x, y) = (xi + xx, yi + yy);
                o.push(match (fx, fy) {
                    (0, 0) => p(x, y),
                    (0, 1) => (p(x, y) + hh(x, y) + 1) >> 1,
                    (0, 2) => hh(x, y),
                    (0, 3) => (p(x, y + 1) + hh(x, y) + 1) >> 1,
                    (1, 0) => (p(x, y) + b(x, y) + 1) >> 1,
                    (2, 0) => b(x, y),
                    (3, 0) => (p(x + 1, y) + b(x, y) + 1) >> 1,
                    (1, 1) => (b(x, y) + hh(x, y) + 1) >> 1,
                    (3, 1) => (b(x, y) + hh(x + 1, y) + 1) >> 1,
                    (1, 3) => (hh(x, y) + b(x, y + 1) + 1) >> 1,
                    (3, 3) => (hh(x + 1, y) + b(x, y + 1) + 1) >> 1,
                    (2, 1) => (b(x, y) + j(x, y) + 1) >> 1,
                    (2, 3) => (j(x, y) + b(x, y + 1) + 1) >> 1,
                    (1, 2) => (hh(x, y) + j(x, y) + 1) >> 1,
                    (3, 2) => (j(x, y) + hh(x + 1, y) + 1) >> 1,
                    _ => j(x, y),
                });
            }
        }
        o
    }

    /// Bloková interpolácia sa zhoduje s výpočtom po vzorkách pre všetkých 16 polôh, rôzne rozmery a okraje.
    #[test]
    fn blokova_ako_po_vzorkach() {
        let s = rampa();
        for &(w, h) in &[(16, 16), (16, 8), (8, 16), (8, 8), (8, 4), (4, 8), (4, 4)] {
            for &(x0, y0) in &[(8, 8), (0, 0), (16, 16), (28, 28)] {
                for fy in 0..4i16 {
                    for fx in 0..4i16 {
                        for &(ix, iy) in &[(0i16, 0i16), (-3, 2), (5, -7), (-40, 30)] {
                            let mv = [ix * 4 + fx, iy * 4 + fy];
                            let mut o = vec![0i32; w * h];
                            predikcia_jasu(&RovinaSnimky { snimka: &s, k: 0 }, x0, y0, mv, w, h, &mut o, w);
                            assert_eq!(
                                o,
                                jas_po_vzorkach(&s, x0, y0, mv, w, h),
                                "{w}×{h} ({x0},{y0}) mv {mv:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// Farba s pevnou šírkou sa zhoduje so všeobecnou verziou pre všetkých 64 polôh osminy, šírky 8, 4, 2 a okraje.
    #[test]
    fn farba_pevna_ako_obecna() {
        let s = rampa();
        let r = RovinaSnimky { snimka: &s, k: 1 };
        for &w in &[8usize, 4, 2] {
            for &(x0, y0) in &[(4, 4), (0, 0), (12, 12), (14, 2)] {
                for f in 0..64i16 {
                    for &(ix, iy) in &[(0i16, 0i16), (-3, 2), (5, -7), (-40, 30)] {
                        let mv = [ix * 8 + f % 8, iy * 8 + f / 8];
                        let (mut a, mut b) = (vec![0i32; w * w], vec![0i32; w * w]);
                        predikcia_farby(&r, x0, y0, mv, w, w, &mut a, w);
                        farba_obecne(&r, x0, y0, mv, w, w, &mut b, w);
                        assert_eq!(a, b, "{w}×{w} ({x0},{y0}) mv {mv:?}");
                    }
                }
            }
        }
    }

    /// Vektor ďaleko mimo obrazu opakuje okrajové vzorky.
    #[test]
    fn mimo_obrazu() {
        let s = rampa();
        let mut o = [0i32; 4];
        predikcia_jasu(&RovinaSnimky { snimka: &s, k: 0 }, 0, 0, [-400, -400], 2, 2, &mut o, 2);
        assert_eq!(o, [i32::from(s.y[0]); 4]);
        predikcia_farby(&RovinaSnimky { snimka: &s, k: 2 }, 0, 0, [-400, 400], 2, 2, &mut o, 2);
        assert_eq!(o, [128; 4]);
    }
}
