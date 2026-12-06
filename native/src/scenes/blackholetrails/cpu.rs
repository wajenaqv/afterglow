//! The trails and sweep views on the CPU: the same passes as the graphics
//! card's (trails.wgsl), worked out in plain Rust.
//!
//!   1. the streaks: every orbit's lit line segments, placed through the lens
//!      table (the orbits are shared out between threads)
//!   2. the glow: the segments again into a quarter-size picture, blurred
//!      across and then down
//!   3. the picture at CSS size: the stars, the streaks behind the hole, the
//!      dark over them, the streaks in front, the glow on top
//!   4. the picture stretched onto the screen, the reactions drawn over it
//!
//! Steps 2 to 4 work on bands of rows, one per thread: each band draws the
//! parts of every segment that fall in its rows (`lines::add_rows`).
//!
//! Like the card, the pictures between the steps hold bytes: a line's colour
//! is cut to a byte's step as it is added, so a very faint streak's tail
//! adds nothing, as on the card.

use super::{GLOW, GLOW_SOURCE, Lens, NPHI, NR, OverVertex, Place, R_MIN, SEGS};
use crate::cpu::{Frame, byte, in_bands, in_strips, lines, pack, threads, unpack};
use crate::scenes::Target;
use std::f32::consts::TAU;

/// kept in step with trails.wgsl
const SPIRAL: f32 = 0.035;
/// how wide a line is in a picture with 4 samples a pixel (Direct3D draws it as
/// a rectangle 1.4 px wide there); the glow's source, one sample a pixel,
/// gets plain one-pixel lines
const D3D_LINE: f32 = 1.4;
/// how a line's colour is cut to a byte's step as it is added: always down.
/// (Measured against the card: rounding to the nearest step left the CPU's
/// picture 3-4% brighter, rounding down matches within 1.5%.)
const DOWN: Option<f32> = Some(0.0);
/// where the 4 samples of a 4-sample pixel are (the standard pattern), for the dark's edge
const SAMPLES: [(f32, f32); 4] = [(0.375, 0.125), (0.875, 0.375), (0.125, 0.625), (0.625, 0.875)];

/// One lit line segment of a streak: its ends (CSS px), their colours, and
/// whether it is drawn in front of the hole (after the dark) or behind it
#[derive(Clone, Copy)]
struct Seg {
    at: [f32; 4],
    c0: [f32; 3],
    c1: [f32; 3],
    front: bool,
}

/// The CPU's pictures for the trails, made once, and the frame's segments
pub struct Pictures {
    /// per orbit: r, omega, brightness, 0, colour, streak 1, streak 2 (as the card's buffer)
    orbits: Vec<[f32; 13]>,
    /// the screen in CSS px, and its display scale
    w: f32,
    h: f32,
    dpr: f32,
    /// the picture (CSS size) and the glow (a quarter of that), in pixels
    pw: usize,
    ph: usize,
    gw: usize,
    gh: usize,
    /// the stars, worked out once: (pixel, light) where there is some, in pixel order
    stars: Vec<(u32, [f32; 3])>,
    /// the dark: (pixel, how much of it is covered), in pixel order
    dark: Vec<(u32, f32)>,
    pic: Vec<[f32; 3]>,
    glow: [Vec<[f32; 3]>; 2],
    /// this frame's segments, one list per thread that found them
    segs: Vec<Vec<Seg>>,
    /// all of them in one list, and which of them touch each strip of the
    /// glow and of the picture (by their place in `all`)
    all: Vec<Seg>,
    glow_files: Vec<Vec<u32>>,
    pic_files: Vec<Vec<u32>>,
}

/// A byte's step: what an 8-bit picture keeps of a 0..1 value
#[inline]
fn step(v: f32) -> f32 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5).floor() / 255.0
}

