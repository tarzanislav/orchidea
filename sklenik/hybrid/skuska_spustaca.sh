#!/bin/sh
# Hybridný obraz – skúška spúšťača hybridu v správcovi systému (KLÍČ) v CI (vlákno F, F3, R400–R408).
# Spustí `klic --hybrid` nad obrazom squashfs zo zostav.sh a skúšobnou vrstvou zo skuska.sh (VRSTVA=…) a overí:
#   1. celý beh bez dátového obrazu – skuska_hybrid.sh vnútri (izolácia, DNS, súkromie, zväzok kľúčov, GTK + GL),
#   2. dátový obraz ext4: vytvorí ho spúšťač (R415), zápis a ďalší štart (domov a zväzok kľúčov prežijú),
#   3. koniec na žiadosť (SIGTERM aplikácii), 4. aplikácia ignoruje SIGTERM (po 5 s SIGKILL),
#   5. obsadený port 53 → hybrid sa nespustí (R404: bez sprostredkovateľa DNS nič),
#   6. klávesnica uinput (F4) a vstupy zapojené za behu (R423), 7. súkromné doplnky po balíkoch (R416, R419 – pridanie, bez zmeny, výmena;
#      R421 program=doplnok),
#   9. Weston DRM nad vkms + myš (F7 b), 8. IPTVnator (F6, R417) – oficiálny balík .deb ako súkromný doplnok: knižnice, sandbox Chromia (R418), okno,
# a po každom behu upratanie: žiadne pripojenia, zariadenia loop, cgroup, port 53 ani procesy hybridu.
# Použitie: sudo sh sklenik/hybrid/skuska_spustaca.sh <výstup zostav.sh> <program klic> <skúšobná vrstva> \
#            [<priečinok s balíkom IPTVnator> <cesta programu v balíku>]
#   → správa v Markdowne na štandardný výstup, záznamy behov na chybový výstup; chyba = kód 1.
set -eu
[ "$(id -u)" -eq 0 ] || { echo "skuska_spustaca.sh: treba root" >&2; exit 1; }
vystup=$(cd "${1:?výstupný priečinok}" && pwd)
klic=$(realpath "${2:?program klic}")
vrstva=$(realpath "${3:?skúšobná vrstva}")
iptv=${4:+$(realpath "$4")}
iptv_program=${5:-}
obraz="$vystup/hybrid-debian13-arm64.sqfs"
pracovny="$vystup/spustac"
rm -rf "$pracovny"
mkdir -p "$pracovny"
suhrn="$pracovny/suhrn.md"
: > "$suhrn"
chyby=0
[ -f "$obraz" ] || { echo "chýba $obraz" >&2; exit 1; }
[ -f "$vrstva/opt/skuska/skuska_hybrid.sh" ] || { echo "skúšobná vrstva bez skuska_hybrid.sh: $vrstva" >&2; exit 1; }

riadok() { echo "$*" >> "$suhrn"; }
dobre() { riadok "- ✅ $*"; }
zle() { chyby=$((chyby + 1)); riadok "- ❌ $*"; }

# beh <meno> <najdlhšie s> [argumenty klic --hybrid …] → $kod, $trvanie, záznam $pracovny/<meno>.txt
beh() {
  meno=$1; najdlhsie=$2; shift 2
  zaznam="$pracovny/$meno.txt"
  zac=$(date +%s)
  kod=0
  timeout -k 10 "$najdlhsie" "$klic" --hybrid --obraz "$obraz" --vrstva "$vrstva" --bez-obrazovky 1280x720 \
    --env LIBGL_ALWAYS_SOFTWARE=1 --env GALLIUM_DRIVER=llvmpipe "$@" > "$zaznam" 2>&1 || kod=$?
  trvanie=$(( $(date +%s) - zac ))
  { echo "::group::hybrid – $meno (kód $kod, $trvanie s)"; cat "$zaznam"; echo "::endgroup::"; } >&2
}

