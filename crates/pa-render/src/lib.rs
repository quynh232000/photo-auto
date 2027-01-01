//! `pa-render`: render full-size và xuất ảnh nguyên tử cho `photo-auto` (Phase 2, ADR-03, ADR-12).
//!
//! | Module | Nội dung |
//! |---|---|
//! | `baseline` | [`measure_baseline`] → [`BaselineFit`]: nền phơi sáng của từng ảnh, đo từ JPEG nhúng trong RAW |
//! | `demosaic` | [`demosaic_cfa`]: Malvar–He–Cutler 5×5 (Bayer) và X-Trans, nhân WB trước demosaic |
//! | `profile` | [`ExportProfile`], [`ExportFormat`], [`ConflictPolicy`], [`plan_output_paths`] (lập tên file cho cả lô), [`folder_name`] |
//! | `original` | [`copy_original`]: chép nguyên file gốc sang thư mục xuất (`ExportFormat::Original`) |
//! | `working` | [`WorkingImage`]: ảnh làm việc nửa cỡ từ RAW hoặc JPEG (Develop, Smart Normalize), [`LinearImage`] |
//! | `render` | [`render_raw_to_file`], [`render_raw_to_file_timed`] + [`RenderTimings`], [`render_jpeg_to_file`], [`RenderedOutput`], [`PhotoLayers`] |
//! | `sharpen` | [`OutputSharpen`]: làm nét đầu ra (unsharp mask trên luma) sau resize, theo nơi xem và mức |
//! | `crop` | cắt/xoay theo `EditRecipe.crop` (nội bộ, khớp `gl-pipeline/src/crop.ts`) |
//! | `jpeg` | encode JPEG song song theo dải, ghép bằng restart marker (nội bộ) |
//! | `metadata` | [`MetadataOptions`]; dựng EXIF (máy, thông số, giờ chụp, tác giả, bản quyền) và XMP |
//! | `icc` | profile ICC sRGB v2 sinh trong code, nhúng vào mọi file xuất (nội bộ) |
//! | `ifd` | bộ dựng IFD TIFF little-endian dùng chung cho EXIF và TIFF (nội bộ) |
//! | `tiff` | ghi TIFF 16-bit kèm EXIF, ICC, XMP (nội bộ) |
//! | `error` | [`RenderError`] |

mod baseline;
mod crop;
mod demosaic;
mod error;
mod icc;
mod ifd;
mod jpeg;
mod metadata;
mod original;
mod profile;
mod render;
mod sharpen;
mod tiff;
mod working;

pub use baseline::{BaselineFit, measure_baseline};
pub use demosaic::demosaic_cfa;
pub use error::{RenderError, Result};
pub use metadata::MetadataOptions;
pub use original::copy_original;
pub use profile::{
    ConflictPolicy, ExportFormat, ExportProfile, OutputSource, PlannedOutput, folder_name, plan_output_paths,
};
pub use render::{
    PhotoLayers, RenderTimings, RenderedOutput, render_jpeg_to_file, render_raw_to_file, render_raw_to_file_timed,
};
pub use sharpen::{OutputSharpen, SharpenAmount, SharpenMedium};
pub use working::{LinearImage, WorkingImage};
