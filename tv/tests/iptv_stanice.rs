//! Zoznam staníc IPTV (I3) – skupiny, Obľúbené, hľadanie cez hostiteľa, program a logá len pre viditeľné stanice
//! (každé raz), obraz pri každej veľkosti písma a v troch jazykoch (bezpečná plocha, popis, prekrytie, kontrast,
//! jeden rámik), prekreslenie len zmenenej oblasti.

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{
    DruhVod, OdozvaStanic, PolozkaSkupin, PrikazStanic, RelaciaZoznamu, SkupinaZoznamu, StanicaZoznamu,
    UdajeStanic, UdalostStanic, ZonaStanic, ZoznamStanic,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::Plagat;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");
/// 4. 12. 2026 20:30 UTC
const TERAZ: i64 = 1_796_416_200;

const SKUPINY: [&str; 5] =
    ["Správy", "Šport", "Filmy", "Deti", "Dokumenty a príroda z celého sveta vo vysokom rozlíšení"];

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn udaje() -> UdajeStanic {
    let stanice: Vec<StanicaZoznamu> = (0..60)
        .map(|i| StanicaZoznamu {
            cislo: if i == 59 { 1234 } else { i as u32 + 1 },
            meno: if i == 7 {
                "Stanica s veľmi dlhým menom, ktoré sa do riadku nezmestí ani pri bežnom písme".into()
            } else {
                format!("{} {}", SKUPINY[i % 5].split(' ').next().unwrap(), i + 1)
            },
            skupina: Some(SKUPINY[i % 5].into()),
            logo: i % 3 != 2,
            archiv: i % 4 == 0,
        })
        .collect();
    UdajeStanic {
        zdroj: "Domáca IPTV".into(),
        skupiny: SKUPINY.iter().map(|s| SkupinaZoznamu { meno: (*s).into(), pocet: 12 }).collect(),
        stanice,
        oblubene: vec![3, 10],
        posledna: Some(10),
        vod: true,
        menu_rozbalene: false,
        historia: Vec::new(),
        oblubene_vod: Vec::new(),
    }
}

fn k(o: &mut ZoznamStanic, kl: Kluc) -> OdozvaStanic {
    o.udalost(UdalostStanic::Kluc(kl))
}

fn rel(nazov: &str, od: i64, koniec: i64) -> RelaciaZoznamu {
    RelaciaZoznamu { nazov: nazov.into(), od, koniec: Some(koniec) }
}

/// Odpovie programom a logami na všetko, čo obrazovka pýta.
fn odpovedz(o: &mut ZoznamStanic) {
    o.udalost(UdalostStanic::Cas { teraz: TERAZ, posun_s: 3600 });
    for i in o.potrebny_program() {
        let (teraz, dalej) = match i % 4 {
            0 => (None, None),
            1 => (
                Some(rel(
                    "Večerné správy a počasie s dlhým názvom relácie, ktorý sa skráti",
                    TERAZ - 900,
                    TERAZ + 1800,
                )),
                Some(rel("Šport", TERAZ + 1800, TERAZ + 3600)),
            ),
            _ => {
                (Some(rel("Film", TERAZ - 3000, TERAZ + 2400)), Some(rel("Noc", TERAZ + 2400, TERAZ + 9000)))
            }
        };
        o.udalost(UdalostStanic::Program { stanica: i, teraz, dalej });
    }
    for i in o.potrebne_loga() {
        let (w, h) = if i % 2 == 0 { (160, 90) } else { (64, 64) };
        let body = (0..w * h).map(|p| if (p / w + p % w) % 16 < 8 { 0xE04040 } else { 0xF0F0F0 }).collect();
        o.udalost(UdalostStanic::Logo(i, Plagat { body, w, h }));
    }
}

#[test]
fn start_skupiny_prehratie_a_oblubene() {
    let mut o = ZoznamStanic::nova(StupnicaTv::REFERENCNA, udaje());
    assert!(o.dva_stlpce());
    assert_eq!(o.aktivna_skupina(), PolozkaSkupin::Oblubene);
    assert_eq!(o.stanice(), [3, 10]);
    assert_eq!(
        o.zameranie(),
        (ZonaStanic::Stanice, Some(PolozkaSkupin::Oblubene), Some(10)),
        "posledná pozeraná"
    );
    // do skupín a na Všetky
    k(&mut o, Kluc::Vlavo);
    assert_eq!(o.zameranie().0, ZonaStanic::Skupiny);
    assert_eq!(o.zameranie().1, Some(PolozkaSkupin::Oblubene));
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.aktivna_skupina(), PolozkaSkupin::Vsetky);
    assert_eq!(o.stanice().len(), 60);
    assert_eq!(o.zameranie(), (ZonaStanic::Stanice, Some(PolozkaSkupin::Vsetky), Some(0)));
    // posun nadol – zameraná je stále viditeľná
    for _ in 0..30 {
        k(&mut o, Kluc::Dole);
    }
    assert_eq!(o.zameranie().2, Some(30));
    assert!(o.viditelne().contains(&30) && !o.viditelne().contains(&0));
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::Prehraj(30)));
    // obľúbená Ponukou: pridať a odobrať
    assert_eq!(k(&mut o, Kluc::Ponuka).prikaz, Some(PrikazStanic::Oblubena(30, true)));
    assert_eq!(k(&mut o, Kluc::Ponuka).prikaz, Some(PrikazStanic::Oblubena(30, false)));
    // skupina zdroja: len jej stanice
    k(&mut o, Kluc::Vlavo);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Dole);
    assert_eq!(o.zameranie().1, Some(PolozkaSkupin::Skupina(1)));
    k(&mut o, Kluc::Ok);
    assert_eq!(o.stanice(), (0..60).filter(|i| i % 5 == 1).collect::<Vec<_>>());
    // odobratie poslednej obľúbenej v Obľúbených → zameranie na skupiny
    let mut o = ZoznamStanic::nova(StupnicaTv::REFERENCNA, udaje());
    k(&mut o, Kluc::Ponuka);
    k(&mut o, Kluc::Ponuka);
    assert!(o.stanice().is_empty());
    assert_eq!(o.zameranie().0, ZonaStanic::Skupiny);
    assert_eq!(k(&mut o, Kluc::Spat).prikaz, Some(PrikazStanic::Zavriet));
}

