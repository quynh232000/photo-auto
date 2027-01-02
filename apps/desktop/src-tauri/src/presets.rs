//! Quản lý Preset (lưu JSON trong `<project>/presets/`, ghi nguyên tử `.tmp` → rename), áp
//! preset hàng loạt theo quy tắc 05-pipeline-spec §3, nhập preset Lightroom `.xmp`. Sidecar `.pa.json` nằm ở
//! `crate::sidecar`.

use crate::batch_edit::{self, BatchEditResult, EditSource};
use pa_catalog::{Catalog, PhotoId};
use pa_color::{EditPart, EditRecipe, ParsedXmpPreset, PresetRef, XmpGap, builtin_looks, parse_xmp_file};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

/// Một preset đã lưu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Những phần của preset Lightroom mà app chưa làm được khi nhập; rỗng khi đọc đủ hoặc preset không từ `.xmp`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<XmpGap>,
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
        gaps: Vec::new(),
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
        gaps: Vec::new(),
        created_at: ts,
        builtin: false,
    };
    write_preset(project_root, &item)?;
    Ok(item)
}

/// Ghi preset vào `<project>/presets/<id>.json`, đè bản cũ cùng định danh.
fn write_preset(project_root: &Path, item: &PresetItem) -> Result<(), String> {
    let path = presets_dir(project_root).join(format!("{}.json", item.id));
    let bytes = serde_json::to_vec_pretty(item).map_err(|e| e.to_string())?;
    write_atomic_json(&path, &bytes)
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

/// Áp preset `id` ở độ đậm đủ cho nhiều ảnh, theo quy tắc 05-pipeline-spec §3: những gì preset không quản thì giữ
/// nguyên. Hoàn tác được như mọi lượt áp ([`batch_edit::undo`]).
///
/// # Errors
/// Preset không còn, lỗi đọc đĩa hoặc lỗi catalog, dạng chuỗi; khi đó không ảnh nào bị đổi.
pub async fn apply(catalog: &Catalog, photo_ids: &[PhotoId], id: &str) -> Result<BatchEditResult, String> {
    let root = catalog.paths().root.clone();
    let presets = tokio::task::spawn_blocking(move || list_presets(&root));
    let presets = presets.await.map_err(|e| e.to_string())??;
    let preset = presets.into_iter().find(|p| p.id == id).ok_or("Preset này không còn")?;
    let parts = EditPart::of_preset(preset.include_wb_exposure);
    let label = format!("Áp preset {}", preset.name);
    let mut source = EditSource {
        recipe: preset.recipe,
        aspect: None,
    };
    // Ghi lại tên preset, để màn Chỉnh màu biết ảnh đang dùng preset nào mà giảm độ đậm.
    source.recipe.preset_ref = Some(PresetRef {
        id: preset.id,
        strength: 1.0,
    });
    batch_edit::apply(catalog, photo_ids, &source, parts, &label).await
}

/// Kết quả một lượt nhập preset Lightroom.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct XmpImport {
    /// Số preset mới.
    pub added: usize,
    /// Số preset đã nhập từ trước, nay đọc được đủ hơn nên thay các số bên trong.
    pub updated: usize,
    /// Số preset đã có sẵn, y như trong file.
    pub unchanged: usize,
    /// Tên các file không đọc được.
    pub failed: Vec<String>,
    /// Những phần app chưa làm được và số preset có phần đó, nhiều nhất trước.
    pub gaps: Vec<(XmpGap, usize)>,
    /// Các file đã đọc được.
    #[serde(skip)]
    pub files: Vec<PathBuf>,
}

/// Preset đã lưu chính là preset này, do bản app này hoặc bản cũ hơn đọc từ cùng một file. Chỉ so những gì mọi bản đều
/// đọc như nhau: bản cũ lưu thẳng các điểm của đường cong trong file, và bỏ qua tỉ lệ đen trắng theo màu.
fn is_same_preset(saved: &PresetItem, parsed: &ParsedXmpPreset) -> bool {
    let (old, new) = (&saved.recipe, &parsed.recipe);
    let curve = &old.tone_curve.points_rgb;
    let gray = new.basic.saturation == -100.0;
    !saved.builtin
        && saved.name == parsed.name
        && old.basic == new.basic
        && old.effects == new.effects
        && old.lut_ref.is_none()
        && old.tone_curve.parametric == new.tone_curve.parametric
        && (*curve == new.tone_curve.points_rgb || *curve == parsed.file_curve)
        && (gray || old.hsl == new.hsl)
}

