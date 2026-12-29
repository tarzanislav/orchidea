// SPDX-License-Identifier: Apache-2.0
//! **Kontrola počítača v programe:** po spustení na pozadí zistí, čo by kazilo prehrávanie, a stránke to povie, len
//! keď je na čo upozorniť. Zatvorené upozornenie sa samo už neukáže. Pravidlá sú v `orchidea_prehravanie::kontrola`.

use crate::prehravac::obj;
use orchidea_media::json::Json;
use orchidea_prehravanie::kontrola::{Kam, Nalez, Zistene, posud};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

/// Prvá kontrola počká, kým sa program načíta.
const PO_SPUSTENI: Duration = Duration::from_secs(3);

/// Zistí stav počítača; `true` = človek si vyžiadal novú kontrolu, vyskúša sa aj karta.
pub type Zisti = Box<dyn Fn(bool) -> Zistene + Send + Sync>;
/// Otvorí Nastavenia Windows alebo stránku výrobcu.
pub type Otvor = Box<dyn Fn(Kam) + Send + Sync>;

#[derive(Default)]
struct Stav {
    /// práve sa zisťuje
    bezi: bool,
    nalezy: Vec<Nalez>,
    /// riadky `označenie stopa` upozornení, ktoré človek zatvoril
    zatvorene: Vec<String>,
}

struct Vnutro {
    stav: Mutex<Stav>,
    zisti: Zisti,
    otvor: Otvor,
    udalost: Box<dyn Fn(String) + Send + Sync>,
    pamat: PathBuf,
}

pub struct Kontrola(Arc<Vnutro>);

fn riadok(n: &Nalez) -> String {
    format!("{} {}", n.id, n.stopa)
}

impl Stav {
    fn upozornit(&self, n: &Nalez) -> bool {
        n.sam && !self.zatvorene.contains(&riadok(n))
    }

    fn json(&self) -> Json {
        let tlacidlo = |k: Option<Kam>| k.map_or(Json::Null, |k| k.tlacidlo().into());
        let nalezy = self.nalezy.iter().map(|n| {
            obj(vec![
                ("id", n.id.into()),
                ("nadpis", n.nadpis.into()),
                ("veta", n.veta.as_str().into()),
                ("upozornit", self.upozornit(n).into()),
                ("tlacidlo", tlacidlo(n.tlacidlo)),
                ("inak", tlacidlo(n.inak)),
            ])
        });
        obj(vec![("bezi", self.bezi.into()), ("nalezy", Json::Pole(nalezy.collect()))])
    }
}

impl Vnutro {
    fn stav(&self) -> MutexGuard<'_, Stav> {
        self.stav.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn skontroluj(&self, znova: bool) {
        let nalezy = posud(&(self.zisti)(znova));
        let j = {
            let mut s = self.stav();
            (s.bezi, s.nalezy) = (false, nalezy);
            // o zdravom počítači sa po spustení nehovorí
            if !znova && !s.nalezy.iter().any(|n| s.upozornit(n)) {
                return;
            }
            s.json()
        };
        self.ohlas(j);
    }

    fn ohlas(&self, j: Json) {
        (self.udalost)(obj(vec![("kontrola", j)]).zapis());
    }
}

impl Kontrola {
    /// `pamat` je súbor so zatvorenými upozorneniami, `udalost` dostane text JSON.
    pub fn spusti(
        zisti: Zisti,
        otvor: Otvor,
        udalost: impl Fn(String) + Send + Sync + 'static,
        pamat: PathBuf,
    ) -> Self {
        Self::po(PO_SPUSTENI, zisti, otvor, Box::new(udalost), pamat)
    }

    fn po(
        cas: Duration,
        zisti: Zisti,
        otvor: Otvor,
        udalost: Box<dyn Fn(String) + Send + Sync>,
        pamat: PathBuf,
    ) -> Self {
        let zatvorene =
            std::fs::read_to_string(&pamat).unwrap_or_default().lines().map(String::from).collect();
        let stav = Mutex::new(Stav { bezi: true, nalezy: Vec::new(), zatvorene });
        let v = Arc::new(Vnutro { stav, zisti, otvor, udalost, pamat });
        let k = v.clone();
        thread::spawn(move || {
            thread::sleep(cas);
            k.skontroluj(false);
        });
        Self(v)
    }

