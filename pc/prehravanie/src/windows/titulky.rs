// SPDX-License-Identifier: Apache-2.0
//! **Obrázkové titulky** nad snímkou videa: každý obrázok je malá textúra, ktorú karta zmieša s hotovým obrazom.

use super::grafika::Grafika;
use super::obraz::programy::{PQ, Program};
use super::shader;
use crate::umiestnenie::{miesto_dvd, miesto_titulkov, miesto_vysielania};
use crate::vystup::{ObrazoveTitulky, Ulozenie};
use orchidea_farba::hdr::{BIELA_SDR_CD_M2, matica_709_2020};
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE,
    D3D11_BLEND_OP_ADD, D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_FILTER_MIN_MAG_MIP_LINEAR,
    D3D11_RENDER_TARGET_BLEND_DESC, D3D11_SAMPLER_DESC, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE_ADDRESS_CLAMP,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_IMMUTABLE, D3D11_VIEWPORT, ID3D11BlendState, ID3D11Buffer,
    ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::core::{Error, Result};

const VSTUP: &str = r"
cbuffer Miesto : register(b0) { float4 miesto; };
Texture2D<float4> obrazok : register(t0);
SamplerState linearne : register(s0);
";

const PROGRAM: &str = r"
float4 bod(float4 poloha : SV_Position) : SV_Target {
    return obrazok.Sample(linearne, (poloha.xy - miesto.xy) / miesto.zw);
}
";

/// Obrazovka so zapnutým HDR: bežná farba na signál PQ, biela s jasom 203 cd/m² (`farba::hdr::sdr_na_hdr`).
const PROGRAM_HDR: &str = r"
float4 bod(float4 poloha : SV_Position) : SV_Target {
    float4 f = obrazok.Sample(linearne, (poloha.xy - miesto.xy) / miesto.zw);
    if (f.a <= 0) return 0;
    float3 l = pow(saturate(f.rgb / f.a), 2.4);
    return float4(pq(mul(NA_2020, l) * BIELA) * f.a, f.a);
}
";

fn program_hdr() -> String {
    let m = matica_709_2020().map(|r| r.map(|x| format!("{x:.7}")).join(", ")).join(", ");
    let biela = BIELA_SDR_CD_M2 / 10_000.0;
    let stale =
        format!("static const float3x3 NA_2020 = {{ {m} }};\nstatic const float BIELA = {biela:.7};\n");
    format!("{VSTUP}{stale}{PQ}{PROGRAM_HDR}")
}

struct Obrazok {
    pohlad: ID3D11ShaderResourceView,
    /// v plátne titulkov: vľavo, hore, šírka, výška
    miesto: [u32; 4],
}

pub struct KresleneTitulky {
    g: Grafika,
    bezne: Program,
    /// pre obrazovku so zapnutým HDR; pripraví sa, až keď ho treba
    hdr: Option<Program>,
    miesto: ID3D11Buffer,
    vzorkovac: ID3D11SamplerState,
    miesanie: ID3D11BlendState,
    platno: (u32, u32),
    ulozenie: Ulozenie,
    obrazky: Vec<Obrazok>,
}

/// Farba násobená krytím; na priehľadnom okraji potom pri zmenšení nevznikne tmavý lem.
fn s_krytim(argb: u32) -> u32 {
    let a = argb >> 24;
    let z = |posun: u32| ((((argb >> posun) & 255) * a + 127) / 255) << posun;
    (a << 24) | z(16) | z(8) | z(0)
}

impl KresleneTitulky {
    pub fn nove(g: &Grafika) -> Result<Self> {
        let o = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        let mut m = D3D11_BLEND_DESC::default();
        m.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let (mut vzorkovac, mut miesanie) = (None, None);
        // SAFETY: platné opisy a výstupy
        unsafe {
            g.zariadenie.CreateSamplerState(&o, Some(&mut vzorkovac))?;
            g.zariadenie.CreateBlendState(&m, Some(&mut miesanie))?;
        }
        Ok(Self {
            g: g.clone(),
            bezne: shader::program(g, &format!("{VSTUP}{PROGRAM}"))?,
            hdr: None,
            miesto: shader::hodnoty::<[f32; 4]>(g)?,
            vzorkovac: vzorkovac.ok_or_else(Error::empty)?,
            miesanie: miesanie.ok_or_else(Error::empty)?,
            platno: (0, 0),
            ulozenie: Ulozenie::default(),
            obrazky: Vec::new(),
        })
    }

