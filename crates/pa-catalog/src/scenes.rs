//! Cảnh của Smart Normalize (bảng `scene`, `scene_photo`, migration 0007; 02-domain:
//! SceneCluster).
//!
//! `pa-catalog` không tự chia cảnh: tầng trên (`pa-normalize` qua `pa-desktop`) đưa kết quả vào.
//! Mọi thay đổi (chạy lại, chỉnh, khoá, tách, gộp) đi qua một hàm [`Catalog::replace_scenes`], ghi
//! cảnh và recipe của các ảnh liên quan trong **một giao dịch**: không bao giờ có cảnh đã đổi mà
//! ảnh còn giữ giá trị cũ.

use crate::catalog::{Catalog, now_ms};
use crate::error::{CatalogError, Result};
use crate::model::PhotoId;
use crate::recipes::{NewRecipe, write_recipe};
use serde::Serialize;
use std::collections::HashMap;
use std::time::Duration;

/// Giá trị máy tính cho một ảnh trong cảnh, chưa cộng phần chỉnh của người dùng.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenePhoto {
    /// Ảnh.
    pub photo_id: PhotoId,
    /// Bù phơi sáng (EV).
    pub ev: f64,
    /// Nhiệt độ màu của recipe (Kelvin; 6500 = giữ WB lúc chụp).
    pub temp: f64,
    /// Tint của recipe.
    pub tint: f64,
}

/// Một cảnh: ảnh chụp dưới cùng một ánh sáng.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    /// Id nhỏ nhất trong các ảnh của cảnh lúc tạo (tầng trên đặt).
    pub id: i64,
    /// Nguồn sáng ước lượng: mired (1e6 / Kelvin).
    pub mired: f64,
    /// Nguồn sáng ước lượng: tint.
    pub tint: f64,
    /// Bù phơi sáng trung vị (EV), chưa cộng `user_ev`.
    pub ev: f64,
    /// Độ tin 0..1.
    pub confidence: f64,
    /// Lý do cần duyệt và số liệu, dạng JSON do tầng trên định nghĩa.
    pub detail: serde_json::Value,
    /// Khoá: chạy lại không đụng tới.
    pub locked: bool,
    /// Người dùng chỉnh thêm phơi sáng cho cả cảnh (EV).
    pub user_ev: f64,
    /// Người dùng chỉnh ấm (dương) hoặc lạnh (âm) cho cả cảnh (mired).
    pub user_warmth: f64,
    /// Người dùng chỉnh tint cho cả cảnh.
    pub user_tint: f64,
    /// Phiên bản thuật toán.
    pub solver_ref: String,
    /// Ảnh của cảnh. Khi đọc ra thì xếp theo thứ tự chụp.
    pub photos: Vec<ScenePhoto>,
}

