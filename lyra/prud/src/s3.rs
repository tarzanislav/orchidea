//! **Prehrávanie podľa plánu S3** (S3-2e): otvorenie zdroja podľa metódy plánu a hlásenie priebehu.
//!
//! - [`otvor_plan`] – `direct` → [`ZdrojRozsahu`] a kontajner vo vlákne; `remux` a `audio_transcode` → HLS
//!   ([`crate::hls`]) vo vlákne; `unsupported` → chyba s dôvodmi servera.
//! - [`HlasenieS3`] – stavový automat bez siete: z času a pauzy jadra určí, **kedy čo hlásiť** (`start`, každých
//!   10 s `progress`, `pause`, `seek`, `stop` – časť 2.6 opisu S3), ponúkne **preskočenie úvodu** (úseky plánu)
//!   a **ďalší diel**. Hlásenie samo posiela hostiteľ (`lyra_s3::Klient::priebeh` vo vlastnom vlákne) – slučka
//!   KLÍČA nikdy nečaká na server.
//! - [`UlohaS3`] – úloha pre **samostatný proces prehrávača** (`klic --prehraj`): podpísaná adresa ide štandardným
//!   vstupom, nikdy v argumentoch ani do záznamu; prehrávač hlási len čísla ([`riadok_priebehu`],
//!   [`riadok_novej_adresy`]), hostiteľ s klientom S3 z nich urobí hlásenie ([`priebeh_z_riadku`]).
//! - Vypršaná podpísaná adresa priameho prúdu: [`crate::rozsah::Ovladanie::treba_novu_adresu`] → hostiteľ vypýta
//!   nový plán od aktuálnej polohy a zavolá [`crate::rozsah::Ovladanie::vymen`] s novým [`OtvaracHttp`].
//!
//! Časy: jadro hlási čas v **osi kontajnera** – MPEG-TS a HLS z TS spravidla nezačínajú PTS 0 (FFmpeg 1,4 s,
//! vysielanie aj 10 h), začiatok osi dá [`orchidea_media::kontajner::Kontajner::zaciatok_ns`]. Poloha pre server
//! a OSD je **čas filmu** (ms od začiatku filmu): `posun_prudu_ms` (HLS začatý uprostred, `stream_offset_ms`) + (čas
//! kontajnera − začiatok osi); posun z OSD naopak (H107, [`HlasenieS3::poloha_ms`], [`HlasenieS3::cas_ns`]).
//! Začiatok osi nastaví prehrávač hneď po otvorení kontajnera ([`HlasenieS3::nastav_zaciatok_osi`]).
//! **\[H\]** – fMP4 zo S3: čítačka MP4 začiatok osi nehlási (os od 0); ak by `tfdt` prekódovaného prúdu začínal
//! na `stream_offset_ms` (nie na 0), poloha by bola posunutá o `stream_offset_ms` – overí skúšobné pripojenie
//! vlastníka (riadok `S3_PRIEBEH` hneď po štarte = `resume_ms`).

use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};

use lyra_s3::{DruhUseku, INTERVAL_PRIEBEHU, MetodaPrehravania, Plan, Priebeh, UdalostPriebehu, Usek};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::Limity;
use orchidea_media::kontajner::{self, Kontajner};
use orchidea_siet::tls::Overovac;

use crate::hls::{self, VolbyHls};
use crate::http::{KlientHttp, OtvaracHttp};
use crate::rozsah::{
    BEZ_DLZKY_A_PRETACANIA, NEDOVOLUJE_PRETACANIE, NEZNAMA_DLZKA_CHYBA, Otvorenie, Ovladanie, VolbyRozsahu,
    ZdrojRozsahu,
};
use crate::vlakno::{Otvaranie, VolbyVlakna};

/// Ako dlho pred koncom ponúknuť ďalší diel, ak plán nemá úsek záverečných titulkov.
pub const DALSI_DIEL_PRED_KONCOM: Duration = Duration::from_secs(30);

/// Otvorený plán: kontajner sa otvára vo vlákne; pri priamom prúde aj ovládanie adresy.
#[derive(Debug)]
pub struct OtvorenyPlan {
    pub otvaranie: Otvaranie,
    pub hls: bool,
    ovladanie: Option<Ovladanie>,
    prijimac: Option<Receiver<Ovladanie>>,
    /// H169: rozpoznaný kontajner priameho prúdu (prvé bajty), kým sa otvára
    kontajner: Arc<std::sync::OnceLock<&'static str>>,
    /// **H395:** opis prvej odpovede, z ktorej sa zdroj neotvoril (ovládanie nie je) – riadok `FILM_ZDROJ` aj tak;
    /// **H406:** a polia `typ=… presmerovane=…` tej odpovede
    bez_zdroja: Arc<std::sync::OnceLock<(String, String)>>,
    /// **H406:** prípona cesty adresy (bez bodky, bez query) – do riadka `FILM_ZDROJ` (`pripona=mkv|-`)
    pripona: Option<String>,
}

impl OtvorenyPlan {
    /// Ovládanie priameho prúdu (výmena vypršanej adresy, počty) – po prvej odpovedi servera; HLS: `None`.
    pub fn ovladanie(&mut self) -> Option<&Ovladanie> {
        if self.ovladanie.is_none()
            && let Some(o) = self.prijimac.as_ref().and_then(|r| r.try_recv().ok())
        {
            self.ovladanie = Some(o);
            self.prijimac = None;
        }
        self.ovladanie.as_ref()
    }

    /// **H381:** riadok denníka o priamom prúde po otvorení – stav prvej odpovede, `Accept-Ranges`, či funguje `Range`
    /// (`ano`, `nie`, `len_od_nenulovej`, `neoverene` – ešte sa neskákalo) a kontajner; **bez adresy** (adresa Xtream
    /// nesie meno a heslo). HLS: `None`.
    ///
    /// **H395 [F] (čierna skrinka X96 23. 12. 18:45–18:51: riadok chýbal):** pri prvej odpovedi bez dĺžky sa zdroj
    /// predtým neotvoril, ovládanie nevzniklo a riadok nešiel. Teraz ide aj vtedy (`dlzka=nie chunked=ano|nie`) –
    /// z opisu odpovede, ak zdroj nevznikol.
    ///
    /// **H406 (X96 24. 12.: filmy IPTV `kontajner=?` po 0,6 s):** na koniec riadka `pripona=<prípona cesty|->` (bez
    /// bodky – filter čiernej skrinky mení slová končiace `.m3u8` na ‹súbor›), `typ=<prvé slovo Content-Type|->` a
    /// `presmerovane=ano|nie`. Doterajšia časť riadka (`prva_odpoved=… kontajner=…`) ostáva v tom istom tvare.
    pub fn riadok_zdroja(&mut self) -> Option<String> {
        let k = self.kontajner.get().copied().unwrap_or("?").replace(' ', "_");
        let p = self.pripona.clone().unwrap_or_else(|| "-".into());
        if let Some(o) = self.ovladanie() {
            return Some(format!(
                "FILM_ZDROJ {} kontajner={k} pripona={p} {}",
                o.opis_zdroja(),
                o.polia_prvej_odpovede()
            ));
        }
        let (o, polia) = self.bez_zdroja.get()?;
        Some(format!("FILM_ZDROJ {o} kontajner={k} pripona={p} {polia}"))
    }

    /// **H169 (bod 15 vlastníka 9. 12. – „otvorenie trvá dlhšie ako 60 s“ bez riadka FILM):** čo otváranie doteraz
    /// urobilo – kontajner z prvých bajtov, požiadavky a prečítané bajty priameho prúdu (bez adresy).
    pub fn opis_otvarania(&mut self) -> String {
        let k = self.kontajner.get().copied().unwrap_or("?");
        match self.ovladanie().map(Ovladanie::statistika) {
            Some(st) => format!(
                "kontajner {k}, požiadaviek {}, prečítané {} MB, opakovaní {}",
                st.poziadaviek,
                st.bajtov.div_ceil(1 << 20),
                st.opakovani
            ),
            None if self.hls => "HLS".into(),
            None => format!("kontajner {k}, bez odpovede servera"),
        }
    }
}

/// Otvorí zdroj podľa plánu. `adresa` = úplná podpísaná adresa (`lyra_s3::Klient::adresa_planu`), `overenie` –
/// overenie servera pre `https://`. Otvorenie (prvá požiadavka, hlavička kontajnera) beží vo vlákne – výsledok
/// dá [`Otvaranie::hotove`].
pub fn otvor_plan(
    plan: &Plan,
    adresa: &str,
    overenie: Option<Arc<dyn Overovac + Send + Sync>>,
    volby: VolbyVlakna,
    volby_hls: VolbyHls,
) -> Vysledok<OtvorenyPlan> {
    otvor_ulohu(&UlohaS3::z_planu(plan, adresa)?, overenie, volby, volby_hls)
}

/// Otvorí zdroj podľa úlohy (aj v samostatnom procese prehrávača, ktorý úlohu dostal štandardným vstupom).
pub fn otvor_ulohu(
    u: &UlohaS3,
    overenie: Option<Arc<dyn Overovac + Send + Sync>>,
    volby: VolbyVlakna,
    volby_hls: VolbyHls,
) -> Vysledok<OtvorenyPlan> {
    otvor_ulohu_so_zvukom(u, overenie, volby, volby_hls, None)
}

/// **H168 – zvuková stopa priameho prúdu S3** (vlastník 9. 12., bod 13: počas filmu MKV zmena zvuku CZ → FR nič
/// neurobila). Priamy prúd (`direct`) je celý súbor so všetkými zvukovými stopami – voľbu stopy robí prehrávač, nie
/// server (nová podpísaná adresa toho istého súboru zvuk nemení). S `volba` sa kontajner vo vlákne obalí
/// [`crate::volba_zvuku::JedenZvuk`] so stopou, ktorú úloha označila ako vybranú ([`index_zvuku_ulohy`]); prehrávač
/// potom prepína stopu za behu cez `volba` (ako zvuk stanice IPTV, H80). HLS podľa plánu servera: `volba` sa
/// nepoužije (zvuk dáva plán servera).
///
/// **H408 – bez servera S3** ([`UlohaS3::bez_servera`] – film a diel IPTV; X96 24. 12.: film cez HLS hral bez zvuku
/// a prehrávač neponúkal žiadnu voľbu zvuku): plán nie je, zvuk vyberá prehrávač sám. `volba` (s poradím jazykov
/// z nastavení krabičky) platí **aj pri HLS** – zvukové vydanie hlavného zoznamu podľa jazyka, `DEFAULT=YES`, poradia
/// ([`crate::hls::otvor`]), zvuk v segmentoch a v súbore podľa jazyka len zo stôp, ktoré prehrávač zahrá
/// ([`crate::volba_zvuku::obal_bez_planu`]). Čo sa vybralo, drží `volba` ([`crate::volba_zvuku::VolbaZvuku::vyber`]).
pub fn otvor_ulohu_so_zvukom(
    u: &UlohaS3,
    overenie: Option<Arc<dyn Overovac + Send + Sync>>,
    volby: VolbyVlakna,
    volby_hls: VolbyHls,
    volba: Option<Arc<crate::volba_zvuku::VolbaZvuku>>,
) -> Vysledok<OtvorenyPlan> {
    // H408: úloha sa môže otvárať znova s tou istou voľbou (poistka cesty zvuku H229) – stav predošlého otvorenia
    // preč, inak by kontajner s viacerými zvukovými stopami ostal druhý raz neobalený
    if let Some(v) = &volba {
        v.nove_otvorenie();
    }
    // H424: miestny súbor (LÝRA – Moje médiá: USB zariadenie, karta) – adresa `subor:<cesta>`, bez siete
    if let Some(cesta) = crate::subor::cesta_z_adresy(&u.adresa) {
        let kontajner: Arc<std::sync::OnceLock<&'static str>> = Arc::default();
        let pripona = crate::subor::pripona(&cesta);
        let otvaranie = crate::subor::otvor(cesta, volby, volba, kontajner.clone())?;
        return Ok(OtvorenyPlan {
            otvaranie,
            hls: false,
            ovladanie: None,
            prijimac: None,
            kontajner,
            bez_zdroja: Arc::default(),
            pripona,
        });
    }
    if u.hls {
        let st: Arc<dyn hls::Stahovac> = Arc::new(KlientHttp::novy(overenie));
        // H408: bez servera – voľba zvuku platí aj pri HLS (vydania zoznamu, stopy v segmentoch)
        let volba_hls = volba.filter(|_| u.bez_servera);
        let volby_hls = VolbyHls {
            // H75: rastúci zoznam prekladu S3 nie je živé vysielanie – chyba po opakovaniach ukončí prehrávanie
            zivy_bez_konca: false,
            trvanie_ns: volby_hls.trvanie_ns.or_else(|| {
                let posun = u.posun_prudu_ms.unwrap_or(0);
                u.dlzka_ms
                    .map(|d| d.saturating_sub(posun).min(i64::MAX as u64 / 1_000_000) as i64 * 1_000_000)
            }),
            volba_zvuku: volby_hls.volba_zvuku.clone().or_else(|| volba_hls.clone()),
            ..volby_hls
        };
        let a = u.adresa.clone();
        let otvaranie = Otvaranie::spusti(
            move || {
                let k = Box::new(hls::otvor(st, &a, volby_hls)?) as Box<dyn Kontajner>;
                Ok(match &volba_hls {
                    Some(v) => crate::volba_zvuku::obal_bez_planu(k, v),
                    None => k,
                })
            },
            volby,
        )?;
        return Ok(OtvorenyPlan {
            otvaranie,
            hls: true,
            ovladanie: None,
            prijimac: None,
            kontajner: Arc::default(),
            bez_zdroja: Arc::default(),
            pripona: pripona_adresy(&u.adresa),
        });
    }
    let otvarac = Arc::new(OtvaracHttp::novy(&u.adresa, overenie)?);
    // prvá požiadavka (dĺžka, značka verzie) – vo vlákne, ovládanie sa odovzdá cez kanál hneď po nej
    let (tx, rx) = sync_channel::<Ovladanie>(1);
    // H395: prvá odpoveď bez dĺžky (200 po kúskoch alebo do zatvorenia spojenia) – film hrá postupným čítaním
    let volby_rozsahu = VolbyRozsahu {
        cakanie_na_adresu: Duration::from_secs(60),
        bez_dlzky: true,
        ..VolbyRozsahu::default()
    };
    let kontajner_otvarania: Arc<std::sync::OnceLock<&'static str>> = Arc::default();
    let kont = kontajner_otvarania.clone();
    // H403: podpis prvých bajtov tela (len pri nerozpoznanom kontajneri do FILM_CHYBA) – čo server naozaj poslal
    let zaciatok_otvarania: Arc<std::sync::OnceLock<String>> = Arc::default();
    let zac = zaciatok_otvarania.clone();
    let bez_zdroja: Arc<std::sync::OnceLock<(String, String)>> = Arc::default();
    let bez = bez_zdroja.clone();
    let bez_servera = u.bez_servera;
    let vybrany = u
        .popis
        .zvuk
        .iter()
        .find(|s| s.vybrana)
        .and_then(|s| Some((s.id.parse::<u32>().ok()?, s.jazyk.clone(), s.kodek.clone())));
    let otvaranie = Otvaranie::spusti(
        move || match ZdrojRozsahu::otvor(otvarac, volby_rozsahu)? {
            Otvorenie::Rozsah(z) => {
                let ovl = z.ovladanie();
                let _ = tx.send(ovl.clone());
                // H169: kontajner z prvých bajtov (blok je už v pamäti zdroja) – pre hlásenie pomalého otvárania.
                // H406: 1024 B (ako `kontajner::otvor`) – MPEG-TS sa rozpozná až z viacerých paketov po 188 B, zo 64 B
                // nie; do denníka z nich ide aj tak len hrubý druh a 8 B ([`podpis_zaciatku`])
                let mut d = [0u8; 1024];
                match orchidea_media::ZdrojBajtov::citaj_na(&z, 0, &mut d) {
                    Ok(n) => {
                        let _ = kont.set(kontajner::rozpoznaj(&d[..n]).map_or("?", |f| f.meno()));
                        let _ = zac.set(podpis_zaciatku(&d[..n]));
                    }
                    Err(e) => {
                        let _ = zac.set(format!("druh=chyba_citania ({e})"));
                    }
                }
                // H381: server `Range` nevie a kontajner potreboval koniec súboru (MP4 s `moov` na konci) – jasná chyba;
                // H395: server neposlal ani dĺžku – súbor sa nedá prehrať bez stiahnutia celého (to sa nerobí)
                let k = kontajner::otvor(z, Limity::default()).map_err(|e| {
                    let meno = kont.get().copied().unwrap_or("?");
                    let t = e.to_string();
                    let skok = t.contains(NEDOVOLUJE_PRETACANIE) || t.contains(NEZNAMA_DLZKA_CHYBA);
                    if meno == "?" {
                        // H403: telo nie je známy kontajner (stránka chyby, zoznam HLS, AVI …) – nie „index na konci“
                        Chyba::Chybajuce(format!(
                            "{NEZNAMY_KONTAJNER} ({} dlzka={}) – {e}",
                            zac.get().map(String::as_str).unwrap_or("druh=? zaciatok=-"),
                            if ovl.dlzka_znama() { "ano" } else { "nie" }
                        ))
                    } else if !ovl.dlzka_znama() && skok {
                        Chyba::Chybajuce(format!(
                            "{BEZ_DLZKY_A_PRETACANIA} (kontajner {meno}, index na konci súboru)"
                        ))
                    } else if ovl.bez_pretacania() {
                        Chyba::Chybajuce(format!(
                            "zdroj bez Range a index na konci súboru (kontajner {meno}) – {e}"
                        ))
                    } else {
                        e
                    }
                })?;
                Ok(match &volba {
                    // H408: bez servera plán nie je (úloha stopu neoznačila) – stopa podľa jazykov krabičky, len
                    // z hrateľných
                    Some(v) if bez_servera && vybrany.is_none() => crate::volba_zvuku::obal_bez_planu(k, v),
                    Some(v) => {
                        let stopa = match &vybrany {
                            Some((p, j, kodek)) => index_zvuku_ulohy(k.stopy(), *p, j.as_deref())
                                .or_else(|| zalozny_zvuk(k.stopy(), kodek.as_deref())),
                            None => zalozny_zvuk(k.stopy(), None),
                        };
                        crate::volba_zvuku::obal_so_stopou(k, v, stopa)
                    }
                    None => k,
                })
            }
            // H381: 200 so známou dĺžkou už hrá ([`CitanieOdPozicie`]); H395: aj bez dĺžky (`bez_dlzky`) – sem už len
            // nečakaná odpoveď (riadok FILM_ZDROJ z jej opisu)
            Otvorenie::BezRozsahu(o) => {
                let _ = bez.set((
                    crate::rozsah::opis_odpovede(&o),
                    crate::rozsah::polia_odpovede(o.typ_obsahu.as_deref(), o.presmerovane),
                ));
                Err(Chyba::Chybajuce(format!(
                    "S3: priamy prúd bez dĺžky súboru a bez čítania od pozície (stav {}, accept_ranges={})",
                    o.stav,
                    o.prijima_rozsahy.as_deref().unwrap_or("-")
                )))
            }
        },
        volby,
    )?;
    Ok(OtvorenyPlan {
        otvaranie,
        hls: false,
        ovladanie: None,
        prijimac: Some(rx),
        kontajner: kontajner_otvarania,
        bez_zdroja,
        pripona: pripona_adresy(&u.adresa),
    })
}