/// H41 (vlastník 6. 12.): v staniciach Page Up / Page Down (CH±) o viditeľnú stranu (nie o 1), Home / End =
/// prvá / posledná stanica; v skupinách rovnako; na kraji nič.
#[test]
fn strana_zaciatok_koniec() {
    let mut o = ZoznamStanic::nova(StupnicaTv::REFERENCNA, udaje());
    k(&mut o, Kluc::Vlavo);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zameranie(), (ZonaStanic::Stanice, Some(PolozkaSkupin::Vsetky), Some(0)));
    let strana = o.viditelne().len();
    assert!(strana > 1);
    assert!(k(&mut o, Kluc::StranaDole).prekresli.is_some());
    assert_eq!(o.zameranie().2, Some(strana), "o viditeľnú stranu");
    assert!(o.viditelne().contains(&strana));
    k(&mut o, Kluc::StranaHore);
    assert_eq!(o.zameranie().2, Some(0));
    assert_eq!(k(&mut o, Kluc::StranaHore), OdozvaStanic::default(), "na začiatku nič");
    assert!(k(&mut o, Kluc::Koniec).prekresli.is_some());
    assert_eq!(o.zameranie().2, Some(59));
    assert!(o.viditelne().contains(&59));
    assert_eq!(k(&mut o, Kluc::Koniec), OdozvaStanic::default());
    assert_eq!(k(&mut o, Kluc::StranaDole), OdozvaStanic::default());
    k(&mut o, Kluc::Zaciatok);
    assert_eq!(o.zameranie().2, Some(0));
    // skupiny: End → posledná, Home → prvá
    k(&mut o, Kluc::Vlavo);
    let skupiny = o.polozky_skupin().to_vec();
    k(&mut o, Kluc::Koniec);
    assert_eq!(o.zameranie().1, skupiny.last().copied());
    k(&mut o, Kluc::Zaciatok);
    assert_eq!(o.zameranie().1, skupiny.first().copied());
    assert_eq!(k(&mut o, Kluc::Zaciatok), OdozvaStanic::default());
}

