//! Sieťová časť zberača: odpovedá na hľadanie (UDP) a prijíma rámce krabičiek (TCP) – R247.

use crate::aktualizacia::Ponuky;
use crate::sklad::{Cas, Sklad};
use sklenik_korene::zber::{self, Sprava};
use std::io::Write;
use std::net::{IpAddr, Ipv6Addr, TcpListener, TcpStream, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

/// Kde zberač počúva.
#[derive(Debug, Clone)]
pub struct Nastavenie {
    pub port_hladania: u16,
    pub port_prenosu: u16,
    /// Adresa počúvania (`::` = všetky rozhrania; skúšky `::1`, bez IPv6 aj `127.0.0.1`).
    pub adresa: IpAddr,
}

impl Default for Nastavenie {
    fn default() -> Nastavenie {
        Nastavenie {
            port_hladania: zber::PORT_HLADANIA,
            port_prenosu: zber::PORT_PRENOSU,
            adresa: IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        }
    }
}

/// Spoločné pre vlákna zberača.
pub struct Zberac {
    pub sklad: Sklad,
    /// R264: balíky aktualizácie v `MERANIA\_aktualizacia`.
    pub ponuky: Ponuky,
    /// Kľúč domácnosti – číta sa pri každom spojení (môže vzniknúť až po štarte zberača).
    pub kluc: Box<dyn Fn() -> Option<[u8; 32]> + Send + Sync>,
    pub cas: fn() -> Cas,
    pub hlas: Box<dyn Fn(&str) + Send + Sync>,
    /// A11: tento zberač je server (RPi č. 7) – odpovedá aj záložnému zberaču (zrkadlo) na PC a prijíma od neho súbory.
    pub server: bool,
    /// A11 (PC): server beží – krabičkám neodpovedá PC, ale server (na krabičky odpovedá vždy len jeden).
    pub server_nazive: std::sync::atomic::AtomicBool,
    /// A3: posledné spojenie každej krabičky (hlásenie krabičky, ktorá sa dlho neozvala).
    pub spojenia: crate::spojenia::Spojenia,
    /// H17: súbor nastavenia služby sledovania pozretého (priečinok nastavenia ORCHIDEA, nikdy MERANIA) –
    /// [`crate::sledovanie`]; `None` = zberač ho nepozná (krabičky dostanú „nezname“).
    pub sledovanie: Option<std::path::PathBuf>,
    /// H162: balík `_domov` (meno a ikona dlaždíc S2 a S3 na Domove) – PC z priečinka, server posledný od PC
    pub domov: crate::domov::Domov,
    /// H206: pravidlá tematických zoznamov S3 – PC zo súboru v `_domov`, server posledné od PC (samostatne od balíka)
    pub tematicke: crate::tematicke::Tematicke,
    /// H306: merač internetu, `HYFA.TXT` (PC z priečinka vedľa meraní, server posledný od PC) a koordinácia Hýfy
    pub internet: crate::internet::Internet,
    /// **H327:** čísla (nonce) posledných prijatých rámcov – opakovaný rámec sa odmietne bez odpovede
    pub nonce: PamatNonce,
}

/// **H327 (mapa rizík H326, bod 6) – pamäť čísel (nonce) posledných prijatých rámcov.**
///
/// Odpoveď zberača sa šifruje kľúčom odpovedí s **číslom požiadavky** ([`zber::odpoved`]). Kto v domácej sieti
/// zachytí rámec krabičky a pošle ho znova, dostal by druhú odpoveď pod tou istou dvojicou (kľúč, číslo) – a pri
/// inom obsahu odpovede (iný čas, iná ponuka) sa dvojité použitie čísla dá zneužiť (RFC 8439, kap. 4: číslo sa
/// pri jednom kľúči nesmie opakovať). Zberač si preto pamätá posledných [`PamatNonce::NAJVIAC`] čísel overených
/// rámcov a rámec s už videným číslom **zahodí bez odpovede**. Poctivé strany číslo nikdy neopakujú: krabička ho
/// berie z `/dev/urandom` pri každom odoslaní, záložný zberač má náhodný základ a počítadlo.
///
/// Hranice (ostávajú): pamäť je len v pamäti procesu – po reštarte zberača alebo po viac než
/// [`PamatNonce::NAJVIAC`] ďalších rámcoch sa starý rámec dá zopakovať znova. Úplná oprava je odvodiť kľúč odpovede
/// aj z čísla požiadavky a dať odpovedi vlastné číslo (zmena protokolu na oboch stranách).
#[derive(Debug, Default)]
pub struct PamatNonce {
    vnutri: std::sync::Mutex<PamatNonceVnutri>,
}

#[derive(Debug, Default)]
struct PamatNonceVnutri {
    videne: std::collections::BTreeSet<[u8; 12]>,
    poradie: std::collections::VecDeque<[u8; 12]>,
    odmietnute: u64,
}

impl PamatNonce {
    /// Koľko posledných čísel sa pamätá (12 B každé – spolu pod 3 MB aj s réžiou).
    pub const NAJVIAC: usize = 65_536;

    /// Zapamätá číslo overeného rámca. `true` = nové (rámec sa spracuje), `false` = už videné (opakovaný rámec).
    pub fn nove(&self, nonce: &[u8; 12]) -> bool {
        self.nove_s(nonce, Self::NAJVIAC)
    }

    fn nove_s(&self, nonce: &[u8; 12], najviac: usize) -> bool {
        // otrávený zámok (panika iného vlákna): pamäť ostáva platná – množina a rad sa menia spolu
        let mut p = self.vnutri.lock().unwrap_or_else(|e| e.into_inner());
        if !p.videne.insert(*nonce) {
            p.odmietnute += 1;
            return false;
        }
        p.poradie.push_back(*nonce);
        while p.poradie.len() > najviac {
            if let Some(stare) = p.poradie.pop_front() {
                p.videne.remove(&stare);
            }
        }
        true
    }

    /// Koľko opakovaných rámcov sa doteraz odmietlo.
    pub fn odmietnute(&self) -> u64 {
        self.vnutri.lock().unwrap_or_else(|e| e.into_inner()).odmietnute
    }
}

impl std::fmt::Debug for Zberac {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Zberac").field("sklad", &self.sklad).finish_non_exhaustive()
    }
}

