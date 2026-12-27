//! Áp mức chỉnh da (Làm mịn, Đều màu) cho nhiều ảnh một lần (05-pipeline-spec §6.1).
//!
//! Một lượt áp gồm hai phần:
//!
//! 1. **Ghi mức mới vào recipe** của mọi ảnh trong một giao dịch, mất vài chục mili giây. Từ lúc này màn Chỉnh màu và
//!    bản xuất đã thấy mức mới.
//! 2. **Dựng sẵn bản đồ da** ở nền, mỗi ảnh một job [`JOB_SKIN_MAP`], để lật ảnh và xuất không phải chờ AI. Dừng phần
//!    này thì mức da vẫn giữ: ảnh nào chưa có bản đồ sẽ dựng lúc mở hoặc lúc xuất.
//!
//! Áp cho **một người** ở nhiều ảnh ([`apply_person`]) cũng là một lượt như vậy, chỉ khác là đổi mức riêng của khuôn mặt
//! đó thay vì mức chung; chọn khuôn mặt nào là việc của [`crate::people`].
//!
//! Lượt áp là một nhóm job; mức cũ của từng ảnh nằm trong `meta` của nhóm, nên hoàn tác được cả sau khi mở lại app.

use crate::ai::AiService;
use crate::export;
use crate::measure::usable_photos;
use crate::normalize::{Recipes, load_scenes};
use crate::retouch;
use crate::sidecar;
use pa_catalog::{Catalog, Flag, JobGroup, JobGroupId, JobStatus, NewJob, PhotoId, ResourceClass};
use pa_color::{SkinFace, SkinLevel, SkinPerson};
use pa_jobs::{JobContext, JobError, JobRunner};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Loại job dựng sẵn bản đồ da của một ảnh.
pub const JOB_SKIN_MAP: &str = "skin_map";
/// Loại nhóm job của một lượt áp.
const GROUP_SKIN: &str = "skin";
/// Dựng từng ảnh một: mỗi ảnh đã dùng hết các nhân CPU (xem [`crate::skin`]).
pub const SKIN_MAP_CONCURRENCY: usize = 1;
/// Thấp hơn phân tích và đo: việc này chỉ để đỡ phải chờ về sau.
const SKIN_MAP_PRIORITY: i64 = 3;
/// Số lượt gần nhất trả về cho UI.
const MAX_REPORTS: i64 = 5;
/// `outcome` của ảnh không có khuôn mặt nên không có da để chỉnh.
const NO_FACE: &str = "noFace";

/// Mức da chung của một ảnh.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoSkin {
    /// Ảnh.
    pub photo_id: PhotoId,
    /// Mức làm mịn và đều màu.
    pub skin: SkinLevel,
}

/// Những ảnh có thể áp; khớp kiểu `SkinTargets` ở `modules/skin-batch/types`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinTargets {
    /// Ảnh cùng cảnh với ảnh đang mở, gồm cả nó, trừ ảnh đã loại; rỗng khi ảnh chưa thuộc cảnh nào.
    pub scene: Vec<PhotoId>,
    /// Ảnh gắn cờ Giữ.
    pub picked: Vec<PhotoId>,
    /// Mọi ảnh trừ ảnh đã loại.
    pub all: Vec<PhotoId>,
    /// Những ảnh của dự án có mức chung khác 0, kể cả ảnh đã loại.
    pub edited: Vec<PhotoSkin>,
    /// Những ảnh có người mang mức riêng; áp hàng loạt không đổi các mức đó.
    pub personal: Vec<PhotoId>,
}

