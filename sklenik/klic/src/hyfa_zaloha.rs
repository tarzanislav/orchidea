//! **H317 – zálohovanie nastavení Hýfou** (`HYFA zaloha …`).
//!
//! Raz za deň v chladnom čase (a 30 min po štarte, ak ešte nie je) – len pri `hyfa=ano`:
//! - **čo:** nastavenia aplikácií `ORCHIDEA/NASTAVENIA/**` (2. oddiel – S3, Domov, IPTV, doplnky, sledovanie; súbory
//!   do 1 MiB) a základné súbory 1. oddielu `SKLENIK.TXT`, `API-TOKENY.TXT`, `HYBRID.TXT`. Album, plagáty, merania
//!   ani hybridný obraz nie (veľké a obnoviteľné – tie zachová Zapisovač, `zaloha_karty.rs`);
//! - **kam:** (1) **druhé miesto na karte** – `ORCHIDEA/ZALOHA/NASTAVENIA-A.BIN` a `-B.BIN` na striedačku (nová
//!   záloha prepíše staršiu, predošlá ostane – vratné), atomický zápis; (2) **zberač** v domácej sieti –
//!   `HYFA_ZALOHA.BIN` v priečinku krabičky (len pripisuje, nič sa nemaže);
//! - **šifrovanie:** ChaCha20-Poly1305 (RFC 8439, vlastná implementácia v KORENE) kľúčom odvodeným z **kľúča
//!   domácnosti** (ten istý, ktorým krabička hovorí so zberačom) – rámec ako správy zberača (`zber::zabal`). Bez kľúča
//!   domácnosti sa záloha na zberač neposiela a na karte je nešifrovaná (tokeny sú aj tak na tej istej karte);
//! - **obnova** ([`obnov_chybajuce`]): po oprave súborového systému (H317 úloha 6) sa vrátia len **chýbajúce**
//!   súbory nastavení (existujúce sa nikdy neprepíšu); 1. oddiel obnovuje Zapisovač.

use crate::s3::{MiestoS3, OddielKarty};
use std::fs;
use std::path::Path;

/// Priečinok záloh na dátovom oddiele.
pub const PRIECINOK_ZALOH: &str = "ORCHIDEA/ZALOHA";
/// Súbor záloh u zberača (pripisuje sa).
pub const SUBOR_ZBERACA: &str = "HYFA_ZALOHA.BIN";
/// Súbory 1. oddielu v zálohe (cesta v zálohe `PRVY/<meno>`).
pub const SUBORY_PRVEHO: [&str; 3] = ["SKLENIK.TXT", "API-TOKENY.TXT", "HYBRID.TXT"];
/// Najväčší zálohovaný súbor.
const NAJVIAC_SUBOR_B: u64 = 1 << 20;
/// Najväčšia záloha spolu.
const NAJVIAC_SPOLU_B: usize = 16 << 20;
const ZNACKA_BALIKA: &[u8; 8] = b"OZAL1\0\0\0";
const ZNACKA_NESIFROVANA: &[u8; 8] = b"OZAL1-P\0";

/// Kľúč záloh odvodený z kľúča domácnosti (ako kľúč odpovede zberača – iný účel, iný kľúč).
pub fn kluc_zalohy(domacnost: &[u8; 32]) -> [u8; 32] {
    let b = sklenik_korene::chacha20_blok(domacnost, 0, b"OZB1-zaloha\0");
    let mut k = [0u8; 32];
    k.copy_from_slice(&b[..32]);
    k
}

/// Balík: značka, počet, potom (dĺžka cesty u16, cesta, dĺžka dát u32, dáta).
pub fn balik(subory: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut v = ZNACKA_BALIKA.to_vec();
    v.extend_from_slice(&(subory.len() as u32).to_le_bytes());
    for (c, d) in subory {
        v.extend_from_slice(&(c.len() as u16).to_le_bytes());
        v.extend_from_slice(c.as_bytes());
        v.extend_from_slice(&(d.len() as u32).to_le_bytes());
        v.extend_from_slice(d);
    }
    v
}

