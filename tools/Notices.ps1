# Build a plain-text third party notice from exactly the locked Windows dependencies.
[CmdletBinding()]
param([string]$Destination, [switch]$Offline)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
if (!$Destination) {$Destination=Join-Path $root 'build\payload\NOTICE.txt'}
$blocks=[Text.StringBuilder]::new()
$seen=[Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
function Add-LicenseText([string]$name,[string]$text) {
    $copy=$text.Replace([string][char]13,'').Trim()
    if (!$copy) {throw "Empty notice for $name"}
    if (!$seen.ContainsKey($copy)) {$seen.Add($copy,[Collections.Generic.List[string]]::new())}
    $seen[$copy].Add($name)
}
function Add-LicenseFile([string]$name,[string]$file) {
    Add-LicenseText $name ([IO.File]::ReadAllText($file))
}
Push-Location $root
try {
    $argsList=@('metadata','--locked','--format-version','1','--filter-platform','x86_64-pc-windows-msvc')
    if ($Offline) {$argsList+='--offline'}
    $metadata=& cargo @argsList
    if ($LASTEXITCODE) {throw 'Cannot read Cargo metadata'}
    $pkgs=($metadata|ConvertFrom-Json).packages | Where-Object { $_.source } | Sort-Object name,version
    [void]$blocks.AppendLine([IO.File]::ReadAllText((Join-Path $root 'data\NOTICE.txt')))
    foreach($file in 'LICENSE','data\LICENSE.jidian.txt','data\LICENSE.pinyin.txt','data\AUTHORS.pinyin.txt','data\LICENSE.wubi98.txt') {
        [void]$blocks.AppendLine($file).AppendLine([IO.File]::ReadAllText((Join-Path $root $file)))
    }
    [void]$blocks.AppendLine('Rust dependencies and build tools, Windows x64 and x86').AppendLine('Where a package offers a choice, the Apache-2.0 license above may apply. Additional applicable notices follow.')
    $boost=($pkgs|Where-Object name -eq 'error-code'|Select-Object -First 1).manifest_path
    foreach ($package in $pkgs) {
        $where=Split-Path -Parent $package.manifest_path
        $name="$($package.name) $($package.version)"
        [void]$blocks.AppendLine("$name   $($package.license)   https://crates.io/crates/$($package.name)/$($package.version)")
        $found=$false
        foreach ($entry in Get-ChildItem -LiteralPath $where -File | Sort-Object Name) {
            if ($entry.Name -match '^(LICEN[CS]E|COPYRIGHT|NOTICE|COPYING)' ) {
                Add-LicenseFile "$name / $($entry.Name)" $entry.FullName
                $found=$true
            }
        }
        if (!$found -and $package.name -eq 'clipboard-win') {
            Add-LicenseFile "$name / Boost Software License" (Join-Path (Split-Path -Parent $boost) 'LICENSE')
            $found=$true
        }
        if (!$found -and $package.license -notmatch 'Apache-2.0') {throw "Missing license for $name"}
        if ($package.name -eq 'epaint_default_fonts') {
            foreach ($entry in (Get-ChildItem -LiteralPath (Join-Path $where 'fonts') -Filter '*.txt' | Sort-Object Name)) {
                Add-LicenseFile "$name / fonts/$($entry.Name)" $entry.FullName
            }
        }
    }
    foreach ($pair in $seen.GetEnumerator()) {
        [void]$blocks.AppendLine().AppendLine(('='*72)).AppendLine(($pair.Value -join ', ')).AppendLine().AppendLine($pair.Key)
    }
    $rust=Join-Path (& rustc --print sysroot) 'share\doc\rust'
    $standard=Join-Path $rust 'COPYRIGHT-library.html'
    if (Test-Path -LiteralPath $standard) {
        $plain=[Net.WebUtility]::HtmlDecode(([IO.File]::ReadAllText($standard) -replace '<[^>]*>',''))
        [void]$blocks.AppendLine().AppendLine($plain)
    } else {
        [void]$blocks.AppendLine('Rust standard library. Copyright The Rust Project Developers, Apache-2.0 OR MIT. https://doc.rust-lang.org/stable/COPYRIGHT-library.html')
    }
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $Destination))
    [IO.File]::WriteAllText($Destination,$blocks.ToString().Replace([string][char]13,''),[Text.UTF8Encoding]::new($false))
    Write-Output "Collected notices for $($pkgs.Count) Windows dependencies."
} finally { Pop-Location }
