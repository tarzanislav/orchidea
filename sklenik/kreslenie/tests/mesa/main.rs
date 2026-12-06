//! Skúška balíka KRESLENIE v skutočnom OpenGL ES (Mesa – softvérový llvmpipe v CI) ako nezávislom rozhodcovi.
//!
//! Snímky NV12 v pamäti (farebné pruhy so známymi Y'CbCr podľa BT.601/BT.709, pás hore a dole, nepárne
//! rozmery, krok riadku ≠ šírka) → `Kreslic::nahraj` + `kresli` do rámca (FBO) ako od aplikácie →
//! `glReadPixels` a porovnanie so `farby::na_rgb` (odchýlka najviac ±3 na zložku), čierne okraje pri inom
//! pomere strán, otočenie podľa `prevratit_y` (ako MPV_RENDER_PARAM_FLIP_Y) a nezmenený stav GL aplikácie.
//!
//! Predvolene vynechaná (potrebuje Mesa EGL). Spustenie:
//! `KRESLENIE_GL=1 cargo test -p sklenik-kreslenie --test mesa -- --ignored --nocapture`;
//! s `MESA_GLES_VERSION_OVERRIDE=2.0` je kontext prísne OpenGL ES 2.0 (ako vc4 na RPi 3 B+), bez neho
//! ES 3.x (ako Panfrost na S905X3) – vtedy má „aplikácia“ viazaný aj vlastný VAO.

#![cfg(target_os = "linux")]
#![deny(unsafe_code)]

mod egl;

use egl::{GL_RENDERER, GL_SHADING_LANGUAGE_VERSION, GL_VENDOR, GL_VERSION, Mesa, Ram};
use sklenik_kreslenie::farby::{Norma, na_rgb};
use sklenik_kreslenie::gl::{Gl, Kreslic, SnimkaNv12};

/// Najväčšia dovolená odchýlka zložky R', G', B' (8 bitov) medzi GL a referenčným výpočtom.
const TOLERANCIA: i32 = 3;

/// Kr, Kb podľa ITU-R BT.601 a BT.709 – vlastné hodnoty skúšky, nezávislé od balíka.
fn kr_kb(n: Norma) -> (f64, f64) {
    match n {
        Norma::Bt601 => (0.299, 0.114),
        Norma::Bt709 => (0.2126, 0.0722),
    }
}

/// Priamy prevod R'G'B' (0–1) → 8-bitové Y'CbCr v obmedzenom rozsahu (opačný smer ako balík).
fn na_ycbcr(c: [f64; 3], n: Norma) -> [u8; 3] {
    let (kr, kb) = kr_kb(n);
    let y = kr * c[0] + (1.0 - kr - kb) * c[1] + kb * c[2];
    let cb = (c[2] - y) / (2.0 * (1.0 - kb));
    let cr = (c[0] - y) / (2.0 * (1.0 - kr));
    let q = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    [q(16.0 + 219.0 * y), q(128.0 + 224.0 * cb), q(128.0 + 224.0 * cr)]
}

/// 100 % farebné pruhy (biela, žltá, azúrová, zelená, purpurová, červená, modrá, čierna) a jedna zmiešaná farba.
const PRUHY_RGB: [[f64; 3]; 9] = [
    [1.0, 1.0, 1.0],
    [1.0, 1.0, 0.0],
    [0.0, 1.0, 1.0],
    [0.0, 1.0, 0.0],
    [1.0, 0.0, 1.0],
    [1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0],
    [0.0, 0.0, 0.0],
    [0.75, 0.25, 0.5],
];
/// Y'CbCr mimo rozsahu R'G'B' – shader musí orezať (clamp) rovnako ako referenčný výpočet.
const MIMO_ROZSAHU: [u8; 3] = [200, 40, 230];
/// Pás v hornej a dolnej štvrtine obrazu (rozpoznanie otočenia).
const HORE_RGB: [f64; 3] = [0.2, 0.6, 0.9];
const DOLE_RGB: [f64; 3] = [0.9, 0.5, 0.1];

/// Skúšobná snímka NV12 v pamäti.
struct Vzor {
    nazov: String,
    w: u32,
    h: u32,
    norma: Norma,
    jas: Vec<u8>,
    krok_jas: usize,
    farba: Vec<u8>,
    krok_farba: usize,
    pruhy: Vec<[u8; 3]>,
    hore: [u8; 3],
    dole: [u8; 3],
}

