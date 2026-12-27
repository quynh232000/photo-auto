//! Ngoại lệ của bước soát lỗi trước khi giao (bảng `delivery_exception`, migration 0009): những mục người dùng đã
//! đánh dấu "cố ý". `pa-catalog` không biết từng loại lỗi: tầng trên đặt tên loại (`check_kind`).

use crate::catalog::{Catalog, now_ms};
use crate::error::Result;
use crate::model::PhotoId;
use std::collections::HashSet;

/// Một mục được đánh dấu "cố ý".
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeliveryException {
    /// Loại lỗi, do tầng trên đặt tên.
    pub check: String,
    /// Ảnh; với lỗi của một cặp là ảnh có id nhỏ hơn.
    pub photo: PhotoId,
    /// Ảnh kia của cặp; bằng `photo` khi lỗi chỉ dính tới một ảnh.
    pub other: PhotoId,
}

impl DeliveryException {
    /// Ngoại lệ cho một ảnh.
    pub fn single(check: &str, photo: PhotoId) -> Self {
        Self::pair(check, photo, photo)
    }

    /// Ngoại lệ cho một cặp ảnh, không phân biệt thứ tự.
    pub fn pair(check: &str, a: PhotoId, b: PhotoId) -> Self {
        Self {
            check: check.to_string(),
            photo: PhotoId(a.0.min(b.0)),
            other: PhotoId(a.0.max(b.0)),
        }
    }
}

impl Catalog {
    /// Mọi ngoại lệ của dự án.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn delivery_exceptions(&self) -> Result<HashSet<DeliveryException>> {
        let rows: Vec<(String, PhotoId, PhotoId)> =
            sqlx::query_as("SELECT check_kind, photo_id, other_id FROM delivery_exception")
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .into_iter()
            .map(|(check, photo, other)| DeliveryException { check, photo, other })
            .collect())
    }

    /// Ghi thêm ngoại lệ, trong một giao dịch. Mục đã có thì giữ nguyên.
    ///
    /// # Errors
    /// Ảnh không tồn tại (vi phạm khoá ngoại) hoặc lỗi SQLite; khi lỗi không ghi mục nào.
    pub async fn add_delivery_exceptions(&self, items: &[DeliveryException]) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for e in items {
            sqlx::query(
                "INSERT INTO delivery_exception (check_kind, photo_id, other_id, created_at)
                 VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING",
            )
            .bind(&e.check)
            .bind(e.photo)
            .bind(e.other)
            .bind(now_ms())
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Xoá mọi ngoại lệ, để lần soát sau báo lại từ đầu. Trả số mục đã xoá.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn clear_delivery_exceptions(&self) -> Result<u64> {
        let r = sqlx::query("DELETE FROM delivery_exception")
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }
}
