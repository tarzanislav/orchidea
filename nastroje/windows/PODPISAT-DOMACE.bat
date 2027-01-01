@echo off
setlocal EnableExtensions EnableDelayedExpansion
chcp 65001 >nul
rem ORCHIDEA (H505) - podpis novej verzie pre domace krabicky, server zberaca a PC JEDNYM DVOJKLIKOM. Navod: docs/dvojpodpis.md
rem Skript uklada do priecinka KLUCE (vedla ZBER_MERANI) sam zberac. Tajne kluce nikam neodchadzaju, nic sa nemaze.
rem
rem Co robi: precita commit zo suboru VYDANIE.TXT (napise ho vlakno A), stiahne baliky z behov CI presne tohto commitu,
rem podpise ich, skontroluje podpis oproti suborom, ktore su naozaj vo vydani na GitHube, a podpisy k vydaniam prida.
rem Podpisuje a kontroluje program orchidea-zberac.exe, ktory uz na tomto PC je - nie ten prave stiahnuty.
rem VYDANIE.TXT: riadok  commit=(hash)  vedla skriptu alebo v priecinku VYDANIE vedla priecinka KLUCE.
title ORCHIDEA - podpis pre domace krabicky
set "REPO=tarzanislav/orchidea"
set "GH_PROMPT_DISABLED=1"
set "KOD=1"
for %%d in ("%~dp0.") do set "KLUCE=%%~fd"
for %%d in ("%~dp0.") do set "MENO=%%~nxd"
if /i not "%MENO%"=="KLUCE" for %%d in ("%~dp0KLUCE") do set "KLUCE=%%~fd"
for %%d in ("%KLUCE%\..\VYDANIE") do set "VYD=%%~fd"

echo.
echo  ORCHIDEA – podpis novej verzie pre domáce krabičky
echo  --------------------------------------------------
echo.

rem --- 1. kluce, program, GitHub CLI
if not exist "%KLUCE%\kanal-tajne-kluce.dpapi" goto bezklucov
set "ZBERAC="
for %%z in ("%KLUCE%\..\ZBER_MERANI\orchidea-zberac.exe" "%KLUCE%\orchidea-zberac.exe" "%KLUCE%\..\orchidea-zberac.exe") do if not defined ZBERAC if exist "%%~z" set "ZBERAC=%%~fz"
if not defined ZBERAC goto nieje
rem findstr v programe (.exe) text nenajde, ked je "riadok" dlhsi ako 8191 bajtov - preto PowerShell
powershell -NoProfile -NonInteractive -Command "if ([IO.File]::ReadAllText($env:ZBERAC, [Text.Encoding]::GetEncoding(28591)).Contains('--domace-podpis <')) { exit 0 } else { exit 1 }" >nul 2>&1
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
for /f "usebackq tokens=1,* delims==" %%a in ("%SUBOR%") do if /i "%%a"=="commit" set "COMMIT=%%b"
if not defined COMMIT goto bezcommitu
set "SHA="
for /f "usebackq delims=" %%c in (`gh api "repos/%REPO%/commits/!COMMIT!" --jq .sha 2^>nul`) do if not defined SHA set "SHA=%%c"
if not defined SHA goto zlycommit
if not "!SHA:~40!"=="" goto zlycommit
echo  Commit: !SHA!

rem --- 3. baliky z behov CI tohto commitu a subory, ktore su teraz vo vydaniach
set "CAS="
for /f "usebackq delims=" %%d in (`powershell -NoProfile -NonInteractive -Command "Get-Date -Format yyyyMMdd-HHmmss"`) do set "CAS=%%d"
if not defined CAS set "CAS=%RANDOM%%RANDOM%"
set "PRAC=%VYD%\podpis-doma-%CAS%"
mkdir "%PRAC%\baliky"
if not exist "%PRAC%\baliky" goto chyba
set "ZNACKY="
set "VYNECHANE="
call :priprav aktualizacia-klic sklenik.yml aktualizacia-klic-aarch64 aktualizacia-zavadzanie-aarch64
if errorlevel 1 goto chyba
call :priprav aktualizacia-zberac zostavenie.yml aktualizacia-zberac-windows
if errorlevel 1 goto chyba
rem obraz karty (H508): popis z behu CI, k nemu zip a popis z vydania
call :priprav obraz-skusobny sklenik.yml popis-obrazu
if errorlevel 1 set "VYNECHANE=!VYNECHANE! obraz-skusobny"
if not defined ZNACKY goto nicnove

rem --- 4. podpis (program skontroluje commit, cas zostavenia a kazdy subor; pri chybe nepodpise nic)
echo  Podpisujem ...
"%ZBERAC%" --domace-podpis "%KLUCE%" !SHA! "%PRAC%\baliky" "%PRAC%\podpisy" > "%PRAC%\zaznam.txt" 2>&1
set "STAV=!ERRORLEVEL!"
type "%PRAC%\zaznam.txt"
if not "!STAV!"=="0" goto chyba

rem --- 5. kontrola este pred nahratim: podpis musi sediet so subormi, ktore su naozaj vo vydani
set "ZLE="
for %%v in (%ZNACKY%) do (
  copy /y "%PRAC%\podpisy\%%v\*.podpis" "%PRAC%\vydania\%%v\" >nul
  "%ZBERAC%" --domace-over "%PRAC%\vydania\%%v" > "%PRAC%\kontrola-%%v.txt" 2>&1
  set "STAV=!ERRORLEVEL!"
  type "%PRAC%\kontrola-%%v.txt"
  if not "!STAV!"=="0" set "ZLE=1"
)
if defined ZLE goto nesedi

