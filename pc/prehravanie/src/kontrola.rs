// SPDX-License-Identifier: Apache-2.0
//! **Kontrola počítača:** z toho, čo hlási Windows, vyberie len to, čo naozaj kazí prehrávanie. Sama nič nemení; ku
//! každému nálezu patrí jedna veta a miesto vo Windows, kde sa to dá napraviť.
//!
//! Keď aspoň jedna grafická karta funguje a zvuk má kam hrať, ostatné chyby zariadení prehrávaniu neškodia a program
//! o nich mlčí. Fungujúci ovládač sa nikdy nenavrhuje meniť.

use crate::karta_vie::{Dopadlo, Skuska};

/// Zariadenie vypol človek (`CM_PROB_DISABLED`).
pub const VYPNUTE: u32 = 22;
/// Zariadenie nemá ovládač (`CM_PROB_FAILED_INSTALL`).
pub const BEZ_OVLADACA: u32 = 28;

/// Zariadenie zapojené v počítači. Meno ani typ sa nezisťujú.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zariadenie {
    /// kreslí základný adaptér Microsoftu, teda karta nemá vlastný ovládač
    pub zakladne: bool,
    /// číslo chyby zo Správcu zariadení
    pub chyba: Option<u32>,
}

/// Čo o počítači hlási systém.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Zistene {
    /// skutočné grafické karty, bez virtuálnych
    pub grafika: Vec<Zariadenie>,
    pub zvuk: Vec<Zariadenie>,
    /// zvuk má kam hrať
    pub vystup_zvuku: bool,
    pub karta: Skuska,
    /// obnovy obrazovky za sekundu: teraz a najviac v tom istom rozlíšení
    pub obnovy: Option<(u32, u32)>,
    /// počítač sa ovláda cez vzdialenú plochu
    pub na_dialku: bool,
    /// zapnutý šetrič batérie
    pub setri: bool,
    pub vyrobca: Option<Vyrobca>,
    /// odtlačok karty a jej ovládača; po ich zmene sa zatvorené upozornenie môže ukázať znova
    pub podpis: String,
}

/// Výrobca karty, ktorý má vlastnú stránku s ovládačmi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vyrobca {
    Amd,
    Intel,
    Nvidia,
}

impl Vyrobca {
    /// Podľa čísla výrobcu zariadenia PCI.
    pub fn z_cisla(id: u32) -> Option<Self> {
        match id {
            0x1002 | 0x1022 => Some(Self::Amd),
            0x8086 => Some(Self::Intel),
            0x10de => Some(Self::Nvidia),
            _ => None,
        }
    }

    pub fn meno(self) -> &'static str {
        match self {
            Self::Amd => "AMD",
            Self::Intel => "Intel",
            Self::Nvidia => "NVIDIA",
        }
    }
}

/// Kam vedie tlačidlo. Iné miesto program otvoriť nevie, preto stránka posiela len označenie nálezu, nikdy adresu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kam {
    WindowsUpdate,
    VolitelneAktualizacie,
    Zvuk,
    Obrazovka,
    Bateria,
    Vyrobca(Vyrobca),
}

