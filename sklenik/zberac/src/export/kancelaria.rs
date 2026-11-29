//! Office Open XML (ECMA-376, časť 1 a 2 – Open Packaging Conventions): **XLSX** (SpreadsheetML) a **DOCX**
//! (WordprocessingML) v balíku **ZIP** (PKWARE APPNOTE: metóda 0 „uložené“, CRC-32 z písma STONKA – PNG).
//!
//! Balík má len nevyhnutné časti: `[Content_Types].xml`, vzťahy `_rels`, vlastnosti dokumentu (`docProps/core.xml`
//! – názov zostavy) a hlavnú časť so štýlmi; Excel, Word aj LibreOffice ich otvoria bez opravy.

use super::{
    AKCENT, Bunka, Cast, HLAVICKA, OKRAJ, SIVA, TabulkaCasti, Zostava, graf_ako_tabulka, hex, tabulky, xml,
};
use orchidea_pismo::png::crc32;
use std::collections::HashMap;

// ---------------------------------------------------------------- ZIP

/// Dátum a čas súborov v balíku (MS-DOS): 1. 2. 1980 00:00 – rovnaký balík z rovnakej zostavy (opakovateľný
/// výstup; 1. 1. 1980 by niektoré programy pri posune časového pásma posunuli pred začiatok kalendára ZIP).
const DOS_DATUM: u16 = (2 << 5) | 1;
const DOS_CAS: u16 = 0;

/// Balík ZIP so súbormi uloženými bez stlačenia (metóda 0). Mená sú ASCII s lomkou `/`.
pub(super) fn zip(subory: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut v = Vec::new();
    let mut adresar = Vec::new();
    for (meno, data) in subory {
        let (crc, n, dlzka) = (crc32(data), meno.as_bytes(), data.len() as u32);
        let posun = v.len() as u32;
        // miestna hlavička súboru (APPNOTE 4.3.7)
        v.extend(0x0403_4B50u32.to_le_bytes());
        v.extend(20u16.to_le_bytes()); // potrebná verzia 2.0
        v.extend(0u16.to_le_bytes()); // príznaky
        v.extend(0u16.to_le_bytes()); // metóda 0 – uložené
        v.extend(DOS_CAS.to_le_bytes());
        v.extend(DOS_DATUM.to_le_bytes());
        v.extend(crc.to_le_bytes());
        v.extend(dlzka.to_le_bytes()); // stlačená veľkosť
        v.extend(dlzka.to_le_bytes()); // pôvodná veľkosť
        v.extend((n.len() as u16).to_le_bytes());
        v.extend(0u16.to_le_bytes()); // dĺžka doplnku
        v.extend(n);
        v.extend(data);
        // záznam ústredného adresára (APPNOTE 4.3.12)
        adresar.extend(0x0201_4B50u32.to_le_bytes());
        adresar.extend(20u16.to_le_bytes()); // vytvorené: verzia 2.0, MS-DOS
        adresar.extend(20u16.to_le_bytes());
        adresar.extend(0u16.to_le_bytes());
        adresar.extend(0u16.to_le_bytes());
        adresar.extend(DOS_CAS.to_le_bytes());
        adresar.extend(DOS_DATUM.to_le_bytes());
        adresar.extend(crc.to_le_bytes());
        adresar.extend(dlzka.to_le_bytes());
        adresar.extend(dlzka.to_le_bytes());
        adresar.extend((n.len() as u16).to_le_bytes());
        adresar.extend([0u8; 8]); // doplnok, poznámka, disk, vnútorné vlastnosti
        adresar.extend(0u32.to_le_bytes()); // vonkajšie vlastnosti
        adresar.extend(posun.to_le_bytes());
        adresar.extend(n);
    }
    let zaciatok = v.len() as u32;
    let pocet = subory.len() as u16;
    v.extend(&adresar);
    // koniec ústredného adresára (APPNOTE 4.3.16)
    v.extend(0x0605_4B50u32.to_le_bytes());
    v.extend([0u8; 4]); // číslo disku, disk adresára
    v.extend(pocet.to_le_bytes());
    v.extend(pocet.to_le_bytes());
    v.extend((adresar.len() as u32).to_le_bytes());
    v.extend(zaciatok.to_le_bytes());
    v.extend(0u16.to_le_bytes()); // dĺžka poznámky
    v
}

// ---------------------------------------------------------------- spoločné časti balíka

const XML_HLAVICKA: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n";
const VZTAHY_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const VZTAH_DOKUMENT: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
const VZTAH_VLASTNOSTI: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

/// `[Content_Types].xml`: typy podľa prípony a mena časti.
fn typy(casti: &[(&str, &str)]) -> Vec<u8> {
    let mut t = format!(
        "{XML_HLAVICKA}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>"
    );
    for (cast, typ) in casti {
        t += &format!("<Override PartName=\"/{cast}\" ContentType=\"{typ}\"/>");
    }
    t += "</Types>";
    t.into_bytes()
}

/// Súbor vzťahov: (Id, typ, cieľ).
fn vztahy(v: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut t = format!("{XML_HLAVICKA}<Relationships xmlns=\"{VZTAHY_NS}\">");
    for (id, typ, ciel) in v {
        t += &format!("<Relationship Id=\"{id}\" Type=\"{typ}\" Target=\"{ciel}\"/>");
    }
    t += "</Relationships>";
    t.into_bytes()
}

