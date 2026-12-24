# SKLENIK - X96 Max Plus (Amlogic S905X3): spusti sa RAZ pri stlaceni tlacidla v konektore AV (spachtla)
# Povodny zavadzac krabicky si zapamata nove poradie startu: najprv karta, potom USB, nakoniec Android.
# Android zostava nedotknuty - bez karty a bez USB kluca krabicka nastartuje Android ako predtym.
# H327 (18. 12. 2026): dve poistky pred jedinym zapisom do krabicky (saveenv):
# 1. zavadzac musi poznat prikaz storeboot (start Androidu) - inak sa nic nemeni a skript konci;
# 2. povodny bootcmd sa odlozi do premennej sklenik_povodny_bootcmd (len pri prvom spusteni - ked uz
#    sklenik_start existuje, bootcmd je nas a povodny je odlozeny alebo sa uz neda zistit).
# Zapis (saveenv) je este raz podmieneny prikazom storeboot - plati, aj keby zavadzac nepoznal prikaz exit.
# Navrat do povodneho stavu v zavadzaci: setenv bootcmd "${sklenik_povodny_bootcmd}"; saveenv
# H407 (24. 12. 2026): kartu skusa 3x (mmcinfo ju zakazdym spusti nanovo) - slot X96 obcas prvy raz nedrzi;
# meni sa len text poradia startu sklenik_start, poistky H327 ostavaju. Uz nastavenu krabicku netreba prestavovat.
if printenv storeboot; then echo "SKLENIK: storeboot je - poradie startu sa nastavi"; else echo "SKLENIK: zavadzac nema storeboot - poradie startu sa NEMENI"; exit; fi
if printenv sklenik_start; then echo "SKLENIK: poradie startu uz bolo nastavene - povodny bootcmd sa neprepisuje"; else setenv sklenik_povodny_bootcmd "${bootcmd}"; fi
setenv sklenik_start 'for i in 1 2 3; do if mmcinfo; then if fatload mmc 0 0x09000000 s905_autoscript; then autoscr 0x09000000; fi; fi; done; if usb start; then for d in 0 1 2 3; do if fatload usb ${d} 0x09000000 s905_autoscript; then autoscr 0x09000000; fi; done; fi'
if printenv storeboot; then setenv bootcmd 'run sklenik_start; run storeboot'; setenv upgrade_step 2; saveenv; sleep 1; reboot; fi
