//! **H117 – detail S3 hneď po OK** (vlastník 8. 12. 2026 20:23 na 02 X96: „kliknem na film a nabieha asi 1,5 sekundy
//! – musí to byť okamžitý nábeh do vnútra filmu, a poster sa tiež vo vnútri filmu/seriálu naťahuje strašne pomaly –
//! 2 sekundy“). Denník 02 \[F\]: `TV vstup (S3): kláves → obraz 2393 ms … · údaje po 2243 ms` – obraz čakal na
//! `GET /items/{id}` (a pred ním na obnovu tokenu), plagát detailu sa sťahoval znova (originál, 2,8 s v priemere),
//! hoci menší toho istého obrázka bol v RAM z karty knižnice.
//!
//! Relácia S3 (`s3.rs`) preto:
//! - **detail z pamäte hneď:** OK na karte otvorí detail bez čakania na sieť – celý detail z [`PamatDetailov`]
//!   (vopred načítaný), inak zo súhrnu karty ([`PamatSuhrnov`] – názov, rok, hodnotenie, popis, obrázky, odznaky,
//!   údaje používateľa; `DetailS3::zo_suhrnu`); polia zo servera (žánre, dĺžka, štáb, herci, verzie, stopy) doplní
//!   odpoveď servera bez zmeny zamerania (`UdalostDetailuS3::Udaje` s tým istým id). Detail mladší ako
//!   [`CERSTVY_DETAIL`] sa zo servera po OK znova nepýta;
//! - **detail vopred:** po [`POKOJ_VOPRED`] bez klávesu na karte domova či knižnice (ako náhľad menu H96) vypýta
//!   vlákno S3 detail zameranej karty do [`PamatDetailov`] (LRU, [`NAJVIAC_DETAILOV`]); to isté id najskôr po
//!   [`VOPRED_ZNOVA`], rôzne najviac jeden za [`VOPRED_ROZOSTUP`] (H497). Riadok `S3: detail vopred (id skryté) · X ms`;
//! - **plagát z RAM:** najširší plagát toho istého obrázka z RAM služby plagátov (karta knižnice či domova,
//!   `plagaty::plagat_z_ram`) ide do detailu hneď (kreslič ho zväčší); ostrejší v šírke detailu sa stiahne na
//!   pozadí a nahradí ho;
//! - riadok `S3: detail z pamäte X ms · doplnené zo servera Y ms (…)` – X od OK po nakreslený obraz, Y po údaje
//!   servera; žiadne id, názvy ani adresy.
//!
//! Poradie kariet knižnice ([`PoradieKniznice`]): obrazovka knižnice (C) dá len index zameranej karty a karty na
//! obrazovke – relácia si z prechádzajúcich strán pamätá poradie id a zameranú kartu overí voči kartám na obrazovke
//! (nezhoda = nič vopred, nikdy nesprávne id).

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use lyra_s3::{DetailPolozky, SuhrnPolozky};
use orchidea_tv::navigacia::Obdlznik;

/// Pokoj (bez klávesu) na karte, po ktorom sa vypýta detail vopred. **H497 (S4 kontroly H496):** 750 ms (bolo
/// 300 ms) – pomalý beh cez plagáty (krok za 0,3 až 0,7 s) predtým vypýtal zo servera detail každého z nich.
pub const POKOJ_VOPRED: Duration = Duration::from_millis(750);
/// **H497:** najkratší čas medzi dvoma žiadosťami vopred – aj pri zastavení na každom plagáte najviac jedna za 2 s.
pub const VOPRED_ROZOSTUP: Duration = Duration::from_secs(2);
/// Najviac detailov v RAM (detail ≈ 5–50 kB – herci, verzie so stopami).
pub const NAJVIAC_DETAILOV: usize = 16;
/// Najviac súhrnov kariet v RAM (≈ 0,5 kB; knižnica vlastníka ≈ 1000 titulov a domov).
pub const NAJVIAC_SUHRNOV: usize = 4000;
/// Detail z pamäte mladší ako toto sa po OK zo servera neobnovuje (práve prišiel).
pub const CERSTVY_DETAIL: Duration = Duration::from_secs(30);
/// Detail vopred pre to isté id najskôr po tomto čase (aj keď ho LRU medzitým vytlačilo).
pub const VOPRED_ZNOVA: Duration = Duration::from_secs(120);
/// Koľko posledných žiadostí vopred si relácia pamätá (proti opakovaniu pri pohybe tam a späť).
const NAJVIAC_VOPRED: usize = 32;

