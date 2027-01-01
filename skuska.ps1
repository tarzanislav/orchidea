$ErrorActionPreference='Stop'
$r='C:\rpi test'; mkdir "$r" -Force | Out-Null; Copy-Item OBRAZKY-Z-KARTY.bat $r
function Spust { $v = ("`r`n" | cmd /c "`"$r\OBRAZKY-Z-KARTY.bat`"") -join "`n"; Write-Host "-----`n$v"; $v }
function Over($p,$t){ if(-not $p){ throw "CHYBA: $t" } else { Write-Host "ok  $t" } }
Over ((Spust) -match 'som nenasiel') 'bez karty'
$a='C:\a'; mkdir "$a\ORCHIDEA\NASTAVENIA","$a\ORCHIDEA\PAMAT\PLAGATY\0","$a\ORCHIDEA\PAMAT\PLAGATY\f","$a\ORCHIDEA\PAMAT\POZADIA","$a\ORCHIDEA\PAMAT\S3" -Force | Out-Null
Set-Content "$a\ORCHIDEA\PAMAT\PLAGATY\0\aa.jpg" x; Set-Content "$a\ORCHIDEA\PAMAT\PLAGATY\f\bb.png" x; Set-Content "$a\ORCHIDEA\PAMAT\PLAGATY\STAV.TXT" x; Set-Content "$a\ORCHIDEA\PAMAT\POZADIA\p.jpg" p
function Stav { Get-ChildItem $a -Recurse | % { "$($_.FullName) | $($_.LastWriteTime.Ticks) | $($_.Attributes) | $(if(-not $_.PSIsContainer){(Get-FileHash $_.FullName).Hash})" } }
Start-Sleep 3; $pred=Stav
subst K: $a; $v=Spust
Over ($v -match 'HOTOVO' -and $v -match 'plagatov na karte:\s+2,\s+v pocitaci spolu 2' -and $v -match 'obrazkov na karte:\s+1,') 'ulozene do pocitaca'
$po=Stav; $d=Compare-Object $pred $po; $d | % { Write-Host "ROZDIEL $($_.SideIndicator) $($_.InputObject)" }
Over (-not $d) 'karta bez zmeny'
Over (Test-Path "$r\OBRAZKY-KRABICIEK\PLAGATY\0\aa.jpg") 'v sklade'
Over ((Spust) -match 'HOTOVO') 'druhykrat'
Write-Host 'VSETKO V PORIADKU'
