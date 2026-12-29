// SPDX-License-Identifier: Apache-2.0
//! **Prehrávač vo Windows**: slučka [`crate::prehravac`] na vlastnom vlákne, so zvukovou kartou, grafickou kartou a
//! rytmom obrazovky. Zvyšok programu posiela príkazy a dostáva stav; nikdy naň nečaká.

use super::bdenie;
use super::budik::{Budik, Prebudenie, Zvonec};
use super::cas;
use super::grafika::Grafika;
use super::h264::DekoderH264;
use super::hevc::DekoderHevc;
use super::karta::SnimkaKarty;
use super::platno::{PlatnoPlochy, Snimka, SpolocnaGrafika};
use super::plocha::Plocha;
use super::zataz::cas_vlakna_ns;
use super::zvuk::{Com, Rezim, ZvukovkaWindows};
use crate::dekodovanie::{Dekodovac, VlaknoDekodera};
use crate::obnova::Obnovy;
use crate::prehravac::{Faza, Povod, Slucka, Stav, Zdroj};
use crate::softver::SoftverH264;
use orchidea_media::prehravanie::VolbyPrehravania;
use orchidea_media::r5::{Obnova, TokVidea};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
use windows::Win32::System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW};
use windows::core::w;

/// O koľko po obnove obrazovky sa vlákno zobudí; na nakreslenie ďalšej snímky má potom takmer celú obnovu.
const PO_OBNOVE_NS: i64 = 500_000;
/// Ako často si overiť rytmus obrazovky.
const RYTMUS_NS: i64 = 250_000_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Prikaz {
    Pozastav(bool),
    /// od začiatku diela
    Posun(i64),
    /// dopredu alebo dozadu
    PosunO(i64),
    /// po pozastavení späť na živé vysielanie
    Nazivo,
    /// zosilnenie 0,0 – 1,0
    Hlasitost(f32),
    /// index stopy zvuku
    Zvuk(usize),
    /// index stopy titulkov alebo žiadne
    Titulky(Option<usize>),
    /// zvuk o toľko neskôr (kladné) alebo skôr
    PosunZvuku(i64),
    PosunTitulkov(i64),
    /// ohlásiť stav aj bez zmeny
    Stav,
    /// vytvoriť obraz znova, akoby zmizla grafická karta (skúška)
    ObnovObraz,
    Koniec,
}

/// Čo a ako prehrať.
pub struct Nastavenie {
    pub zdroj: Zdroj,
    pub od_ns: i64,
    /// súbor na disku, film zo siete alebo živá stanica
    pub povod: Povod,
    pub hlasitost: f32,
    pub rezim: Rezim,
    pub volby: VolbyPrehravania,
    pub grafika: Grafika,
    pub plocha: Arc<Plocha>,
    /// dekódovať grafickou kartou, keď vie; inak procesorom
    pub karta: bool,
}

/// Bežiaci prehrávač. Keď zanikne, prehrávanie skončí.
pub struct Prehravac {
    prikazy: Sender<Prikaz>,
    zvonec: Zvonec,
    vlakno: Option<JoinHandle<()>>,
}

impl Prehravac {
    /// `hlas` dostane stav pri každej zmene; volá sa z vlákna prehrávača a nesmie dlho trvať.
    pub fn spusti(n: Nastavenie, hlas: impl Fn(Stav) + Send + 'static) -> super::Result<Self> {
        let zvonec = Zvonec::novy()?;
        let budik = Budik::novy(zvonec.clone())?;
        let (prikazy, prijem) = channel();
        let z = zvonec.clone();
        let vlakno = thread::spawn(move || hraj(n, &prijem, &budik, &z, &hlas));
        Ok(Self { prikazy, zvonec, vlakno: Some(vlakno) })
    }

    pub fn prikaz(&self, p: Prikaz) {
        // skončené vlákno už príkazy neprijíma
        let _ = self.prikazy.send(p);
        self.zvonec.zazvon();
    }
}

impl Drop for Prehravac {
    fn drop(&mut self) {
        self.prikaz(Prikaz::Koniec);
        if let Some(v) = self.vlakno.take() {
            let _ = v.join();
        }
    }
}

/// Dekodér karty alebo procesora s rovnakým výstupom.
enum Dekoduje {
    Karta(Box<dyn Dekodovac<Snimka = SnimkaKarty>>),
    Procesor(Box<SoftverH264>),
}

fn ako<S>(z: Vec<(u64, S)>, f: fn(S) -> Snimka, von: &mut Vec<(u64, Snimka)>) {
    von.extend(z.into_iter().map(|(id, s)| (id, f(s))));
}

impl Dekodovac for Dekoduje {
    type Snimka = Snimka;

