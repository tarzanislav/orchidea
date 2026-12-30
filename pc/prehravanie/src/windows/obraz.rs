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
use crate::farby::{DruhHdr, Hlbka, Matica, hdr};
use orchidea_farba::hdr::{Parametre, PrevodHdr, TabulkyHlg};
use orchidea_hevc::PopisObrazu;
pub use programy::Kreslenie;
use programy::{Hodnoty, Program};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct3D::{
    D3D_SRV_DIMENSION_TEXTURE2D, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_SHADER_RESOURCE_VIEW_DESC,
    D3D11_SHADER_RESOURCE_VIEW_DESC_0, D3D11_SUBRESOURCE_DATA, D3D11_TEX2D_SRV, D3D11_TEXTURE1D_DESC,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_IMMUTABLE, D3D11_VIEWPORT, ID3D11RenderTargetView,
    ID3D11ShaderResourceView, ID3D11Texture1D, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_NV12, DXGI_FORMAT_P010, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM,
    DXGI_FORMAT_R16_UNORM, DXGI_FORMAT_R16G16_UNORM, DXGI_FORMAT_R32_FLOAT, DXGI_SAMPLE_DESC,
};
use windows::core::{Error, Result};

pub(super) mod programy;
pub(super) mod sonda;
pub mod spat;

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
    /// striedavo Cb a Cr, polovičné rozmery; pri 10 bitoch dva bajty na vzorku
    pub farba: &'a [u8],
    pub krok_farby: usize,
}

/// Textúry, z ktorých sa kreslí.
enum Zdroj {
    /// jedna textúra NV12 alebo P010 (kópia snímky dekodéra karty)
    Karta(ID3D11Texture2D),
    /// samostatné textúry jasu a farby
    Pamat(ID3D11Texture2D, ID3D11Texture2D),
}

struct Snimka {
    zdroj: Zdroj,
    /// jas a farba
    pohlady: [Option<ID3D11ShaderResourceView>; 2],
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
    hlbka: Hlbka,
    hdr: Option<Hdr>,
}

/// Prevod HDR pre jas, s akým bol film pripravený, a pre obrazovku.
struct Hdr {
    /// posledné je najväčší jas obrazovky so zapnutým HDR; `None` = bežná
    pre: (DruhHdr, Parametre, Option<u32>),
    /// program pre obrazovku so zapnutým HDR; `None` pri HDR10, ktoré tam môže ísť bez zmeny
    na_hdr: Option<Program>,
    /// signál → svetlo, najväčšia zložka → násobok
    tabulky: [Option<ID3D11ShaderResourceView>; 2],
    gamut: [[f32; 4]; 3],
}

