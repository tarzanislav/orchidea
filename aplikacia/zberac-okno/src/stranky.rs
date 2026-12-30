//! Obsah stránok okna zberača ako JSON: texty aj čísla sú hotové, stránka ich len rozloží. Čo sa z údajov nedá zistiť,
//! v odpovedi chýba (`null`) a stránka to neukáže.

mod aktualizacie;
mod dennik;
mod krabicka;
mod prehlad;
mod server;

use crate::json::{des, obj, pole, vol};
use crate::merania::{Vysledok, preco, vysledok};
use crate::motor::{Motor, Obraz, Otvorene, Spojenie};
use crate::slova::{DEN, Miestny, den, dlhy_datum, hodiny, kedy, kedy_kratko, na_cas, pocet, pred, z_casu};
use crate::stav::{Cinnost, Krabicka, Stav, Tlacidlo, Ukon, Uloha, ulohy};
use orchidea_media::json::Json;
use sklenik_merania::grafy::Rad;
use sklenik_merania::prehlad::{Hodnotenie, Meranie, Posudok, hlasenia_krabiciek, posudok};
use sklenik_merania::zoznam::Zariadenie;

pub use dennik::Vyber;

/// Ktorú stránku okno ukazuje.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Co {
    Prehlad,
    Merania,
    Grafy,
    Aktualizacie,
    Dennik(Vyber),
    Krabicka(u32),
    Nastavenia,
}

/// Celá odpoveď: spoločný stav okna a obsah otvorenej stránky.
pub fn odpoved(m: &mut Motor, o: &Obraz, co: &Co) -> Json {
    let svetla = m.svetla();
    let nepouzivane = m.nepouzivane.clone();
    let skutocne = m.teraz();
    let Some(ot) = &mut m.o else {
        return obj(vec![("stav", Json::Null), ("obsah", Json::Null), ("svetla", svetla.into())]);
    };
    let (treba, vediet) = ulohy(&o.krabicky, &o.okolie, o.teraz);
    let obsah = match co {
        Co::Prehlad => prehlad::obsah(ot, o, &treba, &vediet, skutocne),
        Co::Merania => merania(ot, o),
        Co::Grafy => grafy(ot, o),
        Co::Aktualizacie => aktualizacie::obsah(ot, o, &m.nastavenia),
        Co::Dennik(v) => dennik::obsah(ot, o, v),
        Co::Krabicka(c) => krabicka::obsah(ot, o, *c, nepouzivane.contains_key(c)),
        // nastavenia skladá most: pozná aj systém
        Co::Nastavenia => Json::Null,
    };
    obj(vec![("stav", stav_okna(ot, o, treba.len(), skutocne)), ("obsah", obsah), ("svetla", svetla.into())])
}

fn stav_okna(ot: &Otvorene, o: &Obraz, treba: usize, skutocne: Miestny) -> Json {
    let c = na_cas(skutocne);
    let (dobre, text) = match o.spojenie {
        Spojenie::Ok => {
            let vymena = ot.zbierka.pc.vymena.map(|v| format!(" · výmena údajov {}", pred(v, o.teraz)));
            (true, format!("Spojené so serverom zberača{}", vymena.unwrap_or_default()))
        }
        Spojenie::Mlci(od) => (
            false,
            format!("Bez spojenia so serverom od {} · zastupuje tento počítač", kedy_kratko(od, o.teraz)),
        ),
        Spojenie::Nikdy => {
            (false, "Server zberača sa zatiaľ neozval · údaje prijíma tento počítač".to_string())
        }
        Spojenie::ZberacNebezi(k) => (
            false,
            format!(
                "Zberač na tomto počítači nebeží{}",
                k.map_or(String::new(), |k| format!(" · posledné údaje {}", kedy(k, skutocne)))
            ),
        ),
    };
    let oznam = match o.spojenie {
        Spojenie::Mlci(od) => Some((
            format!("Bez spojenia so serverom zberača od {}.", kedy_kratko(od, o.teraz)),
            format!(
                "Údaje od krabičiek prijíma tento počítač. Čo posiela iba server (jeho denník, počasie, práca servera), \
                 je z {}.",
                kedy_kratko(od, o.teraz)
            ),
        )),
        Spojenie::ZberacNebezi(Some(k)) => Some((
            "Zberač na tomto počítači nebeží.".to_string(),
            format!("Všetko v tomto okne je z {}.", kedy_kratko(k, skutocne)),
        )),
        _ => None,
    };
    obj(vec![
        ("cas", format!("{}:{:02}:{:02}", c.3, c.4, c.5).into()),
        ("datum", dlhy_datum(skutocne).into()),
        ("hodiny", hodiny(skutocne).into()),
        ("spojenie", obj(vec![("dobre", dobre.into()), ("text", text.into())])),
        ("oznam", oznam.map_or(Json::Null, |(n, t)| obj(vec![("nadpis", n.into()), ("text", t.into())]))),
        ("treba", (treba as u64).into()),
        ("server", vol(o.server().map(|k| k.c))),
        ("krabicky", pole(o.krabicky.iter().map(|k| dlazdica(ot, o, k)))),
    ])
}

