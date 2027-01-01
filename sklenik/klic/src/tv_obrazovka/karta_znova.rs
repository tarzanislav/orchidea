//! **H489 – nastavenia Domova, keď je karta zaneprázdnená** (`EBUSY` – oddiel má práve iný proces).
//!
//! Slučka Domova na kartu nečaká (prvý obraz sa nezdrží). Čo sa pri štarte nedalo prečítať, platí zatiaľ predvolené
//! **len v pamäti**: na kartu sa nezapíše nič, kým sa z nej voľby neprečítajú ([`VolbyTv::docitaj`]). Pomocné vlákno
//! počká, kým sa karta uvoľní, a pošle [`Vstup::KartaVolna`] – Domov voľby prečíta, použije a uloží, čo sa medzitým
//! zmenilo. Voľbu počasia prečíta rovnako neskôr vlákno počasia ([`pd::spusti_vlakno`]). Nový režim obrazu platí od
//! ďalšieho otvorenia obrazovky (film, meranie, hybrid) – kvôli dočítaniu sa obraz neprepína.

use super::*;

/// Čo Domov karte dlhuje.
#[derive(Debug, Default)]
pub(super) struct DlhKarty {
    /// voľby na karte sme ešte neprečítali
    pub neprecitane: bool,
    /// zmena sa neuložila
    neulozene: bool,
    /// pomocné vlákno čaká na kartu
    caka: bool,
    /// koľkokrát už čakalo od posledného úspechu
    pokusov: usize,
}

/// Karta, ktorá nejde ani po toľkých ohláseniach, je pokazená alebo len na čítanie – ďalej sa skúša už len pri zmene
/// nastavenia (chladný systém: žiadne budenie donekonečna).
const NAJVIAC_CAKANI: usize = 10;

impl VolbyTv {
    /// Voľby z karty, ak sa pri štarte neprečítali – čo sa medzitým zmenilo, ostáva. `false` = karta ešte nejde.
    pub(super) fn docitaj(&mut self) -> bool {
        if !self.dlh.neprecitane {
            return true;
        }
        let Some(Ok(z_karty)) = self.karta.as_ref().map(nt::citaj) else { return false };
        self.dlh.neprecitane = false;
        println!("TV nastavenia: prečítané dodatočne ({})", z_karty.popis());
        self.ulozene = std::mem::take(&mut self.ulozene).doplnene(z_karty);
        // šetrič, vzhľad a okraje platia v celom procese; zmena z telefónu alebo PC, ktorá prišla skôr, ostáva
        nt::nastav_setric(nt::setric_ulozeny().or(self.ulozene.setric));
        nt::nastav_vzhlad(nt::vzhlad_ulozeny().or(self.ulozene.vzhlad));
        nt::nastav_okraje(nt::okraje_ulozene().or(self.ulozene.okraje_tv));
        true
    }

    /// Voľby sa teraz nedajú uložiť – uložia sa, keď sa karta uvoľní.
    pub(super) fn odloz_ulozenie(&mut self, preco: &str) {
        println!("TV nastavenia: zatiaľ neuložené ({preco})");
        self.dlh.neulozene = true;
        self.pockaj_na_kartu();
    }

    /// Pomocné vlákno, ktoré počká na kartu a ohlási ju slučke – najviac jedno, len keď je na čo čakať, s rastúcim
    /// odstupom a najviac [`NAJVIAC_CAKANI`]-krát.
    pub(super) fn pockaj_na_kartu(&mut self) {
        let (Some(k), false, true) = (&self.karta, self.dlh.caka, self.dlh.neprecitane || self.dlh.neulozene)
        else {
            return;
        };
        let Some(tx) = ODOSLI_DOMOVA.with(|t| t.borrow().clone()) else { return };
        if self.dlh.pokusov >= NAJVIAC_CAKANI {
            return;
        }
        let odstup = crate::karta_pripojenie::dalsi_pokus(self.dlh.pokusov);
        self.dlh.pokusov += 1;
        let k = k.0.clone();
        let vlakno = std::thread::Builder::new().name("karta-znova".into()).spawn(move || {
            let _ = sys::nizka_priorita();
            // karta môže byť medzi neúspešným zápisom a prvým pokusom už voľná – pokus nie hneď
            std::thread::sleep(odstup);
            if crate::karta_pripojenie::pockaj_na_kartu(&k) {
                let _ = tx.send(Vstup::KartaVolna);
            }
        });
        self.dlh.caka = vlakno.is_ok();
    }

