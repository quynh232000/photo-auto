//! Bộ thực thi CPU của pipeline màu theo thứ tự cố định 05-pipeline-spec §2 & ADR-03:
//!
//! 1. Input: điểm ảnh Rec.2020 tuyến tính (`f32`).
//! 2. Bước 2 + 3: nhân ma trận gộp WB (Bradford) × Exposure (`2^EV`).
//! 3. Bước 5: Contrast `0.18 · 2^(k · log2(x / 0.18))` với `k = 1 + contrast / 200`.
//! 4. Bước 6: Tone map Reinhard mở rộng (chạm 1.0 tại x = 16) → Rec.2020→Rec.709 tuyến tính
//!    → cắt `[0, 1]` → gamma `1 / 2.4`.
//! 5. Bước 7–10: tra LUT nướng 65³ bằng nội suy tứ diện (ADR-03).
//! 6. Bước 12: gamma `2.4` → sRGB OETF từng đoạn.
//!
//! **Hot path (Phase 2):** các hàm một biến (bước 5+6 gộp, gamma `1/2.4`, bước 12) được nướng
//! sẵn thành [`TransferLut`]: bảng tra đánh chỉ số bằng bit của số `f32` (mũ + 10 bit đầu của
//! phần định trị), tức 1024 mẫu mỗi quãng tám, nội suy tuyến tính. Sai số tương đối ~1e-7,
//! không thấy được ở 8/16-bit, nhưng bỏ được 9 `powf` + 3 `log2`/`exp2` mỗi điểm ảnh.
//! Bản tính trực tiếp vẫn giữ ở [`ColorPipeline::process_pixel_exact`] để kiểm chứng.

use crate::delta_e::linear_to_srgb;
use crate::lut::{Lut3D, bake_display_lut};
use crate::matrix::{Mat3, REC2020_TO_SRGB, mul_mat, mul_vec, wb_exposure_matrix};
use crate::recipe::EditRecipe;
use rayon::prelude::*;

/// Điểm trắng tối đa của hàm Reinhard mở rộng (x = 16 → y = 1).
const REINHARD_WHITE: f32 = 16.0;
const REINHARD_WHITE_SQ: f32 = REINHARD_WHITE * REINHARD_WHITE;

/// Số bit định trị dùng làm chỉ số trong một quãng tám của [`TransferLut`] (1024 mẫu/quãng tám).
const LUT_MANTISSA_BITS: u32 = 10;
/// Quãng tám thấp nhất được lập bảng (`2^-24`): dưới mức này coi hàm là tuyến tính qua gốc.
const LUT_MIN_EXP: i32 = -24;

/// Bảng tra một hàm một biến `f: [0, ∞) → ℝ` trên khoảng `[2^-24, 2^max_exp]`.
///
/// Chỉ số lấy thẳng từ bit `f32`: `(bits(x) − bits(2^-24)) >> (23 − 10)`, phần bit còn lại là
/// hệ số nội suy. Vì trong một quãng tám phần định trị tỉ lệ tuyến tính với `x`, đây là nội suy
/// tuyến tính đúng nghĩa theo `x`, với bước lưới tương đối `2^-10`.
#[derive(Debug, Clone)]
pub(crate) struct TransferLut {
    /// Giá trị hàm tại các mốc (thêm một mốc cuối để nội suy).
    pub(crate) table: Vec<f32>,
    /// Bit của `2^-24`.
    pub(crate) min_bits: u32,
    /// `2^max_exp`: trên ngưỡng này gọi hàm trực tiếp (hiếm, chỉ vùng cháy sáng cực mạnh).
    pub(crate) max_x: f32,
    /// `f(2^-24) / 2^-24`: hệ số tuyến tính cho `x` rất nhỏ.
    pub(crate) low_slope: f32,
}

impl TransferLut {
    /// Lập bảng cho `f` trên `[2^-24, 2^max_exp]`.
    fn build(max_exp: i32, f: impl Fn(f32) -> f32) -> Self {
        let min_x = (LUT_MIN_EXP as f32).exp2();
        let min_bits = min_x.to_bits();
        let max_x = (max_exp as f32).exp2();
        let steps = ((max_exp - LUT_MIN_EXP) as usize) << LUT_MANTISSA_BITS;
        let shift = 23 - LUT_MANTISSA_BITS;
        let table = (0..=steps)
            .map(|i| f(f32::from_bits(min_bits + ((i as u32) << shift))))
            .collect();
        Self {
            table,
            min_bits,
            max_x,
            low_slope: f(min_x) / min_x,
        }
    }

    /// Tra `f(x)`; `exact` dùng cho `x > 2^max_exp`.
    #[inline]
    pub(crate) fn eval(&self, x: f32, exact: impl Fn(f32) -> f32) -> f32 {
        let bits = x.to_bits();
        if x <= 0.0 || bits < self.min_bits {
            return x.max(0.0) * self.low_slope;
        }
        if x >= self.max_x {
            return exact(x);
        }
        let shift = 23 - LUT_MANTISSA_BITS;
        let off = bits - self.min_bits;
        let i = (off >> shift) as usize;
        let frac = (off & ((1 << shift) - 1)) as f32 * (1.0 / (1u32 << shift) as f32);
        let a = self.table[i];
        let b = self.table[i + 1];
        a + (b - a) * frac
    }
}