impl Pictures {
    pub fn new(to: Target, w: f64, h: f64, orbits: Vec<[f32; 13]>, stars: &[[f32; 6]], dark: &[[f32; 2]]) -> Pictures {
        let (w, h) = (w as f32, h as f32);
        let (pw, ph) = ((w.round() as usize).max(1), (h.round() as usize).max(1));
        let (gw, gh) = (pw.div_ceil(4), ph.div_ceil(4));
        // CSS px to the picture's pixels
        let (sx, sy) = (pw as f32 / w, ph as f32 / h);

        // the stars: small squares of light, each pixel getting the share of it that it covers
        let mut light = vec![[0f32; 3]; pw * ph];
        for s in stars {
            let (x0, y0, x1, y1) = (s[0] * sx, s[1] * sy, (s[0] + s[2]) * sx, (s[1] + s[2]) * sy);
            let col = [step(s[3]), step(s[4]), step(s[5])];
            for py in (y0.floor().max(0.0) as usize)..(y1.ceil() as usize).min(ph) {
                let cy = (y1.min(py as f32 + 1.0) - y0.max(py as f32)).max(0.0);
                for px in (x0.floor().max(0.0) as usize)..(x1.ceil() as usize).min(pw) {
                    let cover = cy * (x1.min(px as f32 + 1.0) - x0.max(px as f32)).max(0.0);
                    let p = &mut light[py * pw + px];
                    for k in 0..3 {
                        p[k] += col[k] * cover;
                    }
                }
            }
        }

        // the dark: its fan of triangles, tested at each pixel's 4 samples
        let tris: Vec<[[f32; 2]; 3]> = dark.chunks_exact(3).map(|t| [0, 1, 2].map(|i| [t[i][0] * sx, t[i][1] * sy])).collect();
        let mut cover: Vec<(u32, f32)> = Vec::new();
        if !tris.is_empty() {
            let ys = tris.iter().flatten().map(|p| p[1]);
            let (top, bottom) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(f32::MIN, f32::max));
            let (top, bottom) = ((top.floor().max(0.0)) as usize, (bottom.ceil().max(0.0) as usize).min(ph));
            let mut count = vec![0u8; pw];
            let mut spans: Vec<(f32, f32)> = Vec::new();
            for py in top..bottom {
                count.fill(0);
                for (dx, dy) in SAMPLES {
                    let y = py as f32 + dy;
                    // where each triangle crosses this line of samples
                    spans.clear();
                    for t in &tris {
                        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                        for e in 0..3 {
                            let (a, b) = (t[e], t[(e + 1) % 3]);
                            if (a[1] <= y && y < b[1]) || (b[1] <= y && y < a[1]) {
                                let x = a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                                lo = lo.min(x);
                                hi = hi.max(x);
                            }
                        }
                        if lo < hi {
                            spans.push((lo, hi));
                        }
                    }
                    // the samples inside any of them (a sample covered twice is still covered once)
                    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let mut done = 0usize; // samples left of this are counted already
                    for &(lo, hi) in &spans {
                        let first = ((lo - dx).ceil().max(0.0) as usize).max(done);
                        let end = ((hi - dx).ceil().max(0.0) as usize).min(pw);
                        for c in count.iter_mut().take(end).skip(first) {
                            *c += 1;
                        }
                        done = done.max(end);
                    }
                }
                for (px, &c) in count.iter().enumerate() {
                    if c > 0 {
                        cover.push(((py * pw + px) as u32, c as f32 / 4.0));
                    }
                }
            }
        }

