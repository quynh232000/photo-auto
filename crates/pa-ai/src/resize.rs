//! Thu nhỏ ảnh nhanh (SIMD) cho tiền xử lý AI, bọc `fast_image_resize`.
//!
//! `image::imageops::resize` không dùng SIMD: thu preview 2048 px về 640/224 px tốn 25–45 ms mỗi
//! lần trên máy dev, là phần lớn chi phí tiền xử lý. `fast_image_resize` (AVX2/SSE4.1/NEON) làm
//! cùng việc trong vài ms.

use fast_image_resize::{FilterType, ResizeAlg, ResizeOptions, Resizer};
use image::{GrayImage, RgbImage};

/// Bộ lọc dùng khi thu nhỏ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Filter {
    /// Tam giác (bilinear có xét diện tích khi thu nhỏ): nhanh, đủ cho phát hiện mặt và đo nét.
    Bilinear,
    /// Catmull-Rom (bicubic): cách thu ảnh model embedding được huấn luyện cùng.
    CatmullRom,
}

impl Filter {
    fn options(self) -> ResizeOptions {
        let f = match self {
            Self::Bilinear => FilterType::Bilinear,
            Self::CatmullRom => FilterType::CatmullRom,
        };
        ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(f))
            .use_alpha(false)
    }
}

/// Thu ảnh RGB về `w×h` (px, khác 0).
pub(crate) fn resize_rgb(img: &RgbImage, w: u32, h: u32, filter: Filter) -> RgbImage {
    let mut dst = RgbImage::new(w, h);
    if img.width() == 0 || img.height() == 0 {
        return dst;
    }
    Resizer::new()
        .resize(img, &mut dst, &filter.options())
        .expect("cùng kiểu điểm ảnh RGB8, kích thước khác 0");
    dst
}

/// Cắt vùng `(trái, trên, rộng, cao)` (px, số thực, nằm trong ảnh) của ảnh RGB rồi thu về `w×h`.
pub(crate) fn resize_rgb_crop(img: &RgbImage, crop: (f64, f64, f64, f64), w: u32, h: u32, filter: Filter) -> RgbImage {
    let mut dst = RgbImage::new(w, h);
    if img.width() == 0 || img.height() == 0 {
        return dst;
    }
    let opts = filter.options().crop(crop.0, crop.1, crop.2, crop.3);
    Resizer::new()
        .resize(img, &mut dst, &opts)
        .expect("cùng kiểu điểm ảnh RGB8, vùng cắt nằm trong ảnh");
    dst
}

/// Thu ảnh xám về `w×h` (px, khác 0).
pub(crate) fn resize_gray(img: &GrayImage, w: u32, h: u32, filter: Filter) -> GrayImage {
    resize_gray_crop(
        img,
        (0.0, 0.0, f64::from(img.width()), f64::from(img.height())),
        w,
        h,
        filter,
    )
}

/// Cắt vùng `(trái, trên, rộng, cao)` (px, số thực) của ảnh xám rồi thu về `w×h`.
pub(crate) fn resize_gray_crop(
    img: &GrayImage,
    crop: (f64, f64, f64, f64),
    w: u32,
    h: u32,
    filter: Filter,
) -> GrayImage {
    let mut dst = GrayImage::new(w, h);
    if img.width() == 0 || img.height() == 0 {
        return dst;
    }
    let opts = filter.options().crop(crop.0, crop.1, crop.2, crop.3);
    Resizer::new()
        .resize(img, &mut dst, &opts)
        .expect("cùng kiểu điểm ảnh L8, vùng cắt nằm trong ảnh");
    dst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_image_stays_flat() {
        let img = RgbImage::from_pixel(300, 200, image::Rgb([10, 120, 250]));
        let out = resize_rgb(&img, 64, 43, Filter::CatmullRom);
        assert_eq!(out.dimensions(), (64, 43));
        assert!(out.pixels().all(|p| p.0 == [10, 120, 250]));
        let g = GrayImage::from_pixel(100, 100, image::Luma([77]));
        let c = resize_gray_crop(&g, (10.0, 10.0, 50.0, 50.0), 16, 16, Filter::Bilinear);
        assert!(c.pixels().all(|p| p.0 == [77]));
    }
}
