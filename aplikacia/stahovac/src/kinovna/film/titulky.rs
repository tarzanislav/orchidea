//! **Titulky mimo súboru filmu.** V ponuke sú hneď, zo servera sa stiahnu, až keď ich treba ukázať: keď ich vyberie
//! program k cudziemu zvuku alebo človek.

use crate::kinovna::strazca::{PrenosSoStrazcom, Strazca};
use crate::kinovna::vlakno::{Prehratelne, prenos};
use lyra_prud::s3::textovy_format;
use lyra_s3::klient::Prenos;
use lyra_s3::{Chyba, DorucenieTitulkov};
use orchidea_jadro::Zlomok;
use orchidea_media::stopa::{Kodek, Stopa};
use orchidea_media::titulky::{self, Titulok};
use orchidea_siet::http::{Metoda, Url};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const NAJVIAC_BAJTOV: usize = 4 << 20;
/// Najviac titulkov v ponuke.
const NAJVIAC: usize = 40;
/// Kým server potrebuje pokoj najviac toľkoto, titulky počkajú; film zatiaľ hrá bez nich.
const POCKAJU: Duration = Duration::from_secs(120);

/// Titulky od začiatku filmu (ns): od, do, text so značkami kurzívy.
pub type Udalosti = Vec<(i64, i64, String)>;

pub struct Vonkajsie {
    pub stopa: Stopa,
    adresa: String,
    strazca: Arc<Strazca>,
    ziadane: AtomicBool,
    udalosti: OnceLock<Udalosti>,
}

impl std::fmt::Debug for Vonkajsie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Vonkajsie({:?})", self.stopa.jazyk)
    }
}

impl Vonkajsie {
    /// Začne sťahovať, ak sa ešte nezačalo. Film na to nečaká.
    pub fn stiahni(self: &Arc<Self>) {
        if self.ziadane.swap(true, Ordering::SeqCst) {
            return;
        }
        let t = self.clone();
        let _ = std::thread::Builder::new().name("kinovna-titulky".into()).spawn(move || {
            // bez titulkov film hrá ďalej
            let udalosti = t.nacitaj().unwrap_or_default();
            let _ = t.udalosti.set(udalosti);
        });
    }

    pub fn hotove(&self) -> Option<&Udalosti> {
        self.udalosti.get()
    }

    fn nacitaj(self: &Arc<Self>) -> Option<Udalosti> {
        let url = Url::rozober(&self.adresa).ok()?;
        let mut p = PrenosSoStrazcom { vnutro: prenos(&self.adresa), strazca: self.strazca.clone() };
        let mut o = loop {
            match p.posli(Metoda::Get, &url, &[], None) {
                // keď film medzitým skončil, drží ich už len toto vlákno
                Err(Chyba::Odlozene(o)) if o <= POCKAJU && Arc::strong_count(self) > 1 => {
                    std::thread::sleep(o)
                }
                r => break r.ok().filter(|o| o.uspech())?,
            }
        };
        let t = titulky::rozober(&o.cele(NAJVIAC_BAJTOV).ok()?).ok()?;
        Some(t.udalosti.iter().map(|u| (u.od_ns, u.do_ns, text(u))).filter(|u| !u.2.is_empty()).collect())
    }
}

fn text(t: &Titulok) -> String {
    let usek = |u: &titulky::Usek| match u.format.kurziva && !u.text.trim().is_empty() {
        true => format!("<i>{}</i>", u.text),
        false => u.text.clone(),
    };
    let riadky: Vec<String> = t.riadky.iter().map(|r| r.iter().map(usek).collect()).collect();
    riadky.join("\n").trim().to_string()
}

/// Titulky, ktoré server dá ako súbor. Pri súbore bez zmeny len tie, ktoré v ňom nie sú; HLS ich nemá žiadne.
pub fn z_planu(p: &Prehratelne, hls: bool, strazca: &Arc<Strazca>) -> Vec<Arc<Vonkajsie>> {
    let v = p.titulky.iter().filter(|(t, _)| {
        textovy_format(t.format.as_deref()) && (hls || t.dorucenie == DorucenieTitulkov::Externe)
    });
    v.take(NAJVIAC)
        .filter_map(|(t, adresa)| {
            let mut stopa = Stopa::nova(0, Kodek::TextUtf8, Zlomok::novy(1, 1000).ok()?);
            (stopa.jazyk, stopa.meno) = (t.jazyk.clone(), t.nazov.clone());
            (stopa.vynutena, stopa.pre_nepocujucich) = (t.vynutene, t.sdh);
            Some(Arc::new(Vonkajsie {
                stopa,
                adresa: adresa.clone(),
                strazca: strazca.clone(),
                ziadane: AtomicBool::new(false),
                udalosti: OnceLock::new(),
            }))
        })
        .collect()
}
