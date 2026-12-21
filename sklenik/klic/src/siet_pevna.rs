//! **H347 (A, 21. 12. 2026) – pevná linka.** Vlastník 21. 12.: „chyba siete nesmie byť taká, že sa sieťový adaptér
//! prepne do spánku, ani že sa prepne do režimu 10 Mb, ani že sa prepne z gigabitu na nižší režim. Chyba je chybou
//! vtedy, ak nie je pripojenie – výpadok internetu alebo odpojený kábel.“
//!
//! Výskum H346 [F]: `pricina=kabel` 115× v denníkoch všetkých krabičiek (väčšinou vlastné prepnutia rýchlosti
//! a uspávanie čipu siete); 01 pri `speed=10` stál príjem 632 s; úsporný režim EEE (802.3az) spôsobuje výpadky na
//! RTL8211F/dwmac (Amlogic), BCM54213PE (RPi 4/400/5) aj IC Plus IP1001 (X96).
//!
//! Preto (bez `siet_uspora=ano` v SKLENIK.TXT): linka sa dohodne **raz pri pripojení** bežnou autonegociáciou
//! s plnou ponukou čipu (alebo pevným stropom `siet_rychlost=100`) a **EEE sa vypne**. Overí sa pri každom novom
//! spojení (zmena počítadla `carrier_changes`) – už nastavené sa znova nenastavuje (ioctl `ETHTOOL_SSET`/`SEEE` len pri
//! zmene, inak by linku zbytočne znova dohodol).
//!
//! Riadok denníka (zberaču), keď sa niečo zmenilo alebo pri prvom overení rozhrania:
//! ```text
//! SIET_LINKA rozhranie=eth0 strop_mbs=1000 ponuka=zmenena|bez_zmeny|chyba eee=vypnute|uz_vypnute|nepodporuje|chyba (H347)
//! ```

use std::collections::HashMap;

/// Overenie linky na rozhraniach (počet zmien spojenia pri poslednom overení).
#[derive(Debug, Default)]
pub struct PevnaLinka {
    overene: HashMap<String, u64>,
    /// H348: koľkokrát za tento štart sme linku na rozhraní menili (ponuka alebo EEE)
    zasahov: HashMap<String, u32>,
}

/// **H348 (Fable, 21. 12.):** najviac toľko zásahov do linky na rozhranie za štart. Ak ovládač (napr. generický pri
/// neznámom čipe) vypnutie EEE alebo ponuku neudrží, inak by vznikla slučka „zmeň → nové dohodnutie → over → zmeň“.
pub const NAJVIAC_ZASAHOV: u32 = 2;

/// Výsledok nastavenia ponuky alebo EEE: `Ok(true)` zmenené, `Ok(false)` už bolo, `Err(text)` chyba.
pub type Vysledok = Result<bool, String>;

impl PevnaLinka {
    /// Treba linku overiť? Len so spojením a keď sa počet zmien spojenia (`carrier_changes`) od posledného overenia
    /// zmenil (nové spojenie – kábel, router, oprava strážcom siete) alebo rozhranie ešte overené nebolo.
    pub fn treba_overit(&self, meno: &str, spojenie: bool, zmien: Option<u64>) -> bool {
        spojenie
            && zmien.is_some_and(|z| self.overene.get(meno) != Some(&z))
            && self.zasahov.get(meno).copied().unwrap_or(0) < NAJVIAC_ZASAHOV
    }

    /// H348: práve sa vyčerpal strop zásahov na rozhraní (riadok do denníka raz).
    pub fn strop_dosiahnuty(&self, meno: &str) -> bool {
        self.zasahov.get(meno).copied() == Some(NAJVIAC_ZASAHOV)
    }

    /// Zapíše overenie; vráti `true`, keď sa má riadok ohlásiť (prvé overenie rozhrania, zmena alebo chyba).
    pub fn overene(&mut self, meno: &str, zmien: u64, ponuka: &Vysledok, eee: &Vysledok) -> bool {
        let prve = self.overene.insert(meno.to_string(), zmien).is_none();
        if matches!(ponuka, Ok(true)) || matches!(eee, Ok(true)) {
            *self.zasahov.entry(meno.to_string()).or_insert(0) += 1;
        }
        prve || !matches!(ponuka, Ok(false)) || !matches!(eee, Ok(false))
    }
}

