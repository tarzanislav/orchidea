//! **H328 – postupné nasadenie aktualizácie krabičiek** (mapa rizík H326, bod 4).
//!
//! Do H328 ponúkol zberač novú verziu všetkým krabičkám naraz – chybná verzia bola do ~12 minút na každom
//! televízore v domácnosti. Teraz ide nová verzia najprv na **jednu skúšobnú krabičku** a ostatné ju dostanú, až
//! keď na nej naozaj funguje:
//!
//! 1. **Skúšobná krabička** je prvá krabička z `poradie`, ktorá sa na verziu opýta. Ďalšia v poradí ňou smie byť,
//!    len keď sa všetky pred ňou aspoň `nahrada_min` neozvali (sú vypnuté). Krabička mimo poradia (02 pri
//!    televízore) skúšobnou nie je nikdy.
//! 2. **Ostatné čakajú**, kým skúšobná krabička: beží na novej verzii, verziu potvrdila (KLÍČ ju potvrdí až po
//!    posudku zdravia – H328, `klic/src/zdravie_verzie.rs`), **dokončila samomeranie** (HOTOVÉ) a odvtedy prešlo
//!    `cakanie_min` minút **bez chyby** (pád Domova, panika vlákna, neohlásený alebo riadený reštart) a stále sa
//!    ozýva. Chyba počíta čas odznova.
//! 3. **Zastavenie:** keď skúšobná krabička verziu vráti (nezdravá, zlyhala, alebo zrazu beží inú verziu),
//!    **verzia sa už neponúkne nikomu** – až ďalšia verzia začne odznova.
//! 4. **Poistka `najneskor_h`:** keď verziu tak dlho **nikto ani nezačal skúšať** (všetky krabičky z poradia sú
//!    vypnuté), dostanú ju všetky ako pred H328 – aby oprava neostala ležať navždy. Keď ju skúšobná krabička už
//!    stiahla, poistka neplatí (krabička, ktorá sa po aktualizácii neozve, je práve ten prípad, pred ktorým
//!    nasadenie chráni).
//!
//! **Nastavenie** je súbor `usr/share/orchidea/nasadenie.txt` v balíku (v repozitári `sklenik/nasadenie.txt`) –
//! mení sa commitom ako kód a platí pre verziu, s ktorou prišiel. Na karte servera ho môže prebiť miestny súbor
//! `_aktualizacia/NASADENIE.TXT` (rovnaký tvar; navyše `uvolnit=<verzia>` – túto verziu hneď všetkým). Bez súboru
//! je postupné nasadenie **vypnuté** (správanie ako pred H328).
//!
//! Stav (ktorá krabička skúša, odkedy, čo už splnila) je v `_aktualizacia/.nasadenie.txt` – prežije reštart
//! servera (server sa aktualizuje tým istým balíkom a patrí medzi „ostatné“).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Nastavenie v balíku krabičiek (relatívna cesta v priečinku balíka).
pub const SUBOR_V_BALIKU: &str = "usr/share/orchidea/nasadenie.txt";
/// Miestne nastavenie na karte servera (v `_aktualizacia`) – prebije nastavenie z balíka.
pub const SUBOR_MIESTNY: &str = "NASADENIE.TXT";
/// Stav nasadenia (v `_aktualizacia`).
pub const SUBOR_STAVU: &str = ".nasadenie.txt";

/// Nastavenie postupného nasadenia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nastavenie {
    /// `postupne=ano` – zapnuté. Vypnuté = všetky krabičky naraz (ako pred H328).
    pub postupne: bool,
    /// Čísla krabičiek, ktoré smú byť skúšobné, v poradí (`poradie=01 05 06`).
    pub poradie: Vec<String>,
    /// Minúty bez chyby na skúšobnej krabičke, kým verziu dostanú ostatné (`cakanie_min=60`).
    pub cakanie_min: u64,
    /// Po koľkých minútach ticha krabičky v poradí smie byť skúšobnou ďalšia (`nahrada_min=30`).
    pub nahrada_min: u64,
    /// Po koľkých hodinách dostanú verziu všetky, keď ju nikto nezačal skúšať; 0 = nikdy (`najneskor_h=12`).
    pub najneskor_h: u64,
    /// Miestny súbor: túto verziu hneď všetkým (`uvolnit=<verzia>`).
    pub uvolnit: Option<String>,
}

impl Default for Nastavenie {
    fn default() -> Nastavenie {
        Nastavenie {
            postupne: false,
            poradie: Vec::new(),
            cakanie_min: 60,
            nahrada_min: 30,
            najneskor_h: 12,
            uvolnit: None,
        }
    }
}

/// Číslo krabičky z mena priečinka („02 X96 Max Plus (…)“ → „02“); bez čísla prázdne.
pub fn cislo(kto: &str) -> &str {
    let c = kto.split_whitespace().next().unwrap_or("");
    if !c.is_empty() && c.len() <= 4 && c.bytes().all(|b| b.is_ascii_digit()) { c } else { "" }
}

