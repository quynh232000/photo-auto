//! Demosaic full-size tự viết bằng Rust theo ADR-12:
//! - Luôn nhân WB as-shot **trước** demosaic (bắt buộc theo kết quả spike D3a).
//! - Bayer: thuật toán Malvar–He–Cutler (2004) nhân chập 5×5 chất lượng cao, song song theo hàng.
//! - Fujifilm X-Trans: nội suy lân cận 3×3 có trọng số theo kênh, song song theo hàng.

use pa_raw::{CameraRgb, CfaImage, CfaPattern, Channel};
use rayon::prelude::*;

/// Đọc giá trị CFA tại `(x, y)` (phản chiếu tại biên) đã nhân sẵn hệ số WB as-shot của kênh đó.
#[inline]
fn wb_sample(cfa: &CfaImage, wb: [f32; 3], x: isize, y: isize) -> f32 {
    let cx = x.clamp(0, cfa.width as isize - 1) as usize;
    let cy = y.clamp(0, cfa.height as isize - 1) as usize;
    let ch = cfa.pattern.at(cy, cx) as usize;
    cfa.get(cy, cx) * wb[ch]
}

/// Demosaic full-size [`CfaImage`] sau khi nhân `as_shot_wb`, trả về [`CameraRgb`] tuyến tính.
pub fn demosaic_cfa(cfa: &CfaImage, as_shot_wb: [f32; 3]) -> CameraRgb {
    match &cfa.pattern {
        CfaPattern::Bayer(_) => demosaic_bayer_mhc(cfa, as_shot_wb),
        CfaPattern::XTrans(_) => demosaic_xtrans(cfa, as_shot_wb),
    }
}

/// Malvar–He–Cutler (2004) 5×5 linear demosaic cho cảm biến Bayer.
fn demosaic_bayer_mhc(cfa: &CfaImage, wb: [f32; 3]) -> CameraRgb {
    let w = cfa.width;
    let h = cfa.height;
    let mut data = vec![0.0f32; w * h * 3];

    data.par_chunks_exact_mut(w * 3).enumerate().for_each(|(y, row)| {
        let yi = y as isize;
        for x in 0..w {
            let xi = x as isize;
            let ch = cfa.pattern.at(y, x);
            let s = |dx: isize, dy: isize| wb_sample(cfa, wb, xi + dx, yi + dy);

            let c = s(0, 0);
            let (r, g, b) = match ch {
                Channel::R | Channel::B => {
                    // G tại vị trí R hoặc B: kernel 5×5 Malvar–He–Cutler.
                    let g_val = (4.0 * c + 2.0 * (s(-1, 0) + s(1, 0) + s(0, -1) + s(0, 1))
                        - (s(-2, 0) + s(2, 0) + s(0, -2) + s(0, 2)))
                        * 0.125;
                    // Kênh đối diện (B tại R, hoặc R tại B).
                    let opp = (6.0 * c + 2.0 * (s(-1, -1) + s(1, -1) + s(-1, 1) + s(1, 1))
                        - 1.5 * (s(-2, 0) + s(2, 0) + s(0, -2) + s(0, 2)))
                        * 0.125;
                    if ch == Channel::R {
                        (c, g_val, opp)
                    } else {
                        (opp, g_val, c)
                    }
                }
                Channel::G => {
                    // Xác định hàng hiện tại là hàng chứa Red hay chứa Blue.
                    let left_ch = if x > 0 {
                        cfa.pattern.at(y, x - 1)
                    } else if x + 1 < w {
                        cfa.pattern.at(y, x + 1)
                    } else {
                        Channel::R
                    };
                    // Kênh cùng hàng (trái/phải).
                    let horiz = (5.0 * c + 4.0 * (s(-1, 0) + s(1, 0))
                        - (s(-1, -1) + s(1, -1) + s(-1, 1) + s(1, 1) + s(-2, 0) + s(2, 0))
                        + 0.5 * (s(0, -2) + s(0, 2)))
                        * 0.125;
                    // Kênh cùng cột (trên/dưới).
                    let vert = (5.0 * c + 4.0 * (s(0, -1) + s(0, 1))
                        - (s(-1, -1) + s(1, -1) + s(-1, 1) + s(1, 1) + s(0, -2) + s(0, 2))
                        + 0.5 * (s(-2, 0) + s(2, 0)))
                        * 0.125;
                    if left_ch == Channel::R {
                        (horiz, c, vert)
                    } else {
                        (vert, c, horiz)
                    }
                }
            };

            let dst = &mut row[x * 3..x * 3 + 3];
            dst[0] = r.max(0.0);
            dst[1] = g.max(0.0);
            dst[2] = b.max(0.0);
        }
    });

    CameraRgb {
        width: w,
        height: h,
        data,
    }
}

/// Nội suy full-size cho cảm biến Fujifilm X-Trans (mẫu 6×6) bằng cửa sổ 3×3 có trọng số khoảng cách.
fn demosaic_xtrans(cfa: &CfaImage, wb: [f32; 3]) -> CameraRgb {
    let w = cfa.width;
    let h = cfa.height;
    let mut data = vec![0.0f32; w * h * 3];

    data.par_chunks_exact_mut(w * 3).enumerate().for_each(|(y, row)| {
        let yi = y as isize;
        for x in 0..w {
            let xi = x as isize;
            let center_ch = cfa.pattern.at(y, x) as usize;
            let mut sum = [0.0f32; 3];
            let mut weight = [0.0f32; 3];

            for dy in -1isize..=1 {
                let cy = (yi + dy).clamp(0, h as isize - 1) as usize;
                for dx in -1isize..=1 {
                    let cx = (xi + dx).clamp(0, w as isize - 1) as usize;
                    let ch = cfa.pattern.at(cy, cx) as usize;
                    let w_dist = if dx == 0 && dy == 0 {
                        4.0
                    } else if dx == 0 || dy == 0 {
                        2.0
                    } else {
                        1.0
                    };
                    sum[ch] += cfa.get(cy, cx) * wb[ch] * w_dist;
                    weight[ch] += w_dist;
                }
            }

            let dst = &mut row[x * 3..x * 3 + 3];
            for c in 0..3 {
                dst[c] = if c == center_ch {
                    (cfa.get(y, x) * wb[c]).max(0.0)
                } else if weight[c] > 0.0 {
                    (sum[c] / weight[c]).max(0.0)
                } else {
                    0.0
                };
            }
        }
    });

    CameraRgb {
        width: w,
        height: h,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bayer_mhc_preserves_uniform_color() {
        // Mặt phẳng màu đồng nhất (R=0.4, G=0.5, B=0.2) trên mẫu RGGB 8×8.
        let pattern = CfaPattern::Bayer([[Channel::R, Channel::G], [Channel::G, Channel::B]]);
        let vals = [0.4f32, 0.5, 0.2];
        let mut data = vec![0.0f32; 64];
        for y in 0..8 {
            for x in 0..8 {
                let ch = pattern.at(y, x) as usize;
                data[y * 8 + x] = vals[ch];
            }
        }
        let cfa = CfaImage {
            width: 8,
            height: 8,
            pattern,
            data,
        };
        let rgb = demosaic_cfa(&cfa, [1.0, 1.0, 1.0]);
        for px in rgb.data.as_chunks::<3>().0 {
            assert!((px[0] - 0.4).abs() < 1e-4);
            assert!((px[1] - 0.5).abs() < 1e-4);
            assert!((px[2] - 0.2).abs() < 1e-4);
        }
    }
}
