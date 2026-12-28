//! **Sťahovanie HLS s vydaniami** (H479) – archív a VOD poskytovateľa v tvare HLS s fMP4 (`EXT-X-MAP`) a so
//! samostatnými zvukovými vydaniami a titulkami (`EXT-X-MEDIA … URI=…`, RFC 8216 §4.3.4.1).
//!
//! - **Rozhodnutie:** zoznam z kandidáta (aj po presmerovaní z `.ts`/`timeshift.php`) je hlavný → variant podľa
//!   stropu toku ([`crate::hls_vydania::vyber`]); keď má mediálny zoznam videa `EXT-X-MAP` (fMP4), sťahujú sa
//!   video, **všetky** zvukové vydania a titulky (odznačené v návrhu nie); inak pôvodná cesta H467 (segmenty
//!   MPEG-TS jedného variantu so zvukom vo variante).
//! - **Jedno spojenie naraz** (pravidlo účtu): stopy sa striedajú po segmentoch podľa času – vždy sa stiahne
//!   segment stopy, ktorá má zatiaľ najmenej stiahnutého času (video i, zvuky i, titulky i, video i+1 …).
//! - **Pokračovanie:** každá stopa má vlastný dočasný súbor `<meno>.s<ID>.cast` a v stave posledný celý segment
//!   a dĺžku súboru; neúplný segment sa po prerušení odreže. Stav nemá adresy (ani mediálnych zoznamov – môžu
//!   niesť token); po obnovení sa zoznamy načítajú znova z kandidáta.
//! - **Orezanie archívu:** server oreže okno presne (`utc`/`duration`, sonda 27. 12.); segmenty, ktoré začínajú
//!   za koncom relácie (+ 2 s), sa už nesťahujú. `EXT-X-PROGRAM-DATE-TIME` prvého segmentu videa sa uloží – pri
//!   zlúčení posunie orezanie presne na začiatok relácie.

use super::*;
use crate::hls_vydania::{self, ID_VIDEA, PopisHls, StopaHls};
use crate::mkv::DruhMkv;
use crate::stav::StavStopyHls;
use crate::zlucenie::{self, ObsahZdroja, ZdrojZlucenia};

/// Rezerva za koncom relácie pri sťahovaní segmentov (ms).
const REZERVA_KONCA_MS: u64 = 2000;
/// Najväčšia odchýlka `EXT-X-PROGRAM-DATE-TIME` od okna plánu, pri ktorej sa orezanie podľa nej posunie (s).
pub const NAJVIAC_POSUN_PDT_S: i64 = 900;

/// Dni od 1970-01-01 pre dátum gregoriánskeho kalendára (H. Hinnant, „days_from_civil“).
fn dni_od_1970(r: i64, m: u32, d: u32) -> i64 {
    let r = if m <= 2 { r - 1 } else { r };
    let era = r.div_euclid(400);
    let roe = r - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = roe * 365 + roe / 4 - roe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `EXT-X-PROGRAM-DATE-TIME` (ISO 8601 / RFC 3339: `2026-12-27T10:00:00.000Z`, `+01:00`, `+0100`) → ms od 1970
/// UTC. Bez pásma sa berie UTC.
pub fn cas_programu_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    let (datum, cas) = s.split_once(['T', 't', ' '])?;
    let mut d = datum.split('-');
    let r: i64 = d.next()?.parse().ok()?;
    let m: u32 = d.next()?.parse().ok()?;
    let den: u32 = d.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&den) {
        return None;
    }
    let koniec_casu = cas.find(['Z', 'z', '+', '-']).unwrap_or(cas.len());
    let (hms, pasmo) = cas.split_at(koniec_casu);
    let mut c = hms.split(':');
    let h: i64 = c.next()?.parse().ok()?;
    let min: i64 = c.next()?.parse().ok()?;
    let sek_text = c.next().unwrap_or("0");
    let (sek, zlomok) = sek_text.split_once('.').unwrap_or((sek_text, ""));
    let sek: i64 = sek.parse().ok()?;
    let ms: i64 = format!("{:0<3}", &zlomok[..zlomok.len().min(3)]).parse().unwrap_or(0);
    let posun_min = match pasmo.chars().next() {
        Some('+') | Some('-') => {
            let z = if pasmo.starts_with('-') { -1 } else { 1 };
            let p: String = pasmo[1..].chars().filter(char::is_ascii_digit).collect();
            let (ph, pm) =
                (p.get(..2)?.parse::<i64>().ok()?, p.get(2..4).unwrap_or("0").parse::<i64>().ok()?);
            z * (ph * 60 + pm)
        }
        _ => 0,
    };
    let s = dni_od_1970(r, m, den) * 86_400 + h * 3600 + min * 60 + sek - posun_min * 60;
    Some(s * 1000 + ms)
}