impl Catalog {
    /// Mọi cảnh kèm ảnh của chúng. Ảnh trong cảnh xếp theo thứ tự chụp, cảnh xếp theo ảnh đầu của
    /// chúng. Cảnh không còn ảnh nào thì không trả về.
    ///
    /// # Errors
    /// Lỗi SQLite hoặc JSON đã lưu hỏng.
    pub async fn scenes(&self) -> Result<Vec<Scene>> {
        type Row = (i64, f64, f64, f64, f64, String, bool, f64, f64, f64, String);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT id, mired, tint, ev, confidence, detail, locked, user_ev, user_warmth, user_tint, solver_ref
             FROM scene",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut by_id = HashMap::with_capacity(rows.len());
        for r in rows {
            by_id.insert(
                r.0,
                Scene {
                    id: r.0,
                    mired: r.1,
                    tint: r.2,
                    ev: r.3,
                    confidence: r.4,
                    detail: serde_json::from_str(&r.5)?,
                    locked: r.6,
                    user_ev: r.7,
                    user_warmth: r.8,
                    user_tint: r.9,
                    solver_ref: r.10,
                    photos: Vec::new(),
                },
            );
        }
        let members: Vec<(i64, PhotoId, f64, f64, f64)> = sqlx::query_as(
            "SELECT s.scene_id, s.photo_id, s.ev, s.temp, s.tint
             FROM scene_photo s JOIN photo p ON p.id = s.photo_id
             ORDER BY p.capture_time IS NULL, p.capture_time, p.source_path, p.id",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut order = Vec::new();
        for (scene_id, photo_id, ev, temp, tint) in members {
            let Some(scene) = by_id.get_mut(&scene_id) else {
                continue;
            };
            if scene.photos.is_empty() {
                order.push(scene_id);
            }
            scene.photos.push(ScenePhoto {
                photo_id,
                ev,
                temp,
                tint,
            });
        }
        Ok(order.into_iter().filter_map(|id| by_id.remove(&id)).collect())
    }

    /// Những ảnh của cảnh chứa `photo`, trừ ảnh đã loại, không theo thứ tự nào; rỗng khi ảnh chưa thuộc cảnh nào.
    ///
    /// # Errors
    /// Lỗi SQLite.
    pub async fn scene_members(&self, photo: PhotoId) -> Result<Vec<PhotoId>> {
        Ok(sqlx::query_scalar(
            "SELECT s.photo_id FROM scene_photo s JOIN photo p ON p.id = s.photo_id
             WHERE s.scene_id = (SELECT scene_id FROM scene_photo WHERE photo_id = ?) AND p.flag <> 'reject'",
        )
        .bind(photo)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Xoá các cảnh `remove`, ghi các cảnh `put` và lưu `recipes`, trong **một giao dịch**.
    ///
    /// Sửa một cảnh = đưa id của nó vào `remove` và bản mới vào `put`. Ảnh đang thuộc một cảnh không
    /// có trong `remove` mà lại nằm trong `put` thì được chuyển sang cảnh mới; cảnh cũ hết ảnh thì bị
    /// xoá. Recipe được ghi như
    /// [`Catalog::save_recipes`] với nhãn `label` và khoảng gộp lịch sử `merge_within`.
    ///
    /// # Errors
    /// [`CatalogError::Missing`] khi một ảnh không còn trong catalog; lỗi SQLite hoặc JSON. Khi lỗi,
    /// mọi thứ giữ nguyên như trước.
    pub async fn replace_scenes(
        &self,
        remove: &[i64],
        put: &[Scene],
        recipes: &[NewRecipe],
        label: &str,
        merge_within: Duration,
    ) -> Result<()> {
        let now = now_ms();
        let mut tx = self.pool.begin().await?;
        for id in remove {
            sqlx::query("DELETE FROM scene WHERE id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        for s in put {
            sqlx::query(
                "INSERT INTO scene (id, mired, tint, ev, confidence, detail, locked,
                                    user_ev, user_warmth, user_tint, solver_ref, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(s.id)
            .bind(s.mired)
            .bind(s.tint)
            .bind(s.ev)
            .bind(s.confidence)
            .bind(serde_json::to_string(&s.detail)?)
            .bind(s.locked)
            .bind(s.user_ev)
            .bind(s.user_warmth)
            .bind(s.user_tint)
            .bind(&s.solver_ref)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            for p in &s.photos {
                sqlx::query(
                    "INSERT INTO scene_photo (photo_id, scene_id, ev, temp, tint) VALUES (?, ?, ?, ?, ?)
                     ON CONFLICT (photo_id) DO UPDATE SET scene_id = excluded.scene_id, ev = excluded.ev,
                        temp = excluded.temp, tint = excluded.tint",
                )
                .bind(p.photo_id)
                .bind(s.id)
                .bind(p.ev)
                .bind(p.temp)
                .bind(p.tint)
                .execute(&mut *tx)
                .await
                .map_err(|e| match &e {
                    sqlx::Error::Database(d) if d.is_foreign_key_violation() => CatalogError::Missing("photo"),
                    _ => e.into(),
                })?;
            }
        }
        // Cảnh bị lấy hết ảnh (gộp, tách, ảnh bị xoá khỏi catalog) không để lại hàng thừa.
        sqlx::query("DELETE FROM scene WHERE id NOT IN (SELECT scene_id FROM scene_photo)")
            .execute(&mut *tx)
            .await?;
        for r in recipes {
            write_recipe(&mut tx, r, label, now, Some(merge_within)).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
