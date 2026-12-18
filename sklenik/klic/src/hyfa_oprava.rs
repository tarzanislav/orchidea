//! **H317 – oprava súborového systému dátovej časti Hýfou** (`HYFA oprava_fat …`).
//!
//! - **Kontrola** (raz za deň v chladnom čase, len čítanie): 2. oddiel (dátová časť, FAT32) úplnou kontrolou
//!   `sklenik_korene::oprava_fat::analyzuj` (fatgen103 – reťaze, stratené reťaze, krížové odkazy, slučky, kópie FAT).
//!   **Systémová časť (1. oddiel) sa tu nikdy neopravuje** a vnútorná pamäť (eMMC) sa nečíta.
//! - **Oprava len po potvrdení človekom na obrazovke** ([`ZiadostOpravy`]): pri chybách a `hyfa_oprava=ano` sa
//!   Hýfa opýta (otázka druhu [`DRUH_OTAZKY`] – dialóg na obrazovke robí H318, `otazka.rs`); odpoveď platí len
//!   vtedy, keď ju dal **človek** (brána človeka – kláves ovládača ≤ 3 s pred odpoveďou, nie kláves Hýfy).
//!   Bez potvrdenia do [`LEHOTA_S`] alebo pri `hyfa_oprava` vypnutom = **len správa** (riadok do denníka).
//! - **Oprava** ([`oprav_datovu`]): výlučne otvorený (nepripojený) oddiel pod zámkom zápisu karty, ten istý opatrný
//!   kód ako pri štarte (`oprava_fat::oprav` – ako `fsck.fat -a`, obsah súborov nemení; pri poškodenom strome
//!   priečinkov nezapíše nič), potom fsync a nová kontrola priamo z karty; **obnova chýbajúcich nastavení zo
//!   zálohy** (`hyfa_zaloha::obnov_chybajuce`) a **odporúčanie výmeny karty** (chyby FAT sa na zdravej karte
//!   neobjavia samy).
//! - exFAT: karty ORCHIDEA majú dátovú časť vždy FAT32 (Zapisovač, KLÍČ – `oddiel.rs`); exFAT sa len ohlási.

use sklenik_korene::oprava_fat::{self, Analyza};
use std::fs;
use std::io::Read;

/// Druh otázky pre dialóg na obrazovke (H318 `otazka.rs`).
pub const DRUH_OTAZKY: &str = "oprava_fat";
/// Ako dlho čaká otázka na človeka (s).
pub const LEHOTA_S: f64 = 10.0 * 60.0;

/// Typ súborového systému oddielu podľa zavádzacieho sektora.
pub fn typ_oddielu(s: &[u8; 512]) -> &'static str {
    if &s[3..11] == b"EXFAT   " {
        "exfat"
    } else if s[510..512] == [0x55, 0xAA] && (&s[82..85] == b"FAT" || &s[54..57] == b"FAT") {
        "fat"
    } else {
        "iny"
    }
}

/// Kontrola dátovej časti (len čítanie): `Ok(None)` = bez chýb, `Ok(Some(analýza))` = chyby.
pub fn skontroluj_datovu(disk: &str) -> Result<Option<Analyza>, String> {
    if crate::zaznam::druh_disku(disk).1 == "eMMC" {
        return Err("vnutorna_pamat".into());
    }
    let oddiel = sklenik_korene::oddiel::meno_oddielu(disk, 2);
    let _z = crate::kontrola_karty::ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = fs::File::open(format!("/dev/{oddiel}")).map_err(|e| format!("otvorenie: {e}"))?;
    crate::sys::zabudni_v_pamati(&f);
    let mut s = [0u8; 512];
    f.read_exact(&mut s).map_err(|e| format!("čítanie: {e}"))?;
    match typ_oddielu(&s) {
        "fat" => {}
        "exfat" => return Err("exfat_len_sprava".into()),
        _ => return Err("nie_je_fat".into()),
    }
    let a = oprava_fat::analyzuj(&mut f).map_err(|e| e.to_string())?;
    Ok(a.chyba().then_some(a))
}

