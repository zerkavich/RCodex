$ErrorActionPreference='Stop'
$exe=Join-Path $PSScriptRoot 'Codex Rust.exe'
if (-not (Test-Path -LiteralPath $exe)) {throw 'Build the application first.'}
$process=Start-Process -FilePath $exe -ArgumentList '--diagnose' -WorkingDirectory $PSScriptRoot -PassThru -WindowStyle Hidden
if (-not $process.WaitForExit(55000)) {
    $process.Kill()
    throw 'The diagnostic process timed out.'
}
$diagnostic=Get-Content -LiteralPath "$PSScriptRoot\data\diagnostics.json" -Raw | ConvertFrom-Json
$diagnostic
if (($process.ExitCode -ne 0) -or (-not $diagnostic.ok)) {throw 'Check the installed Codex CLI and account.'}
