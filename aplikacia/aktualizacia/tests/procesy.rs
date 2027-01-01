// SPDX-License-Identifier: Apache-2.0
//! **Celá aktualizácia so skutočnými procesmi** (Linux, Windows aj Wine), bez okna a bez siete. Táto skúška je zároveň
//! programom, strážcom aj inštalátorom: ktorým, to spozná podľa mena a parametrov. Verziu má program pripísanú na konci
//! svojho súboru, takže „nová verzia“ je naozaj iný súbor.

fn main() {
    #[cfg(any(windows, target_os = "linux"))]
    procesy::hlavny();
}

#[cfg(any(windows, target_os = "linux"))]
mod procesy {
    use orchidea_aktualizacia::motor::{Casy, Motor, Nastavenie, Odpoved, Zaciatok, zaciatok};
    use orchidea_aktualizacia::siet::{Cast, Zdroj};
    use orchidea_aktualizacia::sklad::Sklad;
    use orchidea_aktualizacia::strazca::{self, Ako, Miesta};
    use orchidea_aktualizacia::zaznam::{Faza, Vysledok, Zaznam};
    use orchidea_aktualizacia::{KOPIA, ODINSTALATOR, PARAMETER, PROGRAM, SKUSKA, Verzia};
    use orchidea_kryptografia::dvojpodpis::{SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce};
    use orchidea_media::json::{Json, rozober};
    use sklenik_korene::vydanie_windows::{self as vydanie, Vydanie};
    use std::fs;
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const DOM: &str = "ORCHIDEA_SKUSKA_DOM";
    const ZNAK: &str = "\nVERZIA=";

    fn dom() -> Option<PathBuf> {
        std::env::var_os(DOM).map(PathBuf::from)
    }

    /// Čas verzie z konca súboru.
    fn cas(exe: &Path) -> u64 {
        let mut f = fs::File::open(exe).unwrap();
        f.seek(SeekFrom::End(-32)).unwrap();
        let mut b = Vec::new();
        f.read_to_end(&mut b).unwrap();
        let t = String::from_utf8_lossy(&b).into_owned();
        t.rsplit_once(ZNAK).and_then(|c| c.1.parse().ok()).unwrap_or(0)
    }

    fn zapis_riadok(d: &Path, t: &str) {
        let mut f = fs::OpenOptions::new().create(true).append(true).open(d.join("dennik.txt")).unwrap();
        writeln!(f, "{t}").unwrap();
    }

