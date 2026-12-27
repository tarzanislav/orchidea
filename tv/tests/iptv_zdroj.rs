//! Pridanie zdroja IPTV (I3) – kroky M3U a Xtream Codes, chyby od hostiteľa, súkromie (`Debug` bez adresy, mena
//! a hesla), skryté heslo, klávesnica textu (veľké písmená, znaky, medzera); obraz pri každej veľkosti písma
//! a v troch jazykoch: text v bezpečnej ploche, nie menší ako popis, bez prekrytia, kontrast, jeden rámik;
//! prekreslenie len zmenenej oblasti.

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{
    ChybaZdroja, DruhZdroja, OdozvaZdroja, PoleZdroja, PridanieZdroja, PrikazZdroja, StavZdroja,
    UdalostZdroja, ZadanyZdroj,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn k(o: &mut PridanieZdroja, kl: Kluc) -> OdozvaZdroja {
    o.udalost(UdalostZdroja::Kluc(kl))
}

fn pis(o: &mut PridanieZdroja, s: &str) {
    for c in s.chars() {
        k(o, Kluc::Znak(c));
    }
}

/// Napíše text znakmi od hostiteľa a potvrdí (po znaku je zameraný kláves potvrdenia).
fn zadaj(o: &mut PridanieZdroja, s: &str) -> OdozvaZdroja {
    pis(o, s);
    k(o, Kluc::Ok)
}

/// Presunie zameranie klávesnice na `(rad, i)` šípkami.
fn na(o: &mut PridanieZdroja, rad: usize, i: usize) {
    // H437: klávesnica ide dookola – na prvý kláves Home (Kluc::Zaciatok)
    k(o, Kluc::Zaciatok);
    for _ in 0..rad {
        k(o, Kluc::Dole);
    }
    for _ in 0..i {
        k(o, Kluc::Vpravo);
    }
    assert_eq!(o.zadanie().unwrap().zameranie(), (rad, i));
}

fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
        && x + w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
        && y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
        && y + h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5
}

#[test]
fn xtream_po_krokoch_chyba_prihlasenia_a_sukromie() {
    let mut o = PridanieZdroja::nova(StupnicaTv::REFERENCNA);
    assert_eq!(o.stav(), StavZdroja::Druh { zamerany: DruhZdroja::M3u });
    k(&mut o, Kluc::Dole);
    assert_eq!(o.stav(), StavZdroja::Druh { zamerany: DruhZdroja::Xtream });
    k(&mut o, Kluc::Ok);
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Server));
    zadaj(&mut o, "http://tv.priklad.sk:8080");
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Meno));
    zadaj(&mut o, "Jano Novak");
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Heslo));
    // heslo: body a posledný napísaný znak, po ďalšom stlačení len body
    pis(&mut o, "Ab1!");
    assert_eq!(o.zadanie().unwrap().zobrazeny_text(), "•••!");
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zadanie().unwrap().zobrazeny_text(), "••••");
    k(&mut o, Kluc::Dole);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, None);
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Nazov));
    // názov je nepovinný – prázdne pole sa dá potvrdiť
    k(&mut o, Kluc::Koniec); // H437: End = kláves potvrdenia
    let od = k(&mut o, Kluc::Ok);
    let Some(PrikazZdroja::Uloz(z)) = od.prikaz else { panic!("čakal som Uloz, prišlo {od:?}") };
    assert_eq!(
        z,
        ZadanyZdroj::Xtream {
            server: "http://tv.priklad.sk:8080".into(),
            meno: "Jano Novak".into(),
            heslo: "Ab1!".into(),
            nazov: String::new(),
        }
    );
    assert_eq!(o.stav(), StavZdroja::Overujem);
    // súkromie: Debug bez adresy, mena a hesla
    for d in [format!("{z:?}"), format!("{o:?}"), format!("{:?}", PrikazZdroja::Uloz(z.clone()))] {
        for tajne in ["priklad", "Jano", "Ab1"] {
            assert!(!d.contains(tajne), "{d}");
        }
    }
    // server odmietol prihlásenie → krok mena s hlásením, meno ostane
    let od = o.udalost(UdalostZdroja::Chyba(ChybaZdroja::Prihlasenie));
    assert!(od.prekresli.is_some());
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Meno));
    let z = o.zadanie().unwrap();
    assert!(z.ukazuje_chybu());
    assert_eq!(z.dlzka(), 10);
    // Späť po krokoch až k zavretiu
    k(&mut o, Kluc::Spat);
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Server));
    assert_eq!(o.zadanie().unwrap().dlzka(), 25);
    k(&mut o, Kluc::Spat);
    assert_eq!(o.stav(), StavZdroja::Druh { zamerany: DruhZdroja::Xtream });
    assert_eq!(k(&mut o, Kluc::Spat).prikaz, Some(PrikazZdroja::Zavriet));
}

