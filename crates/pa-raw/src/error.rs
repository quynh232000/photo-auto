//! Lỗi của `pa-raw`. Mọi lỗi từ LibRaw được đổi thành thông điệp tiếng Anh gốc của LibRaw
//! (`libraw_strerror`) kèm ngữ cảnh, để log và gói chẩn đoán đọc được.

use std::path::PathBuf;

/// Lỗi khi đọc hoặc giải mã RAW.
#[derive(Debug, thiserror::Error)]
pub enum RawError {
    /// `libraw_init` trả NULL (hết bộ nhớ).
    #[error("libraw_init failed")]
    Init,
    /// Không mở/nhận dạng được file (không tồn tại, không phải RAW, máy ảnh chưa hỗ trợ).
    #[error("cannot open {path}: {message}")]
    Open {
        /// File đang mở.
        path: PathBuf,
        /// Thông điệp của LibRaw.
        message: String,
    },
    /// `libraw_unpack` lỗi (file hỏng, thiếu dữ liệu).
    #[error("unpack failed: {0}")]
    Unpack(String),
    /// File bị cụt: cấu trúc bên trong khai báo dài hơn file thật, thường do chép dở từ thẻ nhớ.
    /// Không giải nén, vì với nhiều định dạng LibRaw trả ảnh có sọc màu mà không báo lỗi.
    #[error("file is truncated, {missing} bytes are missing at the end")]
    Truncated {
        /// Số byte còn thiếu ở cuối file.
        missing: u64,
    },
    /// File không có dữ liệu CFA một kênh (sRAW, DNG tuyến tính, Foveon): cần đường giải mã
    /// riêng (TBD, ADR-12). App lùi về ảnh nhúng.
    #[error("not a single-channel CFA image ({0})")]
    NotCfa(String),
    /// Không có ảnh nhúng JPEG nào dùng được.
    #[error("no usable embedded JPEG preview")]
    NoPreview,
    /// Lỗi LibRaw khi lấy ảnh nhúng.
    #[error("preview extraction failed: {0}")]
    Preview(String),
}

/// Kết quả của `pa-raw`.
pub type Result<T> = std::result::Result<T, RawError>;
