//! [`JobRunner`]: scheduler của hàng đợi job.
//!
//! - Một task điều phối nhận job từ catalog cho từng lớp tài nguyên (IO / CPU / GPU), không
//!   vượt số slot của lớp đó ([`RunnerConfig`]). Nó thức dậy khi có job mới, khi một job xong,
//!   hoặc mỗi `poll_interval` (để nhặt job hết thời gian backoff).
//! - Mỗi job chạy trên một thread blocking. Kết quả được ghi vào catalog: xong, lỗi (thử lại có
//!   backoff luỹ thừa nếu lỗi tạm thời), huỷ, hoặc trả lại hàng đợi khi app tắt.
//! - Khởi động: job còn `running` từ lần chạy trước (app crash) được xếp lại.
//!
//! - Giới hạn theo loại ([`RunnerConfig::kind_limits`]): vd. chỉ 3 job xuất chạy cùng lúc dù
//!   lớp CPU còn slot, vì mỗi job đã tự song song hoá và tốn nhiều RAM.
//! - Nhóm job ([`JobRunner::enqueue_group`]): tạm dừng / chạy tiếp / huỷ / thử lại cả nhóm.
//!
//! Trạng thái trong bộ nhớ chỉ là các job đang chạy; mọi thứ khác nằm trong SQLite, nên tắt app
//! bất kỳ lúc nào cũng không mất job.

use crate::error::{JobError, JobsError, Result};
use crate::event::JobEvent;
use crate::handler::{JobContext, JobHandler, cancel};
use pa_catalog::{
    Catalog, CatalogError, EnqueueOutcome, Enqueued, Job, JobGroupId, JobId, JobStatus, NewJob, ResourceClass,
};
use std::collections::{BTreeMap, HashMap};
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{Mutex, Notify, broadcast};
use tokio::task::JoinHandle;

/// Cấu hình runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerConfig {
    /// Số job IO chạy song song. Mặc định 4.
    pub io_slots: usize,
    /// Số job CPU chạy song song. Mặc định số luồng logic − 1 (tối thiểu 1), chừa một luồng
    /// cho UI. Handler tự song song hoá bên trong (rayon) thì nên giảm giá trị này.
    pub cpu_slots: usize,
    /// Số job GPU chạy song song. Mặc định 1 (một worker AI, ADR-02).
    pub gpu_slots: usize,
    /// Khoảng tối thiểu giữa hai event tiến độ của một job. Mặc định 100 ms.
    pub progress_interval: Duration,
    /// Chu kỳ quét hàng đợi khi không có tín hiệu (nhặt job hết backoff). Mặc định 500 ms.
    pub poll_interval: Duration,
    /// Backoff lần thử lại đầu; nhân đôi mỗi lần, tối đa 5 phút. Mặc định 2 s.
    pub retry_backoff: Duration,
    /// Sức chứa kênh event; receiver chậm hơn sẽ mất event cũ (`RecvError::Lagged`). Mặc định 1024.
    pub event_capacity: usize,
    /// Số job tối đa chạy cùng lúc theo `kind` (ngoài giới hạn slot của lớp). Loại không có ở
    /// đây chỉ bị giới hạn bởi slot. Mặc định rỗng.
    pub kind_limits: BTreeMap<&'static str, usize>,
}

impl Default for RunnerConfig {
    fn default() -> Self {
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
        Self {
            io_slots: 4,
            cpu_slots: threads.saturating_sub(1).max(1),
            gpu_slots: 1,
            progress_interval: Duration::from_millis(100),
            poll_interval: Duration::from_millis(500),
            retry_backoff: Duration::from_secs(2),
            event_capacity: 1024,
            kind_limits: BTreeMap::new(),
        }
    }
}

impl RunnerConfig {
    /// Số slot của lớp `class`.
    pub fn slots(&self, class: ResourceClass) -> usize {
        match class {
            ResourceClass::Io => self.io_slots,
            ResourceClass::Cpu => self.cpu_slots,
            ResourceClass::Gpu => self.gpu_slots,
        }
    }