impl Vzor {
    /// `navyse_*` – bajty výplne za riadkom (krok ≠ šírka); výplň je „smetie“, ktoré sa nesmie dostať do obrazu.
    /// Posledný riadok roviny je bez výplne (najkratšia dovolená dĺžka).
    fn novy(w: u32, h: u32, norma: Norma, navyse_jas: usize, navyse_farba: usize) -> Vzor {
        let mut pruhy: Vec<[u8; 3]> = PRUHY_RGB.iter().map(|&c| na_ycbcr(c, norma)).collect();
        pruhy.push(MIMO_ROZSAHU);
        let (hore, dole) = (na_ycbcr(HORE_RGB, norma), na_ycbcr(DOLE_RGB, norma));
        let (wu, hu) = (w as usize, h as usize);
        let (wc, hc) = (wu.div_ceil(2), hu.div_ceil(2));
        let (krok_jas, krok_farba) = (wu + navyse_jas, 2 * wc + navyse_farba);
        let mut jas: Vec<u8> = (0..krok_jas * hu).map(|i| (i * 37 % 251) as u8).collect();
        let mut farba: Vec<u8> = (0..krok_farba * hc).map(|i| (i * 53 % 241 + 7) as u8).collect();
        let oblast = |x: usize, y: usize| -> [u8; 3] {
            if y < hu / 4 {
                hore
            } else if y >= hu - hu / 4 {
                dole
            } else {
                pruhy[x * pruhy.len() / wu]
            }
        };
        for y in 0..hu {
            for x in 0..wu {
                jas[y * krok_jas + x] = oblast(x, y)[0];
            }
        }
        for y in 0..hc {
            for x in 0..wc {
                let c = oblast(2 * x, 2 * y);
                farba[y * krok_farba + 2 * x] = c[1];
                farba[y * krok_farba + 2 * x + 1] = c[2];
            }
        }
        jas.truncate(krok_jas * (hu - 1) + wu);
        farba.truncate(krok_farba * (hc - 1) + 2 * wc);
        let nazov = format!(
            "{w}×{h} {} krok {}/{}",
            match norma {
                Norma::Bt601 => "BT.601",
                Norma::Bt709 => "BT.709",
            },
            krok_jas,
            krok_farba
        );
        Vzor { nazov, w, h, norma, jas, krok_jas, farba, krok_farba, pruhy, hore, dole }
    }

    fn snimka(&self) -> SnimkaNv12<'_> {
        SnimkaNv12 {
            sirka: self.w,
            vyska: self.h,
            jas: &self.jas,
            krok_jas: self.krok_jas,
            farba: &self.farba,
            krok_farba: self.krok_farba,
            norma: self.norma,
        }
    }
}

/// Obdĺžnik videa v rámci so zachovaným pomerom strán (x0, y0, šírka, výška v bodoch) – vlastný výpočet skúšky.
fn obdlznik_videa(video: (u32, u32), ram: (i32, i32)) -> (f64, f64, f64, f64) {
    let (vw, vh) = (f64::from(video.0), f64::from(video.1));
    let (rw, rh) = (f64::from(ram.0), f64::from(ram.1));
    let (w, h) = if vw * rh > rw * vh { (rw, rw * vh / vw) } else { (rh * vw / vh, rh) };
    ((rw - w) / 2.0, (rh - h) / 2.0, w, h)
}

/// Bod rámca (stĺpec, riadok glReadPixels – riadok 0 je dole) pre bod obrazu (u, v), v = 0 je horný okraj.
/// `prevratit_y` ako MPV_RENDER_PARAM_FLIP_Y: zapnuté = obraz vzpriamene v rámci s počiatkom dole
/// (predvolený rámec okna), vypnuté = horný riadok obrazu je riadok 0 rámca.
fn bod(video: (u32, u32), r: &Ram, u: f64, v: f64, prevratit_y: bool) -> (usize, usize) {
    let (x0, y0, w, h) = obdlznik_videa(video, (r.w, r.h));
    let x = x0 + u * w;
    let y = if prevratit_y { y0 + (1.0 - v) * h } else { y0 + v * h };
    ((x.floor() as usize).min(r.w as usize - 1), (y.floor() as usize).min(r.h as usize - 1))
}

fn odchylka(a: [u8; 3], b: [u8; 3]) -> i32 {
    a.iter().zip(b).map(|(&x, y)| (i32::from(x) - i32::from(y)).abs()).max().unwrap_or(0)
}

/// Výsledok jedného kreslenia.
#[derive(Default)]
struct Vysledok {
    bodov: usize,
    najvacsia: i32,
    okraj_bodov: usize,
    okraj_zlych: usize,
}

