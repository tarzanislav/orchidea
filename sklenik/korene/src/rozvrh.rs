//! **H335 – rozvrh práce krabičiek a stratégia obrázkov šetriča** (vlastník 19. 12. 2026 17:22–17:33: „rozdeľ im
//! činnosti … urob rozvrh, čo ktorá krabička bude robiť“, „treba určiť strop a možno neskôr dopĺňať každý mesiac
//! 3–4–5–10 – nejakú stratégiu“, „aby to fungovalo nezávisle a autonómne“).
//!
//! `ROZVRH.TXT` leží **vedľa `HYFA.TXT`** (vedľa priečinka meraní na PC); zberač na PC ho pri zmene odovzdá serveru
//! zberača (rovnaký postup ako `HYFA.TXT` – odtlačok, slot mimo zrkadleného stromu). Súbor nemusí byť: platí
//! zabudovaný rozvrh [`PREDVOLENY`]. Chybný riadok sa preskočí (popis v [`Rozvrh::chyby`]), ostatné platia.
//!
//! ```text
//! okno_domacnosti=17:00-23:00      v tomto čase sa zo zdrojov nesťahuje nič (bez riadku: prednosť z HYFA.TXT)
//! na_krabicke=80                   strop obrázkov jedného balíka na karte krabičky
//! vymena_mesacne=10                koľko obrázkov balíka sa na krabičke mesačne vymení (staršie von, iné dnu)
//! zbierka_zaklad=240               do tohto počtu sa zbierka balíka na serveri zberača naplní bez mesačného stropu
//! zbierka_mesacne=8                potom najviac toľko nových obrázkov balíka za kalendárny mesiac
//! zbierka_strop=600                konečný strop zbierky balíka (v priečinku meraní sa nič nemaže – len sa prestane)
//! krabicka=06 uloha=zber zdroje=met,aic,cma,webumenia teplo_najviac=60 plagaty_pre=02
//! krabicka=05 uloha=nahradnik teplo_najviac=55
//! ```
//!
//! - **Jeden zdroj – jeden pracovník** ([`Rozvrh::rozdel`]): limit zdrojov platí na domáce pripojenie, preto zdroj
//!   nikdy nesťahujú dve zariadenia naraz. Zdroj má krabička, ktorej je zapísaný; keď je teplá, mlčí, má ju človek
//!   alebo zber ešte nevie, prevezme ho prvý schopný náhradník, nakoniec server zberača ([`ZBERAC`]).
//! - **Čas** ([`Rozvrh::smie_teraz`]): mimo okna domácnosti a mimo okien meraní internetu.
//! - **Rozhoduje zberač** (spoločná pamäť), krabička len vykoná pridelenú prácu podľa svojich pravidiel (človek
//!   a teplo majú prednosť).
//! - Do denníka len čísla krabičiek, mená zdrojov a počty.

use std::path::{Path, PathBuf};

/// Meno súboru vedľa priečinka meraní (bez ohľadu na veľkosť písmen).
pub const SUBOR: &str = "ROZVRH.TXT";
/// Najväčší súbor.
pub const NAJVIAC: usize = 16 << 10;
/// PC sa pýta servera na odtlačok jeho rozvrhu.
pub const ZIADOST_ODTLACOK: &str = "rozvrh-odtlacok";
/// PC posiela serveru rozvrh.
pub const ZIADOST_NASTAV: &str = "rozvrh-nastav";
/// Meno slotu na serveri.
pub const SLOT: &str = "rozvrh";
const ZNACKA: &[u8; 4] = b"ORZ1";
/// Meno servera zberača v rozvrhu – posledný náhradník každého zdroja.
pub const ZBERAC: &str = "zberac";
/// Zdroje obrázkov, ktoré systém pozná (predpona parametra balíka – `setrice::zdroj_parametra`).
pub const ZDROJE: [&str; 5] = ["commons", "met", "aic", "cma", "webumenia"];