    /// Đặt số job loại `kind` chạy cùng lúc tối đa (`limit` < 1 được nâng lên 1).
    pub fn with_kind_limit(mut self, kind: &'static str, limit: usize) -> Self {
        self.kind_limits.insert(kind, limit.max(1));
        self
    }

    /// Thời gian chờ trước lần chạy kế tiếp, sau khi lần chạy thứ `attempt` (từ 1) lỗi.
    pub fn backoff(&self, attempt: i64) -> Duration {
        let exp = u32::try_from(attempt.saturating_sub(1).clamp(0, 16)).unwrap_or(16);
        self.retry_backoff
            .saturating_mul(1 << exp)
            .min(Duration::from_secs(300))
    }
}

/// Dựng [`JobRunner`]: đăng ký handler, cấu hình, rồi [`start`](JobRunnerBuilder::start).
pub struct JobRunnerBuilder {
    catalog: Catalog,
    handlers: Vec<Arc<dyn JobHandler>>,
    config: RunnerConfig,
}

impl JobRunnerBuilder {
    /// Đăng ký handler cho một loại job.
    pub fn handler(mut self, handler: impl JobHandler) -> Self {
        self.handlers.push(Arc::new(handler));
        self
    }

    /// Đặt cấu hình (mặc định [`RunnerConfig::default`]).
    pub fn config(mut self, config: RunnerConfig) -> Self {
        self.config = config;
        self
    }

    /// Xếp lại job dở từ lần chạy trước rồi bắt đầu điều phối. Phải gọi trong runtime tokio
    /// (đa luồng, để handler gọi được `block_on`).
    ///
    /// # Errors
    /// [`JobsError::DuplicateKind`] nếu hai handler trùng `kind`; lỗi catalog.
    pub async fn start(self) -> Result<JobRunner> {
        let mut handlers = HashMap::new();
        for h in self.handlers {
            let kind = h.kind();
            if handlers.insert(kind, h).is_some() {
                return Err(JobsError::DuplicateKind(kind));
            }
        }
        let recovered = self.catalog.requeue_interrupted_jobs().await?;
        if recovered > 0 {
            tracing::info!(recovered, "requeued jobs interrupted by previous shutdown");
        }
        let mut kinds: Vec<&'static str> = handlers.keys().copied().collect();
        kinds.sort_unstable();
        let (events, _) = broadcast::channel(self.config.event_capacity.max(1));
        let inner = Arc::new(Inner {
            catalog: self.catalog,
            handlers,
            kinds,
            config: self.config,
            state: Mutex::new(State::default()),
            wake: Notify::new(),
            idle: Notify::new(),
            events,
            paused: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
            dispatcher: std::sync::Mutex::new(None),
        });
        let task = tokio::spawn(dispatch_loop(Arc::downgrade(&inner)));
        *inner.dispatcher.lock().unwrap_or_else(|e| e.into_inner()) = Some(task);
        Ok(JobRunner { inner })
    }
}

/// Hàng đợi job đang chạy. Rẻ để clone (chia sẻ trạng thái). Gọi [`JobRunner::shutdown`]
/// trước khi thoát app để job dở được trả lại hàng đợi gọn gàng (không gọi cũng không mất
/// job: lần mở sau sẽ xếp lại, nhưng tính là một lượt chạy).
#[derive(Clone)]
pub struct JobRunner {
    inner: Arc<Inner>,
}

/// Trạng thái dùng chung giữa API, task điều phối và các task job.
struct Inner {
    catalog: Catalog,
    handlers: HashMap<&'static str, Arc<dyn JobHandler>>,
    /// Các `kind` đã đăng ký (chỉ nhận job thuộc các loại này).
    kinds: Vec<&'static str>,
    config: RunnerConfig,
    state: Mutex<State>,
    /// Đánh thức task điều phối (job mới, job xong, resume).
    wake: Notify,
    /// Báo "không còn job đang chạy" cho `wait_idle`/`shutdown`.
    idle: Notify,
    events: broadcast::Sender<JobEvent>,
    paused: AtomicBool,
    stopping: AtomicBool,
    dispatcher: std::sync::Mutex<Option<JoinHandle<()>>>,
}

