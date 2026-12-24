### New in 0.3.9

- **A new wallpaper, words:** type your own text and see it written in the dark, with a candle drifting over it. Ten fonts, from big ASCII letters to blackletter, and six palettes. Waiting apps light the first letters of your lines. What you type stays on your computer. Settings → wallpaper → words.

### New in 0.3.8

- **Five new wallpapers**, each in its natural colours, cool, warm, grey or AfterGlow green:
  - **Murmuration:** a great flock of starlings at dusk, folding and stretching as one over a low line of trees.
  - **Caustics:** sunlight on the floor of a pool, gathered by the waves into a slow net of bright lines. It has a pool palette too.
  - **Galaxy:** a spiral galaxy of glowing specks, tilted and slowly turning.
  - **Star:** the burning curve of a star seen up close, with fine arches rising from its edge now and then.
  - **Manta:** a glowing manta ray gliding through dark water, its wings beating slowly.
- **A light that stays on now always means something is waiting for you.**
  - **A finished job glows green once** and stays in the waiting list, instead of leaving a green light on your wallpaper. A job that needs you (amber) or failed (red) stays lit until you've seen it.
  - **One light for one event.** When a coding agent's job and the agent's own notification say the same thing within a few seconds, only the job shows.
  - **Opening the app counts as seeing it.** Bring an app, or a job's window, to the front and its light goes out (if several jobs in one window are waiting for you, theirs stay lit). Resting the cursor on the light still works.
  - Apps without a colour of their own are soft white now, so green only means done.
- **Windows: your own lock screen and desktop picture come back** when an installer or signing out closes AfterGlow, as they already did when you quit it.
- Settings:
  - The arrows beside a choice stay under your mouse while you click through, instead of moving with the length of each name.
  - Unticking "as lights" on the screensaver page fades the lights out of the preview for good. They used to come back as solid white.
- The cat is now listed after paw prints.

### New in 0.3.7

- **Three new wallpapers:**
  - **Fluted glass:** soft bands of light drifting behind ribbed glass, every rib bending them into a long leaning blade, white-hot down its middle. Palettes: blue, gold & silver, cool, warm, grey and AfterGlow green.
  - **Rings:** four glowing rings in a row, with a band of light passing slowly over them. Red or white.
  - **Tail light:** a car's rear light at night, mirrored in a wet road. A message runs along it like a turn signal.
