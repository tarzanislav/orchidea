#!/bin/sh
# H323 (A, 18. 12. 2026; posudok H320, časť 4): „rebrík“ jednosnímkových tokov H.264 pre samomeranie hardvérového
# dekodéra na krabičkách – stupne 3 až 7 z x264. Každý tok pridá proti predošlému JEDEN nástroj dekodéra; hardvér
# sa na krabičke porovná bod po bode s vlastným dekodérom B (sklenik/klic/src/rebrik_h264.rs). Stupne 1 a 2
# (PCM, vnútorná predikcia bez zvyškov) a vlastné verzie stupňov 3 a 4 zapisuje vlastný kód KLÍČA.
#
# FFmpeg a x264 tu len ZAPISUJÚ skúšobné toky; odtlačky snímok počíta FFmpeg ako nezávislý rozhodca
# (nastroje/odtlacky_h264.py). Dekóduje vlastný kód ORCHIDEE.
#
#   stupeň  súbor                            nástroj navyše
#   3       rebrik_3_i_cavlc_bez_filtra      snímka I, CAVLC, Intra 4×4 a 16×16 so zvyškami, odblokovanie vypnuté
#   4       rebrik_4_i_cavlc_s_filtrom       + odblokovací filter
#   5       rebrik_5_cabac                   + CABAC
#   6       rebrik_6_transformacia_8x8       + transformácia 8 × 8 (Intra 8×8, profil High)
#   7       rebrik_7_snimky_p_b              + snímky P a B (3 snímky: I, B, P)
#   8       rebrik_8_8rezov_idc2             H331: 8 rezov na snímku, všetky s disable_deblocking_filter_idc = 2
#                                            (3 snímky I, P, P; CABAC, 8 × 8) – ako film s pruhmi na 02 (19. 12.)
#
# Obraz 1920 × 1080 ako film, na ktorom sú pruhy (68 radov makroblokov, orezanie 8 riadkov). Jedno vlákno x264 –
# pri rovnakej verzii x264 sú bajty pri každom behu rovnaké (odtlačky BLAKE3 médií sa nemenia, A18).
#
# Použitie: sh nastroje/rebrik_h264.sh <cieľový priečinok h264>
set -eu
ciel=${1:?cieľový priečinok}
koren=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ciel"

# spoločné: jedna snímka I (stupeň 7 tri snímky), stála kvantizácia 26 (ako vlastné stupne), bez adaptívnej
# kvantizácie, váh a psychovizuálnych úprav – tok sa medzi stupňami líši len nástrojom
spolocne="threads=1:qp=26:aq-mode=0:weightp=0:weightb=0:no-psy=1:no-mbtree=1:scenecut=0:ref=1:no-fast-pskip=1"
tok() {
  # $1 meno, $2 profil, $3 snímok, $4 parametre x264 navyše
  ffmpeg -hide_banner -loglevel error -y -f lavfi -i testsrc2=size=1920x1080:rate=25 -frames:v "$3" \
    -c:v libx264 -preset fast -profile:v "$2" -pix_fmt yuv420p -bsf:v filter_units=remove_types=6 \
    -x264-params "$spolocne:$4" "$ciel/$1.h264"
  python3 "$koren/nastroje/odtlacky_h264.py" "$ciel/$1.h264" > "$ciel/$1.odtlacky"
}
tok rebrik_3_i_cavlc_bez_filtra main 1 "keyint=1:bframes=0:cabac=0:8x8dct=0:no-deblock=1"
tok rebrik_4_i_cavlc_s_filtrom main 1 "keyint=1:bframes=0:cabac=0:8x8dct=0:deblock=0,0"
tok rebrik_5_cabac main 1 "keyint=1:bframes=0:cabac=1:8x8dct=0:deblock=0,0"
tok rebrik_6_transformacia_8x8 high 1 "keyint=1:bframes=0:cabac=1:8x8dct=1:deblock=0,0"
tok rebrik_7_snimky_p_b high 3 "keyint=250:min-keyint=250:bframes=1:b-adapt=0:b-pyramid=none:cabac=1:8x8dct=1:deblock=0,0"
# H331: x264 píše idc 2 len pri rezoch vo vláknach (sliced-threads) – 8 vlákien = 8 rezov; pri stálej kvantizácii
# sú bajty pri každom behu rovnaké (overené: dva behy, cmp)
tok rebrik_8_8rezov_idc2 high 3 "keyint=250:min-keyint=250:bframes=0:cabac=1:8x8dct=1:deblock=0,0:threads=8:sliced-threads=1:slices=8"
