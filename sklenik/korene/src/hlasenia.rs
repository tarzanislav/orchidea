//! **H360 – šifrované hlásenia chýb a meranie z krabičky u používateľa (mimo LAN) k vlastníkovi.**
//!
//! Vlastník 22. 12. 2026 (kľúč pre rodinu kamaráta – X96, `rezim=pouzivatel`, bez zberača, mimo LAN): krabička má
//! posielať **súhrny a chyby k nám** – súhrn raz za čas, vážne a kritické chyby hneď; na obrazovke u používateľa sa
//! nič neukazuje; **nikdy nič o tom, čo sa pozerá**. Domácnosť vlastníka nemá verejnú adresu IP ani otvorené porty,
//! preto ide všetko **len odchádzajúcim spojením** cez verejné relé:
//!
//! ```text
//! krabička ──HTTPS POST──▶ relé (ntfy.sh, téma TEMA) ◀──HTTPS GET poll── server zberača (07) ──synchronizácia──▶ PC
//!   zašifruje                 vidí len šifru a IP             ukladá surové (zašifrované)          dešifruje
//! ```
//!
//! Tento modul je spoločný pre všetky tri strany (krabička, server, PC): formát správy, šifrovanie, rozbor odpovede
//! relé, ukladanie surových správ na serveri a dešifrovanie na PC.
//!
//! **Šifrovanie** (ECIES podľa SEC 1 v2 5.1 so súčasťami z noriem – vlastný kód ORCHIDEE):
//! 1. jednorazový pár P-256 (FIPS 186-5 A.2.1) – `R = r·G`;
//! 2. ECDH s **verejným kľúčom hlásení** [`VEREJNY_KLUC`] (SP 800-56A 5.7.1.2) – spoločné tajomstvo `Z`;
//! 3. HKDF-SHA-256 (RFC 5869): soľ = `R ‖ Q` (oba body nekomprimované), info = [`INFO`] (s verziou formátu) →
//!    44 B = kľúč AES-256 (32 B) ‖ nonce (12 B) – kľúč je pre každú správu iný, nonce sa nikdy neopakuje;
//! 4. AES-256-GCM (SP 800-38D), pridané údaje (AAD) = `OH1 <pseudonym>` – pseudonym navonok sa nedá vymeniť.
//!
//! Správa na relé: `OH1 <pseudonym 16 šestnástkových> <base64(R ‖ šifra ‖ značka)>` – najviac [`NAJVIAC_SPRAVA_B`]
//! (limit relé 4 096 B; väčšia by sa stala prílohou). Pseudonym (8 náhodných bajtov z čiernej skrinky H357) je
//! navonok kvôli priečinku na serveri – server nič nedešifruje.
//!
//! **Tajný kľúč hlásení je len na PC vlastníka** (`orchidea-zberac --hlasenia-kluce`) – v obraze, v repozitári ani na
//! serveri nie je. Z obrazu sa dá vyčítať len téma a verejný kľúč: kto ich má, vie poslať smeti (PC ich zahodí) a
//! čítať šifru, nič viac.

use orchidea_kryptografia::aes::AesGcm;
use orchidea_kryptografia::sha2::Sha256;
use orchidea_kryptografia::{hkdf, p256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Verejné relé (bez účtu a tokenu).
pub const RELE: &str = "https://ntfy.sh";
/// **Téma na relé** – dlhý náhodný reťazec (22. 12. 2026, `/dev/urandom`), nič o vlastníkovi ani projekte. Téma je
/// na relé zároveň „heslom“ – kto ju pozná, vidí šifru a vie posielať smeti. Na diaľku sa dá zmeniť podpísaným
/// riadkom kanála `nastav hlasenia_tema=…` (H360, [`crate::kanal`]).
pub const TEMA: &str = "7eagdwK91c52Z8hEU4zX5IBzUUmXo0qdvfQyGPLA";
/// **Verejný kľúč hlásení** – nekomprimovaný bod P-256 (`04 ‖ X ‖ Y`) šestnástkovo. Samostatný pár (nie podpisový kľúč
/// kanála H350) vznikol 22. 12. 2026 nástrojom `orchidea-zberac --hlasenia-kluce`; tajný kľúč má len vlastník.
pub const VEREJNY_KLUC: &str = "0410eb40a44e42ca0656cd2050c3609efb30d7ae92afc6c28a6256f1dd121483e5\
                                d6a659824feca7067870d21fbc270a3271ed37688d97e95b7bb9aba05c121114";
/// Info HKDF – oddelenie oblasti použitia a verzia formátu.
pub const INFO: &[u8] = b"ORCHIDEA hlasenia v1 aes-256-gcm";
/// Predpona správy (verzia formátu 1).
pub const PREDPONA: &str = "OH1";
/// Limit relé na jednu správu (väčšia sa stane prílohou).
pub const NAJVIAC_SPRAVA_B: usize = 4096;
/// Najväčší čistý text jednej správy: base64(65 + text + 16) + predpona a pseudonym (21 B) ≤ 4 096 B s rezervou
/// (2 900 B textu → 3 997 B správy).
pub const NAJVIAC_TEXT_B: usize = 2900;
/// Najviac správ na jeden **denný** súhrn.
pub const NAJVIAC_CASTI: usize = 3;
/// **H398:** najviac správ na týždenný a mesačný súhrn (aj denný po dlhšom čase bez súhrnu) – každá ≤
/// [`NAJVIAC_SPRAVA_B`]. Najviac 9 – rezerva na riadok `cast=i/n` v [`rozdel`] je na jednu číslicu.
pub const NAJVIAC_CASTI_DLHY: usize = 8;
/// Priečinok hlásení zvonku v priečinku meraní (server `MERANIA`, PC `ZBER_MERANI`).
pub const EXTERNE: &str = "_externe";
/// Surové (zašifrované) správy dňa – `SIFRA_RRRR-MM-DD.txt`, riadok `<id> <čas> <správa>`; len tie sa synchronizujú.
pub const SUROVE: &str = "SIFRA_";
/// Dešifrované hlásenia dňa na PC – `HLASENIA_RRRR-MM-DD.txt` (len na PC, nesynchronizujú sa).
pub const CITATELNE: &str = "HLASENIA_";
/// Na PC: koľko bajtov ktorého surového súboru je už dešifrovaných (v priečinku pseudonymu; nesynchronizuje sa).
pub const SPRACOVANE: &str = "_spracovane.txt";
/// Na serveri: posledná prijatá správa relé (`since=`), v `_externe/` (nesynchronizuje sa).
pub const POSLEDNA: &str = "_posledna.txt";
/// Meno súboru s tajným kľúčom hlásení na PC vlastníka.
pub const SUBOR_TAJNEHO: &str = "hlasenia-tajny.txt";
/// Priečinok kľúčov vedľa priečinka meraní na PC (`…\RPI\KLUCE\hlasenia-tajny.txt` pri `…\RPI\ZBER_MERANI`).
pub const PRIECINOK_KLUCOV: &str = "KLUCE";
/// Server uloží najviac toľko správ za deň (UTC) – ochrana karty pred smetím na verejnej téme.
pub const SERVER_NAJVIAC_DEN: usize = 200;

// ---------------------------------------------------------------------------------------------------------------
// šestnástkové a base64
// ---------------------------------------------------------------------------------------------------------------

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn z_hex(t: &str) -> Option<Vec<u8>> {
    let t = t.trim();
    if !t.len().is_multiple_of(2) || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..t.len()).step_by(2).map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok()).collect()
}

