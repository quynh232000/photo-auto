//! Phần màu của bước 0 (05-pipeline-spec §2): khôi phục vùng cháy sáng kiểu "blend".
//!
//! Cảm biến bão hoà ở cùng một mức cho cả ba kênh, nhưng WB as-shot nhân mỗi kênh một hệ số khác
//! nhau (vd. `2,0 / 1,0 / 1,6`). Để nguyên thì chỗ cháy trắng ra màu hồng, và kéo Highlights xuống
//! càng lộ. [`HighlightRecovery`] sửa từng điểm ảnh, không cần điểm lân cận, nên ảnh làm việc nửa cỡ
//! (preview) và ảnh demosaic full-size (export) cho cùng kết quả:
//! 1. Kênh bị cháy được **nâng** theo kênh chưa cháy (đáng tin hơn) hoặc trung bình hai kênh kia,
//!    không bao giờ hạ: giá trị thật luôn ≥ giá trị bị cắt.
//! 2. Khi cả ba kênh cùng sát mức bão hoà thì không còn thông tin màu: đưa dần về trung tính.
//!
//! Đèn màu bão hoà (một hoặc hai kênh cháy, kênh còn lại thấp) giữ nguyên màu.
//!
//! Chạy trên camera RGB **đã nhân WB as-shot, trước** ma trận camera → Rec.2020.

use crate::zones::smoothstep;

/// Khoảng đầy của một kênh (tỉ lệ so với mức bão hoà) mà nó chuyển từ "còn tin được" sang "đã
/// cháy". Dải mềm để ranh giới vùng cháy không thành đường viền.
const CLIP_RANGE: [f32; 2] = [0.95, 1.0];
/// Khoảng đầy của kênh **thấp nhất** mà điểm ảnh chuyển dần về trung tính.
const NEUTRAL_RANGE: [f32; 2] = [0.75, 1.0];

/// Phép khôi phục vùng cháy đã chuẩn bị cho một file RAW.
#[derive(Debug, Clone, Copy)]
pub struct HighlightRecovery {
    /// Nghịch đảo mức bão hoà của từng kênh sau WB.
    inv_clip: [f32; 3],
    /// Mức mà từ đó một kênh bắt đầu bị coi là cháy (sau WB).
    knee: [f32; 3],
}

impl HighlightRecovery {
    /// Chuẩn bị cho hệ số WB as-shot `as_shot_wb` (R, G, B; mỗi hệ số > 0) đã nhân vào điểm ảnh.
    ///
    /// Mức bão hoà của kênh `c` sau WB là `as_shot_wb[c]`, vì `pa_raw::RawFile::unpack` chuẩn hoá
    /// mức bão hoà của cảm biến về 1.
    pub fn new(as_shot_wb: [f32; 3]) -> Self {
        Self {
            inv_clip: as_shot_wb.map(|m| 1.0 / m),
            knee: as_shot_wb.map(|m| m * CLIP_RANGE[0]),
        }
    }

