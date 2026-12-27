//! Nhận ra ai trong ảnh (05 §6.1): cắt thẳng khuôn mặt theo 5 điểm mốc rồi tính vector bằng [`FACE_IDENTITY`].
//!
//! - **Vào:** ô 112×112 RGB, mắt mũi miệng nằm đúng vị trí mẫu, `(giá trị − 127,5) / 127,5`.
//! - **Ra:** vector 512 chiều, chuẩn hoá L2; hai mặt của cùng một người có cosine cao.
//!
//! Vector khuôn mặt là dữ liệu sinh trắc: chỉ lưu trong thư mục dự án trên máy, không ghi log, không gửi đi đâu. Gom các
//! mặt thành từng người ở module `people`.

use crate::face::Face;
use crate::models::FACE_IDENTITY;
use crate::protocol::{Tensor, TensorData};
use image::RgbImage;

/// Cạnh ô mặt đưa vào model (px).
const EDGE: usize = FACE_IDENTITY.input_edge as usize;
/// Vị trí mắt, mũi, khoé miệng trên ô 112×112 mà model được huấn luyện (mẫu ArcFace).
const TEMPLATE: [[f32; 2]; 5] = [
    [38.2946, 51.6963],
    [73.5318, 51.5014],
    [56.0252, 71.7366],
    [41.5493, 92.3655],
    [70.7299, 92.2041],
];
/// Mặt hẹp hơn mức này (px trên ảnh xem trước 2048 px) thì không đủ chi tiết để nhận ra ai.
const MIN_WIDTH: f32 = 50.0;
/// Mặt rộng từ mức này (px) mới được coi là rõ.
const CLEAR_WIDTH: f32 = 80.0;
/// Mũi lệch khỏi giữa hai mắt quá mức này (theo khoảng cách hai mắt) là đang quay ngang.
const CLEAR_TURN: f32 = 0.35;
/// Số mẫu tối đa mỗi chiều cho một điểm của ô mặt: mặt rộng tới khoảng 900 px vẫn không bị răng cưa.
const MAX_SAMPLES: usize = 12;

/// Mặt đủ lớn để tính vector không.
///
/// - `dims`: kích thước ảnh chứa mặt (px).
pub fn identifiable(face: &Face, dims: (u32, u32)) -> bool {
    face.bbox[2] * dims.0 as f32 >= MIN_WIDTH
}

/// Mặt nhìn khá thẳng và đủ lớn: chỉ những mặt này được dùng để quyết định có bao nhiêu người.
///
/// - `dims`: kích thước ảnh chứa mặt (px).
pub fn clearly_seen(face: &Face, dims: (u32, u32)) -> bool {
    let p = points(face, dims);
    let eyes = [p[1][0] - p[0][0], p[1][1] - p[0][1]];
    let nose = [p[2][0] - (p[0][0] + p[1][0]) / 2.0, p[2][1] - (p[0][1] + p[1][1]) / 2.0];
    let span = (eyes[0] * eyes[0] + eyes[1] * eyes[1]).max(1e-6);
    let turned = (nose[0] * eyes[0] + nose[1] * eyes[1]).abs() / span;
    face.bbox[2] * dims.0 as f32 >= CLEAR_WIDTH && turned <= CLEAR_TURN
}

/// 5 điểm mốc theo px.
fn points(face: &Face, (w, h): (u32, u32)) -> [[f32; 2]; 5] {
    std::array::from_fn(|i| [face.landmarks[2 * i] * w as f32, face.landmarks[2 * i + 1] * h as f32])
}

/// Phép xoay + phóng đều + dời, từ px trên ô mặt sang px trên ảnh: `x' = a·x − b·y + tx`, `y' = b·x + a·y + ty`.
#[derive(Debug, Clone, Copy)]
struct Similarity {
    a: f32,
    b: f32,
    t: [f32; 2],
}

