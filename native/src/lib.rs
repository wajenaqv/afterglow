//! AfterGlow's wallpapers drawn natively with wgpu, without a webview.
//!
//!   cpu       the CPU renderer's building blocks (no graphics card needed)
//!   gpu       what the renderers share: cells, the glyph atlas, full-screen passes
//!   scenes    the wallpapers, by renderer family
//!   apps      waiting apps, messages and the flash, shared by every wallpaper
//!   overlay   what sits in a monitor's corners over any wallpaper: the clock, the
//!             hover corners, the now-playing card, OLED care
//!   wall      (Windows) the windows behind the desktop icons and their thread

pub mod apps;
pub mod cpu;
pub mod headless;
pub mod noise;
pub mod gpu;
pub mod scenes;
pub mod overlay;
pub mod wallcolours;
#[cfg(windows)]
pub mod wall;
