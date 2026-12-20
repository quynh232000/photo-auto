//! Chỉ số chất lượng thô không cần model (05 §4.1 bước 4–5): độ nét, mờ chuyển động, phơi sáng.
//!
//! Đây là **số đo thô** (Analysis). Chuẩn hoá theo ISO, ghép trọng số thành điểm tổng và đặt
//! ngưỡng Pick/Reject thuộc bước Culling (05 §4.3), để hiệu chỉnh lại mà không phải đo lại.
//!
//! | Chỉ số | Cách đo |
//! |---|---|
//! | `sharpness` | phương sai Laplacian 4 lân cận trên ảnh xám cạnh dài 1024 px, lưới 4×4, lấy P90 các ô (chủ thể thường chỉ chiếm vài ô) |
//! | `motion_blur` | độ đồng hướng của gradient (structure tensor toàn ảnh): 0 = gradient mọi hướng, 1 = chỉ một hướng (vệt mờ) |
//! | `highlight_clip` / `shadow_clip` | tỉ lệ điểm ảnh có luma > 0,98 / < 0,02 |
//! | mặt | phương sai Laplacian của crop mặt thu về 128×128 ([`face_sharpness`]) |
//!
//! Thang giá trị: luma 0..255 (ảnh preview sRGB 8-bit).

use crate::resize::{Filter, resize_gray, resize_gray_crop};
use image::{GrayImage, RgbImage};
use serde::{Deserialize, Serialize};

/// Cạnh dài của ảnh xám dùng đo độ nét toàn ảnh (px, 05 §4.1).
pub const SHARPNESS_EDGE: u32 = 1024;
/// Số ô mỗi chiều của lưới đo độ nét.
const GRID: usize = 4;
/// Cạnh crop mặt khi đo độ nét trên mặt (px).
pub const FACE_CROP_EDGE: u32 = 128;
/// Mặt nhỏ hơn cạnh này (px trên ảnh xám đầy đủ) thì không đo độ nét (quá ít chi tiết).
const MIN_FACE_PX: f32 = 24.0;

/// Chỉ số chất lượng toàn ảnh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalQuality {
    /// P90 phương sai Laplacian của 16 ô (thang luma 0..255).
    pub sharpness: f32,
    /// Phương sai Laplacian từng ô, theo hàng (trên → dưới, trái → phải).
    pub sharpness_cells: Vec<f32>,
    /// Độ đồng hướng gradient 0..1 (cao = nghi mờ chuyển động).
    pub motion_blur: f32,
    /// Tỉ lệ điểm ảnh cháy sáng (luma > 0,98).
    pub highlight_clip: f32,
    /// Tỉ lệ điểm ảnh tối đen (luma < 0,02).
    pub shadow_clip: f32,
}

/// Ảnh xám (luma Rec.709 trên giá trị đã mã hoá) cùng kích thước ảnh nguồn.
///
/// Trọng số nguyên `(54·R + 183·G + 19·B + 128) >> 8` (tổng 256, lệch ≤ 1 mức so với số thực).
pub fn luma(img: &RgbImage) -> GrayImage {
    let (w, h) = img.dimensions();
    let mut out = GrayImage::new(w, h);
    for (o, p) in out.as_mut().iter_mut().zip(img.as_raw().as_chunks::<3>().0) {
        let y = 54 * u32::from(p[0]) + 183 * u32::from(p[1]) + 19 * u32::from(p[2]) + 128;
        *o = (y >> 8) as u8;
    }
    out
}

/// Đo các chỉ số toàn ảnh từ ảnh xám `gray` (thường là [`luma`] của preview).
///
/// Chi phí: vài ms với preview 2048 px (thu về 1024 px rồi một lượt Laplacian + gradient).
pub fn global_quality(gray: &GrayImage) -> GlobalQuality {
    let (highlight_clip, shadow_clip) = clipping(gray);
    let small = downscale(gray, SHARPNESS_EDGE);
    let cells = laplacian_cells(&small);
    GlobalQuality {
        sharpness: percentile(&cells, 0.9),
        sharpness_cells: cells,
        motion_blur: coherence(&small),
        highlight_clip,
        shadow_clip,
    }
}