    /// Vymení obrázky za nové; bez obrázkov titulky zmaže.
    pub fn nastav(&mut self, z: &ObrazoveTitulky) -> Result<()> {
        self.obrazky.clear();
        (self.platno, self.ulozenie) = (z.platno, z.ulozenie);
        for o in &z.obrazky {
            let (s, v) = (u32::from(o.sirka), u32::from(o.vyska));
            if s == 0 || v == 0 || o.argb.len() != s as usize * v as usize {
                continue;
            }
            let body: Vec<u32> = o.argb.iter().map(|&b| s_krytim(b)).collect();
            let opis = D3D11_TEXTURE2D_DESC {
                Width: s,
                Height: v,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            let data = D3D11_SUBRESOURCE_DATA {
                pSysMem: body.as_ptr().cast(),
                SysMemPitch: s * 4,
                SysMemSlicePitch: 0,
            };
            let (mut t, mut p) = (None, None);
            // SAFETY: dĺžka bodov je overená vyššie, textúra si ich skopíruje hneď
            unsafe {
                self.g.zariadenie.CreateTexture2D(&opis, Some(&data), Some(&mut t))?;
                let t: ID3D11Texture2D = t.ok_or_else(Error::empty)?;
                self.g.zariadenie.CreateShaderResourceView(&t, None, Some(&mut p))?;
            }
            let miesto = [u32::from(o.x), u32::from(o.y), s, v];
            self.obrazky.push(Obrazok { pohlad: p.ok_or_else(Error::empty)?, miesto });
        }
        Ok(())
    }

    /// Nakreslí obrázky do hotovej snímky s rozmerom `obraz`; `na_hdr` = snímka je pre obrazovku so zapnutým HDR.
    pub fn kresli(&mut self, ciel: &ID3D11RenderTargetView, obraz: (u32, u32), na_hdr: bool) {
        if na_hdr && self.hdr.is_none() && !self.obrazky.is_empty() {
            self.hdr = shader::program(&self.g, &program_hdr()).ok();
        }
        let program = self.hdr.as_ref().filter(|_| na_hdr).unwrap_or(&self.bezne);
        let k = &self.g.kontext;
        let miesto = match self.ulozenie {
            Ulozenie::Sirka => miesto_titulkov,
            Ulozenie::CelyObraz => miesto_vysielania,
            Ulozenie::Dvd => miesto_dvd,
        };
        for o in &self.obrazky {
            let m = miesto(self.platno, obraz, o.miesto);
            let vyrez = D3D11_VIEWPORT {
                TopLeftX: m[0],
                TopLeftY: m[1],
                Width: m[2],
                Height: m[3],
                MaxDepth: 1.0,
                ..Default::default()
            };
            // SAFETY: všetky objekty patria tomu istému zariadeniu; miešanie sa po každom obrázku vypne
            unsafe {
                k.UpdateSubresource(&self.miesto, 0, None, (&raw const m).cast(), 0, 0);
                k.OMSetRenderTargets(Some(&[Some(ciel.clone())]), None);
                k.OMSetBlendState(&self.miesanie, None, u32::MAX);
                k.RSSetViewports(Some(&[vyrez]));
                k.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                k.VSSetShader(&program.0, None);
                k.PSSetShader(&program.1, None);
                k.PSSetConstantBuffers(0, Some(&[Some(self.miesto.clone())]));
                k.PSSetShaderResources(0, Some(&[Some(o.pohlad.clone())]));
                k.PSSetSamplers(0, Some(&[Some(self.vzorkovac.clone())]));
                k.Draw(3, 0);
                k.OMSetBlendState(None, None, u32::MAX);
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn krytie() {
        assert_eq!(s_krytim(0xffab_cdef), 0xffab_cdef);
        assert_eq!(s_krytim(0x00ff_ffff), 0);
        assert_eq!(s_krytim(0x80ff_0040), 0x8080_0020);
    }
}