/// Một lượt áp; khớp kiểu `SkinBatchReport` ở `modules/skin-batch/types`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinBatchReport {
    /// Định danh lượt.
    pub batch_id: JobGroupId,
    /// Lúc áp (Unix ms).
    pub created_at: i64,
    /// Mức đã áp.
    pub skin: SkinLevel,
    /// Áp cho một người thay vì cả ảnh.
    pub person: bool,
    /// Số ảnh đã đổi mức.
    pub changed: usize,
    /// Số ảnh cần bản đồ da.
    pub total: i64,
    /// Số ảnh đã kết thúc, kể cả lỗi và huỷ.
    pub completed: i64,
    /// Số ảnh không có khuôn mặt: mức da không làm đổi gì.
    pub no_face: i64,
    /// Số ảnh không dựng được bản đồ.
    pub failed: i64,
    /// Số ảnh bị dừng trước khi dựng.
    pub cancelled: i64,
    /// Không còn ảnh nào chờ hay đang dựng.
    pub finished: bool,
    /// Một lỗi (khi `failed > 0`).
    pub error: Option<String>,
}

/// `meta` của nhóm job: đủ để hoàn tác lượt áp.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchMeta {
    /// Mức đã áp.
    skin: SkinLevel,
    /// Mức chung trước đó của từng ảnh đã đổi.
    before: Vec<PhotoSkin>,
    /// Mức riêng trước đó của từng khuôn mặt đã đổi.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    people: Vec<PersonBefore>,
}

/// Mức riêng của một khuôn mặt trước lượt áp.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersonBefore {
    /// Ảnh.
    photo_id: PhotoId,
    /// [`SkinPerson::at`] của mục đã ghi.
    at: [f32; 2],
    /// `None` khi trước đó người này theo mức chung.
    skin: Option<SkinLevel>,
}

/// Một khuôn mặt cần đặt mức riêng.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PersonFace {
    /// Ảnh.
    pub photo_id: PhotoId,
    /// Vị trí và cỡ khuôn mặt.
    pub face: SkinFace,
    /// `[rộng, cao]` của ảnh chia cho cạnh dài.
    pub aspect: [f32; 2],
}

/// Payload của job [`JOB_SKIN_MAP`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SkinMapPayload {
    /// Ảnh cần dựng bản đồ.
    photo_id: PhotoId,
}

/// Những ảnh có thể áp mức da, và mức hiện có của chúng.
///
/// - `photo_id`: ảnh đang mở, để biết cảnh của nó; `None` thì `scene` rỗng.
///
/// # Errors
/// Lỗi catalog hoặc recipe đã lưu bị hỏng, dạng chuỗi.
pub async fn targets(catalog: &Catalog, photo_id: Option<PhotoId>) -> Result<SkinTargets, String> {
    let photos = catalog.photos(&usable_photos()).await.map_err(|e| e.to_string())?;
    let all: Vec<PhotoId> = photos.iter().map(|p| p.id).collect();
    let picked = photos.iter().filter(|p| p.flag == Flag::Pick).map(|p| p.id).collect();
    let scenes = match photo_id {
        Some(_) => load_scenes(catalog).await?,
        None => Vec::new(),
    };
    let has = |ids: &[PhotoId], id| ids.contains(&id);
    let scene = photo_id
        .and_then(|id| {
            let members = |s: &pa_catalog::Scene| s.photos.iter().map(|p| p.photo_id).collect::<Vec<_>>();
            scenes.iter().map(members).find(|ids| has(ids, id))
        })
        .map(|ids| all.iter().copied().filter(|&id| has(&ids, id)).collect())
        .unwrap_or_default();
    let recipes = Recipes::load(catalog).await?;
    let mut edited: Vec<PhotoSkin> = recipes
        .iter()
        .map(|(photo_id, r)| PhotoSkin {
            photo_id,
            skin: r.skin.level(),
        })
        .filter(|p| p.skin.is_active())
        .collect();
    edited.sort_by_key(|e| e.photo_id);
    let mut personal: Vec<PhotoId> = recipes
        .iter()
        .filter(|(_, r)| !r.skin.people.is_empty())
        .map(|(photo_id, _)| photo_id)
        .collect();
    personal.sort();
    Ok(SkinTargets {
        scene,
        picked,
        all,
        edited,
        personal,
    })
}

