//! Từ số đo của một ảnh ra **bằng chứng** về nguồn sáng và về lượng sáng cần bù.
//!
//! Hai nguồn bằng chứng về màu ánh sáng: da (so với màu da chuẩn) và màu xám của khung hình. Mỗi bằng
//! chứng có trọng số 0..1; bằng chứng khó tin (tint xa quỹ tích Planck, nhiệt độ vô lý, mặt nhỏ, khung
//! không có gì trung tính) tự mất tiếng nói thay vì bị loại bằng một ngưỡng cứng. Nhờ vậy ảnh chân
//! dung treo tường hay gáy người bị nhận nhầm là mặt không kéo lệch cả cảnh.

use crate::PhotoInput;
use crate::light::{LightSource, WhiteFrame};
use crate::measure::SkinSample;
use crate::stats::{median, weighted_median};
use crate::target::{NormalizeTarget, skin_reference};
use pa_color::film_exposure_for;

/// Độ lệch chuẩn (đơn vị tint) của ánh sáng thường gặp quanh quỹ tích Planck.
const TINT_PRIOR_SIGMA: f32 = 14.0;
/// Khoảng nhiệt độ hợp lý của nguồn sáng thật (Kelvin).
const KELVIN_RANGE: (f32, f32) = (2000.0, 12_000.0);
/// Mặt rộng từ mức này (so với cạnh dài) trở lên được tin hoàn toàn: 40 px trên ảnh đo 512 px.
pub(crate) const FULL_TRUST_SIZE: f32 = 40.0 / 512.0;
/// Mặt nhỏ hơn mức này (8 px trên ảnh đo 512 px) không đủ điểm da.
pub(crate) const MIN_FACE_SIZE: f32 = 8.0 / 512.0;
/// Khung hình thật có màu trung bình hơi ấm (da, gỗ, ánh nắng): độ lệch `[ln(R/G), ln(B/G)]` của
/// màu xám tìm được so với xám thật.
const GRAY_BIAS: [f32; 2] = [0.03, -0.12];
/// Phần khung hình phải ủng hộ màu xám để tin hoàn toàn.
const FULL_GRAY_SHARE: f32 = 0.4;

/// EV cần bù suy từ độ sáng giữa khung tăng chậm hơn chính độ tối của khung: khung tối thường là chủ
/// ý (tiệc tối, nền đen). Độ dốc đo trên 319 ảnh có mặt của một job cưới.
const CENTER_SLOPE: f32 = 0.68;
/// Cần ít nhất chừng này ảnh có mặt để ảnh không có mặt học mức sáng từ chúng; ít hơn thì lấy mức sáng của
/// JPEG mà máy tự dựng.
const MIN_CALIBRATION_PHOTOS: usize = 5;
/// Ảnh không có mặt: không nâng thêm khi 1% sáng nhất đã tới mức hiển thị tuyến tính này (L* 92). Chỉ chặn phần
/// nâng quá ảnh máy tự dựng, không bao giờ kéo ảnh tối hơn mức đó: cửa sổ đã cháy thì có hạ sáng cũng không lấy
/// lại được gì, chỉ làm cả căn phòng tối đi.
const HIGHLIGHT_CEILING: f32 = 0.8125;
/// Độ tin của EV đoán từ độ sáng khung hình.
const CENTER_CONFIDENCE: f32 = 0.15;

/// Nguồn sáng suy từ da của một khuôn mặt.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FaceCue {
    pub light: LightSource,
    /// Trọng số 0..1.
    pub weight: f32,
}

/// Bằng chứng của một ảnh.
#[derive(Debug, Clone)]
pub(crate) struct Cues {
    pub frame: WhiteFrame,
    /// Nguồn sáng mà WB lúc chụp giả định.
    pub shot: LightSource,
    /// Nguồn sáng suy từ màu xám của khung hình.
    pub gray: LightSource,
    pub gray_weight: f32,
    /// Các khuôn mặt có trọng số đáng kể.
    pub faces: Vec<FaceCue>,
    /// Tổng EV để ảnh đạt mục tiêu sáng, gồm cả nền phơi sáng của ảnh.
    pub need: f32,
    /// Độ tin của `need` (0..1).
    pub need_confidence: f32,
    /// `need` suy từ da (không phải từ độ sáng khung hình).
    pub from_faces: bool,
    /// Lượng sáng tới cảm biến theo thông số chụp (EV ở ISO 100); `None` khi thiếu EXIF.
    pub ev100: Option<f32>,
}

