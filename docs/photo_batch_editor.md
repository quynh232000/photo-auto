# TÀI LIỆU THIẾT KẾ HỆ THỐNG & LỘ TRÌNH PHÁT TRIỂN
**Dự án:** Phần mềm Xử lý & Hậu kỳ Ảnh Hàng loạt bằng AI (Local-First Desktop App)  
**Đối tượng sử dụng:** Nhiếp ảnh gia dịch vụ (Cưới, Sự kiện, Kỷ yếu, Studio)  
**Kiến trúc cốt lõi:** Hybrid Desktop App (Tauri + Rust + React + Python AI Sidecar)

---

## 1. TỔNG QUAN KIẾN TRÚC HỆ THỐNG (LOCAL-FIRST)

Hệ thống được thiết kế để xử lý 100% tác vụ nặng (đọc file RAW, chạy AI, render ảnh) trực tiếp trên phần cứng máy khách (Client-side). Server chỉ đảm nhiệm việc xác thực bản quyền, đồng bộ preset màu và cập nhật phiên bản.

```text
+-----------------------------------------------------------------------+
|                        CLIENT DESKTOP APP (TAURI)                     |
|                                                                       |
|  +-----------------------+       +---------------------------------+  |
|  |   Frontend (React)    |       |       Rust Core Backend         |  |
|  | - UI/UX Quản lý lô    | <---> | - Đọc/Ghi File hệ thống (I/O)   |  |
|  | - WebGL2/GLSL Shader  |       | - Quản lý tiến trình (Sidecar)  |  |
|  |   (Chỉnh màu 60fps)   |       | - Giải mã RAW nhanh (LibRaw)    |  |
|  +-----------------------+       +---------------------------------+  |
|                                                   ^                   |
|                                                   | IPC / Local API   |
|                                                   v                   |
|                                  +---------------------------------+  |
|                                  |    Python AI Sidecar Engine     |  |
|                                  | - ONNX Runtime (DirectML/CoreML)|  |
|                                  | - AI Culling (pHash/MediaPipe)  |  |
|                                  | - Auto Color/Exposure Balance   |  |
|                                  | - Body Reshape (YOLO-Pose+TPS)  |  |
|                                  | - Object Removal (LaMa ONNX)    |  |
|                                  +---------------------------------+  |
+-----------------------------------------------------------------------+
                                    |
                                    | HTTPS (Chỉ đồng bộ nhẹ)
                                    v
+-----------------------------------------------------------------------+
|                       CLOUD SERVER (LIGHTWEIGHT)                      |
| - API Xác thực License Key & Thiết bị (NestJS / Laravel)              |
| - Kho lưu trữ Preset màu (.cube / JSON) & Bản cập nhật (Cloudflare R2)|
| - (Tùy chọn) Cloud GPU API cho tính năng Generative Fill nặng         |
+-----------------------------------------------------------------------+
```

---

## 2. CHI TIẾT PIPELINE XỬ LÝ ẢNH 4 GIAI ĐOẠN

Mọi bức ảnh khi đưa vào phần mềm sẽ đi qua luồng xử lý không phá hủy (Non-Destructive Pipeline):

### Giai đoạn 1: AI Culling (Lọc trùng & Đánh giá chất lượng)
Mục tiêu: Loại bỏ ảnh hỏng, ảnh chụp liên tiếp bị trùng ngay từ đầu để tiết kiệm tài nguyên.
* **Trích xuất ảnh xem trước:** Dùng `LibRaw` trích xuất *Embedded JPEG* từ file RAW (`.CR3`, `.ARW`, `.NEF`, `.RAF`) chỉ mất ~20-50ms/tấm thay vì giải mã toàn bộ dữ liệu cảm biến.
* **Gom nhóm trùng lặp (Burst Grouping):** 
  * Sử dụng thuật toán **Perceptual Hash (pHash)** kết hợp **MobileNetV3 / CLIP-ViT-Tiny** (trích xuất vector đặc trưng) để nhóm các ảnh chụp liên tiếp có độ tương đồng > 85%.
* **Chấm điểm kỹ thuật (Scoring):**
  * *Độ nét:* Dùng biến đổi **Laplacian Variance** trên vùng khuôn mặt để phát hiện rung tay/out nét.
  * *Biểu cảm:* Dùng **MediaPipe Face Mesh** tính chỉ số **EAR (Eye Aspect Ratio)** để phát hiện nhắm mắt và kiểm tra góc nghiêng khuôn mặt.
