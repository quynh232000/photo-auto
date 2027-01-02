//! Sidecar `<ảnh gốc>.pa.json` (ADR-04): bản sao di động của EditRecipe cạnh file gốc. SQLite
//! vẫn là nguồn sự thật; sidecar dùng để khôi phục khi mất catalog hoặc khi nhập thư mục đã
//! chỉnh ở máy khác.
//!
//! - **Ghi tay:** nút trên toolbar Develop ([`write_sidecar`]).
//! - **Tự ghi:** khi bật thiết lập dự án [`SETTING_AUTO_WRITE`], mỗi lần lưu recipe (chỉnh tay,
//!   áp preset hàng loạt) ghi lại sidecar ([`auto_write`]). Lỗi ghi (thẻ nhớ chỉ đọc, ổ mạng
//!   rớt) chỉ được log, không làm hỏng việc lưu vào catalog.
//! - **Khôi phục:** sau khi nhập, [`find_candidates`] liệt kê ảnh **chưa có recipe** trong catalog
//!   mà có sidecar đọc được; người dùng đồng ý thì [`restore`] chép recipe vào catalog. Ảnh đã có
//!   recipe không bao giờ bị sidecar ghi đè (catalog thắng).
//!
//! Ghi luôn nguyên tử (`*.json.tmp` → rename); đây là file duy nhất app được ghi trong thư mục
//! nguồn, và chỉ khi người dùng chủ động (02-domain, bất biến 1).

use crate::recipe_rows;
use pa_catalog::{Catalog, NewRecipe, PhotoId};
use pa_color::{ENGINE_VERSION, EditRecipe, SCHEMA_VERSION};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Khoá thiết lập dự án: `bool`, tự ghi sidecar mỗi lần lưu recipe (mặc định tắt).
pub const SETTING_AUTO_WRITE: &str = "sidecar.autoWrite";

/// Nhãn mục lịch sử khi khôi phục recipe từ sidecar.
const RESTORE_LABEL: &str = "Khôi phục từ .pa.json";

/// Nội dung file sidecar. Trường camelCase, ổn định qua các bản (định danh `.pa.json` là định
/// danh ổn định theo ADR-11).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidecarFile {
    /// Phiên bản schema của JSON recipe (05 §3).
    pub schema_version: u32,
    /// Phiên bản engine màu đã tạo recipe.
    pub engine_version: String,
    /// Thời điểm ghi sidecar (Unix ms).
    pub exported_at: i64,
    /// Recipe nguyên vẹn như trong catalog.
    pub recipe: serde_json::Value,
}

/// Một ảnh có thể khôi phục recipe từ sidecar (trả cho UI).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidecarCandidate {
    /// Ảnh trong catalog (chưa có recipe).
    pub photo_id: PhotoId,
    /// Đường dẫn file sidecar.
    pub sidecar_path: String,
    /// Thời điểm sidecar được ghi (Unix ms).
    pub exported_at: i64,
    /// Engine màu đã tạo recipe trong sidecar.
    pub engine_version: String,
}

/// Kết quả một lượt khôi phục.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    /// Số ảnh đã khôi phục recipe.
    pub restored: usize,
    /// Số ảnh bỏ qua vì đã có recipe trong catalog (catalog thắng).
    pub skipped: usize,
    /// Lỗi từng ảnh (đã gồm đường dẫn sidecar).
    pub errors: Vec<String>,
}

/// Đường dẫn sidecar của một ảnh gốc: `<source_path>.pa.json` (vd. `IMG_0001.ARW.pa.json`).
pub fn sidecar_path(source_path: &str) -> PathBuf {
    PathBuf::from(format!("{source_path}.pa.json"))
}

/// Thời điểm hiện tại (Unix ms).
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Ghi `bytes` vào `dest` nguyên tử (`<dest>.tmp` cùng thư mục → rename).
///
/// # Errors
/// Lỗi I/O (thư mục chỉ đọc, hết chỗ…), kèm đường dẫn.
fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = dest.with_extension("json.tmp");
    let fail = |e: std::io::Error| format!("{}: {e}", dest.display());
    std::fs::write(&tmp, bytes).map_err(fail)?;
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    std::fs::rename(&tmp, dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        fail(e)
    })
}

