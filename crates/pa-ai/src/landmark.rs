//! Tiền/hậu xử lý MediaPipe Face Landmarker v2 (05 §4.1 bước 2): mặt → 478 điểm mốc → hệ số
//! biểu cảm (blendshape) → trạng thái mắt.
//!
//! Hai model, đều chuyển từ `face_landmarker.task` bằng `tools/model-export/tflite_to_onnx.py`:
//!
//! 1. **Landmarker** ([`crate::FACE_LANDMARKER`]): vùng mặt cắt hình vuông quanh khung YuNet
//!    (cạnh = [`CROP_SCALE`] × cạnh dài của khung), **xoay cho hai mắt nằm ngang** theo 2 điểm mắt
//!    của YuNet, lấy mẫu về 256×256, RGB 0..1, NHWC. Chạy được theo lô (`N×256×256×3`).
//!    Ra: [`LANDMARKS_OUTPUT`] `N×1434` (478 điểm × xyz, px trên khung 256) và
//!    [`PRESENCE_OUTPUT`] `N×1` logit "có mặt".
//! 2. **Blendshape** ([`crate::FACE_BLENDSHAPES`]): 146 điểm (x, y) chọn theo
//!    [`BLENDSHAPE_SUBSET`] → 52 hệ số 0..1 theo thứ tự ARKit của MediaPipe. Chỉ nhận lô 1.
//!
//! **Giới hạn đã đo (2026-12-20):** trên ảnh tĩnh, mắt nhắm và mắt nhìn xuống cho hệ số gần như
//! nhau (`eyeBlink` 0,5–0,8 kèm `eyeLookDown` 0,7–0,8 ở cả hai). Một ảnh đơn lẻ không đủ để kết
//! luận "nhắm mắt"; `pa-culling` chỉ so `blink` của cùng một người giữa các tấm trong một burst.

use crate::face::{DecodeError, Face};
use crate::protocol::{Tensor, TensorData};
use crate::resize::{Filter, resize_rgb_crop};
use image::RgbImage;
use serde::{Deserialize, Serialize};

/// Cạnh khung đầu vào landmarker (px).
pub const MESH_EDGE: u32 = 256;
/// Mặt có cạnh khung (theo px ảnh phân tích) nhỏ hơn mức này thì không chạy landmarker: mắt
/// chỉ còn vài px, hệ số không tin được (05 §4.1).
pub const MIN_FACE_PX: f32 = 64.0;
/// Hệ số nới khung YuNet thành vùng cắt (cùng hệ số MediaPipe dùng với khung của nó).
pub const CROP_SCALE: f32 = 1.5;
/// Tên đầu ra điểm mốc của landmarker.
pub const LANDMARKS_OUTPUT: &str = "Identity";
/// Tên đầu ra logit "có mặt" của landmarker.
pub const PRESENCE_OUTPUT: &str = "Identity_1";
/// Tên đầu ra hệ số của model blendshape.
pub const BLENDSHAPES_OUTPUT: &str = "StatefulPartitionedCall:0";
/// Số điểm mốc của landmarker.
pub const POINTS: usize = 478;
/// Số hệ số blendshape.
pub const BLENDSHAPES: usize = 52;

/// 146 chỉ số điểm (trong 478) làm đầu vào model blendshape, đúng thứ tự
/// `kLandmarksSubsetIdxs` của MediaPipe (`face_blendshapes_graph.cc`).
pub const BLENDSHAPE_SUBSET: [u16; 146] = [
    0, 1, 4, 5, 6, 7, 8, 10, 13, 14, 17, 21, 33, 37, 39, 40, 46, 52, 53, 54, 55, 58, 61, 63, 65, 66, 67, 70, 78, 80,
    81, 82, 84, 87, 88, 91, 93, 95, 103, 105, 107, 109, 127, 132, 133, 136, 144, 145, 146, 148, 149, 150, 152, 153,
    154, 155, 157, 158, 159, 160, 161, 162, 163, 168, 172, 173, 176, 178, 181, 185, 191, 195, 197, 234, 246, 249, 251,
    263, 267, 269, 270, 276, 282, 283, 284, 285, 288, 291, 293, 295, 296, 297, 300, 308, 310, 311, 312, 314, 317, 318,
    321, 323, 324, 332, 334, 336, 338, 356, 361, 362, 365, 373, 374, 375, 377, 378, 379, 380, 381, 382, 384, 385, 386,
    387, 388, 389, 390, 397, 398, 400, 402, 405, 409, 415, 454, 466, 468, 469, 470, 471, 472, 473, 474, 475, 476, 477,
];

