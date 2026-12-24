# Run from the repository root. Requires a trusted deterministic v1 checkpoint.
param([Parameter(Mandatory)][string]$LegacyCheckpoint,
      [string]$Runner="$PSScriptRoot/../target/four_l_deterministic")
$ErrorActionPreference='Stop'
$old=(Resolve-Path -LiteralPath $LegacyCheckpoint).Path
$base=(Resolve-Path -LiteralPath $Runner).Path
$priorPath=$env:PATH
$priorConfig=$env:CUBLAS_WORKSPACE_CONFIG
$priorLimit=$env:SWB_FOUR_L_REPLY_LIMIT
try {
    $out="$base\run-$([guid]::NewGuid().ToString('N'))"
    New-Item -ItemType Directory -Path $out|Out-Null
    $env:PATH="$PWD\.venv-cuda\Lib\site-packages\torch\lib;"+$env:PATH
    $env:CUBLAS_WORKSPACE_CONFIG=':4096:8'
    $env:SWB_FOUR_L_REPLY_LIMIT='10'
    function Invoke-ResumeCase([string]$Name, [string[]]$Options, [string]$ErrorText){
        & "$base/four_l.exe" "$out/$Name" 1 extended-learn @Options *> "$out/$Name.log"
        if ($ErrorText) {
            if (!$LASTEXITCODE -or !(Select-String -SimpleMatch -Path "$out/$Name.log" -Pattern $ErrorText) -or (Get-ChildItem "$out/$Name" -Filter *.pt)) {throw "bad $Name"}
        }elseif ($LASTEXITCODE -or !(Get-ChildItem "$out/$Name" -Filter *.pt)) {throw "error $Name"}
        Write-Output "pass $Name"
    }
    Write-Output $out
    Invoke-ResumeCase train @()
    Invoke-ResumeCase resume @("$out/train/checkpoint_1.pt")
    Invoke-ResumeCase legacyRejected @($old) 'Missing Four L'
    Invoke-ResumeCase legacyImport @($old,'--import-legacy')
    Invoke-ResumeCase bypass @("$out/train/checkpoint_1.pt",'--import-legacy') 'Legacy import requires'
    $env:SWB_FOUR_L_REPLY_LIMIT='30'
    Invoke-ResumeCase mismatch @("$out/train/checkpoint_1.pt") 'Incompatible Four L'
}finally{
    $env:PATH=$priorPath
    $env:CUBLAS_WORKSPACE_CONFIG=$priorConfig
    $env:SWB_FOUR_L_REPLY_LIMIT=$priorLimit
}