#[test]
fn m3u_povinna_adresa_chyba_zoznamu_a_zrusenie_overenia() {
    let mut o = PridanieZdroja::nova(StupnicaTv::REFERENCNA);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Adresa));
    // prázdna adresa sa nedá potvrdiť
    k(&mut o, Kluc::Koniec); // H437: End = kláves potvrdenia
    assert_eq!(k(&mut o, Kluc::Ok), OdozvaZdroja::default());
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Adresa));
    zadaj(&mut o, "http://iptv.local/Zoznam.m3u?typ=plus");
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Nazov));
    let od = zadaj(&mut o, "Domáca IPTV");
    assert_eq!(
        od.prikaz,
        Some(PrikazZdroja::Uloz(ZadanyZdroj::M3u {
            adresa: "http://iptv.local/Zoznam.m3u?typ=plus".into(),
            nazov: "Domáca IPTV".into(),
        }))
    );
    // Späť počas overovania → zrušiť overenie, späť na posledné pole
    assert_eq!(k(&mut o, Kluc::Spat).prikaz, Some(PrikazZdroja::ZrusOverenie));
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Nazov));
    // chyba mimo overovania sa nevšíma
    assert_eq!(o.udalost(UdalostZdroja::Chyba(ChybaZdroja::Adresa)), OdozvaZdroja::default());
    k(&mut o, Kluc::Koniec); // H437: End = kláves potvrdenia
    k(&mut o, Kluc::Ok);
    o.udalost(UdalostZdroja::Chyba(ChybaZdroja::Zoznam));
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Adresa));
    assert!(o.zadanie().unwrap().ukazuje_chybu());
    // zmena druhu zahodí zadané hodnoty
    k(&mut o, Kluc::Spat);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Server));
    assert_eq!(o.zadanie().unwrap().dlzka(), 0);
}

