@echo off
setlocal EnableExtensions
chcp 65001 >nul
rem ORCHIDEA (H500) - vytvori kluce na podpisovanie aktualizacii. Navod: docs/dvojpodpis.md
rem Skript patri do priecinka KLUCE (vedla ZBER_MERANI). Existujuce kluce nikdy neprepise.
title ORCHIDEA - kluce aktualizacii
set "KOD=1"
for %%d in ("%~dp0.") do set "KLUCE=%%~fd"
for %%d in ("%~dp0.") do set "MENO=%%~nxd"
if /i not "%MENO%"=="KLUCE" for %%d in ("%~dp0KLUCE") do set "KLUCE=%%~fd"

echo.
echo  ORCHIDEA – kľúče na podpisovanie aktualizácií
echo  ---------------------------------------------
echo  Vytvorím dva páry kľúčov. Tajné ostanú na tomto počítači a stráži ich Windows.
echo  Ak už kľúče máš, nič sa neprepíše – len sa znova ukážu verejné.
echo.

set "ZBERAC=%~1"
for %%z in ("%KLUCE%\..\ZBER_MERANI\orchidea-zberac.exe" "%KLUCE%\orchidea-zberac.exe" "%KLUCE%\..\orchidea-zberac.exe") do if not defined ZBERAC if exist "%%~z" set "ZBERAC=%%~fz"
if not defined ZBERAC goto nieje
if not exist "%ZBERAC%" goto nieje
rem findstr v programe (.exe) text nenajde, ked je "riadok" dlhsi ako 8191 bajtov - preto PowerShell
powershell -NoProfile -NonInteractive -Command "if ([IO.File]::ReadAllText($env:ZBERAC, [Text.Encoding]::GetEncoding(28591)).Contains('--kluce-zaloha <')) { exit 0 } else { exit 1 }" >nul 2>&1
if errorlevel 1 goto stary

"%ZBERAC%" --kanal-kluce "%KLUCE%"
set "KOD=%ERRORLEVEL%"
echo.
if not "%KOD%"=="0" goto chyba
echo  HOTOVO.
echo.
echo  Teraz urob dve veci:
echo   1. Pošli vláknu A súbor VEREJNE-KLUCE.TXT z tohto priečinka. Nie je tajný.
echo      Súbor kanal-tajne-kluce.dpapi nikomu neposielaj.
echo   2. Zasuň USB kľúč a spusti KLUCE-ZALOHA.bat – bez zálohy by si o kľúče
echo      pri poruche počítača prišiel.
goto koniec

:nieje
echo  CHYBA: nenašiel som program orchidea-zberac.exe.
echo  Tento súbor má byť v priečinku KLUCE vedľa priečinka ZBER_MERANI,
echo  alebo naň program orchidea-zberac.exe pretiahni myšou.
goto koniec

:stary
echo  CHYBA: program orchidea-zberac.exe je starší a nové kľúče ešte nevie.
echo  Napíš vláknu A: „zberač je starý“. Nič sa nezmenilo.
goto koniec

:chyba
echo  Kľúče sa nevytvorili. Pošli vláknu A text, ktorý je vyššie.

:koniec
echo.
pause
exit /b %KOD%