/// Đặt mức da chung `skin` cho các ảnh rồi xếp hàng dựng bản đồ da. Ảnh đã có đúng mức đó được bỏ qua. Mỗi ảnh đổi thêm
/// một mục lịch sử; mọi chỉnh sửa khác, kể cả mức riêng của từng người, giữ nguyên.
///
/// Trả lượt áp, hoặc `None` khi không ảnh nào phải đổi.
///
/// # Errors
/// Lỗi catalog hoặc recipe đã lưu bị hỏng, dạng chuỗi; khi đó không ảnh nào bị đổi.
pub async fn apply(
    catalog: &Catalog,
    runner: &JobRunner,
    photo_ids: &[PhotoId],
    skin: SkinLevel,
) -> Result<Option<SkinBatchReport>, String> {
    let skin = valid(skin);
    let mut recipes = Recipes::load(catalog).await?;
    let mut before: Vec<PhotoSkin> = Vec::new();
    for &photo_id in photo_ids {
        let old = recipes.get(photo_id).skin.level();
        if old != skin {
            recipes.edit(photo_id, |r| r.skin.set_level(skin));
            before.push(PhotoSkin { photo_id, skin: old });
        }
    }
    if before.is_empty() {
        return Ok(None);
    }
    let label = match skin.is_active() {
        true => format!("Da hàng loạt {:.0} / {:.0}", skin.smooth, skin.even),
        false => "Tắt chỉnh da hàng loạt".to_string(),
    };
    write(catalog, &recipes, &label).await?;
    let changed = recipes.changed_ids();
    let meta = BatchMeta {
        skin,
        before,
        people: Vec::new(),
    };
    start(catalog, runner, meta, &changed).await
}

/// Đặt mức riêng `skin` cho các khuôn mặt rồi xếp hàng dựng bản đồ da. Mặt đã có đúng mức riêng đó được bỏ qua. Mức chung
/// của ảnh và mức của những người khác giữ nguyên.
///
/// Trả lượt áp, hoặc `None` khi không mặt nào phải đổi.
///
/// # Errors
/// Lỗi catalog hoặc recipe đã lưu bị hỏng, dạng chuỗi; khi đó không ảnh nào bị đổi.
pub async fn apply_person(
    catalog: &Catalog,
    runner: &JobRunner,
    faces: &[PersonFace],
    skin: SkinLevel,
) -> Result<Option<SkinBatchReport>, String> {
    let skin = valid(skin);
    let SkinLevel { smooth, even } = skin;
    let mut recipes = Recipes::load(catalog).await?;
    let mut people: Vec<PersonBefore> = Vec::new();
    for &PersonFace { photo_id, face, aspect } in faces {
        let current = recipes.get(photo_id).skin;
        let entry = current.person_of(&face, aspect);
        let old = entry.map(|i| current.people[i]);
        let before = old.as_ref().map(own_level);
        if before == Some(skin) {
            continue;
        }
        let at = old.map_or(face.at, |p| p.at);
        let new = SkinPerson { at, smooth, even };
        recipes.edit(photo_id, |r| match entry {
            Some(i) => r.skin.people[i] = new,
            None => r.skin.people.push(new),
        });
        people.push(PersonBefore {
            photo_id,
            at,
            skin: before,
        });
    }
    if people.is_empty() {
        return Ok(None);
    }
    write(
        catalog,
        &recipes,
        &format!("Da một người {smooth:.0} / {even:.0}, nhiều ảnh"),
    )
    .await?;
    let changed = recipes.changed_ids();
    let meta = BatchMeta {
        skin,
        before: Vec::new(),
        people,
    };
    start(catalog, runner, meta, &changed).await
}

/// Mức riêng của một người.
fn own_level(p: &SkinPerson) -> SkinLevel {
    SkinLevel {
        smooth: p.smooth,
        even: p.even,
    }
}

