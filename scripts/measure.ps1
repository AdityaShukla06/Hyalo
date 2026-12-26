<#
.SYNOPSIS
    Samples every process of Hyalo once a second and reports what it costs.

.DESCRIPTION
    Per process and in total: median and maximum private working set, private bytes, processor time as a share of
    one core, GPU use from the "GPU Engine" counters, and the number of handles. Processes that appear while it runs
    (the guard, a second copy) are picked up; processes that end are kept in the report with the samples they had.

    Works in Windows PowerShell 5.1 and PowerShell 7.

.EXAMPLE
    .\scripts\measure.ps1 -Seconds 120 -Label idle -Out docs\perf\idle.md
#>
param(
    [int]$Seconds = 120,
    [string]$Name = 'hyalo',
    [string]$Label = '',
    [string]$Out = ''
)
$ErrorActionPreference = 'Stop'

if (-not ('HyaloMeasure.Mem' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
namespace HyaloMeasure {
    public static class Mem {
        [StructLayout(LayoutKind.Sequential)]
        struct Counters {
            public uint cb, PageFaultCount;
            public UIntPtr PeakWorkingSetSize, WorkingSetSize, QuotaPeakPagedPoolUsage, QuotaPagedPoolUsage,
                QuotaPeakNonPagedPoolUsage, QuotaNonPagedPoolUsage, PagefileUsage, PeakPagefileUsage,
                PrivateUsage, PrivateWorkingSetSize, SharedCommitUsage;
        }
        [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
        [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
        [DllImport("kernel32.dll", EntryPoint = "K32GetProcessMemoryInfo")] static extern bool Info(IntPtr h, ref Counters c, uint cb);
        // Private working set and private bytes, or -1 when the process is gone.
        public static long[] Read(int pid) {
            IntPtr h = OpenProcess(0x1000, false, (uint)pid); // PROCESS_QUERY_LIMITED_INFORMATION
            if (h == IntPtr.Zero) return new long[] { -1, -1 };
            try {
                var c = new Counters();
                c.cb = (uint)Marshal.SizeOf(typeof(Counters));
                if (!Info(h, ref c, c.cb)) return new long[] { -1, -1 };
                return new long[] { (long)c.PrivateWorkingSetSize.ToUInt64(), (long)c.PrivateUsage.ToUInt64() };
            } finally { CloseHandle(h); }
        }
    }
}
'@
}

function Get-Median([double[]]$v) {
    if (-not $v -or $v.Count -eq 0) { return 0 }
    $s = $v | Sort-Object
    $n = $s.Count
    if ($n % 2) { return [double]$s[($n - 1) / 2] }
    return ([double]$s[$n / 2 - 1] + [double]$s[$n / 2]) / 2
}

# GPU use per process id, summed over its engines, in percent of one engine. The "GPU Engine" utilisation counter is a
# 100 ns timer: the busy time between two readings divided by the time between them. Get-Counter takes seconds for this
# counter set, so the raw values are read through CIM (about 0.1 s) and the difference is worked out here.
$gpuLast = @{}   # instance name -> @(raw busy, timestamp)
function Get-GpuByPid([int[]]$pids) {
    $r = @{}
    foreach ($p in $pids) { $r[$p] = 0.0 }
    if (-not $pids) { return $r }
    try {
        $filter = ($pids | ForEach-Object { "Name LIKE 'pid_$($_)[_]%'" }) -join ' OR '
        $rows = Get-CimInstance -ClassName Win32_PerfRawData_GPUPerformanceCounters_GPUEngine -Filter $filter -ErrorAction Stop
        foreach ($row in $rows) {
            if ($row.Name -notmatch '^pid_(\d+)_') { continue }
            $id = [int]$Matches[1]
            $busy = [double]$row.UtilizationPercentage
            $ts = [double]$row.Timestamp_Sys100NS
            if ($gpuLast.ContainsKey($row.Name)) {
                $dt = $ts - $gpuLast[$row.Name][1]
                if ($dt -gt 0) { $r[$id] += [math]::Max(0, 100.0 * ($busy - $gpuLast[$row.Name][0]) / $dt) }
            }
            $gpuLast[$row.Name] = @($busy, $ts)
        }
    } catch {
        # No GPU counters on this machine: report 0.
    }
    return $r
}

$samples = @{}   # pid -> list of sample objects
$last = @{}      # pid -> @(cpu seconds, timestamp)
$cores = [Environment]::ProcessorCount
$start = Get-Date
Write-Host "Sampling '$Name' for $Seconds s..."

$tick = 0
while (((Get-Date) - $start).TotalSeconds -lt $Seconds) {
    # Keep to one sample a second, whatever the sampling itself takes.
    $wait = ($start.AddSeconds($tick) - (Get-Date)).TotalMilliseconds
    if ($wait -gt 0) { Start-Sleep -Milliseconds ([int]$wait) }
    $tick++
    $procs = @(Get-Process -Name $Name -ErrorAction SilentlyContinue)
    $gpu = Get-GpuByPid ($procs | ForEach-Object { $_.Id })
    $now = Get-Date
    foreach ($p in $procs) {
        try { $p.Refresh() } catch { continue }
        if ($p.HasExited) { continue }
        $mem = [HyaloMeasure.Mem]::Read($p.Id)
        if ($mem[0] -lt 0) { continue }
        $cpuNow = $p.TotalProcessorTime.TotalSeconds
        $cpu = $null
        if ($last.ContainsKey($p.Id)) {
            $dt = ($now - $last[$p.Id][1]).TotalSeconds
            if ($dt -gt 0) { $cpu = 100.0 * ($cpuNow - $last[$p.Id][0]) / $dt }
        }
        $last[$p.Id] = @($cpuNow, $now)
        if (-not $samples.ContainsKey($p.Id)) { $samples[$p.Id] = New-Object System.Collections.ArrayList }
        [void]$samples[$p.Id].Add([pscustomobject]@{
            Tick = $tick; Time = $now; Pws = $mem[0] / 1MB; Priv = $mem[1] / 1MB; Cpu = $cpu; Gpu = $gpu[$p.Id]; Handles = $p.HandleCount
        })
    }
}

if ($samples.Count -eq 0) { Write-Warning "No process named '$Name' was seen."; exit 1 }

function Summarise($name, $rows) {
    $cpu = @($rows | Where-Object { $null -ne $_.Cpu } | ForEach-Object { [double]$_.Cpu })
    [pscustomobject]@{
        Process        = $name
        Samples        = @($rows).Count
        'PWS med MB'   = [math]::Round((Get-Median @($rows | ForEach-Object { $_.Pws })), 1)
        'PWS max MB'   = [math]::Round((@($rows | ForEach-Object { $_.Pws }) | Measure-Object -Maximum).Maximum, 1)
        'Priv med MB'  = [math]::Round((Get-Median @($rows | ForEach-Object { $_.Priv })), 1)
        'Priv max MB'  = [math]::Round((@($rows | ForEach-Object { $_.Priv }) | Measure-Object -Maximum).Maximum, 1)
        'CPU med %'    = [math]::Round((Get-Median $cpu), 2)
        'CPU max %'    = [math]::Round(($cpu | Measure-Object -Maximum).Maximum, 2)
        'GPU med %'    = [math]::Round((Get-Median @($rows | ForEach-Object { $_.Gpu })), 2)
        'GPU max %'    = [math]::Round((@($rows | ForEach-Object { $_.Gpu }) | Measure-Object -Maximum).Maximum, 2)
        'Handles med'  = [math]::Round((Get-Median @($rows | ForEach-Object { $_.Handles })), 0)
        'Handles max'  = (@($rows | ForEach-Object { $_.Handles }) | Measure-Object -Maximum).Maximum
    }
}

$table = @()
foreach ($procId in ($samples.Keys | Sort-Object)) { $table += Summarise "$Name ($procId)" $samples[$procId] }

# Totals: add up the processes sample by sample, then take median and maximum of the sums.
$bySecond = @{}
foreach ($procId in $samples.Keys) {
    foreach ($s in $samples[$procId]) {
        $k = $s.Tick
        if (-not $bySecond.ContainsKey($k)) { $bySecond[$k] = [pscustomobject]@{ Pws = 0.0; Priv = 0.0; Cpu = 0.0; HasCpu = $false; Gpu = 0.0; Handles = 0 } }
        $t = $bySecond[$k]
        $t.Pws += $s.Pws; $t.Priv += $s.Priv; $t.Gpu += $s.Gpu; $t.Handles += $s.Handles
        if ($null -ne $s.Cpu) { $t.Cpu += $s.Cpu; $t.HasCpu = $true }
    }
}
$totals = $bySecond.Values | ForEach-Object {
    $c = $null; if ($_.HasCpu) { $c = $_.Cpu }
    [pscustomobject]@{ Pws = $_.Pws; Priv = $_.Priv; Cpu = $c; Gpu = $_.Gpu; Handles = $_.Handles }
}
$table += Summarise 'total' $totals

$head = "CPU is a share of one core (100 % = one core busy; this machine has $cores logical processors). GPU is summed over the engines a process uses."
$table | Format-Table -AutoSize | Out-String -Width 200 | Write-Host
Write-Host $head

if ($Out) {
    $cols = $table[0].PSObject.Properties.Name
    $lines = @()
    if ($Label) { $lines += "### $Label"; $lines += '' }
    $lines += "Sampled for $Seconds s from $($start.ToString('yyyy-MM-dd HH:mm')). $head"
    $lines += ''
    $lines += '| ' + ($cols -join ' | ') + ' |'
    $lines += '|' + (($cols | ForEach-Object { '---' }) -join '|') + '|'
    foreach ($r in $table) { $lines += '| ' + (($cols | ForEach-Object { $r.$_ }) -join ' | ') + ' |' }
    $lines += ''
    Add-Content -Path $Out -Value $lines -Encoding UTF8
    Write-Host "Appended to $Out"
}
