//! Handler và ngữ cảnh chạy job.
//!
//! Mỗi loại job (`kind`) có một [`JobHandler`]. Handler chạy **đồng bộ** trên thread
//! blocking của tokio (`spawn_blocking`) vì phần lớn việc là CPU/IO nặng (unpack RAW, ghi
//! thumbnail). Cần gọi API async (vd. ghi catalog) thì dùng [`JobContext::block_on`].

use crate::error::JobError;
use crate::event::JobEvent;
use pa_catalog::{Job, JobId};
use serde::de::DeserializeOwned;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

/// Lý do huỷ lưu trong cờ huỷ của một lần chạy.
pub(crate) mod cancel {
    /// Không huỷ.
    pub const NONE: u8 = 0;
    /// Người dùng huỷ → job thành `cancelled`.
    pub const USER: u8 = 1;
    /// App tắt → job trả lại hàng đợi, không tính lượt.
    pub const SHUTDOWN: u8 = 2;
}

/// Xử lý một loại job.
///
/// Quy ước cho handler:
/// - **Idempotent**: chạy lại sau crash hoặc thử lại không được làm hỏng dữ liệu (ghi file
///   `*.tmp` rồi rename, upsert thay vì insert).
/// - Gọi [`JobContext::check_cancelled`] giữa các bước dài (vd. sau mỗi ảnh) để huỷ nhanh.
/// - Báo tiến độ bằng [`JobContext::progress`]; runner tự giới hạn tần suất.
/// - Panic được bắt và coi là lỗi vĩnh viễn, không làm sập app.
pub trait JobHandler: Send + Sync + 'static {
    /// Loại job mà handler này xử lý (khớp `NewJob::kind`), vd. `"import.scan"`.
    fn kind(&self) -> &'static str;

    /// Chạy một lần. `Ok(())` = xong; [`JobError`] = huỷ hoặc lỗi (có thể thử lại).
    fn run(&self, ctx: &JobContext) -> Result<(), JobError>;
}

/// Handler tạo từ closure (xem [`handler_fn`]).
pub struct FnHandler<F> {
    kind: &'static str,
    f: F,
}

impl<F> JobHandler for FnHandler<F>
where
    F: Fn(&JobContext) -> Result<(), JobError> + Send + Sync + 'static,
{
    fn kind(&self) -> &'static str {
        self.kind
    }

    fn run(&self, ctx: &JobContext) -> Result<(), JobError> {
        (self.f)(ctx)
    }
}

/// Tạo handler từ closure: tiện cho job nhỏ và cho test.
pub fn handler_fn<F>(kind: &'static str, f: F) -> FnHandler<F>
where
    F: Fn(&JobContext) -> Result<(), JobError> + Send + Sync + 'static,
{
    FnHandler { kind, f }
}

/// Ngữ cảnh của một lần chạy job, truyền cho [`JobHandler::run`].
pub struct JobContext {
    job: Job,
    cancel: Arc<AtomicU8>,
    events: broadcast::Sender<JobEvent>,
    last_progress: Mutex<Option<Instant>>,
    progress_interval: Duration,
    runtime: tokio::runtime::Handle,
    result: Mutex<Option<serde_json::Value>>,
}

impl JobContext {
    pub(crate) fn new(
        job: Job,
        cancel: Arc<AtomicU8>,
        events: broadcast::Sender<JobEvent>,
        progress_interval: Duration,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        Self {
            job,
            cancel,
            events,
            last_progress: Mutex::new(None),
            progress_interval,
            runtime,
            result: Mutex::new(None),
        }
    }

    /// Bản ghi job (đã ở trạng thái `running`).
    pub fn job(&self) -> &Job {
        &self.job
    }

    /// Định danh job.
    pub fn id(&self) -> JobId {
        self.job.id
    }

    /// Lần chạy thứ mấy (từ 1). Handler có thể đổi chiến lược ở lần thử lại (vd. hạ EP).
    pub fn attempt(&self) -> i64 {
        self.job.attempts
    }

    /// Giải mã payload JSON thành `T`.
    ///
    /// # Errors
    /// [`JobError::fatal`] nếu payload không khớp kiểu (thử lại cũng vô ích).
    pub fn payload<T: DeserializeOwned>(&self) -> Result<T, JobError> {
        serde_json::from_value(self.job.payload.clone()).map_err(|e| JobError::fatal(format!("bad payload: {e}")))
    }

    /// `true` nếu job bị huỷ hoặc app đang tắt.
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) != cancel::NONE
    }

    /// `Err(JobError::Cancelled)` nếu job bị huỷ; dùng với `?` giữa các bước.
    pub fn check_cancelled(&self) -> Result<(), JobError> {
        if self.is_cancelled() {
            Err(JobError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Báo tiến độ `fraction` (0..1, ngoài khoảng bị kẹp). Phát event tối đa mỗi
    /// `progress_interval` một lần; giá trị 1 luôn được phát. Rẻ, gọi trong vòng lặp được.
    pub fn progress(&self, fraction: f64) {
        let fraction = if fraction.is_nan() {
            0.0
        } else {
            fraction.clamp(0.0, 1.0)
        };
        let now = Instant::now();
        let mut last = self.last_progress.lock().unwrap_or_else(|e| e.into_inner());
        if fraction < 1.0 && last.is_some_and(|t| now.duration_since(t) < self.progress_interval) {
            return;
        }
        *last = Some(now);
        // Không ai nghe thì bỏ qua (send chỉ lỗi khi không có receiver).
        let _ = self.events.send(JobEvent::Progress {
            id: self.job.id,
            kind: self.job.kind.clone(),
            progress: fraction,
        });
    }

    /// Ghi kết quả JSON của job, lưu vào cột `result` khi handler trả `Ok` (gọi lại thì ghi đè).
    /// Quy ước: trường `"outcome"` (chuỗi) được [`pa_catalog::Catalog::job_group_counts`] đếm
    /// riêng, vd. `{"outcome": "skipped"}`.
    pub fn set_result(&self, value: serde_json::Value) {
        *self.result.lock().unwrap_or_else(|e| e.into_inner()) = Some(value);
    }

    /// Lấy kết quả đã ghi (runner gọi sau khi handler xong).
    pub(crate) fn take_result(&self) -> Option<serde_json::Value> {
        self.result.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// Chạy một future async tới khi xong, từ trong handler (thread blocking).
    /// Vd. `ctx.block_on(catalog.upsert_photos(src, &batch))`.
    ///
    /// Chỉ gọi bên trong [`JobHandler::run`]; gọi từ thread runtime async sẽ panic.
    pub fn block_on<F: std::future::Future>(&self, fut: F) -> F::Output {
        self.runtime.block_on(fut)
    }
}
