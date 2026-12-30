// SPDX-License-Identifier: Apache-2.0
//! **HEVC grafickou kartou** (8 aj 10 bitov, HDR10): z paketov kontajnera snímky v pamäti karty, v poradí zobrazenia.

use super::dekoder::Zadanie;
use super::grafika::Grafika;
use super::karta::{Pamat, SnimkaKarty, Vlastnosti};
use crate::dekodovanie::Dekodovac;
use crate::dxva::{Bajty, rezy};
use crate::dxva_hevc::{matice_hevc, obraz_hevc};
use crate::farby::Hlbka;
use crate::karta_vie::KartaVie;
use orchidea_farba::hdr;
use orchidea_hevc::hdr::MetadataSei;
use orchidea_hevc::nal::jednotky_annex_b;
use orchidea_hevc::parametre::Sps;
use orchidea_hevc::v4l2::{ObrazV4l2, PripravaV4l2, UdalostV4l2, VYTVORENY};
use orchidea_jadro::Chyba;
use std::collections::HashMap;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_DECODER_PROFILE_HEVC_VLD_MAIN, D3D11_DECODER_PROFILE_HEVC_VLD_MAIN10,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_FORMAT_P010};
use windows::core::Result;

/// `ConfigBitstreamRaw`: krátky opis rezu, pri HEVC iný nie je.
const KRATKE_REZY: u32 = 1;

pub struct DekoderHevc {
    priprava: PripravaV4l2,
    pamat: Pamat,
    snimky: HashMap<u32, Vlastnosti>,
    hdr: MetadataSei,
    prenos: PlatnostPrenosu,
    /// obrazy, ktoré sa podľa toku nemajú ukázať
    skryte: Vec<u64>,
    chyb: u64,
    vie: KartaVie,
}

/// Dokedy platí skutočný prenos zo správy SEI (HLG). Vysielanie ju opakuje pri každom samostatnom obraze, a keď pri
/// ňom chýba, začal sa bežný program. Súbor ju môže mať len raz na začiatku.
#[derive(Default)]
struct PlatnostPrenosu {
    opakuje_sa: bool,
}

impl PlatnostPrenosu {
    /// `predtym` = prenos pred týmto obrazom, `novy` = zo správy pri ňom. Vráti, čo platí.
    fn po_obraze(&mut self, predtym: Option<u8>, novy: Option<u8>, samostatny: bool) -> Option<u8> {
        self.opakuje_sa |= samostatny && predtym.is_some() && novy.is_some();
        novy.or(predtym.filter(|_| !(samostatny && self.opakuje_sa)))
    }
}

/// Číslo snímky pre [`Pamat`]: číslo paketu, náhrady chýbajúcich snímok sa od neho líšia najvyšším bitom.
fn kluc(id: u64) -> u32 {
    (id as u32 & 0x7fff_ffff) | u32::from(id & VYTVORENY != 0) << 31
}

fn vlastnosti(s: &Sps, m: &MetadataSei) -> Vlastnosti {
    // orezanie je vo vzorkách farby, pri 4:2:0 je to dvojnásobok bodov
    let [l, p, h, d] = s.okno.map(|x| x * 2);
    // jas prípravy filmu, inak najjasnejší bod obsahu, inak bežná hodnota
    let max_zdroja = match (m.mastering && m.max_jas > 0, m.max_cll) {
        (true, _) => f64::from(m.max_jas) / 10_000.0,
        (false, 1..) => f64::from(m.max_cll),
        _ => hdr::PREDVOLENY_JAS_ZDROJA,
    };
    let min_zdroja = if m.mastering { f64::from(m.min_jas) / 10_000.0 } else { 0.0 };
    Vlastnosti {
        okno: [l, h, s.sirka - l - p, s.vyska - h - d],
        popis: m.popis(s.vui.as_ref()),
        hlbka: if s.bity_jasu > 8 { Hlbka::Desat } else { Hlbka::Osem },
        horne_skor: None,
        hdr: Some(hdr::Parametre { max_zdroja, min_zdroja, ..hdr::Parametre::default() }),
    }
}

impl DekoderHevc {
    /// `vie` = v čom karta prešla skúškou; iné tento dekodér odmietne.
    pub fn novy(g: &Grafika, vie: KartaVie) -> Self {
        Self {
            priprava: PripravaV4l2::nova(),
            pamat: Pamat::nova(g),
            snimky: HashMap::new(),
            hdr: MetadataSei::default(),
            prenos: PlatnostPrenosu::default(),
            skryte: Vec::new(),
            chyb: 0,
            vie,
        }
    }