/// **H424:** úloha prehrávača pre miestny súbor `cesta` so všetkým predvoleným (skúšky).
#[cfg(test)]
pub(crate) fn skusobna_uloha_suboru(cesta: &std::path::Path) -> UlohaS3 {
    UlohaS3 {
        adresa: crate::subor::adresa_suboru(cesta).expect("absolútna cesta"),
        hls: false,
        dlzka_ms: None,
        pokracovat_ms: None,
        posun_prudu_ms: None,
        useky: Vec::new(),
        dalsi_diel: false,
        popis: PopisUlohy::default(),
        velkost_titulkov: 1,
        inteligentne_titulky: true,
        dalsi_automaticky: true,
        pozeras_este: false,
        predosly_diel: false,
        adresa_suboru: None,
        bez_servera: true,
        vyber: VyberBezServera::default(),
    }
}

// ------------------------------------------------------------------ H406: filmy a diely IPTV (Xtream VOD) – HLS

/// **H406:** začiatok textu chyby, keď telo priameho prúdu nie je známy kontajner (za ním v zátvorke
/// [`podpis_zaciatku`] – `druh=… zaciatok=…`). Podľa neho hostiteľ rozhodne o pokuse navyše ([`poistka_vod`]).
pub const NEZNAMY_KONTAJNER: &str = "server neposlal film v známom kontajneri";

/// **H406:** prípona poslednej časti cesty adresy (bez query a fragmentu, RFC 3986 §3.3), malými písmenami, bez bodky;
/// len 1 až 8 písmen a číslic (`mp4`, `mkv`, `m3u8`) – iný text `None`. Do denníka smie (nič o človeku nepovie).
pub fn pripona_adresy(adresa: &str) -> Option<String> {
    let (_, meno) = posledna_cast(adresa)?;
    let (zaklad, p) = meno.rsplit_once('.')?;
    (!zaklad.is_empty() && (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| p.to_ascii_lowercase())
}

/// **H406:** adresa je podľa prípony zoznam HLS (`.m3u8`, `.m3u` – RFC 8216 §4) – film a diel IPTV sa potom otvorí ako
/// HLS hneď, bez pokusu o priamy prúd.
pub fn je_adresa_hls(adresa: &str) -> bool {
    matches!(pripona_adresy(adresa).as_deref(), Some("m3u8" | "m3u"))
}

/// **H406:** tá istá adresa s inou príponou poslednej časti cesty (`/movie/…/42.mkv?x` → `/movie/…/42.m3u8?x`); časť
/// bez prípony ju dostane. Query a fragment ostanú. Adresa bez cesty → `None`.
pub fn adresa_s_priponou(adresa: &str, pripona: &str) -> Option<String> {
    let a = adresa.trim();
    let (koniec_cesty, meno) = posledna_cast(a)?;
    let zaklad = match meno.rsplit_once('.') {
        Some((z, _)) if !z.is_empty() => z,
        _ => meno,
    };
    let zac_mena = koniec_cesty - meno.len();
    Some(format!("{}{zaklad}.{pripona}{}", &a[..zac_mena], &a[koniec_cesty..]))
}

/// Koniec cesty (index pred `?`/`#`) a posledná neprázdna časť cesty za `/` (za autoritou `//…`).
fn posledna_cast(a: &str) -> Option<(usize, &str)> {
    let koniec = a.find(['?', '#']).unwrap_or(a.len());
    let cesta = &a[..koniec];
    let zac = cesta.find("://").map_or(0, |i| i + 3);
    let lomka = zac + cesta[zac..].find('/')?;
    let posledna = lomka + cesta[lomka..].rfind('/')?;
    let meno = &cesta[posledna + 1..];
    (!meno.is_empty()).then_some((koniec, meno))
}

/// **H406:** pokus navyše pri filme alebo dieli IPTV, ktorého priamy prúd skončil nerozpoznaným kontajnerom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PokusVod {
    /// telo bolo zoznam HLS (`#EXTM3U`, aj po BOM a medzerách) – tá istá adresa ako HLS
    ObsahHls,
    /// telo bolo niečo iné (prázdne, krátka stránka, JSON …) – tá istá adresa s príponou `.m3u8` ako HLS
    PriponaM3u8,
}

impl PokusVod {
    /// Slovo do denníka (`pokus=obsah_hls|pripona_m3u8`).
    pub fn slovo(self) -> &'static str {
        match self {
            PokusVod::ObsahHls => "obsah_hls",
            PokusVod::PriponaM3u8 => "pripona_m3u8",
        }
    }

    /// Úloha podľa zapamätanej cesty zdroja (H406 – úspešný pokus platí pre ďalšie filmy zdroja do konca behu).
    pub fn uplatni(self, u: &UlohaS3) -> Option<UlohaS3> {
        let mut n = u.clone();
        n.hls = true;
        if self == PokusVod::PriponaM3u8 {
            n.adresa = adresa_s_priponou(&u.adresa, "m3u8")?;
        }
        Some(n)
    }
}

/// **H406 – poistka filmu IPTV (Xtream VOD):** priamy prúd bez servera S3 skončil textom chyby [`NEZNAMY_KONTAJNER`]
/// (X96 24. 12.: `kontajner=?` po 0,6 s, živé stanice toho poskytovateľa sú len HLS). Telo `druh=hls` → tá istá
/// adresa ako HLS ([`PokusVod::ObsahHls`]); inak tá istá adresa s príponou `.m3u8` ako HLS
/// ([`PokusVod::PriponaM3u8`]). Úloha HLS, úloha servera S3 a iná chyba → `None`. Volajúci (hostiteľ) skúsi **najviac
/// jeden** pokus na film – druhý beh je HLS, takže by poistka aj tak nič nevrátila (žiadne opakovanie dookola).
pub fn poistka_vod(u: &UlohaS3, chyba: &str) -> Option<(UlohaS3, PokusVod)> {
    if u.hls || !u.bez_servera {
        return None;
    }
    let za = chyba.split_once(NEZNAMY_KONTAJNER)?.1;
    let druh =
        za.split_ascii_whitespace().next().and_then(|w| w.trim_start_matches('(').strip_prefix("druh="));
    let pokus = if druh == Some("hls") { PokusVod::ObsahHls } else { PokusVod::PriponaM3u8 };
    let n = pokus.uplatni(u)?;
    (pokus == PokusVod::ObsahHls || n.adresa != u.adresa).then_some((n, pokus))
}

/// **H413:** čo hostiteľ po filme IPTV urobí so zapamätanou cestou servera zdroja (vlákno IPTV ju drží do konca behu).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ZmenaCestyVod {
    /// pokus navyše prehral – ďalšie filmy servera rovno touto cestou
    Zapamataj(PokusVod),
    /// zapamätaná cesta zlyhala – zabudnúť (ďalší film znova priamo, s poistkou [`poistka_vod`])
    Zabudni,
}

/// **H413:** prvý beh filmu IPTV – so zapamätanou cestou servera (H406), keď sa na priamu úlohu `priama` dá
/// uplatniť (nie HLS, bez servera S3, adresa s cestou); inak priama úloha. Vráti úlohu behu a cestu, ktorá naň
/// naozaj išla (`None` = priamo) – podľa nej sa po neúspechu rozhodne o spätnej ceste ([`spatna_cesta_vod`]).
pub fn prva_uloha_vod(priama: &UlohaS3, zapamatana: Option<PokusVod>) -> (UlohaS3, Option<PokusVod>) {
    match zapamatana {
        Some(c) if !priama.hls && priama.bez_servera => match c.uplatni(priama) {
            Some(u) => (u, Some(c)),
            None => (priama.clone(), None),
        },
        _ => (priama.clone(), None),
    }
}

/// **H413 – spätná cesta zapamätanej poistky (kontrola Fable 24. 12., nález 3):** beh zapamätanou cestou `cesta`
/// skončil pred prvou snímkou chybou `chyba` (poskytovateľ zmenil správanie, zoznam `.m3u8` už nemá …). Vráti priamu
/// úlohu `priama` na **jeden** pokus navyše; volajúci potom cestu zabudne ([`ZmenaCestyVod::Zabudni`]) – či priamy beh
/// hral, či nie. Priamy beh už poistku neskúša (najviac dva behy na film, žiadne opakovanie dookola). Beh bez
/// zapamätanej cesty (`cesta` = `None`), prázdna chyba (zastavené používateľom) alebo úloha, na ktorú sa cesta
/// neuplatní → `None`.
pub fn spatna_cesta_vod(priama: &UlohaS3, cesta: Option<PokusVod>, chyba: &str) -> Option<UlohaS3> {
    let c = cesta?;
    if chyba.trim().is_empty() || priama.hls || !priama.bez_servera {
        return None;
    }
    c.uplatni(priama)?;
    Some(priama.clone())
}

// ------------------------------------------------------------------ úloha pre samostatný proces prehrávača

/// Najdlhší riadok úlohy (B).
const NAJVIAC_RIADOK: u64 = 16 << 10;
/// Najviac riadkov úlohy.
const NAJVIAC_RIADKOV: usize = 256;

