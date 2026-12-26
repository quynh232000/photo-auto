//! Kết quả phân tích AI thô (bảng `analysis`, migration 0005; 02-domain: Analysis).
//!
//! `pa-catalog` không diễn giải nội dung: tầng trên (`pa-ai`, `pa-desktop`) định nghĩa `kind`,
//! dạng `payload` và `data`. Khoá là `(photo_id, kind, model_ref)`; ghi lại thì thay hàng cũ.
//! Kết quả coi là "còn dùng được" khi `input_hash` trùng `photo.file_hash`.

use crate::catalog::{Catalog, now_ms};
use crate::error::{CatalogError, Result};
use crate::model::{PhotoFilter, PhotoId};
use crate::photos::push_filter;
use serde::Serialize;
use sqlx::{QueryBuilder, Sqlite};

/// Một kết quả phân tích cần ghi.
#[derive(Debug, Clone, PartialEq)]
pub struct NewAnalysis {
    /// Ảnh được phân tích.
    pub photo_id: PhotoId,
    /// Loại kết quả (vd. `faces`, `embedding`, `quality`).
    pub kind: String,
    /// Model tạo ra kết quả, `tên@version`.
    pub model_ref: String,
    /// Băm đầu vào đã phân tích (hiện là `photo.file_hash`).
    pub input_hash: String,
    /// Phần JSON của kết quả.
    pub payload: serde_json::Value,
    /// Phần nhị phân (vd. embedding f16), nếu có.
    pub data: Option<Vec<u8>>,
}

/// Một kết quả phân tích đã lưu.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAnalysis {
    /// Ảnh được phân tích.
    pub photo_id: PhotoId,
    /// Loại kết quả.
    pub kind: String,
    /// Model tạo ra kết quả.
    pub model_ref: String,
    /// Băm đầu vào lúc phân tích.
    pub input_hash: String,
    /// Phần JSON.
    pub payload: serde_json::Value,
    /// Phần nhị phân (không gửi lên UI).
    #[serde(skip)]
    pub data: Option<Vec<u8>>,
    /// Thời điểm ghi (Unix ms).
    pub created_at: i64,
}

/// Một cặp `(kind, model_ref)` cần có để coi ảnh là đã phân tích xong.
pub type AnalysisKey<'a> = (&'a str, &'a str);

type Row = (PhotoId, String, String, String, String, Option<Vec<u8>>, i64);

fn from_row(r: Row) -> Result<StoredAnalysis> {
    Ok(StoredAnalysis {
        photo_id: r.0,
        kind: r.1,
        model_ref: r.2,
        input_hash: r.3,
        payload: serde_json::from_str(&r.4)?,
        data: r.5,
        created_at: r.6,
    })
}

