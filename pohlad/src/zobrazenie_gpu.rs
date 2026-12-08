//! V3 krok 3 – zobrazenie fotky na GPU (grafické používateľské rozhranie (Lupeň) – kreslenie na GPU).
//!
//! Kernel v jazyku kernelov balíka `gpu` nakreslí plochu fotky v okne: pre každý bod obrazovky zmieša štyri susedné
//! body úrovne pyramídy (bilineárne), zaokrúhli a pri priehľadnosti zloží so šachovnicou – to isté ako kreslenie
//! na procesore (`Snimka::bod_stlpca` a `na_pozadi`). Súradnice (stĺpce, riadky úrovne a váhy) spočíta procesor raz
//! za snímku do malých tabuliek ([`Tabulky`]); kernel potom používa len sčítanie, odčítanie, násobenie, celočíselné
//! delenie a prevod – tie sú na každom GPU presne zaokrúhlené (E0, časť 2), výsledok je preto bod po bode rovnaký.
//!
//! Živé úpravy (Svetlo, sýtosť, teplota – [`UpravaBodov`]) kernel urobí sám na štyroch bodoch pred miešaním, takže
//! úroveň pyramídy ostáva bez zmeny a procesor ju pri ťahaní posuvníka nepočíta nanovo. Sýtosť delí (presnosť delenia
//! na GPU nie je zaručená – hranica 1/255 ako v pláne V3).
//!
//! Úroveň pyramídy je v bufferi u32 (bajty R, G, B, A v poradí little-endian), výsledok XRGB (0xRRGGBB).

use orchidea_gpu::ir::*;
use orchidea_gpu::zariadenie::{DataVazby, Hodnota32, VazbaBufferu, Zariadenie};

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

/// Živá úprava bodov úrovne pred miešaním (V2 – náhľad počas ťahania posuvníka): to isté ako `Snimka::s_upravou`
/// (`upravene_body`) na procesore, len pre body, ktoré kernel práve číta (úroveň pyramídy ostáva
/// v pamäti zariadenia bez zmeny).
#[derive(Debug, Clone, PartialEq)]
pub enum UpravaBodov {
    /// bez úpravy
    Ziadna,
    /// bodová úprava Svetlo: nová hodnota pre R, G aj B (`upravy::tabulka_bodovej`)
    Tabulka(Box<[u8; 256]>),
    /// sýtosť – násobok (`upravy::sytost_bodu`)
    Sytost(f32),
    /// teplota – matica v lineárnom sRGB (`upravy::tabulky_nahladu_matice`)
    Matica([[f32; 3]; 3]),
}

impl UpravaBodov {
    /// Režim pre kernel a obsah tabuliek `tab_u` (u32) a `tab_f` (f32).
    fn data(&self) -> (u32, Vec<u32>, Vec<f32>) {
        let jedna_255 = || crate::upravy::jedna_255().to_vec();
        match self {
            UpravaBodov::Ziadna => (0, vec![0], vec![0.0]),
            UpravaBodov::Tabulka(t) => (1, t.iter().map(|&v| v as u32).collect(), vec![0.0]),
            UpravaBodov::Matica(m) => {
                let (lin, kod) = crate::upravy::tabulky_nahladu_matice();
                let mut f = lin.clone();
                f.extend(m.iter().flatten());
                (2, kod.iter().map(|&v| v as u32).collect(), f)
            }
            UpravaBodov::Sytost(n) => {
                let mut f = jedna_255();
                f.push(*n);
                (3, vec![0], f)
            }
        }
    }
}

