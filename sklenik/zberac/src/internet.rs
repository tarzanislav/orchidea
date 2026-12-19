//! **H306 (18. 12. 2026) – merač internetu domácnosti a koordinácia Hýfy v zberači.** Vlastník 17. 12.: pred
//! nasadením Hýfy (AI agent v krabičke, H308) vedieť, aký internet domácnosť má a koľko krabičiek smie naraz hrať
//! film, aby domácnosť mala prednosť (17:00–23:00 najviac 1 krabička). **Merania beží zberač sám, bez kreditov.**
//!
//! 1. **Pasívne meranie** – riadky `FILM_SIET_TEPLO … priem_mbs=… najviac_mbs=…` krabičiek (H285) počas filmu.
//! 2. **Čítač bajtov routera cez UPnP IGD** ([`upnp`]) – SSDP M-SEARCH, služba `WANCommonInterfaceConfig:1`,
//!    `GetTotalBytesReceived/Sent` raz za minútu (dve malé otázky v domácej sieti). Router, ktorý UPnP nevie, sa
//!    len zapíše (`UPNP stav=nie …`) a ďalší pokus je o 6 h.
//! 3. **Aktívne skúšky** v pevných časoch (`merania=` v `HYFA.TXT`, predvolene 01:30, 03:30, 05:00 – kapacita
//!    linky; 10:30, 15:30 – deň; 21:30 – večer): najviac 20 s a najviac `meranie_najviac_mb` (600 MB) sťahovania
//!    verejného skúšobného súboru Hetzner ([`ZDROJE`]) – **nič sa neposiela**, len požiadavka GET.
//!    - **server 07** (RPi 3 B+) meria vždy v čase merania; jeho sieť má strop ~300 Mb/s (Ethernet cez USB 2.0) –
//!      zapisuje sa ako `strop_zariadenia=300`, meranie blízko stropu je `nasycene=ano` (kapacita je aspoň toľko);
//!    - **PC** (záložný zberač) meria tiež, **ak je zapnutý a nespí** (vlastník 18. 12. 3:20), o minútu neskôr;
//!      pred meraním to ohlási serveru ([`sklenik_korene::hyfa::ZIADOST_MERANIE`]) – merania sa neprekrývajú. PC sa
//!      kvôli meraniu nebudí ani neostáva zapnuté: zmeškaný čas (spánok) sa nedobieha;
//!    - krabičky v okne merania (minúta pred až 3 min po) nesťahujú – pokyn Hýfe (`merania=` v pokyne).
//! 4. **Štatistika** za posledných [`DNI_STATISTIKY`] dní: medián a 10. percentil zvlášť pre zdroj (`07|pc`),
//!    obdobie (`bezne|sviatky`), druh dňa (`pracovny|vikend`) a časť dňa (`noc|den|vecer`).
//! 5. **Výpočet** ([`vypocitaj`]): kapacita linky (medián nočných meraní; z PC, ak má vyšší strop), rezerva
//!    domácnosti max(40 %, 30 Mb/s) (alebo príkaz), aktuálne vyťaženie domácnosti (router mínus filmy krabičiek) →
//!    koľko krabičiek smie hrať naraz a v akej kvalite. **Koordinácia** ([`Koordinacia`]): krabičky s Hýfou v poradí,
//!    prvých N smie hrať; v okne prednosti najviac `filmy_naraz_najviac` (predvolene 1).
//!
//! **Záznamy v priečinku meraní (nič sa nemaže, len pribúda):**
//! - `SIET_INTERNET_DENNIK_RRRR-MM-DD_07.txt` / `_pc.txt` – merania, vyťaženie po 5 min, stav UPnP, výpočty;
//! - `SIET_INTERNET_SUHRN_RRRR-MM-DD.txt` – denný súhrn so štatistikou (zapíše sa raz po polnoci, `create_new`).

use crate::sklad::Cas;
use sklenik_korene::hyfa::{self as kh, CastDna, DruhDna, Nastavenie, Obdobie, Pokyn};
use sklenik_korene::zber::Sprava;
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Verejné skúšobné súbory (Hetzner Online – dátové centrá Falkenstein a Norimberg; súbor 100MB.bin uvádza
/// dokumentácia Hetzner ako skúšku rýchlosti siete). Najprv HTTP (bez šifrovania – RPi 3 B+ nemá AES v hardvéri,
/// meria sa linka, nie procesor), potom HTTPS.
pub const ZDROJE: [&str; 4] = [
    "http://fsn1-speed.hetzner.com/1GB.bin",
    "http://nbg1-speed.hetzner.com/1GB.bin",
    "https://fsn1-speed.hetzner.com/1GB.bin",
    "https://fsn1-speed.hetzner.com/100MB.bin",
];
/// Najdlhšia skúška.
pub const NAJDLHSIE: Duration = Duration::from_secs(20);
/// Štatistika z posledných toľkých dní.
pub const DNI_STATISTIKY: i64 = 60;
/// Strop siete servera 07 (RPi 3 B+: čip LAN7515 na USB 2.0 – prakticky ~300 Mb/s).
pub const STROP_RPI3BPLUS_MBS: f64 = 300.0;
/// Meranie nad toľkými % stropu zariadenia = nasýtené (linka môže byť rýchlejšia).
const NASYTENE_PERCENT: f64 = 85.0;
/// Tok filmu na krabičku pre výpočet (Mb/s): FHD (H.264/HEVC 1080p do ~20 Mb/s) a 4K (prah gigabitu H303).
pub const TOK_1080_MBS: f64 = 20.0;
pub const TOK_4K_MBS: f64 = 60.0;
pub const TOK_720_MBS: f64 = 8.0;
/// Krabička bez otázky dlhšie = nie je v koordinácii (pýta sa raz za 2 min).
const KOORDINACIA_PLATI: Duration = Duration::from_secs(6 * 60);
/// Film krabičky (riadok FILM_SIET_TEPLO) platí toľko.
const FILM_PLATI: Duration = Duration::from_secs(3 * 60);
const DENNIK: &str = "SIET_INTERNET_DENNIK_";
const SUHRN: &str = "SIET_INTERNET_SUHRN_";

// ---------------------------------------------------------------------------------------------------------------
// HYFA.TXT: PC → server (vzor H206 tematické zoznamy)
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Default)]
struct PamatSuboru {
    podpis: Option<Option<(String, u64, u128)>>,
    subor: Option<kh::Subor>,
    odmietnute: Option<&'static str>,
    /// posledný ohlásený stav (riadok do denníka zberača len pri zmene)
    ohlasene: Option<String>,
    nacitane: bool,
    stary_server_do: Option<Instant>,
}

/// `HYFA.TXT` v zberači: PC zo súboru vedľa priečinka meraní, server posledný od PC (slot mimo zrkadleného stromu).
#[derive(Debug, Default)]
pub struct HyfaTxt {
    pamat: Mutex<PamatSuboru>,
}

impl HyfaTxt {
    fn zamkni(&self) -> std::sync::MutexGuard<'_, PamatSuboru> {
        self.pamat.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Súbor, ktorý zberač práve používa (PC: zo súboru pri zmene podpisu; server: zo slotu).
    pub fn subor(&self, koren: &Path, server: bool) -> kh::Subor {
        let mut p = self.zamkni();
        if server {
            if !p.nacitane {
                p.nacitane = true;
                p.subor = kh::citaj_slot(&koren.join(crate::domov::ULOZENY));
            }
        } else {
            let podpis = kh::podpis(koren);
            if p.podpis.as_ref() != Some(&podpis) || p.subor.is_none() {
                let (s, e) = kh::zo_suboru(koren);
                p.subor = Some(s);
                p.odmietnute = e;
                p.podpis = Some(podpis);
            }
        }
        p.subor.clone().unwrap_or_default()
    }

    /// Nastavenie zo súboru (chýbajúci súbor = predvolené).
    pub fn nastavenie(&self, koren: &Path, server: bool) -> (Nastavenie, bool) {
        let s = self.subor(koren, server);
        (Nastavenie::z_textu(s.text.as_deref().unwrap_or("")), s.text.is_some())
    }

    /// Riadok do denníka zberača pri zmene stavu súboru (chýba, odmietnutý, chybné riadky) – raz.
    pub fn nove_hlasenie(&self, koren: &Path, server: bool) -> Option<String> {
        let (n, je) = self.nastavenie(koren, server);
        let mut p = self.zamkni();
        let t = match (je, p.odmietnute) {
            (_, Some(e)) => {
                format!("HYFA.TXT odmietnutý – {e}; Hýfa a merač internetu používajú predvolené hodnoty")
            }
            (false, None) => {
                "HYFA.TXT nie je – Hýfa a merač internetu používajú predvolené hodnoty (H306)".into()
            }
            (true, None) if n.chyby.is_empty() => format!(
                "HYFA.TXT platí – prednosť {}-{}, filmov v okne najviac {}, meraní {}, príkazov {}, Hýfa na diaľku {} \
                 (H306, H334)",
                kh::do_hhmm(n.internet_prednost.0),
                kh::do_hhmm(n.internet_prednost.1),
                n.filmy_naraz_najviac,
                n.merania.len(),
                n.prikazy.len(),
                n.popis_krabiciek()
            ),
            (true, None) => format!("HYFA.TXT platí s chybami – preskočené: {} (H306)", n.chyby.join("; ")),
        };
        if p.ohlasene.as_deref() == Some(t.as_str()) {
            return None;
        }
        p.ohlasene = Some(t.clone());
        Some(t)
    }

    pub fn odtlacok_servera(&self, koren: &Path) -> String {
        let p = self.zamkni();
        let nacitane = p.nacitane;
        drop(p);
        if !nacitane {
            let _ = self.subor(koren, true);
        }
        self.zamkni().subor.as_ref().map(kh::Subor::odtlacok).unwrap_or_default()
    }

    /// Server: súbor od PC – pri zmene ho uloží do slotu. Vráti (odtlačok, `Some(popis)` keď sa uložil).
    pub fn prijmi_od_pc(&self, koren: &Path, obsah: &[u8]) -> Result<(String, Option<String>), String> {
        let s = kh::Subor::z_bajtov(obsah).map_err(|e| format!("HYFA.TXT odmietnutý – {e}"))?;
        let o = s.odtlacok();
        if self.odtlacok_servera(koren) == o {
            return Ok((o, None));
        }
        kh::uloz_slot(&koren.join(crate::domov::ULOZENY), &s)
            .map_err(|e| format!("HYFA.TXT sa nedá uložiť ({})", e.kind()))?;
        let popis = s.popis();
        let mut p = self.zamkni();
        p.subor = Some(s);
        p.nacitane = true;
        Ok((o, Some(popis)))
    }

