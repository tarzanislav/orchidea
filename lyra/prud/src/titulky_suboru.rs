//! **H223 – titulky priamo z pôvodného súboru aj pri prúde HLS** (vlastník 11. 12. na 02: „Titulky sa musia
//! prehrávať priamo zo súboru … neextrahovať ich mimo súbora“; denník 20:08–20:18: plán `audio_transcode` (zvuk
//! E-AC-3), vložené titulky ťahal server – „Titulky sa pripravujú…“ 2,9 s, raz 39 s).
//!
//! Prúd HLS servera titulky nemá – sú len v pôvodnom súbore na serveri. Vlákno „lyra-titulky“ ho otvorí po rozsahoch
//! HTTP (RFC 9110 §14, [`ZdrojRozsahu`] – adresa `download_url` plánu S3-2) vlastnou čítačkou kontajnera
//! (`orchidea_media` – Matroska, MP4), z indexu (Matroska `Cues` s `CueRelativePosition`, MP4 tabuľky vzoriek)
//! zistí polohy paketov **len titulkovej stopy** a číta ich po dávkach:
//!
//! - **otvorenie:** hlavička a index súboru (prvé okno čítačky 4 MiB, `Cues` na konci) – raz;
//! - **dávka:** najviac [`VolbyTitulkovSuboru::davka`] paketov od polohy prehrávania (najprv titulok, ktorý práve
//!   môže byť na obrazovke), každý paket jednou malou požiadavkou s rozsahom (blok [`VolbyTitulkovSuboru::blok`]);
//!   medzi dávkami pokoj [`VolbyTitulkovSuboru::pokoj`], dopredu najviac [`VolbyTitulkovSuboru::dopredu`] – potom
//!   vlákno spí, kým sa poloha nepohne (chladná krabička, žiadne čítanie celého súboru);
//! - **posun (pretáčanie, pokračovanie od X s):** prehrávač ohlási novú polohu ([`CitanieTitulkov::posun`]) – už
//!   načítané pakety okolo nej idú hneď z pamäte (bez nového sťahovania), chýbajúce sa dočítajú;
//! - **pamäť:** načítané pakety najviac [`VolbyTitulkovSuboru::najviac_pamate`] B (pri prekročení preč najďalej od
//!   polohy);
//! - **chyba** (server nečíta od pozície, index stopu nepokrýva, sieť) → [`SpravaTitulkov::Chyba`] s dôvodom bez
//!   adresy – prehrávač vypýta zálohu od servera.
//!
//! Čas paketov je **čas filmu** = čas súboru − začiatok jeho osi ([`orchidea_media::Kontajner::zaciatok_ns`]) – ako
//! poloha, ktorú prehrávač HLS hlási serveru (`stream_offset_ms` + čas prúdu).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use orchidea_media::cas::na_ns;
use orchidea_media::kontajner::PolohaPaketu;
use orchidea_media::prehravanie::PaketTitulkov;
use orchidea_media::{DruhStopy, Kodek, Limity};

use crate::rozsah::{CitanieOdPozicie, Otvarac, Otvorenie, VolbyRozsahu, ZdrojRozsahu};

/// Nastavenie čítania titulkov z pôvodného súboru.
#[derive(Debug, Clone, Copy)]
pub struct VolbyTitulkovSuboru {
    /// najviac paketov v jednej dávke čítania
    pub davka: usize,
    /// ako ďaleko dopredu od polohy čítať (potom vlákno spí)
    pub dopredu: Duration,
    /// pakety, ktoré začali najviac toľko pred polohou (titulok môže byť práve na obrazovke)
    pub spat: Duration,
    /// pokoj medzi dávkami
    pub pokoj: Duration,
    /// najviac bajtov načítaných paketov v pamäti
    pub najviac_pamate: usize,
    /// blok čítania po rozsahoch (B) – jedna malá požiadavka na paket
    pub blok: u64,
}

