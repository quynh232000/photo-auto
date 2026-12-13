//! Spike D1b: own Rust demosaic over LibRaw's unpacked CFA data.
//!
//! - Bayer half-size: 2×2 binning (one RGB pixel per CFA quad).
//! - X-Trans third-size: 3×3 "superpixel" averaging.
//! - Bayer full-size: Malvar–He–Cutler (gradient-corrected bilinear, 5×5), row-parallel.
//!
//! Output is linear camera RGB (black-subtracted, scaled to 0..1, no WB, no matrix):
//! everything after demosaic belongs to `pa-color`.

use rayon::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cfa {
    Bayer,
    XTrans,
}

/// Visible CFA plane, black-subtracted and normalized to f32.
pub struct Plane {
    pub w: usize,
    pub h: usize,
    pub data: Vec<f32>,
    /// Color of each pixel position in the repeating pattern: 0=R, 1=G, 2=B.
    pub pattern: [[u8; 6]; 6],
    pub period: usize,
    pub cfa: Cfa,
}

pub struct Rgb {
    pub w: usize,
    pub h: usize,
    pub data: Vec<f32>, // interleaved RGB
}

impl Plane {
    #[inline(always)]
    fn color(&self, y: usize, x: usize) -> u8 {
        self.pattern[y % self.period][x % self.period]
    }
}

/// Build the normalized plane from raw u16 samples (rows parallel).
/// `black(y, x)` returns the black level at visible coordinates.
pub fn make_plane(
    raw: &[u16],
    pitch: usize,
    top: usize,
    left: usize,
    w: usize,
    h: usize,
    black: &(dyn Fn(usize, usize) -> f32 + Sync),
    white: f32,
    pattern: [[u8; 6]; 6],
    cfa: Cfa,
) -> Plane {
    let mut data = vec![0f32; w * h];
    data.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let src = &raw[(y + top) * pitch + left..(y + top) * pitch + left + w];
        for x in 0..w {
            let b = black(y, x);
            row[x] = ((src[x] as f32 - b) / (white - b)).max(0.0);
        }
    });
    let period = if cfa == Cfa::XTrans { 6 } else { 2 };
    Plane { w, h, data, pattern, period, cfa }
}

/// Bayer 2×2 binning → (w/2)×(h/2) RGB.
pub fn bayer_half(p: &Plane) -> Rgb {
    let (ow, oh) = (p.w / 2, p.h / 2);
    let mut out = vec![0f32; ow * oh * 3];
    out.par_chunks_mut(ow * 3).enumerate().for_each(|(oy, row)| {
        let y = oy * 2;
        for ox in 0..ow {
            let x = ox * 2;
            let mut acc = [0f32; 3];
            let mut n = [0f32; 3];
            for dy in 0..2 {
                for dx in 0..2 {
                    let c = p.color(y + dy, x + dx) as usize;
                    acc[c] += p.data[(y + dy) * p.w + x + dx];
                    n[c] += 1.0;
                }
            }
            for c in 0..3 {
                row[ox * 3 + c] = acc[c] / n[c].max(1.0);
            }
        }
    });
    Rgb { w: ow, h: oh, data: out }
}

/// X-Trans 3×3 superpixel → (w/3)×(h/3) RGB. Each 3×3 block holds 5 G + 2 R + 2 B.
pub fn xtrans_third(p: &Plane) -> Rgb {
    let (ow, oh) = (p.w / 3, p.h / 3);
    let mut out = vec![0f32; ow * oh * 3];
    out.par_chunks_mut(ow * 3).enumerate().for_each(|(oy, row)| {
        let y = oy * 3;
        for ox in 0..ow {
            let x = ox * 3;
            let mut acc = [0f32; 3];
            let mut n = [0f32; 3];
            for dy in 0..3 {
                for dx in 0..3 {
                    let c = p.color(y + dy, x + dx) as usize;
                    acc[c] += p.data[(y + dy) * p.w + x + dx];
                    n[c] += 1.0;
                }
            }
            for c in 0..3 {
                row[ox * 3 + c] = acc[c] / n[c].max(1.0);
            }
        }
    });
    Rgb { w: ow, h: oh, data: out }
}

/// Malvar–He–Cutler full-size Bayer demosaic. Interior rows use direct indexing;
/// the 2-pixel border clamps coordinates.
pub fn bayer_mhc(p: &Plane) -> Rgb {
    let (w, h) = (p.w, p.h);
    let d = &p.data;
    let mut out = vec![0f32; w * h * 3];

    out.par_chunks_mut(w * 3).enumerate().for_each(|(y, row)| {
        let border_row = y < 2 || y + 2 >= h;
        for x in 0..w {
            let at = |dy: isize, dx: isize| -> f32 {
                if border_row || x < 2 || x + 2 >= w {
                    let yy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                    let xx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    d[yy * w + xx]
                } else {
                    d[(y as isize + dy) as usize * w + (x as isize + dx) as usize]
                }
            };
            let c = at(0, 0);
            let n4 = at(-1, 0) + at(1, 0) + at(0, -1) + at(0, 1);
            let far_h = at(0, -2) + at(0, 2);
            let far_v = at(-2, 0) + at(2, 0);
            let diag = at(-1, -1) + at(-1, 1) + at(1, -1) + at(1, 1);
            let col = p.color(y, x);

            let (r, g, b);
            match col {
                1 => {
                    // Green pixel: is the horizontal neighbour red?
                    let red_in_row = p.color(y, x ^ 1) == 0;
                    let h_est = (5.0 * c + 4.0 * (at(0, -1) + at(0, 1)) - far_h - diag + 0.5 * far_v) / 8.0;
                    let v_est = (5.0 * c + 4.0 * (at(-1, 0) + at(1, 0)) - far_v - diag + 0.5 * far_h) / 8.0;
                    g = c;
                    if red_in_row {
                        r = h_est;
                        b = v_est;
                    } else {
                        r = v_est;
                        b = h_est;
                    }
                }
                _ => {
                    let g_est = (4.0 * c + 2.0 * n4 - far_h - far_v) / 8.0;
                    let other = (6.0 * c + 2.0 * diag - 1.5 * (far_h + far_v)) / 8.0;
                    g = g_est;
                    if col == 0 {
                        r = c;
                        b = other;
                    } else {
                        b = c;
                        r = other;
                    }
                }
            }
            row[x * 3] = r.max(0.0);
            row[x * 3 + 1] = g.max(0.0);
            row[x * 3 + 2] = b.max(0.0);
        }
    });
    Rgb { w, h, data: out }
}
