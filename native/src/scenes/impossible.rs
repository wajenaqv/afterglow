//! Impossible (src/wallpapers/impossible.js): an impossible shape as solid
//! glowing faces with dark grooves between them, and lights that run along its
//! pieces for ever. The shape is worked out once per size (which cells it
//! covers, how bright each face is there, how far along the light's loop each
//! cell is); a frame only moves the lights.

use super::night::{Flags, Grid};
use super::techy::{self, Phosphor, Rgb, rgb64};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::gpu::{Dims, FontSize, Gpu};
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::{PI, TAU};

/// strands.js fineFont: finer characters than the default
pub const FINE: FontSize = FontSize { rows: 150.0, min: 5.0, max: 7.0, line: 1.02 };

type P2 = [f64; 2];
type P3 = [f64; 3];

/// A stretch of a loop the light runs along: which loop, its place in the loop, from a to b
#[derive(Clone, Copy)]
struct Seg {
    lp: usize,
    order: i64,
    a: P2,
    b: P2,
}

/// One painted face
struct Poly {
    pts: Vec<P2>,
    tone: f64,
    /// it fades from the first point (dark) to the second (bright)
    grad: Option<[P2; 2]>,
    path: Vec<Seg>,
}

fn mid(p: P2, q: P2) -> P2 {
    [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]
}
fn dot(p: P3, q: P3) -> f64 {
    p[0] * q[0] + p[1] * q[1] + p[2] * q[2]
}
fn iso(p: P3) -> P2 {
    [(p[0] - p[1]) * 0.866, (p[0] + p[1]) * 0.5 - p[2]]
}

// ---- the shapes: faces painted in order ----

/// Penrose's triangle and its relatives: n identical pieces, each tucked under the next.
/// Side i has parallel lines k = 0 (inner) to 2 (outer).
fn penrose(n: i64, w: f64, turn: f64, tones: &[f64]) -> Vec<Poly> {
    let nf = n as f64;
    let apo = 0.42 * (PI / nf).cos() * if n == 3 { 1.12 } else { 1.0 };
    let line = |i: i64, k: f64| {
        let a = turn + PI / nf + TAU * i as f64 / nf; // the way side i faces
        [a.cos(), a.sin(), apo - (2.0 - k) * w]
    };
    // where line k of side i crosses line m of side j
    let x = |i: i64, k: f64, j: i64, m: f64| -> P2 {
        let ([a, b, c], [d, e, f]) = (line(i, k), line(j, m));
        let det = a * e - b * d;
        [(c * e - b * f) / det, (a * f - c * d) / det]
    };
    (0..n)
        .map(|i| {
            let lp = if n % 2 == 1 { 0 } else { (i % 2) as usize };
            let order = if n % 2 == 1 {
                if i % 2 == 1 { (i + n) / 2 } else { i / 2 }
            } else {
                i / 2
            };
            let (a, b, c) = (x(i, 1.5, i - 1, 1.0), x(i, 1.5, i + 1, 0.5), x(i + 1, 0.5, i + 2, 0.0));
            Poly {
                pts: vec![x(i, 2.0, i - 1, 1.0), x(i, 2.0, i + 1, 2.0), x(i + 1, 2.0, i, 1.0), x(i, 1.0, i + 1, 1.0), x(i + 1, 1.0, i + 2, 0.0), x(i + 2, 0.0, i + 1, 0.0), x(i + 1, 0.0, i, 1.0), x(i, 1.0, i - 1, 1.0)],
                tone: tones[i as usize % tones.len()],
                grad: Some([x(i, 2.0, i - 1, 1.0), x(i, 2.0, i + 1, 2.0)]), // it comes out of the dark from under the one before
                path: vec![Seg { lp, order: order * 2, a, b }, Seg { lp, order: order * 2 + 1, a: b, b: c }],
            }
        })
        .collect()
}

