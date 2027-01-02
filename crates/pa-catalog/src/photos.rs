//! Truy vấn ảnh: nhập (upsert theo lô), liệt kê/lọc/đếm cho lưới, đánh cờ/sao/nhãn màu.

use crate::cameras::adopt_clock;
use crate::catalog::{Catalog, now_ms};
use crate::error::{CatalogError, Result};
use crate::model::{ColorLabel, Flag, FlagSource, NewPhoto, Page, Photo, PhotoFilter, PhotoId, SourceId};
use sqlx::{QueryBuilder, Sqlite};

/// Cột trả về cho [`Photo`]. Dạng macro để ghép bằng `concat!` thành chuỗi SQL tĩnh
/// (sqlx 0.9 chỉ nhận SQL `&'static str` để chặn SQL injection từ chuỗi dựng động).
macro_rules! photo_columns {
    () => {
        "id, source_id, source_path, sidecar_jpeg_path, file_hash, file_size, \
         camera_make, camera_model, body_serial, lens, capture_time, clock_offset_s, iso, shutter_s, aperture, focal_mm, \
         width, height, orientation, flag, flag_source, rating, color_label, decode_support, imported_at, \
         EXISTS (SELECT 1 FROM edit_recipe r WHERE r.photo_id = photo.id AND r.edited = 1) AS edited"
    };
}

pub(crate) use photo_columns;

/// Thứ tự mặc định của lưới: theo thời điểm chụp, ảnh thiếu thời điểm xếp cuối, rồi theo id.
const ORDER: &str = " ORDER BY capture_time IS NULL, capture_time, id";

/// Thêm điều kiện lọc vào câu truy vấn (sau `WHERE 1 = 1`). Bảng `photo` phải là bảng duy nhất ở
/// mức ngoài của câu truy vấn, vì tên cột không kèm tên bảng.
pub(crate) fn push_filter(q: &mut QueryBuilder<Sqlite>, f: &PhotoFilter) {
    if let Some(flag) = f.flag {
        q.push(" AND flag = ").push_bind(flag);
    }
    if let Some(flag) = f.exclude_flag {
        q.push(" AND flag <> ").push_bind(flag);
    }
    if let Some(r) = f.min_rating {
        q.push(" AND rating >= ").push_bind(r);
    }
    if let Some(c) = f.color_label {
        q.push(" AND color_label = ").push_bind(c);
    }
    if let Some(s) = f.source_id {
        q.push(" AND source_id = ").push_bind(s);
    }
    if let Some(edited) = f.edited {
        q.push(if edited { " AND id IN " } else { " AND id NOT IN " })
            .push("(SELECT photo_id FROM edit_recipe WHERE edited = 1)");
    }
    if let Some(s) = f.min_score {
        q.push(" AND id IN (SELECT photo_id FROM quality_score WHERE overall >= ")
            .push_bind(s)
            .push(")");
    }
    if let Some(c) = f.collection_id {
        q.push(" AND id IN (SELECT photo_id FROM collection_photo WHERE collection_id = ")
            .push_bind(c)
            .push(")");
    }
    if f.collapse_bursts && f.flag.is_none() && f.collection_id.is_none() {
        q.push(
            " AND (flag = 'pick' OR id NOT IN (SELECT q.photo_id FROM quality_score q
               JOIN burst_group b ON b.id = q.burst_id WHERE b.best_photo_id <> q.photo_id))",
        );
    }
}

/// Đổi danh sách id thành mảng JSON để dùng với `json_each(?)` (một tham số cho mọi id).
pub(crate) fn ids_json(ids: &[PhotoId]) -> String {
    serde_json::to_string(&ids.iter().map(|i| i.0).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into())
}