/// Slovo pre stav EEE: čip EEE nevie (ovládač vráti „nepodporované“) nie je chyba.
fn slovo_eee(eee: &Vysledok) -> String {
    match eee {
        Ok(true) => "vypnute".into(),
        Ok(false) => "uz_vypnute".into(),
        Err(e) if e.contains("not supported") || e.contains("os error 95") => "nepodporuje".into(),
        Err(e) => format!("chyba:{}", e.replace(' ', "_")),
    }
}

/// Riadok `SIET_LINKA` do denníka.
pub fn riadok(meno: &str, strop_mbs: u32, ponuka: &Vysledok, eee: &Vysledok) -> String {
    let ponuka = match ponuka {
        Ok(true) => "zmenena".to_string(),
        Ok(false) => "bez_zmeny".to_string(),
        Err(e) => format!("chyba:{}", e.replace(' ', "_")),
    };
    format!("SIET_LINKA rozhranie={meno} strop_mbs={strop_mbs} ponuka={ponuka} eee={} (H347)", slovo_eee(eee))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h347_linka_overena_raz_za_spojenie() {
        let mut p = PevnaLinka::default();
        // bez spojenia alebo bez počítadla nič
        assert!(!p.treba_overit("eth0", false, Some(1)));
        assert!(!p.treba_overit("eth0", true, None));
        assert!(p.treba_overit("eth0", true, Some(1)));
        // prvé overenie sa hlási vždy
        assert!(p.overene("eth0", 1, &Ok(false), &Ok(false)));
        assert!(!p.treba_overit("eth0", true, Some(1)), "to isté spojenie sa znova neoveruje");
        // vypnutie EEE linku znova dohodne (+2 zmeny) – overí sa ešte raz, už bez zmeny a bez riadku
        assert!(p.treba_overit("eth0", true, Some(3)));
        assert!(!p.overene("eth0", 3, &Ok(false), &Ok(false)));
        // nové spojenie (kábel) so zmenou alebo chybou – riadok
        assert!(p.overene("eth0", 5, &Ok(true), &Ok(false)));
        assert!(p.overene("eth0", 7, &Ok(false), &Err("Operation not supported (os error 95)".into())));
        // iné rozhranie samostatne
        assert!(p.treba_overit("eth1", true, Some(3)));
    }

    #[test]
    fn h347_riadok_linky() {
        assert_eq!(
            riadok("eth0", 1000, &Ok(false), &Ok(true)),
            "SIET_LINKA rozhranie=eth0 strop_mbs=1000 ponuka=bez_zmeny eee=vypnute (H347)"
        );
        assert_eq!(
            riadok("eth0", 100, &Ok(true), &Err("Operation not supported (os error 95)".into())),
            "SIET_LINKA rozhranie=eth0 strop_mbs=100 ponuka=zmenena eee=nepodporuje (H347)"
        );
        let r = riadok("eth0", 1000, &Err("No such device (os error 19)".into()), &Ok(false));
        assert!(r.contains("ponuka=chyba:No_such_device") && r.contains("eee=uz_vypnute"), "{r}");
    }

    /// H348: ovládač zmenu neudrží – najviac 2 zásahy za štart, potom sa linka nechá tak.
    #[test]
    fn h348_strop_zasahov() {
        let mut p = PevnaLinka::default();
        let zmenene: Vysledok = Ok(true);
        let bez: Vysledok = Ok(false);
        for z in 1..=NAJVIAC_ZASAHOV as u64 {
            assert!(p.treba_overit("eth0", true, Some(z)));
            p.overene("eth0", z, &bez, &zmenene);
        }
        assert!(p.strop_dosiahnuty("eth0"));
        assert!(!p.treba_overit("eth0", true, Some(99)), "po strope už nie");
        // bez zásahu (už vypnuté) sa nepočíta
        let mut q = PevnaLinka::default();
        for z in 1..=5 {
            assert!(q.treba_overit("eth0", true, Some(z)));
            q.overene("eth0", z, &bez, &bez);
        }
        assert!(!q.strop_dosiahnuty("eth0"));
    }
}
