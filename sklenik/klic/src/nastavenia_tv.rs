//! H26 (5. 12. 2026) – **Nastavenia systému na TV** (Domov → Nastavenia; obrazovka vlákna C
//! `orchidea_tv::nastavenia::NastaveniaSystemu`, commit 81017e8) – strana správcu systému (KLÍČ) v procese
//! `klic --tv`: uloženie volieb na karte, údaje pre obrazovku a bezpečná zmena rozlíšenia.
//!
//! - **Uloženie** rovnakým spôsobom ako počasie Domova a S3 (R429): priečinok `DOMOV/` na oddiele karty (X96 = USB
//!   kľúč, vnútorná pamäť nikdy), pripojený len na čas čítania alebo zápisu, **dva sloty** `nastavenia-1`
//!   a `nastavenia-2` s poradovým číslom a CRC-32 ([`crate::s3::zapis_slot`]) – výpadok počas zápisu nechá
//!   predošlé nastavenia celé. Obsah je krátky text s kľúčmi `jazyk=`, `kalendar_mien=`, `velkost_pisma=`,
//!   `rezim=`, `vystup_zvuku=`, `ostrost_4k=`, H89 `setric_…=`, H208 `okraje_tv=` ([`UlozeneNastavenia::text`]). Uložené sú len voľby, ktoré vlastník na TV naozaj
//!   urobil – ostatné platia zo `SKLENIK.TXT` (jazyk, kalendár mien), inak predvolené.
//! - **Režim obrazu** (rozlíšenie a obnovovanie) len z toho, čo televízor ponúka (KMS, EDID): progresívne, 720 až
//!   1080 riadkov, 16 : 9, 49 – 61 Hz ([`vhodny_rezim`]); 24 – 30 Hz nie (Domov sa ovláda ovládačom, pri 24 Hz je
//!   odozva pomalá – A8). **H49 (vlastník 6. 12. 16:47 – rozhranie dynamické pre FHD aj 4K):** aj **3840 × 2160**
//!   s 24 – 60 Hz ([`vhodny_rezim_4k`]), ale **len na doske, ktorá 4K zvládne** ([`doska_4k`]: S905X3 a príbuzné
//!   Amlogic G12, RPi 4/400/5 – nie RPi 3 a staršie) a len režimy, ktoré KMS v zozname konektora naozaj má (ovládač
//!   jadra v ňom nechá len režimy, ktoré výstup HDMI zvládne – na RPi 4 bez `hdmi_enable_4kp60` len 4K do 30 Hz).
//!   Predvolený režim Domova ostáva Full HD (meranie: 4K +23 °C, chladný systém) – 4K len na voľbu vlastníka.
//!   **H130 (vlastník 8. 12.: „prispôsobiť celej obrazovke“):** široký televízor 21 : 9 ([`siroky_televizor`] –
//!   natívny režim z EDID 21 : 9) má na výber aj **2560 × 1080** ([`vhodny_rezim`]) a na doske 4K **3440 × 1440**
//!   a **3840 × 1600** ([`vhodny_rezim_siroky`]); obrazovky s menu sa rozložia do celej šírky (plocha 2560 až
//!   2592 bodov – `miery::sirka_plochy`), ostatné ležia v strede (pásy po bokoch). Televízor 16 : 9 bez zmeny.
//! - **Ostrosť rozhrania pri 4K** (H49, [`rozhranie`]): **Úsporná (1080p)** – predvolená: Domov a obrazovky TV sa
//!   kreslia do snímky 1920 × 1080 a na 3840 × 2160 ich zväčší obvod obrazu (rovina KMS so `SRC` 1920 × 1080 a
//!   `CRTC` 3840 × 2160 – `kms::obdlznik_roviny`, ovládače `kms::zvacsenie_roviny`); keď ovládač zväčšenie
//!   nedovolí, kreslí sa natívne v mierke 2 ([`poradie_rozhrania`]). **Ostrá (4K)** – natívne 3840 × 2160 v mierke 2:
//!   4× viac bodov (snímka 33,2 MB namiesto 8,3 MB, rovnako podklady Domova a Počasia), plagáty v 2× širších bodoch.
//!   **Nový režim sa nastaví hneď, na kartu sa uloží až
//!   potvrdený** ([`PotvrdenieRezimu`]): okno „Ponechať toto rozlíšenie?“ so zameraním na **Vrátiť** – OK naslepo
//!   (pri čiernej obrazovke) režim vráti; ponechať treba ◀/▶ na „Ponechať“ a OK. Bez potvrdenia do **15 s** sa vráti
//!   pôvodný.
//! - **Výstup zvuku** (karta ALSA podľa mena, napr. `vc4hdmi0`) – prehrávač ho vezme pri ďalšom prehrávaní
//!   ([`crate::zvuk::film::nastav_prednostny_vystup`], procesom prehrávača premenná [`PREMENNA_VYSTUP`]).
//! - **Súkromie:** na obrazovku ide adresa IP a meno siete Wi-Fi, do záznamu nikdy (ani MAC, ani meno zariadenia
//!   zo `SKLENIK.TXT`); krabička sa ukáže modelom dosky.
//! - **Chladný systém:** teplota a sieť sa čítajú len kým je obrazovka otvorená, raz za [`OBNOVA_ZIVYCH`].

use crate::kms::{Kreslenie, Rezim};
use crate::s3::MiestoS3;
use orchidea_lokalizacia::KalendarMien;
use orchidea_tv::nastavenia::{
    DruhSetrica, DruhVystupu, NastaveniaSetrica, OstrostRozhrania, Pripojenie, RezimObrazu,
    SETRIC_INTERVAL_OBDOBIE, SETRIC_INTERVAL_S, SETRIC_PO_MIN, SETRIC_STRIEDAT, SadaSetricov, VystupZvuku,
};
use orchidea_tv::texty::Jazyk;
use orchidea_tv::vzhlad_obdobia::VolbaVzhladu;
use orchidea_vzhlad::miery::{OkrajeTv, StupnicaTv, VelkostPisma};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

/// Sloty nastavení v `DOMOV/` (`nastavenia-1`, `nastavenia-2`).
pub const SLOT: &str = "nastavenia";
/// Do kedy musí vlastník nový režim obrazu potvrdiť, inak sa vráti pôvodný.
pub const LEHOTA_POTVRDENIA: Duration = Duration::from_secs(15);
/// Ako často sa obnoví teplota a sieť, kým sú Nastavenia otvorené.
pub const OBNOVA_ZIVYCH: Duration = Duration::from_secs(3);
/// Premenná prostredia pre proces prehrávača: jazyk OSD (kód `cs`, `sk`, `en`).
pub const PREMENNA_JAZYK: &str = "KLIC_JAZYK";
/// Premenná prostredia pre proces prehrávača: prednostná karta zvuku (meno karty ALSA).
pub const PREMENNA_VYSTUP: &str = "KLIC_VYSTUP_ZVUKU";
/// **H208:** premenná prostredia pre proces prehrávača: orezanie obrazu televízorom, ktoré platí (`x,y` v bodoch –
/// `OkrajeTv::kod`) – OSD a titulky ležia v tej istej ploche ako Domov.
pub const PREMENNA_OKRAJE: &str = "KLIC_OKRAJE_TV";

const HLAVICKA: &str = "# ORCHIDEA OS – nastavenia systému na TV (Domov → Nastavenia); zapisuje KLÍČ";

// ---------------------------------------------------------------------------------------------------------------
// uložené voľby
// ---------------------------------------------------------------------------------------------------------------

/// Režim obrazu na karte – rozmery a obnovovanie (nie poradie v zozname KMS, to sa s televízorom mení).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UlozenyRezim {
    pub sirka: u16,
    pub vyska: u16,
    /// tisíciny Hz
    pub obnovovanie_mhz: u32,
}

impl UlozenyRezim {
    pub fn z_rezimu(r: &Rezim) -> UlozenyRezim {
        UlozenyRezim { sirka: r.sirka, vyska: r.vyska, obnovovanie_mhz: obnovovanie_mhz(r) }
    }

    /// `1920x1080@50000`
    pub fn text(&self) -> String {
        format!("{}x{}@{}", self.sirka, self.vyska, self.obnovovanie_mhz)
    }

    pub fn z_textu(t: &str) -> Option<UlozenyRezim> {
        let (rozmer, hz) = t.trim().split_once('@')?;
        let (w, h) = rozmer.split_once('x')?;
        let r = UlozenyRezim {
            sirka: w.parse().ok()?,
            vyska: h.parse().ok()?,
            obnovovanie_mhz: hz.parse().ok()?,
        };
        (r.sirka > 0 && r.vyska > 0 && r.obnovovanie_mhz > 0).then_some(r)
    }
}

/// Voľby z obrazovky Nastavenia uložené na karte; `None` = vlastník ju na TV nemenil.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UlozeneNastavenia {
    pub jazyk: Option<Jazyk>,
    pub kalendar_mien: Option<KalendarMien>,
    pub velkost_pisma: Option<VelkostPisma>,
    pub rezim: Option<UlozenyRezim>,
    /// meno karty ALSA (`/proc/asound/cardN/id`)
    pub vystup_zvuku: Option<String>,
    /// H49: ostrosť rozhrania pri 4K
    pub ostrost_4k: Option<OstrostRozhrania>,
    /// **H89:** šetrič obrazovky (druh – Nočná orchidea alebo rodinný album, zapnúť po, interval fotiek, prelínanie,
    /// hodiny); `setric_…=` – rovnaké kódy ako `/api/nastavenia` a `API-TOKENY.TXT`
    pub setric: Option<NastaveniaSetrica>,
    /// **H174, H201:** vzhľad podľa ročného obdobia (`vzhlad_obdobia=automaticky|zima|jar|leto|jesen|vianoce|
    /// valentin|mdz|velka_noc|bezny`); staré `vianocny_vzhlad=` (H174) sa prevedie (vždy = vianoce, nikdy = bezny);
    /// `None` = automaticky
    pub vzhlad: Option<VolbaVzhladu>,
    /// **H208:** okraje TV z kalibrácie (`okraje_tv=x,y` – orezanie obrazu televízorom v bodoch); `None` =
    /// automaticky podľa EDID (`okraje_tv=auto` alebo nič)
    pub okraje_tv: Option<OkrajeTv>,
    /// **H340:** server médií (S3) hneď po štarte (`s3_po_starte=ano|nie`); `None` = nie (predvolené)
    pub s3_po_starte: Option<bool>,
    /// **H357, H364:** hlásenia chýb – voľba urobená na krabičke (otázka pri prvom štarte alebo Nastavenia na TV,
    /// `hlasenia_von=ano|nie`); `None` = na krabičke sa ešte nikto nerozhodol (nič sa neposiela)
    pub hlasenia_von: Option<bool>,
    /// **H383:** počet dní počasia na Domove (`dni_pocasia=3|5|7`); `None` = 3 (predvolené)
    pub dni_pocasia: Option<u8>,
    /// **H420:** povolené rozloženia klávesnice (`klavesnica=sk,en` – prvé platí po štarte, ďalšie prepína ľavý
    /// Alt + Shift a kláves 🌐); `None` = predvolené podľa jazyka (`Rozlozenie::predvolene`)
    pub klavesnica: Option<Vec<orchidea_lokalizacia::klavesnica::Rozlozenie>>,
    /// **H437:** obrazovková klávesnica A – Z (`klavesnica_abecedna=ano|nie`); `None` = nie (QWERTZ/QWERTY)
    pub klavesnica_abecedna: Option<bool>,
    /// **H437:** písanie číslicami ovládača (`pisanie_cislicami=prediktivne|viacnasobne`); `None` = viacnásobné
    /// stlačenie. `Some(true)` = prediktívne
    pub pisanie_prediktivne: Option<bool>,
    /// **Fronta C bod 6:** posledné vydanie, ktorého „Čo je nové“ už človek videl (`novinky=RRRR-MM-DD` – id vydania
    /// `orchidea_tv::novinky`); `None` = ešte žiadne (prvý štart – okno sa neukáže, len sa zapíše najnovšie)
    pub novinky: Option<String>,
}

/// **Fronta C bod 6:** id vydania „Čo je nové“ – `RRRR-MM-DD HH:MM` (novinky po aktualizácii, 26. 12.) alebo starší
/// `RRRR-MM-DD` ([`orchidea_tv::novinky::platne_id`]).
fn platne_id_vydania(h: &str) -> bool {
    orchidea_tv::novinky::platne_id(h)
}

/// **H364:** platná voľba hlásení chýb – **len voľba urobená na krabičke** (otázka pri prvom štarte alebo Nastavenia
/// na TV); bez nej vypnuté. `hlasenia_von=ano` zo Zapisovača (SKLENIK.TXT) súhlas nedáva – len zapne otázku
/// ([`opytat_sa_na_hlasenia`]).
pub fn hlasenia_von(ulozene: Option<bool>) -> bool {
    ulozene.unwrap_or(false)
}

/// **H364:** opýtať sa na hlásenia chýb pri štarte? Len keď Zapisovač zaškrtol „Pri prvom štarte sa opýtať na
/// hlásenia chýb“ (`hlasenia_von=ano` v SKLENIK.TXT) a na krabičke ešte nikto neodpovedal (`ulozene` = `None`).
pub fn opytat_sa_na_hlasenia(ulozene: Option<bool>, sklenik: Option<bool>) -> bool {
    sklenik == Some(true) && ulozene.is_none()
}

/// H49: kód ostrosti rozhrania na karte (`ostrost_4k=usporna|ostra`).
pub fn kod_ostrosti(o: OstrostRozhrania) -> &'static str {
    match o {
        OstrostRozhrania::Usporna => "usporna",
        OstrostRozhrania::Ostra => "ostra",
    }
}

fn ostrost_z_kodu(k: &str) -> Option<OstrostRozhrania> {
    OstrostRozhrania::VSETKY.into_iter().find(|o| kod_ostrosti(*o) == k.trim())
}

pub fn kod_velkosti(v: VelkostPisma) -> &'static str {
    match v {
        VelkostPisma::Mensie => "mensie",
        VelkostPisma::Bezne => "bezne",
        VelkostPisma::Vacsie => "vacsie",
        VelkostPisma::Najvacsie => "najvacsie",
    }
}

fn velkost_z_kodu(k: &str) -> Option<VelkostPisma> {
    VelkostPisma::VSETKY.into_iter().find(|v| kod_velkosti(*v) == k.trim())
}