impl Nastavenie {
    /// Načíta riadky `kľúč=hodnota` do `self` (neznáme a neplatné riadky nechá tak – platí predošlá hodnota).
    /// Čakanie má dolnú hranicu 10 min a hornú 7 dní, náhrada 10 min až 1 deň, poistka najviac 30 dní.
    pub fn dopln(&mut self, text: &str) {
        for r in text.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
            let Some((k, h)) = r.split_once('=') else { continue };
            let (k, h) = (k.trim(), h.trim());
            let cislo_v = |od: u64, po: u64| h.parse::<u64>().ok().map(|x| x.clamp(od, po));
            match k {
                "postupne" => match h {
                    "ano" => self.postupne = true,
                    "nie" => self.postupne = false,
                    _ => {}
                },
                "poradie" => {
                    let p: Vec<String> = h
                        .split(|c: char| c.is_whitespace() || c == ',')
                        .filter(|c| !c.is_empty() && cislo(c) == *c)
                        .map(String::from)
                        .collect();
                    self.poradie = p;
                }
                "cakanie_min" => self.cakanie_min = cislo_v(10, 7 * 24 * 60).unwrap_or(self.cakanie_min),
                "nahrada_min" => self.nahrada_min = cislo_v(10, 24 * 60).unwrap_or(self.nahrada_min),
                "najneskor_h" => self.najneskor_h = cislo_v(0, 30 * 24).unwrap_or(self.najneskor_h),
                "uvolnit" => {
                    self.uvolnit =
                        Some(h.to_string()).filter(|v| sklenik_korene::aktualizacia::platna_verzia(v))
                }
                _ => {}
            }
        }
    }

    /// Nastavenie z balíka a miestneho súboru (miestny prebije; `uvolnit` berie len z miestneho).
    pub fn z_textov(balik: Option<&str>, miestne: Option<&str>) -> Nastavenie {
        let mut n = Nastavenie::default();
        if let Some(t) = balik {
            n.dopln(t);
            n.uvolnit = None;
        }
        if let Some(t) = miestne {
            n.dopln(t);
        }
        // zapnuté bez jedinej skúšobnej krabičky by verziu nedalo nikomu – to nie je nasadenie, ale chyba súboru
        if n.poradie.is_empty() {
            n.postupne = false;
        }
        n
    }
}

/// Stav nasadenia jednej verzie.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stav {
    pub verzia: String,
    /// Odkedy zberač verziu pozná (sekundy od 1970).
    pub od: u64,
    /// Číslo skúšobnej krabičky.
    pub skusobna: Option<String>,
    /// Skúšobná krabička začala verziu sťahovať.
    pub stiahla_od: Option<u64>,
    /// Skúšobná krabička prvý raz poslala správu z novej verzie.
    pub bezi_od: Option<u64>,
    /// KLÍČ skúšobnej krabičky verziu potvrdil.
    pub potvrdena: bool,
    /// Samomeranie skúšobnej krabičky na novej verzii dobehlo (HOTOVÉ).
    pub hotove: bool,
    /// Odkedy je skúšobná krabička bez chyby (začiatok behu alebo posledná chyba).
    pub cisty_od: Option<u64>,
    /// Počet chýb na skúšobnej krabičke.
    pub chyb: u32,
    /// Verziu smú dostať všetky krabičky.
    pub uvolnena: bool,
    /// Verzia sa už neponúkne nikomu – dôvod.
    pub zastavena: Option<String>,
}

impl Stav {
    fn do_textu(&self) -> String {
        let c = |x: Option<u64>| x.map_or(String::new(), |x| x.to_string());
        format!(
            "# ORCHIDEA – stav postupného nasadenia (H328). Nemeniť ručne; zmazanie = nasadenie verzie odznova.\n\
             verzia={}\nod={}\nskusobna={}\nstiahla_od={}\nbezi_od={}\npotvrdena={}\nhotove={}\ncisty_od={}\n\
             chyb={}\nuvolnena={}\nzastavena={}\n",
            self.verzia,
            self.od,
            self.skusobna.as_deref().unwrap_or(""),
            c(self.stiahla_od),
            c(self.bezi_od),
            u8::from(self.potvrdena),
            u8::from(self.hotove),
            c(self.cisty_od),
            self.chyb,
            u8::from(self.uvolnena),
            self.zastavena.as_deref().unwrap_or("")
        )
    }

    fn z_textu(t: &str) -> Option<Stav> {
        let mut s = Stav::default();
        for r in t.lines() {
            let Some((k, h)) = r.split_once('=') else { continue };
            let h = h.trim();
            let c = || h.parse::<u64>().ok();
            match k {
                "verzia" => s.verzia = h.to_string(),
                "od" => s.od = c()?,
                "skusobna" => s.skusobna = Some(h.to_string()).filter(|x| cislo(x) == x.as_str()),
                "stiahla_od" => s.stiahla_od = c(),
                "bezi_od" => s.bezi_od = c(),
                "potvrdena" => s.potvrdena = h == "1",
                "hotove" => s.hotove = h == "1",
                "cisty_od" => s.cisty_od = c(),
                "chyb" => s.chyb = h.parse().unwrap_or(0),
                "uvolnena" => s.uvolnena = h == "1",
                "zastavena" => s.zastavena = Some(h.to_string()).filter(|x| !x.is_empty()),
                _ => {}
            }
        }
        sklenik_korene::aktualizacia::platna_verzia(&s.verzia).then_some(s)
    }
}

