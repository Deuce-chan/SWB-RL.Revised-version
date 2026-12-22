# Run in a fresh PowerShell process from SWB-RL.
[CmdletBinding()]
param(
    [ValidateSet("llvm", "native", "lto", "pgo", "forge_std_strict", "forge_fast_strict")]
    [string]$Variant = "pgo",
    [string]$Forge,
    [string]$Profdata,
    [switch]$Publish
)
$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location -LiteralPath $root
if ($Publish -and $Variant -ne "pgo") { throw "Only the selected PGO recipe can be published directly" }
$comparison = (Join-Path $PSScriptRoot "target/compare6").Replace('\','/')
$lab = if ($Publish) { (Join-Path $PSScriptRoot "target/pgo-release").Replace('\','/') } else { $comparison }
$env:SWB_COMPILER_LAB = $lab
$triple = "x86_64-pc-windows-msvc"
$env:RUSTFLAGS = $null
$env:CARGO_ENCODED_RUSTFLAGS = $null
$env:CARGO_PROFILE_RELEASE_LTO = $null
$env:FORGE_LTO = $null
$env:LLVM_PROFILE_FILE = $null
$env:PYTHONDONTWRITEBYTECODE = "1"
$env:PYTHONUTF8 = "1"

function Build-ComparisonVariant([string]$Name) {
    $options = @("build", "--locked", "--offline", "--release", "--target", $triple,
        "--target-dir", "$lab/$Name", "--manifest-path", "rust/Cargo.toml",
        "--bin", "swb", "--bin", "v1_batch", "--bin", "basic_self_play", "--example", "v1_phases")
    if ($Name.StartsWith("forge_")) {
        & $Forge @options --no-store --no-llvm-fallback -j 6
    } else {
        & cargo @options -j 9
    }
    if ($LASTEXITCODE -ne 0) { throw "Build failed for $Name" }
}

if ($Variant.StartsWith("forge_")) {
    if (!$Forge) { $Forge = "$lab/forge/bin/forge.exe" }
    $env:FORGE_HOME = "$lab/forge-home"
    $env:FORGE_EXPERIMENTAL_WINDOWS = "1"
    $env:FORGE_OFFLINE = "1"
    $env:RUSTUP_TOOLCHAIN = "stable"
    $env:FORGE_TOOLCHAIN = "stable"
    $env:PATH = "$env:FORGE_HOME/bin;$env:PATH"
    & $Forge doctor
    if ($LASTEXITCODE -ne 0) { throw "Check the isolated Forge installation and plugin" }
}
switch ($Variant) {
    "native" { $env:RUSTFLAGS = "-Ctarget-cpu=native" }
    "lto" { $env:CARGO_PROFILE_RELEASE_LTO = "fat" }
    "forge_fast_strict" {
        $env:RUSTFLAGS = "-Ctarget-cpu=native"
        $env:FORGE_LTO = "1"
    }
    "pgo" {
        $sysroot = rustc --print sysroot
        $env:PATH = "$sysroot/bin;$env:PATH"
        if (!$Profdata) {
            $version = ((rustc --version) -split " ")[1]
            $bin = "lib/rustlib/$triple/bin/llvm-profdata.exe"
            $Profdata = "$sysroot/$bin"
            if (!(Test-Path -LiteralPath $Profdata)) {
                $Profdata = "$comparison/llvm-tools-$version-$triple/llvm-tools-preview/$bin"
            }
        }
        if (!(Test-Path -LiteralPath $Profdata)) { throw "Supply -Profdata for the matching LLVM tools" }
        $run = "$lab/profile-$([guid]::NewGuid())"
        New-Item -ItemType Directory -Path "$run/raw" | Out-Null
        $env:RUSTFLAGS = "-Cprofile-generate=$run/raw"
        Build-ComparisonVariant "train"
        $env:LLVM_PROFILE_FILE = "$run/raw/%m.profraw"
        & .venv-cuda/Scripts/python.exe -B rust/compiler_check.py profile
        if ($LASTEXITCODE -ne 0) { throw "Profile collection failed" }
        $env:LLVM_PROFILE_FILE = $null
        & $Profdata merge -o "$run/usage.profdata" "$run/raw"
        if ($LASTEXITCODE -ne 0) { throw "Profile merge failed" }
        $env:RUSTFLAGS = "-Cprofile-use=$run/usage.profdata"
    }
}
Build-ComparisonVariant $Variant
if ($Publish) {
    foreach ($suite in "seeds","interactions","10001","10002","10003","10004") {
        & .venv/Scripts/python.exe -B rust/compiler_check.py capture $suite
        if ($LASTEXITCODE -ne 0) { throw "Reference check failed for $suite" }
    }
    & .venv-cuda/Scripts/python.exe -B rust/compiler_check.py release
    if ($LASTEXITCODE -ne 0) { throw "Release check failed" }
}