/// Orezanie podľa `EXT-X-PROGRAM-DATE-TIME`: posun = začiatok okna plánu − čas prvého segmentu. Použije sa, keď
/// je do [`NAJVIAC_POSUN_PDT_S`] (väčší = server chápe `start` v inom pásme, obsah je z iného času – pozri
/// [`VolbyStahovania::over_cas_servera`]). Vráti orezanie
/// a (posun v s, použitý).
pub fn oprava_pdt(
    plan: &PlanStiahnutia,
    o: Orezanie,
    pdt_ms: Option<i64>,
) -> (Orezanie, Option<(i64, bool)>) {
    let (Some(okno), Some(pdt)) = (plan.okno, pdt_ms) else { return (o, None) };
    let posun_ms = okno.zaciatok * 1000 - pdt;
    let posun_s = (posun_ms as f64 / 1000.0).round() as i64;
    if posun_s.abs() > NAJVIAC_POSUN_PDT_S {
        return (o, Some((posun_s, false)));
    }
    let d = posun_ms as f64 / 1000.0;
    let zac = (o.zaciatok_s + d).max(0.0);
    (Orezanie { zaciatok_s: zac, koniec_s: (o.koniec_s + d).max(zac) }, Some((posun_s, true)))
}

/// Odtlačok výberu stôp (bez adries).
fn odtlacok(stopy: &[StopaHls]) -> u64 {
    let t: Vec<String> = stopy.iter().map(|s| format!("{}:{:?}:{:?}", s.id, s.druh, s.popis)).collect();
    crate::plan::fnv1a(t.join(";").as_bytes())
}

fn znak_druhu(d: DruhMkv) -> char {
    match d {
        DruhMkv::Video => 'v',
        DruhMkv::Zvuk => 'a',
        DruhMkv::Titulky => 't',
    }
}

fn druh_zo_znaku(c: char) -> DruhMkv {
    match c {
        'v' => DruhMkv::Video,
        'a' => DruhMkv::Zvuk,
        _ => DruhMkv::Titulky,
    }
}

/// Zoznam má inicializáciu fMP4.
fn ma_init(z: &MedialnyZoznam) -> bool {
    z.segmenty.iter().any(|s| s.inicializacia.is_some())
}

/// Stopa počas sťahovania.
struct Bezna {
    adresa: TajnaAdresa,
    zoznam: Option<MedialnyZoznam>,
    nacitane_ms: u64,
}

