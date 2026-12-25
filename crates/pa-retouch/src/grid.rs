//! Lưới mà bản đồ da được tính trên đó: ảnh thu nhỏ, tuyến tính.

use rayon::prelude::*;

/// Cạnh dài tối đa của lưới (điểm). Mặt rộng 10 % ảnh còn ~200 điểm, đủ thấy vết nhỏ trên da.
pub const GRID_EDGE: usize = 2048;

/// Ảnh Rec.2020 tuyến tính thu nhỏ, đã xoay đúng chiều và chưa cắt.
#[derive(Debug, Clone, PartialEq)]
pub struct LinearGrid {
    /// Số cột.
    pub width: usize,
    /// Số hàng.
    pub height: usize,
    /// `width × height` điểm R, G, B theo hàng.
    pub rgb: Vec<[f32; 3]>,
}

impl LinearGrid {
    /// Thu ảnh `width × height` (px, khác 0) về cạnh dài `edge`; ảnh nhỏ hơn thì giữ nguyên cỡ.
    ///
    /// Mỗi điểm là trung bình theo **diện tích thật** của ô, kể cả phần lẻ ở mép ô, nên chi tiết không xê dịch
    /// khi tỉ lệ thu không chẵn: bản đồ phải khớp ảnh gốc tới từng nốt nhỏ. `pixel(x, y)` đọc điểm nguồn.
    /// Song song theo hàng.
    pub fn shrink(width: usize, height: usize, edge: usize, pixel: impl Fn(usize, usize) -> [f32; 3] + Sync) -> Self {
        let long = width.max(height);
        let side = |v: usize| {
            if long <= edge {
                v
            } else {
                ((v * edge + long / 2) / long).max(1)
            }
        };
        let (w, h) = (side(width), side(height));
        let columns: Vec<_> = (0..w).map(|x| cell(x, w, width)).collect();
        let mut rgb = vec![[0.0f32; 3]; w * h];
        rgb.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            for (sy, wy) in cell(y, h, height) {
                for (out, cols) in row.iter_mut().zip(&columns) {
                    for &(sx, wx) in cols {
                        let p = pixel(sx, sy);
                        for c in 0..3 {
                            out[c] += p[c] * wx * wy;
                        }
                    }
                }
            }
        });
        Self {
            width: w,
            height: h,
            rgb,
        }
    }
}

/// Các điểm nguồn mà ô thứ `i` (trong `n` ô) phủ trên một trục dài `src`, kèm tỉ trọng; tổng tỉ trọng là 1.
fn cell(i: usize, n: usize, src: usize) -> Vec<(usize, f32)> {
    let scale = src as f64 / n as f64;
    let (from, to) = (i as f64 * scale, (i + 1) as f64 * scale);
    (from as usize..src)
        .map(|s| {
            let covered = (to.min((s + 1) as f64) - from.max(s as f64)) / scale;
            (s, covered as f32)
        })
        .take_while(|&(_, w)| w > 1e-6)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dốc tuyến tính vẫn là dốc tuyến tính sau khi thu ở tỉ lệ lẻ: không điểm nào bị xê dịch.
    #[test]
    fn uneven_ratio_keeps_positions() {
        let g = LinearGrid::shrink(301, 150, 204, |x, y| [x as f32 + 0.5, y as f32 + 0.5, 1.0]);
        assert_eq!((g.width, g.height), (204, 102));
        for y in 0..g.height {
            for x in 0..g.width {
                let p = g.rgb[y * g.width + x];
                assert!((p[0] - (x as f32 + 0.5) * 301.0 / 204.0).abs() < 0.2, "{x}: {p:?}");
                assert!((p[1] - (y as f32 + 0.5) * 150.0 / 102.0).abs() < 0.2, "{y}: {p:?}");
                assert!((p[2] - 1.0).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn small_images_are_copied() {
        let g = LinearGrid::shrink(5, 3, 100, |x, y| [x as f32, y as f32, 0.0]);
        assert_eq!((g.width, g.height), (5, 3));
        assert_eq!(g.rgb[2 * 5 + 4], [4.0, 2.0, 0.0]);
    }
}
