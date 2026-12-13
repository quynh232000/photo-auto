//! Bảng `job`: lưu trữ bền cho hàng đợi job nền (02-domain: Job). Phần lập lịch và chạy job
//! nằm ở crate `pa-jobs`; module này chỉ có các thao tác SQL **nguyên tử** trên một hàng, để
//! nhiều luồng nhận job cùng lúc không bao giờ lấy trùng.
//!
//! Vòng đời: `queued → running → done | failed | cancelled`. Lỗi thử lại được thì `running →
//! queued` (đặt `run_after` để backoff). App tắt/crash giữa chừng thì lần mở sau
//! [`Catalog::requeue_interrupted_jobs`] đưa `running` về `queued`.

use crate::catalog::{Catalog, now_ms};
use crate::error::{CatalogError, Result};
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;

/// Định danh job trong một catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct JobId(pub i64);

/// Lớp tài nguyên mà job chiếm; scheduler giới hạn số job chạy song song theo từng lớp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum ResourceClass {
    /// Chủ yếu đọc/ghi đĩa (quét thư mục, đọc ảnh nhúng, ghi file xuất).
    Io,
    /// Tính toán CPU (unpack RAW, demosaic, render CPU).
    Cpu,
    /// Dùng GPU (suy luận AI qua worker, render wgpu).
    Gpu,
}

impl ResourceClass {
    /// Mọi lớp, theo thứ tự scheduler duyệt.
    pub const ALL: [ResourceClass; 3] = [ResourceClass::Io, ResourceClass::Cpu, ResourceClass::Gpu];

    /// Chỉ số 0..3 (để đánh chỉ mục mảng theo lớp).
    pub fn index(self) -> usize {
        self as usize
    }
}

/// Trạng thái job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    /// Đang chờ chạy.
    Queued,
    /// Đang chạy.
    Running,
    /// Xong.
    Done,
    /// Lỗi, hết lượt thử lại.
    Failed,
    /// Bị huỷ.
    Cancelled,
}

impl JobStatus {
    /// `true` nếu job đã kết thúc (`done`, `failed`, `cancelled`).
    pub fn is_terminal(self) -> bool {
        matches!(self, JobStatus::Done | JobStatus::Failed | JobStatus::Cancelled)
    }
}

/// Job cần thêm vào hàng đợi. Tạo bằng [`NewJob::new`] rồi chỉnh bằng các hàm `with_*`.
#[derive(Debug, Clone, PartialEq)]
pub struct NewJob {
    /// Loại job (vd. `"import.scan"`); phải trùng `kind` của một handler đăng ký ở `pa-jobs`.
    pub kind: String,
    /// Tham số JSON, handler tự giải mã.
    pub payload: serde_json::Value,
    /// Lớp tài nguyên.
    pub resource_class: ResourceClass,
    /// Độ ưu tiên; lớn hơn chạy trước. Mặc định 0.
    pub priority: i64,
    /// Số lần chạy tối đa (gồm lần đầu), ≥ 1. Mặc định 3.
    pub max_attempts: i64,
    /// Khoá idempotent (01-architecture: `(photo_id, op, input_hash, model_version)` ghép
    /// thành chuỗi). `None` = luôn tạo job mới.
    pub idempotency_key: Option<String>,
}

impl NewJob {
    /// Job mới với ưu tiên 0, tối đa 3 lần chạy, không có khoá idempotent.
    pub fn new(kind: impl Into<String>, resource_class: ResourceClass, payload: serde_json::Value) -> Self {
        Self {
            kind: kind.into(),
            payload,
            resource_class,
            priority: 0,
            max_attempts: 3,
            idempotency_key: None,
        }
    }

    /// Đặt độ ưu tiên (lớn hơn chạy trước).
    pub fn with_priority(mut self, priority: i64) -> Self {
        self.priority = priority;
        self
    }

