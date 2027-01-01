@echo off
setlocal EnableExtensions EnableDelayedExpansion
chcp 65001 >nul
rem ORCHIDEA (H507) - podpis novej verzie programu ORCHIDEA pre Windows JEDNYM DVOJKLIKOM. Navod: docs/windows-aktualizacie.md
rem Skript uklada do priecinka KLUCE (vedla ZBER_MERANI) sam zberac. Tajne kluce nikam neodchadzaju, nic sa nemaze.
rem
rem Co robi: precita commit zo suboru VYDANIE.TXT (napise ho vlakno A), stiahne instalator z behu CI presne tohto commitu,
rem podpise ho, nahra do vydania windows-skuska a skontroluje, ze na GitHube je presne to, co bolo podpisane.
rem Podpisuje a kontroluje program orchidea-zberac.exe, ktory uz na tomto PC je.
rem VYDANIE.TXT: riadok  commit_windows=(40 cislic)  vedla skriptu alebo v priecinku VYDANIE vedla priecinka KLUCE.
rem Kanal je podpisany: skusobne vydanie pre vsetkych neplati, pre nich sa ta ista verzia podpise znova.
rem Riadok  kanal_windows=stabilne  = vydanie pre vsetkych (windows-stabilne), skript sa opyta Ano/Nie. Inak skuska.
title ORCHIDEA - podpis programu pre Windows
set "REPO=tarzanislav/orchidea"
set "GH_PROMPT_DISABLED=1"
set "KOD=1"
for %%d in ("%~dp0.") do set "KLUCE=%%~fd"
for %%d in ("%~dp0.") do set "MENO=%%~nxd"
if /i not "%MENO%"=="KLUCE" for %%d in ("%~dp0KLUCE") do set "KLUCE=%%~fd"
for %%d in ("%KLUCE%\..\VYDANIE") do set "VYD=%%~fd"
set "KANAL=%~1"

echo.
echo  ORCHIDEA – podpis novej verzie programu pre Windows
echo  ---------------------------------------------------
echo.

rem --- 1. kluce, program, GitHub CLI
if not exist "%KLUCE%\kanal-tajne-kluce.dpapi" goto bezklucov
set "ZBERAC="
for %%z in ("%KLUCE%\..\ZBER_MERANI\orchidea-zberac.exe" "%KLUCE%\orchidea-zberac.exe" "%KLUCE%\..\orchidea-zberac.exe") do if not defined ZBERAC if exist "%%~z" set "ZBERAC=%%~fz"
if not defined ZBERAC goto nieje
rem findstr v programe (.exe) text nenajde, ked je "riadok" dlhsi ako 8191 bajtov - preto PowerShell
powershell -NoProfile -NonInteractive -Command "if ([IO.File]::ReadAllText($env:ZBERAC, [Text.Encoding]::GetEncoding(28591)).Contains('--windows-vydanie <')) { exit 0 } else { exit 1 }" >nul 2>&1
if errorlevel 1 goto stary
where gh >nul 2>&1
if errorlevel 1 goto bezgh
gh auth status >nul 2>&1
if errorlevel 1 goto neprihlaseny

rem --- 2. commit
set "SUBOR="
for %%f in ("%~dp0VYDANIE.TXT" "%VYD%\VYDANIE.TXT") do if not defined SUBOR if exist "%%~f" set "SUBOR=%%~f"
if not defined SUBOR goto bezcommitu
set "COMMIT="
for /f "usebackq tokens=1,* delims==" %%a in ("%SUBOR%") do (
  if /i "%%a"=="commit_windows" set "COMMIT=%%b"
  if /i "%%a"=="kanal_windows" if not defined KANAL set "KANAL=%%b"
)
set "PRE=skuska"
set "ZNACKA=windows-skuska"
set "NAZOV=ORCHIDEA pre Windows – skúšobná verzia"
set "PRED=--prerelease"
if /i "!KANAL!"=="stabilne" (
  set "PRE=stabilne"
  set "ZNACKA=windows-stabilne"
  set "NAZOV=ORCHIDEA pre Windows"
  set "PRED=--latest=false"
)
if not defined COMMIT goto bezcommitu
set "SHA="
for /f "usebackq delims=" %%c in (`gh api "repos/%REPO%/commits/!COMMIT!" --jq .sha 2^>nul`) do if not defined SHA set "SHA=%%c"
if not "!SHA!"=="!COMMIT!" goto zlycommit
echo  Commit: !SHA!
if "%ZNACKA%"=="windows-stabilne" (
  choice /c AN /m " Naozaj vydať pre VŠETKÝCH používateľov? A = áno, N = nie"
  if not "!ERRORLEVEL!"=="1" goto nechcem
)

