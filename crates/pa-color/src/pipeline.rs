//! Bộ thực thi CPU của pipeline màu theo thứ tự cố định 05-pipeline-spec §2 & ADR-03:
//!
//! 1. Input: điểm ảnh Rec.2020 tuyến tính (`f32`).
//! 2. Bước 2 + 3: nhân ma trận gộp WB (Bradford) × Exposure (`2^EV`, EV gồm nền phơi sáng của ảnh).
//! 3. Bước 4: Highlights / Shadows cục bộ và Độ trong (nếu có, xem [`Self::local_tone`](ColorPipeline::local_tone)),
//!    rồi chỉnh từng vùng (module `local`, cũng cần vị trí), rồi Whites / Blacks theo từng kênh (module `zones`).
//! 4. Bước 5 + 6: Contrast và tone map theo engine của recipe (module `tone`) → Rec.2020→Rec.709
//!    tuyến tính → cắt `[0, 1]` → gamma `1 / 2.4`.
//! 5. Bước 7–10: tra LUT nướng 65³ bằng nội suy tứ diện (ADR-03).
//! 6. Bước 12: gamma `2.4` → sRGB OETF từng đoạn.
//!
//! Highlights / Shadows cần biết **vị trí** điểm ảnh nên không nằm trong các hàm xử lý điểm ảnh của
//! [`ColorPipeline`]: bên gọi nhân hệ số cục bộ vào điểm ảnh đầu vào trước ([`LocalTone::apply`]),
//! như [`ColorPipeline::process_image_u8`] làm.
//!
//! **Hot path (Phase 2):** các hàm một biến (Whites/Blacks + bước 5+6 gộp, gamma `1/2.4`, bước 12) được nướng
//! sẵn thành [`TransferLut`]: bảng tra đánh chỉ số bằng bit của số `f32` (mũ + 10 bit đầu của
//! phần định trị), tức 1024 mẫu mỗi quãng tám, nội suy tuyến tính. Sai số tương đối ~1e-7,
//! không thấy được ở 8/16-bit, nhưng bỏ được 9 `powf` + 3 `log2`/`exp2` mỗi điểm ảnh.
//! Bản tính trực tiếp vẫn giữ ở [`ColorPipeline::process_pixel_exact`] để kiểm chứng.

