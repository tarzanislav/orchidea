//! **H511 – plagáty cez server zberača v domácej sieti** (vlastník 1. 1. 2027 22:43 až 23:10: „nechcem vyťažovať
//! Kinovňu a servery, prečo, keď už sú stiahnuté“; „centrálne nech plagáty zbiera server, je vždy zapnutý, a potom nech
//! ich posiela ku mne do PC“).
//!
//! ```text
//! krabička A (plagát stiahla raz)           server zberača (PC má kópiu)               krabička B
//!   chyba: mená, ktoré má ─▶ chcem: mená, ktoré server ešte nemá
//!   uloz: súbory          ─▶ MERANIA\_plagaty\P….pak ──synchronizácia──▶ PC
//!                                                        ◀── daj: mená v poradí, čo by sa hodili (pred internetom)
//! ```
//!
//! - **Meno** = meno súboru pamäte plagátov krabičky: odtlačok adresy bez podpisu (24 šestnástkových znakov) a prípona –
//!   nikdy adresa ani názov titulu. Rovnaké na všetkých krabičkách toho istého servera.
//! - Zberač sám **nikdy nič nesťahuje** – len uloží, čo krabička už má, a vydá to ostatným.
//! - Protokol je binárny v obsahu správy zberača: riadok hlavičky a za ním dáta.
//! - Mimo domácej siete zberač nie je – krabička funguje ako doteraz.

/// Žiadosť krabičky.
pub const ZIADOST: &str = "plagaty";
/// Priečinok v koreni meraní zberača (`MERANIA\_plagaty\`).
pub const PRIECINOK: &str = "_plagaty";
/// Najväčší plagát (bajtov) – pamäť karty drží zmenšené obrázky (desiatky kB).
pub const NAJVIAC_B: usize = 1 << 20;
/// Najviac bajtov obrázkov v jednej správe `uloz`.
pub const NAJVIAC_DAVKA_B: usize = 2 << 20;
/// Najviac mien v jednej správe.
pub const NAJVIAC_MIEN: usize = 4000;
/// Najviac mien v žiadosti `daj` (tá istá predloha v iných šírkach).
pub const NAJVIAC_KANDIDATOV: usize = 40;
/// Plagát sa vydáva najviac toľko dní od uloženia (podmienky TMDB – najviac 6 mesiacov), potom sa stiahne nanovo.
pub const PLATNOST_DNI: u64 = 150;

const ZNACKA: &str = "OPL1";

/// Meno súboru pamäte plagátov: 24 šestnástkových znakov a `.jpg` (plagát) alebo `.png` (logo).
pub fn platne_meno(m: &str) -> bool {
    m.len() == 28
        && m.as_bytes()[..24].iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
        && (m.ends_with(".jpg") || m.ends_with(".png"))
}

/// Šírka plagátu titulu, ktorý server pozbieral z TMDB (štandardná veľkosť `w342`).
pub const SIRKA_TITULU: usize = 342;

/// **H512:** meno plagátu titulu Kinovne podľa id položky – server ho pozbiera z TMDB vopred a krabička ho pozná
/// bez adresy a bez čísla TMDB. Iný priestor mien ako odtlačky adries (iný spôsob výpočtu).
pub fn meno_titulu(id: &str) -> String {
    let d = crate::aktualizacia::odtlacok(format!("plagat-titulu|{SIRKA_TITULU}|{id}").as_bytes());
    d[..12].iter().map(|b| format!("{b:02x}")).chain([".jpg".to_string()]).collect()
}

/// Id položky z adresy plagátu titulu servera Kinovne (`…/images/<id>/poster`); iný obrázok → `None`.
pub fn id_z_adresy(adresa: &str) -> Option<&str> {
    let cesta = adresa.split(['?', '#']).next()?;
    let id = cesta.strip_suffix("/poster")?;
    let (pred, id) = id.rsplit_once('/')?;
    (pred.ends_with("/images") && !id.is_empty() && id.len() <= 128).then_some(id)
}

/// Sedí začiatok súboru s príponou mena (JPEG, PNG) a veľkosť?
pub fn platny_obrazok(meno: &str, d: &[u8]) -> bool {
    let zaciatok: &[u8] =
        if meno.ends_with(".png") { &[0x89, b'P', b'N', b'G'] } else { &[0xFF, 0xD8, 0xFF] };
    platne_meno(meno) && d.len() <= NAJVIAC_B && d.starts_with(zaciatok)
}

