# Skúška prehrávača bez človeka (CI): prehrá umelý film, výsledok a dva pohľady na obrazovku vypíše (base64 JPEG).
param([Parameter(Mandatory)][string]$Program, [Parameter(Mandatory)][string]$Film, [Parameter(Mandatory)][string]$Kam, [switch]$Hdr, [switch]$Pruhy)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
New-Item -ItemType Directory -Force $Kam | Out-Null
$subor = Join-Path $Kam 'vysledok.txt'

function Pohlad {
  $r = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $b = New-Object System.Drawing.Bitmap $r.Width, $r.Height
  $g = [System.Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($r.Location, [System.Drawing.Point]::Empty, $r.Size)
  $g.Dispose()
  $b
}

$p = Start-Process -FilePath (Resolve-Path $Program) -ArgumentList $(if ($Hdr) { '--sam-hdr' } elseif ($Pruhy) { '--sam-pruhy' } else { '--sam' }), "`"$(Resolve-Path $Film)`"", "`"$subor`"" -PassThru
$znamenie = Join-Path $Kam 'vysledok.hra'
for ($i = 0; $i -lt 600 -and -not (Test-Path $znamenie) -and -not $p.HasExited; $i++) { Start-Sleep -Milliseconds 100 }
$a = Pohlad
Start-Sleep -Milliseconds 700
$b = Pohlad
$znamenie = Join-Path $Kam 'vysledok.roh'
for ($i = 0; $i -lt 300 -and -not (Test-Path $znamenie) -and -not $p.HasExited; $i++) { Start-Sleep -Milliseconds 100 }
$c = Pohlad
if (-not $p.WaitForExit(90000)) { $p.Kill(); Write-Output 'program sa sám neskončil' }
if (Test-Path $subor) { Get-Content $subor -Encoding utf8 } else { throw "výsledok chýba (kód $($p.ExitCode))" }

# stred obrazovky: film musí byť vidno (farebný) a hýbať sa. Umelý film mení za 0,7 s len 3 až 9 % plochy, stojaci
# obraz nič; mriežka je preto hustá (1 600 bodov, pri 400 bodoch vyšlo raz 1,75 % a raz 4,5 % z tej istej plochy)
$farebnych = 0; $inych = 0; $n = 0
for ($r = 0; $r -lt 40; $r++) { for ($s = 0; $s -lt 40; $s++) {
  $y = 0.3 + $r / 100; $x = 0.3 + $s / 100
  $k = $a.GetPixel([int]($a.Width * $x), [int]($a.Height * $y)); $d = $b.GetPixel([int]($b.Width * $x), [int]($b.Height * $y))
  $n++
  if ($k.GetSaturation() -gt 0.5 -and $k.GetBrightness() -gt 0.1) { $farebnych++ }
  if ([Math]::Abs($k.R - $d.R) + [Math]::Abs($k.G - $d.G) + [Math]::Abs($k.B - $d.B) -gt 60) { $inych++ }
} }
Write-Output "pohľad: farebných bodov $farebnych z $n, zmenených o 0,7 s $inych"
foreach ($x in @(@('A', $a), @('B', $b), @('C', $c))) {
  $m = New-Object System.Drawing.Bitmap $x[1], ([int]($x[1].Width / 2)), ([int]($x[1].Height / 2))
  $prud = New-Object System.IO.MemoryStream
  $m.Save($prud, [System.Drawing.Imaging.ImageFormat]::Jpeg)
  Write-Output "SNIMKA $($x[0]) $([Convert]::ToBase64String($prud.ToArray()))"
}
if ($p.ExitCode -ne 0) { throw "skúška neprešla (kód $($p.ExitCode))" }
# film v HDR prevedie na bežnú obrazovku systém, sýtosť farieb potom nič nehovorí
if ((-not $Hdr -and $farebnych -lt $n / 2) -or $inych -lt $n / 100) { throw 'film pod stránkou nevidno' }
