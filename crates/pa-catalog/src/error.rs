//! Lỗi của `pa-catalog`.

use std::path::PathBuf;

/// Lỗi khi tạo, mở hoặc truy vấn catalog.
#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    /// Lỗi SQLite/sqlx (khoá, ràng buộc, I/O đĩa…).
    #[error("database: {0}")]
    Db(#[from] sqlx::Error),
    /// Áp migration thất bại (file catalog hỏng, hoặc tạo bởi bản app mới hơn).
    #[error("migration: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    /// Thao tác thư mục/file của catalog lỗi.
    #[error("io {path}: {source}")]
    Io {
        /// Đường dẫn liên quan.
        path: PathBuf,
        /// Lỗi gốc.
        source: std::io::Error,
    },
    /// `create` nhưng thư mục đã có catalog.
    #[error("catalog already exists: {0}")]
    AlreadyExists(PathBuf),
    /// `open` nhưng thư mục không có catalog.
    #[error("no catalog at {0}")]
    NotFound(PathBuf),
    /// Đường dẫn không biểu diễn được bằng UTF-8 (không lưu được vào catalog).
    #[error("path is not valid UTF-8: {0}")]
    NonUtf8Path(PathBuf),
    /// Recipe hoặc giá trị thiết lập không phải JSON hợp lệ, hoặc không tuần tự hoá được.
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    /// Đã có bộ sưu tập cùng tên.
    #[error("name already used: {0}")]
    DuplicateName(String),
    /// Bản ghi không tồn tại (vd. id ảnh sai).
    #[error("{0} not found")]
    Missing(&'static str),
}

/// Kết quả của `pa-catalog`.
pub type Result<T> = std::result::Result<T, CatalogError>;