- **A new cat, Mia:** cream light on top, wine red at her paws, amber eyes. Settings → wallpaper → cat → palette → Mia. And Mishka now wears a faint golden halo.
- **Held still, and why.** With Windows' Animation effects off (on a Mac, Reduce motion), AfterGlow holds every wallpaper on one picture, which looked just like a wallpaper stuck on pause. Settings → performance now says "Held still by the system", and where to turn motion back on.
- **Windows:**
  - **A wallpaper that kept pausing with nothing open now keeps moving.** Overlays nobody can see (NVIDIA's, for one) counted as windows covering the screen, or as an app in full screen.
  - **The screensaver is no longer held back by "the microphone or camera is in use" when nothing is.** An app that crashed or updated itself in the middle of a call left Windows' record saying it was still using them.
- Trying the screensaver no longer makes Copy details say the wallpaper isn't drawing.

### New in 0.3.6

- **Smoother on two different screens.** With monitors running at different refresh rates (say 60 Hz beside 144 Hz), the second one's wallpaper moved in uneven steps, because every frame was timed to the main screen. Each monitor is now timed to its own screen.
- **Shimmer has a red palette.** Deep red water with ruby glints: Settings → wallpaper → shimmer → palette → red.
- The cat now sits just above constellation in the wallpaper list.

### New in 0.3.5

A round of polish.

- **The dashboard's still is no longer empty.** With the dashboard showing, the picture AfterGlow sets as your desktop was drawn before any readings had come in, so it was a dashboard of dashes and "no data". It is now drawn a minute in, with its gauges and charts filled.
- **Problem reports, only if you send them.** If AfterGlow hits a problem it keeps a short report on your computer. Settings → general shows it word for word, and it leaves only if you click send.
- Looking for updates now goes through AfterGlow's own address, which counts checks and downloads by version and system, with no id and no IP address kept. "Look for updates" switches it off as before. [Everything AfterGlow sends](https://github.com/wajenaqv/afterglow/blob/main/docs/what-afterglow-sends.md).

### New in 0.3.4

- **Keep awake no longer stops the screensaver.** Keeping the screen on used to hold the screensaver back too. Now the screensaver still starts; untick "the screensaver still starts" in Settings → awake if you'd rather it didn't, and Settings says so in amber.
- **Mac:**
  - **The hover corners stay while you rest the cursor in them**, as on Windows. macOS slips a small window under a resting pointer, which made them go away after a moment.
  - **The screensaver starts over an app in full screen**, since full screen is how many people work on a Mac. A game in full screen, or a video playing, still holds it back. Settings → screensaver → you step away → "full screen" turns it off.
  - **The edge light can show over apps in full screen too** (Settings → edge, off as before). It then sits right at the screen's edge, where the menu bar and Dock aren't, and still keeps off a game or a playing video. A browser in full screen now counts as full screen. The desk pet follows the same choice.
  - **The wallpapers keep moving while AfterGlow's menu is open.** They used to freeze until a moment after it closed.
- Settings: the welcome page's `[ ]` boxes no longer split over two lines, and the screensaver page's choices line up.

### New in 0.3.3

- **The desk pet steps out on a Mac too.** When a job needs you, fails or finishes while windows hide the desktop, the pet steps out above them, as it does on Windows, and never takes your keyboard. Click it and the job's app comes forward. Settings → jobs offers edge glow, desk pet or both on a Mac now. Swipe to an app's full screen and the pet goes at once.
- The waiting list and the pet's bubble say a job's state once ("tests failed", not "tests: failed failed").
- **Desk pets stand still between moods.** The duck's head jumped one character sideways when a job finished, and two of the blob's frames were a character off. They now line up in every mood.

### Fixed in 0.3.1

- **The lock screen could stop answering** if a job finished (or needed you) while the PC was locked: the desk pet stepped out on top of Windows' lock screen and took your clicks and keys, so typing your password only made Windows' error sound. The pet and the edge light now stay off the lock screen and out of the screensaver's way.
- AfterGlow no longer changes the wallpaper or the lock screen's picture while the PC is locked; it waits until you're back in.
- **A new wallpaper, event horizon:** a black hole close up, its disk drawn as streaks and clouds of light round a clean round shadow. It takes over from the black hole wallpaper, which is retired: if you had black hole showing, starred, in rotation or in your screensaver, event horizon is there instead.

### New in 0.3.0

- **Screensavers.** Step away and your wallpaper fills every monitor, with a big clock in the middle and your waiting apps still lit, so you can see from across the room whether something needs you. A key, a click or a move brings the desktop back. Switch it on in Settings → screensaver (it's off until you do).
  - **See it before it happens.** Settings → screensaver shows your own screens through the four moments of a screensaver: you step away, the screensaver, the screens off, you're back. Pick a moment to see it and change it.
  - **Any wallpaper, any clock.** The same wallpaper as your desktop, another one with its own palette and options, or several taking turns; every clock style, size and colour. Drag the clock and the names of what's waiting to where you want them.
  - **Your password, when you want it.** Every time, only if you've been away for more than 1, 5, 15 or 30 minutes, or never.
  - **Screens off** after 10 minutes to 2 hours of screensaver, or never. A video, a call or a fullscreen game holds the screensaver back. If your computer turns its screens off before the screensaver would start, Settings says so, with a link to where that's set.
  - **OLED care.** The clock and the names of what's waiting drift slowly around where you put them, so no pixel stays lit for hours. It starts on if you already use OLED care for your wallpaper.
  - **On Windows**, AfterGlow is Windows' own screensaver while this is on: Windows starts it and ends it, and it runs even when AfterGlow doesn't (then without your waiting apps). Turning it off, or uninstalling, puts back the screensaver you had. If it ever fails to draw twice in a row, it switches itself off and puts yours back. If your company sets the screensaver on the PC, AfterGlow uses its own timer instead and theirs still comes after.
  - **On a Mac**, AfterGlow is the screensaver: it keeps its own time and locks the Mac when it ends. If Apple's screensaver is set to start sooner, Settings tells you, and AfterGlow steps aside when Apple's starts.
- **Favourites are a `<3` now** on the wallpaper cards, instead of a star. In the tray menu they're just their names.
- **The waiting list puts jobs that need you first**, then failed ones, so they're never among the ones cut off by "and 3 more".
- **Windows:** if AfterGlow starts before the desktop is ready (early at sign-in, or while Explorer restarts), it now waits for it and draws, instead of showing no wallpaper until it was restarted.
- **Mac:**
  - Mission Control shows AfterGlow's picture on every desktop, not only the one you're on.
  - Less memory: pictures AfterGlow has finished with, and closed wallpaper windows, are given back (about 100 MB less after a few wallpaper changes on an M5).
  - The edge light no longer hangs in mid air for a moment after you swipe to an app's full screen.
  - Opening AfterGlow again while it's running opens its Settings.

### If this version doesn't suit your PC

0.2.7 stays downloadable and reads the same settings, so going back loses nothing.

1. If you use the screensaver, switch it off first in Settings → screensaver (0.2.7 has none, and this puts back your old one). Then quit AfterGlow from its tray icon (on a Mac, its menu bar icon).
2. Download `AfterGlow_0.2.7_x64-setup.exe` (Mac: `AfterGlow_0.2.7_universal.dmg`) from the [0.2.7 release](https://github.com/wajenaqv/afterglow/releases/tag/v0.2.7) and run it over 0.3.8. If it offers to uninstall the newer version first, that's fine: leave "delete the application data" unticked.
3. Start AfterGlow. Your wallpaper, its options, apps, corners, clock and edge light are as you left them.
4. 0.2.7 will offer 0.3.8 again in the tray; nothing installs until you click it. To stop it asking, untick Settings → general → updates → "look for updates".

On a Mac, if the hover corners or the clock stop hearing the cursor after going back, allow AfterGlow again in System Settings → Privacy & Security → Accessibility (remove the old entry and add it again).

**[afterglow.heywajih.com](https://afterglow.heywajih.com)** has the install lines with a Copy button.

### Windows

Easiest: paste this into PowerShell. It downloads the installer below, installs AfterGlow for your user only (no admin) and starts it.

```powershell
irm https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.ps1 | iex
```

Or download `AfterGlow_*_x64-setup.exe` below and run it. It isn't code-signed, so Windows shows "Windows protected your PC": click **More info**, then **Run anyway**. Windows may show this again even if you've let AfterGlow through before. Updating from inside AfterGlow doesn't ask.

### macOS (Apple Silicon and Intel)

Easiest: paste this into Terminal. It downloads the `.dmg` below, puts AfterGlow in Applications and opens it.

```sh
curl -fsSL https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.sh | sh
```

Or download `AfterGlow_*_universal.dmg` below and drag AfterGlow to Applications. It isn't notarized by Apple, so the first time macOS says it can't check it: open **System Settings → Privacy & Security**, scroll down and click **Open Anyway**.

Want it to react to Dock badges? Switch them on in Settings → apps; macOS will ask for permission.

Quit any other live wallpaper app first, or it will cover AfterGlow.
