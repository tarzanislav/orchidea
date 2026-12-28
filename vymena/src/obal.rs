//! Šifrovaný obal záznamu: `OV1` ‖ nonce (12 B) ‖ šifra ‖ značka (16 B), zapísaný ako base64url bez `=`.
//!
//! Obsah je JSON doplnený medzerami na násobok 4 KiB, zašifrovaný AES-256-GCM. Overované údaje sú `OV1` ‖
//! `domacnost` ‖ meno záznamu ‖ poradie (8 B, najvyšší bajt prvý). Kľúče sa odvodia cez HKDF-SHA-256 so soľou
//! `vymena v1`.

use orchidea_kryptografia::aes::AesGcm;
use orchidea_kryptografia::sha2::Sha256;
use orchidea_kryptografia::{Odtlacok, hkdf};
use orchidea_media::json::{self, Json};
use orchidea_pomocky::base64;

use crate::kod::Tajomstvo;

const ZNAK: &[u8; 3] = b"OV1";
const SOL: &[u8] = b"vymena v1";
const HLAVA: usize = ZNAK.len() + 12;
const ZNACKA: usize = 16;
/// Na tento násobok sa obsah dopĺňa, aby veľkosť neprezradila, čo v ňom je.
pub const BLOK: usize = 4096;
/// Najväčší obsah pred doplnením (92 KiB); jeho obal sa ešte zmestí do [`NAJVIAC_ZNAKOV`].
pub const NAJVIAC_OBSAH: usize = 92 * 1024;
/// Najdlhší obal ako text (strop služby).
pub const NAJVIAC_ZNAKOV: usize = 128 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chyba {
    /// obsah alebo obal je nad stropom
    Velky,
    /// obal nemá dohodnutý tvar
    Tvar,
    /// zmenený obal, iné meno, iné poradie alebo iná domácnosť
    Znacka,
    /// po rozšifrovaní to nie je objekt JSON s poľom `format` doplnený medzerami
    Obsah,
    /// pod tým istým menom je zrazu iný formát, program alebo zariadenie
    InyOdosielatel,
    /// to isté poradie, ale iný obal
    InyObal,
    /// systém nedal náhodné bajty
    Nahoda,
}

/// Meno záznamu: 16 náhodných bajtov, v adrese 22 znakov base64url.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Meno([u8; 16]);

impl Meno {
    pub fn nove(nahodne: [u8; 16]) -> Meno {
        Meno(nahodne)
    }

    pub fn z_textu(t: &str) -> Option<Meno> {
        Some(Meno(z_url(t)?.try_into().ok()?))
    }

    pub fn text(&self) -> String {
        base64::zakoduj_url(&self.0)
    }
}

/// Poradie zápisu záznamu: 1 až 2^53 − 1 (aby ho presne niesol aj JavaScript).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Poradie(u64);

impl Poradie {
    pub const NAJVIAC: u64 = (1 << 53) - 1;

    pub fn nove(n: u64) -> Option<Poradie> {
        (1..=Self::NAJVIAC).contains(&n).then_some(Poradie(n))
    }

    /// Z hlavičky: len číslice, bez znamienka, medzier a núl na začiatku.
    pub fn z_textu(t: &str) -> Option<Poradie> {
        let cislice = !t.starts_with('0') && t.bytes().all(|b| b.is_ascii_digit());
        cislice.then(|| t.parse().ok()).flatten().and_then(Self::nove)
    }

    pub fn cislo(self) -> u64 {
        self.0
    }
}

/// Kľúče domácnosti. Šifra a označenie domácnosti ostávajú v programe, služba dostane len prístup.
pub struct Kluce {
    sifra: AesGcm,
    domacnost: [u8; 16],
    pristup: [u8; 32],
}

impl std::fmt::Debug for Kluce {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Kluce(…)")
    }
}

/// Posledný prijatý stav záznamu – podľa neho sa posúdi ďalší.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Posledny {
    pub poradie: Poradie,
    /// SHA-256 textu obalu
    pub odtlacok: Vec<u8>,
    pub format: String,
    pub program: Option<String>,
    pub zariadenie: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prijem {
    /// nový obsah (JSON bez výplne) a stav na zapamätanie
    Novy(String, Posledny),
    /// ten istý obal ako naposledy
    Rovnaky,
    /// server vrátil starší záznam, než už máme – ostáva náš novší
    Starsi,
}

impl Kluce {
    pub fn z_tajomstva(t: &Tajomstvo) -> Kluce {
        let prk = hkdf::extrahuj::<Sha256>(SOL, t.bajty());
        Kluce {
            sifra: AesGcm::novy(&odvod::<32>(&prk, b"sifra")).expect("kľúč AES-256 má 32 bajtov"),
            domacnost: odvod(&prk, b"domacnost"),
            pristup: odvod(&prk, b"pristup"),
        }
    }

    /// Prístup k službe do hlavičky `Authorization: Bearer …` (43 znakov).
    pub fn pristup(&self) -> String {
        base64::zakoduj_url(&self.pristup)
    }

    pub fn domacnost(&self) -> &[u8; 16] {
        &self.domacnost
    }

