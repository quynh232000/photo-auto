//! Áp chỉnh sửa cho nhiều ảnh một lượt, và hoàn tác cả lượt (05-pipeline-spec §3.1).
//!
//! Dùng khi áp chỉnh sửa của ảnh đang mở cho cả nhóm ở màn Chỉnh màu, và khi dán chỉnh sửa hay áp preset ở Thư viện.
//! Recipe của mọi ảnh được ghi trong một giao dịch, mỗi ảnh thêm một mục lịch sử.
//!
//! Mỗi lượt là một nhóm job không có job nào. `meta` của nhóm chỉ nhớ mục lịch sử mà lượt đó đã thêm cho từng ảnh;
//! hoàn tác là trả ảnh về mục ngay trước đó, nên làm được cả sau khi mở lại app.
//!
//! Chỉnh cùng lúc cả nhóm (kéo một thanh trượt là mọi ảnh đổi theo) được tính ở giao diện. Ở đây chỉ có phần ghi kết
//! quả ([`save_followers`]).

use crate::normalize::{LOCK, Recipes};
use crate::sidecar;
use pa_catalog::{Catalog, JobGroup, JobGroupId, NewRecipe, PhotoFilter, PhotoId};
use pa_color::{EditPart, EditRecipe, SCHEMA_VERSION};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::Duration;

/// Loại nhóm job của một lượt áp.
const GROUP_EDIT: &str = "edit";
/// Số lượt gần nhất trả về cho UI.
const MAX_REPORTS: i64 = 5;
/// Hai ảnh lệch tỉ lệ khung hình tới mức này vẫn dùng chung khung cắt được (các máy 3:2 không bằng nhau tuyệt đối).
const MAX_ASPECT_DIFF: f32 = 0.01;
/// Nhãn lịch sử của các ảnh chỉnh cùng ảnh đang mở.
const FOLLOW_LABEL: &str = "Chỉnh cùng nhóm";
/// Các lần ghi liền nhau khi chỉnh cùng nhóm chung một mục lịch sử trong khoảng này.
const MERGE_WITHIN: Duration = Duration::from_secs(10 * 60);

/// Chỉnh sửa đem áp cho các ảnh khác.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditSource {
    /// Recipe nguồn.
    pub recipe: EditRecipe,
    /// Chiều rộng chia chiều cao của ảnh nguồn đã xoay đúng chiều; `None` khi không biết, lúc đó không mang theo khung cắt.
    pub aspect: Option<f32>,
}

/// Kết quả một lượt áp; khớp kiểu `BatchEditResult` ở `modules/batch-edit/types`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchEditResult {
    /// Số ảnh đã đổi.
    pub changed: usize,
    /// Số ảnh giữ khung cắt của nó vì khác chiều hoặc khác tỉ lệ với ảnh nguồn.
    pub kept_crop: usize,
}

/// Một lượt áp đã ghi; khớp kiểu `BatchEditReport` ở `modules/batch-edit/types`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchEditReport {
    /// Định danh lượt.
    pub batch_id: JobGroupId,
    /// Lúc áp (Unix ms).
    pub created_at: i64,
    /// Việc đã làm, cũng là nhãn trong lịch sử của từng ảnh.
    pub label: String,
    /// Những phần đã mang theo.
    pub parts: Vec<EditPart>,
    /// Xem [`BatchEditResult`].
    #[serde(flatten)]
    pub result: BatchEditResult,
}

/// Kết quả hoàn tác một lượt; khớp kiểu `BatchEditUndone` ở `modules/batch-edit/types`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchEditUndone {
    /// Số ảnh đã trả về như trước lượt áp.
    pub restored: usize,
    /// Số ảnh giữ nguyên vì đã được chỉnh lại sau lượt áp.
    pub kept: usize,
}

/// Recipe của một ảnh, như UI gửi lên.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoRecipe {
    /// Ảnh.
    photo_id: PhotoId,
    /// Nội dung recipe.
    recipe: serde_json::Value,
}

