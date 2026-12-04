//! **LÝRA – klient verejného protokolu doplnkov médií (manifest.json)** (úloha D-DOPLNKY): vlastný kód podľa
//! verejného popisu protokolu (len dokumentácia `docs/*.md`, žiadny cudzí kód), bez cudzích knižníc. Sieť je vlastná (`orchidea-siet`: HTTP/1.1, TLS 1.3 a 1.2), JSON tiež (`orchidea_media::json`,
//! RFC 8259).
//!
//! **Rozhodnutie vlastníka zo 4. 12. 2026:** súkromná aplikácia vlastníka S2 je postavená na moduloch a vie
//! používať doplnky tohto verejného protokolu; S2 sa meniť nedá (je uzavretá). LÝRA preto dostala vlastného
//! klienta toho istého verejného protokolu – rovnako ako klienta servera S3 (`lyra-s3`). **Torrenty nikdy:**
//! prúdy BitTorrent sa rozoberú, ale označia ako nepodporované a neprehrajú sa (chladný systém, zákonnosť).
//!
//! ```text
//! adresa doplnku (…/manifest.json) ─▶ manifest: zdroje, typy, predpony, katalógy ─▶ Zbierka (poradie, zapnuté)
//!                                                                                      │ výber podľa pravidiel
//!                                                                                      ▼
//! katalóg (prehľad, hľadanie, žáner, strany) ─▶ náhľady ─▶ meta: podrobnosti, série a diely
//!                                                                │ id dielu
//!                                                                ▼
//!                                  prúdy: len HTTP(S) ─▶ LÝRA (hlavičky prúdu)   · torrent, YouTube, Usenet,
//!                                  titulky (id, jazyk, adresa)                      archív, externé: nepodporované
//! ```
//!
//! Zásady:
//! - **čisté časti oddelené od siete** – [`adresa`] a [`ziadosti`] skladajú adresy, [`manifest`] a [`typy`]
//!   rozoberajú odpovede, [`zbierka`] vyberá doplnky a zapisuje zoznam; [`Klient`] len posiela cez [`Prenos`]
//!   – v skúškach falošný prenos s pevnými odpoveďami, **skutočný doplnok sa v CI nikdy nevolá**,
//! - **súkromie** – adresa doplnku môže v ceste niesť nastavenia a tokeny používateľa: `Debug` a chyby ukážu
//!   nanajvýš hostiteľa a krátky odtlačok, adresy prúdov a hodnoty polí hlavičky prúdu nikdy; do záznamu len
//!   počty ([`Zbierka::suhrn`]); udalosti `player` a `library` (čo človek pozerá) LÝRA doplnkom neposiela,
//! - **zhovievavý rozbor** – neznáme polia sa ignorujú, chýbajúce voliteľné nie sú chyba, poškodený JSON je
//!   chyba, nikdy pád,
//! - **chladne** – jedna požiadavka = jedno spojenie, nič na pozadí, žiadne vlákna, strop veľkosti odpovedí.
//!
//! Body označené **\[H\]** sú hypotézy – popis protokolu ich neurčuje; overí ich až skúška s doplnkami vlastníka.
#![forbid(unsafe_code)]

pub mod adresa;
pub mod chyba;
pub mod klient;
pub mod manifest;
mod pomocky;
pub mod typy;
pub mod zbierka;
pub mod ziadosti;

pub use adresa::AdresaDoplnku;
pub use chyba::Chyba;
pub use klient::{Klient, Limity, Najdene, Odpoved, Prenos, PrenosSiete, Vysledky};
pub use manifest::{DefiniciaKatalogu, DruhZdroja, Extra, Manifest, NapovedyManifestu, Upozornenie, Zdroj};
pub use typy::{
    DruhPrudu, HlavickyPrudu, Meta, NahladMeta, NapovedyPrudu, Nepodporovane, Podpora, Prud, StranaKatalogu,
    Titulky, TvarPlagatu, Video, Zoznam,
};
pub use zbierka::{Doplnok, PametDoplnkov, UlozenieDoplnkov, Zbierka};
pub use ziadosti::{ParametreTitulkov, Ziadost, ZiadostKatalogu};