/// Odpoveď na otázku krabičky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rozhodnutie {
    /// Verziu ponúknuť.
    Ponuknut,
    /// Zatiaľ neponúknuť – dôvod (do denníka raz).
    Cakat(String),
}

/// Hlásenie KLÍČA, že skúšanú verziu vracia (posudok zdravia H328 aj Hýfa H317).
pub const ZNAK_NEZDRAVEJ: &str = "nie je zdravá";
/// Hlásenia krabičky, ktoré sú na skúšobnej krabičke chybou (hodina bez chyby sa počíta odznova).
const ZNAKY_CHYBY: [&str; 4] =
    ["PANIKA_VLAKNA", "TV (A8): Domov skončil n=", "riadený reštart krabičky", ZNAK_NEOHLASENEHO_STARTU];
/// Text zberača o štarte krabičky bez ohláseného reštartu (`spojenia::Spojenia::start`).
pub const ZNAK_NEOHLASENEHO_STARTU: &str = "bez ohláseného reštartu";

/// Postupné nasadenie – stav v pamäti a na karte.
#[derive(Debug)]
pub struct Nasadenie {
    /// Priečinok `_aktualizacia`.
    koren: PathBuf,
    stav: Mutex<Option<Stav>>,
    /// Posledná správa každej krabičky (číslo → sekundy od 1970).
    ozvali_sa: Mutex<HashMap<String, u64>>,
    /// Odkedy beží tento zberač (po štarte ešte nevie, kto je vypnutý).
    start: u64,
}

pub fn teraz_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs())
}

impl Nasadenie {
    /// `koren` = priečinok `_aktualizacia`; `start` = teraz (sekundy od 1970).
    pub fn novy(koren: &Path, start: u64) -> Nasadenie {
        let stav = std::fs::read_to_string(koren.join(SUBOR_STAVU)).ok().and_then(|t| Stav::z_textu(&t));
        Nasadenie {
            koren: koren.to_path_buf(),
            stav: Mutex::new(stav),
            ozvali_sa: Mutex::new(HashMap::new()),
            start,
        }
    }

    fn zamkni(&self) -> std::sync::MutexGuard<'_, Option<Stav>> {
        self.stav.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn uloz(&self, s: &Stav) {
        // najprv vedľa, potom premenovanie – výpadok napájania nenechá polovičný súbor
        let novy = self.koren.join(format!("{SUBOR_STAVU}.novy"));
        if std::fs::create_dir_all(&self.koren).is_ok() && std::fs::write(&novy, s.do_textu()).is_ok() {
            let _ = std::fs::rename(&novy, self.koren.join(SUBOR_STAVU));
        }
    }

    /// Nastavenie pre balík v priečinku `balik` (z balíka + miestny súbor servera).
    pub fn nastavenie(&self, balik: &Path) -> Nastavenie {
        let z_balika =
            std::fs::read_to_string(SUBOR_V_BALIKU.split('/').fold(balik.to_path_buf(), |p, k| p.join(k)))
                .ok();
        let miestne = std::fs::read_to_string(self.koren.join(SUBOR_MIESTNY)).ok();
        Nastavenie::z_textov(z_balika.as_deref(), miestne.as_deref())
    }

    /// Stav nasadenia (skúšky).
    #[cfg(test)]
    pub fn stav(&self) -> Option<Stav> {
        self.zamkni().clone()
    }

    /// Krabička `kto` sa pýta na verziu `nova` (balík je novší ako to, čo spúšťa). Vráti rozhodnutie a riadky do
    /// denníka (zmeny stavu – každá raz).
    pub fn otazka(&self, n: &Nastavenie, kto: &str, nova: &str, teraz: u64) -> (Rozhodnutie, Vec<String>) {
        let mut riadky = Vec::new();
        if !n.postupne {
            return (Rozhodnutie::Ponuknut, riadky);
        }
        let ozvali_sa = self.ozvali_sa.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut g = self.zamkni();
        if g.as_ref().is_none_or(|s| s.verzia != nova) {
            *g = Some(Stav { verzia: nova.to_string(), od: teraz, ..Stav::default() });
            riadky.push(format!(
                "nasadenie {nova} (H328): nová verzia – najprv jedna skúšobná krabička (poradie {}), ostatné po jej \
                 samomeraní a {} min bez chyby",
                n.poradie.join(", "),
                n.cakanie_min
            ));
        }
        let Some(s) = g.as_mut() else { return (Rozhodnutie::Ponuknut, riadky) };
        let pred = s.clone();
        let r = rozhodni(s, n, cislo(kto), &ozvali_sa, self.start, teraz, &mut riadky);
        if *s != pred {
            self.uloz(s);
        }
        (r, riadky)
    }

