<#
.SYNOPSIS
    Measures what each feature of Hyalo costs and writes docs\perf\features.md and crates\core\src\costs.tsv.

.DESCRIPTION
    For each feature a copy of its own is started beside the real taskbar (--try), with its own settings folder and
    with its windows cloaked, so nothing is seen of it. It switches everything off, measures, switches the one feature on with
    made-up data, measures again, and once more while the feature is used (see crates\shell\src\cost.rs). What a feature
    costs is the difference to the same copy with everything off. Each is measured several times; the middle counts.

    Copies run at the same time: every number is about one process alone, and at rest they need next to nothing.
    Do not build anything meanwhile. Nothing goes online, no video is played, the taskbar and the wallpaper are not touched.

    Works in Windows PowerShell 5.1 and PowerShell 7.

.EXAMPLE
    .\scripts\cost.ps1
    .\scripts\cost.ps1 -Seconds 10 -Repeat 1 -Only look.visualizer,extra.widgets8 -Dry
#>
param(
    [int]$Seconds = 60,
    [int]$Repeat = 3,
    [int]$Parallel = 32,
    [string]$Exe = 'target\release\hyalo.exe',
    [string[]]$Only = @(),
    # How the program was built, for the report.
    [string]$Build = 'the release build',
    # Make the table again from the runs of the last time, without measuring.
    [switch]$Reuse,
    # Print the table and write no file.
    [switch]$Dry
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$inv = [Globalization.CultureInfo]::InvariantCulture
$Exe = (Resolve-Path $Exe).Path

# What cannot be measured this way, and why.
$skip = [ordered]@{
    'general.replace_taskbar' = 'would hide the Windows taskbar'
    'wallpaper.video'         = 'would play on the real desktop; measured on its own, see docs/wallpaper.md'
    'island.lyrics'           = 'goes online'
    'bar.island.github'       = 'goes online'
    'weather.town'            = 'goes online'
    'feeds.calendars'         = 'goes online'
    'feeds.github'            = 'goes online'
    'general.updates'         = 'goes online'
}
$list = & $Exe --costs | Out-String
$all = $list -split "`r?`n" | Where-Object { $_ } | ForEach-Object { $p = $_ -split "`t"; [pscustomobject]@{ Id = $p[0]; Title = $p[1] } }
if (-not $all) { throw 'the program gave no list of features' }
$ids = $all | Where-Object { -not $skip.Contains($_.Id) } | ForEach-Object Id
if ($Only) { $ids = @($Only -split ',') }

$work = Join-Path $root 'target\cost'
New-Item -ItemType Directory -Force $work | Out-Null
$jobs = New-Object System.Collections.Queue
if (-not $Reuse) { foreach ($n in 1..$Repeat) { foreach ($id in $ids) { $jobs.Enqueue(@($id, $n)) } } }
$running = @()
$total = $jobs.Count
$old = $env:HYALO_HOME, $env:HYALO_TOOLS_HOME
try {
    while ($jobs.Count -or $running) {
        while ($jobs.Count -and $running.Count -lt $Parallel) {
            $id, $n = $jobs.Dequeue()
            $folder = Join-Path $work "$id-$n"
            New-Item -ItemType Directory -Force $folder | Out-Null
            Remove-Item (Join-Path $folder 'cost.txt'), (Join-Path $folder 'config.toml') -ErrorAction SilentlyContinue
            $env:HYALO_HOME = $folder
            $env:HYALO_TOOLS_HOME = Join-Path $folder 'tools'
            $running += Start-Process $Exe -ArgumentList '--try', '--cost', $id, $Seconds -PassThru
            Start-Sleep -Milliseconds 300
        }
        Start-Sleep -Seconds 1
        $running = @($running | Where-Object { -not $_.HasExited })
        Write-Progress 'Measuring' -Status "$($total - $jobs.Count - $running.Count) of $total" -PercentComplete (100 * ($total - $jobs.Count - $running.Count) / $total)
    }
} finally {
    $env:HYALO_HOME, $env:HYALO_TOOLS_HOME = $old
    $running | Where-Object { -not $_.HasExited } | Stop-Process
}

function Get-Median([double[]]$v) {
    $s = @($v | Sort-Object)
    $n = $s.Count
    if ($n % 2) { return $s[($n - 1) / 2] }
    ($s[$n / 2 - 1] + $s[$n / 2]) / 2
}
$rows = foreach ($id in $ids) {
    $d = @{ rest = @(); busy = @() }
    foreach ($n in 1..$Repeat) {
        $file = Join-Path $work "$id-$n\cost.txt"
        if (-not (Test-Path $file)) { Write-Warning "$id, run ${n}: no numbers"; continue }
        $m = @{}
        foreach ($l in Get-Content $file) { $p = $l -split "`t"; $m[$p[1]] = @(2..5 | ForEach-Object { [double]::Parse($p[$_], $inv) }) }
        foreach ($k in 'rest', 'busy') {
            if (-not $m[$k]) { continue }
            $v = @(0..3 | ForEach-Object { $m[$k][$_] - $m['off'][$_] })
            # Now and then Windows takes memory from every idle program at once. The private bytes stay as they were
            # then, which gives such a run away; its memory says nothing.
            if ($v[0] -lt -2 -and $v[3] -gt $v[0] + 2) { Write-Warning "$id, run ${n}, ${k}: Windows trimmed memory meanwhile, left out"; continue }
            $d[$k] += , $v
        }
    }
    if (-not $d.rest) { continue }
    $r = [pscustomobject]@{ Id = $id; Title = ($all | Where-Object Id -eq $id).Title; Rest = $null; Busy = $null; Spread = 0.0 }
    $r.Rest = @(0..2 | ForEach-Object { $i = $_; [Math]::Max(0.0, (Get-Median ($d.rest | ForEach-Object { $_[$i] }))) })
    if ($d.busy) { $r.Busy = @(0..2 | ForEach-Object { $i = $_; [Math]::Max(0.0, (Get-Median ($d.busy | ForEach-Object { $_[$i] }))) }) }
    $mem = $d.rest | ForEach-Object { $_[0] } | Measure-Object -Minimum -Maximum
    $r.Spread = $mem.Maximum - $mem.Minimum
    $r
}
$rows = @($rows | Sort-Object { - ($_.Rest[0] + 10 * $_.Rest[1] + 2 * $_.Rest[2]) })
function Show($v, $least, $unit, $digits) { if ($v -lt $least) { "under $least$unit" } else { [Math]::Round($v, $digits).ToString($inv) + $unit } }
$cells = { param($l) if ($l) { (Show $l[0] 1 ' MB' 0), (Show $l[1] 0.1 ' %' 1), (Show $l[2] 0.1 ' %' 1) } else { '', '', '' } }
$table = $rows | ForEach-Object { '| ' + ((@($_.Title, "``$($_.Id)``") + (& $cells $_.Rest) + (& $cells $_.Busy)) -join ' | ') + ' |' }
if ($Dry) { $table; $rows | ForEach-Object { "$($_.Id) spread $([Math]::Round($_.Spread, 1)) MB" }; return }

$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name.Trim() -replace '\s+', ' '
$gb = [Math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)
$gpu = (Get-CimInstance Win32_VideoController | ForEach-Object Name) -join ', '
$machine = "$cpu, $gb GB, $gpu"
$date = Get-Date -Format 'yyyy-MM-dd'
$f = { param($v, $d) $v.ToString("0.$('#' * $d)", $inv) }
$tsv = @("# machine`t$machine", "# date`t$date", '# id, then memory in MB, processor in % of one core, graphics in %: at rest, and in use where that differs')
# From docs/wallpaper.md: a 1080p video in its own process.
$tsv += "wallpaper.video`t112`t6.3`t9"
$tsv += $rows | ForEach-Object { (@($_.Id) + @(foreach ($l in $_.Rest, $_.Busy) { if ($l) { (& $f $l[0] 1), (& $f $l[1] 2), (& $f $l[2] 1) } })) -join "`t" }
$utf = New-Object Text.UTF8Encoding $false
[IO.File]::WriteAllText("$root\crates\core\src\costs.tsv", ($tsv -join "`n") + "`n", $utf)
$md = @"
# What each feature costs

Written by ``scripts/cost.ps1``; do not edit by hand. Measured on $machine, Windows build $([Environment]::OSVersion.Version.Build), $date, with $Build.

Each number is the difference to the same process with every feature off: private working set, processor time as a share of one
core, and graphics use of the process, over $Seconds seconds, $Repeat times, the middle of them. "In use" is while the feature does
something: its page open, bars moving, a notice showing. Under 1 MB and under 0.1 % is noise and written so.
What the Windows compositor (dwm) needs to blur and move things is not in here: it belongs to another process.

| Feature | Setting | Memory | Processor | Graphics | Memory in use | Processor in use | Graphics in use |
|---|---|---|---|---|---|---|---|
| Live wallpaper, 1080p video (own process) | ``wallpaper.video`` | 112 MB | 6.3 % | 9 % | | | |
$($table -join "`n")

Not measured here:

$(($skip.GetEnumerator() | ForEach-Object { "- ``$($_.Key)``: $($_.Value)" }) -join "`n")
"@
[IO.File]::WriteAllText("$root\docs\perf\features.md", ($md -replace "`r`n", "`n") + "`n", $utf)
"$($rows.Count) features measured. The largest spread of memory between runs: $([Math]::Round(($rows | Measure-Object Spread -Maximum).Maximum, 1)) MB."