# upratane <meno> – po behu nesmie ostať nič (R407)
upratane() {
  zvysky=""
  if grep -q " /run/sklenik/hybrid" /proc/self/mountinfo; then zvysky="$zvysky pripojenia"; fi
  i=0   # AUTOCLEAR uvoľní zariadenie loop asynchrónne (jadro 5.17+) – chvíľu počkať
  while [ -n "$(losetup -j "$obraz")" ] && [ $i -lt 20 ]; do sleep 0.25; i=$((i + 1)); done
  if [ -n "$(losetup -j "$obraz")" ]; then zvysky="$zvysky loop($(losetup -j "$obraz" | cut -d: -f1))"; fi
  if [ -d /sys/fs/cgroup/orchidea-hybrid ]; then zvysky="$zvysky cgroup"; fi
  if ss -Hlun 'sport = :53' | grep -q '127\.0\.0\.1:53'; then zvysky="$zvysky port53"; fi
  for p in /proc/[0-9]*; do
    case "$(readlink "$p/root" 2>/dev/null)" in /run/sklenik/hybrid*) zvysky="$zvysky proces${p#/proc/}";; esac
    # R418: relácia má koreň presunutý na „/“ vo vlastnom priestore pripojení – proces hybridu poznať podľa
    # vnoreného priestoru PID (riadok NSpid s dvoma a viac číslami; behúň iné kontajnery nemá)
    if awk '/^NSpid:/ && NF > 2 { n = 1 } END { exit !n }' "$p/status" 2> /dev/null; then zvysky="$zvysky proces${p#/proc/}"; fi
  done
  if [ -d /run/sklenik/hybrid ]; then zvysky="$zvysky priečinok"; fi
  if [ -z "$zvysky" ]; then return 0; fi
  zle "$1: po behu ostalo:$zvysky"
  return 1
}

ma() { grep -q -- "$1" "$zaznam"; }

# --- 1. celý beh bez dátového obrazu ---------------------------------------------------------------------------
beh plny 240 --zaznam -- /bin/sh /opt/skuska/skuska_hybrid.sh bez-dat
if [ "$kod" -eq 0 ] && ma "^VÝSLEDOK: OK"; then
  dobre "celý beh ($trvanie s): $(grep -c '^OK: ' "$zaznam") kontrol vnútri hybridu v poriadku – izolácia, DNS, súkromie, zväzok kľúčov, GTK 3 + GL cez Weston"
else
  zle "celý beh: kód $kod; $(grep -E '^(CHYBA|VÝSLEDOK)' "$zaznam" | tr '\n' ' ')$(grep 'hybrid skončil' "$zaznam" | tail -n1)"
fi
grep -E '^OK: ' "$zaznam" | sed 's/^OK: /  - /' >> "$suhrn" || true
blok=$(grep -c 'zablokované (hlásenia pádov)' "$zaznam" || true)
if [ "$blok" -ge 3 ]; then dobre "sprostredkovateľ DNS zablokoval $blok otázok na hlásenia pádov; $(grep -o 'sprostredkovateľ DNS: .*' "$zaznam" | tail -n1)"
else zle "sprostredkovateľ DNS: zablokovaných otázok $blok"; fi
if ma "cgroup orchidea-hybrid: memory.high" && ma "pamäť hybridu: najviac"; then
  dobre "$(grep -o 'cgroup orchidea-hybrid: .*' "$zaznam"); $(grep -o 'pamäť hybridu: .*' "$zaznam" | tail -n1)"
else zle "cgroup a limit pamäti: $(grep -o 'POZOR: .*cgroup.*' "$zaznam" | head -n1)"; fi
grep -o -e 'koreň pripravený .*' -e 'vstupy pre Weston .*' "$zaznam" | sed 's/^/- ℹ️ /' >> "$suhrn" || true
upratane plny || true

# --- 2. dátový obraz: zápis a ďalší štart -----------------------------------------------------------------------
# R415: dátový obraz ešte nie je – vytvorí ho spúšťač (mke2fs z obrazu), druhý štart ho len pripojí
data="$pracovny/data.img"
rm -f "$data"
beh data-zapis 240 --data "$data" --data-mb 128 --zaznam -- /bin/sh /opt/skuska/skuska_hybrid.sh zapis
k1=$kod; v1=$(grep -c '^VÝSLEDOK: OK' "$zaznam" || true)
if ma "dátový obraz vytvorený za" && [ "$(stat -c %s "$data" 2> /dev/null)" = $((128 * 1024 * 1024)) ]; then
  dobre "dátový obraz vytvoril spúšťač: $(grep -o 'dátový obraz vytvorený za [0-9]* s' "$zaznam") (128 MiB, mke2fs z obrazu)"
