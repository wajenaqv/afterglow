//! The clock's styles, as characters (src/wallpapers/clockstyles.js):
//! `clock_grid(style, text, ...)` gives rows of cells (character, dim); dim
//! cells (unlit dots, frames, depth) are drawn faint. Only plain ASCII.

use super::clockfonts::figlet;
use super::clocktime::Moment;
use std::f64::consts::TAU;

pub type Cell = (char, bool);
pub type Grid = Vec<Vec<Cell>>;

/// Every style, in the order Settings shows them
pub const STYLES: [&str; 19] = ["text", "slant", "heywajih", "big", "lcd", "doom", "lean", "isometric", "flip-dot", "split-flap", "constellation", "circuit", "extruded", "hatch", "rain", "binary", "dial", "bars", "words"];

/// The font weight a style is drawn in: bold, but the plain time
pub fn bold(style: &str) -> bool {
    style != "text"
}
/// How often a moving style changes, seconds (0: only with the minute)
pub fn every(style: &str) -> f64 {
    match style {
        "heywajih" | "bars" => 1.0,
        "rain" => 0.35,
        _ => 0.0,
    }
}

// ---- pixels: 5 x 7 digits (heywajih.com's clock font) ----
fn pix7(c: char) -> [&'static str; 7] {
    match c {
        '0' => ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
        '1' => ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
        '2' => ["01110", "10001", "00001", "00010", "00100", "01000", "11111"],
        '3' => ["11111", "00010", "00100", "00010", "00001", "10001", "01110"],
        '4' => ["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
        '5' => ["11111", "10000", "11110", "00001", "00001", "10001", "01110"],
        '6' => ["00110", "01000", "10000", "11110", "10001", "10001", "01110"],
        '7' => ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
        '8' => ["01110", "10001", "10001", "01110", "10001", "10001", "01110"],
        '9' => ["01110", "10001", "10001", "01111", "00001", "00010", "01100"],
        _ => ["0", "0", "1", "0", "1", "0", "0"], // single-pixel dots
    }
}
/// Seven rows of lit / unlit for the whole time
fn pixels(text: &str) -> Vec<Vec<bool>> {
    (0..7)
        .map(|y| {
            let mut row = Vec::new();
            for (i, c) in text.chars().enumerate() {
                if i > 0 {
                    row.push(false);
                }
                row.extend(pix7(c)[y].bytes().map(|b| b == b'1'));
            }
            row
        })
        .collect()
}
fn each_pixel(text: &str, mut f: impl FnMut(usize, usize)) {
    for (y, row) in pixels(text).iter().enumerate() {
        for (x, &on) in row.iter().enumerate() {
            if on {
                f(x, y);
            }
        }
    }
}

fn hash(x: i32, y: i32, s: i32) -> f64 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263) ^ ((s + 1) as u32).wrapping_mul(1274126177);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    (h ^ (h >> 16)) as f64 / 4294967296.0
}

// ---- a grid of cells ----
fn grid(w: usize, h: usize) -> Grid {
    vec![vec![(' ', false); w]; h]
}
fn put(g: &mut Grid, x: f64, y: f64, ch: char, dim: bool) {
    let (x, y) = ((x + 0.5).floor(), (y + 0.5).floor());
    if x >= 0.0 && y >= 0.0 && (y as usize) < g.len() && (x as usize) < g[y as usize].len() {
        g[y as usize][x as usize] = (ch, dim);
    }
}
fn write(g: &mut Grid, x: f64, y: f64, s: &str, dim: bool) {
    for (i, ch) in s.chars().enumerate() {
        put(g, x + i as f64, y, ch, dim);
    }
}
fn from_rows(rows: &[String]) -> Grid {
    let w = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
    rows.iter()
        .map(|r| {
            let mut row: Vec<Cell> = r.chars().map(|c| (c, false)).collect();
            row.resize(w, (' ', false));
            row
        })
        .collect()
}

fn figlet_grid(font: &str, text: &str) -> Grid {
    let rows = figlet(font, '0').len();
    from_rows(&(0..rows).map(|r| text.chars().map(|ch| figlet(font, ch)[r]).collect::<String>()).collect::<Vec<_>>())
}

