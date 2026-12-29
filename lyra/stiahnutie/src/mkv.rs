//! **Zapisovač Matroska** (RFC 9559) nad `Write + Seek`.
//!
//! Rozloženie súboru:
//! ```text
//! EBML hlavička (DocType matroska, DocTypeVersion 4, DocTypeReadVersion 2)
//! Segment (dĺžka najprv neznáma – 8 bajtov, na konci sa prepíše)
//!   SeekHead + Void   vyhradené miesto (MIESTO_SEEK_HEAD), na konci prepísané aj s polohou Cues
//!   Info              TimestampScale 1 000 000 (1 ms), Duration (8 bajtov, na konci prepísané), MuxingApp …
//!   Tracks            TrackEntry pre každú stopu
//!   Cluster …         dĺžka najprv neznáma, pri uzavretí klastra prepísaná; SimpleBlock / BlockGroup
//!   Chapters          kapitoly (H471) – až za klastrami, lebo koniec poslednej je koniec záznamu
//!   Cues              body posunu na kľúčových snímkach videa (bez videa na začiatkoch klastrov)
//! ```
//! **Živý zápis:** kým sťahovanie beží, Segment aj otvorený Cluster majú neznámu dĺžku (RFC 8794 §6.2) –
//! súbor prerušený v ľubovoľnej chvíli ostane čitateľný až po posledný celý blok. Uzavretý klaster dostane
//! skutočnú dĺžku hneď (jeden krátky skok späť), segment, SeekHead a Duration na konci ([`ZapisovacMkv::dokonci`]).
//!
//! Klaster začína na každej kľúčovej snímke prvej stopy videa, inak najneskôr po `dlzka_klastra_ms`, a vždy,
//! keď by sa relatívny čas bloku (16 bitov so znamienkom, RFC 9559 §10.1) nezmestil.

use crate::ebml;
use crate::id::*;
use crate::jazyky;
use crate::kapitoly::{self, Kapitola};
use orchidea_jadro::{Chyba, Vysledok};
use std::io::{Seek, SeekFrom, Write};

/// Veľkosť vyhradeného miesta pre SeekHead (štyri odkazy s 8-bajtovou polohou = 89 B) a výplň Void.
// H479: miesto aj pre piaty odkaz (Tags)
const MIESTO_SEEK_HEAD: usize = 128;

/// Druh stopy Matroska.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhMkv {
    Video,
    Zvuk,
    Titulky,
}

impl DruhMkv {
    fn typ(self) -> u64 {
        match self {
            DruhMkv::Video => TYP_VIDEO,
            DruhMkv::Zvuk => TYP_ZVUK,
            DruhMkv::Titulky => TYP_TITULKY,
        }
    }
}

/// Popis stopy pre `Tracks`.
#[derive(Debug, Clone, PartialEq)]
pub struct PopisStopy {
    pub druh: DruhMkv,
    /// `CodecID` (napr. `V_MPEG4/ISO/AVC`).
    pub kodek: String,
    /// `CodecPrivate` (prázdne = nezapíše sa).
    pub privatne: Vec<u8>,
    /// Kód jazyka ISO 639 v ľubovoľnom tvare (prevedie sa na `Language` a `LanguageBCP47`).
    pub jazyk: Option<String>,
    pub meno: Option<String>,
    pub predvolena: bool,
    pub vynutena: bool,
    pub pre_nepocujucich: bool,
    pub pre_nevidiacich: bool,
    /// H471: komentár (`FlagCommentary`, RFC 9559 §5.1.4.1.12) – nikdy predvolená stopa.
    pub komentar: bool,
    /// H471: stopa v pôvodnom jazyku diela (`FlagOriginal`) `Some(true)`, dabing `Some(false)`; `None` = nezapíše sa.
    pub povodna: Option<bool>,
    pub sirka: Option<u32>,
    pub vyska: Option<u32>,
    pub zobrazena_sirka: Option<u32>,
    pub zobrazena_vyska: Option<u32>,
    /// Prekladané video (`FlagInterlaced` 1), progresívne (2); `None` = nezapíše sa.
    pub prekladane: Option<bool>,
    pub frekvencia: Option<f64>,
    pub kanalov: Option<u8>,
    /// `DefaultDuration` v ns (video: trvanie snímky).
    pub predvolene_trvanie_ns: Option<u64>,
    /// H471: `CodecDelay` a `SeekPreRoll` v ns (Opus – RFC 9559 §5.1.4.1.27 a §5.1.4.1.28).
    pub oneskorenie_kodeku_ns: Option<u64>,
    pub predbeh_posunu_ns: Option<u64>,
    /// H471: ďalšie prvky EBML zo zdrojového MKV, ktoré sa prenesú bez zmeny – do `TrackEntry`
    /// (`BlockAdditionMapping` …), do `Video` (`Colour` s údajmi HDR, `StereoMode` …) a do `Audio`
    /// (`OutputSamplingFrequency` pre HE-AAC, `BitDepth` …).
    pub navyse_stopa: Vec<u8>,
    pub navyse_video: Vec<u8>,
    pub navyse_zvuk: Vec<u8>,
}