else zle "vytvorenie dátového obrazu: $(grep -E 'dátový obraz|mke2fs|nespustil' "$zaznam" | tr '\n' ' ')"; fi
upratane data-zapis || true
beh data-citaj 240 --data "$data" --data-mb 128 --zaznam -- /bin/sh /opt/skuska/skuska_hybrid.sh citaj
if [ "$k1" -eq 0 ] && [ "$v1" -eq 1 ] && [ "$kod" -eq 0 ] && ma "^OK: domov aj zväzok kľúčov prežili"; then
  dobre "dátový obraz ext4 (loop): domov a zväzok kľúčov prežili ďalší štart hybridu"
else
  zle "dátový obraz: zápis kód $k1, čítanie kód $kod; $(grep -E '^CHYBA' "$zaznam" | tr '\n' ' ')"
fi
upratane data-citaj || true
heslo=$(debugfs -R "stat /.orchidea/heslo-zvazku" "$data" 2>/dev/null | grep -oE 'Mode: +[0-9]+' | grep -oE '[0-9]+$' || true)
if [ "$heslo" = 0600 ]; then dobre "heslo zväzku kľúčov v dátovom obraze mimo domova (root, 0600)"
else zle "heslo zväzku kľúčov: práva '$heslo'"; fi

# --- 3. koniec na žiadosť ---------------------------------------------------------------------------------------
beh koniec 60 --koniec-po 4 -- /bin/sleep 600
if [ "$kod" -eq 0 ] && ma "kódom 143 (na žiadosť)" && [ "$trvanie" -lt 20 ]; then
  dobre "koniec na žiadosť: aplikácia dostala SIGTERM, hybrid skončil za $trvanie s"
else zle "koniec na žiadosť: kód $kod, $trvanie s; $(grep 'aplikácia skončila' "$zaznam")"; fi
upratane koniec || true

# --- 4. aplikácia ignoruje SIGTERM ------------------------------------------------------------------------------
beh tvrdohlava 60 --koniec-po 4 -- /bin/sh -c 'trap "" TERM; while :; do sleep 1; done'
if [ "$kod" -eq 0 ] && ma "kódom 137 (na žiadosť)" && [ "$trvanie" -ge 8 ] && [ "$trvanie" -lt 25 ]; then
  dobre "aplikácia ignoruje SIGTERM: po 5 s SIGKILL, hybrid skončil za $trvanie s"
else zle "aplikácia ignoruje SIGTERM: kód $kod, $trvanie s; $(grep 'aplikácia skončila' "$zaznam")"; fi
upratane tvrdohlava || true

