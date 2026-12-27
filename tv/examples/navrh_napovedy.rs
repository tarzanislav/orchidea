//! **Fronta C, bod 1:** náhľady obrazoviek s riadkom nápovedy (Nastavenia, Kinovňa …) – referenčný televízor,
//! 02 X96 Max Plus (43″, bežné písmo) a najväčšie písmo. Obrázky sa do repozitára neukladajú.
//!
//! `cargo run --release -p orchidea-tv --example navrh_napovedy [priečinok]` (predvolený `/tmp/nahlad_napovedy`).

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
#[allow(dead_code)]
mod obrazky;
#[path = "navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_pismo::Platno;
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::nastavenia::{
    DruhVystupu, NastaveniaSystemu, RiadokSystemu, UdajeSystemu, UdalostSystemu, VystupZvuku,
};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;
use std::path::Path;

fn uloz(p: &Platno, priecinok: &Path, meno: &str) {
    let cesta = priecinok.join(meno);
    std::fs::write(&cesta, p.png()).expect("zápis obrázka");
    println!("{}", cesta.display());
}

fn main() {
    let var =
        std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "/tmp/nahlad_napovedy".into()));
    std::fs::create_dir_all(&var).expect("priečinok");
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let system = UdajeSystemu {
        jazyk: Jazyk::Sk,
        vystupy_zvuku: vec![VystupZvuku { druh: DruhVystupu::Hdmi, meno: "Televízor".into() }],
        priestorovy_zvuk: Some(true),
        verzia: "25. 12. 2026 15:50".into(),
        krabicka: "02 X96 Max Plus".into(),
        teplota_c: Some(52.0),
        ..UdajeSystemu::default()
    };
    let st02 = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    let najvacsie = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::Najvacsie));
    let male = StupnicaTv::pre(&MeraniaObrazovky::z_edid(70, 39, VelkostPisma::Vacsie));
    for (st, pripona) in
        [(StupnicaTv::REFERENCNA, "ref"), (st02, "02"), (najvacsie, "najvacsie"), (male, "male_vacsie")]
    {
        let mut n = NastaveniaSystemu::nove(st, system.clone());
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_{pripona}.png"));
        while n.zameranie() != Some(RiadokSystemu::Jazyk) {
            n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
        }
        n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_vyber_{pripona}.png"));
        n.udalost(UdalostSystemu::Kluc(Kluc::Spat));
        n.udalost(UdalostSystemu::Kluc(Kluc::Koniec));
        n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_rozsirene_{pripona}.png"));
        kinovna(&var, st, pripona, &v);
        // fronta C bod 5: okno predpovede počasia (OK na Počasí na Domove)
        for j in [Jazyk::Sk, Jazyk::En] {
            let vj = Vzhlad { jazyk: j, ..v };
            let mut d = orchidea_tv::Domov::so_stupnicou(ukazka::udaje(j, true, 1.0), st);
            ukazka::plagaty(&mut d, 1.0);
            let okno = orchidea_tv::predpoved::OknoPredpovede::nove();
            let kod = if j == Jazyk::Sk { "sk" } else { "en" };
            uloz(
                &orchidea_tv::predpoved::kresli(&d, &vj, 1.0, &okno).p,
                &var,
                &format!("predpoved_{pripona}_{kod}.png"),
            );
        }
        // fronta C bod 4: ukazovateľ hlasitosti nad Domovom (35 % a stlmené)
        let mut d = orchidea_tv::Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), st);
        ukazka::plagaty(&mut d, 1.0);
        for (uroven, ticho, meno) in [(35u8, false, "35"), (35, true, "ticho")] {
            let mut k = orchidea_tv::kreslenie::domov(&d, &v, 1.0);
            let txt = orchidea_tv::texty::text(Jazyk::Sk, "hlasitost.ticho");
            orchidea_vzhlad::hlasitost::kresli(&mut k, v.tema, &st, 1920.0, uroven, ticho, txt);
            uloz(&k.p, &var, &format!("hlasitost_{pripona}_{meno}.png"));
        }
        // fronta C bod 7: časovač vypnutia – okno nad Domovom pod clonou a upozornenie
        {
            use orchidea_tv::casovac::{OknoCasovaca, StavCasovaca, VolbaCasovaca};
            let mut k = orchidea_tv::kreslenie::domov(&d, &v, 1.0);
            k.clona(0.0, 0.0, 1920.0, 1080.0, orchidea_vzhlad::tema::CLONA_OBRAZU, 200);
            let mut okno = OknoCasovaca::nove(Some(VolbaCasovaca::Minuty(30)), &st, 1920.0);
            okno.kluc(Kluc::Dole);
            okno.kresli(&mut k, &v, &st, 1920.0, StavCasovaca::Zostava(28 * 60));
            uloz(&k.p, &var, &format!("casovac_{pripona}.png"));
            let mut k = orchidea_tv::kreslenie::domov(&d, &v, 1.0);
            orchidea_tv::casovac::kresli_upozornenie(&mut k, &v, &st, 1920.0, 45);
            uloz(&k.p, &var, &format!("casovac_upozornenie_{pripona}.png"));
        }
        // fronta C bod 2: sprievodca prvým štartom – tri kroky (okraje aj pri orezaní 48 × 28)
        {
            let mut s = orchidea_tv::sprievodca::Sprievodca::novy(
                VelkostPisma::Bezne,
                orchidea_vzhlad::miery::OkrajeTv { x: 48, y: 28 },
            );
            for krok in 1..=orchidea_tv::sprievodca::KROKOV {
                let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, 0);
                s.kresli(&mut k, &v, &st, 1920.0);
                uloz(&k.p, &var, &format!("sprievodca_{krok}_{pripona}.png"));
                s.kluc(Kluc::Ok);
            }
        }
        // fronta C bod 3: Pomocník – zoznam tém a text témy „Nie je obraz“
        {
            let mut p = orchidea_tv::pomocnik::Pomocnik::default();
            for (i, kl) in [(0, Kluc::Ok), (6, Kluc::Ok)] {
                while p.tema() < i {
                    p.kluc(Kluc::Dole);
                }
                let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, 0);
                p.kresli(&mut k, &v, &st, 1920.0);
                uloz(&k.p, &var, &format!("pomocnik_{i}_temy_{pripona}.png"));
                p.kluc(kl);
                let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, 0);
                p.kresli(&mut k, &v, &st, 1920.0);
                uloz(&k.p, &var, &format!("pomocnik_{i}_text_{pripona}.png"));
                p.kluc(Kluc::Spat);
            }
        }
        // fronta C bod 8: program na večer (relácie, bežiaca a s pripomienkou) a oznam pripomienky
        {
            use orchidea_tv::iptv::RelaciaZoznamu;
            use orchidea_tv::program_vecer::{Pripomienka, Pripomienky, ProgramVecera, StanicaVecera};
            let h = |x: i64| x * 3600;
            let rel = |n: &str, od: i64, kon: i64| RelaciaZoznamu { nazov: n.into(), od, koniec: Some(kon) };
            let stanice = vec![
                StanicaVecera {
                    meno: "Jednotka".into(),
                    relacie: vec![
                        rel("Správy", h(17), h(18)),
                        rel("Večerníček", h(18), h(18) + 900),
                        rel("Film na dnes", h(18) + 900, h(20)),
                        rel("Šport", h(20), h(21)),
                        rel("Koncert", h(21), h(23)),
                    ],
                },
                StanicaVecera { meno: "Dvojka".into(), relacie: vec![rel("Dokument", h(18), h(19))] },
                StanicaVecera { meno: "Rádio s obrazom".into(), relacie: Vec::new() },
            ];
            let teraz = h(18) + 1200;
            let mut z = Pripomienky::default();
            let p = Pripomienka { stanica: "Jednotka".into(), nazov: "Koncert".into(), od: h(21) };
            z.prepni(p.clone());
            let mut okno = ProgramVecera::nove(stanice, teraz);
            okno.kluc(Kluc::Ok, teraz);
            let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, 0);
            okno.kresli(&mut k, &v, &st, 1920.0, (teraz, 3600), &z);
            uloz(&k.p, &var, &format!("program_vecer_{pripona}.png"));
            let mut k = orchidea_tv::kreslenie::domov(&d, &v, 1.0);
            orchidea_tv::program_vecer::kresli_oznam(&mut k, &v, &st, 1920.0, &p, 3600);
            uloz(&k.p, &var, &format!("program_oznam_{pripona}.png"));
        }
        // fronta C bod 6: Čo je nové – okno nad Domovom pod clonou
        {
            let mut k = orchidea_tv::kreslenie::domov(&d, &v, 1.0);
            k.clona(0.0, 0.0, 1920.0, 1080.0, orchidea_vzhlad::tema::CLONA_OBRAZU, 200);
            let okno = orchidea_tv::novinky::OknoNoviniek::vsetky(1);
            okno.kresli(&mut k, &v, &st, 1920.0);
            uloz(&k.p, &var, &format!("novinky_{pripona}.png"));
            let mut k = orchidea_tv::kreslenie::domov(&d, &v, 1.0);
            orchidea_tv::novinky::kresli_oznam(
                &mut k,
                &v,
                &st,
                1920.0,
                orchidea_tv::novinky::vydania().first(),
            );
            uloz(&k.p, &var, &format!("novinky_oznam_{pripona}.png"));
            // Stav krabičky – tlačidlo „Čo je nové“ zamerané a okno noviniek nad ním
            let mut s = orchidea_tv::stav_krabicky::StavKrabicky::nova(st, Default::default());
            s.kluc(orchidea_tv::Kluc::Vlavo);
            uloz(&s.kresli(&v, 1.0).p, &var, &format!("stav_novinky_tlacidlo_{pripona}.png"));
            s.kluc(orchidea_tv::Kluc::Ok);
            uloz(&s.kresli(&v, 1.0).p, &var, &format!("stav_novinky_okno_{pripona}.png"));
            // H470 + Novinky: tri tlačidlá (Stiahnuť a nainštalovať je najdlhší popis), zamerané tlačidlo inštalácie
            for (i, meno) in [
                (orchidea_tv::stav_krabicky::InstalaciaStavu::Nainstalovat, "nainstalovat"),
                (orchidea_tv::stav_krabicky::InstalaciaStavu::Stiahnut, "stiahnut"),
            ] {
                let u = orchidea_tv::stav_krabicky::UdajeStavu { instalacia: Some(i), ..Default::default() };
                let s = orchidea_tv::stav_krabicky::StavKrabicky::nova(st, u);
                uloz(&s.kresli(&v, 1.0).p, &var, &format!("stav_tri_tlacidla_{meno}_{pripona}.png"));
            }
        }
        for t in [&orchidea_vzhlad::tema::LAN, &orchidea_vzhlad::tema::POLNOC] {
            let vt = Vzhlad { tema: t, ..v };
            let mut d = orchidea_tv::Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), st);
            ukazka::plagaty(&mut d, 1.0);
            let okno = orchidea_tv::predpoved::OknoPredpovede::nove();
            uloz(
                &orchidea_tv::predpoved::kresli(&d, &vt, 1.0, &okno).p,
                &var,
                &format!("predpoved_{pripona}_{}.png", t.meno),
            );
        }
    }
}