    /// **PC → server** pri synchronizácii (len pri inom odtlačku). Starý server → chyba raz, ďalší pokus o hodinu.
    pub fn posli_serveru<S: crate::synchronizacia::Server>(
        &self,
        sv: &mut S,
        koren: &Path,
    ) -> Result<Option<String>, String> {
        let teraz = Instant::now();
        if self.zamkni().stary_server_do.is_some_and(|t| teraz < t) {
            return Ok(None);
        }
        let s = self.subor(koren, false);
        let o = s.odtlacok();
        let t = sv.text(&Sprava::nova().s("ziadost", kh::ZIADOST_ODTLACOK))?;
        let Some(na_serveri) = sklenik_korene::domov::odtlacok_z_odpovede(&t) else {
            self.zamkni().stary_server_do = Some(teraz + Duration::from_secs(3600));
            return Err("server zberača ešte nepozná HYFA.TXT (staršia verzia) – ďalší pokus o hodinu".into());
        };
        self.zamkni().stary_server_do = None;
        if na_serveri == o {
            return Ok(None);
        }
        let r = sv.text(&Sprava::nova().s("ziadost", kh::ZIADOST_NASTAV).s_obsahom(s.do_bajtov()))?;
        match sklenik_korene::domov::odtlacok_z_odpovede(&r) {
            Some(x) if x == o => Ok(Some(s.popis())),
            _ => Err("server zberača HYFA.TXT neprijal".into()),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Koordinácia krabičiek
// ---------------------------------------------------------------------------------------------------------------

/// **H334:** hlásenie krabičky v otázke na pokyn (`ziadost=hyfa`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Hlasenie {
    /// Hýfa v plnom režime – smie púšťať skúšobné filmy, krabička je v poradí koordinácie (`hyfa=1`)
    pub hyfa: bool,
    /// na krabičke beží film (`film=1`)
    pub film: bool,
    /// film pustil človek, nie Hýfa (`film_clovek=1`; starý KLÍČ pole nemá – film krabičky bez Hýfy je vždy človeka)
    pub film_clovek: bool,
    /// režim Hýfy, ktorý krabička hlási (`rezim=`; starý KLÍČ – `None`)
    pub rezim: Option<kh::RezimHyfy>,
}

impl Hlasenie {
    pub fn zo_spravy(s: &Sprava) -> Hlasenie {
        let hyfa = s.pole("hyfa") == Some("1");
        let film = s.pole("film") == Some("1");
        Hlasenie {
            hyfa,
            film,
            film_clovek: film && (!hyfa || s.pole("film_clovek") == Some("1")),
            rezim: s.pole("rezim").and_then(kh::RezimHyfy::z_mena),
        }
    }
}

/// Koordinácia filmov Hýfy: krabičky s Hýfou v plnom režime v poradí prihlásenia. **Filmy človeka** (na krabičke
/// bez Hýfy aj na krabičke s Hýfou, H334) zaberajú miesto prvé; zvyšné miesta dostanú krabičky s Hýfou v poradí
/// (krabička s filmom človeka miesto Hýfy nedrží – jej Hýfa vtedy aj tak nič nerobí). Krabička bez plnej Hýfy
/// (vypnutá, sledovanie, starý alebo neznámy stav) nesmie podľa pokynu púšťať skúšobný film nikdy (bezpečná strana).
#[derive(Debug, Default)]
pub struct Koordinacia {
    poradie: Vec<String>,
    /// kto → (posledná otázka, hlásenie)
    posledne: HashMap<String, (Instant, Hlasenie)>,
}

impl Koordinacia {
    fn zabudni(&mut self, teraz: Instant) {
        self.posledne.retain(|_, (t, _)| teraz.saturating_duration_since(*t) < KOORDINACIA_PLATI);
        let p = &self.posledne;
        self.poradie.retain(|k| p.get(k).is_some_and(|x| x.1.hyfa));
    }

    /// Krabičky (okrem `kto`), na ktorých beží film človeka: z otázok (`film_clovek`, film krabičky bez plnej Hýfy)
    /// a z riadkov FILM_SIET_TEPLO (`filmy_inde`) krabičiek, ktoré nie sú v poradí, alebo hlásia film človeka.
    fn filmy_cloveka(&self, kto: &str, filmy_inde: &[String]) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        let v_poradi = |k: &str| self.poradie.iter().any(|p| p == k);
        for (k, (_, h)) in &self.posledne {
            if k != kto && h.film && (h.film_clovek || !v_poradi(k)) {
                v.push(k.clone());
            }
        }
        for k in filmy_inde {
            let clovek = !v_poradi(k) || self.posledne.get(k).is_some_and(|(_, h)| h.film_clovek);
            if k != kto && clovek && !v.contains(k) {
                v.push(k.clone());
            }
        }
        v.sort();
        v
    }

    /// Otázka krabičky `kto`: (smie hrať teraz, smie hrať v okne prednosti). `n_teraz` = koľko filmov smie bežať
    /// teraz (`None` = bez obmedzenia), `n_vecer` = v okne prednosti, `filmy_inde` = krabičky s filmom podľa riadkov
    /// FILM_SIET_TEPLO.
    pub fn ziadost(
        &mut self,
        kto: &str,
        h: Hlasenie,
        teraz: Instant,
        (n_teraz, n_vecer): (Option<u32>, u32),
        filmy_inde: &[String],
    ) -> (bool, bool) {
        self.posledne.insert(kto.to_string(), (teraz, h));
        self.zabudni(teraz);
        if h.hyfa && !self.poradie.iter().any(|k| k == kto) {
            self.poradie.push(kto.to_string());
        }
        // H334: bez plnej Hýfy žiadny skúšobný film (Hýfa, ktorá sa práve zapína, počká na ďalšiu otázku)
        if !h.hyfa {
            return (false, false);
        }
        let clovek = self.filmy_cloveka(kto, filmy_inde);
        let kandidati: Vec<&String> =
            self.poradie.iter().filter(|k| k.as_str() == kto || !clovek.contains(*k)).collect();
        let i = kandidati.iter().position(|k| k.as_str() == kto).unwrap_or(usize::MAX) as u32;
        let volne = |n: u32| n.saturating_sub(clovek.len() as u32);
        (n_teraz.is_none_or(|n| i < volne(n)), i < volne(n_vecer))
    }

    /// Popis do denníka: poradie krabičiek s plnou Hýfou a krabičky, ktoré Hýfu len sledujú.
    pub fn popis(&self) -> String {
        let mut t = if self.poradie.is_empty() { "-".into() } else { self.poradie.join(" > ") };
        let mut sled: Vec<&str> = self
            .posledne
            .iter()
            .filter(|(_, (_, h))| h.rezim == Some(kh::RezimHyfy::Sledovanie))
            .map(|(k, _)| crate::nasadenie::cislo(k))
            .map(|c| if c.is_empty() { "?" } else { c })
            .collect();
        if !sled.is_empty() {
            sled.sort_unstable();
            t.push_str(&format!(" sledovanie={}", sled.join(",")));
        }
        t
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Výpočet
// ---------------------------------------------------------------------------------------------------------------

/// Výsledok výpočtu – koľko krabičiek naraz a v akej kvalite.
#[derive(Debug, Clone, PartialEq)]
pub struct Vypocet {
    pub kapacita_mbs: Option<f64>,
    pub rezerva_mbs: Option<f64>,
    pub domacnost_mbs: Option<f64>,
    pub dostupne_mbs: Option<f64>,
    /// koľko krabičiek smie hrať teraz (`None` = kapacita neznáma a bez obmedzenia)
    pub filmy_teraz: Option<u32>,
    pub filmy_vecer: u32,
    pub kvalita: &'static str,
}

impl Vypocet {
    pub fn popis(&self) -> String {
        let c = |x: Option<f64>| x.map_or("-".into(), |x| format!("{x:.0}"));
        format!(
            "kapacita_mbs={} rezerva_mbs={} domacnost_mbs={} dostupne_mbs={} filmy_teraz={} filmy_vecer={} kvalita={}",
            c(self.kapacita_mbs),
            c(self.rezerva_mbs),
            c(self.domacnost_mbs),
            c(self.dostupne_mbs),
            self.filmy_teraz.map_or("-".into(), |n| n.to_string()),
            self.filmy_vecer,
            self.kvalita
        )
    }
}

/// Rezerva pre domácnosť: max(40 %, 30 Mb/s) kapacity (nikdy viac ako kapacita).
pub fn rezerva(kapacita: f64) -> f64 {
    (kapacita * 0.4).max(30.0).min(kapacita)
}

/// **Výpočet:** `kapacita` linky, `domacnost` = aktuálne vyťaženie bez filmov krabičiek (router UPnP), `u` =
/// účinné `HYFA.TXT`, `v_okne` = je okno prednosti domácnosti.
pub fn vypocitaj(kapacita: Option<f64>, domacnost: Option<f64>, u: &kh::Ucinne, v_okne: bool) -> Vypocet {
    let rez = kapacita.map(|k| u.rezerva_mbs.unwrap_or_else(|| rezerva(k)));
    let dostupne = kapacita.zip(rez).map(|(k, r)| (k - r - domacnost.unwrap_or(0.0)).max(0.0));
    let z_kapacity = dostupne.map(|d| (d / TOK_1080_MBS).floor() as u32);
    // v okne prednosti najviac `filmy_naraz_najviac`; príkaz platí celý deň
    let mut teraz = z_kapacity;
    let obmedz = |x: Option<u32>, n: u32| Some(x.map_or(n, |x| x.min(n)));
    if v_okne {
        teraz = obmedz(teraz, u.filmy_v_okne);
    }
    if let Some(n) = u.filmy_vzdy {
        teraz = obmedz(teraz, n);
    }
    let mut vecer = u.filmy_v_okne.min(u.filmy_vzdy.unwrap_or(u32::MAX));
    if let Some(k) = kapacita {
        // večer: rezerva domácnosti z kapacity (vyťaženie večer nevieme vopred)
        let d = (k - u.rezerva_mbs.unwrap_or_else(|| rezerva(k))).max(0.0);
        vecer = vecer.min((d / TOK_1080_MBS).floor() as u32);
    }
    let kvalita = match dostupne {
        None => "-",
        Some(d) if d >= TOK_4K_MBS && !(v_okne && u.bez_4k) => "4k",
        Some(d) if d >= TOK_1080_MBS => "1080p",
        Some(d) if d >= TOK_720_MBS => "720p",
        Some(_) => "nic",
    };
    Vypocet {
        kapacita_mbs: kapacita,
        rezerva_mbs: rez,
        domacnost_mbs: domacnost,
        dostupne_mbs: dostupne,
        filmy_teraz: teraz,
        filmy_vecer: vecer,
        kvalita,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Aktívne meranie (skúšobné stiahnutie)
// ---------------------------------------------------------------------------------------------------------------

/// Výsledok skúšky.
#[derive(Debug, Clone, PartialEq)]
pub struct Vysledok {
    pub server: String,
    pub bajtov: u64,
    pub trvanie_s: f64,
    /// ustálená rýchlosť (bez prvých 2 s – rozbeh TCP)
    pub mbs: f64,
    pub mbs_celkom: f64,
    /// najlepšia celá sekunda
    pub najviac_mbs: f64,
    /// čas nadviazania spojenia TCP (≈ 1 obeh)
    pub rtt_ms: f64,
}

/// Rýchlosti po sekundách → (ustálená, najlepšia sekunda). `sekundy[i]` = bajty v sekunde i.
pub fn rychlosti(sekundy: &[u64], trvanie_s: f64, bajtov: u64) -> (f64, f64, f64) {
    let celkom = if trvanie_s > 0.0 { bajtov as f64 * 8.0 / trvanie_s / 1e6 } else { 0.0 };
    let plne = trvanie_s.floor() as usize;
    let najviac = sekundy.iter().take(plne.max(1)).map(|b| *b as f64 * 8.0 / 1e6).fold(0.0, f64::max);
    let ustalena = if trvanie_s > 4.0 {
        let po2: u64 = sekundy.iter().skip(2).sum();
        po2 as f64 * 8.0 / (trvanie_s - 2.0) / 1e6
    } else {
        celkom
    };
    (ustalena, celkom, najviac)
}

/// Rýchlosť sa ustálila (aspoň 8 s; posledné 4 celé sekundy sa líšia najviac o 10 %) – skúška môže skončiť skôr.
pub fn ustalene(sekundy: &[u64], plne: usize) -> bool {
    if plne < 8 {
        return false;
    }
    let p = &sekundy[plne - 4..plne];
    let (mn, mx) = (*p.iter().min().unwrap_or(&0), *p.iter().max().unwrap_or(&0));
    mx > 0 && (mx - mn) as f64 <= mx as f64 * 0.1
}

/// Skúšobné stiahnutie: prvý dostupný zdroj, najviac [`NAJDLHSIE`] a `najviac_b` bajtov.
pub fn zmeraj(zdroje: &[&str], najviac_b: u64) -> Result<Vysledok, String> {
    let ov = crate::stahovanie::overenie();
    let nast = orchidea_siet::http::Nastavenie {
        cakanie: Duration::from_secs(8),
        necinnost: Duration::from_secs(5),
        presmerovani: 2,
        overenie: Some(&ov),
    };
    let mut chyby = Vec::new();
    for adresa in zdroje {
        let mut preloz = |m: &str| {
            orchidea_siet::http::preloz_systemom(m).map_err(|e| {
                orchidea_siet::http::Chyba::Spojenie(std::io::Error::new(e.kind(), "preklad mena"))
            })
        };
        let mut o = match orchidea_siet::http::stiahni_s(adresa, &[], &mut preloz, nast) {
            Ok(o) if o.hlavicka.stav == 200 || o.hlavicka.stav == 206 => o,
            Ok(o) => {
                chyby.push(format!("{} HTTP {}", host(adresa), o.hlavicka.stav));
                continue;
            }
            Err(e) => {
                chyby.push(format!("{} {e}", host(adresa)));
                continue;
            }
        };
        let rtt_ms = orchidea_siet::http::casy_spojenia().0.as_secs_f64() * 1000.0;
        let od = Instant::now();
        let mut sekundy: Vec<u64> = Vec::with_capacity(24);
        let mut bajtov = 0u64;
        let mut b = vec![0u8; 64 << 10];
        loop {
            let t = od.elapsed();
            if t >= NAJDLHSIE || bajtov >= najviac_b {
                break;
            }
            let plne = t.as_secs() as usize;
            if ustalene(&sekundy, plne.min(sekundy.len())) {
                break;
            }
            match o.telo.read(&mut b) {
                Ok(0) => break,
                Ok(n) => {
                    bajtov += n as u64;
                    let s = od.elapsed().as_secs() as usize;
                    if sekundy.len() <= s {
                        sekundy.resize(s + 1, 0);
                    }
                    sekundy[s] += n as u64;
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    if bajtov == 0 {
                        chyby.push(format!("{} čítanie: {}", host(adresa), e.kind()));
                    }
                    break;
                }
            }
        }
        let trvanie_s = od.elapsed().as_secs_f64();
        if bajtov < (1 << 20) {
            chyby.push(format!("{} len {bajtov} B", host(adresa)));
            continue;
        }
        let (mbs, mbs_celkom, najviac_mbs) = rychlosti(&sekundy, trvanie_s, bajtov);
        return Ok(Vysledok {
            server: host(adresa),
            bajtov,
            trvanie_s,
            mbs,
            mbs_celkom,
            najviac_mbs,
            rtt_ms,
        });
    }
    Err(chyby.join("; "))
}

fn host(adresa: &str) -> String {
    let z = adresa.split_once("://").map_or(adresa, |(_, z)| z);
    let s = if adresa.starts_with("https") { "https:" } else { "" };
    format!("{s}{}", z.split('/').next().unwrap_or(z))
}

/// Strop siete tohto zariadenia (Mb/s): RPi 3 B+ 300, inak rýchlosť linky Ethernet z `/sys` (Linux); PC nevieme.
pub fn strop_zariadenia() -> Option<f64> {
    if cfg!(windows) {
        return None;
    }
    let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
    let linka = std::fs::read_dir("/sys/class/net")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(['e']))
        .filter_map(|e| std::fs::read_to_string(e.path().join("speed")).ok()?.trim().parse::<f64>().ok())
        .filter(|s| *s > 0.0)
        .fold(None, |a: Option<f64>, s| Some(a.map_or(s, |a| a.max(s))));
    if model.contains("Raspberry Pi 3 Model B Plus") {
        return Some(linka.map_or(STROP_RPI3BPLUS_MBS, |l| l.min(STROP_RPI3BPLUS_MBS)));
    }
    linka
}

// ---------------------------------------------------------------------------------------------------------------
// UPnP IGD – čítač bajtov routera
// ---------------------------------------------------------------------------------------------------------------

/// **UPnP IGD** (UPnP Device Architecture 1.1; InternetGatewayDevice:1, služba WANCommonInterfaceConfig:1): len
/// domáca sieť – SSDP na 239.255.255.250:1900, popis zariadenia a otázky SOAP na router. Nič neodchádza von.
pub mod upnp {
    use std::time::{Duration, Instant};

    pub const SLUZBA: &str = "WANCommonInterfaceConfig:1";

    /// Router s čítačom bajtov.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Router {
        /// adresa ovládania služby (`http://…`)
        pub ovladanie: String,
        /// úplný typ služby (`urn:schemas-upnp-org:service:WANCommonInterfaceConfig:1`)
        pub typ: String,
    }

    /// Hodnota prvku `<meno>…</meno>` (aj s predponou menného priestoru).
    pub fn prvok<'a>(xml: &'a str, meno: &str) -> Option<&'a str> {
        let mut z = xml;
        loop {
            let i = z.find('<')?;
            z = &z[i + 1..];
            let koniec = z.find('>')?;
            let znacka = &z[..koniec];
            let holy = znacka.rsplit(':').next().unwrap_or(znacka);
            if !znacka.starts_with('/') && holy.split_whitespace().next() == Some(meno) {
                let telo = &z[koniec + 1..];
                let k = telo.find("</")?;
                return Some(telo[..k].trim());
            }
        }
    }

    /// Adresa ovládania služby WANCommonInterfaceConfig z popisu zariadenia (`základ` = adresa popisu).
    pub fn sluzba(xml: &str, zaklad: &str) -> Option<Router> {
        let mut z = xml;
        while let Some(i) = z.find("<service>") {
            z = &z[i + 9..];
            let blok = &z[..z.find("</service>").unwrap_or(z.len())];
            let typ = prvok(blok, "serviceType")?;
            if typ.ends_with(SLUZBA) {
                let c = prvok(blok, "controlURL")?;
                let u = orchidea_siet::http::Url::rozober(zaklad).ok()?.spoj(c).ok()?;
                return Some(Router { ovladanie: u.to_string(), typ: typ.to_string() });
            }
        }
        None
    }

    /// Polia `LOCATION` z odpovedí SSDP.
    pub fn poloha(odpoved: &str) -> Option<String> {
        odpoved.lines().find_map(|r| {
            let (k, v) = r.split_once(':')?;
            k.trim().eq_ignore_ascii_case("location").then(|| v.trim().to_string())
        })
    }

    fn nastavenie() -> orchidea_siet::http::Nastavenie<'static> {
        orchidea_siet::http::Nastavenie {
            cakanie: Duration::from_secs(3),
            necinnost: Duration::from_secs(3),
            presmerovani: 0,
            overenie: None,
        }
    }

