//! The circuit board wallpaper's board (src/wallpapers/circuitboard.js): parts
//! placed at random (seeded), then traces found from pin to pin on two layers,
//! as an autorouter would. Made once per screen size. It follows the web
//! version step by step (the same random numbers, the same search), so both
//! draw the same board.

use crate::noise::Seeded;

const DIRS: [[i32; 2]; 8] = [[1, 0], [1, -1], [0, -1], [-1, -1], [-1, 0], [-1, 1], [0, 1], [1, 1]];
const DCH: [char; 8] = ['-', '/', '|', '\\', '-', '/', '|', '\\'];
const PARTS: [&str; 15] = ["74HC595", "ATMEGA", "LM358", "NE555", "AG-01", "SN7400", "MAX232", "CD4017", "ESP32", "RP2040", "W25Q64", "TL072", "PCF8574", "DS1307", "LM317"];
const SMALL: [&str; 8] = ["-[===]-", "o-||-o", "(+)", "[R47]", "-|>|-", "o o o", "(o)", "-[10K]-"];

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Cpu,
    Ram,
    Ic,
    Xtal,
    Header,
}

#[derive(Clone, Copy)]
struct Pin {
    x: i32,
    y: i32,
    /// the way out of the chip
    dir: usize,
    used: bool,
}

pub struct Chip {
    pub kind: Kind,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub n: usize,
    pub label: &'static str,
    pub name: String,
    /// the traces that end here: (trace, whether a packet leaving runs it backwards)
    pub outs: Vec<(usize, bool)>,
    /// right, up, left, down
    sides: [Vec<Pin>; 4],
}

pub struct Trace {
    pub cells: Vec<usize>,
    pub ch: Vec<char>,
    /// 0: the top layer, 1: underneath
    pub layer: usize,
    /// the chips at its ends
    pub a: Option<usize>,
    pub b: Option<usize>,
    pub edge: bool,
    pub via: bool,
}

pub struct Board {
    pub chips: Vec<Chip>,
    pub traces: Vec<Trace>,
    /// x, y, character, light
    pub decor: Vec<(i32, i32, char, f64)>,
    /// the traces that come in from the edge of the board
    pub edge: Vec<usize>,
}

/// JavaScript's Math.round and Math.hypot (V8 scales by the larger number and
/// sums with a correction; the last digit decides ties in the search)
fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}
fn hypot(a: f64, b: f64) -> f64 {
    let max = a.abs().max(b.abs());
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut comp) = (0.0, 0.0);
    for v in [a, b] {
        let n = v.abs() / max;
        let summand = n * n - comp;
        let prelim = sum + summand;
        comp = (prelim - sum) - summand;
        sum = prelim;
    }
    sum.sqrt() * max
}

/// The router: A* over (cell, direction), turning 45 degrees at a time, beside
/// other traces rather than through them
struct Router {
    cols: i32,
    rows: i32,
    wide: bool,
    /// the parts; the parts and their pins
    solid: Vec<bool>,
    keep: Vec<bool>,
    /// the cells each layer's traces take
    occ: [Vec<bool>; 2],
    g: Vec<f32>,
    seen: Vec<i32>,
    from: Vec<i32>,
    shut: Vec<i32>,
    run: i32,
}

impl Router {
    fn on(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.cols && y < self.rows
    }

