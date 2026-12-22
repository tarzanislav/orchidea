//! **H359 – automatická voľba sieťového popisu hardvéru X96 Max Plus** (kľúč pre kamaráta; variant jeho X96
//! nevieme zistiť).
//!
//! [F] X96 Max Plus existuje s externým gigabitovým čipom siete (PHY – RTL8211F, IP1001, JL2101) alebo s
//! **vnútorným 10/100 PHY** v čipe S905X3. Predvolený popis hardvéru `meson-sm1-x96-air-gbit.dtb` (`x96.conf`,
//! `FDTDIR`) hľadá externý čip na zbernici MDIO (CI mu zmazalo pevnú adresu – jadro skúša všetkých 32). Keď ho
//! nenájde, ovládač stmmac rozhranie nezapne („Cannot attach to PHY“, chyba jadra pri `ip link set up`) – krabička
//! **nemá sieť vôbec**. H355 na to pridal `extlinux/x96-100m.conf` (pevný popis `meson-sm1-x96-air.dtb`) ako ručnú
//! náhradu; H359 ju vyberá sám:
//!
//! 1. 60 s po štarte s popisom gbit **čip siete neodpovedá** ([`Phy::Neodpoveda`]: rozhranie sa nedalo zapnúť a
//!    nemá pripojený čip – `phydev`) → **raz** záloha `x96.conf` → `x96-gbit.conf` (ak ešte nie je), kópia
//!    `x96-100m.conf` → `x96.conf` (atomicky, 1. oddiel kľúča, nikdy eMMC), značka `extlinux/x96-siet.txt`
//!    (`prepnute=100m cas=… dovod=…`) a riadený reštart;
//! 2. ani s popisom 100 Mb/s čip neodpovedá → návrat `x96-gbit.conf` → `x96.conf`, značka `vratene=gbit` a **už
//!    nikdy nič** – najviac [`NAJVIAC_PREPNUTI`] prepnutia za život kľúča, žiadna slučka reštartov;
//! 3. čip odpovedá (aj bez kábla – linka nie je podmienkou) → nič.
//!
//! Nikdy nič, keď to nie je X96, keď beží film (alebo hybrid, zápis aktualizácie), keď beží jadro zo sady H262 na
//! 2. oddiele (U-Boot berie popis hardvéru zo sady – vtedy len riadok do denníka; **H361:** sada dostáva ten istý
//! popis, aký vybral tento modul v `x96.conf` – `jadro_amlogic::dtb_z_nastavenia`) a keď sa značka a bežiaci popis
//! nezhodujú (ručný zásah). Oznam H355 (krabička bez siete) ostáva.
//!
//! [H] Vnútorný PHY je v čipe S905X3 vždy – s popisom 100 Mb/s teda odpovedá takmer vždy, aj keď je krabička
//! zapojená na externý čip (kroky 2 sa potom nedočká). Krok 1 preto chce dve zhodné merania: chybu pri štarte
//! správcu a nový pokus o zapnutie rozhrania pred zápisom ([`over_znova`]).
//!
//! Čisté časti (rozhodovanie, značka, zápis do priečinka) sú skúšané; zapojenie do hlavnej slučky v `linux.rs`.

use std::io::Write;
use std::path::Path;

/// Rozhodnutie najskôr toľko sekúnd po štarte KLÍČA.
pub const PO_S: f64 = 60.0;
/// Nastavenie, z ktorého náš U-Boot štartuje X96 (`sysboot … /extlinux/x96.conf`).
pub const NASTAVENIE: &str = "extlinux/x96.conf";
/// Záloha nastavenia s popisom gbit (H355 – rovnaké meno ako v ručnom návode).
pub const ZALOHA_GBIT: &str = "extlinux/x96-gbit.conf";
/// Náhradné nastavenie s pevným popisom 100 Mb/s (H355).
pub const NAHRADA_100M: &str = "extlinux/x96-100m.conf";
/// Značka prepnutí (riadky `prepnute=100m …`, `vratene=gbit …`).
pub const ZNACKA: &str = "extlinux/x96-siet.txt";
/// Popis hardvéru 100 Mb/s na 1. oddiele (bez neho by U-Boot štítok preskočil – `FDT` je povinný súbor).
pub const DTB_100M: &str = "dtb/amlogic/meson-sm1-x96-air.dtb";
/// Riadok popisu v `x96-100m.conf`.
pub const FDT_100M: &str = "/dtb/amlogic/meson-sm1-x96-air.dtb";
/// Prípona mena modelu v popise 100 Mb/s (CI: `Amediatech X96 Max Plus (Ethernet 100 Mb/s)`).
pub const MODEL_100M: &str = "(Ethernet 100 Mb/s)";
/// Najviac prepnutí za život kľúča (tam a späť).
pub const NAJVIAC_PREPNUTI: usize = 2;
/// Značka riadkov denníka (čierna skrinka ju berie ako dôležitú).
pub const RIADOK: &str = "SIET_POPIS";