/// `meta` của nhóm job: đủ để báo lại và hoàn tác lượt áp.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchMeta {
    label: String,
    parts: Vec<EditPart>,
    /// Ảnh đã đổi và `seq` của mục lịch sử mà lượt này thêm cho nó.
    entries: Vec<(PhotoId, i64)>,
    kept_crop: usize,
}

impl BatchMeta {
    fn result(&self) -> BatchEditResult {
        BatchEditResult {
            changed: self.entries.len(),
            kept_crop: self.kept_crop,
        }
    }
}

/// Mang các phần `parts` của `source` sang các ảnh ([`EditRecipe::take_parts`]). Ảnh vốn đã như vậy thì không thêm lịch
/// sử. Ảnh khác chiều hoặc khác tỉ lệ với ảnh nguồn giữ khung cắt của nó.
///
/// - `label`: việc đang làm, ghi vào lịch sử của từng ảnh.
///
/// # Errors
/// Lỗi catalog hoặc recipe đã lưu bị hỏng, dạng chuỗi; khi đó không ảnh nào bị đổi.
pub async fn apply(
    catalog: &Catalog,
    photo_ids: &[PhotoId],
    source: &EditSource,
    parts: &[EditPart],
    label: &str,
) -> Result<BatchEditResult, String> {
    let _guard = LOCK.lock().await;
    let odd = match source.recipe.crop {
        Some(_) if parts.contains(&EditPart::Crop) => other_shapes(catalog, photo_ids, source.aspect).await?,
        _ => HashSet::new(),
    };
    let uncropped: Vec<EditPart> = parts.iter().copied().filter(|&p| p != EditPart::Crop).collect();
    let mut recipes = Recipes::load(catalog).await?;
    for id in photo_ids {
        let parts: &[EditPart] = if odd.contains(id) { &uncropped } else { parts };
        recipes.edit(*id, |r| r.take_parts(&source.recipe, parts));
    }
    let mut meta = BatchMeta {
        label: label.to_string(),
        parts: parts.to_vec(),
        entries: Vec::new(),
        kept_crop: odd.len(),
    };
    if recipes.changed() > 0 {
        meta.entries = recipes.write(catalog, label).await?;
        let value = serde_json::to_value(&meta).map_err(|e| e.to_string())?;
        let created = catalog.create_job_group(GROUP_EDIT, &value, &[]).await;
        created.map_err(|e| e.to_string())?;
    }
    Ok(meta.result())
}

/// Những ảnh không dùng được khung cắt của một ảnh có tỉ lệ `aspect`.
async fn other_shapes(
    catalog: &Catalog,
    photo_ids: &[PhotoId],
    aspect: Option<f32>,
) -> Result<HashSet<PhotoId>, String> {
    let wanted: HashSet<PhotoId> = photo_ids.iter().copied().collect();
    let photos = catalog.photos(&PhotoFilter::default()).await;
    let photos = photos.map_err(|e| e.to_string())?;
    let fits = |(w, h): (i64, i64)| aspect.is_some_and(|a| (w as f32 / h as f32 / a - 1.0).abs() <= MAX_ASPECT_DIFF);
    Ok(photos
        .iter()
        .filter(|p| wanted.contains(&p.id) && !fits(p.upright_size()))
        .map(|p| p.id)
        .collect())
}