    /// Správa od krabičky `kto`, ktorá spúšťa `verzia` (každý rámec). Vráti riadky do denníka.
    pub fn sprava(&self, kto: &str, verzia: &str, teraz: u64) -> Vec<String> {
        let c = cislo(kto);
        if c.is_empty() {
            return Vec::new();
        }
        self.ozvali_sa.lock().unwrap_or_else(|e| e.into_inner()).insert(c.to_string(), teraz);
        let mut riadky = Vec::new();
        let mut g = self.zamkni();
        let Some(s) = g.as_mut().filter(|s| s.skusobna.as_deref() == Some(c) && s.zastavena.is_none()) else {
            return riadky;
        };
        if verzia.is_empty() {
            return riadky;
        }
        if verzia == s.verzia {
            if s.bezi_od.is_none() {
                s.bezi_od = Some(teraz);
                s.cisty_od = Some(teraz);
                riadky.push(format!(
                    "nasadenie {} (H328): skúšobná krabička {c} beží na novej verzii – čaká sa na potvrdenie, \
                     samomeranie a čas bez chyby",
                    s.verzia
                ));
                self.uloz(s);
            }
        } else if s.bezi_od.is_some() && !s.uvolnena {
            // bežala na novej verzii a zrazu beží inú – štartér ju vrátil (2 nepotvrdené pokusy, posudok zdravia)
            s.zastavena = Some(format!("skúšobná krabička {c} sa vrátila na verziu {verzia}"));
            riadky.push(format!(
                "nasadenie {} (H328): ZASTAVENÉ – skúšobná krabička {c} sa vrátila na verziu {verzia}; ostatné \
                 krabičky túto verziu nedostanú",
                s.verzia
            ));
            self.uloz(s);
        }
        riadky
    }

    /// Skúšobná krabička začala sťahovať verziu `nova` (prvý kus KLÍČA).
    pub fn stahuje(&self, kto: &str, nova: &str, teraz: u64) {
        let mut g = self.zamkni();
        if let Some(s) = g.as_mut()
            && s.verzia == nova
            && s.skusobna.as_deref() == Some(cislo(kto))
            && s.stiahla_od.is_none()
        {
            s.stiahla_od = Some(teraz);
            self.uloz(s);
        }
    }

    /// Hlásenie krabičky `kto` (text pre zberač). Vráti riadky do denníka.
    pub fn hlasenie(&self, kto: &str, text: &str, teraz: u64) -> Vec<String> {
        let c = cislo(kto);
        let mut riadky = Vec::new();
        let mut g = self.zamkni();
        let Some(s) =
            g.as_mut().filter(|s| !c.is_empty() && s.skusobna.as_deref() == Some(c) && s.zastavena.is_none())
        else {
            return riadky;
        };
        let pred = s.clone();
        let o_verzii = text.contains(&s.verzia);
        if o_verzii && (text.contains(ZNAK_NEZDRAVEJ) || text.contains("co=navrat_verzie")) && !s.uvolnena {
            s.zastavena = Some(format!("skúšobná krabička {c} verziu vrátila ako nezdravú"));
            riadky.push(format!(
                "nasadenie {} (H328): ZASTAVENÉ – skúšobná krabička {c} hlási: {text}; ostatné krabičky túto \
                 verziu nedostanú",
                s.verzia
            ));
        } else if text.starts_with(&format!("aktualizácia {} potvrdená", s.verzia)) {
            s.potvrdena = true;
        } else if s.bezi_od.is_some() && !s.uvolnena && ZNAKY_CHYBY.iter().any(|z| text.contains(z)) {
            s.chyb += 1;
            s.cisty_od = Some(teraz);
            riadky.push(format!(
                "nasadenie {} (H328): chyba na skúšobnej krabičke {c} ({}. od začiatku) – čas bez chyby sa počíta \
                 odznova: {text}",
                s.verzia, s.chyb
            ));
        }
        if *s != pred {
            self.uloz(s);
        }
        riadky
    }

    /// Samomeranie krabičky `kto`, ktorá spúšťa `verzia`, dobehlo (HOTOVÉ).
    pub fn hotove(&self, kto: &str, verzia: &str, teraz: u64) -> Vec<String> {
        let c = cislo(kto);
        let mut riadky = Vec::new();
        let mut g = self.zamkni();
        if let Some(s) = g.as_mut()
            && !c.is_empty()
            && s.skusobna.as_deref() == Some(c)
            && s.verzia == verzia
            && !s.hotove
        {
            s.hotove = true;
            s.bezi_od.get_or_insert(teraz);
            s.cisty_od.get_or_insert(teraz);
            riadky.push(format!(
                "nasadenie {} (H328): samomeranie skúšobnej krabičky {c} dobehlo – ostatné dostanú verziu po čase \
                 bez chyby",
                s.verzia
            ));
            self.uloz(s);
        }
        riadky
    }
}

