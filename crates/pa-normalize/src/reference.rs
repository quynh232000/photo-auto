//! **Màu da chuẩn** theo dự án: người dùng chỉ một ảnh có màu da ưng ý, cả job được cân cho giống nó.
//!
//! [`SkinLook`] mô tả da **đang hiện ra** ở một ảnh: sáng cỡ nào, và lệch ấm / hồng bao nhiêu so với màu
//! da chuẩn có sẵn. [`match_skin`] tìm [`NormalizeTarget`] sao cho da của cả job, tính theo trung vị, hiện
//! ra đúng như ảnh đó.
//!
//! So trung vị với ảnh mẫu, chứ không lấy thẳng số đo của ảnh mẫu làm mục tiêu, vì độ lệch so với màu da
//! có sẵn gồm cả nước da của người trong job lẫn gu của người chụp, và không tách được hai thứ từ một ảnh.
//! Phần nước da có mặt ở cả hai vế nên tự triệt tiêu.
//!
//! Giới hạn: chỉ nhìn mặt nổi bật nhất của ảnh. Ảnh mẫu của người trắng hơn hẳn mọi người khác thì cả job
//! sáng lên theo.

use crate::cues::{FULL_TRUST_SIZE, MIN_FACE_SIZE, from_chroma, score_trust};
use crate::light::LightSource;
use crate::stats::weighted_median;
use crate::target::{luminance, skin_reference};
use crate::{NormalizeTarget, Normalizer, PhotoInput};
use pa_color::{mul_vec, wb_exposure_matrix};

/// Mired của điểm trắng recipe (6500 K): da đúng màu chuẩn ứng với nguồn sáng này.
const NEUTRAL_MIRED: f32 = 1e6 / 6500.0;
/// Mặt có độ tin dưới mức này không dùng làm mẫu được.
const MIN_TRUST: f32 = 0.1;
/// Số lượt cân thử rồi bù phần lệch. Quan hệ gần tuyến tính nên lượt đầu đã gần đúng.
const ROUNDS: usize = 4;

/// Da của mặt nổi bật nhất trong một ảnh, như khi hiện ra với một mức cân cho trước (chưa kể preset, đường
/// cong và LUT, vốn áp chung cho mọi ảnh).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinLook {
    /// L* của da, cùng nghĩa với [`NormalizeTarget::skin_lightness`].
    pub lightness: f32,
    /// Ấm hơn (dương) màu da có sẵn bao nhiêu mired.
    pub warmth: f32,
    /// Hồng hơn (dương) màu da có sẵn bao nhiêu, đơn vị tint.
    pub tint: f32,
}

impl SkinLook {
    /// Đo da của `photo` khi hiện ra với tổng phơi sáng `ev` (EV, **gồm cả** nền phơi sáng) và cân bằng trắng
    /// `(temp, tint)` của recipe. `None` khi ảnh không có khuôn mặt đủ lớn và rõ.
    pub fn of(photo: &PhotoInput, ev: f32, temp: f32, tint: f32) -> Option<Self> {
        Self::weighted(photo, ev, temp, tint).map(|(look, _)| look)
    }

    /// Như [`Self::of`], kèm độ tin 0..1 của khuôn mặt.
    fn weighted(photo: &PhotoInput, ev: f32, temp: f32, tint: f32) -> Option<(Self, f32)> {
        let face = photo
            .skin
            .iter()
            .filter(|s| s.size >= MIN_FACE_SIZE && s.luminance > 0.0)
            .max_by(|a, b| (a.size * a.score).total_cmp(&(b.size * b.score)))?;
        let trust = score_trust(face.score) * (face.size / FULL_TRUST_SIZE).min(1.0);
        if trust < MIN_TRUST {
            return None;
        }
        let color = from_chroma(face.chroma);
        let shown = mul_vec(&wb_exposure_matrix(temp, tint, 0.0), color);
        let skin = face.luminance * luminance(shown) / luminance(color);
        let reference = skin_reference();
        let cast = LightSource::from_gray(std::array::from_fn(|i| shown[i] / reference[i]))?;
        let look = Self {
            lightness: lightness_at(skin, ev),
            warmth: cast.mired - NEUTRAL_MIRED,
            // Nguồn sáng tint dương là ngả lục, còn `look` tính theo chiều hồng.
            tint: -cast.tint,
        };
        let valid = skin > 0.0 && look.warmth.is_finite() && look.tint.is_finite();
        valid.then_some((look, trust))
    }
}

