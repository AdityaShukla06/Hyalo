<#
.SYNOPSIS
    Reads a trial copy of Hyalo the way a screen reader does, while it opens its panels and settings pages unseen.
.DESCRIPTION
    Prints how many different elements were found, of which kinds, those without a name, and the slowest answer. It
    shows what a screen reader can read; how it sounds only listening can tell.
#>
param([string]$Exe = "$PSScriptRoot\..\target\fast\hyalo.exe", [int]$Seconds = 60)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class HyaloWins {
    delegate bool F(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(F f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    public static IntPtr[] Of(uint pid) {
        var l = new List<IntPtr>();
        EnumWindows((h, x) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) l.Add(h); return true; }, IntPtr.Zero);
        return l.ToArray();
    }
}
'@
$folder = "$PSScriptRoot\..\target\reader"
if (Test-Path $folder) { Remove-Item -Recurse -Force $folder }
$env:HYALO_HOME = (New-Item -ItemType Directory $folder).FullName
$env:HYALO_TEST = '1'; $env:HYALO_SOAK = "$Seconds"
$p = Start-Process $Exe '--try --drill soak' -PassThru
$null = $p.Handle
$A = [System.Windows.Automation.AutomationElement]
$seen = @{}; $none = @{}; $gone = 0; $slow = 0
while (-not $p.HasExited) {
    foreach ($h in [HyaloWins]::Of($p.Id)) {
        try {
            $w = $A::FromHandle($h)
            $t = [Diagnostics.Stopwatch]::StartNew()
            $all = $w.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)
            $slow = [Math]::Max($slow, $t.ElapsedMilliseconds)
            foreach ($e in $all) {
                $c = $e.Current
                $k = $c.ControlType.ProgrammaticName -replace 'ControlType.', ''
                $seen["$k|$($c.Name)"] = 1
                if (-not $c.Name) { $none["$($w.Current.Name)|$k|$($c.BoundingRectangle)|after: $(Get-Content "$folder\soak.txt" -Tail 1)"] = 1 }
            }
        }
        catch { $gone++ }
    }
    Start-Sleep -Milliseconds 200
}
"exit $($p.ExitCode); $($seen.Count) different elements; asked $gone times for something just gone; slowest window $slow ms"
($seen.Keys | ForEach-Object { ($_ -split '\|')[0] } | Group-Object | ForEach-Object { "$($_.Name) $($_.Count)" }) -join ', '
"without a name: $($none.Count)"
$none.Keys | Select-Object -First 25
if (Test-Path "$folder\crash.txt") { Get-Content "$folder\crash.txt" -TotalCount 20 }
[IO.File]::WriteAllLines("$folder\names.txt", [string[]]($seen.Keys | Sort-Object))
