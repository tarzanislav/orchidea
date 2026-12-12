//! **H229 – automatický výber cesty zvuku filmu podľa EDID** (vlastník 12. 12. 00:22: „nejde iba o môj TV, ide
//! o všetky TV – zistí sa, či TV podporuje priechod, a použije sa; ak nepodporuje, treba niečo dobré“):
//!
//! 1. televízor alebo prijímač vie formát stopy (E-AC-3, AC-3 – CTA-861 krátky popis zvuku) → **priechod**
//!    IEC 61937 (procesor nedekóduje – najchladnejšie),
//! 2. inak vie LPCM s viac kanálmi a stopa má viac ako 2 → **náš dekodér → LPCM 5.1** (E-AC-3: dekodér H228
//!    s výstupom 5.1 – len podtok programu 0, `DekoderZvuku::vystupnych_kanalov`),
//! 3. inak → **náš dekodér → stereo LPCM** (ide vždy).
//!
//! Voľba `zvuk_vystup=automaticky|stereo|priechod_vypnuty` v SKLENIK.TXT (predvolené `automaticky`, bez riadku
//! v Nastaveniach TV). Samotný výber robí jadro prehrávania (`hdmi::PrevodnikZvuku`) podľa [`schopnosti_hdmi`].
//!
//! **Poistka:** priechod a LPCM nad 2 kanály sú v automatike za konštantami [`PRIECHOD_OVERENY`] a
//! [`LPCM_VIAC_KANALOV_OVERENE`] (`false`, kým ich A neoverí na skutočnom zariadení) – dovtedy automatika volí
//! stereo. Keď ovládač ALSA nastavenie odmietne (nie PCM, 192 kHz, viac kanálov) alebo zvukové hodiny stoja
//! (`PrudZvuku::over_pohyb`), prehrávač hneď prejde na náš dekodér a stereo ([`stereo`]) a zapíše to do denníka.
//!
//! Denník pri štarte filmu: `FILM_ZVUK cesta=priechod|lpcm6|stereo dovod=edid:lpcm2+ac3+eac3[,príčina]|alsa:…|hodiny:…
//! volba=automaticky|stereo|priechod_vypnuty`.

use crate::zvuk::film::{VystupZvuku, ZvukEdid};
use orchidea_media::Kodek;
use orchidea_media::hdmi::CestaZvuku;
use orchidea_media::prehravanie::InfoZvuku;
use orchidea_media::r5::SchopnostiHdmi;
use sklenik_karta::ZvukVystup;

/// Priechod AC-3 / E-AC-3 do televízora overený na skutočnom zariadení (A) – dovtedy ho automatika nezvolí.
pub const PRIECHOD_OVERENY: bool = false;

/// LPCM s viac ako 2 kanálmi (5.1, 7.1) overené na skutočnom zariadení (A) – dovtedy automatika zvolí stereo.
pub const LPCM_VIAC_KANALOV_OVERENE: bool = false;

/// Čo automatika smie (podľa voľby a overenia).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Povolenia {
    pub priechod: bool,
    pub viac_kanalov: bool,
}

impl Povolenia {
    /// Povolenia pre voľbu na karte a overené cesty ([`PRIECHOD_OVERENY`], [`LPCM_VIAC_KANALOV_OVERENE`]).
    pub fn pre(volba: ZvukVystup) -> Povolenia {
        Povolenia::s(volba, PRIECHOD_OVERENY, LPCM_VIAC_KANALOV_OVERENE)
    }

