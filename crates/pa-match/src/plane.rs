//! Ảnh xám `f32` và các phép lọc dùng chung.

use crate::affine::Affine;
use fast_image_resize::{FilterType, ResizeAlg, ResizeOptions, Resizer};
use image::GrayImage;

/// Cộng vào phương sai (mức xám²) khi chuẩn hoá, để vùng phẳng chỉ có nhiễu không bị phóng to thành chi tiết.
const FLAT_VARIANCE: f32 = 9.0;

/// Ảnh xám `f32`, lưu theo hàng.
#[derive(Debug, Clone)]
pub(crate) struct Plane {
    pub w: usize,
    pub h: usize,
    pub data: Vec<f32>,
}

impl Plane {
    /// Đổi từ ảnh xám 8-bit, giữ thang 0–255.
    pub fn from_gray(img: &GrayImage) -> Self {
        Self {
            w: img.width() as usize,
            h: img.height() as usize,
            data: img.as_raw().iter().map(|&v| f32::from(v)).collect(),
        }
    }

    pub fn row(&self, y: usize) -> &[f32] {
        &self.data[y * self.w..][..self.w]
    }

    /// Ảnh mới, mỗi điểm là `f(a, b)` của hai ảnh cùng cỡ.
    pub fn zip(&self, other: &Self, f: impl Fn(f32, f32) -> f32) -> Self {
        let data = self.data.iter().zip(&other.data).map(|(&a, &b)| f(a, b)).collect();
        Self { data, ..*self }
    }

    /// Làm mờ Gauss, `sigma` px; ngoài mép lấy đối xứng.
    pub fn blur(&self, sigma: f32) -> Self {
        let radius = (sigma * 3.0).ceil() as usize;
        let weight = |i: usize| (-0.5 * (i as f32 / sigma).powi(2)).exp();
        let mut half: Vec<f32> = (0..=radius).map(weight).collect();
        let sum = half[0] + 2.0 * half[1..].iter().sum::<f32>();
        half.iter_mut().for_each(|v| *v /= sum);

        let (w, h) = (self.w, self.h);
        // Ngang: nối thêm mép cho mỗi hàng rồi cộng dồn từng cặp đối xứng (trình biên dịch vector hoá được).
        let mut across = vec![0f32; w * h];
        let mut line = vec![0f32; w + 2 * radius];
        for (y, out) in across.chunks_exact_mut(w).enumerate() {
            let src = self.row(y);
            line[radius..radius + w].copy_from_slice(src);
            for i in 0..radius {
                line[radius - 1 - i] = src[mirror(-1 - i as isize, w)];
                line[radius + w + i] = src[mirror((w + i) as isize, w)];
            }
            for (o, v) in out.iter_mut().zip(src) {
                *o = v * half[0];
            }
            for (i, &k) in half.iter().enumerate().skip(1) {
                let (left, right) = (&line[radius - i..][..w], &line[radius + i..][..w]);
                for ((o, l), r) in out.iter_mut().zip(left).zip(right) {
                    *o += k * (l + r);
                }
            }
        }
        // Dọc: cộng dồn cả hàng.
        let mut data = vec![0f32; w * h];
        for (y, out) in data.chunks_exact_mut(w).enumerate() {
            let row = |dy: isize| &across[mirror(y as isize + dy, h) * w..][..w];
            for (o, v) in out.iter_mut().zip(row(0)) {
                *o = v * half[0];
            }
            for (i, &k) in half.iter().enumerate().skip(1) {
                for ((o, u), d) in out.iter_mut().zip(row(-(i as isize))).zip(row(i as isize)) {
                    *o += k * (u + d);
                }
            }
        }
        Self { w, h, data }
    }

    /// Chuẩn hoá tương phản cục bộ trong cửa sổ `sigma` px: hết khác biệt về sáng, màu, đường cong; chỉ còn chi tiết.
    pub fn local_norm(&self, sigma: f32) -> Self {
        let mean = self.blur(sigma);
        let power = self.zip(self, |a, b| a * b).blur(sigma);
        let data = self.data.iter().zip(&mean.data).zip(&power.data);
        let data = data
            .map(|((&v, &m), &p)| (v - m) / ((p - m * m).max(0.0) + FLAT_VARIANCE).sqrt())
            .collect();
        Self { data, ..*self }
    }

