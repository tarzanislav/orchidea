//! **H501 – vlastné relé hlásení na počítači vlastníka** (nie na serveri zberača). Raz za 15 min a raz po štarte:
//!
//! 1. **zápis krabičiek** – pre každý kľúč v `KLUCE\krabicky`, ktorý na relé ešte nie je, `POST /_krabicky`
//!    s pseudonymom, odtlačkom kľúča pre relé a témou. Opakovanie je bezpečné; výmena kľúča sa sama nikdy nežiada;
//! 2. **čítanie** – `GET /<téma>/json?poll=1&since=<posledné id>` po stránkach (100 riadkov = pýtať sa hneď znova);
//!    posledné id sa zapíše až po uložení správ. Správy idú do `RELE_…` vedľa správ zo záložnej cesty a číta ich ten
//!    istý kód ([`sklenik_korene::hlasenia::pc`]).
//!
//! Adresa a téma sú v `KLUCE\rele.txt`, kľúče v `KLUCE\rele-citaci.txt` a `KLUCE\rele-registracny.txt`. Bez `rele.txt`
//! sa nerobí nič. Kľúč sa nikam nevypíše ani neuloží; chyby majú len stav odpovede.

use orchidea_siet::http::{self, Metoda};
use sklenik_korene::hlasenia::rele::{self as rl, KlucVolania, Rele2};
use sklenik_korene::hlasenia::surove::{self, Cesta};
use sklenik_korene::hlasenia::{self as hl, kluce_pc};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Najviac stránok v jednom kole (zvyšok v ďalšom – posledné id sa posúva po každej stránke).
const STRANOK_NAJVIAC: usize = 20;
/// Najväčšia odpoveď (100 riadkov po 4 KB s rezervou).
const NAJVIAC_ODPOVED_B: usize = 2 << 20;
/// Keď relé zápis krabičky odmietlo, ďalší pokus najskôr o toľko.
const ZAPIS_ZNOVA: Duration = Duration::from_secs(6 * 3600);

/// Volanie relé (HTTPS, v skúškach miestny server).
pub trait Volanie {
    /// (stav, telo); `None` = bez spojenia. Presmerovania sa nenasledujú.
    fn volaj(
        &mut self,
        metoda: Metoda,
        adresa: &str,
        kluc: &KlucVolania,
        telo: &str,
    ) -> Option<(u16, String)>;
}

/// Vlastné HTTPS (autority Mozilla).
#[derive(Debug, Default)]
pub struct Https;

impl Volanie for Https {
    fn volaj(
        &mut self,
        metoda: Metoda,
        adresa: &str,
        kluc: &KlucVolania,
        telo: &str,
    ) -> Option<(u16, String)> {
        volaj_http(metoda, adresa, kluc, telo, Some(&crate::stahovanie::overenie()))
    }
}

fn volaj_http(
    metoda: Metoda,
    adresa: &str,
    kluc: &KlucVolania,
    telo: &str,
    overenie: Option<&dyn orchidea_siet::tls::Overovac>,
) -> Option<(u16, String)> {
    let url = http::Url::rozober(adresa).ok()?;
    let n = http::Nastavenie {
        cakanie: Duration::from_secs(15),
        necinnost: Duration::from_secs(30),
        presmerovani: 0,
        overenie,
    };
    let spojenie = http::otvor(&url, &mut crate::stahovanie::preloz, &n).ok()?;
    let polia = [("Authorization", kluc.autorizacia()), ("Content-Type", "application/json")];
    let telo = (metoda == Metoda::Post).then_some(telo.as_bytes());
    let mut o =
        http::ziadaj_s(spojenie, metoda, &url, &polia[..1 + usize::from(telo.is_some())], telo).ok()?;
    let b = o.telo.cele(NAJVIAC_ODPOVED_B).ok()?;
    Some((o.hlavicka.stav, String::from_utf8_lossy(&b).into_owned()))
}

/// Priečinok `KLUCE` k priečinku meraní.
fn kluce(koren: &Path) -> Option<PathBuf> {
    rl::priecinok_klucov(&kluce_pc::priecinok(koren)?).map(Path::to_path_buf)
}

fn nastavenie(kluce: &Path) -> Result<Option<Rele2>, String> {
    rl::nastavenie(kluce, || http::nahoda_jadra(rl::NAHODA_TEMY_B).ok()?.try_into().ok())
}