/// Rozbalí balík (overí tvar a bezpečné cesty).
pub fn rozbal_balik(b: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let zle = || "poškodený balík zálohy".to_string();
    if b.get(..8) != Some(ZNACKA_BALIKA) {
        return Err(zle());
    }
    let mut i = 8;
    let cislo = |n: usize, i: &mut usize| -> Result<u64, String> {
        let s = b.get(*i..*i + n).ok_or_else(zle)?;
        *i += n;
        Ok(s.iter().rev().fold(0u64, |a, &x| (a << 8) | u64::from(x)))
    };
    let pocet = cislo(4, &mut i)?;
    let mut v = Vec::new();
    for _ in 0..pocet {
        let n = cislo(2, &mut i)? as usize;
        let c = String::from_utf8(b.get(i..i + n).ok_or_else(zle)?.to_vec()).map_err(|_| zle())?;
        i += n;
        let n = cislo(4, &mut i)? as usize;
        let d = b.get(i..i + n).ok_or_else(zle)?.to_vec();
        i += n;
        if c.is_empty() || c.starts_with('/') || c.split('/').any(|k| k.is_empty() || k == "." || k == "..") {
            return Err(format!("nebezpečná cesta v zálohe: {c}"));
        }
        v.push((c, d));
    }
    Ok(v)
}

/// Zašifruje balík (rámec `zber::zabal`) alebo ho označí ako nešifrovaný.
pub fn zabal(balik: &[u8], domacnost: Option<&[u8; 32]>, nonce: &[u8; 12]) -> Vec<u8> {
    match domacnost {
        Some(k) => sklenik_korene::zber::zabal(&kluc_zalohy(k), nonce, balik),
        None => [ZNACKA_NESIFROVANA.as_slice(), balik].concat(),
    }
}

/// Opak [`zabal`]: dešifruje a overí (Poly1305) alebo vezme nešifrovaný.
pub fn rozbal(ramec: &[u8], domacnost: Option<&[u8; 32]>) -> Result<Vec<(String, Vec<u8>)>, String> {
    if let Some(b) = ramec.strip_prefix(ZNACKA_NESIFROVANA.as_slice()) {
        return rozbal_balik(b);
    }
    let k = domacnost.ok_or("záloha je šifrovaná – chýba kľúč domácnosti")?;
    let (_, b) = sklenik_korene::zber::rozbal(&kluc_zalohy(k), ramec)?;
    rozbal_balik(&b)
}

/// Súbory priečinka rekurzívne (cesta relatívna k `koren`, s predponou `predpona`).
fn zber_suborov(koren: &Path, p: &Path, predpona: &str, v: &mut Vec<(String, Vec<u8>)>, spolu: &mut usize) {
    let Ok(d) = fs::read_dir(p) else { return };
    let mut polozky: Vec<_> = d.flatten().collect();
    polozky.sort_by_key(|e| e.file_name());
    for e in polozky {
        let cesta = e.path();
        let Ok(m) = e.metadata() else { continue };
        if m.is_dir() {
            zber_suborov(koren, &cesta, predpona, v, spolu);
        } else if m.is_file() && m.len() <= NAJVIAC_SUBOR_B && *spolu + (m.len() as usize) <= NAJVIAC_SPOLU_B
        {
            let meno = e.file_name().to_string_lossy().to_string();
            // dočasné súbory atomického zápisu nie
            if meno.starts_with('.') {
                continue;
            }
            if let (Ok(d), Ok(r)) = (fs::read(&cesta), cesta.strip_prefix(koren)) {
                *spolu += d.len();
                v.push((format!("{predpona}/{}", r.to_string_lossy()), d));
            }
        }
    }
}

/// Výsledok zálohy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zaloha {
    pub suborov: usize,
    pub bajtov: usize,
    pub slot: char,
    pub sifrovana: bool,
}

/// Slot novej zálohy: ten, ktorý je starší (alebo chýba).
fn slot(priecinok: &Path) -> char {
    let cas =
        |s: char| fs::metadata(priecinok.join(format!("NASTAVENIA-{s}.BIN"))).and_then(|m| m.modified()).ok();
    match (cas('A'), cas('B')) {
        (None, _) => 'A',
        (Some(_), None) => 'B',
        (Some(a), Some(b)) => {
            if a <= b {
                'A'
            } else {
                'B'
            }
        }
    }
}

/// Záloha nastavení: na kartu (druhé miesto) a zberaču. Vráti riadok `HYFA zaloha …`.
pub fn zalohuj(disk: &str) -> String {
    match zalohuj_s(disk) {
        Ok((z, zberac)) => format!(
            "HYFA zaloha udalost=hotova suborov={} bajtov={} slot={} sifrovana={} zberac={} (H317)",
            z.suborov,
            z.bajtov,
            z.slot,
            if z.sifrovana { "ano" } else { "nie" },
            if zberac { "ano" } else { "nie_bez_kluca" }
        ),
        Err(e) => format!("HYFA zaloha udalost=zlyhala chyba={} (H317)", e.replace(' ', "_")),
    }
}

