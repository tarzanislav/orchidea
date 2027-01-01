// SPDX-License-Identifier: Apache-2.0
//! Strážca nad vymysleným počítačom: inštalátor a programy sú len opísané, súbory sú skutočné.

use super::*;
use crate::sklad::skusky::{Docasny, vydanie as nove_vydanie};
use orchidea_kryptografia::dvojpodpis::{SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce};
use std::fs;

const STARY: &[u8] = b"program 1000";
const NOVY: &[u8] = b"program 2000";
const INSTALATOR: &[u8] = b"instalator 2000";

/// Čo urobí inštalátor.
#[derive(Clone, Copy, PartialEq)]
enum Inst {
    Vymeni,
    /// skončí bez chyby, ale program nevymení (súbor niekto držal)
    Nic,
    Chyba,
    /// výmenu nedokončí
    Napoly,
    Visi,
    NedaSaSpustit,
}

/// Čo urobí nová verzia.
#[derive(Clone, Copy, PartialEq)]
enum Nova {
    Zije,
    Padne,
    Visi,
    Zavrie,
    NedaSaSpustit,
}

struct Vymysleny {
    m: Miesta,
    inst: Inst,
    nova: Nova,
    drzany: bool,
    /// program sa po inštalácii nedá prepísať (drží ho antivírus)
    zamkni: bool,
    vypina: bool,
    /// čo sa spustilo
    dennik: Vec<String>,
}

struct Beziaci {
    kod: Option<i32>,
}

impl Beh for Beziaci {
    fn skoncil(&mut self) -> Option<i32> {
        self.kod
    }
    fn ukonci(&mut self) {
        self.kod = Some(-9);
    }
}

fn beh(kod: Option<i32>) -> Result<Box<dyn Beh>, String> {
    Ok(Box::new(Beziaci { kod }))
}

impl Pocitac for Vymysleny {
    fn spi(&mut self, _: Duration) {}
    fn vypina_sa(&self) -> bool {
        self.vypina
    }
    fn volny(&mut self, _: &Path) -> bool {
        !self.drzany
    }

    fn instaluj(&mut self, instalator: &Path, kam: &Path) -> Result<Box<dyn Beh>, String> {
        assert_eq!(fs::read(instalator).unwrap(), INSTALATOR, "spustí sa len overený súbor");
        assert_eq!(kam, self.m.program);
        #[cfg(windows)]
        assert!(fs::write(instalator, b"zly").is_err(), "počas inštalácie sa nedá vymeniť");
        self.dennik.push("instalator".into());
        match self.inst {
            Inst::Vymeni => fs::write(self.m.exe(), NOVY).unwrap(),
            Inst::Napoly => fs::write(self.m.exe(), b"prog").unwrap(),
            _ => {}
        }
        if self.zamkni {
            // kópia, ktorá sa nedá prečítať, má na návrat rovnaký účinok ako držaný program
            fs::rename(self.m.kopia(), self.m.kopia().with_extension("inde")).unwrap();
        }
        match self.inst {
            Inst::Vymeni | Inst::Nic => beh(Some(0)),
            Inst::Chyba | Inst::Napoly => beh(Some(2)),
            Inst::Visi => beh(None),
            Inst::NedaSaSpustit => Err("blokované".into()),
        }
    }

    fn spusti(&mut self, exe: &Path, arg: &[&str]) -> Result<Box<dyn Beh>, String> {
        assert_eq!((exe, arg[0]), (self.m.exe().as_path(), PARAMETER));
        let obsah = fs::read(exe).unwrap();
        self.dennik.push(format!("{} {}", String::from_utf8_lossy(&obsah), arg[1]));
        let zije = |cas: &str| fs::write(self.m.sklad.zije(), cas).unwrap();
        if obsah != NOVY {
            zije("1000\n");
            return beh(None);
        }
        // nová verzia v okne prepíše nastavenia po svojom
        if arg[1] == OKNO && self.nova != Nova::NedaSaSpustit {
            fs::write(self.m.nastavenia.join("nastavenia.txt"), "po novom").unwrap();
        }
        match self.nova {
            Nova::Zije => zije("2000\n"),
            Nova::NedaSaSpustit => return Err("poškodený".into()),
            _ => {}
        }
        match self.nova {
            Nova::Padne => beh(Some(1)),
            Nova::Zavrie => beh(Some(0)),
            _ => beh(None),
        }
    }
}

