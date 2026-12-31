//! **H360 – hlásenia z krabičiek u používateľa (mimo LAN)** v zberači (`sklenik_korene::hlasenia`).
//!
//! - **Server zberača (07, `--server`)**: raz za [`POLL_KAZDYCH`] stiahne nové správy z relé (`GET …/json?poll=1&
//!   since=<posledné id>`, overený TLS) a uloží ich **zašifrované** do `MERANIA/_externe/RRRR-MM/<pseudonym>/
//!   SIFRA_RRRR-MM-DD.txt` – nič nedešifruje (tajný kľúč nemá), so stropmi proti zahlteniu
//!   ([`sklenik_korene::hlasenia::surove`]), smeti bez tvaru hlásenia zahodí. Synchronizácia ich prenesie na PC ako ostatné súbory.
//! - **PC vlastníka**: raz za [`CITANIE_KAZDYCH`] prečíta nové správy do `HLASENIA_RRRR-MM-DD.txt` vedľa surových
//!   (pripisuje, nemaže); do denníka (okna) len počty. **H499:** kľúč každej krabičky je chránený v
//!   `<priečinok nad ZBER_MERANI>\KLUCE\krabicky\<pseudonym>.kluc` – dá ho tam Zapisovač pri zápise karty alebo
//!   príkaz `--kluc-krabicky` ([`prevezmi_kluc`]). **H501:** správy číta aj z vlastného relé ([`crate::rele`]). Správy krabičky, ktorej kľúč tu ešte nie je, čakajú.

use sklenik_korene::hlasenia::surove::{self, Cesta};
use sklenik_korene::hlasenia::{self as hl, KlucKrabicky, kluc, kluce_pc, oh1, pc, rele as rl};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Server sťahuje z relé raz za toľko.
pub const POLL_KAZDYCH: Duration = Duration::from_secs(15 * 60);
/// PC číta nové správy raz za toľko.
pub const CITANIE_KAZDYCH: Duration = Duration::from_secs(5 * 60);
/// Prvé kolo na PC po štarte zberača (sieť po prihlásení ešte nemusí ísť).
const PC_PO_STARTE: Duration = Duration::from_secs(30);
/// Najviac z jednej odpovede záložnej cesty; pri zahltení je dlhšia – pokračuje sa od poslednej celej správy.
const NAJVIAC_ODPOVED_B: u64 = 4 << 20;
/// Najviac pokračovaní v jednom kole (spolu 32 MB).
const POKRACOVANI_NAJVIAC: usize = 8;
/// Zahodené správy sa do denníka píšu najviac raz za toľko (spočítané), nie v každom kole.
const ZAHODENE_KAZDYCH: Duration = Duration::from_secs(6 * 3600);

/// Odkiaľ sa sťahuje (relé cez HTTPS, v skúškach pevný text).
pub trait Rele {
    /// Telo odpovede na `GET adresa` (stav 200) a či je skrátené (treba pokračovať od poslednej správy), inak chyba.
    fn stiahni(&mut self, adresa: &str) -> Result<(String, bool), String>;
}

/// Relé cez vlastné HTTPS (autority Mozilla, čas systému).
#[derive(Debug, Default)]
pub struct Https;

impl Rele for Https {
    fn stiahni(&mut self, adresa: &str) -> Result<(String, bool), String> {
        let o = crate::stahovanie::overenie();
        let n = orchidea_siet::http::Nastavenie {
            cakanie: Duration::from_secs(15),
            necinnost: Duration::from_secs(30),
            presmerovani: 0,
            overenie: Some(&o),
        };
        let mut odp = orchidea_siet::http::stiahni_s(adresa, &[], &mut crate::stahovanie::preloz, n)
            .map_err(|e| e.to_string())?;
        if odp.hlavicka.stav != 200 {
            return Err(format!("relé odpovedalo {}", odp.hlavicka.stav));
        }
        let mut b = Vec::new();
        (&mut odp.telo).take(NAJVIAC_ODPOVED_B).read_to_end(&mut b).map_err(|e| e.to_string())?;
        Ok(cele_riadky(b, NAJVIAC_ODPOVED_B))
    }
}

