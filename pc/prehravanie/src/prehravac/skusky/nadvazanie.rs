// SPDX-License-Identifier: Apache-2.0
//! Skladby bez medzery cez celú cestu: súbor, dekodér, úprava zvuku, výstup a stav pre program. Výstup je náhradný,
//! ale pamätá si každú vzorku aj čas, kedy zaznela.

use super::super::nadvazanie::{Hudba, Nasledujuca};
use super::*;
use lyra_ladenie::hudba::{Odhad, ZvukHudby};
use orchidea_media::PametovyZdroj;
use orchidea_media::limity::Limity;
use orchidea_media::znacky::Znacky;
use std::f64::consts::{PI, TAU};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// Jeden otvorený prúd: čo do neho prišlo a kedy hral.
struct Nahravka {
    teraz: Rc<Cell<i64>>,
    hz: u32,
    data: Vec<[f64; 2]>,
    zahranych: f64,
    naposledy: i64,
    bezi: bool,
    /// koľko vzoriek v ňom ostalo nezahraných, keď sa zavrel
    zavrety_s: usize,
    podteceni: u32,
    pauz: u32,
    zahodeni: u32,
    hlasitost: f32,
    /// kedy zaznela prvá vzorka a kedy dohrala posledná
    od: Option<i64>,
    po: i64,
}

impl Nahravka {
    fn obnov(&mut self) {
        let t = self.teraz.get();
        if self.bezi && t > self.naposledy {
            self.od.get_or_insert(self.naposledy);
            let pribudlo = (t - self.naposledy) as f64 * f64::from(self.hz) / S as f64;
            let zostava = self.data.len() as f64 - self.zahranych;
            if zostava > 0.0 {
                self.po = t.min(self.naposledy + (zostava * S as f64 / f64::from(self.hz)) as i64);
            }
            self.zahranych += pribudlo.min(zostava);
        }
        self.naposledy = self.naposledy.max(t);
    }
}

type Nahravky = Rc<RefCell<Vec<Rc<RefCell<Nahravka>>>>>;

struct Vystup(Rc<RefCell<Nahravka>>);

impl Prud for Vystup {
    fn zapis_hdmi(&mut self, z: &ZvukHdmi, od: usize) -> Result<usize, ChybaZvuku> {
        let mut k = self.0.borrow_mut();
        k.obnov();
        let plne = k.data.len() - k.zahranych as usize;
        let n = (z.ramcov - od).min(k.hz as usize / 2 - plne);
        k.podteceni += u32::from(n > 0 && k.bezi && plne == 0);
        assert_eq!(z.data.len(), z.ramcov * 8, "hudba ide v 32 bitoch");
        let x = |b: &[u8]| f64::from(i32::from_le_bytes(b.try_into().unwrap())) / 2f64.powi(31);
        k.data.extend(z.data[od * 8..(od + n) * 8].chunks(8).map(|r| [x(&r[..4]), x(&r[4..])]));
        Ok(n)
    }
    fn rozbehni(&mut self) -> Result<(), ChybaZvuku> {
        let mut k = self.0.borrow_mut();
        assert!(!k.bezi);
        // zariadenie sa rozbieha ako vo Windows
        (k.bezi, k.naposledy) = (true, k.teraz.get() + 12 * MS);
        Ok(())
    }
    fn cakanie(&self) -> Result<Duration, ChybaZvuku> {
        let mut k = self.0.borrow_mut();
        k.obnov();
        let navyse = k.data.len() as i64 - k.zahranych as i64 - i64::from(k.hz) / 4;
        Ok(za(navyse * S / i64::from(k.hz)))
    }
    fn meranie(&self) -> Result<MeranieZvuku, ChybaZvuku> {
        let mut k = self.0.borrow_mut();
        k.obnov();
        Ok(MeranieZvuku {
            odovzdanych_ramcov: k.data.len() as u64,
            oneskorenie_ramcov: (k.data.len() - k.zahranych as usize) as u64,
            monotonny_ns: k.teraz.get(),
        })
    }
    fn pauza(&mut self, ano: bool) -> Result<(), ChybaZvuku> {
        let mut k = self.0.borrow_mut();
        k.obnov();
        k.pauz += u32::from(ano);
        k.bezi = !ano && !k.data.is_empty();
        k.naposledy = k.teraz.get();
        Ok(())
    }
    fn zahod(&mut self) -> Result<(), ChybaZvuku> {
        let mut k = self.0.borrow_mut();
        k.obnov();
        // čo nezaznelo, akoby nebolo; už zahrané ostane na kontrolu v novom prúde
        let zahrane = k.zahranych as usize;
        k.data.truncate(zahrane);
        (k.bezi, k.zahodeni) = (false, k.zahodeni + 1);
        let novy = Nahravka { data: Vec::new(), zahranych: 0.0, od: None, ..nahravka(&k.teraz, k.hz) };
        let stary = std::mem::replace(&mut *k, novy);
        STARE.with_borrow_mut(|s| s.push(stary.data));
        k.zahodeni = stary.zahodeni;
        Ok(())
    }
    fn podteceni(&self) -> u32 {
        self.0.borrow().podteceni
    }
    fn hlasitost(&mut self, h: f32) -> Result<(), ChybaZvuku> {
        self.0.borrow_mut().hlasitost = h;
        Ok(())
    }
}

impl Drop for Vystup {
    fn drop(&mut self) {
        let mut k = self.0.borrow_mut();
        k.obnov();
        k.zavrety_s = k.data.len() - k.zahranych as usize;
    }
}

