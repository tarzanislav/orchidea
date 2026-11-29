#!/bin/sh
# Hybridný obraz – skúška VNÚTRI hybridu (vlákno F, F3). Spúšťa ju spúšťač hybridu v správcovi systému (KLÍČ):
#   klic --hybrid --obraz … -- /bin/sh /opt/skuska/skuska_hybrid.sh <fáza>
# Beží ako používateľ aplikacia v zlúčenom koreni a overí: izoláciu (R402), blokovanie hlásení pádov a preklad
# ostatných mien (R404), súkromie (R405), D-Bus a zväzok kľúčov, domov z dátového obrazu (R406), na koniec
# kreslenie GTK 3 + GL cez Weston (ako aplikácie Flutter). Fázy: bez-dat · zapis (1. beh s dátovým obrazom) ·
# citaj (2. beh – domov a zväzok kľúčov prežili) · klavesnica (F4 – uinput). Kód 0 = všetko v poriadku.
faza=${1:-bez-dat}
chyby=0
dobre() { echo "OK: $*"; }
zle() { echo "CHYBA: $*"; chyby=$((chyby + 1)); }

# --- F4: klávesnica uinput (ovládač TV cez CEC) – `klic --hybrid --klavesnica` posiela šípku dole --------------
if [ "$faza" = klavesnica ]; then
  e=$(awk '/^N: Name=/ { n = ($0 ~ /ORCHIDEA ovladac TV/) } /^H: Handlers=/ && n { for (i = 1; i <= NF; i++) if ($i ~ /^event/) print $i }' /proc/bus/input/devices | head -n 1)
  if [ -n "$e" ] && [ -c "/dev/input/$e" ]; then dobre "klávesnica ovládača TV v hybride: /dev/input/$e ($(ls -l "/dev/input/$e" | cut -d' ' -f1,3,4))"
  else zle "klávesnica ovládača TV v hybride chýba ($e)"; fi
  cislo=$(cat "/sys/class/input/$e/dev" 2> /dev/null)
  if grep -q '^E:ID_INPUT_KEYBOARD=1$' "/run/udev/data/c$cislo" 2> /dev/null; then dobre "databáza udev: $e je klávesnica"
  else zle "databáza udev pre $e ($cislo): $(tr '\n' ' ' < "/run/udev/data/c$cislo" 2> /dev/null)"; fi
  # evdev vráti celé udalosti (24 B na 64-bitovom jadre) – jedno čítanie s dostatočnou vyrovnávacou pamäťou
  bajtov=$(timeout 5 dd if="/dev/input/$e" bs=96 count=1 2> /dev/null | wc -c)
  if [ "$bajtov" -ge 16 ]; then dobre "kláves z ovládača TV prišiel aplikácii (uid 1000, skupina input)"
  else zle "kláves z ovládača TV neprišiel ($bajtov B)"; fi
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
