Add-Type -AssemblyName System.Drawing.Common

$w = 320; $h = 180
$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = 'AntiAlias'
$g.TextRenderingHint = 'ClearTypeGridFit'

# 背景：深色径向渐变（中心偏亮）
$bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
    (New-Object System.Drawing.Point(0, 0)),
    (New-Object System.Drawing.Point(0, $h)),
    [System.Drawing.Color]::FromArgb(255, 26, 22, 16),
    [System.Drawing.Color]::FromArgb(255, 6, 5, 4))
$g.FillRectangle($bg, 0, 0, $w, $h)
$bg.Dispose()

$gold = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 246, 199, 88))
$warm = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 255, 244, 222))
$pen  = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255, 246, 199, 88)), 4
$pen.Alignment = 'Inset'

# 电视机身（圆角矩形）+ 底座
$x = 42; $y = 42; $bw = 132; $bh = 86
$path = New-Object System.Drawing.Drawing2D.GraphicsPath
$r = 14
$path.AddArc($x, $y, $r * 2, $r * 2, 180, 90)
$path.AddArc($x + $bw - $r * 2, $y, $r * 2, $r * 2, 270, 90)
$path.AddArc($x + $bw - $r * 2, $y + $bh - $r * 2, $r * 2, $r * 2, 0, 90)
$path.AddArc($x, $y + $bh - $r * 2, $r * 2, $r * 2, 90, 90)
$path.CloseFigure()
$g.DrawPath($pen, $path)
$path.Dispose()

# 屏幕里的播放三角
$tri = @(
    (New-Object System.Drawing.Point(96, 66)),
    (New-Object System.Drawing.Point(96, 104)),
    (New-Object System.Drawing.Point(128, 85)))
$g.FillPolygon($gold, $tri)

# 底座
$g.FillRectangle($gold, $x + $bw / 2 - 22, $y + $bh, 44, 5)
$g.FillRectangle($gold, $x + $bw / 2 - 34, $y + $bh + 5, 68, 4)

# 文字 TV
$font = New-Object System.Drawing.Font('Segoe UI', 54, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
$g.DrawString('TV', $font, $warm, 190, 58)
$font.Dispose()

$outDir = 'C:\Users\TAN\Doubao\chats\2026-12-17\new-chat\TVAndroid\res\drawable-xhdpi'
if (-not (Test-Path $outDir)) { New-Item -ItemType Directory -Path $outDir | Out-Null }
$g.Dispose()
$bmp.Save((Join-Path $outDir 'banner.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Write-Output 'banner.png 320x180 已生成'
