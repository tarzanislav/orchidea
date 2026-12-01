#!/bin/sh
# Hybridný obraz – skúška grafiky v CI (vlákno F, claude/hybrid-s2.md, F2b). V zostavenom koreni Debianu spustí
# kompozítor Weston bez obrazovky (headless, kiosk-shell) a klientov Waylandu: EGL/GLES2 a GTK 3 s GtkGLArea
# (cesta aplikácií Flutter pre Linux). Behúň CI nemá grafický čip, preto Mesa kreslí softvérovo (llvmpipe).
# Skúšobné balíky (Python s GObject, ukážky Mesa) idú len do prekrytia overlayfs nad koreňom: obraz squashfs
# je v tej chvíli hotový a koreň ostáva nedotknutý. Spúšťať po zostav.sh (koreň vystup/koren).
# Použitie: sudo [VRSTVA=<priečinok>] sh sklenik/hybrid/skuska.sh <výstupný priečinok zostav.sh>
#   → správa v Markdowne na štandardný výstup, podrobnosti na chybový výstup; chyba = kód 1.
#   VRSTVA: po úspešnej skúške sa horná vrstva prekrytia (skúšobné balíky a skripty) presunie sem – skúška spúšťača
#   hybridu v správcovi systému (KLÍČ, skuska_spustaca.sh, F3) ju použije ako skúšobnú vrstvu nad obrazom.
set -eu
[ "$(id -u)" -eq 0 ] || { echo "skuska.sh: treba root (chroot, mount)" >&2; exit 1; }
vystup=$(cd "${1:?výstupný priečinok}" && pwd)
tu=$(cd "$(dirname "$0")" && pwd)
koren="$vystup/koren"
pracovny="$vystup/skuska"       # horná vrstva, pracovný priečinok overlayfs, zlúčený koreň, záznamy
k="$pracovny/koren"             # zlúčený koreň (obraz + skúšobné balíky)
beh="/run/user/1000"            # XDG_RUNTIME_DIR používateľa aplikacia (tmpfs, 0700)
suhrn="$pracovny/suhrn.md"
skusobne="python3-gi gir1.2-gtk-3.0 mesa-utils libsecret-tools wayland-utils"
zaciatok=$(date +%s)
weston_pid=""
chyby=0
[ -x "$koren/usr/bin/weston" ] || { echo "skuska.sh: chýba $koren (najprv zostav.sh)" >&2; exit 1; }

log() { echo "skúška: $*" >&2; }
riadok() { echo "$*" >> "$suhrn"; }
zle() { chyby=$((chyby + 1)); riadok "- ❌ $*"; }
dobre() { riadok "- ✅ $*"; }

# všetky procesy so zlúčeným koreňom ako koreňom (Weston, klienti) – inak by držali pripojenia
zabit_procesy() {
  for p in /proc/[0-9]*; do
    if [ "$(readlink "$p/root" 2>/dev/null)" = "$k" ]; then kill -9 "${p#/proc/}" 2>/dev/null || true; fi
  done
}

odpojit() {
  if mountpoint -q "$k" 2>/dev/null; then
    zabit_procesy
    sleep 1
    umount -R "$k" 2>/dev/null || { log "odpojenie zlyhalo, odpájam lenivo"; umount -R -l "$k" || true; }
  fi
}