/// `docProps/core.xml`: názov a autor (program) zostavy.
fn vlastnosti(z: &Zostava) -> Vec<u8> {
    format!(
        "{XML_HLAVICKA}<cp:coreProperties \
         xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" \
         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title>\
         <dc:subject>{}</dc:subject><dc:creator>ORCHIDEA – zberač meraní</dc:creator></cp:coreProperties>",
        xml(&z.nazov),
        xml(&z.podnadpis)
    )
    .into_bytes()
}

const TYP_VLASTNOSTI: &str = "application/vnd.openxmlformats-package.core-properties+xml";

/// Najdlhší riadok textu (počet znakov) – odhad šírky stĺpca.
fn znakov(t: &str) -> usize {
    t.lines().map(|r| r.chars().count()).max().unwrap_or(0)
}

/// Počet stĺpcov tabuľky.
fn stlpcov(hlavicka: &[String], riadky: &[Vec<Bunka>]) -> usize {
    riadky.iter().map(Vec::len).max().unwrap_or(0).max(hlavicka.len())
}

// ---------------------------------------------------------------- XLSX

/// Meno hárka Excelu: najviac 31 znakov, bez `\ / ? * [ ] :`, nie na začiatku ani konci `'`, jedinečné (bez ohľadu
/// na veľkosť písmen), nie prázdne ani vyhradené „History“.
pub(super) fn meno_harku(t: &str, pripona: &str, pouzite: &mut Vec<String>) -> String {
    let cisty: String = t
        .chars()
        .map(|c| if matches!(c, '\\' | '/' | '?' | '*' | '[' | ']' | ':') { '-' } else { c })
        .collect();
    let cisty = cisty.trim().trim_matches('\'').trim();
    let zaklad = match cisty {
        "" => "Hárok".to_string(),
        c if c.eq_ignore_ascii_case("history") => format!("{c}-"),
        c => c.to_string(),
    };
    let skrat = |t: &str, n: usize| {
        t.chars().take(n).collect::<String>().trim_end().trim_end_matches('\'').to_string()
    };
    let mut meno = skrat(&zaklad, 31 - pripona.chars().count()) + pripona;
    let mut k = 2;
    while pouzite.iter().any(|p| p.to_lowercase() == meno.to_lowercase()) {
        let pripona = format!("{pripona} ({k})");
        meno = skrat(&zaklad, 31 - pripona.chars().count()) + &pripona;
        k += 1;
    }
    pouzite.push(meno.clone());
    meno
}

/// Stĺpec Excelu z poradia od 0: A … Z, AA …
fn stlpec(mut i: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (i % 26) as u8);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Štýl bunky XLSX (písmo, výplň, okraj, zalomenie).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
struct Styl {
    tucne: bool,
    kurziva: bool,
    farba: Option<[u8; 3]>,
    pozadie: Option<[u8; 3]>,
    velkost: u8,
    okraj: bool,
}

/// Zbierka štýlov a zdieľaných reťazcov zošita.
#[derive(Debug, Default)]
struct Zosit {
    stily: Vec<Styl>,
    index_stylu: HashMap<Styl, usize>,
    retazce: Vec<String>,
    index_retazca: HashMap<String, usize>,
    pouziti: usize,
}

impl Zosit {
    fn styl(&mut self, s: Styl) -> usize {
        if let Some(&i) = self.index_stylu.get(&s) {
            return i;
        }
        self.stily.push(s);
        self.index_stylu.insert(s, self.stily.len() - 1);
        self.stily.len() - 1
    }

    fn retazec(&mut self, t: &str) -> usize {
        self.pouziti += 1;
        if let Some(&i) = self.index_retazca.get(t) {
            return i;
        }
        self.retazce.push(t.to_string());
        self.index_retazca.insert(t.to_string(), self.retazce.len() - 1);
        self.retazce.len() - 1
    }

    /// Bunka `<c>`: číslo ako číslo, inak zdieľaný reťazec; prázdna bunka len so štýlom (okraj, výplň).
    fn bunka(&mut self, r: usize, s: usize, b: &Bunka, styl: Styl) -> String {
        let adresa = format!("{}{}", stlpec(s), r);
        let st = self.styl(styl);
        match b.cislo {
            Some(x) => format!("<c r=\"{adresa}\" s=\"{st}\"><v>{x}</v></c>"),
            None if b.text.is_empty() => format!("<c r=\"{adresa}\" s=\"{st}\"/>"),
            None => format!("<c r=\"{adresa}\" s=\"{st}\" t=\"s\"><v>{}</v></c>", self.retazec(&b.text)),
        }
    }

