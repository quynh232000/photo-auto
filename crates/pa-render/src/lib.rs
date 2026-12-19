//! `pa-render`: render full-size và xuất ảnh nguyên tử cho `photo-auto` (Phase 2, ADR-03, ADR-12).
//!
//! | Module | Nội dung |
//! |---|---|
//! | `demosaic` | [`demosaic_cfa`]: Malvar–He–Cutler 5×5 (Bayer) và X-Trans, nhân WB trước demosaic |
//! | `profile` | [`ExportProfile`], [`ExportFormat`], [`ConflictPolicy`], [`plan_output_paths`] (lập tên file cho cả lô) |
//! | `render` | [`render_raw_to_file`], [`render_raw_to_file_timed`] + [`RenderTimings`], [`render_jpeg_to_file`], [`RenderedOutput`] |
//! | `jpeg` | encode JPEG song song theo dải, ghép bằng restart marker (nội bộ) |
//! | `error` | [`RenderError`] |

mod demosaic;
mod error;
mod jpeg;
mod profile;
mod render;

pub use demosaic::demosaic_cfa;
pub use error::{RenderError, Result};
pub use profile::{ConflictPolicy, ExportFormat, ExportProfile, PlannedOutput, plan_output_paths};
pub use render::{RenderTimings, RenderedOutput, render_jpeg_to_file, render_raw_to_file, render_raw_to_file_timed};
