Add-Type -AssemblyName System.Drawing.Common
$src = 'C:\Users\TAN\Doubao\chats\2026-12-17\new-chat\YangShipinTV\res\app.png'
$img = [System.Drawing.Bitmap]::FromFile($src)
$root = 'C:\Users\TAN\Doubao\chats\2026-12-17\new-chat\TVAndroid\res'
$sizes = @{ 'mipmap-mdpi' = 48; 'mipmap-hdpi' = 72; 'mipmap-xhdpi' = 96; 'mipmap-xxhdpi' = 144; 'mipmap-xxxhdpi' = 192 }
foreach ($k in $sizes.Keys) {
    $dir = Join-Path $root $k
    if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
    $s = $sizes[$k]
    $bmp = New-Object System.Drawing.Bitmap($s, $s)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = 'HighQualityBicubic'
    $g.Clear([System.Drawing.Color]::Transparent)
    $g.DrawImage($img, 0, 0, $s, $s)
    $g.Dispose()
    $bmp.Save((Join-Path $dir 'ic_launcher.png'), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    Write-Output ("$k  $s x $s")
}
$img.Dispose()
