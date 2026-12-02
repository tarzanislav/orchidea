//! Úplná kontrola súborového systému FAT podľa stromu priečinkov a **opatrná oprava** – krok 2 (vlastník
//! 1. 12. 2026, 23:53: „aby sa karty, ak sú tam chyby, opravili na samotných krabičkách“). Podľa Microsoft
//! fatgen103 1.03 („FAT: General Overview of On-Disk Format“); oprava sa správa ako `fsck.fat -a` (dosfstools –
//! podľa jeho návodu, kód je vlastný). Cudzí `fsck.fat -n` je len nezávislý rozhodca v CI.
//!
//! ## Kontrola ([`analyzuj`] – len čítanie)
//! Prejde celý strom priečinkov – FAT12/16 pevný koreňový priečinok za tabuľkami FAT, FAT32 reťaz od
//! BPB_RootClus. Záznamy dlhých mien VFAT sa len preskočia (meno sa z nich poskladá pre popis), zmazané (0xE5)
//! sa preskočia, 0x00 = koniec priečinka, „.“ a „..“ sa overia. Pri každom súbore prejde reťaz klastrov
//! (so zistením slučky) a zistí:
//! - **stratené reťaze** – obsadené klastre, na ktoré nevedie žiadny záznam priečinka,
//! - **dlhšiu reťaz**, než treba na veľkosť súboru (aj súbor s veľkosťou 0 a reťazou),
//! - **kratšiu reťaz**, než udáva veľkosť,
//! - **chybné odkazy** – reťaz alebo prvý klaster vedie do voľného alebo chybného klastra alebo mimo oddielu,
//! - **krížové odkazy** (klaster v dvoch reťaziach) a **slučky**,
//! - nesprávne „.“ a „..“, priečinok s nenulovou veľkosťou v zázname,
//! - **rozdielne kópie** tabuľky FAT, nesprávne FSInfo (voľné klastre), značky nečistého odpojenia.
//!
//! ## Oprava ([`oprav`]) – čo presne zmení
//! - **stratené reťaze sa uvoľnia** (záznamy FAT = 0); obsah klastrov ostáva,
//! - súbor s **dlhšou reťazou** sa skráti: posledný potrebný klaster dostane koniec reťaze, chvost sa uvoľní,
//!   veľkosť ostáva; súbor s veľkosťou 0 a reťazou dostane prvý klaster 0,
//! - **kratšia reťaz** (aj prerušená chybným odkazom, slučkou alebo krížovým odkazom): **veľkosť sa skráti** na
//!   dĺžku reťaze (počet klastrov × veľkosť klastra),
//! - **chybný odkaz a slučka**: reťaz sa ukončí pred chybným klastrom (predošlý klaster = koniec reťaze; ak je
//!   chybný už prvý klaster, prvý klaster = 0 a veľkosť 0),
//! - **krížový odkaz**: spoločný klaster ostáva prvému vlastníkovi, neskorší súbor sa skráti pred ním.
//!   Priečinky majú prednosť pred súbormi, súbory s nepoškodenou reťazou (presne podľa veľkosti, ukončenou) pred
//!   poškodenými, inak poradie v strome,
//! - nesprávne „.“/„..“ dostanú správny klaster, priečinok veľkosť 0,
//! - **rozdielne kópie FAT**: rozbor sa urobí s každou kópiou a použije sa tá, pri ktorej treba menej zmien
//!   (pri zhode prvá) – opravená sa zapíše do **všetkých** kópií,
//! - FSInfo dostane skutočný počet voľných klastrov (a platný ďalší voľný, ak bol mimo),
//! - nakoniec sa zmaže značka nečistého odpojenia (bajt stavu, záznam 1 FAT). Značka chýb disku ostáva.
//!
//! **Obsah súborov (dátové klastre) sa nikdy nemení** – zapisujú sa len sektory tabuliek FAT, sektory priečinkov
//! so zmenenými záznamami (prvý klaster, veľkosť), FSInfo a zavádzací sektor (len bajt stavu). Zapisujú sa len
//! sektory, ktoré sa naozaj zmenili. Každý zásah sa počíta ([`Chyby`]) a opíše ([`popis_opravy`]).
//!
//! ## Poistky – merania majú prednosť pred opravou
//! Automaticky sa **neopravuje nič** (len hlásenie, oprava v PC), keď je poškodená štruktúra priečinkov –
//! oprava by mohla uvoľniť celé podstromy so súbormi meraní:
//! - reťaz priečinka vedie do voľného/chybného klastra, mimo oddielu, do slučky alebo do inej reťaze,
//! - podpriečinok nezačína „.“ a „..“ alebo má neplatné krátke meno (zrejme nie je priečinok),
//! - za koncovou značkou 0x00 sú ešte živé záznamy (jadro Linux ich číta ďalej – ich reťaze nesmú ísť preč),
//! - **stratený neprázdny priečinok** (po výpadku napájania môže mať súbory, na ktoré už nevedie žiadna cesta),
//! - priveľa stratených reťazí, vypnuté zrkadlenie FAT32, tabuľka FAT nad 64 MiB,
//! - typ podľa počtu klastrov (fatgen103) nesúhlasí s tvarom bloku parametrov (jadro Linux rozhoduje podľa neho –
//!   strom by sa čítal inak, než ho vidí systém).
//!
//! Pred zápisom sa oprava celá **vyskúša v pamäti** (opravená FAT + zmenené záznamy) a nová kontrola musí byť bez
//! chýb, inak sa nezapíše nič. Po zápise sa oddiel skontroluje znova z disku. Poradie zápisu: priečinky, FAT
//! (všetky kópie), FSInfo, značka – prerušená oprava (výpadok napájania) nechá stav, ktorý ďalšia kontrola zistí
//! a dokončí.
//!
//! Oddiel nesmie byť pripojený (stráži volajúci – KLÍČ otvára zariadenie výlučne, `O_EXCL`).

use crate::kontrola_fat::{Geometria, NAJVIAC_FAT_B, Vysledok, nastav_fat, u32_le, zaznam_fat};
use std::collections::BTreeMap;
use std::io::{self, Read, Seek, SeekFrom, Write};

/// Najviac stratených reťazí, pri ktorých sa ešte overí, či niektorá nie je stratený priečinok (čítanie
/// začiatku každej). Pri viacerých sa automaticky neopravuje.
const NAJVIAC_HLAV: usize = 10_000;
/// Najviac podrobných riadkov o súboroch v popise.
const NAJVIAC_ZASAHOV: usize = 4;
/// Najviac rôznych dôvodov, prečo sa neopravuje (ďalšie sa len počítajú).
const NAJVIAC_PREKAZOK: usize = 3;
/// Najväčší priečinok podľa fatgen103 – 65 536 záznamov po 32 B.
const NAJVIAC_PRIECINOK_B: u64 = 65_536 * 32;
/// Hodnota „neznáme“ v FSInfo.
const NEZNAME: u64 = 0xFFFF_FFFF;

