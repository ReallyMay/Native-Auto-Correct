# Generate a Windows multi-resolution ICO from the canonical NAC artwork.
Add-Type -AssemblyName System.Drawing

$sourcePath = Join-Path $PSScriptRoot "..\assets\NAC ICON.jpg"
if (-not (Test-Path $sourcePath)) {
    throw "Canonical NAC icon artwork is missing: $sourcePath"
}
$source = [System.Drawing.Image]::FromFile($sourcePath)
try {
    if ($source.Width -ne $source.Height) {
        throw "NAC icon artwork must be square; found $($source.Width)x$($source.Height)."
    }

    $sizes = @(16, 24, 32, 48, 64, 128, 256)
    $images = @()
    foreach ($size in $sizes) {
        $bitmap = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
        try {
            $graphics.Clear([System.Drawing.Color]::White)
            $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
            $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
            $graphics.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
            $graphics.DrawImage($source, 0, 0, $size, $size)

            $stream = New-Object System.IO.MemoryStream
            try {
                $bitmap.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
                $images += ,$stream.ToArray()
            } finally {
                $stream.Dispose()
            }
        } finally {
            $graphics.Dispose()
            $bitmap.Dispose()
        }
    }

    $output = Join-Path $PSScriptRoot "..\assets\NAC-icon.ico"
    $directoryBytes = 6 + (16 * $sizes.Count)
    $offset = $directoryBytes
    $file = [System.IO.File]::Create($output)
    try {
        $writer = New-Object System.IO.BinaryWriter($file)
        $writer.Write([UInt16]0)
        $writer.Write([UInt16]1)
        $writer.Write([UInt16]$sizes.Count)
        for ($i = 0; $i -lt $sizes.Count; $i++) {
            $dimension = if ($sizes[$i] -eq 256) { [byte]0 } else { [byte]$sizes[$i] }
            $writer.Write($dimension)
            $writer.Write($dimension)
            $writer.Write([byte]0)
            $writer.Write([byte]0)
            $writer.Write([UInt16]1)
            $writer.Write([UInt16]32)
            $writer.Write([UInt32]$images[$i].Length)
            $writer.Write([UInt32]$offset)
            $offset += $images[$i].Length
        }
        foreach ($image in $images) { $writer.Write($image) }
        $writer.Flush()
    } finally {
        $file.Dispose()
    }

    $ico = [System.IO.File]::ReadAllBytes($output)
    if ($ico.Length -le $directoryBytes -or $ico[0] -ne 0 -or $ico[2] -ne 1 -or $ico[4] -ne $sizes.Count) {
        throw "Generated ICO failed its header validation."
    }
} finally {
    $source.Dispose()
}
Write-Host "Generated ../assets/NAC-icon.ico with 16, 24, 32, 48, 64, 128 and 256 pixel images."
