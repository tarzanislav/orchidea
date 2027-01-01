// SPDX-License-Identifier: Apache-2.0
//! **Samotest v CI** (`--samotest <výsledok> [film]`): stránka sa v skutočnom okne načíta, spýta sa motora a bez IPTV
//! ukáže program zo stránok staníc (vymyslených). S filmom vyskúša aj prehrávač: príkazy posiela cez stránku, ako
//! človek. Pri každom kroku, ktorý sa oplatí odfotiť, založí vedľa výsledku súbor so znamením.

use crate::Program;
use orchidea_media::json::{Json, rozober};
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewWindow};

/// Odkaz na film samotestu; stránka ho nepozná.
pub const DIELO: &str = r#""druh":"samotest""#;

#[derive(Debug, Clone)]
pub struct Samotest {
    vysledok: PathBuf,
    film: Option<PathBuf>,
}

/// Samotest nikdy nesťahuje skutočný program staníc: jedna stránka s vymyslenými reláciami, ostatné mlčia.
pub fn vymyslena_stranka(adresa: &str) -> Result<(u16, String), String> {
    let den =
        adresa.split_once("joj.sk").and_then(|(_, a)| a.split_once("date=")).ok_or("v samoteste nie")?.1;
    let v: Vec<_> = (0..23)
        .map(|h| {
            format!(
                r#"{{"title":"Vymyslená relácia {h}","description":"Skúšobný opis.","start_at":"{den}T{h:02}:00:00Z","end_at":"{den}T{:02}:00:00Z"}}"#,
                h + 1
            )
        })
        .collect();
    Ok((200, format!(r#"{{"1":[{0}],"2":[{0}],"3":[{0}]}}"#, v.join(","))))
}

/// Na jeden krok sa čaká najviac takto dlho.
const CAKANIE: Duration = Duration::from_secs(20);

fn spi(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

impl Samotest {
    pub fn z_volieb(mut v: impl Iterator<Item = String>) -> Option<Self> {
        Some(Self { vysledok: v.next()?.into(), film: v.next().map(PathBuf::from) })
    }

    pub fn film(&self) -> Option<PathBuf> {
        self.film.clone()
    }

    pub fn spusti(self, app: AppHandle) {
        thread::spawn(move || {
            let (mut n, mut program) = (0, false);
            for _ in 0..160 {
                spi(250);
                let p = app.state::<Program>();
                n = p.prikazov.load(Ordering::Relaxed);
                program = p.hostitel.prikaz(r#"{"prikaz":"stav"}"#.into()).contains(r#""stanice":true"#);
                if n >= 2 && program {
                    break;
                }
            }
            let mut ok = n >= 2 && program;
            let v = crate::aktualizacia::VERZIA;
            let mut t = format!("verzia {} {}\npríkazov {n}, program bez IPTV {program}\n", v.cas, v.commit);
            if self.film.is_some() {
                let v = app.get_webview_window(crate::OKNO).ok_or("okno chýba".to_string());
                match v.and_then(|okno| self.prehravac(&app, &okno, &mut t)) {
                    Ok(()) => {}
                    Err(e) => {
                        ok = false;
                        let _ = writeln!(t, "prehrávač: {e}");
                    }
                }
            }
            let slovo = if ok { "ok" } else { "chyba" };
            let _ = std::fs::write(&self.vysledok, format!("samotest: {slovo} ({t})\n"));
            spi(8_000);
            if let Some(okno) = app.get_webview_window(crate::OKNO).filter(|_| ok && self.film.is_some()) {
                // človek zatvorí okno uprostred filmu; program musí skončiť celý
                let c = Clovek { app: &app, okno: &okno };
                let _ =
                    c.povedz(&format!("urob: 'prehrat', co: {{ {DIELO} }}")).and_then(|()| c.cakaj("hra"));
                let _ = okno.close();
                return;
            }
            app.exit(i32::from(!ok));
        });
    }

    fn znamenie(&self, meno: &str) {
        let _ = std::fs::write(self.vysledok.with_extension(meno), "");
        spi(2_500);
    }

    fn prehravac(&self, app: &AppHandle, okno: &WebviewWindow, t: &mut String) -> Result<(), String> {
        let c = Clovek { app, okno };
        kontrola(&c, t)?;
        self.subor(&c, t)?;
        if orchidea_stahovac::Ucet::z_prostredia().is_some() { self.siet(&c, t) } else { Ok(()) }
    }

    fn subor(&self, c: &Clovek, t: &mut String) -> Result<(), String> {
        let pusti = format!("urob: 'prehrat', co: {{ {DIELO} }}");
        c.povedz(&pusti)?;
        let _ = writeln!(t, "hrá po {} ms", c.cakaj("hra")?);
        // stránka obraz ukáže v rohu; klik na lištu dole ho dá cez celé okno, na snímke je aj ovládanie
        c.cele_okno()?;
        self.znamenie("hra");
        let (k, u) = (c.text_json("kapitoly")?, c.text_json("uvod")?);
        let _ = writeln!(t, "kapitoly {k}, úvod {u}");
        if u != r#"{"od_ms":0,"do_ms":6000}"# || c.text_json("zaver")? == "null" {
            return Err("kapitoly, úvod alebo záver nesedia".into());
        }
        c.povedz("urob: 'cela_obrazovka', ano: true")?;
        self.znamenie("cela");
        let (v, m) = (c.okno.inner_size(), c.okno.current_monitor());
        let cela = v.ok().zip(m.ok().flatten()).is_some_and(|(v, m)| v == *m.size());
        let _ = writeln!(t, "celá obrazovka: {cela}, stav {}", c.text("cela_obrazovka")?);
        let klaves_esc = "window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))";
        c.js(klaves_esc)?;
        spi(1_000);
        let esc = c.text("cela_obrazovka")? == "false" && !c.okno.is_fullscreen().unwrap_or(true);
        let _ = writeln!(t, "Esc zrušil celú obrazovku: {esc}");
        // druhé Esc zmenší obraz do rohu
        c.js(klaves_esc)?;
        self.znamenie("miesto");
        c.cele_okno()?;
        c.povedz("urob: 'posun', na_ms: 3000")?;
        spi(700);
        c.povedz("urob: 'pozastavit'")?;
        c.cakaj("pozastavene")?;
        let p = c.poloha()?;
        spi(500);
        let stoji = c.poloha()? == p && (3_000..5_000).contains(&p);
        let _ = writeln!(t, "posun a pauza: {p} ms, stojí {stoji}");
        c.povedz("urob: 'hlasitost', hodnota: 40")?;
        c.povedz("urob: 'pokracovat'")?;
        c.cakaj("hra")?;
        spi(1_500);
        let _ = writeln!(t, "stav {}\núdaje {}", c.stav()?.zapis(), c.spytaj(UDAJE)?.zapis());
        // ďalšie dielo sa pustí, kým prvé ešte hrá
        c.povedz(&pusti)?;
        c.cakaj("nacitava")?;
        let _ = writeln!(t, "prepnutie: hrá po {} ms", c.cakaj("hra")?);
        c.povedz("urob: 'zastavit'")?;
        c.cakaj("nic")?;
        // po zastavení nesmie ostať nič, čo by bralo procesor alebo obraz
        self.znamenie("koniec");
        if cela && esc && stoji { Ok(()) } else { Err("celá obrazovka, Esc alebo pauza nesedí".into()) }
    }

    /// Stanica a film z vymyslenej služby, tou istou cestou ako zo skutočnej.
    fn siet(&self, c: &Clovek, t: &mut String) -> Result<(), String> {
        let kluce = |j: &Json, pole: &str| -> Vec<String> {
            let v = j.kluc(pole).map(Json::prvky).unwrap_or_default().into_iter();
            v.filter_map(|s| s.kluc("kluc").and_then(Json::text)).collect()
        };
        let stanice = c.dockaj(r#"{"prikaz":"stanice"}"#, |j| kluce(j, "stanice").len() == 2)?;
        let filmy =
            c.dockaj(r#"{"prikaz":"vod_zoznam","druh":"film"}"#, |j| kluce(j, "polozky").len() == 1)?;
        let (s, f) = (kluce(&stanice, "stanice"), &kluce(&filmy, "polozky")[0]);
        let pusti = |druh: &str, k: &str| {
            c.povedz(&format!("urob: 'prehrat', co: {{ druh: '{druh}', kluc: '{k}' }}"))
        };

        pusti("stanica", &s[0])?;
        let _ = writeln!(t, "stanica: hrá po {} ms", c.cakaj("hra")?);
        c.cele_okno()?;
        self.znamenie("stanica");
        c.povedz("urob: 'pozastavit'")?;
        c.cakaj("pozastavene")?;
        spi(2_000);
        c.povedz("urob: 'nazivo'")?;
        spi(100);
        let _ = writeln!(t, "späť na živé: hrá po {} ms", c.cakaj("hra")?);
        for i in [1, 0, 1, 0, 1] {
            pusti("stanica", &s[i])?;
            spi(60);
        }
        let _ = writeln!(t, "prepínanie: hrá po {} ms, {}", c.cakaj("hra")?, c.text("nazov")?);
        spi(3_000);
        let _ = writeln!(t, "stav {}\núdaje {}", c.stav()?.zapis(), c.spytaj(UDAJE)?.zapis());

        pusti("film", f)?;
        c.cakaj("nacitava")?;
        let _ = writeln!(t, "film zo siete: hrá po {} ms", c.cakaj("hra")?);
        let same = c.titulky()?;
        c.povedz("urob: 'posun', na_ms: 70000")?;
        spi(100);
        let _ = writeln!(t, "posun zo siete: hrá po {} ms", c.cakaj("hra")?);
        spi(2_500);
        let _ = writeln!(t, "údaje {}", c.spytaj(UDAJE)?.zapis());
        c.povedz("urob: 'zastavit'")?;
        c.cakaj("nic")?;
        c.spytaj(r#"{"prikaz":"nastav","kluc":"titulky_kedy","hodnota":"nikdy"}"#)?;
        pusti("film", f)?;
        c.cakaj("hra")?;
        let p = c.poloha()?;
        let nikdy = c.titulky()?;
        let _ = writeln!(t, "titulky k anglickému zvuku: samy {same:?}, nikdy {nikdy:?}");
        if (same.as_deref(), nikdy) != (Some("Slovenčina"), None) {
            return Err("titulky sa nevybrali podľa nastavenia".into());
        }
        let _ = writeln!(t, "druhé pustenie filmu od {p} ms");
        c.povedz("urob: 'zastavit'")?;
        c.cakaj("nic")?;
        if !(71_000..76_000).contains(&p) {
            return Err("film nepokračuje, kde skončil".into());
        }
        serial(c, t)
    }
}

/// Dva diely po sebe; po druhom sa má prehrávanie vypnúť.
fn serial(c: &Clovek, t: &mut String) -> Result<(), String> {
    let kluc = |j: &Json| j.kluc("kluc").and_then(Json::text);
    let zoznam = c.dockaj(r#"{"prikaz":"vod_zoznam","druh":"serial"}"#, |j| {
        j.kluc("polozky").is_some_and(|v| v.prvky().len() == 1)
    })?;
    let s = zoznam.kluc("polozky").and_then(|v| kluc(v.prvky().first()?)).ok_or("seriál nemá kľúč")?;
    let detail = format!(r#"{{"prikaz":"vod_detail","kluc":"{s}"}}"#);
    let d = c.dockaj(&detail, |j| j.kluc("nacitava").and_then(Json::logicka) == Some(false))?;
    let prvy = d.kluc("serie").and_then(|v| kluc(v.prvky().first()?.kluc("diely")?.prvky().first()?));
    let prvy = prvy.ok_or("seriál nemá diely")?;
    c.povedz(&format!("urob: 'prehrat', co: {{ druh: 'diel', kluc: '{prvy}' }}"))?;
    let _ = writeln!(t, "diel: hrá po {} ms, ďalší {}", c.cakaj("hra")?, c.text_json("dalsi")?);
    c.povedz("urob: 'vypnut_o', po_dieli: true")?;
    c.povedz("urob: 'dalsi'")?;
    c.cakaj("nacitava")?;
    let _ = writeln!(t, "ďalší diel: hrá po {} ms, {}", c.cakaj("hra")?, c.text("podnazov")?);
    let (dalsi, vypnut) = (c.text_json("dalsi")?, c.text_json("vypnut_o")?);
    let _ = writeln!(t, "posledný diel: ďalší {dalsi}, vypnúť {vypnut}");
    c.povedz("urob: 'posun', na_ms: 97000")?;
    // keď dohrá, stránka prehrávač zavrie sama
    let _ = writeln!(t, "po poslednom dieli zavreté po {} ms", c.cakaj("nic")?);
    if dalsi == "null" && vypnut.contains(r#""po_dieli":true"#) {
        Ok(())
    } else {
        Err("rad dielov alebo časovač nesedí".into())
    }
}

/// Počítač v CI prehrávať vie, program sa preto nesmie ozvať; nálezy len pre Nastavenia sú v poriadku.
fn kontrola(c: &Clovek, t: &mut String) -> Result<(), String> {
    let hotova = |j: &Json| j.kluc("bezi").and_then(Json::logicka) == Some(false);
    for prikaz in [r#"{"prikaz":"kontrola"}"#, r#"{"prikaz":"kontrola","urob":"znova"}"#] {
        c.spytaj(prikaz)?;
        let k = c.dockaj(r#"{"prikaz":"kontrola"}"#, hotova)?.zapis();
        let _ = writeln!(t, "kontrola počítača {k}");
        if k.contains(r#""upozornit":true"#) {
            return Err("kontrola počítača hlási poruchu".into());
        }
    }
    Ok(())
}

const UDAJE: &str = r#"{"prikaz":"prehravac","urob":"udaje"}"#;

/// Kliká na stránke a pozerá, čo sa deje.
struct Clovek<'a> {
    app: &'a AppHandle,
    okno: &'a WebviewWindow,
}

impl Clovek<'_> {
    /// Príkaz prehrávaču tou istou cestou, akou ho pošle stránka.
    fn povedz(&self, urob: &str) -> Result<(), String> {
        self.js(&format!(
            "window.__TAURI__.core.invoke('prehravac', {{ prikaz: JSON.stringify({{ prikaz: 'prehravac', {urob} }}) }})"
        ))
    }

    /// Klik na lištu dole: obraz cez celé okno aj s ovládaním.
    fn cele_okno(&self) -> Result<(), String> {
        spi(500);
        self.js("document.querySelector('footer .co')?.click()")
    }

    fn js(&self, js: &str) -> Result<(), String> {
        self.okno.eval(js).map_err(|e| e.to_string())
    }

    fn spytaj(&self, prikaz: &str) -> Result<Json, String> {
        let p = self.app.state::<Program>();
        let o = p.pre_okno(self.app, prikaz).unwrap_or_else(|| p.hostitel.prikaz(prikaz.into()));
        let j = rozober(o.as_bytes()).map_err(|_| "neplatná odpoveď")?;
        j.kluc("ok").cloned().ok_or(o)
    }

    fn stav(&self) -> Result<Json, String> {
        self.spytaj(r#"{"prikaz":"prehravac"}"#)
    }

    fn text(&self, kluc: &str) -> Result<String, String> {
        Ok(self.stav()?.kluc(kluc).and_then(Json::text).unwrap_or_default())
    }

    fn text_json(&self, kluc: &str) -> Result<String, String> {
        Ok(self.stav()?.kluc(kluc).map(Json::zapis).unwrap_or_default())
    }

    /// Meno zapnutých titulkov.
    fn titulky(&self) -> Result<Option<String>, String> {
        let s = self.stav()?;
        let stopy = s.kluc("stopy").map(Json::prvky).unwrap_or_default().into_iter();
        let zapnute = |x: &&Json| {
            x.kluc("druh").and_then(Json::text).as_deref() == Some("titulky")
                && x.kluc("oznacena").and_then(Json::logicka) == Some(true)
        };
        Ok(stopy.filter(zapnute).find_map(|x| x.kluc("meno").and_then(Json::text)))
    }

    fn poloha(&self) -> Result<u64, String> {
        Ok(self.stav()?.kluc("poloha_ms").and_then(Json::cele).unwrap_or(0))
    }

    fn dockaj(&self, prikaz: &str, f: impl Fn(&Json) -> bool) -> Result<Json, String> {
        let od = Instant::now();
        loop {
            let j = self.spytaj(prikaz)?;
            if f(&j) {
                return Ok(j);
            }
            if od.elapsed() > CAKANIE {
                return Err(format!("nedočkal som sa: {prikaz} → {}", j.zapis()));
            }
            spi(5);
        }
    }

    /// Počká na stav prehrávača a vráti, ako dlho to trvalo.
    fn cakaj(&self, stav: &str) -> Result<u128, String> {
        let od = Instant::now();
        let sedi = |j: &Json| j.kluc("stav").and_then(Json::text).as_deref() == Some(stav);
        self.dockaj(r#"{"prikaz":"prehravac"}"#, sedi).map_err(|e| format!("čakal som na „{stav}“; {e}"))?;
        Ok(od.elapsed().as_millis())
    }
}