/// Job đang chạy. Khoá này được giữ suốt lúc nhận job, nên huỷ và nhận không bao giờ đua nhau.
#[derive(Default)]
struct State {
    /// Cờ huỷ của từng job đang chạy.
    running: HashMap<JobId, Arc<AtomicU8>>,
    /// Số job đang chạy theo lớp ([`ResourceClass::index`]).
    busy: [usize; 3],
    /// Số job đang chạy theo `kind` (chỉ dùng cho loại có trong `kind_limits`).
    by_kind: HashMap<String, usize>,
}

/// Unix ms hiện tại.
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

impl JobRunner {
    /// Bắt đầu dựng runner trên catalog của dự án đang mở.
    pub fn builder(catalog: Catalog) -> JobRunnerBuilder {
        JobRunnerBuilder {
            catalog,
            handlers: Vec::new(),
            config: RunnerConfig::default(),
        }
    }

    /// Catalog mà runner dùng (để liệt kê job, đếm theo trạng thái…).
    pub fn catalog(&self) -> &Catalog {
        &self.inner.catalog
    }

    /// Cấu hình đang dùng.
    pub fn config(&self) -> &RunnerConfig {
        &self.inner.config
    }

    /// Nhận event của hàng đợi (job mới, bắt đầu, tiến độ, kết thúc, tạm dừng).
    pub fn subscribe(&self) -> broadcast::Receiver<JobEvent> {
        self.inner.events.subscribe()
    }

    /// Thêm một job (quy tắc idempotent: xem [`Catalog::enqueue_job`]).
    ///
    /// # Errors
    /// [`JobsError::UnknownKind`] nếu chưa có handler cho `job.kind`; lỗi catalog.
    pub async fn enqueue(&self, job: &NewJob) -> Result<Enqueued> {
        Ok(self.enqueue_many(std::slice::from_ref(job)).await?.remove(0))
    }

    /// Thêm nhiều job trong một giao dịch; kết quả theo thứ tự `jobs`.
    ///
    /// # Errors
    /// Như [`JobRunner::enqueue`]; kiểm tra `kind` trước nên lỗi thì không job nào được thêm.
    pub async fn enqueue_many(&self, jobs: &[NewJob]) -> Result<Vec<Enqueued>> {
        if let Some(bad) = jobs.iter().find(|j| !self.inner.handlers.contains_key(j.kind.as_str())) {
            return Err(JobsError::UnknownKind(bad.kind.clone()));
        }
        let results = self.inner.catalog.enqueue_jobs(jobs).await?;
        let mut any = false;
        for (job, r) in jobs.iter().zip(&results) {
            if r.outcome != EnqueueOutcome::Existing {
                any = true;
                self.inner.emit(JobEvent::Enqueued {
                    id: r.id,
                    kind: job.kind.clone(),
                });
            }
        }
        if any {
            self.inner.wake.notify_one();
        }
        Ok(results)
    }

    /// Tạo một nhóm job cùng các job con trong một giao dịch (xem [`Catalog::create_job_group`]).
    ///
    /// # Errors
    /// Như [`JobRunner::enqueue_many`].
    pub async fn enqueue_group(
        &self,
        kind: &str,
        meta: &serde_json::Value,
        jobs: &[NewJob],
    ) -> Result<(JobGroupId, Vec<Enqueued>)> {
        if let Some(bad) = jobs.iter().find(|j| !self.inner.handlers.contains_key(j.kind.as_str())) {
            return Err(JobsError::UnknownKind(bad.kind.clone()));
        }
        let (group, results) = self.inner.catalog.create_job_group(kind, meta, jobs).await?;
        self.inner.emit(JobEvent::GroupChanged { group });
        self.inner.wake.notify_one();
        Ok((group, results))
    }

    /// Tạm dừng một nhóm: job con đang chạy chạy nốt, job con đang chờ không được nhận. Lưu
    /// trong DB nên vẫn tạm dừng sau khi mở lại app. Trả `false` nếu nhóm không tồn tại.
    ///
    /// # Errors
    /// Lỗi catalog.
    pub async fn pause_group(&self, group: JobGroupId) -> Result<bool> {
        let ok = self.inner.catalog.set_job_group_paused(group, true).await?;
        if ok {
            self.inner.emit(JobEvent::GroupChanged { group });
        }
        Ok(ok)
    }

