//! Tvar údajov Kinovne pre stránku (`Kn…` v `pc/rozhranie/src/program/most.ts`): všetko, čo majú tituly z IPTV, a čo
//! server vie navyše.

use crate::kinovna::karta::Karta;
use crate::kinovna::vyber::Moznosti;
use crate::kinovna::{Kluc, Tvar, ZiadostObrazka, film};
use crate::prehravanie::meno_jazyka;
use crate::riadenie::most::{desatinne, obj, volitelny};
use crate::riadenie::prehravanie::podnazov_dielu;
use lyra_s3::{
    DetailPolozky, DruhPolozky, DruhPrudu, DruhZoznamuServera, Osoba, StavVerzie, SuhrnPolozky, TitulServera,
    UdajePouzivatela, Verzia, ZoznamServera,
};
use lyra_stiahnutie::pravidla::rozlozenie;
use orchidea_media::json::Json;

type Polia = Vec<(&'static str, Json)>;

fn cislo(c: Option<impl Into<i64>>) -> Json {
    c.map_or(Json::Null, |c| c.into().into())
}

fn hodnotenie(h: Option<f64>) -> Json {
    h.filter(|h| *h > 0.0).map_or(Json::Null, |h| desatinne(h as f32))
}

fn mena(v: &[String]) -> Json {
    Json::Pole(v.iter().map(|m| m.as_str().into()).collect())
}

fn spolu(v: &[String]) -> Json {
    volitelny(Some(v.join(", ")).filter(|t| !t.is_empty()).as_deref())
}

/// Čo o divákovi a titule platí. `celok` = seriál alebo séria.
fn udaje(u: &UdajePouzivatela, celok: bool) -> Polia {
    let pozrete = u.pozrete || celok && u.zacate && u.nepozretych == Some(0);
    let podiel = u.priebeh.filter(|p| !pozrete && *p > 0.0);
    let zostava = podiel.zip(u.pozicia_ms).map(|(p, ms)| (ms as f64 / p - ms as f64) / 60_000.0);
    vec![
        ("pozrete", pozrete.into()),
        ("rozpozerane", podiel.map_or(Json::Null, |p| desatinne(p as f32))),
        ("zostava_min", zostava.map_or(Json::Null, |z| (z.ceil() as i64).into())),
        ("oblubene", u.oblubene.into()),
        ("chcem", u.na_neskor.into()),
        ("nepozretych", cislo(u.nepozretych)),
    ]
}

/// Z Kinovne sa nesťahuje; stránky z IPTV však tieto polia čakajú.
fn bez_stahovania() -> Polia {
    vec![
        ("stav", "nic".into()),
        ("popis", Json::Null),
        ("podiel", Json::Null),
        ("stiahnute", false.into()),
        ("stiahnute_inde", false.into()),
    ]
}

pub fn titul(k: &Karta, t: &TitulServera) -> Json {
    obj(polia_titulu(k, t))
}

fn polia_titulu(k: &Karta, t: &TitulServera) -> Polia {
    let kluc = if t.serial { Kluc::Serial(t.id.clone()) } else { Kluc::Film(t.id.clone()) };
    let mut v = vec![
        ("kluc", kluc.zapis().into()),
        ("druh", if t.serial { "serial" } else { "film" }.into()),
        ("nazov", t.nazov.as_str().into()),
        ("podnazov", Json::Null),
        ("serial", Json::Null),
        ("seria", Json::Null),
        ("diel", Json::Null),
        ("rok", cislo(t.rok)),
        ("zaner", spolu(&t.zanre)),
        ("hodnotenie", hodnotenie(t.hodnotenie)),
        ("kvalita", mena(&t.odznaky)),
        ("plagat", t.plagat.is_some().into()),
        ("siroky", t.pozadie.is_some().into()),
        ("zamknute", t.zamknuty.into()),
        ("kinovna", Json::Null),
    ];
    v.extend(udaje(k.udaje_titulu(t), t.serial));
    v.extend(bez_stahovania());
    v
}

/// Titul zoznamu, inak položka, ktorá prišla s prehľadom, sériou alebo zoznamom diváka.
pub fn polozka(k: &Karta, id: &str) -> Option<Json> {
    if let Some(t) = k.titul(id) {
        return Some(titul(k, t));
    }
    k.polozky.get(id).map(|p| obj(suhrn(k, p)))
}

/// Kľúč položky; séria a diel nesú aj seriál.
fn kluc(p: &SuhrnPolozky) -> Kluc {
    let serial = p.serial_id.clone().unwrap_or_default();
    match p.druh {
        DruhPolozky::Serial => Kluc::Serial(p.id.clone()),
        DruhPolozky::Sezona => Kluc::Seria(serial, p.id.clone()),
        DruhPolozky::Diel => Kluc::Diel(serial, p.id.clone()),
        _ => Kluc::Film(p.id.clone()),
    }
}

fn suhrn(k: &Karta, p: &SuhrnPolozky) -> Polia {
    let (nazov, podnazov) = nazvy_polozky(p);
    let druh = match p.druh {
        DruhPolozky::Serial => "serial",
        DruhPolozky::Sezona => "seria",
        DruhPolozky::Diel => "diel",
        _ => "film",
    };
    let o = &p.obrazky;
    let serial = p.serial_id.as_ref().map(|s| Kluc::Serial(s.clone()).zapis());
    let mut v = vec![
        ("kluc", kluc(p).zapis().into()),
        ("druh", druh.into()),
        ("nazov", nazov.into()),
        ("podnazov", volitelny(podnazov.as_deref())),
        ("serial", volitelny(serial.as_deref())),
        ("seria", cislo(p.cislo_sezony)),
        ("diel", cislo(p.cislo_dielu)),
        ("rok", cislo(p.rok)),
        ("zaner", Json::Null),
        ("hodnotenie", hodnotenie(p.hodnotenie)),
        ("kvalita", mena(&p.odznaky)),
        ("plagat", o.plagat.is_some().into()),
        ("siroky", (o.zaber.is_some() || o.pozadie.is_some()).into()),
        ("zamknute", p.zamknute.into()),
        ("kinovna", Json::Null),
    ];
    let celok = matches!(p.druh, DruhPolozky::Serial | DruhPolozky::Sezona);
    v.extend(udaje(k.udaje(&p.id).unwrap_or(&p.pouzivatel), celok));
    v.extend(bez_stahovania());
    v
}

/// Séria, číslo a názov dielu.
pub fn podnazov(p: &SuhrnPolozky) -> Option<String> {
    match p.cislo_sezony {
        Some(s) => podnazov_dielu(s, p.cislo_dielu, &p.nazov),
        None => Some(p.nazov.trim().to_string()).filter(|n| !n.is_empty()),
    }
}

fn nazvy_polozky(p: &SuhrnPolozky) -> (String, Option<String>) {
    match (&p.druh, &p.serial_nazov) {
        (DruhPolozky::Diel, Some(serial)) => (serial.clone(), podnazov(p)),
        _ => (p.nazov.clone(), None),
    }
}

/// Názov a podnázov pre prehrávač.
pub fn nazvy(k: &Karta, id: &str) -> (String, Option<String>) {
    if let Some(t) = k.titul(id) {
        return (t.nazov.clone(), t.rok.map(|r| r.to_string()));
    }
    let Some(p) = k.polozky.get(id) else { return Default::default() };
    // diel zo série názov seriálu mať nemusí
    let serial = p.serial_id.as_deref().and_then(|s| k.titul(s)).map(|t| t.nazov.clone());
    match nazvy_polozky(p) {
        (nazov, None) if p.druh == DruhPolozky::Diel => (serial.unwrap_or(nazov), podnazov(p)),
        (nazov, None) => (nazov, p.rok.map(|r| r.to_string())),
        x => x,
    }
}

/// Čo server v zozname neposiela, je `null`: podľa toho sa vyberať nedá.
pub fn moznosti(m: &Moznosti) -> Json {
    let v = |v: &[(String, usize)]| {
        let v = v.iter().map(|(m, n)| obj(vec![("id", m.as_str().into()), ("pocet", (*n as u64).into())]));
        Some(v.collect::<Vec<_>>()).filter(|v| !v.is_empty()).map_or(Json::Null, Json::Pole)
    };
    obj(vec![
        ("zanre", v(&m.zanre)),
        ("kvalita", v(&m.kvalita)),
        ("krajiny", v(&m.krajiny)),
        ("jazyky", v(&m.jazyky)),
        ("zvuk", Json::Null),
        ("titulky", Json::Null),
        ("roky", m.roky.map_or(Json::Null, |(a, b)| Json::Pole(vec![a.into(), b.into()]))),
    ])
}

/// Kto v štábe robí danú prácu; server ju pomenuje po anglicky, slovensky alebo česky.
fn stab(v: &[Osoba], praca: &[&str]) -> Json {
    let sedi = |o: &&Osoba| {
        let u = o.uloha.as_deref().map(lyra_iptv::bez_diakritiky).unwrap_or_default();
        praca.contains(&u.as_str())
    };
    let mut m: Vec<String> = Vec::new();
    for o in v.iter().filter(sedi) {
        if !m.contains(&o.meno) {
            m.push(o.meno.clone());
        }
    }
    m.truncate(4);
    spolu(&m)
}

pub fn podrobnosti(k: &Karta, d: &DetailPolozky) -> Polia {
    let s = &d.suhrn;
    let mut v = k.titul(&s.id).map_or_else(|| suhrn(k, s), |t| polia_titulu(k, t));
    // podrobnosti vedia žánre aj vtedy, keď ich zoznam nemá
    v.retain(|(k, _)| *k != "zaner");
    let povodny = s.povodny_nazov.as_deref().filter(|p| *p != s.nazov);
    let postava =
        |x: &Osoba| obj(vec![("meno", x.meno.as_str().into()), ("postava", volitelny(x.uloha.as_deref()))]);
    let herci = &d.herci[..d.herci.len().min(24)];
    let zoznamy = k.udaje(&s.id).map(|u| mena(&u.zoznamy));
    v.extend([
        ("nacitava", false.into()),
        ("povodny", volitelny(povodny)),
        ("opis", volitelny(s.popis.as_deref())),
        ("zaner", spolu(&d.zanre)),
        ("zanre", mena(&d.zanre)),
        ("dlzka_s", cislo(d.dlzka_min.map(|m| i64::from(m) * 60))),
        ("vek", volitelny(d.vekova_hranica.as_deref())),
        ("krajina", spolu(&s.krajiny)),
        ("rezia", stab(&d.stab, &["director", "reziser", "rezia", "rezie"])),
        ("scenar", stab(&d.stab, &["writer", "screenplay", "scenar", "scenarista", "screenwriter"])),
        ("hudba", stab(&d.stab, &["original music composer", "composer", "music", "hudba", "skladatel"])),
        ("kamera", stab(&d.stab, &["director of photography", "cinematography", "kamera", "kameraman"])),
        ("herci", Json::Pole(herci.iter().map(|x| x.meno.as_str().into()).collect())),
        ("obsadenie", Json::Pole(herci.iter().map(postava).collect())),
        ("pozadie", s.obrazky.pozadie.is_some().into()),
        ("verzie", Json::Pole(d.verzie.iter().map(|v| verzia(v, d)).collect())),
        ("zoznamy", zoznamy.unwrap_or(Json::Pole(Vec::new()))),
    ]);
    v
}

fn meno_kodeku(k: &str) -> String {
    match k.to_ascii_lowercase().as_str() {
        "h264" => "H.264".into(),
        "mpeg2video" => "MPEG-2".into(),
        "ac3" => "AC-3".into(),
        "eac3" => "E-AC-3".into(),
        "truehd" => "TrueHD".into(),
        "opus" => "Opus".into(),
        "subrip" | "srt" => "SRT".into(),
        "hdmv_pgs_subtitle" | "pgs" => "PGS".into(),
        "dvd_subtitle" | "vobsub" => "VobSub".into(),
        x => x.to_uppercase(),
    }
}

fn casti(v: impl IntoIterator<Item = Option<String>>) -> String {
    v.into_iter().flatten().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ")
}

fn verzia(v: &Verzia, d: &DetailPolozky) -> Json {
    let video = v.prudy.iter().find(|p| p.druh == DruhPrudu::Video);
    let kodek = video.and_then(|p| p.kodek.as_deref()).map(meno_kodeku);
    let rozmer = video.and_then(|p| Some(format!("{} × {}", p.sirka?, p.vyska?)));
    let hdr = Some(v.hdr.join(", "));
    let zvuk = v.prudy.iter().filter(|p| p.druh == DruhPrudu::Zvuk).filter_map(|p| {
        let kanalov = p.kanaly.and_then(|k| u8::try_from(k).ok()).map(|k| rozlozenie(k, None));
        let kodek = p.kodek.as_deref().map(meno_kodeku);
        Some(obj(vec![
            ("id", p.index?.into()),
            ("jazyk", volitelny(p.jazyk.as_deref())),
            ("meno", meno_jazyka(p.jazyk.as_deref(), p.nazov.as_deref()).into()),
            ("podrobnosti", casti([kanalov, kodek, p.komentar.then(|| "komentár".into())]).into()),
            // server ho pri prehrávaní prevedie
            ("prevod", (!film::vie_zvuk(p.kodek.as_deref())).into()),
        ]))
    });
    let titulky = |jazyk: Option<&str>, meno: Option<&str>, kodek: Option<&str>, vynutene: bool| {
        obj(vec![
            ("jazyk", volitelny(jazyk)),
            ("meno", meno_jazyka(jazyk, meno).into()),
            (
                "podrobnosti",
                casti([kodek.map(meno_kodeku), vynutene.then(|| "len cudzie reči".into())]).into(),
            ),
        ])
    };
    let v_subore = (v.prudy.iter().filter(|p| p.druh == DruhPrudu::Titulky))
        .map(|p| titulky(p.jazyk.as_deref(), p.nazov.as_deref(), p.kodek.as_deref(), p.vynuteny));
    let mimo = (v.externe.iter().filter(|p| p.druh == DruhPrudu::Titulky))
        .map(|p| titulky(p.jazyk.as_deref(), p.nazov.as_deref(), p.kodek.as_deref(), p.vynutena));
    let stitok = v.stitok.as_deref().or(v.trieda_rozlisenia.as_deref()).unwrap_or("Pôvodná");
    obj(vec![
        ("id", v.id.as_str().into()),
        ("nazov", stitok.into()),
        ("kvalita", casti([rozmer, kodek, hdr]).into()),
        ("subor", volitelny(v.kontajner.as_deref())),
        ("bajtov", v.velkost.map_or(Json::Null, Json::from)),
        ("dlzka_s", v.dlzka_ms.map_or(Json::Null, |d| (d / 1000).into())),
        ("predvolena", (d.preferovana_verzia.as_ref() == Some(&v.id)).into()),
        ("dostupna", (v.stav == StavVerzie::VPoriadku).into()),
        ("zvuk", Json::Pole(zvuk.collect())),
        ("titulky", Json::Pole(v_subore.chain(mimo).collect())),
    ])
}

fn deti<'a>(k: &'a Karta, id: &str) -> impl Iterator<Item = &'a SuhrnPolozky> {
    let v = k.deti.get(id).and_then(|d| d.hodnota.as_ref());
    v.into_iter().flatten().filter_map(|id| k.polozky.get(id))
}

