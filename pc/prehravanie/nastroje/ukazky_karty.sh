#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Umelé ukážky na skúšku dekódovania grafickou kartou: `nastroje/ukazky_karty.sh <priečinok>`.
# FFmpeg (x264, x265) je tu len výrobca skúšobných údajov; obraz je počítaný obrazec, nie cudzie dielo.
# Každá ukážka skúša niečo iné. Matice kvantovania sú zámerne nesúmerné: zlé poradie ich prvkov musí byť vidno.
set -euo pipefail
kam=$1
mkdir -p "$kam"
# rozmer 414 × 236 nie je násobok bloku, preto sa skúša aj orezanie
zdroj() { echo "testsrc2=s=480x320:r=$1:d=1.2,rotate=t/2:c=gray,crop=414:236,noise=alls=6:allf=t:all_seed=5"; }
ff() { ffmpeg -loglevel error -y -f lavfi -i "$(zdroj "${HZ:-25}")" "$@"; }
h264() { ff -c:v libx264 -threads 1 -preset slow -crf 30 -pix_fmt yuv420p -x264-params "aud=1:$2" "${@:3}" -f h264 "$kam/$1.264"; }
h265() { ff -c:v libx265 -preset medium -crf 32 -x265-params "log-level=none:pools=none:frame-threads=1:aud=1:info=0:$2" "${@:3}" -f hevc "$kam/$1.265"; }

# nesúmerná matica: `rad <počet> <prvá> <krok>`
rad() { seq -s, "$2" "$3" "$(($2 + $3 * ($1 - 1)))"; }

h264 obrazy "keyint=14:open-gop=1:bframes=3:b-pyramid=normal:ref=4:weightp=2:weightb=1"
h264 rezy "cabac=0:8x8dct=0:slices=4:keyint=30:bframes=2:ref=3"
HZ=50 h264 polia "tff=1:keyint=20:bframes=2:ref=4" -vf tinterlace=mode=interleave_top,setfield=tff
h264 matice "keyint=30:bframes=2:cqm4iy=$(rad 16 8 2):cqm4ic=$(rad 16 10 3):cqm4py=$(rad 16 12 1):cqm4pc=$(rad 16 9 2):cqm8i=$(rad 64 8 1):cqm8p=$(rad 64 10 1)"

# obraz po samostatných poliach, ako v televíznom vysielaní; x264 ho nevie
python3 -I "$(dirname "$0")/polia_264.py" "$kam/vysielanie.264"

h265 obrazy "keyint=14:open-gop=1:bframes=4:ref=4:weightb=1:rect=1:amp=1:wpp=0" -pix_fmt yuv420p
# viac rezov zapíše x265 správne len s viacerými vláknami
h265 rezy "keyint=30:pools=2:slices=2:tskip=1:temporal-layers=2" -pix_fmt yuv420p
h265 bloky "keyint=30:ctu=16:cu-lossless=1:bframes=2" -pix_fmt yuv420p
h265 desat "keyint=30:bframes=3:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc" -pix_fmt yuv420p10le

# matice HEVC sa zadávajú súborom; každá je iná, rovnaké by x265 zapísal chybným odkazom na predošlú
o=8
{
  for v in 4X4 8X8 16X16 32X32; do
    n=64; [ $v = 4X4 ] && n=16
    for d in INTRA INTER; do
      for z in LUMA CHROMAU CHROMAV; do
        o=$((o + 1))
        echo "${d}${v}_${z} ="
        rad $n $o 1
        [ $n = 16 ] || [ $v = 8X8 ] || { echo "${d}${v}_${z}_DC ="; echo $((o + 3)); }
      done
    done
  done
} > "$kam/matice.txt"
h265 matice "keyint=30:bframes=3:scaling-list=$kam/matice.txt" -pix_fmt yuv420p
rm "$kam/matice.txt"

# odtlačky snímok z nezávislého dekodéra (FFmpeg): MD5 jasu, MD5 farby (NV12, pri 10 bitoch P010), priemer jasu × 100
python3 -I - "$kam" <<'PY'
import hashlib
import pathlib
import subprocess
import sys

for f in sorted(pathlib.Path(sys.argv[1]).glob("*.26?")):
    desat = f.stem == "desat"
    S, V = (160, 120) if f.stem == "vysielanie" else (414, 236)
    b = 2 if desat else 1
    d = subprocess.run(["ffmpeg", "-v", "error", "-xerror", "-i", f, "-pix_fmt", "p010le" if desat else "nv12",
                        "-f", "rawvideo", "-"], check=True, capture_output=True).stdout
    jas, cela = S * V * b, S * V * b * 3 // 2
    assert len(d) % cela == 0 and len(d) // cela == 30, f"{f}: {len(d) / cela} snímok"
    with open(f"{f}.txt", "w", encoding="ascii", newline="\n") as von:
        for o in range(0, len(d), cela):
            y, uv = d[o:o + jas], d[o + jas:o + cela]
            # pri 10 bitoch stačí horný bajt vzorky
            priemer = sum(y[b - 1::b]) * 100 // (S * V)
            print(hashlib.md5(y).hexdigest(), hashlib.md5(uv).hexdigest(), priemer, file=von)
PY

# jediný obraz s údajmi HDR na skúšku ich čítania (`skusky/hdr`)
mkdir -p "$kam/hdr"
hdr() { ffmpeg -loglevel error -y -f lavfi -i "testsrc2=s=64x64:r=24" -frames:v 1 -pix_fmt yuv420p10le -c:v libx265 -preset fast -crf 40 -x265-params "log-level=none:pools=none:frame-threads=1:info=0:keyint=1:$2" -f hevc "$kam/hdr/$1.265"; }
hdr hdr10 "hdr10=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(40000000,50):max-cll=2500,400"
hdr bez-farieb "hdr10=1:max-cll=600,200"
# vysielanie HLG: prenos 14 pre staré prijímače, skutočný (18) v osobitnej správe
hdr hlg "colorprim=bt2020:transfer=bt2020-10:colormatrix=bt2020nc:atc-sei=18"
ls -l "$kam" "$kam/hdr"