        Pictures {
            orbits,
            w,
            h,
            dpr: to.dpr,
            pw,
            ph,
            gw,
            gh,
            stars: light.iter().enumerate().filter(|(_, c)| c[0] + c[1] + c[2] > 0.0).map(|(i, &c)| (i as u32, c)).collect(),
            dark: cover,
            pic: vec![[0.0; 3]; pw * ph],
            glow: [vec![[0.0; 3]; gw * gh], vec![[0.0; 3]; gw * gh]],
            segs: Vec::new(),
            all: Vec::new(),
            glow_files: Vec::new(),
            pic_files: Vec::new(),
        }
    }

    /// One frame into `frame`, at time `t`
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, frame: &mut Frame, lens: &Lens, pl: &Place, t: f64, gain: f64, glow: bool, over: &[OverVertex]) {
        // ---- 1. the segments, the orbits shared out between threads ----
        let proj = Proj::new(lens, pl);
        let n = threads();
        self.segs.resize_with(n, Vec::new);
        for list in &mut self.segs {
            list.clear();
        }
        let per = self.orbits.len().div_ceil(n).max(1);
        let (t, gain) = (t as f32, gain as f32);
        {
            let proj = &proj;
            // (Rust note: `scope` lets each thread borrow its share of the orbits and
            // its own list; all of them are joined before the block ends)
            std::thread::scope(|s| {
                for (chunk, list) in self.orbits.chunks(per).zip(self.segs.iter_mut()) {
                    s.spawn(move || streaks(chunk, proj, t, gain, list));
                }
            });
        }
        let (pw, ph, gw, gh) = (self.pw, self.ph, self.gw, self.gh);
        let (sx, sy) = (pw as f32 / self.w, ph as f32 / self.h);
        let (gx, gy) = (gw as f32 / self.w, gh as f32 / self.h);
        self.all.clear();
        for list in &self.segs {
            self.all.extend_from_slice(list);
        }
        // (on one thread, one strip: nothing is gained by cutting the pictures up)
        let (glow_rows, pic_rows) = if n == 1 { (gh, ph) } else { (GLOW_ROWS, PIC_ROWS) };
        file(&self.all, gy, glow_rows, gh, &mut self.glow_files);
        file(&self.all, sy, pic_rows, ph, &mut self.pic_files);
        let (all, glow_files, pic_files) = (&self.all, &self.glow_files, &self.pic_files);

        // ---- 2. the glow: a quarter the size, its lines 4 pixels wide; blurred both ways ----
        if glow {
            in_strips(&mut self.glow[0], gw, glow_rows, |n, top, band| {
                band.fill([0.0; 3]);
                for s in glow_files[n].iter().map(|&i| &all[i as usize]) {
                    let k = GLOW_SOURCE;
                    let at = [s.at[0] * gx, s.at[1] * gy, s.at[2] * gx, s.at[3] * gy];
                    lines::add_rows(band, gw, top, at, s.c0.map(|c| c * k), s.c1.map(|c| c * k), DOWN, 0.0);
                }
                for p in band.iter_mut() {
                    *p = p.map(step);
                }
            });
            // (Rust note: taking the two pictures apart lets one be read while the other is written)
            let [a, b] = &mut self.glow;
            blur(a, b, gw, gh, true);
            blur(b, a, gw, gh, false);
        }

        // ---- 3. the picture: stars, behind, the dark, in front, the glow ----
        let (stars, dark, glow_pic) = (&self.stars, &self.dark, &self.glow[0]);
        // the glow's pixel under each picture column and row (stretched smoothly, edges held)
        let gcols = stretch(pw, gw, gw as f32 / self.w);
        let grows = stretch(ph, gh, gh as f32 / self.h);
        in_strips(&mut self.pic, pw, pic_rows, |n, top, band| {
            // this strip's segments
            let mine = || pic_files[n].iter().map(|&i| &all[i as usize]);
            let (first, end) = (top * pw, top * pw + band.len());
            band.fill([0.0; 3]);
            let from = stars.partition_point(|s| (s.0 as usize) < first);
            for &(i, c) in stars[from..].iter().take_while(|s| (s.0 as usize) < end) {
                band[i as usize - first] = c;
            }
            for s in mine().filter(|s| !s.front) {
                lines::add_rows(band, pw, top, [s.at[0] * sx, s.at[1] * sy, s.at[2] * sx, s.at[3] * sy], s.c0, s.c1, DOWN, D3D_LINE);
            }
            // the dark covers what is behind it
            let from = dark.partition_point(|d| (d.0 as usize) < first);
            for &(i, c) in dark[from..].iter().take_while(|d| (d.0 as usize) < end) {
                let p = &mut band[i as usize - first];
                *p = p.map(|v| v * (1.0 - c));
            }
            for s in mine().filter(|s| s.front) {
                lines::add_rows(band, pw, top, [s.at[0] * sx, s.at[1] * sy, s.at[2] * sx, s.at[3] * sy], s.c0, s.c1, DOWN, D3D_LINE);
            }
            // the glow on top (the picture is cut to bytes when it goes to the screen)
            if !glow {
                return;
            }
            for (r, row) in band.chunks_exact_mut(pw).enumerate() {
                let (y0, y1, fy) = grows[top + r];
                let (above, below) = (&glow_pic[y0 * gw..y0 * gw + gw], &glow_pic[y1 * gw..y1 * gw + gw]);
                for (x, p) in row.iter_mut().enumerate() {
                    let (x0, x1, fx) = gcols[x];
                    let (a, b, c, d) = (above[x0], above[x1], below[x0], below[x1]);
                    // most of the screen has no glow at all
                    if a[0] + a[1] + a[2] + b[0] + b[1] + b[2] + c[0] + c[1] + c[2] + d[0] + d[1] + d[2] == 0.0 {
                        continue;
                    }
                    let g = mix4(a, b, c, d, fx, fy);
                    for k in 0..3 {
                        p[k] += step(g[k] * GLOW);
                    }
                }
            }
        });

        // ---- 4. onto the screen, stretched to its pixels ----
        let pic = &self.pic;
        let (fw, fh) = (frame.w, frame.h);
        if fw == pw && fh == ph {
            in_bands(&mut frame.px, fw, |top, band| {
                for (p, l) in band.iter_mut().zip(&pic[top * fw..]) {
                    *p = pack(byte(l[0]), byte(l[1]), byte(l[2]));
                }
            });
        } else {
            let cols = stretch(fw, pw, pw as f32 / (self.w * self.dpr));
            let rows = stretch(fh, ph, ph as f32 / (self.h * self.dpr));
            in_bands(&mut frame.px, fw, |top, band| {
                for (r, row) in band.chunks_exact_mut(fw).enumerate() {
                    let (y0, y1, fy) = rows[top + r];
                    for (x, p) in row.iter_mut().enumerate() {
                        let (x0, x1, fx) = cols[x];
                        let l = mix4(pic[y0 * pw + x0], pic[y0 * pw + x1], pic[y1 * pw + x0], pic[y1 * pw + x1], fx, fy);
                        *p = pack(byte(l[0]), byte(l[1]), byte(l[2]));
                    }
                }
            });
        }

        // ---- the reactions over it all ----
        let (dx, dy) = (fw as f32 / self.w, fh as f32 / self.h);
        for tri in over.chunks_exact(3) {
            triangle(frame, [&tri[0], &tri[1], &tri[2]], dx, dy, self.dpr);
        }
    }
}