/// Độ nét trên một mặt: phương sai Laplacian của crop `bbox` (chuẩn hoá 0..1 theo `gray`) thu về
/// 128×128. `None` nếu mặt nhỏ hơn 24 px hoặc nằm ngoài ảnh.
pub fn face_sharpness(gray: &GrayImage, bbox: &[f32; 4]) -> Option<f32> {
    let (w, h) = (gray.width() as f32, gray.height() as f32);
    let x0 = (bbox[0] * w).max(0.0);
    let y0 = (bbox[1] * h).max(0.0);
    let x1 = ((bbox[0] + bbox[2]) * w).min(w);
    let y1 = ((bbox[1] + bbox[3]) * h).min(h);
    if x1 - x0 < MIN_FACE_PX || y1 - y0 < MIN_FACE_PX {
        return None;
    }
    let crop = resize_gray_crop(
        gray,
        (f64::from(x0), f64::from(y0), f64::from(x1 - x0), f64::from(y1 - y0)),
        FACE_CROP_EDGE,
        FACE_CROP_EDGE,
        Filter::Bilinear,
    );
    let (sum, sum2, n) = laplacian_sums(&crop, 1, 1, FACE_CROP_EDGE as usize - 1, FACE_CROP_EDGE as usize - 1);
    Some(variance(sum, sum2, n))
}

/// Thu ảnh xám về cạnh dài `edge` (giữ nguyên nếu đã nhỏ hơn).
fn downscale(gray: &GrayImage, edge: u32) -> GrayImage {
    let (w, h) = gray.dimensions();
    let long = w.max(h);
    if long <= edge {
        return gray.clone();
    }
    let s = edge as f32 / long as f32;
    let nw = ((w as f32 * s).round() as u32).max(1);
    let nh = ((h as f32 * s).round() as u32).max(1);
    resize_gray(gray, nw, nh, Filter::Bilinear)
}

/// Tỉ lệ điểm ảnh cháy (> 0,98·255) và đen (< 0,02·255).
fn clipping(gray: &GrayImage) -> (f32, f32) {
    let px = gray.as_raw();
    if px.is_empty() {
        return (0.0, 0.0);
    }
    let (hi_th, lo_th) = (0.98 * 255.0, 0.02 * 255.0);
    let (mut hi, mut lo) = (0usize, 0usize);
    for &p in px {
        let v = f32::from(p);
        hi += usize::from(v > hi_th);
        lo += usize::from(v < lo_th);
    }
    let n = px.len() as f32;
    (hi as f32 / n, lo as f32 / n)
}

/// Tổng, tổng bình phương và số điểm của Laplacian 4 lân cận trong vùng `[x0, x1) × [y0, y1)`
/// (chỉ điểm có đủ 4 lân cận).
fn laplacian_sums(g: &GrayImage, x0: usize, y0: usize, x1: usize, y1: usize) -> (f64, f64, usize) {
    let w = g.width() as usize;
    let h = g.height() as usize;
    let px = g.as_raw();
    let (x0, y0) = (x0.max(1), y0.max(1));
    let (x1, y1) = (x1.min(w.saturating_sub(1)), y1.min(h.saturating_sub(1)));
    let (mut sum, mut sum2, mut n) = (0f64, 0f64, 0usize);
    for y in y0..y1 {
        let row = y * w;
        let mut s = 0f32;
        let mut s2 = 0f32;
        for x in x0..x1 {
            let i = row + x;
            let l = 4.0 * f32::from(px[i])
                - f32::from(px[i - 1])
                - f32::from(px[i + 1])
                - f32::from(px[i - w])
                - f32::from(px[i + w]);
            s += l;
            s2 += l * l;
        }
        sum += f64::from(s);
        sum2 += f64::from(s2);
        n += x1.saturating_sub(x0);
    }
    (sum, sum2, n)
}

/// Phương sai từ tổng và tổng bình phương.
fn variance(sum: f64, sum2: f64, n: usize) -> f32 {
    if n == 0 {
        return 0.0;
    }
    let mean = sum / n as f64;
    (sum2 / n as f64 - mean * mean).max(0.0) as f32
}

/// Phương sai Laplacian từng ô của lưới 4×4.
fn laplacian_cells(g: &GrayImage) -> Vec<f32> {
    let (w, h) = (g.width() as usize, g.height() as usize);
    let mut cells = Vec::with_capacity(GRID * GRID);
    for gy in 0..GRID {
        for gx in 0..GRID {
            let (x0, x1) = (gx * w / GRID, (gx + 1) * w / GRID);
            let (y0, y1) = (gy * h / GRID, (gy + 1) * h / GRID);
            let (s, s2, n) = laplacian_sums(g, x0, y0, x1, y1);
            cells.push(variance(s, s2, n));
        }
    }
    cells
}