fn popis_stavu(stav: Option<u16>) -> String {
    stav.map_or("bez spojenia".into(), |s| s.to_string())
}

/// Výsledok zápisu krabičiek.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Zapis {
    pub nove: usize,
    pub spolu: usize,
    /// prečo sa niektorá nezapísala
    pub problem: Option<String>,
    /// relé zápis odmietlo (nie výpadok) – skúšať zriedkavejšie
    odmietnute: bool,
}

/// Zapíše na relé krabičky, ktoré na ňom ešte nie sú.
fn zapis_krabicky(v: &mut dyn Volanie, kluce: &Path, r: &Rele2, reg: &KlucVolania) -> Zapis {
    let krabicky = kluce.join(kluce_pc::PRIECINOK_KRABICIEK);
    let (su, uz) = (rl::pseudonymy(&krabicky), rl::zapisane(kluce, r));
    let mut z = Zapis { spolu: su.len(), ..Zapis::default() };
    for p in su.difference(&uz) {
        let k = match kluce_pc::nacitaj(&krabicky, p) {
            Ok(Some(k)) => k,
            Ok(None) => continue,
            Err(e) => {
                z.problem = Some(e);
                continue;
            }
        };
        let o = v.volaj(Metoda::Post, &r.zapis_krabicky(), reg, &rl::telo_zapisu(&k, r));
        match o.map(|o| o.0) {
            Some(200) => match rl::zapamataj_zapisanu(kluce, r, p) {
                Ok(()) => z.nove += 1,
                Err(e) => z.problem = Some(format!("zoznam zapísaných krabičiek: {e}")),
            },
            Some(409) => {
                z.odmietnute = true;
                z.problem =
                    Some(format!("relé krabičku {p} nezapísalo – má na ňom iné údaje alebo je plné (409)"));
            }
            Some(404) => {
                z.odmietnute = true;
                z.problem = Some(format!(
                    "relé neuznalo registračný kľúč alebo adresu (404) – skontrolujte {} a {} v priečinku KLUCE",
                    rl::SUBOR_RELE,
                    rl::SUBOR_REGISTRACNY
                ));
                break;
            }
            s => {
                z.problem =
                    Some(format!("krabičky sa na relé nezapísali ({}) – skúsim znova", popis_stavu(s)));
                break;
            }
        }
    }
    z
}

/// Prečíta nové správy z relé a uloží ich. Pri každej chybe ostáva posledné id bez zmeny.
fn citaj(
    v: &mut dyn Volanie,
    koren: &Path,
    kluce: &Path,
    r: &Rele2,
    cit: &KlucVolania,
) -> (hl::Ulozene, Option<String>) {
    let znami = rl::pseudonymy(&kluce.join(kluce_pc::PRIECINOK_KRABICIEK));
    let mut spolu = hl::Ulozene::default();
    for _ in 0..STRANOK_NAJVIAC {
        let od = hl::posledne_id(koren, Cesta::Rele, r.tema());
        let telo = match v.volaj(Metoda::Get, &r.citanie(od.as_deref()), cit, "") {
            Some((200, t)) => t,
            Some((429, _)) => {
                return (
                    spolu,
                    Some(
                        "relé dnes už neodpovedá (429) – minul sa denný limit účtu; správy v ňom ostávajú, krabičky \
                         používajú záložnú cestu"
                            .into(),
                    ),
                );
            }
            Some((404, _)) => {
                return (
                    spolu,
                    Some(format!(
                        "relé neuznalo čítací kľúč alebo adresu (404) – skontrolujte {} a {} v priečinku KLUCE",
                        rl::SUBOR_RELE,
                        rl::SUBOR_CITACI
                    )),
                );
            }
            o => {
                return (
                    spolu,
                    Some(format!("relé neodpovedá ({}) – skúsim znova", popis_stavu(o.map(|o| o.0)))),
                );
            }
        };
        let prijate = hl::rozober_poll(&telo, r.tema());
        let riadkov = telo.lines().filter(|l| !l.trim().is_empty()).count();
        match surove::uloz(koren, &prijate, Cesta::Rele, &znami) {
            Ok(u) => spolu += u,
            Err(e) => return (spolu, Some(format!("správy z relé sa neuložili: {e}"))),
        }
        // posledné id až po uložení správ
        let Some(p) = prijate.last() else { break };
        if let Err(e) = hl::uloz_posledne_id(koren, Cesta::Rele, r.tema(), &p.id) {
            return (spolu, Some(format!("posledné id relé: {e}")));
        }
        if riadkov < rl::RIADKOV_STRANKY || od.as_deref() == Some(&p.id) {
            break;
        }
    }
    (spolu, None)
}

