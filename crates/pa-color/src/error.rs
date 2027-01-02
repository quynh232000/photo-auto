//! Kiểu lỗi của `pa-color` (đọc file `.cube` và preset `.xmp`).

use thiserror::Error;

/// Lỗi khi phân tích hoặc thực thi pipeline màu.
#[derive(Debug, Error)]
pub enum ColorError {
    /// Lỗi định dạng file LUT `.cube`.
    #[error("file LUT .cube không hợp lệ: {0}")]
    InvalidCubeLut(String),

    /// File `.xmp` không có thông số chỉnh màu nào của Lightroom / Camera Raw.
    #[error("file .xmp không có thông số chỉnh màu của Lightroom")]
    InvalidXmpPreset,

    /// Lỗi I/O khi đọc file LUT hoặc preset.
    #[error("không đọc được file: {0}")]
    Io(#[from] std::io::Error),
}

/// Kiểu kết quả chuẩn của `pa-color`.
pub type Result<T> = std::result::Result<T, ColorError>;
