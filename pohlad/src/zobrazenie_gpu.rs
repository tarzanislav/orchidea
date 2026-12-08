//! V3 krok 3 – zobrazenie fotky na GPU (grafické používateľské rozhranie (Lupeň) – kreslenie na GPU).
//!
//! Kernel v jazyku kernelov balíka `gpu` nakreslí plochu fotky v okne: pre každý bod obrazovky zmieša štyri susedné
//! body úrovne pyramídy (bilineárne), zaokrúhli a pri priehľadnosti zloží so šachovnicou – to isté ako kreslenie
//! na procesore (`Snimka::bod_stlpca` a `na_pozadi`). Súradnice (stĺpce, riadky úrovne a váhy) spočíta procesor raz
//! za snímku do malých tabuliek ([`Tabulky`]); kernel potom používa len sčítanie, odčítanie, násobenie, celočíselné
//! delenie a prevod – tie sú na každom GPU presne zaokrúhlené (E0, časť 2), výsledok je preto bod po bode rovnaký.
//!
//! Úroveň pyramídy je v bufferi u32 (bajty R, G, B, A v poradí little-endian), výsledok XRGB (0xRRGGBB).

use orchidea_gpu::ir::*;
use orchidea_gpu::zariadenie::{DataVazby, Hodnota32, Zariadenie};

/// Bod mimo obrazu v tabuľke (kernel zapíše pozadie).
pub const MIMO: u32 = u32::MAX;
/// Veľkosť skupiny vlákien (16 × 16 bodov).
const SKUPINA: u32 = 16;

/// Tabuľky zobrazenia pre jednu snímku: úroveň pyramídy a jej šírka, pre každý stĺpec a riadok obrazovky
/// (bod a, bod b, váha b) – `a` = [`MIMO`] mimo obrazu.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tabulky {
    pub uroven: usize,
    pub sirka_urovne: usize,
    pub stlpce: Vec<(u32, u32, f32)>,
    pub riadky: Vec<(u32, u32, f32)>,
}

/// Kernel zobrazenia fotky. Väzby: úroveň (u32), stĺpce a, b (u32), váhy stĺpcov (f32), riadky a, b (u32), váhy
/// riadkov (f32), výsledok (u32 XRGB). Konštanty: šírka a výška plochy, šírka úrovne, pozadie, veľkosť bunky
/// šachovnice, riadok obrazovky prvého riadku plochy.
pub fn kernel() -> Kernel {
    let mut kr = Kernel::novy("zobrazenie fotky", [SKUPINA, SKUPINA, 1]);
    let uroven = kr.vazba("uroven", Typ::U32, Pristup::Citanie);
    let (sa, sb, st) = (
        kr.vazba("stlpce_a", Typ::U32, Pristup::Citanie),
        kr.vazba("stlpce_b", Typ::U32, Pristup::Citanie),
        kr.vazba("stlpce_t", Typ::F32, Pristup::Citanie),
    );
    let (ra, rb, rt) = (
        kr.vazba("riadky_a", Typ::U32, Pristup::Citanie),
        kr.vazba("riadky_b", Typ::U32, Pristup::Citanie),
        kr.vazba("riadky_t", Typ::F32, Pristup::Citanie),
    );
    let von = kr.vazba("von", Typ::U32, Pristup::Zapis);
    let sirka = kr.konstanta("sirka", Typ::U32);
    let vyska = kr.konstanta("vyska", Typ::U32);
    let uw = kr.konstanta("sirka_urovne", Typ::U32);
    let pozadie = kr.konstanta("pozadie", Typ::U32);
    let bunka = kr.konstanta("bunka", Typ::U32);
    let y0 = kr.konstanta("prvy_riadok", Typ::U32);
    let u32v = |kr: &mut Kernel| kr.premenna(Typ::U32);
    let (x, y, xa, xb, ya, yb) =
        (u32v(&mut kr), u32v(&mut kr), u32v(&mut kr), u32v(&mut kr), u32v(&mut kr), u32v(&mut kr));
    let (bp, bq, br, bs) = (u32v(&mut kr), u32v(&mut kr), u32v(&mut kr), u32v(&mut kr));
    let kanaly = [u32v(&mut kr), u32v(&mut kr), u32v(&mut kr), u32v(&mut kr)];
    let (i, sach, alfa) = (u32v(&mut kr), u32v(&mut kr), u32v(&mut kr));
    let (tx, ty, v) = (kr.premenna(Typ::F32), kr.premenna(Typ::F32), kr.premenna(Typ::F32));
    // zložka c (0 = R … 3 = A) bodu ako f32
    let zlozka = |b: PremId, c: u32| ((p(b) / u(1 << (8 * c))) % u(256)).na(Typ::F32);
    let mut miesanie = vec![
        nastav(xb, citaj(sb, p(x))),
        nastav(yb, citaj(rb, p(y))),
        nastav(tx, citaj(st, p(x))),
        nastav(ty, citaj(rt, p(y))),
        nastav(bp, citaj(uroven, p(ya) * k(uw) + p(xa))),
        nastav(bq, citaj(uroven, p(ya) * k(uw) + p(xb))),
        nastav(br, citaj(uroven, p(yb) * k(uw) + p(xa))),
        nastav(bs, citaj(uroven, p(yb) * k(uw) + p(xb))),
    ];
    for (c, &kanal) in kanaly.iter().enumerate() {
        let c = c as u32;
        // (p·(1−tx) + q·tx)·(1−ty) + (r·(1−tx) + s·tx)·ty – poradie operácií ako na procesore
        let hore = zlozka(bp, c) * (f(1.0) - p(tx)) + zlozka(bq, c) * p(tx);
        let dole = zlozka(br, c) * (f(1.0) - p(tx)) + zlozka(bs, c) * p(tx);
        miesanie.push(nastav(v, hore * (f(1.0) - p(ty)) + dole * p(ty)));
        // zaokrúhlenie ako `round` (v ≥ 0): celá časť + 1, ak zvyšok ≥ 0,5 (v − trunc(v) je presné)
        miesanie.push(nastav(i, p(v).na(Typ::U32)));
        miesanie
            .push(nastav(kanal, p(i) + vyber((p(v) - p(i).na(Typ::F32)).vacsie_rovne(f(0.5)), u(1), u(0))));
    }
    // šachovnica pod priehľadnosťou: (v·a + s·(255 − a) + 127) / 255 – pri a = 255 presne v
    miesanie.push(nastav(alfa, p(kanaly[3])));
    miesanie.push(nastav(
        sach,
        vyber(((p(x) / k(bunka) + (p(y) + k(y0)) / k(bunka)) % u(2)).rovne(u(0)), u(0x3A), u(0x2E)),
    ));
    let zmiesaj = |kanal: PremId| (p(kanal) * p(alfa) + p(sach) * (u(255) - p(alfa)) + u(127)) / u(255);
    miesanie.push(zapis(
        von,
        p(y) * k(sirka) + p(x),
        zmiesaj(kanaly[0]) * u(65536) + zmiesaj(kanaly[1]) * u(256) + zmiesaj(kanaly[2]),
    ));
    kr.telo = vec![
        nastav(x, id(0)),
        nastav(y, id(1)),
        ak(
            p(x).mensie(k(sirka)).a(p(y).mensie(k(vyska))),
            vec![
                nastav(xa, citaj(sa, p(x))),
                nastav(ya, citaj(ra, p(y))),
                ak_inak(
                    p(xa).rovne(u(MIMO)).alebo(p(ya).rovne(u(MIMO))),
                    vec![zapis(von, p(y) * k(sirka) + p(x), k(pozadie))],
                    miesanie,
                ),
            ],
        ),
    ];
    kr
}

