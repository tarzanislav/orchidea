//! **Preklad mien vlastným prekladačom v procesoch správcu systému (H55).**
//!
//! Príčina (záznam zberača 6. 12. 2026, 02 X96 a 05 RPi 400): IPTV „failed to lookup address information: Try
//! again“ (`cas_s=5.2`) a S3 „DNS – meno servera sa nepreložilo“. Knižnica C musl sa pýta na záznam A aj AAAA
//! naraz a keď jedna z odpovedí do konca čakania nepríde (alebo príde SERVFAIL), vráti `EAI_AGAIN`, hoci adresa
//! IPv4 prišla [H: router odpoveď zahodí alebo nestihne]; TTL nevráti vôbec.
//!
//! Proces, ktorý prekladač zapne ([`zapni`] – KLÍČ pri štarte každého svojho procesu: proces 1, Domov `--tv`,
//! prehrávač `--prehraj`), prekladá v [`crate::http::preloz_systemom`] takto:
//! 1. **vlastný prekladač** ([`preloz_a`]): len záznam A (sieť krabičiek je IPv4) so servermi z `/etc/resolv.conf`
//!    (zapisuje ho proces 1 z prenájmu DHCP, R268), **skutočný TTL** z odpovede (RFC 1035 3.2.1; pamäť ho oreže na
//!    1 – 10 min, [`crate::odolnost`]);
//! 2. pri neúspechu alebo bez servera **knižnica C** (aj `/etc/hosts`) – ako doteraz;
//! 3. mená `.local` ako doteraz (knižnica C a mDNS).
//!
//! Inde (zberač meraní vo Windows, server zberača – samostatný program) ostáva prekladač systému.
//!
//! **Otázky** (RFC 1035 4.2.1, RFC 1536 1 – opakovanie s predlžovaním): otázka, bez odpovede po 1 s znova,
//! po ďalších 2 s znova, potom ešte 2 s čakania ([`CAKANIA`], spolu 5 s ako musl); každé opakovanie ide na ďalší
//! server, ak ich je viac. Keď je známa posledná adresa, čaká sa najviac 1,8 s ([`CAKANIA_SO_ZALOZNOU`], RFC 8767 5
//! „client response timer“) – prehrávanie pokračuje so starou adresou.
//!
//! **Ochrana pred podvrhom** (RFC 5452): jedna zásuvka UDP na preklad s **náhodným zdrojovým portom** (volí jadro,
//! 9.2), **náhodné číslo otázky** z generátora jadra (nová pri každej zmene otázky), odpoveď sa prijme len od
//! opýtaného servera, s tým istým číslom a presne tou istou otázkou (meno, typ, trieda – `dns::precitaj`, 9.1);
//! čokoľvek iné sa **zahodí a čaká sa ďalej** (podvrh ani oneskorená odpoveď na staršiu otázku pokus neukončí).
//! Neskorá odpoveď na skoršie poslanie tej istej otázky sa prijme aj počas ďalšieho čakania.
//!
//! Chladný systém: nič nebeží vopred ani na pozadí – preklad len keď ho volajúci potrebuje (a nemá ho v pamäti).
//! Do záznamu nikdy mená ani adresy serverov – texty chýb vlastného prekladača ich neobsahujú.

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::RwLock;
use std::time::{Duration, Instant};

use crate::dns::{self, ChybaPrekladu, Odpoved, Typ};

/// Čakanie na odpoveď po jednotlivých poslaniach otázky: 1 s, 2 s, 2 s (spolu 5 s – ako predvolené čakanie musl).
pub const CAKANIA: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(2)];
/// Čakania, keď je známa posledná adresa: spolu 1,8 s (RFC 8767 5).
pub const CAKANIA_SO_ZALOZNOU: [Duration; 2] = [Duration::from_secs(1), Duration::from_millis(800)];
/// Najviac serverov zo `/etc/resolv.conf` (ako knižnica C – MAXNS 3).
pub const NAJVIAC_SERVEROV: usize = 3;
/// Najviac nových otázok počas jedného prekladu (prezývky CNAME bez adresy, server bez EDNS).
const NAJVIAC_ZMIEN: usize = 8;

