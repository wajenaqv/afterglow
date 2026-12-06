<p align="center"><img src="assets/readme/banner.svg" alt="AfterGlow: living ASCII wallpapers that glow with what's waiting for you" width="100%"></p>

<p align="center">
  <a href="https://github.com/wajenaqv/afterglow/releases/latest"><img alt="latest release" src="https://img.shields.io/github/v/release/wajenaqv/afterglow?style=flat-square&label=release&labelColor=000000&color=33ff99"></a>
  <img alt="macOS and Windows" src="https://img.shields.io/badge/macos%20%7C%20windows-33ff99?style=flat-square&labelColor=000000&label=runs%20on">
  <img alt="Tauri v2" src="https://img.shields.io/badge/tauri%20v2-7dffc0?style=flat-square&labelColor=000000&label=built%20with">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/MIT-4d8f6e?style=flat-square&labelColor=000000&label=license"></a>
</p>

<p align="center">
  <b><a href="https://afterglow.heywajih.com">Website</a></b> ·
  <a href="#-install">Install</a> ·
  <a href="#-what-it-does">What it does</a> ·
  <a href="#-how-it-works">How it works</a> ·
  <a href="#-make-it-yours">Make it yours</a> ·
  <a href="#-build-from-source">Build</a>
</p>

<br>

### Your desktop, quietly aware.

**Something is waiting for you.** Your wallpaper knows.

**AfterGlow** is a live ASCII wallpaper that notices your apps.

- A message arrives → it lights up in that app's colour. *That's the afterglow.*
- It stays lit until you've seen it → rest your cursor on it and it fades.
- You start a game → it pauses.

No popups. No badges. No sounds.<br>
You just ***see*** that something is waiting.

<p align="center">
  <a href="https://afterglow.heywajih.com"><img src="assets/readme/reaction.gif" alt="Five wallpapers, each lit by a waiting app: Claude turns the big jellyfish red, WhatsApp a ring round the planet green, Slack puts a purple light on the water, Gmail a red streak down the drape, Discord turns a chip blue" width="100%"></a>
</p>

## ↓ Install

**macOS** (Apple Silicon and Intel): paste into Terminal

```sh
curl -fsSL https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.sh | sh
```

**Windows**: paste into PowerShell

```powershell
irm https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.ps1 | iex
```

Free, no admin needed. It updates from its own menu: a line there says when a new version is ready. Read [install.sh](install.sh) or [install.ps1](install.ps1) first if you like.

> [!IMPORTANT]
> Quit other live wallpaper apps first, or they cover AfterGlow.

<details>
<summary>Download by hand instead</summary>
<br>

