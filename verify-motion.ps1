[CmdletBinding()]
param([string]$RustAnything = "$PSScriptRoot\build\ra\debug\rust-anything.exe")
$ErrorActionPreference='Stop'
$root=$PSScriptRoot
$source=Join-Path $root 'app\tests\replay'
$work=Join-Path $root 'work\compare'
if (-not (Test-Path -LiteralPath $RustAnything -PathType Leaf)) {
    $RustAnything=(Get-Command rust-anything.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
}
$RustAnything=(Resolve-Path -LiteralPath $RustAnything).Path
if (-not (Test-Path -LiteralPath "$root\work\timing\node_modules\motion-dom\package.json")) {
    throw 'Install motion-dom@15.0.2 into work\timing as shown in README.md for the optional replay.'
}
Push-Location
try {
    . "$root\dev.ps1"
    Set-Location -LiteralPath $root
    New-Item -ItemType Directory -Path $work -Force | Out-Null
    rustc --edition 2024 "$source\positions.rs" -O -o "$work\positions.exe"
    if ($LASTEXITCODE) {throw 'Could not compile the timing runner.'}
    & $RustAnything app record $work --no-traps --inputs "$source\cases.jsonl" -- node "$source\positions.cjs"
    if ($LASTEXITCODE) {throw 'Recording the reference failed.'}
    & $RustAnything app replay $work --build "$work\positions.exe"
    if ($LASTEXITCODE) {throw 'One or more position comparisons failed.'}
    Get-Content -LiteralPath "$work\rust\app-cases\replay-report.md"
} finally {Pop-Location}
