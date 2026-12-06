# Forces each way the native walls can fail (native/src/wall.rs `forced`,
# AFTERGLOW_FAIL) in a test copy of AfterGlow and checks, from its log, that
# the app stays up and something is drawn: the walls again (after running) or
# nothing, so the system's own wallpaper shows (after a failure while starting,
# or three in a minute: no web fallback since WS8-1).
# WS2-4 on the 0.2.0 board; part of the app tests (WS10-6).
#
#   powershell -File scripts\windows\native-failures.ps1 -Exe <test copy's afterglow.exe>
#   ... -Cases panic,lost       some cases only
#   ... -NoCpu                   for a wallpaper (or look) with no CPU version:
#                                no usable graphics card then means not drawn.
#                                Every wallpaper has one since WS1, so by default
#                                those cases, and the device lost twice in a
#                                minute, end in CPU drawing
#
# The test copy must be a release build with its own identifier, so it keeps
# its own settings and log and never hands over to your AfterGlow:
#   bun run tauri build --no-bundle --config '{"identifier":"com.wajenaqv.afterglow.nativetest"}'
# then copy src-tauri\target\release\afterglow.exe somewhere and pass it here.
# Its saved wallpaper must be a native one (jellyfish is), with the pause rules
# off (other windows on the desktop would pause it).
# Each copy is ended with Stop-Process and the desktop's picture put back.

param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Identifier = "com.wajenaqv.afterglow.nativetest",
    [int]$Port = 47833,
    [string[]]$Cases = @("none", "adapter", "software-only", "device", "layer", "window", "surface", "panic-start", "panic", "lost", "explorer"),
    [int]$Timeout = 40,
    # the copy's saved wallpaper for this run (put back afterwards)
    [string]$Wallpaper = "",
    # the wallpaper has no native CPU version: adapter, software-only, device and surface end in not drawn
    [switch]$NoCpu
)

$ErrorActionPreference = "Stop"
# The log is always in com.wajenaqv.afterglow, whatever the identifier
# (logfile.rs folder()). Started from the Claude app, APPDATA writes land in its
# package copy of Roaming, and reads from the same shell follow them.
$log = Join-Path $env:APPDATA "$Identifier\afterglow.log"   # each identifier logs in its own folder (logfile.rs)

# What each case must end in, as log lines (regexes) in order
$starting = @("native wall stopped \(.*while starting\)|native wall couldn't start", "not drawn \(drawing off: .*\): the system's wallpaper shows")
$repeats = @("native wall drawing on", "drawing it again", "drawing it again", "3 times in a minute", "not drawn \(drawing off: .*\): the system's wallpaper shows")
$expect = @{
    "none"          = @("drawn natively", "native wall drawing on");
    "adapter"       = $starting;
    "software-only" = $starting;
    "device"        = $starting;
    "layer"         = $starting;
    "window"        = $starting;
    "surface"       = $starting;
    "panic-start"   = @("PANIC in thread afterglow walls") + $starting;
    "panic"         = @("native wall drawing on", "PANIC in thread afterglow walls", "drawing it again") + $repeats[3..4];
    "lost"          = $repeats;
    # Explorer restarting (forced: the walls act as if their windows went): never a failure, drawn again once the desktop is there
    "explorer"      = @("native wall drawing on", "drawing again once the desktop is back", "the desktop is back: drawing the walls again", "drawn natively", "drawing again once the desktop is back");
}
if (-not $NoCpu) {
    $onCpu = @("native wall drawing on the CPU \(")
    foreach ($case in "adapter", "software-only", "device", "surface") { $expect[$case] = $onCpu }
    # the device lost: made again once, lost again, then the CPU draws (WS2-5)
    $expect["lost"] = @("native wall drawing on", "drawing it again", "native wall drawing on", "drawing it again", "native wall drawing on the CPU \(the graphics device was lost twice in a minute\)")
}