/// Výsledok jedného kola.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Kolo {
    pub zapisane: usize,
    pub ulozene: hl::Ulozene,
    /// čo treba povedať človeku (bez adresy a kľúčov)
    pub problemy: Vec<String>,
}

/// Stav relé medzi kolami.
#[derive(Debug, Default)]
pub struct Klient {
    zapis_od: Option<Instant>,
}

impl Klient {
    /// Zápis nových krabičiek a čítanie; bez `rele.txt` nič.
    pub fn kolo(&mut self, v: &mut dyn Volanie, koren: &Path) -> Kolo {
        let mut k = Kolo::default();
        let Some(kluce) = kluce(koren) else { return k };
        let r = match nastavenie(&kluce) {
            Ok(Some(r)) => r,
            Ok(None) => return k,
            Err(e) => {
                k.problemy.push(e);
                return k;
            }
        };
        match rl::kluc_zo_suboru(&kluce, rl::SUBOR_REGISTRACNY) {
            Ok(Some(reg)) if self.zapis_od.is_none_or(|od| Instant::now() >= od) => {
                let z = zapis_krabicky(v, &kluce, &r, &reg);
                self.zapis_od = z.odmietnute.then(|| Instant::now() + ZAPIS_ZNOVA);
                k.zapisane = z.nove;
                k.problemy.extend(z.problem);
            }
            Ok(_) => {}
            Err(e) => k.problemy.push(e),
        }
        match rl::kluc_zo_suboru(&kluce, rl::SUBOR_CITACI) {
            Ok(Some(cit)) => {
                let (u, problem) = citaj(v, koren, &kluce, &r, &cit);
                k.ulozene = u;
                k.problemy.extend(problem);
            }
            Ok(None) => k
                .problemy
                .push(format!("správy z relé sa nečítajú – v priečinku KLUCE chýba {}", rl::SUBOR_CITACI)),
            Err(e) => k.problemy.push(e),
        }
        k
    }
}

/// **`--rele-zapis`:** zapíše krabičky na relé hneď; výsledok aj chyba je jedna veta.
pub fn prikaz_zapisu(v: &mut dyn Volanie, koren: &Path) -> Result<String, String> {
    let kluce =
        kluce(koren).ok_or("Priečinok meraní nie je známy – spustite najprv zberač, aby sa nastavil.")?;
    let r = nastavenie(&kluce)?
        .ok_or_else(|| format!("V priečinku KLUCE nie je {} – relé sa nepoužíva.", rl::SUBOR_RELE))?;
    let reg = rl::kluc_zo_suboru(&kluce, rl::SUBOR_REGISTRACNY)?.ok_or_else(|| {
        format!("V priečinku KLUCE chýba {} – krabičky sa nedajú zapísať.", rl::SUBOR_REGISTRACNY)
    })?;
    let z = zapis_krabicky(v, &kluce, &r, &reg);
    match z.problem {
        Some(p) => Err(format!("Nie všetky krabičky sú na relé zapísané: {p}.")),
        None if z.spolu == 0 => {
            Ok("Na počítači zatiaľ nie je kľúč žiadnej krabičky – nie je čo zapísať.".into())
        }
        None => Ok(format!(
            "Na relé sú zapísané všetky krabičky z tohto počítača ({}), teraz pribudlo {}.",
            z.spolu, z.nove
        )),
    }
}

#[cfg(test)]
#[path = "../../korene/tests/spolocne/napodobnene_rele.rs"]
#[allow(dead_code)]
mod napodobnene_rele;

#[cfg(test)]
mod skusky {
    use super::napodobnene_rele::Rele;
    use super::*;
    use orchidea_pomocky::base64::zakoduj_url;
    use sklenik_korene::hlasenia::KlucKrabicky;

    const T: &str = "skusobna_tema-0123456789ABCD";

    /// Miestny server namiesto adresy v programe; `None` = bez spojenia.
    struct Miestne(Option<Rele>);