/// Oprava dátovej časti – **len po potvrdení človekom** (volá ju KLÍČ po [`Vystup::Oprav`]). Vráti riadok.
pub fn oprav_datovu(disk: &str) -> String {
    let oddiel = sklenik_korene::oddiel::meno_oddielu(disk, 2);
    let vysledok = (|| -> Result<String, String> {
        if crate::zaznam::druh_disku(disk).1 == "eMMC" {
            return Err("vnutorna_pamat".into());
        }
        let _z = crate::kontrola_karty::ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
        let mut d = crate::diagnostika_uloziska::PriamyDisk::vylucne(&format!("/dev/{oddiel}"))
            .map_err(|e| format!("vylucne_otvorenie_{e}"))?;
        let mut o = oprava_fat::oprav(&mut d).map_err(|e| e.to_string())?;
        if o.zapisanych_sektorov > 0 {
            std::io::Write::flush(&mut d).map_err(|e| format!("zapis_{e}"))?;
            o.po = oprava_fat::analyzuj(&mut d).map_err(|e| format!("kontrola_po_{e}"))?;
        }
        Ok(format!(
            "uspesna={} zapisanych_sektorov={} chyby_po={} opis={}",
            if o.uspesna() { "ano" } else { "nie" },
            o.zapisanych_sektorov,
            if o.po.chyba() { "ano" } else { "nie" },
            oprava_fat::popis_opravy(&o).replace(' ', "_")
        ))
    })();
    match vysledok {
        Ok(t) => {
            let obnova = match crate::hyfa_zaloha::obnov_chybajuce(disk) {
                Ok(n) => format!("obnovenych_nastaveni={n}"),
                Err(e) => format!("obnova_nastaveni={}", e.replace(' ', "_")),
            };
            format!(
                "HYFA oprava_fat udalost=opravene oddiel={oddiel} {t} {obnova} odporucanie=vymenit_kartu (H317)"
            )
        }
        Err(e) => format!(
            "HYFA oprava_fat udalost=oprava_zlyhala oddiel={oddiel} chyba={} (H317)",
            e.replace(' ', "_")
        ),
    }
}

/// Riadok o nájdených chybách.
pub fn riadok_chyb(disk: &str, a: &Analyza, potvrdenie: &str) -> String {
    format!(
        "HYFA oprava_fat udalost=chyby_najdene oddiel={} chyby={} smie_opravit={} potvrdenie={potvrdenie} \
         odporucanie=vymenit_kartu (H317)",
        sklenik_korene::oddiel::meno_oddielu(disk, 2),
        oprava_fat::popis_chyb(a).replace(' ', "_"),
        if a.smie_opravit() { "ano" } else { "nie_poistka" }
    )
}

/// Výstup žiadosti o opravu pre KLÍČ.
#[derive(Debug, Clone, PartialEq)]
pub enum Vystup {
    /// zobraziť otázku (id) – dialóg H318
    Opytaj(u64),
    /// zavrieť otázku (id)
    Zavri(u64),
    /// opraviť teraz (človek potvrdil)
    Oprav,
    Riadok(String),
}

/// Žiadosť o opravu čakajúca na človeka.
#[derive(Debug, Clone, Default)]
pub struct ZiadostOpravy {
    caka: Option<(u64, f64)>,
    dalsie_id: u64,
}

impl ZiadostOpravy {
    pub fn nova() -> ZiadostOpravy {
        ZiadostOpravy { caka: None, dalsie_id: 1 }
    }

    #[cfg(test)]
    pub fn caka(&self) -> Option<u64> {
        self.caka.map(|(id, _)| id)
    }

    /// Kontrola našla chyby, ktoré sa smú opraviť; `povolene` = `hyfa_oprava=ano`.
    pub fn chyby(&mut self, teraz_s: f64, povolene: bool) -> Vec<Vystup> {
        if !povolene || self.caka.is_some() {
            return Vec::new();
        }
        let id = self.dalsie_id;
        self.dalsie_id += 1;
        self.caka = Some((id, teraz_s));
        vec![
            Vystup::Riadok(format!(
                "HYFA rozhodnutie co=navrh_opravy_fat preco=chyby_datovej_casti udaje=id:{id} vysledok=caka_na_cloveka"
            )),
            Vystup::Opytaj(id),
        ]
    }