/// Úroveň pyramídy ako u32 (R, G, B, A little-endian).
pub fn zbal_uroven(body: &[[u8; 4]]) -> Vec<u32> {
    body.iter().map(|b| u32::from_le_bytes(*b)).collect()
}

/// Nakreslí plochu fotky `sirka × vyska` na zariadení (dnes s nahraním úrovne pri každom volaní – trvalé buffery
/// v `gpu` sú ďalší krok). `prvy_riadok` = riadok obrazovky prvého riadku plochy (šachovnica), `bunka` = veľkosť
/// bunky šachovnice v bodoch obrazovky.
#[allow(clippy::too_many_arguments)]
pub fn kresli(
    z: &dyn Zariadenie,
    kernel: &Kernel,
    uroven: &mut [u32],
    t: &Tabulky,
    pozadie: u32,
    bunka: u32,
    prvy_riadok: u32,
) -> orchidea_jadro::Vysledok<Vec<u32>> {
    let (sirka, vyska) = (t.stlpce.len(), t.riadky.len());
    let mut sa: Vec<u32> = t.stlpce.iter().map(|s| s.0).collect();
    let mut sb: Vec<u32> = t.stlpce.iter().map(|s| s.1).collect();
    let mut sw: Vec<f32> = t.stlpce.iter().map(|s| s.2).collect();
    let mut ra: Vec<u32> = t.riadky.iter().map(|s| s.0).collect();
    let mut rb: Vec<u32> = t.riadky.iter().map(|s| s.1).collect();
    let mut rw: Vec<f32> = t.riadky.iter().map(|s| s.2).collect();
    let mut von = vec![0u32; sirka * vyska];
    {
        let mut vazby = [
            DataVazby::U32(uroven),
            DataVazby::U32(&mut sa),
            DataVazby::U32(&mut sb),
            DataVazby::F32(&mut sw),
            DataVazby::U32(&mut ra),
            DataVazby::U32(&mut rb),
            DataVazby::F32(&mut rw),
            DataVazby::U32(&mut von),
        ];
        let konst = [
            Hodnota32::U32(sirka as u32),
            Hodnota32::U32(vyska as u32),
            Hodnota32::U32(t.sirka_urovne as u32),
            Hodnota32::U32(pozadie),
            Hodnota32::U32(bunka.max(1)),
            Hodnota32::U32(prvy_riadok),
        ];
        let skupiny = [(sirka as u32).div_ceil(SKUPINA), (vyska as u32).div_ceil(SKUPINA), 1];
        z.spusti(kernel, &mut vazby, &konst, skupiny)?;
    }
    Ok(von)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_gpu::texty::{Jazyk, do_textu};

    /// Kernel sa preloží do SPIR-V (Vulkan), HLSL (Direct3D 12), MSL (Metal) aj WGSL (WebGPU).
    #[test]
    fn preklad_do_jazykov_shaderov() {
        let k = kernel();
        k.over().unwrap();
        let spirv = orchidea_gpu::spirv::do_spirv(&k).unwrap();
        assert_eq!(spirv[0], 0x0723_0203, "magické číslo SPIR-V");
        for j in [Jazyk::Hlsl, Jazyk::Msl, Jazyk::Wgsl] {
            let t = do_textu(&k, j).unwrap();
            assert!(t.len() > 500, "{j:?}");
        }
    }
}
