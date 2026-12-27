# Moc Studio — Phân tích chuyên sâu tài liệu gốc

> Đánh giá phản biện [photo_batch_editor.md](../photo_batch_editor.md): giữ gì, sửa gì, vì sao.
> Mỗi kết luận ở đây đều được phản ánh vào [00](./00-overview.md)–[03](./03-planning.md) và [05](./05-pipeline-spec.md).
> Thông tin license và trạng thái thư viện ghi theo hiểu biết đến cuối 2026. **Phải xác minh lại với nguồn gốc trước khi phát hành.**

## 1. Tóm tắt đánh giá

**Điểm mạnh của bản gốc (giữ nguyên):**
- Định hướng **local-first** đúng: chi phí vận hành không tăng theo số ảnh, ảnh khách không rời máy (đây là lợi thế bán hàng với studio).
- Chuỗi 4 giai đoạn (Culling → Màu → Retouch → Export) khớp đúng quy trình thực tế của photographer cưới.
- Ý **chuẩn hoá trước khi áp preset** là điểm khác biệt có giá trị, giải quyết đúng chỗ đau của preset cứng.
- Dùng embedded JPEG cho culling: đúng và nhanh.
- Non-destructive + sidecar: đúng thói quen của người dùng Lightroom.
- Generative Fill để ở cloud, không chạy batch local: thực tế.

**Vấn đề chính (theo mức độ):**

