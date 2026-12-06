# The native edge strips (WS6) in a test copy of AfterGlow: three apps start
# waiting, and the script checks from the log and the windows themselves that
# native strips are made (no webview for them), what they cost, and the cursor
# rule: a cursor already parked where a light appears doesn't mark it seen,
# one that comes to rest on it does. Moves the real cursor (SetCursorPos); no
# screenshots. The strips only show on monitors that app windows cover.
#
#   powershell -File scripts\windows\edge-native.ps1 -Exe <test copy's afterglow.exe> [-Look thread] [-Side bottom]
#
# The test copy: a release build with its own identifier, as for
# native-failures.ps1:
#   bun run tauri build --no-bundle --config '{"identifier":"com.wajenaqv.afterglow.edgetest"}'
# Its settings start from the nativetest copy's when it has none.

param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Identifier = "com.wajenaqv.afterglow.edgetest",
    [int]$Port = 47851,
    [string]$Look = "thread",
    [string]$Side = "bottom",
    [int]$Seconds = 20
)

$ErrorActionPreference = "Stop"
$log = Join-Path $env:APPDATA "$Identifier\afterglow.log"   # each identifier logs in its own folder (logfile.rs)
$dir = Join-Path $env:APPDATA $Identifier
$settings = Join-Path $dir "settings.json"
if (-not (Test-Path $settings)) {
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item (Join-Path $env:APPDATA "com.wajenaqv.afterglow.nativetest\settings.json") $settings
}
$json = Get-Content $settings -Raw | ConvertFrom-Json
$edge = [pscustomobject]@{ on = $true; look = $Look; side = $Side; strength = "soft"; show = "all"; tray = $false }
$json | Add-Member -Force -NotePropertyName edge -NotePropertyValue $edge
foreach ($k in "pause_fullscreen", "pause_on_battery", "pause_covered", "quiet_dnd") { $json | Add-Member -Force -NotePropertyName $k -NotePropertyValue $false }
[System.IO.File]::WriteAllText($settings, ($json | ConvertTo-Json -Depth 20), (New-Object System.Text.UTF8Encoding $false))

Add-Type -Namespace AfterGlowEdge -Name Win -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfo(uint action, uint param, System.Text.StringBuilder value, uint flags);
public delegate bool EnumProc(System.IntPtr h, System.IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, System.IntPtr l);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(System.IntPtr h, System.Text.StringBuilder s, int n);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr h, out uint pid);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr h);
[DllImport("user32.dll")] public static extern int GetWindowLong(System.IntPtr h, int i);
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
[DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr h, out RECT r);
public static System.Collections.Generic.List<string> Strips(uint pid) {
    var found = new System.Collections.Generic.List<string>();
    EnumWindows((h, l) => {
        uint p; GetWindowThreadProcessId(h, out p);
        var c = new System.Text.StringBuilder(64); GetClassName(h, c, 64);
        if (p == pid && c.ToString() == "AfterGlowEdge") {
            RECT r; GetWindowRect(h, out r);
            found.Add(string.Format("{0},{1},{2},{3},{4},{5:X}", r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top, IsWindowVisible(h), GetWindowLong(h, -20)));
        }
        return true;
    }, System.IntPtr.Zero);
    return found;
}
'@
function Restore-Desktop {
    $path = New-Object System.Text.StringBuilder 520
    [void][AfterGlowEdge.Win]::SystemParametersInfo(0x73, 520, $path, 0)
    [void][AfterGlowEdge.Win]::SystemParametersInfo(0x14, 0, $path, 3)
}
$from = if (Test-Path $log) { (Get-Content $log).Count } else { 0 }
function New-Lines { if (Test-Path $log) { Get-Content $log | Select-Object -Skip $from } }
function Webviews($id) { @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match [regex]::Escape($Identifier) }).Count }
function Signal($source, $colour) {
    $body = @{ source = $source; kind = "new"; colour = $colour } | ConvertTo-Json
    Invoke-RestMethod -Method Post -Uri "http://127.0.0.1:$Port/signal" -Body $body -ContentType "application/json" | Out-Null
}
function Private($p) { [math]::Round((Get-Process -Id $p.Id).PrivateMemorySize64 / 1MB, 1) }
function Cpu($p) { (Get-Process -Id $p.Id).TotalProcessorTime.TotalSeconds }

