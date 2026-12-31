//! **Kodeky a kontajnery (Médiá)** – základ prehrávača médií LÝRA (prúd D, etapa L0; návrh v dokumente
//! projektu `ORCHIDEA/lyra-media.md`).
//!
//! Tok dát:
//!
//! ```text
//! ZdrojBajtov ─► Kontajner (Matroska | MP4 | MPEG-TS) ─► Paket ─┬─► DekoderZvuku ─► BlokZvuku ─► R5: zvuk pre HDMI
//!                                                             └─► R5: PaketVidea pre hardvérový dekodér (V4L2)
//! HodinyPrehravania (zvuk ako zdroj času) ◄── merania zvuku a obnovy displeja (R5)
//! ```
//!
//! Zásady:
//! - **neutrálny balík** vrstvy 2 – nič zo systému (žiadne ioctl, ALSA ani V4L2; to robí ORCHIDEA OS cez R5), beží
//!   a skúša sa na každej platforme,
//! - **presný čas** – celočíselné tiky stopy a časová základňa ako zlomok ([`cas`]); nanosekundy len na plánovanie,
//! - **nikdy pád** – každá chyba v údajoch je [`Chyba`](orchidea_jadro::Chyba); alokácia až po kontrole voči
//!   [`Limity`] a zvyšku súboru; fuzzer v skúškach (R211),
//! - **dôkaz podľa povahy kodeku** (R301) – bezstratové bitovo, stratové presnosťou podľa skúšky normy
//!   a rovnakými bitmi na každej platforme (R307),
//! - **chladne** – čítanie súvisle dopredu po dávkach, kompaktné indexy, priechod zvuku do televízora (R303, R306).
//!
//! Moduly: [`zdroj`] (čítanie na pozícii), [`cas`] (časová základňa), [`limity`], [`stopa`] (stopy a kodeky),
//! [`paket`], [`kontajner`] (rozpoznanie formátu, rozhranie čítačky), [`mkv`] (Matroska a WebM), [`mp4`] (MP4 a MOV), [`ts`] (MPEG-TS a M2TS), [`ramce`]
//! (rámce zvukových tokov), [`flac_subor`] (súbory FLAC), [`zvuk`] (bloky vzoriek, rozhranie
//! dekodéra), dekodéry [`pcm`] a [`flac`], [`r5`] (rozhranie pre ORCHIDEA OS) a [`titulky`] (WebVTT, SRT, ASS/SSA).
#![forbid(unsafe_code)]

pub mod aac;
pub mod ac3;
pub mod ac3_subor;
pub mod adts_subor;
pub mod avi;
pub mod cas;
mod delenie;
pub mod flac;
pub mod flac_subor;
pub mod flv;
#[cfg(test)]
mod fuzzer;
pub mod hdmi;
pub mod hls;
pub mod hodiny;
pub mod icy;
mod jednotky;
pub mod json;
pub mod kontajner;
pub mod limity;
pub mod m3u;
pub mod mkv;
pub mod mp4;
pub mod mpa;
pub mod mpa_subor;
pub mod odkaz;
pub mod ogg;
pub mod opus;
pub mod paket;
pub mod pcm;
pub mod pcm_subor;
mod poradie;
pub mod prehravanie;
pub mod ps;
pub mod r5;
pub mod ramce;
mod ramcovac;
pub mod sps;
pub mod stopa;
pub mod titulky;
pub mod ts;
pub mod vorbis;
pub mod xtream;
pub mod zdroj;
pub mod zivy;
pub mod znacky;
pub mod zvuk;

pub use hdmi::{CestaZvuku, PrevodnikZvuku, VolbyZvuku};
pub use kontajner::{FormatKontajnera, Kapitola, Kontajner, PolohaPaketu, Posun, otvor, rozpoznaj};
pub use limity::Limity;
pub use paket::Paket;
pub use stopa::{DruhStopy, Kodek, ParametreVidea, ParametreZvuku, Stopa};
pub use zdroj::{Citac, PametovyZdroj, SuborovyZdroj, ZdrojBajtov};
pub use zvuk::{BlokZvuku, DekoderZvuku, RozlozenieKanalov, VzorkyZvuku, dekoder_zvuku};
