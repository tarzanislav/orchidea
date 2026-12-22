#!/usr/bin/env python3
"""H374 – generátor štartovacích obrázkov ORCHIDEA (SVG). Len štandardná knižnica Pythonu.

Kvet Phalaenopsis spredu: horný kališný lístok (sepal), dva bočné kališné lístky, dva široké korunné lístky
(petaly), pysk (labellum) s dvoma bočnými lalokmi, žltým mozolom a stredným lalokom s dvoma úponkami,
stĺpik v strede. Všetko je kreslené kódom (vlastné krivky), nápis ORCHIDEA vlastnými ťahmi písmen.
"""

import math
import re
import sys

W, H = 1920, 1080
# Rezervované miesto pre program (rovnaké vo všetkých variantoch, body pri 1920 × 1080):
TEXT_Y = 872      # stred riadku textu
PAS_Y = 932       # horný okraj pásu priebehu
PAS_W, PAS_H = 560, 6
NAPIS_Y = 786     # účiar (spodok) nápisu ORCHIDEA
NAPIS_V = 64      # výška písmen


def f(x):
    return f"{x:.1f}"


class Svg:
    def __init__(self):
        self.defs = []
        self.body = []
        self.n = 0

    def id(self, p):
        self.n += 1
        return f"{p}{self.n}"

    def lin(self, a, b, stops):
        i = self.id("l")
        s = "".join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{op}"/>' for o, c, op in stops)
        self.defs.append(f'<linearGradient id="{i}" gradientUnits="userSpaceOnUse" x1="{f(a[0])}" y1="{f(a[1])}" '
                         f'x2="{f(b[0])}" y2="{f(b[1])}">{s}</linearGradient>')
        return i

    def rad(self, c, r, stops, fc=None, sy=1.0):
        i = self.id("r")
        s = "".join(f'<stop offset="{o}" stop-color="{col}" stop-opacity="{op}"/>' for o, col, op in stops)
        fx = f' fx="{f(fc[0])}" fy="{f(fc[1])}"' if fc else ""
        tr = ""
        if sy != 1.0:
            tr = f' gradientTransform="translate({f(c[0])} {f(c[1])}) scale(1 {sy}) translate({f(-c[0])} {f(-c[1])})"'
        self.defs.append(f'<radialGradient id="{i}" gradientUnits="userSpaceOnUse" cx="{f(c[0])}" cy="{f(c[1])}" '
                         f'r="{f(r)}"{fx}{tr}>{s}</radialGradient>')
        return i

    def clip(self, d):
        i = self.id("c")
        self.defs.append(f'<clipPath id="{i}"><path d="{d}"/></clipPath>')
        return i

    def add(self, s):
        self.body.append(s)

    def text(self):
        return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">\n'
                f'<!-- ORCHIDEA – štartovací obrázok (H374). Pôvodná grafika projektu ORCHIDEA, kreslená kódom. -->\n'
                f'<defs>\n<filter id="rozmaz" x="-30%" y="-30%" width="160%" height="160%">'
                f'<feGaussianBlur stdDeviation="9"/></filter>\n'
                f'<filter id="rozmaz2" x="-50%" y="-50%" width="200%" height="200%">'
                f'<feGaussianBlur stdDeviation="3"/></filter>\n'
                f'<filter id="ziara" x="-50%" y="-50%" width="200%" height="200%">'
                f'<feGaussianBlur stdDeviation="40"/></filter>\n'
                + "\n".join(self.defs) + "\n</defs>\n" + "\n".join(self.body) + "\n</svg>\n")


# ---------------------------------------------------------------- geometria

def catmull(pts, closed=True):
    """Hladká krivka cez body (Catmull-Rom → kubické Bézierove oblúky)."""
    n = len(pts)
    d = f"M{f(pts[0][0])},{f(pts[0][1])}"
    rng = range(n) if closed else range(n - 1)
    for i in rng:
        p0 = pts[(i - 1) % n] if closed or i > 0 else pts[0]
        p1 = pts[i]
        p2 = pts[(i + 1) % n]
        p3 = pts[(i + 2) % n] if closed or i + 2 < n else pts[-1]
        c1 = (p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6)
        d += f"C{f(c1[0])},{f(c1[1])} {f(c2[0])},{f(c2[1])} {f(p2[0])},{f(p2[1])}"
    return d + ("Z" if closed else "")


