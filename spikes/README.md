# Spikes — Phase 0

Code thử nghiệm để kiểm chứng giả định kiến trúc trước khi viết sản phẩm.
Xem [docs/design/03-planning.md § Phase 0](../docs/design/03-planning.md#phase-0--spike-kỹ-thuật-23-tuần).

Quy ước:
- Mỗi spike là một project **độc lập** (Cargo/pnpm riêng). Không import lẫn nhau, không được dùng lại làm code sản phẩm.
- Kết quả đo ghi vào `<spike>/results/`. File kết quả **không** chứa ảnh, chỉ số liệu và tên file tương đối.
- Spike chỉ **đọc** dữ liệu mẫu (`D:\dev\raw-samples\`), không ghi vào thư mục ảnh.

| Spike | Kiểm chứng | Trạng thái |
|---|---|---|
| [raw-decode](./raw-decode/) (D1, D1b) | LibRaw: embedded JPEG, half-size, full-size, tốc độ nhập; demosaic tự viết + OpenMP | **xong** → ADR-12 (còn D5 trên Mac) |
| [tauri-protocol](./tauri-protocol/) (D2) | truyền ảnh f16 lên WebGL2: `pa://`, `invoke`, HTTP loopback, WebView2 SharedBuffer | **xong trên Windows** → sửa ADR-09 (còn D5 trên Mac) |
| [color-equivalence](./color-equivalence/) (D3b) + [raw-decode `--demosaic-quality`](./raw-decode/README.md#spike-d3a-chất-lượng-demosaic-2026-12-13) (D3a) | GLSL vs Rust CPU (ΔE2000, fps); chất lượng demosaic | **xong** → bổ sung ADR-03, ADR-12 |
| [ort-ep](./ort-ep/) (D4) | ONNX (YuNet + CLIP) trên DirectML / CUDA / CPU, mỗi EP một tiến trình con | **xong trên Windows** → bổ sung ADR-02 (CUDA hoãn; CoreML ở D5) |
| [body-reshape](./body-reshape/) (Phase 7) | bóp eo: bao nhiêu người tự động tìm được eo, cách bóp không làm cong nền | **xong** → sửa 05 §7 |
| [face-identity](./face-identity/) (Phase 6) | nhận ra cùng một người giữa các ảnh: model được dùng thương mại, độ chính xác trên ảnh cưới | **xong** → chọn AuraFace 16-bit ở 05 §8 |
| [find-by-image](./find-by-image/) (06 §3) | tìm file gốc từ ảnh khách gửi: embedding mới, căn khớp không cần SIFT, ảnh không có trong thư viện | **xong trên ảnh giả lập** → cập nhật 06 §3 (còn thiếu ảnh Zalo thật) |
