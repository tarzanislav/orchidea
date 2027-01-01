@echo off
title ORCHIDEA - obrazky na kartu alebo kluc
setlocal
set "ZBER=%~dp0ZBER_MERANI"
set "SKLAD=%~dp0OBRAZKY-KRABICIEK"
set "KARTA="
set "DRUHA="
for %%D in (D E F G H I J K L M N O P Q R S T U V W X Y Z) do call :SKUS %%D:
if not defined KARTA goto NIEJE
if defined DRUHA goto DVE
set "PAMAT=%KARTA%\ORCHIDEA\PAMAT"
set "VOLBY=/FFT /R:2 /W:2 /NP /NFL /NDL /NJH /NJS"
set "LENNOVE=/XC /XN /XO"

echo.
echo  Nasiel som kartu alebo kluc ORCHIDEA: %KARTA%
echo  Okno nechaj otvorene, moze to trvat niekolko minut.

echo.
echo  1. Ukladam do pocitaca, co uz karta ma stiahnute ...
if exist "%PAMAT%\PLAGATY\" robocopy "%PAMAT%\PLAGATY" "%SKLAD%\PLAGATY" *.jpg *.png /S %LENNOVE% %VOLBY%
if errorlevel 8 goto CHYBA
if exist "%PAMAT%\POZADIA\" robocopy "%PAMAT%\POZADIA" "%SKLAD%\POZADIA" *.jpg *.png /S %LENNOVE% %VOLBY%
if errorlevel 8 goto CHYBA

echo.
echo  2. Doplnam na kartu, co jej chyba ...
if exist "%SKLAD%\PLAGATY\" robocopy "%SKLAD%\PLAGATY" "%PAMAT%\PLAGATY" *.jpg *.png /S %LENNOVE% %VOLBY%
if errorlevel 8 goto CHYBA
if exist "%SKLAD%\POZADIA\" robocopy "%SKLAD%\POZADIA" "%PAMAT%\POZADIA" *.jpg *.png /S %LENNOVE% %VOLBY%
if errorlevel 8 goto CHYBA
if not exist "%ZBER%\_setric-pozadia\ZOZNAM.TXT" goto BALIKY
robocopy "%ZBER%\_setric-pozadia" "%PAMAT%\POZADIA-TMDB" tmdb-*.jpg %VOLBY%
if errorlevel 8 goto CHYBA
robocopy "%ZBER%\_setric-pozadia" "%PAMAT%\POZADIA-TMDB" ZOZNAM.TXT %VOLBY%
if errorlevel 8 goto CHYBA

:BALIKY
set "ZLE="
if exist "%ZBER%\_setrice\" for /d %%B in ("%ZBER%\_setrice\*") do call :BALIK "%%~fB" "%%~nxB"
if defined ZLE goto CHYBA

call :POCET PLAGATOV "%PAMAT%\PLAGATY"
call :POCET POZADI "%PAMAT%\POZADIA"
call :POCET FILMOV "%PAMAT%\POZADIA-TMDB"
call :POCET SETRICOV "%PAMAT%\SETRICE"
echo.
echo  HOTOVO. Na karte %KARTA% je teraz:
echo    plagatov:            %PLAGATOV%
echo    obrazkov filmov:     %FILMOV% a %POZADI%
echo    obrazkov setricov:   %SETRICOV%
echo  Kartu alebo kluc bezpecne vysun.
goto KONIEC

:NIEJE
echo.
echo  Kartu ani kluc ORCHIDEA som nenasiel. Vytiahni ho, vloz znova a spusti tento subor este raz.
goto KONIEC
:DVE
echo.
echo  Nasiel som naraz %KARTA% a %DRUHA%. Nechaj v pocitaci iba jednu kartu alebo kluc a spusti tento subor znova.
goto KONIEC
:CHYBA
echo.
echo  NEDOKONCENE. Kopirovanie sa nepodarilo cele, nic sa nezmazalo. Napis to Claudovi.
:KONIEC
echo.
pause
goto :eof

:SKUS
if not exist "%1\ORCHIDEA\NASTAVENIA\" goto :eof
if exist "%1\SKLENIK.TXT" goto :eof
if defined KARTA set "DRUHA=%1"
if not defined KARTA set "KARTA=%1"
goto :eof

:BALIK
rem cely balik len vtedy, ked ho karta este nema; ZOZNAM.TXT az nakoniec
if not exist "%~1\ZOZNAM.TXT" goto :eof
if exist "%PAMAT%\SETRICE\%~2\ZOZNAM.TXT" goto :eof
robocopy "%~1" "%PAMAT%\SETRICE\%~2" *.jpg %VOLBY%
if errorlevel 8 set "ZLE=1"
if defined ZLE goto :eof
robocopy "%~1" "%PAMAT%\SETRICE\%~2" ZOZNAM.TXT %VOLBY%
if errorlevel 8 set "ZLE=1"
goto :eof

:POCET
set "%1=0"
if not exist "%~2\" goto :eof
for /f %%N in ('dir /b /s /a-d "%~2\*.jpg" "%~2\*.png" 2^>nul ^| find /c /v ""') do set "%1=%%N"
goto :eof
