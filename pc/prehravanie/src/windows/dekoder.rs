// SPDX-License-Identifier: Apache-2.0
//! **Dekodér videa v grafickej karte** (Direct3D 11). Kodek nepozná: dostane hotové štruktúry a rezy a uloží snímku na
//! miesto v poli textúr. Čo kam patrí, vie [`super::h264`].

use super::grafika::Grafika;
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_DECODER, D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_TEX2D_VDOV, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
    D3D11_VDOV_DIMENSION_TEXTURE2D, D3D11_VIDEO_DECODER_BUFFER_BITSTREAM, D3D11_VIDEO_DECODER_BUFFER_DESC,
    D3D11_VIDEO_DECODER_BUFFER_INVERSE_QUANTIZATION_MATRIX, D3D11_VIDEO_DECODER_BUFFER_PICTURE_PARAMETERS,
    D3D11_VIDEO_DECODER_BUFFER_SLICE_CONTROL, D3D11_VIDEO_DECODER_BUFFER_TYPE, D3D11_VIDEO_DECODER_CONFIG,
    D3D11_VIDEO_DECODER_DESC, D3D11_VIDEO_DECODER_OUTPUT_VIEW_DESC, D3D11_VIDEO_DECODER_OUTPUT_VIEW_DESC_0,
    ID3D11Texture2D, ID3D11VideoContext, ID3D11VideoDecoder, ID3D11VideoDecoderOutputView, ID3D11VideoDevice,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_NV12, DXGI_FORMAT_P010, DXGI_SAMPLE_DESC,
};
use windows::core::{Error, GUID, HRESULT, Interface, Result};

/// Údaje toku idú do karty nezašifrované (`DXVA_NoEncrypt`).
const NESIFROVANE: GUID = GUID::from_u128(0x1b81bed0_a0c7_11d3_b984_00c04f2e73c5);
/// `D3DERR_WASSTILLDRAWING`: karta je zaneprázdnená, treba skúsiť znova.
const ESTE_KRESLI: HRESULT = HRESULT(0x8876_021c_u32 as i32);

/// `E_PENDING`: to isté v novšom rozhraní.
const E_PENDING: HRESULT = HRESULT(0x8000_000a_u32 as i32);

/// Čo má karta vedieť, aby dekodér vytvorila.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zadanie {
    pub profil: GUID,
    pub format: DXGI_FORMAT,
    /// dekódované rozmery (celé makrobloky)
    pub sirka: u32,
    pub vyska: u32,
    pub miest: u32,
    /// spôsob odovzdania rezov (`ConfigBitstreamRaw`), ktorý vieme pripraviť
    pub rezy: u32,
    /// rozmery plôch budú násobkom tohto čísla; obraz je v ľavom hornom rohu
    pub zarovnanie: u32,
}

pub struct Dekoder {
    g: Grafika,
    kontext: ID3D11VideoContext,
    dekoder: ID3D11VideoDecoder,
    /// pohľady držia textúru; všetky zanikajú naraz
    pohlady: Vec<ID3D11VideoDecoderOutputView>,
    textury: ID3D11Texture2D,
    zadanie: Zadanie,
}

/// Jeden obraz pre kartu: obsah štyroch zásobníkov.
#[derive(Debug, Clone, Copy)]
pub struct Davka<'a> {
    pub parametre: &'a [u8],
    pub matice: &'a [u8],
    pub rezy: &'a [u8],
    pub tok: &'a [u8],
}

