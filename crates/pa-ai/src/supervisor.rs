//! Supervisor của `pa-ai-worker` (ADR-02): chạy trong tiến trình chính, sinh worker con, gửi yêu
//! cầu tuần tự và xử lý hai loại lỗi EP mà spike D4 tìm ra:
//!
//! - **Lỗi mềm** (không mở được EP): worker tự mở lại model trên CPU và báo trong
//!   [`ModelInfo::fallback_reason`]; supervisor không phải làm gì.
//! - **Lỗi cứng** (driver abort, treo quá thời gian, pipe đứt): worker chết. Supervisor ghi
//!   [`CrashRecord`], chặn adapter đó ([`Supervisor::blocked_adapters`], để tầng app lưu lại),
//!   sinh worker mới với EP kế tiếp trong kế hoạch, nạp lại các model đã nạp, rồi chạy lại đúng
//!   yêu cầu dở. CPU là EP cuối: sập trên CPU thì yêu cầu đó lỗi, yêu cầu sau vẫn sinh worker CPU
//!   mới (CPU không bao giờ bị chặn vĩnh viễn).
//!
//! API chặn (blocking), một yêu cầu tại một thời điểm (lớp `gpu` có một hàng đợi, 05 §9); gọi từ
//! luồng job, không gọi từ luồng async.

use crate::plan::auto_plan;
use crate::protocol::{
    AdapterInfo, Envelope, ExecutionProvider, HealthInfo, Hello, InferBatch, InferOutput, LoadModel, ModelInfo,
    PROTOCOL_VERSION, Request, Response, WorkerError, read_frame, write_frame,
};
use std::collections::VecDeque;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Số byte cuối của stderr worker giữ lại để đưa vào lý do sập (vd. "LLVM ERROR: SPIRV…").
const STDERR_TAIL_BYTES: usize = 4096;

/// Tên file thực thi của worker trên nền tảng hiện tại.
pub const WORKER_EXE_NAME: &str = if cfg!(windows) {
    "pa-ai-worker.exe"
} else {
    "pa-ai-worker"
};

/// Đường dẫn worker mặc định: cùng thư mục với file thực thi đang chạy.
///
/// # Errors
/// Không xác định được file thực thi hiện tại.
pub fn default_worker_path() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe.with_file_name(WORKER_EXE_NAME))
}

/// Cấu hình supervisor.
#[derive(Debug, Clone)]
pub struct SupervisorConfig {
    /// Đường dẫn `pa-ai-worker`.
    pub worker_exe: PathBuf,
    /// Kế hoạch EP cố định; `None` = tự lập bằng [`auto_plan`] từ adapter worker liệt kê.
    pub plan: Option<Vec<ExecutionProvider>>,
    /// Khoá adapter đã bị chặn từ các lần chạy trước ([`AdapterInfo::key`]).
    pub blocked_adapters: Vec<String>,
    /// Thời gian chờ worker chào sau khi sinh.
    pub hello_timeout: Duration,
    /// Thời gian chờ nạp model (DirectML biên dịch shader lần đầu mất tới vài giây).
    pub load_timeout: Duration,
    /// Thời gian chờ một lần chạy model; quá hạn coi như driver treo (lỗi cứng).
    pub infer_timeout: Duration,
    /// Biến môi trường thêm cho worker (vd. bật thao tác test).
    pub env: Vec<(String, String)>,
}

impl SupervisorConfig {
    /// Cấu hình mặc định cho worker ở `worker_exe`.
    pub fn new(worker_exe: impl Into<PathBuf>) -> Self {
        Self {
            worker_exe: worker_exe.into(),
            plan: None,
            blocked_adapters: Vec::new(),
            hello_timeout: Duration::from_secs(30),
            load_timeout: Duration::from_secs(120),
            infer_timeout: Duration::from_secs(30),
            env: Vec::new(),
        }
    }
}

/// Một lần worker sập (lỗi cứng).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrashRecord {
    /// EP worker đang chạy khi sập.
    pub ep: ExecutionProvider,
    /// Khoá adapter tương ứng (với DirectML), đã được thêm vào danh sách chặn.
    pub adapter_key: Option<String>,
    /// Lý do: loại sự cố, mã thoát, dòng cuối stderr.
    pub reason: String,
}

