//! Tiền/hậu xử lý model tách da (MediaPipe selfie multiclass 256×256) cho công cụ làm mịn da (05 §6.1).
//!
//! Model nhìn khung vuông 256 px, quá thô cho cả ảnh cưới. Vì vậy chạy một lượt cho cả ảnh (bắt tay, vai,
//! cổ) rồi một lượt cho từng mặt, khung gấp [`CROP_FACES`] lần mặt, và chép kết quả nét hơn đè lên
//! ([`SkinCoverage`]). Mép khung mặt tan dần nên không có đường ráp.
//!
//! Kết quả là **xác suất** da. Loại mắt, môi và chọn ngưỡng là việc của `pa-retouch`.

use crate::face::Face;
use crate::models::SKIN_SEGMENTER;
use crate::protocol::{Tensor, TensorData};
use crate::resize::{Filter, resize_rgb_crop};
use image::RgbImage;

/// Đầu ra của model: logit của 6 lớp trên lưới 256×256.
pub(crate) const SKIN_OUTPUT: &str = "Identity";
/// Số mặt tối đa được chạy riêng một lượt (mặt lớn trước). Đủ cho ảnh nhóm; mặt còn lại dùng lượt cả ảnh.
pub const MAX_SKIN_FACES: usize = 16;

/// Cạnh đầu vào và đầu ra của model (px).
const EDGE: usize = SKIN_SEGMENTER.input_edge as usize;
/// Số lớp: nền, tóc, da người, da mặt, quần áo, khác.
const CLASSES: usize = 6;
/// Hai lớp tính là da: da người và da mặt.
const SKIN_CLASSES: std::ops::Range<usize> = 2..4;
/// Cạnh khung của lượt chạy riêng, theo cạnh lớn của khung mặt.
const CROP_FACES: f32 = 3.0;
/// Tâm mặt nằm ở mức này của khung (từ trên xuống): chừa chỗ cho cổ và vai.
const CROP_CENTER_Y: f32 = 0.42;
/// Mặt có diện tích dưới tỉ lệ này so với mặt lớn nhất thì không chạy riêng.
const MIN_REL_AREA: f32 = 0.05;
/// Khung mặt giữ trọn ảnh hưởng tới đây rồi tan dần tới [`FADE_END`] (0 = tâm, 1 = mép khung).
const FADE_START: f32 = 0.6;
/// Từ đây ra mép, khung mặt không còn ảnh hưởng.
const FADE_END: f32 = 0.95;

/// Cạnh ảnh vuông mà bước tách người nhận và trả (điểm).
pub const PERSON_EDGE: usize = EDGE;

/// Vùng vuông của ảnh mà một lượt chạy nhìn thấy (px ảnh nguồn; có thể tràn ra ngoài ảnh).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Square {
    /// Mép trái.
    x: f32,
    /// Mép trên.
    y: f32,
    /// Cạnh.
    side: f32,
}

impl Square {
    /// Khung nhỏ nhất chứa cả ảnh `w × h`, ảnh ở giữa.
    pub(crate) fn whole(w: u32, h: u32) -> Self {
        let side = w.max(h) as f32;
        Self {
            x: (w as f32 - side) / 2.0,
            y: (h as f32 - side) / 2.0,
            side,
        }
    }

    /// Khung quanh một mặt trong ảnh `w × h`.
    pub(crate) fn around(face: &Face, w: u32, h: u32) -> Self {
        let [x, y, fw, fh] = face.bbox;
        let (w, h) = (w as f32, h as f32);
        let side = (CROP_FACES * (fw * w).max(fh * h)).max(1.0);
        Self {
            x: (x + fw / 2.0) * w - side / 2.0,
            y: (y + fh / 2.0) * h - side * CROP_CENTER_Y,
            side,
        }
    }
}