/// Porovná nakreslený rámec so vzorom: pruhy (3 výšky), pás hore a dole, čierne okraje mimo obrazu.
fn over(
    body: &[u8],
    r: &Ram,
    vz: &Vzor,
    prevratit_y: bool,
    chyby: &mut Vec<String>,
    popis: &str,
) -> Vysledok {
    let mut v = Vysledok::default();
    let video = (vz.w, vz.h);
    let n = vz.pruhy.len();
    let mut ciele: Vec<(f64, f64, [u8; 3], String)> = Vec::new();
    for (i, p) in vz.pruhy.iter().enumerate() {
        for vy in [0.35, 0.5, 0.65] {
            ciele.push(((i as f64 + 0.5) / n as f64, vy, *p, format!("pruh {i}")));
        }
    }
    for u in [0.2, 0.5, 0.8] {
        ciele.push((u, 0.125, vz.hore, "pás hore".into()));
        ciele.push((u, 0.875, vz.dole, "pás dole".into()));
    }
    for (u, vy, ycc, meno) in ciele {
        let (x, y) = bod(video, r, u, vy, prevratit_y);
        let i = (y * r.w as usize + x) * 4;
        let dostal = [body[i], body[i + 1], body[i + 2]];
        let caka = na_rgb(ycc[0], ycc[1], ycc[2], vz.norma);
        let o = odchylka(dostal, caka);
        v.bodov += 1;
        v.najvacsia = v.najvacsia.max(o);
        if o > TOLERANCIA || body[i + 3] != 255 {
            chyby.push(format!(
                "{popis}: {meno} (bod {x},{y}): GL {:?} alfa {}, čaká sa {caka:?} (Y'CbCr {ycc:?}) – odchýlka {o}",
                dostal,
                body[i + 3]
            ));
        }
    }
    // okraje: stred bodu aspoň 1 bod mimo obdĺžnika obrazu → presne čierna, nepriehľadná
    let (x0, y0, w, h) = obdlznik_videa(video, (r.w, r.h));
    let mut prva_zla = None;
    for y in 0..r.h as usize {
        for x in 0..r.w as usize {
            let (cx, cy) = (x as f64 + 0.5, y as f64 + 0.5);
            if cx > x0 - 1.0 && cx < x0 + w + 1.0 && cy > y0 - 1.0 && cy < y0 + h + 1.0 {
                continue;
            }
            v.okraj_bodov += 1;
            let i = (y * r.w as usize + x) * 4;
            if body[i..i + 4] != [0, 0, 0, 255] {
                v.okraj_zlych += 1;
                prva_zla.get_or_insert((x, y, [body[i], body[i + 1], body[i + 2], body[i + 3]]));
            }
        }
    }
    if let Some((x, y, b)) = prva_zla {
        chyby.push(format!("{popis}: okraj nie je čierny – {} bodov, prvý {x},{y} = {b:?}", v.okraj_zlych));
    }
    v
}

