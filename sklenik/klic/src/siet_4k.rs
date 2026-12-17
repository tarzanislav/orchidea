//! **H303 (A, 17. 12. 2026) – gigabit len keď ho film potrebuje (4K).**
//!
//! Vlastník 17. 12. 8:26: „A ako to bude s 4K filmami? Pri 100 Mb sieti to asi nepôjde.“ H300 dal čip siete bez
//! úsporného režimu EEE (IP1001 na 02 X96) natrvalo na 100 Mb/s – gigabit tam pridáva ~+9 °C (nočný pokus 17. 12.).
//! Linka 100 Mb/s prenesie ~94 Mb/s; film 4K HEVC (15–40 Mb/s) stačí, remux 4K (50–100 Mb/s) nie vždy.
//!
//! 1. **Pred štartom filmu** (Domov, S3): priemerný dátový tok z verzie súboru servera (`bitrate`, inak veľkosť /
//!    dĺžka). Nad [`PRAH_GIGABIT_MBS`] → žiadosť o gigabit len na čas tohto filmu ([`SUBOR`]), riadok
//!    `SIET_FILM_4K tok_mbs=… rozhodnutie=gigabit|100 dovod=…`. KLÍČ prepne linku **pred** otvorením prúdu – prehrávač
//!    počká na dohodnutie ([`Cakanie`]), až potom otvorí prúd.
//! 2. **Poistka počas filmu** ([`Poistka`]): prehrávač zapisuje, koľko sekúnd filmu má v zásobníku (fronta vlákna
//!    prúdu); keď príjem stojí pri strope linky 100 Mb/s a zásobník sa [`POISTKA_S`] sekúnd vyprázdňuje, KLÍČ zapne
//!    gigabit a drží ho do konca filmu (riadok `SIET_POISTKA …`). Prepnutie preruší linku na pár sekúnd – poistka
//!    zasiahne, kým je v zásobníku aspoň [`POISTKA_NAJMENEJ_MS`] (výpadok linky + opakovanie TCP).
//! 3. **Po filme hneď späť** na 100 Mb/s (riadok `SIET_FILM_4K … rozhodnutie=100 dovod=koniec_filmu`).
//!
//! Teplo: plynulý film má prednosť – gigabit len kým film beží a len keď ho naozaj potrebuje.

use std::path::Path;
use std::time::Duration;

/// Priemerný tok filmu (Mb/s), nad ktorým film dostane gigabit (100 Mb/s linka prenesie ~94 Mb/s; rezerva na
/// špičky toku – remux má v akčných scénach aj 1,5× priemer – a na réžiu HTTP/TCP).
pub const PRAH_GIGABIT_MBS: f64 = 60.0;
/// Súbor v pamäti RAM: žiadosť Domova (gigabit pre film) a stav zásobníka prehrávača.
pub const SUBOR: &str = "/run/sklenik/siet-filmu";
/// Žiadosť bez bežiaceho filmu (Domov ju zapísal, prehrávač sa ešte len spúšťa) platí toľko.
pub const ZIADOST_PRED_FILMOM: Duration = Duration::from_secs(20);
/// Stav zásobníka (prehrávač ho obnovuje každé [`OBNOVA`]) platí toľko.
pub const STAV_PLATI: Duration = Duration::from_secs(10);
/// Prehrávač obnovuje stav zásobníka najviac raz za toľko (jeden malý zápis do RAM).
pub const OBNOVA: Duration = Duration::from_secs(2);
/// Poistka: príjem blízko stropu linky 100 Mb/s (~94 Mb/s užitočných dát).
pub const POISTKA_PRIJEM_MBS: f64 = 85.0;
/// Poistka: zásobník sa vyprázdňuje (pri príjme pri strope) aspoň toľko sekúnd za sebou.
pub const POISTKA_S: f64 = 10.0;
/// Poistka: za ten čas musí zásobník klesnúť aspoň o toľko ms filmu (šum fronty nestačí).
pub const POISTKA_POKLES_MS: u64 = 1_000;
/// Poistka nezasahuje, kým je v zásobníku viac ako toľko filmu (veľká rezerva – krátky deficit prejde).
pub const POISTKA_DOPREDU_MS: u64 = 60_000;
/// **[H]** Ako dlho je film bez príjmu pri prepnutí rýchlosti linky: dohodnutie 1000BASE-T 2–3 s (`chlad::HLADANIE_S`,
/// `sys::ethernet_bez_gigabitu`), adresa ostáva (DHCP len overí – `siet::dhcp::Klient::linka`), TCP po výpadku
/// opakuje s rastúcim odstupom (do ~3 s) – spolu do ~6 s. Na 02 nezmerané.
pub const VYPADOK_LINKY_MS: u64 = 6_000;
/// Poistka zasiahne, kým je v zásobníku aspoň toľko filmu (výpadok linky + rezerva) – inak by prepnutie film
/// zastavilo. Pod touto hranicou zasiahne aj tak (bez prepnutia by sa film zasekol tiež), riadok to povie.
pub const POISTKA_NAJMENEJ_MS: u64 = 2 * VYPADOK_LINKY_MS;
/// Prehrávač čaká na gigabit pred otvorením prúdu najviac toľko.
pub const CAKANIE_NAJDLHSIE: Duration = Duration::from_secs(8);
/// … a ak sa linka za toľko ani nepohla (KLÍČ neprepína – sieť podľa potreby vypnutá), otvorí prúd hneď.
pub const CAKANIE_BEZ_ZMENY: Duration = Duration::from_secs(4);

