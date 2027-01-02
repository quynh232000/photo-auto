//! Hàng đợi xuất ảnh hàng loạt trên `pa-jobs`: mỗi lô là một **nhóm job** (`export`), mỗi ảnh
//! là một job con (`export.photo`) render bằng `pa-render`.
//!
//! - **Song song có giới hạn:** tối đa [`EXPORT_CONCURRENCY`] ảnh cùng lúc (mỗi ảnh đã tự song
//!   song hoá bên trong và chiếm ~1–2 GB RAM với RAW 45–60 MP).
//! - **Tên file lập trước:** khi xếp lô, [`pa_render::plan_output_paths`] chốt đường dẫn đích
//!   của từng ảnh; job chỉ ghi đúng đường dẫn đó (ghi nguyên tử `.tmp` → rename). Nhờ vậy các job
//!   song song không tranh tên, và chạy lại sau crash ghi đè đúng file của mình thay vì sinh `_1`.
//! - **Chia thư mục theo phần lễ** (tuỳ chọn): mỗi phần một thư mục con ([`crate::ceremony::photo_folders`]), chốt
//!   cùng lúc với tên file nên đổi phần lễ sau khi xếp lô không làm ảnh chạy sang thư mục khác.
//! - **Tạm dừng / chạy tiếp / huỷ / thử lại ảnh lỗi** theo từng lô; trạng thái lưu trong
//!   `catalog.db` nên mở lại app thì lô chạy tiếp từ ảnh còn dở.
//! - **Báo cáo** ([`ExportBatchReport`]) đọc thẳng từ DB: số ảnh theo trạng thái, lỗi từng ảnh.
//! - **LUT sáng tạo** (`lut_ref`, bước 10) tra trong kho LUT của dự án ([`crate::luts`]); ảnh
//!   tham chiếu LUT không có trong dự án bị báo lỗi, không xuất sai màu so với preview.
//! - **Xoá vật thể, bóp eo:** dùng đúng miếng vá của màn Chỉnh màu ([`crate::retouch`]); thiếu thì dựng ngay trong job, không
//!   dựng được thì báo lỗi chứ không xuất ảnh còn nguyên vật đó.
//! - **File gốc** (`ExportFormat::Original`): chép nguyên file RAW, không áp chỉnh sửa nào. Không cho chép vào
//!   thư mục đang chứa ảnh gốc của dự án, để chính sách "Ghi đè" không bao giờ đè lên ảnh gốc.
//! - **Làm mịn da:** dùng đúng bản đồ da của màn Chỉnh màu ([`crate::skin`]); ảnh chưa có thì dựng ngay trong job.
//!   Không dựng được (thiếu model, AI lỗi) thì ảnh đó báo lỗi, không lặng lẽ xuất bản chưa làm mịn.
//! - **Chỉnh riêng Người, Nền:** cũng vậy, với mask người ([`crate::person`]).

use crate::ai::{self, AiService};
use crate::baseline;
use crate::ceremony;
use crate::develop::source_error;
use crate::luts::LutCache;
use crate::person;
use crate::retouch::{self, Retouched};
use crate::skin;
use pa_catalog::{Catalog, DecodeSupport, JobGroup, JobGroupId, JobStatus, Photo, PhotoFilter, PhotoId};
use pa_color::{EditRecipe, Lut3D, NOMINAL_BASELINE_EV, PersonMask, RetouchOp, SkinMap};
use pa_jobs::{JobContext, JobError, JobRunner, NewJob, ResourceClass};
use pa_render::{
    ConflictPolicy, ExportFormat, ExportProfile, OutputSource, PhotoLayers, PlannedOutput, copy_original,
    plan_output_paths, render_jpeg_to_file, render_raw_to_file,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Loại job xuất một ảnh.
pub const JOB_EXPORT_PHOTO: &str = "export.photo";

/// Loại nhóm job của một lô xuất.
pub const GROUP_EXPORT: &str = "export";

/// Số ảnh xuất cùng lúc tối đa. Đo trên máy dev (i5-10300H 4C/8T, 16 GB): 3 ảnh đồng thời cho
/// thông lượng cao nhất (0,57 ảnh/s @45 MP, `docs/reports/phase-2-export-bench.md`).
/// Cần đo lại trên máy tham chiếu 8 nhân.
pub const EXPORT_CONCURRENCY: usize = 3;

/// Số lỗi tối đa trả về trong một báo cáo (UI chỉ hiện danh sách ngắn).
const MAX_REPORTED_ERRORS: i64 = 200;

/// Payload của job [`JOB_EXPORT_PHOTO`]: tự đủ để chạy, không cần đọc lại nhóm.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPhotoPayload {
    /// Ảnh cần xuất.
    pub photo_id: PhotoId,
    /// Đường dẫn đích đã lập khi xếp lô (hoặc bỏ qua vì file đã có).
    pub output: PlannedOutput,
    /// Cấu hình xuất của lô.
    pub profile: ExportProfile,
}

