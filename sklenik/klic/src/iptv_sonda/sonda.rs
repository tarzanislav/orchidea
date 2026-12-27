//! **H464 – postup sondy archívu IPTV** (nezávislý od karty a siete – skúšky s falošným serverom). Kroky:
//! účet (`player_api.php`), stanice (`get_live_streams`), EPG dvoch staníc (`get_simple_data_table`), relácia
//! s archívom spred ≈ 1 dňa, tri štandardné adresy archívu Xtream (prvých ≈ 256 KB, pri TS ešte raz o 5 min
//! neskôr – presnosť začiatku), vzorky vlastníka (`IPTV_VZORKY.TXT`, každá aj s posunutým `utc` a kratším
//! `duration` – dá sa orezávať na serveri?). Medzi prúdmi pauza (účet má 1 spojenie). Zrušenie (pozeranie) sa
//! overuje pred každou požiadavkou a počas čítania.
//!
//! **H475:** stanice A a B nie sú v kóde – sú to prvé dve rôzne stanice zo súboru vzoriek vlastníka (poradie
//! blokov). Bez mien v súbore je A stanica s najdlhším archívom. Do denníka ide len písmeno a `stream_id`.

use super::rozbor::{self, Obsah, RozborHls, VzorkaSuboru};
use lyra_iptv::xtream::adresy_archivu;
use orchidea_media::json::{self, Json};
use orchidea_media::xtream::PrihlasenieXtream;
use orchidea_siet::http::Url;
use std::collections::BTreeMap;

/// Koľko bajtov prúdu sa prečíta (potom sa spojenie zavrie).
pub const BAJTOV_PRUDU: usize = 256 << 10;
/// Najväčšia odpoveď API (JSON).
pub const BAJTOV_JSON: usize = 32 << 20;
/// Najväčší zoznam HLS.
const BAJTOV_ZOZNAMU: usize = 1 << 20;
/// Pauza medzi požiadavkami na prúd – server uvoľní jediné spojenie účtu.
pub const PAUZA_MS: u64 = 3000;
/// Posun druhej požiadavky štandardného archívu (presnosť začiatku).
const POSUN_S: i64 = 300;
/// Posun vzorky (`utc` + 30 min, `duration` − 60 min) – rezerva downloadera ±30 min.
const POSUN_VZORKY_S: i64 = 1800;
/// Najviac vzoriek.
pub const NAJVIAC_VZORIEK: usize = 3;
/// Najdlhší riadok (čierna skrinka skracuje nad 240 znakov).
const NAJDLHSI: usize = 230;

/// Odpoveď na jednu požiadavku GET (bez nasledovania presmerovania).
#[derive(Debug, Clone, Default)]
pub struct OdpovedSondy {
    pub stav: u16,
    pub presmerovanie: Option<String>,
    pub typ: Option<String>,
    pub telo: Vec<u8>,
}

/// Sieť sondy – v KLÍČI vlastné HTTP/TLS, v skúškach falošný server.
pub trait SietSondy {
    /// GET; telo najviac `najviac` bajtov (potom spojenie zavrieť). Chyba = krátke slovo (nikdy adresa).
    fn ziskaj(
        &mut self,
        adresa: &str,
        najviac: usize,
        zrusit: &dyn Fn() -> bool,
    ) -> Result<OdpovedSondy, String>;
    /// Pauza medzi prúdmi (skúšky nečakajú).
    fn pauza(&mut self, _ms: u64) {}
}

/// Ako sonda skončila.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Koniec {
    Hotovo,
    Prerusena,
}

/// Zrušené pozeraním alebo človekom.
struct Zrusene;

type Krok<T> = Result<T, Zrusene>;

/// Relácia EPG (len časy a archív).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Relacia {
    zaciatok: i64,
    koniec: i64,
    /// `start` v miestnom čase servera ako sekundy „UTC“ (na adresu archívu)
    miestny: Option<i64>,
    archiv: bool,
}

#[derive(Debug, Clone, Copy)]
struct Stanica {
    id: u64,
    dni: u64,
}

/// Výsledok jednej požiadavky s presmerovaniami.
struct Ziskane {
    o: OdpovedSondy,
    adresa: String,
    presmerovani: u8,
    kam: String,
    iny_hostitel: bool,
}