    /// Khôi phục một điểm ảnh camera RGB tuyến tính đã nhân WB as-shot.
    ///
    /// Điểm không có kênh nào cháy được trả nguyên vẹn sau ba phép so sánh (hot path của xuất
    /// full-size). Độ sáng xám đi qua mức cháy vẫn tăng đều và giữ trung tính tới khi kênh cuối cùng
    /// bão hoà.
    #[inline(always)]
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        if rgb[0] <= self.knee[0] && rgb[1] <= self.knee[1] && rgb[2] <= self.knee[2] {
            return rgb;
        }
        self.recover(rgb)
    }

    /// Nhánh có ít nhất một kênh cháy.
    fn recover(&self, rgb: [f32; 3]) -> [f32; 3] {
        let fill: [f32; 3] = std::array::from_fn(|c| rgb[c] * self.inv_clip[c]);
        let clipped = fill.map(|f| smoothstep(CLIP_RANGE, f));
        let raised: [f32; 3] = std::array::from_fn(|c| {
            let (i, j) = ((c + 1) % 3, (c + 2) % 3);
            let (wi, wj) = (1.0 - clipped[i], 1.0 - clipped[j]);
            let mean = (rgb[i] + rgb[j]) * 0.5;
            // Kênh còn tin được quyết định; vẫn không thấp hơn trung bình hai kênh, để đèn ấm (R, G
            // cháy, B thấp) ra cam thay vì đỏ.
            let trusted = if wi + wj > 1e-4 {
                (rgb[i] * wi + rgb[j] * wj) / (wi + wj)
            } else {
                mean
            };
            rgb[c] + clipped[c] * (trusted.max(mean) - rgb[c]).max(0.0)
        });
        let top = raised[0].max(raised[1]).max(raised[2]);
        let any = clipped[0].max(clipped[1]).max(clipped[2]);
        let neutral = any * smoothstep(NEUTRAL_RANGE, fill[0].min(fill[1]).min(fill[2]));
        raised.map(|v| v + neutral * (top - v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Các bộ hệ số WB thật: ban ngày (Sony, Canon), đèn vàng (R thấp, B cao), hồng ngoại lệ.
    const WBS: [[f32; 3]; 4] = [
        [2.37, 1.0, 1.74],
        [1.98, 1.0, 1.48],
        [1.31, 1.0, 2.91],
        [0.92, 1.0, 2.60],
    ];

    /// Điểm ảnh mà cảm biến ghi được khi màu thật (sau WB) là `scene`: mỗi kênh bị cắt ở `wb[c]`.
    fn sensor(scene: [f32; 3], wb: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|c| scene[c].min(wb[c]))
    }

    fn spread(rgb: [f32; 3]) -> f32 {
        let (lo, hi) = (
            rgb.iter().copied().fold(f32::MAX, f32::min),
            rgb.iter().copied().fold(0.0, f32::max),
        );
        (hi - lo) / hi
    }

    /// Điểm không cháy đi qua nguyên vẹn từng bit.
    #[test]
    fn unclipped_pixels_are_untouched() {
        for wb in WBS {
            let hr = HighlightRecovery::new(wb);
            for i in 0..=20 {
                let k = i as f32 / 20.0 * 0.95;
                let px = [k * wb[0], k * wb[1] * 0.7, k * wb[2] * 0.4];
                assert_eq!(hr.apply(px), px);
            }
        }
    }

    /// Dải xám kéo qua mức cháy: luôn gần trung tính, không giảm, và liên tục.
    #[test]
    fn neutral_ramp_stays_neutral_and_monotonic() {
        for wb in WBS {
            let hr = HighlightRecovery::new(wb);
            let top = wb.iter().copied().fold(0.0, f32::max);
            let (mut prev, step) = (0.0f32, 0.002);
            for i in 0..2_000 {
                let t = i as f32 * step;
                let out = hr.apply(sensor([t; 3], wb));
                if t > 0.0 {
                    assert!(spread(out) < 0.03, "wb {wb:?} t {t}: {out:?} lệch màu");
                }
                let y = out.iter().sum::<f32>() / 3.0;
                assert!(
                    y >= prev - 1e-4 && y - prev < 8.0 * step,
                    "wb {wb:?} t {t}: {prev} → {y}"
                );
                prev = y;
            }
            // Cháy hoàn toàn: trắng trung tính ở mức của kênh bão hoà cao nhất.
            let white = hr.apply(wb);
            assert!(spread(white) < 1e-6 && (white[0] - top).abs() < 1e-6, "{white:?}");
        }
    }

    /// Đèn màu bão hoà bị cháy vẫn giữ màu: không bạc trắng, kênh trội không đổi.
    #[test]
    fn saturated_lights_keep_their_hue() {
        let wb = [2.0, 1.0, 1.6];
        let hr = HighlightRecovery::new(wb);
        let red = hr.apply(sensor([5.0, 0.3, 0.2], wb));
        assert_eq!(red, [2.0, 0.3, 0.2]);
        let blue = hr.apply(sensor([0.2, 0.5, 6.0], wb));
        assert_eq!(blue, [0.2, 0.5, 1.6]);
        let magenta = hr.apply(sensor([4.0, 0.4, 3.0], wb));
        assert!(magenta[1] < 0.3 * magenta[0], "{magenta:?}");
        // Đèn vàng (R và G cháy): G được nâng nên ra cam, không ra đỏ hồng.
        let warm = hr.apply(sensor([3.0, 1.8, 0.9], wb));
        assert!(warm[1] > 1.3 && warm[1] < warm[0] && warm[2] < 1.0, "{warm:?}");
    }

    /// Da sáng chỉ cháy G: G được ước lượng lại sát giá trị thật.
    #[test]
    fn green_clipping_is_recovered_from_the_other_channels() {
        let wb = [2.0, 1.0, 1.6];
        let scene = [1.4, 1.12, 0.9];
        let out = HighlightRecovery::new(wb).apply(sensor(scene, wb));
        assert!((out[1] - scene[1]).abs() < 0.05, "{out:?}");
        assert_eq!([out[0], out[2]], [1.4, 0.9]);
    }
}
