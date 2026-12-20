//! Điểm chất lượng của một ảnh (05 §4.3).
//!
//! Mọi thành phần đưa về 0..1 (1 = tốt) rồi lấy trung bình có trọng số. Thành phần không đo được
//! (mắt ở ảnh lẻ hoặc không khớp được mặt trong burst, góc mặt khi ảnh không có mặt) bị **bỏ khỏi
//! trung bình** thay vì tính là 0 hay 1, nên ảnh có mặt và không mặt vẫn cùng thang điểm.
//!
//! Điểm mắt cần ngữ cảnh burst (xem `eyes`), nên [`score`] chấm không có mắt; `cull` chấm lại
//! bằng `score_with_eyes` cho ảnh trong burst.

use crate::PhotoSignals;
use pa_ai::Face;
use serde::{Deserialize, Serialize};

/// Trọng số: nét, mở mắt, không mờ chuyển động, phơi sáng, góc mặt.
const W_SHARP: f32 = 0.35;
const W_EYES: f32 = 0.30;
const W_MOTION: f32 = 0.15;
const W_EXPOSURE: f32 = 0.10;
const W_FRONTAL: f32 = 0.10;

/// Độ nét toàn ảnh ứng với 0 và 1 (thang log, theo phân bố ảnh thật).
const GLOBAL_RANGE: (f32, f32) = (15.0, 1000.0);
/// Độ nét trên mặt ứng với 0 và 1 (thang log).
const FACE_RANGE: (f32, f32) = (5.0, 500.0);
/// Mặt có độ tin cậy thấp hơn mức này bị bỏ qua khi chấm điểm.
const MIN_FACE_SCORE: f32 = 0.6;
/// Mặt nhỏ hơn tỉ lệ này so với mặt lớn nhất là khách ở nền.
const MIN_REL_AREA: f32 = 0.15;
/// Mặt có độ nét dưới tỉ lệ này so với mặt nét nhất là ngoài vùng lấy nét.
const IN_FOCUS_RATIO: f32 = 0.25;
/// Tổng tỉ lệ cháy + đen ứng với điểm phơi sáng 0.
const EXPOSURE_ZERO: f32 = 0.4;

/// Điểm của một ảnh, mọi trường 0..1 (1 = tốt).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityScore {
    /// Điểm tổng có trọng số.
    pub overall: f32,
    /// Độ nét: trên mặt chủ thể nếu có mặt, nếu không thì toàn ảnh.
    pub sharpness: f32,
    /// Độ nét lấy từ khuôn mặt (`true`) hay toàn ảnh.
    pub sharpness_from_face: bool,
    /// Mở mắt so với chính người đó ở các tấm khác cùng burst; `None` với ảnh lẻ hoặc khi không
    /// khớp được mặt.
    pub eyes_open: Option<f32>,
    /// Không mờ chuyển động.
    pub steadiness: f32,
    /// Phơi sáng không mất chi tiết.
    pub exposure: f32,
    /// Mặt nhìn thẳng; `None` khi không có mặt.
    pub frontalness: Option<f32>,
}

/// Chấm điểm một ảnh, không xét mắt (cần ngữ cảnh burst). Hàm thuần, vài chục ns.
pub fn score(p: &PhotoSignals) -> QualityScore {
    score_with_eyes(p, None)
}

/// Chấm điểm một ảnh với điểm mở mắt `eyes_open` (0..1) đã tính trong burst.
pub(crate) fn score_with_eyes(p: &PhotoSignals, eyes_open: Option<f32>) -> QualityScore {
    let subjects = subject_faces(&p.faces);
    let best_face = subjects.first().and_then(|f| f.sharpness);
    let sharpness = match best_face {
        Some(s) => log_norm(s, FACE_RANGE),
        None => log_norm(p.quality.sharpness, GLOBAL_RANGE),
    };
    let frontalness = {
        let area: f32 = subjects.iter().map(|f| f.area()).sum();
        (area > 0.0).then(|| {
            subjects
                .iter()
                .map(|f| f.area() * frontalness(f, p.aspect))
                .sum::<f32>()
                / area
        })
    };
    let steadiness = 1.0 - p.quality.motion_blur.clamp(0.0, 1.0);
    let exposure = 1.0 - ((p.quality.highlight_clip + p.quality.shadow_clip) / EXPOSURE_ZERO).clamp(0.0, 1.0);
    let parts = [
        (W_SHARP, Some(sharpness)),
        (W_EYES, eyes_open),
        (W_MOTION, Some(steadiness)),
        (W_EXPOSURE, Some(exposure)),
        (W_FRONTAL, frontalness),
    ];
    let (sum, weight) = parts
        .iter()
        .filter_map(|(w, v)| v.map(|v| (w * v, *w)))
        .fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
    QualityScore {
        overall: sum / weight,
        sharpness,
        sharpness_from_face: best_face.is_some(),
        eyes_open,
        steadiness,
        exposure,
        frontalness,
    }
}