class Listok:
    """Lístok: os z bodu B smerom `uhol` (stupne, 0 = doprava, 90 = nadol), dĺžka L, profil polovičnej šírky."""

    def __init__(self, B, uhol, L, sirka, profil, ohyb=0.0, vlna=0.0, faza=0.0):
        self.B, self.L, self.sirka, self.profil, self.ohyb = B, L, sirka, profil, ohyb
        a = math.radians(uhol)
        self.d = (math.cos(a), math.sin(a))
        self.nv = (-self.d[1], self.d[0])
        self.vlna, self.faza = vlna, faza

    def os(self, t):
        k = self.ohyb * self.L * t * t
        return (self.B[0] + self.d[0] * self.L * t + self.nv[0] * k,
                self.B[1] + self.d[1] * self.L * t + self.nv[1] * k)

    def h(self, t, strana=1):
        w = self.sirka / 2 * self.profil(t)
        return w * (1 + self.vlna * math.sin(t * 17 + self.faza + strana * 1.3))

    def bod(self, t, v):
        """v ∈ [-1, 1] naprieč lístkom."""
        o = self.os(t)
        h = self.h(t, 1 if v >= 0 else -1)
        return (o[0] + self.nv[0] * h * v, o[1] + self.nv[1] * h * v)

    def obrys(self, n=22):
        ts = [math.sin(i / n * math.pi / 2) for i in range(n + 1)]
        prava = [self.bod(t, 1) for t in ts[1:]]
        lava = [self.bod(t, -1) for t in reversed(ts[1:-1])]
        return catmull([self.B] + prava + lava)

    @property
    def spicka(self):
        return self.os(1.0)


def prof_mocnina(p, q):
    tm = p / (p + q)
    m = tm ** p * (1 - tm) ** q
    return lambda t: max(0.0, t) ** p * max(0.0, 1 - t) ** q / m


def prof_uzly(uzly):
    """Profil z uzlov (t, šírka 0..1) s kosínusovou interpoláciou."""
    def g(t):
        for (t0, w0), (t1, w1) in zip(uzly, uzly[1:]):
            if t0 <= t <= t1:
                u = (t - t0) / (t1 - t0) if t1 > t0 else 0
                u = (1 - math.cos(u * math.pi)) / 2
                return w0 + (w1 - w0) * u
        return uzly[-1][1]
    return g


# ---------------------------------------------------------------- kreslenie lístka

def nakresli_listok(svg, l, farby, styl, zilky=9, tien=True, svetlo=(-0.5, -0.7)):
    d = l.obrys()
    base, mid, edge = farby["zaklad"], farby["stred"], farby["okraj"]
    if tien and styl != "styl":
        svg.add(f'<path d="{d}" fill="#000" opacity="0.38" filter="url(#rozmaz)" transform="translate(0 7)"/>')
    if styl == "styl":
        g = svg.lin(l.B, l.spicka, [(0, base, farby.get("op", 0.9)), (0.55, mid, farby.get("op", 0.9)),
                                    (1, edge, farby.get("op", 0.9))])
        svg.add(f'<path d="{d}" fill="url(#{g})" stroke="{farby["linka"]}" stroke-width="2.2" '
                f'stroke-opacity="0.9" stroke-linejoin="round"/>')
        # jemná vnútorná linka (stredová žilka) – štylizovane
        pts = [l.bod(t, 0) for t in (0.12, 0.4, 0.7, 0.86)]
        svg.add(f'<path d="{catmull(pts, False)}" fill="none" stroke="{farby["linka"]}" stroke-width="1.4" '
                f'stroke-opacity="0.35" stroke-linecap="round"/>')
        return
    g = svg.lin(l.B, l.spicka, [(0, base, 1), (0.42, mid, 1), (0.85, edge, 1), (1, edge, 1)])
    svg.add(f'<path d="{d}" fill="url(#{g})"/>')
    c = svg.clip(d)
    # mäkké svetlo zhora zľava
    o = l.os(0.55)
    hl = (o[0] + svetlo[0] * l.sirka * 0.3, o[1] + svetlo[1] * l.sirka * 0.3)
    r = svg.rad(hl, l.L * 0.75, [(0, "#ffffff", farby.get("lesk", 0.22)), (1, "#ffffff", 0)])
    svg.add(f'<g clip-path="url(#{c})">')
    svg.add(f'<circle cx="{f(hl[0])}" cy="{f(hl[1])}" r="{f(l.L * 0.75)}" fill="url(#{r})"/>')
    # žilky – od bázy k špičke, vejárovito, slabnú k okraju
    gz = svg.lin(l.B, l.spicka, [(0, farby["zilka"], farby.get("zilka_op", 0.55)),
                                 (0.6, farby["zilka"], farby.get("zilka_op", 0.55) * 0.5),
                                 (0.95, farby["zilka"], 0)])
    for i in range(zilky):
        v = -0.86 + 1.72 * i / (zilky - 1)
        pts = [l.bod(t, v * (0.55 + 0.45 * math.sin(min(1, t * 1.6) * math.pi / 2))) for t in
               (0.04, 0.18, 0.34, 0.5, 0.66, 0.8, 0.92)]
        sw = 1.7 if abs(v) < 0.1 else 1.1
        svg.add(f'<path d="{catmull(pts, False)}" fill="none" stroke="url(#{gz})" stroke-width="{sw}" '
                f'stroke-linecap="round"/>')
    # tieň pri báze (lístky sa tu prekrývajú) a jemný svetlejší lem
    tb = svg.rad(l.B, l.L * 0.45, [(0, farby.get("baza_tien", "#000"), farby.get("baza_op", 0.35)),
                                   (1, "#000", 0)])
    svg.add(f'<circle cx="{f(l.B[0])}" cy="{f(l.B[1])}" r="{f(l.L * 0.45)}" fill="url(#{tb})"/>')
    svg.add(f'<path d="{d}" fill="none" stroke="{farby.get("lem", edge)}" stroke-width="5" stroke-opacity="0.35" '
            f'filter="url(#rozmaz2)"/>')
    svg.add('</g>')