/// Jadro rozhodnutia (bez zámkov a súborov): zmení stav a vráti, či krabičke `c` verziu ponúknuť.
fn rozhodni(
    s: &mut Stav,
    n: &Nastavenie,
    c: &str,
    ozvali_sa: &HashMap<String, u64>,
    start: u64,
    teraz: u64,
    riadky: &mut Vec<String>,
) -> Rozhodnutie {
    let v = s.verzia.clone();
    if n.uvolnit.as_deref() == Some(v.as_str()) && !s.uvolnena {
        s.uvolnena = true;
        s.zastavena = None;
        riadky.push(format!(
            "nasadenie {v} (H328): uvoľnené pre všetky krabičky – {SUBOR_MIESTNY}: uvolnit={v}"
        ));
    }
    if s.uvolnena {
        return Rozhodnutie::Ponuknut;
    }
    if let Some(d) = &s.zastavena {
        return Rozhodnutie::Cakat(format!("nasadenie zastavené ({d})"));
    }
    let nahrada = n.nahrada_min * 60;
    // skúšobná krabička ešte nie je: prvá z poradia, ktorá sa pýta; ďalšia len keď sú všetky pred ňou ticho
    if s.skusobna.is_none()
        && let Some(i) = n.poradie.iter().position(|p| p == c)
    {
        let pozna_od = s.od.max(start);
        let predosle_ticho = n.poradie[..i]
            .iter()
            .all(|p| ozvali_sa.get(p).is_none_or(|&t| teraz.saturating_sub(t) >= nahrada));
        if i == 0 || (predosle_ticho && teraz.saturating_sub(pozna_od) >= nahrada) {
            s.skusobna = Some(c.to_string());
            riadky.push(format!(
                "nasadenie {v} (H328): skúšobná krabička je {c} – ostatné počkajú na jej samomeranie a {} min bez \
                 chyby",
                n.cakanie_min
            ));
        }
    }
    let Some(skusobna) = s.skusobna.clone() else {
        // poistka: verziu nikto nezačal skúšať
        if n.najneskor_h > 0 && teraz.saturating_sub(s.od) >= n.najneskor_h * 3600 {
            s.uvolnena = true;
            riadky.push(format!(
                "nasadenie {v} (H328): uvoľnené pre všetky krabičky BEZ SKÚŠKY – {} h sa neozvala žiadna skúšobná \
                 krabička ({})",
                n.najneskor_h,
                n.poradie.join(", ")
            ));
            return Rozhodnutie::Ponuknut;
        }
        return Rozhodnutie::Cakat(format!(
            "čaká na skúšobnú krabičku ({}) – žiadna sa zatiaľ neopýtala",
            n.poradie.join(", ")
        ));
    };
    if skusobna == c {
        return Rozhodnutie::Ponuknut;
    }
    if s.stiahla_od.is_none() && s.bezi_od.is_none() {
        if n.najneskor_h > 0 && teraz.saturating_sub(s.od) >= n.najneskor_h * 3600 {
            s.uvolnena = true;
            riadky.push(format!(
                "nasadenie {v} (H328): uvoľnené pre všetky krabičky BEZ SKÚŠKY – skúšobná krabička {skusobna} ju \
                 {} h nezačala sťahovať",
                n.najneskor_h
            ));
            return Rozhodnutie::Ponuknut;
        }
        return Rozhodnutie::Cakat(format!("skúšobná krabička {skusobna} verziu ešte nezačala sťahovať"));
    }
    let Some(cisty_od) = s.cisty_od.filter(|_| s.bezi_od.is_some()) else {
        return Rozhodnutie::Cakat(format!(
            "skúšobná krabička {skusobna} sa po stiahnutí ešte neozvala z novej verzie"
        ));
    };
    if !s.potvrdena {
        return Rozhodnutie::Cakat(format!("skúšobná krabička {skusobna} verziu ešte nepotvrdila"));
    }
    if !s.hotove {
        return Rozhodnutie::Cakat(format!("samomeranie skúšobnej krabičky {skusobna} ešte nedobehlo"));
    }
    let bez_chyby = teraz.saturating_sub(cisty_od);
    if bez_chyby < n.cakanie_min * 60 {
        return Rozhodnutie::Cakat(format!(
            "skúšobná krabička {skusobna} je bez chyby {} z {} min",
            bez_chyby / 60,
            n.cakanie_min
        ));
    }
    if ozvali_sa.get(&skusobna).is_none_or(|&t| teraz.saturating_sub(t) >= nahrada) {
        return Rozhodnutie::Cakat(format!("skúšobná krabička {skusobna} sa neozýva"));
    }
    s.uvolnena = true;
    riadky.push(format!(
        "nasadenie {v} (H328): uvoľnené pre všetky krabičky – skúšobná krabička {skusobna}: potvrdená, samomeranie \
         dobehlo, {} min bez chyby (chýb predtým {})",
        bez_chyby / 60,
        s.chyb
    ));
    Rozhodnutie::Ponuknut
}

#[cfg(test)]
mod skusky {

