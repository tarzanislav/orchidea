//! **H340 (vlákno A, 21. 12. 2026) – „Pripraviť obraz pre používateľa“** (vlastník: kľúč pre rodinu kamaráta – X96
//! Max Plus, štart z USB kľúča, bez techniky v domácnosti). Zapisovač z vybraného obrazu ORCHIDEA OS (`.img` alebo
//! ZIP) vyrobí **nový súbor** `…-pouzivatel.img` vedľa pôvodného ([`ciel_pre`]); pôvodný obraz sa nemení.
//!
//! Do 1. oddielu FAT32 **vnútri súboru** (začiatok oddielu z tabuľky MBR, zápis vlastným kódom KORENÍ
//! [`oddiel::zapis_do_korena`] – fatgen103, obe tabuľky FAT, FSInfo, kontrola čítaním):
//!
//! | súbor | obsah | kto ho použije |
//! |---|---|---|
//! | `SKLENIK.TXT` | riadok `rezim=pouzivatel` (bez `zberac=`) – [`sklenik_karta::REZIM_POUZIVATEL`] | KLÍČ: bez zberača, meraní, aktualizácií a S2, Hýfa len sleduje, predvolené časy šetriča |
//! | `API-TOKENY.TXT` | IPTV (Xtream Codes alebo M3U – hlavná záložka H370 = polia karty Setup H69/H79) a adresa servera S3, bez Wi-Fi a obce | KLÍČ pri štarte (ako zo Zapisovača H182) |
//! | [`SUBOR_DOMOVA`] | meno a ikona dlaždice S3 z `_domov\S3` (H165) – **len S3**, S2 nikdy | Zapisovač pri zápise obrazu (na 2. oddiel) – **H389:** má prednosť pred `_domov` priečinka meraní ([`domov_na_zapis`]) |
//! | **H384** `S3OZNAC.TXT`, `S3KRAJIN.TXT` | označenia S3 a krajiny pôvodu zo zberača tohto PC ([`crate::pribalenie`], pole „Pribaliť údaje z tohto PC“) | KLÍČ pri prvom štarte – prevezme a zmaže |
//!
//! **H384:** šetriče (výber pre krabičku z `_setrice`) idú na **2. oddiel obrazu** (`ORCHIDEA/PAMAT/SETRICE/`, zoznam
//! [`crate::obraz_s2::OBSAH`]) – Zapisovač ich pri zápise kľúča skopíruje na nový 2. oddiel ako súbory obrazu
//! „bez S2“. Obraz s týmito údajmi je súkromný (inventár knižnice) – nikdy do repozitára, CI ani verejného odkazu.
//!
//! - **Obec pre počasie:** `pocasie_obec=` karty Setup do obrazu nejde (**H370**, aby sa nepobili dve obce); obec
//!   z hlavnej záložky áno – `POLOHA.TXT` ([`Volby`], spolu s jazykom krabičky `jazyk=`). Bez obce sa krabička pri
//!   prvom štarte opýta. Zapisovač pri zápise takého obrazu `rezim=pouzivatel` prenesie (`vykonaj_s`) a
//!   API-TOKENY.TXT z obrazu doplní, nie prepíše ([`zluc_tokeny`]); pri výbere obrazu predvyplní okno z obrazu
//!   ([`nacitaj_z_obrazu`]) – zapíše sa len to, čo používateľ v okne zmenil.
//! - **H370:** IPTV (server alebo M3U, používateľ, heslo) je aj na hlavnej záložke „Zápis karty“ – to isté
//!   nastavenie ako na karte Setup; „Pre používateľa“ ho berie z hlavnej záložky.
//! - **Súkromie:** v obraze je heslo IPTV – je to **súkromný súbor** (okno to povie pred prípravou). Hodnoty nikdy
//!   do výstupu, denníka ani `Debug` – len mená sekcií.
//! - Výsledok sa píše najprv do `….img.cast` a až po kontrole sa premenuje; pri chybe ostane `.cast` (nič sa nemaže –
//!   priečinok meraní).

use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use sklenik_korene::{domov as kd, oddiel, poloha as kp};

use crate::nastavenie_krabicky::{self as nk, Hodnoty};

/// Balík `_domov` (len S3) v koreni 1. oddielu obrazu u používateľa (meno 8.3 – prečíta ho `sklenik_karta::citaj_subor`).
pub const SUBOR_DOMOVA: &str = "DOMOVS3.BAL";
/// Prípona nového obrazu.
pub const PRIPONA: &str = "-pouzivatel.img";

/// Výsledok prípravy (bez hodnôt): cesta nového obrazu a riadky do okna.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pripravene {
    pub obraz: PathBuf,
    pub riadky: Vec<String>,
}

/// `C:\…\ORCHIDEA 20-12.img` → `C:\…\ORCHIDEA 20-12-pouzivatel.img` (ZIP rovnako; vedľa pôvodného).
pub fn ciel_pre(zdroj: &Path) -> PathBuf {
    let meno = zdroj.file_stem().map_or_else(|| "orchidea".into(), |m| m.to_string_lossy().into_owned());
    let meno = meno.strip_suffix("-pouzivatel").unwrap_or(&meno).to_string();
    zdroj.with_file_name(format!("{meno}{PRIPONA}"))
}

/// **H370 – počiatočný priečinok výberu súboru** („Vybrať…“): priečinok práve vybraného obrazu (tam vzniká aj nový
/// `…-pouzivatel.img`, [`ciel_pre`]); `None` = bez obrazu alebo bez priečinka – Windows otvorí posledný použitý.
pub fn priecinok_vyberu(obraz: Option<&Path>) -> Option<PathBuf> {
    obraz.and_then(Path::parent).filter(|d| !d.as_os_str().is_empty()).map(Path::to_path_buf)
}

/// Balík len so S3 (S2 v obraze u používateľa nikdy).
pub fn len_s3(b: &kd::Balik) -> kd::Balik {
    kd::Balik { s2: kd::Polozka::default(), s3: b.s3.clone() }
}

/// **Voľby okna pre obraz u používateľa:** H357 otázka na hlásenia chýb; **H370** jazyk krabičky (kód `cs`, `sk`,
/// `en` z poľa Jazyk – `None` = ako v pôvodnom obraze) a obec pre počasie z hlavnej záložky (do obrazu ako
/// [`crate::kluc_pouzivatela::SUBOR_POLOHY`]), aby pri zápise kľúča netrebalo nič vypĺňať znova.
#[derive(Clone, Default, PartialEq)]
pub struct Volby {
    pub hlasenia_von: bool,
    pub jazyk: Option<String>,
    pub poloha: Option<kp::Poloha>,
    /// **H384:** pribaliť súkromné údaje z priečinka meraní (zoznamy, krajiny, šetriče – [`crate::pribalenie`]);
    /// `None` = nie (súbory z predošlej prípravy sa z 1. oddielu zmažú)
    pub pribalit: Option<PathBuf>,
    /// **H457 – „Bez IPTV“** (vlastník 25. 12.: obraz pre inú rodinu bez jeho účtu): do `API-TOKENY.TXT` nového
    /// obrazu nejde server, používateľ ani heslo IPTV – ani z tokenov okna, ani zo základného obrazu (obraz
    /// u používateľa ako základ – [`text_bez_iptv`]). S3 a ostatné polia ostanú.
    pub bez_iptv: bool,
}

impl std::fmt::Debug for Volby {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Volby(hlasenia_von {}, jazyk {:?}, obec {}, pribaliť {}, bez IPTV {})",
            self.hlasenia_von,
            self.jazyk,
            self.poloha.is_some(),
            self.pribalit.is_some(),
            self.bez_iptv
        )
    }
}

impl Volby {
    /// Len otázka na hlásenia chýb (jazyk a obec ako v pôvodnom obraze) – skúšky.
    #[cfg(test)]
    pub fn hlasenia(hlasenia_von: bool) -> Volby {
        Volby { hlasenia_von, ..Default::default() }
    }
}

/// **Text `SKLENIK.TXT` obrazu u používateľa:** pôvodný bez riadkov `zberac=`, `rezim=` a `hlasenia_von=` (a pri
/// zvolenom jazyku `jazyk=`), na konci poznámka, `rezim=pouzivatel`, **H357** `hlasenia_von=ano|nie` (pole okna „Pri
/// prvom štarte sa opýtať na hlásenia chýb“ – H364: `ano` len zapne otázku na krabičke, súhlas nedáva) a **H370**
/// `jazyk=`.
pub fn text_nastavenia(povodny: &str, volby: &Volby) -> String {
    let mut t: String = povodny
        .lines()
        .filter(|r| {
            let k = r.trim().split('=').next().unwrap_or("").trim();
            k != "zberac" && k != "rezim" && k != "hlasenia_von" && (volby.jazyk.is_none() || k != "jazyk")
        })
        .map(|r| format!("{r}\n"))
        .collect();
    t += &format!(
        "# obraz u používateľa (H340)\nrezim={}\nhlasenia_von={}\n",
        sklenik_karta::REZIM_POUZIVATEL,
        if volby.hlasenia_von { "ano" } else { "nie" }
    );
    if let Some(j) = &volby.jazyk {
        t += &format!("jazyk={j}\n");
    }
    t
}

/// **H370 – nastavenia obrazu u používateľa na predvyplnenie okna** pri výbere `…-pouzivatel.img`: jazyk krabičky,
/// otázka na hlásenia chýb, obec ([`crate::kluc_pouzivatela::SUBOR_POLOHY`] v obraze), adresa servera S3 a či je
/// zadané IPTV. **H377:** aj adresa servera IPTV a používateľ (okno ich ukáže ako S3 – vlastník 23. 12.: „vyplnilo
/// iba server S3, IPTV prázdne“); heslo IPTV nikdy – len či je v obraze. `Debug` obsah skryje.
#[derive(Clone, PartialEq)]
pub struct ZObrazu {
    pub jazyk: String,
    pub hlasenia_von: bool,
    pub poloha: Option<kp::Poloha>,
    pub s3_adresa: Option<String>,
    pub iptv: bool,
    /// **H377:** adresa servera Xtream alebo zoznamu M3U v obraze (len do poľa okna, nikdy do denníka ani hlášok)
    pub iptv_adresa: Option<String>,
    /// **H377:** používateľ Xtream v obraze (len do poľa okna)
    pub iptv_meno: Option<String>,
    /// **H377:** je v obraze heslo IPTV (hodnota sa nečíta do okna nikdy)
    pub iptv_heslo: bool,
    /// **H372:** polia `API-TOKENY.TXT` s hodnotou v obraze (len mená) – pri zápise kľúča ich hodnota z okna prepíše,
    /// len keď ich používateľ v okne zmenil ([`crate::kluc_pouzivatela::ponechaj_z_obrazu`])
    pub polia: Vec<&'static str>,
}

