//! Đề xuất Pick/Reject (05 §4.3; 02-domain W2 bước 3–4).

use crate::eyes::burst_eyes_open;
use crate::score::score_with_eyes;
use crate::{CullingPolicy, PhotoSignals, QualityScore, group_bursts, score};
use serde::{Deserialize, Serialize};

/// Đề xuất cho một ảnh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Suggestion {
    /// Không đề xuất, người dùng tự xem.
    None,
    /// Nên giữ.
    Pick,
    /// Nên loại.
    Reject,
}

/// Lý do của đề xuất, để UI giải thích cho người dùng.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Điểm cao nhất trong nhóm chụp liên tiếp.
    BestInBurst,
    /// Trong nhóm có ảnh khác tốt hơn.
    BetterInBurst,
    /// Có người nhắm/chớp mắt so với chính họ ở các tấm khác cùng nhóm.
    EyesClosed,
    /// Ảnh lẻ đạt ngưỡng chất lượng.
    GoodSingle,
    /// Điểm dưới ngưỡng Pick.
    LowScore,
    /// Cả ảnh mờ nặng.
    Blurry,
    /// Phần lớn ảnh cháy sáng.
    Overexposed,
    /// Phần lớn ảnh tối đen.
    Underexposed,
}

/// Kết luận cho một ảnh.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    /// [`PhotoSignals::id`].
    pub id: i64,
    /// Chỉ số vào [`CullingResult::bursts`]; `None` = ảnh lẻ.
    pub burst: Option<usize>,
    /// Điểm chất lượng.
    pub score: QualityScore,
    /// Đề xuất.
    pub suggestion: Suggestion,
    /// Lý do (ít nhất một).
    pub reasons: Vec<Reason>,
}

/// Một nhóm ảnh chụp liên tiếp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Burst {
    /// Id các ảnh theo thứ tự chụp (từ 2 ảnh).
    pub members: Vec<i64>,
    /// Id ảnh có điểm tổng cao nhất; bằng điểm thì lấy ảnh chụp trước.
    pub best: i64,
}

/// Kết quả culling cả tập ảnh.
#[derive(Debug, Clone, PartialEq)]
pub struct CullingResult {
    /// Kết luận từng ảnh, cùng thứ tự đầu vào.
    pub photos: Vec<Verdict>,
    /// Các nhóm burst.
    pub bursts: Vec<Burst>,
}

/// Gom nhóm, chấm điểm và đề xuất giữ/loại cho cả tập ảnh. Tất định.
///
/// - Ảnh hỏng rõ (mờ nặng mà không có mặt nào nét, hoặc cháy/đen phần lớn diện tích) → `Reject`.
/// - Mỗi burst có **tối đa một** `Pick`: ảnh điểm cao nhất không hỏng, nếu đạt ngưỡng.
/// - Ảnh lẻ đạt ngưỡng → `Pick`. Còn lại không đề xuất.
/// - Mắt chỉ chấm trong burst (so với chính người đó ở tấm khác) và chỉ ảnh hưởng việc chọn ảnh
///   tốt nhất; **không bao giờ** tự loại ảnh vì mắt (xem module `eyes`).
pub fn cull(photos: &[PhotoSignals], policy: &CullingPolicy) -> CullingResult {
    let groups = group_bursts(photos, policy);
    let mut out: Vec<Verdict> = photos
        .iter()
        .map(|p| {
            let score = score(p);
            let reasons = defects(p, &score, policy);
            let suggestion = if !reasons.is_empty() {
                Suggestion::Reject
            } else if score.overall >= policy.pick_single() {
                Suggestion::Pick
            } else {
                Suggestion::None
            };
            let reasons = match suggestion {
                Suggestion::Reject => reasons,
                Suggestion::Pick => vec![Reason::GoodSingle],
                Suggestion::None => vec![Reason::LowScore],
            };
            Verdict {
                id: p.id,
                burst: None,
                score,
                suggestion,
                reasons,
            }
        })
        .collect();

    let mut bursts = Vec::with_capacity(groups.len());
    for (b, group) in groups.iter().enumerate() {
        let members: Vec<&PhotoSignals> = group.iter().map(|&i| &photos[i]).collect();
        for (&i, open) in group.iter().zip(burst_eyes_open(&members)) {
            if open.is_some() {
                out[i].score = score_with_eyes(&photos[i], open);
            }
        }
        // Ưu tiên ảnh không hỏng, rồi điểm cao, rồi chụp trước.
        let rank = |i: usize| (out[i].suggestion != Suggestion::Reject, out[i].score.overall);
        let best = group
            .iter()
            .copied()
            .reduce(|a, b| {
                let (ra, rb) = (rank(a), rank(b));
                if rb.0.cmp(&ra.0).then(rb.1.total_cmp(&ra.1)).is_gt() {
                    b
                } else {
                    a
                }
            })
            .unwrap_or(group[0]);
        for &i in group {
            let v = &mut out[i];
            v.burst = Some(b);
            if v.suggestion == Suggestion::Reject {
                continue;
            }
            (v.suggestion, v.reasons) = if i != best {
                let mut r = vec![Reason::BetterInBurst];
                if v.score.eyes_open.is_some_and(|e| e < EYES_CLOSED_REASON) {
                    r.push(Reason::EyesClosed);
                }
                (Suggestion::None, r)
            } else if v.score.overall >= policy.pick_burst() {
                (Suggestion::Pick, vec![Reason::BestInBurst])
            } else {
                (Suggestion::None, vec![Reason::BestInBurst, Reason::LowScore])
            };
        }
        bursts.push(Burst {
            members: group.iter().map(|&i| photos[i].id).collect(),
            best: photos[best].id,
        });
    }
    CullingResult { photos: out, bursts }
}

