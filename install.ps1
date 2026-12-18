# AfterGlow for Windows: installs (or updates) the latest release.
#
#   irm https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.ps1 | iex
#
# What it does: downloads the latest release's installer
# (AfterGlow_<version>_x64-setup.exe), runs it silently for your user only
# (no admin), and starts AfterGlow. Nothing else.
#
# The download goes through AfterGlow's own address, which counts it (version
# and "windows", nothing else: counter/ in this repository) and passes it on
# to the file on GitHub. If that address doesn't answer, GitHub is asked
# directly.
#
# Why a script: AfterGlow is a hobby project and its installer isn't
# code-signed, so an installer downloaded in a browser gets the "Windows
# protected your PC" warning. A file downloaded by PowerShell isn't marked as
# coming from the internet, so it just runs. (Same idea as install.sh on macOS.)

& {
  $ErrorActionPreference = "Stop"
  $ProgressPreference = "SilentlyContinue"   # Windows PowerShell downloads crawl with the progress bar
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

  $repo = "wajenaqv/afterglow"

  $setup = Join-Path $env:TEMP "AfterGlow-setup.exe"
  $agent = @{ "User-Agent" = "afterglow-installer" }
  Write-Host "Downloading the latest AfterGlow..."
  try {
    Invoke-WebRequest "https://afterglow-updates.heywajih.com/get/windows" -OutFile $setup -UseBasicParsing -Headers $agent
  } catch {
    # AfterGlow's address didn't answer: ask GitHub which file is the latest
    $release = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest" -Headers $agent
    $asset = $release.assets | Where-Object { $_.name -like "AfterGlow_*_x64-setup.exe" } | Select-Object -First 1
    if (-not $asset) { throw "Couldn't find a Windows installer on https://github.com/$repo/releases/latest" }
    Invoke-WebRequest $asset.browser_download_url -OutFile $setup -UseBasicParsing -Headers $agent
  }

  # Updating: stop the running copy so its files can be replaced. The new one
  # puts the wallpaper back behind the icons as soon as it starts.
  $running = Get-Process afterglow -ErrorAction SilentlyContinue
  if ($running) {
    Write-Host "Closing the running AfterGlow..."
    $running | Stop-Process -Force
    Start-Sleep -Seconds 1
  }

  Write-Host "Installing (for your user, no admin)..."
  $p = Start-Process $setup -ArgumentList "/S" -Wait -PassThru
  Remove-Item $setup -ErrorAction SilentlyContinue
  if ($p.ExitCode -ne 0) { throw "The installer stopped with code $($p.ExitCode)." }

  $exe = Join-Path $env:LOCALAPPDATA "AfterGlow\afterglow.exe"
  if (-not (Test-Path $exe)) { throw "Installed, but $exe isn't there." }
  Write-Host "Starting AfterGlow (it lives in the tray, by the clock)."
  Start-Process $exe
  Write-Host ""
  Write-Host "Done. Quit any other live wallpaper app or it will cover AfterGlow."
}
