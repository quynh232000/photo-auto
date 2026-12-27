# crates/pa-ai

Phía tiến trình chính của AI ([ADR-02](../../docs/design/01-architecture.md)). Inference chạy trong tiến trình con [`pa-ai-worker`](../pa-ai-worker/) để lỗi driver GPU chỉ làm sập worker, không sập app. Crate này **không** link ONNX Runtime.

## Cấu trúc

| Đường dẫn | Vai trò |
| --- | --- |
| `src/lib.rs` | Export công khai, tài liệu tổng quan |
| `src/protocol.rs` | Giao thức RPC: khung `u32 LE` độ dài + MessagePack (`write_frame`/`read_frame`, tối đa 64 MiB), `Request` (`Health`, `LoadModel`, `InferBatch`, `Unload`, `Shutdown`, `TestAbort`), `Response`, `Hello`, `ExecutionProvider` (`cpu`/`dml:N`/`coreml`), `AdapterInfo`, tensor `f32`/`u8`/`i64` (khối byte little-endian) inline hoặc qua file tạm, `PROTOCOL_VERSION` (hiện là 2) |
| `src/plan.rs` | `auto_plan`: GPU rời qua DirectML (VRAM lớn trước) → CPU trên Windows, CoreML → CPU trên macOS. Bỏ GPU tích hợp (Intel < 2 GB, hãng khác < 1 GB VRAM riêng), adapter phần mềm và adapter trong danh sách chặn |
| `src/models.rs` | Registry model (05 §8): `YUNET`, `FACE_LANDMARKER`, `FACE_BLENDSHAPES`, `IMAGE_EMBEDDING`, `SKIN_SEGMENTER`, `FACE_IDENTITY`, `INPAINTER`; tìm file, kiểm kích thước + SHA-256; `model_ref` = `tên@version` |
| `src/face.rs` | YuNet: dựng đầu vào 640×640, giải mã khung mặt + 5 điểm mốc, lọc trùng; toạ độ chuẩn hoá 0..1 |
| `src/landmark.rs` | Face Landmarker v2 (MediaPipe): cắt mặt xoay thẳng 256 px theo lô, 478 điểm, 146 điểm → 52 blendshape → `Eyes` (`blink`, `lookDown`, `squint`, cười, `presence`) |
| `src/embedding.rs` | Embedding ảnh (MobileNetV3): dựng đầu vào 224×224, chuẩn hoá L2, lưu f16, cosine |
| `src/skin.rs` | Tìm da (MediaPipe selfie multiclass 256×256): cả ảnh một lượt, cộng một lượt quanh mỗi mặt (tối đa 16) cho rõ viền; `SkinCoverage::at` cho xác suất da tại một điểm |
| `src/identity.rs` | Nhận diện khuôn mặt (AuraFace): cắt thẳng mặt 112×112 theo 5 điểm mốc, vector 512 chiều; mặt nào đủ lớn, đủ thẳng |
| `src/people.rs` | `find_person`: gom mặt rõ thành từng người rồi gán mặt khó, tôn trọng mặt người dùng đã xác nhận hoặc bỏ ra |
| `src/inpaint.rs` | LaMa: dựng tensor ảnh và mask 512×512 (`INPAINT_EDGE`), đọc ảnh kết quả |
| `src/quality.rs` | Số đo thô không cần model: độ nét (lưới 4×4, P90), mờ chuyển động, cháy/đen, độ nét từng mặt |
| `src/resize.rs` | Thu ảnh bằng SIMD (`fast_image_resize`), dùng nội bộ |
| `src/analyzer.rs` | `prepare` (CPU, song song được) + `Analyzer::analyze` (qua worker): phân tích trọn một ảnh; `Analyzer::embed` chỉ tính embedding; `Analyzer::segment_skin` tìm vùng da, `Analyzer::identify` tính vector khuôn mặt, `Analyzer::inpaint` dựng lại phần ảnh bị che; ba model này chỉ nạp ở lần gọi đầu |
| `src/supervisor.rs` | `Supervisor`: chạy worker `--probe` lấy GPU, lập kế hoạch, sinh worker. Lỗi cứng (worker chết, quá hạn, pipe đứt) → ghi `CrashRecord` kèm dòng cuối stderr, chặn adapter, sinh worker với EP kế tiếp, nạp lại model, chạy lại yêu cầu dở. Sập trên CPU thì trả `AiError::Crashed`, yêu cầu sau sinh worker CPU mới |

## Dùng

```rust
use pa_ai::{LoadModel, Supervisor, SupervisorConfig, default_worker_path};
let mut cfg = SupervisorConfig::new(default_worker_path()?); // pa-ai-worker(.exe) cạnh app
cfg.blocked_adapters = saved_blocklist;                       // từ lần chạy trước
let sup = Supervisor::start(cfg)?;
let info = sup.load_model(LoadModel { model: "yunet".into(), path: model_path })?;
// ... sup.infer(...), rồi lưu sup.blocked_adapters() cho lần sau
```

API chặn (blocking), một yêu cầu tại một thời điểm (lớp tài nguyên `gpu` có một hàng đợi, 05 §9): gọi từ luồng job, không gọi trong luồng async.

## Phụ thuộc

- `serde`, `rmp-serde` (MIT, MessagePack), `thiserror`; `image` (không codec), `fast_image_resize` (MIT/Apache-2.0), `half`, `sha2`. Không có `ort`.

## Kiểm tra

```powershell
$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
cargo test -p pa-ai             # giao thức, kế hoạch EP
cargo test -p pa-ai-worker      # supervisor + worker thật (xem README của pa-ai-worker)
```
