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
//! - **c)** zlyhanie b) sa zapamätá na karte podľa **odtlačku EDID** televízora ([`odtlacok_edid`], slot
//!   [`SLOT_ZLYHANI`] v `DOMOV/`) a nabudúce automatika na tomto televízore rovno zvolí stereo
//!   (`dovod=…,priechod_zlyhal_predtym`), kým používateľ nezmení voľbu ([`zabudni_zlyhania`]). **14. 12.:**
//!   zlyhanie a) (`alsa` – nastavenie odmietol ovládač krabičky) sa televízoru nepripisuje
//!   ([`pripisat_televizoru`]) – platí len do konca behu prehrávača; záznamy bez dôvodu (pred 14. 12.) sa ignorujú,
//! - **d)** televízor tok prijme a hrá ticho – to krabička nezistí: voľba **Len stereo** v Nastaveniach.
//!
//! **Bit „nie PCM“ cez I2S (X96, Amlogic TOHDMITX):** stav kanála IEC 60958 z jadra prehrávania sa pred otvorením PCM
//! zapíše do prvku ovládača HDMI „IEC958 Playback Default“ (`zvuk_cesta::stav_kanala_hdmi`, denník `FILM_ZVUK_STAV`);
//! pri konci priechodu a pri ďalšom PCM sa vráti na PCM; prvok nie je alebo zápis zlyhal → priechod sa nespustí
//! (poistka a, H244). Hlavné jadro dw-hdmi pri I2S berie len bajty 3 a 4 a bit NLPCM nenastaví (H244) – **H261:**
//! vlastná úprava jadra `sklenik-hdmi-zvuk.patch` pri ne-PCM nastaví NLPCM a zapíše celý stav kanála; KLÍČ povolí
//! priechod cez I2S len vtedy, keď jadro úpravu má a je zapnutá ([`jadro_nlpcm`] – prepínač [`PREPINAC_NLPCM`]).
//! Denník pri štarte priechodu: `ZVUK_PRIECHOD vystup=i2s jadro_nlpcm=ano kodek=eac3 rychlost=192000`
//! ([`riadok_priechodu`]).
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

/// **H261 – prepínač úpravy jadra** `sklenik-hdmi-zvuk.patch` (S905X3 – X96 Max Plus, Odroid C4; cesta od koreňa).
/// Hlavné jadro dw-hdmi pri I2S zapíše zo stavu kanála len bajty 3 a 4 a bit NLPCM nenastaví [F, zdroj Linux
/// 6.18.64] → televízor by dostal IEC 61937 ako PCM = hlasný šum. Úprava pri ne-PCM nastaví NLPCM (AUD_CONF2 bit 1)
/// a zapíše bajty 0–4; súbor je len v jadre s úpravou: `Y` = zapnutá, `N` = vypnutá (správanie hlavného jadra).
pub const PREPINAC_NLPCM: &str = "sys/module/dw_hdmi/parameters/sklenik_nlpcm";

/// **H261:** má jadro úpravu NLPCM pre I2S? `None` = jadro bez úpravy (súbor nie je), `Some(true)` = zapnutá,
/// `Some(false)` = vypnutá (`koren` = `/`, v skúškach dočasný priečinok).
pub fn jadro_nlpcm_v(koren: &std::path::Path) -> Option<bool> {
    match std::fs::read_to_string(koren.join(PREPINAC_NLPCM)).ok()?.trim() {
        "Y" | "1" => Some(true),
        _ => Some(false),
    }
}

/// **H261:** [`jadro_nlpcm_v`] tohto systému – číta sa raz pri štarte filmu (jeden malý súbor sysfs).
pub fn jadro_nlpcm() -> Option<bool> {
    jadro_nlpcm_v(std::path::Path::new("/"))
}

/// Text stavu úpravy jadra do denníka: `ano`, `vypnute`, `nie` (jadro bez úpravy).
pub fn text_nlpcm(jadro_nlpcm: Option<bool>) -> &'static str {
    match jadro_nlpcm {
        Some(true) => "ano",
        Some(false) => "vypnute",
        None => "nie",
    }
}

/// Výstup nesie podrámce IEC 60958 (RPi vc4-hdmi – bit „nie PCM“ je priamo v dátach); inak I2S.
pub fn vystup_s_podramcami(vy: &VystupZvuku) -> bool {
    vy.formaty.contains(&orchidea_media::r5::FormatVzoriekHdmi::Iec958PodramecLe)
}

/// Výstup vie priechod: podrámce IEC 60958 vždy; **H261:** I2S len s úpravou jadra NLPCM zapnutou
/// (`jadro_nlpcm` = [`jadro_nlpcm`]) – inak šum v televízore.
pub fn vystup_vie_priechod(vy: &VystupZvuku, jadro_nlpcm: Option<bool>) -> bool {
    vystup_s_podramcami(vy) || jadro_nlpcm == Some(true)
}

/// **H261:** riadok denníka pri štarte filmu s priechodom: `ZVUK_PRIECHOD vystup=i2s|iec958 jadro_nlpcm=ano|nie|vypnute
/// kodek=eac3|ac3 rychlost=192000|48000` (`i2s` = výstup bez podrámcov IEC 60958, `rychlost` = takt linky HDMI).
pub fn riadok_priechodu(i2s: bool, jadro_nlpcm: Option<bool>, kodek: &Kodek, rychlost: u32) -> String {
    format!(
        "ZVUK_PRIECHOD vystup={} jadro_nlpcm={} kodek={} rychlost={rychlost}",
        if i2s { "i2s" } else { "iec958" },
        text_nlpcm(jadro_nlpcm),
        kod_formatu(kodek).unwrap_or("-")
    )
}

