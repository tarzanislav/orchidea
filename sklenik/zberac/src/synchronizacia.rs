//! Synchronizácia meraní medzi serverom zberača a záložným zberačom na PC (zrkadlo) – úloha A11, projektový
//! dokument `claude/server-zberaca.md`. Pojmy podľa `terminologia.md`: **server zberača meraní** (RPi č. 7),
//! **záložný zberač (zrkadlo)** na PC, **synchronizácia meraní**.
//!
//! Server (RPi č. 7, `--server`) prijíma merania krabičiek. Záložný zberač na PC ho nájde (vlastné hľadanie
//! [`HLADAM_SERVER`] – krabičky ho neposielajú), **krabičkám vtedy neodpovedá** a priečinky si zosynchronizuje:
//! čo má server navyše, stiahne; čo má PC navyše (prijaté, kým server nebežal), nahrá. Balíky aktualizácie nie.
//! Súbory meraní len pribúdajú na konci, preto sa prenáša len chýbajúci koniec – po kontrole odtlačku BLAKE3
//! spoločného začiatku. Ak sa začiatky líšia (obe strany prijali niečo iné), nič sa neprepíše: druhá verzia sa
//! uloží vedľa s príponou (`.zo-servera`, `.z-pc`). **Nič sa nemaže.**

use std::collections::BTreeMap;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sklenik_korene::zber::{self, Sprava};

/// Hľadanie servera zberača (posiela len záložný zberač na PC).
pub const HLADAM_SERVER: &str = "ORCHIDEA-ZBERAC-SERVER? 1";
/// Odpoveď servera: `ORCHIDEA-ZBERAC-SERVER 1 <port prenosu>`.
pub const SOM_SERVER: &str = "ORCHIDEA-ZBERAC-SERVER 1";
/// Najväčší kus súboru v jednom rámci.
pub const KUS: usize = 1 << 20;
const DENNIK: &str = "_dennik-zberaca.txt";
const PREHLAD: &str = "_prehlad.txt";
/// Na PC sa denník a prehľad servera ukladajú pod inými menami (každý zberač má svoje).
const DENNIK_SERVERA: &str = "_dennik-servera.txt";
const PREHLAD_SERVERA: &str = "_prehlad-servera.txt";

/// Bezpečná relatívna cesta v priečinku MERANIA (oddeľovač `/`; mená krabičiek a meraní majú medzery a diakritiku).
pub fn bezpecna(c: &str) -> bool {
    !c.is_empty()
        && c.len() <= 400
        && !c.starts_with('/')
        && !c.contains('\\')
        && !c.contains(':')
        && c.split('/').all(|k| !k.is_empty() && k != "." && k != ".." && !k.chars().any(char::is_control))
}

/// Programy, rozpísané súbory a priečinok balíkov aktualizácie, ako ich uvidí Windows: nerozlišuje veľkosť písmen, na
/// konci mena zahodí bodky a medzery a k menu pozná aj krátky tvar (`_AKTUA~1`).
fn vynechat_vo_windows(cesta: &str) -> bool {
    let ako_windows = |k: &str| k.trim_end_matches(['.', ' ']).to_lowercase();
    let meno = ako_windows(cesta.rsplit('/').next().unwrap_or(""));
    let prvy = cesta.split_once('/').map(|(p, _)| ako_windows(p)).unwrap_or_default();
    [".exe", ".stary", ".nainstalovane", ".tmp", ".cast"].iter().any(|p| meno.ends_with(p))
        || prvy == crate::aktualizacia::PRIECINOK
        || (prvy.starts_with('_') && prvy.contains('~'))
}

/// Súbory, ktoré sa nesynchronizujú (programy a ich zálohy, rozpísané súbory, balíky aktualizácie, H162: sloty
/// servera `.domov-od-pc/`). `_domov` tu nie je – ten vynecháva len PC ([`len_na_pc`]).
///
/// **Balíky aktualizácie (`_aktualizacia/`) sa medzi PC a serverom neprenášajú** (28. 11. 2026, 22:25): antivírus
/// na PC vyhodnotil zberač, ktorý po sieti prijímal programy (`init`, `orchidea-zberac` zo servera), ako škodlivý
/// a zmazal ho. Server si balíky sťahuje z GitHubu sám, PC ich dostáva ako doteraz (E).
///
/// Programy a `_aktualizacia/` spoznáva podľa pravidiel Windows ([`vynechat_vo_windows`]).
pub(crate) fn vynechat(cesta: &str) -> bool {
    let meno = cesta.rsplit('/').next().unwrap_or("");
    vynechat_vo_windows(cesta)
        // H240: balíky zip šetričov si zostaví každý zberač sám zo svojich obrázkov (veľké prepisované súbory)
        || cesta.starts_with(&format!(
            "{}/{}/",
            sklenik_korene::setrice::PRIECINOK_ZBERACA,
            sklenik_korene::setrice::PRIECINOK_BALICKOV
        ))
        // spotreba limitu z okna zberača patrí len tomuto PC – na server ani späť (vlastník 29. 11. 2026)
        || cesta == crate::sklad::SPOTREBA_LIMITU
        // H162: balík `_domov` drží server v slotoch `.domov-od-pc/` – na PC sa neprenášajú (meno bez `_` – pravidlo
        // nižšie, tu ešte výslovne)
        || cesta.split('/').next().is_some_and(|p| p == crate::domov::ULOZENY)
        // A11: riadiace súbory správcu systému na karte servera (VIDEO-BEZI.TXT, JADRA-SPANOK.TXT …) – patria karte
        || (!cesta.contains('/') && meno.ends_with(".TXT") && meno == meno.to_uppercase())
        // v koreni MERANIA sa prenášajú len súbory zberača (`_…`) a priečinky krabičiek („NN názov (adresa)“);
        // iné (stiahnuté a rozbalené balíky a pod. – 29. 11. 2026 sa po zmazaní na PC vrátili zo servera) nie
        // H306: denníky a súhrny dní v koreni (Hýfa, robot, merač internetu, chyby) sa prenášajú – do H306 ostávali
        // len na karte servera 07 (meno bez `_`)
        // H342: aj ich kópie pri konflikte (`.zo-servera`, `.zo-servera-2` …, `.z-pc`) – inak ich zoznam PC nevidel
        // a synchronizácia ich každú minútu sťahovala znova od nuly („má N B, nie 0 B“ – 20. 12. 2026)
        || (!cesta.contains('/') && !meno.starts_with('_') && !denny_subor(povodne_meno_kopie(meno).unwrap_or(meno)))
        || cesta.split_once('/').is_some_and(|(prvy, _)| !prvy.starts_with('_') && !prvy.contains('('))
        // H360: z `_externe/` len surové (zašifrované) správy `SIFRA_…` – dešifrované `HLASENIA_…` ostávajú na PC,
        // stav servera a PC tam, kde vznikli
        || sklenik_korene::hlasenia::nesynchronizovat(cesta)
}

/// **H342:** kópia súboru uložená pri konflikte (`<meno>.zo-servera`, `<meno>.zo-servera-<n>`, `<meno>.z-pc`) →
/// pôvodné meno; iné meno → `None`.
pub fn povodne_meno_kopie(meno: &str) -> Option<&str> {
    if let Some(z) = meno.strip_suffix(".z-pc") {
        return Some(z);
    }
    let (z, za) = meno.rsplit_once(".zo-servera")?;
    let poradie = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    (za.is_empty() || za.strip_prefix('-').is_some_and(poradie)).then_some(z)
}

/// **H342:** kópia verzie servera pri konflikte (`.zo-servera`, `.zo-servera-<n>`) – PC ju nikdy nenahráva.
fn kopia_zo_servera(c: &str) -> bool {
    !c.ends_with(".z-pc") && povodne_meno_kopie(c).is_some()
}

/// **H306:** denník alebo súhrn dňa v koreni priečinka meraní (`HYFA_DENNIK_…txt`, `SIET_INTERNET_SUHRN_…txt` …) –
/// synchronizuje sa ako súbory zberača.
pub fn denny_subor(meno: &str) -> bool {
    [
        "ROBOT_DENNIK_",
        "ROBOT_SUHRN_",
        "HYFA_DENNIK_",
        "HYFA_SUHRN_",
        "SIET_INTERNET_",
        "CHYBY_DENNIK_",
        "CHYBY_SUHRN_",
    ]
    .iter()
    .any(|p| meno.starts_with(p))
        && meno.ends_with(".txt")
        && !meno.contains(['/', '\\'])
}

/// **H212 – prepisované súbory** (`_verejne-zoznamy/…` – výťah verejných zoznamov z krabičky vlastníka,
/// [`crate::verejne`]): zberač ich prepisuje, nielen predlžuje. Server ich v zozname súborov dá len zberaču na PC, ktorý
/// pošle [`POLE_PREPISOVANE`] (riadok `veľkosť<TAB>cesta<TAB>odtlačok BLAKE3 celého súboru`); PC si zmenený súbor
/// stiahne celý a nahradí ním svoj, **nikdy ho nenahráva** (server ich nahratím neprijme). Starý PC ich nevidí –
/// inak by pri každej zmene vznikla kópia `.zo-servera` a riadok konfliktu pri každej synchronizácii (H167 K1).
pub fn prepisovany(cesta: &str) -> bool {
    cesta.split('/').next().is_some_and(|p| p.eq_ignore_ascii_case(sklenik_korene::verejne::PRIECINOK))
        // H484: ZOZNAM.TXT pozadí šetriča sa prepisuje (obrázky staršie ako 120 dní a nad limit preč)
        || cesta == zoznam_pozadi()
}

/// H484: cesta ZOZNAM.TXT pozadí šetriča v priečinku meraní.
fn zoznam_pozadi() -> String {
    format!("{}/{}", sklenik_korene::pozadia_tmdb::PRIECINOK_ZBERACA, sklenik_korene::pozadia_tmdb::ZOZNAM)
}

/// **H484 – len server → PC:** priečinok pozadí šetriča (`_setric-pozadia/`) plní len server zberača; PC ho nikdy
/// nenahráva (obrázok, ktorý server po 120 dňoch zmazal, by sa inak vrátil) a server nahratie odmietne.
pub fn len_zo_servera(cesta: &str) -> bool {
    cesta
        .split('/')
        .next()
        .is_some_and(|p| p.eq_ignore_ascii_case(sklenik_korene::pozadia_tmdb::PRIECINOK_ZBERACA))
}

