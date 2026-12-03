//! **HLS na požiadanie s posunom** (RFC 8216) – plán S3 `remux` a `audio_transcode`: hlavný zoznam → mediálny
//! zoznam → inicializácia (`EXT-X-MAP`, `init.mp4`) a segmenty (fMP4 `seg_*.m4s` alebo MPEG-TS) za sebou do
//! živého zdroja ([`ZivyZdroj`]) a čítačky [`kontajner::otvor_zivy`] (D5).
//!
//! Na rozdiel od živého prúdu D5 sa dá **posúvať**: posun nájde segment, ktorý obsahuje cieľ (podľa súčtu
//! `EXTINF`), a začne odznova – nový živý zdroj s inicializáciou a týmto segmentom. Časy paketov fMP4 sú z `tfdt`
//! (časová os celého prúdu), takže sedia aj po posune.
//!
//! - **Rastúci zoznam** (`EXT-X-PLAYLIST-TYPE:EVENT` bez `EXT-X-ENDLIST` – server ešte prekladá): keď segmenty
//!   dôjdu, zoznam sa načíta znova (RFC 8216 §6.3.4: po cieľovom trvaní, bez zmeny po polovici) a kým nepribudnú,
//!   [`Kontajner::caka_na_udaje`] = `true` (nič nečaká naprázdno).
//! - **Posun za vygenerovaný úsek**: volanie [`VolbyHls::posun_mimo`] (S3: `POST /hls/{id}/seek`), potom sa čaká,
//!   kým zoznam cieľ nedosiahne (najviac [`VolbyHls::cakanie_na_segment`]).
//! - **Výber variantu** z hlavného zoznamu podľa schopností krabičky (`orchidea_media::hls::vyber_variant`).
//! - Šifrované segmenty (`EXT-X-KEY`) zatiaľ nie – chyba, nie ticho zlé prehrávanie.
//!
//! Všetko beží vo vlákne [`crate::vlakno`] – sťahovanie smie čakať na sieť. Adresy sa nikde nevypíšu.
//!
//! Hypotézy o S3 (\[H\], overí skúšobné pripojenie vlastníka): či adresy segmentov v zozname nesú podpis
//! (inak [`VolbyHls::doplnit_otazku`]), či server po `seek` len doplní segmenty do toho istého zoznamu.

use std::io::{ErrorKind, Read};
use std::sync::Arc;
use std::time::{Duration, Instant};

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::hls::{self, Hls, Inicializacia, MedialnyZoznam, MoznostiPrehravania};
use orchidea_media::kontajner::{self, FormatKontajnera, Kontajner, Posun};
use orchidea_media::zivy::ZivyZdroj;
use orchidea_media::{Limity, Paket, Stopa};

/// Stiahnutie celého zdroja (zoznam, inicializácia, segment) – sieť ([`crate::http::KlientHttp`]) alebo skúšky.
pub trait Stahovac: Send + Sync {
    /// GET úplnej adresy; `rozsah` = (dĺžka, posun) z `EXT-X-BYTERANGE`. Chybový stav servera je chyba.
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>>;
}

/// Posun za vygenerovaný úsek – cieľ v ms časovej osi prúdu HLS.
pub type PosunMimo = Arc<dyn Fn(i64) -> Vysledok<()> + Send + Sync>;

/// Nastavenie.
#[derive(Clone)]
pub struct VolbyHls {
    /// schopnosti krabičky na výber variantu
    pub moznosti: MoznostiPrehravania,
    /// trvanie z plánu (S3 `duration_ms`) – rastúci zoznam ho ešte nevie
    pub trvanie_ns: Option<i64>,
    /// okno živého zdroja (B)
    pub okno: usize,
    /// najdlhšie čakanie na segment po posune za vygenerovaný úsek
    pub cakanie_na_segment: Duration,
    /// adresám segmentov bez otázky pridať otázku adresy zoznamu (podpis) – \[H\] S3
    pub doplnit_otazku: bool,
    pub posun_mimo: Option<PosunMimo>,
}

impl std::fmt::Debug for VolbyHls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "VolbyHls(trvanie {:?}, okno {} B, čakanie {:?}, otázka {}, posun mimo {})",
            self.trvanie_ns,
            self.okno,
            self.cakanie_na_segment,
            self.doplnit_otazku,
            self.posun_mimo.is_some()
        )
    }
}

impl Default for VolbyHls {
    fn default() -> Self {
        VolbyHls {
            moznosti: MoznostiPrehravania::default(),
            trvanie_ns: None,
            okno: 8 << 20,
            cakanie_na_segment: Duration::from_secs(60),
            doplnit_otazku: false,
            posun_mimo: None,
        }
    }
}

