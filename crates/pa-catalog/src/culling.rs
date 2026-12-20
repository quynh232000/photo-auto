//! Kết quả AI Culling (bảng `burst_group`, `quality_score`, migration 0006) và việc áp đề xuất
//! vào cờ của ảnh.
//!
//! `pa-catalog` không tự chấm điểm: tầng trên (`pa-culling` qua `pa-desktop`) đưa kết quả vào.
//! Phần ở đây giữ các bất biến của 02-domain: quyết định của người dùng (`flag_source = user`)
//! không bao giờ bị đè, và mỗi nhóm có tối đa một Pick do AI đặt.

use crate::catalog::Catalog;
use crate::error::{CatalogError, Result};
use crate::model::{Flag, Photo, PhotoId};
use crate::photos::photo_columns;
use serde::Serialize;

/// Một nhóm ảnh chụp liên tiếp cần ghi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBurst {
    /// Ảnh trong nhóm theo thứ tự chụp, từ 2 ảnh; ảnh đầu là id của nhóm.
    pub members: Vec<PhotoId>,
    /// Ảnh tốt nhất nhóm (phải nằm trong `members`).
    pub best: PhotoId,
}

/// Điểm và đề xuất của một ảnh cần ghi.
#[derive(Debug, Clone, PartialEq)]
pub struct NewScore {
    /// Ảnh được chấm.
    pub photo_id: PhotoId,
    /// Điểm tổng 0..1.
    pub overall: f64,
    /// Đề xuất của AI (`None` = không đề xuất).
    pub suggestion: Flag,
    /// Điểm thành phần và lý do, dạng JSON do tầng trên định nghĩa.
    pub detail: serde_json::Value,
}

/// Số cờ thực sự được đặt sau khi áp đề xuất.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedFlags {
    /// Số ảnh được AI đặt Pick.
    pub picked: u64,
    /// Số ảnh được AI đặt Reject.
    pub rejected: u64,
}

/// Điểm đã lưu của một ảnh, kèm nhóm của nó.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredScore {
    /// Ảnh.
    pub photo_id: PhotoId,
    /// Nhóm chụp liên tiếp, `None` = ảnh lẻ.
    pub burst_id: Option<i64>,
    /// Số ảnh trong nhóm (0 với ảnh lẻ).
    pub burst_size: i64,
    /// Là ảnh tốt nhất của nhóm.
    pub is_best: bool,
    /// Điểm tổng 0..1.
    pub overall: f64,
    /// Đề xuất của AI.
    pub suggestion: Flag,
    /// Điểm thành phần và lý do.
    pub detail: serde_json::Value,
}

