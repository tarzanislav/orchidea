//! Obrazovky TV (Domov, server médií, Živá TV, knižnica VOD, Doplnky, Nastavenia) pri režimoch **1280 × 720,
//! 1920 × 1080 a 3840 × 2160** (vlastník 6. 12. 16:47: rozloženie dynamické pre FHD aj 4K, aj 720p). Obrazovky sú v bodoch 1920 × 1080 a kreslia sa v mierke režimu (2/3, 1, 2):
//! rozmer obrazu zodpovedá režimu, práve jeden rámik zamerania, text v bezpečnej ploche a nie menší ako popis,
//! kontrast nameraný na obrazových bodoch daného režimu; pri 4K je obraz **kreslený v plnom rozlíšení** (nie
//! zväčšenina 1080p) a rozloženie je rovnaké (4K zmenšené 2 × 2 sa zhoduje s 1080p).
//!
//! Len na x86-64 (4K plátno má 33 MB – na slabých zariadeniach a ARMv6 s 512 MB sa skúška vynechá).

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::doplnky::{KartaDoplnku, PrehladDoplnkov, RiadokKatalogu, TvarKarty, UdalostPrehladu};
use orchidea_tv::iptv::{
    DruhVod, KniznicaVod, PolozkaVod, StanicaZoznamu, UdajeStanic, UdajeVod, UdalostVod, ZivaTv,
};
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::nastavenia::{
    DruhVystupu, NastaveniaSystemu, OstrostRozhrania, Pripojenie, RezimObrazu, UdajeSystemu, VystupZvuku,
};
use orchidea_tv::s3::{
    DetailS3, DomovS3, DruhZoznamu, KniznicaS3, PolozkaNavigacie, UdalostDetailuS3, UdalostDomovaS3,
    UdalostKniznice, UdalostZoznamov, Zalozka, ZoznamTitulov, ZoznamyS3, menu_s3,
};
use orchidea_tv::texty::Jazyk;
use orchidea_tv::{Domov, Kluc, Udalost};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_AKCIA_BEZ_OREZANIA_X, TV_AKCIA_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

/// Režimy obrazovky: (meno, mierka kreslenia).
const REZIMY: [(&str, f32); 3] = [("1280×720", 2.0 / 3.0), ("1920×1080", 1.0), ("3840×2160", 2.0)];

fn stupnica(vp: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp))
}

fn vzhlad() -> Vzhlad<'static> {
    Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }
}

/// Kreslenie obrazovky v mierke režimu.
type Kreslenie = Box<dyn Fn(f32) -> Kreslic>;