    /// Chạy tiếp một nhóm sau [`JobRunner::pause_group`]. Trả `false` nếu nhóm không tồn tại.
    ///
    /// # Errors
    /// Lỗi catalog.
    pub async fn resume_group(&self, group: JobGroupId) -> Result<bool> {
        let ok = self.inner.catalog.set_job_group_paused(group, false).await?;
        if ok {
            self.inner.emit(JobEvent::GroupChanged { group });
            self.inner.wake.notify_one();
        }
        Ok(ok)
    }

    /// Huỷ cả nhóm: job con đang chờ bị huỷ ngay, job con đang chạy được báo huỷ và thành
    /// `cancelled` khi handler dừng. Trả số job con bị huỷ hoặc được báo huỷ.
    ///
    /// # Errors
    /// Lỗi catalog.
    pub async fn cancel_group(&self, group: JobGroupId) -> Result<usize> {
        let state = self.inner.state.lock().await;
        // Giữ khoá: task điều phối không thể nhận job con nào giữa hai bước dưới.
        let queued = self.inner.catalog.cancel_queued_in_group(group).await?;
        let running = self.inner.catalog.group_job_ids(group, JobStatus::Running).await?;
        for id in &running {
            if let Some(flag) = state.running.get(id) {
                let _ = flag.compare_exchange(cancel::NONE, cancel::USER, Ordering::SeqCst, Ordering::SeqCst);
            }
        }
        drop(state);
        self.inner.emit(JobEvent::GroupChanged { group });
        Ok(queued.len() + running.len())
    }

    /// Đưa mọi job con lỗi của nhóm về hàng đợi (lượt thử về 0). Trả số job.
    ///
    /// # Errors
    /// Lỗi catalog.
    pub async fn retry_failed_in_group(&self, group: JobGroupId) -> Result<u64> {
        let n = self.inner.catalog.requeue_failed_in_group(group).await?;
        if n > 0 {
            self.inner.emit(JobEvent::GroupChanged { group });
            self.inner.wake.notify_one();
        }
        Ok(n)
    }

    /// Huỷ job. Job đang chờ bị huỷ ngay; job đang chạy được báo huỷ và thành `cancelled` khi
    /// handler dừng. Trả `false` nếu job không tồn tại hoặc đã kết thúc.
    pub async fn cancel(&self, id: JobId) -> Result<bool> {
        let state = self.inner.state.lock().await;
        if let Some(flag) = state.running.get(&id) {
            let _ = flag.compare_exchange(cancel::NONE, cancel::USER, Ordering::SeqCst, Ordering::SeqCst);
            return Ok(true);
        }
        // Vẫn giữ khoá: task điều phối không thể nhận job này giữa chừng.
        let cancelled = self.inner.catalog.cancel_job(id).await?;
        drop(state);
        if cancelled && let Some(job) = self.inner.catalog.job(id).await? {
            self.inner.emit(JobEvent::Ended {
                id,
                kind: job.kind,
                status: JobStatus::Cancelled,
                error: None,
            });
        }
        Ok(cancelled)
    }

    /// Tạm dừng hàng đợi: không nhận job mới; job đang chạy chạy nốt. Chỉ trong bộ nhớ (mở lại
    /// app thì hàng đợi chạy bình thường).
    pub fn pause(&self) {
        if !self.inner.paused.swap(true, Ordering::SeqCst) {
            self.inner.emit(JobEvent::QueuePaused { paused: true });
        }
    }

    /// Chạy tiếp hàng đợi sau [`JobRunner::pause`].
    pub fn resume(&self) {
        if self.inner.paused.swap(false, Ordering::SeqCst) {
            self.inner.emit(JobEvent::QueuePaused { paused: false });
            self.inner.wake.notify_one();
        }
    }

    /// `true` nếu hàng đợi đang tạm dừng.
    pub fn is_paused(&self) -> bool {
        self.inner.paused.load(Ordering::SeqCst)
    }

