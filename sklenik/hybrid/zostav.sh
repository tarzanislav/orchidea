#!/bin/sh
# Hybridný obraz (vlákno F, claude/hybrid-s2.md): koreň Debianu 13 „trixie“ arm64 nástrojom mmdebstrap
# a obraz squashfs (zstd) pre druhý oddiel karty. Spúšťa CI na behúni arm64 (natívne, bez napodobňovania).
# Použitie: sudo sh sklenik/hybrid/zostav.sh <výstupný priečinok>
set -eu
vystup=${1:?výstupný priečinok}
tu=$(cd "$(dirname "$0")" && pwd)
koren="$vystup/koren"
mkdir -p "$vystup"
rm -rf "$koren"
balicky=$(grep -v '^#' "$tu/balicky.txt" | grep -v '^$' | paste -sd, -)
mmdebstrap --variant=minbase --arch=arm64 --components=main \
  --include="$balicky" \
  --dpkgopt='path-exclude=/usr/share/man/*' \
  --dpkgopt='path-exclude=/usr/share/info/*' \
  --dpkgopt='path-exclude=/usr/share/doc/*' \
  --dpkgopt='path-include=/usr/share/doc/*/copyright' \
  --dpkgopt='path-exclude=/usr/share/locale/*' \
  --dpkgopt='path-include=/usr/share/locale/cs/*' \
  --dpkgopt='path-include=/usr/share/locale/sk/*' \
  --dpkgopt='path-include=/usr/share/locale/en*' \
  --dpkgopt='path-include=/usr/share/locale/locale.alias' \
  --customize-hook='printf "cs_CZ.UTF-8 UTF-8\nsk_SK.UTF-8 UTF-8\nen_GB.UTF-8 UTF-8\n" > "$1/etc/locale.gen"' \
  --customize-hook='chroot "$1" locale-gen' \
  --customize-hook='chroot "$1" sh -c "for g in render input; do getent group \$g >/dev/null || groupadd -r \$g; done"' \
  --customize-hook='chroot "$1" useradd -m -u 1000 -G video,render,input,audio -s /usr/sbin/nologin aplikacia' \
  --customize-hook='rm -f "$1/etc/resolv.conf" "$1/etc/hostname"; : > "$1/etc/machine-id"' \
  trixie "$koren" http://deb.debian.org/debian
# zoznam balíkov a verzií (zopakovateľnosť, zdrojové kódy licencií GPL – snapshot.debian.org)
chroot "$koren" dpkg-query -W -f='${Package} ${Version} ${source:Package} ${source:Version}\n' > "$vystup/balicky-verzie.txt"
rm -rf "$koren/var/cache/apt/archives"/*.deb "$koren/var/lib/apt/lists"/*
mksquashfs "$koren" "$vystup/hybrid-debian13-arm64.sqfs" -comp zstd -Xcompression-level 19 -b 262144 -noappend -quiet
ls -l "$vystup"