/// The lens table and the view, as the shader's numbers (f32 like the card's)
struct Proj<'a> {
    tab: &'a [f32],
    dphi: f32,
    ks: f32,
    cx: f32,
    cy: f32,
    /// what depends only on the angle round the orbit, for each segment end
    /// (the same for every orbit, so worked out once a frame, not per point)
    ends: Vec<End>,
}

/// A segment end's angle, worked out: which way from the hole's middle it
/// shows (px per unit of b), the angle `g` the lens table is read at, behind
/// the hole (1) or in front (0), and its shading (dimmer on the near side)
struct End {
    kx: f32,
    ky: f32,
    g: f32,
    behind: f32,
    shade: f32,
}

impl Proj<'_> {
    fn new<'a>(lens: &'a Lens, pl: &Place) -> Proj<'a> {
        let f = |v: f64| v as f32;
        let (se, ce, rc, rs, scale) = (f(pl.se), f(pl.ce), f(pl.roll_c), f(pl.roll_s), f(pl.scale));
        let ends = (0..=SEGS)
            .map(|i| {
                // trails.wgsl proj() and point(), the parts that only need the angle
                let a = i as f32 / SEGS as f32 * TAU;
                let (sa, ca) = a.sin_cos();
                let (dx, dy, depth) = (ca, sa * se, sa * ce);
                let l = dx.hypot(dy).max(1e-6);
                let (ux, uy) = (dx / l, dy / l);
                End { kx: (ux * rc - uy * rs) * scale, ky: -(ux * rs + uy * rc) * scale, g: (-depth).clamp(-1.0, 1.0).acos(), behind: if depth > 0.0 { 1.0 } else { 0.0 }, shade: 1.0 - 0.35 * ca * ce }
            })
            .collect();
        Proj { tab: &lens.tab, dphi: f(lens.dphi), ks: f(lens.ks), cx: f(pl.cx), cy: f(pl.cy), ends }
    }

    /// trails.wgsl lens(): b for a point at radius r seen at angle phi round the hole; -1: nowhere
    fn lens(&self, r: f32, phi: f32) -> f32 {
        let fx = (phi / self.dphi).clamp(0.0, NPHI as f32 - 1.001);
        let fy = ((r / R_MIN as f32).ln() * self.ks).clamp(0.0, NR as f32 - 1.001);
        let (ix, iy) = (fx.floor(), fy.floor());
        let (u, v) = (fx - ix, fy - iy);
        let i = iy as usize * NPHI + ix as usize;
        let (a, b, c, d) = (self.tab[i], self.tab[i + 1], self.tab[i + NPHI], self.tab[i + NPHI + 1]);
        if a.min(b).min(c.min(d)) < 0.0 {
            return -1.0;
        }
        let top = a + (b - a) * u;
        top + (c + (d - c) * u - top) * v
    }

    /// trails.wgsl proj() at segment end `i`: screen x, y (CSS px), and 1 behind the hole, 0 in front, -1 nowhere
    fn proj(&self, r: f32, i: usize) -> [f32; 3] {
        let e = &self.ends[i];
        let b = self.lens(r, e.g);
        if b < 0.0 {
            return [0.0, 0.0, -1.0];
        }
        [self.cx + e.kx * b, self.cy + e.ky * b, e.behind]
    }
}