# --- 6. F4: klávesnica uinput (ovládač TV cez CEC) – kláves príde aplikácii v hybride -------------------------
modprobe uinput 2> /dev/null || true
if [ -c /dev/uinput ]; then
  beh klavesnica 90 --klavesnica --zaznam -- /bin/sh /opt/skuska/skuska_hybrid.sh klavesnica
  if [ "$kod" -eq 0 ] && ma "^OK: kláves z ovládača TV prišiel"; then
    dobre "ovládač TV → klávesnica uinput → aplikácia v hybride: $(grep -o 'klávesnica uinput event[0-9]*' "$zaznam" | head -n1), databáza udev ako klávesnica, kláves prišiel"
  else zle "klávesnica uinput: kód $kod; $(grep -E '^(CHYBA|VÝSLEDOK)' "$zaznam" | tr '\n' ' ')"; fi
  upratane klavesnica || true
  # R423: fyzické vstupy preposiela KLÍČ – klávesnica zapojená za behu, v hybride len virtuálne zariadenie
  beh fyzicka 90 --fyzicka --zaznam -- /bin/sh /opt/skuska/skuska_hybrid.sh fyzicka
  if [ "$kod" -eq 0 ] && ma "^OK: kláves z klávesnice zapojenej za behu prišiel"; then
    dobre "vstupy za behu (R423): klávesnica zapojená po štarte aplikácie → KLÍČ ju chytí a prepošle, v hybride len virtuálne zariadenie (klávesnica aj myš)"
  else zle "vstupy za behu: kód $kod; $(grep -E '^(CHYBA|VÝSLEDOK)|vstup event' "$zaznam" | tr '\n' ' ')"; fi
  upratane fyzicka || true
  # R425 + F7 (i): zamrznutá aplikácia (sleep) – po stlačeniach 60 s bez práce procesora riadok „aplikácia nereaguje“
  # (nič sa neukončí), potom Ctrl+Alt+Backspace na skúšobnej klávesnici = núdzové ukončenie, nezávisle od aplikácie
  beh nudza 150 --nudza-po 75 --zaznam -- /bin/sleep 300
  if [ "$kod" -eq 0 ] && ma "aplikácia nereaguje" && ma "Ctrl+Alt+Backspace na klávesnici" && ma "ukončené na žiadosť"; then
    dobre "zamrznutá aplikácia: dozor po $(grep -o 'aplikácia nereaguje: po stlačení tlačidla [0-9]* s' "$zaznam" | grep -o '[0-9]* s') ohlásil „nereaguje“, Ctrl+Alt+Backspace hybrid ukončil (R425) za $trvanie s"
  else zle "zamrznutá aplikácia / Ctrl+Alt+Backspace: kód $kod; $(grep -E 'nereaguje|Ctrl\+Alt|hybrid skončil|POZOR' "$zaznam" | tr '\n' ' ' | cut -c1-500)"; fi
  upratane nudza || true
else
  riadok "- ⚪ klávesnica uinput: behúň nemá /dev/uinput – preskočené"
fi

# --- 7. R416: súkromný doplnok – skúšobný balík .deb z priečinka doplnkov do vrstvy dátového obrazu ------------
dp="$pracovny/doplnky"
rm -rf "$pracovny/balik" "$dp"
mkdir -p "$pracovny/balik/DEBIAN" "$pracovny/balik/opt/doplnok" "$dp"
printf 'Package: orchidea-skusobny-doplnok\nVersion: 1.0\nArchitecture: all\nMaintainer: ORCHIDEA <noreply@anthropic.com>\nDescription: skusobny doplnok hybridu\n' \
  > "$pracovny/balik/DEBIAN/control"
printf '#!/bin/sh\necho "doplnok-%s"\n' 1 > "$pracovny/balik/opt/doplnok/ahoj.sh"
chmod 755 "$pracovny/balik/opt/doplnok/ahoj.sh"
dpkg-deb --build -Zxz "$pracovny/balik" "$dp/doplnok.deb" > /dev/null
beh doplnky-1 120 --data "$data" --doplnky "$dp" --zaznam -- /opt/doplnok/ahoj.sh
k1=$kod; r1=$(grep -c '^doplnok-1$' "$zaznam" || true); n1=$(grep -c 'súkromné doplnky: rozbalené 1' "$zaznam" || true)
upratane doplnky-1 || true
beh doplnky-2 120 --data "$data" --doplnky "$dp" --zaznam -- /opt/doplnok/ahoj.sh
if [ "$k1" -eq 0 ] && [ "$r1" -ge 1 ] && [ "$n1" -ge 1 ] && [ "$kod" -eq 0 ] && ma "súkromné doplnky: bez zmeny" && ma "^doplnok-1$"; then
  dobre "súkromný doplnok (.deb → vrstva dátového obrazu, dpkg-deb z obrazu): rozbalený, ďalší štart bez zmeny, v hybride /opt beží"
