//! **H127 (A, 9. 12. 2026) – „sivý nádych“ na začiatku obrazu:** riadok denníka, ktorý pri ďalšej skúške povie, či
//! je sivý obraz už v snímkach dekodéra, alebo až za nimi (rovina nad videom, televízor).
//!
//! Postreh vlastníka (02 X96, test 8. 12.): film S3 po Stop a „Pokračovať od minúty“ má prvé ~2 s „sivý nádych“,
//! potom je obraz normálny (bod 13); IPTV stanica A po prepnutí prvých 5–8 s „zosivený obraz“ (bod 22). Denník: brána
//! dekodéra začala obrazom IDR (`FILM_BRANA dovod=start druh=idr cakanie_na_idr_ms=0–3`), film S3 bez zmeny režimu
//! (`modeset=nie`) – nejde o čakanie na IDR ani o novú synchronizáciu televízora.
//!
//! Čo sa dá z kódu vylúčiť [F, kód]: OSD S3 je pri štarte skryté (`OsdS3::z_udajov` → `viditelne: false`), správa
//! o zvuku IPTV sa ukáže len po žiadosti (`StanicaPrudu::kolo_zvuku`), hlavnú rovinu prvá snímka vypne
//! (`Kms::zobraz_snimku`, Amlogic `meson_plane_atomic_disable` to dovolí); rovina videa meson (VD1) nemá vlastnosti
//! `COLOR_ENCODING` ani `COLOR_RANGE` (jadro Linux `drivers/gpu/drm/meson/meson_overlay.c` ich nevytvára) – YCbCr
//! ide z dekodéra do HDMI bez prevodu, nič sa „neskôr nenastavuje“.
//!
//! Ostávajú hypotézy [H]: (1) prvé snímky z dekodéra sú sivšie (meson-vdec chybu snímky nehlási – zlá prvá
//! referencia by sa niesla obrazmi P až po ďalší obraz I/IDR: S3 ~2 s, IPTV skupina obrazov 5–8 s); (2) televízor
//! (dynamický kontrast, stmievanie podsvietenia) sa po čiernej medzi Domovom a filmom prispôsobuje niekoľko sekúnd.
//!
//! Riadok (raz za film/stanicu, po [`CASY_MS`] poslednej vzorke alebo na konci, ak film skončil skôr):
//! ```text
//! FILM_ZACIATOK_OBRAZU hlavna=<vypnuta|priehladna|pod_videom|ostava|-> roviny=<video:…/hlavna:…> farba=<z>/<p>/<m>/<obm|plny|?> vzorky=<ms>:<y5>/<y50>/<y95>/<s>[o],… hore=<jas>,…
//! FILM_CISTY_ZACIATOK skrytych=<n> ms=<n> dovod=cista|lehota|chyba|bez_drzania|koniec citanie_us=<max>/<súčet>/<počet> prva_ms=<n|-> vzorky=<y5/y50/y95/s,…|->   (H171, H176, H195)
//! ```
//! - `hore` (H171, bod 36 – „tenký biely pásik úplne hore“): medián jasu prvých dvoch riadkov snímky pri každej
//!   vzorke; pásik v snímke dekodéra ≈ 235, inak je pásik nad videom (rovina OSD, televízor);
//! - `ms` – čas od prvej zobrazenej snímky (0, 0,5, 1, 2, 3, 5, 8, 12 s), vzorka je snímka, ktorá sa práve posiela
//!   na rovinu videa (procesor ju len číta cez dmabuf – 64 × 36 bodov jasu a 32 × 18 párov farby, ~1 ms);
//! - `y5/y50/y95` – 5., 50. a 95. percentil jasu Y (kód 0–255; obmedzený rozsah 16–235), `s` – priemerná sýtosť
//!   |Cb − 128| + |Cr − 128|; `o` = v tej chvíli bola nad videom zapnutá rovina OSD;
//! - `hlavna` – čo sa pri prvej snímke stalo s hlavnou rovinou (Amlogic: je nad videom), `roviny` – vlastnosti
//!   rovín videa a hlavnej (`zpos`, `alpha`, `blend` = pixel blend mode, `kod` = COLOR_ENCODING, `rozsah` =
//!   COLOR_RANGE; čísla podľa jadra: `drm_color_encoding` 0 BT.601 / 1 BT.709 / 2 BT.2020, `drm_color_range`
//!   0 obmedzený / 1 plný, `DRM_MODE_BLEND_*` 0 predvynásobená / 1 pokrytie / 2 bez alfy), `-` = žiadna;
//! - `farba` – kódy CICP (ITU-T H.273) z kontajnera: základné farby / prenos / matica / rozsah.
//!
//! **Ako čítať:** sivé snímky z dekodéra = prvé vzorky majú `s` blízko 0 a `y5` vysoko (nad ~40) alebo úzke
//! `y5`–`y95` a neskoršie vzorky normálne → chyba je v dekodéri (prvá referencia). `o` pri prvých vzorkách → rovina
//! OSD nad videom. Vzorky od začiatku normálne, bez `o`, `hlavna=vypnuta` a vlastník sivý nádych videl → obraz z
//! krabičky je v poriadku, sivý nádych robí televízor (postup overenia v správe H127).

use std::io;
use std::time::Instant;

use crate::sys;

/// Časy vzoriek od prvej zobrazenej snímky (ms): sivý nádych S3 ~2 s, IPTV 5–8 s, potom porovnanie.
pub const CASY_MS: [u32; 8] = [0, 500, 1000, 2000, 3000, 5000, 8000, 12000];

/// Mriežka vzoriek jasu (stĺpce × riadky); farba má polovičnú (NV12 4:2:0).
const MRIEZKA_X: u32 = 64;
const MRIEZKA_Y: u32 = 36;

/// `DMA_BUF_IOCTL_SYNC` = `_IOW('b', 0, struct dma_buf_sync)` (jadro Linux `include/uapi/linux/dma-buf.h`).
const DMA_BUF_IOCTL_SYNC: std::ffi::c_ulong = (1 << 30) | (8 << 16) | ((b'b' as std::ffi::c_ulong) << 8);
const DMA_BUF_SYNC_READ: u64 = 1;
const DMA_BUF_SYNC_START: u64 = 0;
const DMA_BUF_SYNC_END: u64 = 1 << 2;

/// Štatistika jednej snímky (kódy 0–255).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vzorka {
    pub y5: u8,
    pub y50: u8,
    pub y95: u8,
    /// priemer |Cb − 128| + |Cr − 128|
    pub sytost: u8,
    /// **H171 (bod 36 skúšky 9. 12. – „tenký biely pásik úplne hore“):** medián jasu prvých dvoch riadkov snímky
    /// (64 stĺpcov mriežky) – pásik v snímke dekodéra (~235) alebo až nad ňou (rovina, televízor)
    pub hore: u8,
}

/// **H171 (body 33, 34 skúšky 9. 12.):** snímka dekodéra **bez obsahu** – aspoň ~45 % vzoriek jasu má tú istú
/// strednú hodnotu (±1) a farba nie je žiadna (`sytost` 0 – Cb = Cr = 128 skoro všade). 02 X96 9. 12. [F]: stanica 52
/// trikrát `84/84/84/0`, `106/106/106/0`, `124/124/124/0` prvú 1–2 s, stanica 71 `65/109/109/0`, S3 `85/114/114/0`,
/// `43/43/43/0`; žiadna z 30 normálnych vzoriek IPTV toto nespĺňa (čierna `y50` < 24 a biela `y50` > 220 nie sú
/// sivé – úvodná čierna, titulky na bielom).
pub fn siva_dekodera(v: &Vzorka) -> bool {
    v.sytost == 0 && (24..=220).contains(&v.y50) && (v.y95 - v.y50 <= 1 || v.y50 - v.y5 <= 1)
}

