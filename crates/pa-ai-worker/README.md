# crates/pa-ai-worker

Tiến trình con chạy inference ONNX Runtime ([ADR-02](../../docs/design/01-architecture.md)). Supervisor ở [`pa-ai`](../pa-ai/) sinh và giám sát tiến trình này; lỗi driver GPU (vd. DirectML trên Intel UHD abort ở spike D4) chỉ làm chết worker.

```text
pa-ai-worker --ep <cpu|dml:N|coreml>   vòng lặp RPC trên stdin/stdout
pa-ai-worker --probe                   gửi Hello (GPU theo thứ tự DXGI, EP đã biên dịch) rồi thoát
```

stdout chỉ chứa khung giao thức; log ghi stderr. Mở model trên EP được giao; lỗi mềm (thiết bị không có, EP không khởi tạo được) thì mở lại trên CPU và báo `fallback_reason`. Session được giữ theo tên model (DirectML mất 0,3–2 s để mở).

## Cấu trúc

| Đường dẫn | Vai trò |
| --- | --- |
| `src/main.rs` | Đọc tham số, gửi `Hello`, vòng lặp đọc yêu cầu / ghi phản hồi, thoát gọn khi `Shutdown` hoặc pipe đóng |
| `src/session.rs` | `Worker`: môi trường ORT, mở session (DirectML: tắt memory pattern, chạy tuần tự, `error_on_failure`), hạ về CPU khi lỗi mềm, đổi tensor giao thức ↔ `ort` (inline hoặc file little-endian, kiểm kích thước), `TestAbort` khi có `PA_AI_WORKER_TEST_OPS` |
| `src/adapters.rs` | Liệt kê GPU qua DXGI (tên, vendor/device id, VRAM riêng, cờ phần mềm); chỉ đọc mô tả, không tạo thiết bị |
| `examples/analyze_bench.rs` | Đo thông lượng phân tích trên một thư mục JPEG (`--max`, `--threads`, `--cpu`) |
| `tests/analyzer.rs` | `Analyzer` với các model culling thật: embedding, sập giả lập, kết quả giữ nguyên sau khi hạ về CPU (bỏ qua nếu thiếu model) |
| `tests/supervisor.rs` | Test tích hợp `Supervisor` + worker thật: probe, sập cứng giả lập → hạ EP → chạy lại → phục hồi; với YuNet thật (`PA_AI_MODELS`, mặc định `D:\dev\models`, bỏ qua nếu thiếu) so kết quả GPU và CPU sau khi hạ EP |

## Phụ thuộc

- `ort` **=2.0.0-rc.15** (ONNX Runtime 1.31, bản đã kiểm ở spike D4), feature `directml` trên Windows, `coreml` trên macOS. Lần build đầu tự tải binary ORT; `DirectML.dll` được chép cạnh exe (cần đóng gói kèm app).
- `windows` (DXGI), `pa-ai` (giao thức).

## Kiểm tra

```powershell
$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
cargo test -p pa-ai-worker -- --nocapture
```

Thông lượng phân tích (release, máy dev, 349 preview 1616×1080, giải mã JPEG + tiền xử lý + YuNet + CLIP):

| Thiết bị | 1 luồng | 2 luồng | 3 luồng |
| --- | --- | --- | --- |
| DirectML, GTX 1650 Ti | 9,3 ảnh/s | 16,2 ảnh/s | 16,4 ảnh/s |
| CPU | – | – | 7,3 ảnh/s |

Thêm Face Landmarker v2 + blendshape (2026-12-20, cùng bộ ảnh, 2 luồng, 934 mặt có kết quả mắt, ~2,7 mặt/ảnh): **DirectML 15,7 ảnh/s**, CPU 8,5 ảnh/s. Phần mắt ~48 ms/ảnh trên DirectML. Landmarker chạy lô cố định 4 mặt (đệm 0): để cỡ lô đổi theo số mặt thì DirectML chậm gấp ~2.

Thay CLIP bằng MobileNetV3 (2026-12-24, cùng bộ ảnh, 2 luồng): **DirectML 18,3 ảnh/s**, CPU 14,4 ảnh/s (150 ảnh đầu); embedding ~7 ms/ảnh trên DirectML, ~11 ms trên CPU.

Số đo khác trên máy dev (i5-10300H, Intel UHD + GTX 1650 Ti, 2026-12-20): kế hoạch tự động `[DirectML #1, CPU]` (bỏ Intel UHD và Basic Render Driver); mở YuNet trên DirectML ~2,1 s (bản debug, gồm biên dịch shader); sau khi giả lập sập, worker CPU nạp lại YuNet và kết quả lệch tối đa 4,3e-6 so với DirectML.
