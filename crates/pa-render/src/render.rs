//! Render full-size một ảnh (RAW hoặc JPEG) qua `pa-color` CPU và ghi file xuất nguyên tử
//! (`*.tmp` → rename).

use crate::demosaic::demosaic_cfa;
use crate::error::Result;
use crate::profile::{ExportFormat, ExportProfile};
use image::codecs::tiff::TiffEncoder;
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageBuffer, ImageEncoder, ImageReader, Rgb};
use pa_color::{ColorPipeline, EditRecipe, Lut3D, SRGB_TO_REC2020, camera_to_rec2020, srgb_to_linear};
use pa_raw::{Orientation, RawFile};
use rayon::prelude::*;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::time::{Duration, Instant};

/// Thời gian từng khâu khi xuất một ảnh RAW (đo bằng đồng hồ thực, gồm cả thời gian chờ luồng).
#[derive(Debug, Clone, Copy, Default)]
pub struct RenderTimings {
    /// Mở file + `unpack` của LibRaw (đơn luồng).
    pub unpack: Duration,
    /// Demosaic full-size (song song theo hàng).
    pub demosaic: Duration,
    /// Camera → Rec.2020, xoay theo EXIF, pipeline màu `pa-color` (song song theo hàng),
    /// gồm cả [`Self::color_build`].
    pub color: Duration,
    /// Phần của `color` dành cho dựng `ColorPipeline` (nướng LUT 65³ + bảng hàm truyền).
    pub color_build: Duration,
    /// Lượng tử hoá về 8/16-bit + resize Lanczos3 (nếu có).
    pub resize: Duration,
    /// Mã hoá JPEG/TIFF và ghi file nguyên tử.
    pub encode: Duration,
    /// Số điểm ảnh của ảnh sau demosaic (để tính MP/s).
    pub pixels: usize,
}

impl RenderTimings {
    /// Tổng thời gian các khâu.
    pub fn total(&self) -> Duration {
        self.unpack + self.demosaic + self.color + self.resize + self.encode
    }
}

/// Thông tin kết quả sau khi xuất một ảnh thành công.
#[derive(Debug, Clone)]
pub struct RenderedOutput {
    /// Chiều rộng ảnh đã xuất (px).
    pub width: u32,
    /// Chiều cao ảnh đã xuất (px).
    pub height: u32,
    /// Dung lượng file đã ghi (byte).
    pub bytes: u64,
}

#[inline]
fn map_oriented_coords(dx: usize, dy: usize, src_w: usize, src_h: usize, orientation: Orientation) -> (usize, usize) {
    match orientation {
        Orientation::Normal => (dx, dy),
        Orientation::Rotate180 => (src_w - 1 - dx, src_h - 1 - dy),
        Orientation::Rotate90Cw => (dy, src_h - 1 - dx),
        Orientation::Rotate90Ccw => (src_w - 1 - dy, dx),
    }
}

/// Xuất một ảnh RAW full-size sang `dest_path` theo `recipe` và `profile`.
///
/// Luôn ghi vào file tạm `.tmp` rồi đổi tên để không bao giờ để lại file hỏng khi gián đoạn.
pub fn render_raw_to_file(
    source_path: &Path,
    recipe: &EditRecipe,
    creative_lut: Option<&Lut3D>,
    dest_path: &Path,
    profile: &ExportProfile,
) -> Result<RenderedOutput> {
    render_raw_to_file_timed(source_path, recipe, creative_lut, dest_path, profile).map(|(out, _)| out)
}