    /// Id các job đang chạy.
    pub async fn running(&self) -> Vec<JobId> {
        let mut ids: Vec<JobId> = self.inner.state.lock().await.running.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Chờ tới khi không còn job nào đang chạy hoặc đang chờ (kể cả chờ backoff) thuộc các
    /// loại đã đăng ký. Đang tạm dừng mà còn job chờ thì sẽ chờ mãi. Dùng cho test, công cụ
    /// dòng lệnh, hoặc "chờ nhập xong" trước khi xuất.
    pub async fn wait_idle(&self) -> Result<()> {
        loop {
            let notified = self.inner.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let running = !self.inner.state.lock().await.running.is_empty();
            if !running && self.inner.catalog.count_queued_jobs(&self.inner.kinds).await? == 0 {
                return Ok(());
            }
            let _ = tokio::time::timeout(self.inner.config.poll_interval, notified).await;
        }
    }

    /// Dừng runner: không nhận job mới, báo huỷ (lý do "tắt app") cho job đang chạy rồi chờ
    /// tối đa `timeout`. Job dừng kịp được trả lại hàng đợi **không tính lượt**; job không dừng
    /// kịp sẽ được xếp lại lần mở sau. Trả `true` nếu mọi job dừng trong hạn.
    pub async fn shutdown(&self, timeout: Duration) -> bool {
        self.inner.stopping.store(true, Ordering::SeqCst);
        self.inner.wake.notify_one();
        {
            let state = self.inner.state.lock().await;
            for flag in state.running.values() {
                let _ = flag.compare_exchange(cancel::NONE, cancel::SHUTDOWN, Ordering::SeqCst, Ordering::SeqCst);
            }
        }
        let drained = async {
            loop {
                let notified = self.inner.idle.notified();
                tokio::pin!(notified);
                notified.as_mut().enable();
                if self.inner.state.lock().await.running.is_empty() {
                    return;
                }
                notified.await;
            }
        };
        let ok = tokio::time::timeout(timeout, drained).await.is_ok();
        if let Some(task) = self.inner.dispatcher.lock().unwrap_or_else(|e| e.into_inner()).take() {
            task.abort();
        }
        ok
    }
}

/// Vòng điều phối. Giữ `Weak` để runner bị drop hết thì vòng tự kết thúc.
async fn dispatch_loop(weak: Weak<Inner>) {
    loop {
        let Some(inner) = weak.upgrade() else { return };
        if inner.stopping.load(Ordering::SeqCst) {
            return;
        }
        if !inner.paused.load(Ordering::SeqCst)
            && let Err(e) = inner.fill().await
        {
            tracing::warn!(error = %e, "job dispatch failed");
        }
        // `notify_one` để lại permit nếu chưa ai chờ, nên không mất tín hiệu giữa fill và đây.
        let _ = tokio::time::timeout(inner.config.poll_interval, inner.wake.notified()).await;
    }
}

impl Inner {
    /// Phát event (không ai nghe thì bỏ qua).
    fn emit(&self, event: JobEvent) {
        let _ = self.events.send(event);
    }

    /// Nhận job cho mọi lớp còn slot trống.
    async fn fill(self: &Arc<Self>) -> std::result::Result<(), CatalogError> {
        let mut state = self.state.lock().await;
        for class in ResourceClass::ALL {
            while state.busy[class.index()] < self.config.slots(class) {
                if self.paused.load(Ordering::SeqCst) || self.stopping.load(Ordering::SeqCst) {
                    return Ok(());
                }
                // Loại đã chạm giới hạn riêng thì không nhận thêm ở vòng này.
                let kinds: Vec<&str> = self
                    .kinds
                    .iter()
                    .copied()
                    .filter(|k| {
                        self.config
                            .kind_limits
                            .get(k)
                            .is_none_or(|&limit| state.by_kind.get(*k).copied().unwrap_or(0) < limit)
                    })
                    .collect();
                if kinds.is_empty() {
                    break;
                }
                let Some(job) = self.catalog.claim_job(class, &kinds).await? else {
                    break;
                };
                let flag = Arc::new(AtomicU8::new(cancel::NONE));
                state.running.insert(job.id, flag.clone());
                state.busy[class.index()] += 1;
                *state.by_kind.entry(job.kind.clone()).or_default() += 1;
                tokio::spawn(run_job(self.clone(), job, flag));
            }
        }
        Ok(())
    }

