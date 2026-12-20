//! Điểm mở mắt **trong một burst** (05 §4.3, bản `pa-culling@2`).
//!
//! Đo trên 349 ảnh cưới đã chọn và 13 ảnh nhắm mắt công khai (2026-12-20): hệ số `eyeBlink` của
//! Face Landmarker v2 cao (0,5–0,8) ở cả mắt nhắm lẫn mắt **nhìn xuống** (cô dâu cúi nhìn, kiểu
//! chụp có chủ ý) và **cười híp**; mắt nhắm còn có `eyeLookDown` cao y như nhìn xuống. Một ảnh đơn
//! lẻ vì vậy không đủ để kết luận "nhắm mắt", và loại ảnh theo ngưỡng tuyệt đối sẽ loại nhầm ảnh
//! đẹp.
//!
//! Cách làm: với mỗi mặt chủ thể của một ảnh trong burst, tìm **cùng người** ở các ảnh khác (vị
//! trí và cỡ khung gần nhau, vì burst chụp liên tiếp), lấy mức khép thấp nhất làm mốc. Mức khép
//! **vượt** mốc là chớp mắt. Sai lệch riêng của model ở một gương mặt (bị che, nghiêng) lặp lại ở
//! mọi tấm nên tự triệt tiêu. Ảnh lẻ không có điểm mắt.

use crate::PhotoSignals;
use crate::score::subject_faces;
use pa_ai::Face;

/// Mặt có `presence` thấp hơn mức này (nghiêng hẳn, quay lưng, mờ) thì bỏ qua hệ số mắt.
pub(crate) const MIN_PRESENCE: f32 = 0.5;
/// Mức khép vượt mốc dưới mức này coi như mắt bình thường (dao động giữa các tấm).
const EXCESS_OK: f32 = 0.15;
/// Mức khép vượt mốc từ mức này trở lên coi như nhắm hẳn (điểm mở mắt 0).
const EXCESS_CLOSED: f32 = 0.5;
/// Hai khung cùng người khi tâm lệch nhau không quá tỉ lệ này của cạnh khung.
const MATCH_DIST: f32 = 0.6;
/// … và tỉ lệ diện tích hai khung trong khoảng `[1/MATCH_AREA, MATCH_AREA]`.
const MATCH_AREA: f32 = 2.0;

/// Điểm mở mắt 0..1 của từng ảnh trong một burst, cùng thứ tự `members`.
///
/// `None` khi ảnh không có mặt chủ thể nào có hệ số mắt tin được và khớp được với ảnh khác
/// trong burst. Ảnh có nhiều mặt chủ thể lấy mặt **khép nhất** (một người chớp mắt cũng làm hỏng
/// ảnh nhóm). Hàm thuần, O(n²·mặt²) với n ≤ 30.
pub(crate) fn burst_eyes_open(members: &[&PhotoSignals]) -> Vec<Option<f32>> {
    let faces: Vec<Vec<&Face>> = members
        .iter()
        .map(|p| p.faces.iter().filter(|f| closure(f).is_some()).collect())
        .collect();
    members
        .iter()
        .enumerate()
        .map(|(i, p)| {
            subject_faces(&p.faces)
                .into_iter()
                .filter_map(|f| {
                    let own = closure(f)?;
                    let others: Vec<f32> = faces
                        .iter()
                        .enumerate()
                        .filter(|&(j, _)| j != i)
                        .filter_map(|(j, fs)| {
                            let aspect = members[j].aspect;
                            fs.iter()
                                .filter(|g| same_person(f, g, aspect))
                                .filter_map(|g| closure(g))
                                .reduce(f32::min)
                        })
                        .collect();
                    let base = others.into_iter().reduce(f32::min)?.min(own);
                    Some(own - base)
                })
                .reduce(f32::max)
                .map(|excess| 1.0 - ((excess - EXCESS_OK) / (EXCESS_CLOSED - EXCESS_OK)).clamp(0.0, 1.0))
        })
        .collect()
}