upratat() {
  kod=$?
  set +e
  if [ -n "$weston_pid" ]; then kill "$weston_pid" 2>/dev/null; fi
  odpojit
  if [ -f "$suhrn" ]; then
    [ "$kod" -ne 0 ] && [ "$chyby" -eq 0 ] && riadok "- ❌ skúška prerušená (kód $kod) – pozri záznam kroku"
    cat "$suhrn"
  fi
  # zlúčený koreň už nie je pripojený → horná vrstva sa dá bezpečne presunúť alebo zmazať (nikdy nie cez pripojenia)
  if ! mountpoint -q "$k" 2>/dev/null; then
    if [ "$kod" -eq 0 ] && [ -n "${VRSTVA:-}" ]; then
      rm -rf --one-file-system "$VRSTVA" "$pracovny/horna/var/cache/apt/archives"/*.deb
      mv "$pracovny/horna" "$VRSTVA"
      rm -rf --one-file-system "$pracovny/praca"
    else
      rm -rf --one-file-system "$pracovny/horna" "$pracovny/praca"
    fi
  fi
  exit "$kod"
}

# --- prekrytie overlayfs a pripojenia ---------------------------------------------------------------------------
odpojit
rm -rf --one-file-system "$pracovny"
mkdir -p "$pracovny/horna" "$pracovny/praca" "$k"
k=$(realpath "$k")
: > "$suhrn"
trap upratat EXIT
trap 'exit 130' INT TERM
riadok "### Skúška grafiky – Weston bez obrazovky, Mesa llvmpipe (softvérovo)"
mount -t overlay overlay -o "lowerdir=$koren,upperdir=$pracovny/horna,workdir=$pracovny/praca" "$k"
mount -t proc proc "$k/proc"
mount --rbind /sys "$k/sys"; mount --make-rslave "$k/sys"
mount --rbind /dev "$k/dev"; mount --make-rslave "$k/dev"
mkdir -p "$k$beh"
mount -t tmpfs -o mode=0700,uid=1000,gid=1000,size=64m tmpfs "$k$beh"
cat /etc/resolv.conf > "$k/etc/resolv.conf"     # zostav.sh ho z obrazu vymazal; len v prekrytí

ako_root() { chroot "$k" /usr/bin/env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin HOME=/root LANG=C.UTF-8 \
  DEBIAN_FRONTEND=noninteractive "$@"; }

# knižnice OpenGL v obraze (pred skúšobnými balíkmi): GDK s kontextom OpenGL (nie ES) ich načíta cez libepoxy
gl_v_obraze=""
for s in libOpenGL.so.0 libGL.so.1; do
  for f in "$koren"/usr/lib/*-linux-gnu/"$s"; do
    if [ -e "$f" ]; then gl_v_obraze="$gl_v_obraze $s"; fi
  done
done
log "knižnice OpenGL v obraze:${gl_v_obraze:- žiadne}"

# --- skúšobné balíky (len horná vrstva prekrytia) ---------------------------------------------------------------
log "zoznamy APT: $(cat "$k/etc/apt/sources.list" "$k"/etc/apt/sources.list.d/* 2>/dev/null | grep -v '^#' | tr '\n' ' ')"
[ -x "$k/usr/bin/apt-get" ] || { zle "v koreni chýba apt-get – skúšobné balíky sa nedajú doinštalovať"; exit 1; }
mkdir -p "$k/var/lib/apt/lists/partial"
pred=$(ako_root dpkg-query -W -f='${Package}\n' | wc -l)
ok=""
for pokus in 1 2 3; do
  if ako_root apt-get -o Acquire::Retries=5 update -qq && \
     ako_root apt-get -o Acquire::Retries=5 install -y -qq --no-install-recommends $skusobne >&2; then
    ok=1; break
  fi
  log "APT: pokus $pokus zlyhal, čakám…"; sleep $((pokus * 15))
done
[ -n "$ok" ] || { zle "skúšobné balíky sa nepodarilo nainštalovať ($skusobne)"; exit 1; }
po=$(ako_root dpkg-query -W -f='${Package}\n' | wc -l)
install -d -m 0755 "$k/opt/skuska"
install -m 0644 "$tu/skuska_gtk_gl.py" "$k/opt/skuska/skuska_gtk_gl.py"
install -m 0755 "$tu/skuska_hybrid.sh" "$k/opt/skuska/skuska_hybrid.sh"

# --- používateľ aplikacia: číselné skupiny z obrazu (video, render, input, audio) -------------------------------
skupiny=$(awk -F: '$1=="video"||$1=="render"||$1=="input"||$1=="audio"{printf "%s%s", s, $3; s=","}' "$k/etc/group")
prostredie="PATH=/usr/bin:/bin HOME=/home/aplikacia LANG=C.UTF-8 XDG_RUNTIME_DIR=$beh WAYLAND_DISPLAY=wayland-1
  LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe NO_AT_BRIDGE=1 GSETTINGS_BACKEND=memory GDK_BACKEND=wayland"
log "používateľ aplikacia: uid 1000, skupiny $skupiny"
# shellcheck disable=SC2086  # $prostredie a $@ sa majú rozdeliť na slová
ako_aplikacia() { chroot --userspec=1000:1000 --groups="$skupiny" "$k" /usr/bin/env -i $prostredie "$@"; }

# --- Weston bez obrazovky ---------------------------------------------------------------------------------------
verzia=$(ako_aplikacia weston --version 2>&1 | head -n1 || true)
pomoc=$(ako_aplikacia weston --help 2>&1 || true)
log "$verzia"
echo "$pomoc" | grep -E -- '--(backend|renderer|use-gl|use-pixman|shell|socket|no-config|idle-time|width|height)' >&2 || true
hlavna=$(echo "$verzia" | sed -n 's/^weston \([0-9][0-9]*\)\..*/\1/p')
if [ "${hlavna:-0}" -ge 12 ]; then zadna="headless"; shell="kiosk"; else zadna="headless-backend.so"; shell="kiosk-shell.so"; fi
volby="--backend=$zadna --shell=$shell --socket=wayland-1 --width=1280 --height=720"
case "$pomoc" in *--idle-time*) volby="$volby --idle-time=0";; esac
case "$pomoc" in *--no-config*) volby="$volby --no-config";; esac
case "$pomoc" in
  *--renderer*) gl_volba="--renderer=gl"; pixman_volba="--renderer=pixman";;
  *--use-gl*) gl_volba="--use-gl"; pixman_volba="--use-pixman";;
  *) gl_volba=""; pixman_volba="";;
