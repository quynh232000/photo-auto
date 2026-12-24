//! Phân tích AI cho culling trong app desktop (Phase 3; ADR-02; 05 §4.1).
//!
//! - [`AiService`]: giữ một [`Analyzer`] cho cả phiên app (worker + model nạp một lần, dùng chung
//!   giữa các dự án). Khởi động lười ở job phân tích đầu tiên; lỗi khởi động được giữ lại để UI
//!   hiển thị, tới khi người dùng bấm "Khởi động lại AI".
//! - Danh sách adapter GPU bị chặn (worker từng sập trên đó) lưu ở file JSON trong thư mục cấu
//!   hình app, nạp lại ở lần khởi động sau để không thử lại GPU đã làm sập driver.
//! - Job [`JOB_ANALYZE_PHOTO`]: đọc preview 2048 px của ảnh, phân tích, ghi 3 kết quả vào bảng
//!   `analysis` của catalog (`faces`, `embedding`, `quality`).
//!
//! Job chạy ở lớp `cpu` với tối đa [`ANALYZE_CONCURRENCY`] job cùng lúc thay vì lớp `gpu` (1
//! slot): supervisor đã xếp các yêu cầu suy luận tuần tự, nên 2 job song song cho phần giải mã +
//! tiền xử lý của ảnh sau chồng lên suy luận của ảnh trước (9 → 16 ảnh/s trên máy dev).

use crate::job_groups;
use pa_ai::{
    AiError, AnalyzeError, Analyzer, ExecutionProvider, Face, GlobalQuality, IMAGE_EMBEDDING, Prepared, Supervisor,
    SupervisorConfig, Tensor, default_worker_path, embedding_input, prepare, to_f16_bytes,
};
use pa_catalog::{AnalysisKey, Catalog, NewAnalysis, NewJob, PhotoFilter, PhotoId, ResourceClass, StoredAnalysis};
use pa_jobs::{JobContext, JobError, JobRunner};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};

/// Loại job phân tích một ảnh.
pub const JOB_ANALYZE_PHOTO: &str = "analyze_photo";
/// Loại nhóm job "phân tích cả dự án".
pub const GROUP_ANALYZE: &str = "analyze";
/// Số job phân tích chạy cùng lúc (xem đầu file).
pub const ANALYZE_CONCURRENCY: usize = 2;
/// Ưu tiên job phân tích: sau nhập (10), trước xuất (5) (05 §9).
const ANALYZE_PRIORITY: i64 = 7;

/// `kind` kết quả mặt.
pub const KIND_FACES: &str = "faces";
/// `kind` kết quả embedding ảnh.
pub const KIND_EMBEDDING: &str = "embedding";
/// `kind` kết quả chỉ số chất lượng.
pub const KIND_QUALITY: &str = "quality";
/// `model_ref` của chỉ số chất lượng (thuật toán trong `pa-ai::quality`, không có model). Tăng
/// version khi đổi cách đo.
pub const QUALITY_REF: &str = "pa-quality@1";
/// Tên file danh sách adapter bị chặn trong thư mục cấu hình app.
const BLOCKLIST_FILE: &str = "ai-blocked-adapters.json";

/// Các cặp `(kind, model_ref)` một ảnh cần có để coi là đã phân tích xong.
pub fn required_keys() -> Vec<(String, String)> {
    vec![
        (KIND_FACES.to_string(), Analyzer::faces_model_ref()),
        (KIND_EMBEDDING.to_string(), IMAGE_EMBEDDING.model_ref()),
        (KIND_QUALITY.to_string(), QUALITY_REF.to_string()),
    ]
}

/// Cấu hình đường dẫn của [`AiService`].
#[derive(Debug, Clone, Default)]
pub struct AiConfig {
    /// Đường dẫn `pa-ai-worker`; `None` = cạnh exe của app.
    pub worker_exe: Option<PathBuf>,
    /// Thư mục tìm model, theo thứ tự ưu tiên.
    pub model_dirs: Vec<PathBuf>,
    /// File JSON lưu adapter bị chặn; `None` = không lưu.
    pub blocklist_path: Option<PathBuf>,
}