/// **Zabudovaný rozvrh v1** (`setrice/ROZVRH.TXT` v repozitári – návrh vlastníka a vlákna A 19. 12. 2026; zároveň
/// vzor vlastného súboru) – platí, kým `ROZVRH.TXT` nie je. Stropy teploty sú odhad (rozhodne meranie krabičiek).
pub const PREDVOLENY: &str = include_str!("../../../setrice/ROZVRH.TXT");

// ---------------------------------------------------------------------------------------------------------------
// Súbor (PC → server)
// ---------------------------------------------------------------------------------------------------------------

/// Obsah `ROZVRH.TXT` (`None` = súbor nie je – zabudovaný rozvrh). `Debug` bez obsahu.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Subor {
    pub text: Option<String>,
}

impl std::fmt::Debug for Subor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Subor({})", self.popis())
    }
}

impl Subor {
    /// Zápis: značka, 0 (súbor nie je) alebo 1 a text.
    pub fn do_bajtov(&self) -> Vec<u8> {
        let mut v = ZNACKA.to_vec();
        match &self.text {
            None => v.push(0),
            Some(t) => {
                v.push(1);
                v.extend_from_slice(t.as_bytes());
            }
        }
        v
    }

    pub fn z_bajtov(d: &[u8]) -> Result<Subor, &'static str> {
        let z = d.strip_prefix(ZNACKA.as_slice()).ok_or("ROZVRH.TXT bez značky")?;
        match z.split_first() {
            Some((&0, [])) => Ok(Subor { text: None }),
            Some((&1, t)) => Ok(Subor { text: Some(over_text(t)?) }),
            _ => Err("ROZVRH.TXT je neúplný"),
        }
    }

    pub fn odtlacok(&self) -> String {
        crate::domov::odtlacok(&self.do_bajtov())
    }

    pub fn popis(&self) -> String {
        match &self.text {
            Some(t) => format!("súbor {} B", t.len()),
            None => "súbor nie je (zabudovaný rozvrh)".into(),
        }
    }

    /// Rozvrh zo súboru (chýbajúci súbor = zabudovaný).
    pub fn rozvrh(&self) -> Rozvrh {
        Rozvrh::z_textu(self.text.as_deref().unwrap_or(PREDVOLENY))
    }
}

fn over_text(d: &[u8]) -> Result<String, &'static str> {
    if d.len() > NAJVIAC {
        return Err("súbor je väčší ako 16 KiB");
    }
    String::from_utf8(d.to_vec()).map_err(|_| "súbor nie je v kódovaní UTF-8 (uložte ho ako UTF-8)")
}

/// Cesta k `ROZVRH.TXT` vedľa priečinka meraní `koren`.
pub fn cesta_vedla(koren: &Path) -> Option<PathBuf> {
    crate::domov::najdi_subor(koren.parent()?, SUBOR)
}

/// **PC:** súbor vedľa priečinka meraní a dôvod odmietnutia (odmietnutý = „súbor nie je“).
pub fn zo_suboru(koren: &Path) -> (Subor, Option<&'static str>) {
    let Some(c) = cesta_vedla(koren) else { return (Subor::default(), None) };
    match crate::domov::citaj_subor_najviac(&c, NAJVIAC)
        .map_err(|_| "súbor sa nedá prečítať")
        .and_then(|b| over_text(&b))
    {
        Ok(t) => (Subor { text: Some(t) }, None),
        Err(e) => (Subor::default(), Some(e)),
    }
}

/// **PC:** podpis súboru (cesta, veľkosť, čas zmeny) – rovnaký = bez čítania.
pub fn podpis(koren: &Path) -> Option<(String, u64, u128)> {
    let c = cesta_vedla(koren)?;
    let md = std::fs::metadata(&c).ok()?;
    let cas = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |t| t.as_nanos());
    Some((c.to_string_lossy().to_string(), md.len(), cas))
}

