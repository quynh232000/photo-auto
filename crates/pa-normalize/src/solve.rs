//! Giải một cảnh: một nguồn sáng và một mức sáng chung, cộng phần chỉnh nhỏ của từng ảnh.
//!
//! - **Nguồn sáng của cảnh** = trung bình theo nghịch đảo phương sai của ba ước lượng độc lập: da,
//!   màu xám, và hiểu biết sẵn có (gần WB lúc chụp, tint không quá xa 0). Ước lượng nào ít bằng chứng
//!   thì phương sai lớn và ảnh hưởng ít; không có bằng chứng nào thì gần như giữ WB lúc chụp.
//! - **Mức sáng của cảnh** = trung vị có trọng số của lượng bù từng ảnh, tính sau khi trừ phần do
//!   người chụp đổi thông số.
//! - **Phần chỉnh của từng ảnh** lấy từ các ảnh **giống nó và chụp gần nó** chứ không chỉ từ chính
//!   nó, rồi mới kẹp trong biên độ nhỏ. Hai tấm gần như trùng nhau vì thế nhận gần cùng một giá trị;
//!   nếu chỉ kẹp từng ảnh riêng lẻ thì chúng vẫn nhấp nháy tới 1 EV.

use crate::cues::Cues;
use crate::light::LightSource;
use crate::stats::{median, weighted_median};
use crate::target::luminance;
use crate::{Issue, NormalizeTarget, PhotoAdjust, PhotoInput, SceneDetail, SceneSolution};
use pa_ai::cosine;
use pa_color::{NEUTRAL_TEMP_RANGE, mul_vec, wb_exposure_matrix};

/// Sai số của ước lượng theo da `(mired, tint)`: phần giảm khi có nhiều mặt, và phần chung (màu da
/// mỗi người mỗi khác, trang điểm) không giảm được.
const SKIN_SIGMA: [f32; 2] = [11.0, 12.0];
const SKIN_BIAS: [f32; 2] = [8.0, 6.0];
/// Quá số mặt này thì thêm mặt không làm ước lượng chắc hơn (thường là cùng vài người).
const MAX_FACE_EVIDENCE: f32 = 4.0;
/// Sai số của ước lượng theo màu xám khung hình.
const GRAY_SIGMA: [f32; 2] = [16.0, 13.0];
/// Độ tin vào WB lúc chụp `(mired, tint)`: máy đo màu tự động và người chụp thường không sai hơn.
const SHOT_SIGMA: [f32; 2] = [60.0, 12.0];
/// Đèn thật nằm gần quỹ tích Planck: tint quanh 0 với độ lệch chuẩn này.
const PLANCK_SIGMA: f32 = 14.0;

/// Ảnh cách nhau chừng này giây (độ lệch chuẩn) còn ảnh hưởng tới nhau.
const TIME_SIGMA_S: f32 = 25.0;
/// Ảnh có cosine embedding thấp hơn 1 chừng này thì ảnh hưởng giảm e lần.
const SIMILARITY_SCALE: f32 = 0.12;
/// Khoảng thời gian giả định giữa hai ảnh liền nhau khi thiếu giờ chụp (giây).
const ASSUMED_STEP_S: f32 = 5.0;
/// Tổng trọng số láng giềng cần có để tin hoàn toàn phần chỉnh riêng của ảnh.
const FULL_SUPPORT: f32 = 0.5;

/// Phần chỉnh riêng của từng ảnh so với cảnh (05 §5.2): hệ số co và biên độ kẹp. ±10 mired ứng với
/// khoảng ±300 K quanh 5500 K.
const EV_SHRINK: f32 = 0.7;
const EV_LIMIT: f32 = 0.5;
const LIGHT_SHRINK: f32 = 0.5;
const LIGHT_LIMIT: [f32; 2] = [10.0, 8.0];
/// Giá trị một ảnh lệch cảnh hơn mức này bị cắt trước khi lấy trung bình (EV, và mired / tint).
const EV_OUTLIER: f32 = 0.8;
const LIGHT_OUTLIER: f32 = 30.0;

