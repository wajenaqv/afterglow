//! "Reduce motion": the system's switch that browsers report as
//! prefers-reduced-motion. While it's on, the walls hold the scene still (its
//! time stays at the start), draw once a second so reactions still fade, and
//! skip echoes, as the web wallpapers did.
//!
//! Windows: Settings → Accessibility → Visual effects → Animation effects off
//! (SPI_GETCLIENTAREAANIMATION). macOS: Accessibility → Display → Reduce
//! motion (NSWorkspace accessibilityDisplayShouldReduceMotion).
//! AFTERGLOW_REDUCED=1/0 overrides it for tests.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// How often the system is asked (it's a cheap call, but there's no need each frame)
const LOOK_EVERY: Duration = Duration::from_secs(2);

thread_local! {
    static CACHE: Cell<Option<(Instant, bool)>> = const { Cell::new(None) };
}

#[cfg(test)]
thread_local! {
    static FORCED: Cell<Option<bool>> = const { Cell::new(None) };
}

/// For a test about motion: this thread has it on or off, whatever the
/// system says (GitHub's machines ask for less motion)
#[cfg(test)]
pub(crate) fn force(reduced: bool) {
    FORCED.set(Some(reduced));
}

/// Is reduce motion on? Asked at most every 2 s per thread.
pub fn reduced() -> bool {
    #[cfg(test)]
    if let Some(on) = FORCED.get() {
        return on;
    }
    CACHE.with(|c| {
        if let Some((at, on)) = c.get() {
            if at.elapsed() < LOOK_EVERY {
                return on;
            }
        }
        let on = match std::env::var("AFTERGLOW_REDUCED").as_deref() {
            Ok("1") => true,
            Ok("0") => false,
            _ => system(),
        };
        c.set(Some((Instant::now(), on)));
        on
    })
}

#[cfg(windows)]
fn system() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
    use windows::core::BOOL;
    let mut animate = BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL into the pointer we pass
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut animate as *mut BOOL as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    ok.is_ok() && !animate.as_bool()
}

