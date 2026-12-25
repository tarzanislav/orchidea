//! R271/R274: **druhý oddiel karty ORCHIDEA** cez zvyšok karty (vlastník 29. 11. 2026, 12:12: „karta má 64 GB,
//! treba, aby sa údaje ukladali do druhej časti karty … Sadič treba pripraviť, aby na karte urobil ďalší oddiel“).
//!
//! Obraz karty má jeden oddiel FAT32 od 4 MiB (256 MiB, od A19 1 GiB, od H263 4 GiB – pozri nižšie). Na serveri zberača
//! nestačí na merania a balíky aktualizácie (29. 11. od 08:01 „No space left on device“), na krabičkách na
//! hybridný obraz (~1,4 GB). Druhý oddiel FAT32 za prvým vytvorí **Zapisovač pri zápise karty** (menovka
//! `ORCHIDEA`, R274) a server zberača, ak ho ešte nemá, aj **sám** (menovka `MERANIA`, R271). Rovnaký postup
//! (spoločný kód – KORENE):
//!
//! 1. tabuľka oddielov MBR sa len prečíta – prvý oddiel FAT32 a tri prázdne záznamy, inak sa nič nerobí;
//! 2. do **nepridelenej** oblasti za prvým oddielom (zarovnané na 4 MiB) sa zapíše prázdny súborový systém FAT32
//!    podľa špecifikácie Microsoft „FAT: General Overview of On-Disk Format“ 1.03 (fatgen103) – nič existujúce sa
//!    tým nemení;
//! 3. až potom sa do sektora 0 doplní **jediný 16-bajtový záznam** druhého oddielu (zvyšok sektora – zavádzač
//!    Odroidu a prvý oddiel – ostáva bajt po bajte rovnaký) a overí sa čítaním;
//! 4. jadru sa oddiel ohlási (BLKPG, bez reštartu); ak to nejde, uvidí ho po najbližšom štarte.
//!
//! Oddiel sa dá prečítať aj vo Windows (FAT32). Tu je len čistá logika nad diskom `Read + Write + Seek`; ohlásenie
//! jadru (BLKPG) robí správca systému, Windows Zapisovač.
//!
//! **H434 (25. 12. 2026):** druhý oddiel karty `ORCHIDEA` už nejde cez celý zvyšok – najviac [`STROP_DRUHEHO`]
//! (8 GiB, viac len pre zachovávané údaje), za ním ostane nepridelené miesto pre budúci 3. oddiel ext4 `MEDIA`
//! (H432 variant C). Karty s menej ako 8 GiB rezervy (napr. kľúč „16 GB“) a server zberača sa nemenia.
//!
//! | kľúč/karta (nominálne N × 10⁹ B) | 2. oddiel | nepridelené za ním |
//! |---|---|---|
//! | „8 GB“ (7,45 GiB) | 3,4 GiB (celý zvyšok, bez zmeny) | 0 |
//! | „16 GB“ (14,9 GiB) | 10,9 GiB (celý zvyšok, bez zmeny) | 0 |
//! | „32 GB“ (29,8 GiB) | 8 GiB (klaster 4 KiB) | 17,8 GiB |
//! | „64 GB“ (59,6 GiB) | 8 GiB | 47,6 GiB |
//! | „128 GB“ (119,2 GiB) | 8 GiB | 107,2 GiB |
//! | „256 GB“ (238,4 GiB) | 8 GiB | 226,4 GiB |
//!
//! ## A19, H263 – generácie prvého oddielu (rozhodnutia 4. 12. a 14. 12. 2026) – [`GENERACIE`]
//!
//! | generácia | prvý oddiel FAT32 od 4 MiB (sektor 8192) | druhý oddiel od | karty |
//! |---|---|---|---|
//! | pôvodná | 256 MiB (524 288 sektorov), klaster 512 B | sektora 532 480 (260 MiB) | do 3. 12. 2026 |
//! | A19 | 1 GiB (2 097 152 sektorov), klaster 4 KiB | sektora 2 105 344 (1028 MiB) | 4. až 13. 12. 2026 |
//! | H263 | 4 GiB (8 388 608 sektorov), klaster 4 KiB | sektora 8 396 800 (4100 MiB) | nové od 14. 12. 2026 |
//!
//! Prečo: prvý oddiel nesie firmvér, jadrá, systém v pamäti a aktualizácie R264 (bežná verzia a potvrdená
//! záloha, každá ~37 MB) – 3. 12. mala krabička 07 voľných len 32 MB a 03 56 MB (zmerané); 14. 12. sa aktualizácia
//! R264 (≈ 37 MB) na kartu 02 nezmestila (zmerané). Vlastník 14. 12. 11:10: prvý oddiel nových kariet 4 GiB. Bežiace
//! karty sa **nemenia**: posun oddielov na bežiacej karte sa neodporúča (rozbor 3. 12.) – nič tu oddiely nepresúva ani
//! nezväčšuje; 4 GiB dostane len karta, ktorú Zapisovač zapíše z nového obrazu (H263: pri prepísaní starej karty
//! Zapisovač predtým zálohuje 2. oddiel na PC a po zápise ho vráti – „Zachovať nastavenia“).
//!
//! FAT32 prvého oddielu 4 GiB s klastrom 4 KiB podľa fatgen103 (tabuľka veľkostí klastra: do 16 777 216 sektorov
//! – 8 GB – 8 sektorov na klaster; vzorec veľkosti FAT): 32 vyhradených sektorov, 2 × 8184 sektorov FAT, 1 046 526
//! klastrov (≥ 65 525 – FAT32), tabuľka pokryje všetky klastre (1 046 528 záznamov × 4 B = 8176 sektorov ≤ 8184) –
//! overuje skúška `h263_prvy_oddiel_4_gib_podla_fatgen103`. Karta s obrazom H263 musí mať aspoň 4100 MiB a druhý
//! oddiel (aspoň 2 GiB) vznikne na karte od 6148 MiB – **najmenšia karta je „8 GB“** (skutočná ≈ 7,4 GiB, napr.
//! 15 523 840 sektorov = 7580 MiB) – [`najmensia_karta`].
//!
//! Nič tu nepredpokladá veľkosť prvého oddielu: druhý oddiel sa vždy počíta z tabuľky MBR – koniec prvého
//! oddielu zarovnaný nahor na 4 MiB ([`novy_oddiel`]), rovnako na starých aj nových kartách (Zapisovač R274
//! aj server R271). Prvé 4 MiB karty (sektor 0 so zavádzačom Odroidu, medzera so zavádzačom do 4 MiB) majú
//! všetky generácie rovnaké; líši sa len záznam prvého oddielu v sektore 0 (dĺžka a koncová adresa CHS). Obraz z
//! CI je skrátený za posledným použitým klastrom (`sklenik_karta::Rozmery`) – Zapisovač na kartu nezapisuje
//! voľné klastre (pri 4 GiB ~3,8 GiB; ich obsah súborový systém FAT nečíta).

use std::io::{self, Read, Seek, SeekFrom, Write};

/// Veľkosť sektora (bajty) – karty SD a tabuľka MBR.
pub const SEKTOR: u64 = 512;
/// Zarovnanie začiatku a konca oddielu: 4 MiB (8192 sektorov) – ako prvý oddiel, podľa mazacích blokov karty.
const ZAROVNANIE: u64 = 8192;
/// Najmenší druhý oddiel, ktorý má zmysel (2 GiB) – na menšej karte sa nič nerobí.
pub const NAJMENEJ_SEKTOROV: u64 = 4 * 1024 * 1024;

/// **H434 (25. 12. 2026) – rezerva pre budúci 3. oddiel ext4 `MEDIA`** (H432, variant C – schválil vlastník 25. 12.
/// 4:52; `docs/datovy-oddiel-suborovy-system.md` na vetve `a-h432-oddiel`). Druhý oddiel FAT32 karty `ORCHIDEA`
/// (Zapisovač R274, obraz pre používateľa, KLÍČ R279) má najviac **8 GiB** (16 777 216 sektorov, násobok 4 MiB);
/// zvyšok kľúča/karty ostane **nepridelený** – budúca aktualizácia KLÍČA tam len vytvorí ext4 `MEDIA` a nemusí
/// zmenšovať FAT32 (najrizikovejší krok prevodu H432 9.3). Existujúce kľúče a karty sa nemenia (nič tu oddiel
/// nezväčšuje ani nezmenšuje). Server zberača (vlastný oddiel `MERANIA`, R271) rezervu nedostane – [`s_rezervou`].
///
/// Prečo 8 GiB (rozbor H434, hodnoty z kódu): hybrid `HYBRID/debian13-arm64.sqfs` ≈ 1,4 GB + `data.img` 1 GiB
/// (`hybrid.rs` `DATA_MB`) + sady jadra H262 2 × ≈ 40 MB + 64 MiB rezerva (`jadro_amlogic.rs`) + pamäť plagátov a log
/// 5 % oddielu, aspoň 256 MiB (`plagaty.rs` H63) + pozadia ≤ 512 MiB (`setric_filmy.rs` H225) + skúšobné médiá A18
/// ≈ 22 MB + čierna skrinka ≤ 512 KiB ≈ **3,4 GB**, a plagáty vždy nechajú voľných aspoň 10 % / 1 GiB → na Album,
/// nastavenia a rast ostáva ≈ 3 GB. 4 GiB by nestačili ani na to pevné; filmy, hudba a fotky pôjdu na `MEDIA`.
/// Väčšie zachovávané údaje (H263, klon H318) oddiel zväčšia podľa potreby – [`dlzka_druheho`].
pub const STROP_DRUHEHO: u64 = 16 * 1024 * 1024;

/// **H434:** za druhým oddielom sa rezerva nechá len vtedy, keď by mala aspoň 8 GiB (menší `MEDIA` nemá zmysel –
/// film nad 4 GB by sa zmestil jeden); inak druhý oddiel dostane celý zvyšok ako doteraz. Kľúč „16 GB“ (14,4 až
/// 14,9 GiB) tak ostáva bez zmeny (za 1. oddielom ≈ 10,3 až 10,9 GiB), kľúč „32 GB“ (≈ 29,8 GiB) dostane 8 GiB
/// a ≈ 17,8 GiB rezervy.
pub const NAJMENEJ_REZERVY: u64 = 16 * 1024 * 1024;

/// **H434:** dĺžka druhého oddielu (sektory, násobok 4 MiB), keď je za prvým oddielom `volne` sektorov (násobok
/// 4 MiB) a súbory, ktoré naň pôjdu hneď, potrebujú `najmenej` sektorov ([`sektorov_pre_subory`], 0 = prázdny):
/// `max(STROP_DRUHEHO, najmenej)`, ale celý zvyšok, ak by za ním ostalo menej ako [`NAJMENEJ_REZERVY`].
pub fn dlzka_druheho(volne: u64, najmenej: u64) -> u64 {
    let d = STROP_DRUHEHO.max(najmenej.div_ceil(ZAROVNANIE) * ZAROVNANIE);
    if d >= volne || volne - d < NAJMENEJ_REZERVY { volne } else { d }
}

/// **H434:** koľko sektorov druhého oddielu treba na súbory s dĺžkami `dlzky` – zhora: každý súbor po klastroch 32 KiB
/// (najväčší klaster oddielu do 2 TiB, [`rozvrh`]), 64 MiB na priečinky a voľné miesto, 1 % na tabuľky FAT.
pub fn sektorov_pre_subory(dlzky: impl IntoIterator<Item = u64>) -> u64 {
    let klaster: u64 = 32 << 10;
    let b: u64 = dlzky.into_iter().map(|d| d.div_ceil(klaster) * klaster).sum::<u64>() + (64 << 20);
    (b + b / 100).div_ceil(SEKTOR)
}

/// **H434:** dostane druhý oddiel s menovkou `menovka` rezervu ([`STROP_DRUHEHO`])? Áno oddiel karty `ORCHIDEA`
/// (Zapisovač, KLÍČ R279 na krabičkách), nie server zberača (`MERANIA`, R271 – merania a balíky, `MEDIA` nedostane).
pub fn s_rezervou(menovka: &[u8; 11]) -> bool {
    menovka == MENOVKA_KARTY
}
/// Menovka zväzku, ktorý si vytvorí server zberača (11 znakov, doplnené medzerami).
pub const MENOVKA: &[u8; 11] = b"MERANIA    ";
/// Menovka zväzku od Zapisovača (R274).
pub const MENOVKA_KARTY: &[u8; 11] = b"ORCHIDEA   ";

/// Sektor, od ktorého začína prvý oddiel karty ORCHIDEA vo všetkých generáciách (4 MiB).
pub const PRVY_OD: u32 = 8192;

/// A19, H263: generácia prvého oddielu karty ORCHIDEA (tabuľka v opise modulu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Generacia {
    /// Rozhodnutie, ktoré generáciu zaviedlo („pôvodná“, „A19“, „H263“).
    pub nazov: &'static str,
    /// Sektorov prvého oddielu (od [`PRVY_OD`]).
    pub prvy_sektorov: u32,
    /// Sektorov na klaster FAT32 prvého oddielu.
    pub na_klaster: u8,
}

impl Generacia {
    /// Prvý sektor za prvým oddielom zarovnaný na 4 MiB – tam začína druhý oddiel ([`novy_oddiel`]).
    pub const fn druhy_od(&self) -> u32 {
        (PRVY_OD + self.prvy_sektorov).div_ceil(ZAROVNANIE as u32) * ZAROVNANIE as u32
    }
}

/// Generácie prvého oddielu od najstaršej; staré karty sa nemenia a všetko tu pracuje s každou z nich (druhý oddiel
/// sa vždy počíta z tabuľky MBR).
pub const GENERACIE: [Generacia; 3] = [
    Generacia { nazov: "pôvodná", prvy_sektorov: 524_288, na_klaster: 1 },
    Generacia { nazov: "A19", prvy_sektorov: 2_097_152, na_klaster: 8 },
    Generacia { nazov: "H263", prvy_sektorov: 8_388_608, na_klaster: 8 },
];

/// Generácia nových kariet (obraz z CI): H263 – prvý oddiel 4 GiB.
pub const NOVA: Generacia = GENERACIE[2];

/// Generácia podľa dĺžky prvého oddielu (sektory zo záznamu MBR); `None` = iný obraz alebo karta.
pub fn generacia(prvy_sektorov: u32) -> Option<Generacia> {
    GENERACIE.iter().copied().find(|g| g.prvy_sektorov == prvy_sektorov)
}

/// H263: najmenšia karta (bajty) pre generáciu `g` – bez druhého oddielu koniec prvého, s ním ešte aspoň
/// [`NAJMENEJ_SEKTOROV`] (2 GiB) za ním. Nová generácia: 4100 MiB, s druhým oddielom 6148 MiB – obe karta „8 GB“.
pub const fn najmensia_karta(g: &Generacia, s_druhym: bool) -> u64 {
    if s_druhym {
        (g.druhy_od() as u64 + NAJMENEJ_SEKTOROV) * SEKTOR
    } else {
        (PRVY_OD as u64 + g.prvy_sektorov as u64) * SEKTOR
    }
}