/// Počty nájdených chýb – každá znamená jeden zásah opravy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Chyby {
    /// Stratené reťaze (obsadené klastre bez záznamu v priečinku) – počet reťazí.
    pub stratenych_retazi: u64,
    /// Klastre stratených reťazí (aj s hodnotami mimo rozsahu).
    pub stratenych_klastrov: u64,
    /// Súbory s dlhšou reťazou, než treba na veľkosť.
    pub dlhych_retazi: u64,
    /// Klastre chvostov týchto reťazí (uvoľnia sa).
    pub chvostovych_klastrov: u64,
    /// Súbory s ukončenou reťazou kratšou, než udáva veľkosť (aj veľkosť bez reťaze).
    pub kratsich_suborov: u64,
    /// Súbory, ktorých reťaz alebo prvý klaster vedie do voľného alebo chybného klastra alebo mimo oddielu.
    pub zlych_odkazov: u64,
    /// Súbory s klastrom, ktorý už patrí inej reťazi (krížový odkaz).
    pub krizovych: u64,
    /// Súbory so slučkou v reťazi.
    pub sluciek: u64,
    /// Záznamy „.“ a „..“ s nesprávnym klastrom.
    pub zlych_bodiek: u64,
    /// Priečinky s nenulovou veľkosťou v zázname.
    pub velkosti_priecinkov: u64,
    /// Záznamy tabuľky FAT (od 2), v ktorých sa prvé dve kópie líšia.
    pub rozdielov_kopii: u64,
    /// FSInfo: počet voľných klastrov alebo ďalší voľný nesedí (len údaj, fatgen103 s. 22 – nie chyba).
    pub fsinfo: bool,
}

impl Chyby {
    /// Skutočná chyba súborového systému (FSInfo je len údaj).
    pub fn su(&self) -> bool {
        self.stratenych_klastrov
            + self.dlhych_retazi
            + self.kratsich_suborov
            + self.zlych_odkazov
            + self.krizovych
            + self.sluciek
            + self.zlych_bodiek
            + self.velkosti_priecinkov
            + self.rozdielov_kopii
            > 0
    }
}

/// Výsledok úplnej kontroly jedného oddielu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Analyza {
    /// „FAT12“, „FAT16“ alebo „FAT32“.
    pub typ: &'static str,
    /// Bajtov na klaster.
    pub klaster_b: u64,
    /// Podpriečinkov a súborov v strome.
    pub priecinkov: u64,
    pub suborov: u64,
    pub chyby: Chyby,
    /// Značka nečistého odpojenia (bajt stavu alebo záznam 1 prvej kópie FAT).
    pub necisty: bool,
    /// Kópia FAT, podľa ktorej sa opravuje (0 = prvá).
    pub kopia: usize,
    /// Voľné klastre po oprave (bez chýb = teraz).
    pub volnych: u64,
    /// Súbory, ktorým sa skráti zapísaná veľkosť.
    pub skratenych_velkosti: u64,
    /// Súbory, ktorým sa ukončí reťaz (koniec reťaze alebo prvý klaster 0).
    pub ukoncenych_retazi: u64,
    /// Prvé zásahy po súboroch („„cesta“: … , veľkosť 12345 → 8192 B“) a počet všetkých.
    pub zasahy: Vec<String>,
    pub zasahov_spolu: usize,
    /// Prečo sa automaticky neopravuje (prázdne = smie sa) a počet všetkých dôvodov.
    pub prekazky: Vec<String>,
    pub prekazok_spolu: usize,
}

impl Analyza {
    /// Skutočná chyba súborového systému.
    pub fn chyba(&self) -> bool {
        self.chyby.su()
    }
    /// Treba niečo zapísať (chyby, značka nečistého odpojenia alebo FSInfo)?
    pub fn treba_zapisat(&self) -> bool {
        self.chyba() || self.necisty || self.chyby.fsinfo
    }
    /// Smie sa opravovať automaticky (žiadna poistka)?
    pub fn smie_opravit(&self) -> bool {
        self.prekazok_spolu == 0
    }
    /// Uvoľnené klastre (stratené reťaze a chvosty).
    pub fn uvolnenych(&self) -> u64 {
        self.chyby.stratenych_klastrov + self.chyby.chvostovych_klastrov
    }
    fn prekazka(&mut self, t: String) {
        if !self.prekazky.contains(&t) {
            self.prekazok_spolu += 1;
            if self.prekazky.len() < NAJVIAC_PREKAZOK {
                self.prekazky.push(t);
            }
        }
    }
}

/// Výsledok opravy: stav pred ňou, nová kontrola z disku po nej a čo sa zapísalo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Oprava {
    pub pred: Analyza,
    pub po: Analyza,
    /// Zapísané sektory (po 512 B) – 0 = nič sa nezapísalo.
    pub zapisanych_sektorov: u64,
    /// Zapísalo sa FSInfo.
    pub fsinfo: bool,
    /// Zmazala sa značka nečistého odpojenia.
    pub znacka: bool,
}

impl Oprava {
    /// Zapísalo sa a nová kontrola je bez chýb aj bez značiek.
    pub fn uspesna(&self) -> bool {
        self.zapisanych_sektorov > 0 && !self.po.treba_zapisat()
    }
}

// ---------------------------------------------------------------- záznamy priečinka (fatgen103 s. 23–28)

fn velkost(e: &[u8; 32]) -> u64 {
    u32_le(e, 28)
}

/// Platné krátke meno 8.3 podľa fatgen103 s. 24 (0x05 na začiatku = 0xE5; medzery v strede dovolené).
fn platne_kratke(m: &[u8; 11]) -> bool {
    m[0] != b' '
        && m.iter()
            .enumerate()
            .all(|(i, &b)| (i == 0 && b == 0x05) || (b >= 0x20 && !b"\"*+,./:;<=>?[\\]|".contains(&b)))
}

/// Krátke meno na text („README  TXT“ → „README.TXT“).
fn kratke_meno(m: &[u8; 11]) -> String {
    let mut z = m[..8].to_vec();
    if z[0] == 0x05 {
        z[0] = 0xE5;
    }
    let zaklad = String::from_utf8_lossy(&z).trim_end().to_string();
    let pripona = String::from_utf8_lossy(&m[8..]).trim_end().to_string();
    if pripona.is_empty() { zaklad } else { format!("{zaklad}.{pripona}") }
}

/// Skladanie dlhého mena VFAT zo záznamov pred krátkym (od posledného kúsku, poradie a kontrolný súčet).
#[derive(Default)]
struct DlheMeno {
    kusy: Vec<[u16; 13]>,
    dalsie: u8,
    sucet: u8,
    platne: bool,
}