/// Posledný súbor zo slotov [`SLOT`] v priečinku `d` (server).
pub fn citaj_slot(d: &Path) -> Option<Subor> {
    Subor::z_bajtov(&crate::domov::citaj_slot_zapisu(d, SLOT)?).ok()
}

/// Uloží súbor do staršieho slotu [`SLOT`] v priečinku `d` (server).
pub fn uloz_slot(d: &Path, s: &Subor) -> std::io::Result<()> {
    crate::domov::uloz_slot_zapisu(d, SLOT, &s.do_bajtov())
}

// ---------------------------------------------------------------------------------------------------------------
// Stratégia obrázkov
// ---------------------------------------------------------------------------------------------------------------

/// **Stratégia obrázkov šetriča** – čísla a zdôvodnenie:
///
/// - `na_krabicke` **80**: obrázok sa strieda po 30 s a obraz sa vypína najskôr 30 min po začiatku šetriča – jedno
///   sedenie ukáže najviac 60 obrázkov, 80 (40 min) teda stačí na celé sedenie bez opakovania s rezervou; štyri balíky po 80
///   obrázkoch (priemer zbierky 19. 12.: 0,42 MB na obrázok) sú asi 134 MB – pod stropom karty 150 MiB.
/// - `vymena_mesacne` **10**: osmina balíka mesačne – šetrič sa mení, karta sa neprepisuje zbytočne.
/// - `zbierka_zaklad` **240**: zásoba na 16 mesiacov výmen bez jediného sťahovania.
/// - `zbierka_mesacne` **8** (vlastník: „3–4–5–10“) a `zbierka_strop` **600** na balík (štyri balíky asi 1 GB).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Strategia {
    pub na_krabicke: usize,
    pub vymena_mesacne: usize,
    pub zbierka_zaklad: usize,
    pub zbierka_mesacne: usize,
    pub zbierka_strop: usize,
}

impl Default for Strategia {
    fn default() -> Strategia {
        Strategia {
            na_krabicke: 80,
            vymena_mesacne: 10,
            zbierka_zaklad: 240,
            zbierka_mesacne: 8,
            zbierka_strop: 600,
        }
    }
}

impl Strategia {
    /// **Smie do zbierky balíka pribudnúť ďalší obrázok?** `pocet` = obrázkov balíka v zbierke, `tento_mesiac` =
    /// z nich pribudlo v tomto kalendárnom mesiaci. Keď nie, zdroj sa **vôbec nepýta** (ani na zoznam).
    pub fn smie_pribudnut(&self, pocet: usize, tento_mesiac: usize) -> bool {
        pocet < self.zbierka_strop && (pocet < self.zbierka_zaklad || tento_mesiac < self.zbierka_mesacne)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Rozvrh
// ---------------------------------------------------------------------------------------------------------------

/// Úloha krabičky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Uloha {
    /// sťahuje a upravuje obrázky svojich zdrojov, výsledky posiela zberaču
    Zber,
    /// prevezme zdroj krabičky, ktorá práve nemôže
    Nahradnik,
    /// len kopíruje hotové súbory zo zberača
    Kopia,
    /// len sledovanie (merania)
    Sledovanie,
    /// zatiaľ nič
    Nic,
}

impl Uloha {
    pub fn meno(self) -> &'static str {
        match self {
            Uloha::Zber => "zber",
            Uloha::Nahradnik => "nahradnik",
            Uloha::Kopia => "kopia",
            Uloha::Sledovanie => "sledovanie",
            Uloha::Nic => "nic",
        }
    }

    pub fn z_mena(t: &str) -> Option<Uloha> {
        [Uloha::Zber, Uloha::Nahradnik, Uloha::Kopia, Uloha::Sledovanie, Uloha::Nic]
            .into_iter()
            .find(|u| u.meno() == t)
    }
}