/// **Úloha prehrávania S3 pre samostatný proces prehrávača** (`klic --prehraj`, R400): podpísaná adresa ide
/// **štandardným vstupom**, nikdy v argumentoch príkazového riadka (`/proc/<pid>/cmdline` vidí každý proces) ani do
/// záznamu. Prehrávač dostane len to, čo na prehrávanie potrebuje – žiadne tokeny ani identifikátory položky
/// (hlásenie priebehu so serverom robí proces, ktorý má `lyra_s3::Klient`).
///
/// Riadky (UTF-8, koniec `\n`):
/// ```text
/// S3_ULOHA verzia=1 hls=<0|1> dlzka_ms=<n|-> pokracovat_ms=<n|-> posun_prudu_ms=<n|-> dalsi=<0|1>
/// S3_VELKOST_TITULKOV <0|1|2>                                                     (nepovinné, predvolené 1)
/// S3_INTELIGENTNE_TITULKY 0                                       (nepovinné, H193 – bez neho zapnuté)
/// S3_DALSI_AUTO 0                                                 (nepovinné, H215 – bez neho ďalší diel sám)
/// S3_USEK druh=<intro|recap|credits|preview|commercial|…> od_ms=<n> do_ms=<n|->      (0 až 64-krát)
/// S3_NAZOV nazov=<text> podnazov=<text|->                                         (nepovinné, pre OSD)
/// S3_ZVUK index=<n> jazyk=<text|-> nazov=<text|-> kodek=<text|-> kanaly=<n|-> znaky=<…|->   (0 až 32-krát)
/// S3_TITULKY id=<id> jazyk=<text|-> nazov=<text|-> kodek=<text|-> znaky=<…|->       (0 až 32-krát)
/// S3_ADRESA <úplná podpísaná adresa>
/// S3_SUBOR <podpísaná adresa pôvodného súboru>                     (nepovinné, H223 – len HLS)
/// S3_BEZ_SERVERA 1                                                (nepovinné, H406 – IPTV a doplnky)
/// S3_PORADIE_JAZYKOV jazyky=<cs,sk,en,povodny>                    (nepovinné, H408 – zvuk bez servera)
/// S3_KVALITA_4K 1                                                 (nepovinné, H408 – variant HLS do 4K)
/// S3_PREDOSLY 1                                                   (nepovinné, H478 – predchádzajúci diel)
/// S3_KONIEC
/// ```
/// Za úlohou ide na ten istý vstup bežné ovládanie (`PAUZA`, `POSUN <s>`, `STOP` …), pri obnove adresy
/// [`riadok_adresy`] a súbor vybraných titulkov [`zapis_titulky`]. Prehrávač hlási na štandardný výstup len čísla: [`riadok_priebehu`],
/// [`riadok_novej_adresy`], [`riadok_zmeny`] (iná stopa zvuku alebo titulkov), [`RIADOK_DALSI`] a [`RIADOK_PREDOSLY`].
///
/// Texty (`<text>`) sú zakódované ako v odkaze (RFC 3986 §2.1, [`orchidea_media::odkaz::zakoduj`]); `-` = nie je.
/// `znaky`: `v` vybraná, `k` komentár, `s` titulky pre nepočujúcich (SDH), `n` vynútené, `u` (H223) vložené textové
/// titulky, ktoré server dá aj súborom.
#[derive(Clone, PartialEq)]
pub struct UlohaS3 {
    /// úplná podpísaná adresa (priamy prúd alebo hlavný zoznam HLS) – nikdy do výpisu
    pub adresa: String,
    pub hls: bool,
    pub dlzka_ms: Option<u64>,
    pub pokracovat_ms: Option<u64>,
    pub posun_prudu_ms: Option<u64>,
    pub useky: Vec<Usek>,
    /// plán má ďalší diel (jeho identifikátor ostáva u hostiteľa)
    pub dalsi_diel: bool,
    /// názov a stopy pre OSD (C) – stopy z plánu, názov doplní hostiteľ
    pub popis: PopisUlohy,
    /// veľkosť titulkov z nastavení S3: 0 malé, 1 stredné (predvolené), 2 veľké – poradie
    /// `orchidea_tv::s3::VelkostTitulkov::VSETKY`; vyplní hostiteľ (R445)
    pub velkost_titulkov: u8,
    /// **H193:** inteligentný výber titulkov (nastavenia, predvolený) – prehrávač po zmene zvuku hneď prepne titulky
    /// (cudzí zvuk → plné CZ/SK, domáci → len vynútené); `false` = titulky ostávajú, ako ich vlastník zvolil
    pub inteligentne_titulky: bool,
    /// **H215 (Seriály: Inteligentne – predvolené):** ďalší diel sám po odpočte 10 s na konci dielu (OSD) alebo pri
    /// konci prúdu v odpočte; `false` = len tlačidlom Ďalší diel
    pub dalsi_automaticky: bool,
    /// **H222 (Seriály: Inteligentne):** namiesto odpočtu otázka „Pozeráš ešte?“ – 5. diel za sebou bez klávesu
    /// (počítadlo drží hostiteľ); kláves počas dielu ju zruší. Riadok `S3_OTAZKA 1` len pri `true`.
    pub pozeras_este: bool,
    /// **H478:** hostiteľ pozná predchádzajúci diel (z detailu seriálu v pamäti krabičky, bez novej požiadavky na
    /// server) – OSD ukáže „Predchádzajúci diel“, voľba → [`RIADOK_PREDOSLY`]. Riadok `S3_PREDOSLY 1` len pri `true`
    /// (starý prehrávač ho preskočí).
    pub predosly_diel: bool,
    /// **H223:** plán HLS – podpísaná adresa **pôvodného súboru** (`download_url` plánu, čítanie po rozsahoch):
    /// vložené titulky z neho číta prehrávač sám ([`crate::titulky_suboru`]), nie server. Riadok `S3_SUBOR`; ako
    /// `adresa` nikdy do výpisu.
    pub adresa_suboru: Option<String>,
    /// **H406:** prehrávanie **bez servera S3** (film a diel IPTV, prúd doplnku) – nový plán od cieľa nikto nedá, takže
    /// nevydarený posun HLS sa skúsi ešte raz v tom istom prúde (nie `S3_NOVA_ADRESA` a čakanie). Riadok
    /// `S3_BEZ_SERVERA 1` len pri `true` (starý prehrávač ho preskočí).
    pub bez_servera: bool,
    /// **H408:** čo si prehrávač bez servera vyberá sám – poradie jazykov zvuku a strop kvality obrazu (riadky
    /// `S3_PORADIE_JAZYKOV`, `S3_KVALITA_4K`; starý prehrávač ich preskočí). Pri pláne servera S3 sa nepoužije.
    pub vyber: VyberBezServera,
}

/// **H408 – voľby výberu pri prehrávaní bez servera S3** (film a diel IPTV, prúd doplnku): server plán nedáva, zvuk
/// a variant HLS vyberá prehrávač sám podľa nastavení krabičky (vyplní hostiteľ).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VyberBezServera {
    /// poradie jazykov zvuku z nastavení Domova ako pri živej stanici (H83; `povodny` = predvolené vydanie alebo
    /// stopa); prázdne = predvolené cs → sk → en → pôvodný
    pub poradie_jazykov: Vec<String>,
    /// voľba IPTV „Kvalita filmov: 4K, ak je k dispozícii“ – variant HLS do 3840 × 2160, ak ho dekodér vie;
    /// `false` (predvolené) = najvyšší variant do Full HD 1920 × 1080
    pub kvalita_4k: bool,
}

/// Najviac stôp zvuku a titulkov v úlohe; dĺžka textu (znakov).
const NAJVIAC_STOP: usize = 32;
const NAJVIAC_ZNAKOV: usize = 200;

/// Čo OSD prehrávača ukáže a ponúkne: názov, podnázov (napr. „S1 E3 · Názov dielu“) a stopy plánu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PopisUlohy {
    pub nazov: Option<String>,
    pub podnazov: Option<String>,
    pub zvuk: Vec<StopaUlohy>,
    pub titulky: Vec<StopaUlohy>,
}

/// Stopa zvuku (`id` = index prúdu servera) alebo titulkov (`id` servera, napr. `emb_…`, `ext_…`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StopaUlohy {
    pub id: String,
    pub jazyk: Option<String>,
    pub nazov: Option<String>,
    /// kodek zvuku (`ac3`, `aac` …)
    pub kodek: Option<String>,
    pub kanaly: Option<u32>,
    /// práve vybraná (plán servera)
    pub vybrana: bool,
    /// zvuk: komentár
    pub komentar: bool,
    /// titulky pre nepočujúcich
    pub sdh: bool,
    /// titulky: vynútené
    pub vynutene: bool,
    /// **H223:** titulky: vložená textová stopa, ktorú server dá aj súborom (adresa v pláne) – pri HLS ju prehrávač
    /// číta z pôvodného súboru ([`UlohaS3::adresa_suboru`]), súbor servera je záloha (znak `u`)
    pub subor_servera: bool,
}

impl StopaUlohy {
    fn znaky(&self) -> String {
        let z: String = [
            (self.vybrana, 'v'),
            (self.komentar, 'k'),
            (self.sdh, 's'),
            (self.vynutene, 'n'),
            (self.subor_servera, 'u'),
        ]
        .iter()
        .filter(|(a, _)| *a)
        .map(|(_, c)| *c)
        .collect();
        if z.is_empty() { "-".into() } else { z }
    }
}

/// **H223:** textový formát titulkov servera (SubRip, ASS/SSA, WebVTT, MP4 `mov_text`) – taký prehrávač číta
/// z pôvodného súboru sám; obrazové (PGS, VobSub, DVB) a neznáme nie (server ich pri HLS vpáli).
pub fn textovy_format(f: Option<&str>) -> bool {
    f.is_some_and(|f| {
        matches!(
            f.to_ascii_lowercase().as_str(),
            "srt" | "subrip" | "webvtt" | "vtt" | "ass" | "ssa" | "text" | "mov_text" | "tx3g"
        )
    })
}

/// Id stopy, ktoré prejde riadkom `S3_ZMENA` (hostiteľ: bez medzier, najviac 120 B, nie adresa).
fn platne_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 120
        && !id.contains("://")
        && id.bytes().all(|b| b.is_ascii_graphic() && b != b'=')
}

pub(crate) fn orez_text(t: &str) -> Option<String> {
    let t: String = t.trim().chars().filter(|c| !c.is_control()).take(NAJVIAC_ZNAKOV).collect();
    (!t.is_empty()).then_some(t)
}

fn text_do_riadku(t: &Option<String>) -> String {
    t.as_deref().map_or_else(|| "-".to_string(), orchidea_media::odkaz::zakoduj)
}

/// Opak [`orchidea_media::odkaz::zakoduj`] na bajty (neplatné `%` ostanú).
pub(crate) fn odkoduj_bajty(t: &str) -> Vec<u8> {
    let b = t.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        match (b[i], b.get(i + 1).and_then(|&c| hex(c)), b.get(i + 2).and_then(|&c| hex(c))) {
            (b'%', Some(h), Some(l)) => {
                v.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, _, _) => {
                v.push(c);
                i += 1;
            }
        }
    }
    v
}

/// Text riadku úlohy (`-` = nie je; neplatné UTF-8 sa nahradí, riadiace znaky preč, najviac 200 znakov).
fn odkoduj(t: &str) -> Option<String> {
    if t == "-" {
        return None;
    }
    orez_text(&String::from_utf8_lossy(&odkoduj_bajty(t)))
}

impl PopisUlohy {
    /// Stopy z plánu (zvuk len s indexom prúdu, titulky len s platným id), bez adries.
    pub fn z_planu(plan: &Plan) -> PopisUlohy {
        let text = |t: &Option<String>| t.as_deref().and_then(orez_text);
        PopisUlohy {
            nazov: None,
            podnazov: None,
            // nehrateľné stopy vynechá (ako OSD C), vybraný zvuk = zdrojový prúd plánu
            zvuk: plan
                .moznosti_zvuku
                .iter()
                .filter(|m| m.hratelnost != lyra_s3::Hratelnost::Nie)
                .filter_map(|m| {
                    Some(StopaUlohy {
                        id: m.prud?.to_string(),
                        jazyk: text(&m.jazyk),
                        nazov: text(&m.nazov),
                        kodek: text(&m.kodek),
                        kanaly: m.kanaly,
                        vybrana: m.prud.is_some()
                            && m.prud == plan.zvuk.as_ref().and_then(|z| z.zdrojovy_prud),
                        komentar: m.komentar,
                        ..StopaUlohy::default()
                    })
                })
                .take(NAJVIAC_STOP)
                .collect(),
            // HLS: vložené obrazové PGS zo zoznamu servera preč (server by ich napaľoval). **H193:** priamy prúd – stopa
            // ostáva so značkami servera (vynútené, SDH, jazyk) a prehrávač ju číta z kontajnera (`emb_…_<index>`)
            titulky: plan
                .titulky
                .iter()
                .filter(|t| platne_id(&t.id))
                .filter(|t| {
                    !(plan.je_hls()
                        && t.dorucenie == lyra_s3::DorucenieTitulkov::Vlozene
                        && t.format.as_deref().is_some_and(|f| f.eq_ignore_ascii_case("pgs")))
                })
                .map(|t| StopaUlohy {
                    id: t.id.clone(),
                    jazyk: text(&t.jazyk),
                    nazov: text(&t.nazov),
                    // H223: formát titulkov servera (`subrip`, `ass`, `webvtt`, `mov_text`, `pgs` …)
                    kodek: text(&t.format),
                    vybrana: t.vybrane,
                    sdh: t.sdh,
                    vynutene: t.vynutene,
                    subor_servera: t.dorucenie == lyra_s3::DorucenieTitulkov::Vlozene
                        && t.url.is_some()
                        && textovy_format(t.format.as_deref()),
                    ..StopaUlohy::default()
                })
                .take(NAJVIAC_STOP)
                .collect(),
        }
    }

    fn zapis(&self, w: &mut dyn std::io::Write) -> std::io::Result<()> {
        if self.nazov.is_some() || self.podnazov.is_some() {
            writeln!(
                w,
                "S3_NAZOV nazov={} podnazov={}",
                text_do_riadku(&self.nazov),
                text_do_riadku(&self.podnazov)
            )?;
        }
        for s in self.zvuk.iter().filter(|s| platne_id(&s.id)).take(NAJVIAC_STOP) {
            writeln!(
                w,
                "S3_ZVUK index={} jazyk={} nazov={} kodek={} kanaly={} znaky={}",
                s.id,
                text_do_riadku(&s.jazyk),
                text_do_riadku(&s.nazov),
                text_do_riadku(&s.kodek),
                cislo_alebo_pomlcka(s.kanaly.map(u64::from)),
                s.znaky()
            )?;
        }
        for s in self.titulky.iter().filter(|s| platne_id(&s.id)).take(NAJVIAC_STOP) {
            writeln!(
                w,
                "S3_TITULKY id={} jazyk={} nazov={} kodek={} znaky={}",
                s.id,
                text_do_riadku(&s.jazyk),
                text_do_riadku(&s.nazov),
                text_do_riadku(&s.kodek),
                s.znaky()
            )?;
        }
        Ok(())
    }