/// Dựng nội dung sidecar của một ảnh từ catalog: `(đường dẫn, bytes JSON)`. Ảnh chưa chỉnh
/// ghi recipe mặc định (để sidecar phản ánh đúng "chưa chỉnh").
async fn build(catalog: &Catalog, photo_id: PhotoId) -> Result<(PathBuf, Vec<u8>), String> {
    let photo = catalog.photo(photo_id).await.map_err(|e| e.to_string())?;
    let stored = catalog.recipe(photo_id).await.map_err(|e| e.to_string())?;
    let file = match stored {
        Some(s) => SidecarFile {
            schema_version: u32::try_from(s.schema_version).unwrap_or(SCHEMA_VERSION),
            engine_version: s.engine_version,
            exported_at: now_ms(),
            recipe: s.recipe,
        },
        None => SidecarFile {
            schema_version: SCHEMA_VERSION,
            engine_version: ENGINE_VERSION.to_string(),
            exported_at: now_ms(),
            recipe: serde_json::to_value(EditRecipe::default()).map_err(|e| e.to_string())?,
        },
    };
    let bytes = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
    Ok((sidecar_path(&photo.source_path), bytes))
}

/// Ghi sidecar của một ảnh (không bao giờ sửa file gốc); trả đường dẫn đã ghi.
///
/// # Errors
/// Ảnh không tồn tại, lỗi catalog hoặc lỗi ghi file.
pub async fn write_sidecar(catalog: &Catalog, photo_id: PhotoId) -> Result<String, String> {
    let (path, bytes) = build(catalog, photo_id).await?;
    let p = path.clone();
    tokio::task::spawn_blocking(move || write_atomic(&p, &bytes))
        .await
        .map_err(|e| e.to_string())??;
    Ok(path.to_string_lossy().into_owned())
}

/// Thiết lập tự ghi sidecar của dự án đang mở (lỗi đọc coi như tắt).
pub async fn auto_write_enabled(catalog: &Catalog) -> bool {
    catalog
        .setting::<bool>(SETTING_AUTO_WRITE)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

/// Sau khi lưu recipe cho `photo_ids`: nếu dự án bật tự ghi thì ghi lại sidecar từng ảnh.
///
/// Không bao giờ trả lỗi: catalog đã lưu xong, sidecar chỉ là bản sao. Ảnh ghi lỗi được log
/// (`tracing::warn`). Trả số ảnh ghi lỗi (0 khi tắt). File ghi ở luồng blocking riêng để không
/// chặn runtime khi áp preset cho hàng nghìn ảnh.
pub async fn auto_write(catalog: &Catalog, photo_ids: &[PhotoId]) -> usize {
    if photo_ids.is_empty() || !auto_write_enabled(catalog).await {
        return 0;
    }
    let mut files = Vec::with_capacity(photo_ids.len());
    let mut failed = 0;
    for &id in photo_ids {
        match build(catalog, id).await {
            Ok(f) => files.push(f),
            Err(e) => {
                tracing::warn!(photo = id.0, "không dựng được sidecar: {e}");
                failed += 1;
            }
        }
    }
    let write_failed = tokio::task::spawn_blocking(move || {
        files
            .iter()
            .filter(|(path, bytes)| {
                write_atomic(path, bytes)
                    .inspect_err(|e| tracing::warn!("không ghi được sidecar: {e}"))
                    .is_err()
            })
            .count()
    })
    .await
    .unwrap_or(photo_ids.len());
    failed + write_failed
}

/// Đọc và kiểm tra một file sidecar.
///
/// # Errors
/// Không đọc được file, JSON hỏng, schema mới hơn bản app này hiểu, hoặc recipe không đọc được
/// thành [`EditRecipe`].
pub fn read_sidecar(path: &Path) -> Result<SidecarFile, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file: SidecarFile =
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: JSON hỏng ({e})", path.display()))?;
    if file.schema_version > SCHEMA_VERSION {
        return Err(format!(
            "{}: tạo bởi bản app mới hơn (schema {} > {SCHEMA_VERSION})",
            path.display(),
            file.schema_version
        ));
    }
    serde_json::from_value::<EditRecipe>(file.recipe.clone())
        .map_err(|e| format!("{}: recipe không hợp lệ ({e})", path.display()))?;
    Ok(file)
}