/// **H324 – priechod E-AC-3 cez I2S (S905X3: 192 kHz, takt I2S 12,288 MHz) v automatike.** [F] 17. 12. na 02: dva
/// štarty, oba ticho, hoci N/CTS (24576 / 74251 a 148501), stav kanála (192 kHz, „nie PCM“), NLPCM aj dávky
/// IEC 61937 (rozhodca FFmpeg v CI) sedia; AC-3 pri 48 kHz hral v 3 zo 6 štartov. Kým skúška 19. 12. neukáže zvuk,
/// ostáva zapnuté (inak sa nedá overiť). **Jediný prepínač:** `false` → automatika na výstupe I2S dekóduje E-AC-3
/// naším dekodérom (stereo, `dovod=…,eac3_i2s_neovereny`), AC-3 ide ďalej priechodom; Raspberry Pi (podrámce
/// IEC 60958) sa to netýka.
pub const PRIECHOD_EAC3_I2S: bool = true;

/// **H331 – zostava s viac ako 2 reproduktormi** (soundbar, prijímač): blok Speaker Allocation v EDID hlási aj iné
/// reproduktory ako predné FL/FR. Televízor s 2 reproduktormi (len FL/FR alebo blok chýba) Dolby aj tak zmieša na
/// stereo – a [F] 19. 12. na 02 s televízorom vlastníka (EDID `reproduktory FL/FR`) bol priechod náhodný: AC-3 hral
/// v 1 z 10 štartov, E-AC-3 v 0 z 3, hoci registre (N/CTS, stav kanála, NLPCM) boli pri tichu aj pri zvuku zhodné;
/// „Len stereo“ (náš dekodér, PCM) hralo vždy. Preto automatika do takého televízora priechod **neposiela** –
/// dekóduje krabička (`dovod=…,tv_2_reproduktory` alebo `tv_bez_reproduktorov_v_edid`); priechod ostáva pre zostavy
/// s viac reproduktormi a pre výslovnú voľbu `zvuk_vystup=priechod` („Vždy Dolby do TV“).
pub fn viac_reproduktorov(tv: Option<&ZvukEdid>) -> bool {
    tv.and_then(|t| t.reproduktory).is_some_and(|r| r & 0x7E != 0)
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
    /// H261: úprava jadra NLPCM pre I2S ([`jadro_nlpcm`]) – bez nej priechod len cez podrámce IEC 60958
    pub jadro_nlpcm: Option<bool>,
    /// H324: priechod E-AC-3 aj cez I2S ([`PRIECHOD_EAC3_I2S`])
    pub eac3_i2s: bool,
    /// H331: priechod zvolený výslovne (`zvuk_vystup=priechod`) – aj do televízora s 2 reproduktormi
    /// ([`viac_reproduktorov`])
    pub vyslovny_priechod: bool,
}

impl Povolenia {
    /// Povolenia pre voľbu na karte a overené cesty ([`PRIECHOD_OVERENY`], [`LPCM_VIAC_KANALOV_OVERENE`]); H239:
    /// bez formátov, ktorých priechod na tomto televízore zlyhal; H261: priechod cez I2S podľa úpravy jadra.
    pub fn pre(volba: ZvukVystup, zlyhania: Zlyhania, jadro_nlpcm: Option<bool>) -> Povolenia {
        Povolenia {
            zlyhania,
            jadro_nlpcm,
            ..Povolenia::s(volba, PRIECHOD_OVERENY, LPCM_VIAC_KANALOV_OVERENE)
        }
    }

    fn s(volba: ZvukVystup, priechod_overeny: bool, lpcm_overene: bool) -> Povolenia {
        let (priechod, viac_kanalov) = match volba {
            ZvukVystup::Automaticky => (priechod_overeny, lpcm_overene),
            // H331: výslovná voľba používateľa – priechod bez ohľadu na overenie automatiky
            ZvukVystup::Priechod => (true, lpcm_overene),
            ZvukVystup::PriechodVypnuty => (false, lpcm_overene),
            ZvukVystup::Stereo => (false, false),
        };
        Povolenia {
            priechod,
            viac_kanalov,
            zlyhania: Zlyhania::default(),
            jadro_nlpcm: None,
            eac3_i2s: PRIECHOD_EAC3_I2S,
            vyslovny_priechod: volba == ZvukVystup::Priechod,
        }
    }