* **Kết quả:** Tự động gắn cờ `Pick` cho tấm tốt nhất trong cụm, thu gọn các tấm trùng còn lại.

### Giai đoạn 2: Smart Color & Adaptive Preset (Cân bằng thích ứng & Áp màu)
Mục tiêu: Khắc phục nhược điểm của việc áp preset cứng lên các bức ảnh có điều kiện ánh sáng khác nhau.
1. **Bước 2.1 - Chuẩn hóa đầu vào (Auto-Normalize):**
   * Sử dụng mô hình hồi quy nhẹ (**Tiny-CNN** hoặc **3D-LUT Predictor**) phân tích Histogram và vùng da người để tự động điều chỉnh **Exposure (Độ phơi sáng)** và **White Balance (Nhiệt độ màu K / Tint)** về mức chuẩn.
2. **Bước 2.2 - Áp Preset màu (Color Grading):**
   * Áp file **3D LUT (`.cube`)** hoặc chuỗi thông số màu (Tone Curve, HSL, Split Toning) từ pipeline riêng của bạn lên ảnh đã chuẩn hóa.

### Giai đoạn 3: AI Batch Retouching (Hậu kỳ hình thể & Xóa rác tự động)
Mục tiêu: Tự động hóa các thao tác thủ công vốn phải làm trên Photoshop.
* **Làm mịn da giữ kết cấu (AI Frequency Separation):**
  * Phân vùng da bằng **BiSeNet / Face Parsing**, làm mượt khuyết điểm nhưng giữ nguyên lớp tần số cao (lỗ chân lông, sợi tóc).
* **Bóp eo & Kéo chân không méo nền (Background-Aware Body Reshaping):**
  * Nhận diện khung xương 17 điểm bằng **YOLOv8-Pose**.
  * Tách lớp chủ thể và hậu cảnh bằng **MODNet** (hoặc **RMBG-1.4**).
  * Áp dụng biến dạng lưới **Thin Plate Spline (TPS)** lên vùng eo, đùi, chiều dài chân theo tỷ lệ cài đặt (ví dụ: *Mức độ 1 - 100%*). Khóa lớp hậu cảnh để đường thẳng (tường, cột, sàn nhà) không bị cong.
* **Xóa vật thể thừa (Inpainting):**
  * Dùng **LaMa (Large Mask Inpainting)** bản tối ưu ONNX để xóa người đi đường, rác, ổ điện ở hậu cảnh.
  * *Lưu ý về tính năng Thêm vật thể (Generative Fill):* Không chạy batch local do yêu cầu VRAM cao (>8GB). Thiết kế dưới dạng công cụ chỉnh tay từng tấm và gọi API ngoài (Fal.ai / Replicate) nếu người dùng có nhu cầu.

### Giai đoạn 4: Non-Destructive Editor & Batch Export
* **Lưu trữ tham số dạng JSON:** Mọi thay đổi (thông số sáng, LUT, lưới biến dạng TPS, mask xóa vật thể) đều được lưu thành file `.json` (Sidecar metadata) đi kèm ảnh gốc. Ảnh gốc không bao giờ bị ghi đè.
* **Render real-time trên UI:** Sử dụng **WebGL2 / Custom GLSL Shaders** để khi người dùng kéo thanh trượt tinh chỉnh lại từng tấm, hình ảnh phản hồi tức thì ở mức 60fps.
* **Xuất file hàng loạt (Batch Export):** Sử dụng thư viện **Libvips** (đa luồng CPU) để render toàn bộ thông số JSON vào file RAW gốc và xuất ra JPG/TIFF chất lượng cao.

---

## 3. TECH STACK CHI TIẾT CHO DEVELOPER

