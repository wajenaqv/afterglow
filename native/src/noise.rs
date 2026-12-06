//! The noise the shaders use, the same in Rust (sheen.wgsl hash3, vn, vnq):
//! for the few things a scene works out on the CPU, like where a reaction sits.

pub fn hash3(x: i32, y: i32, z: i32) -> f32 {
    // wrapping_mul: multiply and keep the low 32 bits, as the shader's u32 does
    let mut h = (x as u32).wrapping_mul(374761393).wrapping_add((y as u32).wrapping_mul(668265263)).wrapping_add((z as u32).wrapping_mul(2147483647));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    // as the shader does it: the number to the nearest f32, then / 2^32 (exact: a power of two)
    h as f32 * (1.0 / 4294967296.0)
}

/// floor(x) as a whole number. (`f32::floor` is a call into the maths library on
/// plain x86-64; cutting to a whole number and stepping down is one instruction or two.)
#[inline]
fn floor(x: f32) -> i32 {
    let i = x as i32;
    if i as f32 > x { i - 1 } else { i }
}

/// Value noise, a smooth (cubic) blend between lattice points (common.wgsl `vn`)
pub fn vn(x: f32, y: f32, s: i32) -> f32 {
    let (i, j) = (floor(x), floor(y));
    let (fx, fy) = (x - i as f32, y - j as f32);
    let (a, b, c, d) = (hash3(i, j, s), hash3(i + 1, j, s), hash3(i, j + 1, s), hash3(i + 1, j + 1, s));
    let u = fx * fx * (3.0 - 2.0 * fx);
    let v = fy * fy * (3.0 - 2.0 * fy);
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}

/// Value noise with a smoother (quintic) blend between lattice points
pub fn vnq(x: f32, y: f32, s: i32) -> f32 {
    let (i, j) = (floor(x), floor(y));
    let (fx, fy) = (x - i as f32, y - j as f32);
    let (a, b, c, d) = (hash3(i, j, s), hash3(i + 1, j, s), hash3(i, j + 1, s), hash3(i + 1, j + 1, s));
    let u = fx * fx * fx * (fx * (fx * 6.0 - 15.0) + 10.0);
    let v = fy * fy * fy * (fy * (fy * 6.0 - 15.0) + 10.0);
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}

pub fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// common.js seeded(): a small random generator that gives the web version's
/// numbers for the same seed, so seeded things (walks, layouts) come out the same
pub struct Seeded(u32);
impl Seeded {
    pub fn new(seed: i32) -> Seeded {
        Seeded(seed as u32)
    }
    /// The next number, 0..1
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b79f5);
        let s = self.0;
        let mut t = (s ^ (s >> 15)).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f64 / 4294967296.0
    }
}

/// common.js hash() as the web's JS gets it (a double), for scenes laid out on the CPU
pub fn hash(x: i32, y: i32, z: i32) -> f64 {
    let mut h = (x as u32).wrapping_mul(374761393).wrapping_add((y as u32).wrapping_mul(668265263)).wrapping_add((z as u32).wrapping_mul(2147483647));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    h as f64 / 4294967296.0
}

/// Smooth value noise on hash() (the scenes' vnoise)
pub fn vnoise(x: f64, y: f64, z: i32) -> f64 {
    let (xi, yi) = (x.floor(), y.floor());
    let (u, v) = (x - xi, y - yi);
    let (su, sv) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    let (xi, yi) = (xi as i32, yi as i32);
    let (a, b, c, d) = (hash(xi, yi, z), hash(xi + 1, yi, z), hash(xi, yi + 1, z), hash(xi + 1, yi + 1, z));
    a + (b - a) * su + (c - a) * sv + (a - b - c + d) * su * sv
}

pub fn sstep(a: f64, b: f64, v: f64) -> f64 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