/// Kernel zobrazenia fotky. Väzby: úroveň (u32), stĺpce a, b (u32 striedavo), riadky a, b (u32 striedavo), váhy
/// stĺpcov a riadkov (f32), výsledok (u32 XRGB), tabuľky živej úpravy (u32, f32 – [`UpravaBodov`]). Konštanty: šírka a výška
/// plochy, šírka úrovne, pozadie, veľkosť bunky šachovnice, riadok obrazovky prvého riadku plochy, režim úpravy.
pub fn kernel() -> Kernel {
    let mut kr = Kernel::novy("zobrazenie fotky", [SKUPINA, SKUPINA, 1]);
    let uroven = kr.vazba("uroven", Typ::U32, Pristup::Citanie);
    // stĺpce a riadky: body a, b striedavo; váhy stĺpcov a za nimi váhy riadkov (najviac 8 bufferov)
    let stlpce = kr.vazba("stlpce", Typ::U32, Pristup::Citanie);
    let riadky = kr.vazba("riadky", Typ::U32, Pristup::Citanie);
    let vahy = kr.vazba("vahy", Typ::F32, Pristup::Citanie);
    let von = kr.vazba("von", Typ::U32, Pristup::Zapis);
    let (tab_u, tab_f) =
        (kr.vazba("tab_u", Typ::U32, Pristup::Citanie), kr.vazba("tab_f", Typ::F32, Pristup::Citanie));
    let sirka = kr.konstanta("sirka", Typ::U32);
    let vyska = kr.konstanta("vyska", Typ::U32);
    let uw = kr.konstanta("sirka_urovne", Typ::U32);
    let pozadie = kr.konstanta("pozadie", Typ::U32);
    let bunka = kr.konstanta("bunka", Typ::U32);
    let y0 = kr.konstanta("prvy_riadok", Typ::U32);
    let rezim = kr.konstanta("uprava", Typ::U32);
    let u32v = |kr: &mut Kernel| kr.premenna(Typ::U32);
    let (x, y, xa, xb, ya, yb) =
        (u32v(&mut kr), u32v(&mut kr), u32v(&mut kr), u32v(&mut kr), u32v(&mut kr), u32v(&mut kr));
    let (bp, bq, br, bs) = (u32v(&mut kr), u32v(&mut kr), u32v(&mut kr), u32v(&mut kr));
    let kanaly = [u32v(&mut kr), u32v(&mut kr), u32v(&mut kr), u32v(&mut kr)];
    let (i, sach, alfa) = (u32v(&mut kr), u32v(&mut kr), u32v(&mut kr));
    let (tx, ty, v) = (kr.premenna(Typ::F32), kr.premenna(Typ::F32), kr.premenna(Typ::F32));
    let f32v = |kr: &mut Kernel| kr.premenna(Typ::F32);
    let c = [f32v(&mut kr), f32v(&mut kr), f32v(&mut kr)];
    let d = [f32v(&mut kr), f32v(&mut kr), f32v(&mut kr)];
    let (w, jas, nasobok) = (f32v(&mut kr), f32v(&mut kr), f32v(&mut kr));
    let o = [u32v(&mut kr), u32v(&mut kr), u32v(&mut kr)];
    let ii = u32v(&mut kr);
    // zložka c (0 = R … 3 = A) bodu ako f32
    let zlozka = |b: PremId, c: u32| ((p(b) / u(1 << (8 * c))) % u(256)).na(Typ::F32);
    // 8-bitová zložka c bodu ako index tabuľky
    let bajt = |b: PremId, c: u32| (p(b) / u(1 << (8 * c))) % u(256);
    // `round` pre w ≥ 0 (ako pri miešaní nižšie) do premennej ii
    let zaokruhli = |w: PremId| {
        vec![
            nastav(ii, p(w).na(Typ::U32)),
            nastav(ii, p(ii) + vyber((p(w) - p(ii).na(Typ::F32)).vacsie_rovne(f(0.5)), u(1), u(0))),
        ]
    };
    // nové zložky o[0..3] späť do bodu b (alfa ostáva)
    let zloz = |b: PremId| {
        nastav(b, p(o[0]) + p(o[1]) * u(256) + p(o[2]) * u(65536) + (p(b) / u(1 << 24)) * u(1 << 24))
    };
    let mut bodova = Vec::new();
    let mut matica = Vec::new();
    let mut sytost = Vec::new();
    for b in [bp, bq, br, bs] {
        // Svetlo: t[r], t[g], t[b]
        for (j, &oj) in o.iter().enumerate() {
            bodova.push(nastav(oj, citaj(tab_u, bajt(b, j as u32))));
        }
        bodova.push(zloz(b));
        // teplota: lineárne svetlo, riadok matice (m0·c0 + m1·c1) + m2·c2, kod[round(clamp(v)·4095)]
        for (j, &cj) in c.iter().enumerate() {
            matica.push(nastav(cj, citaj(tab_f, bajt(b, j as u32))));
        }
        for (j, &oj) in o.iter().enumerate() {
            let m = |s: u32| citaj(tab_f, u(256 + 3 * j as u32 + s));
            matica.push(nastav(w, m(0) * p(c[0]) + m(1) * p(c[1]) + m(2) * p(c[2])));
            matica.push(nastav(w, p(w).max(f(0.0)).min(f(1.0)) * f(4095.0)));
            matica.extend(zaokruhli(w));
            matica.push(nastav(oj, citaj(tab_u, p(ii))));
        }
        matica.push(zloz(b));
        // sýtosť – `upravy::sytost_bodu` v tom istom poradí operácií
        for (j, &cj) in c.iter().enumerate() {
            sytost.push(nastav(cj, citaj(tab_f, bajt(b, j as u32))));
        }
        sytost.push(nastav(jas, f(0.2126) * p(c[0]) + f(0.7152) * p(c[1]) + f(0.0722) * p(c[2])));
        for j in 0..3 {
            sytost.push(nastav(d[j], p(c[j]) - p(jas)));
        }
        sytost.push(nastav(nasobok, citaj(tab_f, u(256)).max(f(0.0))));
        for &dj in &d {
            sytost.push(nastav(w, p(jas) + p(nasobok) * p(dj)));
            sytost.push(ak_inak(
                p(w).vacsie(f(1.0)).a(p(dj).vacsie(f(0.0))),
                vec![nastav(nasobok, p(nasobok).min((f(1.0) - p(jas)) / p(dj)))],
                vec![ak(
                    p(w).mensie(f(0.0)).a(p(dj).mensie(f(0.0))),
                    vec![nastav(nasobok, p(nasobok).min(-p(jas) / p(dj)))],
                )],
            ));
        }
        for (&dj, &oj) in d.iter().zip(&o) {
            sytost.push(nastav(w, (p(jas) + p(nasobok) * p(dj)).max(f(0.0)).min(f(1.0)) * f(255.0)));
            sytost.extend(zaokruhli(w));
            sytost.push(nastav(oj, p(ii)));
        }
        sytost.push(zloz(b));
    }
    let mut miesanie = vec![
        nastav(xb, citaj(stlpce, p(x) * u(2) + u(1))),
        nastav(yb, citaj(riadky, p(y) * u(2) + u(1))),
        nastav(tx, citaj(vahy, p(x))),
        nastav(ty, citaj(vahy, k(sirka) + p(y))),
        nastav(bp, citaj(uroven, p(ya) * k(uw) + p(xa))),
        nastav(bq, citaj(uroven, p(ya) * k(uw) + p(xb))),
        nastav(br, citaj(uroven, p(yb) * k(uw) + p(xa))),
        nastav(bs, citaj(uroven, p(yb) * k(uw) + p(xb))),
        ak(k(rezim).rovne(u(1)), bodova),
        ak(k(rezim).rovne(u(2)), matica),
        ak(k(rezim).rovne(u(3)), sytost),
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
                nastav(xa, citaj(stlpce, p(x) * u(2))),
                nastav(ya, citaj(riadky, p(y) * u(2))),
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

/// Najmenší obdĺžnik úrovne (x0, y0, x1, y1 vrátane), ktorý kernel podľa tabuliek číta; `None`, ak je celá plocha
/// mimo obrazu. Pri priblížení je to len časť úrovne – do zariadenia sa nahrá menej (chladný systém).
pub fn rozsah_vyrezu(t: &Tabulky) -> Option<[u32; 4]> {
    let rozsah = |v: &[(u32, u32, f32)]| {
        v.iter().filter(|s| s.0 != MIMO).fold(None, |r: Option<(u32, u32)>, s| {
            let (lo, hi) = (s.0.min(s.1), s.0.max(s.1));
            Some(r.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))))
        })
    };
    let ((x0, x1), (y0, y1)) = (rozsah(&t.stlpce)?, rozsah(&t.riadky)?);
    Some([x0, y0, x1, y1])
}