    /// Karta je voľná: prečítať, čo sa neprečítalo, a uložiť, čo sa neuložilo.
    fn po_uvolneni(&mut self) {
        self.dlh.caka = false;
        if !self.docitaj() {
            return self.pockaj_na_kartu();
        }
        if std::mem::take(&mut self.dlh.neulozene) {
            self.uloz();
        }
        if !self.dlh.neulozene {
            self.dlh.pokusov = 0;
        }
    }
}

/// Slučka Domova: [`Vstup::KartaVolna`] – voľby z karty platia hneď (jazyk, písmo, vzhľad, okraje, dni počasia);
/// `kresli` = na obrazovke je Domov.
pub(super) fn karta_volna(
    volby: &mut VolbyTv,
    (o, d, v, st): (&mut Obrazovka, &mut Domov, &mut Vzhlad, &mut StupnicaTv),
    pocasie: &PocasieDomova,
    kresli: bool,
) {
    let pred = volby.ulozene.clone();
    volby.po_uvolneni();
    if volby.ulozene == pred {
        return;
    }
    volby.uplatni();
    v.jazyk = volby.jazyk();
    if let Some(r) = prepni_temu(v, volby.vzhlad()) {
        println!("{r}");
    }
    *st = o.stupnica(volby.velkost());
    d.nastav_dni_pocasia(dni_pocasia(volby));
    d.udalost(Udalost::Obrazovka(*st));
    d.udalost(Udalost::Udaje(Box::new(udaje(pocasie.clone()))));
    o.podklad_pocasia = None;
    if kresli {
        kresli_domov_s_temou(o, d, v);
    }
}

/// Miesto domácnosti a odtlačok jeho zápisu (`pd::citaj_pri_starte`).
type Domacnost = Option<(sklenik_korene::poloha::MiestoDomacnosti, String)>;

