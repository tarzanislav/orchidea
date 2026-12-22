//! **H360 – hlásenia z krabičiek u používateľa (mimo LAN)** v zberači (`sklenik_korene::hlasenia`).
//!
//! - **Server zberača (07, `--server`)**: raz za [`POLL_KAZDYCH`] stiahne nové správy z relé (`GET …/json?poll=1&
//!   since=<posledné id>`, overený TLS) a uloží ich **zašifrované** do `MERANIA/_externe/RRRR-MM/<pseudonym>/
//!   SIFRA_RRRR-MM-DD.txt` – nič nedešifruje (tajný kľúč nemá), najviac 200 správ za deň, smeti bez tvaru hlásenia
//!   zahodí. Synchronizácia ich prenesie na PC ako ostatné súbory.
//! - **PC vlastníka**: raz za [`DESIFROVANIE_KAZDYCH`] dešifruje nové riadky tajným kľúčom z
//!   `<priečinok nad ZBER_MERANI>\KLUCE\hlasenia-tajny.txt` do `HLASENIA_RRRR-MM-DD.txt` vedľa surových (pripisuje,
//!   nemaže); do denníka (okna) len počty.

use sklenik_korene::hlasenia as hl;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Server sťahuje z relé raz za toľko.
pub const POLL_KAZDYCH: Duration = Duration::from_secs(15 * 60);
/// PC dešifruje raz za toľko.
pub const DESIFROVANIE_KAZDYCH: Duration = Duration::from_secs(5 * 60);
/// Najväčšia odpoveď relé (cache 12 h – stovky malých správ).
const NAJVIAC_ODPOVED_B: usize = 4 << 20;

/// Odkiaľ sa sťahuje (relé cez HTTPS, v skúškach pevný text).
pub trait Rele {
    /// Telo odpovede na `GET adresa` (stav 200), inak chyba.
    fn stiahni(&mut self, adresa: &str) -> Result<String, String>;
}

/// Relé cez vlastné HTTPS (autority Mozilla, čas systému).
#[derive(Debug, Default)]
pub struct Https;

impl Rele for Https {
    fn stiahni(&mut self, adresa: &str) -> Result<String, String> {
        let o = crate::stahovanie::overenie();
        let n = orchidea_siet::http::Nastavenie {
            cakanie: Duration::from_secs(15),
            necinnost: Duration::from_secs(30),
            presmerovani: 0,
            overenie: Some(&o),
        };
        let mut odp = orchidea_siet::http::stiahni_s(adresa, &[], &mut crate::stahovanie::preloz, n)
            .map_err(|e| e.to_string())?;
        if odp.hlavicka.stav != 200 {
            return Err(format!("relé odpovedalo {}", odp.hlavicka.stav));
        }
        let b = odp.telo.cele(NAJVIAC_ODPOVED_B).map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&b).into_owned())
    }
}

/// Jedno kolo servera: pre každú tému ([`hl::temy`] – predvolená a `_hlasenia-temy.txt`) stiahne správy od
/// posledného id, uloží ich zašifrované a zapamätá si posledné id. Vráti súčet uložených; chyba témy nezastaví ďalšie.
pub fn kolo_servera(rele: &mut dyn Rele, koren: &Path) -> (hl::Ulozene, Vec<String>) {
    let text_tem = std::fs::read_to_string(koren.join(hl::SUBOR_TEM)).ok();
    let mut spolu = hl::Ulozene::default();
    let mut chyby = Vec::new();
    for (adresa_rele, tema) in hl::temy(text_tem.as_deref()) {
        let od = hl::posledne_id(koren, &tema);
        let telo = match rele.stiahni(&hl::adresa_poll(&adresa_rele, &tema, od.as_deref())) {
            Ok(t) => t,
            Err(e) => {
                chyby.push(e);
                continue;
            }
        };
        let prijate = hl::rozober_poll(&telo, &tema);
        match hl::uloz_na_serveri(koren, &prijate) {
            Ok(u) => {
                spolu.nove += u.nove;
                spolu.duplicitne += u.duplicitne;
                spolu.smeti += u.smeti;
                spolu.nad_limit += u.nad_limit;
                if let Some(p) = prijate.last()
                    && let Err(e) = hl::uloz_posledne_id(koren, &tema, &p.id)
                {
                    chyby.push(format!("posledné id: {e}"));
                }
            }
            Err(e) => chyby.push(format!("uloženie: {e}")),
        }
    }
    (spolu, chyby)
}

/// Spustí vlákno servera (len `--server`): prvé kolo o minútu, potom raz za [`POLL_KAZDYCH`]; do denníka len
/// počty a zmena chyby.
pub fn spusti_server(koren: PathBuf, hlas: std::sync::Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("hlasenia-server".into()).spawn(move || {
        hlas("hlásenia mimo LAN (H360): server sťahuje šifrované správy z relé raz za 15 min (nič nedešifruje)");
        let mut posledna_chyba = String::new();
        std::thread::sleep(Duration::from_secs(60));
        loop {
            let (u, chyby) = kolo_servera(&mut Https, &koren);
            if u.nove + u.smeti + u.nad_limit > 0 {
                hlas(&format!(
                    "hlásenia mimo LAN (H360): uložené zašifrované {} (smeti {}, nad limit dňa {})",
                    u.nove, u.smeti, u.nad_limit
                ));
            }
            let chyba = chyby.join(" · ");
            if chyba != posledna_chyba {
                if !chyba.is_empty() {
                    hlas(&format!("hlásenia mimo LAN (H360): relé – {chyba}"));
                }
                posledna_chyba = chyba;
            }
            std::thread::sleep(POLL_KAZDYCH);
        }
    });
}