/// Dữ liệu riêng của nhóm [`GROUP_EXPORT`] (cột `job_group.meta`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportBatchMeta {
    /// Thư mục đích.
    pub dest_dir: String,
    /// Cấu hình xuất.
    pub profile: ExportProfile,
}

/// Lỗi của một ảnh trong lô.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPhotoError {
    /// Ảnh lỗi (`None` nếu payload hỏng).
    pub photo_id: Option<PhotoId>,
    /// Thông điệp lỗi (đã gồm đường dẫn ảnh gốc).
    pub message: String,
}

/// Báo cáo tiến độ và kết quả của một lô xuất, đọc từ `catalog.db`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportBatchReport {
    /// Định danh lô (nhóm job).
    pub batch_id: JobGroupId,
    /// Thư mục đích.
    pub dest_dir: String,
    /// Thời điểm tạo lô (Unix ms).
    pub created_at: i64,
    /// Tổng số ảnh trong lô.
    pub total: i64,
    /// Số ảnh đã kết thúc (thành công + bỏ qua + lỗi + huỷ).
    pub completed: i64,
    /// Số ảnh đã ghi file.
    pub succeeded: i64,
    /// Số ảnh bỏ qua (file đã có, chính sách `Skip`).
    pub skipped: i64,
    /// Số ảnh lỗi.
    pub failed: i64,
    /// Số ảnh bị huỷ.
    pub cancelled: i64,
    /// Số ảnh đang render.
    pub running: i64,
    /// Số ảnh đang chờ.
    pub queued: i64,
    /// `true` khi lô đang tạm dừng.
    pub paused: bool,
    /// `true` khi không còn ảnh chờ hoặc đang chạy.
    pub finished: bool,
    /// Lỗi từng ảnh (tối đa 200 dòng đầu).
    pub errors: Vec<ExportPhotoError>,
}