/// Trọng số của mặt có màu ánh sáng suy ra khó tin: nhỏ khi `light` xa mọi nguồn sáng thật.
fn plausibility(light: LightSource) -> f32 {
    let (low, high) = KELVIN_RANGE;
    if !(low..=high).contains(&light.kelvin()) {
        return 0.0;
    }
    (-(light.tint / TINT_PRIOR_SIGMA).powi(2) / 2.0).exp()
}

/// Trọng số theo điểm của bộ phát hiện mặt: dưới 0,55 là 0, từ 0,8 là 1.
pub(crate) fn score_trust(score: f32) -> f32 {
    ((score - 0.55) / 0.25).clamp(0.0, 1.0)
}

/// Màu Rec.2020 (G = 1) từ `[ln(R/G), ln(B/G)]`.
pub(crate) fn from_chroma(chroma: [f32; 2]) -> [f32; 3] {
    [chroma[0].exp(), 1.0, chroma[1].exp()]
}

/// Kết quả từ da của một ảnh, trước khi biết hiệu chỉnh của cả job.
struct FaceNeed {
    need: f32,
    confidence: f32,
}

/// Tổng EV để da đạt độ sáng của `target`. Mặt lớn quyết định; mặt có màu khó tin vẫn được tính một phần,
/// vì đèn sân khấu màu gắt làm hỏng màu da chứ không làm hỏng độ sáng.
fn face_need(skin: &[SkinSample], lights: &[(f32, Option<LightSource>)], target: &NormalizeTarget) -> Option<FaceNeed> {
    let mut best = 0.0f32;
    let mut items = Vec::new();
    for (s, (trust, _)) in skin.iter().zip(lights) {
        if s.size < MIN_FACE_SIZE || s.luminance <= 0.0 {
            continue;
        }
        let trust = score_trust(s.score) * (0.15 + 0.85 * trust);
        items.push((target.exposure_for_skin(s.luminance), s.size * s.size * trust));
        best = best.max((s.size / FULL_TRUST_SIZE).min(1.0) * trust);
    }
    Some(FaceNeed {
        need: weighted_median(items)?,
        confidence: 0.1 + 0.9 * best,
    })
}

/// EV thô suy từ độ sáng giữa khung, chưa cộng hiệu chỉnh của job.
fn center_need(center: f32) -> f32 {
    CENTER_SLOPE * (0.18 / center.max(1e-5)).log2()
}

