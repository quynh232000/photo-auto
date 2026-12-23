//! Mục tiêu của Smart Normalize (02-domain: `NormalizeTarget`): da sáng cỡ nào, ấm cỡ nào.

use pa_color::{REC2020_TO_XYZ, SRGB_TO_REC2020, mul_vec};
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
}

impl Default for NormalizeTarget {
    fn default() -> Self {
        Self {
            skin_lightness: 67.0,
            warmth: 0.0,
        }
    }
}

/// Màu da chuẩn theo CIELAB (D65) để suy ra màu ánh sáng: da châu Á chụp dưới nguồn sáng trung tính.
/// Trùng với da đo được ở các cảnh có ánh sáng trung tính của bộ ảnh cưới dùng để hiệu chỉnh.
const SKIN_LAB: [f32; 3] = [62.0, 12.0, 17.0];

/// Thang kẹp của [`NormalizeTarget::skin_lightness`].
const LIGHTNESS_RANGE: (f32, f32) = (40.0, 85.0);

impl NormalizeTarget {
    /// Luminance tuyến tính trước tone map (0,18 = xám giữa) mà bước 6 đưa ra đúng
    /// `skin_lightness`, tính với màu da chuẩn.
    pub(crate) fn skin_luminance(&self) -> f32 {
        let l = self.skin_lightness.clamp(LIGHTNESS_RANGE.0, LIGHTNESS_RANGE.1);
        let shown = mul_vec(&SRGB_TO_REC2020, lab_to_linear_srgb([l, 12.0, 16.0]));
        luminance(shown.map(inverse_tone_map))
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

/// Ngược của tone map bước 6 (`c(1 + c/256) / (1 + c)`, Reinhard mở rộng với điểm trắng 16) cho một
/// kênh `y` ∈ [0, 1].
fn inverse_tone_map(y: f32) -> f32 {
    let (a, b) = (1.0 / 256.0, 1.0 - y);
    ((b * b + 4.0 * a * y).sqrt() - b) / (2.0 * a)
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
    use pa_color::{ColorPipeline, EditRecipe, srgb_to_lab};

    /// Da ở mức sáng tính ra, đi qua đúng pipeline màu của app, hiện ra với L* đã đặt. Test này đỏ
    /// nghĩa là tone map đã đổi mà công thức ngược ở đây chưa đổi theo.
    #[test]
    fn target_matches_the_real_pipeline() {
        let pipeline = ColorPipeline::build(&EditRecipe::default(), None);
        for lightness in [60.0f32, 67.0, 74.0] {
            let target = NormalizeTarget {
                skin_lightness: lightness,
                ..NormalizeTarget::default()
            };
            let skin = skin_reference();
            let gain = target.skin_luminance() / luminance(skin);
            let shown = pipeline.process_pixel(skin.map(|v| v * gain));
            let l = srgb_to_lab(shown)[0];
            assert!((l - lightness).abs() < 1.0, "mục tiêu {lightness}, ra {l}");
        }
    }

    #[test]
    fn brighter_target_needs_more_light() {
        let y = |skin_lightness| {
            NormalizeTarget {
                skin_lightness,
                ..NormalizeTarget::default()
            }
            .skin_luminance()
        };
        assert!(y(60.0) < y(67.0) && y(67.0) < y(75.0));
        // Mặc định: sáng hơn xám giữa khoảng 1,7 EV.
        assert!(((y(67.0) / 0.18).log2() - 1.72).abs() < 0.05, "{}", y(67.0));
    }

    #[test]
    fn skin_reference_is_warm() {
        let [r, g, b] = skin_reference();
        assert!(((r / g).ln() - 0.320).abs() < 0.005 && ((b / g).ln() + 0.337).abs() < 0.005);
    }
}