impl Kontext<'_> {
    /// Cesta dočasného súboru stopy HLS.
    pub(super) fn cesta_stopy(&self, id: u64) -> PathBuf {
        pridaj(&self.cesty.kmen, &format!(".s{id}.cast"))
    }

    /// Otvorí dočasné súbory stôp a skráti ich na dĺžku zo stavu.
    fn otvor_stopy(&mut self) -> Result<(), Zlyhanie> {
        self.subory_stop.clear();
        for i in 0..self.stav.stopy.len() {
            let n = self.stav.stopy[i].bajtov;
            let cesta = self.cesta_stopy(self.stav.stopy[i].id);
            let mut f = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&cesta)
                .map_err(|e| disk(&e))?;
            f.set_len(n).map_err(|e| disk(&e))?;
            f.seek(SeekFrom::Start(n)).map_err(|e| disk(&e))?;
            self.subory_stop.push(f);
        }
        Ok(())
    }

    fn skrat_stopu(&mut self, i: usize, n: u64) -> Result<(), Zlyhanie> {
        let f = self.subory_stop.get_mut(i).ok_or_else(|| zlyhanie(DruhChyby::Disk, "súbor stopy chýba"))?;
        f.set_len(n).map_err(|e| disk(&e))?;
        f.seek(SeekFrom::Start(n)).map_err(|e| disk(&e))?;
        self.stav.stopy[i].bajtov = n;
        self.stav.bajtov = self.bajtov_stop();
        Ok(())
    }

    /// Súčet bajtov stôp (pre pokrok a súhrn).
    fn bajtov_stop(&self) -> u64 {
        self.stav.stopy.iter().map(|s| s.bajtov).sum()
    }

    /// Odpoveď na segment (alebo inicializáciu) stopy `i`; neúplný segment sa odreže.
    #[allow(clippy::too_many_arguments)]
    fn prijmi_do_stopy(
        &mut self,
        i: usize,
        h: &HlavickyOdpovede,
        telo: &mut dyn Read,
        s_rozsahom: bool,
        zac: u64,
        vtt_od_ms: Option<u64>,
        prvy: bool,
    ) -> Pokus<()> {
        match (h.stav, s_rozsahom) {
            (200, false) | (206, true) => {}
            (200, true) => {
                return Pokus::Zlyhanie(zlyhanie(DruhChyby::Obsah, "server nevie Range pre EXT-X-BYTERANGE"));
            }
            _ => return neuspech(h, self.teraz_s),
        }
        let vrat = |k: &mut Self, p: Pokus<()>| match k.skrat_stopu(i, zac) {
            Ok(()) => p,
            Err(z) => Pokus::Zlyhanie(z),
        };
        let mut buf = vec![0u8; KUS];
        let mut vtt: Vec<u8> = Vec::new();
        let mut prijate = 0u64;
        loop {
            if let Err(z) = self.over_zrusenie() {
                return vrat(self, Pokus::Zlyhanie(z));
            }
            if self.pauza.load(Ordering::Relaxed) {
                return vrat(self, Pokus::Pauza);
            }
            let n = match telo.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    let p =
                        Pokus::Opakuj { cakaj_ms: None, pokrok: false, dovod: "prerušený segment".into() };
                    return vrat(self, p);
                }
            };
            if vtt_od_ms.is_some() {
                if vtt.len() + n > zlucenie::NAJVIAC_VTT {
                    return vrat(
                        self,
                        Pokus::Zlyhanie(zlyhanie(DruhChyby::Obsah, "priveľký segment titulkov")),
                    );
                }
                vtt.extend_from_slice(&buf[..n]);
                prijate += n as u64;
                continue;
            }
            if prijate == 0 && !zaciatok_mp4(&buf[..n]) {
                let druh = if prvy { DruhChyby::Nedostupne } else { DruhChyby::Obsah };
                return vrat(self, Pokus::Zlyhanie(zlyhanie(druh, "segment nie je fMP4")));
            }
            if let Err(e) = self.subory_stop[i].write_all(&buf[..n]) {
                return Pokus::Zlyhanie(disk(&e));
            }
            prijate += n as u64;
            self.stav.stopy[i].bajtov += n as u64;
            self.stav.bajtov += n as u64;
            self.pokrok(false);
        }
        if h.dlzka.is_some_and(|d| prijate < d) {
            let p =
                Pokus::Opakuj { cakaj_ms: None, pokrok: false, dovod: "segment skončil predčasne".into() };
            return vrat(self, p);
        }
        if let Some(od) = vtt_od_ms {
            let ramec = zlucenie::ramec_vtt(od, &vtt);
            if let Err(e) = self.subory_stop[i].write_all(&ramec) {
                return Pokus::Zlyhanie(disk(&e));
            }
            self.stav.stopy[i].bajtov += ramec.len() as u64;
            self.stav.bajtov += ramec.len() as u64;
        }
        Pokus::Ok(())
    }
}