    /// Hárok: riadok 1 nadpis, riadok 2 hlavička (ukotvená), ďalej riadky; šírky stĺpcov podľa obsahu.
    fn harok(&mut self, nazov: &str, hlavicka: &[String], riadky: &[Vec<Bunka>], vybrany: bool) -> String {
        let n = stlpcov(hlavicka, riadky);
        let mut t = format!(
            "{XML_HLAVICKA}<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
             xmlns:r=\"{R_NS}\"><sheetViews><sheetView{} workbookViewId=\"0\">",
            if vybrany { " tabSelected=\"1\"" } else { "" }
        );
        if !hlavicka.is_empty() && !riadky.is_empty() {
            t += "<pane ySplit=\"2\" topLeftCell=\"A3\" activePane=\"bottomLeft\" state=\"frozen\"/>";
        }
        t += "</sheetView></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>";
        if n > 0 {
            t += "<cols>";
            for s in 0..n {
                let z = riadky
                    .iter()
                    .filter_map(|r| r.get(s))
                    .map(|b| {
                        if b.cislo.is_some() {
                            format!("{}", b.cislo.unwrap_or(0.0)).len()
                        } else {
                            znakov(&b.text)
                        }
                    })
                    .chain(hlavicka.get(s).map(|h| znakov(h)))
                    .max()
                    .unwrap_or(0);
                let sirka = (z as f64 * 1.1 + 2.0).clamp(6.0, 60.0);
                t += &format!("<col min=\"{0}\" max=\"{0}\" width=\"{sirka:.1}\" customWidth=\"1\"/>", s + 1);
            }
            t += "</cols>";
        }
        t += "<sheetData>";
        let nadpis = Styl { tucne: true, farba: Some(AKCENT), velkost: 13, ..Styl::default() };
        t += &format!("<row r=\"1\">{}</row>", self.bunka(1, 0, &Bunka::nova(nazov), nadpis));
        let mut r = 2;
        if !hlavicka.is_empty() {
            let styl = Styl { tucne: true, pozadie: Some(HLAVICKA), okraj: true, ..Styl::default() };
            t += &format!("<row r=\"{r}\">");
            for s in 0..n {
                let h = hlavicka.get(s).map_or("", String::as_str);
                t += &self.bunka(r, s, &Bunka::nova(h), styl);
            }
            t += "</row>";
            r += 1;
        }
        if hlavicka.is_empty() && riadky.is_empty() {
            let b = Bunka::nova("(bez údajov)");
            t += &format!(
                "<row r=\"{r}\">{}</row>",
                self.bunka(r, 0, &b, Styl { kurziva: true, farba: Some(SIVA), ..Styl::default() })
            );
        }
        for riadok in riadky {
            t += &format!("<row r=\"{r}\">");
            for s in 0..n {
                let prazdna = Bunka::default();
                let b = riadok.get(s).unwrap_or(&prazdna);
                let styl = Styl {
                    tucne: b.tucne,
                    kurziva: b.kurziva,
                    farba: b.farba_textu,
                    pozadie: b.farba_pozadia,
                    velkost: 0,
                    okraj: true,
                };
                t += &self.bunka(r, s, b, styl);
            }
            t += "</row>";
            r += 1;
        }
        t += "</sheetData><pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" \
              footer=\"0.3\"/></worksheet>";
        t
    }

    /// `xl/styles.xml`: písma, výplne (prvé dve povinné: žiadna, gray125), okraje a formáty buniek.
    fn styly(&self) -> Vec<u8> {
        let mut pisma: Vec<(bool, bool, Option<[u8; 3]>, u8)> = vec![(false, false, None, 11)];
        let mut vyplne: Vec<[u8; 3]> = Vec::new();
        let mut xf = String::new();
        for s in &self.stily {
            let p = (s.tucne, s.kurziva, s.farba, if s.velkost == 0 { 11 } else { s.velkost });
            let pismo = pisma.iter().position(|x| *x == p).unwrap_or_else(|| {
                pisma.push(p);
                pisma.len() - 1
            });
            let vypln = s.pozadie.map_or(0, |f| {
                2 + vyplne.iter().position(|x| *x == f).unwrap_or_else(|| {
                    vyplne.push(f);
                    vyplne.len() - 1
                })
            });
            xf += &format!(
                "<xf numFmtId=\"0\" fontId=\"{pismo}\" fillId=\"{vypln}\" borderId=\"{}\" xfId=\"0\" applyFont=\"1\" \
                 applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment vertical=\"top\"{}/></xf>",
                usize::from(s.okraj),
                if s.okraj { " wrapText=\"1\"" } else { "" }
            );
        }
        let mut t = format!(
            "{XML_HLAVICKA}<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
             <fonts count=\"{}\">",
            pisma.len()
        );
        for (b, i, f, v) in &pisma {
            t += "<font>";
            if *b {
                t += "<b/>";
            }
            if *i {
                t += "<i/>";
            }
            t += &format!("<sz val=\"{v}\"/>");
            if let Some(f) = f {
                t += &format!("<color rgb=\"FF{}\"/>", hex(*f));
            }
            t += "<name val=\"Calibri\"/><family val=\"2\"/></font>";
        }
        t += &format!(
            "</fonts><fills count=\"{}\"><fill><patternFill patternType=\"none\"/></fill>\
             <fill><patternFill patternType=\"gray125\"/></fill>",
            vyplne.len() + 2
        );
        for f in &vyplne {
            t += &format!(
                "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF{}\"/><bgColor indexed=\"64\"/>\
                 </patternFill></fill>",
                hex(*f)
            );
        }
        let ciara = |m: &str| format!("<{m} style=\"thin\"><color rgb=\"FF{}\"/></{m}>", hex(OKRAJ));
        t += &format!(
            "</fills><borders count=\"2\"><border><left/><right/><top/><bottom/><diagonal/></border>\
             <border>{}{}{}{}<diagonal/></border></borders>\
             <cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
             <cellXfs count=\"{}\">{xf}</cellXfs>\
             <cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>",
            ciara("left"),
            ciara("right"),
            ciara("top"),
            ciara("bottom"),
            self.stily.len()
        );
        t.into_bytes()
    }

    /// `xl/sharedStrings.xml`.
    fn retazce(&self) -> Vec<u8> {
        let mut t = format!(
            "{XML_HLAVICKA}<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"{}\" \
             uniqueCount=\"{}\">",
            self.pouziti,
            self.retazce.len()
        );
        for r in &self.retazce {
            t += &format!("<si><t xml:space=\"preserve\">{}</t></si>", xml(r));
        }
        t += "</sst>";
        t.into_bytes()
    }
}

