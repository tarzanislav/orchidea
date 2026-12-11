//! Prepojenie účtu služby kódom (S3-7): stavy (kód, odpočet po minútach, prepadnutie, odmietnutie, prepojené,
//! chyba), kód QR s adresou overenia (ostré moduly – celé obrazové body aj v 4K), nakreslený obraz pri každej
//! veľkosti písma × 3 jazyky – text v bezpečnej ploche, nie menší ako popis, bez prekrytia (ani s kódom QR),
//! kontrast.

use lyra_s3::typy::{KodPrepojenia, PrepojenieUctu, StavPrepojenia};
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::prepojenie::rozlozenie;
use orchidea_tv::s3::{AkciaS3, ObrazovkaPrepojenia, StavObrazovkyPrepojenia, UdalostPrepojenia};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_X_BEZ_OREZANIA, TV_OKRAJ_Y_BEZ_OREZANIA, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const ADRESA: &str = "https://sluzba.example/activate";

fn kod(adresa: &str, plati: Option<u64>) -> KodPrepojenia {
    KodPrepojenia { kod: "7KQ4-X2PM".into(), adresa_overenia: adresa.into(), plati_s: plati, interval_s: 5 }
}

fn stav(s: StavPrepojenia, ucet: Option<&str>) -> UdalostPrepojenia {
    UdalostPrepojenia::Stav(PrepojenieUctu { stav: s, ucet: ucet.map(Into::into), sprava: None })
}

#[test]
fn stavy_a_odpocet() {
    let (mut o, a) = ObrazovkaPrepojenia::nova(StupnicaTv::REFERENCNA, "Služba sledovania".into());
    assert_eq!(a, AkciaS3::NovyKod);
    assert!(matches!(o.udalost(UdalostPrepojenia::Kod(kod(ADRESA, Some(600)), 0)), AkciaS3::Prekresli(_)));
    let StavObrazovkyPrepojenia::Kod { qr, zostava_min, .. } = o.stav() else { panic!() };
    assert!(qr.is_some(), "adresa https – kód QR");
    assert_eq!(*zostava_min, Some(10));
    assert_eq!(o.udalost(UdalostPrepojenia::Cas(20_000)), AkciaS3::Nic, "tá istá minúta");
    assert_eq!(
        o.udalost(UdalostPrepojenia::Cas(61_000)),
        AkciaS3::Prekresli(rozlozenie(&StupnicaTv::REFERENCNA).odpocet)
    );
    assert_eq!(o.udalost(stav(StavPrepojenia::Caka, None)), AkciaS3::Nic);
    assert_eq!(o.udalost(UdalostPrepojenia::Cas(600_000)), AkciaS3::NovyKod, "prepadol bez otázky");
    o.udalost(UdalostPrepojenia::Kod(kod(ADRESA, None), 0));
    assert_eq!(o.udalost(stav(StavPrepojenia::Prepadol, None)), AkciaS3::NovyKod);
    // odmietnuté: OK = nový kód
    o.udalost(UdalostPrepojenia::Kod(kod(ADRESA, None), 0));
    assert!(matches!(o.udalost(stav(StavPrepojenia::Zamietnute, None)), AkciaS3::Prekresli(_)));
    assert_eq!(o.stav(), &StavObrazovkyPrepojenia::Odmietnute);
    assert_eq!(o.udalost(UdalostPrepojenia::Kluc(Kluc::Ok)), AkciaS3::NovyKod);
    // chyba servera raz prekreslí, potom nič; OK = nový kód
    assert!(matches!(o.udalost(UdalostPrepojenia::Chyba), AkciaS3::Prekresli(_)));
    assert_eq!(o.udalost(UdalostPrepojenia::Chyba), AkciaS3::Nic);
    // prepojené: OK zavrie
    o.udalost(UdalostPrepojenia::Kod(kod(ADRESA, None), 0));
    o.udalost(stav(StavPrepojenia::Prepojene, Some("vlastnik")));
    assert_eq!(o.stav(), &StavObrazovkyPrepojenia::Prepojene(Some("vlastnik".into())));
    assert_eq!(o.udalost(UdalostPrepojenia::Chyba), AkciaS3::Nic, "po prepojení chyba nezmení stav");
    assert_eq!(o.udalost(UdalostPrepojenia::Kluc(Kluc::Ok)), AkciaS3::Zavriet);
    assert_eq!(o.udalost(UdalostPrepojenia::Kluc(Kluc::Spat)), AkciaS3::Zavriet);
    // adresa bez http(s) – bez kódu QR (nič, čo by telefón nevedel otvoriť)
    o.udalost(UdalostPrepojenia::Kod(kod("sluzba.example/activate", None), 0));
    assert!(matches!(o.stav(), StavObrazovkyPrepojenia::Kod { qr: None, .. }));
}