/// Bước 5 + 6 gộp cho một kênh: contrast quanh 0.18 rồi Reinhard mở rộng.
#[inline]
pub(crate) fn tone_exact(x: f32, contrast_k: f32) -> f32 {
    let x = x.max(0.0);
    let c = if (contrast_k - 1.0).abs() > 1e-6 && x > 0.0 {
        0.18 * (contrast_k * (x / 0.18).log2()).exp2()
    } else {
        x
    };
    (c * (1.0 + c / REINHARD_WHITE_SQ)) / (1.0 + c)
}

/// Gamma hiển thị `x^(1/2.4)` trên `[0, 1]`.
#[inline]
pub(crate) fn gamma_exact(x: f32) -> f32 {
    x.clamp(0.0, 1.0).powf(1.0 / 2.4)
}

/// Bước 12: Rec.709 gamma 2.4 → tuyến tính → sRGB OETF từng đoạn.
#[inline]
pub(crate) fn output_exact(x: f32) -> f32 {
    linear_to_srgb(x.clamp(0.0, 1.0).powf(2.4))
}

/// Pipeline màu đã chuẩn bị sẵn (ma trận WB/EV, bảng tra hàm truyền, LUT 65³ cho bước 7–10).
#[derive(Debug, Clone)]
pub struct ColorPipeline {
    /// Ma trận gộp bước 2 (WB Bradford) + bước 3 (Exposure) trên Rec.2020 tuyến tính.
    wb_exp_mat: Mat3,
    /// Hệ số tương phản `k = 1 + contrast / 200`.
    pub(crate) contrast_k: f32,
    /// LUT 3D 65³ nướng sẵn các bước 7–10 (ADR-03).
    pub(crate) baked_lut: Lut3D,
    /// Bảng tra bước 5 + 6 (contrast + Reinhard), miền `[2^-24, 2^12]`.
    pub(crate) tone_lut: TransferLut,
    /// Bảng tra gamma `1/2.4`, miền `[2^-24, 2]` (đầu vào đã cắt ≤ 1).
    pub(crate) gamma_lut: TransferLut,
    /// Bảng tra bước 12, miền `[2^-24, 2]` (đầu vào đã cắt ≤ 1).
    pub(crate) output_lut: TransferLut,
}

impl ColorPipeline {
    /// Dựng pipeline từ [`EditRecipe`] và LUT sáng tạo tuỳ chọn (nướng LUT 65³ bằng `rayon`,
    /// lập ba bảng hàm truyền ~ 85 nghìn mẫu, tổng cỡ vài ms).
    pub fn build(recipe: &EditRecipe, creative_lut: Option<&Lut3D>) -> Self {
        let wb_exp_mat = wb_exposure_matrix(recipe.effective_temp(), recipe.effective_tint(), recipe.effective_ev());
        let contrast_k = 1.0 + recipe.basic.contrast / 200.0;
        let baked_lut = bake_display_lut(recipe, creative_lut);
        Self {
            wb_exp_mat,
            contrast_k,
            baked_lut,
            tone_lut: TransferLut::build(12, |x| tone_exact(x, contrast_k)),
            // Miền tới 2 (không phải 1): đầu vào bị cắt về đúng 1.0 (cháy sáng, màu bão hoà) vẫn
            // tra bảng, trúng đúng mốc f(1), thay vì rơi vào nhánh `powf` chậm.
            gamma_lut: TransferLut::build(1, gamma_exact),
            output_lut: TransferLut::build(1, output_exact),
        }
    }

    /// Ma trận gộp WB + Exposure đang dùng (hữu ích khi kiểm chứng khớp với GLSL).
    pub fn wb_exposure_matrix(&self) -> &Mat3 {
        &self.wb_exp_mat
    }

    /// Ma trận gộp "không gian đầu vào → Rec.2020" với WB + Exposure, dùng cho
    /// [`Self::process_with_matrix`] để bớt một phép nhân ma trận mỗi điểm ảnh.
    /// `input_to_rec2020`: ma trận đầu vào (ví dụ camera → Rec.2020).
    pub fn fused_input_matrix(&self, input_to_rec2020: &Mat3) -> Mat3 {
        mul_mat(&self.wb_exp_mat, input_to_rec2020)
    }

    /// LUT hiển thị 65³ đã nướng (bước 7–10).
    pub fn baked_lut(&self) -> &Lut3D {
        &self.baked_lut
    }

    /// Xử lý một điểm ảnh Rec.2020 tuyến tính → sRGB `[0, 1]` (đường nhanh, bảng tra).
    #[inline]
    pub fn process_pixel(&self, rec2020_rgb: [f32; 3]) -> [f32; 3] {
        self.process_with_matrix(&self.wb_exp_mat, rec2020_rgb)
    }

