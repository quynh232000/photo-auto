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
//! | `models` | registry model (05 §8): [`ModelSpec`], [`YUNET`], [`FACE_LANDMARKER`], [`FACE_BLENDSHAPES`], [`IMAGE_EMBEDDING`], tìm file + kiểm SHA-256 |
//! | `face` | tiền/hậu xử lý YuNet: [`yunet_input`], [`decode_yunet`], [`Face`] (toạ độ chuẩn hoá 0..1) |
//! | `landmark` | Face Landmarker v2: [`mesh_batch`] (cắt mặt xoay thẳng 256 px, theo lô), [`decode_mesh`], [`blendshape_input`], [`decode_blendshapes`] → [`Eyes`] |
//! | `embedding` | tiền xử lý embedding ảnh, chuẩn hoá L2, lưu f16 ([`to_f16_bytes`]), [`cosine`] |
//! | `skin` | tách da cho công cụ làm mịn da: khung cả ảnh + từng mặt cho [`SKIN_SEGMENTER`], ghép thành [`SkinCoverage`]; tách người cho công cụ bóp eo |
//! | `inpaint` | vào/ra của [`INPAINTER`] (LaMa), model dựng lại vùng ảnh bị che cho công cụ xoá vật thể |
//! | `identity` | cắt thẳng khuôn mặt cho [`FACE_IDENTITY`], vector để nhận ra cùng một người; chọn mặt đủ rõ |
//! | `people` | [`find_person`]: tìm mọi mặt của một người trong cả bộ ảnh, theo những gì người dùng đã xác nhận |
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
mod identity;
mod inpaint;
mod landmark;
mod models;
mod people;
mod plan;
pub mod protocol;
mod quality;
mod resize;
mod skin;
mod supervisor;

pub use analyzer::{AnalysisTimings, AnalyzeError, Analyzer, MAX_MESH_FACES, PhotoAnalysis, Prepared, prepare};
pub use embedding::{cosine, embedding_input, from_f16_bytes, l2_normalize, to_f16_bytes};
pub use face::{DEFAULT_SCORE_THRESHOLD, DecodeError, Face, YUNET_EDGE, YunetInput, decode_yunet, yunet_input};
pub use identity::{clearly_seen, identifiable};
pub use inpaint::INPAINT_EDGE;
pub use landmark::{
    BLENDSHAPE_SUBSET, BLENDSHAPES, BLENDSHAPES_OUTPUT, CROP_SCALE, Eyes, LANDMARKS_OUTPUT, MESH_EDGE, MIN_FACE_PX,
    MeshBatch, MeshResult, POINTS, PRESENCE_OUTPUT, blendshape_input, decode_blendshapes, decode_mesh, mesh_batch,
    mesh_eligible,
};
pub use models::{
    CULLING_MODELS, FACE_BLENDSHAPES, FACE_IDENTITY, FACE_LANDMARKER, IMAGE_EMBEDDING, INPAINTER, ModelError,
    ModelSpec, SKIN_SEGMENTER, YUNET, resolve_model, sha256_file, verify,
};
pub use people::{FaceVector, KnownPerson, PersonFaces, SAME_PERSON, find_person};
pub use quality::{FACE_CROP_EDGE, GlobalQuality, SHARPNESS_EDGE, face_sharpness, global_quality, luma};

pub use skin::{MAX_SKIN_FACES, PERSON_EDGE, SkinCoverage};

pub use plan::{auto_plan, is_discrete};
pub use protocol::{
    AdapterInfo, DType, ExecutionProvider, HealthInfo, Hello, InferBatch, InferOutput, IoSpec, LoadModel, ModelInfo,
    NamedTensor, Request, Response, Tensor, TensorData, TensorSource, WorkerError, WorkerErrorKind,
};
pub use supervisor::{AiError, CrashRecord, Supervisor, SupervisorConfig, WORKER_EXE_NAME, default_worker_path};