    /// Spracuje riadok popisu; `false` = nie je to riadok popisu.
    fn citaj_riadok(&mut self, slovo: &str, p: &[(&str, &str)]) -> Vysledok<bool> {
        let stopa = |kluc: &str| -> Vysledok<StopaUlohy> {
            let id = pole(p, kluc).filter(|i| platne_id(i));
            let id = id.ok_or_else(|| Chyba::PoskodeneData(format!("úloha S3: stopa bez {kluc}")))?;
            let znaky = pole(p, "znaky").unwrap_or("-");
            Ok(StopaUlohy {
                id: id.to_string(),
                jazyk: pole(p, "jazyk").and_then(odkoduj),
                nazov: pole(p, "nazov").and_then(odkoduj),
                kodek: pole(p, "kodek").and_then(odkoduj),
                kanaly: volitelne(p, "kanaly")?.and_then(|k| u32::try_from(k).ok()),
                vybrana: znaky.contains('v'),
                komentar: znaky.contains('k'),
                sdh: znaky.contains('s'),
                vynutene: znaky.contains('n'),
                subor_servera: znaky.contains('u'),
            })
        };
        match slovo {
            "S3_NAZOV" => {
                self.nazov = pole(p, "nazov").and_then(odkoduj);
                self.podnazov = pole(p, "podnazov").and_then(odkoduj);
            }
            "S3_ZVUK" if self.zvuk.len() < NAJVIAC_STOP => {
                let s = stopa("index")?;
                if s.id.parse::<u32>().is_err() {
                    return Err(Chyba::PoskodeneData("úloha S3: index zvuku nie je číslo".into()));
                }
                self.zvuk.push(s);
            }
            "S3_TITULKY" if self.titulky.len() < NAJVIAC_STOP => self.titulky.push(stopa("id")?),
            "S3_ZVUK" | "S3_TITULKY" => {}
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// Riadok prehrávača pre hostiteľa: iná stopa zvuku (`index` prúdu) alebo titulkov (`id`) od polohy `poloha_ms`
/// – hostiteľ vypýta nový plán a pošle `S3_ADRESA` (R439). `None` = predvolený zvuk / titulky vypnuté.
pub fn riadok_zmeny(poloha_ms: u64, zvuk: Option<u32>, titulky: Option<&str>) -> String {
    let titulky = titulky.filter(|t| platne_id(t)).unwrap_or("-");
    format!(
        "S3_ZMENA poloha_ms={poloha_ms} zvuk={} titulky={titulky}",
        zvuk.map_or("-".to_string(), |z| z.to_string())
    )
}

/// **H168:** ako [`riadok_zmeny`]; `v_prehravaci` = zvukovú stopu už prepol prehrávač sám (priamy prúd, stopa
/// v kontajneri) – hostiteľ pre zvuk nový plán nežiada (pole `prehravac=1`).
pub fn riadok_zmeny_v(
    poloha_ms: u64,
    zvuk: Option<u32>,
    titulky: Option<&str>,
    v_prehravaci: bool,
) -> String {
    let r = riadok_zmeny(poloha_ms, zvuk, titulky);
    if v_prehravaci { format!("{r} prehravac=1") } else { r }
}

/// **H168:** index zvukovej stopy kontajnera pre zvukový prúd servera `prud` (jazyk `jazyk` zo servera). Index
/// prúdu servera je poradie stopy v súbore (Matroska `TrackEntry`, MP4 `trak` – ako ffprobe), preto najprv ten istý
/// index – ak je to zvuková stopa a jazyk nesedí len vtedy, keď ho majú oba (639-1 aj 639-2, [`crate::volba_zvuku::zakladny_jazyk`]);
/// inak jediná zvuková stopa toho jazyka. Nič iné (radšej ostane doterajšia stopa).
pub fn index_zvuku_ulohy(stopy: &[orchidea_media::Stopa], prud: u32, jazyk: Option<&str>) -> Option<usize> {
    let zvukove: Vec<(usize, orchidea_media::Stopa)> = stopy
        .iter()
        .enumerate()
        .filter(|(_, s)| s.druh == orchidea_media::stopa::DruhStopy::Zvuk)
        .map(|(i, s)| (i, s.clone()))
        .collect();
    vydanie_pre_prud(&zvukove, prud, jazyk).map(|i| zvukove[i].0)
}

/// **H168 (kontrola H178 d5):** zvuková stopa, keď stopu servera nevedno určiť ([`index_zvuku_ulohy`] = `None`):
/// stopa s kodekom zvuku plánu (`kodek` – meno ako ffprobe), inak predvolená stopa súboru, ak ju prehrávač dekóduje,
/// inak prvá, ktorú dekóduje ([`crate::volba_zvuku::dekodovatelny_zvuk`]); nič = predvolená stopa súboru (ako jadro
/// pred H168). Nie poradie jazykov – prvá česká stopa môže byť DTS (bez zvuku).
pub fn zalozny_zvuk(stopy: &[orchidea_media::Stopa], kodek: Option<&str>) -> Option<usize> {
    use orchidea_media::Kodek as K;
    let zvukove: Vec<usize> =
        (0..stopy.len()).filter(|&i| stopy[i].druh == orchidea_media::stopa::DruhStopy::Zvuk).collect();
    let sedi_kodek = |k: &K| match kodek.map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        Some("aac") => matches!(k, K::Aac | K::AacLatm),
        Some("ac3") => *k == K::Ac3,
        Some("eac3") => *k == K::Eac3,
        Some("dts") => *k == K::Dts,
        Some("truehd") => *k == K::TrueHd,
        Some("flac") => *k == K::Flac,
        Some("opus") => *k == K::Opus,
        Some("mp3") => *k == K::MpegAudio { vrstva: 3 },
        Some("mp2") => *k == K::MpegAudio { vrstva: 2 },
        Some("vorbis") => *k == K::Vorbis,
        Some(t) if t.starts_with("pcm") => matches!(k, K::Pcm(_)),
        _ => false,
    };
    let dekoduje = |i: &usize| crate::volba_zvuku::dekodovatelny_zvuk(&stopy[*i].kodek);
    zvukove
        .iter()
        .copied()
        .find(|&i| sedi_kodek(&stopy[i].kodek))
        .or_else(|| zvukove.iter().copied().filter(dekoduje).find(|&i| stopy[i].predvolena))
        .or_else(|| zvukove.iter().copied().find(dekoduje))
        .or_else(|| zvukove.iter().copied().find(|&i| stopy[i].predvolena))
}

/// **H168:** poradie vydania (v zozname `stopy` = (index v kontajneri, stopa) zo
/// [`crate::volba_zvuku::VolbaZvuku::stopy_kontajnera`]) pre zvukový prúd servera – pravidlo [`index_zvuku_ulohy`].
pub fn vydanie_pre_prud(
    stopy: &[(usize, orchidea_media::Stopa)],
    prud: u32,
    jazyk: Option<&str>,
) -> Option<usize> {
    let jazyk_z = |t: Option<&str>| {
        t.map(crate::volba_zvuku::zakladny_jazyk).filter(|j| !j.is_empty() && j != "und" && j != "mul")
    };
    let chceny = jazyk_z(jazyk);
    let sedi = |s: &orchidea_media::Stopa| match (&chceny, jazyk_z(s.jazyk.as_deref())) {
        (Some(a), Some(b)) => *a == b,
        _ => true,
    };
    if let Some(i) = stopy.iter().position(|(k, s)| *k == prud as usize && sedi(s)) {
        return Some(i);
    }
    let chceny = chceny?;
    let mut rovnake =
        stopy.iter().enumerate().filter(|(_, (_, s))| jazyk_z(s.jazyk.as_deref()).as_ref() == Some(&chceny));
    let prva = rovnake.next()?.0;
    rovnake.next().is_none().then_some(prva)
}

/// Najviac bajtov súboru titulkov na vstupe prehrávača (bežné SRT a WebVTT majú desiatky až stovky KiB).
pub const NAJVIAC_TITULKOV: usize = 8 << 20;

/// Súbor titulkov pre prehrávač (R446): hostiteľ ho stiahne z podpísanej adresy plánu (adresa ostáva u neho)
/// a pošle na štandardný vstup prehrávača riadok `S3_TITULKY_SUBOR id=<id> dlzka=<n>` a hneď za ním presne
/// `n` bajtov súboru (WebVTT, SRT alebo ASS/SSA, ako ich dal server). Prehrávač ich zobrazí, len ak je stopa
/// `id` práve vybraná v OSD; vypnutie titulkov rieši prehrávač sám.
pub fn zapis_titulky(w: &mut dyn std::io::Write, id: &str, bajty: &[u8]) -> std::io::Result<()> {
    if !platne_id(id) || bajty.len() > NAJVIAC_TITULKOV {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "titulky S3: zlé id alebo priveľký súbor",
        ));
    }
    writeln!(w, "S3_TITULKY_SUBOR id={id} dlzka={}", bajty.len())?;
    w.write_all(bajty)?;
    w.flush()
}

/// Hlavička súboru titulkov ([`zapis_titulky`]): (id, dĺžka). Neplatné id alebo dĺžka nad
/// [`NAJVIAC_TITULKOV`] = `None` (bajty za takým riadkom treba preskočiť, ak je dĺžka známa).
pub fn titulky_z_riadku(r: &str) -> Option<(String, usize)> {
    if r.split_ascii_whitespace().next() != Some("S3_TITULKY_SUBOR") {
        return None;
    }
    let p = polia(r);
    let id = pole(&p, "id").filter(|i| platne_id(i))?;
    let dlzka = pole(&p, "dlzka")?.parse::<usize>().ok().filter(|n| *n <= NAJVIAC_TITULKOV)?;
    Some((id.to_string(), dlzka))
}

/// Riadok prehrávača pre hostiteľa: prehrať ďalší diel (hostiteľ spustí nový proces prehrávača).
pub const RIADOK_DALSI: &str = "S3_DALSI";
/// **H478:** riadok prehrávača pre hostiteľa: prehrať predchádzajúci diel (ako [`RIADOK_DALSI`]).
pub const RIADOK_PREDOSLY: &str = "S3_PREDOSLY";

impl std::fmt::Debug for UlohaS3 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "UlohaS3({}, dĺžka {:?} ms, pokračovať {:?} ms, posun prúdu {:?} ms, {} úsekov, ďalší diel {}, \
             {} stôp zvuku, {} titulkov{}{})",
            if self.hls { "HLS" } else { "priamo" },
            self.dlzka_ms,
            self.pokracovat_ms,
            self.posun_prudu_ms,
            self.useky.len(),
            self.dalsi_diel,
            self.popis.zvuk.len(),
            self.popis.titulky.len(),
            if self.adresa_suboru.is_some() { ", pôvodný súbor" } else { "" },
            match (self.bez_servera, self.vyber.kvalita_4k) {
                (true, true) => ", bez servera, do 4K",
                (true, false) => ", bez servera",
                (false, _) => "",
            }
        )
    }
}

fn cislo_alebo_pomlcka(v: Option<u64>) -> String {
    v.map_or_else(|| "-".to_string(), |v| v.to_string())
}

/// Polia `meno=hodnota` riadku za kľúčovým slovom.
pub(crate) fn polia(r: &str) -> Vec<(&str, &str)> {
    r.split_ascii_whitespace().skip(1).filter_map(|p| p.split_once('=')).collect()
}

pub(crate) fn pole<'a>(p: &[(&'a str, &'a str)], meno: &str) -> Option<&'a str> {
    p.iter().find(|(k, _)| *k == meno).map(|(_, v)| *v)
}

fn volitelne(p: &[(&str, &str)], meno: &str) -> Vysledok<Option<u64>> {
    match pole(p, meno) {
        None | Some("-") => Ok(None),
        Some(v) => {
            v.parse().map(Some).map_err(|_| Chyba::PoskodeneData(format!("úloha S3: zlé pole {meno}")))
        }
    }
}

impl UlohaS3 {
    /// Úloha z plánu servera a úplnej podpísanej adresy; nepodporovaný plán je chyba s dôvodmi servera.
    pub fn z_planu(plan: &Plan, adresa: &str) -> Vysledok<UlohaS3> {
        match &plan.metoda {
            MetodaPrehravania::Nepodporovane => {
                let dovody =
                    if plan.dovody.is_empty() { "bez dôvodu".to_string() } else { plan.dovody.join(", ") };
                return Err(Chyba::Chybajuce(format!("S3: toto zariadenie súbor neprehrá ({dovody})")));
            }
            MetodaPrehravania::Iny(m) if !plan.je_hls() => {
                return Err(Chyba::Chybajuce(format!("S3: neznáma metóda prehrávania „{m:.32}“")));
            }
            _ => {}
        }
        let adresa = adresa.trim();
        if adresa.is_empty() || adresa.contains(['\n', '\r']) {
            return Err(Chyba::Chybajuce("S3: plán bez adresy prúdu".into()));
        }
        Ok(UlohaS3 {
            adresa: adresa.to_string(),
            hls: plan.je_hls(),
            dlzka_ms: plan.dlzka_ms,
            pokracovat_ms: plan.pokracovat_ms,
            posun_prudu_ms: plan.posun_prudu_ms,
            useky: plan.useky.iter().take(64).cloned().collect(),
            dalsi_diel: plan.dalsia_polozka.is_some(),
            popis: PopisUlohy::z_planu(plan),
            velkost_titulkov: 1,
            inteligentne_titulky: true,
            dalsi_automaticky: true,
            pozeras_este: false,
            predosly_diel: false,
            adresa_suboru: None,
            bez_servera: false,
            vyber: VyberBezServera::default(),
        })
    }

    /// Zapíše úlohu (proces s klientom S3 → štandardný vstup prehrávača).
    pub fn zapis(&self, w: &mut dyn std::io::Write) -> std::io::Result<()> {
        writeln!(
            w,
            "S3_ULOHA verzia=1 hls={} dlzka_ms={} pokracovat_ms={} posun_prudu_ms={} dalsi={}",
            u8::from(self.hls),
            cislo_alebo_pomlcka(self.dlzka_ms),
            cislo_alebo_pomlcka(self.pokracovat_ms),
            cislo_alebo_pomlcka(self.posun_prudu_ms),
            u8::from(self.dalsi_diel)
        )?;
        writeln!(w, "S3_VELKOST_TITULKOV {}", self.velkost_titulkov.min(2))?;
        // H193: len vypnutý inteligentný výber (chýbajúci riadok = zapnutý, predvolené)
        if !self.inteligentne_titulky {
            writeln!(w, "S3_INTELIGENTNE_TITULKY 0")?;
        }
        // H215: len vypnutý automatický ďalší diel (chýbajúci riadok = zapnutý, predvolené)
        if !self.dalsi_automaticky {
            writeln!(w, "S3_DALSI_AUTO 0")?;
        }
        // H222: len otázka po 5 dieloch (chýbajúci riadok = bez otázky; starý prehrávač riadok preskočí)
        if self.pozeras_este {
            writeln!(w, "S3_OTAZKA 1")?;
        }
        // H478: len známy predchádzajúci diel (chýbajúci riadok = nie je; starý prehrávač riadok preskočí)
        if self.predosly_diel {
            writeln!(w, "S3_PREDOSLY 1")?;
        }
        for u in &self.useky {
            let druh: String = u.druh.text().chars().filter(|c| c.is_ascii_graphic()).take(32).collect();
            writeln!(w, "S3_USEK druh={druh} od_ms={} do_ms={}", u.od_ms, cislo_alebo_pomlcka(u.do_ms))?;
        }
        self.popis.zapis(w)?;
        writeln!(w, "{}", riadok_adresy(&self.adresa))?;
        // H223: adresa pôvodného súboru len pri HLS (priamy prúd je súbor sám); starý prehrávač riadok preskočí
        if let Some(a) = self.adresa_suboru.as_deref().filter(|a| self.hls && !a.trim().is_empty()) {
            writeln!(w, "S3_SUBOR {}", a.trim().replace(['\n', '\r'], ""))?;
        }
        // H406: len bez servera (chýbajúci riadok = server S3 je, predvolené)
        if self.bez_servera {
            writeln!(w, "S3_BEZ_SERVERA 1")?;
        }
        // H408: poradie jazykov zvuku (len písmená a `povodny`, bez opakovania – ako `PRUD_PORADIE_JAZYKOV`) a 4K
        let poradie: Vec<String> = self
            .vyber
            .poradie_jazykov
            .iter()
            .filter(|j| !j.is_empty() && j.len() <= 8 && j.bytes().all(|b| b.is_ascii_alphabetic()))
            .map(|j| j.to_ascii_lowercase())
            .collect();
        if !poradie.is_empty() {
            writeln!(w, "S3_PORADIE_JAZYKOV jazyky={}", poradie.join(","))?;
        }
        if self.vyber.kvalita_4k {
            writeln!(w, "S3_KVALITA_4K 1")?;
        }
        writeln!(w, "S3_KONIEC")?;
        w.flush()
    }