// heywajih's logo ramp and its density ranges (light edge, edge, solid)
const RAMP: &[u8] = b".-:!+*=x#%@";
const RANGES: [(usize, usize); 4] = [(0, 0), (1, 4), (3, 7), (4, 9)];
fn heywajih(text: &str, now_ms: f64) -> Grid {
    const PX_W: usize = 3;
    const PX_H: usize = 2;
    let p = pixels(text);
    let lit = |x: i64, y: usize| x >= 0 && p[y / PX_H].get(x as usize / PX_W).copied().unwrap_or(false);
    let mut g = grid(p[0].len() * PX_W, 7 * PX_H);
    for y in 0..g.len() {
        for x in 0..g[0].len() {
            if !lit(x as i64, y) {
                continue;
            }
            // the outermost cell of a stroke (side to side) is lighter, the rest solid
            let (xi, yi) = (x as i32, y as i32);
            let d = if lit(x as i64 - 1, y) && lit(x as i64 + 1, y) { 3 } else if hash(xi, yi, 5) < 0.3 { 1 } else { 2 };
            let (a, b) = RANGES[d];
            // each character picks a new one about every 20 s
            let turn = (now_ms / 20_000.0 + hash(xi, yi, 9)).floor() as i32;
            g[y][x] = (RAMP[a + (hash(xi, yi, turn) * (b - a + 1) as f64) as usize] as char, false);
        }
    }
    g
}

// Seven segments: a top, b top-right, c bottom-right, d bottom, e bottom-left, f top-left, g middle
fn lcd(text: &str) -> Grid {
    let mut rows = vec![String::new(); 5];
    for ch in text.chars() {
        if ch == ':' {
            for (i, c) in ["   ", "   ", " o ", " o ", "   "].iter().enumerate() {
                rows[i] += c;
            }
            continue;
        }
        let s = ["abcdef", "bc", "abdeg", "abcdg", "bcfg", "acdfg", "acdefg", "abc", "abcdefg", "abcdfg"][ch as usize - '0' as usize];
        let on = |k: char, c: &str| if s.contains(k) { c.to_string() } else { " ".repeat(c.len()) };
        rows[0] += &format!(" {}  ", on('a', "___"));
        rows[1] += &format!("{}   {} ", on('f', "|"), on('b', "|"));
        rows[2] += &format!("{}{}{} ", on('f', "|"), on('g', "___"), on('b', "|"));
        rows[3] += &format!("{}   {} ", on('e', "|"), on('c', "|"));
        rows[4] += &format!("{}{}{} ", on('e', "|"), on('d', "___"), on('c', "|"));
    }
    from_rows(&rows)
}

// A bus sign: every dot there, the unlit ones faint
fn flip_dot(text: &str) -> Grid {
    pixels(text).iter().map(|r| r.iter().flat_map(|&on| if on { [('(', false), (')', false)] } else { [(' ', true), ('.', true)] }).collect()).collect()
}

// An airport board: a card per digit, its hinge at the sides
fn split_flap(text: &str) -> Grid {
    let mut g: Grid = vec![Vec::new(); 7];
    for c in text.chars() {
        let glyph = figlet("small", c);
        let w = if c == ':' { 5 } else { 11 };
        let mut part = grid(w, 7);
        if c != ':' {
            write(&mut part, 0.0, 0.0, &format!(".{}.", "-".repeat(w - 2)), true);
            write(&mut part, 0.0, 6.0, &format!("'{}'", "-".repeat(w - 2)), true);
            for y in 1..6 {
                for x in [0, w - 1] {
                    put(&mut part, x as f64, y as f64, if y == 3 { '+' } else { '|' }, true);
                }
            }
        }
        let x0 = ((w as f64 - glyph[0].chars().count() as f64) / 2.0).floor();
        for (y, r) in glyph.iter().enumerate() {
            for (x, ch) in r.chars().enumerate() {
                if ch != ' ' {
                    put(&mut part, x0 + x as f64, y as f64 + 1.0, ch, false);
                }
            }
        }
        for (y, r) in part.into_iter().enumerate() {
            g[y].extend(r);
        }
    }
    g
}