impl Catalog {
    /// Nhập một lô ảnh của thư mục nguồn `source` trong **một giao dịch**.
    ///
    /// Idempotent theo `source_path`: ảnh đã có thì chỉ cập nhật thông tin file/EXIF, **giữ**
    /// cờ, sao, nhãn và recipe. Trả về id theo đúng thứ tự `photos`.
    /// Ảnh của máy đã chỉnh giờ được cộng luôn độ lệch của máy đó.
    /// Gợi ý: lô 200–500 ảnh để UI thấy ảnh hiện dần mà không tốn nhiều giao dịch.
    pub async fn upsert_photos(&self, source: SourceId, photos: &[NewPhoto]) -> Result<Vec<PhotoId>> {
        let now = now_ms();
        let mut tx = self.pool.begin().await?;
        let mut ids = Vec::with_capacity(photos.len());
        for p in photos {
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO photo (source_id, source_path, sidecar_jpeg_path, file_hash, file_size,
                    camera_make, camera_model, body_serial, lens, capture_time, iso, shutter_s, aperture, focal_mm,
                    width, height, orientation, decode_support, imported_at, flag_source)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'ai')
                 ON CONFLICT (source_path) DO UPDATE SET
                    sidecar_jpeg_path = excluded.sidecar_jpeg_path, file_hash = excluded.file_hash,
                    file_size = excluded.file_size, camera_make = excluded.camera_make,
                    camera_model = excluded.camera_model, body_serial = excluded.body_serial, lens = excluded.lens,
                    capture_time = excluded.capture_time + photo.clock_offset_s, iso = excluded.iso,
                    shutter_s = excluded.shutter_s, aperture = excluded.aperture,
                    focal_mm = excluded.focal_mm, width = excluded.width, height = excluded.height,
                    orientation = excluded.orientation, decode_support = excluded.decode_support
                 RETURNING id",
            )
            .bind(source)
            .bind(&p.source_path)
            .bind(&p.sidecar_jpeg_path)
            .bind(&p.file_hash)
            .bind(p.file_size)
            .bind(&p.camera_make)
            .bind(&p.camera_model)
            .bind(&p.body_serial)
            .bind(&p.lens)
            .bind(p.capture_time)
            .bind(p.iso)
            .bind(p.shutter_s)
            .bind(p.aperture)
            .bind(p.focal_mm)
            .bind(p.width)
            .bind(p.height)
            .bind(p.orientation.clamp(1, 8))
            .bind(p.decode_support)
            .bind(now)
            .fetch_one(&mut *tx)
            .await?;
            adopt_clock(&mut tx, PhotoId(id)).await?;
            ids.push(PhotoId(id));
        }
        tx.commit().await?;
        Ok(ids)
    }

    /// Id và đường dẫn các ảnh chưa đọc serial thân máy (nhập trước migration 0010), theo id.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn photos_without_serial(&self) -> Result<Vec<(PhotoId, String)>> {
        Ok(
            sqlx::query_as("SELECT id, source_path FROM photo WHERE body_serial IS NULL ORDER BY id")
                .fetch_all(&self.pool)
                .await?,
        )
    }

    /// Ghi serial thân máy đọc bổ sung (chuỗi rỗng = file không ghi) trong một giao dịch. Ảnh đã có serial giữ
    /// nguyên, để không đè kết quả của một lượt nhập lại chạy cùng lúc.
    ///
    /// # Errors
    /// Lỗi SQLite; khi đó không ảnh nào đổi.
    pub async fn set_body_serials(&self, serials: &[(PhotoId, String)]) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for (id, serial) in serials {
            sqlx::query("UPDATE photo SET body_serial = ? WHERE id = ? AND body_serial IS NULL")
                .bind(serial)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            adopt_clock(&mut tx, *id).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Một ảnh theo id.
    ///
    /// # Errors
    /// [`CatalogError::Missing`] nếu không có.
    pub async fn photo(&self, id: PhotoId) -> Result<Photo> {
        sqlx::query_as(concat!("SELECT ", photo_columns!(), " FROM photo WHERE id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(CatalogError::Missing("photo"))
    }

    /// Một trang ảnh cho lưới, theo bộ lọc và thứ tự mặc định (thời điểm chụp).
    pub async fn list_photos(&self, filter: &PhotoFilter, page: Page) -> Result<Vec<Photo>> {
        let mut q = QueryBuilder::new(concat!("SELECT ", photo_columns!(), " FROM photo WHERE 1 = 1"));
        push_filter(&mut q, filter);
        q.push(ORDER);
        q.push(" LIMIT ").push_bind(page.limit.clamp(1, 5000));
        q.push(" OFFSET ").push_bind(page.offset.max(0));
        Ok(q.build_query_as().fetch_all(&self.pool).await?)
    }

    /// Mọi ảnh khớp bộ lọc, theo thứ tự mặc định, không phân trang. Dùng cho thao tác trên cả dự án;
    /// lưới thì dùng [`Self::list_photos`].
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn photos(&self, filter: &PhotoFilter) -> Result<Vec<Photo>> {
        let mut q = QueryBuilder::new(concat!("SELECT ", photo_columns!(), " FROM photo WHERE 1 = 1"));
        push_filter(&mut q, filter);
        q.push(ORDER);
        Ok(q.build_query_as().fetch_all(&self.pool).await?)
    }

    /// Đếm ảnh khớp bộ lọc (cho thanh cuộn của lưới ảo hoá).
    pub async fn count_photos(&self, filter: &PhotoFilter) -> Result<i64> {
        let mut q = QueryBuilder::new("SELECT COUNT(*) FROM photo WHERE 1 = 1");
        push_filter(&mut q, filter);
        Ok(q.build_query_scalar().fetch_one(&self.pool).await?)
    }

    /// Đặt cờ cho nhiều ảnh. Trả số ảnh đã đổi.
    ///
    /// Với `FlagSource::Ai`, **không** đè quyết định của người dùng, kể cả quyết định bỏ cờ: chỉ
    /// đổi ảnh người dùng chưa đụng tới.
    pub async fn set_flag(&self, ids: &[PhotoId], flag: Flag, source: FlagSource) -> Result<u64> {
        let sql = match source {
            FlagSource::User => {
                "UPDATE photo SET flag = ?, flag_source = ? WHERE id IN (SELECT value FROM json_each(?))"
            }
            FlagSource::Ai => {
                "UPDATE photo SET flag = ?, flag_source = ? WHERE id IN (SELECT value FROM json_each(?))
                 AND flag_source = 'ai'"
            }
        };
        let r = sqlx::query(sql)
            .bind(flag)
            .bind(source)
            .bind(ids_json(ids))
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }

    /// Đặt số sao (kẹp về 0–5) cho nhiều ảnh. Trả số ảnh đã đổi.
    pub async fn set_rating(&self, ids: &[PhotoId], rating: i64) -> Result<u64> {
        let r = sqlx::query("UPDATE photo SET rating = ? WHERE id IN (SELECT value FROM json_each(?))")
            .bind(rating.clamp(0, 5))
            .bind(ids_json(ids))
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }

    /// Đặt nhãn màu cho nhiều ảnh. Trả số ảnh đã đổi.
    pub async fn set_color_label(&self, ids: &[PhotoId], label: ColorLabel) -> Result<u64> {
        let r = sqlx::query("UPDATE photo SET color_label = ? WHERE id IN (SELECT value FROM json_each(?))")
            .bind(label)
            .bind(ids_json(ids))
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }
}
