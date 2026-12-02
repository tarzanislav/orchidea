#!/bin/sh
# Hybridný obraz – skúška VNÚTRI hybridu (vlákno F, F3). Spúšťa ju spúšťač hybridu v správcovi systému (KLÍČ):
#   klic --hybrid --obraz … -- /bin/sh /opt/skuska/skuska_hybrid.sh <fáza>
# Beží ako používateľ aplikacia v zlúčenom koreni a overí: izoláciu (R402), blokovanie hlásení pádov a preklad
# ostatných mien (R404), súkromie (R405), D-Bus a zväzok kľúčov, domov z dátového obrazu (R406), na koniec
# kreslenie GTK 3 + GL cez Weston (ako aplikácie Flutter). Fázy: bez-dat · zapis (1. beh s dátovým obrazom) ·
# citaj (2. beh – domov a zväzok kľúčov prežili) · klavesnica (F4 – uinput) · electron <program> (F6 – IPTVnator
# z doplnku: knižnice, sandbox Chromia, okno, pamäť) · klik (F7 b – Weston DRM, myš a klávesnica do okna GTK) ·
# lyra, lyra-debian (R426 – knižnica prehrávača).
# Kód 0 = všetko v poriadku.
faza=${1:-bez-dat}
chyby=0
dobre() { echo "OK: $*"; }
zle() { echo "CHYBA: $*"; chyby=$((chyby + 1)); }

# --- F4: klávesnica uinput (ovládač TV cez CEC) – `klic --hybrid --klavesnica` posiela šípku dole --------------
# R423 (fáza fyzicka): v /dev hybridu len virtuálne zariadenie; kláves príde zo skúšobnej klávesnice zapojenej až
# za behu – preposiela ho KLÍČ (výhradné čítanie fyzického zariadenia a zápis do virtuálneho)
if [ "$faza" = klavesnica ] || [ "$faza" = fyzicka ]; then
  if [ "$faza" = fyzicka ]; then
    uzly=$(ls /dev/input 2> /dev/null | grep -c '^event')
    if [ "$uzly" -eq 1 ]; then dobre "v /dev hybridu je len virtuálne vstupné zariadenie (R423)"
    else zle "v /dev hybridu je $uzly vstupných zariadení: $(ls /dev/input | tr '\n' ' ')"; fi
  fi
  e=$(awk '/^N: Name=/ { n = ($0 ~ /ORCHIDEA ovladac TV/) } /^H: Handlers=/ && n { for (i = 1; i <= NF; i++) if ($i ~ /^event/) print $i }' /proc/bus/input/devices | head -n 1)
  if [ -n "$e" ] && [ -c "/dev/input/$e" ]; then dobre "klávesnica ovládača TV v hybride: /dev/input/$e ($(ls -l "/dev/input/$e" | cut -d' ' -f1,3,4))"
  else zle "klávesnica ovládača TV v hybride chýba ($e)"; fi
  cislo=$(cat "/sys/class/input/$e/dev" 2> /dev/null)
  if grep -q '^E:ID_INPUT_KEYBOARD=1$' "/run/udev/data/c$cislo" 2> /dev/null; then dobre "databáza udev: $e je klávesnica"
  else zle "databáza udev pre $e ($cislo): $(tr '\n' ' ' < "/run/udev/data/c$cislo" 2> /dev/null)"; fi
  # evdev vráti celé udalosti (24 B na 64-bitovom jadre) – jedno čítanie s dostatočnou vyrovnávacou pamäťou
  if [ "$faza" = fyzicka ]; then
    if grep -q '^E:ID_INPUT_MOUSE=1$' "/run/udev/data/c$cislo" 2> /dev/null; then dobre "databáza udev: $e je aj myš"
    else zle "databáza udev: $e nie je myš"; fi
    bajtov=$(timeout 12 dd if="/dev/input/$e" bs=96 count=1 2> /dev/null | wc -c)
    if [ "$bajtov" -ge 16 ]; then dobre "kláves z klávesnice zapojenej za behu prišiel aplikácii (preposlal KLÍČ)"
    else zle "kláves z klávesnice zapojenej za behu neprišiel ($bajtov B)"; fi
  else
    bajtov=$(timeout 5 dd if="/dev/input/$e" bs=96 count=1 2> /dev/null | wc -c)
    if [ "$bajtov" -ge 16 ]; then dobre "kláves z ovládača TV prišiel aplikácii (uid 1000, skupina input)"
    else zle "kláves z ovládača TV neprišiel ($bajtov B)"; fi
  fi
  if [ "$chyby" -eq 0 ]; then echo "VÝSLEDOK: OK"; else echo "VÝSLEDOK: $chyby chýb"; fi
  [ "$chyby" -eq 0 ]
  exit
