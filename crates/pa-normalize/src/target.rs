//! Mục tiêu của Smart Normalize (02-domain: `NormalizeTarget`): da sáng cỡ nào, ấm cỡ nào.

use pa_color::{NOMINAL_BASELINE_EV, REC2020_TO_XYZ, SRGB_TO_REC2020, ToneMap, mul_vec};
use serde::{Deserialize, Serialize};

/// Mục tiêu do người dùng chọn cho cả dự án.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NormalizeTarget {
    /// Độ sáng da trên ảnh xuất, theo L* của CIELAB (0..100). Dải hợp lý 60–75.
    pub skin_lightness: f32,
    /// Ấm hơn (dương) hay lạnh hơn (âm) so với trung tính, đơn vị mired; ±10 mired là chênh lệch vừa
    /// đủ nhìn ra.
    pub warmth: f32,
    /// Hồng hơn (dương) hay lục hơn (âm) so với trung tính, cùng thang với tint của recipe.
    pub tint: f32,
}

impl Default for NormalizeTarget {
    fn default() -> Self {
        Self {
            skin_lightness: 67.0,
            warmth: 0.0,
            tint: 0.0,
        }
    }
}

/// Màu da chuẩn theo CIELAB (D65) để suy ra màu ánh sáng: da châu Á chụp dưới nguồn sáng trung tính.
/// Trùng với da đo được ở các cảnh có ánh sáng trung tính của bộ ảnh cưới dùng để hiệu chỉnh.
const SKIN_LAB: [f32; 3] = [62.0, 12.0, 17.0];

/// Thang kẹp của [`NormalizeTarget::skin_lightness`].
const LIGHTNESS_RANGE: (f32, f32) = (40.0, 85.0);

impl NormalizeTarget {
    /// Kẹp về dải mà các thanh trượt của app đặt được: L* 55–78, ±30 mired, ±20 tint.
    pub fn clamped(self) -> Self {
        Self {
            skin_lightness: self.skin_lightness.clamp(55.0, 78.0),
            warmth: self.warmth.clamp(-30.0, 30.0),
            tint: self.tint.clamp(-20.0, 20.0),
        }
    }

    /// Luminance hiển thị (tuyến tính 0..1) của da ở `skin_lightness`: mức sáng cần giữ khi đổi engine màu.
    pub fn skin_display(&self) -> f32 {
        let l = self.skin_lightness.clamp(LIGHTNESS_RANGE.0, LIGHTNESS_RANGE.1);
        ((l + 16.0) / 116.0).powi(3)
    }

    /// Tổng EV (gồm cả nền phơi sáng của ảnh) để da có luminance `skin` (> 0, tuyến tính, đo trên ảnh làm
    /// việc) hiện ra đúng `skin_lightness` sau pipeline engine 2, tính với màu da chuẩn.
    pub(crate) fn exposure_for_skin(&self, skin: f32) -> f32 {
        let l = self.skin_lightness.clamp(LIGHTNESS_RANGE.0, LIGHTNESS_RANGE.1);
        let shown = mul_vec(&SRGB_TO_REC2020, lab_to_linear_srgb([l, 12.0, 16.0]));
        // Đường cong phụ thuộc rất yếu vào tổng EV (qua điểm trắng) nên lặp vài lần là hội tụ.
        (0..4).fold(NOMINAL_BASELINE_EV, |ev, _| {
            let film = ToneMap::film(ev, 0.0);
            (luminance(shown.map(|v| film.inverse(v))) / skin).log2()
        })
    }
}

/// Màu da chuẩn (Rec.2020 tuyến tính) dưới nguồn sáng trung tính.
pub(crate) fn skin_reference() -> [f32; 3] {
    mul_vec(&SRGB_TO_REC2020, lab_to_linear_srgb(SKIN_LAB))
}

/// Luminance (Y) của một màu Rec.2020 tuyến tính.
#[inline]
pub(crate) fn luminance(rgb: [f32; 3]) -> f32 {
    let y = REC2020_TO_XYZ[1];
    y[0] * rgb[0] + y[1] * rgb[1] + y[2] * rgb[2]
}

/// CIELAB (D65) → sRGB tuyến tính.
fn lab_to_linear_srgb([l, a, b]: [f32; 3]) -> [f32; 3] {
    const XYZ_TO_SRGB: [[f32; 3]; 3] = [
        [3.240_454, -1.537_139, -0.498_531],
        [-0.969_266, 1.876_011, 0.041_556],
        [0.055_643, -0.204_026, 1.057_225],
    ];
    let fy = (l + 16.0) / 116.0;
    let inverse = |t: f32| {
        if t > 6.0 / 29.0 {
            t * t * t
        } else {
            (t - 16.0 / 116.0) * 108.0 / 841.0
        }
    };
    let xyz = [
        inverse(fy + a / 500.0) * 0.950_47,
        inverse(fy),
        inverse(fy - b / 200.0) * 1.088_83,
    ];
    mul_vec(&XYZ_TO_SRGB, xyz)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pa_color::{ColorPipeline, EditRecipe, NormalizeAdjust, film_exposure_for, srgb_to_lab};

    fn target(skin_lightness: f32) -> NormalizeTarget {
        NormalizeTarget {
            skin_lightness,
            ..NormalizeTarget::default()
        }
    }

    /// Da ở mọi mức sáng, cộng EV tính ra rồi đi qua đúng pipeline màu của app, hiện ra với L* đã đặt, dù
    /// nền phơi sáng của ảnh là bao nhiêu. Test này đỏ nghĩa là tone map đã đổi mà công thức ngược ở đây
    /// chưa đổi theo.
    #[test]
    fn target_matches_the_real_pipeline() {
        let skin = skin_reference();
        for (lightness, dark, baseline) in [
            (60.0f32, 0.1f32, 1.2f32),
            (67.0, 1.0, 1.2),
            (67.0, 0.05, 0.5),
            (74.0, 0.3, 1.9),
        ] {
            let seen = skin.map(|v| v * dark);
            let recipe = EditRecipe {
                normalize: NormalizeAdjust {
                    ev: target(lightness).exposure_for_skin(luminance(seen)) - baseline,
                    ..NormalizeAdjust::default()
                },
                ..EditRecipe::default()
            };
            let shown = ColorPipeline::build(&recipe, baseline, None).process_pixel(seen);
            let l = srgb_to_lab(shown)[0];
            assert!((l - lightness).abs() < 1.0, "mục tiêu {lightness}, ra {l}");
        }
    }

    #[test]
    fn brighter_target_needs_more_light() {
        let ev = |lightness| target(lightness).exposure_for_skin(0.18);
        assert!(ev(60.0) < ev(67.0) && ev(67.0) < ev(75.0));
        // Tính theo màu da hay theo xám cùng độ sáng chỉ lệch nhau rất ít.
        let gray = target(67.0).skin_display();
        assert!((gray - 0.366).abs() < 1e-3, "{gray}");
        assert!((ev(67.0) - film_exposure_for(0.18, gray)).abs() < 0.03, "{}", ev(67.0));
    }

    #[test]
    fn skin_reference_is_warm() {
        let [r, g, b] = skin_reference();
        assert!(((r / g).ln() - 0.320).abs() < 0.005 && ((b / g).ln() + 0.337).abs() < 0.005);
    }
}
