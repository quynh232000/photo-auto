//! `pa-ai`: phía tiến trình chính của AI (ADR-02).
//!
//! Inference chạy trong tiến trình con `pa-ai-worker` (Rust + `ort`) để lỗi driver GPU chỉ làm
//! sập worker, không sập app. Crate này **không** link ONNX Runtime; nó chứa:
//!
//! | Module | Nội dung |
//! |---|---|
//! | `protocol` | giao thức RPC: khung độ dài + MessagePack, [`Request`]/[`Response`], [`ExecutionProvider`], tensor |
//! | `plan` | [`auto_plan`]: GPU rời qua DirectML → CPU (Windows), CoreML → CPU (macOS); bỏ GPU tích hợp, adapter phần mềm, adapter bị chặn |
//! | `supervisor` | [`Supervisor`]: sinh worker, xử lý lỗi cứng (hạ EP, chặn adapter, nạp lại model, chạy lại yêu cầu dở) |
//!
//! Sau này thêm: registry model pack (05 §8), tiền/hậu xử lý thuần Rust (YuNet, embedding, độ nét).
//!
//! ```no_run
//! use pa_ai::{LoadModel, Supervisor, SupervisorConfig, default_worker_path};
//! let sup = Supervisor::start(SupervisorConfig::new(default_worker_path()?))?;
//! let info = sup.load_model(LoadModel { model: "yunet".into(), path: "D:/dev/models/yunet.onnx".into() })?;
//! println!("chạy trên {} (hạ cấp: {:?})", info.ep, info.fallback_reason);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod plan;
pub mod protocol;
mod supervisor;

pub use plan::{auto_plan, is_discrete};
pub use protocol::{
    AdapterInfo, DType, ExecutionProvider, HealthInfo, Hello, InferBatch, InferOutput, IoSpec, LoadModel, ModelInfo,
    NamedTensor, Request, Response, Tensor, TensorData, TensorSource, WorkerError, WorkerErrorKind,
};
pub use supervisor::{AiError, CrashRecord, Supervisor, SupervisorConfig, WORKER_EXE_NAME, default_worker_path};
