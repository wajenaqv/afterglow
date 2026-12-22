//! Caustics on the CPU: caustics_net.wgsl and caustics.wgsl in Rust (keep them
//! in step). The mesh is the same; instead of drawing its triangles finely and
//! averaging, each square of it shares its light out over the cells it lands on.

use super::{Field, Lit, Scene, Tone, U, gauss, rgb};
use crate::cpu::{fast, in_bands, threads};
use crate::gpu::Dims;
use crate::noise::{smooth, vnq};
use crate::scenes::sheen::caustics::{RIPPLES, WAVES, mesh};

/// caustics.wgsl's look
pub const SCENE: Scene = Scene {
    tone: Tone { wash: 0.5, wexp: 1.7, wpow: 1.15, lift: 0.25, t0: 0.07, gain: 2.6, base: 0.0, white: 0.25, dice: 0.3, jscale: 0.36363636, eq: 0, by_tone: false, specks: 0.5, dither: true },
    field: None,
    cells: Some(floor),
    light,
};

/// How far the three colours fall (caustics_net.wgsl `fall`), and the faint net
const FALL: [f32; 3] = [0.965, 1.0, 1.035];
const FALL_UNDER: f32 = 1.25;

/// How strong the breeze is at `e` from the middle of its patch (sheen/caustics.rs BREEZE)
fn breeze(e: [f32; 2], g: [f32; 4]) -> f32 {
    if g[3] <= 0.0 {
        return 0.0;
    }
    let (s, c) = g[2].sin_cos();
    let b = e[1] * c - e[0] * s;
    let a = e[0] * c + e[1] * s + 0.07 * fast::sin(9.0 * b + 2.0 * g[2]) + 0.04 * fast::sin(21.0 * b);
    let (p, q) = (a / if a > 0.0 { 0.16 } else { 0.46 }, b / 0.55);
    g[3] * gauss(p * p + q * q)
}

/// One row of the mesh
#[derive(Default)]
struct Row {
    /// the push, screen heights: the net's x and y, the faint net's
    d: [Vec<f32>; 4],
    /// the breeze's strength at each corner
    breeze: Vec<f32>,
}

/// What one cell of the floor gets
#[derive(Clone, Copy, Default)]
pub struct Floor {
    /// the net in red, green and blue, and the faint net underneath
    net: [f32; 4],
    /// the square root of the net's light: the lines' way is read off how this changes
    lum: f32,
    /// how much sun gets past the clouds (more in the breeze), and the pool of light's fade to the edges
    sun: f32,
    lamp: f32,
}

/// Cells between two places the clouds and the lamp are worked out (both change slowly; straight between)
const APART: usize = 8;

/// Every cell of the floor
fn floor(u: &U, d: &Dims) -> Vec<Floor> {
    let light = net(u, d);
    let cols = u.grid.0;
    let pix = [d.cw / d.h, d.ch / d.h];
    let mut out = vec![Floor::default(); light.len()];
    in_bands(&mut out, cols, |r0, band| {
        for (i, line) in band.chunks_mut(cols).enumerate() {
            let r = r0 + i;
            let y = (r as f32 + 0.5) * pix[1];
            let at = |k: usize| {
                let p = [((k * APART) as f32 + 0.5) * pix[0], y];
                (cloud(p, u.t), lamp(u, p))
            };
            let mut next = at(0);
            for (k, some) in line.chunks_mut(APART).enumerate() {
                let here = next;
                next = at(k + 1);
                for (j, o) in some.iter_mut().enumerate() {
                    let c = k * APART + j;
                    let f = j as f32 / APART as f32;
                    let gust = if u.p[0][3] > 0.0 { breeze([(c as f32 + 0.5) * pix[0] - u.p[0][0], y - u.p[0][1]], u.p[0]) } else { 0.0 };
                    let net = light[r * cols + c];
                    *o = Floor { net, lum: ((net[0] + net[1] + net[2]) * 0.3333).sqrt(), sun: (here.0 + (next.0 - here.0) * f) * (1.0 + 0.45 * gust), lamp: here.1 + (next.1 - here.1) * f };
                }
            }
        }
    });
    out
}

/// The pool of light, dying away towards the edges
fn lamp(u: &U, p: [f32; 2]) -> f32 {
    let tall = u.aspect < 1.0;
    let vx = (p[0] - (if tall { 0.5 } else { 0.6 } * u.aspect + 0.04 * (u.t * 0.05).sin())) / (if tall { 0.8 } else { 0.56 } * u.aspect);
    let vy = (p[1] - 0.54) / 0.74;
    (-1.25 * (vx * vx + vy * vy).powf(1.3)).exp()
}