/// Najväčší zoznam (B).
const NAJVIAC_ZOZNAM: usize = 4 << 20;
/// Najväčšia inicializácia (B).
const NAJVIAC_INICIALIZACIA: usize = 4 << 20;
/// Kus čítania segmentu.
const KUS: usize = 64 << 10;
/// Čítačka sa otvorí, keď je v okne aspoň toľko (alebo celý prvý segment).
const NA_OTVORENIE: usize = 1 << 20;

fn chyba_io(e: std::io::Error) -> Chyba {
    Chyba::VstupVystup(format!("sieť: {e}"))
}

fn stiahni_cele(
    st: &dyn Stahovac,
    adresa: &str,
    rozsah: Option<(u64, u64)>,
    najviac: usize,
) -> Vysledok<Vec<u8>> {
    let mut v = Vec::new();
    st.stiahni(adresa, rozsah)?.take(najviac as u64 + 1).read_to_end(&mut v).map_err(chyba_io)?;
    if v.len() > najviac {
        return Err(Chyba::Limit(format!("HLS: zdroj má viac ako {najviac} B")));
    }
    Ok(v)
}

fn nacitaj_zoznam(st: &dyn Stahovac, adresa: &str) -> Vysledok<Hls> {
    let b = stiahni_cele(st, adresa, None, NAJVIAC_ZOZNAM)?;
    hls::rozober(&orchidea_media::m3u::dekoduj(&b)?.text, adresa)
}

fn s_otazkou(otazka: Option<&str>, adresa: &str) -> String {
    match otazka {
        Some(q) if !adresa.contains('?') => format!("{adresa}?{q}"),
        _ => adresa.to_string(),
    }
}

/// Začiatky segmentov (ns od začiatku zoznamu).
fn zaciatky(z: &MedialnyZoznam) -> Vec<i64> {
    let mut t = 0i64;
    z.segmenty
        .iter()
        .map(|s| {
            let a = t;
            t = t.saturating_add(s.trvanie_ns.min(i64::MAX as u64) as i64);
            a
        })
        .collect()
}

/// Čo urobilo jedno podanie.
enum Podanie {
    /// do okna pribudlo n bajtov
    Pridane(usize),
    /// stiahnutie pokročilo (ďalší kus, inicializácia, nový segment)
    Pokrok,
    /// okno je plné – najprv nech číta čítačka
    Plne,
    /// zoznam nemá ďalší segment
    Nic,
    /// ďalší segment má inú inicializáciu – treba novú čítačku
    NovaInicializacia,
}

/// Podávanie inicializácie a segmentov do živého zdroja.
struct Podavac {
    zivy: Arc<ZivyZdroj>,
    citany: Option<Box<dyn Read + Send>>,
    kus: Vec<u8>,
    kus_od: usize,
    /// číslo (Media Sequence Number) ďalšieho segmentu
    dalsi: u64,
    prvy: u64,
    init: Option<Inicializacia>,
}

impl Podavac {
    fn novy(okno: usize, od: u64) -> Podavac {
        Podavac {
            zivy: ZivyZdroj::novy(okno),
            citany: None,
            kus: Vec::new(),
            kus_od: 0,
            dalsi: od,
            prvy: od,
            init: None,
        }
    }

    /// Segment so zadaným číslom.
    fn segment(z: &MedialnyZoznam, cislo: u64) -> Option<&hls::Segment> {
        let i = cislo.checked_sub(z.segmenty.first()?.cislo)?;
        z.segmenty.get(usize::try_from(i).ok()?)
    }

    /// Prvý segment je celý v okne.
    fn prvy_hotovy(&self) -> bool {
        self.dalsi > self.prvy && self.citany.is_none() && self.kus_od >= self.kus.len()
    }

