//! `pa-raw`: đọc file RAW cho photo-auto (ADR-12).
//!
//! LibRaw (build OpenMP, liên kết động `raw_r`, LGPL) **chỉ** làm `unpack`. Mọi bước sau
//! (black level, ảnh làm việc, demosaic) viết bằng Rust. Không bao giờ dùng `dcraw_process`.
//!
//! Luồng dùng điển hình:
//! ```no_run
//! use pa_raw::{RawFile, bin_cfa};
//! # fn main() -> pa_raw::Result<()> {
//! let mut f = RawFile::open(std::path::Path::new("D:/ảnh/IMG_0001.ARW"))?;
//! let meta = f.metadata();                 // nhập: EXIF cơ bản
//! let preview = f.preview(2048)?;          // nhập: JPEG nhúng cho lưới/culling
//! let cfa = f.unpack()?;                   // develop: dữ liệu cảm biến chuẩn hoá
//! let rgb = bin_cfa(&cfa);                 // → pa-color đổi sang Rec.2020 f16 = WorkingImage
//! # Ok(()) }
//! ```
//!
//! | Module | Nội dung |
//! |---|---|
//! | `file` | [`RawFile`]: mở (UTF-16 trên Windows), metadata, ảnh nhúng, `unpack` |
//! | `metadata` | [`RawMetadata`], [`Orientation`], [`CameraColor`] |
//! | `cfa` | [`CfaImage`], [`CfaPattern`], [`Channel`] |
//! | `integrity` | phát hiện file bị cụt (chép dở) mà LibRaw không báo lỗi |
//! | `binning` | [`bin_cfa`] → [`CameraRgb`] (½ cạnh Bayer, ⅓ cạnh X-Trans) |
//! | `error` | [`RawError`] |
//!
//! Demosaic full-size (MHC, RCD/DHT, Markesteijn) thuộc Phase 2 (`pa-render`).

mod binning;
mod cfa;
mod error;
mod ffi;
mod file;
mod integrity;
mod metadata;

pub use binning::{CameraRgb, bin_cfa, bin_factor};
pub use cfa::{CfaImage, CfaPattern, Channel};
pub use error::{RawError, Result};
pub use file::{EmbeddedPreview, PreviewInfo, RawFile, libraw_version, pick_preview};
pub use metadata::{CameraColor, Orientation, RawMetadata};