    fn preloz(m: &str) -> Result<Vec<std::net::IpAddr>, orchidea_siet::http::Chyba> {
        // len adresy IP domácej siete (popis z SSDP); meno sa neprekladá
        m.parse().map(|a| vec![a]).map_err(|_| orchidea_siet::http::Chyba::ZlaAdresa("meno".into()))
    }

    /// Nájde router (SSDP M-SEARCH, ~3 s). Chyba = text pre denník (`bez_odpovede_ssdp`, `bez_sluzby_wan` …).
    pub fn najdi() -> Result<Router, String> {
        let s = std::net::UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("soket {}", e.kind()))?;
        let _ = s.set_multicast_ttl_v4(2);
        s.set_read_timeout(Some(Duration::from_millis(500))).map_err(|e| e.to_string())?;
        for st in [
            "urn:schemas-upnp-org:device:InternetGatewayDevice:1",
            "urn:schemas-upnp-org:device:InternetGatewayDevice:2",
            "urn:schemas-upnp-org:service:WANCommonInterfaceConfig:1",
        ] {
            let m = format!(
                "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {st}\r\n\r\n"
            );
            let _ = s.send_to(m.as_bytes(), "239.255.255.250:1900");
        }
        let mut polohy: Vec<String> = Vec::new();
        let od = Instant::now();
        let mut b = [0u8; 2048];
        while od.elapsed() < Duration::from_secs(3) {
            if let Ok((n, _)) = s.recv_from(&mut b)
                && let Some(p) = poloha(&String::from_utf8_lossy(&b[..n]))
                && p.starts_with("http://")
                && !polohy.contains(&p)
            {
                polohy.push(p);
            }
        }
        if polohy.is_empty() {
            return Err("bez_odpovede_ssdp (router UPnP nevie alebo ho má vypnuté)".into());
        }
        for p in &polohy {
            let Ok(mut o) = orchidea_siet::http::stiahni_s(p, &[], &mut preloz, nastavenie()) else {
                continue;
            };
            let Ok(d) = o.telo.cele(256 << 10) else { continue };
            if let Some(r) = sluzba(&String::from_utf8_lossy(&d), p) {
                return Ok(r);
            }
        }
        Err(format!("bez_sluzby_wan (odpovedí SSDP {}, žiadna nemá {SLUZBA})", polohy.len()))
    }

    /// Akcia SOAP bez argumentov – telo odpovede.
    pub fn akcia(r: &Router, meno: &str) -> Result<String, String> {
        let url = orchidea_siet::http::Url::rozober(&r.ovladanie).map_err(|e| e.to_string())?;
        let telo = format!(
            "<?xml version=\"1.0\"?>\r\n<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
             s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{meno} xmlns:u=\"{}\">\
             </u:{meno}></s:Body></s:Envelope>\r\n",
            r.typ
        );
        let akcia = format!("\"{}#{meno}\"", r.typ);
        let prud = orchidea_siet::http::otvor(&url, &mut preloz, &nastavenie()).map_err(|e| e.to_string())?;
        let mut o = orchidea_siet::http::ziadaj_s(
            prud,
            orchidea_siet::http::Metoda::Post,
            &url,
            &[("Content-Type", "text/xml; charset=\"utf-8\""), ("SOAPAction", &akcia)],
            Some(telo.as_bytes()),
        )
        .map_err(|e| e.to_string())?;
        let d = o.telo.cele(64 << 10).map_err(|e| e.kind().to_string())?;
        if o.hlavicka.stav != 200 {
            return Err(format!("chyba_soap HTTP {}", o.hlavicka.stav));
        }
        Ok(String::from_utf8_lossy(&d).to_string())
    }

    /// Čítače (prijaté, odoslané bajty WAN).
    pub fn bajty(r: &Router) -> Result<(u64, u64), String> {
        let rx = akcia(r, "GetTotalBytesReceived")?;
        let tx = akcia(r, "GetTotalBytesSent")?;
        let c = |x: &str, m: &str| prvok(x, m).and_then(|v| v.parse::<u64>().ok());
        match (c(&rx, "NewTotalBytesReceived"), c(&tx, "NewTotalBytesSent")) {
            (Some(a), Some(b)) => Ok((a, b)),
            _ => Err("chyba_soap bez čísla čítača".into()),
        }
    }

    /// Rýchlosť linky routera (dole, hore v Mb/s) – `GetCommonLinkProperties` (nie každý router ju vie).
    pub fn linka(r: &Router) -> Option<(f64, f64)> {
        let x = akcia(r, "GetCommonLinkProperties").ok()?;
        let c = |m: &str| prvok(&x, m).and_then(|v| v.parse::<f64>().ok()).map(|b| b / 1e6);
        Some((c("NewLayer1DownstreamMaxBitRate")?, c("NewLayer1UpstreamMaxBitRate")?))
    }

    /// Rozdiel čítača ui4 (pretečenie 2^32; väčšie čítače 64-bitovo).
    pub fn rozdiel(pred: u64, po: u64) -> u64 {
        if po >= pred {
            po - pred
        } else if pred <= u64::from(u32::MAX) {
            (po + (1u64 << 32)) - pred
        } else {
            0
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Stav merača v zberači
// ---------------------------------------------------------------------------------------------------------------

/// Vzorka routera za minútu.
#[derive(Debug, Clone, Copy, Default)]
struct Vzorka {
    dole: f64,
    hore: f64,
    filmy: f64,
}

#[derive(Debug, Default)]
struct Stav {
    /// kto → (kedy, priem_mbs, najviac_mbs) – posledný riadok FILM_SIET_TEPLO
    filmy: HashMap<String, (Instant, f64, f64)>,
    koordinacia: Koordinacia,
    /// router: (adresa ovládania), posledné čítače (kedy, rx, tx), ďalší pokus o hľadanie
    router: Option<upnp::Router>,
    citace: Option<(Instant, u64, u64)>,
    router_hladat_od: Option<Instant>,
    router_linka: Option<(f64, f64)>,
    /// posledné minútové vzorky (najviac 5 – vyťaženie pre výpočet je ich priemer, nekmitá) a vzorky do 5-min riadku
    nedavne: std::collections::VecDeque<(Instant, Vzorka)>,
    vzorky: Vec<Vzorka>,
    filmy_najviac_5min: f64,
    /// kapacita linky (Mb/s, zdroj, popis) – zo štatistiky
    kapacita: Option<(f64, String)>,
    /// PC ohlásilo meranie do tohto okamihu (server ho nepreruší vlastným)
    pc_meria_do: Option<Instant>,
    /// server meria (PC počká)
    server_meria_do: Option<Instant>,
    /// adresa servera (PC – zo synchronizácie)
    server: Option<std::net::SocketAddr>,
    /// príkaz → kedy ho zberač prvý raz videl (dátum, minúta)
    prikazy_od: HashMap<String, (kh::Datum, u32)>,
    /// posledné úspešné nočné meranie (dátum, minúta)
    nocne: Option<(kh::Datum, u32)>,
    /// posledný riadok výpočtu (do denníka len pri zmene)
    posledny_vypocet: String,
    /// H334: kto → posledný zapísaný stav krabičky (režim na diaľku, hlásený režim, film) – do denníka len pri zmene
    krabicky: HashMap<String, String>,
}

/// Merač internetu a koordinácia Hýfy (spoločné pre vlákna zberača).
#[derive(Debug, Default)]
pub struct Internet {
    pub hyfa: HyfaTxt,
    stav: Mutex<Stav>,
}

/// Zdroj merania tohto zberača: `07` (server), `pc`.
pub fn zdroj(server: bool) -> &'static str {
    if server { "07" } else { "pc" }
}

fn den(c: Cas) -> String {
    format!("{:04}-{:02}-{:02}", c.0, c.1, c.2)
}

/// Riadok do denníka merača tohto zberača (`SIET_INTERNET_DENNIK_<deň>_<zdroj>.txt`).
pub fn zapis(koren: &Path, c: Cas, zdroj: &str, text: &str) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(koren.join(format!("{DENNIK}{}_{zdroj}.txt", den(c))))?;
    f.write_all(format!("{:02}:{:02}:{:02}  {text}\r\n", c.3, c.4, c.5).as_bytes())
}