impl AiConfig {
    /// Cấu hình mặc định của app: model ở `PA_AI_MODELS` (nếu đặt), `<resources>/models`,
    /// `<thư mục exe>/models`; danh sách chặn ở `<config_dir>/ai-blocked-adapters.json`.
    pub fn for_app(resource_dir: Option<PathBuf>, config_dir: Option<PathBuf>) -> Self {
        let mut model_dirs = Vec::new();
        if let Some(d) = std::env::var_os("PA_AI_MODELS") {
            model_dirs.push(PathBuf::from(d));
        }
        if let Some(r) = resource_dir {
            model_dirs.push(r.join("models"));
        }
        if let Some(exe_dir) = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(Path::to_path_buf))
        {
            model_dirs.push(exe_dir.join("models"));
        }
        Self {
            worker_exe: None,
            model_dirs,
            blocklist_path: config_dir.map(|d| d.join(BLOCKLIST_FILE)),
        }
    }
}

/// Trạng thái khởi động của AI.
enum AiState {
    /// Chưa dùng tới.
    Idle,
    /// Worker + model đã sẵn sàng.
    Ready(Arc<Analyzer>),
    /// Khởi động lỗi; giữ lỗi tới khi [`AiService::restart`].
    Failed(String),
}

/// Dịch vụ AI dùng chung trong app (Tauri `State<Arc<AiService>>`).
pub struct AiService {
    config: AiConfig,
    state: Mutex<AiState>,
    /// Danh sách chặn đã ghi ra file lần gần nhất (để chỉ ghi khi đổi).
    saved_blocklist: Mutex<Vec<String>>,
}

