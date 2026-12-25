//! Ảnh làm việc (`WorkingImage`, 05-pipeline-spec §1, ADR-12): từ file gốc ra điểm ảnh Rec.2020
//! tuyến tính, đã xoay đúng chiều, không qua demosaic đầy đủ.
//!
//! - RAW: `unpack` → gộp điểm CFA (½ cạnh với Bayer, ⅓ với X-Trans) → WB as-shot → khôi phục vùng
//!   cháy → Rec.2020.
//! - JPEG: giải mã → sRGB sang tuyến tính → Rec.2020 → gỡ tone map của máy ảnh ([`JpegDecode`]), giữ
//!   nguyên cỡ.
//!
//! Điểm ảnh được tính lúc đọc ([`WorkingImage::pixel`]), nên mỗi nơi dùng chỉ trả tiền cho thứ mình
//! cần: màn Develop đóng gói cả ảnh thành RGBA16F, Smart Normalize chỉ lấy bản thu nhỏ
//! ([`WorkingImage::downscale`]).

use crate::demosaic::demosaic_cfa;
use crate::error::Result;
use image::{ImageReader, RgbImage};
use pa_color::{
    Engine, HighlightRecovery, Mat3, NOMINAL_BASELINE_EV, SRGB_TO_REC2020, ToneMap, camera_to_rec2020, mul_vec,
    srgb_to_linear,
};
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
    /// Ảnh sRGB 8-bit và cách đổi nó sang scene-linear.
    Srgb8 { img: RgbImage, decode: Box<JpegDecode> },
}

/// Đổi điểm ảnh sRGB 8-bit của một JPEG sang Rec.2020 tuyến tính, theo thế hệ engine của recipe.
///
/// JPEG đã qua tone map của máy ảnh. Engine 2 gỡ nó bằng phép ngược của chính đường cong trong pipeline (nền
/// phơi sáng [`NOMINAL_BASELINE_EV`]), nên recipe mặc định trả lại đúng JPEG gốc và các thanh chỉnh làm việc
/// như với RAW. Engine 1 coi JPEG như ảnh scene-linear; giữ nguyên để recipe cũ ra ảnh như cũ.
#[derive(Debug, Clone)]
pub(crate) struct JpegDecode {
    /// sRGB 8-bit → tuyến tính.
    to_linear: [f32; 256],
    /// Đường cong phải gỡ và hệ số bỏ nền phơi sáng; `None` với engine 1.
    undo: Option<(ToneMap, f32)>,
}

impl JpegDecode {
    /// Bảng và đường cong cho recipe thuộc `engine`.
    pub(crate) fn new(engine: Engine) -> Self {
        Self {
            to_linear: std::array::from_fn(|v| srgb_to_linear(v as f32 / 255.0)),
            undo: match engine {
                Engine::V1 => None,
                Engine::V2 => Some((ToneMap::film(NOMINAL_BASELINE_EV, 0.0), (-NOMINAL_BASELINE_EV).exp2())),
            },
        }
    }

    /// Màu sRGB **tuyến tính** của một điểm ảnh, còn nguyên tone map của máy.
    #[inline]
    pub(crate) fn linear_srgb(&self, rgb: [u8; 3]) -> [f32; 3] {
        rgb.map(|v| self.to_linear[usize::from(v)])
    }

    /// Màu Rec.2020 tuyến tính đưa vào pipeline (chưa cộng nền phơi sáng). Hot path.
    #[inline]
    pub(crate) fn scene(&self, rgb: [u8; 3]) -> [f32; 3] {
        let shown = mul_vec(&SRGB_TO_REC2020, self.linear_srgb(rgb));
        match &self.undo {
            Some((map, gain)) => shown.map(|v| map.inverse(v) * gain),
            None => shown,
        }
    }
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

