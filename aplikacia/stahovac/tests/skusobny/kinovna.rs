//! **Vymyslená Kinovna** na 127.0.0.1: knižnica ľubovoľnej veľkosti, podrobnosti, série, prehľad, zoznamy diváka,
//! obrázky, plán prehrávania a miesto vo filme. Každú požiadavku spočíta podľa druhu.

use super::{Odpoved, Poziadavka, Server, vysielanie};
use lyra_stiahnutie::{DruhMkv, PopisStopy, VolbyMkv, ZapisovacMkv};
use orchidea_media::json::{self, Json};
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

pub const TOKEN: &str = "pristupovy-token";
pub const OBNOVA: &str = "obnovovaci-token";
/// Podpis adries; do rozhrania sa nesmie dostať.
pub const PODPIS: &str = "tajny-podpis";
/// Diely jednej série; sérií je [`SERII`].
pub const DIELOV: usize = 8;
pub const SERII: usize = 3;
/// Dĺžka každého titulu podľa servera.
pub const DLZKA_MS: u64 = 7_200_000;

const A: [&str; 16] = [
    "Tichý",
    "Posledný",
    "Modrý",
    "Stratený",
    "Papierový",
    "Zimný",
    "Druhý",
    "Sklenený",
    "Nočný",
    "Kamenný",
    "Zabudnutý",
    "Dlhý",
    "Starý",
    "Medený",
    "Biely",
    "Čierny",
];
const B: [&str; 17] = [
    "maják",
    "vlak",
    "dážď",
    "most",
    "hodinár",
    "prameň",
    "pasažier",
    "klobúk",
    "maratón",
    "dom",
    "ostrov",
    "dvor",
    "kohút",
    "lampár",
    "mlyn",
    "autobus",
    "sad",
];

#[derive(Debug, Clone, Default)]
pub struct Udaj {
    pub pozrete: bool,
    pub miesto_ms: u64,
    pub oblubene: bool,
    pub chcem: bool,
}

#[derive(Default)]
pub struct Svet {
    pub filmov: usize,
    pub serialov: usize,
    pub udaje: BTreeMap<String, Udaj>,
    /// vlastné zoznamy: číslo, meno, tituly
    pub zoznamy: Vec<(String, String, Vec<String>)>,
    /// hlásenia miesta v poradí: titul, udalosť, miesto
    pub priebeh: Vec<(String, String, u64)>,
    /// tituly rozpozerané alebo na rade v prehľade
    pub prehlad: Vec<String>,
    /// stav, ktorým server všetko okrem prihlásenia odmieta
    pub odmieta: Option<u16>,
    /// podpis, ktorý prúdy ešte prijmú; po zmene stará adresa neplatí
    pub podpis_prudu: u32,
    /// od tohto bajtu súboru adresa prestane platiť (koniec súboru s registrom dá server vždy)
    pub vyprsi_od: Option<usize>,
    /// čo posiela adresa filmu; bez neho plán povie HLS
    pub subor: Option<&'static [u8]>,
    pub planov: Vec<Json>,
    pub najviac_obrazkov: usize,
    /// na odhlásenie zariadenia odpovie chybou
    pub neodhlasi: bool,
    /// čo posiela namiesto obrázka; bez toho hlavička plagátu 320 × 480
    pub obrazok: Option<Vec<u8>>,
}

/// Hlavička PNG bez údajov; program obrázok nedekóduje, len číta rozmer.
pub fn png(sirka: u32, vyska: u32) -> Vec<u8> {
    let rozmer = [sirka.to_be_bytes(), vyska.to_be_bytes()].concat();
    [&b"\x89PNG\r\n\x1a\n\0\0\0\x0DIHDR"[..], &rozmer, &[8, 2, 0, 0, 0]].concat()
}

pub struct Kinovna {
    pub server: Server,
    svet: Arc<Mutex<Svet>>,
}

