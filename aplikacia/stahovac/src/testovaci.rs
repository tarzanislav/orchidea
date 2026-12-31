//! **Testovací režim** (vlastník 29. 12. 2026, spolu s Večernicou): v Nastaveniach sa všetko skutočné odpojí a program
//! ukazuje len vymyslené stanice a filmy. Spúšťa sa stále rovnako, bez parametra a bez druhého okna.
//!
//! **Prečo sa skutočných údajov nedotkne:**
//! - má vlastný priečinok [`PRIECINOK`], vlastné označenie zariadenia a vlastnú pozvánku v Správcovi poverení,
//! - jeho účet má server [`SERVER`]. Taký sa na internete založiť nedá (RFC 2606, `.invalid`) a [`crate::siet`] naň
//!   odpovedá sama, bez spojenia,
//! - príkazy stránky, ktoré by siahli von, sú zakázané: platí zoznam povolených ([`smie`]).
//!
//! **Spoločné s Večernicou**, aby sa oba programy dali porovnať pohľadom (Pošta projektov, vecernica-k3
//! a orchidea-j7): stanice, filmy a rozvrh. Názvy staníc sú z verejného katalógu, v kóde nie sú.

use crate::ucet::Ucet;
use orchidea_media::json::Json;
use orchidea_siet::http::Url;
use orchidea_tvprogram::cas::Pasmo;
use std::path::Path;

pub const PRIECINOK: &str = "test";
/// Súbor v priečinku programu: kým existuje, režim je zapnutý.
const ZNAK: &str = "testovaci-rezim";
const HOSTITEL: &str = "testovaci-rezim.invalid";
pub const SERVER: &str = "http://testovaci-rezim.invalid";
/// Záznam v synchronizácii, podľa ktorého sa testovacia domácnosť nikdy nespojí so skutočnou. Verzia nerozhoduje.
pub const FORMAT: &str = "testovaci-rezim";

const STANICE: [&str; 6] = ["sk.jednotka", "sk.dvojka", "sk.joj", "sk.ta3", "cz.ct1", "cz.ct2"];
const FILMY: [(&str, u32); 12] = [
    ("Zlatá lipa", 1999),
    ("Strážca majáka", 1987),
    ("Modrá záhrada", 2005),
    ("Tichý prístav", 2001),
    ("Kalná voda", 2008),
    ("Lipový med", 2012),
    ("Papierová loď", 1994),
    ("Sneh na moste", 1978),
    ("Siedmy výťah", 2016),
    ("Hodinár z Dolnej", 1965),
    ("Vlak do Nikam", 2021),
    ("Dva dáždniky", 1983),
];
const USEKOV: i64 = 12;
const USEK_MIN: i64 = 120;
/// Televízny deň sa začína o 5:00.
const ZACIATOK_MIN: i64 = 300;

/// Príkazy stránky, ktoré v testovacom režime smú ísť motoru. Čo tu nie je, siaha na skutočný účet, disk alebo server.
const PRIKAZY: [&str; 34] = [
    "stav",
    "stanice",
    "program",
    "program_hladaj",
    "zhliadnut",
    "na_zhliadnutie",
    "historia",
    "loga",
    "prave_bezi",
    "vod_kategorie",
    "vod_zoznam",
    "vod_detail",
    "vod_pozadie",
    "vod_oznac",
    "plagaty",
    "odporucania",
    "stranky",
    "stahovanie",
    "stiahnute",
    "oblubena",
    "moj_program",
    "vymena",
    "nastavenia",
    "kn_stav",
    "ly_kniznica",
    "ly_albumy",
    "ly_interpreti",
    "ly_skladby",
    "ly_hladaj",
    "ly_oblubene",
    "ly_zoznamy",
    "ly_rad",
    "ly_hra",
    "ly_zvuk",
];
const NASTAVENIA: [&str; 10] = [
    "jazyky",
    "len_moje_zvuk",
    "len_moje_titulky",
    "zvukovy_opis",
    "odporucania",
    "stlmit_pozrete",
    "dalsi_sam",
    "titulky_kedy",
    "titulky_velkost",
    "hdr_obrazovka",
];

pub fn smie(prikaz: &str, nastavenie: &str) -> Result<(), String> {
    if PRIKAZY.contains(&prikaz) || prikaz == "nastav" && NASTAVENIA.contains(&nastavenie) {
        return Ok(());
    }
    Err("V testovacom režime to nejde. Vypneš ho v Nastaveniach.".into())
}

pub fn je_zapnuty(priecinok: &Path) -> bool {
    priecinok.join(ZNAK).exists()
}