fn pole<'a>(t: &'a str, k: &str) -> Option<&'a str> {
    t.split_whitespace().find_map(|p| p.strip_prefix(k)?.strip_prefix('='))
}

fn cislo(t: &str, k: &str) -> Option<f64> {
    pole(t, k)?.parse().ok().filter(|x: &f64| x.is_finite())
}

impl Internet {
    fn zamkni(&self) -> std::sync::MutexGuard<'_, Stav> {
        self.stav.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Riadok hlásenia krabičky – pasívne meranie filmov (`FILM_SIET_TEPLO`).
    pub fn hlasenie(&self, kto: &str, text: &str) {
        if !text.starts_with("FILM_SIET_TEPLO ") {
            return;
        }
        let (Some(p), n) = (cislo(text, "priem_mbs"), cislo(text, "najviac_mbs")) else { return };
        let mut s = self.zamkni();
        s.filmy.insert(kto.to_string(), (Instant::now(), p, n.unwrap_or(p)));
        s.filmy_najviac_5min = s.filmy_najviac_5min.max(n.unwrap_or(p));
    }

    /// Adresa servera zberača (PC – zo synchronizácie) pre ohlásenie merania.
    pub fn server_najdeny(&self, a: Option<std::net::SocketAddr>) {
        self.zamkni().server = a;
    }

    fn filmy_teraz(&self, s: &Stav, teraz: Instant) -> (Vec<String>, f64) {
        let mut v: Vec<String> = s
            .filmy
            .iter()
            .filter(|(_, (t, ..))| teraz.saturating_duration_since(*t) < FILM_PLATI)
            .map(|(k, _)| k.clone())
            .collect();
        for (k, (t, h)) in &s.koordinacia.posledne {
            if h.film && teraz.saturating_duration_since(*t) < KOORDINACIA_PLATI && !v.contains(k) {
                v.push(k.clone());
            }
        }
        let mbs = s
            .filmy
            .values()
            .filter(|(t, ..)| teraz.saturating_duration_since(*t) < FILM_PLATI)
            .map(|x| x.1)
            .sum();
        (v, mbs)
    }

    /// Výpočet v danej chvíli (miestny čas `c`).
    pub fn vypocet(&self, n: &Nastavenie, c: Cas) -> (Vypocet, kh::Ucinne, bool) {
        let dnes = (c.0, c.1, c.2);
        let minuta = c.3 * 60 + c.4;
        let mut s = self.zamkni();
        for p in &n.prikazy {
            s.prikazy_od.entry(p.text.clone()).or_insert((dnes, minuta));
        }
        let (prikazy_od, nocne) = (s.prikazy_od.clone(), s.nocne);
        let u = n.ucinne(dnes, minuta, &|p| {
            let od = prikazy_od.get(&p.text).copied().unwrap_or((dnes, minuta));
            nocne.is_some_and(|x| x > od)
        });
        let v_okne = kh::v_okne(minuta, u.prednost);
        let kapacita = s.kapacita.as_ref().map(|k| k.0).or(n.internet_zmluva_mbs);
        let teraz = Instant::now();
        let platne: Vec<f64> = s
            .nedavne
            .iter()
            .filter(|(t, _)| teraz.saturating_duration_since(*t) < Duration::from_secs(360))
            .map(|(_, v)| (v.dole - v.filmy).max(0.0))
            .collect();
        let domacnost = (!platne.is_empty()).then(|| platne.iter().sum::<f64>() / platne.len() as f64);
        drop(s);
        (vypocitaj(kapacita, domacnost, &u, v_okne), u, v_okne)
    }

    /// **Pokyn krabičke** na [`kh::ZIADOST`]: koordinácia, výpočet a (H334) režim Hýfy na diaľku podľa čísla
    /// krabičky zo zoznamu zariadení (`kto` = priečinok „02 X96 Max Plus (…)“). Vráti (text pokynu, riadky do
    /// denníka merača – pri zmene výpočtu a pri zmene režimu alebo hlásenia krabičky).
    pub fn pokyn_krabicke(
        &self,
        koren: &Path,
        server: bool,
        c: Cas,
        kto: &str,
        s: &Sprava,
    ) -> (String, Vec<String>) {
        let (n, je) = self.hyfa.nastavenie(koren, server);
        let (v, u, _) = self.vypocet(&n, c);
        let h = Hlasenie::zo_spravy(s);
        let cislo = crate::nasadenie::cislo(kto).parse::<u32>().ok();
        let dialka = n.rezim_krabicky(cislo);
        let teraz = Instant::now();
        let mut st = self.zamkni();
        // filmy podľa riadkov FILM_SIET_TEPLO (filmy z otázok pozná koordinácia sama)
        let inde: Vec<String> = st
            .filmy
            .iter()
            .filter(|(_, (t, ..))| teraz.saturating_duration_since(*t) < FILM_PLATI)
            .map(|(k, _)| k.clone())
            .collect();
        let (smie, vecer) = st.koordinacia.ziadost(kto, h, teraz, (v.filmy_teraz, v.filmy_vecer), &inde);
        let mut riadky = Vec::new();
        // H334: režim krabičky (na diaľku, hlásený) do denníka len pri zmene
        let an = |b: bool| if b { "1" } else { "0" };
        let stav_krabicky = format!(
            "dialka={} hlasi={} hyfa={} film={} film_clovek={}",
            dialka.map_or("-", kh::RezimHyfy::meno),
            h.rezim.map_or("-", kh::RezimHyfy::meno),
            an(h.hyfa),
            an(h.film),
            an(h.film_clovek)
        );
        if st.krabicky.get(kto) != Some(&stav_krabicky) {
            riadky.push(format!(
                "HYFA_KRABICKA cislo={} {stav_krabicky} hyfa_krabicky={} (H334)",
                cislo.map_or("-".into(), |c| format!("{c:02}")),
                n.popis_krabiciek()
            ));
            st.krabicky.insert(kto.to_string(), stav_krabicky);
        }
        // do denníka len pri zmene rozhodnutia (vyťaženie domácnosti sa mení každú minútu)
        let kluc = format!(
            "{:?} {} {} {:?} {} {}",
            v.filmy_teraz,
            v.filmy_vecer,
            v.kvalita,
            v.kapacita_mbs.map(|k| k.round()),
            u.prikazy.len(),
            st.koordinacia.popis()
        );
        if st.posledny_vypocet != kluc {
            st.posledny_vypocet = kluc;
            riadky.push(format!(
                "VYPOCET {} prikazov={} poradie_hyfy={}",
                v.popis(),
                u.prikazy.len(),
                st.koordinacia.popis()
            ));
        }
        drop(st);
        let p = Pokyn {
            zdroj: if je { kh::SUBOR.into() } else { "predvolene".into() },
            prednost: u.prednost,
            bez_4k: u.bez_4k,
            merania: n.merania.clone(),
            smie_film: smie,
            vecer_smie_film: vecer,
            filmy_naraz: v.filmy_teraz,
            kvalita_najviac: v.kvalita.into(),
            obdobie: kh::obdobie((c.0, c.1, c.2), &n),
            chyby: n.chyby.len(),
            vypocet: v.popis(),
            hyfa_rezim: dialka,
        };
        (p.do_textu(), riadky)
    }

