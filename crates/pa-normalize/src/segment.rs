//! Chia ảnh thành cảnh: cắt dãy ảnh theo thời gian ở những chỗ ánh sáng thật sự đổi.
//!
//! Bài toán là tìm cách cắt có **tổng chi phí nhỏ nhất**: mỗi đoạn trả giá bằng độ không đồng nhất
//! bên trong nó (tổng bình phương độ lệch của màu ánh sáng và mức sáng), mỗi nhát cắt trả giá cố định
//! [`CUT_COST`], rẻ hơn khi có khoảng nghỉ dài. Quy hoạch động cho nghiệm tối ưu, nên không có chuỗi
//! ngưỡng "cắt rồi gộp lại" phụ thuộc thứ tự.
//!
//! Mức sáng được chấm theo hai giả thuyết và lấy cái khớp hơn cho từng đoạn: (1) ánh sáng không đổi
//! còn người chụp đổi thông số, (2) máy đo sáng tự bám theo ánh sáng nên ảnh luôn sáng như nhau.

use crate::cues::Cues;

/// Giá của một nhát cắt. Đo trên một job cưới 349 ảnh / 4,6 giờ: 10 cho 33 cảnh; tới khoảng 18 thì
/// số ảnh lệch sáng trong cảnh bắt đầu tăng nhanh.
const CUT_COST: f64 = 10.0;
/// Khoảng nghỉ (giây) khiến nhát cắt còn giá thấp nhất.
const LONG_GAP_S: f64 = 300.0;
/// Phần giá còn lại của nhát cắt sau khoảng nghỉ dài: chỉ cần ánh sáng hơi khác là tách cảnh.
const MIN_COST_SHARE: f64 = 0.15;
/// Độ lệch thường gặp trong một cảnh: màu ánh sáng (mired, tint) và mức sáng (EV).
const SIGMA_MIRED: f64 = 12.0;
const SIGMA_TINT: f64 = 10.0;
const SIGMA_EV: f64 = 0.5;
/// Tint bị kẹp trong khoảng này khi so, để đèn sân khấu màu gắt không áp đảo mọi tín hiệu khác.
const TINT_LIMIT: f32 = 25.0;

/// Chia `sequence` (chỉ số vào `cues`, đã xếp theo thứ tự chụp của **một** máy) thành các cảnh liên
/// tiếp. `times` là giây chụp ứng với từng phần tử của `sequence`; phần tử thiếu giờ thì nhát cắt
/// quanh nó giữ nguyên giá.
///
/// Chi phí O(n²): khoảng 0,1 s với 5000 ảnh.
pub(crate) fn segment(cues: &[Cues], sequence: &[usize], times: &[Option<i64>]) -> Vec<Vec<usize>> {
    let n = sequence.len();
    if n == 0 {
        return Vec::new();
    }
    let lights: Vec<_> = sequence.iter().map(|&i| cues[i].light()).collect();
    let column = |f: &dyn Fn(usize) -> f64| Prefix::new(&median3(&(0..n).map(f).collect::<Vec<_>>()));
    let mired = column(&|k| f64::from(lights[k].mired) / SIGMA_MIRED);
    let tint = column(&|k| f64::from(lights[k].tint.clamp(-TINT_LIMIT, TINT_LIMIT)) / SIGMA_TINT);
    let need = |k: usize| f64::from(cues[sequence[k]].need);
    let metered = column(&|k| need(k) / SIGMA_EV);
    // Thiếu thông số chụp ở bất kỳ ảnh nào thì chỉ còn giả thuyết (2).
    let ev100: Option<Vec<f64>> = sequence.iter().map(|&i| cues[i].ev100.map(f64::from)).collect();
    let fixed_light = ev100.map(|ev| column(&|k| (need(k) - ev[k]) / SIGMA_EV));

    let mut best = vec![f64::INFINITY; n + 1];
    let mut from = vec![0usize; n + 1];
    best[0] = 0.0;
    let cut_cost: Vec<f64> = (0..n)
        .map(|k| match k {
            0 => 0.0,
            _ => match (times[k - 1], times[k]) {
                (Some(a), Some(b)) => CUT_COST * (1.0 - (b - a).max(0) as f64 / LONG_GAP_S).max(MIN_COST_SHARE),
                _ => CUT_COST,
            },
        })
        .collect();
    for end in 1..=n {
        for start in 0..end {
            let level = fixed_light.as_ref().map_or(f64::INFINITY, |c| c.spread(start, end));
            let cost = best[start]
                + cut_cost[start]
                + mired.spread(start, end)
                + tint.spread(start, end)
                + level.min(metered.spread(start, end));
            if cost < best[end] {
                best[end] = cost;
                from[end] = start;
            }
        }
    }

    let mut scenes = Vec::new();
    let mut end = n;
    while end > 0 {
        let start = from[end];
        scenes.push(sequence[start..end].to_vec());
        end = start;
    }
    scenes.reverse();
    scenes
}

/// Lọc trung vị cửa sổ 3: một ảnh lạc lõng (chụp nhầm, mặt nhận sai) không tự tạo ra một cảnh.
fn median3(v: &[f64]) -> Vec<f64> {
    let n = v.len();
    (0..n)
        .map(|i| {
            if n < 3 {
                return v[i];
            }
            if i == 0 {
                return (v[0] + v[1]) / 2.0;
            }
            if i == n - 1 {
                return (v[n - 2] + v[n - 1]) / 2.0;
            }
            let (a, b, c) = (v[i - 1], v[i], v[i + 1]);
            a.max(b).min(a.min(b).max(c))
        })
        .collect()
}