/// H212: pole žiadosti `zoznam` – zberač na PC vie prepisované súbory ([`prepisovany`]).
pub const POLE_PREPISOVANE: &str = "prepisovane";

/// H212: prepisované súbory priečinka MERANIA: (cesta, veľkosť, odtlačok BLAKE3 celého súboru šestnástkovo).
pub fn zoznam_prepisovanych(koren: &Path) -> Vec<(String, u64, String)> {
    zoznam_vsetkych(koren)
        .into_iter()
        .filter(|(c, _)| prepisovany(c))
        .filter_map(|(c, _)| {
            let d = fs::read(cesta_v(koren, &c)).ok()?;
            Some((c, d.len() as u64, hex(&sklenik_korene::aktualizacia::odtlacok(&d))))
        })
        .collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// **H162/H167 – `_domov` len na PC (zrkadlo):** meno a ikonu dlaždíc S2 a S3 vlastník mení na PC – súbory sa
/// prepisujú, nielen rastú; synchronizácia by na PC priniesla kópie `.zo-servera`. Nový PC preto `_domov` v **oboch
/// smeroch** ignoruje (nič nenahrá, nič nestiahne, žiadny riadok) a balík posiela serveru len cez `domov-odtlacok`
/// a `domov-nastav` (`domov.rs`). **Server `_domov` ďalej prijíma, vydáva a uvádza v zozname ako doteraz** – starý
/// zberač na PC (pred H162) ho nahráva; keby ho server odmietal, starý PC by každú minútu skúšal znova a obe strany
/// by písali riadky (nález H167).
pub fn len_na_pc(cesta: &str) -> bool {
    cesta.split('/').next().is_some_and(|p| p.eq_ignore_ascii_case(sklenik_korene::domov::PRIECINOK))
}

/// Všetky súbory priečinka MERANIA: cesta (oddeľovač `/`) → veľkosť. H212: bez prepisovaných ([`prepisovany`]) –
/// tie idú zvlášť ([`zoznam_prepisovanych`]).
pub fn zoznam(koren: &Path) -> BTreeMap<String, u64> {
    let mut v = zoznam_vsetkych(koren);
    v.retain(|c, _| !prepisovany(c));
    v
}

/// Všetky súbory priečinka MERANIA vrátane prepisovaných.
fn zoznam_vsetkych(koren: &Path) -> BTreeMap<String, u64> {
    fn prejdi(d: &Path, pred: &str, hlbka: usize, v: &mut BTreeMap<String, u64>) {
        let Ok(it) = fs::read_dir(d) else { return };
        for e in it.flatten() {
            let meno = e.file_name().to_string_lossy().to_string();
            let cesta = if pred.is_empty() { meno } else { format!("{pred}/{meno}") };
            match e.file_type() {
                Ok(t) if t.is_dir() && hlbka < 6 => prejdi(&e.path(), &cesta, hlbka + 1, v),
                Ok(t) if t.is_file() && !vynechat(&cesta) && bezpecna(&cesta) => {
                    v.insert(cesta, e.metadata().map(|m| m.len()).unwrap_or(0));
                }
                _ => {}
            }
        }
    }
    let mut v = BTreeMap::new();
    prejdi(koren, "", 0, &mut v);
    v
}

fn cesta_v(koren: &Path, c: &str) -> PathBuf {
    c.split('/').fold(koren.to_path_buf(), |p, k| p.join(k))
}

/// Odtlačok prvých `po` bajtov súboru (BLAKE3, šestnástkovo).
pub fn odtlacok_zaciatku(koren: &Path, c: &str, po: u64) -> io::Result<String> {
    let mut f = fs::File::open(cesta_v(koren, c))?;
    let mut d = Vec::new();
    (&mut f).take(po).read_to_end(&mut d)?;
    if (d.len() as u64) < po {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "súbor je kratší"));
    }
    Ok(sklenik_korene::aktualizacia::odtlacok(&d).iter().map(|b| format!("{b:02x}")).collect())
}

/// Kus súboru `[od, od + kolko)` (najviac [`KUS`]).
pub fn kus(koren: &Path, c: &str, od: u64, kolko: usize) -> io::Result<Vec<u8>> {
    let mut f = fs::File::open(cesta_v(koren, c))?;
    f.seek(SeekFrom::Start(od))?;
    let mut d = Vec::new();
    f.take(kolko.min(KUS) as u64).read_to_end(&mut d)?;
    Ok(d)
}

/// Pripojí `data` na koniec súboru, ak má presne `od` bajtov (inak chyba – nič sa neprepíše).
pub fn pripoj(koren: &Path, c: &str, od: u64, data: &[u8]) -> io::Result<()> {
    let p = cesta_v(koren, c);
    let dlzka = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
    if dlzka != od {
        return Err(io::Error::other(format!("{c}: má {dlzka} B, nie {od} B")));
    }
    if let Some(d) = p.parent() {
        fs::create_dir_all(d)?;
    }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(&p)?;
    f.write_all(data)?;
    f.sync_all()
}

/// Odpoveď servera na žiadosti záložného zberača, ktoré vracajú bajty (`zoznam`, `subor`, `odtlacok`).
pub fn odpoved_bajty(koren: &Path, s: &Sprava) -> Result<Vec<u8>, String> {
    let c = s.pole("cesta").unwrap_or("");
    let cislo = |k: &str| s.pole(k).and_then(|x| x.parse::<u64>().ok()).ok_or(format!("chýba {k}"));
    match s.pole("ziadost") {
        Some("zoznam") => {
            let mut t = zoznam(koren).iter().map(|(c, v)| format!("{v}\t{c}\n")).collect::<String>();
            // H212: prepisované súbory s odtlačkom – len zberaču na PC, ktorý ich vie
            if s.pole(POLE_PREPISOVANE) == Some("1") {
                for (c, v, o) in zoznam_prepisovanych(koren) {
                    t += &format!("{v}\t{c}\t{o}\n");
                }
            }
            Ok(t.into_bytes())
        }
        Some("subor") if bezpecna(c) && !vynechat(c) => {
            kus(koren, c, cislo("od")?, cislo("kolko")? as usize).map_err(|e| e.to_string())
        }
        Some("odtlacok") if bezpecna(c) => {
            odtlacok_zaciatku(koren, c, cislo("po")?).map(String::into_bytes).map_err(|e| e.to_string())
        }
        _ => Err("neplatná žiadosť záložného zberača".into()),
    }
}

/// **H327:** doterajšiu kópiu denníka alebo prehľadu servera odloží ako `<meno>.stary-<dĺžka>` – a keď také meno už
/// je (rovnako dlhá staršia kópia), ako `.stary-<dĺžka>-2`, `-3`… Samotné `rename` by existujúci súbor ticho
/// prepísalo, teda zmazalo; v priečinku meraní sa nič nemaže. Keď sa voľné meno nenájde, kópia ostane na mieste.
fn odloz_staru_kopiu(koren: &Path, miestna: &str, dlzka: u64) {
    for poradie in 1..=1000u32 {
        let pripona = if poradie > 1 { format!("-{poradie}") } else { String::new() };
        let ciel = cesta_v(koren, &format!("{miestna}.stary-{dlzka}{pripona}"));
        if ciel.symlink_metadata().is_err() {
            let _ = fs::rename(cesta_v(koren, miestna), ciel);
            return;
        }
    }
}

/// Nahratie od záložného zberača (len na serveri): koniec súboru, alebo zoznam zariadení na zlúčenie.
pub fn nahraj(koren: &Path, zoznam_zariadeni: &crate::zoznam::Zoznam, s: &Sprava) -> Result<String, String> {
    let c = s.pole("cesta").unwrap_or("");
    if c == crate::zoznam::SUBOR {
        // A11: čísla a názvy z PC platia; priečinky, ktoré server očísloval inak, sa premenujú (obsah sa zlúči)
        let n = zoznam_zariadeni.prevezmi(&String::from_utf8_lossy(&s.obsah)).map_err(|e| e.to_string())?;
        // vždy – priečinky so starým číslom mohli prísť aj zo staršieho zberača na PC
        // H327: `nahraj` beží len na serveri – jemu vlastník zlúčenie s odstránením rovnakých kópií povolil
        crate::sklad::premenuj(koren, &zoznam_zariadeni.polozky(), true);
        return Ok(format!("ok zlucenych={n}"));
    }
    // H212: prepisované súbory idú len zo servera na PC
    if !bezpecna(c)
        || vynechat(c)
        || prepisovany(c)
        || len_zo_servera(c)
        || [DENNIK, PREHLAD, DENNIK_SERVERA, PREHLAD_SERVERA].contains(&c)
    {
        return Err(format!("cesta {c} sa nenahráva"));
    }
    // zdvojený priečinok krabičky (iné číslo alebo názov než v zozname) sa neprenáša – starší zberač na PC by ho inak
    // nahrával stále znova (29. 11. 2026)
    if crate::sklad::zdvojeny(c, &zoznam_zariadeni.polozky()) {
        return Err(format!("cesta {c} je v zdvojenom priečinku – nenahráva sa"));
    }
    let od = s.pole("od").and_then(|x| x.parse().ok()).ok_or("chýba od")?;
    pripoj(koren, c, od, &s.obsah).map_err(|e| e.to_string())?;
    Ok("ok".into())
}

/// Jedinečné nonce pre rámce záložného zberača: náhodný základ z operačného systému (kľúče hašovania `RandomState`) + počítadlo.
pub struct Nonce {
    zaklad: [u8; 12],
    pocitadlo: u64,
}

impl Default for Nonce {
    fn default() -> Self {
        let mut zaklad = [0u8; 12];
        for (i, kus) in zaklad.chunks_mut(6).enumerate() {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_usize(i);
            h.write_u128(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos(),
            );
            kus.copy_from_slice(&h.finish().to_le_bytes()[..6]);
        }
        Nonce { zaklad, pocitadlo: 0 }
    }
}

impl Nonce {
    pub fn dalsi(&mut self) -> [u8; 12] {
        self.pocitadlo += 1;
        let mut n = self.zaklad;
        for (x, b) in n[4..].iter_mut().zip(self.pocitadlo.to_le_bytes()) {
            *x ^= b;
        }
        n
    }
}