/// Lỗi của supervisor.
#[derive(Debug, thiserror::Error)]
pub enum AiError {
    /// Không sinh được tiến trình worker (thiếu file, thiếu quyền).
    #[error("không khởi động được pa-ai-worker ({path}): {source}")]
    Spawn {
        /// Đường dẫn worker.
        path: PathBuf,
        /// Lỗi gốc.
        source: io::Error,
    },
    /// Worker khác phiên bản giao thức.
    #[error("pa-ai-worker dùng giao thức {got}, app cần {PROTOCOL_VERSION}")]
    Protocol {
        /// Phiên bản worker báo.
        got: u32,
    },
    /// Worker trả lỗi (worker vẫn sống).
    #[error("worker: {0}")]
    Worker(#[from] WorkerError),
    /// Worker sập trên EP cuối cùng (CPU); yêu cầu sau sẽ sinh worker mới.
    #[error("pa-ai-worker sập trên {ep}: {reason}")]
    Crashed {
        /// EP lúc sập.
        ep: ExecutionProvider,
        /// Lý do.
        reason: String,
    },
    /// Worker trả phản hồi không đúng loại.
    #[error("phản hồi không khớp yêu cầu: {0}")]
    Unexpected(String),
}

/// Kết quả gửi một yêu cầu tới một tiến trình worker.
enum CallError {
    /// Worker chết, treo hoặc pipe đứt; kèm lý do.
    Crashed(String),
}

/// Một tiến trình worker đang chạy.
struct WorkerProc {
    child: Child,
    stdin: ChildStdin,
    frames: Receiver<io::Result<Option<Envelope<Response>>>>,
    stderr_tail: Arc<Mutex<VecDeque<u8>>>,
    hello: Hello,
    next_id: u64,
}

impl WorkerProc {
    /// Sinh worker với `args`, chờ [`Hello`].
    fn spawn(cfg: &SupervisorConfig, args: &[String]) -> Result<Self, SpawnError> {
        let mut cmd = Command::new(&cfg.worker_exe);
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .envs(cfg.env.iter().map(|(k, v)| (k, v)));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            /// Không mở cửa sổ console cho tiến trình con.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(SpawnError::Io)?;
        let stdin = child.stdin.take().expect("stdin piped");
        let mut stdout = child.stdout.take().expect("stdout piped");
        let mut stderr = child.stderr.take().expect("stderr piped");

        let (tx, frames) = mpsc::channel();
        std::thread::Builder::new()
            .name("pa-ai-worker-stdout".into())
            .spawn(move || {
                loop {
                    let frame = read_frame::<Envelope<Response>, _>(&mut stdout);
                    let stop = !matches!(frame, Ok(Some(_)));
                    if tx.send(frame).is_err() || stop {
                        break;
                    }
                }
            })
            .map_err(SpawnError::Io)?;
        let stderr_tail = Arc::new(Mutex::new(VecDeque::with_capacity(STDERR_TAIL_BYTES)));
        let tail = Arc::clone(&stderr_tail);
        std::thread::Builder::new()
            .name("pa-ai-worker-stderr".into())
            .spawn(move || {
                let mut buf = [0u8; 1024];
                while let Ok(n) = stderr.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let mut t = tail.lock().unwrap_or_else(|e| e.into_inner());
                    t.extend(&buf[..n]);
                    let excess = t.len().saturating_sub(STDERR_TAIL_BYTES);
                    t.drain(..excess);
                }
            })
            .map_err(SpawnError::Io)?;

        let mut proc = Self {
            child,
            stdin,
            frames,
            stderr_tail,
            hello: Hello {
                protocol_version: 0,
                worker_version: String::new(),
                ep: ExecutionProvider::Cpu,
                compiled_eps: Vec::new(),
                adapters: Vec::new(),
            },
            next_id: 1,
        };
        match proc.frames.recv_timeout(cfg.hello_timeout) {
            Ok(Ok(Some(Envelope {
                body: Response::Hello(h),
                ..
            }))) => {
                if h.protocol_version != PROTOCOL_VERSION {
                    proc.kill();
                    return Err(SpawnError::Protocol(h.protocol_version));
                }
                proc.hello = h;
                Ok(proc)
            }
            other => {
                let what = match other {
                    Ok(Ok(Some(_))) => "thông điệp đầu tiên không phải Hello".to_string(),
                    Ok(Ok(None)) | Err(RecvTimeoutError::Disconnected) => "thoát trước khi chào".to_string(),
                    Ok(Err(e)) => format!("khung lỗi: {e}"),
                    Err(RecvTimeoutError::Timeout) => "không chào trong thời hạn".to_string(),
                };
                Err(SpawnError::Died(proc.crash_reason(&what)))
            }
        }
    }

