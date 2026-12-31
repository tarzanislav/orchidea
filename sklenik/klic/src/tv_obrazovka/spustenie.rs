//! **H497 – spustenie procesu Domova a cesta klávesov k nemu** (vyňaté z `tv_obrazovka.rs`, strážca veľkosti H423):
//! budík, ktorým Domov zobudí hlavnú slučku správcu systému (V1 kontroly H496), klávesy s časom stlačenia (V4)
//! a počet klávesov, ktoré pri novom štarte Domova nemal kto prijať (D2).

use super::*;
use crate::ovladanie::{budik, s_casom, teraz_ms};

/// Riadky Domova, jeho vstup, číslo procesu a budík pre `poll` hlavnej slučky.
pub(super) type Tv = (mpsc::Receiver<String>, std::process::ChildStdin, i32, budik::Budik);

pub(super) fn spusti_tv(po_hybride: bool, po_merani: bool) -> std::io::Result<Tv> {
    use std::io::BufRead;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    // H378: obrazovka štartu ostala na televízore – Domov ju ukáže ako prvú (inak premenná preč)
    let start = START_PRE_DOMOV.lock().unwrap_or_else(|e| e.into_inner()).take();
    let mut prikaz = Command::new("/proc/self/exe");
    match start {
        Some(v) => prikaz.env(crate::start_obraz::PREMENNA_STARTU, v),
        None => prikaz.env_remove(crate::start_obraz::PREMENNA_STARTU),
    };
    let mut dieta = prikaz
        .arg("--tv")
        .args(po_hybride.then_some(ARG_PO_HYBRIDE))
        .args(po_merani.then_some(ARG_Z_PAMATE))
        // H43: vlastná skupina procesov – poistka ukončí Domov aj jeho prehrávač jedným signálom
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let vystup = dieta.stdout.take().ok_or_else(|| std::io::Error::other("bez výstupu"))?;
    let vstup = dieta.stdin.take().ok_or_else(|| std::io::Error::other("bez vstupu"))?;
    let (tx, rx) = mpsc::channel();
    // H497 (V1): riadok, na ktorý má správca systému odpovedať, ho zobudí hneď (`ovladanie::budik`)
    let (mut zvonec, budik) = budik::novy()?;
    std::thread::Builder::new().name("tv-vystup".into()).spawn(move || {
        for r in std::io::BufReader::new(vystup).lines().map_while(Result::ok) {
            let zazvonit = budi_spravcu(&r);
            if tx.send(r).is_err() {
                break;
            }
            if zazvonit {
                zvonec.zazvon();
            }
        }
        // koniec Domova: najprv kanál, potom rúra budíka – slučka po prebudení koniec už vidí
        drop(tx);
        drop(zvonec);
    })?;
    let pid = i32::try_from(dieta.id()).unwrap_or(0);
    Ok((rx, vstup, pid, budik))
}

/// Riadok Domova, na ktorý správca systému reaguje (odpoveď na otázku, vypnutie, začiatok a koniec filmu, časovač …)
/// – slučku zobudí hneď. Záznam, odpovede na tep a šetrič počkajú do jej ďalšieho kola ako doteraz (žiadne
/// prebudenie navyše).
fn budi_spravcu(r: &str) -> bool {
    !matches!(
        riadok_domova(r),
        RiadokDomova::Zaznam(_)
            | RiadokDomova::LenPoistke
            | RiadokDomova::Zijem
            | RiadokDomova::Setric(..)
            | RiadokDomova::Predchladenie(_)
    )
}

/// **H497:** budík bežiaceho Domova a meranie odpovede správcu.
#[derive(Default)]
pub(super) struct OvladanieDomova {
    budik: Option<budik::Budik>,
    /// najdlhšie čakanie riadku Domova na správcu systému od posledného súhrnu (ms)
    odpoved_ms: Option<u64>,
    /// D2: klávesy, keď Domov nebežal (nový štart) – nevykonajú sa, len sa spočítajú
    bez_domova: u32,
}

