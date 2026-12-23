//! Ảnh làm việc (`WorkingImage`, 05-pipeline-spec §1, ADR-12): từ file gốc ra điểm ảnh Rec.2020
//! tuyến tính, đã xoay đúng chiều, không qua demosaic đầy đủ.
//!
//! - RAW: `unpack` → gộp điểm CFA (½ cạnh với Bayer, ⅓ với X-Trans) → WB as-shot → khôi phục vùng
//!   cháy → Rec.2020.
//! - JPEG: giải mã → sRGB sang tuyến tính → Rec.2020, giữ nguyên cỡ.
//!
//! Điểm ảnh được tính lúc đọc ([`WorkingImage::pixel`]), nên mỗi nơi dùng chỉ trả tiền cho thứ mình
//! cần: màn Develop đóng gói cả ảnh thành RGBA16F, Smart Normalize chỉ lấy bản thu nhỏ
//! ([`WorkingImage::downscale`]).

use crate::error::Result;
use image::{ImageReader, RgbImage};
use pa_color::{HighlightRecovery, Mat3, SRGB_TO_REC2020, camera_to_rec2020, mul_vec, srgb_to_linear};
use pa_raw::{CameraRgb, Orientation, RawFile, bin_cfa};
use rayon::prelude::*;
use std::path::Path;

/// Ảnh làm việc của một file gốc. Đọc được từ nhiều luồng cùng lúc.
#[derive(Debug, Clone)]
pub struct WorkingImage {
    /// Chiều rộng sau khi xoay đúng chiều hiển thị (px).
    pub width: usize,
    /// Chiều cao sau khi xoay (px).
    pub height: usize,
    pixels: Pixels,
}

/// Dữ liệu điểm ảnh gốc và cách đổi nó sang Rec.2020.
#[derive(Debug, Clone)]
enum Pixels {
    /// Camera RGB đã gộp điểm, chưa WB, chưa xoay.
    Camera {
        rgb: CameraRgb,
        wb: [f32; 3],
        recovery: HighlightRecovery,
        to_rec2020: Mat3,
        orientation: Orientation,
    },
    /// Ảnh sRGB 8-bit và bảng đổi 256 mức sang tuyến tính.
    Srgb8 { img: RgbImage, to_linear: Box<[f32; 256]> },
}

/// Ảnh Rec.2020 tuyến tính thu nhỏ, `f32`.
#[derive(Debug, Clone, PartialEq)]
pub struct LinearImage {
    /// Số cột.
    pub width: usize,
    /// Số hàng.
    pub height: usize,
    /// `width × height` điểm ảnh R, G, B theo hàng.
    pub rgb: Vec<[f32; 3]>,
}

impl WorkingImage {
    /// Giải mã ảnh làm việc từ RAW đang mở. Chủ yếu là thời gian `unpack` của LibRaw (đơn luồng,
    /// ~100–300 ms với ảnh 24–45 MP); gộp điểm chạy song song.
    ///
    /// # Errors
    /// [`crate::RenderError::Raw`] khi LibRaw không giải nén được dữ liệu cảm biến.
    pub fn from_raw(raw: &mut RawFile) -> Result<Self> {
        let orientation = raw.metadata().orientation;
        let color = raw.camera_color();
        let rgb = bin_cfa(&raw.unpack()?);
        let (width, height) = if orientation.swaps_axes() {
            (rgb.height, rgb.width)
        } else {
            (rgb.width, rgb.height)
        };
        Ok(Self {
            width,
            height,
            pixels: Pixels::Camera {
                rgb,
                wb: color.as_shot_wb,
                recovery: HighlightRecovery::new(color.as_shot_wb),
                to_rec2020: camera_to_rec2020(&color.cam_to_srgb),
                orientation,
            },
        })
    }

    /// Giải mã một file JPEG (ảnh không có RAW, hoặc RAW của máy chưa hỗ trợ).
    ///
    /// # Errors
    /// [`crate::RenderError::Io`] / [`crate::RenderError::Image`] khi không đọc hoặc giải mã được.
    pub fn from_jpeg(path: &Path) -> Result<Self> {
        let img = ImageReader::open(path)?.with_guessed_format()?.decode()?.to_rgb8();
        Ok(Self {
            width: img.width() as usize,
            height: img.height() as usize,
            pixels: Pixels::Srgb8 {
                img,
                to_linear: Box::new(std::array::from_fn(|v| srgb_to_linear(v as f32 / 255.0))),
            },
        })
    }

    /// Điểm ảnh Rec.2020 tuyến tính tại `(x, y)` theo chiều hiển thị. Kênh có thể âm nhẹ khi màu
    /// nằm ngoài Rec.2020. Panic nếu ra ngoài ảnh. Hot path: gọi cho từng điểm của cả ảnh.
    #[inline]
    pub fn pixel(&self, x: usize, y: usize) -> [f32; 3] {
        match &self.pixels {
            Pixels::Camera {
                rgb,
                wb,
                recovery,
                to_rec2020,
                orientation,
            } => {
                let (sx, sy) = orient(x, y, rgb.width, rgb.height, *orientation);
                let i = (sy * rgb.width + sx) * 3;
                let camera = std::array::from_fn(|c| rgb.data[i + c] * wb[c]);
                mul_vec(to_rec2020, recovery.apply(camera))
            }
            Pixels::Srgb8 { img, to_linear } => {
                let p = img.get_pixel(x as u32, y as u32).0;
                mul_vec(&SRGB_TO_REC2020, p.map(|v| to_linear[usize::from(v)]))
            }
        }
    }