    /// Giá trị nội suy song tuyến tại `(x, y)`; `None` khi ra ngoài ảnh.
    #[inline]
    pub fn sample(&self, x: f32, y: f32) -> Option<f32> {
        let (x0, y0) = (x.floor(), y.floor());
        if !(x0 >= 0.0 && y0 >= 0.0 && x0 + 1.0 < self.w as f32 && y0 + 1.0 < self.h as f32) {
            return None;
        }
        let (fx, fy) = (x - x0, y - y0);
        let i = y0 as usize * self.w + x0 as usize;
        let top = self.data[i] * (1.0 - fx) + self.data[i + 1] * fx;
        let below = self.data[i + self.w] * (1.0 - fx) + self.data[i + self.w + 1] * fx;
        Some(top * (1.0 - fy) + below * fy)
    }

    /// Ảnh cỡ `w×h` lấy từ `self` theo `map` (toạ độ ảnh mới → toạ độ `self`). Ngoài ảnh là 0.
    pub fn warp(&self, map: &Affine, w: usize, h: usize) -> Self {
        let mut data = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = map.apply(x as f64, y as f64);
                data.push(self.sample(sx as f32, sy as f32).unwrap_or(0.0));
            }
        }
        Self { w, h, data }
    }
}

/// Chỉ số đối xứng qua mép (`-1 → 1`), luôn nằm trong `0..n`.
fn mirror(i: isize, n: usize) -> usize {
    let last = n as isize - 1;
    if last <= 0 {
        return 0;
    }
    let i = i.rem_euclid(2 * last);
    (if i > last { 2 * last - i } else { i }) as usize
}

/// Thu hoặc phóng ảnh xám về `w×h` (px, khác 0); thu nhỏ thì lấy trung bình vùng nên không bị răng cưa.
pub(crate) fn resize(img: &GrayImage, w: u32, h: u32) -> GrayImage {
    let mut dst = GrayImage::new(w, h);
    if img.width() == 0 || img.height() == 0 {
        return dst;
    }
    let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
    Resizer::new()
        .resize(img, &mut dst, &opts)
        .expect("cùng kiểu điểm ảnh L8, kích thước khác 0");
    dst
}

/// Thu ảnh xám cho cạnh dài còn `edge` px; không phóng to.
pub(crate) fn fit(img: &GrayImage, edge: u32) -> GrayImage {
    let (w, h) = img.dimensions();
    let s = f64::from(edge) / f64::from(w.max(h).max(1));
    if s >= 1.0 {
        return img.clone();
    }
    let side = |v: u32| ((f64::from(v) * s).round() as u32).max(1);
    resize(img, side(w), side(h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_keeps_flat_and_mass() {
        let flat = Plane {
            w: 9,
            h: 5,
            data: vec![7.0; 45],
        };
        assert!(flat.blur(4.0).data.iter().all(|v| (v - 7.0).abs() < 1e-3));
        let mut dot = Plane {
            w: 31,
            h: 31,
            data: vec![0.0; 961],
        };
        dot.data[15 * 31 + 15] = 1.0;
        let b = dot.blur(2.0);
        assert!((b.data.iter().sum::<f32>() - 1.0).abs() < 1e-3);
        assert!((b.data[15 * 31 + 12] - b.data[12 * 31 + 15]).abs() < 1e-6);
    }

    /// Đổi sáng và tương phản không làm đổi ảnh đã chuẩn hoá ở vùng có chi tiết.
    #[test]
    fn local_norm_ignores_brightness_and_contrast() {
        let img = |gain: f32, lift: f32| Plane {
            w: 40,
            h: 40,
            data: (0..1600).map(|i| ((i * 7919 % 97) as f32) * gain + lift).collect(),
        };
        let (a, b) = (img(1.0, 0.0).local_norm(4.0), img(0.6, 50.0).local_norm(4.0));
        assert!(a.data.iter().zip(&b.data).all(|(x, y)| (x - y).abs() < 0.05));
    }
}