thread_local! {
    /// čo zaznelo pred každým posunom
    static STARE: RefCell<Vec<Vec<[f64; 2]>>> = const { RefCell::new(Vec::new()) };
}

fn nahravka(teraz: &Rc<Cell<i64>>, hz: u32) -> Nahravka {
    Nahravka {
        teraz: teraz.clone(),
        hz,
        data: Vec::new(),
        zahranych: 0.0,
        naposledy: 0,
        bezi: false,
        zavrety_s: 0,
        podteceni: 0,
        pauz: 0,
        zahodeni: 0,
        hlasitost: 0.0,
        od: None,
        po: 0,
    }
}

struct Karty(Rc<Cell<i64>>, Nahravky);

impl Zvukovka for Karty {
    fn najdi(&mut self) -> Result<SchopnostiHdmi, ChybaZvuku> {
        Ok(SchopnostiHdmi {
            formaty: vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le],
            max_kanalov: 2,
            max_bitov: 24,
            ..SchopnostiHdmi::default()
        })
    }
    fn otvor(&mut self, n: &NastavenieHdmi) -> Result<Box<dyn Prud>, ChybaZvuku> {
        let k = Rc::new(RefCell::new(nahravka(&self.0, n.frekvencia)));
        self.1.borrow_mut().push(k.clone());
        Ok(Box::new(Vystup(k)))
    }
    fn zmenila_sa(&self) -> bool {
        false
    }
}

/// Súvislý tón v PCM: ľavý sínus, pravý kosínus, od vzorky `od`.
#[derive(Debug)]
struct Ton {
    stopy: Vec<Stopa>,
    hz: f64,
    od: i64,
    n: i64,
    teraz: i64,
    /// koľkokrát vyšší tón než [`TON_HZ`]
    krat: f64,
    znacky: Option<Znacky>,
}

const TON_HZ: f64 = 441.7;

impl Kontajner for Ton {
    fn format(&self) -> FormatKontajnera {
        FormatKontajnera::Flac
    }
    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }
    fn trvanie_ns(&self) -> Option<i64> {
        Some((self.n as f64 * 1e9 / self.hz) as i64)
    }
    fn znacky(&self) -> Option<&Znacky> {
        self.znacky.as_ref()
    }
    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        let n = (self.n - self.teraz).min(4_096);
        if n == 0 {
            return Ok(None);
        }
        let uhol = |i: i64| TAU * TON_HZ * self.krat * (self.od + self.teraz + i) as f64 / self.hz;
        let v = |x: f64| ((x * 12_000.0).round() as i16).to_le_bytes();
        let data = (0..n).flat_map(|i| [v(uhol(i).sin()), v(uhol(i).cos())]).flatten().collect();
        let pts = Some(self.teraz);
        self.teraz += n;
        Ok(Some(Paket { data, pts, klucovy: true, ..Paket::default() }))
    }
    fn posun(&mut self, ciel: i64, _: Posun) -> Vysledok<i64> {
        self.teraz = ((ciel as f64 * self.hz / 1e9) as i64 / 4_096 * 4_096).min(self.n);
        Ok((self.teraz as f64 * 1e9 / self.hz) as i64)
    }
}

fn ton(hz: u32, od: i64, n: i64) -> Zdroj {
    vyska(1.0, hz, od, n)
}

fn vyssi(krat: f64, n: i64) -> Zdroj {
    vyska(krat, 44_100, 0, n)
}

fn vyska(krat: f64, hz: u32, od: i64, n: i64) -> Zdroj {
    so_znackami(krat, hz, od, n, None)
}

fn so_znackami(krat: f64, hz: u32, od: i64, n: i64, znacky: Option<Znacky>) -> Zdroj {
    Box::new(move |_| {
        let pcm = PopisPcm {
            bitov: 16,
            bajtov: 2,
            poradie: PoradieBajtov::MaloKoncove,
            cislo: CisloPcm::SoZnamienkom,
        };
        let mut z = Stopa::nova(1, Kodek::Pcm(pcm), Zlomok::novy(1, u64::from(hz)).unwrap());
        let rozlozenie = RozlozenieKanalov::STEREO;
        z.zvuk = Some(ParametreZvuku { frekvencia: hz, kanalov: 2, rozlozenie, bitov: Some(16) });
        let znacky = znacky.clone();
        Ok(Box::new(Ton { stopy: vec![z], hz: f64::from(hz), od, n, teraz: 0, krat, znacky }))
    })
}

fn subor(d: &'static [u8]) -> Zdroj {
    Box::new(move |_| {
        orchidea_media::otvor(PametovyZdroj::novy(d.to_vec()), Limity::default())
            .map_err(|e| e.to_string().into())
    })
}

/// Rad skladieb namiesto programu.
struct Hranie {
    s: Slucka<Hned, Zapis>,
    teraz: Rc<Cell<i64>>,
    nahravky: Nahravky,
    dalsie: VecDeque<Zdroj>,
    vypytane: u32,
    cislo: u64,
    /// zvyšuje sa pri zmene radu; pripravené platí, len keď sa nezmenilo
    verzia: Arc<AtomicU32>,
    /// odpovedať na žiadosť až po takomto čase
    odpoved_za: i64,
    odpovedat_o: Option<i64>,
    /// kedy a s akou polohou sa stav prepol na ďalšiu skladbu
    prepnute: Vec<(i64, i64)>,
    krokov: u32,
}