struct Beh<'a, S: SietSondy> {
    siet: &'a mut S,
    zrusit: &'a dyn Fn() -> bool,
    vypis: &'a mut dyn FnMut(String),
    poziadaviek: u32,
    chyb: u32,
    prud_bol: bool,
}

/// Bezpečné slovo do denníka: len `[a-z0-9_./+-]`, najviac `n` znakov, inak `-`.
pub fn slovo(t: &str, n: usize) -> String {
    let s: String = t
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '+' | '-'))
        .take(n)
        .collect();
    if s.is_empty() { "-".into() } else { s }
}

/// Druh cesty adresy (bez hostiteľa, mena a hesla): prvá časť cesty zo známych slov a prípona (`timeshift_ts`;
/// bez bodky – filter čiernej skrinky by slovo s príponou média skryl ako meno súboru).
pub fn druh_cesty(cesta: &str) -> String {
    let cesta = cesta.split(['?', '#']).next().unwrap_or("");
    let prva = cesta.trim_start_matches('/').split('/').next().unwrap_or("").to_ascii_lowercase();
    const ZNAME: [&str; 14] = [
        "timeshift",
        "streaming",
        "live",
        "play",
        "hls",
        "hlsr",
        "auth",
        "movie",
        "series",
        "archive",
        "catchup",
        "dvr",
        "timeshifts",
        "vod",
    ];
    let prva = if ZNAME.contains(&prva.as_str()) {
        prva
    } else if prva.is_empty() {
        "-".into()
    } else {
        "ine".into()
    };
    let posledna = cesta.rsplit('/').next().unwrap_or("");
    match posledna.rsplit_once('.').map(|(_, p)| p.to_ascii_lowercase()) {
        Some(p) if ["ts", "m3u8", "mp4", "mkv", "php", "m4s"].contains(&p.as_str()) => format!("{prva}_{p}"),
        _ => prva,
    }
}

fn ano(b: bool) -> &'static str {
    if b { "ano" } else { "nie" }
}

fn zoznam(v: &[String]) -> String {
    if v.is_empty() { "-".into() } else { v.join(",") }
}

impl<S: SietSondy> Beh<'_, S> {
    fn pis(&mut self, r: String) {
        if r.chars().count() <= NAJDLHSI {
            (self.vypis)(r);
            return;
        }
        // dlhý zoznam stôp – po častiach s tou istou predponou (prvé dve slová)
        let predpona: String = r.split(' ').take(2).collect::<Vec<_>>().join(" ");
        let mut riadok = String::new();
        for w in r.split(' ') {
            if !riadok.is_empty() && riadok.chars().count() + w.chars().count() + 1 > NAJDLHSI {
                (self.vypis)(std::mem::take(&mut riadok));
                riadok = format!("{predpona} pokracovanie");
            }
            if !riadok.is_empty() {
                riadok.push(' ');
            }
            riadok.push_str(w);
        }
        if !riadok.is_empty() {
            (self.vypis)(riadok);
        }
    }

    fn chyba(&mut self, krok: &str, druh: &str) {
        self.chyb += 1;
        self.pis(format!("IPTV_SONDA chyba krok={krok} druh={}", slovo(&druh.replace(' ', "_"), 24)));
    }

    /// GET s presmerovaniami (najviac 5). Vonkajší `Err` = zrušené, vnútorný = chyba siete (slovo).
    fn ziskaj(&mut self, adresa: &str, najviac: usize) -> Krok<Result<Ziskane, String>> {
        let mut a = adresa.to_string();
        let povodny = Url::rozober(adresa).ok().map(|u| (u.hostitel, u.port));
        let (mut presmerovani, mut kam, mut iny_hostitel) = (0u8, String::from("-"), false);
        loop {
            if (self.zrusit)() {
                return Err(Zrusene);
            }
            self.poziadaviek += 1;
            let o = match self.siet.ziskaj(&a, najviac, self.zrusit) {
                Ok(o) => o,
                Err(e) => return Ok(Err(e)),
            };
            if (self.zrusit)() {
                return Err(Zrusene);
            }
            let dalej =
                matches!(o.stav, 301 | 302 | 303 | 307 | 308).then_some(o.presmerovanie.as_deref()).flatten();
            match dalej {
                Some(l) if presmerovani < 5 => {
                    let Ok(novy) = Url::rozober(&a).and_then(|u| u.spoj(l)) else {
                        return Ok(Err("presmerovanie".into()));
                    };
                    presmerovani += 1;
                    kam = druh_cesty(&novy.cesta);
                    iny_hostitel |= povodny.as_ref() != Some(&(novy.hostitel.clone(), novy.port));
                    a = novy.to_string();
                }
                _ => return Ok(Ok(Ziskane { o, adresa: a, presmerovani, kam, iny_hostitel })),
            }
        }
    }

    /// Odpoveď API ako JSON; chyba sa zapíše.
    fn api(
        &mut self,
        p: &PrihlasenieXtream,
        krok: &str,
        akcia: Option<&str>,
        par: &[(&str, &str)],
    ) -> Krok<Option<Json>> {
        let z = match self.ziskaj(&p.adresa_api(akcia, par), BAJTOV_JSON)? {
            Ok(z) => z,
            Err(e) => {
                self.chyba(krok, &e);
                return Ok(None);
            }
        };
        if z.o.stav != 200 {
            self.chyba(krok, &format!("stav_{}", z.o.stav));
            return Ok(None);
        }
        match json::rozober(&z.o.telo) {
            Ok(j) => Ok(Some(j)),
            Err(_) => {
                self.chyba(krok, "json");
                Ok(None)
            }
        }
    }
}

