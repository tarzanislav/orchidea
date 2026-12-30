// SPDX-License-Identifier: Apache-2.0
//! **Výstup zvuku vo Windows** (WASAPI) – rovnaké volania ako `lyra-zvuk` na krabičkách, rovnaké typy z
//! `media::r5`, takže jadro prehrávania aj LÝRA ho používajú bez zmeny.
//!
//! * [`Rezim::Zdielany`] – predvolený: znejú aj ostatné programy, frekvenciu prevedie systém;
//! * [`Rezim::Vyhradny`] – vzorky idú do karty bitovo presne a dá sa poslať Dolby Digital do zosilňovača; ostatné
//!   programy vtedy mlčia.
//!
//! Zásobník má pol sekundy a dopĺňa sa v polovici ([`PrudZvuku::cakanie`]), takže vlákno sa budí asi štyrikrát za
//! sekundu. Čas prehrávania dáva zvuková karta ([`PrudZvuku::meranie`]), nie odhad.
//!
//! Prúd sa vytvára aj používa na jednom vlákne, ktoré drží [`Com`].

use super::strazca_zvuku::Strazca;
use crate::rozlozenie::Rozlozenie;
pub use crate::vystup::ChybaZvuku;
use crate::vystup::{Prud, Zvukovka};
use orchidea_media::r5::{
    DruhPriechodu, FormatVzoriekHdmi, MeranieZvuku, NastavenieHdmi, SchopnostiHdmi, ZvukHdmi,
};
use std::marker::PhantomData;
use std::time::Duration;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED, AUDCLNT_E_DEVICE_IN_USE, AUDCLNT_E_DEVICE_INVALIDATED,
    AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED, AUDCLNT_E_UNSUPPORTED_FORMAT, AUDCLNT_SHAREMODE_EXCLUSIVE,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
    DEVICE_STATE_ACTIVE, IAudioClient, IAudioClock, IAudioRenderClient, IAudioStreamVolume, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0,
    eConsole, eRender,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
    STGM_READ,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::core::{Error, GUID, HRESULT, HSTRING, Result as VysledokWin};

const PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
/// Dolby Digital a Dolby Digital Plus v balení IEC 61937.
const AC3: GUID = GUID::from_u128(0x00000092_0000_0010_8000_00aa00389b71);
const EAC3: GUID = GUID::from_u128(0x0000000a_0cea_0010_8000_00aa00389b71);

/// Dĺžka zásobníka v jednotkách systému (100 ns): 0,5 s.
const ZASOBNIK: i64 = 5_000_000;
/// Frekvencie, ktoré sa skúšajú pri výhradnom režime.
const FREKVENCIE: [u32; 7] = [32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000];
/// Nižšie frekvencie (hovorené slovo, staré súbory) prevedie systém len v zdieľanom režime.
const NIZKE_FREKVENCIE: [u32; 6] = [8_000, 11_025, 12_000, 16_000, 22_050, 24_000];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rezim {
    #[default]
    Zdielany,
    Vyhradny,
}

/// `HRESULT_FROM_WIN32(ERROR_NOT_FOUND)`: niet predvoleného zariadenia.
const NENAJDENE: HRESULT = HRESULT(0x8007_0490_u32 as i32);

impl From<Error> for ChybaZvuku {
    fn from(e: Error) -> Self {
        match e.code() {
            AUDCLNT_E_DEVICE_INVALIDATED => Self::ZmenaVystupu,
            AUDCLNT_E_DEVICE_IN_USE | AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED => Self::Obsadeny,
            AUDCLNT_E_UNSUPPORTED_FORMAT => Self::Format,
            NENAJDENE => Self::ZiadnyVystup,
            _ => Self::Ina(e.to_string()),
        }
    }
}

type Vysledok<T> = Result<T, ChybaZvuku>;

/// Zapnutý COM na tomto vlákne; musí žiť dlhšie než všetko zo zvuku.
pub struct Com(PhantomData<*const ()>);

impl Com {
    pub fn zapni() -> Vysledok<Self> {
        // SAFETY: párové vypnutie je v Drop; typ sa nedá presunúť na iné vlákno
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self(PhantomData))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: zodpovedá úspešnému zapnutiu na tomto vlákne
        unsafe { CoUninitialize() };
    }
}