const NIC: ZvukHudby = ZvukHudby { vyrovnat: false, ladenie: false };

impl Hranie {
    fn nove(zvuk: ZvukHudby, mut skladby: Vec<Zdroj>) -> Self {
        STARE.with_borrow_mut(Vec::clear);
        let teraz = Rc::new(Cell::new(100 * S));
        let nahravky = Nahravky::default();
        let mut s = Slucka::nova(
            skladby.remove(0),
            Box::new(Karty(teraz.clone(), nahravky.clone())),
            Box::new(|_, _| Err("hudba nemá obraz".into())),
            Zapis::default(),
            VolbyPrehravania::default(),
        );
        s.nastav_hudbu(Hudba { zvuk, cislo: 1, nadvazuje: true, ..Hudba::default() });
        s.zacni(0, teraz.get());
        Self {
            s,
            teraz,
            nahravky,
            dalsie: skladby.into(),
            vypytane: 0,
            cislo: 1,
            verzia: Arc::default(),
            odpoved_za: 0,
            odpovedat_o: None,
            prepnute: Vec::new(),
            krokov: 0,
        }
    }

    fn odpovedz(&mut self) {
        self.cislo += 1;
        let (v, moja) = (self.verzia.clone(), self.verzia.load(Ordering::SeqCst));
        let n = self.dalsie.pop_front().map(|z| Nasledujuca {
            cislo: self.cislo,
            zdroj: Arc::new(Mutex::new(z)),
            plati: Arc::new(move || v.load(Ordering::SeqCst) == moja),
            album: true,
        });
        self.s.dalsia(n);
    }

    fn bez(&mut self, ns: i64) {
        let koniec = self.teraz.get() + ns;
        while self.teraz.get() < koniec {
            let t = self.teraz.get();
            let predtym = self.s.stav(t);
            let c = self.s.krok(t, None);
            self.krokov += 1;
            let stav = self.s.stav(t);
            if stav.dielo != predtym.dielo {
                self.prepnute.push((t, stav.poloha_ns));
            }
            if stav.faza == Faza::Skoncene {
                self.teraz.set(koniec);
                return;
            }
            if stav.ziadost_dalsej != self.vypytane {
                self.vypytane = stav.ziadost_dalsej;
                self.odpovedat_o = Some(t + self.odpoved_za);
            }
            if self.odpovedat_o.is_some_and(|o| t >= o) {
                self.odpovedat_o = None;
                self.odpovedz();
                continue;
            }
            let spat = c.najviac.map_or(koniec - t, |d| d.as_nanos() as i64);
            let spat = self.odpovedat_o.map_or(spat, |o| spat.min(o - t));
            self.teraz.set((t + spat.max(MS / 2)).min(koniec));
        }
    }

    /// Rad sa zmenil: čo je pripravené, už neplatí, a na rade je `dalsia`.
    fn zmen_rad(&mut self, dalsia: Zdroj) {
        self.verzia.fetch_add(1, Ordering::SeqCst);
        self.dalsie.push_front(dalsia);
        self.s.dalsia_znova(self.teraz.get());
    }

    fn stav(&self) -> Stav {
        self.s.stav(self.teraz.get())
    }

    /// Vzorky, ktoré sú v prúde `i`.
    fn data(&self, i: usize) -> Vec<[f64; 2]> {
        self.nahravky.borrow()[i].borrow().data.clone()
    }

    fn prudov(&self) -> usize {
        self.nahravky.borrow().len()
    }

    fn podteceni(&self) -> u32 {
        self.nahravky.borrow().iter().map(|n| n.borrow().podteceni).sum()
    }
}

/// Najväčšia odchýlka fázy od súvislého tónu; `f` = jeho výška.
fn odchylka(v: &[[f64; 2]], f: f64, hz: f64) -> f64 {
    let krok = TAU * f / hz;
    let zaciatok = v[0][0].atan2(v[0][1]);
    let odchylka = |(i, [l, p]): (usize, &[f64; 2])| {
        ((l.atan2(*p) - zaciatok - krok * i as f64 + PI).rem_euclid(TAU) - PI).abs()
    };
    v.iter().enumerate().map(odchylka).fold(0.0, f64::max)
}

const HZ44: f64 = 44_100.0;