/// Nastavenie vlastného prekladača procesu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nastavenie {
    /// súbor so servermi DNS (riadky `nameserver <adresa>`) – číta sa pri každom preklade (prenájom sa mení)
    pub resolv: PathBuf,
    /// port serverov DNS ([`dns::PORT`]; skúšky – falošný server)
    pub port: u16,
    /// spoločná pamäť prekladov procesov (súbor v tmpfs, len pre vlastníka); `None` = len pamäť procesu
    pub spolocna_pamat: Option<PathBuf>,
}

static NASTAVENIE: RwLock<Option<Nastavenie>> = RwLock::new(None);

/// Zapne vlastný prekladač pre celý proces (volá ho správca systému raz pri štarte procesu).
pub fn zapni(n: Nastavenie) {
    *NASTAVENIE.write().unwrap_or_else(|e| e.into_inner()) = Some(n);
}

/// Nastavenie procesu (`None` = prekladač systému).
pub fn nastavenie() -> Option<Nastavenie> {
    NASTAVENIE.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Súbor spoločnej pamäte prekladov, ak ju proces zapol.
pub fn spolocna_pamat() -> Option<PathBuf> {
    NASTAVENIE.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|n| n.spolocna_pamat.clone())
}

/// Servery IPv4 z textu `/etc/resolv.conf` (riadky `nameserver <adresa>`, komentáre `#` a `;`, riadky `options`
/// sa preskočia), najviac [`NAJVIAC_SERVEROV`], s portom `port`.
pub fn servery_z_resolv(text: &str, port: u16) -> Vec<SocketAddr> {
    text.lines()
        .map(|r| r.split(['#', ';']).next().unwrap_or("").trim())
        .filter_map(|r| r.strip_prefix("nameserver"))
        .filter(|a| a.starts_with(char::is_whitespace))
        .filter_map(|a| a.trim().parse::<Ipv4Addr>().ok())
        .filter(|a| !a.is_unspecified() && !a.is_broadcast())
        .take(NAJVIAC_SERVEROV)
        .map(|a| SocketAddr::new(IpAddr::V4(a), port))
        .collect()
}

/// Jeden pokus prekladu procesu (pre [`crate::odolnost::preloz_odolne_ttl`]): so zapnutým prekladačom najprv
/// vlastný (TTL z odpovede), pri neúspechu knižnica C (TTL nevedno); `zalozne` = známa posledná adresa (kratšie
/// čakanie). Chyba je vždy chyba knižnice C (text bez mena aj adresy servera).
pub(crate) fn preloz_raz(meno: &str, zalozne: bool) -> io::Result<crate::odolnost::Preklad> {
    if !dns::je_mdns(meno)
        && let Some(n) = nastavenie()
    {
        let servery = servery_z_resolv(&std::fs::read_to_string(&n.resolv).unwrap_or_default(), n.port);
        let cakania: &[Duration] = if zalozne { &CAKANIA_SO_ZALOZNOU } else { &CAKANIA };
        if let Ok((adresy, ttl)) = preloz_a(&servery, meno, cakania) {
            crate::odolnost::zapocitaj_vlastny();
            return Ok((adresy, Some(Duration::from_secs(u64::from(ttl)))));
        }
    }
    let adresy = crate::http::preloz_systemom_raz(meno)?;
    crate::odolnost::zapocitaj_c();
    Ok((adresy, None))
}

