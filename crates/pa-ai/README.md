# crates/pa-ai

Phía tiến trình chính của AI ([ADR-02](../../docs/design/01-architecture.md)). Inference chạy trong tiến trình con [`pa-ai-worker`](../pa-ai-worker/) để lỗi driver GPU chỉ làm sập worker, không sập app. Crate này **không** link ONNX Runtime.

## Cấu trúc

| Đường dẫn | Vai trò |
| --- | --- |
| `src/lib.rs` | Export công khai, tài liệu tổng quan |
| `src/protocol.rs` | Giao thức RPC: khung `u32 LE` độ dài + MessagePack (`write_frame`/`read_frame`, tối đa 64 MiB), `Request` (`Health`, `LoadModel`, `InferBatch`, `Unload`, `Shutdown`, `TestAbort`), `Response`, `Hello`, `ExecutionProvider` (`cpu`/`dml:N`/`coreml`), `AdapterInfo`, tensor `f32`/`u8`/`i64` inline hoặc qua file tạm, `PROTOCOL_VERSION` |
| `src/plan.rs` | `auto_plan`: GPU rời qua DirectML (VRAM lớn trước) → CPU trên Windows, CoreML → CPU trên macOS. Bỏ GPU tích hợp (Intel < 2 GB, hãng khác < 1 GB VRAM riêng), adapter phần mềm và adapter trong danh sách chặn |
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

- `serde`, `rmp-serde` (MIT, MessagePack), `thiserror`. Không có `ort`.

## Kiểm tra

```powershell
$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
cargo test -p pa-ai             # giao thức, kế hoạch EP
cargo test -p pa-ai-worker      # supervisor + worker thật (xem README của pa-ai-worker)
```
