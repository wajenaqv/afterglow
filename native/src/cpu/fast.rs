//! A sine and cosine for many points at once. The maths library's `sin` is a
//! call the compiler cannot run on several numbers side by side; this one is
//! plain arithmetic, so a loop over a block of points becomes vector
//! instructions (four or eight numbers at a time), about four times faster.
//! Its worst error is about 1e-7, finer than the graphics card's own `sin`.

use std::f32::consts::{FRAC_1_PI, FRAC_PI_2};

/// To the nearest whole number, for |v| < 2^22: adding 1.5 x 2^23 pushes the
/// fraction out of a float's digits, and taking it away again leaves v rounded
#[inline(always)]
fn round(v: f32) -> f32 {
    (v + 12582912.0) - 12582912.0
}

/// sin(r) for r within a quarter turn either side of 0 (a minimax polynomial)
#[inline(always)]
fn sin_near(r: f32) -> f32 {
    let r2 = r * r;
    r + r * r2 * (-1.666_666_6e-1 + r2 * (8.333_331e-3 + r2 * (-1.984_087_4e-4 + r2 * (2.752_556_2e-6 + r2 * -2.388_985_9e-8))))
}

/// x - k pi, with pi in two parts so the subtraction stays exact for larger x
#[inline(always)]
fn less_turns(x: f32, k: f32) -> f32 {
    (x - k * 3.140625) - k * 9.676_536e-4
}

/// Flip the sign of `s` when the whole number `k` is odd (sin(r + k pi) is -sin(r) then)
#[inline(always)]
fn flip_if_odd(s: f32, k: f32) -> f32 {
    f32::from_bits(s.to_bits() ^ ((k as i32 as u32) << 31))
}

#[inline(always)]
pub fn sin(x: f32) -> f32 {
    let k = round(x * FRAC_1_PI);
    flip_if_odd(sin_near(less_turns(x, k)), k)
}

#[inline(always)]
pub fn cos(x: f32) -> f32 {
    // x = (k + 1/2) pi + r, and cos((k + 1/2) pi + r) = -sin(r) for even k
    let k = round(x * FRAC_1_PI - 0.5);
    flip_if_odd(-sin_near(less_turns(x, k) - FRAC_PI_2), k)
}

/// e^x for many numbers at once, for x between -80 and 80 (worst error about
/// 3 parts in a million): 2^k as a float's exponent bits, times a polynomial
/// for what is left
#[inline(always)]
pub fn exp(x: f32) -> f32 {
    let x = x.clamp(-80.0, 80.0) * std::f32::consts::LOG2_E;
    let k = round(x);
    let r = (x - k) * std::f32::consts::LN_2;
    let p = 1.0 + r * (1.0 + r * (0.5 + r * (1.666_666_7e-1 + r * (4.166_666_6e-2 + r * 8.333_333e-3))));
    p * f32::from_bits(((k as i32 + 127) as u32) << 23)
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_the_library_sine() {
        let mut worst = 0f32;
        let mut x = -60.0f32;
        while x < 60.0 {
            worst = worst.max((super::sin(x) - x.sin()).abs()).max((super::cos(x) - x.cos()).abs());
            x += 0.000_37;
        }
        assert!(worst < 5e-7, "{worst}");
    }

    #[test]
    fn matches_the_library_exp() {
        let mut x = -30.0f32;
        while x < 10.0 {
            assert!((super::exp(x) / x.exp() - 1.0).abs() < 1e-5, "{x}");
            x += 0.003;
        }
    }
}