else zle "súkromný doplnok: kód $k1/$kod, rozbalené $n1, výstup $r1; $(grep -E 'doplnk|POZOR' "$zaznam" | tr '\n' ' ')"; fi
upratane doplnky-2 || true
# R419: druhý balík pribudne a prvý zmizne – rozbalí sa len nový, starý priečinok sa zmaže
mkdir -p "$pracovny/balik/opt/doplnok2"
mv "$pracovny/balik/opt/doplnok/ahoj.sh" "$pracovny/balik/opt/doplnok2/ahoj.sh"
rmdir "$pracovny/balik/opt/doplnok"
# R421: súbor .desktop – program=doplnok ho nájde (Exec s úvodzovkami a kódom poľa)
mkdir -p "$pracovny/balik/usr/share/applications"
printf '[Desktop Entry]\nType=Application\nName=Skúšobný doplnok\nExec="/opt/doplnok2/ahoj.sh" %%U\n' \
  > "$pracovny/balik/usr/share/applications/skusobny-doplnok.desktop"
sed -i 's/^Package: .*/Package: orchidea-skusobny-doplnok2/' "$pracovny/balik/DEBIAN/control"
rm -f "$dp/doplnok.deb"
dpkg-deb --build -Zxz "$pracovny/balik" "$dp/doplnok2.deb" > /dev/null
beh doplnky-3 120 --data "$data" --doplnky "$dp" --zaznam -- /bin/sh -c '/opt/doplnok2/ahoj.sh; [ ! -e /opt/doplnok ] && echo stary-zmizol'
if [ "$kod" -eq 0 ] && ma "súkromné doplnky: rozbalené 1, odstránené 1" && ma "^doplnok-1$" && ma "^stary-zmizol$"; then
  dobre "doplnky po balíkoch (R419): nový balík rozbalený, odobratý zmizol z dátového obrazu aj z hybridu"
else zle "doplnky po balíkoch: kód $kod; $(grep -E 'doplnk|POZOR|zmizol' "$zaznam" | tr '\n' ' ')"; fi
upratane doplnky-3 || true
# R421: program=doplnok – program zo súboru .desktop doplnku (cesta sa nezadáva)
beh doplnky-4 120 --data "$data" --doplnky "$dp" --zaznam -- doplnok
if [ "$kod" -eq 0 ] && ma "program z doplnku č. 1" && ma "^doplnok-1$"; then
  dobre "program=doplnok (R421): program zo súboru .desktop doplnku spustený"
else zle "program=doplnok: kód $kod; $(grep -E 'doplnk|POZOR|hybrid skončil' "$zaznam" | tr '\n' ' ')"; fi
upratane doplnky-4 || true

# --- 9. F7 (b): Weston DRM nad virtuálnou obrazovkou vkms + myš a klávesnica uinput – klik do okna GTK -------
# (03 RPi 3 B+ kovový chladič 30. 11.: po kliknutí myšou Weston skončil). Bez obrazovky libinput vstupy nečíta,
# preto vkms; najprv vykresľovač pixman (vstupy a kurzor), potom GL (llvmpipe cez GBM – ako na krabičke, len info).
modprobe vkms 2> /dev/null || true
karta=""
for c in /sys/class/drm/card[0-9]*; do
  case "$(basename "$c")" in *-*) continue;; esac # konektory (card0-Virtual-1) nie
  case "$(readlink -f "$c")" in *vkms*) karta=$(basename "$c");; esac
done
if [ -n "$karta" ] && [ -c /dev/uinput ]; then
  beh klik-drm 120 --obrazovka 1024x768 --weston "--drm-device=$karta" --weston --renderer=pixman --sms --env SKUSKA_SMS=1 --zaznam -- \
    /bin/sh /opt/skuska/skuska_hybrid.sh klik
  if [ "$kod" -eq 0 ] && ma "^VÝSLEDOK: OK" && ! ma "Weston skončil"; then
    dobre "Weston DRM ($karta, pixman) + myš a klávesnica uinput: $(grep -c '^OK: ' "$zaznam") kontrol v poriadku, Weston po klikoch beží"
  else
    zle "Weston DRM + myš: kód $kod; $(grep -E '^(CHYBA|VÝSLEDOK)|Weston skončil|Weston nenabehol' "$zaznam" | tr '\n' ' ' | cut -c1-600)"
  fi
  grep -E '^INFO: Weston' "$zaznam" | sed 's/^INFO: /  - ℹ️ /' >> "$suhrn" || true
  upratane klik-drm || true
  beh klik-drm-gl 120 --obrazovka 1024x768 --weston "--drm-device=$karta" --mys --zaznam -- \
    /bin/sh /opt/skuska/skuska_hybrid.sh klik
  riadok "  - ℹ️ to isté s vykresľovačom GL: kód $kod; $(grep -E '^(VÝSLEDOK)|Weston skončil|Weston nenabehol|Weston kreslí' "$zaznam" | tr '\n' ' ' | cut -c1-500)"
  upratane klik-drm-gl || true
