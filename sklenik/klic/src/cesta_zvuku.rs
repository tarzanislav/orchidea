//! **H229 – automatický výber cesty zvuku filmu podľa EDID** (vlastník 12. 12. 00:22: „nejde iba o môj TV, ide
//! o všetky TV – zistí sa, či TV podporuje priechod, a použije sa; ak nepodporuje, treba niečo dobré“):
//!
//! 1. televízor alebo prijímač vie formát stopy (E-AC-3, AC-3 – CTA-861 krátky popis zvuku) → **priechod**
//!    IEC 61937 (procesor nedekóduje – najchladnejšie),
//! 2. inak vie LPCM s viac kanálmi a stopa má viac ako 2 → **náš dekodér → LPCM 5.1** (E-AC-3: dekodér H228
//!    s výstupom 5.1 – len podtok programu 0, `DekoderZvuku::vystupnych_kanalov`),
//! 3. inak → **náš dekodér → stereo LPCM** (ide vždy).
//!
//! Voľba `zvuk_vystup=automaticky|stereo|priechod_vypnuty` v SKLENIK.TXT (predvolené `automaticky`). **H239:**
//! v Nastaveniach TV riadok **Priestorový zvuk do TV: Automaticky / Len stereo** (len keď televízor priechod podľa
//! EDID vie – [`tv_vie_priechod`]), z telefónu alebo PC pole `zvuk_vystup` (`/api/nastavenia`, Zapisovač). Samotný
//! výber robí jadro prehrávania (`hdmi::PrevodnikZvuku`) podľa [`schopnosti_hdmi`].
//!
//! **H239 – priechod AC-3 a E-AC-3 zapnutý** ([`PRIECHOD_OVERENY`] = `true`); LPCM nad 2 kanály ostáva vypnuté
//! ([`LPCM_VIAC_KANALOV_OVERENE`] – televízor vlastníka viackanálové LPCM nehlási). Poistky, aby zvuk nikdy
//! nezmizol:
//!
//! - **a)** ovládač ALSA nastavenie odmietne (nie PCM, 192 kHz pre E-AC-3, 48 kHz pre AC-3) → hneď náš dekodér
//!   a stereo ([`stereo`]); denník `FILM_ZVUK cesta=stereo dovod=priechod_odmietnuty:alsa:…`,
//! - **b)** zvukové hodiny sa po štarte do 1 s nehýbu (`PrudZvuku::over_pohyb`) → stereo,
//!   `dovod=priechod_odmietnuty:hodiny:…`,
//! - **c)** zlyhanie a) alebo b) sa zapamätá na karte podľa **odtlačku EDID** televízora ([`odtlacok_edid`], slot
//!   [`SLOT_ZLYHANI`] v `DOMOV/`) a nabudúce automatika na tomto televízore rovno zvolí stereo
//!   (`dovod=…,priechod_zlyhal_predtym`), kým používateľ nezmení voľbu ([`zabudni_zlyhania`]),
//! - **d)** televízor tok prijme a hrá ticho – to krabička nezistí: voľba **Len stereo** v Nastaveniach.
//!
//! **Bit „nie PCM“ cez I2S (X96, Amlogic TOHDMITX):** stav kanála IEC 60958 z jadra prehrávania sa pred otvorením PCM
//! zapíše do prvku ovládača HDMI „IEC958 Playback Default“ (`zvuk_cesta::stav_kanala_hdmi`, denník `FILM_ZVUK_STAV`);
//! pri konci priechodu a pri ďalšom PCM sa vráti na PCM; prvok nie je alebo zápis zlyhal → priechod sa nespustí
//! (poistka a, H244). Či ho ovládač HDMI televízoru naozaj pošle, je [H] (dw-hdmi I2S berie len bajty 3 a 4 – H244).
//!
//! Denník pri štarte filmu: `FILM_ZVUK cesta=priechod format=eac3|ac3 rychlost_hz=192000|48000 dovod=edid:… volba=…`,
//! inak `FILM_ZVUK cesta=lpcm6|stereo dovod=edid:lpcm2+ac3+eac3[,príčina]|priechod_odmietnuty:… volba=…`.

use crate::zvuk::film::{VystupZvuku, ZvukEdid};
use orchidea_media::Kodek;
use orchidea_media::hdmi::CestaZvuku;
use orchidea_media::prehravanie::InfoZvuku;
use orchidea_media::r5::SchopnostiHdmi;
use sklenik_karta::ZvukVystup;

/// Priechod AC-3 / E-AC-3 do televízora v automatike – **H239 zapnutý** (poistky a, b, c a voľba Len stereo).
pub const PRIECHOD_OVERENY: bool = true;

/// **A (nález H244 Z2, 12. 12.):** priechod cez I2S (S905X3 – X96 Max Plus, Odroid C4) overený. Zatiaľ **nie**:
/// ovládač jadra dw-hdmi pri I2S zapíše zo stavu kanála len bajty 3 a 4 (frekvencia, dĺžka slova) a bit NLPCM
/// nenastaví [F, zdroj jadra Linux] → televízor by dostal IEC 61937 ako PCM = hlasný šum. Kým úpravu jadra
/// neoverí meranie, priechod len cez výstup s podrámcami IEC 60958 (RPi vc4-hdmi – bit „nie PCM“ nesie podrámec).
pub const PRIECHOD_I2S_OVERENY: bool = false;

/// Výstup vie priechod: podrámce IEC 60958 (bit stavu kanála v dátach), I2S len po overení
/// ([`PRIECHOD_I2S_OVERENY`]).
pub fn vystup_vie_priechod(vy: &VystupZvuku) -> bool {
    PRIECHOD_I2S_OVERENY || vy.formaty.contains(&orchidea_media::r5::FormatVzoriekHdmi::Iec958PodramecLe)
}