/// XLSX: hárok „Zostava“ (nadpis, podnadpis, odseky, zoznam hárkov) a každá tabuľka (aj údaje grafu) vlastný hárok.
pub(super) fn xlsx(z: &Zostava) -> Vec<u8> {
    let mut zosit = Zosit::default();
    zosit.styl(Styl::default()); // štýl 0 – obyčajná bunka
    let mut mena = Vec::new();
    let tab: Vec<TabulkaCasti> = tabulky(z);
    let mut harky: Vec<(String, String)> = Vec::new();
    let prvy = meno_harku("Zostava", "", &mut mena);
    let mena_tabuliek: Vec<String> = tab
        .iter()
        .map(|(n, _, _)| match n.strip_suffix(super::PRIPONA_GRAFU) {
            Some(g) => meno_harku(g, " (graf)", &mut mena),
            None => meno_harku(n, "", &mut mena),
        })
        .collect();
    // prvý hárok: podnadpis, odseky a obsah
    let mut uvod: Vec<Vec<Bunka>> = vec![vec![Bunka::nova(z.podnadpis.as_str()).farba(SIVA)]];
    for c in &z.casti {
        if let Cast::Odsek(t) = c {
            uvod.push(vec![Bunka::nova(t.as_str())]);
        }
    }
    uvod.push(vec![Bunka::nova("Hárky:").tucna()]);
    uvod.extend(
        tab.iter().zip(&mena_tabuliek).map(|((n, _, _), m)| {
            vec![Bunka::nova(if *m == *n { n.clone() } else { format!("{m} – {n}") })]
        }),
    );
    harky.push((prvy, zosit.harok_uvodu(&z.nazov, &uvod)));
    for ((nazov, hlavicka, riadky), meno) in tab.iter().zip(mena_tabuliek) {
        let x = zosit.harok(nazov, hlavicka, riadky, false);
        harky.push((meno, x));
    }
    let mut kniha = format!(
        "{XML_HLAVICKA}<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
         xmlns:r=\"{R_NS}\"><bookViews><workbookView activeTab=\"0\"/></bookViews><sheets>"
    );
    for (i, (meno, _)) in harky.iter().enumerate() {
        kniha += &format!("<sheet name=\"{}\" sheetId=\"{}\" r:id=\"rId{}\"/>", xml(meno), i + 1, i + 1);
    }
    kniha += "</sheets></workbook>";
    let n = harky.len();
    let mena_casti: Vec<String> = (1..=n).map(|i| format!("xl/worksheets/sheet{i}.xml")).collect();
    let ciele: Vec<String> = (1..=n).map(|i| format!("worksheets/sheet{i}.xml")).collect();
    let id: Vec<String> = (1..=n + 2).map(|i| format!("rId{i}")).collect();
    let typ_harku = "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml";
    let mut casti: Vec<(&str, &str)> = vec![
        ("xl/workbook.xml", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"),
        ("xl/styles.xml", "application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"),
        (
            "xl/sharedStrings.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml",
        ),
        ("docProps/core.xml", TYP_VLASTNOSTI),
    ];
    casti.extend(mena_casti.iter().map(|m| (m.as_str(), typ_harku)));
    let (typ_h, typ_s, typ_r) = (format!("{R}worksheet"), format!("{R}styles"), format!("{R}sharedStrings"));
    let mut v_knihy: Vec<(&str, &str, &str)> =
        (0..n).map(|i| (id[i].as_str(), typ_h.as_str(), ciele[i].as_str())).collect();
    v_knihy.push((&id[n], &typ_s, "styles.xml"));
    v_knihy.push((&id[n + 1], &typ_r, "sharedStrings.xml"));
    let mut subory: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", typy(&casti)),
        (
            "_rels/.rels",
            vztahy(&[
                ("rId1", VZTAH_DOKUMENT, "xl/workbook.xml"),
                ("rId2", VZTAH_VLASTNOSTI, "docProps/core.xml"),
            ]),
        ),
        ("docProps/core.xml", vlastnosti(z)),
        ("xl/workbook.xml", kniha.into_bytes()),
        ("xl/_rels/workbook.xml.rels", vztahy(&v_knihy)),
        ("xl/styles.xml", zosit.styly()),
        ("xl/sharedStrings.xml", zosit.retazce()),
    ];
    for (m, (_, x)) in mena_casti.iter().zip(harky) {
        subory.push((m.as_str(), x.into_bytes()));
    }
    zip(&subory)
}

impl Zosit {
    /// Úvodný hárok: nadpis zostavy a riadky textu v stĺpci A (široký, zalomený).
    fn harok_uvodu(&mut self, nazov: &str, riadky: &[Vec<Bunka>]) -> String {
        let mut t = format!(
            "{XML_HLAVICKA}<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
             xmlns:r=\"{R_NS}\"><sheetViews><sheetView tabSelected=\"1\" workbookViewId=\"0\"/></sheetViews>\
             <sheetFormatPr defaultRowHeight=\"15\"/><cols><col min=\"1\" max=\"1\" width=\"110\" customWidth=\"1\"/>\
             </cols><sheetData>"
        );
        let nadpis = Styl { tucne: true, farba: Some(AKCENT), velkost: 16, ..Styl::default() };
        t += &format!("<row r=\"1\">{}</row>", self.bunka(1, 0, &Bunka::nova(nazov), nadpis));
        for (i, r) in riadky.iter().enumerate() {
            let b = &r[0];
            let styl = Styl {
                tucne: b.tucne,
                kurziva: b.kurziva,
                farba: b.farba_textu,
                pozadie: b.farba_pozadia,
                velkost: 0,
                okraj: false,
            };
            t += &format!("<row r=\"{}\">{}</row>", i + 2, self.bunka(i + 2, 0, b, styl));
        }
        t += "</sheetData><pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" \
              footer=\"0.3\"/></worksheet>";
        t
    }
}

