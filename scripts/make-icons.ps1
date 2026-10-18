# Renders the Keres icon set from the 1024px Chromium master render.
# Run from the repo root: powershell -File scripts/make-icons.ps1
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$tmp = Join-Path $env:TEMP "opencode\logo1024.png"
$icons = Join-Path (Get-Location) "src-tauri\icons"
$site = Join-Path (Get-Location) "site\public"
$master = [System.Drawing.Bitmap]::FromFile($tmp)

function Save-Sized([int]$size, [string]$path) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)
    $g.DrawImage($master, 0, 0, $size, $size)
    $g.Dispose()
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    Write-Output "wrote $path"
}

# Tauri bundle set
Save-Sized 1024 (Join-Path $icons "icon.png")
Save-Sized 32 (Join-Path $icons "32x32.png")
Save-Sized 128 (Join-Path $icons "128x128.png")
Save-Sized 256 (Join-Path $icons "128x128@2x.png")
# Site touch icon
Save-Sized 180 (Join-Path $site "apple-touch-icon.png")

# Multi-size ICO with PNG-compressed entries (Vista+; perfect for Win10/11).
function New-Ico([int[]]$sizes, [string]$path) {
    $entries = @()
    foreach ($s in $sizes) {
        $bmp = New-Object System.Drawing.Bitmap($s, $s)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.Clear([System.Drawing.Color]::Transparent)
        $g.DrawImage($master, 0, 0, $s, $s)
        $g.Dispose()
        $ms = New-Object System.IO.MemoryStream
        $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
        $entries += @{ Size = $s; Bytes = $ms.ToArray() }
        $ms.Dispose()
    }
    $fs = [System.IO.File]::Create($path)
    $bw = New-Object System.IO.BinaryWriter($fs)
    $bw.Write([uint16]0); $bw.Write([uint16]1); $bw.Write([uint16]$entries.Count)
    $offset = 6 + 16 * $entries.Count
    foreach ($e in $entries) {
        $w = if ($e.Size -ge 256) { 0 } else { $e.Size }
        $bw.Write([byte]$w); $bw.Write([byte]$w)
        $bw.Write([byte]0); $bw.Write([byte]0)
        $bw.Write([uint16]1); $bw.Write([uint16]32)
        $bw.Write([uint32]$e.Bytes.Length); $bw.Write([uint32]$offset)
        $offset += $e.Bytes.Length
    }
    foreach ($e in $entries) { $bw.Write($e.Bytes) }
    $bw.Close(); $fs.Close()
    Write-Output "wrote $path"
}

New-Ico @(16, 24, 32, 48, 64, 128, 256) (Join-Path $icons "icon.ico")
$master.Dispose()
Copy-Item (Join-Path $icons "keres-logo.svg") (Join-Path $site "icon.svg") -Force
Write-Output "site icon.svg synced"