/// Popis hardvéru, s ktorým X96 práve beží (podľa `/proc/device-tree/model`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Popis {
    /// `meson-sm1-x96-air-gbit.dtb` (predvolený)
    Gbit,
    /// `meson-sm1-x96-air.dtb` (vnútorný PHY 10/100)
    Sto,
}

impl Popis {
    pub fn text(self) -> &'static str {
        match self {
            Popis::Gbit => "gbit",
            Popis::Sto => "100m",
        }
    }
}

/// Popis podľa modelu; `None` = nie je to X96 (iná doska – nič sa nerobí).
pub fn popis_z_modelu(model: &str) -> Option<Popis> {
    (crate::jadro_amlogic::doska_z_modelu(model) == Some(crate::jadro_amlogic::Doska::X96)).then(|| {
        if model.trim_end_matches('\0').trim().ends_with(MODEL_100M) { Popis::Sto } else { Popis::Gbit }
    })
}

/// Čo vieme o čipe siete (PHY) káblového rozhrania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phy {
    /// čip je pripojený k rozhraniu (`phydev` – meno ovládača a `phy_id`); linka (kábel) nie je podmienkou
    Odpoveda,
    /// rozhranie sa nedalo zapnúť a čip pripojený nie je – na zbernici MDIO sa nenašiel
    Neodpoveda,
    /// iné (žiadne káblové rozhranie, alebo zapnuté bez čipu) – nič sa nerobí
    Nejasne,
}

/// PHY z merania: `rozhranie` = je káblové rozhranie, `cip` = pripojený čip (`phydev`), `zapnutie_zlyhalo` =
/// zapnutie rozhrania vrátilo chybu jadra (R120, `zapni_siet`).
pub fn phy(rozhranie: bool, cip: Option<&str>, zapnutie_zlyhalo: bool) -> Phy {
    match (rozhranie, cip, zapnutie_zlyhalo) {
        (true, Some(_), _) => Phy::Odpoveda,
        (true, None, true) => Phy::Neodpoveda,
        _ => Phy::Nejasne,
    }
}

/// Stav značky [`ZNACKA`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Znacka {
    /// nič sa ešte neprepínalo
    Ziadna,
    /// raz prepnuté na 100 Mb/s
    Prepnute,
    /// vrátené (alebo neznámy obsah, alebo strop prepnutí) – už nikdy nič
    Konecna,
}

/// Značka z textu súboru (`None` = súbor nie je). Neznámy riadok = [`Znacka::Konecna`] (zatvorené pri neistote).
pub fn znacka_z_textu(t: Option<&str>) -> Znacka {
    let riadky: Vec<&str> =
        t.unwrap_or("").lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')).collect();
    // každý riadok = jedno prepnutie; po [`NAJVIAC_PREPNUTI`] (alebo pri návrate či neznámom riadku) už nič
    if riadky.is_empty() {
        Znacka::Ziadna
    } else if riadky.len() < NAJVIAC_PREPNUTI && riadky.iter().all(|r| r.starts_with("prepnute=100m")) {
        Znacka::Prepnute
    } else {
        Znacka::Konecna
    }
}

/// Čo urobiť s nastavením na kľúči.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ciel {
    /// 1. prepnutie: `x96-100m.conf` → `x96.conf`
    Prepni100m,
    /// 2. prepnutie: `x96-gbit.conf` → `x96.conf`, už nikdy nič
    VratGbit,
}

/// Rozhodnutie podľa bežiaceho popisu a značky (čip siete už overene neodpovedá). `Err` = nič, dôvod do denníka.
pub fn rozhodni_so_znackou(popis: Popis, znacka: Znacka) -> Result<Ciel, &'static str> {
    match (znacka, popis) {
        (Znacka::Ziadna, Popis::Gbit) => Ok(Ciel::Prepni100m),
        (Znacka::Prepnute, Popis::Sto) => Ok(Ciel::VratGbit),
        (Znacka::Konecna, _) => Err("popis už bol vrátený (alebo neznáma značka) – nič sa neprepína"),
        (Znacka::Ziadna, Popis::Sto) => Err("popis 100 Mb/s nastavil človek ručne – nič sa neprepína"),
        (Znacka::Prepnute, Popis::Gbit) => {
            Err("značka hovorí 100 Mb/s, beží gbit (iný štart alebo ručný zásah) – nič sa neprepína")
        }
    }
}