/// Krabička na dlaždicu, do zoznamov a do kvetu.
fn dlazdica(ot: &Otvorene, o: &Obraz, k: &Krabicka) -> Json {
    let verzia = k.verzia.as_deref().map(|v| ot.verzie.text(v));
    let najnovsia = ma_najnovsiu(ot, o, k);
    let ver = verzia.as_ref().map(|v| {
        let pozn = match (najnovsia, k.stav) {
            (true, _) => "najnovšia",
            (_, Stav::Vypnuta) => "novšiu dostane po zapnutí",
            _ => "čaká na novšiu",
        };
        format!("Verzia {v} · {pozn}")
    });
    obj(vec![
        ("c", k.c.into()),
        ("nazov", k.nazov.as_str().into()),
        ("popis", vol(k.popis.as_deref())),
        ("server", k.server.into()),
        ("stav", k.stav.kod().into()),
        ("slovo", k.slovo.into()),
        ("tep", k.tep.map_or(Json::Null, |t| des(t.round(), 0))),
        ("co", ot.verzie.dosad(&k.co).into()),
        ("ver", ver.unwrap_or_else(|| "Verziu zatiaľ nepoznáme".into()).into()),
    ])
}

fn ma_najnovsiu(ot: &Otvorene, o: &Obraz, k: &Krabicka) -> bool {
    k.verzia.as_deref().zip(o.nova.as_deref()).is_some_and(|(v, n)| ot.verzie.aspon(v, n))
}

fn uloha(u: &Uloha) -> Json {
    let tl = |t: &Tlacidlo| {
        let (urob, c) = match t.urob {
            Ukon::OtvorKrabicku(c) => ("krabicka", Some(c)),
            Ukon::NepouzivamKrabicku(c) => ("nepouzivam", Some(c)),
            Ukon::NainstalujZberac => ("instaluj", None),
            Ukon::SpustiZberac => ("spusti", None),
        };
        obj(vec![
            ("text", t.text.as_str().into()),
            ("urob", urob.into()),
            ("c", vol(c)),
            ("hlavne", t.hlavne.into()),
        ])
    };
    obj(vec![
        ("nadpis", u.nadpis.as_str().into()),
        ("text", u.text.as_str().into()),
        ("tlacidla", pole(u.tlacidla.iter().map(tl))),
    ])
}

// ---------------------------------------------------------------- merania

/// Posledné dokončené meranie krabičky s hodnotením.
struct Zmerane {
    m: Meranie,
    v: Vysledok,
    posudok: Posudok,
    preco: String,
}

impl Zmerane {
    fn znamka(&self) -> Option<(&'static str, Option<&'static str>)> {
        let h = self.posudok.hodnotenie?;
        let farba = match h {
            Hodnotenie::Super | Hodnotenie::Vynikajuce => Some("ok"),
            Hodnotenie::Dobre => None,
            Hodnotenie::Zle => Some("zasah"),
        };
        Some((h.text(), farba))
    }

    fn znamka_json(&self) -> Json {
        self.znamka().map_or(Json::Null, |(t, f)| obj(vec![("text", t.into()), ("farba", vol(f))]))
    }
}

fn posledne_meranie(ot: &mut Otvorene, zar: &Zariadenie) -> Option<Zmerane> {
    let m = ot.merania.krabicky(&ot.koren, zar).into_iter().rfind(|m| m.hotove.is_some())?;
    Some(zmerane(ot, zar, m))
}