    /// Prečíta úlohu zo vstupu (prehrávač); čaká na `S3_KONIEC`. Riadky navyše sa neprečítajú.
    pub fn citaj(r: &mut dyn std::io::BufRead) -> Vysledok<UlohaS3> {
        use std::io::{BufRead, Read};
        let mut u = UlohaS3 {
            adresa: String::new(),
            hls: false,
            dlzka_ms: None,
            pokracovat_ms: None,
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: PopisUlohy::default(),
            velkost_titulkov: 1,
            inteligentne_titulky: true,
            dalsi_automaticky: true,
            pozeras_este: false,
            predosly_diel: false,
            adresa_suboru: None,
            bez_servera: false,
            vyber: VyberBezServera::default(),
        };
        let mut hlavicka = false;
        for _ in 0..NAJVIAC_RIADKOV {
            let mut riadok = String::new();
            let n = (&mut *r)
                .take(NAJVIAC_RIADOK)
                .read_line(&mut riadok)
                .map_err(|e| Chyba::VstupVystup(format!("úloha S3: {e}")))?;
            if n == 0 {
                return Err(Chyba::Chybajuce("úloha S3: vstup skončil pred S3_KONIEC".into()));
            }
            if !riadok.ends_with('\n') && n as u64 >= NAJVIAC_RIADOK {
                return Err(Chyba::Limit(format!("úloha S3: riadok dlhší ako {NAJVIAC_RIADOK} B")));
            }
            let riadok = riadok.trim_end_matches(['\n', '\r']);
            let slovo = riadok.split_ascii_whitespace().next().unwrap_or_default();
            let p = polia(riadok);
            match slovo {
                "S3_ULOHA" => {
                    if pole(&p, "verzia") != Some("1") {
                        return Err(Chyba::Chybajuce("úloha S3: neznáma verzia".into()));
                    }
                    u.hls = pole(&p, "hls") == Some("1");
                    u.dlzka_ms = volitelne(&p, "dlzka_ms")?;
                    u.pokracovat_ms = volitelne(&p, "pokracovat_ms")?;
                    u.posun_prudu_ms = volitelne(&p, "posun_prudu_ms")?;
                    u.dalsi_diel = pole(&p, "dalsi") == Some("1");
                    hlavicka = true;
                }
                "S3_USEK" if u.useky.len() < 64 => {
                    let od = volitelne(&p, "od_ms")?
                        .ok_or_else(|| Chyba::PoskodeneData("úloha S3: úsek bez od_ms".into()))?;
                    u.useky.push(Usek {
                        druh: DruhUseku::z_textu(pole(&p, "druh").unwrap_or_default()),
                        od_ms: od,
                        do_ms: volitelne(&p, "do_ms")?,
                    });
                }
                "S3_VELKOST_TITULKOV" => {
                    // neznáma hodnota = predvolené stredné
                    u.velkost_titulkov = riadok
                        .split_ascii_whitespace()
                        .nth(1)
                        .and_then(|v| v.parse::<u8>().ok())
                        .filter(|v| *v <= 2)
                        .unwrap_or(1);
                }
                "S3_INTELIGENTNE_TITULKY" => {
                    u.inteligentne_titulky = riadok.split_ascii_whitespace().nth(1) != Some("0");
                }
                "S3_DALSI_AUTO" => {
                    u.dalsi_automaticky = riadok.split_ascii_whitespace().nth(1) != Some("0");
                }
                "S3_OTAZKA" => {
                    u.pozeras_este = riadok.split_ascii_whitespace().nth(1) == Some("1");
                }
                "S3_PREDOSLY" => {
                    u.predosly_diel = riadok.split_ascii_whitespace().nth(1) == Some("1");
                }
                "S3_BEZ_SERVERA" => {
                    u.bez_servera = riadok.split_ascii_whitespace().nth(1) == Some("1");
                }
                "S3_PORADIE_JAZYKOV" => {
                    u.vyber.poradie_jazykov = crate::volba_zvuku::poradie_z_nastaveni(
                        &pole(&p, "jazyky")
                            .unwrap_or_default()
                            .split(',')
                            .map(str::to_string)
                            .collect::<Vec<_>>(),
                    );
                }
                "S3_KVALITA_4K" => {
                    u.vyber.kvalita_4k = riadok.split_ascii_whitespace().nth(1) == Some("1");
                }
                "S3_ADRESA" => u.adresa = adresa_z_riadku(riadok).unwrap_or_default().to_string(),
                "S3_SUBOR" => {
                    u.adresa_suboru = riadok
                        .strip_prefix("S3_SUBOR ")
                        .map(str::trim)
                        .filter(|a| !a.is_empty())
                        .map(str::to_string);
                }
                s if u.popis.citaj_riadok(s, &p)? => {}
                "S3_KONIEC" => {
                    if !hlavicka || u.adresa.is_empty() {
                        return Err(Chyba::Chybajuce("úloha S3: chýba S3_ULOHA alebo S3_ADRESA".into()));
                    }
                    return Ok(u);
                }
                _ => {}
            }
        }
        Err(Chyba::Limit(format!("úloha S3: viac ako {NAJVIAC_RIADKOV} riadkov")))
    }
}

/// Riadok s (novou) podpísanou adresou – len na štandardný vstup prehrávača, nikdy do záznamu.
pub fn riadok_adresy(adresa: &str) -> String {
    format!("S3_ADRESA {}", adresa.trim().replace(['\n', '\r'], ""))
}

/// Adresa z riadku `S3_ADRESA` (obnova vypršanej adresy počas prehrávania).
pub fn adresa_z_riadku(r: &str) -> Option<&str> {
    let a = r.strip_prefix("S3_ADRESA ")?.trim();
    (!a.is_empty()).then_some(a)
}

/// Riadok hlásenia priebehu z prehrávača (len udalosť a poloha – žiadne identifikátory, smie do záznamu).
pub fn riadok_priebehu(p: &Priebeh) -> String {
    format!("S3_PRIEBEH udalost={} poloha_ms={}", p.udalost.text(), p.pozicia_ms)
}

/// Hlásenie priebehu pre server z riadku prehrávača (hostiteľ doplní položku, súbor, reláciu a dĺžku z plánu).
pub fn priebeh_z_riadku(r: &str, polozka: &str, subor: Option<&str>, plan: &Plan) -> Option<Priebeh> {
    if !r.starts_with("S3_PRIEBEH ") {
        return None;
    }
    let p = polia(r);
    let udalost = match pole(&p, "udalost")? {
        "start" => UdalostPriebehu::Start,
        "progress" => UdalostPriebehu::Priebeh,
        "pause" => UdalostPriebehu::Pauza,
        "seek" => UdalostPriebehu::Posun,
        "stop" => UdalostPriebehu::Stop,
        _ => return None,
    };
    let poloha: u64 = pole(&p, "poloha_ms")?.parse().ok()?;
    Some(Priebeh {
        subor: subor.map(str::to_string),
        dlzka_ms: plan.dlzka_ms,
        relacia: plan.relacia.clone(),
        ..Priebeh::nove(polozka, poloha, udalost)
    })
}

/// Riadok prehrávača: podpísaná adresa priameho prúdu vypršala – hostiteľ vypýta nový plán od tejto polohy
/// a pošle [`riadok_adresy`].
pub fn riadok_novej_adresy(poloha_ms: u64) -> String {
    format!("S3_NOVA_ADRESA poloha_ms={poloha_ms}")
}

/// Poloha (ms) z riadku `S3_NOVA_ADRESA`.
pub fn nova_adresa_z_riadku(r: &str) -> Option<u64> {
    r.starts_with("S3_NOVA_ADRESA ").then(|| pole(&polia(r), "poloha_ms")?.parse().ok())?
}

/// Fáza prehrávania pre hlásenie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Faza {
    Nezacate,
    Hra,
    Pauza,
    Koniec,
}

/// Kedy a čo hlásiť serveru, preskočenie úsekov a ďalší diel – bez siete.
#[derive(Debug, Clone)]
pub struct HlasenieS3 {
    polozka: String,
    subor: Option<String>,
    relacia: Option<String>,
    dlzka_ms: Option<u64>,
    /// čas filmu na začiatku prúdu (ms): HLS začatý uprostred (`stream_offset_ms`), priamy prúd 0
    posun_ms: u64,
    /// H107: začiatok osi kontajnera (ns) – čas kontajnera, ktorý zodpovedá `posun_ms`
    zaciatok_osi_ns: i64,
    useky: Vec<Usek>,
    dalsia: Option<String>,
    pokracovat_ms: Option<u64>,
    faza: Faza,
    posledne: Option<Instant>,
    interval: Duration,
}

impl HlasenieS3 {
    /// Hlásenie pre položku a jej plán (`subor` = `media_file_id`, ak ho žiadosť o plán mala).
    pub fn nove(polozka: &str, subor: Option<&str>, plan: &Plan) -> HlasenieS3 {
        HlasenieS3 {
            polozka: polozka.to_string(),
            subor: subor.map(str::to_string),
            relacia: plan.relacia.clone(),
            dlzka_ms: plan.dlzka_ms,
            posun_ms: if plan.je_hls() { plan.posun_prudu_ms.unwrap_or(0) } else { 0 },
            zaciatok_osi_ns: 0,
            useky: plan.useky.clone(),
            dalsia: plan.dalsia_polozka.clone(),
            pokracovat_ms: plan.pokracovat_ms,
            faza: Faza::Nezacate,
            posledne: None,
            interval: INTERVAL_PRIEBEHU,
        }
    }

    /// Hlásenie v samostatnom procese prehrávača z úlohy: bez identifikátorov – hlásenia idú na výstup ako
    /// [`riadok_priebehu`], ďalší diel je prázdny reťazec (identifikátor má hostiteľ).
    pub fn z_ulohy(u: &UlohaS3) -> HlasenieS3 {
        HlasenieS3 {
            polozka: String::new(),
            subor: None,
            relacia: None,
            dlzka_ms: u.dlzka_ms,
            posun_ms: if u.hls { u.posun_prudu_ms.unwrap_or(0) } else { 0 },
            zaciatok_osi_ns: 0,
            useky: u.useky.clone(),
            dalsia: u.dalsi_diel.then(String::new),
            pokracovat_ms: u.pokracovat_ms,
            faza: Faza::Nezacate,
            posledne: None,
            interval: INTERVAL_PRIEBEHU,
        }
    }

    /// H107: začiatok časovej osi otvoreného kontajnera ([`orchidea_media::kontajner::Kontajner::zaciatok_ns`]:
    /// MPEG-TS a HLS z TS spravidla nie 0, `None` = os od 0) – čas kontajnera, ktorý zodpovedá začiatku prúdu.
    /// Volať hneď po otvorení kontajnera, pred [`HlasenieS3::pokracovanie_ns`] a prvým hlásením.
    pub fn nastav_zaciatok_osi(&mut self, zaciatok_ns: Option<i64>) {
        self.zaciatok_osi_ns = zaciatok_ns.unwrap_or(0);
    }

    /// Poloha pre server a OSD = **čas filmu** (ms od začiatku filmu) z času kontajnera (ns): začiatok prúdu
    /// (`stream_offset_ms`) + čas od začiatku osi kontajnera (H107 – nie surový PTS).
    pub fn poloha_ms(&self, cas_ns: i64) -> u64 {
        let od_zaciatku = cas_ns.saturating_sub(self.zaciatok_osi_ns).max(0);
        self.posun_ms.saturating_add((od_zaciatku / 1_000_000) as u64)
    }

    /// Čas kontajnera (ns) z času filmu (ms) – cieľ posunu v osi kontajnera (začiatok osi + čas od začiatku prúdu;
    /// čas pred začiatkom prúdu = začiatok prúdu).
    pub fn cas_ns(&self, poloha_ms: u64) -> i64 {
        let od_zaciatku = poloha_ms.saturating_sub(self.posun_ms).min(i64::MAX as u64 / 1_000_000) as i64;
        self.zaciatok_osi_ns.saturating_add(od_zaciatku * 1_000_000)
    }

    /// Kam sa posunúť po otvorení (`resume_ms`, čas v osi kontajnera), ak to prúd už nezačína tam (HLS od
    /// `stream_offset_ms`): aspoň 1 s od začiatku prúdu.
    pub fn pokracovanie_ns(&self) -> Option<i64> {
        let p = self.pokracovat_ms?;
        (p.saturating_sub(self.posun_ms) >= 1000).then(|| self.cas_ns(p))
    }

    fn priebeh(&mut self, cas_ns: i64, udalost: UdalostPriebehu, teraz: Instant) -> Priebeh {
        self.posledne = Some(teraz);
        Priebeh {
            subor: self.subor.clone(),
            dlzka_ms: self.dlzka_ms,
            relacia: self.relacia.clone(),
            ..Priebeh::nove(&self.polozka, self.poloha_ms(cas_ns), udalost)
        }
    }

    /// Volať pri každej udalosti slučky (alebo aspoň raz za sekundu): čas jadra (`None` = ešte nič nehrá)
    /// a pauza. Vráti hlásenie, ak ho treba poslať: `start`, pri pauze `pause`, po pauze a každých 10 s
    /// `progress`.
    pub fn tik(&mut self, cas_ns: Option<i64>, pauza: bool, teraz: Instant) -> Option<Priebeh> {
        let t = cas_ns?;
        match self.faza {
            Faza::Koniec => None,
            Faza::Nezacate => {
                self.faza = if pauza { Faza::Pauza } else { Faza::Hra };
                Some(self.priebeh(t, UdalostPriebehu::Start, teraz))
            }
            Faza::Hra if pauza => {
                self.faza = Faza::Pauza;
                Some(self.priebeh(t, UdalostPriebehu::Pauza, teraz))
            }
            Faza::Pauza if !pauza => {
                self.faza = Faza::Hra;
                Some(self.priebeh(t, UdalostPriebehu::Priebeh, teraz))
            }
            Faza::Hra if self.posledne.is_none_or(|p| teraz.duration_since(p) >= self.interval) => {
                Some(self.priebeh(t, UdalostPriebehu::Priebeh, teraz))
            }
            _ => None,
        }
    }

