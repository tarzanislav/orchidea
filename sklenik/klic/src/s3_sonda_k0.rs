//! **H431 K0 – sonda sťahovania z Kinovne (vlákno B, 25. 12. 2026).** Rozhodnutie vlastníka 25. 12. 4:44: „sonda
//! K0 – čo server dovoľuje; nič nesťahuje, do denníka len mená polí a čísla“ (`docs/kinovna-stiahnute-vyskum.md`,
//! kap. 5). Odpovedá na otázky výskumu H431 skôr, ako sa začne programovať sťahovanie:
//! - oznamuje server oprávnenie na sťahovanie? – mená polí `GET /me`, detailu (`GET /items/{id}`, aj polia s `download`,
//!   `offline`, `export`, `permission` kdekoľvek) a plánu prehrávania pre každú verziu,
//! - dá plán pri každej verzii adresu pôvodného súboru (`download_url`) a ako je podpísaná – mená parametrov adresy
//!   a zvyšná platnosť podpisu v sekundách,
//! - čo povie server o súbore bez sťahovania – `HEAD` (alebo rozsah 0–0, keď `HEAD` nejde): stav, `Accept-Ranges`,
//!   dĺžka proti `versions[].size`, či je `ETag` a `Last-Modified`, typ obsahu.
//!
//! **Nič sa nesťahuje** (najviac 1 bajt pri rozsahu 0–0). **Do denníka nikdy** adresa, identifikátor, názov titulu,
//! hodnota `ETag` ani token – len mená polí, čísla, áno/nie a krátke slová. Jedna položka (prvý film alebo diel,
//! ktorého detail človek otvorí), najviac [`NAJVIAC_VERZII`] verzie, jeden krok (jedna požiadavka) na budenie, len
//! v pokoji a v chlade (vlákno S3 – [`crate::s3`]). Raz za beh procesu Domova.
//!
//! Riadky denníka (`S3_K0`, vždy jeden riadok na krok):
//! ```text
//! S3_K0 krok=ja polia={…}
//! S3_K0 krok=detail verzii=<n> skusim=<n> polia_stiahnutia=<mená|-> polia_verzie={…}
//! S3_K0 krok=plan verzia=<i> metoda=<direct|remux|audio_transcode|unsupported|…> stiahnutie=ano|nie
//!       parametre=<mená|-> platnost_s=<n|-> polia={…}
//! (dlhý opis polí: hlavný riadok s casti=<n> a riadky S3_K0 krok=<krok> cast=<i>/<n> polia=… – najviac 230 znakov)
//! S3_K0 krok=hlavicka verzia=<i> sposob=head|rozsah stav=<kód> rozsahy=<bytes|none|-> dlzka=<n|->
//!       velkost_verzie=<n|-> zhoda=ano|nie|- etag=ano|nie zmenene=ano|nie typ=<mime|->
//! S3_K0 krok=<…> chyba=<druh>
//! S3_K0 koniec krokov=<n> chyb=<n>
//! ```

use orchidea_media::json::Json;

/// Najviac verzií jednej položky, pre ktoré sa sonda pýta plán (verzia 4K HDR, 1080p a jedna navyše).
pub const NAJVIAC_VERZII: usize = 3;

/// Najviac znakov opisu polí v jednom riadku denníka (detail má okolo 32 polí ≈ 600 znakov).
const NAJVIAC_ZNAKOV_POLI: usize = 900;

/// Čo sonda vie o hlavičke odpovede na adresu súboru – žiadne hodnoty, ktoré by súbor identifikovali.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HlavickaK0 {
    /// `head` alebo `rozsah` (GET s rozsahom 0–0, keď server `HEAD` odmietne kódom 405 alebo 501)
    pub sposob: &'static str,
    pub stav: u16,
    /// `Accept-Ranges` (len `bytes`, `none` alebo `iné`)
    pub rozsahy: Option<String>,
    /// `Content-Length` (pri rozsahu celková dĺžka z `Content-Range`)
    pub dlzka: Option<u64>,
    pub etag: bool,
    pub zmenene: bool,
    /// typ obsahu bez parametrov, len znaky `[a-z0-9/.+-]`
    pub typ: Option<String>,
}