pub fn serie(k: &Karta, serial: &str) -> Json {
    Json::Pole(deti(k, serial).filter_map(|s| seria(k, serial, &s.id)).collect())
}

/// Séria; kým program jej diely nepozná, je `nacitane` nepravda a vypýta ich príkaz `kn_seria`.
pub fn seria(k: &Karta, serial: &str, id: &str) -> Option<Json> {
    let s = k.polozky.get(id)?;
    let nacitane = k.deti.get(id).is_some_and(|d| d.hodnota.is_some());
    // presnejšie podľa dielov, ak ich program pozná
    let nepozretych = if nacitane {
        let v = deti(k, id).filter(|d| d.dostupne && !k.udaje(&d.id).unwrap_or(&d.pouzivatel).pozrete);
        u32::try_from(v.count()).ok()
    } else {
        k.udaje(id).unwrap_or(&s.pouzivatel).nepozretych
    };
    let diely = deti(k, id).enumerate().map(|(i, d)| diel(k, serial, i, d));
    Some(obj(vec![
        ("kluc", Kluc::Seria(serial.into(), id.into()).zapis().into()),
        ("cislo", s.cislo_sezony.unwrap_or(0).into()),
        ("nazov", s.nazov.as_str().into()),
        ("nepozretych", cislo(nepozretych)),
        ("nacitane", nacitane.into()),
        ("diely", Json::Pole(diely.collect())),
    ]))
}