/// Začiatok segmentu fMP4: box ISO BMFF známeho typu (§4.2).
fn zaciatok_mp4(d: &[u8]) -> bool {
    d.len() >= 8
        && matches!(
            &d[4..8],
            b"ftyp" | b"styp" | b"moov" | b"moof" | b"sidx" | b"prft" | b"emsg" | b"free" | b"mdat" | b"uuid"
        )
}

impl<S: SietStiahnutia> Beh<'_, S> {
    /// Načíta a rozloží jeden zoznam (bez rozhodovania hlavný/mediálny); vráti zoznam, konečnú adresu a čas.
    fn nacitaj_hls(&mut self, adresa: &TajnaAdresa) -> Result<(Hls, TajnaAdresa, u64), Zlyhanie> {
        let t = self.siet.teraz_ms();
        let a = adresa.clone();
        let (telo, konecna) = self.s_opakovanim(|b| b.pokus_text(&a))?;
        let text = String::from_utf8_lossy(&telo);
        if !hls_vydania::je_zoznam_hls(text.as_bytes()) {
            return Err(zlyhanie(DruhChyby::Nedostupne, "odpoveď nie je zoznam HLS"));
        }
        let text = text.trim_start_matches('\u{feff}').trim_start();
        match hls::rozober_zhovievavo(text, konecna.odkaz()) {
            Ok(h) => Ok((h, konecna, t)),
            Err(_) => Err(zlyhanie(DruhChyby::Nedostupne, "zoznam HLS sa nedá rozložiť")),
        }
    }

    /// HLS z adresy kandidáta (aj presmerovaného priameho kandidáta): hlavný zoznam s vydaniami a fMP4 → stopy
    /// zvlášť, inak pôvodná cesta jedného prúdu MPEG-TS.
    pub(super) fn stiahni_hls_adresu(&mut self, adresa: TajnaAdresa) -> Result<(), Zlyhanie> {
        let (hls, konecna, t) = self.nacitaj_hls(&adresa)?;
        match hls {
            Hls::Medialny(z) => {
                if ma_init(&z) {
                    let video = StopaHls {
                        id: ID_VIDEA,
                        druh: DruhMkv::Video,
                        adresa: konecna.clone(),
                        popis: PopisHls::default(),
                    };
                    return self.stiahni_vydania(vec![video], Some((konecna, z, t)));
                }
                self.stiahni_hls_jeden(konecna, z, t)
            }
            Hls::Hlavny(h) => {
                let vyber = hls_vydania::vyber(&h, self.k.volby.strop_toku_bps)
                    .ok_or_else(|| zlyhanie(DruhChyby::Nedostupne, "hlavný zoznam bez variantu"))?;
                let mut va = vyber.stopy[0].adresa.clone();
                let (z, t) = self.nacitaj_zoznam(&mut va)?;
                if ma_init(&z) {
                    return self.stiahni_vydania(vyber.stopy, Some((va, z, t)));
                }
                self.stiahni_hls_jeden(va, z, t)
            }
        }
    }

    /// Čas prvého segmentu: segmenty stiahnuté z iného času (predošlý pokus so zlým posunom) sa zahodia; keď zoznam
    /// začína inde, než žiadal plán, a hostiteľ to chce vedieť, skončí sa pred sťahovaním.
    fn over_cas_archivu(&mut self, pdt_ms: Option<i64>) -> Result<(), Zlyhanie> {
        if let (Some(stary), Some(novy)) = (self.k.stav.pdt_ms, pdt_ms)
            && stary.abs_diff(novy) > 2000
        {
            for i in 0..self.k.stav.stopy.len() {
                self.k.skrat_stopu(i, 0)?;
                let s = &mut self.k.stav.stopy[i];
                (s.segment, s.segmentov, s.trvanie_ms) = (None, 0, 0);
                s.hotova = s.format == 'x';
            }
            self.k.stav.segmentov = 0;
            self.k.stav.segment = None;
            self.k.stav.trvanie_ms = 0;
            self.k.stav.pdt_ms = None;
        }
        if self.k.stav.pdt_ms.is_none() {
            self.k.stav.pdt_ms = pdt_ms;
        }
        if !self.k.volby.over_cas_servera {
            return Ok(());
        }
        let Some(o) = self.k.plan.orezanie else { return Ok(()) };
        if let (_, Some((posun_s, false))) = oprava_pdt(self.k.plan, o, pdt_ms) {
            self.k.posun_pdt = Some((posun_s, false));
            self.k.zmaz_stopy();
            self.k.subor = None;
            let _ = fs::remove_file(&self.k.cesty.surovy);
            let _ = fs::remove_file(&self.k.cesty.stav);
            return Err(zlyhanie(DruhChyby::CasServera, format!("archív začína o {posun_s} s inde")));
        }
        Ok(())
    }

    /// Stopy HLS s vydaniami: zoznamy, striedavé sťahovanie po segmentoch, stav pokračovania.
    fn stiahni_vydania(
        &mut self,
        vsetky: Vec<StopaHls>,
        video: Option<(TajnaAdresa, MedialnyZoznam, u64)>,
    ) -> Result<(), Zlyhanie> {
        let pv = &self.k.volby.prebalenie;
        let stopy: Vec<StopaHls> = vsetky
            .into_iter()
            .filter(|s| pv.vyber.berie(s.id) && (!pv.len_zvuk || s.druh == DruhMkv::Zvuk))
            .collect();
        if stopy.is_empty() {
            return Err(zlyhanie(DruhChyby::Obsah, "žiadna vybraná stopa HLS"));
        }
        let otl = odtlacok(&stopy);
        let pokracuje = self.k.stav.odtlacok == otl
            && self.k.stav.stopy.len() == stopy.len()
            && self.k.stav.stopy.iter().zip(&stopy).all(|(a, b)| a.id == b.id);
        if !pokracuje {
            self.k.stav.odtlacok = otl;
            self.k.stav.stopy = stopy
                .iter()
                .map(|s| StavStopyHls {
                    id: s.id,
                    druh: znak_druhu(s.druh),
                    format: 'f',
                    popis: s.popis.clone(),
                    ..StavStopyHls::default()
                })
                .collect();
            self.k.stav.bajtov = 0;
            self.k.stav.segmentov = 0;
            self.k.stav.segment = None;
            self.k.stav.trvanie_ms = 0;
            self.k.stav.pdt_ms = None;
        }
        self.k.otvor_stopy()?;
        self.k.stav.bajtov = self.k.bajtov_stop();
        // mediálne zoznamy všetkých stôp (video už je načítané)
        let mut bezne: Vec<Bezna> = Vec::new();
        let mut video = video;
        for s in &stopy {
            match video.take().filter(|_| s.id == ID_VIDEA) {
                Some((a, z, t)) => bezne.push(Bezna { adresa: a, zoznam: Some(z), nacitane_ms: t }),
                None => bezne.push(Bezna { adresa: s.adresa.clone(), zoznam: None, nacitane_ms: 0 }),
            }
        }
        for (i, b) in bezne.iter_mut().enumerate() {
            if self.k.stav.stopy[i].format == 'x' {
                continue;
            }
            if b.zoznam.is_none() {
                let (z, t) = self.nacitaj_zoznam(&mut b.adresa)?;
                b.zoznam = Some(z);
                b.nacitane_ms = t;
            }
            let Some(z) = b.zoznam.as_ref() else { continue };
            self.over_zoznam(i, z)?;
        }
        let pdt_ms = self
            .k
            .stav
            .stopy
            .iter()
            .position(|s| s.druh == 'v')
            .and_then(|i| bezne[i].zoznam.as_ref())
            .and_then(|z| z.segmenty.first()?.cas_programu.as_deref().and_then(cas_programu_ms));
        self.over_cas_archivu(pdt_ms)?;
        self.k.ohlas_stopy(crate::hls_vydania::stopy_zdroja(&stopy));
        // hranica sťahovania: koniec relácie (orezanie, posunuté podľa PDT) alebo dĺžka okna
        let hranica_ms: Option<u64> = match (self.k.volby.orezat, self.k.plan.orezanie) {
            (true, Some(o)) => {
                let (o, _) = oprava_pdt(self.k.plan, o, self.k.stav.pdt_ms);
                Some((o.koniec_s.max(0.0) * 1000.0) as u64 + REZERVA_KONCA_MS)
            }
            _ => self.k.plan.okno.map(|o| o.trvanie_s().max(0) as u64 * 1000),
        };
        self.k.uloz_stav()?;
        let mut nezmenenych = 0u32;
        loop {
            self.k.segmentov_celkom =
                bezne.iter().all(|b| b.zoznam.as_ref().is_some_and(|z| !z.zivy())).then(|| {
                    bezne
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| self.k.stav.stopy[*i].format != 'x')
                        .map(|(_, b)| pocet_po_hranicu(b.zoznam.as_ref(), hranica_ms))
                        .sum()
                });
            // stopa s najmenej stiahnutým časom, ktorá má ďalší segment
            let mut dalsi: Option<(usize, Segment)> = None;
            for (i, b) in bezne.iter().enumerate() {
                let st = &self.k.stav.stopy[i];
                if st.hotova || st.format == 'x' {
                    continue;
                }
                if hranica_ms.is_some_and(|h| st.trvanie_ms >= h) {
                    continue;
                }
                let Some(z) = b.zoznam.as_ref() else { continue };
                let Some(seg) = z.segmenty.iter().find(|s| st.segment.is_none_or(|p| s.cislo > p)) else {
                    continue;
                };
                if dalsi.as_ref().is_none_or(|(j, _)| st.trvanie_ms < self.k.stav.stopy[*j].trvanie_ms) {
                    dalsi = Some((i, seg.clone()));
                }
            }
            if let Some((i, seg)) = dalsi {
                nezmenenych = 0;
                self.stiahni_segment_stopy(i, &seg)?;
                continue;
            }
            // nič na stiahnutie: hotovo, alebo obnova živých zoznamov
            let zive: Vec<usize> = (0..bezne.len())
                .filter(|&i| {
                    let st = &self.k.stav.stopy[i];
                    st.format != 'x'
                        && !st.hotova
                        && hranica_ms.is_none_or(|h| st.trvanie_ms < h)
                        && bezne[i].zoznam.as_ref().is_some_and(MedialnyZoznam::zivy)
                })
                .collect();
            if zive.is_empty() {
                break;
            }
            nezmenenych += 1;
            if nezmenenych >= self.k.volby.najviac_nezmenenych.max(1) {
                break;
            }
            for i in zive {
                let z = bezne[i].zoznam.as_ref().map_or(1, |z| z.cielove_trvanie_s.max(1));
                let o = bezne[i].nacitane_ms + z * 1000;
                let teraz = self.siet.teraz_ms();
                if teraz < o {
                    self.cakaj(o - teraz)?;
                }
                let mut a = bezne[i].adresa.clone();
                let (z, t) = self.nacitaj_zoznam(&mut a)?;
                self.over_zoznam(i, &z)?;
                bezne[i] = Bezna { adresa: a, zoznam: Some(z), nacitane_ms: t };
            }
        }
        for st in &mut self.k.stav.stopy {
            st.hotova = true;
        }
        let video_nic = self.k.stav.stopy.iter().any(|s| s.druh == 'v' && s.segmentov == 0);
        if self.k.stav.segmentov == 0 || video_nic {
            return Err(zlyhanie(DruhChyby::Nedostupne, "prázdny zoznam HLS"));
        }
        self.k.uloz_stav()
    }

    /// Kontrola mediálneho zoznamu stopy: šifrovanie, jedna inicializácia; formát stopy (fMP4 / WebVTT / nič).
    fn over_zoznam(&mut self, i: usize, z: &MedialnyZoznam) -> Result<(), Zlyhanie> {
        if z.segmenty.iter().any(|s| s.sifrovanie.is_some()) {
            return Err(zlyhanie(DruhChyby::Obsah, "šifrované HLS zatiaľ nie"));
        }
        let mut init = z.segmenty.iter().filter_map(|s| s.inicializacia.as_ref());
        if let Some(prva) = init.next()
            && init.any(|x| x != prva)
        {
            return Err(zlyhanie(DruhChyby::Obsah, "zmena EXT-X-MAP v zozname zatiaľ nie"));
        }
        let st = &mut self.k.stav.stopy[i];
        if st.segmentov == 0 && st.bajtov == 0 {
            st.format = match (ma_init(z), st.druh) {
                (true, _) => 'f',
                (false, 't') => 'w',
                // zvuk bez fMP4 (MPEG-TS, ADTS) – zatiaľ sa nestiahne, súbor ostane bez neho
                _ => 'x',
            };
            if st.format == 'x' {
                st.hotova = true;
            }
        }
        Ok(())
    }

    /// Stiahne ďalší segment stopy `i` (pred prvým inicializáciu fMP4) a uloží stav.
    fn stiahni_segment_stopy(&mut self, i: usize, seg: &Segment) -> Result<(), Zlyhanie> {
        let format = self.k.stav.stopy[i].format;
        if format == 'f'
            && self.k.stav.stopy[i].bajtov == 0
            && let Some(init) = seg.inicializacia.clone()
        {
            let rozsah = init.rozsah.map(|(n, o)| Rozsah { od: o, po: Some(o + n.max(1) - 1) });
            let adresa = TajnaAdresa::nova(init.adresa.clone());
            let prvy = self.k.stav.segmentov == 0;
            self.s_opakovanim(|b| {
                if let Err(z) = b.k.skrat_stopu(i, 0) {
                    return Pokus::Zlyhanie(z);
                }
                b.poziadavka(&adresa, rozsah, |k, h, telo, _| {
                    k.prijmi_do_stopy(i, h, telo, rozsah.is_some(), 0, None, prvy)
                })
            })?;
            self.k.uloz_stav()?;
        }
        let zac = self.k.stav.stopy[i].bajtov;
        let rozsah = seg.rozsah.map(|(n, o)| Rozsah { od: o, po: Some(o + n.max(1) - 1) });
        let adresa = TajnaAdresa::nova(seg.adresa.clone());
        let vtt = (format == 'w').then_some(self.k.stav.stopy[i].trvanie_ms);
        let prvy = self.k.stav.segmentov == 0;
        self.s_opakovanim(|b| {
            if let Err(z) = b.k.skrat_stopu(i, zac) {
                return Pokus::Zlyhanie(z);
            }
            b.poziadavka(&adresa, rozsah, |k, h, telo, _| {
                k.prijmi_do_stopy(i, h, telo, rozsah.is_some(), zac, vtt, prvy)
            })
        })?;
        let st = &mut self.k.stav.stopy[i];
        st.segment = Some(seg.cislo);
        st.segmentov += 1;
        st.trvanie_ms += seg.trvanie_ns / 1_000_000;
        self.k.stav.segmentov += 1;
        if st.druh == 'v' || !self.k.stav.stopy.iter().any(|s| s.druh == 'v') {
            self.k.stav.segment = Some(seg.cislo);
            self.k.stav.trvanie_ms = self.k.stav.stopy[i].trvanie_ms;
        }
        self.k.uloz_stav()?;
        self.k.pokrok(true);
        self.drz_tempo()
    }
}