impl std::fmt::Debug for ZObrazu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ZObrazu(jazyk {}, hlasenia_von {}, obec {}, S3 {}, IPTV {}, polia {:?})",
            self.jazyk,
            self.hlasenia_von,
            self.poloha.is_some(),
            self.s3_adresa.is_some(),
            self.iptv,
            self.polia
        )
    }
}

/// **H370:** nastavenia obrazu u používateľa (`rezim=pouzivatel`) z 1. oddielu obrazu `f`; iný obraz → `None`. Bez
/// riadka `jazyk=` platí predvolený jazyk obrazu u používateľa ([`sklenik_karta::POUZIVATEL_JAZYK`]).
pub fn nacitaj_z_obrazu<R: Read + Seek>(f: &mut R) -> Option<ZObrazu> {
    let t = sklenik_karta::citaj_nastavenie(f).ok()?;
    if !sklenik_karta::rezim_pouzivatela_v_texte(&t) {
        return None;
    }
    let z = sklenik_karta::NastavenieZariadenia::z_textu(&t).0;
    let tokeny = tokeny_z_obrazu(f);
    let poloha = sklenik_karta::citaj_subor(f, crate::kluc_pouzivatela::SUBOR_POLOHY)
        .ok()
        .and_then(|b| kp::z_textu(&String::from_utf8_lossy(&b)));
    Some(ZObrazu {
        jazyk: z.jazyk.unwrap_or_else(|| sklenik_karta::POUZIVATEL_JAZYK.to_string()),
        hlasenia_von: z.hlasenia_von.unwrap_or(false),
        poloha,
        s3_adresa: tokeny.hodnota("s3_adresa").map(str::to_string),
        iptv: crate::kluc_pouzivatela::POLIA_IPTV.iter().any(|id| tokeny.hodnota(id).is_some()),
        iptv_adresa: tokeny.hodnota("iptv_adresa").map(str::to_string),
        iptv_meno: tokeny.hodnota("iptv_meno").map(str::to_string),
        iptv_heslo: tokeny.hodnota("iptv_heslo").is_some(),
        polia: tokeny.vyplnene(),
    })
}

/// **H447:** hodnoty `API-TOKENY.TXT` z 1. oddielu obrazu (len známe polia karty Setup, [`zluc_tokeny`]); bez súboru
/// prázdne. Obsahuje aj heslo IPTV – len na zápis do nového obrazu ([`crate::predosly_obraz`]), nikdy do okna ani denníka.
pub fn tokeny_z_obrazu<R: Read + Seek>(f: &mut R) -> Hodnoty {
    sklenik_karta::citaj_subor(f, SUBOR_TOKENOV_83)
        .map(|b| zluc_tokeny(&String::from_utf8_lossy(&b), &Hodnoty::default()))
        .unwrap_or_default()
}

/// **H377 – IPTV z obrazu viditeľne v okne:** text polí „IPTV – server“ a „používateľ“ hlavnej záložky pri obraze
/// u používateľa s IPTV (prázdny reťazec = hodnota v obraze nie je, napr. zoznam M3U bez používateľa); heslo do poľa
/// nikdy (pole ostane prázdne s nápovedou [`napovedy_iptv`]). Obraz bez IPTV → `None` (polia sa nemenia). Zásada
/// ostáva: pole, ktoré používateľ nezmenil, sa pri zápise neberie z okna, ale z obrazu (`iptv_ostava_z_obrazu`
/// v okne); prázdne pole nič neprepíše.
pub fn iptv_do_okna(z: &ZObrazu) -> Option<[String; 2]> {
    z.iptv.then(|| [z.iptv_adresa.clone().unwrap_or_default(), z.iptv_meno.clone().unwrap_or_default()])
}

/// **H377:** kľúče textov nápovedy (sivý text v prázdnom poli) pre polia IPTV hlavnej záložky v poradí
/// [`crate::kluc_pouzivatela::POLIA_IPTV`]: bez obrazu u používateľa s IPTV bežné; s ním „zadané v obraze“ a pri
/// hesle „●●●●●● (v obraze)“ – len ak tú hodnotu obraz naozaj má.
pub fn napovedy_iptv(z: Option<&ZObrazu>) -> [&'static str; 3] {
    let bezne = ["okno.napoveda.iptv_adresa", "okno.napoveda.iptv_meno", "okno.napoveda.iptv_heslo"];
    let Some(z) = z.filter(|z| z.iptv) else { return bezne };
    [
        if z.iptv_adresa.is_some() { "okno.napoveda.iptv_v_obraze" } else { bezne[0] },
        if z.iptv_meno.is_some() { "okno.napoveda.iptv_v_obraze" } else { bezne[1] },
        if z.iptv_heslo { "okno.napoveda.iptv_heslo_v_obraze" } else { bezne[2] },
    ]
}

/// **H370:** [`nacitaj_z_obrazu`] zo súboru – len `.img` (ZIP by sa musel celý rozbaliť; obraz u používateľa je vždy
/// `.img`, [`PRIPONA`]).
pub fn nacitaj_zo_suboru(p: &Path) -> Option<ZObrazu> {
    if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("img")) {
        return None;
    }
    nacitaj_z_obrazu(&mut std::fs::File::open(p).ok()?)
}

/// `API-TOKENY.TXT` v koreni 1. oddielu menom 8.3 (dlhé meno zapíše [`oddiel::zapis_do_korena`] s krátkym `API-TO~1.TXT`).
const SUBOR_TOKENOV_83: &str = "API-TO~1.TXT";

/// **H370 – jazyk na zápis:** kým používateľ pole Jazyk v okne nezmenil, ostáva jazyk z obrazu u používateľa
/// (`z_obrazu`); inak (alebo bez obrazu u používateľa) to, čo je v okne. Zásada: zapísať len to, čo sa v okne zmenilo.
pub fn jazyk_zapisu<'a>(okno: &'a str, zmeneny_v_okne: bool, z_obrazu: Option<&'a ZObrazu>) -> &'a str {
    match z_obrazu {
        Some(z) if !zmeneny_v_okne => &z.jazyk,
        _ => okno,
    }
}

/// **H357:** háčik zavádzača pre aktualizácie jadra po sieti (H262) – na 1. oddiele obrazu musí byť.
pub const HACIK_JADRA: &str = "amlogic/jadro.scr";
/// **H357:** na 2. oddiele kľúča musí byť voľných aspoň toľko bajtov: dve sady jadra A/B (2 × 37 MiB, H262) a rezerva
/// 64 MiB (`jadro_amlogic::REZERVA`).
pub const MIESTO_DRUHEHO_B: u64 = 2 * (37 << 20) + (64 << 20);

/// Čo sa dá o 2. oddiele obrazu zistiť: voľné bajty, ak obraz 2. oddiel FAT32 už má (inak ho vytvorí Zapisovač
/// alebo KLÍČ cez celý kľúč – miesto sa overí pri zápise, [`over_miesto_kluca`]).
pub fn volne_na_druhom<R: Read + Seek>(f: &mut R) -> Result<Option<u64>, String> {
    let mbr = oddiel::citaj_sektor(f, 0).map_err(|e| format!("obraz sa nedá prečítať ({:?})", e.kind()))?;
    let z = oddiel::zaznamy(&mbr).ok_or("obraz nemá tabuľku oddielov (MBR)")?;
    let d = z[1];
    if d.zaciatok == 0 || d.dlzka == 0 || !matches!(d.typ, 0x0B | 0x0C) {
        return Ok(None);
    }
    let zaklad = u64::from(d.zaciatok) * oddiel::SEKTOR;
    let bpb = oddiel::citaj_sektor(f, u64::from(d.zaciatok))
        .map_err(|e| format!("2. oddiel obrazu sa nedá prečítať ({:?})", e.kind()))?;
    let u16_ = |i: usize| u64::from(u16::from_le_bytes([bpb[i], bpb[i + 1]]));
    let u32_ = |i: usize| u64::from(u32::from_le_bytes([bpb[i], bpb[i + 1], bpb[i + 2], bpb[i + 3]]));
    let (bps, spc, rez, fatov, sektorov, fat_s) =
        (u16_(11), u64::from(bpb[13]), u16_(14), u64::from(bpb[16]), u32_(32), u32_(36));
    if bps != oddiel::SEKTOR || spc == 0 || fatov == 0 || fat_s == 0 || sektorov <= rez + fatov * fat_s {
        return Err("2. oddiel obrazu nie je platný FAT32".into());
    }
    let klastrov = (sektorov - rez - fatov * fat_s) / spc;
    // tabuľka FAT po kusoch – voľný klaster má záznam 0 (dolných 28 bitov)
    let mut volnych = 0u64;
    let mut kus = vec![0u8; 1 << 20];
    let mut cislo = 0u64;
    let koniec = klastrov + 2;
    let mut posun = zaklad + rez * bps;
    while cislo < koniec {
        let n = ((koniec - cislo) * 4).min(kus.len() as u64) as usize;
        f.seek(SeekFrom::Start(posun))
            .and_then(|_| f.read_exact(&mut kus[..n]))
            .map_err(|e| format!("FAT 2. oddielu obrazu ({:?})", e.kind()))?;
        for (i, z) in kus[..n].chunks_exact(4).enumerate() {
            let c = cislo + i as u64;
            if c >= 2 && u32::from_le_bytes([z[0], z[1], z[2], z[3]]) & 0x0FFF_FFFF == 0 {
                volnych += 1;
            }
        }
        cislo += n as u64 / 4;
        posun += n as u64;
    }
    Ok(Some(volnych * spc * bps))
}

