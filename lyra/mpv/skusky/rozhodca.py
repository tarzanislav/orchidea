#!/usr/bin/env python3
"""Rozhodca F8: ten istý postup nad dvoma knižnicami libmpv – LÝRA (`lyra-mpv`) a mpv z distribúcie (Ubuntu/Debian
`libmpv2`, len nezávislý rozhodca v CI) – a porovnanie výsledkov.

Postup (podľa media_kit, inventár #23): create → voľby (keep-open=yes, pause=yes, hr-seek=yes; mpv vo=null ao=null,
LÝRA lyra-dekoder=prazdny – čas bez obrazu) → initialize → sledovanie duration, time-pos, eof-reached →
loadfile → FILE_LOADED → stopy (track-list) → seek 1.5 absolute exact (v pauze) → PLAYBACK_RESTART → time-pos →
pause=no → eof-reached → time-pos na konci.

Porovná sa: dĺžka (±1 snímka), čas po presnom posune (±1 snímka), čas na konci (±2 snímky), snímková frekvencia,
rozmery, kodek videa, kodek a frekvencia zvuku, počet stôp. Len štandardná knižnica Pythonu (ctypes).

**Každá knižnica beží v osobitnom procese:** obe majú meno pre zavádzač `libmpv.so.2` a zavádzač glibc by druhé
`dlopen("libmpv.so.2")` vrátil už načítanú knižnicu (zmerané 2. 12.: „rozhodca“ bol vtedy LÝRA). Totožnosť sa overí
vlastnosťou `mpv-version` (LÝRA ju má s „LÝRA“, rozhodca nie).

Použitie: rozhodca.py <lyra libmpv> <rozhodca libmpv> <súbor>...   (výstup: riadky ROZHODCA …, kód 1 pri nezhode)
"""

import ctypes
import json
import subprocess
import sys
import time

FORMAT_FLAG, FORMAT_DOUBLE = 3, 5
UDALOST_NONE, FILE_LOADED, END_FILE, PLAYBACK_RESTART, PROPERTY_CHANGE = 0, 8, 7, 21, 22


class Udalost(ctypes.Structure):
    _fields_ = [("event_id", ctypes.c_int), ("error", ctypes.c_int), ("reply_userdata", ctypes.c_uint64),
                ("data", ctypes.c_void_p)]


class Vlastnost(ctypes.Structure):
    _fields_ = [("name", ctypes.c_char_p), ("format", ctypes.c_int), ("data", ctypes.c_void_p)]