/// Detaily položiek v RAM (LRU – posledný použitý vpredu) s časom prijatia.
#[derive(Debug, Default)]
pub struct PamatDetailov {
    v: VecDeque<(Instant, DetailPolozky)>,
}

impl PamatDetailov {
    /// Vloží (nahradí) detail – najnovší vpredu; nad [`NAJVIAC_DETAILOV`] ide preč najdlhšie nepoužitý.
    pub fn vloz(&mut self, d: DetailPolozky) {
        self.v.retain(|(_, x)| x.suhrn.id != d.suhrn.id);
        self.v.push_front((Instant::now(), d));
        self.v.truncate(NAJVIAC_DETAILOV);
    }

    /// Detail a jeho vek (použitý = dopredu).
    pub fn najdi(&mut self, id: &str) -> Option<(Duration, DetailPolozky)> {
        let i = self.v.iter().position(|(_, d)| d.suhrn.id == id)?;
        let x = self.v.remove(i)?;
        let r = (x.0.elapsed(), x.1.clone());
        self.v.push_front(x);
        Some(r)
    }

    /// **H190 D1:** stav Obľúbených titulu `id` potvrdený serverom – detail v pamäti ostáva platný s novým stavom.
    pub fn nastav_oblubene(&mut self, id: &str, oblubene: bool) {
        for (_, d) in self.v.iter_mut().filter(|(_, d)| d.suhrn.id == id) {
            d.suhrn.pouzivatel.oblubene = oblubene;
        }
    }

    /// **H207:** titul `id` pridaný do vlastného zoznamu `zoznam` (`v`) či z neho odobratý – detail v pamäti ostáva
    /// platný s novým stavom (okno Pridať do zoznamu ukáže ✓ správne aj z pamäte).
    pub fn nastav_zoznam(&mut self, id: &str, zoznam: &str, v: bool) {
        for (_, d) in self.v.iter_mut().filter(|(_, d)| d.suhrn.id == id) {
            let z = &mut d.suhrn.pouzivatel.zoznamy;
            z.retain(|x| x != zoznam);
            if v {
                z.push(zoznam.to_string());
            }
        }
    }

    /// **H207 (nález H209 D1):** detail titulu `id` preč z pamäte (zmena zoznamu zlyhala – stav potvrdený serverom
    /// sa pri ďalšom otvorení načíta znova, nie odhadne).
    pub fn zabudni_titul(&mut self, id: &str) {
        self.v.retain(|(_, d)| d.suhrn.id != id);
    }

    /// Vek detailu v pamäti (bez zmeny poradia).
    pub fn vek(&self, id: &str) -> Option<Duration> {
        self.v.iter().find(|(_, d)| d.suhrn.id == id).map(|(t, _)| t.elapsed())
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.v.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.v.is_empty()
    }

    /// Všetko preč (odhlásenie, iný server).
    pub fn zabudni(&mut self) {
        self.v.clear();
    }
}

/// Súhrny kariet (domov, knižnica, Moje zoznamy, diely) podľa id – najstarší vložený ide preč nad
/// [`NAJVIAC_SUHRNOV`].
#[derive(Debug, Default)]
pub struct PamatSuhrnov {
    mapa: HashMap<String, SuhrnPolozky>,
    poradie: VecDeque<String>,
}

impl PamatSuhrnov {
    /// Vloží (aktualizuje) súhrn.
    pub fn vloz(&mut self, s: &SuhrnPolozky) {
        if s.id.is_empty() {
            return;
        }
        if let Some(x) = self.mapa.get_mut(&s.id) {
            if x != s {
                *x = s.clone();
            }
            return;
        }
        self.mapa.insert(s.id.clone(), s.clone());
        self.poradie.push_back(s.id.clone());
        while self.poradie.len() > NAJVIAC_SUHRNOV {
            if let Some(stary) = self.poradie.pop_front() {
                self.mapa.remove(&stary);
            }
        }
    }

