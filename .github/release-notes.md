### What's new

- **Corners:** each corner of your desktop holds one thing: the clock, what's playing, a list of everything waiting, or an action you set off by resting the cursor there (quiet, mark all seen, pause, next wallpaper, keep awake). A light grows in the corner while you rest and flashes when it fires; quiet, pause and keep awake leave a small mark while they're on. Set them up on one page in Settings, with your wallpaper as the preview. Optionally only while you hold Ctrl (Control on a Mac), and one switch turns them all off without losing your layout.
- **Quiet:** AfterGlow's own do not disturb. Just the wallpaper: no lanterns, pulses or edge light, for 30 minutes, an hour, two, or until you end it. Separate from your system's Do Not Disturb.
- **Edge, jobs only:** let the edge light up for long work only, and keep messages on the wallpaper.
- **Echo:** a new message's light can swell a few more times, and once more when you come back to the desktop (Settings → apps, off by default).
- **A cleaner Settings:** every feature page starts with what it's doing and one on/off switch; the same kind of choice looks the same everywhere; the app icon's AG in the sidebar.
- **Black hole:** trails is the default view, and a waiting app fades where it is once you've seen it.
- **Fixed:** on a Mac with a second screen at a different scale, the clock, now playing, corners and edge didn't react to the cursor there.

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
