# Báo cáo Phase 0: kiểm chứng kiến trúc (D6)

> Ngày: 2026-12-13 · Trạng thái: **đã duyệt** (2026-12-13, chủ dự án duyệt cả 3 mục ở §6)
> Phạm vi: spike D1–D4 trên Windows. D5 (chạy lại trên Mac M-series) **chưa làm**, nên mọi kết luận cho macOS còn để ngỏ.
> Tiêu chí xong của Phase 0 ([03-planning](../design/03-planning.md#phase-0--spike-kỹ-thuật-23-tuần)): cả 4 giả định đạt hoặc có ADR thay thế được ghi lại; có quyết định go/no-go cho ADR-02 và ADR-03.

## 1. Kết luận

**Đề xuất: GO cho Phase 1 trên Windows. Với macOS: GO có điều kiện**, phải chạy D5 trong 2 tuần đầu của Phase 1, trước khi viết `FrameTransport` bản macOS.

| ADR | Quyết định | Căn cứ |
|---|---|---|
| ADR-02: AI bằng Rust + `ort` trong tiến trình riêng | **GO**, có bổ sung | D4: DirectML khớp CPU (Δ 2e-5), 25,5 ảnh/s. Driver Intel làm sập cả tiến trình, nên cách ly tiến trình là bắt buộc |
| ADR-03: một đặc tả màu, GLSL + Rust | **GO**, có bổ sung | D3: ΔE TB 0,0011, P99 0,003 (ngưỡng 0,5 / 1,5). Bước 7–10 nướng thành LUT 65³ |
| ADR-09: truyền ảnh UI ↔ core | **GO bản đã sửa** (Windows) | D2: `pa://` chỉ đạt ~80 MB/s, nên ảnh lớn đi qua SharedBuffer (25 ms) hoặc HTTP loopback (91 ms) |
| ADR-12: LibRaw chỉ unpack, demosaic tự viết | **GO** (ADR mới từ Phase 0) | D1/D1b: mở Develop P95 1,13 s, giải mã xuất 1,04 ảnh/s @45 MP |

Không giả định nào bị bác bỏ. Có ba giả định phải đổi cách làm, và các thay đổi đã được ghi vào ADR:
1. `pa://` không đủ cho ảnh lớn (ADR-09).
2. `dcraw_process` của LibRaw quá chậm (ADR-12).
3. Preview tính trực tiếp không đạt 50 fps trên GPU tích hợp (ADR-03, LUT nướng sẵn).

## 2. Số đo so với ngân sách hiệu năng

Máy đo: laptop dev i5-10300H (4 nhân / 8 luồng), GTX 1650 Ti 4 GB + Intel UHD, 16 GB RAM. Máy này **yếu hơn** máy tham chiếu (8 nhân, RTX 3050), nên con số ở đây là mức sàn.

| Thao tác | Ngân sách | Đo được | Đạt | Nguồn |
|---|---|---|:-:|---|
| Nhập + thumbnail | ≥ 30 ảnh/s | 59,7 ảnh/s (16 dòng máy, chọn ảnh nhúng nhỏ nhất đủ dùng); 128 ảnh/s (Sony A7 III) | ✅ | D1 |
| Phân tích culling | ≥ 10 ảnh/s | 25,5 ảnh/s GPU rời (DirectML) · 14,4 ảnh/s chỉ CPU. Mới gồm phát hiện mặt + embedding, chưa có landmark và chấm nét | ✅ (tạm) | D4 |
| Mở Develop, cache nóng | < 150 ms | đưa khung f16 35 MB lên canvas: 25 ms (SharedBuffer) · 91 ms (HTTP loopback) | ✅ | D2 |
| Mở Develop, cache nguội | < 1,2 s @45 MP | P95 1,13 s | ✅ (sát) | D1b |
| Kéo thanh trượt | ≥ 50 fps @2560 px | Intel UHD 60 fps (9,4 ms, LUT nướng) · GTX 1650 Ti 1–4 ms/khung. **Chưa có bước 4** (tone cục bộ) | ✅ (tạm) | D3 |
| Xuất JPEG full-size | ≥ 1 ảnh/s @45 MP | phần giải mã 1,04 ảnh/s ✅; phần màu trên CPU chỉ ~17–21 MP/s (~2,6 s/ảnh 45 MP) ❌ | ❌ | D1b, D3 |
| Bộ nhớ khi nhập 5.000 ảnh | < 2 GB RSS | chưa đo (cần catalog) | — | Phase 1 |

**Ngân sách không đạt duy nhất là xuất file.** Pipeline màu v0 đang viết f32 vô hướng, chưa tối ưu. Hướng xử lý cho Phase 2:
- dùng SIMD;
- xấp xỉ nhanh cho `pow`/`log2`/`exp2`;
- LUT 1D cho các hàm truyền;
- nếu vẫn thiếu thì chuyển sang wgpu compute.

Rủi ro này đã ghi ở [03-planning, Phase 2](../design/03-planning.md#phase-2--render--batch-export-34-tuần).

## 3. Tóm tắt từng spike

### D1, D1b: giải mã RAW ([spikes/raw-decode](../../spikes/raw-decode/README.md))
- Đọc được 25/25 file của 16 dòng máy, kể cả RAF X-Trans và thư mục có dấu tiếng Việt (bắt buộc dùng `libraw_open_wfile`).
- `dcraw_process` đơn luồng: AHD 3–8 s/ảnh, X-Trans 17–28 s. Vì vậy chuyển sang ADR-12: LibRaw (build OpenMP) chỉ `unpack`; ảnh làm việc (gộp 2×2 / 3×3) và demosaic làm bằng Rust song song.
- `unpack` của NEF/CR2 tốn ~1–1,2 s và không giảm được nữa, nên xuất phải chạy 2–3 ảnh cùng lúc.
- **D3a (chất lượng demosaic):** MHC 34,2 dB, AHD 35,7, DHT 36,6 (CPSNR). Phải nhân WB trước khi demosaic (nếu không MHC tụt 2,1 dB). MHC dùng cho preview và bản nháp; file xuất cuối cần RCD hoặc DHT (Phase 2).

### D2: truyền ảnh lên WebView ([spikes/tauri-protocol](../../spikes/tauri-protocol/README.md))
- Mọi đường qua custom scheme của WebView2 (`pa://` và `invoke` nhị phân) đều kẹt ~80 MB/s, nên một khung 35 MB mất ~450 ms ❌.
- WebView2 SharedBuffer: 25 ms ✅. HTTP loopback có token: 91 ms ✅ (dự phòng).
- Trên laptop Optimus, WebView2 mặc định chạy iGPU. Cờ `--force_high_performance_gpu` ép sang GPU rời. Mặc định của app: dùng GPU rời nếu có (là một cài đặt, không viết cứng).

### D3: tương đương màu GLSL ↔ Rust ([spikes/color-equivalence](../../spikes/color-equivalence/README.md))
- Thử 40 ảnh thật × 13 recipe (từ identity đến cực đoan): ΔE2000 TB 0,0011, P99 0,003, max 0,07 ✅. Mức lệch nhỏ hơn ngưỡng của ADR-03 khoảng 450 lần.
- Bước 7–10 (curve, HSL, vibrance, LUT) nướng thành LUT 3D 65³, nướng lại trên GPU mất 1,4 ms. Sai số của chính LUT so với tính trực tiếp: ΔE TB 0,019, P99 0,31. Sai số này là một phần của đặc tả.
- Các công thức v0 (WB Planck + Bradford, contrast log, tone map Reinhard mở rộng, HSL OkLCh, vibrance bảo vệ da) mới là bản tạm. Phase 1 sẽ tinh chỉnh bằng mắt photographer.

### D4: AI qua ONNX Runtime ([spikes/ort-ep](../../spikes/ort-ep/README.md))
- Model thử: YuNet (phát hiện mặt) và CLIP ViT-B/32 (embedding), chạy qua `ort` 2.0.0-rc.15 / ONNX Runtime 1.31.
- DirectML trên GTX 1650 Ti khớp CPU: max |Δ| 2e-5, cùng số mặt ✅.
- **DirectML trên Intel UHD làm sập cả tiến trình** bằng lỗi native trong driver (3/3 lần). Chỉ tiến trình con chết, tiến trình cha vẫn sống. Đây là bằng chứng trực tiếp cho thiết kế `pa-ai-worker` + supervisor.
- GPU tích hợp không dùng mặc định cho AI. Thứ tự chọn: GPU rời qua DirectML, rồi CPU. Lần đầu chạy, chạy thử EP với ảnh mẫu rồi đưa tổ hợp lỗi vào danh sách chặn.
- Tiền xử lý (resize) là nút cổ chai, nên phải chạy song song và pipeline với suy luận. Với DirectML, chạy từng ảnh một (batch 1) nhanh hơn lô 8 ảnh.
- **CUDA hoãn lại:** cần CUDA 13 runtime + cuDNN 9 (~1–1,5 GB). MVP chỉ đóng gói DirectML (18 MB) + CPU.

## 4. Bảng license đã xác minh

Xác minh ngày 2026-12-13, từ file license đi kèm gói (vcpkg `share/*/copyright`), metadata Cargo (`cargo metadata` của cả 4 spike) và `pnpm licenses list --prod`.

> ⚠️ Không phải tư vấn pháp lý. Phần dữ liệu huấn luyện model cần luật sư xem trước v1.0 (đã có trong rủi ro của 03-planning).

**Thư viện native đi kèm bộ cài**

| Thành phần | License | Thương mại closed-source | Điều kiện |
|---|---|:-:|---|
| LibRaw (`raw_r.dll`, bản vcpkg) | LGPL-2.1 hoặc CDDL-1.0 (chọn một) | ✅ | link động (đang làm), kèm thông báo và cách lấy mã nguồn |
| Little CMS 2 (`lcms2-2.dll`) | MIT | ✅ | kèm thông báo |
| libjpeg-turbo (`jpeg62.dll`) | IJG + BSD-3-Clause | ✅ | kèm thông báo |
| JasPer (`jasper.dll`) | JasPer License 2.0 (kiểu MIT) | ✅ | kèm thông báo. Chỉ để đọc DNG/RAW có JPEG2000, có thể bỏ khi build LibRaw |
| zlib (`libz.dll`) | zlib | ✅ | — |
| ONNX Runtime 1.31 (link tĩnh trong exe) | MIT | ✅ | kèm thông báo |
| `DirectML.dll` 18 MB | Microsoft Software License (gói redistributable) | ✅ | đã đọc điều khoản bản 1.15.4 (2026-12-26): mục 1a cho phép phân phối kèm ứng dụng Windows; kèm văn bản giấy phép |
| VC++ runtime (`VCOMP140.DLL`, OpenMP) | Microsoft redistributable | ✅ | dùng bộ cài VC++ redist chính thức |

**Crate Rust (khoảng 430 gói, gộp từ 4 spike)**
- Phần lớn là MIT / Apache-2.0 / BSD / Zlib / ISC / Unicode-3.0 / Unlicense ✅.
- **Không có GPL hoặc AGPL.**
- 5 crate MPL-2.0 (`cssparser`, `selectors`, `dtoa-short`…, đến từ Tauri/wry). MPL ràng buộc theo từng file, dùng không sửa thì không ảnh hưởng ✅.
- `webpki-root-certs` dùng CDLA-Permissive-2.0 ✅.
- Phase 1 thêm `cargo-deny` vào CI với danh sách license cho phép.

**Gói JS (prod):** React, React DOM, `@tauri-apps/api`: MIT / Apache-2.0 ✅.

**Model AI đã thử ở D4**

| Model | License code + trọng số | Dữ liệu huấn luyện | Kết luận |
|---|---|---|---|
| YuNet 2023mar (OpenCV Zoo) | MIT | WIDER FACE, điều khoản dataset hướng tới nghiên cứu (**cần kiểm tra lại**) | ✅ dùng được cho MVP, ghi vào registry `dataset` để luật sư xem |
| CLIP ViT-B/32 (OpenAI, bản ONNX của `Xenova/clip-vit-base-patch32`) | MIT | dữ liệu không công bố. Model card của OpenAI ghi việc triển khai sản phẩm là "out of scope" | ⚠️ **license cho phép, nhưng nên thay** ở Phase 3 bằng DINOv2-small hoặc MobileNetV3 (Apache-2.0). Việc gom burst chỉ cần embedding thị giác, không cần phần văn bản của CLIP |

Danh sách model bị loại vì license (YOLOv8 AGPL, RMBG-1.4, trọng số InsightFace, face parsing train trên CelebAMask-HQ) giữ nguyên như [04-analysis §3](../design/04-analysis.md#3-rủi-ro-giấy-phép-license-model--thư-viện).

## 5. Rủi ro và việc chuyển sang các phase sau

| Việc | Phase | Lý do |
|---|---|---|
| **D5: chạy lại D1–D4 trên Mac M-series** (CoreML, WKWebView, chọn `FrameTransport` cho macOS) | đầu Phase 1 | điều kiện của GO cho macOS |
| Spike bước 4 (tone cục bộ / guided filter nhiều pass) trên GPU tích hợp | Phase 1 | ngân sách 50 fps mới đo được khi chưa có bước 4 |
| Tinh chỉnh công thức màu v0 với photographer, golden test "LUT nướng vs tính trực tiếp" | Phase 1 | ADR-03 |
| `FrameTransport` (SharedBuffer + HTTP loopback), kiểm `ICoreWebView2_17` lúc khởi động | Phase 1 | ADR-09 |
| Đo bộ nhớ khi nhập 5.000 ảnh | Phase 1 | ngân sách chưa đo |
| Tối ưu pipeline màu trên CPU (SIMD, xấp xỉ nhanh) hoặc wgpu | Phase 2 | ngân sách xuất ❌ |
| Demosaic RCD/DHT (Bayer) và Markesteijn (X-Trans) tự viết | Phase 2 | ADR-12 |
| `pa-ai-worker`: supervisor, chạy thử EP, danh sách chặn GPU/driver, tiền xử lý song song | Phase 3 | ADR-02 |
| Thay CLIP bằng model embedding Apache-2.0, đo lại tốc độ (xong 2026-12-24, [báo cáo](./embedding-model.md)) | Phase 3 | license |
| Đánh giá Windows ML / OpenVINO cho GPU Intel/AMD; CUDA dạng gói tải thêm | Phase 3+ | DirectML đang ở chế độ bảo trì |
| Đo lại trên máy tham chiếu (8 nhân, RTX 3050) và máy GPU AMD | trước Phase 3 | máy dev yếu hơn |

## 6. Việc cần chủ dự án quyết

1. **Duyệt GO** cho Phase 1 (Windows), và GO có điều kiện cho macOS (D5 đầu Phase 1).
2. Đồng ý **thay CLIP** bằng model embedding Apache-2.0 ở Phase 3 (không ảnh hưởng Phase 1–2).
3. Đồng ý **chấp nhận ngân sách xuất chưa đạt** ở cuối Phase 0, và đưa phần tối ưu vào Phase 2 làm tiêu chí xong.

Khi được duyệt: đánh dấu D6 xong trong [03-planning](../design/03-planning.md), rồi bắt đầu Phase 1 bằng scaffold monorepo.