/// Posun pásma servera (s) z `server_info` (`time_now` − `timestamp_now`), zaokrúhlený na 15 min.
fn posun_servera(s: &Json) -> Option<i64> {
    let miestny = s.kluc("time_now").and_then(Json::text).as_deref().and_then(rozbor::cas_z_textu)?;
    let utc = s.kluc("timestamp_now").and_then(Json::cele_so_znamienkom)?;
    Some(((miestny - utc) as f64 / 900.0).round() as i64 * 900)
}

/// Slová mena bez diakritiky a veľkosti písmen; číslo je samostatné slovo („X1“ = „X 1“).
fn slova_mena(t: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let mut predosly: Option<bool> = None;
    for c in lyra_iptv::bez_diakritiky(t).chars() {
        if !c.is_alphanumeric() {
            predosly = None;
            continue;
        }
        let cislica = c.is_ascii_digit();
        match v.last_mut() {
            Some(s) if predosly == Some(cislica) => s.push(c),
            _ => v.push(c.to_string()),
        }
        predosly = Some(cislica);
    }
    v
}

/// Meno stanice poskytovateľa `meno` zodpovedá hľadanému menu zo súboru vzoriek: všetky slová hľadaného mena idú
/// za sebou (bez diakritiky a veľkosti písmen, „X 1“ = „X1“); číslo sedí celé („AB 1“ nie je „AB 10“ ani „AB 2“).
pub fn je_stanica(meno: &str, hladane: &str) -> bool {
    let h = slova_mena(hladane);
    !h.is_empty() && slova_mena(meno).windows(h.len()).any(|w| w == h.as_slice())
}

/// Hľadané stanice A a B: prvé dve rôzne mená zo súboru vzoriek (poradie blokov).
pub fn hladane_stanice(vzorky: &[VzorkaSuboru]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for s in vzorky.iter().map(|x| &x.stanica) {
        if v.len() < 2 && !slova_mena(s).is_empty() && !v.iter().any(|x| slova_mena(x) == slova_mena(s)) {
            v.push(s.clone());
        }
    }
    v
}

/// Písmeno stanice vzorky (A, B) alebo `-`.
fn pismeno(hladane: &[String], stanica: &str) -> char {
    let s = slova_mena(stanica);
    hladane.iter().position(|h| !s.is_empty() && slova_mena(h) == s).map_or('-', |k| ['A', 'B'][k])
}

