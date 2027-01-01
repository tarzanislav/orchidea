# Skúška samočinnej aktualizácie ORCHIDEA (CI, H507): skutočný inštalátor a skutočné okno, skúšobné kľúče, vydania
# z tohto počítača. Stará verzia sa nainštaluje a potom:
#   1. nová verzia nenabehne  -> vráti sa stará a nová sa už neponúkne,
#   2. program sa zavrie      -> nainštaluje sa potichu, prvé spustenie ju potvrdí,
#   3. „Nainštalovať teraz“   -> program sa zavrie a otvorí nová verzia,
#   4. dvojklik hneď po zavretí -> nezabudne sa naň, otvorí sa nová verzia.
param([Parameter(Mandatory)][string]$Stary, [Parameter(Mandatory)][string]$Novy, [Parameter(Mandatory)][long]$CasStary,
  [Parameter(Mandatory)][long]$CasNovy, [Parameter(Mandatory)][string]$Vydavac, [Parameter(Mandatory)][string]$Kam)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Kam | Out-Null
$ciel = Join-Path $env:LOCALAPPDATA 'ORCHIDEA'
$exe = Join-Path $ciel 'ORCHIDEA.exe'
$kopia = Join-Path $ciel 'ORCHIDEA-aktualizacia.exe'
$akt = Join-Path $Kam 'aktualizacia'
$app = Join-Path $Kam 'app'
$zaznam = Join-Path $akt 'zaznam.txt'
$vypis = Join-Path $Kam 'ziadosti.txt'
$port = 18490
$env:ORCHIDEA_SKUSKA_PRIECINOK = $akt
$env:ORCHIDEA_STAHOVAC_PRIECINOK = $app
$env:ORCHIDEA_SKUSOBNA_ZOSTAVA_NEVYDAVAT = "http://127.0.0.1:$port"

function Cakaj([string]$Co, [scriptblock]$Ak, [int]$Sekund = 150) {
  $h = [Diagnostics.Stopwatch]::StartNew()
  while (-not (& $Ak)) {
    if ($h.Elapsed.TotalSeconds -gt $Sekund) {
      if (Test-Path $zaznam) { Get-Content $zaznam | Write-Host }
      Get-Process ORCHIDEA* -ErrorAction SilentlyContinue | Format-Table Id, Name, MainWindowTitle, StartTime | Out-String | Write-Host
      throw "nedočkal som sa: $Co"
    }
    Start-Sleep -Milliseconds 300
  }
  Write-Host ("  {0}: {1:n1} s" -f $Co, $h.Elapsed.TotalSeconds)
}
function Zaznam([string]$Riadok) { (Test-Path $zaznam) -and ((Get-Content $zaznam -ErrorAction SilentlyContinue) -contains $Riadok) }
function Bezi { @(Get-Process ORCHIDEA, ORCHIDEA-aktualizacia -ErrorAction SilentlyContinue).Count }
function Odtlacok { (Get-FileHash $exe -Algorithm SHA256).Hash }
function Nainstaluj([string]$Co) {
  $p = Start-Process -FilePath $Co -ArgumentList '/S' -PassThru -Wait
  if ($p.ExitCode -ne 0) { throw "inštalátor skončil kódom $($p.ExitCode)" }
}
function Okna { @(Get-Process ORCHIDEA -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 }) }
# Zavrie okno ako človek a vráti sa hneď, ako zmizne. Okno, ktoré sa ešte len otvára, povel na zavretie zrejme stratí (beh
# 53147730099), človek by naň klikol až na hotové; preto má program najprv niekoľko sekúnd a povel sa smie zopakovať.
function Zavri {
  Cakaj 'okno programu' { (Okna).Count -eq 1 -and ((Get-Date) - (Okna)[0].StartTime).TotalSeconds -gt 6 }
  for ($i = 1; $i -le 3; $i++) {
    Okna | ForEach-Object { $_.CloseMainWindow() | Out-Null }
    for ($k = 0; $k -lt 50; $k++) {
      if ((Okna).Count -eq 0) { Write-Host "  okno sa zavrelo na $i. pokus"; return }
      Start-Sleep -Milliseconds 100
    }
  }
  Cakaj 'okno sa zavrelo' { (Okna).Count -eq 0 } 5
}
function Cisto {
  Cakaj 'nič nebeží' { (Bezi) -eq 0 }
  Remove-Item -Recurse -Force $akt, $kopia -ErrorAction SilentlyContinue
  Remove-Item Env:ORCHIDEA_SKUSKA_NENABEHNI, Env:ORCHIDEA_SKUSKA_HNED -ErrorAction SilentlyContinue
}