/// **H357 – kontroly obrazu pre používateľa** (pred prípravou aj pred zápisom kľúča): na 1. oddiele je háčik
/// [`HACIK_JADRA`] (bez neho kľúč u kamaráta nikdy nedostane nové jadro – H262) a 2. oddiel, ak ho obraz už má, má
/// voľných aspoň [`MIESTO_DRUHEHO_B`]. Chyba = text pre okno; nič sa nezačne.
pub fn over_obraz<R: Read + Seek>(f: &mut R) -> Result<Vec<String>, String> {
    let mut riadky = Vec::new();
    if sklenik_karta::citaj_subor(f, HACIK_JADRA).is_err() {
        return Err(format!(
            "obraz nemá na 1. oddiele {HACIK_JADRA} (háčik zavádzača H262) – kľúč by u používateľa nedostal nové \
             jadro; použite novší obraz ORCHIDEA OS (nič sa nepripravilo)"
        ));
    }
    riadky.push(format!("{HACIK_JADRA}: je (aktualizácie jadra po sieti H262)"));
    match volne_na_druhom(f)? {
        Some(v) if v < MIESTO_DRUHEHO_B => {
            return Err(format!(
                "na 2. oddiele obrazu je voľných len {} MB, treba aspoň {} MB (2 sady jadra a rezerva) – nič sa \
                 nepripravilo",
                v / 1_000_000,
                MIESTO_DRUHEHO_B.div_ceil(1_000_000)
            ));
        }
        Some(v) => riadky.push(format!(
            "2. oddiel: voľných {} MB (treba {} MB)",
            v / 1_000_000,
            MIESTO_DRUHEHO_B.div_ceil(1_000_000)
        )),
        None => riadky.push("2. oddiel vznikne pri zápise kľúča – miesto overí Zapisovač pri zápise".into()),
    }
    Ok(riadky)
}

/// **H357:** pri zápise obrazu u používateľa – 2. oddiel (od konca 1. oddielu, zarovnaný na 4 MiB, po koniec kľúča)
/// musí po súboroch zdroja (`obsah_druheho_b`) mať voľných aspoň [`MIESTO_DRUHEHO_B`].
pub fn over_miesto_kluca(koniec_prveho: u64, velkost_kluca: u64, obsah_druheho_b: u64) -> Result<(), String> {
    let zarovnanie = 4u64 << 20;
    let zaciatok = koniec_prveho.div_ceil(zarovnanie) * zarovnanie;
    let volne = velkost_kluca.saturating_sub(zaciatok).saturating_sub(obsah_druheho_b);
    if volne < MIESTO_DRUHEHO_B {
        return Err(format!(
            "na 2. oddiele kľúča by ostalo voľných len {} MB, obraz u používateľa potrebuje aspoň {} MB (2 sady jadra \
             pre aktualizácie a rezerva) – použite väčší kľúč (nič sa nezapísalo)",
            volne / 1_000_000,
            MIESTO_DRUHEHO_B.div_ceil(1_000_000)
        ));
    }
    Ok(())
}

/// **H457:** je kľúč riadku `API-TOKENY.TXT` nastavenie IPTV (`iptv_adresa`, `iptv_meno`, `iptv_heslo`, aj starší
/// `iptv_server` a pod. – všetko s predponou `iptv`)?
pub fn je_kluc_iptv(k: &str) -> bool {
    k.trim().trim_start_matches('\u{feff}').to_ascii_lowercase().starts_with("iptv")
}

/// **H457 – text `API-TOKENY.TXT` bez IPTV:** riadky `iptv…=` preč, ostatné (poznámky, S3, tokeny) bez zmeny.
pub fn text_bez_iptv(t: &str) -> String {
    t.lines()
        .filter(|r| {
            let r = r.trim();
            r.starts_with('#') || !r.split_once('=').is_some_and(|(k, _)| je_kluc_iptv(k))
        })
        .map(|r| format!("{r}\n"))
        .collect()
}

/// **API-TOKENY.TXT z obrazu + nové hodnoty z okna:** riadky `id=hodnota` z obrazu (len známe polia karty Setup),
/// nad nimi vyplnené hodnoty `h`. Kamarát pri zápise kľúča zadá napr. len adresu S3 – IPTV z obrazu ostane.
pub fn zluc_tokeny(z_obrazu: &str, h: &Hodnoty) -> Hodnoty {
    let mut v = Hodnoty::default();
    for r in z_obrazu.lines() {
        let r = r.trim().trim_start_matches('\u{feff}');
        if r.starts_with('#') {
            continue;
        }
        let Some((k, hod)) = r.split_once('=') else { continue };
        if let Some(p) = nk::POLIA.iter().find(|p| p.id == k.trim())
            && !hod.trim().is_empty()
        {
            v.nastav(p.id, hod.trim());
        }
    }
    for p in &nk::POLIA {
        if let Some(x) = h.hodnota(p.id) {
            v.nastav(p.id, x);
        }
    }
    v
}

/// **H372:** meno predvolenej dlaždice S3 obrazu u používateľa (server S3 domácnosti – Kinovna).
pub const MENO_S3_PREDVOLENE: &str = "Kinovna";
/// **H372:** ikona Kinovna (`cudzie/kinovna/icon-256.png`, MIT – `cudzie/kinovna/ZDROJE.txt`), bajt po bajte.
const IKONA_S3_PREDVOLENA: &[u8] = include_bytes!("../../../cudzie/kinovna/icon-256.png");
/// **H372:** text licencie ikony (MIT vyžaduje priložiť upozornenie a text licencie).
const LICENCIA_IKONY: &str = include_str!("../../../cudzie/kinovna/LICENSE");
/// **H372:** súbor zdrojov v koreni 1. oddielu karty (`ZDROJE.txt` z CI – meno 8.3, veľkosť písmen na FAT nehrá
/// rolu; na obrazovke sa nezobrazuje).
pub const SUBOR_ZDROJOV: &str = "ZDROJE.TXT";
/// **H372:** prvý riadok záznamu o ikone v [`SUBOR_ZDROJOV`] (podľa neho sa záznam nezdvojí).
const ZAZNAM_IKONY: &str = "Ikona dlaždice S3 obrazu u používateľa: Kinovna";

/// **H372 – predvolená dlaždica S3** obrazu u používateľa (bez `_domov` vedľa Zapisovača): meno
/// [`MENO_S3_PREDVOLENE`] a ikona Kinovna (PNG 256 × 256, bez úprav – logo sa nedeformuje ani neprefarbuje). Len S3.
pub fn predvoleny_balik_s3() -> kd::Balik {
    kd::Balik {
        s2: kd::Polozka::default(),
        s3: kd::Polozka {
            text: Some(format!("meno={MENO_S3_PREDVOLENE}\n")),
            ikona: Some((kd::DruhIkony::Png, IKONA_S3_PREDVOLENA.to_vec())),
        },
    }
}

/// **H372:** text záznamu o ikone do [`SUBOR_ZDROJOV`] – zdroj, licencia a jej text (len na karte, nie na obrazovke).
pub fn zaznam_zdroja_ikony() -> String {
    format!(
        "\n{ZAZNAM_IKONY} – https://github.com/Kinovna/kinovna-sdk (brand/png/icon-256.png, commit \
         9b3d0de184e941d1230fbab7af2380781ab74108), licencia MIT; ORCHIDEA nie je oficiálnou súčasťou Kinovny.\n\
         Text licencie ikony:\n{LICENCIA_IKONY}"
    )
}

/// **H372:** doplní [`zaznam_zdroja_ikony`] do [`SUBOR_ZDROJOV`] na 1. oddiele (súbor z CI ostane, záznam raz).
fn zapis_zdroj_ikony<F: Read + Write + Seek>(f: &mut F, zaklad: u64, unix_s: i64) -> Result<(), String> {
    let mut t = sklenik_karta::citaj_subor(f, SUBOR_ZDROJOV)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    if t.contains(ZAZNAM_IKONY) {
        return Ok(());
    }
    t += &zaznam_zdroja_ikony();
    oddiel::zapis_do_korena(f, zaklad, SUBOR_ZDROJOV, Some(t.as_bytes()), unix_s).map(|_| ())
}

/// **Balík `_domov` z obrazu u používateľa** ([`SUBOR_DOMOVA`], len S3) – **H389:** pri zápise obrazu u používateľa má
/// prednosť pred `_domov` priečinka meraní ([`domov_na_zapis`]). Bez súboru alebo neplatný → `None`.
pub fn domov_z_obrazu<R: Read + Seek>(f: &mut R) -> Option<crate::domov_karta::DomovZPc> {
    let d = sklenik_karta::citaj_subor(f, SUBOR_DOMOVA).ok()?;
    let b = len_s3(&kd::Balik::z_bajtov(&d).ok()?);
    Some(crate::domov_karta::DomovZPc {
        odtlacok: b.odtlacok(),
        popis_balika: format!("{} (z obrazu u používateľa)", b.popis()),
        balik: b,
    })
}

/// **H389 – balík `_domov` na zápis obrazu** (`vykonaj_s`, „Zapísať“):
/// - **obraz u používateľa** (`pouzivatel`): balík z obrazu ([`domov_z_obrazu`] – len S3) **má prednosť** pred
///   `_domov` priečinka meraní; bez neho (obraz pred H372) z priečinka meraní len S3 (prázdne → nič). S2 z priečinka
///   meraní sa tak na kľúč pre používateľa nikdy nezapíše;
/// - **bežný obraz** (krabičky vlastníka): `_domov` z priečinka meraní ako doteraz (H165), bez neho balík z obrazu.
pub fn domov_na_zapis(
    pouzivatel: bool,
    z_obrazu: impl FnOnce() -> Option<crate::domov_karta::DomovZPc>,
    z_pc: impl FnOnce() -> Option<crate::domov_karta::DomovZPc>,
) -> Option<crate::domov_karta::DomovZPc> {
    if !pouzivatel {
        return z_pc().or_else(z_obrazu);
    }
    z_obrazu().or_else(|| {
        let b = len_s3(&z_pc()?.balik);
        (!b.prazdny()).then(|| crate::domov_karta::DomovZPc {
            odtlacok: b.odtlacok(),
            popis_balika: format!("{} (z priečinka meraní, len S3)", b.popis()),
            balik: b,
        })
    })
}

/// **Zápis obrazu (`vykonaj_s`):** obraz u používateľa (`rezim=pouzivatel` v jeho SKLENIK.TXT) ostane obrazom
/// u používateľa aj po prepísaní SKLENIK.TXT z okna – a bez kľúča domácnosti pre zberač ([`sklenik_karta::Nastavenie::text`]).
pub fn prenes_rezim(n: &mut sklenik_karta::Nastavenie, text_obrazu: Option<&str>) {
    let Some(z) = text_obrazu.map(|t| sklenik_karta::NastavenieZariadenia::z_textu(t).0) else { return };
    if z.pouzivatel {
        n.pouzivatel = true;
        // H357: súhlas s hláseniami chýb z obrazu (okno ho pri zápise nemení)
        n.hlasenia_von = n.hlasenia_von.or(z.hlasenia_von);
    }
}