/// Odpoveď plnej dĺžky `najviac` je skrátená – ostanú len celé riadky.
fn cele_riadky(mut b: Vec<u8>, najviac: u64) -> (String, bool) {
    let skratene = b.len() as u64 >= najviac;
    if skratene {
        b.truncate(b.iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1));
    }
    (String::from_utf8_lossy(&b).into_owned(), skratene)
}

/// Jedno kolo servera: pre každú tému ([`hl::temy`] – predvolená a `_hlasenia-temy.txt`) stiahne správy od
/// posledného id, uloží ich zašifrované a zapamätá si posledné id. Vráti súčet uložených; chyba témy nezastaví ďalšie.
pub fn kolo_servera(rele: &mut dyn Rele, koren: &Path) -> (hl::Ulozene, Vec<String>) {
    let text_tem = std::fs::read_to_string(koren.join(hl::SUBOR_TEM)).ok();
    let mut spolu = hl::Ulozene::default();
    let mut chyby = Vec::new();
    for (adresa_rele, tema) in hl::temy(text_tem.as_deref()) {
        if let Err(e) = kolo_temy(rele, koren, &adresa_rele, &tema, &mut spolu) {
            chyby.push(e);
        }
    }
    (spolu, chyby)
}

/// Jedna téma: číta, kým je odpoveď skrátená (zahltenie nezastaví čítanie skutočných správ).
fn kolo_temy(
    rele: &mut dyn Rele,
    koren: &Path,
    adresa: &str,
    tema: &str,
    spolu: &mut hl::Ulozene,
) -> Result<(), String> {
    for _ in 0..POKRACOVANI_NAJVIAC {
        let od = hl::posledne_id(koren, Cesta::Zaloha, tema);
        let (telo, skratene) = rele.stiahni(&hl::adresa_poll(adresa, tema, od.as_deref()))?;
        let prijate = hl::rozober_poll(&telo, tema);
        *spolu += hl::uloz_na_serveri(koren, &prijate).map_err(|e| format!("uloženie: {e}"))?;
        let Some(p) = prijate.last() else { break };
        hl::uloz_posledne_id(koren, Cesta::Zaloha, tema, &p.id).map_err(|e| format!("posledné id: {e}"))?;
        if !skratene || od.as_deref() == Some(&p.id) {
            break;
        }
    }
    Ok(())
}

/// Zahodené správy: prvé sa ohlásia hneď, ďalšie spočítané raz za [`ZAHODENE_KAZDYCH`].
#[derive(Debug, Default)]
struct Zahodene {
    smeti: usize,
    nad_limit: usize,
    odlozene: usize,
    ohlasene: Option<Instant>,
}

impl Zahodene {
    fn pridaj(&mut self, u: hl::Ulozene, teraz: Instant) -> Option<String> {
        self.smeti += u.smeti;
        self.nad_limit += u.nad_limit;
        self.odlozene += u.odlozene;
        let cas = self.ohlasene.is_none_or(|o| teraz.saturating_duration_since(o) >= ZAHODENE_KAZDYCH);
        if self.smeti + self.nad_limit + self.odlozene == 0 || !cas {
            return None;
        }
        self.ohlasene = Some(teraz);
        let (s, n) = (std::mem::take(&mut self.smeti), std::mem::take(&mut self.nad_limit));
        let odlozene = match std::mem::take(&mut self.odlozene) {
            0 => String::new(),
            o => format!(", odložené nad stropom krabičky {o} – pravé z nich vyberie počítač"),
        };
        Some(format!(
            "hlásenia mimo LAN (H501): zahodené nečitateľné {s}, nad stropom {n}{odlozene} (ďalší súčet o 6 h)"
        ))
    }
}

