//! **Prevody údajov** pre obrazovky IPTV z balíka `orchidea-tv` (H469): katalóg Xtream → stanice, kategórie
//! a tituly VOD, detail, archív stanice; rad sťahovaní → obrazovka Sťahovanie; nastavenia → riadky; obľúbené
//! (súbor `oblubene.txt` – len čísla zo služby, žiadne adresy).

use crate::cas;
use crate::katalog::{InfoSerialu, StanicaKatalogu};
use crate::nastavenia::Nastavenia;
use crate::pracovnik::{DetailTitulu, TitulVod};
use crate::rad::{StavUlohy, Uloha};
use lyra_iptv::{KategoriaXtream, Relacia};
use orchidea_tv::iptv::{
    AkciaStahovania, DenArchivu, DielVod, DruhVod, KategoriaVod, PolozkaStahovania, PolozkaVod,
    RelaciaArchivu, RelaciaZoznamu, SkupinaZoznamu, StanicaZoznamu, StavRelacieArchivu, StavStahovania,
    UdajeArchivu, UdajeDetailuVod, UdajeStahovania, UdajeStanic, UdajeVod, VolbaNastaveni,
};
use std::collections::HashMap;
use std::path::Path;

/// Meno súboru obľúbených.
pub const SUBOR_OBLUBENYCH: &str = "oblubene.txt";

/// Obľúbené stanice (stream_id) a tituly (druh, id) v poradí pridania.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Oblubene {
    pub stanice: Vec<u64>,
    pub tituly: Vec<(DruhVod, u64)>,
}

impl Oblubene {
    pub fn nacitaj(priecinok: &Path) -> Oblubene {
        let mut o = Oblubene::default();
        let Ok(t) = std::fs::read_to_string(priecinok.join(SUBOR_OBLUBENYCH)) else { return o };
        for r in t.lines() {
            let mut c = r.split_whitespace();
            match (c.next(), c.next().and_then(|x| x.parse::<u64>().ok())) {
                (Some("stanica"), Some(id)) => o.stanice.push(id),
                (Some("film"), Some(id)) => o.tituly.push((DruhVod::Filmy, id)),
                (Some("serial"), Some(id)) => o.tituly.push((DruhVod::Serialy, id)),
                _ => {}
            }
        }
        o
    }

    pub fn uloz(&self, priecinok: &Path) -> std::io::Result<()> {
        let mut t = String::from("# ORCHIDEA: obľúbené (čísla zo služby)\n");
        for id in &self.stanice {
            t.push_str(&format!("stanica {id}\n"));
        }
        for (d, id) in &self.tituly {
            let m = if *d == DruhVod::Filmy { "film" } else { "serial" };
            t.push_str(&format!("{m} {id}\n"));
        }
        std::fs::create_dir_all(priecinok)?;
        std::fs::write(priecinok.join(SUBOR_OBLUBENYCH), t)
    }

    /// Pridá (`true`) alebo odoberie.
    pub fn stanica(&mut self, id: u64, ano: bool) {
        self.stanice.retain(|&x| x != id);
        if ano {
            self.stanice.push(id);
        }
    }

    pub fn titul(&mut self, d: DruhVod, id: u64, ano: bool) {
        self.tituly.retain(|&x| x != (d, id));
        if ano {
            self.tituly.push((d, id));
        }
    }

    pub fn ids(&self, d: DruhVod) -> Vec<u64> {
        self.tituly.iter().filter(|x| x.0 == d).map(|x| x.1).collect()
    }
}

/// Relácia programu pre zoznam staníc.
pub fn relacia_zoznamu(r: &Relacia) -> RelaciaZoznamu {
    RelaciaZoznamu { nazov: r.nazov.clone(), od: r.zaciatok, koniec: r.koniec }
}

