<#
  Pripravi ffmpeg a ffprobe ako "sidecar" pre Tauri (src-tauri/binaries).
  Vo Faze 1 ich iba skopiruje z nainstalovaneho ffmpeg (winget install Gyan.FFmpeg).
  Binarky sa do gitu neukladaju.
#>
$ErrorActionPreference = "Stop"
$triple = "x86_64-pc-windows-msvc"
$dest = Join-Path $PSScriptRoot "..\src-tauri\binaries"
New-Item -ItemType Directory -Force -Path $dest | Out-Null

foreach ($tool in @("ffmpeg", "ffprobe")) {
    $cmd = Get-Command $tool -ErrorAction SilentlyContinue
    if (-not $cmd) {
        Write-Host "Chyba: '$tool' nie je nainstalovany. Spusti: winget install Gyan.FFmpeg" -ForegroundColor Red
        exit 1
    }
    # winget vytvara odkazy (symlink) - potrebujeme skutocny subor
    $src = (Get-Item -LiteralPath $cmd.Source)
    if ($src.LinkType) { $src = Get-Item -LiteralPath $src.Target }
    $out = Join-Path $dest "$tool-$triple.exe"
    Copy-Item -LiteralPath $src.FullName -Destination $out -Force
    Write-Host ("{0} -> {1} ({2:N0} MB)" -f $tool, $out, ((Get-Item $out).Length / 1MB))
}