/// Ghi lượt áp và xếp hàng dựng bản đồ da cho các ảnh `changed` (recipe đã ghi xong).
async fn start(
    catalog: &Catalog,
    runner: &JobRunner,
    meta: BatchMeta,
    changed: &[PhotoId],
) -> Result<Option<SkinBatchReport>, String> {
    // Mức 0 không cần bản đồ da.
    let jobs: Vec<NewJob> = changed
        .iter()
        .filter(|_| meta.skin.is_active())
        .map(|&photo_id| {
            let payload = SkinMapPayload { photo_id };
            NewJob::new(
                JOB_SKIN_MAP,
                ResourceClass::Cpu,
                serde_json::to_value(payload).unwrap_or_default(),
            )
            .with_priority(SKIN_MAP_PRIORITY)
        })
        .collect();
    let meta = serde_json::to_value(meta).map_err(|e| e.to_string())?;
    let (id, _) = runner
        .enqueue_group(GROUP_SKIN, &meta, &jobs)
        .await
        .map_err(|e| e.to_string())?;
    match catalog.job_group(id).await.map_err(|e| e.to_string())? {
        Some(group) => report(catalog, group).await,
        None => Ok(None),
    }
}

/// Trả các ảnh của một lượt về mức da trước đó và dừng phần dựng bản đồ. Ảnh đã được chỉnh da lại sau lượt này thì giữ
/// nguyên. Trả số ảnh đã trả về; gọi lần nữa không đổi gì.
///
/// # Errors
/// Lượt không tồn tại, lỗi catalog hoặc recipe đã lưu bị hỏng, dạng chuỗi.
pub async fn undo(catalog: &Catalog, runner: &JobRunner, id: JobGroupId) -> Result<usize, String> {
    let group = catalog.job_group(id).await.map_err(|e| e.to_string())?;
    let group = group.filter(|g| g.kind == GROUP_SKIN).ok_or("Lượt áp này không còn")?;
    let meta: BatchMeta = serde_json::from_value(group.meta).map_err(|e| e.to_string())?;
    runner.cancel_group(id).await.map_err(|e| e.to_string())?;
    let mut recipes = Recipes::load(catalog).await?;
    for p in &meta.before {
        if recipes.get(p.photo_id).skin.level() == meta.skin {
            recipes.edit(p.photo_id, |r| r.skin.set_level(p.skin));
        }
    }
    for p in &meta.people {
        let people = recipes.get(p.photo_id).skin.people;
        let entry = people.iter().position(|e| e.at == p.at && own_level(e) == meta.skin);
        if let Some(i) = entry {
            recipes.edit(p.photo_id, |r| match p.skin {
                Some(SkinLevel { smooth, even }) => (r.skin.people[i].smooth, r.skin.people[i].even) = (smooth, even),
                None => drop(r.skin.people.remove(i)),
            });
        }
    }
    write(catalog, &recipes, "Hoàn tác da hàng loạt").await?;
    Ok(recipes.changed())
}

/// Các lượt áp gần nhất, mới nhất trước.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn reports(catalog: &Catalog) -> Result<Vec<SkinBatchReport>, String> {
    let groups = catalog
        .list_job_groups(GROUP_SKIN, MAX_REPORTS)
        .await
        .map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(groups.len());
    for group in groups {
        out.extend(report(catalog, group).await?);
    }
    Ok(out)
}