    /// Đặt số lần chạy tối đa (giá trị < 1 được nâng lên 1).
    pub fn with_max_attempts(mut self, max_attempts: i64) -> Self {
        self.max_attempts = max_attempts.max(1);
        self
    }

    /// Đặt khoá idempotent.
    pub fn with_idempotency_key(mut self, key: impl Into<String>) -> Self {
        self.idempotency_key = Some(key.into());
        self
    }
}

/// Một job đã lưu.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    /// Định danh.
    pub id: JobId,
    /// Loại job.
    pub kind: String,
    /// Tham số JSON.
    pub payload: serde_json::Value,
    /// Lớp tài nguyên.
    pub resource_class: ResourceClass,
    /// Độ ưu tiên.
    pub priority: i64,
    /// Trạng thái.
    pub status: JobStatus,
    /// Số lần đã nhận chạy (kể cả lần đang chạy).
    pub attempts: i64,
    /// Số lần chạy tối đa.
    pub max_attempts: i64,
    /// Không chạy trước thời điểm này (Unix ms); dùng cho backoff.
    pub run_after: i64,
    /// Tiến độ 0..1, chỉ ghi khi kết thúc (tiến độ trực tiếp đi qua event của `pa-jobs`).
    pub progress: f64,
    /// Lỗi của lần chạy gần nhất.
    pub error: Option<String>,
    /// Khoá idempotent.
    pub idempotency_key: Option<String>,
    /// Thời điểm tạo (Unix ms).
    pub created_at: i64,
    /// Lần đổi gần nhất (Unix ms).
    pub updated_at: i64,
    /// Lần bắt đầu chạy gần nhất (Unix ms).
    pub started_at: Option<i64>,
    /// Thời điểm kết thúc (Unix ms).
    pub finished_at: Option<i64>,
}

/// Hàng SQL thô (payload còn là chuỗi JSON).
#[derive(sqlx::FromRow)]
struct JobRow {
    id: JobId,
    kind: String,
    payload: String,
    resource_class: ResourceClass,
    priority: i64,
    status: JobStatus,
    attempts: i64,
    max_attempts: i64,
    run_after: i64,
    progress: f64,
    error: Option<String>,
    idempotency_key: Option<String>,
    created_at: i64,
    updated_at: i64,
    started_at: Option<i64>,
    finished_at: Option<i64>,
}

impl TryFrom<JobRow> for Job {
    type Error = CatalogError;
    fn try_from(r: JobRow) -> Result<Self> {
        Ok(Job {
            id: r.id,
            kind: r.kind,
            payload: serde_json::from_str(&r.payload)?,
            resource_class: r.resource_class,
            priority: r.priority,
            status: r.status,
            attempts: r.attempts,
            max_attempts: r.max_attempts,
            run_after: r.run_after,
            progress: r.progress,
            error: r.error,
            idempotency_key: r.idempotency_key,
            created_at: r.created_at,
            updated_at: r.updated_at,
            started_at: r.started_at,
            finished_at: r.finished_at,
        })
    }
}

/// Cột trả về của mọi truy vấn job (khớp [`JobRow`]).
macro_rules! job_columns {
    () => {
        "id, kind, payload, resource_class, priority, status, attempts, max_attempts, run_after, \
         progress, error, idempotency_key, created_at, updated_at, started_at, finished_at"
    };
}

/// Kết quả của [`Catalog::enqueue_job`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Enqueued {
    /// Job (mới hoặc đã có cùng khoá).
    pub id: JobId,
    /// Chuyện gì đã xảy ra.
    pub outcome: EnqueueOutcome,
    /// Trạng thái hiện tại của job.
    pub status: JobStatus,
}

/// Cách [`Catalog::enqueue_job`] xử lý job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EnqueueOutcome {
    /// Tạo job mới.
    Created,
    /// Job cùng khoá đã `failed`/`cancelled` được đặt lại về `queued` (lượt thử về 0).
    Requeued,
    /// Job cùng khoá đang chờ, đang chạy hoặc đã xong: không làm gì.
    Existing,
}