const ABECEDA: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 (RFC 4648 4, s doplnením `=`).
pub fn base64(d: &[u8]) -> String {
    let mut v = String::with_capacity(d.len().div_ceil(3) * 4);
    for k in d.chunks(3) {
        let b = [k[0], *k.get(1).unwrap_or(&0), *k.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= k.len() {
                v.push(ABECEDA[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                v.push('=');
            }
        }
    }
    v
}

/// Base64 späť (RFC 4648 4) – presne, bez medzier; zlý znak alebo dĺžka = `None`.
pub fn z_base64(t: &str) -> Option<Vec<u8>> {
    let b = t.as_bytes();
    if !b.len().is_multiple_of(4) {
        return None;
    }
    let hodnota = |c: u8| ABECEDA.iter().position(|&x| x == c).map(|p| p as u32);
    let mut v = Vec::with_capacity(b.len() / 4 * 3);
    for (i, k) in b.chunks(4).enumerate() {
        let posledny = i == b.len() / 4 - 1;
        let doplnenie = k.iter().rev().take_while(|&&c| c == b'=').count();
        if doplnenie > 2 || (doplnenie > 0 && !posledny) {
            return None;
        }
        let mut n = 0u32;
        for &c in &k[..4 - doplnenie] {
            n = (n << 6) | hodnota(c)?;
        }
        n <<= 6 * doplnenie as u32;
        let bajty = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        v.extend_from_slice(&bajty[..3 - doplnenie]);
    }
    Some(v)
}

// ---------------------------------------------------------------------------------------------------------------
// šifrovanie
// ---------------------------------------------------------------------------------------------------------------

/// Pseudonym je 16 malých šestnástkových číslic (8 bajtov – čierna skrinka H357).
pub fn je_pseudonym(p: &str) -> bool {
    p.len() == 16 && p.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Pridané údaje AES-GCM – predpona a pseudonym (časť správy navonok).
fn aad(pseudonym: &str) -> Vec<u8> {
    format!("{PREDPONA} {pseudonym}").into_bytes()
}

/// HKDF-SHA-256: soľ = R ‖ Q, ikm = Z, info = [`INFO`] → (kľúč AES-256, nonce GCM).
fn kluc_a_nonce(spolocne: &[u8; 32], docasny: &[u8], prijemca: &[u8]) -> ([u8; 32], [u8; 12]) {
    let mut sol = Vec::with_capacity(docasny.len() + prijemca.len());
    sol.extend_from_slice(docasny);
    sol.extend_from_slice(prijemca);
    let prk = hkdf::extrahuj::<Sha256>(&sol, spolocne);
    let okm = hkdf::rozsir::<Sha256>(&prk, INFO, 44);
    let mut k = [0u8; 32];
    let mut n = [0u8; 12];
    k.copy_from_slice(&okm[..32]);
    n.copy_from_slice(&okm[32..]);
    (k, n)
}

/// Zašifruje text pre príjemcu (verejný kľúč šestnástkovo). `nahoda` = 40 náhodných bajtov na jednorazový kľúč
/// (FIPS 186-5 A.2.1) – nikdy dvakrát rovnaké. Vráti celú správu pre relé.
pub fn zasifruj(
    prijemca_hex: &str,
    pseudonym: &str,
    text: &[u8],
    nahoda: &[u8; 40],
) -> Result<String, String> {
    if !je_pseudonym(pseudonym) {
        return Err("pseudonym nie je 16 šestnástkových číslic".into());
    }
    let q = z_hex(prijemca_hex).filter(|k| k.len() == 65).ok_or("verejný kľúč hlásení nie je platný")?;
    let r = p256::tajny_kluc(nahoda);
    let rr = p256::verejny_kluc(&r);
    let z = p256::spolocne_tajomstvo(&r, &q).ok_or("verejný kľúč hlásení nie je bod krivky P-256")?;
    let (k, n) = kluc_a_nonce(&z, &rr, &q);
    let gcm = AesGcm::novy(&k).ok_or("AES-256-GCM")?;
    let mut sifra = text.to_vec();
    let znacka = gcm.zasifruj(&n, &aad(pseudonym), &mut sifra);
    let mut telo = Vec::with_capacity(65 + sifra.len() + 16);
    telo.extend_from_slice(&rr);
    telo.extend_from_slice(&sifra);
    telo.extend_from_slice(&znacka);
    Ok(format!("{PREDPONA} {pseudonym} {}", base64(&telo)))
}

/// Prečo sa správa nedala dešifrovať (smeti na verejnej téme, zlý kľúč, pokazená správa).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaDesifrovania {
    /// nemá tvar `OH1 <pseudonym> <base64>`
    Tvar,
    /// bod R nie je na krivke
    Bod,
    /// značka nesedí – zlý kľúč alebo zmenená správa
    Znacka,
}

/// Dešifrovaná správa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Desifrovana {
    pub pseudonym: String,
    pub text: String,
}

/// Rozdelí správu na (pseudonym, telo base64) – bez dešifrovania (server: čo uložiť a kam).
pub fn tvar_spravy(sprava: &str) -> Option<(&str, &str)> {
    let mut c = sprava.trim().splitn(3, ' ');
    let (pred, pseudonym, telo) = (c.next()?, c.next()?, c.next()?);
    (pred == PREDPONA
        && je_pseudonym(pseudonym)
        && telo.len() >= 112
        && telo.len() <= NAJVIAC_SPRAVA_B
        && telo.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')))
    .then_some((pseudonym, telo))
}

/// Dešifruje správu tajným kľúčom hlásení (PC vlastníka).
pub fn desifruj(tajny: &[u8; 32], sprava: &str) -> Result<Desifrovana, ChybaDesifrovania> {
    let (pseudonym, telo) = tvar_spravy(sprava).ok_or(ChybaDesifrovania::Tvar)?;
    let d = z_base64(telo).ok_or(ChybaDesifrovania::Tvar)?;
    if d.len() < 65 + 16 {
        return Err(ChybaDesifrovania::Tvar);
    }
    let (rr, zvysok) = d.split_at(65);
    let (sifra, znacka) = zvysok.split_at(zvysok.len() - 16);
    let z = p256::spolocne_tajomstvo(tajny, rr).ok_or(ChybaDesifrovania::Bod)?;
    let q = p256::verejny_kluc(tajny);
    let (k, n) = kluc_a_nonce(&z, rr, &q);
    let gcm = AesGcm::novy(&k).ok_or(ChybaDesifrovania::Znacka)?;
    let mut t = sifra.to_vec();
    gcm.desifruj(&n, &aad(pseudonym), &mut t, znacka).map_err(|_| ChybaDesifrovania::Znacka)?;
    Ok(Desifrovana { pseudonym: pseudonym.to_string(), text: String::from_utf8_lossy(&t).into_owned() })
}

/// Pár kľúčov hlásení z 40 náhodných bajtov: (tajný, verejný šestnástkovo).
pub fn par_klucov(nahoda: &[u8; 40]) -> ([u8; 32], String) {
    let t = p256::tajny_kluc(nahoda);
    (t, hex(&p256::verejny_kluc(&t)))
}

/// Text súboru s tajným kľúčom hlásení (**len PC vlastníka**).
pub fn tajny_do_textu(tajny: &[u8; 32], verejny: &str) -> String {
    format!(
        "# ORCHIDEA – TAJNÝ kľúč hlásení z krabičiek mimo LAN (H360).\n\
         # Len na počítači vlastníka (priečinok KLUCE vedľa ZBER_MERANI) – nikdy do repozitára, e-mailu, cloudu,\n\
         # na server zberača ani do priečinka ZBER_MERANI (synchronizuje sa).\n\
         tajny={}\nverejny={verejny}\n",
        hex(tajny)
    )
}

/// Tajný kľúč zo súboru ([`tajny_do_textu`]); overí, že k nemu patrí uvedený verejný kľúč.
pub fn tajny_z_textu(t: &str) -> Result<[u8; 32], String> {
    let pole = |k: &str| t.lines().find_map(|r| r.trim().strip_prefix(k)?.strip_prefix('=').map(str::trim));
    let tajny: [u8; 32] = pole("tajny")
        .and_then(z_hex)
        .and_then(|v| v.try_into().ok())
        .ok_or("súbor nemá riadok tajny= (64 šestnástkových znakov)")?;
    let verejny = hex(&p256::verejny_kluc(&tajny));
    if pole("verejny").is_some_and(|v| !v.eq_ignore_ascii_case(&verejny)) {
        return Err("tajný a verejný kľúč v súbore k sebe nepatria".into());
    }
    Ok(tajny)
}

/// Verejný kľúč k tajnému (šestnástkovo).
pub fn verejny_k(tajny: &[u8; 32]) -> String {
    hex(&p256::verejny_kluc(tajny))
}

// ---------------------------------------------------------------------------------------------------------------
// text hlásenia: hlavička, delenie na časti
// ---------------------------------------------------------------------------------------------------------------

/// Druh hlásenia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    /// pravidelný súhrn (počítadlá čiernej skrinky, zhrnutie podrobného merania)
    Suhrn,
    /// kritická udalosť (posiela sa hneď)
    Kriticke,
}

impl Druh {
    pub fn slovo(self) -> &'static str {
        match self {
            Druh::Suhrn => "suhrn",
            Druh::Kriticke => "kriticke",
        }
    }
}

