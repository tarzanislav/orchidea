//! H26 (5. 12. 2026) – **Nastavenia systému na TV** (Domov → Nastavenia; obrazovka vlákna C
//! `orchidea_tv::nastavenia::NastaveniaSystemu`, commit 81017e8) – strana správcu systému (KLÍČ) v procese
//! `klic --tv`: uloženie volieb na karte, údaje pre obrazovku a bezpečná zmena rozlíšenia.
//!
//! - **Uloženie** rovnakým spôsobom ako počasie Domova a S3 (R429): priečinok `DOMOV/` na oddiele karty (X96 = USB
//!   kľúč, vnútorná pamäť nikdy), pripojený len na čas čítania alebo zápisu, **dva sloty** `nastavenia-1`
//!   a `nastavenia-2` s poradovým číslom a CRC-32 ([`crate::s3::zapis_slot`]) – výpadok počas zápisu nechá
//!   predošlé nastavenia celé. Obsah je krátky text s kľúčmi `jazyk=`, `kalendar_mien=`, `velkost_pisma=`,
//!   `rezim=`, `vystup_zvuku=` ([`UlozeneNastavenia::text`]). Uložené sú len voľby, ktoré vlastník na TV naozaj
//!   urobil – ostatné platia zo `SKLENIK.TXT` (jazyk, kalendár mien), inak predvolené.
//! - **Režim obrazu** (rozlíšenie a obnovovanie) len z toho, čo televízor ponúka (KMS, EDID): progresívne, 720 až
//!   1080 riadkov, 16 : 9, 49 – 61 Hz ([`vhodny_rezim`]) – 4K nie (meranie: +23 °C, chladný systém), 24 – 30 Hz nie
//!   (Domov sa ovláda ovládačom, pri 24 Hz je odozva pomalá – A8). **Nový režim sa nastaví hneď, na kartu sa uloží až
//!   potvrdený** ([`PotvrdenieRezimu`]): okno „Ponechať toto rozlíšenie?“ so zameraním na **Vrátiť** – OK naslepo
//!   (pri čiernej obrazovke) režim vráti; ponechať treba ◀/▶ na „Ponechať“ a OK. Bez potvrdenia do **15 s** sa vráti
//!   pôvodný.
//! - **Výstup zvuku** (karta ALSA podľa mena, napr. `vc4hdmi0`) – prehrávač ho vezme pri ďalšom prehrávaní
//!   ([`crate::zvuk::film::nastav_prednostny_vystup`], procesom prehrávača premenná [`PREMENNA_VYSTUP`]).
//! - **Súkromie:** na obrazovku ide adresa IP a meno siete Wi-Fi, do záznamu nikdy (ani MAC, ani meno zariadenia
//!   zo `SKLENIK.TXT`); krabička sa ukáže modelom dosky.
//! - **Chladný systém:** teplota a sieť sa čítajú len kým je obrazovka otvorená, raz za [`OBNOVA_ZIVYCH`].

use crate::kms::Rezim;
use crate::s3::MiestoS3;
use orchidea_lokalizacia::KalendarMien;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::nastavenia::{DruhVystupu, Pripojenie, RezimObrazu, VystupZvuku};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv, VelkostPisma};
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
        t
    }

    /// Text z karty. Komentáre a neznáme kľúče sa preskočia; neplatná hodnota platí ako neuložená (iba ten kľúč –
    /// ostatné voľby ostanú).
    pub fn z_textu(t: &str) -> UlozeneNastavenia {
        let mut n = UlozeneNastavenia::default();
        for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
            let Some((k, h)) = r.split_once('=') else { continue };
            let h = h.trim();
            match k.trim() {
                "jazyk" => n.jazyk = Jazyk::VSETKY.into_iter().find(|j| h.eq_ignore_ascii_case(j.kod())),
                "kalendar_mien" => n.kalendar_mien = KalendarMien::z_kodu(h),
                "velkost_pisma" => n.velkost_pisma = velkost_z_kodu(h),
                "rezim" => n.rezim = UlozenyRezim::z_textu(h),
                "vystup_zvuku" => n.vystup_zvuku = Some(h.to_string()).filter(|h| platne_meno_karty(h)),
                _ => {}
            }
        }
        n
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
// režimy obrazu
// ---------------------------------------------------------------------------------------------------------------

pub fn obnovovanie_mhz(r: &Rezim) -> u32 {
    (r.obnova * 1000.0).round().max(0.0) as u32
}