| Thành phần | Công nghệ / Thư viện đề xuất | Lý do lựa chọn |
| :--- | :--- | :--- |
| **Desktop Framework** | **Tauri v2** (Rust) | Siêu nhẹ (~20MB), tốn ít RAM hơn Electron 5 lần, truy xuất ổ cứng tốc độ cao. |
| **Frontend UI** | **React + TypeScript + Tailwind CSS** | Dễ xây dựng giao diện phức tạp (Grid ảnh, thanh trượt, Histogram). |
| **Real-time Canvas** | **PixiJS / WebGL2 (GLSL Shaders)** | Áp 3D LUT và chỉnh màu không độ trễ trên GPU. |
| **Giải mã & Xuất ảnh** | **LibRaw** + **Libvips** + **OpenCV** | `LibRaw` đọc mọi file RAW; `Libvips` xử lý/export ảnh nhanh nhất hiện nay. |
| **AI Runtime (Local)** | **ONNX Runtime** (`DirectML` / `CoreML`) | Chạy được trên mọi loại GPU (NVIDIA, AMD, Intel Iris, Apple Silicon M-series). |
| **Đóng gói AI Engine** | **Python + Nuitka / PyInstaller** | Đóng gói toàn bộ code AI Python thành 1 file thực thi chạy ngầm dưới Tauri. |
| **Cơ sở dữ liệu Local** | **SQLite** (qua Rust `sqlx`) | Lưu trữ danh sách dự án, lịch sử chỉnh sửa, metadata hàng nghìn ảnh cực nhanh. |
| **Backend License/Sync** | **NestJS / Laravel + PostgreSQL + Cloudflare R2** | Chi phí vận hành cực thấp, R2 miễn phí băng thông tải preset và bản cập nhật. |

---

## 4. LỘ TRÌNH PHÁT TRIỂN (ROADMAP CHO SOLO DEV)

### Giai đoạn 1: Core Engine & MVP (Tuần 1 – Tuần 4)
* [ ] Khởi tạo dự án **Tauri v2 + React + TypeScript**.
* [ ] Viết module Rust đọc thư mục ảnh, trích xuất preview từ file RAW bằng `LibRaw` và lưu index vào `SQLite`.
* [ ] Tích hợp **WebGL2 Shader** để load file `.cube` (3D LUT) và kéo các thanh trượt cơ bản (*Exposure, Contrast, Temp, Tint, Highlights, Shadows*).
* [ ] Xây dựng luồng **Batch Export** bằng `Libvips`.

### Giai đoạn 2: Tích hợp AI Culling & Auto-Balance (Tuần 5 – Tuần 8)
* [ ] Tạo Python Sidecar giao tiếp với Tauri qua Local HTTP / gRPC hoặc Stdio.
* [ ] Tích hợp thuật toán lọc trùng (`pHash` + `CLIP-ViT-Tiny`) và nhận diện nhắm mắt (`MediaPipe`).
* [ ] Tích hợp model tự động cân bằng sáng/cân bằng trắng trước khi áp Preset màu.
* [ ] Đóng gói Python Sidecar bằng `PyInstaller` / `Nuitka` kèm bộ model ONNX.

### Giai đoạn 3: AI Retouching & Hoàn thiện Thương mại (Tuần 9 – Tuần 12)
* [ ] Tích hợp **YOLOv8-Pose + MODNet + Thin Plate Spline** cho tính năng bóp eo, kéo chân hàng loạt.
* [ ] Tích hợp **LaMa ONNX** với công cụ cọ vẽ (Brush) trên Canvas để xóa vật thể thừa.
* [ ] Xây dựng Server API quản lý License Key (khóa theo Hardware ID chống crack) và hệ thống Auto-Update của Tauri.
* [ ] Đăng ký chứng chỉ **Code Signing** (Windows EV/OV Certificate & Apple Developer Account) để build bản cài đặt chính thức không bị chặn bởi hệ điều hành.

---

## 5. DỰ TRÙ CHI PHÍ VẬN HÀNH & PHÁT HÀNH

Nhờ kiến trúc xử lý tại máy khách (Local-first), chi phí duy trì hệ thống gần như cố định và không tăng theo số lượng ảnh người dùng xử lý:

1. **Chi phí cố định hàng năm (Bắt buộc khi phát hành thương mại):**
   * *Apple Developer Program (Ký số & Notarize cho macOS):* **$99 / năm** (~2.500.000 VNĐ).
   * *Windows Code Signing Certificate (Tránh cảnh báo SmartScreen):* **~$200 - $300 / năm** (~5.000.000 - 7.500.000 VNĐ).
2. **Chi phí hạ tầng hàng tháng:**
   * *VPS chạy API License & Quản lý Preset:* **~200.000 VNĐ / tháng**.
   * *Cloudflare R2 (Lưu trữ bộ cài đặt & Preset màu):* **~50.000 - 150.000 VNĐ / tháng**.
3. **Cấu hình phần cứng khuyến nghị cho người dùng cuối (System Requirements):**
   * *Windows:* Windows 10/11 (64-bit), RAM 16GB+, GPU hỗ trợ DirectX 12 (từ GTX 1660 / RTX 3050 trở lên).
   * *macOS:* macOS 12.0+, chip Apple Silicon (M1 / M2 / M3 / M4), RAM 16GB+.