/// Rozdelí text hlásenia na časti po najviac `najviac_b` bajtov (po riadkoch) – najviac `najviac_casti`. Každá časť
/// začína `hlavicka` a riadkom `cast=i/n`. Čo sa nezmestí, odpadne a posledná časť dostane riadok
/// `skratene=<n riadkov>`. Príliš dlhý riadok sa skráti na hranici znaku.
pub fn rozdel<S: AsRef<str>>(
    hlavicka: &str,
    riadky: &[S],
    najviac_b: usize,
    najviac_casti: usize,
) -> Vec<String> {
    let miesto = miesto_v_casti(hlavicka, najviac_b);
    let mut casti: Vec<String> = vec![String::new()];
    let mut vynechane = 0usize;
    for r in riadky {
        let mut r = r.as_ref().replace(['\n', '\r'], " ");
        r.truncate(dlzka_v_casti(&r, miesto));
        if casti.last().is_some_and(|c| c.len() + r.len() + 1 > miesto) {
            if casti.len() >= najviac_casti.max(1) {
                vynechane += 1;
                continue;
            }
            casti.push(String::new());
        }
        if let Some(c) = casti.last_mut() {
            c.push_str(&r);
            c.push('\n');
        }
    }
    let n = casti.len();
    casti
        .into_iter()
        .enumerate()
        .map(|(i, telo)| {
            let mut t = format!("{hlavicka}cast={}/{n}\n{telo}", i + 1);
            if i + 1 == n && vynechane > 0 {
                t.push_str(&format!("skratene={vynechane}\n"));
            }
            t
        })
        .collect()
}

/// Miesto na riadky v jednej časti: bez hlavičky a rezervy na `cast=i/n\n` (najviac `9/9`) a `skratene=<n>\n`.
fn miesto_v_casti(hlavicka: &str, najviac_b: usize) -> usize {
    let rezerva = "cast=9/9\n".len() + "skratene=99999\n".len();
    najviac_b.saturating_sub(hlavicka.len() + rezerva).max(64)
}

/// Dĺžka riadku v časti – príliš dlhý sa skráti na hranici znaku (bez nového riadku).
fn dlzka_v_casti(r: &str, miesto: usize) -> usize {
    if r.len() < miesto {
        return r.len();
    }
    let mut k = miesto - 2;
    while !r.is_char_boundary(k) {
        k -= 1;
    }
    k
}

/// **H398:** koľko častí by [`rozdel`] potreboval, aby nevynechal žiadny riadok (rovnaké balenie po riadkoch –
/// výber riadkov súhrnu podľa prednosti sa dá overiť bez zostavenia textov).
pub fn potrebne_casti<S: AsRef<str>>(hlavicka: &str, riadky: &[S], najviac_b: usize) -> usize {
    let miesto = miesto_v_casti(hlavicka, najviac_b);
    let (mut n, mut c) = (1usize, 0usize);
    for r in riadky {
        let l = dlzka_v_casti(r.as_ref(), miesto) + 1;
        if c + l > miesto {
            n += 1;
            c = 0;
        }
        c += l;
    }
    n
}

/// Hlavička hlásenia (bez `cast=`): formát, druh, id hlásenia (rovnaké pre všetky časti), pseudonym, čas UTC.
pub fn hlavicka(druh: Druh, id: &str, pseudonym: &str, cas: &str) -> String {
    format!("hlasenie=1\ndruh={}\nid={id}\npseudonym={pseudonym}\ncas={cas}\n", druh.slovo())
}

// ---------------------------------------------------------------------------------------------------------------
// pravidlá frekvencie súhrnu (H360 doplnok vlastníka 22. 12. 08:45–08:46; H398 vlastník 23. 12. 21:30)
// ---------------------------------------------------------------------------------------------------------------

/// Pravidlá súhrnu a kritických správ – predvolené podľa vlastníka, zmena na diaľku podpísanými riadkami kanála
/// (`nastav <kľúč>=<hodnota>`, [`crate::kanal::POVOLENE`]).
///
/// **H398 (vlastník 23. 12.: „prvé 2 týždne každý deň, potom raz za týždeň a potom raz za mesiac“):** dni 0–13 od
/// prvého štartu denne, potom raz za 7 dní do 42. dňa, potom raz za 30 dní; po kritickej udalosti 7 dní denne
/// a potom späť do fázy podľa veku krabičky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pravidla {
    /// pevný interval súhrnu v dňoch (1–31); 0 = automaticky podľa pravidiel nižšie
    pub suhrn_dni: u32,
    /// denný súhrn prvých N dní od prvého štartu (vlastník: 14 – ako podrobné meranie)
    pub denne_dni: u32,
    /// po kritickej udalosti denný súhrn N dní (vlastník: 7)
    pub po_kritickej_dni: u32,
    /// interval po dennom období – týždenný (H398: 7 dní; H360 mal 3)
    pub pokoj_dni: u32,
    /// koľko dní po dennom období trvá týždenný interval, potom dlhý (H398: 28 → mesačne od 14 + 28 = 42. dňa;
    /// ráta sa od prvého štartu, kritická udalosť ho neposúva)
    pub tyzden_po_dni: u32,
    /// dlhý interval (H398: mesačný – 30 dní; H360 mal 7)
    pub dlhy_dni: u32,
    /// najviac kritických správ za deň (UTC)
    pub kriticke_najviac_den: u32,
    /// najmenej minút medzi kritickými správami
    pub kriticke_odstup_min: u32,
    /// podrobné meranie N dní od prvého štartu
    pub podrobne_dni: u32,
    /// pozastavené na diaľku (vlákno A – napr. problém relé); nikdy nezapne hlásenia, ktoré používateľ vypol
    pub pozastavene: bool,
    /// téma na relé
    pub tema: String,
    /// relé (`https://host`)
    pub rele: String,
}

impl Default for Pravidla {
    fn default() -> Self {
        Pravidla {
            suhrn_dni: 0,
            denne_dni: 14,
            po_kritickej_dni: 7,
            pokoj_dni: 7,
            tyzden_po_dni: 28,
            dlhy_dni: 30,
            kriticke_najviac_den: 12,
            kriticke_odstup_min: 10,
            podrobne_dni: 14,
            pozastavene: false,
            tema: TEMA.to_string(),
            rele: RELE.to_string(),
        }
    }
}

/// Dlhší interval najskôr toľko dní po poslednej kritickej udalosti (vlastník 22. 12.: „3 dni bez kritickej
/// udalosti“) – platí aj keď sa na diaľku skráti denný súhrn po kritickej.
pub const POKOJ_NAJMENEJ_DNI: u32 = 3;

impl Pravidla {
    /// Pravidlá s nastaveniami kanála (`kľúč` → hodnota; už overené [`crate::kanal::over_nastavenie`]).
    pub fn s_nastaveniami(h: &BTreeMap<String, String>) -> Pravidla {
        let mut p = Pravidla::default();
        let c = |k: &str, d: u32| h.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
        p.suhrn_dni = c("hlasenia_suhrn_dni", p.suhrn_dni);
        p.denne_dni = c("hlasenia_denne_dni", p.denne_dni);
        p.po_kritickej_dni = c("hlasenia_po_kritickej_dni", p.po_kritickej_dni);
        p.pokoj_dni = c("hlasenia_pokoj_dni", p.pokoj_dni);
        p.tyzden_po_dni = c("hlasenia_tyzden_po_dni", p.tyzden_po_dni);
        p.dlhy_dni = c("hlasenia_dlhy_dni", p.dlhy_dni);
        p.kriticke_najviac_den = c("hlasenia_kriticke_najviac_den", p.kriticke_najviac_den);
        p.kriticke_odstup_min = c("hlasenia_kriticke_odstup_min", p.kriticke_odstup_min);
        p.podrobne_dni = c("meranie_podrobne_dni", p.podrobne_dni);
        p.pozastavene = h.get("hlasenia_pozastavit").is_some_and(|v| v == "ano");
        if let Some(t) = h.get("hlasenia_tema") {
            p.tema = t.clone();
        }
        if let Some(r) = h.get("hlasenia_rele") {
            p.rele = r.clone();
        }
        p
    }

