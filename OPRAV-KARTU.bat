@echo off
title ORCHIDEA - doplnenie nastaveni na kartu
setlocal
set "ZAL=%APPDATA%\ORCHIDEA\ZALOHA-KARIET"
set "KARTA="
set "DRUHA="
set "ODKIAL="
for %%D in (D E F G H I J K L M N O P Q R S T U V W X Y Z) do call :SKUS %%D:
if not defined KARTA goto NIEJE
if defined DRUHA goto DVE
findstr /R /B /I "zberac=[0-9a-f]" "%KARTA%\sklenik.txt" >nul 2>nul
if not errorlevel 1 goto UZMA
if exist "%ZAL%\karta-6B0C6D24\" for /d %%Z in ("%ZAL%\karta-6B0C6D24\*") do call :ZALOHA "%%~fZ"
if not defined ODKIAL goto BEZZALOHY

echo.
echo  Karta: %KARTA%
echo  Doplnam nastavenia zo zalohy ...
call :DOPLN SKLENIK.TXT
if errorlevel 1 goto CHYBA
call :DOPLN API-TOKENY.TXT
if errorlevel 1 goto CHYBA
call :DOPLN POLOHA.TXT
if errorlevel 1 goto CHYBA
if exist "%ZAL%\NEDOKONCENA.TXT" move /y "%ZAL%\NEDOKONCENA.TXT" "%ZAL%\NEDOKONCENA-VYBAVENA.TXT" >nul
if exist "%ZAL%\NEDOKONCENA.TXT" goto CHYBA
echo.
echo  HOTOVO. Karta ma svoje nastavenia, je v poriadku.
echo  Teraz spusti OBRAZKY-NA-KARTU.bat.
goto KONIEC

:UZMA
echo.
echo  Karta %KARTA% uz nastavenia ma, nic som nemenil.
goto KONIEC
:NIEJE
echo.
echo  Nenasiel som kartu ORCHIDEA. Vytiahni ju, vloz znova a spusti tento subor este raz.
goto KONIEC
:DVE
echo.
echo  Nasiel som dve karty: %KARTA% a %DRUHA%. Nechaj v pocitaci iba jednu a spusti tento subor znova.
goto KONIEC
:BEZZALOHY
echo.
echo  Zalohu nastaveni tejto karty som nenasiel, nic som nemenil. Napis to Claudovi.
goto KONIEC
:CHYBA
echo.
echo  NEDOKONCENE. Nastavenia sa nepodarilo doplnit. Napis to Claudovi.
:KONIEC
echo.
pause
goto :eof

:SKUS
if not exist "%1\sklenik-obraz.txt" goto :eof
if not exist "%1\kernel8.img" goto :eof
if not exist "%1\sklenik.txt" goto :eof
if defined KARTA set "DRUHA=%1"
if not defined KARTA set "KARTA=%1"
goto :eof

:ZALOHA
findstr /R /B /I "zberac=[0-9a-f]" "%~1\1-oddiel\SKLENIK.TXT" >nul 2>nul
if not errorlevel 1 set "ODKIAL=%~1\1-oddiel"
goto :eof

:DOPLN
if not exist "%ODKIAL%\%1" exit /b 0
if exist "%KARTA%\%1" attrib -r -h -s "%KARTA%\%1" >nul 2>nul
copy /b /y "%ODKIAL%\%1" "%KARTA%\%1" >nul
if errorlevel 1 exit /b 1
fc /b "%ODKIAL%\%1" "%KARTA%\%1" >nul
if errorlevel 1 exit /b 1
exit /b 0