/// Je zavádzací sektor zväzok FAT32 s niektorou z našich meniek?
pub fn je_nas_zvazok(s: &[u8; 512]) -> bool {
    &s[82..90] == b"FAT32   " && (&s[71..82] == MENOVKA || &s[71..82] == MENOVKA_KARTY)
}
/// Typ oddielu MBR: FAT32 s adresovaním LBA.
const TYP_FAT32_LBA: u8 = 0x0C;
/// Vyhradené sektory pred tabuľkami FAT (fatgen103: pre FAT32 typicky 32).
const VYHRADENE: u16 = 32;

/// Jeden záznam tabuľky oddielov MBR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Zaznam {
    pub typ: u8,
    pub zaciatok: u32,
    pub dlzka: u32,
}

impl Zaznam {
    fn prazdny(&self) -> bool {
        *self == Zaznam::default()
    }
}

/// Štyri záznamy tabuľky oddielov zo sektora 0 (`None`, ak chýba podpis 0x55AA).
pub fn zaznamy(mbr: &[u8; 512]) -> Option<[Zaznam; 4]> {
    if mbr[510..512] != [0x55, 0xAA] {
        return None;
    }
    let mut v = [Zaznam::default(); 4];
    for (i, z) in v.iter_mut().enumerate() {
        let e = &mbr[446 + 16 * i..462 + 16 * i];
        *z = Zaznam {
            typ: e[4],
            zaciatok: u32::from_le_bytes([e[8], e[9], e[10], e[11]]),
            dlzka: u32::from_le_bytes([e[12], e[13], e[14], e[15]]),
        };
    }
    Some(v)
}

/// Druhý oddiel pre disk so `sektorov` sektormi: za prvým oddielom (zarovnané na 4 MiB) až po koniec karty.
/// Chyba = nič nerobiť (iná tabuľka, druhý oddiel už je, malá karta). S rezervou H434: [`novy_oddiel_s_rezervou`].
pub fn novy_oddiel(mbr: &[u8; 512], sektorov: u64) -> Result<Zaznam, String> {
    novy_oddiel_do(mbr, sektorov, None)
}

/// **H434:** ako [`novy_oddiel`], ale dĺžka podľa [`dlzka_druheho`] (najviac [`STROP_DRUHEHO`], ak súbory nepotrebujú
/// viac – `najmenej` sektorov) a za oddielom ostane nepridelené miesto pre budúci `MEDIA`.
pub fn novy_oddiel_s_rezervou(mbr: &[u8; 512], sektorov: u64, najmenej: u64) -> Result<Zaznam, String> {
    novy_oddiel_do(mbr, sektorov, Some(najmenej))
}

/// Spoločné pre [`novy_oddiel`] (`rezerva = None` – celý zvyšok) a [`novy_oddiel_s_rezervou`].
fn novy_oddiel_do(mbr: &[u8; 512], sektorov: u64, rezerva: Option<u64>) -> Result<Zaznam, String> {
    let z = zaznamy(mbr).ok_or("sektor 0 nemá tabuľku oddielov MBR")?;
    if !matches!(z[0].typ, 0x0B | 0x0C) || z[0].dlzka == 0 {
        return Err(format!("prvý oddiel nie je FAT32 (typ 0x{:02X})", z[0].typ));
    }
    if !z[1..].iter().all(Zaznam::prazdny) {
        return Err("na karte už je ďalší oddiel – nič sa nemení".into());
    }
    let koniec1 = u64::from(z[0].zaciatok) + u64::from(z[0].dlzka);
    let zaciatok = koniec1.div_ceil(ZAROVNANIE) * ZAROVNANIE;
    // MBR adresuje najviac 2^32 sektorov (2 TiB)
    let koniec = (sektorov.min(1 << 32) / ZAROVNANIE) * ZAROVNANIE;
    if koniec <= zaciatok || koniec - zaciatok < NAJMENEJ_SEKTOROV {
        return Err(format!(
            "za prvým oddielom je len {} MiB – druhý oddiel sa nevytvorí",
            (koniec.saturating_sub(zaciatok) * SEKTOR) >> 20
        ));
    }
    let dlzka = rezerva.map_or(koniec - zaciatok, |najmenej| dlzka_druheho(koniec - zaciatok, najmenej));
    Ok(Zaznam { typ: TYP_FAT32_LBA, zaciatok: zaciatok as u32, dlzka: dlzka as u32 })
}

/// Sektor 0 s doplneným záznamom č. 2; všetky ostatné bajty ostávajú.
pub fn s_oddielom(mbr: &[u8; 512], z: Zaznam) -> [u8; 512] {
    let mut s = *mbr;
    let e = &mut s[462..478];
    e[0] = 0x00; // nie je zavádzací
    e[1..4].copy_from_slice(&[0xFE, 0xFF, 0xFF]); // CHS mimo rozsah – platí LBA
    e[4] = z.typ;
    e[5..8].copy_from_slice(&[0xFE, 0xFF, 0xFF]);
    e[8..12].copy_from_slice(&z.zaciatok.to_le_bytes());
    e[12..16].copy_from_slice(&z.dlzka.to_le_bytes());
    s
}

/// Rozvrh súborového systému FAT32 (fatgen103).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fat32 {
    /// Sektorov oddielu.
    pub sektorov: u32,
    /// Sektorov na klaster.
    pub na_klaster: u8,
    /// Sektorov jednej tabuľky FAT.
    pub fat_sektorov: u32,
    /// Sektorov pred oddielom (začiatok oddielu na disku).
    pub skryte: u32,
}

impl Fat32 {
    /// Prvý sektor dátovej oblasti (klaster 2 = koreňový priečinok).
    pub fn data(&self) -> u32 {
        u32::from(VYHRADENE) + 2 * self.fat_sektorov
    }
    /// Počet klastrov dátovej oblasti.
    pub fn klastrov(&self) -> u32 {
        (self.sektorov - self.data()) / u32::from(self.na_klaster)
    }
}

/// Rozvrh FAT32 pre oddiel s `sektorov` sektormi od sektora `skryte`. Veľkosť klastra podľa tabuľky fatgen103
/// (do 8 GB 4 KiB, do 16 GB 8 KiB, do 32 GB 16 KiB, nad 32 KiB), veľkosť FAT podľa jej vzorca.
pub fn rozvrh(sektorov: u64, skryte: u32) -> Result<Fat32, String> {
    let sektorov = u32::try_from(sektorov).map_err(|_| "oddiel je väčší ako 2 TiB".to_string())?;
    let na_klaster: u8 = match sektorov {
        0..=532_480 => return Err("oddiel je pre FAT32 príliš malý".into()),
        532_481..=16_777_216 => 8,
        16_777_217..=33_554_432 => 16,
        33_554_433..=67_108_864 => 32,
        _ => 64,
    };
    // fatgen103: TmpVal1 = DskSize – RsvdSecCnt; TmpVal2 = (256 × SecPerClus + NumFATs) / 2 (FAT32)
    let t1 = u64::from(sektorov) - u64::from(VYHRADENE);
    let t2 = (256 * u64::from(na_klaster) + 2) / 2;
    let fat_sektorov = t1.div_ceil(t2) as u32;
    let f = Fat32 { sektorov, na_klaster, fat_sektorov, skryte };
    // FAT32 musí mať aspoň 65 525 klastrov a tabuľka musí pokryť všetky (2 vyhradené záznamy + klastre)
    if f.klastrov() < 65_525 {
        return Err("oddiel je pre FAT32 príliš malý".into());
    }
    debug_assert!((u64::from(f.klastrov()) + 2) * 4 <= u64::from(fat_sektorov) * SEKTOR);
    Ok(f)
}

/// Zavádzací sektor FAT32 (BPB) – bez zavádzacieho kódu (oddiel sa nespúšťa).
pub fn zavadzaci_sektor(f: &Fat32, cislo_zvazku: u32, menovka: &[u8; 11]) -> [u8; 512] {
    let mut s = [0u8; 512];
    s[0..3].copy_from_slice(&[0xEB, 0x58, 0x90]);
    s[3..11].copy_from_slice(b"ORCHIDEA");
    s[11..13].copy_from_slice(&(SEKTOR as u16).to_le_bytes()); // BPB_BytsPerSec
    s[13] = f.na_klaster; // BPB_SecPerClus
    s[14..16].copy_from_slice(&VYHRADENE.to_le_bytes()); // BPB_RsvdSecCnt
    s[16] = 2; // BPB_NumFATs
    // BPB_RootEntCnt = 0, BPB_TotSec16 = 0 (FAT32)
    s[21] = 0xF8; // BPB_Media – pevný disk
    // BPB_FATSz16 = 0
    s[24..26].copy_from_slice(&63u16.to_le_bytes()); // BPB_SecPerTrk (len informačné)
    s[26..28].copy_from_slice(&255u16.to_le_bytes()); // BPB_NumHeads
    s[28..32].copy_from_slice(&f.skryte.to_le_bytes()); // BPB_HiddSec
    s[32..36].copy_from_slice(&f.sektorov.to_le_bytes()); // BPB_TotSec32
    s[36..40].copy_from_slice(&f.fat_sektorov.to_le_bytes()); // BPB_FATSz32
    // BPB_ExtFlags = 0 (zrkadlené FAT), BPB_FSVer = 0
    s[44..48].copy_from_slice(&2u32.to_le_bytes()); // BPB_RootClus
    s[48..50].copy_from_slice(&1u16.to_le_bytes()); // BPB_FSInfo
    s[50..52].copy_from_slice(&6u16.to_le_bytes()); // BPB_BkBootSec
    s[64] = 0x80; // BS_DrvNum
    s[66] = 0x29; // BS_BootSig
    s[67..71].copy_from_slice(&cislo_zvazku.to_le_bytes()); // BS_VolID
    s[71..82].copy_from_slice(menovka); // BS_VolLab
    s[82..90].copy_from_slice(b"FAT32   "); // BS_FilSysType
    s[510] = 0x55;
    s[511] = 0xAA;
    s
}

/// Sektor FSInfo (fatgen103): voľných klastrov = všetky okrem koreňového priečinka, ďalší voľný = 3.
pub fn fsinfo(f: &Fat32) -> [u8; 512] {
    let mut s = [0u8; 512];
    s[0..4].copy_from_slice(&0x4161_5252u32.to_le_bytes());
    s[484..488].copy_from_slice(&0x6141_7272u32.to_le_bytes());
    s[488..492].copy_from_slice(&(f.klastrov() - 1).to_le_bytes());
    s[492..496].copy_from_slice(&3u32.to_le_bytes());
    s[508..512].copy_from_slice(&0xAA55_0000u32.to_le_bytes());
    s
}

/// Zapíše prázdny FAT32 na `disk` od bajtu `posun` (začiatok oddielu): vyhradenú oblasť, obe tabuľky FAT
/// a koreňový priečinok s menovkou. Zapisuje len metadáta (desiatky MB), dátová oblasť ostáva.
pub fn naformatuj<D: Write + Seek>(
    disk: &mut D,
    posun: u64,
    f: &Fat32,
    cislo_zvazku: u32,
    menovka: &[u8; 11],
) -> io::Result<()> {
    let sek = SEKTOR as usize;
    // vyhradená oblasť: 0 zavádzací, 1 FSInfo, 6 záloha zavádzacieho, 7 záloha FSInfo
    let mut vyhradene = vec![0u8; usize::from(VYHRADENE) * sek];
    let (zs, fi) = (zavadzaci_sektor(f, cislo_zvazku, menovka), fsinfo(f));
    for (sektor, obsah) in [(0, &zs), (1, &fi), (6, &zs), (7, &fi)] {
        vyhradene[sektor * sek..(sektor + 1) * sek].copy_from_slice(obsah);
    }
    disk.seek(SeekFrom::Start(posun))?;
    disk.write_all(&vyhradene)?;
    // dve tabuľky FAT: záznam 0 = médium, 1 = koniec reťazca, 2 = koreňový priečinok (koniec reťazca)
    let nuly = vec![0u8; 1 << 20];
    for _ in 0..2 {
        let mut zvysok = u64::from(f.fat_sektorov) * SEKTOR;
        let mut prvy = [0u8; 512];
        prvy[0..12]
            .copy_from_slice(&[0xF8, 0xFF, 0xFF, 0x0F, 0xFF, 0xFF, 0xFF, 0x0F, 0xFF, 0xFF, 0xFF, 0x0F]);
        disk.write_all(&prvy)?;
        zvysok -= SEKTOR;
        while zvysok > 0 {
            let n = zvysok.min(nuly.len() as u64) as usize;
            disk.write_all(&nuly[..n])?;
            zvysok -= n as u64;
        }
    }
    // koreňový priečinok (klaster 2): prvý záznam = menovka zväzku, zvyšok prázdny
    let mut koren = vec![0u8; usize::from(f.na_klaster) * sek];
    koren[0..11].copy_from_slice(menovka);
    koren[11] = 0x08; // ATTR_VOLUME_ID
    disk.write_all(&koren)?;
    disk.flush()
}

/// Prečíta sektor `n` disku.
pub fn citaj_sektor<D: Read + Seek>(disk: &mut D, n: u64) -> io::Result<[u8; 512]> {
    let mut s = [0u8; 512];
    disk.seek(SeekFrom::Start(n * SEKTOR))?;
    disk.read_exact(&mut s)?;
    Ok(s)
}

/// Celý postup na otvorenom disku (bez ohlásenia jadru): rozvrh, FAT32 do nepridelenej oblasti, potom záznam
/// v MBR a overenie čítaním. Vráti nový záznam. `sektorov` = veľkosť disku v sektoroch.
pub fn vytvor<D: Read + Write + Seek>(
    disk: &mut D,
    sektorov: u64,
    cislo_zvazku: u32,
    menovka: &[u8; 11],
    synchronizuj: &mut dyn FnMut(&mut D) -> io::Result<()>,
) -> Result<Zaznam, String> {
    vytvor_s(disk, sektorov, cislo_zvazku, menovka, &mut |_, _| Ok(()), synchronizuj)
}

/// Ako [`vytvor`], ale `pred_tabulkou` dostane naformátovaný oddiel **skôr, než sa zapíše záznam do tabuľky
/// oddielov** – súbory (napr. hybridný obraz, R278) sa tak zapíšu, kým oddiel nikto nevidí: Windows ho nepripojí
/// a nič doň nezapíše skôr (29. 11. 2026: karta s prázdnym druhým oddielom, len System Volume Information).
/// **H182:** keď `pred_tabulkou` vráti chybu (súbory sa nezapísali celé), záznam do tabuľky sa **nezapíše** – na
/// karte neostane oddiel s neúplným obsahom (napr. hybrid, ktorého dlaždicu by KLÍČ ukázal); chyba povie, že
/// kartu treba zapísať znova.
///
/// **H434:** oddiel karty `ORCHIDEA` ([`s_rezervou`]) má najviac [`STROP_DRUHEHO`] a za ním ostane nepridelené
/// miesto pre budúci `MEDIA`; server zberača (`MERANIA`) dostane celý zvyšok ako doteraz.
pub fn vytvor_s<D: Read + Write + Seek>(
    disk: &mut D,
    sektorov: u64,
    cislo_zvazku: u32,
    menovka: &[u8; 11],
    pred_tabulkou: &mut dyn FnMut(&mut D, &Zaznam) -> Result<(), String>,
    synchronizuj: &mut dyn FnMut(&mut D) -> io::Result<()>,
) -> Result<Zaznam, String> {
    vytvor_najmenej(disk, sektorov, 0, cislo_zvazku, menovka, pred_tabulkou, synchronizuj)
}