// ---------------------------------------------------------------- DOCX

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
/// Šírka textu strany A4 s okrajmi 2 cm (dvadsatiny bodu): 11906 − 2 × 1134.
const SIRKA_TEXTU: usize = 9638;

/// Behy textu (`<w:r>`) s vlastnosťami; nový riadok je `<w:br/>`.
fn behy(t: &str, tucne: bool, kurziva: bool, farba: Option<[u8; 3]>, velkost: Option<u8>) -> String {
    let mut vl = String::new();
    if tucne {
        vl += "<w:b/>";
    }
    if kurziva {
        vl += "<w:i/>";
    }
    if let Some(f) = farba {
        vl += &format!("<w:color w:val=\"{}\"/>", hex(f));
    }
    if let Some(v) = velkost {
        vl += &format!("<w:sz w:val=\"{v}\"/><w:szCs w:val=\"{v}\"/>");
    }
    let vl = if vl.is_empty() { String::new() } else { format!("<w:rPr>{vl}</w:rPr>") };
    let casti: Vec<String> =
        t.split('\n').map(|r| format!("<w:t xml:space=\"preserve\">{}</w:t>", xml(r))).collect();
    format!("<w:r>{vl}{}</w:r>", casti.join("<w:br/>"))
}

fn odsek(styl: Option<&str>, obsah: &str) -> String {
    match styl {
        Some(s) => format!("<w:p><w:pPr><w:pStyle w:val=\"{s}\"/></w:pPr>{obsah}</w:p>"),
        None => format!("<w:p>{obsah}</w:p>"),
    }
}

/// Tabuľka WordprocessingML: okraje, hlavička opakovaná na každej strane, štýl buniek, čísla doprava.
fn tabulka_docx(hlavicka: &[String], riadky: &[Vec<Bunka>]) -> String {
    let n = stlpcov(hlavicka, riadky);
    if n == 0 {
        return odsek(None, &behy("(bez údajov)", false, true, Some(SIVA), None));
    }
    // šírky stĺpcov podľa najdlhšieho textu (4 – 40 znakov)
    let z: Vec<usize> = (0..n)
        .map(|s| {
            riadky
                .iter()
                .filter_map(|r| r.get(s))
                .map(|b| znakov(&b.text))
                .chain(hlavicka.get(s).map(|h| znakov(h)))
                .max()
                .unwrap_or(0)
                .clamp(4, 40)
        })
        .collect();
    let spolu: usize = z.iter().sum();
    let sirky: Vec<usize> = z.iter().map(|x| SIRKA_TEXTU * x / spolu.max(1)).collect();
    let ciara =
        |m: &str| format!("<w:{m} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{}\"/>", hex(OKRAJ));
    let mut t = format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>{}{}{}{}{}{}</w:tblBorders>\
         <w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:top w:w=\"30\" w:type=\"dxa\"/><w:left w:w=\"70\" \
         w:type=\"dxa\"/><w:bottom w:w=\"30\" w:type=\"dxa\"/><w:right w:w=\"70\" w:type=\"dxa\"/></w:tblCellMar>\
         </w:tblPr><w:tblGrid>",
        ciara("top"),
        ciara("left"),
        ciara("bottom"),
        ciara("right"),
        ciara("insideH"),
        ciara("insideV")
    );
    for s in &sirky {
        t += &format!("<w:gridCol w:w=\"{s}\"/>");
    }
    t += "</w:tblGrid>";
    let bunka = |b: &Bunka, sirka: usize, hlavicka: bool| {
        let pozadie = if hlavicka { Some(HLAVICKA) } else { b.farba_pozadia };
        let shd = pozadie.map_or(String::new(), |f| {
            format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>", hex(f))
        });
        let jc = if b.je_cislo() { "<w:jc w:val=\"right\"/>" } else { "" };
        format!(
            "<w:tc><w:tcPr><w:tcW w:w=\"{sirka}\" w:type=\"dxa\"/>{shd}</w:tcPr><w:p><w:pPr><w:spacing w:before=\"0\" \
             w:after=\"0\"/>{jc}</w:pPr>{}</w:p></w:tc>",
            behy(&b.text, b.tucne || hlavicka, b.kurziva, b.farba_textu, Some(18))
        )
    };
    if !hlavicka.is_empty() {
        t += "<w:tr><w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>";
        for (s, sirka) in sirky.iter().enumerate() {
            t += &bunka(&Bunka::nova(hlavicka.get(s).map_or("", String::as_str)), *sirka, true);
        }
        t += "</w:tr>";
    }
    for r in riadky {
        t += "<w:tr><w:trPr><w:cantSplit/></w:trPr>";
        for (s, sirka) in sirky.iter().enumerate() {
            t += &bunka(r.get(s).unwrap_or(&Bunka::default()), *sirka, false);
        }
        t += "</w:tr>";
    }
    t += "</w:tbl>";
    t
}