/// Handler job [`JOB_SKIN_MAP`]: dựng bản đồ da của ảnh theo recipe hiện tại. Ảnh đã tắt chỉnh da trong lúc chờ thì bỏ
/// qua.
///
/// # Errors
/// [`JobError::fatal`] khi không đọc được file gốc, thiếu model hoặc AI không chạy được; [`JobError::Cancelled`] khi bị
/// huỷ.
pub fn run_skin_map(catalog: &Catalog, ai: &AiService, ctx: &JobContext) -> Result<(), JobError> {
    let id = ctx.payload::<SkinMapPayload>()?.photo_id;
    let photo = ctx
        .block_on(catalog.photo(id))
        .map_err(|e| JobError::fatal(format!("Ảnh #{}: {e}", id.0)))?;
    let fail = |e: String| JobError::fatal(format!("{}: {e}", photo.source_path));
    let recipe = ctx.block_on(recipe_of(catalog, id)).map_err(fail)?;
    if !recipe.skin.is_active() {
        ctx.set_result(json!({ "outcome": "off" }));
        return Ok(());
    }
    let baseline_ev = export::photo_baseline(catalog, ctx, &photo)?;
    ctx.check_cancelled()?;
    let (paths, engine) = (catalog.paths(), recipe.engine());
    let retouched = retouch::ensure(&photo, paths, engine, baseline_ev, &recipe.retouch_ops, Some(ai));
    if let Some(failure) = &retouched.failed {
        return Err(fail(failure.message.clone()));
    }
    ctx.check_cancelled()?;
    let map = export::skin_map(catalog, ai, ctx, &photo, &recipe, baseline_ev, &retouched)?;
    let outcome = if map.is_neutral() { NO_FACE } else { "ready" };
    ctx.set_result(json!({ "outcome": outcome }));
    Ok(())
}

/// Recipe đã lưu của một ảnh; mặc định khi ảnh chưa chỉnh gì.
async fn recipe_of(catalog: &Catalog, id: PhotoId) -> Result<pa_color::EditRecipe, String> {
    match catalog.recipe(id).await.map_err(|e| e.to_string())? {
        Some(stored) => serde_json::from_value(stored.recipe).map_err(|e| format!("recipe đã lưu bị hỏng: {e}")),
        None => Ok(pa_color::EditRecipe::default()),
    }
}

/// Hai mức đưa về giá trị hợp lệ của thanh trượt.
fn valid(skin: SkinLevel) -> SkinLevel {
    SkinLevel {
        smooth: level(skin.smooth),
        even: level(skin.even),
    }
}

/// Mức hợp lệ của thanh trượt: số nguyên 0..=100.
fn level(value: f32) -> f32 {
    if value.is_finite() {
        value.round().clamp(0.0, 100.0)
    } else {
        0.0
    }
}

/// Ghi các recipe đã đổi trong một giao dịch rồi cập nhật sidecar nếu dự án bật tự ghi.
async fn write(catalog: &Catalog, recipes: &Recipes, label: &str) -> Result<(), String> {
    catalog
        .save_recipes(&recipes.rows()?, label, None)
        .await
        .map_err(|e| e.to_string())?;
    sidecar::auto_write(catalog, &recipes.changed_ids()).await;
    Ok(())
}

