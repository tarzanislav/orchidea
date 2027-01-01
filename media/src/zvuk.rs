//! **Zvuk** – bloky dekódovaných vzoriek, rozloženie kanálov a rozhranie dekodéra zvuku.
//!
//! Vzorky sú **planárne** (každý kanál súvisle): dekodéry aj efekty pracujú po kanáloch, prekladanie (interleave)
//! sa robí až na hranici výstupu (R5). Bezstratové kodeky dávajú celé čísla s udanou bitovou hĺbkou – bitovo
//! presne; stratové dávajú `f32` v rozsahu ±1,0 (plný rozsah).

use crate::paket::Paket;
use crate::stopa::ParametreZvuku;
use orchidea_jadro::{Chyba, Vysledok};

/// Rozloženie kanálov – bitová maska polôh reproduktorov. Poradie bitov je **spoločné poradie kanálov** v bloku
/// (rovnaké ako maska kanálov WAVE_FORMAT_EXTENSIBLE): kanál s nižším bitom ide skôr. Poradie podľa CTA-861 pre
/// HDMI sa robí až v R5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct RozlozenieKanalov(pub u32);

impl RozlozenieKanalov {
    pub const PREDNY_LAVY: u32 = 1 << 0;
    pub const PREDNY_PRAVY: u32 = 1 << 1;
    pub const PREDNY_STRED: u32 = 1 << 2;
    /// Basový kanál (LFE).
    pub const BASY: u32 = 1 << 3;
    pub const ZADNY_LAVY: u32 = 1 << 4;
    pub const ZADNY_PRAVY: u32 = 1 << 5;
    pub const PREDNY_LAVY_STRED: u32 = 1 << 6;
    pub const PREDNY_PRAVY_STRED: u32 = 1 << 7;
    pub const ZADNY_STRED: u32 = 1 << 8;
    pub const BOCNY_LAVY: u32 = 1 << 9;
    pub const BOCNY_PRAVY: u32 = 1 << 10;
    pub const HORNY_STRED: u32 = 1 << 11;
    pub const HORNY_PREDNY_LAVY: u32 = 1 << 12;
    pub const HORNY_PREDNY_STRED: u32 = 1 << 13;
    pub const HORNY_PREDNY_PRAVY: u32 = 1 << 14;
    pub const HORNY_ZADNY_LAVY: u32 = 1 << 15;
    pub const HORNY_ZADNY_STRED: u32 = 1 << 16;
    pub const HORNY_ZADNY_PRAVY: u32 = 1 << 17;

    pub const MONO: RozlozenieKanalov = RozlozenieKanalov(Self::PREDNY_STRED);
    pub const STEREO: RozlozenieKanalov = RozlozenieKanalov(Self::PREDNY_LAVY | Self::PREDNY_PRAVY);
    /// 5.1 s bočnými reproduktormi (Matroska, FLAC, Opus, AC-3 podľa poradia kodeku po prevode).
    pub const S5_1: RozlozenieKanalov = RozlozenieKanalov(
        Self::PREDNY_LAVY
            | Self::PREDNY_PRAVY
            | Self::PREDNY_STRED
            | Self::BASY
            | Self::BOCNY_LAVY
            | Self::BOCNY_PRAVY,
    );
    /// 5.1 so zadnými reproduktormi.
    pub const S5_1_ZADNE: RozlozenieKanalov = RozlozenieKanalov(
        Self::PREDNY_LAVY
            | Self::PREDNY_PRAVY
            | Self::PREDNY_STRED
            | Self::BASY
            | Self::ZADNY_LAVY
            | Self::ZADNY_PRAVY,
    );
    /// 7.1 – predné, stred, basy, zadné a bočné.
    pub const S7_1: RozlozenieKanalov =
        RozlozenieKanalov(Self::S5_1_ZADNE.0 | Self::BOCNY_LAVY | Self::BOCNY_PRAVY);

    /// Počet kanálov.
    pub fn kanalov(self) -> u32 {
        self.0.count_ones()
    }