/// Jedno kolo PC: kľúč z [`hl::cesta_tajneho`] a dešifrovanie. `Ok(None)` – kľúč nie je (nič sa nerobí).
pub fn kolo_pc(koren: &Path) -> Result<Option<hl::VysledokPc>, String> {
    let Some(cesta) = hl::cesta_tajneho(koren) else { return Ok(None) };
    let Ok(text) = std::fs::read_to_string(&cesta) else { return Ok(None) };
    let tajny = hl::tajny_z_textu(&text).map_err(|e| format!("{}: {e}", cesta.display()))?;
    if hl::verejny_k(&tajny) != hl::VEREJNY_KLUC {
        return Err(format!("{}: kľúč nepatrí k verejnému kľúču hlásení v programe", cesta.display()));
    }
    hl::desifruj_priecinok(koren, &tajny).map(Some).map_err(|e| e.to_string())
}

/// Spustí vlákno PC: raz za [`DESIFROVANIE_KAZDYCH`] dešifruje nové správy; do denníka len počty, chýbajúci kľúč
/// raz (len keď už prišli správy).
pub fn spusti_pc(koren: PathBuf, hlas: std::sync::Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("hlasenia-pc".into()).spawn(move || {
        let mut ohlasene = String::new();
        loop {
            std::thread::sleep(DESIFROVANIE_KAZDYCH);
            let stav = match kolo_pc(&koren) {
                Ok(Some(v)) => {
                    if v.nove + v.smeti > 0 {
                        hlas(&format!(
                            "hlásenia mimo LAN (H360): dešifrované {} (kritických {}), nečitateľné zahodené {} – \
                             _externe\\…\\HLASENIA_*.txt",
                            v.nove, v.kriticke, v.smeti
                        ));
                    }
                    String::new()
                }
                Ok(None) if koren.join(hl::EXTERNE).is_dir() => format!(
                    "hlásenia mimo LAN (H360): prišli šifrované správy, ale kľúč {} chýba",
                    hl::cesta_tajneho(&koren).map_or_else(|| "?".into(), |c| c.display().to_string())
                ),
                Ok(None) => String::new(),
                Err(e) => format!("hlásenia mimo LAN (H360): {e}"),
            };
            if stav != ohlasene {
                if !stav.is_empty() {
                    hlas(&stav);
                }
                ohlasene = stav;
            }
        }
    });
}

#[cfg(test)]
mod skusky {
    use super::*;

    struct Pevne(Vec<String>, Vec<String>);

    impl Rele for Pevne {
        fn stiahni(&mut self, adresa: &str) -> Result<String, String> {
            self.1.push(adresa.to_string());
            if self.0.is_empty() { Err("bez siete".into()) } else { Ok(self.0.remove(0)) }
        }
    }

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-h360-zberac-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// **H360:** kolo servera – poll od posledného id, uloženie zašifrované, ďalšie kolo `since=<id>`; chyba siete
    /// nič nezmení; synchronizácia surové prenesie, dešifrované a stav nie.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h360_server_kolo() {
        let k = docasny("server");
        let s = hl::zasifruj(hl::VEREJNY_KLUC, "0123456789abcdef", b"hlasenie=1\n", &[3; 40]).unwrap();
        let riadok = |id: &str, cas: u64| {
            format!(
                "{{\"id\":\"{id}\",\"time\":{cas},\"event\":\"message\",\"topic\":\"{}\",\"message\":\"{s}\"}}\n",
                hl::TEMA
            )
        };
        let mut r =
            Pevne(vec![format!("{}{}", riadok("m1", 1_797_897_700), riadok("m2", 1_797_897_800))], vec![]);
        let (u, chyby) = kolo_servera(&mut r, &k);
        assert_eq!((u.nove, chyby.len()), (2, 0));
        assert!(r.1[0].ends_with(&format!("/{}/json?poll=1&since=all", hl::TEMA)), "{:?}", r.1);
        assert_eq!(hl::posledne_id(&k, hl::TEMA).as_deref(), Some("m2"));
        // ďalšie kolo od m2; chyba siete – nič sa nemení
        let (u, chyby) = kolo_servera(&mut r, &k);
        assert_eq!((u.nove, chyby.len()), (0, 1));
        assert!(r.1[1].ends_with("since=m2"));
        let rel = hl::cesta_surovych(1_797_897_700, "0123456789abcdef");
        assert!(!crate::synchronizacia::vynechat(&rel), "surové sa synchronizujú");
        let zoznam = crate::synchronizacia::zoznam(&k);
        assert!(zoznam.contains_key(&rel), "{zoznam:?}");
        assert!(!zoznam.keys().any(|c| c.ends_with(hl::POSLEDNA)), "stav servera nie");
        assert!(crate::synchronizacia::vynechat("_externe/2026-12/0123456789abcdef/HLASENIA_2026-12-22.txt"));
        // PC bez kľúča – nič
        assert_eq!(kolo_pc(&k), Ok(None));
        let _ = std::fs::remove_dir_all(&k);
    }
}