impl DlheMeno {
    fn zrus(&mut self) {
        self.kusy.clear();
        self.platne = false;
    }
    fn pridaj(&mut self, e: &[u8; 32]) {
        let poradie = e[0] & 0x1F;
        let kus: [u16; 13] = std::array::from_fn(|i| {
            let p = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30][i];
            u16::from_le_bytes([e[p], e[p + 1]])
        });
        if e[0] & 0x40 != 0 {
            self.kusy = vec![kus];
            self.sucet = e[13];
            self.platne = (1..=20).contains(&poradie);
            self.dalsie = poradie.saturating_sub(1);
        } else if self.platne && poradie == self.dalsie && poradie >= 1 && e[13] == self.sucet {
            self.kusy.push(kus);
            self.dalsie -= 1;
        } else {
            self.zrus();
        }
    }
    /// Dlhé meno pre krátky záznam `m` (len úplné a so správnym súčtom); potom sa zruší.
    fn meno(&mut self, m: &[u8; 11]) -> Option<String> {
        let ok = self.platne && self.dalsie == 0 && self.sucet == crate::oddiel::sucet_mena(m);
        let t: Vec<u16> =
            self.kusy.iter().rev().flat_map(|k| k.iter().copied()).take_while(|&c| c != 0).collect();
        self.zrus();
        ok.then(|| String::from_utf16_lossy(&t))
    }
}

// ---------------------------------------------------------------- načítanie a rozbor

/// Čo sa z disku prečíta pred rozborom.
struct Nacitane {
    g: Geometria,
    bs: [u8; 512],
    kopie: Vec<Vec<u8>>,
    /// FAT32 s vypnutým zrkadlením: aktívna kópia (ExtFlags bity 0–3).
    aktivna: usize,
    stav_necisty: bool,
    fat_necisty: bool,
    /// Sektor FSInfo (FAT32, len s platnými podpismi).
    fsinfo: Option<[u8; 512]>,
}

/// Bit „čisté odpojenie“ v zázname 1 tabuľky FAT (fatgen103 s. 18; FAT12 ho nemá).
fn znacka_cista(sirka: u32) -> u64 {
    match sirka {
        16 => 0x8000,
        32 => 0x0800_0000,
        _ => 0,
    }
}

fn citaj_z<D: Read + Seek>(d: &mut D, od: u64, b: &mut [u8]) -> io::Result<()> {
    d.seek(SeekFrom::Start(od))?;
    d.read_exact(b)
}

fn zapis_do<D: Write + Seek>(d: &mut D, od: u64, b: &[u8]) -> io::Result<()> {
    d.seek(SeekFrom::Start(od))?;
    d.write_all(b)
}

fn nacitaj<D: Read + Seek>(d: &mut D) -> io::Result<Nacitane> {
    let mut bs = [0u8; 512];
    citaj_z(d, 0, &mut bs)?;
    let g = Geometria::zo_sektora(&bs)?;
    if g.fat_b() > NAJVIAC_FAT_B {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "tabuľka FAT je väčšia ako 64 MiB – úplná kontrola sa nerobí",
        ));
    }
    // typ podľa počtu klastrov (fatgen103, Windows) musí súhlasiť s tvarom bloku parametrov (jadro Linux) – inak by
    // sa strom čítal inak, než ho vidí systém, a oprava by mohla uvoľniť živé súbory
    if (g.sirka == 32) != g.bpb_fat32 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{} podľa počtu klastrov, ale blok parametrov má iný tvar – úplná kontrola sa nerobí",
                g.typ
            ),
        ));
    }
    if g.zaznamov() < g.klastrov + 2 || g.kopii > 16 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "tabuľka FAT nepokrýva všetky klastre"));
    }
    let mut kopie = Vec::new();
    for k in 0..g.kopii {
        let mut t = vec![0u8; g.fat_b() as usize];
        citaj_z(d, g.fat_od(k), &mut t)?;
        kopie.push(t);
    }
    // značka „čisté odpojenie“ v zázname 1 (FAT16 0x8000, FAT32 0x0800_0000) – v ktorejkoľvek kópii
    let fat_necisty =
        kopie.iter().any(|t| zaznam_fat(g.sirka, t, 1) & znacka_cista(g.sirka) != znacka_cista(g.sirka));
    let mut fsinfo = None;
    if g.sirka == 32 && g.fsinfo != 0 && g.fsinfo < g.vyhradene {
        let mut fi = [0u8; 512];
        citaj_z(d, g.fsinfo * g.bajtov, &mut fi)?;
        if u32_le(&fi, 0) == 0x4161_5252 && u32_le(&fi, 484) == 0x6141_7272 {
            fsinfo = Some(fi);
        }
    }
    let aktivna = if g.zrkadlenie { 0 } else { usize::from(bs[40] & 0x0F).min(kopie.len() - 1) };
    Ok(Nacitane { g, bs, kopie, aktivna, stav_necisty: bs[g.stav_bajt()] & 1 != 0, fat_necisty, fsinfo })
}

/// Pôvod skrátenia reťaze súboru.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pricina {
    Dlha,
    Kratsia,
    ZlyOdkaz,
    Kriz,
    Slucka,
}

/// Priečinok na prejdenie (`klaster` 0 = pevný koreň FAT12/16).
struct Priecinok {
    klaster: u64,
    rodic: u64,
    cesta: String,
    koren: bool,
}

/// Súbor nájdený v strome: posun záznamu na disku, záznam a cesta (pre popis).
struct Subor {
    posun: u64,
    zaznam: [u8; 32],
    cesta: String,
}

/// Prechod stromu nad jednou kópiou FAT (v pamäti).
struct Prechod<'a> {
    g: &'a Geometria,
    fat: Vec<u8>,
    /// Vlastník klastra: 0 nikto, inak číslo reťaze (priečinka alebo súboru).
    vlastnik: Vec<u32>,
    /// Klastre chvostov dlhých reťazí (bitová mapa) – na rozlíšenie v popise.
    chvost: Vec<u64>,
    zaznamy: BTreeMap<u64, [u8; 32]>,
    a: Analyza,
    dalsie_id: u32,
}

/// Plán zápisu: opravená tabuľka FAT a zmenené záznamy priečinkov (posun → 32 B).
struct Plan {
    fat: Vec<u8>,
    zaznamy: BTreeMap<u64, [u8; 32]>,
}

type Citaj<'c> = dyn FnMut(u64, &mut [u8]) -> io::Result<()> + 'c;