    pub fn vloz_vsetky<'a>(&mut self, s: impl IntoIterator<Item = &'a SuhrnPolozky>) {
        for x in s {
            self.vloz(x);
        }
    }

    pub fn najdi(&self, id: &str) -> Option<&SuhrnPolozky> {
        self.mapa.get(id)
    }

    /// **H478:** všetky súhrny (predchádzajúci diel seriálu – `s3::predosly_diel`).
    pub fn vsetky(&self) -> impl Iterator<Item = &SuhrnPolozky> {
        self.mapa.values()
    }

    /// **H190 D1:** stav Obľúbených titulu `id` potvrdený serverom.
    pub fn nastav_oblubene(&mut self, id: &str, oblubene: bool) {
        if let Some(s) = self.mapa.get_mut(id) {
            s.pouzivatel.oblubene = oblubene;
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.mapa.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.mapa.is_empty()
    }

    pub fn zabudni(&mut self) {
        self.mapa.clear();
        self.poradie.clear();
    }
}

/// Pamäť detailov a súhrnov – spoločná pre relácie S3 procesu TV (ďalšie otvorenie S3 ju má), v skúškach vlastná.
#[derive(Debug, Default)]
pub struct PamatDetailuS3 {
    pub detaily: PamatDetailov,
    pub suhrny: PamatSuhrnov,
}

/// Zdieľaná pamäť detailov ([`spolocna`]).
pub type ZdielanaPamat = Arc<Mutex<PamatDetailuS3>>;

/// Pamäť detailov procesu TV (jedna – relácie S3 za sebou).
pub fn spolocna() -> ZdielanaPamat {
    static P: std::sync::OnceLock<ZdielanaPamat> = std::sync::OnceLock::new();
    P.get_or_init(Default::default).clone()
}

/// Zámok pamäte (otrávený zámok nevadí – len vyrovnávacia pamäť).
pub fn zamkni(p: &ZdielanaPamat) -> MutexGuard<'_, PamatDetailuS3> {
    p.lock().unwrap_or_else(|e| e.into_inner())
}

/// Poradie id kariet knižnice podľa strán, ktoré prešli reláciou (prvá strana nanovo, ďalšie pripojené bez
/// opakovania – ako `KniznicaS3`).
#[derive(Debug, Default)]
pub struct PoradieKniznice {
    ids: Vec<String>,
    index: HashMap<String, usize>,
}

impl PoradieKniznice {
    /// Strana knižnice: prvá (`prva`) poradie začne nanovo.
    pub fn strana(&mut self, prva: bool, polozky: &[SuhrnPolozky]) {
        if prva {
            self.ids.clear();
            self.index.clear();
        }
        for p in polozky {
            if !self.index.contains_key(&p.id) {
                self.index.insert(p.id.clone(), self.ids.len());
                self.ids.push(p.id.clone());
            }
        }
    }

    /// Id zameranej karty `i` (index v knižnici s `pocet` kartami), overené voči kartám na obrazovke (`viditelne` –
    /// id v poradí od prvej viditeľnej). Nezhoda (iná knižnica, iné strany) → `None`.
    pub fn zamerana<'a>(
        &self,
        viditelne: &'a [(String, Obdlznik)],
        i: usize,
        pocet: usize,
    ) -> Option<&'a str> {
        if pocet != self.ids.len() {
            return None;
        }
        let od = *self.index.get(&viditelne.first()?.0)?;
        let zhoda = viditelne.iter().enumerate().all(|(j, (id, _))| self.ids.get(od + j) == Some(id));
        if !zhoda {
            return None;
        }
        viditelne.get(i.checked_sub(od)?).map(|(id, _)| id.as_str())
    }
}

/// Posledné žiadosti vopred (id, kedy) – to isté id najskôr po [`VOPRED_ZNOVA`].
#[derive(Debug, Default)]
pub struct ZiadostiVopred {
    v: VecDeque<(String, Instant)>,
}

