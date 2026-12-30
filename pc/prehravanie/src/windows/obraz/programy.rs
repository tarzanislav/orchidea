// SPDX-License-Identifier: Apache-2.0
//! Programy grafickej karty na kreslenie videa.

use crate::farby::DruhHdr;
use crate::windows::grafika::Grafika;
use crate::windows::shader;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_SAMPLER_DESC, D3D11_TEXTURE_ADDRESS_CLAMP, ID3D11Buffer,
    ID3D11PixelShader, ID3D11SamplerState, ID3D11VertexShader,
};
use windows::core::{Error, Result};

pub(super) const HODNOTY: &str = r"
cbuffer Hodnoty : register(b0) {
    float4 cervena, zelena, modra;
    float2 zaciatok, mierka;   // vyrez v textúre (0-1) a prevod bodov ciela na neho
    float2 posun_farby;
    float pole;                // parita kresleneho pola
    float porovnat;            // 1 = predosla snimka je k dispozicii
    float4 rozmer;             // dekodovany rozmer a zaciatok vyrezu v bodoch
    float4 gamut_r, gamut_g, gamut_b;
};
Texture2D<float> jas : register(t0);
Texture2D<float2> farba : register(t1);
Texture2D<float> predtym : register(t2);
SamplerState linearne : register(s0);

float4 rgb(float y, float2 c) {
    float4 v = float4(y, c, 1);
    return float4(dot(cervena, v), dot(zelena, v), dot(modra, v), 1);
}
";

const CELA: &str = r"
float4 bod(float4 poloha : SV_Position) : SV_Target {
    float2 u = zaciatok + poloha.xy * mierka;
    return rgb(jas.Sample(linearne, u), farba.Sample(linearne, u + posun_farby));
}
";

/// Rozdiel jasu, do ktorého je to ešte šum (5/255), a od ktorého je to určite pohyb (15/255).
const POLIA: &str = r"
static const float SUM = 5.0 / 255, POHYB = 15.0 / 255;

// susedne riadky toho isteho pola; na okraji jediny, ktory je
int2 susedia(int y, int vyska) {
    return int2(y > 0 ? y - 1 : y + 1, y + 1 < vyska ? y + 1 : y - 1);
}

float2 riadok_farby(float x, int y, float vyska) {
    return farba.SampleLevel(linearne, float2(x, (y + 0.5) / vyska), 0);
}

// riadok farby po odstraneni prekladania; hybe = 0 az 1
float2 farba_pola(float x, int y, float vyska, float hybe) {
    y = clamp(y, 0, (int)vyska - 1);
    float2 vlastny = riadok_farby(x, y, vyska);
    if ((y & 1) == (int)pole) return vlastny;
    int2 s = susedia(y, (int)vyska);
    return lerp(vlastny, (riadok_farby(x, s.x, vyska) + riadok_farby(x, s.y, vyska)) / 2, hybe);
}

float4 bod(float4 poloha : SV_Position) : SV_Target {
    int2 p = int2(poloha.xy) + int2(rozmer.zw);
    int2 s = susedia(p.y, (int)rozmer.y);
    float y = jas.Load(int3(p, 0));
    float nad = jas.Load(int3(p.x, s.x, 0)), pod = jas.Load(int3(p.x, s.y, 0));
    float zmena = max(abs(y - predtym.Load(int3(p, 0))),
        max(abs(nad - predtym.Load(int3(p.x, s.x, 0))), abs(pod - predtym.Load(int3(p.x, s.y, 0)))));
    float hybe = porovnat > 0 ? saturate((zmena - SUM) / (POHYB - SUM)) : 1;
    if ((p.y & 1) != (int)pole) y = lerp(y, (nad + pod) / 2, hybe);

    float vyska = ceil(rozmer.y / 2);
    float c = (p.y + 0.5) / 2 - 0.5;
    float x = (p.x + 0.5) / rozmer.x + posun_farby.x;
    float2 f = lerp(farba_pola(x, (int)floor(c), vyska, hybe), farba_pola(x, (int)floor(c) + 1, vyska, hybe), frac(c));
    return rgb(y, f);
}
";

/// HDR; výpočet a tabuľky sú z `farba::hdr`, tu je len ich použitie. Odkiaľ svetlo ide, hovorí [`HDR10`] alebo
/// [`HLG`], kam ide, [`NA_BEZNU`] alebo [`NA_HDR`].
const HDR: &str = r"
Texture1D<float> svetlo : register(t3);  // signal na svetlo
Texture1D<float> faktor : register(t4);  // najvacsia zlozka na nasobok jasu

float z_tabulky(Texture1D<float> t, float e) {
    float x = saturate(e) * 4096;
    int i = min((int)x, 4095);
    return lerp(t.Load(int2(i, 0)), t.Load(int2(i + 1, 0)), x - i);
}

// svetlo v BT.2020, 1 = najviac, co obrazovka ukaze (na beznej biela)
float3 svetlo_bodu(float3 signal);