/// Údaje Živej TV zo staníc a kategórií katalógu. Stanice sú v poradí služby (číslo `num`, inak poradie);
/// skupina = meno prvej kategórie stanice.
pub fn udaje_stanic(
    zdroj: &str,
    kategorie: &[KategoriaXtream],
    stanice: &[StanicaKatalogu],
    oblubene: &Oblubene,
) -> UdajeStanic {
    let mena: HashMap<&str, &str> = kategorie.iter().map(|k| (k.id.as_str(), k.meno.as_str())).collect();
    let mut skupiny: Vec<SkupinaZoznamu> = Vec::new();
    let mut zoznam = Vec::with_capacity(stanice.len());
    for (i, s) in stanice.iter().enumerate() {
        let skupina = s.kategorie.first().and_then(|k| mena.get(k.as_str())).map(|m| m.to_string());
        if let Some(m) = &skupina {
            match skupiny.iter_mut().find(|x| &x.meno == m) {
                Some(x) => x.pocet += 1,
                None => skupiny.push(SkupinaZoznamu { meno: m.clone(), pocet: 1 }),
            }
        }
        zoznam.push(StanicaZoznamu {
            cislo: s.cislo.unwrap_or(i as u32 + 1),
            meno: s.meno.clone(),
            skupina,
            logo: s.logo.is_some(),
            archiv: s.archiv_dni > 0,
        });
    }
    // skupiny v poradí kategórií služby
    skupiny.sort_by_key(|g| kategorie.iter().position(|k| k.meno == g.meno).unwrap_or(usize::MAX));
    let oblubene_i =
        oblubene.stanice.iter().filter_map(|id| stanice.iter().position(|s| s.id == *id)).collect();
    UdajeStanic {
        zdroj: zdroj.to_string(),
        skupiny,
        stanice: zoznam,
        oblubene: oblubene_i,
        posledna: None,
        vod: true,
        menu_rozbalene: true,
        historia: Vec::new(),
        oblubene_vod: oblubene.tituly.clone(),
    }
}

/// Kategórie VOD.
pub fn udaje_vod(zdroj: &str, filmy: &[KategoriaXtream], serialy: &[KategoriaXtream]) -> UdajeVod {
    let k = |v: &[KategoriaXtream]| {
        v.iter().map(|k| KategoriaVod { id: k.id.clone(), meno: k.meno.clone() }).collect::<Vec<_>>()
    };
    UdajeVod { zdroj: zdroj.to_string(), kategorie_filmov: k(filmy), kategorie_serialov: k(serialy) }
}

/// Položka mriežky VOD.
pub fn polozka_vod(t: &TitulVod) -> PolozkaVod {
    PolozkaVod { id: t.id(), meno: t.meno().to_string(), rok: t.rok(), plagat: t.plagat().is_some() }
}

fn rok_z_datumu(d: Option<&str>) -> Option<u32> {
    d.and_then(|d| d.get(..4)).and_then(|r| r.parse().ok()).filter(|&r| r > 1800)
}

/// Údaje detailu filmu alebo seriálu; `True` pri plagáte = detail si ho vypýta.
pub fn udaje_detailu(d: &DetailTitulu) -> UdajeDetailuVod {
    match d {
        DetailTitulu::Film(f) => UdajeDetailuVod {
            nazov: f.film.meno.clone(),
            rok: f.film.rok.or_else(|| rok_z_datumu(f.datum.as_deref())),
            trvanie_min: f.trvanie_s.map(|s| s.div_ceil(60)),
            zaner: f.zaner.clone(),
            hodnotenie: f.hodnotenie.map(|h| h as f32).filter(|h| *h > 0.0 && *h <= 10.0),
            popis: f.popis.clone(),
            reziser: f.reziser.clone(),
            herci: f.herci.clone(),
            plagat: f.plagat.is_some(),
            sezony: Vec::new(),
            diely: Vec::new(),
        },
        DetailTitulu::Serial(s) => {
            let InfoSerialu { popis, zaner, herci, reziser, datum, hodnotenie, obal, .. } = &s.info;
            UdajeDetailuVod {
                nazov: s.serial.clone(),
                rok: rok_z_datumu(datum.as_deref()),
                trvanie_min: None,
                zaner: zaner.clone(),
                hodnotenie: hodnotenie.map(|h| h as f32).filter(|h| *h > 0.0 && *h <= 10.0),
                popis: popis.clone(),
                reziser: reziser.clone(),
                herci: herci.clone(),
                plagat: obal.is_some(),
                sezony: s.serie(),
                diely: s
                    .diely
                    .iter()
                    .map(|d| DielVod {
                        id: d.id.clone(),
                        sezona: d.sezona,
                        cislo: d.cislo,
                        meno: d.meno.clone(),
                        trvanie_min: d.trvanie_s.map(|x| x.div_ceil(60)),
                    })
                    .collect(),
            }
        }
    }
}

/// Adresa plagátu detailu.
pub fn plagat_detailu(d: &DetailTitulu) -> Option<&str> {
    match d {
        DetailTitulu::Film(f) => f.plagat.as_deref(),
        DetailTitulu::Serial(s) => s.info.obal.as_deref(),
    }
}