    /// Bản thu nhỏ có cạnh dài `edge` px (không phóng to ảnh nhỏ hơn). Mỗi điểm là trung bình của
    /// **mọi** điểm nguồn trong ô của nó, ở miền tuyến tính, nên giảm nhiễu mà không lệch sáng.
    /// Song song theo hàng.
    ///
    /// # Panics
    /// Khi `edge` bằng 0.
    pub fn downscale(&self, edge: usize) -> LinearImage {
        assert!(edge > 0, "cạnh dài phải khác 0");
        let long = self.width.max(self.height);
        let side = |v: usize| {
            if long <= edge {
                v
            } else {
                ((v * edge + long / 2) / long).max(1)
            }
        };
        let (width, height) = (side(self.width), side(self.height));
        let mut rgb = vec![[0.0f32; 3]; width * height];
        rgb.par_chunks_exact_mut(width).enumerate().for_each(|(y, row)| {
            let rows = cell(y, height, self.height);
            for (x, out) in row.iter_mut().enumerate() {
                let cols = cell(x, width, self.width);
                let n = (rows.len() * cols.len()) as f32;
                for sy in rows.clone() {
                    for sx in cols.clone() {
                        let p = self.pixel(sx, sy);
                        for c in 0..3 {
                            out[c] += p[c];
                        }
                    }
                }
                *out = out.map(|v| v / n);
            }
        });
        LinearImage { width, height, rgb }
    }
}

/// Khoảng chỉ số nguồn mà ô đích `i` phủ, khi chia `src` điểm thành `dst` ô (`dst ≤ src`).
fn cell(i: usize, dst: usize, src: usize) -> std::ops::Range<usize> {
    i * src / dst..(i + 1) * src / dst
}

/// Ánh xạ toạ độ hiển thị `(dx, dy)` về toạ độ cảm biến theo hướng EXIF. `src_w`, `src_h` là kích
/// thước **trước** khi xoay (px).
#[inline]
pub(crate) fn orient(dx: usize, dy: usize, src_w: usize, src_h: usize, orientation: Orientation) -> (usize, usize) {
    match orientation {
        Orientation::Normal => (dx, dy),
        Orientation::Rotate180 => (src_w - 1 - dx, src_h - 1 - dy),
        Orientation::Rotate90Cw => (dy, src_h - 1 - dx),
        Orientation::Rotate90Ccw => (src_w - 1 - dy, dx),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ảnh camera 6×4 không cần đổi màu: kênh R = cột, G = hàng.
    fn camera(orientation: Orientation) -> WorkingImage {
        let (w, h) = (6usize, 4usize);
        let data = (0..h)
            .flat_map(|y| (0..w).flat_map(move |x| [x as f32 * 0.01, y as f32 * 0.01, 0.0]))
            .collect();
        let (width, height) = if orientation.swaps_axes() { (h, w) } else { (w, h) };
        WorkingImage {
            width,
            height,
            pixels: Pixels::Camera {
                rgb: CameraRgb {
                    width: w,
                    height: h,
                    data,
                },
                wb: [1.0; 3],
                recovery: HighlightRecovery::new([1.0; 3]),
                to_rec2020: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                orientation,
            },
        }
    }

    /// Góc trên trái của ảnh hiển thị lấy đúng góc cảm biến với mọi hướng.
    #[test]
    fn pixel_follows_orientation() {
        let corner = |o| camera(o).pixel(0, 0).map(|v| (v * 100.0).round());
        assert_eq!(corner(Orientation::Normal), [0.0, 0.0, 0.0]);
        assert_eq!(corner(Orientation::Rotate180), [5.0, 3.0, 0.0]);
        assert_eq!(corner(Orientation::Rotate90Cw), [0.0, 3.0, 0.0]);
        assert_eq!(corner(Orientation::Rotate90Ccw), [5.0, 0.0, 0.0]);
    }

    /// Thu nhỏ giữ nguyên trung bình toàn ảnh và tỉ lệ khung.
    #[test]
    fn downscale_keeps_the_mean() {
        for o in [Orientation::Normal, Orientation::Rotate90Cw] {
            let img = camera(o);
            let small = img.downscale(3);
            assert_eq!(small.width.max(small.height), 3);
            assert_eq!(small.width.min(small.height), 2);
            let mean = |c: usize| small.rgb.iter().map(|p| p[c]).sum::<f32>() / small.rgb.len() as f32;
            assert!((mean(0) - 0.025).abs() < 1e-5, "{}", mean(0));
            assert!((mean(1) - 0.015).abs() < 1e-5, "{}", mean(1));
        }
    }

    /// Ảnh nhỏ hơn cỡ yêu cầu thì giữ nguyên từng điểm.
    #[test]
    fn downscale_never_enlarges() {
        let img = camera(Orientation::Normal);
        let same = img.downscale(100);
        assert_eq!((same.width, same.height), (6, 4));
        assert_eq!(same.rgb[6 + 5], img.pixel(5, 1));
    }

    /// JPEG xám trung tính ra Rec.2020 trung tính với độ sáng tuyến tính đúng.
    #[test]
    fn jpeg_is_decoded_to_linear() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("xám.jpg");
        RgbImage::from_pixel(32, 16, image::Rgb([128; 3]))
            .save(&path)
            .expect("ghi JPEG");
        let img = WorkingImage::from_jpeg(&path).expect("đọc JPEG");
        assert_eq!((img.width, img.height), (32, 16));
        let expected = srgb_to_linear(128.0 / 255.0);
        for v in img.pixel(10, 10) {
            assert!((v - expected).abs() < 5e-3, "{v} ≠ {expected}");
        }
    }
}