/// Kinovňa: knižnica Filmy (zameraná karta v druhom rade) a Hľadať.
fn kinovna(var: &Path, st: StupnicaTv, pripona: &str, v: &Vzhlad) {
    use orchidea_tv::s3::{KniznicaS3, UdalostKniznice, Zalozka};
    let s_obrazkami = |s: &mut KniznicaS3| {
        for z in s.potrebne_obrazky() {
            let i: usize = z.id.trim_start_matches(char::is_alphabetic).parse().unwrap_or(0);
            s.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
        }
    };
    let mut s = KniznicaS3::nova(st, Zalozka::Filmy);
    let f = s.potrebna_strana().expect("strana");
    s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("m", 0, 60, Some("k2")))));
    for k in [Kluc::Dole, Kluc::Dole, Kluc::Vpravo, Kluc::Vpravo] {
        s.udalost(UdalostKniznice::Kluc(k));
    }
    s_obrazkami(&mut s);
    uloz(&s.kresli(v, 1.0).p, var, &format!("kinovna_filmy_{pripona}.png"));
    // Kinovňa – epizódy (C): náhľad dielu S2 · D3 (ako z Pokračovať v sledovaní) s tlačidlami Prejsť na seriál
    // a Predchádzajúca epizóda; zameraná Predchádzajúca epizóda
    use orchidea_tv::s3::{DetailS3, UdalostDetailuS3};
    let diel = ukazka::diely_s3("s1x2").into_iter().find(|d| d.id == "e1").expect("diel");
    let mut d = DetailS3::novy(lyra_s3::typy::DetailPolozky::zo_suhrnu(diel), st);
    for z in d.potrebne_obrazky() {
        let w = z.sirka as usize;
        d.udalost(UdalostDetailuS3::Obrazok(z.id, ukazka::obrazok_s3(5, w, w * 9 / 16)));
    }
    for _ in 0..3 {
        d.udalost(UdalostDetailuS3::Kluc(Kluc::Vpravo));
    }
    uloz(&d.kresli(v, 1.0).p, var, &format!("kinovna_nahlad_dielu_{pripona}.png"));
}