# ---------------------------------------------------------------- kvet Phalaenopsis

def kvet(svg, cx, cy, R, p, styl="real", natocenie=0.0, faza=0.0):
    """Kvet so stredom (cx, cy), polomer R ≈ dĺžka korunného lístka."""
    def U(u):
        return u + natocenie

    def P(x, y):
        a = math.radians(natocenie)
        return (cx + R * (x * math.cos(a) - y * math.sin(a)), cy + R * (x * math.sin(a) + y * math.cos(a)))

    vl = 0.0 if styl == "styl" else 0.012
    # kališné lístky (sepaly): horný a dva bočné
    sep_prof = prof_mocnina(0.62, 0.55)
    horny = Listok(P(0, 0.02), U(-90), R * 1.0, R * 0.52, sep_prof, ohyb=0.02, vlna=vl, faza=faza)
    bocny_l = Listok(P(-0.03, 0.05), U(124), R * 0.93, R * 0.46, sep_prof, ohyb=-0.06, vlna=vl, faza=faza + 1)
    bocny_p = Listok(P(0.03, 0.05), U(56), R * 0.93, R * 0.46, sep_prof, ohyb=0.06, vlna=vl, faza=faza + 2)
    # korunné lístky (petaly) – široké, takmer okrúhle
    pet_prof = prof_mocnina(0.95, 0.42)
    lavy = Listok(P(-0.02, -0.02), U(192), R * 1.0, R * 1.06, pet_prof, ohyb=-0.05, vlna=vl, faza=faza + 3)
    pravy = Listok(P(0.02, -0.02), U(-12), R * 1.0, R * 1.06, pet_prof, ohyb=0.05, vlna=vl, faza=faza + 4)

    for l in (horny, bocny_l, bocny_p):
        nakresli_listok(svg, l, p["sepal"], styl, zilky=7, tien=False)
    for l in (lavy, pravy):
        nakresli_listok(svg, l, p["petal"], styl, zilky=11)

    # pysk – bočné laloky (vzpriamené po stranách stĺpika)
    lal_prof = prof_uzly([(0, 0.4), (0.3, 0.9), (0.75, 1.0), (1, 0.15)])
    lalok_l = Listok(P(-0.055, 0.2), U(-104), R * 0.32, R * 0.19, lal_prof, ohyb=-0.18)
    lalok_p = Listok(P(0.055, 0.2), U(-76), R * 0.32, R * 0.19, lal_prof, ohyb=0.18)
    # stredný lalok – úzka šija, kosoštvorcová čepeľ, úponky na konci
    stred_prof = prof_uzly([(0, 0.42), (0.2, 0.3), (0.52, 1.0), (0.8, 0.62), (1, 0.1)])
    stred = Listok(P(0, 0.14), U(90), R * 0.56, R * 0.42, stred_prof)
    if styl != "styl":
        for l in (lalok_l, lalok_p, stred):
            d = l.obrys()
            svg.add(f'<path d="{d}" fill="#000" opacity="0.45" filter="url(#rozmaz)" transform="translate(0 6)"/>')
    lp = p["pysk"]
    for l in (lalok_l, lalok_p):
        d = l.obrys()
        g = svg.lin(l.B, l.spicka, [(0, lp["lalok_zaklad"], 1), (0.6, lp["lalok"], 1), (1, lp["lalok_okraj"], 1)])
        ln = f' stroke="{p["sepal"]["linka"]}" stroke-width="1.8"' if styl == "styl" else ""
        svg.add(f'<path d="{d}" fill="url(#{g})"{ln}/>')
        if styl != "styl":
            c = svg.clip(d)
            svg.add(f'<g clip-path="url(#{c})">')
            for i in range(5):  # červené pásiky od bázy laloka
                v = -0.6 + 1.2 * i / 4
                pts = [l.bod(t, v) for t in (0.05, 0.3, 0.55, 0.72)]
                svg.add(f'<path d="{catmull(pts, False)}" fill="none" stroke="{lp["bodky"]}" '
                        f'stroke-width="{f(max(1.0, R * 0.008))}" stroke-opacity="0.7" stroke-linecap="round"/>')
            svg.add('</g>')
    d = stred.obrys()
    g = svg.lin(stred.B, stred.spicka, [(0, lp["zaklad"], 1), (0.5, lp["stred"], 1), (1, lp["okraj"], 1)])
    ln = f' stroke="{p["sepal"]["linka"]}" stroke-width="1.8"' if styl == "styl" else ""
    svg.add(f'<path d="{d}" fill="url(#{g})"{ln}/>')
    if styl != "styl":
        c = svg.clip(d)
        o = stred.os(0.6)
        r = svg.rad((o[0] - R * 0.05, o[1] - R * 0.05), R * 0.25, [(0, "#ffffff", 0.28), (1, "#ffffff", 0)])
        svg.add(f'<g clip-path="url(#{c})"><circle cx="{f(o[0])}" cy="{f(o[1])}" r="{f(R * 0.3)}" '
                f'fill="url(#{r})"/>')
        for i in range(3):
            v = -0.45 + 0.9 * i / 2
            pts = [stred.bod(t, v) for t in (0.3, 0.55, 0.8, 0.95)]
            svg.add(f'<path d="{catmull(pts, False)}" fill="none" stroke="{lp["zilka"]}" stroke-width="1.4" '
                    f'stroke-opacity="0.28" stroke-linecap="round"/>')
        svg.add('</g>')
    # úponky (cirri) – dve tenké stočené vlákna na špičke stredného laloka
    sp = stred.spicka
    for sx in (-1, 1):
        pts = [P(0, 0) for _ in range(0)]
        rel = [(0.0, -0.02), (0.035, 0.035), (0.09, 0.05), (0.13, 0.02), (0.125, -0.025), (0.1, -0.04)]
        a = math.radians(natocenie)
        for (x, y) in rel:
            x *= sx
            pts.append((sp[0] + R * (x * math.cos(a) - y * math.sin(a)), sp[1] + R * (x * math.sin(a) + y * math.cos(a))))
        svg.add(f'<path d="{catmull(pts, False)}" fill="none" stroke="{lp["uponka"]}" stroke-width="{f(R * 0.02)}" '
                f'stroke-linecap="round"/>')
    # mozol (callus) – žltý hrbolček na báze pysku
    mc = P(0, 0.2)
    mr = svg.rad((mc[0], mc[1] - R * 0.02), R * 0.09, [(0, lp["mozol_svetly"], 1), (0.7, lp["mozol"], 1),
                                                      (1, lp["mozol_tmavy"], 1)])
    mozol = Listok(P(0, 0.13), U(90), R * 0.17, R * 0.16, prof_uzly([(0, 0.6), (0.3, 1.0), (0.7, 0.9), (1, 0.2)]))
    svg.add(f'<path d="{mozol.obrys()}" fill="url(#{mr})"/>')
    if styl != "styl":
        for (x, y) in ((-0.035, 0.18), (0.035, 0.18), (0, 0.235), (-0.022, 0.265), (0.022, 0.265)):
            b = P(x, y)
            svg.add(f'<circle cx="{f(b[0])}" cy="{f(b[1])}" r="{f(R * 0.009)}" fill="{lp["bodky"]}" opacity="0.8"/>')
    # stĺpik (column) – biely „ksicht“ kvetu v strede
    sc = P(0, -0.02)
    sg = svg.lin(P(0, -0.13), P(0, 0.1), [(0, p["stlpik_tien"], 1), (0.35, p["stlpik"], 1), (0.8, "#ffffff", 1),
                                          (1, p["stlpik_tien"], 1)])
    stlp = Listok(P(0, -0.13), U(90), R * 0.23, R * 0.12, prof_uzly([(0, 0.5), (0.3, 0.95), (0.75, 1.0), (1, 0.55)]))
    if styl != "styl":
        svg.add(f'<path d="{stlp.obrys()}" fill="#000" opacity="0.4" filter="url(#rozmaz2)" transform="translate(0 4)"/>')
    svg.add(f'<path d="{stlp.obrys()}" fill="url(#{sg})"/>')
    ap = P(0, 0.08)
    svg.add(f'<ellipse cx="{f(ap[0])}" cy="{f(ap[1])}" rx="{f(R * 0.035)}" ry="{f(R * 0.026)}" '
            f'fill="{p["pel"]}" stroke="{p["stlpik_tien"]}" stroke-width="1"/>')