/// Vị trí một số hệ số trong 52 hệ số blendshape (tên theo MediaPipe/ARKit).
mod bs {
    pub const CHEEK_SQUINT: [usize; 2] = [7, 8];
    pub const EYE_BLINK: [usize; 2] = [9, 10];
    pub const EYE_LOOK_DOWN: [usize; 2] = [11, 12];
    pub const EYE_SQUINT: [usize; 2] = [19, 20];
    pub const MOUTH_SMILE: [usize; 2] = [44, 45];
}

/// Trạng thái mắt và biểu cảm liên quan của một khuôn mặt. Các cặp `[trái, phải]` theo tên
/// blendshape của MediaPipe; mọi hệ số 0..1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Eyes {
    /// Xác suất vùng cắt thật sự là mặt nhìn thấy được (0..1). Mặt nghiêng hẳn, quay lưng hoặc
    /// mờ nặng cho giá trị gần 0: khi đó các hệ số dưới đây vô nghĩa.
    pub presence: f32,
    /// `eyeBlink`: mi mắt khép (nhắm, nhưng cũng cao khi nhìn xuống hoặc cười híp).
    pub blink: [f32; 2],
    /// `eyeLookDown`: nhìn xuống.
    pub look_down: [f32; 2],
    /// `eyeSquint`: nheo mắt.
    pub squint: [f32; 2],
    /// Trung bình `mouthSmileLeft/Right`.
    pub smile: f32,
    /// Trung bình `cheekSquintLeft/Right`.
    pub cheek_squint: f32,
    /// Góc nghiêng đầu (độ, dương = xoay theo chiều kim đồng hồ trên ảnh), lấy từ 2 điểm mắt.
    pub roll: f32,
}

impl Eyes {
    /// Mức khép của mắt **mở hơn** trong hai mắt (0..1): cả hai mắt cùng khép mới coi là khép,
    /// nên nháy một mắt hay một mắt bị che không làm tăng giá trị.
    pub fn closure(&self) -> f32 {
        self.blink[0].min(self.blink[1])
    }
}

/// Lô đầu vào landmarker cho nhiều mặt của một ảnh.
#[derive(Debug, Clone)]
pub struct MeshBatch {
    /// Tensor `B×256×256×3` f32 RGB 0..1; `B` ≥ số mặt, phần đệm là 0.
    pub tensor: Tensor,
    /// Góc xoay đã áp cho từng mặt thật (độ), trả lại trong [`Eyes::roll`].
    pub rolls: Vec<f32>,
}

/// Mặt có đủ lớn để chạy landmarker trên ảnh `dims` (rộng, cao px) không.
pub fn mesh_eligible(face: &Face, dims: (u32, u32)) -> bool {
    let w = face.bbox[2] * dims.0 as f32;
    let h = face.bbox[3] * dims.1 as f32;
    w.max(h) >= MIN_FACE_PX
}

/// Dựng lô đầu vào landmarker cho `faces` (toạ độ chuẩn hoá theo `img`), cùng thứ tự, đệm 0
/// tới `batch` mặt (`batch` < số mặt thì lấy số mặt).
///
/// Đệm tới cỡ lô cố định để DirectML dùng lại đồ thị đã tối ưu: đổi cỡ lô mỗi lần gọi làm suy
/// luận chậm gấp ~2 lần (máy dev, GTX 1650 Ti).
pub fn mesh_batch(img: &RgbImage, faces: &[&Face], batch: usize) -> MeshBatch {
    let edge = MESH_EDGE as usize;
    let per = edge * edge * 3;
    let n = batch.max(faces.len());
    let mut t = vec![0f32; per * n];
    let rolls = faces
        .iter()
        .zip(t.chunks_exact_mut(per))
        .map(|(face, out)| crop_into(img, face, out))
        .collect();
    let e = i64::from(MESH_EDGE);
    MeshBatch {
        tensor: Tensor::f32(vec![n as i64, e, e, 3], t),
        rolls,
    }
}