/// Priemerný tok filmu (Mb/s) a jeho zdroj: `bitrate` verzie servera, inak veľkosť súboru / dĺžka (aspoň 1 min).
pub fn tok_filmu(
    bitrate_bps: Option<u64>,
    velkost_b: Option<u64>,
    dlzka_ms: Option<u64>,
) -> Option<(f64, &'static str)> {
    if let Some(b) = bitrate_bps.filter(|&b| b > 0) {
        return Some((b as f64 / 1e6, "bitrate"));
    }
    let (v, d) = (velkost_b.filter(|&v| v > 0)?, dlzka_ms.filter(|&d| d >= 60_000)?);
    Some((v as f64 * 8.0 / (d as f64 / 1000.0) / 1e6, "velkost_dlzka"))
}

/// Rozhodnutie pred štartom filmu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rozhodnutie {
    pub gigabit: bool,
    pub dovod: &'static str,
}

/// Gigabit pre film? Len pri známom priemere nad [`PRAH_GIGABIT_MBS`]; neznámy tok = 100 Mb/s (poistka ostáva).
pub fn rozhodni(tok_mbs: Option<f64>) -> Rozhodnutie {
    match tok_mbs {
        None => Rozhodnutie { gigabit: false, dovod: "tok_neznamy" },
        Some(t) if t > PRAH_GIGABIT_MBS => Rozhodnutie { gigabit: true, dovod: "tok_nad_60" },
        Some(_) => Rozhodnutie { gigabit: false, dovod: "tok_do_60" },
    }
}

/// Riadok denníka rozhodnutia pred štartom filmu.
pub fn riadok(tok: Option<(f64, &'static str)>, r: Rozhodnutie) -> String {
    format!(
        "SIET_FILM_4K tok_mbs={} rozhodnutie={} dovod={} zdroj={} (H303)",
        tok.map_or("-".to_string(), |(t, _)| format!("{t:.1}")),
        if r.gigabit { "gigabit" } else { "100" },
        r.dovod,
        tok.map_or("-", |(_, z)| z)
    )
}

/// Obsah [`SUBOR`]: žiadosť Domova a stav zásobníka prehrávača.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SietFilmu {
    /// značka filmu (Domov ju dá pri pláne) – starý prehrávač neprepíše žiadosť nového filmu
    pub film: u64,
    pub gigabit: bool,
    pub tok_mbs: Option<f64>,
    /// koľko ms filmu je v zásobníku prehrávača (fronta vlákna prúdu)
    pub dopredu_ms: Option<u64>,
}

impl SietFilmu {
    pub fn text(&self) -> String {
        let mut t = format!("film={} gigabit={}", self.film, u8::from(self.gigabit));
        if let Some(m) = self.tok_mbs {
            t.push_str(&format!(" tok_mbs={m:.1}"));
        }
        if let Some(d) = self.dopredu_ms {
            t.push_str(&format!(" dopredu_ms={d}"));
        }
        t.push('\n');
        t
    }

