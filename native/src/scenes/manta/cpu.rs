//! The manta's points on the CPU: manta.wgsl's, with everything that stays the
//! same worked out once. Each frame its skin is bent and turned at the crossings
//! of a net, and every point looks up its place between them; what the beat and
//! the marks do depends only on how far out along the wings a point is, so that
//! is a table too. Keep the two in step.

use std::f32::consts::{PI, TAU};

use super::{BACK, BAND, BEAT, Line, POINTS, Pose, Rgb, SPECKS, back, front, thick};
use crate::cpu::fast::sin;
use crate::cpu::in_bands;
use crate::noise::{hash3, smooth};
use crate::scenes::lumen::{Sheet, add_up, gauss, lump};

/// The net over one side of its skin: from wingtip to wingtip, and front to back (closer together at both edges)
const ACROSS: usize = 161;
const DOWN: usize = 33;
/// The table along the wings
const ALONG: usize = 1024;

/// A crossing of the net: its place on the screen, how side on the skin is there, how much nearness brightens it
type Knot = [f32; 4];

/// A point of its skin
struct Pore {
    /// the net's crossing before it (over both sides), and how far on to the next it is
    knot: u32,
    fx: f32,
    fy: f32,
    /// its place in the table along the wings
    along: u32,
    col: Rgb,
    skin: f32,
    /// its light (over `skin`): always there; for each bit of rim; of running light; of both; of the heart
    still: f32,
    rim: f32,
    run: f32,
    heart: f32,
    rib: f32,
    /// how far to the running light's colour it always is
    pale: f32,
    /// how much it takes a waiting app's colour
    held: f32,
}
struct Speck {
    x: f32,
    y: f32,
    near: f32,
    light: f32,
}
struct Spark {
    s: f32,
    u: f32,
    ago: f32,
    off: [f32; 3],
    twinkle: f32,
    col: Rgb,
    light: f32,
}
struct Whip {
    l: f32,
    off: [f32; 2],
    light: f32,
}
struct Horn {
    x: f32,
    y: f32,
    z: f32,
    col: Rgb,
    light: f32,
}

/// What marks do to a point so far along the wings: its colour becomes `keep` of itself
/// and `add`; its light `times` itself and `more` of its skin
#[derive(Clone, Copy)]
struct Marked {
    keep: f32,
    add: Rgb,
    times: f32,
    more: f32,
}
/// So far along the wings: the running light there, and what waiting apps and messages do
struct Place {
    run: f32,
    waiting: Marked,
    message: Marked,
}

pub struct Skin {
    colours: [Rgb; 3],
    pores: Vec<Pore>,
    specks: Vec<Speck>,
    sparks: Vec<Spark>,
    tail: Vec<Whip>,
    horns: Vec<Horn>,
    net: Vec<Knot>,
    /// the net's lines across the wing and its rows, each with a little before and after it
    lines: Vec<[Line; 3]>,
    rows: Vec<[(f32, f32); 3]>,
    cells: Vec<Rgb>,
}

fn blend(a: Rgb, b: Rgb, k: f32) -> Rgb {
    [0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * k)
}
fn sq(x: f32) -> f32 {
    x * x
}