/// Režim, ktorý sa smie ponúknuť na výber (a použiť z karty): progresívny, 720 – 1080 riadkov, 16 : 9 (± 2 %,
/// aj 1366 × 768), 49 – 61 Hz.
pub fn vhodny_rezim(r: &Rezim) -> bool {
    let pomer = (r.sirka as f64 * 9.0 - r.vyska as f64 * 16.0).abs() <= r.vyska as f64 * 16.0 * 0.02;
    !r.prekladany && (720..=1080).contains(&r.vyska) && pomer && (49.0..=61.0).contains(&r.obnova)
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

/// Režimy televízora → zoznam na výber: [`vhodny_rezim`], bez opakovaní (rovnaké rozmery a obnovovanie), od
/// najväčšieho rozlíšenia a najvyššieho obnovovania. Aktuálny režim je v zozname vždy (aj keby nebol vhodný).
/// Odporúčaný je preferovaný režim televízora (prvý podrobný časovač EDID); ak ten v zozname nie je (4K televízor),
/// odporúčaný je režim, ktorý KLÍČ vyberá pre Domov sám (`kms::vyber_rezim_domov`).
pub fn zoznam_rezimov(rezimy: &[Rezim], aktualny: usize) -> ZoznamRezimov {
    let mut vybrane: Vec<usize> = Vec::new();
    for (i, r) in rezimy.iter().enumerate() {
        if !(vhodny_rezim(r) || i == aktualny) {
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
/// [`vhodny_rezim`] (ručne prepísaná karta nespustí 4K ani prekladaný režim).
pub fn vyber_ulozeny(rezimy: &[Rezim], u: &UlozenyRezim) -> Option<usize> {
    rezimy
        .iter()
        .enumerate()
        .filter(|(_, r)| vhodny_rezim(r) && r.sirka == u.sirka && r.vyska == u.vyska)
        .map(|(i, r)| (i, obnovovanie_mhz(r).abs_diff(u.obnovovanie_mhz)))
        .filter(|(_, d)| *d <= 50)
        .min_by_key(|(_, d)| *d)
        .map(|(i, _)| i)
}

// ---------------------------------------------------------------------------------------------------------------
// potvrdenie nového režimu
// ---------------------------------------------------------------------------------------------------------------

/// Tlačidlo okna potvrdenia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolbaPotvrdenia {
    Ponechat,
    Vratit,
}

/// Čo urobiť po udalosti v okne potvrdenia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KrokPotvrdenia {
    Nic,
    Prekresli,
    /// nový režim ostáva – uložiť ho
    Ponechat,
    /// vrátiť pôvodný režim (Vrátiť, Späť, Domov alebo uplynula lehota)
    Vratit,
}

/// Okno „Ponechať toto rozlíšenie?“ po zmene režimu – čistý stavový stroj (čas zvonku, skúšky s falošným časom).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PotvrdenieRezimu {
    /// pôvodný a nový režim (poradie v zozname KMS)
    pub povodny: usize,
    pub novy: usize,
    termin: Instant,
    pub zamerane: VolbaPotvrdenia,
}

impl PotvrdenieRezimu {
    /// Okno sa otvorí so zameraním na **Vrátiť** – OK stlačené naslepo (čierna obrazovka) režim vráti.
    pub fn nove(povodny: usize, novy: usize, teraz: Instant) -> PotvrdenieRezimu {
        PotvrdenieRezimu {
            povodny,
            novy,
            termin: teraz + LEHOTA_POTVRDENIA,
            zamerane: VolbaPotvrdenia::Vratit,
        }
    }

    pub fn termin(&self) -> Instant {
        self.termin
    }

    /// Kláves ovládača v čase `teraz` (po lehote už len vrátenie).
    pub fn kluc(&mut self, k: orchidea_tv::Kluc, teraz: Instant) -> KrokPotvrdenia {
        use orchidea_tv::Kluc;
        if teraz >= self.termin {
            return KrokPotvrdenia::Vratit;
        }
        match k {
            Kluc::Vlavo | Kluc::Vpravo => {
                self.zamerane = match self.zamerane {
                    VolbaPotvrdenia::Ponechat => VolbaPotvrdenia::Vratit,
                    VolbaPotvrdenia::Vratit => VolbaPotvrdenia::Ponechat,
                };
                KrokPotvrdenia::Prekresli
            }
            Kluc::Ok => match self.zamerane {
                VolbaPotvrdenia::Ponechat => KrokPotvrdenia::Ponechat,
                VolbaPotvrdenia::Vratit => KrokPotvrdenia::Vratit,
            },
            Kluc::Spat | Kluc::Domov => KrokPotvrdenia::Vratit,
            _ => KrokPotvrdenia::Nic,
        }
    }

    /// Prebudenie časovačom: po lehote vrátiť.
    pub fn cas(&self, teraz: Instant) -> KrokPotvrdenia {
        if teraz >= self.termin { KrokPotvrdenia::Vratit } else { KrokPotvrdenia::Nic }
    }
}

fn text_potvrdenia(j: Jazyk, kluc: &str) -> &'static str {
    let (cs, sk, en) = match kluc {
        "nadpis" => ("Ponechat toto rozlišení?", "Ponechať toto rozlíšenie?", "Keep this resolution?"),
        "popis" => (
            "Pokud nic nestisknete, za 15 s se vrátí původní.",
            "Ak nič nestlačíte, o 15 s sa vráti pôvodné.",
            "If you press nothing, the previous one returns in 15 s.",
        ),
        "ponechat" => ("Ponechat", "Ponechať", "Keep"),
        _ => ("Vrátit", "Vrátiť", "Revert"),
    };
    match j {
        Jazyk::Cs => cs,
        Jazyk::Sk => sk,
        Jazyk::En => en,
    }
}

