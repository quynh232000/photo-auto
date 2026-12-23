//! Tạo và lưu cache ảnh làm việc (`WorkingImage`, RGBA16F tuyến tính Rec.2020) cho màn hình
//! Develop (05-pipeline-spec §1, ADR-12).
//!
//! Luồng:
//! - Giải mã file gốc bằng [`pa_render::WorkingImage`] ([`load_working_image`]): RAW gộp điểm với ảnh
//!   `DecodeSupport::Full`, JPEG với `DecodeSupport::PreviewOnly`; rồi đóng gói thành RGBA16F.
//! - Cache đĩa tại `<project>/cache/develop/<file_hash>.f16bin` (ghi nguyên tử `.tmp` → rename).
//! - Mask Highlights / Shadows (bước 4) dựng từ chính khung ảnh ([`WorkingFrame::tone_mask`]),
//!   không lưu đĩa vì chỉ mất vài chục ms.

use half::f16;
use pa_catalog::{CatalogPaths, DecodeSupport, Photo};
use pa_color::{ToneMask, luminance_row};
use pa_raw::{RawError, RawFile};
use pa_render::{RenderError, WorkingImage};
use rayon::prelude::*;
use std::path::Path;

/// Định dạng header nhị phân của file cache `.f16bin` (magic 4 byte + width u32 + height u32).
///
/// Đổi magic mỗi khi cách dựng ảnh làm việc làm đổi điểm ảnh, để cache cũ tự bị dựng lại.
/// `PA16`: bản đầu; `PAW2`: có khôi phục vùng cháy.
const CACHE_MAGIC: &[u8; 4] = b"PAW2";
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

impl WorkingFrame {
    /// Điểm ảnh Rec.2020 tuyến tính tại `(x, y)`. Panic nếu ra ngoài ảnh.
    #[inline]
    pub fn pixel(&self, x: usize, y: usize) -> [f32; 3] {
        let p = &self.rgba_f16[(y * self.width as usize + x) * 8..][..6];
        std::array::from_fn(|c| f16::from_le_bytes([p[c * 2], p[c * 2 + 1]]).to_f32())
    }

    /// Mask Highlights / Shadows của ảnh này (05-pipeline-spec §2, bước 4), đúng mask mà bản xuất
    /// dựng từ file gốc. Song song theo hàng, vài chục ms với ảnh làm việc 11 MP.
    pub fn tone_mask(&self) -> ToneMask {
        let luma = luminance_row(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        ToneMask::build(self.width as usize, self.height as usize, |x, y| {
            let [r, g, b] = self.pixel(x, y);
            luma[0] * r + luma[1] * g + luma[2] * b
        })
    }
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

/// Đóng gói cả ảnh làm việc thành RGBA16F (alpha = 1). Song song theo hàng.
fn pack(img: &WorkingImage) -> WorkingFrame {
    let mut rgba_f16 = vec![0u8; img.width * img.height * 8];
    let one = f32_to_f16(1.0).to_le_bytes();
    rgba_f16
        .par_chunks_exact_mut(img.width * 8)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, out) in row.as_chunks_mut::<8>().0.iter_mut().enumerate() {
                let rgb = img.pixel(x, y);
                for (c, v) in rgb.into_iter().enumerate() {
                    out[c * 2..c * 2 + 2].copy_from_slice(&f32_to_f16(v).to_le_bytes());
                }
                out[6..8].copy_from_slice(&one);
            }
        });
    WorkingFrame {
        width: img.width as u32,
        height: img.height as u32,
        rgba_f16,
    }
}

/// Giải mã ảnh làm việc của một [`Photo`] từ file gốc (chỉ đọc): RAW, hoặc JPEG đi kèm / JPEG gốc
/// với ảnh chưa hỗ trợ develop.
///
/// # Errors
/// Chuỗi lỗi hiển thị được (xem [`source_error`]) khi không mở hoặc không giải mã được file.
pub fn load_working_image(photo: &Photo) -> Result<WorkingImage, String> {
    let source = Path::new(&photo.source_path);
    match photo.decode_support {
        DecodeSupport::Full => {
            let mut raw = RawFile::open(source).map_err(|e| source_error(&e.into()))?;
            WorkingImage::from_raw(&mut raw).map_err(|e| source_error(&e))
        }
        DecodeSupport::PreviewOnly => {
            let jpeg = photo.sidecar_jpeg_path.as_deref().map_or(source, Path::new);
            WorkingImage::from_jpeg(jpeg).map_err(|e| source_error(&e))
        }
    }
}