/// Tabuľky so súradnicami vo výreze `r` z [`rozsah_vyrezu`] (body mimo obrazu ostávajú [`MIMO`]).
pub fn tabulky_vo_vyreze(t: &Tabulky, r: [u32; 4]) -> Tabulky {
    let posun = |v: &[(u32, u32, f32)], o: u32| -> Vec<(u32, u32, f32)> {
        v.iter().map(|&(a, b, w)| if a == MIMO { (a, b, w) } else { (a - o, b - o, w) }).collect()
    };
    Tabulky {
        uroven: t.uroven,
        sirka_urovne: (r[2] - r[0] + 1) as usize,
        stlpce: posun(&t.stlpce, r[0]),
        riadky: posun(&t.riadky, r[1]),
    }
}

/// Body výrezu `r` úrovne so šírkou `sirka` ako u32 (R, G, B, A little-endian), po riadkoch výrezu.
pub fn zbal_vyrez(body: &[[u8; 4]], sirka: usize, r: [u32; 4]) -> Vec<u32> {
    let [x0, y0, x1, y1] = r.map(|v| v as usize);
    (y0..=y1)
        .flat_map(|y| body[y * sirka + x0..=y * sirka + x1].iter().map(|b| u32::from_le_bytes(*b)))
        .collect()
}