/// Čo krabička práve vidí (každé kolo hlavnej slučky).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pozorovanie {
    /// sekundy od štartu KLÍČA
    pub teraz_s: f64,
    /// `None` = nie je X96
    pub popis: Option<Popis>,
    pub phy: Phy,
    /// beží film, hybrid alebo zápis aktualizácie – nič sa nemení, čaká sa
    pub film: bool,
    /// beží jadro zo sady H262 na 2. oddiele (`sklenik.jadro=a|b`) – popis hardvéru je zo sady
    pub sada_h262: bool,
}

/// Krok automatu.
#[derive(Debug, Clone, PartialEq)]
pub enum Krok {
    /// ešte nie (pred 60 s alebo beží film)
    Caka,
    /// tento štart sa už nič nerobí; `Some` = riadok do denníka
    Koniec(Option<String>),
    /// čip siete neodpovedá – overiť znova a prečítať značku na kľúči (vlákno)
    Over(Popis),
}

/// Automat jedného štartu: rozhodne raz, potom už len [`Krok::Koniec`]`(None)`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Automat {
    hotovo: bool,
}

impl Automat {
    pub fn krok(&mut self, p: Pozorovanie) -> Krok {
        if self.hotovo {
            return Krok::Koniec(None);
        }
        let Some(popis) = p.popis else {
            self.hotovo = true;
            return Krok::Koniec(None);
        };
        if p.teraz_s < PO_S {
            return Krok::Caka;
        }
        if p.phy == Phy::Odpoveda {
            self.hotovo = true;
            return Krok::Koniec(Some(format!(
                "{RIADOK} popis={} cip_odpoveda=ano – nič sa nemení (H359)",
                popis.text()
            )));
        }
        if p.phy == Phy::Nejasne {
            self.hotovo = true;
            return Krok::Koniec(Some(format!(
                "{RIADOK} popis={} cip_odpoveda=nejasne – nič sa nemení (H359)",
                popis.text()
            )));
        }
        if p.sada_h262 {
            self.hotovo = true;
            return Krok::Koniec(Some(format!(
                "{RIADOK} popis={} cip_odpoveda=nie – beží jadro zo sady H262 (popis zo sady), nič sa nemení (H359)",
                popis.text()
            )));
        }
        if p.film {
            return Krok::Caka;
        }
        self.hotovo = true;
        Krok::Over(popis)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Zápis na 1. oddiel (priečinok `koren` – pripojený oddiel kľúča; v skúškach dočasný priečinok)
// ---------------------------------------------------------------------------------------------------------------

/// Riadok `FDT`/`FDTDIR` nastavenia: `Some(Popis)` podľa neho (`None` = ani jeden, nie je to platné nastavenie X96).
pub fn popis_nastavenia(t: &str) -> Option<Popis> {
    let mut fdt = None;
    let mut fdtdir = false;
    let mut linux = false;
    let mut append = false;
    for r in t.lines().map(str::trim).filter(|r| !r.starts_with('#')) {
        let (k, v) = r.split_once(char::is_whitespace).map_or((r, ""), |(k, v)| (k, v.trim()));
        match k.to_ascii_uppercase().as_str() {
            "FDT" | "DEVICETREE" => fdt = Some(v.to_string()),
            "FDTDIR" | "DEVICETREEDIR" => fdtdir = true,
            "LINUX" | "KERNEL" => linux = !v.is_empty(),
            "APPEND" => append = !v.is_empty(),
            _ => {}
        }
    }
    if !linux || !append {
        return None;
    }
    match (fdt.as_deref(), fdtdir) {
        (Some(FDT_100M), false) => Some(Popis::Sto),
        (None, true) => Some(Popis::Gbit),
        _ => None,
    }
}

/// **Atomický zápis** `koren/cesta`: dočasný súbor vedľa (`.<meno>.novy`), `fsync`, premenovanie, `fsync`
/// priečinka. Pri chybe sa dočasný súbor zmaže, pôvodný ostane.
pub fn zapis_atomicky(koren: &Path, cesta: &str, udaje: &[u8]) -> std::io::Result<()> {
    let ciel = koren.join(cesta);
    let priecinok = ciel.parent().unwrap_or(koren).to_path_buf();
    let meno = ciel.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
    let docasny = priecinok.join(format!(".{meno}.novy"));
    let r = (|| {
        let mut f = std::fs::File::create(&docasny)?;
        f.write_all(udaje)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&docasny, &ciel)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&docasny);
    } else if let Ok(d) = std::fs::File::open(&priecinok) {
        // FAT/vfat fsync priečinka vie; keď nie, zápis súboru aj tak platí
        let _ = d.sync_all();
    }
    r
}

fn citaj(koren: &Path, cesta: &str) -> Option<String> {
    std::fs::read_to_string(koren.join(cesta)).ok()
}

/// Značka na kľúči (`koren` = 1. oddiel).
pub fn znacka_na_kluci(koren: &Path) -> Znacka {
    znacka_z_textu(citaj(koren, ZNACKA).as_deref())
}

/// Vykoná `ciel` na 1. oddiele `koren` (znova overí značku a súbory – nič sa nezmení, keď niečo nesedí). `cas` a
/// `dovod` idú do značky (jedno slovo bez medzier je najlepšie). Vráti riadok do denníka; `Err` = nič sa nezmenilo,
/// okrem prípadu, keď sa nedá vrátiť gbit – vtedy sa zapíše konečná značka (`vratene=nie`) a vráti sa `Err`.
pub fn vykonaj_na_kluci(koren: &Path, ciel: Ciel, cas: &str, dovod: &str) -> Result<String, String> {
    let znacka_text = citaj(koren, ZNACKA).unwrap_or_default();
    let znacka = znacka_z_textu(Some(&znacka_text));
    let teraz = citaj(koren, NASTAVENIE).ok_or("x96.conf na kľúči nie je")?;
    let pridaj = |riadok: &str| -> Result<(), String> {
        let mut t = znacka_text.clone();
        if !t.is_empty() && !t.ends_with('\n') {
            t.push_str("\r\n");
        }
        t.push_str(riadok);
        t.push_str("\r\n");
        zapis_atomicky(koren, ZNACKA, t.as_bytes()).map_err(|e| format!("značka {ZNACKA}: {e}"))
    };
    match ciel {
        Ciel::Prepni100m => {
            if znacka != Znacka::Ziadna {
                return Err(format!("značka {ZNACKA} už je – nič sa neprepína"));
            }
            if popis_nastavenia(&teraz) != Some(Popis::Gbit) {
                return Err("x96.conf nie je nastavenie gbit (FDTDIR) – nič sa neprepína".into());
            }
            let nahrada = citaj(koren, NAHRADA_100M).ok_or("x96-100m.conf na kľúči nie je")?;
            if popis_nastavenia(&nahrada) != Some(Popis::Sto) {
                return Err("x96-100m.conf nemá pevný popis 100 Mb/s – nič sa neprepína".into());
            }
            let dtb = std::fs::read(koren.join(DTB_100M)).map_err(|e| format!("{DTB_100M}: {e}"))?;
            // hlavička FDT (0xd00dfeed) a rozumná veľkosť – inak by U-Boot štítok preskočil
            if dtb.len() < 1024 || dtb[..4] != [0xd0, 0x0d, 0xfe, 0xed] {
                return Err(format!("{DTB_100M} nie je popis hardvéru – nič sa neprepína"));
            }
            if citaj(koren, ZALOHA_GBIT).is_none() {
                zapis_atomicky(koren, ZALOHA_GBIT, teraz.as_bytes())
                    .map_err(|e| format!("záloha {ZALOHA_GBIT}: {e}"))?;
            }
            zapis_atomicky(koren, NASTAVENIE, nahrada.as_bytes())
                .map_err(|e| format!("{NASTAVENIE}: {e}"))?;
            if citaj(koren, NASTAVENIE).as_deref() != Some(nahrada.as_str()) {
                return Err("x96.conf sa po zápise nezhoduje s x96-100m.conf".into());
            }
            pridaj(&format!("prepnute=100m cas={cas} dovod={dovod}"))?;
            Ok(format!(
                "{RIADOK} prepnute=100m – x96.conf zálohované do x96-gbit.conf, x96-100m.conf → x96.conf, značka \
                 x96-siet.txt; riadený reštart (dovod={dovod}) (H359)"
            ))
        }
        Ciel::VratGbit => {
            if znacka != Znacka::Prepnute {
                return Err(format!("značka {ZNACKA} nie je „prepnute=100m“ – nič sa neprepína"));
            }
            let zaloha = citaj(koren, ZALOHA_GBIT).filter(|z| popis_nastavenia(z) == Some(Popis::Gbit));
            let Some(zaloha) = zaloha else {
                // bez platnej zálohy sa vrátiť nedá – konečná značka, aby sa už nič neskúšalo
                pridaj(&format!("vratene=nie cas={cas} dovod=chyba_zalohy_gbit"))?;
                return Err("x96-gbit.conf chýba alebo nie je nastavenie gbit – popis ostáva, už nič".into());
            };
            zapis_atomicky(koren, NASTAVENIE, zaloha.as_bytes()).map_err(|e| format!("{NASTAVENIE}: {e}"))?;
            if citaj(koren, NASTAVENIE).as_deref() != Some(zaloha.as_str()) {
                return Err("x96.conf sa po zápise nezhoduje s x96-gbit.conf".into());
            }
            pridaj(&format!("vratene=gbit cas={cas} dovod={dovod}"))?;
            Ok(format!(
                "{RIADOK} vratene=gbit – ani s popisom 100 Mb/s čip siete neodpovedá, x96-gbit.conf → x96.conf; \
                 už sa nič neprepína; riadený reštart (dovod={dovod}) (H359)"
            ))
        }
    }
}

/// Dôvod do značky: jedno slovo (medzery → `_`), len ASCII bez riadiacich znakov.
pub fn slovo(t: &str) -> String {
    t.chars().map(|c| if c.is_ascii_graphic() { c } else { '_' }).collect()
}

// ---------------------------------------------------------------------------------------------------------------
// Zapojenie (Linux, 64-bit – X96)
// ---------------------------------------------------------------------------------------------------------------

/// Nový pokus o zapnutie rozhrania `meno` tesne pred zápisom: `Ok(chyba)` = čip stále neodpovedá (text chyby
/// jadra), `Err(dôvod)` = teraz odpovedá alebo je to nejasné – nič sa nemení.
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub fn over_znova(meno: &str) -> Result<String, String> {
    match crate::sys::zapni_rozhranie(meno) {
        Err(e) => Ok(slovo(&e.to_string())),
        Ok(_) if Path::new("/sys/class/net").join(meno).join("phydev").exists() => {
            Err("čip siete pri novom pokuse odpovedal".into())
        }
        Ok(_) => Err("rozhranie zapnuté bez čipu siete – nejasné".into()),
    }
}

/// Vlákno: nový pokus, značka a zápis na 1. oddiele spúšťacieho kľúča, riadený reštart. Riadky do denníka (`hlas` –
/// aj čierna skrinka H357).
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub fn spusti(popis: Popis, rozhranie: String, cip: Option<String>) {
    use crate::linux::hlas;
    let _ = std::thread::Builder::new().name("siet-popis-x96".into()).spawn(move || {
        let chyba = match over_znova(&rozhranie) {
            Ok(c) => c,
            Err(d) => {
                hlas(&format!("{RIADOK} popis={} – {d}; nič sa nemení (H359)", popis.text()));
                return;
            }
        };
        let dovod = format!(
            "phy_neodpoveda,popis:{},rozhranie:{},chyba:{chyba},cip:{}",
            popis.text(),
            slovo(&rozhranie),
            slovo(cip.as_deref().unwrap_or("-"))
        );
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (d, c) = crate::cierna_skrinka::datum_a_cas(s);
        // hodiny bez siete (SNTP) môžu byť zlé – pribudne aj čas od štartu jadra
        let uptime = std::fs::read_to_string("/proc/uptime").unwrap_or_default();
        let uptime = uptime.split_whitespace().next().and_then(|u| u.parse::<f64>().ok()).unwrap_or(0.0);
        let cas = slovo(&format!("{d}T{c}_uptime={uptime:.0}s"));
        let r = crate::aktualizacia::na_prvom_oddiele(|koren| {
            let ciel = rozhodni_so_znackou(popis, znacka_na_kluci(koren)).map_err(String::from)?;
            vykonaj_na_kluci(koren, ciel, &cas, &dovod)
        });
        match r {
            Ok(riadok) => {
                hlas(&riadok);
                crate::aktualizacia::riadeny_restart("H359 – sieťový popis hardvéru X96 prepnutý");
            }
            Err(e) => hlas(&format!("{RIADOK} popis={} cip_odpoveda=nie – {e} (H359)", popis.text())),
        }
    });
}

#[cfg(test)]
mod skusky {
    use super::*;