/// Dựng bằng chứng cho mọi ảnh của job. Ảnh có mặt được dùng để hiệu chỉnh cách đoán cho ảnh không
/// có mặt, nên phải đưa vào **cả job** một lần.
pub(crate) fn gather(photos: &[PhotoInput], target: &NormalizeTarget) -> Vec<Cues> {
    let skin_white = {
        let s = skin_reference();
        s.map(|v| v / s[1])
    };
    let gray_white = from_chroma(GRAY_BIAS);
    let divide = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] / b[i]);
    let default_light = LightSource {
        mired: 1e6 / 5500.0,
        tint: 0.0,
    };

    let mut faces_need = Vec::with_capacity(photos.len());
    let mut out: Vec<Cues> = photos
        .iter()
        .map(|p| {
            let frame = p.color.white.frame();
            let shot = frame.shot_light().unwrap_or(default_light);
            let light = |chroma, white| LightSource::from_gray(divide(frame.to_common(from_chroma(chroma)), white));

            let gray = light(p.color.gray, gray_white);
            let gray_weight = gray.map_or(0.0, |g| {
                plausibility(g) * (p.color.gray_share / FULL_GRAY_SHARE).min(1.0)
            });

            let lights: Vec<(f32, Option<LightSource>)> = p
                .skin
                .iter()
                .map(|s| light(s.chroma, skin_white))
                .map(|l| (l.map_or(0.0, plausibility), l))
                .collect();
            let faces = p
                .skin
                .iter()
                .zip(&lights)
                .filter_map(|(s, &(trust, l))| {
                    let weight = trust * score_trust(s.score) * (s.size / FULL_TRUST_SIZE).min(1.0);
                    (weight > 0.02).then_some(FaceCue { light: l?, weight })
                })
                .collect();
            let need = face_need(&p.skin, &lights, target);
            let cues = Cues {
                frame,
                shot,
                gray: gray.unwrap_or(shot),
                gray_weight,
                faces,
                need: need.as_ref().map_or(0.0, |n| n.need),
                need_confidence: need.as_ref().map_or(CENTER_CONFIDENCE, |n| n.confidence),
                from_faces: need.is_some(),
                ev100: p.ev100.filter(|v| v.is_finite()),
            };
            faces_need.push(need);
            cues
        })
        .collect();

    // Mức của ảnh không có mặt: theo da của các ảnh có mặt trong job, hoặc theo độ sáng máy tự dựng.
    let from_faces: Vec<f32> = photos
        .iter()
        .zip(&faces_need)
        .filter_map(|(p, n)| {
            let n = n.as_ref().filter(|n| n.confidence >= 0.5)?;
            Some(n.need - center_need(p.color.center))
        })
        .collect();
    let offset = if from_faces.len() >= MIN_CALIBRATION_PHOTOS {
        median(from_faces)
    } else {
        median(
            photos
                .iter()
                .map(|p| p.baseline_ev - center_need(p.color.center))
                .collect(),
        )
    }
    .unwrap_or_default();
    for (p, cues) in photos.iter().zip(&mut out) {
        if !cues.from_faces {
            let ceiling = film_exposure_for(p.color.percentiles[6].max(1e-5), HIGHLIGHT_CEILING);
            cues.need = (center_need(p.color.center) + offset).min(ceiling.max(p.baseline_ev));
        }
    }
    out
}

impl Cues {
    /// Nguồn sáng của riêng ảnh này: trung bình có trọng số giữa da và màu xám. Dùng để chia cảnh.
    pub(crate) fn light(&self) -> LightSource {
        let total: f32 = self.faces.iter().map(|f| f.weight).sum();
        let gray_weight = 0.5 * self.gray_weight;
        let Some(skin) = self.skin_light() else {
            return self.gray;
        };
        let skin_weight = total.min(1.0);
        let mix = |a: f32, b: f32| (a * skin_weight + b * gray_weight) / (skin_weight + gray_weight);
        LightSource {
            mired: mix(skin.mired, self.gray.mired),
            tint: mix(skin.tint, self.gray.tint),
        }
    }