impl Catalog {
    /// Thay toàn bộ kết quả culling và áp đề xuất vào cờ, trong **một giao dịch**.
    ///
    /// Cờ AI của lần trước bị gỡ rồi đặt lại theo `scores`. Ảnh người dùng đã quyết định giữ
    /// nguyên; nhóm đã có Pick của người dùng thì AI không Pick thêm ảnh khác trong nhóm.
    ///
    /// # Errors
    /// [`CatalogError::Missing`] nếu một ảnh không còn trong catalog; lỗi SQLite hoặc JSON. Khi
    /// lỗi, kết quả và cờ cũ giữ nguyên.
    pub async fn replace_culling(
        &self,
        bursts: &[NewBurst],
        scores: &[NewScore],
        scorer_ref: &str,
    ) -> Result<AppliedFlags> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM quality_score").execute(&mut *tx).await?;
        sqlx::query("DELETE FROM burst_group").execute(&mut *tx).await?;
        for b in bursts {
            let Some(first) = b.members.first() else { continue };
            sqlx::query("INSERT INTO burst_group (id, best_photo_id) VALUES (?, ?)")
                .bind(first)
                .bind(b.best)
                .execute(&mut *tx)
                .await
                .map_err(missing_photo)?;
        }
        for s in scores {
            sqlx::query(
                "INSERT INTO quality_score (photo_id, overall, suggestion, detail, scorer_ref)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(s.photo_id)
            .bind(s.overall)
            .bind(s.suggestion)
            .bind(serde_json::to_string(&s.detail)?)
            .bind(scorer_ref)
            .execute(&mut *tx)
            .await
            .map_err(missing_photo)?;
        }
        for b in bursts {
            for m in &b.members {
                sqlx::query("UPDATE quality_score SET burst_id = ? WHERE photo_id = ?")
                    .bind(b.members[0])
                    .bind(m)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        sqlx::query("UPDATE photo SET flag = 'none' WHERE flag_source = 'ai' AND flag <> 'none'")
            .execute(&mut *tx)
            .await?;
        let rejected = sqlx::query(
            "UPDATE photo SET flag = 'reject' WHERE flag_source = 'ai'
               AND id IN (SELECT photo_id FROM quality_score WHERE suggestion = 'reject')",
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let picked = sqlx::query(
            "UPDATE photo SET flag = 'pick' WHERE flag_source = 'ai'
               AND id IN (SELECT q.photo_id FROM quality_score q WHERE q.suggestion = 'pick'
                 AND (q.burst_id IS NULL OR q.burst_id NOT IN (
                   SELECT o.burst_id FROM quality_score o JOIN photo p ON p.id = o.photo_id
                   WHERE o.burst_id IS NOT NULL AND p.flag = 'pick' AND p.flag_source = 'user')))",
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        tx.commit().await?;
        Ok(AppliedFlags { picked, rejected })
    }

    /// Gỡ mọi cờ do AI đặt (giữ điểm và nhóm). Trả số ảnh bị gỡ cờ.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn clear_ai_flags(&self) -> Result<u64> {
        let r = sqlx::query("UPDATE photo SET flag = 'none' WHERE flag_source = 'ai' AND flag <> 'none'")
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }

    /// Điểm, đề xuất và nhóm của mọi ảnh đã chấm, theo `photo_id`.
    ///
    /// # Errors
    /// Lỗi SQLite hoặc JSON đã lưu hỏng.
    pub async fn scores(&self) -> Result<Vec<StoredScore>> {
        type Row = (PhotoId, Option<i64>, i64, bool, f64, Flag, String);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT q.photo_id, q.burst_id, COALESCE(n.size, 0), COALESCE(b.best_photo_id = q.photo_id, 0),
                    q.overall, q.suggestion, q.detail
             FROM quality_score q
             LEFT JOIN burst_group b ON b.id = q.burst_id
             LEFT JOIN (SELECT burst_id, COUNT(*) AS size FROM quality_score
                        WHERE burst_id IS NOT NULL GROUP BY burst_id) n ON n.burst_id = q.burst_id
             ORDER BY q.photo_id",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(StoredScore {
                    photo_id: r.0,
                    burst_id: r.1,
                    burst_size: r.2,
                    is_best: r.3,
                    overall: r.4,
                    suggestion: r.5,
                    detail: serde_json::from_str(&r.6)?,
                })
            })
            .collect()
    }

    /// Các ảnh của một nhóm theo thứ tự chụp (rỗng nếu nhóm không còn).
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn burst_photos(&self, burst_id: i64) -> Result<Vec<Photo>> {
        Ok(sqlx::query_as(concat!(
            "SELECT ",
            photo_columns!(),
            " FROM photo WHERE id IN (SELECT photo_id FROM quality_score WHERE burst_id = ?)
              ORDER BY capture_time IS NULL, capture_time, source_path, id"
        ))
        .bind(burst_id)
        .fetch_all(&self.pool)
        .await?)
    }
}

/// Đổi lỗi khoá ngoại (ảnh đã bị xoá) thành [`CatalogError::Missing`].
fn missing_photo(e: sqlx::Error) -> CatalogError {
    match &e {
        sqlx::Error::Database(d) if d.is_foreign_key_violation() => CatalogError::Missing("photo"),
        _ => e.into(),
    }
}
