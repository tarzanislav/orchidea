// SPDX-License-Identifier: Apache-2.0
//! Kreslenie mimo obrazovky a prečítanie bodov späť – na skúšky, nie na prehrávanie.

use super::{KresleneVideo, Kreslenie, Roviny};
use crate::windows::grafika::Grafika;
use crate::windows::karta::SnimkaKarty;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, ID3D11RenderTargetView, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_SAMPLE_DESC,
};
use windows::core::{Error, Result};

/// Čo `kresli` nakreslí do cieľa mimo obrazovky, ako body RGB.
pub fn body(
    g: &Grafika,
    rozmer: (u32, u32),
    kresli: impl FnOnce(&ID3D11RenderTargetView),
) -> Result<Vec<[u8; 3]>> {
    let v = precitaj(g, rozmer, DXGI_FORMAT_B8G8R8A8_UNORM, kresli)?;
    Ok(v.into_iter().map(|[b, g, r, _]| [r, g, b]).collect())
}

/// To isté, ale cieľ je taký, aký dostáva obrazovka so zapnutým HDR: 10 bitov na zložku.
pub fn body_hdr(
    g: &Grafika,
    rozmer: (u32, u32),
    kresli: impl FnOnce(&ID3D11RenderTargetView),
) -> Result<Vec<[u16; 3]>> {
    let v = precitaj(g, rozmer, DXGI_FORMAT_R10G10B10A2_UNORM, kresli)?;
    let zlozky = |b: [u8; 4]| [0, 10, 20].map(|posun| (u32::from_le_bytes(b) >> posun & 1023) as u16);
    Ok(v.into_iter().map(zlozky).collect())
}

fn precitaj(
    g: &Grafika,
    (cs, cv): (u32, u32),
    format: DXGI_FORMAT,
    kresli: impl FnOnce(&ID3D11RenderTargetView),
) -> Result<Vec<[u8; 4]>> {
    let mut t = D3D11_TEXTURE2D_DESC {
        Width: cs,
        Height: cv,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        ..Default::default()
    };
    // SAFETY: opisy a výstupy sú platné, číta sa v rozsahu textúry, kým je mapovaná
    unsafe {
        let (mut ciel, mut pohlad, mut kopia) = (None, None, None);
        g.zariadenie.CreateTexture2D(&t, None, Some(&mut ciel))?;
        let ciel: ID3D11Texture2D = ciel.ok_or_else(Error::empty)?;
        g.zariadenie.CreateRenderTargetView(&ciel, None, Some(&mut pohlad))?;
        kresli(&pohlad.ok_or_else(Error::empty)?);
        (t.Usage, t.BindFlags, t.CPUAccessFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
        g.zariadenie.CreateTexture2D(&t, None, Some(&mut kopia))?;
        let kopia: ID3D11Texture2D = kopia.ok_or_else(Error::empty)?;
        g.kontext.CopyResource(&kopia, &ciel);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        g.kontext.Map(&kopia, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let v = (0..cv as usize)
            .flat_map(|y| {
                let r = m.pData.cast::<u8>().add(y * m.RowPitch as usize);
                let r = std::slice::from_raw_parts(r, cs as usize * 4);
                r.as_chunks::<4>().0.to_vec()
            })
            .collect();
        g.kontext.Unmap(&kopia, 0);
        Ok(v)
    }
}

/// O koľko z 255 sa najviac líši snímka nakreslená priamo z pamäte dekodéra karty od tej istej snímky prečítanej späť
/// a nakreslenej z bežnej pamäte. Overí to cestu, ktorou idú filmy na obrazovku, vrátane HDR10. Chyba = z pamäte
/// dekodéra sa kresliť nedá; `None` = nakreslená snímka sa nedá prečítať späť, filmom to nevadí.
pub fn rozdiel_kreslenia(g: &Grafika, s: &SnimkaKarty) -> Result<Option<u8>> {
    let (z, v) = (*s.karta.zadanie(), s.vlastnosti);
    let k = Kreslenie::nove(g)?;
    let mut z_karty = KresleneVideo::z_karty(&k, (z.sirka, z.vyska), v.hlbka)?;
    z_karty.nahraj_z_karty(&s.karta, s.miesto, false)?;
    Ok(porovnaj(g, s, &k, z_karty).ok())
}

fn porovnaj(g: &Grafika, s: &SnimkaKarty, k: &Kreslenie, z_karty: KresleneVideo) -> Result<u8> {
    let (z, v) = (*s.karta.zadanie(), s.vlastnosti);
    let data = s.karta.precitaj(s.miesto)?;
    let krok = data.len() * 2 / 3 / z.vyska.max(1) as usize;
    let (jas, farba) = data.split_at(krok * z.vyska as usize);
    let mut z_pamate = KresleneVideo::z_pamate(k, (z.sirka, z.vyska), v.hlbka)?;
    z_pamate.nahraj_z_pamate(Roviny { jas, krok_jasu: krok, farba, krok_farby: krok }, false)?;
    let nakresli = |mut k: KresleneVideo| {
        k.priprav_hdr(&v.popis, v.hdr, None)?;
        body(g, (v.okno[2], v.okno[3]), |c| k.kresli(c, v.okno, &v.popis, None))
    };
    let (a, b) = (nakresli(z_karty)?, nakresli(z_pamate)?);
    let bod = |(a, b): (&[u8; 3], &[u8; 3])| (0..3).map(|i| a[i].abs_diff(b[i])).max();
    Ok(a.iter().zip(&b).filter_map(bod).max().unwrap_or(u8::MAX))
}