/// The three faces of a box that show, seen through `see`; the sides fade downwards
fn box_faces(lo: P3, hi: P3, see: &dyn Fn(P3) -> P2, path: &[Seg]) -> Vec<Poly> {
    let ([a, b, c], [d, e, f]) = (lo, hi);
    let face = |pts: [P3; 4], tone: f64, grad: Option<[P3; 2]>| Poly { pts: pts.iter().map(|&p| see(p)).collect(), tone, grad: grad.map(|g| [see(g[0]), see(g[1])]), path: path.to_vec() };
    vec![
        face([[a, b, f], [d, b, f], [d, e, f], [a, e, f]], 0.95, None),
        face([[a, e, c], [d, e, c], [d, e, f], [a, e, f]], 0.64, Some([[a, e, c], [a, e, f]])),
        face([[d, b, c], [d, e, c], [d, e, f], [d, b, f]], 0.45, Some([[d, b, c], [d, b, f]])),
    ]
}

/// A frame of a cube whose back post passes in front
fn cube() -> Vec<Poly> {
    let (w, l) = (0.17, 1.0);
    let mut beams: Vec<(P3, P3)> = Vec::new();
    for y in [0.0, l] {
        for z in [0.0, l] {
            beams.push(([0.0, y, z], [l + w, y + w, z + w]));
        }
    }
    for x in [0.0, l] {
        for z in [0.0, l] {
            beams.push(([x, 0.0, z], [x + w, l + w, z + w]));
        }
    }
    for x in [0.0, l] {
        for y in [0.0, l] {
            beams.push(([x, y, 0.0], [x + w, y + w, l + w]));
        }
    }
    // in three blocks each, so sorting them far to near is exact
    struct Block {
        a: P3,
        b: P3,
        m: P3,
        big: P3,
        d: f64,
    }
    let mut blocks = Vec::new();
    for &(m, big) in &beams {
        let ax = (0..3).find(|&k| big[k] - m[k] > w * 1.5).unwrap();
        let cuts = [m[ax], m[ax] + w, big[ax] - w, big[ax]];
        for i in 0..3 {
            let (mut a, mut b) = (m, big);
            a[ax] = cuts[i];
            b[ax] = cuts[i + 1];
            blocks.push(Block { a, b, m, big, d: a[0] + a[1] + a[2] + b[0] + b[1] + b[2] });
        }
    }
    blocks.sort_by(|p, q| p.d.total_cmp(&q.d));
    // the light walks round eight of the edges, the back post among them
    let v: Vec<P3> = [[0, 0, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1], [0, 1, 0], [1, 1, 0], [1, 0, 0]].iter().map(|p| [p[0] as f64 * l + w / 2.0, p[1] as f64 * l + w / 2.0, p[2] as f64 * l + w / 2.0]).collect();
    let walk: Vec<Seg> = (0..8).map(|i| Seg { lp: 0, order: i as i64, a: iso(v[i]), b: iso(v[(i + 1) % 8]) }).collect();
    let mids: Vec<P3> = (0..8).map(|i| [0, 1, 2].map(|k| (v[i][k] + v[(i + 1) % 8][k]) / 2.0)).collect();
    let carries = |m: P3, big: P3| -> Vec<Seg> { (0..8).filter(|&i| (0..3).all(|k| mids[i][k] >= m[k] - 0.01 && mids[i][k] <= big[k] + 0.01)).map(|i| walk[i]).collect() };
    let mut out: Vec<Poly> = blocks.iter().flat_map(|p| box_faces(p.a, p.b, &iso, &carries(p.m, p.big))).collect();
    // the back post, painted again in front of everything in its way
    let post = box_faces([0.0, 0.0, w], [w, w, l], &iso, &carries([0.0, 0.0, 0.0], [w, w, l + w]));
    for (i, mut q) in post.into_iter().skip(1).enumerate() {
        q.tone = if i > 0 { 0.66 } else { 0.95 };
        out.push(q);
    }
    out
}