    /// The cells and directions of a path from pin a to (bx, by) on a layer
    fn route(&mut self, a: Pin, (bx, by): (i32, i32), layer: usize) -> Option<Vec<(usize, usize)>> {
        let cols = self.cols;
        let goal = (by * cols + bx) as usize;
        let s0 = ((a.y * cols + a.x) * 8) as usize + a.dir;
        if self.occ[layer][s0 >> 3] || self.occ[layer][goal] {
            return None;
        }
        self.run += 1;
        let run = self.run;
        // a binary heap of (cost so far + guess of the rest, state), written out like the web's
        let mut heap: Vec<(f64, usize)> = Vec::new();
        let guess = |x: i32, y: i32| 1.15 * hypot((x - bx) as f64 * 0.6, (y - by) as f64);
        fn push(heap: &mut Vec<(f64, usize)>, f: f64, s: usize) {
            let mut i = heap.len();
            heap.push((f, s));
            while i > 0 {
                let p = (i - 1) >> 1;
                if heap[p].0 <= f {
                    break;
                }
                heap[i] = heap[p];
                i = p;
            }
            heap[i] = (f, s);
        }
        fn pop(heap: &mut Vec<(f64, usize)>) -> (f64, usize) {
            let top = heap[0];
            let e = heap.pop().unwrap();
            if heap.is_empty() {
                return top;
            }
            let mut i = 0;
            loop {
                let mut k = 2 * i + 1;
                if k >= heap.len() {
                    break;
                }
                if k + 1 < heap.len() && heap[k + 1].0 < heap[k].0 {
                    k += 1;
                }
                if heap[k].0 >= e.0 {
                    break;
                }
                heap[i] = heap[k];
                i = k;
            }
            heap[i] = e;
            top
        }
        self.g[s0] = 0.0;
        self.seen[s0] = run;
        self.from[s0] = -1;
        push(&mut heap, guess(a.x, a.y), s0);
        let mut n = 0;
        while !heap.is_empty() && n < 16000 {
            n += 1;
            let s = pop(&mut heap).1;
            if self.shut[s] == run {
                continue;
            }
            self.shut[s] = run;
            let i = s >> 3;
            let (x, y) = (i as i32 % cols, i as i32 / cols);
            if i == goal {
                let mut path = Vec::new();
                let mut q = s as i32;
                while q >= 0 {
                    path.push(((q >> 3) as usize, (q & 7) as usize));
                    q = self.from[q as usize];
                }
                path.reverse();
                return Some(path);
            }
            let occ = &self.occ[layer];
            for t in [0, 1, 7] {
                let e = ((s & 7) + t) % 8;
                let [dx, dy] = DIRS[e];
                let (nx, ny) = (x + dx, y + dy);
                if !self.on(nx, ny) {
                    continue;
                }
                let j = (ny * cols + nx) as usize;
                if occ[j] || self.solid[j] || (self.keep[j] && j != goal) {
                    continue;
                }
                if dx != 0 && dy != 0 && occ[(y * cols + nx) as usize] && occ[(ny * cols + x) as usize] {
                    continue; // not across another diagonal
                }
                let mut c = hypot(dx as f64 * 0.6, dy as f64) + if t != 0 { 0.9 } else { 0.0 };
                if dy != 0 && ((j > 0 && occ[j - 1]) || (j + 1 < occ.len() && occ[j + 1])) {
                    c += 2.5; // "|" side by side is a smudge
                }
                if self.wide && (nx as f64) < cols as f64 * 0.16 {
                    c += 1.5;
                }
                let q = j * 8 + e;
                let g = self.g[s] as f64 + c;
                if self.seen[q] == run && self.g[q] as f64 <= g {
                    continue;
                }
                self.seen[q] = run;
                self.g[q] = g as f32;
                self.from[q] = s as i32;
                push(&mut heap, g + guess(nx, ny), q);
            }
        }
        None
    }
}

