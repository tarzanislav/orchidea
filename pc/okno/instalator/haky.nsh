; SPDX-License-Identifier: Apache-2.0
; Odinštalovanie zmaže aj to, čo si nechávajú aktualizácie: kópiu predošlej verzie a stiahnuté súbory. Nastavenia
; človeka nechá. Pri aktualizácii sa nemaže nič.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    Delete "$INSTDIR\ORCHIDEA-aktualizacia.exe"
    RMDir "$INSTDIR"
    RMDir /r "$LOCALAPPDATA\ORCHIDEA-aktualizacia"
  ${EndIf}
!macroend