/// Spustí vlákno servera (len `--server`): prvé kolo o minútu, potom raz za [`POLL_KAZDYCH`]; do denníka len
/// počty a zmena chyby.
pub fn spusti_server(koren: PathBuf, hlas: std::sync::Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("hlasenia-server".into()).spawn(move || {
        hlas("hlásenia mimo LAN (H360): server sťahuje šifrované správy z relé raz za 15 min (nič nedešifruje)");
        let mut posledna_chyba = String::new();
        let mut zahodene = Zahodene::default();
        std::thread::sleep(Duration::from_secs(60));
        loop {
            let (u, chyby) = kolo_servera(&mut Https, &koren);
            if u.nove > 0 {
                hlas(&format!("hlásenia mimo LAN (H360): uložené zašifrované {}", u.nove));
            }
            if let Some(t) = zahodene.pridaj(u, Instant::now()) {
                hlas(&t);
            }
            let chyba = chyby.join(" · ");
            if chyba != posledna_chyba {
                if !chyba.is_empty() {
                    hlas(&format!("hlásenia mimo LAN (H360): relé – {chyba}"));
                }
                posledna_chyba = chyba;
            }
            std::thread::sleep(POLL_KAZDYCH);
        }
    });
}

/// Tajný kľúč starých hlásení OH1 (keď ho počítač má); chyba = súbor je, ale neplatí.
fn stary_kluc(koren: &Path) -> Result<Option<[u8; 32]>, String> {
    let Some(cesta) = oh1::cesta_tajneho(koren) else { return Ok(None) };
    let Ok(text) = std::fs::read_to_string(&cesta) else { return Ok(None) };
    let tajny = oh1::tajny_z_textu(&text).map_err(|e| format!("{}: {e}", cesta.display()))?;
    if oh1::verejny_k(&tajny) != oh1::VEREJNY_KLUC {
        return Err(format!("{}: kľúč nepatrí k starým hláseniam", cesta.display()));
    }
    Ok(Some(tajny))
}

/// Jedno kolo PC: prečíta nové správy kľúčmi krabičiek z [`kluce_pc::priecinok`] (staré OH1 tajným kľúčom hlásení).
pub fn kolo_pc(koren: &Path) -> Result<pc::VysledokPc, String> {
    let (stary, chyba) = match stary_kluc(koren) {
        Ok(k) => (k, None),
        Err(e) => (None, Some(e)),
    };
    let priecinok = kluce_pc::priecinok(koren);
    let krabicky = |p: &str| priecinok.as_deref().map_or(Ok(None), |d| kluce_pc::nacitaj(d, p));
    let mut v =
        pc::citaj_priecinok(koren, &pc::Kluce { stary, krabicky: &krabicky }).map_err(|e| e.to_string())?;
    v.chyby.extend(chyba);
    Ok(v)
}

/// Riadky do prehľadu: krabička poslala správy s nižším číslom ako predošlé – jeden riadok na krabičku a kolo.
fn riadky_prehladu(v: &pc::VysledokPc) -> Vec<String> {
    v.nizsie
        .iter()
        .map(|(p, n)| {
            format!(
                "hlásenia mimo LAN (H499): krabička {p} – správy s nižším číslom ako predošlé: {n} (uložené s poznámkou)"
            )
        })
        .collect()
}

/// Čo bráni prečítať prijaté správy (ohlási sa len pri zmene); prázdne = nič.
fn stav_pc(v: &pc::VysledokPc) -> String {
    let mut t: Vec<String> = v.chyby.iter().cloned().collect();
    if !v.bez_kluca.is_empty() {
        // cudzie správy s vymysleným pseudonymom nesmú urobiť dlhý riadok
        let mut k = v.bez_kluca.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
        if v.bez_kluca.len() > 3 {
            k += " a ďalšie";
        }
        t.push(format!(
            "správy krabičky {k} čakajú na kľúč – vložte jej kartu do počítača a spustite orchidea-zberac \
             --kluc-krabicky <písmeno karty>"
        ));
    }
    if v.stare_cakaju {
        t.push("staré správy čakajú na kľúč hlásení (KLUCE)".into());
    }
    t.join(" · ")
}

/// Oznamovanie stavu: len keď sa text zmenil.
#[derive(Debug, Default)]
struct Ohlasene(String);

impl Ohlasene {
    fn zmena(&mut self, stav: String) -> Option<String> {
        if stav == self.0 {
            return None;
        }
        self.0 = stav;
        (!self.0.is_empty()).then(|| format!("hlásenia mimo LAN (H360): {}", self.0))
    }
}