/// **H434:** ako [`vytvor_s`], ale súbory, ktoré `pred_tabulkou` zapíše, potrebujú `najmenej` sektorov
/// ([`sektorov_pre_subory`]) – oddiel s rezervou bude aspoň taký (Zapisovač so zálohou starej karty H263).
pub fn vytvor_najmenej<D: Read + Write + Seek>(
    disk: &mut D,
    sektorov: u64,
    najmenej: u64,
    cislo_zvazku: u32,
    menovka: &[u8; 11],
    pred_tabulkou: &mut dyn FnMut(&mut D, &Zaznam) -> Result<(), String>,
    synchronizuj: &mut dyn FnMut(&mut D) -> io::Result<()>,
) -> Result<Zaznam, String> {
    let mbr = citaj_sektor(disk, 0).map_err(|e| format!("čítanie sektora 0: {e}"))?;
    let z = if s_rezervou(menovka) {
        novy_oddiel_s_rezervou(&mbr, sektorov, najmenej)?
    } else {
        novy_oddiel(&mbr, sektorov)?
    };
    let f = rozvrh(u64::from(z.dlzka), z.zaciatok)?;
    naformatuj(disk, u64::from(z.zaciatok) * SEKTOR, &f, cislo_zvazku, menovka)
        .and_then(|()| synchronizuj(disk))
        .map_err(|e| format!("zápis FAT32: {e}"))?;
    pred_tabulkou(disk, &z)
        .map_err(|e| format!("{e} – druhý oddiel sa do tabuľky nezapísal, kartu zapíšte znova"))?;
    synchronizuj(disk).map_err(|e| format!("zápis súborov: {e}"))?;
    // sektor 0 sa znova prečíta tesne pred zápisom – zapíše sa len doplnený záznam
    let mbr2 = citaj_sektor(disk, 0).map_err(|e| format!("čítanie sektora 0: {e}"))?;
    if mbr2 != mbr {
        return Err("sektor 0 sa medzitým zmenil – nič sa nezapísalo".into());
    }
    let novy = s_oddielom(&mbr, z);
    disk.seek(SeekFrom::Start(0))
        .and_then(|_| disk.write_all(&novy))
        .and_then(|()| disk.flush())
        .and_then(|()| synchronizuj(disk))
        .map_err(|e| format!("zápis tabuľky oddielov: {e}"))?;
    let precitane = citaj_sektor(disk, 0).map_err(|e| format!("overenie tabuľky: {e}"))?;
    if precitane != novy {
        return Err("tabuľka oddielov sa po zápise nezhoduje".into());
    }
    Ok(z)
}

/// Meno druhého oddielu disku (`mmcblk0` → `mmcblk0p2`, `sda` → `sda2`).
pub fn meno_oddielu(disk: &str, cislo: u32) -> String {
    if disk.ends_with(|c: char| c.is_ascii_digit()) {
        format!("{disk}p{cislo}")
    } else {
        format!("{disk}{cislo}")
    }
}

// ---------------------------------------------------------------- R278: súbory na čerstvý druhý oddiel

/// Súbor, ktorý sa má zapísať na druhý oddiel (cesta s `/`, napr. `HYBRID/debian13-arm64.sqfs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuborNaOddiel {
    pub cesta: String,
    pub dlzka: u64,
    /// H263: dátum a čas zmeny vo formáte FAT (dátum, čas) – napr. zo zálohy starej karty; `None` = čas zápisu.
    pub cas: Option<(u16, u16)>,
}

/// FAT32: najviac 65 536 záznamov (32 B) v jednom priečinku (fatgen103 – „FAT Directory Structure“).
const NAJVIAC_ZAZNAMOV_PRIECINKA: u64 = 65_536;

/// Zápis po celých sektoroch od posunu `poz` (Zapisovač vo Windows zapisuje disk len po sektoroch): zbiera do
/// vyrovnávacej pamäte 1 MiB, na konci doplní posledný sektor nulami.
struct PoSektoroch<'a, D: Write + Seek> {
    disk: &'a mut D,
    poz: u64,
    buf: Vec<u8>,
    zapisane: u64,
}

impl<D: Write + Seek> PoSektoroch<'_, D> {
    fn vyprazdni(&mut self, koniec: bool) -> io::Result<()> {
        let mut n = self.buf.len() / SEKTOR as usize * SEKTOR as usize;
        if koniec && n < self.buf.len() {
            self.buf.resize(self.buf.len().div_ceil(SEKTOR as usize) * SEKTOR as usize, 0);
            n = self.buf.len();
        }
        // po kusoch najviac 4 MiB (súbor „uložený“ v ZIP-e príde naraz celý – jeden zápis by mal stovky MB)
        for kus in self.buf[..n].chunks(4 << 20) {
            self.disk.seek(SeekFrom::Start(self.poz))?;
            self.disk.write_all(kus)?;
            self.poz += kus.len() as u64;
        }
        self.buf.drain(..n);
        Ok(())
    }
}