impl Default for VolbyTitulkovSuboru {
    fn default() -> Self {
        VolbyTitulkovSuboru {
            davka: 24,
            dopredu: Duration::from_secs(300),
            spat: Duration::from_secs(10),
            pokoj: Duration::from_millis(400),
            najviac_pamate: 8 << 20,
            blok: 4 << 10,
        }
    }
}

/// Správa vlákna pre prehrávač.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpravaTitulkov {
    /// súbor otvorený: kodek stopy, jej konfigurácia (hlavička ASS z `CodecPrivate`), počet paketov v indexe, čas
    /// otvorenia (ms) a prečítané bajty
    Stopa { kodek: Kodek, konfiguracia: Vec<u8>, paketov: usize, po_ms: u64, bajtov: u64 },
    /// načítané pakety (čas v ns **času filmu**)
    Pakety(Vec<PaketTitulkov>),
    /// čítanie zo súboru zlyhalo – dôvod bez adresy (prehrávač vypýta zálohu od servera)
    Chyba(String),
}

/// Spoločný stav prehrávača a vlákna.
#[derive(Debug, Default)]
struct Spolocne {
    poloha_ms: AtomicU64,
    posunov: AtomicU64,
    koniec: AtomicBool,
    /// požiadavky a prečítané bajty zdroja (denník, skúšky)
    statistika: Mutex<(u64, u64)>,
}

/// **Čítanie jednej titulkovej stopy z pôvodného súboru** vo vlákne „lyra-titulky“ (popis modulu). Zahodenie
/// vlákno ukončí (pri najbližšom kroku – čakanie na sieť dokončí).
#[derive(Debug)]
pub struct CitanieTitulkov {
    stopa: usize,
    sp: Arc<Spolocne>,
    spravy: Receiver<SpravaTitulkov>,
    vlakno: Option<std::thread::Thread>,
}

impl CitanieTitulkov {
    /// Spustí čítanie stopy `stopa` (poradie stopy v súbore = index prúdu servera `emb_…_<index>`) od polohy filmu
    /// `poloha_ms`. Chyba spustenia vlákna príde ako [`SpravaTitulkov::Chyba`].
    pub fn spusti(
        otvarac: Arc<dyn Otvarac>,
        stopa: usize,
        poloha_ms: u64,
        volby: VolbyTitulkovSuboru,
    ) -> CitanieTitulkov {
        let sp = Arc::new(Spolocne { poloha_ms: AtomicU64::new(poloha_ms), ..Spolocne::default() });
        let (tx, rx) = channel();
        let (sp2, tx2) = (sp.clone(), tx.clone());
        let vlakno = std::thread::Builder::new()
            .name("lyra-titulky".into())
            .spawn(move || {
                if let Err(e) = citaj(otvarac, stopa, &sp2, &tx2, volby) {
                    let _ = tx2.send(SpravaTitulkov::Chyba(e));
                }
            })
            .map(|h| h.thread().clone());
        let vlakno = match vlakno {
            Ok(v) => Some(v),
            Err(e) => {
                let _ = tx.send(SpravaTitulkov::Chyba(format!("vlákno sa nespustilo ({e})")));
                None
            }
        };
        CitanieTitulkov { stopa, sp, spravy: rx, vlakno }
    }

    /// Stopa súboru, ktorú vlákno číta.
    pub fn stopa(&self) -> usize {
        self.stopa
    }

    /// Poloha prehrávania (čas filmu, ms) – volá prehrávač v kole; vlákno ju použije pri ďalšej dávke.
    pub fn poloha(&self, ms: u64) {
        let stara = self.sp.poloha_ms.swap(ms, Ordering::Relaxed);
        // čítanie dopredu spí – zobudí sa, keď poloha prejde štvrtinu okna (nie v každom kole)
        if ms.abs_diff(stara) >= 1000 {
            self.zobud();
        }
    }

