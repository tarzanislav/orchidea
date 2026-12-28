// SPDX-License-Identifier: Apache-2.0
//! **Kreslenie snímky videa**: jas a farba (NV12) na RGB v ploche obrazu. Snímka príde z dekodéra karty alebo z pamäte
//! (softvérový dekodér); kreslí sa rovnako.

use super::dekoder::Dekoder;
use super::grafika::Grafika;
use super::shader;
use crate::farby::Matica;
use orchidea_hevc::PopisObrazu;
use windows::Win32::Graphics::Direct3D::{
    D3D_SRV_DIMENSION_TEXTURE2D, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_SAMPLER_DESC,
    D3D11_SHADER_RESOURCE_VIEW_DESC, D3D11_SHADER_RESOURCE_VIEW_DESC_0, D3D11_TEX2D_SRV,
    D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT, ID3D11Buffer,
    ID3D11DeviceContext, ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState,
    ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_NV12, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::core::{Error, Result};

const PROGRAM: &str = r"
cbuffer Hodnoty : register(b0) {
    float4 cervena, zelena, modra;
    float2 zaciatok, mierka;   // vyrez v textúre (0-1) a prevod bodov ciela na neho
    float2 posun_farby, nic;
};
Texture2D<float> jas : register(t0);
Texture2D<float2> farba : register(t1);
SamplerState linearne : register(s0);

float4 bod(float4 poloha : SV_Position) : SV_Target {
    float2 u = zaciatok + poloha.xy * mierka;
    float4 v = float4(jas.Sample(linearne, u), farba.Sample(linearne, u + posun_farby), 1);
    return float4(dot(cervena, v), dot(zelena, v), dot(modra, v), 1);
}
";

#[repr(C)]
#[derive(Clone, Copy)]
struct Hodnoty {
    farby: [[f32; 4]; 3],
    zaciatok: [f32; 2],
    mierka: [f32; 2],
    posun_farby: [f32; 2],
    nic: [f32; 2],
}

/// Snímka v pamäti: roviny s krokom riadkov v bajtoch.
#[derive(Debug, Clone, Copy)]
pub struct Roviny<'a> {
    pub jas: &'a [u8],
    pub krok_jasu: usize,
    /// striedavo Cb a Cr, polovičné rozmery
    pub farba: &'a [u8],
    pub krok_farby: usize,
}

/// Textúry, z ktorých sa kreslí.
enum Zdroj {
    /// jedna textúra NV12 (kópia snímky dekodéra karty)
    Karta(ID3D11Texture2D),
    /// samostatné textúry jasu a farby
    Pamat(ID3D11Texture2D, ID3D11Texture2D),
}

pub struct KresleneVideo {
    vrchol: ID3D11VertexShader,
    bod: ID3D11PixelShader,
    hodnoty: ID3D11Buffer,
    vzorkovac: ID3D11SamplerState,
    zdroj: Zdroj,
    pohlady: [Option<ID3D11ShaderResourceView>; 2],
    /// dekódované rozmery
    rozmer: (u32, u32),
}

fn textura(g: &Grafika, sirka: u32, vyska: u32, format: DXGI_FORMAT) -> Result<ID3D11Texture2D> {
    let t = D3D11_TEXTURE2D_DESC {
        Width: sirka,
        Height: vyska,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let mut v = None;
    // SAFETY: platný opis a výstup
    unsafe { g.zariadenie.CreateTexture2D(&t, None, Some(&mut v))? };
    v.ok_or_else(Error::empty)
}

fn pohlad(g: &Grafika, t: &ID3D11Texture2D, format: DXGI_FORMAT) -> Result<Option<ID3D11ShaderResourceView>> {
    let o = D3D11_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D,
        Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1 },
        },
    };
    let mut p = None;
    // SAFETY: platná textúra, opis a výstup; pri NV12 vyberá formát pohľadu rovinu
    unsafe { g.zariadenie.CreateShaderResourceView(t, Some(&o), Some(&mut p))? };
    Ok(p)
}

