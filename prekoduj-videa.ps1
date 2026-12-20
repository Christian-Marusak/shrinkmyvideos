<#
  prekoduj-videa.ps1
  Najde videa na disku (napr. T7), ukaze ich v tabulke, ty vyberies ktore prekodovat
  do H.265 (HEVC) a pri ktorych zmazat original. Prekodovane video ostane na tom istom
  mieste, s rovnakym nazvom a datumom ako original.

  Pouzitie (v PowerShelli):
    Set-ExecutionPolicy -Scope Process Bypass
    .\prekoduj-videa.ps1 -DryRun            # len prehlad, nic nespravi
    .\prekoduj-videa.ps1                    # tabulka -> vyber -> potvrdenie -> prekodovanie

  Postup:
    1. Tabulka 1: oznac videa, ktore chces PREKODOVAT, a daj OK.
    2. Tabulka 2: z nich oznac tie, pri ktorych chces ORIGINAL ZMAZAT, a daj OK.
         - oznacene:   original sa po uspesnej kontrole zmaze a nove video dostane
                       jeho nazov (napr. P1000123.MOV ostane P1000123.MOV, len mensie)
         - neoznacene: original ostane, nove video bude vedla neho ako P1000123_HEVC.MOV
    3. Suhrn -> potvrdenie (A/N); ak sa budu mazat originaly, treba napisat ZMAZAT.

  V tabulkach: Ctrl+A = vsetky, Ctrl+klik = jednotlivo, Shift+klik = rozsah,
  hore je filter (napr. napis nazov priecinka).

  Original sa zmaze IBA ak nove video uspesne vzniklo a sedi jeho dlzka.
  Pozor: zmazanie z externeho disku je trvale (nejde do Kosa).
  Skript sa da kedykolvek prerusit (Ctrl+C) a znovu spustit - hotove videa uz su
  v HEVC, takze ich tabulka neponukne znova.

  Parametre:
    -Source   disk alebo priecinok (ak ho nezadas, otvori sa okno na vyber)
    -Quality  kvalita, nizsie = lepsia kvalita a vacsi subor (predvolene 23)
    -Paralelne  kolko videi kodovat naraz (predvolene podla procesora, 2-4)
    -ZoZoznamu  preskoci analyzu a pouzije zoznam z predosleho -DryRun
                (Plocha\zoznam-videi.csv); podrobne sa skontroluju iba vybrane videa.
                Vyber ten isty priecinok ako pri -DryRun.
#>

param(
    [string]$Source  = "",
    [int]   $Quality = 23,
    [switch]$DryRun,
    [switch]$ZoZoznamu,
    [int]   $Paralelne = 0,
    [string]$Zoznam  = ""
)

# "Continue": hlasky z ffmpeg/ffprobe nesmu ukoncit skript (Windows PowerShell 5.1)
$ErrorActionPreference = "Continue"
try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch { }
$VideoExt = @(".mp4", ".mov", ".mts", ".m2ts", ".avi", ".mkv", ".m4v", ".mpg", ".mpeg", ".wmv")
$PartTag = ".hevcpart"
$OrigTag = ".hevcorig"

# --- kontrola ffmpeg --------------------------------------------------------
foreach ($tool in @("ffmpeg", "ffprobe")) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        Write-Host "Chyba: '$tool' nie je nainstalovany." -ForegroundColor Red
        Write-Host "Nainstaluj ho prikazom:  winget install Gyan.FFmpeg" -ForegroundColor Yellow
        Write-Host "a potom zatvor a znovu otvor PowerShell." -ForegroundColor Yellow
        exit 1
    }
}

