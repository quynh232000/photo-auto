//! Nạp ảnh thử cho D4.
//!
//! Nguồn là các ảnh làm việc của D3 (Rec.2020 tuyến tính, RGBA f16, do
//! `raw-decode --export-working` sinh ra). File này đổi chúng thành ảnh sRGB 8-bit:
//! - tự chỉnh sáng thô (độ sáng trung bình về 0,18);
//! - thu nhỏ về cạnh dài cho trước.
//!
//! Chất lượng màu không quan trọng, chỉ cần đủ tốt làm đầu vào cho model phát hiện mặt và embedding.

use image::RgbImage;
use rayon::prelude::*;
use std::path::Path;

/// Ma trận đổi RGB tuyến tính Rec.2020 → Rec.709 (BT.2087).
const M2020_TO_709: [f32; 9] = [1.660_491, -0.587_641_1, -0.072_849_9, -0.124_550_5, 1.132_899_9, -0.008_349_4, -0.018_150_8, -0.100_578_9, 1.118_729_7];

/// Hàm truyền sRGB: giá trị tuyến tính 0..1 → giá trị mã hoá 0..1.
fn oetf(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

/// Nạp các ảnh liệt kê trong `<dir>/index.json` (tối đa `max` ảnh), song song.
///
/// - `edge`: cạnh dài mong muốn (px); ảnh lớn hơn sẽ được thu nhỏ, ảnh nhỏ hơn giữ nguyên.
/// - Trả về danh sách `(tên file, ảnh sRGB 8-bit)`. Thứ tự **không** cố định: bên gọi tự sắp xếp.
/// - Panic nếu thiếu `index.json` hoặc file ảnh (spike, không cần xử lý lỗi mềm).
pub fn load(dir: &Path, edge: u32, max: usize) -> Vec<(String, RgbImage)> {
    let index: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("index.json")).expect("index.json")).expect("json");
    let entries = index.as_array().expect("array");
    entries
        .iter()
        .take(max)
        .par_bridge()
        .map(|e| {
            let file = e["file"].as_str().unwrap().to_string();
            let (w, h) = (e["width"].as_u64().unwrap() as usize, e["height"].as_u64().unwrap() as usize);
            let bytes = std::fs::read(dir.join(&file)).expect("read working image");
            let lin: Vec<[f32; 3]> = bytes
                .chunks_exact(8)
                .map(|b| {
                    let v = [0, 1, 2].map(|c| half::f16::from_le_bytes([b[2 * c], b[2 * c + 1]]).to_f32());
                    let m = &M2020_TO_709;
                    [
                        m[0] * v[0] + m[1] * v[1] + m[2] * v[2],
                        m[3] * v[0] + m[4] * v[1] + m[5] * v[2],
                        m[6] * v[0] + m[7] * v[1] + m[8] * v[2],
                    ]
                })
                .collect();
            let mean_y = lin.iter().map(|p| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]).sum::<f32>() / lin.len() as f32;
            let gain = (0.18 / mean_y.max(1e-6)).clamp(0.25, 16.0);
            let mut img = RgbImage::new(w as u32, h as u32);
            for (i, px) in img.pixels_mut().enumerate() {
                let p = lin[i];
                *px = image::Rgb(p.map(|v| (oetf(v * gain) * 255.0 + 0.5) as u8));
            }
            let s = edge as f32 / w.max(h) as f32;
            let img = if s < 1.0 {
                image::imageops::resize(&img, (w as f32 * s) as u32, (h as f32 * s) as u32, image::imageops::FilterType::Triangle)
            } else {
                img
            };
            (file, img)
        })
        .collect::<Vec<_>>()
}
