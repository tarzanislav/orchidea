#!/bin/sh
# Malé umelé súbory, ktoré fuzzer (media/tests/fuzzer_suborov.rs) náhodne poškodzuje: obrazec a tón z FFmpegu,
# Malé umelé súbory, ktoré fuzzer (media/tests/fuzzer_suborov.rs) náhodne poškodzuje: obrazec a tón z FFmpegu,
#   sh media/nastroje/fuzzer_subory.sh media/tests/data/fuzzer
set -e
kam="$1"
mkdir -p "$kam"
obraz() { d="$1" f="$2"; shift 2; ffmpeg -hide_banner -loglevel error -y -bitexact -f lavfi -i "testsrc2=s=64x48:r=25:d=$d" \
    -f lavfi -i "aevalsrc=0.2*sin(2764*t):s=$f:d=$d" -threads 1 -shortest "$@"; }
zvuk() { d="$1" f="$2"; shift 2; ffmpeg -hide_banner -loglevel error -y -bitexact -f lavfi \
    -i "aevalsrc=0.2*sin(2764*t)|0.2*cos(2764*t):s=$f:d=$d" "$@"; }

obraz 1 8000 -c:v libxvid -bf 2 -g 10 -q:v 12 -c:a libmp3lame -b:a 8k -metadata title=Film "$kam/xvid.avi"
obraz 0.8 8000 -c:v libx264 -preset veryfast -bf 2 -g 10 -crf 37 -c:a pcm_mulaw "$kam/h264.avi"
obraz 0.4 8000 -c:v mjpeg -q:v 20 -pix_fmt yuvj422p -c:a pcm_u8 "$kam/mjpeg.avi"
obraz 1 22050 -c:v libx264 -preset veryfast -bf 2 -g 10 -crf 37 -pix_fmt yuv420p -c:a aac -b:a 16k "$kam/h264.flv"
obraz 0.8 22050 -c:v libx265 -x265-params log-level=none:keyint=10 -crf 45 -pix_fmt yuv420p -c:a libmp3lame -b:a 16k "$kam/hevc.flv"
obraz 0.6 48000 -target pal-dvd -s 64x48 -g 6 -bf 2 -b:v 150k -maxrate 300k -c:a ac3 -b:a 64k "$kam/dvd.vob"
obraz 0.6 32000 -f mpeg -c:v mpeg1video -g 6 -bf 2 -b:v 100k -c:a mp2 -b:a 32k "$kam/mpeg1.mpg"
zvuk 0.2 8000 -c:a pcm_s16le -metadata title=Skladba "$kam/pcm.wav"
zvuk 0.1 8000 -c:a pcm_s24le -rf64 always "$kam/pcm24.rf64.wav"
zvuk 0.2 8000 -c:a pcm_alaw "$kam/alaw.wav"
zvuk 0.1 8000 -c:a pcm_s24be -write_id3v2 1 -metadata title=Skladba "$kam/pcm24.aiff"
zvuk 0.2 8000 -c:a pcm_mulaw -f aiff "$kam/ulaw.aifc"
zvuk 0.6 8000 -c:a libvorbis -q:a 0 -metadata title=Skladba "$kam/vorbis.ogg"
obraz 0.4 16000 -c:v mjpeg -q:v 20 -pix_fmt yuvj420p -c:a libvorbis -q:a 0 "$kam/vorbis.mkv"
mkvmerge -q --deterministic 1 --disable-lacing -o "$kam/xvid-z-avi.mkv" "$kam/xvid.avi"
