param([ValidateSet('extended','extended-learn','extended-sample')][string]$Mode='extended',[ValidateRange(1,1024)][int]$Batch=81,[string]$Resume,[switch]$ImportLegacy)
$ErrorActionPreference='Stop'
$root=Split-Path (Split-Path $PSScriptRoot)
if(Get-Process four_l,solo41 -ErrorAction SilentlyContinue){throw 'Wait for other runners to finish.'}
$python=Get-Process python,pythonw -ErrorAction SilentlyContinue
if($python | Where-Object { $_.Path -like "$root\*" }){throw 'Wait for Python runners in this checkout to finish.'}
if($python){Write-Warning 'Python is running. Check GPU usage before interpreting timings.'}
if($Mode -eq 'extended-learn' -and $Batch -gt 81){throw 'The PPO memory budget has only been tested up to 81 games.'}
if($ImportLegacy -and (!$Resume -or $Mode -ne 'extended-learn')){throw 'Legacy import requires -Resume and extended-learn'}
$target=Join-Path $root 'rust/target/four_l_deterministic'
if(!(Test-Path -LiteralPath "$target/four_l.exe")){throw 'Run rust/four_l/rebuild.ps1 first.'}
$priorPath=$env:PATH
$priorConfig=$env:CUBLAS_WORKSPACE_CONFIG
$out=Join-Path $target ("results-"+(Get-Date -Format yyyyMMdd-HHmmssfff))
New-Item -Type Directory $out|Out-Null
$extra=@()
if($Resume){$extra+= (Resolve-Path -LiteralPath $Resume).Path}
if($ImportLegacy){$extra+='--import-legacy'}
Push-Location $root
try{
    $env:PATH="$root/.venv-cuda/Lib/site-packages/torch/lib;"+$priorPath
    $env:CUBLAS_WORKSPACE_CONFIG=':4096:8'
    Write-Output "Four L deterministic v1. Output $out"
    & "$target/four_l.exe" $out $Batch $Mode @extra | Tee-Object -FilePath "$out/run.log"
    if($LASTEXITCODE){throw "Four L exited $LASTEXITCODE"}
}finally{
    Pop-Location
    $env:PATH=$priorPath
    $env:CUBLAS_WORKSPACE_CONFIG=$priorConfig
}