/// Spustí sondu. `prihlasenie` = zdroj Xtream (bez neho len vzorky), `vzorky` = vzorky zo súboru vlastníka
/// (aj mená staníc A a B), `teraz` = čas Unix. Riadky idú do `vypis` hneď (zrušená sonda nechá v denníku, čo
/// stihla).
pub fn spusti<S: SietSondy>(
    siet: &mut S,
    prihlasenie: Option<&PrihlasenieXtream>,
    vzorky: &[VzorkaSuboru],
    teraz: i64,
    zrusit: &dyn Fn() -> bool,
    vypis: &mut dyn FnMut(String),
) -> Koniec {
    let mut b = Beh { siet, zrusit, vypis, poziadaviek: 0, chyb: 0, prud_bol: false };
    b.pis(format!(
        "IPTV_SONDA zaciatok zdroj_xtream={} vzoriek={} (H464)",
        ano(prihlasenie.is_some()),
        vzorky.len().min(NAJVIAC_VZORIEK)
    ));
    let hladane = hladane_stanice(vzorky);
    let vysledok = (|| -> Krok<()> {
        let obsadeny = match prihlasenie {
            Some(p) => xtream(&mut b, p, &hladane, teraz)?,
            None => false,
        };
        if obsadeny {
            b.pis("IPTV_SONDA vzorky preskocene dovod=ucet_obsadeny".into());
        } else {
            for (i, v) in vzorky.iter().take(NAJVIAC_VZORIEK).enumerate() {
                vzorka(&mut b, i + 1, v, pismeno(&hladane, &v.stanica), teraz)?;
            }
        }
        Ok(())
    })();
    match vysledok {
        Ok(()) => {
            let r = format!("IPTV_SONDA hotovo poziadaviek={} chyb={} (H464)", b.poziadaviek, b.chyb);
            b.pis(r);
            Koniec::Hotovo
        }
        Err(Zrusene) => {
            let r = format!(
                "IPTV_SONDA prerusena dovod=pozeranie_alebo_clovek poziadaviek={} (H464)",
                b.poziadaviek
            );
            b.pis(r);
            Koniec::Prerusena
        }
    }
}

/// Kroky Xtream; `hladane` = mená staníc A a B zo súboru vzoriek (prázdne = A s najdlhším archívom). Vráti
/// `true`, keď je účet obsadený (prúdy sa neskúšajú).
fn xtream<S: SietSondy>(
    b: &mut Beh<'_, S>,
    p: &PrihlasenieXtream,
    hladane: &[String],
    teraz: i64,
) -> Krok<bool> {
    // 1. účet a server
    let mut posun = None;
    let mut obsadeny = false;
    if let Some(j) = b.api(p, "ucet", None, &[])? {
        let u = j.kluc("user_info");
        let s = j.kluc("server_info");
        posun = s.and_then(posun_servera);
        let cislo = |k: &str| u.and_then(|u| u.kluc(k)).and_then(Json::cele);
        let (najviac, aktivne) = (cislo("max_connections"), cislo("active_cons"));
        obsadeny = matches!((najviac, aktivne), (Some(n), Some(a)) if n > 0 && a >= n);
        let formaty: Vec<String> = u
            .and_then(|u| u.kluc("allowed_output_formats"))
            .map(|f| f.prvky().into_iter().filter_map(Json::text).take(5).map(|t| slovo(&t, 6)).collect())
            .unwrap_or_default();
        let r = format!(
            "IPTV_SONDA ucet prihlaseny={} stav={} spojeni_najviac={} spojeni_aktivne={} skusobny={} formaty={} \
             pasmo={} posun_min={}",
            ano(u.and_then(|u| u.kluc("auth")).and_then(Json::logicka).unwrap_or(false)),
            slovo(
                &u.and_then(|u| u.kluc("status")).and_then(Json::text).unwrap_or_default().to_lowercase(),
                12
            ),
            najviac.map_or("-".into(), |n| n.to_string()),
            aktivne.map_or("-".into(), |n| n.to_string()),
            ano(u.and_then(|u| u.kluc("is_trial")).and_then(Json::logicka).unwrap_or(false)),
            zoznam(&formaty),
            slovo(&s.and_then(|s| s.kluc("timezone")).and_then(Json::text).unwrap_or_default(), 40),
            posun.map_or("-".into(), |p| (p / 60).to_string()),
        );
        b.pis(r);
    }
    // 2. stanice
    let mut vybrane: [Option<Stanica>; 2] = [None, None];
    if let Some(j) = b.api(p, "stanice", Some("get_live_streams"), &[])? {
        let mut dni: BTreeMap<u64, usize> = BTreeMap::new();
        let (mut pocet, mut s_archivom) = (0usize, 0usize);
        let mut kandidatov = [0usize; 2];
        for s in j.prvky() {
            let Some(id) = s.kluc("stream_id").and_then(Json::cele) else { continue };
            pocet += 1;
            let archiv = s.kluc("tv_archive").and_then(Json::logicka).unwrap_or(false);
            let d = s.kluc("tv_archive_duration").and_then(Json::cele).unwrap_or(0);
            if archiv {
                s_archivom += 1;
                *dni.entry(d).or_default() += 1;
            }
            let meno = s.kluc("name").and_then(Json::text).unwrap_or_default();
            let st = Stanica { id, dni: if archiv { d } else { 0 } };
            for k in 0..2 {
                // bez mien zo súboru: A = stanica s najdlhším archívom
                let zodpoveda = match hladane.get(k) {
                    Some(h) => je_stanica(&meno, h),
                    None => k == 0 && hladane.is_empty() && archiv,
                };
                if zodpoveda {
                    kandidatov[k] += 1;
                    if vybrane[k].is_none_or(|x| st.dni > x.dni) {
                        vybrane[k] = Some(st);
                    }
                }
            }
        }
        let rozlozenie: Vec<String> = dni.iter().take(12).map(|(d, n)| format!("{d}:{n}")).collect();
        b.pis(format!(
            "IPTV_SONDA stanice pocet={pocet} s_archivom={s_archivom} dni={}",
            zoznam(&rozlozenie)
        ));
        let podla = if hladane.is_empty() { "archiv" } else { "meno" };
        for (k, c) in ['A', 'B'].into_iter().enumerate().take(hladane.len().max(1)) {
            let r = match vybrane[k] {
                Some(s) => format!(
                    "IPTV_SONDA vybrana st={c} stream_id={} archiv_dni={} kandidatov={} podla={podla}",
                    s.id, s.dni, kandidatov[k]
                ),
                None => format!("IPTV_SONDA vybrana st={c} nenajdena podla={podla}"),
            };
            b.pis(r);
        }
    }
    // 3. EPG
    let mut relacie: [Vec<Relacia>; 2] = [Vec::new(), Vec::new()];
    for (k, c) in ['A', 'B'].into_iter().enumerate() {
        let Some(s) = vybrane[k] else { continue };
        relacie[k] = epg(b, p, c, s.id, teraz, posun)?;
    }
    // 4. relácia s archívom spred ≈ 1 dňa a štandardné adresy archívu
    let vyber = (0..2).find_map(|k| Some((k, vybrane[k]?, vyber_relaciu(&relacie[k], teraz)?)));
    let Some((k, s, r)) = vyber else {
        b.pis("IPTV_SONDA relacia nenajdena (bez archívu v EPG)".into());
        return Ok(obsadeny);
    };
    b.pis(format!(
        "IPTV_SONDA relacia st={} dlzka_min={} pred_h={} archiv_epg={}",
        ['A', 'B'][k],
        (r.koniec - r.zaciatok) / 60,
        (teraz - r.zaciatok) / 3600,
        ano(r.archiv)
    ));
    if obsadeny {
        b.pis("IPTV_SONDA prud preskoceny dovod=ucet_obsadeny".into());
        return Ok(true);
    }
    archiv(b, p, s.id, &r, posun)?;
    Ok(false)
}

