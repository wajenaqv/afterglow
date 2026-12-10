//! How light runs over the world map: how long it takes from one cell to
//! every other, quick through lit cells and slow through dark ones. A
//! message's colour spreads from a city this way, along the real lights
//! (coasts, valleys, roads), and a waiting app's colour runs through its
//! country from the country's brightest city.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// The character grid, as much of it as travelling needs
pub struct Ground<'a> {
    pub cols: usize,
    pub rows: usize,
    /// a cell's width over its height
    pub aspect: f32,
    /// each cell's light, 0 dark to 1 (and a little over) bright
    pub data: &'a [f32],
}

/// How slow a cell is to cross: 16 times slower dark than lit
fn slow(data: f32) -> f32 {
    1.0 / (0.06 + data.min(1.0).powf(1.3))
}

/// Travel times from one cell over a box of the grid
pub struct Times {
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
    /// row by row over the box; infinite where the light does not get
    pub t: Vec<f32>,
}

impl Times {
    /// The time to cell `i` of the whole grid (`cols` wide), if it is in the box
    pub fn at(&self, i: usize, cols: usize) -> Option<f32> {
        let (c, r) = (i % cols, i / cols);
        (c >= self.x0 && c < self.x0 + self.w && r >= self.y0 && r < self.y0 + self.h).then(|| self.t[(r - self.y0) * self.w + c - self.x0])
    }
}

/// Travel times from cell `from` (column, row) to the cells of the box
/// `x0, y0, w, h`, through the cells `open` lets through, no further than
/// `limit`. (Dijkstra's shortest paths: the nearest unsettled cell is settled
/// next, and offers its neighbours a way through itself.)
pub fn travel(g: &Ground, (x0, y0, w, h): (usize, usize, usize, usize), from: (usize, usize), limit: f32, open: impl Fn(usize) -> bool) -> Times {
    let mut t = vec![f32::INFINITY; w * h];
    // The heap hands out its largest entry, so times go in `Reverse`d. A float
    // has no total order in Rust (NaN), but the bits of a float that isn't
    // negative sort like the number itself, so the heap holds the bits.
    let mut heap = BinaryHeap::new();
    let start = (from.1 - y0) * w + (from.0 - x0);
    t[start] = 0.0;
    heap.push(Reverse((0f32.to_bits(), start)));
    while let Some(Reverse((bits, j))) = heap.pop() {
        let v = f32::from_bits(bits);
        if v > t[j] || v > limit {
            continue; // a better way here was found since, or it is too far
        }
        let (x, y) = (j % w, j / w);
        let here = slow(g.data[(y0 + y) * g.cols + x0 + x]);
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                if (dx == 0 && dy == 0) || nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                    continue;
                }
                let q = ny as usize * w + nx as usize;
                let cell = (y0 + ny as usize) * g.cols + x0 + nx as usize;
                if !open(cell) {
                    continue;
                }
                // a step's length in rows, at the mean slowness of its two cells
                let step = (dx as f32 * g.aspect).hypot(dy as f32) * (here + slow(g.data[cell])) / 2.0;
                if v + step < t[q] {
                    t[q] = v + step;
                    heap.push(Reverse(((v + step).to_bits(), q)));
                }
            }
        }
    }
    Times { x0, y0, w, h, t }
}

/// One country ready to light up for a waiting app
pub struct Land {
    /// the country's number
    pub id: u8,
    /// the middle of its lights on the screen, CSS px
    pub x: f32,
    pub y: f32,
    /// its lit cells
    pub cells: Vec<u32>,
    /// how long its brightest city's light takes to each of them
    pub t: Vec<f32>,
    /// the longest of those times
    pub tmax: f32,
}

/// The lit cells count as lit from here
pub const LIT: f32 = 0.04;

