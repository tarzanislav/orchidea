//! H74 (A, 7. 12. 2026): **pretáčanie klávesmi** v prehrávači filmu – posun dopredu aj dozadu, opakované stlačenie
//! zrýchľuje krok, posun sa vykoná až po krátkom pokoji (nie pri každom stlačení).
//!
//! Postreh vlastníka (02 X96, 7. 12. 21:10): „Pretáčanie videa dopredu nefunguje.“ Rozbor kódu ([F]): každé
//! stlačenie (`Prikaz::Posun`) robilo hneď celý posun – kontajner, vyprázdnenie dekodéra, pri S3 nová požiadavka
//! na server – a ďalší posun rátal od času hodín, ktoré po posune nebežia, kým nepríde prvá snímka a zvuk
//! (`st.cas_ns` = `None`): ďalšie stlačenia sa **zahodili**. Teraz sa stlačenia zbierajú do cieľa od poslednej
//! známej polohy (alebo od cieľa predošlého posunu) a posun ide raz, po [`POKOJ`] bez stlačenia.
//!
//! Krok: prvé tri stlačenia v sérii po 10 s, potom 30 s, 1 min, 2 min, 5 min; krok rastie najviac o jeden stupeň
//! za sekundu série (podržaný kláves pri ~15 opakovaniach za sekundu nepreskočí hneď celý film). Zmena smeru
//! začne od kroku 10 s z doterajšieho cieľa (návrat po prestrelení). Väčší základný krok klávesu (Hore/Dole =
//! 1 min) sa nezmenší.
//!
//! Bez vlastného časovača (chladný systém): slučka prehrávača sa budí aj tak najviac po 100 ms a v každom kole sa
//! opýta [`Pretacanie::hotovy`].
//!
//! H105 (nález 3 kontroly H103): poloha a cieľ sú v osi kontajnera (čas hodín = PTS), ktorá pri MPEG-TS a HLS
//! nezačína nulou (napr. 5 h 10 min) – hranice posunu dáva [`CasovaOs`] (začiatok + trvanie), nie samotné trvanie
//! (predtým ▶ pri polohe 5 h 10 min a trvaní 1 h → cieľ 59:59 → skok na začiatok).
//!
//! H105 (nález 5 H103): presný cieľ z OSD S3 (kapitola, „Preskočiť“) je samostatný príkaz [`Prikaz::PosunNa`] –
//! ide hneď na cieľ, bez kroku 10 s a pokoja pretáčania (predtým `Posun(rozdiel)` → najmenej 10 s, po 800 ms).

use crate::ovladac::Prikaz;
use orchidea_media::prehravanie::InfoPrehravania;
use std::time::{Duration, Instant};

/// Pokoj bez stlačenia, po ktorom sa zozbieraný posun vykoná.
///
/// **B 26. 12. 2026 (návrh P1, `claude/b-pretacanie-rozbor.md`):** 800 → 600 ms – každý posun zo stlačení sa
/// vykoná o 0,2 s skôr. Podržanie: kláves jadra opakuje KLÍČ najviac raz za 200 ms
/// ([`crate::ovladac::MEDZERA_OPAKOVANIA_FILMU`]), televízor opakuje `<User Control Pressed>` CEC (stlačenie a
/// držanie) [H] po 200–500 ms – 600 ms sériu podržania nerozdelí. Rytmus stláčania pomalší ako ~1,7/s dá dva posuny.
pub const POKOJ: Duration = Duration::from_millis(600);
/// Kroky série (ms): stupeň = min(stlačení / 3, sekúnd série).
pub const KROKY_MS: [i64; 5] = [10_000, 30_000, 60_000, 120_000, 300_000];

#[derive(Debug, Clone, Copy)]
struct Seria {
    zaciatok: Instant,
    posledne: Instant,
    dopredu: bool,
    /// stlačení v tomto smere (od začiatku série alebo od zmeny smeru)
    stlaceni: u32,
    /// stlačení spolu (do riadku `FILM_POSUN`)
    spolu: u32,
    ciel: i64,
}

/// Časová os média (ns, os kontajnera): začiatok a trvanie, ak je známe – hranice cieľa posunu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CasovaOs {
    /// čas prvej snímky alebo zvuku (PTS prvých paketov; súbory od nuly 0)
    pub zaciatok_ns: i64,
    pub trvanie_ns: Option<i64>,
}