/// EPG stanice (`get_simple_data_table`, bez neho `get_short_epg`): počty, rozsah dní, pásmo časov.
fn epg<S: SietSondy>(
    b: &mut Beh<'_, S>,
    p: &PrihlasenieXtream,
    c: char,
    id: u64,
    teraz: i64,
    posun: Option<i64>,
) -> Krok<Vec<Relacia>> {
    let id_t = id.to_string();
    let mut j = b.api(p, "epg", Some("get_simple_data_table"), &[("stream_id", &id_t)])?;
    let mut akcia = "simple";
    if j.as_ref().is_none_or(|j| j.kluc("epg_listings").is_none_or(|z| z.prvky().is_empty())) {
        j = b.api(p, "epg_kratke", Some("get_short_epg"), &[("stream_id", &id_t), ("limit", "2000")])?;
        akcia = "short";
    }
    let Some(j) = j else { return Ok(Vec::new()) };
    let mut v = Vec::new();
    let mut posuny: BTreeMap<i64, usize> = BTreeMap::new();
    for r in j.kluc("epg_listings").map(Json::prvky).unwrap_or_default() {
        let cas = |k: &str| r.kluc(k).and_then(Json::cele_so_znamienkom);
        let txt = |k: &str| r.kluc(k).and_then(Json::text).as_deref().and_then(rozbor::cas_z_textu);
        let miestny = txt("start");
        let (Some(zac), Some(kon)) =
            (cas("start_timestamp").or(miestny), cas("stop_timestamp").or(txt("end")))
        else {
            continue;
        };
        if let Some(m) = miestny {
            *posuny.entry(((m - zac) as f64 / 900.0).round() as i64 * 15).or_default() += 1;
        }
        let archiv = r.kluc("has_archive").and_then(Json::logicka).unwrap_or(false);
        v.push(Relacia { zaciatok: zac, koniec: kon, miestny, archiv });
    }
    let posun_epg = posuny.iter().max_by_key(|(_, n)| **n).map(|(p, _)| *p);
    let casy = match (posun_epg, posun) {
        (None, _) => "nezname",
        (Some(0), _) => "utc",
        (Some(e), Some(s)) if e * 60 == s => "pasmo_servera",
        _ => "posun",
    };
    let najstarsi = v.iter().map(|r| r.zaciatok).min();
    let najnovsi = v.iter().map(|r| r.koniec).max();
    let dni = |s: Option<i64>| s.map_or("-".into(), |s| format!("{:.1}", s as f64 / 86_400.0));
    b.pis(format!(
        "IPTV_SONDA epg st={c} akcia={akcia} poloziek={} s_archivom={} dozadu_dni={} dopredu_dni={} casy={casy} \
         posun_min={} roznych_posunov={}",
        v.len(),
        v.iter().filter(|r| r.archiv).count(),
        dni(najstarsi.map(|n| teraz - n)),
        dni(najnovsi.map(|n| n - teraz)),
        posun_epg.map_or("-".into(), |p| p.to_string()),
        posuny.len()
    ));
    Ok(v)
}