use crate::delta_e::linear_to_srgb;
use crate::effects::Grain;
use crate::local::LocalAdjust;
use crate::lut::{Lut3D, bake_display_lut};
use crate::matrix::{Mat3, REC2020_TO_SRGB, mul_mat, mul_vec, wb_exposure_matrix};
use crate::recipe::{ColorGrade, EditRecipe, HslAdjust, LutRef, ToneCurve};
use crate::tone::ToneMap;
use crate::zones::{Endpoints, LocalTone, ToneMask};
use rayon::prelude::*;
use std::sync::{Arc, Mutex, PoisonError};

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
    /// `f(0)`: khác 0 khi Blacks nâng điểm đen.
    pub(crate) at_zero: f32,
    /// `(f(2^-24) − f(0)) / 2^-24`: hệ số tuyến tính cho `x` rất nhỏ.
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
        let at_zero = f(0.0);
        Self {
            table,
            min_bits,
            max_x,
            at_zero,
            low_slope: (f(min_x) - at_zero) / min_x,
        }
    }

    /// Tra `f(x)`; `exact` dùng cho `x > 2^max_exp`.
    #[inline]
    pub(crate) fn eval(&self, x: f32, exact: impl Fn(f32) -> f32) -> f32 {
        let bits = x.to_bits();
        if x <= 0.0 || bits < self.min_bits {
            return x.max(0.0) * self.low_slope + self.at_zero;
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

/// Các phép sáng một biến theo từng kênh, từ sau Highlights / Shadows tới trước gamma: Whites /
/// Blacks (bước 4), Contrast và tone map (bước 5–6).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChannelTone {
    /// Whites / Blacks.
    endpoints: Endpoints,
    /// Contrast + tone map.
    map: ToneMap,
}

impl ChannelTone {
    /// Tính trực tiếp cho một kênh scene-linear (âm coi như 0).
    #[inline]
    pub(crate) fn eval(&self, x: f32) -> f32 {
        self.map.eval(self.endpoints.eval(x))
    }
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
    /// Highlights, Shadows, Độ trong (−100..=100), để dựng [`LocalTone`].
    local: [f32; 3],
    /// Tổng EV của bước 3.
    ev: f32,
    /// Whites / Blacks + Contrast + tone map theo từng kênh.
    pub(crate) tone: ChannelTone,
    /// LUT 3D 65³ nướng sẵn các bước 7–10 (ADR-03).
    pub(crate) baked_lut: Arc<Lut3D>,
    /// Bảng tra của [`Self::tone`], miền `[2^-24, 2^12]`.
    pub(crate) tone_lut: TransferLut,
    /// Bảng tra gamma `1/2.4`, miền `[2^-24, 2]` (đầu vào đã cắt ≤ 1).
    pub(crate) gamma_lut: TransferLut,
    /// Bảng tra bước 12, miền `[2^-24, 2]` (đầu vào đã cắt ≤ 1).
    pub(crate) output_lut: TransferLut,
}

impl ColorPipeline {
    /// Dựng pipeline cho một ảnh (nướng LUT 65³ bằng `rayon`, lập ba bảng hàm truyền ~ 85 nghìn mẫu,
    /// tổng cỡ vài ms).
    ///
    /// - `recipe`: công thức chỉnh; engine lấy theo `engine_version` của nó.
    /// - `baseline_ev`: nền phơi sáng của **ảnh** (EV, xem [`EditRecipe::exposure_with_baseline`]); recipe
    ///   engine 1 bỏ qua.
    /// - `creative_lut`: LUT sáng tạo mà `recipe.lut_ref` trỏ tới, nếu có.
    pub fn build(recipe: &EditRecipe, baseline_ev: f32, creative_lut: Option<&Lut3D>) -> Self {
        let baked_lut = Arc::new(bake_display_lut(recipe, creative_lut));
        // Miền tới 2 (không phải 1): đầu vào bị cắt về đúng 1.0 (cháy sáng, màu bão hoà) vẫn
        // tra bảng, trúng đúng mốc f(1), thay vì rơi vào nhánh `powf` chậm.
        let (gamma, output) = (TransferLut::build(1, gamma_exact), TransferLut::build(1, output_exact));
        Self::assemble(recipe, baseline_ev, baked_lut, gamma, output)
    }

    /// Ghép pipeline từ phần dùng chung được (LUT hiển thị, hai bảng cố định) và phần riêng của ảnh.
    fn assemble(
        recipe: &EditRecipe,
        baseline_ev: f32,
        baked_lut: Arc<Lut3D>,
        gamma_lut: TransferLut,
        output_lut: TransferLut,
    ) -> Self {
        let engine = recipe.engine();
        let ev = recipe.exposure_with_baseline(baseline_ev);
        let wb_exp_mat = wb_exposure_matrix(recipe.effective_temp(), recipe.effective_tint(), ev);
        let tone = ChannelTone {
            endpoints: Endpoints::new(engine, recipe.basic.whites, recipe.basic.blacks),
            map: ToneMap::new(engine, ev, recipe.basic.contrast),
        };
        Self {
            wb_exp_mat,
            local: [recipe.basic.highlights, recipe.basic.shadows, recipe.effects.clarity],
            ev,
            tone,
            baked_lut,
            tone_lut: TransferLut::build(12, |x| tone.eval(x)),
            gamma_lut,
            output_lut,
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

    /// Phép Highlights / Shadows và Độ trong của recipe này, hoặc `None` nếu cả ba bằng 0 (khi đó không cần
    /// dựng [`ToneMask`]).
    ///
    /// `input_to_rec2020`: ma trận từ không gian của điểm ảnh sẽ đưa vào [`LocalTone::apply`]
    /// (ví dụ camera RGB đã WB as-shot) sang Rec.2020 tuyến tính, cùng ma trận đưa cho
    /// [`Self::fused_input_matrix`].
    pub fn local_tone(&self, input_to_rec2020: &Mat3) -> Option<LocalTone> {
        LocalTone::new(self.local, self.ev, input_to_rec2020)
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
    ///
    /// Không gồm Highlights / Shadows: nhân hệ số cục bộ vào `rgb` trước nếu recipe có dùng.
    #[inline]
    pub fn process_with_matrix(&self, fused: &Mat3, rgb: [f32; 3]) -> [f32; 3] {
        // Bước 2 + 3 (+ ma trận đầu vào), rồi Whites/Blacks và bước 5 + 6 theo từng kênh.
        let c = mul_vec(fused, rgb).map(|v| self.tone_lut.eval(v, |x| self.tone.eval(x)));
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
        let c = mul_vec(&self.wb_exp_mat, rec2020_rgb).map(|v| self.tone.eval(v));
        let g24 = mul_vec(&REC2020_TO_SRGB, c).map(gamma_exact);
        self.baked_lut.sample_tetrahedral(g24).map(output_exact)
    }

    /// Xử lý song song cả một ảnh RGB Rec.2020 tuyến tính sang sRGB 8-bit, đủ mọi bước kể cả
    /// Highlights / Shadows. Cho ra đúng ảnh mà preview GPU vẽ từ cùng ảnh làm việc và cùng `mask`. Khử nhiễu và chỉnh da
    /// phải làm trên `src` trước.
    ///
    /// - `width`: số điểm mỗi hàng; `src` xếp theo hàng, 3 `f32` mỗi điểm.
    /// - `mask`: mask của chính ảnh này (chỉ được đọc khi recipe có Highlights / Shadows).
    /// - `areas`: các vùng chỉnh riêng của recipe trên ảnh này, `None` = không có.
    /// - `grain`: hạt phim, `None` = không có.
    /// - `dst`: 3 byte mỗi điểm.
    ///
    /// # Panics
    /// Khi `src.len() != dst.len()` hoặc độ dài không chia hết cho `3 · width`.
    pub fn process_image_u8(
        &self,
        width: usize,
        src: &[f32],
        mask: &ToneMask,
        areas: Option<&LocalAdjust<'_>>,
        grain: Option<&Grain>,
        dst: &mut [u8],
    ) {
        assert_eq!(src.len(), dst.len());
        let row_len = width * 3;
        assert_eq!(src.len() % row_len, 0);
        let height = src.len() / row_len;
        let local = self.local_tone(&IDENTITY);
        src.par_chunks_exact(row_len)
            .zip(dst.par_chunks_exact_mut(row_len))
            .enumerate()
            .for_each(|(y, (src, dst))| {
                let mut px = src.as_chunks::<3>().0.to_vec();
                if let Some(local) = &local {
                    let v = (y as f32 + 0.5) / height as f32;
                    let coeffs: Vec<[f32; 2]> = (0..width)
                        .map(|x| mask.sample((x as f32 + 0.5) / width as f32, v))
                        .collect();
                    local.apply(&mut px, &coeffs);
                }
                if let Some(areas) = areas {
                    for (x, p) in px.iter_mut().enumerate() {
                        *p = mul_vec(&self.wb_exp_mat, *p);
                        areas.apply(p, [(x as f32 + 0.5) / width as f32, (y as f32 + 0.5) / height as f32]);
                    }
                }
                let fused = if areas.is_some() { &IDENTITY } else { &self.wb_exp_mat };
                self.process_batch_with_matrix(fused, &mut px);
                if let Some(grain) = grain {
                    for (x, p) in px.iter_mut().enumerate() {
                        grain.apply(p, [(x as f32 + 0.5) / width as f32, (y as f32 + 0.5) / height as f32]);
                    }
                }
                for (d, p) in dst.iter_mut().zip(px.iter().flatten()) {
                    *d = (p.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                }
            });
    }
}

/// Phần của recipe quyết định LUT hiển thị (bước 7–10), cùng việc LUT sáng tạo có mặt hay không.
#[derive(Debug, Clone, PartialEq)]
struct DisplayKey {
    tone_curve: ToneCurve,
    hsl: HslAdjust,
    vibrance: f32,
    saturation: f32,
    grade: ColorGrade,
    lut_ref: Option<LutRef>,
    has_lut: bool,
}

/// Dựng pipeline cho **nhiều ảnh** mà chỉ nướng LUT hiển thị một lần cho mỗi cách chỉnh màu: ảnh cùng preset
/// thường chỉ khác phơi sáng và cân bằng trắng. Dùng chung được giữa các luồng.
///
/// Giữ mọi LUT đã nướng (~3,3 MB mỗi cách chỉnh) tới khi bị huỷ, nên chỉ tạo cho một lượt việc.
#[derive(Debug, Default)]
pub struct PipelineCache {
    known: Mutex<Vec<(DisplayKey, ColorPipeline)>>,
}

impl PipelineCache {
    /// Cho đúng kết quả của [`ColorPipeline::build`]. Các LUT sáng tạo có cùng `lut_ref.hash` phải là một LUT.
    pub fn build(&self, recipe: &EditRecipe, baseline_ev: f32, creative_lut: Option<&Lut3D>) -> ColorPipeline {
        let key = DisplayKey {
            tone_curve: recipe.tone_curve.clone(),
            hsl: recipe.hsl.clone(),
            vibrance: recipe.basic.vibrance,
            saturation: recipe.basic.saturation,
            grade: recipe.grade,
            lut_ref: recipe.lut_ref.clone(),
            has_lut: creative_lut.is_some(),
        };
        let lock = || self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let known = lock().iter().find(|(k, _)| *k == key).map(|(_, p)| p.clone());
        if let Some(p) = known {
            return ColorPipeline::assemble(recipe, baseline_ev, p.baked_lut, p.gamma_lut, p.output_lut);
        }
        // Không giữ khoá lúc nướng: nướng chạy trên rayon, giữ khoá thì luồng đang chờ có thể khoá chết chính nó.
        // Hai luồng cùng nướng một LUT chỉ tốn thêm công.
        let built = ColorPipeline::build(recipe, baseline_ev, creative_lut);
        lock().push((key, built.clone()));
        built
    }
}

/// Ma trận đơn vị (điểm ảnh đã ở Rec.2020 tuyến tính).
const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delta_e::delta_e_srgb;
    use crate::lut::DisplaySteps;
    use crate::recipe::{GradeZone, HslBand};

    /// Nền phơi sáng của ảnh dùng trong test (EV).
    const BASELINE: f32 = 1.2;

    /// Lấy từ cache cho đúng hình như dựng mới, kể cả khi chỉ một trường của recipe đổi.
    #[test]
    fn cached_pipelines_match_fresh_ones() {
        let cache = PipelineCache::default();
        let lut = Lut3D::identity(5);
        let edits: [fn(&mut EditRecipe); 10] = [
            |_| {},
            |r| r.basic.exposure = 0.7,
            |r| r.basic.temp_offset = 900.0,
            |r| r.basic.contrast = 40.0,
            |r| r.basic.whites = -30.0,
            |r| r.basic.saturation = 50.0,
            |r| r.hsl.red.h = 60.0,
            |r| r.tone_curve.parametric.l = 40.0,
            |r| r.tone_curve.points_red = vec![[0.0, 0.1], [1.0, 1.0]],
            |r| r.grade.midtones.s = 30.0,
        ];
        for edit in edits {
            for (engine, lut) in engines().into_iter().zip([None, Some(&lut)]) {
                let mut recipe = engine;
                edit(&mut recipe);
                for baseline in [BASELINE, 0.0] {
                    let fresh = ColorPipeline::build(&recipe, baseline, lut);
                    let cached = cache.build(&recipe, baseline, lut);
                    for rgb in [[0.02, 0.01, 0.03], [0.3, 0.18, 0.1], [2.0, 1.0, 0.4]] {
                        assert_eq!(cached.process_pixel(rgb), fresh.process_pixel(rgb));
                    }
                }
            }
        }
        assert_eq!(cache.known.lock().expect("khoá").len(), 12);
    }

    /// Recipe mặc định của từng engine còn hỗ trợ.
    fn engines() -> [EditRecipe; 2] {
        ["1.0.0", "2.0.0"].map(|version| EditRecipe {
            engine_version: version.to_owned(),
            ..EditRecipe::default()
        })
    }

    #[test]
    fn fast_path_matches_exact_within_16bit() {
        for mut recipe in engines() {
            recipe.basic.contrast = 35.0;
            recipe.basic.exposure = 0.7;
            recipe.basic.temp_offset = 900.0;
            check_fast_path(&recipe);
            for (whites, blacks) in [(60.0, 80.0), (-70.0, -90.0)] {
                recipe.basic.whites = whites;
                recipe.basic.blacks = blacks;
                check_fast_path(&recipe);
            }
        }
    }

    /// Recipe đã lưu ở engine 1 phải ra đúng ảnh cũ: không nền phơi sáng, Reinhard như trước.
    #[test]
    fn engine_one_recipes_ignore_the_baseline() {
        let [old, new] = engines();
        let at = |r: &EditRecipe, baseline| ColorPipeline::build(r, baseline, None).process_pixel_exact([0.18; 3])[1];
        let reinhard = 0.18 * (1.0 + 0.18 / 256.0) / 1.18;
        assert!((at(&old, 1.2) - linear_to_srgb(reinhard)).abs() < 1e-4);
        assert_eq!(at(&old, 1.2), at(&old, 0.0));
        // Engine 2: nền kéo xám cảm biến 0,18 / 2^1,2 về đúng xám trung tính.
        let sensor = [0.18 / BASELINE.exp2(); 3];
        let shown = ColorPipeline::build(&new, BASELINE, None).process_pixel_exact(sensor)[1];
        assert!((shown - linear_to_srgb(0.18)).abs() < 1e-3, "{shown}");
        // Điểm cảm biến bão hoà ra trắng, kể cả khi tăng phơi sáng.
        for exposure in [0.0, 1.5] {
            let mut r = new.clone();
            r.basic.exposure = exposure;
            let white = ColorPipeline::build(&r, BASELINE, None).process_pixel_exact([1.0; 3]);
            assert!(white.iter().all(|&v| v > 0.999), "{white:?}");
        }
    }

    /// So đường bảng tra với bản tính trực tiếp trên 200 nghìn màu và vài giá trị biên.
    fn check_fast_path(recipe: &EditRecipe) {
        let pipe = ColorPipeline::build(recipe, BASELINE, None);
        // LCG tất định: cường độ log-uniform 2^-20 … 2^10, cộng vài giá trị biên.
        let mut state = 0x1234_5678_9abc_def0u64;
        let mut next = || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (state >> 40) as f32 / (1u64 << 24) as f32
        };
        // Sai lệch lớn nhất, tách theo vùng: bình thường (kênh ≤ 16, quá mọi mức cảm biến ghi được) và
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

    /// Highlights kéo nửa sáng xuống, Shadows nâng nửa tối lên, và mỗi thanh không đụng nửa kia.
    #[test]
    fn process_image_applies_highlights_and_shadows_locally() {
        let (w, h) = (200, 100);
        let src: Vec<f32> = (0..w * h)
            .flat_map(|i| [if i % w < w / 2 { 0.01f32 } else { 0.7 }; 3])
            .collect();
        let mask = ToneMask::build(w, h, |x, y| src[(y * w + x) * 3]);
        let render = |highlights, shadows| {
            let mut recipe = EditRecipe::default();
            recipe.basic.highlights = highlights;
            recipe.basic.shadows = shadows;
            let mut out = vec![0u8; src.len()];
            ColorPipeline::build(&recipe, BASELINE, None).process_image_u8(w, &src, &mask, None, None, &mut out);
            let at = |x: usize| i32::from(out[(50 * w + x) * 3]);
            (at(20), at(180))
        };
        let (dark, bright) = render(0.0, 0.0);
        let (d, b) = render(-100.0, 0.0);
        assert!(b < bright - 25 && (d - dark).abs() <= 1, "highlights: {d} {b}");
        let (d, b) = render(0.0, 100.0);
        assert!(d > dark + 20 && (b - bright).abs() <= 1, "shadows: {d} {b}");
    }

    #[test]
    fn identity_recipe_keeps_black_and_maps_midgray_smoothly() {
        let pipe = ColorPipeline::build(&EditRecipe::default(), BASELINE, None);
        let black = pipe.process_pixel([0.0, 0.0, 0.0]);
        assert!(black.iter().all(|&v| v < 1e-4));

        let mid = pipe.process_pixel([0.18 / BASELINE.exp2(); 3]);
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
        recipe.grade.shadows = GradeZone {
            h: 220.0,
            s: 20.0,
            l: 10.0,
        };
        recipe.grade.highlights.h = 45.0;
        recipe.grade.highlights.s = 15.0;

        let pipe = ColorPipeline::build(&recipe, BASELINE, None);
        let direct = DisplaySteps::new(&recipe, None);

        let mut sum_de = 0.0f32;
        let mut count = 0usize;
        for r in (0..=8).map(|i| i as f32 / 8.0) {
            for g in (0..=8).map(|i| i as f32 / 8.0) {
                for b in (0..=8).map(|i| i as f32 / 8.0) {
                    let direct_g24 = direct.eval([r, g, b]);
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