class Kniznica:
    def __init__(self, cesta, lyra):
        m = ctypes.CDLL(cesta)
        m.mpv_create.restype = ctypes.c_void_p
        for f in ("mpv_initialize", "mpv_set_option_string", "mpv_command_string", "mpv_observe_property",
                  "mpv_set_property_string"):
            getattr(m, f).restype = ctypes.c_int
        m.mpv_initialize.argtypes = [ctypes.c_void_p]
        m.mpv_set_option_string.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
        m.mpv_set_property_string.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
        m.mpv_command_string.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
        m.mpv_observe_property.argtypes = [ctypes.c_void_p, ctypes.c_uint64, ctypes.c_char_p, ctypes.c_int]
        m.mpv_wait_event.restype = ctypes.POINTER(Udalost)
        m.mpv_wait_event.argtypes = [ctypes.c_void_p, ctypes.c_double]
        m.mpv_get_property_string.restype = ctypes.c_void_p
        m.mpv_get_property_string.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
        m.mpv_free.argtypes = [ctypes.c_void_p]
        m.mpv_terminate_destroy.argtypes = [ctypes.c_void_p]
        self.m = m
        self.h = m.mpv_create()
        volby = [("keep-open", "yes"), ("pause", "yes"), ("hr-seek", "yes"), ("idle", "yes")]
        volby += [("lyra-dekoder", "prazdny")] if lyra else [("vo", "null"), ("ao", "null")]
        for k, v in volby:
            if m.mpv_set_option_string(self.h, k.encode(), v.encode()) < 0:
                raise RuntimeError(f"voľba {k}={v}")
        if m.mpv_initialize(self.h) < 0:
            raise RuntimeError("mpv_initialize")
        self.hodnoty = {}
        for i, (meno, f) in enumerate([("duration", FORMAT_DOUBLE), ("time-pos", FORMAT_DOUBLE),
                                       ("eof-reached", FORMAT_FLAG)]):
            m.mpv_observe_property(self.h, i + 1, meno.encode(), f)

    def retazec(self, meno):
        p = self.m.mpv_get_property_string(self.h, meno.encode())
        if not p:
            return None
        t = ctypes.string_at(p).decode("utf-8", "replace")
        self.m.mpv_free(p)
        return t

    def cakaj(self, podmienka, limit):
        """Spracúva udalosti, kým podmienka(udalosť alebo None) nie je pravdivá; vráti čas čakania."""
        zaciatok = time.monotonic()
        while time.monotonic() - zaciatok < limit:
            e = self.m.mpv_wait_event(self.h, 0.1).contents
            if e.event_id == PROPERTY_CHANGE:
                p = ctypes.cast(e.data, ctypes.POINTER(Vlastnost)).contents
                meno = p.name.decode()
                if p.format == FORMAT_DOUBLE:
                    self.hodnoty[meno] = ctypes.cast(p.data, ctypes.POINTER(ctypes.c_double)).contents.value
                elif p.format == FORMAT_FLAG:
                    self.hodnoty[meno] = bool(ctypes.cast(p.data, ctypes.POINTER(ctypes.c_int)).contents.value)
                else:
                    self.hodnoty.pop(meno, None)
            if podmienka(e.event_id):
                return time.monotonic() - zaciatok
        raise TimeoutError(f"čakanie vypršalo, stav {self.hodnoty}")

    def prikaz(self, t):
        if self.m.mpv_command_string(self.h, t.encode()) < 0:
            raise RuntimeError(f"príkaz {t}")

    def postup(self, subor):
        v = {"verzia": self.retazec("mpv-version")}
        self.prikaz(f'loadfile "{subor}"')
        self.cakaj(lambda e: e == FILE_LOADED, 20)
        self.cakaj(lambda e: e == PLAYBACK_RESTART, 20)
        self.cakaj(lambda e: "duration" in self.hodnoty and e == UDALOST_NONE, 5)
        v["trvanie"] = self.hodnoty["duration"]
        stopy = json.loads(self.retazec("track-list") or "[]")
        v["stop"] = len(stopy)
        for s in stopy:
            if s.get("type") == "video" and "video" not in v:
                v["video"] = {"codec": s.get("codec"), "w": s.get("demux-w"), "h": s.get("demux-h"),
                              "fps": s.get("demux-fps")}
            if s.get("type") == "audio" and "zvuk" not in v:
                v["zvuk"] = {"codec": s.get("codec"), "samplerate": s.get("demux-samplerate"),
                             "channels": s.get("demux-channel-count")}
        self.prikaz("seek 1.5 absolute exact")
        self.cakaj(lambda e: e == PLAYBACK_RESTART, 10)
        self.cakaj(lambda e: e == UDALOST_NONE, 2)
        v["cas_po_posune"] = self.hodnoty.get("time-pos")
        self.m.mpv_set_property_string(self.h, b"pause", b"no")
        v["cas_hrania"] = self.cakaj(lambda e: self.hodnoty.get("eof-reached") is True, 60)
        v["cas_pri_eof"] = self.hodnoty.get("time-pos")
        # mpv s ao=null ohlási eof-reached už pri konci dekódovania (zvuk je ešte v bufferi, zmerané 2. 12.:
        # 2,54 s z 3,0 s) a čas ide ďalej – na konci sa počká, kým sa čas ustáli (najviac 1,5 s)
        koniec = time.monotonic() + 1.5
        while time.monotonic() < koniec:
            pred = self.hodnoty.get("time-pos")
            try:
                self.cakaj(lambda e: False, 0.3)
            except TimeoutError:
                pass
            if self.hodnoty.get("time-pos") == pred:
                break
        v["cas_na_konci"] = self.hodnoty.get("time-pos")
        return v

    def zavri(self):
        self.m.mpv_terminate_destroy(self.h)