impl CasovaOs {
    /// Os z prehrávania: začiatok kontajnera (`None` = 0) a trvanie.
    pub fn z_info(info: &InfoPrehravania) -> CasovaOs {
        CasovaOs { zaciatok_ns: info.zaciatok_ns.unwrap_or(0), trvanie_ns: info.trvanie_ns }
    }

    /// Cieľ posunu v hraniciach osi: nie pred začiatok, najviac 1 s pred koncom (začiatok + trvanie).
    pub fn orez(&self, ciel: i64) -> i64 {
        let mut c = ciel;
        if let Some(d) = self.trvanie_ns.filter(|&d| d > 0) {
            c = c.min(self.zaciatok_ns.saturating_add((d - 1_000_000_000).max(0)));
        }
        c.max(self.zaciatok_ns)
    }
}

/// Os od nuly s trvaním `dlzka` (súbory, ktorých čas začína na 0 – skúšky H74).
impl From<Option<i64>> for CasovaOs {
    fn from(dlzka: Option<i64>) -> CasovaOs {
        CasovaOs { zaciatok_ns: 0, trvanie_ns: dlzka }
    }
}

/// Zberač stlačení pretáčania (jeden na prehrávanie).
#[derive(Debug, Default)]
pub struct Pretacanie {
    seria: Option<Seria>,
    /// posledná známa poloha (ns) – hodiny po posune chvíľu nebežia
    poloha: Option<i64>,
}

/// Krok `stlacenie`-tého stlačenia (od 0) v sérii trvajúcej `trvanie`, najmenej `zaklad` (ns, kladný).
pub fn krok_ns(zaklad: i64, stlacenie: u32, trvanie: Duration) -> i64 {
    let podla_poctu = (stlacenie / 3) as usize;
    let podla_casu = trvanie.as_secs() as usize;
    let stupen = podla_poctu.min(podla_casu).min(KROKY_MS.len() - 1);
    (KROKY_MS[stupen] * 1_000_000).max(zaklad)
}

impl Pretacanie {
    /// Poloha prehrávania z hodín (ak bežia) – volať v každom kole.
    pub fn poloha(&mut self, cas_ns: Option<i64>) {
        if cas_ns.is_some() {
            self.poloha = cas_ns;
        }
    }

    /// Posun sa vykonal (aj z OSD alebo pokračovanie po pauze) – kým hodiny nebežia, poloha je cieľ.
    pub fn posunute(&mut self, ciel_ns: i64) {
        self.poloha = Some(ciel_ns);
        self.seria = None;
    }

    /// Zruší zozbieraný posun (iný posun z OSD má prednosť).
    pub fn zrus(&mut self) {
        self.seria = None;
    }

    /// Cieľ zozbieraného posunu (ns), kým čaká na pokoj (H109: aj pre Pokračovať po pauze bez zvuku –
    /// [`PauzaBezZvuku::pokracuj`]).
    pub fn ciel(&self) -> Option<i64> {
        self.seria.map(|s| s.ciel)
    }

    /// **H141 (nález H140 d7):** posledná známa poloha (ns) – z hodín, po posune jeho cieľ, kým hodiny nebežia.
    pub fn posledna_poloha(&self) -> Option<i64> {
        self.poloha
    }

    /// Stlačenie pretáčania o `krok` (ns, záporný = dozadu); `os` = časová os filmu (cieľ nie pred jej začiatok
    /// a najviac 1 s pred koncom). Vráti nový cieľ, alebo `None`, keď poloha ešte nie je známa (nič nehrá).
    pub fn stlacenie(&mut self, krok: i64, teraz: Instant, os: impl Into<CasovaOs>) -> Option<i64> {
        let os = os.into();
        let dopredu = krok >= 0;
        let zaklad = krok.unsigned_abs().min(i64::MAX as u64) as i64;
        let s = match self.seria {
            // pokračovanie série (aj po zmene smeru – od doterajšieho cieľa, krok znova od najmenšieho)
            Some(s) if teraz.saturating_duration_since(s.posledne) < POKOJ => {
                if s.dopredu == dopredu {
                    s
                } else {
                    Seria { zaciatok: teraz, dopredu, stlaceni: 0, ..s }
                }
            }
            _ => {
                Seria { zaciatok: teraz, posledne: teraz, dopredu, stlaceni: 0, spolu: 0, ciel: self.poloha? }
            }
        };
        let k = krok_ns(zaklad, s.stlaceni, teraz.saturating_duration_since(s.zaciatok));
        let ciel = os.orez(if dopredu { s.ciel.saturating_add(k) } else { s.ciel.saturating_sub(k) });
        self.seria = Some(Seria { posledne: teraz, stlaceni: s.stlaceni + 1, spolu: s.spolu + 1, ciel, ..s });
        Some(ciel)
    }

