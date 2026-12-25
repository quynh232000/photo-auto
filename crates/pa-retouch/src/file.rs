//! Bản đồ da trong cache của dự án: PNG 8-bit RGB. Phần lớn ảnh không phải da nên file chỉ vài trăm KB.

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder, ImageReader};
use pa_color::SkinMap;
use std::io;
use std::path::Path;

/// Đọc bản đồ đã lưu; `None` khi chưa có hoặc file hỏng (dựng lại là xong).
pub fn read_map(path: &Path) -> Option<SkinMap> {
    let img = ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let img = img.into_rgb8();
    let (w, h) = img.dimensions();
    SkinMap::new(w as usize, h as usize, img.pixels().map(|p| p.0).collect())
}

/// Ghi bản đồ (nguyên tử: `.tmp` rồi đổi tên), tạo thư mục nếu chưa có.
///
/// # Errors
/// Lỗi I/O khi tạo thư mục, ghi hoặc đổi tên file.
pub fn write_map(path: &Path, map: &SkinMap) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut bytes = Vec::new();
    PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, FilterType::Sub)
        .write_image(
            map.texels().as_flattened(),
            map.width() as u32,
            map.height() as u32,
            ExtendedColorType::Rgb8,
        )
        .map_err(io::Error::other)?;
    let tmp = path.with_extension("png.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_broken_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("bản đồ").join("ab12.png");
        assert!(read_map(&path).is_none());
        let texels = (0..6).map(|i| SkinMap::encode([i as f32 * 0.1, -0.2, 0.0])).collect();
        let map = SkinMap::new(3, 2, texels).expect("bản đồ");
        write_map(&path, &map).expect("ghi");
        assert_eq!(read_map(&path), Some(map));
        write_map(&path, &SkinMap::neutral()).expect("ghi đè");
        assert!(read_map(&path).expect("đọc").is_neutral());
        std::fs::write(&path, b"hong").expect("ghi");
        assert!(read_map(&path).is_none());
    }
}