impl<'a> Prechod<'a> {
    fn novy(g: &'a Geometria, fat: Vec<u8>) -> Self {
        let n = (g.klastrov + 2) as usize;
        Prechod {
            g,
            fat,
            vlastnik: vec![0; n],
            chvost: vec![0; n.div_ceil(64)],
            zaznamy: BTreeMap::new(),
            a: Analyza {
                typ: g.typ,
                klaster_b: g.klaster_b(),
                priecinkov: 0,
                suborov: 0,
                chyby: Chyby::default(),
                necisty: false,
                kopia: 0,
                volnych: 0,
                skratenych_velkosti: 0,
                ukoncenych_retazi: 0,
                zasahy: Vec::new(),
                zasahov_spolu: 0,
                prekazky: Vec::new(),
                prekazok_spolu: 0,
            },
            dalsie_id: 1,
        }
    }
    fn daj(&self, k: u64) -> u64 {
        zaznam_fat(self.g.sirka, &self.fat, k)
    }
    fn nastav(&mut self, k: u64, v: u64) {
        nastav_fat(self.g.sirka, &mut self.fat, k, v);
    }
    fn obsadeny(&self, k: u64) -> bool {
        let v = self.daj(k);
        v != 0 && v != self.g.chybny()
    }
    fn je_chvost(&self, k: u64) -> bool {
        self.chvost[(k / 64) as usize] >> (k % 64) & 1 != 0
    }
    fn nove_id(&mut self) -> u32 {
        self.dalsie_id += 1;
        self.dalsie_id - 1
    }
    fn zasah(&mut self, t: String) {
        self.a.zasahov_spolu += 1;
        if self.a.zasahy.len() < NAJVIAC_ZASAHOV {
            self.a.zasahy.push(t);
        }
    }
    fn prvy_klaster(&self, e: &[u8; 32]) -> u64 {
        let lo = u64::from(u16::from_le_bytes([e[26], e[27]]));
        if self.g.sirka == 32 { lo | u64::from(u16::from_le_bytes([e[20], e[21]])) << 16 } else { lo }
    }
    fn nastav_prvy(&self, e: &mut [u8; 32], k: u64) {
        e[26..28].copy_from_slice(&(k as u16).to_le_bytes());
        if self.g.sirka == 32 {
            e[20..22].copy_from_slice(&((k >> 16) as u16).to_le_bytes());
        }
    }

    /// Reťaz priečinka od `start` – klastre sa privlastnia; každá chyba je poistka (neopravuje sa).
    fn retaz_priecinka(&mut self, start: u64, nazov: &str) -> Vec<u64> {
        let g = self.g;
        let id = self.nove_id();
        let najviac = NAJVIAC_PRIECINOK_B.div_ceil(g.klaster_b()).max(1);
        let mut v = Vec::new();
        let mut k = start;
        loop {
            let chyba = if !g.platny(k) {
                Some("reťaz vedie mimo oddielu")
            } else if self.vlastnik[k as usize] == id {
                Some("slučka v reťazi")
            } else if self.vlastnik[k as usize] != 0 {
                Some("klaster patrí aj inej reťazi")
            } else if !self.obsadeny(k) {
                Some("reťaz vedie do voľného alebo chybného klastra")
            } else {
                None
            };
            if let Some(t) = chyba {
                self.a.prekazka(format!("{nazov}: {t}"));
                break;
            }
            self.vlastnik[k as usize] = id;
            v.push(k);
            let n = self.daj(k);
            if n >= g.koniec_od() {
                break;
            }
            if v.len() as u64 >= najviac {
                self.a.prekazka(format!("{nazov}: viac ako 65 536 záznamov"));
                break;
            }
            k = n;
        }
        v
    }

    /// Prejde strom priečinkov (priečinky sa privlastnia hneď) a vráti všetky súbory.
    fn priecinky(&mut self, citaj: &mut Citaj<'_>) -> io::Result<Vec<Subor>> {
        let g = self.g;
        let mut subory = Vec::new();
        let mut zasobnik = vec![Priecinok {
            klaster: if g.sirka == 32 { g.koren_klaster } else { 0 },
            rodic: 0,
            cesta: String::new(),
            koren: true,
        }];
        while let Some(pr) = zasobnik.pop() {
            let nazov = if pr.koren {
                "koreňový priečinok".to_string()
            } else {
                format!("priečinok „{}“", pr.cesta)
            };
            let useky: Vec<(u64, u64)> = if pr.koren && g.sirka != 32 {
                vec![(g.koren_od(), g.koren_zaznamov * 32)]
            } else {
                self.retaz_priecinka(pr.klaster, &nazov)
                    .into_iter()
                    .map(|k| (g.klaster_od(k), g.klaster_b()))
                    .collect()
            };
            if !pr.koren {
                self.a.priecinkov += 1;
            }
            let mut obsah = Vec::new();
            let mut posuny = Vec::new();
            for &(od, dlzka) in &useky {
                let mut b = vec![0u8; dlzka as usize];
                citaj(od, &mut b)?;
                posuny.extend((0..dlzka / 32).map(|i| od + i * 32));
                obsah.extend_from_slice(&b);
            }
            self.zaznamy_priecinka(&pr, &nazov, &obsah, &posuny, &mut zasobnik, &mut subory);
        }
        Ok(subory)
    }