/// Meno karty ALSA: písmená, číslice, `_` a `-`, najviac 32 znakov (jadro dáva najviac 15).
fn platne_meno_karty(t: &str) -> bool {
    !t.is_empty() && t.len() <= 32 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl UlozeneNastavenia {
    /// Text na kartu: hlavička a len uložené voľby.
    pub fn text(&self) -> String {
        let mut t = format!("{HLAVICKA}\n");
        if let Some(j) = self.jazyk {
            t += &format!("jazyk={}\n", j.kod());
        }
        if let Some(k) = self.kalendar_mien {
            t += &format!("kalendar_mien={}\n", k.kod());
        }
        if let Some(v) = self.velkost_pisma {
            t += &format!("velkost_pisma={}\n", kod_velkosti(v));
        }
        if let Some(r) = self.rezim {
            t += &format!("rezim={}\n", r.text());
        }
        if let Some(z) = &self.vystup_zvuku {
            t += &format!("vystup_zvuku={z}\n");
        }
        if let Some(o) = self.ostrost_4k {
            t += &format!("ostrost_4k={}\n", kod_ostrosti(o));
        }
        if let Some(s) = self.setric {
            t += &format!(
                "setric_druh={}\nsetric_po_min={}\nsetric_interval_s={}\nsetric_prelinanie={}\nsetric_hodiny={}\n\
                 setric_striedat={}\n",
                kod_druhu_setrica(s.druh),
                s.po_min,
                kod_intervalu(s.interval_s),
                kod_ano_nie(s.prelinanie),
                kod_ano_nie(s.hodiny),
                kod_sady_setricov(s.striedat)
            );
        }
        if let Some(v) = self.vzhlad {
            t += &format!("vzhlad_obdobia={}\n", v.kod());
        }
        if let Some(o) = self.okraje_tv {
            t += &format!("okraje_tv={}\n", o.kod());
        }
        if let Some(b) = self.s3_po_starte {
            t += &format!("s3_po_starte={}\n", kod_ano_nie(b));
        }
        if let Some(b) = self.hlasenia_von {
            t += &format!("hlasenia_von={}\n", kod_ano_nie(b));
        }
        if let Some(n) = self.dni_pocasia {
            t += &format!("dni_pocasia={n}\n");
        }
        if let Some(z) = self.klavesnica.as_deref().filter(|z| !z.is_empty()) {
            t += &format!("klavesnica={}\n", orchidea_lokalizacia::klavesnica::Rozlozenie::zoznam_na_text(z));
        }
        if let Some(b) = self.klavesnica_abecedna {
            t += &format!("klavesnica_abecedna={}\n", kod_ano_nie(b));
        }
        if let Some(b) = self.pisanie_prediktivne {
            t += &format!("pisanie_cislicami={}\n", if b { "prediktivne" } else { "viacnasobne" });
        }
        if let Some(n) = self.novinky.as_deref() {
            t += &format!("novinky={n}\n");
        }
        t
    }

    /// Text z karty. Komentáre a neznáme kľúče sa preskočia; neplatná hodnota platí ako neuložená (iba ten kľúč –
    /// ostatné voľby ostanú).
    pub fn z_textu(t: &str) -> UlozeneNastavenia {
        let mut n = UlozeneNastavenia::default();
        // H201: stará voľba H174 platí, len keď nová nie je
        let mut stara_vianoc = None;
        for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
            let Some((k, h)) = r.split_once('=') else { continue };
            let h = h.trim();
            match k.trim() {
                "jazyk" => n.jazyk = Jazyk::VSETKY.into_iter().find(|j| h.eq_ignore_ascii_case(j.kod())),
                "kalendar_mien" => n.kalendar_mien = KalendarMien::z_kodu(h),
                "velkost_pisma" => n.velkost_pisma = velkost_z_kodu(h),
                "rezim" => n.rezim = UlozenyRezim::z_textu(h),
                "vystup_zvuku" => n.vystup_zvuku = Some(h.to_string()).filter(|h| platne_meno_karty(h)),
                "ostrost_4k" => n.ostrost_4k = ostrost_z_kodu(h),
                "vzhlad_obdobia" => n.vzhlad = VolbaVzhladu::z_kodu(h),
                "vianocny_vzhlad" => stara_vianoc = VolbaVzhladu::zo_starej_volby(h),
                "okraje_tv" => n.okraje_tv = OkrajeTv::z_kodu(h),
                "s3_po_starte" => n.s3_po_starte = sklenik_karta::ano_nie(h),
                "hlasenia_von" => n.hlasenia_von = sklenik_karta::ano_nie(h),
                // H383: len 3, 5 alebo 7 – iné ako neuložené
                "dni_pocasia" => {
                    n.dni_pocasia =
                        h.trim().parse::<u8>().ok().filter(|d| orchidea_tv::domov::DNI_POCASIA.contains(d))
                }
                // H420: neznáme kódy sa vynechajú; nič platné = neuložené (predvolené podľa jazyka)
                "klavesnica" => {
                    n.klavesnica = orchidea_lokalizacia::klavesnica::Rozlozenie::zoznam_z_textu(h)
                }
                // H437: abecedná klávesnica, písanie číslicami (iná hodnota = neuložené)
                "klavesnica_abecedna" => n.klavesnica_abecedna = sklenik_karta::ano_nie(h),
                "pisanie_cislicami" => {
                    n.pisanie_prediktivne = match h.to_ascii_lowercase().as_str() {
                        "prediktivne" => Some(true),
                        "viacnasobne" => Some(false),
                        _ => None,
                    }
                }
                // fronta C bod 6: id vydania `RRRR-MM-DD` – iné ako neuložené
                "novinky" => n.novinky = Some(h.to_string()).filter(|h| platne_id_vydania(h)),
                k if k.starts_with("setric_") => {
                    // H89: neplatná hodnota platí ako neuložená – ostatné voľby šetriča ostanú
                    let mut s = n.setric.unwrap_or_default();
                    if zmen_setric(&mut s, k, h) {
                        n.setric = Some(s);
                    }
                }
                _ => {}
            }
        }
        n.vzhlad = n.vzhlad.or(stara_vianoc);
        n
    }

    /// **H489:** voľby z karty prečítané dodatočne – čo sa medzitým zmenilo (`self`), má prednosť, ostatné je z karty.
    pub fn doplnene(self, z: UlozeneNastavenia) -> UlozeneNastavenia {
        UlozeneNastavenia {
            jazyk: self.jazyk.or(z.jazyk),
            kalendar_mien: self.kalendar_mien.or(z.kalendar_mien),
            velkost_pisma: self.velkost_pisma.or(z.velkost_pisma),
            rezim: self.rezim.or(z.rezim),
            vystup_zvuku: self.vystup_zvuku.or(z.vystup_zvuku),
            ostrost_4k: self.ostrost_4k.or(z.ostrost_4k),
            setric: self.setric.or(z.setric),
            vzhlad: self.vzhlad.or(z.vzhlad),
            okraje_tv: self.okraje_tv.or(z.okraje_tv),
            s3_po_starte: self.s3_po_starte.or(z.s3_po_starte),
            hlasenia_von: self.hlasenia_von.or(z.hlasenia_von),
            dni_pocasia: self.dni_pocasia.or(z.dni_pocasia),
            klavesnica: self.klavesnica.or(z.klavesnica),
            klavesnica_abecedna: self.klavesnica_abecedna.or(z.klavesnica_abecedna),
            pisanie_prediktivne: self.pisanie_prediktivne.or(z.pisanie_prediktivne),
            novinky: self.novinky.or(z.novinky),
        }
    }

    /// Krátky popis do záznamu (len kódy volieb – nič súkromné).
    pub fn popis(&self) -> String {
        let mut v = Vec::new();
        if let Some(j) = self.jazyk {
            v.push(format!("jazyk {}", j.kod()));
        }
        if let Some(k) = self.kalendar_mien {
            v.push(format!("kalendár {}", k.kod()));
        }
        if let Some(p) = self.velkost_pisma {
            v.push(format!("písmo {}", kod_velkosti(p)));
        }
        if let Some(r) = self.rezim {
            v.push(format!("režim {}", r.text()));
        }
        if let Some(z) = &self.vystup_zvuku {
            v.push(format!("zvuk {z}"));
        }
        if let Some(o) = self.ostrost_4k {
            v.push(format!("ostrosť 4K {}", kod_ostrosti(o)));
        }
        if let Some(s) = self.setric {
            v.push(popis_setrica(&s));
        }
        if let Some(x) = self.vzhlad {
            v.push(format!("vzhľad {}", x.kod()));
        }
        if let Some(o) = self.okraje_tv {
            v.push(format!("okraje TV {}", o.kod()));
        }
        if let Some(b) = self.s3_po_starte {
            v.push(format!("S3 po štarte {}", kod_ano_nie(b)));
        }
        if let Some(n) = self.dni_pocasia {
            v.push(format!("počasie {n} dní"));
        }
        if let Some(z) = self.klavesnica.as_deref() {
            v.push(format!("klávesnica {}", orchidea_lokalizacia::klavesnica::Rozlozenie::zoznam_na_text(z)));
        }
        if let Some(b) = self.klavesnica_abecedna {
            v.push(format!("abecedná klávesnica {}", kod_ano_nie(b)));
        }
        if let Some(b) = self.pisanie_prediktivne {
            v.push(format!("písanie číslicami {}", if b { "prediktívne" } else { "viacnásobné" }));
        }
        if let Some(b) = self.hlasenia_von {
            v.push(format!("hlásenia chýb {}", kod_ano_nie(b)));
        }
        if let Some(n) = self.novinky.as_deref() {
            v.push(format!("novinky videné {n}"));
        }
        if v.is_empty() { "nič uložené (predvolené)".into() } else { v.join(", ") }
    }
}

/// Uložené nastavenia; nič uložené alebo oba sloty poškodené = predvolené (prázdne).
pub fn citaj<M: MiestoS3>(m: &M) -> io::Result<UlozeneNastavenia> {
    let o = m.otvor()?;
    let obsah = crate::s3::citaj_slot(o.priecinok(), SLOT)?;
    Ok(obsah.map(|b| UlozeneNastavenia::z_textu(&String::from_utf8_lossy(&b))).unwrap_or_default())
}

/// Uloží nastavenia (do staršieho slotu, `fsync`).
pub fn uloz<M: MiestoS3>(m: &M, n: &UlozeneNastavenia) -> io::Result<()> {
    let o = m.otvor()?;
    crate::s3::zapis_slot(o.priecinok(), SLOT, n.text().as_bytes()).map(|_| ())
}

// ---------------------------------------------------------------------------------------------------------------
// H89: šetrič obrazovky – rodinný album (vlastník 7. 12.; obrazovka C `orchidea_tv::album`, 36d6c93)
// ---------------------------------------------------------------------------------------------------------------

/// H89: kód druhu šetriča (`setric_druh=nocna|album`; H173 aj `cierna`; H216 `s3` – filmy zo servera médií,
/// `striedat`). Staršia verzia nový kód neprijme – ten kľúč platí ako neuložený (Nočná orchidea).
pub fn kod_druhu_setrica(d: DruhSetrica) -> &'static str {
    match d {
        DruhSetrica::NocnaOrchidea => "nocna",
        DruhSetrica::Album => "album",
        DruhSetrica::Cierna => "cierna",
        DruhSetrica::FilmyS3 => "s3",
        DruhSetrica::Striedat => "striedat",
        // H240: fotky z voľných zdrojov (balíky `slovensko`, `zem-z-vesmiru`)
        DruhSetrica::FotkySlovensko => "slovensko",
        DruhSetrica::FotkyZem => "zem",
        // H241: umenie (balíky `svetove-maliarstvo`, `slovenske-umenie`)
        DruhSetrica::SvetoveMaliarstvo => "maliarstvo",
        DruhSetrica::SlovenskeUmenie => "umenie",
    }
}

/// **H216:** kód intervalu na karte a v API – sekundy, „Automaticky podľa obdobia“ = `obdobie`.
pub fn kod_intervalu(s: u32) -> String {
    if s == SETRIC_INTERVAL_OBDOBIE { "obdobie".into() } else { s.to_string() }
}

/// **H216:** kód sady striedaných šetričov (`setric_striedat=nocna,album,s3`) – kódy druhov v poradí striedania.
pub fn kod_sady_setricov(s: SadaSetricov) -> String {
    s.druhy().into_iter().map(kod_druhu_setrica).collect::<Vec<_>>().join(",")
}

/// **H216:** sada striedaných šetričov z textu (`nocna,album,s3`, `Orchidea · Filmy`, `album; s3` … – oddeľovač
/// čiarka, bodkočiarka, bodka v strede, `+`, `/`; medzera nie – „Nočná orchidea“ je jeden druh) – aspoň dva rôzne
/// striedateľné druhy ([`SETRIC_STRIEDAT`]); inak `None`.
pub fn sada_setricov_z_textu(t: &str) -> Option<SadaSetricov> {
    let mut druhy = Vec::new();
    for c in t.split([',', ';', '·', '+', '/']).map(str::trim).filter(|c| !c.is_empty()) {
        let d = druh_setrica_z_textu(c)?;
        if !DruhSetrica::STRIEDATELNE.contains(&d) {
            return None;
        }
        druhy.push(d);
    }
    let s = SadaSetricov::z_druhov(&druhy);
    SETRIC_STRIEDAT.contains(&s).then_some(s)
}

/// H89: `ano` / `nie` na karte a v API.
pub fn kod_ano_nie(b: bool) -> &'static str {
    if b { "ano" } else { "nie" }
}

/// Text bez diakritiky malými písmenami (voľby z telefónu, PC a súboru napísané po česky, slovensky, anglicky).
fn bez_diakritiky(t: &str) -> String {
    t.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'ä' => 'a',
            'č' => 'c',
            'ď' => 'd',
            'é' | 'ě' => 'e',
            'í' => 'i',
            'ľ' | 'ĺ' => 'l',
            'ň' => 'n',
            'ó' | 'ô' => 'o',
            'ř' | 'ŕ' => 'r',
            'š' => 's',
            'ť' => 't',
            'ú' | 'ů' => 'u',
            'ý' => 'y',
            'ž' => 'z',
            c => c,
        })
        .collect()
}

/// H89: druh šetriča z textu (`nocna`, `nočná orchidea`, `night`, `album`, `rodinný album`, `family album` …;
/// H173 `cierna`, `čierna obrazovka`, `černá`, `black`).
pub fn druh_setrica_z_textu(t: &str) -> Option<DruhSetrica> {
    let t = bez_diakritiky(t);
    // H216: striedanie najprv („Striedať: Orchidea · Album“), potom filmy zo servera médií (`s3`)
    if ["striedat", "stridat", "rotat", "alternat"].iter().any(|z| t.contains(z)) {
        Some(DruhSetrica::Striedat)
    } else if t == "s3" || ["film", "movie", "server med", "media server"].iter().any(|z| t.contains(z)) {
        Some(DruhSetrica::FilmyS3)
    } else if ["zem", "earth", "vesmir", "space", "satelit"].iter().any(|z| t.contains(z)) {
        // H240: „Fotky – Zem z vesmíru“ (pred Slovenskom – „Zem“ nie je v ňom)
        Some(DruhSetrica::FotkyZem)
    } else if ["maliar", "malir", "painting"].iter().any(|z| t.contains(z)) {
        // H241: „Svetové maliarstvo“, „Světové malířství“, „World painting“
        Some(DruhSetrica::SvetoveMaliarstvo)
    } else if ["umeni", "art"].iter().any(|z| t.contains(z)) {
        // H241: „Slovenské umenie“, „Slovak art“ (pred Slovenskom; „Earth“ zachytí Zem vyššie)
        Some(DruhSetrica::SlovenskeUmenie)
    } else if ["slovensk", "slovak"].iter().any(|z| t.contains(z)) {
        Some(DruhSetrica::FotkySlovensko)
    } else if t.contains("album") {
        Some(DruhSetrica::Album)
    } else if ["nocn", "orchid", "night"].iter().any(|z| t.contains(z)) {
        Some(DruhSetrica::NocnaOrchidea)
    } else if ["ciern", "cern", "black"].iter().any(|z| t.contains(z)) {
        Some(DruhSetrica::Cierna)
    } else {
        None
    }
}

