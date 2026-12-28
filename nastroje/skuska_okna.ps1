# Samotest okna ORCHIDEA vo Windows (CI): skutočné okno s WebView2 sa otvorí, stránka sa spýta motora, snímka obrazovky.
param([Parameter(Mandatory)][string]$Program, [Parameter(Mandatory)][string]$Kam)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Kam | Out-Null
$env:ORCHIDEA_STAHOVAC_PRIECINOK = Join-Path $Kam 'app'
$vysledok = Join-Path $Kam 'samotest.txt'
$p = Start-Process -FilePath (Resolve-Path $Program) -ArgumentList '--samotest', "`"$vysledok`"" -PassThru
$konci = (Get-Date).AddSeconds(60)
while (-not (Test-Path $vysledok) -and (Get-Date) -lt $konci -and -not $p.HasExited) { Start-Sleep -Milliseconds 300 }
Start-Sleep -Seconds 3
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$o = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$b = New-Object System.Drawing.Bitmap $o.Width, $o.Height
[System.Drawing.Graphics]::FromImage($b).CopyFromScreen($o.Location, [System.Drawing.Point]::Empty, $o.Size)
$b.Save((Join-Path $Kam 'okno.png'))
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
