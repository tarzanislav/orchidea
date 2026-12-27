//! **H441 – pamäť polohy filmov a dielov IPTV (VOD)** (vlastník 25. 12. 4:12: „môže byť pamäť, ale daj nastavenie do
//! IPTV nastavení, že sa to dá vypnúť, toto by teraz bolo zapnuté a volalo by sa to napríklad: Pamätať polohu“).
//! Vlastná pamäť IPTV – **s Pokračovať servera médií (Kinovne) sa nemieša**: iný záznam, iný kód, nič spoločné.
//!
//! - **Úloha prehrávača** filmu alebo dielu ([`VlaknoIptv::uloha_vod`], presunutá sem z `iptv.rs`) a prehratie od
//!   začiatku ([`PrikazIptv::VodPrehraj`]) alebo od zapamätanej polohy ([`PrikazIptv::VodPokracuj`] – mínus
//!   [`NAVRAT_MS`], nech je vidno, kde sa skončilo).
//! - **Uloženie:** po filme hostiteľ pošle poslednú polohu prehrávača ([`PrikazIptv::VodPoloha`], riadok
//!   `S3_PRIEBEH`). Prvá minúta ([`ZACIATOK_MS`]) = zabudnúť (nabudúce od začiatku), posledných 5 %
//!   ([`KONIEC_PERCENT`]) = **dopozerané**, inak poloha. Záznam karty `IPTV/polohy_vod` – 2. oddiel karty (záložne
//!   1. oddiel karty, nikdy eMMC), dva sloty R429 s CRC (atómový zápis: po výpadku starý alebo nový obsah). Najviac
//!   [`NAJVIAC_TITULOV`] titulov, najnovší prvý (najstarší vypadne). Pred zápisom sa záznam z karty prečíta znova
//!   (Nastavenia ho mohli vymazať).
//! - **Kľúč titulu:** id zdroja (`z1` …), druh (`f` film, `d` diel) a id zo zdroja (`stream_id`, id dielu) – bez
//!   mena, hesla aj adresy; iný tvar sa neuloží.
//! - **Obrazovka:** detail dostane stav pozerania ([`SpravaIptv::VodStav`] – pri otvorení, ak niečo je, a po filme);
//!   OK na rozpozeranom otvorí okno „Pokračovať od 42:10“ / „Od začiatku“ (`orchidea_tv::iptv::DetailVod`).
//! - **Ďalší diel:** dopozeraný diel seriálu → zameranie na ďalší diel zoznamu (OK ho spustí). Ďalší diel **sám**
//!   s odpočtom v OSD (`UlohaS3::dalsi_diel`) potrebuje, aby hostiteľ počas behu prehrávača na `S3_DALSI` dodal
//!   novú úlohu (dnes to robí len vlákno servera médií) – väčšia zmena `prehraj_s3`, nie v H441.
//! - **Voľba „Pamätať polohu IPTV“** (záznam `IPTV/pamatat_polohu`, `ano`/`nie`, bez záznamu zapnuté): vypnutá =
//!   poloha sa neukladá, uložená sa nepoužije ani neukáže. Nastavenia na TV ju zapisujú ([`prikaz_nastaveni`]).
//! - **Súkromie:** do denníka len počty a druh udalosti (`IPTV_POLOHA …`), nikdy názov ani id titulu.
//! - **Chladne:** čítanie pri otvorení Živej TV, po filme dve malé čítania a jeden zápis; nič na pozadí.

use lyra_iptv::{UlozenieZdrojov, Zaznam};
use orchidea_tv::iptv::{DruhVod, StavPozeraniaVod};

use super::{KrokIptv, ObrazovkaIptv, PrikazIptv, RelaciaIptv, SpravaIptv, VlaknoIptv, VysledokIptv};

/// Najviac zapamätaných titulov (filmy a diely všetkých zdrojov spolu).
pub const NAJVIAC_TITULOV: usize = 200;
/// Zastavené skôr = nič na pokračovanie (zapamätaná poloha titulu sa zabudne).
pub const ZACIATOK_MS: u64 = 60_000;
/// Od tohto percenta dĺžky je titul dopozeraný (nabudúce od začiatku, v detaile ✓).
pub const KONIEC_PERCENT: u64 = 95;
/// Pokračovanie začne o toľko skôr, než sa zastavilo.
pub const NAVRAT_MS: u64 = 5_000;
/// Najdlhšie id zdroja aj titulu v kľúči (znaky).
const NAJDLHSIE_ID: usize = 32;
/// Hlavička záznamu na karte.
const VERZIA: &str = "v1";

/// Kľúč titulu v pamäti: id zdroja, diel (inak film) a id zo zdroja – len písmená, číslice, `_` a `-`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KlucTitulu {
    zdroj: String,
    diel: bool,
    id: String,
}

impl KlucTitulu {
    /// Kľúč z id zdroja a titulu; prázdne, dlhé alebo s inými znakmi (adresa, medzery) → `None`.
    pub(crate) fn novy(zdroj: &str, diel: bool, id: &str) -> Option<KlucTitulu> {
        let ok = |t: &str| {
            !t.is_empty()
                && t.len() <= NAJDLHSIE_ID
                && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        };
        (ok(zdroj) && ok(id)).then(|| KlucTitulu { zdroj: zdroj.to_string(), diel, id: id.to_string() })
    }
}

/// Čo sa s polohou po filme stane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Vysledok {
    /// prvá minúta – zabudnúť
    Zaciatok,
    /// zapamätať polohu (ms)
    Poloha(u64),
    /// posledných 5 % – dopozerané
    Dopozerane,
}

/// Rozhodne podľa polohy a dĺžky (bez dĺžky sa koniec nedá poznať – len začiatok a poloha).
pub(crate) fn rozhodni(poloha_ms: u64, dlzka_ms: Option<u64>) -> Vysledok {
    if let Some(d) = dlzka_ms.filter(|&d| d > 0)
        && poloha_ms.saturating_mul(100) >= d.saturating_mul(KONIEC_PERCENT)
    {
        return Vysledok::Dopozerane;
    }
    if poloha_ms < ZACIATOK_MS { Vysledok::Zaciatok } else { Vysledok::Poloha(poloha_ms) }
}

