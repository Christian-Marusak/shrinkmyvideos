<#
  Prepares ffmpeg and ffprobe as a "sidecar" for Tauri (src-tauri/binaries).
  In Phase 1 it only copies them from an installed ffmpeg (winget install Gyan.FFmpeg).
  The binaries are not stored in git.
#>
$ErrorActionPreference = "Stop"
$triple = "x86_64-pc-windows-msvc"
$dest = Join-Path $PSScriptRoot "..\src-tauri\binaries"
New-Item -ItemType Directory -Force -Path $dest | Out-Null

foreach ($tool in @("ffmpeg", "ffprobe")) {
    $cmd = Get-Command $tool -ErrorAction SilentlyContinue
    if (-not $cmd) {
        Write-Host "Error: '$tool' is not installed. Run: winget install Gyan.FFmpeg" -ForegroundColor Red
        exit 1
    }
    # winget creates links (symlinks) - we need the real file
    $src = (Get-Item -LiteralPath $cmd.Source)
    if ($src.LinkType) { $src = Get-Item -LiteralPath $src.Target }
    $out = Join-Path $dest "$tool-$triple.exe"
    Copy-Item -LiteralPath $src.FullName -Destination $out -Force
    Write-Host ("{0} -> {1} ({2:N0} MB)" -f $tool, $out, ((Get-Item $out).Length / 1MB))
}