/// Relácia na skúšku: s archívom, skončená aspoň pred hodinou, najviac 2 dni stará, aspoň 60 min (inak 30 min);
/// najbližšie k „včera v tento čas“.
fn vyber_relaciu(v: &[Relacia], teraz: i64) -> Option<Relacia> {
    let vhodna = |r: &&Relacia, dlzka: i64| {
        r.archiv
            && r.koniec <= teraz - 3600
            && r.zaciatok >= teraz - 2 * 86_400
            && r.koniec - r.zaciatok >= dlzka
    };
    let blizko = |r: &&Relacia| (r.zaciatok - (teraz - 86_400)).abs();
    v.iter()
        .filter(|r| vhodna(r, 3600))
        .min_by_key(blizko)
        .or_else(|| v.iter().filter(|r| vhodna(r, 1800)).min_by_key(blizko))
        .copied()
}

/// Skúška štandardných adries archívu pre reláciu.
fn archiv<S: SietSondy>(
    b: &mut Beh<'_, S>,
    p: &PrihlasenieXtream,
    id: u64,
    r: &Relacia,
    posun: Option<i64>,
) -> Krok<()> {
    // miestny čas servera: `start` z EPG, inak čas UTC + posun pásma servera
    let miestny = r.miestny.unwrap_or(r.zaciatok + posun.unwrap_or(0));
    let dlzka_min = (r.koniec - r.zaciatok + 59) / 60;
    let mut presnost_zmerana = false;
    for (forma, a) in adresy_archivu(p, id, &rozbor::text_archivu(miestny), dlzka_min) {
        let zac = skusaj(b, forma, a.odkaz(), 0, 0)?;
        if let (Some(z0), false) = (zac, presnost_zmerana) {
            presnost_zmerana = true;
            let neskor =
                adresy_archivu(p, id, &rozbor::text_archivu(miestny + POSUN_S), dlzka_min - POSUN_S / 60);
            let a2 = neskor
                .into_iter()
                .find(|(f, _)| *f == forma)
                .map(|(_, a)| a.odkaz().to_string())
                .unwrap_or_default();
            if let Some(z1) = skusaj(b, forma, &a2, POSUN_S, 0)? {
                presnost(b, forma, POSUN_S, z0, z1);
            }
        }
    }
    Ok(())
}

fn presnost<S: SietSondy>(b: &mut Beh<'_, S>, forma: &str, ziadane_s: i64, z0: i64, z1: i64) {
    let d = rozbor::rozdiel_pts_ns(z0, z1) as f64 / 1e9;
    b.pis(format!(
        "IPTV_SONDA presnost forma={forma} ziadane_s={ziadane_s} rozdiel_pts_s={d:.1} odchylka_s={:.1}",
        d - ziadane_s as f64
    ));
}