/// Như [`render_raw_to_file`] nhưng trả thêm [`RenderTimings`] từng khâu (dùng cho benchmark
/// `examples/export_bench.rs` và log hiệu năng). Chi phí đo không đáng kể (vài `Instant::now`).
///
/// # Errors
/// Lỗi đọc/giải mã RAW hoặc ghi file.
pub fn render_raw_to_file_timed(
    source_path: &Path,
    recipe: &EditRecipe,
    creative_lut: Option<&Lut3D>,
    dest_path: &Path,
    profile: &ExportProfile,
) -> Result<(RenderedOutput, RenderTimings)> {
    let mut t = RenderTimings::default();
    let t0 = Instant::now();
    let mut raw = RawFile::open(source_path)?;
    let meta = raw.metadata();
    let cam_color = raw.camera_color();
    let cfa = raw.unpack()?;
    t.unpack = t0.elapsed();

    let t0 = Instant::now();
    let cam_rgb = demosaic_cfa(&cfa, cam_color.as_shot_wb);
    drop(cfa);
    t.demosaic = t0.elapsed();
    t.pixels = cam_rgb.width * cam_rgb.height;

    let t0 = Instant::now();
    let to_rec2020 = camera_to_rec2020(&cam_color.cam_to_srgb);
    let pipeline = ColorPipeline::build(recipe, creative_lut);
    t.color_build = t0.elapsed();
    // Gộp camera → Rec.2020 với WB + Exposure: một phép nhân ma trận mỗi điểm ảnh.
    let fused = pipeline.fused_input_matrix(&to_rec2020);
    let orientation = meta.orientation;

    let (dst_w, dst_h) = if orientation.swaps_axes() {
        (cam_rgb.height, cam_rgb.width)
    } else {
        (cam_rgb.width, cam_rgb.height)
    };

    let mut srgb_f32 = vec![0.0f32; dst_w * dst_h * 3];
    srgb_f32
        .par_chunks_exact_mut(dst_w * 3)
        .enumerate()
        .for_each(|(dy, row)| {
            for dx in 0..dst_w {
                let (sx, sy) = map_oriented_coords(dx, dy, cam_rgb.width, cam_rgb.height, orientation);
                let idx = (sy * cam_rgb.width + sx) * 3;
                let out = pipeline.process_with_matrix(
                    &fused,
                    [cam_rgb.data[idx], cam_rgb.data[idx + 1], cam_rgb.data[idx + 2]],
                );
                row[dx * 3] = out[0];
                row[dx * 3 + 1] = out[1];
                row[dx * 3 + 2] = out[2];
            }
        });
    drop(cam_rgb);
    t.color = t0.elapsed();

    let out = encode_srgb_buffer_timed(&srgb_f32, dst_w as u32, dst_h as u32, dest_path, profile, &mut t)?;
    Ok((out, t))
}

/// Xuất một ảnh JPEG (chế độ `PreviewOnly`) qua cùng `ColorPipeline` sang `dest_path`.
pub fn render_jpeg_to_file(
    source_path: &Path,
    recipe: &EditRecipe,
    creative_lut: Option<&Lut3D>,
    dest_path: &Path,
    profile: &ExportProfile,
) -> Result<RenderedOutput> {
    let img = ImageReader::open(source_path)?
        .with_guessed_format()?
        .decode()?
        .to_rgb8();
    let (w, h) = img.dimensions();
    let raw_pixels = img.as_raw();
    let pipeline = ColorPipeline::build(recipe, creative_lut);
    let fused = pipeline.fused_input_matrix(&SRGB_TO_REC2020);
    // Đầu vào 8-bit chỉ có 256 mức: giải mã sRGB → tuyến tính bằng bảng.
    let to_linear: [f32; 256] = std::array::from_fn(|v| srgb_to_linear(v as f32 / 255.0));

    let mut srgb_f32 = vec![0.0f32; (w as usize) * (h as usize) * 3];
    srgb_f32.par_chunks_exact_mut(3).enumerate().for_each(|(px_idx, dst)| {
        let i = px_idx * 3;
        let lin = [
            to_linear[usize::from(raw_pixels[i])],
            to_linear[usize::from(raw_pixels[i + 1])],
            to_linear[usize::from(raw_pixels[i + 2])],
        ];
        let out = pipeline.process_with_matrix(&fused, lin);
        dst[0] = out[0];
        dst[1] = out[1];
        dst[2] = out[2];
    });

    encode_srgb_buffer(&srgb_f32, w, h, dest_path, profile)
}

/// Resize (nếu có `max_long_edge`) và mã hoá bộ đệm sRGB `[0, 1]` ra JPEG hoặc TIFF 16-bit
/// bằng ghi nguyên tử (`*.tmp` → rename).
fn encode_srgb_buffer(
    srgb_f32: &[f32],
    width: u32,
    height: u32,
    dest_path: &Path,
    profile: &ExportProfile,
) -> Result<RenderedOutput> {
    encode_srgb_buffer_timed(
        srgb_f32,
        width,
        height,
        dest_path,
        profile,
        &mut RenderTimings::default(),
    )
}