# --- vyber enkodera podla grafickej karty ----------------------------------
function Test-Encoder([string]$enc) {
    $null = & ffmpeg -nostdin -hide_banner -loglevel quiet -f lavfi -i "color=black:s=256x256:d=0.1" `
        -frames:v 1 -c:v $enc -f null - 2>$null
    return ($LASTEXITCODE -eq 0)
}

$Encoder = $null
foreach ($e in @("hevc_nvenc", "hevc_amf", "hevc_qsv")) {
    if (Test-Encoder $e) { $Encoder = $e; break }
}
if (-not $Encoder) { $Encoder = "libx265" }

$encName = @{
    "hevc_nvenc" = "NVIDIA (NVENC) - rychle"
    "hevc_amf"   = "AMD (AMF) - rychle"
    "hevc_qsv"   = "Intel (Quick Sync) - rychle"
    "libx265"    = "procesor (x265) - POMALE, ale kvalitne"
}[$Encoder]
# vie tato verzia ffmpeg viacvlaknovy prevod farieb?
$null = & ffmpeg -nostdin -hide_banner -loglevel quiet -f lavfi -i "color=black:s=256x256:d=0.1" `
    -vf "scale=threads=0,format=yuv420p" -frames:v 1 -f null - 2>$null
$script:ScaleThreads = ($LASTEXITCODE -eq 0)

if ($Paralelne -lt 1) {
    $cores = [Environment]::ProcessorCount
    if ($Encoder -eq "libx265") { $Paralelne = 1 }
    else { $Paralelne = [math]::Max(2, [math]::Min(4, [math]::Floor($cores / 6))) }
}
Write-Host "Enkoder: $encName" -ForegroundColor Cyan

function Get-EncoderArgs([bool]$tenBit) {
    switch ($Encoder) {
        "hevc_nvenc" {
            $a = @("-c:v", "hevc_nvenc", "-preset", "p6", "-tune", "hq", "-rc", "vbr",
                   "-cq", "$Quality", "-b:v", "0", "-spatial-aq", "1", "-temporal-aq", "1")
            $pf = $(if ($tenBit) { "p010le" } else { "nv12" })
        }
        "hevc_amf" {
            $a = @("-c:v", "hevc_amf", "-quality", "quality", "-rc", "cqp",
                   "-qp_i", "$($Quality - 1)", "-qp_p", "$($Quality + 1)")
            $pf = $(if ($tenBit) { "p010le" } else { "nv12" })
        }
        "hevc_qsv" {
            $a = @("-c:v", "hevc_qsv", "-preset", "slower", "-global_quality", "$Quality")
            $pf = $(if ($tenBit) { "p010le" } else { "nv12" })
        }
        default {
            $a = @("-c:v", "libx265", "-preset", "medium", "-crf", "$($Quality - 1)", "-x265-params", "log-level=error")
            $pf = $(if ($tenBit) { "yuv420p10le" } else { "yuv420p" })
        }
    }
    # prevod farieb (napr. 4:2:2 -> 4:2:0) na vsetkych jadrach, nie iba na jednom
    if ($script:ScaleThreads) { $a += @("-vf", "scale=threads=0,format=$pf") } else { $a += @("-pix_fmt", $pf) }
    $a += @("-profile:v", $(if ($tenBit) { "main10" } else { "main" }))
    return $a
}

# --- pomocne funkcie --------------------------------------------------------
function Get-VideoInfo([string]$path) {
    $json = & ffprobe -v quiet -print_format json -show_format -show_streams "$path" 2>$null |
        Where-Object { $_ -is [string] }
    if ($LASTEXITCODE -ne 0 -or -not $json) { return $null }
    try { $p = ($json -join "`n") | ConvertFrom-Json } catch { return $null }
    $v = $p.streams | Where-Object { $_.codec_type -eq "video" -and $_.disposition.attached_pic -ne 1 } | Select-Object -First 1
    $au = $p.streams | Where-Object { $_.codec_type -eq "audio" } | Select-Object -First 1
    if (-not $v) { return $null }
    return [pscustomobject]@{
        Codec      = $v.codec_name
        PixFmt     = "$($v.pix_fmt)"
        AudioCodec = $(if ($au) { $au.codec_name } else { "" })
        Duration   = [double]$p.format.duration
        Res        = "$($v.width)x$($v.height)"
    }
}

function Format-Size([double]$bytes) {
    if ($bytes -ge 1TB) { return "{0:N2} TB" -f ($bytes / 1TB) }
    if ($bytes -ge 1GB) { return "{0:N1} GB" -f ($bytes / 1GB) }
    return "{0:N0} MB" -f ($bytes / 1MB)
}

function Select-Items($rows, [string[]]$cols, [string]$title, [string]$csvName, [string]$defaultValue) {
    # vrati zoznam vybranych hodnot stlpca "Subor"
    if (Get-Command Out-GridView -ErrorAction SilentlyContinue) {
        $picked = $rows | Select-Object $cols | Out-GridView -Title $title -PassThru
        return @($picked | ForEach-Object { $_.Subor })
    }
    # zalozne riesenie bez Out-GridView: CSV v Exceli/Poznamkovom bloku
    $csv = Join-Path $env:USERPROFILE "Desktop\$csvName"
    $rows | Select-Object (@(@{n = "Vybrat"; e = { $defaultValue } }) + $cols) |
        Export-Csv $csv -NoTypeInformation -Delimiter ";" -Encoding UTF8
    Write-Host $title -ForegroundColor Cyan
    Write-Host "Zoznam je v: $csv" -ForegroundColor Cyan
    Write-Host "V stlpci 'Vybrat' napis ANO alebo NIE, uloz a zatvor subor." -ForegroundColor Cyan
    try { Start-Process $csv } catch { }
    Read-Host "Ked mas zoznam upraveny a ulozeny, stlac Enter"
    return @(Import-Csv $csv -Delimiter ";" | Where-Object { $_.Vybrat -match "^\s*(ANO|ÁNO|A|Y|YES)\s*$" } | ForEach-Object { $_.Subor })
}

# --- vyber miesta -----------------------------------------------------------
if (-not $Source) {
    try {
        Add-Type -AssemblyName System.Windows.Forms
        $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
        $dlg.Description = "Vyber disk alebo priecinok, v ktorom sa maju hladat videa (napr. T7)"
        $dlg.ShowNewFolderButton = $false
        if (Test-Path "E:\") { $dlg.SelectedPath = "E:\" }
        $owner = New-Object System.Windows.Forms.Form -Property @{ TopMost = $true }
        if ($dlg.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) { $Source = $dlg.SelectedPath }
        $owner.Dispose()
    } catch {
        $Source = Read-Host "Zadaj disk alebo priecinok (napr. E:\ alebo E:\Zaloha SSD)"
    }
    if (-not $Source) { Write-Host "Nic nebolo vybrane. Koncim." -ForegroundColor Yellow; exit 0 }
}
if (-not (Test-Path -LiteralPath $Source)) { Write-Host "Miesto '$Source' neexistuje." -ForegroundColor Red; exit 1 }

# --- najdenie videi ---------------------------------------------------------
Write-Host "Hladam videa v $Source ..." -ForegroundColor Cyan
$srcRoot = (Resolve-Path -LiteralPath $Source).Path
function Get-AllFiles {
    Get-ChildItem -LiteralPath $srcRoot -Recurse -File -ErrorAction SilentlyContinue |
        Where-Object {
            $_.Name -notlike "._*" -and
            $_.FullName -notmatch '[\\/](\$RECYCLE\.BIN|System Volume Information|\.Trashes|\.Spotlight-V100|\.fseventsd)[\\/]' -and
            $_.FullName -notmatch '(Adobe Premiere Pro (Video|Audio) Previews|Adobe Premiere Pro Auto-Save|Media Cache Files|Media Cache|Peak Files|\.PRV)([\\/]|$)' -and
            $_.Name -notlike "Rendered - *"
        }
}
$all = @(Get-AllFiles)

# zvysky po prerusenom behu
$rescan = $false
foreach ($s in @($all | Where-Object { $_.Name -like "*$OrigTag*" })) {
    $origName = $s.Name.Replace($OrigTag, "")
    $origPath = Join-Path $s.DirectoryName $origName
    if (-not (Test-Path -LiteralPath $origPath)) {
        Write-Host "Vraciam original z preruseneho behu: $origPath" -ForegroundColor DarkYellow
        Rename-Item -LiteralPath $s.FullName -NewName $origName
        $rescan = $true
    } else {
        Write-Host "Pozor: zostal povodny subor $($s.FullName) - skontroluj ho a zmaz rucne, ak nove video funguje." -ForegroundColor Yellow
    }
}
foreach ($s in @($all | Where-Object { $_.Name -like "*$PartTag*" })) {
    Write-Host "Mazem nedokonceny subor z predosleho behu: $($s.FullName)" -ForegroundColor DarkYellow
    Remove-Item -LiteralPath $s.FullName -Force
}

if ($rescan) { $all = @(Get-AllFiles) }
$files = @($all | Where-Object { $VideoExt -contains $_.Extension.ToLower() -and $_.Name -notlike "*$PartTag*" -and $_.Name -notlike "*$OrigTag*" } | Sort-Object FullName)
$total = ($files | Measure-Object Length -Sum).Sum
Write-Host ("Najdenych videi: {0}, spolu {1}" -f $files.Count, (Format-Size $total)) -ForegroundColor Cyan
if ($files.Count -eq 0) { exit 0 }

$cacheDir = if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA "prekoduj-videa" } else { Join-Path $env:USERPROFILE ".prekoduj-videa" }
$allPaths = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
foreach ($x in $all) { [void]$allPaths.Add($x.FullName) }

function ConvertTo-Num($v) {
    $t = "$v" -replace '[\s\u00A0]', ''
    if ($t -match '^-?\d+,\d+$') { $t = $t -replace ',', '.' } else { $t = $t -replace ',', '' }
    $d = 0.0
    [void][double]::TryParse($t, [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$d)
    return $d
}

if ($ZoZoznamu) {
    if (-not $Zoznam) { $Zoznam = Join-Path $env:USERPROFILE "Desktop\zoznam-videi.csv" }
    if (-not (Test-Path -LiteralPath $Zoznam)) {
        Write-Host "Zoznam '$Zoznam' neexistuje. Spusti najprv .\prekoduj-videa.ps1 -DryRun" -ForegroundColor Red; exit 1
    }
    Write-Host "Nacitavam zoznam z $Zoznam (bez analyzy)..." -ForegroundColor Cyan
    $items = New-Object System.Collections.Generic.List[object]
    $missing = 0
    foreach ($r in (Import-Csv -LiteralPath $Zoznam -Delimiter ";" -Encoding UTF8)) {
        $path = Join-Path $srcRoot $r.Subor
        if (-not $allPaths.Contains($path)) { $missing++; continue }
        $items.Add([pscustomobject]@{
            "Subor"         = $r.Subor
            "Velkost (GB)"  = ConvertTo-Num $r."Velkost (GB)"
            "Odhad po (GB)" = ConvertTo-Num $r."Odhad po (GB)"
            "Dlzka (min)"   = ConvertTo-Num $r."Dlzka (min)"
            "Rozlisenie"    = $r.Rozlisenie
            "Kodek"         = $r.Kodek
            "Bitova hlbka"  = $r."Bitova hlbka"
            "Mb/s"          = ConvertTo-Num $r."Mb/s"
            "Datum"         = $r.Datum
            "Poznamka"      = $r.Poznamka
            _File           = $null
            _Path           = $path
            _Info           = $(if ($r.Kodek -and $r.Kodek -ne "?") { "zo-zoznamu" } else { $null })
            _Delete         = $false
        })
    }
    if ($missing -gt 0) {
        Write-Host ("{0} videi zo zoznamu sa v '{1}' nenaslo (iny priecinok alebo uz zmazane) - preskakujem ich." -f $missing, $srcRoot) -ForegroundColor Yellow
    }
    if ($items.Count -eq 0) {
        Write-Host "Ziadne video zo zoznamu sa nenaslo. Vyber ten isty priecinok ako pri -DryRun." -ForegroundColor Red; exit 1
    }
    Write-Host ("Nacitanych videi: {0}" -f $items.Count) -ForegroundColor Cyan
} else {
    # --- analyza videi (s pamatou - druhykrat to ide rychlo) --------------------
    $cachePath = Join-Path $cacheDir "analyza-cache.csv"
    $cache = @{}
    if (Test-Path -LiteralPath $cachePath) {
        try {
            foreach ($r in (Import-Csv -LiteralPath $cachePath -Delimiter ";" -Encoding UTF8)) {
                $cache[$r.Key] = [pscustomobject]@{
                    Codec = $r.Codec; PixFmt = $r.PixFmt; AudioCodec = $r.AudioCodec
                    Duration = [double]::Parse($r.Duration, [Globalization.CultureInfo]::InvariantCulture); Res = $r.Res
                }
            }
        } catch { $cache = @{} }
    }
    $fromCache = 0
        Write-Host "Analyzujem videa (prvykrat to trva dlhsie, potom si to pamata)..." -ForegroundColor Cyan
    $items = New-Object System.Collections.Generic.List[object]
    $n = 0
    foreach ($f in $files) {
        $n++
        if ($n % 25 -eq 0 -or $n -eq $files.Count) {
            Write-Progress -Activity "Analyza videi" -Status ("{0}/{1}: {2}" -f $n, $files.Count, $f.Name) -PercentComplete (100 * $n / $files.Count)
        }
        $key = "{0}|{1}|{2}" -f $f.FullName, $f.Length, $f.LastWriteTimeUtc.Ticks
        if ($cache.ContainsKey($key)) {
            $info = $cache[$key]; $fromCache++
        } else {
            $info = Get-VideoInfo $f.FullName
            if ($info) { $cache[$key] = $info }
        }
        $rel = $f.FullName.Substring($srcRoot.Length).TrimStart("\", "/")
        $tenBit = $false; $mbps = 0; $est = 0; $pozn = "necitatelne"
        if ($info) {
            $tenBit = $info.PixFmt -match "10"
            $isHevc = @("hevc", "av1") -contains $info.Codec
            $mbps = if ($info.Duration -gt 0) { [math]::Round($f.Length * 8 / $info.Duration / 1e6) } else { 0 }
            $est = if ($isHevc) { $f.Length } else { $f.Length * 0.25 }   # hruby odhad pre GH5 H.264
            $pozn = ""
            if ($isHevc) { $pozn = "uz $($info.Codec) - netreba" }
            else {
                $hevcBase = Join-Path $f.DirectoryName ($f.BaseName + "_HEVC")
                foreach ($ve in @($f.Extension, ".mp4", ".mov", ".MP4", ".MOV")) {
                    if ($allPaths.Contains($hevcBase + $ve)) { $pozn = "uz ma _HEVC kopiu"; break }
                }
            }
        }
        $items.Add([pscustomobject]@{
            "Subor"         = $rel
            "Velkost (GB)"  = [math]::Round($f.Length / 1GB, 2)
            "Odhad po (GB)" = [math]::Round($est / 1GB, 2)
            "Dlzka (min)"   = $(if ($info) { [math]::Round($info.Duration / 60, 1) } else { 0 })
            "Rozlisenie"    = $(if ($info) { $info.Res } else { "" })
            "Kodek"         = $(if ($info) { $info.Codec } else { "?" })
            "Bitova hlbka"  = $(if ($tenBit) { "10-bit" } else { "8-bit" })
            "Mb/s"          = $mbps
            "Datum"         = $f.LastWriteTime.ToString("yyyy-MM-dd")
            "Poznamka"      = $pozn
            _File           = $f
            _Info           = $info
            _Delete         = $false
        })
    }
    Write-Progress -Activity "Analyza videi" -Completed
    try {
        if (-not (Test-Path -LiteralPath $cacheDir)) { New-Item -ItemType Directory -Path $cacheDir -Force | Out-Null }
        $cache.GetEnumerator() | ForEach-Object {
            [pscustomobject]@{ Key = $_.Key; Codec = $_.Value.Codec; PixFmt = $_.Value.PixFmt; AudioCodec = $_.Value.AudioCodec
                Duration = ([double]$_.Value.Duration).ToString([Globalization.CultureInfo]::InvariantCulture); Res = $_.Value.Res }
        } | Export-Csv -LiteralPath $cachePath -NoTypeInformation -Delimiter ";" -Encoding UTF8
    } catch { Write-Host "Pamat analyzy sa nepodarilo ulozit (nevadi): $($_.Exception.Message)" -ForegroundColor DarkGray }
    if ($fromCache -gt 0) { Write-Host ("Z pamate pouzitych {0} z {1} videi." -f $fromCache, $files.Count) -ForegroundColor DarkGray }
}

$visible = "Subor", "Velkost (GB)", "Odhad po (GB)", "Dlzka (min)", "Rozlisenie", "Kodek", "Bitova hlbka", "Mb/s", "Datum", "Poznamka"

if ($DryRun) {
    $items | Sort-Object "Velkost (GB)" -Descending | Format-Table $visible -AutoSize | Out-String -Width 250 | Write-Host
    $listPath = Join-Path $env:USERPROFILE "Desktop\zoznam-videi.csv"
    $items | Select-Object $visible | Export-Csv $listPath -NoTypeInformation -Delimiter ";" -Encoding UTF8
    $conv = @($items | Where-Object { $_._Info -and $_.Poznamka -eq "" })
    Write-Host ("Vhodnych na prekodovanie: {0} videi, {1:N1} GB -> odhadom ~{2:N1} GB" -f $conv.Count,
        ($conv | Measure-Object "Velkost (GB)" -Sum).Sum, ($conv | Measure-Object "Odhad po (GB)" -Sum).Sum) -ForegroundColor Cyan
    Write-Host "Zoznam ulozeny aj do: $listPath" -ForegroundColor Cyan
    Write-Host "Toto bol iba prehlad (-DryRun). Nic sa nezmenilo." -ForegroundColor Yellow
    exit 0
}

# --- krok 1: ktore prekodovat ----------------------------------------------
$candidates = @($items | Where-Object { $_._Info -and $_.Poznamka -notlike "uz *" } | Sort-Object "Velkost (GB)" -Descending)
if ($candidates.Count -eq 0) { Write-Host "Ziadne videa na prekodovanie." -ForegroundColor Yellow; exit 0 }
Write-Host ""
Write-Host "KROK 1/2: Oznac videa, ktore chces PREKODOVAT, a klikni OK." -ForegroundColor Cyan
$pick1 = Select-Items $candidates $visible "KROK 1/2 - Oznac videa na PREKODOVANIE (Ctrl+A = vsetky) a daj OK" "1-prekodovat.csv" "ANO"
$selected = @($candidates | Where-Object { $pick1 -contains $_.Subor })
if ($selected.Count -eq 0) { Write-Host "Nic nebolo vybrane. Koncim, nic sa nezmenilo." -ForegroundColor Yellow; exit 0 }

# --- krok 2: pri ktorych zmazat original -----------------------------------
Write-Host ""
Write-Host "KROK 2/2: Z vybranych oznac tie, pri ktorych chces ORIGINAL ZMAZAT (nove video dostane jeho nazov)." -ForegroundColor Cyan
Write-Host "          Neoznacene: original ostane a nove video bude vedla neho s priponou _HEVC." -ForegroundColor DarkGray
Write-Host "          Ak nechces mazat nic, nic neoznac a daj OK (alebo zavri okno)." -ForegroundColor DarkGray
$pick2 = Select-Items $selected $visible "KROK 2/2 - Oznac videa, ktorych ORIGINAL sa ma po prekodovani ZMAZAT, a daj OK" "2-zmazat-original.csv" "NIE"
foreach ($it in $selected) { $it._Delete = ($pick2 -contains $it.Subor) }
$toDelete = @($selected | Where-Object { $_._Delete })

# --- suhrn a potvrdenie -----------------------------------------------------
$selIn  = ($selected | Measure-Object "Velkost (GB)" -Sum).Sum
$selEst = ($selected | Measure-Object "Odhad po (GB)" -Sum).Sum
$selMin = ($selected | Measure-Object "Dlzka (min)" -Sum).Sum
$delIn  = ($toDelete | Measure-Object "Velkost (GB)" -Sum).Sum
$delEst = ($toDelete | Measure-Object "Odhad po (GB)" -Sum).Sum
Write-Host ""
Write-Host "==================== SUHRN ====================" -ForegroundColor Cyan
Write-Host ("Prekodovat:            {0} videi ({1:N0} min, {2:N1} GB -> odhadom ~{3:N1} GB)" -f $selected.Count, $selMin, $selIn, $selEst)
Write-Host ("Original sa ZMAZE pri: {0} videach" -f $toDelete.Count) -ForegroundColor $(if ($toDelete.Count) { "Yellow" } else { "Gray" })
Write-Host ("Original OSTANE pri:   {0} videach (nove budu ako *_HEVC)" -f ($selected.Count - $toDelete.Count))
Write-Host ("Uvolni sa odhadom:     ~{0:N1} GB" -f ([double]$delIn - [double]$delEst)) -ForegroundColor Green
Write-Host ("Enkoder:               {0}, kvalita {1}, naraz {2} video(a)" -f $encName, $Quality, $Paralelne)
Write-Host ""
$ans = Read-Host "Spustit prekodovanie? (A/N)"
if ($ans -notmatch "^\s*(a|ano|áno|y|yes)\s*$") { Write-Host "Zrusene. Nic sa nezmenilo." -ForegroundColor Yellow; exit 0 }
if ($toDelete.Count -gt 0) {
    Write-Host ("Pozor: {0} originalov sa po uspesnom prekodovani TRVALO zmaze (z externeho disku nejdu do Kosa)." -f $toDelete.Count) -ForegroundColor Yellow
    $ans2 = Read-Host "Pre potvrdenie napis ZMAZAT (cokolvek ine = originaly sa NEBUDU mazat)"
    if ($ans2 -cne "ZMAZAT") {
        foreach ($it in $selected) { $it._Delete = $false }
        $toDelete = @()
        Write-Host "OK, originaly sa mazat nebudu - nove videa budu ako *_HEVC." -ForegroundColor Cyan
    }
}

$logPath = Join-Path $env:USERPROFILE ("Desktop\prekodovanie-log-{0}.csv" -f (Get-Date -Format "yyyy-MM-dd_HHmm"))
"Stav;Original;Nove video;Povodna velkost (MB);Nova velkost (MB);Uspora %;Original zmazany;Poznamka" | Out-File $logPath -Encoding utf8
function Write-Log($stav, $src, $dst, $inB, $outB, $deleted, $note) {
    $pct = if ($inB -gt 0 -and $outB -gt 0) { [math]::Round(100 - 100 * $outB / $inB, 1) } else { "" }
    "{0};{1};{2};{3};{4};{5};{6};{7}" -f $stav, $src, $dst, [math]::Round($inB / 1MB), [math]::Round($outB / 1MB), $pct, $deleted, $note |
        Out-File $logPath -Append -Encoding utf8
}

# --- prekodovanie (viac videi naraz) ---------------------------------------
$script:done = 0; $script:sumIn = 0.0; $script:sumOut = 0.0; $script:freed = 0.0; $script:errors = 0
$sw = [Diagnostics.Stopwatch]::StartNew()
$isWin = ($env:OS -eq "Windows_NT")
$ffmpegExe = (Get-Command ffmpeg).Source
$workDir = Join-Path $cacheDir ("beh-" + (Get-Date -Format "yyyyMMdd-HHmmss"))
New-Item -ItemType Directory -Path $workDir -Force | Out-Null

function Quote-Arg([string]$a) {
    if ($isWin) { if ($a -match '[\s"&|<>^()]' -or $a -eq "") { return '"' + $a.Replace('"', '\"') + '"' } else { return $a } }
    return "'" + $a.Replace("'", "'\''") + "'"
}

function Start-Encode($job) {
    $argStr = ($job.Args | ForEach-Object { Quote-Arg $_ }) -join " "
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.UseShellExecute = $false
    if ($isWin) {
        $psi.FileName = "$env:ComSpec"
        $psi.Arguments = '/d /s /c "' + (Quote-Arg $ffmpegExe) + ' ' + $argStr + ' 2>' + (Quote-Arg $job.ErrFile) + '"'
    } else {
        $psi.FileName = "/bin/sh"
        $psi.Arguments = '-c "' + ((Quote-Arg $ffmpegExe) + ' ' + $argStr + ' 2>' + (Quote-Arg $job.ErrFile)).Replace('"', '\"') + '"'
    }
    $job.Proc = [System.Diagnostics.Process]::Start($psi)
    $job.Watch = [Diagnostics.Stopwatch]::StartNew()
}

function Stop-Encode($job) {
    try {
        if ($job.Proc -and -not $job.Proc.HasExited) {
            if ($isWin) { & taskkill /T /F /PID $job.Proc.Id 2>$null | Out-Null } else { $job.Proc.Kill() }
        }
    } catch { }
}

function Get-JobProgress($job) {
    # ffmpeg -progress zapisuje out_time_us=... a speed=...
    $out = 0.0; $spd = 0.0
    try {
        # ffmpeg ma subor otvoreny na zapis -> citat so zdielanim (inak to na Windowse zlyha)
        $share = [IO.FileShare]([int][IO.FileShare]::ReadWrite + [int][IO.FileShare]::Delete)
        $fs = [IO.FileStream]::new($job.ProgFile, [IO.FileMode]::Open, [IO.FileAccess]::Read, $share)
        try {
            if ($fs.Length -gt 4096) { [void]$fs.Seek(-4096, [IO.SeekOrigin]::End) }
            $sr = [IO.StreamReader]::new($fs)
            $lines = $sr.ReadToEnd() -split "`r?`n"
            $sr.Dispose()
        } finally { $fs.Dispose() }
        $t = ($lines | Where-Object { $_ -like "out_time_us=*" } | Select-Object -Last 1)
        $sp = ($lines | Where-Object { $_ -like "speed=*" } | Select-Object -Last 1)
        if ($t) { $v = 0.0; if ([double]::TryParse($t.Split("=")[1], [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$v)) { $out = [math]::Max([double]0, [double]($v / 1e6)) } }
        if ($sp) { $v = 0.0; if ([double]::TryParse($sp.Split("=")[1].Trim().TrimEnd("x"), [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$v)) { $spd = $v } }
    } catch { }
    $dur = [double]$job.Info.Duration
    if ($dur -gt 0) { $out = [math]::Min($out, $dur) }
    $pct = if ($dur -gt 0) { [math]::Min(99, [math]::Floor(100 * $out / $dur)) } else { 0 }
    $eta = if ($spd -gt 0 -and $dur -gt 0) { [int](($dur - $out) / $spd) } else { -1 }
    return [pscustomobject]@{ Pct = $pct; Out = $out; Speed = $spd; Eta = $eta }
}

function Format-Eta([double]$sec) {
    if ($sec -lt 0) { return "pocitam..." }
    if ($sec -lt 1) { return "dokoncujem..." }
    $ts = [TimeSpan]::FromSeconds([math]::Round($sec))
    if ($ts.TotalHours -ge 24) { return "{0} d {1} h {2} min" -f $ts.Days, $ts.Hours, $ts.Minutes }
    if ($ts.TotalHours -ge 1) { return "{0} h {1} min" -f [math]::Floor($ts.TotalHours), $ts.Minutes }
    if ($ts.TotalMinutes -ge 1) { return "{0} min {1} s" -f $ts.Minutes, $ts.Seconds }
    return "{0} s" -f $ts.Seconds
}

function Show-Progress {
    # celkovy priebeh (podla dlzky videi) + jeden riadok pre kazde rozbehnute video
    $doneSec = $script:doneSec
    $runSec = 0.0
    $bars = @()
    foreach ($job in $running.ToArray()) {
        $pr = Get-JobProgress $job
        $runSec += $pr.Out
        $bars += [pscustomobject]@{ Job = $job; Pr = $pr }
    }
    $processed = $doneSec + $runSec
    $elapsed = $sw.Elapsed.TotalSeconds
    $totalPct = if ($totalSec -gt 0) { [math]::Min(100, 100 * $processed / $totalSec) } else { 0 }
    $etaAll = if ($processed -gt 30 -and $elapsed -gt 20) { [math]::Max([double]0, [double]($totalSec - $processed) / ($processed / $elapsed)) } else { -1 }
    $status = "{0:N1} % | hotovych {1}/{2} | uplynulo {3} | zostava cca {4}" -f $totalPct, $script:done, $selected.Count,
        (Format-Eta $elapsed), (Format-Eta $etaAll)
    $wp = @{ Id = 1; Activity = "Prekodovanie videi - celkovo"; Status = $status; PercentComplete = [int]$totalPct }
    if ($etaAll -ge 0) { $wp.SecondsRemaining = [int]$etaAll }
    Write-Progress @wp
    $k = 2
    foreach ($b in $bars) {
        $name = Split-Path $b.Job.Item.Subor -Leaf
        if ($b.Pr.Pct -ge 99) { $st = "99 % | dokoncujem a ukladam subor..." }
        else { $st = "{0} % | {1:N2}x | zostava {2}" -f $b.Pr.Pct, $b.Pr.Speed, (Format-Eta $b.Pr.Eta) }
        $wp2 = @{ Id = $k; ParentId = 1; Activity = "$($b.Job.Prefix) $name"; Status = $st; PercentComplete = [int]$b.Pr.Pct }
        if ($b.Pr.Eta -ge 0) { $wp2.SecondsRemaining = $b.Pr.Eta }
        Write-Progress @wp2
        $k++
    }
    # nepouzite riadky zavriet
    for ($j = $k; $j -le $script:maxBarId; $j++) { Write-Progress -Id $j -ParentId 1 -Activity " " -Completed }
    $script:maxBarId = [math]::Max($script:maxBarId, $k - 1)
    return [pscustomobject]@{ Pct = $totalPct; Eta = $etaAll; Bars = $bars }
}

function New-EncodeJob($item, [int]$idx) {
    $f = $item._File
    $info = $item._Info
    $prefix = "[{0}/{1}]" -f $idx, $selected.Count
    if (-not $f) { $f = Get-Item -LiteralPath $item._Path -ErrorAction SilentlyContinue }
    if (-not $f -or -not (Test-Path -LiteralPath $f.FullName)) {
        Write-Host "$prefix subor uz neexistuje, preskakujem: $($item.Subor)" -ForegroundColor DarkYellow
        return $null
    }
    if (-not ($info -is [pscustomobject])) {
        $info = Get-VideoInfo $f.FullName
        if (-not $info) {
            Write-Host "$prefix necitatelne video, preskakujem: $($item.Subor)" -ForegroundColor DarkYellow
            Write-Log "necitatelne" $f.FullName "" $f.Length 0 "nie" "ffprobe nevie precitat"
            return $null
        }
        if (@("hevc", "av1") -contains $info.Codec) {
            Write-Host "$prefix uz je v $($info.Codec), preskakujem: $($item.Subor)" -ForegroundColor DarkGray
            return $null
        }
    }
    $ext = $f.Extension.ToLower()
    # .mov ostava .mov (GH5 tam ma nekomprimovany zvuk), .mp4 ostava .mp4, ostatne (.mts, .avi...) -> .mp4
    $outExt = if ($ext -eq ".mov" -or $ext -eq ".mp4") { $f.Extension } else { ".mp4" }
    $tmp = Join-Path $f.DirectoryName ("{0}{1}{2}" -f $f.BaseName, $PartTag, $outExt)
    if ($item._Delete) { $final = Join-Path $f.DirectoryName ($f.BaseName + $outExt) }
    else { $final = Join-Path $f.DirectoryName ($f.BaseName + "_HEVC" + $outExt) }
    if ((Test-Path -LiteralPath $final) -and ($final -ne $f.FullName)) {
        Write-Host "$prefix ciel uz existuje, preskakujem: $final" -ForegroundColor DarkYellow
        Write-Log "preskocene" $f.FullName $final $f.Length 0 "nie" "ciel uz existuje"
        return $null
    }
    $tenBit = $info.PixFmt -match "10"
    $encArgs = Get-EncoderArgs $tenBit
    if ($outExt -ieq ".mov" -or @("aac", "ac3", "eac3", "mp3") -contains $info.AudioCodec) { $audioArgs = @("-c:a", "copy") }
    else { $audioArgs = @("-c:a", "aac", "-b:a", "320k") }
    $id = [guid]::NewGuid().ToString("N").Substring(0, 8)
    $progFile = Join-Path $workDir "$id.progress"
    $errFile = Join-Path $workDir "$id.err"
    $ffa = @("-nostdin", "-xerror", "-hide_banner", "-loglevel", "error", "-nostats",
              "-progress", $progFile, "-y", "-i", $f.FullName,
              "-map", "0:v:0", "-map", "0:a?", "-dn", "-map_metadata", "0") +
            $encArgs + @("-tag:v", "hvc1") + $audioArgs +
            @("-movflags", "+use_metadata_tags", $tmp)
    Write-Host ("$prefix START {0}, {1}, {2}{3}: {4}" -f (Format-Size $f.Length), $info.Codec, $(if ($tenBit) { "10-bit" } else { "8-bit" }),
        $(if ($item._Delete) { ", original sa zmaze" } else { "" }), $item.Subor) -ForegroundColor White
    return [pscustomobject]@{
        Item = $item; F = $f; Info = $info; Tmp = $tmp; Final = $final; Prefix = $prefix
        Args = $ffa; ProgFile = $progFile; ErrFile = $errFile; Proc = $null; Watch = $null
    }
}

function Complete-EncodeJob($job) {
    $f = $job.F; $item = $job.Item; $tmp = $job.Tmp; $final = $job.Final; $prefix = $job.Prefix
    $job.Proc.WaitForExit()
    $code = $job.Proc.ExitCode
    $ok = ($code -eq 0) -and (Test-Path -LiteralPath $tmp)
    $why = "ffmpeg skoncil chybou (mozno poskodeny original)"
    if (-not $ok -and (Test-Path -LiteralPath $job.ErrFile)) {
        $e = (Get-Content -LiteralPath $job.ErrFile -ErrorAction SilentlyContinue | Select-Object -Last 2) -join " "
        if ($e) { $why += ": " + $e }
    }
    if ($ok) {
        $newInfo = Get-VideoInfo $tmp
        if (-not $newInfo -or $newInfo.Codec -ne "hevc" -or [math]::Abs($newInfo.Duration - $job.Info.Duration) -gt 1.5) {
            $ok = $false; $why = "kontrola noveho videa zlyhala (dlzka/kodek nesedi)"
        }
    }
    if (-not $ok) {
        $script:errors++
        if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
        $script:doneSec += [double]$job.Info.Duration
        Write-Host "$prefix CHYBA: $why - original ostava nedotknuty" -ForegroundColor Red
        Write-Log "chyba" $f.FullName "" $f.Length 0 "nie" $why
        return
    }
    $origLen = $f.Length; $created = $f.CreationTime; $modified = $f.LastWriteTime
    # nove video nie je aspon o 10 % mensie (napr. uz skomprimovane video z YouTube) -> zahodit, original nechat
    $newLen = (Get-Item -LiteralPath $tmp).Length
    if ($newLen -ge $origLen * 0.9) {
        Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
        $script:skippedBigger++
        $script:doneSec += [double]$job.Info.Duration
        Write-Host ("$prefix PONECHANY ORIGINAL - prekodovanim by sa nezmensil ({0} -> {1}): {2}" -f (Format-Size $origLen), (Format-Size $newLen), $item.Subor) -ForegroundColor DarkYellow
        Write-Log "nezmensene" $f.FullName "" $origLen $newLen "nie" "nove video by nebolo mensie - original ponechany"
        return
    }
    $deleted = "nie"
    $backup = Join-Path $f.DirectoryName ("{0}{1}{2}" -f $f.BaseName, $OrigTag, $f.Extension)
    try {
        if ($item._Delete) {
            # bezpecne poradie: original premenovat -> nove video na jeho miesto -> az potom zmazat original
            Rename-Item -LiteralPath $f.FullName -NewName (Split-Path $backup -Leaf) -ErrorAction Stop
            Move-Item -LiteralPath $tmp -Destination $final -ErrorAction Stop
            Remove-Item -LiteralPath $backup -Force -ErrorAction Stop
            $deleted = "ano"
        } else {
            Move-Item -LiteralPath $tmp -Destination $final -ErrorAction Stop
        }
        $o = Get-Item -LiteralPath $final -ErrorAction Stop
        $o.CreationTime = $created
        $o.LastWriteTime = $modified
    } catch {
        $script:errors++
        if ((Test-Path -LiteralPath $backup) -and -not (Test-Path -LiteralPath $f.FullName)) {
            if (Test-Path -LiteralPath $final) { Remove-Item -LiteralPath $final -Force -ErrorAction SilentlyContinue }
            Rename-Item -LiteralPath $backup -NewName $f.Name -ErrorAction SilentlyContinue
        }
        if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
        Write-Host "$prefix CHYBA pri premenovani/mazani: $($_.Exception.Message) - original ostava" -ForegroundColor Red
        Write-Log "chyba" $f.FullName "" $origLen 0 "nie" $_.Exception.Message
        return
    }
    if ($deleted -eq "ano") { $script:freed += ($origLen - $o.Length) }
    $script:done++; $script:sumIn += $origLen; $script:sumOut += $o.Length
    $script:doneSec += [double]$job.Info.Duration
    $mins = $job.Watch.Elapsed.TotalMinutes
    Write-Host ("$prefix HOTOVO {0} -> {1} (-{2:N0} %) za {3:N1} min{4}: {5}" -f (Format-Size $origLen), (Format-Size $o.Length),
        (100 - 100 * $o.Length / $origLen), $mins, $(if ($deleted -eq "ano") { ", original zmazany" } else { "" }), $item.Subor) -ForegroundColor Green
    Write-Log "ok" $f.FullName $final $origLen $o.Length $deleted ""
}

$script:doneSec = 0.0
$script:skippedBigger = 0
$script:maxBarId = 1
$totalSec = [double](($selected | Measure-Object "Dlzka (min)" -Sum).Sum) * 60
$queue = New-Object System.Collections.Generic.Queue[object]
foreach ($it in $selected) { $queue.Enqueue($it) }
$running = New-Object System.Collections.Generic.List[object]
$idx = 0
$lastStatus = [DateTime]::Now
$lastBar = [DateTime]::MinValue
Write-Host ("Spustam, naraz {0} video(a). Prerusit: Ctrl+C (pri dalsom spusteni pokracuje)." -f $Paralelne) -ForegroundColor Cyan
try {
    while ($queue.Count -gt 0 -or $running.Count -gt 0) {
        while ($running.Count -lt $Paralelne -and $queue.Count -gt 0) {
            $idx++
            $job = New-EncodeJob $queue.Dequeue() $idx
            if ($job) { Start-Encode $job; $running.Add($job) }
        }
        foreach ($job in $running.ToArray()) {
            if ($job.Proc.HasExited) { Complete-EncodeJob $job; [void]$running.Remove($job) }
        }
        if ($running.Count -gt 0 -and ([DateTime]::Now - $lastBar).TotalSeconds -ge 2) {
            $lastBar = [DateTime]::Now
            $pg = Show-Progress
            # raz za minutu aj textovy riadok (ostane v historii okna)
            if (([DateTime]::Now - $lastStatus).TotalSeconds -ge 60) {
                $lastStatus = [DateTime]::Now
                $st = ($pg.Bars | ForEach-Object { "{0} {1}% {2:N2}x" -f $_.Job.Prefix, $_.Pr.Pct, $_.Pr.Speed }) -join " | "
                Write-Host ("  [{0:N1} % celkovo, zostava cca {1}]  {2}" -f $pg.Pct, (Format-Eta $pg.Eta), $st) -ForegroundColor DarkGray
            }
        }
        Start-Sleep -Milliseconds 500
    }
} finally {
    # pri Ctrl+C zastavit rozbehnute ffmpeg a upratat nedokoncene subory (originaly ostavaju)
    foreach ($job in $running.ToArray()) {
        Stop-Encode $job
        Start-Sleep -Milliseconds 300
        if (Test-Path -LiteralPath $job.Tmp) { Remove-Item -LiteralPath $job.Tmp -Force -ErrorAction SilentlyContinue }
    }
    if ($running.Count -gt 0) { Write-Host "Prerusene - rozpracovane videa ostali v povodnom stave." -ForegroundColor Yellow }
    Remove-Item -LiteralPath $workDir -Recurse -Force -ErrorAction SilentlyContinue
    for ($j = 1; $j -le $script:maxBarId + 1; $j++) { Write-Progress -Id $j -Activity " " -Completed }
}
$done = $script:done; $sumIn = $script:sumIn; $sumOut = $script:sumOut; $freed = $script:freed; $errors = $script:errors

$sw.Stop()
Write-Host ""
Write-Host "==================== HOTOVO ====================" -ForegroundColor Cyan
Write-Host ("Prekodovanych videi: {0}   chyb: {1}   ponechanych (nezmensili by sa): {2}   cas: {3}" -f $done, $errors, $script:skippedBigger, (Format-Eta $sw.Elapsed.TotalSeconds))
if ($sumIn -gt 0) {
    Write-Host ("Povodne: {0} -> nove: {1} ({2:N0} % mensie)" -f (Format-Size $sumIn), (Format-Size $sumOut), (100 - 100 * $sumOut / $sumIn)) -ForegroundColor Green
    Write-Host ("Uvolnene miesto na disku: {0}" -f (Format-Size ([math]::Max([double]0, [double]$freed)))) -ForegroundColor Green
}
Write-Host "Podrobny zoznam: $logPath"
