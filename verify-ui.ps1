[CmdletBinding()]
param([switch]$SkipBuild,[int]$Width=1300)
$ErrorActionPreference='Stop'
$root=$PSScriptRoot
Push-Location
try {
    . "$root\dev.ps1"
    New-Item -ItemType Directory -Force -Path "$root\work" | Out-Null
    if (-not $SkipBuild) {
        cargo build --locked --offline
        if ($LASTEXITCODE -ne 0) {throw "Could not build the interface checks."}
    }
    $program="$root\build\target\debug\codex-rust.exe"
    $copy=Join-Path $root ("build\tmp\ui-"+[guid]::NewGuid().ToString('N')+'.exe')
    Copy-Item -LiteralPath $program -Destination $copy
    $started=[DateTime]::UtcNow
    $test=Start-Process -FilePath $copy -WorkingDirectory $root -ArgumentList '--qa','--qa-check','--qa-background','--width',"$Width" -PassThru -WindowStyle Hidden
    $path=Join-Path $root ("work\qa-"+$test.Id+"-check.json")
    if (-not $test.WaitForExit(135000)){
        $test.Kill()
        $null=$test.WaitForExit(5000)
        throw 'Timed out waiting for the isolated UI test.'
    }
    if (-not (Test-Path -LiteralPath $path)) {throw "UI checks exited before reporting results. Process exit code $($test.ExitCode)"}
    if ((Get-Item -LiteralPath $path).LastWriteTimeUtc -lt $started.AddSeconds(-1)) {throw 'UI check report predates this run.'}
    $report=Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
    $report | Select-Object ok,checked,elapsedMs,failed
    Write-Output "UI test report in $path"
    if (-not $report.ok -or $test.ExitCode -ne 0) {throw "UI checks failed. $($report.failed)"}
}
finally {
    if ($copy -and [IO.Path]::GetDirectoryName($copy) -eq "$root\build\tmp" -and [IO.Path]::GetFileName($copy) -match '^ui-[0-9a-f]{32}\.exe$') {
        Remove-Item -LiteralPath $copy -ErrorAction SilentlyContinue
    }
    Pop-Location
}
