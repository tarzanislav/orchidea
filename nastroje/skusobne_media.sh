#!/bin/sh
# A18 (4. 12. 2026): skúšobné médiá pre merania na krabičkách – toky HEVC (R223), toky H.264 z x264 s odtlačkami
# snímok (A13), film A6 a súbory zvuku (R6). FFmpeg tu len **zapisuje** (kodéry x265, x264, FLAC, Opus, LAME …);
# dekóduje vlastný kód ORCHIDEE na krabičke. Odtlačky snímok H.264 počíta FFmpeg ako nezávislý rozhodca.
#
# Médiá už nie sú v balíku aktualizácie (R264) – sú samostatný súbor vydania a krabička si ich raz stiahne na
# 2. oddiel karty (podľa odtlačku BLAKE3). Aby sa nesťahovali pri každej verzii, CI ich drží v pamäti (actions/cache)
# s kľúčom z tohto skriptu, skriptov, ktoré volá, a verzií kodérov – pri rovnakých vstupoch sú bajty rovnaké.
# Príkazy sú presne tie, ktoré boli doteraz priamo v sklenik.yml (kroky R223, A13, A6, A13/R6).
#
# Použitie: sh nastroje/skusobne_media.sh <cieľový priečinok>   → <cieľ>/hevc, <cieľ>/h264, <cieľ>/film, <cieľ>/zvuk
set -eu
[ $# -eq 1 ] || { echo "použitie: skusobne_media.sh <cieľový priečinok>" >&2; exit 2; }
ciel="$1"
koren="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$ciel/hevc" "$ciel/h264" "$ciel/film" "$ciel/zvuk"
z="-hide_banner -loglevel error -y -f lavfi"

# R223: toky HEVC pre meranie vlastného dekodéra na zariadení (x265, MD5 každého obrazu v SEI)
film() {
  ffmpeg $z -i "testsrc2=size=$2:rate=24" -frames:v 96 -c:v libx265 -preset fast -crf 23 -pix_fmt yuv420p \
    -x265-params "log-level=error:hash=1" "$ciel/hevc/$1.hevc"
}
film film720 1280x720
film film1080 1920x1080
# R255 (žiadosť B, #20): ťažší tok ako skutočný film – zrno (časový šum), 8 Mb/s (rovnako ako hevc.yml)
# žiadosť B (#20, 9acf136): semienko šumu a x265 s jedným vláknom – tok je pri každom behu CI rovnaký,
# merania na krabičkách sa dajú presne porovnať s CI (VBV s viacerými vláknami x265 nie je deterministické)
ffmpeg $z -i "testsrc2=size=1920x1080:rate=24,noise=alls=10:allf=t+u:all_seed=12345" -frames:v 96 -c:v libx265 \
  -preset fast -pix_fmt yuv420p \
  -x265-params "log-level=error:hash=1:bitrate=8000:vbv-maxrate=10000:vbv-bufsize=10000:pools=1:frame-threads=1" \
  "$ciel/hevc/film1080_tazky.hevc"
# žiadosť B (#20, 7244740220): Main 10 – ten istý film 1080p v 10 bitoch (yuv420p10le), deterministicky (1 vlákno x265)
ffmpeg $z -i "testsrc2=size=1920x1080:rate=24" -frames:v 96 -c:v libx265 -preset fast -crf 23 -pix_fmt yuv420p10le \
  -x265-params "log-level=error:hash=1:pools=1:frame-threads=1" \
  "$ciel/hevc/film1080_10b.hevc"

# A13 (žiadosť B): High profil x264 (CABAC, B-snímky, odblokovanie) – ako skutočný film; FFmpeg je rozhodca
ffmpeg $z -i testsrc2=size=320x240:rate=24 -frames:v 8 -c:v libx264 -preset fast -profile:v high \
  -pix_fmt yuv420p "$ciel/h264/x264_320x240.h264"
ffmpeg $z -i testsrc2=size=1920x1080:rate=24 -frames:v 24 -c:v libx264 -preset fast -profile:v high \
  -pix_fmt yuv420p "$ciel/h264/x264_1920x1080.h264"
for t in "$ciel"/h264/*.h264; do
  python3 "$koren/nastroje/odtlacky_h264.py" "$t" > "${t%.h264}.odtlacky"
done

# A6: skúšobný film pre prehrávač (H.264 High 1080p 23,976 snímok/s + FLAC, Matroska) – malý: skúša cestu obrazu
# a synchronizáciu, nie výkon dekodéra (ten merajú toky x264 a x265 vyššie)
ffmpeg -hide_banner -loglevel error -y -f lavfi -i "testsrc=size=1920x1080:rate=24000/1001" \
  -f lavfi -i "sine=frequency=1000:sample_rate=48000" -t 32 \
  -c:v libx264 -preset fast -profile:v high -crf 28 -g 48 -pix_fmt yuv420p -c:a flac -ac 2 \
  "$ciel/film/film_a6.mkv"

# H50 (A, 7. 12. 2026): skúšobný film HEVC pre softvérový dekodér v prehrávači (03, 05, 06 – bez hardvérového HEVC):
# x265 Main 640 × 360 23,976 snímok/s s MD5 každého obrazu v SEI, kľúčový obraz každú sekundu (posun), FLAC, Matroska;
# deterministicky (1 vlákno x265) – rovnaké bajty pri každom behu CI
ffmpeg -hide_banner -loglevel error -y -f lavfi -i "testsrc2=size=640x360:rate=24000/1001" \
  -f lavfi -i "sine=frequency=440:sample_rate=48000" -t 10 \
  -c:v libx265 -preset fast -crf 28 -g 24 -pix_fmt yuv420p -x265-params "log-level=error:hash=1:pools=1:frame-threads=1" \
  -c:a flac -ac 2 "$ciel/film/film_hevc.mkv"
# H61 (A, 7. 12. 2026): skúšobný film H.264 pre softvérový dekodér v prehrávači (06 RPi 5 – bez hardvérového H.264):
# x264 High 640 × 360 23,976 snímok/s s obrazmi B (pyramída – aj obrazy bez odkazov pre chlad), kľúčový obraz každú
# sekundu (posun), FLAC, Matroska; deterministicky (1 vlákno x264) – rovnaké bajty pri každom behu CI
ffmpeg -hide_banner -loglevel error -y -f lavfi -i "testsrc2=size=640x360:rate=24000/1001" \
  -f lavfi -i "sine=frequency=440:sample_rate=48000" -t 10 \
  -c:v libx264 -preset fast -profile:v high -crf 28 -g 24 -bf 3 -threads 1 -pix_fmt yuv420p \
  -c:a flac -ac 2 "$ciel/film/film_h264.mkv"

# A13, R6: skúšobné súbory zvuku (prúd D) – neutrálna prípona: prenos k zberaču (počítač vlastníka) menil súbory
# .mp3 a .flac (E 28. 11., 7243280231); media_meranie rozpozná formát podľa obsahu, nie podľa mena.
# Odtlačky dekódovaného zvuku (ODTLACKY.TXT) sa sem nedávajú – počíta ich CI pri každom behu binárkou toho behu.
python3 "$koren/media/nastroje/meranie_subory.py" "$ciel/zvuk" 30
for f in "$ciel"/zvuk/*; do mv "$f" "$f.zvuk"; done
ls -lR "$ciel"
