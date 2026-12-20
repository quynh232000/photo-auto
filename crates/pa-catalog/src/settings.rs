//! Thiết lập theo dự án (bảng `project_setting`, migration 0004): khoá chuỗi → giá trị JSON.
//!
//! `pa-catalog` không biết ý nghĩa từng khoá: tầng app định nghĩa khoá và kiểu giá trị (vd.
//! `sidecar.autoWrite: bool` ở `pa-desktop`). Thêm thiết lập mới không cần migration.

use crate::catalog::{Catalog, now_ms};
use crate::error::Result;
use serde::Serialize;
use serde::de::DeserializeOwned;

impl Catalog {
    /// Đọc thiết lập `key`; `None` nếu chưa từng đặt.
    ///
    /// # Errors
    /// Lỗi SQLite, hoặc giá trị đã lưu không đọc được thành `T` ([`crate::CatalogError::Json`]).
    pub async fn setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let json: Option<String> = sqlx::query_scalar("SELECT value FROM project_setting WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;
        json.map(|j| serde_json::from_str(&j).map_err(Into::into)).transpose()
    }

    /// Ghi (thêm hoặc thay) thiết lập `key` = `value`.
    ///
    /// # Errors
    /// Lỗi SQLite hoặc lỗi tuần tự hoá `value`.
    pub async fn set_setting<T: Serialize + ?Sized>(&self, key: &str, value: &T) -> Result<()> {
        let json = serde_json::to_string(value)?;
        sqlx::query(
            "INSERT INTO project_setting (key, value, updated_at) VALUES (?, ?, ?)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        )
        .bind(key)
        .bind(json)
        .bind(now_ms())
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
