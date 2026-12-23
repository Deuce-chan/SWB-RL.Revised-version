# Compare two separately built Four L runners. Keep every run in a new directory.
param(
    [Parameter(Mandatory)][string]$Before,
    [Parameter(Mandatory)][string]$After,
    [ValidateRange(1,1024)][int]$Games=81,
    [ValidateRange(1,51)][int]$Trials=5,
    [ValidateRange(1,128)][int]$Threads=8,
    [ValidateSet('extended','extended-sample','extended-learn')][string]$Mode='extended',
    [string]$Output
)
$ErrorActionPreference='Stop'
if ($Mode -eq 'extended-learn' -and $Games -gt 81) { throw 'Training memory budget not verified above 81 games' }
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$dirs=@{before=(Resolve-Path $Before).Path;after=(Resolve-Path $After).Path}
foreach ($name in 'gpu41.dll','four_l.bin') {
    if ((Get-FileHash (Join-Path $dirs.before $name)).Hash -ne (Get-FileHash (Join-Path $dirs.after $name)).Hash) {throw "different $name"}
}
if(!$Output){$Output=Join-Path $root ('rust/target/four_l_deterministic/pair-'+[guid]::NewGuid().ToString('N'))}
$out=(New-Item -ItemType Directory -Path $Output).FullName
Write-Output "results=$out"
$priorPath=$env:PATH
$priorConfig=$env:CUBLAS_WORKSPACE_CONFIG
$priorThreads=$env:SWB_FOUR_L_THREADS
Push-Location $root
try {
    $env:PATH="$root/.venv-cuda/Lib/site-packages/torch/lib;"+$priorPath
    $env:CUBLAS_WORKSPACE_CONFIG=':4096:8'
    $ref=@{}
    $checkpoints=@()
    $timing=@{before=@();after=@()}
    $report=if ($Mode -eq 'extended-learn'){'rust_train_0.json'}else{'rust_eval_0.json'}
    foreach($j in 1..$Trials){
        $order=if($j%2){'before','after'}else{'after','before'}
        foreach($label in $order) {
            $env:SWB_FOUR_L_THREADS=if ($label -eq 'before'){'1'}else{"$Threads"}
            $path=Join-Path $out "$label-$j"
            & (Join-Path $dirs[$label] 'four_l.exe') $path $Games $Mode *> "$path.log"
            if ($LASTEXITCODE) {throw "$label failed at $j"}
            $doc=[System.Text.Json.JsonDocument]::Parse([string](Get-Content -Raw -LiteralPath "$path/$report"))
            try {
                if ($label -eq 'after' -and ($doc.RootElement.GetProperty('deterministic_version').GetInt32() -ne 1 -or
                    $doc.RootElement.GetProperty('cpu_workers').GetInt32() -ne [Math]::Min($Threads,$Games))) {
                    throw 'Unexpected deterministic version or worker count'
                }
                foreach ($key in 'start','train','wins','moves','steps','delta','first','history') {
                    $value=$doc.RootElement.GetProperty($key).GetRawText()
                    if (!$ref.ContainsKey($key)){$ref[$key]=$value}
                    if ($ref[$key] -cne $value) {throw "mismatch $label $j $key"}
                }
                if ($Mode -eq 'extended-learn') {
                    $checkpoints+= "$path/checkpoint_$Games.pt"
                }
                $seconds=$doc.RootElement.GetProperty('total').GetDouble()
                if ($seconds -le 0) { throw 'invalid runtime' }
                $timing[$label]+=$seconds
                "$label $j $seconds" | Tee-Object -FilePath "$out/times.txt" -Append
            } finally {$doc.Dispose()}
        }
    }
    if($checkpoints.Count){
        & "$root/.venv-cuda/Scripts/python.exe" -B "$PSScriptRoot/compare_training.py" @checkpoints
        if ($LASTEXITCODE) {throw "model/Adam mismatch"}
    }
    function Get-Median($a) {
        $v=@($a|Sort-Object)
        ($v[[math]::Floor(($v.Count-1)/2)]+$v[[math]::Floor($v.Count/2)])/2
    }
    $a=Get-Median $timing.before
    $b=Get-Median $timing.after
    [ordered]@{mode=$Mode;games=$Games;trials=$Trials;threads=$Threads;before_sec=$a;after_sec=$b;speedup=$a/$b;timing=$timing;matched=$true}|ConvertTo-Json -Depth 4|Tee-Object -FilePath "$out/summary.json"
} finally {
    Pop-Location
    $env:PATH=$priorPath
    $env:SWB_FOUR_L_THREADS=$priorThreads
    $env:CUBLAS_WORKSPACE_CONFIG=$priorConfig
}