/// Số job theo trạng thái (cho badge hàng đợi trên UI).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobCounts {
    /// Đang chờ.
    pub queued: i64,
    /// Đang chạy.
    pub running: i64,
    /// Xong.
    pub done: i64,
    /// Lỗi.
    pub failed: i64,
    /// Bị huỷ.
    pub cancelled: i64,
}

impl Catalog {
    /// Thêm job vào hàng đợi.
    ///
    /// Có khoá idempotent: job cùng khoá đang chờ/chạy/xong thì giữ nguyên
    /// ([`EnqueueOutcome::Existing`]); đã `failed`/`cancelled` thì đặt lại về `queued` với
    /// tham số mới ([`EnqueueOutcome::Requeued`]).
    pub async fn enqueue_job(&self, job: &NewJob) -> Result<Enqueued> {
        let mut tx = self.pool.begin().await?;
        let r = enqueue_in(&mut tx, job, now_ms()).await?;
        tx.commit().await?;
        Ok(r)
    }

    /// Thêm nhiều job trong **một giao dịch** (vd. hàng nghìn job thumbnail sau khi nhập).
    /// Quy tắc idempotent như [`Catalog::enqueue_job`]; kết quả theo đúng thứ tự `jobs`.
    pub async fn enqueue_jobs(&self, jobs: &[NewJob]) -> Result<Vec<Enqueued>> {
        let now = now_ms();
        let mut tx = self.pool.begin().await?;
        let mut out = Vec::with_capacity(jobs.len());
        for job in jobs {
            out.push(enqueue_in(&mut tx, job, now).await?);
        }
        tx.commit().await?;
        Ok(out)
    }

    /// Nhận (claim) job tiếp theo của lớp `class` mà loại nằm trong `kinds`: chọn ưu tiên cao
    /// nhất rồi id nhỏ nhất, bỏ qua job chưa tới `run_after`. Một câu lệnh `UPDATE … RETURNING`
    /// nên không bao giờ hai luồng nhận trùng. Tăng `attempts`, đặt `running`.
    ///
    /// Trả `None` nếu không có job sẵn sàng.
    pub async fn claim_job(&self, class: ResourceClass, kinds: &[&str]) -> Result<Option<Job>> {
        let now = now_ms();
        let row: Option<JobRow> = sqlx::query_as(concat!(
            "UPDATE job SET status = 'running', attempts = attempts + 1, progress = 0,
                    started_at = ?1, updated_at = ?1
             WHERE id = (SELECT id FROM job
                         WHERE resource_class = ?2 AND status = 'queued' AND run_after <= ?1
                           AND kind IN (SELECT value FROM json_each(?3))
                         ORDER BY priority DESC, id LIMIT 1)
             RETURNING ",
            job_columns!()
        ))
        .bind(now)
        .bind(class)
        .bind(serde_json::to_string(kinds)?)
        .fetch_optional(&self.pool)
        .await?;
        row.map(Job::try_from).transpose()
    }

    /// Đánh dấu job đang chạy là xong (tiến độ 1, xoá lỗi). Trả `false` nếu job không còn ở
    /// trạng thái `running` (vd. đã bị huỷ).
    pub async fn complete_job(&self, id: JobId) -> Result<bool> {
        let now = now_ms();
        let r = sqlx::query(
            "UPDATE job SET status = 'done', progress = 1, error = NULL, finished_at = ?1, updated_at = ?1
             WHERE id = ?2 AND status = 'running'",
        )
        .bind(now)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(r.rows_affected() == 1)
    }

