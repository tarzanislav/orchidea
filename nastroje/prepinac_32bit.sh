#!/bin/sh
# A H286 (16. 12. 2026): prepínač 32-bit (ARMv6 – RPi 1, Zero, Zero W; ARMv7 – RPi 2) pre CI.
# Prečíta .github/orchidea-32bit.txt a do $GITHUB_OUTPUT zapíše:
#   stav=zmrazene|zapnute  – hodnota zo súboru
#   bit32=ano|nie          – či v tomto behu bežia 32-bitové úlohy
#   kanarik=ano|nie        – 32-bit beží len ako kanárik (zmrazený stav + týždenný plán alebo ručné spustenie)
# Úlohy v pracovných postupoch: `if: needs.nastavenie.outputs.bit32 == 'ano'` (podmienka úlohy nevie čítať súbory
# ani env – preto výstup malej úlohy „nastavenie“).
#
# Návrat 32-bitu (po Vianociach):
#   1. v .github/orchidea-32bit.txt riadok „zmrazene“ → „zapnute“, commit a push (nič v Nastaveniach GitHubu);
#   2. prvý beh ukáže nahromadené chyby (najmä dead_code pri -D warnings) – opraviť; 64-bitová karta a aktualizácia
#      medzitým idú ďalej (32-bitové úlohy v sklenik.yml majú continue-on-error, úloha obraz čaká len na 64-bit).
# Použitie v CI: sh nastroje/prepinac_32bit.sh   (premenné GITHUB_EVENT_NAME, GITHUB_OUTPUT; KANARIK_RUCNE=true|false)
set -u
subor=.github/orchidea-32bit.txt
stav=""
if [ -f "$subor" ]; then
  stav=$(grep -v '^[[:space:]]*#' "$subor" | tr -d ' \t\r' | grep -v '^$' | head -n 1)
fi
case "$stav" in
  zmrazene|zapnute) ;;
  *)
    echo "::warning::A H286: $subor – neznáma hodnota „$stav“ (čaká sa zmrazene alebo zapnute), platí zmrazene"
    stav=zmrazene ;;
esac
udalost=${GITHUB_EVENT_NAME:-}
rucne=${KANARIK_RUCNE:-false}
if [ "$stav" = zapnute ]; then
  bit32=ano; kanarik=nie; popis="zapnuté – 32-bitové úlohy bežia (ich chyba nezastaví 64-bitovú kartu)"
elif [ "$udalost" = schedule ] || [ "$rucne" = true ]; then
  bit32=ano; kanarik=ano; popis="zmrazené – tento beh je kanárik ($udalost): 32-bit beží, nič neblokuje a nič nevydáva"
else
  bit32=nie; kanarik=nie; popis="zmrazené – 32-bitové úlohy (ARMv6, ARMv7) sa preskočia; kanárik raz za týždeň"
fi
echo "stav=$stav bit32=$bit32 kanarik=$kanarik ($udalost)"
if [ -n "${GITHUB_OUTPUT:-}" ]; then
  { echo "stav=$stav"; echo "bit32=$bit32"; echo "kanarik=$kanarik"; } >> "$GITHUB_OUTPUT"
fi
if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
  echo "### 32-bit (ARMv6, ARMv7): $popis – prepínač \`$subor\`" >> "$GITHUB_STEP_SUMMARY"
fi