/// Tổng tích luỹ của một đặc trưng, để tính độ phân tán của đoạn bất kỳ trong O(1).
struct Prefix {
    sum: Vec<f64>,
    square: Vec<f64>,
}

impl Prefix {
    fn new(values: &[f64]) -> Self {
        // Trừ giá trị đầu để tổng bình phương không mất chính xác khi giá trị lớn.
        let base = values.first().copied().unwrap_or(0.0);
        let (mut sum, mut square) = (vec![0.0], vec![0.0]);
        for v in values {
            let d = v - base;
            sum.push(sum[sum.len() - 1] + d);
            square.push(square[square.len() - 1] + d * d);
        }
        Self { sum, square }
    }

    /// Tổng bình phương độ lệch so với trung bình của đoạn `[start, end)`. Hot path: gọi n² lần.
    #[inline]
    fn spread(&self, start: usize, end: usize) -> f64 {
        let s = self.sum[end] - self.sum[start];
        self.square[end] - self.square[start] - s * s / (end - start) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cues::gather;
    use crate::light::LightSource;
    use crate::target::NormalizeTarget;
    use crate::testutil::{photo, skin_under};
    use crate::{PhotoInput, ev100};

    /// Ảnh có mặt dưới nguồn sáng `(mired, tint)`, da có luminance `skin`.
    fn shot(id: i64, time: i64, mired: f32, skin: f32) -> PhotoInput {
        let light = LightSource { mired, tint: 0.0 };
        let mut p = photo(id, time, light, skin);
        p.skin = vec![skin_under(light, &p, skin, 0.15)];
        p
    }

    fn sizes(photos: &[PhotoInput]) -> Vec<usize> {
        let cues = gather(photos, &NormalizeTarget::default());
        let sequence: Vec<usize> = (0..photos.len()).collect();
        let times: Vec<_> = photos.iter().map(|p| p.capture_time).collect();
        segment(&cues, &sequence, &times).iter().map(Vec::len).collect()
    }

    /// Trong nhà (đèn vàng) → ngoài trời: cắt đúng chỗ đổi ánh sáng, không cắt thêm chỗ nào.
    #[test]
    fn cuts_where_the_light_changes() {
        let photos: Vec<_> = (0..20)
            .map(|i| shot(i, i * 10, if i < 8 { 260.0 } else { 185.0 } + (i % 3) as f32, 0.2))
            .collect();
        assert_eq!(sizes(&photos), [8, 12]);
    }

    /// Cùng một phòng, người chụp hạ sáng 1 stop bằng tốc độ: vẫn là một cảnh.
    #[test]
    fn changing_settings_in_the_same_light_is_one_scene() {
        let photos: Vec<_> = (0..16)
            .map(|i| {
                let dark = i >= 8;
                let mut p = shot(i, i * 8, 200.0, if dark { 0.1 } else { 0.2 });
                p.ev100 = ev100(2.8, if dark { 1.0 / 200.0 } else { 1.0 / 100.0 }, 800.0);
                p
            })
            .collect();
        assert_eq!(sizes(&photos), [16]);
    }

    /// Đo sáng tự động khi trời sáng dần: ảnh vẫn sáng như nhau, cũng là một cảnh.
    #[test]
    fn auto_exposure_following_the_light_is_one_scene() {
        let photos: Vec<_> = (0..16)
            .map(|i| {
                let mut p = shot(i, i * 8, 190.0, 0.2);
                p.ev100 = ev100(2.8, 1.0 / (100.0 * 1.15f32.powi(i as i32)), 400.0);
                p
            })
            .collect();
        assert_eq!(sizes(&photos), [16]);
    }

    /// Một ảnh lạc lõng ở giữa không xé cảnh làm ba.
    #[test]
    fn one_outlier_does_not_split_a_scene() {
        let photos: Vec<_> = (0..15)
            .map(|i| shot(i, i * 5, if i == 7 { 300.0 } else { 200.0 }, 0.2))
            .collect();
        assert_eq!(sizes(&photos), [15]);
    }

    /// Ánh sáng chỉ hơi khác: chụp liền mạch thì là một cảnh, nghỉ nửa tiếng thì là hai.
    #[test]
    fn long_breaks_make_small_changes_count() {
        let make = |pause: i64| -> Vec<_> {
            (0..12)
                .map(|i| {
                    shot(
                        i,
                        i * 10 + if i >= 6 { pause } else { 0 },
                        if i < 6 { 200.0 } else { 212.0 },
                        0.2,
                    )
                })
                .collect()
        };
        assert_eq!(sizes(&make(0)), [12]);
        assert_eq!(sizes(&make(1800)), [6, 6]);
    }

    #[test]
    fn tiny_inputs() {
        assert!(sizes(&[]).is_empty());
        assert_eq!(sizes(&[shot(1, 0, 200.0, 0.2)]), [1]);
        assert_eq!(sizes(&[shot(1, 0, 200.0, 0.2), shot(2, 5, 200.0, 0.2)]), [2]);
    }

    #[test]
    fn median_filter_removes_single_spikes() {
        assert_eq!(median3(&[1.0, 1.0, 9.0, 1.0, 1.0]), [1.0; 5]);
        assert_eq!(median3(&[1.0, 2.0]), [1.0, 2.0]);
        assert_eq!(median3(&[1.0, 5.0, 2.0]), [3.0, 2.0, 3.5]);
    }
}