    /// Posun (pretáčanie, nový začiatok): už načítané pakety okolo `ms` pošle vlákno znova (bez sťahovania).
    pub fn posun(&self, ms: u64) {
        self.sp.poloha_ms.store(ms, Ordering::Relaxed);
        self.sp.posunov.fetch_add(1, Ordering::AcqRel);
        self.zobud();
    }

    /// Správy vlákna od posledného volania (bez čakania).
    pub fn spravy(&self) -> Vec<SpravaTitulkov> {
        self.spravy.try_iter().collect()
    }

    /// (požiadavky, prečítané bajty) zdroja po rozsahoch – denník a skúšky.
    pub fn statistika(&self) -> (u64, u64) {
        *self.sp.statistika.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn zobud(&self) {
        if let Some(v) = &self.vlakno {
            v.unpark();
        }
    }
}

impl Drop for CitanieTitulkov {
    fn drop(&mut self) {
        self.sp.koniec.store(true, Ordering::Release);
        self.zobud();
    }
}

/// Paket titulkov s časom filmu (ns) z paketu kontajnera.
fn paket_filmu(
    p: orchidea_media::Paket,
    zakladna: orchidea_jadro::Zlomok,
    zaciatok_ns: i64,
) -> PaketTitulkov {
    PaketTitulkov {
        pts_ns: p.pts.or(p.dts).and_then(|t| na_ns(t, zakladna)).map(|t| t.saturating_sub(zaciatok_ns)),
        trvanie_ns: p.trvanie.and_then(|t| na_ns(t, zakladna)),
        data: p.data,
    }
}

/// Telo vlákna: otvorenie, index stopy a dávky okolo polohy. `Err` = dôvod pre prehrávač.
fn citaj(
    otvarac: Arc<dyn Otvarac>,
    stopa: usize,
    sp: &Spolocne,
    tx: &Sender<SpravaTitulkov>,
    v: VolbyTitulkovSuboru,
) -> Result<(), String> {
    let t0 = Instant::now();
    let volby_rozsahu = VolbyRozsahu {
        blok: v.blok.max(4096),
        blokov: 16,
        usek: v.blok.max(4096),
        cakanie_na_adresu: Duration::ZERO,
        ..VolbyRozsahu::default()
    };
    let zdroj = match ZdrojRozsahu::otvor(otvarac, volby_rozsahu).map_err(|e| format!("sieť ({e})"))? {
        // H381: prvá odpoveď 200 (celý súbor) – titulky popri filme súbor celý nečítajú (záloha od servera)
        Otvorenie::Rozsah(z) if z.ovladanie().citanie_od_pozicie() == CitanieOdPozicie::Nezname => {
            return Err("server nečíta od pozície (stav 200)".into());
        }
        Otvorenie::Rozsah(z) => z,
        Otvorenie::BezRozsahu(o) => return Err(format!("server nečíta od pozície (stav {})", o.stav)),
    };
    let ovladanie = zdroj.ovladanie();
    let statistika = || {
        let s = ovladanie.statistika();
        *sp.statistika.lock().unwrap_or_else(|e| e.into_inner()) = (s.poziadaviek, s.bajtov);
        s.bajtov
    };
    let mut k =
        orchidea_media::kontajner::otvor(zdroj, Limity::default()).map_err(|e| format!("súbor ({e})"))?;
    let st = k.stopy().get(stopa).cloned().ok_or_else(|| "stopa nie je v súbore".to_string())?;
    if st.druh != DruhStopy::Titulky {
        return Err("stopa súboru nie je titulková".into());
    }
    let polohy = k
        .polohy_stopy(stopa)
        .ok_or_else(|| format!("index súboru ({}) stopu nepokrýva", k.format().meno()))?;
    let zaciatok = k.zaciatok_ns().unwrap_or(0);
    let bajtov = statistika();
    let _ = tx.send(SpravaTitulkov::Stopa {
        kodek: st.kodek.clone(),
        konfiguracia: st.konfiguracia.clone(),
        paketov: polohy.len(),
        po_ms: t0.elapsed().as_millis() as u64,
        bajtov,
    });
    let mut nacitane: BTreeMap<usize, Option<PaketTitulkov>> = BTreeMap::new();
    let mut pamat = 0usize;
    let mut posunov = sp.posunov.load(Ordering::Acquire);
    let cas_filmu = |p: &PolohaPaketu| p.cas_ns.saturating_sub(zaciatok);
    while !sp.koniec.load(Ordering::Acquire) {
        let poloha_ns = (sp.poloha_ms.load(Ordering::Relaxed) as i64).saturating_mul(1_000_000);
        let od = poloha_ns.saturating_sub(v.spat.as_nanos() as i64);
        let do_ = poloha_ns.saturating_add(v.dopredu.as_nanos() as i64);
        let i0 = polohy.partition_point(|p| cas_filmu(p) < od);
        let i1 = polohy.partition_point(|p| cas_filmu(p) <= do_);
        // posun: načítané pakety okna znova (prehrávač po posune zabudol staré) – bez siete
        let p = sp.posunov.load(Ordering::Acquire);
        if p != posunov {
            posunov = p;
            let znova: Vec<PaketTitulkov> = nacitane.range(i0..i1).filter_map(|(_, x)| x.clone()).collect();
            if !znova.is_empty() && tx.send(SpravaTitulkov::Pakety(znova)).is_err() {
                return Ok(());
            }
        }
        // poradie: titulok tesne pred polohou (môže byť na obrazovke) a ďalej dopredu, potom zvyšok pred polohou
        let teraz = polohy.partition_point(|p| cas_filmu(p) <= poloha_ns).saturating_sub(1).max(i0);
        let chybajuce: Vec<usize> =
            (teraz..i1).chain(i0..teraz).filter(|i| !nacitane.contains_key(i)).take(v.davka.max(1)).collect();
        if chybajuce.is_empty() {
            // všetko okolo polohy je načítané – spánok, kým sa poloha nepohne (posun alebo hranie zobudí)
            std::thread::park_timeout(Duration::from_secs(5));
            continue;
        }
        let mut davka = Vec::new();
        for i in chybajuce {
            if sp.koniec.load(Ordering::Acquire) || sp.posunov.load(Ordering::Acquire) != posunov {
                break;
            }
            let paket = match k.paket_na(stopa, &polohy[i]) {
                Ok(p) => p.map(|p| paket_filmu(p, st.zakladna, zaciatok)),
                Err(orchidea_jadro::Chyba::VstupVystup(e)) => {
                    statistika();
                    return Err(format!("sieť ({e})"));
                }
                // poškodený paket sa preskočí (ostatné ďalej)
                Err(_) => None,
            };
            pamat += paket.as_ref().map_or(0, |p| p.data.len());
            if let Some(p) = &paket {
                // prvý titulok hneď, ostatné spolu na konci dávky
                if nacitane.is_empty() || i == teraz {
                    if tx.send(SpravaTitulkov::Pakety(vec![p.clone()])).is_err() {
                        return Ok(());
                    }
                } else {
                    davka.push(p.clone());
                }
            }
            nacitane.insert(i, paket);
        }
        statistika();
        if !davka.is_empty() && tx.send(SpravaTitulkov::Pakety(davka)).is_err() {
            return Ok(());
        }
        // pamäť ohraničená: preč pakety najďalej od polohy
        while pamat > v.najviac_pamate {
            let (Some((&a, _)), Some((&b, _))) = (nacitane.first_key_value(), nacitane.last_key_value())
            else {
                break;
            };
            let kluc = if teraz.abs_diff(a) >= teraz.abs_diff(b) { a } else { b };
            pamat -= nacitane.remove(&kluc).flatten().map_or(0, |p| p.data.len());
        }
        std::thread::park_timeout(v.pokoj);
    }
    Ok(())
}

/// Vlastné zapisovače Matroska a MP4 pre skúšky (syntetické súbory s titulkami).
#[cfg(test)]
#[path = "../../../media/tests/spolocne/mod.rs"]
mod mkv_skusobny;

#[cfg(test)]
mod skusky {
    use super::mkv_skusobny::*;
    use super::*;
    use crate::rozsah::skusky::{OtvaracServera, PametovyServer};