// Digits as strokes between points, in a box 2 wide and 4 tall
fn stars(c: char) -> &'static [(f64, f64)] {
    match c {
        '0' => &[(1.0, 0.0), (2.0, 1.0), (2.0, 3.0), (1.0, 4.0), (0.0, 3.0), (0.0, 1.0), (1.0, 0.0)],
        '1' => &[(0.2, 1.0), (1.2, 0.0), (1.2, 4.0)],
        '2' => &[(0.0, 1.0), (1.0, 0.0), (2.0, 1.0), (0.0, 4.0), (2.0, 4.0)],
        '3' => &[(0.0, 0.0), (2.0, 0.0), (1.0, 1.7), (2.0, 3.0), (1.0, 4.0), (0.0, 3.4)],
        '4' => &[(1.5, 4.0), (1.5, 0.0), (0.0, 2.7), (2.0, 2.7)],
        '5' => &[(2.0, 0.0), (0.2, 0.0), (0.0, 2.0), (1.4, 1.7), (2.0, 3.0), (1.0, 4.0), (0.0, 3.6)],
        '6' => &[(1.7, 0.0), (0.0, 2.4), (0.4, 3.8), (1.7, 3.8), (2.0, 2.6), (1.0, 2.0), (0.0, 2.4)],
        '7' => &[(0.0, 0.0), (2.0, 0.0), (0.7, 4.0)],
        '8' => &[(1.0, 0.0), (2.0, 1.0), (0.0, 3.0), (1.0, 4.0), (2.0, 3.0), (0.0, 1.0), (1.0, 0.0)],
        _ => &[(0.4, 4.0), (2.0, 1.6), (1.6, 0.2), (0.3, 0.2), (0.0, 1.4), (1.0, 2.0), (2.0, 1.6)],
    }
}
fn constellation(text: &str) -> Grid {
    let mut g = grid(text.chars().count() * 11, 11);
    let mut x0 = 0.0;
    for c in text.chars() {
        if c == ':' {
            put(&mut g, x0 + 1.0, 3.0, '*', false);
            put(&mut g, x0 + 1.0, 7.0, '*', false);
            x0 += 5.0;
            continue;
        }
        let at = |p: (f64, f64)| (x0 + p.0 * 4.0, p.1 * 2.5);
        let line = stars(c);
        for pair in line.windows(2) {
            let ((ax, ay), (bx, by)) = (at(pair[0]), at(pair[1]));
            let (dx, dy) = (bx - ax, by - ay);
            let n = dx.abs().max(dy.abs());
            let ch = if dx.abs() < 0.8 { '|' } else if dy.abs() < 0.8 { '-' } else if dx * dy > 0.0 { '\\' } else { '/' };
            let mut k = 1.0;
            while k < n {
                put(&mut g, ax + dx * k / n, ay + dy * k / n, ch, true);
                k += 1.0;
            }
        }
        for &p in line {
            let (x, y) = at(p);
            put(&mut g, x, y, '*', false);
        }
        x0 += 11.0;
    }
    let keep = (x0 - 2.0).max(0.0) as usize;
    g.into_iter().map(|r| r.into_iter().take(keep).collect()).collect()
}

