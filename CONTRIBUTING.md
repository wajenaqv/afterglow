# Contributing to AfterGlow

Thanks for wanting to help ✨ AfterGlow is a hobby project, so replies can take a few days.

- **Found a bug?** Open an [issue](https://github.com/wajenaqv/afterglow/issues) with your system (Windows or macOS, and its version), what you expected and what happened. **Settings → general → copy details** and **open the log** help.
- **Have an idea?** Open an issue first, before writing a lot of code, so we can agree on it.
- **Made a wallpaper?** Wonderful. Read on.

## Getting set up

You need [Bun](https://bun.sh), [Rust](https://rustup.rs) (stable) and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system.

```sh
bun install
bun run dev            # the wallpapers and Settings in your browser, at localhost:5173
bun run tauri dev      # the whole app
```

You can build a wallpaper with `bun run dev` alone: open `http://localhost:5173/wallpapers/<id>.html`. How the app fits together: [docs/architecture.md](docs/architecture.md).

## Adding a wallpaper

> [!NOTE]
> AfterGlow 0.2.0 moves the wallpapers to a native renderer. You only need to write the web version described here: once your wallpaper is merged, it gets ported to native for you.

### What makes an AfterGlow wallpaper

- **Calm.** It sits behind someone's work all day. One subject on black, few colours, slow motion. If it catches your eye while you're reading, it's too busy.
- **Made of characters.** Glowing text on a grid, in JetBrains Mono with ligatures off. Light fades into scattered specks, not hard outlines.
- **Beautiful as a still.** It looks complete with no cursor and no messages. Hover effects are small extras, at most one.
- **Kind to the icons** (a suggestion, not a rule). If the scene sits to one side, leaving the left fifth of the screen quiet helps desktop icons stay readable.

### What it has to do

- **Two renderers that look the same:** WebGL2 for the graphics card, canvas 2D as the fallback. Settings picks one (`?render=gpu|cpu`). Compare them on `tools/compare.html` before you open a pull request. If your idea really only works one way (thin continuous lines, for example), say why in the pull request.
- **Stop drawing while paused.** Use `isPaused` / `whenResumed` from `src/wallpapers/common.js`.
- **Take `?fps`** and keep even frame pacing (the shared renderers do this for you).
- **Respect `prefers-reduced-motion`.**
- **React to apps** (see below).

### Reactions

A wallpaper hears these through `onReaction` in `common.js`, or `trackApps` in `waiting.js`, which keeps waiting apps in their places for you:

| reaction | what it should look like |
| --- | --- |
| a message (`pulse`) | a gentle brightening in the app's colour that fades. Not a flash bang, popup or text. |
| an app waiting (`lanterns`) | something in the scene stays lit in the app's colour until the cursor rests on it for 0.8 s, then it lets go. |
| `flash` | everything brightens for a moment. |

Opened in a browser, every wallpaper takes test keys: **L** lights another app's waiting light, **K** turns them all off, **P** and **G** send a message, **F** flashes. Check that resting your cursor on a waiting light really clears it.

### Where it goes

1. `src/wallpapers/<id>.js`: the wallpaper. Start from one close to yours: `ink.js` and `planet.js` (on `sheen.js`) are short and readable.
2. `wallpapers/<id>.html`: its page (copy `wallpapers/ink.html`).
3. `vite.config.js`: add the page to the inputs.
4. `src/wallpapers/catalog.js`: an entry in the list (id, name, a one-line `about`, `tag`, options, `reacts`) and one in `DETAILS` (what it is and how it reacts, in plain words).
5. `src-tauri/src/settings.rs`: the id and name in `WALLPAPERS`, in the same place in the order.
6. Palettes go in `src/wallpapers/palettes.js`. Offer the brand green (`?tint=green`) as one of them.

## Pull requests

- One wallpaper or one fix per pull request.
- Add a short screen recording or a still: what it looks like at rest, with a message and with a waiting app.
- Say what you checked: GPU and CPU side by side, the test keys, hover to clear, a portrait screen if you have one.
- Code: plain and readable, with a comment at the top of each new file saying what it is. Colours come from palettes or the tokens in `src/brand.css`, never hard-coded in the app's own windows.
- Your own work only. Reading another project for ideas is fine; copying its code or art isn't, unless its licence allows it and you say so.

By opening a pull request you agree that your work is released under the [MIT licence](LICENSE), like the rest of AfterGlow.