/// Tri skladby jedného tónu: jeden výstup, presný počet vzoriek a fáza bez skoku. Názov sa prepne, až keď ďalšia zaznie.
#[test]
fn jeden_ton_v_troch_skladbach() {
    // 432 Hz mení výšku, to má vlastnú skúšku
    for zvuk in [NIC, ZvukHudby { vyrovnat: true, ladenie: false }] {
        let dlzky = [20 * 44_100 + 77, 3 * 44_100 + 1_234, 10 * 44_100];
        let zdroje =
            [0, dlzky[0], dlzky[0] + dlzky[1]].into_iter().zip(dlzky).map(|(od, n)| ton(44_100, od, n));
        let mut x = Hranie::nove(zvuk, zdroje.collect());
        x.bez(S);
        x.krokov = 0;
        x.bez(3 * S);
        assert!(x.krokov <= 15, "za sekundu sa zobudí najviac päťkrát: {}", x.krokov);
        assert_eq!((x.vypytane, x.stav().dielo), (0, 1), "ďalšia sa pripravuje až pred koncom");
        x.bez(40 * S);
        assert_eq!(x.stav().faza, Faza::Skoncene);
        assert_eq!((x.prudov(), x.podteceni()), (1, 0));
        let v = x.data(0);
        assert_eq!(v.len() as i64, dlzky.iter().sum::<i64>(), "{zvuk:?}: nič nechýba ani nepribudlo");
        let o = odchylka(&v, TON_HZ, HZ44);
        println!("{zvuk:?}: medzera 0 vzoriek, najväčšia odchýlka fázy {o:.5} rad");
        assert!(o < 0.001, "{zvuk:?}: {o}");
        // prepnutie: nikdy skôr, než prvá vzorka ďalšej zaznie, a najneskôr o dve stotiny
        let od = x.nahravky.borrow()[0].borrow().od.unwrap();
        for ((kedy, poloha), ramcov) in x.prepnute.iter().zip([dlzky[0], dlzky[0] + dlzky[1]]) {
            let zaznela = od + (ramcov as f64 * 1e9 / HZ44) as i64;
            let neskor = kedy - zaznela;
            println!(
                "  stav sa prepol {:.2} ms po hranici, poloha {:.2} ms",
                neskor as f64 / 1e6,
                *poloha as f64 / 1e6
            );
            assert!((0..20 * MS).contains(&neskor), "{neskor}");
            assert!((poloha - neskor).abs() < MS);
        }
        assert_eq!(x.prepnute.len(), 2);
    }
}

/// Skutočné formáty celou cestou. Kodéry kraj súboru mierne skreslia, vzoriek však musí byť presne toľko, koľko do nich
/// vošlo; na to dohliada aj `media/tests/bez_medzery.rs`.
#[test]
fn skutocne_formaty() {
    macro_rules! dvojica {
        ($f:literal) => {
            [
                include_bytes!(concat!("../../../../../media/tests/data/spoj/ton-a.", $f)).as_slice(),
                include_bytes!(concat!("../../../../../media/tests/data/spoj/ton-b.", $f)).as_slice(),
            ]
        };
    }
    let dlzka44 = 35_077 + 37_011;
    for (meno, d, hz, spolu, najviac) in [
        ("FLAC", dvojica!("flac"), HZ44, dlzka44, 0.001),
        ("MP3", dvojica!("mp3"), HZ44, dlzka44, 0.2),
        ("M4A", dvojica!("m4a"), HZ44, dlzka44, 0.3),
        ("Opus", dvojica!("opus"), 48_000.0, 38_077 + 40_011, 0.2),
    ] {
        let zvuk = ZvukHudby { vyrovnat: true, ladenie: false };
        let mut x = Hranie::nove(zvuk, d.into_iter().map(subor).collect());
        x.bez(5 * S);
        let v = x.data(0);
        assert_eq!((x.prudov(), x.podteceni(), x.prepnute.len()), (1, 0, 1), "{meno}");
        let o = odchylka(&v[2_000..v.len() - 2_000], TON_HZ, hz);
        println!("{meno}: navyše {} vzoriek, odchýlka fázy {o:.4} rad", v.len() as i64 - spolu);
        assert_eq!(v.len() as i64, spolu, "{meno}");
        assert!(o < najviac, "{meno}: {o}");
    }
    // rôzne formáty s rovnakou frekvenciou nadväzujú tiež
    let zmes = [dvojica!("flac")[0], dvojica!("mp3")[1]].map(subor);
    let mut x = Hranie::nove(NIC, zmes.into());
    x.bez(5 * S);
    assert_eq!((x.prudov(), x.data(0).len() as i64), (1, dlzka44));
}

/// Ladenie 432 Hz pokračuje cez hranicu: vokodér nezačína odznova a zvuk nikde nestíchne.
#[test]
fn ladenie_cez_hranicu() {
    let n = 5 * 44_100 + 321;
    let mut x = Hranie::nove(
        ZvukHudby { vyrovnat: false, ladenie: true },
        vec![ton(44_100, 0, n), ton(44_100, n, n)],
    );
    x.bez(12 * S);
    assert_eq!((x.stav().faza, x.prudov(), x.podteceni()), (Faza::Skoncene, 1, 0));
    let v = x.data(0);
    assert_eq!(v.len() as i64, 2 * n);
    let stred = &v[10_000..v.len() - 10_000];
    let o = odchylka(stred, TON_HZ * 54.0 / 55.0, HZ44);
    let sila =
        stred.iter().map(|[l, p]| l.hypot(*p)).fold((f64::MAX, 0.0f64), |a, s| (a.0.min(s), a.1.max(s)));
    println!("432 Hz: odchýlka fázy {o:.3} rad, sila {:.3} až {:.3}", sila.0, sila.1);
    assert!(o < 0.3 && sila.0 > 0.33 && sila.1 < 0.40, "{o} {sila:?}");
    // začiatok nečaká, kým sa vokodér naplní, a stav sa prepol na hranici
    assert!(v[1_500..3_000].iter().any(|[l, p]| l.hypot(*p) > 0.3));
    let zaznela = x.nahravky.borrow()[0].borrow().od.unwrap() + (n as f64 * 1e9 / HZ44) as i64;
    assert!((0..20 * MS).contains(&(x.prepnute[0].0 - zaznela)), "{}", x.prepnute[0].0 - zaznela);
}

/// Čo zaznelo: všetko, čo sa zahodilo až po zahraní, a potom posledný prúd.
fn zaznelo(x: &Hranie) -> Vec<[f64; 2]> {
    let mut v = STARE.with_borrow(|s| s.concat());
    v.extend(x.data(x.prudov() - 1));
    v
}