    /// Gửi một yêu cầu và chờ phản hồi cùng id trong `timeout`.
    fn call(&mut self, body: Request, timeout: Duration) -> Result<Response, CallError> {
        let id = self.next_id;
        self.next_id += 1;
        if let Err(e) = write_frame(&mut self.stdin, &Envelope { id, body }) {
            return Err(CallError::Crashed(self.crash_reason(&format!("ghi yêu cầu lỗi: {e}"))));
        }
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let what = match self.frames.recv_timeout(left) {
                Ok(Ok(Some(env))) if env.id == id => return Ok(env.body),
                // Phản hồi cũ của yêu cầu đã quá hạn trước đó: bỏ qua.
                Ok(Ok(Some(_))) => continue,
                Ok(Ok(None)) | Err(RecvTimeoutError::Disconnected) => "worker thoát giữa chừng".to_string(),
                Ok(Err(e)) => format!("khung lỗi: {e}"),
                Err(RecvTimeoutError::Timeout) => format!("quá {} s không phản hồi", timeout.as_secs_f32()),
            };
            return Err(CallError::Crashed(self.crash_reason(&what)));
        }
    }

    /// Giết worker (nếu còn sống) rồi dựng lý do: sự cố, mã thoát, dòng cuối stderr.
    fn crash_reason(&mut self, what: &str) -> String {
        // Chờ ngắn để tiến trình vừa abort kịp thoát và stderr kịp đọc hết.
        let deadline = Instant::now() + Duration::from_millis(500);
        let mut status = None;
        while Instant::now() < deadline {
            if let Ok(Some(s)) = self.child.try_wait() {
                status = Some(s);
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if status.is_none() {
            self.kill();
            status = self.child.try_wait().ok().flatten();
        }
        std::thread::sleep(Duration::from_millis(50));
        let tail = {
            let t = self.stderr_tail.lock().unwrap_or_else(|e| e.into_inner());
            String::from_utf8_lossy(&t.iter().copied().collect::<Vec<u8>>()).into_owned()
        };
        let last = tail.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
        let mut reason = what.to_string();
        if let Some(s) = status {
            reason.push_str(&format!("; {s}"));
        }
        if !last.is_empty() {
            reason.push_str(&format!("; stderr: {last}"));
        }
        reason
    }

    /// Giết tiến trình và chờ nó thoát.
    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Xin worker thoát gọn; quá hạn thì giết.
    fn shutdown(mut self) {
        let _ = self.call(Request::Shutdown, Duration::from_secs(2));
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.kill();
    }
}

/// Lỗi khi sinh worker.
enum SpawnError {
    /// Không chạy được file thực thi.
    Io(io::Error),
    /// Worker khác phiên bản giao thức.
    Protocol(u32),
    /// Worker chết hoặc không chào (vd. thiếu DLL của EP); kèm lý do.
    Died(String),
}

/// Trạng thái bên trong (giữ dưới một mutex: một yêu cầu tại một thời điểm).
struct Inner {
    plan: Vec<ExecutionProvider>,
    /// Vị trí EP hiện tại trong `plan`; không vượt quá phần tử cuối (CPU).
    idx: usize,
    worker: Option<WorkerProc>,
    adapters: Vec<AdapterInfo>,
    /// Model đã nạp, để nạp lại sau khi đổi worker.
    loaded: Vec<LoadModel>,
    crashes: Vec<CrashRecord>,
    blocked: Vec<String>,
}

/// Supervisor của `pa-ai-worker`. Rẻ để chia sẻ qua `Arc`; mọi phương thức nhận `&self`.
pub struct Supervisor {
    cfg: SupervisorConfig,
    inner: Mutex<Inner>,
}

impl Supervisor {
    /// Chạy worker ở chế độ `--probe` để lấy danh sách GPU và EP đã biên dịch, lập kế hoạch EP,
    /// rồi sinh worker với EP đầu tiên còn dùng được.
    ///
    /// # Errors
    /// Không chạy được worker, sai phiên bản giao thức, hoặc worker CPU cũng không khởi động được.
    pub fn start(cfg: SupervisorConfig) -> Result<Self, AiError> {
        let probe = WorkerProc::spawn(&cfg, &["--probe".to_string()]).map_err(|e| spawn_error(&cfg, e))?;
        let hello = probe.hello.clone();
        probe.shutdown();
        let plan = cfg
            .plan
            .clone()
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| auto_plan(&hello.adapters, &hello.compiled_eps, &cfg.blocked_adapters));
        let sup = Self {
            inner: Mutex::new(Inner {
                plan,
                idx: 0,
                worker: None,
                adapters: hello.adapters,
                loaded: Vec::new(),
                crashes: Vec::new(),
                blocked: cfg.blocked_adapters.clone(),
            }),
            cfg,
        };
        sup.ensure_worker(&mut sup.lock())?;
        Ok(sup)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Ghi nhận EP hiện tại vừa làm worker sập; chặn adapter (nếu là GPU) và chuyển sang EP kế
    /// tiếp, trừ khi đã ở EP cuối (CPU).
    fn record_crash(&self, inner: &mut Inner, reason: String) {
        let ep = inner.plan[inner.idx];
        let adapter_key = match ep {
            ExecutionProvider::DirectMl { device_id } => inner
                .adapters
                .iter()
                .find(|a| a.index == device_id)
                .map(AdapterInfo::key),
            ExecutionProvider::CoreMl => Some("coreml".to_string()),
            ExecutionProvider::Cpu => None,
        };
        if let Some(k) = &adapter_key
            && !inner.blocked.contains(k)
        {
            inner.blocked.push(k.clone());
        }
        inner.crashes.push(CrashRecord {
            ep,
            adapter_key,
            reason,
        });
        inner.worker = None;
        if inner.idx + 1 < inner.plan.len() {
            inner.idx += 1;
        }
    }

    /// Bảo đảm có worker đang chạy: sinh theo EP hiện tại, nạp lại model; sập thì hạ EP và thử
    /// tiếp. Trả lỗi khi EP cuối (CPU) cũng không lên được.
    fn ensure_worker(&self, inner: &mut Inner) -> Result<(), AiError> {
        while inner.worker.is_none() {
            let ep = inner.plan[inner.idx];
            let on_last = inner.idx + 1 == inner.plan.len();
            let args = ["--ep".to_string(), ep.to_arg()];
            let mut proc = match WorkerProc::spawn(&self.cfg, &args) {
                Ok(p) => p,
                Err(SpawnError::Died(reason)) => {
                    self.record_crash(inner, reason.clone());
                    if on_last {
                        return Err(AiError::Crashed { ep, reason });
                    }
                    continue;
                }
                Err(e) => return Err(spawn_error(&self.cfg, e)),
            };
            let mut replay_failed = None;
            for lm in &inner.loaded {
                match proc.call(Request::LoadModel(lm.clone()), self.cfg.load_timeout) {
                    Ok(_) => {}
                    Err(CallError::Crashed(r)) => {
                        replay_failed = Some(r);
                        break;
                    }
                }
            }
            match replay_failed {
                None => inner.worker = Some(proc),
                Some(reason) => {
                    self.record_crash(inner, reason.clone());
                    if on_last {
                        return Err(AiError::Crashed { ep, reason });
                    }
                }
            }
        }
        Ok(())
    }

    /// Gửi yêu cầu; worker sập thì hạ EP, nạp lại model và gửi lại đúng yêu cầu này.
    fn request(&self, req: &Request, timeout: Duration) -> Result<Response, AiError> {
        let mut inner = self.lock();
        loop {
            self.ensure_worker(&mut inner)?;
            let ep = inner.plan[inner.idx];
            let on_last = inner.idx + 1 == inner.plan.len();
            let worker = inner.worker.as_mut().expect("ensure_worker vừa sinh worker");
            match worker.call(req.clone(), timeout) {
                Ok(Response::Error(e)) => return Err(AiError::Worker(e)),
                Ok(r) => return Ok(r),
                Err(CallError::Crashed(reason)) => {
                    self.record_crash(&mut inner, reason.clone());
                    if on_last {
                        return Err(AiError::Crashed { ep, reason });
                    }
                }
            }
        }
    }

    /// Nạp model (giữ lại để tự nạp lại khi đổi worker). Nạp lại cùng tên thì thay bản cũ.
    ///
    /// # Errors
    /// Worker không mở được model kể cả trên CPU, hoặc sập trên CPU.
    pub fn load_model(&self, req: LoadModel) -> Result<ModelInfo, AiError> {
        match self.request(&Request::LoadModel(req.clone()), self.cfg.load_timeout)? {
            Response::ModelLoaded(info) => {
                let mut inner = self.lock();
                inner.loaded.retain(|m| m.model != req.model);
                inner.loaded.push(req);
                Ok(info)
            }
            other => Err(AiError::Unexpected(format!("{other:?}"))),
        }
    }

    /// Chạy model đã nạp.
    ///
    /// # Errors
    /// Sai đầu vào, lỗi ONNX Runtime, hoặc worker sập trên CPU.
    pub fn infer(&self, req: InferBatch) -> Result<InferOutput, AiError> {
        match self.request(&Request::InferBatch(req), self.cfg.infer_timeout)? {
            Response::Inferred(out) => Ok(out),
            other => Err(AiError::Unexpected(format!("{other:?}"))),
        }
    }

    /// Giải phóng model.
    ///
    /// # Errors
    /// Worker sập trên CPU.
    pub fn unload(&self, model: &str) -> Result<(), AiError> {
        self.lock().loaded.retain(|m| m.model != model);
        match self.request(
            &Request::Unload {
                model: model.to_string(),
            },
            self.cfg.load_timeout,
        )? {
            Response::Unloaded => Ok(()),
            other => Err(AiError::Unexpected(format!("{other:?}"))),
        }
    }

    /// Trạng thái worker.
    ///
    /// # Errors
    /// Worker sập trên CPU.
    pub fn health(&self) -> Result<HealthInfo, AiError> {
        match self.request(&Request::Health, self.cfg.infer_timeout)? {
            Response::Health(h) => Ok(h),
            other => Err(AiError::Unexpected(format!("{other:?}"))),
        }
    }

    /// Chỉ cho test: bảo worker hiện tại `abort()` (cần [`crate::protocol::TEST_OPS_ENV`] trong
    /// [`SupervisorConfig::env`]). Supervisor xử lý như driver sập.
    ///
    /// # Errors
    /// Như mọi yêu cầu; với worker bật thao tác test, luôn là sập rồi chạy lại trên EP sau.
    pub fn test_abort(&self) -> Result<Response, AiError> {
        self.request(&Request::TestAbort, self.cfg.infer_timeout)
    }

    /// EP worker hiện tại đang chạy.
    pub fn current_ep(&self) -> ExecutionProvider {
        let inner = self.lock();
        inner.plan[inner.idx]
    }

    /// Kế hoạch EP đầy đủ.
    pub fn plan(&self) -> Vec<ExecutionProvider> {
        self.lock().plan.clone()
    }

    /// GPU worker liệt kê lúc khởi động.
    pub fn adapters(&self) -> Vec<AdapterInfo> {
        self.lock().adapters.clone()
    }

    /// Các lần worker sập từ lúc khởi động.
    pub fn crashes(&self) -> Vec<CrashRecord> {
        self.lock().crashes.clone()
    }

    /// Danh sách chặn hiện tại (ban đầu + adapter mới làm sập); tầng app nên lưu lại để lần sau
    /// không thử lại.
    pub fn blocked_adapters(&self) -> Vec<String> {
        self.lock().blocked.clone()
    }

    /// Đường dẫn worker đang dùng.
    pub fn worker_exe(&self) -> &Path {
        &self.cfg.worker_exe
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        let worker = self.lock().worker.take();
        if let Some(w) = worker {
            w.shutdown();
        }
    }
}

/// Đổi [`SpawnError`] (lúc probe hoặc khi không còn EP thay thế) sang [`AiError`].
fn spawn_error(cfg: &SupervisorConfig, e: SpawnError) -> AiError {
    match e {
        SpawnError::Io(source) => AiError::Spawn {
            path: cfg.worker_exe.clone(),
            source,
        },
        SpawnError::Protocol(got) => AiError::Protocol { got },
        SpawnError::Died(reason) => AiError::Crashed {
            ep: ExecutionProvider::Cpu,
            reason,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_worker_is_spawn_error() {
        let cfg = SupervisorConfig::new("D:/không có/pa-ai-worker.exe");
        assert!(matches!(Supervisor::start(cfg), Err(AiError::Spawn { .. })));
    }
}
