//! `pa-color`: đặc tả và bản CPU của pipeline màu photo-auto (ADR-03, ADR-05, 05-pipeline-spec).
//!
//! Pipeline tuân theo thứ tự cố định:
//! - Bước 0 (phần màu): khôi phục vùng cháy sáng trên camera RGB đã nhân WB as-shot
//! - Bước 1: Camera RGB → Rec.2020 tuyến tính (`camera_to_rec2020`)
//! - Xoá vật thể: dán các miếng vá dựng sẵn ([`Patch`]) vào ảnh, trước mọi phép khác
//! - Khử nhiễu ([`Denoise`])
//! - Làm mịn da: nhân bản đồ da tính sẵn ([`SkinTone`]), trước cân bằng trắng
//! - Bước 2–3: White Balance (Planck/Kim 2002 + Bradford CAT) + Exposure (`2^EV`, gồm nền phơi sáng của ảnh)
//! - Bước 4: Highlights / Shadows cục bộ (guided filter), rồi chỉnh từng vùng ([`LocalAdjust`]), rồi Whites / Blacks theo từng kênh
//! - Bước 5–6: Contrast và tone map theo engine của recipe → Rec.709 gamma 2.4
//! - Bước 7–10: Tone Curve (tham số + spline Fritsch–Carlson, chung và từng kênh) + HSL 8 dải (OkLCh)
//!   + Vibrance/Sat + màu theo vùng sáng tối + Creative 3D LUT `.cube` — nướng thành LUT 3D 65³ tra nội suy tứ diện
//! - Bước 12: Rec.709 gamma 2.4 → sRGB OETF từng đoạn
//! - Hạt phim ([`Grain`])
//!
//! | Module | Nội dung |
//! |---|---|
//! | `recipe` | [`EditRecipe`] (schema v1), chuyển recipe engine cũ sang engine mới |
//! | `parts` | [`EditPart`]: mang từng phần chỉnh sửa sang ảnh khác (dán, áp cho nhiều ảnh, áp preset) |
//! | `tone` | bước 5–6: [`Engine`], [`ToneMap`] (hai thế hệ đường cong), nền phơi sáng mặc định |
//! | `matrix` | ma trận không gian màu, WB Bradford + Exposure và phép ngược của WB ([`neutral_to_temp_tint`]) |
//! | `highlight` | bước 0: [`HighlightRecovery`], vùng cháy ra trắng trung tính thay vì ám hồng |
//! | `zones` | bước 4: [`ToneMask`] (mask luminance), [`LocalTone`] (Highlights / Shadows), Whites / Blacks |
//! | `patch` | [`Patch`]: miếng vá của công cụ Xoá vật thể, dán ở cỡ gốc hoặc cỡ ảnh làm việc |
//! | `skin` | [`SkinMap`] (bản đồ da tính sẵn), [`SkinFace`], [`SkinTone`] (làm mịn da và đều màu da, chung hoặc riêng từng người) |
//! | `local` | [`LocalAdjust`]: chỉnh từng vùng (người, nền, dải chuyển, vùng tròn, cọ), [`PersonMask`] |
//! | `effects` | [`Denoise`] (khử nhiễu giữ biên), [`Grain`] (hạt phim) |
//! | `looks` | [`builtin_looks`]: các preset có sẵn trong app |
//! | `xmp` | [`parse_xmp_str`], [`parse_xmp_file`]: đọc preset Lightroom, và báo phần chưa làm được ([`XmpGap`]) |
//! | `xmp_curve` | đổi đường cong của Lightroom sang đường cong của app |
//! | `curve` | [`ToneCurveLut`] 1024 mẫu (tham số + Fritsch–Carlson, chung và từng kênh) |
//! | `oklch` | Oklab/OkLCh, HSL 8 dải, Vibrance bảo vệ tông da |
//! | `grade` | bước 9a: [`Grade`], màu và độ sáng riêng cho vùng tối, vùng giữa, vùng sáng |
//! | `lut` | [`Lut3D`] đọc `.cube`, nội suy tứ diện, [`DisplaySteps`] (tính thẳng bước 7–10), [`bake_display_lut`] 65³ |
//! | `pipeline` | [`ColorPipeline`] chạy điểm ảnh, lô điểm ảnh & bộ đệm bằng `rayon`; [`PipelineCache`] dựng pipeline cho nhiều ảnh cùng cách chỉnh |
//! | `simd` | đường AVX2 cho [`ColorPipeline::process_batch_with_matrix`] (trùng bit bản vô hướng) |
//! | `delta_e` | [`ciede2000`], [`delta_e_srgb`], [`linear_to_srgb`], [`srgb_to_linear`] |
//! | `error` | [`ColorError`] |

mod curve;
mod delta_e;
mod effects;
mod error;
mod grade;
mod highlight;
mod local;
mod looks;
mod lut;
mod matrix;
mod oklch;
mod parts;
mod patch;
mod pipeline;
mod recipe;
mod simd;
mod skin;
mod tone;
mod xmp;
mod xmp_curve;
mod zones;

pub use curve::{CURVE_SAMPLES, ToneCurveLut};
pub use delta_e::{ciede2000, delta_e_srgb, linear_to_srgb, srgb_to_lab, srgb_to_linear};
pub use effects::{Denoise, Denoised, Grain};
pub use error::{ColorError, Result};
pub use grade::Grade;
pub use highlight::HighlightRecovery;
pub use local::{LocalAdjust, MAX_LOCAL_AREAS, PersonMask};
pub use looks::{Look, builtin_looks};
pub use lut::{BAKED_LUT_SIZE, DisplaySteps, Lut3D, bake_display_lut};
pub use matrix::{
    Mat3, NEUTRAL_TEMP_RANGE, REC2020_TO_SRGB, REC2020_TO_XYZ, SRGB_TO_REC2020, XYZ_TO_REC2020, camera_to_rec2020,
    invert_mat, mul_mat, mul_vec, neutral_to_temp_tint, scale_mat, temp_tint_to_neutral, temp_tint_to_xyz,
    wb_exposure_matrix,
};
pub use oklch::{HSL_CENTERS_DEG, apply_hsl_and_vibrance, linear_rec709_to_oklab, oklab_to_linear_rec709};
pub use parts::EditPart;
pub use patch::Patch;
pub use pipeline::{ColorPipeline, PipelineCache};
pub use recipe::{
    BasicAdjust, BrushStroke, ColorGrade, CropRect, ENGINE_VERSION, EditRecipe, Effects, GradeZone, HslAdjust, HslBand,
    InpaintOp, LocalArea, LocalShape, LocalStroke, LutRef, MAX_WAIST_SQUEEZE, NormalizeAdjust, ParametricCurve,
    PresetRef, RetouchOp, SCHEMA_VERSION, SkinLevel, SkinPerson, SkinRetouch, ToneCurve, WaistOp,
};
pub use skin::{SKIN_RANGE_EV, SkinFace, SkinMap, SkinTone};
pub use tone::{Engine, NOMINAL_BASELINE_EV, ToneMap, engine_upgrade_offset, engine_upgrade_shift, film_exposure_for};
pub use xmp::{ParsedXmpPreset, XmpGap, parse_xmp_file, parse_xmp_str};
pub use zones::{GridColumn, LocalTone, MASK_EDGE, MaskBand, ToneMask, luminance_row};