    fn cakaj(co: &str, f: impl Fn() -> bool) {
        let od = Instant::now();
        while !f() {
            assert!(od.elapsed() < Duration::from_secs(60), "nedočkal som sa: {co}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    struct ZPriecinka(PathBuf);

    impl Zdroj for ZPriecinka {
        fn maly(&self, _: &str, subor: &str, _: usize) -> Result<Option<Vec<u8>>, String> {
            Ok(fs::read(self.0.join(subor)).ok())
        }
        fn velky(&self, _: &str, subor: &str, od: u64) -> Result<Cast, String> {
            let mut f = fs::File::open(self.0.join(subor)).map_err(|e| e.to_string())?;
            f.seek(SeekFrom::Start(od)).map_err(|e| e.to_string())?;
            Ok(Cast { od, telo: Box::new(f) })
        }
    }

    pub fn hlavny() {
        let exe = std::env::current_exe().unwrap();
        let meno = exe.file_name().unwrap().to_string_lossy().into_owned();
        let arg: Vec<String> = std::env::args().skip(1).collect();
        match (dom(), meno.as_str()) {
            (Some(d), "ORCHIDEA-instalator.exe") => instalator(&d, &exe, &arg),
            (Some(d), PROGRAM | KOPIA) => program(&d, &exe, &arg),
            _ => skusky(&exe),
        }
    }

    /// Ako skutočný: dostane `/S /UPDATE /D=<priečinok s medzerami>` a vymení program.
    fn instalator(d: &Path, exe: &Path, arg: &[String]) {
        let arg = arg.join(" ");
        let kam = PathBuf::from(arg.strip_prefix("/S /UPDATE /D=").unwrap());
        zapis_riadok(d, "instalator");
        let _ = fs::remove_file(kam.join(PROGRAM));
        fs::copy(exe, kam.join(PROGRAM)).unwrap();
    }

    fn program(d: &Path, exe: &Path, arg: &[String]) {
        let cas = cas(exe);
        let arg: Vec<&str> = arg.iter().map(String::as_str).collect();
        let miesta = Miesta {
            sklad: Sklad::novy(d.join("aktualizacia")),
            program: exe.parent().unwrap().into(),
            nastavenia: d.join("STAHOVAC"),
        };
        if let [PARAMETER, co] = arg[..] {
            if let Some(ako) = Ako::zo_slova(co) {
                return strazca::hlavny(ako, miesta, cas, &SKUSOBNE_KLUCE);
            }
        } else if zaciatok(&miesta.sklad.koren, exe, cas) == Zaciatok::Skonci {
            return zapis_riadok(d, "inštaluje sa, o chvíľu");
        }
        zapis_riadok(d, &format!("program {cas} {}", arg.join(" ")));
        if cas > 1000 && d.join("nova-nenabehne").exists() {
            std::process::exit(3);
        }
        if arg == [PARAMETER, SKUSKA] {
            return orchidea_aktualizacia::motor::potvrd(&miesta.sklad, cas);
        }
        let m = Motor::spusti(Nastavenie {
            koren: miesta.sklad.koren.clone(),
            exe: exe.into(),
            verzia: Verzia { cas, commit: "aaaaaaa" },
            kluce: &SKUSOBNE_KLUCE,
            zdroj: Box::new(ZPriecinka(d.join("vydania"))),
            ticho: Box::new(|_| true),
            udalost: Box::new(|_| {}),
            casy: Casy { po_spusteni: Duration::ZERO, ..Casy::default() },
        });
        m.zijem();
        let povedz = |t: &str| m.prikaz(&rozober(t.as_bytes()).unwrap());
        // človek: povel je súbor, po ktorom program skončí
        loop {
            for povel in ["nainstaluj", "vrat", "zavri"] {
                if fs::remove_file(d.join(povel)).is_err() {
                    continue;
                }
                if povel == "zavri" {
                    return m.pri_zavreti();
                }
                let od = Instant::now();
                loop {
                    match povedz(&format!(r#"{{"urob":"{povel}"}}"#)) {
                        Ok(Odpoved::Zavri) => return,
                        // ešte sa sťahuje
                        v if od.elapsed() > Duration::from_secs(40) => panic!("{povel}: {v:?}"),
                        _ => std::thread::sleep(Duration::from_millis(50)),
                    }
                }
            }
            if let Ok(Odpoved::Stav(j)) = povedz("{}") {
                let stav = j.kluc("stav").and_then(Json::text).unwrap_or_default();
                let _ = fs::write(d.join(format!("stav-{cas}")), stav);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    struct Dom(PathBuf);

    impl Dom {
        fn novy(ja: &Path, meno: &str) -> Dom {
            let d = std::env::temp_dir().join(format!("orchidea h507 {meno} {}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            for p in ["Program s medzerou", "STAHOVAC", "vydania"] {
                fs::create_dir_all(d.join(p)).unwrap();
            }
            let dom = Dom(d);
            let zaklad = fs::read(ja).unwrap();
            let verzia = |c: u64| [&zaklad[..], format!("{ZNAK}{c}").as_bytes()].concat();
            fs::copy(ja, dom.exe()).unwrap();
            fs::OpenOptions::new()
                .append(true)
                .open(dom.exe())
                .unwrap()
                .write_all(format!("{ZNAK}1000").as_bytes())
                .unwrap();
            fs::write(dom.exe().with_file_name(ODINSTALATOR), "u").unwrap();
            fs::write(dom.0.join("STAHOVAC/nastavenia.txt"), "moje").unwrap();
            let data = verzia(2000);
            let v = Vydanie::nove(false, "abc1234", 2000, 0, &data).unwrap();
            let t = TajneKluce::z_nahody(&SKUSOBNE_SEMENO);
            let vydania = dom.0.join("vydania");
            // spustiteľný súbor (Linux), inak ako stiahnutý
            fs::write(vydania.join(vydanie::instalator("abc1234")), data).unwrap();
            fs::write(vydania.join(vydanie::SUBOR), vydanie::podpis(&t, &v, &[1; 16]).unwrap()).unwrap();
            dom
        }

        fn exe(&self) -> PathBuf {
            self.0.join("Program s medzerou").join(PROGRAM)
        }

        /// Program žije ďalej sám, ako po dvojkliku.
        #[allow(clippy::zombie_processes)]
        fn otvor(&self) {
            let mut c = Command::new(self.exe());
            c.env(DOM, &self.0).stdin(Stdio::null()).spawn().unwrap();
        }

        fn povel(&self, t: &str) {
            fs::write(self.0.join(t), "").unwrap();
        }

        fn sklad(&self) -> Sklad {
            Sklad::novy(self.0.join("aktualizacia"))
        }

        fn zaznam(&self) -> Zaznam {
            Zaznam::nacitaj(&self.sklad().koren)
        }

        fn dennik(&self) -> Vec<String> {
            let t = fs::read_to_string(self.0.join("dennik.txt")).unwrap_or_default();
            t.lines().map(String::from).collect()
        }

        /// Počká, kým je denník takýto a strážca skončil.
        fn ocakavaj(&self, d: &[&str]) {
            let od = Instant::now();
            while self.dennik() != d || self.sklad().prebieha() {
                assert!(od.elapsed() < Duration::from_secs(90), "{:?}, čakal som {d:?}", self.dennik());
                std::thread::sleep(Duration::from_millis(100));
            }
        }

        fn stav(&self, verzia: u64, stav: &str) {
            cakaj(stav, || {
                fs::read_to_string(self.0.join(format!("stav-{verzia}"))).is_ok_and(|t| t == stav)
            });
        }
    }

    impl Drop for Dom {
        fn drop(&mut self) {
            self.povel("zavri");
            std::thread::sleep(Duration::from_millis(600));
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn skusky(ja: &Path) {
        // „Nainštalovať teraz“, potom si človek vráti predošlú a nová sa už neponúkne
        let d = Dom::novy(ja, "teraz");
        d.otvor();
        d.stav(1000, "pripravene");
        d.povel("nainstaluj");
        let mut cesta = vec!["program 1000 ", "instalator", "program 2000 --aktualizacia okno"];
        d.ocakavaj(&cesta);
        assert_eq!((cas(&d.exe()), d.zaznam().vysledok), (2000, Some(Vysledok::Aktualizovane)));
        d.stav(2000, "najnovsia");
        let _ = fs::remove_file(d.0.join("stav-1000"));
        d.povel("vrat");
        cesta.push("program 1000 --aktualizacia okno");
        d.ocakavaj(&cesta);
        d.stav(1000, "najnovsia");
        let z = d.zaznam();
        assert_eq!((cas(&d.exe()), z.zlyhane.as_slice()), (1000, &[2000][..]));
        assert_eq!(fs::read_to_string(d.0.join("STAHOVAC/nastavenia.txt")).unwrap(), "moje");
        println!("nainštalovať teraz a návrat človekom: v poriadku");
        drop(d);

        // po zavretí: skúška bez okna, okno sa neotvorí; prvé skutočné spustenie aktualizáciu uzavrie
        let d = Dom::novy(ja, "po zavreti");
        d.otvor();
        d.stav(1000, "pripravene");
        d.povel("zavri");
        let mut cesta = vec!["program 1000 ", "instalator", "program 2000 --aktualizacia skuska"];
        d.ocakavaj(&cesta);
        assert_eq!((cas(&d.exe()), d.zaznam().faza), (2000, Faza::PrveSpustenie));
        d.otvor();
        cesta.push("program 2000 ");
        d.ocakavaj(&cesta);
        cakaj("potvrdenie prvého spustenia", || d.zaznam().faza == Faza::Ziadna);
        println!("inštalácia po zavretí: v poriadku");
        drop(d);

        // nová verzia padne hneď po spustení
        let d = Dom::novy(ja, "navrat");
        d.povel("nova-nenabehne");
        d.otvor();
        d.stav(1000, "pripravene");
        let _ = fs::remove_file(d.0.join("stav-1000"));
        d.povel("nainstaluj");
        d.ocakavaj(&[
            "program 1000 ",
            "instalator",
            "program 2000 --aktualizacia okno",
            "program 1000 --aktualizacia okno",
        ]);
        d.stav(1000, "najnovsia");
        let z = d.zaznam();
        assert_eq!((cas(&d.exe()), z.vysledok), (1000, Some(Vysledok::Vratene)));
        assert_eq!(z.zlyhane, [2000]);
        println!("nová verzia nenabehla, návrat: v poriadku");
    }
}
