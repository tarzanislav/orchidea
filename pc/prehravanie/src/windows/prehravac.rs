// SPDX-License-Identifier: Apache-2.0
//! **Prehrávač vo Windows**: slučka [`crate::prehravac`] na vlastnom vlákne, so zvukovou kartou, grafickou kartou a
//! rytmom obrazovky. Zvyšok programu posiela príkazy a dostáva stav; nikdy naň nečaká.

use super::bdenie;
use super::budik::{Budik, Prebudenie, Zvonec};
use super::cas;
use super::grafika::Grafika;
use super::h264::DekoderH264;
use super::hevc::DekoderHevc;
use super::obrazovka::NaHdr;
use super::platno::{PlatnoPlochy, Snimka, SpolocnaGrafika};
use super::plocha::Plocha;
use super::zataz::cas_vlakna_ns;
use super::zvuk::{Com, Rezim, ZvukovkaWindows};
use crate::dekodovanie::{Dekodovac, Dvojica, Ktorykolvek, Snimky, VlaknoDekodera, Vyroba};
use crate::karta_vie::KartaVie;
use crate::obnova::Obnovy;
pub use crate::prehravac::Prikaz;
use crate::prehravac::nadvazanie::Hudba;
use crate::prehravac::{Faza, Hlasitost, Povod, Slucka, Stav, TitulkyKZvuku, Zdroj};
use crate::softver::{SoftverH264, SoftverMjpeg, SoftverMpeg2, SoftverMpeg4, SoftverVp8};
use orchidea_media::prehravanie::VolbyPrehravania;
use orchidea_media::r5::{Obnova, TokVidea};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
use windows::Win32::System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW};
use windows::core::w;

/// O koľko po obnove obrazovky sa vlákno zobudí; na nakreslenie ďalšej snímky má potom takmer celú obnovu.
const PO_OBNOVE_NS: i64 = 500_000;
/// Počas hrania sa stav ohlási aspoň raz za tento čas, aby si program zapamätal miesto.
const OHLASIT_NS: i64 = 60_000_000_000;
/// Ako často si overiť rytmus obrazovky.
const RYTMUS_NS: i64 = 250_000_000;

/// Čo a ako prehrať.
pub struct Nastavenie {
    pub zdroj: Zdroj,
    pub od_ns: i64,
    /// súbor na disku, film zo siete alebo živá stanica
    pub povod: Povod,
    pub hlasitost: Hlasitost,
    /// označenie výstupu zvuku; `None` = predvolený
    pub vystup: Option<String>,
    pub rezim: Rezim,
    pub volby: VolbyPrehravania,
    /// ako sa titulky vyberú samy; `None` = začne sa bez nich
    pub titulky: Option<TitulkyKZvuku>,
    pub grafika: Grafika,
    pub plocha: Arc<Plocha>,
    /// čo má dekódovať grafická karta (výsledok jej skúšky), ostatné procesor
    pub karta: KartaVie,
    pub na_hdr: NaHdr,
    /// orezávať čierne pruhy, ktoré sú súčasťou obrazu
    pub orezat: bool,
    /// hudba alebo rádio: vyrovnanie, ladenie a ďalšia skladba bez medzery
    pub hudba: Option<Hudba>,
}

/// Bežiaci prehrávač. Keď zanikne, prehrávanie skončí.
pub struct Prehravac {
    prikazy: Sender<Prikaz>,
    zvonec: Zvonec,
    poloha: Arc<AtomicI64>,
    vlakno: Option<JoinHandle<()>>,
}

impl Prehravac {
    /// `hlas` dostane stav pri každej zmene; volá sa z vlákna prehrávača a nesmie dlho trvať.
    pub fn spusti(n: Nastavenie, hlas: impl Fn(Stav) + Send + 'static) -> super::Result<Self> {
        let zvonec = Zvonec::novy()?;
        let budik = Budik::novy(zvonec.clone())?;
        let (prikazy, prijem) = channel();
        let z = zvonec.clone();
        let poloha = Arc::new(AtomicI64::new(n.od_ns));
        let p = poloha.clone();
        let vlakno = thread::spawn(move || hraj(n, &prijem, &budik, &z, &p, &hlas));
        Ok(Self { prikazy, zvonec, poloha, vlakno: Some(vlakno) })
    }