#[cfg(target_os = "macos")]
fn system() -> bool {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    // NSWorkspace's accessibility settings can be read from any thread
    objc2::rc::autoreleasepool(|_| unsafe {
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        !workspace.is_null() && msg_send![&*workspace, accessibilityDisplayShouldReduceMotion]
    })
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system() -> bool {
    false
}

/// The scene's time for this frame: held at the start while motion is reduced
pub fn scene_time(now: f64) -> f64 {
    if reduced() { 20.0 } else { now + 20.0 }
}

/// How long until the next frame: once a second while motion is reduced
pub fn frame_step(step: Duration) -> Duration {
    if reduced() { step.max(Duration::from_secs(1)) } else { step }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_still_and_slow_when_reduced() {
        // the override is read once per thread for 2 s: set it before the first look
        unsafe { std::env::set_var("AFTERGLOW_REDUCED", "1") };
        assert!(reduced());
        assert_eq!(scene_time(500.0), 20.0);
        assert_eq!(frame_step(Duration::from_millis(33)), Duration::from_secs(1));
        unsafe { std::env::remove_var("AFTERGLOW_REDUCED") };
    }
}

/// The frame step for `fps` as a whole number of screen refreshes (at `hz`),
/// so every frame shows for the same time: 30 fps on a 144 Hz screen is a
/// frame every 5 refreshes (28.8 fps), not 4 and 5 by turns. Unknown `hz`
/// (0): the plain step.
pub fn whole_refreshes(fps: u32, hz: f64) -> Duration {
    let target = 1.0 / fps.max(1) as f64;
    if !(20.0..=1000.0).contains(&hz) {
        return Duration::from_secs_f64(target);
    }
    let refresh = 1.0 / hz;
    Duration::from_secs_f64((target / refresh).round().max(1.0) * refresh)
}

#[cfg(test)]
mod pacing {
    use super::*;

    #[test]
    fn steps_are_whole_refreshes() {
        let ms = |d: Duration| (d.as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        assert_eq!(ms(whole_refreshes(30, 60.0)), 33.33);
        assert_eq!(ms(whole_refreshes(30, 144.0)), 34.72); // 5 refreshes
        assert_eq!(ms(whole_refreshes(20, 144.0)), 48.61); // 7 refreshes
        assert_eq!(ms(whole_refreshes(30, 360.0)), 33.33);
        assert_eq!(ms(whole_refreshes(30, 0.0)), 33.33);
    }
}

/// When each monitor gets its next frame. Each is paced in whole refreshes of
/// its own screen (`whole_refreshes`), so a 60 Hz monitor beside a 144 Hz one
/// shows every frame for the same time on both: paced by one screen's
/// refresh, the other got frames 2 and 3 refreshes long by turns.
pub struct Pacer {
    /// each monitor's refresh rate, Hz (0: unknown)
    hz: Vec<f64>,
    /// each monitor's time between frames
    steps: Vec<Duration>,
    /// when each monitor's next frame is due
    due: Vec<Instant>,
}

impl Pacer {
    /// Every monitor due at once, at `fps` in whole refreshes of its own `hz`
    pub fn new(hz: Vec<f64>, fps: u32, now: Instant) -> Pacer {
        let steps = hz.iter().map(|&h| whole_refreshes(fps, h)).collect();
        let due = vec![now; hz.len()];
        Pacer { hz, steps, due }
    }

    /// A new frame rate (the setting, or a new wallpaper's own cap)
    pub fn set_fps(&mut self, fps: u32) {
        self.steps = self.hz.iter().map(|&h| whole_refreshes(fps, h)).collect();
    }

    /// Which monitors get a frame on this wake (`now`): each one due gets its
    /// next frame time, one step on (once a second while motion is reduced).
    /// A monitor whose frame is skipped (paused) still moves on.
    pub fn take(&mut self, now: Instant) -> Vec<bool> {
        self.take_by(now, frame_step)
    }

    fn take_by(&mut self, now: Instant, step_of: impl Fn(Duration) -> Duration) -> Vec<bool> {
        let mut drawn = vec![false; self.due.len()];
        for (i, due) in self.due.iter_mut().enumerate() {
            if *due > now {
                continue;
            }
            drawn[i] = true;
            *due += step_of(self.steps[i]);
            // fallen behind (a slow frame, a sleep): the next frame comes at once, not a burst of them
            if *due < now {
                *due = now;
            }
        }
        drawn
    }

    /// When the next frame is due, on any monitor (`now` with none)
    pub fn next(&self, now: Instant) -> Instant {
        self.due.iter().copied().min().unwrap_or(now)
    }
}

#[cfg(test)]
mod pacer {
    use super::*;

    /// Wake when the pacer says, for `secs`, and give each monitor's times between frames, ms
    fn gaps(hz: &[f64], fps: u32, secs: f64) -> Vec<Vec<f64>> {
        let start = Instant::now();
        let mut pacer = Pacer::new(hz.to_vec(), fps, start);
        let mut last: Vec<Option<Instant>> = vec![None; hz.len()];
        let mut gaps = vec![Vec::new(); hz.len()];
        let mut now = start;
        while now.duration_since(start).as_secs_f64() < secs {
            for (i, drawn) in pacer.take_by(now, |s| s).into_iter().enumerate() {
                if drawn {
                    if let Some(l) = last[i] {
                        gaps[i].push(((now - l).as_secs_f64() * 100_000.0).round() / 100.0);
                    }
                    last[i] = Some(now);
                }
            }
            now = pacer.next(now);
        }
        gaps
    }

    #[test]
    fn each_monitor_keeps_its_own_even_step() {
        let g = gaps(&[60.0, 144.0], 20, 3.0);
        // 3 refreshes of 60 Hz; 7 refreshes of 144 Hz, every time
        assert!(g[0].len() > 50 && g[0].iter().all(|&ms| ms == 50.0), "{:?}", g[0]);
        assert!(g[1].len() > 50 && g[1].iter().all(|&ms| (ms - 48.61).abs() < 0.02), "{:?}", g[1]);
    }

    #[test]
    fn a_slow_frame_does_not_bring_a_burst() {
        let start = Instant::now();
        let mut pacer = Pacer::new(vec![60.0], 30, start);
        assert_eq!(pacer.take_by(start, |s| s), vec![true]);
        // the next wake comes 200 ms late: one frame, then the next a step after it
        let late = start + Duration::from_millis(200);
        assert_eq!(pacer.take_by(late, |s| s), vec![true]);
        assert_eq!(pacer.next(late), late);
        assert_eq!(pacer.take_by(late, |s| s), vec![true]);
        assert_eq!(pacer.next(late) - late, whole_refreshes(30, 60.0));
    }

    #[test]
    fn a_new_rate_takes_over() {
        let start = Instant::now();
        let mut pacer = Pacer::new(vec![144.0], 30, start);
        pacer.take_by(start, |s| s);
        pacer.set_fps(15);
        let next = pacer.next(start);
        pacer.take_by(next, |s| s);
        assert_eq!(pacer.next(next) - next, whole_refreshes(15, 144.0));
    }
}