/// LPCM s viac ako 2 kanálmi (5.1, 7.1) overené na skutočnom zariadení (A) – dovtedy automatika zvolí stereo.
pub const LPCM_VIAC_KANALOV_OVERENE: bool = false;

/// **H239 (poistka c):** priechod, ktorý na tomto televízore už zlyhal (zapamätané na karte podľa odtlačku EDID).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Zlyhania {
    pub ac3: bool,
    pub eac3: bool,
}

/// Čo automatika smie (podľa voľby a overenia).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Povolenia {
    pub priechod: bool,
    pub viac_kanalov: bool,
    /// H239: formáty, ktorých priechod na tomto televízore zlyhal – automatika ich nezvolí
    pub zlyhania: Zlyhania,
}

impl Povolenia {
    /// Povolenia pre voľbu na karte a overené cesty ([`PRIECHOD_OVERENY`], [`LPCM_VIAC_KANALOV_OVERENE`]); H239:
    /// bez formátov, ktorých priechod na tomto televízore zlyhal.
    pub fn pre(volba: ZvukVystup, zlyhania: Zlyhania) -> Povolenia {
        Povolenia { zlyhania, ..Povolenia::s(volba, PRIECHOD_OVERENY, LPCM_VIAC_KANALOV_OVERENE) }
    }

    fn s(volba: ZvukVystup, priechod_overeny: bool, lpcm_overene: bool) -> Povolenia {
        let (priechod, viac_kanalov) = match volba {
            ZvukVystup::Automaticky => (priechod_overeny, lpcm_overene),
            ZvukVystup::PriechodVypnuty => (false, lpcm_overene),
            ZvukVystup::Stereo => (false, false),
        };
        Povolenia { priechod, viac_kanalov, zlyhania: Zlyhania::default() }
    }

    /// Priechod formátu `kodek` povolený (voľba, overenie, nezlyhal na tomto televízore).
    fn priechod_pre(&self, kodek: &Kodek) -> bool {
        self.priechod
            && match kodek {
                Kodek::Ac3 => !self.zlyhania.ac3,
                Kodek::Eac3 => !self.zlyhania.eac3,
                _ => false,
            }
    }
}

/// **H239:** televízor podľa EDID vie priechod AC-3 alebo E-AC-3 – vtedy Nastavenia ukážu riadok „Priestorový zvuk
/// do TV“.
pub fn tv_vie_priechod(tv: Option<&ZvukEdid>) -> bool {
    tv.is_some_and(|t| t.ac3 || t.eac3)
}

/// **H239:** voľba riadka Nastavení „Priestorový zvuk do TV“: `true` = Automaticky, `false` = Len stereo
/// (`priechod_vypnuty` – LPCM nad 2 kanály aj tak nie je overené – je tiež Len stereo).
pub fn priestorovy_zvuk(volba: ZvukVystup) -> bool {
    volba == ZvukVystup::Automaticky
}

/// **H239:** hodnota `zvuk_vystup=` pre voľbu riadka Nastavení (Automaticky / Len stereo).
pub fn volba_z_riadku(automaticky: bool) -> ZvukVystup {
    if automaticky { ZvukVystup::Automaticky } else { ZvukVystup::Stereo }
}

// ---------------------------------------------------------------------------------------------------------------
// H239 – poistka c: pamäť zlyhaní priechodu na karte podľa odtlačku EDID
// ---------------------------------------------------------------------------------------------------------------

/// Slot pamäte zlyhaní v priečinku `DOMOV/` (`priechod-1`, `-2` s poradovým číslom a CRC-32 – `s3::zapis_slot`).
pub const SLOT_ZLYHANI: &str = "priechod";
/// Najviac zapamätaných (televízor, formát) – staršie vypadnú.
pub const NAJVIAC_ZLYHANI: usize = 32;