impl<D: Write + Seek> Write for PoSektoroch<'_, D> {
    fn write(&mut self, d: &[u8]) -> io::Result<usize> {
        self.buf.extend_from_slice(d);
        self.zapisane += d.len() as u64;
        if self.buf.len() >= 1 << 20 {
            self.vyprazdni(false)?;
        }
        Ok(d.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Je meno platné krátke meno 8.3 (veľké písmená ASCII, bez dlhého mena)?
fn je_kratke(meno: &str) -> bool {
    let (z, p) = meno.rsplit_once('.').unwrap_or((meno, ""));
    let ok = |t: &str, n: usize| {
        t.len() <= n
            && t.bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b"$%'-_@~`!(){}^#&".contains(&b))
    };
    !z.is_empty() && ok(z, 8) && ok(p, 3) && meno.matches('.').count() <= 1
}

/// Krátke meno 8.3 (11 bajtov) – presné, ak meno je platné 8.3, inak `ZÁKLAD~N.PRÍ` jedinečné v priečinku.
fn kratke_meno(meno: &str, pouzite: &[[u8; 11]]) -> [u8; 11] {
    let mut m = [b' '; 11];
    if je_kratke(meno) {
        let (z, p) = meno.rsplit_once('.').unwrap_or((meno, ""));
        m[..z.len()].copy_from_slice(z.as_bytes());
        m[8..8 + p.len()].copy_from_slice(p.as_bytes());
        return m;
    }
    let cisty = |t: &str| -> Vec<u8> {
        t.chars()
            .filter(|c| !matches!(c, ' ' | '.'))
            .map(|c| {
                let c = c.to_ascii_uppercase();
                if c.is_ascii_alphanumeric() || "$%'-_@~`!(){}^#&".contains(c) { c as u8 } else { b'_' }
            })
            .collect()
    };
    let (z, p) = match meno.rsplit_once('.') {
        Some((z, p)) if !z.is_empty() => (z, p),
        _ => (meno, ""),
    };
    let (z, p) = (cisty(z), cisty(p));
    for n in 1..1_000_000u32 {
        let pripona = format!("~{n}");
        let zaklad = z.len().min(8 - pripona.len());
        let mut k = [b' '; 11];
        k[..zaklad].copy_from_slice(&z[..zaklad]);
        k[zaklad..zaklad + pripona.len()].copy_from_slice(pripona.as_bytes());
        let pn = p.len().min(3);
        k[8..8 + pn].copy_from_slice(&p[..pn]);
        if !pouzite.contains(&k) {
            return k;
        }
    }
    m
}

/// Kontrolný súčet krátkeho mena pre dlhé meno (fatgen103).
pub(crate) fn sucet_mena(m: &[u8; 11]) -> u8 {
    m.iter().fold(0u8, |s, &c| s.rotate_right(1).wrapping_add(c))
}

/// Záznamy priečinka pre jednu položku: dlhé meno (VFAT, UTF-16, od posledného kúsku) + krátky záznam.
fn zaznamy_polozky(
    meno: &str,
    kratke: [u8; 11],
    priecinok: bool,
    klaster: u32,
    dlzka: u32,
    cas: (u16, u16),
) -> Vec<[u8; 32]> {
    let mut v = Vec::new();
    if !je_kratke(meno) {
        let u: Vec<u16> = meno.encode_utf16().collect();
        let kusov = u.len().div_ceil(13);
        let sucet = sucet_mena(&kratke);
        for k in (0..kusov).rev() {
            let mut e = [0u8; 32];
            e[0] = (k + 1) as u8 | if k + 1 == kusov { 0x40 } else { 0 };
            e[11] = 0x0F;
            e[13] = sucet;
            let znak = |i: usize| -> u16 {
                let j = k * 13 + i;
                match j.cmp(&u.len()) {
                    std::cmp::Ordering::Less => u[j],
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 0xFFFF,
                }
            };
            for (i, pos) in [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30].into_iter().enumerate() {
                e[pos..pos + 2].copy_from_slice(&znak(i).to_le_bytes());
            }
            v.push(e);
        }
    }
    let mut e = [0u8; 32];
    e[..11].copy_from_slice(&kratke);
    e[11] = if priecinok { 0x10 } else { 0x20 };
    for pos in [14, 22] {
        e[pos..pos + 2].copy_from_slice(&cas.1.to_le_bytes());
        e[pos + 2..pos + 4].copy_from_slice(&cas.0.to_le_bytes());
    }
    e[18..20].copy_from_slice(&cas.0.to_le_bytes());
    e[20..22].copy_from_slice(&((klaster >> 16) as u16).to_le_bytes());
    e[26..28].copy_from_slice(&(klaster as u16).to_le_bytes());
    e[28..32].copy_from_slice(&dlzka.to_le_bytes());
    v.push(e);
    v
}

/// Dátum a čas FAT (miestny čas SEČ/SELČ) zo sekúnd od 1970.
fn dos_cas(unix_s: i64) -> (u16, u16) {
    let (r, m, d, h, mi) = crate::cas::miestny(unix_s);
    let datum = (((r - 1980).clamp(0, 127) as u16) << 9) | ((m as u16) << 5) | d as u16;
    (datum, ((h as u16) << 11) | ((mi as u16) << 5))
}

/// Zapíše `b` od posunu `kde` po kusoch najviac 1 MiB (Zapisovač vo Windows zapisuje disk najviac 4 MiB naraz).
fn zapis_po_kusoch<D: Write + Seek>(disk: &mut D, kde: u64, b: &[u8]) -> io::Result<()> {
    for (i, kus) in b.chunks(1 << 20).enumerate() {
        disk.seek(SeekFrom::Start(kde + ((i as u64) << 20)))?;
        disk.write_all(kus)?;
    }
    Ok(())
}

/// Prečíta `n` bajtov od posunu `kde` po kusoch najviac 1 MiB.
fn citaj_po_kusoch<D: Read + Seek>(disk: &mut D, kde: u64, n: usize) -> io::Result<Vec<u8>> {
    let mut b = vec![0u8; n];
    for (i, kus) in b.chunks_mut(1 << 20).enumerate() {
        disk.seek(SeekFrom::Start(kde + ((i as u64) << 20)))?;
        disk.read_exact(kus)?;
    }
    Ok(b)
}

/// Počet 32-bajtových záznamov položky `meno` v priečinku (dlhé meno VFAT po 13 znakoch + krátky záznam).
fn zaznamov_polozky(meno: &str) -> u64 {
    if je_kratke(meno) { 1 } else { meno.encode_utf16().count().div_ceil(13) as u64 + 1 }
}

/// R278: zapíše `subory` na **čerstvo vytvorený** druhý oddiel ([`vytvor`] – koreňový priečinok len s menovkou):
/// priečinky (H263: aj viac klastrov – zo zálohy karty ich môže byť veľa), súbory súvislo za sebou, reťaze v oboch
/// FAT, dlhé mená VFAT, FSInfo. Priečinky sa porovnávajú bez ohľadu na veľkosť písmen (FAT ich nerozlišuje – platí
/// prvý zápis mena); súbor dvakrát v zozname je chyba. Obsah `i`-teho súboru zapíše `obsah(i, zapisovac)` (presne
/// `dlzka` bajtov). Disk sa zapisuje po celých sektoroch a kusoch najviac 4 MiB. Priečinky, obe FAT a FSInfo sa po
/// zápise prečítajú späť a porovnajú. Vráti posun začiatku každého súboru na disku v bajtoch (súvislé údaje; prázdny
/// súbor 0).
pub fn zapis_subory<D: Read + Write + Seek>(
    disk: &mut D,
    z: &Zaznam,
    unix_s: i64,
    subory: &[SuborNaOddiel],
    obsah: &mut dyn FnMut(usize, &mut dyn Write) -> io::Result<()>,
) -> Result<Vec<u64>, String> {
    use std::collections::{HashMap, HashSet};
    let f = rozvrh(u64::from(z.dlzka), z.zaciatok)?;
    let zaklad = u64::from(z.zaciatok) * SEKTOR;
    let klaster_b = u64::from(f.na_klaster) * SEKTOR;
    let data = zaklad + u64::from(f.data()) * SEKTOR;
    let posun = |k: u32| data + u64::from(k - 2) * klaster_b;
    // priečinky (všetky predpony ciest, bez ohľadu na veľkosť písmen) a cesty súborov s menami priečinkov z nich
    let mut kanon: HashMap<String, String> = HashMap::new();
    let mut priecinky: Vec<String> = Vec::new();
    let mut cesty: Vec<String> = Vec::with_capacity(subory.len());
    let mut videne: HashSet<String> = HashSet::new();
    for s in subory {
        let casti: Vec<&str> = s.cesta.split('/').collect();
        if casti.iter().any(|c| c.is_empty() || *c == "." || *c == "..") {
            return Err(format!("nebezpečná cesta: {}", s.cesta));
        }
        let mut cesta = String::new();
        for (n, c) in casti.iter().enumerate() {
            let kandidat = if cesta.is_empty() { (*c).to_string() } else { format!("{cesta}/{c}") };
            if n + 1 == casti.len() {
                cesta = kandidat;
            } else {
                cesta = kanon
                    .entry(kandidat.to_lowercase())
                    .or_insert_with(|| {
                        priecinky.push(kandidat.clone());
                        kandidat
                    })
                    .clone();
            }
        }
        if !videne.insert(cesta.to_lowercase()) {
            return Err(format!("súbor je v zozname dvakrát: {}", s.cesta));
        }
        cesty.push(cesta);
    }
    if let Some(c) = cesty.iter().find(|c| kanon.contains_key(&c.to_lowercase())) {
        return Err(format!("súbor a priečinok s tým istým menom: {c}"));
    }
    priecinky.sort();
    let rodic = |cesta: &str| cesta.rsplit_once('/').map_or(String::new(), |(r, _)| r.to_string());
    let meno = |cesta: &str| cesta.rsplit('/').next().unwrap_or(cesta).to_string();
    // deti každého priečinka ("" = koreň): (meno, priečinok?, index)
    let mut deti: HashMap<String, Vec<(String, bool, usize)>> = HashMap::new();
    for (i, p) in priecinky.iter().enumerate() {
        deti.entry(rodic(p)).or_default().push((meno(p), true, i));
    }
    for (i, c) in cesty.iter().enumerate() {
        deti.entry(rodic(c)).or_default().push((meno(c), false, i));
    }
    // klastrov priečinka podľa počtu záznamov (koreň: menovka; podpriečinok: „.“ a „..“)
    let klastrov_priecinka = |kde: &str| -> Result<u32, String> {
        let n = if kde.is_empty() { 1 } else { 2 }
            + deti.get(kde).map_or(0, |v| v.iter().map(|(m, _, _)| zaznamov_polozky(m)).sum::<u64>());
        if n > NAJVIAC_ZAZNAMOV_PRIECINKA {
            return Err(format!(
                "priečinok „{kde}“ má priveľa položiek ({n} záznamov, FAT32 najviac 65 536)"
            ));
        }
        Ok((n * 32).div_ceil(klaster_b).max(1) as u32)
    };
    // pridelenie klastrov: koreň (klaster 2 a ďalšie), priečinky, súbory – každé súvislo
    let mut dalsi: u64 = 3;
    let nezmestia = || "súbory sa na druhý oddiel nezmestia".to_string();
    let pridel = |dalsi: &mut u64, n: u64| -> Result<u32, String> {
        let k0 = *dalsi;
        *dalsi += n;
        if *dalsi - 2 > u64::from(f.klastrov()) {
            return Err(nezmestia());
        }
        Ok(k0 as u32)
    };
    let mut klastre_korena = vec![2u32];
    let n = klastrov_priecinka("")? - 1;
    let k0 = pridel(&mut dalsi, u64::from(n))?;
    klastre_korena.extend(k0..k0 + n);
    let mut klastre_priecinkov: Vec<Vec<u32>> = Vec::with_capacity(priecinky.len());
    for p in &priecinky {
        let n = klastrov_priecinka(p)?;
        let k0 = pridel(&mut dalsi, u64::from(n))?;
        klastre_priecinkov.push((k0..k0 + n).collect());
    }
    let mut klaster_suboru = Vec::with_capacity(subory.len());
    for s in subory {
        if s.dlzka > u64::from(u32::MAX) {
            return Err(format!("{}: súbor nad 4 GiB sa na FAT32 nezmestí", s.cesta));
        }
        let n = s.dlzka.div_ceil(klaster_b);
        klaster_suboru.push(if n == 0 { 0 } else { pridel(&mut dalsi, n)? });
    }
    let dalsi = dalsi as u32;
    // obsah súborov
    let mut posuny = vec![0u64; subory.len()];
    let mut na_kontrolu: Vec<(u64, Vec<u8>)> = Vec::new();
    for (i, s) in subory.iter().enumerate() {
        if s.dlzka == 0 {
            continue;
        }
        let mut w =
            PoSektoroch { disk: &mut *disk, poz: posun(klaster_suboru[i]), buf: Vec::new(), zapisane: 0 };
        obsah(i, &mut w).map_err(|e| format!("{}: {e}", s.cesta))?;
        if w.zapisane != s.dlzka {
            return Err(format!("{}: zapísaných {} B z {}", s.cesta, w.zapisane, s.dlzka));
        }
        w.vyprazdni(true).map_err(|e| format!("{}: {e}", s.cesta))?;
        posuny[i] = posun(klaster_suboru[i]);
    }
    // tabuľky FAT: 0 médium, 1 koniec, priečinky (aj koreň) a súbory reťaze
    let mut fat = vec![0u32; dalsi as usize];
    fat[0] = 0x0FFF_FFF8;
    fat[1] = 0x0FFF_FFFF;
    let retaz = |fat: &mut Vec<u32>, k: &[u32]| {
        for (j, &x) in k.iter().enumerate() {
            fat[x as usize] = k.get(j + 1).copied().unwrap_or(0x0FFF_FFFF);
        }
    };
    retaz(&mut fat, &klastre_korena);
    for k in &klastre_priecinkov {
        retaz(&mut fat, k);
    }
    for (i, s) in subory.iter().enumerate() {
        let (k0, n) = (klaster_suboru[i], s.dlzka.div_ceil(klaster_b) as u32);
        for k in k0..k0 + n {
            fat[k as usize] = if k + 1 == k0 + n { 0x0FFF_FFFF } else { k + 1 };
        }
    }
    let mut fat_b: Vec<u8> = fat.iter().flat_map(|x| x.to_le_bytes()).collect();
    fat_b.resize(fat_b.len().div_ceil(SEKTOR as usize) * SEKTOR as usize, 0);
    let fat1 = zaklad + u64::from(VYHRADENE) * SEKTOR;
    for t in [fat1, fat1 + u64::from(f.fat_sektorov) * SEKTOR] {
        zapis_po_kusoch(disk, t, &fat_b).map_err(|e| format!("FAT: {e}"))?;
        na_kontrolu.push((t, fat_b.clone()));
    }
    // priečinky: koreň (menovka) a podpriečinky
    let cas = dos_cas(unix_s);
    let menovka = f_menovka(disk, zaklad)?;
    let prvy_klaster = |kde: &str| -> u32 {
        if kde.is_empty() {
            0 // „..“ do koreňa má podľa fatgen103 klaster 0
        } else {
            priecinky.binary_search(&kde.to_string()).map_or(0, |i| klastre_priecinkov[i][0])
        }
    };
    for (kde, klastre) in std::iter::once((String::new(), &klastre_korena))
        .chain(priecinky.iter().cloned().zip(klastre_priecinkov.iter()))
    {
        let mut zaznamy: Vec<[u8; 32]> = Vec::new();
        let mut pouzite: Vec<[u8; 11]> = Vec::new();
        if kde.is_empty() {
            let mut e = [0u8; 32];
            e[..11].copy_from_slice(&menovka);
            e[11] = 0x08;
            zaznamy.push(e);
        } else {
            for (m, k) in [(*b".          ", klastre[0]), (*b"..         ", prvy_klaster(&rodic(&kde)))] {
                let mut e = zaznamy_polozky(".", m, true, k, 0, cas).pop().unwrap_or([0; 32]);
                e[..11].copy_from_slice(&m);
                zaznamy.push(e);
            }
        }
        let mut polozky: Vec<(String, bool, usize)> = deti.get(&kde).cloned().unwrap_or_default();
        // priečinky pred súbormi, v rámci nich poradie zoznamu (stále rovnaké krátke mená)
        polozky.sort_by_key(|(_, p, i)| (!*p, *i));
        for (m, je_p, i) in polozky {
            let kratke = kratke_meno(&m, &pouzite);
            pouzite.push(kratke);
            let (k, d, c) = if je_p {
                (klastre_priecinkov[i][0], 0, cas)
            } else {
                (klaster_suboru[i], subory[i].dlzka as u32, subory[i].cas.unwrap_or(cas))
            };
            zaznamy.extend(zaznamy_polozky(&m, kratke, je_p, k, d, c));
        }
        let mut b: Vec<u8> = zaznamy.iter().flatten().copied().collect();
        b.resize(klastre.len() * klaster_b as usize, 0);
        // klastre priečinka sú súvislé
        zapis_po_kusoch(disk, posun(klastre[0]), &b).map_err(|e| format!("priečinok: {e}"))?;
        na_kontrolu.push((posun(klastre[0]), b));
    }
    // FSInfo: voľné klastre a ďalší voľný
    let mut fi = fsinfo(&f);
    fi[488..492].copy_from_slice(&(f.klastrov() - (dalsi - 2)).to_le_bytes());
    fi[492..496].copy_from_slice(&dalsi.to_le_bytes());
    for s in [1u64, 7] {
        disk.seek(SeekFrom::Start(zaklad + s * SEKTOR))
            .and_then(|_| disk.write_all(&fi))
            .map_err(|e| format!("FSInfo: {e}"))?;
        na_kontrolu.push((zaklad + s * SEKTOR, fi.to_vec()));
    }
    disk.flush().map_err(|e| e.to_string())?;
    // kontrola čítaním: tabuľky FAT, priečinky a FSInfo musia byť na disku presne tak, ako sa zapísali
    for (kde, ocakavane) in &na_kontrolu {
        let b = citaj_po_kusoch(disk, *kde, ocakavane.len()).map_err(|e| format!("kontrola čítaním: {e}"))?;
        if b != *ocakavane {
            return Err(format!("kontrola čítaním: na {} MiB je iný obsah, než sa zapísal", kde >> 20));
        }
    }
    Ok(posuny)
}

// ---------------------------------------------------------------- H182: súbor v koreni existujúceho oddielu FAT32

/// Čítanie po celých sektoroch od posunu `kde` (Zapisovač vo Windows číta disk len po sektoroch, najviac 4 MiB naraz –
/// H263: tabuľka FAT prvého oddielu 4 GiB má ~4 MiB, preto po kusoch 1 MiB).
fn citaj_b<D: Read + Seek>(disk: &mut D, kde: u64, n: u64) -> Result<Vec<u8>, String> {
    citaj_po_kusoch(disk, kde, n as usize).map_err(|e| e.to_string())
}

/// Zápis po celých sektoroch od posunu `kde` (po kusoch 1 MiB).
fn zapis_b<D: Write + Seek>(disk: &mut D, kde: u64, b: &[u8]) -> Result<(), String> {
    zapis_po_kusoch(disk, kde, b).map_err(|e| e.to_string())
}

/// Položka koreňového priečinka nájdená podľa mena: rozsah záznamov (dlhé meno + krátky) a prvý klaster.
struct NajdenaPolozka {
    od: usize,
    po: usize,
    klaster: u32,
}

/// Položka s menom `meno` (bez ohľadu na veľkosť písmen – dlhé meno VFAT alebo krátke 8.3) v obsahu priečinka;
/// priečinky a menovka sa preskočia. Vráti aj všetky krátke mená (na nové jedinečné krátke meno).
fn najdi_v_priecinku(obsah: &[u8], meno: &str) -> (Option<NajdenaPolozka>, Vec<[u8; 11]>) {
    let mut kratke_mena = Vec::new();
    let mut najdena = None;
    let (mut dlhe, mut od): (Vec<u16>, Option<usize>) = (Vec::new(), None);
    // (poradie posledného kúska, kontrolný súčet krátkeho mena) rozpísaného dlhého mena
    let mut lfn: Option<(u8, u8)> = None;
    for (i, e) in obsah.chunks_exact(32).enumerate() {
        match e[0] {
            0 => break,
            0xE5 => {
                (dlhe, od, lfn) = (Vec::new(), None, None);
                continue;
            }
            _ => {}
        }
        if e[11] & 0x3F == 0x0F {
            let kus: Vec<u16> = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30]
                .iter()
                .map(|&p| u16::from_le_bytes([e[p], e[p + 1]]))
                .take_while(|&c| c != 0 && c != 0xFFFF)
                .collect();
            let poradie = e[0] & 0x1F;
            if e[0] & 0x40 != 0 {
                // prvý (posledný kúsok mena) – nové dlhé meno s očakávaným poradím a súčtom
                (dlhe, od, lfn) = (kus, Some(i), Some((poradie, e[13])));
            } else if lfn.is_some_and(|(p, sucet)| p == poradie + 1 && sucet == e[13]) {
                let mut k = kus;
                k.extend(dlhe);
                dlhe = k;
                lfn = Some((poradie, e[13]));
            } else {
                // osirotený kúsok (iné poradie alebo súčet) – dlhé meno neplatí
                (dlhe, od, lfn) = (Vec::new(), None, None);
            }
            continue;
        }
        let mut k = [0u8; 11];
        k.copy_from_slice(&e[..11]);
        kratke_mena.push(k);
        // fatgen103: dlhé meno patrí krátkemu, len keď je celé (posledný kúsok má poradie 1) a súčet sedí
        let platne = lfn.is_some_and(|(p, sucet)| p == 1 && sucet == sucet_mena(&k));
        let dlhe_meno = if platne { String::from_utf16_lossy(&dlhe) } else { String::new() };
        let zaciatok = if platne { od.unwrap_or(i) } else { i };
        (dlhe, od, lfn) = (Vec::new(), None, None);
        if e[11] & 0x18 != 0 || najdena.is_some() {
            continue;
        }
        let kratke = {
            let z = String::from_utf8_lossy(&e[..8]).trim_end().to_string();
            let p = String::from_utf8_lossy(&e[8..11]).trim_end().to_string();
            if p.is_empty() { z } else { format!("{z}.{p}") }
        };
        if dlhe_meno.eq_ignore_ascii_case(meno) || kratke.eq_ignore_ascii_case(meno) {
            let klaster = (u32::from(u16::from_le_bytes([e[20], e[21]])) << 16)
                | u32::from(u16::from_le_bytes([e[26], e[27]]));
            najdena = Some(NajdenaPolozka { od: zaciatok, po: i + 1, klaster });
        }
    }
    (najdena, kratke_mena)
}

