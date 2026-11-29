#!/usr/bin/env python3
"""Nezávislí rozhodcovia exportu zostáv zberača meraní (fáza 3) – len v CI.

Overí súbory, ktoré zapísala skúška `export_subory` (vymyslená zostava `skuska.*` a zostava z vymysleného priečinka
MERANIA `merania.*`) a príkaz `orchidea-zberac --export` (`prikaz.*`):

  CSV   – BOM UTF-8, oddeľovač „;“, čítanie modulom csv (úvodzovky podľa RFC 4180), diakritika
  XLSX  – zipfile.testzip (CRC-32), xml.dom.minidom pre každú časť XML, openpyxl: hárky, bunky, čísla, štýly
  DOCX  – zipfile.testzip, xml.dom.minidom, python-docx: názov, odseky, tabuľky s diakritikou
  HTML  – html.parser (párovanie značiek), každé vložené SVG cez xml.dom.minidom
  PDF   – qpdf --check, pdfinfo (počet strán, názov v UTF-16), pdftotext (text STONKA je vektor – text sa
          nenájde, to je v poriadku), pdftoppm: strana sa vykreslí a nie je prázdna

Použitie: python3 over_export.py <priečinok>. Výsledok v Markdowne na štandardný výstup, návratový kód 1 pri chybe.
"""

import csv
import html.parser
import io
import subprocess
import sys
import xml.dom.minidom
import zipfile
from pathlib import Path

chyby = []
riadky = []


def over(podmienka, text):
    if not podmienka:
        chyby.append(text)
    return podmienka


def zip_a_xml(cesta):
    z = zipfile.ZipFile(cesta)
    zla = z.testzip()
    over(zla is None, f"{cesta.name}: CRC nesedí v {zla}")
    casti = 0
    for meno in z.namelist():
        if meno.endswith((".xml", ".rels")):
            try:
                xml.dom.minidom.parseString(z.read(meno))
                casti += 1
            except Exception as e:  # noqa: BLE001 – rozhodca hlási každú chybu
                over(False, f"{cesta.name}/{meno}: XML – {e}")
    return z, casti


def over_csv(cesta):
    d = cesta.read_bytes()
    over(d.startswith(b"\xef\xbb\xbf"), f"{cesta.name}: chýba BOM")
    text = d.decode("utf-8-sig")
    r = list(csv.reader(io.StringIO(text, newline=""), delimiter=";"))
    over(r and r[0][0].startswith("Výsledky meraní"), f"{cesta.name}: nadpis")
    if cesta.stem == "skuska":
        over(["2", 'X96 "Max"; Plus', "bez správy\nod 12:40", "48,25"] in r, f"{cesta.name}: úvodzovky a nový riadok")
        over(any(x and x[0] == "03 RPi 3 B+" and "61,5" in x for x in r), f"{cesta.name}: údaje grafu")
    return f"{len(r)} riadkov, {sum(1 for x in r if x == [])} prázdnych (oddeľujú tabuľky)"


def over_xlsx(cesta):
    import openpyxl

    _, casti = zip_a_xml(cesta)
    wb = openpyxl.load_workbook(cesta)
    over(all(len(m) <= 31 for m in wb.sheetnames), f"{cesta.name}: meno hárka > 31 znakov")
    over(wb.sheetnames[0] == "Zostava", f"{cesta.name}: prvý hárok")
    over((wb.properties.title or "").startswith("Výsledky meraní"), f"{cesta.name}: názov dokumentu")
    if cesta.stem == "skuska":
        ws = wb["Krabičky a posledné meranie"]
        over(ws["B4"].value == 'X96 "Max"; Plus' and ws["B4"].font.b, f"{cesta.name}: tučná bunka s úvodzovkami")
        over(ws["D4"].value == 48.25 and isinstance(ws["D4"].value, float), f"{cesta.name}: číslo ako číslo")
        over(ws["C4"].fill.fgColor.rgb == "FFFFF1C7" and ws["C4"].font.i, f"{cesta.name}: výplň a kurzíva")
        over(ws["B5"].value == "RPi 3 B+ <plast> & chladič", f"{cesta.name}: znaky < > &")
        over("ľščťžýáíéúäôň" in str(wb["Dlhá tabuľka (viac strán)"]["B3"].value), f"{cesta.name}: diakritika")
    if cesta.stem in ("merania", "prikaz"):
        ws = wb[wb.sheetnames[2]]
        hodnoty = [c.value for r in ws.iter_rows() for c in r]
        over("Teplota najvyššia" in hodnoty, f"{cesta.name}: ukazovatele")
    if cesta.stem == "merania":
        over("57,0 °C (v 2:00)" in hodnoty, f"{cesta.name}: výsledok merania")
    return f"{len(wb.sheetnames)} hárkov, {casti} častí XML"


def over_docx(cesta):
    import docx

    _, casti = zip_a_xml(cesta)
    d = docx.Document(cesta)
    over((d.core_properties.title or "").startswith("Výsledky meraní"), f"{cesta.name}: názov dokumentu")
    over(d.paragraphs[0].text.startswith("Výsledky meraní"), f"{cesta.name}: nadpis")
    over(len(d.tables) >= 3, f"{cesta.name}: tabuľky")
    bunky = [c.text for t in d.tables for r in t.rows for c in r.cells]
    over(any("Krabička" in b for b in bunky), f"{cesta.name}: hlavička tabuľky")
    if cesta.stem == "skuska":
        over('X96 "Max"; Plus' in bunky and "bez správy\nod 12:40" in bunky, f"{cesta.name}: bunky")
    return f"{len(d.paragraphs)} odsekov, {len(d.tables)} tabuliek, {casti} častí XML"


