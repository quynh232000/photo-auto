//! Bộ thực thi CPU của pipeline màu theo thứ tự cố định 05-pipeline-spec §2 & ADR-03:
//!
//! 1. Input: điểm ảnh Rec.2020 tuyến tính (`f32`).
//! 2. Bước 2 + 3: nhân ma trận gộp WB (Bradford) × Exposure (`2^EV`).
//! 3. Bước 5: Contrast `0.18 · 2^(k · log2(x / 0.18))` với `k = 1 + contrast / 200`.
//! 4. Bước 6: Tone map Reinhard mở rộng (chạm 1.0 tại x = 16) → Rec.2020→Rec.709 tuyến tính
//!    → cắt `[0, 1]` → gamma `1 / 2.4`.
//! 5. Bước 7–10: tra LUT nướng 65³ bằng nội suy tứ diện (ADR-03).
//! 6. Bước 12: gamma `2.4` → sRGB OETF từng đoạn.

use crate::delta_e::linear_to_srgb;
use crate::lut::{Lut3D, bake_display_lut};
use crate::matrix::{Mat3, REC2020_TO_SRGB, mul_vec, wb_exposure_matrix};
use crate::recipe::EditRecipe;
use rayon::prelude::*;

/// Điểm trắng tối đa của hàm Reinhard mở rộng (x = 16 → y = 1).
const REINHARD_WHITE: f32 = 16.0;
const REINHARD_WHITE_SQ: f32 = REINHARD_WHITE * REINHARD_WHITE;

/// Pipeline màu đã chuẩn bị sẵn (ma trận WB/EV + LUT 65³ nướng sẵn cho bước 7–10).
#[derive(Debug, Clone)]
pub struct ColorPipeline {
    /// Ma trận gộp bước 2 (WB Bradford) + bước 3 (Exposure) trên Rec.2020 tuyến tính.
    wb_exp_mat: Mat3,
    /// Hệ số tương phản `k = 1 + contrast / 200`.
    contrast_k: f32,
    /// LUT 3D 65³ nướng sẵn các bước 7–10 (ADR-03).
    baked_lut: Lut3D,
}

impl ColorPipeline {
    /// Dựng pipeline từ [`EditRecipe`] và LUT sáng tạo tuỳ chọn (nướng LUT 65³ bằng `rayon`).
    pub fn build(recipe: &EditRecipe, creative_lut: Option<&Lut3D>) -> Self {
        let wb_exp_mat = wb_exposure_matrix(recipe.effective_temp(), recipe.effective_tint(), recipe.effective_ev());
        let contrast_k = 1.0 + recipe.basic.contrast / 200.0;
        let baked_lut = bake_display_lut(recipe, creative_lut);
        Self {
            wb_exp_mat,
            contrast_k,
            baked_lut,
        }
    }

    /// Ma trận gộp WB + Exposure đang dùng (hữu ích khi kiểm chứng khớp với GLSL).
    pub fn wb_exposure_matrix(&self) -> &Mat3 {
        &self.wb_exp_mat
    }

    /// LUT hiển thị 65³ đã nướng (bước 7–10).
    pub fn baked_lut(&self) -> &Lut3D {
        &self.baked_lut
    }

    /// Xử lý một điểm ảnh Rec.2020 tuyến tính → sRGB `[0, 1]`.
    #[inline]
    pub fn process_pixel(&self, rec2020_rgb: [f32; 3]) -> [f32; 3] {
        // Bước 2 + 3: WB + Exposure.
        let mut c = mul_vec(&self.wb_exp_mat, rec2020_rgb);

        // Bước 5: Contrast quanh mức xám trung tính 0.18 (cắt âm về 0 trước khi lấy log2).
        for v in &mut c {
            let x = v.max(0.0);
            *v = if (self.contrast_k - 1.0).abs() > 1e-6 && x > 0.0 {
                0.18 * (self.contrast_k * (x / 0.18).log2()).exp2()
            } else {
                x
            };
        }

        // Bước 6: Reinhard mở rộng từng kênh (chạm 1.0 tại x = 16).
        for v in &mut c {
            let x = v.max(0.0);
            *v = (x * (1.0 + x / REINHARD_WHITE_SQ)) / (1.0 + x);
        }

        // Chuyển Rec.2020 tuyến tính → Rec.709 tuyến tính, cắt [0, 1], mã hoá gamma 1/2.4.
        let rec709_lin = mul_vec(&REC2020_TO_SRGB, c);
        let display_g24 = [
            rec709_lin[0].clamp(0.0, 1.0).powf(1.0 / 2.4),
            rec709_lin[1].clamp(0.0, 1.0).powf(1.0 / 2.4),
            rec709_lin[2].clamp(0.0, 1.0).powf(1.0 / 2.4),
        ];

        // Bước 7–10: tra LUT 65³ nướng sẵn bằng nội suy tứ diện.
        let graded = self.baked_lut.sample_tetrahedral(display_g24);

        // Bước 12: Rec.709 gamma 2.4 → tuyến tính → sRGB OETF từng đoạn.
        [
            linear_to_srgb(graded[0].clamp(0.0, 1.0).powf(2.4)),
            linear_to_srgb(graded[1].clamp(0.0, 1.0).powf(2.4)),
            linear_to_srgb(graded[2].clamp(0.0, 1.0).powf(2.4)),
        ]
    }