fi

# --- R426: knižnica prehrávača – `klic --hybrid --lyra <atrapa>`: všetky mená libmpv aj LIBMPV_LIBRARY_PATH vedú
# k jednému súboru (v procese jediná libmpv) s hodnotou atrapy 2.999; bez --lyra (lyra-debian) libmpv Debianu
if [ "$faza" = lyra ] || [ "$faza" = lyra-debian ] || [ "$faza" = sledovanie ]; then
  von=/tmp/aplikacia/lyra.txt
  python3 - > "$von" 2>&1 << 'PY'
import ctypes, os
def mapy():
    s = set()
    for r in open("/proc/self/maps"):
        p = r.split(None, 5)
        if len(p) == 6 and "libmpv" in p[5]:
            s.add((p[3], p[4], p[5].strip()))
    return s
nacitane = []
for meno in ["libmpv.so.2", "libmpv.so", "libmpv.so.1", os.environ.get("LIBMPV_LIBRARY_PATH", "")]:
    if not meno:
        continue
    try:
        ctypes.CDLL(meno)
        nacitane.append(meno)
    except OSError:
        print("nenacitane", meno)
f = ctypes.CDLL("libmpv.so.2").mpv_client_api_version
f.restype = ctypes.c_ulong
v = f()
# mapy až po prvom volaní – sledovanie (R427) otvorí skutočnú libmpv až pri ňom
m = mapy()
print("nacitane", " ".join(nacitane))
print("subory", len({(d, i) for d, i, _ in m}), " ".join(sorted({c for _, _, c in m})))
print("api", "%d.%d" % (v >> 16, v & 0xffff))
print("env", os.environ.get("LIBMPV_LIBRARY_PATH", "-"))
PY
  cat "$von"
  api=$(sed -n 's/^api //p' "$von")
  if [ "$faza" = lyra ]; then
    if [ "$(sed -n 's/^nacitane //p' "$von")" = "libmpv.so.2 libmpv.so libmpv.so.1 /usr/lib/aarch64-linux-gnu/libmpv.so.2" ]; then
      dobre "libmpv.so.2, libmpv.so, libmpv.so.1 aj LIBMPV_LIBRARY_PATH sa načítali"
    else zle "načítanie mien libmpv: $(tr '\n' ' ' < "$von")"; fi
    if [ "$(sed -n 's/^subory \([0-9]*\).*/\1/p' "$von")" = 1 ]; then dobre "v procese jediná libmpv: $(sed -n 's/^subory 1 //p' "$von")"
    else zle "v procese viac knižníc libmpv: $(sed -n 's/^subory //p' "$von")"; fi
    if [ "$api" = 2.999 ]; then dobre "mpv_client_api_version = 2.999 – knižnica LÝRA (atrapa), nie Debian"
    else zle "mpv_client_api_version = $api – nie je to atrapa LÝRA"; fi
  elif [ "$faza" = sledovanie ]; then
    # R427: sledovanie (atrapa) prepošle volanie skutočnej libmpv Debianu z lyra-debian/ – v procese 2 súbory
    if [ -n "$api" ] && [ "$api" != 2.999 ] && [ "$api" != 0.0 ]; then dobre "cez sledovanie odpovedá skutočná libmpv Debianu (API $api)"
    else zle "sledovanie: API $api – volanie neprišlo skutočnej libmpv"; fi
    if [ "$(sed -n 's/^subory \([0-9]*\).*/\1/p' "$von")" = 2 ] && grep -q 'lyra-debian/libmpv.so.2' "$von"; then
      dobre "v procese sledovanie a skutočná libmpv: $(sed -n 's/^subory 2 //p' "$von")"
    else zle "sledovanie – súbory libmpv v procese: $(sed -n 's/^subory //p' "$von")"; fi
    if [ -n "${LYRA_SLEDOVANIE_KNIZNICA:-}" ] && [ -s "${LYRA_SLEDOVANIE_ZAZNAM:-/nie}" ]; then
      dobre "záznam sledovania v hybride: $(head -n 1 "$LYRA_SLEDOVANIE_ZAZNAM")"
    else zle "záznam sledovania chýba (LYRA_SLEDOVANIE_KNIZNICA='${LYRA_SLEDOVANIE_KNIZNICA:-}', LYRA_SLEDOVANIE_ZAZNAM='${LYRA_SLEDOVANIE_ZAZNAM:-}')"; fi
  else
    if [ -n "$api" ] && [ "$api" != 2.999 ]; then dobre "bez --lyra: libmpv Debianu (API $api), LIBMPV_LIBRARY_PATH $(sed -n 's/^env //p' "$von")"
    else zle "bez --lyra: $(tr '\n' ' ' < "$von")"; fi
  fi
  if [ "$chyby" -eq 0 ]; then echo "VÝSLEDOK: OK"; else echo "VÝSLEDOK: $chyby chýb"; fi
  [ "$chyby" -eq 0 ]
  exit
