//! Event của runner, phát qua `tokio::sync::broadcast`. App desktop chuyển tiếp chúng thành
//! Tauri event cho màn hàng đợi job (01-architecture: UI nhận tiến độ job qua `event`).
//! `Serialize` dạng `{"type": "started", "id": 1, …}` (camelCase).

use pa_catalog::{JobGroupId, JobId, JobStatus};
use serde::Serialize;

/// Một thay đổi trong hàng đợi.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum JobEvent {
    /// Job mới vào hàng đợi (hoặc job cùng khoá được đặt lại).
    Enqueued {
        /// Job.
        id: JobId,
        /// Loại job.
        kind: String,
    },
    /// Một lần chạy bắt đầu.
    Started {
        /// Job.
        id: JobId,
        /// Loại job.
        kind: String,
        /// Lần chạy thứ mấy (từ 1).
        attempt: i64,
    },
    /// Tiến độ 0..1 (đã giới hạn tần suất, xem `RunnerConfig::progress_interval`).
    Progress {
        /// Job.
        id: JobId,
        /// Loại job.
        kind: String,
        /// Tiến độ 0..1.
        progress: f64,
    },
    /// Một lần chạy kết thúc. `status`: `done`, `failed`, `cancelled`, hoặc `queued` (sẽ thử
    /// lại sau backoff, hoặc được trả lại hàng đợi khi app tắt).
    Ended {
        /// Job.
        id: JobId,
        /// Loại job.
        kind: String,
        /// Trạng thái sau lần chạy.
        status: JobStatus,
        /// Lỗi nếu có.
        error: Option<String>,
    },
    /// Một nhóm job được tạo, tạm dừng, chạy tiếp, huỷ hoặc thử lại job lỗi.
    GroupChanged {
        /// Nhóm.
        group: JobGroupId,
    },
    /// Hàng đợi được tạm dừng / chạy tiếp.
    QueuePaused {
        /// `true` = đang tạm dừng.
        paused: bool,
    },
}