/// Výsledok jednej synchronizácie.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Vysledok {
    pub stiahnute_b: u64,
    pub nahrate_b: u64,
    pub suborov: usize,
    pub konflikty: Vec<String>,
}

/// Spojenie záložného zberača so serverom (vymeniteľné v skúškach).
pub trait Server {
    fn bajty(&mut self, s: &Sprava) -> Result<Vec<u8>, String>;
    fn text(&mut self, s: &Sprava) -> Result<String, String>;
}

/// Skutočný server cez sieť (rámce overené kľúčom domácnosti).
pub struct SietovyServer {
    pub adresa: SocketAddr,
    pub kluc: [u8; 32],
    pub nonce: Nonce,
}

impl Server for SietovyServer {
    fn bajty(&mut self, s: &Sprava) -> Result<Vec<u8>, String> {
        zber::poziadaj(self.adresa, &self.kluc, &self.nonce.dalsi(), s, Duration::from_secs(30))
    }
    fn text(&mut self, s: &Sprava) -> Result<String, String> {
        zber::posli(self.adresa, &self.kluc, &self.nonce.dalsi(), s, Duration::from_secs(30))
    }
}

/// Nájde server zberača: hľadanie [`HLADAM_SERVER`] na všetky `ciele` (PC: `ff02::1` na každom rozhraní),
/// prvá odpoveď [`SOM_SERVER`] dá adresu prenosu (odosielateľ odpovede s portom z nej).
pub fn najdi_server(ciele: &[SocketAddr], cakaj: Duration) -> Option<SocketAddr> {
    let s = std::net::UdpSocket::bind("[::]:0").or_else(|_| std::net::UdpSocket::bind("0.0.0.0:0")).ok()?;
    s.set_read_timeout(Some(cakaj)).ok()?;
    for c in ciele {
        let _ = s.send_to(HLADAM_SERVER.as_bytes(), c);
    }
    let koniec = std::time::Instant::now() + cakaj;
    let mut b = [0u8; 128];
    while std::time::Instant::now() < koniec {
        let Ok((n, mut od)) = s.recv_from(&mut b) else { break };
        if let Some(port) = std::str::from_utf8(&b[..n])
            .ok()
            .and_then(|t| t.strip_prefix(SOM_SERVER))
            .and_then(|z| z.trim().parse::<u16>().ok())
        {
            od.set_port(port);
            return Some(od);
        }
    }
    None
}

/// Ciele hľadania servera na PC: `ff02::1` (všetky uzly miestnej linky) na rozhraniach 1–32 – Windows aj Linux
/// potrebujú pri adrese miestnej linky číslo rozhrania; neexistujúce rozhrania vrátia chybu a preskočia sa.
pub fn ciele_hladania(port: u16) -> Vec<SocketAddr> {
    let vsetky = std::net::Ipv6Addr::new(0xff02, 0, 0, 0, 0, 0, 0, 1);
    (1..=32).map(|i| SocketAddr::V6(std::net::SocketAddrV6::new(vsetky, port, 0, i))).collect()
}

fn ziadost(z: &str) -> Sprava {
    Sprava::nova().s("ziadost", z)
}

/// Stiahne zo servera `[od, do_)` súboru `c` a pripojí ho k miestnemu súboru `miestna`.
fn stiahni<S: Server>(
    sv: &mut S,
    koren: &Path,
    c: &str,
    miestna: &str,
    od: u64,
    do_: u64,
) -> Result<u64, String> {
    let mut pos = od;
    while pos < do_ {
        let kolko = ((do_ - pos) as usize).min(KUS);
        let d = sv.bajty(
            &ziadost("subor").s("cesta", c).s("od", &pos.to_string()).s("kolko", &kolko.to_string()),
        )?;
        if d.is_empty() {
            return Err(format!("{c}: server vrátil prázdny kus"));
        }
        pripoj(koren, miestna, pos, &d).map_err(|e| e.to_string())?;
        pos += d.len() as u64;
    }
    Ok(pos - od)
}

/// Nahrá na server `[od, do_)` miestneho súboru `miestna` ako `c`.
fn nahraj_na<S: Server>(
    sv: &mut S,
    koren: &Path,
    miestna: &str,
    c: &str,
    od: u64,
    do_: u64,
) -> Result<u64, String> {
    let mut pos = od;
    while pos < do_ {
        let d = kus(koren, miestna, pos, ((do_ - pos) as usize).min(KUS)).map_err(|e| e.to_string())?;
        if d.is_empty() {
            break;
        }
        let r = sv.text(&ziadost("nahraj").s("cesta", c).s("od", &pos.to_string()).s_obsahom(d.clone()))?;
        if !r.starts_with("ok") {
            return Err(format!("{c}: {r}"));
        }
        pos += d.len() as u64;
    }
    Ok(pos - od)
}

/// Rovnaký začiatok dĺžky `po` na oboch stranách?
fn rovnaky_zaciatok<S: Server>(sv: &mut S, koren: &Path, c: &str, po: u64) -> Result<bool, String> {
    if po == 0 {
        return Ok(true);
    }
    let vzdialeny = sv.bajty(&ziadost("odtlacok").s("cesta", c).s("po", &po.to_string()))?;
    let miestny = odtlacok_zaciatku(koren, c, po).map_err(|e| e.to_string())?;
    Ok(vzdialeny == miestny.as_bytes())
}

/// Obojsmerná synchronizácia priečinka MERANIA na PC (`koren`) so serverom. H167: `_domov` sa neprenáša ani jedným
/// smerom ([`len_na_pc`]).
pub fn synchronizuj<S: Server>(sv: &mut S, koren: &Path) -> Result<Vysledok, String> {
    synchronizuj_s(sv, koren, true)
}

