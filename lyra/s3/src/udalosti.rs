//! **Prúd udalostí servera** (`text/event-stream`) podľa normy WHATWG HTML, časť „Server-sent events“
//! (rozbor prúdu udalostí a odoslanie udalosti). Čítač je **prírastkový**: dostáva bajty tak, ako prídu zo
//! siete (riadok aj znak UTF-8 môže byť rozdelený medzi dve čítania, CR a LF tiež), a vracia hotové udalosti.
//!
//! Pravidlá normy: riadok končí CRLF, LF alebo CR; prázdny riadok udalosť odošle; riadok začínajúci „:“ je
//! komentár (server ním udržiava spojenie); `pole:hodnota` (jedna medzera za dvojbodkou sa odstráni), riadok bez
//! dvojbodky = pole s prázdnou hodnotou; polia `event`, `data` (viac riadkov sa spojí cez LF), `id` (nie s
//! nulovým znakom; platí aj pre ďalšie udalosti) a `retry` (len číslice – čakanie pred novým spojením v ms);
//! iné polia sa ignorujú. Udalosť bez dát sa neodošle; druh bez poľa `event` je `message`; neukončená udalosť na
//! konci prúdu sa zahodí. Úvodný BOM sa preskočí, neplatné UTF-8 sa nahradí znakom U+FFFD.

/// Najdlhší riadok a najviac dát jednej udalosti – viac sa zahodí (ochrana pamäte krabičky).
pub const NAJVIAC_BAJTOV_UDALOSTI: usize = 1 << 20;

/// Udalosť servera.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Udalost {
    /// pole `event` – druh udalosti (predvolený `message`)
    pub druh: String,
    /// pole `data` (viac riadkov spojených LF) – pri S3 bežne JSON
    pub data: String,
    /// posledný identifikátor udalosti (pole `id`) – pri novom spojení sa pošle v `Last-Event-ID`
    pub id: String,
}

/// Prírastkový čítač prúdu udalostí.
#[derive(Debug, Clone, Default)]
pub struct CitacUdalosti {
    riadok: Vec<u8>,
    /// riadok je dlhší ako limit – zvyšok do konca riadka sa zahodí
    pretecenie: bool,
    /// posledný bajt bol CR – LF hneď za ním je ten istý koniec riadka
    po_cr: bool,
    /// začiatok prúdu je za nami (BOM sa už nemôže objaviť)
    zaciatok_hotovy: bool,
    data: String,
    druh: String,
    id_buffer: String,
    posledne_id: String,
    opakovanie_ms: Option<u64>,
}

impl CitacUdalosti {
    pub fn novy() -> CitacUdalosti {
        CitacUdalosti::default()
    }

    /// Čakanie pred novým spojením podľa poľa `retry` (ms), ak ho server poslal.
    pub fn opakovanie_ms(&self) -> Option<u64> {
        self.opakovanie_ms
    }

    /// Posledný identifikátor udalosti (pre `Last-Event-ID` pri novom spojení).
    pub fn posledne_id(&self) -> &str {
        &self.posledne_id
    }

    /// Spracuje ďalšie bajty prúdu a vráti udalosti, ktoré sa nimi dokončili.
    pub fn pridaj(&mut self, bajty: &[u8]) -> Vec<Udalost> {
        let mut hotove = Vec::new();
        let mut b = bajty;
        if !self.zaciatok_hotovy {
            // BOM (EF BB BF) len na úplnom začiatku prúdu – môže prísť aj po kúskoch
            while let Some((&x, zvysok)) = b.split_first() {
                let i = self.riadok.len();
                if i < 3 && x == [0xEF, 0xBB, 0xBF][i] {
                    self.riadok.push(x);
                    b = zvysok;
                    if self.riadok.len() == 3 {
                        self.riadok.clear();
                        self.zaciatok_hotovy = true;
                        break;
                    }
                } else {
                    self.zaciatok_hotovy = true;
                    break;
                }
            }
            if !self.zaciatok_hotovy {
                return hotove;
            }
        }
        for &x in b {
            match x {
                b'\n' if self.po_cr => self.po_cr = false,
                b'\r' | b'\n' => {
                    self.po_cr = x == b'\r';
                    let r = std::mem::take(&mut self.riadok);
                    let pretecenie = std::mem::replace(&mut self.pretecenie, false);
                    if !pretecenie {
                        self.spracuj_riadok(&r, &mut hotove);
                    }
                }
                _ => {
                    self.po_cr = false;
                    if self.riadok.len() < NAJVIAC_BAJTOV_UDALOSTI {
                        self.riadok.push(x);
                    } else {
                        self.pretecenie = true;
                    }
                }
            }
        }
        hotove
    }