    /// Predvolené rozloženie podľa počtu kanálov (ako pri FLAC a Opuse s rodinou mapovania 1).
    pub fn predvolene(kanalov: u8) -> Option<RozlozenieKanalov> {
        let maska = match kanalov {
            1 => Self::PREDNY_STRED,
            2 => Self::STEREO.0,
            3 => Self::STEREO.0 | Self::PREDNY_STRED,
            4 => Self::STEREO.0 | Self::ZADNY_LAVY | Self::ZADNY_PRAVY,
            5 => Self::STEREO.0 | Self::PREDNY_STRED | Self::BOCNY_LAVY | Self::BOCNY_PRAVY,
            6 => Self::S5_1.0,
            7 => Self::S5_1.0 | Self::ZADNY_STRED,
            8 => Self::S7_1.0,
            _ => return None,
        };
        Some(RozlozenieKanalov(maska))
    }
}

/// Dekódované vzorky – planárne: kanál `k` je `data[k * ramcov .. (k + 1) * ramcov]`.
#[derive(Debug, Clone, PartialEq)]
pub enum VzorkyZvuku {
    /// Celé čísla so znamienkom v rozsahu `bitov` (PCM, FLAC) – bitovo presne podľa zdroja.
    Cele { bitov: u8, data: Vec<i32> },
    /// Plávajúca čiarka, plný rozsah ±1,0 (MP3, Opus, AC-3).
    F32(Vec<f32>),
}

/// **Úprava dekódovaných vzoriek** pred prevodom na HDMI (H433: preladenie LÝRY na 432 Hz, vyrovnanie hlasitosti
/// – balík `lyra-ladenie`). Blok ostane **rovnako dlhý** (rovnaký počet rámcov aj čas prvej vzorky) – oneskorenie
/// si úprava drží v sebe, takže hodiny prehrávania ani posun sa nemenia. Dostáva len plávajúce vzorky
/// ([`VzorkyZvuku::F32`], ako každý blok **po kanáloch**); celé čísla prehrávanie pred úpravou prevedie.
pub trait UpravaZvuku: Send + std::fmt::Debug {
    /// Upraví blok na mieste (frekvencia a rozloženie sa môžu medzi blokmi zmeniť – úprava sa prispôsobí).
    fn uprav(&mut self, blok: &mut BlokZvuku);
    /// Má úprava s ďalším blokom čo robiť? `false` = blok ide ďalej nedotknutý, ani sa neprevedie na plávajúce vzorky.
    fn treba(&mut self) -> bool {
        true
    }
    /// O koľko neskôr za úpravou zvuk zaznie (ns), keď sa má započítať do synchronizácie s obrazom. Úprava, ktorá sa
    /// používa len bez obrazu, nemusí hlásiť nič.
    fn oneskorenie_ns(&self) -> i64 {
        0
    }
    /// Posun alebo prerušenie: zabudnúť rozpracované vzorky (nový začiatok bez dozvuku starého miesta).
    fn prerusenie(&mut self);
    /// Riadok do záznamu na konci filmu ([`crate::prehravanie::Prehravanie::zaznam_upravy`]).
    fn zaznam(&self) -> Option<String> {
        None
    }
    /// ReplayGain súboru (značky ID3 TXXX, Vorbis, iTunes, Matroska – [`crate::znacky::Znacky::replaygain`]) pri
    /// zapnutí úpravy; `None` = súbor ich nemá (živý prúd, rádio). Predvolene nič.
    fn replaygain(&mut self, _rg: Option<&crate::znacky::ReplayGain>) {}
    /// O koľko rámcov je výstup úpravy za vstupom. Kto hrá skladby bez medzery, podľa toho vie, kde presne sa začína
    /// ďalšia, a zvyšok na konci si vezme cez [`crate::prehravanie::Prehravanie::zvysok_upravy`].
    fn oneskorenie_ramcov(&self) -> usize {
        0
    }
}

