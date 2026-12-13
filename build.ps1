[CmdletBinding()]
param([switch]$Offline, [switch]$Development)
$ErrorActionPreference='Stop'
$root=$PSScriptRoot
Push-Location
try {
    . "$root\dev.ps1"
    $arguments=@('build', '--locked')
    if ($Offline) {$arguments+='--offline'}
    $source="$root\build\target\debug\codex-rust.exe"
    $name='Codex Rust Debug.exe'
    if (-not $Development) {
        $arguments+=@('--release','--target-dir',"$root\build\optimized")
        $source="$root\build\optimized\release\codex-rust.exe"
        $name='Codex Rust.exe'
    }
    cargo @arguments
    if ($LASTEXITCODE -ne 0) {throw "Cargo failed. The previous build is untouched."}
    $destination=Join-Path $root $name
    $stage=Join-Path "$root\build" ($name+'.new')
    Copy-Item -LiteralPath $source -Destination $stage -Force
    if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $stage).Hash) {
        throw 'The packaged executable did not match the build.'
    }
    if (Test-Path -LiteralPath $destination) {
        if ((Get-FileHash -LiteralPath $destination).Hash -eq (Get-FileHash -LiteralPath $stage).Hash) {
            Remove-Item -LiteralPath $stage
        } else {
            [System.IO.File]::Replace($stage,$destination,"$root\build\previous-$name",$true)
        }
    } else {
        Move-Item -LiteralPath $stage -Destination $destination
    }
    Write-Host "Built $destination"
} finally {Pop-Location}
