// SPDX-License-Identifier: Apache-2.0
//! Pohyblivý skúšobný vzor: rovnomerne idúci pás (oko na ňom spozná každé zaseknutie), mriežka a farebné rohy
//! (ukážu, či obraz nie je orezaný). Pri kliku sa rozsvieti rám.

use super::grafika::Grafika;
use super::premietac::Kreslic;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob, ID3DInclude};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BUFFER_DESC, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT, ID3D11Buffer,
    ID3D11DeviceContext, ID3D11PixelShader, ID3D11RenderTargetView, ID3D11VertexShader,
};
use windows::core::{Error, PCSTR, Result, s};

const PROGRAM: &str = r"
cbuffer Stav : register(b0) { float2 rozmer; float posun; float znacka; float cas; float3 nic; };

float4 vrchol(uint i : SV_VertexID) : SV_Position {
    float2 p = float2((i << 1) & 2, i & 2);
    return float4(p.x * 2 - 1, 1 - p.y * 2, 0, 1);
}

float3 roh(float2 p, float3 f) {
    float2 q = min(p, rozmer - p);
    if (max(q.x, q.y) > 60) return f;
    bool vpravo = p.x > rozmer.x / 2, dole = p.y > rozmer.y / 2;
    if (dole) return vpravo ? float3(.82, .71, .24) : float3(.24, .35, .78);
    return vpravo ? float3(.24, .71, .35) : float3(.78, .24, .24);
}

float4 bod(float4 poloha : SV_Position) : SV_Target {
    float2 p = poloha.xy, u = p / rozmer;
    float v = sin(u.x * 5 + cas) + sin(u.y * 4 - cas * .7) + sin((u.x + u.y) * 3 + cas * .4);
    float3 f = lerp(float3(.16, .10, .34), float3(.10, .42, .46), v / 6 + .5);
    float2 m = abs(frac(p / 120) - .5);
    f += .05 * step(.49, max(m.x, m.y));
    float d = abs(p.x - posun);
    f = lerp(f, float3(.96, .62, .30), step(min(d, rozmer.x - d), 14));
    float o = min(min(p.x, p.y), min(rozmer.x - p.x, rozmer.y - p.y));
    f = lerp(f, float3(.98, .86, .35), znacka * step(o, 28));
    return float4(roh(p, f), 1);
}
";

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Hodnoty {
    rozmer: [f32; 2],
    posun: f32,
    znacka: f32,
    cas: f32,
    nic: [f32; 3],
}

pub struct Vzor {
    vrchol: ID3D11VertexShader,
    bod: ID3D11PixelShader,
    hodnoty: ID3D11Buffer,
    video: (u32, u32),
}

fn preloz(vstup: PCSTR, druh: PCSTR) -> Result<Vec<u8>> {
    let mut kod: Option<ID3DBlob> = None;
    // SAFETY: zdroj je platný text s uvedenou dĺžkou; výsledok sa skopíruje, kým blok žije
    unsafe {
        D3DCompile(
            PROGRAM.as_ptr().cast(),
            PROGRAM.len(),
            None,
            None,
            None::<&ID3DInclude>,
            vstup,
            druh,
            0,
            0,
            &mut kod,
            None,
        )?;
        let kod = kod.ok_or_else(Error::empty)?;
        Ok(std::slice::from_raw_parts(kod.GetBufferPointer().cast::<u8>(), kod.GetBufferSize()).to_vec())
    }
}

impl Vzor {
    pub fn novy(g: &Grafika, video: (u32, u32)) -> Result<Self> {
        let (mut vrchol, mut bod, mut hodnoty) = (None, None, None);
        let opis = D3D11_BUFFER_DESC {
            ByteWidth: size_of::<Hodnoty>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        // SAFETY: preložený kód pochádza z prekladača systému, výstupy sú platné premenné
        unsafe {
            let k = preloz(s!("vrchol"), s!("vs_4_0"))?;
            g.zariadenie.CreateVertexShader(&k, None, Some(&mut vrchol))?;
            let k = preloz(s!("bod"), s!("ps_4_0"))?;
            g.zariadenie.CreatePixelShader(&k, None, Some(&mut bod))?;
            g.zariadenie.CreateBuffer(&opis, None, Some(&mut hodnoty))?;
        }
        Ok(Self {
            vrchol: vrchol.ok_or_else(Error::empty)?,
            bod: bod.ok_or_else(Error::empty)?,
            hodnoty: hodnoty.ok_or_else(Error::empty)?,
            video,
        })
    }
}

impl Kreslic for Vzor {
    fn kresli(&mut self, k: &ID3D11DeviceContext, ciel: &ID3D11RenderTargetView, snimka: u64, znacka: bool) {
        let (s, v) = (self.video.0 as f32, self.video.1 as f32);
        let h = Hodnoty {
            rozmer: [s, v],
            posun: ((snimka * 8) % u64::from(self.video.0.max(1))) as f32,
            znacka: f32::from(u8::from(znacka)),
            // perióda všetkých zložiek vzoru je 20 π, dlhý beh preto nestráca presnosť
            cas: ((snimka as f64 / 60.0) % (20.0 * std::f64::consts::PI)) as f32,
            nic: [0.0; 3],
        };
        let vyrez = D3D11_VIEWPORT { Width: s, Height: v, MaxDepth: 1.0, ..Default::default() };
        // SAFETY: všetky objekty patria tomu istému zariadeniu; hodnoty majú rozmer zásobníka
        unsafe {
            k.UpdateSubresource(&self.hodnoty, 0, None, (&raw const h).cast(), 0, 0);
            k.OMSetRenderTargets(Some(&[Some(ciel.clone())]), None);
            k.RSSetViewports(Some(&[vyrez]));
            k.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            k.VSSetShader(&self.vrchol, None);
            k.PSSetShader(&self.bod, None);
            k.PSSetConstantBuffers(0, Some(&[Some(self.hodnoty.clone())]));
            k.Draw(3, 0);
        }
    }
}