fn traces(c: char) -> &'static [&'static [(f64, f64)]] {
    match c {
        '0' => &[&[(0.0, 0.0), (2.0, 0.0), (2.0, 4.0), (0.0, 4.0), (0.0, 0.0)]],
        '1' => &[&[(0.0, 1.0), (1.0, 0.0), (1.0, 4.0)], &[(0.0, 4.0), (2.0, 4.0)]],
        '2' => &[&[(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0), (0.0, 4.0), (2.0, 4.0)]],
        '3' => &[&[(0.0, 0.0), (2.0, 0.0), (2.0, 4.0), (0.0, 4.0)], &[(0.0, 2.0), (2.0, 2.0)]],
        '4' => &[&[(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)], &[(2.0, 0.0), (2.0, 4.0)]],
        '5' => &[&[(2.0, 0.0), (0.0, 0.0), (0.0, 2.0), (2.0, 2.0), (2.0, 4.0), (0.0, 4.0)]],
        '6' => &[&[(2.0, 0.0), (0.0, 0.0), (0.0, 4.0), (2.0, 4.0), (2.0, 2.0), (0.0, 2.0)]],
        '7' => &[&[(0.0, 0.0), (2.0, 0.0), (2.0, 4.0)]],
        '8' => &[&[(0.0, 0.0), (2.0, 0.0), (2.0, 4.0), (0.0, 4.0), (0.0, 0.0)], &[(0.0, 2.0), (2.0, 2.0)]],
        _ => &[&[(2.0, 2.0), (0.0, 2.0), (0.0, 0.0), (2.0, 0.0), (2.0, 4.0), (0.0, 4.0)]],
    }
}
fn circuit(text: &str) -> Grid {
    let mut g = grid(text.chars().count() * 10, 9);
    let mut x0 = 0.0;
    for c in text.chars() {
        if c == ':' {
            put(&mut g, x0 + 1.0, 2.0, 'o', false);
            put(&mut g, x0 + 1.0, 6.0, 'o', false);
            x0 += 4.0;
            continue;
        }
        for line in traces(c) {
            for pair in line.windows(2) {
                let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
                let n = ((bx - ax).abs() * 3.0).max((by - ay).abs() * 2.0);
                let mut k = 0.0;
                while k <= n {
                    put(&mut g, x0 + (ax + (bx - ax) * k / n) * 3.0, (ay + (by - ay) * k / n) * 2.0, if ay == by { '-' } else if ax == bx { '|' } else { '/' }, false);
                    k += 1.0;
                }
            }
            for (i, p) in line.iter().enumerate() {
                put(&mut g, x0 + p.0 * 3.0, p.1 * 2.0, if i == 0 || i == line.len() - 1 { 'o' } else { '+' }, false);
            }
        }
        x0 += 10.0;
    }
    let keep = (x0 - 2.0).max(0.0) as usize;
    g.into_iter().map(|r| r.into_iter().take(keep).collect()).collect()
}

// Solid digits, with a faint depth behind them
fn extruded(text: &str) -> Grid {
    let mut g = grid(pixels(text)[0].len() * 2 + 2, 9);
    for d in [2.0, 1.0] {
        each_pixel(text, |x, y| write(&mut g, x as f64 * 2.0 + d, y as f64 + d, "\\\\", true));
    }
    each_pixel(text, |x, y| write(&mut g, x as f64 * 2.0, y as f64, "##", false));
    g
}

// Leaning strokes
fn hatch(text: &str) -> Grid {
    let mut g = grid(pixels(text)[0].len() * 2 + 6, 7);
    each_pixel(text, |x, y| write(&mut g, (x * 2 + 6) as f64 - y as f64, y as f64, "//", false));
    g
}

// Digits lit inside falling code
const CODE: &[u8] = b"0123456789+-=<>*:.%#";
fn rain(text: &str, now_ms: f64) -> Grid {
    let (p, s) = (pixels(text), (now_ms / 350.0).floor() as i64);
    let mut g = grid(p[0].len() * 2 + 4, 9);
    for y in 0..g.len() {
        for x in 0..g[0].len() {
            let lit = y >= 1 && y - 1 < 7 && x >= 2 && p[y - 1].get((x - 2) >> 1).copied().unwrap_or(false);
            let falls = (y as i64 - s + x as i64 * 5).rem_euclid(11) < 4;
            if lit || falls {
                // (the web's hash, and its >>, take the low 32 bits of the step first)
                let seed = if lit { (s as i32) >> 3 } else { s as i32 };
                g[y][x] = (CODE[(hash(x as i32, y as i32, seed) * CODE.len() as f64) as usize] as char, !lit);
            }
        }
    }
    g
}

// A column per digit, a row per bit (8 4 2 1), the digit under it
fn binary(text: &str) -> Grid {
    let digits: Vec<u32> = format!("{text:0>5}").chars().filter_map(|c| c.to_digit(10)).collect();
    let mut g = grid(25, 6);
    let col = |i: usize| (4 + i * 5 + if i > 1 { 2 } else { 0 }) as f64;
    for (y, bit) in [8, 4, 2, 1].into_iter().enumerate() {
        put(&mut g, 0.0, y as f64, char::from_digit(bit, 10).unwrap(), true);
        for (i, &c) in digits.iter().enumerate() {
            let on = c & bit != 0;
            write(&mut g, col(i), y as f64, if on { "(@)" } else { "( )" }, !on);
        }
    }
    for (i, &c) in digits.iter().enumerate() {
        put(&mut g, col(i) + 1.0, 5.0, char::from_digit(c, 10).unwrap(), true);
    }
    g
}