/// Riadok `krabicka=` rozvrhu.
#[derive(Debug, Clone, PartialEq)]
pub struct Krabicka {
    /// číslo krabičky (`06`)
    pub cislo: String,
    pub uloha: Uloha,
    /// zdroje pri úlohe zber
    pub zdroje: Vec<String>,
    /// teplotný strop práce (°C); bez neho len strop strážcu krabičky
    pub teplo_najviac: Option<f64>,
    /// krabičky, pre ktoré pripravuje plagáty v cieľovej veľkosti
    pub plagaty_pre: Vec<String>,
}

/// Rozobraný `ROZVRH.TXT`.
#[derive(Debug, Clone, PartialEq)]
pub struct Rozvrh {
    pub strategia: Strategia,
    /// okno domácnosti (minúty dňa); `None` = prednosť z `HYFA.TXT`
    pub okno_domacnosti: Option<(u32, u32)>,
    pub krabicky: Vec<Krabicka>,
    /// preskočené riadky
    pub chyby: Vec<String>,
}

/// Stav krabičky, ako ho pozná zberač.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stav<'a> {
    pub cislo: &'a str,
    /// ozvala sa nedávno
    pub zije: bool,
    /// krabička ohlásila, že zber vie (novšia verzia)
    pub vie_zber: bool,
    /// teplota procesora (°C)
    pub teplota: Option<f64>,
    /// krabičku má človek (kláves, film)
    pub clovek: bool,
}

/// Pridelenie zdroja.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pridel {
    pub zdroj: String,
    /// číslo krabičky alebo [`ZBERAC`]
    pub kto: String,
    /// prečo nie krabička z rozvrhu (prázdne = podľa rozvrhu)
    pub dovod: &'static str,
}

fn cislo_krabicky(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty() && t.len() <= 3 && t.bytes().all(|b| b.is_ascii_digit())).then(|| format!("{t:0>2}"))
}

fn pocet(v: &str, od: usize, po: usize) -> Option<usize> {
    v.trim().parse::<usize>().ok().filter(|n| (od..=po).contains(n))
}

impl Default for Rozvrh {
    fn default() -> Rozvrh {
        Rozvrh::z_textu(PREDVOLENY)
    }
}

impl Rozvrh {
    /// Rozbor textu; chybné riadky sa preskočia (popis v [`Rozvrh::chyby`]).
    pub fn z_textu(t: &str) -> Rozvrh {
        let mut r = Rozvrh {
            strategia: Strategia::default(),
            okno_domacnosti: None,
            krabicky: Vec::new(),
            chyby: Vec::new(),
        };
        for (i, riadok) in t.trim_start_matches('\u{feff}').lines().enumerate() {
            let riadok = riadok.split_once('#').map_or(riadok, |(a, _)| a).trim();
            if riadok.is_empty() {
                continue;
            }
            let c = i + 1;
            if let Err(e) = r.riadok(riadok) {
                r.chyby.push(format!("riadok {c}: {e}"));
            }
        }
        // strop zbierky nikdy pod základom, výmena najviac celý balík
        let s = &mut r.strategia;
        s.zbierka_strop = s.zbierka_strop.max(s.zbierka_zaklad);
        s.vymena_mesacne = s.vymena_mesacne.min(s.na_krabicke);
        r
    }

    fn riadok(&mut self, riadok: &str) -> Result<(), String> {
        let (k, v) = riadok.split_once('=').ok_or("chýba „=“")?;
        let (k, v) = (k.trim(), v.trim());
        let zle = || format!("neplatná hodnota „{k}“");
        let s = &mut self.strategia;
        match k {
            "okno_domacnosti" => self.okno_domacnosti = Some(crate::hyfa::okno(v).ok_or_else(zle)?),
            "na_krabicke" => s.na_krabicke = pocet(v, 10, 500).ok_or_else(zle)?,
            "vymena_mesacne" => s.vymena_mesacne = pocet(v, 0, 500).ok_or_else(zle)?,
            "zbierka_zaklad" => s.zbierka_zaklad = pocet(v, 0, 5000).ok_or_else(zle)?,
            "zbierka_mesacne" => s.zbierka_mesacne = pocet(v, 0, 100).ok_or_else(zle)?,
            "zbierka_strop" => s.zbierka_strop = pocet(v, 0, 5000).ok_or_else(zle)?,
            "krabicka" => {
                let kr = self.krabicka(v)?;
                self.krabicky.push(kr);
            }
            _ => return Err(format!("neznámy kľúč „{}“", k.chars().take(30).collect::<String>())),
        }
        Ok(())
    }