/// The light on every cell: the net in red, green and blue, the faint net underneath
fn net(u: &U, d: &Dims) -> Vec<[f32; 4]> {
    let m = mesh(d);
    let [nx, ny] = m.corners;
    let (cols, rows) = (d.cols as usize, d.rows as usize);
    let (cell_w, cell_h) = (d.cw / d.h, d.ch / d.h);
    // a wave at (x, y) is cos(kx x) cos(ky y + phase) - sin(kx x) sin(ky y + phase):
    // the parts that depend on x are worked out once for all rows
    let across: Vec<(Vec<f32>, Vec<f32>)> = u.water.iter().map(|w| (0..nx).map(|i| (w[0] * (m.from[0] + i as f32 * m.step)).sin_cos()).map(|(s, c)| (c, s)).unzip()).collect();
    let lively: Vec<f32> = (0..nx).map(|i| 0.3 * (1.9 * (m.from[0] + i as f32 * m.step) + 0.031 * u.t).sin()).collect();
    let shimmer: Vec<f32> = (0..nx).map(|i| 0.5 * (3.1 * (m.from[0] + i as f32 * m.step) - 0.21 * u.t).sin()).collect();
    let bend = |j: usize, row: &mut Row| {
        let y = m.from[1] + j as f32 * m.step;
        for v in &mut row.d {
            v.clear();
            v.resize(nx, 0.0);
        }
        let mut wave = |i: usize, out: usize| {
            let [kx, ky, push, phase] = u.water[i];
            let k = kx.hypot(ky);
            let (s, c) = (ky * y + phase).sin_cos();
            let (xc, xs) = &across[i];
            for (axis, way) in [kx / k * push, ky / k * push].into_iter().enumerate() {
                let (a, b) = (way * c, way * s);
                let line = &mut row.d[out + axis];
                for ((o, xc), xs) in line.iter_mut().zip(xc).zip(xs) {
                    *o += a * xc - b * xs;
                }
            }
        };
        for i in 0..WAVES {
            wave(i, 0);
            wave(WAVES + i, 2);
        }
        // the water is livelier in some places than others, and that wanders
        let down = (2.3 * y - 0.023 * u.t + 1.0).sin();
        for line in &mut row.d {
            for (o, l) in line.iter_mut().zip(&lively) {
                *o *= 0.85 + l * down;
            }
        }
        // the shimmer: fine ripples from every side, stronger here than there
        let down = (3.7 * y + 0.17 * u.t).sin();
        for i in 2 * WAVES + RIPPLES..2 * WAVES + 2 * RIPPLES {
            let [kx, ky, push, phase] = u.water[i];
            let k = kx.hypot(ky);
            let (s, c) = (ky * y + phase).sin_cos();
            let (xc, xs) = &across[i];
            for (axis, way) in [kx / k * push, ky / k * push].into_iter().enumerate() {
                for (((o, xc), xs), here) in row.d[axis].iter_mut().zip(xc).zip(xs).zip(&shimmer) {
                    *o += way * (0.7 + here * down) * (c * xc - s * xs);
                }
            }
        }
        // the breeze: fine ripples running with it, and the big waves a little steeper
        let gust = u.p[0];
        if gust[3] > 0.0 {
            row.breeze.clear();
            row.breeze.extend((0..nx).map(|i| breeze([m.from[0] + i as f32 * m.step - gust[0], y - gust[1]], gust)));
            let g = std::mem::take(&mut row.breeze);
            for line in &mut row.d[..2] {
                for (o, g) in line.iter_mut().zip(&g) {
                    *o *= 1.0 + 0.2 * g;
                }
            }
            for i in 0..RIPPLES {
                let [kx, ky, push, phase] = u.water[2 * WAVES + i];
                let k = kx.hypot(ky);
                let (s, c) = (ky * y + phase).sin_cos();
                let (xc, xs) = &across[2 * WAVES + i];
                for n in 0..nx {
                    let v = push / k * g[n] * (c * xc[n] - s * xs[n]);
                    row.d[0][n] += kx * v;
                    row.d[1][n] += ky * v;
                }
            }
            row.breeze = g;
        }
        for a in u.at {
            let ey = y - a[1];
            // past this a reaction no longer shows
            let reach = if a[2] > 0.0 { a[2] + 0.28 } else { 0.5 };
            if ey.abs() > reach {
                continue;
            }
            let corner = |x: f32| ((x - m.from[0]) / m.step).clamp(0.0, nx as f32) as usize;
            for n in corner(a[0] - reach)..corner(a[0] + reach) {
                let ex = m.from[0] + n as f32 * m.step - a[0];
                let r = ex.hypot(ey) + 1e-4;
                if a[2] > 0.0 {
                    let q = (r - a[2]) / 0.07;
                    let k = a[3] * 0.03 * gauss(q * q) * fast::sin(48.0 * (r - a[2])) / r;
                    for (line, e) in row.d.iter_mut().zip([ex, ey, ex, ey]) {
                        line[n] += e * k;
                    }
                } else {
                    let k = a[3] * 0.8 * gauss(r * r / 0.02);
                    for (line, e) in row.d.iter_mut().zip([ex, ey, ex, ey]) {
                        line[n] = line[n] * (1.0 - k) - e * k;
                    }
                }
            }
        }
    };
    // the strips of the mesh are shared out between threads, each adding into its own copy of the cells
    let (n, parts, strips) = (cols * rows, threads(), ny - 1);
    let mut cells = vec![[0.0f32; 4]; n * parts];
    // the light of one square of the mesh, in cells' worth
    let whole = m.step * m.step / (cell_w * cell_h);
    in_bands(&mut cells, n, |first, band| {
        let (mut top, mut low) = (Row::default(), Row::default());
        for (k, mine) in band.chunks_mut(n).enumerate() {
            let part = first + k;
            let (from, to) = (strips * part / parts, strips * (part + 1) / parts);
            bend(from, &mut low);
            for j in from..to {
                std::mem::swap(&mut top, &mut low);
                bend(j + 1, &mut low);
                let y = m.from[1] + j as f32 * m.step;
                // where corner i of the upper or lower row lands, in cells, for one colour
                let lands = |row: &Row, i: usize, y: f32, net: usize, fall: f32| {
                    let x = m.from[0] + i as f32 * m.step;
                    [(x + row.d[net][i] * fall) / cell_w, (y + row.d[net + 1][i] * fall) / cell_h]
                };
                for (colour, (net, fall)) in [(0, FALL[0]), (0, FALL[1]), (0, FALL[2]), (2, FALL_UNDER)].into_iter().enumerate() {
                    let mut left = [lands(&top, 0, y, net, fall), lands(&low, 0, y + m.step, net, fall)];
                    for i in 1..nx {
                        let right = [lands(&top, i, y, net, fall), lands(&low, i, y + m.step, net, fall)];
                        share([left[0], right[0], left[1], right[1]], whole, colour, mine, cols, rows);
                        left = right;
                    }
                }
            }
        }
    });
    let (sum, rest) = cells.split_at_mut(n);
    for other in rest.chunks(n) {
        for (a, b) in sum.iter_mut().zip(other) {
            for j in 0..4 {
                a[j] += b[j];
            }
        }
    }
    cells.truncate(n);
    cells
}

