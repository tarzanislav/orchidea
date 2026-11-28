#!/usr/bin/env python3
"""Hybridný obraz – skúška GTK 3 + OpenGL na Waylande (vlákno F, claude/hybrid-s2.md, F2b).

Beží v skúšobnom prekrytí koreňa Debianu ako používateľ aplikacia (spúšťa ho skuska.sh). Otvorí okno GTK 3
s plochou GtkGLArea – rovnakou cestou idú aplikácie Flutter pre Linux (GTK 3): GDK vytvorí kontext OpenGL
cez EGL na Waylande. V obsluhe kreslenia (signál render) plochu vymaže známou farbou, prečíta späť jeden bod
a snímky ťahá hodinami snímok (frame clock) – teda odpoveďami kompozítora Weston na každú snímku.

Kód 0 len vtedy, keď: displej je Wayland, kontext vznikol (gtk_gl_area_get_error je NULL), kreslenie prebehlo
aspoň --snimky krát, prečítaná farba sedí, glGetError je 0 a pri --es je kontext naozaj OpenGL ES.
Funkcie OpenGL berie cez eglGetProcAddress (EGL 1.5) modulom ctypes zo štandardnej knižnice Pythonu –
bez cudzích väzieb na OpenGL. Na konci vypíše knižnice grafiky, ktoré proces naozaj načítal (/proc/self/maps),
aby skuska.sh overil, že pochádzajú z obrazu, nie zo skúšobných balíkov.

Použitie: skuska_gtk_gl.py [--es] [--snimky N] [--cas S]
"""
import argparse
import ctypes
import re
import sys
import time

import gi

gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, GLib, Gtk  # noqa: E402

GL_COLOR_BUFFER_BIT = 0x00004000
GL_VENDOR, GL_RENDERER, GL_VERSION = 0x1F00, 0x1F01, 0x1F02
GL_RGBA, GL_UNSIGNED_BYTE = 0x1908, 0x1401
FARBA = (0.2, 0.4, 0.6)                     # vymazanie touto farbou
OCAKAVANY_BOD = (51, 102, 153)              # round(255 · FARBA)
# knižnice grafiky, ktorých pôvod skuska.sh overuje v obraze
GRAFIKA = re.compile(r"/(libEGL|libGLESv2|libGL\.|libOpenGL|libGLX|libGLdispatch|libglapi|libepoxy|libgtk-3|"
                     r"libgdk-3|libgallium|libgbm|libwayland-|libdrm|libLLVM)|/dri/")


class GL:
    """Najmenšia potrebná sada funkcií OpenGL / OpenGL ES 2.0 cez eglGetProcAddress."""

    def __init__(self):
        egl = ctypes.CDLL("libEGL.so.1")
        self._adresa = egl.eglGetProcAddress
        self._adresa.restype = ctypes.c_void_p
        self._adresa.argtypes = [ctypes.c_char_p]
        f, u, i = ctypes.c_float, ctypes.c_uint, ctypes.c_int
        self.ClearColor = self._funkcia("glClearColor", None, f, f, f, f)
        self.Clear = self._funkcia("glClear", None, u)
        self.GetString = self._funkcia("glGetString", ctypes.c_char_p, u)
        self.ReadPixels = self._funkcia("glReadPixels", None, i, i, i, i, u, u, ctypes.c_void_p)
        self.GetError = self._funkcia("glGetError", u)

    def _funkcia(self, meno, vysledok, *argumenty):
        adresa = self._adresa(meno.encode())
        if not adresa:
            raise RuntimeError(f"eglGetProcAddress({meno}) vrátil NULL")
        return ctypes.CFUNCTYPE(vysledok, *argumenty)(adresa)

    def retazec(self, co):
        r = self.GetString(co)
        return r.decode(errors="replace") if r else "?"