/// A triangle of cubes, each in front of the next (after Reutersvard)
fn reutersvard() -> Vec<Poly> {
    let (n, s) = (4, 1.62);
    let mut pos: Vec<P3> = Vec::new();
    for i in 0..n - 1 {
        pos.push([i as f64 * s, 0.0, 0.0]);
    }
    for i in 0..n - 1 {
        pos.push([(n - 1) as f64 * s, i as f64 * s, 0.0]);
    }
    for i in 0..n - 1 {
        pos.push([(n - 1) as f64 * s, (n - 1) as f64 * s, i as f64 * s]);
    }
    let count = pos.len();
    let top = |p: P3| iso([p[0] + 0.5, p[1] + 0.5, p[2] + 0.8]);
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|&a, &b| (pos[a][0] + pos[a][1] + pos[a][2]).total_cmp(&(pos[b][0] + pos[b][1] + pos[b][2])));
    let mut cubes: Vec<Vec<Poly>> = order
        .iter()
        .map(|&i| {
            let (p, here) = (pos[i], top(pos[i]));
            let before = if i > 0 { mid(top(pos[i - 1]), here) } else { here };
            let after = if i < count - 1 { mid(here, top(pos[i + 1])) } else { here };
            box_faces(p, [p[0] + 1.0, p[1] + 1.0, p[2] + 1.0], &iso, &[Seg { lp: 0, order: i as i64 * 2, a: before, b: here }, Seg { lp: 0, order: i as i64 * 2 + 1, a: here, b: after }])
        })
        .collect();
    // where the ring closes, the near end is painted first: the far end covers it
    let last = cubes.pop().unwrap();
    let first = cubes.remove(0);
    let tail = cubes.split_off(cubes.len() - 2);
    tail.into_iter().flatten().chain(last).chain(first).chain(cubes.into_iter().flatten()).collect()
}

/// Four flights that climb all the way round and arrive where they began (after Penrose)
fn stairs() -> Vec<Poly> {
    let (w, wide, h, depth) = (0.22, 0.26, 0.1, 0.3); // tread, stair width, rise, depth
    let mut boxes: Vec<(P3, P3)> = Vec::new();
    let (mut x, mut y) = (0.0f64, 0.0f64);
    let mut add = |x0: f64, y0: f64, x1: f64, y1: f64| {
        let top = (boxes.len() + 1) as f64 * h;
        boxes.push(([x0.min(x1), y0.min(y1), top - depth], [x0.max(x1), y0.max(y1), top]));
    };
    for (dx, dy, n) in [(1, 0, 4), (0, 1, 4), (-1, 0, 1), (0, -1, 1)] {
        add(x, y, x + wide, y + wide); // the landing
        for i in 0..n {
            let (i0, i1) = (i as f64 * w, (i + 1) as f64 * w);
            if dx > 0 {
                add(x + wide + i0, y, x + wide + i1, y + wide);
            } else if dx < 0 {
                add(x - i0, y, x - i1, y + wide);
            } else if dy > 0 {
                add(x, y + wide + i0, x + wide, y + wide + i1);
            } else {
                add(x, y - i0, x + wide, y - i1);
            }
        }
        let run = wide + n as f64 * w;
        x += dx as f64 * run;
        y += dy as f64 * run;
    }
    // a lap ends shifted by m: seen along m, the end lands on the start
    let count = boxes.len();
    let m = [x, y, count as f64 * h];
    let l = dot(m, m).sqrt();
    let d = [m[0] / l, m[1] / l, m[2] / l];
    let rl = d[0].hypot(d[1]);
    let r = [-d[1] / rl, d[0] / rl, 0.0];
    let u = [d[1] * r[2] - d[2] * r[1], d[2] * r[0] - d[0] * r[2], d[0] * r[1] - d[1] * r[0]];
    let see = |p: P3| -> P2 { [dot(p, r), -dot(p, u)] };
    let tops: Vec<P2> = boxes.iter().map(|(a, b)| see([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, b[2]])).collect();
    let mut order: Vec<usize> = (0..count).collect();
    let far = |i: usize| dot(boxes[i].0, d) + dot(boxes[i].1, d);
    order.sort_by(|&p, &q| far(p).total_cmp(&far(q)));
    order
        .iter()
        .flat_map(|&i| {
            let path = [Seg { lp: 0, order: i as i64 * 2, a: mid(tops[(i + count - 1) % count], tops[i]), b: tops[i] }, Seg { lp: 0, order: i as i64 * 2 + 1, a: tops[i], b: mid(tops[i], tops[(i + 1) % count]) }];
            box_faces(boxes[i].0, boxes[i].1, &see, &path)
        })
        .collect()
}

// ---- the loops the light runs round ----
struct Entry {
    q: Seg,
    at: f64,
    d: f64,
}
struct Loop {
    len: f64,
    segs: Vec<Entry>,
}

