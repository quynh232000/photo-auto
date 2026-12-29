//! Thân máy trong dự án và độ lệch đồng hồ của từng máy. Độ lệch được cộng sẵn vào
//! [`crate::Photo::capture_time`], nên mọi nơi sắp ảnh theo giờ chụp đều đúng mà không phải biết tới nó. File gốc không đổi.

use crate::catalog::Catalog;
use crate::error::Result;
use crate::model::PhotoId;
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, Transaction};

/// Nhận dạng một thân máy trong dự án.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct CameraId {
    /// Hãng máy.
    pub make: String,
    /// Dòng máy.
    pub model: String,
    /// Serial thân máy; rỗng khi file không ghi hoặc chưa đọc.
    pub serial: String,
}

/// Một thân máy và các ảnh nó chụp.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct CameraBody {
    /// Nhận dạng máy.
    #[sqlx(flatten)]
    #[serde(flatten)]
    pub id: CameraId,
    /// Số ảnh có giờ chụp.
    pub photo_count: i64,
    /// Giờ chụp của ảnh đầu (Unix giây, đã chỉnh).
    pub first_time: i64,
    /// Giờ chụp của ảnh cuối (Unix giây, đã chỉnh).
    pub last_time: i64,
    /// Số giây đang cộng vào đồng hồ máy này; dương = máy chạy chậm.
    pub offset_s: i64,
}

/// Cho ảnh `id` theo độ lệch của các ảnh khác cùng thân máy. Máy chưa có ảnh nào khác thì giữ nguyên.
/// Gọi sau khi thêm ảnh hoặc đổi serial, để cả máy luôn mang một độ lệch.
pub(crate) async fn adopt_clock(tx: &mut Transaction<'_, Sqlite>, id: PhotoId) -> Result<()> {
    sqlx::query(
        "UPDATE photo SET capture_time = capture_time - clock_offset_s + peer.offset_s, clock_offset_s = peer.offset_s
         FROM (SELECT o.clock_offset_s AS offset_s FROM photo me JOIN photo o
                 ON o.camera_make = me.camera_make AND o.camera_model = me.camera_model
                AND IFNULL(o.body_serial, '') = IFNULL(me.body_serial, '') AND o.id <> me.id
               WHERE me.id = ?1 ORDER BY o.id LIMIT 1) AS peer
         WHERE photo.id = ?1 AND photo.clock_offset_s <> peer.offset_s",
    )
    .bind(id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl Catalog {
    /// Các thân máy có ảnh mang giờ chụp, nhiều ảnh nhất trước.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn cameras(&self) -> Result<Vec<CameraBody>> {
        Ok(sqlx::query_as(
            "SELECT camera_make AS make, camera_model AS model, IFNULL(body_serial, '') AS serial,
                COUNT(*) AS photo_count, MIN(capture_time) AS first_time, MAX(capture_time) AS last_time,
                MAX(clock_offset_s) AS offset_s
             FROM photo WHERE capture_time IS NOT NULL
             GROUP BY camera_make, camera_model, IFNULL(body_serial, '')
             ORDER BY photo_count DESC, make, model, serial",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Đặt độ lệch đồng hồ cho các máy trong một giao dịch: `offset_s` giây cộng vào giờ ghi trong file (0 = bỏ
    /// chỉnh, không cộng dồn với lần trước). Trả số ảnh đã đổi giờ.
    ///
    /// # Errors
    /// Lỗi SQLite; khi đó không ảnh nào đổi.
    pub async fn set_camera_clocks(&self, clocks: &[(CameraId, i64)]) -> Result<u64> {
        let mut tx = self.pool.begin().await?;
        let mut changed = 0;
        for (camera, offset_s) in clocks {
            let r = sqlx::query(
                "UPDATE photo SET capture_time = capture_time - clock_offset_s + ?1, clock_offset_s = ?1
                 WHERE camera_make = ?2 AND camera_model = ?3 AND IFNULL(body_serial, '') = ?4
                   AND clock_offset_s <> ?1",
            )
            .bind(offset_s)
            .bind(&camera.make)
            .bind(&camera.model)
            .bind(&camera.serial)
            .execute(&mut *tx)
            .await?;
            changed += r.rows_affected();
        }
        tx.commit().await?;
        Ok(changed)
    }
}