/// **H195 – po posune** (postreh vlastníka 10. 12. 18:09: „1× dopredu → zamrzne, posunie, často štvorčeky,
/// zosivenie, potom nabehne“): snímka dekodéra po reštarte (posun = `STREAMOFF`), ktorá je **z veľkej časti sivá** –
/// aspoň ~45 % vzoriek jasu má tú istú strednú hodnotu (±1) ako pri [`siva_dekodera`], ale farba len skoro žiadna
/// (`sytost` ≤ 2: časť snímky už dekódovaná, zvyšok sivé plátno – S3 9. 12. `85/114/114/0` [F]). Platí len po posune
/// a len kým je na rovine kópia poslednej snímky – omyl (plochá sivá scéna) znamená najviac
/// [`NAJDLHSIE_SIVE_PO_POSUNE`] dlhšie stojaci obraz, nie chybu.
pub fn siva_po_posune(v: &Vzorka) -> bool {
    v.sytost <= 2 && (24..=220).contains(&v.y50) && (v.y95 - v.y50 <= 1 || v.y50 - v.y5 <= 1)
}

/// **H195 (doplnok vlastníka 10. 12. 19:59 – IPTV „~2 s sivá, miestami kocky, zakaždým ~1 s sivšia“):** snímka
/// dekodéra **nedokončená** – zdvihnutá čierna a nízky kontrast pri skoro žiadnej farbe (`y5` ≥ 40, `y95 − y5` ≤ 110,
/// sýtosť ≤ 12, stred 24–220). Denník 10. 12. 19:44–19:57 [F]: po prepnutí stanice prvých ~1–2 s vzorky
/// `124/138/165/8`, `102/138/195/9`, `127/171/217/11`, `96/116/144/7`, `78/96/123/9`, `42/56/114/8` (pri 0, 0,5 a 1 s
/// skoro rovnaké – obraz stojí), od 2 s `16/31/70/8`, `16/44/112/9` …; aj začiatok filmu S3 `72/103/137/10` → `29/60/78`.
/// [H] prvý obraz IDR dekodér nedokončil (sivé plátno) a snímky P z neho dedia sivú do ďalšieho IDR. Omyl (svetlá
/// scéna s nízkym kontrastom) znamená len kratšie dlhšie držaný predošlý obraz – lehota [`NAJDLHSIE_NEDOKONCENE`].
pub fn nedokoncena_dekodera(v: &Vzorka) -> bool {
    v.y5 >= 40 && v.y95.saturating_sub(v.y5) <= 110 && v.sytost <= 12 && (24..=220).contains(&v.y50)
}

/// **H195 (doplnok 19:59):** na začiatku stanice najdlhšie skrývanie nedokončených snímok – od prvej snímky dekodéra
/// (sivé podľa [`siva_dekodera`] ostávajú pod lehotou [`NAJDLHSIE_SIVE`] od začiatku stanice).
pub const NAJDLHSIE_NEDOKONCENE: std::time::Duration = std::time::Duration::from_millis(2000);

/// **H195:** po posune najdlhšie skrývanie sivých snímok – od prvej snímky dekodéra po posune (čakanie na údaje
/// a dekódovanie po cieľ do lehoty nepatria; 10. 12. prvá nová snímka 0,6–2 s po posune [F]).
pub const NAJDLHSIE_SIVE_PO_POSUNE: std::time::Duration = std::time::Duration::from_millis(1500);

/// **H195:** najviac vzoriek posúdených snímok v riadku `FILM_POSUN_CISTY` (meranie – ako vyzerá obraz po posune).
const VZORIEK_PO_POSUNE: usize = 6;

/// **H171:** najdlhšie skrývanie sivých snímok dekodéra – **od začiatku stanice** (H176 D2: od žiadosti o stanicu,
/// nie od prvej snímky; inak by obraz predošlej stanice so zvukom novej stál až 3 s + 5 s). 9. 12. prvá snímka
/// 1,0–3,8 s po štarte, sivá fáza 1–2 s [F] – potom sa ukáže, čo je (aj sivé).
pub const NAJDLHSIE_SIVE: std::time::Duration = std::time::Duration::from_secs(5);

/// **H171 – čistý začiatok stanice** (body 33, 34 skúšky 9. 12.: „po prepnutí veľmi často sivý a kockovaný obraz“):
/// kým stanica neukázala prvú snímku a na obrazovke je ešte **nenahradená snímka predošlej stanice** (H122, H176 d5 –
/// prvá stanica po Domove ani po vypršaní držania nič neskrýva, inak by namiesto sivej bola čierna), každá snímka
/// určená na obrazovku sa pred zobrazením posúdi ([`citaj_snimku`] – 64 × 36 bodov cez dmabuf, čas v `citanie_us`);
/// sivá snímka dekodéra ([`siva_dekodera`]) sa nezobrazí – ostáva snímka predošlej stanice, najviac do
/// [`NAJDLHSIE_SIVE`] od začiatku stanice. Prvá čistá snímka (alebo lehota, chyba čítania, nič držané) bránu otvorí
/// natrvalo.
#[derive(Debug)]
pub struct CistyZaciatok {
    zapnuty: bool,
    /// začiatok stanice (žiadosť – otváranie prúdu)
    start: Instant,
    hotovo: bool,
    skrytych: u32,
    /// dôvod otvorenia: `cista`, `lehota`, `chyba`, `bez_drzania` (H176 d5), `koniec` (H176 d2)
    dovod: &'static str,
    /// ms od začiatku stanice po otvorenie brány
    ms: u128,
    /// H176 d3: čítanie snímok cez dmabuf – najdlhšie a súčet (µs), počet čítaní
    citanie_najviac_us: u128,
    citanie_spolu_us: u128,
    citani: u32,
    vypisany: bool,
    /// **H195:** brána po posune (nie začiatok stanice) – prvá posúdená snímka (od nej lehota) a vzorky do denníka
    posun: bool,
    prva: Option<Instant>,
    vzorky: Vec<Vzorka>,
    /// **H236:** film S3 – pod skrytou snímkou je čierna hlavná rovina prehrávača (`Kms::nastav_pre_video`); sivá
    /// snímka sa skryje aj bez držanej snímky predošlej stanice (vlastník 12. 12.: radšej čierna ako sivá)
    cierna_pod: bool,
}

impl CistyZaciatok {
    /// `zapnuty` – živá stanica (IPTV); film S3 a súbor nie. `start` – začiatok stanice.
    pub fn novy(zapnuty: bool, start: Instant) -> CistyZaciatok {
        CistyZaciatok {
            zapnuty,
            start,
            hotovo: false,
            skrytych: 0,
            dovod: "",
            ms: 0,
            citanie_najviac_us: 0,
            citanie_spolu_us: 0,
            citani: 0,
            vypisany: false,
            posun: false,
            prva: None,
            vzorky: Vec::new(),
            cierna_pod: false,
        }
    }

    /// **H236 – čistý začiatok filmu S3** (skúška 12. 12. na 02 X96 Max Plus: „sivá obrazovka 1,5–2 s na začiatku“,
    /// `FILM_START … obraz_ms=2076 sive=0` – brána bola len pre IPTV; 9. 12. S3 aj `85/114/114/0` [F]): sivé
    /// a nedokončené snímky dekodéra sa nezobrazia, kým je na hlavnej rovine čierna prehrávača – lehoty
    /// [`NAJDLHSIE_SIVE`] (**H276:** od prvej snímky dekodéra, nie od začiatku filmu – pomalé otvorenie prúdu S3 by ju
    /// minulo) a [`NAJDLHSIE_NEDOKONCENE`] od prvej snímky. Držaná snímka
    /// predošlého prehrávača (zmena stopy – `PONECHAJ_OBRAZ`) ostáva ako pri stanici.
    pub fn film(start: Instant) -> CistyZaciatok {
        CistyZaciatok { cierna_pod: true, ..CistyZaciatok::novy(true, start) }
    }

    /// **H176 d5, H236:** na obrazovke nie je nenahradená snímka predošlej stanice – otvoriť bránu bez čítania
    /// (stanica: skrytá snímka by dala čiernu namiesto sivej)? Film S3 nie – čierna je lepšia ako sivá.
    pub fn bez_drzania_otvori(&self) -> bool {
        !self.cierna_pod
    }

