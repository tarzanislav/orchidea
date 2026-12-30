//! **Záložka Hry v LÝRE** (H436, vlákno D) – zapojenie herného rámca `orchidea_tv::hry` do relácie LÝRY.
//!
//! - obsah záložky: kategórie a hry z katalógu ([`orchidea_tv::hry::katalog::polozky`]) – nič z disku;
//! - OK na hre: vlastná slučka relácie – kláves ovládača → [`HraNaObrazovke::kluc`], kláves USB klávesnice
//!   → [`HraNaObrazovke::klaves`] (Klaviatúra), tik len vtedy, keď ho hra chce (časovač kola, rytmus, beh robota),
//!   prekreslenie len po zmene (**chladný systém**), pauza ako okno otázky (celá obrazovka);
//! - Domov ukončí LÝRU, odchod z hry (Späť na úvode, Ukončiť v pauze) vráti do zoznamu hier.
//!
//! **Zatiaľ bez zvuku hier** (tóny Klaviatúry, krátke zvuky kvízu): zvuk ide cez prehrávač, ktorý drží vlákno A –
//! hra sa dá hrať aj potichu, zvuky pribudnú s ním. Profil hráča (Pokojné tempo · Základ · Pokročilé · Expert)
//! sa volí riadkom na konci koreňa záložky Hry a pamätá sa v stave LÝRY (predvolene Základ).
//! Nič sa neukladá a nič neodchádza von (rebríček je len v pamäti počas hry).

use std::sync::mpsc;
use std::time::{Duration, Instant};

use orchidea_tv::hry::casovac::VolbaCasu;
use orchidea_tv::hry::katalog::{self, HraNaObrazovke, OdozvaHry, UdajeHier};
use orchidea_tv::hry::profil::Profil;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::lyra::{Polozka, Ziadost};

use super::{
    KoniecRelacie, KrokObrazu, Lyra, MENO, Obrazovka, StavObrazu, Vstup, je_domov, prijmi_do, zhasni_relaciu,
};

/// Perióda tiku, keď ho hra chce (časovač kola, rytmus Klaviatúry, krok robota) – 20 snímok za sekundu stačí.
pub(super) const PERIODA_TIKU: Duration = Duration::from_millis(50);

/// Obsah záložky Hry pre žiadosť obrazovky (koreň = kategórie a na konci riadok profilu hráča, priečinok = hry
/// kategórie).
pub(super) fn obsah(z: &Ziadost, j: orchidea_tv::texty::Jazyk, profil: Profil) -> Vec<Polozka> {
    let cesta: Vec<u32> = z.priecinok.into_iter().collect();
    let mut v = katalog::polozky(&cesta, j);
    if cesta.is_empty() {
        v.push(katalog::polozka_profilu(profil, j));
    }
    v
}

/// Semienko pre poradie otázok (pri každom spustení iné, nie je to tajomstvo).
fn semienko() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
}

/// Nakreslí hru, alebo okno pauzy, ak je otvorené (okno otázky kreslí celú obrazovku – hra pod ním sa nekreslí;
/// v kvíze tak pauza zakryje aj odpovede).
fn kresli(o: &mut Obrazovka, h: &HraNaObrazovke, v: &Vzhlad) {
    match h.kresli_pauzu(v, o.mierka) {
        Some(p) => o.prenes(&p),
        None => o.prenes(&h.kresli(v, o.mierka)),
    }
}

/// Čo urobiť po odozve hry: `true` = hra skončila (späť do zoznamu).
fn po_odozve(o: &mut Obrazovka, h: &HraNaObrazovke, v: &Vzhlad, odozva: &OdozvaHry) -> bool {
    if odozva.odchod {
        return true;
    }
    if odozva.prekreslit && o.obraz() == StavObrazu::Zapnuty {
        kresli(o, h, v);
    }
    false
}

