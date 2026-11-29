### What's new

- **Calendar corner:** put your next meetings in a corner: today, the next two days or the next five, with a countdown to the next one. Optionally a mark in the corner from 15 minutes before, or a pulse when it starts, and "busy" in place of the titles. Reads your Google or Outlook calendar through the account you sign in with in Settings → apps. Signed in before? Sign in again once, so AfterGlow may read your calendar.
- **First-run setup:** a new install opens a short setup: pick a wallpaper, switch on your apps, set up the corners. Settings → general runs it again.
- **Less memory:** when windows have covered the desktop for 5 minutes, the wallpaper closes and gives all its memory back, and opens again as soon as the desktop shows (it starts from black). A monitor that's hidden while another still shows gives back its share too.
- **Lighter techy wallpapers:** radar, silicon, impossible and the circuit board use 30-70 MB less while showing.
- **Corners always answer:** a rest in a corner always says what happened ("nothing to mark as seen", "only one wallpaper in the rotation", or why something couldn't be done), and corners work while paused, as long as the desktop shows.
- **Wallpaper order:** silk, currents and magnet come right after the clock; black hole is last.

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
