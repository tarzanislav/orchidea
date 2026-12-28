//! **Prebalenie MPEG-TS → Matroska** po kúskoch (sťahovanie ide prúdom).
//!
//! Postup:
//! 1. Bajty prúdu idú do živého zdroja ([`ZivyZdroj`]) a demultiplexera `orchidea_media::ts::Ts` (PAT/PMT,
//!    zloženie PES, rozbalenie 33-bitových PTS, vyrezanie rámcov zvuku) – a súčasne do vlastnej sondy PSI
//!    ([`crate::psi`]) pre deskriptory, ktoré demultiplexer nedrží (titulky DVB, typ zvuku).
//! 2. **Poradie:** pakety všetkých stôp sa zoradia podľa času dekódovania v okne 1 s (multiplex TS posiela
//!    zvuk a obraz s posunom), aby klastre Matrosky boli prepletené podľa času.
//! 3. **Hlavička:** kým nie sú známe sady parametrov videa (SPS/PPS, pri HEVC aj VPS) a prvé rámce zvuku,
//!    pakety čakajú (najviac 10 s prúdu); potom sa zapíše Tracks. Stopy bez parametrov a nepodporené kodeky
//!    (teletext – prevod na text príde neskôr, AAC v LATM, DTS …) sa zapíšu do zoznamu ako preskočené.
//! 4. **Orezanie a nula:** záznam začína kľúčovou snímkou prvej stopy videa – pri voľbe `zaciatok_s` najbližšou
//!    predchádzajúcou kľúčovou snímkou pred cieľom; časy všetkých stôp sa počítajú od jej PTS (začiatok od 0).
//!    `koniec_s` zahodí pakety s PTS za koncom a ohlási [`Prebalovac::hotovo`] (sťahovanie môže skončiť).
//! 5. **Výber, poradie, príznaky a mená stôp** (H471): odznačené stopy ([`VyberStop`]) sa vynechajú, ostatné
//!    upravia pravidlá prevzaté z UNIVERSUM a Komety ([`crate::pravidla`]) – rovnako ako pri MKV a MP4.
//! 6. **Kapitoly** (H471): pri dokončení automatické kapitoly ([`crate::kapitoly`]), zarovnané na kľúčové snímky.

use crate::kapitoly::{self, VolbyKapitol};
use crate::kodeky::{self, SadyParametrov};
use crate::mkv::{DruhMkv, PopisStopy, VolbyMkv, ZapisovacMkv, zrno_z_hodin};
use crate::os_casu::{OsCasu, Prahy, zmeraj_trvanie};
use crate::pravidla::{self, StopaNaZapis};
use crate::psi::Sonda;
use crate::subory::dopln_trvanie;
use crate::ts_prepis::PrepisTs;
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::stopa::ParametreVidea;
use orchidea_media::ts::Ts;
use orchidea_media::zivy::ZivyZdroj;
use orchidea_media::{DruhStopy, Kodek, Kontajner, Limity, Paket, Stopa};
use std::collections::VecDeque;
use std::io::{Seek, Write};
use std::sync::Arc;

/// Tiky časových značiek MPEG za sekundu.
pub const TIKOV_ZA_S: i64 = 90_000;
/// Okno zoradenia paketov podľa času dekódovania.
const OKNO_PORADIA: i64 = TIKOV_ZA_S;
/// Najdlhšie čakanie na parametre stôp pred zápisom hlavičky (dĺžka prúdu).
const NAJDLHSIE_CAKANIE: i64 = 10 * TIKOV_ZA_S;
/// Ako dlho za začiatkom orezania sa čaká na kľúčovú snímku.
const CAKANIE_NA_KLUC: i64 = 20 * TIKOV_ZA_S;
/// Koľko snímok stačí na zmeranie trvania snímky.
const SNIMOK_NA_MERANIE: u32 = 30;
/// Prvý pokus o otvorenie demultiplexera (bajty v okne); pri neúspechu sa prah zdvojnásobí.
const PRVY_PRAH: usize = 1 << 20;

/// H471: ktoré stopy zdroja sa zapíšu – kľúč je PID (MPEG-TS), `TrackNumber` (MKV) alebo `track_ID` (MP4), ako
/// ho dá [`crate::sonda_stop`] v [`crate::sonda::StopaZdroja::id`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum VyberStop {
    /// všetky stopy (predvolené – v návrhu k stiahnutiu sú označené všetky)
    #[default]
    Vsetky,
    /// len tieto stopy
    Len(Vec<u64>),
    /// všetky okrem týchto (odznačené v návrhu; stopa, ktorá v sonde nebola, sa zapíše)
    Okrem(Vec<u64>),
}

impl VyberStop {
    pub fn berie(&self, id: u64) -> bool {
        match self {
            VyberStop::Vsetky => true,
            VyberStop::Len(v) => v.contains(&id),
            VyberStop::Okrem(v) => !v.contains(&id),
        }
    }
}

