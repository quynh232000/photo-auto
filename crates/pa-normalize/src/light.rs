//! Nguồn sáng **tuyệt đối**: màu của ánh sáng chiếu lên cảnh, không phụ thuộc WB đặt trên máy.
//!
//! Ảnh làm việc đã nhân WB lúc chụp, nên cùng một ngọn đèn cho hai màu khác nhau khi máy để hai WB
//! khác nhau (WB tự động nhảy giữa hai tấm liền nhau). Muốn so các ảnh với nhau thì phải quy mọi màu
//! về một mốc chung: camera cân theo ánh sáng ban ngày (hệ số `daylight` của chính máy đó). Trong
//! mốc này nguồn sáng được mô tả bằng `(mired, tint)`; mired (1e6 / Kelvin) vì bước nhảy đều theo
//! cảm nhận hơn Kelvin.

use pa_color::{Mat3, camera_to_rec2020, invert_mat, mul_mat, mul_vec, neutral_to_temp_tint, temp_tint_to_neutral};
use serde::{Deserialize, Serialize};

/// Màu của một nguồn sáng trong hệ camera cân ánh sáng ban ngày.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LightSource {
    /// Nhiệt độ màu nghịch đảo (mired = 1e6 / Kelvin). Lớn hơn là ánh sáng vàng hơn.
    pub mired: f32,
    /// Lệch khỏi quỹ tích Planck, cùng thang với `tint` của recipe: dương là ánh sáng ngả lục (phải
    /// kéo ảnh về hồng để trung hoà), âm là ngả hồng.
    pub tint: f32,
}

impl LightSource {
    /// Nhiệt độ màu (Kelvin).
    pub fn kelvin(self) -> f32 {
        1e6 / self.mired
    }

    /// Nguồn sáng khiến một vật xám có màu `gray` (Rec.2020 tuyến tính). `None` khi màu đó không thể
    /// là màu của một nguồn sáng.
    pub(crate) fn from_gray(gray: [f32; 3]) -> Option<Self> {
        let (temp, tint) = neutral_to_temp_tint(gray)?;
        Some(Self {
            mired: 1e6 / temp,
            tint,
        })
    }

    /// Màu Rec.2020 tuyến tính của một vật xám dưới nguồn sáng này (độ sáng ≈ 1).
    pub(crate) fn gray(self) -> [f32; 3] {
        temp_tint_to_neutral(self.kelvin(), self.tint)
    }
}

/// Phần thông tin màu của máy ảnh cần để quy đổi, đọc từ header RAW.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CameraWhite {
    /// Hệ số WB lúc chụp cho R, G, B (G = 1), đã nhân vào ảnh làm việc.
    pub as_shot: [f32; 3],
    /// Hệ số WB ánh sáng ban ngày của máy (G = 1).
    pub daylight: [f32; 3],
    /// Ma trận camera RGB (đã WB) → sRGB tuyến tính, hàng × cột.
    pub cam_to_srgb: Mat3,
}

impl CameraWhite {
    /// Ảnh chỉ có JPEG: không biết WB lúc chụp, nên mốc chung là chính điểm trắng sRGB của ảnh.
    pub const SRGB: Self = Self {
        as_shot: [1.0; 3],
        daylight: [1.0; 3],
        cam_to_srgb: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };

    /// Hai phép đổi giữa ảnh làm việc và mốc chung. Hệ số hoặc ma trận không hợp lệ (header hỏng)
    /// thì coi hai hệ là một.
    pub(crate) fn frame(&self) -> WhiteFrame {
        self.try_frame().unwrap_or(WhiteFrame {
            to_common: Self::SRGB.cam_to_srgb,
            to_shot: Self::SRGB.cam_to_srgb,
        })
    }

    fn try_frame(&self) -> Option<WhiteFrame> {
        let valid = |m: [f32; 3]| m.iter().all(|v| v.is_finite() && *v > 0.0);
        if !valid(self.as_shot) || !valid(self.daylight) {
            return None;
        }
        let cam = camera_to_rec2020(&self.cam_to_srgb);
        let inverse = invert_mat(&cam)?;
        let ratio = |a: [f32; 3], b: [f32; 3]| {
            let mut m = [[0.0; 3]; 3];
            for c in 0..3 {
                m[c][c] = a[c] / b[c];
            }
            mul_mat(&cam, &mul_mat(&m, &inverse))
        };
        Some(WhiteFrame {
            to_common: ratio(self.daylight, self.as_shot),
            to_shot: ratio(self.as_shot, self.daylight),
        })
    }
}