impl PopisStopy {
    pub fn novy(druh: DruhMkv, kodek: &str) -> PopisStopy {
        PopisStopy {
            druh,
            kodek: kodek.into(),
            privatne: Vec::new(),
            jazyk: None,
            meno: None,
            predvolena: false,
            vynutena: false,
            pre_nepocujucich: false,
            pre_nevidiacich: false,
            komentar: false,
            povodna: None,
            sirka: None,
            vyska: None,
            zobrazena_sirka: None,
            zobrazena_vyska: None,
            prekladane: None,
            frekvencia: None,
            kanalov: None,
            predvolene_trvanie_ns: None,
            oneskorenie_kodeku_ns: None,
            predbeh_posunu_ns: None,
            navyse_stopa: Vec::new(),
            navyse_video: Vec::new(),
            navyse_zvuk: Vec::new(),
        }
    }
}

/// Voľby zapisovača.
#[derive(Debug, Clone)]
pub struct VolbyMkv {
    /// `Title`.
    pub nazov: Option<String>,
    /// `DateUTC` – čas začiatku záznamu v unixových sekundách.
    pub datum_unix_s: Option<i64>,
    /// Zrno pre `TrackUID` a `SegmentUUID` (rovnaké zrno = rovnaký súbor; skúšky).
    pub zrno_uid: u64,
    /// Najdlhší klaster bez kľúčovej snímky videa (ms).
    pub dlzka_klastra_ms: i64,
    /// H479: vlastné značky titulu (`Tags`) – zo zdroja sa žiadne nepreberajú.
    pub znacky: Option<crate::znacky::ZnackyTitulu>,
    /// Hotový prvok `Tags` z vlastného súboru (strih); použije sa, keď `znacky` nie sú.
    pub znacky_ebml: Vec<u8>,
}

impl Default for VolbyMkv {
    fn default() -> Self {
        VolbyMkv {
            nazov: None,
            datum_unix_s: None,
            zrno_uid: zrno_z_hodin(),
            dlzka_klastra_ms: 5000,
            znacky: None,
            znacky_ebml: Vec::new(),
        }
    }
}

/// Zrno z hodín systému (nanosekundy) – len na jedinečnosť UID, nie na bezpečnosť.
pub fn zrno_z_hodin() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x4F52_4348_4944_4541)
}

/// SplitMix64 – rozptýlenie zrna na nenulové UID.
fn rozptyl(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)).max(1)
}

/// Bod posunu (`CuePoint`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodCue {
    pub cas_ms: u64,
    /// Číslo stopy (`TrackNumber`).
    pub stopa: u64,
    /// Poloha klastra od začiatku údajov segmentu.
    pub klaster: u64,
    /// Poloha bloku od začiatku údajov klastra.
    pub relativna: u64,
}

#[derive(Debug, Clone, Copy)]
struct Klaster {
    /// Poloha ID klastra v súbore.
    zaciatok: u64,
    udaje_od: u64,
    cas_ms: i64,
    blokov: usize,
}

fn io(e: std::io::Error) -> Chyba {
    Chyba::VstupVystup(format!("zápis MKV: {e}"))
}