    /// Giải mã ảnh **cỡ gốc** từ RAW đang mở (demosaic đầy đủ), đúng những điểm mà bản xuất dùng. Chiếm 12 byte mỗi
    /// điểm (~290 MB với ảnh 24 MP), nên dùng xong thì bỏ.
    ///
    /// # Errors
    /// Như [`Self::from_raw`].
    pub fn full_from_raw(raw: &mut RawFile) -> Result<Self> {
        let orientation = raw.metadata().orientation;
        let color = raw.camera_color();
        let rgb = demosaic_cfa(&raw.unpack()?, color.as_shot_wb);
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
                // `demosaic_cfa` đã nhân WB.
                wb: [1.0; 3],
                recovery: HighlightRecovery::new(color.as_shot_wb),
                to_rec2020: camera_to_rec2020(&color.cam_to_srgb),
                orientation,
            },
        })
    }

    /// Giải mã một file JPEG (ảnh không có RAW, hoặc RAW của máy chưa hỗ trợ) cho recipe thuộc `engine`:
    /// hai thế hệ engine đọc JPEG khác nhau. Nền phơi sáng của ảnh là [`NOMINAL_BASELINE_EV`].
    ///
    /// # Errors
    /// [`crate::RenderError::Io`] / [`crate::RenderError::Image`] khi không đọc hoặc giải mã được.
    pub fn from_jpeg(path: &Path, engine: Engine) -> Result<Self> {
        let img = ImageReader::open(path)?.with_guessed_format()?.decode()?.to_rgb8();
        Ok(Self {
            width: img.width() as usize,
            height: img.height() as usize,
            pixels: Pixels::Srgb8 {
                img,
                decode: Box::new(JpegDecode::new(engine)),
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
            Pixels::Srgb8 { img, decode } => decode.scene(img.get_pixel(x as u32, y as u32).0),
        }
    }

    /// Bản thu nhỏ có cạnh dài `edge` px (không phóng to ảnh nhỏ hơn). Mỗi điểm là trung bình của
    /// **mọi** điểm nguồn trong ô của nó, ở miền tuyến tính, nên giảm nhiễu mà không lệch sáng.
    /// Song song theo hàng.
    ///
    /// # Panics
    /// Khi `edge` bằng 0.
    pub fn downscale(&self, edge: usize) -> LinearImage {
        LinearImage::shrink(self.width, self.height, edge, |x, y| self.pixel(x, y))
    }
}

impl LinearImage {
    /// Thu nhỏ ảnh `width × height` mà điểm ảnh đọc bằng `pixel(x, y)` (Rec.2020 tuyến tính), theo cách của
    /// [`WorkingImage::downscale`]. Dùng cho ảnh làm việc đã đóng gói trong cache.
    ///
    /// # Panics
    /// Khi `edge` bằng 0.
    pub fn shrink(width: usize, height: usize, edge: usize, pixel: impl Fn(usize, usize) -> [f32; 3] + Sync) -> Self {
        assert!(edge > 0, "cạnh dài phải khác 0");
        let long = width.max(height);
        let side = |v: usize| {
            if long <= edge {
                v
            } else {
                ((v * edge + long / 2) / long).max(1)
            }
        };
        let small = (side(width), side(height));
        Self {
            width: small.0,
            height: small.1,
            rgb: average_cells((width, height), small, pixel),
        }
    }
}

/// Chia ảnh `src` (rộng, cao; px) thành lưới `dst` ô và lấy trung bình mọi điểm trong từng ô, theo hàng.
/// `pixel(x, y)` đọc điểm nguồn, phải ở miền tuyến tính. Song song theo hàng.
pub(crate) fn average_cells(
    src: (usize, usize),
    dst: (usize, usize),
    pixel: impl Fn(usize, usize) -> [f32; 3] + Sync,
) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0f32; 3]; dst.0 * dst.1];
    out.par_chunks_exact_mut(dst.0).enumerate().for_each(|(y, row)| {
        let rows = cell(y, dst.1, src.1);
        for (x, out) in row.iter_mut().enumerate() {
            let cols = cell(x, dst.0, src.0);
            let n = (rows.len() * cols.len()) as f32;
            for sy in rows.clone() {
                for sx in cols.clone() {
                    let p = pixel(sx, sy);
                    for c in 0..3 {
                        out[c] += p[c];
                    }
                }
            }
            *out = out.map(|v| v / n);
        }
    });
    out
}

/// Khoảng chỉ số nguồn mà ô đích `i` phủ, khi chia `src` điểm thành `dst` ô. Luôn có ít nhất một điểm, kể cả
/// khi nguồn nhỏ hơn lưới.
fn cell(i: usize, dst: usize, src: usize) -> std::ops::Range<usize> {
    let start = i * src / dst;
    start..((i + 1) * src / dst).max(start + 1)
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

    /// JPEG xám trung tính ra Rec.2020 trung tính: engine 1 giữ nguyên độ sáng tuyến tính, engine 2 gỡ tone
    /// map nên cộng lại nền phơi sáng rồi qua đường cong thì ra đúng mức cũ.
    #[test]
    fn jpeg_is_decoded_to_linear() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("xám.jpg");
        RgbImage::from_pixel(32, 16, image::Rgb([128; 3]))
            .save(&path)
            .expect("ghi JPEG");
        let shown = srgb_to_linear(128.0 / 255.0);
        let film = ToneMap::film(NOMINAL_BASELINE_EV, 0.0);
        for (engine, expected) in [
            (Engine::V1, shown),
            (Engine::V2, film.inverse(shown) / NOMINAL_BASELINE_EV.exp2()),
        ] {
            let img = WorkingImage::from_jpeg(&path, engine).expect("đọc JPEG");
            assert_eq!((img.width, img.height), (32, 16));
            for v in img.pixel(10, 10) {
                assert!((v - expected).abs() < 5e-3, "{engine:?}: {v} ≠ {expected}");
            }
        }
    }

    /// Ảnh nguồn JPEG qua recipe mặc định trả lại đúng JPEG đó, từ đen tới trắng và cả màu đậm.
    #[test]
    fn a_default_recipe_returns_the_source_jpeg() {
        let decode = JpegDecode::new(Engine::V2);
        let pipeline = pa_color::ColorPipeline::build(&pa_color::EditRecipe::default(), NOMINAL_BASELINE_EV, None);
        for rgb in [
            [0u8; 3],
            [3, 3, 3],
            [118; 3],
            [250; 3],
            [255; 3],
            [220, 30, 30],
            [20, 90, 230],
            [255, 214, 170],
            [40, 200, 60],
        ] {
            let out = pipeline.process_pixel(decode.scene(rgb)).map(|v| v * 255.0);
            for (a, b) in out.iter().zip(rgb) {
                assert!((a - f32::from(b)).abs() <= 1.5, "{rgb:?} → {out:?}");
            }
        }
    }
}
