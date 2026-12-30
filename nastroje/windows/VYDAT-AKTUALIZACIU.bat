@echo off
rem ============================================================================================================
rem ORCHIDEA - vydanie aktualizacie pre krabicky u pouzivatela JEDNYM DVOJKLIKOM (vlakno E, 25. 12. 2026)
rem
rem Co robi: stiahne z GitHubu balik krabicky a zberac z behov CI pre zadany commit, podpise vydanie tajnym klucom
rem z priecinka KLUCE (kluc nikam neodchadza), overi ho ako krabicka, nahradi vydanie na GitHube a skontroluje
rem pocet a velkosti suborov vydania. Na disku nic nemaze - kazde spustenie ma novy priecinok vydanie-DATUM-CAS.
rem
rem Spustenie:  dvojklik             = skusobny kanal (pouzivatel-skuska, predbezne vydanie)
rem             VYDAT-AKTUALIZACIU.bat stabilny   = stabilny kanal (pouzivatel-stabilne) - opyta sa Ano/Nie
rem             Commit (alebo cisla behov) je v subore VYDANIE.TXT vedla skriptu:
rem               commit=<plny alebo kratky hash>          (vlakno A ho napise)
rem               alebo beh_karta=<cislo> a beh_zostavenie=<cislo>
rem Jednorazova priprava (raz na PC): pozri docs/kanal-pouzivatel.md, cast "Vydanie jednym dvojklikom".
rem   1. Prikazovy riadok: winget install --id GitHub.cli -e      (oficialny GitHub CLI)
rem   2. Zavriet a otvorit novy prikazovy riadok:  gh auth login   -> GitHub.com -> HTTPS -> Login with a web browser
rem ============================================================================================================
setlocal EnableExtensions EnableDelayedExpansion
chcp 65001 >nul
set "REPO=tarzanislav/orchidea"
set "TU=%~dp0"
set "KANAL=skuska"
if /i "%~1"=="stabilny" set "KANAL=stabilny"

rem --- 1. GitHub CLI -----------------------------------------------------------------------------------------
where gh >nul 2>&1
if errorlevel 1 (
  echo CHYBA: chyba program GitHub CLI ^(gh^). Jednorazovo: winget install --id GitHub.cli -e  a potom  gh auth login
  goto koniec
)
gh auth status >nul 2>&1
if errorlevel 1 (
  echo CHYBA: GitHub CLI nie je prihlaseny. Spusti v prikazovom riadku:  gh auth login
  goto koniec
)

rem --- 2. kanal a potvrdenie -----------------------------------------------------------------------------------
if "%KANAL%"=="stabilny" (
  set "ZNACKA=pouzivatel-stabilne"
  set "NAZOV=Kanál používateľa – stabilný"
  set "PRED="
  choice /c AN /m "Naozaj vydat do STABILNEHO kanala (krabicky rodin) - A = ano, N = nie"
  if errorlevel 2 goto koniec
) else (
  set "ZNACKA=pouzivatel-skuska"
  set "NAZOV=Kanál používateľa – skúška"
  set "PRED=--prerelease"
)

rem --- 3. behy CI ----------------------------------------------------------------------------------------------
set "COMMIT=" & set "BEH_KARTA=" & set "BEH_ZOST="
if exist "%TU%VYDANIE.TXT" for /f "usebackq tokens=1,* delims==" %%a in ("%TU%VYDANIE.TXT") do (
  if /i "%%a"=="commit" set "COMMIT=%%b"
  if /i "%%a"=="beh_karta" set "BEH_KARTA=%%b"
  if /i "%%a"=="beh_zostavenie" set "BEH_ZOST=%%b"
)
if not defined BEH_KARTA if not defined COMMIT (
  echo CHYBA: v VYDANIE.TXT chyba riadok commit=... ^(alebo beh_karta= a beh_zostavenie=^). Napis vlaknu A.
  goto koniec
)
rem gh run list --commit chce plny hash - kratky sa rozvinie cez GitHub
if defined COMMIT for /f "usebackq delims=" %%c in (`gh api repos/%REPO%/commits/%COMMIT% --jq .sha`) do set "COMMIT=%%c"
if not defined BEH_KARTA for /f "usebackq delims=" %%r in (`gh run list -R %REPO% --commit %COMMIT% --workflow sklenik.yml --status success --limit 1 --json databaseId --jq ".[0].databaseId"`) do set "BEH_KARTA=%%r"
if not defined BEH_ZOST for /f "usebackq delims=" %%r in (`gh run list -R %REPO% --commit %COMMIT% --workflow zostavenie.yml --limit 1 --json databaseId --jq ".[0].databaseId"`) do set "BEH_ZOST=%%r"
if not defined BEH_KARTA (
  echo CHYBA: pre commit %COMMIT% nie je uspesny beh "univerzalna karta". Napis vlaknu A.
  goto koniec
)
if not defined BEH_ZOST (
  echo CHYBA: pre commit %COMMIT% nie je beh "Zostavenie a skusky". Napis vlaknu A.
  goto koniec
)
for /f "usebackq delims=" %%s in (`gh run view %BEH_KARTA% -R %REPO% --json headSha --jq .headSha`) do set "SHA=%%s"
echo Kanal: %ZNACKA%   commit: %SHA%   behy: karta %BEH_KARTA%, zostavenie %BEH_ZOST%