/// Voľby prebalenia.
#[derive(Debug, Clone)]
pub struct VolbyPrebalenia {
    /// Preferované jazyky v poradí (jazyky dabingu – UNIVERSUM: najprv čeština, potom slovenčina; aplikácia dá
    /// jazyky používateľa) – ľubovoľný tvar ISO 639 („slk“, „slo“, „sk“). Určujú poradie stôp, predvolený zvuk
    /// a aktívne vynútené titulky.
    pub preferovane_jazyky: Vec<String>,
    /// Pri cudzom zvuku (žiadny zvuk v preferovanom jazyku) sa predvolia úplné titulky v najlepšom preferovanom
    /// jazyku (UNIVERSUM); `false` = predvolené titulky len vynútené.
    pub predvolene_titulky: bool,
    /// H471: výber stôp z návrhu k stiahnutiu.
    pub vyber: VyberStop,
    /// H471: len zvuk (Matroska audio, MKA) – obraz a titulky sa vynechajú.
    pub len_zvuk: bool,
    /// H471: meno stopy zo zdroja (MKV, MP4) ostane; inak meno podľa pravidiel („Slovenčina – AC-3 5.1“).
    pub ponechat_mena: bool,
    /// H471: kapitoly (automatické, pevné značky archívu).
    pub kapitoly: VolbyKapitol,
    /// Orezanie: začiatok a koniec v sekundách od začiatku záznamu.
    pub zaciatok_s: Option<f64>,
    pub koniec_s: Option<f64>,
    /// `Title` súboru (napr. názov relácie z EPG – vyplní volajúci).
    pub nazov: Option<String>,
    pub datum_unix_s: Option<i64>,
    /// Zrno pre UID (skúšky – rovnaké zrno = rovnaký súbor).
    pub zrno_uid: Option<u64>,
    /// Okno živého zdroja v bajtoch.
    pub okno_bajtov: usize,
    /// H479: vlastné značky titulu (`Tags` – názov, rok, TMDB, IMDB, seriál, archív TV).
    pub znacky: Option<crate::znacky::ZnackyTitulu>,
}

impl Default for VolbyPrebalenia {
    fn default() -> Self {
        VolbyPrebalenia {
            preferovane_jazyky: Vec::new(),
            predvolene_titulky: true,
            vyber: VyberStop::Vsetky,
            len_zvuk: false,
            ponechat_mena: false,
            kapitoly: VolbyKapitol::default(),
            zaciatok_s: None,
            koniec_s: None,
            nazov: None,
            datum_unix_s: None,
            zrno_uid: None,
            okno_bajtov: 32 << 20,
            znacky: None,
        }
    }
}

/// Čo sa so stopou z PMT stalo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StavStopy {
    /// Zapísaná ako stopa Matroska s týmto číslom (`TrackNumber`).
    Zapisana { cislo: u64 },
    /// Preskočená s dôvodom (nepodporený kodek, chýbajúce parametre …).
    Preskocena(String),
}

/// Stopa prúdu a jej osud.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZaznamStopy {
    pub pid: u16,
    pub druh: DruhStopy,
    pub kodek: String,
    pub jazyk: Option<String>,
    pub stav: StavStopy,
}

/// Súhrn dokončeného prebalenia.
#[derive(Debug, Clone, Default)]
pub struct Suhrn {
    pub stopy: Vec<ZaznamStopy>,
    pub blokov: u64,
    pub trvanie_ms: i64,
    /// PTS (rozbalený, tiky 90 kHz), od ktorého sa počíta čas 0.
    pub zaciatok_pts: Option<i64>,
    /// Pakety zahodené pred začiatkom, za koncom alebo pre chybu obsahu.
    pub zahodenych: u64,
    /// H471: počet zapísaných kapitol.
    pub kapitol: usize,
    /// Užitočné bajty vybraných stôp, ktoré prišli zo zdroja (aj pred začiatkom a za koncom orezania), a tie, ktoré sa
    /// zapísali – podľa nich sa pozná, že sa obsah stratil.
    pub prijatych_b: u64,
    pub zapisanych_b: u64,
}

/// Prevod rámca podľa kodeku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Prevod {
    H264,
    Hevc,
    Mpeg2,
    Aac,
    /// Rámec bez zmeny (AC-3, E-AC-3, MPEG audio).
    Bez,
    Dvb,
}

/// Kodek → (prevod, druh, CodecID) alebo dôvod preskočenia.
fn prevod(k: &Kodek) -> Result<(Prevod, DruhMkv, String), String> {
    Ok(match k {
        Kodek::H264 => (Prevod::H264, DruhMkv::Video, "V_MPEG4/ISO/AVC".into()),
        Kodek::Hevc => (Prevod::Hevc, DruhMkv::Video, "V_MPEGH/ISO/HEVC".into()),
        Kodek::Mpeg2Video => (Prevod::Mpeg2, DruhMkv::Video, "V_MPEG2".into()),
        Kodek::Aac => (Prevod::Aac, DruhMkv::Zvuk, "A_AAC".into()),
        Kodek::Ac3 => (Prevod::Bez, DruhMkv::Zvuk, "A_AC3".into()),
        Kodek::Eac3 => (Prevod::Bez, DruhMkv::Zvuk, "A_EAC3".into()),
        Kodek::MpegAudio { vrstva: v @ 1..=3 } => (Prevod::Bez, DruhMkv::Zvuk, format!("A_MPEG/L{v}")),
        Kodek::DvbTitulky => (Prevod::Dvb, DruhMkv::Titulky, "S_DVBSUB".into()),
        Kodek::Neznamy(m) if m == "teletext" => {
            return Err("teletext – prevod na text titulkov zatiaľ nie je, preskočené".into());
        }
        Kodek::AacLatm => return Err("AAC v LATM – zatiaľ nepodporené, preskočené".into()),
        Kodek::MpegAudio { .. } => return Err("MPEG audio bez rámca – vrstva neznáma, preskočené".into()),
        k => return Err(format!("kodek {} sa do MKV zatiaľ neprebaľuje, preskočené", k.meno())),
    })
}

