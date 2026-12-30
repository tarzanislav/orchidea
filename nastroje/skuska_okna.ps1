# Samotest okna ORCHIDEA vo Windows (CI): skutočné okno s WebView2 sa otvorí, stránka sa spýta motora, snímka obrazovky.
# S -Zberac je to okno zberača (--zberac) nad vymysleným priečinkom meraní, ktorý si samotest vytvorí.
param([Parameter(Mandatory)][string]$Program, [Parameter(Mandatory)][string]$Kam, [switch]$Zberac)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Kam | Out-Null
$env:ORCHIDEA_STAHOVAC_PRIECINOK = Join-Path $Kam 'app'
$meno = if ($Zberac) { 'zberac' } else { 'okno' }
$vysledok = Join-Path $Kam "samotest-$meno.txt"
$argumenty = @('--samotest', "`"$vysledok`"")
if ($Zberac) { $argumenty = @('--zberac') + $argumenty }
$p = Start-Process -FilePath (Resolve-Path $Program) -ArgumentList $argumenty -PassThru
$konci = (Get-Date).AddSeconds(60)
while (-not (Test-Path $vysledok) -and (Get-Date) -lt $konci -and -not $p.HasExited) { Start-Sleep -Milliseconds 300 }
Start-Sleep -Seconds 3
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$o = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$b = New-Object System.Drawing.Bitmap $o.Width, $o.Height
[System.Drawing.Graphics]::FromImage($b).CopyFromScreen($o.Location, [System.Drawing.Point]::Empty, $o.Size)
$b.Save((Join-Path $Kam "$meno.png"))
# zmenšená snímka aj do výpisu (base64) – dá sa pozrieť bez sťahovania artefaktu; je na nej len vymyslený program
$m = New-Object System.Drawing.Bitmap $b, ([int]($o.Width * 0.75)), ([int]($o.Height * 0.75))
$prud = New-Object System.IO.MemoryStream
$m.Save($prud, [System.Drawing.Imaging.ImageFormat]::Jpeg)
Write-Output "SNIMKA $([Convert]::ToBase64String($prud.ToArray()))"
if (-not $p.WaitForExit(30000)) { $p.Kill(); throw 'okno sa samo nezatvorilo' }
if (-not (Test-Path $vysledok)) { throw "samotest nezapísal výsledok (kód $($p.ExitCode))" }
$t = Get-Content $vysledok -Raw
Write-Output $t
if ($t -notmatch 'samotest: ok') { throw 'samotest okna zlyhal' }