    fn zaznamy_priecinka(
        &mut self,
        pr: &Priecinok,
        nazov: &str,
        obsah: &[u8],
        posuny: &[u64],
        zasobnik: &mut Vec<Priecinok>,
        subory: &mut Vec<Subor>,
    ) {
        let g = self.g;
        let pocet = posuny.len();
        let zaznam = |i: usize| -> [u8; 32] {
            let mut e = [0u8; 32];
            e.copy_from_slice(&obsah[i * 32..i * 32 + 32]);
            e
        };
        let mut od = 0;
        if !pr.koren {
            if pocet < 2 {
                return; // reťaz sa nedala prejsť – poistka už je
            }
            // fatgen103 s. 25: podpriečinok začína „.“ (on sám) a „..“ (rodič, koreň = 0)
            let bodka =
                |e: &[u8; 32], m: &[u8; 11]| &e[..11] == m && e[11] & 0x10 != 0 && e[11] & 0x3F != 0x0F;
            let (e0, e1) = (zaznam(0), zaznam(1));
            if !bodka(&e0, b".          ") || !bodka(&e1, b"..         ") {
                self.a.prekazka(format!("{nazov} nezačína záznamami „.“ a „..“ (možno nie je priečinok)"));
                return;
            }
            let k0 = self.prvy_klaster(&e0);
            if k0 != pr.klaster {
                let mut e = e0;
                self.nastav_prvy(&mut e, pr.klaster);
                self.zaznamy.insert(posuny[0], e);
                self.a.chyby.zlych_bodiek += 1;
                self.zasah(format!("{nazov}: „.“ ukazoval na klaster {k0} → {}", pr.klaster));
            }
            let k1 = self.prvy_klaster(&e1);
            // FAT32: „..“ do koreňa smie mať aj číslo koreňového klastra (niektoré systémy ho zapisujú)
            if k1 != pr.rodic && !(pr.rodic == 0 && g.sirka == 32 && k1 == g.koren_klaster) {
                let mut e = e1;
                self.nastav_prvy(&mut e, pr.rodic);
                self.zaznamy.insert(posuny[1], e);
                self.a.chyby.zlych_bodiek += 1;
                self.zasah(format!("{nazov}: „..“ ukazoval na klaster {k1} → {}", pr.rodic));
            }
            od = 2;
        }
        let mut dlhe = DlheMeno::default();
        let mut koniec = None;
        for (i, &posun) in posuny.iter().enumerate().skip(od) {
            let e = zaznam(i);
            match e[0] {
                0x00 => {
                    koniec = Some(i);
                    break;
                }
                0xE5 => {
                    dlhe.zrus();
                    continue;
                }
                _ => {}
            }
            let attr = e[11];
            if attr & 0x3F == 0x0F {
                dlhe.pridaj(&e);
                continue;
            }
            if attr & 0x18 == 0x08 {
                dlhe.zrus(); // menovka zväzku
                continue;
            }
            let mut m = [0u8; 11];
            m.copy_from_slice(&e[..11]);
            if &m == b".          " || &m == b"..         " {
                self.a.prekazka(format!("{nazov}: záznam „.“ alebo „..“ na nesprávnom mieste"));
                dlhe.zrus();
                continue;
            }
            if !platne_kratke(&m) || attr & 0x18 == 0x18 {
                self.a.prekazka(format!("{nazov}: neplatný záznam (možno nie je priečinok)"));
                dlhe.zrus();
                continue;
            }
            let meno = dlhe.meno(&m).unwrap_or_else(|| kratke_meno(&m));
            let cesta = if pr.cesta.is_empty() { meno } else { format!("{}/{meno}", pr.cesta) };
            if attr & 0x10 != 0 {
                if velkost(&e) != 0 {
                    let mut e2 = e;
                    e2[28..32].fill(0);
                    self.zaznamy.insert(posun, e2);
                    self.a.chyby.velkosti_priecinkov += 1;
                    self.zasah(format!("priečinok „{cesta}“: veľkosť v zázname {} B → 0", velkost(&e)));
                }
                let k = self.prvy_klaster(&e);
                if !g.platny(k) {
                    self.a.prekazka(format!("priečinok „{cesta}“: prvý klaster {k} je mimo oddielu"));
                    continue;
                }
                let rodic = if pr.koren { 0 } else { pr.klaster };
                zasobnik.push(Priecinok { klaster: k, rodic, cesta, koren: false });
            } else {
                self.a.suborov += 1;
                subory.push(Subor { posun, zaznam: e, cesta });
            }
        }
        // za koncovou značkou nesmie byť živý záznam – jadro Linux ho ešte číta, jeho reťaz nesmie ísť preč
        if let Some(k) = koniec
            && (k + 1..pocet).any(|i| !matches!(obsah[i * 32], 0x00 | 0xE5))
        {
            self.a.prekazka(format!("{nazov}: živé záznamy za koncovou značkou 0x00"));
        }
    }

    /// Má reťaz súboru presne toľko klastrov, koľko treba na veľkosť, a je ukončená? (bez privlastnenia)
    fn retaz_sedi(&self, e: &[u8; 32]) -> bool {
        let g = self.g;
        let potrebne = velkost(e).div_ceil(g.klaster_b());
        let mut k = self.prvy_klaster(e);
        if k == 0 {
            return potrebne == 0;
        }
        for _ in 0..potrebne {
            if !g.platny(k) || self.vlastnik[k as usize] != 0 || !self.obsadeny(k) {
                return false;
            }
            k = self.daj(k);
        }
        potrebne > 0 && k >= g.koniec_od()
    }

    /// Prejde reťaz súboru, privlastní jej klastre a naplánuje opravu záznamu a FAT.
    fn subor(&mut self, s: &Subor) {
        let g = self.g;
        let mut e = s.zaznam;
        let velkost0 = velkost(&e);
        let potrebne = velkost0.div_ceil(g.klaster_b());
        let id = self.nove_id();
        let mut pricina = None;
        let mut n = 0u64;
        let mut predch: Option<u64> = None;
        let mut k = self.prvy_klaster(&e);
        if k != 0 {
            loop {
                let zly = if !g.platny(k) {
                    Some(Pricina::ZlyOdkaz)
                } else if self.vlastnik[k as usize] == id {
                    Some(Pricina::Slucka)
                } else if self.vlastnik[k as usize] != 0 {
                    Some(Pricina::Kriz)
                } else if !self.obsadeny(k) {
                    Some(Pricina::ZlyOdkaz)
                } else {
                    None
                };
                if zly.is_some() || n == potrebne {
                    // reťaz sa končí pred klastrom k
                    let p = zly.unwrap_or(Pricina::Dlha);
                    if p == Pricina::Dlha {
                        self.oznac_chvost(k);
                    }
                    match predch {
                        Some(pk) => self.nastav(pk, g.koniec()),
                        None => self.nastav_prvy(&mut e, 0),
                    }
                    pricina = Some(p);
                    self.a.ukoncenych_retazi += 1;
                    break;
                }
                self.vlastnik[k as usize] = id;
                n += 1;
                let v = self.daj(k);
                if v >= g.koniec_od() {
                    break;
                }
                predch = Some(k);
                k = v;
            }
        }
        let kapacita = n * g.klaster_b();
        let mut velkost1 = velkost0;
        if velkost0 > kapacita {
            velkost1 = kapacita;
            e[28..32].copy_from_slice(&(kapacita as u32).to_le_bytes());
            self.a.skratenych_velkosti += 1;
            pricina.get_or_insert(Pricina::Kratsia);
        }
        let Some(p) = pricina else { return };
        let c = &mut self.a.chyby;
        let dovod = match p {
            Pricina::Dlha => {
                c.dlhych_retazi += 1;
                "reťaz dlhšia než veľkosť – chvost uvoľnený"
            }
            Pricina::Kratsia => {
                c.kratsich_suborov += 1;
                "reťaz kratšia než veľkosť"
            }
            Pricina::ZlyOdkaz => {
                c.zlych_odkazov += 1;
                "odkaz do voľného/chybného klastra alebo mimo oddielu – reťaz ukončená"
            }
            Pricina::Kriz => {
                c.krizovych += 1;
                "klaster patrí inému súboru (krížový odkaz) – reťaz ukončená pred ním"
            }
            Pricina::Slucka => {
                c.sluciek += 1;
                "slučka v reťazi – ukončená"
            }
        };
        let zmena = if velkost1 != velkost0 {
            format!(", veľkosť {velkost0} → {velkost1} B")
        } else {
            String::new()
        };
        self.zasah(format!("„{}“: {dovod}{zmena}", s.cesta));
        if e != s.zaznam {
            self.zaznamy.insert(s.posun, e);
        }
    }