/// Giả thuyết "máy đo sáng bám theo ánh sáng" chỉ thắng khi khớp hơn hẳn: nhỏ hơn 0,8 lần.
const METERED_ADVANTAGE: f32 = 0.8;
/// Sai số nguồn sáng (mired) lớn hơn mức này nghĩa là gần như không có bằng chứng màu nào.
const NO_EVIDENCE_SIGMA: f32 = 30.0;
/// EV chuẩn hoá (so với ảnh máy tự dựng) nằm trong khoảng này; vượt quá thường là ảnh chụp hỏng, để người
/// dùng tự quyết.
const EV_RANGE: (f32, f32) = (-4.0, 3.0);

/// Nguồn sáng của cảnh và các con số dùng để đánh giá độ tin.
struct SceneLight {
    light: LightSource,
    /// Phần đóng góp của da so với màu xám, cho `(mired, tint)`.
    skin_share: [f32; 2],
    /// Màu xám chung của cảnh.
    gray: [f32; 2],
    /// Sai số ước lượng `(mired, tint)`.
    sigma: [f32; 2],
    /// Da và màu xám lệch nhau bao nhiêu lần sai số mong đợi; `None` khi chỉ có một loại.
    conflict: Option<f32>,
}

fn pair(l: LightSource) -> [f32; 2] {
    [l.mired, l.tint]
}

/// Gộp bằng chứng màu của cả cảnh.
fn fuse(members: &[&Cues]) -> SceneLight {
    let gray_votes = |k: usize| weighted_median(members.iter().map(|c| (pair(c.gray)[k], c.gray_weight + 1e-6)));
    let gray: [f32; 2] = std::array::from_fn(|k| gray_votes(k).unwrap_or(0.0));
    let best_gray = members.iter().map(|c| c.gray_weight).fold(0.05, f32::max);
    let gray_var = GRAY_SIGMA.map(|s| s * s / best_gray);

    let faces = || members.iter().flat_map(|c| &c.faces);
    let evidence = faces().map(|f| f.weight).sum::<f32>().min(MAX_FACE_EVIDENCE);
    let face_votes = |k: usize| weighted_median(faces().map(|f| (pair(f.light)[k], f.weight)));
    let skin = face_votes(0).zip(face_votes(1)).map(|(m, t)| [m, t]);

    let shot: [f32; 2] =
        std::array::from_fn(|k| median(members.iter().map(|c| pair(c.shot)[k]).collect()).unwrap_or(gray[k]));
    // Hiểu biết sẵn có `(giá trị, trọng số)`. Với tint: kết hợp WB lúc chụp và quỹ tích Planck.
    let shot_weight = SHOT_SIGMA.map(|s| 1.0 / (s * s));
    let tint_weight = shot_weight[1] + 1.0 / (PLANCK_SIGMA * PLANCK_SIGMA);
    let prior = [
        (shot[0], shot_weight[0]),
        (shot[1] * shot_weight[1] / tint_weight, tint_weight),
    ];

    let mut out = SceneLight {
        light: LightSource {
            mired: gray[0],
            tint: gray[1],
        },
        skin_share: [0.0; 2],
        gray,
        sigma: [0.0; 2],
        conflict: None,
    };
    let mut fused = [0.0f32; 2];
    let mut conflict = 0.0f32;
    for k in 0..2 {
        let gray_weight = 1.0 / gray_var[k];
        let (prior_value, prior_weight) = prior[k];
        let (skin_value, skin_weight) = skin.map_or((0.0, 0.0), |s| {
            let var = SKIN_SIGMA[k] * SKIN_SIGMA[k] / evidence.max(0.05) + SKIN_BIAS[k] * SKIN_BIAS[k];
            (s[k], 1.0 / var)
        });
        let total = gray_weight + prior_weight + skin_weight;
        fused[k] = (gray[k] * gray_weight + prior_value * prior_weight + skin_value * skin_weight) / total;
        out.skin_share[k] = skin_weight / (skin_weight + gray_weight);
        out.sigma[k] = (1.0 / total).sqrt();
        if skin_weight > 0.0 {
            let expected = (1.0 / skin_weight + gray_var[k]).sqrt();
            conflict = conflict.max((skin_value - gray[k]).abs() / expected);
        }
    }
    out.light = LightSource {
        mired: fused[0],
        tint: fused[1],
    };
    out.conflict = skin.map(|_| conflict);
    out
}