def puk(svg, x, y, r, uhol, p):
    """Púčik – vajcovitý, so špičkou, prechod do zelena."""
    l = Listok((x, y), uhol, r * 2.0, r * 1.5, prof_mocnina(0.75, 0.6))
    d = l.obrys()
    svg.add(f'<path d="{d}" fill="#000" opacity="0.35" filter="url(#rozmaz2)" transform="translate(0 4)"/>')
    g = svg.lin(l.B, l.spicka, [(0, p["puk_zaklad"], 1), (0.55, p["puk_stred"], 1), (1, p["puk_spicka"], 1)])
    svg.add(f'<path d="{d}" fill="url(#{g})"/>')
    c = svg.clip(d)
    o = l.os(0.45)
    r2 = svg.rad((o[0] - r * 0.4, o[1] - r * 0.5), r * 1.3, [(0, "#ffffff", 0.35), (1, "#ffffff", 0)])
    svg.add(f'<g clip-path="url(#{c})"><circle cx="{f(o[0])}" cy="{f(o[1])}" r="{f(r * 1.4)}" fill="url(#{r2})"/>')
    for v in (-0.35, 0.35):  # švy kališných lístkov
        pts = [l.bod(t, v * (1 - t * 0.6)) for t in (0.15, 0.5, 0.85, 0.98)]
        svg.add(f'<path d="{catmull(pts, False)}" fill="none" stroke="{p["puk_sev"]}" stroke-width="1.3" '
                f'stroke-opacity="0.55"/>')
    svg.add('</g>')
    return l