/// Okno potvrdenia nad obrazovkou Nastavení (jednoduché – pekný dialóg je prosba pre C): clona, panel, nadpis,
/// nový režim, upozornenie na lehotu a dve tlačidlá so zameraním.
pub fn kresli_potvrdenie(k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, p: &PotvrdenieRezimu, rezim: &str) {
    let (t, j) = (v.tema, v.jazyk);
    let r = |b: f32| st.rozmer(b);
    let (w_obr, h_obr) = (1920.0, 1080.0);
    k.clona(0.0, 0.0, w_obr, h_obr, t.okolie, 170);
    let w = r(1100.0).min(w_obr - 2.0 * orchidea_vzhlad::miery::TV_OKRAJ_X);
    let riadok =
        |rez: orchidea_vzhlad::miery::Rez| (orchidea_pismo::HORE - orchidea_pismo::DOLE) * rez.velkost;
    let pad = r(48.0);
    let h_tl = riadok(st.text) + r(32.0);
    let h = pad
        + riadok(st.nadpis)
        + r(24.0)
        + riadok(st.text)
        + r(16.0)
        + riadok(st.popis)
        + r(40.0)
        + h_tl
        + pad;
    let (x, y) = ((w_obr - w) / 2.0, (h_obr - h) / 2.0);
    k.obdlznik(x, y, w, h, R_VELKE, t.plocha_vyssia);
    k.ram_dnu(x, y, w, h, R_VELKE, 2.0, t.okraj_silny);
    let mut z = y + pad + orchidea_pismo::HORE * st.nadpis.velkost;
    k.text_v_strede(text_potvrdenia(j, "nadpis"), x, w, z, st.nadpis, t.text);
    z += -orchidea_pismo::DOLE * st.nadpis.velkost + r(24.0) + orchidea_pismo::HORE * st.text.velkost;
    k.text_v_strede(rezim, x, w, z, st.text, t.text);
    z += -orchidea_pismo::DOLE * st.text.velkost + r(16.0) + orchidea_pismo::HORE * st.popis.velkost;
    k.text_v_strede(text_potvrdenia(j, "popis"), x, w, z, st.popis, t.text);
    let y_tl = y + h - pad - h_tl;
    let w_tl = (w - 2.0 * pad - r(32.0)) / 2.0;
    for (i, volba) in [VolbaPotvrdenia::Ponechat, VolbaPotvrdenia::Vratit].into_iter().enumerate() {
        let x_tl = x + pad + i as f32 * (w_tl + r(32.0));
        let zamerane = p.zamerane == volba;
        let fill = if zamerane { orchidea_pismo::zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.prvok };
        k.obdlznik(x_tl, y_tl, w_tl, h_tl, R_VELKE, fill);
        let kl = if volba == VolbaPotvrdenia::Ponechat { "ponechat" } else { "vratit" };
        k.text_v_strede(
            text_potvrdenia(j, kl),
            x_tl,
            w_tl,
            zakladna_v_strede(y_tl, h_tl, st.text),
            st.text,
            t.text,
        );
        if zamerane {
            orchidea_vzhlad::prvky_tv::zameranie(k, t, x_tl, y_tl, w_tl, h_tl, R_VELKE);
        }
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
        };
        let t = n.text();
        assert!(t.contains("rezim=1920x1080@59940\n") && t.contains("velkost_pisma=najvacsie\n"), "{t}");
        assert_eq!(UlozeneNastavenia::z_textu(&t), n);
        // nič uložené = len hlavička
        assert_eq!(UlozeneNastavenia::default().text().lines().count(), 1);
        assert_eq!(
            UlozeneNastavenia::z_textu(&UlozeneNastavenia::default().text()),
            UlozeneNastavenia::default()
        );
        assert!(n.popis().contains("režim 1920x1080@59940") && !n.popis().contains("192.168"));
    }

    #[test]
    fn zla_hodnota_neplati_ostatne_ostanu() {
        let n = UlozeneNastavenia::z_textu(
            "# x\njazyk=de\nkalendar_mien=sk\nvelkost_pisma=obrovske\nrezim=1920x@50\nvystup_zvuku=a b\n\
             neznamy=1\nbez rovnitka\n",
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
        let z = zoznam_rezimov(&rezimy, 3);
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
        let z = zoznam_rezimov(&rezimy2, 7);
        assert_eq!(z.kms[0], 7, "aktuálny z rovnakých");
        assert_eq!(z.aktualny, 0);
        let z = zoznam_rezimov(&rezimy2, 3);
        assert_eq!(z.kms[0], 0, "preferovaný z rovnakých");
        assert!(z.rezimy[0].odporucany && z.rezimy.iter().filter(|r| r.odporucany).count() == 1);
        // aktuálny nevhodný (24 Hz) je v zozname tiež
        let z = zoznam_rezimov(&rezimy, 4);
        assert_eq!(z.rezimy[z.aktualny].obnovovanie_mhz, 24_000);
        // uložený režim: najbližšie obnovovanie, 4K ani iný televízor nie
        let u = UlozenyRezim { sirka: 1920, vyska: 1080, obnovovanie_mhz: 59_940 };
        assert_eq!(vyber_ulozeny(&rezimy, &u), Some(2));
        assert_eq!(vyber_ulozeny(&rezimy, &UlozenyRezim { obnovovanie_mhz: 59_990, ..u }), Some(1));
        assert_eq!(vyber_ulozeny(&rezimy, &UlozenyRezim { obnovovanie_mhz: 55_000, ..u }), None);
        assert_eq!(
            vyber_ulozeny(&rezimy, &UlozenyRezim { sirka: 3840, vyska: 2160, obnovovanie_mhz: 60_000 }),
            None
        );
        assert_eq!(UlozenyRezim::z_rezimu(&rezimy[2]), u);
    }

    #[test]
    fn potvrdenie_rezimu_vrati_po_15_s() {
        use orchidea_tv::Kluc;
        let t0 = Instant::now();
        let s = |x: u64| t0 + Duration::from_millis(x);
        // bez stlačenia: do 15 s nič, potom vrátiť
        let p = PotvrdenieRezimu::nove(3, 1, t0);
        assert_eq!(p.termin(), s(15_000));
        assert_eq!(p.cas(s(14_999)), KrokPotvrdenia::Nic);
        assert_eq!(p.cas(s(15_000)), KrokPotvrdenia::Vratit);
        // OK naslepo (zameranie na Vrátiť) vráti
        let mut p = PotvrdenieRezimu::nove(3, 1, t0);
        assert_eq!(p.kluc(Kluc::Ok, s(1000)), KrokPotvrdenia::Vratit);
        // ostatné klávesy nič; ◀/▶ na Ponechať a OK = ponechať
        let mut p = PotvrdenieRezimu::nove(3, 1, t0);
        assert_eq!(p.kluc(Kluc::Hore, s(100)), KrokPotvrdenia::Nic);
        assert_eq!(p.kluc(Kluc::Vlavo, s(200)), KrokPotvrdenia::Prekresli);
        assert_eq!(p.zamerane, VolbaPotvrdenia::Ponechat);
        assert_eq!(p.kluc(Kluc::Ok, s(14_000)), KrokPotvrdenia::Ponechat);
        // po lehote ani Ponechať neplatí
        let mut p = PotvrdenieRezimu::nove(3, 1, t0);
        p.kluc(Kluc::Vpravo, s(100));
        assert_eq!(p.kluc(Kluc::Ok, s(15_001)), KrokPotvrdenia::Vratit);
        // Späť a Domov vrátia hneď
        let mut p = PotvrdenieRezimu::nove(3, 1, t0);
        p.kluc(Kluc::Vpravo, s(100));
        assert_eq!(p.kluc(Kluc::Spat, s(200)), KrokPotvrdenia::Vratit);
        assert_eq!(p.kluc(Kluc::Domov, s(200)), KrokPotvrdenia::Vratit);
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
}