    /// Posun na `ciel_ns` (čas kontajnera) – hlásenie `seek`.
    pub fn posun(&mut self, ciel_ns: i64, teraz: Instant) -> Option<Priebeh> {
        (self.faza != Faza::Koniec).then(|| self.priebeh(ciel_ns, UdalostPriebehu::Posun, teraz))
    }

    /// Koniec prehrávania (aj zastavenie používateľom) – hlásenie `stop`; potom už nič.
    pub fn koniec(&mut self, cas_ns: i64, teraz: Instant) -> Option<Priebeh> {
        if matches!(self.faza, Faza::Koniec | Faza::Nezacate) {
            self.faza = Faza::Koniec;
            return None;
        }
        self.faza = Faza::Koniec;
        Some(self.priebeh(cas_ns, UdalostPriebehu::Stop, teraz))
    }

    /// Úsek na preskočenie, v ktorom je čas (úvod, zhrnutie, ukážka, reklama – nie záverečné titulky): druh a čas
    /// kontajnera (ns), kam skočiť.
    pub fn preskocenie(&self, cas_ns: i64) -> Option<(&DruhUseku, i64)> {
        let p = self.poloha_ms(cas_ns);
        self.useky.iter().find_map(|u| {
            let koniec = u.do_ms?;
            (u.druh != DruhUseku::Zaver && u.od_ms <= p && p < koniec).then(|| (&u.druh, self.cas_ns(koniec)))
        })
    }

    /// Ďalší diel na ponuku: v záverečných titulkoch, inak posledných 30 s.
    pub fn dalsi_diel(&self, cas_ns: i64) -> Option<&str> {
        let dalsia = self.dalsia.as_deref()?;
        let p = self.poloha_ms(cas_ns);
        let v_zavere = self.useky.iter().any(|u| u.druh == DruhUseku::Zaver && u.od_ms <= p);
        let pred_koncom =
            self.dlzka_ms.is_some_and(|d| p.saturating_add(DALSI_DIEL_PRED_KONCOM.as_millis() as u64) >= d);
        (v_zavere || pred_koncom).then_some(dalsia)
    }
}

/// **H403:** podpis prvých bajtov tela pre denník, keď kontajner nie je rozpoznaný: hrubý druh (`html`, `json`,
/// `hls`, `text`, `riff`, `flv`, `prazdne`, `binarne`) a prvých najviac 8 bajtov v šestnástkovej sústave. Bez
/// adries a mien – 8 bajtov začiatku tela (napr. `<!DOCTYPE`, `#EXTM3U`, `RIFF`) nič o človeku nepovie.
pub(crate) fn podpis_zaciatku(d: &[u8]) -> String {
    let t: Vec<u8> = d
        .iter()
        .copied()
        .skip_while(|b| b.is_ascii_whitespace() || *b == 0xEF || *b == 0xBB || *b == 0xBF)
        .collect();
    let mala = |p: &[u8]| t.len() >= p.len() && t[..p.len()].eq_ignore_ascii_case(p);
    let druh = if d.is_empty() {
        "prazdne"
    } else if mala(b"#EXTM3U") {
        "hls"
    } else if mala(b"<!doctype") || mala(b"<html") || mala(b"<?xml") || mala(b"<head") || mala(b"<body") {
        "html"
    } else if t.first().is_some_and(|b| *b == b'{' || *b == b'[') {
        "json"
    } else if d.starts_with(b"RIFF") {
        "riff"
    } else if d.starts_with(b"FLV") {
        "flv"
    } else if d.iter().take(32).all(|b| b.is_ascii_graphic() || b.is_ascii_whitespace()) {
        "text"
    } else {
        "binarne"
    };
    let hex: String = d.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("druh={druh} zaciatok={}", if hex.is_empty() { "-" } else { &hex })
}

#[cfg(test)]
mod skusky {
    /// H403: podpis začiatku tela pri nerozpoznanom kontajneri – druh a 8 bajtov, nič viac.
    #[test]
    fn h403_podpis_zaciatku() {
        assert_eq!(podpis_zaciatku(b""), "druh=prazdne zaciatok=-");
        assert_eq!(podpis_zaciatku(b"#EXTM3U\n#EXT-X-VERSION:3"), "druh=hls zaciatok=234558544d33550a");
        assert!(podpis_zaciatku(b"\n<!DOCTYPE html><html>").starts_with("druh=html "));
        assert!(podpis_zaciatku(b"{\"user_info\":{\"auth\":0}}").starts_with("druh=json "));
        assert!(podpis_zaciatku(b"RIFF\x10\x00\x00\x00AVI LIST").starts_with("druh=riff zaciatok=52494646"));
        assert!(podpis_zaciatku(b"Max connections reached").starts_with("druh=text "));
        assert_eq!(
            podpis_zaciatku(&[0x47, 0x40, 0x11, 0x10, 0, 0x42, 0xF0, 0x25, 0xFF]),
            "druh=binarne zaciatok=474011100042f025"
        );
        // len 8 bajtov – zvyšok tela (napr. heslo v odpovedi JSON) sa do denníka nedostane
        assert_eq!(
            podpis_zaciatku(b"{\"user\":\"tajne-meno\"}").split("zaciatok=").nth(1).map(str::len),
            Some(16)
        );
    }

    use super::*;

    fn uloha_vod(adresa: &str) -> UlohaS3 {
        UlohaS3 {
            adresa: adresa.into(),
            hls: je_adresa_hls(adresa),
            dlzka_ms: None,
            pokracovat_ms: None,
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: PopisUlohy::default(),
            velkost_titulkov: 1,
            inteligentne_titulky: true,
            dalsi_automaticky: true,
            pozeras_este: false,
            predosly_diel: false,
            adresa_suboru: None,
            bez_servera: true,
            vyber: VyberBezServera::default(),
        }
    }

    /// H406: prípona cesty (bez query), HLS podľa prípony, výmena prípony.
    #[test]
    fn h406_pripona_adresy() {
        assert_eq!(pripona_adresy("http://h:8080/movie/m/h/42.MKV?x=1.mp4").as_deref(), Some("mkv"));
        assert_eq!(pripona_adresy("http://h/series/m/h/7.m3u8#t").as_deref(), Some("m3u8"));
        assert_eq!(pripona_adresy("http://h/movie/m/h/42"), None);
        assert_eq!(pripona_adresy("http://h.example.com"), None, "bodka v mene servera nie je prípona");
        assert_eq!(pripona_adresy("http://h/a/.skryty"), None);
        assert_eq!(pripona_adresy("http://h/a/b.dlhaaaaaaaa"), None);
        assert!(je_adresa_hls("http://h/movie/m/h/1.m3u8?token=a"));
        assert!(je_adresa_hls("http://h/movie/m/h/1.M3U"));
        assert!(!je_adresa_hls("http://h/movie/m/h/1.mp4?f=x.m3u8"), "query sa nepočíta");
        assert_eq!(
            adresa_s_priponou("http://h:1/movie/m/h/42.mkv?a=b.c", "m3u8").as_deref(),
            Some("http://h:1/movie/m/h/42.m3u8?a=b.c")
        );
        assert_eq!(
            adresa_s_priponou("http://h/series/m/h/9", "m3u8").as_deref(),
            Some("http://h/series/m/h/9.m3u8")
        );
        assert_eq!(adresa_s_priponou("http://h", "m3u8"), None);
    }

    /// H406: poistka – telo HLS → tá istá adresa ako HLS; iné telo → prípona `.m3u8`; HLS, server S3 a iná chyba
    /// nič. Druhý beh je HLS, takže poistka na jeho chybu nič nevráti (najviac jeden pokus).
    #[test]
    fn h406_poistka_najviac_jeden_pokus() {
        let u = uloha_vod("http://h/movie/m/h/42.mkv");
        assert!(!u.hls);
        let hls =
            format!("FILM_CHYBA S3: S3: chýba: {NEZNAMY_KONTAJNER} (druh=hls zaciatok=2345 dlzka=nie) – x");
        let (n, p) = poistka_vod(&u, &hls).unwrap();
        assert_eq!(p, PokusVod::ObsahHls);
        assert!(n.hls && n.adresa == u.adresa);
        let ine = format!("FILM_CHYBA S3: {NEZNAMY_KONTAJNER} (druh=prazdne zaciatok=- dlzka=nie) – x");
        let (n2, p2) = poistka_vod(&u, &ine).unwrap();
        assert_eq!(p2, PokusVod::PriponaM3u8);
        assert!(n2.hls);
        assert_eq!(n2.adresa, "http://h/movie/m/h/42.m3u8");
        // druhý beh (HLS) – už nič
        assert_eq!(poistka_vod(&n, &hls), None);
        assert_eq!(poistka_vod(&n2, &ine), None);
        // iná chyba, server S3
        assert_eq!(poistka_vod(&u, "FILM_CHYBA S3: sieť: server odpovedal 404"), None);
        let s3 = UlohaS3 { bez_servera: false, ..u.clone() };
        assert_eq!(poistka_vod(&s3, &hls), None);
        // zapamätaná cesta
        assert_eq!(PokusVod::PriponaM3u8.uplatni(&u).unwrap().adresa, "http://h/movie/m/h/42.m3u8");
        assert_eq!(PokusVod::ObsahHls.slovo(), "obsah_hls");
        assert_eq!(PokusVod::PriponaM3u8.slovo(), "pripona_m3u8");
    }

    /// H413: zapamätaná cesta sa uplatní len na priamu úlohu bez servera S3; po jej chybe jeden priamy pokus
    /// (priamy beh už spätnú cestu ani poistku nemá); zastavenie bez chyby a beh bez cesty nič.
    #[test]
    fn h413_spatna_cesta_zapamatanej_poistky() {
        let u = uloha_vod("http://h/movie/m/h/42.mkv");
        let (prva, c) = prva_uloha_vod(&u, Some(PokusVod::PriponaM3u8));
        assert_eq!(c, Some(PokusVod::PriponaM3u8));
        assert!(prva.hls && prva.adresa == "http://h/movie/m/h/42.m3u8");
        // HLS podľa prípony a úloha servera S3 – priamo, bez cesty
        let hls = uloha_vod("http://h/movie/m/h/42.m3u8");
        assert_eq!(prva_uloha_vod(&hls, Some(PokusVod::ObsahHls)), (hls.clone(), None));
        let s3 = UlohaS3 { bez_servera: false, ..u.clone() };
        assert_eq!(prva_uloha_vod(&s3, Some(PokusVod::ObsahHls)), (s3.clone(), None));
        assert_eq!(prva_uloha_vod(&u, None), (u.clone(), None));
        // zapamätaná cesta zlyhala → priama úloha (tá istá adresa, nie HLS)
        let chyba = "FILM_CHYBA S3: sieť: server odpovedal 404";
        let p = spatna_cesta_vod(&u, c, chyba).unwrap();
        assert_eq!(p, u);
        assert!(!p.hls);
        // priamy beh: bez cesty → nič ďalšie; poistka tiež nie (najviac dva behy) – volajúci ju už nevolá
        assert_eq!(spatna_cesta_vod(&p, None, chyba), None);
        // zastavené bez chyby, HLS, server S3 – nič
        assert_eq!(spatna_cesta_vod(&u, c, " "), None);
        assert_eq!(spatna_cesta_vod(&hls, c, chyba), None);
        assert_eq!(spatna_cesta_vod(&s3, c, chyba), None);
        // cesta, ktorá sa na adresu neuplatní (bez cesty), nič
        assert_eq!(spatna_cesta_vod(&uloha_vod("http://h"), Some(PokusVod::PriponaM3u8), chyba), None);
    }

    /// H406: riadok `S3_BEZ_SERVERA 1` – zápis a čítanie; bez neho `false`.
    #[test]
    fn h406_uloha_bez_servera() {
        let u = uloha_vod("http://h/movie/m/h/42.mkv");
        let mut v = Vec::new();
        u.zapis(&mut v).unwrap();
        let t = String::from_utf8(v.clone()).unwrap();
        assert!(t.contains("S3_BEZ_SERVERA 1\n"), "{t}");
        assert!(UlohaS3::citaj(&mut std::io::Cursor::new(v)).unwrap().bez_servera);
        let s3 = UlohaS3 { bez_servera: false, ..u };
        let mut v = Vec::new();
        s3.zapis(&mut v).unwrap();
        assert!(!String::from_utf8(v.clone()).unwrap().contains("S3_BEZ_SERVERA"));
        assert!(!UlohaS3::citaj(&mut std::io::Cursor::new(v)).unwrap().bez_servera);
    }

    /// H408: riadky `S3_PORADIE_JAZYKOV` a `S3_KVALITA_4K` – zápis a čítanie; bez nich predvolené (prázdne poradie =
    /// cs → sk → en → pôvodný, kvalita do Full HD). Do úlohy idú len kódy jazykov (písmená), nič iné.
    #[test]
    fn h408_uloha_vyber_bez_servera() {
        let zapis = |u: &UlohaS3| {
            let mut v = Vec::new();
            u.zapis(&mut v).unwrap();
            String::from_utf8(v).unwrap()
        };
        let citaj = |t: &str| UlohaS3::citaj(&mut std::io::Cursor::new(t.as_bytes().to_vec())).unwrap();
        // predvolené: riadky sa nepíšu (starý prehrávač aj nový hostiteľ si rozumejú)
        let u = uloha_vod("http://h/movie/m/h/42.m3u8");
        let t = zapis(&u);
        assert!(!t.contains("S3_PORADIE_JAZYKOV") && !t.contains("S3_KVALITA_4K"), "{t}");
        assert_eq!(citaj(&t).vyber, VyberBezServera::default());
        // poradie z nastavení a 4K
        let poradie = |j: &[&str]| j.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        let u = UlohaS3 {
            vyber: VyberBezServera {
                poradie_jazykov: poradie(&["sk", "EN", "povodny", "cs"]),
                kvalita_4k: true,
            },
            ..u
        };
        let t = zapis(&u);
        assert!(t.contains("S3_PORADIE_JAZYKOV jazyky=sk,en,povodny,cs\n"), "{t}");
        assert!(t.contains("S3_KVALITA_4K 1\n"), "{t}");
        let n = citaj(&t);
        assert_eq!(n.vyber.poradie_jazykov, ["sk", "en", "povodny", "cs"]);
        assert!(n.vyber.kvalita_4k && n.bez_servera);
        // do riadka úlohy len písmená: položka s medzerou, znakom `=` či číslom sa vynechá (riadok sa nerozbije)
        let u = UlohaS3 {
            vyber: VyberBezServera {
                poradie_jazykov: poradie(&["cs sk", "a=b", "en\nS3_KONIEC", "x1", "", "hu"]),
                kvalita_4k: false,
            },
            ..u
        };
        let t = zapis(&u);
        assert!(t.contains("S3_PORADIE_JAZYKOV jazyky=hu\n") && !t.contains("S3_KVALITA_4K"), "{t}");
        assert_eq!(t.matches("S3_KONIEC").count(), 1, "{t}");
        let n = citaj(&t);
        assert_eq!((n.vyber.poradie_jazykov, n.vyber.kvalita_4k), (poradie(&["hu"]), false));
        // čítanie: jazyky sa zjednotia (ces → cs), opakovanie preč, najviac 8; prázdny zoznam = predvolené
        let ruky = t.replace("jazyky=hu", "jazyky=ces,cs,SLK,povodny,eng");
        assert_eq!(citaj(&ruky).vyber.poradie_jazykov, ["cs", "sk", "povodny", "en"]);
        let prazdne = t.replace("jazyky=hu", "jazyky=");
        assert_eq!(citaj(&prazdne).vyber.poradie_jazykov, crate::volba_zvuku::predvolene_poradie());
        assert!(!citaj(&t.replace("S3_KONIEC", "S3_KVALITA_4K 0\nS3_KONIEC")).vyber.kvalita_4k);
    }