/// Pamäť polohy – najnovší titul prvý.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PamatPolohy {
    zaznamy: Vec<(KlucTitulu, StavPozeraniaVod)>,
}

impl PamatPolohy {
    /// Z textu karty: `v1`, potom riadky `zdroj<TAB>f|d<TAB>id<TAB>ms|k<TAB>dĺžka|-` (`k` = dopozerané). Neznámy
    /// tvar, zlé riadky a dvojité kľúče sa vynechajú; najviac [`NAJVIAC_TITULOV`].
    pub(crate) fn z_textu(t: &str) -> PamatPolohy {
        let mut r = t.lines();
        let mut p = PamatPolohy::default();
        if r.next() != Some(VERZIA) {
            return p;
        }
        for l in r {
            if p.zaznamy.len() >= NAJVIAC_TITULOV {
                break;
            }
            let c: Vec<&str> = l.split('\t').collect();
            let [zdroj, druh, id, ms, dlzka] = c[..] else { continue };
            let diel = match druh {
                "f" => false,
                "d" => true,
                _ => continue,
            };
            let Some(k) = KlucTitulu::novy(zdroj, diel, id) else { continue };
            let stav = match (ms, dlzka) {
                ("k", _) => StavPozeraniaVod::Dopozerane,
                (ms, "-") => match ms.parse() {
                    Ok(ms) => StavPozeraniaVod::Rozpozerane { ms, dlzka_ms: None },
                    Err(_) => continue,
                },
                (ms, d) => match (ms.parse(), d.parse()) {
                    (Ok(ms), Ok(d)) => StavPozeraniaVod::Rozpozerane { ms, dlzka_ms: Some(d) },
                    _ => continue,
                },
            };
            if p.stav(&k).is_none() {
                p.zaznamy.push((k, stav));
            }
        }
        p
    }

    /// Text pre kartu ([`PamatPolohy::z_textu`]).
    pub(crate) fn na_text(&self) -> String {
        let mut t = String::from(VERZIA);
        for (k, s) in &self.zaznamy {
            let (ms, d) = match s {
                StavPozeraniaVod::Dopozerane => ("k".to_string(), "-".to_string()),
                StavPozeraniaVod::Rozpozerane { ms, dlzka_ms } => {
                    (ms.to_string(), dlzka_ms.map_or("-".to_string(), |d| d.to_string()))
                }
            };
            t.push_str(&format!("\n{}\t{}\t{}\t{ms}\t{d}", k.zdroj, if k.diel { 'd' } else { 'f' }, k.id));
        }
        t
    }

    /// Stav titulu.
    pub(crate) fn stav(&self, k: &KlucTitulu) -> Option<StavPozeraniaVod> {
        self.zaznamy.iter().find(|(x, _)| x == k).map(|x| x.1)
    }

    /// Počet zapamätaných titulov.
    pub(crate) fn pocet(&self) -> usize {
        self.zaznamy.len()
    }

    /// Uplatní výsledok po filme: titul dopredu (najnovší), začiatok ho odoberie; nad [`NAJVIAC_TITULOV`] vypadne
    /// najstarší. Vráti, či sa pamäť zmenila.
    pub(crate) fn uplatni(&mut self, k: KlucTitulu, v: Vysledok, dlzka_ms: Option<u64>) -> bool {
        let pred = self.zaznamy.clone();
        self.zaznamy.retain(|(x, _)| *x != k);
        let stav = match v {
            Vysledok::Zaciatok => None,
            Vysledok::Poloha(ms) => Some(StavPozeraniaVod::Rozpozerane { ms, dlzka_ms }),
            Vysledok::Dopozerane => Some(StavPozeraniaVod::Dopozerane),
        };
        if let Some(s) = stav {
            self.zaznamy.insert(0, (k, s));
            self.zaznamy.truncate(NAJVIAC_TITULOV);
        }
        self.zaznamy != pred
    }
}

/// Voľba z karty: `nie` = vypnuté; bez záznamu, iný text alebo chyba karty = zapnuté (predvolené).
fn zapnute_z(b: std::io::Result<Option<Vec<u8>>>) -> bool {
    !matches!(b, Ok(Some(b)) if String::from_utf8_lossy(&b).trim() == "nie")
}

/// Text voľby pre kartu.
fn text_volby(zapnute: bool) -> &'static [u8] {
    if zapnute { b"ano" } else { b"nie" }
}

/// Stav pozerania otvoreného detailu pre obrazovku ([`SpravaIptv::VodStav`]).
#[derive(Debug, Clone, PartialEq)]
pub struct StavDetailuVod {
    /// titul detailu (druh, id) – relácia stav uplatní len na ten istý detail
    pub druh: DruhVod,
    pub id: u64,
    pub film: Option<StavPozeraniaVod>,
    /// diely (id) so stavom
    pub diely: Vec<(String, StavPozeraniaVod)>,
    /// ďalší diel po dopozeranom – zamerať
    pub zamer_diel: Option<String>,
}

/// Práve hraný titul (od spustenia po polohu od hostiteľa).
#[derive(Debug, Clone, PartialEq)]
struct HranyTitul {
    kluc: KlucTitulu,
    dlzka_ms: Option<u64>,
    detail: (DruhVod, u64),
    diel: Option<String>,
}

/// Pamäť polohy vo vlákne IPTV.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PolohyVlakna {
    pamat: PamatPolohy,
    zapnute: bool,
    hrany: Option<HranyTitul>,
    /// **H478:** predchádzajúci diel práve hraného dielu (id) – OSD „Predchádzajúci diel“ ([`predosly_dielu`])
    predosly: Option<String>,
}

impl Default for PolohyVlakna {
    fn default() -> Self {
        PolohyVlakna { pamat: PamatPolohy::default(), zapnute: true, hrany: None, predosly: None }
    }
}