    fn oznac_chvost(&mut self, mut k: u64) {
        for _ in 0..self.g.klastrov {
            if !self.g.platny(k) || self.vlastnik[k as usize] != 0 || self.je_chvost(k) || !self.obsadeny(k) {
                break;
            }
            self.chvost[(k / 64) as usize] |= 1 << (k % 64);
            let v = self.daj(k);
            if v >= self.g.koniec_od() {
                break;
            }
            k = v;
        }
    }

    /// Stratené klastre (obsadené, nikomu nepatria) sa uvoľnia; stratený neprázdny priečinok je poistka.
    fn stratene(&mut self, citaj: &mut Citaj<'_>) -> io::Result<()> {
        let g = self.g;
        let n = g.klastrov + 2;
        let mut ciel = vec![0u64; (n as usize).div_ceil(64)];
        for k in 2..n {
            if self.vlastnik[k as usize] == 0 && self.obsadeny(k) {
                let v = self.daj(k);
                if g.platny(v) && self.vlastnik[v as usize] == 0 {
                    ciel[(v / 64) as usize] |= 1 << (v % 64);
                }
            }
        }
        let (mut stratenych, mut chvostovych) = (0u64, 0u64);
        let mut hlavy = Vec::new();
        for k in 2..n {
            if self.vlastnik[k as usize] != 0 || !self.obsadeny(k) {
                continue;
            }
            if self.je_chvost(k) {
                chvostovych += 1;
            } else {
                stratenych += 1;
                if ciel[(k / 64) as usize] >> (k % 64) & 1 == 0 {
                    hlavy.push(k);
                }
            }
        }
        if hlavy.len() > NAJVIAC_HLAV {
            self.a.prekazka(format!("priveľa stratených reťazí ({})", hlavy.len()));
        } else {
            // stratený priečinok: začína „.“ so svojím klastrom; prázdny (len „.“ a „..“, jeden klaster) smie preč
            for &h in &hlavy {
                let mut e = [0u8; 32];
                citaj(g.klaster_od(h), &mut e)?;
                if &e[..11] == b".          " && e[11] & 0x10 != 0 && self.prvy_klaster(&e) == h {
                    let mut b = vec![0u8; g.klaster_b() as usize];
                    citaj(g.klaster_od(h), &mut b)?;
                    let prazdny = self.daj(h) >= g.koniec_od()
                        && b.chunks(32).skip(2).all(|z| matches!(z[0], 0x00 | 0xE5));
                    if !prazdny {
                        self.a.prekazka(format!("stratený neprázdny priečinok (klaster {h})"));
                    }
                }
            }
        }
        for k in 2..n {
            if self.vlastnik[k as usize] == 0 && self.obsadeny(k) {
                self.nastav(k, 0);
            }
        }
        let c = &mut self.a.chyby;
        c.stratenych_klastrov = stratenych;
        c.chvostovych_klastrov = chvostovych;
        c.stratenych_retazi = hlavy.len() as u64 + u64::from(stratenych > 0 && hlavy.is_empty());
        Ok(())
    }

    /// Celý prechod: priečinky, súbory (najprv nepoškodené), stratené reťaze.
    fn cely(mut self, citaj: &mut Citaj<'_>) -> io::Result<(Analyza, Plan)> {
        let subory = self.priecinky(citaj)?;
        let sedi: Vec<bool> = subory.iter().map(|s| self.retaz_sedi(&s.zaznam)).collect();
        let mut poradie: Vec<usize> = (0..subory.len()).collect();
        poradie.sort_by_key(|&i| !sedi[i]);
        for i in poradie {
            self.subor(&subory[i]);
        }
        self.stratene(citaj)?;
        self.a.volnych = (2..self.g.klastrov + 2).filter(|&k| self.daj(k) == 0).count() as u64;
        Ok((self.a, Plan { fat: self.fat, zaznamy: self.zaznamy }))
    }
}

/// Rozbor načítaného oddielu: pri rozdielnych kópiách FAT s každou, vyberie sa tá s najmenej zmenami.
fn rozbor(n: &Nacitane, citaj: &mut Citaj<'_>) -> io::Result<(Analyza, Plan)> {
    let g = &n.g;
    let zrkadlo = n.kopie.len() >= 2 && g.zrkadlenie;
    // záznamy 0 až klastrov + 1, v ktorých sa niektorá kópia líši od prvej (v zázname 1 bez značky čistého
    // odpojenia – tá sa hodnotí zvlášť); koniec tabuľky za posledným klastrom sa nepočíta
    let rozdielov = if zrkadlo {
        let z =
            |t: &[u8], i: u64| zaznam_fat(g.sirka, t, i) & !(if i == 1 { znacka_cista(g.sirka) } else { 0 });
        (0..g.klastrov + 2).filter(|&i| n.kopie[1..].iter().any(|t| z(t, i) != z(&n.kopie[0], i))).count()
            as u64
    } else {
        0
    };
    let kandidati: Vec<usize> = if rozdielov > 0 { (0..n.kopie.len()).collect() } else { vec![n.aktivna] };
    let mut najlepsi: Option<(Analyza, Plan)> = None;
    for k in kandidati {
        let (mut a, p) = Prechod::novy(g, n.kopie[k].clone()).cely(citaj)?;
        a.kopia = k;
        let skore = |a: &Analyza, p: &Plan| (a.prekazok_spolu, a.uvolnenych() + p.zaznamy.len() as u64);
        if najlepsi.as_ref().is_none_or(|(b, bp)| skore(&a, &p) < skore(b, bp)) {
            najlepsi = Some((a, p));
        }
    }
    let Some((mut a, plan)) = najlepsi else { unreachable!("aspoň jedna kópia FAT") };
    a.chyby.rozdielov_kopii = rozdielov;
    if !g.zrkadlenie {
        a.prekazka("zrkadlenie FAT32 je vypnuté (ExtFlags)".into());
    }
    a.necisty = n.stav_necisty || n.fat_necisty;
    a.chyby.fsinfo = n.fsinfo.as_ref().is_some_and(|fi| {
        let (pocet, dalsi) = (u32_le(fi, 488), u32_le(fi, 492));
        (pocet != NEZNAME && pocet != a.volnych) || (dalsi != NEZNAME && !g.platny(dalsi))
    });
    Ok((a, plan))
}

