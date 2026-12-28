#!/usr/bin/env python3
"""Kresby do programu ORCHIDEA (len štandardná knižnica Pythonu).

Vstup sú kresby v štyroch pracovných farbách: hárok SVG (mriežka 1, 2 x 2 alebo 3 x 3, každá kresba je skupina
<g id="meno">) alebo hotové jednotlivé kresby Večernice (triedy f1 až f4). Výstup je jeden malý SVG na kresbu:

- pevné farby nahradia triedy (f1 tmavá, f2 stredná, f3 svetlá), skutočnú farbu im dá vzhľad programu,
- hviezda (štvrtá farba, znak Večernice) zmizne a na jej mieste je malá orchidea – znak ORCHIDEY,
- čokoľvek iné než dovolené značky, vlastnosti a farby je chyba.

    python3 nastroje/kresby.py harok.svg [ďalšie.svg …]      kresby zapíše do src/kresby
"""
import math
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

VYSTUP = Path(__file__).resolve().parent.parent / "src" / "kresby"
FARBY = {"#0b3a40": "1", "#e8704a": "2", "#f6c9a8": "3", "#ffc531": "4"}
ZNACKY = {"g", "path", "circle", "ellipse", "rect", "line", "polyline", "polygon"}
VLASTNOSTI = {
    "d", "cx", "cy", "r", "rx", "ry", "x", "y", "x1", "y1", "x2", "y2", "points", "width", "height", "transform",
    "fill-rule", "clip-rule", "stroke-width", "stroke-linecap", "stroke-linejoin", "stroke-miterlimit",
}
CISLO = r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?"
JEDNA = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)


def nasob(m, n):
    a, b, c, d, e, f = m
    g, h, i, j, k, l = n
    return (a * g + c * h, b * g + d * h, a * i + c * j, b * i + d * j, a * k + c * l + e, b * k + d * l + f)


def matica(t):
    m = JEDNA
    for druh, arg in re.findall(r"(\w+)\s*\(([^)]*)\)", t or ""):
        v = [float(x) for x in re.findall(CISLO, arg)]
        if druh == "translate":
            n = (1, 0, 0, 1, v[0], v[1] if len(v) > 1 else 0)
        elif druh == "scale":
            n = (v[0], 0, 0, v[1] if len(v) > 1 else v[0], 0, 0)
        elif druh == "rotate":
            u = math.radians(v[0])
            n = (math.cos(u), math.sin(u), -math.sin(u), math.cos(u), 0, 0)
            if len(v) == 3:
                n = nasob(nasob((1, 0, 0, 1, v[1], v[2]), n), (1, 0, 0, 1, -v[1], -v[2]))
        elif druh == "matrix" and len(v) == 6:
            n = tuple(v)
        else:
            raise ValueError(f"neznáma premena {druh}")
        m = nasob(m, n)
    return m


def body_cesty(d):
    """Koncové body úsekov cesty – hroty hviezdy, jej strany sú prehnuté dovnútra."""
    pocet = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "S": 4, "Q": 4, "T": 2, "A": 7, "Z": 0}
    x = y = zx = zy = 0.0
    v = []
    for prikaz, arg in re.findall(r"([MLHVCSQTAZmlhvcsqtaz])([^MLHVCSQTAZmlhvcsqtaz]*)", d):
        c = [float(n) for n in re.findall(CISLO, arg)]
        p, rel = prikaz.upper(), prikaz.islower()
        n = pocet[p]
        if n == 0:
            x, y = zx, zy
            continue
        for i in range(0, len(c) - n + 1, n):
            u = c[i:i + n]
            if p == "H":
                x = u[0] + (x if rel else 0)
            elif p == "V":
                y = u[0] + (y if rel else 0)
            else:
                x, y = u[-2] + (x if rel else 0), u[-1] + (y if rel else 0)
            if p == "M" and i == 0:
                zx, zy = x, y
            v.append((x, y))
    return v


def body(u):
    h = lambda k: float(u.get(k, 0))
    druh = znacka(u)
    if druh == "path":
        return body_cesty(u.get("d", ""))
    if druh in ("polygon", "polyline"):
        c = [float(n) for n in re.findall(CISLO, u.get("points", ""))]
        return list(zip(c[::2], c[1::2]))
    raise ValueError(f"hviezda nemôže byť <{druh}>")


def znacka(u):
    return u.tag.rsplit("}", 1)[-1]


def orchidea(cx, cy, r):
    """Malý kvet Phalaenopsis: tri kališné lístky, dva široké lupienky, pysk a stred (tvar je vlastný)."""
    uzky = "M0-5C-22-14-19-44 0-46C19-44 22-14 0-5Z"
    siroky = "M0-3C-30-14-27-42 0-46C27-42 30-14 0-3Z"
    v = "".join(f'<path class="kl" d="{uzky}" transform="rotate({u})"/>' for u in (0, 143, 217))
    v += "".join(f'<path class="kl" d="{siroky}" transform="rotate({u})"/>' for u in (72, 288))
    v += '<path class="kp" d="M0-8C10-8 14 0 11 8C8 17 4 18 0 24C-4 18-8 17-11 8C-14 0-10-8 0-8Z"/>'
    v += '<circle class="kz" cy="-2" r="4.6"/>'
    return f'<g transform="translate({cx:.1f} {cy:.1f}) scale({r / 46:.4f})">{v}</g>'


