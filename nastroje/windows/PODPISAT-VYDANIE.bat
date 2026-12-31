@echo off
rem ORCHIDEA - podpis vydania aktualizacie pre krabicky u pouzivatela (vlakno E, 25. 12. 2026)
rem Pouzitie: dvojklik. Tajne kluce (H500) si najde v priecinku KLUCE vedla priecinka merani, alebo na tento
rem subor pretiahni priecinok KLUCE. Kluce ostavaju len na tomto PC - nikam sa nekopiruju.
rem Vedla tohto suboru musi byt priecinok klic-aarch64 (balik, ktory pripravilo vlakno E) a VYDANIE.TXT
rem (riadok kanal=skuska alebo kanal=stabilny). Vysledok: priecinok podpisane a subor podpis-vystup.txt.
rem Nic sa nemaze ani neprepisuje: ak priecinok podpisane uz je, skript skonci.
setlocal EnableExtensions
chcp 65001 >nul
set "TU=%~dp0"
set "BALIK=%TU%klic-aarch64"
set "VYSTUP=%TU%podpisane"
set "ZAZNAM=%TU%podpis-vystup.txt"
set "KANAL="
for /f "usebackq tokens=1,* delims==" %%a in ("%TU%VYDANIE.TXT") do if /i "%%a"=="kanal" set "KANAL=%%b"
if /i not "%KANAL%"=="skuska" if /i not "%KANAL%"=="stabilny" (
  echo CHYBA: v subore VYDANIE.TXT chyba riadok kanal=skuska alebo kanal=stabilny.
  goto koniec
)
set "ZBERAC="
for %%z in ("%TU%..\..\orchidea-zberac.exe" "%TU%..\orchidea-zberac.exe" "%TU%orchidea-zberac.exe") do if not defined ZBERAC if exist "%%~z" set "ZBERAC=%%~fz"
if not defined ZBERAC (
  echo CHYBA: nenasiel som orchidea-zberac.exe v priecinku merani.
  goto koniec
)
if not exist "%BALIK%\popis.txt" (
  echo CHYBA: vedla skriptu chyba balik klic-aarch64 s popis.txt.
  goto koniec
)
if exist "%VYSTUP%" (
  echo Priecinok podpisane uz existuje - vydanie je uz podpisane. Nic nerobim.
  goto koniec
)
set "KLUCE=%~1"
for %%k in ("%TU%..\..\..\KLUCE" "%TU%..\..\KLUCE" "%TU%..\KLUCE") do if not defined KLUCE if exist "%%~k\kanal-tajne-kluce.dpapi" set "KLUCE=%%~fk"
if not defined KLUCE (
  echo CHYBA: nenasiel som priecinok KLUCE so suborom kanal-tajne-kluce.dpapi. Kluce vytvori KLUCE-VYTVORIT.bat.
  goto koniec
)
echo Podpisujem vydanie pre kanal %KANAL% ...
"%ZBERAC%" --kanal-vydanie "%KLUCE%" "%BALIK%" "%VYSTUP%" %KANAL% > "%ZAZNAM%" 2>&1
set "KOD=%ERRORLEVEL%"
type "%ZAZNAM%"
echo.
if not "%KOD%"=="0" (
  echo CHYBA pri podpise ^(kod %KOD%^). Nic sa nenahralo. Napis vlaknu A: "podpis zlyhal" - subor podpis-vystup.txt si precita samo.
  goto koniec
)
"%ZBERAC%" --kanal-over "%VYSTUP%" >> "%ZAZNAM%" 2>&1
if not "%ERRORLEVEL%"=="0" (
  echo CHYBA: podpisane vydanie nepreslo kontrolou. Napis vlaknu A: "kontrola zlyhala".
  goto koniec
)
echo HOTOVO - vydanie je podpisane a skontrolovane.
echo Napis vlaknu A: "podpisane, nahraj" - nahratie na GitHub urobi vlakno E az po tvojom suhlase.
:koniec
echo.
pause