    fn podaj(&mut self, st: &dyn Stahovac, z: &MedialnyZoznam, otazka: Option<&str>) -> Vysledok<Podanie> {
        if self.kus_od < self.kus.len() {
            let n = self.zivy.pridaj(&self.kus[self.kus_od..]);
            self.kus_od += n;
            return Ok(if n == 0 { Podanie::Plne } else { Podanie::Pridane(n) });
        }
        if let Some(r) = self.citany.as_mut() {
            self.kus.resize(KUS, 0);
            let n = loop {
                match r.read(&mut self.kus) {
                    Ok(n) => break n,
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(e) => return Err(chyba_io(e)),
                }
            };
            self.kus.truncate(n);
            self.kus_od = 0;
            if n == 0 {
                self.citany = None;
            }
            return Ok(Podanie::Pokrok);
        }
        let Some(seg) = Podavac::segment(z, self.dalsi) else { return Ok(Podanie::Nic) };
        if seg.sifrovanie.is_some() {
            return Err(Chyba::Chybajuce("HLS: šifrované segmenty (EXT-X-KEY) LÝRA zatiaľ neprehrá".into()));
        }
        if seg.inicializacia.is_some() && seg.inicializacia != self.init {
            if self.init.is_some() {
                return Ok(Podanie::NovaInicializacia);
            }
            if let Some(i) = &seg.inicializacia {
                self.kus = stiahni_cele(st, &s_otazkou(otazka, &i.adresa), i.rozsah, NAJVIAC_INICIALIZACIA)?;
                self.kus_od = 0;
            }
            self.init = seg.inicializacia.clone();
            return Ok(Podanie::Pokrok);
        }
        if seg.nespojitost && self.dalsi > self.prvy {
            self.zivy.nespojitost();
        }
        self.citany = Some(st.stiahni(&s_otazkou(otazka, &seg.adresa), seg.rozsah)?);
        self.dalsi += 1;
        Ok(Podanie::Pokrok)
    }
}

/// Prúd HLS ako kontajner s posunom.
pub struct KontajnerHls {
    st: Arc<dyn Stahovac>,
    /// adresa mediálneho zoznamu (s podpisom – nikdy do výpisov)
    adresa: String,
    otazka: Option<String>,
    zoznam: MedialnyZoznam,
    zaciatky: Vec<i64>,
    volby: VolbyHls,
    p: Podavac,
    k: Box<dyn Kontajner>,
    stopy: Vec<Stopa>,
    zaciatok_ns: Option<i64>,
    caka: bool,
    dalsie_nacitanie: Option<Instant>,
}

impl std::fmt::Debug for KontajnerHls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "KontajnerHls({} segmentov, ďalší {}, koniec zoznamu {}, {:?})",
            self.zoznam.segmenty.len(),
            self.p.dalsi,
            self.zoznam.koniec,
            self.k.format()
        )
    }
}

/// Otvorí prúd HLS (hlavný alebo mediálny zoznam) od začiatku (alebo od `EXT-X-START`).
pub fn otvor(st: Arc<dyn Stahovac>, adresa: &str, volby: VolbyHls) -> Vysledok<KontajnerHls> {
    let otazka = if volby.doplnit_otazku {
        adresa.split_once('?').map(|(_, q)| q.split('#').next().unwrap_or_default().to_string())
    } else {
        None
    };
    let (adresa, zoznam) = match nacitaj_zoznam(&*st, adresa)? {
        Hls::Medialny(m) => (adresa.to_string(), m),
        Hls::Hlavny(h) => {
            let i = hls::vyber_variant(&h, &volby.moznosti)
                .ok_or_else(|| Chyba::Chybajuce("HLS: hlavný zoznam nemá variant".into()))?;
            let a = s_otazkou(otazka.as_deref(), &h.varianty[i].adresa);
            match nacitaj_zoznam(&*st, &a)? {
                Hls::Medialny(m) => (a, m),
                Hls::Hlavny(_) => {
                    return Err(Chyba::PoskodeneData("HLS: variant odkazuje na hlavný zoznam".into()));
                }
            }
        }
    };
    let mut s = KontajnerHls::novy(st, adresa, otazka, zoznam, volby)?;
    s.stopy = s.k.stopy().to_vec();
    s.zaciatok_ns = s.k.zaciatok_ns();
    Ok(s)
}

impl KontajnerHls {
    fn novy(
        st: Arc<dyn Stahovac>,
        adresa: String,
        otazka: Option<String>,
        zoznam: MedialnyZoznam,
        volby: VolbyHls,
    ) -> Vysledok<KontajnerHls> {
        let mut zoznam = zoznam;
        // rastúci zoznam ešte bez segmentov: počkať, kým server prvý vygeneruje
        let do_kedy = Instant::now() + volby.cakanie_na_segment;
        while zoznam.segmenty.is_empty() && !zoznam.koniec {
            if Instant::now() >= do_kedy {
                return Err(Chyba::VstupVystup("HLS: zoznam je stále prázdny".into()));
            }
            std::thread::sleep(Duration::from_millis(500));
            match nacitaj_zoznam(&*st, &adresa)? {
                Hls::Medialny(m) => zoznam = m,
                Hls::Hlavny(_) => return Err(Chyba::PoskodeneData("HLS: zoznam sa zmenil na hlavný".into())),
            }
        }
        let prvy = zoznam
            .segmenty
            .get(zoznam.prvy_segment())
            .map(|s| s.cislo)
            .ok_or_else(|| Chyba::Chybajuce("HLS: zoznam nemá segmenty".into()))?;
        let (p, k) = otvor_od(&*st, &zoznam, otazka.as_deref(), &volby, prvy)?;
        Ok(KontajnerHls {
            st,
            adresa,
            otazka,
            zaciatky: zaciatky(&zoznam),
            zoznam,
            volby,
            p,
            k,
            stopy: Vec::new(),
            zaciatok_ns: None,
            caka: false,
            dalsie_nacitanie: None,
        })
    }