/// Mức ảnh hưởng của các ảnh lân cận lên từng ảnh: `kernel[i]` là danh sách `(j, trọng số)`.
fn kernel(photos: &[&PhotoInput]) -> Vec<Vec<(usize, f32)>> {
    let timed = photos.iter().all(|p| p.capture_time.is_some());
    // Tính từ ảnh đầu cảnh để hiệu số không mất chính xác khi đổi sang f32.
    let start = photos.first().and_then(|p| p.capture_time).unwrap_or(0);
    let time = |i: usize| {
        if timed {
            (photos[i].capture_time.unwrap_or(start) - start) as f32
        } else {
            i as f32 * ASSUMED_STEP_S
        }
    };
    (0..photos.len())
        .map(|i| {
            (0..photos.len())
                .filter_map(|j| {
                    let dt = (time(i) - time(j)) / TIME_SIGMA_S;
                    if dt.abs() > 4.0 {
                        return None;
                    }
                    let similarity = match (&photos[i].embedding, &photos[j].embedding) {
                        (Some(a), Some(b)) if a.len() == b.len() => cosine(a, b).min(1.0),
                        _ => 1.0,
                    };
                    Some((j, (-dt * dt / 2.0 - (1.0 - similarity) / SIMILARITY_SCALE).exp()))
                })
                .collect()
        })
        .collect()
}

/// Trung bình của `values` quanh từng ảnh theo `kernel` × `weights`, sau khi cắt các giá trị lệch
/// `center` quá `outlier`. Trả `(giá trị, độ tin 0..1)`.
fn smooth(kernel: &[Vec<(usize, f32)>], values: &[f32], weights: &[f32], center: f32, outlier: f32) -> Vec<(f32, f32)> {
    kernel
        .iter()
        .map(|near| {
            let (mut sum, mut total) = (0.0f32, 0.0f32);
            for &(j, k) in near {
                let w = k * weights[j];
                sum += w * values[j].clamp(center - outlier, center + outlier);
                total += w;
            }
            if total > 0.0 {
                (sum / total, (total / FULL_SUPPORT).min(1.0))
            } else {
                (center, 0.0)
            }
        })
        .collect()
}

/// Mức sáng chung: `(giá trị cảnh, độ lệch trung vị quanh nó)`.
fn level(values: &[f32], weights: &[f32]) -> (f32, f32) {
    let votes = || values.iter().copied().zip(weights.iter().copied());
    let center = weighted_median(votes()).unwrap_or(0.0);
    let spread = weighted_median(votes().map(|(v, w)| ((v - center).abs(), w))).unwrap_or(0.0);
    (center, spread)
}