/// Các mặt được chạy riêng, **mặt lớn trước** để mặt nhỏ đứng cạnh chép đè lên sau.
pub(crate) fn crop_faces(faces: &[Face]) -> Vec<&Face> {
    let mut picked: Vec<&Face> = faces.iter().collect();
    picked.sort_by(|a, b| b.area().total_cmp(&a.area()));
    let largest = picked.first().map_or(0.0, |f| f.area());
    picked.retain(|f| f.area() > 0.0 && f.area() >= MIN_REL_AREA * largest);
    picked.truncate(MAX_SKIN_FACES);
    picked
}

/// Tensor đầu vào `1×256×256×3` (RGB 0..1) của vùng `at`; phần tràn ra ngoài ảnh là đen.
pub(crate) fn skin_input(img: &RgbImage, at: Square) -> Tensor {
    let mut data = vec![0.0f32; EDGE * EDGE * 3];
    let (cols, rows) = (
        Span::new(at.x, at.side, img.width()),
        Span::new(at.y, at.side, img.height()),
    );
    if let (Some(c), Some(r)) = (cols, rows) {
        let crop = (f64::from(c.from), f64::from(r.from), f64::from(c.len), f64::from(r.len));
        let small = resize_rgb_crop(img, crop, c.cells as u32, r.cells as u32, Filter::Bilinear);
        for (y, row) in small.rows().enumerate() {
            let start = ((r.first + y) * EDGE + c.first) * 3;
            for (out, v) in data[start..].iter_mut().zip(row.flat_map(|p| p.0)) {
                *out = f32::from(v) / 255.0;
            }
        }
    }
    Tensor::f32(vec![1, EDGE as i64, EDGE as i64, 3], data)
}

/// Phần của một trục khung vuông nằm trong ảnh, và những ô đầu vào nó chiếm.
struct Span {
    /// Vị trí bắt đầu trong ảnh (px).
    from: f32,
    /// Độ dài trong ảnh (px).
    len: f32,
    /// Ô đầu tiên trên lưới 256.
    first: usize,
    /// Số ô.
    cells: usize,
}

impl Span {
    /// `None` khi khung không chạm ảnh dài `limit` px. Vị trí được kéo về đúng ranh giới ô, nên ô thứ `i` của
    /// lưới luôn ứng với `start + i · side / 256`.
    fn new(start: f32, side: f32, limit: u32) -> Option<Self> {
        let cell = side / EDGE as f32;
        let limit = limit as f32;
        let first = (-start / cell).ceil().max(0.0) as usize;
        let last = (((limit - start) / cell).floor().max(0.0) as usize).min(EDGE);
        if last <= first {
            return None;
        }
        let from = (start + first as f32 * cell).max(0.0);
        Some(Self {
            from,
            len: ((last - first) as f32 * cell).min(limit - from),
            first,
            cells: last - first,
        })
    }
}

/// Xác suất da 0..1 trên lưới 256×256 từ đầu ra của model.
///
/// # Errors
/// Mô tả lỗi khi đầu ra sai kích thước hoặc kiểu.
pub(crate) fn decode_skin(tensor: &Tensor) -> Result<Vec<f32>, String> {
    decode_classes(tensor, SKIN_CLASSES)
}

/// Xác suất là người (cả tóc, quần áo, đồ cầm tay) 0..1 trên lưới 256×256.
///
/// # Errors
/// Như [`decode_skin`].
pub(crate) fn decode_person(tensor: &Tensor) -> Result<Vec<f32>, String> {
    decode_classes(tensor, 1..CLASSES)
}

/// Tổng xác suất của các lớp `wanted`.
fn decode_classes(tensor: &Tensor, wanted: std::ops::Range<usize>) -> Result<Vec<f32>, String> {
    let TensorData::F32(logits) = &tensor.data else {
        return Err(format!("{SKIN_OUTPUT} không phải f32"));
    };
    if logits.len() != EDGE * EDGE * CLASSES {
        return Err(format!("{SKIN_OUTPUT} có {} số", logits.len()));
    }
    let probability = |l: &[f32; CLASSES]| {
        let max = l.iter().copied().fold(f32::MIN, f32::max);
        let e = l.map(|v| (v - max).exp());
        e[wanted.clone()].iter().sum::<f32>() / e.iter().sum::<f32>()
    };
    Ok(logits.as_chunks::<CLASSES>().0.iter().map(probability).collect())
}

