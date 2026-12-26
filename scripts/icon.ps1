# Render the existing app/Glyph.qml brand paths into a multi-resolution Windows icon.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$images = [Collections.Generic.List[byte[]]]::new()
$sizes = 16,24,32,48,64,128,256
$brush = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#ff8269'))
$dark = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#191b22'))
$box = [Drawing.Drawing2D.GraphicsPath]::new()
$box.AddArc(0,0,12,12,180,90)
$box.AddArc(16,0,12,12,270,90)
$box.AddArc(16,16,12,12,0,90)
$box.AddArc(0,16,12,12,90,90)
$box.CloseFigure()
$shapes = @( (3,3,11,3,16,8,10,8,8,6,6,6,6,18,8,18,10,16,16,16,11,21,3,21), (11,9,19,9,22,12,19,15,11,15,14,12) )
foreach ($size in $sizes) {
    $bmp = [Drawing.Bitmap]::new($size,$size)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.ScaleTransform($size/28, $size/28)
    $g.FillPath($dark, $box)
    $g.TranslateTransform(1.5,2)
    foreach ($shape in $shapes) {
        [Drawing.PointF[]]$points = for($i=0; $i -lt $shape.Count; $i+=2) {
            [Drawing.PointF]::new($shape[$i],$shape[$i+1])
        }
        $g.FillPolygon($brush, $points)
    }
    $stream = [IO.MemoryStream]::new()
    $bmp.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
    $images.Add($stream.ToArray())
    $stream.Dispose()
    $g.Dispose()
    $bmp.Dispose()
}
$brush.Dispose()
$dark.Dispose()
$box.Dispose()
$bytes = [IO.MemoryStream]::new()
$writer = [IO.BinaryWriter]::new($bytes)
$writer.Write([uint16]0)
$writer.Write([uint16]1)
$writer.Write([uint16]$sizes.Length)
$offset = 6 + 16 * $sizes.Length
for ($i=0; $i -lt $sizes.Length; $i++) {
    $w = $sizes[$i] % 256
    $writer.Write([byte[]]@($w,$w,0,0,1,0,32,0))
    $writer.Write([uint32]$images[$i].Length)
    $writer.Write([uint32]$offset)
    $offset += $images[$i].Length
}
foreach ($image in $images) { $writer.Write($image) }
$writer.Flush()
$path = "$PWD/build/FrameDeck.ico"
if (!(Test-Path -LiteralPath $path) -or ![Linq.Enumerable]::SequenceEqual([IO.File]::ReadAllBytes($path),$bytes.ToArray())) {
    [IO.File]::WriteAllBytes($path,$bytes.ToArray())
}
$writer.Dispose()
$bytes.Dispose()
