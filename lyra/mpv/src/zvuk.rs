//! **Výstup zvuku prehrávača (A7)** – skutočný výstup ALSA cez `lyra-zvuk` (Linux 64-bit; vlastný zápis do
//! rozhrania jadra, prevzatý z KLÍČA a overený na krabičkách) alebo virtuálny výstup (len hodiny – ako doteraz).
//!
//! **Výber** ([`volba_vystupu`], [`najdi_vystup`]): voľba `ao=null`, `aid=no` alebo premenná `LYRA_ZVUK=virtualny`
//! → virtuálny; inak výstup ALSA (karty HDMI najprv) so schopnosťami televízora z EDID. Ak výstup nie je, nedá sa
//! otvoriť alebo zvuk súboru naň nejde (frekvencia, kodek), ostáva virtuálny výstup presne ako doteraz.
//! `LYRA_ZVUK=nulovy` (skúšky, CI bez karty): cesta skutočného zvuku so zariadením [`NulovyVystup`] namiesto ALSA.
//! Výsledok výberu ide do záznamu vždy (aj bez `LYRA_MPV_ZAZNAM`): „ao: zvuk: ALSA pcmC0D0p (vc4hdmi), 48000 Hz,
//! 2 kan. – …“ alebo „ao: zvuk: virtuálny – dôvod“.
//!
//! **Plnenie** ([`SkutocnyZvuk`], R306 a R5c ako KLÍČ): v kroku prehrávača sa zariadenie dopĺňa, keď je v ňom
//! menej ako polovica buffra (≈ 4 budenia za sekundu pri buffri 0,5 s), blok, ktorý sa celý nezmestil, čaká;
//! po zápise (a aspoň 4× za sekundu) ide meranie zariadenia do jadra prehrávania – hodiny prehrávania potom idú
//! podľa zvuku (aj pri videu: obraz ide za zvukom). Pauza zastaví plnenie a zariadenie (A8; ovládač bez pauzy →
//! po pokračovaní posun na to isté miesto), posun zahodí nezahraté rámce, na konci sa zvuk dohrá.
//!
//! **Chladne:** žiadne čakanie naprázdno – plnenie beží v existujúcom kroku prehrávača (perióda snímky, pri
//! samotnom zvuku 50 ms), zápis je neblokujúci, buffer a periódu volí `lyra-zvuk` (0,4–1 s, 20–250 ms).

use orchidea_jadro::Vysledok;
use orchidea_media::hdmi::{CestaZvuku, PrevodnikZvuku, VolbyZvuku};
use orchidea_media::prehravanie::Prehravanie;
use orchidea_media::r5::{FormatVzoriekHdmi, MeranieZvuku, NastavenieHdmi, SchopnostiHdmi, ZvukHdmi};
use orchidea_media::stopa::{DruhStopy, Stopa};

/// Zariadenie zvuku pre plnenie: skutočný prúd ALSA (`lyra_zvuk::vystup::PrudZvuku`) alebo [`NulovyVystup`].
pub(crate) trait Zariadenie: std::fmt::Debug {
    /// Zapíše rámce bloku od `od_ramca` bez čakania; vráti počet zapísaných rámcov (0 = zariadenie je plné).
    fn zapis(&mut self, z: &ZvukHdmi, od_ramca: usize) -> std::io::Result<usize>;
    /// Meranie pre hodiny prehrávania (R5c).
    fn meranie(&self) -> Option<MeranieZvuku>;
    /// Rámce v zariadení, ktoré ešte nezazneli (`None` = zariadenie stojí, napr. podtečenie po dohratí).
    fn oneskorenie(&self) -> Option<i64>;
    /// Pauza zariadenia; `false` = ovládač pauzu nevie.
    fn pauza(&mut self, zapni: bool) -> bool;
    /// Posun: zahodí nezahraté rámce a pripraví zariadenie znova (merania od nuly).
    fn zahod(&mut self);
    fn takt(&self) -> u32;
    /// Veľkosť buffra a perióda (rámce).
    fn buffer(&self) -> (u32, u32);
    /// Monotónny čas (ns) – ten istý zdroj ako merania; v ňom dostáva jadro prehrávania aj obnovenia obrazu.
    fn teraz(&self) -> i64;
    fn popis(&self) -> String;
}

/// Zdroj blokov zvuku (jadro prehrávania; v skúškach náhrada).
pub(crate) trait ZdrojZvuku {
    fn dalsi_zvuk(&mut self) -> Vysledok<Option<ZvukHdmi>>;
    fn meranie_zvuku(&mut self, m: MeranieZvuku);
}

impl ZdrojZvuku for Prehravanie {
    fn dalsi_zvuk(&mut self) -> Vysledok<Option<ZvukHdmi>> {
        Prehravanie::dalsi_zvuk(self)
    }
    fn meranie_zvuku(&mut self, m: MeranieZvuku) {
        Prehravanie::meranie_zvuku(self, m)
    }
}

/// Výber výstupu z volieb klienta a prostredia; `Err(dôvod)` = virtuálny výstup.
/// `ao` – zoznam výstupov mpv („alsa,pulse“, „null“ …): virtuálny, ak je prvý `null`; `aid=no` – bez zvuku;
/// `LYRA_ZVUK=virtualny` – skúšky a CI.
pub(crate) fn volba_vystupu(
    ao: Option<&str>,
    aid: Option<&str>,
    prostredie: Option<&str>,
) -> Result<(), String> {
    if let Some(p) = prostredie.map(str::trim).filter(|p| p.eq_ignore_ascii_case("virtualny")) {
        return Err(format!("LYRA_ZVUK={p}"));
    }
    let prvy = ao.and_then(|a| a.split(',').next()).map(|a| a.split(':').next().unwrap_or("").trim());
    if prvy == Some("null") {
        return Err("voľba ao=null".into());
    }
    if aid.is_some_and(|a| a.trim() == "no") {
        return Err("voľba aid=no".into());
    }
    Ok(())
}