/// `fill`: the whole screen, not only right of the left fifth (kept quiet for desktop icons)
pub fn make_board(cols: usize, rows: usize, big: bool, fill: bool) -> Board {
    let (ci, ri) = (cols as i32, rows as i32);
    let mut r = Seeded::new(if big { 31 } else { 12 });
    // a whole number from a to b
    fn int(r: &mut Seeded, a: i32, b: i32) -> i32 {
        a + ((b - a + 1) as f64 * r.next()).floor() as i32
    }
    let n = cols * rows;
    let wide = cols as f64 * 0.6 > rows as f64 && !fill;
    let area = (n as f64 / 34000.0).min(1.3); // how much fits, next to a 1600x900 screen
    let x0 = if wide { (cols as f64 * 0.2).floor() as i32 } else { 3 };
    let mut rt = Router { cols: ci, rows: ri, wide, solid: vec![false; n], keep: vec![false; n], occ: [vec![false; n], vec![false; n]], g: vec![0.0; n * 8], seen: vec![0; n * 8], from: vec![0; n * 8], shut: vec![0; n * 8], run: 0 };
    let mut chips: Vec<Chip> = Vec::new();
    let mut traces: Vec<Trace> = Vec::new();
    let mut decor = Vec::new();
    let at = |x: i32, y: i32| (y * ci + x) as usize;

    // ---- the parts ----
    let place = |rt: &mut Router, r: &mut Seeded, chips: &mut Vec<Chip>, kind: Kind, w: i32, h: i32, fixed: Option<(i32, i32)>| {
        for _ in 0..if fixed.is_some() { 1 } else { 300 } {
            let (x, y) = match fixed {
                Some(p) => p,
                None => {
                    let x = int(r, x0, ci - w - 4);
                    (x, int(r, 4, ri - h - 5))
                }
            };
            if x < 2 || y < 2 || x + w > ci - 2 || y + h > ri - 2 {
                continue;
            }
            let mut ok = true;
            'look: for b in y - 4..y + h + 4 {
                for a in x - 7..x + w + 7 {
                    if rt.on(a, b) && rt.keep[at(a, b)] {
                        ok = false;
                        break 'look;
                    }
                }
            }
            if !ok {
                continue;
            }
            for b in y..y + h {
                for a in x..x + w {
                    rt.keep[at(a, b)] = true;
                    rt.solid[at(a, b)] = true;
                }
            }
            let k = chips.len();
            chips.push(Chip { kind, x, y, w, h, n: k, outs: Vec::new(), label: PARTS[k % PARTS.len()], name: format!("U{}", k + 1), sides: Default::default() });
            return;
        }
    };
    let (pw, ph) = if big { (76.min(ci - 10), 33.min(ri - 10)) } else { (46, 19) };
    let cpu_x = round(if wide { cols as f64 * if big { 0.58 } else { 0.64 } } else { cols as f64 / 2.0 }) as i32 - (pw >> 1);
    place(&mut rt, &mut r, &mut chips, Kind::Cpu, pw, ph, Some((cpu_x, round((ri - ph) as f64 / 2.0) as i32)));
    for _ in 0..round(2.0 * area) as i32 {
        place(&mut rt, &mut r, &mut chips, Kind::Ram, 28, 9, None);
    }
    for _ in 0..8.max(round(12.0 * area) as i32) {
        let w = 2 * int(&mut r, 7, 10);
        let h = int(&mut r, 5, 8);
        place(&mut rt, &mut r, &mut chips, Kind::Ic, w, h, None);
    }
    place(&mut rt, &mut r, &mut chips, Kind::Xtal, 13, 3, None);
    place(&mut rt, &mut r, &mut chips, Kind::Header, 25, 3, None);
    // pins
    for c in &mut chips {
        for y in c.y + 1..c.y + c.h - 1 {
            c.sides[0].push(Pin { x: c.x + c.w, y, dir: 0, used: false });
            c.sides[2].push(Pin { x: c.x - 1, y, dir: 4, used: false });
        }
        let mut x = c.x + 2;
        while x < c.x + c.w - 2 {
            c.sides[1].push(Pin { x, y: c.y - 1, dir: 2, used: false });
            c.sides[3].push(Pin { x, y: c.y + c.h, dir: 6, used: false });
            x += 2;
        }
        for s in &c.sides {
            for p in s {
                rt.keep[at(p.x, p.y)] = true;
            }
        }
    }

    // a found path becomes a trace
    let lay = |rt: &mut Router, traces: &mut Vec<Trace>, chips: &mut Vec<Chip>, path: &[(usize, usize)], layer: usize, a: Option<usize>, b: Option<usize>, edge: bool, via: bool| {
        for p in path {
            rt.occ[layer][p.0] = true;
        }
        let t = traces.len();
        traces.push(Trace { cells: path.iter().map(|p| p.0).collect(), ch: path.iter().map(|p| DCH[p.1]).collect(), layer, a, b, edge, via });
        if let Some(a) = a {
            chips[a].outs.push((t, false));
        }
        if let Some(b) = b {
            chips[b].outs.push((t, true));
        }
    };

    // ---- buses: runs of neighbouring pins joined to another chip's, mostly a near one's ----
    // k free neighbouring pins of a chip's side: their places in the side
    let bus = |r: &mut Seeded, c: &Chip, side: usize, k: i32| -> Option<Vec<usize>> {
        let free: Vec<usize> = (0..c.sides[side].len()).filter(|&i| !c.sides[side][i].used).collect();
        let at = int(r, 0, 0.max(free.len() as i32 - k)) as usize;
        let got: Vec<usize> = free.into_iter().skip(at).take(k as usize).collect();
        (got.len() > 1).then_some(got)
    };
    let off = |c: &Chip, e: &Chip| ((e.x as f64 + e.w as f64 / 2.0 - c.x as f64 - c.w as f64 / 2.0) * 0.6, e.y as f64 + e.h as f64 / 2.0 - c.y as f64 - c.h as f64 / 2.0);
    let near = |c: &Chip, e: &Chip| {
        let (dx, dy) = off(c, e);
        hypot(dx, dy)
    };
    // the side of c that faces e
    let face = |c: &Chip, e: &Chip| {
        let (dx, dy) = off(c, e);
        if dx.abs() > dy.abs() {
            if dx > 0.0 { 0 } else { 2 }
        } else if dy > 0.0 {
            3
        } else {
            1
        }
    };
    let mut fails = 0;
    let mut k = 0;
    while k < 150 && chips.len() > 1 && fails < 60 {
        let ci_ = if k % 3 == 0 { 0 } else { int(&mut r, 0, chips.len() as i32 - 1) as usize };
        k += 1;
        let mut others: Vec<usize> = (0..chips.len()).filter(|&e| e != ci_).collect();
        others.sort_by(|&p, &q| near(&chips[ci_], &chips[p]).total_cmp(&near(&chips[ci_], &chips[q])));
        let pickf = r.next() * r.next();
        let ei = others[(pickf * others.len() as f64).floor() as usize];
        let count = int(&mut r, 3, if chips[ci_].kind == Kind::Cpu { 8 } else { 5 });
        let (sc, se) = (face(&chips[ci_], &chips[ei]), face(&chips[ei], &chips[ci_]));
        let p = bus(&mut r, &chips[ci_], sc, count);
        let q = bus(&mut r, &chips[ei], se, count);
        let layer = if r.next() < 0.7 { 0 } else { 1 };
        let (Some(p), Some(q)) = (p, q) else { continue };
        for j in 0..p.len().min(q.len()) {
            let (pa, pb) = (chips[ci_].sides[sc][p[j]], chips[ei].sides[se][q[j]]);
            let mut on = layer;
            let mut path = rt.route(pa, (pb.x, pb.y), layer);
            if path.is_none() {
                on = 1 - layer;
                path = rt.route(pa, (pb.x, pb.y), on);
            }
            let Some(path) = path else {
                fails += 1;
                continue;
            };
            chips[ci_].sides[sc][p[j]].used = true;
            chips[ei].sides[se][q[j]].used = true;
            lay(&mut rt, &mut traces, &mut chips, &path, on, Some(ci_), Some(ei), false, false);
        }
    }
    // ---- buses to the edge of the board: messages come in on these ----
    for k in 0..18 {
        if chips.is_empty() {
            break;
        }
        let c = if k % 4 != 0 { int(&mut r, 0, chips.len() as i32 - 1) as usize } else { 0 };
        let side = int(&mut r, 0, 3) as usize;
        let layer = if r.next() < 0.7 { 0 } else { 1 };
        let count = int(&mut r, 2, 4);
        for i in bus(&mut r, &chips[c], side, count).unwrap_or_default() {
            let p = chips[c].sides[side][i];
            let b = match side {
                0 => (ci - 1, p.y),
                2 => (0, p.y),
                _ => ((ci - 2).min(1.max(p.x + if k % 2 != 0 { 8 } else { -8 })), if side == 1 { 0 } else { ri - 1 }),
            };
            let Some(path) = rt.route(p, b, layer) else { continue };
            chips[c].sides[side][i].used = true;
            lay(&mut rt, &mut traces, &mut chips, &path, layer, None, Some(c), true, false);
            let t = traces.last_mut().unwrap();
            t.cells.reverse();
            t.ch.reverse();
        }
    }
    // ---- some of the pins left over: short stubs that end at a via ----
    for c in 0..chips.len() {
        for d in 0..4 {
            for i in 0..chips[c].sides[d].len() {
                let p = chips[c].sides[d][i];
                if p.used || r.next() < 0.55 {
                    continue;
                }
                let [dx, dy] = DIRS[d * 2];
                let len = int(&mut r, 3, 8);
                let bx = p.x + dx * len * 2 + int(&mut r, -3, 3);
                let by = p.y + dy * len + if dy != 0 { 0 } else { int(&mut r, -2, 2) };
                if !rt.on(bx - 1, by - 1) || !rt.on(bx + 1, by + 1) || rt.keep[at(bx, by)] {
                    continue;
                }
                if let Some(path) = rt.route(p, (bx, by), 0) {
                    if path.len() < 40 {
                        lay(&mut rt, &mut traces, &mut chips, &path, 0, Some(c), None, false, true);
                    }
                }
            }
        }
    }
    // ---- small parts in the gaps, and a faint dotted ground ----
    let taken = |rt: &Router, x: i32, y: i32| !rt.on(x, y) || rt.keep[at(x, y)] || rt.occ[0][at(x, y)];
    let mut put = 0;
    for _ in 0..3000 {
        if put as f64 >= 45.0 * area {
            break;
        }
        let s = SMALL[int(&mut r, 0, SMALL.len() as i32 - 1) as usize];
        let x = int(&mut r, x0, ci - 10);
        let y = int(&mut r, 1, ri - 2);
        let len = s.len() as i32;
        let mut ok = true;
        'look: for b in y - 1..=y + 1 {
            for a in x - 1..=x + len {
                if taken(&rt, a, b) {
                    ok = false;
                    break 'look;
                }
            }
        }
        if !ok {
            continue;
        }
        put += 1;
        for (j, g) in s.chars().enumerate() {
            rt.keep[at(x + j as i32, y)] = true;
            if g != ' ' {
                decor.push((x + j as i32, y, g, 0.2));
            }
        }
    }
    for y in (0..ri).step_by(2) {
        for x in (0..ci).step_by(4) {
            if !taken(&rt, x, y) && !rt.occ[1][at(x, y)] {
                decor.push((x, y, '.', 0.07));
            }
        }
    }
    let edge = (0..traces.len()).filter(|&t| traces[t].edge && traces[t].cells.len() > 15).collect();
    Board { chips, traces, decor, edge }
}