class Parovanie(html.parser.HTMLParser):
    PRAZDNE = {"meta", "br", "link", "img", "hr", "input", "col", "wbr", "source", "area", "base"}

    def __init__(self):
        super().__init__()
        self.zasobnik, self.prvkov, self.chyby, self.titulok, self._v_titulku = [], 0, [], "", False

    def handle_starttag(self, tag, attrs):
        self.prvkov += 1
        self._v_titulku = tag == "title" and "svg" not in self.zasobnik
        if tag not in self.PRAZDNE:
            self.zasobnik.append(tag)

    def handle_startendtag(self, tag, attrs):
        self.prvkov += 1

    def handle_endtag(self, tag):
        if not self.zasobnik or self.zasobnik[-1] != tag:
            self.chyby.append(f"</{tag}> nezodpovedá {self.zasobnik[-1:] or 'ničomu'}")
        else:
            self.zasobnik.pop()
        self._v_titulku = False

    def handle_data(self, data):
        if self._v_titulku:
            self.titulok += data


def over_html(cesta):
    t = cesta.read_text(encoding="utf-8")
    p = Parovanie()
    p.feed(t)
    p.close()
    over(not p.chyby and not p.zasobnik, f"{cesta.name}: značky {p.chyby[:3]} {p.zasobnik}")
    over(p.titulok.startswith("Výsledky meraní"), f"{cesta.name}: titulok „{p.titulok}“")
    over("prefers-color-scheme:dark" in t, f"{cesta.name}: tmavý vzhľad")
    svg = 0
    i = t.find("<svg ")
    while i >= 0:
        k = t.index("</svg>", i) + 6
        try:
            xml.dom.minidom.parseString(t[i:k])
            svg += 1
        except Exception as e:  # noqa: BLE001
            over(False, f"{cesta.name}: SVG – {e}")
        i = t.find("<svg ", k)
    over(svg >= 1, f"{cesta.name}: žiadny graf SVG")
    return f"{p.prvkov} prvkov, {svg} SVG"


def over_pdf(cesta):
    q = subprocess.run(["qpdf", "--check", str(cesta)], capture_output=True, text=True)
    over(q.returncode == 0, f"{cesta.name}: qpdf --check – {q.stdout[-300:]} {q.stderr[-300:]}")
    info = subprocess.run(["pdfinfo", str(cesta)], capture_output=True, text=True, encoding="utf-8")
    over(info.returncode == 0, f"{cesta.name}: pdfinfo – {info.stderr[-300:]}")
    pole = dict(r.split(":", 1) for r in info.stdout.splitlines() if ":" in r)
    stran = int(pole.get("Pages", "0").strip() or 0)
    over(stran >= 1, f"{cesta.name}: strany")
    over(pole.get("Title", "").strip().startswith("Výsledky meraní"), f"{cesta.name}: názov „{pole.get('Title')}“")
    if cesta.stem == "skuska":
        over(stran >= 3, f"{cesta.name}: dlhá tabuľka na viac stranách ({stran})")
    text = subprocess.run(["pdftotext", str(cesta), "-"], capture_output=True).stdout
    # prvá strana sa vykreslí a nie je prázdna (vektorový text a tabuľky)
    pgm = subprocess.run(["pdftoppm", "-gray", "-r", "30", "-f", "1", "-l", "1", str(cesta)], capture_output=True).stdout
    tmave = 0
    if pgm.startswith(b"P5"):
        casti = pgm.split(maxsplit=4)
        tmave = sum(1 for b in casti[4] if b < 160)
    over(tmave > 300, f"{cesta.name}: prvá strana je prázdna ({tmave} tmavých bodov)")
    return f"strán {stran}, qpdf ✓, text pdftotext {len(text.strip())} B (vektor), tmavých bodov strany 1: {tmave}"


def main():
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    koren = Path(sys.argv[1])
    overovace = {".csv": over_csv, ".xlsx": over_xlsx, ".docx": over_docx, ".html": over_html, ".pdf": over_pdf}
    subory = sorted(p for p in koren.iterdir() if p.suffix in overovace)
    for p in subory:
        pred = len(chyby)
        try:
            vysledok = overovace[p.suffix](p)
        except Exception as e:  # noqa: BLE001
            over(False, f"{p.name}: {type(e).__name__}: {e}")
            vysledok = "–"
        stav = "✅" if len(chyby) == pred else "❌"
        riadky.append(f"| {stav} | `{p.name}` | {p.stat().st_size} B | {vysledok} |")
    over(len(subory) >= 15, f"súborov {len(subory)} (čakám 15: skuska, merania a prikaz × 5 formátov)")
    print("### Zberač – export zostáv (CSV, XLSX, DOCX, HTML, PDF) – nezávislí rozhodcovia\n")
    print("| | súbor | veľkosť | rozhodcovia |\n|---|---|---|---|")
    print("\n".join(riadky))
    if chyby:
        print("\n**Chyby:**\n")
        print("\n".join(f"- {c}" for c in chyby))
        return 1
    print(f"\n**Všetkých {len(subory)} súborov prešlo.**")
    return 0


if __name__ == "__main__":
    sys.exit(main())