fi

# --- R426 so skutočnou knižnicou LÝRA (lyra-mpv): načíta sa v Debiane 13 (glibc 2.41), jediná libmpv v procese,
# API; vytvorenie a zrušenie klienta len ako informácia (správanie knižnice stráži zostavenie.yml)
if [ "$faza" = lyra-skutocna ]; then
  von=/tmp/aplikacia/lyra-skutocna.txt
  python3 - > "$von" 2>&1 << 'PY'
import ctypes
k = ctypes.CDLL("libmpv.so.2")
k.mpv_client_api_version.restype = ctypes.c_ulong
v = k.mpv_client_api_version()
print("api", "%d.%d" % (v >> 16, v & 0xffff))
s = set()
for r in open("/proc/self/maps"):
    p = r.split(None, 5)
    if len(p) == 6 and "libmpv" in p[5]:
        s.add((p[3], p[4]))
print("subory", len(s))
try:
    k.mpv_create.restype = ctypes.c_void_p
    h = k.mpv_create()
    k.mpv_initialize.argtypes = [ctypes.c_void_p]
    r = k.mpv_initialize(h) if h else None
    k.mpv_terminate_destroy.argtypes = [ctypes.c_void_p]
    if h:
        k.mpv_terminate_destroy(h)
    print("klient", "mpv_create %s, mpv_initialize %s, mpv_terminate_destroy ok" % ("ok" if h else "NULL", r))
except Exception as e:
    print("klient", "výnimka %s" % e)
PY
  cat "$von"
  api=$(sed -n 's/^api //p' "$von")
  if [ -n "$api" ]; then dobre "skutočná knižnica LÝRA sa načítala, API $api"; else zle "knižnica LÝRA sa nenačítala: $(tr '\n' ' ' < "$von")"; fi
  if [ "$(sed -n 's/^subory //p' "$von")" = 1 ]; then dobre "v procese jediná libmpv (LÝRA)"
  else zle "v procese $(sed -n 's/^subory //p' "$von") knižníc libmpv"; fi
  echo "INFO: $(sed -n 's/^klient //p' "$von")"
  if [ "$chyby" -eq 0 ]; then echo "VÝSLEDOK: OK"; else echo "VÝSLEDOK: $chyby chýb"; fi
  [ "$chyby" -eq 0 ]
  exit
fi

# --- F7 (b): Weston DRM (virtuálna obrazovka vkms) – klik myšou a písmená do okna GTK s textovým poľom ----------
# `klic --hybrid --mys` 5 s po štarte posunie myš do stredu, klikne, napíše „ab“ + Enter, potom klikne každé 2 s
if [ "$faza" = klik ]; then
  von=/tmp/aplikacia/gtk-klik.txt
  python3 -I - > "$von" 2> /tmp/aplikacia/gtk-klik.err << 'PY' &
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, GLib
def zapis(t):
    print(t, flush=True)
