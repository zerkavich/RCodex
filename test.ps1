[CmdletBinding()]
param([switch]$SkipServer,[switch]$CheckInstalledMotion,[switch]$CheckSpeech)
$ErrorActionPreference='Stop'
$root=$PSScriptRoot

function Invoke-CodexRustTests {
    param([switch]$Loopback)
    $launch=[System.Diagnostics.ProcessStartInfo]::new()
    $launch.FileName=(Get-Command cargo.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
    $launch.WorkingDirectory=Join-Path $root 'app'
    $launch.Arguments='test --locked --offline'
    $launch.UseShellExecute=$false
    $launch.CreateNoWindow=$true
    if ($CheckSpeech) {$launch.EnvironmentVariables['CHECK_LOCAL_SPEECH']='1'}
    if ($CheckInstalledMotion) {$launch.EnvironmentVariables['CHECK_LOCAL_MOTION']='1'}
    if ($Loopback) {
        $fresh=Join-Path $root ("work\integration-"+[Guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Path $fresh -Force | Out-Null
        $launch.Arguments+=' cli_loopback -- --ignored --nocapture'
        $launch.EnvironmentVariables['CODEX_HOME']=$fresh
        foreach ($name in @('OPENAI_API_KEY','CODEX_API_KEY','OPENAI_BASE_URL','OPENAI_API_BASE')) {
            $launch.EnvironmentVariables.Remove($name)
        }
    }
    $process=[System.Diagnostics.Process]::Start($launch)
    try {
        $process.WaitForExit()
        if ($process.ExitCode -ne 0) {throw "Tests failed with exit code $($process.ExitCode)."}
    } finally {$process.Dispose()}
}
Push-Location
try {
    . "$root\dev.ps1"
    Invoke-CodexRustTests
    if (-not $SkipServer) {Invoke-CodexRustTests -Loopback}
} finally {Pop-Location}