    fn s(volba: ZvukVystup, priechod_overeny: bool, lpcm_overene: bool) -> Povolenia {
        match volba {
            ZvukVystup::Automaticky => Povolenia { priechod: priechod_overeny, viac_kanalov: lpcm_overene },
            ZvukVystup::PriechodVypnuty => Povolenia { priechod: false, viac_kanalov: lpcm_overene },
            ZvukVystup::Stereo => Povolenia { priechod: false, viac_kanalov: false },
        }
    }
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
    let linka = |f: u32| vy.frekvencie.contains(&f);
    let kanalov = tv.lpcm_kanalov.min(vy.max_kanalov);
    SchopnostiHdmi {
        formaty: vy.formaty.clone(),
        max_kanalov: if p.viac_kanalov { kanalov } else { kanalov.min(2) },
        frekvencie: tv.frekvencie.iter().copied().filter(|f| vy.frekvencie.contains(f)).collect(),
        max_bitov: tv.max_bitov,
        priechod_ac3: p.priechod && tv.ac3 && linka(48_000),
        priechod_eac3: p.priechod && tv.eac3 && linka(192_000),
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
}

/// Dôvod zvolenej cesty `cesta` pre stopu `kodek` s `kanaly` kanálmi: `edid:<čo TV hlási>` a ak sa nezvolilo, čo by
/// televízor vedel, prečo: `volba_stereo`, `priechod_vypnuty`, `priechod_neovereny`, `ovladac_bez_192khz`,
/// `ovladac_bez_48khz`, `lpcm_neoverene`, `ovladac_2k`. Analógová karta: `vystup:analog`.
pub fn dovod(pod: &Podklad, vy: Option<&VystupZvuku>, kodek: &Kodek, kanaly: u8, cesta: &str) -> String {
    dovod_s(pod, vy, kodek, kanaly, cesta, Povolenia::pre(pod.volba))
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

/// Riadok denníka pri štarte filmu.
pub fn riadok(cesta: &str, dovod: &str, volba: ZvukVystup) -> String {
    format!("FILM_ZVUK cesta={cesta} dovod={} volba={}", dovod.replace(' ', "_"), volba.kod())
}

/// Čo automatika s televízorom urobí – do riadku `TV zvuk EDID` (Domov – ovládač ALSA tu nie je známy):
/// `zvuk_vystup=automaticky → stereo (priechod AC-3, E-AC-3 a LPCM 8 k. zatiaľ neoverené)`.
pub fn plan_tv(tv: Option<&ZvukEdid>, volba: ZvukVystup) -> String {
    plan_tv_s(tv, volba, Povolenia::pre(volba))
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
            formaty: vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le],
            frekvencie: frekvencie.to_vec(),
            max_kanalov,
        }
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
        // poistka: kým nie je overené, automatika volí stereo
        assert_eq!(Povolenia::pre(ZvukVystup::Automaticky).priechod, PRIECHOD_OVERENY);
        assert_eq!(Povolenia::pre(ZvukVystup::Automaticky).viac_kanalov, LPCM_VIAC_KANALOV_OVERENE);
        let s = schopnosti_hdmi(&tv(8, true, true), &vy(&VSETKY, 8), Povolenia::pre(ZvukVystup::Automaticky));
        if !PRIECHOD_OVERENY && !LPCM_VIAC_KANALOV_OVERENE {
            assert_eq!(
                (s.priechod_ac3, s.priechod_eac3, s.max_kanalov),
                (false, false, 2),
                "dnes vždy stereo"
            );
        }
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
        let pod = |volba| Podklad { tv: Some(tv(8, true, true)), analog: false, volba };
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
        let pod2 = Podklad { tv: Some(tv(2, false, false)), analog: false, volba: ZvukVystup::Automaticky };
        assert_eq!(dovod_s(&pod2, Some(&v), &Kodek::Aac, 2, "stereo", auto), "edid:lpcm2");
        assert_eq!(
            dovod(
                &Podklad { tv: None, analog: true, volba: ZvukVystup::Automaticky },
                None,
                &Kodek::Aac,
                2,
                "stereo"
            ),
            "vystup:analog"
        );
        assert_eq!(
            riadok("stereo", "alsa:192000 Hz neprijal", ZvukVystup::Automaticky),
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
}