#[test]
fn klavesnica_textu_velke_pismena_znaky_a_medzera() {
    let mut o = PridanieZdroja::nova(StupnicaTv::REFERENCNA);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    zadaj(&mut o, "http://s");
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Meno));
    // H437: číslice, tri rady písmen („áč“ a ⌫ v treťom), dole ?123 (2 stĺpce), ⇧, 🌐, medzera, potvrdenie
    assert_eq!(o.zadanie().unwrap().pocty_klaves(), vec![10, 10, 10, 10, 5]);
    // ⇧ → jedno veľké písmeno; „q“ (rad 1, kláves 0) napíše „Q“ a ⇧ sa vypne
    na(&mut o, 4, 1);
    k(&mut o, Kluc::Ok);
    assert!(o.zadanie().unwrap().velke_pismena());
    na(&mut o, 1, 0);
    k(&mut o, Kluc::Ok);
    assert!(!o.zadanie().unwrap().velke_pismena(), "⇧ raz platí na jedno písmeno");
    // „?123“ → znaky: rad 1 `: / \ ' " ! ? & ( )`, rad 2 `@ # % …`
    na(&mut o, 4, 0);
    k(&mut o, Kluc::Ok);
    let z = o.zadanie().unwrap();
    assert!(z.strana_znakov() && !z.velke_pismena());
    assert_eq!(z.pocty_klaves(), vec![10, 10, 10, 10, 5]);
    na(&mut o, 1, 5);
    k(&mut o, Kluc::Ok); // „!“
    na(&mut o, 2, 0);
    k(&mut o, Kluc::Ok); // „@“
    na(&mut o, 4, 3);
    k(&mut o, Kluc::Ok); // medzera
    // z medzery (stĺpce 4 – 6, cieľ v strede) nahor do stĺpca 5 – drží stĺpec
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zadanie().unwrap().zameranie(), (3, 5));
    // dookola: ▲ z prvého radu do dolného, ◀ zo začiatku radu na koniec
    na(&mut o, 0, 0);
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zadanie().unwrap().zameranie().0, 4);
    na(&mut o, 1, 0);
    k(&mut o, Kluc::Vlavo);
    assert_eq!(o.zadanie().unwrap().zameranie(), (1, 9));
    // „abc“ späť na písmená, „q“ → „q“
    na(&mut o, 4, 0);
    k(&mut o, Kluc::Ok);
    let z = o.zadanie().unwrap();
    assert!(!z.strana_znakov() && !z.velke_pismena());
    na(&mut o, 1, 0);
    k(&mut o, Kluc::Ok);
    // „áč“ → diakritika: „á“, potom ⇧ a „š“ → „Š“
    na(&mut o, 3, 0);
    k(&mut o, Kluc::Ok);
    assert!(o.zadanie().unwrap().strana_diakritiky());
    na(&mut o, 1, 0);
    k(&mut o, Kluc::Ok);
    na(&mut o, 4, 1);
    k(&mut o, Kluc::Ok);
    na(&mut o, 2, 4);
    k(&mut o, Kluc::Ok);
    na(&mut o, 4, 4);
    k(&mut o, Kluc::Ok);
    k(&mut o, Kluc::Spat); // z hesla späť na meno – meno ostalo
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Meno));
    assert_eq!(o.zadanie().unwrap().zobrazeny_text(), "Q!@ qáŠ");
}

/// **H437:** číslice ovládača ako na telefóne – 2 2 = „b“, 2 2 2 2 = „á“ (slovenské rozloženie), 0 = medzera;
/// v poli adresy číslica najprv (2 = „2“, 2 2 = „a“). **H455 (posudok Fable 25. 12.):** v poli mena a hesla tiež
/// číslica najprv; T9 písmená prvé ostávajú v názve zdroja (voľný text).
#[test]
fn h437_cislice_ako_na_telefone() {
    orchidea_tv::klavesnica::nastav_povolene(
        &[orchidea_lokalizacia::klavesnica::Rozlozenie::Sk],
        orchidea_tv::texty::Jazyk::Sk,
    );
    let mut o = PridanieZdroja::nova(StupnicaTv::REFERENCNA);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    // adresa servera: 2 = „2“, 2 2 = „a“
    k(&mut o, Kluc::Cislica(2));
    k(&mut o, Kluc::Cislica(2));
    assert_eq!(o.zadanie().unwrap().zobrazeny_text(), "a");
    k(&mut o, Kluc::Zmaz);
    zadaj(&mut o, "http://s");
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Meno));
    // H455: meno – číslica najprv (1 2 3 = „123“), 2 2 = „a“
    for d in [1, 2, 3] {
        k(&mut o, Kluc::Cislica(d));
    }
    assert_eq!(o.zadanie().unwrap().zobrazeny_text(), "123");
    k(&mut o, Kluc::Cislica(2));
    k(&mut o, Kluc::Cislica(2));
    assert_eq!(o.zadanie().unwrap().zobrazeny_text(), "123a");
    // po číslici je zameraný kláves potvrdenia – OK potvrdí
    assert_eq!(o.zadanie().unwrap().zameranie(), (4, 4));
    k(&mut o, Kluc::Ok);
    // heslo (skryté) – číslica najprv
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Heslo));
    assert!(o.zadanie().unwrap().pole().skryte);
    for d in [4, 5] {
        k(&mut o, Kluc::Cislica(d));
    }
    assert_eq!(o.zadanie().unwrap().zobrazeny_text(), "•5");
    k(&mut o, Kluc::Ok);
    // názov (voľný text) – T9 písmená prvé
    assert_eq!(o.stav(), StavZdroja::Pole(PoleZdroja::Nazov));
    for d in [2, 2, 0, 2, 2, 2, 2] {
        k(&mut o, Kluc::Cislica(d));
    }
    assert_eq!(o.zadanie().unwrap().zobrazeny_text(), "b á");
    orchidea_tv::klavesnica::zabudni();
}