    /// **H168 (kontrola H178 D1, d5):** prepnutie zvuku súboru len pri tej istej konfigurácii kodeku (AAC LC ↔ HE-AAC
    /// = nový prehrávač); záložná stopa podľa kodeku plánu, inak predvolená dekódovateľná, nie prvá v poradí jazykov.
    #[test]
    fn h168_zhoda_konfiguracie_a_zalozny_zvuk() {
        use orchidea_jadro::Zlomok;
        use orchidea_media::Kodek;
        use orchidea_media::stopa::{ParametreZvuku, Stopa};
        use orchidea_media::zvuk::RozlozenieKanalov;
        let zvuk = |kodek: Kodek, asc: &[u8], predvolena: bool| {
            let mut s = Stopa::nova(1, kodek, Zlomok::novy(1, 1000).unwrap());
            s.konfiguracia = asc.to_vec();
            s.predvolena = predvolena;
            s.zvuk = Some(ParametreZvuku {
                frekvencia: 48_000,
                kanalov: 2,
                rozlozenie: RozlozenieKanalov::STEREO,
                bitov: None,
            });
            s
        };
        let lc = zvuk(Kodek::Aac, &[0x11, 0x90], false);
        let he = zvuk(Kodek::Aac, &[0x2B, 0x11, 0x88, 0x00], false);
        assert!(crate::volba_zvuku::zhodny_zvuk(&lc, &he), "parametre kontajnera rovnaké");
        assert!(!crate::volba_zvuku::zhodny_zvuk_suboru(&lc, &he), "iný ASC – nový prehrávač");
        assert!(crate::volba_zvuku::zhodny_zvuk_suboru(&lc, &lc.clone()));
        // d5: DTS česky (prvá, predvolená), AC-3, AAC – kodek plánu „ac3“ → AC-3; bez kodeku → AC-3 (prvá dekódovateľná,
        // predvolená je DTS); kodek, ktorý súbor nemá → prvá dekódovateľná
        let mut obraz = Stopa::nova(0, Kodek::H264, Zlomok::novy(1, 1000).unwrap());
        obraz.druh = orchidea_media::stopa::DruhStopy::Video;
        let stopy = [obraz, zvuk(Kodek::Dts, &[], true), zvuk(Kodek::Ac3, &[], false), lc.clone()];
        assert_eq!(zalozny_zvuk(&stopy, Some("ac3")), Some(2));
        assert_eq!(zalozny_zvuk(&stopy, Some("aac")), Some(3));
        assert_eq!(zalozny_zvuk(&stopy, None), Some(2));
        assert_eq!(zalozny_zvuk(&stopy, Some("truehd")), Some(2));
        // len nedekódovateľné – predvolená stopa súboru (ako jadro pred H168)
        assert_eq!(zalozny_zvuk(&stopy[..2], Some("eac3")), Some(1));
        // H229: E-AC-3 je dekódovateľné, keď ho vie dekodér AC-3 (H228) – potom ho záloha vyberie pred DTS
        let eac3 = orchidea_media::ac3::podporuje_eac3();
        assert_eq!(crate::volba_zvuku::dekodovatelny_zvuk(&Kodek::Eac3), eac3);
        let stopy = [stopy[0].clone(), stopy[1].clone(), zvuk(Kodek::Eac3, &[], false)];
        assert_eq!(zalozny_zvuk(&stopy, None), Some(if eac3 { 2 } else { 1 }));
    }

    fn plan(hls: bool) -> Plan {
        Plan {
            metoda: if hls { MetodaPrehravania::Remux } else { MetodaPrehravania::Priamo },
            url: Some(if hls { "/api/v1/hls/r1/master.m3u8?sig=x" } else { "/api/v1/stream/7?sig=x" }.into()),
            kontajner: None,
            dlzka_ms: Some(3_000_000),
            pokracovat_ms: Some(600_000),
            posun_prudu_ms: hls.then_some(590_000),
            relacia: hls.then(|| "r1".into()),
            video: None,
            zvuk: None,
            moznosti_zvuku: Vec::new(),
            titulky: Vec::new(),
            useky: vec![
                Usek { druh: DruhUseku::Uvod, od_ms: 30_000, do_ms: Some(90_000) },
                Usek { druh: DruhUseku::Zaver, od_ms: 2_900_000, do_ms: None },
            ],
            dalsia_polozka: Some("e2".into()),
            dovody: Vec::new(),
            url_stiahnutia: None,
            zdroj_pokracovania: None,
        }
    }

    #[test]
    fn hlasenia_v_case() {
        let p = plan(false);
        let mut h = HlasenieS3::nove("film", Some("subor1"), &p);
        let t0 = Instant::now();
        let s = |x: u64| t0 + Duration::from_secs(x);
        assert!(h.tik(None, false, s(0)).is_none(), "nič nehrá");
        let a = h.tik(Some(0), false, s(0)).unwrap();
        assert_eq!(
            (a.udalost, a.pozicia_ms, a.subor.as_deref()),
            (UdalostPriebehu::Start, 0, Some("subor1"))
        );
        assert!(h.tik(Some(5_000_000_000), false, s(5)).is_none());
        let b = h.tik(Some(10_000_000_000), false, s(10)).unwrap();
        assert_eq!((b.udalost, b.pozicia_ms), (UdalostPriebehu::Priebeh, 10_000));
        assert_eq!(h.tik(Some(12_000_000_000), true, s(12)).unwrap().udalost, UdalostPriebehu::Pauza);
        assert!(h.tik(Some(12_000_000_000), true, s(60)).is_none(), "počas pauzy nič");
        assert_eq!(h.tik(Some(12_000_000_000), false, s(61)).unwrap().udalost, UdalostPriebehu::Priebeh);
        let c = h.posun(100_000_000_000, s(62)).unwrap();
        assert_eq!((c.udalost, c.pozicia_ms), (UdalostPriebehu::Posun, 100_000));
        assert!(h.tik(Some(101_000_000_000), false, s(63)).is_none(), "časovač od posunu");
        let d = h.koniec(200_000_000_000, s(70)).unwrap();
        assert_eq!((d.udalost, d.dlzka_ms), (UdalostPriebehu::Stop, Some(3_000_000)));
        assert!(h.tik(Some(1), false, s(90)).is_none() && h.koniec(1, s(91)).is_none(), "po konci nič");
    }

    #[test]
    fn hls_od_posunu_prudu() {
        let p = plan(true);
        let mut h = HlasenieS3::nove("film", None, &p);
        // prúd začína na 590 s: čas kontajnera 10 s = poloha 600 s
        assert_eq!(h.poloha_ms(10_000_000_000), 600_000);
        assert_eq!(h.cas_ns(600_000), 10_000_000_000);
        assert_eq!(h.pokracovanie_ns(), Some(10_000_000_000));
        let a = h.tik(Some(10_000_000_000), false, Instant::now()).unwrap();
        assert_eq!((a.pozicia_ms, a.relacia.as_deref()), (600_000, Some("r1")));
        // priamy prúd: pokračovanie od 600 s v súbore
        assert_eq!(HlasenieS3::nove("f", None, &plan(false)).pokracovanie_ns(), Some(600_000_000_000));
    }

    /// H107: os kontajnera od 10 h (MPEG-TS/HLS z TS) a `stream_offset_ms` 590 s – poloha pre server, cieľ posunu
    /// a pokračovanie sú v čase filmu, nie surový PTS. Predtým: poloha 36 600 s, cieľ posunu 10 s (pred začiatkom
    /// osi → skok na začiatok prúdu), pokračovanie v osi od 0.
    #[test]
    fn h107_os_kontajnera_od_10_h() {
        const S: i64 = 1_000_000_000;
        let z = 36_000 * S + 1_400_000_000; // 10 h + 1,4 s (FFmpeg)
        let mut h = HlasenieS3::nove("film", None, &plan(true));
        h.nastav_zaciatok_osi(Some(z));
        assert_eq!(h.poloha_ms(z), 590_000, "začiatok prúdu = stream_offset_ms");
        assert_eq!(h.poloha_ms(z + 10 * S), 600_000);
        assert_eq!(h.poloha_ms(z - 5 * S), 590_000, "pred začiatkom osi nie menej ako začiatok prúdu");
        assert_eq!(h.cas_ns(600_000), z + 10 * S);
        assert_eq!(h.cas_ns(100_000), z, "čas filmu pred začiatkom prúdu → začiatok prúdu");
        assert_eq!(h.pokracovanie_ns(), Some(z + 10 * S));
        let t0 = Instant::now();
        let a = h.tik(Some(z + 10 * S), false, t0).unwrap();
        assert_eq!(riadok_priebehu(&a), "S3_PRIEBEH udalost=start poloha_ms=600000");
        let b = h.posun(h.cas_ns(1_234_567), t0).unwrap();
        assert_eq!((b.udalost, b.pozicia_ms), (UdalostPriebehu::Posun, 1_234_567), "cieľ z OSD tam a späť");
        assert_eq!(h.koniec(z + 700 * S, t0).unwrap().pozicia_ms, 1_290_000);
        // pokračovanie tesne pri začiatku prúdu (< 1 s): bez posunu
        let mut p = plan(true);
        p.pokracovat_ms = Some(590_500);
        let mut h = HlasenieS3::nove("film", None, &p);
        h.nastav_zaciatok_osi(Some(z));
        assert_eq!(h.pokracovanie_ns(), None);
        // priamy prúd MPEG-TS od 10 h: úseky, ďalší diel a pokračovanie v čase filmu
        let mut h = HlasenieS3::nove("diel", None, &plan(false));
        h.nastav_zaciatok_osi(Some(z));
        assert_eq!(h.poloha_ms(z + 45 * S), 45_000);
        assert_eq!(h.preskocenie(z + 45 * S), Some((&DruhUseku::Uvod, z + 90 * S)));
        assert!(h.preskocenie(z + 10 * S).is_none());
        assert_eq!(h.dalsi_diel(z + 2_000 * S), None);
        assert_eq!(h.dalsi_diel(z + 2_900 * S), Some("e2"));
        assert_eq!(h.pokracovanie_ns(), Some(z + 600 * S));
        // os od 0 (MKV, MP4 – `zaciatok_ns` None): bez zmeny
        let mut h = HlasenieS3::nove("f", None, &plan(false));
        h.nastav_zaciatok_osi(None);
        assert_eq!(
            (h.poloha_ms(45 * S), h.cas_ns(45_000), h.pokracovanie_ns()),
            (45_000, 45 * S, Some(600 * S))
        );
    }

    #[test]
    fn uvod_a_dalsi_diel() {
        let h = HlasenieS3::nove("diel", None, &plan(false));
        assert!(h.preskocenie(10_000_000_000).is_none());
        assert_eq!(h.preskocenie(45_000_000_000), Some((&DruhUseku::Uvod, 90_000_000_000)));
        assert!(h.preskocenie(2_950_000_000_000).is_none(), "záverečné titulky sa nepreskakujú – ďalší diel");
        assert_eq!(h.dalsi_diel(2_000_000_000_000), None);
        assert_eq!(h.dalsi_diel(2_900_000_000_000), Some("e2"));
        let mut p = plan(false);
        p.useky.clear();
        let h = HlasenieS3::nove("diel", None, &p);
        assert_eq!(h.dalsi_diel(2_960_000_000_000), None);
        assert_eq!(h.dalsi_diel(2_970_000_000_000), Some("e2"), "30 s pred koncom");
    }