/// Obrázok s menom.
pub type Subor = (String, Vec<u8>);

/// Žiadosť krabičky.
#[derive(Clone, PartialEq, Eq)]
pub enum Ziadost {
    /// prvý z týchto mien, ktorý zberač má
    Daj(Vec<String>),
    /// krabička má tieto – ktoré z nich zberačovi chýbajú?
    Chyba(Vec<String>),
    /// uložiť
    Uloz(Vec<Subor>),
}

/// Odpoveď zberača.
#[derive(Clone, PartialEq, Eq)]
pub enum Odpoved {
    /// nič z toho nemá
    Nic,
    Mam(Subor),
    /// mená, ktoré zberač chce
    Chcem(Vec<String>),
    Prijate(usize),
    /// zberač teraz neukladá (kópia na PC, plný priečinok) – skúsiť neskôr
    Neukladam,
}

impl std::fmt::Debug for Ziadost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Ziadost::Daj(m) => write!(f, "Daj({})", m.len()),
            Ziadost::Chyba(m) => write!(f, "Chyba({})", m.len()),
            Ziadost::Uloz(s) => write!(f, "Uloz({})", s.len()),
        }
    }
}

impl std::fmt::Debug for Odpoved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Odpoved::Nic => write!(f, "Nic"),
            Odpoved::Mam((_, d)) => write!(f, "Mam({} B)", d.len()),
            Odpoved::Chcem(m) => write!(f, "Chcem({})", m.len()),
            Odpoved::Prijate(n) => write!(f, "Prijate({n})"),
            Odpoved::Neukladam => write!(f, "Neukladam"),
        }
    }
}

fn s_menami(slovo: &str, mena: &[String]) -> Vec<u8> {
    let mut t = format!("{ZNACKA} {slovo}\n");
    for m in mena {
        t += m;
        t.push('\n');
    }
    t.into_bytes()
}

fn so_subormi(slovo: &str, subory: &[Subor]) -> Vec<u8> {
    let mut v = format!("{ZNACKA} {slovo}\n").into_bytes();
    for (m, d) in subory {
        v.extend_from_slice(format!("{m} {}\n", d.len()).as_bytes());
        v.extend_from_slice(d);
    }
    v
}

fn riadok(d: &[u8]) -> Result<(&str, &[u8]), &'static str> {
    let i = d.iter().take(200).position(|&b| b == b'\n').ok_or("bez riadka")?;
    Ok((std::str::from_utf8(&d[..i]).map_err(|_| "riadok nie je UTF-8")?, &d[i + 1..]))
}

fn mena(d: &[u8], najviac: usize) -> Result<Vec<String>, &'static str> {
    let t = std::str::from_utf8(d).map_err(|_| "mená nie sú UTF-8")?;
    let v: Vec<String> = t.lines().map(str::to_string).collect();
    if v.len() > najviac || !v.iter().all(|m| platne_meno(m)) { Err("zlé mená") } else { Ok(v) }
}

fn subory(mut d: &[u8]) -> Result<Vec<Subor>, &'static str> {
    let mut v = Vec::new();
    while !d.is_empty() {
        let (r, zvysok) = riadok(d)?;
        let (m, n) = r.split_once(' ').ok_or("zlý súbor")?;
        let n: usize = n.parse().map_err(|_| "zlá dĺžka")?;
        let data = zvysok.get(..n).ok_or("neúplný súbor")?;
        if !platny_obrazok(m, data) {
            return Err("zlý obrázok");
        }
        v.push((m.to_string(), data.to_vec()));
        d = &zvysok[n..];
    }
    Ok(v)
}

fn hlavicka(d: &[u8]) -> Result<(&str, &[u8]), &'static str> {
    let (r, zvysok) = riadok(d)?;
    Ok((r.strip_prefix(ZNACKA).and_then(|x| x.strip_prefix(' ')).ok_or("bez značky")?, zvysok))
}

impl Ziadost {
    pub fn do_bajtov(&self) -> Vec<u8> {
        match self {
            Ziadost::Daj(m) => s_menami("daj", m),
            Ziadost::Chyba(m) => s_menami("chyba", m),
            Ziadost::Uloz(s) => so_subormi("uloz", s),
        }
    }