# ---------------------------------------------------------------- nápis ORCHIDEA (vlastné ťahy)

PISMENA = {
    "O": (1.0, "M0.5,0 A0.5,0.5 0 1 1 0.5,1 A0.5,0.5 0 1 1 0.5,0 Z"),
    "R": (0.6, "M0,1 V0 H0.3 A0.25,0.25 0 0 1 0.3,0.5 H0 M0.3,0.5 L0.6,1"),
    "C": (0.86, "M0.854,0.146 A0.5,0.5 0 1 0 0.854,0.854"),
    "H": (0.7, "M0,0 V1 M0.7,0 V1 M0,0.5 H0.7"),
    "I": (0.0, "M0,0 V1"),
    "D": (0.74, "M0,0 V1 H0.24 A0.5,0.5 0 0 0 0.24,0 Z"),
    "E": (0.54, "M0.54,0 H0 V1 H0.54 M0,0.5 H0.46"),
    "A": (0.82, "M0,1 L0.41,0 L0.82,1 M0.16,0.62 H0.66"),
}


def posun_cestu(d, x0, y0, k):
    """Jednoduchá cesta písmena (M L H V A Z) zväčšená k-krát a posunutá na (x0, y0)."""
    out = []
    for prikaz, cisla in re.findall(r"([MLHVAZ])([^MLHVAZ]*)", d):
        n = [float(c) for c in re.findall(r"-?[0-9.]+", cisla)]
        if prikaz in "ML":
            n = [x0 + n[0] * k, y0 + n[1] * k]
        elif prikaz == "H":
            n = [x0 + n[0] * k]
        elif prikaz == "V":
            n = [y0 + n[0] * k]
        elif prikaz == "A":
            n = [n[0] * k, n[1] * k, n[2], int(n[3]), int(n[4]), x0 + n[5] * k, y0 + n[6] * k]
        out.append(prikaz + " ".join(f(c) if isinstance(c, float) else str(c) for c in n))
    return "".join(out)


def napis(svg, text, cx, baseline, vyska, farba, hrubka, rozostup, ziara=None, ziara_op=0.35):
    sirky = [PISMENA[c][0] * vyska for c in text]
    spolu = sum(sirky) + rozostup * (len(text) - 1)
    x = cx - spolu / 2
    casti = []
    for c, w in zip(text, sirky):
        d = PISMENA[c][1]
        casti.append(f'<path d="{posun_cestu(d, x, baseline - vyska, vyska)}"/>')
        x += w + rozostup
    g = "".join(casti)
    if ziara:
        svg.add(f'<g fill="none" stroke="{ziara}" stroke-width="{f(hrubka * 3)}" stroke-linecap="round" '
                f'stroke-linejoin="round" opacity="{ziara_op}" filter="url(#rozmaz)">{g}</g>')
    svg.add(f'<g fill="none" stroke="{farba}" stroke-width="{f(hrubka)}" stroke-linecap="round" '
            f'stroke-linejoin="round">{g}</g>')


def pozadie(svg, stred, farby, r=1100):
    g = svg.rad(stred, r, [(0, farby[0], 1), (0.55, farby[1], 1), (1, farby[2], 1)])
    svg.add(f'<rect width="{W}" height="{H}" fill="url(#{g})"/>')


def ziara(svg, x, y, r, farba, op):
    g = svg.rad((x, y), r, [(0, farba, op), (1, farba, 0)])
    svg.add(f'<circle cx="{f(x)}" cy="{f(y)}" r="{f(r)}" fill="url(#{g})"/>')


def ozdobna_linka(svg, farba):
    """Tenká linka pod nápisom (oddelí nápis od riadku textu)."""
    g = svg.lin((W / 2 - 160, 0), (W / 2 + 160, 0), [(0, farba, 0), (0.5, farba, 0.7), (1, farba, 0)])
    svg.add(f'<rect x="{W / 2 - 160}" y="{NAPIS_Y + 26}" width="320" height="1.5" fill="url(#{g})"/>')


# ---------------------------------------------------------------- palety