/// `word/styles.xml`: predvolené písmo (Calibri 10 b., slovenčina), nadpis, podnadpis, nadpis 1, päta.
fn styly_docx() -> Vec<u8> {
    let akcent = hex(AKCENT);
    let siva = hex(SIVA);
    format!(
        "{XML_HLAVICKA}<w:styles xmlns:w=\"{W_NS}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" \
         w:hAnsi=\"Calibri\" w:eastAsia=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/>\
         <w:lang w:val=\"sk-SK\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"80\" w:line=\"259\" \
         w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/>\
         </w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/>\
         <w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:spacing w:after=\"60\"/></w:pPr><w:rPr><w:b/>\
         <w:color w:val=\"{akcent}\"/><w:sz w:val=\"40\"/><w:szCs w:val=\"40\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Subtitle\"><w:name w:val=\"Subtitle\"/><w:basedOn w:val=\"Normal\"/>\
         <w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:spacing w:after=\"200\"/></w:pPr><w:rPr>\
         <w:color w:val=\"{siva}\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/>\
         <w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"280\" w:after=\"100\"/>\
         <w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:b/><w:color w:val=\"{akcent}\"/><w:sz w:val=\"26\"/>\
         <w:szCs w:val=\"26\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Footer\"><w:name w:val=\"footer\"/><w:basedOn w:val=\"Normal\"/>\
         <w:pPr><w:jc w:val=\"center\"/></w:pPr><w:rPr><w:color w:val=\"{siva}\"/><w:sz w:val=\"16\"/>\
         <w:szCs w:val=\"16\"/></w:rPr></w:style></w:styles>"
    )
    .into_bytes()
}

/// `word/footer1.xml`: „Výsledky meraní · strana X z Y“.
fn pata_docx(z: &Zostava) -> Vec<u8> {
    format!(
        "{XML_HLAVICKA}<w:ftr xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\"><w:p><w:pPr><w:pStyle w:val=\"Footer\"/></w:pPr>\
         {}<w:fldSimple w:instr=\" PAGE \"><w:r><w:t>1</w:t></w:r></w:fldSimple>{}<w:fldSimple w:instr=\" NUMPAGES \">\
         <w:r><w:t>1</w:t></w:r></w:fldSimple></w:p></w:ftr>",
        behy(&format!("{} · strana ", z.nazov), false, false, None, None),
        behy(" z ", false, false, None, None)
    )
    .into_bytes()
}