impl Kam {
    pub fn adresa(self) -> &'static str {
        match self {
            Self::WindowsUpdate => "ms-settings:windowsupdate",
            Self::VolitelneAktualizacie => "ms-settings:windowsupdate-optionalupdates",
            Self::Zvuk => "ms-settings:sound",
            Self::Obrazovka => "ms-settings:display-advanced",
            Self::Bateria => "ms-settings:batterysaver",
            Self::Vyrobca(Vyrobca::Amd) => "https://www.amd.com/en/support/download/drivers.html",
            Self::Vyrobca(Vyrobca::Intel) => {
                "https://www.intel.com/content/www/us/en/support/articles/000090440/graphics.html"
            }
            Self::Vyrobca(Vyrobca::Nvidia) => "https://www.nvidia.com/Download/index.aspx",
        }
    }

    pub fn tlacidlo(self) -> &'static str {
        match self {
            Self::WindowsUpdate => "Otvoriť Windows Update",
            Self::VolitelneAktualizacie => "Otvoriť voliteľné aktualizácie",
            Self::Zvuk => "Otvoriť nastavenie zvuku",
            Self::Obrazovka => "Otvoriť nastavenie obrazovky",
            Self::Bateria => "Otvoriť nastavenie batérie",
            Self::Vyrobca(_) => "Ovládač od výrobcu karty",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nalez {
    /// označenie pre stránku a pre zatvorené upozornenia
    pub id: &'static str,
    pub nadpis: &'static str,
    pub veta: String,
    /// program sa ozve sám; ostatné vidno len v Nastaveniach
    pub sam: bool,
    pub tlacidlo: Option<Kam>,
    /// druhá možnosť, keď Windows nič nenájde
    pub inak: Option<Kam>,
    /// zatvorené upozornenie platí, kým sa toto nezmení
    pub stopa: String,
}

/// Obnovovacia frekvencia, pod ktorou sa vysielanie s 50 snímkami za sekundu trhá.
const PLYNULE: u32 = 50;
/// Do tejto frekvencie si ju niekto mohol nastaviť zámerne kvôli filmom (24 snímok za sekundu).
const FILMOVE: u32 = 25;

/// Nálezy od najdôležitejšieho. Prázdny zoznam = všetko, čo prehrávanie potrebuje, je v poriadku.
pub fn posud(z: &Zistene) -> Vec<Nalez> {
    let mut v = Vec::new();
    v.extend(grafika(z));
    v.extend(zvuk(z));
    v.extend(obrazovka(z));
    if z.na_dialku {
        v.push(nalez(
            "na-dialku",
            "Vzdialená plocha",
            "Počítač ovládaš na diaľku. Obraz ide cez sieť, preto môže byť trhaný; na samotnom počítači bude plynulý.",
        ));
    }
    if z.setri {
        let n = nalez(
            "setric",
            "Šetrič batérie",
            "Je zapnutý šetrič batérie a počítač je pomalší. Ak sa film trhá, pripoj nabíjačku.",
        );
        v.push(Nalez { tlacidlo: Some(Kam::Bateria), ..n });
    }
    v
}

/// Nález, o ktorom program sám nehovorí a nevedie k nemu tlačidlo.
fn nalez(id: &'static str, nadpis: &'static str, veta: impl Into<String>) -> Nalez {
    Nalez { id, nadpis, veta: veta.into(), sam: false, tlacidlo: None, inak: None, stopa: String::new() }
}

fn grafika(z: &Zistene) -> Option<Nalez> {
    let funguje = z.grafika.iter().any(|g| !g.zakladne && g.chyba.is_none());
    let bez_ovladaca = z.grafika.iter().any(|g| g.zakladne || g.chyba == Some(BEZ_OVLADACA));
    let porucha = z.grafika.iter().filter_map(|g| g.chyba).find(|c| ![VYPNUTE, BEZ_OVLADACA].contains(c));
    let vyrobca = z.vyrobca.map(Kam::Vyrobca);
    let vypnuta = z.grafika.iter().any(|g| g.chyba == Some(VYPNUTE));
    // keď systém karty nevymenuje, rozhodne aspoň skúška
    if funguje || z.grafika.is_empty() {
        return karta(z);
    }
    if let Some(cislo) = porucha {
        let n = nalez(
            "grafika-porucha",
            "Grafická karta nefunguje",
            format!(
                "Windows hlási poruchu grafickej karty (chyba {cislo}), obraz preto počíta procesor a film sa môže \
                 trhať. Najprv reštartuj počítač. Ak to nepomôže, nainštaluj ovládač karty znova."
            ),
        );
        return Some(Nalez {
            sam: true,
            tlacidlo: Some(Kam::WindowsUpdate),
            inak: vyrobca,
            stopa: cislo.to_string(),
            ..n
        });
    }
    // kartu vypol človek; základný adaptér potom kreslí namiesto nej
    if vypnuta {
        return Some(nalez(
            "grafika-vypnuta",
            "Grafická karta je vypnutá",
            "Grafická karta je vo Windows vypnutá, obraz preto počíta procesor. Zapneš ju v Správcovi zariadení.",
        ));
    }
    bez_ovladaca.then(|| Nalez {
        sam: true,
        tlacidlo: Some(Kam::WindowsUpdate),
        inak: vyrobca,
        ..nalez(
            "grafika-ovladac",
            "Chýba ovládač grafickej karty",
            "Grafická karta nemá vlastný ovládač, obraz preto počíta procesor a film sa môže trhať. Windows ho \
             zvyčajne nájde sám, stačí vyhľadať aktualizácie.",
        )
    })
}

/// Karta má ovládač a Windows je spokojný, ale skúška na ukážkach nedopadla dobre.
fn karta(z: &Zistene) -> Option<Nalez> {
    let k = z.karta;
    // cez vzdialenú plochu kreslí a dekóduje niečo iné než zvyčajne
    if z.na_dialku || !k.kazi_obraz() {
        return None;
    }
    let ako = if [k.h264, k.hevc, k.hevc_desat].contains(&Dopadlo::Zlyhala) {
        "Grafická karta pri skúške prehrávania zlyhala"
    } else {
        "Grafická karta pri skúške prehrávania nedala správny obraz"
    };
    let vie = k.vie();
    let nasledok = match (vie.h264, vie.hevc && vie.hevc_desat) {
        (true, _) => "Bežné filmy a televíziu to neovplyvní, filmy HEVC sa však nemusia zobraziť.",
        (false, true) => "Bežné filmy a televíziu preto dekóduje procesor, počítač sa viac zohreje.",
        (false, false) => {
            "Filmy preto dekóduje procesor, počítač sa viac zohreje a filmy HEVC sa nemusia zobraziť."
        }
    };
    let n = nalez(
        "karta-zlyhala",
        "Ovládač grafickej karty robí chyby",
        format!("{ako}. {nasledok} Môže pomôcť novší ovládač."),
    );
    Some(Nalez {
        sam: true,
        tlacidlo: Some(Kam::VolitelneAktualizacie),
        inak: z.vyrobca.map(Kam::Vyrobca),
        stopa: z.podpis.clone(),
        ..n
    })
}

fn zvuk(z: &Zistene) -> Option<Nalez> {
    // slúchadlá môžu byť len odpojené; zariadenie s poruchou vtedy nehrá rolu, len keď zvuk nemá kam ísť
    if z.vystup_zvuku {
        return None;
    }
    let porucha = z.zvuk.iter().filter_map(|x| x.chyba).find(|c| *c != VYPNUTE);
    Some(match porucha {
        Some(cislo) => Nalez {
            sam: true,
            tlacidlo: Some(Kam::WindowsUpdate),
            stopa: cislo.to_string(),
            ..nalez(
                "zvuk-porucha",
                "Zvuk nefunguje",
                format!(
                    "Windows hlási poruchu zvukového zariadenia (chyba {cislo}), film preto bude bez zvuku. Najprv \
                     reštartuj počítač. Ak to nepomôže, vyhľadaj aktualizácie Windows."
                ),
            )
        },
        None => Nalez {
            tlacidlo: Some(Kam::Zvuk),
            ..nalez(
                "zvuk-vystup",
                "Zvuk nemá kam hrať",
                "Počítač nemá zapnutý žiadny zvukový výstup. Pripoj slúchadlá alebo reproduktory, alebo vyber výstup \
                 v nastavení zvuku.",
            )
        },
    })
}

fn obrazovka(z: &Zistene) -> Option<Nalez> {
    let (teraz, vie) = z.obnovy.filter(|(teraz, vie)| *teraz < PLYNULE && *vie >= PLYNULE && *teraz > 1)?;
    if z.na_dialku {
        return None;
    }
    let n = nalez(
        "obrazovka",
        "Obrazovka je nastavená pomalšie, než vie",
        format!(
            "Obrazovka sa obnovuje {teraz}-krát za sekundu, hoci vie {vie}. Televízne vysielanie sa preto trhá. Zmeníš \
             to v rozšírenom nastavení obrazovky, položka obnovovacia frekvencia."
        ),
    );
    Some(Nalez { sam: teraz > FILMOVE, tlacidlo: Some(Kam::Obrazovka), stopa: format!("{teraz}/{vie}"), ..n })
}

#[cfg(test)]
mod skusky {
    use super::*;

    const DOBRA: Zariadenie = Zariadenie { zakladne: false, chyba: None };
    const DOBRE: Skuska =
        Skuska { h264: Dopadlo::VPoriadku, hevc: Dopadlo::VPoriadku, hevc_desat: Dopadlo::VPoriadku };

    fn zdravy() -> Zistene {
        Zistene {
            grafika: vec![DOBRA],
            zvuk: vec![DOBRA],
            vystup_zvuku: true,
            karta: DOBRE,
            obnovy: Some((60, 60)),
            vyrobca: Some(Vyrobca::Intel),
            podpis: "a".into(),
            ..Zistene::default()
        }
    }

    fn s_chybou(c: u32) -> Zariadenie {
        Zariadenie { zakladne: false, chyba: Some(c) }
    }

    /// Označenia nálezov; hviezdička = program sa ozve sám.
    fn co(z: &Zistene) -> Vec<String> {
        posud(z).iter().map(|n| format!("{}{}", n.id, if n.sam { "*" } else { "" })).collect()
    }

    #[test]
    fn zdravy_pocitac_mlci() {
        assert_eq!(co(&zdravy()), [""; 0]);
        // staršia karta, ktorá HEVC nevie, nie je pokazená; na počítači bez karty sa nič neskúša
        for karta in [Skuska { hevc: Dopadlo::Nevie, ..DOBRE }, Skuska::default()] {
            assert_eq!(co(&Zistene { karta, ..zdravy() }), [""; 0]);
        }
        // systém nič nepovedal
        assert_eq!(co(&Zistene { vystup_zvuku: true, ..Zistene::default() }), [""; 0]);
    }

    #[test]
    fn chyba_neskodi_kym_ina_karta_funguje() {
        for zla in [s_chybou(43), s_chybou(BEZ_OVLADACA), s_chybou(VYPNUTE)] {
            assert_eq!(co(&Zistene { grafika: vec![zla, DOBRA], ..zdravy() }), [""; 0]);
        }
        // zariadenie zvuku s poruchou, ale zvuk hrá inam
        assert_eq!(co(&Zistene { zvuk: vec![s_chybou(10)], ..zdravy() }), [""; 0]);
    }

    #[test]
    fn grafika_bez_ovladaca_a_s_poruchou() {
        let z = |g| Zistene { grafika: vec![g], karta: Skuska::default(), ..zdravy() };
        let zakladna = Zariadenie { zakladne: true, chyba: None };
        assert_eq!(co(&z(zakladna)), ["grafika-ovladac*"]);
        assert_eq!(co(&z(s_chybou(BEZ_OVLADACA))), ["grafika-ovladac*"]);
        assert_eq!(co(&z(s_chybou(43))), ["grafika-porucha*"]);
        assert_eq!(co(&z(s_chybou(VYPNUTE))), ["grafika-vypnuta"], "vypol ju človek");
        let n = &posud(&z(s_chybou(43)))[0];
        assert_eq!((n.tlacidlo, n.inak), (Some(Kam::WindowsUpdate), Some(Kam::Vyrobca(Vyrobca::Intel))));
        assert!(n.veta.contains("chyba 43") && n.stopa == "43");
    }

    #[test]
    fn karta_ktora_kazi_obraz() {
        let z = |karta| Zistene { karta, ..zdravy() };
        for zle in [Dopadlo::InyObraz, Dopadlo::Zlyhala] {
            assert_eq!(co(&z(Skuska { hevc_desat: zle, ..DOBRE })), ["karta-zlyhala*"]);
        }
        let v = |k| posud(&z(k))[0].veta.clone();
        assert!(v(Skuska::ZLYHALA).contains("zlyhala. Filmy preto dekóduje procesor"));
        assert!(
            v(Skuska { hevc: Dopadlo::InyObraz, ..DOBRE })
                .contains("správny obraz. Bežné filmy a televíziu to")
        );
        assert!(v(Skuska { h264: Dopadlo::InyObraz, ..DOBRE }).contains("Bežné filmy a televíziu preto"));
        assert_eq!(posud(&z(Skuska::ZLYHALA))[0].stopa, "a", "po výmene ovládača sa môže ukázať znova");
        // na diaľku skúša iná karta, nálezy o nej neplatia
        let nadialku = Zistene { na_dialku: true, obnovy: Some((32, 60)), ..z(Skuska::ZLYHALA) };
        assert_eq!(co(&nadialku), ["na-dialku"]);
    }

    #[test]
    fn zvuk_len_ked_nema_kam_hrat() {
        let z = |zvuk| Zistene { zvuk, vystup_zvuku: false, ..zdravy() };
        assert_eq!(co(&z(vec![DOBRA])), ["zvuk-vystup"], "odpojené slúchadlá nie sú porucha");
        assert_eq!(co(&z(vec![s_chybou(VYPNUTE)])), ["zvuk-vystup"]);
        assert_eq!(co(&z(vec![DOBRA, s_chybou(BEZ_OVLADACA)])), ["zvuk-porucha*"]);
    }

    #[test]
    fn pomala_obrazovka() {
        let z = |teraz, vie| co(&Zistene { obnovy: Some((teraz, vie)), ..zdravy() });
        assert_eq!(z(30, 60), ["obrazovka*"]);
        assert_eq!(z(24, 60), ["obrazovka"], "mohol to chcieť kvôli filmom");
        for (teraz, vie) in [(60, 144), (50, 60), (59, 60), (30, 30), (0, 60), (1, 60)] {
            assert_eq!(z(teraz, vie), [""; 0], "{teraz} z {vie}");
        }
    }

    #[test]
    fn setric_len_v_nastaveniach() {
        assert_eq!(co(&Zistene { setri: true, ..zdravy() }), ["setric"]);
    }

    /// Program vie otvoriť len stránky Windows a troch výrobcov, nič iné.
    #[test]
    fn tlacidla_vedu_len_na_zname_miesta() {
        let v = [Vyrobca::Amd, Vyrobca::Intel, Vyrobca::Nvidia].map(Kam::Vyrobca);
        for k in v {
            let domena = k.adresa().strip_prefix("https://www.").and_then(|a| a.split('/').next());
            assert!(matches!(domena, Some("amd.com" | "intel.com" | "nvidia.com")), "{}", k.adresa());
        }
        for k in [Kam::WindowsUpdate, Kam::VolitelneAktualizacie, Kam::Zvuk, Kam::Obrazovka, Kam::Bateria] {
            assert!(k.adresa().starts_with("ms-settings:") && k.tlacidlo().starts_with("Otvoriť "));
        }
        assert_eq!(Vyrobca::z_cisla(0x1414), None, "náhradné kreslenie Windows");
    }
}