/// Otvorí sokety (pri chybe – napríklad obsadený port – vráti chybu hneď) a spustí vlákna. Vráti skutočné
/// porty (pri porte 0 ich pridelí systém – skúšky).
pub fn spusti(z: Arc<Zberac>, n: &Nastavenie) -> std::io::Result<(u16, u16)> {
    // R264: nový zberač po samoaktualizácii chvíľu počká, kým starý uvoľní porty
    let naslednik = std::env::var_os(crate::aktualizacia::NASLEDNIK).is_some();
    let udp = viaz(|| UdpSocket::bind((n.adresa, n.port_hladania)), naslednik)?;
    // Windows doručí správu na skupinovú adresu len soketu, ktorý sa k nej pripojil – na každom rozhraní
    // (číslo rozhrania nepoznáme, preto skúsime prvých 128; neexistujúce vrátia chybu)
    if n.adresa == IpAddr::V6(Ipv6Addr::UNSPECIFIED) {
        let vsetky = Ipv6Addr::new(0xff02, 0, 0, 0, 0, 0, 0, 1);
        for i in 0..128 {
            let _ = udp.join_multicast_v6(&vsetky, i);
        }
    }
    let tcp = viaz(|| TcpListener::bind((n.adresa, n.port_prenosu)), naslednik)?;
    let port_prenosu = tcp.local_addr()?.port();
    let port_hladania = udp.local_addr()?.port();
    let z_hladanie = z.clone();
    std::thread::Builder::new().name("hladanie".into()).spawn(move || {
        let mut b = [0u8; 512];
        loop {
            let Ok((d, od)) = udp.recv_from(&mut b) else { continue };
            let server_nazive = z_hladanie.server_nazive.load(std::sync::atomic::Ordering::Relaxed);
            if b[..d].starts_with(crate::synchronizacia::HLADAM_SERVER.as_bytes()) {
                if z_hladanie.server {
                    let _ = udp.send_to(
                        format!("{} {port_prenosu}", crate::synchronizacia::SOM_SERVER).as_bytes(),
                        od,
                    );
                }
            } else if b[..d].starts_with(zber::HLADAM.as_bytes()) && (z_hladanie.server || !server_nazive) {
                let _ = udp.send_to(format!("{} {port_prenosu}", zber::SOM).as_bytes(), od);
            }
        }
    })?;
    std::thread::Builder::new().name("prenos".into()).spawn(move || {
        for spojenie in tcp.incoming().flatten() {
            let z = z.clone();
            let _ = std::thread::Builder::new().name("spojenie".into()).spawn(move || obsluz(&z, spojenie));
        }
    })?;
    Ok((port_hladania, port_prenosu))
}

/// Otvorí soket; nástupca po samoaktualizácii skúša až 20 s (starý zberač práve končí).
fn viaz<T>(f: impl Fn() -> std::io::Result<T>, naslednik: bool) -> std::io::Result<T> {
    let od = std::time::Instant::now();
    loop {
        match f() {
            Err(e) if naslednik && od.elapsed() < Duration::from_secs(20) => {
                let _ = e;
                std::thread::sleep(Duration::from_millis(250));
            }
            r => return r,
        }
    }
}

/// R264: verzia krabičky – posledné slovo poľa `verzia` (karta posiela krátky odtlačok commitu).
fn verzia_krabicky(s: &Sprava) -> &str {
    s.pole("verzia").and_then(|v| v.split_whitespace().last()).unwrap_or("")
}

/// H505: pýta sa niekto, kto prijme len balík podpísaný vydavateľom (`podpis=1` – krabička a zberač na PC od H505)?
fn len_podpisane(s: &Sprava) -> bool {
    s.pole(sklenik_korene::podpis_balika::POLE) == Some("1")
}

/// R264: ponuka aktualizácie pre krabičku, ktorá ju vie prijať (`aktualizacia=1`) – text za „ok“.
fn ponuka(z: &Zberac, s: &Sprava) -> String {
    if s.pole("aktualizacia") != Some("1") {
        return String::new();
    }
    let arch = s.pole("arch").unwrap_or("");
    let cas = s.pole("cas").and_then(|c| c.parse().ok()).unwrap_or(0);
    let verzia = verzia_krabicky(s);
    let Some(b) = z.ponuky.ponuka("klic", arch, verzia, cas, len_podpisane(s)) else { return String::new() };
    let kto = z.sklad.kto(s);
    // A 3. 12. 2026: krabičke s plnou kartou sa balík, ktorý sa nezmestí, neponúka (starý KLÍČ by kartu zaplnil znova)
    if let Some(dovod) = z.ponuky.nezmesti_sa(&kto, &b, verzia) {
        if z.ponuky.prvy_raz(&kto, &format!("miesto {}", b.verzia)) {
            (z.hlas)(&format!("{kto}: aktualizáciu {} neponúkam – {dovod}", b.verzia));
        }
        return String::new();
    }
    // H328: postupné nasadenie – najprv jedna skúšobná krabička, ostatné po jej samomeraní a čase bez chyby
    let (smie, riadky) = z.ponuky.nasadenie_dovoli(&kto, &b, crate::nasadenie::teraz_s());
    for r in riadky {
        let _ = z.sklad.zapis_do_prehladu(&format!("{} · {r}", crate::sklad::cas_text((z.cas)())));
        (z.hlas)(&r);
    }
    if let Err(dovod) = smie {
        // dôvod bez čísel minút sa do denníka píše raz (inak by riadok pribúdal pri každej otázke)
        let druh: String = dovod.chars().filter(|c| !c.is_ascii_digit()).collect();
        if z.ponuky.prvy_raz(&kto, &format!("nasadenie {} {druh}", b.verzia)) {
            (z.hlas)(&format!("{kto}: aktualizáciu {} zatiaľ neponúkam – {dovod} (H328)", b.verzia));
        }
        return String::new();
    }
    if z.ponuky.prvy_raz(&kto, &b.verzia) {
        (z.hlas)(&format!(
            "{kto}: ponúkam aktualizáciu {verzia} → {} ({:.1} MB, R264)",
            b.verzia,
            b.spolu() as f64 / 1_048_576.0
        ));
    }
    format!(" nova={}", b.verzia)
}

