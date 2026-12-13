[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$encoding = [Text.UTF8Encoding]::new($false)
$dir = Join-Path $root 'licenses'
New-Item -Type Directory -Force -Path $dir | Out-Null
Push-Location
try {
    . "$root\dev.ps1"
    $data = cargo metadata --locked --offline --format-version 1 --filter-platform x86_64-pc-windows-msvc
    if ($LASTEXITCODE) {throw 'Cargo metadata failed.'}
    $packages = ($data | ConvertFrom-Json).packages | Where-Object {$_.name -ne 'codex-rust'} | Sort-Object name,version
    $lines = [Collections.Generic.List[string]]::new()
    $lines.AddRange([string[]]@(
        '# Third-party notices',
        '',
        'The following inventory covers the dependency graph Cargo resolves for Windows x64, including build dependencies. Individual packages may offer more than one license. The license expressions come from the locked manifests. File links point to the license, copyright, and notice files in those packages, supplemented by the upstream notices listed in licenses/upstream.json.',
        '',
        'The local changes to gpui-pre and gpui-pre-macros are described in [Reconstruction notes](RECONSTRUCTION.md). Their original notices remain alongside the two source trees. The app uses icons from gpui-kit-assets, including Lucide icons. OpenAI, Codex, and ChatGPT identify the products this independent client works with. The interlocking mark within the copper gear uses the [OpenAI icon from Bootstrap Icons](https://icons.getbootstrap.com/icons/openai/) under its [MIT license](licenses/bootstrap-icons.txt). The marks belong to their respective owners.',
        '',
        'The source archive excludes OpenAI desktop bundles, account data, browser profiles, external webpages, and the installed Codex CLI. The optional motion comparison uses separately installed copies of Motion and rust-anything.',
        '',
        '| Package | Version | License expression | Files |',
        '| --- | --- | --- | --- |'
    ))
    $additional=Get-Content -LiteralPath (Join-Path $dir 'upstream.json') -Raw | ConvertFrom-Json
    $seen = @{}
    foreach ($package in $packages) {
        $source = Split-Path -Parent $package.manifest_path
        $matchesByName = @(Get-ChildItem -LiteralPath $source -File -Force | Where-Object { $_.Name -match '^(LICEN[CS]E|COPYING|NOTICE|COPYRIGHT|UNLICENSE)([. _-].*)?$' -and $_.Length -gt 0 -and $_.Length -lt 1MB })
        foreach ($sub in @('LICENSES','licenses')) {
            $subdir = Join-Path $source $sub
            if ((Test-Path -LiteralPath $subdir -PathType Container)) {
                $matchesByName += @(Get-ChildItem -LiteralPath $subdir -File -Force | Where-Object { $_.Length -gt 0 -and $_.Length -lt 1MB })
                break
            }
        }
        $refs = @()
        foreach ($f in $matchesByName) {
            $hash = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
            if (-not $seen.ContainsKey($hash)) {
                $filename = $hash.Substring(0,20) + '.txt'
                $seen[$hash] = $filename
                Copy-Item -LiteralPath $f.FullName -Destination (Join-Path $dir $filename) -Force
            }
            $refs += "[$($f.Name)](licenses/$($seen[$hash]))"
        }
        $pkg = $package.name
        $version = $package.version
        if (-not $refs.Count) {
            $extra=$additional.PSObject.Properties[$pkg].Value
            if ($extra -and (Test-Path -LiteralPath (Join-Path $dir $extra.path))) {
                $refs += "[License](licenses/$($extra.path)) · [Source]($($extra.url)) $($extra.note)"
            } else {$refs += "[Source](https://crates.io/crates/$pkg/$version)"}
        }
        $lines.Add("| $pkg | $version | $($package.license) | $($refs -join ' · ') |")
    }
    [IO.File]::WriteAllLines((Join-Path $root 'THIRD_PARTY_NOTICES.md'),[string[]]$lines,$encoding)
    Write-Output "Recorded $($packages.Count) packages and $($seen.Count) distinct notice files."
} finally {Pop-Location}