fn loops(polys: &[Poly]) -> Vec<Loop> {
    // a BTreeMap keeps them in order: by loop, then by place in the loop
    let mut seen: BTreeMap<(usize, i64), Seg> = BTreeMap::new();
    for p in polys {
        for q in &p.path {
            seen.insert((q.lp, q.order), *q);
        }
    }
    let mut out: Vec<Loop> = Vec::new();
    for q in seen.values() {
        if q.lp == out.len() {
            out.push(Loop { len: 0.0, segs: Vec::new() });
        }
        let l = &mut out[q.lp];
        if let Some(last) = l.segs.last() {
            l.len += (q.a[0] - last.q.b[0]).hypot(q.a[1] - last.q.b[1]); // out of sight, under a piece
        }
        let d = (q.b[0] - q.a[0]).hypot(q.b[1] - q.a[1]);
        l.segs.push(Entry { q: *q, at: l.len, d });
        l.len += d;
    }
    for l in &mut out {
        let (a, b) = (l.segs.last().unwrap().q, l.segs[0].q);
        l.len += (b.a[0] - a.b[0]).hypot(b.a[1] - a.b[1]);
    }
    out
}

/// How far along its loop a point of a face is: (loop, distance)
fn along(loops: &[Loop], p: &Poly, x: f64, y: f64) -> Option<(usize, f64)> {
    let (mut best, mut out) = (9.0, None);
    for s in &p.path {
        let (dx, dy) = (s.b[0] - s.a[0], s.b[1] - s.a[1]);
        let n = dx * dx + dy * dy;
        let u = (((x - s.a[0]) * dx + (y - s.a[1]) * dy) / if n == 0.0 { 1.0 } else { n }).clamp(0.0, 1.0);
        let far = (x - s.a[0] - dx * u).hypot(y - s.a[1] - dy * u);
        if far < best {
            best = far;
            let e = loops[s.lp].segs.iter().find(|e| e.q.order == s.order).unwrap();
            out = Some((s.lp, e.at + e.d * u));
        }
    }
    out
}

/// Where on the shape the light is at distance s, None while it's under a piece
fn point_on(l: &Loop, s: f64) -> Option<P2> {
    l.segs.iter().find_map(|e| {
        let u = (s - e.at) / if e.d == 0.0 { 1e-9 } else { e.d };
        (0.0..=1.0).contains(&u).then(|| [e.q.a[0] + (e.q.b[0] - e.q.a[0]) * u, e.q.a[1] + (e.q.b[1] - e.q.a[1]) * u])
    })
}

fn inside(pts: &[P2], x: f64, y: f64) -> bool {
    let mut on = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let ([a, b], [c, d]) = (pts[i], pts[j]);
        if (b > y) != (d > y) && x < (c - a) * (y - b) / (d - b) + a {
            on = !on;
        }
        j = i;
    }
    on
}

/// A cell the shape covers
struct Cell {
    i: usize,
    glyph: u8,
    face: f64,
    /// its loop (-1: none) and how far along it
    lp: i32,
    dist: f64,
    x: f64,
    y: f64,
}

struct Shape {
    loops: Vec<Loop>,
    cells: Vec<Cell>,
    size: f64,
    aspect: f64,
}