/// Skok na písmeno v zozname staníc (vlastník 6. 12.): D → Deti, opakované → ďalšia; s = š; číslica je číslo
/// stanice, nie skok.
#[test]
fn skok_na_pismeno_v_staniciach() {
    let mut o = ZoznamStanic::nova(StupnicaTv::REFERENCNA, udaje());
    odpovedz(&mut o);
    k(&mut o, Kluc::Vlavo);
    // skupina Všetky (všetky stanice v poradí), potom do staníc
    let vsetky = o.polozky_skupin().iter().position(|p| *p == PolozkaSkupin::Vsetky).unwrap();
    for _ in 0..20 {
        if o.zameranie().1 == Some(PolozkaSkupin::Vsetky) {
            break;
        }
        let pos = o.polozky_skupin().iter().position(|p| Some(*p) == o.zameranie().1).unwrap_or(0);
        let kl = if pos < vsetky { Kluc::Dole } else { Kluc::Hore };
        k(&mut o, kl);
    }
    k(&mut o, Kluc::Ok);
    k(&mut o, Kluc::Vpravo);
    let meno =
        |o: &ZoznamStanic| o.zameranie().2.map(|i| udaje().stanice[i].meno.clone()).unwrap_or_default();
    let a = k(&mut o, Kluc::Znak('d'));
    assert!(meno(&o).starts_with("Deti"), "{}", meno(&o));
    assert!(a.prekresli.is_some());
    let prva = o.zameranie().2;
    k(&mut o, Kluc::Znak('D'));
    assert!(meno(&o).starts_with('D') && o.zameranie().2 != prva, "ďalšia na D: {}", meno(&o));
    k(&mut o, Kluc::Znak('s'));
    assert!(
        meno(&o).starts_with("Správy") || meno(&o).starts_with("Šport") || meno(&o).starts_with("Stanica")
    );
    let pred = o.zameranie();
    assert_eq!(k(&mut o, Kluc::Znak('5')), OdozvaStanic::default(), "číslica nie je skok");
    assert_eq!(o.zameranie(), pred);
}

#[test]
fn hladanie_cez_hostitela() {
    let mut o = ZoznamStanic::nova(StupnicaTv::REFERENCNA, udaje());
    k(&mut o, Kluc::Vlavo);
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie().1, Some(PolozkaSkupin::Hladat));
    k(&mut o, Kluc::Ok);
    assert!(o.hladanie().is_some());
    for c in "šport".chars() {
        k(&mut o, Kluc::Znak(c));
    }
    let od = k(&mut o, Kluc::Ok);
    assert_eq!(od.prikaz, Some(PrikazStanic::Hladaj("šport".into())));
    assert!(o.hladanie().is_none());
    assert_eq!(o.aktivna_skupina(), PolozkaSkupin::Vysledky);
    assert!(o.polozky_skupin().contains(&PolozkaSkupin::Vysledky));
    assert!(o.stanice().is_empty(), "kým hostiteľ neodpovie");
    o.udalost(UdalostStanic::Vysledky(vec![1, 6, 999]));
    assert_eq!(o.stanice(), [1, 6], "neplatný index sa zahodí");
    k(&mut o, Kluc::Vpravo);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::Prehraj(1)));
    // Späť v hľadaní ho zavrie bez príkazu
    k(&mut o, Kluc::Vlavo);
    while o.zameranie().1 != Some(PolozkaSkupin::Hladat) {
        k(&mut o, Kluc::Hore);
    }
    k(&mut o, Kluc::Ok);
    assert_eq!(k(&mut o, Kluc::Spat).prikaz, None);
    assert!(o.hladanie().is_none());
}

#[test]
fn program_a_loga_len_pre_viditelne_a_raz() {
    let mut o = ZoznamStanic::nova(StupnicaTv::REFERENCNA, udaje());
    k(&mut o, Kluc::Vlavo);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    o.udalost(UdalostStanic::Cas { teraz: TERAZ, posun_s: 0 });
    let v = o.viditelne();
    assert!(v.len() >= 6 && v.len() < 60, "viditeľných {}", v.len());
    assert_eq!(o.potrebny_program(), v);
    assert!(o.potrebny_program().is_empty(), "každá raz");
    let loga = o.potrebne_loga();
    assert_eq!(loga, v.iter().copied().filter(|i| i % 3 != 2).collect::<Vec<_>>());
    assert!(o.potrebne_loga().is_empty());
    // relácia skončí → program znova
    o.udalost(UdalostStanic::Program {
        stanica: v[0],
        teraz: Some(rel("Správy", TERAZ - 60, TERAZ + 60)),
        dalej: None,
    });
    o.udalost(UdalostStanic::Cas { teraz: TERAZ + 30, posun_s: 0 });
    assert!(o.potrebny_program().is_empty());
    o.udalost(UdalostStanic::Cas { teraz: TERAZ + 120, posun_s: 0 });
    assert_eq!(o.potrebny_program(), [v[0]]);
}

fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
        && x + w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
        && y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
        && y + h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5
}

/// Súvislé oblasti bodov presne farby `f` väčšie ako 40 × 40 (rámiky zamerania).
fn ramiky(p: &orchidea_pismo::Platno, f: u32) -> usize {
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
        if x1 - x0 >= 40 && y1 - y0 >= 40 {
            pocet += 1;
        }
    }
    pocet
}

/// Stavy: Všetky s programom a logami (zameraná stanica s dlhým menom), skupiny so zameraním na dlhej skupine,
/// prázdne Obľúbené, čakanie na výsledky hľadania, hľadanie (zadanie textu).
fn stavy(st: StupnicaTv) -> Vec<(&'static str, ZoznamStanic)> {
    let mut vsetky = ZoznamStanic::nova(st, udaje());
    k(&mut vsetky, Kluc::Vlavo);
    k(&mut vsetky, Kluc::Dole);
    k(&mut vsetky, Kluc::Ok);
    for _ in 0..7 {
        k(&mut vsetky, Kluc::Dole);
    }
    odpovedz(&mut vsetky);
    let mut skupiny = vsetky.clone();
    k(&mut skupiny, Kluc::Vlavo);
    while skupiny.zameranie().1 != Some(PolozkaSkupin::Skupina(4)) {
        k(&mut skupiny, Kluc::Dole);
    }
    let mut prazdne = ZoznamStanic::nova(st, UdajeStanic { oblubene: Vec::new(), ..udaje() });
    k(&mut prazdne, Kluc::Vlavo);
    while prazdne.zameranie().1 != Some(PolozkaSkupin::Oblubene) {
        k(&mut prazdne, Kluc::Hore);
    }
    k(&mut prazdne, Kluc::Ok);
    let mut hladanie = vsetky.clone();
    k(&mut hladanie, Kluc::Vlavo);
    while hladanie.zameranie().1 != Some(PolozkaSkupin::Hladat) {
        k(&mut hladanie, Kluc::Hore);
    }
    k(&mut hladanie, Kluc::Ok);
    for c in "sport".chars() {
        k(&mut hladanie, Kluc::Znak(c));
    }
    let mut hladam = hladanie.clone();
    k(&mut hladam, Kluc::Ok);
    let mut zalozky = vsetky.clone();
    k(&mut zalozky, Kluc::Vlavo);
    while zalozky.zameranie().0 != ZonaStanic::Zalozky {
        k(&mut zalozky, Kluc::Hore);
    }
    k(&mut zalozky, Kluc::Vpravo);
    let mut cislo = vsetky.clone();
    cislo.udalost(UdalostStanic::Cislo(Some((12, 2))));
    let mut cislo_nie_je = vsetky.clone();
    cislo_nie_je.udalost(UdalostStanic::Cislo(Some((99, 2))));
    vec![
        ("číslo 12_", cislo),
        ("číslo 99_ nie je", cislo_nie_je),
        ("záložky Filmy", zalozky),
        ("všetky", vsetky),
        ("skupiny", skupiny),
        ("prázdne obľúbené", prazdne),
        ("hľadám", hladam),
        ("hľadanie", hladanie),
    ]
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = stupnica(vp);
        let temy: Vec<&Tema> = if PLNE && vp == VelkostPisma::Bezne {
            TEMY.iter().copied().filter(|t| t.tmava).collect()
        } else {
            vec![&NOC]
        };
        let stavy = stavy(st);
        for j in Jazyk::VSETKY {
            for t in &temy {
                for (n, o) in &stavy {
                    let meno = format!("{} {} {} {n}", vp.text(), j.kod(), t.meno);
                    let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                    merat_kontrast(true);
                    let mut kr = o.kresli(&v, 1.0);
                    merat_kontrast(false);
                    let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                    for m in &merania {
                        if let Some(min) = pozadovany_kontrast(t, m, true)
                            && m.najmensi + 1e-6 < min
                        {
                            chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", m.co, m.najmensi));
                        }
                    }
                    let texty: Vec<&Meranie> =
                        merania.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                    assert!(texty.len() >= 2, "{meno}: málo textov");
                    for m in &texty {
                        assert!(
                            v_bezpecnej_ploche(m.x, m.y, m.w, m.h),
                            "{meno}: „{}“ mimo bezpečnej plochy ({:.0}, {:.0}, {:.0} × {:.0})",
                            m.co,
                            m.x,
                            m.y,
                            m.w,
                            m.h
                        );
                        assert!(m.velkost + 1e-3 >= st.popis.velkost, "{meno}: „{}“ menší ako popis", m.co);
                    }
                    for (i, a) in texty.iter().enumerate() {
                        for b in &texty[i + 1..] {
                            let prekryv =
                                a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                            assert!(!prekryv, "{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co);
                        }
                    }
                    if *n == "všetky" {
                        // zameraná stanica 8 s dlhým menom (skrátené), „ďalej“ pre ňu
                        // H130: pri menšej mierke (Menšie, dolná hranica 0,55) sa dlhé meno môže zmestiť celé
                        assert!(texty.iter().any(|m| m.co.starts_with("Stanica s")), "{meno}");
                        assert!(texty.iter().any(|m| m.co.contains("Noc")), "{meno}: ďalej");
                    }
                    if PLNE && t.meno == NOC.meno && j == Jazyk::Sk {
                        assert_eq!(ramiky(&kr.p, t.zameranie), 1, "{meno}: rámikov zamerania");
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

#[test]
fn prekreslenie_len_zmien() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Cs };
    let mut o = ZoznamStanic::nova(StupnicaTv::REFERENCNA, udaje());
    odpovedz(&mut o);
    let mut udalosti: Vec<UdalostStanic> = [
        Kluc::Vlavo,
        Kluc::Dole,
        Kluc::Hore,
        Kluc::Dole,
        Kluc::Ok,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Vlavo,
        Kluc::Vpravo,
    ]
    .into_iter()
    .map(UdalostStanic::Kluc)
    .collect();
    udalosti.push(UdalostStanic::Cas { teraz: TERAZ + 60, posun_s: 3600 });
    udalosti.push(UdalostStanic::Cas { teraz: TERAZ + 70, posun_s: 3600 });
    udalosti.push(UdalostStanic::Program {
        stanica: 2,
        teraz: Some(rel("Nová", TERAZ, TERAZ + 600)),
        dalej: None,
    });
    let udalosti = if PLNE { udalosti } else { udalosti[..3].to_vec() };
    let mut pred = o.kresli(&v, 1.0).p;
    for (n, u) in udalosti.into_iter().enumerate() {
        let a = o.udalost(u.clone());
        let po = o.kresli(&v, 1.0).p;
        match a.prekresli {
            None => assert!(pred == po, "krok {n} {u:?}: bez prekreslenia, ale obraz sa zmenil"),
            Some(ob) => {
                for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                    if x != y {
                        let (bx, by) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                        assert!(
                            bx >= ob.x.floor()
                                && bx < (ob.x + ob.w).ceil()
                                && by >= ob.y.floor()
                                && by < (ob.y + ob.h).ceil(),
                            "krok {n} {u:?}: zmenený bod ({bx}, {by}) mimo oblasti {ob:?}"
                        );
                    }
                }
            }
        }
        pred = po;
    }
}

/// Záložky Živé · Filmy · Seriály (I4): ▲ z prvej skupiny, ◀▶, OK vydá príkaz VOD, ▼ späť; pri M3U nie sú.
#[test]
fn zalozky_filmy_a_serialy() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut o = ZoznamStanic::nova(StupnicaTv::REFERENCNA, udaje());
    k(&mut o, Kluc::Vlavo);
    for _ in 0..30 {
        if o.zameranie().0 == ZonaStanic::Zalozky {
            break;
        }
        k(&mut o, Kluc::Hore);
    }
    assert_eq!((o.zameranie().0, o.zalozka()), (ZonaStanic::Zalozky, 0));
    // pohyb po záložkách prekreslí len hlavičku
    let pred = o.kresli(&v, 1.0).p;
    let a = k(&mut o, Kluc::Vpravo);
    let po = o.kresli(&v, 1.0).p;
    let ob = a.prekresli.expect("prekreslenie");
    for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
        if x != y {
            let (bx, by) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
            assert!(by >= ob.y.floor() && by < (ob.y + ob.h).ceil(), "bod ({bx}, {by}) mimo {ob:?}");
        }
    }
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::Vod(DruhVod::Filmy)));
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zalozka(), 2);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::Vod(DruhVod::Serialy)));
    k(&mut o, Kluc::Vlavo);
    k(&mut o, Kluc::Vlavo);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, None);
    assert_eq!(o.zameranie().0, ZonaStanic::Skupiny);
    // zo stanice: ▲ na prvej stanici, ▼ vráti do staníc
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie().0, ZonaStanic::Stanice);
    for _ in 0..60 {
        if o.zameranie().0 == ZonaStanic::Zalozky {
            break;
        }
        k(&mut o, Kluc::Hore);
    }
    assert_eq!(o.zameranie().0, ZonaStanic::Zalozky);
    k(&mut o, Kluc::Dole);
    assert_eq!(o.zameranie().0, ZonaStanic::Stanice);
    assert_eq!(k(&mut o, Kluc::Spat).prikaz, Some(PrikazStanic::Zavriet));
    // M3U bez VOD: ▲ v prvej skupine nič, hlavička bez záložiek
    let mut m = ZoznamStanic::nova(StupnicaTv::REFERENCNA, UdajeStanic { vod: false, ..udaje() });
    k(&mut m, Kluc::Vlavo);
    for _ in 0..30 {
        k(&mut m, Kluc::Hore);
    }
    assert_eq!(m.zameranie().0, ZonaStanic::Skupiny);
}