/// Share one square's light out over the cells it lands on. `p`: its corners
/// (top left, top right, bottom left, bottom right) in cells. Stretched over
/// several cells it is cut into four first, or its shape would show as a block.
#[inline]
fn share(p: [[f32; 2]; 4], light: f32, colour: usize, cells: &mut [[f32; 4]], cols: usize, rows: usize) {
    let half = half_box(&p);
    // (the faint net is too soft for it to matter)
    if colour == 3 || (half[0] < SPLIT && half[1] < SPLIT) {
        return spread(&p, half, light, colour, cells, cols, rows);
    }
    let mid = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    let (top, low) = (mid(p[0], p[1]), mid(p[2], p[3]));
    let (left, right, centre) = (mid(p[0], p[2]), mid(p[1], p[3]), mid(top, low));
    for q in [[p[0], top, left, centre], [top, p[1], centre, right], [left, centre, p[2], low], [centre, right, low, p[3]]] {
        spread(&q, half_box(&q), light * 0.25, colour, cells, cols, rows);
    }
}
/// Half as wide or tall as this, in cells, and a square is cut into four
const SPLIT: f32 = 1.5;

/// Half the width and height of the box a piece is spread over: a box with the
/// same spread each way as the piece itself (its two sides', added as squares)
#[inline]
fn half_box(q: &[[f32; 2]; 4]) -> [f32; 2] {
    [0, 1].map(|a| (0.5 * ((q[1][a] - q[0][a]).powi(2) + (q[2][a] - q[0][a]).powi(2)).sqrt()).max(0.02))
}

/// A piece's light, evenly over the box round its middle
#[inline]
fn spread(q: &[[f32; 2]; 4], half: [f32; 2], light: f32, colour: usize, cells: &mut [[f32; 4]], cols: usize, rows: usize) {
    let c = [(q[0][0] + q[1][0] + q[2][0] + q[3][0]) * 0.25, (q[0][1] + q[1][1] + q[2][1] + q[3][1]) * 0.25];
    let (x0, x1, y0, y1) = (c[0] - half[0], c[0] + half[0], c[1] - half[1], c[1] + half[1]);
    if x1 <= 0.0 || y1 <= 0.0 || x0 >= cols as f32 || y0 >= rows as f32 {
        return;
    }
    let k = light / ((x1 - x0) * (y1 - y0));
    let last = |v: f32, most: usize| (v as usize).min(most - 1);
    for r in y0.max(0.0) as usize..=last(y1, rows) {
        let tall = k * (y1.min(r as f32 + 1.0) - y0.max(r as f32)).max(0.0);
        for c in x0.max(0.0) as usize..=last(x1, cols) {
            let wide = x1.min(c as f32 + 1.0) - x0.max(c as f32);
            cells[r * cols + c][colour] += tall * wide.max(0.0);
        }
    }
}