// A round face
fn dial(m: &Moment) -> Grid {
    let mut g = grid(33, 17);
    let (cx, cy) = (16.0, 8.0);
    let at = |turn: f64, r: f64| (cx + (turn * TAU).sin() * 15.5 * r, cy - (turn * TAU).cos() * 7.8 * r);
    for i in 0..60 {
        let (x, y) = at(i as f64 / 60.0, 1.0);
        put(&mut g, x, y, if i % 5 != 0 { '.' } else { 'o' }, i % 15 != 0);
    }
    let mut hand = |turn: f64, len: f64, ch: char| {
        let mut r = 0.06;
        while r < len {
            let (x, y) = at(turn, r);
            put(&mut g, x, y, ch, false);
            r += 0.03;
        }
    };
    hand((m.hour as f64 + m.minute as f64 / 60.0) / 12.0, 0.52, '#');
    hand(m.minute as f64 / 60.0, 0.82, '*');
    put(&mut g, cx, cy, '@', false);
    g
}

// Hours, minutes and seconds filling up
fn bars(text: &str, m: &Moment, twelve: bool) -> Grid {
    let hours = if twelve { m.hour % 12 } else { m.hour };
    let mut g = grid(29, 5);
    let mut row = |y: f64, name: &str, share: f64, label: &str| {
        write(&mut g, 0.0, y, &format!("{name} ["), true);
        let full = (share * 22.0 + 0.5).floor() as usize;
        for i in 0..22 {
            put(&mut g, 3.0 + i as f64, y, if i < full { '#' } else { '-' }, i >= full);
        }
        write(&mut g, 25.0, y, "]", true);
        write(&mut g, 27.0, y, label, false);
    };
    let (h, min) = text.split_once(':').unwrap_or((text, ""));
    row(0.0, "h", hours as f64 / if twelve { 12.0 } else { 24.0 }, &format!("{h:>2}"));
    row(2.0, "m", m.minute as f64 / 60.0, min);
    row(4.0, "s", m.second as f64 / 60.0, &format!("{:02}", m.second));
    g
}

// The time in words, to the nearest five minutes
fn words(m: &Moment) -> Grid {
    const HOURS: [&str; 12] = ["twelve", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven"];
    let past = |n: u32| match n {
        5 => "five",
        10 => "ten",
        15 => "quarter",
        20 => "twenty",
        25 => "twenty five",
        _ => "half",
    };
    let five = ((m.minute as f64 / 5.0 + 0.5).floor() * 5.0) as u32;
    let (hour, next) = (HOURS[m.hour as usize % 12], HOURS[(m.hour as usize + 1) % 12]);
    let rows = match five {
        0 => [hour.to_string(), "o'clock".to_string()],
        60 => [next.to_string(), "o'clock".to_string()],
        f if f <= 30 => [format!("{} past", past(f)), hour.to_string()],
        f => [format!("{} to", past(60 - f)), next.to_string()],
    };
    from_rows(&rows)
}

/// The time as rows of cells. `text`: the time ("4:43"); `now_ms`: a clock in
/// milliseconds for the styles that move; `m`: the moment itself
pub fn clock_grid(style: &str, text: &str, now_ms: f64, m: &Moment, twelve: bool) -> Grid {
    match style {
        "text" => from_rows(&[text.to_string()]),
        "heywajih" => heywajih(text, now_ms),
        "big" | "doom" | "lean" | "isometric" => figlet_grid(style, text),
        "lcd" => lcd(text),
        "flip-dot" => flip_dot(text),
        "split-flap" => split_flap(text),
        "constellation" => constellation(text),
        "circuit" => circuit(text),
        "extruded" => extruded(text),
        "hatch" => hatch(text),
        "rain" => rain(text, now_ms),
        "binary" => binary(text),
        "dial" => dial(m),
        "bars" => bars(text, m, twelve),
        "words" => words(m),
        _ => figlet_grid("slant", text),
    }
}