/// Nastavenie zariadenia pre stopu zvuku, ktorú jadro prehrávania vyberie pri schopnostiach `sch` – rovnaké
/// poradie ako `Prehravanie::otvor` bez výslovnej stopy a jazyka (predvolená, potom poradie v súbore; prvá, ktorú
/// zvládne prevodník HDMI aj dekodér). Zariadenie sa tak otvorí ešte pred jadrom prehrávania a pri chybe ostane
/// virtuálny výstup bez druhého otvorenia súboru. `Err` = žiadna stopa na tento výstup nejde (dôvod prvej).
pub(crate) fn nastavenie_pre_vystup(stopy: &[Stopa], sch: &SchopnostiHdmi) -> Result<NastavenieHdmi, String> {
    let mut kandidati: Vec<usize> = (0..stopy.len()).filter(|&i| stopy[i].druh == DruhStopy::Zvuk).collect();
    kandidati.sort_by_key(|&i| (!stopy[i].predvolena, i));
    let mut chyba = None;
    for i in kandidati {
        let s = &stopy[i];
        let pokus = PrevodnikZvuku::novy(s, sch, VolbyZvuku::default()).and_then(|p| {
            if !matches!(p.cesta(), CestaZvuku::Priechod(_)) {
                orchidea_media::zvuk::dekoder_zvuku(s)?;
            }
            Ok(p.nastavenie().clone())
        });
        match pokus {
            Ok(n) => return Ok(n),
            Err(e) => {
                chyba.get_or_insert_with(|| format!("stopa {}: {e}", s.kodek.meno()));
            }
        }
    }
    Err(chyba.unwrap_or_else(|| "súbor nemá stopu zvuku".into()))
}

/// Zisk hlasitosti ako mpv (`volume` 0–130, kubická krivka – DOCS mpv: „volume“; `mute` = ticho).
pub(crate) fn zisk(hlasitost: f64, stlmene: bool) -> f32 {
    if stlmene {
        return 0.0;
    }
    let v = (hlasitost / 100.0).max(0.0);
    (v * v * v) as f32
}

/// Uplatní zisk na prekladané vzorky (2 alebo 4 bajty, malokoncové so znamienkom), s orezaním.
fn uplatni_zisk(data: &mut [u8], bajtov_vzorky: usize, g: f32) {
    if (g - 1.0).abs() < 1e-6 {
        return;
    }
    let g = g as f64;
    if bajtov_vzorky == 2 {
        for v in data.chunks_exact_mut(2) {
            let x = i16::from_le_bytes([v[0], v[1]]) as f64 * g;
            v.copy_from_slice(&(x.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16).to_le_bytes());
        }
    } else {
        for v in data.chunks_exact_mut(4) {
            let x = i32::from_le_bytes([v[0], v[1], v[2], v[3]]) as f64 * g;
            v.copy_from_slice(&(x.round().clamp(i32::MIN as f64, i32::MAX as f64) as i32).to_le_bytes());
        }
    }
}

/// Výsledok jedného doplnenia.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Doplnenie {
    /// Chybné bloky zo zdroja.
    pub chyb: u32,
    /// Čas prvého bloku po otvorení alebo posune (os média), ak práve prišiel.
    pub prvy: Option<i64>,
}

/// Plnenie skutočného zariadenia zvuku z jadra prehrávania (stavový stroj ako KLÍČ, `sklenik/klic/src/prehravac.rs`
/// krok 4): čakajúci blok, merania, pauza, posun, ticho na konci (štart zariadenia), dohratie.
#[derive(Debug)]
pub(crate) struct SkutocnyZvuk {
    z: Box<dyn Zariadenie>,
    bajtov_vzorky: usize,
    bajtov_ramca: usize,
    /// Blok, ktorý sa celý nezmestil, a koľko jeho rámcov je už zapísaných.
    cakajuci: Option<(ZvukHdmi, usize)>,
    /// Prvý blok po otvorení alebo posune už prišiel.
    zacal: bool,
    /// Koniec prevzatého zvuku na osi média (ns) – hodiny ho pri samotnom zvuku nepredbehnú.
    koniec_ns: Option<i64>,
    /// Rámce zapísané od poslednej prípravy zariadenia (štart zariadenia je po prvej perióde).
    od_pripravy: u64,
    /// Ticho na konci už pridané.
    ticho: bool,
    /// Dohrávanie: (čas, zvyšok v zariadení v ns), keď bol odovzdaný všetok zvuk – poistka, ak zariadenie stojí.
    dohrava: Option<(i64, i64)>,
    posledne_meranie: Option<i64>,
    pauznute: bool,
}

/// Merania aspoň 4× za sekundu (R5c).
const MERANIE_NS: i64 = 250_000_000;
/// Najviac blokov v jednom doplnení (poistka; buffer sa naplní skôr).
const NAJVIAC_BLOKOV: usize = 64;

impl SkutocnyZvuk {
    pub(crate) fn novy(z: Box<dyn Zariadenie>, n: &NastavenieHdmi) -> SkutocnyZvuk {
        // vstup zapisovača: S16Le 2 B, S32Le aj podrámce IEC 60958 4 B na vzorku (balí ich až zapisovač)
        let bajtov_vzorky = if n.format == FormatVzoriekHdmi::S16Le { 2 } else { 4 };
        SkutocnyZvuk {
            z,
            bajtov_vzorky,
            bajtov_ramca: bajtov_vzorky * n.kanalov.max(1) as usize,
            cakajuci: None,
            zacal: false,
            koniec_ns: None,
            od_pripravy: 0,
            ticho: false,
            dohrava: None,
            posledne_meranie: None,
            pauznute: false,
        }
    }

