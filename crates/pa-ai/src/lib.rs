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
//! | `models` | registry model (05 §8): [`ModelSpec`], [`YUNET`], [`CLIP_VIT_B32`], tìm file + kiểm SHA-256 |
//! | `face` | tiền/hậu xử lý YuNet: [`yunet_input`], [`decode_yunet`], [`Face`] (toạ độ chuẩn hoá 0..1) |
//! | `embedding` | tiền xử lý CLIP, chuẩn hoá L2, lưu f16 ([`to_f16_bytes`]), [`cosine`] |
//! | `quality` | chỉ số không cần model: độ nét lưới 4×4, mờ chuyển động, cháy/đen, độ nét trên mặt |
//! | `analyzer` | [`prepare`] (CPU) + [`Analyzer::analyze`] (worker): phân tích một ảnh cho culling |
//!
//! ```no_run
//! use pa_ai::{LoadModel, Supervisor, SupervisorConfig, default_worker_path};
//! let sup = Supervisor::start(SupervisorConfig::new(default_worker_path()?))?;
//! let info = sup.load_model(LoadModel { model: "yunet".into(), path: "D:/dev/models/yunet.onnx".into() })?;
//! println!("chạy trên {} (hạ cấp: {:?})", info.ep, info.fallback_reason);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod analyzer;
mod embedding;
mod face;
mod models;
mod plan;
pub mod protocol;
mod quality;
mod resize;
mod supervisor;

pub use analyzer::{AnalysisTimings, AnalyzeError, Analyzer, PhotoAnalysis, Prepared, prepare};
pub use embedding::{CLIP_EDGE, clip_input, cosine, from_f16_bytes, l2_normalize, to_f16_bytes};
pub use face::{DEFAULT_SCORE_THRESHOLD, DecodeError, Face, YUNET_EDGE, YunetInput, decode_yunet, yunet_input};
pub use models::{CLIP_VIT_B32, CULLING_MODELS, ModelError, ModelSpec, YUNET, resolve_model, sha256_file, verify};
pub use quality::{FACE_CROP_EDGE, GlobalQuality, SHARPNESS_EDGE, face_sharpness, global_quality, luma};

pub use plan::{auto_plan, is_discrete};
pub use protocol::{
    AdapterInfo, DType, ExecutionProvider, HealthInfo, Hello, InferBatch, InferOutput, IoSpec, LoadModel, ModelInfo,
    NamedTensor, Request, Response, Tensor, TensorData, TensorSource, WorkerError, WorkerErrorKind,
};
pub use supervisor::{AiError, CrashRecord, Supervisor, SupervisorConfig, WORKER_EXE_NAME, default_worker_path};
