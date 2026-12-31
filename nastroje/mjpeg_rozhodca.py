#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Nezávislý rozhodca filmu Motion JPEG: umelé filmy s každým podvzorkovaním farby dekóduje náš dekodér aj FFmpeg.

Jas sa smie líšiť najviac o 1 z 255 (iné zaokrúhlenie transformácie). Farbu dávame vždy 4:2:0, preto sa porovnáva
s priemerom vzoriek, ktoré na dané miesto pripadajú.

Použitie: python3 -I nastroje/mjpeg_rozhodca.py <program mjpeg_yuv> <priečinok>
"""
import pathlib
import subprocess
import sys

FILMY = [("yuvj420p", 640, 480, 3), ("yuvj422p", 640, 360, 2), ("yuvj422p", 322, 242, 12), ("yuvj444p", 322, 242, 5)]


def spusti(*prikaz):
    v = subprocess.run([str(x) for x in prikaz], capture_output=True, text=True)
    if v.returncode:
        sys.exit(f"{prikaz[0]}: {v.stderr}")


def main():
    program, kam = sys.argv[1], pathlib.Path(sys.argv[2])
    kam.mkdir(parents=True, exist_ok=True)
    tok, nas, ich = kam / "film.mjpg", kam / "nas.yuv", kam / "ich.yuv"
    for tvar, w, h, kvalita in FILMY:
        spusti("ffmpeg", "-y", "-loglevel", "error", "-f", "lavfi", "-i", f"testsrc2=size={w}x{h}:rate=5:duration=1,noise=alls=8",
               "-pix_fmt", tvar, "-c:v", "mjpeg", "-q:v", kvalita, "-f", "mjpeg", tok)
        spusti(program, tok, nas)
        spusti("ffmpeg", "-y", "-loglevel", "error", "-flags", "+bitexact", "-idct", "faani", "-f", "mjpeg", "-i", tok, "-f",
               "rawvideo", "-pix_fmt", tvar, ich)
        cw, ch = (w + 1) // 2, (h + 1) // 2
        fw, fh = w if tvar == "yuvj444p" else cw, ch if tvar == "yuvj420p" else h
        a, b = nas.read_bytes(), ich.read_bytes()
        nasa, ina = w * h + 2 * cw * ch, w * h + 2 * fw * fh
        if len(a) != 5 * nasa or len(b) != 5 * ina:
            sys.exit(f"{tvar} {w} × {h}: rôzny počet snímok")
        jas = farba = 0
        for j in range(5):
            p, q = a[j * nasa:][:nasa], b[j * ina:][:ina]
            jas = max(jas, max(abs(x - y) for x, y in zip(p[:w * h], q[:w * h])))
            for k in range(2):
                r, s = p[w * h + k * cw * ch:][:cw * ch], q[w * h + k * fw * fh:][:fw * fh]
                for y in range(ch):
                    for x in range(cw):
                        ys = [y] if fh == ch else [2 * y, min(2 * y + 1, fh - 1)]
                        xs = [x] if fw == cw else [2 * x, min(2 * x + 1, fw - 1)]
                        v = [s[i * fw + n] for i in ys for n in xs]
                        # za nepárnym okrajom má každý dekodér inú výplň
                        if (2 * y + 1 < h or fh == ch) and (2 * x + 1 < w or fw == cw):
                            farba = max(farba, abs(r[y * cw + x] - sum(v) / len(v)))
        print(f"{tvar} {w} × {h}: jas najviac o {jas}, farba najviac o {farba} z 255")
        if jas > 1 or farba > 1.5:
            sys.exit("skúška neprešla")


if __name__ == "__main__":
    main()