/// **H478:** predchádzajúci diel k dielu `id` z detailu seriálu (`get_series_info` – diely zoradené podľa sezóny
/// a čísla, ako ďalší diel po dopozeranom): diel pred ním, aj posledný diel predošlej sezóny; špeciály (sezóna 0)
/// pred prvou sezónou nie. `None` = prvý diel alebo `id` v detaile nie je.
pub(crate) fn predosly_dielu(diely: &[lyra_iptv::DielXtream], id: &str) -> Option<String> {
    let i = diely.iter().position(|d| d.id == id)?;
    let p = diely.get(i.checked_sub(1)?)?;
    ((p.sezona == 0) == (diely[i].sezona == 0)).then(|| p.id.clone())
}

impl VlaknoIptv {
    /// Voľba a pamäť polohy z karty (pri otvorení Živej TV – `nacitaj_z_karty`).
    pub(super) fn nacitaj_polohy(&mut self) {
        self.polohy.zapnute = zapnute_z(self.u.citaj(Zaznam::PamatatPolohu));
        match self.u.citaj(Zaznam::PolohyVod) {
            Ok(b) => {
                self.polohy.pamat =
                    b.map(|b| PamatPolohy::z_textu(&String::from_utf8_lossy(&b))).unwrap_or_default()
            }
            Err(_) => self.zaznam("IPTV_POLOHA citanie=chyba (karta)".into()),
        }
    }

    /// Kľúč, dĺžka a detail titulu otvoreného detailu (film `None` alebo diel).
    fn hrany_titul(&self, diel: Option<String>, dlzka_ms: Option<u64>) -> Option<HranyTitul> {
        let zdroj = &self.zdroj.as_ref()?.id;
        let (kluc, detail) = match (&diel, &self.vod.detail_filmu, &self.vod.detail_serialu) {
            (None, Some(f), _) => {
                (KlucTitulu::novy(zdroj, false, &f.film.id.to_string())?, (DruhVod::Filmy, f.film.id))
            }
            (Some(d), _, Some(s)) => (KlucTitulu::novy(zdroj, true, d)?, (DruhVod::Serialy, s.serial.id)),
            _ => return None,
        };
        Some(HranyTitul { kluc, dlzka_ms, detail, diel })
    }

    /// Film alebo diel otvoreného detailu od začiatku (`pokracovat = false`) alebo od zapamätanej polohy.
    pub(super) fn prehraj_vod(&mut self, diel: Option<String>, pokracovat: bool) {
        let Some((mut u, titul)) = self.uloha_vod(diel.as_deref()) else {
            return self.zaznam("IPTV: VOD – film alebo diel nie je v otvorenom detaile".into());
        };
        // H478: predchádzajúci diel z detailu seriálu v pamäti (bez požiadavky na službu)
        self.polohy.predosly = (diel.as_deref().zip(self.vod.detail_serialu.as_ref()))
            .and_then(|(d, s)| predosly_dielu(&s.diely, d));
        u.predosly_diel = self.polohy.predosly.is_some();
        let hrany = self.hrany_titul(diel, u.dlzka_ms);
        let stav = hrany.as_ref().and_then(|h| self.polohy.pamat.stav(&h.kluc));
        if let (true, true, Some(StavPozeraniaVod::Rozpozerane { ms, .. })) =
            (pokracovat, self.polohy.zapnute, stav)
        {
            u.pokracovat_ms = Some(ms.saturating_sub(NAVRAT_MS));
            self.zaznam("IPTV_POLOHA pokracovat=ano (H441)".into());
        }
        self.polohy.hrany = hrany;
        self.zaznam(format!("IPTV: VOD – {u:?}"));
        // H413: zapamätaná cesta servera ide hostiteľovi zvlášť – uplatní ju a pri jej chybe skúsi priamu úlohu
        let cesta = self.prihlasenie().and_then(|p| self.cesta_vod.get(&p.server).copied());
        (self.posli)(SpravaIptv::UlohaVod(Box::new(u), titul, cesta));
    }

    /// **H478:** „Predchádzajúci diel“ v prehrávači – diel pred práve hraným od začiatku (ako Prehrať v detaile).
    pub(super) fn prehraj_predosly_vod(&mut self) {
        match self.polohy.predosly.take() {
            Some(d) => self.prehraj_vod(Some(d), false),
            None => self.zaznam("IPTV: VOD – predchádzajúci diel nie je známy".into()),
        }
    }

    /// Posledná poloha prehrávača po filme (`None` = nehralo): voľba a pamäť znova z karty, uplatniť, zapísať
    /// a stav detailu obrazovke (po dopozeranom dieli aj ďalší diel na zameranie).
    pub(super) fn poloha_vod(&mut self, poloha_ms: Option<u64>) {
        let (Some(h), Some(ms)) = (self.polohy.hrany.take(), poloha_ms) else { return };
        self.polohy.zapnute = zapnute_z(self.u.citaj(Zaznam::PamatatPolohu));
        if !self.polohy.zapnute {
            return self.zaznam("IPTV_POLOHA vypnute=ano (H441)".into());
        }
        if let Ok(b) = self.u.citaj(Zaznam::PolohyVod) {
            self.polohy.pamat =
                b.map(|b| PamatPolohy::z_textu(&String::from_utf8_lossy(&b))).unwrap_or_default();
        }
        let v = rozhodni(ms, h.dlzka_ms);
        let slovo = match v {
            Vysledok::Zaciatok => "zaciatok",
            Vysledok::Poloha(_) => "poloha",
            Vysledok::Dopozerane => "dopozerane",
        };
        if self.polohy.pamat.uplatni(h.kluc.clone(), v, h.dlzka_ms) {
            let t = self.polohy.pamat.na_text();
            let zapis = if self.u.zapis(Zaznam::PolohyVod, t.as_bytes()).is_ok() { "ok" } else { "chyba" };
            self.zaznam(format!(
                "IPTV_POLOHA ulozene={slovo} titulov={} zapis={zapis} (H441)",
                self.polohy.pamat.pocet()
            ));
        }
        let dalsi = match (&h.diel, &self.vod.detail_serialu) {
            (Some(d), Some(s))
                if v == Vysledok::Dopozerane && h.detail == (DruhVod::Serialy, s.serial.id) =>
            {
                s.diely.iter().skip_while(|x| x.id != *d).nth(1).map(|x| x.id.clone())
            }
            _ => None,
        };
        if let Some(s) = self.stav_detailu(dalsi).filter(|s| (s.druh, s.id) == h.detail) {
            (self.posli)(SpravaIptv::VodStav(Box::new(s)));
        }
    }