    /// Koľko jednotiek toku bolo chybných.
    pub fn chyb(&self) -> u64 {
        self.chyb
    }

    fn vybav(&mut self, udalosti: Vec<UdalostV4l2>, von: &mut Vec<(u64, SnimkaKarty)>) -> Result<()> {
        for u in udalosti {
            match u {
                UdalostV4l2::Dekoduj(o) => {
                    if !o.vystup {
                        self.skryte.push(o.id);
                    }
                    self.dekoduj(&o)?;
                }
                UdalostV4l2::Vystup(id) => {
                    if let Some(v) = self.snimky.get(&kluc(id))
                        && let Some(s) = self.pamat.snimka(kluc(id), *v)
                    {
                        von.push((id, s));
                    }
                }
                // predloha, ktorá v toku chýba: karta potrebuje platné miesto, obsah je z predošlej snímky
                UdalostV4l2::Vytvor { id, .. } => self.pamat.vyhrad_nahradu(kluc(id)),
                UdalostV4l2::Uvolni(id) => {
                    self.snimky.remove(&kluc(id));
                    self.pamat.uvolni(kluc(id));
                }
            }
        }
        Ok(())
    }

    fn dekoduj(&mut self, o: &ObrazV4l2) -> Result<()> {
        let s = &o.parametre.sps;
        let desat = s.bit_depth_luma_minus8 > 0;
        let novy = self.pamat.priprav(Zadanie {
            profil: if desat {
                D3D11_DECODER_PROFILE_HEVC_VLD_MAIN10
            } else {
                D3D11_DECODER_PROFILE_HEVC_VLD_MAIN
            },
            format: if desat { DXGI_FORMAT_P010 } else { DXGI_FORMAT_NV12 },
            sirka: u32::from(s.pic_width_in_luma_samples),
            vyska: u32::from(s.pic_height_in_luma_samples),
            miest: u32::from(s.sps_max_dec_pic_buffering_minus1) + 2,
            rezy: KRATKE_REZY,
            // odporúčanie špecifikácie: najväčší blok HEVC
            zarovnanie: 64,
        })?;
        let moje = self.snimky.get(&kluc(o.id)).copied();
        if novy {
            self.snimky.clear();
            self.snimky.extend(moje.map(|v| (kluc(o.id), v)));
        }
        let miesto = self.pamat.vyhrad(kluc(o.id))?;
        let cislo = self.pamat.dalsie_cislo();
        let Some(p) = obraz_hevc(o, |id| self.pamat.miesto(kluc(id)), cislo) else { return Ok(()) };
        let m = o.parametre.matica.as_ref().map(matice_hevc);
        let matice = m.as_ref().map_or(&[][..], |m| m.bajty());
        self.pamat.dekoduj(miesto, p.bajty(), matice, rezy(o.rezy_nal.iter().map(Vec::as_slice)))
    }
}

impl Dekodovac for DekoderHevc {
    type Snimka = SnimkaKarty;

    fn volno(&self) -> bool {
        self.pamat.volno()
    }

    fn paket(
        &mut self,
        data: &[u8],
        id: u64,
        _len_prechod: bool,
        von: &mut Vec<(u64, SnimkaKarty)>,
    ) -> std::result::Result<(), String> {
        let mut udalosti = Vec::new();
        let (predtym, mut samostatny) = (self.hdr.prenos.take(), false);
        for n in jednotky_annex_b(data) {
            if self.hdr.pridaj_nal(n) {
                continue;
            }
            samostatny |= n.first().is_some_and(|h| (16..=21).contains(&(h >> 1 & 63)));
            match self.priprava.nal_s_id(n, id) {
                Ok(u) => udalosti.extend(u),
                Err(e @ Chyba::MimoRozsahu(_)) => return Err(e.to_string()),
                // chybná jednotka obraz poškodí, ale prehrávanie nezastaví
                Err(_) => self.chyb += 1,
            }
        }
        self.hdr.prenos = self.prenos.po_obraze(predtym, self.hdr.prenos, samostatny);
        // parametre platia pre obraz tohto paketu, kým nepríde ďalší
        if let Some(s) = self.priprava.sps_obrazu() {
            if !matches!((s.bity_jasu, s.bity_farby), (8, 8) | (10, 10)) || s.chroma_format_idc != 1 {
                return Err("tento druh HEVC karta nevie (len 4:2:0, 8 alebo 10 bitov)".into());
            }
            if !(if s.bity_jasu > 8 { self.vie.hevc_desat } else { self.vie.hevc }) {
                return Err(format!("grafická karta nevie HEVC s {} bitmi", s.bity_jasu));
            }
            self.snimky.insert(kluc(id), vlastnosti(s, &self.hdr));
        }
        udalosti.extend(self.priprava.koniec_paketu());
        self.vybav(udalosti, von).map_err(|e| e.to_string())
    }