from gi.repository import Gdk
okno = Gtk.Window()
okno.set_default_size(800, 600)
okno.add_events(Gdk.EventMask.BUTTON_PRESS_MASK | Gdk.EventMask.POINTER_MOTION_MASK | Gdk.EventMask.ENTER_NOTIFY_MASK)
pohyb = [0]
def pohyb_mysi(w, u):
    pohyb[0] += 1
    if pohyb[0] == 1:
        zapis("pohyb %d %d" % (u.x, u.y))
    return False
okno.connect("motion-notify-event", pohyb_mysi)
okno.connect("enter-notify-event", lambda *a: (zapis("vstup"), False)[1])
okno.connect("button-press-event", lambda w, u: (zapis("klik %d %d" % (u.x, u.y)), False)[1])
pole = Gtk.Entry()
pole.connect("button-press-event", lambda *a: (zapis("klik"), False)[1])
pole.connect("changed", lambda p: zapis("text:" + p.get_text()))
pole.connect("activate", lambda p: zapis("enter"))
okno.add(pole)
okno.connect("destroy", Gtk.main_quit)
okno.show_all()
zapis("okno")
GLib.timeout_add_seconds(30, Gtk.main_quit)
Gtk.main()
PY
  g=$!
  i=0
  while [ $i -lt 60 ] && ! grep -q '^enter$' "$von"; do sleep 0.5; i=$((i + 1)); done
  if grep -q '^okno$' "$von"; then dobre "okno GTK s textovým poľom vo Westone (DRM)"; else zle "okno GTK sa neotvorilo: $(tail -n 3 /tmp/aplikacia/gtk-klik.err | tr '\n' ' ')"; fi
  if grep -q '^klik' "$von"; then dobre "klik myšou prišiel do okna GTK ($(grep '^klik' "$von" | head -n1))"
  else zle "klik myšou neprišiel ($(grep -E '^(vstup|pohyb)' "$von" | tr '\n' ' ')); Weston: $(grep -iE 'input device|tagged|pointer' /run/user/1000/weston.log | sed 's/^\[[^]]*\] //' | head -n 6 | tr '\n' ' ' | cut -c1-400)"; fi
  if grep -q '^text:ab$' "$von" && grep -q '^enter$' "$von"; then dobre "písmená a Enter prišli do textového poľa"
  else zle "písmená neprišli: $(tr '\n' ' ' < "$von")"; fi
  sleep 12 # ďalšie kliky
  # R424: písanie číslicami ovládača (skúška --sms): po „ab“ pribudne „Ad@“ (Shift, mazanie predošlého znaku)
  if [ -n "${SKUSKA_SMS:-}" ]; then
    if [ "$(grep '^text:' "$von" | tail -n 1)" = "text:abAd@" ]; then dobre "písanie číslicami ovládača: abAd@ v textovom poli (R424)"
    else zle "písanie číslicami ovládača: $(grep '^text:' "$von" | tail -n 4 | tr '\n' ' ')"; fi
  fi
  w=""
  for p in /proc/[0-9]*; do [ "$(cat "$p/comm" 2> /dev/null)" = weston ] && w=1; done
  if [ -n "$w" ]; then dobre "Weston po $(grep -c '^klik' "$von") klikoch beží"
  else zle "Weston po klikoch nebeží: $(tail -n 5 /run/user/1000/weston.log | tr '\n' ' ')"; fi
  echo "INFO: Weston: $(grep -iE 'GL renderer|pixman|cursor|drm-device|Output .* enabled' /run/user/1000/weston.log | head -n 4 | sed 's/^\[[^]]*\] //' | tr '\n' ' ' | cut -c1-300)"
  # F7 (d): ponúka Weston rozhrania pre klávesnicu na obrazovke? GTK 3 a Flutter používajú text-input v3
  if command -v wayland-info > /dev/null; then
    wayland-info > /tmp/aplikacia/wayland-info.txt 2>&1
    echo "INFO: Weston – rozhrania: $(grep -c 'interface:' /tmp/aplikacia/wayland-info.txt); na písanie: $(grep -oE "(text_input|input_method|virtual_keyboard)[a-z_]*v[0-9]+" /tmp/aplikacia/wayland-info.txt | sort -u | tr '\n' ' ')$(grep -q 'interface:' /tmp/aplikacia/wayland-info.txt || head -n 2 /tmp/aplikacia/wayland-info.txt | tr '\n' ' ')"
  fi
  kill "$g" 2> /dev/null
  wait "$g" 2> /dev/null
  if [ "$chyby" -eq 0 ]; then echo "VÝSLEDOK: OK"; else echo "VÝSLEDOK: $chyby chýb"; fi
  [ "$chyby" -eq 0 ]
  exit