/// Koľko vzoriek patrí tónu `f`; ostatné skúšobné tóny sú inde.
fn vzoriek_tonu(v: &[[f64; 2]], f: f64) -> usize {
    let krok = TAU * f / HZ44;
    let patri = |w: &&[[f64; 2]]| {
        let d = w[1][0].atan2(w[1][1]) - w[0][0].atan2(w[0][1]) - krok;
        ((d + PI).rem_euclid(TAU) - PI).abs() < 0.01
    };
    v.windows(2).filter(patri).count()
}

/// Rad sa zmení po príprave aj vo chvíli, keď je stará skladba už v zásobníku: nezaznie z nej ani vzorka.
#[test]
fn zmena_radu_nepusti_staru() {
    let n = 20 * 44_100;
    for pred_koncom in [8 * S, 300 * MS, 60 * MS] {
        let mut x = Hranie::nove(NIC, vec![ton(44_100, 0, n), vyssi(2.0, n)]);
        x.bez(20 * S + 12 * MS - pred_koncom);
        assert_eq!((x.vypytane, x.cislo), (1, 2), "je pripravená");
        x.zmen_rad(vyssi(3.0, n));
        x.bez(pred_koncom + 5 * S);
        assert_eq!(x.stav().dielo, 3, "{pred_koncom}: hrá nová");
        let v = zaznelo(&x);
        assert_eq!(vzoriek_tonu(&v, 2.0 * TON_HZ), 0, "{pred_koncom}: stará nezaznela");
        assert!(vzoriek_tonu(&v, 3.0 * TON_HZ) > 4 * 44_100);
        let prva = vzoriek_tonu(&v, TON_HZ) as i64;
        assert!((prva - n).abs() < 200, "{pred_koncom}: z prvej zaznelo {prva} z {n}");
        assert_eq!(x.podteceni(), 0);
    }
}

/// Rad sa zmenil, ale na rade je tá istá skladba: pripravená ostane.
#[test]
fn zmena_radu_inde_nic_nezahodi() {
    let n = 20 * 44_100;
    let mut x = Hranie::nove(NIC, vec![ton(44_100, 0, n), ton(44_100, n, n)]);
    x.bez(10 * S);
    x.s.dalsia_znova(x.teraz.get());
    x.bez(35 * S);
    assert_eq!((x.vypytane, x.prudov()), (2, 1), "druhá žiadosť je až pred koncom druhej skladby");
    assert!(odchylka(&x.data(0), TON_HZ, HZ44) < 0.001);
}

#[test]
fn casovac_zrusi_dalsiu() {
    let n = 20 * 44_100;
    for pred_koncom in [8 * S, 200 * MS] {
        let mut x = Hranie::nove(NIC, vec![ton(44_100, 0, n), vyssi(2.0, n)]);
        x.bez(20 * S + 12 * MS - pred_koncom);
        x.s.bez_dalsej(x.teraz.get());
        x.bez(pred_koncom + 2 * S);
        assert_eq!((x.stav().faza, x.stav().dielo), (Faza::Skoncene, 1));
        let v = zaznelo(&x);
        assert_eq!(vzoriek_tonu(&v, 2.0 * TON_HZ), 0);
        assert!((v.len() as i64 - n).abs() < 200, "{}", v.len());
    }
}

/// Iná frekvencia: nový výstup je pripravený vopred, takže medzera je len jeho rozbeh.
#[test]
fn ina_frekvencia() {
    let (n1, n2) = (5 * 44_100 + 100, 4 * 48_000);
    for zvuk in [NIC, ZvukHudby { vyrovnat: true, ladenie: true }] {
        let mut x = Hranie::nove(zvuk, vec![ton(44_100, 0, n1), ton(48_000, 0, n2)]);
        x.bez(12 * S);
        assert_eq!((x.stav().faza, x.prudov()), (Faza::Skoncene, 2));
        let k = x.nahravky.borrow();
        let (a, b) = (k[0].borrow(), k[1].borrow());
        assert_eq!((a.data.len() as i64, b.data.len() as i64), (n1, n2));
        let medzera = b.od.unwrap() - a.po;
        println!("{zvuk:?}: 44,1 → 48 kHz, medzera {:.1} ms", medzera as f64 / 1e6);
        assert!((0..15 * MS).contains(&medzera), "{medzera}");
        assert_eq!((b.hlasitost, a.podteceni + b.podteceni, a.zavrety_s), (1.0, 0, 0));
        assert!(b.data[..4_800].iter().any(|[l, p]| l.hypot(*p) > 0.1), "začína sa hneď zvukom");
    }
}

/// Program odpovie neskoro, ale ešte pred koncom: na spoji to nepočuť. Celkom neskoro: skončí a ďalej rozhodne on.
#[test]
fn neskora_odpoved() {
    let n = 3 * 44_100;
    for zvuk in [NIC, ZvukHudby { vyrovnat: true, ladenie: false }] {
        for (za, nadviaze) in [(2_600 * MS, true), (2_950 * MS, true), (3_500 * MS, false)] {
            let mut x = Hranie::nove(zvuk, vec![ton(44_100, 0, n), ton(44_100, n, n)]);
            x.odpoved_za = za;
            x.bez(8 * S);
            let v = x.data(0);
            assert_eq!((x.stav().faza, x.podteceni()), (Faza::Skoncene, 0));
            assert_eq!(v.len() as i64, if nadviaze { 2 * n } else { n }, "{zvuk:?} {za}");
            assert!(odchylka(&v, TON_HZ, HZ44) < 0.001, "{zvuk:?} {za}");
        }
    }
}