/// Cắt một mặt vào `out` (`256×256×3`); trả góc xoay đã áp (độ).
///
/// Hai bước để vừa nhanh vừa không răng cưa: (1) cắt hình chữ nhật bao vùng xoay và thu nhỏ
/// bằng SIMD về đúng 1 px nguồn ≈ 1 px đầu ra (chỉ thu, không phóng); (2) lấy mẫu song tuyến
/// theo hướng xoay trên ảnh nhỏ đó. ~1–2 ms mỗi mặt trên máy dev.
fn crop_into(img: &RgbImage, face: &Face, out: &mut [f32]) -> f32 {
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let b = face.bbox;
    let (cx, cy) = ((b[0] + b[2] * 0.5) * iw, (b[1] + b[3] * 0.5) * ih);
    let side = (b[2] * iw).max(b[3] * ih) * CROP_SCALE;
    // Vector mắt phải → mắt trái của người trong ảnh (trên ảnh: trái → phải khi đứng thẳng).
    let (rx, ry) = (face.landmarks[0] * iw, face.landmarks[1] * ih);
    let (lx, ly) = (face.landmarks[2] * iw, face.landmarks[3] * ih);
    let angle = (ly - ry).atan2(lx - rx);
    let (sin, cos) = angle.sin_cos();

    // (1) Vùng bao hình vuông đã xoay, kẹp trong ảnh, thu theo hệ số `f` ≤ 1.
    let half = side * 0.5 * (cos.abs() + sin.abs());
    let x0 = (cx - half).floor().max(0.0);
    let y0 = (cy - half).floor().max(0.0);
    let x1 = (cx + half).ceil().min(iw);
    let y1 = (cy + half).ceil().min(ih);
    if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
        return angle.to_degrees();
    }
    let f = (MESH_EDGE as f32 / side).min(1.0);
    let rw = (((x1 - x0) * f).round() as u32).max(1);
    let rh = (((y1 - y0) * f).round() as u32).max(1);
    let region = resize_rgb_crop(
        img,
        (f64::from(x0), f64::from(y0), f64::from(x1 - x0), f64::from(y1 - y0)),
        rw,
        rh,
        Filter::Bilinear,
    );
    let (sx, sy) = (rw as f32 / (x1 - x0), rh as f32 / (y1 - y0));

    // (2) Lấy mẫu xoay trên vùng đã thu.
    let edge = MESH_EDGE as usize;
    let c = edge as f32 * 0.5;
    let px = side / MESH_EDGE as f32;
    for v in 0..edge {
        let oy = (v as f32 + 0.5 - c) * px;
        for u in 0..edge {
            let ox = (u as f32 + 0.5 - c) * px;
            let x = (cx + ox * cos - oy * sin - x0) * sx;
            let y = (cy + ox * sin + oy * cos - y0) * sy;
            let p = bilinear(&region, x, y);
            let o = (v * edge + u) * 3;
            out[o] = p[0] * (1.0 / 255.0);
            out[o + 1] = p[1] * (1.0 / 255.0);
            out[o + 2] = p[2] * (1.0 / 255.0);
        }
    }
    angle.to_degrees()
}

/// Lấy mẫu song tuyến tại `(x, y)` (px, tâm px ở `.5`); ngoài ảnh = đen.
fn bilinear(img: &RgbImage, x: f32, y: f32) -> [f32; 3] {
    let (w, h) = (img.width() as i64, img.height() as i64);
    let raw = img.as_raw();
    let (fx, fy) = (x - 0.5, y - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (ax, ay) = (fx - x0, fy - y0);
    let (x0, y0) = (x0 as i64, y0 as i64);
    let get = |xx: i64, yy: i64| -> [f32; 3] {
        if xx < 0 || yy < 0 || xx >= w || yy >= h {
            return [0.0; 3];
        }
        let i = ((yy * w + xx) * 3) as usize;
        [f32::from(raw[i]), f32::from(raw[i + 1]), f32::from(raw[i + 2])]
    };
    let (a, b, c, d) = (get(x0, y0), get(x0 + 1, y0), get(x0, y0 + 1), get(x0 + 1, y0 + 1));
    let mut out = [0f32; 3];
    for i in 0..3 {
        let top = a[i] + (b[i] - a[i]) * ax;
        let bot = c[i] + (d[i] - c[i]) * ax;
        out[i] = top + (bot - top) * ay;
    }
    out
}

/// Kết quả landmarker cho một mặt.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshResult {
    /// Xác suất có mặt (0..1).
    pub presence: f32,
    /// 478 điểm `(x, y)` (px trên khung 256).
    pub points: Vec<[f32; 2]>,
}