    /// Po otvorení detailu: stav pozerania obrazovke, len keď niečo zapamätané je (inak žiadna správa navyše).
    pub(super) fn stav_po_detaile(&mut self) {
        if let Some(s) = self.stav_detailu(None).filter(|s| s.film.is_some() || !s.diely.is_empty()) {
            (self.posli)(SpravaIptv::VodStav(Box::new(s)));
        }
    }

    /// Stav pozerania otvoreného detailu (vypnutá voľba = prázdny).
    fn stav_detailu(&self, zamer_diel: Option<String>) -> Option<StavDetailuVod> {
        let zdroj = &self.zdroj.as_ref()?.id;
        let p = &self.polohy;
        let stav = |diel, id: &str| {
            KlucTitulu::novy(zdroj, diel, id).and_then(|k| p.pamat.stav(&k)).filter(|_| p.zapnute)
        };
        Some(match (&self.vod.detail_filmu, &self.vod.detail_serialu) {
            (Some(f), _) => StavDetailuVod {
                druh: DruhVod::Filmy,
                id: f.film.id,
                film: stav(false, &f.film.id.to_string()),
                diely: Vec::new(),
                zamer_diel: None,
            },
            (None, Some(s)) => StavDetailuVod {
                druh: DruhVod::Serialy,
                id: s.serial.id,
                film: None,
                diely: s.diely.iter().filter_map(|d| Some((d.id.clone(), stav(true, &d.id)?))).collect(),
                zamer_diel,
            },
            _ => return None,
        })
    }

    /// VOD: úloha prehrávača S3 bez servera (D b978ca5) pre film alebo diel otvoreného detailu a titul pre
    /// hlásenie pozretého (podľa `tmdb`).
    pub(super) fn uloha_vod(
        &self,
        diel: Option<&str>,
    ) -> Option<(lyra_prud::UlohaS3, Option<crate::pozrete::Titul>)> {
        let p = self.prihlasenie()?;
        let (adresa, nazov, podnazov, trvanie_s, titul) =
            match (diel, &self.vod.detail_filmu, &self.vod.detail_serialu) {
                (None, Some(f), _) => (
                    lyra_iptv::adresa_filmu(&p, &f.film),
                    Some(f.film.meno.clone()),
                    f.film.rok.map(|r| r.to_string()),
                    f.trvanie_s,
                    f.film.tmdb.as_deref().and_then(crate::pozrete::Titul::film_tmdb),
                ),
                (Some(id), _, Some(s)) => {
                    let d = s.diely.iter().find(|d| d.id == id)?;
                    let oznacenie = match d.cislo {
                        Some(c) => format!("S{} E{c} · {}", d.sezona, d.meno),
                        None => format!("S{} · {}", d.sezona, d.meno),
                    };
                    let titul = match (s.serial.tmdb.as_deref(), d.cislo) {
                        (Some(t), Some(c)) => crate::pozrete::Titul::diel_tmdb(t, d.sezona, c),
                        _ => None,
                    };
                    (
                        lyra_iptv::adresa_dielu(&p, d),
                        Some(s.serial.meno.clone()),
                        Some(oznacenie),
                        d.trvanie_s,
                        titul,
                    )
                }
                _ => return None,
            };
        let u = lyra_prud::UlohaS3 {
            adresa: adresa.odkaz().to_string(),
            // H406: prípona `.m3u8`/`.m3u` (cesta bez query) = zoznam HLS – film aj diel hneď ako HLS
            hls: lyra_prud::s3::je_adresa_hls(adresa.odkaz()),
            // bez dĺžky ju prehrávač vezme z kontajnera (D b978ca5)
            dlzka_ms: trvanie_s.map(|s| u64::from(s) * 1000),
            // H441: od zapamätanej polohy nastaví `prehraj_vod` (Pokračovať)
            pokracovat_ms: None,
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: lyra_prud::PopisUlohy { nazov, podnazov, ..Default::default() },
            velkost_titulkov: 1,
            // H450: Inteligentný výber titulkov z nastavení krabičky (predvolene zapnutý) – určuje, či sa pri cudzom
            // zvuku zapnú plné titulky HLS v jazyku krabičky
            inteligentne_titulky: crate::nastavenia_krabicky::poradie_jazykov_domova().inteligentny().1,
            dalsi_automaticky: true,
            pozeras_este: false,
            predosly_diel: false,
            adresa_suboru: None,
            // H406: bez servera S3 – nevydarený posun HLS sa nepýta nový plán; hostiteľ smie skúsiť poistku HLS
            bez_servera: true,
            // H408: zvuk a variant HLS vyberá prehrávač sám – poradie jazykov zvuku krabičky (ako živá stanica)
            // a voľba „Kvalita filmov“ (predvolene Full HD)
            vyber: crate::nastavenia_krabicky::vyber_bez_servera_domova(),
        };
        // H406/H413: zapamätanú cestu servera zdroja uplatní hostiteľ (`lyra_prud::s3::prva_uloha_vod`) – tu priama
        // úloha, na ktorú sa pri chybe zapamätanej cesty vráti
        Some((u, titul))
    }
}

impl RelaciaIptv {
    /// Stav pozerania do otvoreného detailu toho istého titulu (inak nič); ďalší diel zamerať.
    pub(super) fn stav_vod(&mut self, s: StavDetailuVod, v: &mut VysledokIptv) {
        if self.detail_vod != Some((s.druh, s.id)) {
            return;
        }
        if let ObrazovkaIptv::DetailVod(d) = &mut self.obrazovka {
            d.nastav_stav(s.film, s.diely);
            if let Some(id) = &s.zamer_diel {
                d.zamer_diel(id);
            }
            v.krok = KrokIptv::Kresli;
        }
    }
}