impl Skin {
    pub fn new(&[body, tip, bright]: &[Rgb; 3]) -> Skin {
        let lines = (0..ACROSS).map(|n| n as f32 / (ACROSS - 1) as f32 * 2.0 - 1.0).map(|u| [(u - 0.012).max(-1.0), u, (u + 0.012).min(1.0)].map(Line::new)).collect();
        let rows = (0..DOWN).map(|n| 0.5 - 0.5 * (n as f32 / (DOWN - 1) as f32 * PI).cos()).map(|v| [(v - 0.012).max(0.0), v, (v + 0.012).min(1.0)].map(|v| (v, thick(v)))).collect();
        let mut all = Skin { colours: [body, tip, bright], pores: Vec::new(), specks: Vec::new(), sparks: Vec::new(), tail: Vec::new(), horns: Vec::new(), net: vec![[0.0; 4]; 2 * ACROSS * DOWN], lines, rows, cells: Vec::new() };
        for i in 0..POINTS as i32 {
            let (a, b, c) = (hash3(i, 1, 0), hash3(i, 2, 0), hash3(i, 3, 0));
            if i < SPECKS as i32 {
                let near = 0.4 + 0.6 * c;
                all.specks.push(Speck { x: a, y: b, near, light: 0.05 + 0.16 * near * near * hash3(i, 4, 0) });
                continue;
            }
            match i % 40 {
                3 => {
                    let (ago, s, one) = (7.0 * b * b, 1.0 - 0.45 * c * c, hash3(i, 8, 0));
                    let loose = 0.012 + 0.018 * ago;
                    all.sparks.push(Spark {
                        s,
                        u: if i / 40 % 2 == 0 { s } else { -s },
                        ago,
                        off: [loose * gauss(i, 4), loose * gauss(i, 5), loose * gauss(i, 6)],
                        twinkle: a * 50.0,
                        col: blend(tip, bright, 0.5 * (-ago).exp()),
                        light: 7.8 * one * one * one * (-ago / 2.2).exp() * smooth(0.55, 1.0, s),
                    });
                }
                0 => all.tail.push(Whip { l: a, off: [0.0025 * gauss(i, 4), 0.0025 * gauss(i, 5)], light: (1.0 - 0.9 * a) * (0.55 + 0.45 * (a * 90.0).cos()) }),
                1 => {
                    let side = if b < 0.5 { -1.0 } else { 1.0 };
                    let w = 0.05 * (1.0 - 0.85 * a) * (2.0 * c - 1.0);
                    let roll = 1.9 * a;
                    all.horns.push(Horn {
                        x: side * (0.15 + 0.05 * roll.sin() - 0.075 * a * a) + w * roll.cos(),
                        y: -0.09 * a * a + 0.6 * w * roll.sin(),
                        z: 0.36 + 0.24 * (0.85 * roll).sin(),
                        col: blend(body, tip, 0.25 + 0.65 * a),
                        light: 0.3 + 0.95 * sq(sq(2.0 * c - 1.0)) + 0.5 * a * a,
                    });
                }
                _ => {
                    let (u, v) = (2.0 * a - 1.0, b);
                    let s = u.abs().max(1e-5);
                    let top = (1 - i % 2) as f32;
                    let chord = (front(s) - back(s)) / 0.6;
                    let lead = (-v * chord / 0.035).exp();
                    let trail = (-(1.0 - v) * chord / 0.03).exp();
                    let rib = (0.5 + 0.5 * (v * 62.8).cos()).powf(9.0) * smooth(0.14, 0.4, s) * (0.35 + 0.65 * sq(0.5 + 0.5 * (s * 120.0 + (v * 10.0 + 0.5).floor() * 2.4).cos()));
                    let cloudy = lump(u * 5.0 + 20.0, v * 4.0, 2.0 * top + 2.0);
                    let hook = top * (-sq((v - 0.2 - 1.6 * sq(s - 0.16)) / 0.035)).exp() * smooth(0.05, 0.1, s) * (1.0 - smooth(0.2, 0.36, s));
                    let spine = top * (-sq(s / (0.034 - 0.02 * v))).exp() * smooth(0.1, 0.32, v) * (1.0 - smooth(0.4, 1.0, v)) * (0.35 + 0.65 * sq(0.5 + 0.5 * (v * 70.0).cos()));
                    let (gx, gy) = (a * (ACROSS - 1) as f32, (1.0 - 2.0 * v).clamp(-1.0, 1.0).acos() / PI * (DOWN - 1) as f32);
                    let (kx, ky) = ((gx as usize).min(ACROSS - 2), (gy as usize).min(DOWN - 2));
                    all.pores.push(Pore {
                        knot: ((top as usize * ACROSS + kx) * DOWN + ky) as u32,
                        fx: gx - kx as f32,
                        fy: gy - ky as f32,
                        along: along(u) as u32,
                        col: blend(body, tip, smooth(0.15, 0.95, s)),
                        skin: chord * (0.6 + 0.8 * c),
                        still: 0.012 + 0.07 * cloudy * cloudy + 0.75 * rib + 0.8 * hook + 0.95 * spine + 2.0 * lead + 0.9 * trail,
                        rim: 0.6 * (0.5 + cloudy),
                        run: 0.06 + 2.0 * rib + trail,
                        heart: top * (-sq(s / 0.07) - sq((v - 0.36) / 0.16)).exp(),
                        rib,
                        pale: 0.45 * lead + 0.5 * hook + 0.5 * spine,
                        held: (-0.6 * v * chord / BACK as f32).exp(),
                    });
                }
            }
        }
        // neighbours on the net are neighbours on the screen: in this order they are near in memory too
        all.pores.sort_by_key(|p| p.knot);
        all
    }

