param([Parameter(Mandatory)][string]$Weights,[Parameter(Mandatory)][string]$CudaInclude,[switch]$FusedSample)
$ErrorActionPreference='Stop'
$rust=Split-Path $PSScriptRoot
$target=Join-Path $rust 'target/four_l_deterministic'
$build=Join-Path $rust 'target/fast'
$Weights=(Resolve-Path -LiteralPath $Weights).Path
$CudaInclude=(Resolve-Path -LiteralPath $CudaInclude).Path
if((Get-FileHash $Weights).Hash -ne 'A4660D33E5A7EA6CDE4E2948F542C31A9D69BEAC56537BEA0544A6A1B01DEABE'){throw 'Incorrect converted checkpoint'}
if(Get-Process four_l -ErrorAction SilentlyContinue){throw 'Wait for active run'}
New-Item -Type Directory -Force $target|Out-Null
Push-Location $PSScriptRoot
try{
    if($FusedSample){./gpu.cmd $CudaInclude fused}else{./gpu.cmd $CudaInclude}
    if($LASTEXITCODE){throw 'GPU build failed'}
    cargo rustc --target-dir $build --manifest-path ../Cargo.toml --bin four_l --features four-l --locked --offline --release -- -L "native=$target"
    if($LASTEXITCODE){throw 'Rust build failed'}
    Copy-Item "$build/release/four_l.exe" "$target/"
    if($Weights -ne (Join-Path $target 'four_l.bin')){Copy-Item -LiteralPath $Weights -Destination "$target/four_l.bin"}
}finally{Pop-Location}