    pub fn z_textu(t: &str) -> Option<SietFilmu> {
        let mut s = SietFilmu::default();
        let mut film = false;
        for (k, v) in t.split_whitespace().filter_map(|c| c.split_once('=')) {
            match k {
                "film" => {
                    s.film = v.parse().ok()?;
                    film = true;
                }
                "gigabit" => s.gigabit = v == "1",
                "tok_mbs" => s.tok_mbs = v.parse().ok(),
                "dopredu_ms" => s.dopredu_ms = v.parse().ok(),
                _ => {}
            }
        }
        film.then_some(s)
    }
}

/// Zapíše obsah (tmpfs; obsah sa mení, takže aj čas súboru).
pub fn zapis_v(cesta: &Path, s: &SietFilmu) -> std::io::Result<()> {
    if let Some(d) = cesta.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(cesta, s.text())
}

/// Obsah a vek súboru.
pub fn citaj_v(cesta: &Path) -> Option<(SietFilmu, Duration)> {
    let m = std::fs::metadata(cesta).ok()?.modified().ok()?;
    let vek = std::time::SystemTime::now().duration_since(m).unwrap_or_default();
    Some((SietFilmu::z_textu(&std::fs::read_to_string(cesta).ok()?)?, vek))
}

/// **Prehrávač:** obnoví stav, len kým súbor patrí jeho filmu (alebo žiadny nie je). `false` = súbor má už ďalší film.
pub fn obnov_v(cesta: &Path, s: &SietFilmu) -> bool {
    if citaj_v(cesta).is_some_and(|(c, _)| c.film != s.film) {
        return false;
    }
    zapis_v(cesta, s).is_ok()
}

/// **Prehrávač po filme:** zmaže súbor, ak ešte patrí jeho filmu.
pub fn zmaz_v(cesta: &Path, film: u64) {
    if citaj_v(cesta).is_some_and(|(c, _)| c.film == film) {
        let _ = std::fs::remove_file(cesta);
    }
}

/// **KLÍČ:** potrebuje film teraz gigabit? Dôvod pre riadok, alebo `None` (100 Mb/s / sieť podľa potreby).
/// Poistka platí len počas filmu; žiadosť Domova počas filmu, alebo [`ZIADOST_PRED_FILMOM`] pred ním (prehrávač sa
/// spúšťa a čaká na linku).
pub fn gigabit_pre_film(
    ziadost: Option<&(SietFilmu, Duration)>,
    film_bezi: bool,
    poistka: bool,
) -> Option<&'static str> {
    if film_bezi && poistka {
        return Some("poistka");
    }
    let (z, vek) = ziadost?;
    (z.gigabit && (film_bezi || *vek < ZIADOST_PRED_FILMOM)).then_some("tok_nad_60")
}

/// **Poistka počas filmu:** zásobník sa vyprázdňuje a príjem stojí pri strope linky 100 Mb/s → gigabit do konca
/// filmu. Okno sleduje pokles zásobníka od začiatku okna; rast zásobníka, príjem pod stropom alebo linka
/// rýchlejšia ako 100 Mb/s okno zrušia.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Poistka {
    /// (sekúnd v okne, zásobník na začiatku okna v ms)
    okno: Option<(f64, u64)>,
    /// poistka zasiahla – gigabit do konca filmu
    pub drzi: bool,
}