/// Nájdený výstup a čo prijme.
#[derive(Debug, Clone, PartialEq)]
pub struct VystupZvuku {
    pub schopnosti: SchopnostiHdmi,
    pub rezim: Rezim,
    /// označenie zariadenia v systéme
    id: String,
    /// obvodové reproduktory sú po bokoch (maska 5.1 zariadenia)
    bocne: bool,
}

/// Zvukový výstup počítača na výber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zariadenie {
    pub id: String,
    /// ako sa volá vo Windows
    pub meno: String,
    pub predvolene: bool,
}

/// Všetky zapnuté výstupy v poradí systému.
pub fn zariadenia() -> Vysledok<Vec<Zariadenie>> {
    let _com = Com::zapni()?;
    let hlavne = predvolene().and_then(|z| oznacenie(&z)).ok();
    // SAFETY: COM je zapnutý, poradové čísla sú v rozsahu zoznamu
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let zoznam = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut v = Vec::new();
        for i in 0..zoznam.GetCount()? {
            // výstup, ktorý medzitým zmizol, sa vynechá
            let Ok(z) = zoznam.Item(i) else { continue };
            let Ok(id) = oznacenie(&z) else { continue };
            let meno = z.OpenPropertyStore(STGM_READ).and_then(|u| u.GetValue(&MENO_ZARIADENIA));
            let meno = meno.ok().and_then(|m| text(&m)).unwrap_or_default();
            v.push(Zariadenie { predvolene: hlavne.as_ref() == Some(&id), id, meno });
        }
        Ok(v)
    }
}

fn text(m: &PROPVARIANT) -> Option<String> {
    // SAFETY: druh hodnoty sa overí skôr, než sa číta; text patrí hodnote a skopíruje sa
    unsafe {
        let m = &m.Anonymous.Anonymous;
        if m.vt == VT_LPWSTR { m.Anonymous.pwszVal.to_string().ok() } else { None }
    }
}

/// `PKEY_Device_FriendlyName`
const MENO_ZARIADENIA: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };

fn predvolene() -> VysledokWin<IMMDevice> {
    zvolene(None)
}

/// Výstup, ktorý si človek vybral; keď nie je pripojený alebo si nevybral, predvolený výstup systému.
fn zvolene(id: Option<&str>) -> VysledokWin<IMMDevice> {
    // SAFETY: COM je zapnutý (vyžaduje opis modulu), text žije počas volania
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let vybrane = id.and_then(|id| e.GetDevice(&HSTRING::from(id)).ok());
        match vybrane.filter(|z| z.GetState().is_ok_and(|s| s == DEVICE_STATE_ACTIVE)) {
            Some(z) => Ok(z),
            None => e.GetDefaultAudioEndpoint(eRender, eConsole),
        }
    }
}

/// Má počítač zapnutý zvukový výstup? `None` = systém neodpovedal.
pub fn ma_vystup() -> Option<bool> {
    let _com = Com::zapni().ok()?;
    match predvolene() {
        Ok(_) => Some(true),
        Err(e) if e.code() == NENAJDENE => Some(false),
        Err(_) => None,
    }
}

fn oznacenie(z: &IMMDevice) -> VysledokWin<String> {
    // SAFETY: systém vráti text, ktorý treba uvoľniť; skopíruje sa predtým
    unsafe {
        let p = z.GetId()?;
        let t = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        Ok(t)
    }
}

/// Kanály a maska reproduktorov, s ktorými systém mieša zvuk.
fn miesanie(k: &IAudioClient) -> VysledokWin<(u16, u32)> {
    // SAFETY: formát od systému platí do uvoľnenia; rozšírená časť sa číta, len keď ju ohlási veľkosť
    unsafe {
        let f = k.GetMixFormat()?;
        let z = f.read_unaligned();
        let maska = if z.wFormatTag == 0xfffe && z.cbSize >= 22 {
            f.cast::<WAVEFORMATEXTENSIBLE>().read_unaligned().dwChannelMask
        } else {
            0
        };
        let kanalov = z.nChannels;
        CoTaskMemFree(Some(f.cast()));
        Ok((kanalov, maska))
    }
}