/// Như [`encode_srgb_buffer`], ghi thời gian khâu resize và encode vào `t`.
fn encode_srgb_buffer_timed(
    srgb_f32: &[f32],
    width: u32,
    height: u32,
    dest_path: &Path,
    profile: &ExportProfile,
    t: &mut RenderTimings,
) -> Result<RenderedOutput> {
    let t0 = Instant::now();
    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let tmp_path = dest_path.with_extension(format!("{}.tmp", profile.format.extension()));
    let (out_w, out_h) = match profile.format {
        ExportFormat::Jpeg { quality } => {
            let mut u8_buf = vec![0u8; srgb_f32.len()];
            u8_buf.par_iter_mut().zip(srgb_f32.par_iter()).for_each(|(d, &s)| {
                *d = (s.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            });

            let img: ImageBuffer<Rgb<u8>, Vec<u8>> =
                ImageBuffer::from_raw(width, height, u8_buf).expect("buffer size matches");
            let final_img = maybe_resize_u8(img, profile.max_long_edge);
            let dims = final_img.dimensions();
            t.resize = t0.elapsed();

            // `jpeg-encoder` (AVX2 khi CPU hỗ trợ, tự phát hiện lúc chạy): nhanh hơn encoder của
            // crate `image` khoảng 2–3×. Lấy mẫu màu 4:2:0 như trước để dung lượng file tương đương.
            let file = File::create(&tmp_path)?;
            let writer = BufWriter::with_capacity(1 << 20, file);
            let (w16, h16) = jpeg_dims(dims)?;
            let enc = jpeg_encoder::Encoder::new(writer, quality.clamp(1, 100));
            enc.encode(final_img.as_raw(), w16, h16, jpeg_encoder::ColorType::Rgb)?;
            dims
        }
        ExportFormat::Tiff16 => {
            let mut u16_buf = vec![0u16; srgb_f32.len()];
            u16_buf.par_iter_mut().zip(srgb_f32.par_iter()).for_each(|(d, &s)| {
                *d = (s.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16;
            });

            let img: ImageBuffer<Rgb<u16>, Vec<u16>> =
                ImageBuffer::from_raw(width, height, u16_buf).expect("buffer size matches");
            let final_img = maybe_resize_u16(img, profile.max_long_edge);
            let dims = final_img.dimensions();
            t.resize = t0.elapsed();

            let file = File::create(&tmp_path)?;
            let writer = BufWriter::new(file);
            let enc = TiffEncoder::new(writer);
            let raw_bytes: Vec<u8> = final_img.as_raw().iter().flat_map(|v| v.to_ne_bytes()).collect();
            enc.write_image(&raw_bytes, dims.0, dims.1, ExtendedColorType::Rgb16)?;
            dims
        }
    };

    if dest_path.exists() {
        let _ = std::fs::remove_file(dest_path);
    }
    std::fs::rename(&tmp_path, dest_path)?;
    let bytes = std::fs::metadata(dest_path)?.len();
    t.encode = t0.elapsed().saturating_sub(t.resize);

    Ok(RenderedOutput {
        width: out_w,
        height: out_h,
        bytes,
    })
}

/// Kích thước JPEG tối đa 65 535 px mỗi cạnh (giới hạn của định dạng).
///
/// Lỗi: [`crate::RenderError::InvalidConfig`] nếu một cạnh vượt giới hạn.
fn jpeg_dims((w, h): (u32, u32)) -> Result<(u16, u16)> {
    match (u16::try_from(w), u16::try_from(h)) {
        (Ok(w), Ok(h)) => Ok((w, h)),
        _ => Err(crate::error::RenderError::InvalidConfig(format!(
            "ảnh {w}×{h} vượt giới hạn 65535 px mỗi cạnh của JPEG"
        ))),
    }
}

fn maybe_resize_u8(img: ImageBuffer<Rgb<u8>, Vec<u8>>, max_long_edge: Option<u32>) -> ImageBuffer<Rgb<u8>, Vec<u8>> {
    let Some(limit) = max_long_edge else {
        return img;
    };
    let (w, h) = img.dimensions();
    let long = w.max(h);
    if limit == 0 || long <= limit {
        return img;
    }
    let scale = f64::from(limit) / f64::from(long);
    let nw = ((f64::from(w) * scale).round() as u32).max(1);
    let nh = ((f64::from(h) * scale).round() as u32).max(1);
    image::imageops::resize(&img, nw, nh, FilterType::Lanczos3)
}

fn maybe_resize_u16(
    img: ImageBuffer<Rgb<u16>, Vec<u16>>,
    max_long_edge: Option<u32>,
) -> ImageBuffer<Rgb<u16>, Vec<u16>> {
    let Some(limit) = max_long_edge else {
        return img;
    };
    let (w, h) = img.dimensions();
    let long = w.max(h);
    if limit == 0 || long <= limit {
        return img;
    }
    let scale = f64::from(limit) / f64::from(long);
    let nw = ((f64::from(w) * scale).round() as u32).max(1);
    let nh = ((f64::from(h) * scale).round() as u32).max(1);
    image::imageops::resize(&img, nw, nh, FilterType::Lanczos3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn encodes_jpeg_and_tiff16_atomically() {
        let dir = tempdir().expect("tempdir");
        let buf = vec![0.5f32; 16 * 12 * 3];

        let jpg = dir.path().join("out.jpg");
        let r1 = encode_srgb_buffer(&buf, 16, 12, &jpg, &ExportProfile::default()).expect("jpg");
        assert_eq!((r1.width, r1.height), (16, 12));
        assert!(r1.bytes > 0 && jpg.exists());

        let tif = dir.path().join("out.tif");
        let prof_tif = ExportProfile {
            format: ExportFormat::Tiff16,
            max_long_edge: Some(8),
            ..ExportProfile::default()
        };
        let r2 = encode_srgb_buffer(&buf, 16, 12, &tif, &prof_tif).expect("tif");
        assert_eq!((r2.width, r2.height), (8, 6));
        assert!(r2.bytes > 0 && tif.exists());
    }

    /// Trung bình kênh R/B của một file JPEG đã xuất.
    fn mean_rb(path: &Path) -> (f32, f32) {
        let img = image::open(path).expect("open").to_rgb8();
        let n = (img.width() * img.height()) as f32;
        let (r, b) = img
            .pixels()
            .fold((0.0, 0.0), |(r, b), p| (r + f32::from(p[0]), b + f32::from(p[2])));
        (r / n, b / n)
    }

    /// LUT sáng tạo chỉ áp khi recipe có `lut_ref`, và trộn theo `strength` (bước 10, ADR-03).
    #[test]
    fn creative_lut_applies_only_with_lut_ref() {
        let dir = tempdir().expect("tempdir");
        let src = dir.path().join("ảnh gốc.jpg");
        image::RgbImage::from_pixel(32, 24, image::Rgb([200, 120, 60]))
            .save(&src)
            .expect("save src");

        // LUT đảo kênh R ↔ B.
        let mut swap = Lut3D::identity(17);
        for rgb in &mut swap.data {
            rgb.swap(0, 2);
        }
        let profile = ExportProfile::default();
        let render = |recipe: &EditRecipe, lut: Option<&Lut3D>, name: &str| {
            let out = dir.path().join(name);
            render_jpeg_to_file(&src, recipe, lut, &out, &profile).expect("render");
            mean_rb(&out)
        };

        let plain = EditRecipe::default();
        let (r0, b0) = render(&plain, None, "none.jpg");
        assert!(r0 > b0 + 50.0, "ảnh gốc ấm: r={r0} b={b0}");

        // Có LUT nhưng recipe không tham chiếu: bỏ qua LUT.
        let (r1, b1) = render(&plain, Some(&swap), "no-ref.jpg");
        assert!((r1 - r0).abs() < 1.0 && (b1 - b0).abs() < 1.0);

        let mut with_ref = EditRecipe {
            lut_ref: Some(pa_color::LutRef {
                strength: 1.0,
                ..pa_color::LutRef::default()
            }),
            ..EditRecipe::default()
        };
        let (r2, b2) = render(&with_ref, Some(&swap), "full.jpg");
        assert!((r2 - b0).abs() < 3.0 && (b2 - r0).abs() < 3.0, "đảo R/B: r={r2} b={b2}");

        with_ref.lut_ref.as_mut().expect("lut_ref").strength = 0.5;
        let (r3, b3) = render(&with_ref, Some(&swap), "half.jpg");
        assert!(r3 < r0 && r3 > r2 && b3 > b0 && b3 < b2, "trộn 50%: r={r3} b={b3}");
    }
}
