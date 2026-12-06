//! **Príkazy** (`mpv_command`, `mpv_command_string`, `mpv_command_node`) podľa DOCS/man/input.rst: zoznam skladieb
//! (`loadfile`, `loadlist`, `playlist-*`, `stop`), posun (`seek`), vlastnosti (`set`, `add`, `cycle`, `multiply`,
//! `cycle-values`, `change-list`), titulky (`sub-add`, `sub-remove`, `sub-reload` – [`crate::titulky`]),
//! `screenshot-raw`, `quit`. Príkazy bez účinku v LÝRE (OSD, skripty, klávesy) sa
//! prijmú bez chyby; neznáme dajú `MPV_ERROR_COMMAND` a zapíšu sa do záznamu.

use crate::hodnota::{Chyba, Hodnota, cislo_z_textu};
use crate::klient::{
    Klient, Polozka, Stav, Udalost, Uroven, obnov_zoznam, posli, presny_posun, rozober_posun, uloz, zamkni,
};
use crate::prehravac::Ziadost;
use crate::vlastnosti;

/// Predpony príkazov, ktoré na výsledok nemajú vplyv (input.rst „Input Command Prefixes“).
const PREDPONY: [&str; 11] = [
    "osd-auto",
    "no-osd",
    "osd-bar",
    "osd-msg",
    "osd-msg-bar",
    "raw",
    "expand-properties",
    "repeatable",
    "nonrepeatable",
    "async",
    "sync",
];

/// Príkazy, ktoré LÝRA prijme bez účinku (OSD, skripty, vstup, filtre).
const BEZ_UCINKU: [&str; 27] = [
    "ignore",
    "show-text",
    "show-progress",
    "print-text",
    "expand-text",
    "osd-overlay",
    "overlay-add",
    "overlay-remove",
    "script-message",
    "script-message-to",
    "script-binding",
    "keypress",
    "keydown",
    "keyup",
    "keybind",
    "mouse",
    "write-watch-later-config",
    "delete-watch-later-config",
    "apply-profile",
    "load-script",
    "enable-section",
    "disable-section",
    "define-section",
    "rescan-external-files",
    "audio-remove",
    "audio-reload",
    "revert-seek",
];

/// Rozdelí reťazec príkazu ako vstup mpv: medzery oddeľujú, „"…"“ s únikmi `\"`, `\\`, `\n`, `\t`, `'…'` doslovne,
/// `#` začína poznámku; `;` ukončí prvý príkaz (ďalšie sa ignorujú).
pub fn rozdel_prikaz(t: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut z = t.chars().peekable();
    loop {
        while z.peek().is_some_and(|c| c.is_whitespace()) {
            z.next();
        }
        let Some(&c) = z.peek() else { break };
        if c == '#' || c == ';' {
            break;
        }
        let mut slovo = String::new();
        if c == '"' {
            z.next();
            while let Some(c) = z.next() {
                match c {
                    '"' => break,
                    '\\' => match z.next() {
                        Some('n') => slovo.push('\n'),
                        Some('t') => slovo.push('\t'),
                        Some(x) => slovo.push(x),
                        None => break,
                    },
                    x => slovo.push(x),
                }
            }
        } else if c == '\'' {
            z.next();
            for c in z.by_ref() {
                if c == '\'' {
                    break;
                }
                slovo.push(c);
            }
        } else {
            while let Some(&c) = z.peek() {
                if c.is_whitespace() || c == ';' {
                    break;
                }
                slovo.push(c);
                z.next();
            }
        }
        v.push(slovo);
    }
    v
}

/// Argumenty z uzla (`mpv_command_node`): pole (reťazce, čísla, príznaky) alebo mapa s `name` a pomenovanými
/// argumentmi v poradí podľa príkazu.
pub fn argumenty_z_uzla(h: &Hodnota) -> Result<Vec<String>, Chyba> {
    let na_text = |v: &Hodnota| match v {
        Hodnota::Text(t) => Ok(t.clone()),
        Hodnota::Cislo(n) => Ok(n.to_string()),
        Hodnota::Desatinne(x) => Ok(format!("{x}")),
        Hodnota::Priznak(b) => Ok(if *b { "yes" } else { "no" }.to_string()),
        _ => Err(Chyba::ZlyParameter),
    };
    match h {
        Hodnota::Pole(p) => p.iter().map(na_text).collect(),
        Hodnota::Mapa(m) => {
            let meno = h.kluc("name").map(na_text).ok_or(Chyba::ZlyParameter)??;
            let poradie: &[&str] = match meno.as_str() {
                "loadfile" => &["url", "flags", "index", "options"],
                "loadlist" => &["url", "flags", "index"],
                "seek" => &["target", "flags"],
                "set" | "add" | "multiply" => &["name", "value"],
                "cycle" => &["name", "value"],
                "screenshot-raw" => &["flags", "format"],
                "playlist-play-index" | "playlist-remove" => &["index"],
                "playlist-move" => &["index1", "index2"],
                "stop" => &["flags"],
                "sub-add" => &["url", "flags", "title", "lang"],
                "sub-remove" | "sub-reload" => &["id"],
                _ => &[],
            };
            let mut v = vec![meno];
            for k in poradie {
                match m.iter().find(|(x, _)| x == k) {
                    Some((_, h)) => v.push(na_text(h)?),
                    None => break,
                }
            }
            Ok(v)
        }
        _ => Err(Chyba::ZlyParameter),
    }
}