fn format(druh: GUID, hz: u32, maska: u32, kanalov: u16, nadoba: u16, platnych: u16) -> WAVEFORMATEXTENSIBLE {
    let blok = kanalov * nadoba / 8;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: 0xfffe,
            nChannels: kanalov,
            nSamplesPerSec: hz,
            nAvgBytesPerSec: hz.saturating_mul(u32::from(blok)),
            nBlockAlign: blok,
            wBitsPerSample: nadoba,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: platnych },
        dwChannelMask: maska,
        SubFormat: druh,
    }
}

fn prijme(k: &IAudioClient, f: &WAVEFORMATEXTENSIBLE) -> bool {
    // SAFETY: formát žije počas volania
    unsafe { k.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, (&raw const *f).cast(), None).0 == 0 }
}

/// Zistí výstup (`id` = vybraný, inak predvolený) a čo v danom režime prijme.
pub fn najdi_vystup(rezim: Rezim, id: Option<&str>) -> Vysledok<VystupZvuku> {
    let z = zvolene(id)?;
    // SAFETY: platné zariadenie
    let k: IAudioClient = unsafe { z.Activate(CLSCTX_ALL, None)? };
    let (kanalov, maska) = miesanie(&k)?;
    let bocne = maska & 0x600 != 0 && maska & 0x30 == 0;
    let mut s = SchopnostiHdmi { max_bitov: 24, ..SchopnostiHdmi::default() };
    match rezim {
        Rezim::Zdielany => {
            s.formaty = vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le];
            s.max_kanalov = match kanalov {
                8.. => 8,
                6..=7 => 6,
                _ => 2,
            };
            s.frekvencie = NIZKE_FREKVENCIE.into_iter().chain(FREKVENCIE).collect();
        }
        Rezim::Vyhradny => {
            let pcm = |hz, maska: u32, bitov: (u16, u16)| {
                prijme(&k, &format(PCM, hz, maska, maska.count_ones() as u16, bitov.0, bitov.1))
            };
            let hlbky = [(FormatVzoriekHdmi::S32Le, (32, 24)), (FormatVzoriekHdmi::S16Le, (16, 16))];
            let ide = |b| FREKVENCIE.iter().any(|&hz| pcm(hz, 0x3, b));
            s.formaty = hlbky.iter().filter(|h| ide(h.1)).map(|h| h.0).collect();
            let Some(&(_, b)) = hlbky.iter().find(|h| ide(h.1)) else { return Err(ChybaZvuku::Format) };
            s.max_bitov = if b.0 == 32 { 24 } else { 16 };
            s.frekvencie = FREKVENCIE.into_iter().filter(|&hz| pcm(hz, 0x3, b)).collect();
            let m51 = if bocne { 0x60f } else { 0x3f };
            s.max_kanalov = [(8, 0x63f), (6, m51)]
                .into_iter()
                .find(|&(_, m)| pcm(48_000, m, b))
                .map_or(2, |(kolko, _)| kolko);
            s.priechod_ac3 = prijme(&k, &format(AC3, 48_000, 0x3, 2, 16, 16));
            s.priechod_eac3 = prijme(&k, &format(EAC3, 192_000, 0x3, 2, 16, 16));
        }
    }
    Ok(VystupZvuku { schopnosti: s, rezim, id: oznacenie(&z)?, bocne })
}

impl VystupZvuku {
    /// Má teraz hrať iný výstup? `id` = vybraný, inak predvolený. Trvá aj niekoľko milisekúnd.
    pub fn zmenil_sa(&self, id: Option<&str>) -> bool {
        zvolene(id).and_then(|z| oznacenie(&z)).map_or(true, |id| id != self.id)
    }
}

/// Otvorený prúd zvuku.
pub struct PrudZvuku {
    klient: IAudioClient,
    zapisovac: IAudioRenderClient,
    hodiny: IAudioClock,
    /// jednotiek hodín zariadenia za sekundu
    takt_hodin: u64,
    /// v zdieľanom režime stíši prúd systém, inak sa násobia vzorky
    hlasitost_systemu: Option<IAudioStreamVolume>,
    hlasitost: f32,
    rozlozenie: Rozlozenie,
    kanalov_vstupu: usize,
    vzorka: usize,
    takt: u32,
    zasobnik: u32,
    zapisanych: u64,
    podteceni: u32,
    /// od posledného [`Self::zahod`] sa má hrať
    rozbehnuty: bool,
    bezi: bool,
    pauza: bool,
    priechod: bool,
}

