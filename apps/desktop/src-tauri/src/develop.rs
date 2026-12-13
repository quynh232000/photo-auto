//! Tạo và lưu cache ảnh làm việc (`WorkingImage`, RGBA16F tuyến tính Rec.2020) cho màn hình
//! Develop (05-pipeline-spec §1, ADR-12).
//!
//! Luồng:
//! - RAW (`DecodeSupport::Full`): `pa-raw` unpack + `bin_cfa` → nhân WB as-shot → đổi sang
//!   Rec.2020 tuyến tính (`pa-color`) → xoay theo EXIF → đóng gói RGBA16F.
//! - JPEG (`DecodeSupport::PreviewOnly`): giải mã → sRGB sang tuyến tính → Rec.2020 → RGBA16F.
//! - Cache đĩa tại `<project>/cache/develop/<file_hash>.f16bin` (ghi nguyên tử `.tmp` → rename).

use image::ImageReader;
use pa_catalog::{CatalogPaths, DecodeSupport, Photo};
use pa_color::{SRGB_TO_REC2020, camera_to_rec2020, mul_vec, srgb_to_linear};
use pa_raw::{Orientation, RawFile, bin_cfa};
use rayon::prelude::*;
use std::io::Cursor;
use std::path::Path;

/// Định dạng header nhị phân của file cache `.f16bin` (magic 4 byte + width u32 + height u32).
const CACHE_MAGIC: &[u8; 4] = b"PA16";
/// Số byte header của `.f16bin`.
const HEADER_LEN: usize = 12;

/// Một khung ảnh làm việc RGBA16F tuyến tính Rec.2020 đã sẵn sàng gửi lên WebGL2.
#[derive(Debug, Clone)]
pub struct WorkingFrame {
    /// Chiều rộng sau khi đã xoay đúng hướng hiển thị (px).
    pub width: u32,
    /// Chiều cao sau khi đã xoay đúng hướng hiển thị (px).
    pub height: u32,
    /// Dữ liệu pixel thô RGBA16F (`width * height * 8` byte, little-endian `u16`).
    pub rgba_f16: Vec<u8>,
}

/// Chuyển `f32` sang IEEE 754 binary16 (`u16`), kẹp hữu hạn cho WebGL2 `RGBA16F`.
#[inline]
pub fn f32_to_f16(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let frac = bits & 0x007f_ffff;

    if exp == 255 {
        // NaN hoặc Inf → kẹp về giá trị lớn nhất hữu hạn của f16 (65504.0).
        return if frac != 0 { 0 } else { sign | 0x7bff };
    }

    let unbiased = exp - 127;
    if unbiased < -24 {
        return sign;
    }
    if unbiased < -14 {
        let mant = (frac | 0x0080_0000) >> (-14 - unbiased + 13);
        return sign | (mant as u16);
    }
    if unbiased > 15 {
        return sign | 0x7bff;
    }
    let h_exp = ((unbiased + 15) as u16) << 10;
    let h_frac = ((frac + 0x0000_1000) >> 13) as u16;
    sign | (h_exp + h_frac)
}

/// Đọc khung ảnh từ file cache `.f16bin` nếu tồn tại và hợp lệ.
fn read_cache(path: &Path) -> Option<WorkingFrame> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < HEADER_LEN || &bytes[0..4] != CACHE_MAGIC {
        return None;
    }
    let width = u32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let height = u32::from_le_bytes(bytes[8..12].try_into().ok()?);
    let expected = (width as usize).checked_mul(height as usize)?.checked_mul(8)?;
    if bytes.len() != HEADER_LEN + expected {
        return None;
    }
    Some(WorkingFrame {
        width,
        height,
        rgba_f16: bytes[HEADER_LEN..].to_vec(),
    })
}

/// Ghi khung ảnh ra file cache `.f16bin` một cách nguyên tử (`.tmp` → rename).
fn write_cache(path: &Path, frame: &WorkingFrame) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut buf = Vec::with_capacity(HEADER_LEN + frame.rgba_f16.len());
    buf.extend_from_slice(CACHE_MAGIC);
    buf.extend_from_slice(&frame.width.to_le_bytes());
    buf.extend_from_slice(&frame.height.to_le_bytes());
    buf.extend_from_slice(&frame.rgba_f16);

    let tmp = path.with_extension("f16bin.tmp");
    if std::fs::write(&tmp, &buf).is_ok() {
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        let _ = std::fs::rename(&tmp, path);
    }
}

/// Ánh xạ toạ độ đích `(dx, dy)` về toạ độ nguồn `(sx, sy)` theo hướng EXIF.
#[inline]
fn map_oriented_coords(dx: usize, dy: usize, src_w: usize, src_h: usize, orientation: Orientation) -> (usize, usize) {
    match orientation {
        Orientation::Normal => (dx, dy),
        Orientation::Rotate180 => (src_w - 1 - dx, src_h - 1 - dy),
        Orientation::Rotate90Cw => (dy, src_h - 1 - dx),
        Orientation::Rotate90Ccw => (src_w - 1 - dy, dx),
    }
}

