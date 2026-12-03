### What's new

- **Corners in the wallpaper's colours:** the hover corners (the waiting list, the actions, the calendar) now take the colours of the wallpaper that's showing, with a soft dark haze behind the text so they stay readable, like the now playing card. Prefer the old look? Settings → corners → for every corner: white or green, one colour or a fade, how strong the haze is, and how bright the unlit text is.
- **Satin in emerald:** satin now has its own colour, deep green with a jade sheen, so it no longer looks like marble. Wine is still in its palettes, and marble gets emerald as a choice.
- **Updates line:** Settings → general no longer shows an empty updates line before the first check; it says it hasn't checked yet, or that looking for updates is off.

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