/// Stavy na meranie obrazu: výber druhu (oba zamerané), server s chybou, heslo s posledným znakom, meno na strane
/// znakov, názov a overovanie.
fn stavy(st: StupnicaTv) -> Vec<(&'static str, PridanieZdroja, usize)> {
    let druh = PridanieZdroja::nova(st);
    let mut xtream = druh.clone();
    k(&mut xtream, Kluc::Dole);
    let mut server = xtream.clone();
    k(&mut server, Kluc::Ok);
    pis(&mut server, "http://velmi-dlha-adresa-servera.poskytovatel-iptv.example:25461");
    let mut meno = server.clone();
    k(&mut meno, Kluc::Ok);
    server = meno.clone();
    k(&mut server, Kluc::Spat);
    let mut overujem = meno.clone();
    zadaj(&mut overujem, "jano");
    zadaj(&mut overujem, "tajne");
    zadaj(&mut overujem, "Moja IPTV");
    let mut chyba = overujem.clone();
    chyba.udalost(UdalostZdroja::Chyba(ChybaZdroja::Adresa));
    let mut heslo = meno.clone();
    zadaj(&mut heslo, "jano");
    pis(&mut heslo, "tajne");
    for _ in 0..4 {
        k(&mut meno, Kluc::Dole);
    }
    k(&mut meno, Kluc::Vpravo);
    k(&mut meno, Kluc::Ok);
    let mut nazov = heslo.clone();
    k(&mut nazov, Kluc::Ok);
    vec![
        ("druh", druh, 1),
        ("druh xtream", xtream, 1),
        ("server", server, 1),
        ("server s chybou", chyba, 1),
        ("meno – znaky", meno, 1),
        ("heslo", heslo, 1),
        ("názov", nazov, 1),
        ("overujem", overujem, 0),
    ]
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
                for (n, o, ramikov) in &stavy {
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
                            "{meno}: „{}“ mimo bezpečnej plochy",
                            m.co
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
                    if n.starts_with("druh") {
                        // obe voľby majú meno aj popis
                        assert!(texty.iter().any(|m| m.co.contains("M3U")), "{meno}: voľba M3U");
                        assert!(texty.iter().any(|m| m.co == "Xtream Codes"), "{meno}: voľba Xtream");
                        assert!(texty.len() >= 6, "{meno}: chýba popis voľby ({})", texty.len());
                    } else if *n != "overujem" {
                        // popisy všetkých klávesov sa zmestili (5 radov); H437: ⌫ ⇧ 🌐 sú kreslené ikony (bez
                        // textu) – ostatné klávesy a nadpis majú text
                        let klavesov: usize = o.zadanie().unwrap().pocty_klaves().iter().sum();
                        assert!(
                            texty.len() > klavesov - 3,
                            "{meno}: popisy klávesov {} ≤ {klavesov} − 3",
                            texty.len()
                        );
                    }
                    if PLNE && t.meno == NOC.meno && j == Jazyk::Sk {
                        assert_eq!(ramiky(&kr.p, t.zameranie), *ramikov, "{meno}: rámikov zamerania");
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
    let mut o = PridanieZdroja::nova(StupnicaTv::REFERENCNA);
    let kroky: Vec<UdalostZdroja> = [
        Kluc::Dole,
        Kluc::Hore,
        Kluc::Dole,
        Kluc::Ok,
        Kluc::Znak('h'),
        Kluc::Ok,
        Kluc::Znak('x'),
        Kluc::Ok,
        Kluc::Znak('t'),
        Kluc::Vlavo,
        Kluc::Ok,
        Kluc::Vpravo,
        Kluc::Ok,
    ]
    .into_iter()
    .map(UdalostZdroja::Kluc)
    .collect();
    let kroky = if PLNE { kroky } else { kroky[..4].to_vec() };
    let mut pred = o.kresli(&v, 1.0).p;
    for (n, u) in kroky.into_iter().enumerate() {
        let a = o.udalost(u);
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