/// DOCX: nadpis, podnadpis, odseky, tabuľky so štýlom buniek, graf ako tabuľka údajov; päta s číslom strany.
pub(super) fn docx(z: &Zostava) -> Vec<u8> {
    let mut telo = odsek(Some("Title"), &behy(&z.nazov, false, false, None, None));
    if !z.podnadpis.is_empty() {
        telo += &odsek(Some("Subtitle"), &behy(&z.podnadpis, false, false, None, None));
    }
    for c in &z.casti {
        match c {
            Cast::Odsek(t) => telo += &odsek(None, &behy(t, false, false, None, None)),
            Cast::Tabulka { nazov, hlavicka, riadky } => {
                telo += &odsek(Some("Heading1"), &behy(nazov, false, false, None, None));
                telo += &tabulka_docx(hlavicka, riadky);
                telo += "<w:p/>";
            }
            Cast::Graf { nazov, druh, .. } => {
                telo += &odsek(Some("Heading1"), &behy(nazov, false, false, None, None));
                let druh = match druh {
                    super::DruhGrafu::Ciary => "čiarový",
                    super::DruhGrafu::Stlpce => "stĺpcový",
                };
                telo += &odsek(
                    None,
                    &behy(
                        &format!("Údaje grafu ({druh} graf je nakreslený v zostave PDF a HTML)."),
                        false,
                        true,
                        Some(SIVA),
                        None,
                    ),
                );
                if let Some(g) = c.graf() {
                    let (h, r) = graf_ako_tabulka(&g);
                    telo += &tabulka_docx(&h, &r);
                }
                telo += "<w:p/>";
            }
        }
    }
    let dokument = format!(
        "{XML_HLAVICKA}<w:document xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\"><w:body>{telo}<w:sectPr>\
         <w:footerReference w:type=\"default\" r:id=\"rId2\"/><w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
         <w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"567\" w:footer=\"567\" \
         w:gutter=\"0\"/></w:sectPr></w:body></w:document>"
    );
    let (typ_s, typ_p) = (format!("{R}styles"), format!("{R}footer"));
    zip(&[
        (
            "[Content_Types].xml",
            typy(&[
                (
                    "word/document.xml",
                    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
                ),
                (
                    "word/styles.xml",
                    "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml",
                ),
                (
                    "word/footer1.xml",
                    "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml",
                ),
                ("docProps/core.xml", TYP_VLASTNOSTI),
            ]),
        ),
        (
            "_rels/.rels",
            vztahy(&[
                ("rId1", VZTAH_DOKUMENT, "word/document.xml"),
                ("rId2", VZTAH_VLASTNOSTI, "docProps/core.xml"),
            ]),
        ),
        ("docProps/core.xml", vlastnosti(z)),
        ("word/document.xml", dokument.into_bytes()),
        (
            "word/_rels/document.xml.rels",
            vztahy(&[("rId1", &typ_s, "styles.xml"), ("rId2", &typ_p, "footer1.xml")]),
        ),
        ("word/styles.xml", styly_docx()),
        ("word/footer1.xml", pata_docx(z)),
    ])
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::super::skusky::vymyslena;
    use super::*;

    /// Prečíta balík ZIP vlastnou kontrolou: koniec adresára, záznamy adresára, miestne hlavičky (rovnaké meno,
    /// veľkosti, CRC), metóda 0 a CRC-32 údajov. Vráti (meno, údaje) v poradí.
    pub(crate) fn citaj_zip(d: &[u8]) -> Vec<(String, Vec<u8>)> {
        let u16_ = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]) as usize;
        let u32_ = |i: usize| u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) as usize;
        let k = d.len() - 22;
        assert_eq!(u32_(k), 0x0605_4B50, "koniec ústredného adresára");
        let (pocet, velkost, zaciatok) = (u16_(k + 10), u32_(k + 12), u32_(k + 16));
        assert_eq!(u16_(k + 8), pocet);
        assert_eq!(zaciatok + velkost, k, "adresár je tesne pred koncom");
        let mut v = Vec::new();
        let mut i = zaciatok;
        for _ in 0..pocet {
            assert_eq!(u32_(i), 0x0201_4B50, "záznam adresára");
            let (metoda, crc, stlacene, povodne) = (u16_(i + 10), u32_(i + 16), u32_(i + 20), u32_(i + 24));
            let (n, doplnok, poznamka, posun) = (u16_(i + 28), u16_(i + 30), u16_(i + 32), u32_(i + 42));
            let meno = String::from_utf8(d[i + 46..i + 46 + n].to_vec()).unwrap();
            assert_eq!((metoda, stlacene), (0, povodne), "{meno}: uložené bez stlačenia");
            // miestna hlavička
            assert_eq!(u32_(posun), 0x0403_4B50, "{meno}: miestna hlavička");
            assert_eq!((u32_(posun + 14), u32_(posun + 18), u32_(posun + 22)), (crc, stlacene, povodne));
            let (ln, lx) = (u16_(posun + 26), u16_(posun + 28));
            assert_eq!(&d[posun + 30..posun + 30 + ln], meno.as_bytes());
            let data = &d[posun + 30 + ln + lx..posun + 30 + ln + lx + povodne];
            assert_eq!(crc32(data) as usize, crc, "{meno}: CRC-32");
            v.push((meno, data.to_vec()));
            i += 46 + n + doplnok + poznamka;
        }
        assert_eq!(i, k);
        v
    }

    /// Jednoduchá kontrola dobre utvoreného XML: párovanie značiek, úvodzovky vlastností, entity, jeden koreň.
    pub(crate) fn kontrola_xml(t: &str) -> Result<(), String> {
        let mut zasobnik: Vec<String> = Vec::new();
        let mut korenov = 0;
        let mut i = 0;
        let b = t.as_bytes();
        let entita = |s: &str| -> bool {
            let s = &s[1..];
            let Some(k) = s.find(';') else { return false };
            let e = &s[..k];
            matches!(e, "amp" | "lt" | "gt" | "quot" | "apos")
                || e.strip_prefix("#x").is_some_and(|h| u32::from_str_radix(h, 16).is_ok())
                || e.strip_prefix('#').is_some_and(|h| h.parse::<u32>().is_ok())
        };
        while i < b.len() {
            match b[i] {
                b'<' => {
                    let zvysok = &t[i..];
                    let koniec = |z: &str| zvysok.find(z).ok_or(format!("neukončené {z} na {i}"));
                    if zvysok.starts_with("<?") {
                        i += koniec("?>")? + 2;
                    } else if zvysok.starts_with("<!--") {
                        i += koniec("-->")? + 3;
                    } else if zvysok.starts_with("<![CDATA[") {
                        i += koniec("]]>")? + 3;
                    } else if zvysok.starts_with("<!") {
                        i += koniec(">")? + 1;
                    } else {
                        // značka: úvodzovky vo vlastnostiach môžu obsahovať „>“? nie – v našom XML je „>“ entita
                        let k = koniec(">")?;
                        let znacka = &zvysok[1..k];
                        if znacka.contains('<') {
                            return Err(format!("„<“ v značke na {i}"));
                        }
                        if let Some(meno) = znacka.strip_prefix('/') {
                            let meno = meno.trim();
                            match zasobnik.pop() {
                                Some(m) if m == meno => {}
                                m => return Err(format!("</{meno}> nezodpovedá <{m:?}> na {i}")),
                            }
                        } else {
                            let sama = znacka.ends_with('/');
                            let vnutro = znacka.trim_end_matches('/');
                            let meno = vnutro.split_whitespace().next().unwrap_or("").to_string();
                            if meno.is_empty() {
                                return Err(format!("prázdna značka na {i}"));
                            }
                            let vlastnosti = &vnutro[meno.len()..];
                            if !vlastnosti.matches('"').count().is_multiple_of(2) {
                                return Err(format!("nepárne úvodzovky v <{meno}>"));
                            }
                            for (j, _) in vlastnosti.match_indices('&') {
                                if !entita(&vlastnosti[j..]) {
                                    return Err(format!("neplatná entita v <{meno}>"));
                                }
                            }
                            if zasobnik.is_empty() {
                                korenov += 1;
                            }
                            if !sama {
                                zasobnik.push(meno);
                            }
                        }
                        i += k + 1;
                    }
                }
                b'&' => {
                    if !entita(&t[i..]) {
                        return Err(format!("neplatná entita na {i}"));
                    }
                    i += 1;
                }
                c => {
                    if zasobnik.is_empty() && !c.is_ascii_whitespace() {
                        return Err(format!("text mimo koreňa na {i}"));
                    }
                    i += 1;
                }
            }
        }
        if !zasobnik.is_empty() {
            return Err(format!("neukončené značky {zasobnik:?}"));
        }
        if korenov != 1 {
            return Err(format!("koreňov {korenov}"));
        }
        Ok(())
    }

    #[test]
    fn zip_sa_da_precitat() {
        let a = b"ahoj, ZIP".to_vec();
        let d = zip(&[("a.txt", a.clone()), ("priecinok/b.xml", vec![]), ("c", vec![0xFF; 1000])]);
        let v = citaj_zip(&d);
        assert_eq!(v.len(), 3);
        assert_eq!((v[0].0.as_str(), &v[0].1), ("a.txt", &a));
        assert_eq!(v[1].1.len(), 0);
        assert_eq!(v[2].1, vec![0xFF; 1000]);
        // CRC-32 skúšobného reťazca z normy
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn kontrola_xml_odhali_chyby() {
        assert!(kontrola_xml("<?xml version=\"1.0\"?><a x=\"1\"><b/>t&amp;<c>&#269;</c></a>").is_ok());
        assert!(kontrola_xml("<a><b></a></b>").is_err());
        assert!(kontrola_xml("<a>&nbsp;</a>").is_err());
        assert!(kontrola_xml("<a x=\"1></a>").is_err());
        assert!(kontrola_xml("<a/><b/>").is_err());
        assert!(kontrola_xml("<a>").is_err());
    }

    #[test]
    fn mena_harkov_a_stlpce() {
        let mut m = Vec::new();
        assert_eq!(
            meno_harku("Výsledky posledného dokončeného merania", "", &mut m),
            "Výsledky posledného dokončeného"
        );
        assert_eq!(
            meno_harku("Výsledky posledného dokončeného merania", "", &mut m),
            "Výsledky posledného dokonče (2)"
        );
        assert_eq!(meno_harku("a/b:c?[d]*\\", "", &mut m), "a-b-c--d---");
        assert_eq!(meno_harku("'citát'", "", &mut m), "citát");
        assert_eq!(meno_harku("  ", "", &mut m), "Hárok");
        assert_eq!(meno_harku("history", "", &mut m), "history-");
        assert_eq!(meno_harku("CITÁT", "", &mut m), "CITÁT (2)");
        assert_eq!(
            meno_harku("Teplota posledného merania", " (graf)", &mut m),
            "Teplota posledného meran (graf)"
        );
        assert_eq!(
            meno_harku("Teplota posledného merania", " (graf)", &mut m),
            "Teplota posledného m (graf) (2)"
        );
        assert!(m.iter().all(|x| x.chars().count() <= 31));
        assert_eq!(
            (stlpec(0), stlpec(25), stlpec(26), stlpec(27), stlpec(701), stlpec(702)),
            ("A".into(), "Z".into(), "AA".into(), "AB".into(), "ZZ".into(), "AAA".into())
        );
    }

    #[test]
    fn xlsx_balik_harky_stily_a_cisla() {
        let z = vymyslena();
        let v = citaj_zip(&xlsx(&z));
        let mena: Vec<&str> = v.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(
            &mena[..7],
            [
                "[Content_Types].xml",
                "_rels/.rels",
                "docProps/core.xml",
                "xl/workbook.xml",
                "xl/_rels/workbook.xml.rels",
                "xl/styles.xml",
                "xl/sharedStrings.xml"
            ]
        );
        for (meno, d) in &v {
            let t = std::str::from_utf8(d).unwrap();
            kontrola_xml(t).unwrap_or_else(|e| panic!("{meno}: {e}"));
        }
        let text = |m: &str| String::from_utf8(v.iter().find(|x| x.0 == m).unwrap().1.clone()).unwrap();
        // hárky: Zostava + 3 tabuľky + 3 grafy
        let kniha = text("xl/workbook.xml");
        assert_eq!(kniha.matches("<sheet ").count(), 7);
        assert!(kniha.contains("name=\"Zostava\"") && kniha.contains("name=\"Krabičky a posledné meranie\""));
        assert!(kniha.contains("name=\"Teplota posledného meran (graf)\""), "{kniha}");
        assert_eq!(v.iter().filter(|x| x.0.starts_with("xl/worksheets/sheet")).count(), 7);
        let typy = text("[Content_Types].xml");
        assert!(typy.contains("/xl/worksheets/sheet7.xml"));
        let retazce = text("xl/sharedStrings.xml");
        assert!(
            retazce.contains("X96 &quot;Max&quot;; Plus")
                && retazce.contains("RPi 3 B+ &lt;plast&gt; &amp; chladič")
        );
        assert!(retazce.contains("ľščťžýáíéúäôň"));
        let h2 = text("xl/worksheets/sheet2.xml");
        assert!(h2.contains("<v>48.25</v>"), "číslo ako číslo: {h2}");
        assert!(h2.contains("state=\"frozen\""));
        let stily = text("xl/styles.xml");
        assert!(
            stily.contains(&format!("FF{}", hex(super::super::DOBRE)))
                && stily.contains("<b/>")
                && stily.contains("<i/>")
        );
        assert!(stily.contains("patternType=\"gray125\""));
    }

    #[test]
    fn docx_balik_odseky_tabulky_a_pata() {
        let v = citaj_zip(&docx(&vymyslena()));
        for (meno, d) in &v {
            kontrola_xml(std::str::from_utf8(d).unwrap()).unwrap_or_else(|e| panic!("{meno}: {e}"));
        }
        let d = String::from_utf8(v.iter().find(|x| x.0 == "word/document.xml").unwrap().1.clone()).unwrap();
        assert!(d.contains("Výsledky meraní – skúška") && d.contains("<w:tblHeader/>"));
        assert!(d.contains(&format!("w:fill=\"{}\"", hex(super::super::VAROVANIE))));
        assert!(d.contains("bez správy</w:t><w:br/><w:t xml:space=\"preserve\">od 12:40"));
        assert!(d.contains("<w:jc w:val=\"right\"/>"), "čísla doprava");
        assert_eq!(
            d.matches("<w:tbl>").count(),
            5,
            "2 tabuľky + 3 grafy ako údaje (prázdna tabuľka je odsek)"
        );
        let p = String::from_utf8(v.iter().find(|x| x.0 == "word/footer1.xml").unwrap().1.clone()).unwrap();
        assert!(p.contains(" PAGE ") && p.contains(" NUMPAGES "));
    }
}