/// Počet segmentov zoznamu po hranicu (ms od začiatku zoznamu).
fn pocet_po_hranicu(z: Option<&MedialnyZoznam>, hranica_ms: Option<u64>) -> u64 {
    let Some(z) = z else { return 0 };
    let mut t = 0u64;
    let mut n = 0u64;
    for s in &z.segmenty {
        if hranica_ms.is_some_and(|h| t >= h) {
            break;
        }
        n += 1;
        t += s.trvanie_ns / 1_000_000;
    }
    n
}

impl Kontext<'_> {
    /// Zdroje zlúčenia zo stavu (súbory stôp).
    fn zdroje_zlucenia(&self) -> Vec<ZdrojZlucenia> {
        self.stav
            .stopy
            .iter()
            .map(|s| ZdrojZlucenia {
                id: s.id,
                druh: druh_zo_znaku(s.druh),
                obsah: match s.format {
                    'f' if s.segmentov > 0 => ObsahZdroja::Mp4(self.cesta_stopy(s.id)),
                    'w' if s.segmentov > 0 => ObsahZdroja::Vtt(self.cesta_stopy(s.id)),
                    'x' => {
                        ObsahZdroja::Nepodporeny("vydanie bez fMP4 (MPEG-TS) zatiaľ nie, preskočené".into())
                    }
                    _ => ObsahZdroja::Nepodporeny("vydanie bez segmentov".into()),
                },
                popis: s.popis.clone(),
            })
            .collect()
    }

    /// H479: stopy HLS → jeden MKV (orezanie podľa plánu a `EXT-X-PROGRAM-DATE-TIME`).
    pub(super) fn zluc_stopy(
        &mut self,
        mut volby: VolbyPrebalenia,
    ) -> Result<(i64, Vec<ZaznamStopy>), Zlyhanie> {
        if self.volby.orezat
            && let Some(o) = self.plan.orezanie
        {
            let (o, posun) = oprava_pdt(self.plan, o, self.stav.pdt_ms);
            self.posun_pdt = posun;
            let o = match self.volby.oprava_orezania {
                Some(f) => f(self.plan, o, None),
                None => o,
            };
            volby.zaciatok_s = Some(o.zaciatok_s);
            volby.koniec_s = Some(o.koniec_s);
        }
        let zdroje = self.zdroje_zlucenia();
        let trvanie = self.stav.stopy.iter().map(|s| s.trvanie_ms).max().map(|t| t as i64);
        let chyba_p = |e: orchidea_jadro::Chyba| zlyhanie(DruhChyby::Prebalenie, format!("zlúčenie: {e}"));
        let vystup = File::create(&self.cesty.mkv_docasny).map_err(|e| disk(&e))?;
        let vysledok = zlucenie::zluc(&zdroje, BufWriter::new(vystup), &volby, trvanie, Some(self.zrusit));
        if self.zrusit.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&self.cesty.mkv_docasny);
            return Err(zlyhanie(DruhChyby::Zrusene, "zrušené počas zlúčenia"));
        }
        let (w, suhrn) = vysledok.map_err(chyba_p)?;
        let f = w.into_inner().map_err(|e| disk(e.error()))?;
        f.sync_all().map_err(|e| disk(&e))?;
        Ok((suhrn.trvanie_ms, suhrn.stopy))
    }

    /// Zmaže dočasné súbory stôp.
    pub(super) fn zmaz_stopy(&mut self) {
        self.subory_stop.clear();
        for s in &self.stav.stopy {
            let _ = fs::remove_file(self.cesta_stopy(s.id));
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn cas_programu() {
        assert_eq!(cas_programu_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(cas_programu_ms("1970-01-02T00:00:01.5Z"), Some(86_401_500));
        assert_eq!(cas_programu_ms("1970-01-01T01:00:00+01:00"), Some(0));
        assert_eq!(cas_programu_ms("1970-01-01T01:00:00.000+0100"), Some(0));
        assert_eq!(cas_programu_ms("2000-03-01T00:00:00Z"), Some(951_868_800_000));
        assert_eq!(cas_programu_ms("nič"), None);
    }

    #[test]
    fn zaciatky_mp4() {
        assert!(zaciatok_mp4(b"\0\0\0\x18stypmsdh"));
        assert!(!zaciatok_mp4(b"G@\0\x10\0\0\0\0"));
    }
}