/// Posun a pauza, keď je ďalšia skladba už v zásobníku.
#[test]
fn posun_a_pauza_tesne_pred_koncom() {
    let n = 20 * 44_100;
    let zvuk = ZvukHudby { vyrovnat: true, ladenie: false };
    let skladby = || vec![ton(44_100, 0, n), vyssi(2.0, n), vyssi(2.0, n)];
    let mut x = Hranie::nove(zvuk, skladby());
    x.bez(19_800 * MS);
    x.s.pozastav(true, x.teraz.get());
    let poloha = x.stav().poloha_ns;
    x.krokov = 0;
    x.bez(10 * S);
    assert_eq!((x.stav().poloha_ns, x.stav().dielo, x.krokov), (poloha, 1, 1), "v pauze sa nič nedeje");
    x.s.pozastav(false, x.teraz.get());
    x.bez(S);
    assert_eq!((x.stav().dielo, x.podteceni()), (2, 0));
    assert_eq!(x.data(0).len() as i64 / n, 1);
    let v = x.data(0);
    assert!(vzoriek_tonu(&v, TON_HZ) as i64 >= n - 2);

    let mut x = Hranie::nove(zvuk, skladby());
    x.bez(19_800 * MS);
    x.s.posun(12 * S, x.teraz.get());
    x.bez(4 * S);
    assert_eq!(x.stav().dielo, 1);
    assert!((x.stav().poloha_ns - 15_988 * MS).abs() < 5 * MS, "{}", x.stav().poloha_ns);
    x.bez(6 * S);
    assert_eq!(x.stav().dielo, 3, "po posune sa vypýtala znova");
    let v = x.data(0);
    assert!((vzoriek_tonu(&v, TON_HZ) as i64 - 8 * 44_100).abs() < 10, "od miesta posunu po koniec");
    assert_eq!(x.podteceni(), 0);
}

/// Prepnutie ladenia počas hrania: poloha sedí s tým, čo znie, a ďalšia skladba nadviaže rovnako presne.
#[test]
fn ladenie_zapnute_pocas_hrania() {
    let n = 10 * 44_100;
    let mut x = Hranie::nove(NIC, vec![ton(44_100, 0, n), ton(44_100, n, n)]);
    x.bez(3 * S);
    x.s.nastav_zvuk_hudby(ZvukHudby { vyrovnat: false, ladenie: true });
    x.bez(3 * S);
    // ladenie zvuk oneskorí o štvrť sekundy, poloha preto tiež
    let poloha = x.stav().poloha_ns;
    assert!((poloha - (6 * S - 12 * MS - 255 * MS)).abs() < 5 * MS, "{poloha}");
    x.bez(17 * S);
    assert_eq!((x.stav().faza, x.prudov(), x.podteceni()), (Faza::Skoncene, 1, 0));
    let navyse = x.data(0).len() as i64 - 2 * n;
    assert!((11_000..11_500).contains(&navyse), "kúsok zaznel dvakrát, nič sa nestratilo: {navyse}");
    let zaznela = x.nahravky.borrow()[0].borrow().od.unwrap() + ((n + navyse) as f64 * 1e9 / HZ44) as i64;
    assert!((0..20 * MS).contains(&(x.prepnute[0].0 - zaznela)), "{}", x.prepnute[0].0 - zaznela);
}

/// Odhad hlasitosti ďalšej skladby platí od jej prvej vzorky.
#[test]
fn odhad_dalsej_skladby() {
    let n = 5 * 44_100;
    let zvuk = ZvukHudby { vyrovnat: true, ladenie: false };
    let mut x = Hranie::nove(zvuk, vec![ton(44_100, 0, n), ton(44_100, n, n)]);
    let o = x.s.nadvazanie.hudba.as_ref().unwrap().ovladanie.clone();
    o.odhad(1, Odhad { lufs: -10.0, spicka: 0.4 });
    o.odhad(2, Odhad { lufs: -14.0, spicka: 0.4 });
    x.bez(11 * S);
    let v = x.data(0);
    let sila = |i: i64| v[i as usize][0].hypot(v[i as usize][1]) / (12_000.0 / 32_768.0);
    let db = |s: f64| 20.0 * s.log10();
    for (i, cakane) in [(n / 2, -8.0), (n - 1, -8.0), (n + 450, -4.0), (2 * n - 1, -4.0)] {
        assert!((db(sila(i)) - cakane).abs() < 0.02, "{i}: {}", db(sila(i)));
    }
}