fn najdi_nastavenie(
    v: &ID3D11VideoDevice,
    z: &Zadanie,
) -> Result<(D3D11_VIDEO_DECODER_DESC, D3D11_VIDEO_DECODER_CONFIG)> {
    let opis = D3D11_VIDEO_DECODER_DESC {
        Guid: z.profil,
        SampleWidth: z.sirka,
        SampleHeight: z.vyska,
        OutputFormat: z.format,
    };
    let mut ponuka = Vec::new();
    // SAFETY: platné rozhranie, výstupy sú platné premenné
    unsafe {
        if !v.CheckVideoDecoderFormat(&z.profil, z.format)?.as_bool() {
            return Err(Error::new(E_NOTIMPL, "karta tento kodek nedekóduje"));
        }
        for i in 0..v.GetVideoDecoderConfigCount(&opis)? {
            let mut n = D3D11_VIDEO_DECODER_CONFIG::default();
            v.GetVideoDecoderConfig(&opis, i, &mut n)?;
            if n.ConfigBitstreamRaw == z.rezy && n.guidConfigBitstreamEncryption == NESIFROVANE {
                return Ok((opis, n));
            }
            ponuka.push(n.ConfigBitstreamRaw);
        }
    }
    let t = format!("karta neponúka odovzdanie rezov {}, len {ponuka:?}", z.rezy);
    Err(Error::new(E_NOTIMPL, t))
}