class Skuska:
    def __init__(self, volby):
        self.volby = volby
        self.gl = None
        self.snimky = 0
        self.chyby = []
        self.bod = None
        self.verzia = ""
        self.zaciatok = time.monotonic()
        self.prvy_obraz = None

    def chyba(self, text):
        print(f"CHYBA: {text}", flush=True)
        self.chyby.append(text)
        GLib.idle_add(Gtk.main_quit)

    def pri_realizacii(self, plocha):
        plocha.make_current()
        err = plocha.get_error()
        if err is not None:
            self.chyba(f"gtk_gl_area_get_error: {err.message}")
            return
        kontext = plocha.get_context()
        hl, ved = kontext.get_version()
        try:
            self.gl = GL()
        except (OSError, RuntimeError) as e:
            self.chyba(f"funkcie OpenGL: {e}")
            return
        self.verzia = self.gl.retazec(GL_VERSION)
        print(f"kontext GDK: {'OpenGL ES' if kontext.get_use_es() else 'OpenGL'} {hl}.{ved}", flush=True)
        print(f"GL_VENDOR: {self.gl.retazec(GL_VENDOR)}", flush=True)
        print(f"GL_RENDERER: {self.gl.retazec(GL_RENDERER)}", flush=True)
        print(f"GL_VERSION: {self.verzia}", flush=True)
        if self.volby.es and not self.verzia.startswith("OpenGL ES"):
            self.chyba("požadovaný OpenGL ES, ale kontext je " + self.verzia)

    def pri_kresleni(self, plocha, _kontext):
        if self.chyby:
            return True
        if plocha.get_error() is not None or self.gl is None:
            self.chyba("kreslenie bez platného kontextu GL")
            return True
        gl = self.gl
        gl.ClearColor(*FARBA, 1.0)
        gl.Clear(GL_COLOR_BUFFER_BIT)
        bod = (ctypes.c_ubyte * 4)()
        gl.ReadPixels(0, 0, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, bod)
        kod = gl.GetError()
        if kod != 0:
            self.chyba(f"glGetError 0x{kod:04x} po snímke {self.snimky + 1}")
            return True
        self.bod = tuple(bod[:3])
        if any(abs(a - b) > 2 for a, b in zip(self.bod, OCAKAVANY_BOD)):
            self.chyba(f"prečítaný bod {self.bod}, čakal som {OCAKAVANY_BOD}")
            return True
        self.snimky += 1
        if self.prvy_obraz is None:
            self.prvy_obraz = time.monotonic() - self.zaciatok
        if self.snimky >= self.volby.snimky:
            GLib.idle_add(Gtk.main_quit)
        return True

    def koniec_casu(self):
        self.chyba(f"čas {self.volby.cas} s vypršal po {self.snimky} snímkach")
        return False


def nacitane_kniznice():
    cesty = set()
    with open("/proc/self/maps", encoding="utf-8") as f:
        for riadok in f:
            casti = riadok.split(maxsplit=5)
            if len(casti) == 6 and casti[5].startswith(("/usr/", "/lib")) and GRAFIKA.search(casti[5]):
                cesty.add(casti[5].strip())
    return sorted(cesty)


def main():
    p = argparse.ArgumentParser(description="Skúška GTK 3 + OpenGL (GtkGLArea) na Waylande")
    p.add_argument("--es", action="store_true", help="vyžiadať OpenGL ES (spolu s GDK_GL=gles)")
    p.add_argument("--snimky", type=int, default=20, help="koľko snímok musí prebehnúť")
    p.add_argument("--cas", type=int, default=15, help="najdlhší čas skúšky v sekundách")
    volby = p.parse_args()

    displej = Gdk.Display.get_default()
    if displej is None:
        print("CHYBA: GDK nemá displej (WAYLAND_DISPLAY?)", flush=True)
        return 1
    druh = displej.__gtype__.name
    print(f"displej GDK: {druh}", flush=True)
    if "Wayland" not in druh:
        print("CHYBA: displej nie je Wayland", flush=True)
        return 1

    s = Skuska(volby)
    okno = Gtk.Window(title="ORCHIDEA – skúška GTK 3 + GL")
    okno.set_default_size(640, 360)
    plocha = Gtk.GLArea()
    if volby.es:
        plocha.set_use_es(True)
    plocha.connect("realize", s.pri_realizacii)
    plocha.connect("render", s.pri_kresleni)
    # každá snímka hodín GDK (odpoveď kompozítora na snímku) vyžiada nové kreslenie
    plocha.add_tick_callback(lambda w, _hodiny: (w.queue_render(), True)[1])
    okno.add(plocha)
    okno.connect("delete-event", lambda *_: (Gtk.main_quit(), True)[1])
    okno.show_all()
    GLib.timeout_add_seconds(volby.cas, s.koniec_casu)
    Gtk.main()

    trvanie = time.monotonic() - s.zaciatok
    for cesta in nacitane_kniznice():
        print(f"knižnica: {cesta}", flush=True)
    if s.snimky < volby.snimky and not s.chyby:
        s.chyby.append(f"len {s.snimky} snímok z {volby.snimky}")
    prvy = f"{s.prvy_obraz:.2f} s" if s.prvy_obraz is not None else "–"
    print(f"snímky: {s.snimky} za {trvanie:.1f} s (prvá po {prvy}), bod {s.bod}", flush=True)
    if s.chyby:
        print("VÝSLEDOK: CHYBA – " + "; ".join(s.chyby), flush=True)
        return 1
    print("VÝSLEDOK: OK", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
