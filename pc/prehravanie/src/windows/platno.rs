// SPDX-License-Identifier: Apache-2.0
//! **Plátno prehrávača**: snímku z dekodéra nakreslí do plochy pod stránkou a odovzdá obrazovke.

use super::budik::{HlasenieStraty, Zvonec};
use super::cas;
use super::grafika::Grafika;
use super::karta::{SnimkaKarty, Vlastnosti};
use super::obraz::sonda::Sonda;
use super::obraz::{KresleneVideo, Kreslenie, Pole, Roviny};
use super::obrazovka::{NaHdr, Obrazovka};
use super::plocha::Plocha;
use super::titulky::KresleneTitulky;
use crate::dekodovanie::Pozicana;
use crate::farby::{DruhHdr, Hlbka, hdr, s_udajmi_suboru};
use crate::pruhy::Pruhy;
use crate::softver::SnimkaPamate;
use crate::umiestnenie::{zmenseny, zobrazeny_rozmer};
use crate::vystup::{Farby, ObrazoveTitulky, Platno, Ukazane, Ukazovany};
use orchidea_farba::prekladanie::{self, Rovina};
use orchidea_hevc::PopisObrazu;
use orchidea_media::stopa::{FarbaVidea, ParametreVidea};
use std::sync::{Arc, Mutex, PoisonError};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D11::{ID3D11RenderTargetView, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::{DXGI_PRESENT, IDXGIFactory2, IDXGISwapChain2};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::core::{Error, Result};

/// Najviac toľko sa čaká, kým obrazovka prevezme predošlé snímky; potom sa skúsi pri ďalšej obnove.
const CAKANIE_MS: u32 = 4;

/// Ako často sa pri kreslení procesorom pozrieť, či nepribudla grafická karta.
const OVERIT_KARTY_NS: i64 = 2_000_000_000;

/// Ako často sa hľadajú čierne pruhy, keď si to človek zapol.
const PRUHY_NS: i64 = 500_000_000;

/// Snímka z jedného z dekodérov.
pub enum Snimka {
    Karta(SnimkaKarty),
    Pamat(SnimkaPamate),
}

impl From<SnimkaKarty> for Snimka {
    fn from(s: SnimkaKarty) -> Self {
        Self::Karta(s)
    }
}

impl From<SnimkaPamate> for Snimka {
    fn from(s: SnimkaPamate) -> Self {
        Self::Pamat(s)
    }
}

impl Snimka {
    fn vlastnosti(&self) -> Vlastnosti {
        match self {
            Self::Karta(s) => s.vlastnosti,
            Self::Pamat(s) => Vlastnosti {
                okno: [0, 0, s.sirka, s.vyska],
                popis: s.popis,
                hlbka: Hlbka::Osem,
                horne_skor: s.polia,
                hdr: None,
            },
        }
    }
}

/// Karta, na ktorej sa práve kreslí; po strate starej ju plátno vymení a nový dekodér dostane už túto.
#[derive(Clone)]
pub struct SpolocnaGrafika(Arc<Mutex<Grafika>>);

impl SpolocnaGrafika {
    pub fn nova(g: Grafika) -> Self {
        Self(Arc::new(Mutex::new(g)))
    }

    pub fn teraz(&self) -> Grafika {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

pub struct PlatnoPlochy {
    grafika: SpolocnaGrafika,
    plocha: Arc<Plocha>,
    /// zazvoní, keď karta zmizne aj počas pauzy
    zvonec: Zvonec,
    /// `None` = karta zmizla a nová ešte nie je
    kresli: Option<Kresliar>,
    /// kedy sa naposledy zisťovalo, či nepribudla karta
    overene_ns: i64,
    /// vyžiadaná obnova bez skutočnej straty karty (skúška)
    vynutene: bool,
    /// tvar obrazu z kontajnera, keď ho má; inak platí tvar bodu z videa
    tvar: Option<(u32, u32)>,
    /// čo o farbách hovorí kontajner
    farba: FarbaVidea,
    ukazany: Option<Ukazovany>,
    obrazovka: Obrazovka,
    /// hľadač čiernych pruhov; `None` = neorezáva sa a nič sa nemeria
    pruhy: Option<Pruhy>,
    /// kedy sa majú merať znova
    pruhy_o: i64,
}

/// Všetko, čo žije na jednej karte.
struct Kresliar {
    g: Grafika,
    /// zoznam kariet, z ktorého je táto; systém povie, keď sa zmenil
    tovaren: IDXGIFactory2,
    strata: Option<HlasenieStraty>,
    plocha: Arc<Plocha>,
    retaz: IDXGISwapChain2,
    /// obrazovka môže prevziať ďalšiu snímku
    volno: HANDLE,
    /// voľné miesto je už zabraté, ale snímka sa doň ešte nedala
    zabrate: bool,
    kreslenie: Kreslenie,
    titulky: KresleneTitulky,
    sonda: Option<Sonda>,
    video: Option<KresleneVideo>,
    ciel: Option<(ID3D11RenderTargetView, (u32, u32))>,
    /// rozmer a tvar, ktoré plocha už pozná; pýtať sa jej pri každej snímke by znamenalo čakať na vlákno okna
    miesto: Option<[(u32, u32); 3]>,
    /// najväčší jas obrazovky, keď sú snímky reťaze v HDR
    na_hdr: Option<u32>,
    /// reťaz HDR odmietla, viac sa to neskúša
    hdr_nejde: bool,
    /// čo sa má nakresliť ako druhé pole poslednej snímky
    druhe: Option<(Pole, Vyrez, PopisObrazu)>,
}

/// Ktorá časť dekódovaného obrazu sa ukáže.
#[derive(Clone, Copy)]
struct Vyrez {
    /// vľavo, hore, šírka, výška
    okno: [u32; 4],
    /// rozmer aj s odrezanými pruhmi
    cely: (u32, u32),
}

impl PlatnoPlochy {
    pub fn nove(
        grafika: SpolocnaGrafika,
        plocha: Arc<Plocha>,
        zvonec: Zvonec,
        na_hdr: NaHdr,
    ) -> Result<Self> {
        let kresli = Some(Kresliar::novy(&grafika.teraz(), plocha.clone(), &zvonec)?);
        Ok(Self {
            grafika,
            plocha,
            zvonec,
            kresli,
            overene_ns: 0,
            vynutene: false,
            tvar: None,
            farba: FarbaVidea::default(),
            ukazany: None,
            obrazovka: Obrazovka::nova(na_hdr),
            pruhy: None,
            pruhy_o: 0,
        })
    }

    /// Čo o obraze vie kontajner.
    pub fn nastav_video(&mut self, v: Option<ParametreVidea>) {
        let v = v.unwrap_or_default();
        self.tvar = v.zobrazena_sirka.zip(v.zobrazena_vyska).filter(|t| t.0 > 0 && t.1 > 0);
        self.farba = v.farba;
    }

    /// Orezávať čierne pruhy, ktoré sú súčasťou obrazu. Platí od ďalšej snímky.
    pub fn nastav_orezanie(&mut self, ano: bool) {
        if ano != self.pruhy.is_some() {
            self.pruhy = ano.then(Pruhy::default);
        }
        if let Some(k) = self.kresli.as_mut().filter(|_| !ano) {
            k.sonda = None;
        }
    }

    /// Pri najbližšom kroku vytvorí obraz znova, akoby karta zmizla.
    pub fn vynut_obnovu(&mut self) {
        self.vynutene = true;
    }

    fn vytvor_znova(&mut self) -> Result<()> {
        // najprv pustiť staré: okno unesie len jednu vrstvu a jednu reťaz snímok
        let stara = self.kresli.take().map(|k| k.g.clone());
        self.plocha.zahod();
        if let Some(g) = stara {
            // karta uvoľňuje s oneskorením, toto ju popoženie
            // SAFETY: platné zariadenie, hoci možno stratené
            unsafe { g.kontext.Flush() };
        }
        let g = Grafika::nova()?;
        self.plocha.obnov(&g)?;
        self.kresli = Some(Kresliar::novy(&g, self.plocha.clone(), &self.zvonec)?);
        *self.grafika.0.lock().unwrap_or_else(PoisonError::into_inner) = g;
        self.vynutene = false;
        Ok(())
    }
}

impl Kresliar {
    fn novy(g: &Grafika, plocha: Arc<Plocha>, zvonec: &Zvonec) -> Result<Self> {
        let (kreslenie, titulky) = (Kreslenie::nove(g)?, KresleneTitulky::nove(g)?);
        let (tovaren, retaz) = (g.tovaren()?, plocha.retaz()?);
        // SAFETY: reťaz má príznak čakania; objekt patrí nám a zatvorí sa v Drop
        let volno = unsafe { retaz.GetFrameLatencyWaitableObject() };
        Ok(Self {
            g: g.clone(),
            tovaren,
            // staršie Windows hlásenie nemajú; strata sa potom zistí pri ďalšej snímke
            strata: zvonec.pri_strate(g).ok(),
            plocha,
            retaz,
            volno,
            zabrate: false,
            kreslenie,
            titulky,
            sonda: None,
            video: None,
            ciel: None,
            miesto: None,
            na_hdr: None,
            hdr_nejde: false,
            druhe: None,
        })
    }

    fn nahraj(&mut self, s: &Snimka, vlastnosti: &Vlastnosti, prekladana: bool) -> Result<()> {
        let (kartou, rozmer) = match s {
            Snimka::Karta(s) => (true, (s.karta.zadanie().sirka, s.karta.zadanie().vyska)),
            Snimka::Pamat(s) => (false, (s.sirka, s.vyska)),
        };
        let hlbka = vlastnosti.hlbka;
        let v = match self.video.take().filter(|v| v.sedi(kartou, rozmer, hlbka)) {
            Some(v) => v,
            None if kartou => KresleneVideo::z_karty(&self.kreslenie, rozmer, hlbka)?,
            None => KresleneVideo::z_pamate(&self.kreslenie, rozmer, hlbka)?,
        };
        let v = self.video.insert(v);
        v.priprav_hdr(&vlastnosti.popis, vlastnosti.hdr, self.na_hdr)?;
        match s {
            Snimka::Karta(s) => v.nahraj_z_karty(&s.karta, s.miesto, prekladana),
            Snimka::Pamat(s) => {
                let krok = s.krok();
                match s.polia.filter(|_| !prekladana) {
                    None => {
                        let r = Roviny { jas: s.jas(), krok_jasu: krok, farba: s.farba(), krok_farby: krok };
                        v.nahraj_z_pamate(r, prekladana)
                    }
                    // bez grafickej karty: jedno pole rozloží procesor, je to oveľa lacnejšie než program karty
                    Some(horne_skor) => {
                        let pole = prekladanie::poradie(horne_skor)[0];
                        let rozloz = |vzorky, vyska| {
                            prekladanie::bob(&Rovina { vzorky, sirka: krok, vyska, krok }, pole)
                        };
                        let vyska = s.vyska as usize;
                        let (jas, farba) = (rozloz(s.jas(), vyska), rozloz(s.farba(), vyska.div_ceil(2)));
                        v.nahraj_z_pamate(
                            Roviny { jas: &jas, krok_jasu: krok, farba: &farba, krok_farby: krok },
                            false,
                        )
                    }
                }
            }
        }
    }

    fn priprav_ciel(
        &mut self,
        Vyrez { okno, cely }: Vyrez,
        popis: &PopisObrazu,
        tvar: Option<(u32, u32)>,
    ) -> Result<()> {
        let rozmer = (okno[2], okno[3]);
        if self.ciel.as_ref().is_none_or(|c| c.1 != rozmer) {
            self.pust_ciel();
        }
        let cele = tvar.unwrap_or_else(|| zobrazeny_rozmer(cely, popis.pomer_stran));
        let zobrazene = zmenseny(cele, rozmer, cely);
        if self.miesto != Some([rozmer, zobrazene, cele]) {
            self.plocha.zmen_video(rozmer, zobrazene, cele)?;
            self.miesto = Some([rozmer, zobrazene, cele]);
        }
        if self.ciel.is_none() {
            let mut c = None;
            // SAFETY: nultá snímka je v D3D11 vždy tá, do ktorej sa práve kreslí
            unsafe {
                let t: ID3D11Texture2D = self.retaz.GetBuffer(0)?;
                self.g.zariadenie.CreateRenderTargetView(&t, None, Some(&mut c))?;
            }
            self.ciel = Some((c.ok_or_else(Error::empty)?, rozmer));
        }
        Ok(())
    }

    /// Reťaz sa dá zmeniť, až keď jej snímku nikto nedrží, ani v odložených príkazoch karty.
    fn pust_ciel(&mut self) {
        self.ciel = None;
        // SAFETY: odpojí ciele a dokončí príkazy vlastného zariadenia
        unsafe {
            self.g.kontext.OMSetRenderTargets(None, None);
            self.g.kontext.Flush();
        }
    }

    /// Ďalšie snímky budú pre obrazovku so zapnutým HDR s jasom `jas`, alebo bežné.
    fn prepni_hdr(&mut self, jas: Option<u32>) {
        let jas = jas.filter(|_| !self.hdr_nejde);
        if jas.is_some() != self.na_hdr.is_some() {
            self.pust_ciel();
            if self.plocha.nastav_hdr(jas.is_some()).is_err() {
                (self.hdr_nejde, self.na_hdr) = (true, None);
                return;
            }
        }
        self.na_hdr = jas;
    }

    /// Nakreslí poslednú prevzatú snímku a odovzdá ju obrazovke.
    fn odovzdaj(
        &mut self,
        vyrez: Vyrez,
        popis: &PopisObrazu,
        pole: Option<Pole>,
        tvar: Option<(u32, u32)>,
    ) -> Result<()> {
        self.priprav_ciel(vyrez, popis, tvar)?;
        let okno = vyrez.okno;
        if let (Some(v), Some((c, _))) = (&self.video, &self.ciel) {
            v.kresli(c, okno, popis, pole);
            self.titulky.kresli(c, (okno[2], okno[3]), self.na_hdr.is_some());
        }
        // SAFETY: platná reťaz
        unsafe { self.retaz.Present(1, DXGI_PRESENT(0)).ok()? };
        self.zabrate = false;
        Ok(())
    }

    /// Zoberie hotové meranie jasu, a keď je čas, zadá ďalšie z poslednej prevzatej snímky. Vráti, či ho zadalo.
    fn zmeraj_pruhy(&mut self, p: &mut Pruhy, okno: [u32; 4], cierna: u8, je_cas: bool) -> Result<bool> {
        let rozmer = (okno[2], okno[3]);
        let mut sonda = match self.sonda.take().filter(|s| s.rozmer() == rozmer) {
            Some(s) => s,
            None => Sonda::nova(&self.kreslenie, rozmer)?,
        };
        if let Some([stlpce, riadky]) = sonda.vezmi() {
            p.meraj(&stlpce, &riadky, cierna);
        }
        let zadat = je_cas && !sonda.caka();
        if let Some(v) = self.video.as_ref().filter(|_| zadat) {
            sonda.zadaj(v, okno);
        }
        self.sonda = Some(sonda);
        Ok(zadat)
    }

    /// Môže obrazovka prevziať ďalšiu snímku?
    fn volno(&mut self) -> bool {
        // SAFETY: vlastný platný objekt, krátke čakanie
        self.zabrate =
            self.zabrate || unsafe { WaitForSingleObject(self.volno, CAKANIE_MS) } == WAIT_OBJECT_0;
        self.zabrate
    }
}

pub(super) fn ukazovany(v: &Vlastnosti) -> Ukazovany {
    let farby = match hdr(&v.popis) {
        Some(DruhHdr::Hdr10) => Farby::Hdr10 { jas: v.hdr.unwrap_or_default().max_zdroja as u32 },
        Some(DruhHdr::Hlg) => Farby::Hlg,
        None => Farby::Bezne,
    };
    let bitov = if v.hlbka == Hlbka::Desat { 10 } else { 8 };
    Ukazovany { rozmer: (v.okno[2], v.okno[3]), bitov, farby, na_hdr: None, orezany: None }
}

fn chyba(e: Error) -> String {
    format!("obraz sa nedá nakresliť: {e}")
}

impl Platno<Pozicana<Snimka>> for PlatnoPlochy {
    fn ukaz(&mut self, s: &Pozicana<Snimka>) -> std::result::Result<Ukazane, String> {
        let Some(s) = s.snimka() else { return Ok(Ukazane::Cela) };
        let Some(k) = &mut self.kresli else { return Ok(Ukazane::Nie) };
        if !k.volno() {
            return Ok(Ukazane::Nie);
        }
        // polia rozkladá program karty; keď karta nie je, dvojnásobok snímok by procesor nestihol
        let mut vlastnosti = s.vlastnosti();
        vlastnosti.popis = s_udajmi_suboru(vlastnosti.popis, &self.farba);
        let Vlastnosti { okno, popis, horne_skor, .. } = vlastnosti;
        let pole =
            horne_skor.filter(|_| !k.g.softverova).map(|horne| if horne { Pole::Horne } else { Pole::Dolne });
        // bežný film na obrazovke s HDR upraví systém sám
        let film_hdr = pole.is_none() && hdr(&popis).is_some();
        let jas = if film_hdr { self.obrazovka.hdr(self.plocha.okno(), cas::teraz_ns()) } else { None };
        k.prepni_hdr(jas);
        k.nahraj(s, &vlastnosti, pole.is_some()).map_err(chyba)?;
        let mut vyrez = Vyrez { okno, cely: (okno[2], okno[3]) };
        if let Some(p) = &mut self.pruhy {
            let t = cas::teraz_ns();
            let cierna = if popis.plny_rozsah { 0 } else { 16 };
            match k.zmeraj_pruhy(p, okno, cierna, t >= self.pruhy_o) {
                Ok(zadane) => {
                    if zadane {
                        self.pruhy_o = t + PRUHY_NS;
                    }
                    vyrez.okno = p.orez().pouzi(okno);
                }
                // karta to nevie: film sa pozerá ďalej s pruhmi
                Err(_) => self.pruhy = None,
            }
        }
        k.odovzdaj(vyrez, &popis, pole, self.tvar).map_err(chyba)?;
        k.druhe = pole.map(|p| (p.druhe(), vyrez, popis));
        let orezany = Some((vyrez.okno[2], vyrez.okno[3])).filter(|r| *r != vyrez.cely);
        self.ukazany = Some(Ukazovany { na_hdr: k.na_hdr, orezany, ..ukazovany(&vlastnosti) });
        Ok(if pole.is_some() { Ukazane::PrvePole } else { Ukazane::Cela })
    }

    fn ukaz_druhe_pole(&mut self) -> std::result::Result<bool, String> {
        let Some((k, (pole, vyrez, popis))) = self.kresli.as_mut().and_then(|k| k.druhe.map(|d| (k, d)))
        else {
            return Ok(true);
        };
        if !k.volno() {
            return Ok(false);
        }
        k.druhe = None;
        k.odovzdaj(vyrez, &popis, Some(pole), self.tvar).map_err(chyba)?;
        Ok(true)
    }

    fn obraz(&self) -> Option<Ukazovany> {
        self.ukazany
    }

    fn obrazove_titulky(&mut self, t: ObrazoveTitulky) {
        // bez titulkov sa film dá pozerať ďalej
        if let Some(k) = &mut self.kresli {
            let _ = k.titulky.nastav(&t);
        }
    }

    fn zmizla(&mut self, t: i64) -> bool {
        let Some(k) = &self.kresli else { return true };
        // SAFETY: platné zariadenie
        if self.vynutene || unsafe { k.g.zariadenie.GetDeviceRemovedReason() }.is_err() {
            return true;
        }
        // kreslí procesor (napríklad počas výmeny ovládača): keď pribudne karta, prejsť na ňu
        if !k.g.softverova || (t - self.overene_ns).abs() < OVERIT_KARTY_NS {
            return false;
        }
        self.overene_ns = t;
        // SAFETY: platné rozhranie
        !unsafe { k.tovaren.IsCurrent() }.as_bool()
    }

    fn obnov(&mut self) -> std::result::Result<(), String> {
        self.vytvor_znova().map_err(chyba)
    }
}

impl Drop for Kresliar {
    fn drop(&mut self) {
        // hlásenie straty sa ruší, kým zariadenie ešte je
        self.strata = None;
        self.ciel = None;
        // SAFETY: vlastné objekty, zatvárajú sa raz; reťaz snímok zanikne až po dokončení odložených príkazov
        unsafe {
            self.g.kontext.ClearState();
            self.g.kontext.Flush();
            let _ = CloseHandle(self.volno);
        }
    }
}