fi

# --- F6: IPTVnator (Electron 43 – Chromium) zo súkromného doplnku ---------------------------------------------
if [ "$faza" = electron ]; then
  program=${2:?program}
  if [ -x "$program" ]; then dobre "program z doplnku je v hybride (vrstva dátového obrazu, R419)"
  else zle "program z doplnku chýba: $program"; fi
  chyba=$(ldd "$program" 2>&1 | awk '/not found/ { print $1 }' | tr '\n' ' ')
  if [ -z "$chyba" ]; then dobre "všetky knižnice programu sú v obraze (ldd)"; else zle "chýbajú knižnice: $chyba"; fi
  if unshare -Ur true 2> /dev/null; then dobre "nový menný priestor používateľa (sandbox Chromia, R418)"
  else zle "menný priestor používateľa: $(unshare -Ur true 2>&1)"; fi
  log=/tmp/aplikacia/electron.log
  zac=$(date +%s)
  # nástroje vývojára Chromia na porte 9222 len na skúšku v CI (na krabičke nikdy)
  "$program" --ozone-platform=wayland --remote-debugging-port=9222 --enable-logging=stderr > "$log" 2>&1 &
  e=$!
  okno=$(python3 -I - << 'PY'
import json, time, urllib.request
koniec = time.time() + 120
while time.time() < koniec:
    try:
        with urllib.request.urlopen("http://127.0.0.1:9222/json/list", timeout=2) as o:
            stranky = [s for s in json.load(o) if s.get("type") == "page"]
        if stranky and stranky[0].get("title"):
            with urllib.request.urlopen("http://127.0.0.1:9222/json/version", timeout=2) as o:
                v = json.load(o)
            s = stranky[0]
            print(f"{s['title']} | {s.get('url', '').split('#')[0][-60:]} | {v.get('Browser', '?')}")
            break
    except Exception:
        pass
    time.sleep(1)
PY
)
  if [ -n "$okno" ] && kill -0 "$e" 2> /dev/null; then
    dobre "okno aplikácie za $(( $(date +%s) - zac )) s: ${okno%% | *} (Wayland, Weston kiosk)"
    echo "INFO: stránka a prehliadač: ${okno#* | }"
  else
    zle "okno aplikácie sa neobjavilo do 120 s (proces $(kill -0 "$e" 2> /dev/null && echo beží || echo skončil))"
  fi
  sleep 15
  # procesy Chromia: vykresľovač v sandboxe mennými priestormi je vo vnorenom priestore PID (NSpid s 2 číslami –
  # status je čitateľný aj pri procesoch bez výpisu pamäte, ktoré sandbox Chromia nastavuje)
  vykreslovace=0; v_sandboxe=0; pss=0
  for p in /proc/[0-9]*; do
    c=$(tr '\0' ' ' < "$p/cmdline" 2> /dev/null) || continue
    case "$c" in "$program"*) ;; *) continue;; esac
    k=$(awk '/^Pss:/ { print $2 }' "$p/smaps_rollup" 2> /dev/null)
    pss=$((pss + ${k:-0}))
    case "$c" in *--type=renderer*)
      vykreslovace=$((vykreslovace + 1))
      if awk '/^NSpid:/ && NF > 2 { n = 1 } END { exit !n }' "$p/status" 2> /dev/null; then v_sandboxe=$((v_sandboxe + 1)); fi;;
    esac
  done
  if [ "$vykreslovace" -ge 1 ] && [ "$v_sandboxe" -eq "$vykreslovace" ]; then
    dobre "sandbox Chromia: $v_sandboxe z $vykreslovace vykresľovačov vo vlastných menných priestoroch"
  else zle "sandbox Chromia: v sandboxe $v_sandboxe z $vykreslovace vykresľovačov"; fi
  if grep -qiE 'no usable sandbox|sandbox.*(fail|error)' "$log"; then zle "sandbox v zázname: $(grep -iE 'sandbox' "$log" | head -n 2 | tr '\n' ' ')"; fi
  echo "INFO: pamäť procesov aplikácie po 15 s: súčet PSS $((pss / 1024)) MB (len procesy, ktoré sa dajú čítať)"
  grep -iE 'gpu|egl|gl_|vaapi|wayland' "$log" | grep -viE 'debugger' | head -n 4 | sed 's/^/INFO: záznam: /' | cut -c1-200
  kill "$e" 2> /dev/null
  i=0; while kill -0 "$e" 2> /dev/null && [ $i -lt 20 ]; do sleep 0.5; i=$((i + 1)); done
  if kill -0 "$e" 2> /dev/null; then zle "aplikácia neskončila do 10 s po SIGTERM"; kill -9 "$e"; else dobre "aplikácia skončila po SIGTERM"; fi
  if [ "$chyby" -eq 0 ]; then echo "VÝSLEDOK: OK"; else echo "VÝSLEDOK: $chyby chýb"; fi
  [ "$chyby" -eq 0 ]
  exit