/// Začiatok 1. oddielu (bajty) podľa tabuľky MBR.
fn zaciatok_prveho<R: Read + Seek>(f: &mut R) -> Result<u64, String> {
    let mbr = oddiel::citaj_sektor(f, 0).map_err(|e| format!("obraz sa nedá prečítať ({:?})", e.kind()))?;
    let z = oddiel::zaznamy(&mbr).ok_or("obraz nemá tabuľku oddielov (MBR)")?;
    if !matches!(z[0].typ, 0x0B | 0x0C) || z[0].zaciatok == 0 {
        return Err("1. oddiel obrazu nie je FAT32".into());
    }
    Ok(u64::from(z[0].zaciatok) * oddiel::SEKTOR)
}

/// **Pripraví obraz u používateľa** `ciel` zo `zdroj` (`.img` alebo ZIP): `setup` = hodnoty karty Setup (IPTV …),
/// `adresa_s3` = pole okna (prázdne = z karty Setup alebo nič), `domov` = balík `_domov` priečinka meraní (H389: nájde
/// sa sám – [`crate::pribalenie::najdi_priecinok_merani`]; do obrazu len S3). Chyba je text bez hodnôt.
pub fn priprav(
    zdroj: &Path,
    ciel: &Path,
    setup: &Hodnoty,
    adresa_s3: &str,
    domov: Option<&crate::domov_karta::DomovZPc>,
    volby: &Volby,
    unix_s: i64,
) -> Result<Pripravene, String> {
    // 1. hodnoty – tvar sa overí skôr, než sa čokoľvek kopíruje
    // H370: bez Wi-Fi a bez obce karty Setup – obec platí len z hlavnej záložky (POLOHA.TXT pri zápise kľúča)
    let h = crate::kluc_pouzivatela::hodnoty_obrazu_pouzivatela(setup, adresa_s3)?;
    let tokeny = nk::text_tokenov(&h)?;
    if ciel == zdroj {
        return Err("nový obraz musí mať iné meno ako pôvodný".into());
    }
    // H357: háčik jadra H262 a miesto na 2. oddiele – skôr, než sa čokoľvek kopíruje
    let mut kontroly = {
        let (cesta, docasny) = crate::zip::priprav_obraz(zdroj)
            .map_err(|e| format!("obraz sa nedá otvoriť ({:?})", e.kind()))?;
        let r = std::fs::File::open(&cesta)
            .map_err(|e| format!("obraz sa nedá otvoriť ({:?})", e.kind()))
            .and_then(|mut f| over_obraz(&mut f));
        if docasny {
            let _ = std::fs::remove_file(&cesta);
        }
        r?
    };
    // 2. kópia (ZIP sa rozbalí do dočasného súboru)
    let (cesta, docasny) =
        crate::zip::priprav_obraz(zdroj).map_err(|e| format!("obraz sa nedá otvoriť ({:?})", e.kind()))?;
    let cast = PathBuf::from(format!("{}.cast", ciel.display()));
    let kopia = std::fs::copy(&cesta, &cast);
    if docasny {
        let _ = std::fs::remove_file(&cesta);
    }
    kopia.map_err(|e| format!("kópia obrazu zlyhala ({:?})", e.kind()))?;
    let mut f = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&cast)
        .map_err(|e| format!("nový obraz sa nedá otvoriť ({:?})", e.kind()))?;
    let mut riadky = uprav(&mut f, tokeny.as_deref(), domov, volby, unix_s)?;
    // H384: súkromné údaje z priečinka meraní (len čítanie) – zoznamy a krajiny na 1. oddiel, šetriče na 2. oddiel
    let p = match &volby.pribalit {
        Some(m) => crate::pribalenie::zber(
            m,
            sklenik_korene::zber::nacitaj_kluc().as_ref(),
            h.hodnota("s3_adresa"),
            unix_s,
        ),
        None => crate::pribalenie::Pribalenie::default(),
    };
    let zaklad = zaciatok_prveho(&mut f)?;
    riadky.extend(crate::pribalenie::zapis(&mut f, zaklad, p, unix_s)?);
    if volby.pribalit.is_some() {
        // kontrola: dĺžka skráteného obrazu (A19 – nový klaster môže byť za koncom súboru)
        dopln_po_koniec(&mut f)?;
    }
    riadky.append(&mut kontroly);
    f.sync_all().map_err(|e| format!("zápis obrazu ({:?})", e.kind()))?;
    drop(f);
    std::fs::rename(&cast, ciel).map_err(|e| format!("premenovanie obrazu ({:?})", e.kind()))?;
    Ok(Pripravene { obraz: ciel.to_path_buf(), riadky })
}

/// Úprava otvoreného obrazu (súbor alebo pamäť v skúškach): SKLENIK.TXT, API-TOKENY.TXT, balík `_domov`; potom
/// kontrola čítaním. Vráti riadky bez hodnôt.
pub fn uprav<F: Read + Write + Seek>(
    f: &mut F,
    tokeny: Option<&str>,
    domov: Option<&crate::domov_karta::DomovZPc>,
    volby: &Volby,
    unix_s: i64,
) -> Result<Vec<String>, String> {
    let hlasenia_von = volby.hlasenia_von;
    let mut riadky = Vec::new();
    let povodny =
        sklenik_karta::citaj_nastavenie(f).map_err(|e| format!("nie je to obraz ORCHIDEA OS: {e}"))?;
    // SKLENIK.TXT má v obraze pevnú veľkosť (4 KB) – keď sa doň pôvodný text s riadkom nezmestí, šablóna Zapisovača
    let mut zaplaty = sklenik_karta::zaplaty_nastavenia(f, &text_nastavenia(&povodny, volby));
    if zaplaty.is_err() {
        let n = sklenik_karta::Nastavenie {
            pouzivatel: true,
            hlasenia_von: Some(hlasenia_von),
            jazyk: volby.jazyk.clone(),
            ..Default::default()
        };
        zaplaty = sklenik_karta::zaplaty_nastavenia(f, &n.text());
    }
    for z in zaplaty? {
        f.seek(SeekFrom::Start(z.posun)).and_then(|_| f.write_all(&z.data)).map_err(|e| e.to_string())?;
    }
    riadky.push("SKLENIK.TXT: rezim=pouzivatel (bez zberača a meraní, aktualizácie z podpísaného kanála H350, bez S2)".into());
    riadky.push(format!(
        "SKLENIK.TXT: hlasenia_von={} (pri prvom štarte sa opýtať na hlásenia chýb – súhlas len na krabičke, H364)",
        if hlasenia_von { "ano" } else { "nie" }
    ));
    let zaklad = zaciatok_prveho(f)?;
    // H457: „Bez IPTV“ – riadky IPTV preč z nových tokenov; bez nových tokenov aj zo súboru základného obrazu
    let bez_iptv_tokeny = tokeny.filter(|_| volby.bez_iptv).map(text_bez_iptv);
    let tokeny = bez_iptv_tokeny.as_deref().or(tokeny).filter(|t| !t.trim().is_empty());
    if let Some(t) = tokeny {
        oddiel::zapis_do_korena(f, zaklad, nk::SUBOR_TOKENOV, Some(t.as_bytes()), unix_s)?;
        riadky.push(format!("{}: zapísané, skontrolované čítaním", nk::SUBOR_TOKENOV));
    } else if volby.bez_iptv
        && let Ok(b) = sklenik_karta::citaj_subor(f, SUBOR_TOKENOV_83)
    {
        let povodny = String::from_utf8_lossy(&b).into_owned();
        let bez = text_bez_iptv(&povodny);
        if bez != povodny {
            let obsah = (!bez.trim().is_empty()).then_some(bez.as_bytes());
            oddiel::zapis_do_korena(f, zaklad, nk::SUBOR_TOKENOV, obsah, unix_s)?;
            riadky.push(format!("{}: IPTV zo základného obrazu odstránené (Bez IPTV)", nk::SUBOR_TOKENOV));
        } else {
            riadky.push(format!("{}: nič vyplnené – nezapísané", nk::SUBOR_TOKENOV));
        }
    } else {
        riadky.push(format!("{}: nič vyplnené – nezapísané", nk::SUBOR_TOKENOV));
    }
    if volby.bez_iptv {
        // kontrola čítaním: v API-TOKENY.TXT nového obrazu nesmie ostať IPTV
        let ostalo = sklenik_karta::citaj_subor(f, SUBOR_TOKENOV_83).is_ok_and(|b| {
            let t = String::from_utf8_lossy(&b);
            text_bez_iptv(&t).lines().count() != t.lines().count()
        });
        if ostalo {
            return Err("kontrola: v API-TOKENY.TXT ostalo IPTV (Bez IPTV)".into());
        }
        riadky.push(format!(
            "{}: bez IPTV (server, používateľ, heslo) – skontrolované čítaním",
            nk::SUBOR_TOKENOV
        ));
    }
    match domov.map(|d| len_s3(&d.balik)).filter(|b| !b.prazdny()) {
        Some(b) => {
            oddiel::zapis_do_korena(f, zaklad, SUBOR_DOMOVA, Some(&b.do_bajtov()), unix_s)?;
            riadky.push(format!("meno a ikona S3: {} · odtlačok {}", b.popis(), kd::kratky(&b.odtlacok())));
        }
        // H372: bez `_domov` predvolená dlaždica S3 (Kinovna) – kamarát má vždy meno a ikonu S3
        None => {
            let b = predvoleny_balik_s3();
            oddiel::zapis_do_korena(f, zaklad, SUBOR_DOMOVA, Some(&b.do_bajtov()), unix_s)?;
            zapis_zdroj_ikony(f, zaklad, unix_s)?;
            riadky.push(format!(
                "meno a ikona S3: predvolené ({MENO_S3_PREDVOLENE}) – vedľa Zapisovača nie je priečinok {} · odtlačok {}",
                kd::PRIECINOK,
                kd::kratky(&b.odtlacok())
            ));
        }
    }
    // H370: jazyk a obec pre počasie z okna (pri zápise kľúča ostanú, kým ich používateľ v okne nezmení)
    if let Some(j) = &volby.jazyk {
        riadky.push(format!("SKLENIK.TXT: jazyk={j}"));
    }
    if let Some(p) = &volby.poloha {
        let t = crate::kluc_pouzivatela::text_polohy(p);
        oddiel::zapis_do_korena(
            f,
            zaklad,
            crate::kluc_pouzivatela::SUBOR_POLOHY,
            Some(t.as_bytes()),
            unix_s,
        )?;
        riadky.push(format!(
            "{}: obec pre počasie zapísaná, skontrolovaná čítaním",
            crate::kluc_pouzivatela::SUBOR_POLOHY
        ));
    }
    // kontrola: režim, balík a dĺžka skráteného obrazu (A19 – nový klaster môže byť za koncom súboru)
    let t = sklenik_karta::citaj_nastavenie(f).map_err(|e| format!("kontrola: {e}"))?;
    if !sklenik_karta::rezim_pouzivatela_v_texte(&t) {
        return Err("kontrola: v SKLENIK.TXT chýba rezim=pouzivatel".into());
    }
    dopln_po_koniec(f)?;
    Ok(riadky)
}

