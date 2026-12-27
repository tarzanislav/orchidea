//! **H460 2. fáza – uložená knižnica titulov S3 cez zberač v domácej sieti** (vlastník 26. 12. 2026: „zoznam titulov
//! stiahne len jedna krabička, ostatné si ho skopírujú“; autor servera S3: minimum požiadaviek).
//!
//! ```text
//! krabička A (stiahla zo servera S3)          zberač (server; PC zrkadlo len odpovedá)        krabička B
//!   ziadost=kniznica-s3, nahraj=… po častiach ─▶ MERANIA\_kniznica-s3\<kľúč>.txt  ◀── ziadost=kniznica-s3, od=…
//!                                                (len prepis vlastného súboru)        ──▶ časti, kým dalej < celkom
//! ```
//!
//! - **Kľúč** = odtlačok servera a účtu (krabička – bez adresy, bez tokenu), proces 1 ho pred odoslaním osolí
//!   kľúčom domácnosti ([`osolene`]) – len rovnaký server a rovnaký účet tej istej domácnosti zdieľa.
//! - **Obsah** = zápis uloženej knižnice krabičky (hlavička a súhrny bez podpisov adries, popis deja skrátený);
//!   zberač ho len uloží a vráti, nerozoberá ho.
//! - **Časti** po [`CAST`] (správa zberača má strop 8 MiB): sťahovanie `od=` → odpoveď `dalej=`/`celkom=`;
//!   nahrávanie `nahraj=<čas>` `celkom=` `od=` – zberač skladá dočasný súbor a po poslednej časti ho premenuje na
//!   `<kľúč>.txt` (len keď je novší ako uložený).
//! - **Čerstvosť** rozhodne krabička (čas knižnice v odpovedi); zberač na server S3 nikdy nechodí.
//! - Mimo domácej siete zberač nie je – krabička funguje sama so svojou pamäťou.

/// Žiadosť krabičky.
pub const ZIADOST: &str = "kniznica-s3";
/// Priečinok v koreni meraní zberača (`MERANIA\_kniznica-s3\`).
pub const PRIECINOK: &str = "_kniznica-s3";
/// Prípona uloženej knižnice a dočasného súboru nahrávania.
pub const PRIPONA: &str = ".txt";
pub const PRIPONA_CASTI: &str = ".nahrava";
/// Jedna časť (bajtov obsahu v správe).
pub const CAST: usize = 1 << 20;
/// Najväčšia knižnica.
pub const NAJVIAC: usize = 24 << 20;
/// Knižnica zo zberača je čerstvá, keď nie je staršia ako toto (sekundy).
pub const CERSTVA_S: u64 = 24 * 3600;

const ZNACKA: &str = "OKS1";

