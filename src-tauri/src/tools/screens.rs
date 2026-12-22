// The monitors as every tool counts them: monitor 1 is the main one, the
// others follow from left to right.

use tauri::AppHandle;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// physical px on the virtual screen
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub scale: f64,
    /// what the taskbar leaves of it (x, y, width, height)
    pub area: (i32, i32, u32, u32),
}

impl Screen {
    pub fn has(&self, (x, y): (f64, f64)) -> bool {
        x >= self.x as f64 && y >= self.y as f64 && x < self.x as f64 + self.w as f64 && y < self.y as f64 + self.h as f64
    }
}

pub fn all(app: &AppHandle) -> Vec<Screen> {
    let mut list: Vec<Screen> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| Screen { x: m.position().x, y: m.position().y, w: m.size().width, h: m.size().height, scale: m.scale_factor(), area: crate::edge::work_area_of(m) })
        .collect();
    sort(&mut list);
    list
}

/// (the main monitor's corner is the virtual screen's 0, 0)
fn sort(list: &mut [Screen]) {
    list.sort_by_key(|s| ((s.x, s.y) != (0, 0), s.x, s.y));
}

/// The one at a place, else the main one, and its number from 0
pub fn under(app: &AppHandle, at: (f64, f64)) -> Option<(usize, Screen)> {
    let list = all(app);
    let i = list.iter().position(|s| s.has(at)).unwrap_or(0);
    list.get(i).map(|s| (i, *s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_monitor_is_number_one() {
        let s = |x| Screen { x, y: if x == 0 { 0 } else { -400 }, w: 1920, h: 1080, scale: 1.0, area: (x, 0, 1920, 1040) };
        let mut list = [s(1920), s(-1920), s(0)];
        sort(&mut list);
        assert_eq!(list.map(|s| s.x), [0, -1920, 1920]);
    }
}
