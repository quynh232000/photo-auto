# Spike D4 — ort-ep

**Kiểm chứng:** chạy model AI bằng Rust + `ort` (ONNX Runtime) trên GPU qua DirectML (cả GPU tích hợp lẫn GPU rời), CUDA và CPU. Đây là nền móng của `pa-ai-worker` ([ADR-02](../../docs/design/01-architecture.md)).

**Tiêu chí** ([03-planning](../../docs/design/03-planning.md), D4):
1. Kết quả trên GPU khớp CPU: sai lệch tensor < 1e-3.
2. GPU lỗi thì tự hạ xuống CPU, không làm app dừng.
3. Ghi lại tốc độ (ảnh/giây).

## Trong folder này

| File | Vai trò |
|---|---|
| `Cargo.toml` | Crate độc lập. `ort` 2.0.0-rc.15, feature `directml` (mặc định), `cuda` (bật khi đã cập nhật driver NVIDIA) |
| `src/main.rs` | Điều phối. Tiến trình cha sinh **một tiến trình con cho mỗi EP** và giám sát mã thoát (mô hình `pa-ai-worker`). Tiến trình con mở session (kèm hạ cấp về CPU), chạy đo, ghi kết quả ra thư mục tạm. Cha so với CPU và ghi báo cáo |
| `src/models.rs` | Tiền xử lý và hậu xử lý của YuNet (giải mã khung mặt, NMS) và CLIP (resize, cắt, chuẩn hoá) |
| `src/images.rs` | Nạp ảnh thử: đổi ảnh làm việc f16 của D3 thành ảnh sRGB 8-bit, cạnh dài 2048 px |
| `results/` | Báo cáo đo (`ort-ep-<nhãn>.md`) |

**Phụ thuộc bên ngoài (không nằm trong repo):**
- Model trong `D:\dev\models`:
  - `face_detection_yunet_2023mar.onnx`: OpenCV Zoo, MIT;
  - `clip-vit-b32-vision.onnx`: `Xenova/clip-vit-base-patch32`, MIT.
- Ảnh thử trong `D:\dev\cache\d3-working`, do `raw-decode --export-working` sinh ra.

## Cách chạy

```powershell
$env:CARGO_TARGET_DIR = 'D:\dev\target\ort-ep'
cargo build --release                         # lần đầu tự tải ONNX Runtime bản DirectML
& D:\dev\target\ort-ep\release\ort-ep.exe --label <ngày>-<máy> --out results
# chỉ một số EP:  --eps cpu,dml:1
# CUDA (cần CUDA 13 runtime + cuDNN 9, xem dưới):  cargo build --release --features cuda   rồi  --eps cpu,cuda
```

Danh sách EP mặc định:
- `cpu`, `dml:0`, `dml:1`, `cuda`;
- `dml:7`: thiết bị không tồn tại, cố ý đưa vào để kiểm tra đường hạ cấp về CPU.

## Kết quả