    impl Volanie for Miestne {
        fn volaj(
            &mut self,
            m: Metoda,
            adresa: &str,
            kluc: &KlucVolania,
            telo: &str,
        ) -> Option<(u16, String)> {
            assert!(adresa.starts_with("https://rele.example.org/"));
            volaj_http(m, &self.0.as_ref()?.miestna(adresa), kluc, telo, None)
        }
    }

    fn kluc(i: u8) -> KlucKrabicky {
        KlucKrabicky::novy(&std::array::from_fn(|j| (j as u8).wrapping_mul(73).wrapping_add(i) ^ 0x51))
            .unwrap()
    }

    /// Počítač vlastníka: `ZBER_MERANI`, `KLUCE` s nastavením a kľúčmi relé, kľúč jednej krabičky.
    fn pocitac(meno: &str) -> (PathBuf, PathBuf, Miestne, KlucKrabicky) {
        let d = std::env::temp_dir().join(format!("orchidea-h501-zberac-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let koren = d.join("ZBER_MERANI");
        std::fs::create_dir_all(&koren).unwrap();
        let k = kluce(&koren).unwrap();
        std::fs::create_dir_all(&k).unwrap();
        std::fs::write(k.join(rl::SUBOR_RELE), format!("adresa=https://rele.example.org\ntema={T}\n"))
            .unwrap();
        let (cit, reg) = (zakoduj_url(&[1; 32]), zakoduj_url(&[2; 32]));
        std::fs::write(k.join(rl::SUBOR_CITACI), format!("{cit}\r\n")).unwrap();
        std::fs::write(k.join(rl::SUBOR_REGISTRACNY), &reg).unwrap();
        let kl = kluc(1);
        kluce_pc::uloz(&k.join(kluce_pc::PRIECINOK_KRABICIEK), &kl).unwrap();
        let rele = Rele::spusti(Some((format!("Bearer {cit}"), format!("Bearer {reg}"))));
        (d, koren, Miestne(Some(rele)), kl)
    }

    fn sprava(k: &KlucKrabicky, n: u64) -> (String, String) {
        let s: [u8; 16] = std::array::from_fn(|i| (n >> (8 * (i % 8))) as u8 ^ i as u8);
        (
            T.to_string(),
            k.zasifruj(
                &s,
                n,
                &(hl::hlavicka(hl::Druh::Suhrn, "a1b2c3d4", k.pseudonym(), "2026-12-31 12:00:00")
                    + &format!("cislo={n}\n")),
            )
            .unwrap(),
        )
    }

    /// **H501:** zápis krabičky sám a raz; čítanie 100 + 100 + 7 riadkov v jednom kole, ďalšie kolo len nové; správy
    /// prečíta ten istý kód ako záložnú cestu; tá istá správa z oboch ciest je jedna.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok ani sieť")]
    fn h501_zapis_a_citanie() {
        let (d, koren, mut v, kl) = pocitac("citanie");
        let rele = v.0.clone().unwrap();
        rele.stav().spravy = (1..=207).map(|n| sprava(&kl, n)).collect();
        let mut klient = Klient::default();
        let k = klient.kolo(&mut v, &koren);
        assert_eq!((k.zapisane, k.ulozene.nove, k.problemy.len()), (1, 207, 0), "{k:?}");
        {
            let st = rele.stav();
            let gety: Vec<&str> = st
                .volania
                .iter()
                .filter(|v| v.metoda == "GET")
                .map(|v| v.cesta.rsplit('=').next().unwrap())
                .collect();
            assert_eq!(gety, ["all", "m00000000000100", "m00000000000200"]);
            assert_eq!(st.krabicky[&kl.odtlacok_rele()], (kl.pseudonym().to_string(), T.to_string()));
            assert!(!st.volania[0].telo.contains("vymenit"));
        }
        let c = crate::hlasenia::kolo_pc(&koren).unwrap();
        assert_eq!((c.nove, c.opakovane, c.smeti, c.nizsie.len()), (207, 0, 0, 0), "{c:?}");
        // ďalšie kolo: zápis sa neopakuje, číta sa od posledného id; nová správa a tá istá aj zo záložnej cesty
        rele.stav().volania.clear();
        rele.stav().spravy.push(sprava(&kl, 208));
        let k = klient.kolo(&mut v, &koren);
        assert_eq!((k.zapisane, k.ulozene.nove), (0, 1));
        assert_eq!(rele.stav().volania.len(), 1);
        let zo_zalohy = [207, 208, 209].map(|n| hl::Prijata {
            id: format!("n{n}"),
            cas: napodobnene_cas(),
            sprava: sprava(&kl, n).1,
        });
        assert_eq!(hl::uloz_na_serveri(&koren, &zo_zalohy).unwrap().nove, 3);
        let c = crate::hlasenia::kolo_pc(&koren).unwrap();
        assert_eq!((c.nove, c.opakovane, c.nizsie.len()), (2, 2, 0), "{c:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn napodobnene_cas() -> u64 {
        super::napodobnene_rele::CAS
    }

    /// **H501 – skutočné relé spustené na tomto počítači** (nikdy živá služba): zápis → odoslanie → čítanie →
    /// dešifrovanie. Len keď je `ORCHIDEA_RELE_MIESTNE=127.0.0.1:<port>`; kľúče relé sú skúšobné `[1; 32]` a `[2; 32]`.
    #[test]
    #[ignore = "potrebuje miestne spustené relé (ORCHIDEA_RELE_MIESTNE)"]
    fn h501_skutocne_rele_miestne() {
        let adresa: std::net::SocketAddr = std::env::var("ORCHIDEA_RELE_MIESTNE").unwrap().parse().unwrap();
        assert!(adresa.ip().is_loopback(), "len tento počítač");
        struct Most(std::net::SocketAddr);
        impl Volanie for Most {
            fn volaj(&mut self, m: Metoda, a: &str, k: &KlucVolania, t: &str) -> Option<(u16, String)> {
                let cesta = a.strip_prefix("https://rele.example.org/").unwrap();
                volaj_http(m, &format!("http://{}/{cesta}", self.0), k, t, None)
            }
        }
        let (d, koren, _, kl) = pocitac("skutocne");
        let mut v = Most(adresa);
        let r = Rele2::nove("https://rele.example.org", T).unwrap();
        let mut posli =
            |telo: &str| v.volaj(Metoda::Post, &r.odoslanie(), &kl.volanie_rele(), telo).unwrap().0;
        assert_eq!(posli(&sprava(&kl, 1).1), 404, "nezapísaná krabička");
        assert!(prikaz_zapisu(&mut Most(adresa), &koren).unwrap().contains("(1), teraz pribudlo 1"));
        for n in 1..=5 {
            assert_eq!(posli(&sprava(&kl, n).1), 200, "{n}");
        }
        assert_eq!(posli(&sprava(&kl, 5).1), 200, "opakovanie");
        assert_eq!(
            posli(&kl.zasifruj(&[3; 16], 6, &"x".repeat(hl::NAJVIAC_TEXT_B)).unwrap()),
            200,
            "najdlhšia"
        );
        assert_eq!(posli(&kluc(2).zasifruj(&[3; 16], 6, &"x".repeat(80)).unwrap()), 403);
        assert_eq!(posli("smeti"), 400);
        assert_eq!(posli(&format!("{}{}", sprava(&kl, 7).1, "A".repeat(4096))), 413);
        println!("najkratší text: stav {}", posli(&kl.zasifruj(&[4; 16], 8, ".").unwrap()));
        let k = Klient::default().kolo(&mut Most(adresa), &koren);
        assert!(k.problemy.is_empty() && k.ulozene.nove >= 6, "{k:?}");
        let c = crate::hlasenia::kolo_pc(&koren).unwrap();
        assert_eq!((c.nove, c.smeti, c.nizsie.len()), (k.ulozene.nove, 0, 0), "{c:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H501:** presne 100 riadkov – ešte jedna otázka a koniec; chyba uprostred stránok – prečítané ostane, ďalšie
    /// kolo pokračuje a nič sa nestratí ani nezdvojí.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok ani sieť")]
    fn h501_stranky_a_vypadok() {
        let (d, koren, mut v, kl) = pocitac("stranky");
        let rele = v.0.clone().unwrap();
        rele.stav().spravy = (1..=100).map(|n| sprava(&kl, n)).collect();
        let mut klient = Klient::default();
        assert_eq!(klient.kolo(&mut v, &koren).ulozene.nove, 100);
        assert_eq!(rele.stav().volania.iter().filter(|v| v.metoda == "GET").count(), 2);
        rele.stav().spravy.extend((101..=250).map(|n| sprava(&kl, n)));
        // prvá stránka prejde, druhá 503
        struct Druha503(Miestne, usize);
        impl Volanie for Druha503 {
            fn volaj(&mut self, m: Metoda, a: &str, k: &KlucVolania, t: &str) -> Option<(u16, String)> {
                self.1 += 1;
                if self.1 == 2 { Some((503, String::new())) } else { self.0.volaj(m, a, k, t) }
            }
        }
        let mut v2 = Druha503(v, 0);
        let k = klient.kolo(&mut v2, &koren);
        assert_eq!((k.ulozene.nove, k.problemy.len()), (100, 1));
        let k = klient.kolo(&mut v2, &koren);
        assert_eq!((k.ulozene.nove, k.ulozene.duplicitne, k.problemy.len()), (50, 0, 0));
        assert_eq!(crate::hlasenia::kolo_pc(&koren).unwrap().nove, 250);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H501:** stavy a chýbajúce súbory – zrozumiteľná veta bez kľúča a adresy, posledné id ostáva; odmietnutý zápis sa
    /// neskúša v každom kole.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok ani sieť")]
    fn h501_stavy_a_subory() {
        let (d, koren, mut v, kl) = pocitac("stavy");
        let kl_dir = kluce(&koren).unwrap();
        let rele = v.0.clone().unwrap();
        let tajne = [zakoduj_url(&[1; 32]), zakoduj_url(&[2; 32])];
        let bez_tajneho = |p: &[String]| {
            let t = p.join(" ");
            assert!(!tajne.iter().any(|k| t.contains(k.as_str())) && !t.contains("example.org"), "{t}");
        };
        let mut klient = Klient::default();
        klient.kolo(&mut v, &koren);
        for (stav, text) in [(429, "denný limit"), (404, "čítací kľúč"), (503, "503"), (302, "302")] {
            rele.vynut(stav, &[("Location", "http://127.0.0.1:1/")]);
            let k = klient.kolo(&mut v, &koren);
            assert!(k.problemy.len() == 1 && k.problemy[0].contains(text), "{k:?}");
            bez_tajneho(&k.problemy);
        }
        let k = klient.kolo(&mut Miestne(None), &koren);
        assert!(k.problemy[0].contains("bez spojenia"), "{k:?}");
        // príkaz
        assert!(
            prikaz_zapisu(&mut v, &koren)
                .unwrap()
                .contains("všetky krabičky z tohto počítača (1), teraz pribudlo 0")
        );
        // druhá krabička, ktorú relé odmietne – ďalšie kolo ju neskúša, príkaz áno
        kluce_pc::uloz(&kl_dir.join(kluce_pc::PRIECINOK_KRABICIEK), &kluc(2)).unwrap();
        rele.vynut(409, &[]);
        let k = klient.kolo(&mut v, &koren);
        assert!(k.problemy[0].contains("409") && k.problemy[0].contains(kluc(2).pseudonym()), "{k:?}");
        assert!(klient.kolo(&mut v, &koren).problemy.is_empty());
        assert_eq!(rele.stav().krabicky.len(), 1);
        assert!(prikaz_zapisu(&mut v, &koren).unwrap().contains("(2), teraz pribudlo 1"));
        // zlý registračný kľúč
        kluce_pc::uloz(&kl_dir.join(kluce_pc::PRIECINOK_KRABICIEK), &kluc(3)).unwrap();
        std::fs::write(kl_dir.join(rl::SUBOR_REGISTRACNY), zakoduj_url(&[9; 32])).unwrap();
        let e = prikaz_zapisu(&mut v, &koren).unwrap_err();
        assert!(e.contains("registračný kľúč"), "{e}");
        bez_tajneho(&[e]);
        // bez súborov
        std::fs::remove_file(kl_dir.join(rl::SUBOR_REGISTRACNY)).unwrap();
        std::fs::remove_file(kl_dir.join(rl::SUBOR_CITACI)).unwrap();
        assert!(klient.kolo(&mut v, &koren).problemy[0].contains("chýba rele-citaci.txt"));
        assert!(prikaz_zapisu(&mut v, &koren).unwrap_err().contains("chýba rele-registracny.txt"));
        std::fs::remove_file(kl_dir.join(rl::SUBOR_RELE)).unwrap();
        let pred = rele.stav().volania.len();
        assert_eq!(klient.kolo(&mut v, &koren), Kolo::default());
        assert_eq!(rele.stav().volania.len(), pred, "bez rele.txt sa relé nevolá");
        let _ = kl;
        let _ = std::fs::remove_dir_all(&d);
    }
}
