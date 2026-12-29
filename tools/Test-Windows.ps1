# Local Windows SDK ABI checks. No registration or installation occurs.
[CmdletBinding()]
param(
    [ValidateSet('both','x64','x86')][string]$Arch='both',
    [switch]$SkipBuild,
    [switch]$Offline,
    [switch]$Stress,
    [switch]$CompileOnly
)
$ErrorActionPreference='Stop'
if($Stress -and $CompileOnly){throw 'Stress tests require running the compiled host'}
$testArgs=@()
if($Stress){$testArgs+='--stress'}
$root=Split-Path -Parent $PSScriptRoot
$package=Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
if ($package -notmatch '(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"') {throw 'Expected a release version in Cargo.toml'}
$version=[version]$Matches[1]
$vswhere=Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs= & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Install Visual Studio C++ Build Tools and the Windows 11 SDK' }
$vc=Join-Path $vs 'VC\Auxiliary\Build\vcvarsall.bat'
$opts=@('--release','--locked')
if ($Offline) { $opts+='--offline' }
Push-Location $root
try {
    foreach ($cpu in 'x64','x86') {
        if ($Arch -ne 'both' -and $cpu -ne $Arch) {continue}
        $folder=Join-Path $root "build\abi\$cpu"
        [void][IO.Directory]::CreateDirectory($folder)
        $msvc='x64'
        $target=@()
        $dll='target\release\modian_tsf.dll'
        if ($cpu -eq 'x86') {
            $msvc='x64_x86'
            $target=@('--target','i686-pc-windows-msvc')
            $dll='target\i686-pc-windows-msvc\release\modian_tsf.dll'
        }
        if (!$SkipBuild -and !$CompileOnly) {
            cargo build -p modian-tsf @opts @target
            if ($LASTEXITCODE) { throw "Cargo failed ($cpu)" }
        }
        Push-Location $folder
        try {
            foreach ($pair in @{'installed'='tsf_probe';'tsf_host'='tsf_host'}.GetEnumerator()) {
                $src=Join-Path $root ('tests\windows\'+$pair.Key+'.cpp')
                $exe=$pair.Value+'.exe'
                $flags='/nologo /std:c++20 /W4 /EHsc /utf-8 /O2 /MT /permissive- /guard:cf /DUNICODE /D_UNICODE /DWIN32_LEAN_AND_MEAN /DNOMINMAX /D_WIN32_WINNT=0x0A00 /DWINVER=0x0A00 /DSTRICT'
                $flags+=" /DMD_MAJOR=$($version.Major) /DMD_MINOR=$($version.Minor) /DMD_PATCH=$($version.Build)"
                $libs='advapi32.lib ole32.lib oleaut32.lib uuid.lib user32.lib gdi32.lib uiautomationcore.lib'
                $line='call "{0}" {1} >nul && cl {2} "{3}" /Fe:{4} {5} /link /guard:cf /DYNAMICBASE /NXCOMPAT /Brepro' -f $vc,$msvc,$flags,$src,$exe,$libs
                & $env:ComSpec /d /c $line
                if ($LASTEXITCODE) {throw "SDK host compilation failed ($cpu)"}
            }
            if (!$CompileOnly) {
                $absolute=(Resolve-Path -LiteralPath (Join-Path $root $dll)).Path
                & .\tsf_host.exe $absolute @testArgs
                if ($LASTEXITCODE) {throw "TSF checks failed ($cpu)"}
            }
        } finally {Pop-Location}
    }
} finally {Pop-Location}