/// Zapisovač Matroska.
#[derive(Debug)]
pub struct ZapisovacMkv<W: Write + Seek> {
    w: W,
    /// Poloha zápisu (počíta sa sama – bez dopytu na `Seek` pri každom bloku).
    poloha: u64,
    zaciatok_suboru: u64,
    segment_dlzka_na: u64,
    segment_od: u64,
    seek_head_na: u64,
    info_na: u64,
    tracks_na: u64,
    trvanie_na: u64,
    stopy: Vec<PopisStopy>,
    /// Index prvej stopy videa (klastre začínajú na jej kľúčových snímkach).
    prve_video: Option<usize>,
    klaster: Option<Klaster>,
    cues: Vec<BodCue>,
    koniec_ms: i64,
    blokov: u64,
    bajtov_blokov: u64,
    volby: VolbyMkv,
    /// H471: kapitoly a jazyk ich mien (BCP 47) – zapíšu sa pri dokončení.
    kapitoly: Vec<Kapitola>,
    jazyk_kapitol: String,
}

impl<W: Write + Seek> ZapisovacMkv<W> {
    /// Zapíše hlavičku EBML, začiatok segmentu, vyhradený SeekHead, Info a Tracks.
    pub fn novy(mut w: W, volby: VolbyMkv, stopy: Vec<PopisStopy>) -> Vysledok<ZapisovacMkv<W>> {
        if stopy.is_empty() || stopy.len() > 126 {
            return Err(Chyba::MimoRozsahu(format!("MKV: počet stôp {} (dovolené 1 až 126)", stopy.len())));
        }
        let zaciatok_suboru = w.stream_position().map_err(io)?;
        let mut b = Vec::new();
        ebml::hlavny(&mut b, EBML, |h| {
            ebml::uint(h, EBML_VERZIA, 1);
            ebml::uint(h, EBML_VERZIA_CITANIA, 1);
            ebml::uint(h, EBML_NAJDLHSIE_ID, 4);
            ebml::uint(h, EBML_NAJDLHSIA_DLZKA, 8);
            ebml::retazec(h, DOC_TYPE, "matroska");
            ebml::uint(h, DOC_TYPE_VERZIA, 4);
            ebml::uint(h, DOC_TYPE_VERZIA_CITANIA, 2);
        });
        b.extend_from_slice(&ebml::id_bajty(SEGMENT));
        let segment_dlzka_na = zaciatok_suboru + b.len() as u64;
        b.extend_from_slice(&ebml::NEZNAMA_DLZKA);
        let segment_od = zaciatok_suboru + b.len() as u64;
        let seek_head_na = segment_od;
        let info_na = seek_head_na + MIESTO_SEEK_HEAD as u64;
        b.extend_from_slice(&seek_head(&[(INFO, info_na - segment_od)]));
        // Info: Duration ako prvé dieťa – poloha jeho 8 bajtov je pevná
        let mut info = Vec::new();
        ebml::float(&mut info, DURATION, 0.0);
        ebml::uint(&mut info, TIMESTAMP_SCALE, 1_000_000);
        ebml::utf8(&mut info, MUXING_APP, "ORCHIDEA");
        ebml::utf8(&mut info, WRITING_APP, "ORCHIDEA – LÝRA sťahovanie");
        if let Some(n) = volby.nazov.as_deref().filter(|n| !n.is_empty()) {
            ebml::utf8(&mut info, TITLE, n);
        }
        if let Some(d) = volby.datum_unix_s {
            ebml::datum_unix(&mut info, DATE_UTC, d);
        }
        let mut uuid = Vec::with_capacity(16);
        uuid.extend_from_slice(&rozptyl(volby.zrno_uid ^ 0x5345_474D).to_be_bytes());
        uuid.extend_from_slice(&rozptyl(volby.zrno_uid ^ 0x5555_4944).to_be_bytes());
        ebml::binarne(&mut info, SEGMENT_UUID, &uuid);
        let hlavicka_info = ebml::id_bajty(INFO).len() + ebml::vint(info.len() as u64).len();
        let trvanie_na = info_na + hlavicka_info as u64 + 3;
        let mut tracks_obsah = Vec::new();
        for (i, s) in stopy.iter().enumerate() {
            zapis_stopu(&mut tracks_obsah, i as u64 + 1, rozptyl(volby.zrno_uid ^ (i as u64 + 1) << 8), s);
        }
        ebml::prvok(&mut b, INFO, &info);
        let tracks_na = zaciatok_suboru + b.len() as u64;
        ebml::prvok(&mut b, TRACKS, &tracks_obsah);
        w.write_all(&b).map_err(io)?;
        let prve_video = stopy.iter().position(|s| s.druh == DruhMkv::Video);
        let mut z = ZapisovacMkv {
            w,
            poloha: zaciatok_suboru + b.len() as u64,
            zaciatok_suboru,
            segment_dlzka_na,
            segment_od,
            seek_head_na,
            info_na,
            tracks_na,
            trvanie_na,
            stopy,
            prve_video,
            klaster: None,
            cues: Vec::new(),
            koniec_ms: 0,
            blokov: 0,
            bajtov_blokov: 0,
            volby,
            kapitoly: Vec::new(),
            jazyk_kapitol: "und".into(),
        };
        // SeekHead hneď s odkazom aj na Tracks (Chapters a Cues pribudnú na konci)
        z.prepis_seek_head(None, None)?;
        Ok(z)
    }

