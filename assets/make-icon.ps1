# Draws assets/tking.ico: a rounded Dracula square with a ">_" prompt.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File assets/make-icon.ps1
param([string]$Out = (Join-Path $PSScriptRoot "tking.ico"))

Add-Type -AssemblyName System.Drawing

$background = [System.Drawing.ColorTranslator]::FromHtml("#282A36")
$accent = [System.Drawing.ColorTranslator]::FromHtml("#50FA7B")
$sizes = 16, 24, 32, 48, 64, 256

function New-RoundedPath([single]$size, [single]$radius) {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $radius * 2
    $path.AddArc(0, 0, $d, $d, 180, 90)
    $path.AddArc($size - $d, 0, $d, $d, 270, 90)
    $path.AddArc($size - $d, $size - $d, $d, $d, 0, 90)
    $path.AddArc(0, $size - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    $path
}

function New-IconBitmap([int]$size) {
    $bitmap = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $graphics.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $graphics.Clear([System.Drawing.Color]::Transparent)

    $path = New-RoundedPath $size ([single]($size * 0.22))
    $brush = New-Object System.Drawing.SolidBrush($background)
    $graphics.FillPath($brush, $path)
    $brush.Dispose()
    $path.Dispose()

    $stroke = [single][Math]::Max(1.6, $size * 0.095)
    $pen = New-Object System.Drawing.Pen($accent, $stroke)
    $pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
    $points = @(
        (New-Object System.Drawing.PointF([single]($size * 0.30), [single]($size * 0.34))),
        (New-Object System.Drawing.PointF([single]($size * 0.46), [single]($size * 0.50))),
        (New-Object System.Drawing.PointF([single]($size * 0.30), [single]($size * 0.66)))
    )
    $graphics.DrawLines($pen, $points)
    $graphics.DrawLine(
        $pen,
        [single]($size * 0.54), [single]($size * 0.68),
        [single]($size * 0.73), [single]($size * 0.68)
    )
    $pen.Dispose()
    $graphics.Dispose()
    $bitmap
}

function Get-PngBytes([System.Drawing.Bitmap]$bitmap) {
    $stream = New-Object System.IO.MemoryStream
    $bitmap.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
    $bytes = $stream.ToArray()
    $stream.Dispose()
    $bytes
}

# A 32-bit bottom-up DIB with an empty AND mask; Windows uses the alpha channel.
function Get-DibBytes([System.Drawing.Bitmap]$bitmap) {
    $size = $bitmap.Width
    $rect = New-Object System.Drawing.Rectangle(0, 0, $size, $size)
    $locked = $bitmap.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $pixels = New-Object byte[] ($locked.Stride * $size)
    [System.Runtime.InteropServices.Marshal]::Copy($locked.Scan0, $pixels, 0, $pixels.Length)
    $bitmap.UnlockBits($locked)

    $stream = New-Object System.IO.MemoryStream
    $writer = New-Object System.IO.BinaryWriter($stream)
    $maskStride = [int]([Math]::Floor(($size + 31) / 32) * 4)
    $writer.Write([uint32]40)
    $writer.Write([int32]$size)
    $writer.Write([int32]($size * 2))
    $writer.Write([uint16]1)
    $writer.Write([uint16]32)
    $writer.Write([uint32]0)
    $writer.Write([uint32]($size * $size * 4 + $maskStride * $size))
    $writer.Write([int32]0)
    $writer.Write([int32]0)
    $writer.Write([uint32]0)
    $writer.Write([uint32]0)
    for ($y = $size - 1; $y -ge 0; $y--) {
        $writer.Write($pixels, $y * $locked.Stride, $size * 4)
    }
    $writer.Write((New-Object byte[] ($maskStride * $size)))
    $writer.Flush()
    $bytes = $stream.ToArray()
    $writer.Dispose()
    $bytes
}

$frames = foreach ($size in $sizes) {
    $bitmap = New-IconBitmap $size
    [byte[]]$bytes = if ($size -eq 256) { Get-PngBytes $bitmap } else { Get-DibBytes $bitmap }
    $bitmap.Dispose()
    [pscustomobject]@{ Size = $size; Bytes = $bytes }
}

$stream = New-Object System.IO.MemoryStream
$writer = New-Object System.IO.BinaryWriter($stream)
$writer.Write([uint16]0)
$writer.Write([uint16]1)
$writer.Write([uint16]$frames.Count)
$offset = 6 + 16 * $frames.Count
foreach ($frame in $frames) {
    $dimension = if ($frame.Size -eq 256) { 0 } else { $frame.Size }
    $writer.Write([byte]$dimension)
    $writer.Write([byte]$dimension)
    $writer.Write([byte]0)
    $writer.Write([byte]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]32)
    $writer.Write([uint32]$frame.Bytes.Length)
    $writer.Write([uint32]$offset)
    $offset += $frame.Bytes.Length
}
foreach ($frame in $frames) {
    $writer.Write([byte[]]$frame.Bytes)
}
$writer.Flush()
[System.IO.File]::WriteAllBytes($Out, $stream.ToArray())
$writer.Dispose()
$stream.Dispose()

Write-Output ("icon: {0} ({1} frames, {2} bytes)" -f $Out, $frames.Count, (Get-Item $Out).Length)