/// Server pre sondu – v KLÍČI klient S3 ([`lyra_s3::Klient`]), v skúškach náhrada.
pub trait ServerK0 {
    fn ja_json(&mut self) -> Result<Json, String>;
    fn polozka_json(&mut self, id: &str) -> Result<Json, String>;
    /// plán pre položku a verziu – (metóda, `download_url` ako absolútna adresa, surový JSON plánu)
    fn plan_verzie(&mut self, polozka: &str, verzia: &str) -> Result<(String, Option<String>, Json), String>;
    fn hlavicka(&mut self, url: &str) -> Result<HlavickaK0, String>;
}

/// Verzia položky z detailu: identifikátor (len pre plán – nikdy do denníka) a veľkosť v bajtoch.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Verzia {
    id: String,
    velkost: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Krok {
    Ja,
    Detail,
    Plan(usize),
    Hlavicka(usize),
    Koniec,
    Hotovo,
}

/// Stav sondy K0 v procese Domova.
#[derive(Debug)]
pub struct SondaK0 {
    polozka: Option<String>,
    krok: Krok,
    verzie: Vec<Verzia>,
    /// adresa súboru práve skúšanej verzie (len v pamäti, medzi krokom plánu a hlavičky)
    adresa: Option<String>,
    krokov: usize,
    chyb: usize,
}

impl Default for SondaK0 {
    fn default() -> Self {
        SondaK0 { polozka: None, krok: Krok::Ja, verzie: Vec::new(), adresa: None, krokov: 0, chyb: 0 }
    }
}

impl SondaK0 {
    /// Detail filmu alebo dielu sa otvoril – prvá položka behu sa stane položkou sondy (ďalšie nič nemenia).
    pub fn polozka_otvorena(&mut self, id: &str) {
        if self.polozka.is_none() && self.krok != Krok::Hotovo && !id.trim().is_empty() {
            self.polozka = Some(id.to_string());
        }
    }

    /// Má sonda prácu (položku a ešte neskončila)?
    pub fn caka(&self) -> bool {
        self.polozka.is_some() && self.krok != Krok::Hotovo
    }

    #[cfg(test)]
    pub fn hotova(&self) -> bool {
        self.krok == Krok::Hotovo
    }