    /// Stopy, ako sú zapísané (index = číslo stopy − 1).
    pub fn stopy(&self) -> &[PopisStopy] {
        &self.stopy
    }

    /// Údaje zapísaných blokov (bez hlavičiek).
    pub fn bajtov_blokov(&self) -> u64 {
        self.bajtov_blokov
    }

    /// Doteraz zapísané bajty od začiatku súboru.
    pub fn zapisanych(&self) -> u64 {
        self.poloha - self.zaciatok_suboru
    }

    /// Koniec posledného bloku (ms) – budúca `Duration`.
    pub fn trvanie_ms(&self) -> i64 {
        self.koniec_ms
    }

    pub fn blokov(&self) -> u64 {
        self.blokov
    }

    /// H471: časy kľúčových snímok prvej stopy videa (ms, vzostupne) – body posunu; súbor bez videa: začiatky
    /// klastrov. Na zarovnanie automatických kapitol.
    pub fn klucove_casy_ms(&self) -> Vec<i64> {
        let mut v: Vec<i64> = self.cues.iter().map(|c| c.cas_ms as i64).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// H471: kapitoly, ktoré sa zapíšu pri [`ZapisovacMkv::dokonci`] (prázdne = žiadne); `jazyk` = jazyk ich mien
    /// v ľubovoľnom tvare ISO 639 („sk“, „slo“). Upravia sa podľa [`kapitoly::uprav`].
    pub fn nastav_kapitoly(&mut self, kapitoly: Vec<Kapitola>, jazyk: &str) {
        self.kapitoly = kapitoly;
        self.jazyk_kapitol = jazyk.into();
    }

    fn pis(&mut self, d: &[u8]) -> Vysledok<()> {
        self.w.write_all(d).map_err(io)?;
        self.poloha += d.len() as u64;
        Ok(())
    }

    /// Zapíše blok stopy `stopa` (index od 0) s časom zobrazenia `cas_ms` od začiatku záznamu. Titulky so
    /// známym trvaním idú do `BlockGroup` s `BlockDuration` (RFC 9559 §10.3, kódy titulkov), ostatné do
    /// `SimpleBlock`.
    pub fn zapis_blok(
        &mut self,
        stopa: usize,
        cas_ms: i64,
        trvanie_ms: Option<i64>,
        klucovy: bool,
        data: &[u8],
    ) -> Vysledok<()> {
        let Some(popis) = self.stopy.get(stopa) else {
            return Err(Chyba::MimoRozsahu(format!("MKV: stopa {stopa} neexistuje")));
        };
        if cas_ms < 0 {
            return Err(Chyba::MimoRozsahu(format!("MKV: záporný čas bloku {cas_ms} ms")));
        }
        let druh = popis.druh;
        let predvolene_ms = popis.predvolene_trvanie_ns.map(|ns| (ns / 1_000_000) as i64);
        let kluc_videa = druh == DruhMkv::Video && klucovy;
        let novy = match self.klaster {
            None => true,
            Some(k) => {
                let rel = cas_ms - k.cas_ms;
                !(-32_768..=32_767).contains(&rel)
                    || (k.blokov > 0 && kluc_videa && Some(stopa) == self.prve_video)
                    || (k.blokov > 0 && rel >= self.volby.dlzka_klastra_ms)
            }
        };
        if novy {
            self.otvor_klaster(cas_ms)?;
        }
        let Some(k) = self.klaster else {
            return Err(Chyba::Chybajuce("MKV: klaster nie je otvorený".into()));
        };
        let relativna = self.poloha - k.udaje_od;
        let mut hlavicka_bloku = ebml::vint(stopa as u64 + 1);
        hlavicka_bloku.extend_from_slice(&((cas_ms - k.cas_ms) as i16).to_be_bytes());
        match (druh, trvanie_ms) {
            (DruhMkv::Titulky, Some(t)) => {
                hlavicka_bloku.push(0);
                let mut trvanie = Vec::new();
                ebml::uint(&mut trvanie, BLOCK_DURATION, t.max(0) as u64);
                let dlzka_bloku = (hlavicka_bloku.len() + data.len()) as u64;
                let mut h = ebml::id_bajty(BLOCK);
                h.extend_from_slice(&ebml::vint(dlzka_bloku));
                let skupina = h.len() as u64 + dlzka_bloku + trvanie.len() as u64;
                let mut z = ebml::id_bajty(BLOCK_GROUP);
                z.extend_from_slice(&ebml::vint(skupina));
                z.extend_from_slice(&h);
                z.extend_from_slice(&hlavicka_bloku);
                self.pis(&z)?;
                self.pis(data)?;
                self.pis(&trvanie)?;
            }
            _ => {
                hlavicka_bloku.push(if klucovy { 0x80 } else { 0 });
                let dlzka = (hlavicka_bloku.len() + data.len()) as u64;
                let mut z = ebml::id_bajty(SIMPLE_BLOCK);
                z.extend_from_slice(&ebml::vint(dlzka));
                z.extend_from_slice(&hlavicka_bloku);
                self.pis(&z)?;
                self.pis(data)?;
            }
        }
        // body posunu: kľúčové snímky videa; súbor bez videa – prvý blok prvej stopy v klastri
        let bez_videa_zaciatok = self.prve_video.is_none() && k.blokov == 0;
        if kluc_videa || bez_videa_zaciatok {
            self.cues.push(BodCue {
                cas_ms: cas_ms as u64,
                stopa: stopa as u64 + 1,
                klaster: k.zaciatok - self.segment_od,
                relativna,
            });
        }
        if let Some(k) = self.klaster.as_mut() {
            k.blokov += 1;
        }
        self.blokov += 1;
        self.bajtov_blokov += data.len() as u64;
        // trvanie titulkov (page_time_out DVB) je najdlhší čas zobrazenia, nie koniec záznamu – do Duration
        // sa počíta len ich začiatok
        let koniec = match druh {
            DruhMkv::Titulky => cas_ms,
            _ => cas_ms + trvanie_ms.or(predvolene_ms).unwrap_or(0),
        };
        self.koniec_ms = self.koniec_ms.max(koniec);
        Ok(())
    }

    fn otvor_klaster(&mut self, cas_ms: i64) -> Vysledok<()> {
        self.zatvor_klaster()?;
        let zaciatok = self.poloha;
        let mut b = ebml::id_bajty(CLUSTER);
        b.extend_from_slice(&ebml::NEZNAMA_DLZKA);
        let udaje_od = zaciatok + b.len() as u64;
        ebml::uint(&mut b, TIMESTAMP, cas_ms as u64);
        self.pis(&b)?;
        self.klaster = Some(Klaster { zaciatok, udaje_od, cas_ms, blokov: 0 });
        Ok(())
    }

    /// Prepíše neznámu dĺžku otvoreného klastra skutočnou.
    fn zatvor_klaster(&mut self) -> Vysledok<()> {
        let Some(k) = self.klaster.take() else { return Ok(()) };
        let dlzka = self.poloha - k.udaje_od;
        let v = ebml::vint_sirky(dlzka, 8).ok_or_else(|| Chyba::Limit("MKV: klaster príliš veľký".into()))?;
        self.prepis(k.zaciatok + ebml::id_bajty(CLUSTER).len() as u64, &v)
    }

    /// Prepíše bajty na polohe `na` a vráti sa na koniec.
    fn prepis(&mut self, na: u64, d: &[u8]) -> Vysledok<()> {
        self.w.seek(SeekFrom::Start(na)).map_err(io)?;
        self.w.write_all(d).map_err(io)?;
        self.w.seek(SeekFrom::Start(self.poloha)).map_err(io)?;
        Ok(())
    }

    fn prepis_seek_head(&mut self, kapitoly_na: Option<u64>, cues_na: Option<u64>) -> Vysledok<()> {
        self.prepis_seek_head_znacky(kapitoly_na, None, cues_na)
    }

    fn prepis_seek_head_znacky(
        &mut self,
        kapitoly_na: Option<u64>,
        znacky_na: Option<u64>,
        cues_na: Option<u64>,
    ) -> Vysledok<()> {
        let mut odkazy =
            vec![(INFO, self.info_na - self.segment_od), (TRACKS, self.tracks_na - self.segment_od)];
        if let Some(k) = kapitoly_na {
            odkazy.push((CHAPTERS, k - self.segment_od));
        }
        if let Some(z) = znacky_na {
            odkazy.push((TAGS, z - self.segment_od));
        }
        if let Some(c) = cues_na {
            odkazy.push((CUES, c - self.segment_od));
        }
        let b = seek_head(&odkazy);
        self.prepis(self.seek_head_na, &b)
    }

    /// Uzavrie posledný klaster, zapíše Chapters a Cues, prepíše dĺžku segmentu, SeekHead a Duration; vráti
    /// výstup.
    pub fn dokonci(mut self) -> Vysledok<W> {
        self.zatvor_klaster()?;
        let kap = kapitoly::uprav(std::mem::take(&mut self.kapitoly), self.koniec_ms);
        let kapitoly_na = if kap.is_empty() {
            None
        } else {
            let na = self.poloha;
            let b = kapitoly::ebml(&kap, self.koniec_ms, &self.jazyk_kapitol, self.volby.zrno_uid);
            self.pis(&b)?;
            Some(na)
        };
        // H479: vlastné značky titulu (zo zdroja sa nepreberá nič)
        let prevzate = std::mem::take(&mut self.volby.znacky_ebml);
        let znacky = self.volby.znacky.as_ref().map_or(prevzate, |z| z.ebml());
        let znacky_na = if znacky.is_empty() {
            None
        } else {
            let na = self.poloha;
            self.pis(&znacky)?;
            Some(na)
        };
        let cues_na = (!self.cues.is_empty()).then_some(self.poloha);
        self.prepis_seek_head_znacky(kapitoly_na, znacky_na, cues_na)?;
        if cues_na.is_some() {
            let mut obsah = Vec::new();
            for c in &self.cues {
                ebml::hlavny(&mut obsah, CUE_POINT, |p| {
                    ebml::uint(p, CUE_TIME, c.cas_ms);
                    ebml::hlavny(p, CUE_TRACK_POSITIONS, |t| {
                        ebml::uint(t, CUE_TRACK, c.stopa);
                        ebml::uint(t, CUE_CLUSTER_POSITION, c.klaster);
                        ebml::uint(t, CUE_RELATIVE_POSITION, c.relativna);
                    });
                });
            }
            let mut b = Vec::new();
            ebml::prvok(&mut b, CUES, &obsah);
            self.pis(&b)?;
        }
        let dlzka = self.poloha - self.segment_od;
        let v = ebml::vint_sirky(dlzka, 8).ok_or_else(|| Chyba::Limit("MKV: segment príliš veľký".into()))?;
        self.prepis(self.segment_dlzka_na, &v)?;
        let trvanie = (self.koniec_ms as f64).to_bits().to_be_bytes();
        self.prepis(self.trvanie_na, &trvanie)?;
        self.w.flush().map_err(io)?;
        Ok(self.w)
    }
}

/// SeekHead s odkazmi (ID, poloha od začiatku údajov segmentu) doplnený prvkom Void na `MIESTO_SEEK_HEAD`.
fn seek_head(odkazy: &[(u32, u64)]) -> Vec<u8> {
    let mut b = Vec::new();
    ebml::hlavny(&mut b, SEEK_HEAD, |h| {
        for &(id, poloha) in odkazy {
            ebml::hlavny(h, SEEK, |s| {
                ebml::binarne(s, SEEK_ID, &ebml::id_bajty(id));
                // poloha vždy v 8 bajtoch – SeekHead má pevnú dĺžku a dá sa prepísať na mieste
                ebml::prvok(s, SEEK_POSITION, &poloha.to_be_bytes());
            });
        }
    });
    let zvysok = MIESTO_SEEK_HEAD - b.len();
    ebml::vypln(&mut b, zvysok);
    b
}

/// `TrackEntry`.
fn zapis_stopu(b: &mut Vec<u8>, cislo: u64, uid: u64, s: &PopisStopy) {
    ebml::hlavny(b, TRACK_ENTRY, |t| {
        ebml::uint(t, TRACK_NUMBER, cislo);
        ebml::uint(t, TRACK_UID, uid);
        ebml::uint(t, TRACK_TYPE, s.druh.typ());
        // H479: FlagEnabled sa zapisuje vždy explicitne (UNIVERSUM časti 3–4: každá stopa Enabled = áno)
        ebml::uint(t, FLAG_ENABLED, 1);
        // FlagDefault má v norme predvolenú hodnotu 1 – zapisuje sa vždy
        ebml::uint(t, FLAG_DEFAULT, s.predvolena as u64);
        ebml::uint(t, FLAG_FORCED, s.vynutena as u64);
        if s.pre_nepocujucich {
            ebml::uint(t, FLAG_HEARING_IMPAIRED, 1);
        }
        if s.pre_nevidiacich {
            ebml::uint(t, FLAG_VISUAL_IMPAIRED, 1);
        }
        if let Some(p) = s.povodna {
            ebml::uint(t, FLAG_ORIGINAL, p as u64);
        }
        if s.komentar {
            ebml::uint(t, FLAG_COMMENTARY, 1);
        }
        ebml::uint(t, FLAG_LACING, 0);
        if let Some(ns) = s.predvolene_trvanie_ns.filter(|&n| n > 0) {
            ebml::uint(t, DEFAULT_DURATION, ns);
        }
        if let Some(m) = s.meno.as_deref().filter(|m| !m.is_empty()) {
            ebml::utf8(t, NAME, m);
        }
        let (jazyk, bcp47) = jazyky::kody_matrosky(s.jazyk.as_deref());
        ebml::retazec(t, LANGUAGE, &jazyk);
        ebml::retazec(t, LANGUAGE_BCP47, &bcp47);
        ebml::retazec(t, CODEC_ID, &s.kodek);
        if !s.privatne.is_empty() {
            ebml::binarne(t, CODEC_PRIVATE, &s.privatne);
        }
        if let Some(ns) = s.oneskorenie_kodeku_ns.filter(|&n| n > 0) {
            ebml::uint(t, CODEC_DELAY, ns);
        }
        if let Some(ns) = s.predbeh_posunu_ns.filter(|&n| n > 0) {
            ebml::uint(t, SEEK_PRE_ROLL, ns);
        }
        t.extend_from_slice(&s.navyse_stopa);
        match s.druh {
            DruhMkv::Video => ebml::hlavny(t, VIDEO, |v| {
                if let Some(p) = s.prekladane {
                    ebml::uint(v, FLAG_INTERLACED, if p { 1 } else { 2 });
                }
                ebml::uint(v, PIXEL_WIDTH, s.sirka.unwrap_or(0) as u64);
                ebml::uint(v, PIXEL_HEIGHT, s.vyska.unwrap_or(0) as u64);
                if let (Some(w), Some(h)) = (s.zobrazena_sirka, s.zobrazena_vyska) {
                    ebml::uint(v, DISPLAY_WIDTH, w as u64);
                    ebml::uint(v, DISPLAY_HEIGHT, h as u64);
                }
                v.extend_from_slice(&s.navyse_video);
            }),
            DruhMkv::Zvuk => ebml::hlavny(t, AUDIO, |a| {
                ebml::float(a, SAMPLING_FREQUENCY, s.frekvencia.unwrap_or(8000.0));
                ebml::uint(a, CHANNELS, s.kanalov.unwrap_or(1).max(1) as u64);
                a.extend_from_slice(&s.navyse_zvuk);
            }),
            DruhMkv::Titulky => {}
        }
    });
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::citanie;
    use std::io::Cursor;

    #[test]
    fn seek_head_ma_pevnu_dlzku() {
        assert_eq!(seek_head(&[(INFO, 96)]).len(), MIESTO_SEEK_HEAD);
        assert_eq!(seek_head(&[(INFO, 96), (TRACKS, 200), (CUES, 1 << 40)]).len(), MIESTO_SEEK_HEAD);
        let styri = [(INFO, 96), (TRACKS, 200), (CHAPTERS, 1 << 40), (CUES, 1 << 41)];
        assert_eq!(seek_head(&styri).len(), MIESTO_SEEK_HEAD);
        let pat = [(INFO, 96), (TRACKS, 200), (CHAPTERS, 1 << 40), (TAGS, 1 << 41), (CUES, 1 << 42)];
        assert_eq!(seek_head(&pat).len(), MIESTO_SEEK_HEAD);
    }

    #[test]
    fn zvuk_bez_videa_klastre_a_cues() {
        let mut s = PopisStopy::novy(DruhMkv::Zvuk, "A_AC3");
        s.frekvencia = Some(48000.0);
        s.kanalov = Some(6);
        s.jazyk = Some("slk".into());
        s.predvolena = true;
        let volby = VolbyMkv { zrno_uid: 7, dlzka_klastra_ms: 1000, ..VolbyMkv::default() };
        let mut z = ZapisovacMkv::novy(Cursor::new(Vec::new()), volby, vec![s]).unwrap();
        for i in 0..100 {
            z.zapis_blok(0, i * 32, Some(32), true, &[i as u8; 10]).unwrap();
        }
        let d = z.dokonci().unwrap().into_inner();
        let r = citanie::rozober(&d).unwrap();
        assert!(r.uplny);
        assert_eq!(r.stopy.len(), 1);
        assert_eq!(r.stopy[0].jazyk.as_deref(), Some("slo"));
        assert_eq!(r.stopy[0].jazyk_bcp47.as_deref(), Some("sk"));
        assert_eq!(r.bloky.len(), 100);
        assert_eq!(r.trvanie, Some(3200.0));
        // klaster najviac 1 s → 4 klastre, každý s bodom posunu
        assert_eq!(r.cues.len(), 4);
        for c in &r.cues {
            let b = r.blok_cue(c).expect("blok bodu posunu");
            assert_eq!(b.cas_ms, c.cas_ms as i64);
        }
    }

    #[test]
    fn prerusenie_zapisu_ostane_citatelne() {
        let mut s = PopisStopy::novy(DruhMkv::Video, "V_MPEG4/ISO/AVC");
        s.sirka = Some(320);
        s.vyska = Some(240);
        let volby = VolbyMkv { zrno_uid: 1, ..VolbyMkv::default() };
        let mut z = ZapisovacMkv::novy(Cursor::new(Vec::new()), volby, vec![s]).unwrap();
        for i in 0..50 {
            z.zapis_blok(0, i * 40, None, i % 10 == 0, &[0xAB; 100]).unwrap();
        }
        // bez dokonci: segment aj posledný klaster majú neznámu dĺžku, predošlé klastre známu
        let d = z.w.get_ref().clone();
        let r = citanie::rozober(&d).unwrap();
        assert_eq!(r.bloky.len(), 50);
        assert_eq!(citanie::posledny_cas_ms(&d), Some(49 * 40));
        // useknutý uprostred bloku: posledný celý blok ostane
        let r = citanie::rozober(&d[..d.len() - 50]).unwrap();
        assert_eq!(r.bloky.len(), 49);
        assert!(!r.uplny);
    }
}