    /// **Interval súhrnu v dňoch** (H398, vlastník 23. 12.): dni 0 až [`Pravidla::denne_dni`] − 1 (0–13) od prvého
    /// štartu denne; potom raz za [`Pravidla::pokoj_dni`] (7) dní do dňa `denne_dni + tyzden_po_dni` (42); potom raz
    /// za [`Pravidla::dlhy_dni`] (30). Po kritickej udalosti denne [`Pravidla::po_kritickej_dni`] (7, najmenej
    /// [`POKOJ_NAJMENEJ_DNI`]) dní a potom **späť do fázy podľa veku krabičky** (týždenne alebo mesačne – kritická
    /// fázu neposúva). `dni_od_prveho` – celé dni od prvého štartu kľúča, `dni_od_kritickej` – od poslednej
    /// kritickej (`None` = nikdy). Pevný [`Pravidla::suhrn_dni`] (na diaľku) má prednosť pred všetkým.
    pub fn interval_suhrnu(&self, dni_od_prveho: u32, dni_od_kritickej: Option<u32>) -> u32 {
        if self.suhrn_dni > 0 {
            return self.suhrn_dni;
        }
        if dni_od_prveho < self.denne_dni {
            return 1;
        }
        let po_kritickej = self.po_kritickej_dni.max(POKOJ_NAJMENEJ_DNI);
        if dni_od_kritickej.is_some_and(|k| k < po_kritickej) {
            return 1;
        }
        if dni_od_prveho < self.denne_dni.saturating_add(self.tyzden_po_dni) {
            self.pokoj_dni.max(1)
        } else {
            self.dlhy_dni.max(1)
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// relé: požiadavky a rozbor odpovede poll
// ---------------------------------------------------------------------------------------------------------------

/// Platná téma relé: 24–64 znakov `A-Z a-z 0-9 _ -`.
pub fn platna_tema(t: &str) -> bool {
    (24..=64).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Platná adresa relé: `https://` a meno hostiteľa (`a-z 0-9 . -`), bez cesty, portu a prihlasovacích údajov.
pub fn platne_rele(r: &str) -> bool {
    r.strip_prefix("https://").is_some_and(|h| {
        (3..=100).contains(&h.len())
            && h.contains('.')
            && !h.starts_with(['.', '-'])
            && !h.ends_with(['.', '-'])
            && h.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
    })
}

/// Adresa na odoslanie (POST).
pub fn adresa_odoslania(rele: &str, tema: &str) -> String {
    format!("{rele}/{tema}")
}

/// Platné id správy relé (ntfy: 12 znakov `A-Z a-z 0-9`; berieme 1–32).
pub fn platne_id(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Adresa stiahnutia (poll): `GET <relé>/<téma>/json?poll=1&since=<id|all>`.
pub fn adresa_poll(rele: &str, tema: &str, od: Option<&str>) -> String {
    let since = od.filter(|i| platne_id(i)).unwrap_or("all");
    format!("{rele}/{tema}/json?poll=1&since={since}")
}

/// Správa prijatá z relé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prijata {
    pub id: String,
    /// čas relé (sekundy od 1970, UTC)
    pub cas: u64,
    pub sprava: String,
}

/// Hodnota poľa JSON najvyššej úrovne (vnorené objekty a polia sa preskočia).
#[derive(Debug, Clone, PartialEq)]
enum Hodnota {
    Text(String),
    Cislo(String),
    Ine,
}

/// Prečíta reťazec JSON od úvodzovky na `i` (RFC 8259 7); vráti text a index za koncovou úvodzovkou.
fn retazec(b: &[u8], mut i: usize) -> Option<(String, usize)> {
    if b.get(i) != Some(&b'"') {
        return None;
    }
    i += 1;
    let mut v: Vec<u8> = Vec::new();
    let mut nahradne: Option<u16> = None;
    while i < b.len() {
        match b[i] {
            b'"' => return Some((String::from_utf8_lossy(&v).into_owned(), i + 1)),
            b'\\' => {
                let e = *b.get(i + 1)?;
                i += 2;
                let c: char = match e {
                    b'"' => '"',
                    b'\\' => '\\',
                    b'/' => '/',
                    b'b' => '\u{8}',
                    b'f' => '\u{c}',
                    b'n' => '\n',
                    b'r' => '\r',
                    b't' => '\t',
                    b'u' => {
                        let h = std::str::from_utf8(b.get(i..i + 4)?).ok()?;
                        let n = u16::from_str_radix(h, 16).ok()?;
                        i += 4;
                        if (0xD800..0xDC00).contains(&n) {
                            nahradne = Some(n);
                            continue;
                        }
                        let kod = match nahradne.take() {
                            Some(hi) if (0xDC00..0xE000).contains(&n) => {
                                0x10000 + ((u32::from(hi) - 0xD800) << 10) + (u32::from(n) - 0xDC00)
                            }
                            _ => u32::from(n),
                        };
                        char::from_u32(kod).unwrap_or('\u{fffd}')
                    }
                    _ => return None,
                };
                let mut buf = [0u8; 4];
                v.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
            c => {
                v.push(c);
                i += 1;
            }
        }
    }
    None
}

/// Preskočí hodnotu JSON od `i` (aj vnorenú); vráti index za ňou.
fn preskoc(b: &[u8], mut i: usize) -> Option<usize> {
    let mut hlbka = 0i32;
    loop {
        match *b.get(i)? {
            b'"' => i = retazec(b, i)?.1,
            b'{' | b'[' => {
                hlbka += 1;
                i += 1;
            }
            b'}' | b']' => {
                if hlbka == 0 {
                    return Some(i);
                }
                hlbka -= 1;
                i += 1;
                if hlbka == 0 {
                    return Some(i);
                }
            }
            b',' if hlbka == 0 => return Some(i),
            _ => i += 1,
        }
    }
}

/// Polia najvyššej úrovne jedného objektu JSON v riadku.
fn polia_json(r: &str) -> Option<BTreeMap<String, Hodnota>> {
    let b = r.trim().as_bytes();
    let ws = |b: &[u8], mut i: usize| {
        while b.get(i).is_some_and(|c| c.is_ascii_whitespace()) {
            i += 1;
        }
        i
    };
    let mut i = ws(b, 0);
    if b.get(i) != Some(&b'{') {
        return None;
    }
    i = ws(b, i + 1);
    let mut v = BTreeMap::new();
    if b.get(i) == Some(&b'}') {
        return Some(v);
    }
    loop {
        let (k, j) = retazec(b, i)?;
        i = ws(b, j);
        if b.get(i) != Some(&b':') {
            return None;
        }
        i = ws(b, i + 1);
        let h = match b.get(i)? {
            b'"' => {
                let (t, j) = retazec(b, i)?;
                i = j;
                Hodnota::Text(t)
            }
            c if c.is_ascii_digit() || *c == b'-' => {
                let z = i;
                while b
                    .get(i)
                    .is_some_and(|c| c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E'))
                {
                    i += 1;
                }
                Hodnota::Cislo(String::from_utf8_lossy(&b[z..i]).into_owned())
            }
            _ => {
                i = preskoc(b, i)?;
                Hodnota::Ine
            }
        };
        v.insert(k, h);
        i = ws(b, i);
        match b.get(i)? {
            b',' => i = ws(b, i + 1),
            b'}' => return Some(v),
            _ => return None,
        }
    }
}

/// Rozbor odpovede poll (riadky JSON, jeden objekt na riadok): len udalosti `message` s témou `tema`, platným id
/// a správou. Iné udalosti (`open`, `keepalive`, `poll_request`) a pokazené riadky sa preskočia.
pub fn rozober_poll(telo: &str, tema: &str) -> Vec<Prijata> {
    let mut v = Vec::new();
    for r in telo.lines().filter(|r| !r.trim().is_empty()) {
        let Some(p) = polia_json(r) else { continue };
        let text = |k: &str| match p.get(k) {
            Some(Hodnota::Text(t)) => Some(t.as_str()),
            _ => None,
        };
        if text("event") != Some("message") || text("topic") != Some(tema) {
            continue;
        }
        let (Some(id), Some(sprava)) = (text("id"), text("message")) else { continue };
        let cas = match p.get("time") {
            Some(Hodnota::Cislo(c)) => c.parse().unwrap_or(0),
            _ => 0,
        };
        if platne_id(id) && cas > 0 {
            v.push(Prijata { id: id.to_string(), cas, sprava: sprava.to_string() });
        }
    }
    v
}

// ---------------------------------------------------------------------------------------------------------------
// server: surové správy (zašifrované) do priečinka meraní
// ---------------------------------------------------------------------------------------------------------------

/// Dátum `RRRR-MM-DD` (UTC) zo sekúnd od 1970.
pub fn datum(cas: u64) -> String {
    let (r, m, d) = crate::cas::datum_z_dni((cas / 86_400) as i64);
    format!("{r:04}-{m:02}-{d:02}")
}

/// Relatívna cesta surového súboru dňa: `_externe/RRRR-MM/<pseudonym>/SIFRA_RRRR-MM-DD.txt`.
pub fn cesta_surovych(cas: u64, pseudonym: &str) -> String {
    let d = datum(cas);
    format!("{EXTERNE}/{}/{pseudonym}/{SUROVE}{d}.txt", &d[..7])
}

/// Riadok surového súboru: `<id> <čas> <správa>`.
pub fn riadok_surovy(p: &Prijata) -> String {
    format!("{} {} {}\n", p.id, p.cas, p.sprava.trim())
}

/// Riadok surového súboru späť (id, čas, správa).
pub fn z_riadku_suroveho(r: &str) -> Option<Prijata> {
    let mut c = r.trim_end_matches(['\n', '\r']).splitn(3, ' ');
    let id = c.next()?;
    let cas = c.next()?.parse().ok()?;
    let sprava = c.next()?;
    platne_id(id).then(|| Prijata { id: id.to_string(), cas, sprava: sprava.to_string() })
}

fn cesta_v(koren: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(koren.to_path_buf(), |p, k| p.join(k))
}

/// Výsledok uloženia na serveri.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ulozene {
    pub nove: usize,
    pub duplicitne: usize,
    /// nemajú tvar správy hlásení (smeti na verejnej téme) – neuložia sa
    pub smeti: usize,
    /// nad denným limitom [`SERVER_NAJVIAC_DEN`] – neuložia sa
    pub nad_limit: usize,
}

/// Koľko správ dňa `d` (UTC) je už uložených (všetky pseudonymy) a ich id.
fn ulozene_dna(koren: &Path, d: &str) -> (usize, std::collections::BTreeSet<String>) {
    let mut n = 0;
    let mut ids = std::collections::BTreeSet::new();
    let mesiac = koren.join(EXTERNE).join(&d[..7]);
    for e in fs::read_dir(&mesiac).into_iter().flatten().flatten() {
        let Ok(t) = fs::read_to_string(e.path().join(format!("{SUROVE}{d}.txt"))) else { continue };
        for r in t.lines() {
            if let Some(p) = z_riadku_suroveho(r) {
                n += 1;
                ids.insert(p.id);
            }
        }
    }
    (n, ids)
}

/// **Server zberača:** uloží prijaté správy **zašifrované** (nič nedešifruje) do
/// `MERANIA/_externe/RRRR-MM/<pseudonym>/SIFRA_RRRR-MM-DD.txt` (len pripisuje, nič nemaže). Správy bez tvaru
/// hlásení sa zahodia; najviac [`SERVER_NAJVIAC_DEN`] za deň; rovnaké id sa neuloží dvakrát.
pub fn uloz_na_serveri(koren: &Path, prijate: &[Prijata]) -> io::Result<Ulozene> {
    let mut u = Ulozene::default();
    let mut dni: BTreeMap<String, (usize, std::collections::BTreeSet<String>)> = BTreeMap::new();
    for p in prijate {
        let Some((pseudonym, _)) = tvar_spravy(&p.sprava) else {
            u.smeti += 1;
            continue;
        };
        let d = datum(p.cas);
        let (n, ids) = dni.entry(d.clone()).or_insert_with(|| ulozene_dna(koren, &d));
        if ids.contains(&p.id) {
            u.duplicitne += 1;
            continue;
        }
        if *n >= SERVER_NAJVIAC_DEN {
            u.nad_limit += 1;
            continue;
        }
        let cesta = cesta_v(koren, &cesta_surovych(p.cas, pseudonym));
        if let Some(d) = cesta.parent() {
            fs::create_dir_all(d)?;
        }
        let mut f = fs::OpenOptions::new().create(true).append(true).open(&cesta)?;
        f.write_all(riadok_surovy(p).as_bytes())?;
        f.sync_all()?;
        *n += 1;
        ids.insert(p.id.clone());
        u.nove += 1;
    }
    Ok(u)
}

fn posledne_vsetky(koren: &Path) -> BTreeMap<String, String> {
    fs::read_to_string(koren.join(EXTERNE).join(POSLEDNA))
        .unwrap_or_default()
        .lines()
        .filter_map(|r| {
            let (t, id) = r.trim().split_once(' ')?;
            (platna_tema(t) && platne_id(id.trim())).then(|| (t.to_string(), id.trim().to_string()))
        })
        .collect()
}

/// Posledné prijaté id témy (server – `since=`).
pub fn posledne_id(koren: &Path, tema: &str) -> Option<String> {
    posledne_vsetky(koren).remove(tema)
}

/// Zapíše posledné prijaté id témy (prepíše malý súbor stavu servera – nie meranie; nesynchronizuje sa).
pub fn uloz_posledne_id(koren: &Path, tema: &str, id: &str) -> io::Result<()> {
    if !platne_id(id) || !platna_tema(tema) {
        return Ok(());
    }
    let mut v = posledne_vsetky(koren);
    v.insert(tema.to_string(), id.to_string());
    let d = koren.join(EXTERNE);
    fs::create_dir_all(&d)?;
    let mut t = String::from("# H360: posledná správa z relé pre každú tému (since=)\n");
    for (k, i) in &v {
        t.push_str(&format!("{k} {i}\n"));
    }
    fs::write(d.join(POSLEDNA), t)
}

/// Súbor tém v koreni priečinka meraní (PC ho tam položí, synchronizácia ho prenesie na server): riadky
/// `tema=<téma>` a voliteľne `rele=https://…` – keď vlákno A tému na diaľku zmení (`nastav hlasenia_tema`).
pub const SUBOR_TEM: &str = "_hlasenia-temy.txt";

/// Témy a relé, ktoré server sťahuje: vždy [`RELE`]/[`TEMA`] a navyše platné riadky [`SUBOR_TEM`] (najviac 8).
pub fn temy(text: Option<&str>) -> Vec<(String, String)> {
    let mut v = vec![(RELE.to_string(), TEMA.to_string())];
    let mut rele = RELE.to_string();
    for r in text.unwrap_or("").lines().map(str::trim) {
        if let Some(x) = r.strip_prefix("rele=").filter(|x| platne_rele(x)) {
            rele = x.to_string();
        } else if let Some(t) = r.strip_prefix("tema=").filter(|t| platna_tema(t)) {
            let p = (rele.clone(), t.to_string());
            if !v.contains(&p) && v.len() < 8 {
                v.push(p);
            }
        }
    }
    v
}

/// **Synchronizácia:** z priečinka `_externe/` sa medzi serverom a PC prenášajú len surové súbory `SIFRA_…`;
/// dešifrované `HLASENIA_…`, stav PC a stav servera ostávajú tam, kde vznikli (dešifrované nikdy na server).
pub fn nesynchronizovat(cesta: &str) -> bool {
    cesta.strip_prefix(EXTERNE).and_then(|z| z.strip_prefix('/')).is_some_and(|z| {
        let meno = z.rsplit('/').next().unwrap_or("");
        !(meno.starts_with(SUROVE) && meno.ends_with(".txt") && z.split('/').count() == 3)
    })
}

// ---------------------------------------------------------------------------------------------------------------
// PC: dešifrovanie
// ---------------------------------------------------------------------------------------------------------------

/// Cesta k tajnému kľúču na PC: `<rodič priečinka meraní>/KLUCE/hlasenia-tajny.txt`.
pub fn cesta_tajneho(koren: &Path) -> Option<PathBuf> {
    koren.parent().map(|p| p.join(PRIECINOK_KLUCOV).join(SUBOR_TAJNEHO))
}

/// Výsledok dešifrovania na PC (do okna a denníka len počty).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VysledokPc {
    pub nove: usize,
    pub kriticke: usize,
    /// nedešifrovateľné (smeti, zlý kľúč) – zahodené
    pub smeti: usize,
}

fn citaj_spracovane(d: &Path) -> BTreeMap<String, u64> {
    fs::read_to_string(d.join(SPRACOVANE))
        .unwrap_or_default()
        .lines()
        .filter_map(|r| {
            let (m, n) = r.trim().rsplit_once(' ')?;
            Some((m.to_string(), n.parse().ok()?))
        })
        .collect()
}

fn zapis_spracovane(d: &Path, s: &BTreeMap<String, u64>) -> io::Result<()> {
    let mut t = String::from("# H360: koľko bajtov surových súborov je už dešifrovaných (len PC)\n");
    for (m, n) in s {
        t.push_str(&format!("{m} {n}\n"));
    }
    let docasny = d.join(format!("{SPRACOVANE}.tmp"));
    fs::write(&docasny, t)?;
    fs::rename(docasny, d.join(SPRACOVANE))
}

/// **PC vlastníka:** dešifruje nové riadky surových súborov `_externe/RRRR-MM/<pseudonym>/SIFRA_*.txt` do
/// čitateľných `HLASENIA_RRRR-MM-DD.txt` vedľa nich (pripisuje, nič nemaže). Kde skončil, si pamätá v
/// [`SPRACOVANE`] (spracúvajú sa len celé riadky). Nedešifrovateľné správy sa zahodia (počet [`VysledokPc::smeti`]).
pub fn desifruj_priecinok(koren: &Path, tajny: &[u8; 32]) -> io::Result<VysledokPc> {
    let mut v = VysledokPc::default();
    let ext = koren.join(EXTERNE);
    let mut mesiace: Vec<PathBuf> =
        fs::read_dir(&ext).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    mesiace.sort();
    for m in mesiace {
        let mut pseudonymy: Vec<PathBuf> = fs::read_dir(&m)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        pseudonymy.sort();
        for d in pseudonymy {
            let mut spracovane = citaj_spracovane(&d);
            let mut zmena = false;
            let mut subory: Vec<String> = fs::read_dir(&d)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with(SUROVE) && n.ends_with(".txt"))
                .collect();
            subory.sort();
            for meno in subory {
                let od = spracovane.get(&meno).copied().unwrap_or(0);
                let mut f = fs::File::open(d.join(&meno))?;
                let dlzka = f.metadata()?.len();
                if dlzka <= od {
                    continue;
                }
                f.seek(SeekFrom::Start(od))?;
                let mut b = Vec::new();
                f.take(dlzka - od).read_to_end(&mut b)?;
                // len celé riadky (server môže práve pripisovať)
                let Some(koniec) = b.iter().rposition(|&c| c == b'\n') else { continue };
                let den = meno.trim_start_matches(SUROVE).trim_end_matches(".txt");
                let mut citatelne = String::new();
                for r in String::from_utf8_lossy(&b[..=koniec]).lines() {
                    let Some(p) = z_riadku_suroveho(r) else {
                        if !r.trim().is_empty() {
                            v.smeti += 1;
                        }
                        continue;
                    };
                    match desifruj(tajny, &p.sprava) {
                        Ok(s) => {
                            v.nove += 1;
                            if s.text.lines().any(|l| l == "druh=kriticke") {
                                v.kriticke += 1;
                            }
                            let cas = cas_utc(p.cas);
                            citatelne.push_str(&format!(
                                "=== prijaté relé {cas} UTC · id {} ===\n{}\n",
                                p.id,
                                s.text.trim_end()
                            ));
                        }
                        Err(_) => v.smeti += 1,
                    }
                }
                if !citatelne.is_empty() {
                    let mut o = fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(d.join(format!("{CITATELNE}{den}.txt")))?;
                    o.write_all(citatelne.as_bytes())?;
                }
                spracovane.insert(meno, od + koniec as u64 + 1);
                zmena = true;
            }
            if zmena {
                zapis_spracovane(&d, &spracovane)?;
            }
        }
    }
    Ok(v)
}

/// Čas `RRRR-MM-DD hh:mm:ss` (UTC).
pub fn cas_utc(cas: u64) -> String {
    let s = cas % 86_400;
    format!("{} {:02}:{:02}:{:02}", datum(cas), s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn par(i: u8) -> ([u8; 32], String) {
        par_klucov(&[i.wrapping_mul(53).wrapping_add(7); 40])
    }

    fn nahoda(i: u8) -> [u8; 40] {
        let mut n = [0u8; 40];
        for (j, b) in n.iter_mut().enumerate() {
            *b = (j as u8).wrapping_mul(31).wrapping_add(i);
        }
        n
    }

    /// **H360:** base64 podľa RFC 4648 10 (testovacie vektory) tam a späť.
    #[test]
    fn h360_base64() {
        for (a, b) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(a.as_bytes()), b);
            assert_eq!(z_base64(b).unwrap(), a.as_bytes());
        }
        assert_eq!(z_base64("Zm9"), None);
        assert_eq!(z_base64("Zm=v"), None);
        assert_eq!(z_base64("Z!9v"), None);
        let d: Vec<u8> = (0..=255).collect();
        assert_eq!(z_base64(&base64(&d)).unwrap(), d);
    }

    /// **H360:** šifrovanie a dešifrovanie testovacím kľúčom; zlý kľúč, zmenená šifra a vymenený pseudonym → chyba;
    /// každá správa má iný jednorazový kľúč.
    #[test]
    fn h360_sifrovanie() {
        let (t, v) = par(1);
        let text = "hlasenie=1\ndruh=suhrn\nteplota_max=71.5\nčas=ľščťž\n";
        let s = zasifruj(&v, "0123456789abcdef", text.as_bytes(), &nahoda(1)).unwrap();
        assert!(s.starts_with("OH1 0123456789abcdef "), "{s}");
        let d = desifruj(&t, &s).unwrap();
        assert_eq!((d.pseudonym.as_str(), d.text.as_str()), ("0123456789abcdef", text));
        // zlý kľúč
        let (t2, _) = par(2);
        assert_eq!(desifruj(&t2, &s), Err(ChybaDesifrovania::Znacka));
        // zmenená šifra (bajt uprostred)
        let (_, telo) = tvar_spravy(&s).unwrap();
        let mut b = z_base64(telo).unwrap();
        b[70] ^= 1;
        let zmenena = format!("OH1 0123456789abcdef {}", base64(&b));
        assert_eq!(desifruj(&t, &zmenena), Err(ChybaDesifrovania::Znacka));
        // vymenený pseudonym navonok (AAD)
        let iny = s.replace("OH1 0123456789abcdef", "OH1 fedcba9876543210");
        assert_eq!(desifruj(&t, &iny), Err(ChybaDesifrovania::Znacka));
        // zlý bod R
        let mut b = z_base64(telo).unwrap();
        b[10] ^= 0x40;
        assert!(desifruj(&t, &format!("OH1 0123456789abcdef {}", base64(&b))).is_err());
        // smeti
        for z in ["", "ahoj", "OH1 0123456789abcdef", "OH2 0123456789abcdef AAAA", "OH1 0123 AAAA"] {
            assert_eq!(desifruj(&t, z), Err(ChybaDesifrovania::Tvar), "{z}");
        }
        // iná náhoda – iná šifra, rovnaký text
        let s2 = zasifruj(&v, "0123456789abcdef", text.as_bytes(), &nahoda(2)).unwrap();
        assert_ne!(s, s2);
        assert_eq!(desifruj(&t, &s2).unwrap().text, text);
        // zlý pseudonym a kľúč príjemcu
        assert!(zasifruj(&v, "XYZ", b"x", &nahoda(1)).is_err());
        assert!(zasifruj("04ab", "0123456789abcdef", b"x", &nahoda(1)).is_err());
        // verejný kľúč v kóde je platný bod a dá sa zašifrovať
        assert!(zasifruj(VEREJNY_KLUC, "0123456789abcdef", b"x", &nahoda(3)).is_ok());
        assert!(
            desifruj(&t, &zasifruj(VEREJNY_KLUC, "0123456789abcdef", b"x", &nahoda(3)).unwrap()).is_err()
        );
        // súbor s tajným kľúčom
        assert_eq!(tajny_z_textu(&tajny_do_textu(&t, &v)).unwrap(), t);
        assert!(tajny_z_textu(&tajny_do_textu(&t, &par(3).1)).is_err());
        assert_eq!(verejny_k(&t), v);
        assert!(platna_tema(TEMA) && platne_rele(RELE));
    }

    /// **H360:** veľkosť – plný text [`NAJVIAC_TEXT_B`] po šifrovaní a base64 ≤ 4 096 B; delenie na najviac 3 časti
    /// po riadkoch, skrátenie a hlavička v každej časti.
    #[test]
    fn h360_velkost_a_delenie() {
        let (t, v) = par(4);
        let s = zasifruj(&v, "0123456789abcdef", &vec![b'x'; NAJVIAC_TEXT_B], &nahoda(4)).unwrap();
        assert!(s.len() <= NAJVIAC_SPRAVA_B, "{}", s.len());
        assert_eq!(desifruj(&t, &s).unwrap().text.len(), NAJVIAC_TEXT_B);
        let h = hlavicka(Druh::Suhrn, "a1b2c3d4", "0123456789abcdef", "2026-12-22 08:00:00");
        // malé – jedna časť
        let c = rozdel(&h, &["den=2026-12-22 starty=1".to_string()], NAJVIAC_TEXT_B, NAJVIAC_CASTI);
        assert_eq!(c.len(), 1);
        assert!(c[0].starts_with(&h) && c[0].contains("cast=1/1\n"), "{}", c[0]);
        // veľké – 3 časti, zvyšok skrátený
        let riadky: Vec<String> = (0..400).map(|i| format!("riadok {i:03} {}", "x".repeat(40))).collect();
        let c = rozdel(&h, &riadky, NAJVIAC_TEXT_B, NAJVIAC_CASTI);
        assert_eq!(c.len(), 3);
        for (i, k) in c.iter().enumerate() {
            assert!(k.len() <= NAJVIAC_TEXT_B, "{}", k.len());
            assert!(k.starts_with(&h) && k.contains(&format!("cast={}/3\n", i + 1)));
        }
        assert!(c[2].contains("skratene="), "{}", c[2]);
        assert!(!c[0].contains("skratene="));
        // všetky časti po šifrovaní ≤ 4 096 B
        for k in &c {
            assert!(
                zasifruj(&v, "0123456789abcdef", k.as_bytes(), &nahoda(5)).unwrap().len() <= NAJVIAC_SPRAVA_B
            );
        }
        // stredne veľké – 2 časti bez skrátenia, poradie riadkov zachované
        let riadky: Vec<String> = (0..80).map(|i| format!("r{i:03} {}", "y".repeat(40))).collect();
        let c = rozdel(&h, &riadky, NAJVIAC_TEXT_B, NAJVIAC_CASTI);
        assert_eq!(c.len(), 2);
        let spolu: Vec<&str> = c.iter().flat_map(|k| k.lines()).filter(|r| r.starts_with('r')).collect();
        assert_eq!(spolu.len(), 80);
        assert!(spolu.windows(2).all(|w| w[0] < w[1]));
        // príliš dlhý riadok sa skráti na hranici znaku
        let c = rozdel(&h, &["ž".repeat(3000)], NAJVIAC_TEXT_B, NAJVIAC_CASTI);
        assert!(c.len() == 1 && c[0].len() <= NAJVIAC_TEXT_B);
    }

    /// **H398:** rozvrh súhrnu podľa vlastníka (23. 12.) – dni 0–13 denne, potom raz za 7 dní do 42. dňa, potom raz za
    /// 30 dní; kritická → denne 7 dní a potom späť do fázy podľa veku krabičky; pevný interval na diaľku má prednosť.
    #[test]
    fn h398_frekvencia_suhrnu() {
        let p = Pravidla::default();
        for (den, interval) in
            [(0, 1), (13, 1), (14, 7), (20, 7), (41, 7), (42, 30), (71, 30), (72, 30), (400, 30)]
        {
            assert_eq!(p.interval_suhrnu(den, None), interval, "deň {den}");
        }
        // kritická v deň 50 (mesačná fáza) → denne dni 50–56, deň 57 späť mesačne
        for den in 50..57 {
            assert_eq!(p.interval_suhrnu(den, Some(den - 50)), 1, "deň {den} po kritickej");
        }
        assert_eq!(p.interval_suhrnu(57, Some(7)), 30);
        assert_eq!(p.interval_suhrnu(80, Some(30)), 30);
        // kritická v deň 13 → denne do dňa 19, deň 20 späť týždenne (fáza podľa veku, nie od kritickej)
        assert_eq!(p.interval_suhrnu(14, Some(1)), 1);
        assert_eq!(p.interval_suhrnu(19, Some(6)), 1);
        assert_eq!(p.interval_suhrnu(20, Some(7)), 7);
        // kritická v deň 38 → denne do dňa 44, deň 45 už mesačne
        assert_eq!(p.interval_suhrnu(42, Some(4)), 1);
        assert_eq!(p.interval_suhrnu(45, Some(7)), 30);
        // kritická v prvých dňoch – po 14 dňoch bežne týždenne
        assert_eq!(p.interval_suhrnu(14, Some(10)), 7);
        // na diaľku: pevný interval (aj mesačný), kratšie denné obdobie, po kritickej 0 → aj tak 3 dni denne
        let mut h = BTreeMap::new();
        h.insert("hlasenia_suhrn_dni".to_string(), "5".to_string());
        assert_eq!(Pravidla::s_nastaveniami(&h).interval_suhrnu(0, Some(0)), 5);
        h.insert("hlasenia_suhrn_dni".to_string(), "31".to_string());
        assert_eq!(Pravidla::s_nastaveniami(&h).interval_suhrnu(60, Some(0)), 31);
        let mut h = BTreeMap::new();
        h.insert("hlasenia_denne_dni".to_string(), "3".to_string());
        h.insert("hlasenia_po_kritickej_dni".to_string(), "0".to_string());
        let q = Pravidla::s_nastaveniami(&h);
        assert_eq!(q.interval_suhrnu(3, None), 7);
        assert_eq!(q.interval_suhrnu(30, None), 7);
        assert_eq!(q.interval_suhrnu(31, None), 30, "mesačne od 3 + 28 = 31. dňa");
        assert_eq!(q.interval_suhrnu(10, Some(1)), 1);
        assert_eq!(q.interval_suhrnu(10, Some(3)), 7);
        // na diaľku: späť na starý rozvrh H360 (3 dni, po 7 dňoch týždenne)
        let mut h = BTreeMap::new();
        h.insert("hlasenia_pokoj_dni".to_string(), "3".to_string());
        h.insert("hlasenia_tyzden_po_dni".to_string(), "7".to_string());
        h.insert("hlasenia_dlhy_dni".to_string(), "7".to_string());
        let r = Pravidla::s_nastaveniami(&h);
        assert_eq!([14, 20, 21, 100].map(|d| r.interval_suhrnu(d, None)), [3, 3, 7, 7]);
        assert_eq!(Pravidla::s_nastaveniami(&BTreeMap::new()), Pravidla::default());
        // všetky predvolené hodnoty sú v medziach bieleho zoznamu (dajú sa poslať aj na diaľku)
        let d = Pravidla::default();
        for (k, v) in [
            ("hlasenia_suhrn_dni", d.suhrn_dni),
            ("hlasenia_denne_dni", d.denne_dni),
            ("hlasenia_po_kritickej_dni", d.po_kritickej_dni),
            ("hlasenia_pokoj_dni", d.pokoj_dni),
            ("hlasenia_tyzden_po_dni", d.tyzden_po_dni),
            ("hlasenia_dlhy_dni", d.dlhy_dni),
        ] {
            assert_eq!(crate::kanal::over_nastavenie(k, &v.to_string()), Ok(v.to_string()), "{k}");
        }
    }

    /// **H398:** [`potrebne_casti`] balí rovnako ako [`rozdel`] – keď stačí `n` častí, rozdel nič nevynechá; 8 častí
    /// po šifrovaní ≤ 4 096 B.
    #[test]
    fn h398_potrebne_casti_ako_rozdel() {
        let (_, v) = par(8);
        let h = hlavicka(Druh::Suhrn, "a1b2c3d4", "0123456789abcdef", "2026-12-22 08:00:00");
        for n in [1usize, 10, 57, 58, 120, 333, 1000] {
            let riadky: Vec<String> =
                (0..n).map(|i| format!("r{i:04} {}", "ž".repeat(i % 97) + &"x".repeat(i % 31))).collect();
            let treba = potrebne_casti(&h, &riadky, NAJVIAC_TEXT_B);
            let c = rozdel(&h, &riadky, NAJVIAC_TEXT_B, treba);
            assert_eq!(c.len(), treba, "{n}");
            assert!(c.iter().all(|k| !k.contains("skratene=") && k.len() <= NAJVIAC_TEXT_B), "{n}");
            if treba > 1 {
                let menej = rozdel(&h, &riadky, NAJVIAC_TEXT_B, treba - 1);
                assert!(menej.last().unwrap().contains("skratene="), "{n}: o časť menej už nestačí");
            }
        }
        // 8 plných častí – každá zašifrovaná ≤ 4 096 B, cast=i/8
        let riadky: Vec<String> = (0..2000).map(|i| format!("riadok {i:04} {}", "q".repeat(60))).collect();
        let c = rozdel(&h, &riadky, NAJVIAC_TEXT_B, NAJVIAC_CASTI_DLHY);
        assert_eq!(c.len(), NAJVIAC_CASTI_DLHY);
        for (i, k) in c.iter().enumerate() {
            assert!(k.len() <= NAJVIAC_TEXT_B && k.contains(&format!("cast={}/8\n", i + 1)));
            let s = zasifruj(&v, "0123456789abcdef", k.as_bytes(), &nahoda(i as u8)).unwrap();
            assert!(s.len() <= NAJVIAC_SPRAVA_B, "{}", s.len());
        }
    }

    /// **H360:** rozbor odpovede poll – len `message` s našou témou a platným id; iné udalosti, cudzia téma,
    /// pokazené riadky a vnorené polia (`attachment`, `tags`) sa zvládnu; úniky JSON (`\"`, `\u00e1`, náhradné páry).
    #[test]
    fn h360_poll() {
        let t = TEMA;
        let telo = format!(
            "{{\"id\":\"wze9zgqK41\",\"time\":1638542110,\"expires\":1638543112,\"event\":\"message\",\"topic\":\"{t}\",\
             \"message\":\"OH1 0123456789abcdef QUJD\"}}\n\
             {{\"id\":\"x1\",\"time\":1638542111,\"event\":\"keepalive\",\"topic\":\"{t}\"}}\n\
             {{\"id\":\"x2\",\"time\":1638542112,\"event\":\"message\",\"topic\":\"ina\",\"message\":\"cudzia\"}}\n\
             nie json\n\
             {{\"id\":\"bad id\",\"time\":1,\"event\":\"message\",\"topic\":\"{t}\",\"message\":\"x\"}}\n\
             {{\"id\":\"Ab3\",\"time\":1638542113,\"event\":\"message\",\"topic\":\"{t}\",\"tags\":[\"a\",\"b]\"],\
             \"attachment\":{{\"name\":\"x}}\",\"size\":5}},\"priority\":3,\
             \"message\":\"a\\\"b\\\\c\\u00e1\\ud83d\\ude00\\n\"}}\n\n"
        );
        let v = rozober_poll(&telo, t);
        assert_eq!(v.len(), 2, "{v:?}");
        assert_eq!(
            v[0],
            Prijata { id: "wze9zgqK41".into(), cas: 1638542110, sprava: "OH1 0123456789abcdef QUJD".into() }
        );
        assert_eq!(v[1].id, "Ab3");
        assert_eq!(v[1].sprava, "a\"b\\cá😀\n");
        assert_eq!(rozober_poll("", t), vec![]);
        assert!(adresa_poll(RELE, t, None).ends_with("/json?poll=1&since=all"));
        assert!(adresa_poll(RELE, t, Some("wze9zgqK41")).ends_with("since=wze9zgqK41"));
        assert!(adresa_poll(RELE, t, Some("a&b=c")).ends_with("since=all"));
        assert_eq!(adresa_odoslania(RELE, t), format!("https://ntfy.sh/{t}"));
        assert!(
            !platne_rele("http://ntfy.sh")
                && !platne_rele("https://ntfy.sh/x")
                && !platne_rele("https://a@b.c")
        );
        assert!(platne_rele("https://ntfy.example.org"));
        assert!(!platna_tema("kratka") && !platna_tema(&"a/".repeat(20)));
    }

    /// **H360:** tajný kľúč vlastníka patrí k verejnému kľúču v kóde – len keď je nastavená premenná
    /// `ORCHIDEA_H360_TAJNY` (cesta k `hlasenia-tajny.txt`; na PC vlastníka alebo pri vytvorení kľúča), inak nič.
    #[test]
    fn h360_tajny_kluc_vlastnika() {
        let Some(c) = std::env::var_os("ORCHIDEA_H360_TAJNY") else { return };
        let t = tajny_z_textu(&fs::read_to_string(c).unwrap()).unwrap();
        assert_eq!(verejny_k(&t), VEREJNY_KLUC);
        let s = zasifruj(VEREJNY_KLUC, "0123456789abcdef", b"skuska", &nahoda(9)).unwrap();
        assert_eq!(desifruj(&t, &s).unwrap().text, "skuska");
    }

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-h360-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// **H360:** server – uloží zašifrované správy do `_externe/RRRR-MM/<pseudonym>/SIFRA_…` (pripisuje), smeti
    /// zahodí, rovnaké id neuloží dvakrát, najviac 200 za deň; posledné id; čo sa synchronizuje.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h360_ukladanie_na_serveri() {
        let k = docasny("server");
        let (_, v) = par(5);
        let cas = 1_797_897_600; // 2026-12-22 00:00 UTC
        let s = |i: u8| zasifruj(&v, "0123456789abcdef", format!("text {i}").as_bytes(), &nahoda(i)).unwrap();
        let p = |id: &str, c: u64, sprava: String| Prijata { id: id.into(), cas: c, sprava };
        let u = uloz_na_serveri(
            &k,
            &[p("a1", cas + 5, s(1)), p("a2", cas + 6, "smeti".into()), p("a3", cas + 7, s(3))],
        )
        .unwrap();
        assert_eq!(u, Ulozene { nove: 2, smeti: 1, ..Ulozene::default() });
        let rel = cesta_surovych(cas, "0123456789abcdef");
        assert_eq!(rel, "_externe/2026-12/0123456789abcdef/SIFRA_2026-12-22.txt");
        let t = fs::read_to_string(cesta_v(&k, &rel)).unwrap();
        assert_eq!(t.lines().count(), 2);
        assert!(t.starts_with("a1 1797897605 OH1 0123456789abcdef "));
        // duplicita
        let u = uloz_na_serveri(&k, &[p("a1", cas + 5, s(1))]).unwrap();
        assert_eq!(u.duplicitne, 1);
        // limit dňa
        let vela: Vec<Prijata> = (0..250).map(|i| p(&format!("b{i}"), cas + 100, s(7))).collect();
        let u = uloz_na_serveri(&k, &vela).unwrap();
        assert_eq!((u.nove, u.nad_limit), (SERVER_NAJVIAC_DEN - 2, 52));
        // ďalší deň má vlastný limit
        assert_eq!(uloz_na_serveri(&k, &[p("c1", cas + 86_400, s(8))]).unwrap().nove, 1);
        // posledné id (pre každú tému)
        assert_eq!(posledne_id(&k, TEMA), None);
        uloz_posledne_id(&k, TEMA, "c1").unwrap();
        let ina = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
        uloz_posledne_id(&k, ina, "d2").unwrap();
        uloz_posledne_id(&k, TEMA, "c2").unwrap();
        assert_eq!(posledne_id(&k, TEMA).as_deref(), Some("c2"));
        assert_eq!(posledne_id(&k, ina).as_deref(), Some("d2"));
        // témy servera
        assert_eq!(temy(None), vec![(RELE.to_string(), TEMA.to_string())]);
        let t =
            temy(Some(&format!("# x\ntema={ina}\ntema=zla\nrele=https://ntfy.example.org\ntema={ina}\n")));
        assert_eq!(t.len(), 3, "{t:?}");
        assert_eq!(t[1], (RELE.to_string(), ina.to_string()));
        assert_eq!(t[2], ("https://ntfy.example.org".to_string(), ina.to_string()));
        // synchronizácia: len surové súbory
        assert!(!nesynchronizovat(&rel));
        assert!(nesynchronizovat("_externe/_posledna.txt"));
        assert!(nesynchronizovat("_externe/2026-12/0123456789abcdef/HLASENIA_2026-12-22.txt"));
        assert!(nesynchronizovat("_externe/2026-12/0123456789abcdef/_spracovane.txt"));
        assert!(!nesynchronizovat("_prehlad.txt"));
        assert!(!nesynchronizovat("01 RPi 4 (aa)/x.txt"));
        let _ = fs::remove_dir_all(&k);
    }

    /// **H360:** PC – dešifruje nové riadky do `HLASENIA_…` (pripisuje), smeti a cudzí kľúč zahodí, pamätá si, kde
    /// skončil (druhý beh nič nové), nedokončený riadok počká; nič nemaže.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h360_desifrovanie_na_pc() {
        let k = docasny("pc");
        let (t, v) = par(6);
        let (_, cudzi) = par(7);
        let cas = 1_797_897_600;
        let p = |id: &str, sprava: String| Prijata { id: id.into(), cas: cas + 60, sprava };
        let h = hlavicka(Druh::Kriticke, "a1b2c3d4", "0123456789abcdef", "2026-12-22 00:01:00");
        let s1 = zasifruj(
            &v,
            "0123456789abcdef",
            format!("{h}cast=1/1\nudalost=pad_klica\n").as_bytes(),
            &nahoda(1),
        );
        let s2 = zasifruj(&cudzi, "0123456789abcdef", b"hlasenie=1\ndruh=suhrn\n", &nahoda(2));
        uloz_na_serveri(&k, &[p("a1", s1.unwrap()), p("a2", s2.unwrap())]).unwrap();
        let r = desifruj_priecinok(&k, &t).unwrap();
        assert_eq!(r, VysledokPc { nove: 1, kriticke: 1, smeti: 1 });
        let d = k.join("_externe/2026-12/0123456789abcdef");
        let citatelne = fs::read_to_string(d.join("HLASENIA_2026-12-22.txt")).unwrap();
        assert!(citatelne.contains("udalost=pad_klica") && citatelne.contains("id a1"), "{citatelne}");
        // druhý beh – nič nové
        assert_eq!(desifruj_priecinok(&k, &t).unwrap(), VysledokPc::default());
        // pribudne riadok + nedokončený riadok
        let s3 = zasifruj(&v, "0123456789abcdef", b"hlasenie=1\ndruh=suhrn\n", &nahoda(3)).unwrap();
        uloz_na_serveri(&k, &[p("a3", s3)]).unwrap();
        let mut f = fs::OpenOptions::new().append(true).open(d.join("SIFRA_2026-12-22.txt")).unwrap();
        f.write_all(b"a4 1797897700 OH1 0123").unwrap();
        drop(f);
        assert_eq!(desifruj_priecinok(&k, &t).unwrap(), VysledokPc { nove: 1, kriticke: 0, smeti: 0 });
        let citatelne2 = fs::read_to_string(d.join("HLASENIA_2026-12-22.txt")).unwrap();
        assert!(citatelne2.starts_with(&citatelne) && citatelne2.contains("id a3"));
        // surové ostali celé (nič sa nemaže)
        assert_eq!(fs::read_to_string(d.join("SIFRA_2026-12-22.txt")).unwrap().lines().count(), 4);
        assert_eq!(
            cesta_tajneho(Path::new("/x/RPI/ZBER_MERANI")).unwrap(),
            Path::new("/x/RPI/KLUCE/hlasenia-tajny.txt")
        );
        let _ = fs::remove_dir_all(&k);
    }
}