/// Príprava stopy pred zápisom hlavičky.
#[derive(Debug, Clone, Default)]
struct Priprava {
    sady: SadyParametrov,
    mpeg2: Option<Vec<u8>>,
    asc: Option<[u8; 2]>,
    stranka: Option<u16>,
    video: Option<ParametreVidea>,
    videne: bool,
    /// pakety doteraz (meranie trvania snímky)
    paketov: u32,
}

/// Zapisovaná stopa.
#[derive(Debug, Clone, Copy)]
struct Vystupna {
    prevod: Prevod,
    mkv: usize,
    video: bool,
}

/// Kandidát na zápis: index stopy demultiplexera, prevod rámcov a stopa pred pravidlami.
type Kandidat = (usize, Prevod, StopaNaZapis);

/// Prebaľovač MPEG-TS → Matroska nad výstupom `Write + Seek`.
#[derive(Debug)]
pub struct Prebalovac<W: Write + Seek> {
    zdroj: Arc<ZivyZdroj>,
    ts: Option<Ts<Arc<ZivyZdroj>>>,
    prah: usize,
    sonda: Sonda,
    volby: VolbyPrebalenia,
    vystup: Option<W>,
    zapisovac: Option<ZapisovacMkv<W>>,
    poradie: VecDeque<Paket>,
    najvac_dts: i64,
    cakajuce: Vec<Paket>,
    priprava: Vec<Priprava>,
    /// Index stopy demultiplexera → zapisovaná stopa.
    mapa: Vec<Option<Vystupna>>,
    hlavne_video: Option<usize>,
    zaznam: Vec<ZaznamStopy>,
    t0: Option<i64>,
    zaciatok: Option<i64>,
    kandidat: Option<i64>,
    predbeh: Vec<Paket>,
    hotovo: bool,
    zahodenych: u64,
    /// H471: len sonda stôp – pakety slúžia len na prípravu parametrov, nič sa nezapisuje.
    len_sonda: bool,
    /// súvislá časová os cez neohlásené skoky značiek
    os: OsCasu,
    /// zjednotenie PID, keď sa tabuľka programu zmení uprostred
    prepis: PrepisTs,
}

impl<W: Write + Seek> Prebalovac<W> {
    pub fn novy(vystup: W, volby: VolbyPrebalenia) -> Prebalovac<W> {
        Prebalovac {
            zdroj: ZivyZdroj::novy(volby.okno_bajtov),
            ts: None,
            prah: PRVY_PRAH,
            sonda: Sonda::nova(),
            volby,
            vystup: Some(vystup),
            zapisovac: None,
            poradie: VecDeque::new(),
            najvac_dts: i64::MIN,
            cakajuce: Vec::new(),
            priprava: Vec::new(),
            mapa: Vec::new(),
            hlavne_video: None,
            zaznam: Vec::new(),
            t0: None,
            zaciatok: None,
            kandidat: None,
            predbeh: Vec::new(),
            hotovo: false,
            zahodenych: 0,
            len_sonda: false,
            os: OsCasu::nova(Prahy::za_sekundu(TIKOV_ZA_S)),
            prepis: PrepisTs::default(),
        }
    }

    /// Koniec orezania dosiahnutý – ďalšie bajty sa už nespracujú, sťahovanie môže skončiť.
    pub fn hotovo(&self) -> bool {
        self.hotovo
    }

    /// Stopy prúdu a ich osud (prázdne, kým sa nezapíše hlavička).
    pub fn stopy(&self) -> &[ZaznamStopy] {
        &self.zaznam
    }

    /// Zapísané bajty výstupu.
    pub fn zapisanych(&self) -> u64 {
        self.zapisovac.as_ref().map_or(0, |z| z.zapisanych())
    }

    /// Ďalšie bajty začínajú nespojitosťou (segment HLS s `EXT-X-DISCONTINUITY`, stratené údaje) –
    /// demultiplexer nadviaže časovú os.
    pub fn nespojitost(&mut self) -> Vysledok<()> {
        let z = self.prepis.zvysok();
        self.prijmi_bajty(&z)?;
        self.zdroj.nespojitost();
        Ok(())
    }

    /// Spracuje ďalší kúsok prúdu MPEG-TS.
    pub fn pridaj(&mut self, bajty: &[u8]) -> Vysledok<()> {
        if self.hotovo {
            return Ok(());
        }
        let bajty = self.prepis.pridaj(bajty);
        self.prijmi_bajty(&bajty)
    }