    pub fn z_bajtov(d: &[u8]) -> Result<Ziadost, &'static str> {
        match hlavicka(d)? {
            ("daj", z) => Ok(Ziadost::Daj(mena(z, NAJVIAC_KANDIDATOV)?)),
            ("chyba", z) => Ok(Ziadost::Chyba(mena(z, NAJVIAC_MIEN)?)),
            ("uloz", z) => Ok(Ziadost::Uloz(subory(z)?)),
            _ => Err("neznáme slovo"),
        }
    }
}

impl Odpoved {
    pub fn do_bajtov(&self) -> Vec<u8> {
        match self {
            Odpoved::Nic => s_menami("nic", &[]),
            Odpoved::Mam(s) => so_subormi("mam", std::slice::from_ref(s)),
            Odpoved::Chcem(m) => s_menami("chcem", m),
            Odpoved::Prijate(n) => s_menami(&format!("prijate {n}"), &[]),
            Odpoved::Neukladam => s_menami("neukladam", &[]),
        }
    }

    pub fn z_bajtov(d: &[u8]) -> Result<Odpoved, &'static str> {
        match hlavicka(d)? {
            ("nic", _) => Ok(Odpoved::Nic),
            ("neukladam", _) => Ok(Odpoved::Neukladam),
            ("chcem", z) => Ok(Odpoved::Chcem(mena(z, NAJVIAC_MIEN)?)),
            ("mam", z) => subory(z)?.pop().map(Odpoved::Mam).ok_or("bez súboru"),
            (s, _) => {
                let n = s.strip_prefix("prijate ").and_then(|n| n.parse().ok()).ok_or("neznáme slovo")?;
                Ok(Odpoved::Prijate(n))
            }
        }
    }
}

// ------------------------------------------------------------------------------------------ súbor archívu

/// Značka záznamu v súbore archívu.
const ZAZNAM: &[u8; 4] = b"OPZ1";
/// Dĺžka hlavičky záznamu: značka, meno, čas uloženia (s UNIX), dĺžka a začiatok BLAKE3 obrázka.
pub const HLAVICKA_ZAZNAMU: usize = 4 + 28 + 8 + 4 + 16;

/// Hlavička záznamu archívu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zaznam {
    pub meno: String,
    pub cas: u64,
    pub dlzka: u32,
    odtlacok: [u8; 16],
}

fn odtlacok(d: &[u8]) -> [u8; 16] {
    let mut o = [0u8; 16];
    o.copy_from_slice(&crate::aktualizacia::odtlacok(d)[..16]);
    o
}

/// Záznam archívu (hlavička a obrázok) – súbory archívu sa len predlžujú.
pub fn zaznam_do_bajtov(meno: &str, cas: u64, d: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(HLAVICKA_ZAZNAMU + d.len());
    v.extend_from_slice(ZAZNAM);
    v.extend_from_slice(meno.as_bytes());
    v.extend_from_slice(&cas.to_le_bytes());
    v.extend_from_slice(&(d.len() as u32).to_le_bytes());
    v.extend_from_slice(&odtlacok(d));
    v.extend_from_slice(d);
    v
}

/// Hlavička záznamu; `None` = nie je to záznam (poškodený súbor).
pub fn hlavicka_zaznamu(h: &[u8; HLAVICKA_ZAZNAMU]) -> Option<Zaznam> {
    let meno = std::str::from_utf8(&h[4..32]).ok().filter(|m| h[..4] == ZAZNAM[..] && platne_meno(m))?;
    let cas = u64::from_le_bytes(h[32..40].try_into().ok()?);
    let dlzka = u32::from_le_bytes(h[40..44].try_into().ok()?);
    let odtlacok: [u8; 16] = h[44..60].try_into().ok()?;
    (dlzka as usize <= NAJVIAC_B).then(|| Zaznam { meno: meno.into(), cas, dlzka, odtlacok })
}

/// Sedí prečítaný obrázok so záznamom?
pub fn je_cely(z: &Zaznam, d: &[u8]) -> bool {
    d.len() == z.dlzka as usize && odtlacok(d) == z.odtlacok && platny_obrazok(&z.meno, d)
}