/// Druh požiadavky pre človeka, ktorý číta počty.
pub fn druh(p: &Poziadavka) -> &'static str {
    let useky: Vec<&str> = p.cesta.trim_start_matches("/api/v1/").split('/').collect();
    match (p.metoda.as_str(), useky.as_slice()) {
        ("GET", ["items"]) => "strana zoznamu",
        ("GET", ["items", _]) => "podrobnosti titulu",
        ("GET", ["items", _, "children"]) => "série a diely",
        ("GET", ["images", ..]) => "obrázok",
        ("GET", ["home"]) => "prehľad",
        ("GET", ["setup"]) => "nastavenie servera",
        (_, ["auth", ..]) => "prihlásenie",
        ("POST", ["playback", "plan"]) => "plán prehrávania",
        ("PUT", ["playback", "progress"]) => "miesto vo filme",
        (_, ["stream" | "hls", ..]) => "film",
        ("GET", ["subtitles", ..]) => "titulky",
        (_, ["me" | "lists", ..]) => "zoznamy diváka",
        ("PUT" | "POST" | "DELETE", ["items", _, _]) => "označenie",
        x => panic!("nečakaná požiadavka {x:?}"),
    }
}

pub fn nazov(i: usize) -> String {
    format!("{} {} {}", A[i % 16], B[(i / 16) % 17], i / 272)
}

