//! Circuit board (src/wallpapers/circuit.js): a dark PCB in phosphor green.
//! Chips with pins and part numbers, traces routed from pin to pin on two
//! layers (the lower one dotted), small parts in the gaps. Packets of bits run
//! along the traces and the copper they pass glows on behind them. What
//! arrives changes what a chip shows, and the chip may send something on.
//!
//! Reactions: a message is a packet in the app's colour coming in from the
//! edge, passed on from chip to chip; a waiting app takes a chip, which shows
//! its name and a blinking LED until the cursor rests on it; a flash surges
//! through the copper.

use super::circuitboard::{Board, Kind, make_board};
use super::night::{Flags, Grid};
use super::techy::{self, Phosphor, Rgb, mixc, rgb64, scale};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::gpu::{FontSize, Gpu};
use crate::noise::Seeded;
use std::collections::HashMap;

const TAU_GLOW: f64 = 1.7; // seconds the copper glows on
const BLANK: [char; 8] = ['0', '1', '#', '+', 'x', ':', '=', '*'];
const HEX: [char; 16] = ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'B', 'C', 'D', 'E', 'F'];

struct Pack {
    /// its trace, and whether it runs it backwards
    t: usize,
    back: bool,
    colour: Option<Rgb>,
    /// how many bits
    n: usize,
    bits: Vec<char>,
    power: f64,
    hops: i32,
    pos: f64,
}

/// What a chip is doing
#[derive(Default)]
struct Live {
    act: f64,
    hue: Option<Rgb>,
    mem: Vec<u8>,
    tick: Option<i64>,
    reg: Option<usize>,
}

struct Circuit {
    grid: Grid,
    ph: Phosphor,
    busy: bool,
    /// seconds between packets, how many at once, how often a chip sends something on, cells a second
    every: f64,
    max: usize,
    pass_on: f64,
    speed: f64,
    board: Board,
    live: Vec<Live>,
    /// the chips waiting apps take
    ics: Vec<usize>,
    rand: Seeded,
    clock: f64,
    next: f64,
    // per cell and layer: the trace's glyph slot, whether the top layer covers it, how much it glows
    glyph: [Vec<u8>; 2],
    top: Vec<bool>,
    glow: [Vec<f32>; 2],
    /// the colour of the few cells a coloured packet lit
    hue: [HashMap<usize, Rgb>; 2],
    /// the board at rest, drawn every frame: cell, glyph slot, light
    rest: Vec<(usize, u8, f64)>,
    packs: Vec<Pack>,
    /// messages already sent off
    sent: Vec<u64>,
    last: Option<f64>,
}

pub fn circuit(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    circuit_on(Some(gpu), to, opts)
}
/// The same drawn on the CPU
pub fn circuit_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(circuit_on(None, to, opts))
}