    /// Príkaz posunu z ovládača alebo OSD: pretáčanie (`Posun`) sa zbiera (posun neskôr z [`Pretacanie::hotovy`]),
    /// presný cieľ (`PosunNa`) zruší zozbierané stlačenia a vráti (cieľ v hraniciach osi, 0 stlačení) – posun
    /// teraz. Iné príkazy nič.
    pub fn prikaz(&mut self, pr: Prikaz, teraz: Instant, os: CasovaOs) -> Option<(i64, u32)> {
        match pr {
            Prikaz::Posun(o) => {
                self.stlacenie(o, teraz, os);
                None
            }
            Prikaz::PosunNa(ciel) => {
                self.seria = None;
                Some((os.orez(ciel), 0))
            }
            _ => None,
        }
    }

    /// **H119:** zozbieraný posun hneď, bez čakania na pokoj (OK počas pretáčania): (cieľ v ns, počet stlačení).
    /// H141 (nález H140 d1): aj Pokračovať po spánku dekodéra – jeden posun rovno na cieľ pretáčania.
    pub fn hned(&mut self) -> Option<(i64, u32)> {
        self.seria.take().map(|s| (s.ciel, s.spolu))
    }

    /// Po [`POKOJ`] od posledného stlačenia: (cieľ v ns, počet stlačení) – posun treba vykonať teraz.
    pub fn hotovy(&mut self, teraz: Instant) -> Option<(i64, u32)> {
        let s = self.seria.filter(|s| teraz.saturating_duration_since(s.posledne) >= POKOJ)?;
        self.seria = None;
        Some((s.ciel, s.spolu))
    }
}

/// **H109 (nález kontroly H108 5):** pauza, keď zariadenie zvuku pauzu nevie (`PrudZvuku::pauza(true)` → `false`) –
/// miesto, kam sa film po Pokračovať posunie (obraz a zvuk znova spolu). Spoločné pre tri slučky prehrávača
/// (len zvuk, hardvérový a softvérový dekodér).
///
/// Posun počas takej pauzy (pretáčanie aj presný cieľ z OSD – `PosunNa`) miesto prepíše na svoj cieľ; predtým
/// ostalo miesto pauzy a Pokračovať film vrátilo späť pred posun. Zozbierané pretáčanie, ktoré ešte čaká na
/// [`POKOJ`], má pri Pokračovať prednosť (predtým sa zrušilo).
#[derive(Debug, Default)]
pub struct PauzaBezZvuku(Option<i64>);

impl PauzaBezZvuku {
    /// Pauza začala a zvuk ju nevie – poloha z hodín (`None` = hodiny po posune ešte nebežia: po Pokračovať sa
    /// len pustí zvuk, ako doteraz).
    pub fn zacni(&mut self, poloha_ns: Option<i64>) {
        self.0 = poloha_ns;
    }

    /// Posun sa vykonal – počas pauzy bez zvuku je jeho cieľ miestom, kam ísť po Pokračovať. Inak nič.
    pub fn posunute(&mut self, ciel_ns: i64) {
        if let Some(c) = self.0.as_mut() {
            *c = ciel_ns;
        }
    }

    /// Pokračovať: kam sa posunúť (`zozbierany` = cieľ pretáčania, ktoré ešte čaká na pokoj – má prednosť);
    /// `None` = pauza bez zvuku nebola, stačí pustiť zvuk.
    pub fn pokracuj(&mut self, zozbierany: Option<i64>) -> Option<i64> {
        self.0.take().map(|c| zozbierany.unwrap_or(c))
    }
}