/// L* của da có luminance `skin` khi tổng phơi sáng là `ev`: phép ngược của `exposure_for_skin`.
fn lightness_at(skin: f32, ev: f32) -> f32 {
    let (mut low, mut high) = (40.0f32, 85.0f32);
    for _ in 0..16 {
        let middle = (low + high) / 2.0;
        let target = NormalizeTarget {
            skin_lightness: middle,
            ..NormalizeTarget::default()
        };
        if target.exposure_for_skin(skin) < ev {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low + high) / 2.0
}

/// Trung vị của da ở mọi ảnh trong `scenes` khi cân theo `target`. `None` khi không ảnh nào có mặt đủ rõ.
fn job_look(photos: &[PhotoInput], scenes: &[Vec<usize>], target: NormalizeTarget) -> Option<SkinLook> {
    let normalizer = Normalizer::new(photos, target);
    let looks: Vec<(SkinLook, f32)> = scenes
        .iter()
        .filter_map(|members| Some((members, normalizer.solve(members)?)))
        .flat_map(|(members, solution)| {
            let looks = members.iter().zip(solution.photos).filter_map(|(&i, a)| {
                let p = &photos[i];
                SkinLook::weighted(p, a.ev + p.baseline_ev, a.temp, a.tint)
            });
            looks.collect::<Vec<_>>()
        })
        .collect();
    let middle = |f: fn(&SkinLook) -> f32| weighted_median(looks.iter().map(|(l, w)| (f(l), *w)));
    Some(SkinLook {
        lightness: middle(|l| l.lightness)?,
        warmth: middle(|l| l.warmth)?,
        tint: middle(|l| l.tint)?,
    })
}

/// Mục tiêu để da của các cảnh `scenes` (vị trí trong `photos`) hiện ra như `look`, tính theo trung vị.
/// Kết quả đã kẹp ([`NormalizeTarget::clamped`]); cờ đi kèm là `true` khi ảnh mẫu nằm ngoài dải đó, tức là
/// các cảnh chỉ tới gần chứ không bằng hẳn.
///
/// `None` khi không ảnh nào trong `scenes` có mặt đủ rõ để so. Tốn khoảng năm lần giải cả job (~50 ms cho
/// 350 ảnh): gọi ngoài luồng async.
///
/// # Panics
/// Khi `scenes` có chỉ số ngoài `photos`.
pub fn match_skin(photos: &[PhotoInput], scenes: &[Vec<usize>], look: SkinLook) -> Option<(NormalizeTarget, bool)> {
    let mut wanted = NormalizeTarget::default();
    for _ in 0..ROUNDS {
        let now = job_look(photos, scenes, wanted.clamped())?;
        // Tính từ giá trị đã kẹp: mục tiêu ngoài tầm với không bị cộng dồn thêm sau mỗi lượt.
        let from = wanted.clamped();
        wanted = NormalizeTarget {
            skin_lightness: from.skin_lightness + look.lightness - now.lightness,
            warmth: from.warmth + look.warmth - now.warmth,
            tint: from.tint + look.tint - now.tint,
        };
    }
    let target = wanted.clamped();
    let off = |a: f32, b: f32| (a - b).abs() > 0.5;
    let clamped = off(target.skin_lightness, wanted.skin_lightness)
        || off(target.warmth, wanted.warmth)
        || off(target.tint, wanted.tint);
    Some((target, clamped))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{photo, skin_under};

    /// Hai cảnh khác ánh sáng, da của mọi người lệch màu da có sẵn một chút như ở job thật.
    fn job() -> (Vec<PhotoInput>, Vec<Vec<usize>>) {
        let photos = (0..12)
            .map(|i| {
                let (mired, skin) = if i < 6 { (185.0, 0.25) } else { (290.0, 0.09) };
                let light = LightSource { mired, tint: 2.0 };
                let mut p = photo(i, i * 5 + if i < 6 { 0 } else { 3600 }, light, skin);
                let mut face = skin_under(light, &p, skin, 0.15);
                face.chroma = [face.chroma[0] + 0.03, face.chroma[1] - 0.04];
                p.skin = vec![face];
                p
            })
            .collect();
        (photos, vec![(0..6).collect(), (6..12).collect()])
    }

    fn balanced(photos: &[PhotoInput], scene: &[usize], target: NormalizeTarget) -> SkinLook {
        let a = Normalizer::new(photos, target).solve(scene).expect("có ảnh").photos[0];
        let p = &photos[scene[0]];
        SkinLook::of(p, a.ev + p.baseline_ev, a.temp, a.tint).expect("có mặt")
    }

    /// Dấu của ba mục tiêu: tăng cái nào thì da hiện ra sáng, ấm, hồng hơn đúng chừng đó.
    #[test]
    fn target_moves_the_skin_by_its_own_amount() {
        let (photos, scenes) = job();
        let before = balanced(&photos, &scenes[0], NormalizeTarget::default());
        let target = NormalizeTarget {
            skin_lightness: 72.0,
            warmth: 12.0,
            tint: 6.0,
        };
        let after = balanced(&photos, &scenes[0], target);
        assert!(
            (after.lightness - before.lightness - 5.0).abs() < 0.6,
            "{before:?} {after:?}"
        );
        assert!(
            (after.warmth - before.warmth - 12.0).abs() < 3.0,
            "{before:?} {after:?}"
        );
        assert!((after.tint - before.tint - 6.0).abs() < 2.0, "{before:?} {after:?}");
    }

    /// `tint` dương làm ảnh hồng lên thật (bớt lục), không chỉ là con số.
    #[test]
    fn positive_tint_is_magenta() {
        let (photos, scenes) = job();
        let green_share = |tint: f32| {
            let target = NormalizeTarget {
                tint,
                ..NormalizeTarget::default()
            };
            let a = Normalizer::new(&photos, target)
                .solve(&scenes[0])
                .expect("có ảnh")
                .photos[0];
            let c = mul_vec(
                &wb_exposure_matrix(a.temp, a.tint, 0.0),
                from_chroma(photos[0].skin[0].chroma),
            );
            c[1] / (c[0] + c[2])
        };
        assert!(green_share(10.0) < green_share(0.0) - 0.005);
    }

    /// Với mục tiêu tìm được, da của cả job (trung vị) hiện ra đúng như ảnh mẫu.
    #[test]
    fn the_job_ends_up_looking_like_the_reference() {
        let (photos, scenes) = job();
        for target in [
            NormalizeTarget::default(),
            NormalizeTarget {
                skin_lightness: 73.0,
                warmth: 14.0,
                tint: -5.0,
            },
            NormalizeTarget {
                skin_lightness: 60.0,
                warmth: -10.0,
                tint: 7.0,
            },
        ] {
            let look = balanced(&photos, &scenes[0], target);
            let (found, clamped) = match_skin(&photos, &scenes, look).expect("có mặt");
            assert!(!clamped);
            let job = job_look(&photos, &scenes, found).expect("có mặt");
            assert!((job.lightness - look.lightness).abs() < 0.3, "{job:?} {look:?}");
            assert!((job.warmth - look.warmth).abs() < 0.3, "{job:?} {look:?}");
            assert!((job.tint - look.tint).abs() < 0.3, "{job:?} {look:?}");
        }
    }

    #[test]
    fn extreme_reference_is_clamped() {
        let (photos, scenes) = job();
        let look = SkinLook {
            lightness: 84.0,
            warmth: 120.0,
            tint: 0.0,
        };
        let (found, clamped) = match_skin(&photos, &scenes, look).expect("có mặt");
        assert!(clamped);
        assert_eq!((found.skin_lightness, found.warmth), (78.0, 30.0));
    }

    #[test]
    fn needs_a_clear_face() {
        let (mut photos, scenes) = job();
        photos[0].skin[0].score = 0.5;
        assert_eq!(SkinLook::of(&photos[0], 1.0, 6500.0, 0.0), None);
        for p in &mut photos {
            p.skin.clear();
        }
        let look = SkinLook {
            lightness: 67.0,
            warmth: 0.0,
            tint: 0.0,
        };
        assert_eq!(match_skin(&photos, &scenes, look), None);
    }
}
