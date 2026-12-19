//! `pa-color`: đặc tả và bản CPU của pipeline màu photo-auto (ADR-03, ADR-05, 05-pipeline-spec).
//!
//! Pipeline tuân theo thứ tự cố định:
//! - Bước 1: Camera RGB → Rec.2020 tuyến tính (`camera_to_rec2020`)
//! - Bước 2–3: White Balance (Planck/Kim 2002 + Bradford CAT) + Exposure (`2^EV`)
//! - Bước 5: Contrast log2 quanh 0.18
//! - Bước 6: Tone map Reinhard mở rộng (chạm 1.0 tại 16.0) → Rec.709 gamma 2.4
//! - Bước 7–10: Tone Curve (tham số + spline Fritsch–Carlson) + HSL 8 dải (OkLCh)
//!   + Vibrance/Sat + Creative 3D LUT `.cube` — nướng thành LUT 3D 65³ tra nội suy tứ diện
//! - Bước 12: Rec.709 gamma 2.4 → sRGB OETF từng đoạn
//!
//! | Module | Nội dung |
//! |---|---|
//! | `recipe` | [`EditRecipe`] (schema v1), `apply_preset` |
//! | `matrix` | ma trận không gian màu, WB Bradford + Exposure |
//! | `curve` | [`ToneCurveLut`] 1024 mẫu (tham số + Fritsch–Carlson) |
//! | `oklch` | Oklab/OkLCh, HSL 8 dải, Vibrance bảo vệ tông da |
//! | `lut` | [`Lut3D`] đọc `.cube`, nội suy tứ diện, [`bake_display_lut`] 65³ |
//! | `pipeline` | [`ColorPipeline`] chạy điểm ảnh, lô điểm ảnh & bộ đệm bằng `rayon` |
//! | `simd` | đường AVX2 cho [`ColorPipeline::process_batch_with_matrix`] (trùng bit bản vô hướng) |
//! | `delta_e` | [`ciede2000`], [`delta_e_srgb`], [`linear_to_srgb`], [`srgb_to_linear`] |
//! | `error` | [`ColorError`] |

mod curve;
mod delta_e;
mod error;
mod lut;
mod matrix;
mod oklch;
mod pipeline;
mod recipe;
mod simd;
mod xmp;

pub use curve::{CURVE_SAMPLES, ToneCurveLut};
pub use delta_e::{ciede2000, delta_e_srgb, linear_to_srgb, srgb_to_lab, srgb_to_linear};
pub use error::{ColorError, Result};
pub use lut::{BAKED_LUT_SIZE, Lut3D, bake_display_lut, eval_display_steps_7_to_10};
pub use matrix::{
    Mat3, REC2020_TO_SRGB, REC2020_TO_XYZ, SRGB_TO_REC2020, XYZ_TO_REC2020, camera_to_rec2020, mul_mat, mul_vec,
    scale_mat, temp_tint_to_xyz, wb_exposure_matrix,
};
pub use oklch::{HSL_CENTERS_DEG, apply_hsl_and_vibrance, linear_rec709_to_oklab, oklab_to_linear_rec709};
pub use pipeline::ColorPipeline;
pub use recipe::{
    BasicAdjust, CropRect, ENGINE_VERSION, EditRecipe, HslAdjust, HslBand, LutRef, NormalizeAdjust, ParametricCurve,
    SCHEMA_VERSION, ToneCurve,
};
pub use xmp::{ParsedXmpPreset, parse_xmp_file, parse_xmp_str};
