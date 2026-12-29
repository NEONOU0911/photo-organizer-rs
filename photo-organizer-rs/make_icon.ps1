Add-Type -AssemblyName System.Drawing
$src = 'C:\Users\BlueDigital\Doubao\chats\2026-12-28\new-chat-2\photo-organizer-rs\icon\photo.png'
$dst = 'C:\Users\BlueDigital\Doubao\chats\2026-12-28\new-chat-2\photo-organizer-rs\src\app_icon.rgba'
$img = [System.Drawing.Image]::FromFile($src)
$side = 64
$bmp = New-Object System.Drawing.Bitmap $side, $side, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
$g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
$g.Clear([System.Drawing.Color]::Transparent)
$g.DrawImage($img, (New-Object System.Drawing.Rectangle 0, 0, $side, $side))
$g.Dispose()
$img.Dispose()

$bytes = New-Object byte[] ($side * $side * 4)
$i = 0
for ($y = 0; $y -lt $side; $y++) {
  for ($x = 0; $x -lt $side; $x++) {
    $c = $bmp.GetPixel($x, $y)
    $bytes[$i] = $c.R; $bytes[$i + 1] = $c.G; $bytes[$i + 2] = $c.B; $bytes[$i + 3] = $c.A
    $i += 4
  }
}
$bmp.Dispose()
[System.IO.File]::WriteAllBytes($dst, $bytes)
Write-Output ("wrote " + $dst + " " + $bytes.Length + " bytes")