/// Rozpísané číslo stanice v hlavičke (I4): meno stanice s číslom, „nie je“, nuly na začiatku, prekreslí sa len
/// hlavička; skrytie vráti zdroj a skupinu.
#[test]
fn rozpisane_cislo_v_hlavicke() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut o = ZoznamStanic::nova(StupnicaTv::REFERENCNA, udaje());
    odpovedz(&mut o);
    let zameranie = o.zameranie();
    let pred = o.kresli(&v, 1.0).p;
    let a = o.udalost(UdalostStanic::Cislo(Some((12, 2))));
    assert_eq!(o.zameranie(), zameranie);
    let c = o.cislo().unwrap();
    assert_eq!((c.text().as_str(), c.meno.as_deref()), ("12_", Some("Šport 12")));
    let po = o.kresli(&v, 1.0).p;
    let ob = a.prekresli.expect("prekreslenie");
    let mut zmenene = 0;
    for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
        if x != y {
            zmenene += 1;
            let by = (i / po.sirka) as f32;
            assert!(by >= ob.y.floor() && by < (ob.y + ob.h).ceil(), "bod mimo hlavičky {ob:?}");
        }
    }
    assert!(zmenene > 100);
    // tá istá hodnota znova – nič
    assert_eq!(o.udalost(UdalostStanic::Cislo(Some((12, 2)))).prekresli, None);
    // štvrtá číslica bez podčiarkovníka, nuly na začiatku, neexistujúce číslo
    o.udalost(UdalostStanic::Cislo(Some((1234, 4))));
    assert_eq!(o.cislo().unwrap().text(), "1234");
    o.udalost(UdalostStanic::Cislo(Some((7, 3))));
    assert_eq!(
        (o.cislo().unwrap().text().as_str(), o.cislo().unwrap().meno.as_deref()),
        ("007_", Some("Šport 7"))
    );
    o.udalost(UdalostStanic::Cislo(Some((99, 2))));
    assert!(o.cislo().unwrap().meno.is_none());
    // skrytie: obraz ako pred písaním
    assert!(o.udalost(UdalostStanic::Cislo(None)).prekresli.is_some());
    assert!(o.kresli(&v, 1.0).p == pred);
}

/// **H176 d1 (A):** hlásenie „Nedostupná (server odmietol)“ v hlavičke zoznamu ukáže číslo stanice tak, ako ho
/// používateľ pozná – „23“, nie „0023“ (predtým `cislic` = 4 → nuly na začiatku).
#[test]
fn h176_hlasenie_cislo_bez_nul() {
    let mut o = ZoznamStanic::nova(StupnicaTv::REFERENCNA, udaje());
    odpovedz(&mut o);
    let a = o.udalost(UdalostStanic::Hlasenie(Some((23, "Nedostupná (server odmietol)".into()))));
    assert!(a.prekresli.is_some());
    let c = o.cislo().unwrap();
    assert_eq!((c.text().as_str(), c.meno.as_deref()), ("23", Some("Nedostupná (server odmietol)")));
    assert!(o.udalost(UdalostStanic::Hlasenie(None)).prekresli.is_some());
    assert!(o.cislo().is_none());
}