/// H89: áno / nie z textu (`ano`, `áno`, `zapnuté`, `on`, `1` …).
pub fn ano_nie_z_textu(t: &str) -> Option<bool> {
    match bez_diakritiky(t).as_str() {
        "ano" | "a" | "1" | "zapnute" | "zapnuto" | "zap" | "on" | "yes" | "y" | "true" => Some(true),
        "nie" | "ne" | "n" | "0" | "vypnute" | "vypnuto" | "vyp" | "off" | "no" | "false" => Some(false),
        _ => None,
    }
}

/// Číslo s nepovinnou jednotkou (`10`, `10 min`, `30 s`, `5min`) – (číslo, jednotka bez medzier).
fn cislo_s_jednotkou(t: &str) -> Option<(u32, String)> {
    let t = bez_diakritiky(t);
    let cislic = t.bytes().take_while(u8::is_ascii_digit).count();
    let n = t[..cislic].parse::<u32>().ok()?;
    Some((n, t[cislic..].trim().trim_end_matches('.').to_string()))
}

/// H89: „Zapnúť po“ v minútach – len voľby obrazovky ([`SETRIC_PO_MIN`]).
pub fn po_min_z_textu(t: &str) -> Option<u16> {
    let (n, j) = cislo_s_jednotkou(t)?;
    let m = match j.as_str() {
        "" | "m" | "min" | "minut" | "minuty" | "minutes" => n,
        "h" | "hod" | "hodina" | "hour" => n.checked_mul(60)?,
        _ => return None,
    };
    SETRIC_PO_MIN.into_iter().find(|&x| u32::from(x) == m)
}

/// H89: „Fotka každých“ v sekundách – len voľby obrazovky ([`SETRIC_INTERVAL_S`]); `5 min` = 300 s. H216: aj
/// hodiny, dni a týždeň (`2 h`, `1 deň`, `1 týždeň`, `7200`).
pub fn interval_z_textu(t: &str) -> Option<u32> {
    // H216: „Automaticky podľa obdobia“ (spolu so vzhľadom)
    let b = bez_diakritiky(t);
    if ["obdob", "season", "automat"].iter().any(|z| b.contains(z)) {
        return Some(SETRIC_INTERVAL_OBDOBIE);
    }
    let (n, j) = cislo_s_jednotkou(t)?;
    let s = match j.as_str() {
        "" | "s" | "sek" | "sekund" | "sekundy" | "sec" | "seconds" => n,
        "m" | "min" | "minut" | "minuty" | "minutes" => n.checked_mul(60)?,
        "h" | "hod" | "hodin" | "hodiny" | "hodina" | "hour" | "hours" => n.checked_mul(3600)?,
        "d" | "den" | "dni" | "dny" | "day" | "days" => n.checked_mul(86_400)?,
        "t" | "tyzden" | "tyzdne" | "tyzdnov" | "tyden" | "tydny" | "w" | "week" | "weeks" => {
            n.checked_mul(604_800)?
        }
        _ => return None,
    };
    SETRIC_INTERVAL_S.into_iter().find(|&x| x == s)
}

/// H89: jedna voľba šetriča podľa kľúča (`setric_druh`, `setric_po_min`, `setric_interval_s`, `setric_prelinanie`,
/// `setric_hodiny` – na karte aj v API); `false` = neznámy kľúč alebo neplatná hodnota (nič sa nezmenilo).
pub fn zmen_setric(s: &mut NastaveniaSetrica, kluc: &str, hodnota: &str) -> bool {
    match kluc {
        "setric_druh" => druh_setrica_z_textu(hodnota).map(|d| s.druh = d),
        "setric_po_min" => po_min_z_textu(hodnota).map(|m| s.po_min = m),
        "setric_interval_s" => interval_z_textu(hodnota).map(|i| s.interval_s = i),
        "setric_prelinanie" => ano_nie_z_textu(hodnota).map(|b| s.prelinanie = b),
        "setric_hodiny" => ano_nie_z_textu(hodnota).map(|b| s.hodiny = b),
        "setric_striedat" => sada_setricov_z_textu(hodnota).map(|x| s.striedat = x),
        _ => None,
    }
    .is_some()
}

/// H89: krátky popis šetriča do denníka (len voľby).
pub fn popis_setrica(s: &NastaveniaSetrica) -> String {
    match s.druh {
        DruhSetrica::NocnaOrchidea => format!("šetrič Nočná orchidea po {} min", s.po_min),
        DruhSetrica::Cierna => format!("šetrič Čierna obrazovka po {} min", s.po_min),
        DruhSetrica::Album => format!(
            "šetrič album po {} min, fotka každých {} s, prelínanie {}, hodiny {}",
            s.po_min,
            kod_intervalu(s.interval_s),
            kod_ano_nie(s.prelinanie),
            kod_ano_nie(s.hodiny)
        ),
        DruhSetrica::FilmyS3 => format!(
            "šetrič filmy S3 po {} min, obrázok každých {} s, prelínanie {}, hodiny {}",
            s.po_min,
            kod_intervalu(s.interval_s),
            kod_ano_nie(s.prelinanie),
            kod_ano_nie(s.hodiny)
        ),
        DruhSetrica::Striedat => format!(
            "šetrič striedať {} po {} min, obrázok každých {} s, prelínanie {}, hodiny {}",
            kod_sady_setricov(s.striedat),
            s.po_min,
            kod_intervalu(s.interval_s),
            kod_ano_nie(s.prelinanie),
            kod_ano_nie(s.hodiny)
        ),
        // H240: fotky z voľných zdrojov
        // H241: aj umenie
        DruhSetrica::FotkySlovensko
        | DruhSetrica::FotkyZem
        | DruhSetrica::SvetoveMaliarstvo
        | DruhSetrica::SlovenskeUmenie => format!(
            "šetrič fotky {} po {} min, obrázok každých {} s, prelínanie {}, hodiny {}",
            kod_druhu_setrica(s.druh),
            s.po_min,
            kod_intervalu(s.interval_s),
            kod_ano_nie(s.prelinanie),
            kod_ano_nie(s.hodiny)
        ),
    }
}

/// H89: posledné známe nastavenia šetriča v procese TV (karta pri štarte, voľba na TV, `/api/nastavenia`, súbor
/// `API-TOKENY.TXT`) – Domov sa podľa nich rozhodne pri nečinnosti; `None` = nič uložené (predvolené).
static SETRIC: std::sync::Mutex<Option<NastaveniaSetrica>> = std::sync::Mutex::new(None);

/// H89: nastavenia šetriča (uložené, inak predvolené – [`predvoleny_setric`]).
pub fn setric() -> NastaveniaSetrica {
    setric_ulozeny().unwrap_or_else(predvoleny_setric)
}

/// **H340:** obraz u používateľa v tomto procese (`rezim=pouzivatel` – Domov pri štarte).
static REZIM_POUZIVATELA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// **H340:** obraz u používateľa – iné predvolené časy šetriča ([`predvoleny_setric`]).
pub fn nastav_rezim_pouzivatela(je: bool) {
    REZIM_POUZIVATELA.store(je, std::sync::atomic::Ordering::Relaxed);
}

/// **H340 (vlastník 20. 12.):** predvolený šetrič, keď nič nie je uložené – v obraze u používateľa po
/// [`sklenik_karta::POUZIVATEL_ZHASNI_MIN`] min a obrázok každých 5 min ([`setric_pouzivatela`]), inak predvolený
/// balíka `tv` (H238). Uložená voľba v Nastaveniach má vždy prednosť.
pub fn predvoleny_setric() -> NastaveniaSetrica {
    setric_pouzivatela(REZIM_POUZIVATELA.load(std::sync::atomic::Ordering::Relaxed))
}

/// **H340:** predvolený šetrič pre obraz u používateľa (`true`) alebo krabičku vlastníka (`false`).
pub fn setric_pouzivatela(pouzivatel: bool) -> NastaveniaSetrica {
    let mut s = NastaveniaSetrica::default();
    if pouzivatel {
        s.po_min = sklenik_karta::POUZIVATEL_ZHASNI_MIN as u16;
        s.interval_s = SETRIC_INTERVAL_POUZIVATELA_S;
    }
    s
}

/// **H340:** obrázok šetriča v obraze u používateľa každých 5 min (voľba z `SETRIC_INTERVAL_S`).
pub const SETRIC_INTERVAL_POUZIVATELA_S: u32 = 300;

/// H89: uložené nastavenia šetriča (`None` = nič uložené).
pub fn setric_ulozeny() -> Option<NastaveniaSetrica> {
    *SETRIC.lock().unwrap_or_else(|e| e.into_inner())
}

/// H89: nové nastavenia šetriča pre tento proces (po načítaní z karty alebo uložení).
pub fn nastav_setric(s: Option<NastaveniaSetrica>) {
    *SETRIC.lock().unwrap_or_else(|e| e.into_inner()) = s;
}