/// Tensor đầu vào từ một ảnh vuông sRGB 0..=1 cạnh [`PERSON_EDGE`].
///
/// # Panics
/// Khi `rgb` không đủ `PERSON_EDGE²` điểm.
pub(crate) fn person_input(rgb: &[[f32; 3]]) -> Tensor {
    assert_eq!(rgb.len(), EDGE * EDGE, "ảnh phải là {EDGE}×{EDGE}");
    let data = rgb.as_flattened().iter().map(|v| v.clamp(0.0, 1.0)).collect();
    Tensor::f32(vec![1, EDGE as i64, EDGE as i64, 3], data)
}

/// Xác suất da ghép từ mọi lượt chạy, đọc được ở vị trí bất kỳ của ảnh.
#[derive(Debug, Clone)]
pub struct SkinCoverage {
    /// Kích thước ảnh nguồn (px).
    dims: (f32, f32),
    /// Lượt cả ảnh trước, rồi từng mặt.
    views: Vec<(Square, Vec<f32>)>,
}

impl SkinCoverage {
    /// Bắt đầu từ lượt chạy cả ảnh `w × h`.
    pub(crate) fn new(w: u32, h: u32, whole: Vec<f32>) -> Self {
        Self {
            dims: (w as f32, h as f32),
            views: vec![(Square::whole(w, h), whole)],
        }
    }

    /// Thêm lượt chạy quanh một mặt, đè lên những lượt trước nó.
    pub(crate) fn push(&mut self, at: Square, probability: Vec<f32>) {
        self.views.push((at, probability));
    }

    /// Xác suất da tại toạ độ chuẩn hoá `(u, v)` (0..1, gốc trên-trái). Gọi được từ nhiều luồng.
    pub fn at(&self, u: f32, v: f32) -> f32 {
        let (x, y) = (u * self.dims.0, v * self.dims.1);
        let mut p = 0.0;
        for (i, (square, grid)) in self.views.iter().enumerate() {
            let (s, t) = ((x - square.x) / square.side, (y - square.y) / square.side);
            let weight = if i == 0 { 1.0 } else { fade(s) * fade(t) };
            if weight > 0.0 {
                p += (bilinear(grid, s, t) - p) * weight;
            }
        }
        p
    }
}

