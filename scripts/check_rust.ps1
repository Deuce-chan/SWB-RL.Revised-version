# Run from PowerShell. Never replace the training executables or update references.
[CmdletBinding()]
param(
    [string]$EngineDir,
    [ValidateRange(1,32)][int]$Workers = 7,
    [switch]$Quick,
    [switch]$Legacy
)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $target = 'rust/target/native'
    $out = "$target/release"
    $opts = @('--locked','--release','--manifest-path','rust/Cargo.toml','--target-dir',$target)
    & cargo build @opts --bins
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }
    & cargo test @opts --lib --bin batch_check --test native_cli
    if ($LASTEXITCODE -ne 0) { throw 'Rust unit or CLI tests failed' }
    # Cargo tests can rebuild the binaries. Start the worker only after all builds finish.
    if (!$EngineDir) { $EngineDir = $out }
    $engine = (Resolve-Path -LiteralPath $EngineDir).Path
    & "$out/batch_check.exe" --worker "$engine/v1_batch.exe" --games 256 --rounds 2 --workers 1 4 8
    if ($LASTEXITCODE -ne 0) { throw 'V1 trace mismatch' }
    if (!$Quick) {
        $id = [guid]::NewGuid().ToString('N')
        $report = "$target/replay-$id.json"
        $extra = @()
        if ($Legacy) { $extra += '--legacy' }
        & "$out/replay_check.exe" --engine "$engine/swb.exe" --workers $Workers --name $id @extra > $report
        $rc = $LASTEXITCODE
        Write-Output "Replay report: $report"
        if ($rc -ne 0) { throw 'Replay failed. Inspect the report before training.' }
        $data = Get-Content -Raw -LiteralPath $report | ConvertFrom-Json
        Write-Output "Matched $($data.cases) cases and $($data.frames) frames"
    }
} finally {
    Pop-Location
}
