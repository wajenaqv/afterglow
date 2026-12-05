//! AfterGlow's wallpapers drawn natively with wgpu, without a webview.
//!
//!   gpu       what the renderers share: cells, the glyph atlas, full-screen passes
//!   scenes    the wallpapers, by renderer family
//!   apps      waiting apps, messages and the flash, shared by every wallpaper
//!   overlay   what sits in a monitor's corners over any wallpaper: the clock, the
//!             hover corners, the now-playing card, OLED care
//!   wall      the windows behind the desktop icons and their thread (wall.rs on
//!             Windows, wall_macos.rs on a Mac: the same API)

pub mod apps;
pub mod noise;
pub mod gpu;
pub mod scenes;
pub mod overlay;
pub mod wallcolours;
#[cfg(windows)]
pub mod wall;
#[cfg(target_os = "macos")]
#[path = "wall_macos.rs"]
pub mod wall;