/// Mức khép mắt của một mặt (0..1), `None` khi chưa đo hoặc không tin được.
fn closure(f: &Face) -> Option<f32> {
    f.eyes.filter(|e| e.presence >= MIN_PRESENCE).map(|e| e.closure())
}

/// Hai khung (toạ độ chuẩn hoá, ảnh tỉ lệ `aspect` = rộng/cao) có phải cùng một người ở hai
/// tấm chụp liên tiếp không.
fn same_person(a: &Face, b: &Face, aspect: f32) -> bool {
    let (ra, rb) = (a.area(), b.area());
    if ra <= 0.0 || rb <= 0.0 || ra / rb > MATCH_AREA || rb / ra > MATCH_AREA {
        return false;
    }
    let c = |f: &Face| ((f.bbox[0] + f.bbox[2] * 0.5) * aspect, f.bbox[1] + f.bbox[3] * 0.5);
    let (ca, cb) = (c(a), c(b));
    let size = a.bbox[3].max(b.bbox[3]);
    (ca.0 - cb.0).hypot(ca.1 - cb.1) <= MATCH_DIST * size
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{face, photo};
    use pa_ai::Eyes;

    fn eyes(blink: f32) -> Eyes {
        Eyes {
            presence: 0.99,
            blink: [blink, blink],
            look_down: [0.0; 2],
            squint: [0.0; 2],
            smile: 0.0,
            cheek_squint: 0.0,
            roll: 0.0,
        }
    }

    fn with_blink(id: i64, blinks: &[f32]) -> PhotoSignals {
        let mut p = photo(id, Some(100), 0.0);
        p.faces = blinks
            .iter()
            .enumerate()
            .map(|(k, &b)| {
                let mut f = face(0.2, 100.0);
                f.bbox[0] = 0.1 + 0.4 * k as f32;
                f.eyes = Some(eyes(b));
                f
            })
            .collect();
        p
    }

    #[test]
    fn blink_is_relative_to_the_same_person() {
        // Cô dâu nhìn xuống cả 3 tấm (blink 0,7) → không phạt; tấm 2 chớp mắt (0,95 − 0,2).
        let a = [with_blink(0, &[0.7]), with_blink(1, &[0.7]), with_blink(2, &[0.72])];
        let r = burst_eyes_open(&a.iter().collect::<Vec<_>>());
        assert_eq!(r, [Some(1.0); 3]);
        let b = [with_blink(0, &[0.2]), with_blink(1, &[0.95]), with_blink(2, &[0.25])];
        let r = burst_eyes_open(&b.iter().collect::<Vec<_>>());
        assert_eq!(r[0], Some(1.0));
        assert_eq!(r[1], Some(0.0));
        assert_eq!(r[2], Some(1.0));
    }

    #[test]
    fn any_subject_blinking_lowers_a_group_photo() {
        let a = [with_blink(0, &[0.1, 0.1]), with_blink(1, &[0.1, 0.45])];
        let r = burst_eyes_open(&a.iter().collect::<Vec<_>>());
        assert_eq!(r[0], Some(1.0));
        let v = r[1].unwrap();
        // Vượt mốc 0,35 → 1 − (0,35 − 0,15) / 0,35 ≈ 0,43.
        assert!((v - 0.428_571).abs() < 1e-4, "{v}");
    }

    #[test]
    fn unmatched_or_unreliable_faces_give_none() {
        let mut moved = with_blink(1, &[0.9]);
        moved.faces[0].bbox[0] = 0.7;
        let a = [with_blink(0, &[0.1]), moved];
        assert_eq!(burst_eyes_open(&a.iter().collect::<Vec<_>>()), [None, None]);

        let mut hidden = with_blink(1, &[0.9]);
        hidden.faces[0].eyes.as_mut().unwrap().presence = 0.1;
        let a = [with_blink(0, &[0.1]), hidden];
        assert_eq!(burst_eyes_open(&a.iter().collect::<Vec<_>>()), [None, None]);
    }
}
