// SPDX-License-Identifier: Apache-2.0
//! **Kreslenie snímky videa**: jas a farba (NV12) na RGB v ploche obrazu. Snímka príde z dekodéra karty alebo z pamäte
//! (softvérový dekodér); kreslí sa rovnako.
//!
//! **Prekladaný obraz** (televízia 1080i, 576i) sa kreslí po poliach, takže pohyb má 50 snímok za sekundu a nemá na
//! hranách zuby. Riadky druhého poľa sa dopočítajú podľa pohybu: kde sa od predošlej snímky nič nezmenilo, ostane
//! skutočný riadok (plná ostrosť, nič sa nechveje), kde je pohyb, použije sa priemer susedných riadkov poľa – ten istý
//! výpočet ako `farba::prekladanie::bob`. Rozhodovanie podľa rozdielu rovnakých polí opisuje G. de Haan a E. B. Bellers,
//! Deinterlacing – An Overview, Proceedings of the IEEE 86 (9), 1998.

use super::dekoder::Dekoder;
use super::grafika::Grafika;
use super::shader;
use crate::farby::Matica;
use orchidea_hevc::PopisObrazu;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct3D::{
    D3D_SRV_DIMENSION_TEXTURE2D, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_SAMPLER_DESC,
    D3D11_SHADER_RESOURCE_VIEW_DESC, D3D11_SHADER_RESOURCE_VIEW_DESC_0, D3D11_TEX2D_SRV,
    D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT, ID3D11Buffer,
    ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D,
    ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_NV12, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::core::{Error, Result};

const HODNOTY: &str = r"
cbuffer Hodnoty : register(b0) {
    float4 cervena, zelena, modra;
    float2 zaciatok, mierka;   // vyrez v textúre (0-1) a prevod bodov ciela na neho
    float2 posun_farby;
    float pole;                // parita kresleneho pola
    float porovnat;            // 1 = predosla snimka je k dispozicii
    float4 rozmer;             // dekodovany rozmer a zaciatok vyrezu v bodoch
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

#[repr(C)]
#[derive(Clone, Copy)]
struct Hodnoty {
    farby: [[f32; 4]; 3],
    zaciatok: [f32; 2],
    mierka: [f32; 2],
    posun_farby: [f32; 2],
    pole: f32,
    porovnat: f32,
    rozmer: [f32; 4],
}

/// Pole prekladaného obrazu: párne riadky (0, 2 …) alebo nepárne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pole {
    Horne,
    Dolne,
}

impl Pole {
    pub fn druhe(self) -> Self {
        match self {
            Self::Horne => Self::Dolne,
            Self::Dolne => Self::Horne,
        }
    }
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

struct Snimka {
    zdroj: Zdroj,
    /// jas a farba
    pohlady: [Option<ID3D11ShaderResourceView>; 2],
}

type Program = (ID3D11VertexShader, ID3D11PixelShader);

/// Čo sa pri kreslení nemení s rozmerom videa. Preklad programov trvá desiatky milisekúnd, preto sa robí vopred, nie
/// pri prvej snímke.
#[derive(Clone)]
pub struct Kreslenie {
    g: Grafika,
    cela: Program,
    polia: Program,
    hodnoty: ID3D11Buffer,
    vzorkovac: ID3D11SamplerState,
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
            hodnoty: shader::hodnoty::<Hodnoty>(g)?,
            vzorkovac: vzorkovac.ok_or_else(Error::empty)?,
        })
    }
}

pub struct KresleneVideo {
    k: Kreslenie,
    teraz: Snimka,
    /// predošlá snímka prekladaného obrazu a či v nej už niečo je
    predtym: Option<(Snimka, bool)>,
    /// v `teraz` je už skutočná snímka
    nahrata: bool,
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

fn z_karty(g: &Grafika, (sirka, vyska): (u32, u32)) -> Result<Snimka> {
    let t = textura(g, sirka, vyska, DXGI_FORMAT_NV12)?;
    let pohlady = [pohlad(g, &t, DXGI_FORMAT_R8_UNORM)?, pohlad(g, &t, DXGI_FORMAT_R8G8_UNORM)?];
    Ok(Snimka { zdroj: Zdroj::Karta(t), pohlady })
}

fn z_pamate(g: &Grafika, (sirka, vyska): (u32, u32)) -> Result<Snimka> {
    let jas = textura(g, sirka, vyska, DXGI_FORMAT_R8_UNORM)?;
    let farba = textura(g, sirka.div_ceil(2), vyska.div_ceil(2), DXGI_FORMAT_R8G8_UNORM)?;
    let pohlady = [pohlad(g, &jas, DXGI_FORMAT_R8_UNORM)?, pohlad(g, &farba, DXGI_FORMAT_R8G8_UNORM)?];
    Ok(Snimka { zdroj: Zdroj::Pamat(jas, farba), pohlady })
}

impl KresleneVideo {
    /// Pre snímky z dekodéra karty.
    pub fn z_karty(k: &Kreslenie, sirka: u32, vyska: u32) -> Result<Self> {
        Ok(Self::nove(k, z_karty(&k.g, (sirka, vyska))?, (sirka, vyska)))
    }