/// Ảnh chưa có recipe trong catalog mà có sidecar đọc được cạnh file gốc, theo id tăng dần.
/// Sidecar hỏng hoặc của bản app mới hơn bị bỏ qua (log).
///
/// # Errors
/// Lỗi catalog.
pub async fn find_candidates(catalog: &Catalog) -> Result<Vec<SidecarCandidate>, String> {
    let photos = catalog.photos_without_recipe().await.map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || {
        photos
            .into_iter()
            .filter_map(|(photo_id, source)| {
                let path = sidecar_path(&source);
                if !path.is_file() {
                    return None;
                }
                match read_sidecar(&path) {
                    Ok(f) => Some(SidecarCandidate {
                        photo_id,
                        sidecar_path: path.to_string_lossy().into_owned(),
                        exported_at: f.exported_at,
                        engine_version: f.engine_version,
                    }),
                    Err(e) => {
                        tracing::warn!("bỏ qua sidecar: {e}");
                        None
                    }
                }
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

/// Chép recipe từ sidecar vào catalog cho `photo_ids` (thêm một mục lịch sử
/// "Khôi phục từ .pa.json"). Giữ nguyên `schema_version`/`engine_version` của sidecar để bước
/// chuyển đổi engine sau này biết recipe được tạo bởi bản nào. Ảnh đã có recipe bị bỏ qua.
///
/// # Errors
/// Lỗi catalog khi đọc ảnh; lỗi từng ảnh nằm trong [`RestoreReport::errors`].
pub async fn restore(catalog: &Catalog, photo_ids: &[PhotoId]) -> Result<RestoreReport, String> {
    let mut report = RestoreReport::default();
    for &id in photo_ids {
        if catalog.recipe(id).await.map_err(|e| e.to_string())?.is_some() {
            report.skipped += 1;
            continue;
        }
        let photo = catalog.photo(id).await.map_err(|e| e.to_string())?;
        let path = sidecar_path(&photo.source_path);
        let file = match tokio::task::spawn_blocking(move || read_sidecar(&path)).await {
            Ok(Ok(f)) => f,
            Ok(Err(e)) => {
                report.errors.push(e);
                continue;
            }
            Err(e) => {
                report.errors.push(e.to_string());
                continue;
            }
        };
        let new = NewRecipe {
            photo_id: id,
            schema_version: i64::from(file.schema_version),
            engine_version: file.engine_version,
            edited: recipe_rows::is_edited(&file.recipe),
            recipe: file.recipe,
        };
        match catalog.save_recipe(&new, RESTORE_LABEL).await {
            Ok(_) => report.restored += 1,
            Err(e) => report.errors.push(format!("{}: {e}", photo.source_path)),
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, json: &serde_json::Value) {
        std::fs::write(path, serde_json::to_vec(json).expect("json")).expect("ghi");
    }

    #[test]
    fn path_appends_suffix() {
        assert_eq!(
            sidecar_path("E:/Ảnh cưới/IMG_0001.ARW"),
            PathBuf::from("E:/Ảnh cưới/IMG_0001.ARW.pa.json")
        );
    }

    /// Ghi nguyên tử rồi đọc lại; tên thư mục có dấu tiếng Việt.
    #[test]
    fn atomic_write_round_trips() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = dir.path().join("Thư mục có dấu");
        std::fs::create_dir_all(&folder).expect("mkdir");
        let path = folder.join("IMG_0001.ARW.pa.json");
        let file = SidecarFile {
            schema_version: SCHEMA_VERSION,
            engine_version: ENGINE_VERSION.to_string(),
            exported_at: 1,
            recipe: serde_json::json!({ "basic": { "exposure": 0.5 } }),
        };
        write_atomic(&path, &serde_json::to_vec_pretty(&file).expect("json")).expect("ghi");
        assert!(!path.with_extension("json.tmp").exists());
        assert_eq!(read_sidecar(&path).expect("đọc"), file);
    }

    /// Sidecar hỏng, của bản mới hơn, hoặc recipe sai kiểu đều bị từ chối kèm lý do.
    #[test]
    fn rejects_bad_sidecars() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("a.ARW.pa.json");

        std::fs::write(&path, b"{ not json").expect("ghi");
        assert!(read_sidecar(&path).unwrap_err().contains("JSON hỏng"));

        write(
            &path,
            &serde_json::json!({
                "schemaVersion": SCHEMA_VERSION + 1, "engineVersion": "9.0.0",
                "exportedAt": 0, "recipe": {}
            }),
        );
        assert!(read_sidecar(&path).unwrap_err().contains("bản app mới hơn"));

        write(
            &path,
            &serde_json::json!({
                "schemaVersion": SCHEMA_VERSION, "engineVersion": ENGINE_VERSION,
                "exportedAt": 0, "recipe": { "basic": { "exposure": "nhiều" } }
            }),
        );
        assert!(read_sidecar(&path).unwrap_err().contains("recipe không hợp lệ"));
    }

    /// Luồng đầy đủ trên catalog thật: tự ghi khi bật → nhập vào dự án mới → tìm ứng viên →
    /// khôi phục; ảnh đã có recipe không bị sidecar đè.
    #[tokio::test]
    async fn auto_write_then_restore_into_new_catalog() {
        use pa_catalog::NewPhoto;
        let dir = tempfile::tempdir().expect("tempdir");
        let src_dir = dir.path().join("Ảnh gốc");
        std::fs::create_dir_all(&src_dir).expect("mkdir");
        let photos: Vec<NewPhoto> = ["a", "b"]
            .iter()
            .map(|n| NewPhoto {
                source_path: src_dir.join(format!("{n}.ARW")).to_string_lossy().into_owned(),
                file_hash: format!("hash-{n}"),
                file_size: 1,
                width: 60,
                height: 40,
                orientation: 1,
                ..NewPhoto::default()
            })
            .collect();
        let recipe = serde_json::json!({ "basic": { "exposure": 0.7 } });

        // Dự án 1: tắt thì không ghi, bật thì ghi.
        let cat = Catalog::create(&dir.path().join("Dự án 1"), "1")
            .await
            .expect("catalog");
        let source = cat.add_source(&src_dir).await.expect("source");
        let ids = cat.upsert_photos(source, &photos).await.expect("photos");
        let new = |recipe: &serde_json::Value| recipe_rows::from_json(ids[0], recipe.clone()).expect("hàng");
        cat.save_recipe(&new(&recipe), "x").await.expect("save");
        assert_eq!(auto_write(&cat, &[ids[0]]).await, 0);
        let side_a = sidecar_path(&photos[0].source_path);
        assert!(!side_a.exists());
        cat.set_setting(SETTING_AUTO_WRITE, &true).await.expect("setting");
        assert_eq!(auto_write(&cat, &[ids[0]]).await, 0);
        assert_eq!(read_sidecar(&side_a).expect("sidecar").recipe, recipe);
        cat.close().await;

        // Dự án 2 nhập cùng thư mục: chỉ ảnh `a` có sidecar.
        let cat = Catalog::create(&dir.path().join("Dự án 2"), "2")
            .await
            .expect("catalog");
        let source = cat.add_source(&src_dir).await.expect("source");
        let ids = cat.upsert_photos(source, &photos).await.expect("photos");
        let found = find_candidates(&cat).await.expect("candidates");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].photo_id, ids[0]);

        let report = restore(&cat, &[ids[0], ids[1]]).await.expect("restore");
        assert_eq!((report.restored, report.skipped, report.errors.len()), (1, 0, 1));
        let stored = cat.recipe(ids[0]).await.expect("recipe").expect("có recipe");
        assert_eq!(stored.recipe, recipe);
        assert!(
            cat.photo(ids[0]).await.expect("ảnh").edited,
            "khôi phục xong là ảnh đã chỉnh"
        );
        assert!(find_candidates(&cat).await.expect("candidates").is_empty());

        // Đã có recipe: khôi phục lần nữa bị bỏ qua, catalog giữ nguyên.
        let edited = serde_json::json!({ "basic": { "exposure": -1.0 } });
        let new = recipe_rows::from_json(ids[0], edited.clone()).expect("hàng");
        cat.save_recipe(&new, "y").await.expect("save");
        let report = restore(&cat, &[ids[0]]).await.expect("restore");
        assert_eq!((report.restored, report.skipped), (0, 1));
        assert_eq!(cat.recipe(ids[0]).await.expect("recipe").expect("có").recipe, edited);
    }
}
