//! Bộ sưu tập: nhóm ảnh có tên do người dùng lập (vd. "Khách chọn"), độc lập với cờ/sao/nhãn. Lọc lưới theo
//! bộ sưu tập bằng [`crate::PhotoFilter::collection_id`].

use crate::catalog::{Catalog, now_ms};
use crate::error::{CatalogError, Result};
use crate::model::{Collection, CollectionId, PhotoId};
use crate::photos::ids_json;
use sqlx::{Sqlite, Transaction};

/// Thêm ảnh vào bộ sưu tập trong giao dịch `tx`. Trả số ảnh mới thêm; id ảnh không tồn tại bị bỏ qua.
async fn insert_photos(tx: &mut Transaction<'_, Sqlite>, id: CollectionId, photos: &[PhotoId]) -> Result<u64> {
    let r = sqlx::query(
        "INSERT INTO collection_photo (collection_id, photo_id)
         SELECT ?, id FROM photo WHERE id IN (SELECT value FROM json_each(?))
         ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(ids_json(photos))
    .execute(&mut **tx)
    .await?;
    Ok(r.rows_affected())
}

impl Catalog {
    /// Mọi bộ sưu tập kèm số ảnh, cũ nhất trước.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn collections(&self) -> Result<Vec<Collection>> {
        Ok(sqlx::query_as(
            "SELECT id, name, created_at,
                (SELECT COUNT(*) FROM collection_photo WHERE collection_id = collection.id) AS photo_count
             FROM collection ORDER BY created_at, id",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Tạo bộ sưu tập `name` gồm `photos`, trong một giao dịch.
    ///
    /// # Errors
    /// [`CatalogError::DuplicateName`] khi đã có bộ sưu tập cùng tên; lỗi SQLite.
    pub async fn create_collection(&self, name: &str, photos: &[PhotoId]) -> Result<CollectionId> {
        let mut tx = self.pool.begin().await?;
        let id: CollectionId =
            sqlx::query_scalar("INSERT INTO collection (name, created_at) VALUES (?, ?) RETURNING id")
                .bind(name)
                .bind(now_ms())
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| match e.as_database_error() {
                    Some(db) if db.is_unique_violation() => CatalogError::DuplicateName(name.to_string()),
                    _ => e.into(),
                })?;
        insert_photos(&mut tx, id, photos).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Thêm `photos` vào bộ sưu tập đã có. Trả số ảnh mới thêm (ảnh đã có sẵn không tính).
    ///
    /// # Errors
    /// Bộ sưu tập không tồn tại (vi phạm khoá ngoại) hoặc lỗi SQLite.
    pub async fn add_to_collection(&self, id: CollectionId, photos: &[PhotoId]) -> Result<u64> {
        let mut tx = self.pool.begin().await?;
        let added = insert_photos(&mut tx, id, photos).await?;
        tx.commit().await?;
        Ok(added)
    }

    /// Bỏ `photos` khỏi bộ sưu tập (ảnh vẫn ở trong dự án). Trả số ảnh đã bỏ.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn remove_from_collection(&self, id: CollectionId, photos: &[PhotoId]) -> Result<u64> {
        let r = sqlx::query(
            "DELETE FROM collection_photo WHERE collection_id = ?
             AND photo_id IN (SELECT value FROM json_each(?))",
        )
        .bind(id)
        .bind(ids_json(photos))
        .execute(&self.pool)
        .await?;
        Ok(r.rows_affected())
    }

    /// Xoá bộ sưu tập; ảnh trong đó giữ nguyên. Trả `false` nếu không có bộ sưu tập này.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn delete_collection(&self, id: CollectionId) -> Result<bool> {
        let r = sqlx::query("DELETE FROM collection WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }
}