struct Dom {
    _d: Docasny,
    p: Vymysleny,
}

/// Podpis je drahý, všetky skúšky majú ten istý.
fn podpisane() -> &'static [u8] {
    static P: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    P.get_or_init(|| {
        let t = TajneKluce::z_nahody(&SKUSOBNE_SEMENO);
        vydanie::podpis(&t, &nove_vydanie(2000, INSTALATOR), &[1; 16]).unwrap().into_bytes()
    })
}

impl Dom {
    fn novy(inst: Inst, nova: Nova) -> Dom {
        let d = Docasny::novy();
        let m = Miesta {
            sklad: Sklad::novy(d.0.join("aktualizacia")),
            program: d.0.join("Program s medzerou"),
            nastavenia: d.0.join("STAHOVAC"),
        };
        for p in [&m.program, &m.nastavenia] {
            fs::create_dir_all(p).unwrap();
        }
        m.sklad.zaloz().unwrap();
        fs::write(m.exe(), STARY).unwrap();
        fs::write(m.nastavenia.join("nastavenia.txt"), "po starom").unwrap();
        fs::write(m.sklad.vydanie(), podpisane()).unwrap();
        fs::write(m.sklad.stahovane(), INSTALATOR).unwrap();
        m.sklad.prijmi_stiahnute().unwrap();
        let z = Zaznam {
            faza: Faza::Pripravene,
            ciel: 2000,
            najvyssi: 2000,
            predosla: Some(odloz_program(&m.exe(), 1000).unwrap()),
            ..Zaznam::default()
        };
        z.uloz(&m.sklad.koren).unwrap();
        let p = Vymysleny { m, inst, nova, drzany: false, zamkni: false, vypina: false, dennik: Vec::new() };
        Dom { _d: d, p }
    }

    fn urob(&mut self, ako: Ako) -> Result<Zaznam, String> {
        let m = self.p.m.clone();
        let mut s = Strazca { miesta: m.clone(), cas: 1000, kluce: &SKUSOBNE_KLUCE, pocitac: &mut self.p };
        let p = s.priprav(ako)?;
        s.vykonaj(ako, p);
        Ok(Zaznam::nacitaj(&m.sklad.koren))
    }

    fn exe(&self) -> Vec<u8> {
        fs::read(self.p.m.exe()).unwrap()
    }

    fn nastavenia(&self) -> String {
        fs::read_to_string(self.p.m.nastavenia.join("nastavenia.txt")).unwrap()
    }
}

#[test]
fn dobra_verzia() {
    let mut d = Dom::novy(Inst::Vymeni, Nova::Zije);
    let z = d.urob(Ako::Okno).unwrap();
    assert_eq!((d.exe().as_slice(), z.faza), (NOVY, Faza::Ziadna));
    assert_eq!(d.p.dennik, ["instalator", "program 2000 okno"]);
    assert_eq!(z.vysledok, Some(Vysledok::Aktualizovane));
    assert_eq!(d.nastavenia(), "po novom");
    assert_eq!(fs::read(d.p.m.kopia()).unwrap(), STARY, "predošlá verzia ostáva na návrat");
    assert!(!d.p.m.sklad.instalator().exists() && z.zlyhane.is_empty());
}

#[test]
fn po_zavreti_bez_okna() {
    let mut d = Dom::novy(Inst::Vymeni, Nova::Zije);
    let z = d.urob(Ako::Ticho).unwrap();
    assert_eq!(d.p.dennik, ["instalator", "program 2000 skuska"]);
    assert_eq!((z.faza, z.ciel, z.starty), (Faza::PrveSpustenie, 2000, 0));
    assert_eq!(d.nastavenia(), "po starom", "skúška bez okna sa nastavení nedotkne");

    // kto si program medzitým otvoril, dostane okno
    let mut d = Dom::novy(Inst::Vymeni, Nova::Zije);
    fs::write(d.p.m.sklad.ziadost(), "ano").unwrap();
    d.urob(Ako::Ticho).unwrap();
    assert_eq!(d.p.dennik.last().unwrap(), "program 2000 okno");
    assert!(!d.p.m.sklad.ziadost().exists());
}