fn zalohuj_s(disk: &str) -> Result<(Zaloha, bool), String> {
    let karta = OddielKarty::spustacieho_disku(disk).map_err(|e| e.to_string())?;
    let mut subory = Vec::new();
    let mut spolu = 0usize;
    {
        let k = karta.otvor_koren().map_err(|e| format!("1. oddiel: {e}"))?;
        for m in SUBORY_PRVEHO {
            if let Ok(d) = fs::read(k.priecinok().join(m)) {
                spolu += d.len();
                subory.push((format!("PRVY/{m}"), d));
            }
        }
    }
    if !karta.ma_datovy() {
        return Err("karta nemá dátový oddiel".into());
    }
    let o = karta.otvor_na_datovom(PRIECINOK_ZALOH).map_err(|e| format!("2. oddiel: {e}"))?;
    let koren = o.priecinok().parent().and_then(Path::parent).ok_or("cesta")?.to_path_buf();
    let nastavenia = koren.join(crate::nastavenia_oddiel::PRIECINOK_NASTAVENI);
    zber_suborov(
        &nastavenia,
        &nastavenia,
        crate::nastavenia_oddiel::PRIECINOK_NASTAVENI,
        &mut subory,
        &mut spolu,
    );
    let b = balik(&subory);
    let kluc = crate::zber::kluc_domacnosti();
    let mut nonce = [0u8; 12];
    {
        use std::io::Read;
        fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut nonce))
            .map_err(|e| format!("náhoda: {e}"))?;
    }
    let ramec = zabal(&b, kluc.as_ref(), &nonce);
    let s = slot(o.priecinok());
    crate::nastavenia_oddiel::zapis_atomicky(o.priecinok(), &format!("NASTAVENIA-{s}.BIN"), &ramec)
        .map_err(|e| format!("zápis zálohy: {e}"))?;
    drop(o);
    if kluc.is_some() {
        crate::zber::zaznam(SUBOR_ZBERACA, &ramec, false);
    }
    Ok((
        Zaloha { suborov: subory.len(), bajtov: b.len(), slot: s, sifrovana: kluc.is_some() },
        kluc.is_some(),
    ))
}

/// Obnova po oprave súborového systému: z novšej čitateľnej zálohy na karte vráti len **chýbajúce** súbory
/// `ORCHIDEA/NASTAVENIA/**` (existujúce sa neprepíšu). Vráti počet obnovených súborov.
pub fn obnov_chybajuce(disk: &str) -> Result<usize, String> {
    let karta = OddielKarty::spustacieho_disku(disk).map_err(|e| e.to_string())?;
    let o = karta.otvor_na_datovom(PRIECINOK_ZALOH).map_err(|e| format!("2. oddiel: {e}"))?;
    let koren = o.priecinok().parent().and_then(Path::parent).ok_or("cesta")?.to_path_buf();
    let kluc = crate::zber::kluc_domacnosti();
    let mut zalohy: Vec<_> = ['A', 'B']
        .iter()
        .filter_map(|s| {
            let p = o.priecinok().join(format!("NASTAVENIA-{s}.BIN"));
            Some((fs::metadata(&p).and_then(|m| m.modified()).ok()?, p))
        })
        .collect();
    zalohy.sort_by_key(|z| std::cmp::Reverse(z.0));
    let subory = zalohy
        .iter()
        .find_map(|(_, p)| fs::read(p).ok().and_then(|r| rozbal(&r, kluc.as_ref()).ok()))
        .ok_or("žiadna čitateľná záloha na karte")?;
    let mut obnovenych = 0;
    for (c, d) in subory {
        if !c.starts_with(crate::nastavenia_oddiel::PRIECINOK_NASTAVENI) {
            continue;
        }
        let ciel = koren.join(&c);
        if ciel.exists() {
            continue;
        }
        let (Some(priecinok), Some(meno)) = (ciel.parent(), ciel.file_name()) else { continue };
        fs::create_dir_all(priecinok).map_err(|e| e.to_string())?;
        crate::nastavenia_oddiel::zapis_atomicky(priecinok, &meno.to_string_lossy(), &d)
            .map_err(|e| e.to_string())?;
        obnovenych += 1;
    }
    Ok(obnovenych)
}