impl AiService {
    /// Tạo dịch vụ, chưa sinh worker.
    pub fn new(config: AiConfig) -> Self {
        let saved = config.blocklist_path.as_deref().map(read_blocklist).unwrap_or_default();
        Self {
            config,
            state: Mutex::new(AiState::Idle),
            saved_blocklist: Mutex::new(saved),
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, AiState> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Lấy [`Analyzer`], khởi động lần đầu nếu cần (**chặn**: sinh worker, băm + nạp model, vài
    /// giây). Các luồng gọi cùng lúc chờ chung một lần khởi động.
    ///
    /// # Errors
    /// Chuỗi lỗi khởi động (thiếu worker, thiếu/sai model…), giữ nguyên cho các lần gọi sau.
    pub fn analyzer(&self) -> Result<Arc<Analyzer>, String> {
        let mut st = self.lock_state();
        match &*st {
            AiState::Ready(a) => return Ok(a.clone()),
            AiState::Failed(e) => return Err(e.clone()),
            AiState::Idle => {}
        }
        match self.start() {
            Ok(a) => {
                let a = Arc::new(a);
                *st = AiState::Ready(a.clone());
                Ok(a)
            }
            Err(e) => {
                tracing::warn!("khởi động AI lỗi: {e}");
                *st = AiState::Failed(e.clone());
                Err(e)
            }
        }
    }

    /// Sinh supervisor + nạp model culling.
    fn start(&self) -> Result<Analyzer, String> {
        let worker = match &self.config.worker_exe {
            Some(p) => p.clone(),
            None => default_worker_path().map_err(|e| format!("Không xác định được thư mục app: {e}"))?,
        };
        let mut cfg = SupervisorConfig::new(worker);
        cfg.blocked_adapters = self.saved_blocklist.lock().map(|b| b.clone()).unwrap_or_default();
        let sup = Supervisor::start(cfg).map_err(|e| e.to_string())?;
        let analyzer = Analyzer::start(sup, &self.config.model_dirs).map_err(|e| e.to_string())?;
        for m in analyzer.models() {
            tracing::info!(
                "AI: {} trên {} ({:.0} ms, hạ cấp: {:?})",
                m.model,
                m.ep,
                m.open_ms,
                m.fallback_reason
            );
        }
        Ok(analyzer)
    }

    /// Bỏ worker hiện tại và lỗi đã giữ; lần gọi [`Self::analyzer`] sau khởi động lại từ đầu.
    /// Worker cũ tắt khi job cuối cùng đang dùng nó xong. **Chặn** nếu AI đang khởi động dở.
    pub fn restart(&self) {
        let old = std::mem::replace(&mut *self.lock_state(), AiState::Idle);
        // Đóng worker ngoài khoá: có thể phải chờ tiến trình con thoát.
        drop(old);
    }

    /// Xoá danh sách adapter bị chặn (cả file), để lần khởi động sau thử lại GPU đó. Gọi trước
    /// [`Self::restart`].
    pub fn clear_blocklist(&self) {
        let Ok(mut saved) = self.saved_blocklist.lock() else {
            return;
        };
        saved.clear();
        if let Some(path) = &self.config.blocklist_path
            && path.exists()
            && let Err(e) = write_blocklist(path, &[])
        {
            tracing::warn!("không ghi được {}: {e}", path.display());
        }
    }

    /// Nếu lần khởi động trước lỗi thì cho phép thử lại (người dùng vừa bấm phân tích, có thể đã
    /// bổ sung model). Không làm gì khi AI đang chạy hoặc đang khởi động.
    pub fn allow_retry(&self) {
        if let Ok(mut st) = self.state.try_lock()
            && matches!(&*st, AiState::Failed(_))
        {
            *st = AiState::Idle;
        }
    }

    /// Ghi danh sách adapter bị chặn ra file nếu khác lần ghi trước (gọi sau mỗi lần phân tích).
    pub fn persist_blocklist(&self, analyzer: &Analyzer) {
        let Some(path) = &self.config.blocklist_path else {
            return;
        };
        let current = analyzer.supervisor().blocked_adapters();
        let Ok(mut saved) = self.saved_blocklist.lock() else {
            return;
        };
        if *saved == current {
            return;
        }
        match write_blocklist(path, &current) {
            Ok(()) => *saved = current,
            Err(e) => tracing::warn!("không ghi được {}: {e}", path.display()),
        }
    }

    /// Ảnh chụp trạng thái cho UI (không khởi động AI). Không chờ khi AI đang khởi động (trả
    /// `starting`), nhưng có thể chờ một lượt suy luận đang chạy: gọi ngoài luồng giao diện.
    pub fn status(&self) -> AiStatus {
        let blocked = self.saved_blocklist.lock().map(|b| b.clone()).unwrap_or_default();
        let mut s = AiStatus {
            state: "idle",
            error: None,
            current_ep: None,
            plan: Vec::new(),
            adapters: Vec::new(),
            models: Vec::new(),
            crashes: Vec::new(),
            blocked_adapters: blocked,
            model_dirs: self.config.model_dirs.iter().map(|d| d.display().to_string()).collect(),
        };
        let analyzer = match self.state.try_lock() {
            Err(TryLockError::WouldBlock) => {
                s.state = "starting";
                return s;
            }
            Err(TryLockError::Poisoned(e)) => snapshot(&e.into_inner()),
            Ok(st) => snapshot(&st),
        };
        match &analyzer {
            AiState::Idle => {}
            AiState::Failed(e) => {
                s.state = "failed";
                s.error = Some(e.clone());
            }
            AiState::Ready(a) => {
                let sup = a.supervisor();
                s.state = "ready";
                s.current_ep = Some(sup.current_ep().to_string());
                s.plan = sup.plan().iter().map(ToString::to_string).collect();
                s.blocked_adapters = sup.blocked_adapters();
                s.adapters = sup
                    .adapters()
                    .into_iter()
                    .map(|ad| AdapterStatus {
                        blocked: s.blocked_adapters.contains(&ad.key()),
                        used: sup
                            .plan()
                            .contains(&ExecutionProvider::DirectMl { device_id: ad.index }),
                        name: ad.name,
                        vram_mb: ad.dedicated_vram >> 20,
                    })
                    .collect();
                s.models = a
                    .models()
                    .iter()
                    .map(|m| ModelStatus {
                        model: m.model.clone(),
                        // Model hạ về CPU lúc nạp thì ở lại CPU; model khác theo EP hiện tại (có
                        // thể đã đổi sau khi worker sập).
                        ep: if m.fallback_reason.is_some() {
                            m.ep
                        } else {
                            sup.current_ep()
                        }
                        .to_string(),
                        fallback_reason: m.fallback_reason.clone(),
                        open_ms: m.open_ms,
                    })
                    .collect();
                s.crashes = sup
                    .crashes()
                    .into_iter()
                    .map(|c| CrashStatus {
                        ep: c.ep.to_string(),
                        reason: c.reason,
                    })
                    .collect();
            }
        }
        s
    }
}

/// Bản sao nhẹ của trạng thái, để không giữ khoá trong lúc hỏi supervisor.
fn snapshot(st: &AiState) -> AiState {
    match st {
        AiState::Idle => AiState::Idle,
        AiState::Ready(a) => AiState::Ready(a.clone()),
        AiState::Failed(e) => AiState::Failed(e.clone()),
    }
}

/// Đọc danh sách chặn; file thiếu hoặc hỏng = rỗng.
fn read_blocklist(path: &Path) -> Vec<String> {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Ghi danh sách chặn (nguyên tử: `.tmp` rồi đổi tên).
fn write_blocklist(path: &Path, list: &[String]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(list).unwrap_or_default())?;
    std::fs::rename(&tmp, path)
}

/// Trạng thái AI gửi lên UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStatus {
    /// `idle` (chưa dùng) | `starting` | `ready` | `failed`.
    pub state: &'static str,
    /// Lỗi khởi động (khi `failed`).
    pub error: Option<String>,
    /// EP đang chạy (`DirectML #1`, `CPU`…).
    pub current_ep: Option<String>,
    /// Kế hoạch EP theo thứ tự thử.
    pub plan: Vec<String>,
    /// GPU worker thấy được.
    pub adapters: Vec<AdapterStatus>,
    /// Model đã nạp.
    pub models: Vec<ModelStatus>,
    /// Các lần worker sập trong phiên.
    pub crashes: Vec<CrashStatus>,
    /// Khoá adapter bị chặn (`vendor:device:tên`).
    pub blocked_adapters: Vec<String>,
    /// Thư mục tìm model.
    pub model_dirs: Vec<String>,
}

/// Một GPU trong [`AiStatus`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterStatus {
    /// Tên GPU.
    pub name: String,
    /// VRAM riêng (MiB).
    pub vram_mb: u64,
    /// Có trong kế hoạch EP không (GPU tích hợp bị bỏ qua).
    pub used: bool,
    /// Bị chặn vì worker từng sập trên GPU này.
    pub blocked: bool,
}

/// Một model trong [`AiStatus`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    /// Tên model.
    pub model: String,
    /// EP model đang chạy.
    pub ep: String,
    /// Lý do hạ về CPU, nếu có.
    pub fallback_reason: Option<String>,
    /// Thời gian mở session (ms).
    pub open_ms: f64,
}