/// Celé vzorky bloku na plávajúce (±1,0) – pred [`UpravaZvuku`]; plávajúce ostanú.
pub fn na_plavajuce(blok: &mut BlokZvuku) {
    if let VzorkyZvuku::Cele { bitov, data } = &blok.vzorky {
        let mierka = 1.0 / (1u64 << (u32::from(*bitov).clamp(1, 32) - 1)) as f32;
        let v: Vec<f32> = data.iter().map(|&x| x as f32 * mierka).collect();
        blok.vzorky = VzorkyZvuku::F32(v);
    }
}

/// Blok dekódovaných vzoriek.
#[derive(Debug, Clone, PartialEq)]
pub struct BlokZvuku {
    pub frekvencia: u32,
    pub rozlozenie: RozlozenieKanalov,
    /// Počet rámcov (vzoriek na kanál).
    pub ramcov: usize,
    pub vzorky: VzorkyZvuku,
    /// Čas prvej vzorky na časovej osi média (ns), ak je známy.
    pub pts_ns: Option<i64>,
}

impl BlokZvuku {
    /// Prázdny blok celých vzoriek.
    pub fn cele(frekvencia: u32, rozlozenie: RozlozenieKanalov, bitov: u8) -> BlokZvuku {
        BlokZvuku {
            frekvencia,
            rozlozenie,
            ramcov: 0,
            vzorky: VzorkyZvuku::Cele { bitov, data: Vec::new() },
            pts_ns: None,
        }
    }

    /// Prázdny blok vzoriek `f32`.
    pub fn f32(frekvencia: u32, rozlozenie: RozlozenieKanalov) -> BlokZvuku {
        BlokZvuku { frekvencia, rozlozenie, ramcov: 0, vzorky: VzorkyZvuku::F32(Vec::new()), pts_ns: None }
    }

    pub fn kanalov(&self) -> usize {
        self.rozlozenie.kanalov() as usize
    }

    /// Overí, že veľkosť údajov zodpovedá kanálom a rámcom.
    pub fn over(&self) -> Vysledok<()> {
        let n = match &self.vzorky {
            VzorkyZvuku::Cele { bitov, data } => {
                if !(1..=32).contains(bitov) {
                    return Err(Chyba::MimoRozsahu(format!("bitová hĺbka {bitov}")));
                }
                data.len()
            }
            VzorkyZvuku::F32(data) => data.len(),
        };
        if self.kanalov() == 0 || n != self.kanalov() * self.ramcov {
            return Err(Chyba::NezhodaTvaru(format!(
                "{n} vzoriek nie je {} kanálov × {} rámcov",
                self.kanalov(),
                self.ramcov
            )));
        }
        Ok(())
    }
}

/// Dekodér zvuku jednej stopy.
pub trait DekoderZvuku: std::fmt::Debug + Send {
    /// Parametre výstupu (frekvencia, kanály, rozloženie, bitová hĺbka).
    fn parametre(&self) -> &ParametreZvuku;

    /// Dekóduje jeden paket – **prepíše** obsah `vystup` (pamäť bloku sa použije znova, bez alokácie pri každom
    /// pakete). Orezanie podľa `Paket::orezat_*` je už uplatnené.
    fn dekoduj(&mut self, paket: &Paket, vystup: &mut BlokZvuku) -> Vysledok<()>;

    /// Koľko ns pred cieľom posunu treba začať dekódovať, aby bol výstup v cieli úplný (Opus 80 ms, MP3 zásobník
    /// bitov, prekrytie MDCT).
    fn predbeh_ns(&self) -> i64;

    /// Zabudne stav (po posune v súbore).
    fn reset(&mut self);