    /// **H195 – čistý obraz po posune:** kým je na rovine kópia poslednej snímky (posun počas hrania), každá snímka
    /// určená na obrazovku sa posúdi ([`siva_po_posune`]); sivá sa nezobrazí – kópia ostáva, najviac
    /// [`NAJDLHSIE_SIVE_PO_POSUNE`] od prvej snímky po posune. `start` – posun. Riadok `FILM_POSUN_CISTY`.
    pub fn po_posune(start: Instant) -> CistyZaciatok {
        CistyZaciatok { posun: true, ..CistyZaciatok::novy(true, start) }
    }

    /// Treba posúdiť snímku pred zobrazením?
    pub fn treba(&self) -> bool {
        self.zapnuty && !self.hotovo
    }

    fn otvor(&mut self, teraz: Instant, dovod: &'static str) {
        self.hotovo = true;
        self.dovod = dovod;
        self.ms = teraz.saturating_duration_since(self.start).as_millis();
    }

    /// **H176 d5:** na obrazovke nie je nenahradená snímka predošlej stanice (prvá stanica po Domove, držanie
    /// vypršalo) – brána sa otvorí bez čítania (skrytá snímka by dala čiernu).
    pub fn bez_drzania(&mut self, teraz: Instant) {
        self.otvor(teraz, "bez_drzania");
    }

    /// Posúdi vzorku snímky určenej na obrazovku v čase `teraz` (čítanie trvalo `citanie`): `true` = zobraziť (brána
    /// sa otvorí), `false` = skryť (sivá snímka dekodéra a lehota od začiatku stanice ešte trvá).
    pub fn posud(
        &mut self,
        teraz: Instant,
        vzorka: &Result<Vzorka, String>,
        citanie: std::time::Duration,
    ) -> bool {
        let us = citanie.as_micros();
        self.citanie_najviac_us = self.citanie_najviac_us.max(us);
        self.citanie_spolu_us += us;
        self.citani += 1;
        let t = teraz.saturating_duration_since(self.start);
        // H195: vzorky posúdených snímok do riadku (meranie) a prvá snímka (lehoty od nej)
        if let Ok(v) = vzorka
            && self.vzorky.len() < VZORIEK_PO_POSUNE
        {
            self.vzorky.push(*v);
        }
        let od_prvej = teraz.saturating_duration_since(*self.prva.get_or_insert(teraz));
        // H195: po posune lehota od prvej snímky a mierne prísnejšia sivá (časť už dekódovaná); doplnok 19:59: aj
        // nedokončená (zdvihnutá čierna, nízky kontrast) – po posune aj na začiatku stanice
        let posun = self.posun;
        // H276 (02 X96 15. 12. 21:32 [F]: film S3 od začiatku – prúd sa otváral 5255 ms, prvá snímka 5865 ms po
        // žiadosti, lehota 5 s od žiadosti už uplynula → sivé snímky `120/122/123/0` (0–3 s) sa ukázali, `skrytych=0
        // dovod=lehota`): pri filme (čierna pod videom) sa lehota sivých snímok počíta od **prvej snímky dekodéra** –
        // čakanie na server do nej nepatrí; stanica IPTV ostáva od začiatku stanice (H176 D2 – držaná snímka predošlej
        // stanice so zvukom novej)
        let t_sive = if self.cierna_pod { od_prvej } else { t };
        let skryt = |v: &Vzorka| {
            if posun {
                (siva_po_posune(v) || nedokoncena_dekodera(v)) && od_prvej < NAJDLHSIE_SIVE_PO_POSUNE
            } else {
                (siva_dekodera(v) && t_sive < NAJDLHSIE_SIVE)
                    || (nedokoncena_dekodera(v)
                        && t_sive < NAJDLHSIE_SIVE
                        && od_prvej < NAJDLHSIE_NEDOKONCENE)
            }
        };
        let dovod = match vzorka {
            Ok(v) if skryt(v) => {
                self.skrytych += 1;
                return false;
            }
            Ok(v) if siva_dekodera(v) || siva_po_posune(v) || nedokoncena_dekodera(v) => "lehota",
            Ok(_) => "cista",
            Err(_) => "chyba",
        };
        self.otvor(teraz, dovod);
        true
    }

    /// Koľko sivých snímok sa skrylo.
    pub fn skrytych(&self) -> u32 {
        self.skrytych
    }

    /// Riadok denníka po otvorení brány (raz; IPTV vždy, keď sa niečo čítalo alebo skrylo – H176 d3 čas čítania):
    /// `FILM_CISTY_ZACIATOK skrytych=<n> ms=<od začiatku stanice> dovod=cista|lehota|chyba|bez_drzania|koniec
    /// citanie_us=<najviac>/<súčet>/<počet> prva_ms=<prvá snímka od začiatku stanice> vzorky=<posúdené snímky>`
    /// (H195 – čas do čistého obrazu je `ms`, z toho skrývanie `ms − prva_ms`). `koniec` = `true` – stanica skončila
    /// skôr, ako bránu otvorila (H176 d2).
    pub fn riadok(&mut self, teraz: Instant, koniec: bool) -> Option<String> {
        if self.vypisany || !self.zapnuty {
            return None;
        }
        if !self.hotovo {
            if !koniec || (self.skrytych == 0 && self.citani == 0) {
                return None;
            }
            self.otvor(teraz, "koniec");
        }
        if self.skrytych == 0 && self.citani == 0 {
            return None;
        }
        self.vypisany = true;
        if self.posun {
            // H195: po posune vždy aj vzorky posúdených snímok (y5/y50/y95/sýtosť) – ako vyzerá obraz po reštarte
            let vzorky: Vec<String> =
                self.vzorky.iter().map(|v| format!("{}/{}/{}/{}", v.y5, v.y50, v.y95, v.sytost)).collect();
            return Some(format!(
                "FILM_POSUN_CISTY skrytych={} ms={} dovod={} citanie_us={}/{}/{} vzorky={}",
                self.skrytych,
                self.ms,
                self.dovod,
                self.citanie_najviac_us,
                self.citanie_spolu_us,
                self.citani,
                if vzorky.is_empty() { "-".to_string() } else { vzorky.join(",") }
            ));
        }
        // H195 (doplnok 19:59): prvá snímka dekodéra od začiatku stanice a vzorky – čas do čistého obrazu = `ms`,
        // z toho skrývanie `ms − prva_ms`
        let prva_ms = self
            .prva
            .map_or("-".to_string(), |p| p.saturating_duration_since(self.start).as_millis().to_string());
        let vzorky: Vec<String> =
            self.vzorky.iter().map(|v| format!("{}/{}/{}/{}", v.y5, v.y50, v.y95, v.sytost)).collect();
        Some(format!(
            "FILM_CISTY_ZACIATOK skrytych={} ms={} dovod={} citanie_us={}/{}/{} prva_ms={prva_ms} vzorky={}",
            self.skrytych,
            self.ms,
            self.dovod,
            self.citanie_najviac_us,
            self.citanie_spolu_us,
            self.citani,
            if vzorky.is_empty() { "-".to_string() } else { vzorky.join(",") }
        ))
    }
}

/// Percentil `p` (0–100) z histogramu `n` hodnôt – najmenšia hodnota, pod ktorou (vrátane) je aspoň `p` % vzoriek.
fn percentil(hist: &[u32; 256], n: u32, p: u32) -> u8 {
    let ciel = (u64::from(n) * u64::from(p)).div_ceil(100).max(1);
    let mut s = 0u64;
    for (h, &c) in hist.iter().enumerate() {
        s += u64::from(c);
        if s >= ciel {
            return h as u8;
        }
    }
    255
}