/// Điểm mở mắt dưới mức này thì nêu [`Reason::EyesClosed`] cho ảnh không được chọn.
const EYES_CLOSED_REASON: f32 = 0.5;

/// Các lỗi chắc chắn khiến ảnh bị đề xuất loại (rỗng = không lỗi).
fn defects(p: &PhotoSignals, s: &QualityScore, policy: &CullingPolicy) -> Vec<Reason> {
    let mut r = Vec::new();
    // Nền mờ chiếm hết ảnh nhưng mặt vẫn nét là chân dung xoá phông, không phải ảnh mờ.
    let sharp_face = s.sharpness_from_face && s.sharpness > 0.3;
    if p.quality.sharpness < policy.reject_sharpness() && !sharp_face {
        r.push(Reason::Blurry);
    }
    if p.quality.highlight_clip >= policy.reject_clip() {
        r.push(Reason::Overexposed);
    }
    if p.quality.shadow_clip >= policy.reject_clip() {
        r.push(Reason::Underexposed);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{face, photo};

    fn suggestions(p: &[PhotoSignals], strictness: f32) -> Vec<Suggestion> {
        cull(p, &CullingPolicy::new(strictness))
            .photos
            .iter()
            .map(|v| v.suggestion)
            .collect()
    }

    #[test]
    fn one_pick_per_burst_and_it_is_the_sharpest() {
        let mut p: Vec<_> = (0..4).map(|i| photo(i, Some(100), 0.0)).collect();
        p[2].quality.sharpness = 900.0;
        p.push(photo(9, Some(500), 0.0));
        let r = cull(&p, &CullingPolicy::default());
        assert_eq!(
            r.bursts,
            [Burst {
                members: vec![0, 1, 2, 3],
                best: 2
            }]
        );
        use Suggestion::{None, Pick};
        assert_eq!(
            r.photos.iter().map(|v| v.suggestion).collect::<Vec<_>>(),
            [None, None, Pick, None, Pick]
        );
        assert_eq!(r.photos[0].reasons, [Reason::BetterInBurst]);
        assert_eq!(r.photos[4].reasons, [Reason::GoodSingle]);
        assert_eq!(r.photos[4].burst, Option::None);
    }

    #[test]
    fn equal_scores_prefer_the_earlier_photo() {
        let p: Vec<_> = (0..3).map(|i| photo(i, Some(100), 0.0)).collect();
        assert_eq!(cull(&p, &CullingPolicy::default()).bursts[0].best, 0);
    }

    #[test]
    fn broken_photos_are_rejected_with_reason() {
        let mut p: Vec<_> = (0..4).map(|i| photo(i, Some(i * 100), 0.0)).collect();
        p[0].quality.sharpness = 5.0;
        p[1].quality.highlight_clip = 0.7;
        p[2].quality.shadow_clip = 0.9;
        p[3].quality.sharpness = 5.0;
        p[3].faces = vec![face(0.3, 300.0)];
        let r = cull(&p, &CullingPolicy::default());
        assert_eq!(r.photos[0].reasons, [Reason::Blurry]);
        assert_eq!(r.photos[1].reasons, [Reason::Overexposed]);
        assert_eq!(r.photos[2].reasons, [Reason::Underexposed]);
        assert_ne!(r.photos[3].suggestion, Suggestion::Reject, "chân dung xoá phông");
    }

    #[test]
    fn broken_photo_is_never_best_unless_all_are_broken() {
        let mut p: Vec<_> = (0..2).map(|i| photo(i, Some(100), 0.0)).collect();
        p[0].quality.shadow_clip = 0.9;
        p[1].quality.sharpness = 30.0;
        let r = cull(&p, &CullingPolicy::default());
        assert_eq!(r.bursts[0].best, 1);
        assert_eq!(r.photos[0].suggestion, Suggestion::Reject);
        p[1].quality.shadow_clip = 0.9;
        assert_eq!(suggestions(&p, 0.5), [Suggestion::Reject; 2]);
    }

    #[test]
    fn strictness_only_shrinks_picks_and_grows_rejects() {
        let p: Vec<_> = (0..60)
            .map(|i| {
                let mut q = photo(i, Some(i * 100), 0.0);
                q.quality.sharpness = 1.2f32.powi(i as i32);
                q.quality.motion_blur = 0.6;
                q
            })
            .collect();
        let count = |s: f32, k: Suggestion| suggestions(&p, s).iter().filter(|x| **x == k).count();
        let steps = [0.0, 0.25, 0.5, 0.75, 1.0];
        for w in steps.windows(2) {
            assert!(count(w[1], Suggestion::Pick) <= count(w[0], Suggestion::Pick));
            assert!(count(w[1], Suggestion::Reject) >= count(w[0], Suggestion::Reject));
        }
        assert!(count(1.0, Suggestion::Pick) < count(0.0, Suggestion::Pick));
        assert_eq!(CullingPolicy::new(f32::NAN), CullingPolicy::default());
        assert_eq!(CullingPolicy::new(7.0).strictness(), 1.0);
    }

    #[test]
    fn blinking_frame_loses_the_burst() {
        use pa_ai::Eyes;
        let eyes = |blink: f32| Eyes {
            presence: 1.0,
            blink: [blink; 2],
            look_down: [0.0; 2],
            squint: [0.0; 2],
            smile: 0.0,
            cheek_squint: 0.0,
            roll: 0.0,
        };
        let mut p: Vec<_> = (0..3).map(|i| photo(i, Some(100), 0.0)).collect();
        for (q, (blink, sharp)) in p.iter_mut().zip([(0.1, 200.0), (0.9, 400.0), (0.15, 150.0)]) {
            let mut f = face(0.2, sharp);
            f.eyes = Some(eyes(blink));
            q.faces = vec![f];
        }
        let r = cull(&p, &CullingPolicy::default());
        assert_eq!(r.bursts[0].best, 0, "tấm nét nhất nhưng chớp mắt không được chọn");
        assert_eq!(r.photos[1].reasons, [Reason::BetterInBurst, Reason::EyesClosed]);
        assert_ne!(r.photos[1].suggestion, Suggestion::Reject);
        assert_eq!(r.photos[1].score.eyes_open, Some(0.0));
        // Ảnh lẻ không có điểm mắt.
        assert_eq!(score(&p[1]).eyes_open, None);
    }

    #[test]
    fn empty_input() {
        assert!(cull(&[], &CullingPolicy::default()).photos.is_empty());
    }
}