/// [`synchronizuj`]; `bez_domova = false` = správanie zberača na PC pred H162 (`_domov` ako ostatné súbory) – len
/// skúšky kompatibility starý PC × nový server.
fn synchronizuj_s<S: Server>(sv: &mut S, koren: &Path, bez_domova: bool) -> Result<Vysledok, String> {
    let preskoc = |c: &str| bez_domova && len_na_pc(c);
    let mut v = Vysledok::default();
    let mut konflikt = std::collections::BTreeSet::new();
    let text = String::from_utf8(sv.bajty(&ziadost("zoznam").s(POLE_PREPISOVANE, "1"))?)
        .map_err(|_| "zoznam nie je text")?;
    // H212: prepisované súbory (tri polia – s odtlačkom) zvlášť; dvojpoľové riadky ako doteraz
    let prepisovane: BTreeMap<String, (u64, String)> = text
        .lines()
        .filter_map(|r| {
            let mut p = r.split('\t');
            let (d, c, o) = (p.next()?, p.next()?, p.next()?);
            Some((c.to_string(), (d.parse().ok()?, o.to_string())))
        })
        .filter(|(c, _)| bezpecna(c) && prepisovany(c) && !vynechat(c))
        .collect();
    let vzdialene: BTreeMap<String, u64> = text
        .lines()
        .filter_map(|r| r.split_once('\t'))
        .filter_map(|(d, c)| Some((c.to_string(), d.parse().ok()?)))
        .filter(|(c, _)| bezpecna(c) && !preskoc(c) && !prepisovany(c))
        .collect();
    // zoznam zariadení: zlúčiť oboma smermi (čísla krabičiek ostanú rovnaké)
    if let Some(&d) = vzdialene.get(crate::zoznam::SUBOR) {
        let t = String::from_utf8_lossy(&stiahni_cele(sv, crate::zoznam::SUBOR, d)?).to_string();
        let z = crate::zoznam::Zoznam::otvor(koren).map_err(|e| e.to_string())?;
        z.zluc(&t).map_err(|e| e.to_string())?;
        // priečinky so starým číslom alebo názvom (aj stiahnuté zo servera, ktorý očísloval inak) → podľa zoznamu PC
        // H327: toto je strana PC – presúva a zlučuje, ale nič nemaže (výnimku má len server)
        crate::sklad::premenuj(koren, &z.polozky(), false);
    }
    // zdvojené priečinky krabičiek (iné číslo alebo názov než v zozname) sa neprenášajú ani jedným smerom; rovnaké
    // kópie z nich odstráni zlúčenie na serveri (`sklad::premenuj` – rozhodnutie vlastníka 29. 11. 10:23), samotná
    // synchronizácia nič nemaže
    let polozky = crate::zoznam::Zoznam::otvor(koren).map(|z| z.polozky()).unwrap_or_default();
    let zdvojeny = |c: &str| crate::sklad::zdvojeny(c, &polozky);
    // až po premenovaní podľa zoznamu – presunuté merania sa prenesú pod správnou cestou
    let miestne: BTreeMap<String, u64> = zoznam(koren).into_iter().filter(|(c, _)| !preskoc(c)).collect();
    if let Ok(t) = fs::read(koren.join(crate::zoznam::SUBOR)) {
        let r = sv.text(&ziadost("nahraj").s("cesta", crate::zoznam::SUBOR).s_obsahom(t))?;
        if !r.starts_with("ok") {
            v.konflikty.push(format!("{}: {r}", crate::zoznam::SUBOR));
        }
    }
    // server → PC
    for (c, &dv) in &vzdialene {
        // čo PC nesynchronizuje, nesťahuje ani zo staršieho servera (28. 11. 2026: server 70c86f6 ponúkal
        // _aktualizacia/…, PC ho nemá v zozname → „má 2963960 B, nie 0 B“ zastavilo synchronizáciu)
        if vynechat(c) || zdvojeny(c) {
            continue;
        }
        let miestna = match c.as_str() {
            DENNIK => DENNIK_SERVERA,
            PREHLAD => PREHLAD_SERVERA,
            x if x == crate::zoznam::SUBOR || x.ends_with(".z-pc") => continue,
            x => x,
        };
        let mut dm = miestne.get(miestna).copied().unwrap_or(0);
        if dv <= dm && miestna == c {
            continue;
        }
        // denník alebo prehľad servera kratší ako kópia na PC = server začal odznova (nová karta, 29. 11. 2026) –
        // doterajšia kópia ostane ako .stary-<dĺžka>, stiahne sa nová
        if miestna != c && dv < dm {
            odloz_staru_kopiu(koren, miestna, dm);
            dm = 0;
        }
        if dv > dm {
            if miestna != c || rovnaky_zaciatok(sv, koren, c, dm)? {
                if miestna != c && !rovnaky_zaciatok_server_miestny(sv, koren, c, miestna, dm)? {
                    // denník servera sa po 4 MiB začína odznova – vtedy začneme aj my novú kópiu
                    odloz_staru_kopiu(koren, miestna, dm);
                    v.stiahnute_b += stiahni(sv, koren, c, miestna, 0, dv)?;
                } else {
                    v.stiahnute_b += stiahni(sv, koren, c, miestna, dm, dv)?;
                }
                v.suborov += 1;
            } else {
                // H342: o existencii kópie rozhoduje disk, nie zoznam `miestne`; riadok len pri novej kópii
                if let Some(vedla) = uloz_zo_servera(sv, koren, c, dv, &mut v)? {
                    v.konflikty.push(format!("{c}: iný začiatok – verzia servera uložená ako {vedla}"));
                }
                konflikt.insert(c.clone());
            }
        }
    }
    // H212: prepisované súbory – zmenený (iná veľkosť alebo odtlačok) sa stiahne celý vedľa a nahradí miestny
    for (c, (dv, ov)) in &prepisovane {
        let miestny = fs::read(cesta_v(koren, c)).ok();
        if miestny
            .as_ref()
            .is_some_and(|d| d.len() as u64 == *dv && hex(&sklenik_korene::aktualizacia::odtlacok(d)) == *ov)
        {
            continue;
        }
        // nález H218 N2: chyba jedného prepisovaného súboru (Windows – súbor otvorený inou aplikáciou, server ho
        // medzitým zmenil) nezastaví synchronizáciu meraní; stiahnutý celok sa pred nahradením overí odtlačkom
        let docasny = format!("{c}.cast");
        let mut jeden = || -> Result<u64, String> {
            let _ = fs::remove_file(cesta_v(koren, &docasny));
            pripoj(koren, &docasny, 0, &[]).map_err(|e| e.to_string())?;
            let b = stiahni(sv, koren, c, &docasny, 0, *dv)?;
            let d = fs::read(cesta_v(koren, &docasny)).map_err(|e| format!("{c}: {e}"))?;
            if d.len() as u64 != *dv || hex(&sklenik_korene::aktualizacia::odtlacok(&d)) != *ov {
                return Err(format!("{c}: odtlačok stiahnutého súboru nesedí (server ho medzitým zmenil)"));
            }
            fs::rename(cesta_v(koren, &docasny), cesta_v(koren, c)).map_err(|e| format!("{c}: {e}"))?;
            Ok(b)
        };
        match jeden() {
            Ok(b) => {
                v.stiahnute_b += b;
                v.suborov += 1;
            }
            Err(e) => {
                let _ = fs::remove_file(cesta_v(koren, &docasny));
                v.konflikty.push(format!("{e} – preskočené"));
            }
        }
    }
    // PC → server (merania prijaté, kým server nebežal)
    let mut na_server: Vec<(&String, u64)> = miestne
        .iter()
        .filter(|(c, _)| {
            ![DENNIK, PREHLAD, DENNIK_SERVERA, PREHLAD_SERVERA, crate::zoznam::SUBOR].contains(&c.as_str())
                && !c.contains(".stary-")
                && !kopia_zo_servera(c)
                && !zdvojeny(c)
                && !len_zo_servera(c)
        })
        .map(|(c, &d)| (c, d))
        .collect();
    na_server.sort_by_key(|(c, _)| c.ends_with("/popis.txt"));
    for (c, dm) in na_server {
        let dv = vzdialene.get(c.as_str()).copied().unwrap_or(0);
        if dm <= dv && !konflikt.contains(c) {
            continue;
        }
        // súbor, ktorý server odmietne („chyba …“ – napr. starší zberač na PC posiela, čo novší server neberie),
        // sa preskočí; ostatné sa prenesú (28. 11. 2026: VIDEO-BEZI.TXT zastavil celú synchronizáciu)
        let odmietnuty = |e: &String, cesta: &str| e.starts_with(&format!("{cesta}: chyba"));
        if !konflikt.contains(c) && (dv == 0 || rovnaky_zaciatok(sv, koren, c, dv)?) {
            match nahraj_na(sv, koren, c, c, dv, dm) {
                Ok(b) => {
                    v.nahrate_b += b;
                    v.suborov += 1;
                }
                Err(e) if odmietnuty(&e, c) => v.konflikty.push(format!("{e} – preskočené")),
                Err(e) => return Err(e),
            }
        } else {
            let vedla = format!("{c}.z-pc");
            // H342: kópia na serveri s rovnakým začiatkom sa len doplní o koniec; s iným obsahom ostane, ako je
            let (od, nova) = match vzdialene.get(&vedla) {
                None => (0, true),
                Some(&dz) if dz < dm && rovnaky_zaciatok_miestny_server(sv, koren, c, &vedla, dz) => {
                    (dz, false)
                }
                Some(_) => continue,
            };
            match nahraj_na(sv, koren, c, &vedla, od, dm) {
                Ok(b) => v.nahrate_b += b,
                Err(e) if odmietnuty(&e, &vedla) => {
                    // riadok len raz – pri prvom pokuse
                    if nova {
                        v.konflikty.push(format!("{e} – preskočené"));
                    }
                    continue;
                }
                Err(e) => return Err(e),
            }
            // H342: riadok o konflikte len pri novej kópii (nie každú minútu)
            if nova && !konflikt.contains(c) {
                v.konflikty.push(format!("{c}: iný začiatok – verzia PC nahratá ako {vedla}"));
            }
        }
    }
    Ok(v)
}

fn stiahni_cele<S: Server>(sv: &mut S, c: &str, d: u64) -> Result<Vec<u8>, String> {
    let mut v = Vec::new();
    while (v.len() as u64) < d {
        let k = sv.bajty(
            &ziadost("subor").s("cesta", c).s("od", &v.len().to_string()).s("kolko", &KUS.to_string()),
        )?;
        if k.is_empty() {
            break;
        }
        v.extend(k);
    }
    Ok(v)
}

/// **H342:** verzia servera pri konflikte vedľa miestneho súboru `c`. O existencii kópie rozhoduje disk (20. 12. 2026
/// kópiu denníka Hýfy v koreni zoznam PC nevidel, synchronizácia ju sťahovala znova od nuly a každú minútu skončila
/// chybou). Existujúca kópia `.zo-servera` (aj `-2`, `-3` …) s rovnakým začiatkom ako súbor na serveri sa len doplní
/// o chýbajúci koniec (rovnaká = nič); kópia s iným obsahom ostane a verzia servera sa uloží pod ďalším voľným menom.
/// Nič sa neprepíše ani nezmaže. Vráti meno novej kópie; `None` = doplnená či rovnaká existujúca (bez riadku).
fn uloz_zo_servera<S: Server>(
    sv: &mut S,
    koren: &Path,
    c: &str,
    dv: u64,
    v: &mut Vysledok,
) -> Result<Option<String>, String> {
    for poradie in 1..=1000u32 {
        let vedla = if poradie > 1 { format!("{c}.zo-servera-{poradie}") } else { format!("{c}.zo-servera") };
        let p = cesta_v(koren, &vedla);
        match p.symlink_metadata() {
            Err(_) => {
                // rozpísaný kus (`.cast`) – len dočasný súbor, nie meranie
                let _ = fs::remove_file(p.with_extension("cast"));
                v.stiahnute_b += stiahni(sv, koren, c, &vedla, 0, dv)?;
                return Ok(Some(vedla));
            }
            Ok(m)
                if m.is_file()
                    && m.len() <= dv
                    && rovnaky_zaciatok_server_kopia(sv, koren, c, &vedla, m.len()) =>
            {
                if m.len() < dv {
                    v.stiahnute_b += stiahni(sv, koren, c, &vedla, m.len(), dv)?;
                }
                return Ok(None);
            }
            Ok(_) => {}
        }
    }
    // 1000 rôznych kópií – nič nové sa neuloží, synchronizácia pokračuje
    Ok(None)
}

/// H342: súbor `c` na serveri a miestna kópia `kopia` majú rovnakých prvých `po` bajtov? Chyba = nie.
fn rovnaky_zaciatok_server_kopia<S: Server>(sv: &mut S, koren: &Path, c: &str, kopia: &str, po: u64) -> bool {
    po == 0 || rovnaky_zaciatok_server_miestny(sv, koren, c, kopia, po).unwrap_or(false)
}

/// H342: miestny súbor `c` a kópia `kopia` na serveri majú rovnakých prvých `po` bajtov? Chyba = nie.
fn rovnaky_zaciatok_miestny_server<S: Server>(
    sv: &mut S,
    koren: &Path,
    c: &str,
    kopia: &str,
    po: u64,
) -> bool {
    if po == 0 {
        return true;
    }
    let Ok(vzdialeny) = sv.bajty(&ziadost("odtlacok").s("cesta", kopia).s("po", &po.to_string())) else {
        return false;
    };
    odtlacok_zaciatku(koren, c, po).is_ok_and(|m| vzdialeny == m.as_bytes())
}

/// Denník a prehľad servera majú na PC iné meno – začiatok sa porovná so začiatkom miestnej kópie.
fn rovnaky_zaciatok_server_miestny<S: Server>(
    sv: &mut S,
    koren: &Path,
    c: &str,
    miestna: &str,
    po: u64,
) -> Result<bool, String> {
    if po == 0 {
        return Ok(true);
    }
    let vzdialeny = sv.bajty(&ziadost("odtlacok").s("cesta", c).s("po", &po.to_string()));
    let Ok(vzdialeny) = vzdialeny else { return Ok(false) };
    let miestny = odtlacok_zaciatku(koren, miestna, po).map_err(|e| e.to_string())?;
    Ok(vzdialeny == miestny.as_bytes())
}

// ---------------------------------------------------------------- R272: nový zberač pre Windows zo servera

/// **H505:** čo zberač na PC vie o prevzatí medzi synchronizáciami – odmietnutá verzia sa nesťahuje dokola.
#[derive(Debug, Default)]
pub struct Prevzatie {
    odmietnuta: Option<(String, std::time::Instant)>,
}