#[test]
fn qr_ostre_moduly() {
    for mierka in [1.0, 2.0] {
        let (mut o, _) = ObrazovkaPrepojenia::nova(StupnicaTv::REFERENCNA, "Služba".into());
        o.udalost(UdalostPrepojenia::Kod(kod(ADRESA, Some(600)), 0));
        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
        let k = o.kresli(&v, mierka);
        let q = rozlozenie(&StupnicaTv::REFERENCNA).qr;
        // vnútri štvorca kódu len čierna a biela (žiadne vyhladenie hrán modulov)
        let (x0, y0) = ((q.x * mierka) as usize + 4, (q.y * mierka) as usize + 4);
        let (x1, y1) = (((q.x + q.w) * mierka) as usize - 4, ((q.y + q.h * 0.8) * mierka) as usize);
        let mut biele = 0;
        let mut cierne = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                let b = k.p.body[y * k.p.sirka + x];
                match b & 0xFFFFFF {
                    0xFFFFFF => biele += 1,
                    0x000000 => cierne += 1,
                    _ => {}
                }
            }
        }
        let spolu = (x1 - x0) * (y1 - y0);
        assert!(cierne > spolu / 5, "mierka {mierka}: tmavé moduly");
        assert!(biele + cierne > spolu * 9 / 10, "mierka {mierka}: ostré moduly");
    }
}

fn v_bezpecnej_ploche(m: &Meranie) -> bool {
    m.x >= TV_OKRAJ_X_BEZ_OREZANIA - 0.5
        && m.x + m.w <= 1920.0 - TV_OKRAJ_X_BEZ_OREZANIA + 0.5
        && m.y >= TV_OKRAJ_Y_BEZ_OREZANIA - 0.5
        && m.y + m.h <= 1080.0 - TV_OKRAJ_Y_BEZ_OREZANIA + 0.5
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if cfg!(target_arch = "x86_64") {
        VelkostPisma::VSETKY.to_vec()
    } else {
        vec![VelkostPisma::Najvacsie]
    };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let roz = rozlozenie(&st);
        let temy: Vec<&Tema> = if vp == VelkostPisma::Bezne {
            TEMY.iter().copied().filter(|t| t.tmava).collect()
        } else {
            vec![&NOC]
        };
        let mut stavy = Vec::new();
        for s in [
            vec![UdalostPrepojenia::Kod(
                kod("https://sluzba.example/activate/zariadenie-televizor-obyvacka", Some(900)),
                0,
            )],
            vec![
                UdalostPrepojenia::Kod(kod(ADRESA, Some(900)), 0),
                stav(StavPrepojenia::Prepojene, Some("vlastnik")),
            ],
            vec![UdalostPrepojenia::Kod(kod(ADRESA, None), 0), stav(StavPrepojenia::Zamietnute, None)],
            vec![UdalostPrepojenia::Chyba],
            vec![],
        ] {
            let (mut o, _) = ObrazovkaPrepojenia::nova(st, "Služba sledovania pozretého".into());
            for u in s {
                o.udalost(u);
            }
            stavy.push(o);
        }
        for j in Jazyk::VSETKY {
            for t in &temy {
                let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                for (i, o) in stavy.iter().enumerate() {
                    let meno = format!("{} {} {} stav {i}", vp.text(), j.kod(), t.meno);
                    merat_kontrast(true);
                    let mut k = o.kresli(&v, 1.0);
                    merat_kontrast(false);
                    let m: Vec<Meranie> = k.merania.take().unwrap_or_default();
                    for x in &m {
                        if let Some(min) = pozadovany_kontrast(t, x, true)
                            && x.najmensi + 1e-6 < min
                        {
                            chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", x.co, x.najmensi));
                        }
                        if !v_bezpecnej_ploche(x) {
                            chyby.push(format!("{meno}: „{}“ mimo bezpečnej plochy", x.co));
                        }
                        if !(x.x >= roz.panel.x && x.x + x.w <= roz.panel.x + roz.panel.w + 0.5) {
                            chyby.push(format!("{meno}: „{}“ mimo panelu", x.co));
                        }
                        if x.velkost + 1e-3 < st.popis.velkost {
                            chyby.push(format!("{meno}: „{}“ menší ako popis", x.co));
                        }
                        let q = roz.qr;
                        let v_qr = matches!(o.stav(), StavObrazovkyPrepojenia::Kod { qr: Some(_), .. })
                            && x.x < q.x + q.w
                            && x.x + x.w > q.x
                            && x.y < q.y + q.h
                            && x.y + x.h > q.y;
                        if v_qr {
                            chyby.push(format!("{meno}: „{}“ zasahuje do kódu QR", x.co));
                        }
                    }
                    for (a, x) in m.iter().enumerate() {
                        for y in &m[a + 1..] {
                            if x.x < y.x + y.w && x.x + x.w > y.x && x.y < y.y + y.h && x.y + x.h > y.y {
                                chyby.push(format!("{meno}: „{}“ sa prekrýva s „{}“", x.co, y.co));
                            }
                        }
                    }
                }
            }
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}