/// Một lần sập trong [`AiStatus`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashStatus {
    /// EP lúc sập.
    pub ep: String,
    /// Mã thoát + dòng cuối stderr.
    pub reason: String,
}

/// Payload job [`JOB_ANALYZE_PHOTO`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzePhotoPayload {
    /// Ảnh cần phân tích.
    pub photo_id: PhotoId,
}

/// Kết quả lệnh "phân tích dự án".
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisStarted {
    /// Số ảnh còn thiếu kết quả, kể cả ảnh đã chờ sẵn (0 = mọi ảnh đã phân tích).
    pub queued: usize,
}

/// Xếp hàng phân tích mọi ảnh còn thiếu kết quả (theo [`required_keys`]).
///
/// Idempotent: ảnh đang chờ/đang chạy không bị thêm lại (khoá gồm
/// id ảnh, băm file và `model_ref` của mọi kết quả, nên đổi model thì phân tích lại).
///
/// # Errors
/// Lỗi catalog hoặc hàng đợi, dạng chuỗi cho UI.
pub async fn enqueue_missing(catalog: &Catalog, runner: &JobRunner) -> Result<AnalysisStarted, String> {
    let keys = required_keys();
    let key_refs: Vec<AnalysisKey<'_>> = keys.iter().map(|(k, m)| (k.as_str(), m.as_str())).collect();
    let missing = catalog
        .photos_missing_analysis(&key_refs, &PhotoFilter::default())
        .await
        .map_err(|e| e.to_string())?;
    if missing.is_empty() {
        return Ok(AnalysisStarted { queued: 0 });
    }
    let models = keys.iter().map(|(_, m)| m.as_str()).collect::<Vec<_>>().join("+");
    let jobs: Vec<NewJob> = missing
        .iter()
        .map(|(id, hash)| {
            NewJob::new(
                JOB_ANALYZE_PHOTO,
                ResourceClass::Cpu,
                serde_json::to_value(AnalyzePhotoPayload { photo_id: *id }).unwrap_or_default(),
            )
            .with_priority(ANALYZE_PRIORITY)
            .with_idempotency_key(format!("analyze:{}:{hash}:{models}", id.0))
        })
        .collect();
    runner
        .enqueue_group(GROUP_ANALYZE, &json!({ "photos": jobs.len() }), &jobs)
        .await
        .map_err(|e| e.to_string())?;
    Ok(AnalysisStarted { queued: jobs.len() })
}