/// **H182 – súbor v koreni existujúceho oddielu FAT32** (napr. `HYBRID.TXT` alebo `API-TOKENY.TXT` na prvom oddiele
/// obrazu či karty – nie pripojeného, priamo na disku) podľa fatgen103: `obsah` = `Some` súbor pridá alebo nahradí
/// (starý sa zmaže a jeho klastre uvoľnia), `None` ho zmaže (nič, keď nie je). Nové klastre sú **prvé voľné**
/// (v skrátenom obraze A19 ostávajú v jeho použitej časti, ak je tam miesto), dlhé meno VFAT, keď meno nie je 8.3;
/// zmenia sa len sektory tabuliek FAT (všetky kópie), priečinka a FSInfo (presný počet voľných klastrov). Disk sa
/// číta aj zapisuje po celých sektoroch; potom sa súbor prečíta späť cez tabuľku FAT a porovná. `zaklad` = začiatok
/// oddielu v bajtoch. Vráti počet klastrov súboru.
pub fn zapis_do_korena<D: Read + Write + Seek>(
    disk: &mut D,
    zaklad: u64,
    meno: &str,
    obsah: Option<&[u8]>,
    unix_s: i64,
) -> Result<usize, String> {
    use crate::kontrola_fat::Geometria;
    if !zaklad.is_multiple_of(SEKTOR) || meno.is_empty() || meno.contains(['/', '\\']) {
        return Err("zlý začiatok oddielu alebo meno súboru".into());
    }
    let bs = citaj_sektor(disk, zaklad / SEKTOR).map_err(|e| format!("zavádzací sektor: {e}"))?;
    let g = Geometria::zo_sektora(&bs).map_err(|e| e.to_string())?;
    if g.typ != "FAT32" || g.bajtov != SEKTOR || !g.zrkadlenie || !g.platny(g.koren_klaster) {
        return Err("oddiel nie je FAT32 so sektorom 512 B a zrkadlenými tabuľkami FAT".into());
    }
    let fat_b = g.fat_b();
    if fat_b > crate::kontrola_fat::NAJVIAC_FAT_B {
        return Err("tabuľka FAT je priveľká".into());
    }
    let stara_fat = citaj_b(disk, zaklad + g.fat_od(0), fat_b).map_err(|e| format!("FAT: {e}"))?;
    let mut fat = stara_fat.clone();
    let hodnota = |fat: &[u8], k: u64| {
        u32::from_le_bytes(fat[k as usize * 4..k as usize * 4 + 4].try_into().unwrap_or([0; 4]))
    };
    let nastav = |fat: &mut [u8], k: u64, v: u32| {
        let i = k as usize * 4;
        let stare = u32::from_le_bytes(fat[i..i + 4].try_into().unwrap_or([0; 4]));
        fat[i..i + 4].copy_from_slice(&((stare & 0xF000_0000) | (v & 0x0FFF_FFFF)).to_le_bytes());
    };
    let retaz = |fat: &[u8], k0: u64| -> Result<Vec<u64>, String> {
        let mut v = Vec::new();
        let mut k = k0;
        while g.platny(k) {
            if v.len() as u64 > g.klastrov {
                return Err("reťaz klastrov je zacyklená".into());
            }
            v.push(k);
            k = u64::from(hodnota(fat, k) & 0x0FFF_FFFF);
        }
        Ok(v)
    };
    // koreňový priečinok celý (všetky jeho klastre)
    let mut klastre_korena = retaz(&fat, g.koren_klaster)?;
    let kb = g.klaster_b();
    let mut priecinok = Vec::new();
    for &k in &klastre_korena {
        priecinok.extend(citaj_b(disk, zaklad + g.klaster_od(k), kb).map_err(|e| format!("priečinok: {e}"))?);
    }
    let povodny_priecinok = priecinok.clone();
    let (najdena, mut kratke_mena) = najdi_v_priecinku(&priecinok, meno);
    if let Some(n) = &najdena {
        for e in priecinok[n.od * 32..n.po * 32].chunks_exact_mut(32) {
            e[0] = 0xE5;
        }
        for k in retaz(&fat, u64::from(n.klaster))? {
            nastav(&mut fat, k, 0);
        }
        kratke_mena.retain(|k| priecinok.chunks_exact(32).any(|e| e[0] != 0xE5 && e[..11] == k[..]));
    }
    let mut klastre_suboru = Vec::new();
    if let Some(obsah) = obsah {
        // prvé voľné klastre
        let treba = (obsah.len() as u64).div_ceil(kb);
        let mut k = 2;
        while (klastre_suboru.len() as u64) < treba {
            if !g.platny(k) {
                return Err("na oddiele nie je miesto na súbor".into());
            }
            if hodnota(&fat, k) & 0x0FFF_FFFF == 0 {
                klastre_suboru.push(k);
            }
            k += 1;
        }
        for (i, &k) in klastre_suboru.iter().enumerate() {
            let dalsi = klastre_suboru.get(i + 1).map_or(0x0FFF_FFFF, |&n| n as u32);
            nastav(&mut fat, k, dalsi);
        }
        // záznamy priečinka: dlhé meno + krátky záznam na prvé voľné miesto (0xE5 alebo za koncom)
        let kratke = if je_kratke(meno) { kratke_meno(meno, &[]) } else { kratke_meno(meno, &kratke_mena) };
        let prvy = klastre_suboru.first().map_or(0, |&k| k as u32);
        let dlzka = u32::try_from(obsah.len()).map_err(|_| "súbor je priveľký".to_string())?;
        let zaznamy = zaznamy_polozky(meno, kratke, false, prvy, dlzka, dos_cas(unix_s));
        let n = zaznamy.len();
        let volne = |p: &[u8], i: usize| p.get(i * 32).is_none_or(|&b| b == 0 || b == 0xE5);
        let mut kde = None;
        let mut i = 0;
        while kde.is_none() {
            if (i..i + n).all(|j| volne(&priecinok, j)) {
                kde = Some(i);
            }
            i += 1;
        }
        let kde = kde.unwrap_or(0);
        // priečinok sa predĺži o klaster(y), keď sa záznamy nezmestia
        while (kde + n + 1) * 32 > priecinok.len() {
            let novy = (2..g.klastrov + 2)
                .find(|&k| hodnota(&fat, k) & 0x0FFF_FFFF == 0)
                .ok_or("na oddiele nie je miesto na priečinok")?;
            if let Some(&posledny) = klastre_korena.last() {
                nastav(&mut fat, posledny, novy as u32);
            }
            nastav(&mut fat, novy, 0x0FFF_FFFF);
            klastre_korena.push(novy);
            priecinok.resize(priecinok.len() + kb as usize, 0);
        }
        for (j, z) in zaznamy.iter().enumerate() {
            priecinok[(kde + j) * 32..(kde + j + 1) * 32].copy_from_slice(z);
        }
        // obsah súboru (posledný klaster doplnený nulami na celé sektory)
        for (i, &k) in klastre_suboru.iter().enumerate() {
            let kus = &obsah[i * kb as usize..((i + 1) * kb as usize).min(obsah.len())];
            let mut b = kus.to_vec();
            b.resize(kus.len().div_ceil(SEKTOR as usize) * SEKTOR as usize, 0);
            zapis_b(disk, zaklad + g.klaster_od(k), &b).map_err(|e| format!("{meno}: {e}"))?;
        }
    } else if najdena.is_none() {
        return Ok(0);
    }
    // tabuľky FAT (len zmenené sektory, všetky kópie), potom priečinok (len zmenené klastre – nový súbor je viditeľný
    // až s celou reťazou) a FSInfo
    for s in 0..g.fat_sektorov {
        let r = (s * SEKTOR) as usize..((s + 1) * SEKTOR) as usize;
        if fat[r.clone()] != stara_fat[r.clone()] {
            for kopia in 0..g.kopii {
                zapis_b(disk, zaklad + g.fat_od(kopia) + s * SEKTOR, &fat[r.clone()])
                    .map_err(|e| format!("FAT: {e}"))?;
            }
        }
    }
    for (i, &k) in klastre_korena.iter().enumerate() {
        let kus = &priecinok[i * kb as usize..(i + 1) * kb as usize];
        if povodny_priecinok.get(i * kb as usize..(i + 1) * kb as usize) != Some(kus) {
            zapis_b(disk, zaklad + g.klaster_od(k), kus).map_err(|e| format!("priečinok: {e}"))?;
        }
    }
    if (1..g.vyhradene).contains(&g.fsinfo) {
        let mut fi = citaj_sektor(disk, zaklad / SEKTOR + g.fsinfo).map_err(|e| format!("FSInfo: {e}"))?;
        if fi[0..4] == 0x4161_5252u32.to_le_bytes() && fi[484..488] == 0x6141_7272u32.to_le_bytes() {
            let volnych = (2..g.klastrov + 2).filter(|&k| hodnota(&fat, k) & 0x0FFF_FFFF == 0).count() as u32;
            fi[488..492].copy_from_slice(&volnych.to_le_bytes());
            fi[492..496].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
            zapis_b(disk, zaklad + g.fsinfo * SEKTOR, &fi).map_err(|e| format!("FSInfo: {e}"))?;
        }
    }
    disk.flush().map_err(|e| e.to_string())?;
    // kontrola čítaním: tabuľka FAT, priečinok a obsah súboru cez reťaz z tabuľky na disku
    let fat_disk =
        citaj_b(disk, zaklad + g.fat_od(0), fat_b).map_err(|e| format!("kontrola čítaním: {e}"))?;
    let mut priecinok_disk = Vec::new();
    for k in retaz(&fat_disk, g.koren_klaster)? {
        priecinok_disk.extend(
            citaj_b(disk, zaklad + g.klaster_od(k), kb).map_err(|e| format!("kontrola čítaním: {e}"))?,
        );
    }
    if fat_disk != fat || priecinok_disk != priecinok {
        return Err("kontrola čítaním: tabuľka FAT alebo priečinok sa nezhoduje so zapísaným".into());
    }
    if let Some(obsah) = obsah {
        // len zapísané sektory (posledný klaster súboru môže byť za koncom súboru obrazu)
        let mut precitane = Vec::new();
        for (i, k) in klastre_suboru.iter().enumerate() {
            let n = (obsah.len() as u64 - i as u64 * kb).min(kb).div_ceil(SEKTOR) * SEKTOR;
            let b =
                citaj_b(disk, zaklad + g.klaster_od(*k), n).map_err(|e| format!("kontrola čítaním: {e}"))?;
            precitane.extend(b);
        }
        precitane.truncate(obsah.len());
        if precitane != obsah || najdi_v_priecinku(&priecinok_disk, meno).0.is_none() {
            return Err(format!("kontrola čítaním: {meno} sa nezhoduje so zapísaným"));
        }
    }
    Ok(klastre_suboru.len())
}

/// Menovka zväzku zo zavádzacieho sektora oddielu (pre záznam menovky v koreni).
fn f_menovka<D: Read + Seek>(disk: &mut D, zaklad: u64) -> Result<[u8; 11], String> {
    let s = citaj_sektor(disk, zaklad / SEKTOR).map_err(|e| format!("zavádzací sektor: {e}"))?;
    let mut m = [0u8; 11];
    m.copy_from_slice(&s[71..82]);
    Ok(m)
}

// ---------------------------------------------------------------- H327: je disk úplne prázdny?

/// **H327 – obsah cudzieho disku pred ponukou kópie systému (klon H318).** Len čítanie, najviac pár MiB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObsahDisku {
    /// Žiadna tabuľka oddielov ani súborový systém: prvý aj posledný MiB disku sú samé nuly (sektor 0 smie mať
    /// len prázdnu tabuľku MBR).
    BezOddielov,
    /// Tabuľka MBR len s oddielmi FAT32 a v koreni každého nie je nič okrem menovky zväzku a priečinka Windows
    /// `System Volume Information`.
    PrazdnyFat,
    /// Čokoľvek iné – berie sa ako údaje používateľa. Text = dôvod do denníka.
    Udaje(&'static str),
}

impl ObsahDisku {
    /// Smie sa kópia systému ponúknuť sama pri zasunutí disku? Len pri úplne prázdnom disku.
    pub fn je_prazdny(self) -> bool {
        matches!(self, ObsahDisku::BezOddielov | ObsahDisku::PrazdnyFat)
    }

    /// Krátky popis do denníka.
    pub fn popis(self) -> &'static str {
        match self {
            ObsahDisku::BezOddielov => "prázdny – bez oddielov",
            ObsahDisku::PrazdnyFat => "prázdny – FAT32 bez súborov",
            ObsahDisku::Udaje(d) => d,
        }
    }
}

/// Koľko sa na začiatku a na konci disku bez oddielov kontroluje na nuly (súborové systémy na celom disku,
/// GPT, LVM, polia RAID a šifrované zväzky majú hlavičku v prvom MiB alebo v poslednom MiB disku).
const PRAZDNY_OKRAJ_B: u64 = 1 << 20;

fn same_nuly<D: Read + Seek>(disk: &mut D, od: u64, bajtov: u64) -> io::Result<bool> {
    let mut kus = vec![0u8; 64 << 10];
    let mut zostava = bajtov;
    disk.seek(SeekFrom::Start(od))?;
    while zostava > 0 {
        let n = zostava.min(kus.len() as u64) as usize;
        disk.read_exact(&mut kus[..n])?;
        if kus[..n].iter().any(|b| *b != 0) {
            return Ok(false);
        }
        zostava -= n as u64;
    }
    Ok(true)
}

/// Je koreň zväzku FAT32 od sektora `zaciatok` bez súborov a priečinkov používateľa? Číta zavádzací sektor a prvý
/// klaster koreňa; koreň, ktorý v prvom klastri nekončí (fatgen103: záznam s prvým bajtom 0), nie je prázdny.
fn koren_fat32_prazdny<D: Read + Seek>(disk: &mut D, zaciatok: u64) -> io::Result<bool> {
    let bs = citaj_sektor(disk, zaciatok)?;
    let Ok(g) = crate::kontrola_fat::Geometria::zo_sektora(&bs) else { return Ok(false) };
    if g.typ != "FAT32" || g.bajtov != SEKTOR || !g.platny(g.koren_klaster) || g.klaster_b() > 1 << 20 {
        return Ok(false);
    }
    let mut koren = vec![0u8; g.klaster_b() as usize];
    disk.seek(SeekFrom::Start(zaciatok * SEKTOR + g.klaster_od(g.koren_klaster)))?;
    disk.read_exact(&mut koren)?;
    for e in koren.chunks_exact(32) {
        match (e[0], e[11]) {
            // koniec priečinka – nič ďalšie v ňom nie je
            (0, _) => return Ok(true),
            // zmazaný záznam, časť dlhého mena, menovka zväzku
            (0xE5, _) => {}
            (_, a) if a & 0x3F == 0x0F || a & 0x08 != 0 => {}
            // priečinok, ktorý si na každý disk zakladá Windows (nie sú to údaje človeka)
            (_, a) if a & 0x10 != 0 && &e[..11] == b"SYSTEM~1   " => {}
            _ => return Ok(false),
        }
    }
    Ok(false)
}