/// R264: žiadosť krabičky o súbory aktualizácie – odpoveď bajtmi.
fn ziadost_bajty(z: &Zberac, s: &Sprava) -> Result<Vec<u8>, String> {
    let (druh, arch, verzia) =
        (s.pole("druh").unwrap_or("klic"), s.pole("arch").unwrap_or(""), s.pole("nova").unwrap_or(""));
    match s.pole("ziadost") {
        Some("popis") => z.ponuky.popis(druh, arch, verzia),
        Some("kus") => {
            let cesta = s.pole("subor").unwrap_or("");
            let od: u64 = s.pole("od").and_then(|x| x.parse().ok()).ok_or("bez začiatku kusu")?;
            let kolko: usize = s.pole("kolko").and_then(|x| x.parse().ok()).ok_or("bez dĺžky kusu")?;
            let d = z.ponuky.kus(druh, arch, verzia, cesta, od, kolko)?;
            if od == 0 && cesta == "init" {
                (z.hlas)(&format!("{}: sťahuje aktualizáciu {verzia}", z.sklad.kto(s)));
                if druh == "klic" {
                    z.ponuky.nasadenie.stahuje(&z.sklad.kto(s), verzia, crate::nasadenie::teraz_s());
                }
            }
            Ok(d)
        }
        _ => Err("neznáma žiadosť".into()),
    }
}

/// Riadok o neúspešnej žiadosti o aktualizáciu; chýbajúci podpis (H505) len raz na krabičku a verziu – krabička sa naň
/// pýta opakovane, kým ho vlastník nepridá.
fn chyba_ziadosti(z: &Zberac, s: &Sprava, e: Option<&String>) -> Option<String> {
    let (e, kto) = (e?, z.sklad.kto(s));
    let podpis = s.pole("subor") == Some(sklenik_korene::podpis_balika::SUBOR);
    let pole = |k: &str| s.pole(k).unwrap_or("");
    let raz = || z.ponuky.prvy_raz(&kto, &format!("podpis {} {}", pole("druh"), pole("nova")));
    (!podpis || raz()).then(|| format!("{kto}: aktualizácia – {e}"))
}

/// A18 (4. 12. 2026): žiadosť krabičky o kus skúšobného média podľa odtlačku BLAKE3 – odpoveď bajtmi.
fn media_bajty(z: &Zberac, s: &Sprava) -> Result<Vec<u8>, String> {
    let odtlacok = s.pole("odtlacok").unwrap_or("");
    let od: u64 = s.pole("od").and_then(|x| x.parse().ok()).ok_or("bez začiatku kusu")?;
    let kolko: usize = s.pole("kolko").and_then(|x| x.parse().ok()).ok_or("bez dĺžky kusu")?;
    z.ponuky.kus_media(odtlacok, od, kolko)
}

/// H430 (D): krabička sa pýta na týždenný zoznam rádií so svojím odtlačkom – rovnaký = prázdna odpoveď, inak
/// najnovší `_radia\RADIA-*.TXT`; do okna raz na krabičku a odtlačok, len počet staníc a veľkosť.
fn obsluz_radia(z: &Zberac, kluc: &[u8; 32], nonce: &[u8; 12], sprava: &Sprava) -> (Vec<u8>, Option<String>) {
    let (d, poslane) = crate::radia::odpoved_krabicke(&z.sklad.koren, sprava);
    let kto = z.sklad.kto(sprava);
    let popis = poslane.filter(|(o, _)| z.ponuky.prvy_raz(&kto, &format!("radia {o}"))).map(|(o, p)| {
        format!(
            "{kto}: rádiá – týždenný zoznam odovzdaný ({p}, odtlačok {})",
            sklenik_korene::domov::kratky(&o)
        )
    });
    (zber::odpoved_bajty(kluc, nonce, Ok(&d)), popis)
}

/// **H460:** uložená knižnica titulov S3 ([`crate::kniznica_s3`]) – do okna len veľkosť, raz na krabičku a popis.
fn obsluz_kniznice(
    z: &Zberac,
    kluc: &[u8; 32],
    nonce: &[u8; 12],
    sprava: &Sprava,
) -> (Vec<u8>, Option<String>) {
    let kto = z.sklad.kto(sprava);
    match crate::kniznica_s3::odpoved_krabicke(&z.sklad.koren, &sprava.obsah, z.server) {
        Ok((d, popis)) => {
            let popis = popis.map(|p| format!("{kto}: {p}")).filter(|t| z.ponuky.prvy_raz(&kto, t));
            (zber::odpoved_bajty(kluc, nonce, Ok(&d)), popis)
        }
        Err(e) => (
            zber::odpoved_bajty(kluc, nonce, Err(&e)),
            Some(format!("{kto}: knižnica S3 – odmietnuté ({e})")),
        ),
    }
}

/// **H511:** plagáty domácnosti ([`crate::plagaty`]) – do okna len počty.
fn obsluz_plagaty(
    z: &Zberac,
    kluc: &[u8; 32],
    nonce: &[u8; 12],
    sprava: &Sprava,
) -> (Vec<u8>, Option<String>) {
    let teraz = crate::nasadenie::teraz_s();
    match crate::plagaty::odpoved_krabicke(&z.sklad.koren, &sprava.obsah, z.server, teraz) {
        Ok((d, popis)) => (zber::odpoved_bajty(kluc, nonce, Ok(&d)), popis),
        Err(e) => {
            let kto = z.sklad.kto(sprava);
            let t = format!("{kto}: plagáty – odmietnuté ({e})");
            (zber::odpoved_bajty(kluc, nonce, Err(&e)), Some(t).filter(|t| z.ponuky.prvy_raz(&kto, t)))
        }
    }
}

/// **H484:** pozadia šetriča Filmy pre krabičku v domácej sieti ([`sklenik_korene::pozadia_tmdb::odpoved_zberaca`]) –
/// do okna len počet pri novom indexe, raz na krabičku.
fn obsluz_pozadia(
    z: &Zberac,
    kluc: &[u8; 32],
    nonce: &[u8; 12],
    sprava: &Sprava,
) -> (Vec<u8>, Option<String>) {
    let kto = z.sklad.kto(sprava);
    let dir = crate::pozadia_tmdb::priecinok(&z.sklad.koren);
    match sklenik_korene::pozadia_tmdb::odpoved_zberaca(&dir, &sprava.obsah) {
        Ok((d, popis)) => {
            let popis = popis.map(|p| format!("{kto}: {p}")).filter(|t| z.ponuky.prvy_raz(&kto, t));
            (zber::odpoved_bajty(kluc, nonce, Ok(&d)), popis)
        }
        Err(e) => (
            zber::odpoved_bajty(kluc, nonce, Err(&e)),
            Some(format!("{kto}: pozadia šetriča – žiadosť odmietnutá ({e})")),
        ),
    }
}