fn circuit_on(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let is = |key: &str, v: &str| opts.get(key).is_some_and(|o| o == v);
    let busy = is("traffic", "busy");
    let glyphs = r"-|/\o+*=.:[]()#_'><xABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let grid = Grid::new(gpu, to, "circuit", FontSize { rows: 115.0, min: 6.0, max: 11.0, line: 1.02 }, glyphs, Flags { crt: techy::crt(opts), ..Default::default() });
    let (cols, rows) = (grid.cols, grid.rows);
    let board = make_board(cols, rows, is("board", "processor"), !is("fill", "clear"));
    let n = cols * rows;
    let (via, dot, colon) = (grid.slot('o'), grid.slot('.'), grid.slot(':'));
    let mut glyph = [vec![0u8; n], vec![0u8; n]];
    let mut top = vec![false; n];
    for t in &board.traces {
        for (k, &i) in t.cells.iter().enumerate() {
            glyph[t.layer][i] = if t.via && k == t.cells.len() - 1 {
                via
            } else if t.layer == 1 {
                if t.ch[k] == '-' { dot } else { colon }
            } else {
                grid.slot(t.ch[k])
            };
            if t.layer == 0 {
                top[i] = true;
            }
        }
    }
    // the board at rest, dimmer towards the left
    let mut rest = Vec::new();
    let mut add = |x: usize, y: usize, s: u8, k: f64| {
        if s != 0 {
            rest.push((y * cols + x, s, k * (0.45 + 0.55 * ((x as f64 / cols as f64 - 0.1) / 0.15).clamp(0.0, 1.0))));
        }
    };
    for &(x, y, g, k) in &board.decor {
        add(x as usize, y as usize, grid.slot(g), k);
    }
    for layer in [1, 0] {
        for i in 0..n {
            let s = glyph[layer][i];
            if s != 0 && !(layer == 1 && top[i]) {
                add(i % cols, i / cols, s, if s == via { 0.42 } else if layer == 1 { 0.2 } else { 0.36 });
            }
        }
    }
    let mut rand = Seeded::new(815);
    let live = board.chips.iter().map(|c| Live { mem: (0..c.w * c.h).map(|_| (rand.next() * 16.0).floor() as u8).collect(), ..Default::default() }).collect();
    let ics = (0..board.chips.len()).filter(|&c| board.chips[c].kind == Kind::Ic).collect();
    let mut me = Circuit {
        grid,
        ph: techy::phosphor(opts),
        busy,
        every: if busy { 0.09 } else { 0.32 },
        max: if busy { 60 } else { 16 },
        pass_on: if busy { 0.7 } else { 0.4 },
        speed: if busy { 30.0 } else { 24.0 },
        board,
        live,
        ics,
        rand,
        clock: 0.0,
        next: 0.0,
        glyph,
        top,
        glow: [vec![0.0; n], vec![0.0; n]],
        hue: [HashMap::new(), HashMap::new()],
        rest,
        packs: Vec::new(),
        sent: Vec::new(),
        last: None,
    };
    // under way when the wallpaper starts
    for _ in 0..120 {
        me.step(0.05);
    }
    Box::new(me)
}

impl Circuit {
    fn rnd(&mut self, n: usize) -> usize {
        (self.rand.next() * n as f64).floor() as usize
    }

    #[allow(clippy::too_many_arguments)]
    fn send(&mut self, t: usize, back: bool, colour: Option<Rgb>, n: usize, power: f64, hops: i32, wait: f64) {
        let bits = (0..n).map(|_| if self.rand.next() < 0.5 { '0' } else { '1' }).collect();
        self.packs.push(Pack { t, back, colour, n, power, hops, pos: -wait * self.speed, bits });
    }

    /// A packet reaches the chip at the end of its trace
    fn arrive(&mut self, t: usize, back: bool, colour: Option<Rgb>, n: usize, power: f64, hops: i32) {
        let trace = &self.board.traces[t];
        let Some(c) = (if back { trace.a } else { trace.b }) else { return };
        self.live[c].act = (self.live[c].act + 0.6 * power).min(1.2);
        self.live[c].hue = colour;
        for _ in 0..6 + n * 3 {
            let at = self.rnd(self.live[c].mem.len());
            self.live[c].mem[at] = self.rnd(16) as u8;
        }
        // and the chip sends something on
        let list: Vec<(usize, bool)> = self.board.chips[c].outs.iter().copied().filter(|o| o.0 != t).collect();
        if list.is_empty() {
            return;
        }
        let count = match colour {
            Some(_) => {
                if hops > 0 {
                    2
                } else {
                    0
                }
            }
            None => (self.packs.len() < self.max && self.rand.next() < self.pass_on) as usize,
        };
        for k in 0..count {
            let (t, back) = list[self.rnd(list.len())];
            let bits = if colour.is_some() { 6 } else { 2 + self.rnd(6) };
            self.send(t, back, colour, bits, if colour.is_some() { 1.1 } else { 0.75 }, hops - 1, 0.2 + 0.15 * k as f64);
        }
    }

