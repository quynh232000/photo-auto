//! Recipe và lịch sử chỉnh (ADR-04: SQLite là nguồn sự thật; `.pa.json` chỉ là bản sao, do
//! tầng khác ghi). `pa-catalog` lưu JSON nguyên vẹn, không diễn giải nội dung recipe.

use crate::catalog::{Catalog, now_ms};
use crate::error::{CatalogError, Result};
use crate::model::{HistoryEntry, PhotoId, StoredRecipe};
use sqlx::SqliteConnection;
use std::time::Duration;

/// Recipe cần lưu cho một ảnh.
#[derive(Debug, Clone, PartialEq)]
pub struct NewRecipe {
    /// Ảnh.
    pub photo_id: PhotoId,
    /// Phiên bản schema của `recipe`.
    pub schema_version: i64,
    /// Phiên bản engine màu.
    pub engine_version: String,
    /// Nội dung recipe.
    pub recipe: serde_json::Value,
}

/// Ghi một recipe và mục lịch sử của nó trên kết nối `conn` (thường là một giao dịch đang mở). Trả
/// `seq` của mục lịch sử. `merge_within`: xem [`Catalog::save_recipes`].
pub(crate) async fn write_recipe(
    conn: &mut SqliteConnection,
    new: &NewRecipe,
    label: &str,
    now: i64,
    merge_within: Option<Duration>,
) -> Result<i64> {
    let json = serde_json::to_string(&new.recipe)?;
    sqlx::query(
        "INSERT INTO edit_recipe (photo_id, schema_version, engine_version, recipe, updated_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (photo_id) DO UPDATE SET schema_version = excluded.schema_version,
            engine_version = excluded.engine_version, recipe = excluded.recipe,
            updated_at = excluded.updated_at",
    )
    .bind(new.photo_id)
    .bind(new.schema_version)
    .bind(&new.engine_version)
    .bind(&json)
    .bind(now)
    .execute(&mut *conn)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(d) if d.is_foreign_key_violation() => CatalogError::Missing("photo"),
        _ => e.into(),
    })?;
    if let Some(window) = merge_within {
        let oldest = now - i64::try_from(window.as_millis()).unwrap_or(i64::MAX);
        let merged: Option<i64> = sqlx::query_scalar(
            "UPDATE edit_history SET recipe = ?1, created_at = ?2
             WHERE photo_id = ?3 AND label = ?4 AND created_at >= ?5
               AND seq = (SELECT MAX(seq) FROM edit_history WHERE photo_id = ?3)
             RETURNING seq",
        )
        .bind(&json)
        .bind(now)
        .bind(new.photo_id)
        .bind(label)
        .bind(oldest)
        .fetch_optional(&mut *conn)
        .await?;
        if let Some(seq) = merged {
            return Ok(seq);
        }
    }
    Ok(sqlx::query_scalar(
        "INSERT INTO edit_history (photo_id, seq, label, recipe, created_at)
         VALUES (?1, (SELECT COALESCE(MAX(seq), 0) + 1 FROM edit_history WHERE photo_id = ?1), ?2, ?3, ?4)
         RETURNING seq",
    )
    .bind(new.photo_id)
    .bind(label)
    .bind(&json)
    .bind(now)
    .fetch_one(&mut *conn)
    .await?)
}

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
        let new = NewRecipe {
            photo_id: photo,
            schema_version,
            engine_version: engine_version.to_owned(),
            recipe: recipe.clone(),
        };
        let mut tx = self.pool.begin().await?;
        let seq = write_recipe(&mut tx, &new, label, now_ms(), None).await?;
        tx.commit().await?;
        Ok(seq)
    }

    /// Lưu recipe cho nhiều ảnh trong **một giao dịch**, mỗi ảnh một mục lịch sử nhãn `label`.
    ///
    /// `merge_within`: nếu mục lịch sử mới nhất của ảnh có cùng nhãn và mới hơn khoảng này thì ghi đè
    /// lên nó thay vì thêm mục mới, để kéo một thanh trượt không sinh hàng chục mục.
    ///
    /// # Errors
    /// [`CatalogError::Missing`] nếu một ảnh không tồn tại; lỗi SQLite hoặc JSON. Khi lỗi, không ảnh
    /// nào bị đổi.
    pub async fn save_recipes(&self, recipes: &[NewRecipe], label: &str, merge_within: Option<Duration>) -> Result<()> {
        let now = now_ms();
        let mut tx = self.pool.begin().await?;
        for r in recipes {
            write_recipe(&mut tx, r, label, now, merge_within).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Recipe của mọi ảnh đã có recipe, theo id ảnh tăng dần. Dùng cho thao tác hàng loạt, thay vì
    /// gọi [`Self::recipe`] hàng nghìn lần.
    ///
    /// # Errors
    /// Lỗi SQLite hoặc JSON đã lưu hỏng.
    pub async fn recipes(&self) -> Result<Vec<(PhotoId, serde_json::Value)>> {
        let rows: Vec<(PhotoId, String)> = sqlx::query_as("SELECT photo_id, recipe FROM edit_recipe ORDER BY photo_id")
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter()
            .map(|(id, json)| Ok((id, serde_json::from_str(&json)?)))
            .collect()
    }

    /// Số ảnh theo từng `engine_version` của recipe, để biết dự án còn ảnh nào của engine màu cũ.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn recipe_engines(&self) -> Result<Vec<(String, i64)>> {
        Ok(
            sqlx::query_as("SELECT engine_version, COUNT(*) FROM edit_recipe GROUP BY engine_version ORDER BY 1")
                .fetch_all(&self.pool)
                .await?,
        )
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
