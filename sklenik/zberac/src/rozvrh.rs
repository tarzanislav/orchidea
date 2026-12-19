//! **H335 – `ROZVRH.TXT` v zberači** (rozvrh práce krabičiek a stratégia obrázkov šetriča –
//! [`sklenik_korene::rozvrh`]): PC ho číta zo súboru **vedľa `HYFA.TXT`** (vedľa priečinka meraní) a pri zmene ho
//! odovzdá serveru zberača (odtlačok, slot mimo zrkadleného stromu – rovnaký postup ako `HYFA.TXT`). Server podľa
//! neho sťahuje obrázky (čas, zdroje, mesačný strop zbierky) a vyberá obrázky pre krabičky (strop, mesačná výmena).
//! Súbor nemusí byť – platí zabudovaný rozvrh. Do denníka len čísla krabičiek, mená zdrojov a počty.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sklenik_korene::rozvrh::{self as kr, Rozvrh};
use sklenik_korene::zber::Sprava;

#[derive(Debug, Default)]
struct Pamat {
    podpis: Option<Option<(String, u64, u128)>>,
    subor: Option<kr::Subor>,
    odmietnute: Option<&'static str>,
    ohlasene: Option<String>,
    nacitane: bool,
    stary_server_do: Option<Instant>,
}

/// `ROZVRH.TXT` v zberači: PC zo súboru vedľa priečinka meraní, server posledný od PC (slot).
#[derive(Debug, Default)]
pub struct RozvrhTxt {
    pamat: Mutex<Pamat>,
}

/// Rozvrh tohto zberača (jeden na proces).
pub static ROZVRH: RozvrhTxt = RozvrhTxt { pamat: Mutex::new(Pamat::nova()) };

impl Pamat {
    const fn nova() -> Pamat {
        Pamat {
            podpis: None,
            subor: None,
            odmietnute: None,
            ohlasene: None,
            nacitane: false,
            stary_server_do: None,
        }
    }
}

impl RozvrhTxt {
    fn zamkni(&self) -> std::sync::MutexGuard<'_, Pamat> {
        self.pamat.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Súbor, ktorý zberač práve používa (PC: zo súboru pri zmene podpisu; server: zo slotu).
    pub fn subor(&self, koren: &Path, server: bool) -> kr::Subor {
        let mut p = self.zamkni();
        if server {
            if !p.nacitane {
                p.nacitane = true;
                p.subor = kr::citaj_slot(&koren.join(crate::domov::ULOZENY));
            }
        } else {
            let podpis = kr::podpis(koren);
            if p.podpis.as_ref() != Some(&podpis) || p.subor.is_none() {
                let (s, e) = kr::zo_suboru(koren);
                p.subor = Some(s);
                p.odmietnute = e;
                p.podpis = Some(podpis);
            }
        }
        p.subor.clone().unwrap_or_default()
    }

    /// Platný rozvrh (chýbajúci súbor = zabudovaný).
    pub fn rozvrh(&self, koren: &Path, server: bool) -> Rozvrh {
        self.subor(koren, server).rozvrh()
    }

    /// Riadok do denníka zberača pri zmene stavu rozvrhu – raz.
    pub fn nove_hlasenie(&self, koren: &Path, server: bool) -> Option<String> {
        let s = self.subor(koren, server);
        let r = s.rozvrh();
        let mut p = self.zamkni();
        let odkial = match (s.text.is_some(), p.odmietnute) {
            (_, Some(e)) => format!("ROZVRH.TXT odmietnutý – {e}; platí zabudovaný rozvrh"),
            (false, None) => "ROZVRH.TXT nie je – platí zabudovaný rozvrh".into(),
            (true, None) if r.chyby.is_empty() => "ROZVRH.TXT platí".into(),
            (true, None) => format!("ROZVRH.TXT platí s chybami – preskočené: {}", r.chyby.join("; ")),
        };
        let t = format!("{odkial} (H335): {}", r.popis());
        if p.ohlasene.as_deref() == Some(t.as_str()) {
            return None;
        }
        p.ohlasene = Some(t.clone());
        Some(t)
    }

    pub fn odtlacok_servera(&self, koren: &Path) -> String {
        self.subor(koren, true).odtlacok()
    }

    /// Server: súbor od PC – pri zmene ho uloží do slotu. Vráti (odtlačok, `Some(popis)` keď sa uložil).
    pub fn prijmi_od_pc(&self, koren: &Path, obsah: &[u8]) -> Result<(String, Option<String>), String> {
        let s = kr::Subor::z_bajtov(obsah).map_err(|e| format!("ROZVRH.TXT odmietnutý – {e}"))?;
        let o = s.odtlacok();
        if self.odtlacok_servera(koren) == o {
            return Ok((o, None));
        }
        kr::uloz_slot(&koren.join(crate::domov::ULOZENY), &s)
            .map_err(|e| format!("ROZVRH.TXT sa nedá uložiť ({})", e.kind()))?;
        let popis = s.popis();
        let mut p = self.zamkni();
        p.subor = Some(s);
        p.nacitane = true;
        Ok((o, Some(popis)))
    }

