//! Bežiaci zberač meraní a jeho okno (Windows): podľa čoho sa nájde a akým povelom rozumie. Čísla sú na jednom mieste
//! pre zberač (`sklenik/zberac/src/okno.rs`) aj pre program ORCHIDEA pre Windows (`aplikacia/zberac-okno`).

/// Trieda hlavného okna zberača (okno je, aj keď je skryté pri hodinách).
pub const TRIEDA: &str = "OrchideaZberacOkno";
/// Číslo tlačidla „Nainštalovať teraz“ v okne zberača (WM_COMMAND) – rozumie mu každý zberač od R272.
pub const TLACIDLO_NAINSTALOVAT: i32 = 103;
/// Správa s povelom z druhého programu (`WM_APP + 6`), WPARAM je [`POVEL_VERZIA`] a ďalšie. Starší zberač na ňu
/// odpovie nulou.
pub const SPRAVA_POVELU: u32 = 0x8006;
/// Koľkým povelom zberač rozumie (odpoveď [`POVELY`]).
pub const POVEL_VERZIA: usize = 0;
/// Ukončiť zberač – opýta sa sám, ako z ponuky ikony pri hodinách.
pub const POVEL_UKONCIT: usize = 1;
/// Ukončiť bez otázky: program zberač hneď spustí znova s iným priečinkom meraní.
pub const POVEL_UKONCIT_HNED: usize = 2;
/// Verzia povelov tohto zberača.
pub const POVELY: isize = 1;

#[cfg(windows)]
pub use windows::*;

