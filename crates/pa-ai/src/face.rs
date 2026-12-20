//! Tiền/hậu xử lý YuNet (05 §4.1 bước 1): phát hiện mặt + 5 điểm mốc, thuần Rust.
//!
//! - **Vào:** ảnh thu nhỏ giữ tỉ lệ cho cạnh dài = 640, đặt ở góc trên trái khung 640×640 (phần
//!   thừa để đen), BGR 0..255, NCHW.
//! - **Ra:** 12 tensor `cls_*`, `obj_*`, `bbox_*`, `kps_*` cho bước lưới 8/16/32. Giải mã thành
//!   khung + điểm mốc, lọc trùng bằng NMS (IoU ≥ 0,3).
//!
//! Toạ độ trả ra được **chuẩn hoá 0..1** theo kích thước ảnh đầu vào, để dùng được trên mọi cỡ
//! ảnh (thumbnail, preview, ảnh gốc).

use crate::landmark::Eyes;
use crate::protocol::{Tensor, TensorData};
use crate::resize::{Filter, resize_rgb};
use image::RgbImage;
use serde::{Deserialize, Serialize};

/// Cạnh khung đầu vào YuNet (px).
pub const YUNET_EDGE: u32 = 640;
/// Ngưỡng tin cậy mặc định (bằng mặc định của OpenCV).
pub const DEFAULT_SCORE_THRESHOLD: f32 = 0.6;
/// Ngưỡng IoU khi lọc trùng.
const NMS_IOU: f32 = 0.3;
/// Các bước lưới đầu ra của YuNet.
const STRIDES: [u32; 3] = [8, 16, 32];

/// Một khuôn mặt tìm được. Toạ độ chuẩn hoá 0..1 theo ảnh đầu vào.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Face {
    /// Độ tin cậy 0..1 (`sqrt(cls × obj)`).
    pub score: f32,
    /// Khung mặt `[x, y, rộng, cao]`, góc trên trái.
    pub bbox: [f32; 4],
    /// 5 điểm mốc `(x, y)`: mắt phải, mắt trái, mũi, khoé miệng phải, khoé miệng trái (theo
    /// góc nhìn của người trong ảnh).
    pub landmarks: [f32; 10],
    /// Độ nét trên mặt: phương sai Laplacian của crop mặt thu về 128 px (thang 0..255, chưa
    /// chuẩn hoá ISO). `None` nếu chưa tính.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sharpness: Option<f32>,
    /// Trạng thái mắt từ Face Landmarker v2. `None` khi mặt quá nhỏ ([`crate::MIN_FACE_PX`]), là
    /// khách ở nền (bị lọc trước khi chạy landmarker), hoặc là kết quả cũ trước khi có landmarker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eyes: Option<Eyes>,
}

impl Face {
    /// Diện tích khung so với ảnh (0..1).
    pub fn area(&self) -> f32 {
        self.bbox[2] * self.bbox[3]
    }
}

/// Tensor đầu vào YuNet đã dựng, kèm hệ số đổi toạ độ.
#[derive(Debug, Clone)]
pub struct YunetInput {
    /// Tensor `1×3×640×640` f32, BGR 0..255.
    pub tensor: Tensor,
    /// Px trên tensor × `scale` = px trên ảnh nguồn.
    pub scale: f32,
    /// Kích thước ảnh nguồn `(rộng, cao)` (px), để chuẩn hoá toạ độ.
    pub source_dims: (u32, u32),
}

/// Dựng tensor đầu vào YuNet từ ảnh RGB 8-bit (kích thước bất kỳ, khác 0).
///
/// Thu nhỏ bằng bộ lọc tam giác (đủ cho phát hiện mặt), SIMD. Chi phí: vài ms với preview 2048 px.
pub fn yunet_input(img: &RgbImage) -> YunetInput {
    let (w0, h0) = img.dimensions();
    let s = YUNET_EDGE as f32 / w0.max(h0).max(1) as f32;
    let w = ((w0 as f32 * s).round() as u32).clamp(1, YUNET_EDGE);
    let h = ((h0 as f32 * s).round() as u32).clamp(1, YUNET_EDGE);
    let small = resize_rgb(img, w, h, Filter::Bilinear);
    let n = (YUNET_EDGE * YUNET_EDGE) as usize;
    let mut t = vec![0f32; 3 * n];
    let (b, rest) = t.split_at_mut(n);
    let (g, r) = rest.split_at_mut(n);
    for (y, row) in small.rows().enumerate() {
        let base = y * YUNET_EDGE as usize;
        for (x, p) in row.enumerate() {
            b[base + x] = f32::from(p[2]);
            g[base + x] = f32::from(p[1]);
            r[base + x] = f32::from(p[0]);
        }
    }
    let edge = i64::from(YUNET_EDGE);
    YunetInput {
        tensor: Tensor::f32(vec![1, 3, edge, edge], t),
        scale: 1.0 / s,
        source_dims: (w0, h0),
    }
}

