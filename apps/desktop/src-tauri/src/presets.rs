//! Quản lý Preset (lưu JSON trong `<project>/presets/`, ghi nguyên tử `.tmp` → rename), áp
//! preset hàng loạt theo đúng quy tắc 05-pipeline-spec §3 (`EditRecipe::apply_preset`), nhập
//! preset Lightroom `.xmp`. Sidecar `.pa.json` nằm ở `crate::sidecar`.

use pa_catalog::{Catalog, PhotoId};
use pa_color::{EditRecipe, SCHEMA_VERSION, builtin_looks, parse_xmp_file};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

/// Một preset đã lưu.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetItem {
    /// Định danh duy nhất (cũng là tên file `<id>.json`).
    pub id: String,
    /// Tên hiển thị của preset.
    pub name: String,
    /// Có áp luôn `exposure`, `temp_offset`, `tint_offset` hay giữ nguyên của từng ảnh.
    pub include_wb_exposure: bool,
    /// Nội dung công thức chỉnh màu.
    pub recipe: EditRecipe,
    /// Thời điểm tạo (Unix ms); 0 với preset có sẵn.
    pub created_at: i64,
    /// Preset có sẵn trong app: không nằm trong dự án và không xoá được.
    #[serde(default, skip_deserializing)]
    pub builtin: bool,
}

/// Các preset có sẵn trong app, theo thứ tự hiển thị. Định danh bắt đầu bằng `builtin-`.
fn builtin_presets() -> impl Iterator<Item = PresetItem> {
    builtin_looks().into_iter().map(|look| PresetItem {
        id: format!("builtin-{}", look.id),
        name: look.name.to_string(),
        include_wb_exposure: false,
        recipe: look.recipe,
        created_at: 0,
        builtin: true,
    })
}

/// Thư mục chứa preset của dự án.
fn presets_dir(project_root: &Path) -> PathBuf {
    project_root.join("presets")
}

