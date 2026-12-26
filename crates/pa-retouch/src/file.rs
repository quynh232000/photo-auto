//! Bản đồ da trong cache của dự án: PNG 8-bit RGB. Phần lớn ảnh không phải da nên file chỉ vài trăm KB.
//!
//! Các khuôn mặt nằm trong một khối chữ (`tEXt`) của chính file đó: mỗi mặt ba số `x y cỡ`, cách nhau bằng dấu cách.

use pa_color::{SkinFace, SkinMap};
use png::{BitDepth, ColorType, Compression, Decoder, Encoder, Filter};
use std::fs::File;
use std::io::{self, BufReader};
use std::path::Path;

/// Tên khối chữ chứa các khuôn mặt.
const FACES_KEY: &str = "faces";

/// Đọc bản đồ đã lưu; `None` khi chưa có hoặc file hỏng (dựng lại là xong).
pub fn read_map(path: &Path) -> Option<SkinMap> {
    let mut reader = Decoder::new(BufReader::new(File::open(path).ok()?)).read_info().ok()?;
    let info = reader.info();
    if (info.color_type, info.bit_depth) != (ColorType::Rgb, BitDepth::Eight) {
        return None;
    }
    let (width, height) = (info.width as usize, info.height as usize);
    let text = info.uncompressed_latin1_text.iter().find(|t| t.keyword == FACES_KEY)?;
    let faces = parse_faces(&text.text)?;
    let mut bytes = vec![0; reader.output_buffer_size()?];
    reader.next_frame(&mut bytes).ok()?;
    let texels = bytes.as_chunks::<3>().0.to_vec();
    Some(SkinMap::new(width, height, texels)?.with_faces(faces))
}

/// Đọc khối chữ của [`write_map`]; `None` khi sai dạng.
fn parse_faces(text: &str) -> Option<Vec<SkinFace>> {
    let numbers: Vec<f32> = text.split_whitespace().map(|v| v.parse().ok()).collect::<Option<_>>()?;
    let (faces, []) = numbers.as_chunks::<3>() else {
        return None;
    };
    Some(
        faces
            .iter()
            .map(|&[x, y, size]| SkinFace { at: [x, y], size })
            .collect(),
    )
}

/// Ghi bản đồ (nguyên tử: `.tmp` rồi đổi tên), tạo thư mục nếu chưa có.
///
/// # Errors
/// Lỗi I/O khi tạo thư mục, ghi hoặc đổi tên file.
pub fn write_map(path: &Path, map: &SkinMap) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let faces: Vec<String> = map
        .faces()
        .iter()
        .map(|f| format!("{} {} {}", f.at[0], f.at[1], f.size))
        .collect();
    let mut bytes = Vec::new();
    let mut png = Encoder::new(&mut bytes, map.width() as u32, map.height() as u32);
    png.set_color(ColorType::Rgb);
    png.set_depth(BitDepth::Eight);
    png.set_compression(Compression::Fast);
    png.set_filter(Filter::Sub);
    png.add_text_chunk(FACES_KEY.into(), faces.join(" "))?;
    let mut png = png.write_header()?;
    png.write_image_data(map.texels().as_flattened())?;
    png.finish()?;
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
        let face = |x: f32| SkinFace {
            at: [x / 3.0, 0.1234567],
            size: 0.05,
        };
        let map = SkinMap::new(3, 2, texels).expect("bản đồ");
        let map = map.with_faces(vec![face(1.0), face(2.0)]);
        write_map(&path, &map).expect("ghi");
        assert_eq!(read_map(&path), Some(map));
        write_map(&path, &SkinMap::neutral()).expect("ghi đè");
        assert!(read_map(&path).expect("đọc").is_neutral());
        // PNG thường, không phải do `write_map` ghi.
        image::RgbImage::new(2, 2).save(&path).expect("ghi");
        assert!(read_map(&path).is_none());
        std::fs::write(&path, b"hong").expect("ghi");
        assert!(read_map(&path).is_none());
    }
}
