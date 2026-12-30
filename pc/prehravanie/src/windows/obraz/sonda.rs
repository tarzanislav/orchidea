// SPDX-License-Identifier: Apache-2.0
//! Najjasnejší bod každého stĺpca a riadka snímky, aby sa dali nájsť čierne pruhy ([`crate::pruhy`]). Spočíta ich karta
//! a do pamäte príde len pár tisíc bajtov. Prehrávanie na výsledok nečaká, vyzdvihne si ho pri ďalšej snímke.

use super::programy::{HODNOTY, Hodnoty, Program};
use super::{KresleneVideo, Kreslenie};
use crate::windows::shader;
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11_VIEWPORT,
    ID3D11RenderTargetView, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8_UNORM, DXGI_SAMPLE_DESC};
use windows::core::{Error, Result};

/// Horný riadok výsledku sú stĺpce obrazu, dolný riadky; z každého sa pozrie 128 bodov.
const NAJJASNEJSIE: &str = r"
static const int BODOV = 128;

float4 bod(float4 poloha : SV_Position) : SV_Target {
    bool riadky = poloha.y > 1;
    int i = (int)poloha.x;
    int2 dlzka = int2(rozmer.xy), od = int2(rozmer.zw);
    float najviac = 0;
    if (i < (riadky ? dlzka.y : dlzka.x)) {
        for (int n = 0; n < BODOV; n++) {
            int k = (2 * n + 1) * (riadky ? dlzka.x : dlzka.y) / (2 * BODOV);
            najviac = max(najviac, jas.Load(int3(od + (riadky ? int2(k, i) : int2(i, k)), 0)));
        }
    }
    return najviac;
}
";

pub struct Sonda {
    k: Kreslenie,
    program: Program,
    /// rozmer viditeľného obrazu, na ktorý je pripravená
    rozmer: (u32, u32),
    vysledok: ID3D11Texture2D,
    ciel: ID3D11RenderTargetView,
    kopia: ID3D11Texture2D,
    /// karta počíta a výsledok ešte nikto neprevzal
    caka: bool,
}

impl Sonda {
    pub fn nova(k: &Kreslenie, rozmer: (u32, u32)) -> Result<Self> {
        let mut t = D3D11_TEXTURE2D_DESC {
            Width: rozmer.0.max(rozmer.1),
            Height: 2,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        let (mut vysledok, mut ciel, mut kopia) = (None, None, None);
        // SAFETY: platné opisy a výstupy
        let (vysledok, ciel, kopia) = unsafe {
            k.g.zariadenie.CreateTexture2D(&t, None, Some(&mut vysledok))?;
            let vysledok = vysledok.ok_or_else(Error::empty)?;
            k.g.zariadenie.CreateRenderTargetView(&vysledok, None, Some(&mut ciel))?;
            (t.Usage, t.BindFlags, t.CPUAccessFlags) =
                (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
            k.g.zariadenie.CreateTexture2D(&t, None, Some(&mut kopia))?;
            (vysledok, ciel.ok_or_else(Error::empty)?, kopia.ok_or_else(Error::empty)?)
        };
        let program = shader::program(&k.g, &format!("{HODNOTY}{NAJJASNEJSIE}"))?;
        Ok(Self { k: k.clone(), program, rozmer, vysledok, ciel, kopia, caka: false })
    }

    pub fn rozmer(&self) -> (u32, u32) {
        self.rozmer
    }

    pub fn caka(&self) -> bool {
        self.caka
    }

    /// Karta dostane za úlohu preskúmať časť `okno` poslednej prevzatej snímky.
    pub fn zadaj(&mut self, v: &KresleneVideo, [x, y, s, vy]: [u32; 4]) {
        let h = Hodnoty { rozmer: [s, vy, x, y].map(|x| x as f32), ..Hodnoty::default() };
        let sirka = self.rozmer.0.max(self.rozmer.1) as f32;
        let vyrez = D3D11_VIEWPORT { Width: sirka, Height: 2.0, MaxDepth: 1.0, ..Default::default() };
        let k = &self.k.g.kontext;
        // SAFETY: všetky objekty patria tomu istému zariadeniu; hodnoty majú rozmer zásobníka
        unsafe {
            k.UpdateSubresource(&self.k.hodnoty, 0, None, (&raw const h).cast(), 0, 0);
            k.OMSetRenderTargets(Some(&[Some(self.ciel.clone())]), None);
            k.RSSetViewports(Some(&[vyrez]));
            k.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            k.VSSetShader(&self.program.0, None);
            k.PSSetShader(&self.program.1, None);
            k.PSSetConstantBuffers(0, Some(&[Some(self.k.hodnoty.clone())]));
            k.PSSetShaderResources(0, Some(&[v.teraz.pohlady[0].clone()]));
            k.Draw(3, 0);
            k.PSSetShaderResources(0, Some(&[None]));
            k.OMSetRenderTargets(None, None);
            k.CopyResource(&self.kopia, &self.vysledok);
        }
        self.caka = true;
    }

    /// Stĺpce a riadky, ak je karta hotová; inak `None` a treba sa spýtať neskôr.
    pub fn vezmi(&mut self) -> Option<[Vec<u8>; 2]> {
        if !self.caka {
            return None;
        }
        let k = &self.k.g.kontext;
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        let nestoj = D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32;
        // SAFETY: číta sa v rozsahu textúry, kým je mapovaná; oba rozmery sú najviac jej šírka
        unsafe {
            k.Map(&self.kopia, 0, D3D11_MAP_READ, nestoj, Some(&mut m)).ok()?;
            let rad = |y: usize, n: u32| {
                let r = m.pData.cast::<u8>().add(y * m.RowPitch as usize);
                std::slice::from_raw_parts(r, n as usize).to_vec()
            };
            let v = [rad(0, self.rozmer.0), rad(1, self.rozmer.1)];
            k.Unmap(&self.kopia, 0);
            self.caka = false;
            Some(v)
        }
    }
}