/// Štatistika snímky NV12 z mriežky vzoriek vo viditeľnej časti `sirka` × `vyska`: `y` jas s riadkom `riadok_y`
/// bajtov, `uv` prekladané Cb, Cr (4:2:0) s riadkom `riadok_uv`. `None` = rovina je kratšia ako rozmer.
pub fn vzorka_nv12(
    y: &[u8],
    riadok_y: usize,
    uv: &[u8],
    riadok_uv: usize,
    sirka: u32,
    vyska: u32,
) -> Option<Vzorka> {
    if sirka < 2 || vyska < 2 {
        return None;
    }
    let mut hist = [0u32; 256];
    let mut n = 0u32;
    for j in 0..MRIEZKA_Y {
        let r = ((2 * j + 1) * vyska / (2 * MRIEZKA_Y)) as usize;
        for i in 0..MRIEZKA_X {
            let x = ((2 * i + 1) * sirka / (2 * MRIEZKA_X)) as usize;
            hist[*y.get(r * riadok_y + x)? as usize] += 1;
            n += 1;
        }
    }
    let (fx, fy) = (MRIEZKA_X / 2, MRIEZKA_Y / 2);
    let (cw, ch) = (sirka / 2, vyska / 2);
    let mut sucet = 0u64;
    for j in 0..fy {
        let r = ((2 * j + 1) * ch / (2 * fy)) as usize;
        for i in 0..fx {
            let x = ((2 * i + 1) * cw / (2 * fx)) as usize;
            let p = r * riadok_uv + 2 * x;
            let (cb, cr) = (*uv.get(p)?, *uv.get(p + 1)?);
            sucet += u64::from(cb.abs_diff(128)) + u64::from(cr.abs_diff(128));
        }
    }
    // H171: prvé dva riadky (64 stĺpcov) – medián jasu
    let mut hist_hore = [0u32; 256];
    let mut n_hore = 0u32;
    for r in 0..2usize.min(vyska as usize) {
        for i in 0..MRIEZKA_X {
            let x = ((2 * i + 1) * sirka / (2 * MRIEZKA_X)) as usize;
            hist_hore[*y.get(r * riadok_y + x)? as usize] += 1;
            n_hore += 1;
        }
    }
    Some(Vzorka {
        y5: percentil(&hist, n, 5),
        y50: percentil(&hist, n, 50),
        y95: percentil(&hist, n, 95),
        sytost: (sucet / u64::from(fx * fy)).min(255) as u8,
        hore: percentil(&hist_hore, n_hore, 50),
    })
}

/// Synchronizácia dmabuf pre čítanie procesorom (začiatok/koniec); chyba sa ignoruje – súvislá pamäť dekodéra
/// (videobuf2-dma-contig) je čitateľná aj bez nej, synchronizácia len zaručí aktuálny obsah pri pamäti s vyrovnávaním.
fn synchronizuj(fd: i32, priznak: u64) {
    let mut p = DMA_BUF_SYNC_READ | priznak;
    let _ = sys::ioctl_struct(fd, DMA_BUF_IOCTL_SYNC, &mut p);
}

/// **H136:** synchronizácia dmabuf na čítanie procesorom pre kópiu snímky v pauze (`spanok_dekodera`) – `true`
/// začiatok, `false` koniec čítania.
pub(crate) fn synchronizuj_citanie(fd: i32, zaciatok: bool) {
    synchronizuj(fd, if zaciatok { DMA_BUF_SYNC_START } else { DMA_BUF_SYNC_END });
}

/// Prečíta vzorku snímky dekodéra: `roviny` = (dmabuf, posun, riadok) jasu a farby (ako `roviny_kms`), viditeľná
/// časť `sirka` × `vyska`. Mapuje len na čítanie a len toľko, koľko treba; snímku musí držať volajúci (dekodér do nej
/// nepíše).
pub fn citaj_snimku(roviny: [(i32, u32, u32); 2], sirka: u32, vyska: u32) -> io::Result<Vzorka> {
    let [(fd_y, posun_y, riadok_y), (fd_uv, posun_uv, riadok_uv)] = roviny;
    let dlzka_y = posun_y as usize + riadok_y as usize * vyska as usize;
    let dlzka_uv = posun_uv as usize + riadok_uv as usize * vyska.div_ceil(2) as usize;
    let zla = || io::Error::other("snímka je kratšia ako rozmer");
    let spolu = fd_y == fd_uv;
    // za koncom buffra sa nemapuje (čítanie tam = SIGBUS); dĺžku nevie len veľmi staré jadro – potom ju stráži mmap
    let kratky = |fd: i32, treba: usize| sys::dlzka_za_deskriptorom(fd).is_ok_and(|n| n < treba as u64);
    if kratky(fd_y, if spolu { dlzka_y.max(dlzka_uv) } else { dlzka_y })
        || (!spolu && kratky(fd_uv, dlzka_uv))
    {
        return Err(zla());
    }
    let mapa_y = sys::MapaCitania::otvor(fd_y, if spolu { dlzka_y.max(dlzka_uv) } else { dlzka_y }, 0)?;
    let mapa_uv = if spolu { None } else { Some(sys::MapaCitania::otvor(fd_uv, dlzka_uv, 0)?) };
    synchronizuj(fd_y, DMA_BUF_SYNC_START);
    if !spolu {
        synchronizuj(fd_uv, DMA_BUF_SYNC_START);
    }
    let b_y = mapa_y.bajty();
    let b_uv = mapa_uv.as_ref().map_or(b_y, |m| m.bajty());
    let v = vzorka_nv12(
        b_y.get(posun_y as usize..).unwrap_or_default(),
        riadok_y as usize,
        b_uv.get(posun_uv as usize..).unwrap_or_default(),
        riadok_uv as usize,
        sirka,
        vyska,
    );
    synchronizuj(fd_y, DMA_BUF_SYNC_END);
    if !spolu {
        synchronizuj(fd_uv, DMA_BUF_SYNC_END);
    }
    v.ok_or_else(zla)
}

/// Vzorky obrazu od prvej zobrazenej snímky a riadok `FILM_ZACIATOK_OBRAZU`.
#[derive(Debug, Default)]
pub struct ZaciatokObrazu {
    /// prvá zobrazená snímka
    od: Option<Instant>,
    /// (ms od prvej snímky, vzorka alebo chyba čítania, OSD zapnuté)
    vzorky: Vec<(u32, Result<Vzorka, String>, bool)>,
    /// hlavná rovina pri prvej snímke a vlastnosti rovín (z KMS pri prvej vzorke)
    hlavna: &'static str,
    roviny: String,
    /// kódy CICP z kontajnera (`z/p/m/rozsah`)
    farba: String,
    vypisany: bool,
}

impl ZaciatokObrazu {
    /// `farba` – popis farby videa z kontajnera ([`popis_farby`]).
    pub fn nove(farba: String) -> ZaciatokObrazu {
        ZaciatokObrazu { farba, hlavna: "-", roviny: "-".into(), ..ZaciatokObrazu::default() }
    }

    /// Má sa práve zobrazená snímka (v čase `teraz`) vzorkovať? Prvá snímka áno, potom pri každom čase z
    /// [`CASY_MS`]; po chybe čítania už nie (žiadne opakované volania jadra naprázdno).
    pub fn treba(&self, teraz: Instant) -> bool {
        if self.vypisany || self.vzorky.iter().any(|v| v.1.is_err()) {
            return false;
        }
        let Some(od) = self.od else { return true };
        let ms = teraz.saturating_duration_since(od).as_millis();
        CASY_MS.get(self.vzorky.len()).is_some_and(|&c| ms >= u128::from(c))
    }

    /// Treba ešte stav rovín z KMS (pred prvou vzorkou)?
    pub fn treba_roviny(&self) -> bool {
        self.vzorky.is_empty()
    }

    /// Pri prvej vzorke: stav rovín z KMS (hlavná rovina pri prvej snímke, vlastnosti rovín).
    pub fn roviny_pri_starte(&mut self, hlavna: &'static str, roviny: String) {
        self.hlavna = hlavna;
        self.roviny = roviny;
    }

    /// Pridá vzorku snímky zobrazenej v čase `teraz` (`osd` = rovina OSD nad videom zapnutá).
    pub fn pridaj(&mut self, teraz: Instant, vzorka: Result<Vzorka, String>, osd: bool) {
        let od = *self.od.get_or_insert(teraz);
        let ms = teraz.saturating_duration_since(od).as_millis().min(u128::from(u32::MAX)) as u32;
        self.vzorky.push((ms, vzorka, osd));
    }

    /// Riadok, keď sú všetky vzorky (raz); inak `None`.
    pub fn riadok_hotovy(&mut self) -> Option<String> {
        (self.vzorky.len() >= CASY_MS.len() || self.vzorky.iter().any(|v| v.1.is_err()))
            .then(|| self.riadok())
            .flatten()
    }