#[test]
fn nova_nenabehne() {
    for nova in [Nova::Padne, Nova::Visi, Nova::NedaSaSpustit] {
        let mut d = Dom::novy(Inst::Vymeni, nova);
        let z = d.urob(Ako::Okno).unwrap();
        assert_eq!(d.exe(), STARY);
        assert_eq!((z.zlyhane.as_slice(), z.vysledok), (&[2000][..], Some(Vysledok::Vratene)));
        assert_eq!(d.p.dennik.last().unwrap(), "program 1000 okno", "človek má zasa otvorený program");
        // nastavenia spred novej verzie; čo zapísala ona, je odložené
        assert_eq!(d.nastavenia(), "po starom");
        let novsie = fs::read_to_string(d.p.m.sklad.nastavenia_novsie().join("nastavenia.txt")).unwrap();
        assert_eq!(novsie, if nova == Nova::NedaSaSpustit { "po starom" } else { "po novom" });
        // tá istá verzia sa už neponúkne
        fs::write(d.p.m.sklad.vydanie(), podpisane()).unwrap();
        assert!(d.urob(Ako::Okno).unwrap_err().contains("nenabehla"));
    }
    let mut d = Dom::novy(Inst::Vymeni, Nova::Padne);
    d.urob(Ako::Ticho).unwrap();
    assert_eq!(d.exe(), STARY);
    assert_eq!(d.p.dennik.len(), 2, "po zavretí sa pri návrate žiadne okno neotvorí");
}

#[test]
fn instalator_nevymenil() {
    for inst in [Inst::Nic, Inst::Chyba, Inst::Napoly, Inst::Visi, Inst::NedaSaSpustit] {
        let mut d = Dom::novy(inst, Nova::Zije);
        for pokus in 1..=POKUSOV {
            let z = d.urob(Ako::Okno).unwrap();
            assert_eq!((d.exe().as_slice(), z.vysledok), (STARY, Some(Vysledok::Nepodarilo)));
            assert_eq!(d.p.dennik.last().unwrap(), "program 1000 okno");
            let koniec = pokus == POKUSOV;
            assert_eq!(z.faza, if koniec { Faza::Ziadna } else { Faza::Pripravene });
            assert_eq!(z.odklad.is_some_and(|o| o.0 == 2000), koniec);
            assert!(z.zlyhane.is_empty(), "za počítač verzia nemôže, natrvalo sa nezakáže");
        }
        assert!(d.urob(Ako::Okno).is_err());
        assert_eq!(d.nastavenia(), "po starom");
    }
}

#[test]
fn zavrete_pred_potvrdenim() {
    let mut d = Dom::novy(Inst::Vymeni, Nova::Zavrie);
    let z = d.urob(Ako::Okno).unwrap();
    assert_eq!((d.exe().as_slice(), z.faza, z.ciel), (NOVY, Faza::PrveSpustenie, 2000));
    // pri skúške bez okna nemá kto zavrieť: skončila sama a nič nepotvrdila
    let mut d = Dom::novy(Inst::Vymeni, Nova::Zavrie);
    assert_eq!(d.urob(Ako::Ticho).unwrap().vysledok, Some(Vysledok::Vratene));
}

#[test]
fn nevhodna_chvila() {
    let mut d = Dom::novy(Inst::Vymeni, Nova::Zije);
    d.p.drzany = true;
    let z = d.urob(Ako::Okno).unwrap();
    assert_eq!((z.faza, z.pokusy), (Faza::Pripravene, 0));
    assert_eq!(d.p.dennik, ["program 1000 okno"], "program sa vráti, inštalátor sa nespustí");
    d.p.dennik.clear();
    (d.p.drzany, d.p.vypina) = (false, true);
    d.urob(Ako::Ticho).unwrap();
    assert!(d.p.dennik.is_empty(), "počas vypínania počítača nič");
    // kópia nastavení sa nepodarila: bez nej sa neinštaluje
    d.p.vypina = false;
    fs::create_dir_all(&d.p.m.sklad.koren).unwrap();
    fs::write(d.p.m.sklad.nastavenia().with_extension("nova"), "prekáža").unwrap();
    for _ in 0..POKUSOV + 2 {
        let z = d.urob(Ako::Ticho).unwrap();
        assert_eq!((z.faza, z.pokusy, z.odklad), (Faza::Pripravene, 0, None), "taký pokus sa neráta");
    }
    assert!(d.p.dennik.is_empty() && d.exe() == STARY);
}