    fn volno(&self) -> bool {
        match self {
            Self::Karta(d) => d.volno(),
            Self::Procesor(d) => d.volno(),
        }
    }

    fn paket(
        &mut self,
        data: &[u8],
        id: u64,
        len_prechod: bool,
        von: &mut Vec<(u64, Snimka)>,
    ) -> Result<(), String> {
        match self {
            Self::Karta(d) => {
                let mut v = Vec::new();
                d.paket(data, id, len_prechod, &mut v)?;
                ako(v, Snimka::Karta, von);
            }
            Self::Procesor(d) => {
                let mut v = Vec::new();
                d.paket(data, id, len_prechod, &mut v)?;
                ako(v, Snimka::Pamat, von);
            }
        }
        Ok(())
    }

    fn koniec(&mut self, von: &mut Vec<(u64, Snimka)>) -> Result<(), String> {
        match self {
            Self::Karta(d) => {
                let mut v = Vec::new();
                d.koniec(&mut v)?;
                ako(v, Snimka::Karta, von);
            }
            Self::Procesor(d) => {
                let mut v = Vec::new();
                d.koniec(&mut v)?;
                ako(v, Snimka::Pamat, von);
            }
        }
        Ok(())
    }

    fn posun(&mut self) {
        match self {
            Self::Karta(d) => d.posun(),
            Self::Procesor(d) => d.posun(),
        }
    }
}

type SluckaWindows = Slucka<VlaknoDekodera<Snimka>, PlatnoPlochy>;

fn slucka(n: Nastavenie, zvonec: &Zvonec) -> super::Result<SluckaWindows> {
    let grafika = SpolocnaGrafika::nova(n.grafika);
    let (spolocna, z) = (grafika.clone(), zvonec.clone());
    let vyroba = move |tok, zlyhalo: u32| -> Result<VlaknoDekodera<Snimka>, String> {
        let (g, z) = (spolocna.teraz(), z.clone());
        let karta = n.karta && !g.softverova;
        // najprv karta, potom procesor; ten vie len H.264
        let kartou = karta && zlyhalo == 0;
        let vyrob = match tok {
            TokVidea::H264 if zlyhalo <= u32::from(karta) => kartou,
            TokVidea::Hevc if kartou => true,
            _ => return Err("tento druh obrazu program na tomto počítači zatiaľ nevie prehrať".into()),
        };
        let vyrob = move || -> Result<Dekoduje, String> {
            Ok(match (vyrob, tok) {
                (true, TokVidea::Hevc) => Dekoduje::Karta(Box::new(DekoderHevc::novy(&g))),
                (true, _) => Dekoduje::Karta(Box::new(DekoderH264::novy(&g))),
                (false, _) => Dekoduje::Procesor(Box::default()),
            })
        };
        Ok(VlaknoDekodera::spusti(vyrob, move || z.zazvon()).s_kartou(kartou))
    };
    let platno = PlatnoPlochy::nove(grafika, n.plocha, zvonec.clone())?;
    let mut s =
        Slucka::nova(n.zdroj, Box::new(ZvukovkaWindows::nova(n.rezim)), Box::new(vyroba), platno, n.volby);
    s.nastav_hlasitost(n.hlasitost);
    s.nastav_povod(n.povod);
    Ok(s)
}

/// Rytmus skladania obrazovky podľa systému.
fn over_rytmus(o: &mut Obnovy, teraz: i64) {
    let mut i = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    // SAFETY: štruktúra má vyplnenú veľkosť; prázdne okno = celá obrazovka
    if unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut i) }.is_err() {
        return;
    }
    let (citatel, menovatel) = (i.rateRefresh.uiNumerator, i.rateRefresh.uiDenominator);
    if citatel > 0 && menovatel > 0 {
        let perioda = i64::from(menovatel) * 1_000_000_000 / i64::from(citatel);
        o.vzorka(perioda, cas::ns_z_pocitadla(i.qpcVBlank.cast_signed()), teraz);
    }
}

/// Zmenilo sa niečo okrem plynutia času?
fn ine(a: &Stav, b: &Stav) -> bool {
    a.faza != b.faza
        || (a.zvuk, a.video, a.trvanie_ns, a.stopy.len()) != (b.zvuk, b.video, b.trvanie_ns, b.stopy.len())
        || a.titulky != b.titulky
        || (&a.upozornenie, a.pokus) != (&b.upozornenie, b.pokus)
        // skončený titulok zo zoznamu len zmizne; nové treba poslať stránke
        || b.texty.iter().any(|t| !a.texty.contains(t))
}