pub fn zapni(priecinok: &Path, ano: bool) -> std::io::Result<()> {
    let c = priecinok.join(ZNAK);
    match ano {
        true => std::fs::create_dir_all(priecinok).and_then(|()| std::fs::write(c, "1\n")),
        false if c.exists() => std::fs::remove_file(c),
        false => Ok(()),
    }
}

pub fn ucet() -> Option<Ucet> {
    Ucet::novy(SERVER, "test", "test").ok()
}

/// Ktorý film dáva stanica `s` v televíznom dni `d` (dni od roku 1970) v úseku `k`.
fn film(s: usize, d: i64, k: i64) -> usize {
    (k + 2 * s as i64 + d).rem_euclid(FILMY.len() as i64) as usize
}

pub fn je_test(url: &Url) -> bool {
    url.hostitel == HOSTITEL
}

fn obj(v: Vec<(&str, Json)>) -> Json {
    Json::Objekt(v.into_iter().map(|(k, h)| (k.into(), h)).collect())
}

/// Odpoveď vymyslenej služby (tvar Xtream) na adresu `cesta`; `None` = to nemá. `nazov` povie názov stanice podľa
/// trvalého označenia.
pub fn odpoved(cesta: &str, teraz: i64, nazov: &mut dyn FnMut(&str) -> Option<String>) -> Option<String> {
    let otazka = cesta.strip_prefix("/player_api.php?")?;
    let pole = |k: &str| otazka.split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == k).map(|p| p.1);
    let cislo = |k: &str, najviac: usize| {
        pole(k)?.parse::<usize>().ok().filter(|n| (1..=najviac).contains(n)).map(|n| n - 1)
    };
    let kategoria =
        |t: &str| Json::Pole(vec![obj(vec![("category_id", "1".into()), ("category_name", t.into())])]);
    let titul = |t: usize| {
        let (nazov, rok) = FILMY[t];
        obj(vec![
            ("stream_id", (t as u64 + 1).into()),
            ("name", nazov.into()),
            ("year", rok.to_string().into()),
            ("category_id", "1".into()),
            ("container_extension", "mkv".into()),
        ])
    };
    let j = match pole("action") {
        None => obj(vec![
            ("user_info", obj(vec![("auth", 1u64.into()), ("status", "Active".into())])),
            ("server_info", obj(vec![("timezone", "UTC".into()), ("timestamp_now", teraz.into())])),
        ]),
        Some("get_live_categories") => kategoria("Testovacie stanice"),
        Some("get_vod_categories") => kategoria("Testovacie filmy"),
        Some("get_live_streams") => {
            let stanica = |(i, id): (usize, &&str)| {
                obj(vec![
                    ("num", (i as u64 + 1).into()),
                    ("stream_id", (i as u64 + 1).into()),
                    ("name", nazov(id).unwrap_or_else(|| (*id).into()).into()),
                    ("category_id", "1".into()),
                ])
            };
            Json::Pole(STANICE.iter().enumerate().map(stanica).collect())
        }
        Some("get_simple_data_table" | "get_short_epg") => {
            obj(vec![("epg_listings", Json::Pole(program(cislo("stream_id", STANICE.len())?, teraz)))])
        }
        Some("get_vod_streams") => Json::Pole((0..FILMY.len()).map(titul).collect()),
        Some("get_vod_info") => {
            let info = obj(vec![("duration_secs", ((USEK_MIN * 60) as u64).into())]);
            obj(vec![("info", info), ("movie_data", titul(cislo("vod_id", FILMY.len())?))])
        }
        _ => Json::Pole(Vec::new()),
    };
    Some(j.zapis())
}

