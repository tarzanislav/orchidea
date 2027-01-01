$ErrorActionPreference='Stop'
$r='C:\rpi test'; mkdir $r -Force | Out-Null; Copy-Item OPRAV-KARTU.bat $r
$env:APPDATA='C:\app data'; $z="$env:APPDATA\ORCHIDEA\ZALOHA-KARIET"
function Spust { $v = ("`r`n" | cmd /c "`"$r\OPRAV-KARTU.bat`"") -join "`n"; Write-Host "-----`n$v"; $v }
function Over($p,$t){ if(-not $p){ throw "CHYBA: $t" } else { Write-Host "ok  $t" } }
Over ((Spust) -match 'Nenasiel som kartu') 'bez karty'
$k='C:\k'; mkdir $k | Out-Null; Set-Content "$k\sklenik-obraz.txt" x; Set-Content "$k\kernel8.img" x
$prazdny="# obraz`r`nzberac=9999`r`n" + ("#" * 4000); [IO.File]::WriteAllText("$k\sklenik.txt",$prazdny)
subst M: $k
Over ((Spust) -match 'nema nedokonceny') 'bez zalohy'
$a="$z\karta-6B0C6D24\2027-01-01_23-13-19\1-oddiel"; $b="$z\karta-11112222\2027-01-01_23-16-00\1-oddiel"; $c="$z\ina-33334444\2026-12-01_10-00-00\1-oddiel"
mkdir $a,$b,$c | Out-Null
[IO.File]::WriteAllText("$a\SKLENIK.TXT","# nastavenie`nmeno=skuska`nzberac=0123abcd`n"); [IO.File]::WriteAllText("$a\POLOHA.TXT","p")
[IO.File]::WriteAllText("$b\SKLENIK.TXT",$prazdny); [IO.File]::WriteAllText("$c\SKLENIK.TXT","zberac=ffff`n")
Set-Content "$z\NEDOKONCENA.TXT" "priecinok=$b"
Move-Item "$z\karta-6B0C6D24" C:\odlozene; Over ((Spust) -match 'nenasiel, nic som nemenil') 'bez spravnej zalohy'; Move-Item C:\odlozene "$z\karta-6B0C6D24"
(Get-Item "$k\sklenik.txt").IsReadOnly=$true
Over ((Spust) -match 'HOTOVO. Karta ma') 'doplnene'
Over ((Get-FileHash "$k\sklenik.txt").Hash -eq (Get-FileHash "$a\SKLENIK.TXT").Hash) 'spravna zaloha'
Over ((Test-Path "$k\POLOHA.TXT") -and -not (Test-Path "$k\API-TOKENY.TXT")) 'len co v zalohe je'
Over (-not (Test-Path "$z\NEDOKONCENA.TXT")) 'nedokoncena prec'
Over ((Spust) -match 'nema nedokonceny') 'druhykrat nic'
Write-Host 'VSETKO V PORIADKU'