/// Archív stanice: dni od dnes po najstarší deň archívu, relácie dňa so stavom (`v_rade` – kľúč archívu je
/// v rade sťahovaní).
pub fn udaje_archivu(
    s: &StanicaKatalogu,
    program: Option<&[Relacia]>,
    teraz: i64,
    pasmo_min: i32,
    v_rade: &dyn Fn(&str) -> bool,
) -> UdajeArchivu {
    let dnes = cas::den_miestne(teraz, pasmo_min);
    let najstarsi = cas::den_miestne(teraz - i64::from(s.archiv_dni) * 86_400, pasmo_min);
    let hranica = teraz - i64::from(s.archiv_dni) * 86_400;
    let dni = (najstarsi..=dnes)
        .rev()
        .map(|den| DenArchivu {
            den,
            relacie: program
                .map(|p| crate::rozhranie::relacie_dna(p, den, pasmo_min))
                .unwrap_or_default()
                .into_iter()
                .map(|r| {
                    let stav = if r.zaciatok > teraz {
                        StavRelacieArchivu::Buduca
                    } else if r.koniec.is_none_or(|k| k > teraz) {
                        StavRelacieArchivu::Bezi
                    } else if r.zaciatok < hranica {
                        StavRelacieArchivu::MimoArchivu
                    } else if v_rade(&format!("archiv:{}:{}", s.id, r.zaciatok)) {
                        StavRelacieArchivu::VRade
                    } else {
                        StavRelacieArchivu::Dostupna
                    };
                    RelaciaArchivu { nazov: r.nazov.clone(), od: r.zaciatok, koniec: r.koniec, stav }
                })
                .collect(),
        })
        .collect();
    UdajeArchivu {
        stanica: s.meno.clone(),
        archiv_dni: s.archiv_dni,
        dni,
        dnes,
        posun_s: pasmo_min * 60,
        nacitava: program.is_none(),
    }
}

/// Riadok položky radu pre obrazovku Sťahovanie.
pub fn polozka_stahovania(u: &Uloha) -> PolozkaStahovania {
    let subor = u.subor();
    let (stav, riadok, podiel, akcie) = match &u.stav {
        StavUlohy::Caka => (
            StavStahovania::Caka,
            format!("Čaká v rade · {}", subor.display()),
            None,
            vec![AkciaStahovania::Pozastavit, AkciaStahovania::Zrusit],
        ),
        StavUlohy::Bezi => {
            let p = u.pokrok;
            let riadok = if p.bajtov == 0 && p.segment == 0 {
                "Pripájam sa k serveru …".to_string()
            } else {
                crate::rozhranie::riadok_pokroku(&lyra_stiahnutie::Udalost::Pokrok {
                    bajtov: p.bajtov,
                    celkom: p.celkom,
                    segment: p.segment,
                    segmentov: p.segmentov,
                    rychlost_bps: p.rychlost_bps,
                })
                .unwrap_or_default()
                .trim()
                .to_string()
            };
            (
                StavStahovania::Bezi,
                riadok,
                Some(p.podiel().unwrap_or(0.0)),
                vec![AkciaStahovania::Pozastavit, AkciaStahovania::Zrusit],
            )
        }
        StavUlohy::Pozastavena => (
            StavStahovania::Pozastavene,
            format!("Pozastavené – Pokračovať nadviaže, kde prestalo · {}", subor.display()),
            None,
            vec![AkciaStahovania::Pokracovat, AkciaStahovania::Zrusit],
        ),
        StavUlohy::Hotova => {
            let mut t = subor.display().to_string();
            if let Some(h) = &u.hotovy {
                if h.trvanie_s > 0 {
                    t.push_str(&format!(" · {}", cas::dlzka(h.trvanie_s)));
                }
                if !h.zvuk.is_empty() {
                    t.push_str(&format!(" · zvuk: {}", h.zvuk.join(", ")));
                }
                if !h.titulky.is_empty() {
                    t.push_str(&format!(" · titulky: {}", h.titulky.join(", ")));
                }
                if h.preskocenych > 0 {
                    t.push_str(&format!(" · preskočené stopy: {}", h.preskocenych));
                }
            }
            (
                StavStahovania::Hotove,
                t,
                None,
                vec![AkciaStahovania::OtvoritPriecinok, AkciaStahovania::Odobrat],
            )
        }
        StavUlohy::Chyba(e) => (
            StavStahovania::Chyba,
            e.clone(),
            None,
            vec![AkciaStahovania::Pokracovat, AkciaStahovania::Odobrat],
        ),
    };
    // H476: ktorým účtom na sťahovanie (len meno od vlastníka)
    let riadok = match (&u.ucet, &u.stav) {
        (Some(m), StavUlohy::Bezi | StavUlohy::Pozastavena | StavUlohy::Hotova) => format!("{m} · {riadok}"),
        _ => riadok,
    };
    PolozkaStahovania { nazov: u.nazov.clone(), stav, riadok, podiel, akcie }
}