impl Svet {
    fn user_data(&self, id: &str) -> String {
        let u = self.udaje.get(id).cloned().unwrap_or_default();
        let podiel = u.miesto_ms as f64 / DLZKA_MS as f64;
        let mut t = format!(
            r#"{{"watched":{},"favorite":{},"watchlist":{},"position_ms":{},"progress":{podiel},"watch_count":{}"#,
            u.pozrete,
            u.oblubene,
            u.chcem,
            u.miesto_ms,
            u8::from(u.pozrete)
        );
        if !id.contains("-e") && id.starts_with('s') {
            let predpona = format!("{id}-");
            let diel = |x: &&String| x.starts_with(&predpona) && x.contains("-e");
            let pozrete = self.udaje.iter().filter(|(k, u)| diel(k) && u.pozrete).count();
            let celkom = if id.contains("-r") { DIELOV } else { DIELOV * SERII };
            let zacate = self.udaje.keys().any(|k| diel(&k));
            t += &format!(r#","unwatched_count":{},"started":{zacate}"#, celkom - pozrete);
        }
        t + "}"
    }

    /// Súhrn: `f12` film, `s3` seriál, `s3-r2` séria, `s3-r2-e5` diel.
    pub fn suhrn(&self, id: &str) -> String {
        let casti: Vec<&str> = id.split('-').collect();
        let i: usize = casti[0][1..].parse().unwrap();
        let cislo = |n: usize| casti[n][1..].parse::<usize>().unwrap();
        let obr = |k: &str| format!("/api/v1/images/{k}-{id}?uid=u1&exp=4102444800&sig={PODPIS}");
        let spolocne = format!(r#""id":"{id}","available":true,"user_data":{}"#, self.user_data(id));
        match casti.len() {
            1 => format!(
                r#"{{{spolocne},"kind":"{}","title":"{}","original_title":"Original {i}","year":{},"rating":{:.1},"badges":[{}],"locked":{},"images":{{"poster":"{}","backdrop":"{}"}}}}"#,
                if id.starts_with('f') { "movie" } else { "series" },
                nazov(i),
                1950 + i % 77,
                (i % 70) as f64 / 10.0 + 2.0,
                if i.is_multiple_of(3) { r#""4K","HDR""# } else { r#""1080p""# },
                i % 401 == 400,
                obr("p"),
                obr("b"),
            ),
            2 => format!(
                r#"{{{spolocne},"kind":"season","title":"Séria {0}","season_number":{0},"series_id":"{1}","series_title":"{2}"}}"#,
                cislo(1),
                casti[0],
                nazov(i)
            ),
            _ => format!(
                r#"{{{spolocne},"kind":"episode","title":"Diel {1}","season_number":{0},"episode_number":{1},"series_id":"{2}","series_title":"{3}","overview":"Vymyslený dej.","images":{{"still":"{4}"}}}}"#,
                cislo(1),
                cislo(2),
                casti[0],
                nazov(i),
                obr("z"),
            ),
        }
    }

    fn strana(&self, p: &Poziadavka) -> String {
        let limit: usize = p.otazka["limit"].parse().unwrap();
        let od: usize = p.otazka.get("cursor").map_or(0, |c| c.parse().unwrap());
        assert_eq!((p.otazka["sort"].as_str(), p.otazka["order"].as_str()), ("added", "desc"));
        let filmy = (0..self.filmov).map(|i| format!("f{i}"));
        let serialy = (0..self.serialov).map(|i| format!("s{i}"));
        let v: Vec<String> = match p.otazka.get("kind").map(String::as_str) {
            Some("movie") => filmy.collect(),
            Some("series") => serialy.collect(),
            None => filmy.take(25).chain(serialy.take(25)).collect(),
            x => panic!("nečakaný druh {x:?}"),
        };
        let polozky: Vec<String> = v.iter().skip(od).take(limit).map(|id| self.suhrn(id)).collect();
        let dalsi = (od + limit < v.len()).then(|| format!(r#""{}""#, od + limit));
        format!(
            r#"{{"items":[{}],"next_cursor":{}}}"#,
            polozky.join(","),
            dalsi.unwrap_or_else(|| "null".into())
        )
    }

    fn podrobnosti(&self, id: &str) -> String {
        let s = self.suhrn(id);
        format!(
            r#"{},"overview":"Vymyslený dej.","genres":["Dráma","Krimi"],"runtime_minutes":120,"age_rating":"12",
               "cast":[{{"name":"Adam Skúšobný","character":"Strážca"}}],"crew":[{{"name":"Jana Vymyslená","job":"Director"}}],
               "preferred_version_id":"v1","versions":[{{"id":"v1","label":"4K","container":"mkv","size":9000000000,"duration_ms":{DLZKA_MS},"status":"ok","hdr_formats":["hdr10","dv"],"streams":[
                 {{"index":0,"kind":"video","codec":"hevc","width":3840,"height":2160,"bit_depth":10}},
                 {{"index":1,"kind":"audio","codec":"ac3","channels":6,"language":"eng","is_default":true}},
                 {{"index":2,"kind":"audio","codec":"ac3","channels":6,"language":"slk"}},
                 {{"index":3,"kind":"subtitle","codec":"subrip","language":"slk"}}],
               "external_tracks":[{{"id":"t1","kind":"subtitle","codec":"subrip","language":"ces"}}]}}]}}"#,
            &s[..s.len() - 1]
        )
    }

    fn zoznam(&self, id: &str) -> (String, Vec<String>) {
        let oznacene = |f: fn(&Udaj) -> bool| -> Vec<String> {
            self.udaje.iter().filter(|x| f(x.1)).map(|x| x.0.clone()).collect()
        };
        let (druh, meno, tituly) = match id {
            "o" => ("favorites", String::new(), oznacene(|u| u.oblubene)),
            "w" => ("watchlist", String::new(), oznacene(|u| u.chcem)),
            id => {
                let z = self.zoznamy.iter().find(|z| z.0 == id).unwrap();
                ("custom", z.1.clone(), z.2.clone())
            }
        };
        let t = format!(
            r#"{{"id":"{id}","kind":"{druh}","name":"{meno}","own":true,"can_edit":true,"item_count":{},"updated_at":"2026-12-30T20:00:00Z"}}"#,
            tituly.len()
        );
        (t, tituly)
    }

    fn oznac(&mut self, id: &str, f: impl Fn(&mut Udaj)) {
        let ids: Vec<String> = match id.split('-').count() {
            1 if id.starts_with('s') => {
                (0..SERII * DIELOV).map(|n| format!("{id}-r{}-e{}", n / DIELOV + 1, n % DIELOV + 1)).collect()
            }
            2 => (1..=DIELOV).map(|n| format!("{id}-e{n}")).collect(),
            _ => vec![id.into()],
        };
        ids.into_iter().for_each(|id| f(self.udaje.entry(id).or_default()));
    }

    fn plan(&mut self, p: &Poziadavka) -> Odpoved {
        let j = json::rozober(&p.telo).unwrap();
        let id = j.kluc("media_item_id").and_then(Json::text).unwrap();
        let chce = j.kluc("audio_stream").and_then(Json::cele);
        let od = j.kluc("start_ms").and_then(Json::cele);
        self.planov.push(j);
        let miesto = self.udaje.get(&id).map_or(0, |u| u.miesto_ms);
        let casti: Vec<usize> = id.split('-').skip(1).map(|c| c[1..].parse().unwrap()).collect();
        let dalsi = match casti.as_slice() {
            [r, e] if *e < DIELOV => format!(r#""s{}-r{r}-e{}""#, &id[1..id.find('-').unwrap()], e + 1),
            [r, _] if *r < SERII => format!(r#""s{}-r{}-e1""#, &id[1..id.find('-').unwrap()], r + 1),
            _ => "null".into(),
        };
        let cesta = match self.subor {
            Some(_) => format!(
                r#""method":"direct","url":"/api/v1/stream/{id}?sig={PODPIS}-{}","container":"mkv""#,
                self.podpis_prudu
            ),
            None => format!(
                r#""method":"remux","url":"/api/v1/hls/r{0}/hlavny.m3u8?sig={PODPIS}-{0}","container":"ts","session_id":"r{0}","stream_offset_ms":{1}"#,
                self.planov.len(),
                od.unwrap_or(miesto)
            ),
        };
        let zvuk = chce.unwrap_or(1);
        Odpoved::json(&format!(
            r#"{{{cesta},"duration_ms":{DLZKA_MS},"resume_ms":{miesto},
                "audio":{{"mode":"copy","output_codec":"aac","channels":2,"source_stream":{zvuk},"language":"{}"}},
                "audio_options":[{{"stream":1,"codec":"aac","channels":2,"language":"eng","playable":"direct"}},
                                 {{"stream":2,"codec":"aac","channels":2,"language":"slk","playable":"direct"}}],
                "subtitles":[{{"id":"t1","format":"webvtt","delivery":"external","url":"/api/v1/subtitles/t1.vtt?sig={PODPIS}","language":"ces"}}],
                "segments":[{{"kind":"intro","start_ms":30000,"end_ms":90000}},{{"kind":"credits","start_ms":7000000}}],
                "next_item_id":{dalsi}}}"#,
            if zvuk == 2 { "slk" } else { "eng" }
        ))
    }

    fn priebeh(&mut self, p: &Poziadavka) -> Odpoved {
        let j = json::rozober(&p.telo).unwrap();
        let text = |k: &str| j.kluc(k).and_then(Json::text).unwrap();
        let (id, kde) = (text("media_item_id"), j.kluc("position_ms").and_then(Json::cele).unwrap());
        let udalost = text("event");
        let u = self.udaje.entry(id.clone()).or_default();
        u.miesto_ms = kde;
        if kde * 10 >= DLZKA_MS * 9 {
            (u.pozrete, u.miesto_ms) = (true, 0);
        }
        self.priebeh.push((id.clone(), udalost, kde));
        Odpoved::json(&self.user_data(&id))
    }

    fn odpoved(&mut self, p: &Poziadavka) -> Odpoved {
        let bez_tela = |stav| Odpoved { stav, ..Odpoved::default() };
        let c = p.cesta.strip_prefix("/api/v1/").unwrap_or_else(|| panic!("cesta {}", p.cesta));
        let useky: Vec<&str> = c.split('/').collect();
        let sig = p.otazka.get("sig").map(String::as_str);
        let platny = format!("{PODPIS}-{}", self.podpis_prudu);
        match useky.as_slice() {
            ["stream", _] if sig != Some(&platny) => return bez_tela(403),
            ["stream", _] => {
                let d = self.subor.unwrap();
                let Some(h) = self.vyprsi_od else { return super::po_castiach(p, d) };
                let od = super::zaciatok_rozsahu(p);
                if od < h {
                    // kratší úsek, než si program vypýtal: ďalej sa spýta znova
                    return super::usek(d, od, h - 1);
                }
                if d.len() - od <= 1 << 20 {
                    return super::po_castiach(p, d);
                }
                self.vyprsi_od = None;
                self.podpis_prudu += 1;
                return bez_tela(403);
            }
            ["hls", _] if p.metoda == "DELETE" => return bez_tela(204),
            ["hls", r, "hlavny.m3u8"] => {
                let telo = vysielanie::hlavny(&format!("/api/v1/hls/{r}"));
                return Odpoved { telo, ..bez_tela(200) };
            }
            ["hls", ..] => {
                let telo = vysielanie::hls(c, None).map(|t| match String::from_utf8(t) {
                    Ok(t) if t.starts_with("#EXTM3U") => {
                        {
                            // server ešte prekladá: zoznam rastie a koniec nemá
                            let t = t.replace("\n/hls/", "\n/api/v1/hls/x/");
                            t.replacen('\n', "\n#EXT-X-PLAYLIST-TYPE:EVENT\n", 1).into_bytes()
                        }
                    }
                    Ok(t) => t.into_bytes(),
                    Err(e) => e.into_bytes(),
                });
                return Odpoved {
                    stav: if telo.is_some() { 200 } else { 404 },
                    telo: telo.unwrap_or_default(),
                    ..Odpoved::default()
                };
            }
            ["subtitles", _] => {
                return Odpoved { telo: b"WEBVTT\n\n00:01.000 --> 00:03.000\nPrv\xC3\xA1 veta\n\n00:50.000 --> 00:52.000\nDruh\xC3\xA1 veta\n".to_vec(), ..bez_tela(200) };
            }
            ["setup"] => return Odpoved::json(r#"{"image_widths":[160,320,480,1280]}"#),
            ["auth", "refresh"] => {
                return Odpoved::json(&format!(
                    r#"{{"access_token":"{TOKEN}","refresh_token":"{OBNOVA}","expires_in":36000}}"#
                ));
            }
            ["auth", "logout"] => return bez_tela(if self.neodhlasi { 502 } else { 204 }),
            _ => {}
        }
        assert_eq!(p.autorizacia.as_deref(), Some(format!("Bearer {TOKEN}").as_str()), "{c}");
        if let Some(stav) = self.odmieta {
            return bez_tela(stav).s("Retry-After", "5");
        }
        match (p.metoda.as_str(), useky.as_slice()) {
            ("GET", ["images", _]) => {
                assert!(sig.is_none() && p.otazka.contains_key("w"), "zmenšený obrázok s tokenom");
                Odpoved { telo: self.obrazok.clone().unwrap_or_else(|| png(320, 480)), ..bez_tela(200) }
                    .s("Content-Type", "image/png")
            }
            ("GET", ["items"]) => Odpoved::json(&self.strana(p)),
            ("GET", ["items", id]) => Odpoved::json(&self.podrobnosti(id)),
            ("GET", ["items", id, "children"]) => {
                let n = if id.contains("-r") { ("e", DIELOV) } else { ("r", SERII) };
                let v: Vec<String> = (1..=n.1).map(|x| self.suhrn(&format!("{id}-{}{x}", n.0))).collect();
                Odpoved::json(&format!("[{}]", v.join(",")))
            }
            ("GET", ["home"]) => {
                let v: Vec<String> =
                    self.prehlad.iter().map(|id| format!(r#""{id}":{}"#, self.suhrn(id))).collect();
                let ids: Vec<String> = self.prehlad.iter().map(|id| format!(r#""{id}""#)).collect();
                let telo = format!(
                    r#"{{"version":"1","blocks":[{{"id":"b1","type":"row","item_ids":[{}]}}],"items":{{{}}}}}"#,
                    ids.join(","),
                    v.join(",")
                );
                let etag =
                    format!("\"{:x}\"", telo.bytes().fold(7u64, |a, b| a.wrapping_mul(31) + u64::from(b)));
                if p.etag.as_deref() == Some(etag.as_str()) {
                    return bez_tela(304).s("ETag", &etag);
                }
                Odpoved::json(&telo).s("ETag", &etag)
            }
            ("GET", ["me", "lists"]) => {
                let ids = ["o", "w"].into_iter().chain(self.zoznamy.iter().map(|z| z.0.as_str()));
                Odpoved::json(&format!("[{}]", ids.map(|id| self.zoznam(id).0).collect::<Vec<_>>().join(",")))
            }
            ("POST", ["me", "lists"]) => {
                let meno = json::rozober(&p.telo).unwrap().kluc("name").and_then(Json::text).unwrap();
                let id = format!("z{}", self.zoznamy.len() + 1);
                self.zoznamy.push((id.clone(), meno, Vec::new()));
                Odpoved { stav: 201, ..Odpoved::json(&self.zoznam(&id).0) }
            }
            ("GET", ["lists", id]) => {
                let (t, tituly) = self.zoznam(id);
                let v: Vec<String> = tituly.iter().map(|id| self.suhrn(id)).collect();
                Odpoved::json(&format!(r#"{{"list":{t},"items":[{}]}}"#, v.join(",")))
            }
            ("DELETE", ["lists", id]) => {
                self.zoznamy.retain(|z| z.0 != *id);
                bez_tela(204)
            }
            (m, ["lists", id, "items", titul]) => {
                let z = self.zoznamy.iter_mut().find(|z| z.0 == *id).unwrap();
                z.2.retain(|t| t != titul);
                if m == "PUT" {
                    z.2.push(titul.to_string());
                }
                bez_tela(204)
            }
            (m, ["items", id, co]) => {
                let ano = m != "DELETE";
                match *co {
                    "favorite" => self.udaje.entry(id.to_string()).or_default().oblubene = ano,
                    "watchlist" => self.udaje.entry(id.to_string()).or_default().chcem = ano,
                    "watched" => self.oznac(id, |u| (u.pozrete, u.miesto_ms) = (ano, 0)),
                    x => panic!("{x}"),
                }
                bez_tela(204)
            }
            ("POST", ["playback", "plan"]) => self.plan(p),
            ("PUT", ["playback", "progress"]) => self.priebeh(p),
            x => panic!("nečakaná požiadavka {x:?}"),
        }
    }
}

impl Kinovna {
    pub fn spusti(filmov: usize, serialov: usize) -> Kinovna {
        let svet = Arc::new(Mutex::new(Svet { filmov, serialov, ..Svet::default() }));
        let (s, naraz) = (svet.clone(), AtomicUsize::new(0));
        let server = Server::viac_spojeni(move |p, _| {
            let obrazok = p.cesta.contains("/images/");
            if obrazok {
                let teraz = naraz.fetch_add(1, Ordering::SeqCst) + 1;
                let mut s = s.lock().unwrap();
                s.najviac_obrazkov = s.najviac_obrazkov.max(teraz);
                drop(s);
                std::thread::sleep(Duration::from_millis(3));
            }
            let o = s.lock().unwrap().odpoved(p);
            if obrazok {
                naraz.fetch_sub(1, Ordering::SeqCst);
            }
            o
        });
        Kinovna { server, svet }
    }

    pub fn svet(&self) -> MutexGuard<'_, Svet> {
        self.svet.lock().unwrap()
    }

    /// Koľko požiadaviek ktorého druhu prišlo od požiadavky `od`.
    pub fn pocty(&self, od: usize) -> BTreeMap<&'static str, usize> {
        let mut v = BTreeMap::new();
        for p in self.server.poziadavky().iter().skip(od) {
            *v.entry(druh(p)).or_default() += 1;
        }
        v
    }

    pub fn celkom(&self) -> usize {
        self.server.zaznam.lock().unwrap().len()
    }
}

/// Tajné údaje v pamäti skúšky.
static TAJNE: Mutex<Vec<(PathBuf, String, String)>> = Mutex::new(Vec::new());

pub fn ulozisko() -> orchidea_stahovac::tajne::UloziskoTajnych {
    fn zmaz(p: &Path, m: &str) {
        TAJNE.lock().unwrap().retain(|x| (x.0.as_path(), x.1.as_str()) != (p, m));
    }
    orchidea_stahovac::tajne::UloziskoTajnych {
        uloz: |p, m, h| {
            zmaz(p, m);
            TAJNE.lock().unwrap().push((p.into(), m.into(), h.into()));
            Ok(())
        },
        nacitaj: |p, m| TAJNE.lock().unwrap().iter().find(|x| x.0 == p && x.1 == m).map(|x| x.2.clone()),
        zmaz: |p, m| {
            zmaz(p, m);
            Ok(())
        },
    }
}

pub fn tokeny() -> lyra_s3::Tokeny {
    let t = format!(r#"{{"access_token":"{TOKEN}","refresh_token":"{OBNOVA}","expires_in":36000}}"#);
    lyra_s3::typy::tokeny_z_json(&json::rozober(t.as_bytes()).unwrap()).unwrap()
}

/// Program spárovaný s týmto serverom: adresa a tokeny, ako ich ukladá.
pub fn sparuj(priecinok: &Path, adresa: &str) {
    let u = ulozisko();
    (u.uloz)(priecinok, "adresa-kinovna", adresa).unwrap();
    (u.uloz)(priecinok, "token-kinovna", &lyra_s3::typy::tokeny_json(&tokeny()).zapis()).unwrap();
}

/// Minúta vymysleného filmu s anglickým a slovenským zvukom; bajty zvuku sú podľa jazyka.
pub fn film() -> &'static [u8] {
    static MKV: OnceLock<Vec<u8>> = OnceLock::new();
    MKV.get_or_init(|| {
        let mut v = PopisStopy::novy(DruhMkv::Video, "V_MPEG4/ISO/AVC");
        v.privatne = vec![1, 0x64, 0, 0x28, 0xFF, 0xE1, 0, 4, 0x67, 0x64, 0, 0x28, 1, 0, 3, 0x68, 0xEE, 0x3C];
        (v.sirka, v.vyska, v.predvolene_trvanie_ns) = (Some(320), Some(240), Some(40_000_000));
        let zvuk = |jazyk: &str| {
            let mut z = PopisStopy::novy(DruhMkv::Zvuk, "A_AAC");
            (z.privatne, z.jazyk) = (vec![0x11, 0x90], Some(jazyk.into()));
            (z.frekvencia, z.kanalov) = (Some(48_000.0), Some(2));
            z
        };
        let stopy = vec![v, zvuk("eng"), zvuk("slo")];
        let mut z = ZapisovacMkv::novy(Cursor::new(Vec::new()), VolbyMkv::default(), stopy).unwrap();
        for i in 0..60 * 25 {
            let kluc = i % 50 == 0;
            let mut b = vec![(i % 251) as u8; 16_000];
            b[..5].copy_from_slice(&[0, 0, 0x3E, 0x7C, if kluc { 0x65 } else { 0x41 }]);
            z.zapis_blok(0, i * 40, None, kluc, &b).unwrap();
            z.zapis_blok(1, i * 40, None, true, &[0xE1; 100]).unwrap();
            z.zapis_blok(2, i * 40, None, true, &[0x51; 100]).unwrap();
        }
        z.dokonci().unwrap().into_inner()
    })
}

pub fn spocitaj(v: &BTreeMap<&'static str, usize>) -> String {
    let v: Vec<String> = v.iter().map(|(k, n)| format!("{k} {n}")).collect();
    v.join(", ")
}