/// A streak: start angle, length, brightness (brightness 0: none)
type Streak = [f32; 3];

/// trails.wgsl behindHead(): how far behind the streak's head angle `a` is, or -1
fn behind_head(s: Streak, omega: f32, t: f32, a: f32) -> f32 {
    if s[2] <= 0.0 {
        return -1.0;
    }
    let v = s[0] + t * omega - a;
    let d = v - TAU * (v / TAU).floor();
    if d > s[1] { -1.0 } else { d }
}

fn streak_light(s: Streak, d: f32) -> f32 {
    s[2] * (1.0 - d / s[1]).powf(1.8)
}

/// The lit segments of some orbits (trails.wgsl vs_streak, a segment at a time)
fn streaks(orbits: &[[f32; 13]], p: &Proj, t: f32, gain: f32, out: &mut Vec<Seg>) {
    // a point at segment end i, d behind the head of streak s: its light, and
    // the radius it is at (the streak drifts inward behind its head)
    let point = |s: Streak, r: f32, i: usize, d0: f32| -> (f32, f32) {
        let on = if d0 >= 0.0 && d0 <= s[1] { 1.0 } else { 0.0 };
        let d = d0.clamp(0.0, s[1]);
        (on * streak_light(s, d) * p.ends[i].shade, r * (1.0 + SPIRAL * d))
    };
    for o in orbits {
        let (r, omega, k) = (o[0], o[1], o[2] * gain);
        let col = [o[4], o[5], o[6]];
        // under this much light a segment adds nothing at all (colours are cut down to byte steps)
        let least = 1.0 / 255.0 / (col[0].max(col[1]).max(col[2]) * k).max(1e-12);
        let (t1, t2): (Streak, Streak) = ([o[7], o[8], o[9]], [o[10], o[11], o[12]]);
        if t1[2] <= 0.0 && t2[2] <= 0.0 {
            continue;
        }
        for seg in 0..SEGS {
            let a0 = seg as f32 / SEGS as f32 * TAU;
            let a1 = (seg + 1) as f32 / SEGS as f32 * TAU;
            // both ends from one streak (the one over the segment's start, else its end)
            let mut d1 = behind_head(t1, omega, t, a0);
            let mut d2 = behind_head(t2, omega, t, a0);
            if d1 < 0.0 && d2 < 0.0 {
                d1 = behind_head(t1, omega, t, a1);
                d2 = behind_head(t2, omega, t, a1);
                if d1 >= 0.0 {
                    d1 += a1 - a0;
                }
                if d2 >= 0.0 {
                    d2 += a1 - a0;
                }
            }
            let first = d1 >= 0.0 && (d2 < 0.0 || streak_light(t1, d1.clamp(0.0, t1[1])) >= streak_light(t2, d2.clamp(0.0, t2[1])));
            let (s, d) = if first { (t1, d1) } else { (t2, d2) };
            if d < 0.0 {
                continue;
            }
            let (w0, r0) = point(s, r, seg as usize, d);
            let (w1, r1) = point(s, r, seg as usize + 1, d - (a1 - a0));
            // too faint to see, or to add even a byte's step (tested first: it
            // saves working out where the ends are)
            if w0 + w1 < 0.004 || w0.max(w1) < least {
                continue;
            }
            let (q0, q1) = (p.proj(r0, seg as usize), p.proj(r1, seg as usize + 1));
            if q0[2] < 0.0 || q1[2] < 0.0 {
                continue;
            }
            let front = !(q0[2] > 0.5 && q1[2] > 0.5);
            out.push(Seg { at: [q0[0], q0[1], q1[0], q1[1]], c0: col.map(|c| c * w0 * k), c1: col.map(|c| c * w1 * k), front });
        }
    }
}