impl Poistka {
    /// Krok: čas od posledného (s), príjem (Mb/s), ponúkaná rýchlosť linky (Mb/s) a zásobník (ms filmu, `None` =
    /// nevedno). Vráti riadok `SIET_POISTKA …`, keď poistka práve zasiahla.
    pub fn krok(
        &mut self,
        dt_s: f64,
        prijem_mbs: f64,
        linka_mbs: u32,
        dopredu_ms: Option<u64>,
    ) -> Option<String> {
        if self.drzi {
            return None;
        }
        let Some(d) = dopredu_ms.filter(|_| linka_mbs <= 100 && prijem_mbs >= POISTKA_PRIJEM_MBS) else {
            self.okno = None;
            return None;
        };
        let (s, zaciatok) = self.okno.get_or_insert((0.0, d));
        if d > *zaciatok {
            // zásobník rastie (plnenie po štarte, po posune) – okno odznova
            self.okno = Some((0.0, d));
            return None;
        }
        *s += dt_s;
        if *s < POISTKA_S || d > POISTKA_DOPREDU_MS || zaciatok.saturating_sub(d) < POISTKA_POKLES_MS {
            return None;
        }
        let (s, z) = (*s, *zaciatok);
        self.drzi = true;
        self.okno = None;
        Some(format!(
            "SIET_POISTKA prijem_mbs={prijem_mbs:.1} linka_mbs={linka_mbs} dopredu_s={:.1} pokles_s={:.1} za_s={s:.0} \
             rezerva={} rozhodnutie=gigabit do konca filmu (H303)",
            d as f64 / 1000.0,
            (z - d) as f64 / 1000.0,
            if d >= POISTKA_NAJMENEJ_MS { "ano" } else { "malo" }
        ))
    }

    /// Koniec filmu – poistka znova pripravená.
    pub fn zrus(&mut self) {
        *self = Poistka::default();
    }
}

/// **Prehrávač pred otvorením prúdu:** čakanie na gigabit, ktorý KLÍČ práve zapína.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Cakanie {
    /// linka počas čakania aspoň raz vypadla alebo zmenila rýchlosť (KLÍČ prepína)
    pohla_sa: bool,
}

/// Výsledok kroku čakania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KoniecCakania {
    /// linka beží na gigabite
    Gigabit,
    /// linka sa za [`CAKANIE_BEZ_ZMENY`] nepohla – KLÍČ neprepína
    BezZmeny,
    /// [`CAKANIE_NAJDLHSIE`] uplynulo
    Lehota,
}

impl KoniecCakania {
    pub fn text(self) -> &'static str {
        match self {
            KoniecCakania::Gigabit => "gigabit",
            KoniecCakania::BezZmeny => "bez_zmeny",
            KoniecCakania::Lehota => "lehota",
        }
    }
}

impl Cakanie {
    /// Krok: čas od začiatku čakania a rýchlosť linky (`None` = bez spojenia – dohodnutie práve beží).
    pub fn krok(&mut self, uplynulo: Duration, rychlost_mbs: Option<u32>) -> Option<KoniecCakania> {
        if rychlost_mbs.is_some_and(|r| r >= 1000) {
            return Some(KoniecCakania::Gigabit);
        }
        if rychlost_mbs.is_none() {
            self.pohla_sa = true;
        }
        if uplynulo >= CAKANIE_NAJDLHSIE {
            Some(KoniecCakania::Lehota)
        } else if !self.pohla_sa && uplynulo >= CAKANIE_BEZ_ZMENY {
            Some(KoniecCakania::BezZmeny)
        } else {
            None
        }
    }
}

/// Je zapnuté (IFF_UP) drôtové rozhranie (`<koren>/<meno>/flags`, bez `wireless/` a `lo`)? Len vtedy má zmysel čakať
/// na gigabit – pri prepínaní rýchlosti ostáva rozhranie zapnuté (len bez spojenia), spiaci čip siete (R170/R191) nie.
pub fn drotove_zapnute(koren_net: &Path) -> bool {
    std::fs::read_dir(koren_net).into_iter().flatten().flatten().any(|z| {
        let r = z.path();
        z.file_name() != "lo"
            && !r.join("wireless").exists()
            && std::fs::read_to_string(r.join("flags"))
                .ok()
                .and_then(|t| u32::from_str_radix(t.trim().trim_start_matches("0x"), 16).ok())
                .is_some_and(|f| f & 1 != 0)
    })
}

/// **H309:** (`supported`, `lp_advertising`, `advertising`) z `ETHTOOL_GSET` – `sys::ethernet_schopnosti`.
pub type SchopnostiLinky = (u32, u32, u32);

/// **H307:** bity 1000BASE-T v `supported` / `lp_advertising` (`SUPPORTED_1000baseT_Half` | `_Full`).
pub const BITY_1000: u32 = 0x30;