/// Odmietnutá verzia sa skúsi znova najskôr po tomto čase (len popis a podpis, 15 kB) – podpis môže prísť neskôr.
const ZNOVA_ODMIETNUTA: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// Zberač, ktorý si verziu preberá ([`prevezmi_zberac`]).
#[derive(Debug, Clone, Copy)]
pub struct Zberac<'a> {
    pub arch: &'a str,
    pub verzia: &'a str,
    pub cas: u64,
    /// Kľúče vydavateľa (program: `kanal::VEREJNY_KLUC`).
    pub kluce: &'a orchidea_kryptografia::dvojpodpis::VerejneKluce<'a>,
}

/// Zberač na PC si zo servera prevezme novšiu verziu zberača (balík `zberac-<arch>` – zberač a Zapisovač), ak ju
/// server má: popis a podpis (**H505:** podpis a vek sa overia tu, server nerozhoduje), potom súbory po kusoch do
/// `_aktualizacia\.nove-zberac-<arch>\`, každý overený BLAKE3 podľa popisu, nakoniec výmena priečinka naraz (predošlý
/// balík ostane ako `.predosla-…` do ďalšej výmeny). Nič sa nespúšťa – inštaláciu urobí
/// [`crate::aktualizacia::nainstaluj`]. Vráti verziu, ak sa prevzala nová.
pub fn prevezmi_zberac<S: Server>(
    sv: &mut S,
    koren: &Path,
    z: &Zberac<'_>,
    stav: &mut Prevzatie,
) -> Result<Option<String>, String> {
    use sklenik_korene::aktualizacia::{KUS_B, NIE_JE_V_BALIKU, POPIS, odtlacok};
    use sklenik_korene::podpis_balika;
    let arch = z.arch;
    let akt = koren.join(crate::aktualizacia::PRIECINOK);
    let podpisy = podpis_balika::Stav::citaj(&akt);
    let otazka = ziadost("ponuka-zberaca").s("arch", arch).s("verzia", z.verzia).s("cas", &z.cas.to_string());
    let t = sv.text(&if podpisy.povinny { otazka.s(podpis_balika::POLE, "1") } else { otazka })?;
    let Some(nova) = t.strip_prefix("ok nova=").map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if stav.odmietnuta.as_ref().is_some_and(|(v, kedy)| v == nova && kedy.elapsed() < ZNOVA_ODMIETNUTA) {
        return Ok(None);
    }
    let ciel = akt.join(format!("zberac-{arch}"));
    let posud = |popis: &[u8], podpis: Option<&[u8]>| {
        podpis_balika::posud(popis, podpis, podpisy.povinny, z.kluce, "zberac", arch)
    };
    // rovnaká verzia už je v priečinku (prevzatá skôr, čaká na inštaláciu)
    if let Ok(popis) = fs::read(ciel.join(POPIS))
        && posud(&popis, fs::read(ciel.join(podpis_balika::SUBOR)).ok().as_deref())
            .is_ok_and(|p| p.balik.verzia == nova)
    {
        return Ok(None);
    }
    let popis = sv.bajty(&ziadost("popis-zberaca").s("arch", arch).s("nova", nova))?;
    let kus = ziadost("kus-zberaca").s("arch", arch).s("nova", nova).s("subor", podpis_balika::SUBOR);
    let podpis = match sv.bajty(&kus.s("od", "0").s("kolko", &KUS_B.to_string())) {
        Ok(p) => Some(p),
        // server podpis nemá, alebo ho ešte nepozná
        Err(e) if e.contains(NIE_JE_V_BALIKU) => None,
        Err(e) => return Err(e),
    };
    let overeny = posud(&popis, podpis.as_deref())
        .map_err(|e| e.to_string())
        .and_then(|p| podpis_balika::over_vek(&p.balik, z.cas, podpisy.najvyssi("zberac", arch)).map(|()| p));
    let podpis_balika::Posudeny { balik: b, bez_podpisu } = overeny.map_err(|e| {
        stav.odmietnuta = Some((nova.to_string(), std::time::Instant::now()));
        format!("verzia {nova}: {e} – ostáva terajšia verzia")
    })?;
    if b.verzia != nova {
        return Err(format!("server poslal inú verziu ({}, čakal som {nova})", b.verzia));
    }
    let nove = akt.join(format!(".nove-zberac-{arch}"));
    let _ = fs::remove_dir_all(&nove);
    fs::create_dir_all(&nove).map_err(|e| e.to_string())?;
    for s in &b.subory {
        if s.cesta.split('/').any(|k| k.is_empty() || k == "." || k == ".." || k.contains(['\\', ':'])) {
            return Err(format!("nebezpečná cesta v popise: {}", s.cesta));
        }
        let mut d = Vec::with_capacity(s.velkost as usize);
        while (d.len() as u64) < s.velkost {
            let kus = sv.bajty(
                &ziadost("kus-zberaca")
                    .s("arch", arch)
                    .s("nova", nova)
                    .s("subor", &s.cesta)
                    .s("od", &d.len().to_string())
                    .s("kolko", &KUS_B.to_string()),
            )?;
            if kus.is_empty() {
                return Err(format!("{}: server poslal prázdny kus", s.cesta));
            }
            d.extend_from_slice(&kus);
        }
        if d.len() as u64 != s.velkost || odtlacok(&d) != s.odtlacok {
            stav.odmietnuta = Some((nova.to_string(), std::time::Instant::now()));
            return Err(format!("{}: nesedí s popisom", s.cesta));
        }
        let p = s.cesta.split('/').fold(nove.clone(), |p, k| p.join(k));
        if let Some(r) = p.parent() {
            fs::create_dir_all(r).map_err(|e| e.to_string())?;
        }
        fs::write(&p, &d).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    if let Some(p) = podpis.filter(|_| bez_podpisu.is_none()) {
        fs::write(nove.join(podpis_balika::SUBOR), p).map_err(|e| e.to_string())?;
    }
    fs::write(nove.join(POPIS), &popis).map_err(|e| e.to_string())?;
    let predosla = akt.join(format!(".predosla-zberac-{arch}"));
    let _ = fs::remove_dir_all(&predosla);
    if ciel.exists() {
        fs::rename(&ciel, &predosla).map_err(|e| format!("výmena balíka: {e}"))?;
    }
    if let Err(e) = fs::rename(&nove, &ciel) {
        let _ = fs::rename(&predosla, &ciel);
        return Err(format!("výmena balíka: {e}"));
    }
    if bez_podpisu.is_none() {
        crate::podpis::prijmi(&akt, &b);
    }
    stav.odmietnuta = None;
    Ok(Some(nova.to_string()))
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Dočasný priečinok (WASI nemá `temp_dir` ani číslo procesu – skúšky vo WebAssembly píšu do `.`).
    fn docasny(meno: &str) -> PathBuf {
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let d = zaklad.join(format!("orchidea-synchronizacia-{meno}-{n}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Server priamo nad priečinkom (bez siete) – rovnaké funkcie ako v `siet::obsluz`.
    struct Miestny {
        koren: PathBuf,
        zoznam: crate::zoznam::Zoznam,
    }
    impl Server for Miestny {
        fn bajty(&mut self, s: &Sprava) -> Result<Vec<u8>, String> {
            odpoved_bajty(&self.koren, s)
        }
        fn text(&mut self, s: &Sprava) -> Result<String, String> {
            nahraj(&self.koren, &self.zoznam, s)
        }
    }

    fn zapis(koren: &Path, c: &str, t: &str) {
        let p = cesta_v(koren, c);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }

    #[test]
    fn cesty() {
        assert!(bezpecna(
            "03 RPi 3 B+ kovový chladič (b8-27-eb-00-00-03)/2026-11-28 10-00 a5036cc/zaznamy.txt"
        ));
        for zla in ["", "/etc/passwd", "a/../b", "a//b", "C:/x", "a\\b", "./a", "a/\u{1}"] {
            assert!(!bezpecna(zla), "{zla:?}");
        }
        assert!(vynechat("orchidea-zberac.exe") && vynechat("_aktualizacia/zberac-windows-x86_64/a"));
        assert!(
            vynechat("_aktualizacia/klic-aarch64/popis.txt") && vynechat("_aktualizacia/klic-aarch64/init")
        );
        // H508: Windows tie isté súbory otvorí aj pod iným zápisom mena
        for c in [
            "_AKTUALIZACIA/podpis-stav-1.txt",
            "_Aktualizacia/zberac-windows-x86_64/orchidea-zberac.EXE",
            "_aktualizacia./podpis-stav-1.txt",
            "_aktualizacia /podpis-stav-1.txt",
            "_AKTUA~1/podpis-stav-1.txt",
            "_domov/a.Exe",
            "_domov/a.exe.",
        ] {
            assert!(vynechat(c), "{c}");
        }
        assert!(vynechat("VIDEO-BEZI.TXT") && vynechat("JADRA-SPANOK.TXT") && !vynechat("_prehlad.txt"));
        assert!(vynechat("popis.txt") && vynechat("aktualizacia-zberac-windows.tar.gz"));
        assert!(vynechat("aktualizacia-zberac-windows/zberac-windows-x86_64/popis.txt"));
        assert!(!vynechat("02 X96 Max Plus (46-00-00-00-00-02)/2026-11-29 00-05 63feb51/12.txt"));
        assert!(!vynechat("01 ODROID C4 (x)/A.TXT"));
        // H182: obrazy so S2 / bez S2 (OBRAZY) a súkromné doplnky (DOPLNKY) vedľa Zapisovača sa nesynchronizujú
        assert!(
            vynechat("OBRAZY/ORCHIDEA 10-12-2026 05-30 so S2.img") && vynechat("OBRAZY/x bez S2.img.cast")
        );
        assert!(vynechat("DOPLNKY/aplikacia_1.0_arm64.deb"));
        assert!(
            vynechat("_aktualizacia/.stiahnute.txt") && vynechat("_aktualizacia/.predosla-klic-aarch64/init")
        );
    }

    #[test]
    fn nonce_sa_neopakuje() {
        let mut n = Nonce::default();
        let mut videne = std::collections::HashSet::new();
        for _ in 0..1000 {
            assert!(videne.insert(n.dalsi()));
        }
        assert_ne!(Nonce::default().dalsi(), Nonce::default().dalsi(), "iný náhodný základ");
    }

    /// Zdvojené priečinky (server v noci 29. 11. 2026 očísloval krabičky sám) sa po zmazaní vlastníkom na PC vrátili
    /// zo servera. Synchronizácia ich teraz neprenáša ani jedným smerom; rovnaké kópie odstráni zlúčenie na serveri
    /// aj na PC (rozhodnutie vlastníka 29. 11. 10:23); čo bolo len v zdvojenom priečinku, sa presunie do správneho.
    #[test]
    fn zdvojene_priecinky_sa_neprenasaju_a_nic_sa_nemaze() {
        let (pc, srv) = (docasny("pc-zdvoj"), docasny("srv-zdvoj"));
        let dobre = "02 X96 Max Plus (46-00-00-00-00-02)";
        let zle = "01 Amediatech X96 Max Plus (46-00-00-00-00-02)";
        zapis(&pc, crate::zoznam::SUBOR, "2 | 46:00:00:00:00:02 | X96 Max Plus\n");
        zapis(&pc, &format!("{dobre}/k/a.txt"), "x\n");
        zapis(&srv, &format!("{dobre}/k/a.txt"), "x\n");
        // na serveri ostala kópia v zdvojenom priečinku; vlastník ju na PC zmazal
        zapis(&srv, &format!("{zle}/k/a.txt"), "x\n");
        // na PC je zdvojený priečinok s meraním, ktoré inde nie je
        zapis(&pc, &format!("{zle}/m/c.txt"), "len v zdvojenom\n");
        let zoznam = crate::zoznam::Zoznam::otvor(&srv).unwrap();
        let mut sv = Miestny { koren: srv.clone(), zoznam };
        let v = synchronizuj(&mut sv, &pc).unwrap();
        assert!(!pc.join(zle).join("k/a.txt").exists(), "zdvojený priečinok sa zo servera nevrátil: {v:?}");
        // server po zozname z PC rovnakú kópiu odstránil, zdvojený priečinok zmizol, dáta ostali
        assert!(!srv.join(zle).join("k/a.txt").exists(), "rovnaká kópia na serveri odstránená");
        assert_eq!(fs::read_to_string(srv.join(dobre).join("k/a.txt")).unwrap(), "x\n", "dáta ostali");
        assert_eq!(
            fs::read_to_string(pc.join(dobre).join("m/c.txt")).unwrap(),
            "len v zdvojenom\n",
            "presunuté"
        );
        assert_eq!(
            fs::read_to_string(srv.join(dobre).join("m/c.txt")).unwrap(),
            "len v zdvojenom\n",
            "prenesené"
        );
        assert!(!srv.join(zle).join("m/c.txt").exists(), "do zdvojeného priečinka na serveri nič");
        // starší zberač na PC by zdvojený priečinok nahrával – server ho odmietne
        let s = ziadost("nahraj").s("cesta", &format!("{zle}/k/b.txt")).s("od", "0").s_obsahom(b"y".to_vec());
        assert!(nahraj(&srv, &sv.zoznam, &s).is_err());
        // druhá synchronizácia nič neprenesie
        let v2 = synchronizuj(&mut sv, &pc).unwrap();
        assert_eq!((v2.stiahnute_b, v2.nahrate_b), (0, 0), "{v2:?}");
        let _ = fs::remove_dir_all(&pc);
        let _ = fs::remove_dir_all(&srv);
    }

    #[test]
    fn obojsmerne_bez_straty() {
        let (pc, srv) = (docasny("pc"), docasny("srv"));
        let m = "01 ODROID C4 (02-00-00-00-00-01)/2026-11-28 12-00 a5036cc";
        // server prijal merania, PC má staršiu časť toho istého súboru a vlastné meranie z výpadku servera
        zapis(&srv, &format!("{m}/zaznamy.txt"), "zaznam 0\nzaznam 1\n");
        zapis(&pc, &format!("{m}/zaznamy.txt"), "zaznam 0\n");
        zapis(&pc, "02 X96 Max Plus (46-00-00-00-00-02)/2026-11-28 13-00 a5036cc/zaznamy.txt", "x96\n");
        zapis(&srv, "_prehlad.txt", "server prehľad\n");
        zapis(&srv, "_dennik-zberaca.txt", "server denník\n");
        zapis(&pc, "_dennik-zberaca.txt", "pc denník\n");
        zapis(&pc, "_aktualizacia/klic-aarch64/init", "INIT");
        zapis(&pc, "_aktualizacia/klic-aarch64/popis.txt", "popis");
        zapis(&pc, "orchidea-zberac.exe", "MZ");
        // iný začiatok na oboch stranách (každá strana prijala niečo iné)
        zapis(&srv, "05 RPi 400 (e4-00-00-00-00-05)/k/zaznamy.txt", "server A\n");
        zapis(&pc, "05 RPi 400 (e4-00-00-00-00-05)/k/zaznamy.txt", "pc B\n");
        let zoznam = crate::zoznam::Zoznam::otvor(&srv).unwrap();
        let mut sv = Miestny { koren: srv.clone(), zoznam };
        let v = synchronizuj(&mut sv, &pc).unwrap();
        assert_eq!(fs::read_to_string(pc.join(m).join("zaznamy.txt")).unwrap(), "zaznam 0\nzaznam 1\n");
        assert_eq!(
            fs::read_to_string(
                srv.join("02 X96 Max Plus (46-00-00-00-00-02)/2026-11-28 13-00 a5036cc/zaznamy.txt")
            )
            .unwrap(),
            "x96\n"
        );
        assert_eq!(fs::read_to_string(pc.join("_prehlad-servera.txt")).unwrap(), "server prehľad\n");
        assert_eq!(fs::read_to_string(pc.join("_dennik-servera.txt")).unwrap(), "server denník\n");
        assert_eq!(
            fs::read_to_string(pc.join("_dennik-zberaca.txt")).unwrap(),
            "pc denník\n",
            "vlastný denník PC"
        );
        assert_eq!(fs::read_to_string(srv.join("_dennik-zberaca.txt")).unwrap(), "server denník\n");
        assert!(!srv.join("_aktualizacia").exists(), "balíky aktualizácie sa neprenášajú");
        assert!(!srv.join("orchidea-zberac.exe").exists(), "programy sa neprenášajú");
        // konflikt: nič sa neprepísalo, obe verzie sú na oboch stranách
        assert_eq!(
            fs::read_to_string(pc.join("05 RPi 400 (e4-00-00-00-00-05)/k/zaznamy.txt")).unwrap(),
            "pc B\n"
        );
        assert_eq!(
            fs::read_to_string(pc.join("05 RPi 400 (e4-00-00-00-00-05)/k/zaznamy.txt.zo-servera")).unwrap(),
            "server A\n"
        );
        assert_eq!(
            fs::read_to_string(srv.join("05 RPi 400 (e4-00-00-00-00-05)/k/zaznamy.txt")).unwrap(),
            "server A\n"
        );
        assert_eq!(
            fs::read_to_string(srv.join("05 RPi 400 (e4-00-00-00-00-05)/k/zaznamy.txt.z-pc")).unwrap(),
            "pc B\n"
        );
        assert_eq!(v.konflikty.len(), 1, "{v:?}");
        // druhá synchronizácia nič neprenesie; potom server prijme ďalší záznam a PC si stiahne len koniec
        let v2 = synchronizuj(&mut sv, &pc).unwrap();
        assert_eq!((v2.stiahnute_b, v2.nahrate_b), (0, 0), "{v2:?}");
        fs::OpenOptions::new()
            .append(true)
            .open(srv.join(m).join("zaznamy.txt"))
            .unwrap()
            .write_all(b"zaznam 2\n")
            .unwrap();
        let v3 = synchronizuj(&mut sv, &pc).unwrap();
        assert_eq!(v3.stiahnute_b, 9);
        assert_eq!(
            fs::read_to_string(pc.join(m).join("zaznamy.txt")).unwrap(),
            "zaznam 0\nzaznam 1\nzaznam 2\n"
        );
        // záložný zberač nesmie zapisovať mimo priečinka
        let zla = Sprava::nova()
            .s("ziadost", "nahraj")
            .s("cesta", "../von.txt")
            .s("od", "0")
            .s_obsahom(b"x".to_vec());
        assert!(nahraj(&srv, &sv.zoznam, &zla).is_err());
        let _ = (fs::remove_dir_all(&pc), fs::remove_dir_all(&srv));
    }
    /// Súbory pod `d` s obsahom (porovnanie „nič nepribudlo ani sa nezmenilo“).
    fn obsah_stromu(d: &Path) -> Vec<(String, Vec<u8>)> {
        fn prejdi(d: &Path, k: &Path, v: &mut Vec<(String, Vec<u8>)>) {
            for e in fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    prejdi(&p, k, v);
                } else {
                    v.push((
                        p.strip_prefix(k).unwrap().to_string_lossy().replace('\\', "/"),
                        fs::read(&p).unwrap(),
                    ));
                }
            }
        }
        let mut v = Vec::new();
        prejdi(d, d, &mut v);
        v.sort();
        v
    }

    /// **H167 – nový PC × nový (aj starý) server:** `_domov` sa neprenáša ani jedným smerom – PC nič nenahrá, zo
    /// servera (kópie od starého PC, iný obsah) nič nestiahne, žiadne `.zo-servera`, žiadny konflikt ani riadok,
    /// ani pri ďalšej synchronizácii. Server `_domov` stále uvádza v zozname (starý PC).
    #[test]
    fn h167_domov_novy_pc_ignoruje_oba_smery() {
        let (pc, srv) = (docasny("pc-domov"), docasny("srv-domov"));
        zapis(&pc, "_domov/S3/APLIKACIA.TXT", "meno=Kino\r\n");
        zapis(&pc, "_domov/_ikony-na-vyber/a.png", "png");
        zapis(&pc, "_Domov/S2/IKONA.png", "png s2");
        // kópie, ktoré na server nahral starý PC (iný, dlhší obsah)
        zapis(&srv, "_domov/S3/APLIKACIA.TXT", "meno=Moja aplikácia – staršie meno\r\n");
        zapis(&srv, "_domov/S2/IKONA.PNG", "starsia ikona");
        assert!(len_na_pc("_domov/S3/APLIKACIA.TXT") && len_na_pc("_DOMOV/x") && !len_na_pc("_domovy/x"));
        assert!(zoznam(&srv).contains_key("_domov/S3/APLIKACIA.TXT"), "server _domov uvádza (starý PC)");
        let zoznam_srv = crate::zoznam::Zoznam::otvor(&srv).unwrap();
        let mut sv = Miestny { koren: srv.clone(), zoznam: zoznam_srv };
        synchronizuj(&mut sv, &pc).unwrap();
        let (pred_pc, pred_srv) = (obsah_stromu(&pc), obsah_stromu(&srv));
        assert!(
            pred_pc.iter().all(|(c, _)| !c.contains(".zo-servera") && !c.contains(".z-pc")),
            "{pred_pc:?}"
        );
        assert!(pred_srv.iter().all(|(c, _)| !c.contains(".z-pc") && !c.contains("ikony-na-vyber")));
        for _ in 0..2 {
            let v = synchronizuj(&mut sv, &pc).unwrap();
            assert_eq!(v, Vysledok::default(), "každú minútu nič");
        }
        assert_eq!(obsah_stromu(&pc), pred_pc);
        assert_eq!(obsah_stromu(&srv), pred_srv);
        assert_eq!(fs::read_to_string(pc.join("_domov/S3/APLIKACIA.TXT")).unwrap(), "meno=Kino\r\n");
        let _ = (fs::remove_dir_all(&pc), fs::remove_dir_all(&srv));
    }

    /// **H167 – starý PC (pred H162) × nový server:** server `_domov` prijme ako doteraz (bez chyby a riadku) a pri
    /// ďalšej synchronizácii sa nič neprenáša znova – žiadne opakovanie každú minútu.
    #[test]
    fn h167_domov_stary_pc_novy_server_bez_opakovania() {
        let (pc, srv) = (docasny("pc-domov-stary"), docasny("srv-domov-novy"));
        zapis(&pc, "_domov/S3/APLIKACIA.TXT", "meno=Kino\r\n");
        zapis(&pc, "_domov/_ikony-na-vyber/a.png", "png");
        let zoznam_srv = crate::zoznam::Zoznam::otvor(&srv).unwrap();
        let mut sv = Miestny { koren: srv.clone(), zoznam: zoznam_srv };
        let v = synchronizuj_s(&mut sv, &pc, false).unwrap();
        assert!(v.konflikty.is_empty(), "{v:?}");
        assert!(v.nahrate_b > 0);
        assert_eq!(fs::read_to_string(srv.join("_domov/S3/APLIKACIA.TXT")).unwrap(), "meno=Kino\r\n");
        for _ in 0..2 {
            assert_eq!(synchronizuj_s(&mut sv, &pc, false).unwrap(), Vysledok::default(), "každú minútu nič");
        }
        // potom nový PC na tom istom priečinku: nič nové, nič nezmizne
        let pred = obsah_stromu(&pc);
        assert_eq!(synchronizuj(&mut sv, &pc).unwrap(), Vysledok::default());
        assert_eq!(obsah_stromu(&pc), pred);
        let _ = (fs::remove_dir_all(&pc), fs::remove_dir_all(&srv));
    }

    /// Server bez poľa `prepisovane` v žiadosti o zoznam – ako ho vidí starý zberač na PC (pred H212).
    struct StaryPc(Miestny);
    impl Server for StaryPc {
        fn bajty(&mut self, s: &Sprava) -> Result<Vec<u8>, String> {
            let mut s = s.clone();
            s.polia.retain(|(k, _)| k != POLE_PREPISOVANE);
            self.0.bajty(&s)
        }
        fn text(&mut self, s: &Sprava) -> Result<String, String> {
            self.0.text(s)
        }
    }

    /// **H212 – prepisované súbory `_verejne-zoznamy`:** nový PC si ich stiahne, zmenený (aj s rovnakou dĺžkou)
    /// nahradí celý, bez zmeny nič; PC ich nikdy nenahrá (ani vlastné), server ich nahratím neprijme; starý PC ich
    /// nevidí (žiadne `.zo-servera`, riadok ani prenos každú minútu).
    #[test]
    fn h212_verejne_zoznamy_len_zo_servera_na_pc() {
        use sklenik_korene::verejne as kv;
        let (pc, srv) = (docasny("pc-verejne"), docasny("srv-verejne"));
        let balik = |riadok: &str| {
            let text = format!(
                "# Zima – odporúčania ORCHIDEA (výťah 11. 12. 2026, titulov 1, bez id 0)\r\n{riadok}\r\n"
            );
            kv::Balik { subory: vec![kv::Subor { meno: "ZIMA".into(), text }] }.do_bajtov()
        };
        crate::verejne::prijmi(&srv, &balik("film | tmdb:771 | imdb:tt0099785 | Sám doma | 1990")).unwrap();
        zapis(&srv, "02 X96 (a)/m.txt", "meranie\n");
        let c = "_verejne-zoznamy/ZIMA.TXT";
        assert!(prepisovany(c) && prepisovany("_VEREJNE-ZOZNAMY/x") && !prepisovany("_verejne/x"));
        assert!(!zoznam(&srv).contains_key(c), "bežný zoznam bez prepisovaných");
        let zoznam_srv = crate::zoznam::Zoznam::otvor(&srv).unwrap();
        // starý PC: nevidí ich, každú synchronizáciu nič navyše
        let mut stary = StaryPc(Miestny { koren: srv.clone(), zoznam: zoznam_srv });
        let v = synchronizuj(&mut stary, &pc).unwrap();
        assert!(v.konflikty.is_empty() && !pc.join(c).exists(), "{v:?}");
        assert_eq!(synchronizuj(&mut stary, &pc).unwrap(), Vysledok::default());
        let mut sv = stary.0;
        // nový PC: stiahne
        let v = synchronizuj(&mut sv, &pc).unwrap();
        assert_eq!((v.suborov, v.konflikty.len()), (1, 0), "{v:?}");
        assert_eq!(fs::read(pc.join(c)).unwrap(), fs::read(srv.join(c)).unwrap());
        assert_eq!(synchronizuj(&mut sv, &pc).unwrap(), Vysledok::default(), "bez zmeny nič");
        // zmena s rovnakou dĺžkou – PC nahradí celý
        crate::verejne::prijmi(&srv, &balik("film | tmdb:772 | imdb:tt0099785 | Sám doma | 1990")).unwrap();
        assert_eq!(fs::metadata(srv.join(c)).unwrap().len(), fs::metadata(pc.join(c)).unwrap().len());
        let v = synchronizuj(&mut sv, &pc).unwrap();
        assert_eq!((v.suborov, v.konflikty.len()), (1, 0), "{v:?}");
        assert_eq!(fs::read(pc.join(c)).unwrap(), fs::read(srv.join(c)).unwrap());
        // PC zmení svoj (alebo ho zapísal ako zberač bez servera) – nenahrá sa; server ho prepíše svojím
        zapis(&pc, c, "# iný obsah na PC\r\n");
        zapis(&pc, "_verejne-zoznamy/LETO.TXT", "# len na PC\r\n");
        let v = synchronizuj(&mut sv, &pc).unwrap();
        assert_eq!((v.nahrate_b, v.suborov), (0, 1), "{v:?}");
        assert!(!srv.join("_verejne-zoznamy/LETO.TXT").exists());
        assert_eq!(fs::read(pc.join(c)).unwrap(), fs::read(srv.join(c)).unwrap());
        assert!(pc.join("_verejne-zoznamy/LETO.TXT").exists(), "nič sa nemaže");
        assert!(obsah_stromu(&pc).iter().all(|(c, _)| !c.ends_with(".cast") && !c.contains(".zo-servera")));
        let r =
            nahraj(&srv, &sv.zoznam, &ziadost("nahraj").s("cesta", c).s("od", "0").s_obsahom(b"x".to_vec()));
        assert!(r.is_err(), "{r:?}");
        let _ = (fs::remove_dir_all(&pc), fs::remove_dir_all(&srv));
    }

    /// Server, ktorý prepisovaný súbor pošle pokazený (iný obsah než odtlačok v zozname).
    struct PokazenyPrepisovany(Miestny);
    impl Server for PokazenyPrepisovany {
        fn bajty(&mut self, s: &Sprava) -> Result<Vec<u8>, String> {
            let mut d = self.0.bajty(s)?;
            if s.pole("ziadost") == Some("subor")
                && s.pole("cesta").is_some_and(prepisovany)
                && let Some(b) = d.first_mut()
            {
                *b ^= 1;
            }
            Ok(d)
        }
        fn text(&mut self, s: &Sprava) -> Result<String, String> {
            self.0.text(s)
        }
    }

    /// **Nález H218 N2:** pokazený prepisovaný súbor sa preskočí (riadok v konfliktoch), miestny ostane, `.cast`
    /// nezostane a synchronizácia meraní pokračuje (meranie z PC sa nahrá na server).
    #[test]
    fn h218_pokazeny_prepisovany_subor_nezastavi_synchronizaciu() {
        use sklenik_korene::verejne as kv;
        let (pc, srv) = (docasny("pc-pokazeny"), docasny("srv-pokazeny"));
        let text = "# Zima – odporúčania ORCHIDEA (výťah 11. 12. 2026, titulov 0, bez id 0)\r\n".to_string();
        let balik = kv::Balik { subory: vec![kv::Subor { meno: "ZIMA".into(), text }] }.do_bajtov();
        crate::verejne::prijmi(&srv, &balik).unwrap();
        let c = "_verejne-zoznamy/ZIMA.TXT";
        zapis(&pc, c, "# starší na PC\r\n");
        zapis(&pc, "02 X96 (a)/m.txt", "meranie z PC\n");
        let zoznam_srv = crate::zoznam::Zoznam::otvor(&srv).unwrap();
        let mut sv = PokazenyPrepisovany(Miestny { koren: srv.clone(), zoznam: zoznam_srv });
        let v = synchronizuj(&mut sv, &pc).unwrap();
        assert!(v.konflikty.iter().any(|k| k.contains(c) && k.ends_with("preskočené")), "{v:?}");
        assert_eq!(fs::read_to_string(pc.join(c)).unwrap(), "# starší na PC\r\n", "miestny ostal");
        assert!(obsah_stromu(&pc).iter().all(|(c, _)| !c.ends_with(".cast")));
        assert_eq!(fs::read_to_string(srv.join("02 X96 (a)/m.txt")).unwrap(), "meranie z PC\n");
        let _ = (fs::remove_dir_all(&pc), fs::remove_dir_all(&srv));
    }

    /// Spotreba limitu (okno zberača) sa nikam neprenáša: PC ju na server nenahrá, zo servera sa nestiahne a server
    /// ju nevydá ani neprijme.
    #[test]
    fn spotreba_limitu_sa_neprenasa() {
        let (pc, srv) = (docasny("pc-spotreba"), docasny("srv-spotreba"));
        let s = crate::sklad::SPOTREBA_LIMITU;
        zapis(&pc, s, "2026-11-29 13:45  týždeň 37 %\r\n");
        zapis(&srv, s, "2026-11-29 13:00  týždeň 99 %\r\n");
        zapis(&pc, "_prehlad.txt", "pc\n");
        assert!(vynechat(s) && !zoznam(&pc).contains_key(s));
        let zoznam_srv = crate::zoznam::Zoznam::otvor(&srv).unwrap();
        let mut sv = Miestny { koren: srv.clone(), zoznam: zoznam_srv };
        synchronizuj(&mut sv, &pc).unwrap();
        assert_eq!(
            fs::read_to_string(pc.join(s)).unwrap(),
            "2026-11-29 13:45  týždeň 37 %\r\n",
            "PC – nezmenené"
        );
        assert_eq!(
            fs::read_to_string(srv.join(s)).unwrap(),
            "2026-11-29 13:00  týždeň 99 %\r\n",
            "server – nezmenené"
        );
        let vydaj = ziadost("subor").s("cesta", s).s("od", "0").s("kolko", "100");
        assert!(odpoved_bajty(&srv, &vydaj).is_err(), "server ju nevydá");
        let nahraj_ju = ziadost("nahraj").s("cesta", s).s("od", "0").s_obsahom(b"x".to_vec());
        assert!(nahraj(&srv, &sv.zoznam, &nahraj_ju).is_err(), "server ju neprijme");
        let _ = (fs::remove_dir_all(&pc), fs::remove_dir_all(&srv));
    }

    /// Server ako v `siet::obsluz`: odmietnuté nahratie vráti ako odpoveď „chyba …“ (nie chybu spojenia).
    struct OdpovedServera(Miestny);
    impl Server for OdpovedServera {
        fn bajty(&mut self, s: &Sprava) -> Result<Vec<u8>, String> {
            self.0.bajty(s)
        }
        fn text(&mut self, s: &Sprava) -> Result<String, String> {
            Ok(self.0.text(s).unwrap_or_else(|e| format!("chyba {e}")))
        }
    }

    #[test]
    fn h342_mena_kopii() {
        assert_eq!(
            povodne_meno_kopie("HYFA_DENNIK_2026-12-20.txt.zo-servera"),
            Some("HYFA_DENNIK_2026-12-20.txt")
        );
        assert_eq!(povodne_meno_kopie("a/b.txt.zo-servera-12"), Some("a/b.txt"));
        assert_eq!(povodne_meno_kopie("b.txt.z-pc"), Some("b.txt"));
        for ine in ["b.txt", "b.txt.zo-servera-", "b.txt.zo-servera-x", "b.txt.zo-serverax"] {
            assert_eq!(povodne_meno_kopie(ine), None, "{ine}");
        }
        assert!(kopia_zo_servera("b.txt.zo-servera-2") && !kopia_zo_servera("b.txt.z-pc"));
        // denníky dňa v koreni aj s kópiami sa synchronizujú, iné súbory v koreni nie
        assert!(
            !vynechat("HYFA_DENNIK_2026-12-20.txt.zo-servera")
                && !vynechat("HYFA_DENNIK_2026-12-20.txt.z-pc")
        );
        assert!(vynechat("stiahnuty.zip.zo-servera") && vynechat("HYFA_DENNIK_2026-12-20.txt.zo-servera-x"));
    }

    /// **H342 – situácia z 20. 12. 2026:** denník Hýfy dňa má na PC a na serveri iný začiatok. Prvá synchronizácia
    /// uloží verziu servera vedľa (`.zo-servera`, jeden riadok); ďalšie ju len doplnia o koniec (bez riadku) a nikdy
    /// neskončia chybou – predtým ju zoznam PC nevidel, sťahovala sa znova od nuly a „má N B, nie 0 B“ zastavilo
    /// celú synchronizáciu každú minútu. Staršia kópia s iným obsahom ostane, nová ide pod `.zo-servera-2`; rovnaká
    /// sa preskočí. Nič sa nemaže ani neprepíše.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h342_kopia_zo_servera_nezastavi_synchronizaciu() {
        let (pc, srv) = (docasny("pc-h342"), docasny("srv-h342"));
        let h = "HYFA_DENNIK_2026-12-20.txt";
        let (kopia, kopia2) = (format!("{h}.zo-servera"), format!("{h}.zo-servera-2"));
        let pripis = |k: &Path, c: &str, t: &str| {
            fs::OpenOptions::new().append(true).open(cesta_v(k, c)).unwrap().write_all(t.as_bytes()).unwrap()
        };
        zapis(&pc, h, "PC 08:00 rozhodnutie\n");
        zapis(&srv, h, "SERVER 08:00 rozhodnutie\nSERVER 08:01\n");
        let zoznam_srv = crate::zoznam::Zoznam::otvor(&srv).unwrap();
        let mut sv = OdpovedServera(Miestny { koren: srv.clone(), zoznam: zoznam_srv });
        let v = synchronizuj(&mut sv, &pc).unwrap();
        assert_eq!(v.konflikty.len(), 1, "jeden riadok o konflikte: {v:?}");
        assert!(v.konflikty[0].contains(&kopia), "{v:?}");
        assert_eq!(fs::read_to_string(pc.join(&kopia)).unwrap(), "SERVER 08:00 rozhodnutie\nSERVER 08:01\n");
        assert_eq!(fs::read_to_string(pc.join(h)).unwrap(), "PC 08:00 rozhodnutie\n");
        assert_eq!(fs::read_to_string(srv.join(format!("{h}.z-pc"))).unwrap(), "PC 08:00 rozhodnutie\n");
        // každú minútu: server pripíše riadok, príde aj nové meranie – synchronizácia pokračuje, kópia rastie
        for minuta in 2..5 {
            pripis(&srv, h, &format!("SERVER 08:0{minuta}\n"));
            zapis(&srv, &format!("02 X96 (a)/m{minuta}.txt"), "meranie\n");
            let v = synchronizuj(&mut sv, &pc).unwrap_or_else(|e| panic!("minúta {minuta}: {e}"));
            assert!(v.konflikty.is_empty(), "minúta {minuta}: žiadny ďalší riadok o konflikte: {v:?}");
            assert_eq!(fs::read(pc.join(&kopia)).unwrap(), fs::read(srv.join(h)).unwrap());
            assert!(pc.join(format!("02 X96 (a)/m{minuta}.txt")).exists(), "minúta {minuta}");
        }
        // PC pripíše svoj riadok – kópia PC na serveri sa doplní, bez riadku
        pripis(&pc, h, "PC 08:05\n");
        assert!(synchronizuj(&mut sv, &pc).unwrap().konflikty.is_empty());
        assert_eq!(fs::read(srv.join(format!("{h}.z-pc"))).unwrap(), fs::read(pc.join(h)).unwrap());
        assert_eq!(synchronizuj(&mut sv, &pc).unwrap(), Vysledok::default(), "bez zmeny nič");
        // kópia s iným obsahom (napr. zo staršej karty servera) ostane – verzia servera ide vedľa ako `-2`
        let iny = "STARSIA KARTA\n";
        fs::rename(pc.join(&kopia), pc.join("odlozena")).unwrap();
        zapis(&pc, &kopia, iny);
        pripis(&srv, h, "SERVER 08:06\n");
        let v = synchronizuj(&mut sv, &pc).unwrap();
        assert_eq!(v.konflikty.len(), 1, "{v:?}");
        assert!(v.konflikty[0].contains(&kopia2), "{v:?}");
        assert_eq!(fs::read_to_string(pc.join(&kopia)).unwrap(), iny, "nič sa neprepísalo");
        assert_eq!(fs::read(pc.join(&kopia2)).unwrap(), fs::read(srv.join(h)).unwrap());
        // rovnaká kópia sa preskočí: nič nové, žiadny riadok, žiadne `-3`
        let pred = obsah_stromu(&pc);
        assert_eq!(synchronizuj(&mut sv, &pc).unwrap(), Vysledok::default());
        assert_eq!(obsah_stromu(&pc), pred);
        assert!(!pc.join(format!("{h}.zo-servera-3")).exists());
        // kópie zo servera sa na server nikdy nenahrávajú
        assert!(obsah_stromu(&srv).iter().all(|(c, _)| !c.contains(".zo-servera")));
        let _ = (fs::remove_dir_all(&pc), fs::remove_dir_all(&srv));
    }

    /// H327: odloženie staršej kópie denníka servera nikdy neprepíše (nezmaže) skôr odloženú kópiu rovnakej dĺžky.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h327_odlozena_kopia_sa_neprepise() {
        let d = docasny("h327-stary");
        fs::create_dir_all(&d).unwrap();
        for (i, obsah) in ["prva", "druh", "tret"].iter().enumerate() {
            fs::write(d.join(DENNIK_SERVERA), obsah).unwrap();
            odloz_staru_kopiu(&d, DENNIK_SERVERA, 4);
            assert!(!d.join(DENNIK_SERVERA).exists(), "kolo {i}");
        }
        let citaj = |m: &str| fs::read_to_string(d.join(m)).unwrap();
        assert_eq!(citaj("_dennik-servera.txt.stary-4"), "prva");
        assert_eq!(citaj("_dennik-servera.txt.stary-4-2"), "druh");
        assert_eq!(citaj("_dennik-servera.txt.stary-4-3"), "tret");
        let _ = fs::remove_dir_all(&d);
    }
}