    const X96: &str = "Amediatech X96 Max Plus\0";
    const X96_100M: &str = "Amediatech X96 Max Plus (Ethernet 100 Mb/s)\0";
    const GBIT: &str = include_str!("../../boot/extlinux/x96.conf");
    const STO: &str = include_str!("../../boot/extlinux/x96-100m.conf");

    fn p(teraz_s: f64, popis: Option<Popis>, phy: Phy) -> Pozorovanie {
        Pozorovanie { teraz_s, popis, phy, film: false, sada_h262: false }
    }

    /// Dočasný 1. oddiel: extlinux/x96.conf (gbit), x96-100m.conf, popis 100 Mb/s.
    fn kluc(meno: &str) -> std::path::PathBuf {
        let k = std::env::temp_dir().join(format!("orchidea-h359-{}-{meno}", std::process::id()));
        let _ = std::fs::remove_dir_all(&k);
        std::fs::create_dir_all(k.join("extlinux")).unwrap();
        std::fs::create_dir_all(k.join("dtb/amlogic")).unwrap();
        std::fs::write(k.join(NASTAVENIE), GBIT).unwrap();
        std::fs::write(k.join(NAHRADA_100M), STO).unwrap();
        let mut dtb = vec![0xd0, 0x0d, 0xfe, 0xed];
        dtb.resize(4096, 0);
        std::fs::write(k.join(DTB_100M), dtb).unwrap();
        k
    }