impl KresleneVideo {
    /// Pre snímky z dekodéra karty.
    pub fn z_karty(g: &Grafika, sirka: u32, vyska: u32) -> Result<Self> {
        let t = textura(g, sirka, vyska, DXGI_FORMAT_NV12)?;
        let pohlady = [pohlad(g, &t, DXGI_FORMAT_R8_UNORM)?, pohlad(g, &t, DXGI_FORMAT_R8G8_UNORM)?];
        Self::nove(g, Zdroj::Karta(t), pohlady, (sirka, vyska))
    }

    /// Pre snímky z pamäte.
    pub fn z_pamate(g: &Grafika, sirka: u32, vyska: u32) -> Result<Self> {
        let jas = textura(g, sirka, vyska, DXGI_FORMAT_R8_UNORM)?;
        let farba = textura(g, sirka.div_ceil(2), vyska.div_ceil(2), DXGI_FORMAT_R8G8_UNORM)?;
        let pohlady = [pohlad(g, &jas, DXGI_FORMAT_R8_UNORM)?, pohlad(g, &farba, DXGI_FORMAT_R8G8_UNORM)?];
        Self::nove(g, Zdroj::Pamat(jas, farba), pohlady, (sirka, vyska))
    }

    fn nove(
        g: &Grafika,
        zdroj: Zdroj,
        pohlady: [Option<ID3D11ShaderResourceView>; 2],
        rozmer: (u32, u32),
    ) -> Result<Self> {
        let (vrchol, bod) = shader::program(g, PROGRAM)?;
        let o = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        let mut vzorkovac = None;
        // SAFETY: platný opis a výstup
        unsafe { g.zariadenie.CreateSamplerState(&o, Some(&mut vzorkovac))? };
        Ok(Self {
            vrchol,
            bod,
            hodnoty: shader::hodnoty::<Hodnoty>(g)?,
            vzorkovac: vzorkovac.ok_or_else(Error::empty)?,
            zdroj,
            pohlady,
            rozmer,
        })
    }

    pub fn rozmer(&self) -> (u32, u32) {
        self.rozmer
    }

    pub fn je_z_karty(&self) -> bool {
        matches!(self.zdroj, Zdroj::Karta(_))
    }

    /// Prevezme snímku dekodéra karty (kópia v karte); potom sa jej miesto môže pustiť.
    pub fn nahraj_z_karty(&self, k: &ID3D11DeviceContext, d: &Dekoder, miesto: u8) {
        let Zdroj::Karta(t) = &self.zdroj else { return };
        let z = d.zadanie();
        if (z.sirka, z.vyska) != self.rozmer || z.format != DXGI_FORMAT_NV12 || u32::from(miesto) >= z.miest {
            return;
        }
        let cele = D3D11_BOX { right: z.sirka, bottom: z.vyska, back: 1, ..Default::default() };
        // SAFETY: rovnaký formát aj rozmer, miesto je v poli
        unsafe { k.CopySubresourceRegion(t, 0, 0, 0, 0, d.textury(), u32::from(miesto), Some(&cele)) };
    }

    /// Prevezme snímku z pamäte. Krátke roviny sa odmietnu.
    pub fn nahraj_z_pamate(&self, k: &ID3D11DeviceContext, r: Roviny) -> bool {
        let Zdroj::Pamat(jas, farba) = &self.zdroj else { return false };
        let (s, v) = (self.rozmer.0 as usize, self.rozmer.1 as usize);
        let (fs, fv) = (s.div_ceil(2) * 2, v.div_ceil(2));
        let staci = |d: &[u8], krok: usize, s: usize, v: usize| {
            v > 0 && krok >= s && u32::try_from(krok).is_ok() && d.len() >= krok * (v - 1) + s
        };
        if !staci(r.jas, r.krok_jasu, s, v) || !staci(r.farba, r.krok_farby, fs, fv) {
            return false;
        }
        // SAFETY: dĺžky rovín sú overené vyššie
        unsafe {
            k.UpdateSubresource(jas, 0, None, r.jas.as_ptr().cast(), r.krok_jasu as u32, 0);
            k.UpdateSubresource(farba, 0, None, r.farba.as_ptr().cast(), r.krok_farby as u32, 0);
        }
        true
    }