/// Trả các ảnh của một lượt về như ngay trước lượt đó, chỉ ở những phần đã mang theo. Ảnh mà người dùng đã chỉnh lại
/// một trong các phần đó thì giữ nguyên; gọi lần nữa không đổi gì.
///
/// # Errors
/// Lượt không tồn tại, lỗi catalog hoặc recipe đã lưu bị hỏng, dạng chuỗi.
pub async fn undo(catalog: &Catalog, id: JobGroupId) -> Result<BatchEditUndone, String> {
    let _guard = LOCK.lock().await;
    let group = catalog.job_group(id).await.map_err(|e| e.to_string())?;
    let group = group.filter(|g| g.kind == GROUP_EDIT).ok_or("Lượt áp này không còn")?;
    let meta: BatchMeta = serde_json::from_value(group.meta).map_err(|e| e.to_string())?;
    let changes = catalog.history_changes(&meta.entries).await;
    let changes = changes.map_err(|e| e.to_string())?;
    let mut recipes = Recipes::load(catalog).await?;
    let mut kept = 0;
    for change in changes {
        let read = |value| {
            serde_json::from_value::<EditRecipe>(value)
                .map_err(|e| format!("Ảnh #{}: lịch sử đã lưu bị hỏng: {e}", change.photo_id.0))
        };
        let after = read(change.after)?;
        let before = change.before.map(read).transpose()?.unwrap_or_default();
        let now = recipes.get(change.photo_id);
        if now.same_parts(&after, &meta.parts) {
            recipes.edit(change.photo_id, |r| r.set_parts(&before, &meta.parts));
        } else if !now.same_parts(&before, &meta.parts) {
            kept += 1;
        }
    }
    recipes.write(catalog, &format!("Hoàn tác: {}", meta.label)).await?;
    Ok(BatchEditUndone {
        restored: recipes.changed(),
        kept,
    })
}

/// Các lượt áp gần nhất, mới nhất trước.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn reports(catalog: &Catalog) -> Result<Vec<BatchEditReport>, String> {
    let groups = catalog.list_job_groups(GROUP_EDIT, MAX_REPORTS).await;
    Ok(groups
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter_map(report)
        .collect())
}

/// Báo cáo của một lượt; `None` khi `meta` không đọc được.
fn report(group: JobGroup) -> Option<BatchEditReport> {
    let meta: BatchMeta = serde_json::from_value(group.meta).ok()?;
    Some(BatchEditReport {
        batch_id: group.id,
        created_at: group.created_at,
        result: meta.result(),
        label: meta.label,
        parts: meta.parts,
    })
}