    /// Popis podľa modelu: X96 gbit a 100 Mb/s (mená z CI), iné dosky nič.
    #[test]
    fn h359_iny_model_nic() {
        assert_eq!(popis_z_modelu(X96), Some(Popis::Gbit));
        assert_eq!(popis_z_modelu(X96_100M), Some(Popis::Sto));
        for m in
            ["Hardkernel ODROID-C4\0", "Raspberry Pi 4 Model B Rev 1.5\0", "", "Shenzhen Amediatech X96 Air"]
        {
            assert_eq!(popis_z_modelu(m), None, "{m}");
            let mut a = Automat::default();
            assert_eq!(a.krok(p(120.0, popis_z_modelu(m), Phy::Neodpoveda)), Krok::Koniec(None), "{m}: nič");
            assert_eq!(a.krok(p(200.0, popis_z_modelu(m), Phy::Neodpoveda)), Krok::Koniec(None));
        }
    }

    /// Rozhodovací automat: čip áno (aj bez kábla) / nie / nejasné; 60 s, film, sada H262; rozhodne raz za štart.
    #[test]
    fn h359_rozhodovaci_automat() {
        // PHY z merania: kábel nezapojený, ale čip pripojený = odpovedá
        assert_eq!(phy(true, Some("RTL8211F Gigabit Ethernet (0x001cc916)"), false), Phy::Odpoveda);
        assert_eq!(phy(true, Some("Meson G12A PHY (0x01803301)"), true), Phy::Odpoveda);
        assert_eq!(phy(true, None, true), Phy::Neodpoveda, "zapnutie zlyhalo, žiadny čip");
        assert_eq!(phy(true, None, false), Phy::Nejasne, "uspané rozhranie (R191) – nie je chyba čipu");
        assert_eq!(phy(false, None, true), Phy::Nejasne, "žiadne káblové rozhranie");
        // čip neodpovedá: pred 60 s čaká, potom raz Over
        let mut a = Automat::default();
        let g = Some(Popis::Gbit);
        assert_eq!(a.krok(p(0.0, g, Phy::Neodpoveda)), Krok::Caka);
        assert_eq!(a.krok(p(59.9, g, Phy::Neodpoveda)), Krok::Caka);
        assert_eq!(a.krok(p(60.0, g, Phy::Neodpoveda)), Krok::Over(Popis::Gbit));
        assert_eq!(a.krok(p(61.0, g, Phy::Neodpoveda)), Krok::Koniec(None), "raz za štart");
        // čip odpovedá (aj bez kábla) – nič, riadok raz
        let mut a = Automat::default();
        assert!(
            matches!(a.krok(p(60.0, g, Phy::Odpoveda)), Krok::Koniec(Some(r)) if r.contains("cip_odpoveda=ano"))
        );
        assert_eq!(a.krok(p(90.0, g, Phy::Neodpoveda)), Krok::Koniec(None), "neskoršia strata nič nemení");
        // nejasné – nič
        let mut a = Automat::default();
        assert!(matches!(a.krok(p(60.0, g, Phy::Nejasne)), Krok::Koniec(Some(_))));
        // film: čaká, po filme Over
        let mut a = Automat::default();
        let f = Pozorovanie { film: true, ..p(70.0, g, Phy::Neodpoveda) };
        assert_eq!(a.krok(f), Krok::Caka);
        assert_eq!(a.krok(f), Krok::Caka);
        assert_eq!(a.krok(p(400.0, g, Phy::Neodpoveda)), Krok::Over(Popis::Gbit));
        // sada H262 – len riadok
        let mut a = Automat::default();
        let s = Pozorovanie { sada_h262: true, ..p(60.0, g, Phy::Neodpoveda) };
        assert!(matches!(a.krok(s), Krok::Koniec(Some(r)) if r.contains("H262")));
        assert_eq!(a.krok(p(70.0, g, Phy::Neodpoveda)), Krok::Koniec(None));
        // s popisom 100 Mb/s rovnako
        let mut a = Automat::default();
        assert_eq!(a.krok(p(60.0, Some(Popis::Sto), Phy::Neodpoveda)), Krok::Over(Popis::Sto));
    }

