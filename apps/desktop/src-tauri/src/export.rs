//! Hàng đợi xuất ảnh hàng loạt (`JOB_EXPORT_BATCH`) chạy nền trên `pa-jobs` bằng `pa-render`.
//!
//! Mỗi lượt xuất đọc `EditRecipe` mới nhất của từng ảnh từ `pa-catalog`, xuất full-size
//! (ghi nguyên tử `.tmp` → rename), hỗ trợ tạm dừng / huỷ qua `pa-jobs` và cập nhật báo cáo
//! chi tiết (số thành công, bỏ qua, lỗi từng file) cho UI.
//!
//! LUT sáng tạo (`lut_ref`, bước 10) được tra trong kho LUT của dự án theo hash ([`crate::luts`]),
//! mỗi LUT chỉ đọc một lần cho cả lô. Ảnh có `lut_ref` mà LUT không tìm thấy được tính là lỗi,
//! không xuất thiếu LUT (sai màu so với preview).

use crate::luts::LutCache;
use pa_catalog::{Catalog, DecodeSupport, PhotoId};
use pa_color::{EditRecipe, Lut3D};
use pa_jobs::{JobContext, JobError, JobRunner, NewJob, ResourceClass};
use pa_render::{ExportProfile, render_jpeg_to_file, render_raw_to_file, resolve_output_path};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

/// Tên loại job xuất hàng loạt.
pub const JOB_EXPORT_BATCH: &str = "export_batch";

/// Payload của job [`JOB_EXPORT_BATCH`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportBatchPayload {
    /// Danh sách id ảnh cần xuất.
    pub photo_ids: Vec<PhotoId>,
    /// Thư mục đích lưu file xuất.
    pub dest_dir: String,
    /// Cấu hình xuất (định dạng, chất lượng, cạnh dài, mẫu tên, trùng tên).
    pub profile: ExportProfile,
}

/// Báo cáo tiến độ và kết quả của lượt xuất gần nhất.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportBatchReport {
    /// Định danh job trong `pa-jobs`.
    pub job_id: i64,
    /// Thư mục đích.
    pub dest_dir: String,
    /// Tổng số ảnh trong lô.
    pub total: usize,
    /// Số ảnh đã xử lý xong (thành công + bỏ qua + lỗi).
    pub completed: usize,
    /// Số ảnh xuất thành công.
    pub succeeded: usize,
    /// Số ảnh bỏ qua (do chính sách `Skip`).
    pub skipped: usize,
    /// Số ảnh gặp lỗi.
    pub failed: usize,
    /// Danh sách thông điệp lỗi (tối đa 50 dòng đầu).
    pub errors: Vec<String>,
    /// `true` khi lô xuất đã kết thúc.
    pub finished: bool,
}

/// Kho lưu báo cáo lượt xuất gần nhất dùng chung giữa worker và lệnh IPC.
pub type SharedExportReport = Arc<RwLock<Option<ExportBatchReport>>>;

/// Xếp một lô xuất hàng loạt vào `pa-jobs` (lớp `Cpu`).
pub async fn enqueue_export_batch(
    runner: &JobRunner,
    photo_ids: Vec<PhotoId>,
    dest_dir: String,
    profile: ExportProfile,
) -> pa_jobs::Result<pa_jobs::Enqueued> {
    let payload = ExportBatchPayload {
        photo_ids,
        dest_dir,
        profile,
    };
    let job = NewJob::new(
        JOB_EXPORT_BATCH,
        ResourceClass::Cpu,
        serde_json::to_value(&payload).unwrap_or_default(),
    )
    .with_priority(5);
    runner.enqueue(&job).await
}

