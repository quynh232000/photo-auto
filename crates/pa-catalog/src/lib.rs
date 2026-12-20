//! `pa-catalog`: catalog SQLite của một dự án (ADR-04, 02-domain).
//!
//! Một dự án = một thư mục có `catalog.db` (WAL) và các thư mục cache/mask. SQLite là nguồn
//! sự thật cho ảnh, cờ/sao/nhãn và recipe; sidecar `.pa.json` chỉ là bản sao do tầng khác ghi.
//! Chỉ Rust core ghi catalog; UI đọc qua lệnh Tauri.
//!
//! ```no_run
//! # async fn demo() -> pa_catalog::Result<()> {
//! use pa_catalog::{Catalog, Flag, FlagSource, Page, PhotoFilter};
//! let cat = Catalog::create(std::path::Path::new("D:/dự án/Cưới A&B"), "Cưới A&B").await?;
//! let src = cat.add_source(std::path::Path::new("E:/DCIM/100MSDCF")).await?;
//! let ids = cat.upsert_photos(src, &[/* NewPhoto từ bước quét + pa-raw */]).await?;
//! cat.set_flag(&ids, Flag::Pick, FlagSource::User).await?;
//! let first = cat.list_photos(&PhotoFilter::default(), Page { offset: 0, limit: 200 }).await?;
//! # Ok(()) }
//! ```
//!
//! | Module | Nội dung |
//! |---|---|
//! | `catalog` | [`Catalog`] (create/open, pool, migration), [`CatalogPaths`], dự án, thư mục nguồn |
//! | `photos` | nhập theo lô, liệt kê/lọc/đếm, cờ/sao/nhãn |
//! | `recipes` | recipe hiện tại, lịch sử chỉnh, ảnh chưa có recipe |
//! | `settings` | thiết lập theo dự án: khoá → giá trị JSON (`setting`, `set_setting`) |
//! | `analysis` | kết quả phân tích AI thô theo `(ảnh, loại, model)`: [`NewAnalysis`], [`StoredAnalysis`], ảnh còn thiếu, tiến độ |
//! | `culling` | nhóm burst + điểm chất lượng, áp đề xuất AI vào cờ: [`NewBurst`], [`NewScore`], [`StoredScore`] |
//! | `jobs` | lưu trữ bền của hàng đợi job nền ([`Job`], [`NewJob`]); phần chạy ở `pa-jobs` |
//! | `model` | kiểu domain: [`Photo`], [`NewPhoto`], [`Flag`], [`StoredRecipe`]… |
//! | `error` | [`CatalogError`] |
//!
//! Schema nằm ở `migrations/` (nhúng vào binary). Đổi schema = thêm file migration mới,
//! không sửa file cũ. Bảng cho cụm cảnh sẽ thêm ở Phase 4.

mod analysis;
mod catalog;
mod culling;
mod error;
mod jobs;
mod model;
mod photos;
mod recipes;
mod settings;

pub use analysis::{AnalysisKey, NewAnalysis, StoredAnalysis};
pub use catalog::{Catalog, CatalogPaths, DB_FILE};
pub use culling::{AppliedFlags, NewBurst, NewScore, StoredScore};
pub use error::{CatalogError, Result};
pub use jobs::{
    EnqueueOutcome, Enqueued, Job, JobCounts, JobGroup, JobGroupCounts, JobGroupId, JobId, JobStatus, NewJob,
    ResourceClass,
};
pub use model::{
    ColorLabel, DecodeSupport, Flag, FlagSource, HistoryEntry, NewPhoto, Page, Photo, PhotoFilter, PhotoId, Project,
    Source, SourceId, StoredRecipe,
};