/// Program stanice od včera do šiestich dní dopredu. Úseky sa začínajú podľa hodín: v noci zmeny času má jeden
/// hodinu alebo tri.
fn program(stanica: usize, teraz: i64) -> Vec<Json> {
    let p = Pasmo::StredoEuropske;
    let dnes = (p.miestny(teraz) - ZACIATOK_MIN * 60).div_euclid(86_400);
    let usek = |d: i64, k: i64| p.utc(d * 86_400 + (ZACIATOK_MIN + k * USEK_MIN) * 60);
    let mut v = Vec::new();
    for d in dnes - 1..=dnes + 6 {
        for k in 0..USEKOV {
            let (nazov, rok) = FILMY[film(stanica, d, k)];
            v.push(obj(vec![
                ("title", nazov.into()),
                (
                    "description",
                    format!("Film, Slovensko, {rok}. Vymyslený údaj testovacieho režimu.").into(),
                ),
                ("start_timestamp", usek(d, k).to_string().into()),
                ("stop_timestamp", usek(d, k + 1).to_string().into()),
            ]));
        }
    }
    v
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Čísla z dohody s Večernicou.
    #[test]
    fn rozvrh_ako_vo_vecernici() {
        assert_eq!(orchidea_pomocky::datum::dni_z_datumu(2026, 12, 29), 20_816);
        assert_eq!(FILMY[film(0, 20_816, 8)].0, "Kalná voda", "29. 12. 2026 o 21:00 na prvej stanici");
        for (d, k) in (20_800..20_812).flat_map(|d| (0..USEKOV).map(move |k| (d, k))) {
            let v: std::collections::BTreeSet<_> = (0..STANICE.len()).map(|s| film(s, d, k)).collect();
            assert_eq!(v.len(), STANICE.len(), "naraz nikdy nebeží ten istý film dva razy");
        }
    }

    /// Kontrolné hodnoty Večernice (jej `testovaci-rezim.json`, vzory 2, doplnok 6): čas a filmy na staniciach.
    #[test]
    fn vzory_vecernice() {
        let bezi = |s: usize, t: i64| {
            let cas = |x: &Json, k: &str| x.kluc(k).unwrap().text().unwrap().parse::<i64>().unwrap();
            let v = program(s, t);
            let x = v
                .iter()
                .find(|x| (cas(x, "start_timestamp")..cas(x, "stop_timestamp")).contains(&t))
                .unwrap();
            (x.kluc("title").unwrap().text().unwrap(), cas(x, "start_timestamp"), cas(x, "stop_timestamp"))
        };
        for (t, filmy) in [
            (
                1_798_588_800,
                [
                    "Papierová loď",
                    "Siedmy výťah",
                    "Vlak do Nikam",
                    "Zlatá lipa",
                    "Modrá záhrada",
                    "Kalná voda",
                ],
            ),
            (
                1_798_775_940,
                [
                    "Hodinár z Dolnej",
                    "Dva dáždniky",
                    "Strážca majáka",
                    "Tichý prístav",
                    "Lipový med",
                    "Sneh na moste",
                ],
            ),
        ] {
            for (s, film) in filmy.iter().enumerate() {
                assert_eq!(bezi(s, t).0, *film, "{t} na stanici {s}");
            }
        }
        assert_eq!(bezi(0, 1_806_193_800), ("Vlak do Nikam".into(), 1_806_192_000, 1_806_195_600));
        assert_eq!(bezi(0, 1_824_937_200), ("Dva dáždniky".into(), 1_824_937_200, 1_824_948_000));
    }

    #[test]
    fn useky_podla_hodin() {
        let casy = |t: i64| -> Vec<(i64, i64)> {
            let cas = |x: &Json, k: &str| x.kluc(k).unwrap().text().unwrap().parse().unwrap();
            program(0, t).iter().map(|x| (cas(x, "start_timestamp"), cas(x, "stop_timestamp"))).collect()
        };
        // 29. 12. 2026 o 21:30: beží úsek od 21:00
        let t = 20_816 * 86_400 + 20 * 3600 + 1800;
        let v = casy(t);
        assert_eq!(v.len(), 96);
        assert!(v.contains(&(t - 1800, t + 5400)));
        assert!(v.windows(2).all(|x| x[0].1 == x[1].0), "bez medzier");
        // o 1:30 ešte beží predošlý televízny deň
        assert_eq!(casy(t + 4 * 3600)[0], v[0]);
        // letný čas sa začína 28. 3. 2027 a končí 31. 10. 2027
        for (d, h) in [
            (orchidea_pomocky::datum::dni_z_datumu(2027, 3, 27), 1),
            (orchidea_pomocky::datum::dni_z_datumu(2027, 10, 30), 3),
        ] {
            let v = casy(d * 86_400 + 12 * 3600);
            let iny: Vec<i64> = v.iter().map(|x| (x.1 - x.0) / 3600).filter(|n| *n != 2).collect();
            assert_eq!(iny, [h]);
        }
    }

    #[test]
    fn len_povolene() {
        for p in [
            "prihlas",
            "relacia",
            "uloha",
            "vod_stiahni",
            "kinovna_sparuj",
            "kn_pripoj",
            "vyber_priecinok",
            "stranky_program",
            "",
        ] {
            assert!(smie(p, "").is_err(), "{p}");
        }
        assert!(smie("nastav", "priecinok").is_err() && smie("nastav", "histra").is_err());
        assert!(smie("nastav", "dalsi_sam").is_ok() && smie("vymena", "").is_ok());
    }
}