/// **H307:** vie fyzická linka 1000 Mb/s? Čip siete musí vedieť 1000BASE-T (`podporovane`; H300 mení len ponuku,
/// nie toto) a druhá strana kábla ho nesmie odmietať: `partner` s bitmi 1000 → `partner_1000`; `partner` = 0 (ovládač
/// ho nehlási) → `partner_nevedno` (02 X96 mala pred H300 linku 1000 Mb/s – R120, nočný pokus 17. 12.); `partner`
/// bez 1000 (prepínač len 100 Mb/s) → `None`.
///
/// **H309 (02, 17. 12. 19:45: `linka_1000=nie`):** `ponuka` = čo linke ponúka krabička. Bez 1000BASE-T v ponuke (H300
/// natrvalo 100 Mb/s, sieť podľa potreby 10 Mb/s) PHY nevymení stránky 1000BASE-T (IEEE 802.3 §40.5.1.2) a partner
/// gigabit neukáže, hoci ho vie – vtedy `partner_nevedno`, nie „nie“.
pub fn linka_vie_gigabit(podporovane: u32, partner: u32, ponuka: u32) -> Option<&'static str> {
    if podporovane & BITY_1000 == 0 {
        return None;
    }
    match partner {
        0 => Some("partner_nevedno"),
        p if p & BITY_1000 != 0 => Some("partner_1000"),
        _ if ponuka & BITY_1000 == 0 => Some("partner_nevedno"),
        _ => None,
    }
}