/// IoU của hai khung `[x, y, w, h]`.
fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let (x1, y1) = (a[0].max(b[0]), a[1].max(b[1]));
    let (x2, y2) = ((a[0] + a[2]).min(b[0] + b[2]), (a[1] + a[3]).min(b[1] + b[3]));
    let inter = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    inter / (a[2] * a[3] + b[2] * b[3] - inter).max(1e-12)
}

/// Lỗi khi đầu ra YuNet không đúng dạng mong đợi.
#[derive(Debug, thiserror::Error)]
#[error("đầu ra YuNet không hợp lệ: {0}")]
pub struct DecodeError(pub String);

/// Giải mã đầu ra YuNet thành danh sách mặt, xếp theo độ tin cậy giảm dần.
///
/// - `get(tên)`: tensor đầu ra theo tên (`cls_8`, `obj_16`, `bbox_32`, `kps_8`…).
/// - `input`: kết quả [`yunet_input`] tương ứng.
/// - `score_threshold`: ngưỡng tin cậy (thường [`DEFAULT_SCORE_THRESHOLD`]).
///
/// # Errors
/// [`DecodeError`] khi thiếu tensor, sai kiểu (không phải f32) hoặc sai số phần tử.
pub fn decode_yunet<'a>(
    get: impl Fn(&str) -> Option<&'a Tensor>,
    input: &YunetInput,
    score_threshold: f32,
) -> Result<Vec<Face>, DecodeError> {
    let f32_of = |name: String, per_cell: usize, cells: usize| -> Result<&'a [f32], DecodeError> {
        let t = get(&name).ok_or_else(|| DecodeError(format!("thiếu {name}")))?;
        let TensorData::F32(v) = &t.data else {
            return Err(DecodeError(format!("{name} không phải f32")));
        };
        if v.len() != per_cell * cells {
            return Err(DecodeError(format!(
                "{name} có {} phần tử, cần {}",
                v.len(),
                per_cell * cells
            )));
        }
        Ok(v)
    };
    let (sw, sh) = (input.source_dims.0.max(1) as f32, input.source_dims.1.max(1) as f32);
    let k = input.scale;
    let mut faces = Vec::new();
    for stride in STRIDES {
        let cols = (YUNET_EDGE / stride) as usize;
        let cells = cols * cols;
        let cls = f32_of(format!("cls_{stride}"), 1, cells)?;
        let obj = f32_of(format!("obj_{stride}"), 1, cells)?;
        let bbox = f32_of(format!("bbox_{stride}"), 4, cells)?;
        let kps = f32_of(format!("kps_{stride}"), 10, cells)?;
        let s = stride as f32;
        for i in 0..cells {
            let score = (cls[i].clamp(0.0, 1.0) * obj[i].clamp(0.0, 1.0)).sqrt();
            if score < score_threshold {
                continue;
            }
            let (c, r) = ((i % cols) as f32, (i / cols) as f32);
            let b = &bbox[i * 4..i * 4 + 4];
            let (cx, cy) = ((c + b[0]) * s, (r + b[1]) * s);
            let (w, h) = (b[2].exp() * s, b[3].exp() * s);
            let mut lm = [0f32; 10];
            for j in 0..5 {
                lm[2 * j] = (c + kps[i * 10 + 2 * j]) * s * k / sw;
                lm[2 * j + 1] = (r + kps[i * 10 + 2 * j + 1]) * s * k / sh;
            }
            faces.push(Face {
                score,
                bbox: [(cx - w / 2.0) * k / sw, (cy - h / 2.0) * k / sh, w * k / sw, h * k / sh],
                landmarks: lm,
                sharpness: None,
                eyes: None,
            });
        }
    }
    faces.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut keep: Vec<Face> = Vec::new();
    for f in faces {
        // NMS trên toạ độ chuẩn hoá: nhân lại theo px để IoU không méo khi ảnh không vuông.
        let px = |b: &[f32; 4]| [b[0] * sw, b[1] * sh, b[2] * sw, b[3] * sh];
        if keep.iter().all(|kf| iou(&px(&kf.bbox), &px(&f.bbox)) < NMS_IOU) {
            keep.push(f);
        }
    }
    Ok(keep)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Dựng đầu ra giả: một ô kích hoạt ở bước 16, mọi ô khác điểm 0.
    fn fake_outputs(stride_hit: u32, cell: usize, b: [f32; 4]) -> HashMap<String, Tensor> {
        let mut m = HashMap::new();
        for stride in STRIDES {
            let cols = (YUNET_EDGE / stride) as usize;
            let n = cols * cols;
            let mut cls = vec![0f32; n];
            let mut obj = vec![0f32; n];
            let mut bbox = vec![0f32; 4 * n];
            let kps = vec![0.5f32; 10 * n];
            if stride == stride_hit {
                cls[cell] = 0.9;
                obj[cell] = 0.9;
                bbox[cell * 4..cell * 4 + 4].copy_from_slice(&b);
            }
            let sh = |len: usize| vec![1, len as i64, 1];
            m.insert(format!("cls_{stride}"), Tensor::f32(sh(n), cls));
            m.insert(format!("obj_{stride}"), Tensor::f32(sh(n), obj));
            m.insert(format!("bbox_{stride}"), Tensor::f32(vec![1, n as i64, 4], bbox));
            m.insert(format!("kps_{stride}"), Tensor::f32(vec![1, n as i64, 10], kps));
        }
        m
    }

    #[test]
    fn input_is_letterboxed_bgr() {
        let mut img = RgbImage::new(1280, 640);
        for p in img.pixels_mut() {
            *p = image::Rgb([10, 20, 30]);
        }
        let inp = yunet_input(&img);
        assert_eq!(inp.tensor.shape, vec![1, 3, 640, 640]);
        assert!((inp.scale - 2.0).abs() < 1e-6);
        let TensorData::F32(v) = &inp.tensor.data else { panic!() };
        let n = 640 * 640;
        assert_eq!((v[0], v[n], v[2 * n]), (30.0, 20.0, 10.0));
        // Hàng 400 nằm ngoài ảnh (ảnh thu còn 640×320) nên là đen.
        assert_eq!(v[400 * 640], 0.0);
    }

    #[test]
    fn decodes_one_face_in_normalized_coords() {
        let img = RgbImage::new(1280, 640);
        let inp = yunet_input(&img);
        // Bước 16: lưới 40×40, ô (col 10, row 5). bbox (0,0) lệch tâm, log(4) → rộng 4·16 px.
        let cell = 5 * 40 + 10;
        let outs = fake_outputs(16, cell, [0.0, 0.0, 4f32.ln(), 4f32.ln()]);
        let faces = decode_yunet(|n| outs.get(n), &inp, DEFAULT_SCORE_THRESHOLD).unwrap();
        assert_eq!(faces.len(), 1);
        let f = &faces[0];
        assert!((f.score - 0.9).abs() < 1e-6);
        // Tâm trên tensor (160, 80) px, rộng 64 px → ảnh nguồn ×2: tâm (320,160), rộng 128.
        let expect = [
            (320.0 - 64.0) / 1280.0,
            (160.0 - 64.0) / 640.0,
            128.0 / 1280.0,
            128.0 / 640.0,
        ];
        for (a, b) in f.bbox.iter().zip(expect) {
            assert!((a - b).abs() < 1e-5, "{:?} vs {expect:?}", f.bbox);
        }
        // kps 0.5 → (10.5·16·2/1280, 5.5·16·2/640).
        assert!((f.landmarks[0] - 10.5 * 32.0 / 1280.0).abs() < 1e-5);
        assert!((f.landmarks[1] - 5.5 * 32.0 / 640.0).abs() < 1e-5);
    }

    #[test]
    fn missing_tensor_is_an_error() {
        let img = RgbImage::new(64, 64);
        let inp = yunet_input(&img);
        let outs: HashMap<String, Tensor> = HashMap::new();
        assert!(decode_yunet(|n| outs.get(n), &inp, 0.6).is_err());
    }

    #[test]
    fn nms_keeps_best_of_overlapping() {
        let a = [0.0, 0.0, 10.0, 10.0];
        let b = [1.0, 1.0, 10.0, 10.0];
        assert!(iou(&a, &b) > 0.3);
        assert!(iou(&a, &[20.0, 20.0, 5.0, 5.0]) == 0.0);
    }
}
