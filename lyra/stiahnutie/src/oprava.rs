//! **Oprava starších súborov ORCHIDEY na mieste** – súbory z archívu v tvare fMP4 zložené do 28. 12. 2026 nemajú pri
//! obraze trvanie snímky (`DefaultDuration`), a VLC im preto pri prepnutí zvuku 5 až 10 sekúnd mlčí. Údaj sa doplní
//! do hlavičky z výplne za `SeekHead`; obsah filmu sa nečíta celý ani neprepisuje, súbor si nechá veľkosť.
//!
//! Mení sa len hlavička vlastných súborov s očakávaným rozložením (`SeekHead`, výplň, `Info`, `Tracks` tesne za
//! sebou). Čokoľvek iné sa odmietne bez zásahu.

use crate::ebml::{self, citaj_hlavicku, citaj_id, deti};
use crate::id::{
    DEFAULT_DURATION, INFO, SEEK, SEEK_HEAD, SEEK_ID, SEEK_POSITION, SEGMENT, TRACK_ENTRY, TRACK_TYPE,
    TRACKS, VOID, WRITING_APP,
};
use crate::subory::zmerane_trvania;
use orchidea_media::zdroj::SuborovyZdroj;
use orchidea_media::{DruhStopy, Limity};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Hlavička sa hľadá v tomto začiatku súboru.
const ZACIATOK_B: u64 = 4 << 20;

/// Čo oprava urobila.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VysledokOpravy {
    Opravene,
    /// údaj v súbore už je
    Netreba,
}

/// Nový začiatok súboru: prepisovaný úsek (poloha, bajty). `Ok(None)` = netreba.
fn nova_hlavicka(d: &[u8], trvanie_ns: u64) -> Result<Option<(u64, Vec<u8>)>, &'static str> {
    const INY: &str = "súbor nemá rozloženie, aké píše ORCHIDEA";
    let hlava = citaj_hlavicku(d, 0).ok_or(INY)?;
    let koniec_hlavy = hlava.udaje_od() + hlava.dlzka.ok_or(INY)?;
    let segment = citaj_hlavicku(d.get(koniec_hlavy as usize..).ok_or(INY)?, koniec_hlavy).ok_or(INY)?;
    if segment.id != SEGMENT {
        return Err(INY);
    }
    // prvé štyri prvky segmentu tesne za sebou
    let zaklad = segment.udaje_od();
    let mut poloha = zaklad;
    let mut prvky = Vec::new();
    for id in [SEEK_HEAD, VOID, INFO, TRACKS] {
        let h = citaj_hlavicku(d.get(poloha as usize..).ok_or(INY)?, poloha).ok_or(INY)?;
        let koniec = h.udaje_od() + h.dlzka.ok_or(INY)?;
        if h.id != id || koniec as usize > d.len() {
            return Err(INY);
        }
        prvky.push((poloha, h.udaje_od(), koniec));
        poloha = koniec;
    }
    let udaje = |i: usize| &d[prvky[i].1 as usize..prvky[i].2 as usize];
    let nase = deti(udaje(2), 0).iter().any(|(h, x)| h.id == WRITING_APP && x.starts_with(b"ORCHIDEA"));
    if !nase {
        return Err("súbor nevytvorila ORCHIDEA");
    }
    // Tracks s doplneným trvaním snímky obrazu
    let (mut stopy, mut doplnene) = (Vec::new(), false);
    for (h, x) in deti(udaje(3), 0) {
        let polozky = deti(x, 0);
        let video = polozky.iter().any(|(p, y)| p.id == TRACK_TYPE && ebml::uint_z(y) == 1);
        let chyba = !polozky.iter().any(|(p, _)| p.id == DEFAULT_DURATION);
        let mut y = x.to_vec();
        if h.id == TRACK_ENTRY && video && chyba {
            ebml::uint(&mut y, DEFAULT_DURATION, trvanie_ns);
            doplnene = true;
        }
        ebml::prvok(&mut stopy, h.id, &y);
    }
    if !doplnene {
        return Ok(None);
    }
    let mut tracks = Vec::new();
    ebml::prvok(&mut tracks, TRACKS, &stopy);
    let info = &d[prvky[2].0 as usize..prvky[2].2 as usize];
    // výplň sa zmenší o to, o čo narástli Tracks – zvyšok súboru sa nepohne
    let celkom = (prvky[3].2 - prvky[1].0) as usize;
    let vypln = celkom
        .checked_sub(info.len() + tracks.len())
        .filter(|n| *n >= 2)
        .ok_or("v hlavičke nie je miesto")?;
    let seek_head = posunute_odkazy(udaje(0), prvky[1].0 + vypln as u64 - zaklad, info.len() as u64)?;
    let mut von = d[prvky[0].0 as usize..prvky[0].1 as usize].to_vec();
    von.extend_from_slice(&seek_head);
    ebml::vypln(&mut von, vypln);
    von.extend_from_slice(info);
    von.extend_from_slice(&tracks);
    if von.len() as u64 != prvky[3].2 - prvky[0].0 {
        return Err(INY);
    }
    Ok(Some((prvky[0].0, von)))
}