    fn step(&mut self, dt: f64) {
        self.clock += dt;
        let traces = self.board.traces.len();
        if traces > 0 && self.clock > self.next {
            self.next = self.clock + self.every * (0.4 + self.rand.next() * 1.2);
            if self.packs.len() < self.max {
                let t = self.rnd(traces);
                let back = self.rand.next() < 0.5;
                // now and then a whole bus goes at once
                let all: Vec<usize> = if self.rand.next() < if self.busy { 0.2 } else { 0.07 } {
                    let tr = &self.board.traces;
                    (0..traces).filter(|&q| tr[q].a == tr[t].a && tr[q].b == tr[t].b && tr[q].layer == tr[t].layer).take(5).collect()
                } else {
                    vec![t]
                };
                for q in all {
                    let bits = 2 + self.rnd(5);
                    self.send(q, back, None, bits, 0.75, 0, 0.0);
                }
            }
        }
        for c in 0..self.live.len() {
            let l = &mut self.live[c];
            l.act *= (-dt / if l.hue.is_some() { 2.4 } else { 0.9 }).exp();
            if l.act < 0.03 {
                l.hue = None;
            }
            if self.board.chips[c].kind != Kind::Xtal {
                continue;
            }
            // the clock ticks out along one of its traces
            let tick = (self.clock / 4.8 + self.board.chips[c].n as f64 * 0.5).floor() as i64;
            if l.tick == Some(tick) {
                continue;
            }
            l.tick = Some(tick);
            l.act = l.act.max(0.6);
            let outs = &self.board.chips[c].outs;
            if !outs.is_empty() {
                let (t, back) = outs[tick as usize % outs.len()];
                self.send(t, back, None, 1, 0.6, 0, 0.0);
            }
        }
        // the copper lets go of its glow, coloured copper more slowly
        let (plain, tinted) = ((-dt / TAU_GLOW).exp() as f32, (-dt / 2.6).exp() as f32);
        for i in 0..self.top.len() {
            if self.glow[0][i] < 0.02 && self.glow[1][i] < 0.02 {
                continue;
            }
            for layer in 0..2 {
                self.glow[layer][i] *= if self.hue[layer].contains_key(&i) { tinted } else { plain };
            }
            if self.glow[0][i] < 0.02 && self.glow[1][i] < 0.02 {
                self.hue[0].remove(&i);
                self.hue[1].remove(&i);
            }
        }
        let moving = std::mem::take(&mut self.packs);
        for mut p in moving {
            let (was, n, layer) = (p.pos, self.board.traces[p.t].cells.len() as f64, self.board.traces[p.t].layer);
            p.pos += self.speed * dt;
            let mut k = was.ceil().max(0.0);
            while k <= (n - 1.0).min(p.pos) {
                let i = self.board.traces[p.t].cells[if p.back { (n - 1.0 - k) as usize } else { k as usize }];
                if (self.glow[layer][i] as f64) < p.power || p.colour.is_some() {
                    self.glow[layer][i] = p.power as f32;
                    match p.colour {
                        Some(c) => self.hue[layer].insert(i, c),
                        None => self.hue[layer].remove(&i),
                    };
                }
                k += 1.0;
            }
            if was < n - 1.0 && p.pos >= n - 1.0 {
                self.arrive(p.t, p.back, p.colour, p.n, p.power, p.hops);
            }
            if p.pos < n + p.n as f64 {
                self.packs.push(p);
            }
        }
    }

    /// The chip of a waiting app in place i
    fn chip_of(&self, i: usize) -> Option<usize> {
        self.ics.get(i % self.ics.len().max(1)).copied()
    }
}

fn put(grid: &mut Grid, flash: Rgb, x: i32, y: i32, g: char, col: Rgb, k: f64, white: f64) {
    let c = scale(col, k.min(1.0));
    grid.put_at(x, y, g, if white > 0.0 { mixc(c, flash, white) } else { c });
}
fn text(grid: &mut Grid, flash: Rgb, s: &str, x: i32, y: i32, col: Rgb, k: f64, white: f64) {
    for (j, g) in s.chars().enumerate() {
        if g != ' ' {
            put(grid, flash, x + j as i32, y, g, col, k, white);
        }
    }
}

impl Painter for Circuit {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl Circuit {
    /// Work out this frame and draw it to `out`. Returns the waiting app under the cursor.
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (now, apps) = (look.now, look.apps);
        let dt = self.last.map_or(0.0, |l| (now - l).clamp(0.0, 0.1));
        self.last = Some(now);
        // a message: a packet in its colour coming in from the edge of the board
        for m in &apps.messages {
            if self.sent.contains(&m.t0.to_bits()) {
                continue;
            }
            self.sent.push(m.t0.to_bits());
            if self.sent.len() > 40 {
                self.sent.remove(0);
            }
            let pool: Vec<usize> = if self.board.edge.is_empty() { (0..self.board.traces.len()).collect() } else { self.board.edge.clone() };
            if pool.is_empty() {
                continue;
            }
            let t = pool[self.rnd(pool.len())];
            self.send(t, false, Some(rgb64(m.colour)), 8, 1.4, 2, 0.0);
        }
        self.step(dt);