fn tabulka(g: &Grafika, hodnoty: &[f32]) -> Result<Option<ID3D11ShaderResourceView>> {
    let opis = D3D11_TEXTURE1D_DESC {
        Width: hodnoty.len() as u32,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R32_FLOAT,
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let data = D3D11_SUBRESOURCE_DATA { pSysMem: hodnoty.as_ptr().cast(), ..Default::default() };
    let (mut t, mut p) = (None, None);
    // SAFETY: opis zodpovedá dĺžke údajov, textúra si ich skopíruje hneď
    unsafe {
        g.zariadenie.CreateTexture1D(&opis, Some(&data), Some(&mut t))?;
        let t: ID3D11Texture1D = t.ok_or_else(Error::empty)?;
        g.zariadenie.CreateShaderResourceView(&t, None, Some(&mut p))?;
    }
    Ok(p)
}

impl Hdr {
    fn nove(k: &Kreslenie, pre: (DruhHdr, Parametre, Option<u32>)) -> Result<Self> {
        let (g, p) = (&k.g, PrevodHdr::novy(&pre.1));
        let bez_zmeny = pre.0 == DruhHdr::Hdr10 && pre.1.biela_sdr >= pre.1.max_zdroja;
        let na_hdr = pre.2.filter(|_| !bez_zmeny).map(|_| k.na_hdr(pre.0)).transpose()?;
        let tabulky = match pre.0 {
            DruhHdr::Hdr10 => [tabulka(g, p.tabulka_svetla())?, tabulka(g, p.tabulka_faktora())?],
            DruhHdr::Hlg => {
                let t = TabulkyHlg::nove(&pre.1);
                [tabulka(g, &t.scena)?, tabulka(g, &t.faktor)?]
            }
        };
        let jas = pre.2.map_or(0.0, |j| j as f32 / 10_000.0);
        Ok(Self { pre, na_hdr, tabulky, gamut: p.matica().map(|[a, b, c]| [a, b, c, jas]) })
    }
}

/// Formáty textúr: celá snímka z karty, jas, farba.
fn formaty(h: Hlbka) -> [DXGI_FORMAT; 3] {
    match h {
        Hlbka::Osem => [DXGI_FORMAT_NV12, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM],
        Hlbka::Desat => [DXGI_FORMAT_P010, DXGI_FORMAT_R16_UNORM, DXGI_FORMAT_R16G16_UNORM],
    }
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

fn z_karty(g: &Grafika, (sirka, vyska): (u32, u32), hlbka: Hlbka) -> Result<Snimka> {
    let [cela, jas, farba] = formaty(hlbka);
    let t = textura(g, sirka, vyska, cela)?;
    let pohlady = [pohlad(g, &t, jas)?, pohlad(g, &t, farba)?];
    Ok(Snimka { zdroj: Zdroj::Karta(t), pohlady })
}

fn z_pamate(g: &Grafika, (sirka, vyska): (u32, u32), hlbka: Hlbka) -> Result<Snimka> {
    let [_, fj, ff] = formaty(hlbka);
    let jas = textura(g, sirka, vyska, fj)?;
    let farba = textura(g, sirka.div_ceil(2), vyska.div_ceil(2), ff)?;
    let pohlady = [pohlad(g, &jas, fj)?, pohlad(g, &farba, ff)?];
    Ok(Snimka { zdroj: Zdroj::Pamat(jas, farba), pohlady })
}

impl KresleneVideo {
    /// Pre snímky z dekodéra karty.
    pub fn z_karty(k: &Kreslenie, rozmer: (u32, u32), hlbka: Hlbka) -> Result<Self> {
        Ok(Self::nove(k, z_karty(&k.g, rozmer, hlbka)?, rozmer, hlbka))
    }

    /// Pre snímky z pamäte.
    pub fn z_pamate(k: &Kreslenie, rozmer: (u32, u32), hlbka: Hlbka) -> Result<Self> {
        Ok(Self::nove(k, z_pamate(&k.g, rozmer, hlbka)?, rozmer, hlbka))
    }

    fn nove(k: &Kreslenie, teraz: Snimka, rozmer: (u32, u32), hlbka: Hlbka) -> Self {
        Self { k: k.clone(), teraz, predtym: None, nahrata: false, rozmer, hlbka, hdr: None }
    }

    /// Je pripravené na snímky tohto druhu?
    pub fn sedi(&self, z_karty: bool, rozmer: (u32, u32), hlbka: Hlbka) -> bool {
        (self.je_z_karty(), self.rozmer, self.hlbka) == (z_karty, rozmer, hlbka)
    }

    /// Obraz v HDR sa bude prevádzať na obrazovku; `jas` = s akým bol film HDR10 pripravený, HLG ho má daný normou.
    /// `na_hdr` = najväčší jas obrazovky so zapnutým HDR; `None` = bežná obrazovka.
    pub fn priprav_hdr(
        &mut self,
        popis: &PopisObrazu,
        jas: Option<Parametre>,
        na_hdr: Option<u32>,
    ) -> Result<()> {
        let Some(druh) = hdr(popis) else { return Ok(()) };
        let mut jas = jas.filter(|_| druh == DruhHdr::Hdr10).unwrap_or_default();
        if let Some(j) = na_hdr {
            jas.biela_sdr = f64::from(j);
        }
        if self.hdr.as_ref().is_none_or(|h| h.pre != (druh, jas, na_hdr)) {
            self.hdr = Some(Hdr::nove(&self.k, (druh, jas, na_hdr))?);
        }
        Ok(())
    }

    fn je_z_karty(&self) -> bool {
        matches!(self.teraz.zdroj, Zdroj::Karta(_))
    }

    /// Pred ďalšou snímkou: pri prekladanom obraze si nechá doterajšiu na porovnanie.
    fn odloz(&mut self, prekladana: bool) -> Result<()> {
        if !prekladana {
            self.predtym = None;
        } else {
            let mut nova = match self.predtym.take() {
                Some((s, _)) => s,
                None if self.je_z_karty() => z_karty(&self.k.g, self.rozmer, self.hlbka)?,
                None => z_pamate(&self.k.g, self.rozmer, self.hlbka)?,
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
            || z.format != formaty(self.hlbka)[0]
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
        let bajtov = if self.hlbka == Hlbka::Desat { 2 } else { 1 };
        let (fs, fv) = (s.div_ceil(2) * 2 * bajtov, v.div_ceil(2));
        let s = s * bajtov;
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
        let hdr = self.hdr.as_ref().filter(|h| pole.is_none() && hdr(popis) == Some(h.pre.0));
        let program = match (pole, hdr) {
            (Some(_), _) => &self.k.polia,
            (None, None) => &self.k.cela,
            // signál filmu je priamo to, čo obrazovka čaká
            (None, Some(h)) if h.pre.2.is_some() => h.na_hdr.as_ref().unwrap_or(&self.k.cela),
            (None, Some(h)) if h.pre.0 == DruhHdr::Hdr10 => &self.k.hdr10,
            (None, Some(_)) => &self.k.hlg,
        };
        let predtym = self.predtym.as_ref().filter(|p| p.1).map(|p| p.0.pohlady[0].clone());
        let (s, v) = (self.rozmer.0 as f32, self.rozmer.1 as f32);
        let [x, y, os, ov] = okno.map(|x| x as f32);
        let h = Hodnoty {
            farby: Matica::vyber(popis, okno[3]).cisla(popis.plny_rozsah, self.hlbka),
            zaciatok: [x / s, y / v],
            mierka: [1.0 / s, 1.0 / v],
            // vzorky farby ležia vodorovne na párnych stĺpcoch jasu, zvislo medzi riadkami (typ 0 normy)
            posun_farby: [0.5 / s, 0.0],
            pole: if pole == Some(Pole::Dolne) { 1.0 } else { 0.0 },
            porovnat: if predtym.is_some() { 1.0 } else { 0.0 },
            rozmer: [s, v, x, y],
            gamut: hdr.map_or([[0.0; 4]; 3], |h| h.gamut),
        };
        let vyrez = D3D11_VIEWPORT { Width: os, Height: ov, MaxDepth: 1.0, ..Default::default() };
        let [jas, farba] = self.teraz.pohlady.clone();
        let [svetlo, faktor] = hdr.map_or([None, None], |h| h.tabulky.clone());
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
            k.PSSetShaderResources(0, Some(&[jas, farba, predtym.flatten(), svetlo, faktor]));
            k.PSSetSamplers(0, Some(&[Some(self.k.vzorkovac.clone())]));
            k.Draw(3, 0);
            // do textúry sa bude zapisovať ďalšia snímka, nesmie ostať pripojená na čítanie
            k.PSSetShaderResources(0, Some(&[None, None, None, None, None]));
        }
    }
}

#[cfg(test)]
mod skusky;
