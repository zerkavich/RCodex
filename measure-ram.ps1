# Measure one running copy. No titles, command lines, account names or prompt text are exported.
[CmdletBinding()]
param(
    [int]$ProcessId,
    [ValidateRange(3,600)][int]$Samples=30,
    [ValidateRange(250,60000)][int]$IntervalMs=1000,
    [ValidateSet('window','browser','other')][string]$Scenario='window',
    [string]$OutputPath
)
$ErrorActionPreference='Stop'
$exe=Join-Path $PSScriptRoot 'Codex Rust.exe'
if (!$ProcessId) {
    $matchesOnDisk=@(Get-Process -Name 'Codex Rust' -ErrorAction SilentlyContinue |
        Where-Object {$_.Path -eq $exe})
    if ($matchesOnDisk.Count -ne 1) {throw 'Start one copy of Codex Rust or supply -ProcessId to select the running window.'}
    $ProcessId=$matchesOnDisk[0].Id
}
$root=Get-Process -Id $ProcessId
if ($root.Path -ne $exe -or !$root.MainWindowHandle) {throw 'Select the running desktop client in this checkout.'}
$started=$root.StartTime
$version=$root.MainModule.FileVersionInfo.ProductVersion
function Get-CodexProcessSnapshot {
    # Read only the identifiers used to establish parentage.
    $pairs=Get-CimInstance -ClassName Win32_Process -Property ProcessId,ParentProcessId
    $tree=@{}
    $tree[$ProcessId]=$started
    $queue=[Collections.Generic.Queue[int]]::new()
    $queue.Enqueue($ProcessId)
    while($queue.Count){
        $parent=$queue.Dequeue()
        foreach($pair in $pairs){
            $childId=[int]$pair.ProcessId
            if([int]$pair.ParentProcessId -ne $parent -or $tree.ContainsKey($childId)){continue}
            $proc=Get-Process -Id $childId -ErrorAction SilentlyContinue
            if(!$proc -or $proc.HasExited -or $proc.StartTime -lt $tree[$parent]){continue}
            $tree[$childId]=$proc.StartTime
            $queue.Enqueue($childId)
        }
    }
    $ws=0L; $privateBytes=0L; $count=0; $web=0; $cli=0
    foreach($id in $tree.Keys){
        $p=Get-Process -Id $id -ErrorAction SilentlyContinue
        if(!$p -or $p.HasExited -or $p.StartTime -ne $tree[$id]){continue}
        $count++; $ws+=$p.WorkingSet64; $privateBytes+=$p.PrivateMemorySize64
        if ($p.ProcessName -eq 'msedgewebview2'){$web++}
        if ($p.ProcessName -eq 'codex'){$cli++}
        if ($id -eq $ProcessId) {$uiWs=$p.WorkingSet64; $uiPrivate=$p.PrivateMemorySize64}
    }
    $root.Refresh()
    if($root.HasExited -or !$uiWs){throw 'Desktop client exited during the sample.'}
    [ordered]@{
        elapsedMs=$clock.ElapsedMilliseconds
        desktopWorkingSetMiB=[math]::Round($uiWs/1MB,2)
        desktopPrivateMiB=[math]::Round($uiPrivate/1MB,2)
        treeWorkingSetMiB=[math]::Round($ws/1MB,2)
        treePrivateMiB=[math]::Round($privateBytes/1MB,2)
        processes=$count; cliProcesses=$cli; webviewProcesses=$web
    }
}
$clock=[Diagnostics.Stopwatch]::StartNew()
$rows=@(for($i=0;$i -lt $Samples;$i++){
    $remaining=$i*$IntervalMs-$clock.ElapsedMilliseconds
    if($remaining -gt 0){Start-Sleep -Milliseconds ([int]$remaining)}
    [pscustomobject](Get-CodexProcessSnapshot)
})
$summary=[ordered]@{}
foreach($metric in @('desktopWorkingSetMiB','desktopPrivateMiB','treeWorkingSetMiB','treePrivateMiB','processes','cliProcesses','webviewProcesses')){
    $values=@($rows.$metric|Sort-Object)
    $summary[$metric]=[ordered]@{
        min=$values[0]
        median=[math]::Round(($values[[math]::Floor(($Samples-1)/2)]+$values[[math]::Floor($Samples/2)])/2,2)
        max=$values[-1]
    }
}
$report=[ordered]@{
    scenario=$Scenario; version=$version; dateUtc=[datetime]::UtcNow.ToString('yyyy-MM-dd',[Globalization.CultureInfo]::InvariantCulture)
    samples=$Samples; requestedIntervalMs=$IntervalMs; summary=$summary; readings=$rows
}
if ($OutputPath) {
    $dest=$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputPath)
    if([IO.Path]::GetExtension($dest) -ne '.json' -or (Test-Path -LiteralPath $dest)) {throw 'Supply a new .json path.'}
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest)) | Out-Null
    [IO.File]::WriteAllText($dest,($report|ConvertTo-Json -Depth 5)+[Environment]::NewLine)
}
[pscustomobject]$summary