/// Phân vị `q` (0..1) bằng nội suy tuyến tính.
fn percentile(values: &[f32], q: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut v = values.to_vec();
    v.sort_by(f32::total_cmp);
    let pos = q.clamp(0.0, 1.0) * (v.len() - 1) as f32;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    v[lo] + (v[hi] - v[lo]) * (pos - lo as f32)
}

/// Độ đồng hướng của gradient trên toàn ảnh (structure tensor):
/// `sqrt((Jxx − Jyy)² + 4·Jxy²) / (Jxx + Jyy)`, 0..1.
fn coherence(g: &GrayImage) -> f32 {
    let (w, h) = (g.width() as usize, g.height() as usize);
    if w < 3 || h < 3 {
        return 0.0;
    }
    let px = g.as_raw();
    let (mut jxx, mut jyy, mut jxy) = (0f64, 0f64, 0f64);
    for y in 1..h - 1 {
        let (mut sxx, mut syy, mut sxy) = (0f32, 0f32, 0f32);
        for x in 1..w - 1 {
            let i = y * w + x;
            let gx = (f32::from(px[i + 1]) - f32::from(px[i - 1])) * 0.5;
            let gy = (f32::from(px[i + w]) - f32::from(px[i - w])) * 0.5;
            sxx += gx * gx;
            syy += gy * gy;
            sxy += gx * gy;
        }
        jxx += f64::from(sxx);
        jyy += f64::from(syy);
        jxy += f64::from(sxy);
    }
    let tr = jxx + jyy;
    if tr < 1e-9 {
        return 0.0;
    }
    (((jxx - jyy).powi(2) + 4.0 * jxy * jxy).sqrt() / tr) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker(w: u32, h: u32, cell: u32) -> GrayImage {
        GrayImage::from_fn(w, h, |x, y| {
            image::Luma([if (x / cell + y / cell).is_multiple_of(2) {
                30
            } else {
                220
            }])
        })
    }

    #[test]
    fn blur_lowers_sharpness() {
        let sharp = checker(1200, 800, 4);
        let blurred = image::imageops::blur(&sharp, 3.0);
        let a = global_quality(&sharp);
        let b = global_quality(&blurred);
        assert_eq!(a.sharpness_cells.len(), 16);
        assert!(a.sharpness > 4.0 * b.sharpness, "{} vs {}", a.sharpness, b.sharpness);
    }

    #[test]
    fn stripes_are_coherent_checker_is_not() {
        let stripes = GrayImage::from_fn(512, 512, |x, _| {
            image::Luma([if (x / 3).is_multiple_of(2) { 0 } else { 255 }])
        });
        assert!(global_quality(&stripes).motion_blur > 0.95);
        assert!(global_quality(&checker(512, 512, 7)).motion_blur < 0.2);
    }

    #[test]
    fn clipping_fractions() {
        let g = GrayImage::from_fn(100, 100, |x, _| {
            image::Luma([if x < 25 {
                255
            } else if x < 75 {
                128
            } else {
                0
            }])
        });
        let q = global_quality(&g);
        assert!((q.highlight_clip - 0.25).abs() < 1e-6);
        assert!((q.shadow_clip - 0.25).abs() < 1e-6);
    }

    #[test]
    fn face_sharpness_needs_big_enough_face() {
        let g = checker(1000, 1000, 3);
        assert!(face_sharpness(&g, &[0.1, 0.1, 0.01, 0.01]).is_none());
        let s = face_sharpness(&g, &[0.1, 0.1, 0.2, 0.2]).unwrap();
        let b = face_sharpness(&image::imageops::blur(&g, 4.0), &[0.1, 0.1, 0.2, 0.2]).unwrap();
        assert!(s > b, "{s} vs {b}");
    }

    #[test]
    fn luma_weights() {
        let img = RgbImage::from_pixel(2, 2, image::Rgb([255, 0, 0]));
        assert_eq!(luma(&img).get_pixel(0, 0)[0], 54);
        assert!((percentile(&[1.0, 2.0, 3.0, 4.0, 5.0], 0.9) - 4.6).abs() < 1e-6);
    }
}