#[test]
#[ignore = "potrebuje Mesa EGL a OpenGL ES – v CI: KRESLENIE_GL=1 cargo test -p sklenik-kreslenie -- --ignored"]
fn kreslenie_v_mesa() {
    if std::env::var("KRESLENIE_GL").as_deref() != Ok("1") {
        println!("KRESLENIE: skúška v Mesa vynechaná (KRESLENIE_GL≠1)");
        return;
    }
    let mesa = Mesa::otvor().unwrap_or_else(|e| panic!("kontext Mesa: {e}"));
    let prisne = mesa.prisne_es2();
    println!("KRESLENIE {}", mesa.popis);
    println!("KRESLENIE GL_VENDOR={}", mesa.retazec_gl(GL_VENDOR));
    println!("KRESLENIE GL_RENDERER={}", mesa.retazec_gl(GL_RENDERER));
    println!("KRESLENIE GL_VERSION={}", mesa.retazec_gl(GL_VERSION));
    println!("KRESLENIE GL_SHADING_LANGUAGE_VERSION={}", mesa.retazec_gl(GL_SHADING_LANGUAGE_VERSION));
    let ano = |b: bool| if b { "áno" } else { "nie" };
    println!(
        "KRESLENIE najväčšia textúra {} · presne OpenGL ES 2.0: {} · VAO aplikácie viazaný: {} · \
         GL_EXT_unpack_subimage: {} · GL_OES_EGL_image_external: {}",
        mesa.max_textura(),
        ano(prisne),
        ano(mesa.ma_vao()),
        ano(mesa.rozsirenie("GL_EXT_unpack_subimage")),
        ano(mesa.rozsirenie("GL_OES_EGL_image_external"))
    );
    if std::env::var("MESA_GLES_VERSION_OVERRIDE").as_deref() == Ok("2.0") {
        assert!(prisne, "MESA_GLES_VERSION_OVERRIDE=2.0, ale kontext nie je OpenGL ES 2.0");
    }
    assert_eq!(mesa.chyba(), 0, "chyba GL po vytvorení kontextu");

    let mut chyby: Vec<String> = Vec::new();

    // referenčný výpočet balíka je inverzný k priamemu prevodu (nezávislá kontrola modulu farby)
    for n in [Norma::Bt601, Norma::Bt709] {
        for c in PRUHY_RGB {
            let ycc = na_ycbcr(c, n);
            let rgb = c.map(|z| (z * 255.0).round() as u8);
            let o = odchylka(na_rgb(ycc[0], ycc[1], ycc[2], n), rgb);
            if o > 2 {
                chyby.push(format!(
                    "farby::na_rgb({ycc:?}, {n:?}) = {:?}, R'G'B' {rgb:?}",
                    na_rgb(ycc[0], ycc[1], ycc[2], n)
                ));
            }
        }
    }

    let gl = Gl::nacitaj(&mut |m| mesa.ziskaj(m)).unwrap_or_else(|e| panic!("{e}"));
    let mut k = Kreslic::novy(gl).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(mesa.chyba(), 0, "chyba GL po Kreslic::novy");

    let ramy: Vec<Ram> = [(320, 180), (300, 300)]
        .iter()
        .map(|&(w, h)| mesa.novy_ram(w, h).unwrap_or_else(|e| panic!("{e}")))
        .collect();

    // „aplikácia“ má svoj stav – po každom nahratí a kreslení musí ostať rovnaký
    let cudzi = mesa.nastav_cudzi_stav().unwrap_or_else(|e| panic!("stav aplikácie: {e}"));
    assert_eq!(mesa.chyba(), 0, "chyba GL po nastavení stavu aplikácie");
    let mut zmeny_stavu = 0;
    let mut kontrola_stavu = |kde: &str, pred: &egl::Stav, chyby: &mut Vec<String>| {
        let po = mesa.stav();
        if po != *pred {
            zmeny_stavu += 1;
            chyby.push(format!("{kde}: stav GL aplikácie sa zmenil\n  pred {pred:?}\n  po   {po:?}"));
        }
        let e = mesa.chyba();
        if e != 0 {
            chyby.push(format!("{kde}: chyba GL 0x{e:X}"));
        }
    };

    // pred prvou snímkou: len čierny rámec
    let pred = mesa.stav();
    k.kresli(ramy[0].fbo, ramy[0].w, ramy[0].h, false);
    kontrola_stavu("kreslenie bez snímky", &pred, &mut chyby);
    let body = mesa.citaj(&ramy[0]);
    if body.chunks(4).any(|b| b != [0, 0, 0, 255]) {
        chyby.push("kreslenie bez snímky: rámec nie je celý čierny".into());
    }

    // prekryv (titulky): červený obdĺžnik 4×2 s plným krytím a bod s polovičným krytím (predvynásobená farba)
    // na (2, 1) od horného okraja obrazu; bez otočenia je horný okraj obrazu riadok 0 rámca
    let mut rgba = [255u8, 0, 0, 255].repeat(8);
    rgba[28..32].copy_from_slice(&[0, 0, 128, 128]);
    let pred = mesa.stav();
    k.nahraj_prekryv(4, 2, &rgba).unwrap_or_else(|e| panic!("prekryv: {e}"));
    k.kresli_prekryv(ramy[0].fbo, ramy[0].w, ramy[0].h, false, (2, 1, 4, 2));
    kontrola_stavu("prekryv", &pred, &mut chyby);
    let body = mesa.citaj(&ramy[0]);
    let w0 = ramy[0].w as usize;
    for (i, b) in body.chunks(4).enumerate() {
        let (x, y) = (i % w0, i / w0);
        let ocakavane = match (x, y) {
            (5, 2) => [0, 0, 128, 255],
            (2..=5, 1..=2) => [255, 0, 0, 255],
            _ => [0, 0, 0, 255],
        };
        if b.iter().zip(ocakavane).any(|(&a, o): (&u8, u8)| (a as i32 - o as i32).abs() > 2) {
            chyby.push(format!("prekryv: bod ({x}, {y}) je {b:?}, čakané {ocakavane:?}"));
            break;
        }
    }
    assert!(k.nahraj_prekryv(4, 2, &rgba[..8]).is_err(), "krátky prekryv je chyba");

    // nesprávne snímky: chyba, nie pád ani zápis mimo
    let pred = mesa.stav();
    for (meno, w, h, jas, farba) in [
        ("nulová výška", 64u32, 0u32, 64usize, 64usize),
        ("nulová šírka", 0, 64, 0, 0),
        ("krátka rovina jasu", 64, 64, 64 * 63, 64 * 32),
        ("krátka rovina farby", 64, 64, 64 * 64, 64 * 31),
    ] {
        let (j, f) = (vec![16u8; jas], vec![128u8; farba]);
        let s = SnimkaNv12 {
            sirka: w,
            vyska: h,
            jas: &j,
            krok_jas: w as usize,
            farba: &f,
            krok_farba: 2 * (w as usize).div_ceil(2),
            norma: Norma::Bt601,
        };
        if k.nahraj(&s).is_ok() {
            chyby.push(format!("nahraj: {meno} prijatá"));
        }
    }
    kontrola_stavu("nesprávne snímky", &pred, &mut chyby);

    let vzory = [
        Vzor::novy(1280, 720, Norma::podla_vysky(720), 0, 0),
        Vzor::novy(640, 480, Norma::Bt601, 0, 0),
        Vzor::novy(1918, 1078, Norma::podla_vysky(1078), 66, 66),
        Vzor::novy(721, 405, Norma::podla_vysky(405), 0, 0),
        Vzor::novy(175, 99, Norma::Bt601, 5, 3),
        Vzor::novy(1280, 720, Norma::Bt601, 0, 0),
    ];
    assert_eq!(vzory[0].norma, Norma::Bt709);
    assert_eq!(vzory[2].norma, Norma::Bt709);
    assert_eq!(vzory[3].norma, Norma::Bt601);
    // skúška rozlíši normu: rovnaké Y'CbCr dajú v BT.601 a BT.709 zreteľne iné R'G'B'
    let rozdiel_noriem = vzory[5]
        .pruhy
        .iter()
        .map(|p| odchylka(na_rgb(p[0], p[1], p[2], Norma::Bt601), na_rgb(p[0], p[1], p[2], Norma::Bt709)))
        .max()
        .unwrap_or(0);
    assert!(rozdiel_noriem > 4 * TOLERANCIA, "pruhy nerozlíšia normu ({rozdiel_noriem})");

    let mut najvacsia = 0;
    let mut bodov = 0;
    for vz in &vzory {
        let pred = mesa.stav();
        if let Err(e) = k.nahraj(&vz.snimka()) {
            chyby.push(format!("{}: nahraj zlyhalo: {e}", vz.nazov));
            continue;
        }
        kontrola_stavu(&format!("{} nahraj", vz.nazov), &pred, &mut chyby);
        for r in &ramy {
            for prevratit_y in [false, true] {
                let pred = mesa.stav();
                k.kresli(r.fbo, r.w, r.h, prevratit_y);
                let popis = format!("{} → rámec {}×{} prevratit_y={prevratit_y}", vz.nazov, r.w, r.h);
                kontrola_stavu(&popis, &pred, &mut chyby);
                let body = mesa.citaj(r);
                let v = over(&body, r, vz, prevratit_y, &mut chyby, &popis);
                najvacsia = najvacsia.max(v.najvacsia);
                bodov += v.bodov;
                println!(
                    "KRESLENIE {popis}: {} bodov obrazu, najväčšia odchýlka {} · okraj {} bodov, nečiernych {}",
                    v.bodov, v.najvacsia, v.okraj_bodov, v.okraj_zlych
                );
            }
        }
    }

    println!(
        "KRESLENIE SÚHRN: {} snímok × {} rámce × 2 otočenia, {bodov} bodov obrazu, najväčšia odchýlka {najvacsia} \
         (tolerancia ±{TOLERANCIA}), zmien stavu GL aplikácie {zmeny_stavu}, chýb {}",
        vzory.len(),
        ramy.len(),
        chyby.len()
    );

    drop(k);
    mesa.zmaz_cudzi_stav(cudzi);
    for r in &ramy {
        mesa.zmaz_ram(r);
    }
    assert_eq!(mesa.chyba(), 0, "chyba GL pri upratovaní");
    assert!(chyby.is_empty(), "{} chýb:\n{}", chyby.len(), chyby.join("\n"));
}