rem --- 6. nahratie podpisov a kontrola, ze na GitHube su tie iste
set "ZLE="
for %%v in (%ZNACKY%) do (
  call :nahraj %%v
  if errorlevel 1 set "ZLE=1"
  if errorlevel 2 set "ZLE=2"
)
if "%ZLE%"=="2" goto nesedi
if defined ZLE goto chyba
echo.
echo  HOTOVO. Podpisy sú na GitHube. Server si novú verziu vezme sám do pár minút,
echo  potom PC a krabičky. Obraz karty stiahne zberač, keď mu to vlákno A povie.
if defined VYNECHANE echo  POZOR, bez podpisu ostalo:!VYNECHANE!
echo  Napíš vláknu A: „podpísané“.
set "KOD=0"
goto koniec

rem ------------------------------------------------------------------------------------------------------------
:cielvydania
set "CIEL="
for /f "usebackq delims=" %%t in (`gh release view %1 -R %REPO% --json targetCommitish --jq .targetCommitish 2^>nul`) do set "CIEL=%%t"
exit /b 0

rem :nahraj (znacka vydania) - 0 = nahrate a overene, 1 = chyba, 2 = vydanie sa medzitym zmenilo
:nahraj
call :cielvydania %1
if not "!CIEL!"=="!SHA!" exit /b 2
set "NAHRATE=0"
for /f "delims=" %%p in ('dir /b /a-d "%PRAC%\podpisy\%1\*.podpis" 2^>nul') do (
  echo  Nahrávam %%p ...
  gh release upload %1 "%PRAC%\podpisy\%1\%%p" -R %REPO% --clobber
  if errorlevel 1 exit /b 1
  gh release download %1 -R %REPO% -p "%%p" -D "%PRAC%\spat\%1"
  if errorlevel 1 exit /b 1
  fc /b "%PRAC%\podpisy\%1\%%p" "%PRAC%\spat\%1\%%p" >nul
  if errorlevel 1 exit /b 1
  set /a NAHRATE+=1
)
if "!NAHRATE!"=="0" exit /b 1
exit /b 0

rem :priprav (znacka vydania) (postup CI) (balik) [druhy balik] - stiahne baliky z behu CI a subory vydania
:priprav
call :cielvydania %1
if not "!CIEL!"=="!SHA!" (
  echo  %1: vydanie na GitHube je z iného commitu alebo ešte nie je – vynechávam.
  set "VYNECHANE=!VYNECHANE! %1"
  exit /b 0
)
set "BEH="
for /f "usebackq delims=" %%r in (`gh run list -R %REPO% --workflow %2 --commit !SHA! --branch main --event push --limit 1 --json databaseId --jq ".[0].databaseId" 2^>nul`) do set "BEH=%%r"
if not defined BEH (
  echo  CHYBA: %1: beh CI pre tento commit som nenašiel.
  exit /b 1
)
set "BEHSHA="
for /f "usebackq delims=" %%s in (`gh run view !BEH! -R %REPO% --json headSha --jq .headSha 2^>nul`) do set "BEHSHA=%%s"
if not "!BEHSHA!"=="!SHA!" (
  echo  CHYBA: %1: beh CI !BEH! nie je z tohto commitu.
  exit /b 1
)
echo  %1: sťahujem balíky z behu CI !BEH! ...
gh run download !BEH! -R %REPO% -n %3 -D "%PRAC%\baliky"
if errorlevel 1 exit /b 1
if not "%~4"=="" (
  gh run download !BEH! -R %REPO% -n %4 -D "%PRAC%\baliky"
  if errorlevel 1 echo  POZOR: balík %4 v behu CI nie je.
)
gh release download %1 -R %REPO% -p "aktualizacia-*.tar.gz" -p "sklenik-rpi.zip" -p "popis-obrazu.txt" -D "%PRAC%\vydania\%1"
if errorlevel 1 exit /b 1
set "ZNACKY=!ZNACKY! %1"
exit /b 0

rem ------------------------------------------------------------------------------------------------------------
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
echo  CHYBA: chýba program GitHub CLI ^(gh^). Jednorazovo v príkazovom riadku:
echo    winget install --id GitHub.cli -e     a potom     gh auth login
goto koniec

:neprihlaseny
echo  CHYBA: GitHub CLI nie je prihlásený. Spusti v príkazovom riadku:  gh auth login
goto koniec

:bezcommitu
echo  CHYBA: chýba VYDANIE.TXT s riadkom commit=... ^(%VYD%^). Napíš vláknu A.
goto koniec

:zlycommit
echo  CHYBA: commit zo súboru VYDANIE.TXT na GitHube nie je, alebo nejde internet.
goto koniec

:nicnove
echo.
echo  Nič som nepodpísal: vydania na GitHube nie sú z commitu vo VYDANIE.TXT.
echo  Beží ešte CI, alebo medzitým vyšla novšia verzia. Napíš vláknu A.
goto koniec

:nesedi
echo.
echo  CHYBA: podpis nesedí s vydaním na GitHube ^(medzitým sa asi zmenilo^).
echo  Ďalší podpis som nenahral. Krabičky ostávajú na terajšej verzii. Napíš vláknu A.
goto koniec

:chyba
echo.
echo  Podpis sa nedokončil, prečítaj si text vyššie. Krabičky ostávajú na terajšej
echo  verzii, nič sa nepokazilo. Skús to znova, alebo napíš vláknu A.

:koniec
echo.
pause
exit /b %KOD%
