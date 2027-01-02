//! Recipe thành hàng của catalog, kèm dấu "đã chỉnh" ([`EditRecipe::is_edited`]).
//!
//! `pa-catalog` không đọc nội dung recipe, nên mọi nơi ghi recipe đi qua đây để có dấu đó. Dự án lưu trước khi catalog
//! có dấu này được tính bổ sung một lần khi mở ([`mark_old`]).

use pa_catalog::{Catalog, NewRecipe, PhotoId};
use pa_color::{EditRecipe, SCHEMA_VERSION};
use serde::Deserialize;
use serde_json::Value;

/// Hàng của một recipe do giao diện gửi, giữ nguyên JSON đã nhận. Engine lấy theo chính recipe: ảnh của dự án cũ chỉnh
/// tiếp vẫn vẽ bằng engine cũ.
///
/// # Errors
/// JSON không phải recipe.
pub(crate) fn from_json(photo_id: PhotoId, recipe: Value) -> Result<NewRecipe, String> {
    let read = EditRecipe::deserialize(&recipe).map_err(|e| e.to_string())?;
    Ok(row(photo_id, &read, recipe))
}

/// Hàng của một recipe.
///
/// # Errors
/// Lỗi chuyển sang JSON.
pub(crate) fn from_recipe(photo_id: PhotoId, recipe: &EditRecipe) -> Result<NewRecipe, String> {
    Ok(row(photo_id, recipe, to_json(recipe)?))
}

fn row(photo_id: PhotoId, read: &EditRecipe, recipe: Value) -> NewRecipe {
    NewRecipe {
        photo_id,
        schema_version: i64::from(SCHEMA_VERSION),
        engine_version: read.engine_version.clone(),
        recipe,
        edited: read.is_edited(),
    }
}

/// JSON của recipe với số thập phân gọn. Đi qua chuỗi vì `to_value` đổi f32 sang f64 trước, và 0,35
/// sẽ thành 0,3499999940395355 trong catalog, trong sidecar và trên thanh trượt.
fn to_json(recipe: &EditRecipe) -> Result<Value, String> {
    let text = serde_json::to_string(recipe).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Người dùng đã chỉnh ảnh có recipe này. Recipe không đọc được (của bản app mới hơn) cũng tính, để ảnh không bị sót vào
/// nhóm chưa chỉnh.
pub(crate) fn is_edited(recipe: &Value) -> bool {
    EditRecipe::deserialize(recipe).map_or(true, |r| r.is_edited())
}

/// Ghi dấu "đã chỉnh" cho các recipe lưu trước khi catalog có dấu này. Dự án đã đủ dấu thì chỉ tốn một câu truy vấn.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub(crate) async fn mark_old(catalog: &Catalog) -> Result<(), String> {
    let old = catalog.unmarked_recipes().await.map_err(|e| e.to_string())?;
    if old.is_empty() {
        return Ok(());
    }
    let marks: Vec<(PhotoId, bool)> = old.iter().map(|(id, recipe)| (*id, is_edited(recipe))).collect();
    catalog.mark_recipes(&marks).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ID: PhotoId = PhotoId(7);

    /// JSON của giao diện giữ nguyên từng chữ; engine và dấu lấy theo nội dung.
    #[test]
    fn rows_from_the_ui_keep_their_json() {
        let sent = json!({ "engine_version": "1.0.0", "basic": { "exposure": 0.35 }, "của bản sau": true });
        let row = from_json(ID, sent.clone()).expect("hàng");
        assert_eq!(
            (row.photo_id, row.engine_version.as_str(), row.edited),
            (ID, "1.0.0", true)
        );
        assert_eq!(row.recipe, sent);

        let balanced = json!({ "normalize": { "ev": 0.6, "scene_cluster_id": "3" } });
        assert!(!from_json(ID, balanced).expect("hàng").edited);
        assert!(from_json(ID, json!({ "basic": "hỏng" })).is_err());
    }

    /// Số trong catalog đúng như trên thanh trượt.
    #[test]
    fn rows_from_recipes_have_short_numbers() {
        let mut recipe = EditRecipe::default();
        assert!(!from_recipe(ID, &recipe).expect("hàng").edited);
        recipe.basic.exposure = 0.35;
        let row = from_recipe(ID, &recipe).expect("hàng");
        assert!(row.edited && row.engine_version == recipe.engine_version);
        assert_eq!(row.recipe["basic"]["exposure"], json!(0.35));
    }

    #[test]
    fn unreadable_recipes_count_as_edited() {
        assert!(is_edited(&json!({ "basic": "của bản sau" })));
        assert!(!is_edited(&json!({})));
    }
}