/// **Odtlačok EDID televízora:** prvých 8 bajtov SHA-256 (FIPS 180-4) celého EDID ako 16 šestnástkových znakov –
/// ten istý televízor (aj po prepojení na iný vstup) má ten istý EDID; meno televízora ani sériové číslo sa nikam
/// nepíšu.
pub fn odtlacok_edid(edid: &[u8]) -> String {
    use orchidea_kryptografia::Odtlacok;
    orchidea_kryptografia::sha2::Sha256::z(edid)[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Kód formátu v pamäti zlyhaní (`ac3`, `eac3`); iný kodek priechod nemá.
fn kod_formatu(kodek: &Kodek) -> Option<&'static str> {
    match kodek {
        Kodek::Ac3 => Some("ac3"),
        Kodek::Eac3 => Some("eac3"),
        _ => None,
    }
}

/// Zlyhania televízora s odtlačkom `odtlacok` z textu pamäte (riadky `<odtlačok> ac3|eac3`).
pub fn zlyhania_z_textu(t: &str, odtlacok: &str) -> Zlyhania {
    let mut z = Zlyhania::default();
    for r in t.lines() {
        let mut c = r.split_whitespace();
        if c.next() != Some(odtlacok) {
            continue;
        }
        match c.next() {
            Some("ac3") => z.ac3 = true,
            Some("eac3") => z.eac3 = true,
            _ => {}
        }
    }
    z
}

/// Text pamäte s novým zlyhaním (`None` = už tam je alebo kodek priechod nemá); najviac [`NAJVIAC_ZLYHANI`]
/// riadkov – najstaršie vypadnú.
pub fn text_so_zlyhanim(t: &str, odtlacok: &str, kodek: &Kodek) -> Option<String> {
    let f = kod_formatu(kodek)?;
    let novy = format!("{odtlacok} {f}");
    let mut riadky: Vec<&str> = t.lines().map(str::trim).filter(|r| !r.is_empty()).collect();
    if riadky.contains(&novy.as_str()) {
        return None;
    }
    riadky.push(&novy);
    let od = riadky.len().saturating_sub(NAJVIAC_ZLYHANI);
    Some(riadky[od..].iter().map(|r| format!("{r}\n")).collect())
}

/// Zlyhania televízora z karty (nič zapamätané alebo karta nejde = žiadne).
pub fn citaj_zlyhania<M: crate::s3::MiestoS3>(m: &M, odtlacok: &str) -> std::io::Result<Zlyhania> {
    let o = m.otvor()?;
    let t = crate::s3::citaj_slot(o.priecinok(), SLOT_ZLYHANI)?;
    Ok(t.map(|b| zlyhania_z_textu(&String::from_utf8_lossy(&b), odtlacok)).unwrap_or_default())
}

/// Zapamätá zlyhanie priechodu `kodek` na televízore `odtlacok` (`Ok(false)` = už bolo zapamätané).
pub fn zapamataj_zlyhanie<M: crate::s3::MiestoS3>(
    m: &M,
    odtlacok: &str,
    kodek: &Kodek,
) -> std::io::Result<bool> {
    let o = m.otvor()?;
    let t = crate::s3::citaj_slot(o.priecinok(), SLOT_ZLYHANI)?
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    match text_so_zlyhanim(&t, odtlacok, kodek) {
        Some(n) => crate::s3::zapis_slot(o.priecinok(), SLOT_ZLYHANI, n.as_bytes()).map(|_| true),
        None => Ok(false),
    }
}

/// **„Kým používateľ nezmení voľbu“:** nová voľba v Nastaveniach, z telefónu alebo PC zabudne všetky zlyhania –
/// automatika priechod na ďalšom filme skúsi znova (prázdna pamäť sa nezapisuje).
pub fn zabudni_zlyhania<M: crate::s3::MiestoS3>(m: &M) -> std::io::Result<()> {
    let o = m.otvor()?;
    let t = crate::s3::citaj_slot(o.priecinok(), SLOT_ZLYHANI)?;
    if t.is_some_and(|b| !b.is_empty()) {
        crate::s3::zapis_slot(o.priecinok(), SLOT_ZLYHANI, b"")?;
    }
    Ok(())
}

/// Voľba `zvuk_vystup` z karty – raz za proces prehrávača (stanice IPTV sa prepínajú v tom istom procese).
pub fn volba() -> ZvukVystup {
    static VOLBA: std::sync::OnceLock<ZvukVystup> = std::sync::OnceLock::new();
    *VOLBA.get_or_init(crate::tv_obrazovka::volba_zvuku_karty)
}

/// Schopnosti HDMI pre jadro prehrávania: televízor (EDID) ∩ ovládač ALSA, obmedzené povoleniami. Priechod AC-3
/// ide linkou 48 kHz, E-AC-3 linkou 4 × 48 = 192 kHz (IEC 61937-3) – len keď ovládač tú frekvenciu prijal
/// (`VystupZvuku::frekvencie` – skúška HW_REFINE). Bez povolenia viac kanálov najviac 2 (stereo).
pub fn schopnosti_hdmi(tv: &ZvukEdid, vy: &VystupZvuku, p: Povolenia) -> SchopnostiHdmi {
    // A (H244 Z2): bez podrámcov IEC 60958 (I2S) priechod zatiaľ nie – inak šum v televízore
    let linka = |f: u32| vystup_vie_priechod(vy) && vy.frekvencie.contains(&f);
    let kanalov = tv.lpcm_kanalov.min(vy.max_kanalov);
    SchopnostiHdmi {
        formaty: vy.formaty.clone(),
        max_kanalov: if p.viac_kanalov { kanalov } else { kanalov.min(2) },
        frekvencie: tv.frekvencie.iter().copied().filter(|f| vy.frekvencie.contains(f)).collect(),
        max_bitov: tv.max_bitov,
        priechod_ac3: p.priechod_pre(&Kodek::Ac3) && tv.ac3 && linka(48_000),
        priechod_eac3: p.priechod_pre(&Kodek::Eac3) && tv.eac3 && linka(192_000),
        oneskorenie_tv_ns: tv.oneskorenie_ms.map(|ms| ms as i64 * 1_000_000),
    }
}

/// Poistka: tie isté schopnosti bez priechodu a najviac so 2 kanálmi – náš dekodér a stereo.
pub fn stereo(s: &SchopnostiHdmi) -> SchopnostiHdmi {
    SchopnostiHdmi {
        priechod_ac3: false,
        priechod_eac3: false,
        max_kanalov: s.max_kanalov.min(2),
        ..s.clone()
    }
}

/// Cesta, ktorú zvolilo jadro prehrávania: `priechod`, `lpcm<n>` (viac ako 2 kanály), `stereo`.
pub fn cesta(z: &InfoZvuku) -> String {
    match z.cesta {
        CestaZvuku::Priechod(_) => "priechod".into(),
        _ if z.nastavenie.kanalov > 2 => format!("lpcm{}", z.nastavenie.kanalov),
        _ => "stereo".into(),
    }
}

/// Cesta, ktorú automatika volí len s poistkou (priechod, LPCM nad 2 kanály) – overí sa pri otvorení zariadenia.
pub fn s_poistkou(z: &InfoZvuku) -> bool {
    cesta(z) != "stereo"
}

/// Čo hlási EDID o zvuku: `lpcm2+ac3+eac3`, bez zvuku `ziadny`.
pub fn edid_text(tv: Option<&ZvukEdid>) -> String {
    let Some(tv) = tv else { return "ziadny".into() };
    let mut v = Vec::new();
    if tv.lpcm_kanalov > 0 {
        v.push(format!("lpcm{}", tv.lpcm_kanalov));
    }
    if tv.ac3 {
        v.push("ac3".into());
    }
    if tv.eac3 {
        v.push("eac3".into());
    }
    if v.is_empty() { "ziadny".into() } else { v.join("+") }
}

/// Podklad výberu – televízor, výstup a voľba (pre dôvod v denníku).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Podklad {
    pub tv: Option<ZvukEdid>,
    /// zvolená analógová (nie HDMI) karta z Nastavení na TV – EDID sa jej netýka
    pub analog: bool,
    pub volba: ZvukVystup,
    /// H239: odtlačok EDID televízora ([`odtlacok_edid`]) – kľúč pamäte zlyhaní; `None` = EDID nie je
    pub odtlacok: Option<String>,
    /// H239: priechod, ktorý na tomto televízore zlyhal (z karty)
    pub zlyhania: Zlyhania,
}