fi

# --- izolácia (R402) --------------------------------------------------------------------------------------------
if [ "$(id -u)" = 1000 ] && [ "$(id -g)" = 1000 ]; then dobre "používateľ: $(id)"; else zle "používateľ: $(id)"; fi
if grep -q '^NoNewPrivs:[[:space:]]*1' /proc/self/status; then dobre "no_new_privs"; else zle "no_new_privs chýba"; fi
if grep -q '^CapEff:[[:space:]]*0*$' /proc/self/status; then dobre "žiadne schopnosti roota (CapEff 0)"
else zle "$(grep CapEff /proc/self/status)"; fi
if grep -q '^Uid:[[:space:]]*1000' /proc/1/status; then dobre "proces 1 hybridu (relácia) beží ako uid 1000"
else zle "proces 1 hybridu: $(grep Uid /proc/1/status)"; fi
pocet=$(ls -d /proc/[0-9]* | wc -l)
if [ "$pocet" -lt 30 ]; then dobre "vlastný priestor PID: $pocet procesov"; else zle "vidno $pocet procesov"; fi
meno=$(cat /proc/sys/kernel/hostname)
if [ "$meno" = orchidea ]; then dobre "meno zariadenia v hybride: orchidea"; else zle "meno $meno"; fi
zariadenia=$(ls /dev | tr '\n' ' ')
zakazane=$(ls /dev | grep -E '^(mmcblk|sd[a-z]|loop|nvme|vd[a-z]|nbd|uinput|mem$|kmem$|kmsg$|port$|cec|watchdog|i2c)' | tr '\n' ' ')
if [ -z "$zakazane" ]; then dobre "/dev bez úložísk a systémových zariadení: $zariadenia"; else zle "v /dev: $zakazane"; fi
if echo x > /dev/null; then dobre "/dev/null"; else zle "/dev/null"; fi
if touch /skuska-korena 2>/dev/null; then zle "koreň je pre aplikáciu zapisovateľný"; else dobre "koreň je pre aplikáciu len na čítanie"; fi
if grep -q ' /sys sysfs ro' /proc/self/mounts; then dobre "/sys len na čítanie"; else zle "/sys: $(grep ' /sys ' /proc/self/mounts)"; fi
if awk '$2 == "/" { print $4 }' /proc/self/mounts | grep -q nosuid; then dobre "koreň nosuid, nodev"; else zle "koreň bez nosuid"; fi
if [ "$(pwd)" = /tmp/aplikacia ]; then dobre "aktuálny priečinok /tmp/aplikacia (tmpfs)"; else zle "aktuálny priečinok $(pwd)"; fi
# R418: koreň presunutý na „/“ (nie chroot) – nový menný priestor používateľa ide (sandbox Chromia/Electronu)
if unshare -Ur true 2> /dev/null; then dobre "nový menný priestor používateľa je možný (R418)"
else zle "nový menný priestor používateľa: $(unshare -Ur true 2>&1)"; fi