    /// Kde sa práve hrá, od začiatku diela.
    pub fn poloha_ns(&self) -> i64 {
        self.poloha.load(Ordering::Relaxed)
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

/// Dekodér karty alebo procesora so spoločným druhom snímky.
struct Ako<D>(D);

impl<D: Dekodovac<Snimka: Into<Snimka>>> Dekodovac for Ako<D> {
    type Snimka = Snimka;

    fn volno(&self) -> bool {
        self.0.volno()
    }

    fn paket(
        &mut self,
        data: &[u8],
        id: u64,
        len_prechod: bool,
        von: &mut Snimky<Snimka>,
    ) -> Result<(), String> {
        let mut v = Vec::new();
        // aj pri chybe platí, čo dekodér vydal pred ňou
        let vysledok = self.0.paket(data, id, len_prechod, &mut v);
        von.extend(v.into_iter().map(|(id, s)| (id, s.into())));
        vysledok
    }

    fn koniec(&mut self, von: &mut Snimky<Snimka>) -> Result<(), String> {
        let mut v = Vec::new();
        let vysledok = self.0.koniec(&mut v);
        von.extend(v.into_iter().map(|(id, s)| (id, s.into())));
        vysledok
    }

    fn skryte(&mut self) -> Vec<u64> {
        self.0.skryte()
    }
    fn posun(&mut self) {
        self.0.posun();
    }
}

type SluckaWindows = Slucka<VlaknoDekodera<Snimka>, PlatnoPlochy>;

fn slucka(n: Nastavenie, zvonec: &Zvonec) -> super::Result<SluckaWindows> {
    let grafika = SpolocnaGrafika::nova(n.grafika);
    let (spolocna, z) = (grafika.clone(), zvonec.clone());
    let vyroba = move |tok, zlyhalo: u32| -> Result<VlaknoDekodera<Snimka>, String> {
        let (g, z) = (spolocna.teraz(), z.clone());
        // procesor vie H.264, MPEG-2, MPEG-4 časť 2, VP8 a Motion JPEG; `zlyhalo` = karta nemala náhradu alebo zlyhala aj tá
        let vie = if g.softverova || zlyhalo > 0 { KartaVie::default() } else { n.karta };
        let zobud = move || z.zazvon();
        let procesor = || Ok(Box::new(Ako(SoftverH264::default())) as Ktorykolvek<Snimka>);
        let (karta, procesor): (Vyroba<Snimka>, _) = match tok {
            TokVidea::H264 if vie.h264 => {
                (Box::new(move || Ok(Box::new(Ako(DekoderH264::novy(&g))))), Some(Box::new(procesor) as _))
            }
            TokVidea::H264 if zlyhalo <= u32::from(n.karta.h264) => {
                return Ok(VlaknoDekodera::spusti(|| Ok(Ako(SoftverH264::default())), zobud));
            }
            TokVidea::Mpeg2 => return Ok(VlaknoDekodera::spusti(|| Ok(Ako(SoftverMpeg2::default())), zobud)),
            TokVidea::Mjpeg => return Ok(VlaknoDekodera::spusti(|| Ok(Ako(SoftverMjpeg::default())), zobud)),
            TokVidea::Vp8 => return Ok(VlaknoDekodera::spusti(|| Ok(Ako(SoftverVp8::default())), zobud)),
            TokVidea::Mpeg4 => return Ok(VlaknoDekodera::spusti(|| Ok(Ako(SoftverMpeg4::default())), zobud)),
            TokVidea::Hevc if vie.hevc || vie.hevc_desat => {
                (Box::new(move || Ok(Box::new(Ako(DekoderHevc::novy(&g, vie))))), None)
            }
            _ => return Err("tento druh obrazu program na tomto počítači zatiaľ nevie prehrať".into()),
        };
        Ok(VlaknoDekodera::kartou(Dvojica { karta, procesor }, zobud))
    };
    let mut platno = PlatnoPlochy::nove(grafika, n.plocha, zvonec.clone(), n.na_hdr)?;
    platno.nastav_orezanie(n.orezat);
    let mut s =
        Slucka::nova(n.zdroj, Box::new(ZvukovkaWindows::nova(n.rezim)), Box::new(vyroba), platno, n.volby);
    s.nastav_hlasitost(n.hlasitost);
    s.vyber_vystup(n.vystup);
    s.nastav_povod(n.povod);
    if let Some(h) = n.hudba {
        s.nastav_hudbu(h);
    }
    if let Some(vyber) = n.titulky {
        s.nastav_titulky_same(vyber);
    }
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

fn hraj(
    n: Nastavenie,
    prikazy: &Receiver<Prikaz>,
    budik: &Budik,
    zvonec: &Zvonec,
    poloha: &AtomicI64,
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
    s.platno().nastav_video(stav.video.and_then(|v| stav.stopy.get(v)?.video));

    let mut obnovy = Obnovy::nove(cas::teraz_ns());
    let mut overit_o = 0;
    let mut naposledy = Stav::default();
    let mut ohlasit_o = 0;
    let mut svieti = false;
    // kedy sa má slučka pozrieť na ďalšiu obnovu obrazovky
    let mut tik: Option<i64> = None;
    loop {
        let mut oznam = false;
        let mut posun = None;
        while let Ok(p) = prikazy.try_recv() {
            let t = cas::teraz_ns();
            oznam = true;
            // krok, úsek a ďalšie platia od miesta, kam sa posunulo pred nimi
            if p.zavisi_od_miesta()
                && let Some(na) = posun.take()
            {
                s.posun(na, t);
            }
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
                Prikaz::Krok(o) => s.krok_o(o, t),
                Prikaz::Usek(od, po) => s.prehraj_usek(od, po, t),
                Prikaz::Nazivo => s.nazivo(t),
                Prikaz::Hlasitost(h) => s.nastav_hlasitost(h),
                Prikaz::Vystup(id) => s.vyber_vystup(id),
                Prikaz::Zvuk(i) => s.vyber_zvuk(i, t),
                Prikaz::Titulky(i) => s.vyber_titulky(i, t),
                Prikaz::PosunZvuku(o) => s.posun_zvuku(o, t),
                Prikaz::PosunTitulkov(o) => s.posun_titulkov(o, t),
                Prikaz::ZvukHudby(z) => s.nastav_zvuk_hudby(z),
                Prikaz::Dalsia(n) => s.dalsia(n),
                Prikaz::DalsiaZnova => s.dalsia_znova(t),
                Prikaz::BezDalsej => s.bez_dalsej(t),
                Prikaz::Stav => {}
                Prikaz::Orezat(ano) => s.platno().nastav_orezanie(ano),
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
        // kým sa zdroj otvára, platí miesto, od ktorého sa má hrať
        if !stav.stopy.is_empty() {
            poloha.store(stav.poloha_ns, Ordering::Relaxed);
        }
        if oznam || stav.ine(&naposledy) || stav.faza == Faza::Hra && t >= ohlasit_o {
            ohlasit_o = t + OHLASIT_NS;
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