/// Giải một cảnh gồm các ảnh `photos` (theo thứ tự chụp, không rỗng) với bằng chứng `cues` tương
/// ứng. Kết quả giữ đúng thứ tự đầu vào.
pub(crate) fn solve_scene(photos: &[&PhotoInput], cues: &[&Cues], target: &NormalizeTarget) -> SceneSolution {
    let scene = fuse(cues);
    let kernel = kernel(photos);

    // Nguồn sáng của từng ảnh, trước khi làm mượt và kẹp.
    let center = pair(scene.light);
    let own: Vec<([f32; 2], f32)> = cues
        .iter()
        .map(|c| {
            // Màu xám chỉ dùng để biết ảnh này lệch so với cảnh bao nhiêu, không dùng giá trị tuyệt đối.
            let gray: [f32; 2] = std::array::from_fn(|k| pair(c.gray)[k] - scene.gray[k] + center[k]);
            match c.skin_light() {
                Some(skin) => {
                    let share = scene.skin_share;
                    let v = std::array::from_fn(|k| share[k] * pair(skin)[k] + (1.0 - share[k]) * gray[k]);
                    (v, c.faces.iter().map(|f| f.weight).sum::<f32>().min(1.0))
                }
                None => (gray, 0.3 * c.gray_weight),
            }
        })
        .collect();
    let light_weights: Vec<f32> = own.iter().map(|&(_, w)| w).collect();
    let deviation: [Vec<f32>; 2] = std::array::from_fn(|k| {
        let values: Vec<f32> = own.iter().map(|&(v, _)| v[k]).collect();
        smooth(&kernel, &values, &light_weights, center[k], LIGHT_OUTLIER)
            .into_iter()
            .map(|(v, trust)| (LIGHT_SHRINK * trust * (v - center[k])).clamp(-LIGHT_LIMIT[k], LIGHT_LIMIT[k]))
            .collect()
    });
    let mut out_of_range = false;
    let whites: Vec<(f32, f32)> = cues
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let light = LightSource {
                mired: (center[0] + deviation[0][i] - target.warmth).max(1.0),
                tint: center[1] + deviation[1][i] + target.tint,
            };
            let (temp, tint) = c.frame.recipe_white(light).unwrap_or_else(|| {
                out_of_range = true;
                (6500.0, 0.0)
            });
            let (low, high) = NEUTRAL_TEMP_RANGE;
            out_of_range |= temp <= low * 1.001 || temp >= high * 0.999;
            (temp, tint.clamp(-150.0, 150.0))
        })
        .collect();

    // Tổng EV cần có, tính trên ảnh đã chỉnh WB (chỉnh WB làm đổi luminance của da vài phần trăm). Mức sáng
    // chung của cảnh và phần làm mượt tính trên tổng này; cuối cùng mới trừ nền phơi sáng của từng ảnh.
    let need: Vec<f32> = photos
        .iter()
        .zip(cues)
        .zip(&whites)
        .map(|((p, c), &(temp, tint))| {
            let subject = p
                .skin
                .iter()
                .max_by(|a, b| (a.size * a.score).total_cmp(&(b.size * b.score)));
            let chroma = subject.map_or(p.color.gray, |s| s.chroma);
            let color = [chroma[0].exp(), 1.0, chroma[1].exp()];
            let after = luminance(mul_vec(&wb_exposure_matrix(temp, tint, 0.0), color));
            c.need - (after / luminance(color)).max(0.1).log2()
        })
        .collect();
    let weights: Vec<f32> = cues.iter().map(|c| c.need_confidence).collect();
    let ev100: Option<Vec<f32>> = cues.iter().map(|c| c.ev100).collect();
    let (metered_level, metered_spread) = level(&need, &weights);
    let mut metered = true;
    let (mut base, mut residual, mut ev_center, mut ev_spread) =
        (vec![0.0; need.len()], need.clone(), metered_level, metered_spread);
    if let Some(ev) = ev100 {
        let fixed: Vec<f32> = need.iter().zip(&ev).map(|(n, e)| n - e).collect();
        let (fixed_level, fixed_spread) = level(&fixed, &weights);
        if photos.len() < 3 || metered_spread >= METERED_ADVANTAGE * fixed_spread {
            metered = false;
            (base, residual, ev_center, ev_spread) = (ev, fixed, fixed_level, fixed_spread);
        }
    }
    let evs: Vec<f32> = smooth(&kernel, &residual, &weights, ev_center, EV_OUTLIER)
        .into_iter()
        .zip(&base)
        .zip(photos)
        .map(|(((v, trust), base), photo)| {
            let own = (EV_SHRINK * trust * (v - ev_center)).clamp(-EV_LIMIT, EV_LIMIT);
            let ev = ev_center + own + base - photo.baseline_ev;
            out_of_range |= !(EV_RANGE.0..=EV_RANGE.1).contains(&ev);
            ev.clamp(EV_RANGE.0, EV_RANGE.1)
        })
        .collect();

    let light_spread = |k: usize| {
        let votes = own.iter().map(|&(v, w)| ((v[k] - center[k]).abs(), w + 1e-6));
        weighted_median(votes).unwrap_or(0.0)
    };
    let detail = SceneDetail {
        photos: photos.len(),
        face_photos: cues.iter().filter(|c| c.need_confidence >= 0.3 && c.from_faces).count(),
        sigma: scene.sigma,
        conflict: scene.conflict,
        ev_spread,
        light_spread: [light_spread(0), light_spread(1)],
        metered,
    };
    let (confidence, issues) = judge(&detail, out_of_range);
    SceneSolution {
        light: scene.light,
        ev: median(evs.clone()).unwrap_or(0.0),
        confidence,
        issues,
        photos: evs
            .into_iter()
            .zip(whites)
            .map(|(ev, (temp, tint))| PhotoAdjust { ev, temp, tint })
            .collect(),
        detail,
    }
}

