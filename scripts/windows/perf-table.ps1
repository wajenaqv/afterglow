# The release notes' table (WS9-3): perf-suite.ps1's CSVs as one markdown
# table, a row per wallpaper, 0.1.24 (web) next to 0.2.0 (native GPU and CPU).
#
#   powershell -File scripts\windows\perf-table.ps1 -Old perf\0.1.24-release.csv -New perf\0.2.0-release.csv

param(
    [Parameter(Mandatory = $true)][string]$Old,
    [Parameter(Mandatory = $true)][string]$New
)
$before = @(Import-Csv $Old); $after = @(Import-Csv $New)
$rows = $before + $after
$walls = @($rows | ForEach-Object { $_.wallpaper } | Select-Object -Unique)
# A wallpaper with no CPU version yet isn't drawn natively on the CPU path (a
# web one before WS8-1, nothing since). The log says so only when that changes
# ("as a web wallpaper" or "not drawn", "natively on"); a switch that keeps it
# says nothing, so it carries over from the row before, in the order measured.
$kind = @{}
foreach ($r in $after) {
    if ($r.path -ne "cpu") { continue }
    if ($r.drawn -match "web wallpaper|not drawn") { $now = "web" } elseif ($r.drawn -match "natively") { $now = "native" }
    $kind[$r.wallpaper] = $now
}
function Get-Cell($wall, $path) {
    $r = $rows | Where-Object { $_.wallpaper -eq $wall -and $_.path -eq $path } | Select-Object -First 1
    if (-not $r) { return $null }
    $web = $path -eq "cpu" -and $kind[$wall] -eq "web"
    [pscustomobject]@{ mb = [double]$r.private_mb; cpu = [double]$r.cpu_core; gpu = [double]$r.gpu_mem_mb; web = $web }
}
function Format-Cell($c) {
    if (-not $c) { return "-" }
    "{0:0} MB / {1:0.0}%{2}" -f $c.mb, $c.cpu, $(if ($c.web) { " (not native)" } else { "" })
}
"| wallpaper | 0.1.24 web | 0.2.0 GPU | 0.2.0 CPU |"
"|---|---|---|---|"
$sum = @{ web = @(); gpu = @(); cpu = @() }
foreach ($w in $walls) {
    $cells = foreach ($p in "web", "gpu", "cpu") { $c = Get-Cell $w $p; if ($c -and -not $c.web) { $sum[$p] += $c }; Format-Cell $c }
    "| $w | $($cells -join ' | ') |"
}
$avg = foreach ($p in "web", "gpu", "cpu") {
    if ($sum[$p].Count) { "{0:0} MB / {1:0.0}%" -f ($sum[$p] | Measure-Object mb -Average).Average, ($sum[$p] | Measure-Object cpu -Average).Average } else { "-" }
}
"| **average** | $($avg -join ' | ') |"
""
"Graphics memory (MB, dedicated + shared), average: " + (($("web", "gpu", "cpu") | ForEach-Object { $p = $_; if ($sum[$p].Count) { "{0} {1:0}" -f $p, ($sum[$p] | Measure-Object gpu -Average).Average } }) -join ", ")