esac

spusti_weston() {   # $1 = voľba vykresľovača; nastaví weston_pid, kód 0 = beží a soket je pripravený
  rm -f "$k$beh/wayland-1" "$k$beh/wayland-1.lock" "$k$beh/weston.log"
  log "weston $volby $1"
  # shellcheck disable=SC2086
  chroot --userspec=1000:1000 --groups="$skupiny" "$k" /usr/bin/env -i $prostredie \
    weston $volby $1 --log="$beh/weston.log" > "$pracovny/weston-$2.out" 2>&1 &
  weston_pid=$!
  i=0
  while [ $i -lt 40 ]; do
    if ! kill -0 "$weston_pid" 2>/dev/null; then wait "$weston_pid" || true; weston_pid=""; return 1; fi
    if [ -S "$k$beh/wayland-1" ] && grep -q "kiosk" "$k$beh/weston.log" 2>/dev/null; then sleep 1; return 0; fi
    sleep 0.5; i=$((i + 1))
  done
  return 1
}

vykreslovac_westonu=""
if spusti_weston "$gl_volba" gl; then
  vykreslovac_westonu="gl – $(sed -n 's/.*GL renderer: *//p' "$k$beh/weston.log" | head -n1)"
else
  log "Weston s vykresľovačom GL nenabehol:"; cat "$k$beh/weston.log" "$pracovny/weston-gl.out" >&2 2>/dev/null || true
  if [ -n "$weston_pid" ]; then kill "$weston_pid" 2>/dev/null || true; wait "$weston_pid" 2>/dev/null || true; fi
  weston_pid=""
  if [ -n "$pixman_volba" ] && spusti_weston "$pixman_volba" pixman; then
    vykreslovac_westonu="pixman (GL nenabehol – pozri záznam)"
  fi
fi
if [ -z "$weston_pid" ]; then
  cat "$k$beh/weston.log" "$pracovny"/weston-*.out >&2 2>/dev/null || true
  zle "Weston bez obrazovky nenabehol ($verzia, $volby)"
  exit 1
fi
log "Weston beží (pid $weston_pid), vykresľovač $vykreslovac_westonu"
grep -E "Loading module|renderer|GL version|GL renderer|Output|kiosk" "$k$beh/weston.log" >&2 || true

# --- klient EGL/GLES2 -------------------------------------------------------------------------------------------
renderer_egl="?"
verzia_egl="?"
if ako_aplikacia eglinfo > "$pracovny/eglinfo.out" 2>&1 || [ -s "$pracovny/eglinfo.out" ]; then
  # časť „Wayland platform“: reťazce kontextu OpenGL ES
  renderer_egl=$(awk '/^Wayland platform/{w=1;next} /platform:?$/{w=0} w&&/OpenGL ES profile renderer:/{sub(/.*renderer: */,"");print;exit}' "$pracovny/eglinfo.out")
  verzia_egl=$(awk '/^Wayland platform/{w=1;next} /platform:?$/{w=0} w&&/OpenGL ES profile version:/{sub(/.*version: */,"");print;exit}' "$pracovny/eglinfo.out")
  grep -E "platform|renderer|version string|client APIs" "$pracovny/eglinfo.out" >&2 || true
fi
if [ -x "$k/usr/bin/weston-simple-egl" ]; then klient="weston-simple-egl"; else klient="es2gears_wayland"; fi
log "klient EGL: $klient (balík $(ako_root dpkg-query -S "/usr/bin/$klient" 2>/dev/null | cut -d: -f1 || echo '?'))"
kod=0
# shellcheck disable=SC2086
timeout -s INT -k 5 12 chroot --userspec=1000:1000 --groups="$skupiny" "$k" /usr/bin/env -i $prostredie \
  stdbuf -oL -eL "$klient" > "$pracovny/egl.out" 2>&1 || kod=$?