rem --- 3. instalator z behu CI tohto commitu
set "BEH="
for /f "usebackq delims=" %%r in (`gh run list -R %REPO% --workflow orchidea-windows.yml --commit !SHA! --event push --status success --limit 1 --json databaseId --jq ".[0].databaseId" 2^>nul`) do set "BEH=%%r"
if not defined BEH goto bezbehu
set "BEHSHA="
for /f "usebackq delims=" %%s in (`gh run view !BEH! -R %REPO% --json headSha --jq .headSha 2^>nul`) do set "BEHSHA=%%s"
if not "!BEHSHA!"=="!SHA!" goto bezbehu
set "CAS="
for /f "usebackq delims=" %%d in (`powershell -NoProfile -NonInteractive -Command "Get-Date -Format yyyyMMdd-HHmmss"`) do set "CAS=%%d"
if not defined CAS set "CAS=%RANDOM%%RANDOM%"
set "PRAC=%VYD%\podpis-windows-%CAS%"
mkdir "%PRAC%\ci"
if not exist "%PRAC%\ci" goto chyba
echo  Sťahujem inštalátor z behu CI !BEH! ...
gh run download !BEH! -R %REPO% -n orchidea-windows -D "%PRAC%\ci"
if errorlevel 1 goto chyba

rem --- 4. podpis a kontrola ako u pouzivatela (pri chybe nevznikne nic)
echo  Podpisujem ...
"%ZBERAC%" --windows-vydanie "%KLUCE%" !SHA! "%PRAC%\ci" "%PRAC%\vydanie" %PRE% > "%PRAC%\zaznam.txt" 2>&1
set "STAV=!ERRORLEVEL!"
type "%PRAC%\zaznam.txt"
if not "!STAV!"=="0" goto chyba

rem --- 5. nahratie: najprv instalator, az potom subor vydania - program nikdy neuvidi vydanie bez instalatora
gh release view %ZNACKA% -R %REPO% >nul 2>&1
if errorlevel 1 (
  gh release create %ZNACKA% -R %REPO% %PRED% --target !SHA! --title "%NAZOV%" --notes "Podpísané vydanie programu ORCHIDEA pre Windows. Program sa aktualizuje sám."
  if errorlevel 1 goto chyba
)
set "INST="
for /f "delims=" %%f in ('dir /b /a-d "%PRAC%\vydanie\ORCHIDEA-instalator-*.exe" 2^>nul') do set "INST=%%f"
if not defined INST goto chyba
call :nahraj "%INST%"
if errorlevel 1 goto chyba
call :nahraj stav-windows.txt
if errorlevel 1 goto chyba

rem --- 6. kontrola toho, co je naozaj na GitHube
mkdir "%PRAC%\spat"
call :spat "%INST%"
if errorlevel 1 goto nesedi
call :spat stav-windows.txt
if errorlevel 1 goto nesedi
"%ZBERAC%" --windows-over "%PRAC%\spat" %PRE% > "%PRAC%\kontrola.txt" 2>&1
set "STAV=!ERRORLEVEL!"
type "%PRAC%\kontrola.txt"
if not "!STAV!"=="0" goto nesedi
echo.
echo  HOTOVO. Nová verzia je na GitHube (%ZNACKA%). ORCHIDEA si ju vezme sama do dňa,
echo  alebo hneď v Nastaveniach cez „Skontrolovať“. Napíš vláknu A: „podpísané“.
set "KOD=0"
goto koniec

rem ------------------------------------------------------------------------------------------------------------
:nahraj
echo  Nahrávam %~1 ...
gh release upload %ZNACKA% "%PRAC%\vydanie\%~1" -R %REPO% --clobber
exit /b %ERRORLEVEL%

:spat
gh release download %ZNACKA% -R %REPO% -p "%~1" -D "%PRAC%\spat"
exit /b %ERRORLEVEL%

:bezklucov
echo  CHYBA: v priečinku KLUCE nie sú kľúče ^(kanal-tajne-kluce.dpapi^).
goto koniec

:nieje
echo  CHYBA: nenašiel som program orchidea-zberac.exe v priečinku ZBER_MERANI.
goto koniec

:stary
echo  CHYBA: program orchidea-zberac.exe je starší a tento podpis ešte nevie.
echo  Napíš vláknu A: „zberač je starý“. Nič sa nezmenilo.
goto koniec

:bezgh
echo  CHYBA: chýba program GitHub CLI ^(gh^). Napíš vláknu A: „chýba gh“.
goto koniec

:neprihlaseny
echo  CHYBA: GitHub CLI nie je prihlásený. Napíš vláknu A: „gh nie je prihlásený“.
goto koniec

:bezcommitu
echo  CHYBA: chýba VYDANIE.TXT s riadkom commit_windows=... ^(%VYD%^). Napíš vláknu A.
goto koniec

:zlycommit
echo  CHYBA: commit zo súboru VYDANIE.TXT na GitHube nie je, nie je celý, alebo nejde internet.
goto koniec

:bezbehu
echo  CHYBA: pre tento commit nie je hotový úspešný beh CI. Napíš vláknu A.
goto koniec

:nechcem
echo  Nič som nepodpísal.
goto koniec

:nesedi
echo.
echo  CHYBA: na GitHube nie je presne to, čo som podpísal. Program u ľudí to neprijme,
echo  ostáva na svojej verzii. Spusti podpis znova, alebo napíš vláknu A.
goto koniec

:chyba
echo.
echo  Podpis sa nedokončil, prečítaj si text vyššie. Nič sa nepokazilo, program
echo  u ľudí ostáva na svojej verzii. Skús to znova, alebo napíš vláknu A.

:koniec
echo.
pause
exit /b %KOD%