impl Dekoder {
    pub fn novy(g: &Grafika, z: Zadanie) -> Result<Self> {
        let v: ID3D11VideoDevice = g.zariadenie.cast()?;
        let (opis, nastavenie) = najdi_nastavenie(&v, &z)?;
        let t = D3D11_TEXTURE2D_DESC {
            Width: z.sirka.next_multiple_of(z.zarovnanie),
            Height: z.vyska.next_multiple_of(z.zarovnanie),
            MipLevels: 1,
            ArraySize: z.miest,
            Format: z.format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_DECODER.0 as u32,
            ..Default::default()
        };
        // SAFETY: opisy sú platné a žijú počas volaní; výstupy sa overia
        unsafe {
            let mut textury = None;
            g.zariadenie.CreateTexture2D(&t, None, Some(&mut textury))?;
            let textury: ID3D11Texture2D = textury.ok_or_else(Error::empty)?;
            let pohlady = (0..z.miest)
                .map(|i| {
                    let o = D3D11_VIDEO_DECODER_OUTPUT_VIEW_DESC {
                        DecodeProfile: z.profil,
                        ViewDimension: D3D11_VDOV_DIMENSION_TEXTURE2D,
                        Anonymous: D3D11_VIDEO_DECODER_OUTPUT_VIEW_DESC_0 {
                            Texture2D: D3D11_TEX2D_VDOV { ArraySlice: i },
                        },
                    };
                    let mut p = None;
                    v.CreateVideoDecoderOutputView(&textury, &o, Some(&mut p))?;
                    p.ok_or_else(Error::empty)
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(Self {
                kontext: g.kontext.cast()?,
                dekoder: v.CreateVideoDecoder(&opis, &nastavenie)?,
                g: g.clone(),
                pohlady,
                textury,
                zadanie: z,
            })
        }
    }

    pub fn zadanie(&self) -> &Zadanie {
        &self.zadanie
    }

    /// Pole textúr so snímkami; miesto = poradie v poli.
    pub fn textury(&self) -> &ID3D11Texture2D {
        &self.textury
    }

    /// Pošle obraz karte. Vráti sa hneď, karta pracuje ďalej sama.
    pub fn dekoduj(&self, miesto: u8, d: Davka) -> Result<()> {
        let pohlad = self.pohlady.get(usize::from(miesto)).ok_or_else(|| Error::from(E_INVALIDARG))?;
        self.zacni(pohlad)?;
        let v = self.naplna(d);
        // SAFETY: zodpovedá úspešnému začiatku obrazu
        let koniec = unsafe { self.kontext.DecoderEndFrame(&self.dekoder) };
        v.and(koniec)
    }

    fn zacni(&self, pohlad: &ID3D11VideoDecoderOutputView) -> Result<()> {
        for _ in 0..200 {
            // SAFETY: dekodér aj pohľad patria tomu istému zariadeniu
            match unsafe { self.kontext.DecoderBeginFrame(&self.dekoder, pohlad, 0, None) } {
                Err(e) if e.code() == E_PENDING || e.code() == ESTE_KRESLI => {
                    thread::sleep(Duration::from_millis(1));
                }
                v => return v,
            }
        }
        Err(Error::new(E_PENDING, "karta je dlho zaneprázdnená"))
    }

    fn naplna(&self, d: Davka) -> Result<()> {
        let casti = [
            (D3D11_VIDEO_DECODER_BUFFER_PICTURE_PARAMETERS, d.parametre),
            (D3D11_VIDEO_DECODER_BUFFER_INVERSE_QUANTIZATION_MATRIX, d.matice),
            (D3D11_VIDEO_DECODER_BUFFER_SLICE_CONTROL, d.rezy),
            (D3D11_VIDEO_DECODER_BUFFER_BITSTREAM, d.tok),
        ];
        let mut opisy = Vec::with_capacity(casti.len());
        for (druh, data) in casti.into_iter().filter(|c| !c.1.is_empty()) {
            self.zasobnik(druh, data)?;
            opisy.push(D3D11_VIDEO_DECODER_BUFFER_DESC {
                BufferType: druh,
                DataSize: data.len() as u32,
                ..Default::default()
            });
        }
        // SAFETY: opisujú zásobníky naplnené vyššie
        unsafe { self.kontext.SubmitDecoderBuffers(&self.dekoder, &opisy) }
    }

    fn zasobnik(&self, druh: D3D11_VIDEO_DECODER_BUFFER_TYPE, data: &[u8]) -> Result<()> {
        let (mut velkost, mut kam) = (0u32, std::ptr::null_mut());
        // SAFETY: systém dá zásobník s uvedenou veľkosťou, zapisuje sa len dovnútra a hneď sa vráti
        unsafe {
            self.kontext.GetDecoderBuffer(&self.dekoder, druh, &mut velkost, &mut kam)?;
            let zmesti = !kam.is_null() && data.len() <= velkost as usize;
            if zmesti {
                std::ptr::copy_nonoverlapping(data.as_ptr(), kam.cast::<u8>(), data.len());
            }
            self.kontext.ReleaseDecoderBuffer(&self.dekoder, druh)?;
            if zmesti { Ok(()) } else { Err(Error::new(E_FAIL, "obraz sa nezmestí do zásobníka karty")) }
        }
    }

    /// Prečíta snímku späť do pamäte (jas a za ním farba, tvar NV12 alebo P010) – na porovnanie s tým, čo má vyjsť,
    /// nie na prehrávanie. Počká, kým karta dokončí prácu. Riadky idú tesne za sebou.
    pub fn precitaj(&self, miesto: u8) -> Result<Vec<u8>> {
        let z = &self.zadanie;
        let b = if z.format == DXGI_FORMAT_P010 { 2 } else { 1 };
        let (s, v) = (z.sirka as usize * b, z.vyska as usize);
        if ![DXGI_FORMAT_NV12, DXGI_FORMAT_P010].contains(&z.format)
            || usize::from(miesto) >= self.pohlady.len()
        {
            return Err(Error::from(E_INVALIDARG));
        }
        let t = D3D11_TEXTURE2D_DESC {
            Width: z.sirka,
            Height: z.vyska,
            MipLevels: 1,
            ArraySize: 1,
            Format: z.format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let cele = D3D11_BOX { right: z.sirka, bottom: z.vyska, back: 1, ..Default::default() };
        let k = &self.g.kontext;
        // SAFETY: obe textúry majú rovnaký formát a rozmer; z mapovania sa číta v rozsahu oboch rovín
        unsafe {
            let mut kopia = None;
            self.g.zariadenie.CreateTexture2D(&t, None, Some(&mut kopia))?;
            let kopia: ID3D11Texture2D = kopia.ok_or_else(Error::empty)?;
            k.CopySubresourceRegion(&kopia, 0, 0, 0, 0, &self.textury, u32::from(miesto), Some(&cele));
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            k.Map(&kopia, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let krok = m.RowPitch as usize;
            let mut von = Vec::with_capacity(s * v * 3 / 2);
            for y in 0..v + v / 2 {
                von.extend_from_slice(std::slice::from_raw_parts(m.pData.cast::<u8>().add(y * krok), s));
            }
            k.Unmap(&kopia, 0);
            Ok(von)
        }
    }
}
