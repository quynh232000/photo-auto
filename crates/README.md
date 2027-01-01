# crates/

Cargo workspace của core Rust. Mỗi crate là một thư mục `pa-<tên>/` có `Cargo.toml` (kế thừa `[workspace.package]` và `[workspace.lints]` từ `Cargo.toml` gốc) và `README.md` riêng.

| Crate          | Trách nhiệm                                                                              | ADR            |
| -------------- | ---------------------------------------------------------------------------------------- | -------------- |
| [pa-raw](pa-raw/) | FFI LibRaw (chỉ `unpack`, API đường dẫn UTF-16), metadata, ảnh nhúng, mặt phẳng CFA, gộp điểm cho ảnh làm việc. **Đã có**; demosaic full-size ở Phase 2 | ADR-12 |
| [pa-color](pa-color/) | đặc tả + bản CPU của pipeline màu, LUT 3D nướng sẵn 65³, ΔE2000. **Đã có** (bước 0–10, 12) | ADR-03, ADR-05 |
| [pa-catalog](pa-catalog/) | SQLite (sqlx, WAL), migration, dự án/nguồn/ảnh/cờ/sao/nhãn, recipe + lịch sử. **Đã có** (schema v1) | ADR-04 |
| [pa-jobs](pa-jobs/) | hàng đợi job bền vững (bảng `job` trong catalog), lập lịch theo lớp IO/CPU/GPU, ưu tiên, thử lại có backoff, huỷ, tạm dừng, event tiến độ. **Đã có** | |
| [pa-render](pa-render/) | render xuất file full-size (demosaic MHC/X-Trans + `pa-color` CPU + JPEG/TIFF 16-bit nguyên tử). **Đã có** | ADR-03, ADR-12 |
| `pa-ai`        | giao thức RPC, kế hoạch EP, supervisor, registry model, phân tích ảnh (không link `ort`) | ADR-02         |
| `pa-ai-worker` | binary tiến trình AI: `ort` (DirectML/CoreML/CPU), liệt kê GPU DXGI                      | ADR-02         |
| [pa-culling](pa-culling/) | gom burst, chấm điểm, đề xuất Pick/Reject từ số đo AI (tính toán thuần). **Đã có** (chưa có mắt nhắm) | |
| [pa-normalize](pa-normalize/) | Smart Normalize: đo da, vùng xám và độ sáng trên ảnh 512 px, chia cảnh theo ánh sáng, tính EV/WB cho từng ảnh (tính toán thuần). **Đã có** | ADR-07 |
| [pa-retouch](pa-retouch/) | làm mịn da: dựng bản đồ da theo cỡ khuôn mặt từ vùng da AI tìm (tính toán thuần); dựng miếng vá xoá vật thể và bóp eo. **Đã có** | ADR-03 |
| [pa-match](pa-match/) | tìm ảnh gốc từ ảnh khách gửi: cắt viền, căn khớp, chấm điểm giống (tính toán thuần). **Đã có** | |
| `pa-license`   | xác thực token license, HWID                                                             |                |
| `pa-brand`     | hằng số thương hiệu sinh từ `config/brand.json`                                          | ADR-11         |

**Quy tắc:**

- Mọi item public phải có doc comment tiếng Việt (`missing_docs` bật toàn workspace; CI chạy clippy `-D warnings`).
- Crate không phụ thuộc Tauri; chỉ `apps/desktop/src-tauri` nối crate với UI.
- `pa-brand` chỉ tạo khi phía Rust cần tên sản phẩm (UI đã có `@photo-auto/brand`; `productName` của Tauri sinh bằng `apps/desktop/scripts/brand-config.mjs`).
- `spikes/` bị loại khỏi workspace; không copy code spike vào đây mà viết lại theo ADR.
