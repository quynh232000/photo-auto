//! Embedding ảnh (05 §4.1 bước 3): tiền xử lý CLIP, chuẩn hoá L2, lưu f16, cosine.
//!
//! - **Vào:** cạnh ngắn thu về 224 (bicubic Catmull-Rom), cắt giữa 224×224, RGB,
//!   `(giá trị/255 − mean) / std` theo kênh (mean/std của CLIP).
//! - **Ra:** vector 512 chiều (`image_embeds`), chuẩn hoá L2 để tích vô hướng = cosine.
//! - **Lưu:** f16 little-endian (1 KiB/ảnh với 512 chiều), đủ chính xác cho so cosine (sai số
//!   ~1e-3, ngưỡng gom burst 0,92).

use crate::protocol::Tensor;
use crate::resize::{Filter, resize_rgb};
use half::f16;
use image::RgbImage;

/// Cạnh đầu vào CLIP (px).
pub const CLIP_EDGE: u32 = 224;
/// Mean theo kênh RGB của CLIP (OpenAI).
const CLIP_MEAN: [f32; 3] = [0.481_454_66, 0.457_827_5, 0.408_210_73];
/// Std theo kênh RGB của CLIP (OpenAI).
const CLIP_STD: [f32; 3] = [0.268_629_5, 0.261_302_6, 0.275_777_1];

/// Dựng tensor đầu vào CLIP `1×3×224×224` từ ảnh RGB 8-bit (kích thước bất kỳ, khác 0).
///
/// Chi phí: vài ms với preview 2048 px (resize bicubic SIMD).
pub fn clip_input(img: &RgbImage) -> Tensor {
    let (w0, h0) = img.dimensions();
    let s = CLIP_EDGE as f32 / w0.min(h0).max(1) as f32;
    let w = ((w0 as f32 * s).round() as u32).max(CLIP_EDGE);
    let h = ((h0 as f32 * s).round() as u32).max(CLIP_EDGE);
    let small = resize_rgb(img, w, h, Filter::CatmullRom);
    let (ox, oy) = ((w - CLIP_EDGE) / 2, (h - CLIP_EDGE) / 2);
    let e = CLIP_EDGE as usize;
    let n = e * e;
    let mut t = vec![0f32; 3 * n];
    for y in 0..e {
        for x in 0..e {
            let p = small.get_pixel(x as u32 + ox, y as u32 + oy);
            let i = y * e + x;
            for c in 0..3 {
                t[c * n + i] = (f32::from(p[c]) / 255.0 - CLIP_MEAN[c]) / CLIP_STD[c];
            }
        }
    }
    let edge = i64::from(CLIP_EDGE);
    Tensor::f32(vec![1, 3, edge, edge], t)
}

/// Chuẩn hoá vector về độ dài 1 (tại chỗ). Vector toàn 0 giữ nguyên.
pub fn l2_normalize(v: &mut [f32]) {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 1e-12 {
        v.iter_mut().for_each(|x| *x /= n);
    }
}

/// Cosine của hai vector đã chuẩn hoá L2 (= tích vô hướng). Khác độ dài thì so phần chung.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Mã hoá vector thành f16 little-endian (2 byte/phần tử) để lưu catalog.
pub fn to_f16_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| f16::from_f32(*x).to_le_bytes()).collect()
}

/// Giải mã f16 little-endian về f32. Byte lẻ cuối (nếu có) bị bỏ.
pub fn from_f16_bytes(bytes: &[u8]) -> Vec<f32> {
    let (chunks, _) = bytes.as_chunks::<2>();
    chunks.iter().map(|c| f16::from_le_bytes(*c).to_f32()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::TensorData;

    #[test]
    fn input_is_center_cropped_and_normalized() {
        let mut img = RgbImage::new(448, 224);
        for (x, _, p) in img.enumerate_pixels_mut() {
            // Nửa trái đen, nửa phải trắng: cắt giữa thì cột 0 vẫn đen, cột cuối vẫn trắng.
            *p = if x < 224 {
                image::Rgb([0, 0, 0])
            } else {
                image::Rgb([255, 255, 255])
            };
        }
        let t = clip_input(&img);
        assert_eq!(t.shape, vec![1, 3, 224, 224]);
        let TensorData::F32(v) = &t.data else { panic!() };
        assert!((v[0] - (-CLIP_MEAN[0] / CLIP_STD[0])).abs() < 1e-3);
        assert!((v[223] - (1.0 - CLIP_MEAN[0]) / CLIP_STD[0]).abs() < 1e-3);
    }

    #[test]
    fn f16_roundtrip_keeps_cosine() {
        let mut a: Vec<f32> = (0..512).map(|i| ((i * 37 % 101) as f32 - 50.0) / 50.0).collect();
        let mut b: Vec<f32> = a.iter().enumerate().map(|(i, x)| x + (i % 7) as f32 * 0.01).collect();
        l2_normalize(&mut a);
        l2_normalize(&mut b);
        let exact = cosine(&a, &b);
        let back = cosine(&from_f16_bytes(&to_f16_bytes(&a)), &from_f16_bytes(&to_f16_bytes(&b)));
        assert_eq!(to_f16_bytes(&a).len(), 1024);
        assert!((exact - back).abs() < 1e-3, "{exact} vs {back}");
        assert!((cosine(&a, &a) - 1.0).abs() < 1e-5);
    }
}