    /// **H338:** nastavenie v repozitári (ide s každou verziou) sa dá prečítať – 02 pri televízore a server 07
    /// skúšobnými nebudú nikdy.
    #[test]
    fn h338_nastavenie_v_repozitari() {
        let n = Nastavenie::z_textov(Some(include_str!("../../nasadenie.txt")), None);
        assert!(n.postupne, "postupné nasadenie zapnuté 20. 12.");
        assert_eq!(n.poradie.first().map(String::as_str), Some("05"));
        assert!(!n.poradie.iter().any(|p| p == "02" || p == "07"));
        assert!(n.cakanie_min >= 10 && n.najneskor_h > 0 && n.uvolnit.is_none());
    }

    use super::*;

    fn docasny(meno: &str) -> PathBuf {
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        zaklad.join(format!("orchidea-{meno}-{n}"))
    }

    const N: &str =
        "# skúška\npostupne=ano\nporadie=01 05, 06\ncakanie_min=60\nnahrada_min=30\nnajneskor_h=12\n";
    const K1: &str = "01 ODROID C4 (02-00-00-00-00-01)";
    const K2: &str = "02 X96 Max Plus (02-00-00-00-00-02)";
    const K5: &str = "05 RPi 400 (02-00-00-00-00-05)";
    const K7: &str = "07 RPi 4 (02-00-00-00-00-07)";
    const MIN: u64 = 60;

    fn nastavenie() -> Nastavenie {
        Nastavenie::z_textov(Some(N), None)
    }

    #[test]
    fn nastavenie_zo_suboru() {
        let n = nastavenie();
        assert!(n.postupne);
        assert_eq!(n.poradie, ["01", "05", "06"]);
        assert_eq!((n.cakanie_min, n.nahrada_min, n.najneskor_h), (60, 30, 12));
        // bez súboru vypnuté (ako pred H328)
        assert!(!Nastavenie::z_textov(None, None).postupne);
        // zapnuté bez poradia = vypnuté (inak by verziu nedostal nikto)
        assert!(!Nastavenie::z_textov(Some("postupne=ano\n"), None).postupne);
        assert!(!Nastavenie::z_textov(Some("postupne=ano\nporadie=x1 dom\n"), None).postupne);
        // miestny súbor prebije balík; uvolnit len z miestneho; hranice hodnôt
        let m = Nastavenie::z_textov(
            Some("postupne=ano\nporadie=01\nuvolnit=abc1234\ncakanie_min=1\n"),
            Some(
                "poradie=06\ncakanie_min=999999\nnajneskor_h=0\nuvolnit=def5678\nnezname=1\npostupne=mozno\n",
            ),
        );
        assert!(m.postupne);
        assert_eq!(m.poradie, ["06"]);
        assert_eq!((m.cakanie_min, m.najneskor_h), (7 * 24 * 60, 0));
        assert_eq!(m.uvolnit.as_deref(), Some("def5678"));
        assert_eq!(
            Nastavenie::z_textov(Some("postupne=ano\nporadie=01\nuvolnit=abc1234\n"), None).uvolnit,
            None
        );
        assert_eq!(
            Nastavenie::z_textov(Some("postupne=ano\nporadie=01\ncakanie_min=1\n"), None).cakanie_min,
            10
        );
        assert_eq!((cislo(K2), cislo("krabička"), cislo(""), cislo("12345 x")), ("02", "", "", ""));
    }