Nainstaluj $Stary
$staryOdtlacok = Odtlacok
# odkaz na ploche si človek zmazal; aktualizácia ho nesmie vrátiť
$odkaz = Join-Path ([Environment]::GetFolderPath('Desktop')) 'ORCHIDEA.lnk'
Remove-Item $odkaz -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $app | Out-Null
Set-Content (Join-Path $app 'moje.txt') 'údaje človeka'
$server = Start-Process $Vydavac -PassThru -NoNewWindow -ArgumentList $port, "`"$Novy`"", 'abc1234', $CasNovy, "`"$vypis`""
try {
  # podpis chvíľu trvá; program by sa pri nedostupnom serveri spýtal znova až o 10 minút
  Cakaj 'skúšobné vydanie je na serveri' {
    $c = New-Object System.Net.Sockets.TcpClient
    try { $c.Connect('127.0.0.1', $port); $true } catch { $false } finally { $c.Dispose() }
  } 60
  Write-Host '1. nová verzia nenabehne'
  $env:ORCHIDEA_SKUSKA_NENABEHNI = $CasNovy
  $env:ORCHIDEA_SKUSKA_HNED = $CasStary
  Start-Process $exe
  Cakaj 'návrat na starú verziu' { Zaznam 'vysledok=vratene' } 300
  if ((Odtlacok) -ne $staryOdtlacok) { throw 'po návrate nie je v počítači stará verzia' }
  if (-not (Zaznam "zlyhane=$CasNovy")) { throw 'zlá verzia nie je zakázaná' }
  Zavri
  Cisto

  Write-Host '2. inštalácia po zavretí programu'
  Start-Process $exe
  Cakaj 'nová verzia je pripravená' { Zaznam 'faza=pripravene' }
  Zavri
  Cakaj 'tichá inštalácia a skúška bez okna' { Zaznam 'faza=prve-spustenie' } 300
  Cakaj 'strážca skončil' { (Bezi) -eq 0 }
  if ((Odtlacok) -eq $staryOdtlacok) { throw 'program sa nevymenil' }
  if ((Get-FileHash $kopia -Algorithm SHA256).Hash -ne $staryOdtlacok) { throw 'predošlá verzia nie je odložená' }
  if (Test-Path $odkaz) { throw 'aktualizácia vrátila zmazaný odkaz na ploche' }
  Start-Process $exe
  Cakaj 'prvé spustenie potvrdené' { Zaznam 'faza=ziadna' }
  Zavri
  Cisto

  Write-Host '3. nainštalovať teraz'
  Nainstaluj $Stary
  if ((Odtlacok) -ne $staryOdtlacok) { throw 'stará verzia sa nenainštalovala' }
  $env:ORCHIDEA_SKUSKA_HNED = $CasStary
  Start-Process $exe
  Cakaj 'nová verzia beží v okne' { (Zaznam 'vysledok=aktualizovane') -and (Zaznam 'faza=ziadna') } 300
  if ((Odtlacok) -eq $staryOdtlacok) { throw 'program sa nevymenil' }
  Zavri
  Cakaj 'nič nebeží' { (Bezi) -eq 0 }
  Cisto

  Write-Host '4. dvojklik hneď po zavretí'
  Nainstaluj $Stary
  Start-Process $exe
  Cakaj 'nová verzia je pripravená' { Zaznam 'faza=pripravene' }
  Zavri
  Start-Process $exe
  Cakaj 'nová verzia sa nainštalovala a otvorila' { (Zaznam 'vysledok=aktualizovane') -and (Zaznam 'faza=ziadna') } 300
  if ((Odtlacok) -eq $staryOdtlacok) { throw 'program sa nevymenil' }
  Zavri
  Cakaj 'nič nebeží' { (Bezi) -eq 0 }
  if ((Get-Content (Join-Path $app 'moje.txt')) -ne 'údaje človeka') { throw 'údaje človeka sa zmenili' }
} finally {
  Stop-Process $server -ErrorAction SilentlyContinue
  if (Test-Path $vypis) { Get-Content $vypis | Sort-Object -Unique | Write-Host }
}
# nič sa neodosiela: len GET, bez údajov o počítači
if (Get-Content $vypis | Where-Object { $_ -notmatch '^GET /windows-stabilne/(stav-windows\.txt|ORCHIDEA-instalator-abc1234\.exe) HTTP/1\.1' -or $_ -match 'Cookie|Authorization' }) { throw 'nečakaná požiadavka' }
Start-Process -FilePath (Join-Path $ciel 'uninstall.exe') -ArgumentList '/S' -Wait
Cakaj 'odinštalované aj s kópiou' { -not (Test-Path $exe) -and -not (Test-Path $kopia) } 30
Write-Host 'aktualizácia, návrat aj odinštalovanie v poriadku'