/// **Hostiteľ po filme VOD** (`tv_obrazovka` – relácia IPTV): posledná poloha z riadkov prehrávača vláknu IPTV
/// (pamäť polohy – vždy, aj `None`, aby vlákno zabudlo hraný titul) a hlásenie pozretého (H17 – percentá z dĺžky
/// Xtream, len keď je titul TMDB a dĺžka).
pub(crate) fn po_filme(
    riadky: &std::sync::mpsc::Receiver<crate::s3::PrikazS3>,
    hlasit: Option<crate::pozrete::Titul>,
    dlzka_ms: Option<u64>,
    vlakno: &std::sync::mpsc::Sender<PrikazIptv>,
) {
    let riadky: Vec<String> = riadky
        .try_iter()
        .filter_map(|p| match p {
            crate::s3::PrikazS3::Prehravac(r) => Some(r),
            _ => None,
        })
        .collect();
    let poloha = riadky.iter().rev().find_map(|r| crate::tv_obrazovka::poloha_z_priebehu(r));
    let _ = vlakno.send(PrikazIptv::VodPoloha(poloha));
    // H478: tlačidlo Predchádzajúci diel v OSD – vlákno spustí diel pred práve hraným (po uložení polohy)
    if riadky.iter().any(|r| r.trim() == lyra_prud::s3::RIADOK_PREDOSLY) {
        let _ = vlakno.send(PrikazIptv::VodPredosly);
    }
    if let (Some(t), Some(d), Some(ms)) = (hlasit, dlzka_ms.filter(|&d| d > 0), poloha) {
        let percenta = (ms as f64 * 100.0 / d as f64).clamp(0.0, 100.0);
        crate::pozrete::nahlas(t, lyra_pozrete::Akcia::Stop, percenta);
    }
}

/// Miesto IPTV na karte procesu TV (Nastavenia); bez karty `None`.
fn ulozenie_domova() -> Option<super::UlozenieIptv<super::MiestoIptv>> {
    crate::pocasie_domova::karta().map(|k| super::UlozenieIptv(super::MiestoIptv(k.0)))
}

/// **Nastavenia na TV:** voľba „Pamätať polohu IPTV“ pre riadok – `Some(true)` zapnuté (aj neuložená), `None` =
/// karta sa nedá otvoriť (voľba by sa neuložila – riadok sa neukáže).
pub(crate) fn pamatat_polohu_domova() -> Option<bool> {
    let mut u = ulozenie_domova()?;
    let b = u.citaj(Zaznam::PamatatPolohu).ok()?;
    Some(zapnute_z(Ok(b)))
}