    /// Nakreslí poslednú prevzatú snímku do cieľa s rozmerom `ciel_rozmer`. `okno` = viditeľná časť dekódovaného obrazu
    /// (vľavo, hore, šírka, výška).
    pub fn kresli(
        &self,
        k: &ID3D11DeviceContext,
        ciel: &ID3D11RenderTargetView,
        ciel_rozmer: (u32, u32),
        okno: [u32; 4],
        popis: &PopisObrazu,
    ) {
        let (s, v) = (self.rozmer.0 as f32, self.rozmer.1 as f32);
        let (cs, cv) = (ciel_rozmer.0 as f32, ciel_rozmer.1 as f32);
        let [x, y, os, ov] = okno.map(|x| x as f32);
        let h = Hodnoty {
            farby: Matica::vyber(popis, okno[3]).cisla(popis.plny_rozsah),
            zaciatok: [x / s, y / v],
            mierka: [os / s / cs, ov / v / cv],
            // vzorky farby ležia vodorovne na párnych stĺpcoch jasu, zvislo medzi riadkami (typ 0 normy)
            posun_farby: [0.5 / s, 0.0],
            nic: [0.0; 2],
        };
        let vyrez = D3D11_VIEWPORT { Width: cs, Height: cv, MaxDepth: 1.0, ..Default::default() };
        // SAFETY: všetky objekty patria tomu istému zariadeniu; hodnoty majú rozmer zásobníka
        unsafe {
            k.UpdateSubresource(&self.hodnoty, 0, None, (&raw const h).cast(), 0, 0);
            k.OMSetRenderTargets(Some(&[Some(ciel.clone())]), None);
            k.RSSetViewports(Some(&[vyrez]));
            k.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            k.VSSetShader(&self.vrchol, None);
            k.PSSetShader(&self.bod, None);
            k.PSSetConstantBuffers(0, Some(&[Some(self.hodnoty.clone())]));
            k.PSSetShaderResources(0, Some(&self.pohlady));
            k.PSSetSamplers(0, Some(&[Some(self.vzorkovac.clone())]));
            k.Draw(3, 0);
            // do textúry sa bude zapisovať ďalšia snímka, nesmie ostať pripojená na čítanie
            k.PSSetShaderResources(0, Some(&[None, None]));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
        D3D11_USAGE_STAGING,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

    /// Vykreslí snímku mimo obrazovky a vráti body RGB.
    fn vykresli(
        jas: &[u8],
        farba: &[u8],
        (s, v): (u32, u32),
        okno: [u32; 4],
        p: &PopisObrazu,
    ) -> Vec<[u8; 3]> {
        let g = Grafika::nova().unwrap();
        let k = KresleneVideo::z_pamate(&g, s, v).unwrap();
        assert!(k.nahraj_z_pamate(
            &g.kontext,
            Roviny { jas, krok_jasu: s as usize, farba, krok_farby: s as usize }
        ));
        let (cs, cv) = (okno[2], okno[3]);
        let mut t = D3D11_TEXTURE2D_DESC {
            Width: cs,
            Height: cv,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        // SAFETY: skúška; opisy a výstupy sú platné, číta sa v rozsahu textúry
        unsafe {
            let (mut ciel, mut pohlad, mut kopia) = (None, None, None);
            g.zariadenie.CreateTexture2D(&t, None, Some(&mut ciel)).unwrap();
            let ciel: ID3D11Texture2D = ciel.unwrap();
            g.zariadenie.CreateRenderTargetView(&ciel, None, Some(&mut pohlad)).unwrap();
            k.kresli(&g.kontext, &pohlad.unwrap(), (cs, cv), okno, p);
            (t.Usage, t.BindFlags, t.CPUAccessFlags) =
                (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
            g.zariadenie.CreateTexture2D(&t, None, Some(&mut kopia)).unwrap();
            let kopia: ID3D11Texture2D = kopia.unwrap();
            g.kontext.CopyResource(&kopia, &ciel);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            g.kontext.Map(&kopia, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
            (0..cv as usize)
                .flat_map(|y| {
                    let r = m.pData.cast::<u8>().add(y * m.RowPitch as usize);
                    let r = std::slice::from_raw_parts(r, cs as usize * 4);
                    r.chunks_exact(4).map(|b| [b[2], b[1], b[0]]).collect::<Vec<_>>()
                })
                .collect()
        }
    }

    #[test]
    fn farby_karty_sedia_s_vypoctom() {
        // 16 × 16 plôch po 8 × 8 bodov, každá s inou farbou; stred plochy nemá susedov inej farby
        let (s, v) = (128u32, 128u32);
        let farba_plochy = |x: usize, y: usize| {
            let i = (y / 8 * 16 + x / 8) as u32;
            [(16 + i * 7 % 220) as u8, (16 + i * 13 % 225) as u8, (16 + i * 29 % 225) as u8]
        };
        let jas: Vec<u8> = (0..128 * 128).map(|i| farba_plochy(i % 128, i / 128)[0]).collect();
        let farba: Vec<u8> = (0..64 * 64)
            .flat_map(|i| {
                let f = farba_plochy(i % 64 * 2, i / 64 * 2);
                [f[1], f[2]]
            })
            .collect();
        for (kod, plny, m) in [
            (1, false, Matica::Bt709),
            (6, false, Matica::Bt601),
            (9, false, Matica::Bt2020),
            (1, true, Matica::Bt709),
        ] {
            let p = PopisObrazu::nove(Some((1, 1, kod)), plny, None);
            let b = vykresli(&jas, &farba, (s, v), [0, 0, s, v], &p);
            for y in (4..128).step_by(8) {
                for x in (4..128).step_by(8) {
                    let (ma, treba) = (b[y * 128 + x], m.rgb(plny, farba_plochy(x, y)));
                    assert!(
                        ma.iter().zip(&treba).all(|(a, b)| a.abs_diff(*b) <= 1),
                        "{m:?} {x},{y}: {ma:?} namiesto {treba:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn orezanie_a_ostrost() {
        // stĺpce jasu sú bez zväčšenia presne tie isté body: žiadne rozmazanie, orezanie o 4 body vľavo
        let (s, v) = (64u32, 32u32);
        let jas: Vec<u8> = (0..64 * 32).map(|i| if i % 64 % 2 == 0 { 40 } else { 200 }).collect();
        let farba = vec![128u8; 64 * 16];
        let p = PopisObrazu::nove(None, true, None);
        let b = vykresli(&jas, &farba, (s, v), [4, 2, 48, 20], &p);
        assert_eq!(b.len(), 48 * 20);
        for (i, b) in b.iter().enumerate() {
            let treba = if i % 48 % 2 == 0 { 40u8 } else { 200 };
            assert!(b.iter().all(|x| x.abs_diff(treba) <= 1), "bod {i}: {b:?}");
        }
    }

    #[test]
    fn kratke_roviny_sa_odmietnu() {
        let g = Grafika::nova().unwrap();
        let k = KresleneVideo::z_pamate(&g, 64, 32).unwrap();
        let (jas, farba) = (vec![0; 64 * 32], vec![0; 64 * 16]);
        let r = Roviny { jas: &jas, krok_jasu: 64, farba: &farba, krok_farby: 64 };
        assert!(k.nahraj_z_pamate(&g.kontext, r));
        assert!(!k.nahraj_z_pamate(&g.kontext, Roviny { jas: &jas[1..], ..r }));
        assert!(!k.nahraj_z_pamate(&g.kontext, Roviny { krok_farby: 60, ..r }));
    }
}