$env:AFTERGLOW_PORT = "$Port"
$p = Start-Process -FilePath $Exe -PassThru
$ok = $true
try {
    Start-Sleep -Seconds 8
    $before = Private $p
    "running: pid $($p.Id), private $before MB, webviews $(Webviews)"

    # 1. a cursor parked where the first light will appear (the middle of the
    # first covered monitor's strip): no strips yet, so park it on a guess and
    # fix it once the strip is there
    Signal "edgetest-a" "#25d366"
    Start-Sleep -Seconds 3
    $strips = [AfterGlowEdge.Win]::Strips([uint32]$p.Id)
    if ($strips.Count -eq 0) {
        "no strip windows: is any monitor covered by app windows? log:"
        New-Lines | Select-String "edge" | ForEach-Object { "  $_" }
        $ok = $false
        return
    }
    "strips (x,y,w,h,visible,exstyle): $($strips -join ' | ')"
    $s = $strips[0].Split(",") | Select-Object -First 4 | ForEach-Object { [int]$_ }
    # where light a sits: the middle of the edge (its home 0.5, a few px of wander)
    $spot = switch ($Side) {
        "top" { @(($s[0] + [int]($s[2] / 2)), ($s[1] + 4)) }
        "left" { @(($s[0] + 4), ($s[1] + [int]($s[3] / 2))) }
        "right" { @(($s[0] + $s[2] - 4), ($s[1] + [int]($s[3] / 2))) }
        default { @(($s[0] + [int]($s[2] / 2)), ($s[1] + $s[3] - 4)) }
    }
    # dismiss a, park on its spot, then let a come back
    [void][AfterGlowEdge.Win]::SetCursorPos($spot[0] - 400, $spot[1] - 300)
    Start-Sleep -Milliseconds 300
    [void][AfterGlowEdge.Win]::SetCursorPos($spot[0], $spot[1])
    Start-Sleep -Seconds 2
    $seenFirst = @(New-Lines | Select-String "lantern edgetest-a seen").Count -gt 0
    "rested on light a for 2 s: seen = $seenFirst (expected True)"
    if (-not $seenFirst) { $ok = $false }

    # 2. parked: the cursor stays on the spot while a comes back
    Signal "edgetest-a" "#25d366"
    Signal "edgetest-b" "#e01e5a"
    Signal "edgetest-c" "#4285f4"
    Start-Sleep -Seconds 3
    $seenParked = @(New-Lines | Select-String "lantern edgetest-a seen").Count
    "cursor parked there as a came back, 3 s: seen lines = $seenParked (expected 1, the first)"
    if ($seenParked -ne 1) { $ok = $false }

    # 3. memory and CPU with three lights showing
    $cpu0 = Cpu $p
    Start-Sleep -Seconds $Seconds
    $cpu1 = Cpu $p
    $after = Private $p
    "three lights, $Seconds s: private $after MB (before the strips $before), CPU $([math]::Round(($cpu1 - $cpu0) / $Seconds * 100, 2))% of a core (whole app), webviews $(Webviews)"
    if ((Webviews) -ne 0) { "a webview exists: the edge or something else made one"; $ok = $false }

    # 4. moved off and back on: seen
    [void][AfterGlowEdge.Win]::SetCursorPos($spot[0] - 400, $spot[1] - 300)
    Start-Sleep -Milliseconds 300
    [void][AfterGlowEdge.Win]::SetCursorPos($spot[0], $spot[1])
    Start-Sleep -Seconds 2
    $seenAgain = @(New-Lines | Select-String "lantern edgetest-a seen").Count
    "moved off and back on, 2 s: seen lines = $seenAgain (expected 2)"
    if ($seenAgain -ne 2) { $ok = $false }
    [void][AfterGlowEdge.Win]::SetCursorPos($spot[0] - 400, $spot[1] - 300)

    "log:"
    New-Lines | Select-String "edge|lantern|PANIC|error" | ForEach-Object { "  $_" }
}
finally {
    Stop-Process -Id $p.Id -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
    Restore-Desktop
}
if ($ok) { "PASS" } else { "FAIL"; exit 1 }