/// Báo cáo của một lượt; `None` khi `meta` không đọc được.
async fn report(catalog: &Catalog, group: JobGroup) -> Result<Option<SkinBatchReport>, String> {
    let Ok(meta) = serde_json::from_value::<BatchMeta>(group.meta) else {
        return Ok(None);
    };
    let counts = catalog.job_group_counts(group.id).await.map_err(|e| e.to_string())?;
    let c = counts.counts;
    let error = if c.failed > 0 {
        let failed = catalog.list_group_jobs(group.id, &[JobStatus::Failed], 1).await;
        failed.map_err(|e| e.to_string())?.pop().and_then(|j| j.error)
    } else {
        None
    };
    Ok(Some(SkinBatchReport {
        batch_id: group.id,
        created_at: group.created_at,
        skin: meta.skin,
        person: !meta.people.is_empty(),
        changed: meta.before.len() + meta.people.len(),
        total: counts.total(),
        completed: c.done + c.failed + c.cancelled,
        no_face: counts.outcomes.get(NO_FACE).copied().unwrap_or(0),
        failed: c.failed,
        cancelled: c.cancelled,
        finished: counts.finished(),
        error,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{AiConfig, KIND_FACES};
    use crate::import::start_runner;
    use pa_ai::Analyzer;
    use pa_catalog::{DecodeSupport, FlagSource, NewAnalysis, NewPhoto};
    use pa_color::{EditRecipe, SkinPerson, SkinRetouch};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    const SKIN: SkinLevel = SkinLevel {
        smooth: 40.0,
        even: 30.0,
    };

    /// Cả ảnh một mức.
    fn whole(SkinLevel { smooth, even }: SkinLevel) -> SkinRetouch {
        SkinRetouch {
            smooth,
            even,
            people: Vec::new(),
        }
    }

    /// Dự án tạm có ba ảnh nguồn JPEG đã phân tích mà không có mặt nào: dựng bản đồ được mà không cần AI.
    async fn project(dir: &Path) -> (Catalog, Vec<PhotoId>, JobRunner) {
        let catalog = Catalog::create(&dir.join("Dự án"), "p").await.expect("dự án");
        let folder = catalog.add_source(dir).await.expect("nguồn");
        let photos: Vec<NewPhoto> = (0..3)
            .map(|i| {
                let source = dir.join(format!("ảnh {i}.jpg"));
                let img = image::RgbImage::from_pixel(60, 40, image::Rgb([180, 140, 120]));
                img.save(&source).expect("ghi");
                img.save(catalog.paths().previews.join(format!("ab{i}.jpg")))
                    .expect("ghi");
                NewPhoto {
                    source_path: source.to_string_lossy().into_owned(),
                    file_hash: format!("ab{i}"),
                    width: 60,
                    height: 40,
                    orientation: 1,
                    decode_support: DecodeSupport::PreviewOnly,
                    ..Default::default()
                }
            })
            .collect();
        let ids = catalog.upsert_photos(folder, &photos).await.expect("ảnh");
        let faces: Vec<NewAnalysis> = ids
            .iter()
            .enumerate()
            .map(|(i, &photo_id)| NewAnalysis {
                photo_id,
                kind: KIND_FACES.to_string(),
                model_ref: Analyzer::faces_model_ref(),
                input_hash: format!("ab{i}"),
                payload: json!({ "faces": [] }),
                data: None,
            })
            .collect();
        catalog.save_analyses(&faces).await.expect("mặt");
        let ai = AiService::new(AiConfig {
            worker_exe: Some(PathBuf::from("D:/không có/pa-ai-worker.exe")),
            ..AiConfig::default()
        });
        let runner = start_runner(catalog.clone(), Arc::new(ai)).await.expect("hàng đợi");
        (catalog, ids, runner)
    }

    async fn save(catalog: &Catalog, id: PhotoId, recipe: &EditRecipe) {
        let value = serde_json::to_value(recipe).expect("JSON");
        let saved = catalog.save_recipe(id, 1, &recipe.engine_version, &value, "Chỉnh tay");
        saved.await.expect("ghi");
    }

    /// Mọi ảnh nhận mức mới, chỉnh sửa khác còn nguyên, ảnh đã đúng mức không thêm lịch sử; hoàn tác trả lại đúng mức
    /// cũ nhưng không đụng ảnh đã chỉnh da lại sau đó.
    #[tokio::test(flavor = "multi_thread")]
    async fn applying_changes_only_skin_and_can_be_undone() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, ids, runner) = project(dir.path()).await;
        let mut edited = EditRecipe::default();
        edited.basic.contrast = 15.0;
        edited.skin.smooth = 80.0;
        edited.skin.people = vec![SkinPerson {
            at: [0.4, 0.3],
            smooth: 10.0,
            even: 0.0,
        }];
        save(&catalog, ids[0], &edited).await;
        let same = EditRecipe {
            skin: whole(SKIN),
            ..EditRecipe::default()
        };
        save(&catalog, ids[1], &same).await;

        let batch = apply(&catalog, &runner, &ids, SKIN).await.expect("áp").expect("có đổi");
        assert_eq!((batch.changed, batch.total), (2, 2));
        let first = recipe_of(&catalog, ids[0]).await.expect("recipe");
        assert_eq!((first.skin.level(), first.basic.contrast), (SKIN, 15.0));
        assert_eq!(first.skin.people, edited.skin.people, "mức riêng còn nguyên");
        assert_eq!(targets(&catalog, None).await.expect("ảnh").personal, ids[..1]);
        assert_eq!(catalog.history(ids[1]).await.expect("lịch sử").len(), 1);
        assert_eq!(apply(&catalog, &runner, &ids, SKIN).await, Ok(None));

        runner.wait_idle().await.expect("chạy xong");
        let done = reports(&catalog).await.expect("báo cáo");
        assert_eq!(done.len(), 1);
        assert_eq!((done[0].completed, done[0].no_face, done[0].failed), (2, 2, 0));
        assert!(done[0].finished);

        let mut again = recipe_of(&catalog, ids[2]).await.expect("recipe");
        again.skin.smooth = 55.0;
        save(&catalog, ids[2], &again).await;
        assert_eq!(undo(&catalog, &runner, batch.batch_id).await, Ok(1));
        assert_eq!(recipe_of(&catalog, ids[0]).await.expect("recipe"), edited);
        assert_eq!(recipe_of(&catalog, ids[2]).await.expect("recipe").skin.smooth, 55.0);
        assert_eq!(undo(&catalog, &runner, batch.batch_id).await, Ok(0));
        runner.shutdown(std::time::Duration::from_secs(5)).await;
    }

    /// Đưa mức về 0 không cần dựng gì; ảnh không tồn tại thì không ảnh nào bị đổi.
    #[tokio::test(flavor = "multi_thread")]
    async fn turning_off_needs_no_maps_and_errors_change_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, ids, runner) = project(dir.path()).await;
        assert!(
            apply(&catalog, &runner, &[ids[0], PhotoId(999)], SKIN).await.is_err(),
            "ảnh lạ"
        );
        assert_eq!(
            recipe_of(&catalog, ids[0]).await.expect("recipe"),
            EditRecipe::default()
        );
        apply(&catalog, &runner, &ids[..1], SKIN).await.expect("áp");
        let off = apply(&catalog, &runner, &ids, SkinLevel::default()).await.expect("tắt");
        let off = off.expect("có đổi");
        assert_eq!((off.changed, off.total, off.finished), (1, 0, true));
        assert!(targets(&catalog, None).await.expect("ảnh").edited.is_empty());
        runner.shutdown(std::time::Duration::from_secs(5)).await;
    }

    /// Ảnh đã loại không nằm trong nhóm nào, nhưng mức da của nó vẫn được báo.
    #[tokio::test(flavor = "multi_thread")]
    async fn targets_leave_rejected_photos_out() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, ids, runner) = project(dir.path()).await;
        for (id, flag) in [(ids[0], Flag::Pick), (ids[2], Flag::Reject)] {
            catalog.set_flag(&[id], flag, FlagSource::User).await.expect("cờ");
        }
        let edited = EditRecipe {
            skin: whole(SKIN),
            ..EditRecipe::default()
        };
        save(&catalog, ids[2], &edited).await;
        let found = targets(&catalog, Some(ids[0])).await.expect("ảnh");
        assert_eq!(found.picked, ids[..1]);
        assert_eq!(found.all, ids[..2]);
        assert!(found.scene.is_empty());
        let rejected = PhotoSkin {
            photo_id: ids[2],
            skin: SKIN,
        };
        assert_eq!(found.edited, [rejected]);
        runner.shutdown(std::time::Duration::from_secs(5)).await;
    }

    /// Ảnh cùng cảnh, trừ ảnh đã loại.
    #[tokio::test]
    async fn targets_know_the_scene() {
        let p = crate::normalize::testutil::project().await;
        crate::normalize::run(&p.cat).await.expect("cân");
        let reject = p.cat.set_flag(&p.ids[6..7], Flag::Reject, FlagSource::User);
        reject.await.expect("cờ");
        let found = targets(&p.cat, Some(p.ids[8])).await.expect("ảnh");
        assert_eq!(found.scene, [p.ids[5], p.ids[7], p.ids[8], p.ids[9]]);
    }
}
