//! **H127 (A, 9. 12. 2026) – „sivý nádych“ na začiatku obrazu:** riadok denníka, ktorý pri ďalšej skúške povie, či
//! je sivý obraz už v snímkach dekodéra, alebo až za nimi (rovina nad videom, televízor).
//!
//! Postreh vlastníka (02 X96, test 8. 12.): film S3 po Stop a „Pokračovať od minúty“ má prvé ~2 s „sivý nádych“,
//! potom je obraz normálny (bod 13); IPTV ČT1 po prepnutí prvých 5–8 s „zosivený obraz“ (bod 22). Denník: brána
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
//! FILM_ZACIATOK_OBRAZU hlavna=<vypnuta|priehladna|pod_videom|ostava|-> roviny=<video:…/hlavna:…> farba=<z>/<p>/<m>/<obm|plny|?> vzorky=<ms>:<y5>/<y50>/<y95>/<s>[o],…
//! ```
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
    Some(Vzorka {
        y5: percentil(&hist, n, 5),
        y50: percentil(&hist, n, 50),
        y95: percentil(&hist, n, 95),
        sytost: (sucet / u64::from(fx * fy)).min(255) as u8,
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
        Some(format!(
            "FILM_ZACIATOK_OBRAZU hlavna={} roviny={} farba={} vzorky={}",
            self.hlavna,
            self.roviny,
            self.farba,
            vzorky.join(",")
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
        assert_eq!(v, Vzorka { y5: 128, y50: 128, y95: 128, sytost: 0 });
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
        let siva = Vzorka { y5: 120, y50: 128, y95: 136, sytost: 1 };
        let dobra = Vzorka { y5: 16, y50: 90, y95: 230, sytost: 22 };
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
             5000:16/90/230/22,8000:16/90/230/22,12000:16/90/230/22"
        );
        assert!(z.riadok().is_none() && !z.treba(t0 + Duration::from_secs(20)), "riadok len raz");
    }

    #[test]
    fn kratky_film_a_chyba_citania() {
        // stanica prepnutá po 1,2 s: riadok na konci s tým, čo je
        let mut z = ZaciatokObrazu::nove("2/2/2/?".into());
        assert!(z.riadok().is_none(), "bez vzoriek nič");
        let t0 = Instant::now();
        z.pridaj(t0, Ok(Vzorka { y5: 16, y50: 60, y95: 200, sytost: 9 }), false);
        z.pridaj(
            t0 + Duration::from_millis(510),
            Ok(Vzorka { y5: 17, y50: 61, y95: 201, sytost: 10 }),
            false,
        );
        assert_eq!(
            z.riadok().unwrap(),
            "FILM_ZACIATOK_OBRAZU hlavna=- roviny=- farba=2/2/2/? vzorky=0:16/60/200/9,510:17/61/201/10"
        );
        // chyba čítania: riadok hneď a ďalšie vzorky už nie
        let mut z = ZaciatokObrazu::nove("2/2/2/?".into());
        z.pridaj(t0, Err("Permission denied (os error 13)".into()), false);
        assert!(!z.treba(t0 + Duration::from_secs(1)));
        assert_eq!(
            z.riadok_hotovy().unwrap(),
            "FILM_ZACIATOK_OBRAZU hlavna=- roviny=- farba=2/2/2/? vzorky=0:chyba(Permission_denied_(os_error_13))"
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

    #[test]
    fn cislo_volania_sync_dmabuf() {
        // _IOW('b', 0, struct dma_buf_sync { __u64 flags; }) = 0x40086200
        assert_eq!(DMA_BUF_IOCTL_SYNC, 0x4008_6200);
    }
}