| # | Vấn đề | Mức độ | Hướng xử lý |
|---|---|---|---|
| 1 | Một số model đề xuất **không dùng thương mại được** (YOLOv8-Pose, RMBG-1.4, face-parsing train trên CelebAMask-HQ) | 🔴 Chặn phát hành | §3, thay model |
| 2 | Hai engine render khác nhau (WebGL preview vs libvips export) → **màu preview ≠ màu xuất**. Libvips không có các phép chỉnh kiểu Lightroom | 🔴 Lỗi sản phẩm cốt lõi | ADR-03 |
| 3 | Lộ trình 12 tuần cho solo dev **thiếu thực tế** khoảng 2,5–3 lần | 🔴 | §5, lộ trình mới ~7 tháng tới v1.0 |
| 4 | Python sidecar (PyInstaller/Nuitka) làm bộ cài nặng, chậm khởi động, dễ bị antivirus báo nhầm | 🟠 | ADR-02: Rust + `ort` |
| 5 | Body reshape: TPS trên chủ thể + "khoá hậu cảnh" vẫn để lại **khe hở/chồng lấn** ở viền chủ thể; chưa nói cách chọn người trong ảnh đông người | 🟠 | §4.4 |
| 6 | Chuẩn hoá từng tấm riêng gây **lệch màu giữa các ảnh liên tiếp** | 🟠 | ADR-07, theo cụm cảnh |
| 7 | Không định nghĩa **không gian màu làm việc** và thứ tự phép màu | 🟠 | ADR-05, [05 §2](./05-pipeline-spec.md#2-pipeline-màu-color-pipeline) |
| 8 | Hai nguồn sự thật (SQLite + JSON sidecar) mà không có quy tắc xung đột | 🟡 | ADR-04 |
| 9 | Chưa tính đường truyền ảnh lớn Rust → webview (IPC JSON rất chậm) | 🟡 | ADR-09 |
| 10 | Không có ngân sách hiệu năng, chỉ số chất lượng AI, bộ dữ liệu đánh giá | 🟡 | [01](./01-architecture.md#cross-cutting-concerns), tiêu chí xong ở [03](./03-planning.md) |
| 11 | "Độ tương đồng > 85%", "Tiny-CNN/3D-LUT predictor" chưa có nguồn dữ liệu huấn luyện | 🟡 | §4.2 |
| 12 | Thiếu: quản lý cache, job bền vững, xử lý camera chưa hỗ trợ, quyền riêng tư/telemetry, chiến lược phân phối model | 🟡 | [01](./01-architecture.md) |

## 2. Phân tích kiến trúc

### 2.1 Preview và Export phải là một
Bản gốc: WebGL2/GLSL ở UI, Libvips đa luồng khi xuất. Libvips mạnh ở resize/convert/encode nhưng **không có** các phép như Highlights/Shadows (cục bộ, theo luminance mask), tone curve tham số, HSL theo dải màu, Vibrance, áp 3D LUT bằng nội suy tứ diện. Muốn có những phép này ở bước xuất thì vẫn phải tự viết toàn bộ, tức là đằng nào cũng có hai bản cài đặt. Bài toán thật là **giữ hai bản cài đặt khớp nhau**.

→ Giải pháp ([ADR-03](./01-architecture.md#adr-03--một-đặc-tả-màu-hai-bản-cài-đặt-kiểm-thử-tương-đương)): một đặc tả toán học duy nhất, golden test ΔE2000 trong CI. Libvips chỉ còn làm việc nó giỏi.

### 2.2 Python sidecar vs Rust-native inference

| Tiêu chí | Python sidecar (gốc) | Rust + `ort` (đề xuất) |
|---|---|---|
| Kích thước bộ cài | +300–700 MB (ước lượng, tuỳ thư viện) | +20–60 MB (ONNX Runtime + EP) |
| Khởi động | vài giây (giải nén / import) | < 1 s |
| Báo nhầm antivirus | thường gặp với PyInstaller | hiếm (binary đã ký) |
| Tốc độ prototype | rất nhanh | chậm hơn |
| GPU đa nền tảng | qua onnxruntime-directml / coreml (như nhau) | như nhau |
| Cách ly lỗi | có (tiến trình riêng) | có (`pa-ai-worker` riêng) |
| Bảo trì | 2 ngôn ngữ trong runtime | 1 ngôn ngữ runtime, Python chỉ dùng offline |

Kết luận: giữ Python cho **nghiên cứu và export model**, không đưa vào runtime.

### 2.3 Vai trò thật của từng thư viện

| Thư viện | Bản gốc giao | Thực tế / đề xuất |
|---|---|---|
| LibRaw | đọc RAW, preview | ✅ đúng. Thêm demosaic half-size cho develop. Màu khởi điểm dùng ma trận Adobe/dcraw nên **khác "Adobe Standard"** của Lightroom → cần profile camera riêng (rủi ro sản phẩm) |
| Libvips | render toàn bộ JSON vào RAW | ❌ không đọc RAW gốc, không có phép kiểu LR → chỉ dùng cho resize/ICC/encode/metadata |
| OpenCV | tiện ích | ⚠️ dependency C++ lớn, build đa nền tảng khó → bỏ khỏi runtime, chỉ dùng trong tooling Python |
| PixiJS | real-time canvas | ⚠️ không cần, vì WebGL2 thuần + shader riêng gọn hơn và kiểm soát được float pipeline |
| MediaPipe | Face Mesh | ⚠️ thư viện runtime khó nhúng vào Rust; dùng model ONNX tương đương (landmark mặt). **Đã làm (2026-12-20):** Face Landmarker v2 + blendshape chuyển sang ONNX, chạy trong `pa-ai-worker` |

### 2.4 Truyền dữ liệu UI ↔ core
Một ảnh làm việc 2560×1707 RGBA f16 ≈ 35 MB. Gửi qua `invoke` (JSON) sẽ tốn hàng trăm ms đến hàng giây. Spike D2 cho thấy custom protocol `pa://` trên WebView2 cũng chỉ đạt ~80 MB/s (~450 ms/khung). Vì vậy ảnh lớn đi qua kênh khung ảnh riêng: SharedBuffer trên Windows (25 ms), HTTP loopback làm dự phòng; `pa://` chỉ dùng cho ảnh nhỏ ([ADR-09](./01-architecture.md#adr-09--truyền-ảnh-ui--core-pa-cho-ảnh-nhỏ-kênh-khung-ảnh-riêng-cho-ảnh-lớn)). Zoom 100% dùng tile (tile 512² f16 qua SharedBuffer: ~5 ms).

### 2.5 Hạng mục bị thiếu
- **Job system bền vững:** 5.000 ảnh × nhiều bước, app có thể bị tắt giữa chừng.
- **Ngân sách cache:** preview f16 cho 5.000 ảnh có thể > 100 GB nếu cache hết → cần LRU và giới hạn.
- **Camera chưa hỗ trợ:** cần đường lui.
- **Phân phối model:** cập nhật model mà không cần phát hành lại app.
- **Quyền riêng tư:** telemetry opt-in, ảnh không rời máy (cần ghi rõ trong chính sách).

## 3. Rủi ro giấy phép (license) model & thư viện

> ⚠️ Không phải tư vấn pháp lý. Mỗi dòng cần kiểm tra lại file LICENSE gốc và điều khoản của dataset huấn luyện.

| Thành phần (gốc) | License (theo hiểu biết) | Thương mại closed-source? | Thay thế đề xuất |
|---|---|---|---|
| **YOLOv8-Pose** (Ultralytics) | AGPL-3.0 / license Enterprise trả phí | ❌ (trừ khi mua Enterprise) | **RTMPose** (MMPose, Apache-2.0), MoveNet (Apache-2.0), ViTPose (Apache-2.0). Lưu ý cả license **trọng số** đã huấn luyện, không chỉ code |
| **RMBG-1.4** (BRIA) | non-commercial, thương mại cần thoả thuận | ❌ | **MODNet** (Apache-2.0), BiRefNet (MIT, kiểm tra dataset), U²-Net (Apache-2.0) |
| **MODNet** | Apache-2.0 | ✅ | giữ |
| **BiSeNet face parsing** (repo phổ biến) | code MIT, nhưng train trên **CelebAMask-HQ** (chỉ cho nghiên cứu phi thương mại) | ⚠️ trọng số có rủi ro | tự train trên dataset license thương mại, hoặc dùng segmentation da/người (vd. MediaPipe selfie/multiclass segmenter, Apache-2.0) |
| **MediaPipe Face Mesh** | Apache-2.0 | ✅ | giữ, dùng dạng ONNX/TFLite đã chuyển đổi |
| **LaMa** | Apache-2.0 | ✅ | giữ, kiểm tra trọng số Big-LaMa |
| **CLIP** (OpenAI) | MIT | ✅ | đã thay bằng MobileNetV3 (2026-12-24) |
| **MobileNetV3** | Apache-2.0 | ✅ | đang dùng cho embedding ảnh |
| Phát hiện mặt | (gốc dùng MediaPipe) | | **YuNet** (OpenCV Zoo, MIT) hoặc BlazeFace (Apache-2.0). **Tránh** SCRFD/RetinaFace trọng số InsightFace (phi thương mại) |
| Nhận diện người (embedding mặt) | InsightFace, SFace, dlib: trọng số hoặc bộ ảnh huấn luyện phi thương mại | ❌ | **AuraFace-v1** (Apache-2.0, làm ra để dùng thương mại; tên bộ ảnh chưa công bố, cần hỏi lại tác giả) |
| **LibRaw** | LGPL-2.1 hoặc CDDL-1.0 | ✅ nếu link động / tuân CDDL | giữ, link động, kèm thông báo |
| **libvips** | LGPL-2.1+ | ✅ nếu link động | giữ, link động |
| **ONNX Runtime** | MIT | ✅ | giữ |
| Dataset cho Auto-Normalize (vd. MIT-Adobe FiveK) | điều khoản nghiên cứu | ⚠️ | dùng phương pháp thống kê ở MVP; nếu cần học thì tự thu dữ liệu từ beta tester có thoả thuận |

**Quy trình đề xuất:** mỗi model trong registry có trường `license`, `weights_license`, `dataset`, `commercial_ok`, `verified_by`, `verified_at`. CI chặn build nếu có model `commercial_ok != true`.

## 4. Phân tích từng giai đoạn pipeline

### 4.1 Giai đoạn 1 — Culling
- **pHash + embedding:** pHash nhạy với bố cục nhưng kém với thay đổi nhỏ (biểu cảm). Embedding tốt hơn. Nên **thêm tín hiệu thời gian chụp EXIF** (burst thường cách nhau < 1–2 s), vừa rẻ vừa chính xác nhất, và giảm số cặp phải so sánh từ O(n²) xuống gần O(n).
- **Ngưỡng "85%":** không có ý nghĩa nếu không gắn với một metric cụ thể. Phải hiệu chỉnh trên bộ dữ liệu đánh giá và để người dùng điều chỉnh "độ chặt".
- **Laplacian Variance trên vùng mặt:** đúng hướng, nhưng giá trị phụ thuộc độ phân giải và nhiễu ISO → chuẩn hoá theo kích thước crop và ISO. Thêm phân biệt **mờ chuyển động** và **out nét** (phân tích hướng gradient).
- **EAR nhắm mắt:** dễ sai khi mặt nghiêng/nhỏ. Cần ngưỡng kích thước mặt tối thiểu và kết hợp góc nghiêng (yaw/pitch). Ảnh đông người: tính tỉ lệ người nhắm mắt, ưu tiên mặt lớn/gần trung tâm.
- **Thiếu:** phơi sáng hỏng (cháy/đen toàn ảnh), ảnh chụp nhầm (đất, trần), phát hiện "chủ thể chính" để chấm nét đúng chỗ khi không có mặt.

### 4.2 Giai đoạn 2 — Smart Color
- **Normalize phải dựa trên RAW đã demosaic tuyến tính** (half-size), không dùng embedded JPEG, vì JPEG đã bị picture style và tone curve của máy ảnh tác động.
- **Theo cụm cảnh** ([ADR-07](./01-architecture.md#adr-07--smart-normalize-theo-cụm-cảnh)): giữ tính đồng nhất trong album.
- **Tông da làm neo:** với ảnh cưới, da là tham chiếu WB đáng tin nhất. Cần xử lý đa sắc tộc và ánh sáng hỗn hợp (đèn vàng trong nhà + cửa sổ).
- **Mô hình học (Tiny-CNN / 3D-LUT predictor):** cần cặp ảnh trước/sau có license. MVP dùng thuật toán thống kê có thể giải thích được (xem [05 §5](./05-pipeline-spec.md#5-smart-normalize)). Mô hình học để sau, khi có dữ liệu từ beta (người dùng chỉnh lại EV/WB chính là nhãn).
- **Preset không nên chứa Exposure/WB tuyệt đối**, nếu không sẽ đè mất kết quả normalize. Quy tắc merge ở [02](./02-domain.md#domain-rules--invariants).

### 4.3 Giai đoạn 3 — Retouch da
- Face parsing chỉ có mặt; ảnh cưới cần cả **da cơ thể** (vai, tay, lưng) → cần segmentation da/người.
- Frequency separation phải chạy **ở cả preview (shader) và export (CPU)** → nằm trong đặc tả màu chung, có golden test.
- Bán kính tách tần số phải tỉ lệ theo kích thước mặt trong ảnh, không cố định theo pixel.

### 4.4 Giai đoạn 3 — Body reshape (rủi ro cao nhất)
Vấn đề của "TPS + khoá hậu cảnh":
1. Warp chủ thể làm viền dịch chuyển. Phần nền **phía sau chủ thể cũ** bị lộ ra (khi bóp eo) hoặc bị che (khi nới). Nếu chỉ khoá nền thì sẽ có khe trống.
   → Cần: matting chủ thể → **inpaint nền tại vùng có thể bị lộ** (dải quanh viền) → warp lớp chủ thể → composite bằng alpha đã warp.
2. Tóc, voan cưới, váy bồng là vùng bán trong suốt; matting phải giữ alpha mềm, nếu không viền sẽ cứng.
3. Ảnh đông người: phải **chọn người mục tiêu** (cô dâu), ghép nối giữa các ảnh bằng embedding khuôn mặt; người bị che khuất một phần thì pose không tin cậy.
4. Tay chạm eo, váy che chân: điểm pose sai sẽ làm méo. Cần ngưỡng độ tin cậy và đưa vào hàng "cần duyệt".
5. "Kéo chân" thực chất là kéo dãn theo trục dọc phần dưới gối, ảnh hưởng tới sàn/bóng → cũng cần inpaint/stretch nền cục bộ.
6. Đạo đức/sản phẩm: mặc định tắt, có giới hạn mức tối đa, luôn có trước/sau.

→ Thiết kế chi tiết ở [05 §7](./05-pipeline-spec.md#7-body-reshape). Đặt ở Phase 7 sau khi hạ tầng inpaint (Phase 6) đã ổn định.

### 4.5 Giai đoạn 3 — Inpainting
- LaMa chạy tốt ở ~512 px. Ảnh 45 MP cần **crop quanh mask, scale, inpaint, scale ngược, blend**. Mask lớn cần chạy nhiều mức (coarse → refine).
- Kết quả inpaint phải **lưu cache theo (ảnh, mask hash, model version)** để xuất ra tất định và không phải chạy lại.

### 4.6 Giai đoạn 4 — Editor & Export
- Đã xử lý ở 2.1, 2.4, ADR-04.
- Thêm: sharpen đầu ra theo kích thước xuất, nhúng ICC, giữ/loại EXIF (GPS!) theo profile, mẫu tên file.

## 5. Đánh giá lộ trình 12 tuần

| Hạng mục (bản gốc) | Gốc | Ước lượng thực tế (solo) | Ghi chú |
|---|---|---|---|
| Tauri + đọc RAW + SQLite + WebGL slider + LUT + Export | 4 tuần | 10–12 tuần | riêng việc preview và export khớp màu đã là một dự án nhỏ; còn UI lưới ảo hoá, undo, sync |
| Sidecar + culling + auto-balance + đóng gói | 4 tuần | 8–10 tuần | gồm bộ dữ liệu đánh giá và hiệu chỉnh ngưỡng |
| Body reshape + LaMa + license server + auto-update + ký số | 4 tuần | 14–18 tuần | body reshape một mình đã 6–8 tuần để đạt chất lượng bán được |
| **Tổng** | **12 tuần** | **32–40 tuần** | |

→ Lộ trình mới ([03](./03-planning.md)) tách v1.0 (không retouch) ở ~7 tháng để có doanh thu và phản hồi sớm.

## 6. Bối cảnh thị trường (ngắn)

| Sản phẩm | Mạnh ở | Ghi chú cho định vị |
|---|---|---|
| Aftershoot | culling + chỉnh màu AI theo phong cách cá nhân, chạy local | đối thủ trực tiếp nhất |
| Imagen | học phong cách cá nhân từ catalog LR, xử lý cloud, trả theo ảnh | mạnh về "style profile" |
| Narrative Select, Excire | culling | |
| Evoto | retouch AI hàng loạt (da, hình thể), trả theo ảnh | đối thủ ở Phase 6–7 |
| Lightroom Classic | quy trình chuẩn, đã có AI masking/denoise | người dùng đều đang dùng → cần tương thích (preset, XMP) |

**Hướng khác biệt khả thi:** (1) gộp culling + màu + retouch trong **một app local, mua một lần hoặc thuê bao giá VN**; (2) preset và chuẩn hoá tối ưu cho ảnh cưới Việt (đèn hỗn hợp, áo dài, tông da châu Á); (3) tích hợp giao ảnh với Framory; (4) giao diện và hỗ trợ tiếng Việt.

> Cần khảo sát giá và tính năng hiện tại của đối thủ trước khi chốt mô hình giá. Bảng trên chỉ định hướng, không phải dữ liệu đã xác minh.
> Cập nhật 2026-12-22: hiện trạng đối thủ mới hơn và các hướng khác biệt đề xuất ở [06-feature-ideas.md](./06-feature-ideas.md). Hướng (1) không còn riêng.

## 7. Liên hệ với Framory

[framory-design.md](../references/framory-design.md) (Framory) ghi "Ngoài MVP: AI phía ảnh (culling, tìm ảnh)". Hai sản phẩm bổ trợ nhau: Moc Studio (hậu kỳ local) → Framory (lưu trữ, giao ảnh, web kể chuyện). Đề xuất:
- Phase 8+: nút "Gửi lên Framory" sau khi xuất; ánh xạ cụm cảnh/thư mục → section.
- Về lâu dài có thể dùng chung tài khoản/thanh toán. Hiện **giữ hai hệ thống độc lập** để không chặn tiến độ của nhau.

## 8. Câu hỏi cần chủ dự án trả lời

1. Mô hình giá và thị trường đầu tiên (VN / quốc tế)?
2. ~~Full-time hay part-time?~~ → **full-time**. Máy test: có Windows NVIDIA + Mac M. Ngân sách ký số: TBD ở Phase 5.
3. Có nguồn job thật (có nhãn Pick) để làm bộ đánh giá culling không?
4. ~~Đẩy retouch ra sau v1.0?~~ → **đồng ý**, nhưng v1.0 chừa sẵn chỗ (`retouch_ops[]`, vị trí trong pipeline, feature flag theo license).
5. ~~Bỏ Python sidecar (ADR-02)?~~ → **đồng ý**. Python chỉ dùng offline trong `tools/`.
6. Body reshape: giới hạn ở eo/chân, hay mở rộng sang chỉnh mặt (cần quyết định về đạo đức sản phẩm)?