    /// `06 uloha=zber zdroje=met,aic teplo_najviac=60 plagaty_pre=02` → krabička; zdroj smie mať len jedna.
    fn krabicka(&self, v: &str) -> Result<Krabicka, String> {
        let mut casti = v.split_whitespace();
        let cislo = casti.next().and_then(cislo_krabicky).ok_or("krabička bez čísla")?;
        if self.krabicky.iter().any(|k| k.cislo == cislo) {
            return Err(format!("krabička {cislo} je v rozvrhu dvakrát"));
        }
        let mut kr = Krabicka {
            cislo,
            uloha: Uloha::Nic,
            zdroje: Vec::new(),
            teplo_najviac: None,
            plagaty_pre: Vec::new(),
        };
        for c in casti {
            let (k, h) = c.split_once('=').ok_or("časť bez „=“")?;
            match k {
                "uloha" => kr.uloha = Uloha::z_mena(h).ok_or("neznáma úloha")?,
                "zdroje" => {
                    for z in h.split(',').filter(|z| !z.is_empty()) {
                        if !ZDROJE.contains(&z) {
                            return Err("neznámy zdroj".into());
                        }
                        if kr.zdroje.iter().any(|x| x == z)
                            || self.krabicky.iter().any(|k| k.zdroje.iter().any(|x| x == z))
                        {
                            return Err(format!(
                                "zdroj {z} už má iná krabička (jeden zdroj – jeden pracovník)"
                            ));
                        }
                        kr.zdroje.push(z.to_string());
                    }
                }
                "teplo_najviac" => {
                    kr.teplo_najviac = Some(
                        h.replace(',', ".")
                            .parse::<f64>()
                            .ok()
                            .filter(|t| (30.0..=85.0).contains(t))
                            .ok_or("teplo_najviac mimo 30 – 85 °C")?,
                    )
                }
                "plagaty_pre" => {
                    kr.plagaty_pre =
                        h.split(',').map(cislo_krabicky).collect::<Option<Vec<_>>>().ok_or("plagaty_pre")?
                }
                _ => return Err("neznáma časť riadku krabičky".into()),
            }
        }
        if kr.uloha != Uloha::Zber && !kr.zdroje.is_empty() {
            return Err("zdroje má len úloha zber".into());
        }
        Ok(kr)
    }

    /// Okno domácnosti: z rozvrhu, inak prednosť z `HYFA.TXT`.
    pub fn okno(&self, prednost_hyfy: (u32, u32)) -> (u32, u32) {
        self.okno_domacnosti.unwrap_or(prednost_hyfy)
    }