class Kresba:
    def __init__(self, meno):
        self.meno, self.hviezdy = meno, []

    def farba(self, f):
        f = f.lower()
        if f not in FARBY:
            raise ValueError(f"farba {f} nie je v palete")
        return FARBY[f]

    def zapis(self, u, farby, m):
        druh = znacka(u)
        if druh not in ZNACKY:
            raise ValueError(f"nedovolená značka <{druh}>")
        farby, vl, triedy = dict(farby), [], set((u.get("class") or "").split())
        for k, x in u.attrib.items():
            if k in ("id", "class") or (k in ("opacity", "fill-opacity", "stroke-opacity") and float(x) == 1):
                continue
            if k in ("fill", "stroke"):
                farby[k] = x
                continue
            if k not in VLASTNOSTI or "url(" in x or '"' in x or "<" in x:
                raise ValueError(f"nedovolená vlastnosť {k}")
            miest = 5 if k == "transform" else 2
            x = re.sub(r"-?\d*\.\d{3,}", lambda c: f"{float(c[0]):.{miest}f}".rstrip("0").rstrip("."), x)
            vl.append(f' {k}="{x}"')
        m = nasob(m, matica(u.get("transform")))
        if druh == "g":
            vnutri = "".join(self.zapis(d, farby, m) for d in u)
            return f"<g{''.join(vl)}>{vnutri}</g>" if vnutri else ""
        if not triedy:
            if farby.get("fill", "#000") != "none":
                triedy.add("f" + self.farba(farby.get("fill", "#000")))
            if farby.get("stroke", "none") != "none":
                triedy.add("s" + self.farba(farby["stroke"]))
        if not triedy <= {f"{a}{b}" for a in "fs" for b in "1234"}:
            raise ValueError(f"neznáma trieda {triedy}")
        if "f4" in triedy or "s4" in triedy:
            a, b, c, d, e, f = m
            self.hviezdy.append([(a * x + c * y + e, b * x + d * y + f) for x, y in body(u)])
            return ""
        if not any(t[0] == "f" for t in triedy):
            vl.append(' fill="none"')
        return f'<{druh} class="{" ".join(sorted(triedy))}"{"".join(vl)}/>'

    def svg(self, u, ram):
        telo = self.zapis(u, {}, JEDNA)
        if len(self.hviezdy) != 1:
            raise ValueError(f"hviezd je {len(self.hviezdy)}, má byť jedna")
        xs, ys = zip(*self.hviezdy[0])
        r = max(max(xs) - min(xs), max(ys) - min(ys)) / 2 * 1.12
        kvet = orchidea((max(xs) + min(xs)) / 2, (max(ys) + min(ys)) / 2, r)
        ram = " ".join(f"{x:.2f}".rstrip("0").rstrip(".") for x in ram)
        return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{ram}">{telo}{kvet}</svg>\n'


def kresby(cesta):
    s = ET.parse(cesta).getroot()
    x0, y0, w, h = (float(x) for x in re.split(r"[\s,]+", s.get("viewBox").strip()))
    skupiny = [d for d in s if znacka(d) == "g" and d.get("id")]
    if not skupiny:  # jedna hotová kresba, meno je meno súboru
        g = ET.Element("g")
        g.extend(list(s))
        return {cesta.stem: Kresba(cesta.stem).svg(g, (x0, y0, w, h))}
    n = math.isqrt(len(skupiny))
    if n * n != len(skupiny) or len(skupiny) != len(list(s)):
        raise ValueError(f"na hárku je {len(skupiny)} kresieb a {len(list(s))} prvkov, čakám mriežku a nič navyše")
    v = {}
    for i, g in enumerate(skupiny):
        meno = g.get("id")
        if not re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+)*", meno) or meno in v:
            raise ValueError(f"zlé meno kresby {meno}")
        try:
            v[meno] = Kresba(meno).svg(g, (x0 + i % n * w / n, y0 + i // n * h / n, w / n, h / n))
        except ValueError as e:
            raise ValueError(f"{meno}: {e}") from e
    return v


def main():
    zle = 0
    for c in map(Path, sys.argv[1:]):
        try:
            for meno, t in kresby(c).items():
                (VYSTUP / f"{meno}.svg").write_text(t, encoding="utf-8")
                print(meno)
        except (ValueError, ET.ParseError, KeyError) as e:
            print(f"{c.name}: {e}", file=sys.stderr)
            zle = 1
    return zle


if __name__ == "__main__":
    sys.exit(main())
