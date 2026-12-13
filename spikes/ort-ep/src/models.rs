//! Tiền xử lý và hậu xử lý cho hai model của D4, viết bằng Rust (ADR-02: lúc chạy không dùng Python).
//!
//! - **YuNet 2023mar** (phát hiện mặt, OpenCV Zoo, MIT).
//!   - Vào: ảnh BGR 0..255, NCHW, đặt vào khung 640×640 (thu nhỏ giữ tỉ lệ, phần thừa để đen).
//!   - Ra: 12 tensor (cls / obj / bbox / kps × bước lưới 8 / 16 / 32). File này giải mã thành
//!     khung mặt + 5 điểm mốc, rồi lọc trùng bằng NMS.
//! - **CLIP ViT-B/32**, phần mã hoá ảnh (bản ONNX của Xenova, MIT).
//!   - Vào: RGB, cạnh ngắn về 224 rồi cắt giữa 224×224, chuẩn hoá theo mean/std của CLIP.
//!   - Ra: `image_embeds`, vector 512 chiều, dùng để so độ giống nhau giữa các ảnh (gom burst).

use image::{RgbImage, imageops};

/// Cạnh đầu vào của YuNet (px). Model nhận ảnh vuông 640×640.
pub const YUNET_SIZE: u32 = 640;
/// Cạnh đầu vào của CLIP (px).
pub const CLIP_SIZE: u32 = 224;
const CLIP_MEAN: [f32; 3] = [0.481_454_66, 0.457_827_5, 0.408_210_73];
const CLIP_STD: [f32; 3] = [0.268_629_54, 0.261_302_58, 0.275_777_11];

/// Tạo tensor đầu vào cho YuNet từ một ảnh RGB 8-bit.
///
/// - `img`: ảnh nguồn, kích thước bất kỳ.
/// - Trả về `(dữ liệu, tỉ lệ)`:
///   - dữ liệu là tensor 1×3×640×640 (BGR, giá trị 0..255);
///   - tỉ lệ là hệ số nhân để đổi toạ độ trên tensor về toạ độ ảnh nguồn.
pub fn yunet_input(img: &RgbImage) -> (Vec<f32>, f32) {
    let s = YUNET_SIZE as f32 / img.width().max(img.height()) as f32;
    let (w, h) = ((img.width() as f32 * s).round() as u32, (img.height() as f32 * s).round() as u32);
    let small = imageops::resize(img, w, h, imageops::FilterType::Triangle);
    let n = (YUNET_SIZE * YUNET_SIZE) as usize;
    let mut t = vec![0f32; 3 * n];
    for (x, y, p) in small.enumerate_pixels() {
        let i = (y * YUNET_SIZE + x) as usize;
        t[i] = p[2] as f32; // B
        t[n + i] = p[1] as f32; // G
        t[2 * n + i] = p[0] as f32; // R
    }
    (t, 1.0 / s)
}

/// Một khuôn mặt YuNet tìm được, toạ độ tính theo pixel của ảnh nguồn.
#[derive(Clone, Debug)]
pub struct Face {
    /// Độ tin cậy 0..1.
    pub score: f32,
    /// Khung mặt: x, y (góc trên trái), rộng, cao.
    pub bbox: [f32; 4],
    /// 5 điểm mốc (mắt phải, mắt trái, mũi, khoé miệng phải, khoé miệng trái), mỗi điểm (x, y).
    pub kps: [f32; 10],
}

/// Tỉ lệ giao trên hợp (IoU) của hai khung x, y, w, h. 0 = không chạm, 1 = trùng khít.
fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let (x1, y1) = (a[0].max(b[0]), a[1].max(b[1]));
    let (x2, y2) = ((a[0] + a[2]).min(b[0] + b[2]), (a[1] + a[3]).min(b[1] + b[3]));
    let inter = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    inter / (a[2] * a[3] + b[2] * b[3] - inter).max(1e-6)
}