impl Lyra {
    /// **Hra** `id` zo záložky Hry. Vráti dôvod konca relácie, ak sa má LÝRA zavrieť celá (Domov, koniec vstupu);
    /// po odchode z hry sa vráti `None` a zoznam hier sa prekreslí.
    pub(super) fn hra(
        &mut self,
        o: &mut Obrazovka,
        vstup: &mpsc::Receiver<Vstup>,
        v: &Vzhlad,
        ine: &mut Vec<Vstup>,
        id: u32,
    ) -> Option<KoniecRelacie> {
        let udaje = UdajeHier { obce: crate::tv_obrazovka::OBCE };
        let profil = self.stav.profil_hier;
        let mut h = katalog::spusti(id, self.st, profil, semienko(), VolbaCasu::Normalny, v.jazyk, &udaje)?;
        println!("TV {MENO}: HRA_START id={id} profil={}", profil.kod());
        kresli(o, &h, v);
        let mut tik_od = Instant::now();
        let koniec = loop {
            let cakaj = if h.potrebuje_tiky() {
                PERIODA_TIKU.saturating_sub(tik_od.elapsed()).max(Duration::from_millis(5))
            } else {
                Duration::from_secs(3600)
            };
            let prijate = prijmi_do(vstup, cakaj);
            match o.krok_obrazu(&prijate) {
                KrokObrazu::Spracuj => {}
                KrokObrazu::Nic => continue,
                KrokObrazu::Prebud => {
                    kresli(o, &h, v);
                    o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                    continue;
                }
                KrokObrazu::Setric => {
                    zhasni_relaciu(o, StavObrazu::Cierny, "LÝRA – hra");
                    continue;
                }
                KrokObrazu::Zhasni(z) => {
                    zhasni_relaciu(o, z, "LÝRA – hra");
                    continue;
                }
            }
            match prijate {
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if h.potrebuje_tiky() {
                        let ms = tik_od.elapsed().as_millis().min(1000) as u32;
                        tik_od = Instant::now();
                        let odozva = h.tik(ms);
                        if po_odozve(o, &h, v, &odozva) {
                            break None;
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => {
                    break Some(KoniecRelacie::KoniecVstupu);
                }
                Ok(Vstup::Obraz(_) | Vstup::Setric) => {}
                Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..))) => {
                    if je_domov(&x) {
                        break Some(KoniecRelacie::Domov);
                    }
                    self.praca.cinnost();
                    // čas stál – po klávese tik nezačne s nahromadeným oneskorením
                    if !h.potrebuje_tiky() {
                        tik_od = Instant::now();
                    }
                    let odozva = match x {
                        // USB klávesnica v Klaviatúre: klávesy hrajú tóny (kód Linuxu)
                        Vstup::Klaves(kod, _) if h.chce_klavesy() => h.klaves(kod, true),
                        _ => match super::tlacidlo(&x).and_then(crate::tv_obrazovka::kluc_domova) {
                            Some(k) => h.kluc(k, v.jazyk),
                            None => continue,
                        },
                    };
                    if po_odozve(o, &h, v, &odozva) {
                        break None;
                    }
                }
                Ok(x) => ine.push(x),
            }
        };
        println!("TV {MENO}: HRA_KONIEC id={id}");
        koniec
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_tv::lyra::{DruhPolozky, Zalozka, Zoradenie};
    use orchidea_tv::texty::Jazyk;

    fn ziadost(priecinok: Option<u32>) -> Ziadost {
        Ziadost { zalozka: Zalozka::Hry, miesto: 0, priecinok, zoradenie: Zoradenie::Nazov }
    }

    #[test]
    fn h436_obsah_zalozky_hry_z_katalogu() {
        let mut koren = obsah(&ziadost(None), Jazyk::Sk, Profil::Zaklad);
        // na konci koreňa riadok profilu hráča
        let p = koren.pop().expect("riadok profilu");
        assert_eq!(
            (p.id, p.druh, p.nazov.as_str()),
            (katalog::ID_PROFILU, DruhPolozky::Nastavenie, "Profil: Základ")
        );
        assert_eq!(p.popis.as_deref(), Some("OK – zmeniť · platí pre všetky hry"));
        assert_eq!(
            obsah(&ziadost(None), Jazyk::Sk, Profil::PokojneTempo).pop().unwrap().nazov,
            "Profil: Pokojné tempo"
        );
        assert!(!koren.is_empty());
        assert!(koren.iter().all(|p| p.druh == DruhPolozky::Priecinok));
        assert!(koren.iter().all(|p| p.id != katalog::ID_PROFILU), "id profilu sa nebije s kategóriami");
        assert!(katalog::HraId::VSETKY.iter().all(|h| h.id() != katalog::ID_PROFILU), "ani s hrami");
        let mut hier = 0;
        for k in &koren {
            let hry = obsah(&ziadost(Some(k.id)), Jazyk::Sk, Profil::Zaklad);
            assert_eq!(hry.len() as u32, k.pocet.unwrap_or(0), "{}", k.nazov);
            assert!(hry.iter().all(|p| p.druh == DruhPolozky::Hra));
            hier += hry.len();
        }
        assert_eq!(hier, katalog::HraId::VSETKY.len(), "každá hra v práve jednej kategórii");
        // každá hra sa dá spustiť s údajmi systému (aj mapa – zoznam obcí okna Počasia)
        let st = orchidea_vzhlad::miery::StupnicaTv::pre(&orchidea_vzhlad::miery::MeraniaObrazovky::z_edid(
            95,
            54,
            orchidea_vzhlad::miery::VelkostPisma::Bezne,
        ));
        let udaje = UdajeHier { obce: crate::tv_obrazovka::OBCE };
        // profil dookola a uložený v stave LÝRY
        let mut pr = Profil::Zaklad;
        for _ in 0..4 {
            pr = katalog::dalsi_profil(pr);
        }
        assert_eq!(pr, Profil::Zaklad);
        let stav = super::super::stav::StavLyry { profil_hier: Profil::Expert, ..Default::default() };
        assert_eq!(super::super::stav::StavLyry::z_textu(&stav.text()).unwrap().profil_hier, Profil::Expert);
        assert!(
            !super::super::stav::StavLyry::default().text().contains("profil_hier"),
            "predvolený sa nezapisuje"
        );
        for hra in katalog::HraId::VSETKY {
            assert!(
                katalog::spusti(hra.id(), st, Profil::Zaklad, 1, VolbaCasu::Normalny, Jazyk::Sk, &udaje)
                    .is_some(),
                "{hra:?}"
            );
        }
    }
}