def porovnaj(a, b, subor):
    """Rozdiely LÝRA (a) proti rozhodcovi (b): (nezhody, upozornenia); prázdne nezhody = zhoda.

    MPEG-TS (zmerané 2. 12. s mpv 0.37): mpv pri presnom posune v TS skončí o ≈ 0,43 s neskôr (seek 1.5 → 1.93,
    0.5 → 0.97) – posun sa pri TS neporovnáva; dĺžka podľa jadra LÝRA (posledný PTS zvuku) je o ≈ 1 snímku dlhšia
    → tolerancia 2 snímky. Rozmery, ktoré kontajner neudáva (TS – mpv ich má z SPS), sú upozornenie (žiadosť D).
    Trvanie MPEG-TS po 45ca17a (koniec = posledný rámec zvuku): samotné AAC LÝRA 3,029 s, mpv udáva 2,88 s, ale
    sám hrá do 3,029 s (`cas_na_konci`) – zhoda s koncom prehrávania v mpv je upozornenie, nie nezhoda.
    """
    chyby, upozornenia = [], []
    ts = subor.lower().endswith((".ts", ".m2ts", ".mts"))
    fps = (b.get("video") or {}).get("fps") or 25.0
    snimka = 1.0 / fps

    def blizko(k, tol):
        x, y = a.get(k), b.get(k)
        if x is None or y is None or abs(x - y) > tol:
            chyby.append(f"{k}: LÝRA {x} · rozhodca {y} (tolerancia {tol:.3f})")

    tol = (2 if ts else 1) * snimka + 0.002
    x, y, koniec = a.get("trvanie"), b.get("trvanie"), b.get("cas_na_konci")
    if ts and None not in (x, y, koniec) and abs(x - y) > tol and abs(x - koniec) <= tol:
        upozornenia.append(f"trvanie MPEG-TS: LÝRA {x} = koniec prehrávania v mpv {koniec}; mpv udáva {y}")
    else:
        blizko("trvanie", tol)
    if ts:
        upozornenia.append("posun v MPEG-TS sa neporovnáva s mpv (mpv 0.37 posúva o ≈ 0,43 s neskôr)")
        # LÝRA sama: presný posun na 1,5 s = prvá snímka od 1,5 s (najviac o snímku neskôr)
        x = a.get("cas_po_posune")
        if x is None or not (1.5 - 0.002 <= x <= 1.5 + snimka + 0.002):
            chyby.append(f"cas_po_posune (TS, LÝRA sama): {x} namiesto 1,5 s")
    else:
        blizko("cas_po_posune", snimka + 0.002)
    blizko("cas_na_konci", 2 * snimka + 0.002)
    if a.get("stop") != b.get("stop"):
        chyby.append(f"počet stôp: {a.get('stop')} · {b.get('stop')}")
    for druh, kluce in (("video", ("codec", "w", "h")), ("zvuk", ("codec", "samplerate", "channels"))):
        x, y = a.get(druh) or {}, b.get(druh) or {}
        for k in kluce:
            if x.get(k) is None and y.get(k) is not None and k in ("w", "h"):
                upozornenia.append(f"{druh}.{k}: kontajner ho neudáva (LÝRA –, rozhodca {y.get(k)} zo SPS)")
            elif x.get(k) != y.get(k):
                chyby.append(f"{druh}.{k}: LÝRA {x.get(k)} · rozhodca {y.get(k)}")
    xf, yf = (a.get("video") or {}).get("fps"), (b.get("video") or {}).get("fps")
    if (xf is None) != (yf is None) or (xf and yf and abs(xf - yf) > 0.01):
        chyby.append(f"video.fps: LÝRA {xf} · rozhodca {yf}")
    return chyby, upozornenia


def jeden(cesta, je_lyra, subor):
    """Postup nad jednou knižnicou v tomto procese – výsledok ako JSON na stdout."""
    k = Kniznica(cesta, je_lyra)
    try:
        print(json.dumps(k.postup(subor), ensure_ascii=False))
    finally:
        k.zavri()
    return 0


def v_procese(cesta, je_lyra, subor):
    r = subprocess.run([sys.executable, "-I", __file__, "--jeden", cesta, "lyra" if je_lyra else "rozhodca", subor],
                       capture_output=True, text=True, timeout=180)
    sys.stderr.write(r.stderr)
    if r.returncode != 0:
        raise RuntimeError(f"{cesta}: kód {r.returncode}")
    return json.loads(r.stdout.strip().splitlines()[-1])


def main(argv):
    if len(argv) == 5 and argv[1] == "--jeden":
        return jeden(argv[2], argv[3] == "lyra", argv[4])
    if len(argv) < 4:
        print(__doc__)
        return 2
    lyra, rozhodca, subory = argv[1], argv[2], argv[3:]
    vysledok = 0
    for s in subory:
        a = v_procese(lyra, True, s)
        b = v_procese(rozhodca, False, s)
        chyby, upozornenia = porovnaj(a, b, s)
        if "LÝRA" not in (a.get("verzia") or ""):
            chyby.append(f"knižnica LÝRA nie je LÝRA: mpv-version {a.get('verzia')}")
        if "LÝRA" in (b.get("verzia") or ""):
            chyby.append(f"rozhodca je LÝRA (zavádzač vrátil tú istú knižnicu): {b.get('verzia')}")
        meno = s.rsplit("/", 1)[-1]
        print(f"ROZHODCA {meno} LÝRA {json.dumps(a, ensure_ascii=False)}")
        print(f"ROZHODCA {meno} mpv  {json.dumps(b, ensure_ascii=False)}")
        for u in upozornenia:
            print(f"ROZHODCA {meno} POZOR {u}")
        if chyby:
            vysledok = 1
            for c in chyby:
                print(f"ROZHODCA {meno} NEZHODA {c}")
        else:
            print(f"ROZHODCA {meno} ZHODA ✓")
    return vysledok


if __name__ == "__main__":
    sys.exit(main(sys.argv))