/// Voľby nastavení v poradí riadkov obrazovky (poradie podľa vlastníka: priečinok, účet IPTV, služba
/// sledovania, TMDB, TV program; potom archív, jazyky a obnova zoznamov).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Volba {
    /// vzhľad okna PC (OK prepne na ďalší)
    Vzhlad,
    Priecinok,
    Ucet,
    /// ďalšie spôsoby prihlásenia do IPTV (M3U …) – pripravené, „čoskoro“
    InePrihlasenie,
    SluzbaAdresa,
    SluzbaToken,
    TmdbToken,
    /// nastavenia TV programu – miesto pre `NastaveniaTvProgramu` (H472, zapojí sa neskôr)
    TvProgram,
    Predstih,
    Presah,
    Jazyky,
    /// H473: automatické kapitoly zapnuté / vypnuté (OK prepne) a každých N minút
    Kapitoly,
    KapitolyMin,
    /// H480: názvoslovie súborov č. 2 (bodky) / č. 1 (OK prepne)
    Nazvoslovie,
    /// H476: účty na sťahovanie (zoznam) a meno účtu (zadanie – nie je riadok nastavení)
    UctyStahovania,
    MenoUctu,
    /// H476b: priečinok výberov z Večernice
    NaStiahnutie,
    Obnovit,
}

/// Poradie volieb.
pub const VOLBY: [Volba; 17] = [
    Volba::Priecinok,
    Volba::Ucet,
    Volba::InePrihlasenie,
    Volba::SluzbaAdresa,
    Volba::SluzbaToken,
    Volba::TmdbToken,
    Volba::TvProgram,
    Volba::Predstih,
    Volba::Presah,
    Volba::Jazyky,
    Volba::Kapitoly,
    Volba::KapitolyMin,
    Volba::Nazvoslovie,
    Volba::UctyStahovania,
    Volba::NaStiahnutie,
    Volba::Obnovit,
    Volba::Vzhlad,
];

/// Čo nastavenia ukazujú okrem [`Nastavenia`] (tokeny len ako „uložený“).
#[derive(Debug, Clone, Default)]
pub struct StavNastaveni {
    /// menovka účtu IPTV (server bez mena a hesla)
    pub zdroj: String,
    pub token_sluzby: bool,
    /// výsledok posledného overenia tokenu služby sledovania
    pub sluzba_overena: Option<Result<(), String>>,
    pub token_tmdb: bool,
    /// H476: súhrn účtov na sťahovanie (len mená od vlastníka)
    pub ucty: String,
}