/// Độ tin của cả cảnh (0..1) và những điều người duyệt nên để ý. Dưới 0,5 là "cần duyệt".
fn judge(detail: &SceneDetail, out_of_range: bool) -> (f32, Vec<Issue>) {
    let mut issues = Vec::new();
    // Mỗi điểm yếu nhân độ tin xuống một mức.
    let mut confidence = 1.0f32;
    let mut weaken = |condition: bool, issue: Issue, factor: f32| {
        if condition {
            issues.push(issue);
            confidence *= factor;
        }
    };
    let face_share = detail.face_photos as f32 / detail.photos.max(1) as f32;
    weaken(detail.face_photos == 0, Issue::NoFaces, 0.45);
    weaken(detail.face_photos == 1 && face_share < 0.5, Issue::FewFaces, 0.7);
    weaken(detail.sigma[0] > NO_EVIDENCE_SIGMA, Issue::NoNeutral, 0.6);
    weaken(detail.conflict.is_some_and(|z| z > 1.6), Issue::LightConflict, 0.6);
    weaken(detail.ev_spread > 0.45, Issue::UnevenExposure, 0.6);
    weaken(
        detail.light_spread[0] > 22.0 || detail.light_spread[1] > 14.0,
        Issue::MixedLight,
        0.7,
    );
    weaken(out_of_range, Issue::OutOfRange, 0.4);
    (confidence, issues)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cues::gather;
    use crate::ev100;
    use crate::testutil::{photo, skin_under};
    use pa_color::{ColorPipeline, EditRecipe, NormalizeAdjust, srgb_to_lab};

    fn light(mired: f32, tint: f32) -> LightSource {
        LightSource { mired, tint }
    }

    /// Giải cả danh sách như một cảnh.
    fn solve(photos: &[PhotoInput]) -> SceneSolution {
        let target = NormalizeTarget::default();
        let cues = gather(photos, &target);
        solve_scene(
            &photos.iter().collect::<Vec<_>>(),
            &cues.iter().collect::<Vec<_>>(),
            &target,
        )
    }

    /// Ảnh có một mặt đủ lớn, da có luminance `skin`.
    fn portrait(id: i64, time: i64, l: LightSource, skin: f32) -> PhotoInput {
        let mut p = photo(id, time, l, skin);
        p.skin = vec![skin_under(l, &p, skin, 0.15)];
        p
    }

    /// Màu da của ảnh trong ảnh làm việc.
    fn skin(p: &PhotoInput) -> [f32; 3] {
        let s = &p.skin[0];
        let color = [s.chroma[0].exp(), 1.0, s.chroma[1].exp()];
        color.map(|v| v * s.luminance / luminance(color))
    }

    /// Luminance của da sau khi áp kết quả (trước tone map).
    fn shown(p: &PhotoInput, a: &PhotoAdjust) -> f32 {
        let ev = p.baseline_ev + a.ev;
        luminance(mul_vec(&wb_exposure_matrix(a.temp, a.tint, ev), skin(p)))
    }

    /// Độ sáng L* của da trên ảnh ra, qua đúng pipeline màu của app.
    fn lightness(p: &PhotoInput, a: &PhotoAdjust) -> f32 {
        let recipe = EditRecipe {
            normalize: NormalizeAdjust {
                ev: a.ev,
                temp: a.temp,
                tint: a.tint,
                ..NormalizeAdjust::default()
            },
            ..EditRecipe::default()
        };
        srgb_to_lab(ColorPipeline::build(&recipe, p.baseline_ev, None).process_pixel(skin(p)))[0]
    }

    /// Cảnh đồng nhất: da ra đúng mức mục tiêu, vật xám ra trung tính, độ tin cao.
    #[test]
    fn a_plain_scene_hits_the_target() {
        let l = light(230.0, 3.0);
        let photos: Vec<_> = (0..10).map(|i| portrait(i, i * 6, l, 0.12)).collect();
        let s = solve(&photos);
        assert!(
            (s.light.mired - 230.0).abs() < 6.0 && (s.light.tint - 3.0).abs() < 4.0,
            "{:?}",
            s.light
        );
        for (p, a) in photos.iter().zip(&s.photos) {
            assert!((lightness(p, a) - 67.0).abs() < 1.0, "{a:?}");
        }
        assert!(s.confidence >= 0.99 && s.issues.is_empty(), "{:?}", s.issues);
    }

    /// Hai ảnh giống hệt nhau trên cảm biến ra sáng như nhau dù máy dựng JPEG sáng tối khác nhau (bật tắt chế
    /// độ chừa sáng): phần EV của recipe bù đúng phần chênh của nền phơi sáng.
    #[test]
    fn the_baseline_of_each_photo_is_accounted_for() {
        let l = light(200.0, 0.0);
        let mut photos: Vec<_> = (0..8).map(|i| portrait(i, i * 3, l, 0.12)).collect();
        for p in photos.iter_mut().skip(4) {
            p.baseline_ev += 0.8;
        }
        let s = solve(&photos);
        let (a, b) = (s.photos[0], s.photos[7]);
        assert!((a.ev - b.ev - 0.8).abs() < 0.02, "{a:?} {b:?}");
        assert!((lightness(&photos[0], &a) - lightness(&photos[7], &b)).abs() < 0.5);
    }

    /// Một tấm chụp thiếu sáng 1 stop vì đổi thông số được bù đủ 1 EV; độ sáng da sau chuẩn hoá đều.
    #[test]
    fn exposure_settings_are_fully_compensated() {
        let l = light(200.0, 0.0);
        let photos: Vec<_> = (0..12)
            .map(|i| {
                let dark = i % 4 == 3;
                let mut p = portrait(i, i * 5, l, if dark { 0.08 } else { 0.16 });
                p.ev100 = ev100(2.0, if dark { 1.0 / 400.0 } else { 1.0 / 200.0 }, 400.0);
                p
            })
            .collect();
        let s = solve(&photos);
        let out: Vec<f32> = photos.iter().zip(&s.photos).map(|(p, a)| shown(p, a).log2()).collect();
        let spread = out.iter().fold(f32::MIN, |m, v| m.max(*v)) - out.iter().fold(f32::MAX, |m, v| m.min(*v));
        assert!(spread < 0.02, "chênh {spread} EV");
        assert!(!s.detail.metered);
    }

    /// Ảnh lệch hẳn khỏi cảnh chỉ được chỉnh riêng trong biên độ cho phép.
    #[test]
    fn deviations_are_limited() {
        let l = light(200.0, 0.0);
        let mut photos: Vec<_> = (0..10).map(|i| portrait(i, i * 200, l, 0.16)).collect();
        photos[4] = portrait(4, 800, light(290.0, 0.0), 0.02);
        for p in &mut photos {
            p.ev100 = ev100(2.8, 0.01, 800.0);
        }
        let s = solve(&photos);
        let (scene, odd) = (s.photos[0], s.photos[4]);
        // Bù thêm phần luminance đổi theo WB nên cho phép dư một chút trên 0,5 EV.
        assert!(odd.ev > scene.ev + 0.3 && odd.ev < scene.ev + 0.6, "{scene:?} {odd:?}");
        let shift = 1e6 / odd.temp - 1e6 / scene.temp;
        assert!(shift > 4.0 && shift < 12.0, "{shift} mired");
    }

    /// Hai tấm liền nhau có số đo da lệch nhau (góc mặt khác) nhận gần cùng một EV.
    #[test]
    fn near_duplicates_do_not_flicker() {
        let l = light(200.0, 0.0);
        let photos: Vec<_> = (0..12)
            .map(|i| portrait(i, i * 2, l, if i % 2 == 0 { 0.12 } else { 0.17 }))
            .collect();
        let s = solve(&photos);
        let jump = s
            .photos
            .windows(2)
            .map(|w| (w[0].ev - w[1].ev).abs())
            .fold(0.0, f32::max);
        assert!(jump < 0.05, "nhảy {jump} EV giữa hai tấm liền nhau");
    }

    /// WB tự động của máy nhảy giữa các tấm: recipe bù lại, nên ảnh ra cùng màu.
    #[test]
    fn camera_white_balance_jumps_are_undone() {
        let l = light(220.0, 2.0);
        let photos: Vec<_> = (0..8)
            .map(|i| {
                let mut p = photo(i, i * 3, l, 0.15);
                p.color.white.as_shot = if i % 2 == 0 { [2.0, 1.0, 1.9] } else { [2.4, 1.0, 1.6] };
                let gray = crate::testutil::gray_under(l, &p.color.white);
                p.color.gray = gray;
                p.skin = vec![skin_under(l, &p, 0.15, 0.15)];
                p
            })
            .collect();
        let s = solve(&photos);
        // Cùng một vật xám dưới đèn này phải ra trung tính ở cả hai kiểu WB.
        for (p, a) in photos.iter().zip(&s.photos) {
            let gray = crate::testutil::true_gray_under(l, &p.color.white);
            let out = mul_vec(&wb_exposure_matrix(a.temp, a.tint, 0.0), gray);
            assert!(
                (out[0] / out[1]).ln().abs() < 0.04 && (out[2] / out[1]).ln().abs() < 0.06,
                "{out:?}"
            );
        }
        assert!(
            (s.photos[0].temp - s.photos[1].temp).abs() > 500.0,
            "hai WB khác nhau thì temp phải khác"
        );
    }

    /// Cảnh không có mặt người bị hạ độ tin xuống dưới ngưỡng duyệt; `warmth` làm temp tăng.
    #[test]
    fn scenes_without_faces_need_review_and_warmth_shifts_temperature() {
        let photos: Vec<_> = (0..5).map(|i| photo(i, i * 5, light(190.0, 0.0), 0.1)).collect();
        let s = solve(&photos);
        assert!(
            s.confidence < 0.5 && s.issues == [Issue::NoFaces],
            "{} {:?}",
            s.confidence,
            s.issues
        );

        let warm = NormalizeTarget {
            warmth: 15.0,
            ..NormalizeTarget::default()
        };
        let cues = gather(&photos, &warm);
        let w = solve_scene(
            &photos.iter().collect::<Vec<_>>(),
            &cues.iter().collect::<Vec<_>>(),
            &warm,
        );
        assert!(w.photos[0].temp > s.photos[0].temp + 300.0);
    }

    /// Thiếu thông số chụp và giờ chụp vẫn giải được.
    #[test]
    fn missing_exif_still_works() {
        let mut photos: Vec<_> = (0..6).map(|i| portrait(i, i, light(210.0, 0.0), 0.1)).collect();
        for p in &mut photos {
            p.ev100 = None;
            p.capture_time = None;
        }
        let s = solve(&photos);
        assert!(s.detail.metered);
        assert!(s.photos.iter().all(|a| a.ev.is_finite() && a.temp > 2000.0));
    }
}
