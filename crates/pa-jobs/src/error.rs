//! Lỗi của `pa-jobs`: lỗi của runner ([`JobsError`]) và lỗi handler trả về ([`JobError`]).

use pa_catalog::CatalogError;
use std::fmt::Display;

/// Lỗi khi khởi động runner hoặc gọi API của nó.
#[derive(Debug, thiserror::Error)]
pub enum JobsError {
    /// Lỗi đọc/ghi bảng `job` trong catalog.
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    /// Hai handler cùng `kind`.
    #[error("duplicate job handler for kind {0:?}")]
    DuplicateKind(&'static str),
    /// Thêm job có `kind` chưa đăng ký handler (job sẽ không bao giờ chạy).
    #[error("no handler registered for job kind {0:?}")]
    UnknownKind(String),
}

/// Kết quả của API runner.
pub type Result<T> = std::result::Result<T, JobsError>;

/// Lỗi handler trả về khi một lần chạy job không thành công.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum JobError {
    /// Handler dừng vì job bị huỷ (thấy qua [`JobContext::check_cancelled`](crate::JobContext::check_cancelled)).
    #[error("cancelled")]
    Cancelled,
    /// Lỗi. `retryable = true`: lỗi tạm thời (file bị khoá, worker AI sập…), runner thử lại
    /// có backoff nếu còn lượt; `false`: lỗi vĩnh viễn (file hỏng, payload sai), dừng ngay.
    #[error("{message}")]
    Failed {
        /// Thông báo lỗi (lưu vào cột `error`, hiện trên UI).
        message: String,
        /// Có nên thử lại không.
        retryable: bool,
    },
}

impl JobError {
    /// Lỗi vĩnh viễn: không thử lại.
    pub fn fatal(message: impl Display) -> Self {
        JobError::Failed {
            message: message.to_string(),
            retryable: false,
        }
    }

    /// Lỗi tạm thời: thử lại nếu còn lượt.
    pub fn retryable(message: impl Display) -> Self {
        JobError::Failed {
            message: message.to_string(),
            retryable: true,
        }
    }
}