    pub(crate) fn teraz(&self) -> i64 {
        self.z.teraz()
    }

    pub(crate) fn zacal(&self) -> bool {
        self.zacal
    }

    pub(crate) fn koniec_ns(&self) -> Option<i64> {
        self.koniec_ns
    }

    pub(crate) fn popis(&self) -> String {
        self.z.popis()
    }

    /// Výpadok skutočného zariadenia (chyba zápisu): ďalej [`NulovyVystup`] v tom istom čase – prehrávanie
    /// pokračuje bez zvuku (hodiny skočia na nové počítadlo rámcov, jadro to zvládne ako podtečenie).
    pub(crate) fn nahrad(&mut self, hodiny: fn() -> i64) {
        let (buffer, perioda) = self.z.buffer();
        self.z = Box::new(NulovyVystup::novy(self.z.takt(), buffer, perioda, hodiny));
        self.od_pripravy = 0;
        self.pauznute = false;
    }

    /// Doplní zariadenie zo zdroja (R306: až keď je v ňom menej ako polovica buffra), potom meranie (R5c).
    /// V pauze sa nezapisuje – len prvý blok po otvorení alebo posune sa prevezme (čas začiatku, koniec čakania).
    /// `koniec_zdroja` = jadro už nemá ďalší zvuk (`StavPrehravania::koniec_zvuku`). Chyba = zápis zlyhal.
    pub(crate) fn dopln(
        &mut self,
        zdroj: &mut dyn ZdrojZvuku,
        pauza: bool,
        koniec_zdroja: bool,
        g: f32,
    ) -> Result<Doplnenie, String> {
        let mut d = Doplnenie::default();
        if pauza {
            if !self.zacal && self.cakajuci.is_none() {
                self.prevezmi(zdroj, g, &mut d);
            }
            return Ok(d);
        }
        let t = self.z.teraz();
        let (buffer, perioda) = self.z.buffer();
        let mene_ako_polovica = self.z.oneskorenie().is_none_or(|o| o < (buffer / 2).max(1) as i64);
        let mut zapisane = false;
        if mene_ako_polovica {
            for _ in 0..NAJVIAC_BLOKOV {
                if self.cakajuci.is_none() && !self.prevezmi(zdroj, g, &mut d) {
                    // koniec zvuku: ak zariadenie ešte nezačalo hrať (menej ako perióda), doplní sa tichom
                    if koniec_zdroja && self.zacal && !self.ticho {
                        self.ticho = true;
                        let chyba = (perioda as u64).saturating_sub(self.od_pripravy) as usize;
                        if chyba > 0 {
                            let data = vec![0u8; chyba * self.bajtov_ramca];
                            self.cakajuci = Some((ZvukHdmi { data, ramcov: chyba, pts_ns: None }, 0));
                            continue;
                        }
                    }
                    break;
                }
                let Some((b, od)) = self.cakajuci.as_mut() else { break };
                let n = self.z.zapis(b, *od).map_err(|e| format!("zápis zvuku zlyhal ({e})"))?;
                if n == 0 {
                    break;
                }
                zapisane = true;
                self.od_pripravy += n as u64;
                *od += n;
                if *od >= b.ramcov {
                    self.cakajuci = None;
                }
            }
        }
        if self.zacal
            && (zapisane || self.posledne_meranie.is_none_or(|p| t.saturating_sub(p) >= MERANIE_NS))
            && let Some(m) = self.z.meranie()
        {
            zdroj.meranie_zvuku(m);
            self.posledne_meranie = Some(t);
        }
        Ok(d)
    }

    /// Prevezme ďalší blok zo zdroja ako čakajúci; `false` = zdroj teraz nič nemá.
    fn prevezmi(&mut self, zdroj: &mut dyn ZdrojZvuku, g: f32, d: &mut Doplnenie) -> bool {
        loop {
            match zdroj.dalsi_zvuk() {
                Ok(Some(mut b)) => {
                    if b.ramcov == 0 {
                        continue;
                    }
                    if !self.zacal {
                        self.zacal = true;
                        d.prvy = b.pts_ns.or(Some(0));
                    }
                    let trvanie = (b.ramcov as u128 * 1_000_000_000 / self.z.takt().max(1) as u128) as i64;
                    self.koniec_ns = match (b.pts_ns, self.koniec_ns) {
                        (Some(p), _) => Some(p + trvanie),
                        (None, k) => Some(k.unwrap_or(0) + trvanie),
                    };
                    uplatni_zisk(&mut b.data, self.bajtov_vzorky, g);
                    self.cakajuci = Some((b, 0));
                    return true;
                }
                Ok(None) => return false,
                Err(_) => {
                    d.chyb += 1;
                    if d.chyb >= 16 {
                        return false;
                    }
                }
            }
        }
    }

    /// Všetok zvuk je odovzdaný a zariadenie ho dohralo (poistka: zvyšok v zariadení + 1 s, ak zariadenie stojí).
    pub(crate) fn dohral(&mut self, koniec_zdroja: bool) -> bool {
        if !koniec_zdroja || self.cakajuci.is_some() {
            self.dohrava = None;
            return false;
        }
        let t = self.z.teraz();
        let o = self.z.oneskorenie().unwrap_or(0).max(0);
        if o == 0 {
            return true;
        }
        let zvysok = (o as u128 * 1_000_000_000 / self.z.takt().max(1) as u128) as i64;
        let (t0, z0) = *self.dohrava.get_or_insert((t, zvysok));
        t.saturating_sub(t0) > z0 + 1_000_000_000
    }