fn zmerane(ot: &mut Otvorene, zar: &Zariadenie, m: Meranie) -> Zmerane {
    ot.obnov_prehlady();
    let z = ot.merania.zaznam(&m);
    // rovnaké podklady ako staré okno a export: posledný výsledok skúšobného filmu z prehľadov
    let texty = [ot.prehlady[0].text.as_str(), ot.prehlady[1].text.as_str()];
    let meno = format!("{:02} {}", zar.cislo, zar.nazov);
    let film = hlasenia_krabiciek(&texty, std::slice::from_ref(zar))
        .into_iter()
        .rfind(|h| h.krabicka == meno && h.text.contains("FILM_VYSLEDOK"))
        .map(|h| h.text);
    let posudok = posudok(&z.ukazovatele, film.as_deref());
    let v = vysledok(&z.ukazovatele);
    Zmerane { preco: preco(&v, &posudok), m, v, posudok }
}

/// Zariadenia, ktoré sa merajú (server zberača nie), v poradí okna.
fn merane(ot: &Otvorene, o: &Obraz) -> Vec<Zariadenie> {
    let v = ot.zbierka.zoznam.iter();
    v.filter(|z| o.krabicka(z.cislo).is_some_and(|k| !k.server)).cloned().collect()
}

fn merania(ot: &mut Otvorene, o: &Obraz) -> Json {
    let zariadenia = merane(ot, o);
    let mut riadky = Vec::new();
    let mut statistika = Vec::new();
    let mut hotove = 0;
    for z in &zariadenia {
        let vsetky = ot.merania.krabicky(&ot.koren, z);
        if !vsetky.is_empty() {
            let dnes = vsetky.iter().filter(|m| den(z_casu(m.zaciatok)) == den(o.teraz)).count();
            statistika.push(obj(vec![
                ("c", z.cislo.into()),
                ("spolu", (vsetky.len() as u64).into()),
                ("dnes", (dnes as u64).into()),
                ("dokoncenych", (vsetky.iter().filter(|m| m.hotove.is_some()).count() as u64).into()),
                ("miesto", crate::slova::velkost(vsetky.iter().map(|m| m.velkost).sum()).into()),
            ]));
        }
        let x = posledne_meranie(ot, z);
        hotove += usize::from(x.is_some());
        riadky.push(match x {
            None => obj(vec![("c", z.cislo.into()), ("znamka", Json::Null)]),
            Some(x) => obj(vec![
                ("c", z.cislo.into()),
                ("znamka", x.znamka_json()),
                ("tmax", x.v.najvyssia.map_or(Json::Null, |t| des(t.round(), 0))),
                ("hevc", x.v.hevc.map_or(Json::Null, |t| des(t.round(), 0))),
                ("preco", x.preco.as_str().into()),
                ("kedy", kedy(z_casu(x.m.hotove.unwrap_or(x.m.zaciatok)), o.teraz).into()),
            ]),
        });
    }
    let teraz = teraz_meria(o);
    obj(vec![
        ("riadky", if hotove == 0 { Json::Null } else { pole(riadky) }),
        ("statistika", pole(statistika)),
        ("teraz", teraz),
    ])
}

/// Kto práve meria alebo s meraním čaká.
fn teraz_meria(o: &Obraz) -> Json {
    const POTOM: &str = "Každá sa zmeria sama, keď ju 10 minút nikto nepoužíva.";
    let mut v: Vec<Json> = Vec::new();
    let mut bezi = Vec::new();
    for k in &o.krabicky {
        match k.cinnost {
            Cinnost::CakaNaChlad(od) => v.push(obj(vec![
                ("znak", if k.stav == Stav::Zasah { "zasah" } else { "pozor" }.into()),
                (
                    "nadpis",
                    format!(
                        "{} – meranie {} čaká, kým krabička vychladne.",
                        k.meno(),
                        crate::udalosti::od_kedy(od, o.teraz)
                    )
                    .into(),
                ),
                ("text", "Spustí sa samo, keď bude chladnejšia a nikto ju nebude používať.".into()),
            ])),
            Cinnost::Meria(od) => bezi.push(format!("{} (od {})", k.meno(), kedy_kratko(od, o.teraz))),
            _ => {}
        }
    }
    if v.is_empty() {
        let t = if bezi.is_empty() {
            format!("Teraz nemeria žiadna krabička. {POTOM}")
        } else {
            format!("Teraz sa meria: {}. {POTOM}", bezi.join(", "))
        };
        v.push(obj(vec![("znak", Json::Null), ("nadpis", "".into()), ("text", t.into())]));
    }
    pole(v)
}

// ---------------------------------------------------------------- grafy