    /// **Smie sa teraz sťahovať zo zdrojov?** Mimo okna domácnosti a mimo okien meraní internetu; inak dôvod.
    pub fn smie_teraz(
        &self,
        minuta_dna: u32,
        prednost_hyfy: (u32, u32),
        okna_merani: &[(u32, u32)],
    ) -> Result<(), &'static str> {
        if crate::hyfa::v_okne(minuta_dna, self.okno(prednost_hyfy)) {
            return Err("okno domácnosti");
        }
        if okna_merani.iter().any(|o| crate::hyfa::v_okne(minuta_dna, *o)) {
            return Err("meranie internetu");
        }
        Ok(())
    }

    /// Krabička rozvrhu podľa čísla.
    pub fn krabicka_cislo(&self, cislo: &str) -> Option<&Krabicka> {
        let c = cislo_krabicky(cislo)?;
        self.krabicky.iter().find(|k| k.cislo == c)
    }

    /// **Rozdelenie zdrojov** podľa stavu krabičiek – každý zdroj z [`ZDROJE`] má práve jedného pracovníka: krabičku
    /// z rozvrhu, keď môže; inak prvého schopného náhradníka (poradie súboru); inak server zberača.
    pub fn rozdel(&self, stavy: &[Stav<'_>]) -> Vec<Pridel> {
        let preco_nie = |k: &Krabicka| -> Option<&'static str> {
            let Some(s) = stavy.iter().find(|s| cislo_krabicky(s.cislo).as_deref() == Some(k.cislo.as_str()))
            else {
                return Some("krabička mlčí");
            };
            if !s.zije {
                Some("krabička mlčí")
            } else if !s.vie_zber {
                Some("krabička zber ešte nevie")
            } else if s.clovek {
                Some("krabičku má človek")
            } else {
                match (s.teplota, k.teplo_najviac) {
                    (None, _) => Some("teplota krabičky nie je známa"),
                    (Some(t), Some(strop)) if t >= strop => Some("krabička je teplá"),
                    _ => None,
                }
            }
        };
        ZDROJE
            .iter()
            .map(|z| {
                let vlastnik =
                    self.krabicky.iter().find(|k| k.uloha == Uloha::Zber && k.zdroje.iter().any(|x| x == z));
                let dovod = match vlastnik {
                    None => "zdroj nemá v rozvrhu krabičku",
                    Some(k) => match preco_nie(k) {
                        None => return Pridel { zdroj: z.to_string(), kto: k.cislo.clone(), dovod: "" },
                        Some(d) => d,
                    },
                };
                let nahradnik =
                    self.krabicky.iter().find(|k| k.uloha == Uloha::Nahradnik && preco_nie(k).is_none());
                Pridel {
                    zdroj: z.to_string(),
                    kto: nahradnik.map_or_else(|| ZBERAC.to_string(), |k| k.cislo.clone()),
                    dovod,
                }
            })
            .collect()
    }

    /// Zdroje, ktoré má podľa [`Rozvrh::rozdel`] pracovník `kto`.
    pub fn zdroje_pre(&self, kto: &str, stavy: &[Stav<'_>]) -> Vec<String> {
        self.rozdel(stavy).into_iter().filter(|p| p.kto == kto).map(|p| p.zdroj).collect()
    }

    /// Jeden riadok do denníka (len čísla krabičiek, mená zdrojov a počty).
    pub fn popis(&self) -> String {
        let s = &self.strategia;
        let k: Vec<String> = self
            .krabicky
            .iter()
            .map(|k| {
                if k.zdroje.is_empty() {
                    format!("{} {}", k.cislo, k.uloha.meno())
                } else {
                    format!("{} {} ({})", k.cislo, k.uloha.meno(), k.zdroje.join(", "))
                }
            })
            .collect();
        format!(
            "na krabičke {} obrázkov balíka, výmena {} mesačne; zbierka: základ {}, mesačne {}, strop {}; krabičky: {}",
            s.na_krabicke,
            s.vymena_mesacne,
            s.zbierka_zaklad,
            s.zbierka_mesacne,
            s.zbierka_strop,
            if k.is_empty() { "žiadne".into() } else { k.join("; ") }
        )
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn stav(cislo: &str, teplota: f64) -> Stav<'_> {
        Stav { cislo, zije: true, vie_zber: true, teplota: Some(teplota), clovek: false }
    }

    #[test]
    fn h335_zabudovany_rozvrh_v1() {
        let r = Rozvrh::default();
        assert!(r.chyby.is_empty(), "{:?}", r.chyby);
        assert_eq!(r.strategia, Strategia::default());
        assert_eq!(r.krabicky.len(), 6);
        let k6 = r.krabicka_cislo("6").unwrap();
        assert_eq!((k6.uloha, k6.zdroje.len(), k6.teplo_najviac), (Uloha::Zber, 4, Some(60.0)));
        assert_eq!(k6.plagaty_pre, ["02"]);
        assert_eq!(r.krabicka_cislo("02").unwrap().uloha, Uloha::Kopia);
        // každý známy zdroj má v rozvrhu práve jednu krabičku
        for z in ZDROJE {
            assert_eq!(r.krabicky.iter().filter(|k| k.zdroje.iter().any(|x| x == z)).count(), 1, "{z}");
        }
        assert!(r.popis().contains("06 zber (met, aic, cma, webumenia)"), "{}", r.popis());
    }

    #[test]
    fn h335_rozbor_a_chyby() {
        let t = "\u{feff}# poznámka\r\nokno_domacnosti=16:00-22:30\r\nna_krabicke=60\r\nvymena_mesacne=200\r\n\
                 zbierka_zaklad=300\r\nzbierka_strop=100\r\nkrabicka=6 uloha=zber zdroje=commons\r\n\
                 krabicka=3 uloha=zber zdroje=commons,met\r\nkrabicka=06 uloha=kopia\r\nkrabicka=x uloha=zber\r\n\
                 krabicka=5 uloha=lietaj\r\nkrabicka=4 uloha=kopia zdroje=aic\r\nna_krabicke=5\r\nnieco=1\r\nzle\r\n\
                 krabicka=7 uloha=nahradnik teplo_najviac=55,5\r\n";
        let r = Rozvrh::z_textu(t);
        assert_eq!(r.okno_domacnosti, Some((960, 1350)));
        assert_eq!(r.strategia.na_krabicke, 60);
        assert_eq!(r.strategia.vymena_mesacne, 60, "výmena najviac celý balík");
        assert_eq!(r.strategia.zbierka_strop, 300, "strop nie pod základom");
        assert_eq!(r.krabicky.len(), 2, "{:?}", r.krabicky);
        assert_eq!(r.krabicky[1].teplo_najviac, Some(55.5));
        assert_eq!(r.chyby.len(), 8, "{:?}", r.chyby);
        assert!(r.chyby.iter().any(|e| e.contains("jeden zdroj – jeden pracovník")), "{:?}", r.chyby);
        // súbor: zápis a späť, priveľký a cudzí odmietnutý
        let s = Subor { text: Some(t.to_string()) };
        assert_eq!(Subor::z_bajtov(&s.do_bajtov()).unwrap(), s);
        assert_ne!(s.odtlacok(), Subor::default().odtlacok());
        assert!(Subor::z_bajtov(b"OHY1\x00").is_err());
        let mut velky = ZNACKA.to_vec();
        velky.push(1);
        velky.resize(NAJVIAC + 6, b'#');
        assert!(Subor::z_bajtov(&velky).is_err());
        assert_eq!(Subor::default().rozvrh(), Rozvrh::default());
    }

    #[test]
    fn h335_cas_prace() {
        let r = Rozvrh::default();
        let (prednost, merania) = ((17 * 60, 23 * 60), [(89, 93), (629, 633)]);
        assert_eq!(r.smie_teraz(10 * 60, prednost, &merania), Ok(()));
        assert_eq!(r.smie_teraz(17 * 60, prednost, &merania), Err("okno domácnosti"));
        assert_eq!(r.smie_teraz(22 * 60 + 59, prednost, &merania), Err("okno domácnosti"));
        assert_eq!(r.smie_teraz(23 * 60, prednost, &merania), Ok(()));
        assert_eq!(r.smie_teraz(90, prednost, &merania), Err("meranie internetu"));
        let vlastne = Rozvrh::z_textu("okno_domacnosti=06:00-08:00\n");
        assert_eq!(vlastne.smie_teraz(7 * 60, prednost, &[]), Err("okno domácnosti"));
        assert_eq!(vlastne.smie_teraz(18 * 60, prednost, &[]), Ok(()));
    }

    #[test]
    fn h335_strategia_zbierky() {
        let s = Strategia::default();
        assert!(s.smie_pribudnut(0, 0));
        assert!(s.smie_pribudnut(239, 200), "základ sa plní bez mesačného stropu");
        assert!(s.smie_pribudnut(240, 7));
        assert!(!s.smie_pribudnut(240, 8), "mesačný strop");
        assert!(!s.smie_pribudnut(600, 0), "konečný strop");
        // štyri balíky po strope krabičky sa pri priemere zbierky (0,42 MB) zmestia pod 150 MiB karty
        assert!(4 * s.na_krabicke as u64 * 420_000 < crate::setrice::NAJVIAC_BAJTOV_KARTY);
    }

    /// Každý zdroj má vždy práve jedného pracovníka; teplú, mlčiacu či obsadenú krabičku nahradí náhradník, potom
    /// server zberača.
    #[test]
    fn h335_rozdelenie_zdrojov() {
        let r = Rozvrh::default();
        let kto = |p: &[Pridel], z: &str| p.iter().find(|x| x.zdroj == z).unwrap().kto.clone();
        // nikto zber nevie (dnešné krabičky) → všetko server zberača
        let stare: Vec<Stav<'_>> =
            ["03", "05", "06"].iter().map(|c| Stav { vie_zber: false, ..stav(c, 40.0) }).collect();
        let p = r.rozdel(&stare);
        assert_eq!(p.len(), ZDROJE.len());
        assert!(p.iter().all(|x| x.kto == ZBERAC && x.dovod == "krabička zber ešte nevie"), "{p:?}");
        assert_eq!(r.zdroje_pre(ZBERAC, &[]).len(), ZDROJE.len(), "bez krabičiek všetko zberač");
        // všetci môžu → podľa rozvrhu
        let p = r.rozdel(&[stav("3", 45.0), stav("05", 37.0), stav("06", 50.0)]);
        assert_eq!(
            (kto(&p, "commons"), kto(&p, "met"), kto(&p, "webumenia")),
            ("03".into(), "06".into(), "06".into())
        );
        assert!(p.iter().all(|x| x.dovod.is_empty()));
        // 06 teplá → jej zdroje náhradník 05; 03 má človek a 05 je teplá → server zberača
        let p = r.rozdel(&[stav("03", 45.0), stav("05", 37.0), stav("06", 60.0)]);
        assert_eq!((kto(&p, "commons"), kto(&p, "aic")), ("03".into(), "05".into()));
        assert_eq!(p.iter().find(|x| x.zdroj == "aic").unwrap().dovod, "krabička je teplá");
        let p = r.rozdel(&[Stav { clovek: true, ..stav("03", 45.0) }, stav("05", 55.0), stav("06", 50.0)]);
        assert_eq!((kto(&p, "commons"), kto(&p, "cma")), (ZBERAC.to_string(), "06".into()));
        // teplota neznáma alebo krabička mlčí → nie
        let p =
            r.rozdel(&[Stav { teplota: None, ..stav("03", 0.0) }, Stav { zije: false, ..stav("06", 40.0) }]);
        assert!(p.iter().all(|x| x.kto == ZBERAC), "{p:?}");
        // jeden zdroj – jeden pracovník pri každom stave
        for teploty in [[30.0, 30.0, 30.0], [70.0, 30.0, 70.0], [70.0, 70.0, 70.0]] {
            let st = [stav("03", teploty[0]), stav("05", teploty[1]), stav("06", teploty[2])];
            let p = r.rozdel(&st);
            for z in ZDROJE {
                assert_eq!(p.iter().filter(|x| x.zdroj == z).count(), 1);
            }
        }
    }
}