FIALOVA = {
    "sepal": {"zaklad": "#5c1f86", "stred": "#9a4fd0", "okraj": "#c8a2ee", "zilka": "#4a1270", "zilka_op": 0.42,
              "lem": "#e6d2fa", "baza_tien": "#2a0b3d", "baza_op": 0.5, "linka": "#d9c4ff", "lesk": 0.2},
    "petal": {"zaklad": "#6a2296", "stred": "#a95ddb", "okraj": "#d8bdf6", "zilka": "#541680", "zilka_op": 0.45,
              "lem": "#efe2fd", "baza_tien": "#2a0b3d", "baza_op": 0.45, "linka": "#d9c4ff", "lesk": 0.24},
    "pysk": {"lalok_zaklad": "#f2c14e", "lalok": "#d27ab8", "lalok_okraj": "#8e2a7c", "bodky": "#9a1230",
             "zaklad": "#6a1250", "stred": "#93206f", "okraj": "#c2499a", "zilka": "#3e0730",
             "uponka": "#9b3a84", "mozol_svetly": "#fff1a8", "mozol": "#f2c14e", "mozol_tmavy": "#d0822a"},
    "stlpik": "#f1e6f6", "stlpik_tien": "#b89acb", "pel": "#f6e3a1",
}

BIELA = {
    "sepal": {"zaklad": "#c9b0c2", "stred": "#e4dce4", "okraj": "#ebe7ec", "zilka": "#a07c98", "zilka_op": 0.35,
              "lem": "#ffffff", "baza_tien": "#5b3a55", "baza_op": 0.35, "linka": "#fff", "lesk": 0.25},
    "petal": {"zaklad": "#d6a9c8", "stred": "#e8dfe8", "okraj": "#e9e5ec", "zilka": "#b0849f", "zilka_op": 0.35,
              "lem": "#ffffff", "baza_tien": "#5b3a55", "baza_op": 0.3, "linka": "#fff", "lesk": 0.3},
    "pysk": {"lalok_zaklad": "#f2c14e", "lalok": "#f4e9ef", "lalok_okraj": "#d58ab8", "bodky": "#c0283c",
             "zaklad": "#8c1f63", "stred": "#b8337f", "okraj": "#d860a2", "zilka": "#5a0d3f",
             "uponka": "#c9a24a", "mozol_svetly": "#fff3b0", "mozol": "#f2c14e", "mozol_tmavy": "#d98a2b"},
    "stlpik": "#f7f3f6", "stlpik_tien": "#c7b3c3", "pel": "#f4dc8c",
    "puk_zaklad": "#7c9a58", "puk_stred": "#c9d3b0", "puk_spicka": "#eee8ea", "puk_sev": "#6e8a4e",
}

STYL = {
    "sepal": {"zaklad": "#4a2a86", "stred": "#7b52d0", "okraj": "#a77bff", "linka": "#d9c8ff", "op": 0.55},
    "petal": {"zaklad": "#5a32a0", "stred": "#8e62e6", "okraj": "#bc9bff", "linka": "#e4d6ff", "op": 0.62},
    "pysk": {"lalok_zaklad": "#f2c14e", "lalok": "#b590ff", "lalok_okraj": "#7a4fd6", "bodky": "#fff",
             "zaklad": "#3a1f6e", "stred": "#6b42c4", "okraj": "#a77bff", "zilka": "#fff",
             "uponka": "#c9aeff", "mozol_svetly": "#fff1a8", "mozol": "#f2c14e", "mozol_tmavy": "#d0822a"},
    "stlpik": "#eee6ff", "stlpik_tien": "#a98fd8", "pel": "#f2c14e",
}


NOCNA = {
    "sepal": {"zaklad": "#d9b3c9", "stred": "#ebe5ec", "okraj": "#eeedf1", "zilka": "#b08aa2", "zilka_op": 0.3,
              "lem": "#ffffff", "baza_tien": "#3a2a40", "baza_op": 0.35, "linka": "#fff", "lesk": 0.25},
    "petal": {"zaklad": "#e0a9c7", "stred": "#ede3ec", "okraj": "#efedf2", "zilka": "#bb8aa8", "zilka_op": 0.32,
              "lem": "#ffffff", "baza_tien": "#3a2a40", "baza_op": 0.3, "linka": "#fff", "lesk": 0.3},
    "pysk": {"lalok_zaklad": "#f0a83a", "lalok": "#f3dce8", "lalok_okraj": "#d27aa8", "bodky": "#c22a45",
             "zaklad": "#8a1e5e", "stred": "#b23a80", "okraj": "#d468a6", "zilka": "#560c3c",
             "uponka": "#d89a3e", "mozol_svetly": "#ffe9a0", "mozol": "#f2b13e", "mozol_tmavy": "#d9782a"},
    "stlpik": "#f7f3f6", "stlpik_tien": "#c3b2c6", "pel": "#f4d27c",
    "puk_zaklad": "#5f8452", "puk_stred": "#bfd4ae", "puk_spicka": "#e8c3d5", "puk_sev": "#5a7a4a",
}