    /// Pre snímky z pamäte.
    pub fn z_pamate(k: &Kreslenie, sirka: u32, vyska: u32) -> Result<Self> {
        Ok(Self::nove(k, z_pamate(&k.g, (sirka, vyska))?, (sirka, vyska)))
    }

    fn nove(k: &Kreslenie, teraz: Snimka, rozmer: (u32, u32)) -> Self {
        Self { k: k.clone(), teraz, predtym: None, nahrata: false, rozmer }
    }

    pub fn rozmer(&self) -> (u32, u32) {
        self.rozmer
    }

    pub fn je_z_karty(&self) -> bool {
        matches!(self.teraz.zdroj, Zdroj::Karta(_))
    }

    /// Pred ďalšou snímkou: pri prekladanom obraze si nechá doterajšiu na porovnanie.
    fn odloz(&mut self, prekladana: bool) -> Result<()> {
        if !prekladana {
            self.predtym = None;
        } else {
            let mut nova = match self.predtym.take() {
                Some((s, _)) => s,
                None if self.je_z_karty() => z_karty(&self.k.g, self.rozmer)?,
                None => z_pamate(&self.k.g, self.rozmer)?,
            };
            std::mem::swap(&mut nova, &mut self.teraz);
            self.predtym = Some((nova, self.nahrata));
        }
        self.nahrata = true;
        Ok(())
    }

    /// Prevezme snímku dekodéra karty (kópia v karte); potom sa jej miesto môže pustiť.
    pub fn nahraj_z_karty(&mut self, d: &Dekoder, miesto: u8, prekladana: bool) -> Result<()> {
        let z = d.zadanie();
        if !self.je_z_karty()
            || (z.sirka, z.vyska) != self.rozmer
            || z.format != DXGI_FORMAT_NV12
            || u32::from(miesto) >= z.miest
        {
            return Err(Error::from(E_INVALIDARG));
        }
        self.odloz(prekladana)?;
        if let Zdroj::Karta(t) = &self.teraz.zdroj {
            let cele = D3D11_BOX { right: z.sirka, bottom: z.vyska, back: 1, ..Default::default() };
            let k = &self.k.g.kontext;
            // SAFETY: rovnaký formát aj rozmer, miesto je v poli
            unsafe { k.CopySubresourceRegion(t, 0, 0, 0, 0, d.textury(), u32::from(miesto), Some(&cele)) };
        }
        Ok(())
    }

    /// Prevezme snímku z pamäte. Krátke roviny sa odmietnu.
    pub fn nahraj_z_pamate(&mut self, r: Roviny, prekladana: bool) -> Result<()> {
        let (s, v) = (self.rozmer.0 as usize, self.rozmer.1 as usize);
        let (fs, fv) = (s.div_ceil(2) * 2, v.div_ceil(2));
        let staci = |d: &[u8], krok: usize, s: usize, v: usize| {
            v > 0 && krok >= s && u32::try_from(krok).is_ok() && d.len() >= krok * (v - 1) + s
        };
        if self.je_z_karty() || !staci(r.jas, r.krok_jasu, s, v) || !staci(r.farba, r.krok_farby, fs, fv) {
            return Err(Error::from(E_INVALIDARG));
        }
        self.odloz(prekladana)?;
        if let Zdroj::Pamat(jas, farba) = &self.teraz.zdroj {
            let k = &self.k.g.kontext;
            // SAFETY: dĺžky rovín sú overené vyššie
            unsafe {
                k.UpdateSubresource(jas, 0, None, r.jas.as_ptr().cast(), r.krok_jasu as u32, 0);
                k.UpdateSubresource(farba, 0, None, r.farba.as_ptr().cast(), r.krok_farby as u32, 0);
            }
        }
        Ok(())
    }