/// Tiến độ phân tích của dự án.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisProgress {
    /// Số ảnh đã đủ kết quả.
    pub analyzed: i64,
    /// Số ảnh đã có mặt và độ nét, chỉ thiếu embedding của model hiện tại (phân tích trước khi app
    /// đổi model). Cập nhật nhanh hơn phân tích từ đầu nhiều.
    pub outdated: i64,
    /// Tổng số ảnh.
    pub total: i64,
    /// Số ảnh đang chờ hoặc đang phân tích.
    pub pending: i64,
    /// Số ảnh phân tích lỗi.
    pub failed: i64,
    /// Một lỗi gần nhất (khi `failed > 0`).
    pub error: Option<String>,
}

/// Đọc tiến độ phân tích.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn progress(catalog: &Catalog) -> Result<AnalysisProgress, String> {
    let keys = required_keys();
    let key_refs: Vec<AnalysisKey<'_>> = keys.iter().map(|(k, m)| (k.as_str(), m.as_str())).collect();
    let (analyzed, total) = catalog
        .analysis_progress(&key_refs, &PhotoFilter::default())
        .await
        .map_err(|e| e.to_string())?;
    let base: Vec<AnalysisKey<'_>> = key_refs.iter().copied().filter(|(k, _)| *k != KIND_EMBEDDING).collect();
    let (with_base, _) = catalog
        .analysis_progress(&base, &PhotoFilter::default())
        .await
        .map_err(|e| e.to_string())?;
    let jobs = job_groups::state(catalog, GROUP_ANALYZE).await?;
    Ok(AnalysisProgress {
        analyzed,
        outdated: (with_base - analyzed).max(0),
        total,
        pending: jobs.pending,
        failed: jobs.failed,
        error: jobs.error,
    })
}

/// Huỷ mọi lượt phân tích đang chờ; ảnh đang chạy dừng ở lần kiểm tra kế tiếp. Kết quả đã ghi
/// được giữ, bấm phân tích lại thì làm tiếp phần còn thiếu.
///
/// # Errors
/// Lỗi catalog hoặc hàng đợi, dạng chuỗi.
pub async fn cancel_all(catalog: &Catalog, runner: &JobRunner) -> Result<(), String> {
    job_groups::cancel(catalog, runner, GROUP_ANALYZE).await
}

/// Kết quả phân tích một ảnh gửi lên UI (mặt + chỉ số; không gửi embedding).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoAnalysisView {
    /// Mặt (toạ độ chuẩn hoá 0..1 theo ảnh đã xoay đúng chiều).
    pub faces: Option<Vec<Face>>,
    /// Chỉ số chất lượng toàn ảnh.
    pub quality: Option<GlobalQuality>,
}