/// Tạo [`WorkingFrame`] từ file RAW bằng `pa-raw` + `pa-color`.
fn build_from_raw(source_path: &Path) -> Result<WorkingFrame, String> {
    let mut raw = RawFile::open(source_path).map_err(|e| format!("Không mở được RAW: {e}"))?;
    let meta = raw.metadata();
    let cam_color = raw.camera_color();
    let cfa = raw.unpack().map_err(|e| format!("Không unpack được RAW: {e}"))?;
    let rgb = bin_cfa(&cfa);

    let wb = cam_color.as_shot_wb;
    let to_rec2020 = camera_to_rec2020(&cam_color.cam_to_srgb);
    let orientation = meta.orientation;

    let (dst_w, dst_h) = if orientation.swaps_axes() {
        (rgb.height, rgb.width)
    } else {
        (rgb.width, rgb.height)
    };

    let mut rgba_f16 = vec![0u8; dst_w * dst_h * 8];
    let one_f16 = f32_to_f16(1.0).to_le_bytes();

    rgba_f16
        .par_chunks_exact_mut(dst_w * 8)
        .enumerate()
        .for_each(|(dy, row)| {
            for dx in 0..dst_w {
                let (sx, sy) = map_oriented_coords(dx, dy, rgb.width, rgb.height, orientation);
                let idx = (sy * rgb.width + sx) * 3;
                let wb_cam = [
                    rgb.data[idx] * wb[0],
                    rgb.data[idx + 1] * wb[1],
                    rgb.data[idx + 2] * wb[2],
                ];
                let rec = mul_vec(&to_rec2020, wb_cam);
                let out = &mut row[dx * 8..dx * 8 + 8];
                out[0..2].copy_from_slice(&f32_to_f16(rec[0]).to_le_bytes());
                out[2..4].copy_from_slice(&f32_to_f16(rec[1]).to_le_bytes());
                out[4..6].copy_from_slice(&f32_to_f16(rec[2]).to_le_bytes());
                out[6..8].copy_from_slice(&one_f16);
            }
        });

    Ok(WorkingFrame {
        width: dst_w as u32,
        height: dst_h as u32,
        rgba_f16,
    })
}

/// Tạo [`WorkingFrame`] từ ảnh JPEG (chế độ `PreviewOnly`).
fn build_from_jpeg(source_path: &Path) -> Result<WorkingFrame, String> {
    let bytes = std::fs::read(source_path).map_err(|e| format!("Không đọc được ảnh: {e}"))?;
    let img = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| format!("Không nhận dạng được ảnh: {e}"))?
        .decode()
        .map_err(|e| format!("Không giải mã được ảnh: {e}"))?
        .to_rgb8();

    let (w, h) = img.dimensions();
    let raw_pixels = img.as_raw();
    let mut rgba_f16 = vec![0u8; (w as usize) * (h as usize) * 8];
    let one_f16 = f32_to_f16(1.0).to_le_bytes();

    rgba_f16.par_chunks_exact_mut(8).enumerate().for_each(|(px_idx, out)| {
        let i = px_idx * 3;
        let lin = [
            srgb_to_linear(f32::from(raw_pixels[i]) / 255.0),
            srgb_to_linear(f32::from(raw_pixels[i + 1]) / 255.0),
            srgb_to_linear(f32::from(raw_pixels[i + 2]) / 255.0),
        ];
        let rec = mul_vec(&SRGB_TO_REC2020, lin);
        out[0..2].copy_from_slice(&f32_to_f16(rec[0]).to_le_bytes());
        out[2..4].copy_from_slice(&f32_to_f16(rec[1]).to_le_bytes());
        out[4..6].copy_from_slice(&f32_to_f16(rec[2]).to_le_bytes());
        out[6..8].copy_from_slice(&one_f16);
    });

    Ok(WorkingFrame {
        width: w,
        height: h,
        rgba_f16,
    })
}

/// Lấy hoặc tạo [`WorkingFrame`] cho một [`Photo`], dùng cache đĩa `cache/develop/`.
pub fn prepare_working_frame(photo: &Photo, paths: &CatalogPaths) -> Result<WorkingFrame, String> {
    let cache_path = paths.develop.join(format!("{}.f16bin", photo.file_hash));
    if let Some(frame) = read_cache(&cache_path) {
        return Ok(frame);
    }

    let source_path = Path::new(&photo.source_path);
    let frame = match photo.decode_support {
        DecodeSupport::Full => build_from_raw(source_path)?,
        DecodeSupport::PreviewOnly => {
            let jpeg_path = photo.sidecar_jpeg_path.as_deref().map(Path::new).unwrap_or(source_path);
            build_from_jpeg(jpeg_path)?
        }
    };

    write_cache(&cache_path, &frame);
    Ok(frame)
}