    fn prijmi_bajty(&mut self, bajty: &[u8]) -> Vysledok<()> {
        self.sonda.pridaj(bajty);
        let mut zvysok = bajty;
        loop {
            let n = self.zdroj.pridaj(zvysok);
            zvysok = &zvysok[n..];
            self.spracuj(false)?;
            if zvysok.is_empty() || self.hotovo {
                return Ok(());
            }
            if n == 0 && self.zdroj.volne() == 0 {
                return Err(Chyba::Limit(format!(
                    "prebalenie: okno {} B je plné a demultiplexer z neho nečíta",
                    self.volby.okno_bajtov
                )));
            }
        }
    }

    /// Otvorí demultiplexer, keď je v okne dosť údajov (alebo prúd skončil).
    fn otvor(&mut self, koniec: bool) -> Vysledok<()> {
        let plne = self.zdroj.volne() == 0;
        if self.ts.is_some() || !(koniec || plne || self.zdroj.v_okne() >= self.prah) {
            return Ok(());
        }
        match Ts::otvor_zivy(self.zdroj.clone(), Limity::default()) {
            Ok(ts) => {
                let n = ts.stopy().len();
                self.priprava = vec![Priprava::default(); n];
                self.mapa = vec![None; n];
                self.ts = Some(ts);
                Ok(())
            }
            Err(e) if koniec || plne || self.prah >= self.volby.okno_bajtov => {
                Err(Chyba::PoskodeneData(format!("prebalenie: prúd MPEG-TS sa nedá otvoriť: {e}")))
            }
            Err(_) => {
                self.prah *= 2;
                Ok(())
            }
        }
    }

    fn spracuj(&mut self, koniec: bool) -> Vysledok<()> {
        self.otvor(koniec)?;
        while !self.hotovo {
            let Some(ts) = self.ts.as_mut() else { return Ok(()) };
            let Some(p) = ts.dalsi_paket()? else { break };
            self.prijmi(p)?;
        }
        Ok(())
    }

    fn kodek(&self, stopa: usize) -> Option<&Stopa> {
        self.ts.as_ref()?.stopy().get(stopa)
    }

    /// Paket z demultiplexera → okno zoradenia.
    fn prijmi(&mut self, mut p: Paket) -> Vysledok<()> {
        let Some(s) = self.kodek(p.stopa) else { return Ok(()) };
        if prevod(&s.kodek).is_err() || p.pts.is_none() {
            // pakety nepodporených stôp sa ani nezoraďujú; paket bez času sa nedá umiestniť
            if prevod(&s.kodek).is_ok() {
                self.zahodenych += 1;
            }
            return Ok(());
        }
        // skok značiek (záznam z viacerých kusov) sa preklenie, aby sa zvyšok nestratil pri orezaní
        let riedka = s.druh == DruhStopy::Titulky;
        let posun = self.os.posun(p.stopa, dts(&p), p.trvanie.unwrap_or(0), riedka);
        p.pts = p.pts.map(|t| t + posun);
        p.dts = p.dts.map(|t| t + posun);
        let t = dts(&p);
        self.najvac_dts = self.najvac_dts.max(t);
        let i = self.poradie.iter().rposition(|q| dts(q) <= t).map_or(0, |i| i + 1);
        self.poradie.insert(i, p);
        while self.poradie.front().is_some_and(|q| dts(q) <= self.najvac_dts - OKNO_PORADIA) {
            let Some(q) = self.poradie.pop_front() else { break };
            self.zoradeny(q)?;
            if self.hotovo {
                break;
            }
        }
        Ok(())
    }

    /// Zoradený paket: čakanie na hlavičku alebo orezanie a zápis.
    fn zoradeny(&mut self, p: Paket) -> Vysledok<()> {
        if self.len_sonda {
            self.priprav(&p);
            return Ok(());
        }
        if self.zapisovac.is_some() {
            return self.orez(p);
        }
        self.priprav(&p);
        self.cakajuce.push(p);
        let od = self.cakajuce.first().map(dts).unwrap_or(0);
        let po = self.cakajuce.last().map(dts).unwrap_or(0);
        if self.pripravene() || po - od > NAJDLHSIE_CAKANIE {
            self.zapis_hlavicku()?;
        }
        Ok(())
    }

    /// Zaznamená z paketu, čo treba pre hlavičku (sady parametrov, AudioSpecificConfig …).
    fn priprav(&mut self, p: &Paket) {
        let Some(k) = self.kodek(p.stopa).map(|s| s.kodek.clone()) else { return };
        let Some(pr) = self.priprava.get_mut(p.stopa) else { return };
        pr.videne = true;
        pr.paketov += 1;
        match prevod(&k).map(|x| x.0) {
            Ok(Prevod::H264) => pr.sady.pridaj(false, &p.data),
            Ok(Prevod::Hevc) => pr.sady.pridaj(true, &p.data),
            Ok(Prevod::Mpeg2) if pr.mpeg2.is_none() => pr.mpeg2 = kodeky::mpeg2_sekvencia(&p.data),
            Ok(Prevod::Aac) if pr.asc.is_none() => pr.asc = kodeky::adts(&p.data).map(|x| x.2),
            Ok(Prevod::Dvb) if pr.stranka.is_none() => pr.stranka = kodeky::dvb_stranka(&p.data),
            _ => {}
        }
        if matches!(k, Kodek::H264 | Kodek::Hevc | Kodek::Mpeg2Video) && pr.video.is_none() {
            pr.video = orchidea_media::sps::z_annex_b(&k, &p.data);
        }
    }