/// ReplayGain zo značiek súboru: prvá skladba má vlastný zisk, ďalšie hrajú v albume a majú spoločný. Ľavý aj pravý kanál
/// ostanú na svojom mieste.
#[test]
fn replaygain_zo_znaciek_suboru() {
    let n = 4 * 44_100;
    let znacky = |stopa: &str, album: &str| {
        let mut z = Znacky::nove();
        z.pridaj("REPLAYGAIN_TRACK_GAIN", stopa);
        z.pridaj("REPLAYGAIN_TRACK_PEAK", "0.5");
        z.pridaj("REPLAYGAIN_ALBUM_GAIN", album);
        Some(z)
    };
    let zvuk = ZvukHudby { vyrovnat: true, ladenie: false };
    let s = |i: i64, stopa| so_znackami(1.0, 44_100, i * n, n, znacky(stopa, "-3.00 dB"));
    let mut x = Hranie::nove(zvuk, vec![s(0, "-9.50 dB"), s(1, "+2.00 dB"), s(2, "-7.00 dB")]);
    x.bez(14 * S);
    let v = x.data(0);
    assert_eq!((v.len() as i64, x.prudov()), (3 * n, 1));
    assert!(odchylka(&v, TON_HZ, HZ44) < 0.001);
    let db = |i: i64| {
        let [l, p] = v[i as usize];
        20.0 * (l.hypot(p) / (12_000.0 / 32_768.0)).log10()
    };
    for (i, cakane) in [(450, -9.5), (n - 1, -9.5), (n + 450, -3.0), (2 * n, -3.0), (3 * n - 1, -3.0)] {
        assert!((db(i) - cakane).abs() < 0.02, "{i}: {}", db(i));
    }
}

/// Stíšená 16-bitová skladba si vo výstupe nechá jemné vzorky; nestíšená je presne taká, aká je v súbore.
#[test]
fn stisenie_nezaokruhluje_na_16_bitov() {
    let n = 2 * 44_100;
    for (zvuk, na_16) in [(NIC, true), (ZvukHudby { vyrovnat: true, ladenie: false }, false)] {
        let mut z = Znacky::nove();
        z.pridaj("REPLAYGAIN_TRACK_GAIN", "-7.30 dB");
        let mut x = Hranie::nove(zvuk, vec![so_znackami(1.0, 44_100, 0, n, Some(z))]);
        x.bez(3 * S);
        let v = x.data(0);
        let cele = v.iter().flatten().filter(|x| (*x * 32_768.0).fract() == 0.0).count();
        assert_eq!(cele == 2 * v.len(), na_16, "{zvuk:?}: {cele} z {}", 2 * v.len());
        assert!(na_16 || cele < v.len() / 50);
    }
}

/// Výstup zmizne vo chvíli, keď je v zásobníku už ďalšia skladba: obe dohrajú, v novom výstupe.
#[test]
fn zmena_vystupu_na_hranici() {
    let n = 5 * 44_100;
    let zvuk = ZvukHudby { vyrovnat: true, ladenie: false };
    let mut x = Hranie::nove(zvuk, vec![ton(44_100, 0, n), vyssi(2.0, n), vyssi(2.0, n)]);
    x.bez(4_800 * MS);
    x.s.znova(x.teraz.get(), true);
    x.bez(8 * S);
    assert_eq!((x.stav().faza, x.stav().dielo, x.prudov(), x.podteceni()), (Faza::Skoncene, 3, 2, 0));
    let v = x.data(1);
    let (prva, druha) = (vzoriek_tonu(&v, TON_HZ) as i64, vzoriek_tonu(&v, 2.0 * TON_HZ) as i64);
    assert!((prva - 212 * 441 / 10).abs() < 400, "zvyšok prvej: {prva}");
    assert!((druha - n).abs() < 5, "druhá celá: {druha}");
}

/// Rádio: tá istá úprava zvuku, ale nič sa nepripravuje a nikam sa neposúva.
#[test]
fn radio() {
    let zvuk = ZvukHudby { vyrovnat: true, ladenie: true };
    let mut x = Hranie::nove(zvuk, vec![ton(44_100, 0, 60 * 44_100)]);
    let mut s = Slucka::nova(
        ton(44_100, 0, 60 * 44_100),
        Box::new(Karty(x.teraz.clone(), x.nahravky.clone())),
        Box::new(|_, _| Err("hudba nemá obraz".into())),
        Zapis::default(),
        VolbyPrehravania::default(),
    );
    s.nastav_povod(Povod::Zive);
    s.nastav_hudbu(Hudba { zvuk, cislo: 5, ..Hudba::default() });
    s.zacni(0, x.teraz.get());
    x.s = s;
    x.bez(55 * S);
    let stav = x.stav();
    assert_eq!((stav.faza, stav.dielo, stav.ziadost_dalsej), (Faza::Hra, 5, 0));
    let a = stav.ton_a.unwrap();
    assert!((a - 441.7).abs() < 0.3, "nameraný tón A: {a}");
    // tón má −9,8 LUFS, vyrovnaný na −18
    let v = x.data(1);
    let [l, p] = v[50 * 44_100];
    let db = 20.0 * (l.hypot(p) / (12_000.0 / 32_768.0)).log10();
    assert!((db + 8.2).abs() < 0.8, "{db}");
}

/// Súbor s obrazom, súbor, ktorý sa nedá otvoriť, a koniec radu: skladba dohrá celá a skončí.
#[test]
fn nie_je_na_co_nadviazat() {
    let n = 3 * 44_100;
    let film: Zdroj = Box::new(|_| Ok(Box::new(Subor::novy(true, true, false))));
    let zly: Zdroj = Box::new(|_| Err("súbor zmizol".into()));
    for dalsia in [Some(film), Some(zly), None] {
        let skladby = std::iter::once(ton(44_100, 0, n)).chain(dalsia).collect();
        let mut x = Hranie::nove(ZvukHudby { vyrovnat: true, ladenie: true }, skladby);
        x.bez(5 * S);
        assert_eq!((x.stav().faza, x.stav().dielo, x.vypytane), (Faza::Skoncene, 1, 1));
        assert_eq!(x.data(0).len() as i64, n);
    }
}