/// **H119 – strážca posunu:** po posune do [`StrazPosunu::LEHOTA`] musia prísť údaje (pakety obrazu z prúdu);
/// inak jeden ďalší pokus (volajúci rozhodne, aký – S3 HLS nový plán od cieľa, iný zdroj posun znova) a keď ani po
/// ňom nič, strážca sa vzdá (žiadne nekonečné opakovanie). Postreh vlastníka (02 X96, 8. 12. 20:34): posun z OSD
/// o +320 s v HLS S3 → 63 s čierna obrazovka bez jediného paketu (`FILM_POSUN` bez `FILM_BRANA`), potom koniec
/// filmu. Bez vlastného časovača – volajúci sa pýta v kole slučky ([`StrazPosunu::kontrola`]).
///
/// **H126 (nález H125 bod 5):** lehota podľa zdroja – HLS S3 [`StrazPosunu::LEHOTA_HLS`] (server prekladá od cieľa
/// 3–6 s [H]; pri 3 s by šiel zbytočný nový plán a nový prehrávač), ostatné [`StrazPosunu::LEHOTA`]. Čas od posunu
/// po prvé údaje ide do denníka (`FILM_POSUN_UDAJE`, [`StrazPosunu::udaje`]) – meranie, aká lehota stačí.
#[derive(Debug)]
pub struct StrazPosunu {
    /// cieľ (ns, os kontajnera), kedy začal posun alebo jeho ďalší pokus, a koľký je to pokus (0 = prvý posun)
    cakany: Option<(i64, Instant, u32)>,
    /// H126: najdlhšie čakanie na prvé údaje po posune
    lehota: Duration,
}

impl Default for StrazPosunu {
    fn default() -> Self {
        StrazPosunu::s_lehotou(StrazPosunu::LEHOTA)
    }
}

/// **H126:** po posune prišli údaje – za koľko (riadok denníka na meranie lehoty strážcu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UdajePoPosune {
    pub ciel_ns: i64,
    /// pokus, po ktorom údaje prišli (0 = pôvodný posun)
    pub pokus: u32,
    /// od začiatku pokusu (ms)
    pub cakanie_ms: u64,
}

impl UdajePoPosune {
    /// Riadok denníka `FILM_POSUN_UDAJE` (cieľ v ms osi kontajnera ako `FILM_POSUN`).
    pub fn riadok(&self) -> String {
        format!(
            "FILM_POSUN_UDAJE ciel_ms={} pokus={} cakanie_ms={}",
            self.ciel_ns / 1_000_000,
            self.pokus,
            self.cakanie_ms
        )
    }
}

/// Čo urobiť, keď posun do lehoty nedal údaje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZlyhanyPosun {
    pub ciel_ns: i64,
    /// číslo pokusu, ktorý zlyhal (0 = pôvodný posun)
    pub pokus: u32,
    /// koľko sa čakalo (ms)
    pub cakanie_ms: u64,
    /// `true` = skúsiť znova (najviac [`StrazPosunu::POKUSOV`]-krát), `false` = strážca sa vzdal
    pub znova: bool,
}

impl ZlyhanyPosun {
    /// Riadok denníka `FILM_POSUN_ZLYHAL` (cieľ v ms osi kontajnera ako `FILM_POSUN`; `riesenie` = čo volajúci
    /// urobí: `novy_plan`, `posun_znova`, `vzdane`).
    pub fn riadok(&self, riesenie: &str) -> String {
        format!(
            "FILM_POSUN_ZLYHAL ciel_ms={} pokus={} cakanie_ms={} riesenie={}",
            self.ciel_ns / 1_000_000,
            self.pokus,
            self.cakanie_ms,
            if self.znova { riesenie } else { "vzdane" }
        )
    }
}

impl StrazPosunu {
    /// Najdlhšie čakanie na prvé údaje po posune (priamy prúd, súbor).
    pub const LEHOTA: Duration = Duration::from_secs(3);
    /// **H126:** najdlhšie čakanie pri HLS S3 – server po posune prekladá od cieľa (nový plán až potom).
    pub const LEHOTA_HLS: Duration = Duration::from_secs(6);
    /// Koľko ďalších pokusov po zlyhanom posune.
    pub const POKUSOV: u32 = 1;

    /// H126: strážca s vlastnou lehotou ([`StrazPosunu::LEHOTA`], [`StrazPosunu::LEHOTA_HLS`]).
    pub fn s_lehotou(lehota: Duration) -> StrazPosunu {
        StrazPosunu { cakany: None, lehota }
    }

    /// Posun sa vykonal (nový cieľ – počítadlo pokusov odznova).
    pub fn posun(&mut self, ciel_ns: i64, teraz: Instant) {
        self.cakany = Some((ciel_ns, teraz, 0));
    }