/// Ghi recipe của các ảnh đang chỉnh cùng ảnh đang mở, trong một giao dịch. Các lần ghi liền nhau chung một mục lịch sử,
/// để kéo vài thanh trượt không sinh hàng chục mục ở mỗi ảnh.
///
/// # Errors
/// Recipe không đọc được, ảnh không tồn tại, hoặc lỗi catalog; khi đó không ảnh nào bị đổi.
pub async fn save_followers(catalog: &Catalog, photos: Vec<PhotoRecipe>) -> Result<(), String> {
    let ids: Vec<PhotoId> = photos.iter().map(|p| p.photo_id).collect();
    let row = |PhotoRecipe { photo_id, recipe }| {
        let engine = EditRecipe::deserialize(&recipe).map_err(|e| e.to_string())?;
        Ok(NewRecipe {
            photo_id,
            schema_version: i64::from(SCHEMA_VERSION),
            engine_version: engine.engine_version,
            recipe,
        })
    };
    let rows = photos.into_iter().map(row).collect::<Result<Vec<_>, String>>()?;
    let saved = catalog.save_recipes(&rows, FOLLOW_LABEL, Some(MERGE_WITHIN)).await;
    saved.map_err(|e| e.to_string())?;
    sidecar::auto_write(catalog, &ids).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pa_catalog::NewPhoto;
    use pa_color::{CropRect, SkinPerson};
    use std::path::Path;

    const LOOK: [EditPart; 3] = [EditPart::Exposure, EditPart::Tone, EditPart::Color];

    /// Dự án tạm có ba ảnh ngang và một ảnh dọc, chưa chỉnh gì.
    async fn project(dir: &Path) -> (Catalog, Vec<PhotoId>) {
        let catalog = Catalog::create(&dir.join("Dự án"), "p").await.expect("dự án");
        let source = catalog.add_source(Path::new("E:/Ảnh")).await.expect("nguồn");
        let photo = |(i, orientation)| NewPhoto {
            source_path: format!("E:/Ảnh/{i}.ARW"),
            file_hash: format!("h{i}"),
            width: if i == 1 { 6024 } else { 6000 },
            height: if i == 1 { 4024 } else { 4000 },
            orientation,
            ..NewPhoto::default()
        };
        let photos: Vec<NewPhoto> = [1, 1, 1, 8].into_iter().enumerate().map(photo).collect();
        let ids = catalog.upsert_photos(source, &photos).await.expect("ảnh");
        (catalog, ids)
    }

    async fn save(catalog: &Catalog, id: PhotoId, recipe: &EditRecipe) {
        let value = serde_json::to_value(recipe).expect("JSON");
        let saved = catalog.save_recipe(id, 1, &recipe.engine_version, &value, "Chỉnh tay");
        saved.await.expect("ghi");
    }

    async fn recipe(catalog: &Catalog, id: PhotoId) -> EditRecipe {
        Recipes::load(catalog).await.expect("recipe").get(id)
    }

    async fn labels(catalog: &Catalog, id: PhotoId) -> Vec<String> {
        let history = catalog.history(id).await.expect("lịch sử");
        history.into_iter().map(|h| h.label).collect()
    }

    fn source(aspect: f32) -> EditSource {
        let mut recipe = EditRecipe::default();
        recipe.basic.exposure = 0.3;
        recipe.basic.contrast = 12.0;
        recipe.basic.saturation = -5.0;
        recipe.skin.smooth = 40.0;
        recipe.crop = Some(CropRect {
            w: 0.5,
            ..CropRect::default()
        });
        EditSource {
            recipe,
            aspect: Some(aspect),
        }
    }

    /// Chỉ các phần đã chọn đổi, mỗi ảnh một mục lịch sử; hoàn tác trả lại đúng số cũ của từng ảnh, kể cả khi ảnh đã
    /// được chỉnh thêm ở phần khác, và không đụng ảnh đã chỉnh lại đúng phần đó.
    #[tokio::test]
    async fn chosen_parts_are_applied_and_undone_together() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, ids) = project(dir.path()).await;
        let mut own = EditRecipe::default();
        own.basic.contrast = 30.0;
        own.skin.people = vec![SkinPerson::default()];
        own.normalize.ev = 0.8;
        save(&catalog, ids[0], &own).await;
        let mut same = EditRecipe::default();
        same.take_parts(&source(1.5).recipe, &LOOK);
        save(&catalog, ids[3], &same).await;

        let done = apply(&catalog, &ids, &source(1.5), &LOOK, "Áp thử").await.expect("áp");
        assert_eq!((done.changed, done.kept_crop), (3, 0));
        let got = recipe(&catalog, ids[0]).await;
        assert_eq!(
            (got.basic.contrast, got.basic.exposure, got.skin.smooth),
            (12.0, 0.3, 0.0)
        );
        assert_eq!((got.crop, got.normalize.ev), (None, 0.8));
        assert_eq!(got.skin.people, own.skin.people);
        assert_eq!(labels(&catalog, ids[0]).await, ["Chỉnh tay", "Áp thử"]);
        assert_eq!(labels(&catalog, ids[3]).await, ["Chỉnh tay"], "vốn đã như vậy");
        let again = apply(&catalog, &ids, &source(1.5), &LOOK, "Áp thử").await.expect("áp");
        assert_eq!(again.changed, 0);
        let batches = reports(&catalog).await.expect("báo cáo");
        assert_eq!(batches.len(), 1, "lượt không đổi gì thì không có gì để hoàn tác");
        assert_eq!((batches[0].result, batches[0].label.as_str()), (done, "Áp thử"));

        // Sau lượt áp: ảnh 0 được cắt, ảnh 1 được kéo lại tương phản.
        let crop = Some(CropRect::default());
        save(&catalog, ids[0], &EditRecipe { crop, ..got }).await;
        let mut tuned = recipe(&catalog, ids[1]).await;
        tuned.basic.contrast = 20.0;
        save(&catalog, ids[1], &tuned).await;
        let undone = undo(&catalog, batches[0].batch_id).await.expect("hoàn tác");
        assert_eq!((undone.restored, undone.kept), (2, 1));
        assert_eq!(recipe(&catalog, ids[0]).await, EditRecipe { crop, ..own });
        assert_eq!(recipe(&catalog, ids[1]).await, tuned);
        assert_eq!(
            recipe(&catalog, ids[2]).await,
            EditRecipe::default(),
            "ảnh chưa chỉnh gì"
        );
        let again = undo(&catalog, batches[0].batch_id).await.expect("hoàn tác");
        assert_eq!((again.restored, again.kept), (0, 1), "ảnh đã về như cũ thì không tính");
        assert_eq!(labels(&catalog, ids[2]).await, ["Áp thử", "Hoàn tác: Áp thử"]);
    }

    /// Khung cắt chỉ sang ảnh cùng chiều, cùng tỉ lệ; ảnh dọc giữ khung của nó mà vẫn nhận các phần khác. Bỏ cắt thì sang
    /// được mọi ảnh.
    #[tokio::test]
    async fn crops_only_go_to_photos_of_the_same_shape() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, ids) = project(dir.path()).await;
        let parts = [EditPart::Crop, EditPart::Skin];
        let done = apply(&catalog, &ids, &source(1.5), &parts, "Áp").await.expect("áp");
        assert_eq!((done.changed, done.kept_crop), (4, 1));
        for (i, id) in ids.iter().enumerate() {
            let got = recipe(&catalog, *id).await;
            assert_eq!((got.crop.is_some(), got.skin.smooth), (i < 3, 40.0), "ảnh {i}");
        }
        let unknown = EditSource {
            aspect: None,
            ..source(1.5)
        };
        let done = apply(&catalog, &ids, &unknown, &[EditPart::Crop], "Áp")
            .await
            .expect("áp");
        assert_eq!((done.changed, done.kept_crop), (0, 4));
        let full = EditSource::default();
        let done = apply(&catalog, &ids, &full, &[EditPart::Crop], "Áp").await.expect("áp");
        assert_eq!((done.changed, done.kept_crop), (3, 0));
    }

    /// Một ảnh không tồn tại thì không ảnh nào bị đổi.
    #[tokio::test]
    async fn errors_change_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, ids) = project(dir.path()).await;
        let strange = [ids[0], PhotoId(999)];
        assert!(apply(&catalog, &strange, &source(1.5), &LOOK, "Áp").await.is_err());
        assert!(reports(&catalog).await.expect("báo cáo").is_empty());
        assert!(labels(&catalog, ids[0]).await.is_empty());
        assert!(undo(&catalog, JobGroupId(7)).await.is_err());
    }

    /// Kéo nhiều lần khi chỉnh cùng nhóm chỉ để lại một mục lịch sử, và hoàn tác một lượt áp sau đó vẫn về đúng chỗ.
    #[tokio::test]
    async fn followers_share_one_history_entry() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, ids) = project(dir.path()).await;
        for exposure in [0.1, 0.2, 0.35] {
            let photo = |photo_id: &PhotoId| PhotoRecipe {
                photo_id: *photo_id,
                recipe: serde_json::json!({ "basic": { "exposure": exposure } }),
            };
            let photos = ids[..2].iter().map(photo).collect();
            save_followers(&catalog, photos).await.expect("ghi");
        }
        assert_eq!(labels(&catalog, ids[1]).await, [FOLLOW_LABEL]);
        apply(&catalog, &ids, &source(1.5), &LOOK, "Áp").await.expect("áp");
        let batch = reports(&catalog).await.expect("báo cáo")[0].batch_id;
        undo(&catalog, batch).await.expect("hoàn tác");
        assert_eq!(recipe(&catalog, ids[1]).await.basic.exposure, 0.35);

        let broken = PhotoRecipe {
            photo_id: ids[0],
            recipe: serde_json::json!({ "basic": 3 }),
        };
        assert!(save_followers(&catalog, vec![broken]).await.is_err());
    }
}