/// Các mặt chủ thể, nét nhất trước: đủ tin cậy, không quá nhỏ so với mặt lớn nhất, và nằm trong
/// vùng lấy nét.
///
/// Không dùng thẳng mặt lớn nhất: trong ảnh sự kiện, mặt lớn nhất thường là đầu khách bị mờ ở
/// tiền cảnh, còn chủ thể nét ở phía sau.
pub(crate) fn subject_faces(faces: &[Face]) -> Vec<&Face> {
    let reliable = || {
        faces
            .iter()
            .filter(|f| f.score >= MIN_FACE_SCORE && f.sharpness.is_some())
    };
    let max_area = reliable().map(Face::area).fold(0.0, f32::max);
    let mut v: Vec<&Face> = reliable().filter(|f| f.area() >= MIN_REL_AREA * max_area).collect();
    let sharp = |f: &Face| f.sharpness.unwrap_or(0.0);
    v.sort_by(|a, b| sharp(b).total_cmp(&sharp(a)));
    if let Some(top) = v.first().map(|f| sharp(f)) {
        v.retain(|f| sharp(f) >= IN_FOCUS_RATIO * top);
    }
    v
}

/// Đưa `v` về 0..1 theo thang log giữa `lo` và `hi`.
fn log_norm(v: f32, (lo, hi): (f32, f32)) -> f32 {
    ((v.max(1e-3) / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0)
}

/// Độ nhìn thẳng của mặt: độ lệch của mũi khỏi trung điểm hai mắt, chiếu lên trục hai mắt.
/// 1 = mũi ở giữa; 0 = mũi tới ngang một mắt (nghiêng hẳn). `aspect` = rộng/cao của ảnh.
fn frontalness(f: &Face, aspect: f32) -> f32 {
    let p = |i: usize| (f.landmarks[2 * i] * aspect, f.landmarks[2 * i + 1]);
    let (r, l, nose) = (p(0), p(1), p(2));
    let (dx, dy) = (l.0 - r.0, l.1 - r.1);
    let len2 = dx * dx + dy * dy;
    if len2 < 1e-12 {
        return 0.0;
    }
    let along = ((nose.0 - r.0) * dx + (nose.1 - r.1) * dy) / len2;
    1.0 - ((along - 0.5).abs() * 2.0).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{face, photo};

    #[test]
    fn sharper_photo_scores_higher_and_range_is_unit() {
        let mut a = photo(1, None, 0.0);
        let mut last = -1.0;
        for s in [0.0, 20.0, 100.0, 500.0, 5000.0] {
            a.quality.sharpness = s;
            let q = score(&a);
            assert!(q.overall > last && (0.0..=1.0).contains(&q.overall), "{q:?}");
            last = q.overall;
        }
    }

    #[test]
    fn blurred_foreground_head_does_not_define_subject() {
        let mut p = photo(1, None, 0.0);
        p.faces = vec![face(0.3, 5.0), face(0.15, 400.0)];
        let q = score(&p);
        assert!(q.sharpness_from_face);
        assert!(q.sharpness > 0.9, "{q:?}");
        // Mặt rất nhỏ ở nền thì không thay được chủ thể.
        p.faces = vec![face(0.3, 50.0), face(0.03, 900.0)];
        assert!(score(&p).sharpness < 0.6);
    }

    #[test]
    fn missing_parts_are_left_out_of_the_average() {
        let mut p = photo(1, None, 0.0);
        p.quality.sharpness = 5000.0;
        p.quality.motion_blur = 0.0;
        assert!((score(&p).overall - 1.0).abs() < 1e-6);
        assert_eq!(score(&p).frontalness, None);
    }

    #[test]
    fn profile_face_is_less_frontal() {
        let front = face(0.2, 100.0);
        let mut side = front.clone();
        side.landmarks[4] = 0.475;
        assert!(frontalness(&front, 1.5) > 0.99);
        assert!(frontalness(&side, 1.5) < 0.2);
    }

    #[test]
    fn clipping_lowers_exposure() {
        let mut p = photo(1, None, 0.0);
        p.quality.highlight_clip = 0.2;
        assert!((score(&p).exposure - 0.5).abs() < 1e-6);
    }
}