    /// Po posune prišli údaje (alebo film skončil, alebo prišiel iný posun cez [`StrazPosunu::posun`]) – nič nečaká.
    /// H126: vráti, za koľko prišli (ak sa čakalo) – riadok do denníka na meranie lehoty.
    pub fn udaje(&mut self, teraz: Instant) -> Option<UdajePoPosune> {
        let (ciel_ns, od, pokus) = self.cakany.take()?;
        let cakanie_ms = teraz.saturating_duration_since(od).as_millis().min(u128::from(u64::MAX)) as u64;
        Some(UdajePoPosune { ciel_ns, pokus, cakanie_ms })
    }

    /// Čaká sa na údaje po posune?
    pub fn caka(&self) -> bool {
        self.cakany.is_some()
    }

    /// Volať v kole: lehota uplynula bez údajov → čo urobiť. Pri `znova` sa začne lehota ďalšieho pokusu, po
    /// poslednom pokuse strážca zabudne (ďalej nič nehlási).
    pub fn kontrola(&mut self, teraz: Instant) -> Option<ZlyhanyPosun> {
        let (ciel_ns, od, pokus) = self.cakany?;
        let cakanie = teraz.saturating_duration_since(od);
        if cakanie < self.lehota {
            return None;
        }
        let znova = pokus < Self::POKUSOV;
        self.cakany = znova.then_some((ciel_ns, teraz, pokus + 1));
        Some(ZlyhanyPosun {
            ciel_ns,
            pokus,
            cakanie_ms: cakanie.as_millis().min(u128::from(u64::MAX)) as u64,
            znova,
        })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// H119: strážca posunu – bez údajov 3 s → jeden ďalší pokus, potom sa vzdá; údaje alebo nový posun ho zrušia.
    #[test]
    fn h119_straz_posunu_jeden_pokus_a_dost() {
        let t0 = Instant::now();
        let t = |ms: u64| t0 + Duration::from_millis(ms);
        let mut s = StrazPosunu::default();
        assert_eq!(s.kontrola(t(10_000)), None, "bez posunu nič");
        s.posun(454 * S, t(0));
        assert!(s.caka());
        assert_eq!(s.kontrola(t(2_999)), None);
        let z = s.kontrola(t(3_000)).expect("lehota uplynula");
        assert_eq!(z, ZlyhanyPosun { ciel_ns: 454 * S, pokus: 0, cakanie_ms: 3000, znova: true });
        assert_eq!(
            z.riadok("novy_plan"),
            "FILM_POSUN_ZLYHAL ciel_ms=454000 pokus=0 cakanie_ms=3000 riesenie=novy_plan"
        );
        // druhý pokus má vlastnú lehotu od chvíle pokusu
        assert_eq!(s.kontrola(t(5_000)), None);
        let z = s.kontrola(t(6_000)).expect("aj druhý pokus bez údajov");
        assert!(!z.znova);
        assert_eq!(
            z.riadok("novy_plan"),
            "FILM_POSUN_ZLYHAL ciel_ms=454000 pokus=1 cakanie_ms=3000 riesenie=vzdane"
        );
        assert!(!s.caka(), "vzdal sa – žiadne nekonečné opakovanie");
        assert_eq!(s.kontrola(t(60_000)), None);
        // údaje prišli včas – nič
        s.posun(10 * S, t(70_000));
        assert!(s.udaje(t(70_500)).is_some());
        assert_eq!(s.kontrola(t(80_000)), None);
        // nový posun počas čakania začne odznova (pokus 0)
        s.posun(10 * S, t(90_000));
        s.posun(20 * S, t(92_000));
        assert_eq!(s.kontrola(t(94_000)), None);
        assert_eq!(s.kontrola(t(95_000)).map(|z| (z.ciel_ns, z.pokus)), Some((20 * S, 0)));
    }

    const S: i64 = 1_000_000_000;

    /// **H126 (nález H125 bod 5):** HLS S3 – server prekladá od cieľa 3–6 s: bez údajov 3 s ešte nič (predtým nový
    /// plán po 3 s), zlyhanie až po 6 s; údaje po 4,5 s = riadok na meranie `FILM_POSUN_UDAJE … cakanie_ms=4500`
    /// a žiadny nový plán. Predvolená lehota (priamy prúd) ostáva 3 s.
    #[test]
    fn h126_lehota_hls_a_meranie() {
        let t0 = Instant::now();
        let t = |ms: u64| t0 + Duration::from_millis(ms);
        let mut s = StrazPosunu::s_lehotou(StrazPosunu::LEHOTA_HLS);
        s.posun(454 * S, t(0));
        assert_eq!(s.kontrola(t(3_000)), None, "HLS: 3 s ešte čaká");
        assert_eq!(s.kontrola(t(5_999)), None);
        let z = s.kontrola(t(6_000)).expect("6 s bez údajov");
        assert_eq!(
            z.riadok("novy_plan"),
            "FILM_POSUN_ZLYHAL ciel_ms=454000 pokus=0 cakanie_ms=6000 riesenie=novy_plan"
        );
        // údaje po 4,5 s – meranie, nič viac
        s.posun(100 * S, t(20_000));
        assert_eq!(s.kontrola(t(24_000)), None);
        let u = s.udaje(t(24_500)).expect("čakalo sa");
        assert_eq!(u.riadok(), "FILM_POSUN_UDAJE ciel_ms=100000 pokus=0 cakanie_ms=4500");
        assert_eq!(s.udaje(t(25_000)), None, "raz");
        assert_eq!(s.kontrola(t(40_000)), None);
        // predvolený strážca: 3 s
        let mut d = StrazPosunu::default();
        d.posun(S, t(0));
        assert!(d.kontrola(t(3_000)).is_some());
    }

    /// **H109 (nález kontroly H108 5):** pauza pri zvuku, ktorý pauzu nevie, posun počas nej, Pokračovať – film ide
    /// od cieľa posunu (predtým späť na miesto pauzy: 100 s namiesto 200 s). Zozbierané pretáčanie má prednosť.
    #[test]
    fn h109_posun_pocas_pauzy_bez_zvuku() {
        let mut p = PauzaBezZvuku::default();
        p.zacni(Some(100 * S));
        p.posunute(200 * S); // ▶ zozbierané a vykonané počas pauzy, alebo `PosunNa` z OSD
        assert_eq!(p.pokracuj(None), Some(200 * S), "od cieľa posunu, nie od miesta pauzy");
        assert_eq!(p.pokracuj(None), None, "pokračovanie len raz");
        // bez posunu: miesto pauzy ako doteraz; dva posuny – posledný
        p.zacni(Some(100 * S));
        assert_eq!(p.pokracuj(None), Some(100 * S));
        p.zacni(Some(100 * S));
        p.posunute(50 * S);
        p.posunute(70 * S);
        assert_eq!(p.pokracuj(None), Some(70 * S));
        // pretáčanie ešte čaká na pokoj (◀ pred 300 ms) – Pokračovať ide na jeho cieľ, nie na miesto pauzy
        let t0 = Instant::now();
        let mut pret = Pretacanie::default();
        pret.poloha(Some(100 * S));
        p.zacni(Some(100 * S));
        pret.stlacenie(-10 * S, t0, None);
        assert_eq!(p.pokracuj(pret.ciel()), Some(90 * S));
        // zvuk pauzu vedel (nič nezačalo) – posun nič nezapamätá, Pokračovať len pustí zvuk
        p.posunute(200 * S);
        assert_eq!(p.pokracuj(Some(5 * S)), None);
        // hodiny nebežali (tesne po posune) – ako doteraz len zvuk
        p.zacni(None);
        p.posunute(200 * S);
        assert_eq!(p.pokracuj(None), None);
    }

    /// H141 (nález H140 d1, d7): zozbierané pretáčanie sa dá vziať hneď (Pokračovať po spánku dekodéra – jeden posun);
    /// posledná poloha po posune je jeho cieľ, kým hodiny nebežia.
    #[test]
    fn h141_pretacanie_hned_a_poloha_po_posune() {
        let t0 = Instant::now();
        let mut pret = Pretacanie::default();
        assert_eq!((pret.hned(), pret.posledna_poloha()), (None, None));
        pret.poloha(Some(100 * S));
        pret.stlacenie(10 * S, t0, None);
        pret.stlacenie(10 * S, t0 + Duration::from_millis(200), None);
        assert_eq!(pret.hotovy(t0 + Duration::from_millis(300)), None, "ešte nie je pokoj");
        assert_eq!(pret.hned(), Some((120 * S, 2)), "hneď, bez pokoja");
        assert_eq!((pret.ciel(), pret.hotovy(t0 + Duration::from_secs(5)), pret.hned()), (None, None, None));
        pret.posunute(120 * S);
        pret.poloha(None);
        assert_eq!(pret.posledna_poloha(), Some(120 * S), "hodiny po posune nebežia – poloha je cieľ");
        pret.poloha(Some(121 * S));
        assert_eq!(pret.posledna_poloha(), Some(121 * S));
    }

    #[test]
    fn kroky_rastu_s_poctom_aj_casom() {
        let z = 10 * S;
        assert_eq!(krok_ns(z, 0, Duration::ZERO), 10 * S);
        assert_eq!(krok_ns(z, 3, Duration::ZERO), 10 * S, "rýchle stlačenia – krok rastie až s časom");
        assert_eq!(krok_ns(z, 3, Duration::from_millis(1500)), 30 * S);
        assert_eq!(krok_ns(z, 6, Duration::from_secs(2)), 60 * S);
        assert_eq!(krok_ns(z, 9, Duration::from_secs(3)), 120 * S);
        assert_eq!(krok_ns(z, 40, Duration::from_secs(60)), 300 * S, "najviac 5 min");
        assert_eq!(krok_ns(z, 2, Duration::from_secs(60)), 10 * S, "pomalé stlačenia – krok podľa počtu");
        assert_eq!(krok_ns(60 * S, 0, Duration::ZERO), 60 * S, "Hore/Dole: 1 min");
    }

    #[test]
    fn stlacenia_sa_zbieraju_a_posun_ide_po_pokoji() {
        let t0 = Instant::now();
        let t = |ms: u64| t0 + Duration::from_millis(ms);
        let mut p = Pretacanie::default();
        assert_eq!(p.stlacenie(10 * S, t(0), None), None, "bez polohy nič");
        p.poloha(Some(100 * S));
        p.poloha(None);
        // 5 stlačení dopredu po 300 ms: štyri po 10 s (4. stlačenie ešte v prvej sekunde série), piate 30 s
        let mut ciele = Vec::new();
        for i in 0..5 {
            ciele.push(p.stlacenie(10 * S, t(i * 300), None).unwrap() / S);
            assert_eq!(p.hotovy(t(i * 300 + 100)), None, "počas série sa neposúva");
        }
        assert_eq!(ciele, [110, 120, 130, 140, 170]);
        assert_eq!(p.ciel(), Some(170 * S));
        assert_eq!(p.hotovy(t(1200) + POKOJ - Duration::from_millis(1)), None);
        assert_eq!(p.hotovy(t(1200) + POKOJ), Some((170 * S, 5)));
        assert_eq!(p.hotovy(t(5000)), None, "posun len raz");
        assert_eq!(p.ciel(), None);
    }

    #[test]
    fn dozadu_zmena_smeru_a_hranice() {
        let t0 = Instant::now();
        let t = |ms: u64| t0 + Duration::from_millis(ms);
        let mut p = Pretacanie::default();
        p.poloha(Some(25 * S));
        assert_eq!(p.stlacenie(-10 * S, t(0), None), Some(15 * S));
        assert_eq!(p.stlacenie(-10 * S, t(200), None), Some(5 * S));
        assert_eq!(p.stlacenie(-10 * S, t(400), None), Some(0), "nie pred začiatok");
        // zmena smeru: od cieľa, krok znova 10 s
        assert_eq!(p.stlacenie(10 * S, t(600), None), Some(10 * S));
        assert_eq!(p.hotovy(t(1400)), Some((10 * S, 4)));
        // koniec filmu: najviac 1 s pred ním
        p.posunute(10 * S);
        assert_eq!(p.stlacenie(60 * S, t(3000), Some(40 * S)), Some(39 * S));
        // po pokoji nová séria od polohy (nie od starého cieľa)
        assert_eq!(p.hotovy(t(3800)), Some((39 * S, 1)));
        p.poloha(Some(39 * S + 500_000_000));
        assert_eq!(p.stlacenie(-10 * S, t(9000), None), Some(29 * S + 500_000_000));
        p.zrus();
        assert_eq!(p.hotovy(t(20_000)), None);
    }

    /// H105 (nález 3 H103): os kontajnera, ktorá nezačína nulou (MPEG-TS, HLS) – poloha 5 h 10 min, trvanie 1 h.
    /// Predtým orezanie na `trvanie − 1 s` dalo pri ▶ aj ◀ cieľ 59:59 (pred začiatkom → skok na začiatok).
    #[test]
    fn os_nezacina_nulou() {
        let t0 = Instant::now();
        let t = |ms: u64| t0 + Duration::from_millis(ms);
        let zac = 5 * 3600 * S;
        let os = CasovaOs { zaciatok_ns: zac, trvanie_ns: Some(3600 * S) };
        let mut p = Pretacanie::default();
        p.poloha(Some(zac + 600 * S));
        assert_eq!(p.stlacenie(10 * S, t(0), os), Some(zac + 610 * S), "▶ o 10 s");
        assert_eq!(p.hotovy(t(800)), Some((zac + 610 * S, 1)));
        p.posunute(zac + 610 * S);
        assert_eq!(p.stlacenie(-10 * S, t(2000), os), Some(zac + 600 * S), "◀ o 10 s");
        p.zrus();
        // hranice: nie pred začiatok osi, najviac 1 s pred jej koncom (začiatok + trvanie)
        p.posunute(zac + 5 * S);
        assert_eq!(p.stlacenie(-10 * S, t(4000), os), Some(zac), "◀ pri začiatku");
        p.zrus();
        p.posunute(zac + 3595 * S);
        assert_eq!(p.stlacenie(10 * S, t(6000), os), Some(zac + 3599 * S), "▶ pri konci");
        // os z prehrávania: bez začiatku kontajnera = od nuly (bežné filmy ako doteraz)
        assert_eq!(CasovaOs::from(Some(40 * S)), CasovaOs { zaciatok_ns: 0, trvanie_ns: Some(40 * S) });
        assert_eq!(CasovaOs::default().orez(-5 * S), 0);
        assert_eq!(CasovaOs::default().orez(i64::MAX), i64::MAX, "bez trvania hore bez hranice");
        assert_eq!(os.orez(zac + 4000 * S), zac + 3599 * S);
        assert_eq!(os.orez(3599 * S), zac, "starý cieľ bez začiatku osi → začiatok, nie pred neho");
    }

    /// H105 (nález 5 H103): presný cieľ z OSD – hneď, presne (aj < 10 s od polohy), zozbierané stlačenia preč.
    #[test]
    fn posun_na_ciel_hned_a_presne() {
        let t0 = Instant::now();
        let os = CasovaOs { zaciatok_ns: 0, trvanie_ns: Some(100 * S) };
        let mut p = Pretacanie::default();
        p.poloha(Some(20 * S));
        assert_eq!(p.prikaz(Prikaz::PosunNa(23 * S), t0, os), Some((23 * S, 0)), "o 3 s, nie o 10 s");
        // pretáčanie čaká na pokoj; presný cieľ ho zruší
        assert_eq!(p.prikaz(Prikaz::Posun(10 * S), t0, os), None);
        assert_eq!(p.ciel(), Some(30 * S));
        assert_eq!(p.prikaz(Prikaz::PosunNa(5 * S), t0, os), Some((5 * S, 0)));
        assert_eq!(p.hotovy(t0 + POKOJ), None, "zozbierané stlačenie zrušené");
        // aj bez známej polohy (hodiny po posune nebežia) a v hraniciach osi
        let mut p = Pretacanie::default();
        assert_eq!(p.prikaz(Prikaz::PosunNa(500 * S), t0, os), Some((99 * S, 0)));
        assert_eq!(p.prikaz(Prikaz::PosunNa(-S), t0, os), Some((0, 0)));
        assert_eq!(p.prikaz(Prikaz::Stop, t0, os), None);
    }

    #[test]
    fn podrzany_klaves_nepreskoci_cely_film() {
        // opakovanie klávesu ~15× za sekundu (H35: najviac jedno za 60 ms) počas 3 s
        let t0 = Instant::now();
        let mut p = Pretacanie::default();
        p.poloha(Some(0));
        let mut ciel = 0;
        for i in 0..45u64 {
            ciel = p.stlacenie(10 * S, t0 + Duration::from_millis(i * 66), None).unwrap();
        }
        // 1. s: 15 × 10 s, 2. s: 15 × 30 s, 3. s: 15 × 60 s = 25 min
        assert!(ciel <= 25 * 60 * S, "{} s", ciel / S);
        assert!(ciel >= 20 * 60 * S, "{} s", ciel / S);
    }
}