fn diel(k: &Karta, serial: &str, i: usize, d: &SuhrnPolozky) -> Json {
    let mut v = vec![
        ("kluc", Kluc::Diel(serial.into(), d.id.clone()).zapis().into()),
        ("cislo", d.cislo_dielu.unwrap_or(i as u32 + 1).into()),
        ("nazov", volitelny(Some(d.nazov.trim()).filter(|n| !n.is_empty()))),
        // dĺžku dielu server uvádza až v jeho podrobnostiach a tie sa kvôli zoznamu nepýtajú
        ("dlzka_s", Json::Null),
        ("opis", volitelny(d.popis.as_deref())),
        ("obrazok", (d.obrazky.zaber.is_some() || d.obrazky.pozadie.is_some()).into()),
        ("dostupny", d.dostupne.into()),
    ];
    let u = udaje(k.udaje(&d.id).unwrap_or(&d.pouzivatel), false);
    v.extend(u.into_iter().filter(|(k, _)| matches!(*k, "pozrete" | "rozpozerane" | "zostava_min")));
    v.extend(bez_stahovania());
    obj(v)
}

pub fn zoznam(z: &ZoznamServera) -> Json {
    let (druh, predvolene) = match z.druh {
        DruhZoznamuServera::Oblubene => ("oblubene", "Obľúbené"),
        DruhZoznamuServera::ChcemVidiet => ("chcem", "Chcem vidieť"),
        _ => ("vlastny", "Zoznam bez názvu"),
    };
    obj(vec![
        ("id", z.id.as_str().into()),
        ("druh", druh.into()),
        ("nazov", z.meno.as_deref().unwrap_or(predvolene).into()),
        ("pocet", cislo(z.pocet)),
        ("vlastny", z.vlastny.into()),
        ("smie_upravit", z.smie_upravit.into()),
        ("majitel", volitelny(z.majitel.as_deref())),
        ("zdielany", z.zdielany().into()),
    ])
}

/// Obrázok titulu: plagát, alebo na šírku záber či pozadie. Diel plagát nemá, preto je vždy na šírku.
pub fn obrazok(k: &Karta, id: &str, siroky: bool) -> Option<ZiadostObrazka> {
    let siroky = siroky || k.polozky.get(id).is_some_and(|p| p.druh == DruhPolozky::Diel);
    let adresa = match (k.titul(id), k.polozky.get(id)) {
        (Some(t), _) => {
            if siroky {
                t.pozadie.clone()
            } else {
                t.plagat.clone()
            }
        }
        (None, Some(p)) => {
            let o = &p.obrazky;
            if siroky { o.zaber.clone().or(o.pozadie.clone()) } else { o.plagat.clone() }
        }
        (None, None) => None,
    };
    Some(ZiadostObrazka { adresa: adresa?, tvar: if siroky { Tvar::Siroky } else { Tvar::Plagat } })
}