else
  riadok "- ⚪ Weston DRM + myš: behúň nemá vkms alebo /dev/uinput – preskočené"
fi

# --- 7c. R426: knižnica prehrávača LÝRA – atrapa (vlastný kód C) cez vrstvu navrchu, potom bez nej (Debian) -------
if command -v gcc > /dev/null; then
  mkdir -p "$pracovny/lyra"
  gcc -shared -fPIC -O2 -Wl,-soname,libmpv.so.2 -o "$pracovny/lyra/libmpv.so.2" "$(dirname "$0")/atrapa_libmpv.c"
  beh lyra 120 --lyra "$pracovny/lyra/libmpv.so.2" --zaznam -- /bin/sh /opt/skuska/skuska_hybrid.sh lyra
  if [ "$kod" -eq 0 ] && ma "prehrávač: LÝRA (atrapa CI)"; then
    dobre "prehrávač LÝRA (R426): libmpv.so.2, libmpv.so, libmpv.so.1 a LIBMPV_LIBRARY_PATH = jeden súbor, API atrapy 2.999"
  else zle "prehrávač LÝRA (R426): kód $kod; $(grep -E 'prehrávač|CHYBA|libmpv' "$zaznam" | tr '\n' ' ' | cut -c1-500)"; fi
  # R427: sledovacia libmpv (atrapa) – skutočná libmpv Debianu z lyra-debian/, záznam po konci na „nosič“
  mkdir -p "$pracovny/sled/lyra"
  gcc -shared -fPIC -O2 -Wl,-soname,libmpv.so.2 -o "$pracovny/sled/lyra/sledovanie.so.2" "$(dirname "$0")/atrapa_sledovanie.c"
  beh sledovanie 120 --sledovanie "$pracovny/sled/lyra/sledovanie.so.2" --zaznam -- /bin/sh /opt/skuska/skuska_hybrid.sh sledovanie
  if [ "$kod" -eq 0 ] && ma "prehrávač: sledovanie (atrapa sledovania CI)" && ma "prehrávač: sledovanie (libmpv Debianu API" \
    && head -n 1 "$pracovny/sled/sledovanie-libmpv.txt" 2> /dev/null | grep -q '^skutočná libmpv: /usr/lib/aarch64-linux-gnu/lyra-debian/libmpv.so.2 (API '; then
    dobre "sledovanie libmpv (R427): volania idú skutočnej libmpv Debianu, záznam na nosiči: $(head -n 1 "$pracovny/sled/sledovanie-libmpv.txt")"
  else zle "sledovanie libmpv (R427): kód $kod; $(grep -E 'prehrávač|sledovan|CHYBA' "$zaznam" | tr '\n' ' ' | cut -c1-500)"; fi
  beh lyra-debian 120 --zaznam -- /bin/sh /opt/skuska/skuska_hybrid.sh lyra-debian
  if [ "$kod" -eq 0 ] && ma "prehrávač: Debian"; then dobre "bez prehravac=lyra: libmpv Debianu ($(grep -o 'API [0-9.]*' "$zaznam" | head -n 1))"
  else zle "bez prehravac=lyra: kód $kod; $(grep -E 'prehrávač|CHYBA' "$zaznam" | tr '\n' ' ' | cut -c1-400)"; fi
else
  riadok "- ⚪ prehrávač LÝRA (R426): na behúni nie je gcc – preskočené"