impl PrudZvuku {
    /// Otvorí výstup podľa nastavenia z jadra prehrávania. Zvuk sa spustí cez [`Self::rozbehni`].
    pub fn otvor(v: &VystupZvuku, n: &NastavenieHdmi) -> Vysledok<Self> {
        let (nadoba, platnych) = match n.format {
            FormatVzoriekHdmi::S16Le => (16, 16),
            FormatVzoriekHdmi::S32Le => (32, if v.rezim == Rezim::Vyhradny { 24 } else { 32 }),
            FormatVzoriekHdmi::Iec958PodramecLe => return Err(ChybaZvuku::Format),
        };
        let rozlozenie = match n.priechod {
            Some(_) => Rozlozenie { maska: 0x3, poradie: vec![0, 1] },
            None => Rozlozenie::z_hdmi(n.pridelenie_cta, n.kanalov, v.bocne).ok_or(ChybaZvuku::Format)?,
        };
        let druh = match n.priechod {
            None => PCM,
            Some(DruhPriechodu::Ac3) => AC3,
            Some(DruhPriechodu::Eac3) => EAC3,
        };
        if n.priechod.is_some() && v.rezim == Rezim::Zdielany {
            return Err(ChybaZvuku::Format);
        }
        let f = format(druh, n.frekvencia, rozlozenie.maska, rozlozenie.kanalov() as u16, nadoba, platnych);
        let klient = zacni(&zvolene(Some(&v.id))?, v.rezim, &f)?;
        // SAFETY: klient je pripravený; služby patria jemu
        unsafe {
            let hodiny: IAudioClock = klient.GetService()?;
            Ok(Self {
                zapisovac: klient.GetService()?,
                takt_hodin: hodiny.GetFrequency()?.max(1),
                hodiny,
                hlasitost_systemu: (v.rezim == Rezim::Zdielany).then(|| klient.GetService()).transpose()?,
                hlasitost: 1.0,
                kanalov_vstupu: usize::from(n.kanalov.max(1)),
                vzorka: usize::from(nadoba / 8),
                takt: n.frekvencia,
                zasobnik: klient.GetBufferSize()?,
                rozlozenie,
                klient,
                zapisanych: 0,
                podteceni: 0,
                rozbehnuty: false,
                bezi: false,
                pauza: false,
                priechod: n.priechod.is_some(),
            })
        }
    }

    pub fn takt(&self) -> u32 {
        self.takt
    }

    /// Bajty jedného rámca na vstupe.
    pub fn bajtov_na_ramec(&self) -> usize {
        self.kanalov_vstupu * self.vzorka
    }

    /// Koľkokrát zariadenie dohralo skôr, ako prišiel ďalší zvuk.
    pub fn podteceni(&self) -> u32 {
        self.podteceni
    }

    fn v_zasobniku(&self) -> Vysledok<u32> {
        // SAFETY: platný klient
        Ok(unsafe { self.klient.GetCurrentPadding()? })
    }

    /// Zapíše čo najviac celých rámcov; vráti ich počet (0 = zásobník je plný).
    pub fn zapis(&mut self, data: &[u8]) -> Vysledok<usize> {
        let plne = self.v_zasobniku()?;
        let volne = self.zasobnik.saturating_sub(plne) as usize;
        let n = (data.len() / self.bajtov_na_ramec()).min(volne);
        if n == 0 {
            return Ok(0);
        }
        if self.bezi && plne == 0 {
            self.podteceni += 1;
        }
        let vstup = &data[..n * self.bajtov_na_ramec()];
        let velkost = n * self.rozlozenie.kanalov() * self.vzorka;
        // SAFETY: systém dá zásobník presne na n rámcov výstupného formátu; uvoľní sa hneď po zápise
        unsafe {
            let p = self.zapisovac.GetBuffer(n as u32)?;
            let kam = std::slice::from_raw_parts_mut(p, velkost);
            if self.rozlozenie.bez_zmeny(self.kanalov_vstupu) {
                kam.copy_from_slice(vstup);
            } else {
                self.rozlozenie.prerovnaj(vstup, self.kanalov_vstupu, self.vzorka, kam);
            }
            if self.hlasitost_systemu.is_none() && !self.priechod && self.hlasitost < 1.0 {
                stis(kam, self.vzorka, self.hlasitost);
            }
            self.zapisovac.ReleaseBuffer(n as u32, 0)?;
        }
        self.zapisanych += n as u64;
        Ok(n)
    }

