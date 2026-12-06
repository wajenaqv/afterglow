# Milestone D: Settings and the edge light without web wallpapers

Settings' wallpaper previews, the corners page, the clock tiles and the edge
light are drawn natively; no web wallpaper is loaded anywhere.

## Gate: automatic

Everything in milestones A to C's gates, and:

- [ ] Layer 4 for previews and stills: the stills Settings saves are drawn natively and compared with the references (picture tests extended for previews, WS5)
- [ ] Layer 6: the app tests open Settings and switch wallpapers from it with no web wallpaper process started (WebView2 renderers counted by perf-suite.ps1's process count)
- [ ] Layer 7: Settings open costs no more memory than 0.1.24's

## Checklist: by eye

- [ ] every wallpaper card in Settings shows its preview (live or animated on hover, as decided in DEC-3)
- [ ] the corners page picture and the clock tiles
- [ ] the first-run step
- [ ] saving a still
- [ ] the edge light on a covered monitor