/// Platný kľúč: 16 šestnástkových znakov.
pub fn platny_kluc(k: &str) -> bool {
    k.len() == 16 && k.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Kľúč krabičky: odtlačok (FNV-1a, 64 bitov) kľúča servera a odtlačku účtu.
pub fn kluc(server: &str, ucet: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in server.bytes().chain(*b"|").chain(ucet.bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Kľúč osolený kľúčom domácnosti (proces 1 pred odoslaním – zberač nepozná server ani účet).
pub fn osolene(kluc_domacnosti: &[u8; 32], kluc: &str) -> String {
    let mut d = Vec::with_capacity(32 + 11 + kluc.len());
    d.extend_from_slice(kluc_domacnosti);
    d.extend_from_slice(ZIADOST.as_bytes());
    d.extend_from_slice(kluc.as_bytes());
    crate::aktualizacia::odtlacok(&d)[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Žiadosť krabičky: kľúč, posun a pri nahrávaní čas knižnice a celková dĺžka; `data` = časť pri nahrávaní.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Ziadost {
    pub kluc: String,
    pub od: u64,
    /// nahrávanie: (čas knižnice v s UNIX, celková dĺžka)
    pub nahraj: Option<(u64, u64)>,
    pub data: Vec<u8>,
}

impl std::fmt::Debug for Ziadost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ziadost(od {}, nahraj {:?}, {} B)", self.od, self.nahraj, self.data.len())
    }
}

/// Žiadosť do bajtov: riadok hlavičky a za ním časť.
pub fn ziadost_do_bajtov(z: &Ziadost) -> Vec<u8> {
    let mut h = format!("{ZNACKA} kluc={} od={}", z.kluc, z.od);
    if let Some((cas, celkom)) = z.nahraj {
        h += &format!(" nahraj={cas} celkom={celkom}");
    }
    let mut v = h.into_bytes();
    v.push(b'\n');
    v.extend_from_slice(&z.data);
    v
}

/// Polia hlavičky (`kľúč=hodnota`) a zvyšok za ňou.
type Hlavicka<'a> = (Vec<(&'a str, &'a str)>, &'a [u8]);

fn hlavicka(d: &[u8]) -> Result<Hlavicka<'_>, &'static str> {
    let i = d.iter().position(|&b| b == b'\n').ok_or("bez hlavičky")?;
    let h = std::str::from_utf8(&d[..i]).map_err(|_| "hlavička nie je UTF-8")?;
    let mut casti = h.split(' ');
    if casti.next() != Some(ZNACKA) {
        return Err("bez značky");
    }
    Ok((casti.filter_map(|p| p.split_once('=')).collect(), &d[i + 1..]))
}

/// Žiadosť z bajtov (overí kľúč, posun a veľkosti).
pub fn ziadost_z_bajtov(d: &[u8]) -> Result<Ziadost, &'static str> {
    let (pole, data) = hlavicka(d)?;
    let daj = |k: &str| pole.iter().find(|(x, _)| *x == k).map(|(_, v)| *v);
    let cislo = |k: &str| daj(k).and_then(|v| v.parse::<u64>().ok());
    let kluc = daj("kluc").filter(|k| platny_kluc(k)).ok_or("zlý kľúč")?.to_string();
    let od = cislo("od").ok_or("bez posunu")?;
    let nahraj = match (cislo("nahraj"), cislo("celkom")) {
        (Some(c), Some(n)) if n as usize <= NAJVIAC && od + data.len() as u64 <= n => Some((c, n)),
        (None, None) => None,
        _ => return Err("zlé nahrávanie"),
    };
    if data.len() > CAST || (nahraj.is_none() && !data.is_empty()) {
        return Err("priveľká časť");
    }
    Ok(Ziadost { kluc, od, nahraj, data: data.to_vec() })
}

/// Odpoveď zberača na sťahovanie.
#[derive(Clone, PartialEq, Eq)]
pub enum Odpoved {
    /// zberač knižnicu tohto kľúča nemá
    Nic,
    /// časť: čas knižnice, celková dĺžka, posun ďalšej časti a bajty
    Cast { cas: u64, celkom: u64, dalej: u64, data: Vec<u8> },
    /// nahrávanie prijaté (časť alebo celé)
    Prijate,
}

impl std::fmt::Debug for Odpoved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Odpoved::Nic => write!(f, "Nic"),
            Odpoved::Prijate => write!(f, "Prijate"),
            Odpoved::Cast { cas, celkom, dalej, data } => {
                write!(f, "Cast(cas {cas}, celkom {celkom}, dalej {dalej}, {} B)", data.len())
            }
        }
    }
}

pub fn odpoved_do_bajtov(o: &Odpoved) -> Vec<u8> {
    match o {
        Odpoved::Nic => format!("{ZNACKA} nic\n").into_bytes(),
        Odpoved::Prijate => format!("{ZNACKA} prijate\n").into_bytes(),
        Odpoved::Cast { cas, celkom, dalej, data } => {
            let mut v = format!("{ZNACKA} cas={cas} celkom={celkom} dalej={dalej}\n").into_bytes();
            v.extend_from_slice(data);
            v
        }
    }
}

pub fn odpoved_z_bajtov(d: &[u8]) -> Result<Odpoved, &'static str> {
    let (pole, data) = hlavicka(d)?;
    if d.starts_with(format!("{ZNACKA} nic\n").as_bytes()) {
        return Ok(Odpoved::Nic);
    }
    if d.starts_with(format!("{ZNACKA} prijate\n").as_bytes()) {
        return Ok(Odpoved::Prijate);
    }
    let cislo = |k: &str| {
        pole.iter().find(|(x, _)| *x == k).and_then(|(_, v)| v.parse::<u64>().ok()).ok_or("zlá odpoveď")
    };
    let (cas, celkom, dalej) = (cislo("cas")?, cislo("celkom")?, cislo("dalej")?);
    if celkom as usize > NAJVIAC || dalej > celkom || data.len() > CAST {
        return Err("zlá časť");
    }
    Ok(Odpoved::Cast { cas, celkom, dalej, data: data.to_vec() })
}