    /// Ghi lỗi cho job đang chạy. Nếu `retry_at` có giá trị (Unix ms) **và** còn lượt
    /// (`attempts < max_attempts`) thì đưa về `queued` chờ tới `retry_at`; ngược lại `failed`.
    /// Trả trạng thái mới, hoặc `None` nếu job không còn `running`.
    pub async fn fail_job(&self, id: JobId, error: &str, retry_at: Option<i64>) -> Result<Option<JobStatus>> {
        let now = now_ms();
        Ok(sqlx::query_scalar(
            "UPDATE job SET
                status = CASE WHEN ?1 IS NOT NULL AND attempts < max_attempts THEN 'queued' ELSE 'failed' END,
                run_after = COALESCE(?1, run_after),
                finished_at = CASE WHEN ?1 IS NOT NULL AND attempts < max_attempts THEN NULL ELSE ?2 END,
                error = ?3, updated_at = ?2
             WHERE id = ?4 AND status = 'running'
             RETURNING status",
        )
        .bind(retry_at)
        .bind(now)
        .bind(error)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Trả job đang chạy về `queued` **không tính lượt** (dùng khi app tắt giữa chừng: job bị
    /// ngắt không phải do lỗi của nó). Trả `false` nếu job không còn `running`.
    pub async fn release_job(&self, id: JobId) -> Result<bool> {
        let r = sqlx::query(
            "UPDATE job SET status = 'queued', attempts = MAX(attempts - 1, 0), progress = 0, updated_at = ?
             WHERE id = ? AND status = 'running'",
        )
        .bind(now_ms())
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(r.rows_affected() == 1)
    }

    /// Huỷ job đang chờ hoặc đang chạy. Trả `false` nếu job không tồn tại hoặc đã kết thúc.
    /// Với job đang chạy, `pa-jobs` dừng handler trước rồi mới gọi hàm này.
    pub async fn cancel_job(&self, id: JobId) -> Result<bool> {
        let now = now_ms();
        let r = sqlx::query(
            "UPDATE job SET status = 'cancelled', finished_at = ?1, updated_at = ?1
             WHERE id = ?2 AND status IN ('queued', 'running')",
        )
        .bind(now)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(r.rows_affected() == 1)
    }

    /// Phục hồi sau crash: mọi job còn `running` (không ai chạy nữa) về `queued`; job đã hết
    /// lượt thì `failed` với lỗi "interrupted". Gọi một lần khi mở catalog, **trước** khi
    /// scheduler chạy. Trả số job đã xử lý.
    pub async fn requeue_interrupted_jobs(&self) -> Result<u64> {
        let now = now_ms();
        let r = sqlx::query(
            "UPDATE job SET
                status = CASE WHEN attempts < max_attempts THEN 'queued' ELSE 'failed' END,
                error = CASE WHEN attempts < max_attempts THEN error ELSE 'interrupted' END,
                finished_at = CASE WHEN attempts < max_attempts THEN NULL ELSE ?1 END,
                progress = 0, updated_at = ?1
             WHERE status = 'running'",
        )
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(r.rows_affected())
    }

    /// Số job `queued` có loại thuộc `kinds` (kể cả job đang chờ backoff).
    pub async fn count_queued_jobs(&self, kinds: &[&str]) -> Result<i64> {
        Ok(sqlx::query_scalar(
            "SELECT COUNT(*) FROM job WHERE status = 'queued' AND kind IN (SELECT value FROM json_each(?))",
        )
        .bind(serde_json::to_string(kinds)?)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Một job theo id.
    pub async fn job(&self, id: JobId) -> Result<Option<Job>> {
        let row: Option<JobRow> = sqlx::query_as(concat!("SELECT ", job_columns!(), " FROM job WHERE id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(Job::try_from).transpose()
    }

    /// Danh sách job có trạng thái thuộc `statuses` (rỗng = mọi trạng thái), mới nhất trước,
    /// tối đa `limit` (kẹp 1..=5000).
    pub async fn list_jobs(&self, statuses: &[JobStatus], limit: i64) -> Result<Vec<Job>> {
        let rows: Vec<JobRow> = sqlx::query_as(concat!(
            "SELECT ",
            job_columns!(),
            " FROM job
              WHERE ?1 = '[]' OR status IN (SELECT value FROM json_each(?1))
              ORDER BY id DESC LIMIT ?2"
        ))
        .bind(serde_json::to_string(statuses)?)
        .bind(limit.clamp(1, 5000))
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Job::try_from).collect()
    }

    /// Đếm job theo trạng thái.
    pub async fn job_counts(&self) -> Result<JobCounts> {
        let rows: Vec<(JobStatus, i64)> = sqlx::query_as("SELECT status, COUNT(*) FROM job GROUP BY status")
            .fetch_all(&self.pool)
            .await?;
        let mut c = JobCounts::default();
        for (status, n) in rows {
            match status {
                JobStatus::Queued => c.queued = n,
                JobStatus::Running => c.running = n,
                JobStatus::Done => c.done = n,
                JobStatus::Failed => c.failed = n,
                JobStatus::Cancelled => c.cancelled = n,
            }
        }
        Ok(c)
    }

    /// Xoá job `done`/`cancelled` kết thúc trước `finished_before` (Unix ms). Job `failed` được
    /// giữ để người dùng xem lỗi. Trả số job đã xoá.
    ///
    /// Lưu ý: xoá job `done` cũng xoá dấu vết idempotent của nó; nơi lưu kết quả (thumbnail,
    /// điểm AI…) mới là căn cứ "đã làm rồi" lâu dài.
    pub async fn prune_jobs(&self, finished_before: i64) -> Result<u64> {
        let r = sqlx::query("DELETE FROM job WHERE status IN ('done', 'cancelled') AND finished_at < ?")
            .bind(finished_before)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }
}

/// Thêm một job trên kết nối/giao dịch có sẵn (dùng chung cho `enqueue_job(s)`).
async fn enqueue_in(conn: &mut SqliteConnection, job: &NewJob, now: i64) -> Result<Enqueued> {
    let payload = serde_json::to_string(&job.payload)?;
    let created: Option<JobId> = sqlx::query_scalar(
        "INSERT INTO job (kind, payload, resource_class, priority, max_attempts, idempotency_key,
                          created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?7, ?7)
         ON CONFLICT (idempotency_key) DO NOTHING
         RETURNING id",
    )
    .bind(&job.kind)
    .bind(&payload)
    .bind(job.resource_class)
    .bind(job.priority)
    .bind(job.max_attempts.max(1))
    .bind(&job.idempotency_key)
    .bind(now)
    .fetch_optional(&mut *conn)
    .await?;
    let result = if let Some(id) = created {
        Enqueued {
            id,
            outcome: EnqueueOutcome::Created,
            status: JobStatus::Queued,
        }
    } else {
        // Chỉ tới đây khi có khoá (NULL không bao giờ trùng UNIQUE).
        let requeued: Option<JobId> = sqlx::query_scalar(
            "UPDATE job SET kind = ?, payload = ?, resource_class = ?, priority = ?, max_attempts = ?,
                    status = 'queued', attempts = 0, run_after = 0, progress = 0, error = NULL,
                    started_at = NULL, finished_at = NULL, updated_at = ?
             WHERE idempotency_key = ? AND status IN ('failed', 'cancelled')
             RETURNING id",
        )
        .bind(&job.kind)
        .bind(&payload)
        .bind(job.resource_class)
        .bind(job.priority)
        .bind(job.max_attempts.max(1))
        .bind(now)
        .bind(&job.idempotency_key)
        .fetch_optional(&mut *conn)
        .await?;
        match requeued {
            Some(id) => Enqueued {
                id,
                outcome: EnqueueOutcome::Requeued,
                status: JobStatus::Queued,
            },
            None => {
                let (id, status): (JobId, JobStatus) =
                    sqlx::query_as("SELECT id, status FROM job WHERE idempotency_key = ?")
                        .bind(&job.idempotency_key)
                        .fetch_one(&mut *conn)
                        .await?;
                Enqueued {
                    id,
                    outcome: EnqueueOutcome::Existing,
                    status,
                }
            }
        }
    };
    Ok(result)
}
