//! Phần lễ của từng ảnh (bảng `photo_ceremony`, migration 0012). `pa-catalog` chỉ giữ id của phần; tên và danh sách phần
//! do tầng app định nghĩa trong thiết lập dự án.

use crate::catalog::Catalog;
use crate::error::Result;
use crate::model::PhotoId;
use std::collections::HashMap;

impl Catalog {
    /// Phần lễ của mọi ảnh đã đặt.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn photo_ceremonies(&self) -> Result<HashMap<PhotoId, String>> {
        let rows: Vec<(PhotoId, String)> = sqlx::query_as("SELECT photo_id, ceremony_id FROM photo_ceremony")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.into_iter().collect())
    }

    /// Đặt phần lễ `ceremony` cho các ảnh `ids`, trong một giao dịch; `None` là bỏ nhãn.
    ///
    /// # Errors
    /// Ảnh không tồn tại (vi phạm khoá ngoại) hoặc lỗi SQLite; khi lỗi không ảnh nào đổi.
    pub async fn set_photo_ceremony(&self, ids: &[PhotoId], ceremony: Option<&str>) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for id in ids {
            let query = match ceremony {
                Some(c) => sqlx::query(
                    "INSERT INTO photo_ceremony (photo_id, ceremony_id) VALUES (?, ?)
                     ON CONFLICT (photo_id) DO UPDATE SET ceremony_id = excluded.ceremony_id",
                )
                .bind(id)
                .bind(c),
                None => sqlx::query("DELETE FROM photo_ceremony WHERE photo_id = ?").bind(id),
            };
            query.execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