/// **Preklad mena na adresy IPv4** (záznam A) cez UDP: vráti adresy a TTL v sekundách (najmenší v reťazi CNAME).
/// Pravidlá otázok a ochrany pred podvrhom v hlavičke modulu; `cakania` = čakanie po každom poslaní.
/// Servery IPv6 sa preskočia. Texty chýb (okrem mena v `Neexistuje` a `ZleMeno`) neobsahujú adresy.
pub fn preloz_a(
    servery: &[SocketAddr],
    meno: &str,
    cakania: &[Duration],
) -> Result<(Vec<IpAddr>, u32), ChybaPrekladu> {
    let servery: Vec<SocketAddr> =
        servery.iter().filter(|s| s.is_ipv4()).take(NAJVIAC_SERVEROV).copied().collect();
    if servery.is_empty() {
        return Err(ChybaPrekladu::BezServera);
    }
    // zdrojový port 0 = náhodný port od jadra (RFC 5452 9.2)
    let mut zasuvka = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .map_err(|e| ChybaPrekladu::Zlyhanie(format!("zásuvka UDP: {}", e.kind())))?;
    let mut nahoda = || crate::http::nahoda_jadra(2).ok().map(|b| u16::from_ne_bytes([b[0], b[1]]));
    preloz_a_cez(&mut zasuvka, &servery, meno, cakania, &mut nahoda)
}

/// Zásuvka pre otázky DNS (skutočná UDP alebo falošná v skúškach).
trait ZasuvkaDns {
    fn posli(&mut self, kam: SocketAddr, data: &[u8]) -> io::Result<()>;
    /// Prvá správa do `cakanie`; `None` = čas vypršal.
    fn prijmi(&mut self, cakanie: Duration) -> io::Result<Option<(SocketAddr, Vec<u8>)>>;
}

impl ZasuvkaDns for UdpSocket {
    fn posli(&mut self, kam: SocketAddr, data: &[u8]) -> io::Result<()> {
        self.send_to(data, kam).map(|_| ())
    }

    fn prijmi(&mut self, cakanie: Duration) -> io::Result<Option<(SocketAddr, Vec<u8>)>> {
        let do_ = Instant::now() + cakanie;
        let mut b = vec![0u8; 2048];
        loop {
            let zostava = do_.saturating_duration_since(Instant::now());
            if zostava.is_zero() {
                return Ok(None);
            }
            self.set_read_timeout(Some(zostava.max(Duration::from_millis(1))))?;
            match self.recv_from(&mut b) {
                Ok((n, od)) => return Ok(Some((od, b[..n].to_vec()))),
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                    return Ok(None);
                }
                // Windows hlási nedoručenú skoršiu otázku (ICMP) pri ďalšom čítaní – čaká sa ďalej
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::Interrupted
                            | io::ErrorKind::ConnectionReset
                            | io::ErrorKind::ConnectionRefused
                    ) => {}
                Err(e) => return Err(e),
            }
        }
    }
}

/// Otázka, na ktorú sa práve čaká.
struct Otazka {
    id: u16,
    meno: String,
    edns: bool,
    data: Vec<u8>,
}

impl Otazka {
    fn nova(meno: &str, edns: bool, id: Option<u16>) -> Result<Otazka, ChybaPrekladu> {
        let id = id.ok_or_else(|| ChybaPrekladu::Zlyhanie("bez náhody jadra pre číslo otázky".into()))?;
        let data = dns::otazka(id, meno, Typ::A, edns)
            .map_err(|_| ChybaPrekladu::Zlyhanie("neplatné meno v odpovedi (CNAME)".into()))?;
        Ok(Otazka { id, meno: meno.to_string(), edns, data })
    }
}

