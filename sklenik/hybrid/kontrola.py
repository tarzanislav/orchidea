#!/usr/bin/env python3
"""Hybridný obraz – kontrola koreňa Debianu (vlákno F, claude/hybrid-s2.md).

Použitie: kontrola.py <koreň> <kniznice.txt>  → správa v Markdowne na štandardný výstup; chyba = kód 1.

Overí: glibc aspoň 2.38 (požiadavka aplikácií Flutter z rozboru 28. 11. 2026), všetky knižnice zo zoznamu,
Weston s kiosk-shell, ovládače Mesa pre naše grafické čipy (vc4, v3d, panfrost) a či FFmpeg Debianu má
stavové dekodéry V4L2 (h264/hevc_v4l2m2m) – podklad pre hardvérové dekódovanie v mpv (hypotéza z návrhu).
"""
import glob
import os
import re
import sys


def main():
    koren, zoznam = sys.argv[1], sys.argv[2]
    lib = os.path.join(koren, "usr/lib/aarch64-linux-gnu")
    chyby = []
    print("### Hybridný obraz – Debian 13 arm64")
    # glibc
    stav = open(os.path.join(koren, "var/lib/dpkg/status"), encoding="utf-8").read()
    m = re.search(r"^Package: libc6\n(?:.*\n)*?Version: ([^\n]+)", stav, re.M)
    verzia = m.group(1) if m else "?"
    hlavna = tuple(int(x) for x in re.findall(r"\d+", verzia)[:2]) if m else (0, 0)
    ok = hlavna >= (2, 38)
    print(f"- {'✅' if ok else '❌'} glibc {verzia} (treba aspoň 2.38)")
    if not ok:
        chyby.append("glibc")
    # knižnice
    chybajuce = []
    for riadok in open(zoznam, encoding="utf-8"):
        meno = riadok.strip()
        if not meno or meno.startswith("#"):
            continue
        if not (glob.glob(os.path.join(lib, meno)) or glob.glob(os.path.join(koren, "usr/lib", meno))):
            chybajuce.append(meno)
    print(f"- {'✅' if not chybajuce else '❌'} knižnice aplikácií Flutter + media_kit: "
          f"{'všetky' if not chybajuce else 'chýba ' + ', '.join(chybajuce)}")
    if chybajuce:
        chyby.append("knižnice")
    # Weston
    kiosk = glob.glob(os.path.join(lib, "weston/kiosk-shell.so"))
    weston = os.path.exists(os.path.join(koren, "usr/bin/weston"))
    print(f"- {'✅' if kiosk and weston else '❌'} Weston s kiosk-shell")
    if not (kiosk and weston):
        chyby.append("weston")
    # R415: dátový obraz vytvára spúšťač nástrojom mke2fs z obrazu (zavádzač glibc z obrazu)
    mke2fs = os.path.isfile(os.path.join(koren, "usr/sbin/mke2fs")) or os.path.isfile(os.path.join(koren, "sbin/mke2fs"))
    zavadzac = os.path.isfile(os.path.join(koren, "usr/lib/aarch64-linux-gnu/ld-linux-aarch64.so.1"))
    print(f"- {'✅' if mke2fs and zavadzac else '❌'} mke2fs a zavádzač glibc (dátový obraz, R415)")
    if not (mke2fs and zavadzac):
        chyby.append("mke2fs")
    # F6: prehrávač mpv (IPTVnator ho spúšťa ako vonkajší prehrávač) a unshare (skúška menného priestoru
    # používateľa – sandbox Chromia, R418)
    for prog in ("mpv", "unshare"):
        je = os.path.isfile(os.path.join(koren, "usr/bin", prog))
        print(f"- {'✅' if je else '❌'} {prog}")
        if not je:
            chyby.append(prog)
    # Mesa
    dri = sorted(os.path.basename(p) for p in glob.glob(os.path.join(lib, "dri/*_dri.so")))
    for o in ("vc4", "v3d", "panfrost"):
        je = f"{o}_dri.so" in dri
        print(f"- {'✅' if je else '❌'} Mesa {o}")
        if not je:
            chyby.append(f"mesa-{o}")
    # FFmpeg – stavové dekodéry V4L2
    avc = sorted(glob.glob(os.path.join(lib, "libavcodec.so.*")))
    if avc:
        data = open(avc[-1], "rb").read()
        dek = [d for d in ("h264_v4l2m2m", "hevc_v4l2m2m", "vp9_v4l2m2m") if d.encode() in data]
        req = b"v4l2request" in data or b"v4l2_request" in data
        print(f"- ℹ️ FFmpeg ({os.path.basename(avc[-1])}): stavové V4L2 {', '.join(dek) or 'žiadne'}; "
              f"bezstavové V4L2 Request {'áno' if req else 'nie'}")
    else:
        print("- ❌ libavcodec chýba")
        chyby.append("ffmpeg")
    if chyby:
        print(f"\n**Chyby:** {', '.join(chyby)}")
        sys.exit(1)


if __name__ == "__main__":
    main()