impl OvladanieDomova {
    pub(super) fn novy_domov(&mut self, b: budik::Budik) {
        self.budik = Some(b);
    }

    pub(super) fn pred_citanim(&mut self) {
        if let Some(d) = self.budik.as_mut().and_then(budik::Budik::vyber) {
            let ms = d.as_millis() as u64;
            self.odpoved_ms = Some(self.odpoved_ms.map_or(ms, |m| m.max(ms)));
        }
    }
}

impl RiadenieTv {
    /// Tlačidlo ovládača televízora (CEC) pre Domov.
    pub fn tlacidlo_cec(&mut self, kod: u8) {
        self.tlacidlo_cec_v(kod, teraz_ms());
    }

    /// **H497:** tlačidlo CEC s časom stlačenia (monotónne ms – [`crate::ovladanie::teraz_ms`]).
    pub fn tlacidlo_cec_v(&mut self, kod: u8, cas_ms: u64) {
        self.stlacenie(&format!("CEC {kod}"), cas_ms);
    }

    /// Kláves IR alebo klávesnice (`KEY_*`) pre Domov.
    pub fn klaves(&mut self, kod: u16) {
        self.klaves_v(kod, 0, teraz_ms());
    }

    /// **H420:** kláves so stavom modifikátorov pred stlačením (`orchidea_lokalizacia::klavesnica::Modifikatory`)
    /// – riadok [`riadok_klavesu`]; **H497:** s časom stlačenia (monotónne ms).
    pub fn klaves_v(&mut self, kod: u16, modifikatory: u8, cas_ms: u64) {
        self.stlacenie(&riadok_klavesu(kod, modifikatory), cas_ms);
    }

    fn stlacenie(&mut self, riadok: &str, cas_ms: u64) {
        if !matches!(self.faza, FazaTv::Bezi { .. }) {
            self.ovladanie.bez_domova += 1;
        }
        self.posli(&s_casom(riadok, cas_ms));
    }

    /// **H497:** popisovač budíka Domova pre `poll` hlavnej slučky (len kým Domov beží).
    pub fn budik_fd(&self) -> Option<i32> {
        matches!(self.faza, FazaTv::Bezi { .. })
            .then(|| self.ovladanie.budik.as_ref().and_then(budik::Budik::fd))
            .flatten()
    }

    /// **H497:** počty pre riadok `OVLADANIE` od posledného volania: najdlhšie čakanie riadku Domova na správcu
    /// (ms) a klávesy bez bežiaceho Domova.
    pub fn vezmi_ovladanie(&mut self) -> (Option<u64>, u32) {
        (self.ovladanie.odpoved_ms.take(), std::mem::take(&mut self.ovladanie.bez_domova))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H497 (V1):** zobudí odpoveď a žiadosť, nie záznam ani odpoveď na tep (v pokoji nič navyše).
    #[test]
    fn h497_ktory_riadok_budi_spravcu() {
        for r in [
            "VYPNUT",
            RIADOK_VYPNUT_KRABICKU,
            skratky_domova::RIADOK_VYPNUT_KRABICKU_DOMOV,
            "ODPOVED id=7 volba=vypnut",
            "PREHRAVANIE 1",
            "PREHRAVANIE 0",
            "HYBRID sk",
        ] {
            assert!(budi_spravcu(r), "{r}");
        }
        for r in ["TV vstup (S3): kláves → obraz 30 ms", "SETRIC 5", ODPOVED_ZIJEM, "TV FILM_TEPLO cast=usek"]
        {
            assert!(!budi_spravcu(r), "{r}");
        }
    }

    /// **H497 (D2):** Domov nebeží – kláves sa nevykoná neskôr, len sa spočíta.
    #[test]
    fn h497_klavesy_bez_domova() {
        let mut t = RiadenieTv::nove();
        t.klaves(28);
        t.tlacidlo_cec(0);
        assert_eq!(t.vezmi_ovladanie(), (None, 2));
        assert_eq!(t.vezmi_ovladanie(), (None, 0));
        assert_eq!(t.budik_fd(), None);
    }
}
