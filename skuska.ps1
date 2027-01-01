$ErrorActionPreference='Stop'
$r='C:\rpi test'; $z="$r\ZBER_MERANI"
mkdir "$z\_setric-pozadia","$z\_setrice\les","$z\_setrice\balicky" -Force | Out-Null
1..5 | % { Set-Content "$z\_setric-pozadia\tmdb-f-$_.jpg" "t$_" }; Set-Content "$z\_setric-pozadia\ZOZNAM.TXT" z
1..3 | % { Set-Content "$z\_setrice\les\$_.jpg" "s$_" }; Set-Content "$z\_setrice\les\ZOZNAM.TXT" z; Set-Content "$z\_setrice\balicky\x.zip" z
Copy-Item OBRAZKY-NA-KARTU.bat $r
function Karta($n){ $k="C:\$n"; mkdir "$k\ORCHIDEA\NASTAVENIA\S3","$k\ORCHIDEA\PAMAT\S3" -Force | Out-Null; Set-Content "$k\ORCHIDEA\NASTAVENIA\S3\x" 'nastavenie'; $k }
function Spust { $v = ("`r`n" | cmd /c "`"$r\OBRAZKY-NA-KARTU.bat`"") -join "`n"; Write-Host "-----`n$v"; $v }
function Over($p,$t){ if(-not $p){ throw "CHYBA: $t" } else { Write-Host "ok  $t" } }
Over ((Spust) -match 'som nenasiel') 'bez karty'
$a=Karta a; mkdir "$a\ORCHIDEA\PAMAT\PLAGATY\0","$a\ORCHIDEA\PAMAT\PLAGATY\f","$a\ORCHIDEA\PAMAT\POZADIA" -Force | Out-Null
Set-Content "$a\ORCHIDEA\PAMAT\PLAGATY\0\aa.jpg" 'z karty A'; Set-Content "$a\ORCHIDEA\PAMAT\PLAGATY\f\bb.png" 'logo'; Set-Content "$a\ORCHIDEA\PAMAT\PLAGATY\STAV.TXT" 'A'; Set-Content "$a\ORCHIDEA\PAMAT\POZADIA\p.jpg" 'p'
(Get-Item "$a\ORCHIDEA\PAMAT\PLAGATY\0\aa.jpg").LastWriteTime='2026-12-20 10:00'
subst K: $a
$v=Spust; Over ($v -match 'HOTOVO' -and $v -match 'plagatov:\s+2' -and $v -match 'filmov:\s+5 a 1' -and $v -match 'setricov:\s+3') 'karta A: ulozi a doplni'
Over (-not (Test-Path "$r\OBRAZKY-KRABICIEK\PLAGATY\STAV.TXT")) 'STAV.TXT sa neprenasa'
Over (-not (Test-Path "$a\ORCHIDEA\PAMAT\SETRICE\balicky")) 'zipy sa neprenasaju'
subst K: /D
$b=Karta b; mkdir "$b\ORCHIDEA\PAMAT\PLAGATY\0" -Force | Out-Null; Set-Content "$b\ORCHIDEA\PAMAT\PLAGATY\0\aa.jpg" 'vlastny B'; Set-Content "$b\ORCHIDEA\PAMAT\PLAGATY\0\cc.jpg" 'len B'
subst K: $b
$v=Spust; Over ($v -match 'HOTOVO' -and $v -match 'plagatov:\s+3') 'karta B: dostane plagaty z A'
Over ((Get-Content "$b\ORCHIDEA\PAMAT\PLAGATY\0\aa.jpg") -eq 'vlastny B') 'existujuci subor sa neprepise'
Over (Test-Path "$r\OBRAZKY-KRABICIEK\PLAGATY\0\cc.jpg") 'sklad sa rozsiril'
Over ((Get-Content "$b\ORCHIDEA\NASTAVENIA\S3\x") -eq 'nastavenie') 'nastavenia nedotknute'
Remove-Item "$b\ORCHIDEA\PAMAT" -Recurse -Force
$v=Spust; Over ($v -match 'HOTOVO' -and $v -match 'plagatov:\s+3' -and $v -match 'setricov:\s+3') 'prazdna karta po prepise dostane vsetko'
Over ((Get-Item "$b\ORCHIDEA\PAMAT\PLAGATY\0\aa.jpg").LastWriteTime.Year -eq 2026) 'cas pouzitia ostal'
$v=Spust; Over ($v -match 'HOTOVO') 'druhe spustenie bez zmeny'
subst L: $a; Over ((Spust) -match 'naraz K: a L:') 'dve karty naraz'; subst L: /D
Set-Content "$b\SKLENIK.TXT" x; Over ((Spust) -match 'som nenasiel') 'prvy oddiel sa preskoci'
Write-Host 'VSETKO V PORIADKU'