/// Ảnh hưởng của khung mặt theo một trục; `s` từ 0 tới 1 trong khung, ngoài đó là 0.
fn fade(s: f32) -> f32 {
    let t = (((2.0 * s - 1.0).abs() - FADE_START) / (FADE_END - FADE_START)).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// Đọc lưới 256×256 tại `(s, t)` (0..1), nội suy song tuyến, kẹp ở mép.
fn bilinear(grid: &[f32], s: f32, t: f32) -> f32 {
    let last = (EDGE - 1) as f32;
    let gx = (s * EDGE as f32 - 0.5).clamp(0.0, last);
    let gy = (t * EDGE as f32 - 0.5).clamp(0.0, last);
    let (x0, y0) = (gx as usize, gy as usize);
    let (x1, y1) = ((x0 + 1).min(EDGE - 1), (y0 + 1).min(EDGE - 1));
    let (fx, fy) = (gx - x0 as f32, gy - y0 as f32);
    let row = |y: usize| grid[y * EDGE + x0] * (1.0 - fx) + grid[y * EDGE + x1] * fx;
    row(y0) * (1.0 - fy) + row(y1) * fy
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(bbox: [f32; 4]) -> Face {
        Face {
            score: 0.9,
            bbox,
            landmarks: [0.0; 10],
            sharpness: None,
            eyes: None,
        }
    }

    /// Ảnh ngang: nội dung nằm giữa khung vuông, trên và dưới là đen.
    #[test]
    fn whole_image_is_letterboxed() {
        let img = RgbImage::from_pixel(400, 200, image::Rgb([255, 0, 0]));
        let t = skin_input(&img, Square::whole(400, 200));
        assert_eq!(t.shape, vec![1, 256, 256, 3]);
        let TensorData::F32(v) = &t.data else { panic!() };
        let red = |x: usize, y: usize| v[(y * 256 + x) * 3];
        assert_eq!((red(128, 63), red(128, 64)), (0.0, 1.0));
        assert_eq!((red(128, 191), red(128, 192)), (1.0, 0.0));
        assert_eq!((red(0, 128), red(255, 128)), (1.0, 1.0));
    }

    /// Khung mặt tràn khỏi góc ảnh: chỉ phần trong ảnh có màu, đúng chỗ.
    #[test]
    fn crops_may_leave_the_image() {
        let img = RgbImage::from_fn(300, 300, |x, _| image::Rgb([if x < 50 { 255 } else { 0 }, 255, 0]));
        let at = Square {
            x: -128.0,
            y: -64.0,
            side: 256.0,
        };
        let t = skin_input(&img, at);
        let TensorData::F32(v) = &t.data else { panic!() };
        let px = |x: usize, y: usize| [v[(y * 256 + x) * 3], v[(y * 256 + x) * 3 + 1]];
        assert_eq!(px(127, 200), [0.0, 0.0], "ngoài ảnh");
        assert_eq!(px(130, 63), [0.0, 0.0], "ngoài ảnh");
        assert_eq!(px(177, 64), [1.0, 1.0], "cột 49 của ảnh");
        assert_eq!(px(178, 64), [0.0, 1.0], "cột 50 của ảnh");
        let outside = Square { x: 400.0, ..at };
        let TensorData::F32(v) = skin_input(&img, outside).data else {
            panic!()
        };
        assert!(v.iter().all(|&x| x == 0.0));
    }

    #[test]
    fn decode_sums_both_skin_classes() {
        let mut logits = vec![0.0f32; EDGE * EDGE * CLASSES];
        logits[2] = 20.0;
        logits[CLASSES + 3] = 20.0;
        logits[2 * CLASSES] = 20.0;
        let t = |n: usize| Tensor::f32(vec![1, 256, 256, 6], logits[..n].to_vec());
        let p = decode_skin(&t(logits.len())).unwrap();
        assert!(p[0] > 0.99 && p[1] > 0.99 && p[2] < 0.01);
        assert!((p[3] - 2.0 / 6.0).abs() < 1e-5);
        assert!(decode_skin(&t(12)).is_err());
        let person = decode_person(&t(logits.len())).unwrap();
        assert!(person[0] > 0.99 && person[1] > 0.99 && person[2] < 0.01);
    }

    /// Lượt của mặt thay hẳn lượt cả ảnh ở giữa khung và tan hết trước mép khung.
    #[test]
    fn face_view_replaces_the_centre_and_fades_out() {
        let f = face([0.45, 0.45, 0.1, 0.1]);
        let mut c = SkinCoverage::new(1000, 1000, vec![0.0; EDGE * EDGE]);
        c.push(Square::around(&f, 1000, 1000), vec![1.0; EDGE * EDGE]);
        assert_eq!(c.at(0.5, 0.5), 1.0);
        assert_eq!(c.at(0.5 + 0.149, 0.5), 0.0);
        assert_eq!(c.at(0.1, 0.1), 0.0);
        let edge = c.at(0.5 + 0.115, 0.5);
        assert!(edge > 0.1 && edge < 0.9, "{edge}");
    }

    #[test]
    fn only_faces_worth_it_get_their_own_view() {
        let mut faces = vec![face([0.0, 0.0, 0.01, 0.01]), face([0.0, 0.0, 0.2, 0.2])];
        let picked = crop_faces(&faces);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].bbox[2], 0.2);
        faces.extend((0..40).map(|_| face([0.0, 0.0, 0.1, 0.1])));
        assert_eq!(crop_faces(&faces).len(), MAX_SKIN_FACES);
        assert!(crop_faces(&[]).is_empty());
    }
}