# databáza udev pre libinput (F4): každý zapísaný vstup má ID_INPUT a je čitateľný pre aplikáciu
udev=0
for f in /run/udev/data/c13:*; do
  [ -e "$f" ] || continue
  udev=$((udev + 1))
  if ! grep -q '^E:ID_INPUT=1$' "$f"; then zle "databáza udev $f bez ID_INPUT"; fi
done
dobre "databáza udev pre Weston: $udev vstupov ($(ls /dev/input 2> /dev/null | tr '\n' ' '))"

# --- nič von (R404) ---------------------------------------------------------------------------------------------
if [ "$(grep -c '^nameserver' /etc/resolv.conf)" = 1 ] && grep -q '^nameserver 127.0.0.1$' /etc/resolv.conf; then
  dobre "resolv.conf → 127.0.0.1"
else zle "resolv.conf: $(tr '\n' ' ' < /etc/resolv.conf)"; fi
for d in o4511.ingest.de.sentry.io sentry.io browser.sentry-cdn.com; do
  if getent hosts "$d" > /dev/null 2>&1; then zle "doména hlásení pádov $d sa preložila"; else dobre "zablokované: $d"; fi
done
if getent hosts deb.debian.org > /dev/null 2>&1; then dobre "ostatné mená sa prekladajú (deb.debian.org)"
else zle "deb.debian.org sa nepreložila"; fi

# --- súkromie (R405) --------------------------------------------------------------------------------------------
mid=$(cat /etc/machine-id)
if echo "$mid" | grep -qE '^[0-9a-f]{32}$'; then dobre "machine-id náhodné ($mid)"; else zle "machine-id: $mid"; fi

# --- D-Bus, zväzok kľúčov, domov (R406) -------------------------------------------------------------------------
if command -v secret-tool > /dev/null; then
  case $faza in
    zapis|bez-dat)
      if printf 'tajne-%s' "$mid" | secret-tool store --label=orchidea-skuska orchidea skuska; then
        dobre "zväzok kľúčov: uložené"
      else zle "secret-tool store"; fi
      v=$(secret-tool lookup orchidea skuska)
      if [ "$v" = "tajne-$mid" ]; then dobre "zväzok kľúčov: prečítané"; else zle "secret-tool lookup: '$v'"; fi
      if [ "$faza" = zapis ]; then echo "tajne-$mid" > "$HOME/ocakavane"; fi
      ;;
    citaj)
      v=$(secret-tool lookup orchidea skuska)
      o=$(cat "$HOME/ocakavane" 2> /dev/null)
      if [ -n "$o" ] && [ "$v" = "$o" ]; then dobre "domov aj zväzok kľúčov prežili ďalší štart hybridu"
      else zle "po ďalšom štarte: zväzok '$v', domov '$o'"; fi
      ;;
  esac
else zle "chýba secret-tool (skúšobná vrstva)"; fi

# --- kreslenie: GTK 3 + GL cez Weston (cesta aplikácií Flutter) -------------------------------------------------
if [ -f /opt/skuska/skuska_gtk_gl.py ]; then
  if python3 /opt/skuska/skuska_gtk_gl.py --snimky 60 --cas 25 > /tmp/aplikacia/gtk.txt 2>&1 && grep -q '^VÝSLEDOK: OK' /tmp/aplikacia/gtk.txt; then
    dobre "GTK 3 + GL: $(grep -E '^(GL_VERSION|snímky):' /tmp/aplikacia/gtk.txt | tr '\n' ' ')"
  else zle "GTK 3 + GL: $(grep -v '^knižnica: ' /tmp/aplikacia/gtk.txt | tail -n 3 | tr '\n' ' ')"; fi
else zle "chýba /opt/skuska/skuska_gtk_gl.py (skúšobná vrstva)"; fi

if [ "$chyby" -eq 0 ]; then echo "VÝSLEDOK: OK"; else echo "VÝSLEDOK: $chyby chýb"; fi
[ "$chyby" -eq 0 ]
