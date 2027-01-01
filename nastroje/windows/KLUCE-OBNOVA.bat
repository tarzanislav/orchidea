@echo off
setlocal EnableExtensions
chcp 65001 >nul
rem ORCHIDEA (H503) - obnovi kluce na podpisovanie aktualizacii zo zalohy na USB kluci. Navod: docs/dvojpodpis.md
rem Skript patri do priecinka KLUCE (vedla ZBER_MERANI). Nic nemaze: stary subor, ktory sa neda otvorit, sa premenuje.
rem Subor zalohy mozno na skript aj pretiahnut mysou.
title ORCHIDEA - obnova klucov
set "KOD=1"
for %%d in ("%~dp0.") do set "KLUCE=%%~fd"
for %%d in ("%~dp0.") do set "MENO=%%~nxd"
if /i not "%MENO%"=="KLUCE" for %%d in ("%~dp0KLUCE") do set "KLUCE=%%~fd"

echo.
echo  ORCHIDEA – obnova kľúčov zo zálohy na USB
echo  -----------------------------------------
echo  Je to pre nový počítač alebo po novej inštalácii Windows. Budeš potrebovať
echo  USB kľúč so zálohou a heslo zálohy.
echo  Pri písaní hesla sa na obrazovke nič neukazuje. To je v poriadku.
echo.

set "ZBERAC="
set "ZALOHA="
if /i "%~x1"==".exe" set "ZBERAC=%~f1"
if /i "%~x1"==".txt" set "ZALOHA=%~f1"
for %%z in ("%KLUCE%\..\ZBER_MERANI\orchidea-zberac.exe" "%KLUCE%\orchidea-zberac.exe" "%KLUCE%\..\orchidea-zberac.exe") do if not defined ZBERAC if exist "%%~z" set "ZBERAC=%%~fz"
if not defined ZBERAC goto nieje
if not exist "%ZBERAC%" goto nieje
rem findstr v programe (.exe) text nenajde, ked je "riadok" dlhsi ako 8191 bajtov - preto PowerShell
powershell -NoProfile -NonInteractive -Command "if ([IO.File]::ReadAllText($env:ZBERAC, [Text.Encoding]::GetEncoding(28591)).Contains('--kluce-obnova <')) { exit 0 } else { exit 1 }" >nul 2>&1
if errorlevel 1 goto stary
if defined ZALOHA goto obnov

set "DISK="
set /p "DISK= Zasuň USB kľúč, napíš jeho písmeno (napríklad E) a stlač Enter: "
if not defined DISK goto bezdisku
set "DISK=%DISK:~0,1%"
set "JE="
for %%p in (A B D E F G H I J K L M N O P Q R S T U V W X Y Z) do if /i "%DISK%"=="%%p" set "JE=1"
if not defined JE goto bezdisku
vol %DISK%: >nul 2>&1
if errorlevel 1 goto bezdisku
rem meno zalohy ma datum a cas, posledna podla mena je najnovsia
for %%p in ("%DISK%:\" "%DISK%:\ORCHIDEA-ZALOHA\") do for /f "delims=" %%f in ('dir /b /a-d /on "%%~pORCHIDEA-ZALOHA-KLUCOV-*.txt" 2^>nul') do set "ZALOHA=%%~p%%f"
if not defined ZALOHA goto bezzalohy

:obnov
echo  Záloha: "%ZALOHA%"
echo.
"%ZBERAC%" --kluce-obnova "%ZALOHA%" "%KLUCE%"
set "KOD=%ERRORLEVEL%"
echo.
if not "%KOD%"=="0" goto chyba
echo  HOTOVO. USB kľúč bezpečne odober a odlož ho mimo počítača.
goto koniec

:nieje
echo  CHYBA: nenašiel som program orchidea-zberac.exe.
echo  Tento súbor má byť v priečinku KLUCE vedľa priečinka ZBER_MERANI,
echo  alebo naň program orchidea-zberac.exe pretiahni myšou.
goto koniec

:stary
echo  CHYBA: program orchidea-zberac.exe je starší a obnovu ešte nevie.
echo  Napíš vláknu A: „zberač je starý“. Nič sa nezmenilo.
goto koniec

:bezdisku
echo  CHYBA: taký disk nie je pripojený. Skontroluj písmeno v Prieskumníkovi
echo  a spusti obnovu znova. Nič sa nezmenilo.
goto koniec

:bezzalohy
echo  CHYBA: na disku %DISK%: nie je záloha – hľadal som súbor
echo  ORCHIDEA-ZALOHA\ORCHIDEA-ZALOHA-KLUCOV-dátum.txt. Ak je inde, pretiahni ho
echo  myšou na tento súbor. Nič sa nezmenilo.
goto koniec

:chyba
echo  Kľúče sa neobnovili. Prečítaj si text vyššie a skús to znova.

:koniec
echo.
pause
exit /b %KOD%