    /// Nakreslí poslednú prevzatú snímku (celú alebo jedno jej pole) do cieľa v rozmere viditeľnej časti `okno`
    /// (vľavo, hore, šírka, výška v dekódovanom obraze).
    pub fn kresli(
        &self,
        ciel: &ID3D11RenderTargetView,
        okno: [u32; 4],
        popis: &PopisObrazu,
        pole: Option<Pole>,
    ) {
        let program = if pole.is_some() { &self.k.polia } else { &self.k.cela };
        let predtym = self.predtym.as_ref().filter(|p| p.1).map(|p| p.0.pohlady[0].clone());
        let (s, v) = (self.rozmer.0 as f32, self.rozmer.1 as f32);
        let [x, y, os, ov] = okno.map(|x| x as f32);
        let h = Hodnoty {
            farby: Matica::vyber(popis, okno[3]).cisla(popis.plny_rozsah),
            zaciatok: [x / s, y / v],
            mierka: [1.0 / s, 1.0 / v],
            // vzorky farby ležia vodorovne na párnych stĺpcoch jasu, zvislo medzi riadkami (typ 0 normy)
            posun_farby: [0.5 / s, 0.0],
            pole: if pole == Some(Pole::Dolne) { 1.0 } else { 0.0 },
            porovnat: if predtym.is_some() { 1.0 } else { 0.0 },
            rozmer: [s, v, x, y],
        };
        let vyrez = D3D11_VIEWPORT { Width: os, Height: ov, MaxDepth: 1.0, ..Default::default() };
        let [jas, farba] = self.teraz.pohlady.clone();
        let k = &self.k.g.kontext;
        // SAFETY: všetky objekty patria tomu istému zariadeniu; hodnoty majú rozmer zásobníka
        unsafe {
            k.UpdateSubresource(&self.k.hodnoty, 0, None, (&raw const h).cast(), 0, 0);
            k.OMSetRenderTargets(Some(&[Some(ciel.clone())]), None);
            k.RSSetViewports(Some(&[vyrez]));
            k.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            k.VSSetShader(&program.0, None);
            k.PSSetShader(&program.1, None);
            k.PSSetConstantBuffers(0, Some(&[Some(self.k.hodnoty.clone())]));
            k.PSSetShaderResources(0, Some(&[jas, farba, predtym.flatten()]));
            k.PSSetSamplers(0, Some(&[Some(self.k.vzorkovac.clone())]));
            k.Draw(3, 0);
            // do textúry sa bude zapisovať ďalšia snímka, nesmie ostať pripojená na čítanie
            k.PSSetShaderResources(0, Some(&[None, None, None]));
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

    /// Obrázkový titulok sa zmieša so snímkou na správnom mieste a ďalšie kreslenie už nemieša.
    #[test]
    fn titulky_v_snimke() {
        use crate::windows::titulky::KresleneTitulky;
        use orchidea_formaty::pgs::{ObrazokPgs, Zobrazenie};
        let g = Grafika::nova().unwrap();
        let mut k = KresleneVideo::z_pamate(&Kreslenie::nove(&g).unwrap(), 64, 48).unwrap();
        let (jas, farba) = (vec![200; 64 * 48], vec![128; 64 * 24]);
        k.nahraj_z_pamate(Roviny { jas: &jas, krok_jasu: 64, farba: &farba, krok_farby: 64 }, false).unwrap();
        let p = PopisObrazu::nove(None, true, None);
        let mut t = KresleneTitulky::nove(&g).unwrap();
        // plátno je dvakrát väčšie než obraz; ľavá polovica obrázka kryje, pravá je napoly priehľadná
        let argb = (0..32 * 16).map(|i| if i % 32 < 16 { 0xffff_0000 } else { 0x8000_0000 }).collect();
        let obrazky = vec![ObrazokPgs { x: 16, y: 32, sirka: 32, vyska: 16, argb }];
        t.nastav(&Zobrazenie { pts_ms: 0, video: (128, 96), obrazky }).unwrap();
        let b = body(&g, (64, 48), |c| {
            t.kresli(c, (64, 48));
            k.kresli(c, [0, 0, 64, 48], &p, None);
            t.kresli(c, (64, 48));
        });
        let bod = |x: usize, y: usize| b[y * 64 + x];
        assert_eq!(bod(10, 20), [255, 0, 0]);
        assert!(bod(21, 20).iter().all(|v| v.abs_diff(100) <= 1), "{:?}", bod(21, 20));
        for (x, y) in [(7, 20), (24, 20), (10, 15), (10, 24), (60, 40)] {
            assert_eq!(bod(x, y), [200; 3], "{x},{y}");
        }
    }

    /// Vykreslí snímku mimo obrazovky a vráti body RGB.
    fn vykresli(
        jas: &[u8],
        farba: &[u8],
        (s, v): (u32, u32),
        okno: [u32; 4],
        p: &PopisObrazu,
    ) -> Vec<[u8; 3]> {
        vykresli_pole(&[(jas, farba)], (s, v), okno, p, None)
    }

    /// To isté po niekoľkých snímkach za sebou; vráti poslednú (alebo jej pole).
    fn vykresli_pole(
        snimky: &[(&[u8], &[u8])],
        (s, v): (u32, u32),
        okno: [u32; 4],
        p: &PopisObrazu,
        pole: Option<Pole>,
    ) -> Vec<[u8; 3]> {
        let g = Grafika::nova().unwrap();
        let mut k = KresleneVideo::z_pamate(&Kreslenie::nove(&g).unwrap(), s, v).unwrap();
        for &(jas, farba) in snimky {
            let r = Roviny { jas, krok_jasu: s as usize, farba, krok_farby: s as usize };
            k.nahraj_z_pamate(r, pole.is_some()).unwrap();
        }
        body(&g, (okno[2], okno[3]), |c| k.kresli(c, okno, p, pole))
    }

    /// Čo `kresli` nakreslí do cieľa mimo obrazovky, ako body RGB.
    fn body(g: &Grafika, (cs, cv): (u32, u32), kresli: impl FnOnce(&ID3D11RenderTargetView)) -> Vec<[u8; 3]> {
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
            kresli(&pohlad.unwrap());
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
        let mut k = KresleneVideo::z_pamate(&Kreslenie::nove(&g).unwrap(), 64, 32).unwrap();
        let (jas, farba) = (vec![0; 64 * 32], vec![0; 64 * 16]);
        let r = Roviny { jas: &jas, krok_jasu: 64, farba: &farba, krok_farby: 64 };
        assert!(k.nahraj_z_pamate(r, false).is_ok());
        assert!(k.nahraj_z_pamate(Roviny { jas: &jas[1..], ..r }, false).is_err());
        assert!(k.nahraj_z_pamate(Roviny { krok_farby: 60, ..r }, false).is_err());
    }

    /// Náhodná, ale vždy rovnaká snímka 64 × 48.
    fn sum(zaciatok: u32) -> (Vec<u8>, Vec<u8>) {
        let mut x = zaciatok | 1;
        let mut dalsie = |n: usize| {
            let v = (0..n).map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (16 + x % 220) as u8
            });
            v.collect::<Vec<_>>()
        };
        (dalsie(64 * 48), dalsie(64 * 24))
    }

