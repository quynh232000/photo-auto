//! Render full-size một ảnh (RAW hoặc JPEG) qua `pa-color` CPU và ghi file xuất nguyên tử
//! (`*.tmp` → rename).

use crate::demosaic::demosaic_cfa;
use crate::error::Result;
use crate::profile::{ExportFormat, ExportProfile};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::tiff::TiffEncoder;
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageBuffer, ImageEncoder, ImageReader, Rgb};
use pa_color::{ColorPipeline, EditRecipe, Lut3D, SRGB_TO_REC2020, camera_to_rec2020, mul_vec, srgb_to_linear};
use pa_raw::{Orientation, RawFile};
use rayon::prelude::*;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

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
    let mut raw = RawFile::open(source_path)?;
    let meta = raw.metadata();
    let cam_color = raw.camera_color();
    let cfa = raw.unpack()?;

    let cam_rgb = demosaic_cfa(&cfa, cam_color.as_shot_wb);
    let to_rec2020 = camera_to_rec2020(&cam_color.cam_to_srgb);
    let pipeline = ColorPipeline::build(recipe, creative_lut);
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
                let rec2020 = mul_vec(
                    &to_rec2020,
                    [cam_rgb.data[idx], cam_rgb.data[idx + 1], cam_rgb.data[idx + 2]],
                );
                let out = pipeline.process_pixel(rec2020);
                row[dx * 3] = out[0];
                row[dx * 3 + 1] = out[1];
                row[dx * 3 + 2] = out[2];
            }
        });

    encode_srgb_buffer(&srgb_f32, dst_w as u32, dst_h as u32, dest_path, profile)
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

    let mut srgb_f32 = vec![0.0f32; (w as usize) * (h as usize) * 3];
    srgb_f32.par_chunks_exact_mut(3).enumerate().for_each(|(px_idx, dst)| {
        let i = px_idx * 3;
        let lin = [
            srgb_to_linear(f32::from(raw_pixels[i]) / 255.0),
            srgb_to_linear(f32::from(raw_pixels[i + 1]) / 255.0),
            srgb_to_linear(f32::from(raw_pixels[i + 2]) / 255.0),
        ];
        let rec2020 = mul_vec(&SRGB_TO_REC2020, lin);
        let out = pipeline.process_pixel(rec2020);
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

            let file = File::create(&tmp_path)?;
            let mut writer = BufWriter::new(file);
            let mut enc = JpegEncoder::new_with_quality(&mut writer, quality.clamp(1, 100));
            enc.encode_image(&final_img)?;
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

    Ok(RenderedOutput {
        width: out_w,
        height: out_h,
        bytes,
    })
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
}