    /// Server: PC ohlasuje meranie (`meria=pc`, `trvanie_s`). Odpoveď `ok` alebo `ok obsadene` (server práve meria).
    pub fn ohlasenie_pc(&self, s: &Sprava) -> String {
        let trvanie = s.pole("trvanie_s").and_then(|t| t.parse::<u64>().ok()).unwrap_or(30).min(60);
        let mut st = self.zamkni();
        let teraz = Instant::now();
        if st.server_meria_do.is_some_and(|t| teraz < t) {
            return "ok obsadene".into();
        }
        st.pc_meria_do = Some(teraz + Duration::from_secs(trvanie));
        "ok".into()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Štatistika
// ---------------------------------------------------------------------------------------------------------------

/// Jedno meranie zo záznamov.
#[derive(Debug, Clone, PartialEq)]
pub struct Zaznam {
    pub den: kh::Datum,
    pub minuta: u32,
    pub zdroj: String,
    pub mbs: f64,
    pub nasycene: bool,
    pub strop: Option<f64>,
}

/// Merania (riadky `MERANIE … mbs=…`) z denníka dňa `den`.
pub fn merania_z_textu(den: kh::Datum, zdroj: &str, t: &str) -> Vec<Zaznam> {
    t.lines()
        .filter_map(|r| {
            let (cas, z) = r.split_once("  ")?;
            let z = z.strip_prefix("MERANIE ")?;
            let mbs = cislo(z, "mbs")?;
            let m = kh::hhmm(cas.get(..5)?)?;
            Some(Zaznam {
                den,
                minuta: m,
                zdroj: zdroj.to_string(),
                mbs,
                nasycene: pole(z, "nasycene") == Some("ano"),
                strop: cislo(z, "strop_zariadenia"),
            })
        })
        .collect()
}

/// Všetky merania z posledných [`DNI_STATISTIKY`] dní do `do_dna` (vrátane).
pub fn nacitaj_merania(koren: &Path, do_dna: kh::Datum) -> Vec<Zaznam> {
    let hranica = sklenik_korene::cas::dni_z_datumu(do_dna.0, do_dna.1, do_dna.2);
    let mut v = Vec::new();
    for e in std::fs::read_dir(koren).into_iter().flatten().flatten() {
        let meno = e.file_name().to_string_lossy().to_string();
        let Some(z) = meno.strip_prefix(DENNIK).and_then(|z| z.strip_suffix(".txt")) else { continue };
        let Some((d, zdroj)) = z.split_once('_') else { continue };
        let Some(d) = kh::datum(d) else { continue };
        let x = sklenik_korene::cas::dni_z_datumu(d.0, d.1, d.2);
        if x > hranica || x <= hranica - DNI_STATISTIKY {
            continue;
        }
        if let Ok(b) = std::fs::read(e.path()) {
            v.extend(merania_z_textu(d, zdroj, &String::from_utf8_lossy(&b)));
        }
    }
    v.sort_by(|a, b| (a.den, a.minuta, &a.zdroj).cmp(&(b.den, b.minuta, &b.zdroj)));
    v
}

/// Medián a 10. percentil (najbližšie poradie – Hyndman a Fan 1996, definícia 1).
pub fn median_p10(v: &[f64]) -> Option<(f64, f64)> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    let median = if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 };
    let i = ((0.1 * n as f64).ceil() as usize).max(1) - 1;
    Some((median, s[i]))
}

/// Kľúč štatistiky.
pub type Skupina = (String, Obdobie, DruhDna, CastDna);

/// Štatistika: skupina → (počet, medián, 10. percentil).
pub fn statistika(m: &[Zaznam], n: &Nastavenie) -> BTreeMap<Skupina, (usize, f64, f64)> {
    let mut g: BTreeMap<Skupina, Vec<f64>> = BTreeMap::new();
    for z in m {
        let k = (z.zdroj.clone(), kh::obdobie(z.den, n), kh::druh_dna(z.den), kh::cast_dna(z.minuta));
        g.entry(k).or_default().push(z.mbs);
    }
    g.into_iter().filter_map(|(k, v)| median_p10(&v).map(|(m, p)| (k, (v.len(), m, p)))).collect()
}

/// Kapacita linky: medián nočných meraní (00:00–07:00) každého zdroja, bez nočných všetky merania zdroja; berie sa
/// vyšší odhad (každé meranie je dolná hranica kapacity – domácnosť a strop zariadenia ho len znižujú). PC má
/// rýchlejšiu sieť ako 07 (vlastník 18. 12. 3:20), pri rovnosti platí PC.
pub fn kapacita(m: &[Zaznam]) -> Option<(f64, String)> {
    let mut najlepsi: Option<(f64, String)> = None;
    for z in ["pc", "07"] {
        let noc: Vec<f64> = m.iter().filter(|x| x.zdroj == z && x.minuta < 420).map(|x| x.mbs).collect();
        let vsetky: Vec<f64> = m.iter().filter(|x| x.zdroj == z).map(|x| x.mbs).collect();
        let (v, druh) = if noc.is_empty() { (vsetky, "vsetky") } else { (noc, "nocne") };
        let Some((med, _)) = median_p10(&v) else { continue };
        if najlepsi.as_ref().is_none_or(|(k, _)| med > *k) {
            najlepsi = Some((med, format!("zdroj={z} meranie={druh} n={}", v.len())));
        }
    }
    najlepsi
}

/// Text denného súhrnu dňa `d`.
pub fn text_suhrnu(koren: &Path, d: kh::Datum, n: &Nastavenie) -> String {
    let m = nacitaj_merania(koren, d);
    let mut t = format!(
        "SIET_INTERNET – denný súhrn {:04}-{:02}-{:02} (H306, merač internetu)\r\nobdobie: {} · druh dňa: {}\r\n\r\n\
         merania dňa (Mb/s, ustálená rýchlosť):\r\n",
        d.0,
        d.1,
        d.2,
        kh::obdobie(d, n).meno(),
        kh::druh_dna(d).meno()
    );
    let dnes: Vec<&Zaznam> = m.iter().filter(|z| z.den == d).collect();
    if dnes.is_empty() {
        t += "  žiadne\r\n";
    }
    for z in &dnes {
        t += &format!(
            "  {}  {}  {:.1} Mb/s{}{}\r\n",
            z.zdroj,
            kh::do_hhmm(z.minuta),
            z.mbs,
            z.strop.map_or(String::new(), |s| format!(" · strop zariadenia {s:.0}")),
            if z.nasycene { " · nasýtené (linka môže byť rýchlejšia)" } else { "" }
        );
    }
    // vyťaženie a filmy z denníkov dňa
    let mut vyt: BTreeMap<CastDna, (f64, f64, usize)> = BTreeMap::new();
    let mut filmy_max = 0.0f64;
    let mut upnp = String::from("router UPnP: neznáme (žiadny riadok UPNP)");
    for e in std::fs::read_dir(koren).into_iter().flatten().flatten() {
        let meno = e.file_name().to_string_lossy().to_string();
        if !meno.starts_with(&format!("{DENNIK}{:04}-{:02}-{:02}_", d.0, d.1, d.2)) {
            continue;
        }
        let text = String::from_utf8_lossy(&std::fs::read(e.path()).unwrap_or_default()).to_string();
        for r in text.lines() {
            let Some((cas, z)) = r.split_once("  ") else { continue };
            if let Some(z) = z.strip_prefix("VYTAZENIE ") {
                let Some(m) = cas.get(..5).and_then(kh::hhmm) else { continue };
                if let Some(x) = cislo(z, "domacnost_mbs") {
                    let e = vyt.entry(kh::cast_dna(m)).or_insert((0.0, 0.0, 0));
                    e.0 += x;
                    e.1 = e.1.max(cislo(z, "router_dole_max_mbs").unwrap_or(x));
                    e.2 += 1;
                }
                filmy_max = filmy_max.max(cislo(z, "filmy_najviac_mbs").unwrap_or(0.0));
            } else if z.starts_with("UPNP ") {
                upnp = format!("router UPnP: {}", z.trim_start_matches("UPNP "));
            }
        }
    }
    t += &format!("\r\n{upnp}\r\n");
    t += "vyťaženie domácnosti bez filmov krabičiek (router, priemer a najvyššia minúta):\r\n";
    if vyt.is_empty() {
        t += "  bez údajov routera\r\n";
    }
    for (c, (s, mx, n)) in &vyt {
        t += &format!("  {}: priemer {:.1} Mb/s · najviac {:.1} Mb/s\r\n", c.meno(), s / *n as f64, mx);
    }
    t += &format!("filmy krabičiek: najvyššia rýchlosť {filmy_max:.1} Mb/s (pasívne, FILM_SIET_TEPLO)\r\n");
    t += &format!("\r\nštatistika posledných {DNI_STATISTIKY} dní (medián a 10. percentil, Mb/s):\r\n");
    let st = statistika(&m, n);
    for ((z, o, dr, c), (pocet, med, p10)) in &st {
        t += &format!(
            "  SIET_INTERNET_STAT zdroj={z} obdobie={} druh={} cast={} n={pocet} median_mbs={med:.1} p10_mbs={p10:.1}\r\n",
            o.meno(),
            dr.meno(),
            c.meno()
        );
    }
    match kapacita(&m).or_else(|| n.internet_zmluva_mbs.map(|x| (x, "zmluva (HYFA.TXT)".into()))) {
        Some((k, popis)) => {
            t += &format!(
                "\r\nkapacita linky: {k:.0} Mb/s ({popis}) · rezerva domácnosti {:.0} Mb/s (max 40 %, 30 Mb/s)\r\n",
                n.rezerva_domacnost_mbs.unwrap_or_else(|| rezerva(k))
            )
        }
        None => t += "\r\nkapacita linky: zatiaľ nezmeraná\r\n",
    }
    t += &format!(
        "SIET_INTERNET_SUHRN den={:04}-{:02}-{:02} merani={} merani_07={} merani_pc={} zmluva_mbs={}\r\n",
        d.0,
        d.1,
        d.2,
        dnes.len(),
        dnes.iter().filter(|z| z.zdroj == "07").count(),
        dnes.iter().filter(|z| z.zdroj == "pc").count(),
        n.internet_zmluva_mbs.map_or("-".into(), |x| format!("{x:.0}"))
    );
    t
}