/// Đọc kết quả phân tích còn hợp lệ của một ảnh.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn photo_analysis(catalog: &Catalog, photo_id: PhotoId) -> Result<PhotoAnalysisView, String> {
    let photo = catalog.photo(photo_id).await.map_err(|e| e.to_string())?;
    let rows = catalog.analyses(photo_id).await.map_err(|e| e.to_string())?;
    let mut view = PhotoAnalysisView::default();
    for r in rows.into_iter().filter(|r| r.input_hash == photo.file_hash) {
        if r.kind == KIND_FACES && r.model_ref == Analyzer::faces_model_ref() {
            view.faces = r
                .payload
                .get("faces")
                .and_then(|f| serde_json::from_value(f.clone()).ok());
        } else if r.kind == KIND_QUALITY && r.model_ref == QUALITY_REF {
            view.quality = serde_json::from_value(r.payload).ok();
        }
    }
    Ok(view)
}

/// Handler job [`JOB_ANALYZE_PHOTO`]: preview → phân tích → ghi 3 kết quả. Ảnh đã có mặt và độ nét còn hợp lệ
/// thì chỉ tính và ghi embedding (app vừa đổi model embedding).
///
/// Ghi `result` = thời gian từng phần + số mặt.
///
/// # Errors
/// - [`JobError::fatal`]: ảnh không có preview, AI không khởi động được, đầu ra model sai.
/// - [`JobError::retryable`]: worker sập cả trên CPU hoặc quá hạn (thử lại sau với worker mới).
pub fn run_analyze_photo(catalog: &Catalog, ai: &AiService, ctx: &JobContext) -> Result<(), JobError> {
    let payload: AnalyzePhotoPayload = ctx.payload()?;
    let id = payload.photo_id;
    let photo = ctx
        .block_on(catalog.photo(id))
        .map_err(|e| JobError::fatal(format!("Ảnh #{}: {e}", id.0)))?;
    let preview = catalog.paths().previews.join(format!("{}.jpg", photo.file_hash));
    let img = image::open(&preview)
        .map_err(|e| {
            JobError::fatal(format!(
                "Ảnh #{}: chưa đọc được preview {}: {e}",
                id.0,
                preview.display()
            ))
        })?
        .into_rgb8();
    let rows = ctx
        .block_on(catalog.analyses(id))
        .map_err(|e| JobError::fatal(format!("Ảnh #{}: {e}", id.0)))?;
    let embedding_only = has_base_results(&rows, &photo.file_hash);
    ctx.check_cancelled()?;
    let input = if embedding_only {
        Input::Embedding(embedding_input(&img))
    } else {
        Input::Full(Box::new(prepare(&img)))
    };
    ctx.progress(0.3);

    let analyzer = ai
        .analyzer()
        .map_err(|e| JobError::fatal(format!("AI chưa sẵn sàng: {e}")))?;
    ctx.check_cancelled()?;
    let result = match input {
        Input::Embedding(t) => analyzer.embed(t).map(|e| (e, None)),
        Input::Full(p) => analyzer
            .analyze(*p)
            .map(|a| (a.embedding, Some((a.faces, a.quality, a.timings)))),
    };
    ai.persist_blocklist(&analyzer);
    let (embedding, base) = result.map_err(|e| match e {
        AnalyzeError::Ai(AiError::Crashed { .. }) => JobError::retryable(e),
        other => JobError::fatal(other),
    })?;
    ctx.progress(0.9);

    let hash = photo.file_hash.clone();
    let item = |kind: &str, model_ref: String, payload: serde_json::Value, data: Option<Vec<u8>>| NewAnalysis {
        photo_id: id,
        kind: kind.to_string(),
        model_ref,
        input_hash: hash.clone(),
        payload,
        data,
    };
    let mut items = vec![item(
        KIND_EMBEDDING,
        IMAGE_EMBEDDING.model_ref(),
        json!({ "dim": embedding.len(), "encoding": "f16le" }),
        Some(to_f16_bytes(&embedding)),
    )];
    let mut summary = json!({ "ep": analyzer.supervisor().current_ep().to_string() });
    if let Some((faces, quality, timings)) = base {
        items.push(item(
            KIND_FACES,
            Analyzer::faces_model_ref(),
            json!({ "count": faces.len(), "faces": faces }),
            None,
        ));
        items.push(item(
            KIND_QUALITY,
            QUALITY_REF.to_string(),
            serde_json::to_value(&quality).unwrap_or_default(),
            None,
        ));
        summary["faces"] = json!(faces.len());
        summary["timings"] = json!(timings);
    }
    ctx.block_on(catalog.save_analyses(&items))
        .map_err(|e| JobError::fatal(format!("Ảnh #{}: ghi kết quả: {e}", id.0)))?;
    ctx.set_result(summary);
    Ok(())
}

