//! Hàng đợi xuất ảnh hàng loạt trên `pa-jobs`: mỗi lô là một **nhóm job** (`export`), mỗi ảnh
//! là một job con (`export.photo`) render bằng `pa-render`.
//!
//! - **Song song có giới hạn:** tối đa [`EXPORT_CONCURRENCY`] ảnh cùng lúc (mỗi ảnh đã tự song
//!   song hoá bên trong và chiếm ~1–2 GB RAM với RAW 45–60 MP).
//! - **Tên file lập trước:** khi xếp lô, [`pa_render::plan_output_paths`] chốt đường dẫn đích
//!   của từng ảnh; job chỉ ghi đúng đường dẫn đó (ghi nguyên tử `.tmp` → rename). Nhờ vậy các job
//!   song song không tranh tên, và chạy lại sau crash ghi đè đúng file của mình thay vì sinh `_1`.
//! - **Tạm dừng / chạy tiếp / huỷ / thử lại ảnh lỗi** theo từng lô; trạng thái lưu trong
//!   `catalog.db` nên mở lại app thì lô chạy tiếp từ ảnh còn dở.
//! - **Báo cáo** ([`ExportBatchReport`]) đọc thẳng từ DB: số ảnh theo trạng thái, lỗi từng ảnh.
//! - **LUT sáng tạo** (`lut_ref`, bước 10) tra trong kho LUT của dự án ([`crate::luts`]); ảnh
//!   tham chiếu LUT không có trong dự án bị báo lỗi, không xuất sai màu so với preview.
//! - **Xoá vật thể, bóp eo:** dùng đúng miếng vá của màn Chỉnh màu ([`crate::retouch`]); thiếu thì dựng ngay trong job, không
//!   dựng được thì báo lỗi chứ không xuất ảnh còn nguyên vật đó.
//! - **Làm mịn da:** dùng đúng bản đồ da của màn Chỉnh màu ([`crate::skin`]); ảnh chưa có thì dựng ngay trong job.
//!   Không dựng được (thiếu model, AI lỗi) thì ảnh đó báo lỗi, không lặng lẽ xuất bản chưa làm mịn.

use crate::ai::{self, AiService};
use crate::baseline;
use crate::develop::source_error;
use crate::luts::LutCache;
use crate::retouch::{self, Retouched};
use crate::skin;
use pa_catalog::{Catalog, DecodeSupport, JobGroup, JobGroupId, JobStatus, Photo, PhotoId};
use pa_color::{EditRecipe, Lut3D, NOMINAL_BASELINE_EV, RetouchOp, SkinMap};
use pa_jobs::{JobContext, JobError, JobRunner, NewJob, ResourceClass};
use pa_render::{
    ConflictPolicy, ExportProfile, PhotoLayers, PlannedOutput, plan_output_paths, render_jpeg_to_file,
    render_raw_to_file,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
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
///
/// # Errors
/// Không tạo được thư mục đích, ảnh không có trong catalog, mẫu tên không hợp lệ, lỗi catalog.
pub async fn enqueue_export_batch(
    runner: &JobRunner,
    catalog: &Catalog,
    photo_ids: Vec<PhotoId>,
    dest_dir: String,
    profile: ExportProfile,
) -> Result<JobGroupId, String> {
    let dest = PathBuf::from(&dest_dir);
    std::fs::create_dir_all(&dest).map_err(|e| format!("Không tạo được thư mục đích {dest_dir}: {e}"))?;

    let mut sources = Vec::with_capacity(photo_ids.len());
    for &id in &photo_ids {
        let photo = catalog.photo(id).await.map_err(|e| format!("Ảnh #{}: {e}", id.0))?;
        sources.push(PathBuf::from(photo.source_path));
    }
    // Lập kế hoạch có kiểm tra file tồn tại trên đĩa (hàng nghìn lần `exists`): chạy ngoài luồng async.
    let planned = {
        let profile = profile.clone();
        tokio::task::spawn_blocking(move || {
            let refs: Vec<(&Path, usize)> = sources.iter().enumerate().map(|(i, p)| (p.as_path(), i + 1)).collect();
            plan_output_paths(&dest, &refs, &profile)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?
    };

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
                ResourceClass::Cpu,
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

/// Handler job [`JOB_EXPORT_PHOTO`]: render một ảnh tới đường dẫn đã lập.
///
/// Ghi `result` = `{"outcome": "written" | "skipped", "path": …}`.
///
/// # Errors
/// [`JobError::fatal`] khi đọc catalog, tra LUT, dựng miếng vá, dựng bản đồ da hoặc render lỗi; [`JobError::Cancelled`] khi bị huỷ.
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
    let layers = PhotoLayers {
        skin: skin.as_ref(),
        patches: &retouched.patches,
    };
    ctx.check_cancelled()?;
    let rendered = match photo.decode_support {
        DecodeSupport::Full => render_raw_to_file(
            source_path,
            &recipe,
            baseline_ev,
            creative_lut,
            layers,
            &dest_path,
            &payload.profile,
        ),
        DecodeSupport::PreviewOnly => {
            let jpeg_path = photo.sidecar_jpeg_path.as_deref().map(Path::new).unwrap_or(source_path);
            render_jpeg_to_file(jpeg_path, &recipe, creative_lut, layers, &dest_path, &payload.profile)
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