/// Voľba počasia pri štarte Domova: `None` = karta nedostupná, `Some(None)` = nič uložené. Zaneprázdnená karta →
/// druhá hodnota: čítanie, ktoré zopakuje vlákno počasia.
pub(super) fn volba_pocasia(
    karta: Option<&pd::KartaDomova>,
    domacnost: Domacnost,
    zdroj: pd::ZdrojDomacnosti,
) -> (Option<Option<VolbaPocasia>>, Option<pd::CitajZnova>) {
    let Some(k) = karta.cloned() else { return (None, None) };
    let citaj = move || pd::citaj_pri_starte(&k, domacnost.as_ref(), zdroj, OBCE);
    match citaj() {
        Ok((v, riadok)) => {
            if let Some(r) = riadok {
                println!("TV {r}");
            }
            (Some(v), None)
        }
        Err(e) if crate::karta_pripojenie::je_zaneprazdnena(&e) => (None, Some(Box::new(citaj))),
        Err(_) => (None, None),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::karta_pripojenie::skusobne_jadro::Karta;
    use crate::nastavenia_tv::UlozeneNastavenia;
    use orchidea_tv::texty::Jazyk;

    fn v_hlavnom<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::Builder::new().name("main".into()).spawn(f).unwrap().join().unwrap()
    }

    fn ulozene() -> UlozeneNastavenia {
        UlozeneNastavenia {
            jazyk: Some(Jazyk::Cs),
            velkost_pisma: Some(VelkostPisma::Vacsie),
            dni_pocasia: Some(7),
            ..Default::default()
        }
    }

    /// Karta zaneprázdnená len pri čítaní po štarte Domova; hneď potom Domov uloží videné „Čo je nové“ (na 05 dve
    /// sekundy po neúspešnom čítaní). Voľby človeka musia na karte ostať.
    #[test]
    fn h489_volby_na_karte_prezije_zaneprazdnene_citanie() {
        let k = Karta::nova("volby");
        let karta = pd::KartaDomova(k.oddiely());
        nt::uloz(&karta, &ulozene()).unwrap();
        k.zaneprazdni(1);
        let kv = karta.clone();
        v_hlavnom(move || {
            let mut v = VolbyTv::nacitaj(&Default::default(), Some(kv));
            v.ulozene.novinky = Some("2026-12-28 11:22".into());
            v.uloz();
        });
        let po = nt::citaj(&karta).unwrap();
        let chcem = UlozeneNastavenia { novinky: Some("2026-12-28 11:22".into()), ..ulozene() };
        assert_eq!(
            (po.jazyk, po.velkost_pisma, po.dni_pocasia, po.novinky),
            (chcem.jazyk, chcem.velkost_pisma, chcem.dni_pocasia, chcem.novinky)
        );
    }
    /// Karta zaneprázdnená dlhšie: predvolené hodnoty sa na ňu nezapíšu, pomocné vlákno ohlási uvoľnenie a slučka
    /// voľby prečíta a uloží zmenu, ktorá medzitým prišla.
    #[test]
    fn h489_volby_sa_precitaju_a_ulozia_po_uvolneni_karty() {
        let k = Karta::nova("volby-neskor");
        let karta = pd::KartaDomova(k.oddiely());
        nt::uloz(&karta, &ulozene()).unwrap();
        k.zaneprazdni(u32::MAX);
        let kv = karta.clone();
        let (tx, rx) = mpsc::channel();
        let (vtx, vrx) = mpsc::channel();
        let slucka = std::thread::Builder::new().name("main".into()).spawn(move || {
            ODOSLI_DOMOVA.with(|t| *t.borrow_mut() = Some(tx));
            let mut v = VolbyTv::nacitaj(&Default::default(), Some(kv));
            assert_eq!(v.ulozene.jazyk, None, "zatiaľ predvolené");
            v.ulozene.dni_pocasia = Some(5);
            v.uloz();
            vtx.send(()).unwrap();
            assert!(matches!(rx.recv_timeout(Duration::from_secs(20)), Ok(Vstup::KartaVolna)));
            v.po_uvolneni();
            v.ulozene.clone()
        });
        vrx.recv_timeout(Duration::from_secs(20)).unwrap();
        k.uvolni();
        let v_pamati = slucka.unwrap().join().unwrap();
        let po = nt::citaj(&karta).unwrap();
        for n in [&v_pamati, &po] {
            assert_eq!(
                (n.jazyk, n.velkost_pisma, n.dni_pocasia),
                (Some(Jazyk::Cs), Some(VelkostPisma::Vacsie), Some(5))
            );
        }
    }

    /// Pokazená karta (nie `EBUSY`): čakanie sa po niekoľkých pokusoch skončí – Domov sa nebudí donekonečna.
    #[test]
    fn h489_pokazena_karta_nebudi_domov_donekonecna() {
        let k = Karta::nova("pokazena");
        let karta = pd::KartaDomova(k.oddiely());
        nt::uloz(&karta, &ulozene()).unwrap();
        std::fs::remove_dir_all(&k.koren).unwrap();
        let ohlaseni = v_hlavnom(move || {
            let (tx, rx) = mpsc::channel();
            ODOSLI_DOMOVA.with(|t| *t.borrow_mut() = Some(tx));
            let mut v = VolbyTv::nacitaj(&Default::default(), Some(karta));
            assert!(v.dlh.neprecitane);
            let mut n = 0;
            while let Ok(Vstup::KartaVolna) = rx.recv_timeout(Duration::from_secs(2)) {
                n += 1;
                v.po_uvolneni();
            }
            n
        });
        assert_eq!(ohlaseni, NAJVIAC_CAKANI);
    }

    /// Voľba počasia: zaneprázdnená karta nie je „nič uložené“ (okno výberu by sa otvorilo samo) – vlákno počasia ju
    /// prečíta, keď sa karta uvoľní.
    #[test]
    fn h489_miesto_pocasia_sa_docita() {
        let k = Karta::nova("pocasie");
        let karta = pd::KartaDomova(k.oddiely());
        let m = pd::MiestoPocasia::nove("Kraj", "Obec", 48.1, 17.1).unwrap();
        pd::uloz(&karta, &VolbaPocasia::Miesto(m.clone())).unwrap();
        k.zaneprazdni(1);
        let kv = karta.clone();
        let (volba, znova) = v_hlavnom(move || volba_pocasia(Some(&kv), None, pd::ZdrojDomacnosti::Zberac));
        assert_eq!(volba, None, "nie „nič uložené“");
        let (v, _) = znova.expect("čítanie sa zopakuje")().unwrap();
        assert_eq!(v, Some(VolbaPocasia::Miesto(m)));
    }
}