    /// Xử lý song song một bộ đệm ảnh RGB Rec.2020 tuyến tính (`3 * pixels` phần tử `f32`)
    /// sang bộ đệm sRGB 8-bit (`3 * pixels` byte `u8`).
    ///
    /// # Panics
    /// Khi `src_rgb_f32.len() != dst_srgb_u8.len()` hoặc độ dài không chia hết cho 3.
    pub fn process_rgb_buffer_u8(&self, src_rgb_f32: &[f32], dst_srgb_u8: &mut [u8]) {
        assert_eq!(src_rgb_f32.len(), dst_srgb_u8.len());
        assert_eq!(src_rgb_f32.len() % 3, 0);

        src_rgb_f32
            .par_chunks_exact(3)
            .zip(dst_srgb_u8.par_chunks_exact_mut(3))
            .for_each(|(src, dst)| {
                let out = self.process_pixel([src[0], src[1], src[2]]);
                dst[0] = (out[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                dst[1] = (out[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                dst[2] = (out[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::ToneCurveLut;
    use crate::delta_e::delta_e_srgb;
    use crate::lut::eval_display_steps_7_to_10;
    use crate::recipe::HslBand;

    #[test]
    fn identity_recipe_keeps_black_and_maps_midgray_smoothly() {
        let pipe = ColorPipeline::build(&EditRecipe::default(), None);
        let black = pipe.process_pixel([0.0, 0.0, 0.0]);
        assert!(black.iter().all(|&v| v < 1e-4));

        let mid = pipe.process_pixel([0.18, 0.18, 0.18]);
        assert!((mid[0] - mid[1]).abs() < 1e-3);
        assert!((mid[1] - mid[2]).abs() < 1e-3);
        assert!(mid[0] > 0.3 && mid[0] < 0.6);
    }

    #[test]
    fn baked_lut_matches_direct_eval_within_adr03_budget() {
        let mut recipe = EditRecipe::default();
        recipe.basic.contrast = 15.0;
        recipe.basic.vibrance = 20.0;
        recipe.hsl.orange = HslBand {
            h: -6.0,
            s: -10.0,
            l: 8.0,
        };
        recipe.hsl.green = HslBand {
            h: 10.0,
            s: -15.0,
            l: -5.0,
        };

        let pipe = ColorPipeline::build(&recipe, None);
        let curve = ToneCurveLut::from_curve(&recipe.tone_curve);

        let mut sum_de = 0.0f32;
        let mut count = 0usize;
        for r in (0..=8).map(|i| i as f32 / 8.0) {
            for g in (0..=8).map(|i| i as f32 / 8.0) {
                for b in (0..=8).map(|i| i as f32 / 8.0) {
                    let direct_g24 = eval_display_steps_7_to_10([r, g, b], &curve, &recipe, None);
                    let baked_g24 = pipe.baked_lut().sample_tetrahedral([r, g, b]);
                    let direct_srgb = [
                        linear_to_srgb(direct_g24[0].powf(2.4)),
                        linear_to_srgb(direct_g24[1].powf(2.4)),
                        linear_to_srgb(direct_g24[2].powf(2.4)),
                    ];
                    let baked_srgb = [
                        linear_to_srgb(baked_g24[0].powf(2.4)),
                        linear_to_srgb(baked_g24[1].powf(2.4)),
                        linear_to_srgb(baked_g24[2].powf(2.4)),
                    ];
                    sum_de += delta_e_srgb(direct_srgb, baked_srgb);
                    count += 1;
                }
            }
        }
        let mean_de = sum_de / count as f32;
        assert!(mean_de < 0.1, "ΔE2000 TB của LUT 65³ quá lớn: {mean_de}");
    }
}