    /// Every cell's light (points.rs `first`: a cell's size and the grid; `x`: manta.wgsl x[1..])
    pub fn light(&mut self, first: [f32; 4], pose: &Pose, x: &[[f32; 4]]) -> &[Rgb] {
        let Skin { colours: [body, _, bright], pores, specks, sparks, tail, horns, net, lines, rows, cells } = self;
        let (body, bright) = (*body, *bright);
        let [t, _, gain, flash] = x[0];
        let (aspect, beat) = (x[2][3], pose.beat);
        let shine = gain * (1.0 + 0.8 * flash);
        in_bands(net, DOWN, |from, band| {
            for (n, knot) in band.iter_mut().enumerate() {
                *knot = crossing(pose, &lines[(from + n / DOWN) % ACROSS], &rows[n % DOWN], if from + n / DOWN < ACROSS { -1.0 } else { 1.0 });
            }
        });
        let places: Vec<Place> = (0..ALONG).map(|n| place(n as f32 / (ALONG - 1) as f32 * 2.0 - 1.0, beat, &x[8..])).collect();
        let pulse = 0.75 + 0.25 * beat.cos();
        let put = |sheet: &mut Sheet, x: f32, y: f32, at: &Marked, col: Rgb, e: f32| {
            sheet.put(x, y, [0, 1, 2].map(|j| (col[j] * at.keep + at.add[j]) * e * shine));
        };
        // the points that are not on the net
        let free = |sheet: &mut Sheet, p: [f32; 3], at: &Marked, col: Rgb, e: f32| {
            let q = pose.turned(p);
            let (sx, sy) = pose.seen(q);
            put(sheet, sx, sy, at, col, e * at.times * (1.0 + 0.22 * q[2]));
        };
        let middle = &places[along(0.0)].message;
        let shoulder = pose.flap(0.12, 0.0);
        let lens = [pores.len(), specks.len(), sparks.len(), tail.len(), horns.len()];
        add_up(first, lens.iter().sum(), cells, |range, sheet| {
            // this thread's share of the kind numbered `k`
            let part = |k: usize| {
                let from: usize = lens[..k].iter().sum();
                range.start.clamp(from, from + lens[k]) - from..range.end.clamp(from, from + lens[k]) - from
            };
            for p in &pores[part(0)] {
                let k = p.knot as usize;
                let (a, b, c, d) = (&net[k], &net[k + 1], &net[k + DOWN], &net[k + DOWN + 1]);
                let [sx, sy, rim, near] = [0, 1, 2, 3].map(|j| {
                    let (l, r) = (a[j] + (b[j] - a[j]) * p.fy, c[j] + (d[j] - c[j]) * p.fy);
                    l + (r - l) * p.fx
                });
                let at = &places[p.along as usize];
                let heart = p.heart * pulse;
                let e = p.skin * (p.still + p.rim * rim + at.run * (p.run + 0.45 * rim) + 0.65 * heart);
                let pale = (0.6 * at.run * (p.rib + rim) + p.pale + 0.55 * heart).clamp(0.0, 0.85);
                let (w, m) = (&at.waiting, &at.message);
                let (keep, times) = (1.0 + (w.keep - 1.0) * p.held, 1.0 + (w.times - 1.0) * p.held);
                let col = blend(p.col, bright, pale);
                let col = [0, 1, 2].map(|j| col[j] * keep + w.add[j] * p.held);
                put(sheet, sx, sy, m, col, (e * times + p.skin * w.more * p.held) * m.times * near);
            }
            for s in &specks[part(1)] {
                let (x, y) = (s.x + t * 0.006 * s.near, s.y + t * 0.0085 * s.near);
                sheet.put((x - x.floor()) * aspect, y - y.floor(), body.map(|v| v * s.light));
            }
            for s in &sparks[part(2)] {
                let then = pose.swing * s.s.powf(1.55) * sin(beat - TAU / BEAT as f32 * s.ago - 1.5 * s.s) + 0.05 * s.s;
                let p = [0.95 * s.u + s.off[0], then + s.off[1], back(s.s) - 0.135 * s.ago + s.off[2]];
                free(sheet, p, &places[along(s.u)].message, s.col, s.light * (0.7 + 0.3 * sin(t * 2.0 + s.twinkle)));
            }
            for w in &tail[part(3)] {
                let p = [0.16 * w.l * sin(t * 0.31 - 2.6 * w.l) + w.off[0], -0.2 * w.l * pose.swing * sin(beat - 2.6 * w.l) + w.off[1], -0.56 - 0.76 * w.l];
                free(sheet, p, middle, body, w.light);
            }
            for h in &horns[part(4)] {
                free(sheet, [h.x, shoulder + h.y, h.z], middle, h.col, h.light);
            }
        })
    }
}

