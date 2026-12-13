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
| color-equivalence (D3) | GLSL vs Rust CPU, ΔE2000 | chưa |
| ort-ep (D4) | ONNX trên DirectML / CUDA / CPU / CoreML | chưa |