/// **H89:** uloží len šetrič – prečíta slot `nastavenia`, zmení šetrič a zapíše (ostatné voľby ostanú); platí hneď
/// aj v tomto procese ([`nastav_setric`]). Pre `/api/nastavenia` a `API-TOKENY.TXT` (Domov má voľby v pamäti –
/// pri ďalšom uložení z TV si šetrič vezme odtiaľto).
pub fn uloz_setric<M: MiestoS3>(m: &M, s: NastaveniaSetrica) -> io::Result<()> {
    let mut n = citaj(m)?;
    n.setric = Some(s);
    uloz(m, &n)?;
    nastav_setric(Some(s));
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// H174, H201: vzhľad podľa obdobia – voľba v procese TV (karta pri štarte, voľba na TV, `/api/nastavenia`,
// `API-TOKENY.TXT`)
// ---------------------------------------------------------------------------------------------------------------

/// **H174, H201:** posledná známa voľba vzhľadu v procese TV; `None` = nič uložené (Automaticky). Domov ju číta pri
/// každej minúte – zmena z telefónu alebo PC platí najneskôr o minútu.
static VZHLAD: std::sync::Mutex<Option<VolbaVzhladu>> = std::sync::Mutex::new(None);

/// Uložená voľba vzhľadu (`None` = nič uložené).
pub fn vzhlad_ulozeny() -> Option<VolbaVzhladu> {
    *VZHLAD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Nová voľba vzhľadu pre tento proces (po načítaní z karty alebo uložení).
pub fn nastav_vzhlad(v: Option<VolbaVzhladu>) {
    *VZHLAD.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

/// **H174, H201:** uloží len voľbu vzhľadu – prečíta slot `nastavenia`, zmení voľbu a zapíše (ostatné voľby
/// ostanú); platí hneď aj v tomto procese. Pre `/api/nastavenia` a `API-TOKENY.TXT`.
pub fn uloz_vzhlad<M: MiestoS3>(m: &M, v: VolbaVzhladu) -> io::Result<()> {
    let mut n = citaj(m)?;
    n.vzhlad = Some(v);
    uloz(m, &n)?;
    nastav_vzhlad(Some(v));
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// H208: okraje TV (orezanie obrazu televízorom) – voľba v procese TV (karta pri štarte, kalibrácia na TV,
// `/api/nastavenia`, `API-TOKENY.TXT`, Zapisovač)
// ---------------------------------------------------------------------------------------------------------------

/// **H208:** voľba okrajov TV v procese TV: `Some(o)` = z kalibrácie (karta, TV, telefón alebo PC), `None` =
/// automaticky podľa EDID. Jediný zdroj pravdy procesu – Domov ju porovná pri každej minúte (zmena z telefónu alebo
/// PC platí najneskôr o minútu).
static OKRAJE: std::sync::Mutex<Option<OkrajeTv>> = std::sync::Mutex::new(None);

/// Okraje TV z kalibrácie (`None` = automaticky podľa EDID).
pub fn okraje_ulozene() -> Option<OkrajeTv> {
    *OKRAJE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Nová voľba okrajov pre tento proces (po načítaní z karty alebo uložení).
pub fn nastav_okraje(o: Option<OkrajeTv>) {
    *OKRAJE.lock().unwrap_or_else(|e| e.into_inner()) = o.map(OkrajeTv::obmedz);
}

/// **H208:** uloží len okraje TV – prečíta slot `nastavenia`, zmení `okraje_tv=` (`None` = automaticky – kľúč sa
/// vynechá) a zapíše (ostatné voľby ostanú); platí hneď aj v tomto procese. Pre `/api/nastavenia`
/// a `API-TOKENY.TXT`.
pub fn uloz_okraje<M: MiestoS3>(m: &M, o: Option<OkrajeTv>) -> io::Result<()> {
    let mut n = citaj(m)?;
    n.okraje_tv = o.map(OkrajeTv::obmedz);
    uloz(m, &n)?;
    nastav_okraje(n.okraje_tv);
    Ok(())
}

/// **H208:** voľba okrajov z textu (telefón, PC, súbor): `auto`, `automaticky`, `automatic`, **`0`** (ako kláves 0
/// v kalibrácii – d4 kontroly H211), prázdne → `Some(None)` (podľa EDID); `x,y` (aj `x y`, `x×y`, jedno číslo
/// okrem 0; **`0,0` = bez okrajov**) → `Some(Some(o))`; inak `None` (zlý tvar).
pub fn okraje_z_textu(t: &str) -> Option<Option<OkrajeTv>> {
    let b = bez_diakritiky(t);
    if b.is_empty() || ["auto", "automaticky", "automaticke", "automatic", "edid", "0"].contains(&b.as_str())
    {
        return Some(None);
    }
    OkrajeTv::z_kodu(&b).map(Some)
}

/// **H208:** stupnica OSD a titulkov v procese prehrávača – referenčná s orezaním, ktoré poslal proces TV
/// ([`PREMENNA_OKRAJE`]); bez premennej žiadne.
pub fn stupnica_prehravaca() -> StupnicaTv {
    stupnica_z_premennej(std::env::var(PREMENNA_OKRAJE).ok().as_deref())
}

/// H208: stupnica prehrávača z hodnoty premennej [`PREMENNA_OKRAJE`] (`x,y`); bez nej alebo zlá = žiadne okraje.
pub fn stupnica_z_premennej(hodnota: Option<&str>) -> StupnicaTv {
    let o = hodnota.and_then(OkrajeTv::z_kodu).unwrap_or(OkrajeTv::ZIADNE);
    StupnicaTv::REFERENCNA.s_okrajmi(o)
}

// ---------------------------------------------------------------------------------------------------------------
// režimy obrazu
// ---------------------------------------------------------------------------------------------------------------

pub fn obnovovanie_mhz(r: &Rezim) -> u32 {
    (r.obnova * 1000.0).round().max(0.0) as u32
}

/// Režim, ktorý sa smie ponúknuť na výber (a použiť z karty): progresívny, 720 – 1080 riadkov, 16 : 9 (± 2 %,
/// aj 1366 × 768), 49 – 61 Hz. **H130:** aj široký 21 : 9 s 1080 riadkami (2560 × 1080) – na výber ho
/// [`zoznam_rezimov`] dá len širokému televízoru ([`siroky_televizor`]).
pub fn vhodny_rezim(r: &Rezim) -> bool {
    let pomer = (r.sirka as f64 * 9.0 - r.vyska as f64 * 16.0).abs() <= r.vyska as f64 * 16.0 * 0.02;
    let siroky = r.vyska == 1080 && rezim_21_9(r);
    !r.prekladany && (720..=1080).contains(&r.vyska) && (pomer || siroky) && (49.0..=61.0).contains(&r.obnova)
}

/// H130: pomer strán 21 : 9 a široký televízor – H135: v `kms` (Domov ich potrebuje aj v
/// [`crate::kms::vyber_rezim_domov`]).
pub use crate::kms::{rezim_21_9, siroky_televizor};

/// **H130:** široký režim nad 1080 riadkov – **3440 × 1440** a **3840 × 1600** (21 : 9), progresívny, 24 – 60 Hz;
/// takt HDMI ako 4K (3840 × 1600 pri 60 Hz ~ 2/3 taktu 4K60) – len na doske, ktorá zvládne 4K ([`vhodny`]).
/// Rozhranie ako pri 4K podľa ostrosti ([`rozhranie`]: Úsporná 2580 × 1080 / 2592 × 1080 zväčšené rovinou).
pub fn vhodny_rezim_siroky(r: &Rezim) -> bool {
    !r.prekladany
        && matches!((r.sirka, r.vyska), (3440, 1440) | (3840, 1600))
        && (23.0..=61.0).contains(&r.obnova)
}

/// H130: režim na výber pre tento televízor – [`vhodny`]; 21 : 9 len na širokom televízore.
fn vhodny_pre(r: &Rezim, doska_4k: bool, siroky: bool) -> bool {
    vhodny(r, doska_4k) && (siroky || !rezim_21_9(r))
}

/// H49: režim 4K na výber – progresívny 3840 × 2160 (UHD, 16 : 9; nie DCI 4096 × 2160), 24 – 60 Hz (23,976 až 60 Hz
/// zo zoznamu televízora – na RPi 4 bez `hdmi_enable_4kp60` dá KMS len 24 – 30 Hz).
pub fn vhodny_rezim_4k(r: &Rezim) -> bool {
    !r.prekladany && r.sirka == 3840 && r.vyska == 2160 && (23.0..=61.0).contains(&r.obnova)
}

/// H49: režim na výber podľa dosky – Full HD a menšie vždy ([`vhodny_rezim`]), 4K len na doske, ktorá ho zvládne;
/// H130: rovnako 3440 × 1440 a 3840 × 1600 ([`vhodny_rezim_siroky`]).
pub fn vhodny(r: &Rezim, doska_4k: bool) -> bool {
    vhodny_rezim(r) || (doska_4k && (vhodny_rezim_4k(r) || vhodny_rezim_siroky(r)))
}

/// H49: zvládne doska 4K (3840 × 2160) na výstupe HDMI? Podľa `/proc/device-tree/compatible` (zoznam oddelený
/// nulami) – len dosky s HDMI 2.0 a obvodom obrazu, ktorý 4K60 kreslí:
/// - Amlogic **S905X3** (`amlogic,sm1` – X96 Max Plus, Odroid C4) a rodina G12 (`amlogic,g12a` S905X2/D2,
///   `amlogic,g12b` S922X) – rovnaký obvod obrazu (VPU) a HDMI 2.0;
/// - Raspberry Pi **4, 400, CM4** (`brcm,bcm2711` – HDMI0 až 4K60, HDMI1 4K30) a **5, 500, CM5** (`brcm,bcm2712`).
///
/// Nie: RPi 3 B+ a staršie (BCM2837/2836/2835 – výstup HDMI najviac 162 MHz, 1080p60), Allwinner a neznáme dosky.
/// Ktoré obnovovanie 4K naozaj ide, rozhodne zoznam režimov konektora (ovládač jadra v ňom nechá len zvládnuteľné).
pub fn doska_4k(compatible: &[u8]) -> bool {
    const DOSKY_4K: [&[u8]; 5] =
        [b"amlogic,sm1", b"amlogic,g12a", b"amlogic,g12b", b"brcm,bcm2711", b"brcm,bcm2712"];
    compatible.split(|&b| b == 0).any(|c| DOSKY_4K.contains(&c))
}

/// H49: ako sa kreslí rozhranie TV v danom režime – snímka KMS a mierka kreslenia obrazoviek C (obrazovky sú
/// v bodoch 1920 × 1080).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rozhranie {
    pub kreslenie: Kreslenie,
    /// mierka kreslenia (1 = 1920 × 1080, 2 = 4K natívne, 2/3 = 720p)
    pub mierka: f32,
    /// snímka je menšia ako režim – zväčší ju obvod obrazu (rovina KMS)
    pub zvacsene: bool,
}

impl Rozhranie {
    /// Veľkosť jednej snímky v bajtoch (32 bitov na bod).
    pub fn bajtov(&self) -> usize {
        self.kreslenie.sirka as usize * self.kreslenie.vyska as usize * (self.kreslenie.bitov as usize / 8)
    }

    /// Do záznamu: „1920×1080 zväčšené na 3840×2160 (Úsporná) · snímka 8,3 MB“.
    pub fn popis(&self, r: &Rezim) -> String {
        let mb = format!("{:.1}", self.bajtov() as f64 / 1e6).replace('.', ",");
        let (w, h) = (self.kreslenie.sirka, self.kreslenie.vyska);
        if self.zvacsene {
            format!("rozhranie {w}×{h} zväčšené rovinou na {}×{} · snímka {mb} MB", r.sirka, r.vyska)
        } else if self.mierka > 1.0 {
            // H49: podklady Domova (H27), kusy obrazu (H36) a podklad Počasia v RAM rastú rovnako (mierka²)
            let k = self.mierka * self.mierka;
            format!(
                "rozhranie {w}×{h} (mierka {:.2}) · snímka {mb} MB – {k:.0}× bodov oproti 1080p (aj podklady H27/H36 a Počasia)",
                self.mierka
            )
        } else {
            format!("rozhranie {w}×{h} (mierka {:.2}) · snímka {mb} MB", self.mierka)
        }
    }
}

/// H49: rozhranie pre režim `r` a voľbu ostrosti. Nad 1080 riadkov (4K) a pri voľbe Úsporná snímka s výškou 1080
/// a rovnakým pomerom strán (3840 × 2160 → 1920 × 1080, mierka 1) – zväčší ju obvod obrazu; inak snímka v plnom
/// rozlíšení režimu a mierka výška / 1080. Vždy 32 bitov (obrazovky C kreslia XRGB8888).
/// **H445:** úsporná snímka z jediného miesta ([`Kreslenie::rozhrania_domova`]) – tú istú kreslí KLÍČ pre obrazovku
/// štartu pred Domovom (`kms::poradie_kreslenia`), aby sa obraz pri prevzatí nezmenil.
pub fn rozhranie(r: &Rezim, ostrost: OstrostRozhrania) -> Rozhranie {
    let kreslenie = match ostrost {
        OstrostRozhrania::Usporna => Kreslenie::rozhrania_domova(r),
        OstrostRozhrania::Ostra => Kreslenie::povodne(r),
    };
    let zvacsene = kreslenie.vyska < r.vyska as u32;
    Rozhranie { kreslenie, mierka: if zvacsene { 1.0 } else { kreslenie.vyska as f32 / 1080.0 }, zvacsene }
}

/// H49: poradie pokusov o nastavenie režimu – najprv podľa voľby; keď je rozhranie zväčšené a ovládač zväčšenie
/// roviny nedovolí (skúška nanečisto zlyhá), natívne v plnom rozlíšení (mierka 2 – obrazovky C to vedia).
pub fn poradie_rozhrania(r: &Rezim, ostrost: OstrostRozhrania) -> Vec<Rozhranie> {
    let prve = rozhranie(r, ostrost);
    let mut v = vec![prve];
    if prve.zvacsene {
        v.push(rozhranie(r, OstrostRozhrania::Ostra));
    }
    v
}

/// Zoznam režimov pre obrazovku Nastavenia a poradie každého v zozname KMS.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoznamRezimov {
    pub rezimy: Vec<RezimObrazu>,
    /// poradie v `Kms::rezimy()` pre každý riadok
    pub kms: Vec<usize>,
    /// aktuálny režim v `rezimy`
    pub aktualny: usize,
}

/// Režimy televízora → zoznam na výber: [`vhodny`] (H49: 4K len pri `doska_4k`), bez opakovaní (rovnaké rozmery
/// a obnovovanie), od najväčšieho rozlíšenia a najvyššieho obnovovania. Aktuálny režim je v zozname vždy (aj keby
/// nebol vhodný). Odporúčaný je preferovaný režim televízora (prvý podrobný časovač EDID), ak je do Full HD; ak nie
/// (4K televízor – chladný systém odporúča Full HD aj pri 4K na výber), odporúčaný je režim, ktorý KLÍČ vyberá pre
/// Domov sám (`kms::vyber_rezim_domov`).
pub fn zoznam_rezimov(rezimy: &[Rezim], aktualny: usize, doska_4k: bool) -> ZoznamRezimov {
    let siroky = siroky_televizor(rezimy);
    let mut vybrane: Vec<usize> = Vec::new();
    for (i, r) in rezimy.iter().enumerate() {
        if !(vhodny_pre(r, doska_4k, siroky) || i == aktualny) {
            continue;
        }
        let rovnaky = vybrane.iter().position(|&j| {
            let s = &rezimy[j];
            (s.sirka, s.vyska, obnovovanie_mhz(s)) == (r.sirka, r.vyska, obnovovanie_mhz(r))
        });
        match rovnaky {
            // aktuálny (alebo preferovaný) má prednosť pred rovnakým režimom s iným časovaním
            Some(p) if i == aktualny || (r.preferovany && vybrane[p] != aktualny) => vybrane[p] = i,
            Some(_) => {}
            None => vybrane.push(i),
        }
    }
    vybrane.sort_by(|&a, &b| {
        let (x, y) = (&rezimy[a], &rezimy[b]);
        (y.vyska, y.sirka, obnovovanie_mhz(y)).cmp(&(x.vyska, x.sirka, obnovovanie_mhz(x)))
    });
    let preferovany = vybrane.iter().position(|&i| rezimy[i].preferovany && vhodny_rezim(&rezimy[i]));
    let odporucany = preferovany.or_else(|| {
        let d = crate::kms::vyber_rezim_domov(rezimy)?;
        vybrane.iter().position(|&i| i == d)
    });
    ZoznamRezimov {
        rezimy: vybrane
            .iter()
            .enumerate()
            .map(|(p, &i)| RezimObrazu {
                sirka: rezimy[i].sirka,
                vyska: rezimy[i].vyska,
                obnovovanie_mhz: obnovovanie_mhz(&rezimy[i]),
                odporucany: Some(p) == odporucany,
            })
            .collect(),
        aktualny: vybrane.iter().position(|&i| i == aktualny).unwrap_or(0),
        kms: vybrane,
    }
}

/// Uložený režim v zozname televízora: rovnaké rozmery, obnovovanie najviac o 0,05 Hz iné (najbližšie), len
/// [`vhodny`] (ručne prepísaná karta nespustí prekladaný režim ani 4K na doske, ktorá ho nezvládne – H49; H130 ani
/// 21 : 9 na televízore 16 : 9).
pub fn vyber_ulozeny(rezimy: &[Rezim], u: &UlozenyRezim, doska_4k: bool) -> Option<usize> {
    let siroky = siroky_televizor(rezimy);
    rezimy
        .iter()
        .enumerate()
        .filter(|(_, r)| vhodny_pre(r, doska_4k, siroky) && r.sirka == u.sirka && r.vyska == u.vyska)
        .map(|(i, r)| (i, obnovovanie_mhz(r).abs_diff(u.obnovovanie_mhz)))
        .filter(|(_, d)| *d <= 50)
        .min_by_key(|(_, d)| *d)
        .map(|(i, _)| i)
}

// ---------------------------------------------------------------------------------------------------------------
// potvrdenie nového režimu
// ---------------------------------------------------------------------------------------------------------------

/// Lehota potvrdenia nového režimu – čistý časovač (čas zvonku, skúšky s falošným časom). Okno „Ponechať toto
/// rozlíšenie?“ kreslí a klávesy spracuje obrazovka C (`UdalostSystemu::PotvrdRezim`, zameranie na **Vrátiť** –
/// OK naslepo pri čiernej obrazovke režim vráti); hostiteľ posiela zostávajúce sekundy a pri vypršaní vráti režim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PotvrdenieRezimu {
    /// pôvodný a nový režim (poradie v zozname KMS)
    pub povodny: usize,
    pub novy: usize,
    termin: Instant,
}

impl PotvrdenieRezimu {
    pub fn nove(povodny: usize, novy: usize, teraz: Instant) -> PotvrdenieRezimu {
        PotvrdenieRezimu { povodny, novy, termin: teraz + LEHOTA_POTVRDENIA }
    }

    /// Lehota uplynula – vrátiť pôvodný režim.
    pub fn vyprsalo(&self, teraz: Instant) -> bool {
        teraz >= self.termin
    }

    /// Zostávajúce celé sekundy (zaokrúhlené nahor – 15 hneď po otvorení, 0 po lehote).
    pub fn zostava_s(&self, teraz: Instant) -> u32 {
        let d = self.termin.saturating_duration_since(teraz);
        (d.as_millis().div_ceil(1000)) as u32
    }

    /// Najbližší okamih, keď sa zmení počet zostávajúcich sekúnd (alebo uplynie lehota).
    pub fn dalsi_tik(&self, teraz: Instant) -> Instant {
        let s = self.zostava_s(teraz);
        self.termin - Duration::from_secs(u64::from(s.saturating_sub(1)))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// sieť, teplota, krabička, výstupy zvuku
// ---------------------------------------------------------------------------------------------------------------

/// Pripojenie a rozhranie, ktoré ho nesie.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StavSiete {
    pub pripojenie: Pripojenie,
    pub rozhranie: Option<String>,
}

fn citaj_text(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|t| t.trim().to_string())
}

/// Sieť zo `sys/class/net` (koreň `koren` – na krabičke `/`): skutočné karty (majú `device`), káblová so spojením
/// (`carrier` = 1) má prednosť – rýchlosť zo `speed` (jadro dá −1 bez spojenia); inak bezdrôtová so spojením
/// (`carrier` = 1 alebo `operstate` = up) – sila signálu z `proc/net/wireless`, meno siete `wifi` zo `SKLENIK.TXT`.
pub fn stav_siete(koren: &Path, wifi: Option<&str>) -> StavSiete {
    let net = koren.join("sys/class/net");
    let mut mena: Vec<String> = std::fs::read_dir(&net)
        .into_iter()
        .flatten()
        .flatten()
        .map(|z| z.file_name().to_string_lossy().into_owned())
        .filter(|m| m != "lo" && net.join(m).join("device").exists())
        .collect();
    mena.sort();
    let spojene = |m: &str| {
        let r = net.join(m);
        citaj_text(&r.join("carrier")).as_deref() == Some("1")
            || citaj_text(&r.join("operstate")).as_deref() == Some("up")
    };
    let bezdrotove = |m: &str| net.join(m).join("wireless").exists() || net.join(m).join("phy80211").exists();
    if let Some(m) = mena
        .iter()
        .find(|m| !bezdrotove(m) && citaj_text(&net.join(m).join("carrier")).as_deref() == Some("1"))
    {
        let rychlost_mbit = citaj_text(&net.join(m).join("speed"))
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|&s| s > 0)
            .map(|s| s.min(u32::MAX as i64) as u32);
        return StavSiete { pripojenie: Pripojenie::Ethernet { rychlost_mbit }, rozhranie: Some(m.clone()) };
    }
    if let Some(m) = mena.iter().find(|m| bezdrotove(m) && spojene(m)) {
        let signal = citaj_text(&koren.join("proc/net/wireless")).and_then(|t| signal_wifi(&t, m));
        let siet = wifi.map(|s| s.chars().filter(|c| !c.is_control()).take(64).collect()).unwrap_or_default();
        return StavSiete { pripojenie: Pripojenie::Wifi { siet, signal }, rozhranie: Some(m.clone()) };
    }
    StavSiete::default()
}

/// Sila signálu (0–100 %) z `/proc/net/wireless`: kvalita spojenia (3. stĺpec, „link“) z 70 (stupnica ovládačov
/// Wi-Fi v jadre – `iw_quality`, max 70).
pub fn signal_wifi(proc_wireless: &str, rozhranie: &str) -> Option<u8> {
    proc_wireless.lines().find_map(|r| {
        let (meno, zvysok) = r.trim().split_once(':')?;
        if meno.trim() != rozhranie {
            return None;
        }
        let kvalita: f64 = zvysok.split_whitespace().nth(1)?.trim_end_matches('.').parse().ok()?;
        Some((kvalita.max(0.0) * 100.0 / 70.0).round().min(100.0) as u8)
    })
}

/// Adresa IPv4 rozhrania (`SIOCGIFADDR` na schránke UDP – nič sa neposiela); bez adresy `None`.
pub fn adresa_ipv4(rozhranie: &str) -> Option<std::net::Ipv4Addr> {
    use std::os::fd::AsRawFd;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Ifreq {
        meno: [u8; 16],
        rodina: u16,
        port: u16,
        adresa: [u8; 4],
        zvysok: [u8; 16],
    }
    const SIOCGIFADDR: std::ffi::c_ulong = 0x8915;
    if rozhranie.is_empty() || rozhranie.len() >= 16 {
        return None;
    }
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    let mut r = Ifreq { meno: [0; 16], rodina: 0, port: 0, adresa: [0; 4], zvysok: [0; 16] };
    r.meno[..rozhranie.len()].copy_from_slice(rozhranie.as_bytes());
    crate::sys::ioctl_struct(s.as_raw_fd(), SIOCGIFADDR, &mut r).ok()?;
    // AF_INET = 2
    (r.rodina == 2 && r.adresa != [0; 4]).then(|| std::net::Ipv4Addr::from(r.adresa))
}

/// Teplota procesora (°C) z `sys/class/thermal/thermal_zone0/temp` (tisíciny °C).
pub fn teplota(koren: &Path) -> Option<f32> {
    citaj_text(&koren.join("sys/class/thermal/thermal_zone0/temp"))?.parse::<f32>().ok().map(|m| m / 1000.0)
}

/// Krabička na obrazovke: model dosky z `/proc/device-tree/model` (bez nuly a riadiacich znakov, najviac 48
/// znakov). Číslo krabičky pozná len zberač (HERBÁR), MAC ani meno zariadenia sa neukazujú.
pub fn krabicka(model: &str) -> String {
    model.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(48).collect()
}

/// Druh výstupu podľa mena karty ALSA: `hdmi` → HDMI; `headphone`, `analog`, `jack` → analógový; `spdif`,
/// `iec958`, `optic` → optický; ostatné (Amlogic `axg-sound-card` – cesta do HDMI, R230) → HDMI.
pub fn druh_vystupu(meno_karty: &str) -> DruhVystupu {
    let m = meno_karty.to_ascii_lowercase();
    if m.contains("hdmi") {
        DruhVystupu::Hdmi
    } else if ["headphone", "analog", "jack"].iter().any(|x| m.contains(x)) {
        DruhVystupu::Analogovy
    } else if ["spdif", "iec958", "optic"].iter().any(|x| m.contains(x)) {
        DruhVystupu::Opticky
    } else {
        DruhVystupu::Hdmi
    }
}

/// Výstupy zvuku z kariet ALSA (`zvuk::zariadenia()` – (súbor PCM, meno karty)): jedna položka na kartu, port HDMI
/// bez televízora sa vynechá (`pripojeny` = false); pri HDMI meno televízora z EDID. Vráti výstupy a mená kariet.
pub fn vystupy_zvuku(
    zariadenia: &[(String, String)],
    televizor: Option<&str>,
    pripojeny: impl Fn(&str) -> bool,
) -> (Vec<VystupZvuku>, Vec<String>) {
    let mut karty: Vec<String> = Vec::new();
    for (_, meno) in zariadenia {
        if platne_meno_karty(meno) && !karty.contains(meno) && pripojeny(meno) {
            karty.push(meno.clone());
        }
    }
    let vystupy = karty
        .iter()
        .map(|k| {
            let druh = druh_vystupu(k);
            let meno = match (druh, televizor) {
                (DruhVystupu::Hdmi, Some(tv)) => tv.to_string(),
                _ => String::new(),
            };
            VystupZvuku { druh, meno }
        })
        .collect();
    (vystupy, karty)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn rezim(sirka: u16, vyska: u16, obnova: f64, preferovany: bool) -> Rezim {
        Rezim { sirka, vyska, obnova, takt_khz: 148_500, prekladany: false, preferovany }
    }

    #[test]
    fn text_nastaveni_tam_a_spat() {
        let n = UlozeneNastavenia {
            jazyk: Some(Jazyk::Sk),
            kalendar_mien: Some(KalendarMien::Ziadny),
            velkost_pisma: Some(VelkostPisma::Najvacsie),
            rezim: Some(UlozenyRezim { sirka: 1920, vyska: 1080, obnovovanie_mhz: 59_940 }),
            vystup_zvuku: Some("vc4hdmi0".into()),
            ostrost_4k: Some(OstrostRozhrania::Ostra),
            setric: Some(NastaveniaSetrica {
                druh: DruhSetrica::Album,
                po_min: 15,
                interval_s: 300,
                prelinanie: true,
                hodiny: false,
                // H216: sada striedaných šetričov sa uloží a prečíta tiež
                striedat: orchidea_tv::nastavenia::SadaSetricov(5),
            }),
            vzhlad: Some(VolbaVzhladu::VelkaNoc),
            okraje_tv: Some(OkrajeTv { x: 36, y: 16 }),
            s3_po_starte: Some(false),
            hlasenia_von: Some(false),
            dni_pocasia: Some(5),
            // H420: rozloženia klávesnice
            klavesnica: Some(vec![orchidea_lokalizacia::klavesnica::Rozlozenie::Sk]),
            // H437: abecedná klávesnica, písanie číslicami
            klavesnica_abecedna: Some(true),
            pisanie_prediktivne: Some(true),
            // fronta C bod 6: posledné videné vydanie „Čo je nové“
            novinky: Some("2026-12-25".into()),
        };
        let t = n.text();
        assert!(t.contains("novinky=2026-12-25\n") && n.popis().contains("novinky videné 2026-12-25"), "{t}");
        // H208: okraje TV
        assert!(t.contains("okraje_tv=36,16\n") && n.popis().contains("okraje TV 36,16"), "{t}");
        // H174, H201: vzhľad podľa obdobia
        assert!(t.contains("vzhlad_obdobia=velka_noc\n") && n.popis().contains("vzhľad velka_noc"), "{t}");
        assert!(!t.contains("vianocny_vzhlad"), "{t}");
        assert!(t.contains("setric_druh=album\n") && t.contains("setric_interval_s=300\n"), "{t}");
        assert!(t.contains("setric_prelinanie=ano\n") && t.contains("setric_hodiny=nie\n"), "{t}");
        assert!(t.contains("rezim=1920x1080@59940\n") && t.contains("velkost_pisma=najvacsie\n"), "{t}");
        assert!(t.contains("ostrost_4k=ostra\n") && n.popis().contains("ostrosť 4K ostra"), "{t}");
        assert_eq!(UlozeneNastavenia::z_textu(&t), n);
        // nič uložené = len hlavička
        assert_eq!(UlozeneNastavenia::default().text().lines().count(), 1);
        assert_eq!(
            UlozeneNastavenia::z_textu(&UlozeneNastavenia::default().text()),
            UlozeneNastavenia::default()
        );
        assert!(n.popis().contains("režim 1920x1080@59940") && !n.popis().contains("192.168"));
    }

    /// **H208:** okraje TV na karte a z textu (telefón, PC, súbor): `auto` = podľa EDID, `x,y`, zlá hodnota
    /// ostane neuložená (ostatné voľby áno).
    #[test]
    fn h208_okraje_tv_na_karte_a_z_textu() {
        let z = |t: &str| UlozeneNastavenia::z_textu(t).okraje_tv;
        assert_eq!(z("okraje_tv=40,24\n"), Some(OkrajeTv { x: 40, y: 24 }));
        assert_eq!(z("okraje_tv= 41 x 25 \n"), Some(OkrajeTv { x: 40, y: 24 }));
        assert_eq!(z("okraje_tv=auto\n"), None);
        assert_eq!(z("okraje_tv=500,10\njazyk=cs\n"), None);
        assert_eq!(UlozeneNastavenia::z_textu("okraje_tv=500,10\njazyk=cs\n").jazyk, Some(Jazyk::Cs));
        for t in ["auto", "Automaticky", "automatic", "", " EDID ", "0"] {
            assert_eq!(okraje_z_textu(t), Some(None), "{t}");
        }
        assert_eq!(okraje_z_textu("36,16"), Some(Some(OkrajeTv { x: 36, y: 16 })));
        // d4 kontroly H211: 0 = automaticky (ako kláves 0 v kalibrácii), 0,0 = bez okrajov
        assert_eq!(okraje_z_textu("0"), Some(None));
        assert_eq!(okraje_z_textu("0,0"), Some(Some(OkrajeTv::ZIADNE)));
        assert_eq!(okraje_z_textu("40"), Some(Some(OkrajeTv { x: 40, y: 40 })));
        for t in ["niekedy", "36,16,1", "-4,0", "200,0"] {
            assert_eq!(okraje_z_textu(t), None, "{t}");
        }
        // nič uložené = kľúč sa nezapíše (automaticky)
        assert!(!UlozeneNastavenia::default().text().contains("okraje_tv"));
    }

    /// **H208 (d7 kontroly H211):** prehrávač – stupnica OSD a titulkov z premennej `KLIC_OKRAJE_TV`.
    #[test]
    fn h208_stupnica_prehravaca_z_premennej() {
        assert_eq!(stupnica_z_premennej(None), StupnicaTv::REFERENCNA);
        assert_eq!(stupnica_z_premennej(Some("40,24")).okraje, OkrajeTv { x: 40, y: 24 });
        assert_eq!(stupnica_z_premennej(Some("40,24")).akcia_y(), StupnicaTv::REFERENCNA.akcia_y() + 24.0);
        assert_eq!(stupnica_z_premennej(Some("veľa")).okraje, OkrajeTv::ZIADNE);
        assert_eq!(
            stupnica_z_premennej(Some(&OkrajeTv { x: 36, y: 16 }.kod())).okraje,
            OkrajeTv { x: 36, y: 16 }
        );
    }

    /// H201: stará voľba H174 (`vianocny_vzhlad=`) sa prevedie – vždy = Vianoce, nikdy = Bežný, automaticky ostane;
    /// nová (`vzhlad_obdobia=`) má prednosť v ľubovoľnom poradí; zápis už len nová.
    #[test]
    fn h201_stara_volba_vianoc_sa_prevedie() {
        let z = |t: &str| UlozeneNastavenia::z_textu(t).vzhlad;
        assert_eq!(z("vianocny_vzhlad=vzdy\n"), Some(VolbaVzhladu::Vianoce));
        assert_eq!(z("vianocny_vzhlad=nikdy\n"), Some(VolbaVzhladu::Bezny));
        assert_eq!(z("vianocny_vzhlad=automaticky\n"), Some(VolbaVzhladu::Automaticky));
        assert_eq!(z("vzhlad_obdobia=jar\nvianocny_vzhlad=vzdy\n"), Some(VolbaVzhladu::Jar));
        assert_eq!(z("vianocny_vzhlad=vzdy\nvzhlad_obdobia=leto\n"), Some(VolbaVzhladu::Leto));
        assert_eq!(z("vianocny_vzhlad=niekedy\n"), None);
        let n = UlozeneNastavenia::z_textu("jazyk=sk\nvianocny_vzhlad=nikdy\n");
        assert!(
            n.text().contains("vzhlad_obdobia=bezny\n") && !n.text().contains("vianocny"),
            "{}",
            n.text()
        );
    }

    #[test]
    fn zla_hodnota_neplati_ostatne_ostanu() {
        let n = UlozeneNastavenia::z_textu(
            "# x\njazyk=de\nkalendar_mien=sk\nvelkost_pisma=obrovske\nrezim=1920x@50\nvystup_zvuku=a b\nostrost_4k=rozmazana\n\
             vianocny_vzhlad=niekedy\nvzhlad_obdobia=niekedy\nneznamy=1\nbez rovnitka\n",
        );
        assert_eq!(
            n,
            UlozeneNastavenia {
                kalendar_mien: Some(KalendarMien::SlovenskePrednostne),
                ..Default::default()
            }
        );
        assert_eq!(UlozeneNastavenia::z_textu(" jazyk = EN \n").jazyk, Some(Jazyk::En));
        assert_eq!(UlozenyRezim::z_textu("0x1080@50000"), None);
        assert_eq!(UlozenyRezim::z_textu("1280x720@50000").map(|r| r.vyska), Some(720));
    }

    /// Fronta C bod 6: id vydania „Čo je nové“ len `RRRR-MM-DD`; iné ako neuložené (ostatné voľby ostanú).
    #[test]
    fn c6_novinky_na_karte() {
        assert_eq!(UlozeneNastavenia::z_textu("novinky=2026-12-25\n").novinky.as_deref(), Some("2026-12-25"));
        let n = UlozeneNastavenia { novinky: Some("2026-12-26 07:57".into()), ..Default::default() };
        assert!(n.text().contains("novinky=2026-12-26 07:57\n"), "dátum a čas vydania");
        assert_eq!(UlozeneNastavenia::z_textu(&n.text()).novinky.as_deref(), Some("2026-12-26 07:57"));
        for zle in ["2026-1-25", "2026/12/25", "x", "", "2026-12-25x", "20261225--", "2026-12-26 24:00"] {
            let n = UlozeneNastavenia::z_textu(&format!("novinky={zle}\ndni_pocasia=5\n"));
            assert_eq!((n.novinky, n.dni_pocasia), (None, Some(5)), "{zle}");
        }
    }

    /// H89: voľby šetriča – kódy na karte, texty z telefónu a súboru (cs, sk, en), len voľby obrazovky.
    #[test]
    fn h89_setric_volby_z_textu() {
        assert_eq!(druh_setrica_z_textu("Rodinný album"), Some(DruhSetrica::Album));
        assert_eq!(druh_setrica_z_textu("family ALBUM"), Some(DruhSetrica::Album));
        assert_eq!(druh_setrica_z_textu("Nočná orchidea"), Some(DruhSetrica::NocnaOrchidea));
        assert_eq!(druh_setrica_z_textu("Noční orchidej"), Some(DruhSetrica::NocnaOrchidea));
        // H173: čierna obrazovka
        assert_eq!(druh_setrica_z_textu("cierna"), Some(DruhSetrica::Cierna));
        assert_eq!(druh_setrica_z_textu("Čierna obrazovka"), Some(DruhSetrica::Cierna));
        assert_eq!(druh_setrica_z_textu("Černá obrazovka"), Some(DruhSetrica::Cierna));
        assert_eq!(druh_setrica_z_textu("black screen"), Some(DruhSetrica::Cierna));
        assert_eq!(druh_setrica_z_textu("modrá"), None);
        assert_eq!(po_min_z_textu("10"), Some(10));
        assert_eq!(po_min_z_textu(" 30 min "), Some(30));
        assert_eq!(po_min_z_textu("1 h"), Some(60));
        assert_eq!(po_min_z_textu("7"), None, "len voľby obrazovky");
        // H173: aj 1 a 3 min (šetrič sa dá vyskúšať)
        assert_eq!((po_min_z_textu("1"), po_min_z_textu("3 min")), (Some(1), Some(3)));
        assert_eq!(interval_z_textu("30 s"), Some(30));
        assert_eq!(interval_z_textu("5 min"), Some(300));
        assert_eq!(interval_z_textu("900"), Some(900));
        assert_eq!(interval_z_textu("45"), None);
        assert_eq!(interval_z_textu("x"), None);
        assert_eq!(ano_nie_z_textu("Áno"), Some(true));
        assert_eq!(ano_nie_z_textu("vypnuté"), Some(false));
        assert_eq!(ano_nie_z_textu("off"), Some(false));
        assert_eq!(ano_nie_z_textu("možno"), None);
        // na karte: neplatná hodnota jedného kľúča – ostatné voľby šetriča ostanú
        let n = UlozeneNastavenia::z_textu("setric_druh=album\nsetric_po_min=7\nsetric_hodiny=nie\n");
        let s = n.setric.unwrap();
        assert_eq!((s.druh, s.po_min, s.hodiny), (DruhSetrica::Album, 10, false));
        assert!(n.popis().contains("šetrič album po 10 min"), "{}", n.popis());
        assert_eq!(UlozeneNastavenia::z_textu("setric_po_min=7\n").setric, None, "nič platné = neuložené");
    }

    /// **H238 (vlastník 11. 12.: „Filmy … nechaj ho ako defaultný a defaultne nech sú tam aj hodiny, dátum
    /// a názov“):** nová karta aj stará bez nastavení šetriča – Filmy s hodinami (pri filme aj dátum a názov); voľba
    /// uložená na karte (aj Nočná orchidea) ostáva, chýbajúci druh pri iných voľbách šetriča = Filmy.
    #[test]
    fn h238_predvoleny_setric_filmy() {
        let n = UlozeneNastavenia::z_textu("# ORCHIDEA nastavenia TV\njazyk=cs\n");
        let s = n.setric.unwrap_or_default();
        assert_eq!((s.druh, s.hodiny), (DruhSetrica::FilmyS3, true));
        let n = UlozeneNastavenia::z_textu("setric_druh=nocna\nsetric_hodiny=nie\n").setric.unwrap();
        assert_eq!((n.druh, n.hodiny), (DruhSetrica::NocnaOrchidea, false), "voľba vlastníka ostáva");
        let n = UlozeneNastavenia::z_textu("setric_po_min=5\n").setric.unwrap();
        assert_eq!((n.druh, n.po_min, n.hodiny), (DruhSetrica::FilmyS3, 5, true));
    }

    /// **H191 (krok 1 návrhu H185):** riadok „Na obrázku“ na TV (hodiny a prelínanie v jednom riadku) **bez
    /// prevodu**: slot napísaný staršou verziou (dva kľúče `setric_prelinanie`, `setric_hodiny`) sa prečíta ako jedna
    /// zo štyroch volieb a nová verzia píše tie isté dva kľúče (žiadny nový) – staršia verzia po návrate späť, telefón,
    /// PC aj `API-TOKENY.TXT` si rozumejú v oboch smeroch.
    #[test]
    fn h191_na_obrazku_bez_prevodu_kluce_ostavaju() {
        use orchidea_tv::nastavenia::SETRIC_NA_OBRAZKU;
        for (i, &(hodiny, prelinanie)) in SETRIC_NA_OBRAZKU.iter().enumerate() {
            // presne tak, ako slot zapísala verzia pred H191
            let stary = format!(
                "# ORCHIDEA nastavenia TV\nsetric_druh=album\nsetric_po_min=10\nsetric_interval_s=30\n\
                 setric_prelinanie={}\nsetric_hodiny={}\n",
                kod_ano_nie(prelinanie),
                kod_ano_nie(hodiny)
            );
            let n = UlozeneNastavenia::z_textu(&stary);
            let s = n.setric.expect("šetrič");
            assert_eq!((s.hodiny, s.prelinanie, s.na_obrazku()), (hodiny, prelinanie, i));
            let t = n.text();
            let kluce: Vec<&str> =
                t.lines().filter(|r| r.starts_with("setric_")).filter_map(|r| r.split('=').next()).collect();
            // H216: navyše len sada striedaných šetričov (`setric_striedat`)
            assert_eq!(
                kluce,
                [
                    "setric_druh",
                    "setric_po_min",
                    "setric_interval_s",
                    "setric_prelinanie",
                    "setric_hodiny",
                    "setric_striedat"
                ]
            );
            assert_eq!(UlozeneNastavenia::z_textu(&t), n);
            // z telefónu, PC a súboru tie isté kľúče
            let mut z = NastaveniaSetrica::default();
            assert!(zmen_setric(&mut z, "setric_hodiny", kod_ano_nie(hodiny)));
            assert!(zmen_setric(&mut z, "setric_prelinanie", if prelinanie { "áno" } else { "vypnuté" }));
            assert_eq!(z.na_obrazku(), i);
        }
    }

    /// **H216:** nové druhy (`s3`, `striedat`), dlhé intervaly a sada striedaných šetričov – z karty, telefónu, PC
    /// aj `API-TOKENY.TXT` (po slovensky, česky, anglicky, s jednotkami); neplatné (jeden druh, Čierna v sade,
    /// interval mimo volieb) sa neprijme – ostatné voľby ostanú. Zápis a čítanie späť sú totožné.
    #[test]
    fn h216_filmy_striedanie_intervaly_z_textu() {
        use orchidea_tv::nastavenia::{SETRIC_INTERVAL_S, SETRIC_STRIEDAT, SadaSetricov};
        for (t, d) in [
            ("s3", DruhSetrica::FilmyS3),
            ("Filmy zo servera médií", DruhSetrica::FilmyS3),
            ("Filmy z Kinovne", DruhSetrica::FilmyS3),
            ("films", DruhSetrica::FilmyS3),
            ("striedat", DruhSetrica::Striedat),
            ("Střídat spořiče", DruhSetrica::Striedat),
            ("rotate", DruhSetrica::Striedat),
            ("album", DruhSetrica::Album),
            ("cierna", DruhSetrica::Cierna),
            // H240: fotky z voľných zdrojov
            ("slovensko", DruhSetrica::FotkySlovensko),
            ("Fotky – Slovensko", DruhSetrica::FotkySlovensko),
            ("Photos – Slovakia", DruhSetrica::FotkySlovensko),
            ("zem", DruhSetrica::FotkyZem),
            ("Fotky – Země z vesmíru", DruhSetrica::FotkyZem),
            ("Earth from space", DruhSetrica::FotkyZem),
            // H241: umenie
            ("maliarstvo", DruhSetrica::SvetoveMaliarstvo),
            ("Světové malířství", DruhSetrica::SvetoveMaliarstvo),
            ("World painting", DruhSetrica::SvetoveMaliarstvo),
            ("umenie", DruhSetrica::SlovenskeUmenie),
            ("Slovenské umenie", DruhSetrica::SlovenskeUmenie),
            ("Slovenské umění", DruhSetrica::SlovenskeUmenie),
            ("Slovak art", DruhSetrica::SlovenskeUmenie),
        ] {
            assert_eq!(druh_setrica_z_textu(t), Some(d), "{t}");
        }
        for d in orchidea_tv::nastavenia::DruhSetrica::VSETKY {
            assert_eq!(druh_setrica_z_textu(kod_druhu_setrica(d)), Some(d));
        }
        for (t, s) in
            [("2 h", 7_200), ("6h", 21_600), ("12 hodín", 43_200), ("1 deň", 86_400), ("1 týždeň", 604_800)]
        {
            assert_eq!(interval_z_textu(t), Some(s), "{t}");
        }
        assert_eq!(interval_z_textu("1 týden"), Some(604_800));
        assert_eq!(interval_z_textu("Automaticky podľa obdobia"), Some(SETRIC_INTERVAL_OBDOBIE));
        assert_eq!(interval_z_textu(&kod_intervalu(SETRIC_INTERVAL_OBDOBIE)), Some(SETRIC_INTERVAL_OBDOBIE));
        assert_eq!(interval_z_textu("3 h"), None, "len voľby obrazovky");
        for i in SETRIC_INTERVAL_S {
            assert_eq!(interval_z_textu(&kod_intervalu(i)), Some(i));
        }
        for s in SETRIC_STRIEDAT {
            assert_eq!(sada_setricov_z_textu(&kod_sady_setricov(s)), Some(s));
        }
        // H240: predvolená sada aj s fotkami
        assert_eq!(kod_sady_setricov(SadaSetricov::VSETKY), "nocna,album,s3,slovensko,zem,maliarstvo,umenie");
        assert_eq!(sada_setricov_z_textu("slovensko, zem"), Some(SadaSetricov(24)));
        assert_eq!(sada_setricov_z_textu("Orchidea · Filmy"), Some(SadaSetricov(5)));
        assert_eq!(sada_setricov_z_textu("album, s3"), Some(SadaSetricov(6)));
        for zle in ["album", "album,cierna", "nocna,striedat", "", "nocna,nieco"] {
            assert_eq!(sada_setricov_z_textu(zle), None, "{zle}");
        }
        let n = UlozeneNastavenia::z_textu(
            "setric_druh=striedat\nsetric_interval_s=1 týždeň\nsetric_striedat=album,s3\nsetric_po_min=3\n",
        );
        let s = n.setric.expect("šetrič");
        assert_eq!(
            (s.druh, s.interval_s, s.striedat, s.po_min),
            (DruhSetrica::Striedat, 604_800, SadaSetricov(6), 3)
        );
        assert_eq!(UlozeneNastavenia::z_textu(&n.text()), n);
        // neplatná sada – len ten kľúč neplatí
        let n = UlozeneNastavenia::z_textu("setric_druh=s3\nsetric_striedat=album\n");
        assert_eq!(
            n.setric.map(|s| (s.druh, s.striedat)),
            Some((DruhSetrica::FilmyS3, SadaSetricov::PREDVOLENA))
        );
    }

    /// H89: šetrič sa uloží do slotu nastavení Domova (ostatné voľby ostanú) a platí hneď v procese.
    #[test]
    fn h89_setric_ulozenie_a_nacitanie() {
        let d = std::env::temp_dir().join(format!("orchidea-h89-setric-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let k = crate::s3::Priecinok(d.clone());
        uloz(&k, &UlozeneNastavenia { jazyk: Some(Jazyk::Sk), ..Default::default() }).unwrap();
        let s = NastaveniaSetrica {
            druh: DruhSetrica::Album,
            po_min: 5,
            interval_s: 60,
            prelinanie: true,
            hodiny: true,
            ..NastaveniaSetrica::default()
        };
        uloz_setric(&k, s).unwrap();
        let n = citaj(&k).unwrap();
        assert_eq!((n.jazyk, n.setric), (Some(Jazyk::Sk), Some(s)), "jazyk ostal, šetrič uložený");
        // platí hneď v procese (hodnotu môže súbežne meniť skúška API – len že je)
        assert!(setric_ulozeny().is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nastavenia_na_karte_sloty_a_poskodeny_slot() {
        let d = std::env::temp_dir().join(format!("orchidea-domov-nastavenia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let k = crate::s3::Priecinok(d.clone());
        assert_eq!(citaj(&k).unwrap(), UlozeneNastavenia::default(), "nič uložené = predvolené");
        let prve = UlozeneNastavenia { jazyk: Some(Jazyk::Cs), ..Default::default() };
        uloz(&k, &prve).unwrap();
        assert_eq!(citaj(&k).unwrap(), prve);
        let druhe = UlozeneNastavenia { velkost_pisma: Some(VelkostPisma::Vacsie), ..prve.clone() };
        uloz(&k, &druhe).unwrap();
        assert_eq!(citaj(&k).unwrap(), druhe);
        assert!(d.join("nastavenia-1").exists() && d.join("nastavenia-2").exists());
        // výpadok počas zápisu: novší slot (po dvoch zápisoch druhý) poškodený – platí predošlý
        let novsi = "nastavenia-2";
        let mut b = std::fs::read(d.join(novsi)).unwrap();
        let posledny = b.len() - 1;
        b[posledny] ^= 0xFF;
        std::fs::write(d.join(novsi), &b).unwrap();
        assert_eq!(citaj(&k).unwrap(), prve);
        // oba poškodené = predvolené
        std::fs::write(d.join("nastavenia-1"), b"rozbite").unwrap();
        assert_eq!(citaj(&k).unwrap(), UlozeneNastavenia::default());
        // ďalší zápis po poškodení funguje
        uloz(&k, &druhe).unwrap();
        assert_eq!(citaj(&k).unwrap(), druhe);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rezimy_kms_na_vyber_a_odporucany() {
        let mut prekladany = rezim(1920, 1080, 60.0, false);
        prekladany.prekladany = true;
        let rezimy = vec![
            rezim(3840, 2160, 60.0, true), // 0 – preferovaný 4K: nie (chladný systém)
            rezim(1920, 1080, 60.0, false),
            rezim(1920, 1080, 59.94, false),
            rezim(1920, 1080, 50.0, false), // 3 – Domov (vyber_rezim_domov)
            rezim(1920, 1080, 24.0, false), // pomalá odozva: nie
            prekladany,                     // nie
            rezim(1280, 720, 60.0, false),
            rezim(1920, 1080, 60.0, false), // opakovanie
            rezim(720, 576, 50.0, false),   // 4 : 3 a málo riadkov: nie
        ];
        let z = zoznam_rezimov(&rezimy, 3, false);
        let r: Vec<(u16, u32, bool)> =
            z.rezimy.iter().map(|r| (r.vyska, r.obnovovanie_mhz, r.odporucany)).collect();
        assert_eq!(
            r,
            vec![(1080, 60_000, false), (1080, 59_940, false), (1080, 50_000, true), (720, 60_000, false)],
            "4K preferovaný v zozname nie je – odporúčaný je režim Domova"
        );
        assert_eq!(z.kms, vec![1, 2, 3, 6]);
        assert_eq!(z.aktualny, 2);
        // preferovaný Full HD je odporúčaný; aktuálne opakovanie sa vyberie namiesto prvého
        let mut rezimy2 = rezimy.clone();
        rezimy2[0] = rezim(1920, 1080, 60.0, true);
        let z = zoznam_rezimov(&rezimy2, 7, false);
        assert_eq!(z.kms[0], 7, "aktuálny z rovnakých");
        assert_eq!(z.aktualny, 0);
        let z = zoznam_rezimov(&rezimy2, 3, false);
        assert_eq!(z.kms[0], 0, "preferovaný z rovnakých");
        assert!(z.rezimy[0].odporucany && z.rezimy.iter().filter(|r| r.odporucany).count() == 1);
        // aktuálny nevhodný (24 Hz) je v zozname tiež
        let z = zoznam_rezimov(&rezimy, 4, false);
        assert_eq!(z.rezimy[z.aktualny].obnovovanie_mhz, 24_000);
        // uložený režim: najbližšie obnovovanie, 4K ani iný televízor nie
        let u = UlozenyRezim { sirka: 1920, vyska: 1080, obnovovanie_mhz: 59_940 };
        assert_eq!(vyber_ulozeny(&rezimy, &u, false), Some(2));
        assert_eq!(vyber_ulozeny(&rezimy, &UlozenyRezim { obnovovanie_mhz: 59_990, ..u }, false), Some(1));
        assert_eq!(vyber_ulozeny(&rezimy, &UlozenyRezim { obnovovanie_mhz: 55_000, ..u }, false), None);
        assert_eq!(
            vyber_ulozeny(
                &rezimy,
                &UlozenyRezim { sirka: 3840, vyska: 2160, obnovovanie_mhz: 60_000 },
                false
            ),
            None
        );
        assert_eq!(UlozenyRezim::z_rezimu(&rezimy[2]), u);
    }

    /// H49: zoznam režimov konektora (falošný) – 4K televízor na HDMI 2.0 (X96, Odroid, RPi 5) a ten istý
    /// televízor na RPi 4 bez `hdmi_enable_4kp60` (vc4 vyradí režimy nad 340 MHz – zostanú 4K 24 – 30 Hz).
    fn rezimy_4k_televizora(do_30_hz: bool) -> Vec<Rezim> {
        let mut prekladany = rezim(1920, 1080, 50.0, false);
        prekladany.prekladany = true;
        let mut v = vec![
            rezim(3840, 2160, 60.0, true), // preferovaný EDID
            rezim(3840, 2160, 50.0, false),
            rezim(4096, 2160, 60.0, false), // DCI – nie
            rezim(3840, 2160, 30.0, false),
            rezim(3840, 2160, 25.0, false),
            rezim(3840, 2160, 24.0, false),
            rezim(3840, 2160, 23.976, false),
            rezim(1920, 1080, 60.0, false),
            rezim(1920, 1080, 50.0, false),
            prekladany,
            rezim(1280, 720, 50.0, false),
        ];
        if do_30_hz {
            v.retain(|r| !(r.vyska == 2160 && r.obnova > 31.0));
        }
        v
    }

    #[test]
    fn h49_doska_4k_podla_compatible() {
        assert!(doska_4k(b"amediatech,x96-air-gbit\0amlogic,sm1\0"), "X96 Max Plus");
        assert!(doska_4k(b"hardkernel,odroid-c4\0amlogic,sm1\0"), "Odroid C4");
        assert!(doska_4k(b"raspberrypi,4-model-b\0brcm,bcm2711\0"));
        assert!(doska_4k(b"raspberrypi,400\0brcm,bcm2711\0"));
        assert!(doska_4k(b"raspberrypi,5-model-b\0brcm,bcm2712\0"));
        assert!(!doska_4k(b"raspberrypi,3-model-b-plus\0brcm,bcm2837\0"), "RPi 3 B+ najviac 1080p");
        assert!(!doska_4k(b"raspberrypi,model-zero-w\0brcm,bcm2835\0"));
        assert!(!doska_4k(b"xunlong,orangepi-zero2\0allwinner,sun50i-h616\0"));
        assert!(!doska_4k(b""), "neznáma doska");
        assert!(!doska_4k(b"amlogic,sm1x\0"), "len celé meno");
    }

    #[test]
    fn h49_rezimy_4k_podla_dosky_a_konektora() {
        let rezimy = rezimy_4k_televizora(false);
        // X96 / Odroid / RPi 5: 4K 60, 50, 30, 25, 24, 23,976 – nie DCI 4096, nie prekladaný; odporúčaný ostáva
        // Full HD (režim Domova – chladný systém), hoci televízor preferuje 4K60
        let z = zoznam_rezimov(&rezimy, 8, true);
        let r: Vec<(u16, u16, u32, bool)> =
            z.rezimy.iter().map(|r| (r.sirka, r.vyska, r.obnovovanie_mhz, r.odporucany)).collect();
        assert_eq!(
            r,
            vec![
                (3840, 2160, 60_000, false),
                (3840, 2160, 50_000, false),
                (3840, 2160, 30_000, false),
                (3840, 2160, 25_000, false),
                (3840, 2160, 24_000, false),
                (3840, 2160, 23_976, false),
                (1920, 1080, 60_000, false),
                (1920, 1080, 50_000, true),
                (1280, 720, 50_000, false),
            ]
        );
        assert_eq!(z.kms[0], 0);
        assert_eq!(z.rezimy[z.aktualny].obnovovanie_mhz, 50_000);
        // RPi 4 bez hdmi_enable_4kp60: KMS 4K60 nemá – ponúkne sa len to, čo je v zozname konektora
        let z = zoznam_rezimov(&rezimy_4k_televizora(true), 4, true);
        let hz4k: Vec<u32> = z.rezimy.iter().filter(|r| r.vyska == 2160).map(|r| r.obnovovanie_mhz).collect();
        assert_eq!(hz4k, vec![30_000, 25_000, 24_000, 23_976]);
        // RPi 3 B+ (doska bez 4K): žiadne 4K, aj keby ho televízor ponúkal
        let z = zoznam_rezimov(&rezimy, 8, false);
        assert!(z.rezimy.iter().all(|r| r.vyska <= 1080));
        // uložený 4K režim: na doske 4K áno (najbližšie obnovovanie), na doske bez 4K nie
        let u = UlozenyRezim { sirka: 3840, vyska: 2160, obnovovanie_mhz: 30_000 };
        assert_eq!(vyber_ulozeny(&rezimy, &u, true), Some(3));
        assert_eq!(vyber_ulozeny(&rezimy, &u, false), None);
        // televízor na inej doske 4K60 nemá – uložený 4K60 sa nepoužije (Domov ide v režime Domova)
        let u60 = UlozenyRezim { obnovovanie_mhz: 60_000, ..u };
        assert_eq!(vyber_ulozeny(&rezimy_4k_televizora(true), &u60, true), None);
        assert!(
            vhodny_rezim_4k(&rezim(3840, 2160, 23.976, false))
                && !vhodny_rezim_4k(&rezim(3840, 2160, 120.0, false))
        );
    }

    /// H130: režimy 21 : 9 – 2560 × 1080 (49 – 61 Hz) na každej doske, 3440 × 1440 a 3840 × 1600 len na doske 4K;
    /// ponúknu sa len širokému televízoru (preferovaný režim 21 : 9), televízor 16 : 9 s 2560 × 1080 v zozname
    /// ostáva bez zmeny; rozhranie a šírka plochy (2560, 2580, 2592 bodov).
    #[test]
    fn h130_rezimy_21_9() {
        assert!(
            vhodny_rezim(&rezim(2560, 1080, 60.0, false)) && vhodny_rezim(&rezim(2560, 1080, 50.0, false))
        );
        assert!(
            !vhodny_rezim(&rezim(2560, 1080, 30.0, false)) && !vhodny_rezim(&rezim(3440, 1440, 60.0, false))
        );
        assert!(!vhodny_rezim(&rezim(1920, 800, 60.0, false)), "21 : 9 pod 1080 riadkov nie");
        assert!(
            vhodny(&rezim(3440, 1440, 60.0, false), true) && !vhodny(&rezim(3440, 1440, 60.0, false), false)
        );
        assert!(
            vhodny(&rezim(3840, 1600, 24.0, false), true) && !vhodny(&rezim(3840, 1600, 60.0, false), false)
        );
        assert!(!vhodny(&rezim(3840, 1600, 120.0, false), true));
        // široký televízor: natívne 2560 × 1080 – v zozname 2560 × 1080 (odporúčaný) aj 1920 × 1080
        let siroky = vec![
            rezim(2560, 1080, 60.0, true),
            rezim(2560, 1080, 50.0, false),
            rezim(1920, 1080, 60.0, false),
            rezim(1920, 1080, 50.0, false),
            rezim(3840, 1600, 30.0, false),
        ];
        assert!(siroky_televizor(&siroky));
        let z = zoznam_rezimov(&siroky, 3, false);
        let w: Vec<(u16, u16)> = z.rezimy.iter().map(|r| (r.sirka, r.vyska)).collect();
        assert_eq!(w, vec![(2560, 1080), (2560, 1080), (1920, 1080), (1920, 1080)]);
        assert!(z.rezimy[0].odporucany);
        assert_eq!(zoznam_rezimov(&siroky, 3, true).rezimy[0].vyska, 1600);
        let u = UlozenyRezim { sirka: 2560, vyska: 1080, obnovovanie_mhz: 50_000 };
        assert_eq!(vyber_ulozeny(&siroky, &u, false), Some(1));
        // televízor 16 : 9, ktorý 2560 × 1080 tiež ponúka: zoznam ako pred H130, uložený 2560 × 1080 sa nepoužije
        let tv16 = vec![
            rezim(1920, 1080, 60.0, true),
            rezim(1920, 1080, 50.0, false),
            rezim(2560, 1080, 60.0, false),
            rezim(1280, 720, 60.0, false),
        ];
        assert!(!siroky_televizor(&tv16));
        let z = zoznam_rezimov(&tv16, 1, true);
        assert!(z.rezimy.iter().all(|r| r.sirka != 2560), "{:?}", z.rezimy);
        assert_eq!(z.rezimy.len(), 3);
        assert_eq!(vyber_ulozeny(&tv16, &u, true), None);
        // rozhranie a šírka plochy obrazoviek TV
        use orchidea_vzhlad::miery::sirka_plochy;
        let plocha = |r: &Rezim, o| {
            let roz = rozhranie(r, o);
            (roz.kreslenie.sirka, roz.mierka, sirka_plochy(roz.kreslenie.sirka, roz.kreslenie.vyska))
        };
        assert_eq!(plocha(&rezim(2560, 1080, 60.0, true), OstrostRozhrania::Usporna), (2560, 1.0, 2560.0));
        assert_eq!(plocha(&rezim(3440, 1440, 60.0, false), OstrostRozhrania::Usporna), (2580, 1.0, 2580.0));
        assert_eq!(plocha(&rezim(3840, 1600, 30.0, false), OstrostRozhrania::Usporna), (2592, 1.0, 2592.0));
        let (w, m, p) = plocha(&rezim(3840, 1600, 30.0, false), OstrostRozhrania::Ostra);
        assert_eq!((w, p), (3840, 2592.0));
        assert!((p * m - 3840.0).abs() < 0.5);
        for r in
            [rezim(1920, 1080, 50.0, true), rezim(1280, 720, 60.0, false), rezim(3840, 2160, 30.0, false)]
        {
            for o in [OstrostRozhrania::Usporna, OstrostRozhrania::Ostra] {
                assert_eq!(plocha(&r, o).2, 1920.0, "{}×{}", r.sirka, r.vyska);
            }
        }
    }

    #[test]
    fn h49_rozhranie_mierka_a_zvacsenie() {
        let uhd = rezim(3840, 2160, 50.0, false);
        let fhd = rezim(1920, 1080, 50.0, false);
        let hd = rezim(1280, 720, 50.0, false);
        // Úsporná pri 4K: snímka 1920 × 1080, mierka 1, zväčší obvod obrazu
        let u = rozhranie(&uhd, OstrostRozhrania::Usporna);
        assert_eq!(u.kreslenie, Kreslenie { sirka: 1920, vyska: 1080, bitov: 32 });
        assert_eq!((u.mierka, u.zvacsene), (1.0, true));
        assert_eq!(u.bajtov(), 8_294_400);
        // Ostrá: natívne 3840 × 2160, mierka 2, 4× viac bodov (snímka 33,2 MB)
        let o = rozhranie(&uhd, OstrostRozhrania::Ostra);
        assert_eq!(o.kreslenie, Kreslenie { sirka: 3840, vyska: 2160, bitov: 32 });
        assert_eq!((o.mierka, o.zvacsene), (2.0, false));
        assert_eq!(o.bajtov(), 4 * u.bajtov());
        assert!(
            o.popis(&uhd).contains("33,2 MB – 4× bodov")
                && u.popis(&uhd).contains("zväčšené rovinou na 3840×2160")
        );
        // Full HD a 720p: voľba ostrosti nemá vplyv (plné rozlíšenie režimu)
        for ost in OstrostRozhrania::VSETKY {
            assert_eq!(rozhranie(&fhd, ost).mierka, 1.0);
            let r = rozhranie(&hd, ost);
            assert_eq!((r.kreslenie.sirka, r.kreslenie.vyska, r.zvacsene), (1280, 720, false));
            assert!((r.mierka - 2.0 / 3.0).abs() < 1e-6);
        }
        // poradie pokusov: zväčšenie, potom natívne 4K (ovládač bez zväčšenia roviny); bez zväčšenia jeden pokus
        assert_eq!(poradie_rozhrania(&uhd, OstrostRozhrania::Usporna), vec![u, o]);
        assert_eq!(poradie_rozhrania(&uhd, OstrostRozhrania::Ostra), vec![o]);
        assert_eq!(poradie_rozhrania(&fhd, OstrostRozhrania::Usporna).len(), 1);
        // rovina Úspornej: SRC 1920 × 1080 → CRTC 3840 × 2160 – meson-drm (≤ 5×) aj vc4-drm to dovolia
        let (src, dst) = ((u.kreslenie.sirka, u.kreslenie.vyska), (3840, 2160));
        assert_eq!(crate::kms::obdlznik_roviny(src, dst).1, [0, 0, 3840, 2160]);
        assert_eq!(crate::kms::zvacsenie_roviny("meson-drm", src, dst), Some(true));
        assert_eq!(crate::kms::zvacsenie_roviny("vc4-drm", src, dst), Some(true));
        // H42 plagáty: karta 240 bodov obrazovky → body plagátu = šírka × mierka (Úsporná 240, Ostrá 480)
        let karta = |m: f32| (240.0 * m).ceil() as usize;
        assert_eq!((karta(u.mierka), karta(o.mierka)), (240, 480));
    }

    /// H49: plátno obrazovky C v mierke rozhrania má presne rozmer snímky KMS (prenos bez orezania aj bez
    /// prázdneho okraja) – Úsporná 4K 1920 × 1080, 720p 1280 × 720, Ostrá 4K 3840 × 2160 (33 MB – len x86-64).
    #[test]
    fn h49_platno_obrazovky_ako_snimka_kms() {
        use orchidea_tv::nastavenia::{NastaveniaSystemu, UdajeSystemu};
        let u = UdajeSystemu { ostrost_4k: Some(OstrostRozhrania::Usporna), ..Default::default() };
        let n = NastaveniaSystemu::nove(orchidea_vzhlad::miery::StupnicaTv::REFERENCNA, u);
        let v = orchidea_tv::kreslenie::Vzhlad {
            tema: &orchidea_vzhlad::tema::NOC,
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: Jazyk::Sk,
        };
        let mut pripady = vec![
            (rezim(3840, 2160, 50.0, false), OstrostRozhrania::Usporna),
            (rezim(1920, 1080, 50.0, false), OstrostRozhrania::Ostra),
            (rezim(1280, 720, 50.0, false), OstrostRozhrania::Usporna),
        ];
        if cfg!(target_arch = "x86_64") {
            pripady.push((rezim(3840, 2160, 50.0, false), OstrostRozhrania::Ostra));
        }
        for (r, ost) in pripady {
            let roz = rozhranie(&r, ost);
            let k = n.kresli(&v, roz.mierka);
            assert_eq!(
                (k.p.sirka, k.p.vyska),
                (roz.kreslenie.sirka as usize, roz.kreslenie.vyska as usize),
                "{} {ost:?}",
                r.popis()
            );
        }
    }

    #[test]
    fn potvrdenie_rezimu_vrati_po_15_s() {
        let t0 = Instant::now();
        let s = |x: u64| t0 + Duration::from_millis(x);
        let p = PotvrdenieRezimu::nove(3, 1, t0);
        assert!(!p.vyprsalo(s(14_999)));
        assert!(p.vyprsalo(s(15_000)));
        // odpočet pre okno C: 15 hneď, 14 po prvej sekunde, 1 tesne pred koncom, 0 po lehote
        assert_eq!(p.zostava_s(t0), 15);
        assert_eq!(p.zostava_s(s(500)), 15);
        assert_eq!(p.zostava_s(s(1000)), 14);
        assert_eq!(p.zostava_s(s(14_999)), 1);
        assert_eq!(p.zostava_s(s(15_000)), 0);
        assert_eq!(p.zostava_s(s(20_000)), 0);
        // budenie: pri zmene čísla a na konci lehoty
        assert_eq!(p.dalsi_tik(t0), s(1000));
        assert_eq!(p.dalsi_tik(s(1000)), s(2000));
        assert_eq!(p.dalsi_tik(s(14_500)), s(15_000));
        assert_eq!(p.dalsi_tik(s(16_000)), s(15_000));
    }

    /// Vzorový strom `sys` a `proc` v dočasnom priečinku.
    fn strom(meno: &str, subory: &[(&str, &str)]) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-nastavenia-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (cesta, obsah) in subory {
            let p = d.join(cesta);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, obsah).unwrap();
        }
        d
    }

    #[test]
    fn siet_zo_vzoroveho_sysfs() {
        let eth = [
            ("sys/class/net/lo/carrier", "1"),
            ("sys/class/net/eth0/device/.x", ""),
            ("sys/class/net/eth0/carrier", "1\n"),
            ("sys/class/net/eth0/speed", "1000\n"),
            ("sys/class/net/wlan0/device/.x", ""),
            ("sys/class/net/wlan0/wireless/.x", ""),
            ("sys/class/net/wlan0/operstate", "up"),
            ("sys/class/net/sit0/carrier", "1"),
        ];
        let d = strom("eth", &eth);
        assert_eq!(
            stav_siete(&d, Some("Domov")),
            StavSiete {
                pripojenie: Pripojenie::Ethernet { rychlost_mbit: Some(1000) },
                rozhranie: Some("eth0".into())
            },
            "kábel má prednosť"
        );
        let _ = std::fs::remove_dir_all(&d);
        // kábel bez spojenia (speed −1) → Wi-Fi so signálom
        let d = strom(
            "wifi",
            &[
                ("sys/class/net/eth0/device/.x", ""),
                ("sys/class/net/eth0/carrier", "0"),
                ("sys/class/net/eth0/speed", "-1"),
                ("sys/class/net/wlan0/device/.x", ""),
                ("sys/class/net/wlan0/phy80211/.x", ""),
                ("sys/class/net/wlan0/operstate", "up"),
                (
                    "proc/net/wireless",
                    "Inter-| sta-|   Quality        |   Discarded packets\n face | tus | link level noise |  nwid\n \
                     wlan0: 0000   54.  -56.  -256        0      0      0      0      0        0\n",
                ),
            ],
        );
        assert_eq!(
            stav_siete(&d, Some("Domov\u{7}")),
            StavSiete {
                pripojenie: Pripojenie::Wifi { siet: "Domov".into(), signal: Some(77) },
                rozhranie: Some("wlan0".into())
            }
        );
        let _ = std::fs::remove_dir_all(&d);
        // kábel so spojením, rýchlosť neznáma; nič spojené → žiadne
        let d = strom("bez", &[("sys/class/net/end0/device/.x", ""), ("sys/class/net/end0/carrier", "1")]);
        assert_eq!(stav_siete(&d, None).pripojenie, Pripojenie::Ethernet { rychlost_mbit: None });
        std::fs::write(d.join("sys/class/net/end0/carrier"), "0").unwrap();
        assert_eq!(stav_siete(&d, None), StavSiete::default());
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(signal_wifi(" wlan0: 0000   80.  -40.  -256", "wlan0"), Some(100));
        assert_eq!(signal_wifi(" wlan1: 0000   80.  -40.  -256", "wlan0"), None);
    }

    #[test]
    fn teplota_krabicka_a_vystupy_zvuku() {
        let d = strom("teplota", &[("sys/class/thermal/thermal_zone0/temp", "52400\n")]);
        assert_eq!(teplota(&d), Some(52.4));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(krabicka("Raspberry Pi 400 Rev 1.0\0"), "Raspberry Pi 400 Rev 1.0");
        assert_eq!(krabicka(&"x".repeat(80)).len(), 48);
        let z: Vec<(String, String)> = [
            ("pcmC0D0p", "Headphones"),
            ("pcmC1D0p", "vc4hdmi0"),
            ("pcmC2D0p", "vc4hdmi1"),
            ("pcmC1D1p", "vc4hdmi0"),
            ("pcmC3D0p", "zlé meno"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let (v, karty) = vystupy_zvuku(&z, Some("Televízor"), |k| k != "vc4hdmi1");
        assert_eq!(karty, vec!["Headphones", "vc4hdmi0"]);
        assert_eq!(
            v,
            vec![
                VystupZvuku { druh: DruhVystupu::Analogovy, meno: String::new() },
                VystupZvuku { druh: DruhVystupu::Hdmi, meno: "Televízor".into() }
            ]
        );
        assert_eq!(druh_vystupu("axgsoundcard"), DruhVystupu::Hdmi);
        assert_eq!(druh_vystupu("SPDIF"), DruhVystupu::Opticky);
    }

    /// **H340:** predvolený šetrič obrazu u používateľa – po 5 min, obrázok každých 5 min (obe sú voľby obrazovky,
    /// teda meniteľné v Nastaveniach); krabička vlastníka ako doteraz.
    #[test]
    fn h340_setric_pouzivatela() {
        let p = setric_pouzivatela(true);
        assert_eq!((p.po_min, p.interval_s), (5, 300));
        assert!(SETRIC_PO_MIN.contains(&p.po_min) && SETRIC_INTERVAL_S.contains(&p.interval_s));
        assert_eq!(setric_pouzivatela(false), NastaveniaSetrica::default());
        assert_eq!(
            (p.druh, p.hodiny),
            (NastaveniaSetrica::default().druh, NastaveniaSetrica::default().hodiny)
        );
    }

    /// **H340:** „Spustiť server médií hneď po štarte“ – na karte `s3_po_starte=ano|nie`, nič = vypnuté.
    #[test]
    fn h340_s3_po_starte_na_karte() {
        let n = UlozeneNastavenia { s3_po_starte: Some(true), ..UlozeneNastavenia::default() };
        let t = n.text();
        assert!(t.contains("s3_po_starte=ano\n"), "{t}");
        assert_eq!(UlozeneNastavenia::z_textu(&t), n);
        assert!(n.popis().contains("S3 po štarte ano"));
        assert_eq!(UlozeneNastavenia::z_textu("s3_po_starte=nie\n").s3_po_starte, Some(false));
        assert_eq!(UlozeneNastavenia::z_textu("s3_po_starte=hocico\njazyk=sk\n").s3_po_starte, None);
        assert_eq!(UlozeneNastavenia::default().s3_po_starte, None);
    }

    /// **H357, H364:** hlásenia chýb – platí len voľba na krabičke (`hlasenia_von=ano|nie` na karte); súhlas zo
    /// Zapisovača (SKLENIK.TXT) nič nezapne, len zapne otázku pri prvom štarte.
    #[test]
    fn h357_hlasenia_von() {
        let n = UlozeneNastavenia { hlasenia_von: Some(false), ..UlozeneNastavenia::default() };
        let t = n.text();
        assert!(t.contains("hlasenia_von=nie\n"), "{t}");
        assert_eq!(UlozeneNastavenia::z_textu(&t), n);
        assert!(n.popis().contains("hlásenia chýb nie"));
        assert!(!hlasenia_von(None), "predvolene vypnuté");
        assert!(!hlasenia_von(Some(false)), "vypnuté na TV");
        assert!(hlasenia_von(Some(true)), "zapnuté na TV");
    }

    /// **H364:** otázka pri prvom štarte – len so `hlasenia_von=ano` zo Zapisovača a kým na krabičke nikto
    /// neodpovedal; `nie` alebo bez riadku žiadna otázka.
    #[test]
    fn h364_otazka_len_so_zapisovacom() {
        assert!(opytat_sa_na_hlasenia(None, Some(true)));
        assert!(!opytat_sa_na_hlasenia(Some(true), Some(true)), "odpovedané áno – už nie");
        assert!(!opytat_sa_na_hlasenia(Some(false), Some(true)), "odpovedané nie – už nie");
        assert!(!opytat_sa_na_hlasenia(None, Some(false)), "hlasenia_von=nie – žiadna otázka");
        assert!(!opytat_sa_na_hlasenia(None, None), "bez riadku – žiadna otázka");
        // súhlas zo Zapisovača sám nič neposiela
        assert!(!hlasenia_von(None));
    }

    /// **H383:** „Počasie na Domove“ – na karte `dni_pocasia=3|5|7`, iné číslo alebo nič = predvolené (3 dni).
    #[test]
    fn h383_dni_pocasia_na_karte() {
        for d in [3u8, 5, 7] {
            let n = UlozeneNastavenia { dni_pocasia: Some(d), ..UlozeneNastavenia::default() };
            let t = n.text();
            assert!(t.contains(&format!("dni_pocasia={d}\n")), "{t}");
            assert_eq!(UlozeneNastavenia::z_textu(&t), n);
            assert!(n.popis().contains(&format!("počasie {d} dní")));
        }
        assert_eq!(UlozeneNastavenia::z_textu("dni_pocasia=4\njazyk=sk\n").dni_pocasia, None);
        assert_eq!(UlozeneNastavenia::z_textu("dni_pocasia=x\n").dni_pocasia, None);
        assert_eq!(UlozeneNastavenia::default().dni_pocasia, None);
    }

    /// **H437:** „Abecedná klávesnica“ a „Písanie číslicami“ – na karte `klavesnica_abecedna=ano|nie`,
    /// `pisanie_cislicami=prediktivne|viacnasobne`; iná hodnota = neuložené (predvolené: QWERTZ, viacnásobné).
    #[test]
    fn h437_klavesnica_abecedna_a_pisanie_na_karte() {
        let n = UlozeneNastavenia {
            klavesnica_abecedna: Some(true),
            pisanie_prediktivne: Some(false),
            ..UlozeneNastavenia::default()
        };
        let t = n.text();
        assert!(
            t.contains("klavesnica_abecedna=ano\n") && t.contains("pisanie_cislicami=viacnasobne\n"),
            "{t}"
        );
        assert_eq!(UlozeneNastavenia::z_textu(&t), n);
        let m = UlozeneNastavenia::z_textu("pisanie_cislicami=prediktivne\nklavesnica_abecedna=xx\n");
        assert_eq!((m.pisanie_prediktivne, m.klavesnica_abecedna), (Some(true), None));
        assert_eq!(UlozeneNastavenia::z_textu("pisanie_cislicami=t9\n").pisanie_prediktivne, None);
        assert!(!UlozeneNastavenia::default().text().contains("pisanie"));
        assert!(n.popis().contains("abecedná klávesnica"));
    }

    /// **H420:** „Rozloženie klávesnice“ – na karte `klavesnica=sk,en` (poradie = poradie prepínania), uloží sa do
    /// slotu nastavení (dva sloty s CRC – výpadok počas zápisu nechá predošlé) a načíta späť; neznáme kódy sa
    /// vynechajú, nič platné = neuložené (predvolené podľa jazyka).
    #[test]
    fn h420_klavesnica_na_karte() {
        use orchidea_lokalizacia::klavesnica::Rozlozenie as R;
        let n =
            UlozeneNastavenia { klavesnica: Some(vec![R::Cz, R::Sk, R::En]), ..UlozeneNastavenia::default() };
        let t = n.text();
        assert!(t.contains("klavesnica=cz,sk,en\n"), "{t}");
        assert_eq!(UlozeneNastavenia::z_textu(&t), n);
        assert!(n.popis().contains("klávesnica cz,sk,en"));
        assert_eq!(
            UlozeneNastavenia::z_textu("klavesnica=xx, en ,sk\n").klavesnica,
            Some(vec![R::En, R::Sk])
        );
        assert_eq!(UlozeneNastavenia::z_textu("klavesnica=xx\njazyk=sk\n").klavesnica, None);
        assert!(!UlozeneNastavenia::default().text().contains("klavesnica"));
        // uloží sa a načíta zo slotu karty
        let d = std::env::temp_dir().join(format!("orchidea-h420-klavesnica-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let k = crate::s3::Priecinok(d.clone());
        let n = UlozeneNastavenia {
            jazyk: Some(Jazyk::Sk),
            klavesnica: Some(vec![R::Sk, R::En]),
            ..Default::default()
        };
        uloz(&k, &n).unwrap();
        assert_eq!(citaj(&k).unwrap(), n);
        let n2 = UlozeneNastavenia { klavesnica: Some(vec![R::En]), ..n.clone() };
        uloz(&k, &n2).unwrap();
        assert_eq!(citaj(&k).unwrap().klavesnica, Some(vec![R::En]), "druhý zápis platí");
        let _ = std::fs::remove_dir_all(&d);
    }
}
