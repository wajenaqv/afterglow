//! The pictures the tools put above the windows (glass.rs): characters with a
//! soft glow, made on the CPU. Each function draws one moment of one thing;
//! the app (src-tauri/src/tools/) keeps the time and says where it goes.
//! Sizes are CSS px; `d` (a monitor's scale) turns them into physical ones.

use crate::overlay::draw::{Bitmap, Canvas, Rgb, Style, Type, WHITE, mix};

/// A picture for glass.rs `Look::Picture`: blue, green, red, alpha, premultiplied
pub struct Art {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

/// Words in a tool's box
const PALE: Rgb = [225.0, 232.0, 228.0];
const DIM: Rgb = [150.0, 160.0, 155.0];
const LINE: Rgb = [60.0, 66.0, 63.0];
const BLACK: Rgb = [0.0, 0.0, 0.0];

fn art(b: &Bitmap) -> Art {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let px = b.px.chunks_exact(4).flat_map(|p| [byte(p[2]), byte(p[1]), byte(p[0]), byte(p[3])]).collect();
    Art { w: b.w as u32, h: b.h as u32, px }
}

/// `s` with its middle at (x, y)
fn centred(ty: &mut Type, cv: &mut Canvas, s: &str, x: f32, y: f32, st: &Style) {
    let line = st.px * 1.3;
    let w = ty.width(s, st.px, st.bold);
    ty.text(cv, s, x - w / 2.0, y - line / 2.0, line, st);
}

// ---- find cursor ----

/// How long each look takes, seconds
pub const FIND_SECS: f32 = 1.8;

/// The side of the rings' picture (its middle is the cursor), physical px
pub fn rings_side(r: f32, d: f32) -> u32 {
    ((r + 26.0) * 2.0 * d).ceil() as u32
}

/// Three rings of characters close in on the cursor and leave a glow that fades
pub fn rings(ty: &mut Type, r: f32, d: f32, age: f32, colour: Rgb) -> Art {
    let side = rings_side(r, d);
    let mid = side as f32 / 2.0;
    let mut cv = Canvas::new(side as usize, side as usize);
    let px = 13.0 * d;
    for (k, ch) in ["·", "o", "O"].iter().enumerate() {
        let p = ((age - k as f32 * 0.1) / 0.75).clamp(0.0, 1.0);
        if p <= 0.0 || p >= 1.0 {
            continue;
        }
        let rad = r * (1.0 - p).powi(2) + 6.0;
        let n = ((std::f32::consts::TAU * rad / 10.0) as usize).max(6);
        let a = (1.0 - p) * 0.9 + 0.1;
        let st = Style::new(px, colour).alpha(a).glow(colour, a * 0.8);
        for i in 0..n {
            let at = i as f32 / n as f32 * std::f32::consts::TAU + k as f32;
            centred(ty, &mut cv, ch, mid + at.cos() * rad * d, mid + at.sin() * rad * d, &st);
        }
    }
    let glow = if age < 0.6 { 0.0 } else if age < 0.85 { (age - 0.6) / 0.25 } else { (1.0 - (age - 0.85) / 0.95).max(0.0) };
    if glow > 0.0 {
        centred(ty, &mut cv, "+", mid, mid, &Style::new(18.0 * d, colour).alpha(glow).glow(colour, glow));
    }
    art(&cv.finish(4.0 * d))
}

/// How dark the spotlight makes the rest of the screen
pub const SPOT_DARK: f32 = 0.62;

/// The spotlight's middle: a hole in the dark with a dotted rim. The dark
/// round it is four flat panes (the app's), as dark as this picture's edge.
pub fn spot(ty: &mut Type, r: f32, d: f32, colour: Rgb) -> Art {
    let side = ((r + 20.0) * 2.0 * d).ceil();
    let mid = side / 2.0;
    let mut cv = Canvas::new(side as usize, side as usize);
    for y in 0..side as i32 {
        for x in 0..side as i32 {
            let away = (x as f32 + 0.5 - mid).hypot(y as f32 + 0.5 - mid) - r * d;
            cv.ink.over(x, y, BLACK, SPOT_DARK * (away / (6.0 * d) + 0.5).clamp(0.0, 1.0));
        }
    }
    let n = ((std::f32::consts::TAU * r / 9.0) as usize).max(8);
    let st = Style::new(15.0 * d, colour).alpha(0.9).glow(colour, 0.6);
    for i in 0..n {
        let at = i as f32 / n as f32 * std::f32::consts::TAU;
        centred(ty, &mut cv, "·", mid + at.cos() * r * d, mid + at.sin() * r * d, &st);
    }
    art(&cv.finish(3.0 * d))
}

/// One arm pair of the crosshair: a line of characters `2 * reach` long,
/// fading to its ends, with a gap where the cursor is
pub fn arms(ty: &mut Type, reach: f32, d: f32, colour: Rgb, level: bool) -> Art {
    let (long, thin) = ((reach * 2.0 * d).ceil(), (22.0 * d).ceil());
    let (w, h) = if level { (long, thin) } else { (thin, long) };
    let mut cv = Canvas::new(w as usize, h as usize);
    let step = if level { 8.0 } else { 11.0 };
    let mut at = 12.0;
    while at < reach {
        let a = 1.0 - at / reach;
        let st = Style::new(13.0 * d, colour).alpha(a).glow(colour, a * 0.7);
        for side in [-1.0, 1.0] {
            let off = at * side * d;
            if level {
                centred(ty, &mut cv, "─", w / 2.0 + off, h / 2.0, &st);
            } else {
                centred(ty, &mut cv, "│", w / 2.0, h / 2.0 + off, &st);
            }
        }
        at += step;
    }
    art(&cv.finish(3.0 * d))
}

// ---- lines along the bottom of a monitor ----

/// How tall those are, CSS px
pub const FOOT: f32 = 26.0;

/// How bright a monitor is now: a line of characters as long as the level,
/// the number at its end
pub fn level_line(ty: &mut Type, w: u32, d: f32, level: u32, colour: Rgb) -> Art {
    let h = (FOOT * d).ceil();
    let mut cv = Canvas::new(w as usize, h as usize);
    let (px, line) = (14.0 * d, 18.0 * d);
    let cell = ty.cell(px, false);
    let end = w as f32 * level.min(100) as f32 / 100.0;
    let st = Style::new(px, colour).glow(colour, 0.9);
    let top = (h - line) / 2.0;
    let number = format!("{level}");
    let room = ty.width(&number, px, false) + cell * 2.0;
    // (at full the number still has its place)
    let end = end.min(w as f32 - room);
    let mut x = cell;
    while x + cell < end {
        ty.text(&mut cv, "─", x, top, line, &st);
        x += cell;
    }
    // a dark patch under the number, so it reads on a light window too
    cv.ink.round_rect(x + cell * 0.4, top, x + room, top + line, 3.0 * d, BLACK, 0.7);
    ty.text(&mut cv, &number, x + cell, top, line, &Style::new(px, mix(colour, WHITE, 0.6)).glow(colour, 0.7));
    art(&cv.finish(4.0 * d))
}

/// A round ends: light passing along the bottom, its head at `at` px
pub fn sweep(w: u32, d: f32, at: f32, colour: Rgb) -> Art {
    let h = (FOOT * d).ceil() as u32;
    glow_row(w, h, d, colour, |x| {
        let behind = at - x;
        if behind < 0.0 { (1.0 + behind / (30.0 * d)).max(0.0) } else { (1.0 - behind / (420.0 * d)).max(0.0) }
    })
}

/// The timer's end: the whole edge glows (the app fades it)
pub fn edge_glow(w: u32, d: f32, colour: Rgb) -> Art {
    let h = (FOOT * d).ceil() as u32;
    glow_row(w, h, d, colour, |_| 1.0)
}

/// Light rising from the bottom, `lit` (0..1) of it at each px along
fn glow_row(w: u32, h: u32, d: f32, colour: Rgb, lit: impl Fn(f32) -> f32) -> Art {
    let mut px = vec![0u8; (w * h * 4) as usize];
    let along: Vec<f32> = (0..w).map(|x| lit(x as f32)).collect();
    for y in 0..h {
        let up = (h - 1 - y) as f32 / d;
        // the line itself, then its bloom
        let (much, pale) = if up < 2.5 { (0.95, 0.35) } else { (0.5 * (-(up - 2.5) / 6.0).exp(), 0.0) };
        let c = mix(colour, WHITE, pale);
        for (x, k) in along.iter().enumerate() {
            let a = much * k;
            if a < 0.004 {
                continue;
            }
            let i = (y as usize * w as usize + x) * 4;
            for (n, v) in [c[2], c[1], c[0], 255.0].iter().enumerate() {
                px[i + n] = (v * a) as u8;
            }
        }
    }
    Art { w, h, px }
}

// ---- boxes of words ----

/// One line of a list: its words, whether it is the one picked now, and
/// whether it is the one in use
pub struct Choice {
    pub text: String,
    pub picked: bool,
    pub used: bool,
}

/// The outputs while the sound key is held: like Alt+Tab, as words
pub fn list(ty: &mut Type, d: f32, rows: &[Choice], colour: Rgb) -> Art {
    let (px, line, pad) = (15.0 * d, 26.0 * d, 16.0 * d);
    let wide = rows.iter().map(|r| ty.width(&r.text, px, false)).fold(0.0, f32::max);
    let cell = ty.cell(px, false);
    let (w, h) = ((wide + cell * 6.0 + pad * 2.0).ceil(), (line * rows.len() as f32 + pad * 1.4).ceil());
    let mut cv = Canvas::new(w as usize, h as usize);
    boxed(&mut cv, w, h, d);
    for (i, r) in rows.iter().enumerate() {
        let top = pad * 0.7 + i as f32 * line;
        let st = if r.picked { Style::new(px, colour).glow(colour, 0.7) } else { Style::new(px, DIM) };
        if r.picked {
            ty.text(&mut cv, ">", pad, top, line, &st);
        }
        ty.text(&mut cv, &r.text, pad + cell * 2.0, top, line, &st);
        if r.used {
            ty.text(&mut cv, "●", w - pad - cell, top, line, &Style::new(px, colour).glow(colour, 0.7));
        }
    }
    art(&cv.finish(4.0 * d))
}

/// A dark box with a thin line round it, the whole picture
fn boxed(cv: &mut Canvas, w: f32, h: f32, d: f32) {
    let t = d.max(1.0).round();
    cv.ink.rect(0.0, 0.0, w, h, LINE, 1.0);
    cv.ink.rect(t, t, w - t, h - t, BLACK, 1.0);
}

/// Dots beside the cursor while it rests (the desktop icons coming back)
pub fn dots(ty: &mut Type, d: f32, n: u32, colour: Rgb) -> Art {
    let (px, line) = (14.0 * d, 18.0 * d);
    let cell = ty.cell(px, false);
    let mut cv = Canvas::new((cell * 6.0 + 12.0 * d).ceil() as usize, (line + 4.0 * d).ceil() as usize);
    ty.text(&mut cv, &"·".repeat(n as usize), 6.0 * d, 2.0 * d, line, &Style::new(px, colour).glow(colour, 0.8));
    art(&cv.finish(3.0 * d))
}

/// The one line of help a screen test starts with
pub fn help(ty: &mut Type, d: f32, tip: &str, colour: Rgb) -> Art {
    let keys = "space next · Esc ends";
    let (px, line, pad) = (14.0 * d, 22.0 * d, 16.0 * d);
    let wide = ty.width(tip, px, false).max(ty.width(keys, px, false));
    let (w, h) = ((wide + pad * 2.0).ceil(), (line * 2.0 + pad).ceil());
    let mut cv = Canvas::new(w as usize, h as usize);
    cv.ink.rect(0.0, 0.0, w, h, BLACK, 0.85);
    centred(ty, &mut cv, tip, w / 2.0, pad / 2.0 + line / 2.0, &Style::new(px, colour).glow(colour, 0.5));
    centred(ty, &mut cv, keys, w / 2.0, pad / 2.0 + line * 1.5, &Style::new(px, DIM));
    art(&cv.finish(3.0 * d))
}

/// A ring round a dot marked in a test, readable on any plain colour
pub fn mark(d: f32) -> Art {
    let side = (30.0 * d).ceil() as usize;
    let mid = side as f32 / 2.0;
    let mut b = Bitmap::new(side, side);
    for y in 0..side {
        for x in 0..side {
            let r = (x as f32 + 0.5 - mid).hypot(y as f32 + 0.5 - mid) / d;
            let ring = |at: f32| (1.0 - (r - at).abs()).clamp(0.0, 1.0);
            b.over(x as i32, y as i32, BLACK, ring(11.0));
            b.over(x as i32, y as i32, WHITE, ring(12.4));
        }
    }
    art(&b)
}

/// Black on the left, `to` on the right, as smooth as 8 bits allow
pub fn ramp(w: u32, h: u32, to: [u8; 3]) -> Art {
    let row: Vec<u8> = (0..w)
        .flat_map(|x| {
            let k = x as f32 / (w.max(2) - 1) as f32;
            let v = to.map(|c| (c as f32 * k + 0.5) as u8);
            [v[2], v[1], v[0], 255]
        })
        .collect();
    Art { w, h, px: row.repeat(h as usize) }
}

// ---- the colour lens ----

/// The pixels the lens shows across and down (odd: the middle one is the cursor's)
pub const LENS: usize = 11;
/// Its circle, CSS px
const LENS_R: f32 = 60.0;
const LENS_CELL: f32 = 10.5;
const RAMP: &[u8] = b".:-=+*#%@";

/// The pixels under the cursor, larger, as characters: a character by how
/// bright a pixel is, in its colour, and the middle one's hex under them.
/// `px`: LENS x LENS pixels as (red, green, blue)
pub fn lens(ty: &mut Type, d: f32, px: &[[u8; 3]]) -> Art {
    let (w, h) = ((LENS_R * 2.0 + 14.0) * d, (LENS_R * 2.0 + 44.0) * d);
    let mut cv = Canvas::new(w.ceil() as usize, h.ceil() as usize);
    let (mx, my) = (w / 2.0, (LENS_R + 7.0) * d);
    let here = px.get(px.len() / 2).copied().unwrap_or_default();
    // the disc, and a ring round it in the colour itself
    for y in 0..cv.ink.h as i32 {
        for x in 0..cv.ink.w as i32 {
            let r = (x as f32 + 0.5 - mx).hypot(y as f32 + 0.5 - my) / d;
            cv.ink.over(x, y, BLACK, 0.94 * (LENS_R - r + 0.5).clamp(0.0, 1.0));
            cv.ink.over(x, y, LINE, (1.5 - (r - LENS_R - 3.2).abs()).clamp(0.0, 1.0));
            cv.ink.over(x, y, here.map(|c| c as f32), (2.0 - (r - LENS_R).abs()).clamp(0.0, 1.0));
        }
    }
    let half = (LENS / 2) as f32;
    for (i, c) in px.iter().enumerate().take(LENS * LENS) {
        let (cx, cy) = ((i % LENS) as f32 - half, (i / LENS) as f32 - half);
        let (x, y) = (cx * LENS_CELL, cy * LENS_CELL);
        if x.hypot(y) > LENS_R - 6.0 {
            continue;
        }
        let rgb = c.map(|v| v as f32);
        let lum = (0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]) / 255.0;
        let ch = RAMP[((lum * RAMP.len() as f32) as usize).min(RAMP.len() - 1)] as char;
        // the pixel itself as a small tile under its character, so even near-black ones tell apart
        let s = LENS_CELL / 2.0 * d;
        cv.ink.rect(mx + x * d - s, my + y * d - s, mx + x * d + s, my + y * d + s, rgb, 0.55);
        centred(ty, &mut cv, &ch.to_string(), mx + x * d, my + y * d, &Style::new(11.0 * d, mix(rgb, WHITE, 0.25)));
    }
    // the middle pixel's own box
    let (s, t) = (LENS_CELL / 2.0 * d + 1.0, d.max(1.0));
    for (x0, y0, x1, y1) in [(-s - t, -s - t, s + t, -s), (-s - t, s, s + t, s + t), (-s - t, -s, -s, s), (s, -s, s + t, s)] {
        cv.ink.rect(mx + x0, my + y0, mx + x1, my + y1, WHITE, 0.95);
    }
    let hex = format!("#{:02x}{:02x}{:02x}", here[0], here[1], here[2]);
    let (px, line) = (14.0 * d, 24.0 * d);
    let wide = ty.width(&hex, px, false) + 16.0 * d;
    let top = (LENS_R * 2.0 + 17.0) * d;
    cv.ink.rect(mx - wide / 2.0, top, mx + wide / 2.0, top + line, BLACK, 0.92);
    centred(ty, &mut cv, &hex, mx, top + line / 2.0, &Style::new(px, PALE));
    art(&cv.finish(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(a: &Art) -> usize {
        assert_eq!(a.px.len(), (a.w * a.h * 4) as usize);
        a.px.chunks_exact(4).filter(|p| p[3] > 20).count()
    }

    #[test]
    fn the_rings_close_in_and_fade_out() {
        let mut ty = Type::default();
        let green = [51.0, 255.0, 153.0];
        assert!(lit(&rings(&mut ty, 60.0, 1.0, 0.3, green)) > 100);
        // the last moment is empty: nothing is left on the screen
        assert_eq!(lit(&rings(&mut ty, 60.0, 1.0, FIND_SECS, green)), 0);
    }

    #[test]
    fn a_level_line_is_as_long_as_the_level() {
        let mut ty = Type::default();
        let end = |a: &Art| (0..a.w).rev().find(|&x| (0..a.h).any(|y| a.px[((y * a.w + x) * 4 + 3) as usize] > 60)).unwrap();
        let (low, high) = (end(&level_line(&mut ty, 1000, 1.0, 20, WHITE)), end(&level_line(&mut ty, 1000, 1.0, 80, WHITE)));
        assert!((180..300).contains(&low) && (780..900).contains(&high), "{low} {high}");
        // a full one still has room for its number
        assert!(end(&level_line(&mut ty, 1000, 1.0, 100, WHITE)) < 1000);
    }

    #[test]
    fn a_ramp_runs_from_black_to_its_colour() {
        let a = ramp(256, 2, [255, 0, 0]);
        assert_eq!(&a.px[..4], &[0, 0, 0, 255]);
        assert_eq!(&a.px[255 * 4..256 * 4], &[0, 0, 255, 255]);
    }

    #[test]
    fn the_lens_shows_the_middle_pixel_and_the_list_every_row() {
        let mut ty = Type::default();
        let mut px = vec![[0u8, 0, 0]; LENS * LENS];
        px[LENS * LENS / 2] = [255, 0, 0];
        assert!(lit(&lens(&mut ty, 1.0, &px)) > 5000);
        let rows = [Choice { text: "desk speakers".into(), picked: true, used: false }, Choice { text: "headphones".into(), picked: false, used: true }];
        let two = list(&mut ty, 1.0, &rows, WHITE);
        assert!(two.h > list(&mut ty, 1.0, &rows[..1], WHITE).h);
    }
}
