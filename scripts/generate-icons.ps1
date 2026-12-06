Add-Type -AssemblyName System.Drawing
$iconDirectory = Join-Path $PSScriptRoot '../static/icons'
[System.IO.Directory]::CreateDirectory($iconDirectory) | Out-Null
foreach ($size in @(192, 512)) {
    $bitmap = [System.Drawing.Bitmap]::new($size, $size)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $graphics.Clear([System.Drawing.ColorTranslator]::FromHtml('#263348'))
    $paper = [System.Drawing.SolidBrush]::new([System.Drawing.ColorTranslator]::FromHtml('#f9f4e8'))
    $ink = [System.Drawing.Pen]::new([System.Drawing.ColorTranslator]::FromHtml('#263348'), $size * 0.018)
    $graphics.FillRectangle($paper, $size * 0.18, $size * 0.25, $size * 0.64, $size * 0.50)
    $graphics.DrawLine($ink, $size * 0.50, $size * 0.25, $size * 0.50, $size * 0.75)
    foreach ($row in @(0.38, 0.49, 0.60)) {
        $graphics.DrawLine($ink, $size * 0.25, $size * $row, $size * 0.43, $size * $row)
        $graphics.DrawLine($ink, $size * 0.57, $size * $row, $size * 0.75, $size * $row)
    }
    $bitmap.Save((Join-Path $iconDirectory "icon-$size.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $ink.Dispose()
    $paper.Dispose()
    $graphics.Dispose()
    $bitmap.Dispose()
}