/// Nakreslí plochu fotky `sirka × vyska` na zariadení. Úroveň (u32) je trvalý buffer zariadenia (nahraný raz)
/// alebo dáta z procesora (nahrajú sa pri volaní). `prvy_riadok` = riadok obrazovky prvého riadku plochy
/// (šachovnica), `bunka` = veľkosť bunky šachovnice v bodoch obrazovky.
#[allow(clippy::too_many_arguments)]
pub fn kresli(
    z: &dyn Zariadenie,
    kernel: &Kernel,
    uroven: VazbaBufferu<'_>,
    t: &Tabulky,
    pozadie: u32,
    bunka: u32,
    prvy_riadok: u32,
    uprava: &UpravaBodov,
) -> orchidea_jadro::Vysledok<Vec<u32>> {
    let (sirka, vyska) = (t.stlpce.len(), t.riadky.len());
    let (rezim, mut tab_u, mut tab_f) = uprava.data();
    let mut stlpce: Vec<u32> = t.stlpce.iter().flat_map(|s| [s.0, s.1]).collect();
    let mut riadky: Vec<u32> = t.riadky.iter().flat_map(|s| [s.0, s.1]).collect();
    let mut vahy: Vec<f32> = t.stlpce.iter().chain(&t.riadky).map(|s| s.2).collect();
    let mut von = vec![0u32; sirka * vyska];
    {
        let mut vazby = [
            uroven,
            VazbaBufferu::Data(DataVazby::U32(&mut stlpce)),
            VazbaBufferu::Data(DataVazby::U32(&mut riadky)),
            VazbaBufferu::Data(DataVazby::F32(&mut vahy)),
            VazbaBufferu::Data(DataVazby::U32(&mut von)),
            VazbaBufferu::Data(DataVazby::U32(&mut tab_u)),
            VazbaBufferu::Data(DataVazby::F32(&mut tab_f)),
        ];
        let konst = [
            Hodnota32::U32(sirka as u32),
            Hodnota32::U32(vyska as u32),
            Hodnota32::U32(t.sirka_urovne as u32),
            Hodnota32::U32(pozadie),
            Hodnota32::U32(bunka.max(1)),
            Hodnota32::U32(prvy_riadok),
            Hodnota32::U32(rezim),
        ];
        let skupiny = [(sirka as u32).div_ceil(SKUPINA), (vyska as u32).div_ceil(SKUPINA), 1];
        z.spusti_vazby(kernel, &mut vazby, &konst, skupiny)?;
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