    fn spracuj_riadok(&mut self, r: &[u8], hotove: &mut Vec<Udalost>) {
        if r.is_empty() {
            self.odosli(hotove);
            return;
        }
        if r[0] == b':' {
            return; // komentár
        }
        let riadok = String::from_utf8_lossy(r);
        let (pole, hodnota) = match riadok.split_once(':') {
            Some((p, h)) => (p, h.strip_prefix(' ').unwrap_or(h)),
            None => (riadok.as_ref(), ""),
        };
        match pole {
            "event" => self.druh = hodnota.to_string(),
            "data" => {
                if self.data.len() + hodnota.len() < NAJVIAC_BAJTOV_UDALOSTI {
                    self.data.push_str(hodnota);
                    self.data.push('\n');
                }
            }
            "id" if !hodnota.contains('\0') => self.id_buffer = hodnota.to_string(),
            "retry" if !hodnota.is_empty() && hodnota.bytes().all(|b| b.is_ascii_digit()) => {
                self.opakovanie_ms = hodnota.parse().ok().or(Some(u64::MAX));
            }
            _ => {}
        }
    }

    fn odosli(&mut self, hotove: &mut Vec<Udalost>) {
        self.posledne_id.clone_from(&self.id_buffer);
        if self.data.is_empty() {
            self.druh.clear();
            return;
        }
        let mut data = std::mem::take(&mut self.data);
        if data.ends_with('\n') {
            data.pop();
        }
        let druh = std::mem::take(&mut self.druh);
        hotove.push(Udalost {
            druh: if druh.is_empty() { "message".into() } else { druh },
            data,
            id: self.posledne_id.clone(),
        });
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn vsetky(kusy: &[&[u8]]) -> (Vec<Udalost>, CitacUdalosti) {
        let mut c = CitacUdalosti::novy();
        let v = kusy.iter().flat_map(|k| c.pridaj(k)).collect();
        (v, c)
    }

    fn u(druh: &str, data: &str, id: &str) -> Udalost {
        Udalost { druh: druh.into(), data: data.into(), id: id.into() }
    }

    #[test]
    fn priklady_normy() {
        // príklady z opisu formátu: viac riadkov dát, komentár, id platí ďalej, pole bez dvojbodky
        let (v, _) = vsetky(&[b"data: YHOO\ndata: +2\ndata: 10\n\n"]);
        assert_eq!(v, [u("message", "YHOO\n+2\n10", "")]);
        let (v, c) = vsetky(&[
            b": test stream\n\ndata: first event\nid: 1\n\ndata:second event\nid\n\ndata:  third event\n\n",
        ]);
        assert_eq!(
            v,
            [
                u("message", "first event", "1"),
                u("message", "second event", ""),
                u("message", " third event", "")
            ]
        );
        assert_eq!(c.posledne_id(), "");
        let (v, _) = vsetky(&[b"data\n\ndata\ndata\n\ndata:\n"]);
        assert_eq!(v, [u("message", "", ""), u("message", "\n", "")], "neukončená udalosť sa zahodí");
        let (v, _) = vsetky(&[
            b"event: add\ndata: 73857293\n\nevent: remove\ndata: 2153\n\nevent: add\ndata: 113411\n\n",
        ]);
        assert_eq!(v.iter().map(|x| x.druh.as_str()).collect::<Vec<_>>(), ["add", "remove", "add"]);
    }

    #[test]
    fn konce_riadkov_bom_a_kusy() {
        let cele: &[u8] =
            "\u{FEFF}event: item.updated\r\ndata: {\"id\":\"ž1\"}\r\nid: 7\r\n\r\nretry: 3000\rdata: x\r\r"
                .as_bytes();
        let ocakavane = [u("item.updated", "{\"id\":\"ž1\"}", "7"), u("message", "x", "7")];
        // po jednom bajte – rozdelený BOM, CRLF aj dvojbajtový znak UTF-8
        let kusy: Vec<&[u8]> = cele.chunks(1).collect();
        let (v, c) = vsetky(&kusy);
        assert_eq!(v, ocakavane);
        assert_eq!((c.opakovanie_ms(), c.posledne_id()), (Some(3000), "7"));
        for i in 0..cele.len() {
            assert_eq!(vsetky(&[&cele[..i], &cele[i..]]).0, ocakavane, "rozdelenie na {i}");
        }
        let (v, _) = vsetky(&[b"\xEF\xBB", b"\xBFdata: a\n\n"]);
        assert_eq!(v, [u("message", "a", "")], "BOM rozdelený medzi dve čítania");
        let (v, _) = vsetky(&[b"\xEFdata: a\n\n"]);
        assert!(v.is_empty(), "neúplný BOM je neplatný znak – pole „\u{FFFD}data“ sa ignoruje: {v:?}");
    }

    #[test]
    fn ignorovane_a_obmedzene() {
        let (v, c) = vsetky(&[b"retry: 12a\nid: a\0b\nfoo: bar\ndata: \xff\n\n"]);
        assert_eq!((c.opakovanie_ms(), v), (None, vec![u("message", "\u{FFFD}", "")]));
        let mut dlhy = b"data: ".to_vec();
        dlhy.extend(std::iter::repeat_n(b'a', NAJVIAC_BAJTOV_UDALOSTI + 10));
        dlhy.extend_from_slice(b"\ndata: ok\n\n");
        let (v, _) = vsetky(&[&dlhy]);
        assert_eq!(v, [u("message", "ok", "")], "príliš dlhý riadok sa zahodí celý");
    }
}