/// Spustí vlákno PC: krátko po štarte a potom raz za [`POLL_KAZDYCH`] relé ([`crate::rele`]), raz za
/// [`CITANIE_KAZDYCH`] prečíta nové správy z oboch ciest; do denníka (`hlas`) len počty a zmena stavu, do prehľadu
/// (`prehlad`) riadok o nižších číslach správ.
pub fn spusti_pc(
    koren: PathBuf,
    hlas: std::sync::Arc<dyn Fn(&str) + Send + Sync>,
    prehlad: std::sync::Arc<dyn Fn(&str) + Send + Sync>,
) {
    let _ = std::thread::Builder::new().name("hlasenia-pc".into()).spawn(move || {
        let (mut stav_spravy, mut stav_rele) = (Ohlasene::default(), Ohlasene::default());
        let mut zahodene = Zahodene::default();
        let mut klient = crate::rele::Klient::default();
        let mut rele_naposledy: Option<Instant> = None;
        std::thread::sleep(PC_PO_STARTE);
        loop {
            // server zberača podľa zoznamu známych krabičiek rozdeľuje miesto (ochrana pred zahltením)
            if let Some(d) = kluce_pc::priecinok(&koren) {
                let _ = surove::dopln_znamych(&koren, &rl::pseudonymy(&d));
            }
            if rele_naposledy.is_none_or(|k| k.elapsed() >= POLL_KAZDYCH) {
                rele_naposledy = Some(Instant::now());
                let k = klient.kolo(&mut crate::rele::Https, &koren);
                if k.zapisane + k.ulozene.nove > 0 {
                    hlas(&format!(
                        "hlásenia mimo LAN (H501): z relé uložené {}, zapísané krabičky {}",
                        k.ulozene.nove, k.zapisane
                    ));
                }
                zahodene.pridaj(k.ulozene, Instant::now()).iter().for_each(|t| hlas(t));
                stav_rele.zmena(k.problemy.join(" · ")).iter().for_each(|t| hlas(t));
            }
            let stav = match kolo_pc(&koren) {
                Ok(v) => {
                    if v.nove > 0 {
                        hlas(&format!(
                            "hlásenia mimo LAN (H360): prečítané {} (kritických {}) – _externe\\…\\HLASENIA_*.txt",
                            v.nove, v.kriticke
                        ));
                    }
                    let smeti = hl::Ulozene { smeti: v.smeti, ..Default::default() };
                    zahodene.pridaj(smeti, Instant::now()).iter().for_each(|t| hlas(t));
                    riadky_prehladu(&v).iter().for_each(|r| prehlad(r));
                    stav_pc(&v)
                }
                Err(e) => e,
            };
            stav_spravy.zmena(stav).iter().for_each(|t| hlas(t));
            std::thread::sleep(CITANIE_KAZDYCH);
        }
    });
}

/// Korene, na ktorých môže byť 2. oddiel tej istej karty: vo Windows ostatné písmená diskov, inde susedné prípojné
/// body.
pub fn dalsie_korene(zadany: &Path) -> Vec<PathBuf> {
    if cfg!(windows) {
        return (b'D'..=b'Z')
            .map(|p| PathBuf::from(format!("{}:\\", p as char)))
            .filter(|p| p != zadany && p.is_dir())
            .collect();
    }
    let susedia = zadany.parent().and_then(|p| std::fs::read_dir(p).ok());
    susedia.into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p != zadany && p.is_dir()).collect()
}

/// Kľúč hlásení na karte: `zadany` je koreň 2. oddielu; keď je to 1. oddiel (`SKLENIK.TXT`), hľadá sa 2. oddiel medzi
/// `dalsie` – musí byť práve jeden.
fn kluc_na_karte(zadany: &Path, dalsie: &[PathBuf]) -> Result<KlucKrabicky, String> {
    let v_koreni = |d: &Path| KlucKrabicky::zo_suboru(&d.join(Path::new(kluc::CESTA_NA_KARTE)));
    if !zadany.is_dir() {
        return Err(format!("{} sa nedá otvoriť – skontrolujte, či je karta v počítači.", zadany.display()));
    }
    if let Some(k) = v_koreni(zadany)? {
        return Ok(k);
    }
    const NIE_JE: &str =
        "Na karte kľúč hlásení nie je – krabička si ho vytvorí, keď na nej niekto zapne hlásenia chýb.";
    if zadany.join("ORCHIDEA").is_dir() || !zadany.join("SKLENIK.TXT").is_file() {
        return Err(NIE_JE.into());
    }
    let mut najdene = Vec::new();
    for d in dalsie {
        najdene.extend(v_koreni(d)?);
    }
    match najdene.len() {
        0 => Err(NIE_JE.into()),
        1 => Ok(najdene.remove(0)),
        _ => {
            Err("V počítači je viac kariet s kľúčom hlásení – nechajte v ňom len jednu a skúste znova."
                .into())
        }
    }
}