/// The shape per cell: a smooth picture of the faces (several samples a cell), read back per cell
fn layout(name: &str, d: &Dims) -> Shape {
    let up = -PI / 2.0;
    // the faces, how tall the shape stands (screen heights), the grooves (rows)
    let (mut polys, tall, groove) = match name {
        "square" => (penrose(4, 0.095, -PI / 4.0, &[0.95, 0.68, 0.95, 0.68]), 0.72, 2.0),
        "pentagon" => (penrose(5, 0.095, up, &[0.95, 0.5, 0.78, 0.48, 0.65]), 0.78, 2.0),
        "hexagon" => (penrose(6, 0.088, up, &[0.95, 0.5, 0.72, 0.95, 0.5, 0.72]), 0.78, 2.0),
        "cube" => (cube(), 0.74, 0.7),
        "reutersvard" => (reutersvard(), 0.72, 1.0),
        "stairs" => (stairs(), 0.74, 1.0),
        _ => (penrose(3, 0.068, up, &[0.95, 0.5, 0.72]), 0.76, 2.0),
    };
    // centred on the origin, 1 tall
    let all = || polys.iter().flat_map(|p| p.pts.iter());
    let (x0, x1) = (all().map(|q| q[0]).fold(f64::MAX, f64::min), all().map(|q| q[0]).fold(f64::MIN, f64::max));
    let (y0, y1) = (all().map(|q| q[1]).fold(f64::MAX, f64::min), all().map(|q| q[1]).fold(f64::MIN, f64::max));
    let s = 1.0 / (y1 - y0).max((x1 - x0) * 0.8);
    let mv = |p: P2| -> P2 { [(p[0] - (x0 + x1) / 2.0) * s, (p[1] - (y0 + y1) / 2.0) * s] };
    for p in &mut polys {
        p.pts = p.pts.iter().map(|&q| mv(q)).collect();
        p.grad = p.grad.map(|g| [mv(g[0]), mv(g[1])]);
        for q in &mut p.path {
            (q.a, q.b) = (mv(q.a), mv(q.b));
        }
    }
    let wide = (x1 - x0) * s;
    let loops = loops(&polys);

    let (cols, rows) = (d.cols as usize, d.rows as usize);
    let (cw_h, ch_h, aspect) = ((d.cw / d.h) as f64, (d.ch / d.h) as f64, (d.w / d.h) as f64);
    let size = f64::min(tall, aspect * 0.86 / wide);
    // in cells
    let to_cell = |p: P2| -> P2 { [(p[0] * size + aspect / 2.0) / cw_h, (p[1] * size + 0.5) / ch_h] };
    // The picture: 3 x 5 "pixels" a cell like the web version's canvas, each
    // sampled 2 x 2 times (the canvas smooths its edges; this does it by sampling)
    let (sx, sy, ss) = (3.0, 5.0, 2usize);
    let (gw, gh) = (cols * 3 * ss, rows * 5 * ss);
    let mut pic = vec![0f32; gw * gh];
    let mut own = vec![-1i32; cols * rows];
    let half = groove * sy / 2.0; // half the groove's width, in the picture's pixels
    for (n, p) in polys.iter().enumerate() {
        let pc: Vec<P2> = p.pts.iter().map(|&q| to_cell(q)).collect();
        let pp: Vec<P2> = pc.iter().map(|q| [q[0] * sx, q[1] * sy]).collect();
        let tone = (p.tone * 255.0).round();
        let grad = p.grad.map(|g| {
            let (a, b) = (to_cell(g[0]), to_cell(g[1]));
            ([a[0] * sx, a[1] * sy], [b[0] * sx, b[1] * sy])
        });
        let light = |x: f64, y: f64| -> f64 {
            let Some((a, b)) = grad else { return tone / 255.0 };
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let u = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            let (k0, k5, k1) = ((tone * 0.35).round(), (tone * 0.8).round(), tone);
            (if u < 0.5 { k0 + (k5 - k0) * u * 2.0 } else { k5 + (k1 - k5) * (u - 0.5) * 2.0 }) / 255.0
        };
        let (bx0, bx1) = (pp.iter().map(|q| q[0]).fold(f64::MAX, f64::min) - half, pp.iter().map(|q| q[0]).fold(f64::MIN, f64::max) + half);
        let (by0, by1) = (pp.iter().map(|q| q[1]).fold(f64::MAX, f64::min) - half, pp.iter().map(|q| q[1]).fold(f64::MIN, f64::max) + half);
        let ix0 = ((bx0 * ss as f64).floor().max(0.0)) as usize;
        let ix1 = ((bx1 * ss as f64).ceil().max(0.0) as usize).min(gw);
        let iy0 = ((by0 * ss as f64).floor().max(0.0)) as usize;
        let iy1 = ((by1 * ss as f64).ceil().max(0.0) as usize).min(gh);
        for iy in iy0..iy1 {
            let y = (iy as f64 + 0.5) / ss as f64;
            for ix in ix0..ix1 {
                let x = (ix as f64 + 0.5) / ss as f64;
                // how far from the face's outline
                let mut near = f64::MAX;
                let mut j = pp.len() - 1;
                for i in 0..pp.len() {
                    let (a, b) = (pp[j], pp[i]);
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let n2 = dx * dx + dy * dy;
                    let u = if n2 > 0.0 { (((x - a[0]) * dx + (y - a[1]) * dy) / n2).clamp(0.0, 1.0) } else { 0.0 };
                    near = near.min((x - a[0] - dx * u).hypot(y - a[1] - dy * u));
                    j = i;
                }
                if near <= half {
                    pic[iy * gw + ix] = 0.0; // the groove
                } else if inside(&pp, x, y) {
                    pic[iy * gw + ix] = light(x, y) as f32;
                }
            }
        }
        let (cx0, cx1) = (pc.iter().map(|q| q[0]).fold(f64::MAX, f64::min), pc.iter().map(|q| q[0]).fold(f64::MIN, f64::max));
        let (cy0, cy1) = (pc.iter().map(|q| q[1]).fold(f64::MAX, f64::min), pc.iter().map(|q| q[1]).fold(f64::MIN, f64::max));
        for r in (cy0.floor().max(0.0) as usize)..=(cy1.ceil().max(0.0) as usize).min(rows - 1) {
            for q in (cx0.floor().max(0.0) as usize)..=(cx1.ceil().max(0.0) as usize).min(cols - 1) {
                if inside(&pc, q as f64 + 0.5, r as f64 + 0.5) {
                    own[r * cols + q] = n as i32;
                }
            }
        }
    }
    let (per_x, per_y) = (3 * ss, 5 * ss);
    let mut cells = Vec::new();
    for r in 0..rows {
        for q in 0..cols {
            let i = r * cols + q;
            if own[i] < 0 {
                continue;
            }
            let mut s = 0.0;
            for y in 0..per_y {
                for x in 0..per_x {
                    s += pic[(r * per_y + y) * gw + q * per_x + x] as f64;
                }
            }
            s /= (per_x * per_y) as f64;
            if s < 0.03 {
                continue;
            }
            let (x, y) = (((q as f64 + 0.5) * cw_h - aspect / 2.0) / size, ((r as f64 + 0.5) * ch_h - 0.5) / size);
            let p = &polys[own[i] as usize];
            let a = along(&loops, p, x, y);
            // one character a face, by its tone
            let glyph = if p.tone > 0.82 {
                0
            } else if p.tone > 0.62 {
                1
            } else if p.tone > 0.5 {
                2
            } else if p.tone > 0.38 {
                3
            } else {
                4
            };
            cells.push(Cell { i, glyph, face: s, lp: a.map_or(-1, |a| a.0 as i32), dist: a.map_or(0.0, |a| a.1), x, y });
        }
    }
    Shape { loops, cells, size, aspect }
}