/// Úplná kontrola oddielu FAT na začiatku `d` len čítaním.
pub fn analyzuj<D: Read + Seek>(d: &mut D) -> io::Result<Analyza> {
    let n = nacitaj(d)?;
    rozbor(&n, &mut |od, b| citaj_z(d, od, b)).map(|(a, _)| a)
}

/// Záznamy plánu cez prečítané bajty (`b` začína na posune `od`).
fn prekry(zaznamy: &BTreeMap<u64, [u8; 32]>, od: u64, b: &mut [u8]) {
    for (&p, e) in zaznamy.range(od.saturating_sub(31)..od + b.len() as u64) {
        for (j, &x) in e.iter().enumerate() {
            let q = p + j as u64;
            if q >= od && q < od + b.len() as u64 {
                b[(q - od) as usize] = x;
            }
        }
    }
}

/// Skontroluje oddiel a ak treba a smie sa, opraví ho (pozri popis modulu). Oddiel nesmie byť pripojený.
/// Nezapíše nič, keď nie je čo opraviť, keď zasiahne poistka alebo keď skúšobná oprava v pamäti nedá bezchybný
/// stav (dôvod je v `pred.prekazky`). Po zápise skontroluje oddiel znova (`po`); synchronizáciu na médium
/// (fsync) robí volajúci.
pub fn oprav<D: Read + Write + Seek>(d: &mut D) -> io::Result<Oprava> {
    let n = nacitaj(d)?;
    let (mut pred, plan) = rozbor(&n, &mut |od, b| citaj_z(d, od, b))?;
    let nic = |pred: Analyza| Oprava {
        po: pred.clone(),
        pred,
        zapisanych_sektorov: 0,
        fsinfo: false,
        znacka: false,
    };
    if !pred.treba_zapisat() || !pred.smie_opravit() {
        return Ok(nic(pred));
    }
    let g = n.g;
    // 1. skúška v pamäti: opravená FAT vo všetkých kópiách a nové záznamy priečinkov musia dať bezchybný stav
    let skuska = Nacitane {
        g,
        bs: n.bs,
        kopie: vec![plan.fat.clone(); n.kopie.len()],
        aktivna: n.aktivna,
        stav_necisty: false,
        fat_necisty: false,
        fsinfo: None,
    };
    let (sim, _) = rozbor(&skuska, &mut |od, b| {
        citaj_z(d, od, b)?;
        prekry(&plan.zaznamy, od, b);
        Ok(())
    })?;
    drop(skuska);
    if sim.chyba() || !sim.smie_opravit() || sim.volnych != pred.volnych {
        pred.prekazka(format!(
            "skúšobná oprava v pamäti nedala bezchybný stav ({}) – nezapísalo sa nič",
            if sim.chyba() { popis_chyb(&sim) } else { sim.prekazky.join("; ") }
        ));
        return Ok(nic(pred));
    }
    let mut zapisanych = 0u64;
    // 2a. záznamy priečinkov – celé sektory po 512 B
    let mut sektory: BTreeMap<u64, Vec<(u64, [u8; 32])>> = BTreeMap::new();
    for (&p, e) in &plan.zaznamy {
        sektory.entry(p / 512 * 512).or_default().push((p, *e));
    }
    for (s, zmeny) in sektory {
        let mut b = [0u8; 512];
        citaj_z(d, s, &mut b)?;
        for (p, e) in zmeny {
            b[(p - s) as usize..(p - s) as usize + 32].copy_from_slice(&e);
        }
        zapis_do(d, s, &b)?;
        zapisanych += 1;
    }
    // 2b. tabuľky FAT – opravená (so značkou čistého odpojenia v zázname 1) rovnako do všetkých kópií, len
    // zmenené sektory
    let mut nova = plan.fat.clone();
    let z1 = zaznam_fat(g.sirka, &nova, 1);
    nastav_fat(g.sirka, &mut nova, 1, z1 | znacka_cista(g.sirka));
    for (j, povodna) in n.kopie.iter().enumerate() {
        for (i, (a, b)) in nova.chunks(512).zip(povodna.chunks(512)).enumerate() {
            if a != b {
                zapis_do(d, g.fat_od(j as u64) + i as u64 * 512, a)?;
                zapisanych += 1;
            }
        }
    }
    // 2c. FSInfo: skutočný počet voľných klastrov, ďalší voľný len ak bol neplatný
    let mut fsinfo = false;
    if let Some(fi) = &n.fsinfo {
        let mut nove = *fi;
        nove[488..492].copy_from_slice(&(sim.volnych as u32).to_le_bytes());
        let dalsi = u32_le(fi, 492);
        if dalsi != NEZNAME && !g.platny(dalsi) {
            let prvy =
                (2..g.klastrov + 2).find(|&k| zaznam_fat(g.sirka, &plan.fat, k) == 0).unwrap_or(NEZNAME);
            nove[492..496].copy_from_slice(&(prvy as u32).to_le_bytes());
        }
        if nove != *fi {
            zapis_do(d, g.fsinfo * g.bajtov, &nove)?;
            zapisanych += 1;
            fsinfo = true;
        }
    }
    // 2d. bajt stavu v zavádzacom sektore
    let znacka = n.stav_necisty || n.fat_necisty;
    if n.stav_necisty {
        let mut bs = n.bs;
        bs[g.stav_bajt()] &= !1;
        zapis_do(d, 0, &bs)?;
        zapisanych += 1;
    }
    d.flush()?;
    drop(n);
    drop(plan);
    let po = analyzuj(d)?;
    Ok(Oprava { pred, po, zapisanych_sektorov: zapisanych, fsinfo, znacka })
}

// ---------------------------------------------------------------- popis pre záznam

/// „1 klaster“, „2 klastre“, „5 klastrov“.
fn tvar(n: u64, jeden: &str, dva: &str, pat: &str) -> String {
    let t = match n {
        1 => jeden,
        2..=4 => dva,
        _ => pat,
    };
    format!("{n} {t}")
}

fn klastre(n: u64) -> String {
    tvar(n, "klaster", "klastre", "klastrov")
}

fn subory(n: u64) -> String {
    tvar(n, "súbor", "súbory", "súborov")
}

fn bajty(b: u64) -> String {
    if b >= 10_000_000 {
        format!("{} MB", b / 1_000_000)
    } else if b >= 10_000 {
        format!("{} kB", b / 1000)
    } else {
        format!("{b} B")
    }
}