/// Smie sa obrázok uložený v čase `cas` ešte vydať?
pub fn plati(cas: u64, teraz: u64) -> bool {
    teraz.saturating_sub(cas) < PLATNOST_DNI * 86_400
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn meno(i: u32, p: &str) -> String {
        format!("{i:024x}.{p}")
    }

    fn jpg(n: usize) -> Vec<u8> {
        let mut v = vec![0xFF, 0xD8, 0xFF];
        v.resize(n.max(3), 7);
        v
    }

    #[test]
    fn h511_spravy_tam_a_spat() {
        let m = vec![meno(1, "jpg"), meno(2, "png")];
        let png = (meno(2, "png"), vec![0x89, b'P', b'N', b'G', b'\n', 0, 1]);
        for z in [
            Ziadost::Daj(m.clone()),
            Ziadost::Chyba(m.clone()),
            Ziadost::Chyba(Vec::new()),
            Ziadost::Uloz(vec![(meno(1, "jpg"), jpg(500)), png.clone()]),
        ] {
            assert_eq!(Ziadost::z_bajtov(&z.do_bajtov()), Ok(z));
        }
        for o in [
            Odpoved::Nic,
            Odpoved::Neukladam,
            Odpoved::Chcem(m),
            Odpoved::Mam(png),
            Odpoved::Prijate(12),
            Odpoved::Mam((meno(9, "jpg"), jpg(NAJVIAC_B))),
        ] {
            assert_eq!(Odpoved::z_bajtov(&o.do_bajtov()), Ok(o));
        }
    }

    #[test]
    fn h511_zle_spravy() {
        assert!(!platne_meno("../../../../etc/passwd.jpg"));
        assert!(!platne_meno(&meno(1, "jpg").replace('0', "A")));
        for zle in [
            &b""[..],
            b"OKS1 daj\n",
            b"OPL1 zmaz\n",
            b"OPL1 daj\n../x.jpg\n",
            b"OPL1 uloz\n000000000000000000000001.jpg 9\n\xFF\xD8\xFF",
            b"OPL1 uloz\n000000000000000000000001.jpg 4\nabcd",
        ] {
            assert!(Ziadost::z_bajtov(zle).is_err());
        }
        let prilis = Ziadost::Daj((0..=NAJVIAC_KANDIDATOV as u32).map(|i| meno(i, "jpg")).collect());
        assert!(Ziadost::z_bajtov(&prilis.do_bajtov()).is_err());
        assert!(!platny_obrazok(&meno(1, "jpg"), &jpg(NAJVIAC_B + 1)));
        assert!(!platny_obrazok(&meno(1, "png"), &jpg(10)));
        assert!(Odpoved::z_bajtov(b"OPL1 mam\n").is_err());
    }

    #[test]
    fn h512_meno_titulu() {
        let m = meno_titulu("f1");
        assert!(platne_meno(&m) && m != meno_titulu("f2"));
        let a = "http://server:8096/api/v1/images/0a1b-2c/poster?w=300&sig=x";
        assert_eq!(id_z_adresy(a), Some("0a1b-2c"));
        for ine in ["http://s/api/v1/images/a/backdrop?w=3", "http://s/poster", "", "http://s/x/a/poster"] {
            assert_eq!(id_z_adresy(ine), None, "{ine}");
        }
    }

    #[test]
    fn h511_zaznam_archivu() {
        let d = jpg(1000);
        let b = zaznam_do_bajtov(&meno(5, "jpg"), 1_800_000_000, &d);
        let z = hlavicka_zaznamu(b[..HLAVICKA_ZAZNAMU].try_into().unwrap()).unwrap();
        assert_eq!((z.meno.as_str(), z.cas, z.dlzka), (meno(5, "jpg").as_str(), 1_800_000_000, 1000));
        assert!(je_cely(&z, &b[HLAVICKA_ZAZNAMU..]));
        let mut zly = d.clone();
        zly[500] ^= 1;
        assert!(!je_cely(&z, &zly));
        let mut h: [u8; HLAVICKA_ZAZNAMU] = b[..HLAVICKA_ZAZNAMU].try_into().unwrap();
        h[0] = b'X';
        assert_eq!(hlavicka_zaznamu(&h), None);
        assert!(plati(100, 100 + PLATNOST_DNI * 86_400 - 1) && !plati(100, 100 + PLATNOST_DNI * 86_400));
        assert!(plati(200, 100), "hodiny späť");
    }
}
