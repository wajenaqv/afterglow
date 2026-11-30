### What's new

- **Less CPU on Windows:** the wallpaper sleeps between frames instead of waking on every screen refresh, so it costs about a third less on fast monitors (on a 360 Hz screen, 360 wake-ups a second fell to about 160).
- **Less memory:** a Settings window left minimised closes itself after a minute; reopen it from the tray.
- **Steam:** a flashing chat window counts once, until you open it, instead of pulsing again and again.
- **Settings opens straight away:** the typing start-up lines are gone.
- **Fixed:** the AG logo in the first-run setup was blurry.
- A smaller log: AfterGlow no longer writes a line for every reaction.

On 0.1.1 or older, run the install line below one more time. After that it updates from its menu.

**[afterglow.heywajih.com](https://afterglow.heywajih.com)** has the install lines with a Copy button.

### Windows

Easiest: paste this into PowerShell. It downloads the installer below, installs AfterGlow for your user only (no admin) and starts it.

```powershell
irm https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.ps1 | iex
```

Or download `AfterGlow_*_x64-setup.exe` below and run it. It isn't code-signed, so Windows shows "Windows protected your PC": click **More info**, then **Run anyway**.

### macOS (Apple Silicon and Intel)

Easiest: paste this into Terminal. It downloads the `.dmg` below, puts AfterGlow in Applications and opens it.

```sh
curl -fsSL https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.sh | sh
```

Or download `AfterGlow_*_universal.dmg` below and drag AfterGlow to Applications. It isn't notarized by Apple, so the first time macOS says it can't check it: open **System Settings → Privacy & Security**, scroll down and click **Open Anyway**.

Want it to react to Dock badges? Switch them on in Settings → apps; macOS will ask for permission.

Quit any other live wallpaper app first, or it will cover AfterGlow.
