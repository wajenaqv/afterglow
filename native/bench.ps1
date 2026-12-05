# Measures one process and everything under it for a while: private memory per
# kind of process, graphics memory, and CPU as a share of one core.
#   powershell -File native\bench.ps1 -ProcessId 1234 [-Wait 20] [-Seconds 30]
param([int]$ProcessId, [int]$Wait = 20, [int]$Seconds = 30)

function Get-Tree {
    $procs = Get-CimInstance Win32_Process
    $kids = @{}
    foreach ($p in $procs) { if (-not $kids.ContainsKey($p.ParentProcessId)) { $kids[$p.ParentProcessId] = @() }; $kids[$p.ParentProcessId] += $p }
    $out = @(); $todo = New-Object System.Collections.Queue
    $todo.Enqueue(($procs | Where-Object ProcessId -eq $ProcessId))
    while ($todo.Count) {
        $p = $todo.Dequeue()
        $kind = "app"
        if ($p.Name -eq "msedgewebview2.exe") { $kind = "browser"; if ($p.CommandLine -match "--type=([a-z-]+)") { $kind = $Matches[1] } }
        $out += [pscustomobject]@{ Id = $p.ProcessId; Kind = $kind; MB = $p.PrivatePageCount / 1MB; RamMB = $p.WorkingSetSize / 1MB; Cpu = ($p.KernelModeTime + $p.UserModeTime) / 1e7 }
        if ($kids.ContainsKey($p.ProcessId)) { foreach ($k in $kids[$p.ProcessId]) { $todo.Enqueue($k) } }
    }
    $out
}
# graphics memory of those processes, MB (dedicated + shared), from Windows' counters
function Get-Gpu($ids) {
    $sum = 0
    foreach ($name in "Dedicated Usage", "Shared Usage") {
        $c = Get-Counter "\GPU Process Memory(*)\$name" -ErrorAction SilentlyContinue
        foreach ($s in $c.CounterSamples) { if ($s.InstanceName -match "pid_(\d+)_" -and $ids -contains [int]$Matches[1]) { $sum += $s.CookedValue } }
    }
    $sum / 1MB
}
# how busy the graphics cards are with those processes, % (all engines added)
function Get-GpuLoad($ids) {
    $sum = 0
    $c = Get-Counter "\GPU Engine(*)\Utilization Percentage" -ErrorAction SilentlyContinue
    foreach ($s in $c.CounterSamples) { if ($s.InstanceName -match "pid_(\d+)_" -and $ids -contains [int]$Matches[1]) { $sum += $s.CookedValue } }
    $sum
}

Start-Sleep -Seconds $Wait
$a = Get-Tree; $t0 = Get-Date
$load = @()
while (((Get-Date) - $t0).TotalSeconds -lt $Seconds) { $load += Get-GpuLoad ($a.Id); Start-Sleep -Seconds 2 }
$b = Get-Tree; $secs = ((Get-Date) - $t0).TotalSeconds
$cpu = (($b | Measure-Object Cpu -Sum).Sum - ($a | Where-Object { $b.Id -contains $_.Id } | Measure-Object Cpu -Sum).Sum) / $secs * 100
$b | Group-Object Kind | ForEach-Object { "{0,-12} {1} process(es)  {2,7:N1} MB private  {3,7:N1} MB in RAM" -f $_.Name, $_.Count, ($_.Group | Measure-Object MB -Sum).Sum, ($_.Group | Measure-Object RamMB -Sum).Sum }
"TOTAL private {0:N1} MB, in RAM {1:N1} MB, processes {2}" -f ($b | Measure-Object MB -Sum).Sum, ($b | Measure-Object RamMB -Sum).Sum, $b.Count
"graphics memory {0:N1} MB" -f (Get-Gpu ($b.Id))
"CPU {0:N1}% of one core over {1:N0} s" -f $cpu, $secs
"graphics card load {0:N1}% (mean of {1} looks)" -f (($load | Measure-Object -Average).Average), $load.Count