    /// H124: výstup bude stereo – dekodér smie zmiešať kanály sám (AC-3 vo frekvenčnej oblasti pred spätnou
    /// transformáciou – menej práce). `koeficienty[c]` = (ľavý, pravý) pre kanál `c` rozloženia
    /// [`parametre`](Self::parametre) (`hdmi::zmiesanie_stereo`). `true` = odteraz vracia bloky
    /// [`RozlozenieKanalov::STEREO`] už zmiešané (bez orezania – obmedzovač a zaokrúhlenie robí prevodník HDMI);
    /// `false` = nevie (predvolené), vracia všetky kanály. Volá sa pred prvým paketom.
    fn zmiesavaj_na_stereo(&mut self, _koeficienty: &[[f64; 2]]) -> bool {
        false
    }

    /// **H229 – počet výstupných kanálov (rozhranie s dekodérom E-AC-3, H228):** výstup HDMI prijme najviac `kanalov`
    /// (3–7) kanálov LPCM a stopa ich má viac (E-AC-3 7.1 a televízor 5.1). Dekodér smie vrátiť menej kanálov – pri
    /// E-AC-3 len nezávislý podtok programu 0 (5.1, A/52 príloha E §3.8.2: závislé podtoky sa nedekódujú). `true` =
    /// odteraz vracia bloky s najviac `kanalov` kanálmi a [`parametre`](Self::parametre) to už hovoria; `false` =
    /// nevie (predvolené) – prevodník HDMI potom zmieša na stereo ([`Self::zmiesavaj_na_stereo`]). Stereo výstup
    /// (2 kanály) ide vždy cez [`Self::zmiesavaj_na_stereo`]. Volá sa pred prvým paketom.
    fn vystupnych_kanalov(&mut self, _kanalov: u8) -> bool {
        false
    }

    /// **H332 – kompresia dynamiky z toku** (AC-3 a E-AC-3 `dynrng`, A/52 §7.7.1): `true` = dekodér ju uplatní
    /// (tiché zosilní, hlasné stlmí – ako určil kodér), `false` = plná dynamika nahrávky. Dekodéry bez takých údajov
    /// volanie ignorujú. Volá sa pred prvým paketom.
    fn kompresia_dynamiky(&mut self, _zapnuta: bool) {}

    /// **H332 – hlasitosť pre televízor:** `true` = dekodér, ktorý mieša na stereo sám
    /// ([`Self::zmiesavaj_na_stereo`]), zosilní výstup podľa hlasitosti reči zapísanej v toku (AC-3 a E-AC-3
    /// `dialnorm`) na úroveň televízneho vysielania; špičky nad plný rozsah stlmí obmedzovač prevodníka. Dekodéry
    /// bez takého údaja volanie ignorujú.
    fn hlasitost_tv(&mut self, _zapnuta: bool) {}

    /// H332: hlasitosť posledného dekódovaného rámca podľa toku (`None` = tok ju neudáva alebo ešte nebol rámec).
    fn hlasitost_toku(&self) -> Option<HlasitostToku> {
        None
    }
}

/// **H332:** hlasitosť podľa údajov toku (AC-3, E-AC-3) – do denníka (`FILM_ZVUK dialnorm= zisk_db=`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HlasitostToku {
    /// Hlasitosť reči podľa toku v dB pod plným rozsahom (`dialnorm` 1–31 = −1 až −31 dB).
    pub dialnorm: u8,
    /// Zosilnenie, ktoré dekodér uplatnil na posledný rámec (dB; 0 = žiadne).
    pub zisk_db: f32,
}

/// Oreže `zaciatok` rámcov zo začiatku a `koniec` rámcov z konca bloku (bezmedzerové prehrávanie).
pub fn orez(blok: &mut BlokZvuku, zaciatok: usize, koniec: usize) {
    let n = blok.ramcov;
    let zaciatok = zaciatok.min(n);
    let koniec = koniec.min(n - zaciatok);
    if zaciatok == 0 && koniec == 0 {
        return;
    }
    let novych = n - zaciatok - koniec;
    let k = blok.kanalov();
    fn presun<T: Copy>(d: &mut Vec<T>, k: usize, n: usize, od: usize, novych: usize) {
        for c in 0..k {
            d.copy_within(c * n + od..c * n + od + novych, c * novych);
        }
        d.truncate(k * novych);
    }
    match &mut blok.vzorky {
        VzorkyZvuku::Cele { data, .. } if data.len() == k * n => presun(data, k, n, zaciatok, novych),
        VzorkyZvuku::F32(data) if data.len() == k * n => presun(data, k, n, zaciatok, novych),
        _ => return,
    }
    blok.ramcov = novych;
    if let Some(p) = &mut blok.pts_ns
        && blok.frekvencia > 0
    {
        *p += (zaciatok as i64 * 1_000_000_000) / blok.frekvencia as i64;
    }
}

