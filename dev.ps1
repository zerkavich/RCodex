$env:TEMP = "$PSScriptRoot\build\tmp"
$env:TMP = $env:TEMP
$env:TMPDIR = $env:TEMP
$env:CARGO_HOME = 'D:\cargo-home'
$env:CARGO_TARGET_DIR = "$PSScriptRoot\build\target"
$env:CARGO_BUILD_JOBS = '6'
$env:PROCESSOR_ARCHITECTURE = 'AMD64'
$env:CARGO_HTTP_TIMEOUT = '240'
$env:CARGO_NET_RETRY = '6'
New-Item -ItemType Directory -Path $env:TEMP -Force | Out-Null
Set-Location "$PSScriptRoot\app"