/// Lỗi đọc file gốc, viết cho người chụp ảnh. File bị cụt là lỗi duy nhất họ tự sửa được, nên nói rõ
/// phải làm gì.
pub fn source_error(e: &RenderError) -> String {
    match e {
        RenderError::Raw(RawError::Truncated { missing }) => {
            let megabytes = format!("{:.1}", *missing as f64 / 1e6).replace('.', ",");
            format!("file RAW bị cụt, thiếu {megabytes} MB ở cuối. Hãy chép lại từ thẻ nhớ hoặc bản sao lưu")
        }
        other => other.to_string(),
    }
}

/// Lấy hoặc tạo [`WorkingFrame`] cho một [`Photo`], dùng cache đĩa `cache/develop/`.
pub fn prepare_working_frame(photo: &Photo, paths: &CatalogPaths) -> Result<WorkingFrame, String> {
    let cache_path = paths.develop.join(format!("{}.f16bin", photo.file_hash));
    if let Some(frame) = read_cache(&cache_path) {
        return Ok(frame);
    }

    let frame = pack(&load_working_image(photo)?);
    write_cache(&cache_path, &frame);
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Khung ảnh từ hàm `(x, y) → RGB` Rec.2020 tuyến tính.
    fn frame(width: u32, height: u32, f: impl Fn(u32, u32) -> [f32; 3]) -> WorkingFrame {
        let mut rgba_f16 = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let [r, g, b] = f(x, y);
                for v in [r, g, b, 1.0] {
                    rgba_f16.extend_from_slice(&f32_to_f16(v).to_le_bytes());
                }
            }
        }
        WorkingFrame {
            width,
            height,
            rgba_f16,
        }
    }

    /// File chép dở được báo bằng lời người dùng hiểu; lỗi khác giữ nguyên nội dung.
    #[test]
    fn truncated_files_tell_the_user_what_to_do() {
        let text = source_error(&RawError::Truncated { missing: 8_700_000 }.into());
        assert!(text.contains("thiếu 8,7 MB") && text.contains("chép lại"), "{text}");
        assert!(source_error(&RawError::Unpack("bad data".into()).into()).contains("bad data"));
    }

    /// Đọc lại điểm ảnh đúng vị trí, sai số f16.
    #[test]
    fn pixel_reads_back_what_was_packed() {
        let f = frame(5, 3, |x, y| [x as f32 * 0.1, y as f32 * 0.25, 1.5]);
        let [r, g, b] = f.pixel(4, 2);
        assert!((r - 0.4).abs() < 1e-3 && (g - 0.5).abs() < 1e-3 && (b - 1.5).abs() < 1e-3);
    }

    /// Mask dựng từ khung f16 trùng với mask dựng từ luminance gốc.
    #[test]
    fn tone_mask_matches_the_source_luminance() {
        let gray = |x: u32| if x < 40 { 0.02 } else { 0.8 };
        let mask = frame(80, 40, |x, _| [gray(x); 3]).tone_mask();
        let expected = ToneMask::build(80, 40, |x, _| gray(x as u32));
        assert_eq!((mask.width, mask.height), (80, 40));
        for (a, b) in mask.coeffs.iter().zip(&expected.coeffs) {
            assert!((a[0] - b[0]).abs() < 1e-2 && (a[1] - b[1]).abs() < 1e-2, "{a:?} {b:?}");
        }
    }

    /// Cache ghi ra đọc lại nguyên vẹn; cache của bản cũ (magic khác) bị bỏ qua.
    #[test]
    fn cache_roundtrip_and_old_format_is_ignored() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("ảnh.f16bin");
        let f = frame(4, 2, |x, _| [x as f32; 3]);
        write_cache(&path, &f);
        let back = read_cache(&path).expect("đọc cache");
        assert_eq!((back.width, back.height, &back.rgba_f16), (4, 2, &f.rgba_f16));

        let mut bytes = std::fs::read(&path).expect("đọc");
        bytes[..4].copy_from_slice(b"PA16");
        std::fs::write(&path, bytes).expect("ghi");
        assert!(read_cache(&path).is_none());
    }
}