    fn koniec(&mut self, von: &mut Vec<(u64, SnimkaKarty)>) -> std::result::Result<(), String> {
        let u = self.priprava.koniec();
        self.vybav(u, von).map_err(|e| e.to_string())
    }

    fn skryte(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.skryte)
    }

    /// Dekodér karty ostáva, len sa zabudnú predlohy; sady parametrov platia ďalej.
    fn posun(&mut self) {
        let sady = std::mem::take(&mut self.priprava.sady);
        self.priprava = PripravaV4l2::nova();
        self.priprava.sady = sady;
        self.snimky.clear();
        self.skryte.clear();
        self.pamat.posun();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;
    use crate::farby::{DruhHdr, hdr};
    use crate::windows::platno::ukazovany;

    /// Čo dekodér zistí z prvého obrazu toku, kým ho pošle karte.
    fn z_toku(tok: &[u8]) -> Vlastnosti {
        let (mut p, mut m) = (PripravaV4l2::nova(), MetadataSei::default());
        for n in jednotky_annex_b(tok) {
            if !m.pridaj_nal(n) {
                p.nal_s_id(n, 0).unwrap();
            }
        }
        vlastnosti(p.sps_obrazu().unwrap(), &m)
    }

    #[test]
    fn vysielanie_prepina_hlg_a_bezny_obraz() {
        const H: Option<u8> = Some(18);
        let prejdi = |obrazy: &[(Option<u8>, bool)]| {
            let (mut p, mut teraz) = (PlatnostPrenosu::default(), None);
            let mut plati = |&(novy, samostatny): &(Option<u8>, bool)| {
                teraz = p.po_obraze(teraz, novy, samostatny);
                teraz.is_some()
            };
            obrazy.iter().map(&mut plati).collect::<Vec<_>>()
        };
        // správa pri každom samostatnom obraze, potom bežný program a znova HLG
        let v = [(H, true), (None, false), (H, true), (None, false), (None, true), (None, false), (H, true)];
        assert_eq!(prejdi(&v), [true, true, true, true, false, false, true]);
        // súbor ju má len na začiatku
        assert_eq!(prejdi(&[(H, true), (None, true), (None, false), (None, true)]), [true; 4]);
    }

    #[test]
    fn jas_a_farby_hdr_z_toku() {
        let v = z_toku(include_bytes!("../../skusky/hdr/hdr10.265"));
        assert_eq!(hdr(&v.popis), Some(DruhHdr::Hdr10));
        assert_eq!((v.okno, v.hlbka, v.popis.farby), ([0, 0, 64, 64], Hlbka::Desat, Some((9, 16, 9))));
        let h = v.hdr.unwrap();
        assert_eq!((h.max_zdroja, h.min_zdroja), (4000.0, 0.005), "jas prípravy má prednosť pred obsahom");
        assert_eq!(ukazovany(&v).to_string(), "64 × 64, 10 bitov, HDR10 (4000 cd/m²)");
        // vysielanie: starým prijímačom sa tvári ako bežný obraz (14), skutočný prenos je v osobitnej správe
        let v = z_toku(include_bytes!("../../skusky/hdr/hlg.265"));
        assert_eq!(
            (v.popis.farby, ukazovany(&v).to_string()),
            (Some((9, 18, 9)), "64 × 64, 10 bitov, HLG".into())
        );
        // o farbách mlčí, jas pozná len z najjasnejšieho bodu
        let v = z_toku(include_bytes!("../../skusky/hdr/bez-farieb.265"));
        assert_eq!((v.popis.farby, v.hdr.unwrap().max_zdroja), (None, 600.0));
    }
}