/// Where in the table along the wings `u` is
fn along(u: f32) -> usize {
    ((u * 0.5 + 0.5) * (ALONG - 1) as f32 + 0.5) as usize
}

/// A crossing of the net, of a line across the wing and a row along it; `side` 1 on the top, -1 on the belly
fn crossing(pose: &Pose, line: &[Line; 3], row: &[(f32, f32); 3], side: f32) -> Knot {
    let at = |l: usize, r: usize| pose.bent(&line[l], row[r].0, side * row[r].1);
    let less = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let [ax, ay, az] = less(at(2, 1), at(0, 1));
    let [bx, by, bz] = less(at(1, 2), at(1, 0));
    let n = [ay * bz - az * by, az * bx - ax * bz + 1e-7, ax * by - ay * bx];
    let long = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let rim = (1.0 - (pose.turned(n)[2] / long).abs()).max(0.0).powf(2.4);
    let q = pose.turned(at(1, 1));
    let (x, y) = pose.seen(q);
    [x, y, rim, 1.0 + 0.22 * q[2]]
}

/// What the running light and the marks (two rows each) do at `u`
fn place(u: f32, beat: f32, marks: &[[f32; 4]]) -> Place {
    let s = u.abs();
    let far = beat / TAU + 0.1;
    let run = (-sq((s - (far - far.floor()) * 1.7 + 0.15) / 0.16)).exp() * (1.0 - 0.4 * s);
    let none = Marked { keep: 1.0, add: [0.0; 3], times: 1.0, more: 0.0 };
    let mut at = Place { run, waiting: none, message: none };
    for m in marks.chunks_exact(2) {
        let ([place, kind, ..], hue) = (m[0], m[1]);
        let (k, on) = if kind > 0.5 {
            let d = place - s;
            let k = (smooth(-0.04, 0.1, d) * (-d.max(0.0) / 1.3).exp() * hue[3]).min(1.0);
            at.message.times *= 1.0 + 0.7 * k;
            (k, &mut at.message)
        } else {
            let k = ((-sq((u - place) / BAND as f32)).exp() * hue[3]).min(1.0);
            at.waiting.times *= 1.0 + 0.9 * k;
            at.waiting.more = at.waiting.more * (1.0 + 0.9 * k) + 0.2 * k;
            (k, &mut at.waiting)
        };
        let mix = (1.25 * k).min(1.0);
        on.keep *= 1.0 - mix;
        on.add = blend(on.add, [hue[0], hue[1], hue[2]], mix);
    }
    at
}