    fn rovnake(a: &[[u8; 3]], b: &[[u8; 3]], najviac: u8) {
        assert_eq!(a.len(), b.len());
        for (i, (a, b)) in a.iter().zip(b).enumerate() {
            let sedi = a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= najviac);
            assert!(sedi, "bod {},{}: {a:?} namiesto {b:?}", i % 64, i / 64);
        }
    }

    /// Všetko sa hýbe: rovnaký výsledok, ako keď sa polia rozložia referenčným výpočtom a nakreslí sa celá snímka.
    #[test]
    fn pole_v_pohybe_ako_referencny_bob() {
        use orchidea_farba::prekladanie::{self, Rovina, bob};
        let (jas, farba) = sum(7);
        let p = PopisObrazu::nove(Some((1, 1, 1)), true, None);
        let cele = [0, 0, 64, 48];
        // predošlá snímka je iná v každom bode, alebo žiadna nie je
        let ina: (Vec<u8>, Vec<u8>) = (jas.iter().map(|v| v ^ 0x80).collect(), farba.clone());
        for (pole, ref_pole) in
            [(Pole::Horne, prekladanie::Pole::Horne), (Pole::Dolne, prekladanie::Pole::Dolne)]
        {
            let rj = bob(&Rovina { vzorky: &jas, sirka: 64, vyska: 48, krok: 64 }, ref_pole);
            // farba je striedavo Cb a Cr; zvislý priemer je pre obe rovnaký
            let rf = bob(&Rovina { vzorky: &farba, sirka: 64, vyska: 24, krok: 64 }, ref_pole);
            let treba = vykresli(&rj, &rf, (64, 48), cele, &p);
            let bez = vykresli_pole(&[(&jas, &farba)], (64, 48), cele, &p, Some(pole));
            // o jednotku viac než inde: referencia zaokrúhľuje aj medzivýsledok farby
            rovnake(&bez, &treba, 3);
            let po = vykresli_pole(&[(&ina.0, &ina.1), (&jas, &farba)], (64, 48), cele, &p, Some(pole));
            rovnake(&po, &treba, 3);
        }
    }

    /// Nič sa nehýbe: obe polia dajú pôvodnú snímku v plnej ostrosti, aj s orezaním.
    #[test]
    fn nehybny_obraz_ostane_ostry() {
        let (jas, farba) = sum(11);
        let p = PopisObrazu::nove(Some((1, 1, 1)), true, None);
        // šum do 5 úrovní nie je pohyb
        let skoro: Vec<u8> = jas.iter().enumerate().map(|(i, v)| v + (i % 5) as u8).collect();
        let okno = [0, 3, 64, 40];
        let treba = vykresli(&jas, &farba, (64, 48), okno, &p);
        for pole in [Pole::Horne, Pole::Dolne] {
            let ma = vykresli_pole(&[(&skoro, &farba), (&jas, &farba)], (64, 48), okno, &p, Some(pole));
            rovnake(&ma, &treba, 2);
        }
    }
}
