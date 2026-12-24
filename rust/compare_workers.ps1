# Compare two SWB2 workers with identical actions. Run from the repository root.
param(
    [Parameter(Mandatory)][string]$Before,
    [Parameter(Mandatory)][string]$After,
    [string]$Check = "$PSScriptRoot/target/release/batch_check.exe",
    [ValidateRange(1, 100)][int]$Pairs = 5,
    [int[]]$Workers = @(1, 8)
)
$ErrorActionPreference = 'Stop'
$bins = @((Resolve-Path -LiteralPath $Before).Path, (Resolve-Path -LiteralPath $After).Path)
$checker = (Resolve-Path -LiteralPath $Check).Path
if ($bins[0] -eq $bins[1]) { throw 'Provide two different worker paths' }
$expected = $null
$rows = foreach ($pair in 1..$Pairs) {
    $order = if ($pair % 2) { 0, 1 } else { 1, 0 }
    foreach ($i in $order) {
        $out = & $checker --worker $bins[$i] --games 256 --rounds 6 --workers @Workers
        if ($LASTEXITCODE -ne 0) { throw "Worker $($bins[$i]) failed" }
        $result = @($out | ForEach-Object { $_ | ConvertFrom-Json })
        if ($result.Count -ne $Workers.Count) { throw 'Incomplete batch results' }
        foreach ($sample in $result) {
            if (!$sample.sha256 -or $sample.games -ne 1536) { throw 'Invalid batch result' }
            if (!$expected) { $expected = $sample }
            if ($expected.sha256 -ne $sample.sha256 -or $expected.steps -ne $sample.steps) {
                throw "Mismatch in pair $pair for $($bins[$i]) ($($sample.workers) workers)"
            }
            [pscustomobject]@{
                version = @('before','after')[$i]
                pair = $pair
                workers = $sample.workers
                games_s = $sample.games_s
                steps = $sample.steps
                sha256 = $sample.sha256
            }
        }
    }
}
$rows | Group-Object version, workers | ForEach-Object {
    $rates = @($_.Group.games_s | Sort-Object)
    $mid = [int][Math]::Floor($rates.Count / 2)
    $median = if ($rates.Count % 2) { $rates[$mid] } else { ($rates[$mid-1] + $rates[$mid]) / 2 }
    Write-Host ("{0} median {1:F2} games/s (min {2:F2}, max {3:F2})" -f $_.Name, $median, $rates[0], $rates[-1])
}
$rows