/// Nhập danh sách file `.xmp` (hoặc quét đệ quy nếu đường dẫn là thư mục) và lưu thành
/// preset JSON trong `<project>/presets/`.
///
/// Nhập lại một file đã nhập thì không sinh thêm preset trùng: preset cũ giữ định danh và vị trí, chỉ thay các số nếu
/// bản này đọc được đủ hơn.
pub fn import_xmp_paths(project_root: &Path, inputs: &[PathBuf]) -> Result<XmpImport, String> {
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

    let mut known = list_presets(project_root)?;
    let mut report = XmpImport::default();
    let mut gaps: BTreeMap<XmpGap, usize> = BTreeMap::new();
    for (idx, path) in xmp_files.into_iter().enumerate() {
        let Ok(parsed) = parse_xmp_file(&path) else {
            let name = path.file_name().unwrap_or(path.as_os_str());
            report.failed.push(name.to_string_lossy().into_owned());
            continue;
        };
        for &gap in &parsed.gaps {
            *gaps.entry(gap).or_default() += 1;
        }
        report.files.push(path);
        let saved = known.iter().position(|p| is_same_preset(p, &parsed));
        // Cộng nhẹ `idx` vào timestamp để tránh trùng tên file khi nhập nhanh nhiều preset.
        let ts = now_ms() + idx as i64;
        let (id, created_at) = match saved {
            Some(at) => (known[at].id.clone(), known[at].created_at),
            None => (make_preset_id(&parsed.name, ts), ts),
        };
        let item = PresetItem {
            id,
            name: parsed.name,
            include_wb_exposure: parsed.includes_wb_exposure,
            recipe: parsed.recipe,
            gaps: parsed.gaps,
            created_at,
            builtin: false,
        };
        match saved {
            Some(at) if known[at] == item => {
                report.unchanged += 1;
                continue;
            }
            Some(at) => {
                report.updated += 1;
                known[at] = item.clone();
            }
            None => {
                report.added += 1;
                known.push(item.clone());
            }
        }
        write_preset(project_root, &item)?;
    }
    report.gaps = gaps.into_iter().collect();
    report.gaps.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Nhập lại preset đã nhập bằng bản app cũ: thay số ngay trong preset cũ chứ không sinh bản trùng. Nhập lần nữa thì
    /// không đổi gì. File hỏng và phần chưa làm được thì báo đúng tên.
    #[test]
    fn importing_again_updates_presets_in_place() {
        let (project, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = project.path();
        let xmp = |name: &str, body: &str| {
            let text = format!("<rdf:Description {body}</rdf:Description>");
            std::fs::write(files.path().join(name), text).unwrap();
        };
        let curve = "<crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 30</rdf:li><rdf:li>255, 250</rdf:li></rdf:Seq></crs:ToneCurvePV2012>";
        xmp(
            "Phim ấm.xmp",
            &format!(r#"crs:Contrast2012="+8" crs:SplitToningShadowSaturation="12" crs:RedHue="+5">{curve}"#),
        );
        xmp(
            "Đen trắng.xmp",
            r#"crs:ConvertToGrayscale="True" crs:GrayMixerRed="+20" crs:Dehaze="9" crs:GreenHue="2">"#,
        );
        xmp("IMG_0001.xmp", r#"xmp:Rating="3">"#);

        // Preset như bản app cũ đã lưu: đường cong chưa đổi trục, chưa có màu theo vùng.
        let mut old = EditRecipe::default();
        old.basic.contrast = 8.0;
        old.tone_curve.points_rgb = vec![[0.0, 30.0 / 255.0], [1.0, 250.0 / 255.0]];
        let old = save_preset(root, "Phim ấm", false, old).unwrap();

        let inputs = [files.path().to_path_buf()];
        let first = import_xmp_paths(root, &inputs).unwrap();
        assert_eq!((first.added, first.updated, first.unchanged), (1, 1, 0));
        assert_eq!(first.failed, ["IMG_0001.xmp"]);
        assert_eq!(first.gaps, [(XmpGap::Calibration, 2), (XmpGap::Dehaze, 1)]);
        assert_eq!(first.files.len(), 2);

        let own = || -> Vec<PresetItem> {
            let all = list_presets(root).unwrap();
            all.into_iter().filter(|p| !p.builtin).collect()
        };
        let presets = own();
        assert_eq!(presets.len(), 2);
        let warm = presets.iter().find(|p| p.id == old.id).expect("giữ định danh cũ");
        assert_eq!(warm.created_at, old.created_at);
        assert_eq!(warm.recipe.grade.shadows.s, 12.0);
        assert!(warm.recipe.tone_curve.points_rgb[0][1] > 0.15, "đường cong đã đổi trục");
        assert_eq!(warm.gaps, [XmpGap::Calibration]);

        let again = import_xmp_paths(root, &inputs).unwrap();
        assert_eq!((again.added, again.updated, again.unchanged), (0, 0, 2));
        assert_eq!(own(), presets);
        // Trùng tên nhưng khác số, hay chỉ khác đường cong, là một preset khác.
        xmp("Phim ấm.xmp", r#"crs:Contrast2012="+30">"#);
        assert_eq!(import_xmp_paths(root, &inputs).unwrap().added, 1);
        xmp(
            "Phim ấm.xmp",
            &format!(r#"crs:Contrast2012="+8">{}"#, curve.replace("30", "31")),
        );
        assert_eq!(import_xmp_paths(root, &inputs).unwrap().added, 1);
        assert_eq!(own().len(), 4);
    }
}
