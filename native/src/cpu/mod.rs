//! The CPU renderer: wallpapers drawn into a picture in memory by plain Rust
//! code, for PCs without a usable graphics card (or Settings → performance →
//! Rendering = CPU). No graphics device at all: each monitor's picture is
//! put on screen with plain window calls (`wall.rs`, `SetDIBitsToDevice`).
//!
//! The building blocks every wallpaper's CPU version is made of:
//!
//!   glyphs   the glyph atlas as coverage masks, with the shaders' ink weight
//!   cells    a grid of (colour, glyph) turned into pixels, plus the CRT look
//!   wash     the blurred colour wash behind characters, at cell size, scaled up
//!   points   additive points of light: into cells, or as soft round blooms
//!   lines    additive anti-aliased line segments
//!   air      soft light behind characters, and the two put together
//!   blit     pictures (the overlay's) laid over a frame
//!
//! The work on whole pictures is split into bands of rows, one per thread
//! (`in_bands`): plain std threads, kept alive between frames by the thread
//! that draws and ended with it (`pool`).

pub mod air;
pub mod blit;
pub mod pool;
pub mod cells;
pub mod glyphs;
pub mod fast;
pub mod inkwash;
pub mod lines;
pub mod points;
pub mod wash;

use std::sync::LazyLock;

/// One monitor's picture: a pixel per u32, 0x00RRGGBB (what a 32-bit Windows
/// bitmap holds: blue, green, red, unused, in memory order), rows top to bottom.
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

impl Frame {
    pub fn new(w: usize, h: usize) -> Frame {
        Frame { w, h, px: vec![0; w * h] }
    }

    pub fn clear(&mut self) {
        self.px.fill(0);
    }

    /// The picture as red, green, blue, alpha bytes (for a PNG)
    pub fn rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for &p in &self.px {
            let [r, g, b] = unpack(p);
            out.extend_from_slice(&[r, g, b, 255]);
        }
        out
    }
}

/// red, green, blue (0..255) into a pixel
#[inline]
pub fn pack(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

#[inline]
pub fn unpack(p: u32) -> [u8; 3] {
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

/// A 0..1 float as a byte, rounded like a graphics card writing an 8-bit picture
#[inline]
pub fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// How many threads draw a picture: the PC's cores, at most 4 (a wallpaper
/// shouldn't take the whole machine). AFTERGLOW_CPU_THREADS=n overrides.
pub fn threads() -> usize {
    static N: LazyLock<usize> = LazyLock::new(|| {
        let given = std::env::var("AFTERGLOW_CPU_THREADS").ok().and_then(|v| v.parse::<usize>().ok());
        given.unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()).min(4)).max(1)
    });
    *N
}

/// Run `f(first_row, band)` over the rows of a picture `w` pixels wide, split
/// into one band of whole rows per thread. `band` holds its rows' pixels.
///
/// The bands go to the threads kept for drawing (`pool::run`), which borrow
/// the picture: all are done before this returns, so no copy or Arc is
/// needed. A panic in a band comes back out here, on this thread.
pub fn in_bands<T: Send, F>(px: &mut [T], w: usize, f: F)
where
    F: Fn(usize, &mut [T]) + Sync,
{
    let h = px.len() / w.max(1);
    let n = pool::width(threads()).min(h).max(1);
    if n == 1 {
        f(0, px);
        return;
    }
    let per = h.div_ceil(n);
    in_parts(px.chunks_mut(per * w).enumerate().collect(), |_, (i, band)| f(i * per, band));
}

/// Run `f(i, part)` for each of `parts` at once, one part per thread (the
/// first on this one), on the threads kept for drawing (`pool`). Returns when
/// all are done.
pub fn in_parts<A: Send, F>(parts: Vec<A>, f: F)
where
    F: Fn(usize, A) + Sync,
{
    // each part waits in a slot of its own until its thread takes it
    // (Rust note: a Mutex makes the slots shareable between threads)
    let slots: Vec<std::sync::Mutex<Option<A>>> = parts.into_iter().map(|p| std::sync::Mutex::new(Some(p))).collect();
    pool::run(slots.len(), &|i| {
        let part = slots[i].lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(part) = part {
            f(i, part);
        }
    });
}

/// Like `in_bands`, but in strips of `rows` rows that the threads take one at
/// a time until none are left, as `f(strip_number, first_row, strip)`. For
/// pictures whose work is bunched up in a few rows (the black hole's disk):
/// equal bands would leave most threads waiting for the one with the disk.
///
/// (Rust note: the strips wait in a `Mutex`-guarded list; a thread locks it
/// only for the moment it takes the next strip.)
pub fn in_strips<T: Send, F>(px: &mut [T], w: usize, rows: usize, f: F)
where
    F: Fn(usize, usize, &mut [T]) + Sync,
{
    let size = rows.max(1) * w.max(1);
    let n = pool::width(threads()).min(px.len().div_ceil(size)).max(1);
    if n == 1 {
        for (i, strip) in px.chunks_mut(size).enumerate() {
            f(i, i * rows, strip);
        }
        return;
    }
    let todo = std::sync::Mutex::new(px.chunks_mut(size).enumerate());
    let work = || {
        loop {
            // take the next strip (the lock is let go at the end of this line)
            let next = todo.lock().unwrap_or_else(|e| e.into_inner()).next();
            let Some((i, strip)) = next else { break };
            f(i, i * rows, strip);
        }
    };
    pool::run(n, &|_| work());
}

/// Light added up in floats (points, lines, blooms): red, green, blue per pixel
pub struct Light {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<[f32; 3]>,
}

impl Light {
    pub fn new(w: usize, h: usize) -> Light {
        Light { w, h, rgb: vec![[0.0; 3]; w * h] }
    }

    pub fn clear(&mut self) {
        self.rgb.fill([0.0; 3]);
    }

    /// Add light to one pixel (ignored off the picture)
    #[inline]
    pub fn add(&mut self, x: i32, y: i32, c: [f32; 3], k: f32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            let p = &mut self.rgb[y as usize * self.w + x as usize];
            p[0] += c[0] * k;
            p[1] += c[1] * k;
            p[2] += c[2] * k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_cover_every_row_once() {
        let (w, h) = (7, 23);
        let mut px = vec![0u32; w * h];
        in_bands(&mut px, w, |y0, band| {
            for (i, p) in band.iter_mut().enumerate() {
                *p += (y0 + i / w) as u32 + 1;
            }
        });
        for y in 0..h {
            assert!(px[y * w..(y + 1) * w].iter().all(|&p| p == y as u32 + 1), "row {y}");
        }
    }

    #[test]
    fn strips_cover_every_row_once() {
        let (w, h) = (5, 37);
        let mut px = vec![0u32; w * h];
        in_strips(&mut px, w, 4, |n, y0, strip| {
            assert_eq!(y0, n * 4);
            for (i, p) in strip.iter_mut().enumerate() {
                *p += (y0 + i / w) as u32 + 1;
            }
        });
        for y in 0..h {
            assert!(px[y * w..(y + 1) * w].iter().all(|&p| p == y as u32 + 1), "row {y}");
        }
    }

    #[test]
    fn pack_round_trips() {
        assert_eq!(unpack(pack(1, 2, 3)), [1, 2, 3]);
        assert_eq!(byte(1.0), 255);
        assert_eq!(byte(0.5), 128);
    }
}