/// **H307:** prvé drôtové rozhranie so spojením (`<koren>/<meno>/carrier` = 1, bez `wireless/` a `lo`) a či jeho linka
/// vie 1000 Mb/s ([`linka_vie_gigabit`]); `schopnosti` = `sys::ethernet_schopnosti` (v skúške umelé). Bez spojenia
/// alebo pri chybe čítania `None`.
///
/// **H309:** čip siete uspaný (sieť podľa potreby R170/R191 – rozhranie vypnuté, `carrier` sa nedá prečítať) a žiadne
/// bezdrôtové spojenie: čip, ktorý vie 1000BASE-T, sa pri filme zobudí – `cip_spi`. Kábel odpojený (`carrier` = 0)
/// ostáva `None`.
pub fn drotova_linka_gigabit(
    koren_net: &Path,
    schopnosti: &dyn Fn(&str) -> std::io::Result<SchopnostiLinky>,
) -> Option<&'static str> {
    let carrier = |p: &Path| std::fs::read_to_string(p.join("carrier")).ok().map(|t| t.trim() == "1");
    let mut drotove: Vec<(String, Option<bool>)> = Vec::new();
    let mut bezdrotove_spojenie = false;
    for z in std::fs::read_dir(koren_net).into_iter().flatten().flatten() {
        if z.file_name() == "lo" {
            continue;
        }
        if z.path().join("wireless").exists() {
            bezdrotove_spojenie |= carrier(&z.path()) == Some(true);
            continue;
        }
        drotove.push((z.file_name().to_string_lossy().into_owned(), carrier(&z.path())));
    }
    drotove.sort();
    if let Some((meno, _)) = drotove.iter().find(|(_, c)| *c == Some(true)) {
        let (podporovane, partner, ponuka) = schopnosti(meno).ok()?;
        return linka_vie_gigabit(podporovane, partner, ponuka);
    }
    let (meno, _) = drotove.iter().find(|(_, c)| c.is_none()).filter(|_| !bezdrotove_spojenie)?;
    let (podporovane, _, _) = schopnosti(meno).ok()?;
    (podporovane & BITY_1000 != 0).then_some("cip_spi")
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h307_linka_vie_gigabit() {
        // IP1001 / RTL8211F: supported 10/100/1000 (0x2ef), partner router gigabit
        assert_eq!(linka_vie_gigabit(0x02ef, 0x02ef, 0x02ef), Some("partner_1000"));
        assert_eq!(linka_vie_gigabit(0x02ef, 0x0020, 0x02ef), Some("partner_1000"));
        assert_eq!(linka_vie_gigabit(0x02ef, 0, 0x02ef), Some("partner_nevedno"));
        // prepínač len 100 Mb/s (krabička gigabit ponúka)
        assert_eq!(linka_vie_gigabit(0x02ef, 0x000f, 0x02ef), None);
        // H309: krabička ponúka len 100 Mb/s (H300) – partner gigabit neukáže, nevedno
        assert_eq!(linka_vie_gigabit(0x02ef, 0x000f, 0x000f), Some("partner_nevedno"));
        assert_eq!(linka_vie_gigabit(0x02ef, 0x000f, 0x0003), Some("partner_nevedno"), "10 Mb/s");
        // čip len 10/100 (napr. interná PHY 100 Mb/s)
        assert_eq!(linka_vie_gigabit(0x00cf, 0x02ef, 0x00cf), None);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h307_drotova_linka_gigabit() {
        let d = std::env::temp_dir().join(format!("h307-net-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (meno, carrier) in [("lo", "1"), ("eth0", "1"), ("wlan0", "1")] {
            std::fs::create_dir_all(d.join(meno)).unwrap();
            std::fs::write(d.join(meno).join("carrier"), format!("{carrier}\n")).unwrap();
        }
        std::fs::create_dir_all(d.join("wlan0/wireless")).unwrap();
        let videne = std::cell::RefCell::new(Vec::new());
        let gigabit = |m: &str| -> std::io::Result<(u32, u32, u32)> {
            videne.borrow_mut().push(m.to_string());
            Ok((0x02ef, 0x02ef, 0x02ef))
        };
        assert_eq!(drotova_linka_gigabit(&d, &gigabit), Some("partner_1000"));
        assert_eq!(*videne.borrow(), ["eth0"], "len drôtové rozhranie, nie lo ani Wi-Fi");
        assert_eq!(drotova_linka_gigabit(&d, &|_| Ok((0x02ef, 0x000f, 0x02ef))), None, "prepínač 100 Mb/s");
        assert_eq!(drotova_linka_gigabit(&d, &|_| Err(std::io::Error::other("x"))), None);
        // kábel odpojený → nevedno → nie
        std::fs::write(d.join("eth0/carrier"), "0\n").unwrap();
        assert_eq!(drotova_linka_gigabit(&d, &gigabit), None);
        // H309: čip uspaný (carrier sa nedá prečítať) – pri Wi-Fi so spojením nie, inak `cip_spi`
        std::fs::remove_file(d.join("eth0/carrier")).unwrap();
        assert_eq!(drotova_linka_gigabit(&d, &gigabit), None, "Wi-Fi má spojenie");
        std::fs::write(d.join("wlan0/carrier"), "0\n").unwrap();
        assert_eq!(drotova_linka_gigabit(&d, &gigabit), Some("cip_spi"));
        assert_eq!(drotova_linka_gigabit(&d, &|_| Ok((0x00cf, 0, 0x00cf))), None, "čip 10/100");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn h303_tok_filmu_a_rozhodnutie() {
        // bitrate verzie má prednosť
        assert_eq!(tok_filmu(Some(72_300_000), Some(1), Some(1)), Some((72.3, "bitrate")));
        // 4K remux: 60 GB, 2 h → 66,7 Mb/s
        let (t, z) = tok_filmu(None, Some(60_000_000_000), Some(7_200_000)).unwrap();
        assert!((t - 66.67).abs() < 0.01 && z == "velkost_dlzka");
        // bez dĺžky, krátky súbor, nulový bitrate → nevedno
        assert_eq!(tok_filmu(None, Some(1_000), None), None);
        assert_eq!(tok_filmu(Some(0), Some(1_000_000), Some(30_000)), None);
        assert_eq!(rozhodni(Some(66.7)), Rozhodnutie { gigabit: true, dovod: "tok_nad_60" });
        assert_eq!(rozhodni(Some(60.0)), Rozhodnutie { gigabit: false, dovod: "tok_do_60" });
        assert!(!rozhodni(Some(25.0)).gigabit);
        assert_eq!(rozhodni(None), Rozhodnutie { gigabit: false, dovod: "tok_neznamy" });
        assert_eq!(
            riadok(Some((72.3, "bitrate")), rozhodni(Some(72.3))),
            "SIET_FILM_4K tok_mbs=72.3 rozhodnutie=gigabit dovod=tok_nad_60 zdroj=bitrate (H303)"
        );
        assert_eq!(
            riadok(None, rozhodni(None)),
            "SIET_FILM_4K tok_mbs=- rozhodnutie=100 dovod=tok_neznamy zdroj=- (H303)"
        );
    }

    #[test]
    fn h303_text_suboru() {
        let s = SietFilmu { film: 42, gigabit: true, tok_mbs: Some(80.0), dopredu_ms: Some(12_500) };
        assert_eq!(s.text(), "film=42 gigabit=1 tok_mbs=80.0 dopredu_ms=12500\n");
        assert_eq!(SietFilmu::z_textu(&s.text()), Some(s));
        assert_eq!(SietFilmu::z_textu("gigabit=1\n"), None, "bez značky filmu neplatí");
        assert_eq!(SietFilmu::z_textu("film=x gigabit=1"), None);
        let z = SietFilmu::z_textu("film=7 gigabit=0").unwrap();
        assert!(!z.gigabit && z.dopredu_ms.is_none());
    }

    #[test]
    fn h303_kedy_gigabit() {
        let g =
            |gigabit, vek| (SietFilmu { film: 1, gigabit, ..SietFilmu::default() }, Duration::from_secs(vek));
        // žiadosť pred filmom (prehrávač sa spúšťa) – len čerstvá
        assert_eq!(gigabit_pre_film(Some(&g(true, 3)), false, false), Some("tok_nad_60"));
        assert_eq!(gigabit_pre_film(Some(&g(true, 25)), false, false), None);
        // počas filmu žiadosť platí
        assert_eq!(gigabit_pre_film(Some(&g(true, 5)), true, false), Some("tok_nad_60"));
        assert_eq!(gigabit_pre_film(Some(&g(false, 1)), true, false), None);
        assert_eq!(gigabit_pre_film(None, true, false), None);
        // poistka len počas filmu
        assert_eq!(gigabit_pre_film(None, true, true), Some("poistka"));
        assert_eq!(gigabit_pre_film(Some(&g(false, 1)), false, true), None, "po filme hneď späť");
    }

    #[test]
    fn h303_poistka() {
        let mut p = Poistka::default();
        // plnenie zásobníka po štarte pri strope linky – rastie, poistka nie
        for i in 0..30u64 {
            assert_eq!(p.krok(1.0, 93.0, 100, Some(i * 2_000)), None);
        }
        // príjem pod stropom (film má dosť) – nie, aj keď zásobník kolíše
        for i in 0..30u64 {
            assert_eq!(p.krok(1.0, 40.0, 100, Some(40_000 - i * 100)), None);
        }
        // linka už na gigabite – nie
        for i in 0..30u64 {
            assert_eq!(p.krok(1.0, 93.0, 1000, Some(40_000 - i * 500)), None);
        }
        // zásobník nad 60 s – veľká rezerva, ešte nie
        for i in 0..20u64 {
            assert_eq!(p.krok(1.0, 93.0, 100, Some(90_000 - i * 300)), None);
        }
        // remux 100 Mb/s na linke 100: zásobník klesá 0,4 s za s pri príjme 93 Mb/s → po 10 s zasiahne
        let mut p = Poistka::default();
        let mut r = None;
        for i in 0..=12u64 {
            r = r.or(p.krok(1.0, 93.0, 100, Some(27_000 - i * 400)));
        }
        let r = r.expect("poistka zasiahne");
        assert!(r.starts_with("SIET_POISTKA prijem_mbs=93.0 linka_mbs=100 dopredu_s=23.4"), "{r}");
        assert!(r.contains("rezerva=ano") && r.contains("rozhodnutie=gigabit"), "{r}");
        assert!(p.drzi);
        assert_eq!(p.krok(1.0, 93.0, 100, Some(1_000)), None, "drží do konca filmu – riadok len raz");
        p.zrus();
        assert!(!p.drzi);
        // šum fronty (pokles < 1 s za 10 s) nestačí
        let mut p = Poistka::default();
        for i in 0..20u64 {
            assert_eq!(p.krok(1.0, 90.0, 100, Some(20_000 - (i % 3) * 100)), None);
        }
        // krátky pokles príjmu okno zruší
        let mut p = Poistka::default();
        for i in 0..8u64 {
            assert_eq!(p.krok(1.0, 93.0, 100, Some(20_000 - i * 500)), None);
        }
        assert_eq!(p.krok(1.0, 50.0, 100, Some(16_000)), None);
        for i in 0..8u64 {
            assert_eq!(p.krok(1.0, 93.0, 100, Some(16_000 - i * 500)), None);
        }
        // málo v zásobníku – zasiahne aj tak (bez prepnutia by sa film zasekol), riadok to povie
        let mut p = Poistka::default();
        let mut r = None;
        for i in 0..=11u64 {
            r = r.or(p.krok(1.0, 92.0, 100, Some(9_000 - i * 400)));
        }
        assert!(r.expect("zasiahne").contains("rezerva=malo"));
        // zásobník nevedno – nič
        let mut p = Poistka::default();
        for _ in 0..30 {
            assert_eq!(p.krok(1.0, 93.0, 100, None), None);
        }
    }

    #[test]
    fn h303_cakanie_na_linku() {
        let s = Duration::from_secs;
        // linka vypadne a nabehne na gigabite
        let mut c = Cakanie::default();
        assert_eq!(c.krok(s(0), Some(100)), None);
        assert_eq!(c.krok(s(1), None), None);
        assert_eq!(c.krok(s(5), None), None, "dohodnutie beží – čaká aj po 4 s");
        assert_eq!(c.krok(s(6), Some(1000)), Some(KoniecCakania::Gigabit));
        // KLÍČ neprepína – po 4 s bez zmeny ide film hneď
        let mut c = Cakanie::default();
        assert_eq!(c.krok(s(3), Some(100)), None);
        assert_eq!(c.krok(s(4), Some(100)), Some(KoniecCakania::BezZmeny));
        // linka už na gigabite
        assert_eq!(Cakanie::default().krok(s(0), Some(1000)), Some(KoniecCakania::Gigabit));
        // router bez gigabitu – nabehne znova na 100: lehota
        let mut c = Cakanie::default();
        assert_eq!(c.krok(s(2), None), None);
        assert_eq!(c.krok(s(5), Some(100)), None);
        assert_eq!(c.krok(s(8), Some(100)), Some(KoniecCakania::Lehota));
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h303_subor_stary_prehravac_neprepise_novy_film() {
        let d = std::env::temp_dir().join(format!("h303-siet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let c = d.join("siet-filmu");
        assert!(citaj_v(&c).is_none());
        let a = SietFilmu { film: 1, gigabit: true, tok_mbs: Some(80.0), dopredu_ms: None };
        zapis_v(&c, &a).unwrap();
        assert!(obnov_v(&c, &SietFilmu { dopredu_ms: Some(5_000), ..a.clone() }));
        let (s, vek) = citaj_v(&c).unwrap();
        assert_eq!(s.dopredu_ms, Some(5_000));
        assert!(vek < Duration::from_secs(5));
        // Domov už naplánoval ďalší diel – starý prehrávač nič neprepíše ani nezmaže
        zapis_v(&c, &SietFilmu { film: 2, ..SietFilmu::default() }).unwrap();
        assert!(!obnov_v(&c, &a));
        zmaz_v(&c, 1);
        assert_eq!(citaj_v(&c).unwrap().0.film, 2);
        zmaz_v(&c, 2);
        assert!(citaj_v(&c).is_none());
        // drôtové rozhranie zapnuté (flags 0x1003), Wi-Fi a lo sa nerátajú
        let net = d.join("net");
        let rozhranie = |meno: &str, flags: &str, wifi: bool| {
            std::fs::create_dir_all(net.join(meno)).unwrap();
            std::fs::write(net.join(meno).join("flags"), flags).unwrap();
            if wifi {
                std::fs::create_dir_all(net.join(meno).join("wireless")).unwrap();
            }
        };
        rozhranie("lo", "0x9\n", false);
        rozhranie("wlan0", "0x1003\n", true);
        assert!(!drotove_zapnute(&net));
        rozhranie("eth0", "0x1002\n", false);
        assert!(!drotove_zapnute(&net), "čip siete spí (rozhranie vypnuté)");
        rozhranie("eth0", "0x1003\n", false);
        assert!(drotove_zapnute(&net));
        let _ = std::fs::remove_dir_all(&d);
    }
}