fn grafy(ot: &mut Otvorene, o: &Obraz) -> Json {
    let zariadenia = merane(ot, o);
    let potvrdene: Vec<_> = ot
        .zbierka
        .pokusy
        .iter()
        .filter(|p| p.stav == crate::udalosti::StavPokusu::Hotovy)
        .map(|p| na_cas(p.kedy))
        .collect();
    let u = ot.merania.grafy(&ot.koren, &zariadenia, o.teraz, &potvrdene);
    if u.krivky.is_empty() && u.najvyssie.is_empty() && u.hevc.is_empty() {
        return Json::Null;
    }
    // zberač ich vedie, ako prišli prvé merania; vľavo má byť staršia verzia, aj keď ju niekto zmeral neskôr
    let mut verzie: Vec<usize> = (0..u.verzie.len()).collect();
    if u.verzie.iter().all(|v| ot.verzie.cas(v).is_some()) {
        verzie.sort_by_key(|&i| ot.verzie.cas(&u.verzie[i]));
    }
    let dni: Vec<Json> = u.dni.iter().map(|d| Json::from(format!("{}. {}.", d.2, d.1))).collect();
    let spolu = |v: &[Rad], f: &dyn Fn(&Rad) -> Json| {
        pole(v.iter().map(|r| obj(vec![("c", r.cislo.into()), ("body", f(r))])))
    };
    obj(vec![
        ("dni", Json::Pole(dni)),
        (
            "teplota",
            spolu(&u.krivky, &|r| {
                pole(zredkuj(&r.body, 160).iter().map(|b| pole([des(b.0, 2), des(b.1, 1)])))
            }),
        ),
        ("najvyssia", spolu(&u.najvyssie, &|r| pole(po_dnoch(&r.body, u.dni.len())))),
        (
            "hevc",
            obj(vec![
                ("verzie", pole(verzie.iter().map(|&i| Json::from(ot.verzie.kratko(&u.verzie[i]))))),
                ("nazvy", pole(verzie.iter().map(|&i| Json::from(ot.verzie.text(&u.verzie[i]))))),
                (
                    "rady",
                    spolu(&u.hevc, &|r| {
                        pole(verzie.iter().map(|&i| {
                            r.body.iter().find(|b| b.0 as usize == i).map_or(Json::Null, |b| des(b.1, 1))
                        }))
                    }),
                ),
            ]),
        ),
        (
            "aktivita",
            obj(vec![
                ("rady", spolu(&u.merania, &|r| pole(r.body.iter().map(|b| des(b.1, 0))))),
                ("aktualizacie", pole(u.aktualizacie.iter().map(|&n| n.into()))),
            ]),
        ),
    ])
}

/// Najvyššia hodnota každého dňa (x je deň so zlomkom).
fn po_dnoch(body: &[(f64, f64)], dni: usize) -> Vec<Json> {
    let mut v = vec![f64::NAN; dni];
    for (x, y) in body {
        if let Some(d) = v.get_mut(*x as usize) {
            *d = d.max(*y);
        }
    }
    v.into_iter().map(|y| des(y, 1)).collect()
}

/// Najviac asi `n` bodov krivky (prvý a posledný ostanú, z každého úseku najvyšší).
fn zredkuj(body: &[(f64, f64)], n: usize) -> Vec<(f64, f64)> {
    if body.len() <= n {
        return body.to_vec();
    }
    let krok = body.len().div_ceil(n);
    let mut v: Vec<(f64, f64)> = body
        .chunks(krok)
        .filter_map(|c| c.iter().copied().reduce(|a, b| if b.1 > a.1 { b } else { a }))
        .collect();
    v[0] = body[0];
    v.extend(body.last().filter(|b| v.last() != Some(b)));
    v
}

/// „zo 7“, ale „z 5“.
fn z_poctu(n: usize) -> String {
    let prva = n.to_string().chars().next().unwrap_or('1');
    let so = matches!(n, 4 | 6 | 7 | 14 | 16 | 17)
        || (n >= 40 && matches!(prva, '4' | '6' | '7'))
        || (100..200).contains(&n);
    format!("{} {n}", if so { "zo" } else { "z" })
}

/// Pred polnocou včerajška.
fn vcera(t: Miestny) -> Miestny {
    (den(t) - 1) * DEN
}

fn mnozstvo(n: usize) -> String {
    pocet(n, "krabička", "krabičky", "krabičiek")
}