    /// Odpoveď z obrazovky: `volba` = slovo tlačidla, `od_cloveka` = prešla bránou človeka.
    pub fn odpoved(&mut self, id: u64, volba: &str, od_cloveka: bool) -> Vec<Vystup> {
        let Some((cid, _)) = self.caka else { return Vec::new() };
        if cid != id {
            return Vec::new();
        }
        if !od_cloveka {
            // Hýfa ani nik iný než človek nepotvrdí – otázka ostáva
            return vec![Vystup::Riadok(format!(
                "HYFA anomalia nezaradene co=odpoved_bez_cloveka udaje=id:{id},volba:{volba}"
            ))];
        }
        self.caka = None;
        if volba == "opravit" {
            vec![
                Vystup::Riadok(format!(
                    "HYFA rozhodnutie co=opravit_fat preco=potvrdil_clovek udaje=id:{id} vysledok=vykonane"
                )),
                Vystup::Zavri(id),
                Vystup::Oprav,
            ]
        } else {
            vec![
                Vystup::Riadok(format!(
                    "HYFA rozhodnutie co=neopravit_fat preco=clovek_odmietol udaje=id:{id},volba:{volba} vysledok=len_sprava"
                )),
                Vystup::Zavri(id),
            ]
        }
    }

    /// Lehota: bez odpovede do [`LEHOTA_S`] len správa.
    pub fn krok(&mut self, teraz_s: f64) -> Vec<Vystup> {
        match self.caka {
            Some((id, od)) if teraz_s - od >= LEHOTA_S => {
                self.caka = None;
                vec![
                    Vystup::Riadok(format!(
                        "HYFA rozhodnutie co=neopravit_fat preco=bez_odpovede_10_min udaje=id:{id} vysledok=len_sprava"
                    )),
                    Vystup::Zavri(id),
                ]
            }
            _ => Vec::new(),
        }
    }
}

/// **Údržba úložiska Hýfou** v hlavnej slučke KLÍČA: denná záloha nastavení ([`crate::hyfa_zaloha`]) a kontrola
/// dátovej časti v chladnom čase (vo vlákne – hlavná slučka nečaká), žiadosť o opravu s potvrdením človekom.
#[derive(Debug, Default)]
pub struct UdrzbaUloziska {
    plan: crate::hyfa_zaloha::PlanZalohy,
    ziadost: ZiadostOpravy,
    bezi: std::sync::Arc<std::sync::atomic::AtomicBool>,
    chyby: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// výstupy odpovedí z obrazovky (spracuje ďalší krok)
    cakajuce: Vec<Vystup>,
}

impl UdrzbaUloziska {
    pub fn nova() -> UdrzbaUloziska {
        UdrzbaUloziska { ziadost: ZiadostOpravy::nova(), ..UdrzbaUloziska::default() }
    }