/// Lấy tensor f32 theo tên và kiểm số phần tử.
fn f32_output<'a>(get: &impl Fn(&str) -> Option<&'a Tensor>, name: &str, len: usize) -> Result<&'a [f32], DecodeError> {
    let t = get(name).ok_or_else(|| DecodeError(format!("thiếu {name}")))?;
    let TensorData::F32(v) = &t.data else {
        return Err(DecodeError(format!("{name} không phải f32")));
    };
    if v.len() != len {
        return Err(DecodeError(format!("{name} có {} phần tử, cần {len}", v.len())));
    }
    Ok(v)
}

/// Giải mã đầu ra landmarker cho lô `n` mặt.
///
/// # Errors
/// [`DecodeError`] khi thiếu tensor, sai kiểu hoặc sai số phần tử.
pub fn decode_mesh<'a>(get: impl Fn(&str) -> Option<&'a Tensor>, n: usize) -> Result<Vec<MeshResult>, DecodeError> {
    let pts = f32_output(&get, LANDMARKS_OUTPUT, n * POINTS * 3)?;
    let logits = f32_output(&get, PRESENCE_OUTPUT, n)?;
    Ok(pts
        .as_chunks::<{ POINTS * 3 }>()
        .0
        .iter()
        .zip(logits)
        .map(|(p, &logit)| MeshResult {
            presence: sigmoid(logit),
            points: p.as_chunks::<3>().0.iter().map(|c| [c[0], c[1]]).collect(),
        })
        .collect())
}

/// Đầu vào model blendshape (`1×146×2`) từ điểm mốc của một mặt.
///
/// Toạ độ giữ nguyên px khung 256: model không phụ thuộc thang đo (đã kiểm: nhân toạ độ với
/// cạnh vùng cắt cho cùng hệ số), nên không cần đổi về px ảnh gốc như MediaPipe làm.
pub fn blendshape_input(mesh: &MeshResult) -> Tensor {
    let mut v = Vec::with_capacity(BLENDSHAPE_SUBSET.len() * 2);
    for &i in &BLENDSHAPE_SUBSET {
        let p = mesh.points.get(usize::from(i)).copied().unwrap_or_default();
        v.extend_from_slice(&p);
    }
    Tensor::f32(vec![1, BLENDSHAPE_SUBSET.len() as i64, 2], v)
}