    /// Jeden krok sondy – najviac jedna požiadavka na server; vráti riadky denníka (dlhý opis polí rozdelený na
    /// časti do [`NAJDLHSI_RIADOK`] znakov – čierna skrinka dlhšie riadky skracuje). `teraz_s` = čas Unix (zvyšná
    /// platnosť podpisu adresy).
    pub fn krok<S: ServerK0>(&mut self, s: &mut S, teraz_s: u64) -> Option<Vec<String>> {
        let polozka = self.polozka.clone()?;
        let riadky = match self.krok.clone() {
            Krok::Hotovo => return None,
            Krok::Ja => {
                self.krok = Krok::Detail;
                match s.ja_json() {
                    Ok(j) => s_poliami("S3_K0 krok=ja".into(), "ja", "polia", &lyra_s3::typy::mena_poli(&j)),
                    Err(e) => vec![self.chyba("ja", &e)],
                }
            }
            Krok::Detail => match s.polozka_json(&polozka) {
                Ok(j) => {
                    let vsetky = verzie_detailu(&j);
                    let polia_verzie = j
                        .kluc("versions")
                        .and_then(|v| v.prvky().first().map(|x| lyra_s3::typy::mena_poli(x)))
                        .unwrap_or_else(|| "-".into());
                    let mut stiahnutie = Vec::new();
                    mena_stiahnutia(&j, &mut stiahnutie);
                    self.verzie = vsetky.iter().take(NAJVIAC_VERZII).cloned().collect();
                    self.krok = if self.verzie.is_empty() { Krok::Koniec } else { Krok::Plan(0) };
                    let hlavny = format!(
                        "S3_K0 krok=detail verzii={} skusim={} polia_stiahnutia={}",
                        vsetky.len(),
                        self.verzie.len(),
                        if stiahnutie.is_empty() { "-".into() } else { stiahnutie.join(",") }
                    );
                    s_poliami(hlavny, "detail", "polia_verzie", &polia_verzie)
                }
                Err(e) => {
                    self.krok = Krok::Koniec;
                    vec![self.chyba("detail", &e)]
                }
            },
            Krok::Plan(i) => {
                let Some(v) = self.verzie.get(i).cloned() else {
                    self.krok = Krok::Koniec;
                    return self.krok(s, teraz_s);
                };
                self.adresa = None;
                match s.plan_verzie(&polozka, &v.id) {
                    Ok((metoda, adresa, j)) => {
                        let (parametre, platnost) = adresa
                            .as_deref()
                            .map(|a| (mena_parametrov(a), platnost_s(a, teraz_s)))
                            .unwrap_or_default();
                        let hlavny = format!(
                            "S3_K0 krok=plan verzia={i} metoda={} stiahnutie={} parametre={} platnost_s={}",
                            slovo(&metoda),
                            if adresa.is_some() { "ano" } else { "nie" },
                            if parametre.is_empty() { "-".into() } else { parametre.join(",") },
                            platnost.map_or("-".into(), |p| p.to_string()),
                        );
                        self.krok = if adresa.is_some() { Krok::Hlavicka(i) } else { Krok::Plan(i + 1) };
                        self.adresa = adresa;
                        s_poliami(hlavny, "plan", "polia", &lyra_s3::typy::mena_poli(&j))
                    }
                    Err(e) => {
                        self.krok = Krok::Plan(i + 1);
                        self.chyb += 1;
                        vec![format!("S3_K0 krok=plan verzia={i} chyba={}", slovo_chyby(&e))]
                    }
                }
            }
            Krok::Hlavicka(i) => {
                self.krok = Krok::Plan(i + 1);
                let Some(a) = self.adresa.take() else { return self.krok(s, teraz_s) };
                let velkost = self.verzie.get(i).and_then(|v| v.velkost);
                match s.hlavicka(&a) {
                    Ok(h) => vec![riadok_hlavicky(i, &h, velkost)],
                    Err(e) => {
                        self.chyb += 1;
                        vec![format!("S3_K0 krok=hlavicka verzia={i} chyba={}", slovo_chyby(&e))]
                    }
                }
            }
            Krok::Koniec => {
                self.krok = Krok::Hotovo;
                self.polozka = None;
                self.verzie.clear();
                return Some(vec![format!("S3_K0 koniec krokov={} chyb={}", self.krokov, self.chyb)]);
            }
        };
        self.krokov += 1;
        Some(riadky)
    }

    fn chyba(&mut self, krok: &str, e: &str) -> String {
        self.chyb += 1;
        format!("S3_K0 krok={krok} chyba={}", slovo_chyby(e))
    }
}

/// Riadok kroku hlavičky – len čísla, áno/nie a krátke slová.
fn riadok_hlavicky(i: usize, h: &HlavickaK0, velkost: Option<u64>) -> String {
    let zhoda = match (h.dlzka, velkost) {
        (Some(a), Some(b)) => {
            if a == b {
                "ano"
            } else {
                "nie"
            }
        }
        _ => "-",
    };
    format!(
        "S3_K0 krok=hlavicka verzia={i} sposob={} stav={} rozsahy={} dlzka={} velkost_verzie={} zhoda={zhoda} \
         etag={} zmenene={} typ={}",
        h.sposob,
        h.stav,
        h.rozsahy.as_deref().map_or("-".into(), rozsahy),
        h.dlzka.map_or("-".into(), |d| d.to_string()),
        velkost.map_or("-".into(), |d| d.to_string()),
        if h.etag { "ano" } else { "nie" },
        if h.zmenene { "ano" } else { "nie" },
        h.typ.as_deref().map_or("-".into(), typ_obsahu),
    )
}

/// `Accept-Ranges` – len `bytes`, `none`, inak `ine` (žiadny voľný text do denníka).
fn rozsahy(v: &str) -> String {
    match v.trim().to_ascii_lowercase().as_str() {
        "bytes" => "bytes".into(),
        "none" => "none".into(),
        _ => "ine".into(),
    }
}