/// Jedna požiadavka na prúd a rozbor; vráti začiatok PTS (ns), ak prišiel TS. `hlbka` – segment HLS.
fn skusaj<S: SietSondy>(
    b: &mut Beh<'_, S>,
    forma: &str,
    adresa: &str,
    posun_s: i64,
    hlbka: u8,
) -> Krok<Option<i64>> {
    if b.prud_bol && hlbka == 0 {
        b.siet.pauza(PAUZA_MS);
    }
    b.prud_bol = true;
    let najviac = if hlbka == 1 { BAJTOV_ZOZNAMU } else { BAJTOV_PRUDU };
    let z = match b.ziskaj(adresa, najviac)? {
        Ok(z) => z,
        Err(e) => {
            b.chyba(&format!("prud_{forma}"), &e);
            return Ok(None);
        }
    };
    let obsah = rozbor::rozpoznaj(&z.o.telo);
    b.pis(format!(
        "IPTV_SONDA skuska forma={forma} posun_s={posun_s} stav={} presmerovani={} kam={} iny_hostitel={} typ={} \
         bajtov={} obsah={}",
        z.o.stav,
        z.presmerovani,
        z.kam,
        ano(z.iny_hostitel),
        slovo(&z.o.typ.clone().unwrap_or_default().split(';').next().unwrap_or("").to_lowercase(), 40),
        z.o.telo.len(),
        obsah.slovo()
    ));
    if !(200..300).contains(&z.o.stav) {
        return Ok(None);
    }
    match obsah {
        Obsah::Ts => match rozbor::rozober_ts(&z.o.telo) {
            Ok(t) => {
                b.pis(format!(
                    "IPTV_SONDA ts forma={forma} stop={} zvukov={} titulkov={} pcr={} pcr_na_videu={} kluc_po_ms={} \
                     stopy={}",
                    t.stopy.len(),
                    t.zvukov,
                    t.titulkov,
                    t.pcr,
                    t.pcr_na_videu.map_or("-", ano),
                    t.kluc_po_ms.map_or("-".into(), |k| k.to_string()),
                    zoznam(&t.stopy)
                ));
                Ok(t.zaciatok_ns)
            }
            Err(e) => {
                b.chyba(&format!("ts_{forma}"), &e);
                Ok(None)
            }
        },
        Obsah::Hls if hlbka < 2 => hls(b, forma, &z, hlbka),
        Obsah::Mkv | Obsah::Mp4 => {
            let stopy = rozbor::stopy_kontajnera(&z.o.telo);
            b.pis(format!(
                "IPTV_SONDA kontajner forma={forma} druh={} stopy={}",
                obsah.slovo(),
                stopy.as_deref().map_or("-".into(), zoznam)
            ));
            Ok(None)
        }
        _ => Ok(None),
    }
}

/// Zoznam HLS: hlavný → najlepší variant, mediálny → prvý segment.
fn hls<S: SietSondy>(b: &mut Beh<'_, S>, forma: &str, z: &Ziskane, hlbka: u8) -> Krok<Option<i64>> {
    let text = String::from_utf8_lossy(&z.o.telo).into_owned();
    let h = match rozbor::rozober_hls(&text, &z.adresa) {
        Ok(h) => h,
        Err(e) => {
            b.chyba(&format!("hls_{forma}"), &e);
            return Ok(None);
        }
    };
    match h {
        RozborHls::Hlavny { variantov, varianty, zvuk, titulky, zvuk_samostatne, prvy_variant } => {
            b.pis(format!(
                "IPTV_SONDA hls forma={forma} druh=hlavny variantov={variantov} zvuk={} zvuk_samostatne={} \
                 jazyky_zvuku={} titulky={} jazyky_titulkov={} varianty={}",
                zvuk.len(),
                zvuk_samostatne,
                zoznam(&zvuk),
                ano(!titulky.is_empty()),
                zoznam(&titulky),
                zoznam(&varianty)
            ));
            match prvy_variant {
                Some(a) => skusaj(b, &format!("{forma}_variant"), &a, 0, hlbka + 1),
                None => Ok(None),
            }
        }
        RozborHls::Medialny {
            segmentov,
            ciel_s,
            trvanie_s,
            koniec,
            cas_programu,
            sifrovane,
            fmp4,
            prvy_segment,
        } => {
            b.pis(format!(
                "IPTV_SONDA hls forma={forma} druh=medialny segmentov={segmentov} ciel_s={ciel_s} trvanie_s={trvanie_s} \
                 koniec={} cas_programu={} sifrovane={} fmp4={}",
                ano(koniec),
                ano(cas_programu),
                ano(sifrovane),
                ano(fmp4)
            ));
            match prvy_segment {
                Some(a) => skusaj(b, &format!("{forma}_segment"), &a, 0, 2),
                None => Ok(None),
            }
        }
    }
}

