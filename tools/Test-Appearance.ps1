#requires -Version 7.0
# Render local test fixtures only. No app installs, desktop capture or user settings.
[CmdletBinding()]
param([switch]$Offline, [switch]$UpdateDocs)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$target=Join-Path $root 'target'
$dir=Join-Path $root 'build\appearance'
$native=Join-Path $dir 'native'
$screens=Join-Path $dir 'build\ui-test'
$oldPreview=$env:MODIAN_PREVIEW_DIR
$oldPayload=$env:MODIAN_PAYLOAD_DIR
$oldTarget=$env:CARGO_TARGET_DIR

function New-PreviewTable([string[]]$Names) {
    Add-Type -AssemblyName System.Drawing
    $swatch=[Drawing.Image]::FromFile((Join-Path $native 'skin-00-light.bmp'))
    try {
        $w=$swatch.Width
        $h=$swatch.Height
        $swatch.Save((Join-Path $dir 'candidate.png'),[Drawing.Imaging.ImageFormat]::Png)
    } finally { $swatch.Dispose() }
    $dy=$h+14
    $image=[Drawing.Bitmap]::new(2*$w+148,$dy*$Names.Length+40)
    $g=[Drawing.Graphics]::FromImage($image)
    $font=[Drawing.Font]::new('Microsoft YaHei',14,[Drawing.GraphicsUnit]::Pixel)
    $ink=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(28,46,49))
    $hashes=[Collections.Generic.HashSet[string]]::new()
    try {
        $g.Clear([Drawing.Color]::FromArgb(247,249,249))
        $g.TextRenderingHint=[Drawing.Text.TextRenderingHint]::AntiAliasGridFit
        $g.DrawString('皮肤',$font,$ink,16,10)
        $g.DrawString('浅色',$font,$ink,110,10)
        $g.DrawString('深色',$font,$ink,(126+$w),10)
        for($i=0;$i -lt $Names.Length;$i++){
            $y=38+$dy*$i
            $g.DrawString($Names[$i],$font,$ink,16,($y+[int]($h/2)-11))
            $x=110
            foreach($tone in 'light','dark'){
                $file=Join-Path $native ('skin-{0:00}-{1}.bmp' -f $i,$tone)
                if(!$hashes.Add((Get-FileHash -LiteralPath $file).Hash)){throw "Duplicate preview: $file"}
                $picture=[Drawing.Image]::FromFile($file)
                try {
                    if($picture.Width -ne $w -or $picture.Height -ne $h){throw "Geometry changed: $file"}
                    $g.DrawImageUnscaled($picture,$x,$y)
                } finally {$picture.Dispose()}
                $x+=$w+16
            }
        }
        $image.Save((Join-Path $dir 'candidates.png'),[Drawing.Imaging.ImageFormat]::Png)
        "Native previews: $($hashes.Count), $w x $h"
    } finally {
        $ink.Dispose()
        $font.Dispose()
        $g.Dispose()
        $image.Dispose()
    }
}

Push-Location $root
try {
    $env:CARGO_TARGET_DIR=$target
    $env:MODIAN_PAYLOAD_DIR=$null
    $env:MODIAN_PREVIEW_DIR=$native
    $flags=@('--release','--locked')
    if($Offline){$flags+='--offline'}
    [void][IO.Directory]::CreateDirectory($native)
    $start=Get-Date
    cargo test -p modian-tsf @flags preview_tests
    if($LASTEXITCODE){throw 'Native preview test failed'}
    $lines=Get-Content -Encoding utf8 -LiteralPath 'crates/studio/src/settings.tsv'
    $settings=$lines | Where-Object {($_ -split "\t")[2] -eq 'skin'}
    $names=($settings -split "\t")[-1] -split '\|'
    $generated=@(Get-ChildItem -LiteralPath $native -Filter 'skin-*.bmp' | Where-Object {$_.LastWriteTime -ge $start})
    if($names.Count -lt 10 -or $generated.Count -ne $names.Count*2){throw 'Incomplete native previews'}
    New-PreviewTable $names
    foreach($dpi in 96,168) {
        $v=Join-Path $native "vertical-$dpi.bmp"
        if((Get-Item -LiteralPath $v).LastWriteTime -lt $start){throw "Stale candidate image $v"}
        $view=[Drawing.Image]::FromFile($v)
        try{
            if($view.Height -lt 90 -or $view.Width -lt 100){throw "Invalid vertical panel for $dpi DPI"}
            if($dpi -eq 96){$view.Save((Join-Path $dir 'vertical.png'),[Drawing.Imaging.ImageFormat]::Png)}
        } finally {$view.Dispose()}
    }

    cargo build -p modian-studio @flags --features visual-tests
    if($LASTEXITCODE){throw 'Cannot build the graphics test'}
    $exe=Join-Path $target 'release\ModianWubi.exe'
    $job=Start-Process -FilePath $exe -ArgumentList '--render-tests' -WorkingDirectory $dir -PassThru -WindowStyle Hidden -RedirectStandardError (Join-Path $dir 'studio.log')
    if(!$job.WaitForExit(120000)){throw "Graphics test still running, PID $($job.Id)"}
    $job.Refresh()
    if($job.ExitCode -ne 0){throw "Studio exited $($job.ExitCode), see $dir\studio.log"}
    $files=@(Get-ChildItem -LiteralPath $screens -Filter '*.png' | Where-Object {$_.LastWriteTime -ge $start})
    $expected=2*14+2*$names.Count+8
    if($files.Count -ne $expected){throw "Incomplete graphics test: $($files.Count)/$expected"}
    foreach($file in $files) {
        $view=[Drawing.Image]::FromFile($file.FullName)
        try {
            if($view.Width -lt 600 -or $view.Height -lt 400){throw "Invalid geometry: $($file.Name)"}
        } finally {$view.Dispose()}
    }
    "Studio screenshots: $($files.Count) in $screens"
    if($UpdateDocs){
        $dest=Join-Path $root 'docs'
        foreach($f in 'candidate.png','candidates.png','vertical.png'){
            Copy-Item -LiteralPath (Join-Path $dir $f) -Destination (Join-Path $dest $f)
        }
        $copies=@{'Main'='settings';'Trial'='preview';'Marks'='punctuation';'Skins'='skins';'Skin-05-dark'='night'}
        foreach($src in $copies.Keys){
            Copy-Item -LiteralPath (Join-Path $screens "$src.png") -Destination (Join-Path $dest ($copies[$src]+'.png'))
        }
    }
} finally {
    $env:MODIAN_PREVIEW_DIR=$oldPreview
    $env:MODIAN_PAYLOAD_DIR=$oldPayload
    $env:CARGO_TARGET_DIR=$oldTarget
    Pop-Location
}
