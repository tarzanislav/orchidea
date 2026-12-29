// SPDX-License-Identifier: Apache-2.0
//! Malé programy pre grafickú kartu: preklad prekladačom, ktorý je súčasťou Windows.

use super::grafika::Grafika;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{ID3DBlob, ID3DInclude};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BUFFER_DESC, D3D11_USAGE_DEFAULT, ID3D11Buffer, ID3D11PixelShader,
    ID3D11VertexShader,
};
use windows::core::{Error, PCSTR, Result, s};

/// Trojuholník cez celú plochu; patrí na začiatok každého programu.
pub const VRCHOL: &str = r"
float4 vrchol(uint i : SV_VertexID) : SV_Position {
    float2 p = float2((i << 1) & 2, i & 2);
    return float4(p.x * 2 - 1, 1 - p.y * 2, 0, 1);
}
";

fn preloz(program: &str, vstup: PCSTR, druh: PCSTR) -> Result<Vec<u8>> {
    let mut kod: Option<ID3DBlob> = None;
    // SAFETY: zdroj je platný text s uvedenou dĺžkou; výsledok sa skopíruje, kým blok žije
    unsafe {
        D3DCompile(
            program.as_ptr().cast(),
            program.len(),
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

/// Preloží funkcie `vrchol` a `bod`.
pub fn program(g: &Grafika, zdroj: &str) -> Result<(ID3D11VertexShader, ID3D11PixelShader)> {
    let zdroj = format!("{VRCHOL}{zdroj}");
    let (mut vrchol, mut bod) = (None, None);
    // SAFETY: preložený kód pochádza z prekladača systému, výstupy sú platné premenné
    unsafe {
        let k = preloz(&zdroj, s!("vrchol"), s!("vs_4_0"))?;
        g.zariadenie.CreateVertexShader(&k, None, Some(&mut vrchol))?;
        let k = preloz(&zdroj, s!("bod"), s!("ps_4_0"))?;
        g.zariadenie.CreatePixelShader(&k, None, Some(&mut bod))?;
    }
    Ok((vrchol.ok_or_else(Error::empty)?, bod.ok_or_else(Error::empty)?))
}

/// Zásobník na hodnoty programu; `T` musí mať veľkosť násobku 16 bajtov.
pub fn hodnoty<T>(g: &Grafika) -> Result<ID3D11Buffer> {
    let opis = D3D11_BUFFER_DESC {
        ByteWidth: size_of::<T>() as u32,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        ..Default::default()
    };
    let mut h = None;
    // SAFETY: platný opis a výstup
    unsafe { g.zariadenie.CreateBuffer(&opis, None, Some(&mut h))? };
    h.ok_or_else(Error::empty)
}
