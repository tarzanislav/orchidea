//! **Hostiteľ riadenia pre nové rozhranie:** riadenie beží v jednom vlastnom vlákne, rozhranie mu posiela príkazy
//! JSON ([`Riadenie::most`]) a dostáva udalosti, keď sa niečo zmenilo. Okno (Tauri) tak nikdy nečaká na server ani
//! na disk a riadenie ostáva jednoduché, bez zámkov.

use crate::prehravanie::{ChybaZdroja, Dielo, Hlas, KdeSom};
use crate::riadenie::{Prostredie, Riadenie, ZiadostOkna};
use crate::testovaci;
use crate::ucet::{self, Ucet};
use orchidea_media::json::{self, Json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

/// Najčastejšie udalosť rozhraniu (pokrok sťahovania by ho inak budil desiatky ráz za sekundu).
const ODSTUP_UDALOSTI: Duration = Duration::from_millis(200);
/// Bez príkazu a zobudenia sa riadenie pozrie na čas (nová minúta, skončená relácia).
const TIK: Duration = Duration::from_secs(20);

enum Sprava {
    Prikaz(String, Sender<String>),
    Priecinok(PathBuf),
    Hudba(PathBuf),
    Otvor(String, Sender<Result<Dielo, String>>),
    /// koľké riadenie to je (po prepnutí režimu je nové) a kde sa v diele je
    Miesto(u64, Box<KdeSom>),
    Stahuje(bool, Sender<bool>),
    Zobud,
    Koniec(Sender<()>),
}

/// Zapne alebo vypne testovací režim a dá prostredie, v ktorom sa pokračuje.
pub type Prepni = Box<dyn Fn(bool) -> Result<Prostredie, String> + Send>;

/// Spustené riadenie. Pred zatvorením programu treba [`Hostitel::ukonci`].
#[derive(Debug, Clone)]
pub struct Hostitel {
    posli: Sender<Sprava>,
}

/// Prostredie programu: priečinok aplikácie, uložený účet, hodiny, sťahovanie cez sieť. Mimo Windows účet
/// z premenných prostredia. V testovacom režime ([`crate::testovaci`]) má vlastný priečinok a vymyslený účet.
pub fn prostredie() -> Option<Prostredie> {
    let mut priecinok = crate::system::priecinok_aplikacie()?;
    let testovaci = testovaci::je_zapnuty(&priecinok);
    let ucet = if testovaci {
        priecinok.push(testovaci::PRIECINOK);
        testovaci::ucet()
    } else if cfg!(windows) {
        Ucet::nacitaj(&priecinok.join(ucet::SUBOR_UCTU)).ok().flatten()
    } else {
        Ucet::z_prostredia()
    };
    Some(Prostredie {
        priecinok,
        ucet,
        hodiny: crate::system::teraz,
        pasmo_min: crate::system::posun_miestneho_casu_min(),
        uloz_ucet: |u, p| u.uloz(&p.join(ucet::SUBOR_UCTU)),
        stahovac: crate::rad::stahovac_siete(),
        vyber_priecinka: false,
        tajne: crate::tajne::DPAPI,
        ucty: crate::ucty_stahovania::DPAPI,
        verejne: crate::verejny_program::zo_siete(),
        testovaci,
    })
}

/// Skutočné [`Prepni`].
pub fn prepni_rezim(ano: bool) -> Result<Prostredie, String> {
    let p = crate::system::priecinok_aplikacie().ok_or("Nepoznám priečinok pre nastavenia.")?;
    testovaci::zapni(&p, ano).map_err(|e| format!("Režim sa nepodarilo prepnúť ({e})."))?;
    prostredie().ok_or_else(|| "Nepoznám priečinok pre nastavenia.".into())
}

impl Hostitel {
    /// Spustí riadenie. `udalost` dostane text JSON po zmene, `ziadost` žiadosti na okno (otvoriť priečinok,
    /// schránka, výber priečinka) – obe sa volajú z vlákna riadenia a nesmú čakať.
    ///
    /// `prepni` vybaví príkaz `testovaci_rezim`: doterajšie riadenie sa ukončí a nové začne v tom istom okne.
    pub fn spusti(
        p: Prostredie,
        prepni: Prepni,
        volne_miesto: Option<fn(&Path) -> Option<u64>>,
        udalost: impl Fn(String) + Send + 'static,
        ziadost: impl Fn(ZiadostOkna) + Send + 'static,
    ) -> std::io::Result<Hostitel> {
        let (posli, prijmi) = channel();
        let zobud = posli.clone();
        std::thread::Builder::new().name("riadenie".into()).spawn(move || {
            let nove = |p| {
                let zobud = zobud.clone();
                let mut r = Riadenie::nova(
                    p,
                    Arc::new(move || {
                        let _ = zobud.send(Sprava::Zobud);
                    }),
                );
                r.zapni_pc(volne_miesto);
                r
            };
            slucka(p, &nove, &prepni, &zobud, &prijmi, &udalost, &ziadost);
        })?;
        Ok(Hostitel { posli })
    }

    /// Vybaví príkaz a vráti odpoveď JSON (čaká na vlákno riadenia – volaj mimo vlákna okna).
    pub fn prikaz(&self, text: String) -> String {
        let (tx, rx) = channel();
        let poslane = self.posli.send(Sprava::Prikaz(text, tx)).is_ok();
        let odpoved = if poslane { rx.recv().ok() } else { None };
        odpoved.unwrap_or_else(|| r#"{"chyba":"program sa práve zatvára"}"#.into())
    }

    /// Z odkazu `co` (JSON, `pc/prehravanie/ROZHRANIE.md` časť 2) urobí dielo pre prehrávač; volaj mimo vlákna okna. Na
    /// server čaká len titul z Kinovny, a to kým `plati` vracia `true` (človek si medzitým nepustil niečo iné); inak až
    /// [`crate::prehravanie::Zdroj`] diela.
    pub fn otvor(&self, co: String, plati: &dyn Fn() -> bool) -> Result<Dielo, ChybaZdroja> {
        let (tx, rx) = channel();
        let poslane = self.posli.send(Sprava::Otvor(co, tx)).is_ok();
        let dielo = if poslane { rx.recv().ok() } else { None };
        // zlý odkaz alebo chýbajúci titul ďalší pokus nenapraví
        dielo
            .unwrap_or_else(|| Err("program sa práve zatvára".into()))
            .map_err(|text| ChybaZdroja { text, znova: false })?
            .priprav(plati)
    }

    /// Sťahuje sa niečo (s `aj_caka` aj to, čo čaká v rade)? Keď riadenie práve nestíha odpovedať, radšej áno.
    pub fn stahuje(&self, aj_caka: bool) -> bool {
        let (tx, rx) = channel();
        let poslane = self.posli.send(Sprava::Stahuje(aj_caka, tx)).is_ok();
        poslane && rx.recv_timeout(Duration::from_secs(2)) != Ok(false)
    }

    /// Zastaví sťahovania (rozpracované ostanú uložené a dajú sa dokončiť) a počká na to najviac 3 sekundy.
    pub fn ukonci(&self) {
        let (tx, rx) = channel();
        if self.posli.send(Sprava::Koniec(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(3));
        }
    }

    /// Priečinok vybraný v dialógu.
    pub fn vybrany_priecinok(&self, p: PathBuf) {
        let _ = self.posli.send(Sprava::Priecinok(p));
    }

    /// Priečinok s hudbou vybraný v dialógu.
    pub fn vybrana_hudba(&self, p: PathBuf) {
        let _ = self.posli.send(Sprava::Hudba(p));
    }
}

/// `{"prikaz":"testovaci_rezim","ano":true}`
fn prepinac(t: &str) -> Option<bool> {
    let j = json::rozober(t.contains("testovaci_rezim").then_some(t)?.as_bytes()).ok()?;
    let nas = j.kluc("prikaz").and_then(Json::text).as_deref() == Some("testovaci_rezim");
    j.kluc("ano").and_then(Json::logicka).filter(|_| nas)
}

fn slucka(
    p: Prostredie,
    nove: &dyn Fn(Prostredie) -> Riadenie,
    prepni: &Prepni,
    posli: &Sender<Sprava>,
    prijmi: &Receiver<Sprava>,
    udalost: &dyn Fn(String),
    ziadost: &dyn Fn(ZiadostOkna),
) {
    let miesta = |kolke: u64| -> Hlas {
        let m = posli.clone();
        Arc::new(move |k| {
            let _ = m.send(Sprava::Miesto(kolke, Box::new(k)));
        })
    };
    let (mut testovaci, mut kolke, mut hlas) = (p.testovaci, 0, miesta(0));
    let mut r = nove(p);
    let mut posledna = Instant::now() - ODSTUP_UDALOSTI;
    let mut caka: Option<String> = None;
    loop {
        // čakajúca udalosť sa pošle najneskôr po odstupe
        let dokedy = match caka {
            Some(_) => ODSTUP_UDALOSTI.saturating_sub(posledna.elapsed()),
            None => r.dalsi_pohlad().map_or(TIK, |d| d.min(TIK)),
        };
        match prijmi.recv_timeout(dokedy) {
            Ok(Sprava::Prikaz(t, odpoved)) => {
                let v = match prepinac(&t).filter(|ano| *ano != testovaci).map(prepni) {
                    None if prepinac(&t).is_some() => r#"{"ok":null}"#.into(),
                    None => r.most(&t),
                    Some(Err(e)) => Json::Objekt(vec![("chyba".into(), e.into())]).zapis(),
                    Some(Ok(p)) => {
                        r.pri_zatvoreni();
                        (testovaci, kolke, caka) = (p.testovaci, kolke + 1, None);
                        hlas = miesta(kolke);
                        r = nove(p);
                        r#"{"ok":null}"#.into()
                    }
                };
                let _ = odpoved.send(v);
            }
            Ok(Sprava::Priecinok(p)) => {
                r.vybrany_priecinok(p);
            }
            Ok(Sprava::Hudba(p)) => r.vybrana_hudba(p),
            Ok(Sprava::Stahuje(aj_caka, odpoved)) => {
                let _ = odpoved.send(r.stahuje(aj_caka));
            }
            Ok(Sprava::Otvor(co, odpoved)) => {
                let _ = odpoved.send(r.otvor_dielo(&co, &hlas));
            }
            // čo hralo pred prepnutím režimu, do nového nepatrí
            Ok(Sprava::Miesto(n, k)) if n == kolke => r.zapis_miesto(&k),
            Ok(Sprava::Miesto(..)) => {}
            Ok(Sprava::Zobud) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Sprava::Koniec(hotovo)) => {
                r.pri_zatvoreni();
                let _ = hotovo.send(());
                return;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
        while let Some(z) = r.vezmi_ziadost() {
            ziadost(z);
        }
        if let Some((u, dolezita)) = r.most_udalost() {
            // hlásenie sa nesmie stratiť v neskoršej udalosti bez neho
            if dolezita && let Some(stara) = caka.take() {
                udalost(stara);
            }
            if caka.is_none() || dolezita {
                caka = Some(u);
            }
        }
        if posledna.elapsed() >= ODSTUP_UDALOSTI
            && let Some(u) = caka.take()
        {
            posledna = Instant::now();
            udalost(u);
        }
    }
}