impl ZiadostiVopred {
    /// **H497:** kedy sa smie vypýtať detail karty zameranej `teraz` – po pokoji a rozostupe od poslednej žiadosti.
    pub fn termin(&self, teraz: Instant) -> Instant {
        let po_pokoji = teraz + POKOJ_VOPRED;
        self.v.front().map_or(po_pokoji, |(_, t)| po_pokoji.max(*t + VOPRED_ROZOSTUP))
    }

    /// Smie sa `id` vypýtať vopred (naposledy pred viac ako [`VOPRED_ZNOVA`] alebo nikdy)? Ak áno, zapamätá si ho.
    pub fn smie(&mut self, id: &str, teraz: Instant) -> bool {
        if self.v.iter().any(|(x, t)| x == id && teraz.saturating_duration_since(*t) < VOPRED_ZNOVA) {
            return false;
        }
        self.v.retain(|(x, _)| x != id);
        self.v.push_front((id.to_string(), teraz));
        self.v.truncate(NAJVIAC_VOPRED);
        true
    }
}

/// Plagát z RAM služby plagátov podľa cesty obrázka servera a kľúča titulu (`plagaty::plagat_z_ram`; skúšky vlastný).
pub type PlagatZRam = fn(&str, Option<&str>) -> Option<orchidea_tv::s3::Plagat>;

/// Stav relácie S3 pre detail hneď (H117) – jedno pole relácie.
pub struct DetailHned {
    /// pamäť detailov a súhrnov (v prevádzke [`spolocna`])
    pub pamat: ZdielanaPamat,
    /// poradie kariet knižnice (zameraná karta → id)
    pub poradie: PoradieKniznice,
    /// detail vopred čakajúci na pokoj: (id, termín)
    pub vopred: Option<(String, Instant)>,
    pub ziadosti_vopred: ZiadostiVopred,
    /// detaily otvorené z pamäte, ktoré čakajú na doplnenie zo servera (id v poradí žiadostí)
    pub doplnenie: Vec<String>,
    pub meranie: Option<MeranieDetailu>,
    /// plagát z RAM bol užší – ostrejší v šírke detailu sa ešte pýta (žiadosť obrazovky)
    pub ostry_plagat: Option<orchidea_tv::s3::ZiadostObrazka>,
    pub plagat_z_ram: PlagatZRam,
    /// verzia obrazovky pred práve spracúvaným klávesom (H62: OK obraz na televízore nezmenil – do zásobníka s ním)
    pub verzia_pred_klucom: Option<u64>,
    /// **H497:** detail na ceste zo servera – ďalšie OK ho nepýta znova
    pub ziadany: crate::s3::ovladanie::ZiadanyDetail,
}

impl Default for DetailHned {
    fn default() -> Self {
        DetailHned {
            pamat: Default::default(),
            poradie: PoradieKniznice::default(),
            vopred: None,
            ziadosti_vopred: ZiadostiVopred::default(),
            doplnenie: Vec::new(),
            meranie: None,
            ostry_plagat: None,
            plagat_z_ram: crate::plagaty::plagat_z_ram,
            verzia_pred_klucom: None,
            ziadany: Default::default(),
        }
    }
}

impl std::fmt::Debug for DetailHned {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "DetailHned(vopred {}, doplnenie {}, meranie {})",
            self.vopred.is_some(),
            self.doplnenie.len(),
            self.meranie.is_some()
        )
    }
}

/// Odkiaľ prišiel detail ukázaný po OK.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZdrojDetailu {
    /// celý detail vopred (alebo z predošlého otvorenia)
    Vopred,
    /// len súhrn karty – polia zo servera prídu
    Suhrn,
}

impl ZdrojDetailu {
    fn text(self) -> &'static str {
        match self {
            ZdrojDetailu::Vopred => "vopred",
            ZdrojDetailu::Suhrn => "zo súhrnu karty",
        }
    }
}