    /// Všetky podporené stopy obrazu a zvuku majú parametre.
    fn pripravene(&self) -> bool {
        let Some(ts) = self.ts.as_ref() else { return false };
        // bez snímkovej frekvencie v parametroch treba toľko snímok, aby sa dalo trvanie zmerať
        let zmerane = |s: &Stopa, pr: &Priprava| {
            let znama =
                |v: &Option<ParametreVidea>| v.as_ref().is_some_and(|v| v.snimkova_frekvencia.is_some());
            s.druh != DruhStopy::Video
                || pr.paketov >= SNIMOK_NA_MERANIE
                || znama(&s.video)
                || znama(&pr.video)
        };
        ts.stopy().iter().zip(&self.priprava).all(|(s, pr)| {
            zmerane(s, pr)
                && match prevod(&s.kodek).map(|x| x.0) {
                    Ok(Prevod::H264) => pr.sady.uplne(false),
                    Ok(Prevod::Hevc) => pr.sady.uplne(true),
                    Ok(Prevod::Mpeg2) => pr.mpeg2.is_some(),
                    Ok(Prevod::Aac) => pr.asc.is_some(),
                    Ok(Prevod::Bez) => pr.videne,
                    Ok(Prevod::Dvb) | Err(_) => true,
                }
        })
    }

    /// Popis stopy Matroska z údajov demultiplexera, sondy PSI a prípravy; `Err` = dôvod preskočenia.
    fn popis(&self, s: &Stopa, pr: &Priprava) -> Result<(Prevod, PopisStopy), String> {
        let (pv, druh, kodek) = prevod(&s.kodek)?;
        let mut d = PopisStopy::novy(druh, &kodek);
        d.jazyk = s.jazyk.clone();
        let sonda = self.sonda.tok(s.cislo as u16);
        match pv {
            Prevod::H264 | Prevod::Hevc => {
                let k = if pv == Prevod::H264 {
                    kodeky::avc_konfiguracia(&pr.sady)
                } else {
                    kodeky::hevc_konfiguracia(&pr.sady)
                };
                d.privatne = k.ok_or("v prúde chýbajú sady parametrov (SPS/PPS) – preskočené")?;
            }
            Prevod::Mpeg2 => {
                d.privatne =
                    pr.mpeg2.clone().ok_or("v prúde chýba hlavička sekvencie MPEG-2 – preskočené")?;
            }
            Prevod::Aac => {
                d.privatne = pr.asc.ok_or("v prúde nebol rámec ADTS – preskočené")?.to_vec();
            }
            Prevod::Bez if !pr.videne => return Err("v prúde neprišli údaje stopy – preskočené".into()),
            Prevod::Bez => {}
            Prevod::Dvb => {
                let t = sonda.and_then(|t| t.titulky.as_ref());
                let stranka = pr.stranka.unwrap_or(1);
                d.privatne = match t {
                    Some(t) => kodeky::dvb_konfiguracia(t.kompozicia, t.doplnkova, t.typ),
                    None => kodeky::dvb_konfiguracia(stranka, stranka, 0x10),
                };
                if let Some(t) = t {
                    d.pre_nepocujucich = (0x20..=0x24).contains(&t.typ);
                    if d.jazyk.is_none() {
                        d.jazyk = Some(t.jazyk.clone());
                    }
                }
            }
        }
        match druh {
            DruhMkv::Video => {
                if let Some(v) = s.video.as_ref().or(pr.video.as_ref()) {
                    d.sirka = Some(v.sirka);
                    d.vyska = Some(v.vyska);
                    d.zobrazena_sirka = v.zobrazena_sirka;
                    d.zobrazena_vyska = v.zobrazena_vyska;
                    d.prekladane = v.prekladane;
                    d.predvolene_trvanie_ns = v
                        .snimkova_frekvencia
                        .filter(|f| f.citatel() > 0)
                        .map(|f| (1_000_000_000u128 * f.menovatel() as u128 / f.citatel() as u128) as u64);
                }
            }
            DruhMkv::Zvuk => {
                if let Some(z) = s.zvuk.as_ref() {
                    d.frekvencia = Some(z.frekvencia as f64);
                    d.kanalov = Some(z.kanalov);
                }
                // audio_type deskriptora 0x0A (ISO/IEC 13818-1 §2.6.19): 2 pre nepočujúcich, 3 opis pre nevidiacich
                let typ = sonda.and_then(|t| t.typ_zvuku).unwrap_or(0);
                d.pre_nevidiacich = typ == 3;
                d.pre_nepocujucich = typ == 2;
            }
            DruhMkv::Titulky => {}
        }
        Ok((pv, d))
    }