    /// Overované údaje, vždy 43 bajtov.
    pub fn overovane(&self, meno: &Meno, poradie: Poradie) -> [u8; 43] {
        let mut a = [0u8; 43];
        a[..3].copy_from_slice(ZNAK);
        a[3..19].copy_from_slice(&self.domacnost);
        a[19..35].copy_from_slice(&meno.0);
        a[35..].copy_from_slice(&poradie.0.to_be_bytes());
        a
    }

    /// Zašifruje záznam. `nonce` musí byť pri každom šifrovaní nový, zo systémového zdroja náhody; hotový obal sa pri
    /// opakovanom odoslaní nešifruje znova.
    pub fn zasifruj(
        &self,
        meno: &Meno,
        poradie: Poradie,
        nonce: [u8; 12],
        obsah: &str,
    ) -> Result<String, Chyba> {
        if obsah.len() > NAJVIAC_OBSAH {
            return Err(Chyba::Velky);
        }
        let mut o = Vec::with_capacity(HLAVA + obsah.len() + BLOK + ZNACKA);
        o.extend_from_slice(ZNAK);
        o.extend_from_slice(&nonce);
        o.extend_from_slice(obsah.as_bytes());
        o.resize(HLAVA + obsah.len().max(1).next_multiple_of(BLOK), b' ');
        let znacka = self.sifra.zasifruj(&nonce, &self.overovane(meno, poradie), &mut o[HLAVA..]);
        o.extend_from_slice(&znacka);
        Ok(base64::zakoduj_url(&o))
    }

    /// Overí a rozšifruje obal; vráti JSON bez výplne.
    pub fn otvor(&self, meno: &Meno, poradie: Poradie, obal: &str) -> Result<String, Chyba> {
        if obal.len() > NAJVIAC_ZNAKOV {
            return Err(Chyba::Velky);
        }
        let mut o = z_url(obal).ok_or(Chyba::Tvar)?;
        let sifra = o.len().checked_sub(HLAVA + ZNACKA).ok_or(Chyba::Tvar)?;
        if !o.starts_with(ZNAK) || sifra == 0 || !sifra.is_multiple_of(BLOK) {
            return Err(Chyba::Tvar);
        }
        let znacka = o.split_off(HLAVA + sifra);
        let mut obsah = o.split_off(HLAVA);
        let nonce: [u8; 12] = o[ZNAK.len()..].try_into().map_err(|_| Chyba::Tvar)?;
        let overovane = self.overovane(meno, poradie);
        self.sifra.desifruj(&nonce, &overovane, &mut obsah, &znacka).map_err(|_| Chyba::Znacka)?;
        obsah.truncate(obsah.iter().rposition(|b| *b != b' ').map_or(0, |i| i + 1));
        String::from_utf8(obsah).map_err(|_| Chyba::Obsah)
    }

    /// Prijme záznam zo servera: starší a už videný preskočí, pri novom overí aj to, že ho píše ten istý program.
    pub fn prijmi(
        &self,
        posledny: Option<&Posledny>,
        meno: &Meno,
        poradie: Poradie,
        obal: &str,
    ) -> Result<Prijem, Chyba> {
        let odtlacok = Sha256::z(obal.as_bytes());
        if let Some(p) = posledny {
            if poradie < p.poradie {
                return Ok(Prijem::Starsi);
            }
            if poradie == p.poradie {
                return if odtlacok == p.odtlacok { Ok(Prijem::Rovnaky) } else { Err(Chyba::InyObal) };
            }
        }
        let obsah = self.otvor(meno, poradie, obal)?;
        let j = json::rozober(obsah.as_bytes()).map_err(|_| Chyba::Obsah)?;
        let pole = |k: &str| j.kluc(k).and_then(Json::neprazdny_text);
        let format = pole("format").ok_or(Chyba::Obsah)?;
        let novy =
            Posledny { poradie, odtlacok, format, program: pole("program"), zariadenie: pole("zariadenie") };
        if posledny.is_some_and(|p| {
            // pole, ktoré predtým chýbalo, smie pribudnúť; známe sa nesmie zmeniť ani stratiť
            p.format != novy.format
                || p.program.is_some() && p.program != novy.program
                || p.zariadenie.is_some() && p.zariadenie != novy.zariadenie
        }) {
            return Err(Chyba::InyOdosielatel);
        }
        Ok(Prijem::Novy(obsah, novy))
    }
}

fn odvod<const N: usize>(prk: &[u8], info: &[u8]) -> [u8; N] {
    hkdf::rozsir::<Sha256>(prk, info, N).try_into().expect("HKDF vráti žiadanú dĺžku")
}

/// Prísne base64url: bez `=`, medzier a iných znakov; nevyužité bity na konci musia byť nulové, aby mal každý obal
/// aj každé meno práve jeden zápis.
fn z_url(t: &str) -> Option<Vec<u8>> {
    let hodnota = |b: u8| base64::ABECEDA_URL.iter().position(|a| *a == b).map(|h| h as u32);
    let mut v = Vec::with_capacity(t.len() / 4 * 3 + 2);
    for s in t.as_bytes().chunks(4) {
        let mut n = 0u32;
        for b in s {
            n = n << 6 | hodnota(*b)?;
        }
        match s.len() {
            4 => v.extend_from_slice(&n.to_be_bytes()[1..]),
            3 if n & 3 == 0 => v.extend_from_slice(&((n >> 2) as u16).to_be_bytes()),
            2 if n & 15 == 0 => v.push((n >> 4) as u8),
            _ => return None,
        }
    }
    Some(v)
}