/// Typ obsahu bez parametrov (`video/x-matroska; …` → `video/x-matroska`), len znaky `[a-z0-9/.+-]`, najviac 40.
pub fn typ_obsahu(v: &str) -> String {
    let t: String = v.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if !t.is_empty() && t.len() <= 40 && t.chars().all(|c| c.is_ascii_alphanumeric() || "/.+-".contains(c)) {
        t
    } else {
        "ine".into()
    }
}

/// Krátke slovo zo servera (metóda plánu) – len `[a-z_]`, najviac 24 znakov.
fn slovo(v: &str) -> String {
    let t = v.trim().to_ascii_lowercase();
    if !t.is_empty() && t.len() <= 24 && t.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
        t
    } else {
        "ine".into()
    }
}

/// Druh chyby do denníka – medzery na `_`, najviac 60 znakov, bez adries (volajúci dá len druh, nie text servera).
fn slovo_chyby(e: &str) -> String {
    let t: String = e.trim().chars().take(60).map(|c| if c.is_whitespace() { '_' } else { c }).collect();
    if t.contains("://") || t.contains('?') { "ine".into() } else { t }
}

/// Najdlhší riadok sondy v znakoch – čierna skrinka (`cierna_skrinka::NAJDLHSI_RIADOK` = 240) dlhšie skracuje.
pub const NAJDLHSI_RIADOK: usize = 230;

/// Hlavný riadok a opis polí `meno={…}`: zmestí sa – jeden riadok; inak hlavný riadok s `casti=<n>` a za ním riadky
/// `S3_K0 krok=<krok> cast=<i>/<n> <meno>=<časť>` (delené za čiarkou, celý opis najviac [`NAJVIAC_ZNAKOV_POLI`]).
fn s_poliami(hlavny: String, krok: &str, meno: &str, polia: &str) -> Vec<String> {
    let polia = kratke(polia);
    let jeden = format!("{hlavny} {meno}={polia}");
    if jeden.chars().count() <= NAJDLHSI_RIADOK {
        return vec![jeden];
    }
    let miesto = NAJDLHSI_RIADOK - format!("S3_K0 krok={krok} cast=99/99 {meno}=").chars().count();
    let mut casti: Vec<String> = Vec::new();
    let mut zvysok: &str = &polia;
    while !zvysok.is_empty() {
        let znakov = zvysok.chars().count();
        if znakov <= miesto {
            casti.push(zvysok.to_string());
            break;
        }
        // hranica `miesto` znakov v bajtoch, rez za poslednou čiarkou pred ňou (inak natvrdo)
        let hranica = zvysok.char_indices().nth(miesto).map_or(zvysok.len(), |(b, _)| b);
        let rez = zvysok[..hranica].rfind(',').map_or(hranica, |b| b + 1);
        casti.push(zvysok[..rez].to_string());
        zvysok = &zvysok[rez..];
    }
    let n = casti.len();
    let mut v = vec![format!("{hlavny} casti={n}")];
    v.extend(
        casti.iter().enumerate().map(|(i, c)| format!("S3_K0 krok={krok} cast={}/{n} {meno}={c}", i + 1)),
    );
    v
}

/// Opis polí skrátený na [`NAJVIAC_ZNAKOV_POLI`] znakov (na hranici znaku).
fn kratke(t: &str) -> String {
    if t.chars().count() <= NAJVIAC_ZNAKOV_POLI {
        t.to_string()
    } else {
        let mut s: String = t.chars().take(NAJVIAC_ZNAKOV_POLI).collect();
        s.push('…');
        s
    }
}

/// Verzie z detailu (`versions[]`): identifikátor (text alebo číslo) a veľkosť (`size`); bez identifikátora nie.
fn verzie_detailu(j: &Json) -> Vec<Verzia> {
    j.kluc("versions")
        .map(|v| v.prvky())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|x| {
            let id = x.kluc("id").and_then(Json::neprazdny_text)?;
            Some(Verzia { id, velkost: x.kluc("size").and_then(Json::cele) })
        })
        .collect()
}