/// Obsah `SeekHead` s novou polohou `Info` a `Tracks` (rovnako široké čísla).
fn posunute_odkazy(d: &[u8], info_na: u64, info_dlzka: u64) -> Result<Vec<u8>, &'static str> {
    let mut von = d.to_vec();
    for (h, x) in deti(d, 0) {
        if h.id != SEEK {
            continue;
        }
        let od = h.udaje_od() as usize;
        let polozky = deti(x, 0);
        let ciel = polozky.iter().find(|(p, _)| p.id == SEEK_ID).and_then(|(_, y)| citaj_id(y)).map(|x| x.0);
        let nova = match ciel {
            Some(INFO) => info_na,
            Some(TRACKS) => info_na + info_dlzka,
            _ => continue,
        };
        let (p, y) = polozky.iter().find(|(p, _)| p.id == SEEK_POSITION).ok_or("SeekHead bez polohy")?;
        let b = nova.to_be_bytes();
        let na = od + p.udaje_od() as usize;
        let kratke = 8usize.checked_sub(y.len()).filter(|k| b[..*k].iter().all(|x| *x == 0));
        von[na..na + y.len()].copy_from_slice(&b[kratke.ok_or("SeekHead má krátku polohu")?..]);
    }
    Ok(von)
}

/// Doplní trvanie snímky do súboru `cesta`. Chyba = súbor ostal, ako bol.
pub fn oprav_trvanie_snimky(cesta: &Path) -> Result<VysledokOpravy, String> {
    let io = |e: std::io::Error| format!("súbor sa nedá otvoriť ({:?})", e.kind());
    let mut d = Vec::new();
    std::fs::File::open(cesta).map_err(io)?.take(ZACIATOK_B).read_to_end(&mut d).map_err(io)?;
    // bez merania sa zistí, či je čo opravovať a či je súbor náš
    if nova_hlavicka(&d, 40_000_000)?.is_none() {
        return Ok(VysledokOpravy::Netreba);
    }
    let zdroj = SuborovyZdroj::otvor(cesta).map_err(|e| e.to_string())?;
    let mut kont = orchidea_media::otvor(zdroj, Limity::default()).map_err(|e| e.to_string())?;
    let video = kont.stopy().iter().position(|s| s.druh == DruhStopy::Video).ok_or("súbor nemá obraz")?;
    let trvanie = zmerane_trvania(kont.as_mut()).get(video).copied().flatten();
    drop(kont);
    let trvanie = trvanie.ok_or("trvanie snímky sa nedá zmerať")?;
    let Some((na, b)) = nova_hlavicka(&d, trvanie)? else { return Ok(VysledokOpravy::Netreba) };
    let mut f = std::fs::OpenOptions::new().write(true).open(cesta).map_err(io)?;
    f.seek(SeekFrom::Start(na)).and_then(|_| f.write_all(&b)).and_then(|()| f.sync_all()).map_err(io)?;
    Ok(VysledokOpravy::Opravene)
}