    /// Znova načíta rastúci zoznam (najskôr v čase podľa RFC 8216 §6.3.4); `true` = zmenil sa.
    fn obnov_zoznam(&mut self, hned: bool) -> Vysledok<bool> {
        let teraz = Instant::now();
        if !hned && self.dalsie_nacitanie.is_some_and(|t| teraz < t) {
            return Ok(false);
        }
        let z = match nacitaj_zoznam(&*self.st, &self.adresa)? {
            Hls::Medialny(m) => m,
            Hls::Hlavny(_) => return Err(Chyba::PoskodeneData("HLS: zoznam sa zmenil na hlavný".into())),
        };
        let zmena = z.segmenty.len() != self.zoznam.segmenty.len() || z.koniec != self.zoznam.koniec;
        let ciel = Duration::from_secs(z.cielove_trvanie_s.max(1));
        self.dalsie_nacitanie = Some(teraz + if zmena { ciel } else { ciel / 2 });
        if zmena {
            self.zaciatky = zaciatky(&z);
            self.zoznam = z;
        }
        Ok(zmena)
    }

    /// Celkové trvanie známeho zoznamu (ns).
    fn zname_trvanie(&self) -> i64 {
        let n = self.zoznam.segmenty.len();
        n.checked_sub(1).map_or(0, |i| {
            self.zaciatky[i].saturating_add(self.zoznam.segmenty[i].trvanie_ns.min(i64::MAX as u64) as i64)
        })
    }

    /// Index segmentu s časom `t` (ns od začiatku zoznamu).
    fn index_v_case(&self, t: i64) -> usize {
        self.zaciatky.partition_point(|&z| z <= t).saturating_sub(1)
    }

    /// Nová čítačka od segmentu s indexom `i`.
    fn prestav(&mut self, i: usize) -> Vysledok<()> {
        let cislo = self.zoznam.segmenty.get(i).map(|s| s.cislo).ok_or_else(|| {
            Chyba::MimoRozsahu(format!("HLS: segment {i} nie je v zozname ({})", self.zoznam.segmenty.len()))
        })?;
        let (p, k) = otvor_od(&*self.st, &self.zoznam, self.otazka.as_deref(), &self.volby, cislo)?;
        self.p = p;
        self.k = k;
        self.caka = false;
        Ok(())
    }
}

/// Podá inicializáciu a prvý segment (alebo aspoň 1 MiB) a otvorí čítačku.
fn otvor_od(
    st: &dyn Stahovac,
    z: &MedialnyZoznam,
    otazka: Option<&str>,
    volby: &VolbyHls,
    cislo: u64,
) -> Vysledok<(Podavac, Box<dyn Kontajner>)> {
    let mut p = Podavac::novy(volby.okno, cislo);
    while !p.prvy_hotovy() && p.zivy.v_okne() < NA_OTVORENIE.min(volby.okno) {
        match p.podaj(st, z, otazka)? {
            Podanie::Pridane(_) | Podanie::Pokrok => {}
            Podanie::Plne | Podanie::NovaInicializacia => break,
            Podanie::Nic if p.dalsi == p.prvy => {
                return Err(Chyba::MimoRozsahu(format!("HLS: segment {cislo} nie je v zozname")));
            }
            Podanie::Nic => break,
        }
    }
    if p.prvy_hotovy() && z.koniec && Podavac::segment(z, p.dalsi).is_none() {
        p.zivy.ukonci();
    }
    let k = kontajner::otvor_zivy(p.zivy.clone(), Limity::default())?;
    Ok((p, k))
}

