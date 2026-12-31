#!/bin/sh
# Umelé súbory pre skúšky skladieb bez medzery: jeden súvislý tón (ľavý kanál sínus, pravý kosínus) rozdelený na dve
# časti a každá zakódovaná zvlášť. Na spoji preto musí pokračovať fáza a sedieť počet vzoriek. Kóduje FFmpeg.
#   sh nastroje/spoj_skladieb.sh media/tests/data/spoj
set -e
kam="$1"
d="$(mktemp -d)"
trap 'rm -rf "$d"' EXIT
python3 - "$d" <<'KONIEC'
import math, struct, sys
for fs, n in ((44100, (35077, 37011)), (48000, (38077, 40011))):
    od = 0
    for cast, ramcov in zip("ab", n):
        d = bytearray()
        for i in range(od, od + ramcov):
            uhol = 2 * math.pi * 441.7 * i / fs
            d += struct.pack("<hh", round(12000 * math.sin(uhol)), round(12000 * math.cos(uhol)))
        od += ramcov
        h = struct.pack("<IHHIIHH", 16, 1, 2, fs, fs * 4, 4, 16)
        h = b"RIFF" + struct.pack("<I", 36 + len(d)) + b"WAVEfmt " + h + b"data" + struct.pack("<I", len(d))
        open(f"{sys.argv[1]}/{fs}-{cast}.wav", "wb").write(h + d)
KONIEC
for c in a b; do
    k() { vstup="$1"; shift; ffmpeg -hide_banner -loglevel error -y -i "$d/$vstup-$c.wav" -map_metadata -1 "$@"; }
    k 44100 "$kam/ton-$c.flac"
    k 44100 -c:a libmp3lame -b:a 128k -id3v2_version 0 "$kam/ton-$c.mp3"
    k 44100 -c:a aac -aac_coder fast -b:a 128k "$kam/ton-$c.m4a"
    k 48000 -c:a libopus -b:a 112k "$kam/ton-$c.opus"
done