impl Similarity {
    /// Khớp bình phương nhỏ nhất [`TEMPLATE`] vào `to`.
    fn fit(to: &[[f32; 2]; 5]) -> Self {
        let mean = |p: &[[f32; 2]; 5]| [0, 1].map(|k| p.iter().map(|q| q[k]).sum::<f32>() / 5.0);
        let (from, into) = (mean(&TEMPLATE), mean(to));
        let (mut a, mut b, mut n) = (0.0, 0.0, 0.0);
        for (p, q) in TEMPLATE.iter().zip(to) {
            let (sx, sy) = (p[0] - from[0], p[1] - from[1]);
            let (dx, dy) = (q[0] - into[0], q[1] - into[1]);
            a += sx * dx + sy * dy;
            b += sx * dy - sy * dx;
            n += sx * sx + sy * sy;
        }
        let (a, b) = (a / n, b / n);
        Self {
            a,
            b,
            t: [into[0] - a * from[0] + b * from[1], into[1] - b * from[0] - a * from[1]],
        }
    }

    fn apply(&self, x: f32, y: f32) -> [f32; 2] {
        [self.a * x - self.b * y + self.t[0], self.b * x + self.a * y + self.t[1]]
    }
}

/// Ảnh tại `(x, y)` px (tâm điểm ảnh là số nguyên), nội suy song tuyến; ngoài ảnh là đen.
fn sample(img: &RgbImage, [x, y]: [f32; 2]) -> [f32; 3] {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let mut out = [0.0; 3];
    for (dx, dy, weight) in [
        (0.0, 0.0, (1.0 - fx) * (1.0 - fy)),
        (1.0, 0.0, fx * (1.0 - fy)),
        (0.0, 1.0, (1.0 - fx) * fy),
        (1.0, 1.0, fx * fy),
    ] {
        let (px, py) = (x0 + dx, y0 + dy);
        if px >= 0.0
            && py >= 0.0
            && let Some(p) = img.get_pixel_checked(px as u32, py as u32)
        {
            for (o, &v) in out.iter_mut().zip(&p.0) {
                *o += weight * f32::from(v);
            }
        }
    }
    out
}

/// Tensor `1×3×112×112` của một mặt đã cắt thẳng. Chi phí: dưới 5 ms với mặt chiếm gần hết ảnh 2048 px.
///
/// - `img`: ảnh sRGB 8-bit đã xoay đúng chiều; `face` là mặt trong chính ảnh đó.
pub(crate) fn identity_input(img: &RgbImage, face: &Face) -> Tensor {
    let map = Similarity::fit(&points(face, img.dimensions()));
    // Mỗi điểm trên ô phủ `scale` điểm ảnh: lấy trung bình trên vùng đó, nếu không mặt lớn bị răng cưa.
    let scale = map.a.hypot(map.b);
    let n = (scale.ceil() as usize).clamp(1, MAX_SAMPLES);
    let offsets: Vec<f32> = (0..n).map(|i| (i as f32 + 0.5) / n as f32 - 0.5).collect();
    let mut data = vec![0f32; 3 * EDGE * EDGE];
    for y in 0..EDGE {
        for x in 0..EDGE {
            let mut sum = [0.0; 3];
            for dy in &offsets {
                for dx in &offsets {
                    let rgb = sample(img, map.apply(x as f32 + dx, y as f32 + dy));
                    sum.iter_mut().zip(rgb).for_each(|(s, v)| *s += v);
                }
            }
            for (c, s) in sum.iter().enumerate() {
                data[(c * EDGE + y) * EDGE + x] = (s / (n * n) as f32 - 127.5) / 127.5;
            }
        }
    }
    Tensor::f32(vec![1, 3, EDGE as i64, EDGE as i64], data)
}