    /// Zapíše zvuk z jadra prehrávania od rámca `od_ramca`.
    pub fn zapis_hdmi(&mut self, z: &ZvukHdmi, od_ramca: usize) -> Vysledok<usize> {
        let na_ramec = self.bajtov_na_ramec();
        let od = od_ramca.min(z.ramcov).saturating_mul(na_ramec).min(z.data.len());
        let po = z.ramcov.saturating_mul(na_ramec).min(z.data.len());
        self.zapis(&z.data[od..po])
    }

    /// Začne hrať, čo je v zásobníku; počas pauzy až po nej.
    pub fn rozbehni(&mut self) -> Vysledok<()> {
        self.rozbehnuty = true;
        self.spusti_ak_treba()
    }

    fn spusti_ak_treba(&mut self) -> Vysledok<()> {
        if !self.bezi && !self.pauza && self.rozbehnuty {
            // SAFETY: platný klient, zastavený prúd
            unsafe { self.klient.Start()? };
            self.bezi = true;
        }
        Ok(())
    }

    /// Pozastaví alebo pustí ďalej; zvuk v zásobníku ostáva.
    pub fn pauza(&mut self, zapni: bool) -> Vysledok<()> {
        self.pauza = zapni;
        if zapni && self.bezi {
            // SAFETY: platný klient
            unsafe { self.klient.Stop()? };
            self.bezi = false;
        }
        self.spusti_ak_treba()
    }

    /// Posun: zahodí nezahraný zvuk; rámce sa rátajú znova od nuly.
    pub fn zahod(&mut self) -> Vysledok<()> {
        // SAFETY: vyprázdniť sa smie len zastavený prúd
        unsafe {
            if self.bezi {
                self.klient.Stop()?;
                self.bezi = false;
            }
            self.klient.Reset()?;
        }
        (self.zapisanych, self.rozbehnuty) = (0, false);
        Ok(())
    }

    /// Ako dlho môže vlákno spať, kým treba zvuk doplniť.
    pub fn cakanie(&self) -> Vysledok<Duration> {
        if !self.bezi {
            return Ok(Duration::from_millis(20));
        }
        let navyse = self.v_zasobniku()?.saturating_sub(self.zasobnik / 2);
        Ok(Duration::from_secs_f64(f64::from(navyse) / f64::from(self.takt.max(1)))
            .max(Duration::from_millis(5)))
    }

    /// Meranie pre hodiny prehrávania: čo už zaznelo podľa zvukovej karty.
    pub fn meranie(&self) -> Vysledok<MeranieZvuku> {
        let (mut poloha, mut kedy) = (0u64, 0u64);
        // SAFETY: platné hodiny, výstupy sú platné premenné
        unsafe { self.hodiny.GetPosition(&mut poloha, Some(&mut kedy))? };
        let zaznelo = u128::from(poloha) * u128::from(self.takt) / u128::from(self.takt_hodin);
        Ok(MeranieZvuku {
            odovzdanych_ramcov: self.zapisanych,
            oneskorenie_ramcov: self.zapisanych.saturating_sub(u64::try_from(zaznelo).unwrap_or(u64::MAX)),
            // systém dáva čas počítadla prevedený na stovky nanosekúnd
            monotonny_ns: i64::try_from(kedy.saturating_mul(100)).unwrap_or(i64::MAX),
        })
    }

    /// Hlasitosť 0,0 – 1,0. V zdieľanom režime platí hneď, vo výhradnom pre ďalší zapísaný zvuk; Dolby Digital sa
    /// nestíši (nie sú to vzorky).
    pub fn hlasitost(&mut self, h: f32) -> Vysledok<()> {
        self.hlasitost = if h.is_finite() { h.clamp(0.0, 1.0) } else { 1.0 };
        if let Some(v) = &self.hlasitost_systemu {
            // SAFETY: počet hodnôt zodpovedá počtu kanálov prúdu
            unsafe { v.SetAllVolumes(&vec![self.hlasitost; self.rozlozenie.kanalov()])? };
        }
        Ok(())
    }
}