/// Mená polí kdekoľvek v JSON, ktoré naznačujú sťahovanie alebo oprávnenie (`download`, `offline`, `export`,
/// `permission`, `entitle`) – len mená (bez hodnôt), každé raz, najviac 20, len znaky `[A-Za-z0-9_]` do 40.
fn mena_stiahnutia(j: &Json, von: &mut Vec<String>) {
    const ZNAKY: [&str; 5] = ["download", "offline", "export", "permission", "entitle"];
    match j {
        Json::Objekt(o) => {
            for (k, v) in o {
                let m = k.to_ascii_lowercase();
                let platne = !k.is_empty()
                    && k.len() <= 40
                    && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if platne
                    && ZNAKY.iter().any(|z| m.contains(z))
                    && !von.iter().any(|x| x == k)
                    && von.len() < 20
                {
                    von.push(k.clone());
                }
                mena_stiahnutia(v, von);
            }
        }
        Json::Pole(p) => {
            for x in p {
                mena_stiahnutia(x, von);
            }
        }
        _ => {}
    }
}

/// Dvojice parametrov otázky adresy (`?a=1&b=2`) – meno a hodnota (hodnota len pre platnosť, nikdy do denníka).
fn parametre(adresa: &str) -> Vec<(String, String)> {
    let Some((_, q)) = adresa.split_once('?') else { return Vec::new() };
    let q = q.split('#').next().unwrap_or("");
    q.split('&')
        .filter(|x| !x.is_empty())
        .map(|x| match x.split_once('=') {
            Some((k, v)) => (k.to_string(), v.to_string()),
            None => (x.to_string(), String::new()),
        })
        .collect()
}

/// Mená parametrov adresy (napr. `dl,exp,sig`) – každé raz, len znaky `[A-Za-z0-9_-]` do 24, inak `…`.
pub fn mena_parametrov(adresa: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for (k, _) in parametre(adresa) {
        let m = if !k.is_empty()
            && k.len() <= 24
            && k.chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
        {
            k
        } else {
            "…".to_string()
        };
        if !v.contains(&m) {
            v.push(m);
        }
    }
    v
}

/// Zvyšná platnosť podpísanej adresy v sekundách: parameter `exp`, `expires` alebo `expiry` (čas Unix v sekundách,
/// aj v milisekundách) mínus `teraz_s`; relatívna lehota `X-Amz-Expires` tak, ako je. Iné tvary `None`.
pub fn platnost_s(adresa: &str, teraz_s: u64) -> Option<i64> {
    let p = parametre(adresa);
    let cislo = |m: &[&str]| {
        p.iter()
            .find(|(k, _)| m.iter().any(|x| k.eq_ignore_ascii_case(x)))
            .and_then(|(_, v)| v.parse::<u64>().ok())
    };
    if let Some(t) = cislo(&["exp", "expires", "expiry"]) {
        // milisekundy (13 číslic) na sekundy
        let t = if t > 100_000_000_000 { t / 1000 } else { t };
        if t > 1_000_000_000 {
            return Some(t as i64 - teraz_s as i64);
        }
    }
    cislo(&["x-amz-expires"]).map(|t| t as i64)
}

/// Klient S3 ako server sondy: plán s verziou (`media_file_id`) ako pri Prehrať, adresa súboru cez základ servera,
/// hlavička `HEAD` (pri 405 alebo 501 rozsah 0–0 – najviac 1 bajt). Chyby len druhom ([`crate::s3::druh_chyby`]).
impl ServerK0 for lyra_s3::Klient {
    fn ja_json(&mut self) -> Result<Json, String> {
        lyra_s3::Klient::ja_json(self).map_err(|e| crate::s3::druh_chyby(&e).to_string())
    }

    fn polozka_json(&mut self, id: &str) -> Result<Json, String> {
        lyra_s3::Klient::polozka_json(self, id).map_err(|e| crate::s3::druh_chyby(&e).to_string())
    }

    fn plan_verzie(&mut self, polozka: &str, verzia: &str) -> Result<(String, Option<String>, Json), String> {
        let z = lyra_s3::PlanZiadost {
            polozka: polozka.to_string(),
            subor: Some(verzia.to_string()),
            ..Default::default()
        };
        let (plan, j) = self.plan_s_json(&z).map_err(|e| chyba_planu(&e))?;
        let adresa = plan.url_stiahnutia.as_deref().and_then(|d| self.adresa(d).ok()).map(|u| u.to_string());
        Ok((plan.metoda.text().to_string(), adresa, j))
    }