/// Vector đã chuẩn hoá L2 từ đầu ra của model.
///
/// # Errors
/// Đầu ra không phải số thực, rỗng, hoặc có số không hợp lệ, dạng chuỗi.
pub(crate) fn decode_identity(tensor: Tensor) -> Result<Vec<f32>, String> {
    let TensorData::F32(mut v) = tensor.data else {
        return Err(format!("đầu ra {} không phải f32", FACE_IDENTITY.name));
    };
    if v.is_empty() || v.iter().any(|x| !x.is_finite()) {
        return Err(format!("đầu ra {} rỗng hoặc có số không hợp lệ", FACE_IDENTITY.name));
    }
    crate::embedding::l2_normalize(&mut v);
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mặt có 5 điểm mốc là mẫu phóng `k` lần, xoay `angle` rad quanh gốc rồi dời, trong ảnh `dims`.
    fn face(k: f32, angle: f32, shift: [f32; 2], (w, h): (u32, u32)) -> Face {
        let (sin, cos) = angle.sin_cos();
        let mut landmarks = [0.0; 10];
        for (i, [x, y]) in TEMPLATE.into_iter().enumerate() {
            landmarks[2 * i] = (k * (cos * x - sin * y) + shift[0]) / w as f32;
            landmarks[2 * i + 1] = (k * (sin * x + cos * y) + shift[1]) / h as f32;
        }
        Face {
            score: 0.9,
            bbox: [0.1, 0.1, 112.0 * k / w as f32, 112.0 * k / h as f32],
            landmarks,
            sharpness: None,
            eyes: None,
        }
    }

    /// Mặt nghiêng, phóng to: điểm mốc trên ảnh phải rơi đúng vị trí mẫu trên ô.
    #[test]
    fn landmarks_land_on_the_template() {
        let dims = (900, 700);
        let f = face(3.0, 0.4, [250.0, 60.0], dims);
        let map = Similarity::fit(&points(&f, dims));
        for ([x, y], want) in TEMPLATE.into_iter().zip(points(&f, dims)) {
            let got = map.apply(x, y);
            assert!((got[0] - want[0]).abs() < 0.01 && (got[1] - want[1]).abs() < 0.01);
        }
    }

    /// Màu giữ đúng kênh và thang; phần ngoài ảnh là đen.
    #[test]
    fn input_is_rgb_and_black_outside() {
        let img = RgbImage::from_pixel(224, 224, image::Rgb([255, 0, 127]));
        let f = face(2.0, 0.0, [-60.0, 0.0], (224, 224));
        let t = identity_input(&img, &f);
        assert_eq!(t.shape, [1, 3, 112, 112]);
        let TensorData::F32(v) = &t.data else { panic!() };
        let at = |c: usize, x: usize, y: usize| v[(c * EDGE + y) * EDGE + x];
        assert!((at(0, 60, 60) - 1.0).abs() < 1e-4 && (at(1, 60, 60) + 1.0).abs() < 1e-4);
        assert!(at(2, 60, 60).abs() < 0.01);
        assert_eq!(at(0, 5, 60), -1.0, "ngoài mép trái");
    }

    #[test]
    fn clear_faces_are_large_and_frontal() {
        let dims = (1000, 1000);
        let front = face(1.0, 0.3, [300.0, 300.0], dims);
        assert!(clearly_seen(&front, dims) && identifiable(&front, dims));
        let small = face(0.6, 0.0, [300.0, 300.0], dims);
        assert!(!clearly_seen(&small, dims) && identifiable(&small, dims));
        let mut turned = face(1.0, 0.0, [300.0, 300.0], dims);
        turned.landmarks[4] = turned.landmarks[0];
        assert!(!clearly_seen(&turned, dims));
        assert!(!identifiable(&face(0.4, 0.0, [0.0; 2], dims), dims));
    }

    #[test]
    fn broken_outputs_are_errors() {
        let t = |v: Vec<f32>| Tensor::f32(vec![1, v.len() as i64], v);
        assert_eq!(decode_identity(t(vec![3.0, 4.0])), Ok(vec![0.6, 0.8]));
        assert!(decode_identity(t(vec![f32::NAN, 1.0])).is_err());
        assert!(decode_identity(t(Vec::new())).is_err());
    }
}
