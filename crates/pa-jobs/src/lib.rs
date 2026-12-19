//! `pa-jobs`: hàng đợi job nền bền vững (01-architecture, 02-domain: Job).
//!
//! Mọi việc nặng chạy nền đều đi qua đây: nhập thư mục, tạo thumbnail/preview, ảnh làm việc,
//! phân tích AI, render xuất. Job được lưu ở bảng `job` của catalog dự án (`pa-catalog`) nên
//! tắt app hay crash giữa chừng không mất việc: lần mở sau tự chạy tiếp.
//!
//! - **Lớp tài nguyên** IO / CPU / GPU, mỗi lớp giới hạn số job chạy song song.
//! - **Ưu tiên** (lớn hơn chạy trước), **idempotent** theo khoá, **thử lại** có backoff.
//! - **Huỷ** từng job, **tạm dừng** cả hàng đợi, **event** tiến độ cho UI.
//!
//! ```no_run
//! # async fn demo(catalog: pa_catalog::Catalog) -> pa_jobs::Result<()> {
//! use pa_jobs::{JobError, JobRunner, NewJob, ResourceClass, handler_fn};
//! use serde_json::json;
//!
//! let runner = JobRunner::builder(catalog)
//!     .handler(handler_fn("thumb", |ctx| {
//!         let photo: i64 = ctx.payload()?;
//!         for step in 0..10 {
//!             ctx.check_cancelled()?;
//!             ctx.progress(f64::from(step) / 10.0);
//!         }
//!         let _ = photo;
//!         Ok::<(), JobError>(())
//!     }))
//!     .start()
//!     .await?;
//! let mut events = runner.subscribe();
//! runner
//!     .enqueue(&NewJob::new("thumb", ResourceClass::Cpu, json!(42)).with_idempotency_key("thumb:42:v1"))
//!     .await?;
//! # let _ = events.recv().await;
//! runner.shutdown(std::time::Duration::from_secs(5)).await;
//! # Ok(()) }
//! ```
//!
//! | Module | Nội dung |
//! |---|---|
//! | `runner` | [`JobRunner`], [`JobRunnerBuilder`], [`RunnerConfig`]: điều phối, huỷ, tạm dừng, tắt |
//! | `handler` | [`JobHandler`], [`JobContext`] (payload, huỷ, tiến độ, `block_on`), [`handler_fn`] |
//! | `event` | [`JobEvent`] cho UI |
//! | `error` | [`JobsError`] (lỗi runner), [`JobError`] (lỗi handler) |

mod error;
mod event;
mod handler;
mod runner;

pub use error::{JobError, JobsError, Result};
pub use event::JobEvent;
pub use handler::{FnHandler, JobContext, JobHandler, handler_fn};
pub use runner::{JobRunner, JobRunnerBuilder, RunnerConfig};

/// Kiểu job từ `pa-catalog`, re-export để nơi dùng chỉ cần phụ thuộc `pa-jobs`.
pub use pa_catalog::{
    EnqueueOutcome, Enqueued, Job, JobCounts, JobGroup, JobGroupCounts, JobGroupId, JobId, JobStatus, NewJob,
    ResourceClass,
};