/// Uložený súbor zberača: riadok s časom knižnice a obsah.
pub fn subor_do_bajtov(cas: u64, obsah: &[u8]) -> Vec<u8> {
    let mut v = format!("{ZNACKA} cas={cas}\n").into_bytes();
    v.extend_from_slice(obsah);
    v
}

/// Uložený súbor → (čas, obsah).
pub fn subor_z_bajtov(d: &[u8]) -> Option<(u64, &[u8])> {
    let (pole, obsah) = hlavicka(d).ok()?;
    let cas = pole.iter().find(|(k, _)| *k == "cas")?.1.parse().ok()?;
    Some((cas, obsah))
}

/// **Zberač – sťahovanie:** odpoveď na žiadosť `z` zo súboru (`None` = súbor nie je).
pub fn odpoved_zo_suboru(subor: Option<&[u8]>, z: &Ziadost) -> Odpoved {
    let Some((cas, obsah)) = subor.and_then(subor_z_bajtov) else { return Odpoved::Nic };
    let od = (z.od as usize).min(obsah.len());
    let po = (od + CAST).min(obsah.len());
    Odpoved::Cast { cas, celkom: obsah.len() as u64, dalej: po as u64, data: obsah[od..po].to_vec() }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn ziadost_odpoved_subor_a_casti() {
        let k = kluc("0123456789abcdef", "ucet");
        assert!(platny_kluc(&k));
        assert_ne!(k, kluc("0123456789abcdef", "iny ucet"));
        let s = osolene(&[7; 32], &k);
        assert!(platny_kluc(&s) && s != k);
        let z = Ziadost { kluc: k.clone(), od: 5, nahraj: Some((99, 10)), data: b"abcde".to_vec() };
        assert_eq!(ziadost_z_bajtov(&ziadost_do_bajtov(&z)), Ok(z));
        let z = Ziadost { kluc: k.clone(), od: 0, ..Default::default() };
        assert_eq!(ziadost_z_bajtov(&ziadost_do_bajtov(&z)).as_ref(), Ok(&z));
        for zle in [&b"XXX\n"[..], b"OKS1 kluc=zle od=0\n", b"OKS1 kluc=0123456789abcdef\n"] {
            assert!(ziadost_z_bajtov(zle).is_err());
        }
        let zle = Ziadost { kluc: k.clone(), od: 8, nahraj: Some((1, 10)), data: b"abc".to_vec() };
        assert!(ziadost_z_bajtov(&ziadost_do_bajtov(&zle)).is_err(), "časť za koncom");
        // sťahovanie po častiach
        let obsah = vec![b'x'; CAST + 10];
        let subor = subor_do_bajtov(1234, &obsah);
        let o = odpoved_zo_suboru(Some(&subor), &z);
        let Odpoved::Cast { cas, celkom, dalej, data } = o.clone() else { panic!() };
        assert_eq!((cas, celkom, dalej, data.len()), (1234, (CAST + 10) as u64, CAST as u64, CAST));
        assert_eq!(odpoved_z_bajtov(&odpoved_do_bajtov(&o)), Ok(o));
        let o = odpoved_zo_suboru(Some(&subor), &Ziadost { od: CAST as u64, ..z.clone() });
        assert!(
            matches!(o, Odpoved::Cast { dalej, ref data, .. } if dalej == (CAST + 10) as u64 && data.len() == 10)
        );
        assert_eq!(odpoved_zo_suboru(None, &z), Odpoved::Nic);
        assert_eq!(odpoved_z_bajtov(&odpoved_do_bajtov(&Odpoved::Nic)), Ok(Odpoved::Nic));
        assert_eq!(odpoved_z_bajtov(&odpoved_do_bajtov(&Odpoved::Prijate)), Ok(Odpoved::Prijate));
    }
}