/// trails.wgsl fs_blur: a gaussian (sigma 2 pixels) across (or down) `from` into `to`, edges held
fn blur(from: &[[f32; 3]], to: &mut [[f32; 3]], w: usize, h: usize, across: bool) {
    const W: [f32; 5] = [1.0, 0.8825, 0.6065, 0.3247, 0.1353];
    in_bands(to, w, |top, band| {
        for (r, row) in band.chunks_exact_mut(w).enumerate() {
            let y = top + r;
            for (x, p) in row.iter_mut().enumerate() {
                let at = |i: i32| {
                    let (xx, yy) = if across { ((x as i32 + i).clamp(0, w as i32 - 1) as usize, y) } else { (x, (y as i32 + i).clamp(0, h as i32 - 1) as usize) };
                    from[yy * w + xx]
                };
                let mut s = at(0);
                for (i, k) in W.iter().enumerate().skip(1) {
                    let (a, b) = (at(i as i32), at(-(i as i32)));
                    for c in 0..3 {
                        s[c] += k * (a[c] + b[c]);
                    }
                }
                *p = s.map(|v| step(v / 4.898));
            }
        }
    });
}

/// For each of `n` pixels drawn: the two pixels of a picture `m` wide read for
/// it and how far between them (a smooth stretch, edges held, as the card's
/// sampler). `k` turns a drawn pixel's middle into the read picture's pixels.
fn stretch(n: usize, m: usize, k: f32) -> Vec<(usize, usize, f32)> {
    (0..n)
        .map(|i| {
            let u = (i as f32 + 0.5) * k - 0.5;
            let f = u.floor();
            let (a, b) = ((f as i32).clamp(0, m as i32 - 1) as usize, (f as i32 + 1).clamp(0, m as i32 - 1) as usize);
            (a, b, u - f)
        })
        .collect()
}

#[inline]
fn mix4(a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3], fx: f32, fy: f32) -> [f32; 3] {
    let mut o = [0.0; 3];
    for k in 0..3 {
        let top = a[k] + (b[k] - a[k]) * fx;
        o[k] = top + (c[k] + (d[k] - c[k]) * fx - top) * fy;
    }
    o
}

/// trails.wgsl fs_over: a reaction's colour (times alpha) and alpha at a point
fn shade(l: [f32; 4], col: [f32; 4], kind: f32, dpr: f32) -> ([f32; 3], f32) {
    let rgb = [col[0], col[1], col[2]];
    if kind < 0.5 {
        // a stroke with round ends
        let d = (l[0] - l[0].clamp(0.0, l[2])).hypot(l[1]);
        let a = col[3] * ((l[3] - d) * dpr + 0.5).clamp(0.0, 1.0);
        return (rgb.map(|c| c * a), a);
    }
    if kind < 2.5 {
        // a clump: near white at the centre, its colour, then fading out
        let v = l[0].hypot(l[1]) / l[2];
        let mix = |a: [f32; 3], b: [f32; 3], f: f32| [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f];
        let (q, qa) = if v < 0.25 {
            (mix(mix(rgb, [1.0; 3], 0.5), rgb, v / 0.25), 1.0)
        } else if v < 0.6 {
            (mix(rgb, rgb.map(|c| c * 0.4), (v - 0.25) / 0.35), 1.0)
        } else if v < 1.0 {
            let k = 1.0 - (v - 0.6) / 0.4;
            (rgb.map(|c| c * 0.4 * k), k)
        } else {
            ([0.0; 3], 0.0)
        };
        return (q.map(|c| c * col[3]), qa * col[3]);
    }
    // a ribbon of added light
    let a = col[3] * ((l[3] - l[1].abs()) * dpr + 0.5).clamp(0.0, 1.0);
    (rgb.map(|c| c * a), 0.0)
}