/// Nối điều kiện SQL "ảnh `p` thiếu ít nhất một kết quả hợp lệ trong `keys`" (`keys` khác rỗng).
fn push_missing(q: &mut QueryBuilder<Sqlite>, keys: &[AnalysisKey<'_>]) {
    q.push("(SELECT COUNT(*) FROM analysis a WHERE a.photo_id = p.id AND a.input_hash = p.file_hash AND (");
    for (i, (kind, model)) in keys.iter().enumerate() {
        if i > 0 {
            q.push(" OR ");
        }
        q.push("(a.kind = ")
            .push_bind(kind.to_string())
            .push(" AND a.model_ref = ")
            .push_bind(model.to_string())
            .push(")");
    }
    q.push(")) < ").push_bind(keys.len() as i64);
}

impl Catalog {
    /// Ghi (thêm hoặc thay) các kết quả trong một giao dịch.
    ///
    /// # Errors
    /// [`CatalogError::Missing`] nếu một ảnh không tồn tại; lỗi SQLite hoặc JSON.
    pub async fn save_analyses(&self, items: &[NewAnalysis]) -> Result<()> {
        let now = now_ms();
        let mut tx = self.pool.begin().await?;
        for it in items {
            let res = sqlx::query(
                "INSERT INTO analysis (photo_id, kind, model_ref, input_hash, payload, data, created_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT (photo_id, kind, model_ref) DO UPDATE SET input_hash = excluded.input_hash,
                    payload = excluded.payload, data = excluded.data, created_at = excluded.created_at",
            )
            .bind(it.photo_id)
            .bind(&it.kind)
            .bind(&it.model_ref)
            .bind(&it.input_hash)
            .bind(serde_json::to_string(&it.payload)?)
            .bind(it.data.as_deref())
            .bind(now)
            .execute(&mut *tx)
            .await;
            if let Err(sqlx::Error::Database(e)) = &res
                && e.is_foreign_key_violation()
            {
                return Err(CatalogError::Missing("photo"));
            }
            res?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Mọi kết quả của một ảnh (mọi loại, mọi model), theo `kind` rồi `model_ref`.
    ///
    /// # Errors
    /// Lỗi SQLite hoặc JSON đã lưu hỏng.
    pub async fn analyses(&self, photo: PhotoId) -> Result<Vec<StoredAnalysis>> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT photo_id, kind, model_ref, input_hash, payload, data, created_at
             FROM analysis WHERE photo_id = ? ORDER BY kind, model_ref",
        )
        .bind(photo)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(from_row).collect()
    }

    /// Mọi kết quả **còn hợp lệ** (`input_hash` = `file_hash` hiện tại) của một loại và model,
    /// theo `photo_id`. Dùng cho bước gom (vd. đọc mọi embedding để gom burst).
    ///
    /// # Errors
    /// Lỗi SQLite hoặc JSON đã lưu hỏng.
    pub async fn analyses_of_kind(&self, kind: &str, model_ref: &str) -> Result<Vec<StoredAnalysis>> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT a.photo_id, a.kind, a.model_ref, a.input_hash, a.payload, a.data, a.created_at
             FROM analysis a JOIN photo p ON p.id = a.photo_id
             WHERE a.kind = ? AND a.model_ref = ? AND a.input_hash = p.file_hash ORDER BY a.photo_id",
        )
        .bind(kind)
        .bind(model_ref)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(from_row).collect()
    }

    /// Xoá mọi kết quả loại `kind`, của mọi model. Nội dung cũ được ghi đè chứ không chỉ đánh dấu bỏ, dùng cho dữ liệu
    /// riêng tư (vector khuôn mặt). Trả số kết quả đã xoá.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn erase_analyses(&self, kind: &str) -> Result<u64> {
        let mut conn = self.pool.acquire().await?;
        sqlx::query("PRAGMA secure_delete = ON").execute(&mut *conn).await?;
        let erased = sqlx::query("DELETE FROM analysis WHERE kind = ?")
            .bind(kind)
            .execute(&mut *conn)
            .await;
        sqlx::query("PRAGMA secure_delete = OFF").execute(&mut *conn).await?;
        let erased = erased?.rows_affected();
        // Nhật ký WAL còn giữ các trang cũ. Có người đang đọc thì SQLite dọn nốt ở lần sau hoặc khi đóng dự án.
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&mut *conn)
            .await?;
        Ok(erased)
    }

    /// Ảnh khớp `filter` còn thiếu ít nhất một kết quả hợp lệ trong `keys`: `(id, file_hash)`, theo
    /// id tăng dần. `keys` rỗng thì không ảnh nào thiếu.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn photos_missing_analysis(
        &self,
        keys: &[AnalysisKey<'_>],
        filter: &PhotoFilter,
    ) -> Result<Vec<(PhotoId, String)>> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let mut q = QueryBuilder::new("SELECT p.id, p.file_hash FROM photo p WHERE ");
        push_missing(&mut q, keys);
        push_filter(&mut q, filter);
        q.push(" ORDER BY p.id");
        Ok(q.build_query_as().fetch_all(&self.pool).await?)
    }

    /// Tiến độ phân tích của các ảnh khớp `filter`: `(số ảnh đã đủ mọi kết quả trong keys, tổng số
    /// ảnh)`.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn analysis_progress(&self, keys: &[AnalysisKey<'_>], filter: &PhotoFilter) -> Result<(i64, i64)> {
        let total = self.count_photos(filter).await?;
        if keys.is_empty() {
            return Ok((total, total));
        }
        let mut q = QueryBuilder::new("SELECT COUNT(*) FROM photo p WHERE ");
        push_missing(&mut q, keys);
        push_filter(&mut q, filter);
        let missing: i64 = q.build_query_scalar().fetch_one(&self.pool).await?;
        Ok((total - missing, total))
    }
}
