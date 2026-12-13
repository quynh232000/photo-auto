//! Quản lý Preset (lưu JSON trong `<project>/presets/`), áp preset hàng loạt theo đúng
//! quy tắc 05-pipeline-spec §3 (`EditRecipe::apply_preset`), và xuất sidecar `.pa.json`
//! (ghi nguyên tử `.tmp` → rename, không bao giờ đụng file RAW gốc).

use pa_catalog::{Catalog, PhotoId};
use pa_color::{ENGINE_VERSION, EditRecipe, SCHEMA_VERSION, parse_xmp_file};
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
    /// Thời điểm tạo (Unix ms).
    pub created_at: i64,
}

/// Nội dung file sidecar `<ảnh>.pa.json` (ADR-04: bản sao di động, SQLite vẫn là nguồn sự thật).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SidecarFile<'a> {
    schema_version: u32,
    engine_version: &'static str,
    exported_at: i64,
    recipe: &'a EditRecipe,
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

/// Liệt kê toàn bộ preset đã lưu trong dự án (mới nhất lên đầu).
pub fn list_presets(project_root: &Path) -> Result<Vec<PresetItem>, String> {
    let dir = presets_dir(project_root);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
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
    Ok(items)
}

/// Lưu một preset mới vào `<project>/presets/<id>.json`.
pub fn save_preset(
    project_root: &Path,
    name: &str,
    include_wb_exposure: bool,
    recipe: EditRecipe,
) -> Result<PresetItem, String> {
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
/// giữ nguyên `normalize` và `crop` của từng ảnh, và chỉ ghi đè WB/Exposure khi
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
            .save_recipe(id, i64::from(SCHEMA_VERSION), ENGINE_VERSION, &value, label)
            .await
            .map_err(|e| e.to_string())?;
        updated += 1;
    }
    Ok(updated)
}

/// Ghi file sidecar `<source_path>.pa.json` bên cạnh ảnh gốc (không bao giờ sửa file RAW).
/// Trả về đường dẫn file sidecar vừa ghi.
pub async fn write_sidecar(catalog: &Catalog, photo_id: PhotoId) -> Result<String, String> {
    let photo = catalog.photo(photo_id).await.map_err(|e| e.to_string())?;
    let recipe = match catalog.recipe(photo_id).await.map_err(|e| e.to_string())? {
        Some(stored) => serde_json::from_value::<EditRecipe>(stored.recipe).unwrap_or_default(),
        None => EditRecipe::default(),
    };

    let sidecar_path = PathBuf::from(format!("{}.pa.json", photo.source_path));
    let payload = SidecarFile {
        schema_version: SCHEMA_VERSION,
        engine_version: ENGINE_VERSION,
        exported_at: now_ms(),
        recipe: &recipe,
    };
    let bytes = serde_json::to_vec_pretty(&payload).map_err(|e| e.to_string())?;
    write_atomic_json(&sidecar_path, &bytes)?;
    Ok(sidecar_path.to_string_lossy().into_owned())
}

/// Nhập danh sách file `.xmp` (hoặc quét đệ quy nếu đường dẫn là thư mục) và lưu thành
/// preset JSON trong `<project>/presets/`. Trả về danh sách preset vừa nhập thành công.
pub fn import_xmp_paths(project_root: &Path, inputs: &[PathBuf]) -> Result<Vec<PresetItem>, String> {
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
    for (idx, path) in xmp_files.iter().enumerate() {
        if let Ok(parsed) = parse_xmp_file(path) {
            // Cộng nhẹ `idx` vào timestamp để tránh trùng tên file khi nhập nhanh nhiều preset.
            let ts = now_ms() + idx as i64;
            let item = PresetItem {
                id: make_preset_id(&parsed.name, ts),
                name: parsed.name,
                include_wb_exposure: parsed.includes_wb_exposure,
                recipe: parsed.recipe,
                created_at: ts,
            };
            let dest = presets_dir(project_root).join(format!("{}.json", item.id));
            let bytes = serde_json::to_vec_pretty(&item).map_err(|e| e.to_string())?;
            write_atomic_json(&dest, &bytes)?;
            imported.push(item);
        }
    }
    Ok(imported)
}