    /// Značka a rozhodnutie: neznámy obsah = koniec; nezhoda značky a bežiaceho popisu = nič.
    #[test]
    fn h359_znacka_a_rozhodnutie() {
        assert_eq!(znacka_z_textu(None), Znacka::Ziadna);
        assert_eq!(znacka_z_textu(Some(" \r\n")), Znacka::Ziadna);
        assert_eq!(znacka_z_textu(Some("prepnute=100m cas=x dovod=y\r\n")), Znacka::Prepnute);
        assert_eq!(znacka_z_textu(Some("prepnute=100m a\r\nvratene=gbit b\r\n")), Znacka::Konecna);
        assert_eq!(znacka_z_textu(Some("prepnute=100m a\r\nprepnute=100m b\r\n")), Znacka::Konecna);
        assert_eq!(znacka_z_textu(Some("vratene=nie\r\n")), Znacka::Konecna);
        assert_eq!(znacka_z_textu(Some("nieco ine\r\n")), Znacka::Konecna, "zatvorené pri neistote");
        assert_eq!(rozhodni_so_znackou(Popis::Gbit, Znacka::Ziadna), Ok(Ciel::Prepni100m));
        assert_eq!(rozhodni_so_znackou(Popis::Sto, Znacka::Prepnute), Ok(Ciel::VratGbit));
        assert!(rozhodni_so_znackou(Popis::Sto, Znacka::Ziadna).is_err(), "ručne 100m");
        assert!(rozhodni_so_znackou(Popis::Gbit, Znacka::Prepnute).is_err(), "nezhoda – žiadna slučka");
        assert!(rozhodni_so_znackou(Popis::Gbit, Znacka::Konecna).is_err());
        assert!(rozhodni_so_znackou(Popis::Sto, Znacka::Konecna).is_err());
        // nastavenia v repozitári
        assert_eq!(popis_nastavenia(GBIT), Some(Popis::Gbit));
        assert_eq!(popis_nastavenia(STO), Some(Popis::Sto));
        assert_eq!(popis_nastavenia("LABEL x\n  FDTDIR /dtb\n"), None, "bez jadra");
        assert_eq!(popis_nastavenia(&STO.replace("FDT /dtb", "FDT /iny")), None);
        assert_eq!(slovo("No such device (os error 19)"), "No_such_device_(os_error_19)");
    }