Báo cáo: [results/ort-ep-2026-12-13-win-i5-10300h.md](results/ort-ep-2026-12-13-win-i5-10300h.md). Máy dev: i5-10300H 4C/8T, Intel UHD (DXGI #0) + GTX 1650 Ti 4 GB (DXGI #1), 40 ảnh thật, ort 2.0.0-rc.15 / ONNX Runtime 1.31.

| EP | YuNet (ms, trung vị) | CLIP ViT-B/32 (ms) | **Thông lượng pipeline** (ảnh/s) | Khớp CPU |
|---|---:|---:|---:|---|
| CPU | 11,0 | 51,5 | **14,4** | (gốc) |
| DirectML #1, GTX 1650 Ti | 6,5 | 15,1 | **25,5** | max \|Δ\| 6,7e-6 (YuNet) / 2,0e-5 (CLIP), cosine ≥ 0,999999, 34 → 34 mặt ✅ |
| DirectML #0, Intel UHD | — | — | **sập tiến trình** | — |
| CUDA | — | — | hạ cấp CPU (thiếu CUDA 13 runtime, xem dưới) | — |
| DirectML #7 (không tồn tại) | — | — | hạ cấp CPU ✅ | — |

"Thông lượng pipeline" là số đo thật cả chuỗi: tiền xử lý song song (rayon, 8 luồng) đẩy vào hàng đợi, luồng chính chạy YuNet + giải mã + NMS rồi CLIP. Không tính bước đọc preview 2048 px (D1: nhập 59,7 ảnh/s).

**Đánh giá theo tiêu chí:**
1. **Khớp CPU ✅.** DirectML trên GTX 1650 Ti lệch tối đa 2e-5, nhỏ hơn ngưỡng 1e-3 khoảng 50 lần. Số mặt giống hệt.
2. **Hạ cấp ✅, nhưng có hai loại lỗi rất khác nhau:**
   - *Lỗi mềm* (thiết bị không có, thiếu EP): ORT trả lỗi khi mở session, code bắt được và mở lại trên CPU ngay trong tiến trình.
   - *Lỗi cứng*: DirectML trên **Intel UHD** làm **sập cả tiến trình** (`LLVM ERROR: SPIRV internal error: Invalid magic number`, exit 1, lặp lại 3/3 lần chạy). Đây là abort trong code native của driver, Rust không bắt được. Chỉ chạy trong tiến trình con mới sống sót được. Đây là bằng chứng trực tiếp cho [ADR-02](../../docs/design/01-architecture.md): inference phải nằm trong `pa-ai-worker` tách biệt, có giám sát.
3. **Tốc độ ✅.** Ngân sách "phân tích culling ≥ 10 ảnh/s" (đặt cho RTX 3050) đã đạt ngay trên máy dev: 25,5 ảnh/s với GPU rời, 14,4 ảnh/s chỉ với CPU.

**Phát hiện khác:**
- **Tiền xử lý là nút cổ chai.** Chạy 1 luồng, tiền xử lý tốn ~84 ms/ảnh (resize từ 2048 px), nhiều hơn cả hai model cộng lại trên GPU (~22 ms). Chạy tuần tự chỉ đạt 6,9–8,7 ảnh/s. Bắt buộc pipeline + song song. Có thể giảm thêm bằng cách resize từ ảnh nhúng nhỏ hoặc dùng `fast_image_resize`.
- **CLIP batch 8 trên DirectML chậm hơn batch 1** (46,7 so với 15,1 ms/ảnh; lần chạy trước 42,6 so với 14,5). Trên CPU batch 8 nhanh hơn (33 so với 51 ms). Với DirectML nên dùng batch 1 hoặc model có kích thước batch cố định.
- **Mở session DirectML tốn 0,3–1,3 s** (lần đầu 1,3 s để biên dịch shader YuNet, các lần sau ~0,3 s), CPU ~20 ms. Worker nên mở session một lần rồi giữ lại, không mở theo từng job.
- **Thứ tự DXGI:** #0 là GPU tích hợp, #1 là GPU rời, #2 là Microsoft Basic Render Driver (phần mềm). `device_id` mặc định 0 sẽ chọn nhầm Intel trên laptop Optimus. Worker phải liệt kê adapter và **ưu tiên GPU rời** (giống quyết định GPU của ADR-09), đồng thời bỏ qua Basic Render Driver.

**Hệ quả cho thiết kế `pa-ai-worker`:**
- Chọn EP theo thứ tự (MVP): GPU rời qua DirectML → CPU. GPU tích hợp Intel **không** dùng mặc định cho AI; chỉ bật khi đã chạy thử thành công.
- Chạy thử EP ở lần đầu (probe trong tiến trình con, chạy 1 ảnh mẫu so với golden). Nếu sập hoặc lệch thì ghi vào danh sách chặn theo `adapter + driver version`, lần sau dùng CPU luôn.
- Supervisor: worker chết bất thường thì khởi động lại với EP kế tiếp, job đang làm dở được xếp lại.

**Còn mở:**
- **CUDA: hoãn sang giai đoạn tính năng AI nặng (quyết định 2026-12-13).** Đã cập nhật driver NVIDIA Studio 621.47 và build `--features cuda`, nhưng `onnxruntime_providers_cuda.dll` (94 MB) còn cần CUDA 13 runtime: `cublasLt64_13.dll`, cuBLAS, cuDNN 9. Bộ này không có trong driver, nặng ~1–1,5 GB nếu đóng gói kèm app. Model culling nhỏ đã vượt ngân sách bằng DirectML (18 MB), nên MVP không dùng CUDA. CUDA sẽ được đánh giá lại như một gói tải thêm cho máy NVIDIA khi có model nặng (matting, inpainting): cài CUDA Toolkit 13 + cuDNN 9 rồi chạy `--features cuda --eps cpu,cuda,dml:1`.
- CoreML: đo ở D5 trên Mac.
- DirectML đang ở chế độ bảo trì: Phase 1+ cần đánh giá Windows ML / OpenVINO EP cho GPU Intel (có thể cứu được trường hợp Intel UHD bị sập ở trên).