/// Dôvod zvolenej cesty `cesta` pre stopu `kodek` s `kanaly` kanálmi: `edid:<čo TV hlási>` a ak sa nezvolilo, čo by
/// televízor vedel, prečo: `volba_stereo`, `priechod_vypnuty`, `priechod_neovereny`, H239 `priechod_zlyhal_predtym`
/// (zapamätané zlyhanie na tomto televízore), `ovladac_bez_192khz`, `ovladac_bez_48khz`, `lpcm_neoverene`,
/// `ovladac_2k`. Analógová karta: `vystup:analog`.
pub fn dovod(pod: &Podklad, vy: Option<&VystupZvuku>, kodek: &Kodek, kanaly: u8, cesta: &str) -> String {
    dovod_s(pod, vy, kodek, kanaly, cesta, Povolenia::pre(pod.volba, pod.zlyhania))
}

fn dovod_s(
    pod: &Podklad,
    vy: Option<&VystupZvuku>,
    kodek: &Kodek,
    kanaly: u8,
    cesta: &str,
    p: Povolenia,
) -> String {
    if pod.analog {
        return "vystup:analog".into();
    }
    let mut d = format!("edid:{}", edid_text(pod.tv.as_ref()));
    let Some(tv) = pod.tv.as_ref() else { return d };
    let mut pricina = Vec::new();
    let linka = |f: u32| vy.is_some_and(|v| v.frekvencie.contains(&f));
    let tv_vie = match kodek {
        Kodek::Ac3 => tv.ac3,
        Kodek::Eac3 => tv.eac3,
        _ => false,
    };
    if cesta != "priechod" && tv_vie {
        pricina.push(match pod.volba {
            ZvukVystup::Stereo => "volba_stereo",
            ZvukVystup::PriechodVypnuty => "priechod_vypnuty",
            ZvukVystup::Automaticky if !p.priechod => "priechod_neovereny",
            ZvukVystup::Automaticky if vy.is_some_and(|v| !vystup_vie_priechod(v)) => {
                "priechod_i2s_neovereny"
            }
            ZvukVystup::Automaticky if !p.priechod_pre(kodek) => "priechod_zlyhal_predtym",
            ZvukVystup::Automaticky if *kodek == Kodek::Eac3 && !linka(192_000) => "ovladac_bez_192khz",
            ZvukVystup::Automaticky if !linka(48_000) => "ovladac_bez_48khz",
            ZvukVystup::Automaticky => "priechod_neprijaty",
        });
    }
    if cesta == "stereo" && kanaly > 2 && tv.lpcm_kanalov > 2 && pod.volba != ZvukVystup::Stereo {
        pricina.push(if !p.viac_kanalov {
            "lpcm_neoverene"
        } else if vy.is_some_and(|v| v.max_kanalov <= 2) {
            "ovladac_2k"
        } else {
            "lpcm_neprijate"
        });
    } else if cesta == "stereo" && kanaly > 2 && tv.lpcm_kanalov > 2 && !pricina.contains(&"volba_stereo") {
        pricina.push("volba_stereo");
    }
    for x in pricina {
        d.push(',');
        d.push_str(x);
    }
    d
}

/// Riadok denníka pri štarte filmu; H239: pri priechode aj formát a rýchlosť linky (`priechod` = kodek stopy
/// a frekvencia linky HDMI): `FILM_ZVUK cesta=priechod format=eac3 rychlost_hz=192000 dovod=… volba=…`.
pub fn riadok(cesta: &str, priechod: Option<(&Kodek, u32)>, dovod: &str, volba: ZvukVystup) -> String {
    let format = match priechod.and_then(|(k, hz)| Some((kod_formatu(k)?, hz))) {
        Some((f, hz)) if cesta == "priechod" => format!(" format={f} rychlost_hz={hz}"),
        _ => String::new(),
    };
    format!("FILM_ZVUK cesta={cesta}{format} dovod={} volba={}", dovod.replace(' ', "_"), volba.kod())
}

/// **H239 – poistka a, b:** dôvod do denníka, keď ovládač cestu odmietol (`druh` = `alsa` – nastavenie neprijal,
/// `hodiny` – zvukové hodiny stoja): pri priechode `priechod_odmietnuty:alsa:…`, pri LPCM nad 2 kanály `alsa:…`.
pub fn dovod_poistky(cesta: &str, druh: &str, chyba: &str) -> String {
    if cesta == "priechod" {
        format!("priechod_odmietnuty:{druh}:{chyba}")
    } else {
        format!("{druh}:{chyba}")
    }
}

/// **H239:** riadok denníka na konci filmu s priechodom – podtečenia zariadenia a chyby (zaseknutie zariadenia,
/// zlyhaná pauza): `FILM_ZVUK_PRIECHOD format=eac3 rychlost_hz=192000 podteceni=0 chyb=0 pauz=2 posunov=1`.
pub fn riadok_konca(
    kodek: &Kodek,
    rychlost_hz: u32,
    podteceni: u32,
    chyb: u32,
    pauz: u32,
    posunov: u32,
) -> String {
    format!(
        "FILM_ZVUK_PRIECHOD format={} rychlost_hz={rychlost_hz} podteceni={podteceni} chyb={chyb} pauz={pauz} \
         posunov={posunov}",
        kod_formatu(kodek).unwrap_or("-")
    )
}