    fn hlavicka(&mut self, url: &str) -> Result<HlavickaK0, String> {
        use orchidea_siet::http::{Metoda, Url};
        let u = Url::rozober(url).map_err(|_| "neplatná adresa".to_string())?;
        match self.otvor(&u, Metoda::Head, None) {
            Ok(o) => Ok(hlavicka_odpovede(&o.hlavicka, "head", None)),
            Err(e) if matches!(e.stav(), Some(405 | 501)) => {
                let mut o = self.otvor(&u, Metoda::Get, Some((0, Some(0)))).map_err(|e| chyba_planu(&e))?;
                let celkom = o.rozsah().and_then(|r| r.celkom);
                let h = hlavicka_odpovede(&o.hlavicka, "rozsah", celkom);
                let _ = o.cele(16);
                Ok(h)
            }
            Err(e) => Err(chyba_planu(&e)),
        }
    }
}

/// Druh chyby a pri odpovedi servera aj stav (403, 404 …) – bez textu servera.
fn chyba_planu(e: &lyra_s3::Chyba) -> String {
    match e.stav() {
        Some(s) => format!("{} {s}", crate::s3::druh_chyby(e)),
        None => crate::s3::druh_chyby(e).to_string(),
    }
}

/// Z hlavičky odpovede len to, čo sonda zapisuje (bez hodnôt `ETag` a `Last-Modified`).
fn hlavicka_odpovede(
    h: &orchidea_siet::http::Hlavicka,
    sposob: &'static str,
    celkom: Option<u64>,
) -> HlavickaK0 {
    HlavickaK0 {
        sposob,
        stav: h.stav,
        rozsahy: h.pole("accept-ranges").map(str::to_string),
        dlzka: celkom.or_else(|| h.pole("content-length").and_then(|d| d.trim().parse().ok())),
        etag: h.pole("etag").is_some(),
        zmenene: h.pole("last-modified").is_some(),
        typ: h.pole("content-type").map(str::to_string),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Náhradný server: detail s tromi verziami (jedna bez `download_url`), `/me` s poľom oprávnenia, `HEAD` 200.
    #[derive(Default)]
    struct Nahrada {
        ziadosti: Vec<String>,
        head_zlyha: bool,
    }

    fn json(t: &str) -> Json {
        orchidea_media::json::rozober(t.as_bytes()).unwrap()
    }

    const ADRESA: &str = "https://server.example/api/v1/stream/abc?dl=1&exp=1767000600&sig=TAJNE";

    impl ServerK0 for Nahrada {
        fn ja_json(&mut self) -> Result<Json, String> {
            self.ziadosti.push("me".into());
            Ok(json(r#"{"id":"u1","display_name":"Števo","role":"user","can_download":true}"#))
        }
        fn polozka_json(&mut self, id: &str) -> Result<Json, String> {
            self.ziadosti.push(format!("detail {id}"));
            Ok(json(
                r#"{"id":"film9","title":"Pelíšky","versions":[
                  {"id":"v4k","label":"4K HDR","size":40000000000,"download_allowed":true},
                  {"id":"v1080","label":"1080p","size":12000000000},
                  {"id":"v720","label":"720p","size":4000000000},
                  {"id":"v480","label":"480p","size":1000000000}]}"#,
            ))
        }
        fn plan_verzie(
            &mut self,
            polozka: &str,
            verzia: &str,
        ) -> Result<(String, Option<String>, Json), String> {
            self.ziadosti.push(format!("plan {polozka} {verzia}"));
            match verzia {
                "v720" => Ok(("remux".into(), None, json(r#"{"method":"remux","url":"/hls/x.m3u8"}"#))),
                "v1080" => Err("server 403".into()),
                _ => Ok((
                    "direct".into(),
                    Some(ADRESA.into()),
                    json(r#"{"method":"direct","url":"/s?sig=1","download_url":"/s?dl=1"}"#),
                )),
            }
        }
        fn hlavicka(&mut self, url: &str) -> Result<HlavickaK0, String> {
            assert_eq!(url, ADRESA);
            self.ziadosti.push("head".into());
            if self.head_zlyha {
                return Err("čas vypršal".into());
            }
            Ok(HlavickaK0 {
                sposob: "head",
                stav: 200,
                rozsahy: Some("bytes".into()),
                dlzka: Some(40_000_000_000),
                etag: true,
                zmenene: true,
                typ: Some("video/x-matroska; charset=binary".into()),
            })
        }
    }

    fn cela_sonda(s: &mut Nahrada) -> Vec<String> {
        let mut k = SondaK0::default();
        assert!(!k.caka(), "bez položky nič");
        k.polozka_otvorena("film9");
        k.polozka_otvorena("iny");
        assert!(k.caka());
        let mut riadky = Vec::new();
        while let Some(r) = k.krok(s, 1_767_000_000) {
            riadky.extend(r);
            assert!(riadky.len() < 40, "sonda musí skončiť");
        }
        for r in &riadky {
            assert!(r.chars().count() <= NAJDLHSI_RIADOK, "dlhý riadok {r}");
        }
        assert!(k.hotova() && !k.caka());
        k.polozka_otvorena("dalsi");
        assert!(!k.caka(), "raz za beh");
        riadky
    }

    /// **H431 K0:** celá sonda – `/me`, detail, plán pre najviac 3 verzie, `HEAD` len pri verzii s adresou súboru;
    /// jedna požiadavka na krok, do denníka nikdy adresa, podpis, identifikátor ani názov.
    #[test]
    fn h431_k0_sonda_len_mena_a_cisla() {
        let mut s = Nahrada::default();
        let riadky = cela_sonda(&mut s);
        assert_eq!(
            s.ziadosti,
            ["me", "detail film9", "plan film9 v4k", "head", "plan film9 v1080", "plan film9 v720"],
            "4. verzia sa nepýta, HEAD len pri adrese súboru"
        );
        assert_eq!(riadky[0], "S3_K0 krok=ja polia={id:t,display_name:t,role:t,can_download:b}");
        assert!(
            riadky[1].starts_with(
                "S3_K0 krok=detail verzii=4 skusim=3 polia_stiahnutia=download_allowed polia_verzie={id:t,label:t,"
            ),
            "{}",
            riadky[1]
        );
        assert!(
            riadky[2].starts_with(
                "S3_K0 krok=plan verzia=0 metoda=direct stiahnutie=ano parametre=dl,exp,sig platnost_s=600 polia={"
            ),
            "{}",
            riadky[2]
        );
        assert_eq!(
            riadky[3],
            "S3_K0 krok=hlavicka verzia=0 sposob=head stav=200 rozsahy=bytes dlzka=40000000000 \
             velkost_verzie=40000000000 zhoda=ano etag=ano zmenene=ano typ=video/x-matroska"
        );
        assert_eq!(riadky[4], "S3_K0 krok=plan verzia=1 chyba=server_403");
        assert!(
            riadky[5]
                .starts_with("S3_K0 krok=plan verzia=2 metoda=remux stiahnutie=nie parametre=- platnost_s=-")
        );
        assert_eq!(riadky.last().unwrap(), "S3_K0 koniec krokov=6 chyb=1");
        for r in &riadky {
            for zakazane in
                ["TAJNE", "film9", "v4k", "v1080", "Pelíšky", "Števo", "server.example", "/api/", "://"]
            {
                assert!(!r.contains(zakazane), "{zakazane} v {r}");
            }
        }
    }

    /// **H431 K0:** chyba hlavičky sa započíta a sonda ide ďalej; detail bez verzií = hneď koniec.
    #[test]
    fn h431_k0_chyby_a_bez_verzii() {
        let mut s = Nahrada { head_zlyha: true, ..Default::default() };
        let riadky = cela_sonda(&mut s);
        assert!(riadky.contains(&"S3_K0 krok=hlavicka verzia=0 chyba=čas_vypršal".to_string()), "{riadky:?}");
        assert_eq!(riadky.last().unwrap(), "S3_K0 koniec krokov=6 chyb=2");

        struct BezVerzii;
        impl ServerK0 for BezVerzii {
            fn ja_json(&mut self) -> Result<Json, String> {
                Err("sieť".into())
            }
            fn polozka_json(&mut self, _: &str) -> Result<Json, String> {
                Ok(json(r#"{"id":"s1","type":"series"}"#))
            }
            fn plan_verzie(&mut self, _: &str, _: &str) -> Result<(String, Option<String>, Json), String> {
                unreachable!("bez verzií sa plán nepýta")
            }
            fn hlavicka(&mut self, _: &str) -> Result<HlavickaK0, String> {
                unreachable!()
            }
        }
        let mut k = SondaK0::default();
        k.polozka_otvorena("s1");
        let mut b = BezVerzii;
        let riadky: Vec<String> = std::iter::from_fn(|| k.krok(&mut b, 0)).flatten().collect();
        assert_eq!(
            riadky,
            [
                "S3_K0 krok=ja chyba=sieť",
                "S3_K0 krok=detail verzii=0 skusim=0 polia_stiahnutia=- polia_verzie=-",
                "S3_K0 koniec krokov=2 chyb=1",
            ]
        );
    }

    /// **H431 K0:** dlhý opis polí sa delí za čiarkou na riadky do 230 znakov (čierna skrinka skracuje na 240);
    /// spojené časti dajú celý opis.
    #[test]
    fn h431_k0_dlhe_polia_na_casti() {
        let polia =
            format!("{{{}}}", (0..60).map(|i| format!("pole_cislo_{i}:t")).collect::<Vec<_>>().join(","));
        let v = s_poliami("S3_K0 krok=detail verzii=2".into(), "detail", "polia_verzie", &polia);
        let n = v.len() - 1;
        assert!(n >= 4, "{v:?}");
        assert_eq!(v[0], format!("S3_K0 krok=detail verzii=2 casti={n}"));
        let mut spolu = String::new();
        for (i, r) in v[1..].iter().enumerate() {
            assert!(r.chars().count() <= NAJDLHSI_RIADOK, "{r}");
            let predpona = format!("S3_K0 krok=detail cast={}/{n} polia_verzie=", i + 1);
            assert!(r.starts_with(&predpona), "{r}");
            let c = &r[predpona.len()..];
            assert!(i + 1 == n || c.ends_with(','), "rez za čiarkou: {c}");
            spolu.push_str(c);
        }
        assert_eq!(spolu, kratke(&polia));
        assert_eq!(s_poliami("S3_K0 krok=ja".into(), "ja", "polia", "{a:t}"), ["S3_K0 krok=ja polia={a:t}"]);
    }

    /// **H431 K0:** mená parametrov a platnosť podpisu – sekundy, milisekundy, `X-Amz-Expires`; čudné mená ako `…`.
    #[test]
    fn h431_k0_parametre_a_platnost() {
        assert_eq!(mena_parametrov("/s?dl=1&exp=2&sig=3&dl=4"), ["dl", "exp", "sig"]);
        assert_eq!(mena_parametrov("/s?Pelíšky=1&ok=2"), ["…", "ok"]);
        assert!(mena_parametrov("/s").is_empty());
        assert_eq!(platnost_s("/s?exp=1767000600", 1_767_000_000), Some(600));
        assert_eq!(platnost_s("/s?Expires=1767000600000", 1_767_000_000), Some(600), "milisekundy");
        assert_eq!(platnost_s("/s?exp=1766999000", 1_767_000_000), Some(-1000), "prepadnutá");
        assert_eq!(platnost_s("/s?X-Amz-Expires=3600&X-Amz-Date=x", 1_767_000_000), Some(3600));
        assert_eq!(platnost_s("/s?exp=abc&sig=1", 1_767_000_000), None);
        assert_eq!(typ_obsahu("Video/MP4; codecs=x"), "video/mp4");
        assert_eq!(typ_obsahu("text/html <script>"), "ine");
        assert_eq!(rozsahy(" Bytes "), "bytes");
        assert_eq!(rozsahy("other"), "ine");
        assert_eq!(slovo_chyby("server http://x?y"), "ine");
    }
}
