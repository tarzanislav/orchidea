# SKLENIK / ORCHIDEA OS - H262: jadro Amlogic po sieti s poistkou (Odroid C4, X96 Max Plus).
# Spusta ho nas U-Boot (hacik na zaciatku CONFIG_BOOTCOMMAND) zo suboru amlogic/jadro.scr na 1. oddiele PRED
# beznym startom z extlinux. Vstup: skl_if (usb|mmc), skl_cis (cislo zariadenia); skl_wdt (len skuska v CI).
# Subory jadra su na 2. oddiele (FAT32 ORCHIDEA) v priecinku jadro/ - zapisuje ich KLIC (jadro_amlogic.rs):
#   jadro/stav.txt  - skl_aktivne=a|b (prazdne = jadro z 1. oddielu), skl_skusane=a|b (prazdne = nic sa neskusa),
#                     skl_args_a, skl_args_b (riadok jadra sady), H361: skl_fdt_a, skl_fdt_b (popis hardveru sady,
#                     napr. amlogic/meson-sm1-x96-air.dtb - ten isty ako x96.conf podla H359; prazdne = ${fdtfile});
#                     U-Boot ho len cita
#   jadro/pokus.txt - pocitadlo startov skusanej sady, presne 32 B (skl_pokus=N a nuly); KLIC ho nuluje,
#                     U-Boot ho zvysuje (zapis na miesto - subor ostava rovnako velky, tabulka FAT sa nemeni)
#   jadro/a|b/amlogic/Image, jadro/a|b/dtb/<skl_fdt_a|b alebo fdtfile>; system v pamati vzdy z 1. oddielu
#   (initramfs8.cpio.gz)
# Kazda chyba = navrat zo skriptu = start ako doteraz: amlogic/Image z 1. oddielu (poistka zo Zapisovaca, nemeni sa).
# Skusana sada najviac 2-krat. Pri skuske bezi strazny casovac 60 s (spusteny tu, prevezme ho jadro Linux a KLIC):
# zaseknutie = restart = dalsi pokus, po 2 pokusoch aktivna sada alebo jadro z 1. oddielu.
setenv skl_p1 ${skl_cis}:1
setenv skl_p2 ${skl_cis}:2
setenv skl_aktivne
setenv skl_skusane
setenv skl_args_a
setenv skl_args_b
setenv skl_fdt_a
setenv skl_fdt_b
setenv skl_fdt
setenv skl_novy
setenv skl_wd
setenv skl_s
if test -z "${skl_wdt}"; then setenv skl_wdt watchdog@f0d0; fi
setenv skl_spusti 'setenv skl_args; setenv skl_fdt ${fdtfile}; if test "${skl_s}" = a; then setenv skl_args "${skl_args_a}"; if test -n "${skl_fdt_a}"; then setenv skl_fdt "${skl_fdt_a}"; fi; fi; if test "${skl_s}" = b; then setenv skl_args "${skl_args_b}"; if test -n "${skl_fdt_b}"; then setenv skl_fdt "${skl_fdt_b}"; fi; fi; if test -n "${skl_args}"; then if fatload ${skl_if} ${skl_p2} ${kernel_addr_r} jadro/${skl_s}/amlogic/Image; then if fatload ${skl_if} ${skl_p2} ${fdt_addr_r} jadro/${skl_s}/dtb/${skl_fdt}; then if fatload ${skl_if} ${skl_p1} ${ramdisk_addr_r} initramfs8.cpio.gz; then setenv bootargs "${skl_args} sklenik.jadro=${skl_s} ${skl_wd}"; echo "SKLENIK: spustam jadro zo sady ${skl_s} (2. oddiel)"; booti ${kernel_addr_r} ${ramdisk_addr_r}:${filesize} ${fdt_addr_r}; fi; fi; fi; fi'
if fatload ${skl_if} ${skl_p2} ${scriptaddr} jadro/stav.txt; then
  env import -t ${scriptaddr} ${filesize} skl_aktivne skl_skusane skl_args_a skl_args_b skl_fdt_a skl_fdt_b
fi
setenv skl_pokus x
if test "${skl_skusane}" = a -o "${skl_skusane}" = b; then
  if fatload ${skl_if} ${skl_p2} ${scriptaddr} jadro/pokus.txt; then
    env import -t ${scriptaddr} ${filesize} skl_pokus
  fi
  if test "${skl_skusane}" = "${skl_aktivne}"; then
    echo "SKLENIK: skusana sada ${skl_skusane} je zaroven aktivna - skuska sa nekona"
  elif test "${skl_pokus}" = 0; then
    setenv skl_novy 1
  elif test "${skl_pokus}" = 1; then
    setenv skl_novy 2
  else
    echo "SKLENIK: nove jadro (sada ${skl_skusane}) nenabehlo ani na 2 pokusy - spustam predosle"
  fi
fi
if test -n "${skl_novy}"; then
  if wdt dev ${skl_wdt}; then
    setenv skl_pokus ${skl_novy}
    env export -t -s 0x20 ${scriptaddr} skl_pokus
    setenv skl_pokus x
    if fatwrite ${skl_if} ${skl_p2} ${scriptaddr} jadro/pokus.txt 0x20; then
      if fatload ${skl_if} ${skl_p2} ${scriptaddr} jadro/pokus.txt; then
        env import -t ${scriptaddr} ${filesize} skl_pokus
      fi
    fi
    if test "${skl_pokus}" = "${skl_novy}"; then
      if wdt start 60000; then
        echo "SKLENIK: skusam nove jadro - sada ${skl_skusane}, pokus ${skl_novy} z 2 (strazny casovac 60 s)"
        setenv skl_wd watchdog.open_timeout=180
        setenv skl_s ${skl_skusane}
        run skl_spusti
        wdt stop
        setenv skl_wd
        echo "SKLENIK: nove jadro (sada ${skl_skusane}) sa nedalo nacitat"
      fi
    else
      echo "SKLENIK: pocitadlo startov sa neda zapisat - nove jadro sa neskusa"
    fi
  else
    echo "SKLENIK: strazny casovac ${skl_wdt} nie je - nove jadro sa neskusa"
  fi
fi
if test "${skl_aktivne}" = a -o "${skl_aktivne}" = b; then
  setenv skl_s ${skl_aktivne}
  run skl_spusti
  echo "SKLENIK: jadro zo sady ${skl_aktivne} sa nedalo nacitat - startujem jadro z 1. oddielu"
fi
setenv skl_s
setenv skl_wd
setenv skl_fdt