/// **Nastavenia na TV – voľby IPTV na karte:** kvalita filmov (H409 – slot `IPTV/kvalita`, ten istý ako webová
/// stránka nastavení a API; platí od ďalšieho filmu), Pamätať polohu IPTV a Vymazať zapamätané polohy (H441 – vlákno
/// IPTV ich prečíta pri ďalšom otvorení Živej TV a pred každým uložením polohy). Vráti `false` pri chybe zápisu
/// (hostiteľ obnoví údaje – ukážu voľbu, ktorá na karte je); iný príkaz = `true`, nič nerobí.
pub(crate) fn prikaz_nastaveni(p: orchidea_tv::nastavenia::PrikazSystemu) -> bool {
    use orchidea_tv::nastavenia::PrikazSystemu as P;
    let (co, r) = match p {
        P::IptvKvalita4k(b) => (
            format!("kvalita filmov {}", if b { "4k" } else { "fhd" }),
            crate::nastavenia_krabicky::uloz_kvalitu_iptv_domova(b),
        ),
        P::IptvPamatatPolohu(b) => (
            format!("pamätať polohu {}", if b { "ano" } else { "nie" }),
            ulozenie_domova()
                .ok_or_else(|| std::io::Error::other("karta nedostupná"))
                .and_then(|mut u| u.zapis(Zaznam::PamatatPolohu, text_volby(b))),
        ),
        P::IptvVymazatPolohy => {
            let r = ulozenie_domova().ok_or_else(|| std::io::Error::other("karta nedostupná")).and_then(
                |mut u| {
                    let n = u
                        .citaj(Zaznam::PolohyVod)?
                        .map_or(0, |b| PamatPolohy::z_textu(&String::from_utf8_lossy(&b)).pocet());
                    u.zapis(Zaznam::PolohyVod, PamatPolohy::default().na_text().as_bytes()).map(|()| n)
                },
            );
            match r {
                Ok(n) => (format!("pamäť polohy vymazaná (titulov {n})"), Ok(())),
                Err(e) => ("pamäť polohy vymazaná".to_string(), Err(e)),
            }
        }
        _ => return true,
    };
    match r {
        Ok(()) => {
            println!("TV nastavenia: IPTV {co}");
            true
        }
        Err(e) => {
            println!("TV nastavenia: IPTV {co} – nepodarilo sa ({e})");
            false
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use lyra_iptv::PametZdrojov;
    use std::sync::{Arc, Mutex};

    fn k(id: &str) -> KlucTitulu {
        KlucTitulu::novy("z1", false, id).unwrap()
    }

    /// Hranice: prvá minúta = začiatok, od 95 % dĺžky dopozerané; bez dĺžky len začiatok a poloha.
    #[test]
    fn h441_hranice_zaciatku_a_konca() {
        let d = Some(6_000_000);
        assert_eq!(rozhodni(0, d), Vysledok::Zaciatok);
        assert_eq!(rozhodni(ZACIATOK_MS - 1, d), Vysledok::Zaciatok);
        assert_eq!(rozhodni(ZACIATOK_MS, d), Vysledok::Poloha(ZACIATOK_MS));
        assert_eq!(rozhodni(5_699_999, d), Vysledok::Poloha(5_699_999));
        assert_eq!(rozhodni(5_700_000, d), Vysledok::Dopozerane, "presne 95 %");
        assert_eq!(rozhodni(7_000_000, d), Vysledok::Dopozerane, "za koncom");
        assert_eq!(rozhodni(5_900_000, None), Vysledok::Poloha(5_900_000), "bez dĺžky koniec nepoznať");
        assert_eq!(rozhodni(30_000, Some(0)), Vysledok::Zaciatok);
        // krátky titul: 95 % skôr než minúta – dopozerané
        assert_eq!(rozhodni(50_000, Some(52_000)), Vysledok::Dopozerane);
    }

    /// Kľúč len z id zdroja a titulu – adresa, meno s medzerou, prázdne či dlhé id sa neuloží.
    #[test]
    fn h441_kluc_bez_adries_a_mien() {
        assert!(KlucTitulu::novy("z1", true, "9001").is_some());
        assert!(KlucTitulu::novy("z1", false, "http://tv.test/movie/ja/tajne/1.mp4").is_none());
        assert!(KlucTitulu::novy("z1", false, "Film Jeden").is_none());
        assert!(KlucTitulu::novy("", false, "1").is_none());
        assert!(KlucTitulu::novy("z1", false, &"1".repeat(NAJDLHSIE_ID + 1)).is_none());
    }

    /// Uloženie a načítanie (text karty), zlé riadky, dvojité kľúče, najnovší prvý, začiatok zabudne.
    #[test]
    fn h441_ulozenie_a_nacitanie() {
        let mut p = PamatPolohy::default();
        assert!(p.uplatni(k("1"), Vysledok::Poloha(600_000), Some(6_000_000)));
        assert!(p.uplatni(KlucTitulu::novy("z1", true, "9001").unwrap(), Vysledok::Dopozerane, None));
        assert!(p.uplatni(k("2"), Vysledok::Poloha(90_000), None));
        assert!(!p.uplatni(k("2"), Vysledok::Poloha(90_000), None), "rovnaké = bez zmeny (nezapisuje sa)");
        let t = p.na_text();
        assert_eq!(t, "v1\nz1\tf\t2\t90000\t-\nz1\td\t9001\tk\t-\nz1\tf\t1\t600000\t6000000");
        assert_eq!(PamatPolohy::z_textu(&t), p);
        assert_eq!(
            p.stav(&k("1")),
            Some(StavPozeraniaVod::Rozpozerane { ms: 600_000, dlzka_ms: Some(6_000_000) })
        );
        // film 1 znova – dopredu
        p.uplatni(k("1"), Vysledok::Poloha(700_000), Some(6_000_000));
        assert!(p.na_text().starts_with("v1\nz1\tf\t1\t700000\t"));
        // začiatok = zabudnúť
        assert!(p.uplatni(k("1"), Vysledok::Zaciatok, Some(6_000_000)));
        assert_eq!((p.stav(&k("1")), p.pocet()), (None, 2));
        assert!(!p.uplatni(k("1"), Vysledok::Zaciatok, None), "nič na zabudnutie");
        // zlé riadky, iná verzia, dvojitý kľúč
        let z = PamatPolohy::z_textu(
            "v1\nz1\tf\t5\t1000\t-\nzle\nz1\tx\t6\t1\t-\nz1\tf\t7\tabc\t-\nz1\tf\t5\t2000\t-\n",
        );
        assert_eq!(
            (z.pocet(), z.stav(&k("5"))),
            (1, Some(StavPozeraniaVod::Rozpozerane { ms: 1000, dlzka_ms: None }))
        );
        assert_eq!(PamatPolohy::z_textu("v9\nz1\tf\t5\t1000\t-").pocet(), 0);
    }

    /// Obmedzenie počtu: najviac 200 titulov, najstarší vypadne (aj pri čítaní dlhšieho textu).
    #[test]
    fn h441_obmedzenie_poctu() {
        let mut p = PamatPolohy::default();
        for i in 0..NAJVIAC_TITULOV + 5 {
            p.uplatni(k(&i.to_string()), Vysledok::Poloha(120_000), None);
        }
        assert_eq!(p.pocet(), NAJVIAC_TITULOV);
        assert_eq!(p.stav(&k("4")), None, "najstaršie vypadli");
        assert!(p.stav(&k("5")).is_some() && p.stav(&k(&(NAJVIAC_TITULOV + 4).to_string())).is_some());
        let mut t = String::from("v1");
        for i in 0..NAJVIAC_TITULOV + 50 {
            t.push_str(&format!("\nz1\tf\t{i}\t120000\t-"));
        }
        assert_eq!(PamatPolohy::z_textu(&t).pocet(), NAJVIAC_TITULOV);
        assert!(p.na_text().len() < 64 * 1024, "zmestí sa do slotu karty");
    }

    /// Atómový zápis na karte (dva sloty R429): poškodený nový zápis → ostane predošlý celý obsah.
    #[test]
    fn h441_atomovy_zapis() {
        let d = std::env::temp_dir().join(format!("iptv-h441-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut u = super::super::UlozenieIptv(crate::s3::Priecinok(d.clone()));
        let mut p = PamatPolohy::default();
        p.uplatni(k("1"), Vysledok::Poloha(600_000), None);
        u.zapis(Zaznam::PolohyVod, p.na_text().as_bytes()).unwrap();
        let stary = p.na_text();
        p.uplatni(k("2"), Vysledok::Poloha(700_000), None);
        u.zapis(Zaznam::PolohyVod, p.na_text().as_bytes()).unwrap();
        assert_eq!(u.citaj(Zaznam::PolohyVod).unwrap().unwrap(), p.na_text().as_bytes());
        // výpadok uprostred zápisu do druhého slotu: polovica súboru
        let druhy = d.join(format!("{}-2", Zaznam::PolohyVod.meno()));
        let b = std::fs::read(&druhy).unwrap();
        std::fs::write(&druhy, &b[..b.len() / 2]).unwrap();
        assert_eq!(u.citaj(Zaznam::PolohyVod).unwrap().unwrap(), stary.as_bytes());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Vlákno IPTV s pamäťou v RAM: film a diel otvoreného detailu (bez siete).
    fn vlakno(u: PametZdrojov) -> (VlaknoIptv, Arc<Mutex<Vec<SpravaIptv>>>) {
        let spravy = Arc::new(Mutex::new(Vec::new()));
        let s2 = Arc::clone(&spravy);
        let vytvor: super::super::ZdielanyVytvor = Arc::new(super::super::klient_siete);
        let epg = super::super::Epg::novy(Arc::clone(&vytvor), Arc::new(|_| {}));
        let mut v = VlaknoIptv::nove(Box::new(u), vytvor, Box::new(move |s| s2.lock().unwrap().push(s)), epg);
        v.zdroj = Some(lyra_iptv::ZdrojIptv {
            id: "z1".into(),
            menovka: "Doma".into(),
            zdroj: lyra_iptv::Zdroj::Xtream {
                server: "http://tv.test".into(),
                meno: "ja".into(),
                heslo: "tajne".into(),
            },
        });
        (v, spravy)
    }

    fn vyber(s: &Arc<Mutex<Vec<SpravaIptv>>>) -> Vec<SpravaIptv> {
        std::mem::take(&mut *s.lock().unwrap())
    }

    /// Úloha a stav zo správ; riadky záznamu bez názvu a id titulu.
    fn uloha_a_stav(s: Vec<SpravaIptv>) -> (Option<lyra_prud::UlohaS3>, Option<StavDetailuVod>) {
        let (mut u, mut st) = (None, None);
        for x in s {
            match x {
                SpravaIptv::UlohaVod(x, ..) => u = Some(*x),
                SpravaIptv::VodStav(x) => st = Some(*x),
                SpravaIptv::Zaznam(z) if z.starts_with("IPTV_POLOHA") => {
                    assert!(!z.contains("Film") && !z.contains("101") && !z.contains("9001"), "{z}")
                }
                _ => {}
            }
        }
        (u, st)
    }

    /// Film: od začiatku → poloha uložená na kartu, stav detailu; Pokračovať od polohy (mínus 5 s); prvá minúta
    /// zabudne; vypnutá voľba nič neuloží ani nepoužije.
    #[test]
    fn h441_film_pokracovat_a_prepinac() {
        let karta = PametZdrojov::default();
        let (mut v, s) = vlakno(karta.clone());
        v.nacitaj_polohy();
        v.vod.detail_filmu = Some(
            lyra_iptv::xtream::rozober_detail_filmu(
                br#"{"info":{"duration_secs":6000},"movie_data":{"stream_id":101,"name":"Film Jeden"}}"#,
                101,
            )
            .unwrap(),
        );
        v.stav_po_detaile();
        assert!(vyber(&s).is_empty(), "nič zapamätané – žiadna správa navyše");
        v.prikaz(PrikazIptv::VodPrehraj(None));
        let (u, _) = uloha_a_stav(vyber(&s));
        assert_eq!(u.unwrap().pokracovat_ms, None);
        v.prikaz(PrikazIptv::VodPoloha(Some(1_800_000)));
        let (_, st) = uloha_a_stav(vyber(&s));
        let rozpozerane = StavPozeraniaVod::Rozpozerane { ms: 1_800_000, dlzka_ms: Some(6_000_000) };
        assert_eq!(st.map(|x| (x.druh, x.id, x.film)), Some((DruhVod::Filmy, 101, Some(rozpozerane))));
        let mut c = karta.clone();
        assert_eq!(c.citaj(Zaznam::PolohyVod).unwrap().unwrap(), b"v1\nz1\tf\t101\t1800000\t6000000");
        // ďalšie otvorenie detailu: stav ide obrazovke
        v.nacitaj_polohy();
        v.stav_po_detaile();
        assert!(matches!(&vyber(&s)[..], [SpravaIptv::VodStav(x)] if x.film == Some(rozpozerane)));
        // Pokračovať
        v.prikaz(PrikazIptv::VodPokracuj(None));
        let (u, _) = uloha_a_stav(vyber(&s));
        assert_eq!(u.unwrap().pokracovat_ms, Some(1_800_000 - NAVRAT_MS));
        // Od začiatku a zastavené v prvej minúte – zabudnúť
        v.prikaz(PrikazIptv::VodPrehraj(None));
        v.prikaz(PrikazIptv::VodPoloha(Some(30_000)));
        let (u, st) = uloha_a_stav(vyber(&s));
        assert_eq!((u.unwrap().pokracovat_ms, st.unwrap().film), (None, None));
        assert_eq!(c.citaj(Zaznam::PolohyVod).unwrap().unwrap(), b"v1");
        // nehralo (žiadna poloha) – nič sa nemení
        v.prikaz(PrikazIptv::VodPrehraj(None));
        v.prikaz(PrikazIptv::VodPoloha(None));
        assert!(uloha_a_stav(vyber(&s)).1.is_none());
        // voľba vypnutá (Nastavenia zapísali kartu): neukladá sa, uložená sa nepoužije ani neukáže
        c.zapis(Zaznam::PolohyVod, b"v1\nz1\tf\t101\t900000\t6000000").unwrap();
        c.zapis(Zaznam::PamatatPolohu, text_volby(false)).unwrap();
        v.nacitaj_polohy();
        v.stav_po_detaile();
        v.prikaz(PrikazIptv::VodPokracuj(None));
        v.prikaz(PrikazIptv::VodPoloha(Some(2_000_000)));
        let (u, st) = uloha_a_stav(vyber(&s));
        assert_eq!((u.unwrap().pokracovat_ms, st), (None, None));
        assert_eq!(c.citaj(Zaznam::PolohyVod).unwrap().unwrap(), b"v1\nz1\tf\t101\t900000\t6000000");
        // znova zapnutá – platí od ďalšieho filmu (voľba sa číta pred uložením)
        c.zapis(Zaznam::PamatatPolohu, text_volby(true)).unwrap();
        v.prikaz(PrikazIptv::VodPrehraj(None));
        v.prikaz(PrikazIptv::VodPoloha(Some(2_000_000)));
        assert!(
            uloha_a_stav(vyber(&s))
                .1
                .is_some_and(|x| matches!(x.film, Some(StavPozeraniaVod::Rozpozerane { ms: 2_000_000, .. })))
        );
    }

    /// Diel seriálu: dopozeraný (posledných 5 %) → ✓ a zameranie na ďalší diel; posledný diel ďalší nemá.
    #[test]
    fn h441_dopozerany_diel_a_dalsi() {
        let (mut v, s) = vlakno(PametZdrojov::default());
        v.nacitaj_polohy();
        v.vod.detail_serialu = Some(
            lyra_iptv::xtream::rozober_detail_serialu(
                br#"{"info":{"name":"Serial"},"episodes":{"1":[
                {"id":"9001","episode_num":1,"title":"Pilot","info":{"duration_secs":2700},"season":1},
                {"id":"9002","episode_num":2,"title":"Druhy","info":{"duration_secs":2700},"season":1}]}}"#,
                77,
            )
            .unwrap(),
        );
        v.prikaz(PrikazIptv::VodPrehraj(Some("9001".into())));
        v.prikaz(PrikazIptv::VodPoloha(Some(2_650_000)));
        let (u, st) = uloha_a_stav(vyber(&s));
        assert_eq!(u.unwrap().dlzka_ms, Some(2_700_000));
        let st = st.unwrap();
        assert_eq!((st.druh, st.id), (DruhVod::Serialy, 77));
        assert_eq!(st.diely, vec![("9001".to_string(), StavPozeraniaVod::Dopozerane)]);
        assert_eq!(st.zamer_diel.as_deref(), Some("9002"));
        // dopozeraný diel sa Pokračovať spustí od začiatku
        v.prikaz(PrikazIptv::VodPokracuj(Some("9001".into())));
        assert_eq!(uloha_a_stav(vyber(&s)).0.unwrap().pokracovat_ms, None);
        // posledný diel dopozeraný – ďalší nie je
        v.prikaz(PrikazIptv::VodPrehraj(Some("9002".into())));
        v.prikaz(PrikazIptv::VodPoloha(Some(2_700_000)));
        let st = uloha_a_stav(vyber(&s)).1.unwrap();
        assert_eq!((st.diely.len(), st.zamer_diel), (2, None));
    }

    /// **H478:** diel seriálu IPTV – úloha nesie Predchádzajúci diel, keď je v detaile diel pred ním (aj posledný
    /// diel predošlej sezóny, špeciál pred 1. sezónou nie); riadok `S3_PREDOSLY` po filme → vlákno spustí ten diel
    /// od začiatku (po uložení polohy), bez požiadavky na službu.
    #[test]
    fn h478_predchadzajuci_diel_iptv() {
        let (mut v, s) = vlakno(PametZdrojov::default());
        v.nacitaj_polohy();
        v.vod.detail_serialu = Some(
            lyra_iptv::xtream::rozober_detail_serialu(
                br#"{"info":{"name":"Serial"},"episodes":{"0":[
                {"id":"9000","episode_num":1,"title":"Special","info":{"duration_secs":600},"season":0}],"1":[
                {"id":"9001","episode_num":1,"title":"Pilot","info":{"duration_secs":2700},"season":1},
                {"id":"9002","episode_num":2,"title":"Druhy","info":{"duration_secs":2700},"season":1}],"2":[
                {"id":"9003","episode_num":1,"title":"Treti","info":{"duration_secs":2700},"season":2}]}}"#,
                77,
            )
            .unwrap(),
        );
        let diely = v.vod.detail_serialu.as_ref().unwrap().diely.clone();
        assert_eq!(predosly_dielu(&diely, "9003").as_deref(), Some("9002"), "cez hranicu sezóny");
        assert_eq!(predosly_dielu(&diely, "9002").as_deref(), Some("9001"));
        assert_eq!(predosly_dielu(&diely, "9001"), None, "špeciál pred 1. sezónou nie");
        assert_eq!(predosly_dielu(&diely, "9000"), None, "prvý");
        assert_eq!(predosly_dielu(&diely, "x"), None);
        v.prikaz(PrikazIptv::VodPrehraj(Some("9003".into())));
        let u = uloha_a_stav(vyber(&s)).0.unwrap();
        assert!(u.predosly_diel && u.popis.podnazov.as_deref().is_some_and(|p| p.contains("S2 E1")));
        // po filme: poloha, potom Predchádzajúci diel → úloha dielu 9002 od začiatku, opäť s predchádzajúcim
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(crate::s3::PrikazS3::Prehravac("S3_PRIEBEH udalost=stop poloha_ms=60000".into())).unwrap();
        tx.send(crate::s3::PrikazS3::Prehravac("S3_PREDOSLY".into())).unwrap();
        let (vt, vr) = std::sync::mpsc::channel();
        po_filme(&rx, None, None, &vt);
        let prikazy: Vec<PrikazIptv> = vr.try_iter().collect();
        assert!(matches!(&prikazy[..], [PrikazIptv::VodPoloha(Some(60_000)), PrikazIptv::VodPredosly]));
        for p in prikazy {
            v.prikaz(p);
        }
        let u = uloha_a_stav(vyber(&s)).0.expect("úloha predchádzajúceho dielu");
        assert!(
            u.predosly_diel
                && u.pokracovat_ms.is_none()
                && u.popis.podnazov.as_deref().is_some_and(|p| p.contains("S1 E2"))
        );
        // prvý diel sezóny 1: bez predchádzajúceho (špeciál nie); tlačidlo by nebolo – vlákno nič nespustí
        v.prikaz(PrikazIptv::VodPrehraj(Some("9001".into())));
        assert!(!uloha_a_stav(vyber(&s)).0.unwrap().predosly_diel);
        v.prikaz(PrikazIptv::VodPredosly);
        assert!(uloha_a_stav(vyber(&s)).0.is_none());
    }
}