fi
# R426 so skutočnou knižnicou LÝRA (lyra-mpv, F8 – A5/D), ak ju CI zostavilo: načíta sa v Debiane 13, značka verzie
if [ -n "${LYRA_KNIZNICA:-}" ] && [ -f "$LYRA_KNIZNICA" ]; then
  mkdir -p "$pracovny/lyra-skutocna/lyra"
  cp "$LYRA_KNIZNICA" "$pracovny/lyra-skutocna/lyra/libmpv.so.2"
  beh lyra-skutocna 120 --lyra "$pracovny/lyra-skutocna/lyra/libmpv.so.2" --zaznam -- \
    /bin/sh /opt/skuska/skuska_hybrid.sh lyra-skutocna
  if [ "$kod" -eq 0 ] && ma "prehrávač: LÝRA (" && ! ma "prehrávač: LÝRA (bez značky"; then
    dobre "skutočná knižnica LÝRA (lyra-mpv) v hybride: $(grep -o 'prehrávač: LÝRA ([^)]*)' "$zaznam" | head -n 1 | sed 's/prehrávač: //'), $(grep -o 'API [0-9.]*' "$zaznam" | head -n 1), $(grep -o 'mpv_create.*' "$zaznam" | head -n 1)"
  else zle "skutočná knižnica LÝRA (lyra-mpv): kód $kod; $(grep -E 'prehrávač|CHYBA|INFO' "$zaznam" | tr '\n' ' ' | cut -c1-500)"; fi
else
  riadok "- ⚪ skutočná knižnica LÝRA (lyra-mpv): CI ju nezostavilo – preskočené"
fi

# --- 8. F6 (R417–R419): IPTVnator (Electron 43) – oficiálny balík .deb ako súkromný doplnok -------------------
if [ -n "$iptv" ] && [ -n "$iptv_program" ] && ls "$iptv"/*.deb > /dev/null 2>&1; then
  idata="$pracovny/data-iptvnator.img"
  rm -f "$idata"
  beh iptvnator 420 --data "$idata" --data-mb 1024 --doplnky "$iptv" --zaznam -- \
    /bin/sh /opt/skuska/skuska_hybrid.sh electron "$iptv_program"
  if [ "$kod" -eq 0 ] && ma "^VÝSLEDOK: OK"; then
    dobre "IPTVnator (Electron) v hybride ($trvanie s): $(grep -c '^OK: ' "$zaznam") kontrol v poriadku"
  else
    zle "IPTVnator: kód $kod; $(grep -E '^(CHYBA|VÝSLEDOK)|POZOR' "$zaznam" | tr '\n' ' ')"
  fi
  grep -E '^(OK|INFO): ' "$zaznam" | sed -e 's/^OK: /  - /' -e 's/^INFO: /  - ℹ️ /' >> "$suhrn" || true
  grep -o -e 'súkromné doplnky: rozbalené.*' -e 'pamäť hybridu: .*' -e 'Weston kreslí: .*' -e 'aplikácia po 20 s .*' \
    "$zaznam" | sed 's/^/  - ℹ️ /' >> "$suhrn" || true
  upratane iptvnator || true
  rm -f "$idata"
else
  riadok "- ⚪ IPTVnator: balík nie je zadaný – preskočené"
fi

# --- 5. obsadený port 53 → hybrid sa nespustí (R404) ------------------------------------------------------------
python3 -I -c 'import socket, time; s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind(("127.0.0.1", 53)); time.sleep(120)' &
drzi=$!
sleep 1
beh port53 60 -- /bin/sleep 600
kill "$drzi" 2>/dev/null || true
wait "$drzi" 2>/dev/null || true
if [ "$kod" -ne 0 ] && ma "sprostredkovateľ DNS 127.0.0.1:53 sa nespustil" && ! ma "aplikácia beží"; then
  dobre "obsadený port 53: hybrid sa nespustil (bez sprostredkovateľa DNS nič von)"
else zle "obsadený port 53: kód $kod; $(tail -n 2 "$zaznam" | tr '\n' ' ')"; fi
upratane port53 || true

{ echo "### Spúšťač hybridu v správcovi systému (KLÍČ) – F3"; cat "$suhrn"; }
[ "$chyby" -eq 0 ]