    /// Príkaz stránky; odpoveď je vždy stav kontroly.
    pub fn prikaz(&self, j: &Json) -> Result<Json, String> {
        let text = |k: &str| j.kluc(k).and_then(Json::text);
        let nalez = |s: &Stav| {
            let id = text("id").unwrap_or_default();
            s.nalezy.iter().find(|n| n.id == id).cloned().ok_or("Tento nález už neplatí.".to_string())
        };
        let mut s = self.0.stav();
        match text("urob").as_deref() {
            None => {}
            Some("znova") => {
                if !std::mem::replace(&mut s.bezi, true) {
                    let k = self.0.clone();
                    thread::spawn(move || k.skontroluj(true));
                }
            }
            Some("otvor") => {
                let n = nalez(&s)?;
                let inak = j.kluc("inak").and_then(Json::logicka) == Some(true);
                (self.0.otvor)(
                    if inak { n.inak } else { n.tlacidlo }.ok_or("K tomuto nálezu nič otvoriť netreba.")?,
                );
            }
            Some("zavri") => {
                let r = riadok(&nalez(&s)?);
                if !s.zatvorene.contains(&r) {
                    s.zatvorene.push(r);
                    // keby sa zápis nepodaril, upozornenie sa po ďalšom spustení ukáže znova
                    let _ = std::fs::write(&self.0.pamat, s.zatvorene.join("\n") + "\n");
                }
            }
            Some(iny) => return Err(format!("Neznámy príkaz kontroly: {iny}")),
        }
        Ok(s.json())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;
    use orchidea_media::json::rozober;
    use orchidea_prehravanie::kontrola::Zariadenie;
    use std::sync::mpsc::{Receiver, channel};

    struct Pocitac {
        kontrola: Kontrola,
        udalosti: Receiver<String>,
        otvorene: Receiver<Kam>,
        pamat: PathBuf,
    }

    /// Počítač, ktorého jediná karta má chybu `chyba`; na požiadanie ju človek opraví, ak `opravi`.
    fn pocitac(meno: &str, chyba: Option<u32>, opravi: bool) -> Pocitac {
        let pamat = std::env::temp_dir().join(format!("orchidea-kontrola-{meno}-{}.txt", std::process::id()));
        spusti(pamat, chyba, opravi)
    }

    fn spusti(pamat: PathBuf, chyba: Option<u32>, opravi: bool) -> Pocitac {
        let ((u, udalosti), (o, otvorene)) = (channel(), channel());
        let zisti = move |znova| {
            let chyba = chyba.filter(|_| !(znova && opravi));
            let grafika = vec![Zariadenie { zakladne: false, chyba }];
            Zistene { grafika, vystup_zvuku: true, ..Zistene::default() }
        };
        let kontrola = Kontrola::po(
            Duration::ZERO,
            Box::new(zisti),
            Box::new(move |k| o.send(k).unwrap_or_default()),
            Box::new(move |t| drop(u.send(t))),
            pamat.clone(),
        );
        Pocitac { kontrola, udalosti, otvorene, pamat }
    }

    impl Pocitac {
        fn povedz(&self, t: &str) -> Result<String, String> {
            self.kontrola.prikaz(&rozober(t.as_bytes()).unwrap()).map(|j| j.zapis())
        }

        fn udalost(&self) -> Option<String> {
            self.udalosti.recv_timeout(Duration::from_millis(500)).ok()
        }
    }

    #[test]
    fn zdravy_pocitac_sa_neozve() {
        let p = pocitac("zdravy", None, false);
        assert_eq!(p.udalost(), None);
        assert_eq!(p.povedz("{}").unwrap(), r#"{"bezi":false,"nalezy":[]}"#);
        // človek sa spýtal sám, výsledok dostane vždy
        assert!(p.povedz(r#"{"urob":"znova"}"#).unwrap().starts_with(r#"{"bezi":true"#));
        assert_eq!(p.udalost().unwrap(), r#"{"kontrola":{"bezi":false,"nalezy":[]}}"#);
    }

    #[test]
    fn upozornenie_sa_da_zatvorit_navzdy() {
        let p = pocitac("zatvorene", Some(43), true);
        let u = p.udalost().unwrap();
        assert!(u.contains(r#""id":"grafika-porucha""#) && u.contains(r#""upozornit":true"#), "{u}");
        assert!(u.contains(r#""tlacidlo":"Otvoriť Windows Update","inak":null"#), "{u}");
        let z = p.povedz(r#"{"urob":"zavri","id":"grafika-porucha"}"#).unwrap();
        assert!(z.contains(r#""upozornit":false"#), "{z}");

        // po ďalšom spustení mlčí, v Nastaveniach však nález ostal
        let d = spusti(p.pamat.clone(), Some(43), true);
        assert_eq!(d.udalost(), None);
        assert!(d.povedz("{}").unwrap().contains("grafika-porucha"));
        // iná chyba je iná vec
        let i = spusti(p.pamat.clone(), Some(10), true);
        assert!(i.udalost().unwrap().contains(r#""upozornit":true"#));

        // opravené: nová kontrola nález zruší
        i.povedz(r#"{"urob":"znova"}"#).unwrap();
        assert!(i.udalost().unwrap().contains(r#""nalezy":[]"#));
        assert!(i.povedz(r#"{"urob":"zavri","id":"grafika-porucha"}"#).is_err());
        let _ = std::fs::remove_file(&p.pamat);
    }

    #[test]
    fn otvori_len_to_co_patri_k_nalezu() {
        let p = pocitac("otvor", Some(43), false);
        p.udalost().unwrap();
        p.povedz(r#"{"urob":"otvor","id":"grafika-porucha"}"#).unwrap();
        assert_eq!(p.otvorene.try_recv().unwrap(), Kam::WindowsUpdate);
        for zle in [
            r#"{"urob":"otvor","id":"grafika-porucha","inak":true}"#,
            r#"{"urob":"otvor","id":"ms-settings:privacy"}"#,
            r#"{"urob":"otvor"}"#,
            r#"{"urob":"nainstaluj","id":"grafika-porucha"}"#,
        ] {
            assert!(p.povedz(zle).is_err(), "{zle}");
        }
        assert!(p.otvorene.try_recv().is_err());
    }
}