    /// **H331:** priechod do tohto televízora: výslovná voľba, alebo zostava s viac ako 2 reproduktormi.
    fn priechod_do(&self, tv: &ZvukEdid) -> bool {
        self.vyslovny_priechod || viac_reproduktorov(Some(tv))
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
/// (`priechod_vypnuty` – LPCM nad 2 kanály aj tak nie je overené – je tiež Len stereo). H331: výslovný priechod
/// („Vždy Dolby do TV“) je tretia voľba – [`vzdy_priechod`].
pub fn priestorovy_zvuk(volba: ZvukVystup) -> bool {
    volba == ZvukVystup::Automaticky
}

/// **H331:** voľba riadka Nastavení je „Vždy Dolby do TV“ (`zvuk_vystup=priechod`).
pub fn vzdy_priechod(volba: ZvukVystup) -> bool {
    volba == ZvukVystup::Priechod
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

/// **14. 12.:** zlyhanie priechodu s dôvodom `druh` ([`dovod_poistky`]: `alsa`, `hodiny`) sa smie pripísať
/// televízoru (zapamätať na karte). `alsa` nie – nastavenie odmietol ovládač krabičky (KLÍČ alebo jadro), nie
/// televízor; taký formát sa vynechá len do konca behu prehrávača. [F] 13. 12. chyba KLÍČa (typ prvku stavu
/// kanála) zapísala na 02 X96 Max Plus „priechod E-AC-3 na tomto TV zlyhal“.
pub fn pripisat_televizoru(druh: &str) -> bool {
    druh != "alsa"
}

/// Riadok pamäte rozdelený na (odtlačok, formát, dôvod); riadok bez dôvodu (zápis pred 14. 12., mohol byť aj
/// chybou krabičky) alebo s dôvodom, ktorý sa televízoru nepripisuje, je `None`.
fn riadok_zlyhania(r: &str) -> Option<(&str, &str, &str)> {
    let mut c = r.split_whitespace();
    let (o, f, d) = (c.next()?, c.next()?, c.next()?);
    pripisat_televizoru(d).then_some((o, f, d))
}

/// Zlyhania televízora s odtlačkom `odtlacok` z textu pamäte (riadky `<odtlačok> ac3|eac3 <dôvod>`).
pub fn zlyhania_z_textu(t: &str, odtlacok: &str) -> Zlyhania {
    let mut z = Zlyhania::default();
    for (o, f, _) in t.lines().filter_map(riadok_zlyhania) {
        if o != odtlacok {
            continue;
        }
        match f {
            "ac3" => z.ac3 = true,
            "eac3" => z.eac3 = true,
            _ => {}
        }
    }
    z
}

/// Text pamäte s novým zlyhaním (`None` = už tam je, kodek priechod nemá alebo dôvod `druh` sa televízoru
/// nepripisuje); najviac [`NAJVIAC_ZLYHANI`] riadkov – najstaršie vypadnú; riadky bez dôvodu (pred 14. 12.)
/// sa pri zápise vynechajú.
pub fn text_so_zlyhanim(t: &str, odtlacok: &str, kodek: &Kodek, druh: &str) -> Option<String> {
    let f = kod_formatu(kodek)?;
    if !pripisat_televizoru(druh) {
        return None;
    }
    let mut riadky: Vec<(&str, &str, &str)> = t.lines().filter_map(riadok_zlyhania).collect();
    if riadky.iter().any(|&(o, x, _)| o == odtlacok && x == f) {
        return None;
    }
    riadky.push((odtlacok, f, druh));
    let od = riadky.len().saturating_sub(NAJVIAC_ZLYHANI);
    Some(riadky[od..].iter().map(|(o, f, d)| format!("{o} {f} {d}\n")).collect())
}

/// Zlyhania televízora z karty (nič zapamätané alebo karta nejde = žiadne).
pub fn citaj_zlyhania<M: crate::s3::MiestoS3>(m: &M, odtlacok: &str) -> std::io::Result<Zlyhania> {
    let o = m.otvor()?;
    let t = crate::s3::citaj_slot(o.priecinok(), SLOT_ZLYHANI)?;
    Ok(t.map(|b| zlyhania_z_textu(&String::from_utf8_lossy(&b), odtlacok)).unwrap_or_default())
}

/// Zapamätá zlyhanie priechodu `kodek` s dôvodom `druh` na televízore `odtlacok` (`Ok(false)` = už bolo
/// zapamätané alebo sa televízoru nepripisuje – [`pripisat_televizoru`]).
pub fn zapamataj_zlyhanie<M: crate::s3::MiestoS3>(
    m: &M,
    odtlacok: &str,
    kodek: &Kodek,
    druh: &str,
) -> std::io::Result<bool> {
    if !pripisat_televizoru(druh) {
        return Ok(false);
    }
    let o = m.otvor()?;
    let t = crate::s3::citaj_slot(o.priecinok(), SLOT_ZLYHANI)?
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    match text_so_zlyhanim(&t, odtlacok, kodek, druh) {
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
    // A (H244 Z2): bez podrámcov IEC 60958 (I2S) priechod len s úpravou jadra NLPCM (H261) – inak šum v televízore
    let linka = |f: u32| vystup_vie_priechod(vy, p.jadro_nlpcm) && vy.frekvencie.contains(&f);
    let kanalov = tv.lpcm_kanalov.min(vy.max_kanalov);
    SchopnostiHdmi {
        formaty: vy.formaty.clone(),
        max_kanalov: if p.viac_kanalov { kanalov } else { kanalov.min(2) },
        frekvencie: tv.frekvencie.iter().copied().filter(|f| vy.frekvencie.contains(f)).collect(),
        max_bitov: tv.max_bitov,
        // H331: do televízora s 2 reproduktormi priechod len na výslovnú voľbu ([`viac_reproduktorov`])
        priechod_ac3: p.priechod_pre(&Kodek::Ac3) && p.priechod_do(tv) && tv.ac3 && linka(48_000),
        // H324: E-AC-3 cez I2S len s povolením ([`PRIECHOD_EAC3_I2S`]); podrámce IEC 60958 vždy
        priechod_eac3: p.priechod_pre(&Kodek::Eac3)
            && p.priechod_do(tv)
            && tv.eac3
            && linka(192_000)
            && (p.eac3_i2s || vystup_s_podramcami(vy)),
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
    /// H261: úprava jadra NLPCM pre I2S ([`jadro_nlpcm`])
    pub jadro_nlpcm: Option<bool>,
}

/// Dôvod zvolenej cesty `cesta` pre stopu `kodek` s `kanaly` kanálmi: `edid:<čo TV hlási>` a ak sa nezvolilo, čo by
/// televízor vedel, prečo: `volba_stereo`, `priechod_vypnuty`, `priechod_neovereny`, H239 `priechod_zlyhal_predtym`
/// (zapamätané zlyhanie na tomto televízore), H261 `jadro_bez_nlpcm` / `nlpcm_vypnute` (I2S bez úpravy jadra),
/// H324 `eac3_i2s_neovereny` (E-AC-3 cez I2S vypnuté – [`PRIECHOD_EAC3_I2S`]), H331 `tv_2_reproduktory` (EDID hlási
/// len FL/FR) / `tv_bez_reproduktorov_v_edid` (blok Speaker Allocation chýba) – automatika do takého televízora
/// Dolby neposiela, dekóduje krabička ([`viac_reproduktorov`]),
/// `ovladac_bez_192khz`, `ovladac_bez_48khz`, `lpcm_neoverene`, `ovladac_2k`. Analógová karta: `vystup:analog`.
pub fn dovod(pod: &Podklad, vy: Option<&VystupZvuku>, kodek: &Kodek, kanaly: u8, cesta: &str) -> String {
    dovod_s(pod, vy, kodek, kanaly, cesta, Povolenia::pre(pod.volba, pod.zlyhania, pod.jadro_nlpcm))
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
            ZvukVystup::Automaticky | ZvukVystup::Priechod if !p.priechod => "priechod_neovereny",
            // H331: televízor s 2 reproduktormi – automatika Dolby neposiela (výslovná voľba áno)
            ZvukVystup::Automaticky if !p.priechod_do(tv) => {
                if tv.reproduktory.is_some() {
                    "tv_2_reproduktory"
                } else {
                    "tv_bez_reproduktorov_v_edid"
                }
            }
            ZvukVystup::Automaticky | ZvukVystup::Priechod
                if vy.is_some_and(|v| !vystup_vie_priechod(v, p.jadro_nlpcm)) =>
            {
                if p.jadro_nlpcm.is_none() {
                    "jadro_bez_nlpcm"
                } else {
                    "nlpcm_vypnute"
                }
            }
            ZvukVystup::Automaticky | ZvukVystup::Priechod if !p.priechod_pre(kodek) => {
                "priechod_zlyhal_predtym"
            }
            ZvukVystup::Automaticky | ZvukVystup::Priechod
                if *kodek == Kodek::Eac3 && !p.eac3_i2s && vy.is_some_and(|v| !vystup_s_podramcami(v)) =>
            {
                "eac3_i2s_neovereny"
            }
            ZvukVystup::Automaticky | ZvukVystup::Priechod if *kodek == Kodek::Eac3 && !linka(192_000) => {
                "ovladac_bez_192khz"
            }
            ZvukVystup::Automaticky | ZvukVystup::Priechod if !linka(48_000) => "ovladac_bez_48khz",
            ZvukVystup::Automaticky | ZvukVystup::Priechod => "priechod_neprijaty",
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
/// zlyhaná pauza): `FILM_ZVUK_PRIECHOD format=eac3 rychlost_hz=192000 podteceni=0 chyb=0 pauz=2 posunov=1
/// zastaveni=3`. **H310b:** `zastaveni` = koľkokrát sa bežiaci prúd zastavil a znova spustil (pauza, posun, strážca,
/// poistka, podtečenie) – na Amlogic vtedy stoja takty I2S do vysielača HDMI.
pub fn riadok_konca(
    kodek: &Kodek,
    rychlost_hz: u32,
    podteceni: u32,
    chyb: u32,
    (pauz, posunov, zastaveni): (u32, u32, u32),
) -> String {
    format!(
        "FILM_ZVUK_PRIECHOD format={} rychlost_hz={rychlost_hz} podteceni={podteceni} chyb={chyb} pauz={pauz} \
         posunov={posunov} zastaveni={zastaveni}",
        kod_formatu(kodek).unwrap_or("-")
    )
}

/// Čo automatika s televízorom urobí – do riadku `TV zvuk EDID` (Domov – ovládač ALSA tu nie je známy):
/// `zvuk_vystup=automaticky → stereo (priechod AC-3, E-AC-3 a LPCM 8 k. zatiaľ neoverené)`.
pub fn plan_tv(tv: Option<&ZvukEdid>, volba: ZvukVystup) -> String {
    plan_tv_s(tv, volba, Povolenia::pre(volba, Zlyhania::default(), None))
}

fn plan_tv_s(tv: Option<&ZvukEdid>, volba: ZvukVystup, p: Povolenia) -> String {
    let (mut lepsie, mut neoverene, mut vypnute) = (Vec::new(), Vec::new(), Vec::new());
    let mut dve = false;
    if let Some(tv) = tv {
        let formaty: Vec<&str> =
            [(tv.ac3, "AC-3"), (tv.eac3, "E-AC-3")].into_iter().filter(|x| x.0).map(|x| x.1).collect();
        if !formaty.is_empty() {
            let t = format!("priechod {}", formaty.join(", "));
            match (p.priechod, volba) {
                // H331: televízor s 2 reproduktormi – Dolby dekóduje krabička, priechod len na výslovnú voľbu
                (true, _) if !p.priechod_do(tv) => dve = true,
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
    if dve {
        s += " (H331: televízor hlási najviac 2 reproduktory – Dolby dekóduje krabička; priechod len voľbou \
              zvuk_vystup=priechod)";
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
            // zostava 5.1 (FL/FR, LFE, FC, RL/RR) – staršie skúšky priechodu; 2 reproduktory skúša H331 nižšie
            reproduktory: Some(0x0F),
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

    /// **H324 – prepínač E-AC-3 cez I2S** ([`PRIECHOD_EAC3_I2S`]): vypnutý → na výstupe I2S ide E-AC-3 naším
    /// dekodérom (dôvod `eac3_i2s_neovereny`), AC-3 ďalej priechodom; výstup s podrámcami IEC 60958 (RPi) bez zmeny.
    /// Dnes je zapnutý – skúška 19. 12.
    #[test]
    fn h324_eac3_cez_i2s() {
        let i2s = VystupZvuku {
            formaty: vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le],
            ..vy(&VSETKY, 8)
        };
        let t = tv(2, true, true);
        let auto = Povolenia::pre(ZvukVystup::Automaticky, Zlyhania::default(), Some(true));
        assert_eq!(auto.eac3_i2s, PRIECHOD_EAC3_I2S);
        let s = schopnosti_hdmi(&t, &i2s, Povolenia { eac3_i2s: true, ..auto });
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, true));
        let bez = Povolenia { eac3_i2s: false, ..auto };
        let s = schopnosti_hdmi(&t, &i2s, bez);
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, false), "I2S: E-AC-3 dekódovať, AC-3 priechod");
        let s = schopnosti_hdmi(&t, &vy(&VSETKY, 8), bez);
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, true), "podrámce IEC 60958 bez zmeny");
        let pod = Podklad {
            tv: Some(t),
            analog: false,
            volba: ZvukVystup::Automaticky,
            odtlacok: None,
            zlyhania: Zlyhania::default(),
            jadro_nlpcm: Some(true),
        };
        assert_eq!(
            dovod_s(&pod, Some(&i2s), &Kodek::Eac3, 6, "stereo", bez),
            "edid:lpcm2+ac3+eac3,eac3_i2s_neovereny"
        );
        assert_eq!(dovod_s(&pod, Some(&i2s), &Kodek::Ac3, 6, "priechod", bez), "edid:lpcm2+ac3+eac3");
    }

    /// **H261 – priechod cez I2S podľa úpravy jadra** (S905X3 – X96, Odroid): jadro bez úpravy alebo s vypnutou
    /// úpravou → stereo, dôvod `jadro_bez_nlpcm` / `nlpcm_vypnute`; s úpravou zapnutou → priechod AC-3 (48 kHz)
    /// a E-AC-3 (192 kHz). Výstup s podrámcami IEC 60958 (RPi) priechod má vždy. Zapamätané zlyhanie platí ďalej.
    #[test]
    fn h261_priechod_cez_i2s_podla_jadra() {
        let i2s = VystupZvuku {
            formaty: vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le],
            ..vy(&VSETKY, 8)
        };
        for (jadro, ok) in [(None, false), (Some(false), false), (Some(true), true)] {
            assert_eq!(vystup_vie_priechod(&i2s, jadro), ok, "I2S, jadro {jadro:?}");
            assert!(vystup_vie_priechod(&vy(&VSETKY, 8), jadro), "podrámce IEC 60958 vždy");
            let auto = Povolenia::pre(ZvukVystup::Automaticky, Zlyhania::default(), jadro);
            let s = schopnosti_hdmi(&tv(2, true, true), &i2s, auto);
            assert_eq!((s.priechod_ac3, s.priechod_eac3), (ok, ok), "I2S, jadro {jadro:?}");
            let s = schopnosti_hdmi(&tv(2, true, true), &vy(&VSETKY, 8), auto);
            assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, true), "podrámce IEC 60958 – priechod");
        }
        let pod = |jadro_nlpcm| Podklad {
            tv: Some(tv(2, true, true)),
            analog: false,
            volba: ZvukVystup::Automaticky,
            odtlacok: None,
            zlyhania: Zlyhania::default(),
            jadro_nlpcm,
        };
        assert_eq!(
            dovod(&pod(None), Some(&i2s), &Kodek::Eac3, 6, "stereo"),
            "edid:lpcm2+ac3+eac3,jadro_bez_nlpcm"
        );
        assert_eq!(
            dovod(&pod(Some(false)), Some(&i2s), &Kodek::Ac3, 6, "stereo"),
            "edid:lpcm2+ac3+eac3,nlpcm_vypnute"
        );
        assert_eq!(dovod(&pod(Some(true)), Some(&i2s), &Kodek::Eac3, 6, "priechod"), "edid:lpcm2+ac3+eac3");
        // ovládač bez 192 kHz: E-AC-3 nie, AC-3 áno (aj s úpravou jadra)
        let i2s48 = VystupZvuku { frekvencie: vec![44_100, 48_000], ..i2s.clone() };
        let auto = Povolenia::pre(ZvukVystup::Automaticky, Zlyhania::default(), Some(true));
        let s = schopnosti_hdmi(&tv(2, true, true), &i2s48, auto);
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, false));
        // pamäť zlyhaní (slot „priechod“) platí aj pre I2S: TV nič nehrala → nabudúce stereo
        let zly = Povolenia::pre(ZvukVystup::Automaticky, Zlyhania { ac3: false, eac3: true }, Some(true));
        let s = schopnosti_hdmi(&tv(2, true, true), &i2s, zly);
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, false), "zapamätané zlyhanie E-AC-3");
        let zp = Podklad { zlyhania: Zlyhania { ac3: false, eac3: true }, ..pod(Some(true)) };
        assert_eq!(
            dovod(&zp, Some(&i2s), &Kodek::Eac3, 6, "stereo"),
            "edid:lpcm2+ac3+eac3,priechod_zlyhal_predtym"
        );
        // odmietnutie za behu (poistka a, b) → tie isté schopnosti bez priechodu
        let st = stereo(&schopnosti_hdmi(&tv(2, true, true), &i2s, auto));
        assert_eq!((st.priechod_ac3, st.priechod_eac3, st.max_kanalov), (false, false, 2));
        // voľba Len stereo – ani s úpravou jadra
        let s = schopnosti_hdmi(
            &tv(2, true, true),
            &i2s,
            Povolenia::pre(ZvukVystup::Stereo, Zlyhania::default(), Some(true)),
        );
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (false, false));
    }

    /// **H261:** prepínač jadra zo sysfs (súbor nie je = jadro bez úpravy) a riadok denníka `ZVUK_PRIECHOD`.
    #[test]
    fn h261_prepinac_jadra_a_dennik() {
        let d = std::env::temp_dir().join(format!("orchidea-h261-nlpcm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(jadro_nlpcm_v(&d), None, "jadro bez úpravy");
        let s = d.join(PREPINAC_NLPCM);
        std::fs::create_dir_all(s.parent().unwrap()).unwrap();
        std::fs::write(&s, "Y\n").unwrap();
        assert_eq!(jadro_nlpcm_v(&d), Some(true));
        std::fs::write(&s, "N\n").unwrap();
        assert_eq!(jadro_nlpcm_v(&d), Some(false));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(
            riadok_priechodu(true, Some(true), &Kodek::Eac3, 192_000),
            "ZVUK_PRIECHOD vystup=i2s jadro_nlpcm=ano kodek=eac3 rychlost=192000"
        );
        assert_eq!(
            riadok_priechodu(false, None, &Kodek::Ac3, 48_000),
            "ZVUK_PRIECHOD vystup=iec958 jadro_nlpcm=nie kodek=ac3 rychlost=48000"
        );
        assert_eq!(text_nlpcm(Some(false)), "vypnute");
        // stav kanála pre prvok „IEC958 Playback Default“ (I2S) aj podrámce (RPi) – ten istý: bajt 0 „nie PCM“,
        // bajt 3 frekvencia linky (AC-3 48 kHz, E-AC-3 192 kHz – IEC 61937-3), bajt 4 dĺžka slova neuvedená
        let ac3 = orchidea_media::hdmi::stav_kanala(false, 48_000, 16);
        let eac3 = orchidea_media::hdmi::stav_kanala(false, 192_000, 16);
        assert_eq!(&ac3[..5], &[0x06, 0, 0, 0x02, 0]);
        assert_eq!(&eac3[..5], &[0x06, 0, 0, 0x0E, 0]);
        assert_ne!(ac3[0] & crate::zvuk_cesta::AES0_NIE_PCM, 0);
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
        assert_eq!(Povolenia::pre(ZvukVystup::Automaticky, nic, None).priechod, PRIECHOD_OVERENY);
        assert_eq!(
            Povolenia::pre(ZvukVystup::Automaticky, nic, None).viac_kanalov,
            LPCM_VIAC_KANALOV_OVERENE
        );
        let s = schopnosti_hdmi(
            &tv(8, true, true),
            &vy(&VSETKY, 8),
            Povolenia::pre(ZvukVystup::Automaticky, nic, None),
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
            jadro_nlpcm: None,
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
        let s = schopnosti_hdmi(&t, &v, Povolenia::pre(ZvukVystup::Automaticky, nic, None));
        assert_eq!((s.priechod_ac3, s.priechod_eac3, s.max_kanalov), (true, true, 2), "EDID s AC-3 a E-AC-3");
        // zapamätané zlyhanie E-AC-3 na tomto televízore → E-AC-3 stereo, AC-3 priechodom
        let zly = Zlyhania { eac3: true, ac3: false };
        let s = schopnosti_hdmi(&t, &v, Povolenia::pre(ZvukVystup::Automaticky, zly, None));
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, false), "zapamätané zlyhanie E-AC-3");
        let obe = Zlyhania { eac3: true, ac3: true };
        let s = schopnosti_hdmi(&t, &v, Povolenia::pre(ZvukVystup::Automaticky, obe, None));
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (false, false), "zapamätané zlyhanie oboch");
        // voľba Len stereo (aj priechod_vypnuty) → stereo, zlyhania nehrajú rolu
        for volba in [ZvukVystup::Stereo, ZvukVystup::PriechodVypnuty] {
            let s = schopnosti_hdmi(&t, &v, Povolenia::pre(volba, nic, None));
            assert_eq!((s.priechod_ac3, s.priechod_eac3, s.max_kanalov), (false, false, 2), "{volba:?}");
        }
        // poistka a): ovládač bez 192 kHz → E-AC-3 náš dekodér, AC-3 priechodom
        let s = schopnosti_hdmi(
            &t,
            &vy(&[44_100, 48_000], 2),
            Povolenia::pre(ZvukVystup::Automaticky, nic, None),
        );
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, false));
        // odmietnutie za behu → stereo (tie isté schopnosti bez priechodu)
        let st = stereo(&schopnosti_hdmi(&t, &v, Povolenia::pre(ZvukVystup::Automaticky, nic, None)));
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

    /// **H331 – televízor s 2 reproduktormi** (EDID vlastníka 19. 12.: LPCM 2 k., AC-3, E-AC-3, `reproduktory FL/FR`):
    /// automatika Dolby neposiela – dekóduje krabička do sterea PCM, s dôvodom v denníku; zostava s viac
    /// reproduktormi (soundbar, prijímač) priechod dostane; výslovná voľba `zvuk_vystup=priechod` ho pošle aj do
    /// televízora s 2 reproduktormi; blok Speaker Allocation chýba → ako 2 reproduktory.
    #[test]
    fn h331_tv_s_dvoma_reproduktormi_dekoduje_krabicka() {
        let v = vy(&VSETKY, 2);
        let nic = Zlyhania::default();
        let dva = ZvukEdid { reproduktory: Some(0x01), ..tv(2, true, true) };
        let bez = ZvukEdid { reproduktory: None, ..tv(2, true, true) };
        let soundbar = ZvukEdid { reproduktory: Some(0x07), ..tv(2, true, true) };
        assert!(
            !viac_reproduktorov(Some(&dva)) && !viac_reproduktorov(Some(&bez)) && !viac_reproduktorov(None)
        );
        assert!(viac_reproduktorov(Some(&soundbar)));
        assert!(
            viac_reproduktorov(Some(&ZvukEdid { reproduktory: Some(0x02), ..dva.clone() })),
            "aj len LFE navyše"
        );
        let auto = Povolenia::pre(ZvukVystup::Automaticky, nic, Some(true));
        for (meno, t, caka) in
            [("FL/FR", &dva, false), ("bez bloku", &bez, false), ("soundbar", &soundbar, true)]
        {
            let s = schopnosti_hdmi(t, &v, auto);
            assert_eq!((s.priechod_ac3, s.priechod_eac3), (caka, caka), "automatika, {meno}");
            assert_eq!(s.max_kanalov, 2, "{meno}");
        }
        // výslovná voľba: priechod aj do televízora s 2 reproduktormi; Len stereo ostáva stereo
        let vyslovne = Povolenia::pre(ZvukVystup::Priechod, nic, Some(true));
        assert!(vyslovne.vyslovny_priechod && !auto.vyslovny_priechod);
        let s = schopnosti_hdmi(&dva, &v, vyslovne);
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (true, true), "výslovná voľba");
        let s = schopnosti_hdmi(&dva, &v, Povolenia::pre(ZvukVystup::Stereo, nic, Some(true)));
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (false, false));
        // bez úpravy jadra NLPCM ani výslovná voľba cez I2S nepošle (šum) – poistka H261 platí ďalej
        let i2s = VystupZvuku { formaty: vec![FormatVzoriekHdmi::S32Le], ..v.clone() };
        let s = schopnosti_hdmi(&dva, &i2s, Povolenia::pre(ZvukVystup::Priechod, nic, None));
        assert_eq!((s.priechod_ac3, s.priechod_eac3), (false, false), "I2S bez NLPCM");
        // denník: dôvod pri štarte filmu
        let pod = |tv: &ZvukEdid, volba| Podklad {
            tv: Some(tv.clone()),
            analog: false,
            volba,
            odtlacok: None,
            zlyhania: nic,
            jadro_nlpcm: Some(true),
        };
        let d = dovod(&pod(&dva, ZvukVystup::Automaticky), Some(&v), &Kodek::Ac3, 6, "stereo");
        assert_eq!(d, "edid:lpcm2+ac3+eac3,tv_2_reproduktory");
        assert_eq!(
            riadok("stereo", None, &d, ZvukVystup::Automaticky),
            "FILM_ZVUK cesta=stereo dovod=edid:lpcm2+ac3+eac3,tv_2_reproduktory volba=automaticky"
        );
        assert_eq!(
            dovod(&pod(&bez, ZvukVystup::Automaticky), Some(&v), &Kodek::Eac3, 6, "stereo"),
            "edid:lpcm2+ac3+eac3,tv_bez_reproduktorov_v_edid"
        );
        assert_eq!(
            dovod(&pod(&dva, ZvukVystup::Priechod), Some(&v), &Kodek::Eac3, 6, "priechod"),
            "edid:lpcm2+ac3+eac3"
        );
        assert_eq!(
            dovod(&pod(&soundbar, ZvukVystup::Automaticky), Some(&v), &Kodek::Ac3, 6, "priechod"),
            "edid:lpcm2+ac3+eac3"
        );
        // riadok „TV zvuk EDID“ (Domov): čo automatika urobí
        let plan = plan_tv(Some(&dva), ZvukVystup::Automaticky);
        assert!(
            plan.starts_with("zvuk_vystup=automaticky → stereo") && plan.contains("2 reproduktory"),
            "{plan}"
        );
        assert_eq!(
            plan_tv(Some(&dva), ZvukVystup::Priechod),
            "zvuk_vystup=priechod → priechod AC-3, E-AC-3, inak stereo (LPCM 2 k. …)"
                .split(" (LPCM")
                .next()
                .unwrap()
        );
        assert!(
            plan_tv(Some(&soundbar), ZvukVystup::Automaticky).contains("priechod AC-3, E-AC-3, inak stereo")
        );
        // voľby riadka Nastavení
        assert!(vzdy_priechod(ZvukVystup::Priechod) && !vzdy_priechod(ZvukVystup::Automaticky));
        assert!(!priestorovy_zvuk(ZvukVystup::Priechod));
    }

    /// **H331:** blok Speaker Allocation (značka 4) z EDID – televízor s FL/FR, zostava 5.1, EDID bez bloku.
    #[test]
    fn h331_reproduktory_z_edid() {
        let edid = |bloky: &[u8]| {
            let mut e = vec![0u8; 256];
            e[128] = 0x02;
            e[129] = 0x03;
            e[130] = (4 + bloky.len()) as u8;
            e[131] = 0x40;
            e[132..132 + bloky.len()].copy_from_slice(bloky);
            e
        };
        // popis zvuku: LPCM 2 k. 48 kHz 16 b + AC-3 6 k.; reproduktory FL/FR
        let sad = [0x26, 0x09, 0x04, 0x01, 0x15, 0x04, 0x50];
        let mut dva = sad.to_vec();
        dva.extend([0x83, 0x01, 0x00, 0x00]);
        let z = crate::zvuk::film::zvuk_z_edid(&edid(&dva)).unwrap();
        assert_eq!((z.reproduktory, z.ac3, z.lpcm_kanalov), (Some(0x01), true, 2));
        assert!(!viac_reproduktorov(Some(&z)));
        let mut viac = sad.to_vec();
        viac.extend([0x83, 0x0F, 0x00, 0x00]);
        let z = crate::zvuk::film::zvuk_z_edid(&edid(&viac)).unwrap();
        assert_eq!(z.reproduktory, Some(0x0F));
        assert!(viac_reproduktorov(Some(&z)));
        let z = crate::zvuk::film::zvuk_z_edid(&edid(&sad)).unwrap();
        assert_eq!(z.reproduktory, None, "blok chýba");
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
            jadro_nlpcm: None,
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
            riadok_konca(&Kodek::Eac3, 192_000, 1, 0, (2, 3, 4)),
            "FILM_ZVUK_PRIECHOD format=eac3 rychlost_hz=192000 podteceni=1 chyb=0 pauz=2 posunov=3 zastaveni=4"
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
        let t = text_so_zlyhanim("", &a, &Kodek::Eac3, "hodiny").unwrap();
        assert_eq!(t, format!("{a} eac3 hodiny\n"));
        assert_eq!(text_so_zlyhanim(&t, &a, &Kodek::Eac3, "hodiny"), None, "už zapamätané");
        assert_eq!(text_so_zlyhanim(&t, &a, &Kodek::Aac, "hodiny"), None, "AAC priechod nemá");
        assert_eq!(
            text_so_zlyhanim("", &a, &Kodek::Eac3, "alsa"),
            None,
            "14. 12.: ovládač krabičky – nie TV"
        );
        assert_eq!(zlyhania_z_textu(&t, &a), Zlyhania { eac3: true, ac3: false });
        assert_eq!(zlyhania_z_textu(&t, &b), Zlyhania::default(), "iný televízor");
        // 14. 12.: záznam bez dôvodu (13. 12. na 02 – chyba KLÍČa) sa ignoruje a pri ďalšom zápise vypadne
        let stary = format!("{a} eac3\n");
        assert_eq!(zlyhania_z_textu(&stary, &a), Zlyhania::default(), "starý záznam bez dôvodu");
        assert_eq!(zlyhania_z_textu(&format!("{a} eac3 alsa\n"), &a), Zlyhania::default());
        assert_eq!(text_so_zlyhanim(&stary, &b, &Kodek::Ac3, "hodiny").unwrap(), format!("{b} ac3 hodiny\n"));
        let mut t = t;
        for i in 0..NAJVIAC_ZLYHANI + 5 {
            t = text_so_zlyhanim(&t, &format!("{i:016x}"), &Kodek::Ac3, "hodiny").unwrap();
        }
        assert_eq!(t.lines().count(), NAJVIAC_ZLYHANI);
        assert_eq!(zlyhania_z_textu(&t, &a), Zlyhania::default(), "najstaršie vypadlo");
        // slot na karte (priečinok)
        let d = std::env::temp_dir().join(format!("orchidea-h239-priechod-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = crate::s3::Priecinok(d.clone());
        assert_eq!(citaj_zlyhania(&m, &a).unwrap(), Zlyhania::default(), "nič zapamätané");
        zabudni_zlyhania(&m).unwrap();
        assert!(!zapamataj_zlyhanie(&m, &a, &Kodek::Eac3, "alsa").unwrap(), "ovládač krabičky sa nezapisuje");
        assert_eq!(citaj_zlyhania(&m, &a).unwrap(), Zlyhania::default());
        assert!(zapamataj_zlyhanie(&m, &a, &Kodek::Eac3, "hodiny").unwrap());
        assert!(!zapamataj_zlyhanie(&m, &a, &Kodek::Eac3, "hodiny").unwrap(), "druhýkrát sa nezapisuje");
        assert!(zapamataj_zlyhanie(&m, &a, &Kodek::Ac3, "hodiny").unwrap());
        assert_eq!(citaj_zlyhania(&m, &a).unwrap(), Zlyhania { eac3: true, ac3: true });
        assert_eq!(citaj_zlyhania(&m, &b).unwrap(), Zlyhania::default());
        zabudni_zlyhania(&m).unwrap();
        assert_eq!(citaj_zlyhania(&m, &a).unwrap(), Zlyhania::default(), "nová voľba – zabudnuté");
        let _ = std::fs::remove_dir_all(&d);
    }
}
