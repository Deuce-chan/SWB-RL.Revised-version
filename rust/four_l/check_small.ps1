# Exercise the 9-game warm-up boundary with the real CUDA Graph and fixed L.
$ErrorActionPreference='Stop'
$root=Split-Path (Split-Path $PSScriptRoot)
$target=Join-Path $root 'rust/target/four_l_deterministic'
$out=(New-Item -Type Directory (Join-Path $target ('small-'+[guid]::NewGuid().ToString('N')))).FullName
Write-Output "results=$out"
$priorPath=$env:PATH
$priorConfig=$env:CUBLAS_WORKSPACE_CONFIG
Push-Location $root
try {
    $env:PATH="$root/.venv-cuda/Lib/site-packages/torch/lib;"+$priorPath
    $env:CUBLAS_WORKSPACE_CONFIG=':4096:8'
    foreach($n in 10,9,8,1) {
        & "$target/four_l.exe" "$out/$n" $n extended *> "$out/$n.log"
        if($LASTEXITCODE){throw "evaluation failed at $n"}
        $doc=Get-Content "$out/$n/rust_eval_0.json" -Raw | ConvertFrom-Json -Depth 100
        if($doc.wins.Count -ne $n -or $doc.moves.Count -ne $n){throw "incomplete batch $n"}
        if($n -eq 10){$baseline=$doc}
        foreach($i in 0..($n-1)){
            if($doc.wins[$i] -ne $baseline.wins[$i] -or
               ($doc.moves[$i] -join ',') -ne ($baseline.moves[$i] -join ',')){
                throw "different trajectory at batch $n game $i"
            }
        }
        Write-Output "eval $n OK"
    }
    & "$target/four_l.exe" "$out/train" 1 extended-learn *> "$out/train.log"
    if($LASTEXITCODE){throw 'single-game training failed'}
    & "$target/four_l.exe" "$out/resume" 1 extended-learn "$out/train/checkpoint_1.pt" *> "$out/resume.log"
    if($LASTEXITCODE -or !(Test-Path "$out/resume/checkpoint_2.pt")){throw 'single-game resume failed'}
    $report=Get-Content "$out/resume/rust_train_1.json" -Raw | ConvertFrom-Json -Depth 100
    if($report.start -ne 1 -or $report.steps -le 0 -or $report.deterministic_version -ne 1){throw 'invalid resume'}
    Write-Output 'single-game train and resume OK'
} finally {
    Pop-Location
    $env:PATH=$priorPath
    $env:CUBLAS_WORKSPACE_CONFIG=$priorConfig
}