/// Kedy zálohovať: raz za 24 h (prvá 30 min po štarte), len v chladnom čase.
#[derive(Debug, Clone, Default)]
pub struct PlanZalohy {
    od_startu_s: f64,
    od_poslednej_s: Option<f64>,
}

impl PlanZalohy {
    pub const PRVA_PO_S: f64 = 30.0 * 60.0;
    pub const KAZDYCH_S: f64 = 24.0 * 3600.0;

    /// Krok; `chladne` = chladný čas (bez filmu, bez núdze, mimo okna domácnosti). `true` = zálohovať teraz.
    pub fn krok(&mut self, dt_s: f64, chladne: bool) -> bool {
        let dt = dt_s.clamp(0.0, 60.0);
        self.od_startu_s += dt;
        if let Some(p) = self.od_poslednej_s.as_mut() {
            *p += dt;
        }
        let treba = match self.od_poslednej_s {
            None => self.od_startu_s >= Self::PRVA_PO_S,
            Some(p) => p >= Self::KAZDYCH_S,
        };
        if treba && chladne {
            self.od_poslednej_s = Some(0.0);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn balik_sifrovanie_a_obnova_tvaru() {
        let s = vec![
            ("PRVY/SKLENIK.TXT".to_string(), b"meno=02\n".to_vec()),
            ("ORCHIDEA/NASTAVENIA/S3/tokeny-1".to_string(), vec![1, 2, 3]),
        ];
        let b = balik(&s);
        assert_eq!(rozbal_balik(&b).unwrap(), s);
        let k = [7u8; 32];
        let r = zabal(&b, Some(&k), &[1; 12]);
        assert!(!r.windows(7).any(|w| w == b"meno=02"), "šifrované");
        assert_eq!(rozbal(&r, Some(&k)).unwrap(), s);
        assert!(rozbal(&r, Some(&[8u8; 32])).is_err(), "iný kľúč neprejde");
        assert!(rozbal(&r, None).is_err());
        let mut zle = r.clone();
        let n = zle.len();
        zle[n - 20] ^= 1;
        assert!(rozbal(&zle, Some(&k)).is_err(), "Poly1305 odhalí zmenu");
        let p = zabal(&b, None, &[0; 12]);
        assert_eq!(rozbal(&p, None).unwrap(), s);
        // nebezpečné cesty sa neprijmú
        let z = balik(&[("../SKLENIK.TXT".to_string(), vec![])]);
        assert!(rozbal_balik(&z).is_err());
        assert!(rozbal_balik(b"OZAL1\0\0\0\x05").is_err());
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn zber_suborov_a_slot() {
        let d = std::env::temp_dir().join(format!("h317-zaloha-{}", std::process::id()));
        let n = d.join("ORCHIDEA/NASTAVENIA");
        fs::create_dir_all(n.join("S3")).unwrap();
        fs::write(n.join("S3/a.txt"), b"a").unwrap();
        fs::write(n.join("S3/.a.txt.1.novy"), b"x").unwrap();
        fs::write(n.join("b.txt"), b"bb").unwrap();
        let mut v = Vec::new();
        let mut spolu = 0;
        zber_suborov(&n, &n, "ORCHIDEA/NASTAVENIA", &mut v, &mut spolu);
        let mena: Vec<&str> = v.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(mena, vec!["ORCHIDEA/NASTAVENIA/S3/a.txt", "ORCHIDEA/NASTAVENIA/b.txt"]);
        assert_eq!(spolu, 3);
        let z = d.join("ZALOHA");
        fs::create_dir_all(&z).unwrap();
        assert_eq!(slot(&z), 'A');
        fs::write(z.join("NASTAVENIA-A.BIN"), b"1").unwrap();
        assert_eq!(slot(&z), 'B');
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn plan_raz_za_den_v_chladnom_case() {
        let mut p = PlanZalohy::default();
        let mut kedy = Vec::new();
        for i in 0..(3 * 24 * 60) {
            // minúta; chladno len mimo 17–23 h
            let hod = (i / 60) % 24;
            if p.krok(60.0, !(17..23).contains(&hod)) {
                kedy.push(i);
            }
        }
        assert_eq!(kedy.len(), 3, "{kedy:?}");
        assert_eq!(kedy[0], 29);
    }
}