/// One triangle of the reactions over the frame (positions in CSS px, `dx`
/// `dy` the frame's pixels per CSS px), blended like the card's
/// premultiplied-alpha blending: colour + what is there × (1 − alpha)
fn triangle(frame: &mut Frame, v: [&OverVertex; 3], dx: f32, dy: f32, dpr: f32) {
    let p = v.map(|v| [v.p[0] * dx, v.p[1] * dy]);
    let edge = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let area = edge(p[0], p[1], p[2]);
    if area.abs() < 1e-9 {
        return;
    }
    let (x_lo, x_hi) = (p.iter().map(|q| q[0]).fold(f32::MAX, f32::min), p.iter().map(|q| q[0]).fold(f32::MIN, f32::max));
    let (y_lo, y_hi) = (p.iter().map(|q| q[1]).fold(f32::MAX, f32::min), p.iter().map(|q| q[1]).fold(f32::MIN, f32::max));
    let (x0, x1) = ((x_lo - 0.5).ceil().max(0.0) as usize, ((x_hi - 0.5).floor() + 1.0).clamp(0.0, frame.w as f32) as usize);
    let (y0, y1) = ((y_lo - 0.5).ceil().max(0.0) as usize, ((y_hi - 0.5).floor() + 1.0).clamp(0.0, frame.h as f32) as usize);
    let (col, kind) = (v[0].col, v[0].kind);
    for y in y0..y1 {
        for x in x0..x1 {
            let c = [x as f32 + 0.5, y as f32 + 0.5];
            // how much of each corner this pixel's middle is (all three ≥ 0: inside)
            let b = [edge(p[1], p[2], c) / area, edge(p[2], p[0], c) / area, edge(p[0], p[1], c) / area];
            if b[0] < 0.0 || b[1] < 0.0 || b[2] < 0.0 {
                continue;
            }
            let l: [f32; 4] = std::array::from_fn(|k| b[0] * v[0].local[k] + b[1] * v[1].local[k] + b[2] * v[2].local[k]);
            let (rgb, a) = shade(l, col, kind, dpr);
            let (rgb, a) = (rgb.map(|c| c.clamp(0.0, 1.0)), a.clamp(0.0, 1.0));
            let px = &mut frame.px[y * frame.w + x];
            let was = unpack(*px);
            let out: [u8; 3] = std::array::from_fn(|k| byte(rgb[k] + was[k] as f32 / 255.0 * (1.0 - a)));
            *px = pack(out[0], out[1], out[2]);
        }
    }
}

/// rows in each strip of the glow and of the picture (the threads take strips one at a time)
const GLOW_ROWS: usize = 8;
const PIC_ROWS: usize = 16;

/// Which segments touch each strip of `rows` rows of a picture `h` rows high
/// (`k`: the picture's rows per CSS px), by their place in `segs`
fn file(segs: &[Seg], k: f32, rows: usize, h: usize, into: &mut Vec<Vec<u32>>) {
    let strips = h.div_ceil(rows).max(1);
    into.resize_with(strips, Vec::new);
    for list in into.iter_mut() {
        list.clear();
    }
    for (i, s) in segs.iter().enumerate() {
        // its rows, with room for the line's width either side
        let (y0, y1) = (s.at[1].min(s.at[3]) * k - 1.5, s.at[1].max(s.at[3]) * k + 1.5);
        if y1 < 0.0 || y0 >= h as f32 {
            continue;
        }
        let (a, b) = (y0.max(0.0) as usize / rows, (y1 as usize / rows).min(strips - 1));
        for list in &mut into[a..=b] {
            list.push(i as u32);
        }
    }
}