# ---------------------------------------------------------------- varianty

def variant_1():
    """Fialová orchidea – jeden veľký realistický kvet, mäkké svetlo, žilkovanie."""
    s = Svg()
    pozadie(s, (W / 2, 400), ("#241a33", "#151219", "#0b0a0d"))
    ziara(s, W / 2, 400, 520, "#7b3fb0", 0.22)
    kvet(s, W / 2, 392, 262, FIALOVA, natocenie=-4, faza=0.4)
    napis(s, "ORCHIDEA", W / 2, NAPIS_Y, NAPIS_V, "#ece4f7", 4.2, 30, ziara="#a77bff")
    ozdobna_linka(s, "#a77bff")
    return s


def variant_2():
    """Biela vetvička – oblúková stonka s tromi kvetmi a púčikmi."""
    s = Svg()
    pozadie(s, (900, 360), ("#1f1a26", "#131116", "#0a090c"), r=1250)
    ziara(s, 820, 360, 620, "#8a5aa8", 0.16)
    # stonka – oblúk zľava zdola, cez vrchol doprava a dolu k púčikom
    stonka = [(230, 1080), (320, 720), (440, 400), (610, 195), (850, 128), (1100, 158), (1330, 245),
              (1500, 365), (1590, 478)]
    d = catmull(stonka, False)
    g = s.lin((300, 900), (1570, 470), [(0, "#3d4a2c", 1), (0.5, "#5d6b3c", 1), (1, "#7b8a50", 1)])
    s.add(f'<path d="{d}" fill="none" stroke="#000" stroke-width="14" stroke-opacity="0.35" '
          f'filter="url(#rozmaz2)" transform="translate(0 5)"/>')
    s.add(f'<path d="{d}" fill="none" stroke="url(#{g})" stroke-width="9" stroke-linecap="round"/>')
    s.add(f'<path d="{d}" fill="none" stroke="#c6d29a" stroke-width="2" stroke-opacity="0.25" '
          f'transform="translate(-2 -2)"/>')
    # dva široké listy vľavo dole (z väčšej časti mimo obrazu), tmavé, aby neťahali pozornosť
    for (bx, by, u, L, Wd, oh) in ((250, 1125, -166, 430, 175, -0.1), (200, 1120, -13, 470, 185, -0.1)):
        l = Listok((bx, by), u, L, Wd, prof_mocnina(0.6, 0.5), ohyb=oh)
        s.add(f'<path d="{l.obrys()}" fill="#000" opacity="0.4" filter="url(#rozmaz)" transform="translate(0 6)"/>')
        g = s.lin(l.B, l.spicka, [(0, "#16220f", 1), (0.6, "#24361c", 1), (1, "#2f4526", 1)])
        s.add(f'<path d="{l.obrys()}" fill="url(#{g})"/>')
        c = s.clip(l.obrys())
        o = l.os(0.55)
        r = s.rad((o[0], o[1] - 40), 200, [(0, "#cfe3b0", 0.12), (1, "#cfe3b0", 0)])
        s.add(f'<circle cx="{f(o[0])}" cy="{f(o[1] - 40)}" r="200" fill="url(#{r})" clip-path="url(#{c})"/>')
        pts = [l.bod(t, 0) for t in (0.05, 0.4, 0.75, 0.95)]
        s.add(f'<path d="{catmull(pts, False)}" fill="none" stroke="#4e6a3c" stroke-width="2" stroke-opacity="0.5"/>')
    # púčiky na konci stonky (najmenší na konci)
    for (x, y, r, u, sx, sy) in ((1432, 352, 31, 100, 1408, 305), (1522, 440, 24, 92, 1500, 395),
                                 (1594, 508, 17, 84, 1588, 474)):
        s.add(f'<path d="M{sx},{sy} Q{(sx + x) / 2 + 10},{(sy + y) / 2 - 6} {x},{y}" fill="none" stroke="#6c7b45" '
              f'stroke-width="4" stroke-linecap="round"/>')
        puk(s, x, y, r, u, BIELA)
    # kvety na stopkách (od najmenšieho vzadu po najväčší vpredu)
    for (x, y, R, nat, sx, sy, fz) in ((1262, 432, 140, 10, 1262, 222, 2.0), (948, 372, 168, 4, 940, 134, 1.1),
                                       (600, 432, 192, -8, 585, 210, 0.3)):
        s.add(f'<path d="M{sx},{sy} Q{sx + 40},{(sy + y) / 2 - 30} {x},{y}" fill="none" '
              f'stroke="#6c7b45" stroke-width="5" stroke-linecap="round"/>')
        kvet(s, x, y, R, BIELA, natocenie=nat, faza=fz)
    napis(s, "ORCHIDEA", W / 2, NAPIS_Y, NAPIS_V, "#efe9f3", 4.2, 30, ziara="#c8a8d8")
    ozdobna_linka(s, "#d9c3e6")
    return s