    /// Riadok na konci filmu (ak ešte nebol a je aspoň jedna vzorka); ďalšie volanie `None`.
    pub fn riadok(&mut self) -> Option<String> {
        if self.vypisany || self.vzorky.is_empty() {
            return None;
        }
        self.vypisany = true;
        let vzorky: Vec<String> = self
            .vzorky
            .iter()
            .map(|(ms, v, osd)| match v {
                Ok(v) => {
                    format!("{ms}:{}/{}/{}/{}{}", v.y5, v.y50, v.y95, v.sytost, if *osd { "o" } else { "" })
                }
                Err(e) => format!("{ms}:chyba({})", e.replace([' ', ','], "_")),
            })
            .collect();
        // H171 (bod 36): jas prvých riadkov každej vzorky (biely pásik hore v snímke dekodéra ~235)
        let hore: Vec<String> = self
            .vzorky
            .iter()
            .map(|(_, v, _)| v.as_ref().map_or("-".into(), |v| v.hore.to_string()))
            .collect();
        Some(format!(
            "FILM_ZACIATOK_OBRAZU hlavna={} roviny={} farba={} vzorky={} hore={}",
            self.hlavna,
            self.roviny,
            self.farba,
            vzorky.join(","),
            hore.join(",")
        ))
    }
}