/// Riadky nastavení.
pub fn riadky_nastaveni(n: &Nastavenia, s: &StavNastaveni) -> Vec<VolbaNastaveni> {
    let v = |nazov: &str, hodnota: String| VolbaNastaveni { nazov: nazov.into(), hodnota };
    let token = |ano: bool| crate::tajne::skryte(ano.then_some(""));
    VOLBY
        .iter()
        .map(|o| match o {
            Volba::Priecinok => v("Priečinok sťahovania", n.priecinok.display().to_string()),
            Volba::Vzhlad => {
                let x = crate::nastavenia::VZHLADY;
                v("Vzhľad okna", x[n.vzhlad % x.len()].1.into())
            }
            Volba::Ucet => v("Účet IPTV – Xtream Codes", s.zdroj.clone()),
            Volba::InePrihlasenie => v("Ďalšie spôsoby prihlásenia", "zoznam M3U a ďalšie – čoskoro".into()),
            Volba::SluzbaAdresa => {
                v("Histra – adresa služby", n.sluzba_sledovania.clone().unwrap_or_else(|| "nezadaná".into()))
            }
            Volba::SluzbaToken => {
                let mut t = token(s.token_sluzby);
                match &s.sluzba_overena {
                    Some(Ok(())) => t.push_str(" · overený"),
                    Some(Err(e)) => t.push_str(&format!(" · {e}")),
                    None => {}
                }
                v("Histra – API kľúč (token)", t)
            }
            Volba::TmdbToken => v("TMDB – API kľúč alebo token", token(s.token_tmdb)),
            Volba::TvProgram => v("TV program", "zobrazenie, režim, farby, plagáty, … (OK – zmeniť)".into()),
            Volba::Predstih => v("Archív – začať skôr o", format!("{} min", n.predstih_min)),
            Volba::Presah => v("Archív – nahrávať dlhšie o", format!("{} min", n.presah_min)),
            Volba::Jazyky => v("Sťahovanie – preferované jazyky dabingu", n.jazyky.join(", ")),
            Volba::Kapitoly => v(
                "Sťahovanie – automatické kapitoly",
                if n.kapitoly { "zapnuté (diely seriálov bez kapitol)" } else { "vypnuté" }.into(),
            ),
            Volba::KapitolyMin => v("Sťahovanie – kapitola každých", format!("{} min", n.kapitoly_min)),
            Volba::Nazvoslovie => v(
                "Názvoslovie súborov (priečinky ostávajú „Názov (rok)“)",
                match n.nazvoslovie {
                    lyra_stiahnutie::Nazvoslovie::Bodky => "č. 2 – Nazov.Rok.1080p.H264.DD5.1.CZ.EN.mkv",
                    lyra_stiahnutie::Nazvoslovie::Klasicke => "č. 1 – Názov (rok) - CZ EN FHD H264 BIG.mkv",
                }
                .into(),
            ),
            Volba::UctyStahovania => v("Sťahovanie – účty na sťahovanie", s.ucty.clone()),
            Volba::MenoUctu => v("Názov účtu", String::new()),
            Volba::NaStiahnutie => v("Priečinok výberov z Večernice", n.na_stiahnutie.display().to_string()),
            Volba::Obnovit => v("Obnoviť zoznamy zo servera", "stanice, filmy, seriály, program".into()),
        })
        .collect()
}

/// **Návrh k stiahnutiu:** vybraný titul alebo relácia pred sťahovaním (bez adries – plán sa zostaví až pri
/// sťahovaní z aktuálneho účtu).
#[derive(Debug, Clone, PartialEq)]
pub struct PolozkaNavrhu {
    pub nazov: String,
    pub zaznam: crate::rozpracovane::Rozpracovane,
    /// výber stôp (H471: `lyra-stiahnutie` – sonda stôp; všetky predvolene označené); `None` = všetky stopy
    pub stopy: Option<Vec<VyberStopy>>,
}

/// Stopa vo výbere (H473: zo sondy stôp – `id` je kľúč výberu `VyberStop`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VyberStopy {
    pub id: u64,
    pub popis: String,
    pub jazyk: Option<String>,
    pub oznacena: bool,
}

impl PolozkaNavrhu {
    /// Výber stôp pre prebalenie: odznačené stopy sa vynechajú (stopa, ktorá v sonde nebola, sa zapíše).
    pub fn vyber(&self) -> lyra_stiahnutie::VyberStop {
        match &self.stopy {
            Some(v) if v.iter().any(|s| !s.oznacena) => {
                lyra_stiahnutie::VyberStop::Okrem(v.iter().filter(|s| !s.oznacena).map(|s| s.id).collect())
            }
            _ => lyra_stiahnutie::VyberStop::Vsetky,
        }
    }
}

/// **H473:** označená relácia z TV programu, ktorá sa ešte nedá stiahnuť (beží alebo ešte nebola) – v návrhu
/// riadok s akciou Odobrať; po odvysielaní ju riadenie samo presunie medzi položky návrhu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CakajucaRelacia {
    pub nazov: String,
    pub kedy: String,
}