/// Kiểm tra `id` chỉ gồm chữ/số/`-`/`_` để chặn path traversal.
fn is_valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 80 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Tạo mã định danh an toàn từ tên preset và timestamp.
fn make_preset_id(name: &str, now_ms: i64) -> String {
    let slug: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(24)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if slug.is_empty() {
        format!("preset-{now_ms}")
    } else {
        format!("{slug}-{now_ms}")
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Ghi bytes ra file đích nguyên tử qua `.tmp` → rename.
fn write_atomic_json(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = dest.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
}

/// Liệt kê preset đã lưu trong dự án (mới nhất lên đầu), rồi các preset có sẵn trong app.
pub fn list_presets(project_root: &Path) -> Result<Vec<PresetItem>, String> {
    let dir = presets_dir(project_root);
    if !dir.exists() {
        return Ok(builtin_presets().collect());
    }
    let mut items: Vec<PresetItem> = Vec::new();
    let entries = std::fs::read_dir(&dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Ok(item) = serde_json::from_str::<PresetItem>(&text)
        {
            items.push(item);
        }
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    items.extend(builtin_presets());
    Ok(items)
}

/// Lưu một preset mới vào `<project>/presets/<id>.json`.
pub fn save_preset(
    project_root: &Path,
    name: &str,
    include_wb_exposure: bool,
    mut recipe: EditRecipe,
) -> Result<PresetItem, String> {
    // Vị trí các vật đã xoá, các vùng chỉnh riêng và các khuôn mặt chỉ đúng với ảnh đang chỉnh.
    recipe.retouch_ops.clear();
    recipe.local.clear();
    recipe.skin.people.clear();
    // Nhiễu nhiều hay ít là tuỳ ISO của từng ảnh.
    recipe.effects.denoise = 0.0;
    // Preset mới là của riêng nó, dù ảnh đang dùng một preset khác.
    recipe.preset_ref = None;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Tên preset không được để trống".to_string());
    }
    let ts = now_ms();
    let item = PresetItem {
        id: make_preset_id(trimmed, ts),
        name: trimmed.to_string(),
        include_wb_exposure,
        recipe,
        created_at: ts,
        builtin: false,
    };
    let path = presets_dir(project_root).join(format!("{}.json", item.id));
    let bytes = serde_json::to_vec_pretty(&item).map_err(|e| e.to_string())?;
    write_atomic_json(&path, &bytes)?;
    Ok(item)
}

/// Xoá một preset theo `id`.
pub fn delete_preset(project_root: &Path, id: &str) -> Result<(), String> {
    if !is_valid_id(id) {
        return Err("Mã preset không hợp lệ".to_string());
    }
    let path = presets_dir(project_root).join(format!("{id}.json"));
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Áp một preset/recipe lên danh sách `photo_ids` theo đúng quy tắc merge 05-pipeline-spec §3:
/// giữ nguyên `normalize`, `crop` và engine màu của từng ảnh, và chỉ ghi đè WB/Exposure khi
/// `include_wb_exposure = true`.
pub async fn apply_recipe_batch(
    catalog: &Catalog,
    photo_ids: &[PhotoId],
    preset: &EditRecipe,
    include_wb_exposure: bool,
    label: &str,
) -> Result<usize, String> {
    let mut updated = 0usize;
    for &id in photo_ids {
        let mut current = match catalog.recipe(id).await.map_err(|e| e.to_string())? {
            Some(stored) => serde_json::from_value::<EditRecipe>(stored.recipe).unwrap_or_default(),
            None => EditRecipe::default(),
        };
        current.apply_preset(preset, include_wb_exposure);
        let value = serde_json::to_value(&current).map_err(|e| e.to_string())?;
        catalog
            .save_recipe(id, i64::from(SCHEMA_VERSION), &current.engine_version, &value, label)
            .await
            .map_err(|e| e.to_string())?;
        updated += 1;
    }
    Ok(updated)
}

/// Nhập danh sách file `.xmp` (hoặc quét đệ quy nếu đường dẫn là thư mục) và lưu thành
/// preset JSON trong `<project>/presets/`. Trả về đường dẫn các file `.xmp` đã nhập thành công.
pub fn import_xmp_paths(project_root: &Path, inputs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut xmp_files = Vec::new();
    for input in inputs {
        if input.is_dir() {
            for entry in WalkDir::new(input).follow_links(false).into_iter().flatten() {
                if entry.file_type().is_file()
                    && entry
                        .path()
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("xmp"))
                {
                    xmp_files.push(entry.into_path());
                }
            }
        } else if input.is_file() {
            xmp_files.push(input.clone());
        }
    }
    xmp_files.sort();

    let mut imported = Vec::new();
    for (idx, path) in xmp_files.into_iter().enumerate() {
        if let Ok(parsed) = parse_xmp_file(&path) {
            // Cộng nhẹ `idx` vào timestamp để tránh trùng tên file khi nhập nhanh nhiều preset.
            let ts = now_ms() + idx as i64;
            let item = PresetItem {
                id: make_preset_id(&parsed.name, ts),
                name: parsed.name,
                include_wb_exposure: parsed.includes_wb_exposure,
                recipe: parsed.recipe,
                created_at: ts,
                builtin: false,
            };
            let dest = presets_dir(project_root).join(format!("{}.json", item.id));
            let bytes = serde_json::to_vec_pretty(&item).map_err(|e| e.to_string())?;
            write_atomic_json(&dest, &bytes)?;
            imported.push(path);
        }
    }
    Ok(imported)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pa_color::PresetRef;

    /// Preset của người dùng đứng trước preset có sẵn; đọc lại từ file không bao giờ thành preset có sẵn. Tạo từ ảnh
    /// đang dùng preset khác thì không mang theo tên preset đó.
    #[test]
    fn own_presets_come_before_builtin_ones() {
        let dir = tempfile::tempdir().unwrap();
        let only_builtin = list_presets(dir.path()).unwrap();
        assert!(only_builtin.len() > 5 && only_builtin.iter().all(|p| p.builtin && is_valid_id(&p.id)));

        let photo = EditRecipe {
            preset_ref: Some(PresetRef::default()),
            ..EditRecipe::default()
        };
        let saved = save_preset(dir.path(), "Cưới Huế", false, photo).unwrap();
        assert_eq!(saved.recipe.preset_ref, None);
        let all = list_presets(dir.path()).unwrap();
        assert_eq!((all[0].id.as_str(), all[0].builtin), (saved.id.as_str(), false));
        assert_eq!(all.len(), only_builtin.len() + 1);

        delete_preset(dir.path(), &saved.id).unwrap();
        delete_preset(dir.path(), &only_builtin[0].id).unwrap();
        assert_eq!(list_presets(dir.path()).unwrap().len(), only_builtin.len());
    }
}
