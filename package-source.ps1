[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath($PSScriptRoot)
$base = $root.TrimEnd('\') + '\'
$target = Join-Path $root 'Codex Rust source.zip'
$work = Join-Path $root 'work'
New-Item -ItemType Directory -Path $work -Force | Out-Null
$temp = Join-Path $work ("source-" + [Guid]::NewGuid().ToString('N') + '.zip')
$paths = [Collections.Generic.List[string]]::new()
$files = @(
    '.gitignore','.gitattributes','.github\workflows\windows.yml','README.md','AGENTS.md','agent.md','RECONSTRUCTION.md','THIRD_PARTY_NOTICES.md',
    'measure-ram.ps1','docs\USER_GUIDE.md',
    'app\assets\codex-rust.svg','app\assets\codex-rust-small.svg','app\assets\codex-rust.ico','app\assets\codex-notification.wav',
    'build.ps1','dev.ps1','check.ps1','test.ps1','verify-motion.ps1','verify-ui.ps1','verify-layout.ps1','notices.ps1','package-source.ps1',
    'app\.cargo\config.toml','app\Cargo.toml','app\Cargo.lock','app\build.rs',
    'app\tests\motion.jsonl','app\tests\record.cjs','app\tests\replay\cases.jsonl',
    'app\tests\replay\positions.cjs','app\tests\replay\positions.rs','app\tests\replay\layout.cjs',
    'app\tests\replay\viewer.cjs','app\tests\replay\viewer.html',
    'app\tests\replay\measure.cjs','app\tests\replay\bounds.json','app\tests\replay\alignment.html'
)
foreach ($rel in $files) {
    if (-not (Test-Path -LiteralPath (Join-Path $root $rel) -PathType Leaf)) {throw "Missing $rel"}
    $paths.Add($rel)
}
foreach ($rel in @('docs\images','docs\checks','app\src','app\vendor\gpui-pre','app\vendor\gpui-pre-macros','licenses')) {
    foreach ($file in Get-ChildItem -LiteralPath (Join-Path $root $rel) -File -Recurse -Force) {
        if (-not $file.FullName.StartsWith($base,[StringComparison]::OrdinalIgnoreCase) -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {throw 'Unexpected linked file.'}
        if ($file.Extension -notin @('.rs','.md','.toml','.txt','.json','.png','.jsonl','.csv') -and ($file.Name -notin @('LICENSE-APACHE','gpui.manifest.xml','gpui.rc'))) {throw "Review unexpected file $($file.Name) before packaging."}
        $paths.Add($file.FullName.Substring($base.Length))
    }
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip=[IO.Compression.ZipFile]::Open($temp,[IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($relative in ($paths | Sort-Object -Unique)) {
        $original=Join-Path $root $relative
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$original,$relative.Replace('\','/'),[IO.Compression.CompressionLevel]::Optimal) | Out-Null
    }
} finally {$zip.Dispose()}
$reader=[IO.Compression.ZipFile]::OpenRead($temp)
try {
    if ($reader.Entries.Count -ne $paths.Count) {throw 'Archive file count is wrong.'}
    foreach ($entry in $reader.Entries) {
        $name=$entry.FullName.Replace('/','\')
        if ($name -notin $paths) {throw "Unexpected archive entry $name"}
        $stream=$entry.Open()
        try {$digest=(Get-FileHash -InputStream $stream -Algorithm SHA256).Hash} finally {$stream.Dispose()}
        if ($digest -ne (Get-FileHash -LiteralPath (Join-Path $root $name) -Algorithm SHA256).Hash) {throw "File mismatch for $name"}
    }
} finally {$reader.Dispose()}
if (Test-Path -LiteralPath $target -PathType Leaf) {
    [IO.File]::Replace($temp,$target,(Join-Path $work 'previous-source.zip'),$true)
} else {
    [IO.File]::Move($temp,$target)
}
Write-Output "Verified $($paths.Count) source and notice files."
Get-FileHash -LiteralPath $target