/// Obrazovky na skúšku: meno, najmenší povolený text (popis jej stupnice) a kreslenie v mierke.
fn obrazovky(vp: VelkostPisma) -> Vec<(&'static str, f32, Kreslenie)> {
    let st = stupnica(vp);
    let p = st.popis.velkost;
    // H116: pod plagátmi názov (2/3 popisu) a rok – najmenší rez obrazoviek s mriežkou či radmi plagátov
    let pk = st.rok_karty().velkost;
    let mut v: Vec<(&'static str, f32, Kreslenie)> = Vec::new();
    // Domov TV (stupnica udalosťou Obrazovka; obrázky Pokračovať v mierke režimu)
    v.push((
        "Domov",
        p,
        Box::new(move |m| {
            let mut d = Domov::novy(ukazka::udaje(Jazyk::Sk, true, m));
            d.udalost(Udalost::Obrazovka(st));
            kreslenie::domov(&d, &vzhlad(), m)
        }),
    ));
    // domov servera médií s ľavým menu
    let d = ukazka::domov_s3();
    let obr = ukazka::obrazky_s3(&d);
    let mut ds = DomovS3::novy(d, st);
    ds.nastav_lavy_okraj(menu_s3(st, PolozkaNavigacie::Domov, false).sirka());
    for (id, p) in obr {
        ds.udalost(UdalostDomovaS3::Obrazok(id, p));
    }
    v.push(("domov S3", pk, Box::new(move |m| ds.kresli(&vzhlad(), m))));
    // knižnica S3
    let mut kn = KniznicaS3::nova(st, Zalozka::Filmy);
    kn.nastav_lavy_okraj(menu_s3(st, PolozkaNavigacie::Filmy, false).sirka());
    let f = kn.potrebna_strana().expect("žiadosť o stranu");
    let seria = f.druh.clone().unwrap_or_default();
    kn.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3(&seria, 0, 60, None))));
    for (i, z) in kn.potrebne_obrazky().into_iter().enumerate() {
        kn.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
    }
    v.push(("knižnica S3", pk, Box::new(move |m| kn.kresli(&vzhlad(), m))));
    // detail filmu
    let mut de = DetailS3::novy(ukazka::detail_filmu_s3(), st);
    for (i, z) in de.potrebne_obrazky().into_iter().enumerate() {
        let w = z.sirka as usize;
        de.udalost(UdalostDetailuS3::Obrazok(z.id, ukazka::obrazok_s3(i + 3, w, w * 9 / 16)));
    }
    // H238: písmo detailu je polovičné – najmenší rez je popis stupnice detailu
    let pd = de.stupnica().popis.velkost;
    v.push(("detail S3", pd, Box::new(move |m| de.kresli(&vzhlad(), m))));
    // Živá TV
    let stanice: Vec<StanicaZoznamu> = (0..60)
        .map(|i| StanicaZoznamu {
            cislo: i + 1,
            meno: format!("Stanica {}", i + 1),
            skupina: Some(["Správy", "Šport", "Filmy"][i as usize % 3].into()),
            logo: false,
            archiv: i % 4 == 0,
        })
        .collect();
    let zt = ZivaTv::nova(st, UdajeStanic { zdroj: "Domáca IPTV".into(), stanice, ..UdajeStanic::default() });
    // H116: mená staníc, stĺpec kategórií a hlavička o 1/3 menšie – najmenší rez názvu karty
    v.push(("Živá TV", st.nazov_karty().velkost, Box::new(move |m| zt.kresli(&vzhlad(), m))));
    // Moje zoznamy
    let mut zo = ZoznamyS3::nova(st);
    zo.nastav_lavy_okraj(menu_s3(st, PolozkaNavigacie::MojeZoznamy, false).sirka());
    zo.udalost(UdalostZoznamov::Zoznamy(
        (1..=12)
            .map(|i| ZoznamTitulov {
                id: i.to_string(),
                meno: format!("Zoznam {i}"),
                pocet: Some(i * 7),
                druh: if i == 1 { DruhZoznamu::Oblubene } else { DruhZoznamu::Vlastny },
                prevzaty: i % 3 == 0,
                zdielany: i % 4 == 0,
            })
            .collect(),
    ));
    zo.udalost(UdalostZoznamov::Kluc(Kluc::Vpravo));
    // H238: počet titulov jemne menší ako rok karty
    let pz = orchidea_tv::s3::zoznamy::najmensie_pismo(&st);
    v.push(("Moje zoznamy", pz, Box::new(move |m| zo.kresli(&vzhlad(), m))));
    // knižnica VOD (IPTV)
    let mut vod = KniznicaVod::nova(
        st,
        UdajeVod { zdroj: "Domáca IPTV".into(), ..UdajeVod::default() },
        DruhVod::Filmy,
    );
    while let Some(z) = vod.potrebne_polozky() {
        let polozky = (0..40)
            .map(|i| PolozkaVod {
                id: i,
                meno: format!("Film {i}"),
                rok: Some(2000 + i as u32),
                plagat: true,
            })
            .collect();
        vod.udalost(UdalostVod::Polozky { ziadost: z, polozky });
    }
    vod.udalost(UdalostVod::Kluc(Kluc::Vpravo));
    vod.udalost(UdalostVod::Kluc(Kluc::Vpravo));
    for (d, id) in vod.potrebne_plagaty() {
        vod.udalost(UdalostVod::Plagat(d, id, ukazka::obrazok_s3(id as usize, 200, 300)));
    }
    v.push(("knižnica VOD", pk, Box::new(move |m| vod.kresli(&vzhlad(), m))));
    // prehľad Doplnkov
    let r = |n: &str, t: TvarKarty| RiadokKatalogu {
        nazov: n.into(),
        tvar: t,
        zanre: vec![],
        strankovany: false,
    };
    let mut dp = PrehladDoplnkov::novy(
        st,
        vec![
            r("Populárne filmy", TvarKarty::Plagat),
            r("Kanály", TvarKarty::Stvorec),
            r("Novinky", TvarKarty::Siroky),
        ],
    );
    for _ in 0..3 {
        for z in dp.potrebne_riadky() {
            let polozky = (0..12)
                .map(|i| KartaDoplnku {
                    id: format!("{}-{i}", z.riadok),
                    nazov: format!("Titul {i}"),
                    rok: Some(format!("{}", 2010 + i)),
                    plagat: true,
                })
                .collect();
            dp.udalost(UdalostPrehladu::Polozky { ziadost: z, polozky, koniec: true });
        }
    }
    v.push(("prehľad Doplnkov", pk, Box::new(move |m| dp.kresli(&vzhlad(), m))));
    // Nastavenia systému
    let rezim =
        |sirka, vyska, obnovovanie_mhz, odporucany| RezimObrazu { sirka, vyska, obnovovanie_mhz, odporucany };
    let ns = NastaveniaSystemu::nove(
        st,
        UdajeSystemu {
            jazyk: Jazyk::Sk,
            kalendar_mien: None,
            velkost_pisma: vp,
            rezimy: vec![
                rezim(3840, 2160, 60000, false),
                rezim(1920, 1080, 60000, true),
                rezim(1280, 720, 60000, false),
            ],
            rezim: 1,
            // H49: riadok „Ostrosť rozhrania pri 4K“ (doska aj televízor 4K zvládnu)
            ostrost_4k: Some(OstrostRozhrania::Ostra),
            televizor: Some("Televízor".into()),
            vystupy_zvuku: vec![VystupZvuku { druh: DruhVystupu::Hdmi, meno: String::new() }],
            vystup_zvuku: 0,
            pripojenie: Pripojenie::Ethernet { rychlost_mbit: Some(100) },
            adresa_ip: Some("192.168.1.25".into()),
            verzia: "7. 12. 2026".into(),
            krabicka: "05".into(),
            teplota_c: Some(48.0),
            // H68: API tokeny (kľúč TMDB zadaný)
            api_tmdb: Some("…cdef".into()),
            ..UdajeSystemu::default()
        },
    );
    // H170: Nastavenia systému majú vlastnú hustú stupnicu (písmo o 1/3 menšie) – najmenšie písmo je jej popis
    let popis_nastaveni = ns.stupnica().popis.velkost.max(st.rok_karty().velkost);
    v.push(("Nastavenia systému", popis_nastaveni, Box::new(move |m| ns.kresli(&vzhlad(), m))));
    v
}

