# PowerShell 7. All compilation, tests and packaging stay on this machine.
[CmdletBinding()]
param([switch]$Offline,[switch]$PayloadOnly,[switch]$SkipChecks)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$payload=Join-Path $root 'build\payload'
$target=Join-Path $root 'target\bundle'
$oldPayload=$env:MODIAN_PAYLOAD_DIR
$oldFlags=$env:CARGO_ENCODED_RUSTFLAGS
$oldTarget=$env:CARGO_TARGET_DIR
function Invoke-CheckedCargo {
    & cargo @args
    if ($LASTEXITCODE) {throw "Cargo command failed ($args)"}
}
Push-Location $root
try {
    if (!(Test-Path -LiteralPath (Join-Path $root 'Cargo.lock'))) {throw 'Cargo.lock is required'}
    $flags=@('--locked','--release')
    if ($Offline) {$flags+='--offline'}
    [void][IO.Directory]::CreateDirectory($payload)
    $sysroot=& rustc --print sysroot
    $cargoDir=if($env:CARGO_HOME){$env:CARGO_HOME}else{Join-Path $env:USERPROFILE '.cargo'}
    $compilerFlags=@("--remap-path-prefix=$root=/modian","--remap-path-prefix=$cargoDir=/cargo",
        "--remap-path-prefix=$sysroot=/rust",'-Ctarget-feature=+crt-static','-Ccontrol-flow-guard=yes','-Clink-arg=/Brepro')
    $env:CARGO_ENCODED_RUSTFLAGS=($compilerFlags -join [char]31)
    $env:CARGO_TARGET_DIR=$target
    $env:MODIAN_PAYLOAD_DIR=$null
    $native='x86_64-pc-windows-msvc'
    $wow='i686-pc-windows-msvc'
    foreach($cpu in $native,$wow) {
        $key=if($cpu -eq $native){'x64'}else{'x86'}
        Invoke-CheckedCargo build -p modian-tsf --target $cpu @flags
        Copy-Item -LiteralPath (Join-Path $target "$cpu\release\modian_tsf.dll") -Destination (Join-Path $payload "$key.dll") -Force
    }
    & "$PSScriptRoot\Notices.ps1" -Destination (Join-Path $payload 'NOTICE.txt') -Offline:$Offline
    if (!$SkipChecks) {
        Invoke-CheckedCargo test -p modian-core -p modian-profile -p modian-windows -p modian-tsf --target $native @flags
        Invoke-CheckedCargo test -p modian-core -p modian-profile -p modian-windows -p modian-tsf --target $wow @flags
        & "$PSScriptRoot\Test-Windows.ps1" -CompileOnly
        foreach ($key in 'x64','x86') {
            Push-Location (Join-Path $root "build\abi\$key")
            try {
                & .\tsf_host.exe (Join-Path $payload "$key.dll")
                if ($LASTEXITCODE) {throw "TSF host failed ($key)"}
            } finally {Pop-Location}
        }
    }
    if ($PayloadOnly) {return}
    $env:MODIAN_PAYLOAD_DIR=$payload
    if (!$SkipChecks) { Invoke-CheckedCargo test -p modian-studio --target $native @flags }
    Invoke-CheckedCargo build -p modian-studio --target $native @flags
    $bin=Join-Path $target "$native\release\ModianWubi.exe"
    $check=Start-Process -FilePath $bin -ArgumentList '--verify-package' -WindowStyle Hidden -PassThru -Wait
    if ($check.ExitCode) {throw 'Package verification failed'}
    $folder=Join-Path $root 'dist'
    [void][IO.Directory]::CreateDirectory($folder)
    $out=Join-Path $folder 'ModianWubi.exe'
    Copy-Item -LiteralPath $bin -Destination $out -Force
    $hash=(Get-FileHash -Algorithm SHA256 -LiteralPath $out).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText((Join-Path $folder 'SHA256SUMS.txt'),"$hash  ModianWubi.exe"+[char]10,[Text.Encoding]::ASCII)
    Write-Output "$hash  $out"
} finally {
    $env:MODIAN_PAYLOAD_DIR=$oldPayload
    $env:CARGO_ENCODED_RUSTFLAGS=$oldFlags
    $env:CARGO_TARGET_DIR=$oldTarget
    Pop-Location
}