Get the `.dmg` or `.exe` from the [latest release](https://github.com/wajenaqv/afterglow/releases/latest). AfterGlow is a hobby project without paid signing, so both show a warning: on macOS use **System Settings → Privacy & Security → Open Anyway** (maybe twice), on Windows **More info → Run anyway**.

</details>

## ✦ What it does

| when… | your wallpaper… |
| --- | --- |
| a message arrives | lights up in that app's colour, then fades |
| something is still waiting | can keep a light on until you've seen it |
| your inbox fills up | gets busier, the more that's waiting |
| you were away | replays what you missed when you're back |
| Do Not Disturb is on (Windows) | stays calm, and replays after |
| a game or video goes fullscreen | pauses |
| windows cover it, or you're on battery | pauses |

Each wallpaper reacts in its own way. Every app starts switched off; you choose what AfterGlow listens to in **Settings → apps**.

## ◉ How it works

```text
  your apps                 AfterGlow                   your wallpaper
 ───────────           ──────────────────            ──────────────────
  notifications  ──►    something new          ──►    lights up
  dock badges    ──►    14 waiting             ──►    fills up
  your accounts  ──►    your rules per app     ──►    flashes, or stays calm
  your scripts   ──►    POST 127.0.0.1:47811/signal
```

- **Two signals.** Every app boils down to *something just happened* and *this many are waiting*.
- **Your rules.** For each app: allow or block it, light up or flash, in its own colour or one you pick.
- **Light on your computer.** Drawn on the graphics card, with a CPU version when there isn't one.

## ⚙ Make it yours

<p align="center"><img src="assets/readme/reel.gif" alt="Twenty AfterGlow wallpapers, one after another" width="100%"></p>

- **Wallpapers** with their own palettes and options, and more on the way
- **Rotation**: a different one every 5, 10, 30 or 60 minutes
- **Corners**: rest the cursor in a corner of the desktop for the time, what's waiting, your calendar or what's playing, or to go quiet
- **Stills**: save any wallpaper as a PNG at your screen's size
- **Frame rate** and rendering, to suit your machine
- **OLED care**: an option that lowers the risk of burn-in

<p align="center"><img src="assets/readme/settings.png" alt="AfterGlow Settings, wallpaper: every wallpaper with a live preview, grouped into creatures, nature, abstract, sky, tech and clocks" width="100%"></p>

### More it does

<table>
<tr><td width="50%" valign="top"><img src="assets/readme/tile-edge.gif" alt="A red and a green line of light glow along the bottom edge of the screen" width="100%"><br><b>Edge</b><br>Windows in the way? What's waiting glows along the edge of the screen instead.</td><td width="50%" valign="top"><img src="assets/readme/tile-awake.gif" alt="The jellyfish dim as the screen starts to sleep, then brighten again, marked awake" width="100%"><br><b>Keep awake</b><br>Keeps the computer awake while your apps work: by hand, or while the apps you pick run.</td></tr>
<tr><td width="50%" valign="top"><img src="assets/readme/tile-jobs.gif" alt="A Claude Code session works through a task and finishes" width="100%"><br><b>Jobs</b><br>A build or a coding agent lights up when it's done, failed or needs you.</td><td width="50%" valign="top"><img src="assets/readme/tile-corners.gif" alt="The cursor rests in a corner: a bracket grows, [ quiet ] lights up letter by letter, then says quiet for 1 h" width="100%"><br><b>Corners</b><br>Rest the cursor in a corner: see the time, what's waiting or your calendar, or go quiet. No app to open.</td></tr>
</table>

### Jobs

A build, a render, a coding agent: it lights up green when it's done, red when it failed and amber when it needs you. Connect Claude Code with one click in **Settings → jobs**, or copy the small helper there into your terminal and put `aglow` in front of anything long:

```sh
aglow cargo build
```

While a job runs, AfterGlow can keep the computer awake.

### Send your own signals

A build finished, the laundry's done, the doorbell rang:

```sh
curl -X POST http://127.0.0.1:47811/signal -d '{"source":"build","kind":"new"}'
```

AfterGlow listens on your own computer only, and refuses requests from web pages. [All the options](docs/signals.md).

## ⚿ Private by design

- No server, no account and no telemetry.
- AfterGlow keeps *which app* and *how many*, never what a message says. For jobs: a program's or folder's name and how it ended, never prompts or output.
- It only goes online to look for updates on GitHub once a day (you can switch that off), and for the accounts you connect yourself.
- Sign-in tokens stay in your OS keychain.

Ideas and bugs are welcome in [issues](https://github.com/wajenaqv/afterglow/issues).

## ⌘ Build from source

How it fits together: [docs/architecture.md](docs/architecture.md). Fonts: [third-party notices](public/third-party.txt).

You need [Bun](https://bun.sh), [Rust](https://rustup.rs) (stable) and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system.

```sh
bun install
bun run tauri dev      # run with hot reload
bun run tauri build    # build an installer / app bundle
```

<br>

<p align="center">
  <sub>Wears the colours of <a href="https://heywajih.com">heywajih.com</a> · built with <a href="https://tauri.app">Tauri</a> · <a href="LICENSE">MIT</a></sub>
</p>