/// Jadro [`preloz_a`] nad zásuvkou `z` (skúšky bez siete); `nahoda` = nové číslo otázky.
fn preloz_a_cez(
    z: &mut dyn ZasuvkaDns,
    servery: &[SocketAddr],
    meno: &str,
    cakania: &[Duration],
    nahoda: &mut dyn FnMut() -> Option<u16>,
) -> Result<(Vec<IpAddr>, u32), ChybaPrekladu> {
    let m = dns::normalizuj(meno).map_err(|_| ChybaPrekladu::ZleMeno(meno.to_string()))?;
    if servery.is_empty() {
        return Err(ChybaPrekladu::BezServera);
    }
    let mut q = Otazka::nova(&m, true, nahoda())?;
    let mut opytane: Vec<SocketAddr> = Vec::new();
    let mut posledna = "server DNS neodpovedal";
    let mut zmien = 0;
    let mut ttl_retaze = u32::MAX;
    for (krok, &cakanie) in cakania.iter().enumerate() {
        // striedanie serverov: 1. otázka prvému, opakovanie ďalšiemu (RFC 1035 4.2.1)
        let server = servery[krok % servery.len()];
        if z.posli(server, &q.data).is_err() {
            posledna = "otázka DNS sa nedala poslať";
            continue;
        }
        if !opytane.contains(&server) {
            opytane.push(server);
        }
        let mut do_ = Instant::now() + cakanie;
        loop {
            let zostava = do_.saturating_duration_since(Instant::now());
            if zostava.is_zero() {
                break;
            }
            let (od, d) = match z.prijmi(zostava) {
                Ok(Some(s)) => s,
                Ok(None) => break,
                Err(_) => {
                    posledna = "chyba zásuvky UDP";
                    break;
                }
            };
            // len od opýtaného servera (RFC 5452 9.1); iné číslo, iná otázka, poškodená správa – zahodí sa
            if !opytane.contains(&od) {
                continue;
            }
            let Ok(o) = dns::precitaj(&d, q.id, &q.meno, Typ::A) else { continue };
            match o {
                Odpoved::Adresy { adresy, ttl, .. } => return Ok((adresy, ttl.min(ttl_retaze))),
                Odpoved::Neexistuje { .. } | Odpoved::BezZaznamu { .. } => {
                    return Err(ChybaPrekladu::Neexistuje(m));
                }
                Odpoved::Prezyvka { kanonicke, ttl } if zmien < NAJVIAC_ZMIEN => {
                    // server poslal len prezývku – ten istý server sa hneď spýta na cieľové meno (RFC 1034 5.3.3)
                    zmien += 1;
                    ttl_retaze = ttl_retaze.min(ttl);
                    q = Otazka::nova(&kanonicke, q.edns, nahoda())?;
                }
                Odpoved::ChybaServera(1) if q.edns && zmien < NAJVIAC_ZMIEN => {
                    // FORMERR na otázku s EDNS – server EDNS nepozná, tá istá otázka bez neho (RFC 6891 7)
                    zmien += 1;
                    let meno = std::mem::take(&mut q.meno);
                    q = Otazka::nova(&meno, false, nahoda())?;
                }
                Odpoved::Prezyvka { .. } => {
                    return Err(ChybaPrekladu::Zlyhanie("priveľa prezývok (CNAME)".into()));
                }
                Odpoved::ChybaServera(_) => {
                    posledna = "server DNS odpovedal chybou";
                    break;
                }
                Odpoved::Skratena => {
                    posledna = "odpoveď DNS skrátená (TC)";
                    break;
                }
            }
            // nová otázka tomu istému serveru hneď, čakanie odznova
            if z.posli(od, &q.data).is_err() {
                posledna = "otázka DNS sa nedala poslať";
                break;
            }
            do_ = Instant::now() + cakanie;
        }
    }
    Err(ChybaPrekladu::Zlyhanie(posledna.into()))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::mpsc;

    /// Odpoveď na otázku `q` (bez OPT): číslo `id`, záznamy A s TTL; `rcode` 3 = NXDOMAIN.
    fn odpoved(q: &[u8], id: u16, rcode: u8, adresy: &[[u8; 4]], ttl: u32) -> Vec<u8> {
        let (_, meno, _) = dns::otazka_klienta(q).unwrap();
        let mut v = id.to_be_bytes().to_vec();
        v.extend_from_slice(&(0x8180u16 | u16::from(rcode)).to_be_bytes());
        v.extend_from_slice(&1u16.to_be_bytes());
        v.extend_from_slice(&(adresy.len() as u16).to_be_bytes());
        v.extend_from_slice(&[0, 0, 0, 0]);
        let otazka = dns::otazka(0, &meno, Typ::A, false).unwrap();
        v.extend_from_slice(&otazka[12..]);
        for a in adresy {
            v.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1]);
            v.extend_from_slice(&ttl.to_be_bytes());
            v.extend_from_slice(&[0, 4]);
            v.extend_from_slice(a);
        }
        v
    }

    fn id(q: &[u8]) -> u16 {
        u16::from_be_bytes([q[0], q[1]])
    }

    /// Falošný server DNS na 127.0.0.1 (UDP): `obsluz(poradie otázky, otázka) → odpovede` (prázdne = mlčí).
    /// Vráti adresu servera a kanál s (časom prijatia, otázkou) každej prijatej otázky.
    fn falosny_server(
        otazok: usize,
        obsluz: impl Fn(usize, &[u8]) -> Vec<Vec<u8>> + Send + 'static,
    ) -> (SocketAddr, mpsc::Receiver<(Instant, Vec<u8>)>) {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        let adresa = s.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut b = [0u8; 1500];
            for i in 0..otazok {
                let Ok((n, od)) = s.recv_from(&mut b) else { return };
                let _ = tx.send((Instant::now(), b[..n].to_vec()));
                for o in obsluz(i, &b[..n]) {
                    s.send_to(&o, od).unwrap();
                }
            }
        });
        (adresa, rx)
    }

    const A: [u8; 4] = [192, 0, 2, 7];

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá zásuvky UDP")]
    fn prva_otazka_bez_odpovede_druha_po_1_s_odpovie() {
        let (server, rx) =
            falosny_server(2, |i, q| if i == 0 { vec![] } else { vec![odpoved(q, id(q), 0, &[A], 300)] });
        let t0 = Instant::now();
        let (adresy, ttl) = preloz_a(&[server], "iptv.h55.test", &CAKANIA).unwrap();
        assert_eq!(adresy, vec![IpAddr::from(A)]);
        assert_eq!(ttl, 300, "skutočný TTL z odpovede");
        let (t1, q1) = rx.recv().unwrap();
        let (t2, q2) = rx.recv().unwrap();
        let odstup = t2 - t1;
        // (okraje pre zaťažený stroj CI – vlákno servera môže prevziať otázku neskôr)
        assert!(odstup >= Duration::from_millis(700) && odstup < Duration::from_millis(2500), "{odstup:?}");
        assert!(t0.elapsed() < Duration::from_secs(3));
        assert_eq!(q1, q2, "opakovanie tej istej otázky (rovnaké číslo)");
        let (_, meno, typ) = dns::otazka_klienta(&q1).unwrap();
        assert_eq!((meno.as_str(), typ), ("iptv.h55.test", Typ::A as u16), "len záznam A");
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá zásuvky UDP")]
    fn odpoved_s_inym_cislom_alebo_menom_sa_zahodi() {
        let (server, rx) = falosny_server(1, |_, q| {
            let mut ina_otazka = odpoved(q, id(q), 0, &[[6, 6, 6, 6]], 60);
            ina_otazka[13] = b'x'; // iné meno v otázke („x3.h55.test“)
            vec![
                odpoved(q, id(q) ^ 0x5a5a, 0, &[[6, 6, 6, 6]], 60), // podvrh s iným číslom otázky
                ina_otazka,
                vec![1, 2, 3], // poškodená správa
                odpoved(q, id(q), 0, &[A], 120),
            ]
        });
        let t0 = Instant::now();
        let (adresy, ttl) = preloz_a(&[server], "s3.h55.test", &CAKANIA).unwrap();
        assert_eq!((adresy, ttl), (vec![IpAddr::from(A)], 120));
        assert!(t0.elapsed() < Duration::from_millis(900), "bez opakovania – podvrhy pokus neukončili");
        assert_eq!(rx.try_iter().count(), 1);
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá zásuvky UDP")]
    fn striedanie_serverov_a_neskora_odpoved() {
        // prvý server mlčí, druhý odpovie
        let (s1, rx1) = falosny_server(1, |_, _| vec![]);
        let (s2, rx2) = falosny_server(1, |_, q| vec![odpoved(q, id(q), 0, &[A], 60)]);
        let kratke = [Duration::from_millis(200), Duration::from_millis(400), Duration::from_millis(400)];
        assert_eq!(preloz_a(&[s1, s2], "a.h55.test", &kratke).unwrap().0, vec![IpAddr::from(A)]);
        assert_eq!((rx1.try_iter().count(), rx2.try_iter().count()), (1, 1));
        // odpoveď na 1. poslanie príde až po 300 ms (počas čakania po 2. poslaní v 200 ms) – prijme sa
        let (s, rx) = falosny_server(2, |i, q| {
            if i == 0 {
                std::thread::sleep(Duration::from_millis(300));
                vec![odpoved(q, id(q), 0, &[A], 60)]
            } else {
                vec![]
            }
        });
        let dlhsie = [Duration::from_millis(200), Duration::from_secs(2)];
        let t0 = Instant::now();
        assert!(preloz_a(&[s], "b.h55.test", &dlhsie).is_ok());
        let cas = t0.elapsed();
        assert!(cas >= Duration::from_millis(250) && cas < Duration::from_millis(2000), "{cas:?}");
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).map(|_| ()), Ok(()));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).map(|_| ()), Ok(()), "2. poslanie");
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá zásuvky UDP")]
    fn nxdomain_ticho_a_nahodne_cisla() {
        let (s, _rx) = falosny_server(1, |_, q| vec![odpoved(q, id(q), 3, &[], 0)]);
        assert!(matches!(preloz_a(&[s], "nie.h55.test", &CAKANIA), Err(ChybaPrekladu::Neexistuje(_))));
        let (s, rx) = falosny_server(3, |_, _| vec![]);
        let kratke = [Duration::from_millis(50); 3];
        let e = preloz_a(&[s], "ticho.h55.test", &kratke).unwrap_err().to_string();
        assert!(!e.contains("127.0.0.1") && !e.contains("ticho"), "text chyby bez adresy a mena: {e}");
        assert_eq!(rx.try_iter().count(), 3, "3 poslania");
        assert!(matches!(preloz_a(&[], "x.h55.test", &kratke), Err(ChybaPrekladu::BezServera)));
        // čísla otázok z generátora jadra (RFC 5452) – tri preklady nemajú všetky to isté číslo
        let (s, rx) = falosny_server(3, |_, q| vec![odpoved(q, id(q), 0, &[A], 60)]);
        for m in ["c1.h55.test", "c2.h55.test", "c3.h55.test"] {
            preloz_a(&[s], m, &CAKANIA).unwrap();
        }
        let cisla: Vec<u16> = rx.try_iter().map(|(_, q)| id(&q)).collect();
        assert_eq!(cisla.len(), 3);
        assert!(cisla.iter().any(|c| *c != cisla[0]), "{cisla:?}");
    }

    /// Odpovede falošného servera na poslanú otázku.
    type Odpovedz = Box<dyn FnMut(&[u8]) -> Vec<Vec<u8>>>;

    /// Falošná zásuvka: odpovede podľa poradia poslania (bez siete).
    struct Falosna {
        poslane: Vec<(SocketAddr, Vec<u8>)>,
        odpovedz: Odpovedz,
        cakajuce: Vec<(SocketAddr, Vec<u8>)>,
    }

    impl ZasuvkaDns for Falosna {
        fn posli(&mut self, kam: SocketAddr, data: &[u8]) -> io::Result<()> {
            self.poslane.push((kam, data.to_vec()));
            for o in (self.odpovedz)(data) {
                self.cakajuce.push((kam, o));
            }
            Ok(())
        }
        fn prijmi(&mut self, _: Duration) -> io::Result<Option<(SocketAddr, Vec<u8>)>> {
            Ok((!self.cakajuce.is_empty()).then(|| self.cakajuce.remove(0)))
        }
    }

    #[test]
    fn prezyvka_bez_edns_a_cudzi_odosielatel() {
        let server: SocketAddr = "10.77.0.1:53".parse().unwrap();
        let mut z = Falosna {
            poslane: Vec::new(),
            cakajuce: Vec::new(),
            odpovedz: Box::new(|q| {
                let (id, meno, _) = dns::otazka_klienta(q).unwrap();
                if q[11] == 1 {
                    // starý server: na EDNS FORMERR
                    return vec![odpoved(q, id, 1, &[], 0)];
                }
                if meno == "alias.h55.test" {
                    // len prezývka: alias → ciel.h55.test (TTL 30)
                    let mut o = odpoved(q, id, 0, &[], 0);
                    o[7] = 1;
                    o.extend_from_slice(&[
                        0xC0, 0x0C, 0, 5, 0, 1, 0, 0, 0, 30, 0, 7, 4, b'c', b'i', b'e', b'l',
                    ]);
                    o.extend_from_slice(&[0xC0, 18]);
                    return vec![o];
                }
                vec![odpoved(q, id, 0, &[A], 300)]
            }),
        };
        let mut n = 0u16;
        let mut nahoda = || {
            n += 1;
            Some(n)
        };
        let (a, ttl) = preloz_a_cez(&mut z, &[server], "alias.h55.test", &CAKANIA, &mut nahoda).unwrap();
        assert_eq!((a, ttl), (vec![IpAddr::from(A)], 30), "TTL najmenší v reťazi");
        assert_eq!(z.poslane.len(), 3, "s EDNS → FORMERR, bez EDNS → prezývka, cieľ → adresa");
        let cisla: Vec<u16> = z.poslane.iter().map(|(_, q)| id(q)).collect();
        assert_eq!(cisla, [1, 2, 3], "nová otázka = nové číslo");
        // odpoveď od iného odosielateľa sa zahodí
        let mut cudzi =
            Falosna { poslane: Vec::new(), cakajuce: Vec::new(), odpovedz: Box::new(|_| Vec::new()) };
        let q = dns::otazka(9, "x.h55.test", Typ::A, true).unwrap();
        cudzi.cakajuce.push(("10.66.0.1:53".parse().unwrap(), odpoved(&q, 9, 0, &[A], 60)));
        let kratke = [Duration::from_millis(1)];
        assert!(preloz_a_cez(&mut cudzi, &[server], "x.h55.test", &kratke, &mut || Some(9)).is_err());
        // bez náhody jadra sa nepýta
        assert!(preloz_a_cez(&mut cudzi, &[server], "x.h55.test", &kratke, &mut || None).is_err());
    }

    #[test]
    fn servery_z_resolv_conf() {
        let t = "# KLÍČ\nnameserver 192.168.1.1\nnameserver  10.0.0.1 # druhý\nnameserver ::1\n\
                 nameserver 0.0.0.0\nnameserverx 1.1.1.1\n;nameserver 9.9.9.9\noptions timeout:2 attempts:3\n\
                 nameserver 10.0.0.2\nnameserver 10.0.0.3\n";
        let s = servery_z_resolv(t, 5353);
        let ocakavane: Vec<SocketAddr> = ["192.168.1.1:5353", "10.0.0.1:5353", "10.0.0.2:5353"]
            .iter()
            .map(|a| a.parse().unwrap())
            .collect();
        assert_eq!(s, ocakavane, "len IPv4, najviac 3, riadok options sa preskočí");
    }
}
