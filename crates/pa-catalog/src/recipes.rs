//! Recipe và lịch sử chỉnh (ADR-04: SQLite là nguồn sự thật; `.pa.json` chỉ là bản sao, do
//! tầng khác ghi). `pa-catalog` lưu JSON nguyên vẹn, không diễn giải nội dung recipe.

use crate::catalog::{Catalog, now_ms};
use crate::error::{CatalogError, Result};
use crate::model::{HistoryEntry, PhotoId, StoredRecipe};

impl Catalog {
    /// Recipe hiện tại của ảnh; `None` nếu ảnh chưa được chỉnh.
    pub async fn recipe(&self, photo: PhotoId) -> Result<Option<StoredRecipe>> {
        let row: Option<(i64, String, String, i64)> = sqlx::query_as(
            "SELECT schema_version, engine_version, recipe, updated_at FROM edit_recipe WHERE photo_id = ?",
        )
        .bind(photo)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|(schema_version, engine_version, recipe, updated_at)| {
            Ok(StoredRecipe {
                schema_version,
                engine_version,
                recipe: serde_json::from_str(&recipe)?,
                updated_at,
            })
        })
        .transpose()
    }

    /// Lưu recipe mới cho ảnh và thêm một mục lịch sử nhãn `label`, trong một giao dịch.
    /// Trả `seq` của mục lịch sử vừa thêm.
    ///
    /// # Errors
    /// [`CatalogError::Missing`] nếu ảnh không tồn tại (vi phạm khoá ngoại); lỗi SQLite.
    pub async fn save_recipe(
        &self,
        photo: PhotoId,
        schema_version: i64,
        engine_version: &str,
        recipe: &serde_json::Value,
        label: &str,
    ) -> Result<i64> {
        let json = serde_json::to_string(recipe)?;
        let now = now_ms();
        let mut tx = self.pool.begin().await?;
        let upsert = sqlx::query(
            "INSERT INTO edit_recipe (photo_id, schema_version, engine_version, recipe, updated_at)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (photo_id) DO UPDATE SET schema_version = excluded.schema_version,
                engine_version = excluded.engine_version, recipe = excluded.recipe,
                updated_at = excluded.updated_at",
        )
        .bind(photo)
        .bind(schema_version)
        .bind(engine_version)
        .bind(&json)
        .bind(now)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(e)) = &upsert
            && e.is_foreign_key_violation()
        {
            return Err(CatalogError::Missing("photo"));
        }
        upsert?;
        let seq: i64 = sqlx::query_scalar(
            "INSERT INTO edit_history (photo_id, seq, label, recipe, created_at)
             VALUES (?1, (SELECT COALESCE(MAX(seq), 0) + 1 FROM edit_history WHERE photo_id = ?1), ?2, ?3, ?4)
             RETURNING seq",
        )
        .bind(photo)
        .bind(label)
        .bind(&json)
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(seq)
    }

    /// Ảnh chưa có recipe trong catalog: `(id, source_path)`, theo id tăng dần.
    ///
    /// Dùng để tìm ảnh có thể khôi phục từ sidecar `.pa.json` sau khi nhập (ADR-04: ảnh đã có
    /// recipe thì catalog thắng, không đề xuất khôi phục).
    pub async fn unedited_photos(&self) -> Result<Vec<(PhotoId, String)>> {
        Ok(sqlx::query_as(
            "SELECT p.id, p.source_path FROM photo p
             WHERE NOT EXISTS (SELECT 1 FROM edit_recipe r WHERE r.photo_id = p.id)
             ORDER BY p.id",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Lịch sử chỉnh của ảnh, cũ → mới (không kèm nội dung recipe).
    pub async fn history(&self, photo: PhotoId) -> Result<Vec<HistoryEntry>> {
        Ok(
            sqlx::query_as("SELECT seq, label, created_at FROM edit_history WHERE photo_id = ? ORDER BY seq")
                .bind(photo)
                .fetch_all(&self.pool)
                .await?,
        )
    }

    /// Nội dung recipe tại mục lịch sử `seq` (để xem lại hoặc quay về).
    ///
    /// # Errors
    /// [`CatalogError::Missing`] nếu không có mục đó.
    pub async fn history_recipe(&self, photo: PhotoId, seq: i64) -> Result<serde_json::Value> {
        let json: String = sqlx::query_scalar("SELECT recipe FROM edit_history WHERE photo_id = ? AND seq = ?")
            .bind(photo)
            .bind(seq)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(CatalogError::Missing("history entry"))?;
        Ok(serde_json::from_str(&json)?)
    }
}