/// Phép đổi màu Rec.2020 tuyến tính giữa ảnh làm việc (WB lúc chụp) và mốc chung (WB ban ngày).
#[derive(Debug, Clone, Copy)]
pub(crate) struct WhiteFrame {
    to_common: Mat3,
    to_shot: Mat3,
}

impl WhiteFrame {
    /// Đổi màu của ảnh làm việc sang mốc chung.
    pub(crate) fn to_common(self, rgb: [f32; 3]) -> [f32; 3] {
        mul_vec(&self.to_common, rgb)
    }

    /// Nguồn sáng mà WB lúc chụp giả định: ảnh chụp dưới nguồn này thì không cần chỉnh gì.
    pub(crate) fn shot_light(self) -> Option<LightSource> {
        LightSource::from_gray(self.to_common([1.0; 3]))
    }

    /// `(temp, tint)` của recipe để một vật xám dưới `light` ra xám trung tính trong ảnh này.
    pub(crate) fn recipe_white(self, light: LightSource) -> Option<(f32, f32)> {
        neutral_to_temp_tint(mul_vec(&self.to_shot, light.gray()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sony A7 III: WB ban ngày thật, `as_shot` tuỳ ý.
    pub(crate) fn sony(as_shot: [f32; 3]) -> CameraWhite {
        CameraWhite {
            as_shot,
            daylight: [2.6715, 1.0, 1.3469],
            cam_to_srgb: [[1.86, -0.72, -0.14], [-0.19, 1.62, -0.43], [0.02, -0.53, 1.51]],
        }
    }

    /// Cùng một ngọn đèn, hai WB khác nhau trên máy: nguồn sáng suy ra là một.
    #[test]
    fn light_source_does_not_depend_on_camera_white_balance() {
        let light = LightSource {
            mired: 220.0,
            tint: 6.0,
        };
        for as_shot in [[2.6715, 1.0, 1.3469], [1.9, 1.0, 2.2], [2.4, 1.0, 1.6]] {
            let frame = sony(as_shot).frame();
            // Vật xám dưới đèn này, nhìn qua ảnh làm việc có WB `as_shot`.
            let seen = mul_vec(&frame.to_shot, light.gray());
            let back = LightSource::from_gray(frame.to_common(seen)).expect("màu nguồn sáng");
            assert!((back.mired - light.mired).abs() < 0.1, "{as_shot:?}: {back:?}");
            assert!((back.tint - light.tint).abs() < 0.1, "{as_shot:?}: {back:?}");
        }
    }

    /// Chụp đúng WB của nguồn sáng thì recipe không phải chỉnh gì (6500 K, tint 0).
    #[test]
    fn matching_white_balance_needs_no_correction() {
        let frame = sony([2.1, 1.0, 1.9]).frame();
        let shot = frame.shot_light().expect("WB hợp lệ");
        let (temp, tint) = frame.recipe_white(shot).expect("nguồn sáng thật");
        assert!(
            (temp - 6500.0).abs() < 10.0 && tint.abs() < 0.2,
            "{temp} K, tint {tint}"
        );
    }

    /// Đèn vàng hơn WB lúc chụp thì temp của recipe phải thấp hơn 6500 (kéo ảnh về lạnh).
    #[test]
    fn warmer_light_lowers_the_recipe_temperature() {
        let frame = sony([2.6715, 1.0, 1.3469]).frame();
        let shot = frame.shot_light().expect("WB ban ngày");
        let warm = LightSource {
            mired: shot.mired + 60.0,
            ..shot
        };
        let (temp, _) = frame.recipe_white(warm).expect("nguồn sáng thật");
        assert!(temp < 5200.0, "{temp}");
    }

    #[test]
    fn broken_headers_fall_back_to_identity() {
        let broken = CameraWhite {
            as_shot: [0.0, 1.0, f32::NAN],
            ..CameraWhite::SRGB
        };
        assert_eq!(broken.frame().to_common([0.2, 0.3, 0.4]), [0.2, 0.3, 0.4]);
    }
}