fn hraj(
    n: Nastavenie,
    prikazy: &Receiver<Prikaz>,
    budik: &Budik,
    zvonec: &Zvonec,
    hlas: &(dyn Fn(Stav) + Send),
) {
    let zlyhanie = |e: String| hlas(Stav { faza: Faza::Chyba(e), ..Stav::default() });
    let _com = match Com::zapni() {
        Ok(c) => c,
        Err(e) => return zlyhanie(e.to_string()),
    };
    let mut poradie = 0u32;
    // SAFETY: platný názov úlohy; prehrávanie má v systéme prednosť pred bežnými vláknami
    let uloha = unsafe { AvSetMmThreadCharacteristicsW(w!("Playback"), &mut poradie) }.ok();
    let od = n.od_ns;
    let mut s = match slucka(n, zvonec) {
        Ok(s) => s,
        Err(e) => return zlyhanie(e.to_string()),
    };
    hlas(s.stav(cas::teraz_ns()));
    s.zacni(od, cas::teraz_ns());
    let stav = s.stav(cas::teraz_ns());
    let tvar = stav.video.and_then(|v| stav.stopy.get(v)?.video);
    s.platno().nastav_tvar(tvar.and_then(|v| v.zobrazena_sirka.zip(v.zobrazena_vyska)));

    let mut obnovy = Obnovy::nove(cas::teraz_ns());
    let mut overit_o = 0;
    let mut naposledy = Stav::default();
    let mut svieti = false;
    // kedy sa má slučka pozrieť na ďalšiu obnovu obrazovky
    let mut tik: Option<i64> = None;
    loop {
        let mut oznam = false;
        let mut posun = None;
        while let Ok(p) = prikazy.try_recv() {
            let t = cas::teraz_ns();
            oznam = true;
            match p {
                Prikaz::Koniec => {
                    // SAFETY: zodpovedá úspešnému prihláseniu na tomto vlákne
                    if let Some(u) = uloha {
                        let _ = unsafe { AvRevertMmThreadCharacteristics(u) };
                    }
                    return;
                }
                Prikaz::Pozastav(ano) => s.pozastav(ano, t),
                // z viacerých posunov za sebou platí len posledný
                Prikaz::Posun(na) => posun = Some(na),
                Prikaz::PosunO(o) => {
                    posun = Some(posun.unwrap_or_else(|| s.poloha_ns(t)).saturating_add(o));
                }
                Prikaz::Nazivo => s.nazivo(t),
                Prikaz::Hlasitost(h) => s.nastav_hlasitost(h),
                Prikaz::Zvuk(i) => s.vyber_zvuk(i, t),
                Prikaz::Titulky(i) => s.vyber_titulky(i, t),
                Prikaz::PosunZvuku(o) => s.posun_zvuku(o, t),
                Prikaz::PosunTitulkov(o) => s.posun_titulkov(o, t),
                Prikaz::Stav => {}
                Prikaz::ObnovObraz => s.platno().vynut_obnovu(),
            }
        }
        if let Some(na) = posun {
            s.posun(na, cas::teraz_ns());
        }
        let t = cas::teraz_ns();
        let obnova = tik.is_some_and(|k| t >= k).then(|| {
            // snímka odovzdaná teraz pôjde do najbližšieho skladania a ukáže sa o obnovu neskôr
            let perioda = obnovy.perioda_ns();
            Obnova { monotonny_ns: obnovy.dalsia(t) + perioda, perioda_ns: perioda }
        });
        let c = s.krok(t, obnova);
        let stav = s.stav(t);
        if oznam || ine(&naposledy, &stav) {
            let mut hlaseny = stav.clone();
            hlaseny.praca.vlakno_ns = cas_vlakna_ns();
            hlas(hlaseny);
            let obraz = stav.faza == Faza::Hra && stav.video.is_some();
            if obraz != svieti {
                svieti = obraz;
                bdenie::obrazovka(obraz);
            }
        }
        naposledy = stav;

        let t = cas::teraz_ns();
        tik = None;
        if let Some(od) = c.obnovy {
            if t >= overit_o {
                overit_o = t + RYTMUS_NS;
                over_rytmus(&mut obnovy, t);
            }
            // snímka odovzdaná po obnove sa ukáže o dve neskôr
            let pred = od.saturating_sub(2 * obnovy.perioda_ns() + 1);
            tik = Some(obnovy.dalsia(pred.max(t - PO_OBNOVE_NS)) + PO_OBNOVE_NS);
        }
        let na_tik = tik.map(|k| Duration::from_nanos((k - t).max(0).unsigned_abs()));
        let spanok = [c.najviac, na_tik].into_iter().flatten().min();
        if budik.spi(spanok) == Prebudenie::Zvonec {
            continue;
        }
    }
}