/// Handler thực thi job [`JOB_EXPORT_BATCH`].
pub fn run_export_batch(
    catalog: &Catalog,
    shared_report: &SharedExportReport,
    ctx: &JobContext,
) -> Result<(), JobError> {
    let payload: ExportBatchPayload = ctx.payload()?;
    let dest_dir = PathBuf::from(&payload.dest_dir);
    std::fs::create_dir_all(&dest_dir).map_err(|e| JobError::fatal(format!("Không tạo được thư mục đích: {e}")))?;

    let total = payload.photo_ids.len();
    let mut report = ExportBatchReport {
        job_id: ctx.job().id.0,
        dest_dir: payload.dest_dir.clone(),
        total,
        completed: 0,
        succeeded: 0,
        skipped: 0,
        failed: 0,
        errors: Vec::new(),
        finished: false,
    };
    if let Ok(mut guard) = shared_report.write() {
        *guard = Some(report.clone());
    }

    if total == 0 {
        report.finished = true;
        if let Ok(mut guard) = shared_report.write() {
            *guard = Some(report);
        }
        ctx.progress(1.0);
        return Ok(());
    }

    let project_root = catalog.paths().root.clone();
    let mut luts = LutCache::default();
    ctx.progress(0.0);
    for (idx, &photo_id) in payload.photo_ids.iter().enumerate() {
        ctx.check_cancelled()?;

        let res = export_one_photo(
            catalog,
            ctx,
            photo_id,
            idx + 1,
            &dest_dir,
            &payload.profile,
            (&project_root, &mut luts),
        );
        match res {
            Ok(ExportOneOutcome::Written) => report.succeeded += 1,
            Ok(ExportOneOutcome::Skipped) => report.skipped += 1,
            Err(msg) => {
                report.failed += 1;
                if report.errors.len() < 50 {
                    report.errors.push(msg);
                }
            }
        }
        report.completed = idx + 1;
        if let Ok(mut guard) = shared_report.write() {
            *guard = Some(report.clone());
        }
        ctx.progress(report.completed as f64 / total as f64);
    }

    report.finished = true;
    if let Ok(mut guard) = shared_report.write() {
        *guard = Some(report);
    }
    Ok(())
}

enum ExportOneOutcome {
    Written,
    Skipped,
}

fn export_one_photo(
    catalog: &Catalog,
    ctx: &JobContext,
    photo_id: PhotoId,
    seq: usize,
    dest_dir: &Path,
    profile: &ExportProfile,
    (project_root, luts): (&Path, &mut LutCache),
) -> Result<ExportOneOutcome, String> {
    let photo = ctx
        .block_on(catalog.photo(photo_id))
        .map_err(|e| format!("Ảnh #{}: {e}", photo_id.0))?;
    let recipe = match ctx
        .block_on(catalog.recipe(photo_id))
        .map_err(|e| format!("Ảnh #{}: {e}", photo_id.0))?
    {
        Some(stored) => serde_json::from_value::<EditRecipe>(stored.recipe).unwrap_or_default(),
        None => EditRecipe::default(),
    };

    // Tra LUT trước khi đụng tới file đích: thiếu LUT thì báo lỗi, không ghi gì.
    let creative_lut = match &recipe.lut_ref {
        Some(lref) => Some(
            luts.get(project_root, &lref.hash)
                .map_err(|e| format!("{}: LUT \"{}\": {e}", photo.source_path, lref.name))?,
        ),
        None => None,
    };
    let creative_lut: Option<&Lut3D> = creative_lut.as_deref();

    let source_path = Path::new(&photo.source_path);
    let Some(dest_path) =
        resolve_output_path(dest_dir, source_path, seq, profile).map_err(|e| format!("{}: {e}", photo.source_path))?
    else {
        return Ok(ExportOneOutcome::Skipped);
    };

    match photo.decode_support {
        DecodeSupport::Full => {
            render_raw_to_file(source_path, &recipe, creative_lut, &dest_path, profile)
                .map_err(|e| format!("{}: {e}", photo.source_path))?;
        }
        DecodeSupport::PreviewOnly => {
            let jpeg_path = photo.sidecar_jpeg_path.as_deref().map(Path::new).unwrap_or(source_path);
            render_jpeg_to_file(jpeg_path, &recipe, creative_lut, &dest_path, profile)
                .map_err(|e| format!("{}: {e}", photo.source_path))?;
        }
    }

    Ok(ExportOneOutcome::Written)
}
