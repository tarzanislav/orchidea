@echo off
setlocal EnableExtensions
chcp 65001 >nul
rem ORCHIDEA (H500) - zaloha tajnych klucov na USB kluc, zasifrovana heslom. Navod: docs/dvojpodpis.md
rem Skript patri do priecinka KLUCE (vedla ZBER_MERANI). Nic nemaze ani neprepisuje.
title ORCHIDEA - zaloha klucov
set "KOD=1"
for %%d in ("%~dp0.") do set "KLUCE=%%~fd"
for %%d in ("%~dp0.") do set "MENO=%%~nxd"
if /i not "%MENO%"=="KLUCE" for %%d in ("%~dp0KLUCE") do set "KLUCE=%%~fd"

echo.
echo  ORCHIDEA – záloha kľúčov na USB
echo  -------------------------------
echo  Zálohu zašifrujem heslom, ktoré si vymyslíš. Má mať aspoň 12 znakov –
echo  dobré sú napríklad štyri náhodné slová za sebou.
echo  Pri písaní hesla sa na obrazovke nič neukazuje. To je v poriadku.
echo.

if not exist "%KLUCE%\kanal-tajne-kluce.dpapi" goto bezklucov
set "ZBERAC=%~1"
for %%z in ("%KLUCE%\..\ZBER_MERANI\orchidea-zberac.exe" "%KLUCE%\orchidea-zberac.exe" "%KLUCE%\..\orchidea-zberac.exe") do if not defined ZBERAC if exist "%%~z" set "ZBERAC=%%~fz"
if not defined ZBERAC goto nieje
if not exist "%ZBERAC%" goto nieje
rem findstr v programe (.exe) text nenajde, ked je "riadok" dlhsi ako 8191 bajtov - preto PowerShell
powershell -NoProfile -NonInteractive -Command "if ([IO.File]::ReadAllText($env:ZBERAC, [Text.Encoding]::GetEncoding(28591)).Contains('--kluce-zaloha <')) { exit 0 } else { exit 1 }" >nul 2>&1
if errorlevel 1 goto stary

set "DISK="
set /p "DISK= Zasuň USB kľúč, napíš jeho písmeno (napríklad E) a stlač Enter: "
if not defined DISK goto bezdisku
set "DISK=%DISK:~0,1%"
set "JE="
for %%p in (A B D E F G H I J K L M N O P Q R S T U V W X Y Z) do if /i "%DISK%"=="%%p" set "JE=1"
if not defined JE goto bezdisku
vol %DISK%: >nul 2>&1
if errorlevel 1 goto bezdisku

"%ZBERAC%" --kluce-zaloha "%DISK%:\ORCHIDEA-ZALOHA" "%KLUCE%"
set "KOD=%ERRORLEVEL%"
echo.
if not "%KOD%"=="0" goto chyba
echo  HOTOVO. USB kľúč bezpečne odober a odlož ho mimo počítača.
echo  Heslo si zapíš na papier a ulož na iné miesto ako USB kľúč.
goto koniec

:bezklucov
echo  CHYBA: v priečinku ešte nie sú kľúče. Najprv spusti KLUCE-VYTVORIT.bat.
goto koniec

:nieje
echo  CHYBA: nenašiel som program orchidea-zberac.exe.
echo  Tento súbor má byť v priečinku KLUCE vedľa priečinka ZBER_MERANI,
echo  alebo naň program orchidea-zberac.exe pretiahni myšou.
goto koniec

:stary
echo  CHYBA: program orchidea-zberac.exe je starší a zálohu ešte nevie.
echo  Napíš vláknu A: „zberač je starý“. Nič sa nezmenilo.
goto koniec

:bezdisku
echo  CHYBA: taký disk nie je pripojený. Skontroluj písmeno v Prieskumníkovi
echo  a spusti zálohu znova. Nič sa nezapísalo.
goto koniec

:chyba
echo  Záloha nevznikla. Prečítaj si text vyššie a skús to znova.

:koniec
echo.
pause
exit /b %KOD%