fn ramiky(p: &orchidea_pismo::Platno, f: u32, min: usize) -> usize {
    let (w, h) = (p.sirka, p.vyska);
    let mut videny = vec![false; w * h];
    let mut pocet = 0;
    for start in 0..w * h {
        if videny[start] || p.body[start] != f {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        let mut z = vec![start];
        videny[start] = true;
        while let Some(i) = z.pop() {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w] {
                if j < w * h && (j / w == y || j % w == x) && !videny[j] && p.body[j] == f {
                    videny[j] = true;
                    z.push(j);
                }
            }
        }
        if x1 - x0 >= min && y1 - y0 >= min {
            pocet += 1;
        }
    }
    pocet
}

/// H116: vodorovne bezpečná plocha akcie (3,5 % – obrazovky s ľavým menu a mriežkou plagátov ju využijú),
/// zvislo 5 %.
fn v_bezpecnej_ploche(m: &Meranie) -> bool {
    m.x >= TV_AKCIA_BEZ_OREZANIA_X - 0.5
        && m.x + m.w <= 1920.0 - TV_AKCIA_BEZ_OREZANIA_X + 0.5
        && m.y >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5
        && m.y + m.h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5
}

#[test]
fn obrazovky_pri_720p_1080p_a_4k() {
    if !cfg!(target_arch = "x86_64") {
        return;
    }
    let mut chyby = Vec::new();
    // H49 (A 7. 12.): každá veľkosť písma aj pri mierke 2 (Ostrá – 3840 × 2160)
    for vp in VelkostPisma::VSETKY {
        for (meno, popis, kresli) in obrazovky(vp) {
            let mut obraz_1080 = None;
            for (rezim, m) in REZIMY {
                let n = format!("{meno} {} {rezim}", vp.text());
                merat_kontrast(true);
                let mut k = kresli(m);
                merat_kontrast(false);
                assert_eq!(
                    (k.p.sirka, k.p.vyska),
                    ((1920.0 * m).round() as usize, (1080.0 * m).round() as usize),
                    "{n}: rozmer obrazu"
                );
                assert_eq!(ramiky(&k.p, NOC.zameranie, (40.0 * m) as usize), 1, "{n}: rámikov zamerania");
                let merania = k.merania.take().unwrap_or_default();
                for mm in merania.iter().filter(|mm| !mm.ikona && !mm.co.trim().is_empty()) {
                    if !v_bezpecnej_ploche(mm) {
                        chyby.push(format!("{n}: „{}“ mimo bezpečnej plochy", mm.co));
                    }
                    // H238: zdokumentovaná výnimka – riadok zdroja Open-Meteo najmenším rezom (rok pod plagátom; CC BY 4.0)
                    let zdroj = Jazyk::VSETKY
                        .iter()
                        .any(|j| mm.co == orchidea_tv::texty::text(*j, "pocasie.zdroj_kratko"));
                    // H404 (vlastník 24. 12.): na Domove názvy a rok či diel pod malými plagátmi Kinovne rezmi
                    // mriežky Kinovne (tests/domov.rs overuje, že len v rozsahu plagátu)
                    // H410: aj štítky na plagáte (zamknuté, chýba) – plagát je väčší, štítky sa už zmestia (rez podnázvu)
                    let stitok = ["s3.polozka.zamknute", "s3.polozka.chyba"]
                        .iter()
                        .any(|k| Jazyk::VSETKY.iter().any(|j| mm.co == orchidea_tv::texty::text(*j, k)));
                    let pod_plagatom = meno == "Domov" && stitok
                        || meno == "Domov" && {
                            let u = ukazka::udaje(Jazyk::Sk, true, 1.0);
                            let cast = mm.co.trim().trim_end_matches('…');
                            // prázdny zvyšok („…“) nie je časť názvu – inak by výnimka platila pre každý text
                            !cast.is_empty()
                                && u.pokracovanie.iter().chain(&u.novinky).any(|t| {
                                    t.nazov.contains(cast)
                                        || t.podnazov.as_deref().is_some_and(|p| p.contains(cast))
                                })
                        };
                    // H453 (vlastník 25. 12. 15:07): nadpisy blokov Mozaiky 20 bodov pri referencii (menšie ako popis)
                    let nadpis_bloku = meno == "Domov"
                        && ["domov.aplikacie", "s3.domov.pokracovat", "domov.novinky"]
                            .iter()
                            .any(|k| Jazyk::VSETKY.iter().any(|j| mm.co == orchidea_tv::texty::text(*j, k)));
                    let najmenej = if zdroj || pod_plagatom {
                        stupnica(vp).rok_karty().velkost
                    } else if nadpis_bloku {
                        orchidea_tv::domov::rez_nadpisu_bloku(&stupnica(vp)).velkost
                    } else {
                        popis
                    };
                    if mm.velkost + 1e-3 < najmenej {
                        chyby.push(format!("{n}: „{}“ menší ako popis", mm.co));
                    }
                }
                for mm in &merania {
                    if let Some(min) = pozadovany_kontrast(&NOC, mm, true)
                        && mm.najmensi + 1e-6 < min
                    {
                        chyby.push(format!("{n}: „{}“ {:.2} : 1, treba {min}", mm.co, mm.najmensi));
                    }
                }
                if m == 1.0 {
                    obraz_1080 = Some(k.p);
                } else if m == 2.0 {
                    let p1 = obraz_1080.as_ref().expect("1080p pred 4K");
                    let (rozdiel_zmensene, rozdiel_zvacsene) = porovnaj_4k(&k.p, p1);
                    // rovnaké rozloženie: 4K zmenšené 2 × 2 sa líši od 1080p len vyhladením hrán
                    if rozdiel_zmensene > 2.5 {
                        chyby.push(format!(
                            "{n}: 4K zmenšené sa líši od 1080p (priemer {rozdiel_zmensene:.2})"
                        ));
                    }
                    // kreslené v plnom rozlíšení: 4K nie je zväčšenina 1080p (ostrejšie hrany textu)
                    if rozdiel_zvacsene < 0.3 {
                        chyby
                            .push(format!("{n}: 4K je len zväčšenina 1080p (rozdiel {rozdiel_zvacsene:.2})"));
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// Priemerný rozdiel kanálov (0–255): (4K zmenšené 2 × 2 voči 1080p, 4K voči 1080p zväčšenému zdvojením bodov).
fn porovnaj_4k(p4: &orchidea_pismo::Platno, p1: &orchidea_pismo::Platno) -> (f64, f64) {
    let kanal = |c: u32, s: u32| ((c >> s) & 0xFF) as f64;
    let (mut zm, mut zv, mut n) = (0.0, 0.0, 0.0);
    for y in 0..p1.vyska {
        for x in 0..p1.sirka {
            let c1 = p1.body[y * p1.sirka + x];
            let b4 = [
                p4.body[(2 * y) * p4.sirka + 2 * x],
                p4.body[(2 * y) * p4.sirka + 2 * x + 1],
                p4.body[(2 * y + 1) * p4.sirka + 2 * x],
                p4.body[(2 * y + 1) * p4.sirka + 2 * x + 1],
            ];
            for s in [0, 8, 16] {
                let priemer = b4.iter().map(|&c| kanal(c, s)).sum::<f64>() / 4.0;
                zm += (priemer - kanal(c1, s)).abs();
                zv += b4.iter().map(|&c| (kanal(c, s) - kanal(c1, s)).abs()).sum::<f64>() / 4.0;
                n += 1.0;
            }
        }
    }
    (zm / n, zv / n)
}

/// Meranie času kreslenia (len ručne: `cargo test --release -p orchidea-tv --test rezimy_obrazovky -- --ignored
/// --nocapture`) – medián z 9 kreslení po zahriatí.
#[test]
#[ignore]
fn cas_kreslenia() {
    for (meno, _, kresli) in obrazovky(VelkostPisma::Bezne) {
        let mut riadok = format!("{meno}:");
        for (rezim, m) in REZIMY {
            let _ = kresli(m);
            let mut t: Vec<f64> = (0..9)
                .map(|_| {
                    let z = std::time::Instant::now();
                    let k = kresli(m);
                    std::hint::black_box(&k);
                    z.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            t.sort_by(f64::total_cmp);
            riadok += &format!(" {rezim} {:.1} ms", t[4]);
        }
        println!("{riadok}");
    }
}

/// **H409 (H404 na náhľade pri písme Väčšie: „Stav krabičky“ za okrajom panela Aplikácie aj Systém):** v Mozaike
/// je každý text, ktorý zasahuje do panela, celý vnútri s okrajom `domov::OKRAJ_TEXTU_PANELA` (12 bodov) – popisy
/// aplikácií (aj druhý riadok pod ikonou), položky Zdroje a Systém, nadpisy. Každá veľkosť písma, každý televízor
/// od 50 po 200 cm šírky (pri ktorom je Domov v Mozaike), každý jazyk, s orezaním televízora aj bez neho; v režime
/// 1920 × 1080 všetko, v 1280 × 720 a 3840 × 2160 najväčšia mierka Mozaiky pri každej veľkosti písma (najhorší
/// prípad – texty sú v bodoch, mierka mení len ich kreslenie).
///
/// **H412:** bez výnimky aj pre panel Počasie pri orezaní televízora (okraje 36 × 16) a mierke od 1,16 (väčšie písmo
/// 105–110 cm, najväčšie 140 cm) – H409 tam zistil teploty dní („1°“) ~5 bodov pod okrajom textu panela; rozloženie
/// Počasia má odvtedy úspornejší variant (`kreslenie::rozlozenie_pocasia`).
#[test]
fn h409_texty_vnutri_panelov_mozaiky() {
    use orchidea_tv::domov::{OKRAJ_TEXTU_PANELA, Usporiadanie};
    use orchidea_vzhlad::miery::OkrajeTv;
    if !cfg!(target_arch = "x86_64") {
        return;
    }
    let mut chyby = Vec::new();
    let mut kresieb = 0;
    for vp in VelkostPisma::VSETKY {
        for okraje in [OkrajeTv::ZIADNE, OkrajeTv::standardne(1920.0)] {
            let mozaiky: Vec<(u8, StupnicaTv)> = (50u8..=200)
                .step_by(5)
                .map(|sw| {
                    let sh = (u32::from(sw) * 9 / 16) as u8;
                    (sw, StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp)).s_okrajmi(okraje))
                })
                .filter(|(_, st)| Usporiadanie::pre(st) == Usporiadanie::Mozaika)
                .collect();
            let najvacsia = mozaiky.iter().map(|(_, st)| st.mierka).fold(0.0, f32::max);
            for (sw, st) in &mozaiky {
                let rezimy: &[(&str, f32)] = if st.mierka == najvacsia { &REZIMY } else { &REZIMY[1..2] };
                for j in Jazyk::VSETKY {
                    let d = Domov::so_stupnicou(ukazka::udaje(j, true, 1.0), *st);
                    if d.usporiadanie() != Usporiadanie::Mozaika {
                        continue;
                    }
                    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                    for (rezim, m) in rezimy {
                        merat_kontrast(true);
                        let mut k = kreslenie::domov(&d, &v, *m);
                        merat_kontrast(false);
                        kresieb += 1;
                        let merania = k.merania.take().unwrap_or_default();
                        // na 02 (95 cm, bežné písmo) ostáva celé meno „Stav krabičky“ v Aplikáciách – H410: panel
                        // Systém je preč (1×), pri piatich stĺpcoch smie byť v dvoch riadkoch („Stav“ / „krabičky“)
                        if vp == VelkostPisma::Bezne && *sw == 95 && okraje == OkrajeTv::ZIADNE {
                            let cele = orchidea_tv::texty::aplikacia(
                                j,
                                orchidea_vzhlad::ikony_aplikacii::Aplikacia::StavKrabicky,
                            );
                            let n = merania.iter().filter(|t| t.co == cele).count();
                            let (prve, zvysok) = cele.split_once(' ').unwrap_or((cele, ""));
                            let dva = merania.iter().any(|t| t.co == prve)
                                && merania.iter().any(|t| t.co == zvysok);
                            if n != 1 && !(n == 0 && dva) {
                                chyby.push(format!("02 {j:?} {rezim}: celé „{cele}“ {n}× (treba 1×)"));
                            }
                        }
                        for t in merania.iter().filter(|t| !t.ikona && !t.co.trim().is_empty()) {
                            // H410: panely podľa údajov (`Domov::panely`); výnimka Počasia pri orezaní (H409) zrušená
                            // – H412 úsporný variant a H410 zhustenie (dni v jednom riadku, bez riadku obce)
                            for p in d.panely() {
                                let zasahuje =
                                    t.x < p.x + p.w && t.x + t.w > p.x && t.y < p.y + p.h && t.y + t.h > p.y;
                                let o = OKRAJ_TEXTU_PANELA;
                                let vnutri = t.x >= p.x + o - 0.01
                                    && t.x + t.w <= p.x + p.w - o + 0.01
                                    && t.y >= p.y + o - 0.01
                                    && t.y + t.h <= p.y + p.h - o + 0.01;
                                if zasahuje && !vnutri {
                                    chyby.push(format!(
                                        "{} {sw} cm (mierka {:.3}) okraje {} {j:?} {rezim}: „{}“ ({:.0}–{:.0} × \
                                         {:.0}–{:.0}) presahuje panel ({:.0}–{:.0} × {:.0}–{:.0})",
                                        vp.text(),
                                        st.mierka,
                                        okraje.kod(),
                                        t.co,
                                        t.x,
                                        t.x + t.w,
                                        t.y,
                                        t.y + t.h,
                                        p.x,
                                        p.x + p.w,
                                        p.y,
                                        p.y + p.h
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    eprintln!("H409 Mozaika: {kresieb} kreslení, {} chýb", chyby.len());
    assert!(kresieb > 100, "málo kreslení Mozaiky ({kresieb})");
    chyby.sort();
    chyby.dedup();
    chyby.truncate(40);
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}
