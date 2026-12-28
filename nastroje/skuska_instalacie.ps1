# Skúška inštalátora ORCHIDEA (CI): tichá inštalácia pre používateľa, údaje o programe, spustenie, odinštalovanie.
param([Parameter(Mandatory)][string]$Instalator, [Parameter(Mandatory)][string]$Kam)
$ErrorActionPreference = 'Stop'
$ciel = Join-Path $env:LOCALAPPDATA 'ORCHIDEA'
$p = Start-Process -FilePath $Instalator -ArgumentList '/S' -PassThru -Wait
if ($p.ExitCode -ne 0) { throw "inštalátor skončil kódom $($p.ExitCode)" }
$exe = Join-Path $ciel 'ORCHIDEA.exe'
if (-not (Test-Path $exe)) { throw "program nie je v $ciel" }
$i = (Get-Item $exe).VersionInfo
if ($i.ProductName -ne 'ORCHIDEA' -or -not $i.FileVersion) { throw "údaje o programe chýbajú: $i" }
if (-not (Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter 'ORCHIDEA.lnk')) { throw 'v ponuke Štart nie je odkaz' }
& "$PSScriptRoot/skuska_okna.ps1" $exe $Kam
$u = Start-Process -FilePath (Join-Path $ciel 'uninstall.exe') -ArgumentList '/S' -PassThru -Wait
$konci = (Get-Date).AddSeconds(30)
while ((Test-Path $exe) -and (Get-Date) -lt $konci) { Start-Sleep -Milliseconds 500 }
if (Test-Path $exe) { throw "odinštalovanie program nezmazalo (kód $($u.ExitCode))" }
Write-Output "inštalácia, spustenie aj odinštalovanie v poriadku ($($i.FileVersion))"
