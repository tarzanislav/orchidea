//! H57 bod 6: kreslenie do starého kresliča (`kresli_do`) – plátno a písmo sa znova použijú; obraz je bod po bode
//! rovnaký ako nové kreslenie (`kresli`), aj keď v plátne zostal obraz inej obrazovky, pri 720p, 1080p a 4K.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::Kluc;
use orchidea_tv::doplnky::{KartaDoplnku, PrehladDoplnkov, RiadokKatalogu, TvarKarty, UdalostPrehladu};
use orchidea_tv::iptv::{
    DruhVod, KniznicaVod, PolozkaVod, StanicaZoznamu, UdajeStanic, UdajeVod, UdalostVod, ZivaTv,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{
    DomovS3, DruhZoznamu, KniznicaS3, PolozkaNavigacie, UdalostDomovaS3, UdalostKniznice, UdalostZoznamov,
    Zalozka, ZoznamTitulov, ZoznamyS3, menu_s3,
};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

fn stupnica(vp: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp))
}

fn vzhlad() -> Vzhlad<'static> {
    Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }
}

type Kreslenie = Box<dyn Fn(f32) -> Kreslic>;
type KreslenieDo = Box<dyn Fn(&mut Kreslic)>;

fn obrazovky(vp: VelkostPisma) -> Vec<(&'static str, Kreslenie, KreslenieDo)> {
    let st = stupnica(vp);
    let mut v: Vec<(&'static str, Kreslenie, KreslenieDo)> = Vec::new();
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
    let zt = std::rc::Rc::new(zt);
    let zt_do = zt.clone();
    v.push((
        "Živá TV",
        Box::new(move |m| zt.kresli(&vzhlad(), m)),
        Box::new(move |k: &mut Kreslic| zt_do.kresli_do(k, &vzhlad(), true)),
    ));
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
    let zo = std::rc::Rc::new(zo);
    let zo_do = zo.clone();
    v.push((
        "Moje zoznamy",
        Box::new(move |m| zo.kresli(&vzhlad(), m)),
        Box::new(move |k: &mut Kreslic| zo_do.kresli_do(k, &vzhlad())),
    ));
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
    let vod = std::rc::Rc::new(vod);
    let vod_do = vod.clone();
    v.push((
        "knižnica VOD",
        Box::new(move |m| vod.kresli(&vzhlad(), m)),
        Box::new(move |k: &mut Kreslic| vod_do.kresli_do(k, &vzhlad())),
    ));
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
    let dp = std::rc::Rc::new(dp);
    let dp_do = dp.clone();
    v.push((
        "prehľad Doplnkov",
        Box::new(move |m| dp.kresli(&vzhlad(), m)),
        Box::new(move |k: &mut Kreslic| dp_do.kresli_do(k, &vzhlad())),
    ));
    // domov servera médií s ľavým menu
    let d = ukazka::domov_s3();
    let obr = ukazka::obrazky_s3(&d);
    let mut ds = DomovS3::novy(d, st);
    ds.nastav_lavy_okraj(menu_s3(st, PolozkaNavigacie::Domov, false).sirka());
    for (id, p) in obr {
        ds.udalost(UdalostDomovaS3::Obrazok(id, p));
    }
    let ds = std::rc::Rc::new(ds);
    let ds_do = ds.clone();
    v.push((
        "domov S3",
        Box::new(move |m| ds.kresli(&vzhlad(), m)),
        Box::new(move |k: &mut Kreslic| ds_do.kresli_do(k, &vzhlad())),
    ));
    // knižnica S3
    let mut kn = KniznicaS3::nova(st, Zalozka::Filmy);
    kn.nastav_lavy_okraj(menu_s3(st, PolozkaNavigacie::Filmy, false).sirka());
    let f = kn.potrebna_strana().expect("žiadosť o stranu");
    let seria = f.druh.clone().unwrap_or_default();
    kn.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3(&seria, 0, 60, None))));
    for (i, z) in kn.potrebne_obrazky().into_iter().enumerate() {
        kn.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
    }
    let kn = std::rc::Rc::new(kn);
    let kn_do = kn.clone();
    v.push((
        "knižnica S3",
        Box::new(move |m| kn.kresli(&vzhlad(), m)),
        Box::new(move |k: &mut Kreslic| kn_do.kresli_do(k, &vzhlad())),
    ));
    v
}

#[test]
fn kresli_do_ako_nove_kreslenie() {
    let mierky: &[f32] = if cfg!(target_arch = "x86_64") { &[2.0 / 3.0, 1.0, 2.0] } else { &[1.0] };
    for &m in mierky {
        let obr = obrazovky(VelkostPisma::Bezne);
        // jeden kreslič pre všetky obrazovky za sebou (v plátne ostáva obraz predošlej)
        let mut k = Kreslic::novy(1920.0, 1080.0, m, 0x00FF00);
        for (meno, kresli, kresli_do) in &obr {
            let nove = kresli(m);
            kresli_do(&mut k);
            assert!(k.p == nove.p, "{meno}, mierka {m}: kreslenie do starého kresliča iné");
            kresli_do(&mut k);
            assert!(k.p == nove.p, "{meno}, mierka {m}: druhé kreslenie iné");
        }
        // iný rozmer kresliča: nové plátno v správnej veľkosti
        let mut maly = Kreslic::novy(100.0, 100.0, m, 0);
        let (meno, kresli, kresli_do) = &obr[0];
        kresli_do(&mut maly);
        assert!(maly.p == kresli(m).p, "{meno}, mierka {m}: kreslič iného rozmeru");
    }
}
