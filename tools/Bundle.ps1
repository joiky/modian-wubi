#requires -Version 7.0
# Local-only release archive: tested Windows package and tracked sources.
[CmdletBinding()]
param([switch]$Offline,[switch]$UseCurrentBuild)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$dist=Join-Path $root 'dist'
$exe=Join-Path $dist 'ModianWubi.exe'
$notice=Join-Path $root 'build\payload\NOTICE.txt'
$enc=[Text.UTF8Encoding]::new($false)

function Get-WorkspaceRevision {
    $repo=git rev-parse --show-toplevel
    if($LASTEXITCODE -or [IO.Path]::GetFullPath($repo) -ne [IO.Path]::GetFullPath($root)){
        throw 'Run this script in a Git checkout of modian-wubi'
    }
    $status=git status --porcelain --untracked-files=all
    if($LASTEXITCODE -or $status){throw 'Commit the tested sources before making an archive'}
    $rev=git rev-parse --verify HEAD
    if($LASTEXITCODE -or $rev -notmatch '^[0-9a-f]{40,64}$'){throw 'Missing Git revision'}
    return $rev
}
function Add-ZipText($archive,[string]$name,[string]$content) {
    $stream=$archive.CreateEntry($name).Open()
    try {
        $bytes=$enc.GetBytes($content)
        $stream.Write($bytes,0,$bytes.Length)
    } finally {$stream.Dispose()}
}
function Get-ZipEntryHash($entry) {
    $stream=$entry.Open()
    try {return (Get-FileHash -Algorithm SHA256 -InputStream $stream).Hash.ToLowerInvariant()}
    finally {$stream.Dispose()}
}
Push-Location $root
try {
    $revision=Get-WorkspaceRevision
    if (!$UseCurrentBuild) { & "$PSScriptRoot\Build.ps1" -Offline:$Offline }
    $project=[IO.File]::ReadAllText((Join-Path $root 'Cargo.toml'))
    if($project -notmatch '(?m)^version = "([0-9]+\.[0-9]+\.[0-9]+)"\r?$'){throw 'Workspace version missing'}
    $version=$Matches[1]
    if((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -ne $version){throw 'Package version mismatch'}
    $digest=(Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant()
    $sums=Join-Path $dist 'SHA256SUMS.txt'
    if((Get-Content -LiteralPath $sums -First 1) -cne "$digest  ModianWubi.exe"){throw 'Package digest mismatch'}
    $check=Start-Process -FilePath $exe -ArgumentList '--verify-package' -Wait -PassThru -WindowStyle Hidden
    if($check.ExitCode -ne 0){throw 'Invalid package'}
    $prefix="ModianWubi-$version/"
    $name="ModianWubi-$version-full.zip"
    $tmp=Join-Path $root ("build\source-"+[guid]::NewGuid().ToString('N')+".zip")
    $sources=@('Cargo.toml','Cargo.lock','LICENSE','README.md','.gitattributes','.gitignore','assets','crates','data','docs','tests/windows','tools')
    git archive --format=zip "--prefix=$($prefix)source/" "--output=$tmp" $revision -- @sources
    if($LASTEXITCODE){throw 'Source archive failed'}
    $archive=[IO.Compression.ZipFile]::Open($tmp,[IO.Compression.ZipArchiveMode]::Update)
    try {
        foreach($pair in @(@($exe,'ModianWubi.exe'),@($notice,'NOTICE.txt'))){
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,$pair[0],$prefix+$pair[1],[IO.Compression.CompressionLevel]::Optimal)
        }
        Add-ZipText $archive ($prefix+'SOURCE.txt') ("https://github.com/joiky/modian-wubi/commit/$revision"+[char]10+"source/README.md"+[char]10)
        Add-ZipText $archive ($prefix+'SHA256SUMS.txt') ("$digest  ModianWubi.exe"+[char]10)
    } finally { $archive.Dispose() }
    $archive=[IO.Compression.ZipFile]::OpenRead($tmp)
    try {
        $seen=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
        foreach($entry in $archive.Entries){
            $key=$entry.FullName
            if(!$seen.Add($key) -or !$key.StartsWith($prefix) -or $key -match '[:\\]|(^|/)(\.{1,2}|\.git|target|build|dist|\.ssh|\.codex|\.github)(/|$)|(^|/)(profile|learning[0-9]*)\.tsv$|\.(bak|pdb|key|pem|tmp|log)$'){
                throw "Unexpected archive entry $key"
            }
        }
        foreach($entry in 'ModianWubi.exe','NOTICE.txt','source/Cargo.lock','source/LICENSE','source/crates/tsf/src/service.rs','source/tools/Build.ps1','source/docs/validation.md'){
            if(!$seen.Contains($prefix+$entry)){throw "Missing archive entry $entry"}
        }
        if((Get-ZipEntryHash $archive.GetEntry($prefix+'ModianWubi.exe')) -ne $digest){throw 'Executable mismatch'}
        if((Get-ZipEntryHash $archive.GetEntry($prefix+'NOTICE.txt')) -ne (Get-FileHash -LiteralPath $notice).Hash){throw 'Notice mismatch'}
    } finally { $archive.Dispose() }
    if((Get-WorkspaceRevision) -cne $revision){throw 'Sources changed while packaging'}
    $full=Join-Path $dist $name
    [IO.File]::Move($tmp,$full,$true)
    $archiveHash=(Get-FileHash -LiteralPath $full).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText($sums,"$digest  ModianWubi.exe"+[char]10+"$archiveHash  $name"+[char]10,[Text.Encoding]::ASCII)
    "Source revision $revision"
    Get-Content -LiteralPath $sums
} finally { Pop-Location }
