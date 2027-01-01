@echo off
title ORCHIDEA - obrazky z karty do pocitaca
setlocal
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
echo  Ukladam obrazky z karty do pocitaca. Na kartu sa nic nezapisuje ...
if exist "%PAMAT%\PLAGATY\" robocopy "%PAMAT%\PLAGATY" "%SKLAD%\PLAGATY" *.jpg *.png /S %LENNOVE% %VOLBY%
if errorlevel 8 goto CHYBA
if exist "%PAMAT%\POZADIA\" robocopy "%PAMAT%\POZADIA" "%SKLAD%\POZADIA" *.jpg *.png /S %LENNOVE% %VOLBY%
if errorlevel 8 goto CHYBA

call :POCET PLAGATOV "%PAMAT%\PLAGATY"
call :POCET POZADI "%PAMAT%\POZADIA"
call :POCET PLAGATOVPC "%SKLAD%\PLAGATY"
call :POCET POZADIPC "%SKLAD%\POZADIA"
if %PLAGATOVPC% LSS %PLAGATOV% goto CHYBA
if %POZADIPC% LSS %POZADI% goto CHYBA
echo.
echo  HOTOVO. Karta %KARTA% ostala bez zmeny.
echo    plagatov na karte:          %PLAGATOV%,  v pocitaci spolu %PLAGATOVPC%
echo    velkych obrazkov na karte:  %POZADI%,  v pocitaci spolu %POZADIPC%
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

:POCET
set "%1=0"
if not exist "%~2\" goto :eof
for /f %%N in ('dir /b /s /a-d "%~2\*.jpg" "%~2\*.png" 2^>nul ^| find /c /v ""') do set "%1=%%N"
goto :eof