float3 z_videa(float4 poloha) {
    float2 u = zaciatok + poloha.xy * mierka;
    return svetlo_bodu(saturate(rgb(jas.Sample(linearne, u), farba.Sample(linearne, u + posun_farby)).rgb));
}
";

const NA_BEZNU: &str = r"
float4 bod(float4 poloha : SV_Position) : SV_Target {
    float3 l = z_videa(poloha);
    float3 c = float3(dot(gamut_r.rgb, l), dot(gamut_g.rgb, l), dot(gamut_b.rgb, l));
    // farby mimo BT.709: prilis svetla sa stmavi, zaporna sa odsyti k jasu
    c /= max(1, max(c.r, max(c.g, c.b)));
    float y = max(0, dot(c, float3(0.2126, 0.7152, 0.0722)));
    float najmensia = min(c.r, min(c.g, c.b));
    float t = najmensia < 0 && y > najmensia ? y / (y - najmensia) : 1;
    return float4(pow(saturate(y + t * (c - y)), 1 / 2.4), 1);
}
";

/// Svetlo (1 = 10 000 cd/m²) na signál PQ (SMPTE ST 2084).
pub const PQ: &str = r"
float3 pq(float3 l) {
    float3 x = pow(saturate(l), 2610.0 / 16384);
    return pow((3424.0 / 4096 + 2413.0 / 128 * x) / (1 + 2392.0 / 128 * x), 2523.0 / 32);
}
";

/// Obrazovka so zapnutým HDR; `gamut_r.w` je jej najväčší jas v desaťtisícoch cd/m².
const NA_HDR: &str = r"
float4 bod(float4 poloha : SV_Position) : SV_Target {
    return float4(pq(z_videa(poloha) * gamut_r.w), 1);
}
";

/// Signál PQ: svetlo v cd/m², násobok podľa signálu najväčšej zložky.
const HDR10: &str = r"
float3 svetlo_bodu(float3 e) {
    return float3(z_tabulky(svetlo, e.r), z_tabulky(svetlo, e.g), z_tabulky(svetlo, e.b))
        * z_tabulky(faktor, max(e.r, max(e.g, e.b)));
}
";

/// Signál HLG: svetlo scény, z neho svetlo obrazovky (gama 1,2 podľa jasu), násobok podľa jeho štvrtej odmocniny.
const HLG: &str = r"
float3 svetlo_bodu(float3 e) {
    float3 s = float3(z_tabulky(svetlo, e.r), z_tabulky(svetlo, e.g), z_tabulky(svetlo, e.b));
    s *= pow(saturate(dot(s, float3(0.2627, 0.6780, 0.0593))), 0.2);
    return s * z_tabulky(faktor, sqrt(sqrt(max(s.r, max(s.g, s.b)))));
}
";

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Hodnoty {
    pub farby: [[f32; 4]; 3],
    pub zaciatok: [f32; 2],
    pub mierka: [f32; 2],
    pub posun_farby: [f32; 2],
    pub pole: f32,
    pub porovnat: f32,
    pub rozmer: [f32; 4],
    /// BT.2020 → BT.709 v lineárnom svetle; na HDR obrazovku namiesto toho jej jas (len pri HDR)
    pub gamut: [[f32; 4]; 3],
}

pub type Program = (ID3D11VertexShader, ID3D11PixelShader);

/// Čo sa pri kreslení nemení s rozmerom videa. Preklad programov trvá desiatky milisekúnd, preto sa robí vopred, nie
/// pri prvej snímke.
#[derive(Clone)]
pub struct Kreslenie {
    pub(super) g: Grafika,
    pub(super) cela: Program,
    pub(super) polia: Program,
    pub(super) hdr10: Program,
    pub(super) hlg: Program,
    pub(super) hodnoty: ID3D11Buffer,
    pub(super) vzorkovac: ID3D11SamplerState,
}

impl Kreslenie {
    pub fn nove(g: &Grafika) -> Result<Self> {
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
            g: g.clone(),
            cela: shader::program(g, &format!("{HODNOTY}{CELA}"))?,
            polia: shader::program(g, &format!("{HODNOTY}{POLIA}"))?,
            hdr10: shader::program(g, &format!("{HODNOTY}{HDR}{HDR10}{NA_BEZNU}"))?,
            hlg: shader::program(g, &format!("{HODNOTY}{HDR}{HLG}{NA_BEZNU}"))?,
            hodnoty: shader::hodnoty::<Hodnoty>(g)?,
            vzorkovac: vzorkovac.ok_or_else(Error::empty)?,
        })
    }

    /// Program pre obrazovku so zapnutým HDR; pripraví sa, až keď ho treba, väčšina počítačov taký film nikdy nepustí.
    pub(super) fn na_hdr(&self, druh: DruhHdr) -> Result<Program> {
        let odkial = match druh {
            DruhHdr::Hdr10 => HDR10,
            DruhHdr::Hlg => HLG,
        };
        shader::program(&self.g, &format!("{HODNOTY}{HDR}{odkial}{PQ}{NA_HDR}"))
    }
}