/// **H229:** náš dekodér pre kodek zvuku – jedno miesto pre prehrávač ([`dekoder_zvuku`]), voľbu stopy (LÝRA,
/// `lyra-prud`) aj profil krabičky pre server S3 (KLÍČ).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VlastnyDekoder {
    Pcm(crate::stopa::PopisPcm),
    Flac,
    Opus,
    /// MPEG audio vrstvy I–III
    Mpa,
    /// AC-3 a E-AC-3 (nadstavba AC-3, H228) – ten istý dekodér `ac3::dekoder::Ac3Dekoder`
    Ac3,
    Aac,
    AacLatm,
    Vorbis,
}

#[cfg(test)]
thread_local! {
    /// H229: skúška smerovania – `Some(x)` nahradí [`crate::ac3::podporuje_eac3`] v tomto vlákne (pred zlúčením
    /// s dekodérom H228 aj po ňom rovnaké skúšky).
    static EAC3_V_SKUSKE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// H229: skúška nastaví, či dekodér AC-3 dekóduje aj E-AC-3 (len v tomto vlákne; `None` = podľa dekodéra).
#[cfg(test)]
pub(crate) fn nastav_eac3_v_skuske(eac3: Option<bool>) {
    EAC3_V_SKUSKE.with(|e| e.set(eac3));
}

/// H229: dekóduje náš dekodér AC-3 aj E-AC-3? ([`crate::ac3::podporuje_eac3`] – rozhranie s dekodérom H228.)
pub fn dekoduje_eac3() -> bool {
    #[cfg(test)]
    if let Some(e) = EAC3_V_SKUSKE.with(|e| e.get()) {
        return e;
    }
    crate::ac3::podporuje_eac3()
}

/// **H229:** ktorý náš dekodér dekóduje `kodek`; `eac3` = dekodér AC-3 vie aj E-AC-3 ([`dekoduje_eac3`]).
/// **E-AC-3** ide do **toho istého dekodéra ako AC-3** (H228 – nadstavba): paket kontajnera je celý prístupový
/// celok – nezávislý rámec a za ním jeho závislé podtoky (MPEG-TS ich skladá v `ts::vyrez_ramce`, Matroska a MP4
/// ich majú v jednom bloku či vzorke; vzorka MP4 môže mať aj viac nezávislých rámcov po 1, 2 alebo 3 blokoch
/// – ETSI TS 102 366 príloha F). Dekodér vráti 256 × počet blokov vzoriek na každý nezávislý rámec – hodiny zo
/// zvuku (R305) idú podľa vrátených rámcov, nie podľa 1536. `None` = vlastný dekodér nie je (vonkajší, ak je).
pub fn vlastny_dekoder(kodek: &crate::stopa::Kodek, eac3: bool) -> Option<VlastnyDekoder> {
    use crate::stopa::Kodek;
    Some(match kodek {
        Kodek::Pcm(p) => VlastnyDekoder::Pcm(*p),
        Kodek::Flac => VlastnyDekoder::Flac,
        Kodek::Opus => VlastnyDekoder::Opus,
        Kodek::MpegAudio { .. } => VlastnyDekoder::Mpa,
        Kodek::Ac3 => VlastnyDekoder::Ac3,
        Kodek::Eac3 if eac3 => VlastnyDekoder::Ac3,
        Kodek::Aac => VlastnyDekoder::Aac,
        Kodek::AacLatm => VlastnyDekoder::AacLatm,
        Kodek::Vorbis => VlastnyDekoder::Vorbis,
        _ => return None,
    })
}

/// H229: dekóduje `kodek` náš dekodér (teraz, vrátane E-AC-3 podľa [`dekoduje_eac3`])?
pub fn dekoduje_vlastny(kodek: &crate::stopa::Kodek) -> bool {
    vlastny_dekoder(kodek, dekoduje_eac3()).is_some()
}

/// Dekodér pre zvukovú stopu: PCM a FLAC (L2), Opus (L7), MPEG audio, AC-3 (L9), AAC (D4), Vorbis; **H229:** E-AC-3 tým
/// istým dekodérom ako AC-3, keď ho vie ([`vlastny_dekoder`]).
pub fn dekoder_zvuku(stopa: &crate::stopa::Stopa) -> Vysledok<Box<dyn DekoderZvuku>> {
    let parametre = stopa.zvuk.ok_or_else(|| Chyba::Chybajuce("stopa nemá parametre zvuku".into()))?;
    let Some(d) = vlastny_dekoder(&stopa.kodek, dekoduje_eac3()) else {
        return Err(Chyba::MimoRozsahu(format!("dekodér zvuku {} ešte nie je", stopa.kodek.meno())));
    };
    match d {
        VlastnyDekoder::Pcm(p) => Ok(Box::new(crate::pcm::PcmDekoder::novy(p, parametre)?)),
        VlastnyDekoder::Flac => {
            Ok(Box::new(crate::flac::FlacDekoder::novy(&stopa.konfiguracia, Some(parametre))?))
        }
        VlastnyDekoder::Opus => {
            Ok(Box::new(crate::opus::dekoder::OpusDekoder::novy(&stopa.konfiguracia, Some(parametre))?))
        }
        // vrstvy I a II (MPEG-1 aj MPEG-2 LSF), vrstva III MPEG-1 (LSF a 2.5 vrstvy III neskôr – dekodér vráti
        // chybu pri prvom rámci)
        VlastnyDekoder::Mpa => Ok(Box::new(crate::mpa::dekoder::MpaDekoder::novy(parametre)?)),
        // H229: AC-3 aj E-AC-3 (H228) – ten istý dekodér
        VlastnyDekoder::Ac3 => Ok(Box::new(crate::ac3::dekoder::Ac3Dekoder::novy(parametre)?)),
        // vlastný AAC (D4); kým syntax nie je, `MimoRozsahu` → vonkajší dekodér (A5)
        VlastnyDekoder::Aac => Ok(Box::new(crate::aac::AacDekoder::novy(&stopa.konfiguracia, parametre)?)),
        VlastnyDekoder::AacLatm => {
            Ok(Box::new(crate::aac::AacDekoder::novy_latm(&stopa.konfiguracia, parametre)?))
        }
        VlastnyDekoder::Vorbis => {
            Ok(Box::new(crate::vorbis::dekoder::VorbisDekoder::novy(&stopa.konfiguracia)?))
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozlozenia() {
        for n in 1..=8u8 {
            assert_eq!(RozlozenieKanalov::predvolene(n).unwrap().kanalov(), n as u32);
        }
        assert!(RozlozenieKanalov::predvolene(0).is_none() && RozlozenieKanalov::predvolene(9).is_none());
        assert_eq!(RozlozenieKanalov::S5_1.kanalov(), 6);
        assert_eq!(RozlozenieKanalov::S5_1_ZADNE.kanalov(), 6);
        assert_eq!(RozlozenieKanalov::S7_1.kanalov(), 8);
        // masky ako WAVE_FORMAT_EXTENSIBLE: 5.1 bočné 0x60F, 5.1 zadné 0x3F, 7.1 0x63F
        assert_eq!(RozlozenieKanalov::S5_1.0, 0x60F);
        assert_eq!(RozlozenieKanalov::S5_1_ZADNE.0, 0x3F);
        assert_eq!(RozlozenieKanalov::S7_1.0, 0x63F);
    }

    /// **H229:** E-AC-3 ide do toho istého dekodéra ako AC-3, keď ho dekodér vie (H228); inak nie je vlastný
    /// dekodér (vonkajší, priechod, alebo server prekóduje).
    #[test]
    fn h229_smerovanie_eac3_do_dekodera_ac3() {
        use crate::cas::zakladna_z_frekvencie;
        use crate::stopa::{Kodek, Stopa};
        let stopa = |kodek: Kodek| {
            let mut s = Stopa::nova(1, kodek, zakladna_z_frekvencie(48_000).unwrap());
            s.zvuk = Some(ParametreZvuku {
                frekvencia: 48_000,
                kanalov: 6,
                rozlozenie: RozlozenieKanalov::S5_1_ZADNE,
                bitov: None,
            });
            s
        };
        assert_eq!(vlastny_dekoder(&Kodek::Ac3, false), Some(VlastnyDekoder::Ac3));
        assert_eq!(vlastny_dekoder(&Kodek::Eac3, true), Some(VlastnyDekoder::Ac3));
        assert_eq!(vlastny_dekoder(&Kodek::Eac3, false), None);
        for k in [Kodek::Dts, Kodek::TrueHd] {
            assert_eq!(vlastny_dekoder(&k, true), None, "{k:?}");
        }
        // dekodér vie E-AC-3 → dekodér AC-3 s parametrami stopy (5.1)
        nastav_eac3_v_skuske(Some(true));
        assert!(dekoduje_vlastny(&Kodek::Eac3));
        let d = dekoder_zvuku(&stopa(Kodek::Eac3)).unwrap();
        assert_eq!((d.parametre().frekvencia, d.parametre().kanalov), (48_000, 6));
        // ešte nevie → `MimoRozsahu` (prehrávač skúsi vonkajší dekodér, inak priechod alebo bez zvuku)
        nastav_eac3_v_skuske(Some(false));
        assert!(!dekoduje_vlastny(&Kodek::Eac3));
        assert!(matches!(dekoder_zvuku(&stopa(Kodek::Eac3)), Err(Chyba::MimoRozsahu(_))));
        assert!(dekoder_zvuku(&stopa(Kodek::Ac3)).is_ok());
        nastav_eac3_v_skuske(None);
        assert_eq!(dekoduje_eac3(), crate::ac3::podporuje_eac3());
    }

    #[test]
    fn kontrola_bloku() {
        let mut b = BlokZvuku::cele(44_100, RozlozenieKanalov::STEREO, 16);
        b.ramcov = 3;
        assert!(b.over().is_err());
        b.vzorky = VzorkyZvuku::Cele { bitov: 16, data: vec![0; 6] };
        assert!(b.over().is_ok());
        b.vzorky = VzorkyZvuku::Cele { bitov: 33, data: vec![0; 6] };
        assert!(b.over().is_err());
        let mut f = BlokZvuku::f32(48_000, RozlozenieKanalov::MONO);
        f.ramcov = 2;
        f.vzorky = VzorkyZvuku::F32(vec![0.0; 2]);
        assert!(f.over().is_ok());
    }
}

#[cfg(test)]
mod skusky_orezania {
    use super::*;

    #[test]
    fn orezanie_planarnych_vzoriek() {
        let mut b = BlokZvuku::cele(1000, RozlozenieKanalov::STEREO, 16);
        b.ramcov = 4;
        b.pts_ns = Some(0);
        b.vzorky = VzorkyZvuku::Cele { bitov: 16, data: vec![1, 2, 3, 4, 11, 12, 13, 14] };
        orez(&mut b, 1, 2);
        assert_eq!(b.vzorky, VzorkyZvuku::Cele { bitov: 16, data: vec![2, 12] });
        assert_eq!((b.ramcov, b.pts_ns), (1, Some(1_000_000)));
        orez(&mut b, 5, 5);
        assert_eq!(b.ramcov, 0);
    }
}