    /// Blok s trvaním (Matroska `BlockGroup`: `Block` + `BlockDuration`, ms) – textové titulky.
    fn blok_s_trvanim(stopa: u64, rel: i16, trvanie: u64, data: &[u8]) -> Vec<u8> {
        prvok(0xA0, &spoj(&[prvok(0xA1, &telo_bloku(stopa, rel, 0, &[data])), uint(0x9B, trvanie)]))
    }

    /// Film MKV `sekund` s: obraz (veľké snímky – 64 KiB, aby čítanie celého súboru bolo vidno), titulky SubRip
    /// každé 3 s („T<n>“ od n × 3 s + 0,2 s na 1,5 s), `SeekHead` a `Cues` obrazu aj titulkov (mkvmerge:
    /// `CueRelativePosition`).
    fn film(sekund: u64, s_relativnou: bool) -> Vec<u8> {
        let hlavicka = spoj(&[
            info(1_000_000, sekund as f64 * 1000.0),
            stopy(&[
                stopa(1, 1, "V_MPEG4/ISO/AVC", &[video(320, 240)]),
                stopa(2, 0x11, "S_TEXT/UTF8", &[text(0x22B59C, "cze")]),
            ]),
        ]);
        // SeekHead na Cues: dĺžka závisí od polohy – skladá sa, kým sa neustáli
        let mut dlzka_sh = seek_head(&[(0x1C53BB6B, 0)]).len();
        loop {
            let mut obsah = hlavicka.clone();
            let mut body = Vec::new();
            for z in 0..sekund {
                let p = (dlzka_sh + obsah.len()) as u64;
                let mut c = vec![uint(0xE7, z * 1000), simple(1, 0, true, &vec![z as u8; 64 << 10])];
                let mut rel = None;
                if z % 3 == 0 {
                    rel = Some(c.iter().map(Vec::len).sum::<usize>() as u64);
                    c.push(blok_s_trvanim(2, 200, 1500, format!("T{}", z / 3).as_bytes()));
                }
                obsah.extend(prvok(0x1F43B675, &spoj(&c)));
                body.push((z * 1000, 1u64, p, None));
                if let Some(r) = rel {
                    body.push((z * 1000 + 200, 2, p, s_relativnou.then_some(r)));
                }
            }
            let b: Vec<Vec<u8>> = body
                .iter()
                .map(|&(c, s, p, r): &(u64, u64, u64, Option<u64>)| {
                    let mut poz = vec![uint(0xF7, s), uint(0xF1, p)];
                    if let Some(r) = r {
                        poz.push(uint(0xF0, r));
                    }
                    prvok(0xBB, &spoj(&[uint(0xB3, c), prvok(0xB7, &spoj(&poz))]))
                })
                .collect();
            let sh = seek_head(&[(0x1C53BB6B, (dlzka_sh + obsah.len()) as u64)]);
            if sh.len() != dlzka_sh {
                dlzka_sh = sh.len();
                continue;
            }
            obsah.extend(prvok(0x1C53BB6B, &spoj(&b)));
            let mut d = sh;
            d.extend(obsah);
            return spoj(&[ebml("matroska"), segment(&d)]);
        }
    }

