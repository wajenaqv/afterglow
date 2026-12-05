//! The noise the shaders use, the same in Rust (sheen.wgsl hash3, vn, vnq):
//! for the few things a scene works out on the CPU, like where a reaction sits.

pub fn hash3(x: i32, y: i32, z: i32) -> f32 {
    // wrapping_mul: multiply and keep the low 32 bits, as the shader's u32 does
    let mut h = (x as u32).wrapping_mul(374761393).wrapping_add((y as u32).wrapping_mul(668265263)).wrapping_add((z as u32).wrapping_mul(2147483647));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h as f64 / 4294967296.0) as f32
}

/// Value noise with a smoother (quintic) blend between lattice points
pub fn vnq(x: f32, y: f32, s: i32) -> f32 {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x.floor(), y - y.floor());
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