/// Čo automatika s televízorom urobí – do riadku `TV zvuk EDID` (Domov – ovládač ALSA tu nie je známy):
/// `zvuk_vystup=automaticky → stereo (priechod AC-3, E-AC-3 a LPCM 8 k. zatiaľ neoverené)`.
pub fn plan_tv(tv: Option<&ZvukEdid>, volba: ZvukVystup) -> String {
    plan_tv_s(tv, volba, Povolenia::pre(volba, Zlyhania::default()))
}

fn plan_tv_s(tv: Option<&ZvukEdid>, volba: ZvukVystup, p: Povolenia) -> String {
    let (mut lepsie, mut neoverene, mut vypnute) = (Vec::new(), Vec::new(), Vec::new());
    if let Some(tv) = tv {
        let formaty: Vec<&str> =
            [(tv.ac3, "AC-3"), (tv.eac3, "E-AC-3")].into_iter().filter(|x| x.0).map(|x| x.1).collect();
        if !formaty.is_empty() {
            let t = format!("priechod {}", formaty.join(", "));
            match (p.priechod, volba) {
                (true, _) => lepsie.push(t),
                (false, ZvukVystup::Automaticky) => neoverene.push(t),
                (false, _) => vypnute.push(t),
            }
        }
        if tv.lpcm_kanalov > 2 {
            let t = format!("LPCM {} k.", tv.lpcm_kanalov);
            match (p.viac_kanalov, volba) {
                (true, _) => lepsie.push(t),
                (false, ZvukVystup::Stereo) => vypnute.push(t),
                (false, _) => neoverene.push(t),
            }
        }
    }
    let mut s = format!("zvuk_vystup={} → ", volba.kod());
    if lepsie.is_empty() {
        s += "stereo";
    } else {
        s += &format!("{}, inak stereo", lepsie.join(", "));
    }
    if !neoverene.is_empty() {
        s += &format!(" ({} zatiaľ neoverené)", neoverene.join(" a "));
    }
    if !vypnute.is_empty() {
        s += &format!(" ({} vypnuté voľbou)", vypnute.join(" a "));
    }
    s
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_media::r5::{FormatVzoriekHdmi, NastavenieHdmi};

    fn tv(lpcm: u8, ac3: bool, eac3: bool) -> ZvukEdid {
        ZvukEdid {
            lpcm_kanalov: lpcm,
            frekvencie: vec![32_000, 44_100, 48_000],
            max_bitov: 24,
            ac3,
            eac3,
            oneskorenie_ms: None,
        }
    }

    fn vy(frekvencie: &[u32], max_kanalov: u8) -> VystupZvuku {
        VystupZvuku {
            zariadenie: "pcmC0D0p".into(),
            meno: "hdmi".into(),
            formaty: vec![
                FormatVzoriekHdmi::S32Le,
                FormatVzoriekHdmi::S16Le,
                FormatVzoriekHdmi::Iec958PodramecLe,
            ],
            frekvencie: frekvencie.to_vec(),
            max_kanalov,
        }
    }

    /// **A (H244 Z2):** výstup len I2S (S905X3 – X96, Odroid) – priechod zatiaľ nie, ani pri TV s AC-3/E-AC-3;
    /// dôvod v denníku `priechod_i2s_neovereny`. Výstup s podrámcami IEC 60958 (RPi) priechod má.
    #[test]
    fn a_priechod_cez_i2s_zatial_nie() {
        let i2s = VystupZvuku {
            formaty: vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le],
            ..vy(&VSETKY, 8)
        };
        assert_eq!(vystup_vie_priechod(&i2s), PRIECHOD_I2S_OVERENY, "I2S len po overení úpravy jadra");
        assert!(vystup_vie_priechod(&vy(&VSETKY, 8)));
        let auto = Povolenia::pre(ZvukVystup::Automaticky, Zlyhania::default());
        let s = schopnosti_hdmi(&tv(2, true, true), &i2s, auto);
        let i2s_ok = PRIECHOD_I2S_OVERENY;
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (i2s_ok, i2s_ok), "I2S – stereo, kým nie je overené");
        let s = schopnosti_hdmi(&tv(2, true, true), &vy(&VSETKY, 8), auto);
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, true), "podrámce IEC 60958 – priechod");
        let pod = Podklad {
            tv: Some(tv(2, true, true)),
            analog: false,
            volba: ZvukVystup::Automaticky,
            odtlacok: None,
            zlyhania: Zlyhania::default(),
        };
        let d = dovod(&pod, Some(&i2s), &Kodek::Eac3, 6, "stereo");
        assert_eq!(d.ends_with(",priechod_i2s_neovereny"), !i2s_ok, "{d}");
    }

    const VSETKY: [u32; 7] = [32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000];

    /// Automatika podľa EDID: priechod → LPCM 5.1 → stereo; voľby stereo a priechod_vypnuty; ovládač bez 192 kHz.
    #[test]
    fn povolenia_a_schopnosti() {
        let auto = Povolenia::s(ZvukVystup::Automaticky, true, true);
        let s = schopnosti_hdmi(&tv(8, true, true), &vy(&VSETKY, 8), auto);
        assert_eq!((s.priechod_ac3, s.priechod_eac3, s.max_kanalov), (true, true, 8));
        let s = schopnosti_hdmi(&tv(8, true, true), &vy(&[44_100, 48_000], 8), auto);
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, false), "ovládač bez 192 kHz");
        let s = schopnosti_hdmi(&tv(2, false, false), &vy(&VSETKY, 8), auto);
        assert_eq!((s.priechod_ac3, s.priechod_eac3, s.max_kanalov), (false, false, 2), "TV len stereo");
        let bez = Povolenia::s(ZvukVystup::PriechodVypnuty, true, true);
        let s = schopnosti_hdmi(&tv(6, true, true), &vy(&VSETKY, 8), bez);
        assert_eq!((s.priechod_ac3, s.priechod_eac3, s.max_kanalov), (false, false, 6));
        let st = Povolenia::s(ZvukVystup::Stereo, true, true);
        let s = schopnosti_hdmi(&tv(8, true, true), &vy(&VSETKY, 8), st);
        assert_eq!((s.priechod_ac3, s.priechod_eac3, s.max_kanalov), (false, false, 2));
        // H239: priechod zapnutý, LPCM nad 2 kanály ešte nie
        let nic = Zlyhania::default();
        assert_eq!(Povolenia::pre(ZvukVystup::Automaticky, nic).priechod, PRIECHOD_OVERENY);
        assert_eq!(Povolenia::pre(ZvukVystup::Automaticky, nic).viac_kanalov, LPCM_VIAC_KANALOV_OVERENE);
        let s = schopnosti_hdmi(
            &tv(8, true, true),
            &vy(&VSETKY, 8),
            Povolenia::pre(ZvukVystup::Automaticky, nic),
        );
        assert_eq!(
            (s.priechod_ac3, s.priechod_eac3, s.max_kanalov),
            (true, true, 2),
            "H239: priechod, LPCM 2 k."
        );
        let st = stereo(&schopnosti_hdmi(&tv(8, true, true), &vy(&VSETKY, 8), auto));
        assert_eq!((st.priechod_ac3, st.priechod_eac3, st.max_kanalov), (false, false, 2));
    }

    fn info(cesta: CestaZvuku, kanalov: u8, kodek: Kodek) -> InfoZvuku {
        InfoZvuku {
            stopa: 1,
            kodek,
            cesta,
            nastavenie: NastavenieHdmi {
                format: FormatVzoriekHdmi::S16Le,
                frekvencia: 48_000,
                kanalov,
                pridelenie_cta: 0,
                stav_kanala: [0; 24],
                priechod: None,
            },
            zmiesane_v_dekoderi: false,
            vlastny_dekoder: true,
        }
    }

    /// Riadok `FILM_ZVUK cesta=… dovod=edid:…` – cesty a príčiny, prečo nie lepšia.
    #[test]
    fn cesta_a_dovod() {
        use orchidea_media::r5::DruhPriechodu;
        let p = |cesta, kanalov| info(cesta, kanalov, Kodek::Eac3);
        assert_eq!(cesta(&p(CestaZvuku::Priechod(DruhPriechodu::Eac3), 2)), "priechod");
        assert_eq!(cesta(&p(CestaZvuku::Pcm, 6)), "lpcm6");
        assert_eq!(cesta(&p(CestaZvuku::ZmiesanieNaStereo, 2)), "stereo");
        assert!(s_poistkou(&p(CestaZvuku::Pcm, 6)) && !s_poistkou(&p(CestaZvuku::Pcm, 2)));
        let pod = |volba| Podklad {
            tv: Some(tv(8, true, true)),
            analog: false,
            volba,
            odtlacok: None,
            zlyhania: Zlyhania::default(),
        };
        let v = vy(&VSETKY, 8);
        let auto = Povolenia::s(ZvukVystup::Automaticky, true, true);
        let neov = Povolenia::s(ZvukVystup::Automaticky, false, false);
        let d = |pod: &Podklad, vy: &VystupZvuku, cesta: &str, p| {
            dovod_s(pod, Some(vy), &Kodek::Eac3, 6, cesta, p)
        };
        assert_eq!(d(&pod(ZvukVystup::Automaticky), &v, "priechod", auto), "edid:lpcm8+ac3+eac3");
        assert_eq!(
            d(&pod(ZvukVystup::Automaticky), &v, "stereo", neov),
            "edid:lpcm8+ac3+eac3,priechod_neovereny,lpcm_neoverene"
        );
        assert_eq!(
            d(&pod(ZvukVystup::Automaticky), &vy(&[48_000], 8), "lpcm6", auto),
            "edid:lpcm8+ac3+eac3,ovladac_bez_192khz"
        );
        assert_eq!(d(&pod(ZvukVystup::Stereo), &v, "stereo", auto), "edid:lpcm8+ac3+eac3,volba_stereo");
        assert_eq!(
            d(&pod(ZvukVystup::PriechodVypnuty), &v, "lpcm6", auto),
            "edid:lpcm8+ac3+eac3,priechod_vypnuty"
        );
        // AAC 2.0 na stereo TV – nič lepšie
        let pod2 = Podklad { tv: Some(tv(2, false, false)), ..pod(ZvukVystup::Automaticky) };
        assert_eq!(dovod_s(&pod2, Some(&v), &Kodek::Aac, 2, "stereo", auto), "edid:lpcm2");
        assert_eq!(
            dovod(
                &Podklad { tv: None, analog: true, ..pod(ZvukVystup::Automaticky) },
                None,
                &Kodek::Aac,
                2,
                "stereo"
            ),
            "vystup:analog"
        );
        assert_eq!(
            riadok("stereo", None, "alsa:192000 Hz neprijal", ZvukVystup::Automaticky),
            "FILM_ZVUK cesta=stereo dovod=alsa:192000_Hz_neprijal volba=automaticky"
        );
        assert_eq!(edid_text(None), "ziadny");
    }

    /// Riadok `TV zvuk EDID` – čo automatika urobí.
    #[test]
    fn plan_pre_televizor() {
        let t = tv(8, true, true);
        let auto = Povolenia::s(ZvukVystup::Automaticky, true, true);
        let neov = Povolenia::s(ZvukVystup::Automaticky, false, false);
        assert_eq!(
            plan_tv_s(Some(&t), ZvukVystup::Automaticky, auto),
            "zvuk_vystup=automaticky → priechod AC-3, E-AC-3, LPCM 8 k., inak stereo"
        );
        assert_eq!(
            plan_tv_s(Some(&t), ZvukVystup::Automaticky, neov),
            "zvuk_vystup=automaticky → stereo (priechod AC-3, E-AC-3 a LPCM 8 k. zatiaľ neoverené)"
        );
        assert_eq!(
            plan_tv_s(Some(&t), ZvukVystup::Stereo, Povolenia::s(ZvukVystup::Stereo, true, true)),
            "zvuk_vystup=stereo → stereo (priechod AC-3, E-AC-3 a LPCM 8 k. vypnuté voľbou)"
        );
        assert_eq!(
            plan_tv_s(Some(&tv(2, false, false)), ZvukVystup::Automaticky, auto),
            "zvuk_vystup=automaticky → stereo"
        );
        assert_eq!(plan_tv_s(None, ZvukVystup::Automaticky, auto), "zvuk_vystup=automaticky → stereo");
    }

    /// Televízor vlastníka (denník 12. 12. 08:04, 02): LPCM 2 k., AC-3 6 k., E-AC-3 8 k.
    fn tv_vlastnika() -> ZvukEdid {
        ZvukEdid { frekvencie: vec![32_000, 44_100, 48_000], ..tv(2, true, true) }
    }

    /// **H239 – rozhodovanie automatiky:** EDID s AC-3 a E-AC-3 → priechod (AC-3 linkou 48 kHz, E-AC-3 192 kHz);
    /// zapamätané zlyhanie formátu → ten formát stereo (druhý ostáva); voľba Len stereo → stereo; televízor bez
    /// AC-3/E-AC-3 → stereo a riadok Nastavení sa neukáže.
    #[test]
    fn h239_rozhodovanie_automatiky() {
        let t = tv_vlastnika();
        let v = vy(&VSETKY, 8);
        let nic = Zlyhania::default();
        let s = schopnosti_hdmi(&t, &v, Povolenia::pre(ZvukVystup::Automaticky, nic));
        assert_eq!((s.priechod_ac3, s.priechod_eac3, s.max_kanalov), (true, true, 2), "EDID s AC-3 a E-AC-3");
        // zapamätané zlyhanie E-AC-3 na tomto televízore → E-AC-3 stereo, AC-3 priechodom
        let zly = Zlyhania { eac3: true, ac3: false };
        let s = schopnosti_hdmi(&t, &v, Povolenia::pre(ZvukVystup::Automaticky, zly));
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, false), "zapamätané zlyhanie E-AC-3");
        let obe = Zlyhania { eac3: true, ac3: true };
        let s = schopnosti_hdmi(&t, &v, Povolenia::pre(ZvukVystup::Automaticky, obe));
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (false, false), "zapamätané zlyhanie oboch");
        // voľba Len stereo (aj priechod_vypnuty) → stereo, zlyhania nehrajú rolu
        for volba in [ZvukVystup::Stereo, ZvukVystup::PriechodVypnuty] {
            let s = schopnosti_hdmi(&t, &v, Povolenia::pre(volba, nic));
            assert_eq!((s.priechod_ac3, s.priechod_eac3, s.max_kanalov), (false, false, 2), "{volba:?}");
        }
        // poistka a): ovládač bez 192 kHz → E-AC-3 náš dekodér, AC-3 priechodom
        let s = schopnosti_hdmi(&t, &vy(&[44_100, 48_000], 2), Povolenia::pre(ZvukVystup::Automaticky, nic));
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, false));
        // odmietnutie za behu → stereo (tie isté schopnosti bez priechodu)
        let st = stereo(&schopnosti_hdmi(&t, &v, Povolenia::pre(ZvukVystup::Automaticky, nic)));
        assert_eq!((st.priechod_ac3, st.priechod_eac3, st.max_kanalov), (false, false, 2), "odmietnutie");
        // riadok Nastavení: len keď televízor priechod vie; hodnota podľa voľby
        assert!(tv_vie_priechod(Some(&t)) && tv_vie_priechod(Some(&tv(2, true, false))));
        assert!(!tv_vie_priechod(Some(&tv(8, false, false))) && !tv_vie_priechod(None));
        assert!(priestorovy_zvuk(ZvukVystup::Automaticky));
        assert!(!priestorovy_zvuk(ZvukVystup::Stereo) && !priestorovy_zvuk(ZvukVystup::PriechodVypnuty));
        assert_eq!(
            (volba_z_riadku(true), volba_z_riadku(false)),
            (ZvukVystup::Automaticky, ZvukVystup::Stereo)
        );
    }

    /// **H239 – denník:** štart priechodu s formátom a rýchlosťou linky, odmietnutie (`priechod_odmietnuty:…`),
    /// zapamätané zlyhanie (`priechod_zlyhal_predtym`), voľba Len stereo, koniec s podtečeniami a chybami.
    #[test]
    fn h239_riadky_dennika() {
        use orchidea_media::r5::DruhPriechodu;
        let auto = ZvukVystup::Automaticky;
        let z = info(CestaZvuku::Priechod(DruhPriechodu::Eac3), 2, Kodek::Eac3);
        assert_eq!(cesta(&z), "priechod");
        let pod = Podklad {
            tv: Some(tv_vlastnika()),
            analog: false,
            volba: auto,
            odtlacok: Some("0123456789abcdef".into()),
            zlyhania: Zlyhania::default(),
        };
        let v = vy(&VSETKY, 2);
        let d = dovod(&pod, Some(&v), &Kodek::Eac3, 6, "priechod");
        assert_eq!(d, "edid:lpcm2+ac3+eac3");
        assert_eq!(
            riadok("priechod", Some((&Kodek::Eac3, 192_000)), &d, auto),
            "FILM_ZVUK cesta=priechod format=eac3 rychlost_hz=192000 dovod=edid:lpcm2+ac3+eac3 volba=automaticky"
        );
        assert_eq!(
            riadok("priechod", Some((&Kodek::Ac3, 48_000)), &d, auto),
            "FILM_ZVUK cesta=priechod format=ac3 rychlost_hz=48000 dovod=edid:lpcm2+ac3+eac3 volba=automaticky"
        );
        // stereo nemá formát ani rýchlosť
        assert!(!riadok("stereo", Some((&Kodek::Eac3, 48_000)), &d, auto).contains("format="));
        // poistka a), b): odmietnutie → stereo s dôvodom
        let p = dovod_poistky("priechod", "alsa", "IEC958 192000 Hz 2 k.: ovládač neprijal");
        assert_eq!(
            riadok("stereo", None, &p, auto),
            "FILM_ZVUK cesta=stereo dovod=priechod_odmietnuty:alsa:IEC958_192000_Hz_2_k.:_ovládač_neprijal \
             volba=automaticky"
        );
        assert_eq!(dovod_poistky("priechod", "hodiny", "x"), "priechod_odmietnuty:hodiny:x");
        assert_eq!(dovod_poistky("lpcm6", "alsa", "x"), "alsa:x");
        // zapamätané zlyhanie → stereo s dôvodom
        let zly = Podklad { zlyhania: Zlyhania { eac3: true, ac3: false }, ..pod.clone() };
        assert_eq!(
            dovod(&zly, Some(&v), &Kodek::Eac3, 6, "stereo"),
            "edid:lpcm2+ac3+eac3,priechod_zlyhal_predtym"
        );
        assert_eq!(dovod(&zly, Some(&v), &Kodek::Ac3, 6, "priechod"), "edid:lpcm2+ac3+eac3");
        // voľba Len stereo
        let st = Podklad { volba: ZvukVystup::Stereo, ..pod.clone() };
        assert_eq!(dovod(&st, Some(&v), &Kodek::Eac3, 6, "stereo"), "edid:lpcm2+ac3+eac3,volba_stereo");
        assert_eq!(
            riadok_konca(&Kodek::Eac3, 192_000, 1, 0, 2, 3),
            "FILM_ZVUK_PRIECHOD format=eac3 rychlost_hz=192000 podteceni=1 chyb=0 pauz=2 posunov=3"
        );
    }

    /// **H239 – poistka c:** pamäť zlyhaní podľa odtlačku EDID – text (formát, iný televízor, opakovanie, najviac
    /// [`NAJVIAC_ZLYHANI`]) a slot na karte (zapamätať, prečítať, zabudnúť pri zmene voľby).
    #[test]
    fn h239_pamat_zlyhani() {
        let a = odtlacok_edid(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
        let b = odtlacok_edid(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 1]);
        assert_eq!((a.len(), a.chars().all(|c| c.is_ascii_hexdigit())), (16, true));
        assert_ne!(a, b, "iný EDID – iný odtlačok");
        assert_eq!(odtlacok_edid(b"abc"), "ba7816bf8f01cfea", "SHA-256(\"abc\") – FIPS 180-4 príklad");
        let t = text_so_zlyhanim("", &a, &Kodek::Eac3).unwrap();
        assert_eq!(t, format!("{a} eac3\n"));
        assert_eq!(text_so_zlyhanim(&t, &a, &Kodek::Eac3), None, "už zapamätané");
        assert_eq!(text_so_zlyhanim(&t, &a, &Kodek::Aac), None, "AAC priechod nemá");
        assert_eq!(zlyhania_z_textu(&t, &a), Zlyhania { eac3: true, ac3: false });
        assert_eq!(zlyhania_z_textu(&t, &b), Zlyhania::default(), "iný televízor");
        let mut t = t;
        for i in 0..NAJVIAC_ZLYHANI + 5 {
            t = text_so_zlyhanim(&t, &format!("{i:016x}"), &Kodek::Ac3).unwrap();
        }
        assert_eq!(t.lines().count(), NAJVIAC_ZLYHANI);
        assert_eq!(zlyhania_z_textu(&t, &a), Zlyhania::default(), "najstaršie vypadlo");
        // slot na karte (priečinok)
        let d = std::env::temp_dir().join(format!("orchidea-h239-priechod-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = crate::s3::Priecinok(d.clone());
        assert_eq!(citaj_zlyhania(&m, &a).unwrap(), Zlyhania::default(), "nič zapamätané");
        zabudni_zlyhania(&m).unwrap();
        assert!(zapamataj_zlyhanie(&m, &a, &Kodek::Eac3).unwrap());
        assert!(!zapamataj_zlyhanie(&m, &a, &Kodek::Eac3).unwrap(), "druhýkrát sa nezapisuje");
        assert!(zapamataj_zlyhanie(&m, &a, &Kodek::Ac3).unwrap());
        assert_eq!(citaj_zlyhania(&m, &a).unwrap(), Zlyhania { eac3: true, ac3: true });
        assert_eq!(citaj_zlyhania(&m, &b).unwrap(), Zlyhania::default());
        zabudni_zlyhania(&m).unwrap();
        assert_eq!(citaj_zlyhania(&m, &a).unwrap(), Zlyhania::default(), "nová voľba – zabudnuté");
        let _ = std::fs::remove_dir_all(&d);
    }
}
