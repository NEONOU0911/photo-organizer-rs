# Build icon/app.icns (macOS app icon) from icon/photo.png.
# ASCII only: this file may be read as ANSI by Windows PowerShell 5.1.
# Usage: powershell -File make_icns.ps1
Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$src = Join-Path $root 'icon\photo.png'
$out = Join-Path $root 'icon\app.icns'

if (-not (Test-Path -LiteralPath $src)) { Write-Output "missing $src"; exit 1 }

$sizes = @(16, 32, 64, 128, 256, 512, 1024)
$types = @('icp4', 'icp5', 'icp6', 'ic07', 'ic08', 'ic09', 'ic10')

$img = [System.Drawing.Image]::FromFile($src)
"source=$($img.Width)x$($img.Height)" | Write-Output

$blobs = New-Object System.Collections.ArrayList
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $s = $sizes[$i]
    $bmp = New-Object System.Drawing.Bitmap($s, $s, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)
    $g.DrawImage($img, 0, 0, $s, $s)
    $g.Dispose()
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    [void]$blobs.Add($ms.ToArray())
    $ms.Dispose()
    $bmp.Dispose()
}
$img.Dispose()

function Write-BE32($bw, $v) {
    $bw.Write([byte](($v -shr 24) -band 0xFF))
    $bw.Write([byte](($v -shr 16) -band 0xFF))
    $bw.Write([byte](($v -shr 8) -band 0xFF))
    $bw.Write([byte]($v -band 0xFF))
}

$total = 8
foreach ($b in $blobs) { $total += 8 + $b.Length }

if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Force }
$fs = [System.IO.File]::Create($out)
$bw = New-Object System.IO.BinaryWriter($fs)
$bw.Write([System.Text.Encoding]::ASCII.GetBytes('icns'))
Write-BE32 $bw $total
for ($i = 0; $i -lt $blobs.Count; $i++) {
    $bw.Write([System.Text.Encoding]::ASCII.GetBytes($types[$i]))
    Write-BE32 $bw (8 + $blobs[$i].Length)
    $bw.Write($blobs[$i])
}
$bw.Flush()
$fs.Close()

"wrote $out ($((Get-Item $out).Length) bytes, $($blobs.Count) entries)"