/// Súhrny dní pred dneškom, ktoré majú denník a ešte nie súhrn (`create_new` – nikdy sa neprepíše).
pub fn dokonci_suhrny(koren: &Path, dnes: kh::Datum, n: &Nastavenie) -> Vec<String> {
    let mut dni: Vec<kh::Datum> = Vec::new();
    for e in std::fs::read_dir(koren).into_iter().flatten().flatten() {
        let meno = e.file_name().to_string_lossy().to_string();
        if let Some(d) = meno.strip_prefix(DENNIK).and_then(|z| z.get(..10)).and_then(kh::datum)
            && d < dnes
            && !dni.contains(&d)
        {
            dni.push(d);
        }
    }
    dni.sort();
    let mut hotove = Vec::new();
    for d in dni {
        let ciel = koren.join(format!("{SUHRN}{:04}-{:02}-{:02}.txt", d.0, d.1, d.2));
        if ciel.exists() {
            continue;
        }
        let t = text_suhrnu(koren, d, n);
        if let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).open(&ciel)
            && f.write_all(t.as_bytes()).is_ok()
        {
            hotove.push(format!("{:04}-{:02}-{:02}", d.0, d.1, d.2));
        }
    }
    hotove
}

// ---------------------------------------------------------------------------------------------------------------
// Vlákno merača
// ---------------------------------------------------------------------------------------------------------------

/// PC ohlási meranie serveru (vráti `true`, keď smie merať: server neodpovedá, alebo potvrdil).
fn ohlas_serveru(z: &crate::siet::Zberac) -> bool {
    let Some(adresa) = z.internet.zamkni().server else { return true };
    let Some(kluc) = (z.kluc)() else { return true };
    let mut sv = crate::synchronizacia::SietovyServer { adresa, kluc, nonce: Default::default() };
    for _ in 0..4 {
        use crate::synchronizacia::Server;
        match sv.text(&Sprava::nova().s("ziadost", kh::ZIADOST_MERANIE).s("meria", "pc").s("trvanie_s", "30"))
        {
            Ok(t) if t == "ok" => return true,
            Ok(t) if t.starts_with("ok obsadene") => std::thread::sleep(Duration::from_secs(25)),
            // starý server ohlásenie nepozná – PC meria o minútu neskôr ako server, neprekrývajú sa
            _ => return true,
        }
    }
    false
}

/// Spustí vlákno merača (každý zberač: server meria v čase merania, PC o minútu neskôr).
pub fn spusti(z: Arc<crate::siet::Zberac>, hlas: Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("internet".into()).spawn(move || {
        let koren = z.sklad.koren.clone();
        let strop = strop_zariadenia();
        let mut hotove: Option<(kh::Datum, u32)> = None;
        let mut posledna_minuta: Option<u32> = None;
        let mut statistika_od: Option<Instant> = None;
        let mut posledny_den: Option<kh::Datum> = None;
        loop {
            std::thread::sleep(Duration::from_secs(10));
            let c = (z.cas)();
            let dnes = (c.0, c.1, c.2);
            let minuta = c.3 * 60 + c.4;
            // odpovedá krabičkám: server, alebo PC bez servera
            let aktivny = z.server || !z.server_nazive.load(std::sync::atomic::Ordering::Relaxed);
            let zdroj = zdroj(z.server);
            let (n, _) = z.internet.hyfa.nastavenie(&koren, z.server);
            if let Some(t) = z.internet.hyfa.nove_hlasenie(&koren, z.server) {
                hlas(&t);
            }
            // štatistika (kapacita) raz za 10 min
            if statistika_od.is_none_or(|t| t.elapsed() >= Duration::from_secs(600)) {
                statistika_od = Some(Instant::now());
                let k = kapacita(&nacitaj_merania(&koren, dnes));
                z.internet.zamkni().kapacita = k;
            }
            // denné súhrny po polnoci (len zberač, ktorý odpovedá krabičkám)
            if aktivny && posledny_den != Some(dnes) {
                posledny_den = Some(dnes);
                for d in dokonci_suhrny(&koren, dnes, &n) {
                    hlas(&format!("merač internetu (H306): denný súhrn {d} zapísaný ({SUHRN}{d}.txt)"));
                }
                for d in crate::chyby::dokonci_suhrny(&koren, &robot_den(c)) {
                    hlas(&format!("súhrn chýb (H306): {d} zapísaný (CHYBY_SUHRN_{d}.txt)"));
                }
            }
            // router raz za minútu (len aktívny zberač)
            if aktivny && posledna_minuta != Some(minuta) {
                posledna_minuta = Some(minuta);
                minuta_routera(&z, &koren, c, zdroj, &*hlas);
            }
            // aktívne meranie
            let posun = if z.server || aktivny { 0 } else { 1 };
            let Some(plan) = n.merania.iter().copied().find(|m| (m + posun) % 1440 == minuta) else { continue };
            if hotove == Some((dnes, plan)) {
                continue;
            }
            hotove = Some((dnes, plan));
            if !z.server && !aktivny && !ohlas_serveru(&z) {
                let _ = zapis(&koren, c, zdroj, &format!("MERANIE zdroj={zdroj} plan={} vynechane=server_meria", kh::do_hhmm(plan)));
                continue;
            }
            if z.server {
                // PC práve meria – počkať (najviac 60 s)
                for _ in 0..12 {
                    let pc = z.internet.zamkni().pc_meria_do.is_some_and(|t| Instant::now() < t);
                    if !pc {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs(5));
                }
                z.internet.zamkni().server_meria_do = Some(Instant::now() + NAJDLHSIE + Duration::from_secs(10));
            }
            let pred = router_citace(&z);
            let r = zmeraj(&ZDROJE, u64::from(n.meranie_najviac_mb) << 20);
            let po = router_citace(&z);
            z.internet.zamkni().server_meria_do = None;
            let c2 = (z.cas)();
            let teraz = Instant::now();
            let (filmy, _) = {
                let s = z.internet.zamkni();
                z.internet.filmy_teraz(&s, teraz)
            };
            let spolocne = format!(
                "obdobie={} druh={} cast={} filmy_krabiciek={}",
                kh::obdobie(dnes, &n).meno(),
                kh::druh_dna(dnes).meno(),
                kh::cast_dna(plan).meno(),
                filmy.len()
            );
            let riadok = match r {
                Ok(v) => {
                    let router = match (pred, po) {
                        (Some((t0, rx0, _)), Some((t1, rx1, _))) => {
                            let dt = t1.saturating_duration_since(t0).as_secs_f64().max(0.001);
                            format!(" router_mbs={:.1}", upnp::rozdiel(rx0, rx1) as f64 * 8.0 / dt / 1e6)
                        }
                        _ => String::new(),
                    };
                    let nasycene = strop.is_some_and(|s| v.mbs >= s * NASYTENE_PERCENT / 100.0);
                    if kh::cast_dna(plan) == CastDna::Noc && plan < 420 {
                        z.internet.zamkni().nocne = Some((dnes, c2.3 * 60 + c2.4));
                    }
                    statistika_od = None;
                    format!(
                        "MERANIE zdroj={zdroj} plan={} mbs={:.1} mbs_celkom={:.1} najviac_mbs={:.1} mb={:.0} trvanie_s={:.1} \
                         rtt_ms={:.0} server={} strop_zariadenia={} nasycene={}{router} rusene={} {spolocne}",
                        kh::do_hhmm(plan),
                        v.mbs,
                        v.mbs_celkom,
                        v.najviac_mbs,
                        v.bajtov as f64 / 1e6,
                        v.trvanie_s,
                        v.rtt_ms,
                        v.server,
                        strop.map_or("nezname".into(), |s| format!("{s:.0}")),
                        if nasycene { "ano" } else { "nie" },
                        if filmy.is_empty() { "nie" } else { "film_krabicky" },
                    )
                }
                Err(e) => format!("MERANIE zdroj={zdroj} plan={} chyba={} {spolocne}", kh::do_hhmm(plan), e.replace(' ', "_")),
            };
            if let Err(e) = zapis(&koren, c2, zdroj, &riadok) {
                hlas(&format!("merač internetu: zápis zlyhal ({})", e.kind()));
            }
            hlas(&format!("merač internetu (H306): {riadok}"));
        }
    });
}

fn robot_den(c: Cas) -> String {
    den(c)
}

/// Čítače routera (len keď je router známy).
fn router_citace(z: &crate::siet::Zberac) -> Option<(Instant, u64, u64)> {
    let r = z.internet.zamkni().router.clone()?;
    upnp::bajty(&r).ok().map(|(rx, tx)| (Instant::now(), rx, tx))
}