    /// HLS: vložené PGS servera sa do úlohy nedostanú, externé a vložené textové áno; priamy prúd (H193) – všetky.
    #[test]
    fn vlozene_pgs_zo_zoznamu_von() {
        let mut p = plan(true);
        let t = |id: &str, format: &str, dorucenie| lyra_s3::TitulkyPlanu {
            id: id.into(),
            format: Some(format.into()),
            dorucenie,
            url: None,
            vybrane: false,
            vynutene: false,
            sdh: false,
            jazyk: Some("ces".into()),
            nazov: None,
        };
        p.titulky = vec![
            t("emb_1_3", "pgs", lyra_s3::DorucenieTitulkov::Vlozene),
            t("emb_1_4", "ass", lyra_s3::DorucenieTitulkov::Vlozene),
            t("ext_9", "webvtt", lyra_s3::DorucenieTitulkov::Externe),
        ];
        let ids: Vec<String> = PopisUlohy::z_planu(&p).titulky.into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["emb_1_4", "ext_9"]);
        // H193: priamy prúd – vložené PGS ostávajú (prehrávač ich číta zo súboru so značkami servera)
        p.relacia = None;
        p.url = Some("/stream/1?sig=x".into());
        let ids: Vec<String> = PopisUlohy::z_planu(&p).titulky.into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["emb_1_3", "emb_1_4", "ext_9"]);
    }

    #[test]
    fn subor_titulkov() {
        let mut v = Vec::new();
        zapis_titulky(&mut v, "ext_9", b"1\n00:00:01,000 --> 00:00:02,000\nAhoj\n").unwrap();
        let t = String::from_utf8_lossy(&v).to_string();
        let (hlavicka, zvysok) = t.split_once('\n').unwrap();
        assert_eq!(titulky_z_riadku(hlavicka), Some(("ext_9".into(), zvysok.len())));
        assert!(zapis_titulky(&mut Vec::new(), "zlé id", b"x").is_err());
        assert_eq!(titulky_z_riadku("S3_TITULKY_SUBOR id=ext_1 dlzka=999999999"), None);
        assert_eq!(titulky_z_riadku("S3_TITULKY_SUBOR id=ext_1"), None);
        assert_eq!(titulky_z_riadku("PAUZA"), None);
    }

    #[test]
    fn uloha_cez_standardny_vstup() {
        let p = plan(true);
        let adresa = "https://s3.priklad:8443/api/v1/hls/r1/master.m3u8?uid=7&exp=99&sig=tajne";
        let u = UlohaS3::z_planu(&p, adresa).unwrap();
        let mut v = Vec::new();
        u.zapis(&mut v).unwrap();
        let t = String::from_utf8(v.clone()).unwrap();
        assert!(t.starts_with("S3_ULOHA verzia=1 hls=1 dlzka_ms=3000000 pokracovat_ms=600000 posun_prudu_ms=590000 dalsi=1\n"), "{t}");
        assert!(
            t.contains(
                "S3_USEK druh=intro od_ms=30000 do_ms=90000\nS3_USEK druh=credits od_ms=2900000 do_ms=-\n"
            ),
            "{t}"
        );
        // za úlohou ide ovládanie – nesmie sa prečítať
        v.extend_from_slice(b"PAUZA\nPOSUN 30\n");
        let mut r = std::io::Cursor::new(v);
        let precitana = UlohaS3::citaj(&mut r).unwrap();
        assert_eq!(precitana, u);
        assert!(t.contains("\nS3_VELKOST_TITULKOV 1\n"), "{t}");
        let mut zvysok = String::new();
        std::io::Read::read_to_string(&mut r, &mut zvysok).unwrap();
        assert_eq!(zvysok, "PAUZA\nPOSUN 30\n");
        // výpis bez adresy
        let d = format!("{u:?}");
        assert!(!d.contains("s3.priklad") && !d.contains("tajne"), "{d}");
        // hlásenie v prehrávači → riadok len s číslami → hostiteľ doplní položku a reláciu
        let mut h = HlasenieS3::z_ulohy(&precitana);
        assert_eq!(h.pokracovanie_ns(), Some(10_000_000_000));
        assert_eq!(h.dalsi_diel(2_310_000_000_000), Some(""));
        let a = h.tik(Some(10_000_000_000), false, Instant::now()).unwrap();
        let riadok = riadok_priebehu(&a);
        assert_eq!(riadok, "S3_PRIEBEH udalost=start poloha_ms=600000");
        let b = priebeh_z_riadku(&riadok, "film", Some("s1"), &p).unwrap();
        assert_eq!((b.polozka.as_str(), b.pozicia_ms, b.relacia.as_deref()), ("film", 600_000, Some("r1")));
        assert_eq!(b.udalost, UdalostPriebehu::Start);
        assert!(priebeh_z_riadku("S3_PRIEBEH udalost=nic poloha_ms=1", "f", None, &p).is_none());
        // obnova adresy
        assert_eq!(nova_adresa_z_riadku(&riadok_novej_adresy(12_345)), Some(12_345));
        assert_eq!(adresa_z_riadku(&riadok_adresy("https://x/y?sig=2\n")), Some("https://x/y?sig=2"));
    }

    #[test]
    fn popis_a_zmena_stop() {
        use lyra_s3::{DorucenieTitulkov, Hratelnost, MoznostZvuku, TitulkyPlanu};
        let mut p = plan(false);
        let zvuk = |prud: Option<u32>, jazyk: &str, nazov: &str| MoznostZvuku {
            prud,
            hratelnost: Hratelnost::z_textu("direct"),
            kodek: Some("ac3".into()),
            kanaly: Some(6),
            jazyk: Some(jazyk.into()),
            nazov: Some(nazov.into()),
            komentar: false,
        };
        let mut nehratelny = zvuk(Some(3), "deu", "nehrateľný");
        nehratelny.hratelnost = Hratelnost::Nie;
        p.moznosti_zvuku =
            vec![zvuk(Some(1), "slk", "Slovensky 5.1 = dabing"), zvuk(None, "eng", "bez indexu"), nehratelny];
        let titulky = |id: &str, nazov: Option<&str>| TitulkyPlanu {
            id: id.into(),
            format: None,
            dorucenie: DorucenieTitulkov::z_textu("external"),
            url: Some("https://s/t?sig=tajne".into()),
            vybrane: false,
            vynutene: false,
            sdh: false,
            jazyk: Some("ces".into()),
            nazov: nazov.map(Into::into),
        };
        let mut vybrane = titulky("emb_f1_3", None);
        (vybrane.vybrane, vybrane.sdh) = (true, true);
        p.titulky = vec![titulky("ext_9", Some("Čeština\nSDH")), titulky("zlé id", None), vybrane];
        let mut u = UlohaS3::z_planu(&p, "http://a/b?sig=tajne").unwrap();
        u.velkost_titulkov = 2;
        u.popis.nazov = Some("Film: 100 % „úspech“".into());
        u.popis.podnazov = Some("S1 E3".into());
        assert_eq!(u.popis.zvuk.len(), 1, "bez indexu prúdu sa zvuk vybrať nedá, nehrateľný sa vynechá");
        assert_eq!(u.popis.titulky.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["ext_9", "emb_f1_3"]);
        let mut v = Vec::new();
        u.zapis(&mut v).unwrap();
        let t = String::from_utf8(v.clone()).unwrap();
        assert!(
            t.contains(
                "S3_ZVUK index=1 jazyk=slk nazov=Slovensky%205.1%20%3D%20dabing kodek=ac3 kanaly=6 znaky=-\n"
            ),
            "{t}"
        );
        assert!(t.contains("S3_TITULKY id=emb_f1_3 jazyk=ces nazov=- kodek=- znaky=vs\n"), "{t}");
        assert_eq!(t.matches("tajne").count(), 1, "adresa titulkov nejde do úlohy, len S3_ADRESA: {t}");
        let precitana = UlohaS3::citaj(&mut std::io::Cursor::new(v)).unwrap();
        assert_eq!(precitana.popis.titulky[0].nazov.as_deref(), Some("ČeštinaSDH"), "riadiace znaky preč");
        assert_eq!(precitana.popis.nazov, u.popis.nazov);
        assert_eq!(precitana.popis, u.popis);
        assert_eq!(precitana.velkost_titulkov, 2);
        assert!(precitana.inteligentne_titulky, "H193: predvolene inteligentný výber titulkov");
        let mut bez = u.clone();
        bez.inteligentne_titulky = false;
        let mut v = Vec::new();
        bez.zapis(&mut v).unwrap();
        assert!(!UlohaS3::citaj(&mut std::io::Cursor::new(v)).unwrap().inteligentne_titulky);
        // H215: automatický ďalší diel – predvolene zapnutý, vypnutý riadkom S3_DALSI_AUTO 0
        assert!(precitana.dalsi_automaticky);
        let mut bez = u.clone();
        bez.dalsi_automaticky = false;
        let mut v = Vec::new();
        bez.zapis(&mut v).unwrap();
        assert!(String::from_utf8_lossy(&v).contains("S3_DALSI_AUTO 0\n"));
        assert!(!UlohaS3::citaj(&mut std::io::Cursor::new(v)).unwrap().dalsi_automaticky);
        // H222: otázka „Pozeráš ešte?“ – predvolene nie, riadok S3_OTAZKA 1
        assert!(!precitana.pozeras_este && !t.contains("S3_OTAZKA"));
        let mut s_otazkou = u.clone();
        s_otazkou.pozeras_este = true;
        let mut v = Vec::new();
        s_otazkou.zapis(&mut v).unwrap();
        assert!(String::from_utf8_lossy(&v).contains("S3_OTAZKA 1\n"));
        assert!(UlohaS3::citaj(&mut std::io::Cursor::new(v)).unwrap().pozeras_este);
        // H478: predchádzajúci diel – predvolene nie, riadok S3_PREDOSLY 1
        assert!(!precitana.predosly_diel && !t.contains("S3_PREDOSLY"));
        let mut s_predoslym = u.clone();
        s_predoslym.predosly_diel = true;
        let mut v = Vec::new();
        s_predoslym.zapis(&mut v).unwrap();
        assert!(String::from_utf8_lossy(&v).contains("S3_PREDOSLY 1\n"));
        assert!(UlohaS3::citaj(&mut std::io::Cursor::new(v)).unwrap().predosly_diel);
        assert_eq!(RIADOK_PREDOSLY, "S3_PREDOSLY");
        assert!(precitana.popis.titulky[1].vybrana && precitana.popis.titulky[1].sdh);
        assert!(!format!("{precitana:?}").contains("Film"), "výpis bez názvu");
        // zmena stopy a ďalší diel – riadky, ktoré číta hostiteľ (R439)
        assert_eq!(
            riadok_zmeny(90_000, Some(2), Some("emb_f1_3")),
            "S3_ZMENA poloha_ms=90000 zvuk=2 titulky=emb_f1_3"
        );
        assert_eq!(riadok_zmeny(5, None, None), "S3_ZMENA poloha_ms=5 zvuk=- titulky=-");
        assert_eq!(riadok_zmeny(5, None, Some("https://x")), "S3_ZMENA poloha_ms=5 zvuk=- titulky=-");
        assert_eq!(RIADOK_DALSI, "S3_DALSI");
        // zlé riadky popisu
        let citaj = |t: &str| UlohaS3::citaj(&mut std::io::Cursor::new(t.as_bytes().to_vec()));
        let zaklad = "S3_ULOHA verzia=1 hls=0\nS3_ADRESA http://a/b\n";
        assert!(citaj(&format!("{zaklad}S3_ZVUK index=x\nS3_KONIEC\n")).is_err());
        assert!(citaj(&format!("{zaklad}S3_TITULKY jazyk=sk\nS3_KONIEC\n")).is_err());
        let u = citaj(&format!("{zaklad}S3_NAZOV nazov=%C3%A1%2 podnazov=-\nS3_KONIEC\n")).unwrap();
        assert_eq!((u.popis.nazov.as_deref(), u.popis.podnazov), (Some("á%2"), None));
        // veľkosť titulkov: chýba alebo neznáma → stredná (1)
        assert_eq!(citaj(&format!("{zaklad}S3_KONIEC\n")).unwrap().velkost_titulkov, 1);
        assert_eq!(
            citaj(&format!("{zaklad}S3_VELKOST_TITULKOV 0\nS3_KONIEC\n")).unwrap().velkost_titulkov,
            0
        );
        assert_eq!(
            citaj(&format!("{zaklad}S3_VELKOST_TITULKOV 7\nS3_KONIEC\n")).unwrap().velkost_titulkov,
            1
        );
    }

    #[test]
    fn zla_uloha() {
        let citaj = |t: &str| UlohaS3::citaj(&mut std::io::Cursor::new(t.as_bytes().to_vec()));
        assert!(citaj("S3_ULOHA verzia=1 hls=0\nS3_ADRESA http://a/b\n").is_err(), "bez S3_KONIEC");
        assert!(citaj("S3_ULOHA verzia=2 hls=0\nS3_ADRESA http://a/b\nS3_KONIEC\n").is_err(), "iná verzia");
        assert!(citaj("S3_ADRESA http://a/b\nS3_KONIEC\n").is_err(), "bez hlavičky");
        assert!(citaj("S3_ULOHA verzia=1 dlzka_ms=x\nS3_ADRESA http://a/b\nS3_KONIEC\n").is_err());
        assert!(citaj(&format!("S3_ULOHA verzia=1\nS3_ADRESA {}\nS3_KONIEC\n", "a".repeat(20_000))).is_err());
        assert!(citaj(&"x\n".repeat(300)).is_err(), "príliš veľa riadkov");
        let u =
            citaj("S3_ULOHA verzia=1 hls=0 dlzka_ms=- dalsi=0\nS3_ADRESA http://a/b\nS3_KONIEC\n").unwrap();
        assert_eq!((u.hls, u.dlzka_ms, u.adresa.as_str()), (false, None, "http://a/b"));
        assert!(UlohaS3::z_planu(&plan(false), " ").is_err());
    }

    #[test]
    fn nepodporovany_plan() {
        let mut p = plan(false);
        p.metoda = MetodaPrehravania::Nepodporovane;
        p.dovody = vec!["video_codec".into()];
        let e = otvor_plan(&p, "http://127.0.0.1:1/x", None, VolbyVlakna::default(), VolbyHls::default())
            .unwrap_err();
        assert!(e.to_string().contains("video_codec"), "{e}");
    }

    /// **H223:** vložené textové titulky so súborom servera = znak `u` a formát v úlohe (prehrávač ich pri HLS číta
    /// z pôvodného súboru); obrazové PGS pri HLS preč, VobSub bez `u`.
    #[test]
    fn h223_textove_vlozene_v_ulohe() {
        let p = lyra_s3::typy::rozober_plan(
            br#"{"method":"audio_transcode","url":"/m.m3u8","session_id":"r","download_url":"/s?dl=1",
                "subtitles":[{"id":"emb_a_3","delivery":"embedded","format":"subrip","url":"/e3.vtt"},
                {"id":"emb_a_4","delivery":"embedded","format":"ass","url":"/e4.ass"},
                {"id":"emb_a_5","delivery":"embedded","format":"pgs"},
                {"id":"emb_a_6","delivery":"embedded","format":"dvd_subtitle"},
                {"id":"emb_a_7","delivery":"embedded","format":"subrip"},
                {"id":"ext_1","delivery":"external","format":"subrip","url":"/x.srt"}]}"#,
        )
        .unwrap();
        let u = UlohaS3::z_planu(&p, "http://a/m.m3u8").unwrap();
        let znaky: Vec<(&str, bool, Option<&str>)> =
            u.popis.titulky.iter().map(|t| (t.id.as_str(), t.subor_servera, t.kodek.as_deref())).collect();
        assert_eq!(
            znaky,
            [
                ("emb_a_3", true, Some("subrip")),
                ("emb_a_4", true, Some("ass")),
                ("emb_a_6", false, Some("dvd_subtitle")),
                ("emb_a_7", false, Some("subrip")),
                ("ext_1", false, Some("subrip")),
            ]
        );
        let mut v = Vec::new();
        u.zapis(&mut v).unwrap();
        let t = String::from_utf8(v.clone()).unwrap();
        assert!(t.contains("S3_TITULKY id=emb_a_3 jazyk=- nazov=- kodek=subrip znaky=u\n"), "{t}");
        assert_eq!(UlohaS3::citaj(&mut std::io::Cursor::new(v)).unwrap().popis, u.popis);
    }

    /// **H223:** adresa pôvodného súboru (`S3_SUBOR`) len pri HLS, späť z riadku; `Debug` ju neukáže.
    #[test]
    fn h223_adresa_suboru_v_ulohe() {
        let mut u = UlohaS3::citaj(&mut std::io::Cursor::new(
            b"S3_ULOHA verzia=1 hls=1 dlzka_ms=- pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
              S3_ADRESA http://x/m.m3u8?sig=tajne\nS3_SUBOR http://x/stream/1?dl=1&sig=tajne2\nS3_KONIEC\n"
                .to_vec(),
        ))
        .unwrap();
        assert_eq!(u.adresa_suboru.as_deref(), Some("http://x/stream/1?dl=1&sig=tajne2"));
        assert!(!format!("{u:?}").contains("tajne"), "adresa nikdy do výpisu");
        let mut v = Vec::new();
        u.zapis(&mut v).unwrap();
        let t = String::from_utf8(v.clone()).unwrap();
        assert!(t.contains("S3_SUBOR http://x/stream/1?dl=1&sig=tajne2\nS3_KONIEC\n"), "{t}");
        assert_eq!(UlohaS3::citaj(&mut std::io::Cursor::new(v)).unwrap(), u);
        // priamy prúd: súbor je prúd sám – riadok nejde
        u.hls = false;
        let mut v = Vec::new();
        u.zapis(&mut v).unwrap();
        assert!(!String::from_utf8(v).unwrap().contains("S3_SUBOR"));
    }
}