    fn rychle() -> VolbyTitulkovSuboru {
        VolbyTitulkovSuboru {
            pokoj: Duration::from_millis(1),
            dopredu: Duration::from_secs(30),
            ..Default::default()
        }
    }

    /// Počká na správy, kým `hotovo` nepovie dosť (najviac 10 s).
    fn cakaj(c: &CitanieTitulkov, mut hotovo: impl FnMut(&[SpravaTitulkov]) -> bool) -> Vec<SpravaTitulkov> {
        let od = Instant::now();
        let mut v = Vec::new();
        while od.elapsed() < Duration::from_secs(10) {
            v.extend(c.spravy());
            if hotovo(&v) {
                return v;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("vlákno neodpovedalo: {v:?}");
    }

    fn texty(v: &[SpravaTitulkov]) -> Vec<(i64, String)> {
        let mut t: Vec<(i64, String)> = v
            .iter()
            .filter_map(|s| match s {
                SpravaTitulkov::Pakety(p) => Some(p),
                _ => None,
            })
            .flatten()
            .map(|p| (p.pts_ns.unwrap() / 1_000_000, String::from_utf8_lossy(&p.data).into_owned()))
            .collect();
        t.sort();
        t.dedup();
        t
    }

    /// **H223:** MKV 160 s (~10 MiB) – pokračovanie od 60 s: prvý titulok okolo polohy, len okno 30 s dopredu, bez
    /// čítania celého súboru (hlavička a index raz – okno čítačky 4 MiB, potom len malé požiadavky na pakety);
    /// trvanie z `BlockDuration`; posun späť pošle načítané znova bez siete, nové dočíta.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn mkv_od_polohy_po_davkach_a_posun() {
        let data = film(160, true);
        let dlzka = data.len() as u64;
        let s = PametovyServer::novy(data, Some("\"v1\""));
        let c = CitanieTitulkov::spusti(Arc::new(OtvaracServera(s.clone())), 1, 60_000, rychle());
        let v = cakaj(&c, |v| texty(v).iter().any(|(t, _)| *t >= 90_000 - 3000));
        let SpravaTitulkov::Stopa { kodek, paketov, .. } = &v[0] else { panic!("{v:?}") };
        assert_eq!(*kodek, Kodek::TextUtf8);
        assert_eq!(*paketov, 54);
        let t = texty(&v);
        assert_eq!(t[0], (51_200, "T17".into()), "10 s pred polohou");
        assert!(t.iter().all(|(ms, _)| (50_000..=90_200).contains(ms)), "len okno okolo polohy: {t:?}");
        let pk = v.iter().find_map(|s| match s {
            SpravaTitulkov::Pakety(p) => p.first().cloned(),
            _ => None,
        });
        assert_eq!(pk.unwrap().trvanie_ns, Some(1_500_000_000), "trvanie z BlockDuration");
        std::thread::sleep(Duration::from_millis(50));
        let (poziadaviek, bajtov) = c.statistika();
        assert!(
            bajtov < (4 << 20) + (512 << 10) && poziadaviek < 40,
            "nečíta celý súbor: {bajtov} z {dlzka} B, {poziadaviek} požiadaviek"
        );
        // posun späť na 55 s: načítané (T17, T18 …) hneď z pamäte, bez siete
        let pred = c.statistika();
        c.posun(55_000);
        let v = cakaj(&c, |v| texty(v).iter().any(|(t, _)| *t == 54_200));
        assert!(texty(&v).contains(&(57_200, "T19".into())));
        // posun dopredu na 100 s: nové pakety zo siete
        c.posun(100_000);
        let v = cakaj(&c, |v| texty(v).iter().any(|(t, _)| *t == 105_200));
        assert!(texty(&v).contains(&(105_200, "T35".into())));
        assert!(c.statistika().0 > pred.0, "dočítané zo siete");
    }

    /// **H223:** index bez `CueRelativePosition` (nie mkvmerge) – chyba s dôvodom (záloha od servera), nie čítanie
    /// celého súboru; server bez rozsahov a vypršaná adresa tiež chyba.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn bez_indexu_a_chyba_siete() {
        let s = PametovyServer::novy(film(20, false), None);
        let c = CitanieTitulkov::spusti(Arc::new(OtvaracServera(s)), 1, 0, rychle());
        let v = cakaj(&c, |v| v.iter().any(|s| matches!(s, SpravaTitulkov::Chyba(_))));
        assert!(matches!(&v[0], SpravaTitulkov::Chyba(d) if d.contains("nepokrýva")), "{v:?}");
        let s = PametovyServer::novy(film(20, true), None);
        s.bez_rozsahu.store(true, Ordering::Release);
        let c = CitanieTitulkov::spusti(Arc::new(OtvaracServera(s)), 1, 0, rychle());
        let v = cakaj(&c, |v| !v.is_empty());
        assert!(matches!(&v[0], SpravaTitulkov::Chyba(d) if d.contains("od pozície")), "{v:?}");
        let s = PametovyServer::novy(film(20, true), None);
        s.vyprsana.store(true, Ordering::Release);
        let c = CitanieTitulkov::spusti(Arc::new(OtvaracServera(s)), 1, 0, rychle());
        let v = cakaj(&c, |v| !v.is_empty());
        assert!(matches!(&v[0], SpravaTitulkov::Chyba(d) if d.starts_with("sieť")), "{v:?}");
        // obrazová stopa nie je titulková
        let s = PametovyServer::novy(film(20, true), None);
        let c = CitanieTitulkov::spusti(Arc::new(OtvaracServera(s)), 0, 0, rychle());
        let v = cakaj(&c, |v| !v.is_empty());
        assert!(matches!(&v[0], SpravaTitulkov::Chyba(d) if d.contains("nie je titulková")), "{v:?}");
    }