/// Minúta routera: hľadanie (pri štarte a o 6 h), čítače, vzorka, každých 5 min riadok `VYTAZENIE`.
fn minuta_routera(
    z: &crate::siet::Zberac,
    koren: &Path,
    c: Cas,
    zdroj: &str,
    hlas: &(dyn Fn(&str) + Send + Sync),
) {
    let teraz = Instant::now();
    let (router, hladat) = {
        let s = z.internet.zamkni();
        (s.router.clone(), s.router_hladat_od.is_none_or(|t| teraz >= t))
    };
    let router = match router {
        Some(r) => r,
        None if hladat => {
            let r = upnp::najdi();
            let mut s = z.internet.zamkni();
            s.router_hladat_od = Some(teraz + Duration::from_secs(6 * 3600));
            match r {
                Ok(r) => {
                    let linka = upnp::linka(&r);
                    let t = format!(
                        "UPNP stav=ano sluzba={} linka_routera_mbs={}",
                        upnp::SLUZBA,
                        linka.map_or("-".into(), |(d, h)| format!("{d:.0}/{h:.0}"))
                    );
                    s.router = Some(r.clone());
                    s.router_linka = linka;
                    drop(s);
                    let _ = zapis(koren, c, zdroj, &t);
                    hlas(&format!(
                        "merač internetu (H306): router vie UPnP – čítač bajtov raz za minútu ({t})"
                    ));
                    r
                }
                Err(e) => {
                    drop(s);
                    let t = format!("UPNP stav=nie dovod={}", e.replace(' ', "_"));
                    let _ = zapis(koren, c, zdroj, &t);
                    hlas(&format!("merač internetu (H306): {t} – ďalší pokus o 6 h"));
                    return;
                }
            }
        }
        None => return,
    };
    let citace = upnp::bajty(&router).ok();
    let mut s = z.internet.zamkni();
    let Some((rx, tx)) = citace else {
        // router prestal odpovedať – znova hľadať o 6 h
        s.router = None;
        s.citace = None;
        return;
    };
    let (_, filmy_mbs) = z.internet.filmy_teraz(&s, teraz);
    if let Some((t0, rx0, tx0)) = s.citace {
        let dt = teraz.saturating_duration_since(t0).as_secs_f64();
        if dt >= 20.0 {
            let v = Vzorka {
                dole: upnp::rozdiel(rx0, rx) as f64 * 8.0 / dt / 1e6,
                hore: upnp::rozdiel(tx0, tx) as f64 * 8.0 / dt / 1e6,
                filmy: filmy_mbs,
            };
            if s.nedavne.len() >= 5 {
                s.nedavne.pop_front();
            }
            s.nedavne.push_back((teraz, v));
            s.vzorky.push(v);
        }
    }
    s.citace = Some((teraz, rx, tx));
    if c.4 % 5 == 4 && !s.vzorky.is_empty() {
        let n = s.vzorky.len() as f64;
        let priem = |f: fn(&Vzorka) -> f64| s.vzorky.iter().map(f).sum::<f64>() / n;
        let (d, h, f) = (priem(|v| v.dole), priem(|v| v.hore), priem(|v| v.filmy));
        let dmax = s.vzorky.iter().map(|v| v.dole).fold(0.0, f64::max);
        let t = format!(
            "VYTAZENIE min={} router_dole_mbs={d:.1} router_dole_max_mbs={dmax:.1} router_hore_mbs={h:.1} filmy_mbs={f:.1} \
             filmy_najviac_mbs={:.1} domacnost_mbs={:.1}",
            s.vzorky.len(),
            s.filmy_najviac_5min,
            (d - f).max(0.0)
        );
        s.vzorky.clear();
        s.filmy_najviac_5min = 0.0;
        drop(s);
        let _ = zapis(koren, c, zdroj, &t);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> std::path::PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("orchidea-internet-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn rychlosti_ustalenie_a_percentily() {
        // 10 s po 12,5 MB (100 Mb/s), prvé 2 s pomalší rozbeh
        let mut s = vec![12_500_000u64; 10];
        s[0] = 2_000_000;
        s[1] = 8_000_000;
        let b: u64 = s.iter().sum();
        let (u, c, m) = rychlosti(&s, 10.0, b);
        assert!((u - 100.0).abs() < 1e-9 && c < 100.0 && (m - 100.0).abs() < 1e-9, "{u} {c} {m}");
        assert!(ustalene(&s, 10) && !ustalene(&s, 7));
        assert_eq!(median_p10(&[5.0, 1.0, 3.0, 2.0, 4.0]), Some((3.0, 1.0)));
        assert_eq!(median_p10(&[10.0, 20.0]), Some((15.0, 10.0)));
        assert_eq!(median_p10(&[]), None);
        assert_eq!(upnp::rozdiel(u64::from(u32::MAX) - 9, 10), 20);
        assert_eq!(rezerva(500.0), 200.0);
        assert_eq!(rezerva(50.0), 30.0);
        assert_eq!(rezerva(20.0), 20.0);
    }

    #[test]
    fn upnp_popis_a_odpoved_soap() {
        let ssdp = "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=120\r\nLocation: http://192.168.1.1:49000/igd.xml\r\n\r\n";
        assert_eq!(upnp::poloha(ssdp).as_deref(), Some("http://192.168.1.1:49000/igd.xml"));
        let xml = "<root><device><serviceList><service><serviceType>urn:schemas-upnp-org:service:Layer3Forwarding:1\
                   </serviceType><controlURL>/l3</controlURL></service><service>\
                   <serviceType>urn:schemas-upnp-org:service:WANCommonInterfaceConfig:1</serviceType>\
                   <controlURL>/upnp/control/WANCommonIFC1</controlURL></service></serviceList></device></root>";
        let r = upnp::sluzba(xml, "http://192.168.1.1:49000/igd.xml").unwrap();
        assert_eq!(r.ovladanie, "http://192.168.1.1:49000/upnp/control/WANCommonIFC1");
        assert_eq!(r.typ, "urn:schemas-upnp-org:service:WANCommonInterfaceConfig:1");
        let soap = "<s:Envelope><s:Body><u:GetTotalBytesReceivedResponse xmlns:u=\"x\">\
                    <NewTotalBytesReceived>123456</NewTotalBytesReceived></u:GetTotalBytesReceivedResponse></s:Body></s:Envelope>";
        assert_eq!(upnp::prvok(soap, "NewTotalBytesReceived"), Some("123456"));
        assert_eq!(upnp::sluzba("<root/>", "http://192.168.1.1/"), None);
    }

    /// Výpočet: kapacita 300 Mb/s → rezerva 120, dostupné 180 − domácnosť; v okne najviac 1 a bez 4K; príkaz celý deň.
    #[test]
    fn vypocet_a_koordinacia() {
        let n = Nastavenie::default();
        let u = n.ucinne((2026, 12, 18), 600, &|_| false);
        let v = vypocitaj(Some(300.0), Some(40.0), &u, false);
        assert_eq!(
            (v.rezerva_mbs, v.dostupne_mbs, v.filmy_teraz, v.kvalita),
            (Some(120.0), Some(140.0), Some(7), "4k")
        );
        assert_eq!(v.filmy_vecer, 1);
        let v = vypocitaj(Some(300.0), Some(40.0), &u, true);
        assert_eq!((v.filmy_teraz, v.kvalita), (Some(1), "1080p"));
        let v = vypocitaj(None, None, &u, false);
        assert_eq!((v.filmy_teraz, v.kvalita), (None, "-"));
        let v = vypocitaj(Some(50.0), Some(10.0), &u, false);
        assert_eq!((v.filmy_teraz, v.kvalita), (Some(0), "720p"));
        let p = Nastavenie::z_textu(
            "prikaz=filmy_naraz_najviac=2; plati_do=2026-12-20 23:00\nprikaz=rezerva_domacnost=60Mb/s\n",
        );
        let u = p.ucinne((2026, 12, 18), 600, &|_| false);
        let v = vypocitaj(Some(300.0), None, &u, false);
        assert_eq!((v.rezerva_mbs, v.filmy_teraz), (Some(60.0), Some(2)));
        // koordinácia: poradie prihlásenia, človek na krabičke bez Hýfy zaberá miesto
        let hyfa =
            |film: bool| Hlasenie { hyfa: true, film, film_clovek: false, rezim: Some(kh::RezimHyfy::Plna) };
        let clovek =
            Hlasenie { hyfa: false, film: true, film_clovek: true, rezim: Some(kh::RezimHyfy::Vypnuta) };
        let mut k = Koordinacia::default();
        let t = Instant::now();
        assert_eq!(k.ziadost("02", hyfa(false), t, (Some(1), 1), &[]), (true, true));
        assert_eq!(k.ziadost("05", hyfa(false), t, (Some(1), 1), &[]), (false, false));
        assert_eq!(k.ziadost("05", hyfa(false), t, (Some(2), 1), &[]), (true, false));
        assert_eq!(
            k.ziadost("02", hyfa(true), t, (Some(1), 1), &["06".into()]),
            (false, false),
            "06 hrá (človek)"
        );
        // H334: krabička bez plnej Hýfy nesmie skúšobný film nikdy (Hýfa, ktorá sa práve zapína, počká)
        assert_eq!(k.ziadost("06", clovek, t, (Some(1), 1), &[]), (false, false));
        // 02 prestane pýtať (vypnutá) → 05 na rade
        let neskor = t + Duration::from_secs(7 * 60);
        assert_eq!(k.ziadost("05", hyfa(false), neskor, (Some(1), 1), &[]), (true, true));
        assert_eq!(k.popis(), "05");
    }

    /// **H334:** viac krabičiek s Hýfou naraz – filmy človeka (aj na krabičke s Hýfou) zaberajú miesto prvé, v okne
    /// domácnosti najviac jeden film za celú domácnosť, sledovanie nie je v poradí, súčet nikdy nad N.
    #[test]
    fn h334_koordinacia_viac_krabiciek() {
        use kh::RezimHyfy as R;
        let h = |hyfa: bool, film: bool, film_clovek: bool, rezim: R| Hlasenie {
            hyfa,
            film,
            film_clovek,
            rezim: Some(rezim),
        };
        let t = Instant::now();
        let mut k = Koordinacia::default();
        // ráno: 02, 05, 06 s plnou Hýfou, 03 a 04 len sledujú; deň bez obmedzenia
        for kto in ["02 X96", "05 RPi 400", "06 RPi 5"] {
            assert!(k.ziadost(kto, h(true, false, false, R::Plna), t, (None, 1), &[]).0, "{kto}");
        }
        for kto in ["03 RPi 3 B+", "04 RPi 3 B+"] {
            assert_eq!(
                k.ziadost(kto, h(false, false, false, R::Sledovanie), t, (None, 1), &[]),
                (false, false)
            );
        }
        assert_eq!(k.popis(), "02 X96 > 05 RPi 400 > 06 RPi 5 sledovanie=03,04");
        // deň, N = 2: prvé dve v poradí
        let n2 = (Some(2), 1);
        let smie: Vec<bool> = ["02 X96", "05 RPi 400", "06 RPi 5"]
            .iter()
            .map(|kto| k.ziadost(kto, h(true, false, false, R::Plna), t, n2, &[]).0)
            .collect();
        assert_eq!(smie, vec![true, true, false]);
        // večer (N = 1): človek pozerá na 02 (krabička s Hýfou) → nikto ďalší, ani 05
        let vecer = (Some(1), 1);
        assert_eq!(
            k.ziadost("02 X96", h(true, true, true, R::Plna), t, vecer, &[]),
            (true, true),
            "02 sama sebe miesto neberie"
        );
        assert_eq!(k.ziadost("05 RPi 400", h(true, false, false, R::Plna), t, vecer, &[]), (false, false));
        assert_eq!(k.ziadost("06 RPi 5", h(true, false, false, R::Plna), t, vecer, &[]), (false, false));
        // človek pozerá na krabičke, ktorá Hýfu len sleduje (film len z FILM_SIET_TEPLO aj z otázky)
        assert_eq!(k.ziadost("02 X96", h(true, false, false, R::Plna), t, vecer, &[]), (true, true));
        assert_eq!(
            k.ziadost("04 RPi 3 B+", h(false, true, true, R::Sledovanie), t, vecer, &[]),
            (false, false)
        );
        assert_eq!(
            k.ziadost("02 X96", h(true, false, false, R::Plna), t, vecer, &[]),
            (false, false),
            "04 hrá"
        );
        assert_eq!(
            k.ziadost("04 RPi 3 B+", h(false, false, false, R::Sledovanie), t, vecer, &[]),
            (false, false)
        );
        assert_eq!(
            k.ziadost("02 X96", h(true, false, false, R::Plna), t, vecer, &["01 ODROID".into()]),
            (false, false)
        );
        // film Hýfy na 05 (nie človek) miesto nezaberá navyše – 05 je v poradí
        assert_eq!(
            k.ziadost("05 RPi 400", h(true, true, false, R::Plna), t, n2, &["05 RPi 400".into()]),
            (true, false)
        );
        assert_eq!(
            k.ziadost("02 X96", h(true, false, false, R::Plna), t, n2, &["05 RPi 400".into()]),
            (true, true)
        );
        // starý KLÍČ bez poľa film_clovek: film krabičky bez Hýfy je človeka
        let stary = Hlasenie::zo_spravy(&Sprava::nova().s("hyfa", "0").s("film", "1"));
        assert_eq!((stary.film_clovek, stary.rezim), (true, None));
        let stary = Hlasenie::zo_spravy(&Sprava::nova().s("hyfa", "1").s("film", "1"));
        assert!(!stary.film_clovek, "starý KLÍČ s Hýfou – film Hýfy");
        let novy = Hlasenie::zo_spravy(
            &Sprava::nova().s("hyfa", "1").s("film", "1").s("film_clovek", "1").s("rezim", "plna"),
        );
        assert_eq!((novy.film_clovek, novy.rezim), (true, Some(R::Plna)));
    }

    /// **H334:** súčet filmov nikdy neprekročí N – náhodné hlásenia piatich krabičiek (každá sa pýta v inom poradí),
    /// rozhodnutia v jednom kole, kontrola ako by krabičky naozaj hrali.
    #[test]
    fn h334_koordinacia_nikdy_nad_n() {
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut dalsie = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mena = ["02 X96", "03 RPi 3", "04 RPi 3", "05 RPi 400", "06 RPi 5"];
        let t = Instant::now();
        for kolo in 0..2000 {
            let mut k = Koordinacia::default();
            let n = (dalsie() % 4) as u32;
            // hlásenia: plná Hýfa (smie hrať) alebo nie; film človeka náhodne
            let hl: Vec<Hlasenie> = (0..5)
                .map(|_| {
                    let hyfa = dalsie() % 3 != 0;
                    let clovek = dalsie() % 4 == 0;
                    Hlasenie { hyfa, film: clovek, film_clovek: clovek, rezim: None }
                })
                .collect();
            // prihlásenie v náhodnom poradí, potom ešte raz každá – rozhodnutie
            let mut por: Vec<usize> = (0..5).collect();
            for i in (1..5).rev() {
                por.swap(i, (dalsie() % (i as u64 + 1)) as usize);
            }
            for &i in &por {
                k.ziadost(mena[i], hl[i], t, (Some(n), n), &[]);
            }
            let mut hyfa_hra = 0;
            for &i in &por {
                let (smie, _) = k.ziadost(mena[i], hl[i], t, (Some(n), n), &[]);
                if smie && hl[i].hyfa && !hl[i].film_clovek {
                    hyfa_hra += 1;
                }
            }
            let ludske = hl.iter().filter(|h| h.film_clovek).count();
            assert!(
                hyfa_hra + ludske <= (n as usize).max(ludske),
                "kolo {kolo}: N={n} hyfa={hyfa_hra} clovek={ludske} {hl:?}"
            );
        }
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn statistika_kapacita_a_suhrn_sa_neprepise() {
        let k = docasny("suhrn");
        let d = (2026, 12, 17);
        for (zdroj, cas, mbs, strop) in [
            ("07", (1, 30), 280.0, "300"),
            ("07", (3, 30), 290.0, "300"),
            ("07", (10, 30), 200.0, "300"),
            ("pc", (1, 31), 480.0, "nezname"),
            ("pc", (21, 31), 300.0, "nezname"),
        ] {
            let c = (d.0, d.1, d.2, cas.0, cas.1, 5);
            zapis(
                &k,
                c,
                zdroj,
                &format!("MERANIE zdroj={zdroj} plan=x mbs={mbs} strop_zariadenia={strop} nasycene=nie"),
            )
            .unwrap();
        }
        zapis(&k, (2026, 12, 17, 18, 4, 0), "07", "VYTAZENIE min=5 router_dole_mbs=50.0 router_dole_max_mbs=80.0 filmy_mbs=10.0 filmy_najviac_mbs=60.0 domacnost_mbs=40.0").unwrap();
        zapis(&k, (2026, 12, 17, 0, 1, 0), "07", "UPNP stav=nie dovod=bez_odpovede_ssdp").unwrap();
        zapis(&k, (2026, 12, 17, 0, 2, 0), "07", "MERANIE zdroj=07 plan=01:30 chyba=x").unwrap();
        let m = nacitaj_merania(&k, (2026, 12, 18));
        assert_eq!(m.len(), 5);
        assert_eq!(m[0].strop, Some(300.0));
        let (kap, popis) = kapacita(&m).unwrap();
        assert_eq!((kap, popis.as_str()), (480.0, "zdroj=pc meranie=nocne n=1"), "PC má vyšší strop");
        let n = Nastavenie::default();
        let st = statistika(&m, &n);
        let kluc = ("07".to_string(), Obdobie::Bezne, DruhDna::Pracovny, CastDna::Noc);
        assert_eq!(st[&kluc], (2, 285.0, 280.0));
        assert_eq!(dokonci_suhrny(&k, (2026, 12, 18), &n), vec!["2026-12-17".to_string()]);
        let s = std::fs::read_to_string(k.join("SIET_INTERNET_SUHRN_2026-12-17.txt")).unwrap();
        assert!(s.contains("SIET_INTERNET_STAT zdroj=07 obdobie=bezne druh=pracovny cast=noc n=2 median_mbs=285.0 p10_mbs=280.0"), "{s}");
        assert!(s.contains("vecer: priemer 40.0 Mb/s · najviac 80.0 Mb/s"), "{s}");
        assert!(s.contains("router UPnP: stav=nie dovod=bez_odpovede_ssdp"), "{s}");
        assert!(
            s.contains("kapacita linky: 480 Mb/s (zdroj=pc meranie=nocne n=1) · rezerva domácnosti 192 Mb/s"),
            "{s}"
        );
        assert!(s.contains("SIET_INTERNET_SUHRN den=2026-12-17 merani=5 merani_07=3 merani_pc=2"), "{s}");
        // denník pribúda, súhrn sa neprepíše
        zapis(&k, (2026, 12, 17, 23, 0, 0), "07", "MERANIE zdroj=07 plan=x mbs=1").unwrap();
        assert!(dokonci_suhrny(&k, (2026, 12, 18), &n).is_empty());
        assert_eq!(std::fs::read_to_string(k.join("SIET_INTERNET_SUHRN_2026-12-17.txt")).unwrap(), s);
        let _ = std::fs::remove_dir_all(&k);
    }

    /// HYFA.TXT PC → server → pokyn krabičke; chýbajúci súbor = predvolené hodnoty a riadok raz.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn hyfa_txt_pc_server_pokyn() {
        let rpi = docasny("rpi");
        let (pc, sv) = (rpi.join("ZBER_MERANI"), docasny("sv"));
        std::fs::create_dir_all(&pc).unwrap();
        let (ipc, isv) = (Internet::default(), Internet::default());
        assert!(ipc.hyfa.nove_hlasenie(&pc, false).unwrap().contains("HYFA.TXT nie je"));
        assert_eq!(ipc.hyfa.nove_hlasenie(&pc, false), None, "raz");
        std::fs::write(rpi.join("Hyfa.txt"), "internet_prednost=18:00-22:00\nfilmy_naraz_najviac=1\nzle\n")
            .unwrap();
        assert!(ipc.hyfa.nove_hlasenie(&pc, false).unwrap().contains("s chybami"));
        struct Pam<'a>(&'a Path, &'a Internet);
        impl crate::synchronizacia::Server for Pam<'_> {
            fn bajty(&mut self, _: &Sprava) -> Result<Vec<u8>, String> {
                Err("-".into())
            }
            fn text(&mut self, s: &Sprava) -> Result<String, String> {
                match s.pole("ziadost") {
                    Some(kh::ZIADOST_ODTLACOK) => {
                        Ok(format!("ok odtlacok={}", self.1.hyfa.odtlacok_servera(self.0)))
                    }
                    Some(kh::ZIADOST_NASTAV) => {
                        self.1.hyfa.prijmi_od_pc(self.0, &s.obsah).map(|(o, _)| format!("ok odtlacok={o}"))
                    }
                    _ => Err("?".into()),
                }
            }
        }
        let mut server = Pam(&sv, &isv);
        assert!(ipc.hyfa.posli_serveru(&mut server, &pc).unwrap().is_some());
        assert!(ipc.hyfa.posli_serveru(&mut server, &pc).unwrap().is_none(), "bez zmeny nič");
        // server po reštarte zo slotu
        let nove = Internet::default();
        let (n, je) = nove.hyfa.nastavenie(&sv, true);
        assert!(je);
        assert_eq!(n.internet_prednost, (1080, 1320));
        assert!(crate::synchronizacia::zoznam(&sv).is_empty(), "mimo zrkadleného stromu");
        // pokyn krabičke: prvá s Hýfou smie večer, druhá nie
        let c = (2026, 12, 18, 18, 30, 0);
        let s = |hyfa| Sprava::nova().s("ziadost", kh::ZIADOST).s("hyfa", hyfa).s("film", "0");
        let (t, riadky) = isv.pokyn_krabicke(&sv, true, c, "02 X96", &s("1"));
        let p = Pokyn::z_textu(&t).unwrap();
        assert_eq!(
            (p.zdroj.as_str(), p.prednost, p.smie_film, p.vecer_smie_film, p.hyfa_rezim),
            ("HYFA.TXT", (1080, 1320), true, true, None)
        );
        assert!(riadky[0].starts_with("HYFA_KRABICKA cislo=02 dialka=- hlasi=- hyfa=1 film=0"), "{riadky:?}");
        assert!(riadky[1].starts_with("VYPOCET kapacita_mbs=- "), "{riadky:?}");
        let p = Pokyn::z_textu(&isv.pokyn_krabicke(&sv, true, c, "05 RPi 400", &s("1")).0).unwrap();
        assert_eq!((p.smie_film, p.vecer_smie_film, p.filmy_naraz), (false, false, Some(1)));
        // H334: Hýfa na diaľku – nový HYFA.TXT od PC, režim podľa čísla krabičky; krabička bez čísla vypnutá
        std::fs::write(
            rpi.join("Hyfa.txt"),
            "internet_prednost=18:00-22:00\nhyfa_krabicky=02,03:sledovanie,04:sledovanie,05,06\n",
        )
        .unwrap();
        assert!(
            ipc.hyfa
                .nove_hlasenie(&pc, false)
                .unwrap()
                .contains("Hýfa na diaľku 02,03:sledovanie,04:sledovanie,05,06")
        );
        assert!(ipc.hyfa.posli_serveru(&mut server, &pc).unwrap().is_some());
        let rezim =
            |kto: &str| Pokyn::z_textu(&isv.pokyn_krabicke(&sv, true, c, kto, &s("0")).0).unwrap().hyfa_rezim;
        use kh::RezimHyfy as R;
        assert_eq!(rezim("02 X96 Max Plus (46-00-00-00-00-02)"), Some(R::Plna));
        assert_eq!(rezim("03 RPi 3 B+ kovový chladič (b8-27-eb-00-00-03)"), Some(R::Sledovanie));
        assert_eq!(rezim("06 RPi 5 (2c-cf-67-00-00-06)"), Some(R::Plna));
        assert_eq!(rezim("01 ODROID C4 (00-1e-06-00-00-01)"), Some(R::Vypnuta));
        assert_eq!(rezim("rpi-5 (bez mena)"), Some(R::Vypnuta), "krabička bez čísla");
        let (t, riadky) = isv.pokyn_krabicke(&sv, true, c, "06 RPi 5 (2c-cf-67-00-00-06)", &s("0"));
        assert!(!Pokyn::z_textu(&t).unwrap().smie_film, "Hýfa sa ešte len zapína – film až po ďalšej otázke");
        assert!(riadky.is_empty(), "rovnaký stav – nič nové do denníka: {riadky:?}");
        // PC bez súboru po zmazaní – predvolené
        std::fs::remove_file(rpi.join("Hyfa.txt")).unwrap();
        let (n, je) = ipc.hyfa.nastavenie(&pc, false);
        assert!(!je && n == Nastavenie::default());
        let _ = std::fs::remove_dir_all(&rpi);
        let _ = std::fs::remove_dir_all(&sv);
    }
}