/// Country `id` on this grid (`country`: each cell's country; `core`: how much
/// of a big city each cell is; `cw`, `ch`: a cell in CSS px), or None when
/// next to nothing of it shows
pub fn land(g: &Ground, country: &[u8], core: &[f32], id: u8, cw: f32, ch: f32) -> Option<Land> {
    let all: Vec<usize> = (0..country.len()).filter(|&i| country[i] == id).collect();
    let lit: Vec<usize> = all.iter().copied().filter(|&i| g.data[i] >= LIT).collect();
    if lit.len() < 3 {
        return None;
    }
    // the middle of its lights, and its brightest city
    let (mut sx, mut sy, mut sw, mut source) = (0.0, 0.0, 0.0, lit[0]);
    for &i in &lit {
        let w = g.data[i];
        sx += ((i % g.cols) as f32 + 0.5) * cw * w;
        sy += ((i / g.cols) as f32 + 0.5) * ch * w;
        sw += w;
        if core[i] + g.data[i] * 0.01 > core[source] + g.data[source] * 0.01 {
            source = i;
        }
    }
    // the box round the whole country
    let (mut x0, mut x1, mut y0, mut y1) = (g.cols, 0, g.rows, 0);
    for &i in &all {
        x0 = x0.min(i % g.cols);
        x1 = x1.max(i % g.cols);
        y0 = y0.min(i / g.cols);
        y1 = y1.max(i / g.cols);
    }
    let times = travel(g, (x0, y0, x1 - x0 + 1, y1 - y0 + 1), (source % g.cols, source / g.cols), f32::INFINITY, |i| country[i] == id);
    let reached = |i: usize| times.at(i, g.cols).unwrap_or(f32::INFINITY);
    let tmax = lit.iter().map(|&i| reached(i)).filter(|t| t.is_finite()).fold(0.0, f32::max).max(1.0);
    // islands the light can't reach come on last
    let t = lit.iter().map(|&i| reached(i).min(tmax)).collect();
    Some(Land { id, x: sx / sw, y: sy / sw, cells: lit.iter().map(|&i| i as u32).collect(), t, tmax })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_runs_quick_through_lit_cells_and_slow_through_dark() {
        // a lit row across a dark field
        let (cols, rows) = (30, 9);
        let mut data = vec![0.0f32; cols * rows];
        for c in 0..cols {
            data[4 * cols + c] = 1.0;
        }
        let g = Ground { cols, rows, aspect: 0.6, data: &data };
        let times = travel(&g, (0, 0, cols, rows), (0, 4), f32::INFINITY, |_| true);
        let along = times.at(4 * cols + 20, cols).unwrap();
        let across = times.at(8 * cols, cols).unwrap();
        // 20 cells along the lights take less time than 4 rows into the dark
        assert!(along < across, "{along} {across}");
        assert!((along - 20.0 * 0.6 / 1.06).abs() < 0.01, "{along}");
        // a limit stops it
        let near = travel(&g, (0, 0, cols, rows), (0, 4), 5.0, |_| true);
        assert!(near.at(4 * cols + 29, cols).unwrap().is_infinite());
        assert!(near.at(4 * cols + 5, cols).unwrap() < 5.0);
        // outside the box there is no time
        assert!(travel(&g, (0, 2, 10, 5), (0, 4), 5.0, |_| true).at(0, cols).is_none());
    }

    #[test]
    fn a_country_lights_from_its_brightest_city_and_reaches_its_islands_last() {
        let (cols, rows) = (20, 6);
        let mut data = vec![0.0f32; cols * rows];
        let mut country = vec![0u8; cols * rows];
        let mut core = vec![0.0f32; cols * rows];
        // the mainland: columns 2 to 9 of rows 1 to 3; an island at column 15
        for r in 1..=3 {
            for c in 2..=9 {
                country[r * cols + c] = 7;
                data[r * cols + c] = 0.5;
            }
        }
        country[2 * cols + 15] = 7;
        data[2 * cols + 15] = 0.8;
        core[2 * cols + 3] = 0.9; // the big city
        let g = Ground { cols, rows, aspect: 0.6, data: &data };
        let land = land(&g, &country, &core, 7, 5.0, 9.0).unwrap();
        assert_eq!(land.cells.len(), 25);
        let at = |c: usize, r: usize| land.t[land.cells.iter().position(|&i| i as usize == r * cols + c).unwrap()];
        assert_eq!(at(3, 2), 0.0);
        assert!(at(9, 2) > at(5, 2));
        assert_eq!(at(15, 2), land.tmax);
        assert!((land.tmax - at(9, 1).max(at(9, 3))).abs() < 1e-6);
        // too little of a country showing is no country
        assert!(super::land(&g, &country, &core, 9, 5.0, 9.0).is_none());
    }
}