/// Riadky záložky Na stiahnutie: prvý Stiahnuť všetko, potom položky a čakajúce relácie z TV programu.
pub fn riadky_navrhu(navrh: &[PolozkaNavrhu], cakajuce: &[CakajucaRelacia]) -> Vec<PolozkaStahovania> {
    if navrh.is_empty() && cakajuce.is_empty() {
        return Vec::new();
    }
    let mut v = vec![PolozkaStahovania {
        nazov: format!("Stiahnuť všetko ({})", navrh.len()),
        stav: StavStahovania::Navrh,
        riadok: "Všetky položky pôjdu do sťahovania – sťahujú sa po jednom.".into(),
        podiel: None,
        akcie: vec![AkciaStahovania::StiahnutVsetko],
    }];
    for p in navrh {
        let stopy = match &p.stopy {
            Some(s) => format!("stopy: {} z {}", s.iter().filter(|x| x.oznacena).count(), s.len()),
            None => "všetky zvukové stopy a titulky".into(),
        };
        v.push(PolozkaStahovania {
            nazov: p.nazov.clone(),
            stav: StavStahovania::Navrh,
            riadok: format!("{stopy} · do {} · OK – stopy a titulky", p.zaznam.priecinok.display()),
            podiel: None,
            akcie: vec![AkciaStahovania::Stopy, AkciaStahovania::Stiahnut, AkciaStahovania::Odobrat],
        });
    }
    for c in cakajuce {
        v.push(PolozkaStahovania {
            nazov: c.nazov.clone(),
            stav: StavStahovania::Navrh,
            riadok: format!("označené v TV programe · {} · stiahne sa po odvysielaní", c.kedy),
            podiel: None,
            akcie: vec![AkciaStahovania::Odobrat],
        });
    }
    v
}

/// Údaje obrazovky Sťahovanie: návrh, rad a nastavenia.
pub fn udaje_stahovania(
    navrh: &[PolozkaNavrhu],
    cakajuce: &[CakajucaRelacia],
    ulohy: &[Uloha],
    n: &Nastavenia,
    s: &StavNastaveni,
) -> UdajeStahovania {
    UdajeStahovania {
        navrh: riadky_navrhu(navrh, cakajuce),
        polozky: ulohy.iter().map(polozka_stahovania).collect(),
        nastavenia: riadky_nastaveni(n, s),
    }
}

/// Menovka účtu na obrazovku: server bez schémy (adresa servera nie je tajná, meno ani heslo v nej nie sú).
pub fn menovka(server: &str) -> String {
    let s = server.trim_end_matches('/');
    s.split_once("://").map_or(s, |x| x.1).to_string()
}

/// Názov úlohy filmu.
pub fn nazov_filmu(meno: &str, rok: Option<u32>) -> String {
    match rok {
        Some(r) => format!("{meno} ({r})"),
        None => meno.to_string(),
    }
}

/// Názov úlohy dielu: `Seriál · S01E02 Meno`.
pub fn nazov_dielu(serial: &str, sezona: u32, cislo: Option<u32>, meno: &str) -> String {
    format!("{serial} · S{sezona:02}E{:02} {meno}", cislo.unwrap_or(0))
}

/// Názov úlohy archívu: `Stanica · 25. 12. 20:00 Relácia`.
pub fn nazov_archivu(stanica: &str, r: &Relacia, pasmo_min: i32) -> String {
    let (_, m, d) = orchidea_pomocky::datum::datum_z_dni(cas::den_miestne(r.zaciatok, pasmo_min));
    format!("{stanica} · {d}. {m}. {} {}", cas::hodiny(r.zaciatok, pasmo_min), r.nazov)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn stanice_a_oblubene() {
        let kat = vec![
            KategoriaXtream { id: "1".into(), meno: "Prvá".into(), rodic: None },
            KategoriaXtream { id: "2".into(), meno: "Druhá".into(), rodic: None },
        ];
        let st = |id, k: &str, dni| StanicaKatalogu {
            id,
            cislo: None,
            meno: format!("S{id}"),
            kategorie: vec![k.into()],
            logo: None,
            archiv_dni: dni,
            epg_id: None,
        };
        let o = Oblubene { stanice: vec![12], tituly: vec![(DruhVod::Filmy, 5)] };
        let u = udaje_stanic("zdroj", &kat, &[st(11, "2", 0), st(12, "1", 3), st(13, "2", 0)], &o);
        assert_eq!(
            u.skupiny.iter().map(|s| (s.meno.as_str(), s.pocet)).collect::<Vec<_>>(),
            [("Prvá", 1), ("Druhá", 2)]
        );
        assert_eq!(u.oblubene, [1]);
        assert!(u.stanice[1].archiv && !u.stanice[0].archiv);
        assert_eq!(u.stanice[2].cislo, 3);
        assert_eq!(menovka("http://server.example:8080/"), "server.example:8080");
        let d = std::env::temp_dir().join(format!("orchidea-iptv-obl-{}", std::process::id()));
        let mut o2 = o.clone();
        o2.titul(DruhVod::Serialy, 7, true);
        o2.stanica(12, false);
        o2.uloz(&d).unwrap();
        assert_eq!(Oblubene::nacitaj(&d), o2);
        assert_eq!(o2.ids(DruhVod::Serialy), [7]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
