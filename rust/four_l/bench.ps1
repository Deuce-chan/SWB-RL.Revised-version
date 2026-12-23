$ErrorActionPreference='Stop'
$exe="$PSScriptRoot/../target/four_l_deterministic/four_l.exe"
$out=Join-Path "$PSScriptRoot/../target/four_l_deterministic" ('prod-'+(Get-Date -Format yyyyMMdd-HHmmss))
$r=Split-Path (Split-Path $PSScriptRoot)
$env:PATH="$r/.venv-cuda/Lib/site-packages/torch/lib;"+$env:PATH
$env:CUBLAS_WORKSPACE_CONFIG=':4096:8'
Push-Location $r
try{
if(Get-Process python,pythonw,solo41,four_l -ErrorAction SilentlyContinue){throw "Other runner active"}
Write-Output $out
& $exe "$out/search" 81 extended
if($LASTEXITCODE){throw "search failed"}
foreach($n in 64,128,256,512,1024,81){
    if(Get-Process python -ErrorAction SilentlyContinue){throw 'Python still active'}
    $mode=if($n -eq 81){'extended-learn'}else{'extended-sample'}
    & $exe "$out/$n" $n $mode
    if($LASTEXITCODE){throw "failed $n"}
    $file=if($n -eq 81){'rust_train_0.json'}else{'rust_eval_0.json'}
    $doc=[System.Text.Json.JsonDocument]::Parse([string](Get-Content "$out/$n/$file" -Raw))
    $a=@{}
    foreach($k in "steps","delta","wins","moves","roll"){$a[$k]=ConvertFrom-Json -InputObject $doc.RootElement.GetProperty($k).GetRawText() -Depth 50}
    $doc.Dispose()
    if($n -eq 81 -and ($a.steps -le 0 -or $a.delta -le 0)){throw 'no update'}
    if($prev){
        for($j=0;$j -lt [Math]::Min($prev.wins.Count,$n);$j++){
            if($prev.wins[$j] -ne $a.wins[$j] -or ($prev.moves[$j] -join ',') -ne ($a.moves[$j] -join ',')){throw "trajectory $n $j"}
        }
    }
    $prev=$a
    Write-Output "$n checked $($n/$a.roll) games/s"
}
}finally{Pop-Location}