def variant_3():
    """Štylizovaný kvet – priesvitné lístky s jemnými svetlými obrysmi vo farbe témy (akcent #A77BFF)."""
    s = Svg()
    pozadie(s, (W / 2, 400), ("#1d1830", "#121117", "#0b0a0e"))
    for r, op in ((330, 0.09),):
        s.add(f'<circle cx="{W / 2}" cy="400" r="{r}" fill="none" stroke="#a77bff" stroke-opacity="{op}" '
              f'stroke-width="1.5"/>')
    ziara(s, W / 2, 400, 430, "#7b52d0", 0.25)
    kvet(s, W / 2, 400, 245, STYL, styl="styl", natocenie=0)
    napis(s, "ORCHIDEA", W / 2, NAPIS_Y, NAPIS_V, "#e9e2f8", 4.2, 30, ziara="#a77bff")
    ozdobna_linka(s, "#a77bff")
    return s


def variant_4():
    """Nočná orchidea v hlbokom modrom tichu – tmavomodré pozadie, tenká stonka s tromi bielymi kvetmi
    a dvoma púčikmi, mätovozelený široko rozostúpený nápis."""
    s = Svg()
    g = s.rad((380, 200), 1700, [(0, "#1a2c48", 1), (0.35, "#0d182b", 1), (0.7, "#070c16", 1), (1, "#04060b", 1)])
    s.add(f'<rect width="{W}" height="{H}" fill="url(#{g})"/>')
    ziara(s, 420, 230, 700, "#3d6a9e", 0.16)
    ziara(s, 1880, 1060, 520, "#123826", 0.30)
    g = s.lin((0, 700), (0, H), [(0, "#000", 0), (1, "#000", 0.45)])
    s.add(f'<rect y="700" width="{W}" height="{H - 700}" fill="url(#{g})"/>')
    # tenká tmavozelená stonka zľava dole doprava hore
    stonka = [(200, 1080), (300, 800), (470, 560), (720, 400), (1020, 300), (1330, 250), (1560, 232),
              (1700, 250)]
    d = catmull(stonka, False)
    s.add(f'<path d="{d}" fill="none" stroke="#000" stroke-width="10" stroke-opacity="0.4" '
          f'filter="url(#rozmaz2)" transform="translate(0 4)"/>')
    g = s.lin((200, 1080), (1700, 250), [(0, "#1d3320", 1), (0.6, "#2f4c2c", 1), (1, "#46663a", 1)])
    s.add(f'<path d="{d}" fill="none" stroke="url(#{g})" stroke-width="6" stroke-linecap="round"/>')
    s.add(f'<path d="{d}" fill="none" stroke="#a9c99a" stroke-width="1.4" stroke-opacity="0.2" '
          f'transform="translate(-1.5 -1.5)"/>')
    # dva púčiky na konci stonky s ružovým nádychom
    for (x, y, r, u, sx, sy) in ((1640, 262, 26, 75, 1612, 236), (1730, 290, 19, 70, 1700, 252)):
        s.add(f'<path d="M{sx},{sy} Q{sx + 14},{sy + 2} {x},{y}" fill="none" stroke="#3f5e34" '
              f'stroke-width="3.5" stroke-linecap="round"/>')
        puk(s, x, y, r, u, NOCNA)
    # tri kvety: stredný najväčší a vyššie, krajné menšie a natočené bokom (zúžené vodorovne)
    for (x, y, R, nat, sx, sy, stlac, fz) in ((1350, 452, 150, 9, 1350, 252, 0.84, 2.0),
                                              (620, 482, 150, -9, 600, 438, 0.84, 0.6),
                                              (985, 405, 184, 0, 1000, 296, 1.0, 1.2)):
        s.add(f'<path d="M{sx},{sy} Q{sx + 20},{(sy + y) / 2} {x},{y}" fill="none" stroke="#2f4c2c" '
              f'stroke-width="4" stroke-linecap="round"/>')
        s.add(f'<g transform="translate({x} {y}) scale({stlac} 1) translate({-x} {-y})">')
        kvet(s, x, y, R, NOCNA, natocenie=nat, faza=fz)
        s.add('</g>')
    napis(s, "ORCHIDEA", W / 2, NAPIS_Y, 66, "#9ee6b0", 3.2, 58, ziara="#9ee6b0", ziara_op=0.12)
    return s


if __name__ == "__main__":
    ciel = sys.argv[1] if len(sys.argv) > 1 else "."
    for meno, fn in (("orchidea-1-fialova", variant_1), ("orchidea-2-vetvicka", variant_2),
                     ("orchidea-3-stylizovana", variant_3), ("orchidea-4-nocna", variant_4)):
        with open(f"{ciel}/{meno}.svg", "w", encoding="utf-8") as subor:
            subor.write(fn().text())
        print(meno)