    /// Nguồn sáng theo da (trung vị có trọng số của các mặt); `None` khi không có mặt đáng tin.
    pub(crate) fn skin_light(&self) -> Option<LightSource> {
        Some(LightSource {
            mired: weighted_median(self.faces.iter().map(|f| (f.light.mired, f.weight)))?,
            tint: weighted_median(self.faces.iter().map(|f| (f.light.tint, f.weight)))?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{photo, skin_under};
    use pa_color::ToneMap;

    fn light(mired: f32, tint: f32) -> LightSource {
        LightSource { mired, tint }
    }

    /// Da và màu xám cùng chỉ ra đúng nguồn sáng của ảnh.
    #[test]
    fn skin_and_gray_find_the_light() {
        let actual = light(230.0, 4.0);
        let mut p = photo(1, 0, actual, 0.3);
        p.skin = vec![skin_under(actual, &p, 0.3, 0.2)];
        let c = &gather(&[p], &NormalizeTarget::default())[0];
        let skin = c.skin_light().expect("có mặt");
        // Quy đổi theo kênh Rec.2020 còn WB dùng Bradford: lệch nhau vài mired là bình thường.
        assert!(
            (skin.mired - actual.mired).abs() < 4.0 && (skin.tint - actual.tint).abs() < 4.0,
            "{skin:?}"
        );
        assert!(
            (c.gray.mired - actual.mired).abs() < 4.0 && (c.gray.tint - actual.tint).abs() < 4.0,
            "{:?}",
            c.gray
        );
        assert!(c.gray_weight > 0.8 && c.faces[0].weight > 0.8);
    }

    /// "Mặt" có màu không thể là da (tranh treo tường ngả hồng gắt) gần như mất trọng số màu, và chỉ
    /// ảnh hưởng yếu tới EV khi có mặt thật bên cạnh.
    #[test]
    fn implausible_faces_lose_their_vote() {
        let actual = light(200.0, 0.0);
        let mut p = photo(1, 0, actual, 0.3);
        let real = skin_under(actual, &p, 0.3, 0.12);
        let mut fake = skin_under(light(200.0, 45.0), &p, 0.05, 0.12);
        fake.score = 0.95;
        p.skin = vec![real, fake];
        let c = &gather(&[p], &NormalizeTarget::default())[0];
        assert_eq!(c.faces.len(), 1);
        let need = NormalizeTarget::default().exposure_for_skin(0.3);
        assert!((c.need - need).abs() < 1e-3, "{}", c.need);
    }

    /// Ảnh không có mặt học mức sáng từ các ảnh có mặt trong job.
    #[test]
    fn photos_without_faces_learn_from_the_job() {
        let actual = light(180.0, 0.0);
        let mut photos: Vec<_> = (0..6)
            .map(|i| {
                let mut p = photo(i, i * 5, actual, 0.09);
                p.skin = vec![skin_under(actual, &p, 0.12, 0.2)];
                p
            })
            .collect();
        photos.push(photo(9, 60, actual, 0.09));
        let cues = gather(&photos, &NormalizeTarget::default());
        assert!(!cues[6].from_faces);
        assert!(
            (cues[6].need - cues[0].need).abs() < 1e-3,
            "{} ≠ {}",
            cues[6].need,
            cues[0].need
        );

        // Không có mặt nào trong job: ảnh trung bình sáng như JPEG của máy, ảnh tối hơn được bù một phần.
        let mut faceless: Vec<_> = (0..3).map(|i| photo(i, i * 5, actual, 0.09)).collect();
        faceless[2].color.center = 0.045;
        for p in &mut faceless {
            p.baseline_ev = 1.6;
        }
        let cues = gather(&faceless, &NormalizeTarget::default());
        assert!((cues[0].need - 1.6).abs() < 1e-3, "{}", cues[0].need);
        assert!((cues[2].need - (1.6 + CENTER_SLOPE)).abs() < 1e-3, "{}", cues[2].need);
    }

    /// Cảnh tối có đèn sáng (tiệc đêm) không bị đẩy thành ban ngày: vùng sáng nhất dừng ở mức trần.
    #[test]
    fn low_key_frames_are_not_pushed_too_far() {
        let mut photos: Vec<_> = (0..3).map(|i| photo(i, i * 5, light(250.0, 0.0), 0.09)).collect();
        photos[2].color.center = 0.002;
        photos[2].color.percentiles[6] = 0.2;
        let c = &gather(&photos, &NormalizeTarget::default())[2];
        let shown = ToneMap::film(c.need, 0.0).eval(0.2 * c.need.exp2());
        assert!((shown - HIGHLIGHT_CEILING).abs() < 5e-3, "{shown}");
    }

    /// Phòng có cửa sổ cháy sáng giữ độ sáng của JPEG, không bị kéo tối để cứu vùng đã cháy.
    #[test]
    fn a_blown_window_does_not_darken_the_room() {
        let mut photos: Vec<_> = (0..3).map(|i| photo(i, i * 5, light(200.0, 0.0), 0.13)).collect();
        for p in &mut photos {
            p.color.percentiles[6] = 2.5;
        }
        for c in gather(&photos, &NormalizeTarget::default()) {
            assert!((c.need - photos[0].baseline_ev).abs() < 1e-3, "{}", c.need);
        }
    }
}