/// Doplnenie nulami po zarovnaný koniec použitej časti 1. oddielu (ako obraz z CI – A19).
fn dopln_po_koniec<F: Read + Write + Seek>(f: &mut F) -> Result<(), String> {
    let r = sklenik_karta::rozmery(f).map_err(|e| format!("kontrola: {e}"))?;
    let dlzka = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    if dlzka < r.dlzka_skrateneho() {
        f.seek(SeekFrom::Start(r.dlzka_skrateneho() - 1))
            .and_then(|_| f.write_all(&[0]))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::fs::File;
    use std::io::Cursor;

    /// Je súbor obraz u používateľa?
    fn je_obraz_pouzivatela(cesta: &Path) -> bool {
        File::open(cesta)
            .ok()
            .and_then(|mut f| sklenik_karta::citaj_nastavenie(&mut f).ok())
            .is_some_and(|t| sklenik_karta::rezim_pouzivatela_v_texte(&t))
    }

    fn hodnoty(p: &[(&'static str, &str)]) -> Hodnoty {
        let mut h = Hodnoty::default();
        for (k, v) in p {
            h.nastav(k, v);
        }
        h
    }

    #[test]
    fn h340_meno_noveho_obrazu() {
        assert_eq!(
            ciel_pre(Path::new("/x/ORCHIDEA 20-12 bez S2.img")),
            Path::new("/x/ORCHIDEA 20-12 bez S2-pouzivatel.img")
        );
        assert_eq!(ciel_pre(Path::new("karta.zip")), Path::new("karta-pouzivatel.img"));
        assert_eq!(ciel_pre(Path::new("a-pouzivatel.img")), Path::new("a-pouzivatel.img"));
    }

    #[test]
    fn h340_text_nastavenia_bez_zberaca() {
        let t = text_nastavenia(
            "# x\nmeno=a\nzberac=00ff\nrezim=vlastnik\nhlasenia_von=ano\n",
            &Volby::hlasenia(false),
        );
        assert!(!t.contains("zberac=") && !t.contains("rezim=vlastnik") && t.contains("meno=a"));
        assert!(sklenik_karta::rezim_pouzivatela_v_texte(&t));
        // H357: súhlas len z poľa okna, riadok raz
        assert!(t.contains("hlasenia_von=nie\n") && t.matches("hlasenia_von=").count() == 1);
        assert!(text_nastavenia("", &Volby::hlasenia(true)).contains("hlasenia_von=ano\n"));
    }

    /// IPTV z obrazu ostane, keď kamarát pri zápise zadá len adresu S3; neznáme riadky sa zahodia.
    #[test]
    fn h340_zluc_tokeny_z_obrazu() {
        let obraz = "# poznámka\r\niptv_adresa=http://iptv.example:8080\r\niptv_meno=meno\r\niptv_heslo=heslo\r\n\
                     s3_adresa=http://stary.example:1\r\nneznamy=x\r\ntmdb=\r\n";
        let h = zluc_tokeny(obraz, &hodnoty(&[("s3_adresa", "http://novy.example:8096")]));
        assert_eq!(h.hodnota("iptv_adresa"), Some("http://iptv.example:8080"));
        assert_eq!(h.hodnota("iptv_heslo"), Some("heslo"));
        assert_eq!(h.hodnota("s3_adresa"), Some("http://novy.example:8096"));
        assert_eq!(h.hodnota("tmdb"), None);
        assert!(!format!("{h:?}").contains("example"), "Debug bez hodnôt");
    }

    /// Celá úprava na skúšobnom obraze (FAT32 v pamäti): rezim v SKLENIK.TXT, API-TOKENY.TXT s IPTV a S3, balík len so
    /// S3; Zapisovač ho z obrazu prečíta späť.
    #[test]
    fn h340_uprav_obraz() {
        let mut f = Cursor::new(sklenik_karta::skusobny_obraz(80));
        let povodne = sklenik_karta::citaj_nastavenie(&mut f).unwrap();
        let mut b = kd::Balik::default();
        b.s2.text = Some("meno=Druha\n".into());
        b.s3.text = Some("meno=Server domácnosti\n".into());
        let d =
            crate::domov_karta::DomovZPc { odtlacok: b.odtlacok(), popis_balika: String::new(), balik: b };
        let h = crate::kluc_pouzivatela::hodnoty_kluca(
            &hodnoty(&[("iptv_adresa", "http://iptv.example:8080"), ("iptv_meno", "m"), ("iptv_heslo", "h")]),
            "server.example:8096",
            None,
        )
        .unwrap();
        let t = nk::text_tokenov(&h).unwrap().unwrap();
        let r = uprav(&mut f, Some(&t), Some(&d), &Volby::hlasenia(false), 1_797_000_000).unwrap();
        assert_eq!(r.len(), 4, "{r:?}");
        assert!(r.iter().all(|r| !r.contains("iptv.example") && !r.contains("Server domácnosti")));
        let nove = sklenik_karta::citaj_nastavenie(&mut f).unwrap();
        assert!(sklenik_karta::rezim_pouzivatela_v_texte(&nove));
        assert!(nove.starts_with(povodne.lines().next().unwrap()));
        let z = sklenik_karta::NastavenieZariadenia::z_textu(&nove).0;
        assert!(z.pouzivatel && z.zberac.is_none());
        // balík len so S3
        let d2 = domov_z_obrazu(&mut f).expect("balík v obraze");
        assert_eq!(d2.balik.s3.meno().as_deref(), Some("Server domácnosti"));
        assert_eq!(d2.balik.s2, kd::Polozka::default());
        // API-TOKENY.TXT (dlhé meno – krátke API-TO~1.TXT)
        let tok = sklenik_karta::citaj_subor(&mut f, "API-TO~1.TXT").unwrap();
        let tok = String::from_utf8(tok).unwrap();
        assert!(
            tok.contains("iptv_adresa=http://iptv.example:8080")
                && tok.contains("s3_adresa=http://server.example:8096")
        );
        // druhá úprava toho istého obrazu – nič sa nezdvojí
        uprav(&mut f, Some(&t), Some(&d), &Volby::hlasenia(true), 1_797_000_000).unwrap();
        let nove2 = sklenik_karta::citaj_nastavenie(&mut f).unwrap();
        assert_eq!(nove2.matches("rezim=").count(), 1);
        assert_eq!(nove2.matches("hlasenia_von=").count(), 1);
        assert_eq!(sklenik_karta::NastavenieZariadenia::z_textu(&nove2).0.hlasenia_von, Some(true));
        // bez hodnôt a bez _domov – len režim
        let mut g = Cursor::new(sklenik_karta::skusobny_obraz(80));
        let r = uprav(&mut g, None, None, &Volby::hlasenia(false), 0).unwrap();
        assert!(r[2].contains("nezapísané"), "{r:?}");
        // H372: bez `_domov` predvolená dlaždica S3
        assert_eq!(domov_z_obrazu(&mut g).map(|d| d.balik), Some(predvoleny_balik_s3()));
    }

    /// **H457 – „Bez IPTV“ na základnom obraze u používateľa s IPTV:** nové tokeny s IPTV aj bez nových tokenov –
    /// v `API-TOKENY.TXT` nového obrazu nie je server, používateľ ani heslo IPTV; S3 ostane. Základ len s IPTV →
    /// súbor sa zmaže. Bez voľby ostane IPTV ako doteraz.
    #[test]
    fn h457_uprav_bez_iptv() {
        let s_iptv = "iptv_adresa=http://iptv.example:8080\niptv_meno=m\niptv_heslo=tajne\n\
                      iptv_xmltv=http://iptv.example:8080/xmltv\ns3_adresa=http://kinovna.example:8096\n";
        let tok = |f: &mut Cursor<Vec<u8>>| {
            sklenik_karta::citaj_subor(f, SUBOR_TOKENOV_83).map(|b| String::from_utf8(b).unwrap()).ok()
        };
        let bez = Volby { bez_iptv: true, ..Default::default() };
        // základ: obraz u používateľa s IPTV a S3
        let zaklad = || {
            let mut f = Cursor::new(sklenik_karta::skusobny_obraz(80));
            uprav(&mut f, Some(s_iptv), None, &Volby::default(), 1).unwrap();
            assert!(tok(&mut f).unwrap().contains("iptv_heslo=tajne"));
            f
        };
        // 1. nové tokeny s IPTV (z okna) → bez IPTV
        let mut f = zaklad();
        let r = uprav(&mut f, Some(s_iptv), None, &bez, 2).unwrap();
        let t = tok(&mut f).unwrap();
        assert!(!t.contains("iptv") && !t.contains("tajne"), "{r:?}");
        assert!(t.contains("s3_adresa=http://kinovna.example:8096"));
        assert!(r.iter().any(|r| r.contains("bez IPTV")) && r.iter().all(|r| !r.contains("tajne")));
        // 2. bez nových tokenov → IPTV zo základného obrazu preč, S3 ostane
        let mut f = zaklad();
        uprav(&mut f, None, None, &bez, 2).unwrap();
        let t = tok(&mut f).unwrap();
        assert!(!t.contains("iptv") && t.contains("s3_adresa=http://kinovna.example:8096"));
        assert_eq!(tokeny_z_obrazu(&mut f).hodnota("s3_adresa"), Some("http://kinovna.example:8096"));
        // 3. základ len s IPTV, nové tokeny len IPTV → súbor zmazaný
        let mut f = Cursor::new(sklenik_karta::skusobny_obraz(80));
        uprav(&mut f, Some("iptv_adresa=http://iptv.example/z.m3u\n"), None, &Volby::default(), 1).unwrap();
        uprav(&mut f, Some("iptv_adresa=http://iptv.example/z.m3u\n"), None, &bez, 2).unwrap();
        assert_eq!(tok(&mut f), None);
        assert!(nacitaj_z_obrazu(&mut f).is_some_and(|z| !z.iptv));
        // bez voľby – IPTV ostane
        let mut f = zaklad();
        uprav(&mut f, None, None, &Volby::default(), 2).unwrap();
        assert!(tok(&mut f).unwrap().contains("iptv_heslo=tajne"));
    }

    #[test]
    fn h457_text_bez_iptv() {
        let t = "# poznámka\r\n\u{feff}iptv_adresa=x\nIPTV_MENO=m\niptv_server=s\ns3_adresa=http://s3.example\ntmdb=t\n";
        assert_eq!(text_bez_iptv(t), "# poznámka\ns3_adresa=http://s3.example\ntmdb=t\n");
        assert!(je_kluc_iptv("iptv_heslo") && je_kluc_iptv(" iptv_xmltv") && !je_kluc_iptv("s3_adresa"));
        assert_eq!(text_bez_iptv(""), "");
    }

    /// **H372 – predvolená dlaždica S3:** obraz u používateľa bez `_domov` vedľa Zapisovača má na 1. oddiele balík
    /// s menom „Kinovna“ a ikonou PNG (bajt po bajte zo `cudzie/kinovna/`, platný podpis a rozmer); Zapisovač ho pri
    /// zápise kľúča vezme (`domov_z_obrazu`). Zdroj a text licencie MIT sú v `ZDROJE.txt` na 1. oddiele – raz, aj po
    /// druhej úprave; `_domov` od vlastníka má prednosť.
    #[test]
    fn h372_obraz_pouzivatela_s_ikonou_s3_bez_domova() {
        let mut f = Cursor::new(sklenik_karta::skusobny_obraz(80));
        let r = uprav(&mut f, None, None, &Volby::hlasenia(false), 1_797_000_000).unwrap();
        assert!(r.iter().any(|x| x.contains("predvolené (Kinovna)")), "{r:?}");
        let d = domov_z_obrazu(&mut f).expect("dlaždica S3 v obraze");
        assert_eq!(d.balik.s3.meno().as_deref(), Some(MENO_S3_PREDVOLENE));
        let (druh, ikona) = d.balik.s3.ikona.clone().expect("ikona S3");
        assert_eq!(druh, kd::DruhIkony::Png);
        assert_eq!(kd::druh_ikony(&ikona), Some(kd::DruhIkony::Png));
        assert_eq!(ikona, include_bytes!("../../../cudzie/kinovna/icon-256.png"));
        assert_eq!(u32::from_be_bytes(ikona[16..20].try_into().unwrap()), 256, "šírka bez zmeny");
        assert_eq!(d.balik.s2, kd::Polozka::default(), "len S3");
        let zdroje = |f: &mut Cursor<Vec<u8>>| {
            String::from_utf8(sklenik_karta::citaj_subor(f, SUBOR_ZDROJOV).unwrap()).unwrap()
        };
        let z = zdroje(&mut f);
        assert!(
            z.contains("Kinovna/kinovna-sdk") && z.contains("MIT License") && z.contains("michalss"),
            "{z}"
        );
        uprav(&mut f, None, None, &Volby::hlasenia(true), 1_797_000_000).unwrap();
        assert_eq!(zdroje(&mut f).matches(ZAZNAM_IKONY).count(), 1, "záznam raz");
        // `_domov` vedľa Zapisovača má prednosť
        let mut b = kd::Balik::default();
        b.s3.text = Some("meno=Server domácnosti\n".into());
        let vlastny =
            crate::domov_karta::DomovZPc { odtlacok: b.odtlacok(), popis_balika: String::new(), balik: b };
        let mut g = Cursor::new(sklenik_karta::skusobny_obraz(80));
        uprav(&mut g, None, Some(&vlastny), &Volby::hlasenia(false), 0).unwrap();
        assert_eq!(domov_z_obrazu(&mut g).unwrap().balik.s3.meno().as_deref(), Some("Server domácnosti"));
        assert!(sklenik_karta::citaj_subor(&mut g, SUBOR_ZDROJOV).is_err(), "bez cudzej ikony bez záznamu");
    }

    /// Zápis obrazu u používateľa s menom a jazykom z okna kamaráta: režim ostane, kľúč zberača nie.
    #[test]
    fn h340_zapis_prenesie_rezim() {
        let mut f = Cursor::new(sklenik_karta::skusobny_obraz(80));
        uprav(&mut f, None, None, &Volby::hlasenia(true), 0).unwrap();
        let t = sklenik_karta::citaj_nastavenie(&mut f).unwrap();
        let mut n =
            sklenik_karta::Nastavenie::z_argumentov(["meno=obyvacka", "jazyk=sk"].into_iter()).unwrap();
        n.zberac = Some([1; 32]);
        prenes_rezim(&mut n, Some(&t));
        let z = sklenik_karta::NastavenieZariadenia::z_textu(&n.text()).0;
        assert!(z.pouzivatel && z.zberac.is_none() && z.meno.as_deref() == Some("obyvacka"));
        // H357: súhlas s hláseniami z obrazu ostane
        assert_eq!(z.hlasenia_von, Some(true));
        // obraz vlastníka – nič sa nemení
        let mut n = sklenik_karta::Nastavenie::default();
        prenes_rezim(&mut n, Some("meno=a\n"));
        assert!(!n.pouzivatel);
    }

    /// Do skúšobného obrazu (FAT32, 1. oddiel) pridá `amlogic/jadro.scr` – priečinok a súbor v dvoch voľných
    /// klastroch (obe FAT).
    fn pridaj_hacik_jadra(o: &mut [u8]) {
        let r16 = |o: &[u8], i: usize| u16::from_le_bytes([o[i], o[i + 1]]) as usize;
        let r32 = |o: &[u8], i: usize| u32::from_le_bytes([o[i], o[i + 1], o[i + 2], o[i + 3]]) as usize;
        let p = r32(o, 0x1C6) * 512;
        let (bps, spc, rez, fatov, fat_s, koren) = (
            r16(o, p + 11),
            o[p + 13] as usize,
            r16(o, p + 14),
            o[p + 16] as usize,
            r32(o, p + 36),
            r32(o, p + 44),
        );
        let fat = p + rez * bps;
        let data = fat + fatov * fat_s * bps;
        let klaster = |c: usize| data + (c - 2) * spc * bps;
        let volne: Vec<usize> = (3..).filter(|&c| r32(o, fat + c * 4) == 0).take(2).collect();
        for k in 0..fatov {
            for &c in &volne {
                o[fat + k * fat_s * bps + c * 4..][..4].copy_from_slice(&0x0FFF_FFFFu32.to_le_bytes());
            }
        }
        let zaznam = |meno: &[u8; 11], atr: u8, c: usize, dlzka: u32| {
            let mut z = [0u8; 32];
            z[..11].copy_from_slice(meno);
            z[11] = atr;
            z[20..22].copy_from_slice(&((c >> 16) as u16).to_le_bytes());
            z[26..28].copy_from_slice(&(c as u16).to_le_bytes());
            z[28..32].copy_from_slice(&dlzka.to_le_bytes());
            z
        };
        let k0 = klaster(koren);
        let volny = (0..spc * bps / 32).map(|i| k0 + i * 32).find(|&i| o[i] == 0 || o[i] == 0xE5).unwrap();
        o[volny..volny + 32].copy_from_slice(&zaznam(b"AMLOGIC    ", 0x10, volne[0], 0));
        let d = klaster(volne[0]);
        o[d..d + spc * bps].fill(0);
        let obsah = b"skript H262";
        o[d..d + 32].copy_from_slice(&zaznam(b"JADRO   SCR", 0x20, volne[1], obsah.len() as u32));
        let s = klaster(volne[1]);
        o[s..s + obsah.len()].copy_from_slice(obsah);
    }

    /// **H357:** kontroly obrazu pre používateľa – háčik jadra H262 na 1. oddiele; 2. oddiel v obraze (ak je) s
    /// miestom na 2 sady jadra a rezervu; miesto na kľúči pri zápise.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h357_kontroly_obrazu() {
        let mut o = sklenik_karta::skusobny_obraz(80);
        assert!(over_obraz(&mut Cursor::new(&o)).unwrap_err().contains(HACIK_JADRA));
        pridaj_hacik_jadra(&mut o);
        assert_eq!(sklenik_karta::citaj_subor(&mut Cursor::new(&o), HACIK_JADRA).unwrap(), b"skript H262");
        let r = over_obraz(&mut Cursor::new(&o)).unwrap();
        assert!(r[1].contains("vznikne pri zápise"), "{r:?}");
        // obraz s 2. oddielom (najmenej 2 GiB – KORENE): voľný áno; takmer plný (FAT obsadená) nie
        let d = std::env::temp_dir().join(format!("sadic-h357-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let cesta = d.join("obraz.img");
        let zaciatok = o.len() as u64 / 512;
        let celkom = zaciatok.div_ceil(8192) * 8192 + oddiel::NAJMENEJ_SEKTOROV + 8192;
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&cesta)
            .unwrap();
        f.write_all(&o).unwrap();
        f.set_len(celkom * 512).unwrap();
        let z = oddiel::vytvor(&mut f, celkom, 0x357, oddiel::MENOVKA_KARTY, &mut |f| f.sync_all()).unwrap();
        let volne = volne_na_druhom(&mut f).unwrap().expect("2. oddiel");
        assert!(volne > 2_000_000_000 && volne < celkom * 512, "{volne}");
        assert!(over_obraz(&mut f).unwrap()[1].contains("voľných"));
        // obsadiť FAT (prvú kópiu) okrem 100 MiB voľných klastrov
        let bpb = oddiel::citaj_sektor(&mut f, u64::from(z.zaciatok)).unwrap();
        let rez = u64::from(u16::from_le_bytes([bpb[14], bpb[15]]));
        let spc = u64::from(bpb[13]);
        let fat_s = u64::from(u32::from_le_bytes([bpb[36], bpb[37], bpb[38], bpb[39]]));
        let nechat = (100u64 << 20) / (spc * 512);
        let zapisat = fat_s * 128 - 3 - nechat;
        f.seek(SeekFrom::Start((u64::from(z.zaciatok) + rez) * 512 + 12)).unwrap();
        f.write_all(&0x0FFF_FFFFu32.to_le_bytes().repeat(zapisat as usize)).unwrap();
        let volne = volne_na_druhom(&mut f).unwrap().unwrap();
        assert!(volne <= 100 << 20, "{volne}");
        let e = over_obraz(&mut f).unwrap_err();
        assert!(e.contains("2. oddiele") && e.contains("nič sa nepripravilo"), "{e}");
        drop(f);
        let _ = std::fs::remove_dir_all(&d);
        // miesto pri zápise kľúča
        assert!(over_miesto_kluca(1 << 30, (1 << 30) + MIESTO_DRUHEHO_B, 0).is_ok());
        assert!(
            over_miesto_kluca(1 << 30, (1 << 30) + MIESTO_DRUHEHO_B, 1)
                .unwrap_err()
                .contains("nič sa nezapísalo")
        );
        assert!(
            over_miesto_kluca((1 << 30) + 1, (1 << 30) + MIESTO_DRUHEHO_B + (4 << 20), 0).is_ok(),
            "zarovnanie 4 MiB"
        );
        assert!(over_miesto_kluca(4 << 30, 2 << 30, 0).is_err());
    }

    /// Súbor: nový obraz vedľa pôvodného, pôvodný sa nemení; chybná adresa S3 → nič nevznikne.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h340_priprav_subor() {
        let d = std::env::temp_dir().join(format!("sadic-h340-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let zdroj = d.join("orchidea.img");
        let iptv = hodnoty(&[("iptv_adresa", "http://iptv.example/zoznam.m3u")]);
        let ciel = ciel_pre(&zdroj);
        // H357: obraz bez háčika jadra H262 – nič sa nepripraví
        std::fs::write(&zdroj, sklenik_karta::skusobny_obraz(80)).unwrap();
        let e = priprav(&zdroj, &ciel, &iptv, "", None, &Volby::default(), 0).unwrap_err();
        assert!(e.contains(HACIK_JADRA), "{e}");
        assert!(!ciel.exists());
        let mut obsah = sklenik_karta::skusobny_obraz(80);
        pridaj_hacik_jadra(&mut obsah);
        std::fs::write(&zdroj, &obsah).unwrap();
        assert!(priprav(&zdroj, &ciel, &iptv, "ftp://zle", None, &Volby::default(), 0).is_err());
        assert!(!ciel.exists());
        let p = priprav(&zdroj, &ciel, &iptv, "", None, &Volby::default(), 0).unwrap();
        assert_eq!(p.obraz, ciel);
        assert!(p.riadky.iter().any(|r| r.contains(HACIK_JADRA)), "{:?}", p.riadky);
        assert!(je_obraz_pouzivatela(&ciel) && !je_obraz_pouzivatela(&zdroj));
        assert_eq!(std::fs::read(&zdroj).unwrap(), obsah, "pôvodný obraz sa nemení");
        assert!(priprav(&ciel, &ciel, &iptv, "", None, &Volby::default(), 0).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H447 – vlastník 25. 12.:** nový obraz z CI (`SKUSKA 25-12\sklenik-rpi.img`) vedľa predošlých obrazov
    /// u používateľa – Zapisovač nájde **najnovší** (`SKUSKA 22-12`, nie starší `SKUSKA 19-12`) a nový obraz pre
    /// používateľa má po príprave **rovnaké IPTV (aj heslo), S3, obec a jazyk** ako predošlý, hoci okno heslo nikdy
    /// neukázalo (predvyplnený server a používateľ alebo prázdne polia – rovnaký výsledok). Skúšobné hodnoty, nie skutočné.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h447_novy_obraz_ako_predosly() {
        use crate::kluc_pouzivatela as kl;
        use crate::predosly_obraz as pp;
        let koren = std::env::temp_dir().join(format!("sadic-h447-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&koren);
        let obrazy = koren.join("OBRAZY");
        let mut ci = sklenik_karta::skusobny_obraz(80);
        pridaj_hacik_jadra(&mut ci);
        let pouzivatel =
            |priecinok: &str, iptv: &[(&'static str, &str)], s3: &str, obec: (&str, f64, f64), cas: u64| {
                let d = obrazy.join(priecinok);
                std::fs::create_dir_all(&d).unwrap();
                let zdroj = d.join("sklenik-rpi.img");
                std::fs::write(&zdroj, &ci).unwrap();
                let h = kl::hodnoty_obrazu_pouzivatela(&hodnoty(iptv), s3).unwrap();
                let volby = Volby {
                    jazyk: Some("cs".into()),
                    poloha: kp::Poloha::nova(obec.0, obec.1, obec.2),
                    ..Default::default()
                };
                let p = priprav(&zdroj, &ciel_pre(&zdroj), &h, "", None, &volby, 0).unwrap().obraz;
                let t = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(cas);
                File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
                p
            };
        let _stary = pouzivatel(
            "SKUSKA 19-12",
            &[("iptv_adresa", "http://stary.example:80"), ("iptv_meno", "s"), ("iptv_heslo", "stare")],
            "https://stary.example:8096",
            ("Žilina", 49.22, 18.74),
            1_766_000_000,
        );
        let predosly = pouzivatel(
            "SKUSKA 22-12",
            &[
                ("iptv_adresa", "http://iptv.example:8080"),
                ("iptv_meno", "m"),
                ("iptv_heslo", "skuska-heslo"),
            ],
            "https://server.example:8096",
            ("Trnava", 48.38, 17.59),
            1_766_400_000,
        );
        let nova = obrazy.join("SKUSKA 25-12");
        std::fs::create_dir_all(&nova).unwrap();
        let novy = nova.join("sklenik-rpi.img");
        std::fs::write(&novy, &ci).unwrap();
        assert!(nacitaj_zo_suboru(&novy).is_none(), "obraz z CI nie je obraz u používateľa");
        let p = pp::najdi(&novy).expect("predošlý obraz u používateľa");
        assert_eq!(p.cesta, predosly, "najnovší podľa času zmeny");
        assert!(p.ma_heslo() && p.z.iptv && p.z.s3_adresa.is_some() && p.z.poloha.is_some());
        assert!(
            !format!("{p:?}").contains("example") && !format!("{p:?}").contains("skuska-heslo"),
            "Debug bez hodnôt"
        );
        // okno: server a používateľ predvyplnené (heslo nie) alebo polia prázdne – rovnaké IPTV na prípravu
        let [a, m] = iptv_do_okna(&p.z).unwrap();
        let iptv = pp::dopln_iptv(&[a, m, String::new()], &p.tokeny);
        assert_eq!(iptv, pp::dopln_iptv(&Default::default(), &p.tokeny));
        let setup = kl::s_iptv(&Hodnoty::default(), &iptv);
        let h = kl::hodnoty_obrazu_pouzivatela(&setup, p.z.s3_adresa.as_deref().unwrap()).unwrap();
        let volby =
            Volby { jazyk: Some(p.z.jazyk.clone()), poloha: p.z.poloha.clone(), ..Default::default() };
        let ciel = priprav(&novy, &ciel_pre(&novy), &h, "", None, &volby, 0).unwrap().obraz;
        let tokeny = |c: &Path| tokeny_z_obrazu(&mut File::open(c).unwrap());
        let (pred, nov) = (tokeny(&predosly), tokeny(&ciel));
        for id in ["iptv_adresa", "iptv_meno", "iptv_heslo", "s3_adresa"] {
            assert!(pred.hodnota(id).is_some(), "{id}");
            assert_eq!(nov.hodnota(id), pred.hodnota(id), "{id} ako v predošlom obraze");
        }
        let z = nacitaj_zo_suboru(&ciel).unwrap();
        assert_eq!((z.jazyk.as_str(), &z.poloha), ("cs", &p.z.poloha));
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// **H370:** výber súboru sa otvorí v priečinku vybraného obrazu – tam, kde „Pre používateľa“ vytvorí nový
    /// `…-pouzivatel.img` (aj zo ZIP); ten má príponu, ktorú filter výberu ukazuje (`*.img;*.zip`). Po príprave ho okno
    /// samo vyberie (`pouzivatel_hotovo` – cesta z výsledku `Pripravene::obraz`).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h370_vyber_pouzivatel_img() {
        let d = std::env::temp_dir().join("obrazy");
        for zdroj in [d.join("sklenik-rpi.zip"), d.join("sklenik-rpi.img")] {
            let zdroj = zdroj.as_path();
            let ciel = ciel_pre(zdroj);
            assert_eq!(priecinok_vyberu(Some(zdroj)).as_deref(), ciel.parent(), "{zdroj:?}");
            let meno = ciel.file_name().unwrap().to_string_lossy().to_lowercase();
            assert!(meno.ends_with(".img") && meno.contains("-pouzivatel"), "{meno}");
            // znova z nového obrazu – ten istý súbor, ten istý priečinok
            assert_eq!(ciel_pre(&ciel), ciel);
            assert_eq!(priecinok_vyberu(Some(&ciel)), priecinok_vyberu(Some(zdroj)));
        }
        let okno = include_str!("okno.rs");
        assert!(okno.contains("\\0*.img;*.zip\\0"), "filter výberu obrazu");
        assert!(okno.contains("priecinok_vyberu(s.obraz.as_deref())"), "výber v priečinku obrazu");
        assert!(
            okno.contains("nastav_obraz(s, Some(p));\n            nacitaj_disky(s);"),
            "nový obraz sa vyberie"
        );
        assert_eq!(priecinok_vyberu(None), None);
        assert_eq!(priecinok_vyberu(Some(Path::new("obraz.img"))), None, "bez priečinka – posledný použitý");
    }

    /// **H370 – načítanie z obrazu u používateľa:** jazyk `cs`, obec (POLOHA.TXT), otázka na hlásenia, S3 a IPTV
    /// z „Pre používateľa“ sa pri výbere obrazu prečítajú späť; Zapisovač v slovenčine zapíše `cs`, kým sa pole Jazyk
    /// nezmenilo; IPTV z okna (napr. z DPAPI) obraz neprepíše, kým ho používateľ nezmení. Obraz vlastníka → nič.
    /// H377: kľúče nápoved IPTV z [`napovedy_iptv`] sú v katalógu textov vo všetkých jazykoch.
    #[test]
    fn h377_napovedy_iptv_su_v_katalogu() {
        let z = ZObrazu {
            jazyk: "sk".into(),
            hlasenia_von: false,
            poloha: None,
            s3_adresa: None,
            iptv: true,
            iptv_adresa: Some("http://iptv.example".into()),
            iptv_meno: Some("m".into()),
            iptv_heslo: true,
            polia: Vec::new(),
        };
        assert_eq!(iptv_do_okna(&z), Some(["http://iptv.example".to_string(), "m".to_string()]));
        for k in napovedy_iptv(Some(&z)).into_iter().chain(napovedy_iptv(None)) {
            for j in crate::texty::Jazyk::VSETKY {
                assert_ne!(crate::texty::text(j, k), "?", "{k}");
            }
        }
        assert!(
            crate::texty::text(crate::texty::Jazyk::Sk, "okno.napoveda.iptv_heslo_v_obraze")
                .contains("v obraze")
        );
    }

    #[test]
    fn h370_nacitanie_z_obrazu() {
        use crate::kluc_pouzivatela as kl;
        let mut f = Cursor::new(sklenik_karta::skusobny_obraz(80));
        assert!(nacitaj_z_obrazu(&mut f).is_none(), "obraz vlastníka sa nepredvypĺňa");
        let obec = kl::hladaj_obce(kl::OBCE, "Žilina", "SK", 1).remove(0);
        let h = kl::hodnoty_obrazu_pouzivatela(
            &hodnoty(&[
                ("iptv_adresa", "http://iptv.example:8080"),
                ("iptv_heslo", "h"),
                ("pocasie_obec", "Brno"),
            ]),
            "server.example:8096",
        )
        .unwrap();
        let t = nk::text_tokenov(&h).unwrap().unwrap();
        let volby = Volby {
            hlasenia_von: true,
            jazyk: Some("cs".into()),
            poloha: obec.poloha(),
            ..Default::default()
        };
        let r = uprav(&mut f, Some(&t), None, &volby, 1_797_000_000).unwrap();
        assert!(
            r.iter().any(|r| r.contains("jazyk=cs")) && r.iter().any(|r| r.contains("POLOHA.TXT")),
            "{r:?}"
        );
        assert!(r.iter().all(|r| !r.contains("Žilina") && !r.contains("iptv.example")), "bez hodnôt: {r:?}");
        let nove = sklenik_karta::citaj_nastavenie(&mut f).unwrap();
        assert_eq!(nove.matches("jazyk=").count(), 1, "{nove}");
        let z = nacitaj_z_obrazu(&mut f).expect("obraz u používateľa");
        assert_eq!(z.jazyk, "cs");
        assert!(z.hlasenia_von && z.iptv);
        assert_eq!(z.s3_adresa.as_deref(), Some("http://server.example:8096"));
        // H377: adresa IPTV do poľa okna (ako S3), používateľ v obraze nie je, heslo nikdy – len nápoveda „●●●●●●“
        assert_eq!(iptv_do_okna(&z), Some(["http://iptv.example:8080".to_string(), String::new()]));
        assert!(z.iptv_heslo);
        assert_eq!(
            napovedy_iptv(Some(&z)),
            ["okno.napoveda.iptv_v_obraze", "okno.napoveda.iptv_meno", "okno.napoveda.iptv_heslo_v_obraze"]
        );
        assert!(!format!("{z:?}").contains("iptv.example"), "Debug bez adresy IPTV");
        let p = z.poloha.as_ref().expect("obec v obraze");
        assert_eq!(kl::obec_z_polohy(kl::OBCE, p).map(|o| o.popis()), Some(obec.popis()));
        let ladenie = format!("{z:?}");
        assert!(!ladenie.contains("Žilina") && !ladenie.contains("server.example"), "{ladenie}");
        // Zapisovač v slovenčine: pole Jazyk nezmenené → cs z obrazu; zmenené → okno
        assert_eq!(jazyk_zapisu("sk", false, Some(&z)), "cs");
        assert_eq!(jazyk_zapisu("sk", true, Some(&z)), "sk");
        assert_eq!(jazyk_zapisu("sk", false, None), "sk");
        // IPTV z okna (DPAPI) – kým sa nezmenilo, ostane z obrazu
        let okno = hodnoty(&[("iptv_adresa", "http://ine.example"), ("tmdb", "t")]);
        assert_eq!(kl::iptv_z_obrazu(&okno, true).hodnota("iptv_adresa"), None);
        assert_eq!(kl::iptv_z_obrazu(&okno, true).hodnota("tmdb"), Some("t"));
        assert_eq!(kl::iptv_z_obrazu(&okno, false), okno);
        // obraz u používateľa bez jazyka a obce – predvolený jazyk, bez obce
        let mut g = Cursor::new(sklenik_karta::skusobny_obraz(80));
        uprav(&mut g, None, None, &Volby::hlasenia(false), 0).unwrap();
        let z = nacitaj_z_obrazu(&mut g).unwrap();
        assert!(z.poloha.is_none() && !z.iptv && !z.hlasenia_von && z.s3_adresa.is_none());
        // H377: obraz bez IPTV – polia okna sa nemenia, bežné nápovedy
        assert_eq!(iptv_do_okna(&z), None);
        assert_eq!(napovedy_iptv(Some(&z)), napovedy_iptv(None));
        assert_eq!(napovedy_iptv(None)[2], "okno.napoveda.iptv_heslo");
        let povodny = sklenik_karta::NastavenieZariadenia::z_textu(
            &sklenik_karta::citaj_nastavenie(&mut Cursor::new(sklenik_karta::skusobny_obraz(80))).unwrap(),
        )
        .0
        .jazyk;
        assert_eq!(z.jazyk, povodny.unwrap_or_else(|| sklenik_karta::POUZIVATEL_JAZYK.into()));
        // obec s rovnakým menom vo viacerých krajoch sa vráti s tým istým krajom
        for o in kl::hladaj_obce(kl::OBCE, "Nová Ves", "SK", 40).into_iter().take(5) {
            let p = o.poloha().unwrap();
            let spat = kl::obec_z_polohy(kl::OBCE, &p).unwrap();
            assert_eq!((spat.obec.as_str(), spat.poloha()), (o.obec.as_str(), Some(p)));
        }
    }

    /// **H389 – zápis obrazu pre používateľa:** `_domov` (S2 + S3) v priečinku meraní na kľúč nejde – balík obrazu (len S3)
    /// má prednosť; obraz bez balíka (pred H372) dostane z priečinka meraní len S3. Bežný obraz (krabičky vlastníka)
    /// ostáva ako H165: celý `_domov` z PC. Súbory, ktoré Zapisovač zapíše na 2. oddiel kľúča (`subory_pre_obraz`),
    /// nesú len S3 z obrazu.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h389_zapis_pouzivatela_len_s3_z_obrazu() {
        use crate::domov_karta::{self as dk, DomovZPc};
        let d = std::env::temp_dir().join(format!("sadic-h389-zapis-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (a, meno) in [("S2", "Druhá z PC"), ("S3", "Server z PC")] {
            std::fs::create_dir_all(d.join("_domov").join(a)).unwrap();
            std::fs::write(d.join("_domov").join(a).join("APLIKACIA.TXT"), format!("meno={meno}\n")).unwrap();
        }
        let z_pc = || DomovZPc::z_adresara(&d);
        let pc = z_pc().unwrap();
        assert!(pc.balik.s2.text.is_some() && pc.balik.s3.text.is_some(), "_domov na PC má S2 aj S3");
        // obraz u používateľa s vlastným balíkom (pri príprave mal `_domov` S2 aj S3 – do obrazu len S3)
        let mut b = kd::Balik::default();
        b.s2.text = Some("meno=Druhá\n".into());
        b.s3.text = Some("meno=Kinovna obrazu\n".into());
        let pri_priprave = DomovZPc { odtlacok: b.odtlacok(), popis_balika: String::new(), balik: b };
        let mut a = Cursor::new(sklenik_karta::skusobny_obraz(80));
        uprav(&mut a, None, Some(&pri_priprave), &Volby::default(), 0).unwrap();
        let t = sklenik_karta::citaj_nastavenie(&mut a).unwrap();
        let mut n = sklenik_karta::Nastavenie::z_argumentov(["jazyk=sk"].into_iter()).unwrap();
        prenes_rezim(&mut n, Some(&t));
        assert!(n.pouzivatel);
        let v = domov_na_zapis(n.pouzivatel, || domov_z_obrazu(&mut a), z_pc).expect("balík na kľúč");
        assert_eq!(v.balik.s2, kd::Polozka::default(), "S2 z priečinka meraní na kľúč nejde");
        assert_eq!(v.balik.s3.meno().as_deref(), Some("Kinovna obrazu"), "S3 z obrazu, nie z PC");
        // presne to, čo pôjde na 2. oddiel kľúča
        let karta = d.join("karta");
        for (cesta, obsah) in dk::subory_pre_obraz(Some(&v)).unwrap() {
            let c = cesta.split('/').fold(karta.clone(), |p, x| p.join(x));
            std::fs::create_dir_all(c.parent().unwrap()).unwrap();
            std::fs::write(c, obsah).unwrap();
        }
        let pamat = kd::PAMAT_NA_KARTE.split('/').filter(|x| !x.is_empty()).fold(karta, |p, x| p.join(x));
        let na_karte = kd::citaj_pamat(&pamat).expect("pamäť DOMOV na 2. oddiele").0;
        assert_eq!(na_karte.s2, kd::Polozka::default());
        assert_eq!(na_karte.s3.meno().as_deref(), Some("Kinovna obrazu"));
        // obraz u používateľa bez balíka (pred H372): z PC len S3
        let v = domov_na_zapis(true, || None, z_pc).unwrap();
        assert_eq!(
            (v.balik.s2.clone(), v.balik.s3.meno().as_deref()),
            (kd::Polozka::default(), Some("Server z PC"))
        );
        assert!(v.popis_balika.contains("len S3"), "{}", v.popis_balika);
        assert!(domov_na_zapis(true, || None, || None).is_none());
        // bežný obraz (krabičky vlastníka): celý `_domov` z PC ako doteraz, bez neho balík z obrazu
        let v = domov_na_zapis(false, || domov_z_obrazu(&mut a), z_pc).unwrap();
        assert_eq!(v.balik, pc.balik);
        let v = domov_na_zapis(false, || domov_z_obrazu(&mut a), || None).unwrap();
        assert_eq!(v.balik.s3.meno().as_deref(), Some("Kinovna obrazu"));
        // zdroj zápisu (main.rs, vykonaj_s) volá práve túto funkciu
        let main = include_str!("main.rs");
        assert!(
            main.contains("crate::obraz_pouzivatela::domov_na_zapis("),
            "vykonaj_s používa domov_na_zapis"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