/// **H327:** posúdi obsah disku so `sektorov` sektormi – pozri [`ObsahDisku`]. **Zatvorené pri neistote:** chyba
/// čítania, neznáma tabuľka (GPT, rozšírený oddiel), iný súborový systém než FAT32 alebo jediný súbor = údaje.
pub fn obsah_disku<D: Read + Seek>(disk: &mut D, sektorov: u64) -> ObsahDisku {
    let bajtov = sektorov.saturating_mul(SEKTOR);
    if bajtov < 2 * PRAZDNY_OKRAJ_B {
        return ObsahDisku::Udaje("disk je primalý na posúdenie");
    }
    let Ok(mbr) = citaj_sektor(disk, 0) else { return ObsahDisku::Udaje("sektor 0 sa nedá čítať") };
    let tabulka = zaznamy(&mbr);
    let oddiely: Vec<Zaznam> =
        tabulka.map(|t| t.into_iter().filter(|z| *z != Zaznam::default()).collect()).unwrap_or_default();
    if oddiely.is_empty() {
        // sektor 0: samé nuly, alebo prázdna tabuľka MBR – ale nie zavádzací sektor súborového systému na celom disku
        let nulovy = mbr.iter().all(|b| *b == 0);
        if !nulovy && (tabulka.is_none() || crate::kontrola_fat::Geometria::zo_sektora(&mbr).is_ok()) {
            return ObsahDisku::Udaje("sektor 0 nie je prázdny a nie je to tabuľka oddielov");
        }
        let zaciatok = same_nuly(disk, SEKTOR, PRAZDNY_OKRAJ_B - SEKTOR);
        let koniec = same_nuly(disk, bajtov - PRAZDNY_OKRAJ_B, PRAZDNY_OKRAJ_B);
        return match (zaciatok, koniec) {
            (Ok(true), Ok(true)) => ObsahDisku::BezOddielov,
            (Ok(_), Ok(_)) => ObsahDisku::Udaje("disk bez tabuľky oddielov nie je prázdny"),
            _ => ObsahDisku::Udaje("disk sa nedá čítať"),
        };
    }
    for z in &oddiely {
        let koniec = u64::from(z.zaciatok) + u64::from(z.dlzka);
        if !matches!(z.typ, 0x0B | 0x0C) || z.zaciatok == 0 || z.dlzka == 0 || koniec > sektorov {
            return ObsahDisku::Udaje("oddiel, ktorý nie je FAT32");
        }
        match koren_fat32_prazdny(disk, u64::from(z.zaciatok)) {
            Ok(true) => {}
            Ok(false) => return ObsahDisku::Udaje("na disku sú súbory"),
            Err(_) => return ObsahDisku::Udaje("oddiel sa nedá čítať"),
        }
    }
    ObsahDisku::PrazdnyFat
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A19: prvý oddiel kariet zapísaných do 3. 12. 2026 – 256 MiB (sektory).
    const PRVY_256_MIB: u32 = 524_288;
    /// A19: prvý oddiel nových kariet od 4. 12. 2026 – 1 GiB (sektory).
    const PRVY_1_GIB: u32 = 2_097_152;

    /// Sektor 0 ako na karte ORCHIDEA: zavádzací kód Odroidu (nenulové bajty) a prvý oddiel FAT32 od 4 MiB
    /// s `prvy` sektormi (256 MiB alebo 1 GiB – A19).
    fn mbr_karty_s(prvy: u32) -> [u8; 512] {
        let mut s = [0u8; 512];
        for (i, b) in s[..440].iter_mut().enumerate() {
            *b = (i * 7 + 3) as u8;
        }
        s[446] = 0x80;
        s[450] = 0x0C;
        s[454..458].copy_from_slice(&8192u32.to_le_bytes());
        s[458..462].copy_from_slice(&prvy.to_le_bytes());
        s[510] = 0x55;
        s[511] = 0xAA;
        s
    }

    /// Sektor 0 karty zapísanej do 3. 12. 2026 (prvý oddiel 256 MiB).
    fn mbr_karty() -> [u8; 512] {
        mbr_karty_s(PRVY_256_MIB)
    }

    #[test]
    fn a19_druhy_oddiel_hned_za_prvym_v_oboch_generaciach() {
        // Kingston 64 GB ≈ 124 735 488 sektorov
        for (prvy, zaciatok) in [(PRVY_256_MIB, 532_480u32), (PRVY_1_GIB, 2_105_344)] {
            let z = novy_oddiel(&mbr_karty_s(prvy), 124_735_488).unwrap();
            assert_eq!(z.zaciatok, zaciatok, "4 MiB + prvý oddiel ({prvy} sektorov)");
            assert_eq!(u64::from(z.zaciatok) % ZAROVNANIE, 0);
            assert_eq!((u64::from(z.zaciatok) + u64::from(z.dlzka)) % ZAROVNANIE, 0);
            assert!(u64::from(z.zaciatok) + u64::from(z.dlzka) <= 124_735_488);
            let f = rozvrh(u64::from(z.dlzka), z.zaciatok).unwrap();
            assert_eq!(f.na_klaster, 64);
            // záznam v sektore 0: mení sa len záznam č. 2, prvý oddiel a zavádzač Odroidu ostávajú
            let m = mbr_karty_s(prvy);
            let n = s_oddielom(&m, z);
            assert!((0..512).filter(|i| !(462..478).contains(i)).all(|i| m[i] == n[i]));
            assert_eq!(zaznamy(&n).unwrap()[0].dlzka, prvy);
        }
        // prvý oddiel nekončí na hranici 4 MiB (iný nástroj) – druhý začne na najbližšej hranici za ním
        assert_eq!(novy_oddiel(&mbr_karty_s(PRVY_1_GIB - 8), 124_735_488).unwrap().zaciatok, 2_105_344);
        assert_eq!(
            novy_oddiel(&mbr_karty_s(PRVY_1_GIB + 1), 124_735_488).unwrap().zaciatok,
            2_105_344 + 8192
        );
        // karta 4 GiB s prvým oddielom 1 GiB: za ním ~3 GiB – druhý oddiel áno; karta 3 GiB (2044 MiB) – nie
        assert_eq!(novy_oddiel(&mbr_karty_s(PRVY_1_GIB), 8_388_608).unwrap().dlzka, 8_388_608 - 2_105_344);
        assert!(novy_oddiel(&mbr_karty_s(PRVY_1_GIB), 6_291_456).unwrap_err().contains("2044 MiB"));
    }

    #[test]
    fn a19_cely_postup_za_prvym_oddielom_1_gib() {
        let sektorov: u64 = 4_194_304 + 2_105_344 + 8192;
        let mut disk = Riedky::default();
        disk.zapis(0, &mbr_karty_s(PRVY_1_GIB));
        let z = vytvor(&mut disk, sektorov, 7, MENOVKA_KARTY, &mut |_| Ok(())).unwrap();
        assert_eq!((z.zaciatok, u64::from(z.dlzka)), (2_105_344, 4_194_304 + 8192));
        let posun = u64::from(z.zaciatok) * 512;
        let f = rozvrh(u64::from(z.dlzka), z.zaciatok).unwrap();
        assert_eq!(disk.citaj(posun, 512), zavadzaci_sektor(&f, 7, MENOVKA_KARTY));
        // nič v prvom oddiele (4 MiB až 1028 MiB) ani pred ním sa nezmenilo – len záznam v sektore 0
        assert!(disk.zmenene_mimo(posun, posun + u64::from(z.dlzka) * 512).is_empty());
        let m = mbr_karty_s(PRVY_1_GIB);
        let n = disk.citaj(0, 512);
        assert!((0..512).filter(|i| !(462..478).contains(i)).all(|i| m[i] == n[i]));
    }

    /// H263: tabuľka generácií – druhý oddiel hneď za prvým (4 MiB + prvý oddiel, zarovnané na 4 MiB).
    #[test]
    fn h263_generacie_a_druhy_oddiel_za_4_gib() {
        let od: Vec<u32> = GENERACIE.iter().map(Generacia::druhy_od).collect();
        assert_eq!(od, [532_480, 2_105_344, 8_396_800]);
        assert_eq!(NOVA.prvy_sektorov, 8_388_608, "4 GiB");
        assert_eq!(u64::from(NOVA.druhy_od()) * SEKTOR, 4100 << 20, "druhý oddiel od 4100 MiB");
        assert_eq!(generacia(PRVY_1_GIB).map(|g| g.nazov), Some("A19"));
        assert_eq!(generacia(PRVY_256_MIB).map(|g| g.nazov), Some("pôvodná"));
        assert_eq!(generacia(12345), None);
        // Kingston 64 GB: druhý oddiel od 4100 MiB, klaster 32 KiB
        let z = novy_oddiel(&mbr_karty_s(NOVA.prvy_sektorov), 124_735_488).unwrap();
        assert_eq!(z.zaciatok, 8_396_800);
        assert_eq!(rozvrh(u64::from(z.dlzka), z.zaciatok).unwrap().na_klaster, 64);
        // najmenšia karta „8 GB“ (skutočne 7,4 GiB = 15 523 840 sektorov): druhý oddiel ~3,4 GiB
        let osem_gb: u64 = 15_523_840;
        assert_eq!(najmensia_karta(&NOVA, false), 4100 << 20);
        assert_eq!(najmensia_karta(&NOVA, true), 6148 << 20);
        assert!(osem_gb * SEKTOR >= najmensia_karta(&NOVA, true));
        let z = novy_oddiel(&mbr_karty_s(NOVA.prvy_sektorov), osem_gb).unwrap();
        assert_eq!(u64::from(z.dlzka), osem_gb / 8192 * 8192 - 8_396_800);
        assert!(u64::from(z.dlzka) >= NAJMENEJ_SEKTOROV);
        assert_eq!(rozvrh(u64::from(z.dlzka), z.zaciatok).unwrap().na_klaster, 8, "do 8 GB klaster 4 KiB");
        // karta „4 GB“ (3,7 GiB) obraz 4 GiB neunesie; karta 6 GiB unesie, ale druhý oddiel nevznikne (< 2 GiB)
        assert!(7_744_512 * SEKTOR < najmensia_karta(&NOVA, false));
        assert!(novy_oddiel(&mbr_karty_s(NOVA.prvy_sektorov), 12_582_912).unwrap_err().contains("2044 MiB"));
    }

    /// H263: FAT32 prvého oddielu 4 GiB s klastrom 4 KiB podľa fatgen103 – rovnaký rozvrh ako `mkfs.vfat -F 32 -s 8`
    /// v CI (počet klastrov, veľkosť FAT pokryje všetky klastre).
    #[test]
    fn h263_prvy_oddiel_4_gib_podla_fatgen103() {
        let f = rozvrh(u64::from(NOVA.prvy_sektorov), PRVY_OD).unwrap();
        assert_eq!(
            f.na_klaster, NOVA.na_klaster,
            "fatgen103: do 16 777 216 sektorov (8 GB) 8 sektorov na klaster"
        );
        assert_eq!(f.fat_sektorov, 8184);
        assert_eq!(f.data(), 32 + 2 * 8184);
        assert_eq!(f.klastrov(), 1_046_526);
        assert!(f.klastrov() >= 65_525, "FAT32 (nie FAT16)");
        assert!(
            (u64::from(f.klastrov()) + 2) * 4 <= u64::from(f.fat_sektorov) * SEKTOR,
            "FAT pokryje klastre"
        );
        assert_eq!((u64::from(f.klastrov()) + 2) * 4, 8176 * 512, "8176 sektorov tabuľky využitých z 8184");
        // A19 pre porovnanie: 1 GiB – 2044 sektorov FAT, 261 628 klastrov (mkfs.vfat dá 2048, karta ho číta)
        let a19 = rozvrh(u64::from(PRVY_1_GIB), PRVY_OD).unwrap();
        assert_eq!((a19.na_klaster, a19.klastrov() > 65_525), (8, true));
    }

    /// H434: rozvrh pre kľúče 8 až 256 GB (nominálne N × 10⁹ B) s 1. oddielom 4 GiB (H263): 2. oddiel najviac 8 GiB,
    /// za ním nepridelené miesto (≥ 8 GiB) zarovnané na 4 MiB; malé kľúče bez zmeny (celý zvyšok).
    #[test]
    fn h434_rozvrh_8_az_256_gb() {
        let m = mbr_karty_s(NOVA.prvy_sektorov);
        let gib = |s: u64| s as f64 * 512.0 / f64::from(1u32 << 30);
        let mut riadky = Vec::new();
        for gb in [8u64, 16, 32, 64, 128, 256] {
            let sektorov = gb * 1_000_000_000 / SEKTOR;
            let cely = novy_oddiel(&m, sektorov).unwrap();
            let z = novy_oddiel_s_rezervou(&m, sektorov, 0).unwrap();
            assert_eq!(z.zaciatok, 8_396_800, "{gb} GB: začiatok sa nemení");
            assert_eq!(z.typ, 0x0C);
            assert_eq!(u64::from(z.dlzka) % ZAROVNANIE, 0);
            let koniec = u64::from(z.zaciatok) + u64::from(z.dlzka);
            let volne = u64::from(cely.zaciatok) + u64::from(cely.dlzka) - koniec;
            assert_eq!(volne % ZAROVNANIE, 0, "{gb} GB: rezerva zarovnaná na 4 MiB");
            if gb <= 16 {
                assert_eq!(z, cely, "{gb} GB: bez zmeny – celý zvyšok");
            } else {
                assert_eq!(u64::from(z.dlzka), STROP_DRUHEHO, "{gb} GB: 8 GiB");
                assert!(volne >= NAJMENEJ_REZERVY, "{gb} GB: rezerva aspoň 8 GiB");
            }
            // FAT32 sa dá rozvrhnúť: 8 GiB = 16 777 216 sektorov = klaster 4 KiB (fatgen103 – do 8 GB vrátane)
            let f = rozvrh(u64::from(z.dlzka), z.zaciatok).unwrap();
            if gb > 16 {
                assert_eq!(f.na_klaster, 8);
            }
            riadky.push(format!(
                "{gb} GB: 2. oddiel {:.1} GiB, nepridelené {:.1} GiB",
                gib(z.dlzka.into()),
                gib(volne)
            ));
        }
        println!("{}", riadky.join("\n"));
        // Kingston 64 GB (124 735 488 sektorov): 8 GiB + ≈ 47,4 GiB rezervy
        let z = novy_oddiel_s_rezervou(&m, 124_735_488, 0).unwrap();
        assert_eq!(u64::from(z.dlzka), STROP_DRUHEHO);
        // MBR najviac 2 TiB: rezerva po hranicu MBR, nie za ňou
        let z = novy_oddiel_s_rezervou(&m, 8 << 32, 0).unwrap();
        assert_eq!(u64::from(z.dlzka), STROP_DRUHEHO);
    }

    /// H434: veľa zachovávaných údajov (H263) – oddiel sa zväčší podľa potreby; ak by rezerva bola < 8 GiB, celý zvyšok.
    #[test]
    fn h434_dlzka_podla_udajov_a_mala_rezerva() {
        assert_eq!(dlzka_druheho(100 * 2_097_152, 0), STROP_DRUHEHO);
        let gib: u64 = 2_097_152;
        // 12 GiB údajov → 12 GiB + réžia, zarovnané na 4 MiB
        let n = sektorov_pre_subory([12 << 30]);
        let d = dlzka_druheho(100 * gib, n);
        assert!(d >= n && d.is_multiple_of(ZAROVNANIE) && d < 13 * gib);
        // za 2. oddielom by ostalo < 8 GiB → celý zvyšok
        assert_eq!(dlzka_druheho(15 * gib, 0), 15 * gib);
        assert_eq!(dlzka_druheho(16 * gib - ZAROVNANIE, 0), 16 * gib - ZAROVNANIE);
        assert_eq!(dlzka_druheho(16 * gib, 0), STROP_DRUHEHO);
        assert_eq!(dlzka_druheho(30 * gib, 25 * gib), 30 * gib, "údaje 25 GiB, zvyšok 5 GiB – celý");
        // výpočet miesta zhora: súbor po klastroch 32 KiB, 64 MiB + 1 %
        assert_eq!(sektorov_pre_subory([]), ((64u64 << 20) + (64 << 20) / 100).div_ceil(512));
        assert_eq!(sektorov_pre_subory([1]), sektorov_pre_subory([32 << 10]));
        // menovky: karta ORCHIDEA rezervu, server MERANIA nie
        assert!(s_rezervou(MENOVKA_KARTY));
        assert!(!s_rezervou(MENOVKA));
    }

    /// H434: celý postup na riedkom kľúči 64 GB – zapíše sa len FAT32 vo vnútri 2. oddielu a záznam č. 2; záznamy 3 a 4
    /// ostanú prázdne, za 2. oddielom sa nič nezapíše (nepridelené). Server zberača (`MERANIA`) dostane celý zvyšok.
    #[test]
    fn h434_cely_postup_s_rezervou() {
        let sektorov: u64 = 64_000_000_000 / SEKTOR;
        let mut disk = Riedky::default();
        disk.zapis(0, &mbr_karty_s(NOVA.prvy_sektorov));
        let z = vytvor(&mut disk, sektorov, 7, MENOVKA_KARTY, &mut |_| Ok(())).unwrap();
        assert_eq!((z.zaciatok, u64::from(z.dlzka)), (8_396_800, STROP_DRUHEHO));
        let od = u64::from(z.zaciatok) * SEKTOR;
        let po = od + u64::from(z.dlzka) * SEKTOR;
        assert!(disk.zmenene_mimo(od, po).is_empty(), "nič mimo 2. oddielu (okrem sektora 0)");
        let t = zaznamy(&disk.citaj(0, 512).try_into().unwrap()).unwrap();
        assert_eq!(t[1], z);
        assert_eq!((t[2], t[3]), (Zaznam::default(), Zaznam::default()), "3. a 4. záznam prázdne");
        // zväzok vo vnútri: BPB_TotSec32 = dĺžka oddielu (nie disku)
        let bs = disk.citaj(od, 512);
        assert_eq!(u32::from_le_bytes([bs[32], bs[33], bs[34], bs[35]]), z.dlzka);
        // ďalší pokus nič nerobí – 2. oddiel už je (nepridelené miesto za ním nie je „chýbajúci oddiel“)
        assert!(
            vytvor(&mut disk, sektorov, 8, MENOVKA_KARTY, &mut |_| Ok(())).unwrap_err().contains("už je")
        );
        // server zberača: celý zvyšok ako doteraz
        let mut server = Riedky::default();
        server.zapis(0, &mbr_karty_s(NOVA.prvy_sektorov));
        let s = vytvor(&mut server, sektorov, 9, MENOVKA, &mut |_| Ok(())).unwrap();
        assert_eq!(u64::from(s.zaciatok) + u64::from(s.dlzka), sektorov / ZAROVNANIE * ZAROVNANIE);
        // so súbormi nad 8 GiB (napr. záloha starej karty) – oddiel aspoň na ne
        let mut velky = Riedky::default();
        velky.zapis(0, &mbr_karty_s(NOVA.prvy_sektorov));
        let n = sektorov_pre_subory([9 << 30]);
        let v =
            vytvor_najmenej(&mut velky, sektorov, n, 10, MENOVKA_KARTY, &mut |_, _| Ok(()), &mut |_| Ok(()))
                .unwrap();
        assert!(u64::from(v.dlzka) >= n && u64::from(v.dlzka) < STROP_DRUHEHO + n);
    }

    #[test]
    fn druhy_oddiel_na_64_gb_karte() {
        // Kingston 64 GB ≈ 124 735 488 sektorov (59,5 GiB)
        let z = novy_oddiel(&mbr_karty(), 124_735_488).unwrap();
        assert_eq!(z.zaciatok, 532_480, "hneď za prvým oddielom (4 MiB + 256 MiB), zarovnané na 4 MiB");
        assert_eq!((u64::from(z.zaciatok) + u64::from(z.dlzka)) % 8192, 0);
        assert!(u64::from(z.zaciatok) + u64::from(z.dlzka) <= 124_735_488);
        let f = rozvrh(u64::from(z.dlzka), z.zaciatok).unwrap();
        assert_eq!(f.na_klaster, 64, "nad 32 GB klastre 32 KiB");
        assert!((u64::from(f.klastrov()) + 2) * 4 <= u64::from(f.fat_sektorov) * 512);
        // tabuľka nie je zbytočne veľká (fatgen103 nadhodnocuje najviac o pár sektorov)
        assert!(u64::from(f.fat_sektorov) * 512 - (u64::from(f.klastrov()) + 2) * 4 < 64 * 1024);
    }

    #[test]
    fn nic_sa_nerobi_pri_inej_tabulke() {
        let mut m = mbr_karty();
        assert!(novy_oddiel(&m, 1 << 20).is_err(), "malá karta");
        let z = novy_oddiel(&m, 124_735_488).unwrap();
        m = s_oddielom(&m, z);
        assert!(novy_oddiel(&m, 124_735_488).unwrap_err().contains("už je"));
        let mut bez = mbr_karty();
        bez[511] = 0;
        assert!(novy_oddiel(&bez, 124_735_488).is_err(), "bez podpisu");
        let mut ext4 = mbr_karty();
        ext4[450] = 0x83;
        assert!(novy_oddiel(&ext4, 124_735_488).is_err(), "prvý oddiel nie je FAT");
    }

    #[test]
    fn zapis_meni_len_zaznam_druheho_oddielu() {
        let m = mbr_karty();
        let z = novy_oddiel(&m, 124_735_488).unwrap();
        let n = s_oddielom(&m, z);
        for i in (0..512).filter(|i| !(462..478).contains(i)) {
            assert_eq!(m[i], n[i], "bajt {i}");
        }
        assert_eq!(zaznamy(&n).unwrap()[1], z);
        assert_eq!(zaznamy(&n).unwrap()[0], zaznamy(&m).unwrap()[0]);
    }

    #[test]
    fn zavadzaci_sektor_a_fsinfo_podla_fatgen103() {
        let f = rozvrh(7_000_000, 532_480).unwrap();
        let s = zavadzaci_sektor(&f, 0x1234_5678, MENOVKA);
        assert_eq!(u16::from_le_bytes([s[11], s[12]]), 512);
        assert_eq!(s[13], 8);
        assert_eq!(u16::from_le_bytes([s[14], s[15]]), 32);
        assert_eq!(u32::from_le_bytes([s[32], s[33], s[34], s[35]]), 7_000_000);
        assert_eq!(u32::from_le_bytes([s[36], s[37], s[38], s[39]]), f.fat_sektorov);
        assert_eq!(&s[71..82], MENOVKA);
        assert_eq!(&s[82..90], b"FAT32   ");
        assert!(je_nas_zvazok(&s) && je_nas_zvazok(&zavadzaci_sektor(&f, 1, MENOVKA_KARTY)));
        assert!(!je_nas_zvazok(&zavadzaci_sektor(&f, 1, b"INY        ")));
        assert_eq!(s[510..512], [0x55, 0xAA]);
        let i = fsinfo(&f);
        assert_eq!(&i[0..4], b"RRaA");
        assert_eq!(&i[484..488], b"rrAa");
        assert_eq!(i[510..512], [0x55, 0xAA]);
    }

    #[test]
    fn cely_postup_na_obraze_v_pamati() {
        // obraz 3 GiB by bol veľký – „disk“ v pamäti s malou kartou 2,3 GiB a riedkym zápisom
        let sektorov: u64 = 4_194_304 + 532_480 + 8192;
        let mut disk = Riedky::default();
        disk.zapis(0, &mbr_karty());
        let mut sync = 0;
        let z = vytvor(&mut disk, sektorov, 7, MENOVKA_KARTY, &mut |_| {
            sync += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(sync, 3, "synchronizácia po FAT32, po súboroch (pred tabuľkou) a po tabuľke");
        let posun = u64::from(z.zaciatok) * 512;
        let f = rozvrh(u64::from(z.dlzka), z.zaciatok).unwrap();
        assert_eq!(disk.citaj(posun, 512), zavadzaci_sektor(&f, 7, MENOVKA_KARTY));
        assert_eq!(disk.citaj(posun + 6 * 512, 512), zavadzaci_sektor(&f, 7, MENOVKA_KARTY));
        let fat1 = posun + 32 * 512;
        let fat2 = fat1 + u64::from(f.fat_sektorov) * 512;
        assert_eq!(disk.citaj(fat1, 12), disk.citaj(fat2, 12));
        assert_eq!(disk.citaj(fat1 + 8, 4), [0xFF, 0xFF, 0xFF, 0x0F]);
        let koren = posun + u64::from(f.data()) * 512;
        assert_eq!(&disk.citaj(koren, 12)[..11], MENOVKA_KARTY);
        // nič mimo nového oddielu a záznamu v sektore 0 sa nezmenilo
        assert!(disk.zmenene_mimo(posun, posun + u64::from(z.dlzka) * 512).is_empty());
        assert_eq!(zaznamy(&disk.citaj(0, 512).try_into().unwrap()).unwrap()[1], z);
    }

    /// Ignorovaná skúška pre CI: obraz karty v súbore `SKLENIK_ODDIEL_OBRAZ` (riedky súbor, 4 GiB) – CI ho
    /// potom nezávisle skontroluje (`sfdisk`, `fsck.fat`) a pripojí. Obe generácie prvého oddielu (A19).
    #[test]
    #[ignore]
    fn oddiel_merani_obraz() {
        let cesta = std::env::var("SKLENIK_ODDIEL_OBRAZ").expect("SKLENIK_ODDIEL_OBRAZ");
        // predvolene 4 GiB; SKLENIK_ODDIEL_SEKTOROV napr. 124735488 = karta 64 GB
        let sektorov: u64 =
            std::env::var("SKLENIK_ODDIEL_SEKTOROV").ok().and_then(|t| t.parse().ok()).unwrap_or(4 << 21);
        // A19: SKLENIK_ODDIEL_PRVY = sektorov prvého oddielu (predvolene 524288 = 256 MiB; nové karty 2097152)
        let prvy: u32 =
            std::env::var("SKLENIK_ODDIEL_PRVY").ok().and_then(|t| t.parse().ok()).unwrap_or(PRVY_256_MIB);
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&cesta)
            .unwrap();
        f.set_len(sektorov * 512).unwrap();
        f.write_all(&mbr_karty_s(prvy)).unwrap();
        let z = vytvor(&mut f, sektorov, 0x5EED_0001, MENOVKA_KARTY, &mut |d| d.sync_all()).unwrap();
        println!("ODDIEL zaciatok={} dlzka={}", z.zaciatok, z.dlzka);
        // R278: súbory ako zo ZIP-u karty s hybridom (dlhé meno, prázdny súbor, presne klaster, diakritika)
        let fz = rozvrh(u64::from(z.dlzka), z.zaciatok).unwrap();
        let kb = u64::from(fz.na_klaster) * 512;
        let subory = vec![
            SuborNaOddiel {
                cesta: "HYBRID/debian13-arm64.sqfs".into(),
                dlzka: 3 * 1024 * 1024 + 123,
                cas: None,
            },
            SuborNaOddiel { cesta: "HYBRID/prazdny.txt".into(), dlzka: 0, cas: None },
            SuborNaOddiel { cesta: "HYBRID/doplnky/presne-klaster.bin".into(), dlzka: kb, cas: None },
            SuborNaOddiel { cesta: "Čítaj ma – ORCHIDEA.txt".into(), dlzka: 20, cas: None },
        ];
        let obsah =
            |i: usize, n: u64| -> Vec<u8> { (0..n).map(|j| ((j * 7 + i as u64 * 13) % 251) as u8).collect() };
        let posuny = zapis_subory(&mut f, &z, 1_795_966_920, &subory, &mut |i, w| {
            w.write_all(&obsah(i, subory[i].dlzka))
        })
        .unwrap();
        f.sync_all().unwrap();
        println!("SUBORY spolu={} posuny={posuny:?}", subory.iter().map(|s| s.dlzka).sum::<u64>());
        if let Ok(d) = std::env::var("SKLENIK_ODDIEL_VZORY") {
            for (i, s) in subory.iter().enumerate() {
                let p = std::path::Path::new(&d).join(s.cesta.replace('/', "__"));
                std::fs::write(p, obsah(i, s.dlzka)).unwrap();
            }
        }
    }

    /// Riedky disk v pamäti po sektoroch (sledovanie, čo sa zapísalo).
    #[derive(Default)]
    struct Riedky {
        sektory: std::collections::BTreeMap<u64, [u8; 512]>,
        poz: u64,
    }

    impl Riedky {
        fn zapis(&mut self, poz: u64, d: &[u8]) {
            self.poz = poz;
            self.write_all(d).unwrap();
        }
        fn citaj(&self, poz: u64, n: usize) -> Vec<u8> {
            (0..n as u64)
                .map(|i| self.sektory.get(&((poz + i) / 512)).map_or(0, |s| s[((poz + i) % 512) as usize]))
                .collect()
        }
        fn zmenene_mimo(&self, od: u64, po: u64) -> Vec<u64> {
            self.sektory.keys().copied().filter(|s| *s != 0 && !(od / 512..po / 512).contains(s)).collect()
        }
    }

    impl Write for Riedky {
        fn write(&mut self, d: &[u8]) -> io::Result<usize> {
            for (i, b) in d.iter().enumerate() {
                let p = self.poz + i as u64;
                if *b != 0 || self.sektory.contains_key(&(p / 512)) {
                    self.sektory.entry(p / 512).or_insert([0; 512])[(p % 512) as usize] = *b;
                }
            }
            self.poz += d.len() as u64;
            Ok(d.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for Riedky {
        fn read(&mut self, d: &mut [u8]) -> io::Result<usize> {
            let v = self.citaj(self.poz, d.len());
            d.copy_from_slice(&v);
            self.poz += d.len() as u64;
            Ok(d.len())
        }
    }

    impl Seek for Riedky {
        fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
            if let SeekFrom::Start(n) = p {
                self.poz = n;
            }
            Ok(self.poz)
        }
    }

    #[test]
    fn subory_pred_zaznamom_v_tabulke() {
        // R278: kým sa zapisujú súbory, druhý oddiel ešte nie je v tabuľke (Windows ho nepripojí)
        let sektorov: u64 = 4_194_304 + 532_480 + 8192;
        let mut disk = Riedky::default();
        disk.zapis(0, &mbr_karty());
        let mut videne = None;
        let z = vytvor_s(
            &mut disk,
            sektorov,
            7,
            MENOVKA_KARTY,
            &mut |d, _| {
                videne = Some(citaj_sektor(d, 0).unwrap()[462..478].to_vec());
                Ok(())
            },
            &mut |_| Ok(()),
        )
        .unwrap();
        assert_eq!(videne, Some(vec![0u8; 16]), "počas zápisu súborov je záznam 2 v tabuľke prázdny");
        assert_ne!(citaj_sektor(&mut disk, 0).unwrap()[462..478], [0u8; 16]);
        assert_eq!(z.zaciatok, 532_480);
        // H182: súbory sa nezapísali → záznam sa nezapíše (na karte nie je oddiel s neúplným obsahom)
        let mut disk = Riedky::default();
        disk.zapis(0, &mbr_karty());
        let e =
            vytvor_s(&mut disk, sektorov, 7, MENOVKA_KARTY, &mut |_, _| Err("súbor X".into()), &mut |_| {
                Ok(())
            })
            .unwrap_err();
        assert!(e.starts_with("súbor X") && e.contains("zapíšte znova"), "{e}");
        assert_eq!(citaj_sektor(&mut disk, 0).unwrap(), mbr_karty(), "sektor 0 bez zmeny");
    }

    #[test]
    fn kratke_a_dlhe_mena() {
        assert!(je_kratke("HYBRID") && je_kratke("README.TXT") && !je_kratke("debian13-arm64.sqfs"));
        assert_eq!(&kratke_meno("HYBRID", &[]), b"HYBRID     ");
        let k = kratke_meno("debian13-arm64.sqfs", &[]);
        assert_eq!(&k, b"DEBIAN~1SQF");
        assert_eq!(&kratke_meno("debian13-arm64.sqfs", &[k]), b"DEBIAN~2SQF");
        let z = zaznamy_polozky("debian13-arm64.sqfs", k, false, 5, 10, (0, 0));
        assert_eq!(z.len(), 3, "19 znakov = 2 kúsky dlhého mena + krátky záznam");
        assert_eq!(z[0][0], 0x42);
        assert_eq!(z[1][0], 0x01);
        assert_eq!(z[0][13], sucet_mena(&k));
        assert_eq!(&z[2][..11], &k);
        assert_eq!(u16::from_le_bytes([z[2][26], z[2][27]]), 5);
    }

    #[test]
    fn subory_na_oddiel_v_pamati() {
        let sektorov: u64 = 4_194_304 + 532_480 + 8192;
        let mut disk = Riedky::default();
        disk.zapis(0, &mbr_karty());
        let z = vytvor(&mut disk, sektorov, 7, MENOVKA_KARTY, &mut |_| Ok(())).unwrap();
        let subory = vec![
            SuborNaOddiel { cesta: "HYBRID/debian13-arm64.sqfs".into(), dlzka: 10_000, cas: None },
            SuborNaOddiel { cesta: "HYBRID/prazdny.txt".into(), dlzka: 0, cas: None },
        ];
        let posuny = zapis_subory(&mut disk, &z, 0, &subory, &mut |i, w| {
            w.write_all(&vec![i as u8 + 1; subory[i].dlzka as usize])
        })
        .unwrap();
        assert_eq!(posuny[1], 0, "prázdny súbor nemá údaje");
        let f = rozvrh(u64::from(z.dlzka), z.zaciatok).unwrap();
        let data = u64::from(z.zaciatok) * 512 + u64::from(f.data()) * 512;
        let kb = u64::from(f.na_klaster) * 512;
        // koreň: menovka a priečinok HYBRID (klaster 3), súbor od klastra 4
        let koren = disk.citaj(data, 64);
        assert_eq!(&koren[..11], MENOVKA_KARTY);
        assert_eq!(&koren[32..43], b"HYBRID     ");
        assert_eq!(koren[43], 0x10);
        assert_eq!(disk.citaj(data + 2 * kb, 4), [1, 1, 1, 1]);
        let fat1 = u64::from(z.zaciatok) * 512 + 32 * 512;
        assert_eq!(disk.citaj(fat1 + 3 * 4, 4), [0xFF, 0xFF, 0xFF, 0x0F], "priečinok – koniec reťaze");
        assert!(
            zapis_subory(
                &mut disk,
                &z,
                0,
                &[SuborNaOddiel { cesta: "a/../b".into(), dlzka: 1, cas: None }],
                &mut |_, _| Ok(())
            )
            .is_err()
        );
    }

    /// Oddiel ako samostatný disk od bajtu `zaklad` (pre úplnú kontrolu `oprava_fat::analyzuj`).
    struct Oddiel<'a> {
        d: &'a mut Riedky,
        zaklad: u64,
    }

    impl Read for Oddiel<'_> {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.d.read(b)
        }
    }

    impl Seek for Oddiel<'_> {
        fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
            match p {
                SeekFrom::Start(n) => self.d.seek(SeekFrom::Start(self.zaklad + n)).map(|x| x - self.zaklad),
                _ => Err(io::Error::other("len od začiatku")),
            }
        }
    }

    /// Obsah súboru `meno` v koreni oddielu (cez tabuľku FAT na disku), `None` = nie je.
    fn subor_v_koreni(disk: &mut Riedky, zaklad: u64, meno: &str) -> Option<Vec<u8>> {
        let g =
            crate::kontrola_fat::Geometria::zo_sektora(&citaj_sektor(disk, zaklad / 512).unwrap()).unwrap();
        let fat = disk.citaj(zaklad + g.fat_od(0), g.fat_b() as usize);
        let dalsi = |k: u64| {
            u64::from(
                u32::from_le_bytes(fat[k as usize * 4..k as usize * 4 + 4].try_into().unwrap()) & 0x0FFF_FFFF,
            )
        };
        let mut koren = Vec::new();
        let mut k = g.koren_klaster;
        while g.platny(k) {
            koren.extend(disk.citaj(zaklad + g.klaster_od(k), g.klaster_b() as usize));
            k = dalsi(k);
        }
        let n = najdi_v_priecinku(&koren, meno).0?;
        let e = &koren[(n.po - 1) * 32..n.po * 32];
        let dlzka = u32::from_le_bytes(e[28..32].try_into().unwrap()) as usize;
        let mut b = Vec::new();
        let mut k = u64::from(n.klaster);
        while g.platny(k) {
            b.extend(disk.citaj(zaklad + g.klaster_od(k), g.klaster_b() as usize));
            k = dalsi(k);
        }
        b.truncate(dlzka);
        Some(b)
    }

    /// H182: súbor v koreni existujúceho oddielu FAT32 – pridanie (8.3 aj dlhé meno), nahradenie, zmazanie a veľa
    /// súborov (priečinok sa predĺži); úplná kontrola (`oprava_fat`) bez chýb a FSInfo presne.
    #[test]
    fn h182_subor_v_koreni_pridaj_nahrad_zmaz() {
        let mut disk = Riedky::default();
        let (zaciatok, dlzka) = (8192u32, 540_672u32);
        let f = rozvrh(u64::from(dlzka), zaciatok).unwrap();
        let zaklad = u64::from(zaciatok) * 512;
        naformatuj(&mut disk, zaklad, &f, 9, MENOVKA_KARTY).unwrap();
        let kontrola = |disk: &mut Riedky| {
            let a = crate::oprava_fat::analyzuj(&mut Oddiel { d: disk, zaklad }).unwrap();
            assert!(!a.chyba() && !a.chyby.fsinfo, "{a:?}");
            a
        };
        assert_eq!(
            zapis_do_korena(&mut disk, zaklad, "HYBRID.TXT", Some(b"program=doplnok\n"), 1_796_000_000),
            Ok(1)
        );
        let tokeny: Vec<u8> = (0..5000u32).map(|i| b'a' + (i % 26) as u8).collect();
        assert_eq!(zapis_do_korena(&mut disk, zaklad, "API-TOKENY.TXT", Some(&tokeny), 1_796_000_000), Ok(2));
        assert_eq!(
            subor_v_koreni(&mut disk, zaklad, "hybrid.txt").as_deref(),
            Some(&b"program=doplnok\n"[..])
        );
        assert_eq!(subor_v_koreni(&mut disk, zaklad, "API-TOKENY.TXT"), Some(tokeny.clone()));
        let a = kontrola(&mut disk);
        assert_eq!((a.suborov, a.volnych), (2, u64::from(f.klastrov()) - 1 - 3));
        // nahradenie: starý obsah preč, klastre sa použijú znova (prvé voľné)
        assert_eq!(zapis_do_korena(&mut disk, zaklad, "HYBRID.TXT", Some(b"program=iny\n"), 0), Ok(1));
        assert_eq!(subor_v_koreni(&mut disk, zaklad, "HYBRID.TXT").as_deref(), Some(&b"program=iny\n"[..]));
        assert_eq!(kontrola(&mut disk).suborov, 2);
        // zmazanie; druhé zmazanie nič
        assert_eq!(zapis_do_korena(&mut disk, zaklad, "api-tokeny.txt", None, 0), Ok(0));
        assert!(subor_v_koreni(&mut disk, zaklad, "API-TOKENY.TXT").is_none());
        assert_eq!(zapis_do_korena(&mut disk, zaklad, "API-TOKENY.TXT", None, 0), Ok(0));
        let a = kontrola(&mut disk);
        assert_eq!((a.suborov, a.volnych), (1, u64::from(f.klastrov()) - 1 - 1));
        // osirotené dlhé meno (iný kontrolný súčet) pred krátkym záznamom INY.TXT: dlhé meno neplatí – zmazanie
        // „API-TOKENY.TXT“ nezmaže INY.TXT (nález H188 d1)
        assert_eq!(zapis_do_korena(&mut disk, zaklad, "INY.TXT", Some(b"iny"), 0), Ok(1));
        let g = crate::kontrola_fat::Geometria::zo_sektora(&citaj_sektor(&mut disk, zaklad / 512).unwrap())
            .unwrap();
        let koren = disk.citaj(zaklad + g.klaster_od(g.koren_klaster), 4096);
        let i = koren.chunks(32).position(|e| &e[..11] == b"INY     TXT").unwrap();
        let k = kratke_meno("INY.TXT", &[]);
        let mut sirota = zaznamy_polozky("api-tokeny.txt", *b"API-TO~1TXT", false, 0, 0, (0, 0));
        sirota.pop();
        assert!(sirota.len() == 2 && sirota[0][13] != sucet_mena(&k));
        // INY.TXT posunúť za osirotené kúsky (miesto pred ním je voľné po zmazaných súboroch alebo na konci)
        let volne = koren.chunks(32).position(|e| e[0] == 0).unwrap();
        let mut novy = koren.clone();
        novy[i * 32] = 0xE5;
        for (j, z) in
            sirota.iter().chain(std::iter::once(&koren[i * 32..i * 32 + 32].try_into().unwrap())).enumerate()
        {
            novy[(volne + j) * 32..(volne + j + 1) * 32].copy_from_slice(z);
        }
        disk.zapis(zaklad + g.klaster_od(g.koren_klaster), &novy);
        assert_eq!(zapis_do_korena(&mut disk, zaklad, "API-TOKENY.TXT", None, 0), Ok(0), "nič na zmazanie");
        assert_eq!(subor_v_koreni(&mut disk, zaklad, "INY.TXT").as_deref(), Some(&b"iny"[..]));
        assert!(subor_v_koreni(&mut disk, zaklad, "api-tokeny.txt").is_none());
        // 150 súborov s dlhým menom (3 záznamy) – koreň (klaster 4 KiB = 128 záznamov) sa predĺži
        for i in 0..150 {
            let m = format!("dlhe meno suboru {i}.txt");
            zapis_do_korena(&mut disk, zaklad, &m, Some(m.as_bytes()), 0).unwrap();
        }
        for i in [0, 77, 149] {
            let m = format!("dlhe meno suboru {i}.txt");
            assert_eq!(subor_v_koreni(&mut disk, zaklad, &m), Some(m.clone().into_bytes()));
        }
        assert_eq!(kontrola(&mut disk).suborov, 152);
        // prázdny súbor, zlé mená a oddiel, ktorý nie je FAT32
        assert_eq!(zapis_do_korena(&mut disk, zaklad, "PRAZDNY.TXT", Some(b""), 0), Ok(0));
        assert_eq!(subor_v_koreni(&mut disk, zaklad, "PRAZDNY.TXT"), Some(Vec::new()));
        assert!(zapis_do_korena(&mut disk, zaklad, "a/b.txt", Some(b"x"), 0).is_err());
        assert!(zapis_do_korena(&mut disk, 512, "A.TXT", Some(b"x"), 0).is_err());
        kontrola(&mut disk);
    }

    #[test]
    fn mena_oddielov() {
        assert_eq!(meno_oddielu("mmcblk0", 2), "mmcblk0p2");
        assert_eq!(meno_oddielu("sda", 2), "sda2");
    }

    /// H327: MBR s jedným oddielom FAT32 (od sektora 8192) na riedkom disku.
    fn disk_s_fat32(sektorov: u32) -> (Riedky, u64) {
        let mut disk = Riedky::default();
        let mut mbr = [0u8; 512];
        mbr[446 + 4] = 0x0C;
        mbr[446 + 8..446 + 12].copy_from_slice(&8192u32.to_le_bytes());
        mbr[446 + 12..446 + 16].copy_from_slice(&sektorov.to_le_bytes());
        mbr[510] = 0x55;
        mbr[511] = 0xAA;
        disk.zapis(0, &mbr);
        let f = rozvrh(u64::from(sektorov), 8192).unwrap();
        naformatuj(&mut disk, 8192 * 512, &f, 11, b"NOVY DISK  ").unwrap();
        (disk, 8192 + u64::from(sektorov))
    }

    #[test]
    fn h327_prazdny_disk_bez_oddielov() {
        let sektorov = 16_000_000u64;
        let mut disk = Riedky::default();
        assert_eq!(obsah_disku(&mut disk, sektorov), ObsahDisku::BezOddielov);
        // prázdna tabuľka MBR (len podpis) je stále prázdny disk
        let mut mbr = [0u8; 512];
        mbr[510] = 0x55;
        mbr[511] = 0xAA;
        disk.zapis(0, &mbr);
        assert_eq!(obsah_disku(&mut disk, sektorov), ObsahDisku::BezOddielov);
        assert!(obsah_disku(&mut disk, sektorov).je_prazdny());
    }

    #[test]
    fn h327_disk_bez_tabulky_s_udajmi_nie_je_prazdny() {
        let sektorov = 16_000_000u64;
        // ext4 na celom disku: sektor 0 nulový, hlavný blok od bajtu 1024
        let mut disk = Riedky::default();
        disk.zapis(1024 + 56, &[0x53, 0xEF]);
        assert!(!obsah_disku(&mut disk, sektorov).je_prazdny());
        // záložná hlavička GPT alebo pole RAID na konci disku
        let mut disk = Riedky::default();
        disk.zapis((sektorov - 1) * 512, b"EFI PART");
        assert!(!obsah_disku(&mut disk, sektorov).je_prazdny());
        // FAT32 na celom disku bez tabuľky oddielov (bežné na USB kľúčoch)
        let mut disk = Riedky::default();
        let f = rozvrh(sektorov, 0).unwrap();
        naformatuj(&mut disk, 0, &f, 5, b"FILMY      ").unwrap();
        assert!(!obsah_disku(&mut disk, sektorov).je_prazdny());
        // ochranná tabuľka GPT (typ 0xEE) a NTFS (typ 0x07)
        for typ in [0xEEu8, 0x07, 0x83, 0x05] {
            let (mut disk, sektorov) = disk_s_fat32(600_000);
            let mut mbr = citaj_sektor(&mut disk, 0).unwrap();
            mbr[446 + 4] = typ;
            disk.zapis(0, &mbr);
            assert!(!obsah_disku(&mut disk, sektorov).je_prazdny(), "typ {typ:#x}");
        }
        // primalý disk a oddiel za koncom disku
        assert!(!obsah_disku(&mut Riedky::default(), 100).je_prazdny());
        let (mut disk, sektorov) = disk_s_fat32(600_000);
        assert!(!obsah_disku(&mut disk, sektorov - 1).je_prazdny());
    }

    #[test]
    fn h327_prazdny_fat_a_fat_so_subormi() {
        let (mut disk, sektorov) = disk_s_fat32(600_000);
        assert_eq!(obsah_disku(&mut disk, sektorov), ObsahDisku::PrazdnyFat);
        // priečinok Windows „System Volume Information“ nie sú údaje človeka
        let f = rozvrh(600_000, 8192).unwrap();
        let koren = (8192 + u64::from(f.data())) * 512;
        let mut svi = [0u8; 32];
        svi[..11].copy_from_slice(b"SYSTEM~1   ");
        svi[11] = 0x16;
        disk.zapis(koren + 32, &svi);
        assert_eq!(obsah_disku(&mut disk, sektorov), ObsahDisku::PrazdnyFat);
        // jediný súbor = údaje používateľa
        assert_eq!(zapis_do_korena(&mut disk, 8192 * 512, "FILM.MKV", Some(b"x"), 1_796_000_000), Ok(1));
        assert_eq!(obsah_disku(&mut disk, sektorov), ObsahDisku::Udaje("na disku sú súbory"));
        // aj prázdny priečinok s iným menom
        let (mut disk, sektorov) = disk_s_fat32(600_000);
        let mut p = [0u8; 32];
        p[..11].copy_from_slice(b"FOTKY      ");
        p[11] = 0x10;
        disk.zapis(koren + 32, &p);
        assert!(!obsah_disku(&mut disk, sektorov).je_prazdny());
        // druhý oddiel so súbormi pri prázdnom prvom
        let (mut disk, _) = disk_s_fat32(600_000);
        let mut mbr = citaj_sektor(&mut disk, 0).unwrap();
        mbr[462 + 4] = 0x0C;
        mbr[462 + 8..462 + 12].copy_from_slice(&700_000u32.to_le_bytes());
        mbr[462 + 12..462 + 16].copy_from_slice(&600_000u32.to_le_bytes());
        disk.zapis(0, &mbr);
        let f2 = rozvrh(600_000, 700_000).unwrap();
        naformatuj(&mut disk, 700_000 * 512, &f2, 12, b"DRUHY      ").unwrap();
        assert_eq!(obsah_disku(&mut disk, 1_300_000), ObsahDisku::PrazdnyFat);
        assert_eq!(zapis_do_korena(&mut disk, 700_000 * 512, "A.TXT", Some(b"a"), 1_796_000_000), Ok(1));
        assert!(!obsah_disku(&mut disk, 1_300_000).je_prazdny());
    }
}