fn obsluz(z: &Zberac, mut t: TcpStream) {
    let od = t.peer_addr().map(|a| a.to_string()).unwrap_or_default();
    let _ = t.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = t.set_write_timeout(Some(Duration::from_secs(30)));
    // jedno spojenie môže niesť viac rámcov za sebou
    while let Ok(ramec) = zber::citaj_ramec(&mut t) {
        let Some(kluc) = (z.kluc)() else {
            (z.hlas)(&format!("{od}: kľúč domácnosti ešte nie je – najprv zapíšte kartu Zapisovačom"));
            return;
        };
        let (nonce, data) = match zber::rozbal(&kluc, &ramec) {
            Ok(x) => x,
            Err(e) => {
                (z.hlas)(&format!("{od}: {e}"));
                return;
            }
        };
        // H327: rámec s už videným číslom (nonce) je opakovaný – žiadna odpoveď (druhá odpoveď by použila ten istý
        // kľúč a číslo), nič sa neukladá; do okna prvý a potom každý stý, aby sa denník nedal zahltiť
        if !z.nonce.nove(&nonce) {
            let n = z.nonce.odmietnute();
            if n == 1 || n.is_multiple_of(100) {
                (z.hlas)(&format!(
                    "{od}: opakovaný rámec (rovnaké číslo správy) – odmietnutý bez odpovede (H327, spolu {n})"
                ));
            }
            return;
        }
        let sprava = match Sprava::z_bajtov(&data) {
            Ok(s) => s,
            Err(e) => {
                let _ = t.write_all(&zber::odpoved(&kluc, &nonce, &format!("chyba {e}")));
                (z.hlas)(&format!("{od}: {e}"));
                return;
            }
        };
        // A11 (4. 12. 2026): server beží – PC krabičke neodpovedá, len zavrie spojenie. Krabička tak zabudne adresu
        // PC, správu si nechá v rade a pri ďalšom pokuse nájde server (PC na hľadanie vtedy mlčí). 06 RPi 5 sa
        // 4. 12. o 00:14 pripojila k PC, keď sa PC aj server reštartovali naraz, a ostala pri ňom – server ju hlásil
        // ako nedostupnú a neponúkal jej nové verzie.
        if !z.server && z.server_nazive.load(std::sync::atomic::Ordering::Relaxed) {
            let kto = z.sklad.kto(&sprava);
            if z.ponuky.prvy_raz(&kto, "A11 presmerovanie na server") {
                (z.hlas)(&format!(
                    "{kto}: krabičkám odpovedá server – PC spojenie zavrel, krabička nájde server (A11)"
                ));
            }
            return;
        }
        // A3: krabička sa ozvala (nie záložný zberač na PC pri synchronizácii)
        if !matches!(
            sprava.pole("ziadost"),
            Some(
                "zoznam"
                    | "subor"
                    | "odtlacok"
                    | "nahraj"
                    | "ponuka-zberaca"
                    | "popis-zberaca"
                    | "kus-zberaca"
                    | sklenik_korene::sledovanie::ZIADOST_VERZIA
                    | sklenik_korene::sledovanie::ZIADOST_NASTAV
                    | sklenik_korene::domov::ZIADOST_ODTLACOK
                    | sklenik_korene::domov::ZIADOST_NASTAV
                    | sklenik_korene::tematicke::ZIADOST_ODTLACOK
                    | sklenik_korene::tematicke::ZIADOST_NASTAV
                    | crate::krajiny::ZIADOST_ODTLACOK
                    | crate::krajiny::ZIADOST_NASTAV
                    | sklenik_korene::hyfa::ZIADOST_ODTLACOK
                    | sklenik_korene::hyfa::ZIADOST_NASTAV
                    | sklenik_korene::hyfa::ZIADOST_MERANIE
                    | sklenik_korene::rozvrh::ZIADOST_ODTLACOK
                    | sklenik_korene::rozvrh::ZIADOST_NASTAV
            )
        ) {
            // R272: zberač sa nevymení, kým krabičky posielajú
            crate::aktualizacia::zaznamenaj_spravu_krabicky();
            let kto = z.sklad.kto(&sprava);
            let cas = crate::sklad::cas_text((z.cas)());
            if let Some(t) = z.spojenia.ozvala_sa(&kto, std::time::Instant::now(), &cas) {
                let _ = z.sklad.zapis_do_prehladu(&format!("{cas} · {t}"));
                (z.hlas)(&t);
            }
            // H328: nasadenie – skúšobná krabička žije a na ktorej verzii; HOTOVÉ = jej samomeranie dobehlo
            let teraz = crate::nasadenie::teraz_s();
            let mut riadky = z.ponuky.nasadenie.sprava(&kto, verzia_krabicky(&sprava), teraz);
            if sprava.pole("stav") == Some("hotove") {
                riadky.extend(z.ponuky.nasadenie.hotove(&kto, verzia_krabicky(&sprava), teraz));
            }
            for r in riadky {
                let _ = z.sklad.zapis_do_prehladu(&format!("{cas} · {r}"));
                (z.hlas)(&r);
            }
        }
        // R264: žiadosti o aktualizáciu sa neukladajú ako záznamy
        let (ramec, popis) = match sprava.pole("ziadost") {
            Some("popis" | "kus") => {
                let r = ziadost_bajty(z, &sprava);
                let popis = chyba_ziadosti(z, &sprava, r.as_ref().err());
                (zber::odpoved_bajty(&kluc, &nonce, r.as_deref().map_err(String::as_str)), popis)
            }
            // A18: skúšobné médiá podľa odtlačku (krabička s KLÍČOM od A18, po potvrdení verzie); chyba do okna raz
            Some(sklenik_korene::media::ZIADOST) => {
                let r = media_bajty(z, &sprava);
                let kto = z.sklad.kto(&sprava);
                let popis = r
                    .as_ref()
                    .err()
                    .filter(|e| z.ponuky.prvy_raz(&kto, &format!("media {e}")))
                    .map(|e| format!("{kto}: skúšobné médiá (A18) – {e}"));
                (zber::odpoved_bajty(&kluc, &nonce, r.as_deref().map_err(String::as_str)), popis)
            }
            Some("ponuka") => (zber::odpoved(&kluc, &nonce, &format!("ok{}", ponuka(z, &sprava))), None),
            Some(sklenik_korene::problem::ZIADOST) => crate::problemy::obsluz(z, &kluc, &nonce, &sprava),
            // H17: krabička si pýta nastavenie služby sledovania pozretého (celé len pri vyššej verzii); do okna len
            // verzia a stav, raz na krabičku a verziu – nikdy adresa ani token
            Some(sklenik_korene::sledovanie::ZIADOST) => {
                let (d, popis) = crate::sledovanie::odpoved_krabicke(z.sledovanie.as_deref(), &sprava);
                let kto = z.sklad.kto(&sprava);
                let popis = popis
                    .filter(|p| z.ponuky.prvy_raz(&kto, &format!("sledovanie {p}")))
                    .map(|p| format!("{kto}: služba sledovania pozretého – nastavenie odovzdané ({p})"));
                (zber::odpoved_bajty(&kluc, &nonce, Ok(&d)), popis)
            }
            // H17: PC sa pýta na verziu nastavenia servera a posiela novšie (len server ho prijme)
            Some(sklenik_korene::sledovanie::ZIADOST_VERZIA) if z.server => {
                let v = z.sledovanie.as_deref().map_or(0, crate::sledovanie::verzia);
                (zber::odpoved(&kluc, &nonce, &format!("ok verzia={v}")), None)
            }
            Some(sklenik_korene::sledovanie::ZIADOST_NASTAV) if z.server => {
                match z.sledovanie.as_deref().map(|p| crate::sledovanie::prijmi_od_pc(p, &sprava.obsah)) {
                    Some(Ok((v, ulozene))) => (
                        zber::odpoved(&kluc, &nonce, &format!("ok verzia={v}")),
                        ulozene
                            .map(|p| format!("služba sledovania pozretého: nastavenie od PC prijaté ({p})")),
                    ),
                    Some(Err(e)) => (
                        zber::odpoved(&kluc, &nonce, &format!("chyba {e}")),
                        Some(format!("{od}: služba sledovania pozretého – {e}")),
                    ),
                    None => (zber::odpoved(&kluc, &nonce, "chyba priečinok nastavenia nie je známy"), None),
                }
            }
            // H162: krabička sa pýta na balík `_domov` (meno a ikona dlaždíc S2 a S3) so svojím odtlačkom – rovnaký =
            // prázdna odpoveď, inak celý balík; do okna raz na krabičku a odtlačok, bez mena a ikony
            Some(sklenik_korene::domov::ZIADOST) => {
                let (d, poslany) = z.domov.odpoved_krabicke(&z.sklad.koren, z.server, &sprava);
                let kto = z.sklad.kto(&sprava);
                let popis =
                    poslany.filter(|a| z.ponuky.prvy_raz(&kto, &format!("domov {}", a.odtlacok))).map(|a| {
                        format!(
                            "{kto}: domov – balík _domov odovzdaný ({}, odtlačok {})",
                            a.popis,
                            sklenik_korene::domov::kratky(&a.odtlacok)
                        )
                    });
                (zber::odpoved_bajty(&kluc, &nonce, Ok(&d)), popis)
            }
            // H162: PC sa pýta na odtlačok balíka `_domov` servera a posiela iný (len server ho prijme)
            Some(sklenik_korene::domov::ZIADOST_ODTLACOK) if z.server => (
                zber::odpoved(
                    &kluc,
                    &nonce,
                    &format!("ok odtlacok={}", z.domov.odtlacok_servera(&z.sklad.koren)),
                ),
                None,
            ),
            Some(sklenik_korene::domov::ZIADOST_NASTAV) if z.server => {
                match z.domov.prijmi_od_pc(&z.sklad.koren, &sprava.obsah) {
                    Ok((o, ulozene)) => (
                        zber::odpoved(&kluc, &nonce, &format!("ok odtlacok={o}")),
                        ulozene.map(|a| {
                            format!(
                                "domov: balík _domov od PC prijatý ({}, odtlačok {})",
                                a.popis,
                                sklenik_korene::domov::kratky(&a.odtlacok)
                            )
                        }),
                    ),
                    Err(e) => {
                        (zber::odpoved(&kluc, &nonce, &format!("chyba {e}")), Some(format!("{od}: {e}")))
                    }
                }
            }
            // H206: krabička sa pýta na pravidlá tematických zoznamov S3 so svojím odtlačkom – rovnaký = prázdna
            // odpoveď, inak celé pravidlá; do okna raz na krabičku a odtlačok, len veľkosť
            Some(sklenik_korene::tematicke::ZIADOST) => {
                let (d, poslane) = z.tematicke.odpoved_krabicke(&z.sklad.koren, z.server, &sprava);
                let kto = z.sklad.kto(&sprava);
                let popis = poslane
                    .filter(|a| z.ponuky.prvy_raz(&kto, &format!("tematicke {}", a.odtlacok)))
                    .map(|a| {
                        format!(
                            "{kto}: tematické zoznamy – pravidlá odovzdané ({}, odtlačok {})",
                            a.popis,
                            sklenik_korene::domov::kratky(&a.odtlacok)
                        )
                    });
                (zber::odpoved_bajty(&kluc, &nonce, Ok(&d)), popis)
            }
            // H430 (D): krabička sa pýta na týždenný zoznam rádií so svojím odtlačkom – rovnaký = prázdna odpoveď,
            // inak najnovší `_radia\RADIA-*.TXT`; do okna raz na krabičku a odtlačok, len počet staníc a veľkosť
            Some(sklenik_korene::radia::ZIADOST) => obsluz_radia(z, &kluc, &nonce, &sprava),
            // H460: uložená knižnica titulov S3 – nahrá jedna krabička, ostatné stiahnu (do okna len veľkosť)
            Some(sklenik_korene::plagaty_doma::ZIADOST) => obsluz_plagaty(z, &kluc, &nonce, &sprava),
            Some(sklenik_korene::kniznica_s3::ZIADOST) => obsluz_kniznice(z, &kluc, &nonce, &sprava),
            // H337: TV krabička sa pýta na miesto domácnosti pre počasie Domova so svojím odtlačkom – rovnaký =
            // prázdna odpoveď, inak miesto z `_poloha.txt` tohto zberača (aj „nič“); do okna raz na krabičku
            // a odtlačok – nikdy obec ani súradnice
            Some(sklenik_korene::poloha::ZIADOST) => {
                let (d, poslane) = crate::pocasie::odpoved_krabicke(&z.sklad.koren, &sprava);
                let kto = z.sklad.kto(&sprava);
                let popis =
                    poslane.filter(|(o, _)| z.ponuky.prvy_raz(&kto, &format!("poloha {o}"))).map(|(o, p)| {
                        format!(
                            "{kto}: počasie Domova – odovzdané ({p}, odtlačok {})",
                            sklenik_korene::domov::kratky(&o)
                        )
                    });
                (zber::odpoved_bajty(&kluc, &nonce, Ok(&d)), popis)
            }
            // H206: PC sa pýta na odtlačok pravidiel servera a posiela iné (len server ich prijme)
            Some(sklenik_korene::tematicke::ZIADOST_ODTLACOK) if z.server => (
                zber::odpoved(
                    &kluc,
                    &nonce,
                    &format!("ok odtlacok={}", z.tematicke.odtlacok_servera(&z.sklad.koren)),
                ),
                None,
            ),
            Some(sklenik_korene::tematicke::ZIADOST_NASTAV) if z.server => {
                match z.tematicke.prijmi_od_pc(&z.sklad.koren, &sprava.obsah) {
                    Ok((o, ulozene)) => (
                        zber::odpoved(&kluc, &nonce, &format!("ok odtlacok={o}")),
                        ulozene.map(|a| {
                            format!(
                                "tematické zoznamy: pravidlá od PC prijaté ({}, odtlačok {})",
                                a.popis,
                                sklenik_korene::domov::kratky(&a.odtlacok)
                            )
                        }),
                    ),
                    Err(e) => {
                        (zber::odpoved(&kluc, &nonce, &format!("chyba {e}")), Some(format!("{od}: {e}")))
                    }
                }
            }
            // H306: krabička sa pýta na pokyn pre Hýfu (okno prednosti, merania internetu, koordinácia filmov) – raz
            // za 2 min; do denníka merača len pri zmene výpočtu. H334: pýta sa každá TV krabička (aj bez Hýfy) –
            // pokyn nesie režim Hýfy na diaľku podľa čísla krabičky (`hyfa_krabicky=` v HYFA.TXT)
            Some(sklenik_korene::hyfa::ZIADOST) => {
                let kto = z.sklad.kto(&sprava);
                let c = (z.cas)();
                let (t, riadky) = z.internet.pokyn_krabicke(&z.sklad.koren, z.server, c, &kto, &sprava);
                for r in riadky {
                    let _ = crate::internet::zapis(&z.sklad.koren, c, crate::internet::zdroj(z.server), &r);
                }
                (zber::odpoved_bajty(&kluc, &nonce, Ok(t.as_bytes())), None)
            }
            // H306: PC sa pýta na odtlačok HYFA.TXT servera a posiela iný (len server ho prijme)
            Some(sklenik_korene::hyfa::ZIADOST_ODTLACOK) if z.server => (
                zber::odpoved(
                    &kluc,
                    &nonce,
                    &format!("ok odtlacok={}", z.internet.hyfa.odtlacok_servera(&z.sklad.koren)),
                ),
                None,
            ),
            Some(sklenik_korene::hyfa::ZIADOST_NASTAV) if z.server => {
                match z.internet.hyfa.prijmi_od_pc(&z.sklad.koren, &sprava.obsah) {
                    Ok((o, ulozene)) => (
                        zber::odpoved(&kluc, &nonce, &format!("ok odtlacok={o}")),
                        ulozene.map(|p| format!("HYFA.TXT od PC prijatý ({p}) – H306")),
                    ),
                    Err(e) => {
                        (zber::odpoved(&kluc, &nonce, &format!("chyba {e}")), Some(format!("{od}: {e}")))
                    }
                }
            }
            // H335: PC sa pýta na odtlačok ROZVRH.TXT servera a posiela iný (len server ho prijme)
            Some(sklenik_korene::rozvrh::ZIADOST_ODTLACOK) if z.server => (
                zber::odpoved(
                    &kluc,
                    &nonce,
                    &format!("ok odtlacok={}", crate::rozvrh::ROZVRH.odtlacok_servera(&z.sklad.koren)),
                ),
                None,
            ),
            Some(sklenik_korene::rozvrh::ZIADOST_NASTAV) if z.server => {
                match crate::rozvrh::ROZVRH.prijmi_od_pc(&z.sklad.koren, &sprava.obsah) {
                    Ok((o, ulozene)) => (
                        zber::odpoved(&kluc, &nonce, &format!("ok odtlacok={o}")),
                        ulozene.map(|p| format!("ROZVRH.TXT od PC prijatý ({p}) – H335")),
                    ),
                    Err(e) => {
                        (zber::odpoved(&kluc, &nonce, &format!("chyba {e}")), Some(format!("{od}: {e}")))
                    }
                }
            }
            // H306: PC ohlasuje meranie internetu – server mu odpovie „obsadene“, keď práve meria sám
            Some(sklenik_korene::hyfa::ZIADOST_MERANIE) if z.server => {
                (zber::odpoved(&kluc, &nonce, &z.internet.ohlasenie_pc(&sprava)), None)
            }
            // H212: krabička vlastníka posiela výťah verejných zoznamov – zberač, ktorý krabičkám odpovedá (server, PC
            // bez servera), zapíše súbory do `_verejne-zoznamy`; do okna len počty (nikdy mená zoznamov ani titulov)
            Some(sklenik_korene::verejne::ZIADOST) => {
                let kto = z.sklad.kto(&sprava);
                match crate::verejne::prijmi(&z.sklad.koren, &sprava.obsah) {
                    Ok(p) => (
                        zber::odpoved_bajty(&kluc, &nonce, Ok(p.odpoved().as_bytes())),
                        Some(format!("{kto}: verejné zoznamy prijaté – {}", p.popis())),
                    ),
                    Err(e) => (
                        zber::odpoved_bajty(&kluc, &nonce, Err(&e)),
                        Some(format!("{kto}: verejné zoznamy odmietnuté – {e}")),
                    ),
                }
            }
            // H217: krabička sa pýta na krajiny pôvodu svojich titulov (len čísla IMDb a TMDB) – odpoveď z pamäte
            // `_krajiny`; neznáme server hľadá na pozadí. Do okna len počty, raz na krabičku a počty
            Some(sklenik_korene::krajiny::ZIADOST) => {
                let kto = z.sklad.kto(&sprava);
                match crate::krajiny::odpoved_krabicke(
                    &z.sklad.koren,
                    &sprava.obsah,
                    z.server,
                    z.sledovanie.as_deref(),
                    // H428: novší KLÍČ chce aj jazyk originálu a anglický názov
                    sprava.pole(sklenik_korene::jazyky::POLE_ZIADOSTI) == Some("1"),
                ) {
                    Ok((d, p)) => {
                        let popis = Some(format!("{kto}: krajiny pôvodu – {}", p.popis()))
                            .filter(|t| z.ponuky.prvy_raz(&kto, t));
                        (zber::odpoved_bajty(&kluc, &nonce, Ok(&d)), popis)
                    }
                    Err(e) => (
                        zber::odpoved_bajty(&kluc, &nonce, Err(&e)),
                        Some(format!("{kto}: krajiny pôvodu – žiadosť odmietnutá ({e})")),
                    ),
                }
            }
            // H252: krabička v LAN berie hotové obrázky šetriča zo `_setrice\<balík>\` (jeden na žiadosť); do okna nič
            // (každú minútu – len chyby)
            Some(sklenik_korene::setrice::ZIADOST_OBRAZOK) => {
                // H335: výber pre krabičky podľa stratégie rozvrhu – strop balíka a mesačná výmena (krabička len
                // kopíruje hotové súbory; čo vyradí zo svojej karty, povie zberač)
                let st = crate::rozvrh::ROZVRH.rozvrh(&z.sklad.koren, z.server).strategia;
                let c = (z.cas)();
                match sklenik_korene::setrice::odpoved_obrazka_s(
                    &crate::setrice::priecinok(&z.sklad.koren),
                    &sprava.obsah,
                    &sklenik_korene::setrice::Vyber::podla(st.na_krabicke, st.vymena_mesacne, c.0, c.1),
                ) {
                    Ok(d) => (zber::odpoved_bajty(&kluc, &nonce, Ok(&d)), None),
                    Err(e) => {
                        let kto = z.sklad.kto(&sprava);
                        (
                            zber::odpoved_bajty(&kluc, &nonce, Err(&e)),
                            Some(format!("{kto}: šetrič – obrázok ({e})")),
                        )
                    }
                }
            }
            // H484: pozadia šetriča Filmy zo `_setric-pozadia` – index bez názvov, potom po jednom obrázku
            Some(sklenik_korene::pozadia_tmdb::ZIADOST) => obsluz_pozadia(z, &kluc, &nonce, &sprava),
            // H252: krabička posiela výsledky detailov S3 (id → TMDB, IMDb; kľúč servera bez adresy) a dostane
            // výsledky ostatných krabičiek – do okna len počty, raz na krabičku a počty
            Some(sklenik_korene::oznacenia_s3::ZIADOST) => {
                let kto = z.sklad.kto(&sprava);
                match crate::oznacenia_s3::odpoved_krabicke(&z.sklad.koren, &sprava.obsah, z.server) {
                    Ok((d, p)) => {
                        let popis = Some(format!("{kto}: označenia S3 – {}", p.popis()))
                            .filter(|t| p.zapisane > 0 && z.ponuky.prvy_raz(&kto, t));
                        (zber::odpoved_bajty(&kluc, &nonce, Ok(&d)), popis)
                    }
                    Err(e) => (
                        zber::odpoved_bajty(&kluc, &nonce, Err(&e)),
                        Some(format!("{kto}: označenia S3 – žiadosť odmietnutá ({e})")),
                    ),
                }
            }
            // H217: PC sa pýta na odtlačok nastavenia krajín servera a posiela iné (len server ho prijme); token sa
            // nikde nevypíše
            Some(crate::krajiny::ZIADOST_ODTLACOK) if z.server => (
                zber::odpoved(&kluc, &nonce, &format!("ok odtlacok={}", crate::krajiny::odtlacok_servera())),
                None,
            ),
            Some(crate::krajiny::ZIADOST_NASTAV) if z.server => {
                match crate::krajiny::prijmi_od_pc(&sprava.obsah) {
                    Ok((o, popis)) => (
                        zber::odpoved(&kluc, &nonce, &format!("ok odtlacok={o}")),
                        Some(format!("krajiny pôvodu: nastavenie od PC prijaté ({popis})")),
                    ),
                    Err(e) => {
                        (zber::odpoved(&kluc, &nonce, &format!("chyba {e}")), Some(format!("{od}: {e}")))
                    }
                }
            }
            // A11: záložný zberač (zrkadlo) na PC sa synchronizuje so serverom
            Some("zoznam" | "subor" | "odtlacok") if z.server => {
                let r = crate::synchronizacia::odpoved_bajty(&z.sklad.koren, &sprava);
                (zber::odpoved_bajty(&kluc, &nonce, r.as_deref().map_err(String::as_str)), None)
            }
            // R272: zberač na PC si zo servera prevezme novú verziu zberača pre Windows
            Some("ponuka-zberaca") if z.server => {
                let (arch, verzia) = (sprava.pole("arch").unwrap_or(""), sprava.pole("verzia").unwrap_or(""));
                let cas = sprava.pole("cas").and_then(|c| c.parse().ok()).unwrap_or(0);
                let t = z
                    .ponuky
                    .ponuka("zberac", arch, verzia, cas, len_podpisane(&sprava))
                    .map_or("ok".into(), |b| format!("ok nova={}", b.verzia));
                (zber::odpoved(&kluc, &nonce, &t), None)
            }
            Some("popis-zberaca" | "kus-zberaca") if z.server => {
                let (arch, verzia) = (sprava.pole("arch").unwrap_or(""), sprava.pole("nova").unwrap_or(""));
                let r = if sprava.pole("ziadost") == Some("popis-zberaca") {
                    z.ponuky.popis("zberac", arch, verzia)
                } else {
                    let od = sprava.pole("od").and_then(|x| x.parse().ok()).unwrap_or(0);
                    let kolko = sprava.pole("kolko").and_then(|x| x.parse().ok()).unwrap_or(0);
                    z.ponuky.kus("zberac", arch, verzia, sprava.pole("subor").unwrap_or(""), od, kolko)
                };
                (zber::odpoved_bajty(&kluc, &nonce, r.as_deref().map_err(String::as_str)), None)
            }
            Some("nahraj") if z.server => {
                match crate::synchronizacia::nahraj(&z.sklad.koren, &z.sklad.zoznam, &sprava) {
                    Ok(t) => (zber::odpoved(&kluc, &nonce, &t), None),
                    Err(e) => (
                        zber::odpoved(&kluc, &nonce, &format!("chyba {e}")),
                        Some(format!("{od}: záložný zberač – {e}")),
                    ),
                }
            }
            Some("hlasenie") => {
                let kto = z.sklad.kto(&sprava);
                let text = sprava.pole("text").unwrap_or("").to_string();
                let _ = z
                    .sklad
                    .zapis_do_prehladu(&format!("{} · {kto} · {text}", crate::sklad::cas_text((z.cas)())));
                if let Some(b) = crate::aktualizacia::volne_z_kontroly(&text) {
                    z.ponuky.volne_miesto(&kto, b);
                }
                if let Some(v) = crate::aktualizacia::plna_karta(&text) {
                    z.ponuky.plna_karta(
                        &kto,
                        crate::aktualizacia::BezMiesta {
                            zlyhana: v.into(),
                            velkost: None,
                            verzia_krabicky: None,
                        },
                    );
                }
                // H328: nasadenie – potvrdenie, návrat verzie a chyby skúšobnej krabičky
                let mut nasadenie = z.ponuky.nasadenie.hlasenie(&kto, &text, crate::nasadenie::teraz_s());
                // A3b: štart krabičky bez ohláseného reštartu (vypnutie, výpadok napájania, pád)
                let teraz = std::time::Instant::now();
                if crate::spojenia::ZNAKY_RESTARTU.iter().any(|z| text.contains(z)) {
                    z.spojenia.ohlaseny_restart(&kto, teraz);
                } else if text.starts_with(crate::spojenia::ZNAK_STARTU)
                    && let Some(t) = z.spojenia.start(&kto, teraz)
                {
                    let _ =
                        z.sklad.zapis_do_prehladu(&format!("{} · {t}", crate::sklad::cas_text((z.cas)())));
                    // H306: štart bez ohláseného reštartu → súhrn chýb
                    let _ = crate::chyby::spojenie(&z.sklad.koren, (z.cas)(), &t, true);
                    (z.hlas)(&t);
                    // H328: na skúšobnej krabičke je to chyba (čas bez chyby odznova)
                    nasadenie.extend(z.ponuky.nasadenie.hlasenie(&kto, &t, crate::nasadenie::teraz_s()));
                }
                for r in nasadenie {
                    let _ =
                        z.sklad.zapis_do_prehladu(&format!("{} · {r}", crate::sklad::cas_text((z.cas)())));
                    (z.hlas)(&r);
                }
                // H301, H308: riadky robota a Hýfy do denníka dňa – `ROBOT_DENNIK_*`, `HYFA_DENNIK_*` (súhrn po
                // polnoci – `robot::dokonci_suhrny`)
                if crate::robot::je_riadok(&text) {
                    let _ = crate::robot::zapis(&z.sklad.koren, (z.cas)(), &kto, &text);
                }
                // H306: pasívne meranie internetu (FILM_SIET_TEPLO) a súhrn chýb a anomálií (CHYBY_*)
                z.internet.hlasenie(&kto, &text);
                let _ = crate::chyby::zapis(&z.sklad.koren, (z.cas)(), &kto, &text);
                // H217: krabička prehráva (riadky FILM_…) – hľadanie krajín počká na pokoj
                if text.contains("FILM_") {
                    crate::krajiny::cinnost_krabicky();
                }
                (zber::odpoved(&kluc, &nonce, "ok"), Some(format!("{kto}: {text}")))
            }
            Some(x) => (zber::odpoved(&kluc, &nonce, &format!("chyba neznáma žiadosť {x}")), None),
            None => match z.sklad.prijmi(&sprava, (z.cas)()) {
                Ok((_, popis)) => {
                    // H217: krabička meria – hľadanie krajín počká na pokoj
                    crate::krajiny::cinnost_krabicky();
                    (zber::odpoved(&kluc, &nonce, &format!("ok{}", ponuka(z, &sprava))), Some(popis))
                }
                Err(e) => (
                    zber::odpoved(&kluc, &nonce, &format!("chyba {e}")),
                    Some(format!("{od}: uloženie zlyhalo – {e}")),
                ),
            },
        };
        // R253: najprv potvrdenie krabičke, až potom riadok do okna – zaseknuté okno (Windows zastaví výpis,
        // keď v ňom používateľ označuje text) nesmie zastaviť prenos (X96 27. 11.: záznam uložený, potvrdenie
        // neodišlo, HOTOVÉ ostalo v rade krabičky)
        let poslane = t.write_all(&ramec);
        if let Some(p) = popis {
            (z.hlas)(&p);
        }
        if poslane.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod testy_h327 {
    use super::PamatNonce;

    fn cislo(n: u32) -> [u8; 12] {
        let mut c = [0u8; 12];
        c[..4].copy_from_slice(&n.to_le_bytes());
        c
    }

    /// Opakované číslo sa odmietne; pamäť má strop a najstaršie čísla z nej vypadnú (potom by prešli znova –
    /// známa hranica, pozri opis [`PamatNonce`]).
    #[test]
    fn h327_pamat_cisel_sprav() {
        let p = PamatNonce::default();
        assert!(p.nove(&cislo(1)));
        assert!(p.nove(&cislo(2)));
        assert!(!p.nove(&cislo(1)), "opakované číslo");
        assert!(!p.nove(&cislo(2)));
        assert_eq!(p.odmietnute(), 2);
        // strop: s pamäťou na 3 čísla štvrté vytlačí prvé
        let p = PamatNonce::default();
        for n in 1..=3 {
            assert!(p.nove_s(&cislo(n), 3));
        }
        assert!(!p.nove_s(&cislo(1), 3), "ešte v pamäti");
        assert!(p.nove_s(&cislo(4), 3));
        assert!(p.nove_s(&cislo(1), 3), "najstaršie vypadlo");
        assert!(!p.nove_s(&cislo(3), 3) && !p.nove_s(&cislo(4), 3));
        // odmietnuté číslo pamäť nezväčšuje
        let v = p.vnutri.lock().unwrap();
        assert_eq!((v.videne.len(), v.poradie.len()), (3, 3));
    }
}