/// Zoznam nájdených chýb: „2 stratené reťaze (5 klastrov) · 1 súbor s dlhšou reťazou …“ (prázdny = bez chýb).
pub fn popis_chyb(a: &Analyza) -> String {
    let c = &a.chyby;
    let mut v = Vec::new();
    if c.stratenych_klastrov > 0 {
        v.push(format!(
            "{} ({})",
            tvar(c.stratenych_retazi, "stratená reťaz", "stratené reťaze", "stratených reťazí"),
            klastre(c.stratenych_klastrov)
        ));
    }
    if c.dlhych_retazi > 0 {
        v.push(format!(
            "{} s dlhšou reťazou než veľkosť (navyše {})",
            subory(c.dlhych_retazi),
            klastre(c.chvostovych_klastrov)
        ));
    }
    if c.kratsich_suborov > 0 {
        v.push(format!("{} s kratšou reťazou než veľkosť", subory(c.kratsich_suborov)));
    }
    if c.zlych_odkazov > 0 {
        v.push(format!(
            "{} s odkazom do voľného/chybného klastra alebo mimo oddielu",
            subory(c.zlych_odkazov)
        ));
    }
    if c.krizovych > 0 {
        v.push(format!("{} s krížovým odkazom", subory(c.krizovych)));
    }
    if c.sluciek > 0 {
        v.push(format!("{} so slučkou v reťazi", subory(c.sluciek)));
    }
    if c.zlych_bodiek > 0 {
        v.push(format!(
            "{} „.“/„..“",
            tvar(c.zlych_bodiek, "chybný záznam", "chybné záznamy", "chybných záznamov")
        ));
    }
    if c.velkosti_priecinkov > 0 {
        v.push(format!(
            "{} s nenulovou veľkosťou",
            tvar(c.velkosti_priecinkov, "priečinok", "priečinky", "priečinkov")
        ));
    }
    if c.rozdielov_kopii > 0 {
        v.push(format!(
            "kópie FAT sa líšia v {}",
            if c.rozdielov_kopii == 1 {
                "1 zázname".into()
            } else {
                format!("{} záznamoch", c.rozdielov_kopii)
            }
        ));
    }
    v.join(" · ")
}

/// Čo presne oprava zmenila: „opravené: stratené reťaze 2 – uvoľnených 5 klastrov (20 kB); …“.
pub fn popis_opravy(o: &Oprava) -> String {
    let a = &o.pred;
    let c = &a.chyby;
    let uvolnene = |n: u64| {
        let t = match n {
            1 => "uvoľnený",
            2..=4 => "uvoľnené",
            _ => "uvoľnených",
        };
        format!("{t} {} ({})", klastre(n), bajty(n * a.klaster_b))
    };
    let mut v = Vec::new();
    if c.stratenych_klastrov > 0 {
        v.push(format!("stratené reťaze {} – {}", c.stratenych_retazi, uvolnene(c.stratenych_klastrov)));
    }
    if c.dlhych_retazi > 0 {
        v.push(format!(
            "dlhšia reťaz než veľkosť: {} – {}",
            subory(c.dlhych_retazi),
            uvolnene(c.chvostovych_klastrov)
        ));
    }
    if c.zlych_odkazov > 0 {
        v.push(format!(
            "odkaz do voľného/chybného klastra alebo mimo: {} – reťaz ukončená",
            subory(c.zlych_odkazov)
        ));
    }
    if c.krizovych > 0 {
        v.push(format!("krížový odkaz: {} – neskorší skrátený pred spoločným klastrom", subory(c.krizovych)));
    }
    if c.sluciek > 0 {
        v.push(format!("slučka: {} – reťaz ukončená", subory(c.sluciek)));
    }
    if a.skratenych_velkosti > 0 {
        v.push(format!("veľkosť skrátená na dĺžku reťaze: {}", subory(a.skratenych_velkosti)));
    }
    if c.zlych_bodiek > 0 {
        v.push(format!("„.“/„..“ opravené: {}", c.zlych_bodiek));
    }
    if c.velkosti_priecinkov > 0 {
        v.push(format!("veľkosť priečinka vynulovaná: {}", c.velkosti_priecinkov));
    }
    if c.rozdielov_kopii > 0 {
        v.push(format!(
            "kópie FAT zjednotené podľa {}. kópie (líšili sa v {})",
            a.kopia + 1,
            if c.rozdielov_kopii == 1 {
                "1 zázname".into()
            } else {
                format!("{} záznamoch", c.rozdielov_kopii)
            }
        ));
    }
    if o.fsinfo {
        v.push(format!("FSInfo: voľných {}", klastre(o.po.volnych)));
    }
    if o.znacka {
        v.push("značka nečistého odpojenia zmazaná".into());
    }
    let mut t = format!(
        "opravené: {} · zapísaných {}",
        v.join("; "),
        tvar(o.zapisanych_sektorov, "sektor", "sektory", "sektorov")
    );
    if !a.zasahy.is_empty() {
        t += &format!(" · {}", a.zasahy.join("; "));
        if a.zasahov_spolu > a.zasahy.len() {
            t += &format!(" a ďalšie ({})", a.zasahov_spolu - a.zasahy.len());
        }
    }
    t
}

/// Dôvody, prečo sa neopravuje automaticky („stratený neprázdny priečinok …; …“).
pub fn popis_prekazok(a: &Analyza) -> String {
    let mut t = a.prekazky.join("; ");
    if a.prekazok_spolu > a.prekazky.len() {
        t += &format!(" a ďalšie ({})", a.prekazok_spolu - a.prekazky.len());
    }
    t
}

/// Krátky popis oddielu z oboch kontrol pre záznam: „FAT32 ✓ · voľných 59000 MB“, „FAT32 · POZOR: 2 stratené
/// reťaze (5 klastrov) · nečisto odpojený · voľných …“. `pripojeny_na_zapis` a `necisty_pri_pripojeni` ako
/// v [`crate::kontrola_fat::popis`].
pub fn popis(v: &Vysledok, a: &Analyza, pripojeny_na_zapis: bool, necisty_pri_pripojeni: bool) -> String {
    let mut c: Vec<String> = Vec::new();
    if a.chyba() {
        c.push(format!("POZOR: {}", popis_chyb(a)));
    }
    let necisty =
        if pripojeny_na_zapis { necisty_pri_pripojeni || v.fat_necisty } else { v.necisty() || a.necisty };
    if necisty {
        c.push(
            if a.chyba() {
                "nečisto odpojený"
            } else {
                "nečisto odpojený (súborový systém bez chýb)"
            }
            .to_string(),
        );
    }
    if v.fat_chyby_disku {
        c.push("značka chýb disku".into());
    }
    if v.chybnych_klastrov > 0 {
        c.push(format!("{} označených ako chybné", klastre(v.chybnych_klastrov)));
    }
    let volne =
        v.volnych.map(|n| format!(" · voľných {} MB", n * v.klaster_b / 1_000_000)).unwrap_or_default();
    if c.is_empty() {
        format!("{} ✓{volne}", v.typ)
    } else {
        format!("{} · {}{volne}", v.typ, c.join(" · "))
    }
}

#[cfg(test)]
mod skusky;
