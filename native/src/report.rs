//! What draws the walls right now, for Settings → performance (WS2-6): set
//! by the walls' thread once it draws (wall.rs, wall_macos.rs), cleared when
//! that thread ends. Only the walls that set it clear it, so walls ending
//! after newer ones started don't wipe the newer ones' report.

use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    /// the CPU draws (true) or the graphics card (false)
    pub cpu: bool,
    /// the graphics card's name, or "CPU"
    pub on: String,
    /// why the CPU draws ("Rendering is set to CPU", or why the graphics
    /// card couldn't), and if the wallpaper is slowed there, so (`SLOWED`):
    /// "Rendering is set to CPU; slowed on the CPU to 6 fps"; "" on the graphics card
    pub why: String,
    /// how many monitors these walls draw
    pub monitors: usize,
    /// on the CPU: the wallpaper's frame rate there and whether it is slowed
    /// down (DEC-2), for Settings to say so on its card; None on the graphics card
    pub cpu_rate: Option<crate::scenes::CpuRate>,
}

static NOW: Mutex<Option<(u64, Drawing)>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);
thread_local! {
    /// this walls' thread's report, if it made one
    static MINE: Cell<u64> = const { Cell::new(0) };
}

/// What `why` gains when the wallpaper is slowed on the CPU (DEC-2)
pub const SLOWED: &str = "; slowed on the CPU to ";

/// `why` with the slowdown named, or without one if `r` isn't slowed
fn with_rate(why: &str, r: Option<crate::scenes::CpuRate>) -> String {
    let base = why.split(SLOWED).next().unwrap_or_default();
    match r {
        Some(r) if r.slowed => format!("{base}{SLOWED}{} fps", r.fps),
        _ => base.to_string(),
    }
}

/// The walls on this thread draw like this
pub fn drawing(mut d: Drawing) {
    if d.cpu {
        d.why = with_rate(&d.why, d.cpu_rate);
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    MINE.with(|m| m.set(id));
    *NOW.lock().unwrap_or_else(|p| p.into_inner()) = Some((id, d));
}

/// The walls on this thread now draw at this CPU rate (after a wallpaper switch)
pub fn rate(r: Option<crate::scenes::CpuRate>) {
    let id = MINE.with(|m| m.get());
    if let Some((i, d)) = NOW.lock().unwrap_or_else(|p| p.into_inner()).as_mut()
        && *i == id
    {
        d.cpu_rate = r;
        if d.cpu {
            d.why = with_rate(&d.why, r);
        }
    }
}

/// The walls on this thread have ended
pub fn ended() {
    let id = MINE.with(|m| m.replace(0));
    let mut now = NOW.lock().unwrap_or_else(|p| p.into_inner());
    if id != 0 && now.as_ref().is_some_and(|(i, _)| *i == id) {
        *now = None;
    }
}

/// What draws the walls now; None while no native walls draw
pub fn now() -> Option<Drawing> {
    NOW.lock().unwrap_or_else(|p| p.into_inner()).as_ref().map(|(_, d)| d.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_walls_that_reported_clear_it() {
        let gpu = Drawing { cpu: false, on: "card".into(), why: String::new(), monitors: 2, cpu_rate: None };
        // old walls on one thread, new ones on another that start before the old end
        let old = std::thread::spawn({
            let gpu = gpu.clone();
            move || {
                drawing(gpu);
                std::thread::park_timeout(std::time::Duration::from_millis(100));
                ended();
            }
        });
        std::thread::sleep(std::time::Duration::from_millis(20));
        let cpu = Drawing { cpu: true, on: "CPU".into(), why: "Rendering is set to CPU".into(), monitors: 2, cpu_rate: Some(crate::scenes::CpuRate { fps: 6, slowed: true }) };
        std::thread::spawn({
            let cpu = cpu.clone();
            move || drawing(cpu)
        })
        .join()
        .unwrap();
        old.join().unwrap();
        assert_eq!(now(), Some(Drawing { why: "Rendering is set to CPU; slowed on the CPU to 6 fps".into(), ..cpu }));
    }

    #[test]
    fn a_new_rate_renames_the_slowdown() {
        use crate::scenes::CpuRate;
        let why = with_rate("Rendering is set to CPU", Some(CpuRate { fps: 6, slowed: true }));
        assert_eq!(with_rate(&why, Some(CpuRate { fps: 10, slowed: true })), "Rendering is set to CPU; slowed on the CPU to 10 fps");
        assert_eq!(with_rate(&why, Some(CpuRate { fps: 15, slowed: false })), "Rendering is set to CPU");
    }
}