    /// Krok: `chladne` = chladný čas, `oprava` = `hyfa_oprava=ano`, `disk` = spúšťací disk; `hlas` – riadok
    /// denníka aj zberaču (z vlákna). Vráti riadky pre denník Hýfy.
    pub fn krok(
        &mut self,
        dt_s: f64,
        teraz_s: f64,
        chladne: bool,
        oprava: bool,
        disk: Option<String>,
        hlas: fn(&str),
    ) -> Vec<String> {
        use std::sync::atomic::Ordering;
        let mut out = Vec::new();
        if self.plan.krok(dt_s, chladne && !self.bezi.load(Ordering::SeqCst))
            && let Some(disk) = disk
        {
            self.bezi.store(true, Ordering::SeqCst);
            let (bezi, chyby) = (self.bezi.clone(), self.chyby.clone());
            let _ = std::thread::Builder::new().name("hyfa-udrzba".into()).spawn(move || {
                hlas(&crate::hyfa_zaloha::zalohuj(&disk));
                match skontroluj_datovu(&disk) {
                    Ok(None) => hlas("HYFA oprava_fat udalost=bez_chyb (H317)"),
                    Ok(Some(a)) => {
                        let smie = a.smie_opravit();
                        hlas(&riadok_chyb(
                            &disk,
                            &a,
                            if oprava && smie { "caka_na_cloveka" } else { "len_sprava" },
                        ));
                        chyby.store(smie, Ordering::SeqCst);
                    }
                    Err(e) => hlas(&format!(
                        "HYFA oprava_fat udalost=nekontrolovane dovod={} (H317)",
                        e.replace(' ', "_")
                    )),
                }
                bezi.store(false, Ordering::SeqCst);
            });
        }
        let mut vystupy = std::mem::take(&mut self.cakajuce);
        vystupy.extend(self.ziadost.krok(teraz_s));
        if self.chyby.swap(false, Ordering::SeqCst) {
            vystupy.extend(self.ziadost.chyby(teraz_s, oprava));
        }
        for v in vystupy {
            match v {
                Vystup::Riadok(r) => out.push(r),
                // dialóg na obrazovke (H318 `otazka.rs`) sa zapojí po zlúčení – dovtedy otázka vyprší = len správa
                Vystup::Opytaj(id) => out.push(format!(
                    "HYFA oprava_fat udalost=otazka id={id} druh={DRUH_OTAZKY} obrazovka=caka_na_dialog_h318 (H317)"
                )),
                Vystup::Zavri(_) => {}
                Vystup::Oprav => {
                    if let Some(d) = crate::aktualizacia::spustaci_disk() {
                        let _ = std::thread::Builder::new().name("hyfa-oprava".into()).spawn(move || {
                            hlas(&oprav_datovu(&d));
                        });
                    }
                }
            }
        }
        out
    }

    /// Odpoveď z obrazovky (po zlúčení H318): `od_cloveka` = prešla bránou človeka.
    #[allow(dead_code)]
    pub fn odpoved(&mut self, id: u64, volba: &str, od_cloveka: bool) {
        let o = self.ziadost.odpoved(id, volba, od_cloveka);
        self.cakajuce.extend(o);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn oprava_len_po_potvrdeni_clovekom() {
        let mut z = ZiadostOpravy::nova();
        assert!(z.chyby(0.0, false).is_empty(), "hyfa_oprava vypnutá = len správa");
        let o = z.chyby(0.0, true);
        assert!(o.contains(&Vystup::Opytaj(1)), "{o:?}");
        assert!(z.chyby(1.0, true).is_empty(), "jedna otázka naraz");
        // odpoveď bez človeka (kláves Hýfy) neplatí
        let o = z.odpoved(1, "opravit", false);
        assert!(!o.contains(&Vystup::Oprav) && z.caka() == Some(1), "{o:?}");
        // iné id neplatí
        assert!(z.odpoved(7, "opravit", true).is_empty());
        let o = z.odpoved(1, "opravit", true);
        assert_eq!(o.last(), Some(&Vystup::Oprav));
        assert!(z.caka().is_none());
        // odmietnutie a lehota
        let _ = z.chyby(100.0, true);
        let o = z.odpoved(2, "spat", true);
        assert!(!o.contains(&Vystup::Oprav) && o.contains(&Vystup::Zavri(2)));
        let _ = z.chyby(200.0, true);
        assert!(z.krok(200.0 + LEHOTA_S - 1.0).is_empty());
        let o = z.krok(200.0 + LEHOTA_S);
        assert!(o.contains(&Vystup::Zavri(3)) && !o.contains(&Vystup::Oprav), "{o:?}");
    }

    #[test]
    fn typ_oddielu_podla_sektora() {
        let mut s = [0u8; 512];
        s[510] = 0x55;
        s[511] = 0xAA;
        s[82..87].copy_from_slice(b"FAT32");
        assert_eq!(typ_oddielu(&s), "fat");
        let mut e = [0u8; 512];
        e[3..11].copy_from_slice(b"EXFAT   ");
        assert_eq!(typ_oddielu(&e), "exfat");
        assert_eq!(typ_oddielu(&[0u8; 512]), "iny");
    }
}