/// Giải mã đầu ra YuNet thành danh sách khuôn mặt.
///
/// - `get(tên)`: trả về tensor đầu ra theo tên (`cls_8`, `obj_16`, `bbox_32`, …), dạng mảng phẳng.
/// - `scale`: tỉ lệ do [`yunet_input`] trả về, để đổi toạ độ về ảnh nguồn.
/// - `score_thr`: ngưỡng tin cậy tối thiểu (OpenCV mặc định 0,6).
///
/// Điểm tin cậy = căn bậc hai của (cls × obj). Mặt trùng nhau (IoU ≥ 0,3) chỉ giữ cái có
/// điểm cao nhất. Kết quả xếp theo điểm giảm dần.
pub fn yunet_decode(get: &dyn Fn(&str) -> Vec<f32>, scale: f32, score_thr: f32) -> Vec<Face> {
    let mut faces = Vec::new();
    for stride in [8u32, 16, 32] {
        let cols = YUNET_SIZE / stride;
        let cls = get(&format!("cls_{stride}"));
        let obj = get(&format!("obj_{stride}"));
        let bbox = get(&format!("bbox_{stride}"));
        let kps = get(&format!("kps_{stride}"));
        for i in 0..cls.len() {
            let score = (cls[i].clamp(0.0, 1.0) * obj[i].clamp(0.0, 1.0)).sqrt();
            if score < score_thr {
                continue;
            }
            let (c, r) = ((i as u32 % cols) as f32, (i as u32 / cols) as f32);
            let s = stride as f32;
            let b = &bbox[i * 4..i * 4 + 4];
            let (cx, cy) = ((c + b[0]) * s, (r + b[1]) * s);
            let (w, h) = (b[2].exp() * s, b[3].exp() * s);
            let mut k = [0f32; 10];
            for j in 0..5 {
                k[2 * j] = (c + kps[i * 10 + 2 * j]) * s * scale;
                k[2 * j + 1] = (r + kps[i * 10 + 2 * j + 1]) * s * scale;
            }
            faces.push(Face { score, bbox: [(cx - w / 2.0) * scale, (cy - h / 2.0) * scale, w * scale, h * scale], kps: k });
        }
    }
    faces.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut keep: Vec<Face> = Vec::new();
    for f in faces {
        if keep.iter().all(|k| iou(&k.bbox, &f.bbox) < 0.3) {
            keep.push(f);
        }
    }
    keep
}

/// Tạo tensor đầu vào cho CLIP: cạnh ngắn về 224 (nội suy bicubic), cắt giữa 224×224,
/// chuẩn hoá `(giá trị/255 − mean) / std` cho từng kênh. Trả về tensor 1×3×224×224 (RGB).
pub fn clip_input(img: &RgbImage) -> Vec<f32> {
    let s = CLIP_SIZE as f32 / img.width().min(img.height()) as f32;
    let (w, h) = ((img.width() as f32 * s).round().max(CLIP_SIZE as f32) as u32, (img.height() as f32 * s).round().max(CLIP_SIZE as f32) as u32);
    let small = imageops::resize(img, w, h, imageops::FilterType::CatmullRom);
    let (ox, oy) = ((w - CLIP_SIZE) / 2, (h - CLIP_SIZE) / 2);
    let n = (CLIP_SIZE * CLIP_SIZE) as usize;
    let mut t = vec![0f32; 3 * n];
    for y in 0..CLIP_SIZE {
        for x in 0..CLIP_SIZE {
            let p = small.get_pixel(x + ox, y + oy);
            let i = (y * CLIP_SIZE + x) as usize;
            for c in 0..3 {
                t[c * n + i] = (p[c] as f32 / 255.0 - CLIP_MEAN[c]) / CLIP_STD[c];
            }
        }
    }
    t
}

/// Chuẩn hoá vector về độ dài 1, để tích vô hướng của hai vector chính là cosine.
pub fn l2norm(v: &[f32]) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-12);
    v.iter().map(|x| x / n).collect()
}
