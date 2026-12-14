//! Kiểu lỗi của `pa-render`.

use thiserror::Error;

/// Lỗi trong quá trình giải mã, demosaic, xử lý màu hoặc ghi file xuất.
#[derive(Debug, Error)]
pub enum RenderError {
    /// Lỗi đọc/unpack RAW từ `pa-raw`.
    #[error("lỗi đọc RAW: {0}")]
    Raw(#[from] pa_raw::RawError),

    /// Lỗi xử lý ảnh hoặc encode JPEG/TIFF.
    #[error("lỗi mã hoá ảnh: {0}")]
    Image(#[from] image::ImageError),

    /// Lỗi encode JPEG (crate `jpeg-encoder`).
    #[error("lỗi mã hoá JPEG: {0}")]
    Jpeg(#[from] jpeg_encoder::EncodingError),

    /// Lỗi I/O hệ thống file.
    #[error("lỗi I/O: {0}")]
    Io(#[from] std::io::Error),

    /// Đường dẫn hoặc cấu hình xuất không hợp lệ.
    #[error("cấu hình xuất không hợp lệ: {0}")]
    InvalidConfig(String),
}

/// Kiểu kết quả chuẩn của `pa-render`.
pub type Result<T> = std::result::Result<T, RenderError>;