    /// Stopy demultiplexera ako kandidáti na zápis (index stopy, prevod, stopa) a dôvody preskočenia.
    fn kandidati(&self) -> (Vec<Kandidat>, Vec<Option<String>>) {
        let Some(ts) = self.ts.as_ref() else { return (Vec::new(), Vec::new()) };
        let mut kandidati = Vec::new();
        let mut dovody = Vec::new();
        for (i, s) in ts.stopy().iter().enumerate() {
            let pr = self.priprava.get(i).cloned().unwrap_or_default();
            match self.popis(s, &pr) {
                Ok((pv, d)) => {
                    let kodek = pravidla::kodek_z_codec_id(&d.kodek);
                    let mut z = StopaNaZapis::nova(s.cislo, i, d, &kodek);
                    z.textove = false;
                    z.basy = s
                        .zvuk
                        .as_ref()
                        .filter(|z| z.rozlozenie.0 != 0)
                        .map(|z| z.rozlozenie.0 & orchidea_media::zvuk::RozlozenieKanalov::BASY != 0);
                    kandidati.push((i, pv, z));
                    dovody.push(None);
                }
                Err(dovod) => dovody.push(Some(dovod)),
            }
        }
        (kandidati, dovody)
    }

    /// Zapíše hlavičku Matrosky a pustí čakajúce pakety do orezania.
    fn zapis_hlavicku(&mut self) -> Vysledok<()> {
        let Some(ts) = self.ts.as_ref() else {
            return Err(Chyba::Chybajuce("prebalenie: prúd MPEG-TS neobsahuje tabuľky PAT a PMT".into()));
        };
        let stopy = ts.stopy().to_vec();
        self.t0 = self.cakajuce.iter().filter_map(|p| p.pts).min();
        let (mut kandidati, dovody) = self.kandidati();
        for (i, _, z) in &mut kandidati {
            let casy: Vec<i64> = self.cakajuce.iter().filter(|p| p.stopa == *i).map(dts).collect();
            let ns = |t: &i64| (*t as i128 * 1_000_000_000 / TIKOV_ZA_S as i128) as i64;
            dopln_trvanie(&mut z.popis, zmeraj_trvanie(&casy.iter().map(ns).collect::<Vec<_>>()));
        }
        let mut prevody = vec![None; stopy.len()];
        let mut na_zapis = Vec::new();
        for (i, pv, z) in kandidati {
            prevody[i] = Some(pv);
            na_zapis.push(z);
        }
        let (na_zapis, vynechane) = vyber_a_uprav(na_zapis, &self.volby, None);
        self.zaznam.clear();
        for (i, s) in stopy.iter().enumerate() {
            let dovod = dovody.get(i).cloned().flatten().or_else(|| {
                vynechane.iter().find(|v| v.0 == s.cislo && prevody[i].is_some()).map(|v| v.1.clone())
            });
            self.zaznam.push(ZaznamStopy {
                pid: s.cislo as u16,
                druh: s.druh,
                kodek: s.kodek.meno(),
                jazyk: s.jazyk.clone(),
                stav: match dovod {
                    Some(d) => StavStopy::Preskocena(d),
                    None => StavStopy::Zapisana { cislo: 0 },
                },
            });
        }
        if na_zapis.is_empty() {
            return Err(Chyba::Chybajuce(
                "prebalenie: v prúde nie je žiadna vybraná stopa, ktorú vie MKV zapísať".into(),
            ));
        }
        for (cislo, z) in na_zapis.iter().enumerate() {
            let (Some(pv), Some(zaznam)) = (prevody[z.poradie], self.zaznam.get_mut(z.poradie)) else {
                continue;
            };
            self.mapa[z.poradie] =
                Some(Vystupna { prevod: pv, mkv: cislo, video: z.popis.druh == DruhMkv::Video });
            zaznam.stav = StavStopy::Zapisana { cislo: cislo as u64 + 1 };
        }
        self.hlavne_video = na_zapis.iter().find(|z| z.popis.druh == DruhMkv::Video).map(|z| z.poradie);
        let popisy: Vec<PopisStopy> = na_zapis.into_iter().map(|z| z.popis).collect();
        let volby = VolbyMkv {
            nazov: self.volby.nazov.clone(),
            datum_unix_s: self.volby.datum_unix_s,
            zrno_uid: self.volby.zrno_uid.unwrap_or_else(zrno_z_hodin),
            znacky: self.volby.znacky.clone(),
            ..VolbyMkv::default()
        };
        let vystup =
            self.vystup.take().ok_or_else(|| Chyba::Chybajuce("prebalenie: výstup už je použitý".into()))?;
        self.zapisovac = Some(ZapisovacMkv::novy(vystup, volby, popisy)?);
        for p in std::mem::take(&mut self.cakajuce) {
            if self.hotovo {
                break;
            }
            self.orez(p)?;
        }
        Ok(())
    }