/// **`--kluc-krabicky`:** prevezme kľúč hlásení z vloženej karty do chráneného priečinka kľúčov na tomto počítači.
/// Karta sa len číta. Výsledok aj chyba je jedna veta bez obsahu kľúča.
pub fn prevezmi_kluc(zadany: &Path, dalsie: &[PathBuf], koren: &Path) -> Result<String, String> {
    let ciel = kluce_pc::priecinok(koren)
        .ok_or("Priečinok meraní nie je známy – spustite najprv zberač, aby sa nastavil.")?;
    let k = kluc_na_karte(zadany, dalsie)?;
    let p = k.pseudonym();
    Ok(match kluce_pc::uloz(&ciel, &k)? {
        kluce_pc::Ulozenie::Novy => {
            format!("Kľúč krabičky {p} je uložený na tomto počítači – jej hlásenia sa prečítajú do 5 minút.")
        }
        kluce_pc::Ulozenie::UzBol => {
            format!("Kľúč krabičky {p} už na tomto počítači bol – nič sa nezmenilo.")
        }
    })
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Skrátenie odpovede v skúške.
    const STROP: u64 = 2000;

    struct Pevne(Vec<String>, Vec<String>);

    impl Rele for Pevne {
        fn stiahni(&mut self, adresa: &str) -> Result<(String, bool), String> {
            self.1.push(adresa.to_string());
            if self.0.is_empty() {
                Err("bez siete".into())
            } else {
                Ok(cele_riadky(self.0.remove(0).into(), STROP))
            }
        }
    }

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-h360-zberac-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// **H360:** kolo servera – poll od posledného id, uloženie zašifrované, ďalšie kolo `since=<id>`; chyba siete
    /// nič nezmení; synchronizácia surové prenesie, dešifrované a stav nie.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h360_server_kolo() {
        let k = docasny("server");
        let kl = kluc_skusky(1);
        let p = kl.pseudonym().to_string();
        let s = kl.zasifruj(&[3; 16], 7, "hlasenie=1\n").unwrap();
        let riadok = |id: &str, cas: u64| {
            format!(
                "{{\"id\":\"{id}\",\"time\":{cas},\"event\":\"message\",\"topic\":\"{}\",\"message\":\"{s}\"}}\n",
                hl::TEMA
            )
        };
        let mut r =
            Pevne(vec![format!("{}{}", riadok("m1", 1_797_897_700), riadok("m2", 1_797_897_800))], vec![]);
        let (u, chyby) = kolo_servera(&mut r, &k);
        assert_eq!((u.nove, chyby.len()), (2, 0));
        assert!(r.1[0].ends_with(&format!("/{}/json?poll=1&since=all", hl::TEMA)), "{:?}", r.1);
        assert_eq!(hl::posledne_id(&k, Cesta::Zaloha, hl::TEMA).as_deref(), Some("m2"));
        // ďalšie kolo od m2; chyba siete – nič sa nemení
        let (u, chyby) = kolo_servera(&mut r, &k);
        assert_eq!((u.nove, chyby.len()), (0, 1));
        assert!(r.1[1].ends_with("since=m2"));
        let rel = hl::cesta_surovych(1_797_897_700, &p);
        assert!(!crate::synchronizacia::vynechat(&rel), "surové sa synchronizujú");
        let zoznam = crate::synchronizacia::zoznam(&k);
        assert!(zoznam.contains_key(&rel), "{zoznam:?}");
        assert!(!zoznam.keys().any(|c| c.ends_with(hl::POSLEDNA)), "stav servera nie");
        assert!(crate::synchronizacia::vynechat("_externe/2026-12/0123456789abcdef/HLASENIA_2026-12-22.txt"));
        let _ = std::fs::remove_dir_all(&k);
    }

    /// **H501:** zahltená téma – odpoveď dlhšia ako strop sa číta po častiach od poslednej celej správy, takže skutočná
    /// správa za smetím sa uloží; do denníka len súčty.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h501_zahltena_tema() {
        let k = docasny("zahltenie");
        let kl = kluc_skusky(4);
        surove::dopln_znamych(&k, &[kl.pseudonym().to_string()].into()).unwrap();
        let riadok = |id: usize, sprava: &str| {
            format!(
                "{{\"id\":\"x{id}\",\"time\":{},\"event\":\"message\",\"topic\":\"{}\",\"message\":\"{sprava}\"}}\n",
                1_797_897_700 + id,
                hl::TEMA
            )
        };
        let mut vsetky: Vec<String> = (0..60).map(|i| riadok(i, "smeti")).collect();
        vsetky.push(riadok(60, &kl.zasifruj(&[1; 16], 1, "hlasenie=1\n").unwrap()));
        /// Vydá všetko za posledným id, ako záložná cesta.
        struct Tema(Vec<String>, usize);
        impl Rele for Tema {
            fn stiahni(&mut self, adresa: &str) -> Result<(String, bool), String> {
                self.1 += 1;
                let od = adresa
                    .rsplit("since=x")
                    .next()
                    .and_then(|n| n.parse::<usize>().ok())
                    .map_or(0, |n| n + 1);
                Ok(cele_riadky(self.0[od..].concat().into(), STROP))
            }
        }
        let mut t = Tema(vsetky, 0);
        let (u, chyby) = kolo_servera(&mut t, &k);
        assert_eq!((u.nove, u.smeti, chyby.len()), (1, 60, 0));
        assert!(t.1 > 1 && t.1 <= POKRACOVANI_NAJVIAC, "{}", t.1);
        let (mut z, od) = (Zahodene::default(), Instant::now());
        let u = |smeti, nad_limit, odlozene| hl::Ulozene { smeti, nad_limit, odlozene, ..Default::default() };
        assert!(z.pridaj(u(0, 0, 0), od).is_none());
        assert!(z.pridaj(u(60, 5, 0), od).unwrap().contains("nečitateľné 60, nad stropom 5 ("));
        assert!(z.pridaj(u(7, 1, 2), od + Duration::from_secs(900)).is_none());
        let t = z.pridaj(u(3, 0, 1), od + ZAHODENE_KAZDYCH).unwrap();
        assert!(t.contains("nečitateľné 10, nad stropom 1, odložené nad stropom krabičky 3"), "{t}");
        let v = pc::VysledokPc {
            bez_kluca: (0..50).map(|i| format!("{i:016x}")).collect(),
            ..Default::default()
        };
        assert!(stav_pc(&v).len() < 250 && stav_pc(&v).contains("a ďalšie"));
        let _ = std::fs::remove_dir_all(&k);
    }

    fn kluc_skusky(i: u8) -> KlucKrabicky {
        KlucKrabicky::novy(&std::array::from_fn(|j| (j as u8).wrapping_mul(59).wrapping_add(i) ^ 0x17))
            .unwrap()
    }

    /// Karta v skúške: 1. oddiel so `SKLENIK.TXT` a 2. oddiel (s kľúčom, keď je daný).
    fn karta(d: &Path, k: Option<&KlucKrabicky>) -> (PathBuf, PathBuf) {
        let (prvy, druhy) = (d.join("SKLENIK"), d.join("ORCHIDEA"));
        std::fs::create_dir_all(&prvy).unwrap();
        std::fs::write(prvy.join("SKLENIK.TXT"), "rezim=pouzivatel\n").unwrap();
        std::fs::create_dir_all(druhy.join("ORCHIDEA").join("HLASENIA")).unwrap();
        if let Some(k) = k {
            std::fs::write(druhy.join(Path::new(kluc::CESTA_NA_KARTE)), k.do_textu()).unwrap();
        }
        (prvy, druhy)
    }

    /// **H499:** správy krabičky, ktorej kľúč na počítači nie je, čakajú; `--kluc-krabicky` ho prevezme z karty (aj
    /// keď človek zadá 1. oddiel) a správy sa dočítajú. Vety neobsahujú kľúč, karta sa nezmení.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h499_kluc_z_karty_a_docitanie() {
        let d = docasny("kluc");
        let koren = d.join("RPI").join("ZBER_MERANI");
        let kl = kluc_skusky(2);
        let p = kl.pseudonym().to_string();
        let sprava = |n: u64, id: &str| hl::Prijata {
            id: id.into(),
            cas: 1_797_897_700,
            sprava: kl.zasifruj(&[n as u8; 16], n, "hlasenie=1\ndruh=kriticke\n").unwrap(),
        };
        hl::uloz_na_serveri(&koren, &[sprava(5, "a1"), sprava(4, "a2")]).unwrap();
        let v = kolo_pc(&koren).unwrap();
        assert!(v.nove == 0 && v.bez_kluca.contains(&p));
        assert!(stav_pc(&v).contains(&p) && stav_pc(&v).contains("--kluc-krabicky"), "{}", stav_pc(&v));
        // karta bez kľúča, neexistujúca cesta
        let (prvy, druhy) = karta(&d.join("bez"), None);
        for c in [&prvy, &druhy] {
            let e = prevezmi_kluc(c, &dalsie_korene_skusky(c), &koren).unwrap_err();
            assert!(e.contains("nie je"), "{e}");
        }
        assert!(prevezmi_kluc(&d.join("nic"), &[], &koren).is_err());
        // zadaný 1. oddiel – kľúč sa nájde na 2. oddiele
        let (prvy, druhy) = karta(&d.join("s"), Some(&kl));
        let na_karte = std::fs::read(druhy.join(Path::new(kluc::CESTA_NA_KARTE))).unwrap();
        let veta = prevezmi_kluc(&prvy, &dalsie_korene_skusky(&prvy), &koren).unwrap();
        assert!(veta.contains(&p) && veta.contains("uložený na tomto počítači"), "{veta}");
        let tajne = String::from_utf8_lossy(&na_karte)
            .lines()
            .find_map(|r| r.strip_prefix("kluc=").map(String::from));
        assert!(!veta.contains(&tajne.unwrap()[..8]));
        assert!(prevezmi_kluc(&druhy, &[], &koren).unwrap().contains("už na tomto počítači bol"));
        assert_eq!(std::fs::read(druhy.join(Path::new(kluc::CESTA_NA_KARTE))).unwrap(), na_karte);
        // viac kariet naraz – nehádať
        let (_, ina) = karta(&d.join("ina"), Some(&kluc_skusky(3)));
        assert!(prevezmi_kluc(&prvy, &[druhy.clone(), ina], &koren).unwrap_err().contains("viac kariet"));
        // správy sa dočítajú, nižšie číslo má jeden riadok v prehľade
        let v = kolo_pc(&koren).unwrap();
        assert_eq!((v.nove, v.kriticke, v.smeti, stav_pc(&v).as_str()), (2, 2, 0, ""));
        let r = riadky_prehladu(&v);
        assert!(r.len() == 1 && r[0].contains(&p) && r[0].contains(": 1 "), "{r:?}");
        assert!(riadky_prehladu(&kolo_pc(&koren).unwrap()).is_empty());
        // poškodený kľúč na karte – chyba
        let mut zly = na_karte.clone();
        let n = zly.len();
        zly[n - 30] ^= 1;
        std::fs::write(druhy.join(Path::new(kluc::CESTA_NA_KARTE)), &zly).unwrap();
        assert!(prevezmi_kluc(&druhy, &[], &koren).unwrap_err().contains("poškodený"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Susedné priečinky (v skúške aj vo Windows – [`dalsie_korene`] tam berie písmená diskov).
    fn dalsie_korene_skusky(zadany: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> =
            std::fs::read_dir(zadany.parent().unwrap()).unwrap().flatten().map(|e| e.path()).collect();
        v.retain(|p| p != zadany);
        if !cfg!(windows) {
            let mut w = dalsie_korene(zadany);
            v.sort();
            w.sort();
            assert_eq!(v, w);
        }
        v
    }
}