impl Kontajner for KontajnerHls {
    fn format(&self) -> FormatKontajnera {
        self.k.format()
    }

    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        self.volby.trvanie_ns.or_else(|| self.zoznam.koniec.then(|| self.zname_trvanie()))
    }

    fn zaciatok_ns(&self) -> Option<i64> {
        self.zaciatok_ns
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        self.caka = false;
        loop {
            if let Some(p) = self.k.dalsi_paket()? {
                return Ok(Some(p));
            }
            if !self.k.caka_na_udaje() {
                return Ok(None);
            }
            // čítačka čaká na bajty – podávať, kým sa okno nenaplní alebo segmenty nedôjdu
            let mut pridane = 0usize;
            let mut pokrok = false;
            loop {
                match self.p.podaj(&*self.st, &self.zoznam, self.otazka.as_deref())? {
                    Podanie::Pridane(n) => pridane += n,
                    Podanie::Pokrok => pokrok = true,
                    Podanie::Plne => break,
                    Podanie::NovaInicializacia => {
                        // iná inicializácia (napr. iné rozlíšenie) – nová čítačka od tohto segmentu, časy z tfdt
                        let dalsi = self.p.dalsi;
                        let i = self.zoznam.segmenty.iter().position(|x| x.cislo == dalsi);
                        self.prestav(i.unwrap_or(self.zoznam.segmenty.len()))?;
                        pokrok = true;
                        break;
                    }
                    Podanie::Nic if self.zoznam.koniec => {
                        if !self.p.zivy.skonceny() {
                            self.p.zivy.ukonci();
                            pokrok = true;
                        }
                        break;
                    }
                    Podanie::Nic => {
                        if self.obnov_zoznam(false)? {
                            pokrok = true;
                            continue;
                        }
                        break;
                    }
                }
            }
            if pridane > 0 || pokrok {
                continue;
            }
            if self.p.zivy.volne() == 0 {
                return Err(Chyba::Limit(format!(
                    "HLS: okno {} B je plné a čítačka stále čaká – zväčšiť okno",
                    self.volby.okno
                )));
            }
            // rastúci zoznam bez nových segmentov – vlákno sa spýta znova o chvíľu
            self.caka = true;
            return Ok(None);
        }
    }

    fn caka_na_udaje(&self) -> bool {
        self.caka
    }

    fn posun(&mut self, ciel_ns: i64, _sposob: Posun) -> Vysledok<i64> {
        let posun = self.zaciatok_ns.unwrap_or(0);
        let ciel = ciel_ns.saturating_sub(posun).max(0);
        if ciel >= self.zname_trvanie() && !self.zoznam.koniec {
            // za vygenerovaným úsekom: server začne prekladať od cieľa, zoznam dorastie
            if let Some(f) = &self.volby.posun_mimo {
                f(ciel / 1_000_000)?;
            }
            let do_kedy = Instant::now() + self.volby.cakanie_na_segment;
            while ciel >= self.zname_trvanie() && !self.zoznam.koniec {
                if Instant::now() >= do_kedy {
                    return Err(Chyba::VstupVystup(
                        "HLS: server nevygeneroval segment pre cieľ posunu".into(),
                    ));
                }
                if !self.obnov_zoznam(true)? {
                    std::thread::sleep(Duration::from_secs(self.zoznam.cielove_trvanie_s.max(1)) / 2);
                }
            }
        }
        let i = self.index_v_case(ciel).min(self.zoznam.segmenty.len().saturating_sub(1));
        self.prestav(i)?;
        Ok(self.zaciatky.get(i).copied().unwrap_or(0).saturating_add(posun))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn zoznam(t: &str) -> MedialnyZoznam {
        match hls::rozober(t, "https://s3.priklad/hls/1/index.m3u8").unwrap() {
            Hls::Medialny(m) => m,
            Hls::Hlavny(_) => panic!(),
        }
    }

    #[test]
    fn casy_segmentov() {
        let z = zoznam(
            "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-MEDIA-SEQUENCE:7\n#EXTINF:6.0,\na.m4s\n#EXTINF:5.5,\nb.m4s\n\
             #EXTINF:6,\nc.m4s\n#EXT-X-ENDLIST\n",
        );
        assert_eq!(zaciatky(&z), vec![0, 6_000_000_000, 11_500_000_000]);
        assert_eq!(
            Podavac::segment(&z, 8).map(|s| s.adresa.as_str()),
            Some("https://s3.priklad/hls/1/b.m4s")
        );
        assert!(Podavac::segment(&z, 6).is_none());
        assert!(Podavac::segment(&z, 10).is_none());
    }

    #[test]
    fn otazka_sa_doplni_len_adrese_bez_otazky() {
        assert_eq!(s_otazkou(Some("sig=1"), "https://a/b.m4s"), "https://a/b.m4s?sig=1");
        assert_eq!(s_otazkou(Some("sig=1"), "https://a/b.m4s?x=2"), "https://a/b.m4s?x=2");
        assert_eq!(s_otazkou(None, "https://a/b.m4s"), "https://a/b.m4s");
    }
}