cat "$pracovny/egl.out" >&2
meranie=$(grep -E "frames in" "$pracovny/egl.out" | tail -n1 || true)
if [ "$kod" -eq 124 ] && [ -n "$meranie" ]; then
  dobre "klient EGL/GLES2 ($klient) kreslil 12 s: $meranie; vykresľovač ${renderer_egl:-?}, ${verzia_egl:-?}"
else
  zle "klient EGL/GLES2 ($klient): kód $kod, meranie snímok ${meranie:-žiadne}; vykresľovač ${renderer_egl:-?}"
fi

# --- GTK 3 + GL (GtkGLArea) -------------------------------------------------------------------------------------
skuska_gtk() {   # $1 = popis, $2 = súbor záznamu, ďalšie = premenné prostredia / voľby
  popis=$1; zaznam="$pracovny/$2"; shift 2
  kod=0
  # shellcheck disable=SC2086
  timeout -k 5 40 chroot --userspec=1000:1000 --groups="$skupiny" "$k" /usr/bin/env -i $prostredie "$@" \
    > "$zaznam" 2>&1 || kod=$?
  cat "$zaznam" >&2
  verzia_gl=$(sed -n 's/^GL_VERSION: //p' "$zaznam" | head -n1)
  renderer_gl=$(sed -n 's/^GL_RENDERER: //p' "$zaznam" | head -n1)
  snimky=$(sed -n 's/^snímky: //p' "$zaznam" | head -n1)
  # knižnice grafiky, ktoré proces načítal, musia byť v obraze (nie len v skúšobných balíkoch prekrytia)
  cudzie=""; pocet=0
  for cesta in $(sed -n 's/^knižnica: //p' "$zaznam"); do
    pocet=$((pocet + 1))
    if [ ! -e "$koren$cesta" ]; then cudzie="$cudzie $(basename "$cesta")"; fi
  done
  if [ "$kod" -eq 0 ] && grep -q "^VÝSLEDOK: OK" "$zaznam" && [ -z "$cudzie" ] && [ "$pocet" -gt 0 ]; then
    dobre "$popis: ${verzia_gl:-?}, vykresľovač ${renderer_gl:-?}; snímky ${snimky:-?}, farba overená; $pocet knižníc grafiky – všetky z obrazu"
  else
    vysledok=$(sed -n 's/^VÝSLEDOK: //p' "$zaznam" | head -n1)
    [ -n "$vysledok" ] || vysledok="bez výsledku – $(grep -v '^knižnica: ' "$zaznam" | tail -n1)"
    zle "$popis: kód $kod, ${vysledok}${cudzie:+; knižnice mimo obrazu (len skúšobné balíky):$cudzie}; ${verzia_gl:-?}, ${renderer_gl:-?}"
  fi
}
skuska_gtk "GTK 3 + GL (GtkGLArea na Waylande, kontext podľa GDK ako v aplikáciách Flutter)" gtk-gl.out \
  python3 /opt/skuska/skuska_gtk_gl.py --snimky 120 --cas 25
skuska_gtk "GTK 3 + OpenGL ES (GDK_GL=gles)" gtk-gles.out \
  GDK_GL=gles python3 /opt/skuska/skuska_gtk_gl.py --es --snimky 120 --cas 25

# --- Weston prežil všetkých klientov? ---------------------------------------------------------------------------
if kill -0 "$weston_pid" 2>/dev/null; then
  kill "$weston_pid"; kod=0; wait "$weston_pid" || kod=$?; weston_pid=""
  riadok_weston="- ✅ Weston bez obrazovky ($verzia; $volby; vykresľovač $vykreslovac_westonu) bežal po celý čas, skončil kódom $kod"
else
  wait "$weston_pid" 2>/dev/null || true; weston_pid=""
  cat "$k$beh/weston.log" >&2 || true
  chyby=$((chyby + 1))
  riadok_weston="- ❌ Weston bez obrazovky ($verzia) počas skúšky skončil – pozri záznam"
fi
# riadok Westonu patrí v správe na začiatok (hneď pod nadpis)
{ head -n1 "$suhrn"; echo "$riadok_weston"; tail -n +2 "$suhrn"; } > "$suhrn.novy" && mv "$suhrn.novy" "$suhrn"
riadok "- ℹ️ knižnice OpenGL (nie ES) v obraze:${gl_v_obraze:- žiadne}; skúšobné balíky len v prekrytí: $skusobne" \
  "(+$((po - pred)) balíkov, $(du -sh "$pracovny/horna" | cut -f1)); obraz squashfs ich neobsahuje"
riadok "- ℹ️ trvanie skúšky $(( $(date +%s) - zaciatok )) s"
[ "$chyby" -eq 0 ] || exit 1