    /// 1. a 2. prepnutie na dočasnom kľúči, potom už nikdy nič – najviac 2 prepnutia, žiadna slučka reštartov.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    fn h359_prve_a_druhe_prepnutie_bez_slucky() {
        let k = kluc("zivot");
        let mut prepnuti = 0;
        // život kľúča: každý štart čip neodpovedá; bežiaci popis = podľa x96.conf
        for start in 0..6 {
            let popis = popis_nastavenia(&std::fs::read_to_string(k.join(NASTAVENIE)).unwrap()).unwrap();
            let mut a = Automat::default();
            let Krok::Over(pp) = a.krok(p(61.0, Some(popis), Phy::Neodpoveda)) else {
                panic!("štart {start}")
            };
            if let Ok(c) = rozhodni_so_znackou(pp, znacka_na_kluci(&k)) {
                let r = vykonaj_na_kluci(&k, c, &format!("t{start}"), "skuska").expect("prepnutie");
                assert!(r.starts_with(RIADOK), "{r}");
                prepnuti += 1;
            }
        }
        assert_eq!(prepnuti, NAJVIAC_PREPNUTI);
        let znacka = std::fs::read_to_string(k.join(ZNACKA)).unwrap();
        assert_eq!(znacka, "prepnute=100m cas=t0 dovod=skuska\r\nvratene=gbit cas=t1 dovod=skuska\r\n");
        assert_eq!(std::fs::read_to_string(k.join(NASTAVENIE)).unwrap(), GBIT, "späť pôvodné gbit");
        assert_eq!(std::fs::read_to_string(k.join(ZALOHA_GBIT)).unwrap(), GBIT, "záloha ostáva");
        assert_eq!(std::fs::read_to_string(k.join(NAHRADA_100M)).unwrap(), STO, "náhrada ostáva");
        let zvysok: Vec<String> = std::fs::read_dir(k.join("extlinux"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|m| m.starts_with('.'))
            .collect();
        assert!(zvysok.is_empty(), "žiadne dočasné súbory: {zvysok:?}");
        let _ = std::fs::remove_dir_all(&k);
    }

