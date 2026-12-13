//! Kiểu lỗi của `pa-color` (đọc file `.cube`, kiểm tra recipe).

use thiserror::Error;

/// Lỗi khi phân tích hoặc thực thi pipeline màu.
#[derive(Debug, Error)]
pub enum ColorError {
    /// Lỗi định dạng file LUT `.cube`.
    #[error("file LUT .cube không hợp lệ: {0}")]
    InvalidCubeLut(String),

    /// Lỗi I/O khi đọc file LUT.
    #[error("không đọc được file LUT: {0}")]
    Io(#[from] std::io::Error),
}

/// Kiểu kết quả chuẩn của `pa-color`.
pub type Result<T> = std::result::Result<T, ColorError>;
