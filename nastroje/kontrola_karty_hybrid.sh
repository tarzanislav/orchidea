#!/bin/bash
# R278: kód Zapisovača (sklenik-sadic, karta_s_hybridom_zo_zip) zapíše ZIP karty s hybridom na riedky disk 64 GB;
# nezávislí rozhodcovia (cudzie programy len v CI) skontrolujú výsledok: sfdisk, minfo, fsck.fat, ovládač vfat jadra.
# Použitie: kontrola_karty_hybrid.sh <ZIP> <priečinok so vzorom HYBRID/> <popis>
set -euo pipefail
zip="$1"; vzor="$2"; popis="$3"
d="$PWD/disk64.img"
SADIC_ZIP="$zip" SADIC_DISK="$d" SADIC_DISK_B=64000000000 \
  cargo test --locked --release -p sklenik-sadic -- --ignored --nocapture karta_s_hybridom_zo_zip \
  | grep -E "^KARTA|test result: ok. 1"
sfdisk -l "$d" | tail -2
st=$(sfdisk -d "$d" | sed -n 's/.*disk64.img2 : start= *\([0-9]*\),.*/\1/p')
test -n "$st"
o=$((st * 512))
minfo -i "$d@@$o" :: | grep -E 'disk label="ORCHIDEA   "'
l=$(sudo losetup -o "$o" -f --show "$d")
sudo fsck.fat -n "$l" | tail -1
sudo mkdir -p /mnt/r278 && sudo mount -t vfat -o ro "$l" /mnt/r278
for v in "$vzor"/*; do cmp "$v" "/mnt/r278/HYBRID/$(basename "$v")"; done
sudo umount /mnt/r278 && sudo losetup -d "$l"
echo "- $popis: druhý oddiel od sektora $st, fsck.fat bez chýb, súbory HYBRID/ po bajtoch zhodné (jadro vfat)" \
  | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
rm -f "$d"