    /// **H223:** MP4 – vzorky titulkovej stopy (`tx3g`) z tabuliek, čas a trvanie vzorky.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn mp4_tx3g_z_tabuliek() {
        use super::mkv_skusobny::mp4::{StopaMp4, avc1, subor};
        let tx3g = |t: &str| {
            let mut v = (t.len() as u16).to_be_bytes().to_vec();
            v.extend_from_slice(t.as_bytes());
            v
        };
        let obraz: Vec<_> = (0..300u32).map(|k| (vec![k as u8; 8000], 100, 0, k % 10 == 0)).collect();
        let text: Vec<_> = (0..10u32).map(|k| (tx3g(&format!("V{k}")), 3000, 0, true)).collect();
        let mut d = subor(
            &[
                StopaMp4 {
                    id: 1,
                    video: true,
                    mierka: 1000,
                    vzorky: obraz,
                    vzoriek_v_kusku: 10,
                    uprava: None,
                    zaznam: avc1(),
                },
                StopaMp4 {
                    id: 2,
                    video: false,
                    mierka: 1000,
                    vzorky: text,
                    vzoriek_v_kusku: 1,
                    uprava: None,
                    zaznam: (*b"tx3g", vec![0u8; 46]),
                },
            ],
            false,
            false,
            false,
        );
        let i = d.windows(4).position(|w| w == b"soun").unwrap();
        d[i..i + 4].copy_from_slice(b"sbtl");
        let s = PametovyServer::novy(d, None);
        let c = CitanieTitulkov::spusti(Arc::new(OtvaracServera(s)), 1, 12_000, rychle());
        let v = cakaj(&c, |v| texty(v).len() >= 8);
        assert!(matches!(&v[0], SpravaTitulkov::Stopa { kodek: Kodek::TextUtf8, paketov: 10, .. }), "{v:?}");
        let t = texty(&v);
        assert_eq!(t[0].0, 3000, "od 10 s pred polohou");
        assert!(t.iter().any(|(ms, d)| *ms == 12_000 && d.ends_with("V4")), "{t:?}");
    }
}