/// Predošlá verzia sa nedala vrátiť: nepredstiera sa to, skúsi sa to pri ďalšom spustení.
#[test]
fn navrat_sa_nepodaril() {
    let mut d = Dom::novy(Inst::Vymeni, Nova::Padne);
    d.p.zamkni = true;
    let mut z = d.urob(Ako::Okno).unwrap();
    assert_eq!((d.exe().as_slice(), z.vysledok), (NOVY, Some(Vysledok::Nevratene)));
    assert_eq!(d.nastavenia(), "po novom", "staré nastavenia patria k starej verzii");
    assert_eq!(z.zlyhane, [2000]);
    assert_eq!(z.pri_spusteni(2000), crate::zaznam::PriSpusteni::Vrat);
    fs::rename(d.p.m.kopia().with_extension("inde"), d.p.m.kopia()).unwrap();
    let z = d.urob(Ako::VratSam).unwrap();
    assert_eq!((d.exe().as_slice(), z.vysledok, z.faza), (STARY, Some(Vysledok::Vratene), Faza::Ziadna));
    assert_eq!(d.nastavenia(), "po starom");
}

#[test]
fn odmietne_co_nesedi() {
    let odmietne = |uprav: &dyn Fn(&Miesta), preco: &str| {
        let mut d = Dom::novy(Inst::Vymeni, Nova::Zije);
        uprav(&d.p.m);
        let e = d.urob(Ako::Okno).unwrap_err();
        assert!(e.contains(preco), "{e}");
        assert!(d.p.dennik.is_empty() && d.exe() == STARY);
    };
    odmietne(&|m| fs::write(m.sklad.instalator(), b"instalator 2001").unwrap(), "nesedí");
    odmietne(&|m| fs::write(m.sklad.instalator().with_file_name("dwmapi.dll"), b"x").unwrap(), "cudzí");
    odmietne(&|m| m.sklad.zahod(), "chýba");
    odmietne(
        &|m| {
            let mut b = podpisane().to_vec();
            b[40] ^= 1;
            fs::write(m.sklad.vydanie(), b).unwrap();
        },
        "podpis",
    );
    // podstrčená kópia programu
    odmietne(&|m| fs::write(m.kopia(), b"iny").unwrap(), "predošlá");
    // už prijatá novšia verzia
    odmietne(
        &|m| {
            let mut z = Zaznam::nacitaj(&m.sklad.koren);
            z.najvyssi = 2001;
            z.uloz(&m.sklad.koren).unwrap();
        },
        "staršia",
    );
}

#[test]
fn clovek_sa_vrati() {
    let mut d = Dom::novy(Inst::Vymeni, Nova::Zije);
    let mut z = d.urob(Ako::Okno).unwrap();
    d.p.dennik.clear();
    z.ciel = 2000;
    z.uloz(&d.p.m.sklad.koren).unwrap();
    let z = d.urob(Ako::Vrat).unwrap();
    assert_eq!((d.exe().as_slice(), z.zlyhane.as_slice()), (STARY, &[2000][..]));
    assert_eq!((z.vysledok, z.faza), (Some(Vysledok::VrateneClovekom), Faza::Ziadna));
    assert_eq!(d.p.dennik, ["program 1000 okno"]);
    assert_eq!(d.nastavenia(), "po novom", "čo si človek zmenil, ostáva");
    assert!(d.p.m.sklad.nastavenia().join("nastavenia.txt").exists());

    // opakovane nenabehla po skúške bez okna: vrátia sa aj nastavenia
    let mut d = Dom::novy(Inst::Vymeni, Nova::Zije);
    d.urob(Ako::Ticho).unwrap();
    fs::write(d.p.m.nastavenia.join("nastavenia.txt"), "pokazené").unwrap();
    let z = d.urob(Ako::VratSam).unwrap();
    assert_eq!((d.nastavenia().as_str(), z.vysledok), ("po starom", Some(Vysledok::Vratene)));
}

#[test]
fn slova_a_parametre() {
    for (t, a) in AKO {
        assert_eq!((Ako::zo_slova(t), a.slovo()), (Some(a), t));
    }
    assert_eq!(Ako::zo_slova("skuska"), None);
    let p = parametre(Path::new(r"C:\Users\Jana Nová\AppData\Local\ORCHIDEA"));
    assert_eq!(p[2], r"/D=C:\Users\Jana Nová\AppData\Local\ORCHIDEA");
}
