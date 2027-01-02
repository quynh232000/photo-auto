//! `Catalog`: mở/tạo catalog của một dự án và bố cục thư mục đi kèm.
//!
//! Bố cục (01-architecture, Data & storage):
//! ```text
//! <thư mục dự án>/
//!   catalog.db (+ -wal, -shm)   SQLite, WAL
//!   cache/thumbs/               thumbnail 320 px
//!   cache/previews/             preview 2048 px
//!   cache/skin/                 bản đồ làm mịn da (PNG)
//!   cache/person/               mask người (PNG)
//!   cache/faces/                ảnh nhỏ từng khuôn mặt, để xem lại khi tìm người (JPEG)
//!   cache/retouch/              miếng vá của các vật đã xoá
//!   cache/develop/              ảnh làm việc f16 nén zstd (LRU)
//!   cache/normalize/            ảnh đo thu nhỏ của Smart Normalize
//!   masks/                      mask AI và mask cọ
//! ```
//! Chỉ Rust core ghi vào đây (UI đọc qua lệnh). Migration chạy tự động khi mở.

use crate::error::{CatalogError, Result};
use crate::model::{Project, Source, SourceId};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Tên file database trong thư mục dự án.
pub const DB_FILE: &str = "catalog.db";

/// Migration nhúng vào binary (thư mục `migrations/` của crate).
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Đường dẫn các thư mục con của một dự án.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogPaths {
    /// Thư mục dự án.
    pub root: PathBuf,
    /// File SQLite.
    pub db: PathBuf,
    /// Thumbnail 320 px.
    pub thumbs: PathBuf,
    /// Preview 2048 px.
    pub previews: PathBuf,
    /// Ảnh làm việc f16 (cache develop).
    pub develop: PathBuf,
    /// Ảnh đo thu nhỏ, tuyến tính (cache Smart Normalize).
    pub normalize: PathBuf,
    /// Bản đồ làm mịn da.
    pub skin: PathBuf,
    /// Mask người, cho phần chỉnh riêng Người và Nền.
    pub person: PathBuf,
    /// Ảnh nhỏ từng khuôn mặt; trống khi người dùng chưa yêu cầu tìm người.
    pub faces: PathBuf,
    /// Miếng vá của các vật đã xoá.
    pub retouch: PathBuf,
    /// Mask.
    pub masks: PathBuf,
}

impl CatalogPaths {
    /// Tính đường dẫn từ thư mục dự án (không chạm đĩa).
    pub fn new(root: &Path) -> Self {
        let cache = root.join("cache");
        Self {
            root: root.to_path_buf(),
            db: root.join(DB_FILE),
            thumbs: cache.join("thumbs"),
            previews: cache.join("previews"),
            develop: cache.join("develop"),
            normalize: cache.join("normalize"),
            skin: cache.join("skin"),
            person: cache.join("person"),
            faces: cache.join("faces"),
            retouch: cache.join("retouch"),
            masks: root.join("masks"),
        }
    }

    /// Tạo mọi thư mục con còn thiếu.
    fn ensure_dirs(&self) -> Result<()> {
        for d in [
            &self.root,
            &self.thumbs,
            &self.previews,
            &self.develop,
            &self.normalize,
            &self.skin,
            &self.person,
            &self.faces,
            &self.retouch,
            &self.masks,
        ] {
            std::fs::create_dir_all(d).map_err(|source| CatalogError::Io {
                path: d.clone(),
                source,
            })?;
        }
        Ok(())
    }
}

/// Catalog đang mở của một dự án. Rẻ để clone (chia sẻ pool kết nối).
#[derive(Debug, Clone)]
pub struct Catalog {
    pub(crate) pool: SqlitePool,
    paths: CatalogPaths,
}

