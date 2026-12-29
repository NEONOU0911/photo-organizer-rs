Add-Type -AssemblyName System.Drawing
$src = 'C:\Users\BlueDigital\Doubao\chats\2026-12-28\new-chat-2\photo-organizer-rs\icon\photo.png'
$dst = 'C:\Users\BlueDigital\Doubao\chats\2026-12-28\new-chat-2\photo-organizer-rs\icon\app.ico'
$sizes = @(16, 24, 32, 48, 64, 128, 256)

$img = [System.Drawing.Image]::FromFile($src)
$images = @()
foreach ($s in $sizes) {
  $bmp = New-Object System.Drawing.Bitmap $s, $s, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
  $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
  $g.Clear([System.Drawing.Color]::Transparent)
  $g.DrawImage($img, (New-Object System.Drawing.Rectangle 0, 0, $s, $s))
  $g.Dispose()
  $ms = New-Object System.IO.MemoryStream
  $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
  $images += ,@($s, $ms.ToArray())
  $bmp.Dispose(); $ms.Dispose()
}
$img.Dispose()

$fs = [System.IO.File]::Create($dst)
$bw = New-Object System.IO.BinaryWriter $fs
$bw.Write([UInt16]0); $bw.Write([UInt16]1); $bw.Write([UInt16]$images.Count)
$offset = 6 + 16 * $images.Count
foreach ($e in $images) {
  $s = $e[0]; $bytes = $e[1]
  $dim = if ($s -ge 256) { 0 } else { $s }
  $bw.Write([byte]$dim); $bw.Write([byte]$dim)
  $bw.Write([byte]0); $bw.Write([byte]0)
  $bw.Write([UInt16]1); $bw.Write([UInt16]32)
  $bw.Write([UInt32]$bytes.Length); $bw.Write([UInt32]$offset)
  $offset += $bytes.Length
}
foreach ($e in $images) { $bw.Write($e[1]) }
$bw.Flush(); $bw.Dispose(); $fs.Dispose()

$b = [System.IO.File]::ReadAllBytes($dst)
$n = [BitConverter]::ToUInt16($b, 4)
Write-Output ("ico=" + $dst + " bytes=" + $b.Length + " count=" + $n)
for ($i = 0; $i -lt $n; $i++) { $o = 6 + $i * 16; $w = $b[$o]; if ($w -eq 0) { $w = 256 }; Write-Output ("  " + $w + "px  " + [BitConverter]::ToUInt32($b, $o + 8) + " bytes") }
