//! Gộp điểm CFA thành ảnh RGB nhỏ hơn, không cần demosaic: nguồn của **ảnh làm việc**
//! (`WorkingImage`, 05 §1, ADR-12).
//!
//! - Bayer: mỗi ô 2×2 (1 R, 2 G, 1 B) thành 1 điểm RGB → ½ cạnh (45 MP → ~11 MP).
//! - X-Trans: mỗi ô 3×3 (2 R, 5 G, 2 B) thành 1 điểm RGB → ⅓ cạnh (40 MP → ~4,5 MP).
//!
//! Kết quả vẫn là camera RGB tuyến tính, chưa WB: `pa-color` đổi sang Rec.2020 và f16 rồi
//! mới thành `WorkingImage`. Chạy song song theo hàng (rayon); trung bình từng kênh nên không
//! cần WB trước (khác demosaic).

use crate::cfa::{CfaImage, CfaPattern};
use rayon::prelude::*;

/// Ảnh camera RGB tuyến tính, 3 kênh xen kẽ (R, G, B), f32.
#[derive(Debug, Clone)]
pub struct CameraRgb {
    /// Chiều rộng (px).
    pub width: usize,
    /// Chiều cao (px).
    pub height: usize,
    /// `width × height × 3` giá trị, theo hàng.
    pub data: Vec<f32>,
}

/// Hệ số thu nhỏ khi gộp điểm: 2 cho Bayer, 3 cho X-Trans.
pub fn bin_factor(pattern: &CfaPattern) -> usize {
    match pattern {
        CfaPattern::Bayer(_) => 2,
        CfaPattern::XTrans(_) => 3,
    }
}

/// Gộp điểm CFA thành camera RGB (½ cạnh với Bayer, ⅓ cạnh với X-Trans).
///
/// Hàng/cột lẻ ở mép không đủ một ô bị bỏ. Mỗi kênh = trung bình các điểm cùng màu trong ô.
/// Hiệu năng (spike D1b, i5-10300H): ~30–60 ms cho ảnh 24–45 MP.
pub fn bin_cfa(cfa: &CfaImage) -> CameraRgb {
    let k = bin_factor(&cfa.pattern);
    let (width, height) = (cfa.width / k, cfa.height / k);
    let mut data = vec![0f32; width * height * 3];
    data.par_chunks_mut(width * 3).enumerate().for_each(|(oy, row)| {
        let y0 = oy * k;
        for (ox, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let x0 = ox * k;
            let mut sum = [0f32; 3];
            let mut n = [0u32; 3];
            for y in y0..y0 + k {
                for x in x0..x0 + k {
                    let c = cfa.pattern.at(y, x) as usize;
                    sum[c] += cfa.get(y, x);
                    n[c] += 1;
                }
            }
            for c in 0..3 {
                px[c] = if n[c] > 0 { sum[c] / n[c] as f32 } else { 0.0 };
            }
        }
    });
    CameraRgb { width, height, data }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfa::Channel::{self, B, G, R};

    /// Tạo CFA phẳng: mỗi điểm mang giá trị của kênh nó thuộc về.
    fn flat(pattern: CfaPattern, w: usize, h: usize, rgb: [f32; 3]) -> CfaImage {
        let data = (0..h)
            .flat_map(|y| (0..w).map(move |x| rgb[pattern.at(y, x) as usize]))
            .collect();
        CfaImage {
            width: w,
            height: h,
            data,
            pattern,
        }
    }

    #[test]
    fn bayer_halves_and_keeps_channel_means() {
        let img = flat(CfaPattern::Bayer([[R, G], [G, B]]), 9, 7, [0.25, 0.5, 0.75]);
        let out = bin_cfa(&img);
        assert_eq!((out.width, out.height), (4, 3));
        assert!(out.data.chunks(3).all(|p| p == [0.25, 0.5, 0.75]));
    }

    #[test]
    fn xtrans_thirds_and_keeps_channel_means() {
        // Mẫu X-Trans thật của Fujifilm (gốc tại vùng hữu ích).
        const X: [[Channel; 6]; 6] = [
            [G, G, R, G, G, B],
            [G, G, B, G, G, R],
            [B, R, G, R, B, G],
            [G, G, B, G, G, R],
            [G, G, R, G, G, B],
            [R, B, G, B, R, G],
        ];
        let img = flat(CfaPattern::XTrans(X), 12, 12, [0.1, 0.2, 0.3]);
        let out = bin_cfa(&img);
        assert_eq!((out.width, out.height), (4, 4));
        for p in out.data.chunks(3) {
            assert!((p[0] - 0.1).abs() < 1e-6 && (p[1] - 0.2).abs() < 1e-6 && (p[2] - 0.3).abs() < 1e-6);
        }
    }
}