/// Thời điểm hiện tại (Unix ms).
pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Đổi đường dẫn sang chuỗi UTF-8 để lưu; lỗi nếu không biểu diễn được.
pub(crate) fn path_str(p: &Path) -> Result<&str> {
    p.to_str().ok_or_else(|| CatalogError::NonUtf8Path(p.to_path_buf()))
}

impl Catalog {
    /// Tạo dự án mới tại `root` (tạo thư mục nếu cần), đặt tên `name`.
    ///
    /// # Errors
    /// [`CatalogError::AlreadyExists`] nếu đã có `catalog.db`; lỗi I/O hoặc SQLite.
    pub async fn create(root: &Path, name: &str) -> Result<Self> {
        let paths = CatalogPaths::new(root);
        if paths.db.exists() {
            return Err(CatalogError::AlreadyExists(paths.db));
        }
        paths.ensure_dirs()?;
        let cat = Self::connect(paths, true).await?;
        sqlx::query("INSERT INTO project (id, name, created_at) VALUES (1, ?, ?)")
            .bind(name)
            .bind(now_ms())
            .execute(&cat.pool)
            .await?;
        Ok(cat)
    }

    /// Mở dự án có sẵn tại `root` và áp các migration còn thiếu.
    ///
    /// # Errors
    /// [`CatalogError::NotFound`] nếu không có `catalog.db`; [`CatalogError::Migrate`] nếu
    /// catalog do bản app mới hơn tạo (có migration lạ) hoặc bị hỏng.
    pub async fn open(root: &Path) -> Result<Self> {
        let paths = CatalogPaths::new(root);
        if !paths.db.exists() {
            return Err(CatalogError::NotFound(paths.db));
        }
        paths.ensure_dirs()?;
        Self::connect(paths, false).await
    }

    /// Mở pool kết nối với cấu hình chuẩn rồi chạy migration.
    ///
    /// WAL cho phép UI đọc trong khi job ghi; `synchronous = NORMAL` đủ an toàn với WAL
    /// (mất tối đa giao dịch cuối khi mất điện, không hỏng file); khoá ngoại bật;
    /// chờ khoá tối đa 5 s.
    async fn connect(paths: CatalogPaths, create: bool) -> Result<Self> {
        let opts = SqliteConnectOptions::new()
            .filename(&paths.db)
            .create_if_missing(create)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new().max_connections(4).connect_with(opts).await?;
        MIGRATOR.run(&pool).await?;
        Ok(Self { pool, paths })
    }

    /// Đóng mọi kết nối (chờ truy vấn đang chạy xong). Nên gọi trước khi thoát app.
    pub async fn close(&self) {
        self.pool.close().await;
    }

    /// Đường dẫn thư mục của dự án.
    pub fn paths(&self) -> &CatalogPaths {
        &self.paths
    }

    /// Thông tin dự án.
    pub async fn project(&self) -> Result<Project> {
        Ok(sqlx::query_as("SELECT name, created_at FROM project WHERE id = 1")
            .fetch_one(&self.pool)
            .await?)
    }

    /// Đổi tên dự án.
    pub async fn rename_project(&self, name: &str) -> Result<()> {
        sqlx::query("UPDATE project SET name = ? WHERE id = 1")
            .bind(name)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Thêm thư mục nguồn (hoặc trả id cũ nếu đã có).
    pub async fn add_source(&self, path: &Path) -> Result<SourceId> {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO source (path, added_at) VALUES (?, ?)
             ON CONFLICT (path) DO UPDATE SET path = excluded.path
             RETURNING id",
        )
        .bind(path_str(path)?)
        .bind(now_ms())
        .fetch_one(&self.pool)
        .await?;
        Ok(SourceId(id))
    }

    /// Danh sách thư mục nguồn theo thứ tự thêm.
    pub async fn sources(&self) -> Result<Vec<Source>> {
        Ok(sqlx::query_as("SELECT id, path, added_at FROM source ORDER BY id")
            .fetch_all(&self.pool)
            .await?)
    }
}