rem --- 4. novy pracovny priecinok a stiahnutie -----------------------------------------------------------------
for /f "usebackq delims=" %%d in (`powershell -NoProfile -Command "Get-Date -Format yyyyMMdd-HHmmss"`) do set "CAS=%%d"
set "PRAC=%TU%vydanie-%CAS%"
set "BALIKY=%PRAC%\baliky"
set "VYSTUP=%PRAC%\kanal-%KANAL%"
set "ZAZNAM=%PRAC%\zaznam.txt"
mkdir "%BALIKY%" || goto koniec
echo Stahujem balik krabicky a zberac ...
gh run download %BEH_KARTA% -R %REPO% -n aktualizacia-klic-aarch64 -D "%BALIKY%" || (echo CHYBA: stiahnutie balika krabicky zlyhalo. & goto koniec)
gh run download %BEH_ZOST% -R %REPO% -n aktualizacia-zberac-windows -D "%BALIKY%" || (echo CHYBA: stiahnutie zberaca zlyhalo. & goto koniec)
set "ZBERAC=%BALIKY%\zberac-windows-x86_64\orchidea-zberac.exe"
if not exist "%ZBERAC%" (echo CHYBA: v stiahnutom zberaci chyba orchidea-zberac.exe. & goto koniec)
if not exist "%BALIKY%\klic-aarch64\popis.txt" (echo CHYBA: v baliku chyba klic-aarch64\popis.txt. & goto koniec)

rem --- 5. tajny kluc (len z priecinka KLUCE na tomto PC) -------------------------------------------------------
set "KLUC="
for %%k in ("%TU%..\KLUCE\kanal-pouzivatel-tajny.txt" "%TU%..\..\KLUCE\kanal-pouzivatel-tajny.txt" "%TU%KLUCE\kanal-pouzivatel-tajny.txt") do if not defined KLUC if exist "%%~k" set "KLUC=%%~fk"
if not defined KLUC (echo CHYBA: nenasiel som KLUCE\kanal-pouzivatel-tajny.txt vedla priecinka VYDANIE. & goto koniec)

rem --- 6. podpis a kontrola ako krabicka -----------------------------------------------------------------------
echo Podpisujem ...
"%ZBERAC%" --kanal-vydanie "%KLUC%" "%BALIKY%\klic-aarch64" "%VYSTUP%" %KANAL% > "%ZAZNAM%" 2>&1
if errorlevel 1 (type "%ZAZNAM%" & echo CHYBA pri podpise - na GitHub sa nic nenahralo. & goto koniec)
"%ZBERAC%" --kanal-over "%VYSTUP%" >> "%ZAZNAM%" 2>&1
if errorlevel 1 (type "%ZAZNAM%" & echo CHYBA: podpisane vydanie nepreslo kontrolou - na GitHub sa nic nenahralo. & goto koniec)
type "%ZAZNAM%"

rem --- 7. vydanie na GitHube (stare vydanie s rovnakou znackou sa nahradi) ------------------------------------
set "SUBORY="
set /a POCET=0
for %%f in ("%VYSTUP%\*") do (set SUBORY=!SUBORY! "%%~ff" & set /a POCET+=1)
gh release view %ZNACKA% -R %REPO% >nul 2>&1
if not errorlevel 1 (
  echo Mazem stare vydanie %ZNACKA% na GitHube ...
  gh release delete %ZNACKA% -R %REPO% --yes --cleanup-tag || (echo CHYBA: stare vydanie sa nedalo zmazat. & goto koniec)
)
echo Nahravam %POCET% suborov do vydania %ZNACKA% ...
gh release create %ZNACKA% -R %REPO% %PRED% --target %SHA% --title "%NAZOV%" --notes "Podpísané vydanie kanála (%ZNACKA%), commit %SHA%." !SUBORY! || (echo CHYBA: vytvorenie vydania zlyhalo. & goto koniec)

rem --- 8. kontrola vydania: mena a velkosti ako na disku ------------------------------------------------------
gh release view %ZNACKA% -R %REPO% --json assets > "%PRAC%\na-githube.json"
powershell -NoProfile -Command "$m = Get-ChildItem -File '%VYSTUP%' | ForEach-Object { '{0} {1}' -f $_.Name, $_.Length } | Sort-Object; $g = (Get-Content -Raw '%PRAC%\na-githube.json' | ConvertFrom-Json).assets | ForEach-Object { '{0} {1}' -f $_.name, $_.size } | Sort-Object; if (Compare-Object $m $g) { Write-Host 'CHYBA: subory na GitHube sa nezhoduju s diskom:'; Compare-Object $m $g | Format-Table -AutoSize; exit 1 } else { Write-Host ('Kontrola: na GitHube {0} suborov, mena aj velkosti sedia.' -f @($g).Count) }"
if errorlevel 1 goto koniec
echo.
echo HOTOVO - vydanie %ZNACKA% je na GitHube: https://github.com/%REPO%/releases/tag/%ZNACKA%
echo Napis vlaknu A: "vydane" - overi ho zvonku.
:koniec
echo.
pause