    /// Celý život verzie: 01 skúša, 02 a server čakajú; po potvrdení, samomeraní a hodine bez chyby dostanú všetci.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h328_najprv_jedna_potom_ostatne() {
        let d = docasny("nasadenie");
        let n = nastavenie();
        let t0 = 1_800_000_000;
        let ns = Nasadenie::novy(&d, t0);
        let cakat = |r: &(Rozhodnutie, Vec<String>)| matches!(r.0, Rozhodnutie::Cakat(_));
        // 02 (pri TV) sa pýta prvá: nie je v poradí – čaká; skúšobnou sa nestane nikdy
        ns.sprava(K2, "stara01", t0);
        let r = ns.otazka(&n, K2, "nova002", t0);
        assert!(cakat(&r), "{r:?}");
        assert!(r.1.iter().any(|x| x.contains("nová verzia")), "{r:?}");
        assert_eq!(ns.stav().unwrap().skusobna, None);
        // 01 sa pýta: je skúšobná a dostane ponuku
        ns.sprava(K1, "stara01", t0 + MIN);
        let r = ns.otazka(&n, K1, "nova002", t0 + MIN);
        assert_eq!(r.0, Rozhodnutie::Ponuknut);
        assert!(r.1.iter().any(|x| x.contains("skúšobná krabička je 01")), "{r:?}");
        // 05 (tiež v poradí) už skúšobnou nebude – čaká ako ostatné
        assert!(cakat(&ns.otazka(&n, K5, "nova002", t0 + 2 * MIN)));
        ns.stahuje(K1, "nova002", t0 + 2 * MIN);
        assert_eq!(
            ns.otazka(&n, K2, "nova002", t0 + 3 * MIN).0,
            Rozhodnutie::Cakat("skúšobná krabička 01 sa po stiahnutí ešte neozvala z novej verzie".into())
        );
        // 01 beží na novej verzii, potvrdí ju, samomeranie dobehne
        assert_eq!(ns.sprava(K1, "nova002", t0 + 10 * MIN).len(), 1);
        assert!(
            matches!(ns.otazka(&n, K2, "nova002", t0 + 11 * MIN).0, Rozhodnutie::Cakat(d) if d.contains("nepotvrdila"))
        );
        ns.hlasenie(
            K1,
            "aktualizácia nova002 potvrdená (zdravá: Domov beží, obraz, bez pádu)",
            t0 + 16 * MIN,
        );
        assert!(
            matches!(ns.otazka(&n, K7, "nova002", t0 + 17 * MIN).0, Rozhodnutie::Cakat(d) if d.contains("samomeranie"))
        );
        assert_eq!(ns.hotove(K1, "nova002", t0 + 40 * MIN).len(), 1);
        // hodina bez chyby sa počíta od začiatku behu (10. min) – v 60. min ešte nie
        ns.sprava(K1, "nova002", t0 + 59 * MIN);
        assert!(
            matches!(ns.otazka(&n, K2, "nova002", t0 + 60 * MIN).0, Rozhodnutie::Cakat(d) if d.contains("bez chyby 50 z 60"))
        );
        // stav prežije reštart servera (server sa aktualizuje tým istým balíkom)
        let ns = Nasadenie::novy(&d, t0 + 61 * MIN);
        assert_eq!(ns.stav().unwrap().skusobna.as_deref(), Some("01"));
        // po reštarte ešte nevie, či skúšobná žije – najprv sa musí ozvať
        assert!(
            matches!(ns.otazka(&n, K2, "nova002", t0 + 71 * MIN).0, Rozhodnutie::Cakat(d) if d.contains("neozýva"))
        );
        ns.sprava(K1, "nova002", t0 + 72 * MIN);
        let r = ns.otazka(&n, K2, "nova002", t0 + 72 * MIN);
        assert_eq!(r.0, Rozhodnutie::Ponuknut);
        assert!(r.1.iter().any(|x| x.contains("uvoľnené pre všetky")), "{r:?}");
        assert_eq!(ns.otazka(&n, K7, "nova002", t0 + 73 * MIN), (Rozhodnutie::Ponuknut, vec![]));
        // ďalšia verzia začína odznova
        assert!(cakat(&ns.otazka(&n, K2, "dalsia3", t0 + 100 * MIN)));
        assert_eq!(ns.stav().unwrap().verzia, "dalsia3");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Chyba na skúšobnej krabičke počíta hodinu odznova; návrat verzie nasadenie zastaví pre všetkých.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h328_chyba_a_zastavenie() {
        let d = docasny("nasadenie-chyba");
        let n = nastavenie();
        let t0 = 1_800_000_000;
        let ns = Nasadenie::novy(&d, t0);
        ns.sprava(K1, "stara01", t0);
        assert_eq!(ns.otazka(&n, K1, "nova002", t0).0, Rozhodnutie::Ponuknut);
        ns.stahuje(K1, "nova002", t0);
        ns.sprava(K1, "nova002", t0 + 5 * MIN);
        ns.hlasenie(K1, "aktualizácia nova002 potvrdená", t0 + 10 * MIN);
        ns.hotove(K1, "nova002", t0 + 30 * MIN);
        // pád Domova v 50. minúte: hodina sa počíta od neho
        let r = ns.hlasenie(
            K1,
            "TV (A8): Domov skončil n=1 v_okne=1 pauza_s=10 – znova po pauze (H302)",
            t0 + 50 * MIN,
        );
        assert!(r[0].contains("chyba na skúšobnej krabičke 01"), "{r:?}");
        ns.sprava(K1, "nova002", t0 + 80 * MIN);
        assert!(
            matches!(ns.otazka(&n, K2, "nova002", t0 + 80 * MIN).0, Rozhodnutie::Cakat(d) if d.contains("30 z 60"))
        );
        // hlásenie inej krabičky sa neráta
        assert!(ns.hlasenie(K5, "PANIKA_VLAKNA n=1 vlákno=x miesto=a.rs:1 (H302)", t0 + 81 * MIN).is_empty());
        // 01 sa vrátila na starú verziu (štartér po 2 nepotvrdených pokusoch, alebo neskôr pád) → zastavené
        let r = ns.sprava(K1, "stara01", t0 + 90 * MIN);
        assert!(r[0].contains("ZASTAVENÉ"), "{r:?}");
        ns.sprava(K1, "stara01", t0 + 400 * MIN);
        for k in [K1, K2, K5, K7] {
            let r = ns.otazka(&n, k, "nova002", t0 + 400 * MIN).0;
            assert!(matches!(&r, Rozhodnutie::Cakat(d) if d.contains("zastavené")), "{k}: {r:?}");
        }
        // ani poistka najneskor_h zastavenú verziu neuvoľní
        assert!(matches!(ns.otazka(&n, K2, "nova002", t0 + 100 * 3600).0, Rozhodnutie::Cakat(_)));
        // miestny súbor servera: uvolnit=<verzia> ju pustí (rozhodnutie človeka)
        let mut m = n.clone();
        m.uvolnit = Some("nova002".into());
        assert_eq!(ns.otazka(&m, K2, "nova002", t0 + 401 * MIN).0, Rozhodnutie::Ponuknut);
        // posudok zdravia KLÍČA: „nie je zdravá“ zastaví hneď
        let ns = Nasadenie::novy(&d.join("nezdrava"), t0);
        ns.sprava(K1, "stara01", t0);
        ns.otazka(&n, K1, "nova003", t0);
        ns.sprava(K1, "nova003", t0 + 5 * MIN);
        let r = ns.hlasenie(
            K1,
            "aktualizácia nova003 nie je zdravá: domov_nebezi – návrat k predošlej verzii",
            t0 + 9 * MIN,
        );
        assert!(r[0].contains("ZASTAVENÉ"), "{r:?}");
        assert!(ns.stav().unwrap().zastavena.is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Skúšobná krabička je vypnutá: po 30 min ticha ju nahradí ďalšia z poradia; keď sú vypnuté všetky, po 12 h
    /// dostanú verziu všetci (ako pred H328). Krabička, ktorá verziu stiahla a neozvala sa, poistku nepustí.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h328_nahrada_a_poistka() {
        let n = nastavenie();
        let t0 = 1_800_000_000;
        let d = docasny("nasadenie-nahrada");
        let ns = Nasadenie::novy(&d.join("a"), t0);
        // 05 sa pýta hneď: 01 má ešte šancu (30 min od príchodu verzie)
        ns.sprava(K5, "stara01", t0);
        assert!(
            matches!(ns.otazka(&n, K5, "nova002", t0).0, Rozhodnutie::Cakat(d) if d.contains("žiadna sa zatiaľ"))
        );
        // 01 sa ozvala pred 20 min (meria, na verziu sa nepýta) – 05 stále čaká
        ns.sprava(K1, "stara01", t0 + 15 * MIN);
        assert!(matches!(ns.otazka(&n, K5, "nova002", t0 + 35 * MIN).0, Rozhodnutie::Cakat(_)));
        // 01 mlčí 30 min – skúšobnou je 05
        let r = ns.otazka(&n, K5, "nova002", t0 + 46 * MIN);
        assert_eq!(r.0, Rozhodnutie::Ponuknut);
        assert!(r.1.iter().any(|x| x.contains("skúšobná krabička je 05")), "{r:?}");
        // 05 verziu stiahla a už sa neozvala: ani po 12 h ju ostatné nedostanú
        ns.stahuje(K5, "nova002", t0 + 47 * MIN);
        assert!(
            matches!(ns.otazka(&n, K2, "nova002", t0 + 13 * 3600).0, Rozhodnutie::Cakat(d) if d.contains("neozvala"))
        );
        // nikto z poradia nie je zapnutý: po 12 h všetci, s výrazným riadkom
        let ns = Nasadenie::novy(&d.join("b"), t0);
        assert!(matches!(ns.otazka(&n, K2, "nova002", t0).0, Rozhodnutie::Cakat(_)));
        assert!(matches!(ns.otazka(&n, K2, "nova002", t0 + 12 * 3600 - 1).0, Rozhodnutie::Cakat(_)));
        let r = ns.otazka(&n, K2, "nova002", t0 + 12 * 3600);
        assert_eq!(r.0, Rozhodnutie::Ponuknut);
        assert!(r.1.iter().any(|x| x.contains("BEZ SKÚŠKY")), "{r:?}");
        // najneskor_h=0: nikdy
        let mut nikdy = n.clone();
        nikdy.najneskor_h = 0;
        let ns = Nasadenie::novy(&d.join("c"), t0);
        assert!(matches!(ns.otazka(&nikdy, K2, "nova002", t0 + 1000 * 3600).0, Rozhodnutie::Cakat(_)));
        // vypnuté nasadenie: všetci hneď, žiadny stav
        let ns = Nasadenie::novy(&d.join("d"), t0);
        assert_eq!(ns.otazka(&Nastavenie::default(), K2, "nova002", t0), (Rozhodnutie::Ponuknut, vec![]));
        assert_eq!(ns.stav(), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn stav_tam_a_spat() {
        let s = Stav {
            verzia: "abc1234".into(),
            od: 5,
            skusobna: Some("01".into()),
            stiahla_od: Some(6),
            bezi_od: Some(7),
            potvrdena: true,
            hotove: true,
            cisty_od: Some(8),
            chyb: 2,
            uvolnena: false,
            zastavena: Some("skúšobná krabička 01 sa vrátila na verziu x".into()),
        };
        assert_eq!(Stav::z_textu(&s.do_textu()), Some(s));
        assert_eq!(Stav::z_textu("verzia=../x\n"), None);
        assert_eq!(Stav::z_textu(""), None);
    }
}
