# The way back from 0.2.0 to 0.1.24 (WS9-4), in test copies: a 0.1.24
# user's settings go through 0.2.0, back to 0.1.24 and forward again, and
# every choice must survive each step. Checked through the settings file and
# the log; no screenshots.
#
#   powershell -File scripts\windows\way-back.ps1 -New <0.2.0 afterglow.exe> -Old <0.1.24 afterglow.exe>
#
# Both copies are release builds with the SAME test identifier, so they share
# one settings file the way an installed 0.2.0 and a reinstalled 0.1.24 do:
#   bun run tauri build --no-bundle --config '{"identifier":"com.wajenaqv.afterglow.backtest"}'
# (0.1.24: the same, in a checkout of the v0.1.24 tag). Copy each afterglow.exe aside.

param(
    [Parameter(Mandatory = $true)][string]$New,
    [Parameter(Mandatory = $true)][string]$Old,
    [string]$Identifier = "com.wajenaqv.afterglow.backtest",
    [int]$Port = 47861
)

$ErrorActionPreference = "Stop"
$repo = Resolve-Path (Join-Path $PSScriptRoot "..\..")
# 0.1.24 always logs in the main folder; 0.2.0 in the identifier's own (logfile.rs)
$oldLog = Join-Path $env:APPDATA "com.wajenaqv.afterglow\afterglow.log"
$newLog = Join-Path $env:APPDATA "$Identifier\afterglow.log"
$dir = Join-Path $env:APPDATA $Identifier
$settings = Join-Path $dir "settings.json"
$work = Join-Path $env:TEMP "afterglow-way-back"
New-Item -ItemType Directory -Force $dir, $work | Out-Null

Add-Type -Namespace AfterGlowBack -Name Desk -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern bool SystemParametersInfo(uint action, uint param, System.Text.StringBuilder value, uint flags);
'@
function Restore-Desktop {
    $path = New-Object System.Text.StringBuilder 520
    [void][AfterGlowBack.Desk]::SystemParametersInfo(0x73, 520, $path, 0)
    [void][AfterGlowBack.Desk]::SystemParametersInfo(0x14, 0, $path, 3)
}

# Runs one copy: start, wait, choose a wallpaper over the endpoint (which
# saves the settings), stop. Returns the log lines it wrote.
function Invoke-Copy($exe, $wallpaper, $name) {
    $log = if ($exe -eq $Old) { $oldLog } else { $newLog }
    $from = if (Test-Path $log) { (Get-Content $log).Count } else { 0 }
    $env:AFTERGLOW_PORT = "$Port"
    $p = Start-Process -FilePath $exe -PassThru
    try {
        Start-Sleep -Seconds 10
        $body = @{ do = "wallpaper"; id = $wallpaper } | ConvertTo-Json
        Invoke-RestMethod -Method Post -Uri "http://127.0.0.1:$Port/command" -Body $body -ContentType "application/json" | Out-Null
        Start-Sleep -Seconds 4
    }
    finally {
        Stop-Process -Id $p.Id -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 800
        Restore-Desktop
    }
    Copy-Item $settings (Join-Path $work "$name.json") -Force
    if (Test-Path $log) { Get-Content $log | Select-Object -Skip $from }
}

# Every value in a and b, by path, that differs (bun: a deep comparison)
function Compare-Settings($a, $b, $ignore) {
    $script = @'
const fs = require("fs");
const [a, b, ignore] = process.argv.slice(2);
const flat = (v, p = "", out = {}) => {
  if (v && typeof v === "object" && !Array.isArray(v)) for (const k of Object.keys(v)) flat(v[k], p ? p + "." + k : k, out);
  else out[p] = JSON.stringify(v);
  return out;
};
const read = (f) => flat(JSON.parse(fs.readFileSync(f, "utf8").replace(/^﻿/, "")));
const [x, y] = [read(a), read(b)];
const skip = new Set((ignore || "").split(",").filter(Boolean));
for (const k of new Set([...Object.keys(x), ...Object.keys(y)])) if (!skip.has(k) && x[k] !== y[k]) console.log(`  ${k}: ${x[k] ?? "(none)"} -> ${y[k] ?? "(none)"}`);
'@
    $js = Join-Path $work "compare.cjs"
    Set-Content -Path $js -Value $script -Encoding utf8
    bun $js $a $b $ignore
}

$ok = $true
function Check($what, $lines, $diff) {
    $bad = @($lines | Select-String "couldn't be read|unreadable|PANIC")
    if ($bad.Count -or $diff) {
        $script:ok = $false
        "FAIL $what"
        $bad | ForEach-Object { "  log: $_" }
        $diff
    }
    else { "ok   $what" }
}

# 0. a 0.1.24 user's settings
Copy-Item (Join-Path $repo "src-tauri\tests\fixtures\settings-0.1.24.json") $settings -Force
Copy-Item $settings (Join-Path $work "0-start.json") -Force

# 1. 0.1.24 itself first: what it saves from its own file is the baseline
$lines = Invoke-Copy $Old "satin" "1-old"
Check "0.1.24 reads and saves its own file" $lines $null
"     what 0.1.24 filled in or tidied (not a failure):"
Compare-Settings (Join-Path $work "0-start.json") (Join-Path $work "1-old.json") ""

# 2. the update: 0.2.0 reads it; only the wallpaper chosen changes
$lines = Invoke-Copy $New "pond" "2-new"
Check "0.2.0 keeps every 0.1.24 choice" $lines (Compare-Settings (Join-Path $work "1-old.json") (Join-Path $work "2-new.json") "wallpaper")

# 3. the way back: 0.1.24 reads what 0.2.0 saved
$lines = Invoke-Copy $Old "satin" "3-back"
Check "0.1.24 reads 0.2.0's file and keeps every choice" $lines (Compare-Settings (Join-Path $work "2-new.json") (Join-Path $work "3-back.json") "wallpaper")
Check "back where it started" @() (Compare-Settings (Join-Path $work "1-old.json") (Join-Path $work "3-back.json") "")

# 4. and forward again
$lines = Invoke-Copy $New "satin" "4-again"
Check "0.2.0 again, nothing lost" $lines (Compare-Settings (Join-Path $work "3-back.json") (Join-Path $work "4-again.json") "")

"settings at each step: $work"
if ($ok) { "PASS" } else { "FAIL"; exit 1 }