/// Popis farby videa z kontajnera: `zakladne/prenos/matica/rozsah` (CICP, ITU-T H.273; 2 = nešpecifikované).
pub fn popis_farby(f: &orchidea_media::stopa::FarbaVidea) -> String {
    let rozsah = match f.plny_rozsah {
        Some(true) => "plny",
        Some(false) => "obm",
        None => "?",
    };
    format!("{}/{}/{}/{rozsah}", f.zakladne, f.prenos, f.matica)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::time::Duration;

    /// Snímka NV12 `w` × `h` s riadkom `riadok`: jas z funkcie bodu, farba stála.
    fn snimka(
        w: u32,
        h: u32,
        riadok: usize,
        jas: impl Fn(u32, u32) -> u8,
        cb: u8,
        cr: u8,
    ) -> (Vec<u8>, Vec<u8>) {
        let mut y = vec![0u8; riadok * h as usize];
        for r in 0..h {
            for x in 0..w {
                y[r as usize * riadok + x as usize] = jas(x, r);
            }
        }
        let mut uv = vec![0u8; riadok * (h as usize / 2)];
        for r in 0..h as usize / 2 {
            for x in 0..w as usize / 2 {
                uv[r * riadok + 2 * x] = cb;
                uv[r * riadok + 2 * x + 1] = cr;
            }
        }
        (y, uv)
    }

    #[test]
    fn siva_snimka_je_plocha_a_bez_farby() {
        // nevyplnená / sivá snímka dekodéra: Y = Cb = Cr = 128
        let (y, uv) = snimka(1920, 800, 1920, |_, _| 128, 128, 128);
        let v = vzorka_nv12(&y, 1920, &uv, 1920, 1920, 800).unwrap();
        assert_eq!(v, Vzorka { y5: 128, y50: 128, y95: 128, sytost: 0, hore: 128 });
    }

    /// **H171:** sivé snímky dekodéra zo skúšky 9. 12. (02 X96, `FILM_ZACIATOK_OBRAZU`) sa poznajú, normálne vzorky
    /// staníc IPTV z toho istého večera nie (žiadna falošná sivá – inak by sa nová stanica zbytočne zdržala).
    #[test]
    fn h171_siva_snimka_dekodera_zo_skusky() {
        let v = |y5, y50, y95, sytost| Vzorka { y5, y50, y95, sytost, hore: y50 };
        // sivé: stanica 52 (3×), stanica 71, S3 film 3 a film 9
        for s in [
            v(84, 84, 84, 0),
            v(106, 106, 106, 0),
            v(124, 124, 124, 0),
            v(65, 109, 109, 0),
            v(85, 114, 114, 0),
        ] {
            assert!(siva_dekodera(&s), "{s:?}");
        }
        assert!(siva_dekodera(&v(43, 43, 43, 0)));
        // normálne vzorky 9. 12. (aj tmavé, čiernobiele a biele) a nejednoznačné so štipkou farby (stanice 50, 70, 1 –
        // sýtosť 4: možno sivé, ale pravidlo ich nezdrží; S3 film 1 `83/106/130/0` – rozpätie) – nie
        for s in [
            v(47, 93, 251, 31),
            v(16, 16, 32, 1),
            v(19, 49, 70, 18),
            v(16, 41, 88, 4),
            v(64, 74, 122, 4),
            v(124, 133, 194, 4),
            v(16, 117, 201, 0),
            v(16, 27, 88, 2),
            v(16, 21, 23, 5),
            v(16, 16, 17, 1),
            v(17, 21, 63, 4),
            v(1, 64, 126, 4),
            v(94, 133, 188, 4),
            v(254, 255, 255, 0),
            v(107, 110, 119, 0),
            v(83, 106, 130, 0),
            v(7, 150, 201, 10),
        ] {
            assert!(!siva_dekodera(&s), "{s:?}");
        }
    }

    /// **H171, H176 D2/d2/d3:** čistý začiatok – sivé snímky sa skryjú, prvá čistá bránu otvorí (riadok raz, s časom
    /// čítania); lehota [`NAJDLHSIE_SIVE`] od **začiatku stanice**; bez držanej snímky sa neskrýva; stanica skončená
    /// počas skrývania napíše `dovod=koniec`; film S3 (vypnutý) nič.
    #[test]
    fn h171_cisty_zaciatok() {
        let siva = Ok(Vzorka { y5: 84, y50: 84, y95: 84, sytost: 0, hore: 84 });
        let dobra = Ok(Vzorka { y5: 16, y50: 16, y95: 32, sytost: 1, hore: 16 });
        let us = |n| Duration::from_micros(n);
        let t0 = Instant::now();
        let prva = t0 + Duration::from_millis(1500);
        let mut c = CistyZaciatok::novy(true, t0);
        assert!(c.treba());
        for i in 0..25u64 {
            assert!(!c.posud(prva + Duration::from_millis(40 * i), &siva, us(900)), "snímka {i}");
        }
        assert!(c.riadok(prva, false).is_none(), "ešte nie je otvorená");
        assert!(c.posud(prva + Duration::from_millis(1018), &dobra, us(1200)));
        assert!(!c.treba());
        assert_eq!(c.skrytych(), 25);
        assert_eq!(
            c.riadok(prva, false).as_deref(),
            Some(
                "FILM_CISTY_ZACIATOK skrytych=25 ms=2518 dovod=cista citanie_us=1200/23700/26 prva_ms=1500 \
                 vzorky=84/84/84/0,84/84/84/0,84/84/84/0,84/84/84/0,84/84/84/0,84/84/84/0"
            )
        );
        assert!(c.riadok(prva, true).is_none(), "raz");
        // D2: lehota od začiatku stanice – prvá snímka o 2,9 s, sivá ukázaná o 5 s (nie o 7,9 s)
        let mut c = CistyZaciatok::novy(true, t0);
        assert!(!c.posud(t0 + Duration::from_millis(2900), &siva, us(800)));
        assert!(!c.posud(t0 + NAJDLHSIE_SIVE - Duration::from_millis(1), &siva, us(800)));
        assert!(c.posud(t0 + NAJDLHSIE_SIVE, &siva, us(800)));
        assert_eq!(
            c.riadok(t0, false).as_deref(),
            Some(
                "FILM_CISTY_ZACIATOK skrytych=2 ms=5000 dovod=lehota citanie_us=800/2400/3 prva_ms=2900 \
                 vzorky=84/84/84/0,84/84/84/0,84/84/84/0"
            )
        );
        // čistá hneď – riadok s časom čítania (d3)
        let mut c = CistyZaciatok::novy(true, t0);
        assert!(c.posud(prva, &dobra, us(700)));
        assert_eq!(
            c.riadok(prva, false).as_deref(),
            Some(
                "FILM_CISTY_ZACIATOK skrytych=0 ms=1500 dovod=cista citanie_us=700/700/1 prva_ms=1500 vzorky=16/16/32/1"
            )
        );
        // chyba čítania – brána sa otvorí
        let mut c = CistyZaciatok::novy(true, t0);
        assert!(!c.posud(prva, &siva, us(10)));
        assert!(c.posud(prva + Duration::from_millis(40), &Err("x".into()), us(10)));
        assert!(c.riadok(prva, false).is_some_and(|r| r.contains("skrytych=1 ms=1540 dovod=chyba")));
        // d5: nič sa nedrží (prvá stanica po Domove) – bez čítania, bez skrývania, bez riadku
        let mut c = CistyZaciatok::novy(true, t0);
        c.bez_drzania(prva);
        assert!(!c.treba());
        assert!(c.riadok(prva, true).is_none());
        // d2: stanica skončila počas skrývania (rýchle šípky) – riadok s dôvodom koniec
        let mut c = CistyZaciatok::novy(true, t0);
        assert!(!c.posud(prva, &siva, us(900)));
        assert!(!c.posud(prva + Duration::from_millis(40), &siva, us(950)));
        assert!(c.riadok(prva, false).is_none());
        assert_eq!(
            c.riadok(t0 + Duration::from_millis(3000), true).as_deref(),
            Some(
                "FILM_CISTY_ZACIATOK skrytych=2 ms=3000 dovod=koniec citanie_us=950/1850/2 prva_ms=1500 \
                 vzorky=84/84/84/0,84/84/84/0"
            )
        );
        // stanica bez jedinej snímky – nič
        assert!(CistyZaciatok::novy(true, t0).riadok(prva, true).is_none());
        // S3 / súbor – vypnutý
        let mut c = CistyZaciatok::novy(false, t0);
        assert!(!c.treba() && c.riadok(prva, true).is_none());
    }

    /// **H236 – čistý začiatok filmu S3** (skúška 12. 12. na 02 X96 Max Plus: „sivá obrazovka 1,5–2 s na začiatku
    /// filmu“, `FILM_START … obraz_ms=2076 sive=0`): bez držanej snímky sa sivé snímky dekodéra **skryjú** (pod nimi je
    /// čierna hlavná rovina prehrávača) – stanica ich bez držanej snímky ukáže (H176 d5); prvá čistá snímka bránu
    /// otvorí, lehoty ako pri stanici (sivá najviac 5 s od začiatku filmu).
    #[test]
    fn h236_cisty_zaciatok_filmu_s3() {
        let siva = Ok(Vzorka { y5: 85, y50: 114, y95: 114, sytost: 0, hore: 114 });
        let dobra = Ok(Vzorka { y5: 16, y50: 61, y95: 180, sytost: 22, hore: 30 });
        let us = Duration::from_micros(800);
        let t0 = Instant::now();
        let prva = t0 + Duration::from_millis(2076);
        // stanica bez držanej snímky – bránu otvorí bez čítania (ako doteraz); film S3 nie
        assert!(CistyZaciatok::novy(true, t0).bez_drzania_otvori());
        let mut c = CistyZaciatok::film(t0);
        assert!(c.treba() && !c.bez_drzania_otvori());
        // sivé ~1,5 s (37 snímok po 40 ms) – skryté, potom prvá čistá
        for i in 0..37u64 {
            assert!(!c.posud(prva + Duration::from_millis(40 * i), &siva, us), "snímka {i}");
        }
        assert!(c.posud(prva + Duration::from_millis(1480), &dobra, us));
        assert_eq!(c.skrytych(), 37);
        assert!(
            c.riadok(prva, false)
                .is_some_and(|r| r.starts_with("FILM_CISTY_ZACIATOK skrytych=37 ms=3556 dovod=cista"))
        );
        // sivá dlhšie – ukáže sa najneskôr 5 s od prvej snímky dekodéra (H276; predtým od začiatku filmu)
        let mut c = CistyZaciatok::film(t0);
        assert!(!c.posud(prva, &siva, us));
        assert!(!c.posud(t0 + NAJDLHSIE_SIVE, &siva, us));
        assert!(c.posud(prva + NAJDLHSIE_SIVE, &siva, us));
    }

    /// **H276 – pomalé otvorenie prúdu S3** (02 X96 15. 12. 21:32:09 [F]: `FILM_START otvorene_ms=5255 … obraz_ms=5931
    /// sive=0`, `FILM_CISTY_ZACIATOK skrytych=0 ms=5865 dovod=lehota prva_ms=5865 vzorky=120/122/123/0`,
    /// `FILM_ZACIATOK_OBRAZU vzorky=0:120/122/123/0,…,3037:120/122/123/0,…`): sivé snímky filmu sa skryjú aj vtedy,
    /// keď prvá prišla po viac ako 5 s od žiadosti – lehota od prvej snímky; stanica IPTV od začiatku stanice ako
    /// doteraz (H176 D2).
    #[test]
    fn h276_film_pomale_otvorenie_siva_skryta() {
        let siva = Ok(Vzorka { y5: 120, y50: 122, y95: 123, sytost: 0, hore: 122 });
        let dobra = Ok(Vzorka { y5: 16, y50: 16, y95: 49, sytost: 4, hore: 16 });
        let us = Duration::from_micros(900);
        let t0 = Instant::now();
        let prva = t0 + Duration::from_millis(5865);
        let mut c = CistyZaciatok::film(t0);
        // sivé 0–3 s po prvej snímke (vzorky 0, 0,5, 1, 2, 3 s) – skryté, pod nimi čierna prehrávača
        for ms in [0u64, 500, 1000, 2000, 3037] {
            assert!(!c.posud(prva + Duration::from_millis(ms), &siva, us), "{ms} ms");
        }
        assert!(c.posud(prva + Duration::from_millis(3100), &dobra, us));
        assert_eq!(c.skrytych(), 5);
        let r = c.riadok(prva, false).unwrap();
        assert!(r.starts_with("FILM_CISTY_ZACIATOK skrytych=5 ms=8965 dovod=cista"), "{r}");
        assert!(r.contains(" prva_ms=5865 "), "{r}");
        // stanica IPTV: lehota od začiatku stanice (ako doteraz) – sivá po 5,9 s sa ukáže
        let mut s = CistyZaciatok::novy(true, t0);
        assert!(s.posud(prva, &siva, us));
        assert!(s.riadok(prva, false).is_some_and(|r| r.contains(" dovod=lehota ")));
    }

    /// **H195:** po posune – sivá aj s trochou farby (časť snímky dekódovaná, `sytost` ≤ 2) sa skryje, lehota
    /// [`NAJDLHSIE_SIVE_PO_POSUNE`] od **prvej snímky po posune** (nie od posunu – čakanie na údaje do nej nepatrí),
    /// riadok `FILM_POSUN_CISTY` so vzorkami posúdených snímok; bez kópie na rovine (`bez_drzania`) nič.
    #[test]
    fn h195_cisty_obraz_po_posune() {
        let v = |y5, y50, y95, sytost| Vzorka { y5, y50, y95, sytost, hore: y50 };
        let ciastocne_siva = Ok(v(60, 114, 114, 2));
        let dobra = Ok(v(16, 70, 180, 9));
        let us = |n| Duration::from_micros(n);
        let t0 = Instant::now();
        // prvá snímka 1,2 s po posune (údaje zo siete) – skrývanie od nej
        let prva = t0 + Duration::from_millis(1200);
        let mut c = CistyZaciatok::po_posune(t0);
        assert!(c.treba());
        assert!(!c.posud(prva, &ciastocne_siva, us(800)));
        assert!(!c.posud(prva + Duration::from_millis(42), &Ok(v(85, 114, 114, 0)), us(900)));
        assert!(c.riadok(prva, false).is_none(), "ešte nie je otvorená");
        assert!(c.posud(prva + Duration::from_millis(84), &dobra, us(700)));
        assert!(!c.treba());
        assert_eq!(
            c.riadok(prva, false).as_deref(),
            Some(
                "FILM_POSUN_CISTY skrytych=2 ms=1284 dovod=cista citanie_us=900/2400/3 \
                 vzorky=60/114/114/2,85/114/114/0,16/70/180/9"
            )
        );
        assert!(c.riadok(prva, true).is_none(), "raz");
        // lehota od prvej snímky: 1,5 s sivej → ukáže sa (kópia nestojí naveky)
        let mut c = CistyZaciatok::po_posune(t0);
        assert!(!c.posud(prva, &ciastocne_siva, us(800)));
        assert!(!c.posud(
            prva + NAJDLHSIE_SIVE_PO_POSUNE - Duration::from_millis(1),
            &ciastocne_siva,
            us(800)
        ));
        assert!(c.posud(prva + NAJDLHSIE_SIVE_PO_POSUNE, &ciastocne_siva, us(800)));
        assert!(
            c.riadok(prva, false).is_some_and(|r| r.contains("skrytych=2 ") && r.contains("dovod=lehota"))
        );
        // čistá hneď – riadok aj tak (meranie)
        let mut c = CistyZaciatok::po_posune(t0);
        assert!(c.posud(prva, &dobra, us(600)));
        assert!(c.riadok(prva, false).is_some_and(|r| r.contains("skrytych=0 ms=1200 dovod=cista")));
        // kópia na rovine nie je – nič sa neskrýva ani nepíše
        let mut c = CistyZaciatok::po_posune(t0);
        c.bez_drzania(prva);
        assert!(!c.treba() && c.riadok(prva, true).is_none());
        // farebná plocha so stredným jasom nie je sivá ani po posune; začiatok stanice ostáva prísny (sýtosť 0)
        assert!(!siva_po_posune(&v(100, 114, 114, 3)));
        assert!(siva_po_posune(&v(60, 114, 114, 2)) && !siva_dekodera(&v(60, 114, 114, 2)));
        assert!(!siva_po_posune(&v(16, 16, 16, 0)), "čierna nie je sivá");
    }

    /// **H195 (doplnok vlastníka 10. 12. 19:59):** nedokončené snímky po prepnutí stanice (vzorky z denníka 10. 12.)
    /// sa skryjú, najviac 2 s od prvej snímky; normálne prvé snímky staníc (tiež z denníka) nie. Riadok ukáže prvú
    /// snímku a čas do čistého obrazu.
    #[test]
    fn h195_nedokoncene_na_zaciatku_stanice() {
        let v = |y5, y50, y95, sytost| Vzorka { y5, y50, y95, sytost, hore: y50 };
        for s in [
            v(124, 138, 165, 8),
            v(102, 138, 195, 9),
            v(127, 171, 217, 11),
            v(96, 116, 144, 7),
            v(78, 96, 123, 9),
        ] {
            assert!(nedokoncena_dekodera(&s), "{s:?}");
        }
        for s in [
            v(16, 31, 70, 8),
            v(22, 65, 117, 33),
            v(0, 44, 104, 11),
            v(38, 73, 138, 20),
            v(16, 40, 199, 0),
            v(16, 91, 159, 7),
            v(2, 58, 134, 18),
            v(16, 18, 60, 0),
            v(106, 133, 169, 36),
            v(46, 63, 141, 18),
            v(250, 252, 254, 0),
        ] {
            assert!(!nedokoncena_dekodera(&s), "{s:?}");
        }
        let us = |n| Duration::from_micros(n);
        let t0 = Instant::now();
        let prva = t0 + Duration::from_millis(1400);
        let ms = |n| Duration::from_millis(n);
        let mut c = CistyZaciatok::novy(true, t0);
        assert!(!c.posud(prva, &Ok(v(124, 138, 165, 8)), us(800)));
        assert!(!c.posud(prva + ms(500), &Ok(v(124, 138, 165, 7)), us(800)));
        assert!(c.posud(prva + ms(1100), &Ok(v(16, 31, 70, 8)), us(800)));
        assert_eq!(
            c.riadok(prva, false).as_deref(),
            Some(
                "FILM_CISTY_ZACIATOK skrytych=2 ms=2500 dovod=cista citanie_us=800/2400/3 prva_ms=1400 \
                 vzorky=124/138/165/8,124/138/165/7,16/31/70/8"
            )
        );
        // svetlá scéna s nízkym kontrastom – najviac 2 s od prvej snímky, potom sa ukáže
        let mut c = CistyZaciatok::novy(true, t0);
        assert!(!c.posud(prva, &Ok(v(76, 110, 180, 9)), us(800)));
        assert!(!c.posud(prva + NAJDLHSIE_NEDOKONCENE - ms(1), &Ok(v(76, 110, 180, 9)), us(800)));
        assert!(c.posud(prva + NAJDLHSIE_NEDOKONCENE, &Ok(v(76, 110, 180, 9)), us(800)));
        assert!(c.riadok(prva, false).is_some_and(|r| r.contains("skrytych=2 ms=3400 dovod=lehota")));
        // po posune tiež (začiatok filmu S3 10. 12. 72/103/137/10)
        let mut c = CistyZaciatok::po_posune(t0);
        assert!(!c.posud(prva, &Ok(v(72, 103, 137, 10)), us(800)));
        assert!(c.posud(prva + ms(80), &Ok(v(29, 60, 78, 10)), us(800)));
    }

    /// **H171 (bod 36):** biely pásik v prvých riadkoch snímky – `hore` ≈ 235, inak jas hornej časti obrazu.
    #[test]
    fn h171_hore_biely_pasik() {
        let (y, uv) = snimka(1280, 720, 1280, |_, r| if r < 4 { 235 } else { 40 }, 128, 128);
        let v = vzorka_nv12(&y, 1280, &uv, 1280, 1280, 720).unwrap();
        assert_eq!((v.hore, v.y50), (235, 40));
        let (y, uv) = snimka(1280, 720, 1280, |_, _| 40, 128, 128);
        assert_eq!(vzorka_nv12(&y, 1280, &uv, 1280, 1280, 720).unwrap().hore, 40);
    }

    #[test]
    fn prechod_od_ciernej_po_bielu_a_farba() {
        // vodorovný prechod 16–235 (obmedzený rozsah) – percentily blízko okrajov, sýtosť |Cb−128|+|Cr−128| = 40
        let (y, uv) = snimka(1280, 720, 1344, |x, _| (16 + x * 219 / 1279) as u8, 108, 148);
        let v = vzorka_nv12(&y, 1344, &uv, 1344, 1280, 720).unwrap();
        assert!(v.y5 <= 30 && v.y95 >= 220 && (120..=130).contains(&v.y50), "{v:?}");
        assert_eq!(v.sytost, 40);
    }

    #[test]
    fn kratka_rovina_nepadne() {
        let (y, uv) = snimka(64, 36, 64, |_, _| 50, 128, 128);
        assert!(vzorka_nv12(&y, 64, &uv, 64, 1920, 1080).is_none());
        assert!(vzorka_nv12(&y[..10], 64, &uv, 64, 64, 36).is_none());
        assert!(vzorka_nv12(&y, 64, &uv, 64, 1, 1).is_none());
    }

    #[test]
    fn vzorky_v_casoch_a_jeden_riadok() {
        let mut z = ZaciatokObrazu::nove("1/1/1/obm".into());
        let t0 = Instant::now();
        assert!(z.treba(t0), "prvá snímka sa vzorkuje vždy");
        z.roviny_pri_starte("vypnuta", "video:zpos=0/hlavna:zpos=1".into());
        let siva = Vzorka { y5: 120, y50: 128, y95: 136, sytost: 1, hore: 128 };
        let dobra = Vzorka { y5: 16, y50: 90, y95: 230, sytost: 22, hore: 235 };
        z.pridaj(t0, Ok(siva), false);
        assert!(!z.treba(t0 + Duration::from_millis(499)));
        for &ms in &CASY_MS[1..] {
            let t = t0 + Duration::from_millis(u64::from(ms));
            assert!(z.treba(t), "{ms} ms");
            z.pridaj(t, Ok(if ms < 2000 { siva } else { dobra }), ms == 500);
            if ms < 12000 {
                assert!(z.riadok_hotovy().is_none());
            }
        }
        let r = z.riadok_hotovy().unwrap();
        assert_eq!(
            r,
            "FILM_ZACIATOK_OBRAZU hlavna=vypnuta roviny=video:zpos=0/hlavna:zpos=1 farba=1/1/1/obm \
             vzorky=0:120/128/136/1,500:120/128/136/1o,1000:120/128/136/1,2000:16/90/230/22,3000:16/90/230/22,\
             5000:16/90/230/22,8000:16/90/230/22,12000:16/90/230/22 hore=128,128,128,235,235,235,235,235"
        );
        assert!(z.riadok().is_none() && !z.treba(t0 + Duration::from_secs(20)), "riadok len raz");
    }

    #[test]
    fn kratky_film_a_chyba_citania() {
        // stanica prepnutá po 1,2 s: riadok na konci s tým, čo je
        let mut z = ZaciatokObrazu::nove("2/2/2/?".into());
        assert!(z.riadok().is_none(), "bez vzoriek nič");
        let t0 = Instant::now();
        z.pridaj(t0, Ok(Vzorka { y5: 16, y50: 60, y95: 200, sytost: 9, hore: 40 }), false);
        z.pridaj(
            t0 + Duration::from_millis(510),
            Ok(Vzorka { y5: 17, y50: 61, y95: 201, sytost: 10, hore: 41 }),
            false,
        );
        assert_eq!(
            z.riadok().unwrap(),
            "FILM_ZACIATOK_OBRAZU hlavna=- roviny=- farba=2/2/2/? vzorky=0:16/60/200/9,510:17/61/201/10 hore=40,41"
        );
        // chyba čítania: riadok hneď a ďalšie vzorky už nie
        let mut z = ZaciatokObrazu::nove("2/2/2/?".into());
        z.pridaj(t0, Err("Permission denied (os error 13)".into()), false);
        assert!(!z.treba(t0 + Duration::from_secs(1)));
        assert_eq!(
            z.riadok_hotovy().unwrap(),
            "FILM_ZACIATOK_OBRAZU hlavna=- roviny=- farba=2/2/2/? vzorky=0:chyba(Permission_denied_(os_error_13)) hore=-"
        );
    }

    #[test]
    fn farba_z_kontajnera() {
        use orchidea_media::stopa::FarbaVidea;
        assert_eq!(popis_farby(&FarbaVidea::default()), "2/2/2/?");
        let f = FarbaVidea { zakladne: 1, prenos: 1, matica: 1, plny_rozsah: Some(false) };
        assert_eq!(popis_farby(&f), "1/1/1/obm");
        assert_eq!(popis_farby(&FarbaVidea { plny_rozsah: Some(true), ..f }), "1/1/1/plny");
    }

    /// Dočasný súbor s obsahom – otvorený len na čítanie (ako dmabuf `O_RDONLY`); zmaže sa pri zániku.
    struct Subor(std::path::PathBuf, std::fs::File);
    impl Subor {
        fn novy(meno: &str, data: &[u8]) -> Subor {
            let cesta = std::env::temp_dir().join(format!("h127-{}-{meno}", std::process::id()));
            std::fs::write(&cesta, data).unwrap();
            let f = std::fs::File::open(&cesta).unwrap();
            Subor(cesta, f)
        }
        fn fd(&self) -> i32 {
            use std::os::fd::AsRawFd;
            self.1.as_raw_fd()
        }
    }
    impl Drop for Subor {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn citanie_nv12_jeden_buffer_s_posunom_aj_dva() {
        // NV12 (jeden buffer, farba za jasom zarovnanej výšky 736 – ako 1088 pri 1080) a NV12M (dva buffre);
        // súbor namiesto dmabuf – synchronizácia dmabuf na súbore zlyhá a ignoruje sa
        let (w, h, vyska_buffra, riadok) = (1280u32, 720u32, 736u32, 1280usize);
        let (y, uv) =
            snimka(w, vyska_buffra, riadok, |x, r| if r < h { (16 + x % 200) as u8 } else { 255 }, 100, 160);
        let mut spolu = y.clone();
        spolu.extend_from_slice(&uv);
        let s = Subor::novy("nv12", &spolu);
        let posun_uv = (riadok * vyska_buffra as usize) as u32;
        let a = citaj_snimku([(s.fd(), 0, riadok as u32), (s.fd(), posun_uv, riadok as u32)], w, h).unwrap();
        let (sy, suv) = (Subor::novy("y", &y), Subor::novy("uv", &uv));
        let b = citaj_snimku([(sy.fd(), 0, riadok as u32), (suv.fd(), 0, riadok as u32)], w, h).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.sytost, 28 + 32);
        assert!(a.y95 < 255, "riadky pod viditeľnou časťou (255) sa nečítajú: {a:?}");
        // buffer kratší ako rozmer → chyba (mapa za koncom súboru sa nečíta)
        let kratky = Subor::novy("kratky", &y[..riadok * 100]);
        assert!(citaj_snimku([(kratky.fd(), 0, 1280), (kratky.fd(), 0, 1280)], w, h).is_err());
    }

    /// H252: umelá snímka SD 720 × 576 so riadkom 736 (meson-vdec) – jas aj farba (NV12M dva buffre, NV12 jeden
    /// s posunom podľa `v4l2::rozlozenie_nv12`); okraj 720–735 je 255 a farba 0, nesmie sa čítať. Zlý riadok farby
    /// (šírka 720 namiesto 736 – chyba jednej roviny pred H252) dá inú vzorku.
    #[test]
    fn citanie_sd_720x576_s_riadkom_736() {
        let (w, h) = (720u32, 576u32);
        let r2 = sklenik_v4l2::rozlozenie_nv12(w, h, 2, [(458_752, 736), (229_376, 736)]).unwrap();
        let riadok = r2.riadok[0] as usize;
        assert_eq!((riadok, r2.riadok[1] as usize), (736, 736));
        let (mut y, mut uv) = snimka(w, h, riadok, |x, r| (16 + (x + r) % 200) as u8, 90, 170);
        for r in 0..h as usize {
            y[r * riadok + 720..(r + 1) * riadok].fill(255);
        }
        for r in 0..h as usize / 2 {
            uv[r * riadok + 720..(r + 1) * riadok].fill(0);
        }
        // presný obraz bez zarovnania (riadok = šírka) ako vzor
        let (y0, uv0) = snimka(w, h, 720, |x, r| (16 + (x + r) % 200) as u8, 90, 170);
        let (vy, vuv) = (Subor::novy("sd-y0", &y0), Subor::novy("sd-uv0", &uv0));
        let vzor = citaj_snimku([(vy.fd(), 0, 720), (vuv.fd(), 0, 720)], w, h).unwrap();
        let (sy, suv) = (Subor::novy("sd-y", &y), Subor::novy("sd-uv", &uv));
        let dva =
            citaj_snimku([(sy.fd(), 0, r2.riadok[0]), (suv.fd(), r2.posun_uv, r2.riadok[1])], w, h).unwrap();
        assert_eq!(dva, vzor);
        // jeden buffer: farba za jasom (posun 736 × 576), riadok farby 736
        let r1 = sklenik_v4l2::rozlozenie_nv12(w, h, 1, [(736 * 864, 736), (0, 0)]).unwrap();
        assert_eq!(r1.posun_uv as usize, y.len());
        let mut spolu = y.clone();
        spolu.extend_from_slice(&uv);
        let s = Subor::novy("sd-nv12", &spolu);
        let jeden =
            citaj_snimku([(s.fd(), 0, r1.riadok[0]), (s.fd(), r1.posun_uv, r1.riadok[1])], w, h).unwrap();
        assert_eq!(jeden, vzor);
        // farba čítaná so šírkou 720 (stará chyba jednej roviny) – okraj s farbou 0 sa dostane do vzorky
        let zle = citaj_snimku([(s.fd(), 0, 736), (s.fd(), r1.posun_uv, 720)], w, h).unwrap();
        assert_ne!(zle, vzor, "zlý riadok farby sa musí prejaviť");
    }

    #[test]
    fn cislo_volania_sync_dmabuf() {
        // _IOW('b', 0, struct dma_buf_sync { __u64 flags; }) = 0x40086200
        assert_eq!(DMA_BUF_IOCTL_SYNC, 0x4008_6200);
    }
}