/// Giải mã 52 hệ số blendshape thành [`Eyes`].
///
/// - `presence`: [`MeshResult::presence`] của mặt đó.
/// - `roll`: [`MeshBatch::rolls`] của mặt đó.
///
/// # Errors
/// [`DecodeError`] khi thiếu tensor, sai kiểu hoặc sai số phần tử.
pub fn decode_blendshapes<'a>(
    get: impl Fn(&str) -> Option<&'a Tensor>,
    presence: f32,
    roll: f32,
) -> Result<Eyes, DecodeError> {
    let c = f32_output(&get, BLENDSHAPES_OUTPUT, BLENDSHAPES)?;
    let pair = |i: [usize; 2]| [c[i[0]].clamp(0.0, 1.0), c[i[1]].clamp(0.0, 1.0)];
    let mean = |i: [usize; 2]| {
        let p = pair(i);
        (p[0] + p[1]) * 0.5
    };
    Ok(Eyes {
        presence,
        blink: pair(bs::EYE_BLINK),
        look_down: pair(bs::EYE_LOOK_DOWN),
        squint: pair(bs::EYE_SQUINT),
        smile: mean(bs::MOUTH_SMILE),
        cheek_squint: mean(bs::CHEEK_SQUINT),
        roll,
    })
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn face_at(bbox: [f32; 4], eyes: [(f32, f32); 2]) -> Face {
        let mut landmarks = [0.5f32; 10];
        landmarks[..4].copy_from_slice(&[eyes[0].0, eyes[0].1, eyes[1].0, eyes[1].1]);
        Face {
            score: 0.9,
            bbox,
            landmarks,
            sharpness: None,
            eyes: None,
        }
    }

    fn red_top_blue_bottom(vertical: bool) -> RgbImage {
        let mut img = RgbImage::new(400, 400);
        for (x, y, p) in img.enumerate_pixels_mut() {
            let first = if vertical { y < 200 } else { x < 200 };
            *p = if first {
                image::Rgb([255, 0, 0])
            } else {
                image::Rgb([0, 0, 255])
            };
        }
        img
    }

    #[test]
    fn subset_has_146_valid_points() {
        assert_eq!(BLENDSHAPE_SUBSET.len(), 146);
        assert!(BLENDSHAPE_SUBSET.iter().all(|&i| usize::from(i) < POINTS));
        assert!(BLENDSHAPE_SUBSET.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn crop_is_centered_and_upright() {
        let img = red_top_blue_bottom(true);
        let f = face_at([0.375, 0.375, 0.25, 0.25], [(0.45, 0.45), (0.55, 0.45)]);
        let b = mesh_batch(&img, &[&f], 2);
        assert_eq!(b.tensor.shape, vec![2, 256, 256, 3]);
        assert_eq!(b.rolls.len(), 1);
        assert!(b.rolls[0].abs() < 1e-4);
        let TensorData::F32(v) = &b.tensor.data else { panic!() };
        let at = |u: usize, vv: usize| &v[(vv * 256 + u) * 3..(vv * 256 + u) * 3 + 3];
        assert!(at(128, 50)[0] > 0.99 && at(128, 50)[2] < 0.01, "trên là đỏ");
        assert!(at(128, 200)[2] > 0.99, "dưới là xanh");
        assert!(v[256 * 256 * 3..].iter().all(|&x| x == 0.0), "phần đệm là 0");
    }

    #[test]
    fn tilted_eyes_are_rotated_level() {
        // Đầu nghiêng 90°: mắt phải ở trên, mắt trái ở dưới → xoay 90°, nửa trái ảnh (đỏ) hiện
        // lên ở nửa dưới khung cắt.
        let img = red_top_blue_bottom(false);
        let f = face_at([0.375, 0.375, 0.25, 0.25], [(0.5, 0.45), (0.5, 0.55)]);
        let b = mesh_batch(&img, &[&f], 1);
        assert!((b.rolls[0] - 90.0).abs() < 1e-3, "{}", b.rolls[0]);
        let TensorData::F32(v) = &b.tensor.data else { panic!() };
        let at = |u: usize, vv: usize| v[(vv * 256 + u) * 3];
        assert!(at(128, 200) > 0.99 && at(128, 50) < 0.01);
    }

    #[test]
    fn small_faces_are_skipped() {
        let f = face_at([0.0, 0.0, 0.02, 0.03], [(0.0, 0.0), (0.01, 0.0)]);
        assert!(!mesh_eligible(&f, (2048, 1365)));
        assert!(mesh_eligible(&f, (4096, 2730)));
    }

    #[test]
    fn decodes_batch_and_blendshapes() {
        let n = 2;
        let pts: Vec<f32> = (0..n * POINTS * 3).map(|i| i as f32).collect();
        let mut outs = HashMap::new();
        outs.insert(LANDMARKS_OUTPUT.to_string(), Tensor::f32(vec![2, 1, 1, 1434], pts));
        outs.insert(
            PRESENCE_OUTPUT.to_string(),
            Tensor::f32(vec![2, 1, 1, 1], vec![0.0, 10.0]),
        );
        let m = decode_mesh(|k| outs.get(k), n).unwrap();
        assert_eq!(m.len(), 2);
        assert!((m[0].presence - 0.5).abs() < 1e-6 && m[1].presence > 0.99);
        assert_eq!(m[1].points[0], [1434.0, 1435.0]);
        let inp = blendshape_input(&m[0]);
        assert_eq!(inp.shape, vec![1, 146, 2]);
        let TensorData::F32(v) = &inp.data else { panic!() };
        // Điểm thứ 3 của tập con là điểm 4 → (12, 13).
        assert_eq!(&v[4..6], &[12.0, 13.0]);

        let mut c = vec![0f32; BLENDSHAPES];
        c[9] = 0.9;
        c[10] = 0.4;
        c[44] = 0.6;
        c[45] = 1.2;
        let mut o = HashMap::new();
        o.insert(BLENDSHAPES_OUTPUT.to_string(), Tensor::f32(vec![52], c));
        let e = decode_blendshapes(|k| o.get(k), 0.97, 3.0).unwrap();
        assert_eq!(e.blink, [0.9, 0.4]);
        assert!((e.closure() - 0.4).abs() < 1e-6);
        assert!((e.smile - 0.8).abs() < 1e-6, "kẹp về 1 trước khi lấy trung bình");
        assert_eq!((e.presence, e.roll), (0.97, 3.0));
        o.clear();
        assert!(decode_blendshapes(|k| o.get(k), 1.0, 0.0).is_err());
    }
}