    /// Orezanie začiatku a konca; začiatok sa určí kľúčovou snímkou hlavného videa.
    fn orez(&mut self, p: Paket) -> Vysledok<()> {
        let Some(v) = self.mapa.get(p.stopa).copied().flatten() else { return Ok(()) };
        let pts = p.pts.unwrap_or(0);
        let t0 = self.t0.unwrap_or(pts);
        if let Some(k) = self.volby.koniec_s.map(|s| t0 + (s * TIKOV_ZA_S as f64) as i64) {
            if dts(&p) >= k {
                self.hotovo = true;
            }
            if pts >= k {
                self.zahodenych += 1;
                return Ok(());
            }
        }
        if self.zaciatok.is_some() {
            return self.zapis(p);
        }
        let ciel = t0 + self.volby.zaciatok_s.map_or(0, |s| (s.max(0.0) * TIKOV_ZA_S as f64) as i64);
        match self.hlavne_video {
            Some(hv) if p.stopa == hv => {
                if p.klucovy && pts <= ciel {
                    // novší kandidát na začiatok: staršie video aj zvuk pred ním sa zahodia
                    self.kandidat = Some(pts);
                    let pred = self.predbeh.len();
                    self.predbeh.retain(|q| q.pts.unwrap_or(0) >= pts && !je_video(&self.mapa, q));
                    self.zahodenych += (pred - self.predbeh.len()) as u64;
                    self.predbeh.push(p);
                    return Ok(());
                }
                if pts > ciel {
                    if self.kandidat.is_none() {
                        // prúd bez rozpoznanej kľúčovej snímky: radšej chvíľu poškodený obraz než žiadny
                        if !p.klucovy && pts <= ciel + CAKANIE_NA_KLUC {
                            self.zahodenych += 1;
                            return Ok(());
                        }
                        self.kandidat = Some(pts);
                    }
                    self.zaciatok = self.kandidat;
                    for q in std::mem::take(&mut self.predbeh) {
                        self.zapis(q)?;
                    }
                    return self.zapis(p);
                }
                if self.kandidat.is_some() {
                    self.predbeh.push(p);
                } else {
                    self.zahodenych += 1;
                }
                Ok(())
            }
            Some(_) => {
                if self.kandidat.is_some() || !v.video {
                    self.predbeh.push(p);
                } else {
                    self.zahodenych += 1;
                }
                Ok(())
            }
            None => {
                if pts + p.trvanie.unwrap_or(0) <= ciel {
                    self.zahodenych += 1;
                    return Ok(());
                }
                self.zaciatok = Some(pts);
                self.zapis(p)
            }
        }
    }

    /// Prevedie rámec a zapíše blok.
    fn zapis(&mut self, p: Paket) -> Vysledok<()> {
        let (Some(z), Some(v)) = (self.zaciatok, self.mapa.get(p.stopa).copied().flatten()) else {
            return Ok(());
        };
        let pts = p.pts.unwrap_or(i64::MIN);
        if pts < z {
            self.zahodenych += 1;
            return Ok(());
        }
        let ms = |tiky: i64| (tiky + 45) / 90;
        let cas_ms = ms(pts - z);
        let mut trvanie_ms = p.trvanie.map(ms);
        let data = match v.prevod {
            Prevod::H264 => kodeky::na_dlzky(false, &p.data),
            Prevod::Hevc => kodeky::na_dlzky(true, &p.data),
            Prevod::Aac => match kodeky::adts(&p.data) {
                Some((h, n, _)) => p.data[h..n.min(p.data.len())].to_vec(),
                None => Vec::new(),
            },
            Prevod::Mpeg2 | Prevod::Bez => p.data,
            Prevod::Dvb => match kodeky::dvb_segmenty(&p.data) {
                Some((s, cas)) => {
                    trvanie_ms = cas.map(|c| c as i64 * 1000);
                    s
                }
                None => Vec::new(),
            },
        };
        if data.is_empty() {
            self.zahodenych += 1;
            return Ok(());
        }
        let klucovy = p.klucovy || !v.video;
        let Some(zap) = self.zapisovac.as_mut() else { return Ok(()) };
        zap.zapis_blok(v.mkv, cas_ms, trvanie_ms, klucovy, &data)
    }

    /// Prúd skončil: dočíta zvyšok, zapíše čakajúce pakety, Cues a dĺžky; vráti výstup a súhrn.
    pub fn dokonci(mut self) -> Vysledok<(W, Suhrn)> {
        if !self.hotovo {
            let z = self.prepis.zvysok();
            self.prijmi_bajty(&z)?;
            self.zdroj.ukonci();
            self.spracuj(true)?;
        }
        while !self.hotovo {
            let Some(p) = self.poradie.pop_front() else { break };
            self.zoradeny(p)?;
        }
        if self.zapisovac.is_none() {
            self.zapis_hlavicku()?;
        }
        if self.zaciatok.is_none() && self.kandidat.is_some() {
            self.zaciatok = self.kandidat;
            for q in std::mem::take(&mut self.predbeh) {
                self.zapis(q)?;
            }
        }
        let mut zap =
            self.zapisovac.take().ok_or_else(|| Chyba::Chybajuce("prebalenie: nič sa nezapísalo".into()))?;
        let kap = nastav_kapitoly(&mut zap, &self.volby.kapitoly, Vec::new());
        let vynechane: Vec<u16> = self
            .zaznam
            .iter()
            .filter(|z| matches!(z.stav, StavStopy::Preskocena(_)))
            .map(|z| z.pid)
            .collect();
        let suhrn = Suhrn {
            stopy: self.zaznam.clone(),
            blokov: zap.blokov(),
            trvanie_ms: zap.trvanie_ms(),
            zaciatok_pts: self.zaciatok,
            zahodenych: self.zahodenych,
            kapitol: kap,
            prijatych_b: self.prepis.uzitocnych(&vynechane),
            zapisanych_b: zap.bajtov_blokov(),
        };
        Ok((zap.dokonci()?, suhrn))
    }
}