/// Príkaz bez predpôn.
fn bez_predpon(a: &[String]) -> &[String] {
    let mut a = a;
    while a.first().is_some_and(|p| PREDPONY.contains(&p.as_str())) {
        a = &a[1..];
    }
    a
}

/// `sub-add`/`sub-reload` so sieťovou adresou – asynchrónne volanie ho vybaví vo vlastnom vlákne.
pub fn je_sietovy_prikaz_titulkov(argumenty: &[String]) -> bool {
    let a = bez_predpon(argumenty);
    let sietova = |u: &str| {
        let m = u.trim().to_ascii_lowercase();
        m.starts_with("http://") || m.starts_with("https://")
    };
    match a.first().map(String::as_str) {
        Some("sub-add") => a.get(1).is_some_and(|u| sietova(u)),
        Some("sub-reload") => true,
        _ => false,
    }
}

/// Adresa zo súboru zoznamu (`loadlist`): `file://` sa zmení na cestu.
fn cesta_suboru(url: &str) -> String {
    crate::zdroj::cesta_z_file_uri(url).unwrap_or_else(|| url.to_string())
}

/// Voľby položky `a=b,c=d` (`loadfile … <options>`).
fn rozober_volby(t: &str) -> Vec<(String, String)> {
    t.split(',')
        .filter_map(|c| c.split_once('=').map(|(k, v)| (k.trim().to_string(), v.trim().to_string())))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

/// Jednoduchý generátor náhody pre `playlist-shuffle` (xorshift64*, semienko z času).
fn zamiesaj<T>(v: &mut [T]) {
    let mut x = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
        | 1;
    for i in (1..v.len()).rev() {
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        let j = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
}

impl Klient {
    /// `mpv_command_string`.
    pub fn prikaz_text(&self, t: &str) -> Result<Hodnota, Chyba> {
        self.prikaz(rozdel_prikaz(t))
    }

    /// `mpv_command` / `mpv_command_ret` – vykoná príkaz; výsledok (uzol) alebo chyba.
    pub fn prikaz(&self, argumenty: Vec<String>) -> Result<Hodnota, Chyba> {
        let a = bez_predpon(&argumenty);
        let Some(meno) = a.first().map(String::as_str) else { return Err(Chyba::ZlyParameter) };
        let arg = |i: usize| a.get(i).map(String::as_str);
        // titulky sa načítajú mimo zámku stavu (súbor, sieť)
        if meno == "sub-add" {
            let r = self.pridaj_titulky(arg(1).ok_or(Chyba::Prikaz)?, arg(2), arg(3), arg(4));
            self.zobud();
            return r;
        }
        if meno == "sub-reload" {
            let r = self.znova_titulky(arg(1));
            self.zobud();
            return r;
        }
        if meno == "screenshot-raw" {
            return self.snimka_obrazovky(arg(1).unwrap_or("video"));
        }
        if meno == "loadlist" {
            // súbor zoznamu sa prečíta hneď (pred odpoveďou – media_kit ho o 5 s zmaže, inventár §7 bod 13)
            let url = arg(1).ok_or(Chyba::ZlyParameter)?;
            let text = std::fs::read_to_string(cesta_suboru(url)).map_err(|e| {
                self.zaznam(Uroven::Chyba, "cplayer", &format!("loadlist {url}: {e}"));
                Chyba::NacitanieZlyhalo
            })?;
            let polozky: Vec<String> = text
                .lines()
                .map(str::trim)
                .filter(|r| !r.is_empty() && !r.starts_with('#'))
                .map(String::from)
                .collect();
            let mut s = zamkni(&self.stav);
            let r = self.vloz(&mut s, polozky, arg(2).unwrap_or("replace"), arg(3), Vec::new());
            drop(s);
            self.zobud();
            return r.map(|_| Hodnota::Nic);
        }
        let mut s = zamkni(&self.stav);
        let r = self.prikaz_v(&mut s, meno, a);
        drop(s);
        self.zobud();
        r
    }

    fn prikaz_v(&self, s: &mut Stav, meno: &str, a: &[String]) -> Result<Hodnota, Chyba> {
        let arg = |i: usize| a.get(i).map(String::as_str);
        match meno {
            "loadfile" => {
                let url = arg(1).ok_or(Chyba::ZlyParameter)?.to_string();
                let priznaky = arg(2).unwrap_or("replace");
                // mpv 0.38+: loadfile <url> [<flags> [<index> [<options>]]]; staršie: <url> [<flags> [<options>]]
                let (index, volby) = match (arg(3), arg(4)) {
                    (Some(i), v) if i.trim().parse::<i64>().is_ok() => (Some(i), v),
                    (Some(v), _) => (None, Some(v)),
                    (None, _) => (None, None),
                };
                let volby = volby.map(rozober_volby).unwrap_or_default();
                let id = self.vloz(s, vec![url], priznaky, index, volby)?;
                Ok(Hodnota::mapa([("playlist_entry_id", Hodnota::Cislo(id))]))
            }
            "stop" => {
                let ponechaj = arg(1).is_some_and(|f| f.split('+').any(|f| f == "keep-playlist"));
                self.zastav(s, ponechaj);
                Ok(Hodnota::Nic)
            }
            "playlist-clear" => {
                // všetko okrem aktuálnej položky (input.rst)
                let aktualna = s.pozicia.and_then(|i| s.zoznam.get(i).cloned());
                s.zoznam.clear();
                s.pred_zamiesanim = None;
                s.pozicia = None;
                if let Some(p) = aktualna {
                    s.zoznam.push(p);
                    s.pozicia = Some(0);
                }
                obnov_zoznam(s);
                Ok(Hodnota::Nic)
            }
            "playlist-remove" => {
                let i = match arg(1).unwrap_or("current") {
                    "current" => s.pozicia.ok_or(Chyba::Prikaz)?,
                    t => t.parse::<usize>().map_err(|_| Chyba::Prikaz)?,
                };
                if i >= s.zoznam.len() {
                    return Err(Chyba::Prikaz);
                }
                s.zoznam.remove(i);
                match s.pozicia {
                    Some(p) if p == i => {
                        // odstránená aktuálna položka: hrá sa tá, ktorá prišla na jej miesto, inak koniec
                        if i < s.zoznam.len() {
                            self.spusti(s, i);
                        } else {
                            self.zastav(s, true);
                        }
                    }
                    Some(p) if p > i => s.pozicia = Some(p - 1),
                    _ => {}
                }
                obnov_zoznam(s);
                Ok(Hodnota::Nic)
            }
            "playlist-move" => {
                let i: usize = arg(1).and_then(|t| t.parse().ok()).ok_or(Chyba::Prikaz)?;
                let j: usize = arg(2).and_then(|t| t.parse().ok()).ok_or(Chyba::Prikaz)?;
                let n = s.zoznam.len();
                if i >= n || j > n {
                    return Err(Chyba::Prikaz);
                }
                let aktualna = s.pozicia.map(|p| s.zoznam[p].id);
                let p = s.zoznam.remove(i);
                let j = if j > i { j - 1 } else { j };
                s.zoznam.insert(j.min(s.zoznam.len()), p);
                s.pozicia = aktualna.and_then(|id| s.zoznam.iter().position(|p| p.id == id));
                obnov_zoznam(s);
                Ok(Hodnota::Nic)
            }
            "playlist-next" | "playlist-prev" => {
                let n = s.zoznam.len();
                let opakuj =
                    s.hodnoty.get("loop-playlist").and_then(Hodnota::ako_text).is_some_and(|t| t != "no");
                let dalsia = match (meno, s.pozicia) {
                    (_, None) if n > 0 => Some(0),
                    ("playlist-next", Some(i)) if i + 1 < n => Some(i + 1),
                    ("playlist-next", Some(_)) if opakuj && n > 0 => Some(0),
                    ("playlist-prev", Some(i)) if i > 0 => Some(i - 1),
                    ("playlist-prev", Some(_)) if opakuj && n > 0 => Some(n - 1),
                    _ => None,
                };
                match dalsia {
                    Some(i) => self.spusti(s, i),
                    None if arg(1) == Some("force") => self.zastav(s, true),
                    None => return Err(Chyba::Prikaz),
                }
                Ok(Hodnota::Nic)
            }
            "playlist-play-index" => {
                match arg(1).unwrap_or("current") {
                    "none" => self.zastav(s, true),
                    "current" => match s.pozicia {
                        Some(i) => self.spusti(s, i),
                        None => return Err(Chyba::Prikaz),
                    },
                    t => {
                        let i: usize = t.parse().map_err(|_| Chyba::Prikaz)?;
                        if i >= s.zoznam.len() {
                            return Err(Chyba::Prikaz);
                        }
                        self.spusti(s, i);
                    }
                }
                Ok(Hodnota::Nic)
            }
            "playlist-shuffle" => {
                if s.pred_zamiesanim.is_none() {
                    s.pred_zamiesanim = Some(s.zoznam.iter().map(|p| p.id).collect());
                }
                let aktualna = s.pozicia.map(|p| s.zoznam[p].id);
                zamiesaj(&mut s.zoznam);
                s.pozicia = aktualna.and_then(|id| s.zoznam.iter().position(|p| p.id == id));
                obnov_zoznam(s);
                Ok(Hodnota::Nic)
            }
            "playlist-unshuffle" => {
                if let Some(poradie) = s.pred_zamiesanim.take() {
                    let aktualna = s.pozicia.map(|p| s.zoznam[p].id);
                    s.zoznam.sort_by_key(|p| poradie.iter().position(|&id| id == p.id).unwrap_or(usize::MAX));
                    s.pozicia = aktualna.and_then(|id| s.zoznam.iter().position(|p| p.id == id));
                    obnov_zoznam(s);
                }
                Ok(Hodnota::Nic)
            }
            "seek" => {
                if !s.subor_otvoreny {
                    return Err(Chyba::Prikaz);
                }
                let (ciel, presny) = rozober_posun(arg(1).ok_or(Chyba::Prikaz)?, arg(2).unwrap_or(""))?;
                // starý tvar: tretí argument „exact“/„keyframes“
                let presny = match arg(3) {
                    Some("exact") => Some(true),
                    Some("keyframes") => Some(false),
                    _ => presny,
                };
                let presny = presny_posun(s, presny);
                posli(s, Ziadost::Posun { ciel, presny });
                Ok(Hodnota::Nic)
            }
            "set" => {
                let m = arg(1).ok_or(Chyba::Prikaz)?;
                let v = arg(2).ok_or(Chyba::Prikaz)?;
                self.nastav_vnutri(s, m, Hodnota::text(v)).map_err(|_| Chyba::Prikaz)?;
                Ok(Hodnota::Nic)
            }
            "add" | "multiply" => {
                let m = arg(1).ok_or(Chyba::Prikaz)?;
                let krok = arg(2).map_or(Some(1.0), cislo_z_textu).ok_or(Chyba::Prikaz)?;
                let stara = s.hodnoty.get(m).cloned().unwrap_or(Hodnota::Nic);
                let nova = match (meno, &stara) {
                    ("add", Hodnota::Cislo(n)) => Hodnota::Cislo(n + krok as i64),
                    ("multiply", Hodnota::Cislo(n)) => Hodnota::Cislo((*n as f64 * krok) as i64),
                    ("add", h) => Hodnota::Desatinne(h.ako_desatinne().ok_or(Chyba::Prikaz)? + krok),
                    (_, h) => Hodnota::Desatinne(h.ako_desatinne().ok_or(Chyba::Prikaz)? * krok),
                };
                let nova = match (m, nova) {
                    // add volume nad maximum sa oreže (ako mpv), zápis inak nesmie zlyhať
                    ("volume", Hodnota::Desatinne(x)) => {
                        let max =
                            s.hodnoty.get("volume-max").and_then(Hodnota::ako_desatinne).unwrap_or(130.0);
                        Hodnota::Desatinne(x.clamp(0.0, max))
                    }
                    (_, h) => h,
                };
                self.nastav_vnutri(s, m, nova).map_err(|_| Chyba::Prikaz)?;
                Ok(Hodnota::Nic)
            }
            "cycle" => {
                let m = arg(1).ok_or(Chyba::Prikaz)?;
                let dole = arg(2) == Some("down");
                let stara = s.hodnoty.get(m).cloned().unwrap_or(Hodnota::Nic);
                let nova = match (&stara, vlastnosti::popis(m).map(|p| p.typ)) {
                    (Hodnota::Priznak(b), _) => Hodnota::Priznak(!b),
                    (Hodnota::Text(t), Some(crate::hodnota::Typ::Volba(volby))) => {
                        let i = volby.iter().position(|v| v == t).unwrap_or(0);
                        let j =
                            if dole { (i + volby.len() - 1) % volby.len() } else { (i + 1) % volby.len() };
                        Hodnota::text(volby[j])
                    }
                    (Hodnota::Text(t), Some(crate::hodnota::Typ::VolbaAleboCislo(_))) => {
                        // vid/aid/sid: auto → 1 → 2 … → no → auto (podľa stôp súboru)
                        let druh = match m {
                            "vid" | "video" => "video",
                            "aid" | "audio" => "audio",
                            _ => "sub",
                        };
                        let stopy: Vec<i64> = match s.hodnoty.get("track-list") {
                            Some(Hodnota::Pole(p)) => p
                                .iter()
                                .filter(|t| t.kluc("type").and_then(Hodnota::ako_text) == Some(druh))
                                .filter_map(|t| t.kluc("id").and_then(Hodnota::ako_cislo))
                                .collect(),
                            _ => Vec::new(),
                        };
                        let mut kruh: Vec<String> = stopy.iter().map(|i| i.to_string()).collect();
                        kruh.push("no".into());
                        let i = kruh.iter().position(|v| v == t);
                        let j = match (i, dole) {
                            (None, false) => 0,
                            (None, true) => kruh.len() - 1,
                            (Some(i), false) => (i + 1) % kruh.len(),
                            (Some(i), true) => (i + kruh.len() - 1) % kruh.len(),
                        };
                        Hodnota::text(kruh[j].clone())
                    }
                    _ => return Err(Chyba::Prikaz),
                };
                self.nastav_vnutri(s, m, nova).map_err(|_| Chyba::Prikaz)?;
                Ok(Hodnota::Nic)
            }
            "cycle-values" => {
                let mut a = &a[1..];
                let dole = a.first().is_some_and(|x| x == "!reverse");
                if dole {
                    a = &a[1..];
                }
                let m = a.first().ok_or(Chyba::Prikaz)?;
                let hodnoty = &a[1..];
                if hodnoty.is_empty() {
                    return Err(Chyba::Prikaz);
                }
                let teraz = s.hodnoty.get(m.as_str()).and_then(|h| h.na_text());
                let i = hodnoty.iter().position(|v| Some(v) == teraz.as_ref());
                let j = match (i, dole) {
                    (None, _) => 0,
                    (Some(i), false) => (i + 1) % hodnoty.len(),
                    (Some(i), true) => (i + hodnoty.len() - 1) % hodnoty.len(),
                };
                self.nastav_vnutri(s, m, Hodnota::text(hodnoty[j].clone())).map_err(|_| Chyba::Prikaz)?;
                Ok(Hodnota::Nic)
            }
            "change-list" => {
                let m = arg(1).ok_or(Chyba::Prikaz)?;
                let op = arg(2).ok_or(Chyba::Prikaz)?;
                let v = arg(3).unwrap_or("");
                let mut zoznam: Vec<Hodnota> = match s.hodnoty.get(m) {
                    Some(Hodnota::Pole(p)) => p.clone(),
                    _ => Vec::new(),
                };
                match op {
                    "set" => zoznam = v.split(',').filter(|x| !x.is_empty()).map(Hodnota::text).collect(),
                    "append" | "add" => zoznam.push(Hodnota::text(v)),
                    "pre" => zoznam.insert(0, Hodnota::text(v)),
                    "clr" => zoznam.clear(),
                    "remove" | "del" => zoznam.retain(|x| x.ako_text() != Some(v)),
                    _ => return Err(Chyba::Prikaz),
                }
                uloz(s, m, Hodnota::Pole(zoznam));
                Ok(Hodnota::Nic)
            }
            "quit" | "quit-watch-later" => {
                s.ukonceny = true;
                s.generacia += 1;
                posli(s, Ziadost::Zastav { generacia: s.generacia });
                self.pridaj_v(s, Udalost::Vypnutie);
                Ok(Hodnota::Nic)
            }
            "sub-remove" => {
                let id = self.id_titulkov(s, arg(1))?;
                let i = s.externe.iter().position(|e| e.id == id && e.generacia == s.generacia);
                // odstrániť sa dajú len externé titulky (input.rst)
                let Some(i) = i else { return Err(Chyba::Prikaz) };
                s.externe.remove(i);
                if s.hodnoty.get("sid").and_then(Hodnota::na_text) == Some(id.to_string()) {
                    uloz(s, "sid", Hodnota::text("no"));
                }
                if s.hodnoty.get("secondary-sid").and_then(Hodnota::na_text) == Some(id.to_string()) {
                    uloz(s, "secondary-sid", Hodnota::text("no"));
                }
                crate::klient::obnov_stopy(s);
                Ok(Hodnota::Nic)
            }
            // sub-seek, sub-step (posun podľa udalostí titulkov) zatiaľ nie – čistá chyba príkazu
            "audio-add" | "video-add" | "screenshot" | "screenshot-to-file" | "frame-step"
            | "frame-back-step" | "ab-loop" | "drop-buffers" | "sub-seek" | "sub-step" => Err(Chyba::Prikaz),
            m if BEZ_UCINKU.contains(&m) || m.starts_with("af") || m.starts_with("vf") => Ok(Hodnota::Nic),
            m => {
                self.nezname_meno(s, "príkaz", m);
                Err(Chyba::Prikaz)
            }
        }
    }

    /// Vloží položky do zoznamu podľa príznakov `loadfile`/`loadlist` (replace, append, append-play, insert-next,
    /// insert-next-play, insert-at, insert-at-play) – vráti `playlist_entry_id` prvej.
    fn vloz(
        &self,
        s: &mut Stav,
        adresy: Vec<String>,
        priznaky: &str,
        index: Option<&str>,
        volby: Vec<(String, String)>,
    ) -> Result<i64, Chyba> {
        let necinny = s.hra.is_none();
        let (miesto, hraj) = match priznaky {
            "replace" => {
                s.zoznam.clear();
                s.pred_zamiesanim = None;
                s.pozicia = None;
                (0, true)
            }
            "append" => (s.zoznam.len(), false),
            "append-play" => (s.zoznam.len(), necinny),
            "insert-next" => (s.pozicia.map_or(s.zoznam.len(), |p| p + 1), false),
            "insert-next-play" => (s.pozicia.map_or(s.zoznam.len(), |p| p + 1), necinny),
            "insert-at" | "insert-at-play" => {
                let i = index.and_then(|i| i.trim().parse::<i64>().ok()).ok_or(Chyba::Prikaz)?;
                let i = if i < 0 { s.zoznam.len() } else { (i as usize).min(s.zoznam.len()) };
                (i, priznaky == "insert-at-play" && necinny)
            }
            _ => return Err(Chyba::Prikaz),
        };
        let mut prve = None;
        let pocet = adresy.len();
        for (k, url) in adresy.into_iter().enumerate() {
            let id = s.dalsie_id;
            s.dalsie_id += 1;
            prve.get_or_insert(id);
            s.zoznam.insert(miesto + k, Polozka { id, cesta: url, titul: None, volby: volby.clone() });
        }
        if let Some(p) = s.pozicia
            && p >= miesto
            && priznaky != "replace"
        {
            s.pozicia = Some(p + pocet);
        }
        let Some(prve) = prve else {
            obnov_zoznam(s);
            return Ok(0);
        };
        if hraj {
            self.spusti(s, miesto);
        } else if priznaky == "replace" {
            self.zastav(s, true);
        }
        obnov_zoznam(s);
        Ok(prve)
    }

    /// Id stopy titulkov z argumentu (bez neho zvolená hlavná stopa – `sid`).
    fn id_titulkov(&self, s: &Stav, arg: Option<&str>) -> Result<i64, Chyba> {
        if let Some(t) = arg {
            return t.trim().parse().map_err(|_| Chyba::Prikaz);
        }
        match s.hodnoty.get("current-tracks").and_then(|c| c.kluc("sub")) {
            Some(t) => t.kluc("id").and_then(Hodnota::ako_cislo).ok_or(Chyba::Prikaz),
            None => Err(Chyba::Prikaz),
        }
    }

    /// Voľby siete pre externé titulky (hlavičky, user-agent, referrer, network-timeout – ako pri súbore).
    fn volby_siete_titulkov(&self) -> crate::zdroj::VolbySiete {
        let s = zamkni(&self.stav);
        let mut v = crate::zdroj::VolbySiete::default();
        let polia: Vec<String> = match s.hodnoty.get("http-header-fields") {
            Some(Hodnota::Pole(p)) => p.iter().filter_map(|h| h.ako_text().map(String::from)).collect(),
            Some(Hodnota::Text(t)) => t.split(',').map(String::from).collect(),
            _ => Vec::new(),
        };
        for p in polia {
            if let Some((k, h)) = p.split_once(':') {
                v.hlavicky.push((k.trim().to_string(), h.trim().to_string()));
            }
        }
        if let Some(ua) = s.hodnoty.get("user-agent").and_then(Hodnota::ako_text).filter(|u| !u.is_empty())
            && !v.hlavicky.iter().any(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        {
            v.hlavicky.push(("User-Agent".into(), ua.to_string()));
        }
        v.cakanie = s
            .hodnoty
            .get("network-timeout")
            .and_then(Hodnota::ako_desatinne)
            .filter(|&x| x > 0.0)
            .map(|x| std::time::Duration::from_secs_f64(x.min(600.0)));
        v
    }

    /// Načíta a rozloží externé titulky (mimo zámku stavu).
    fn nacitaj_titulky(&self, url: &str) -> Result<orchidea_media::titulky::Titulky, Chyba> {
        let siet = self.volby_siete_titulkov();
        crate::titulky::nacitaj_bajty(url, &siet).and_then(|b| crate::titulky::rozober(&b)).map_err(|e| {
            self.zaznam(
                Uroven::Chyba,
                "cplayer",
                &format!("sub-add {}: {e}", crate::titulky::meno_suboru(url)),
            );
            Chyba::NacitanieZlyhalo
        })
    }

    /// `sub-add <url> [<flags> [<title> [<lang>]]]` – príznaky `select` (predvolený), `auto`, `cached`.
    fn pridaj_titulky(
        &self,
        url: &str,
        priznaky: Option<&str>,
        titul: Option<&str>,
        jazyk: Option<&str>,
    ) -> Result<Hodnota, Chyba> {
        let priznaky = priznaky.unwrap_or("select");
        if !matches!(priznaky, "select" | "auto" | "cached") {
            return Err(Chyba::Prikaz);
        }
        let generacia = {
            let mut s = zamkni(&self.stav);
            if !s.subor_otvoreny {
                return Err(Chyba::Prikaz);
            }
            // cached: rovnaké titulky už sú – len sa vyberú
            if priznaky == "cached"
                && let Some(id) =
                    s.externe.iter().find(|e| e.url == url && e.generacia == s.generacia).map(|e| e.id)
            {
                return self
                    .nastav_vnutri(&mut s, "sid", Hodnota::text(id.to_string()))
                    .map(|_| Hodnota::Nic);
            }
            s.generacia
        };
        let t = self.nacitaj_titulky(url)?;
        let mut s = zamkni(&self.stav);
        if s.generacia != generacia {
            return Err(Chyba::Prikaz);
        }
        let n_sub = s
            .stopy_vnutorne
            .iter()
            .filter(|t| t.kluc("type").and_then(Hodnota::ako_text) == Some("sub"))
            .count() as i64;
        let id =
            s.externe.iter().filter(|e| e.generacia == generacia).map(|e| e.id).max().unwrap_or(0).max(n_sub)
                + 1;
        let kluc = s.dalsi_kluc_titulkov;
        s.dalsi_kluc_titulkov += 1;
        s.externe.push(crate::titulky::ExternaStopa {
            generacia,
            id,
            kluc,
            url: url.to_string(),
            titul: titul.filter(|t| !t.is_empty()).map(String::from),
            jazyk: jazyk.filter(|t| !t.is_empty()).map(String::from),
            kodek: crate::titulky::meno_formatu(t.format),
            titulky: std::sync::Arc::new(t),
        });
        if priznaky == "auto" {
            crate::klient::obnov_stopy(&mut s);
        } else {
            self.nastav_vnutri(&mut s, "sid", Hodnota::text(id.to_string()))?;
        }
        Ok(Hodnota::Nic)
    }

    /// `sub-reload [<id>]` – externé titulky sa načítajú znova (stopa kontajnera: bez účinku).
    fn znova_titulky(&self, arg: Option<&str>) -> Result<Hodnota, Chyba> {
        let (url, generacia, id) = {
            let s = zamkni(&self.stav);
            let id = self.id_titulkov(&s, arg)?;
            match s.externe.iter().find(|e| e.id == id && e.generacia == s.generacia) {
                Some(e) => (e.url.clone(), s.generacia, id),
                None => return Ok(Hodnota::Nic),
            }
        };
        let t = self.nacitaj_titulky(&url)?;
        let mut s = zamkni(&self.stav);
        let kluc = s.dalsi_kluc_titulkov;
        s.dalsi_kluc_titulkov += 1;
        if let Some(e) = s.externe.iter_mut().find(|e| e.id == id && e.generacia == generacia) {
            e.kodek = crate::titulky::meno_formatu(t.format);
            e.titulky = std::sync::Arc::new(t);
            e.kluc = kluc;
        }
        crate::klient::obnov_stopy(&mut s);
        Ok(Hodnota::Nic)
    }

    /// `screenshot-raw` – aktuálna snímka ako mapa {w, h, stride, format "bgr0", data} (input.rst).
    fn snimka_obrazovky(&self, _druh: &str) -> Result<Hodnota, Chyba> {
        let snimka = self.video.aktualna().ok_or(Chyba::Prikaz)?;
        let (w, h, krok, data) = snimka.na_bgr0().ok_or(Chyba::Prikaz)?;
        Ok(Hodnota::mapa([
            ("w", Hodnota::Cislo(w as i64)),
            ("h", Hodnota::Cislo(h as i64)),
            ("stride", Hodnota::Cislo(krok as i64)),
            ("format", Hodnota::text("bgr0")),
            ("data", Hodnota::Bajty(data)),
        ]))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozdelenie_ako_vstup_mpv() {
        assert_eq!(rozdel_prikaz("quit"), vec!["quit"]);
        assert_eq!(rozdel_prikaz("  seek  10 absolute "), vec!["seek", "10", "absolute"]);
        assert_eq!(
            rozdel_prikaz(r#"loadfile "C:\\a b\\c.mkv" append # poznámka"#),
            vec!["loadfile", r"C:\a b\c.mkv", "append"]
        );
        assert_eq!(rozdel_prikaz("set title 'a \"b\"'; stop"), vec!["set", "title", "a \"b\""]);
        assert_eq!(rozdel_prikaz(""), Vec::<String>::new());
    }

    #[test]
    fn uzol_prikazu() {
        let p =
            Hodnota::Pole(vec![Hodnota::text("seek"), Hodnota::Desatinne(1.5), Hodnota::text("absolute")]);
        assert_eq!(argumenty_z_uzla(&p).unwrap(), vec!["seek", "1.5", "absolute"]);
        let m = Hodnota::mapa([("name", Hodnota::text("loadfile")), ("url", Hodnota::text("/a.mkv"))]);
        assert_eq!(argumenty_z_uzla(&m).unwrap(), vec!["loadfile", "/a.mkv"]);
        assert!(argumenty_z_uzla(&Hodnota::Cislo(1)).is_err());
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI: dočasný priečinok nie je prístupný")]
    fn zoznam_skladieb_bez_prehravaca() {
        let k = Klient::novy();
        let t = std::env::temp_dir().join(format!("lyra-mpv-zoznam-{}", std::process::id()));
        std::fs::write(&t, "/a.mkv\n# poznámka\n\nhttp://x/b.mp4\n").unwrap();
        k.prikaz(vec!["stop".into()]).unwrap();
        k.prikaz(vec!["loadlist".into(), t.to_string_lossy().into_owned(), "append".into()]).unwrap();
        std::fs::remove_file(&t).unwrap();
        assert_eq!(k.citaj("playlist-count"), Ok(Hodnota::Cislo(2)));
        assert_eq!(k.citaj("playlist/1/filename"), Ok(Hodnota::text("http://x/b.mp4")));
        assert_eq!(k.citaj("playlist-pos"), Ok(Hodnota::Cislo(-1)));
        let r = k.prikaz(rozdel_prikaz("loadfile /c.mkv append")).unwrap();
        assert_eq!(r.kluc("playlist_entry_id"), Some(&Hodnota::Cislo(3)));
        k.prikaz(rozdel_prikaz("playlist-move 2 0")).unwrap();
        assert_eq!(k.citaj("playlist/0/filename"), Ok(Hodnota::text("/c.mkv")));
        k.nastav("playlist-pos", Hodnota::Cislo(1)).unwrap();
        assert_eq!(k.citaj("playlist-pos"), Ok(Hodnota::Cislo(1)));
        assert_eq!(k.citaj("playlist/1/playing"), Ok(Hodnota::Priznak(true)));
        k.prikaz(rozdel_prikaz("playlist-clear")).unwrap();
        assert_eq!(k.citaj("playlist-count"), Ok(Hodnota::Cislo(1)));
        assert_eq!(k.citaj("playlist/0/filename"), Ok(Hodnota::text("/a.mkv")));
        assert_eq!(k.prikaz(rozdel_prikaz("seek 1 absolute")), Err(Chyba::Prikaz));
        assert_eq!(k.prikaz(rozdel_prikaz("nieco-nezname 1")), Err(Chyba::Prikaz));
        assert_eq!(k.prikaz(rozdel_prikaz("show-text ahoj")), Ok(Hodnota::Nic));
        k.prikaz(rozdel_prikaz("cycle pause")).unwrap();
        assert_eq!(k.citaj("pause"), Ok(Hodnota::Priznak(true)));
        k.prikaz(rozdel_prikaz("add volume 50")).unwrap();
        assert_eq!(k.citaj("volume"), Ok(Hodnota::Desatinne(130.0)));
        k.prikaz(rozdel_prikaz("stop")).unwrap();
        assert_eq!(k.citaj("playlist-count"), Ok(Hodnota::Cislo(0)));
    }
}