    /// **PC → server** pri synchronizácii (len pri inom odtlačku). Starý server → chyba raz, ďalší pokus o hodinu.
    pub fn posli_serveru<S: crate::synchronizacia::Server>(
        &self,
        sv: &mut S,
        koren: &Path,
    ) -> Result<Option<String>, String> {
        let teraz = Instant::now();
        if self.zamkni().stary_server_do.is_some_and(|t| teraz < t) {
            return Ok(None);
        }
        let s = self.subor(koren, false);
        let o = s.odtlacok();
        let t = sv.text(&Sprava::nova().s("ziadost", kr::ZIADOST_ODTLACOK))?;
        let Some(na_serveri) = sklenik_korene::domov::odtlacok_z_odpovede(&t) else {
            self.zamkni().stary_server_do = Some(teraz + Duration::from_secs(3600));
            return Err(
                "server zberača ešte nepozná ROZVRH.TXT (staršia verzia) – ďalší pokus o hodinu".into()
            );
        };
        self.zamkni().stary_server_do = None;
        if na_serveri == o {
            return Ok(None);
        }
        let r = sv.text(&Sprava::nova().s("ziadost", kr::ZIADOST_NASTAV).s_obsahom(s.do_bajtov()))?;
        match sklenik_korene::domov::odtlacok_z_odpovede(&r) {
            Some(x) if x == o => Ok(Some(s.popis())),
            _ => Err("server zberača ROZVRH.TXT neprijal".into()),
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// ROZVRH.TXT PC → server → slot servera; bez zmeny nič; chýbajúci súbor = zabudovaný rozvrh a riadok raz;
    /// starý server sa skúsi až o hodinu.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h335_rozvrh_txt_pc_server() {
        let t = std::env::temp_dir().join(format!("h335-rozvrh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let (pc, sv) = (t.join("pc").join("MERANIA"), t.join("sv").join("MERANIA"));
        std::fs::create_dir_all(&pc).unwrap();
        std::fs::create_dir_all(&sv).unwrap();
        let (na_pc, na_serveri) = (RozvrhTxt::default(), RozvrhTxt::default());
        let h = na_pc.nove_hlasenie(&pc, false).unwrap();
        assert!(h.contains("ROZVRH.TXT nie je") && h.contains("na krabičke 80"), "{h}");
        assert_eq!(na_pc.nove_hlasenie(&pc, false), None, "raz");
        std::fs::write(
            pc.parent().unwrap().join("rozvrh.txt"),
            "na_krabicke=60\nzle\nkrabicka=5 uloha=kopia\n",
        )
        .unwrap();
        let h = na_pc.nove_hlasenie(&pc, false).unwrap();
        assert!(
            h.contains("platí s chybami") && h.contains("na krabičke 60") && h.contains("05 kopia"),
            "{h}"
        );
        struct Server<'a>(&'a Path, &'a RozvrhTxt);
        impl crate::synchronizacia::Server for Server<'_> {
            fn bajty(&mut self, _: &Sprava) -> Result<Vec<u8>, String> {
                Err("nie".into())
            }
            fn text(&mut self, s: &Sprava) -> Result<String, String> {
                match s.pole("ziadost") {
                    Some(kr::ZIADOST_ODTLACOK) => {
                        Ok(format!("ok odtlacok={}", self.1.odtlacok_servera(self.0)))
                    }
                    Some(kr::ZIADOST_NASTAV) => {
                        self.1.prijmi_od_pc(self.0, &s.obsah).map(|(o, _)| format!("ok odtlacok={o}"))
                    }
                    _ => Err("neznáma žiadosť".into()),
                }
            }
        }
        assert_eq!(na_serveri.rozvrh(&sv, true), Rozvrh::default(), "server bez slotu – zabudovaný");
        let mut server = Server(&sv, &na_serveri);
        assert!(na_pc.posli_serveru(&mut server, &pc).unwrap().is_some());
        assert!(na_pc.posli_serveru(&mut server, &pc).unwrap().is_none(), "bez zmeny nič");
        assert_eq!(na_serveri.rozvrh(&sv, true).strategia.na_krabicke, 60);
        // po reštarte servera zo slotu
        assert_eq!(RozvrhTxt::default().rozvrh(&sv, true).strategia.na_krabicke, 60);
        assert!(na_serveri.prijmi_od_pc(&sv, b"zle").is_err());
        // starý server
        struct Stary;
        impl crate::synchronizacia::Server for Stary {
            fn bajty(&mut self, _: &Sprava) -> Result<Vec<u8>, String> {
                Err("nie".into())
            }
            fn text(&mut self, _: &Sprava) -> Result<String, String> {
                Ok("chyba neznáma žiadosť".into())
            }
        }
        let iny = RozvrhTxt::default();
        assert!(iny.posli_serveru(&mut Stary, &pc).is_err());
        assert_eq!(iny.posli_serveru(&mut Stary, &pc), Ok(None), "ďalší pokus až o hodinu");
        let _ = std::fs::remove_dir_all(&t);
    }
}
