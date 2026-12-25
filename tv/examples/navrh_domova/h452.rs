//! **H452** (vlastník 25. 12., 02 X96): náhľad Živej TV – v ľavom menu jedna položka **Obľúbené** so záložkami
//! **Filmy · Seriály · TV** v stĺpci kategórií, užšie menu s názvami a širší stĺpec; zameraná dlhá skupina menším
//! písmom celá; vpravo hore bez adresy servera (zdroj bez menovky). Mená staníc, skupín a titulov sú vymyslené.
//! `H452_LEN=1 cargo run -p orchidea-tv --example navrh_domova <priečinok>` – len tieto obrázky (do repozitára nie).

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{
    CastIptv, DruhVod, PolozkaVod, RelaciaZoznamu, SkupinaZoznamu, StanicaZoznamu, UdajeStanic, UdajeVod,
    UdalostStanic, UdalostVod, ZivaTv, ZonaZivej,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;
use std::path::Path;

const TERAZ: i64 = 1_796_416_200;
const SKUPINY: [&str; 5] =
    ["Spravodajstvo", "Dokumentárne a vzdelávacie stanice", "Detské a rodinné programy", "Šport", "Hudba"];
const RELACIE: [&str; 6] = [
    "Ranné správy",
    "Tajomstvá oceánu",
    "Kreslené príbehy",
    "Futbal: zostrih kola",
    "Hity týždňa",
    "Téma dňa",
];
const TITULY: [&str; 6] = ["Prvý sneh", "Noc v prístave", "Cesta domov", "Tichý les", "Starý mlyn", "Most"];

fn logo(i: usize) -> orchidea_tv::s3::Plagat {
    let farby = [0x3D7BD9, 0x2FA36B, 0xC9563C, 0xE0A63A, 0x9A5BD6];
    let (w, h) = (160usize, 90usize);
    let body = (0..w * h)
        .map(|p| {
            let (x, y) = ((p % w) as f32, (p / w) as f32);
            if ((x - 52.0).powi(2) + (y - 45.0).powi(2)).sqrt() < 30.0 { farby[i % 5] } else { 0x1E1F22 }
        })
        .collect();
    orchidea_tv::s3::Plagat { body, w, h }
}

fn udaje() -> UdajeStanic {
    UdajeStanic {
        // H452: zdroj bez menovky – hostiteľ menovku odvodenú z adresy nepošle, vpravo hore nič
        zdroj: String::new(),
        skupiny: SKUPINY.iter().map(|m| SkupinaZoznamu { meno: (*m).into(), pocet: 6 }).collect(),
        stanice: (0..30)
            .map(|i| StanicaZoznamu {
                cislo: i as u32 + 1,
                meno: format!("Lúka {}", i + 1),
                skupina: Some(SKUPINY[i % 5].into()),
                logo: true,
                archiv: false,
            })
            .collect(),
        oblubene: vec![0, 3, 7, 12],
        posledna: None,
        vod: true,
        menu_rozbalene: true,
        historia: Vec::new(),
        oblubene_vod: (1..=6).map(|i| (DruhVod::Filmy, i)).chain([(DruhVod::Serialy, 9)]).collect(),
    }
}

fn dopln(o: &mut ZivaTv) {
    o.udalost(UdalostStanic::Cas { teraz: TERAZ + 600, posun_s: 3600 });
    for i in o.potrebny_program() {
        let od = TERAZ - 1800 + (i as i64 % 4) * 600;
        let teraz = Some(RelaciaZoznamu { nazov: RELACIE[i % 6].into(), od, koniec: Some(od + 3600) });
        o.udalost(UdalostStanic::Program { stanica: i, teraz, dalej: None });
    }
    for i in o.potrebne_loga() {
        o.udalost(UdalostStanic::Logo(i, logo(i)));
    }
    while let Some(z) = o.vod_mut().and_then(|kn| kn.potrebne_polozky()) {
        let polozky = (1..=6u64)
            .map(|i| PolozkaVod {
                id: i,
                meno: TITULY[i as usize - 1].into(),
                rok: Some(2014 + i as u32),
                plagat: true,
            })
            .collect();
        o.vod_udalost(UdalostVod::Polozky { ziadost: z, polozky });
    }
    let plagaty = o.vod_mut().map(|kn| kn.potrebne_plagaty()).unwrap_or_default();
    for (d, id) in plagaty {
        o.vod_udalost(UdalostVod::Plagat(d, id, super::ukazka::obrazok_s3(id as usize, 200, 300)));
    }
}

fn do_menu_na(o: &mut ZivaTv, c: CastIptv) {
    for _ in 0..20 {
        if o.zameranie().0 == ZonaZivej::Menu {
            break;
        }
        o.udalost(UdalostStanic::Kluc(Kluc::Vlavo));
    }
    o.udalost(UdalostStanic::Kluc(Kluc::Zaciatok));
    while o.menu().zamerana() != Some(c) {
        o.udalost(UdalostStanic::Kluc(Kluc::Dole));
    }
}

/// Obrázky H452: Živá TV so zameranou dlhou skupinou, Obľúbené – záložka Filmy (aj CS, EN) a TV, najväčšie písmo.
pub fn obrazky(var: &Path) {
    let najvacsie = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Najvacsie));
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let v = |j| Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
        // Živá TV – stĺpec kategórií so zameranou dlhou skupinou
        let mut o = ZivaTv::nova(st, udaje());
        o.nastav_vod_udaje(UdajeVod { zdroj: String::new(), ..UdajeVod::default() });
        do_menu_na(&mut o, CastIptv::ZivaTv);
        o.udalost(UdalostStanic::Kluc(Kluc::Ok));
        o.udalost(UdalostStanic::Kluc(Kluc::Vlavo));
        for _ in 0..3 {
            o.udalost(UdalostStanic::Kluc(Kluc::Dole));
        }
        dopln(&mut o);
        super::uloz(&o.kresli(&v(Jazyk::Sk), 1.0).p, var, &format!("h452_ziva_tv_dlha_skupina{pripona}.png"));
        // Obľúbené – záložka Filmy (zameranie v stĺpci záložiek)
        do_menu_na(&mut o, CastIptv::Oblubene);
        o.udalost(UdalostStanic::Kluc(Kluc::Ok));
        dopln(&mut o);
        for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
            let meno = format!("h452_oblubene_filmy{pripona}_{}.png", j.kod());
            super::uloz(&o.kresli(&v(j), 1.0).p, var, &meno);
        }
        // Obľúbené – záložka TV
        o.udalost(UdalostStanic::Kluc(Kluc::Dole));
        o.udalost(UdalostStanic::Kluc(Kluc::Dole));
        o.udalost(UdalostStanic::Kluc(Kluc::Ok));
        dopln(&mut o);
        super::uloz(&o.kresli(&v(Jazyk::Sk), 1.0).p, var, &format!("h452_oblubene_tv{pripona}.png"));
    }
}