    /// Pauza (A8). `false` = ovládač pauzu nevie – volajúci po pokračovaní posunie na to isté miesto (ako KLÍČ);
    /// nezahraté rámce sa vtedy hneď zahodia, aby zvuk stíchol pri stlačení pauzy (inak by dohral buffer a po
    /// pokračovaní by sa jeho kúsok zopakoval). Zariadenie, ktoré ešte nehrá (menej ako perióda) alebo už dohralo,
    /// netreba zastavovať.
    pub(crate) fn pauza(&mut self, zapni: bool) -> bool {
        if !zapni {
            if std::mem::take(&mut self.pauznute) {
                self.z.pauza(false);
            }
            return true;
        }
        let (_, perioda) = self.z.buffer();
        if self.od_pripravy < perioda as u64 || self.z.oneskorenie().is_none_or(|o| o <= 0) {
            return true;
        }
        self.pauznute = self.z.pauza(true);
        if !self.pauznute {
            self.reset();
        }
        self.pauznute
    }

    /// Posun (A8): nezahraté rámce preč, zariadenie pripravené znova, merania od nuly (R5d).
    pub(crate) fn reset(&mut self) {
        self.z.zahod();
        self.cakajuci = None;
        self.zacal = false;
        self.koniec_ns = None;
        self.od_pripravy = 0;
        self.ticho = false;
        self.dohrava = None;
        self.posledne_meranie = None;
        self.pauznute = false;
    }
}

/// Zariadenie bez zvuku v monotónnom čase (ako ALSA: štart po prvej perióde, „hrá“ taktom, pauza, zahodenie) –
/// náhrada pri výpadku skutočného zariadenia a zariadenie v skúškach.
#[derive(Debug)]
pub(crate) struct NulovyVystup {
    takt: u32,
    buffer: u32,
    perioda: u32,
    hodiny: fn() -> i64,
    zapisanych: u64,
    /// Zahrané rámce do `od` a čas, od ktorého zariadenie hrá (`None` = stojí).
    hrane: u64,
    od: Option<i64>,
    pub(crate) vie_pauzu: bool,
}

impl NulovyVystup {
    pub(crate) fn novy(takt: u32, buffer: u32, perioda: u32, hodiny: fn() -> i64) -> NulovyVystup {
        NulovyVystup {
            takt: takt.max(1),
            buffer: buffer.max(2),
            perioda: perioda.max(1),
            hodiny,
            zapisanych: 0,
            hrane: 0,
            od: None,
            vie_pauzu: true,
        }
    }

    fn zahrane(&self, t: i64) -> u64 {
        let beh = self
            .od
            .map_or(0, |od| (t.saturating_sub(od).max(0) as u128 * self.takt as u128 / 1_000_000_000) as u64);
        (self.hrane + beh).min(self.zapisanych)
    }
}

impl Zariadenie for NulovyVystup {
    fn zapis(&mut self, z: &ZvukHdmi, od_ramca: usize) -> std::io::Result<usize> {
        let t = (self.hodiny)();
        let hrane = self.zahrane(t);
        // dohralo (podtečenie): ďalšie rámce hrajú od teraz
        if self.od.is_some() && hrane == self.zapisanych {
            self.hrane = hrane;
            self.od = Some(t);
        }
        let volne = (self.buffer as u64).saturating_sub(self.zapisanych - hrane) as usize;
        let n = z.ramcov.saturating_sub(od_ramca).min(volne);
        self.zapisanych += n as u64;
        if self.od.is_none() && self.zapisanych >= self.perioda as u64 {
            self.hrane = hrane;
            self.od = Some(t);
        }
        Ok(n)
    }

    fn meranie(&self) -> Option<MeranieZvuku> {
        let t = (self.hodiny)();
        Some(MeranieZvuku {
            odovzdanych_ramcov: self.zapisanych,
            oneskorenie_ramcov: self.zapisanych - self.zahrane(t),
            monotonny_ns: t,
        })
    }

    fn oneskorenie(&self) -> Option<i64> {
        Some((self.zapisanych - self.zahrane((self.hodiny)())) as i64)
    }

    fn pauza(&mut self, zapni: bool) -> bool {
        if !self.vie_pauzu {
            return false;
        }
        let t = (self.hodiny)();
        if zapni {
            self.hrane = self.zahrane(t);
            self.od = None;
        } else if self.zapisanych >= self.perioda as u64 {
            self.od = Some(t);
        }
        true
    }

    fn zahod(&mut self) {
        self.zapisanych = 0;
        self.hrane = 0;
        self.od = None;
    }

    fn takt(&self) -> u32 {
        self.takt
    }

    fn buffer(&self) -> (u32, u32) {
        (self.buffer, self.perioda)
    }

    fn teraz(&self) -> i64 {
        (self.hodiny)()
    }

    fn popis(&self) -> String {
        format!("bez zvuku · {} Hz · buffer {} rámcov, perióda {}", self.takt, self.buffer, self.perioda)
    }
}

/// Nájdený skutočný výstup a schopnosti pre jadro prehrávania (na iných systémoch ako Linux 64-bit len skúšobný).
#[derive(Debug)]
pub(crate) struct NajdenyVystup {
    /// `None` = skúšobný [`NulovyVystup`] (`LYRA_ZVUK=nulovy`).
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    vystup: Option<lyra_zvuk::vystup::VystupZvuku>,
    pub(crate) schopnosti: SchopnostiHdmi,
    /// Výstup do záznamu: „ALSA pcmC0D0p (vc4hdmi)“ (zariadenie a meno karty) alebo skúšobný nulový výstup.
    pub(crate) nazov: String,
}