        let (flash, ink, white) = (apps.flash(now) as f64, self.ph.ink, self.ph.flash);
        let (clock, busy) = (self.clock, self.busy);
        self.grid.clear();
        let boost = 1.0 + 1.6 * flash;
        for &(i, s, k) in &self.rest {
            let k = k * boost;
            self.grid.put_slot(i, s, ink[0] * k, ink[1] * k, ink[2] * k);
        }
        for i in 0..self.top.len() {
            let layer = if self.top[i] { 0 } else { 1 };
            let (s, g) = (self.glyph[layer][i], self.glow[layer][i] as f64);
            if s == 0 || g <= 0.03 || (self.glow[0][i] < 0.02 && self.glow[1][i] < 0.02) {
                continue;
            }
            let k = (0.36 + if layer == 1 { 0.36 } else { 0.55 } * g).min(1.0);
            let c = self.hue[layer].get(&i).copied().unwrap_or(ink);
            self.grid.put_slot(i, s, c[0] * k, c[1] * k, c[2] * k);
        }
        // the packets themselves: bits, the first one brightest
        for p in &self.packs {
            let t = &self.board.traces[p.t];
            let n = t.cells.len() as i64;
            for k in (0..p.n.min(n as usize)).rev() {
                let j = p.pos.floor() as i64 - k as i64;
                if j < 0 || j >= n {
                    continue;
                }
                let i = t.cells[if p.back { n - 1 - j } else { j } as usize];
                let f = 1.0 - 0.6 * (k as f64 / p.n as f64);
                if t.layer == 1 && self.top[i] {
                    continue; // underneath
                }
                self.grid.put(i, p.bits[k], mixc(scale(p.colour.unwrap_or(ink), 0.5 + 0.5 * f), white, if p.colour.is_some() { 0.35 } else { 0.6 } * f));
            }
        }
        for ci in 0..self.board.chips.len() {
            let app = apps.waiting.iter().find(|a| self.chip_of(a.i) == Some(ci));
            let c = &self.board.chips[ci];
            let col = match app {
                Some(a) => rgb64(a.colour),
                None => self.live[ci].hue.unwrap_or(ink),
            };
            let k = self.live[ci].act.max(app.map_or(0.0, |a| 0.55 * apps.lit(a, now) as f64)).max(0.5 * flash);
            let e = 0.4 + 0.55 * k;
            let grid = &mut self.grid;
            for x in c.x..c.x + c.w {
                let g = if x == c.x || x == c.x + c.w - 1 { '+' } else { '-' };
                put(grid, white, x, c.y, g, col, e, 0.0);
                put(grid, white, x, c.y + c.h - 1, g, col, e, 0.0);
            }
            for y in c.y + 1..c.y + c.h - 1 {
                put(grid, white, c.x, y, '|', col, e, 0.0);
                put(grid, white, c.x + c.w - 1, y, '|', col, e, 0.0);
            }
            text(grid, white, &c.name, c.x + 1, c.y, col, 0.4 + 0.4 * k, 0.0);
            let l = &mut self.live[ci];
            match c.kind {
                Kind::Xtal => text(grid, white, "16.000MHZ", c.x + 2, c.y + 1, col, 0.35 + 0.55 * k, 0.0),
                Kind::Header => text(grid, white, "o o o o o o o o o o o", c.x + 2, c.y + 1, col, 0.32 + 0.5 * k, 0.0),
                Kind::Ic => {
                    // its part number, or the waiting app's name
                    let name: String = match app {
                        Some(a) => a.source.to_uppercase().chars().filter(|g| g.is_ascii_uppercase() || g.is_ascii_digit()).collect(),
                        None => c.label.to_string(),
                    };
                    let s: String = name.chars().take((c.w - 4) as usize).collect();
                    let two = c.h > 5;
                    text(grid, white, &s, c.x + ((c.w - s.len() as i32) >> 1), c.y + (c.h >> 1) - two as i32, col, 0.45 + 0.5 * k, 0.0);
                    if two {
                        let bits: String = l.mem.iter().take((c.w - 6) as usize).map(|&m| if m > 7 { '1' } else { '0' }).collect();
                        text(grid, white, &bits, c.x + 3, c.y + (c.h >> 1) + 1, col, 0.18 + 0.5 * k, 0.0);
                    }
                    let on = if app.is_some() { (clock * 3.8).sin() > -0.2 } else { l.act > 0.25 };
                    put(grid, white, c.x + c.w - 3, c.y + 1, '*', col, if on { 1.0 } else { 0.2 }, if on { 0.3 } else { 0.0 });
                    put(grid, white, c.x + 2, c.y + 1, 'o', col, 0.35, 0.0);
                }
                // a field of bits
                Kind::Ram => {
                    for y in 1..c.h - 1 {
                        for x in 2..c.w - 2 {
                            let m = l.mem[(y * c.w + x) as usize];
                            let g = if m > 11 { '#' } else if m > 7 { ':' } else { '.' };
                            put(grid, white, c.x + x, c.y + y, g, col, if m > 11 { 0.24 } else { 0.13 } + 0.6 * k * (m as f64 / 15.0), 0.0);
                        }
                    }
                    text(grid, white, "RAM", c.x + c.w - 6, c.y, col, 0.4 + 0.4 * k, 0.0);
                }
                // registers, and cores that switch now and then
                Kind::Cpu => {
                    let regs = (c.h - 4) as usize;
                    let at = (clock * 2.0).floor() as usize % regs.max(1);
                    for y in 0..regs {
                        let on = y == at;
                        if on && l.reg != Some(at) {
                            l.reg = Some(at);
                            let i = y * 8 + (self.rand.next() * 8.0).floor() as usize;
                            let v = (self.rand.next() * 16.0).floor() as u8;
                            if i < l.mem.len() {
                                l.mem[i] = v;
                            }
                        }
                        let row = c.y + 2 + y as i32;
                        text(grid, white, &format!("R{}", HEX[y % 16]), c.x + 3, row, col, 0.24 + 0.3 * k, 0.0);
                        let word: String = l.mem.iter().skip(y * 8).take(8).map(|&m| HEX[m as usize]).collect();
                        text(grid, white, &word, c.x + 6, row, col, if on { 0.75 } else { 0.27 + 0.4 * k }, if on { 0.2 } else { 0.0 });
                    }
                    let (bw, bh) = (9, 4);
                    let mut n = 0usize;
                    let mut y = c.y + 2;
                    while y + bh <= c.y + c.h - 1 {
                        let mut x = c.x + 18;
                        while x + bw <= c.x + c.w - 2 {
                            let busy_now = (clock * (0.22 + (n % 5) as f64 * 0.06) + n as f64 * 2.4).sin().max(0.0).powi(if busy { 3 } else { 9 });
                            for b in 0..bh {
                                for a in 0..bw {
                                    let m = l.mem[(n * 37 + (b * bw + a) as usize) % l.mem.len()];
                                    let flat = b == 0 || b == bh - 1;
                                    let edge = flat || a == 0 || a == bw - 1;
                                    let g = if flat { '-' } else if edge { '|' } else { BLANK[(m >> 1) as usize] };
                                    put(grid, white, x + a, y + b, g, col, if edge { 0.2 } else { 0.16 } + (0.55 * busy_now + 0.3 * k) * (0.4 + m as f64 / 25.0), 0.0);
                                }
                            }
                            if busy_now > 0.4 && self.rand.next() < 0.2 {
                                let i = (n * 37 + (self.rand.next() * 36.0).floor() as usize) % l.mem.len();
                                l.mem[i] = (self.rand.next() * 16.0).floor() as u8;
                            }
                            x += bw + 1;
                            n += 1;
                        }
                        y += bh + 1;
                    }
                    text(grid, white, "AG-64 PROCESSOR", c.x + ((c.w - 15) >> 1), c.y, col, 0.55 + 0.4 * k, 0.0);
                }
            }
        }
        let d = self.grid.dims();
        self.grid.draw_to(out, look.t as f32);

        // the waiting app whose chip the cursor is on: anywhere on the chip, or a little beside it
        let (px, py) = look.cursor?;
        let (x, y) = ((px / d.cw) as f64, (py / d.ch) as f64);
        apps.waiting
            .iter()
            .find(|a| {
                self.chip_of(a.i).is_some_and(|c| {
                    let c = &self.board.chips[c];
                    x > c.x as f64 - 2.0 && x < (c.x + c.w) as f64 + 2.0 && y > c.y as f64 - 1.0 && y < (c.y + c.h) as f64 + 1.0
                })
            })
            .map(|a| a.source.clone())
    }
}
