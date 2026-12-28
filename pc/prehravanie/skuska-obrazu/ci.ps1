# Skúška obrazu bez človeka (CI): krátky beh, výsledok a snímky okna do výpisu (base64, dajú sa pozrieť bez artefaktu).
param([Parameter(Mandatory)][string]$Program, [Parameter(Mandatory)][string]$Kam)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Kam | Out-Null
$p = Start-Process -FilePath (Resolve-Path $Program) -ArgumentList '--sam', "`"$Kam`"" -PassThru
if (-not $p.WaitForExit(420000)) { $p.Kill(); Write-Output 'program sa sám neskončil' }
$subor = Join-Path $Kam 'vysledok-skusky-obrazu.txt'
if (Test-Path $subor) { Get-Content $subor -Encoding utf8 } else { throw "výsledok chýba (kód $($p.ExitCode))" }
Get-ChildItem $Kam -Filter 'pohlad-*.txt' | ForEach-Object { Write-Output "$($_.Name): $(Get-Content $_ -Encoding utf8)" }
Add-Type -AssemblyName System.Drawing
Get-ChildItem $Kam -Filter 'snimka-*.bmp' | ForEach-Object {
  $b = New-Object System.Drawing.Bitmap $_.FullName
  $m = New-Object System.Drawing.Bitmap $b, ([int]($b.Width / 2)), ([int]($b.Height / 2))
  $prud = New-Object System.IO.MemoryStream
  $m.Save($prud, [System.Drawing.Imaging.ImageFormat]::Jpeg)
  Write-Output "SNIMKA $($_.BaseName) $([Convert]::ToBase64String($prud.ToArray()))"
}
if ($p.ExitCode -ne 0) { throw "skúška sa nedokončila (kód $($p.ExitCode))" }
