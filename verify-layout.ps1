[CmdletBinding()]
param([switch]$SkipBuild,[switch]$Optimized,[switch]$Visible)
$ErrorActionPreference='Stop'
$root=$PSScriptRoot
$copy=$null
Push-Location
try {
    . "$root\dev.ps1"
    New-Item -ItemType Directory -Force -Path "$root\work" | Out-Null
    if (!(Test-Path -LiteralPath "$root\work\timing\node_modules\motion-dom\package.json")) {
        throw 'Install the optional Motion reference package listed in RECONSTRUCTION.md.'
    }
    $node=(Get-Command node.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
    $source="$root\build\target\debug\codex-rust.exe"
    if ($Optimized) {
        $source="$root\build\tmp\layout-preview.exe"
        if (!$SkipBuild) {
            # Only the local test runner has debug assertions. The installed
            # program is untouched. Restore the ordinary Cargo output as well.
            try {
                cargo rustc --release --offline --locked --target-dir "$root\build\optimized" -- -C debug-assertions=yes
                if($LASTEXITCODE -ne 0){throw 'Preview build failed.'}
                Copy-Item -LiteralPath "$root\build\optimized\release\codex-rust.exe" -Destination $source -Force
            } finally {
                cargo build --release --offline --locked --target-dir "$root\build\optimized"
                if($LASTEXITCODE -ne 0){throw 'Could not restore the normal release build.'}
            }
        }
    } elseif (!$SkipBuild) {
        cargo build --offline --locked
        if($LASTEXITCODE -ne 0){throw 'Development build failed.'}
    }
    $copy=Join-Path $root ("build\tmp\layout-"+[guid]::NewGuid().ToString('N')+'.exe')
    Copy-Item -LiteralPath $source -Destination $copy
    $started=[DateTime]::UtcNow
    $scenario=@('--qa','--qa-match','--qa-tour','--qa-timing')
    if (!$Visible) { $scenario+='--qa-background' }
    $test=Start-Process -FilePath $copy -WorkingDirectory $root -ArgumentList $scenario -PassThru -WindowStyle Hidden
    $prefix=Join-Path $root ("work\qa-"+$test.Id)
    if (!$test.WaitForExit(70000)) {
        $test.Kill()
        $null=$test.WaitForExit(5000)
        throw 'The isolated timing test did not finish in 70 seconds.'
    }
    foreach ($log in @("$prefix.stage","$prefix.jsonl","$prefix-frames.csv")) {
        if(!(Test-Path -LiteralPath $log) -or (Get-Item -LiteralPath $log).LastWriteTimeUtc -lt $started.AddSeconds(-1)) {throw "No new test output at $log"}
    }
    if ($test.ExitCode -ne 0 -or (Get-Content -LiteralPath "$prefix.stage" -Raw) -ne 'done') {throw 'Test run did not finish.'}
    $json=& $node "$root\app\tests\replay\layout.cjs" "$prefix.jsonl" "$prefix-frames.csv"
    $rc=$LASTEXITCODE
    if(!$json){throw 'No position report. The window must remain unminimized, with motion enabled and enough space for both panels.'}
    $json | Set-Content -LiteralPath "$prefix-layout.json" -Encoding utf8
    $result=$json | ConvertFrom-Json
    $result.cases|Select-Object index,stage,positions,median_gap_ms,longest_gap_ms,max_position_error,passed|Format-Table -AutoSize
    Write-Output "Timing report in $prefix-layout.json"
    if($rc -ne 0 -or !$result.passed){throw 'Timing test failed. See the saved report.'}
} finally {
    if ($copy -and [IO.Path]::GetDirectoryName($copy) -eq "$root\build\tmp" -and [IO.Path]::GetFileName($copy) -match '^layout-[0-9a-f]{32}\.exe$') {
        Remove-Item -LiteralPath $copy -ErrorAction SilentlyContinue
    }
    Pop-Location
}