/// Výstup, ktorý vzorky len počíta; na meranie záťaže.
struct Pocita(Rc<Cell<i64>>, u32, u64, Option<i64>);

impl Pocita {
    fn zahrane(&self) -> u64 {
        let od = self.3.map_or(0, |od| (self.0.get() - od).max(0));
        ((od as f64 * f64::from(self.1) / 1e9) as u64).min(self.2)
    }
}

impl Prud for Pocita {
    fn zapis_hdmi(&mut self, z: &ZvukHdmi, od: usize) -> Result<usize, ChybaZvuku> {
        let volne = u64::from(self.1 / 2).saturating_sub(self.2 - self.zahrane());
        let n = (z.ramcov - od).min(volne as usize);
        self.2 += n as u64;
        Ok(n)
    }
    fn rozbehni(&mut self) -> Result<(), ChybaZvuku> {
        self.3 = Some(self.0.get());
        Ok(())
    }
    fn cakanie(&self) -> Result<Duration, ChybaZvuku> {
        let navyse = (self.2 - self.zahrane()).saturating_sub(u64::from(self.1 / 4));
        Ok(Duration::from_secs_f64(navyse as f64 / f64::from(self.1)))
    }
    fn meranie(&self) -> Result<MeranieZvuku, ChybaZvuku> {
        let oneskorenie_ramcov = self.2 - self.zahrane();
        Ok(MeranieZvuku { odovzdanych_ramcov: self.2, oneskorenie_ramcov, monotonny_ns: self.0.get() })
    }
    fn pauza(&mut self, _: bool) -> Result<(), ChybaZvuku> {
        Ok(())
    }
    fn zahod(&mut self) -> Result<(), ChybaZvuku> {
        Ok(())
    }
    fn podteceni(&self) -> u32 {
        0
    }
    fn hlasitost(&mut self, _: f32) -> Result<(), ChybaZvuku> {
        Ok(())
    }
}

struct Pocitadlo(Rc<Cell<i64>>);

impl Zvukovka for Pocitadlo {
    fn najdi(&mut self) -> Result<SchopnostiHdmi, ChybaZvuku> {
        Karty(self.0.clone(), Nahravky::default()).najdi()
    }
    fn otvor(&mut self, n: &NastavenieHdmi) -> Result<Box<dyn Prud>, ChybaZvuku> {
        Ok(Box::new(Pocita(self.0.clone(), n.frekvencia, 0, None)))
    }
    fn zmenila_sa(&self) -> bool {
        false
    }
}

/// Koľko procesora stojí hranie skladieb z priečinka `ORCHIDEA_HUDBA` bez zvukového systému Windows:
/// `ORCHIDEA_HUDBA=… cargo test --release --lib zataz_hrania -- --ignored --nocapture`.
#[test]
#[ignore = "len výpis"]
fn zataz_hrania() {
    let priecinok = std::env::var("ORCHIDEA_HUDBA").unwrap();
    let mut subory: Vec<_> = std::fs::read_dir(priecinok).unwrap().map(|x| x.unwrap().path()).collect();
    subory.sort();
    let z = |vyrovnat, ladenie| Some(ZvukHudby { vyrovnat, ladenie });
    for cesta in subory {
        let data = std::fs::read(&cesta).unwrap();
        let otvor = |d: Vec<u8>| {
            orchidea_media::otvor(PametovyZdroj::novy(d), Limity::default()).map_err(|e| e.to_string().into())
        };
        print!("{:?}:", cesta.extension().unwrap());
        for (meno, zvuk, viz) in [
            ("bez úpravy ako doteraz", None, false),
            ("všetko vypnuté", z(false, false), false),
            ("vyrovnanie", z(true, false), false),
            ("vizualizér", z(true, false), true),
            ("432 Hz", z(true, true), false),
        ] {
            let teraz = Rc::new(Cell::new(100 * S));
            let d = data.clone();
            let mut s: Slucka<Hned, _> = Slucka::nova(
                Box::new(move |_| otvor(d.clone())),
                Box::new(Pocitadlo(teraz.clone())),
                Box::new(|_, _| Err("hudba nemá obraz".into())),
                Zapis::default(),
                VolbyPrehravania::default(),
            );
            if let Some(zvuk) = zvuk {
                let h = Hudba { zvuk, cislo: 1, ..Hudba::default() };
                h.ovladanie.vizualizer(viz);
                h.ovladanie.odhad(1, Odhad { lufs: -12.0, spicka: 0.9 });
                s.nastav_hudbu(h);
            }
            let od = std::time::Instant::now();
            s.zacni(0, teraz.get());
            let mut krokov = 0;
            while s.faza != Faza::Skoncene {
                let c = s.krok(teraz.get(), None);
                krokov += 1;
                teraz.set(teraz.get() + c.najviac.map_or(S, |d| d.as_nanos() as i64).max(MS));
            }
            let hralo = (teraz.get() - 100 * S) as f64 / 1e9;
            let podiel = od.elapsed().as_secs_f64() / hralo * 100.0;
            print!(" {meno} {podiel:.2} % ({:.1}/s),", f64::from(krokov) / hralo);
        }
        let od = std::time::Instant::now();
        let o = crate::odhad::zo_suboru(&cesta).unwrap();
        println!(" odhad pred hraním {:.0} ms ({:.1} LUFS)", od.elapsed().as_secs_f64() * 1e3, o.lufs);
    }
}