# The test copy's own settings (APPDATA as this shell sees it, like the log)
$settings = Join-Path $env:APPDATA "$Identifier\settings.json"
# Rendering on automatic for the run (a GPU chosen by hand never falls back to the CPU), and -Wallpaper
$savedSettings = Get-Content $settings -Raw
$json = $savedSettings | ConvertFrom-Json
$json.renderer = "auto"
if ($Wallpaper) {
    $json.wallpaper = $Wallpaper
}
# no byte-order mark: settings.rs copes with one, but keep the file as the app writes it
[System.IO.File]::WriteAllText($settings, ($json | ConvertTo-Json -Depth 20), (New-Object System.Text.UTF8Encoding $false))

Add-Type -Namespace AfterGlowTest -Name Desk -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern bool SystemParametersInfo(uint action, uint param, System.Text.StringBuilder value, uint flags);
'@
# Put Windows' own wallpaper back over the layer the killed copy drew in
function Restore-Desktop {
    $path = New-Object System.Text.StringBuilder 520
    [void][AfterGlowTest.Desk]::SystemParametersInfo(0x73, 520, $path, 0)   # SPI_GETDESKWALLPAPER
    [void][AfterGlowTest.Desk]::SystemParametersInfo(0x14, 0, $path, 3)     # SPI_SETDESKWALLPAPER, update + broadcast
}

function Get-NewLines([int]$from) {
    if (-not (Test-Path $log)) { return @() }
    $all = @(Get-Content $log)
    if ($all.Count -le $from) { return @() }
    $all[$from..($all.Count - 1)]
}

# Do the patterns appear in order in the lines? Returns how many matched
function Measure-InOrder($lines, $patterns) {
    $i = 0
    foreach ($line in $lines) {
        if ($i -lt $patterns.Count -and $line -match $patterns[$i]) { $i++ }
    }
    $i
}

$results = @()
foreach ($case in $Cases) {
    if (-not $expect.ContainsKey($case)) { throw "unknown case $case" }
    $patterns = $expect[$case]
    $from = if (Test-Path $log) { @(Get-Content $log).Count } else { 0 }
    $env:AFTERGLOW_PORT = "$Port"
    $env:AFTERGLOW_FAIL = if ($case -eq "none") { "" } else { $case }
    $proc = Start-Process -FilePath $Exe -PassThru
    $start = Get-Date
    $matched = 0
    while (((Get-Date) - $start).TotalSeconds -lt $Timeout) {
        Start-Sleep -Milliseconds 500
        $matched = Measure-InOrder (Get-NewLines $from) $patterns
        if ($matched -eq $patterns.Count -or $proc.HasExited) { break }
    }
    # still up a moment later (a panic elsewhere would have ended it)
    Start-Sleep -Seconds 2
    $alive = -not $proc.HasExited
    $lines = Get-NewLines $from
    $ok = $alive -and $matched -eq $patterns.Count
    $results += [pscustomobject]@{
        case    = $case
        ok      = $ok
        alive   = $alive
        matched = "$matched/$($patterns.Count)"
        seconds = [math]::Round(((Get-Date) - $start).TotalSeconds, 1)
        last    = ($lines | Where-Object { $_ -match "native|not drawn|PANIC" } | Select-Object -Last 1)
    }
    if (-not $ok) {
        Write-Host "--- ${case}: log since start ---"
        $lines | Where-Object { $_ -notmatch "^\s+\d+: |^\s+at " } | Select-Object -Last 30 | ForEach-Object { Write-Host $_ }
    }
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
    Start-Sleep -Seconds 1
    Restore-Desktop
}
if ($savedSettings) { [System.IO.File]::WriteAllText($settings, $savedSettings, (New-Object System.Text.UTF8Encoding $false)) }
Remove-Item Env:AFTERGLOW_FAIL, Env:AFTERGLOW_PORT -ErrorAction SilentlyContinue

$results | Format-Table -AutoSize case, ok, alive, matched, seconds, last
if ($results | Where-Object { -not $_.ok }) { exit 1 }