/// Đầu vào đã tiền xử lý của một job phân tích.
enum Input {
    /// Phân tích trọn ảnh.
    Full(Box<Prepared>),
    /// Chỉ tính embedding.
    Embedding(Tensor),
}

/// Ảnh có băm `hash` đã có kết quả mặt và độ nét của phiên bản hiện tại chưa.
fn has_base_results(rows: &[StoredAnalysis], hash: &str) -> bool {
    required_keys()
        .iter()
        .filter(|(k, _)| k != KIND_EMBEDDING)
        .all(|(k, m)| {
            rows.iter()
                .any(|r| r.kind == *k && r.model_ref == *m && r.input_hash == hash)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocklist_roundtrip_and_bad_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cấu hình").join(BLOCKLIST_FILE);
        assert!(read_blocklist(&path).is_empty());
        write_blocklist(&path, &["8086:9bc4:Intel(R) UHD Graphics".to_string()]).unwrap();
        assert_eq!(read_blocklist(&path), ["8086:9bc4:Intel(R) UHD Graphics"]);
        std::fs::write(&path, b"{hong").unwrap();
        assert!(read_blocklist(&path).is_empty());
    }

    #[test]
    fn missing_worker_fails_once_and_restart_clears() {
        let svc = AiService::new(AiConfig {
            worker_exe: Some(PathBuf::from("D:/không có/pa-ai-worker.exe")),
            model_dirs: Vec::new(),
            blocklist_path: None,
        });
        assert_eq!(svc.status().state, "idle");
        let e = svc.analyzer().err().unwrap();
        assert_eq!(svc.analyzer().err().unwrap(), e, "lỗi được giữ, không sinh lại worker");
        assert_eq!(svc.status().state, "failed");
        svc.allow_retry();
        assert_eq!(svc.status().state, "idle");
        assert!(svc.analyzer().is_err());
        svc.restart();
        assert_eq!(svc.status().state, "idle");
        // Đang khởi động (khoá bị giữ): trả ngay thay vì chờ.
        let _held = svc.lock_state();
        assert_eq!(svc.status().state, "starting");
    }

    #[test]
    fn clear_blocklist_empties_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(BLOCKLIST_FILE);
        write_blocklist(&path, &["gpu".to_string()]).unwrap();
        let svc = AiService::new(AiConfig {
            blocklist_path: Some(path.clone()),
            ..AiConfig::default()
        });
        assert_eq!(svc.status().blocked_adapters, ["gpu"]);
        svc.clear_blocklist();
        assert!(svc.status().blocked_adapters.is_empty());
        assert!(read_blocklist(&path).is_empty());
    }

    #[tokio::test]
    async fn old_embedding_marks_photo_outdated_not_unanalyzed() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::create(&tmp.path().join("Dự án"), "p").await.unwrap();
        let src = cat.add_source(Path::new("E:/Ảnh")).await.unwrap();
        let photo = pa_catalog::NewPhoto {
            source_path: "E:/Ảnh/1.ARW".into(),
            file_hash: "h".into(),
            width: 6000,
            height: 4000,
            orientation: 1,
            ..Default::default()
        };
        let id = cat.upsert_photos(src, &[photo]).await.unwrap()[0];
        let item = |kind: &str, model_ref: String| NewAnalysis {
            photo_id: id,
            kind: kind.into(),
            model_ref,
            input_hash: "h".into(),
            payload: json!({}),
            data: None,
        };
        cat.save_analyses(&[item(KIND_EMBEDDING, "clip-vit-b32@xenova-1".into())])
            .await
            .unwrap();
        let p = progress(&cat).await.unwrap();
        assert_eq!((p.analyzed, p.outdated), (0, 0));
        assert!(!has_base_results(&cat.analyses(id).await.unwrap(), "h"));

        cat.save_analyses(&[
            item(KIND_FACES, Analyzer::faces_model_ref()),
            item(KIND_QUALITY, QUALITY_REF.into()),
        ])
        .await
        .unwrap();
        let p = progress(&cat).await.unwrap();
        assert_eq!((p.analyzed, p.outdated), (0, 1));
        let rows = cat.analyses(id).await.unwrap();
        assert!(has_base_results(&rows, "h"));
        assert!(!has_base_results(&rows, "file đã đổi"));

        cat.save_analyses(&[item(KIND_EMBEDDING, IMAGE_EMBEDDING.model_ref())])
            .await
            .unwrap();
        let p = progress(&cat).await.unwrap();
        assert_eq!((p.analyzed, p.outdated), (1, 0));
    }

    /// Phân tích phần còn thiếu của một dự án thật rồi lọc lại, in thời gian và số nhóm trước/sau.
    /// Ghi vào catalog nên **chỉ trỏ vào bản sao**. Cần `pa-ai-worker` đã build cùng profile:
    /// `PA_ANALYZE_PROJECT=<bản sao> cargo test -p pa-desktop --lib analyze_report -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "cần PA_ANALYZE_PROJECT trỏ tới bản sao một dự án"]
    async fn analyze_report() {
        let dir = std::env::var("PA_ANALYZE_PROJECT").expect("PA_ANALYZE_PROJECT");
        let models = std::env::var("PA_AI_MODELS").expect("PA_AI_MODELS");
        let exe = std::env::current_exe().unwrap();
        // Worker nằm ở target/<profile>/, test ở một thư mục con (tuỳ phiên bản cargo).
        let worker = exe
            .ancestors()
            .map(|d| d.join(pa_ai::WORKER_EXE_NAME))
            .find(|p| p.is_file())
            .expect("chưa build pa-ai-worker");
        let ai = Arc::new(AiService::new(AiConfig {
            worker_exe: Some(worker),
            model_dirs: vec![PathBuf::from(models)],
            blocklist_path: None,
        }));
        let cat = Catalog::open(Path::new(&dir)).await.expect("catalog");
        let groups = |o: crate::culling::CullingOverview| {
            let mut sizes: std::collections::BTreeMap<i64, usize> = std::collections::BTreeMap::new();
            for b in o.scores.iter().filter_map(|s| s.burst_id) {
                *sizes.entry(b).or_default() += 1;
            }
            (sizes.len(), sizes.values().sum::<usize>())
        };
        let old = crate::culling::overview(&cat).await.unwrap();
        let strictness = old.strictness;
        println!("trước: {:?} (nhóm, ảnh trong nhóm)", groups(old));
        println!("{:?}", progress(&cat).await.unwrap());

        let runner = crate::import::start_runner(cat.clone(), ai).await.expect("runner");
        let t = std::time::Instant::now();
        println!("{:?}", enqueue_missing(&cat, &runner).await.unwrap());
        let done = loop {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            let p = progress(&cat).await.unwrap();
            if p.pending == 0 {
                break p;
            }
        };
        println!("{done:?} sau {:.1} s", t.elapsed().as_secs_f64());
        assert_eq!((done.analyzed, done.failed), (done.total, 0), "{:?}", done.error);
        println!("{:?}", crate::culling::run(&cat, strictness).await.unwrap());
        println!("sau: {:?}", groups(crate::culling::overview(&cat).await.unwrap()));
        runner.shutdown(std::time::Duration::from_secs(10)).await;
    }

    #[test]
    fn required_keys_cover_three_kinds() {
        let keys = required_keys();
        assert_eq!(keys.len(), 3);
        assert!(
            keys.iter()
                .any(|(k, m)| k == KIND_EMBEDDING && m == &IMAGE_EMBEDDING.model_ref())
        );
    }
}