impl Prud for PrudZvuku {
    fn zapis_hdmi(&mut self, z: &ZvukHdmi, od_ramca: usize) -> Vysledok<usize> {
        Self::zapis_hdmi(self, z, od_ramca)
    }
    fn rozbehni(&mut self) -> Vysledok<()> {
        Self::rozbehni(self)
    }
    fn cakanie(&self) -> Vysledok<Duration> {
        Self::cakanie(self)
    }
    fn meranie(&self) -> Vysledok<MeranieZvuku> {
        Self::meranie(self)
    }
    fn pauza(&mut self, zapni: bool) -> Vysledok<()> {
        Self::pauza(self, zapni)
    }
    fn zahod(&mut self) -> Vysledok<()> {
        Self::zahod(self)
    }
    fn podteceni(&self) -> u32 {
        Self::podteceni(self)
    }
    fn hlasitost(&mut self, h: f32) -> Vysledok<()> {
        Self::hlasitost(self, h)
    }
}

/// Zvukový výstup systému v zvolenom režime.
pub struct ZvukovkaWindows {
    rezim: Rezim,
    /// výstup, ktorý si človek vybral; `None` = predvolený
    vybrany: Option<String>,
    /// výber sa zmenil a ešte sa podľa neho nehľadalo
    novy_vyber: bool,
    vystup: Option<VystupZvuku>,
    /// naposledy počítač nemal žiadny výstup
    ziadny: bool,
    /// hlásenia systému o zmene výstupu; bez nich sa treba pýtať
    strazca: Option<Strazca>,
}

impl ZvukovkaWindows {
    pub fn nova(rezim: Rezim) -> Self {
        Self { rezim, vybrany: None, novy_vyber: false, vystup: None, ziadny: false, strazca: None }
    }
}

impl Zvukovka for ZvukovkaWindows {
    fn najdi(&mut self) -> Vysledok<SchopnostiHdmi> {
        (self.vystup, self.novy_vyber) = (None, false);
        if self.strazca.is_none() {
            self.strazca = Strazca::novy().ok();
        }
        // čo sa zmenilo doteraz, zohľadní už toto hľadanie
        let _ = self.strazca.as_ref().map(Strazca::zmena);
        let v = najdi_vystup(self.rezim, self.vybrany.as_deref());
        self.ziadny = matches!(v, Err(ChybaZvuku::ZiadnyVystup));
        let v = v?;
        let s = v.schopnosti.clone();
        self.vystup = Some(v);
        Ok(s)
    }

    fn otvor(&mut self, n: &NastavenieHdmi) -> Vysledok<Box<dyn Prud>> {
        let v = self.vystup.as_ref().ok_or(ChybaZvuku::ZiadnyVystup)?;
        Ok(Box::new(PrudZvuku::otvor(v, n)?))
    }

    fn zmenila_sa(&self) -> bool {
        if self.strazca.as_ref().is_some_and(|s| !s.zmena()) && !self.novy_vyber {
            return false;
        }
        match &self.vystup {
            Some(v) => v.zmenil_sa(self.vybrany.as_deref()),
            // slúchadlá pripojené až počas filmu
            None => self.ziadny && predvolene().is_ok(),
        }
    }

    fn vyber(&mut self, id: Option<String>) {
        self.novy_vyber |= id != self.vybrany;
        self.vybrany = id;
    }
}

impl Drop for PrudZvuku {
    fn drop(&mut self) {
        // SAFETY: platný klient; chyba pri zatváraní už nič nemení
        let _ = unsafe { self.klient.Stop() };
    }
}