/// Meranie detailu z pamäte: od OK po nakreslený obraz a po údaje servera.
#[derive(Debug, Clone, PartialEq)]
pub struct MeranieDetailu {
    pub id: String,
    pub od: Instant,
    pub zdroj: ZdrojDetailu,
    /// ms od OK po nakreslený obraz detailu
    pub obraz_ms: Option<u128>,
    /// údaje servera: `Ok((ms, zmena))`, `Err(druh chyby)`; `None` = ešte neprišli
    pub doplnene: Option<Result<(u128, bool), &'static str>>,
    /// zo servera sa nepýtal (detail čerstvý)
    pub bez_servera: bool,
    /// plagát hneď z RAM
    pub plagat_z_ram: bool,
}

impl MeranieDetailu {
    pub fn nove(id: &str, zdroj: ZdrojDetailu, bez_servera: bool, plagat_z_ram: bool) -> MeranieDetailu {
        MeranieDetailu {
            id: id.to_string(),
            od: Instant::now(),
            zdroj,
            obraz_ms: None,
            doplnene: None,
            bez_servera,
            plagat_z_ram,
        }
    }

    /// Riadok do záznamu, keď je známe všetko (obraz aj údaje servera, alebo obraz bez otázky na server); id skryté.
    pub fn riadok(&self) -> Option<String> {
        let x = self.obraz_ms?;
        let plagat = if self.plagat_z_ram { ", plagát z RAM" } else { "" };
        let z = self.zdroj.text();
        if self.bez_servera {
            return Some(format!("S3: detail z pamäte {x} ms · bez otázky na server ({z}{plagat})"));
        }
        Some(match self.doplnene? {
            Ok((y, zmena)) => format!(
                "S3: detail z pamäte {x} ms · doplnené zo servera {y} ms ({z}, {}{plagat})",
                if zmena { "zmena" } else { "bez zmeny" }
            ),
            Err(d) => format!("S3: detail z pamäte {x} ms · doplnenie zo servera zlyhalo ({d}; {z}{plagat})"),
        })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H497 (S4):** beh cez 30 plagátov s krokom do 0,7 s vypýta vopred len titul, na ktorom človek zastal (predtým
    /// s krokom nad 0,3 s každý z 30); aj pri zastavení na každom najviac jeden za 2 s.
    #[test]
    fn h497_beh_cez_30_plagatov() {
        let t0 = Instant::now();
        let ziadosti = |krok_ms: u64| {
            let (mut z, mut n) = (ZiadostiVopred::default(), 0);
            for i in 0..30u64 {
                let t = t0 + Duration::from_millis(i * krok_ms);
                let dalsi = t + Duration::from_millis(if i == 29 { 60_000 } else { krok_ms });
                let termin = z.termin(t);
                if termin < dalsi && z.smie(&format!("k{i}"), termin) {
                    n += 1;
                }
            }
            n
        };
        for krok in [60, 125, 300, 500, 700] {
            assert_eq!(ziadosti(krok), 1, "krok {krok} ms");
        }
        assert!(ziadosti(1000) <= 16, "{}", ziadosti(1000));
        assert_eq!(ziadosti(3000), 30, "pokojné prezeranie – detail pripravený");
    }

    fn suhrn(id: &str) -> SuhrnPolozky {
        let mut s =
            lyra_s3::typy::rozober_suhrn(&orchidea_media::json::rozober(b"{\"id\":\"x\"}").unwrap()).unwrap();
        s.id = id.into();
        s
    }

    #[test]
    fn pamat_detailov_lru() {
        let mut p = PamatDetailov::default();
        for i in 0..NAJVIAC_DETAILOV + 2 {
            p.vloz(DetailPolozky::zo_suhrnu(suhrn(&format!("d{i}"))));
        }
        assert_eq!(p.len(), NAJVIAC_DETAILOV);
        assert!(p.najdi("d0").is_none() && p.najdi("d1").is_none(), "najstaršie preč");
        assert!(p.najdi("d2").is_some());
        // d2 použitý – ďalší nový vytlačí d3, nie d2
        p.vloz(DetailPolozky::zo_suhrnu(suhrn("n")));
        assert!(p.vek("d2").is_some() && p.vek("d3").is_none());
        // nahradenie toho istého id
        let mut d = DetailPolozky::zo_suhrnu(suhrn("n"));
        d.dlzka_min = Some(90);
        p.vloz(d);
        assert_eq!(p.len(), NAJVIAC_DETAILOV);
        assert_eq!(p.najdi("n").unwrap().1.dlzka_min, Some(90));
        p.zabudni();
        assert!(p.is_empty());
    }

    #[test]
    fn pamat_suhrnov_obmedzena() {
        let mut p = PamatSuhrnov::default();
        for i in 0..NAJVIAC_SUHRNOV + 5 {
            p.vloz(&suhrn(&format!("s{i}")));
        }
        assert_eq!(p.len(), NAJVIAC_SUHRNOV);
        assert!(!p.is_empty());
        assert!(p.najdi("s4").is_none() && p.najdi("s5").is_some());
        let mut s = suhrn("s5");
        s.nazov = "Nový".into();
        p.vloz(&s);
        assert_eq!(p.najdi("s5").unwrap().nazov, "Nový");
        p.vloz(&suhrn(""));
        assert_eq!(p.len(), NAJVIAC_SUHRNOV, "bez id nie");
    }

    #[test]
    fn poradie_kniznice_overene_kartami_na_obrazovke() {
        let o = Obdlznik::novy(0.0, 0.0, 1.0, 1.0);
        let mut p = PoradieKniznice::default();
        let strana = |r: std::ops::Range<usize>| r.map(|i| suhrn(&format!("k{i}"))).collect::<Vec<_>>();
        p.strana(true, &strana(0..6));
        p.strana(false, &strana(4..10));
        let vid = |r: std::ops::Range<usize>| r.map(|i| (format!("k{i}"), o)).collect::<Vec<_>>();
        // prvá viditeľná karta 3 (posun o rad po 3) – zameraná 5
        assert_eq!(p.zamerana(&vid(3..9), 5, 10), Some("k5"));
        assert_eq!(p.zamerana(&vid(3..9), 2, 10), None, "mimo obrazovky");
        assert_eq!(p.zamerana(&vid(3..9), 9, 10), None);
        assert_eq!(p.zamerana(&vid(3..9), 5, 11), None, "iný počet – iná knižnica");
        let ina: Vec<_> = ["k3", "x", "k5"].iter().map(|i| (i.to_string(), o)).collect();
        assert_eq!(p.zamerana(&ina, 3, 10), None, "nezhoda poradia");
        assert_eq!(p.zamerana(&[], 0, 10), None);
        p.strana(true, &strana(20..22));
        assert_eq!(p.zamerana(&vid(20..22), 1, 2), Some("k21"), "prvá strana nanovo");
    }

    #[test]
    fn vopred_raz_za_cas() {
        let mut z = ZiadostiVopred::default();
        let t = Instant::now();
        assert!(z.smie("a", t) && !z.smie("a", t + Duration::from_secs(5)) && z.smie("b", t));
        assert!(z.smie("a", t + VOPRED_ZNOVA));
    }

    #[test]
    fn riadok_merania_bez_id() {
        let mut m = MeranieDetailu::nove("tajne-id", ZdrojDetailu::Suhrn, false, true);
        assert_eq!(m.riadok(), None);
        m.obraz_ms = Some(120);
        assert_eq!(m.riadok(), None, "čaká na server");
        m.doplnene = Some(Ok((480, true)));
        let r = m.riadok().unwrap();
        assert_eq!(
            r,
            "S3: detail z pamäte 120 ms · doplnené zo servera 480 ms (zo súhrnu karty, zmena, plagát z RAM)"
        );
        m.doplnene = Some(Err("sieť nedostupná"));
        assert!(m.riadok().unwrap().contains("doplnenie zo servera zlyhalo (sieť nedostupná"));
        let m = MeranieDetailu {
            obraz_ms: Some(80),
            ..MeranieDetailu::nove("x", ZdrojDetailu::Vopred, true, false)
        };
        assert_eq!(m.riadok().unwrap(), "S3: detail z pamäte 80 ms · bez otázky na server (vopred)");
        assert!(!format!("{:?}", m.riadok()).contains("tajne"));
    }
}