/// How much sun gets past the clouds
fn cloud(p: [f32; 2], t: f32) -> f32 {
    let x = p[0] + 0.13 * fast::sin(2.1 * p[1] + 0.02 * t);
    let n = 0.62 * vnq(1.5 * x - 0.036 * t + 40.0, 1.7 * p[1] + 0.011 * t + 40.0, 51) + 0.38 * vnq(2.9 * x - 0.022 * t + 40.0, 3.1 * p[1] - 0.027 * t + 90.0, 52);
    0.118 + (1.27 - 0.118) * smooth(0.36, 0.62, n)
}

fn light(u: &U, _: &Field, p: [f32; 2], pix: [f32; 2], c: usize, r: usize) -> Lit {
    let (cols, rows) = u.grid;
    let floor = &u.cells[r * cols + c];
    let here = floor.net;
    let m = (here[0] + here[1] + here[2]) * 0.3333;
    let line = smooth(0.7, 2.6, m);
    let hot = smooth(2.6, 7.0, m);
    let (deep, lit, top) = (rgb(u.p[1]), rgb(u.p[2]), rgb(u.p[3]));
    let k_lit = 0.09 * (m - 0.55).max(0.0) + 0.62 * line * (0.5 + 0.16 * m.min(5.0)) + 0.085 * smooth(0.7, 4.0, here[3]);
    // the crossings glint, each in its own time
    let glint = if line > 0.0 { smooth(0.62, 0.9, vnq(9.0 * p[0] + 0.5 * u.t, 9.0 * p[1] - 0.7 * u.t, 61)) } else { 0.0 };
    let k_deep = 0.3 * m + 0.08 * here[3].min(2.0);
    let mut o = [0, 1, 2].map(|j| {
        let edge = (here[j] / m.max(0.05)).clamp(0.5, 1.6);
        ((deep[j] * k_deep + lit[j] * k_lit + top[j] * 0.75 * hot) * (1.0 + (edge - 1.0) * 0.55) + (lit[j] * 0.12 * line + top[j] * 0.55 * hot) * glint) * floor.sun
    });
    // reactions
    let (mut tint, mut all, mut app) = (0.0f32, 1e-5, [0.0f32; 3]);
    for (at, cc) in u.at.iter().zip(u.c) {
        let d2 = (p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2);
        let w = cc[3]
            * if at[2] > 0.0 {
                let q = (d2.sqrt() - at[2]) / (0.06 + 0.2 * at[2]);
                gauss(q * q)
            } else {
                1.3 * gauss(d2 / 0.014)
            };
        for j in 0..3 {
            app[j] += cc[j] * w * w;
        }
        all += w * w;
        tint = tint.max(w.min(1.0));
    }
    if tint > 0.0 {
        let k = 0.1 * m + 0.95 * line + 0.05;
        for j in 0..3 {
            let to = app[j] / all * k + 0.12 * hot;
            o[j] = (o[j] + (to - o[j]) * 0.95 * tint) * (1.0 + 0.5 * tint);
        }
    }
    let k = floor.lamp.max(0.6 * tint) * (1.0 + 0.8 * u.flash);
    o = o.map(|v| v * k);
    // too dark for a character: no need to know which way its line runs
    if 0.3 * o[0] + 0.59 * o[1] + 0.11 * o[2] < 0.08 {
        return (o, [0.0, 1.0]);
    }
    // the way the lines run: across the way the light changes most, over the cells round this one
    let lum = |x: i32, y: i32| u.cells[y.clamp(0, rows as i32 - 1) as usize * cols + x.clamp(0, cols as i32 - 1) as usize].lum;
    let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
    for y in r as i32 - 1..=r as i32 + 1 {
        for x in c as i32 - 1..=c as i32 + 1 {
            let gx = (lum(x + 1, y) - lum(x - 1, y)) / pix[0];
            let gy = (lum(x, y + 1) - lum(x, y - 1)) / pix[1];
            xx += gx * gx;
            yy += gy * gy;
            xy += gx * gy;
        }
    }
    if xx + yy <= 1e-6 {
        return (o, [0.0, 1.0]);
    }
    let a = 0.5 * (2.0f32 * xy).atan2(xx - yy) + std::f32::consts::FRAC_PI_2;
    (o, [a.cos(), a.sin()])
}