// ---- the lights ----
const SPEED: f64 = 0.26; // shape heights a second
/// a waiting app's light goes a sixth as fast, so a cursor can rest on it until it's seen (DEC-1, 2026-12-05)
const WAIT_SPEED: f64 = SPEED / 6.0;
const BOOST: [f64; 5] = [1.0, 1.0, 1.25, 1.45, 1.9]; // sparser characters need more light

struct Head {
    key: String,
    lp: usize,
    at: f64,
    len: f64,
    x: f64,
    y: f64,
    halo: f64,
    k: f64,
    tail: f64,
    colour: Option<Rgb>,
}

struct Impossible {
    grid: Grid,
    ph: Phosphor,
    shape: Shape,
    /// how far each light's halo is in (it eases out as the light goes under)
    shown: HashMap<String, f64>,
}

pub fn impossible(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    impossible_on(Some(gpu), to, opts)
}
/// The same drawn on the CPU
pub fn impossible_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(impossible_on(None, to, opts))
}

fn impossible_on(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let grid = Grid::new(gpu, to, "impossible", FINE, "#X*+:", Flags { crt: techy::crt(opts), ..Default::default() });
    let shape = layout(opts.get("object").map_or("triangle", String::as_str), &grid.dims());
    Box::new(Impossible { grid, ph: techy::phosphor(opts), shape, shown: HashMap::new() })
}