    /// 1. prepnutie, potom čip s popisom 100 Mb/s odpovedá – ostáva 100 Mb/s; poistky pred zápisom.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    fn h359_poistky_pred_zapisom() {
        let k = kluc("poistky");
        // bez popisu 100 Mb/s na kľúči sa nič nemení (U-Boot by štítok s FDT preskočil)
        std::fs::remove_file(k.join(DTB_100M)).unwrap();
        assert!(vykonaj_na_kluci(&k, Ciel::Prepni100m, "t", "d").is_err());
        assert_eq!(std::fs::read_to_string(k.join(NASTAVENIE)).unwrap(), GBIT);
        assert!(!k.join(ZNACKA).exists() && !k.join(ZALOHA_GBIT).exists());
        std::fs::write(k.join(DTB_100M), b"nie je popis").unwrap();
        assert!(vykonaj_na_kluci(&k, Ciel::Prepni100m, "t", "d").is_err());
        let mut dtb = vec![0xd0, 0x0d, 0xfe, 0xed];
        dtb.resize(2048, 0);
        std::fs::write(k.join(DTB_100M), dtb).unwrap();
        // existujúca záloha sa neprepíše
        std::fs::write(k.join(ZALOHA_GBIT), GBIT.replace("SKLENIK (X96 Max Plus)", "STARA")).unwrap();
        assert!(vykonaj_na_kluci(&k, Ciel::Prepni100m, "t", "d").is_ok());
        assert!(std::fs::read_to_string(k.join(ZALOHA_GBIT)).unwrap().contains("STARA"));
        assert_eq!(std::fs::read_to_string(k.join(NASTAVENIE)).unwrap(), STO);
        // druhé „prvé“ prepnutie nič
        assert!(vykonaj_na_kluci(&k, Ciel::Prepni100m, "t", "d").is_err());
        // s popisom 100 Mb/s čip odpovedá → automat nič
        let mut a = Automat::default();
        assert!(matches!(a.krok(p(60.0, Some(Popis::Sto), Phy::Odpoveda)), Krok::Koniec(Some(_))));
        // návrat bez platnej zálohy: konečná značka, nastavenie ostáva
        std::fs::write(k.join(ZALOHA_GBIT), "pokazene").unwrap();
        assert!(vykonaj_na_kluci(&k, Ciel::VratGbit, "t2", "d").is_err());
        assert_eq!(znacka_na_kluci(&k), Znacka::Konecna);
        assert_eq!(std::fs::read_to_string(k.join(NASTAVENIE)).unwrap(), STO);
        assert!(vykonaj_na_kluci(&k, Ciel::VratGbit, "t3", "d").is_err(), "už nikdy nič");
        let _ = std::fs::remove_dir_all(&k);
    }

    /// Atomický zápis: nový obsah, žiadny dočasný súbor; pri chybe ostane pôvodný.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    fn h359_atomicky_zapis() {
        let k = kluc("atomicky");
        zapis_atomicky(&k, NASTAVENIE, b"novy").unwrap();
        assert_eq!(std::fs::read(k.join(NASTAVENIE)).unwrap(), b"novy");
        assert!(!k.join("extlinux/.x96.conf.novy").exists());
        // priečinok neexistuje – chyba, nič nevznikne
        assert!(zapis_atomicky(&k, "nie/je/x.conf", b"x").is_err());
        assert!(!k.join("nie").exists());
        // cieľ je priečinok – premenovanie zlyhá, dočasný súbor sa zmaže
        std::fs::create_dir_all(k.join("extlinux/adresar.conf/vnutri")).unwrap();
        assert!(zapis_atomicky(&k, "extlinux/adresar.conf", b"x").is_err());
        assert!(!k.join("extlinux/.adresar.conf.novy").exists());
        let _ = std::fs::remove_dir_all(&k);
    }
}