    /// Như [`Self::process_pixel`] nhưng nhận ma trận đầu vào đã gộp WB + Exposure
    /// (từ [`Self::fused_input_matrix`]). Hot path của xuất full-size.
    #[inline]
    pub fn process_with_matrix(&self, fused: &Mat3, rgb: [f32; 3]) -> [f32; 3] {
        let k = self.contrast_k;
        // Bước 2 + 3 (+ ma trận đầu vào), rồi bước 5 + 6 theo từng kênh.
        let c = mul_vec(fused, rgb).map(|v| self.tone_lut.eval(v, |x| tone_exact(x, k)));
        // Rec.2020 → Rec.709 tuyến tính, cắt [0, 1], gamma 1/2.4.
        let g24 = mul_vec(&REC2020_TO_SRGB, c).map(|v| self.gamma_lut.eval(v.min(1.0), gamma_exact));
        // Bước 7–10: LUT 65³ nội suy tứ diện.
        let graded = self.baked_lut.sample_tetrahedral_unit(g24);
        // Bước 12.
        graded.map(|v| self.output_lut.eval(v.min(1.0), output_exact))
    }

    /// Xử lý **tại chỗ** một dãy điểm ảnh (cùng đầu vào với [`Self::process_with_matrix`]), kết
    /// quả trùng bit với gọi [`Self::process_with_matrix`] cho từng điểm. Hot path của xuất
    /// full-size: trên x86-64 có AVX2 (phát hiện lúc chạy) xử lý 8 điểm ảnh một lần
    /// (module `simd`), không có thì chạy bản vô hướng. Lô 32–256 điểm là vừa (nằm gọn trong L1).
    ///
    /// Khác biệt duy nhất với bản vô hướng: đầu vào `NaN` cho ra số hữu hạn thay vì panic
    /// (demosaic không bao giờ sinh `NaN`).
    pub fn process_batch_with_matrix(&self, fused: &Mat3, px: &mut [[f32; 3]]) {
        if crate::simd::process_batch(self, fused, px) {
            return;
        }
        for p in px {
            *p = self.process_with_matrix(fused, *p);
        }
    }

    /// Bản tính trực tiếp (không bảng tra) của [`Self::process_pixel`], dùng làm chuẩn trong test.
    pub fn process_pixel_exact(&self, rec2020_rgb: [f32; 3]) -> [f32; 3] {
        let c = mul_vec(&self.wb_exp_mat, rec2020_rgb).map(|v| tone_exact(v, self.contrast_k));
        let g24 = mul_vec(&REC2020_TO_SRGB, c).map(gamma_exact);
        self.baked_lut.sample_tetrahedral(g24).map(output_exact)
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
    fn fast_path_matches_exact_within_16bit() {
        let mut recipe = EditRecipe::default();
        recipe.basic.contrast = 35.0;
        recipe.basic.exposure = 0.7;
        recipe.basic.temp_offset = 900.0;
        let pipe = ColorPipeline::build(&recipe, None);
        // LCG tất định: cường độ log-uniform 2^-20 … 2^10, cộng vài giá trị biên.
        let mut state = 0x1234_5678_9abc_def0u64;
        let mut next = || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (state >> 40) as f32 / (1u64 << 24) as f32
        };
        // Sai lệch lớn nhất, tách theo vùng: bình thường (kênh ≤ 16, điểm trắng Reinhard) và
        // cháy sáng cực mạnh (ở đó ma trận Rec.2020 → 709 trừ hai số lớn, khuếch đại sai số).
        let mut worst_normal = 0.0f32;
        let mut worst_extreme = 0.0f32;
        let mut check = |px: [f32; 3]| {
            let fast = pipe.process_pixel(px);
            let exact = pipe.process_pixel_exact(px);
            let d = (0..3).map(|c| (fast[c] - exact[c]).abs()).fold(0.0f32, f32::max);
            if px.iter().all(|&v| v <= 16.0) {
                worst_normal = worst_normal.max(d);
            } else {
                worst_extreme = worst_extreme.max(d);
            }
        };
        for px in [
            [0.0; 3],
            [1e-9; 3],
            [0.18; 3],
            [1.0; 3],
            [16.0; 3],
            [5000.0, 0.0, 1.0],
            [-0.1, 0.5, 2.0],
        ] {
            check(px);
        }
        for _ in 0..200_000 {
            let level = (-20.0 + 30.0 * next()).exp2();
            check([next() * level, next() * level, next() * level]);
        }
        // Nửa bước 16-bit là 7.6e-6; nửa bước 8-bit là 2e-3.
        assert!(worst_normal < 4e-6, "sai lệch vùng thường: {worst_normal}");
        assert!(worst_extreme < 1e-4, "sai lệch vùng cháy sáng: {worst_extreme}");
    }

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