fn dts(p: &Paket) -> i64 {
    p.dts.or(p.pts).unwrap_or(0)
}

fn je_video(mapa: &[Option<Vystupna>], p: &Paket) -> bool {
    mapa.get(p.stopa).copied().flatten().is_some_and(|v| v.video)
}

/// Výber stôp a pravidlá (spoločné pre MPEG-TS, MKV a MP4): odznačené stopy a pri `len_zvuk` obraz a titulky
/// sa vynechajú (vráti ich ako (id, dôvod)), ostatné sa zoradia, dostanú príznaky a mená.
pub(crate) fn vyber_a_uprav(
    stopy: Vec<StopaNaZapis>,
    volby: &VolbyPrebalenia,
    trvanie_ms: Option<i64>,
) -> (Vec<StopaNaZapis>, Vec<(u64, String)>) {
    let mut vynechane = Vec::new();
    let mut ostavaju = Vec::new();
    for s in stopy {
        if !volby.vyber.berie(s.id) {
            vynechane.push((s.id, "odznačená v návrhu k stiahnutiu".to_string()));
        } else if volby.len_zvuk && s.popis.druh != DruhMkv::Zvuk {
            vynechane.push((s.id, "len zvuk (MKA) – obraz a titulky sa vynechajú".to_string()));
        } else if s.popis.druh == DruhMkv::Titulky && s.titulkov == Some(0) {
            // H479: prázdna titulková stopa sa odstráni (UNIVERSUM časť 4) – keď je počet známy vopred (MP4, HLS)
            vynechane.push((s.id, "prázdna titulková stopa – odstránená".to_string()));
        } else {
            ostavaju.push(s);
        }
    }
    pravidla::uprav(
        &mut ostavaju,
        &volby.preferovane_jazyky,
        volby.predvolene_titulky,
        volby.ponechat_mena,
        trvanie_ms,
    );
    (ostavaju, vynechane)
}

/// Kapitoly záznamu do zapisovača pred dokončením (zdrojové, automatické alebo značky); vráti ich počet.
pub(crate) fn nastav_kapitoly<W: Write + Seek>(
    zap: &mut ZapisovacMkv<W>,
    volby: &VolbyKapitol,
    zdrojove: Vec<kapitoly::Kapitola>,
) -> usize {
    let trvanie = zap.trvanie_ms();
    let k = kapitoly::pre_zaznam(volby, zdrojove, trvanie, &zap.klucove_casy_ms());
    let n = kapitoly::uprav(k.clone(), trvanie).len();
    zap.nastav_kapitoly(k, &volby.jazyk);
    n
}

/// H471: sonda MPEG-TS – z prvých bajtov prúdu (VOD, archív) zistí stopy s parametrami ako pri prebalení
/// (pravidlá ešte nepoužité) a stopy, ktoré sa zapísať nedajú (s dôvodom v `stav`).
pub(crate) fn sonda_ts(
    zaciatok: &[u8],
    volby: &VolbyPrebalenia,
) -> Vysledok<(Vec<StopaNaZapis>, Vec<ZaznamStopy>)> {
    let mut v = volby.clone();
    v.okno_bajtov = v.okno_bajtov.max(zaciatok.len() + (1 << 20));
    let mut p = Prebalovac::novy(std::io::Cursor::new(Vec::new()), v);
    p.len_sonda = true;
    p.pridaj(zaciatok)?;
    p.zdroj.ukonci();
    p.spracuj(true)?;
    while let Some(q) = p.poradie.pop_front() {
        p.priprav(&q);
    }
    if p.ts.is_none() {
        return Err(Chyba::Chybajuce("sonda: v údajoch nie sú tabuľky PAT a PMT".into()));
    }
    let (kandidati, dovody) = p.kandidati();
    let stopy = p.ts.as_ref().map(|t| t.stopy().to_vec()).unwrap_or_default();
    let nezapisatelne = stopy
        .iter()
        .zip(dovody)
        .filter_map(|(s, d)| {
            Some(ZaznamStopy {
                pid: s.cislo as u16,
                druh: s.druh,
                kodek: s.kodek.meno(),
                jazyk: s.jazyk.clone(),
                stav: StavStopy::Preskocena(d?),
            })
        })
        .collect();
    Ok((kandidati.into_iter().map(|k| k.2).collect(), nezapisatelne))
}

/// Prebalí celý prúd MPEG-TS v pamäti (po kúskoch 64 KiB ako pri sťahovaní).
pub fn prebal<W: Write + Seek>(ts: &[u8], vystup: W, volby: VolbyPrebalenia) -> Vysledok<(W, Suhrn)> {
    let mut p = Prebalovac::novy(vystup, volby);
    for kus in ts.chunks(64 << 10) {
        p.pridaj(kus)?;
        if p.hotovo() {
            break;
        }
    }
    p.dokonci()
}