/// Nájde výstup ALSA (karty HDMI najprv, cesta zvuku na Amlogicu, port bez monitora preskočí – `lyra-zvuk`)
/// a schopnosti: zvuk televízora z EDID ∩ čo prijme ovládač (ako KLÍČ A7). `prostredie` = `LYRA_ZVUK`:
/// `nulovy` – skúšky a CI bez zvukovej karty: celá cesta skutočného zvuku (monotónny čas, plnenie, merania, pauza,
/// posun, koniec) so zariadením [`NulovyVystup`] namiesto ALSA.
pub(crate) fn najdi_vystup(prostredie: Option<&str>) -> Result<NajdenyVystup, String> {
    if prostredie.is_some_and(|p| p.trim().eq_ignore_ascii_case("nulovy")) {
        return Ok(NajdenyVystup {
            #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
            vystup: None,
            schopnosti: SchopnostiHdmi {
                formaty: vec![FormatVzoriekHdmi::S16Le, FormatVzoriekHdmi::S32Le],
                max_kanalov: 8,
                frekvencie: vec![32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000],
                max_bitov: 24,
                ..SchopnostiHdmi::default()
            },
            nazov: "nulový výstup (skúška, LYRA_ZVUK=nulovy)".into(),
        });
    }
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    {
        alsa::najdi()
    }
    #[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
    {
        Err("výstup ALSA je len na Linuxe 64-bit".into())
    }
}

/// Otvorí prúd zvuku s nastavením z jadra prehrávania.
pub(crate) fn otvor(v: &NajdenyVystup, n: &NastavenieHdmi) -> Result<Box<dyn Zariadenie>, String> {
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    if let Some(vy) = &v.vystup {
        let p = lyra_zvuk::vystup::PrudZvuku::otvor(&vy.zariadenie, n)?;
        return Ok(Box::new(p));
    }
    // skúšobné zariadenie: buffer 0,5 s, perióda 50 ms (ako ALSA v medziach lyra-zvuk)
    let _ = v;
    let f = n.frekvencia.max(1);
    Ok(Box::new(NulovyVystup::novy(f, f / 2, f / 20, monotonny_ns)))
}