/// Xếp một lô xuất: đọc ảnh, lập tên file đích cho cả lô, tạo nhóm job và các job con.
///
/// - `photo_ids`: ảnh cần xuất, theo thứ tự (quyết định `{seq}` trong mẫu tên).
/// - `dest_dir`: thư mục đích (tạo nếu chưa có).
/// - `by_ceremony`: chia ảnh vào các thư mục con theo phần lễ.
///
/// # Errors
/// Không tạo được thư mục đích, chép file gốc vào thư mục đang chứa ảnh gốc, ảnh không có trong catalog, mẫu tên không hợp lệ, lỗi catalog.
pub async fn enqueue_export_batch(
    runner: &JobRunner,
    catalog: &Catalog,
    photo_ids: Vec<PhotoId>,
    dest_dir: String,
    profile: ExportProfile,
    by_ceremony: bool,
) -> Result<JobGroupId, String> {
    let dest = PathBuf::from(&dest_dir);
    std::fs::create_dir_all(&dest).map_err(|e| format!("Không tạo được thư mục đích {dest_dir}: {e}"))?;

    let mut sources = Vec::with_capacity(photo_ids.len());
    for &id in &photo_ids {
        let photo = catalog.photo(id).await.map_err(|e| format!("Ảnh #{}: {e}", id.0))?;
        sources.push(PathBuf::from(photo.source_path));
    }
    let folders = match by_ceremony {
        true => Some(ceremony::photo_folders(catalog, &photo_ids).await?),
        false => None,
    };
    // Lập kế hoạch có kiểm tra file tồn tại trên đĩa (hàng nghìn lần `exists`): chạy ngoài luồng async.
    let planned = {
        let profile = profile.clone();
        tokio::task::spawn_blocking(move || {
            let folder = |i: usize| folders.as_ref().map(|f| f[i].as_str());
            let refs: Vec<OutputSource<'_>> = sources
                .iter()
                .enumerate()
                .map(|(i, path)| OutputSource {
                    path,
                    seq: i + 1,
                    folder: folder(i),
                })
                .collect();
            plan_output_paths(&dest, &refs, &profile)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?
    };
    let copies_originals = profile.format == ExportFormat::Original;
    if copies_originals {
        reject_source_folders(catalog, &planned).await?;
    }

    let jobs: Vec<NewJob> = photo_ids
        .iter()
        .zip(planned)
        .map(|(&photo_id, output)| {
            let payload = ExportPhotoPayload {
                photo_id,
                output,
                profile: profile.clone(),
            };
            NewJob::new(
                JOB_EXPORT_PHOTO,
                if copies_originals {
                    ResourceClass::Io
                } else {
                    ResourceClass::Cpu
                },
                serde_json::to_value(&payload).unwrap_or_default(),
            )
            .with_priority(5)
            // Lỗi render là lỗi vĩnh viễn (file hỏng, LUT thiếu); "Thử lại ảnh lỗi" do người dùng bấm.
            .with_max_attempts(1)
        })
        .collect();
    let meta = serde_json::to_value(ExportBatchMeta { dest_dir, profile }).unwrap_or_default();
    let (group, _) = runner
        .enqueue_group(GROUP_EXPORT, &meta, &jobs)
        .await
        .map_err(|e| e.to_string())?;
    Ok(group)
}

/// Báo lỗi nếu có file trong `planned` sẽ nằm ở thư mục đang chứa ảnh gốc của bất kỳ ảnh nào trong dự án, kể cả ảnh
/// không nằm trong lô. So đường dẫn thật, nên khác hoa thường hay đi qua liên kết vẫn nhận ra.
async fn reject_source_folders(catalog: &Catalog, planned: &[PlannedOutput]) -> Result<(), String> {
    let photos = catalog
        .photos(&PhotoFilter::default())
        .await
        .map_err(|e| e.to_string())?;
    let dests: HashSet<PathBuf> = planned
        .iter()
        .filter_map(|o| match o {
            PlannedOutput::Write(path) | PlannedOutput::Skip(path) => path.parent().map(Path::to_path_buf),
        })
        .collect();
    let holds_originals = tokio::task::spawn_blocking(move || {
        let folders: HashSet<&Path> = photos
            .iter()
            .filter_map(|p| Path::new(&p.source_path).parent())
            .collect();
        // Thư mục con chưa có trên đĩa thì chưa thể chứa ảnh gốc.
        let mut real = HashSet::with_capacity(dests.len());
        for dest in dests {
            match std::fs::canonicalize(&dest) {
                Ok(path) => drop(real.insert(path)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        // Thư mục nguồn không còn (ổ rời đã rút) thì không thể trùng thư mục đích đang có.
        Ok::<_, std::io::Error>(
            folders
                .into_iter()
                .filter_map(|f| std::fs::canonicalize(f).ok())
                .any(|f| real.contains(&f)),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    if holds_originals {
        return Err(
            "Thư mục này đang chứa ảnh gốc của dự án. Hãy chọn thư mục khác hoặc đặt vào thư mục con.".to_string(),
        );
    }
    Ok(())
}

/// Handler job [`JOB_EXPORT_PHOTO`]: render một ảnh (hoặc chép file gốc) tới đường dẫn đã lập.
///
/// Ghi `result` = `{"outcome": "written" | "skipped", "path": …}`.
///
/// # Errors
/// [`JobError::fatal`] khi đọc catalog, tra LUT, dựng miếng vá, dựng bản đồ da, render hoặc chép file lỗi; [`JobError::Cancelled`] khi bị huỷ.
pub fn run_export_photo(
    catalog: &Catalog,
    luts: &Mutex<LutCache>,
    ai: &AiService,
    ctx: &JobContext,
) -> Result<(), JobError> {
    let payload: ExportPhotoPayload = ctx.payload()?;
    ctx.check_cancelled()?;

    let dest_path = match &payload.output {
        PlannedOutput::Skip(path) => {
            ctx.set_result(json!({ "outcome": "skipped", "path": path }));
            return Ok(());
        }
        PlannedOutput::Write(path) => path.clone(),
    };
    // Chính sách `Skip`: file xuất hiện sau khi lập kế hoạch (hoặc job chạy lại sau khi đã ghi
    // xong) thì không ghi lại.
    if payload.profile.conflict == ConflictPolicy::Skip && dest_path.exists() {
        ctx.set_result(json!({ "outcome": "skipped", "path": dest_path }));
        return Ok(());
    }

    let photo_id = payload.photo_id;
    let photo = ctx
        .block_on(catalog.photo(photo_id))
        .map_err(|e| JobError::fatal(format!("Ảnh #{}: {e}", photo_id.0)))?;
    if payload.profile.format == ExportFormat::Original {
        copy_original(Path::new(&photo.source_path), &dest_path)
            .map_err(|e| JobError::fatal(format!("{}: {}", photo.source_path, source_error(&e))))?;
        ctx.set_result(json!({ "outcome": "written", "path": dest_path }));
        return Ok(());
    }
    let recipe = match ctx
        .block_on(catalog.recipe(photo_id))
        .map_err(|e| JobError::fatal(format!("Ảnh #{}: {e}", photo_id.0)))?
    {
        Some(stored) => serde_json::from_value::<EditRecipe>(stored.recipe).unwrap_or_default(),
        None => EditRecipe::default(),
    };

    // Tra LUT trước khi render: thiếu LUT thì báo lỗi, không ghi gì.
    let creative_lut = match &recipe.lut_ref {
        Some(lref) => {
            let mut cache = luts.lock().unwrap_or_else(|e| e.into_inner());
            Some(
                cache
                    .get(&catalog.paths().root, &lref.hash)
                    .map_err(|e| JobError::fatal(format!("{}: LUT \"{}\": {e}", photo.source_path, lref.name)))?,
            )
        }
        None => None,
    };
    let creative_lut: Option<&Lut3D> = creative_lut.as_deref();
    ctx.check_cancelled()?;

    let source_path = Path::new(&photo.source_path);
    let baseline_ev = photo_baseline(catalog, ctx, &photo)?;
    let ops = &recipe.retouch_ops;
    let retouched = retouch::ensure(&photo, catalog.paths(), recipe.engine(), baseline_ev, ops, Some(ai));
    if let Some(failure) = &retouched.failed {
        let what = match ops.get(failure.op) {
            Some(RetouchOp::Waist(_)) => "không bóp được eo",
            _ => "không xoá được vật thể",
        };
        let message = format!("{}: {what}: {}", photo.source_path, failure.message);
        return Err(JobError::fatal(message));
    }
    ctx.check_cancelled()?;
    let skin = match recipe.skin.is_active() {
        true => Some(skin_map(catalog, ai, ctx, &photo, &recipe, baseline_ev, &retouched)?),
        false => None,
    };
    let person = match recipe.needs_person_mask() {
        true => Some(person_mask(catalog, ai, ctx, &photo, &recipe, baseline_ev, &retouched)?),
        false => None,
    };
    let layers = PhotoLayers {
        skin: skin.as_ref(),
        person: person.as_ref(),
        patches: &retouched.patches,
    };
    ctx.check_cancelled()?;
    let mut profile = payload.profile;
    profile.metadata.clock_offset_s = photo.clock_offset_s;
    let rendered = match photo.decode_support {
        DecodeSupport::Full => render_raw_to_file(
            source_path,
            &recipe,
            baseline_ev,
            creative_lut,
            layers,
            &dest_path,
            &profile,
        ),
        DecodeSupport::PreviewOnly => {
            let jpeg_path = photo.sidecar_jpeg_path.as_deref().map(Path::new).unwrap_or(source_path);
            render_jpeg_to_file(jpeg_path, &recipe, creative_lut, layers, &dest_path, &profile)
        }
    };
    rendered.map_err(|e| JobError::fatal(format!("{}: {}", photo.source_path, source_error(&e))))?;
    ctx.set_result(json!({ "outcome": "written", "path": dest_path }));
    Ok(())
}

/// Bản đồ da của ảnh trong một job: có sẵn nếu ảnh từng mở trong màn Chỉnh màu hoặc đã được dựng sẵn
/// ([`crate::skin_batch`]), không thì dựng tại đây.
///
/// # Errors
/// [`JobError::fatal`] kèm đường dẫn ảnh, khi [`skin::ensure`] lỗi.
pub(crate) fn skin_map(
    catalog: &Catalog,
    ai: &AiService,
    ctx: &JobContext,
    photo: &Photo,
    recipe: &EditRecipe,
    baseline_ev: f32,
    retouched: &Retouched,
) -> Result<SkinMap, JobError> {
    let fail = |e: String| JobError::fatal(format!("{}: không làm mịn da được: {e}", photo.source_path));
    let analysis = ctx.block_on(ai::photo_analysis(catalog, photo.id)).map_err(fail)?;
    let (paths, engine) = (catalog.paths(), recipe.engine());
    skin::ensure(photo, paths, engine, baseline_ev, analysis.faces, retouched, ai).map_err(fail)
}

/// Mask người của ảnh trong một job: có sẵn nếu ảnh từng mở trong màn Chỉnh màu, không thì dựng tại đây.
///
/// # Errors
/// [`JobError::fatal`] kèm đường dẫn ảnh, khi [`person::ensure`] lỗi.
fn person_mask(
    catalog: &Catalog,
    ai: &AiService,
    ctx: &JobContext,
    photo: &Photo,
    recipe: &EditRecipe,
    baseline_ev: f32,
    retouched: &Retouched,
) -> Result<PersonMask, JobError> {
    let fail = |e: String| JobError::fatal(format!("{}: không chỉnh riêng người được: {e}", photo.source_path));
    let analysis = ctx.block_on(ai::photo_analysis(catalog, photo.id)).map_err(fail)?;
    let (paths, engine) = (catalog.paths(), recipe.engine());
    let faces = analysis.faces.as_deref();
    person::ensure(photo, paths, engine, baseline_ev, faces, retouched, ai).map_err(fail)
}

/// Nền phơi sáng (EV) của ảnh trong một job.
///
/// # Errors
/// [`JobError::fatal`] khi lỗi catalog.
pub(crate) fn photo_baseline(catalog: &Catalog, ctx: &JobContext, photo: &Photo) -> Result<f32, JobError> {
    match photo.decode_support {
        DecodeSupport::Full => baseline_ev(catalog, ctx, photo),
        DecodeSupport::PreviewOnly => Ok(NOMINAL_BASELINE_EV),
    }
}

/// Nền phơi sáng của ảnh RAW. Hầu hết ảnh đã được đo khi mở hoặc khi cân; ảnh xuất ngay sau khi nhập thì
/// đo tại đây, tốn thêm một lần giải nén RAW (~0,1–0,3 s).
fn baseline_ev(catalog: &Catalog, ctx: &JobContext, photo: &Photo) -> Result<f32, JobError> {
    let fail = |e: String| JobError::fatal(format!("{}: {e}", photo.source_path));
    if let Some(ev) = ctx.block_on(baseline::of_photo(catalog, photo)).map_err(fail)? {
        return Ok(ev);
    }
    let measured = [(photo.clone(), baseline::decode_and_measure(photo, catalog.paths()))];
    let known = ctx.block_on(baseline::remember(catalog, &measured)).map_err(fail)?;
    Ok(known.get(photo).unwrap_or(measured[0].1.ev))
}

/// Dựng báo cáo của một lô từ nhóm job và số đếm trong DB.
async fn build_report(catalog: &Catalog, group: JobGroup) -> Result<ExportBatchReport, String> {
    let counts = catalog.job_group_counts(group.id).await.map_err(|e| e.to_string())?;
    let failed_jobs = if counts.counts.failed > 0 {
        catalog
            .list_group_jobs(group.id, &[JobStatus::Failed], MAX_REPORTED_ERRORS)
            .await
            .map_err(|e| e.to_string())?
    } else {
        Vec::new()
    };
    let errors = failed_jobs
        .into_iter()
        .map(|j| ExportPhotoError {
            photo_id: serde_json::from_value::<ExportPhotoPayload>(j.payload)
                .ok()
                .map(|p| p.photo_id),
            message: j.error.unwrap_or_else(|| "Lỗi không rõ".to_string()),
        })
        .collect();
    let dest_dir = serde_json::from_value::<ExportBatchMeta>(group.meta)
        .map(|m| m.dest_dir)
        .unwrap_or_default();
    let c = counts.counts;
    let outcome = |k: &str| counts.outcomes.get(k).copied().unwrap_or(0);
    Ok(ExportBatchReport {
        batch_id: group.id,
        dest_dir,
        created_at: group.created_at,
        total: counts.total(),
        completed: c.done + c.failed + c.cancelled,
        succeeded: outcome("written"),
        skipped: outcome("skipped"),
        failed: c.failed,
        cancelled: c.cancelled,
        running: c.running,
        queued: c.queued,
        paused: group.paused,
        finished: counts.finished(),
        errors,
    })
}

/// Báo cáo các lô xuất gần nhất của dự án, mới nhất trước.
///
/// # Errors
/// Lỗi catalog.
pub async fn list_export_batches(catalog: &Catalog, limit: i64) -> Result<Vec<ExportBatchReport>, String> {
    let groups = catalog
        .list_job_groups(GROUP_EXPORT, limit)
        .await
        .map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(groups.len());
    for g in groups {
        out.push(build_report(catalog, g).await?);
    }
    Ok(out)
}

/// Xoá các lô đã kết thúc khỏi lịch sử (không đụng file đã xuất). Trả số lô đã xoá.
///
/// # Errors
/// Lỗi catalog.
pub async fn clear_finished_batches(catalog: &Catalog) -> Result<usize, String> {
    let groups = catalog
        .list_job_groups(GROUP_EXPORT, 500)
        .await
        .map_err(|e| e.to_string())?;
    let mut removed = 0;
    for g in groups {
        let counts = catalog.job_group_counts(g.id).await.map_err(|e| e.to_string())?;
        if counts.finished() && catalog.delete_job_group(g.id).await.map_err(|e| e.to_string())? {
            removed += 1;
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::AiConfig;
    use crate::import::start_runner;
    use pa_catalog::{Flag, FlagSource, NewPhoto};
    use std::sync::Arc;

    /// Chép RAW của các ảnh AI đã chọn giữ: chỉ những ảnh đó có mặt ở đích, nguyên từng byte. Chép vào thư mục
    /// ảnh gốc bị từ chối dù chọn "Ghi đè", và ảnh gốc còn nguyên.
    #[tokio::test(flavor = "multi_thread")]
    async fn copies_picked_originals_but_never_into_the_source_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        let card = dir.path().join("Ảnh gốc");
        std::fs::create_dir_all(&card).expect("thư mục");
        let catalog = Catalog::create(&dir.path().join("Dự án"), "p").await.expect("dự án");
        let source = catalog.add_source(&card).await.expect("nguồn");
        let photos: Vec<NewPhoto> = (0..3)
            .map(|i| {
                let path = card.join(format!("IMG_{i}.ARW"));
                std::fs::write(&path, format!("raw {i}")).expect("ghi");
                NewPhoto {
                    source_path: path.to_string_lossy().into_owned(),
                    file_hash: format!("h{i}"),
                    width: 60,
                    height: 40,
                    orientation: 1,
                    ..NewPhoto::default()
                }
            })
            .collect();
        let ids = catalog.upsert_photos(source, &photos).await.expect("ảnh");
        catalog
            .set_flag(&[ids[0], ids[2]], Flag::Pick, FlagSource::Ai)
            .await
            .expect("cờ");
        let picked: Vec<PhotoId> = catalog
            .photos(&PhotoFilter {
                flag: Some(Flag::Pick),
                ..PhotoFilter::default()
            })
            .await
            .expect("ảnh giữ")
            .iter()
            .map(|p| p.id)
            .collect();

        let ai = Arc::new(AiService::new(AiConfig::default()));
        let runner = start_runner(catalog.clone(), ai).await.expect("hàng đợi");
        let profile = ExportProfile {
            format: ExportFormat::Original,
            conflict: ConflictPolicy::Overwrite,
            ..ExportProfile::default()
        };
        let out = card.join("Đã lọc");
        let dest = |p: &Path| p.to_string_lossy().into_owned();
        enqueue_export_batch(&runner, &catalog, picked.clone(), dest(&out), profile.clone(), false)
            .await
            .expect("xếp lô");
        runner.wait_idle().await.expect("chạy xong");

        let report = list_export_batches(&catalog, 1).await.expect("báo cáo").remove(0);
        assert_eq!((report.succeeded, report.failed, report.total), (2, 0, 2));
        let mut names: Vec<_> = std::fs::read_dir(&out)
            .expect("đích")
            .map(|e| e.expect("file").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["IMG_0.ARW", "IMG_2.ARW"]);
        assert_eq!(std::fs::read(out.join("IMG_2.ARW")).expect("đọc"), b"raw 2");

        // Mẫu tên có thể biến ảnh này thành tên của ảnh khác, nên cả thư mục bị từ chối.
        let refused = enqueue_export_batch(&runner, &catalog, picked, dest(&card), profile, false).await;
        assert!(refused.expect_err("phải từ chối").contains("ảnh gốc"));
        for i in 0..3 {
            let kept = std::fs::read(card.join(format!("IMG_{i}.ARW"))).expect("đọc");
            assert_eq!(kept, format!("raw {i}").into_bytes());
        }
    }

    /// Chia theo phần lễ: mỗi phần một thư mục con, kể cả ngay trong thư mục ảnh gốc; nhưng thư mục con đang chứa ảnh
    /// gốc thì bị từ chối.
    #[tokio::test(flavor = "multi_thread")]
    async fn splits_originals_into_ceremony_folders() {
        let dir = tempfile::tempdir().expect("tempdir");
        let catalog = Catalog::create(&dir.path().join("Dự án"), "p").await.expect("dự án");
        let card = dir.path().join("Ảnh gốc");
        let source = catalog.add_source(&card).await.expect("nguồn");
        // Hai thẻ nhớ có ảnh trùng tên.
        let photos: Vec<NewPhoto> = ["Thẻ 1/A.ARW", "Thẻ 2/A.ARW", "Thẻ 2/B.ARW"]
            .map(|name| {
                let path = card.join(name);
                std::fs::create_dir_all(path.parent().expect("cha")).expect("thư mục");
                std::fs::write(&path, name).expect("ghi");
                NewPhoto {
                    source_path: path.to_string_lossy().into_owned(),
                    file_hash: name.into(),
                    orientation: 1,
                    ..NewPhoto::default()
                }
            })
            .into();
        let ids = catalog.upsert_photos(source, &photos).await.expect("ảnh");
        let set = |ids, label| catalog.set_photo_ceremony(ids, Some(label));
        set(&ids[..1], "nha-gai-vu-quy").await.expect("đặt");
        set(&ids[1..2], "le-duong").await.expect("đặt");

        let ai = Arc::new(AiService::new(AiConfig::default()));
        let runner = start_runner(catalog.clone(), ai).await.expect("hàng đợi");
        let profile = ExportProfile {
            format: ExportFormat::Original,
            conflict: ConflictPolicy::Overwrite,
            ..ExportProfile::default()
        };
        let start = |dest: &Path| {
            let dest = dest.to_string_lossy().into_owned();
            enqueue_export_batch(&runner, &catalog, ids.clone(), dest, profile.clone(), true)
        };
        start(&card).await.expect("xếp lô");
        runner.wait_idle().await.expect("chạy xong");
        let report = list_export_batches(&catalog, 1).await.expect("báo cáo").remove(0);
        assert_eq!((report.succeeded, report.failed), (3, 0));
        for (out, original) in [
            ("Nhà gái - Vu quy/A.ARW", "Thẻ 1/A.ARW"),
            ("Lễ đường - Nhà thờ - Chùa/A.ARW", "Thẻ 2/A.ARW"),
            ("Chưa đặt phần lễ/B.ARW", "Thẻ 2/B.ARW"),
        ] {
            assert_eq!(std::fs::read_to_string(card.join(out)).expect(out), original);
        }

        // Ảnh gốc nằm sẵn trong thư mục trùng tên phần lễ.
        let taken = dir.path().join("Khác");
        let original = taken.join("Nhà gái - Vu quy").join("C.ARW");
        std::fs::create_dir_all(original.parent().expect("cha")).expect("thư mục");
        std::fs::write(&original, "C").expect("ghi");
        let photo = NewPhoto {
            source_path: original.to_string_lossy().into_owned(),
            file_hash: "C".into(),
            orientation: 1,
            ..NewPhoto::default()
        };
        catalog.upsert_photos(source, &[photo]).await.expect("ảnh");
        assert!(start(&taken).await.expect_err("phải từ chối").contains("ảnh gốc"));
    }

    /// Giờ chụp (`YYYY:MM:DD HH:MM:SS`) trong EXIF của file JPEG, đổi ra giây trong ngày.
    fn exif_second_of_day(path: &Path) -> i64 {
        let mut decoder = image::ImageReader::open(path)
            .expect("mở")
            .into_decoder()
            .expect("JPEG");
        let exif = image::ImageDecoder::exif_metadata(&mut decoder)
            .expect("đọc EXIF")
            .expect("có EXIF");
        // Chuỗi giờ cuối cùng là DateTimeDigitized (bằng DateTimeOriginal); chuỗi đầu là lúc xuất.
        let at = |w: &[u8]| w[4] == b':' && w[7] == b':' && w[10] == b' ' && w[13] == b':' && w[16] == b':';
        let when = exif.windows(19).rfind(|w| at(w)).expect("giờ chụp");
        let number = |i: usize| i64::from(when[i] - b'0') * 10 + i64::from(when[i + 1] - b'0');
        number(11) * 3600 + number(14) * 60 + number(17)
    }

    /// Máy đã chỉnh giờ thì ảnh xuất từ RAW ghi giờ đã chỉnh, không phải giờ trong file gốc.
    #[tokio::test(flavor = "multi_thread")]
    async fn exported_time_follows_the_camera_clock() {
        let Some(raw) = crate::body_serial::tests::sample() else {
            eprintln!("bỏ qua: không có RAW mẫu (đặt PA_RAW_SAMPLES)");
            return;
        };
        let dir = tempfile::tempdir().expect("tempdir");
        let catalog = Catalog::create(&dir.path().join("Dự án"), "p").await.expect("dự án");
        let source = catalog.add_source(dir.path()).await.expect("nguồn");
        let photo = NewPhoto {
            source_path: raw.to_string_lossy().into_owned(),
            file_hash: "h".into(),
            capture_time: Some(0),
            orientation: 1,
            ..NewPhoto::default()
        };
        let ids = catalog.upsert_photos(source, &[photo]).await.expect("ảnh");
        let runner = start_runner(catalog.clone(), Arc::new(AiService::new(AiConfig::default())))
            .await
            .expect("hàng đợi");
        let camera = catalog.cameras().await.expect("máy").remove(0).id;
        let mut seconds = Vec::new();
        for offset in [0, 330] {
            catalog
                .set_camera_clocks(&[(camera.clone(), offset)])
                .await
                .expect("chỉnh giờ");
            let out = dir.path().join(format!("xuất {offset}"));
            let profile = ExportProfile {
                max_long_edge: Some(256),
                ..ExportProfile::default()
            };
            enqueue_export_batch(
                &runner,
                &catalog,
                ids.clone(),
                out.to_string_lossy().into_owned(),
                profile,
                false,
            )
            .await
            .expect("xếp lô");
            runner.wait_idle().await.expect("chạy xong");
            let file = std::fs::read_dir(&out).expect("đích").next().expect("có file");
            seconds.push(exif_second_of_day(&file.expect("file").path()));
        }
        assert_eq!((seconds[1] - seconds[0]).rem_euclid(86_400), 330);
    }

    /// Xuất thử RAW thật qua hàng đợi, không chỉnh và có chỉnh từng vùng (Người, Nền, dải chuyển), để xem bằng mắt. Cần
    /// `pa-ai-worker` đã build: `PA_LOCAL_IN=<file RAW;file RAW> PA_LOCAL_OUT=<thư mục> PA_AI_MODELS=<thư mục> cargo test
    /// -p pa-desktop --release --lib local_report -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "cần PA_LOCAL_IN trỏ tới các file RAW"]
    async fn local_report() {
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("thiếu {name}"));
        let exe = std::env::current_exe().expect("exe");
        let worker = exe
            .ancestors()
            .map(|d| d.join(pa_ai::WORKER_EXE_NAME))
            .find(|p| p.is_file());
        let ai = AiService::new(AiConfig {
            worker_exe: Some(worker.expect("chưa build pa-ai-worker")),
            model_dirs: vec![std::path::PathBuf::from(var("PA_AI_MODELS"))],
            blocklist_path: None,
        });
        let dir = tempfile::tempdir().expect("tempdir");
        let catalog = Catalog::create(&dir.path().join("Dự án"), "p").await.expect("dự án");
        let source = catalog.add_source(dir.path()).await.expect("nguồn");
        let inputs = var("PA_LOCAL_IN");
        let photos: Vec<NewPhoto> = inputs
            .split(';')
            .enumerate()
            .map(|(i, raw)| NewPhoto {
                source_path: raw.to_owned(),
                file_hash: format!("h{i}"),
                orientation: 1,
                ..NewPhoto::default()
            })
            .collect();
        let ids = catalog.upsert_photos(source, &photos).await.expect("ảnh");
        let runner = start_runner(catalog.clone(), Arc::new(ai)).await.expect("hàng đợi");
        let edited = json!({ "local": [
            { "id": "a", "shape": { "kind": "person" }, "exposure": 0.7 },
            { "id": "b", "shape": { "kind": "person" }, "invert": true, "exposure": -1.0, "saturation": -80.0 },
            { "id": "c", "shape": { "kind": "linear", "from": [0.5, 0.0], "to": [0.5, 0.4] }, "warmth": -100.0 },
        ] });
        for (name, recipe) in [("gốc", json!({})), ("vùng", edited)] {
            let recipe: EditRecipe = serde_json::from_value(recipe).expect("recipe");
            let value = serde_json::to_value(&recipe).expect("json");
            for id in &ids {
                let saved = catalog.save_recipe(*id, 1, &recipe.engine_version, &value, "thử").await;
                saved.expect("lưu");
            }
            let out = Path::new(&var("PA_LOCAL_OUT")).join(name);
            let dest = out.to_string_lossy().into_owned();
            let profile = ExportProfile {
                max_long_edge: Some(1200),
                ..ExportProfile::default()
            };
            let clock = std::time::Instant::now();
            enqueue_export_batch(&runner, &catalog, ids.clone(), dest, profile, false)
                .await
                .expect("xếp lô");
            runner.wait_idle().await.expect("chạy xong");
            let report = list_export_batches(&catalog, 1).await.expect("báo cáo").remove(0);
            println!("{name}: {} ảnh, {} ms", report.succeeded, clock.elapsed().as_millis());
            assert_eq!(
                report.succeeded,
                photos.len() as i64,
                "{:?}",
                report.errors.first().map(|e| &e.message)
            );
        }
    }
}