#[cfg(windows)]
mod windows {
    use super::*;
    use std::ffi::c_void;
    use std::path::PathBuf;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowW(trieda: *const u16, nazov: *const u16) -> isize;
        fn PostMessageW(h: isize, m: u32, w: usize, l: isize) -> i32;
        fn SendMessageTimeoutW(
            h: isize,
            m: u32,
            w: usize,
            l: isize,
            priznaky: u32,
            ms: u32,
            vysledok: *mut usize,
        ) -> isize;
        fn GetWindowThreadProcessId(h: isize, proces: *mut u32) -> u32;
        fn AllowSetForegroundWindow(proces: u32) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(prava: u32, dedit: i32, id: u32) -> isize;
        fn CloseHandle(h: isize) -> i32;
        fn QueryFullProcessImageNameW(h: isize, priznaky: u32, meno: *mut u16, n: *mut u32) -> i32;
        fn WaitForSingleObject(h: isize, ms: u32) -> u32;
    }

    /// OPENFILENAMEW (dialóg „Uložiť ako“).
    #[repr(C)]
    struct OpenFileNameW {
        velkost: u32,
        vlastnik: isize,
        instancia: isize,
        filter: *const u16,
        vlastny_filter: *mut u16,
        max_vlastny: u32,
        index_filtra: u32,
        subor: *mut u16,
        max_subor: u32,
        nazov_suboru: *mut u16,
        max_nazov: u32,
        pociatocny: *const u16,
        nadpis: *const u16,
        priznaky: u32,
        posun_suboru: u16,
        posun_pripony: u16,
        pripona: *const u16,
        data: isize,
        hak: *const c_void,
        sablona: *const u16,
        rezerva_ptr: *mut c_void,
        rezerva: u32,
        priznaky_ex: u32,
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetSaveFileNameW(o: *mut OpenFileNameW) -> i32;
    }

    const WM_COMMAND: u32 = 0x111;
    const SMTO_ABORTIFHUNG: u32 = 0x2;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const SYNCHRONIZE: u32 = 0x10_0000;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Okno bežiaceho zberača.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct OknoZberaca(isize);

    impl OknoZberaca {
        /// Beží zberač? Okno má aj vtedy, keď je skrytý pri hodinách.
        pub fn najdi() -> Option<OknoZberaca> {
            let t = w(TRIEDA);
            // SAFETY: trieda je reťazec UTF-16 zakončený nulou, žije počas volania.
            let h = unsafe { FindWindowW(t.as_ptr(), std::ptr::null()) };
            (h != 0).then_some(OknoZberaca(h))
        }

        /// Ktorým povelom rozumie (0 = starší zberač alebo neodpovedá).
        pub fn povely(self) -> isize {
            let mut v = 0usize;
            // SAFETY: výsledok žije počas volania; zamrznuté okno odpoveď nezdrží dlhšie ako pol sekundy.
            let ok = unsafe {
                SendMessageTimeoutW(self.0, SPRAVA_POVELU, POVEL_VERZIA, 0, SMTO_ABORTIFHUNG, 500, &mut v)
            };
            if ok == 0 { 0 } else { v as isize }
        }

        /// Klik na „Nainštalovať teraz“: zberač sa vymení v najbližšej bezpečnej chvíli.
        pub fn nainstaluj(self) -> bool {
            // SAFETY: správa bez ukazovateľov.
            unsafe { PostMessageW(self.0, WM_COMMAND, TLACIDLO_NAINSTALOVAT as usize, 0) != 0 }
        }

        /// Povel zberaču (len keď [`OknoZberaca::povely`] nie je nula); nečaká na jeho vybavenie.
        pub fn povel(self, co: usize) -> bool {
            let mut proces = 0u32;
            // SAFETY: výstup žije počas volania; správa je bez ukazovateľov. Zberač smie dať svoju otázku dopredu.
            unsafe {
                GetWindowThreadProcessId(self.0, &mut proces);
                AllowSetForegroundWindow(proces);
                PostMessageW(self.0, SPRAVA_POVELU, co, 0) != 0
            }
        }

        fn proces(self, prava: u32) -> Option<isize> {
            let mut id = 0u32;
            // SAFETY: výstup žije počas volania; vrátený úchyt zavrie volajúci.
            let h = unsafe {
                GetWindowThreadProcessId(self.0, &mut id);
                OpenProcess(prava, 0, id)
            };
            (h != 0).then_some(h)
        }

        /// Cesta programu zberača.
        pub fn program(self) -> Option<PathBuf> {
            let h = self.proces(PROCESS_QUERY_LIMITED_INFORMATION)?;
            let mut buf = vec![0u16; 32_768];
            let mut n = buf.len() as u32;
            // SAFETY: vyrovnávacia pamäť má `n` znakov a žije počas volania; úchyt procesu sa tu aj zavrie.
            let ok = unsafe {
                let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
                CloseHandle(h);
                ok
            };
            (ok != 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])))
        }

        /// Ukončí zberač bez otázky a počká, kým naozaj skončí (najviac `ms`).
        pub fn ukonci_a_pockaj(self, ms: u32) -> bool {
            let Some(h) = self.proces(SYNCHRONIZE) else { return false };
            let poslane = self.povel(POVEL_UKONCIT_HNED);
            // SAFETY: platný úchyt procesu, zavrie sa hneď po čakaní; 0 = proces skončil.
            unsafe {
                let skoncil = poslane && WaitForSingleObject(h, ms) == 0;
                CloseHandle(h);
                skoncil
            }
        }
    }

    /// Dialóg „Uložiť ako“: `meno` je navrhnuté meno súboru, `druhy` dvojice (popis, prípona) – prvá je predvolená.
    /// Vráti cestu a poradie vybraného druhu, `None` pri zrušení. Volaj z vlákna, ktoré má okno `vlastnik`.
    pub fn uloz_ako(
        vlastnik: isize,
        nadpis: &str,
        meno: &str,
        druhy: &[(&str, &str)],
    ) -> Option<(PathBuf, usize)> {
        let mut filter: Vec<u16> = Vec::new();
        for (popis, pripona) in druhy {
            filter.extend(popis.encode_utf16().chain([0]));
            filter.extend(format!("*.{pripona}").encode_utf16().chain([0]));
        }
        filter.push(0);
        let mut buf = [0u16; 1024];
        for (b, z) in buf.iter_mut().take(1023).zip(meno.encode_utf16()) {
            *b = z;
        }
        let (nadpis, pripona) = (w(nadpis), w(druhy.first()?.1));
        let mut o = OpenFileNameW {
            velkost: std::mem::size_of::<OpenFileNameW>() as u32,
            vlastnik,
            instancia: 0,
            filter: filter.as_ptr(),
            vlastny_filter: std::ptr::null_mut(),
            max_vlastny: 0,
            index_filtra: 1,
            subor: buf.as_mut_ptr(),
            max_subor: buf.len() as u32,
            nazov_suboru: std::ptr::null_mut(),
            max_nazov: 0,
            pociatocny: std::ptr::null(),
            nadpis: nadpis.as_ptr(),
            // prepísať len so súhlasom, bez „len na čítanie“, nemeniť aktuálny priečinok, cesta musí byť, nový vzhľad
            priznaky: 0x2 | 0x4 | 0x8 | 0x800 | 0x8_0000,
            posun_suboru: 0,
            posun_pripony: 0,
            pripona: pripona.as_ptr(),
            data: 0,
            hak: std::ptr::null(),
            sablona: std::ptr::null(),
            rezerva_ptr: std::ptr::null_mut(),
            rezerva: 0,
            priznaky_ex: 0,
        };
        // SAFETY: štruktúra a vyrovnávacie pamäte žijú počas modálneho dialógu.
        if unsafe { GetSaveFileNameW(&mut o) } == 0 {
            return None;
        }
        let n = buf.iter().position(|&z| z == 0).unwrap_or(buf.len());
        let druh = (o.index_filtra.max(1) as usize - 1).min(druhy.len() - 1);
        Some((PathBuf::from(String::from_utf16_lossy(&buf[..n])), druh))
    }
}

#[cfg(all(test, windows))]
mod skusky {
    use super::*;
    use std::time::Duration;

    /// CI vo Windows (`zostavenie.yml`): vedľa skúšky beží skutočný zberač a tento povel ho ukončí.
    #[test]
    #[ignore = "potrebuje bežiaci zberač"]
    fn beziaci_zberac_pocuva_na_povely() {
        let okno = (0..120).find_map(|_| {
            std::thread::sleep(Duration::from_millis(250));
            OknoZberaca::najdi().filter(|o| o.povely() == POVELY)
        });
        let okno = okno.expect("bežiaci zberač, ktorý rozumie povelom");
        let program = okno.program().expect("cesta programu");
        assert!(program.ends_with("orchidea-zberac.exe"), "{program:?}");
        assert!(okno.ukonci_a_pockaj(15_000), "zberač sa neukončil");
        assert_eq!(OknoZberaca::najdi(), None);
    }
}