/// Monotónny čas skutočného zariadenia (pre [`SkutocnyZvuk::nahrad`]).
pub(crate) fn monotonny_ns() -> i64 {
    #[cfg(target_os = "linux")]
    {
        lyra_zvuk::monotonny_ns()
    }
    #[cfg(not(target_os = "linux"))]
    {
        use std::sync::OnceLock;
        static ZACIATOK: OnceLock<std::time::Instant> = OnceLock::new();
        ZACIATOK.get_or_init(std::time::Instant::now).elapsed().as_nanos() as i64 + 1_000_000_000
    }
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod alsa {
    use super::{NajdenyVystup, Zariadenie};
    use lyra_zvuk::vystup::{PrudZvuku, VystupZvuku, ZvukEdid, zvuk_z_edid};
    use orchidea_media::r5::{MeranieZvuku, SchopnostiHdmi, ZvukHdmi};

    impl Zariadenie for PrudZvuku {
        fn zapis(&mut self, z: &ZvukHdmi, od_ramca: usize) -> std::io::Result<usize> {
            self.zapis_hdmi(z, od_ramca)
        }
        fn meranie(&self) -> Option<MeranieZvuku> {
            PrudZvuku::meranie(self)
        }
        fn oneskorenie(&self) -> Option<i64> {
            PrudZvuku::oneskorenie(self)
        }
        fn pauza(&mut self, zapni: bool) -> bool {
            PrudZvuku::pauza(self, zapni)
        }
        fn zahod(&mut self) {
            PrudZvuku::zahod(self)
        }
        fn takt(&self) -> u32 {
            PrudZvuku::takt(self)
        }
        fn buffer(&self) -> (u32, u32) {
            (self.buffer, self.perioda)
        }
        fn teraz(&self) -> i64 {
            lyra_zvuk::monotonny_ns()
        }
        fn popis(&self) -> String {
            PrudZvuku::popis(self)
        }
    }

    /// EDID prvého pripojeného konektora HDMI (`/sys/class/drm/cardN-HDMI-A-M/edid`); `None` = nedá sa prečítať.
    fn edid_hdmi() -> Option<Vec<u8>> {
        let mut konektory: Vec<_> = std::fs::read_dir("/sys/class/drm")
            .ok()?
            .flatten()
            .filter(|z| z.file_name().to_string_lossy().contains("-HDMI-"))
            .map(|z| z.path())
            .collect();
        konektory.sort();
        konektory.into_iter().find_map(|k| {
            let stav = std::fs::read_to_string(k.join("status")).ok()?;
            let e = std::fs::read(k.join("edid")).ok()?;
            (stav.trim() == "connected" && e.len() >= 128).then_some(e)
        })
    }

    /// Schopnosti: televízor (EDID) ∩ výstup (ako KLÍČ `schopnosti_zvuku`). `tv`: `None` = EDID sa nedá prečítať,
    /// `Some(None)` = EDID bez zvuku. Karta HDMI bez EDID: základný zvuk CTA-861 (2 kanály LPCM 32/44,1/48 kHz,
    /// 16 bitov – povinný pre každý televízor so zvukom); karta bez HDMI v mene (analógová, USB, Amlogic TDM):
    /// televízor, ak EDID zvuk má, inak čo prijme ovládač.
    pub(super) fn schopnosti(
        vy: &VystupZvuku,
        tv: Option<Option<ZvukEdid>>,
    ) -> Result<SchopnostiHdmi, String> {
        let hdmi = vy.meno.to_lowercase().contains("hdmi");
        let tv = match tv {
            Some(Some(z)) => Some(z),
            Some(None) if hdmi => return Err("televízor nemá zvuk v EDID".into()),
            None if hdmi => Some(ZvukEdid {
                lpcm_kanalov: 2,
                frekvencie: vec![32_000, 44_100, 48_000],
                max_bitov: 16,
                ..ZvukEdid::default()
            }),
            _ => None,
        };
        let s = match tv {
            Some(tv) => SchopnostiHdmi {
                formaty: vy.formaty.clone(),
                max_kanalov: tv.lpcm_kanalov.min(vy.max_kanalov),
                frekvencie: tv.frekvencie.iter().copied().filter(|f| vy.frekvencie.contains(f)).collect(),
                max_bitov: tv.max_bitov,
                priechod_ac3: false,
                priechod_eac3: false,
                oneskorenie_tv_ns: tv.oneskorenie_ms.map(|ms| ms as i64 * 1_000_000),
            },
            None => SchopnostiHdmi {
                formaty: vy.formaty.clone(),
                max_kanalov: vy.max_kanalov,
                frekvencie: vy.frekvencie.clone(),
                max_bitov: 24,
                priechod_ac3: false,
                priechod_eac3: false,
                oneskorenie_tv_ns: None,
            },
        };
        if s.frekvencie.is_empty() {
            return Err(format!(
                "{} ({}): televízor a výstup nemajú spoločnú frekvenciu",
                vy.zariadenie, vy.meno
            ));
        }
        Ok(s)
    }

    pub(super) fn najdi() -> Result<NajdenyVystup, String> {
        let vy = lyra_zvuk::vystup::najdi_vystup()?;
        let tv = edid_hdmi().map(|e| zvuk_z_edid(&e));
        let schopnosti = schopnosti(&vy, tv)?;
        let nazov = format!("ALSA {} ({})", vy.zariadenie, vy.meno);
        Ok(NajdenyVystup { vystup: Some(vy), schopnosti, nazov })
    }

    #[cfg(test)]
    mod skusky {
        use super::*;
        use orchidea_media::r5::FormatVzoriekHdmi;

        fn vc4() -> VystupZvuku {
            VystupZvuku {
                zariadenie: "pcmC0D0p".into(),
                meno: "vc4hdmi".into(),
                formaty: vec![FormatVzoriekHdmi::Iec958PodramecLe],
                frekvencie: vec![32_000, 44_100, 48_000, 88_200, 96_000],
                max_kanalov: 2,
            }
        }

        #[test]
        fn schopnosti_z_edid_a_vystupu() {
            // karta HDMI bez EDID: základný zvuk CTA-861
            let s = schopnosti(&vc4(), None).unwrap();
            assert_eq!((s.max_kanalov, s.max_bitov), (2, 16));
            assert_eq!(s.frekvencie, vec![32_000, 44_100, 48_000]);
            assert_eq!(s.formaty, vec![FormatVzoriekHdmi::Iec958PodramecLe]);
            // EDID so zvukom: prienik frekvencií, kanály podľa výstupu, oneskorenie televízora
            let tv = ZvukEdid {
                lpcm_kanalov: 8,
                frekvencie: vec![44_100, 48_000, 192_000],
                max_bitov: 24,
                oneskorenie_ms: Some(20),
                ..ZvukEdid::default()
            };
            let s = schopnosti(&vc4(), Some(Some(tv))).unwrap();
            assert_eq!((s.max_kanalov, s.max_bitov), (2, 24));
            assert_eq!(s.frekvencie, vec![44_100, 48_000]);
            assert_eq!(s.oneskorenie_tv_ns, Some(20_000_000));
            // EDID bez zvuku (DVI) pri karte HDMI → virtuálny výstup s dôvodom
            assert!(schopnosti(&vc4(), Some(None)).unwrap_err().contains("EDID"));
            // karta bez HDMI v mene: EDID bez zvuku sa nepoužije, ostáva ovládač
            let mut a = vc4();
            a.meno = "Headphones".into();
            let s = schopnosti(&a, Some(None)).unwrap();
            assert_eq!(s.frekvencie, a.frekvencie);
            // bez spoločnej frekvencie → chyba
            let tv =
                ZvukEdid { lpcm_kanalov: 2, frekvencie: vec![192_000], max_bitov: 16, ..ZvukEdid::default() };
            assert!(schopnosti(&vc4(), Some(Some(tv))).is_err());
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_jadro::Zlomok;
    use orchidea_media::stopa::{CisloPcm, Kodek, ParametreZvuku, PopisPcm, PoradieBajtov};
    use orchidea_media::zvuk::RozlozenieKanalov;
    use std::cell::Cell;

    thread_local! {
        static CAS: Cell<i64> = const { Cell::new(1_000_000_000) };
    }

    fn cas() -> i64 {
        CAS.with(Cell::get)
    }

    fn posun_cas(ms: i64) {
        CAS.with(|c| c.set(c.get() + ms * 1_000_000));
    }

    /// Zdroj: bloky S16 stereo po 1024 rámcoch od času `od_ns`, merania sa zbierajú.
    struct Zdroj {
        blokov: usize,
        dalsi: usize,
        od_ns: i64,
        merania: Vec<MeranieZvuku>,
    }

    impl Zdroj {
        fn novy(blokov: usize) -> Zdroj {
            Zdroj { blokov, dalsi: 0, od_ns: 0, merania: Vec::new() }
        }
        fn koniec(&self) -> bool {
            self.dalsi >= self.blokov
        }
    }

    impl ZdrojZvuku for Zdroj {
        fn dalsi_zvuk(&mut self) -> Vysledok<Option<ZvukHdmi>> {
            if self.koniec() {
                return Ok(None);
            }
            let pts = self.od_ns + self.dalsi as i64 * 1024 * 1_000_000_000 / 48_000;
            self.dalsi += 1;
            let mut data = Vec::new();
            for _ in 0..1024 {
                data.extend_from_slice(&1000i16.to_le_bytes());
                data.extend_from_slice(&(-1000i16).to_le_bytes());
            }
            Ok(Some(ZvukHdmi { data, ramcov: 1024, pts_ns: Some(pts) }))
        }
        fn meranie_zvuku(&mut self, m: MeranieZvuku) {
            self.merania.push(m);
        }
    }

    fn nastavenie() -> NastavenieHdmi {
        NastavenieHdmi {
            format: FormatVzoriekHdmi::S16Le,
            frekvencia: 48_000,
            kanalov: 2,
            pridelenie_cta: 0,
            stav_kanala: [0; 24],
            priechod: None,
        }
    }

    /// Zariadenie 48 kHz: buffer 24 000 rámcov (0,5 s), perióda 2 400 (50 ms).
    fn zvuk(vie_pauzu: bool) -> SkutocnyZvuk {
        let mut z = NulovyVystup::novy(48_000, 24_000, 2_400, cas);
        z.vie_pauzu = vie_pauzu;
        SkutocnyZvuk::novy(Box::new(z), &nastavenie())
    }

    #[test]
    fn volba_vystupu_z_volieb_a_prostredia() {
        assert_eq!(volba_vystupu(None, None, None), Ok(()));
        assert_eq!(volba_vystupu(Some(""), Some("auto"), None), Ok(()));
        assert_eq!(volba_vystupu(Some("alsa,pulse"), Some("1"), Some("")), Ok(()));
        assert!(volba_vystupu(Some("null"), None, None).unwrap_err().contains("ao=null"));
        assert!(volba_vystupu(Some("null,alsa"), None, None).is_err());
        assert!(volba_vystupu(Some("alsa,null"), None, None).is_ok());
        assert!(volba_vystupu(None, Some("no"), None).unwrap_err().contains("aid=no"));
        assert!(volba_vystupu(None, None, Some("virtualny")).unwrap_err().contains("LYRA_ZVUK"));
        assert!(volba_vystupu(Some("alsa"), None, Some("VIRTUALNY")).is_err());
    }

    fn stopa_pcm(frekvencia: u32, predvolena: bool) -> Stopa {
        let mut s = Stopa::nova(
            1,
            Kodek::Pcm(PopisPcm {
                bitov: 16,
                bajtov: 2,
                poradie: PoradieBajtov::MaloKoncove,
                cislo: CisloPcm::SoZnamienkom,
            }),
            Zlomok::novy(1, frekvencia as u64).unwrap(),
        );
        s.zvuk = Some(ParametreZvuku {
            frekvencia,
            kanalov: 2,
            rozlozenie: RozlozenieKanalov::STEREO,
            bitov: Some(16),
        });
        s.predvolena = predvolena;
        s
    }

    #[test]
    fn nastavenie_pre_vystup_ako_jadro() {
        let sch = SchopnostiHdmi {
            formaty: vec![FormatVzoriekHdmi::S16Le],
            max_kanalov: 2,
            frekvencie: vec![44_100, 48_000],
            max_bitov: 16,
            ..SchopnostiHdmi::default()
        };
        let n = nastavenie_pre_vystup(&[stopa_pcm(48_000, false)], &sch).unwrap();
        assert_eq!((n.format, n.frekvencia, n.kanalov), (FormatVzoriekHdmi::S16Le, 48_000, 2));
        // predvolená stopa má prednosť; stopa, ktorú výstup neprijme, sa preskočí
        let n = nastavenie_pre_vystup(&[stopa_pcm(44_100, false), stopa_pcm(48_000, true)], &sch).unwrap();
        assert_eq!(n.frekvencia, 48_000);
        let n = nastavenie_pre_vystup(&[stopa_pcm(96_000, true), stopa_pcm(44_100, false)], &sch).unwrap();
        assert_eq!(n.frekvencia, 44_100);
        // nič nejde → dôvod (bez prevzorkovania, R305)
        assert!(nastavenie_pre_vystup(&[stopa_pcm(96_000, false)], &sch).unwrap_err().contains("96000"));
        assert!(nastavenie_pre_vystup(&[], &sch).is_err());
        // jadro prehrávania vyberie tú istú stopu s tým istým nastavením
        let stopy = [stopa_pcm(96_000, true), stopa_pcm(44_100, false)];
        let k = Pakety { stopy: stopy.to_vec() };
        let p = Prehravanie::otvor(Box::new(k), &sch, &Default::default()).unwrap();
        assert_eq!(
            p.info().zvuk.as_ref().map(|z| &z.nastavenie),
            Some(&nastavenie_pre_vystup(&stopy, &sch).unwrap())
        );
    }

    #[derive(Debug)]
    struct Pakety {
        stopy: Vec<Stopa>,
    }

    impl orchidea_media::kontajner::Kontajner for Pakety {
        fn format(&self) -> orchidea_media::kontajner::FormatKontajnera {
            orchidea_media::kontajner::FormatKontajnera::Flac
        }
        fn stopy(&self) -> &[Stopa] {
            &self.stopy
        }
        fn trvanie_ns(&self) -> Option<i64> {
            None
        }
        fn dalsi_paket(&mut self) -> Vysledok<Option<orchidea_media::paket::Paket>> {
            Ok(None)
        }
        fn posun(&mut self, c: i64, _: orchidea_media::kontajner::Posun) -> Vysledok<i64> {
            Ok(c)
        }
    }

    #[test]
    fn plnenie_pri_polovici_a_merania() {
        let mut z = zvuk(true);
        let mut zdroj = Zdroj::novy(100);
        zdroj.od_ns = 2_000_000_000;
        let d = z.dopln(&mut zdroj, false, false, 1.0).unwrap();
        assert_eq!(d.prvy, Some(2_000_000_000));
        assert!(z.zacal());
        // buffer 24 000 rámcov = 23,4 bloku: 24 blokov prevzatých, posledný čaká
        assert_eq!(zdroj.dalsi, 24);
        assert_eq!(
            zdroj.merania.last().map(|m| (m.odovzdanych_ramcov, m.oneskorenie_ramcov)),
            Some((24_000, 24_000))
        );
        // o 100 ms: v zariadení viac ako polovica – nič sa nezapisuje, meranie nie (posledné pred < 250 ms)
        posun_cas(100);
        z.dopln(&mut zdroj, false, false, 1.0).unwrap();
        assert_eq!((zdroj.dalsi, zdroj.merania.len()), (24, 1));
        // o ďalších 150 ms (polovica zahraná): meranie (≥ 250 ms), stále bez zápisu
        posun_cas(150);
        z.dopln(&mut zdroj, false, false, 1.0).unwrap();
        assert_eq!((zdroj.dalsi, zdroj.merania.len()), (24, 2));
        assert_eq!(zdroj.merania[1].oneskorenie_ramcov, 24_000 - 12_000);
        // pod polovicou: doplní sa do plna (čakajúci blok najprv)
        posun_cas(30);
        z.dopln(&mut zdroj, false, false, 1.0).unwrap();
        let m = *zdroj.merania.last().unwrap();
        assert_eq!(m.oneskorenie_ramcov, 24_000);
        let posledny = 2_000_000_000 + (zdroj.dalsi as i64 - 1) * 1024 * 1_000_000_000 / 48_000;
        assert_eq!(z.koniec_ns(), Some(posledny + 1024 * 1_000_000_000 / 48_000));
    }

    #[test]
    fn pauza_posun_a_koniec() {
        let mut z = zvuk(true);
        let mut zdroj = Zdroj::novy(30);
        // pauza hneď po otvorení: len prvý blok sa prevezme, nič sa nezapíše
        let d = z.dopln(&mut zdroj, true, false, 1.0).unwrap();
        assert_eq!((d.prvy, zdroj.dalsi, zdroj.merania.len()), (Some(0), 1, 0));
        assert!(z.pauza(true), "zariadenie ešte nehrá – netreba ho zastaviť");
        assert!(z.pauza(false));
        z.dopln(&mut zdroj, false, false, 1.0).unwrap();
        posun_cas(100);
        assert!(z.pauza(true));
        let pred = z.z.oneskorenie();
        posun_cas(1000);
        z.dopln(&mut zdroj, true, false, 1.0).unwrap();
        assert_eq!(z.z.oneskorenie(), pred, "v pauze zariadenie stojí a nič sa nezapisuje");
        assert!(z.pauza(false));
        // ovládač bez pauzy → false (prehrávač po pokračovaní posunie)
        let mut b = zvuk(false);
        b.dopln(&mut Zdroj::novy(30), false, false, 1.0).unwrap();
        assert!(!b.pauza(true));
        assert_eq!(
            b.z.oneskorenie(),
            Some(0),
            "bez pauzy ovládača sa nezahraté rámce zahodia – zvuk stíchne"
        );
        // posun: zariadenie prázdne, nový začiatok z prvého bloku po posune
        z.reset();
        assert!(!z.zacal());
        assert_eq!(z.z.oneskorenie(), Some(0));
        let mut zdroj = Zdroj::novy(2);
        zdroj.od_ns = 5_000_000_000;
        let d = z.dopln(&mut zdroj, false, false, 1.0).unwrap();
        assert_eq!(d.prvy, Some(5_000_000_000));
        // krátky koniec (2 048 rámcov < perióda 2 400): ticho, aby sa zariadenie spustilo, potom dohratie
        assert!(!z.dohral(false));
        z.dopln(&mut zdroj, false, true, 1.0).unwrap();
        assert_eq!(z.z.meranie().map(|m| m.odovzdanych_ramcov), Some(2_400));
        assert!(!z.dohral(true));
        posun_cas(60);
        assert!(z.dohral(true));
        let posledny = 5_000_000_000 + 1024 * 1_000_000_000 / 48_000;
        assert_eq!(z.koniec_ns(), Some(posledny + 1024 * 1_000_000_000 / 48_000), "ticho nie je zvuk");
    }

    #[test]
    fn dohratie_s_poistkou_a_nahrada_pri_vypadku() {
        let mut z = zvuk(true);
        let mut zdroj = Zdroj::novy(3);
        z.dopln(&mut zdroj, false, true, 1.0).unwrap();
        assert!(z.pauza(true));
        // zariadenie stojí (pauza) – dohratie po zvyšku (64 ms) + 1 s aj tak
        assert!(!z.dohral(true));
        posun_cas(1000);
        assert!(!z.dohral(true));
        posun_cas(100);
        assert!(z.dohral(true));
        // náhrada zariadenia: prehrávanie pokračuje v tom istom čase
        z.nahrad(cas);
        z.reset();
        let mut zdroj = Zdroj::novy(1);
        z.dopln(&mut zdroj, false, true, 1.0).unwrap();
        assert!(z.popis().starts_with("bez zvuku"));
    }

    #[test]
    fn hlasitost_ako_mpv() {
        assert_eq!(zisk(100.0, false), 1.0);
        assert_eq!(zisk(50.0, false), 0.125);
        assert_eq!(zisk(100.0, true), 0.0);
        let mut d: Vec<u8> = [1000i16, -1000, i16::MAX].iter().flat_map(|v| v.to_le_bytes()).collect();
        uplatni_zisk(&mut d, 2, 0.125);
        assert_eq!(d, [125i16, -125, 4096].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
        let mut d: Vec<u8> = [1 << 20, i32::MAX].iter().flat_map(|v: &i32| v.to_le_bytes()).collect();
        uplatni_zisk(&mut d, 4, 2.197);
        assert_eq!(i32::from_le_bytes([d[4], d[5], d[6], d[7]]), i32::MAX, "orezanie");
        // stlmené: zdroj ide ďalej (hodiny), do zariadenia ticho
        let mut z = zvuk(true);
        let mut zdroj = Zdroj::novy(1);
        z.dopln(&mut zdroj, true, false, 0.0).unwrap();
        assert!(z.cakajuci.as_ref().is_some_and(|(b, _)| b.data.iter().all(|&x| x == 0)));
    }
}
