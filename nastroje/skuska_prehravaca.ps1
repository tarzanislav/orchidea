# Prehrávač v programe ORCHIDEA (CI): skutočné okno prehrá umelý film zo súboru, potom film a stanice z vymyslenej
# služby. Snímky obrazovky a výsledok idú do výpisu; je na nich len farebný obrazec.
param([Parameter(Mandatory)][string]$Program, [Parameter(Mandatory)][string]$Filmy, [Parameter(Mandatory)][string]$Kam)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
New-Item -ItemType Directory -Force $Kam | Out-Null
$vysledok = Join-Path $Kam 'samotest.txt'
$vypis = Join-Path $Kam 'sluzba.txt'
$port = 18480
$env:ORCHIDEA_STAHOVAC_PRIECINOK = Join-Path $Kam 'app'
$env:ORCHIDEA_STAHOVAC_SERVER = "http://127.0.0.1:$port"
$env:ORCHIDEA_STAHOVAC_MENO = 'skusobny'
$env:ORCHIDEA_STAHOVAC_HESLO = 'TajneHeslo9'
$env:PYTHONUTF8 = '1'
$sluzba = Start-Process python -PassThru -NoNewWindow -ArgumentList (Join-Path $PSScriptRoot 'skusobna_sluzba.py'), `
  "`"$Filmy/film-siet.mkv`"", "`"$Filmy/vysielanie.ts`"", $port, "`"$vypis`""
# program si zoznamy pýta hneď po spustení; služba musí byť hotová skôr
for ($i = 0; ; $i++) {
  $c = New-Object System.Net.Sockets.TcpClient
  try { $c.Connect('127.0.0.1', $port); break } catch { if ($i -ge 100) { throw 'skúšobná služba sa nespustila' }; Start-Sleep -Milliseconds 100 } finally { $c.Dispose() }
}

function Pohlad($meno) {
  $r = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $b = New-Object System.Drawing.Bitmap $r.Width, $r.Height
  $g = [System.Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($r.Location, [System.Drawing.Point]::Empty, $r.Size)
  $g.Dispose()
  # podiel sýtych bodov: farebný obrazec je pod stránkou naozaj vidno
  $sytych = 0; $n = 0
  for ($y = 0.02; $y -lt 1; $y += 0.04) { for ($x = 0.02; $x -lt 1; $x += 0.04) {
    $k = $b.GetPixel([int]($b.Width * $x), [int]($b.Height * $y)); $n++
    if ($k.GetSaturation() -gt 0.5 -and $k.GetBrightness() -gt 0.1) { $sytych++ }
  } }
  $m = New-Object System.Drawing.Bitmap $b, ([int]($b.Width / 2)), ([int]($b.Height / 2))
  $prud = New-Object System.IO.MemoryStream
  $m.Save($prud, [System.Drawing.Imaging.ImageFormat]::Jpeg)
  Write-Host "POHLAD $meno sýtych $([Math]::Round(100 * $sytych / $n)) %"
  Write-Host "SNIMKA $meno $([Convert]::ToBase64String($prud.ToArray()))"
}

try {
  $p = Start-Process -FilePath (Resolve-Path $Program) -PassThru -ArgumentList '--samotest', "`"$vysledok`"", "`"$(Resolve-Path "$Filmy/film.mkv")`""
  foreach ($z in 'hra', 'cela', 'miesto', 'koniec', 'stanica') {
    $s = [System.IO.Path]::ChangeExtension($vysledok, $z)
    for ($i = 0; $i -lt 600 -and -not (Test-Path $s) -and -not (Test-Path $vysledok) -and -not $p.HasExited; $i++) { Start-Sleep -Milliseconds 100 }
    if (-not (Test-Path $s)) { break }
    Start-Sleep -Milliseconds 1200
    Pohlad $z
  }
  while (-not (Test-Path $vysledok) -and -not $p.HasExited) { Start-Sleep -Milliseconds 300 }
  if (-not $p.WaitForExit(60000)) { $p.Kill(); throw 'program sa po zatvorení okna uprostred filmu neskončil' }
} finally {
  Stop-Process $sluzba -ErrorAction SilentlyContinue
}
if (Test-Path $vypis) { Get-Content $vypis -Encoding utf8 }
if (-not (Test-Path $vysledok)) { throw "samotest nezapísal výsledok (kód $($p.ExitCode))" }
$t = Get-Content $vysledok -Raw -Encoding utf8
Write-Host $t
if ($t -notmatch 'samotest: ok') { throw 'samotest prehrávača zlyhal' }
if ((Get-Content $vypis -Raw -Encoding utf8) -match 'najviac [2-9]') { throw 'program mal na účte viac spojení naraz' }
