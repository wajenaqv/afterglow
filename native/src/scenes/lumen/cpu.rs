//! lumen.wgsl's picture on the CPU: the glow, then each cell's character over
//! it. Keep the two in step.

use crate::cpu::air::{ONE, Over, blurred, weights};
use crate::cpu::fast::exp;
use crate::cpu::{Frame, in_bands};
use crate::gpu::Dims;
use crate::noise::{hash3, smooth};
use crate::scenes::points::{COVER, GLYPHS};

pub struct Picture {
    cols: usize,
    over: Over,
}

impl Picture {
    pub fn new(d: Dims) -> Picture {
        Picture { cols: d.cols as usize, over: Over::new(d, GLYPHS, 1) }
    }

    /// `light` of each cell; the blur's steps and the glow's strength (lumen.wgsl u.x[0])
    pub fn draw(&self, frame: &mut Frame, light: &[[f32; 3]], [across, down, glow, _]: [f32; 4]) {
        let soft = blurred(light, self.cols, &weights(across), &weights(down));
        let mut air = vec![[0i32; 3]; light.len()];
        for (o, s) in air.iter_mut().zip(&soft) {
            *o = s.map(|v| (0.6 * (1.0 - exp(-v * glow)) * ONE) as i32);
        }
        self.over.draw(frame, &air, &self.characters(light));
    }

    /// Each cell's colour and character (0 none, else its slot + 1): `sampleCell`
    fn characters(&self, light: &[[f32; 3]]) -> Vec<[u8; 4]> {
        let (cols, rows) = (self.cols, light.len() / self.cols);
        let mut out = vec![[0u8; 4]; light.len()];
        in_bands(&mut out, cols, |r0, band| {
            for (n, o) in band.iter_mut().enumerate() {
                let (c, r) = (n % cols, r0 + n / cols);
                let mut s = [0.0f32; 3];
                for y in r.saturating_sub(1)..(r + 2).min(rows) {
                    for x in c.saturating_sub(1)..(c + 2).min(cols) {
                        let w = if x == c { 0.8 } else { 0.1 } * if y == r { 0.8 } else { 0.1 };
                        for k in 0..3 {
                            s[k] += light[y * cols + x][k] * w;
                        }
                    }
                }
                let top = s[0].max(s[1]).max(s[2]);
                if top <= 1e-6 {
                    continue;
                }
                let full = 1.0 - (-top * 0.95).exp();
                let tone = 0.44 * full.powf(1.1);
                let (mut g, mut lift) = (0, 0.8);
                if tone < 0.05 {
                    if hash3(c as i32, r as i32, 5) >= (tone / 0.05).powf(1.1) {
                        continue;
                    }
                } else {
                    while g < 10 && COVER[g] < tone * 1.2 {
                        g += 1;
                    }
                    lift = (1.15 * tone / COVER[g]).clamp(0.6, 1.0);
                }
                let white = 0.22 * smooth(0.75, 1.0, full);
                let q = s.map(|v| {
                    let v = v / top;
                    (((v + (1.0 - v) * white) * lift).clamp(0.0, 1.0) * 63.0 + 0.5).floor() as u8 * 4
                });
                *o = [q[0], q[1], q[2], g as u8 + 1];
            }
        });
        out
    }
}