impl Painter for Impossible {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl Impossible {
    /// Work out this frame and draw it to `out`. Returns the waiting app under the cursor.
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t, look.now, look.apps);
        let loops = &self.shape.loops;
        let mut heads: Vec<Head> = Vec::new();
        let shown = &mut self.shown;
        let mut add = |key: String, lp: usize, at: f64, k: f64, tail: f64, colour: Option<Rgb>| {
            let l = &loops[lp];
            let s = at.rem_euclid(l.len);
            let p = point_on(l, s);
            let old = shown.get(&key).copied().unwrap_or(1.0);
            let halo = old + (if p.is_some() { 1.0 } else { 0.0 } - old) * 0.25;
            shown.insert(key.clone(), halo);
            let (x, y) = p.map_or((9.0, 9.0), |p| (p[0], p[1]));
            heads.push(Head { key, lp, at: s, len: l.len, x, y, halo: if p.is_some() { halo } else { 0.0 }, k, tail, colour });
        };
        for (i, l) in loops.iter().enumerate() {
            add(format!("own{i}"), i, t * SPEED + i as f64 * l.len / 2.0, 1.0, 0.65, None);
        }
        // a waiting app's light: spread round its loop, going slowly (WAIT_SPEED)
        for a in &apps.waiting {
            let lp = a.i % loops.len();
            add(format!("w{}", a.source), lp, t * WAIT_SPEED + loops[lp].len * (0.3 + 0.618 * a.i as f64), apps.lit(a, now) as f64, 0.32, Some(rgb64(a.colour)));
        }
        for m in &apps.messages {
            add(format!("m{}", m.t0.to_bits()), m.i % loops.len(), m.i as f64 * 0.618 + (now - m.t0) * SPEED * 3.5, 1.2 * apps.glow(m, now) as f64, 0.55, Some(rgb64(m.colour)));
        }
        if shown.len() > 40 {
            shown.retain(|k, _| heads.iter().any(|h| h.key == *k));
        }

        let (flash, ink) = (apps.flash(now) as f64, self.ph.ink);
        let grid = &mut self.grid;
        grid.clear();
        for c in &self.shape.cells {
            // The lights run along the pieces: a bright head, and behind it the phosphor
            // letting go, quickly at first and then slowly. They light what they pass
            let (mut glow, mut spark, [mut r, mut g, mut b]) = (0.0, 0.0, ink);
            for h in &heads {
                let (mut v, mut s) = (0.0, 0.0);
                if c.lp == h.lp as i32 {
                    let mut d = h.at - c.dist;
                    if d < 0.0 {
                        d += h.len;
                    }
                    let ahead = h.len - d;
                    if d < h.tail * 5.0 {
                        v = 0.5 * (-d / 0.09).exp() + (-d / h.tail).exp();
                        if d < 0.2 {
                            s = (-d / 0.035).exp();
                        }
                    }
                    if ahead < 0.06 {
                        v += 0.9 * (-(ahead / 0.02).powi(2)).exp();
                        s += (-(ahead / 0.015).powi(2)).exp();
                    }
                }
                let d2 = (c.x - h.x).powi(2) + (c.y - h.y).powi(2);
                if d2 < 0.1 {
                    v += 0.4 * h.halo * (-d2 / 0.02).exp();
                }
                v *= h.k;
                if v < 0.01 {
                    continue;
                }
                glow += v;
                match h.colour {
                    Some(col) => {
                        let m = (v * 1.3).min(1.0);
                        r += (col[0] - r) * m;
                        g += (col[1] - g) * m;
                        b += (col[2] - b) * m;
                        spark += s * h.k * 0.45;
                    }
                    None => spark += s,
                }
            }
            let k = (0.58 + 0.5 * flash) * c.face + glow * (0.14 + 0.62 * c.face);
            let lift = (k * BOOST[c.glyph as usize]).min(1.0);
            if lift < 0.02 {
                continue;
            }
            let hot = (0.25 * (k - 0.7).max(0.0) + 0.6 * spark).min(0.85);
            grid.put_slot(c.i, c.glyph + 1, (r + (1.0 - r) * hot) * lift, (g + (1.0 - g) * hot) * lift, (b + (1.0 - b) * hot) * lift);
        }
        let h_px = grid.dims().h;
        grid.draw_to(out, t as f32);

        // the waiting app whose light the cursor is on
        let (aspect, size) = (self.shape.aspect, self.shape.size);
        let places: Vec<(&str, (f64, f64))> = apps
            .waiting
            .iter()
            .map(|a| {
                let at = heads.iter().find(|h| h.key == format!("w{}", a.source)).filter(|h| h.x < 9.0).map_or((-9.0, -9.0), |h| (aspect / 2.0 + h.x * size, 0.5 + h.y * size));
                (a.source.as_str(), at)
            })
            .collect();
        techy::over(look.cursor, h_px, &places, |p| p.1, 0.07).map(|p| p.0.to_string())
    }
}