/// Odkaz vzorky rozložený na základ, mená a hodnoty parametrov.
struct Vzorka {
    zaklad: String,
    parametre: Vec<(String, String)>,
}

impl Vzorka {
    fn z(t: &str) -> Option<Vzorka> {
        let t = t.trim();
        if !rozbor::je_odkaz(t) {
            return None;
        }
        let (zaklad, otazka) = t.split_once('?').unwrap_or((t, ""));
        let parametre = otazka
            .split('&')
            .filter(|x| !x.is_empty())
            .map(|x| {
                let (k, v) = x.split_once('=').unwrap_or((x, ""));
                (k.to_string(), v.to_string())
            })
            .collect();
        Some(Vzorka { zaklad: zaklad.to_string(), parametre })
    }

    fn cislo(&self, k: &str) -> Option<i64> {
        self.parametre.iter().find(|(m, _)| m == k).and_then(|(_, v)| v.parse().ok())
    }

    fn adresa(&self, zmena: &[(&str, i64)]) -> String {
        let p: Vec<String> = self
            .parametre
            .iter()
            .map(|(k, v)| match zmena.iter().find(|(m, _)| m == k) {
                Some((_, n)) => format!("{k}={n}"),
                None if v.is_empty() => k.clone(),
                None => format!("{k}={v}"),
            })
            .collect();
        if p.is_empty() { self.zaklad.clone() } else { format!("{}?{}", self.zaklad, p.join("&")) }
    }
}

/// Vzorka vlastníka: ako je, potom s `utc` + 30 min a `duration` − 60 min (podpísané parametre?). `st` = písmeno
/// stanice vzorky. Zo súboru navyše dĺžka relácie a rozdiel jej miestneho začiatku od `utc` odkazu (pásmo + rezerva
/// downloadera) – len čísla.
fn vzorka<S: SietSondy>(b: &mut Beh<'_, S>, i: usize, vs: &VzorkaSuboru, st: char, teraz: i64) -> Krok<()> {
    let Some(v) = Vzorka::z(&vs.odkaz) else {
        b.pis(format!("IPTV_SONDA vzorka i={i} neplatna"));
        return Ok(());
    };
    let mut mena: Vec<String> = v.parametre.iter().map(|(k, _)| slovo(k, 12)).take(6).collect();
    mena.sort();
    let cesta = Url::rozober(&v.zaklad).map(|u| druh_cesty(&u.cesta)).unwrap_or_else(|_| "-".into());
    let (utc, dlzka) = (v.cislo("utc"), v.cislo("duration"));
    b.pis(format!(
        "IPTV_SONDA vzorka i={i} st={st} kam={cesta} parametre={} dlzka_min={} pred_h={} relacia_min={} \
         posun_zac_min={}",
        zoznam(&mena),
        dlzka.map_or("-".into(), |d| (d / 60).to_string()),
        utc.map_or("-".into(), |u| ((teraz - u) / 3600).to_string()),
        vs.relacia.map_or("-".into(), |(z, k)| ((k - z) / 60).to_string()),
        vs.relacia.zip(utc).map_or("-".into(), |((z, _), u)| ((z - u) / 60).to_string())
    ));
    let forma = format!("vzorka{i}");
    let z0 = skusaj(b, &forma, &v.adresa(&[]), 0, 0)?;
    if let (Some(u), Some(d)) = (utc, dlzka.filter(|&d| d > 2 * POSUN_VZORKY_S)) {
        let a = v.adresa(&[("utc", u + POSUN_VZORKY_S), ("duration", d - 2 * POSUN_VZORKY_S)]);
        let orez = format!("{forma}_orez");
        let z1 = skusaj(b, &orez, &a, POSUN_VZORKY_S, 0)?;
        if let (Some(z0), Some(z1)) = (z0, z1) {
            presnost(b, &orez, POSUN_VZORKY_S, z0, z1);
        }
    }
    Ok(())
}