    /// Ghi kết quả một lần chạy vào catalog; trả trạng thái mới và lỗi để phát event.
    async fn finalize(
        &self,
        job: &Job,
        flag: &AtomicU8,
        result: std::result::Result<(), JobError>,
        output: Option<serde_json::Value>,
    ) -> std::result::Result<(JobStatus, Option<String>), CatalogError> {
        let reason = flag.load(Ordering::SeqCst);
        match result {
            Ok(()) => {
                self.catalog.complete_job(job.id, output.as_ref()).await?;
                Ok((JobStatus::Done, None))
            }
            Err(_) if reason == cancel::SHUTDOWN => {
                self.catalog.release_job(job.id).await?;
                Ok((JobStatus::Queued, None))
            }
            Err(JobError::Cancelled) => {
                self.catalog.cancel_job(job.id).await?;
                Ok((JobStatus::Cancelled, None))
            }
            Err(_) if reason == cancel::USER => {
                self.catalog.cancel_job(job.id).await?;
                Ok((JobStatus::Cancelled, None))
            }
            Err(JobError::Failed { message, retryable }) => {
                let retry_at = retryable.then(|| {
                    let ms = i64::try_from(self.config.backoff(job.attempts).as_millis()).unwrap_or(i64::MAX);
                    now_ms().saturating_add(ms)
                });
                let status = self
                    .catalog
                    .fail_job(job.id, &message, retry_at)
                    .await?
                    .unwrap_or(JobStatus::Failed);
                if status == JobStatus::Failed {
                    tracing::warn!(id = job.id.0, kind = %job.kind, attempts = job.attempts, error = %message, "job failed");
                }
                Ok((status, Some(message)))
            }
        }
    }
}

/// Chạy một job: handler trên thread blocking, bắt panic, ghi kết quả, giải phóng slot.
async fn run_job(inner: Arc<Inner>, job: Job, flag: Arc<AtomicU8>) {
    inner.emit(JobEvent::Started {
        id: job.id,
        kind: job.kind.clone(),
        attempt: job.attempts,
    });
    let handler = inner.handlers.get(job.kind.as_str()).cloned();
    let ctx = JobContext::new(
        job.clone(),
        flag.clone(),
        inner.events.clone(),
        inner.config.progress_interval,
        tokio::runtime::Handle::current(),
    );
    let (result, output) = match handler {
        // Không xảy ra: chỉ nhận job có kind đã đăng ký.
        None => (Err(JobError::fatal("no handler")), None),
        Some(h) => {
            let task = tokio::task::spawn_blocking(move || {
                let r = std::panic::catch_unwind(AssertUnwindSafe(|| h.run(&ctx)));
                (r, ctx.take_result())
            });
            match task.await {
                Ok((Ok(r), output)) => (r, output),
                Ok((Err(panic), _)) => (
                    Err(JobError::fatal(format!("handler panicked: {}", panic_message(&*panic)))),
                    None,
                ),
                Err(e) => (Err(JobError::fatal(format!("handler task failed: {e}"))), None),
            }
        }
    };
    let (status, error) = match inner.finalize(&job, &flag, result, output).await {
        Ok(v) => v,
        Err(e) => {
            // Bản ghi vẫn `running` → lần mở sau sẽ được xếp lại.
            tracing::error!(id = job.id.0, error = %e, "could not record job result");
            (JobStatus::Failed, Some(e.to_string()))
        }
    };
    inner.emit(JobEvent::Ended {
        id: job.id,
        kind: job.kind.clone(),
        status,
        error,
    });
    {
        let mut state = inner.state.lock().await;
        state.running.remove(&job.id);
        state.busy[job.resource_class.index()] -= 1;
        if let Some(n) = state.by_kind.get_mut(&job.kind) {
            *n = n.saturating_sub(1);
        }
        if state.running.is_empty() {
            inner.idle.notify_waiters();
        }
    }
    inner.wake.notify_one();
}

/// Lấy thông báo từ payload của panic (`&str` hoặc `String`).
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".into())
}