fn zacni(z: &IMMDevice, rezim: Rezim, f: &WAVEFORMATEXTENSIBLE) -> Vysledok<IAudioClient> {
    let f = (&raw const *f).cast::<WAVEFORMATEX>();
    // SAFETY: zariadenie aj formát sú platné; po neúspešnom otvorení sa vždy vyrobí nový klient
    unsafe {
        let k: IAudioClient = z.Activate(CLSCTX_ALL, None)?;
        if rezim == Rezim::Zdielany {
            let priznaky = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            k.Initialize(AUDCLNT_SHAREMODE_SHARED, priznaky, ZASOBNIK, 0, f, None)?;
            return Ok(k);
        }
        let mut usek = 0i64;
        k.GetDevicePeriod(Some(&mut usek), None)?;
        match k.Initialize(AUDCLNT_SHAREMODE_EXCLUSIVE, 0, ZASOBNIK, usek, f, None) {
            Ok(()) => Ok(k),
            Err(e) if e.code() == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED => {
                // karta chce zásobník v násobkoch svojho bloku a najbližší povedala
                let ramcov = k.GetBufferSize()?;
                let hz = f.read_unaligned().nSamplesPerSec.max(1);
                let dlzka = (f64::from(ramcov) * 1e7 / f64::from(hz) + 0.5) as i64;
                let k: IAudioClient = z.Activate(CLSCTX_ALL, None)?;
                k.Initialize(AUDCLNT_SHAREMODE_EXCLUSIVE, 0, dlzka, usek, f, None)?;
                Ok(k)
            }
            Err(e) => Err(e.into()),
        }
    }
}

/// Stíši vzorky (16 alebo 32 bitov so znamienkom, malokoncové).
fn stis(data: &mut [u8], vzorka: usize, h: f32) {
    let h = f64::from(h);
    if vzorka == 2 {
        for v in data.chunks_exact_mut(2) {
            let x = f64::from(i16::from_le_bytes([v[0], v[1]])) * h;
            v.copy_from_slice(&(x.round() as i16).to_le_bytes());
        }
    } else {
        for v in data.chunks_exact_mut(4) {
            let x = f64::from(i32::from_le_bytes([v[0], v[1], v[2], v[3]])) * h;
            v.copy_from_slice(&(x.round() as i32).to_le_bytes());
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;

    /// Na počítači bez zvuku (stroj so skúškami) je zoznam prázdny alebo služba nebeží.
    #[test]
    fn zoznam_vystupov() {
        let Ok(v) = zariadenia() else { return };
        assert_eq!(v.iter().filter(|z| z.predvolene).count(), usize::from(!v.is_empty()));
        let _com = Com::zapni();
        for z in &v {
            assert!(!z.id.is_empty() && !z.meno.is_empty());
            let n = najdi_vystup(Rezim::Zdielany, Some(&z.id)).unwrap();
            assert!(n.id == z.id && !n.zmenil_sa(Some(&z.id)));
            let stereo = NastavenieHdmi {
                format: FormatVzoriekHdmi::S16Le,
                frekvencia: 48_000,
                kanalov: 2,
                pridelenie_cta: 0,
                stav_kanala: [0; 24],
                priechod: None,
            };
            let prud = PrudZvuku::otvor(&n, &stereo);
            assert!(prud.is_ok_and(|mut p| p.zapis(&[0; 4_800]).is_ok_and(|n| n > 0)));
        }
        // výstup, ktorý už nie je pripojený, nahradí predvolený
        let hlavne = v.iter().find(|z| z.predvolene).map(|z| z.id.clone());
        assert_eq!(najdi_vystup(Rezim::Zdielany, Some("{odpojený}")).ok().map(|n| n.id), hlavne);
        println!("výstupov: {}", v.len());
    }

    #[test]
    fn stisenie_vzoriek() {
        let mut d: Vec<u8> =
            [1000i16, -1000, i16::MIN, i16::MAX].iter().flat_map(|x| x.to_le_bytes()).collect();
        stis(&mut d, 2, 0.5);
        let v: Vec<i16> = d.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        assert_eq!(v, [500, -500, -16384, 16384]);
        let mut d = i32::MIN.to_le_bytes().to_vec();
        stis(&mut d, 4, 0.25);
        assert_eq!(d, (i32::MIN / 4).to_le_bytes());
    }

    #[test]
    fn preklad_chyb() {
        let e = |k| ChybaZvuku::from(Error::from_hresult(k));
        assert_eq!(e(AUDCLNT_E_DEVICE_INVALIDATED), ChybaZvuku::ZmenaVystupu);
        assert_eq!(e(AUDCLNT_E_DEVICE_IN_USE), ChybaZvuku::Obsadeny);
        assert_eq!(e(NENAJDENE), ChybaZvuku::ZiadnyVystup);
    }
}
