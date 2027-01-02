# Moc Studio — Kế hoạch

> Các giai đoạn triển khai. Chỉ thiết kế/trình tự, chưa có code.
> Ước lượng dành cho **1 dev full-time** (đã xác nhận 2026-12-12), đã tính ~20% dự phòng. Lý do lộ trình dài hơn bản gốc: xem [04-analysis.md §5](./04-analysis.md#5-đánh-giá-lộ-trình-12-tuần).

## Roadmap overview

Trình tự được chọn theo nguyên tắc **giảm rủi ro kỹ thuật trước, đưa giá trị bán được sớm**:

1. **Spike (Phase 0)** để kiểm chứng ba giả định có thể làm hỏng cả kiến trúc: giải mã RAW đủ nhanh và đủ loại máy, preview và export ra cùng màu, ONNX chạy được trên GPU thật của người dùng.
2. **Nền tảng thư viện + develop + export** (Phase 1–2). Không có AI vẫn là một công cụ áp preset hàng loạt dùng được, có thể cho người dùng thử sớm.
3. **AI Culling và Smart Normalize** (Phase 3–4) là hai tính năng giúp tiết kiệm thời gian nhiều nhất. Kết thúc bằng **closed beta**.
4. **Thương mại hoá** (Phase 5) → bản 1.0.
5. **Retouch** (Phase 6–7) là bản nâng cấp trả phí. Rủi ro chất lượng cao nhất nên làm sau khi đã có người dùng thật để thu ảnh mẫu.

```text
Tháng:   1        2        3        4        5        6        7        8        9       10
P0 Spike ███
P1 Lib+Develop ░░░███████████
P2 Export                    ██████
P3 Culling                         ████████
P4 Normalize                               ████████
           Closed beta ──────────────────────────────►●  (cuối T5)
P5 Commercial                                       ██████
                         v1.0 ────────────────────────────►●  (~T7)
P6 Retouch: da + xoá vật thể                              ████████████
P7 Body reshape                                                       ████████████
```

## Phases

### Phase 0 — Spike kỹ thuật (2–3 tuần)
- **Mục tiêu:** chứng minh hoặc bác bỏ các giả định kiến trúc rủi ro nhất trước khi viết sản phẩm.
- **Trong phạm vi:**
  - Tauri v2 + React "hello" trên Windows và macOS. Phục vụ texture f16 qua `pa://`, đo băng thông.
  - LibRaw qua FFI: giải mã CR3, ARW, NEF, RAF (X-Trans), DNG. Đo thời gian embedded preview / half-size / full-size.
  - Shader WebGL2: exposure + WB + tone curve + LUT 33³ trên float texture. Đo fps ở 2560 px trên GPU tích hợp và GPU rời.
  - Bản CPU của cùng các phép đó trong Rust. Script so sánh ΔE2000 với bản GLSL (đọc pixel headless).
  - `ort` + DirectML / CoreML: chạy 1 model phát hiện mặt + 1 model embedding. Đo tốc độ và kiểm tra fallback CPU.
  - Lập bảng license cho mọi model/thư viện dự kiến dùng.
- **Ngoài phạm vi:** UI hoàn chỉnh, catalog.
- **Sản phẩm bàn giao:** repo spike, báo cáo số đo (so với bảng ngân sách hiệu năng trong [01](./01-architecture.md#cross-cutting-concerns)), bảng license đã xác minh, cập nhật ADR nếu cần.
- **Tiêu chí xong:** cả 4 giả định đạt, hoặc có ADR thay thế được ghi lại. Có quyết định go/no-go cho ADR-02 và ADR-03.
- **Phụ thuộc:** đã có máy Windows GPU NVIDIA và Mac M-series (xác nhận 2026-12-12). Máy GPU Intel/AMD bổ sung trước Phase 3. Cần bộ RAW mẫu ≥ 10 dòng máy.
- **Chuẩn bị trước khi bắt đầu:** môi trường dev, dữ liệu mẫu và repo theo [guides/dev-setup.md](../guides/dev-setup.md) (giai đoạn A–C).
- **Các bước thực hiện:** mỗi spike là một project nhỏ, độc lập trong `spikes/`, không dùng lại làm code sản phẩm.

  | Bước | Spike | Kiểm chứng | Tiêu chí đạt |
  |---|---|---|---|
  | D1 | `spikes/raw-decode` | LibRaw qua FFI Rust: embedded JPEG, half-size, full-size trên toàn bộ RAW mẫu | đọc được mọi dòng máy mẫu (hoặc lùi về embedded JPEG đúng cách); embedded preview ≤ 50 ms/ảnh; ghi bảng thời gian theo dòng máy<br>**Lần 1 (2026-12-13):** Sony A7 III ×368 đạt preview/nhập/half-size; full-size AHD không đạt ngân sách xuất → đề xuất ở 05 §2 bước 0. Còn thiếu các dòng máy khác.<br>**Lần 2 (16 dòng máy CC0):** đọc được mọi file, kể cả đường dẫn có dấu; nhập đạt khi chọn ảnh nhúng nhỏ nhất; half-size và full-size không đạt (Fujifilm X-Trans chậm nhất) → đề xuất spike D1b. |
  | D1b | `spikes/raw-decode --d1b` | LibRaw chỉ unpack (OpenMP) + demosaic/gộp điểm tự viết bằng Rust | **Xong (2026-12-13):** mở Develop P95 1,13 s ✅; xuất 1,04 ảnh/s @45 MP với 3 ảnh cùng lúc ✅ (chỉ phần giải mã); NEF/CR2 unpack ~1–1,2 s là mức sàn → ADR-12 |
  | D2 | `spikes/tauri-protocol` | Tauri v2 + React, truyền ảnh RGBA f16 qua `pa://` lên texture WebGL2 | **Xong trên Windows (2026-12-13):** `pa://` và `invoke` kẹt ~80 MB/s (~450 ms) ❌; WebView2 SharedBuffer 25 ms ✅, HTTP loopback 91 ms ✅ → sửa ADR-09. macOS đo ở D5 |
  | D3 | `spikes/color-equivalence` (+ `raw-decode --demosaic-quality`) | Shader GLSL (exposure, WB, tone curve, LUT 33³) và bản Rust CPU cùng phép, so ΔE2000 ở cùng độ phân giải | **Xong (2026-12-13):** ΔE TB 0,0011, P99 0,003 ✅ (40 ảnh × 13 recipe). Kéo thanh trượt: Intel UHD đạt 60 fps chỉ khi bước 7–10 nướng thành LUT 65³ (tính trực tiếp 44–46 fps ❌); GTX 1650 Ti 1–4 ms/khung ✅ → bổ sung ADR-03. Demosaic: MHC kém AHD 1,5 dB, phải WB trước demosaic → bổ sung ADR-12 |
  | D4 | `spikes/ort-ep` | YuNet (phát hiện mặt) + 1 model embedding qua `ort` trên DirectML (GPU rời và GPU tích hợp), CUDA, CPU | kết quả khớp CPU (sai lệch tensor < 1e-3); GPU lỗi thì tự hạ xuống CPU; ghi tốc độ ảnh/giây<br>**Xong trên Windows (2026-12-13):** DirectML GTX 1650 Ti khớp CPU (max \|Δ\| 2e-5) ✅; pipeline YuNet + CLIP 25,5 ảnh/s (GPU) / 14,4 ảnh/s (CPU) ✅ (ngân sách ≥ 10); DirectML trên Intel UHD **làm sập tiến trình** (lỗi native), chỉ sống sót nhờ tiến trình con → củng cố ADR-02. CUDA hoãn tới giai đoạn AI nặng (cần ~1–1,5 GB runtime), CoreML ở D5 |
  | D5 | — | Chạy lại D1–D4 trên Mac M-series (CoreML, WKWebView) | kết quả tương đương hoặc ghi rõ khác biệt |
  | D6 | — | Báo cáo số đo so với ngân sách hiệu năng, bảng license đã xác minh, go/no-go ADR-02/ADR-03, cập nhật docs | chủ dự án duyệt báo cáo<br>**Đã viết (2026-12-13):** [báo cáo Phase 0](../reports/phase-0-report.md). **Đã duyệt (2026-12-13):** GO cho Windows, GO có điều kiện cho macOS (D5 đầu Phase 1); thay CLIP ở Phase 3; tối ưu xuất thành tiêu chí xong Phase 2 |

  Trước D3: đặt giá trị tạm cho các công thức còn TBD trong [05 §2](./05-pipeline-spec.md#2-pipeline-màu-color-pipeline) (đường cong filmic, quy đổi Temp/Tint) để có cơ sở so sánh. Spike dùng số đo để chốt.
- **Ghi chú máy dev hiện tại:** GTX 1650 Ti 4 GB + Intel UHD, 16 GB RAM, 8 luồng, yếu hơn máy tham chiếu (RTX 3050, 8 nhân). Số đo trên máy này đại diện cấu hình thấp; khi so với ngân sách hiệu năng cần ghi rõ máy đo.

### Phase 1 — Thư viện & Develop cốt lõi (7–8 tuần)
- **Mục tiêu:** nhập một job thật vài nghìn ảnh, duyệt mượt, chỉnh màu real-time.
- **Trong phạm vi:**
  - Khởi tạo monorepo (repo-scaffold), CI build Windows + macOS.
    - **Xong phần khung (2026-12-13):** workspace pnpm + Turborepo + Cargo (`crates/*`, loại trừ `spikes/`), khoá Node 26 / pnpm 12 (mise) và Rust 1.100.1 (`rust-toolchain.toml`), Biome (gồm `noImportCycles`, thay madge vì madge chưa hỗ trợ TypeScript 7), Lefthook, commitlint (thêm type `spike`), git-cliff, `config/brand.json` + `pnpm check:brand`, CI GitHub Actions (TS, Rust khi có crate, commitlint cho PR). Build Windows + macOS thêm vào CI khi có `apps/desktop`.
  - `pa-catalog` (schema v1, migration), `pa-raw`, `pa-jobs` (hàng đợi bền vững, lớp tài nguyên).
  - W1 Nhập: thumbnail/preview, lưới ảo hoá, cờ/sao/nhãn màu, bộ lọc, phím tắt.
  - Develop: các thanh trượt cơ bản, Tone Curve (tham số + điểm), HSL 8 kênh, LUT `.cube`, histogram, trước/sau, undo/redo, copy/paste/sync.
    - **Cắt & xoay (2026-12-19):** công cụ Cắt (`R`) phủ lên ảnh: 8 tay nắm, tỉ lệ khoá (Gốc, 1:1, 5:4, 4:3, 3:2, 7:5, 16:9, tự do), đảo hướng, căn thẳng ±45° bằng kéo ngoài khung hoặc thanh trượt, xoay 90°, lưới 1/3 / tỉ lệ vàng / lưới / chéo, khung luôn nằm trong ảnh xoay. Preview cắt trên GPU (ma trận UV), xuất cắt trên CPU (`pa-render/src/crop.rs`) cùng quy ước. Zoom thêm `Ctrl` + lăn chuột quanh con trỏ, 12,5–800%.
    - **Panel dễ dùng hơn (2027-01-01):** Cắt, Xoá vật, Bóp eo gom vào một hàng nút; Ánh sáng lên đầu, tên mục dễ hiểu hơn, mục ít dùng thu gọn sẵn. Nút Tự động (`A`) và Lấy màu trắng (`I`) chỉ tính giá trị cho các thanh trượt có sẵn, pipeline màu không đổi.
    - **Chỉnh từng vùng (2027-01-02):** công cụ `M`: chỉnh riêng Người, Nền, dải chuyển, vùng tròn hoặc chỗ tô cọ; AI tìm người, cọ thêm bớt. Dán chỉnh sửa mang theo vùng Người, Nền. Công thức và số đo ở [05 §2.1](./05-pipeline-spec.md#21-chỉnh-từng-vùng). Golden nay 50 ca, đều đạt (mean ≤ 0,005, P99 ≤ 0,199).
    - **Hiệu ứng (2027-01-02):** Độ trong, khử nhiễu, viền ảnh, hạt phim; đi theo preset (trừ khử nhiễu) và đọc được từ preset `.xmp`. Công thức và số đo ở [05 §2.2](./05-pipeline-spec.md#22-hiệu-ứng-cả-ảnh).
    - **Màu theo vùng và đường cong từng kênh (2027-01-02):** bốn vòng màu cho vùng tối, vùng giữa, vùng sáng và cả ảnh, như Color Grading của Lightroom; đường cong riêng cho đỏ, lục, lam. Công thức, nguồn hiệu chỉnh và sai số ở [05 §2.3](./05-pipeline-spec.md#23-màu-theo-vùng-sáng-tối). Golden nay 74 ca, đều đạt (mean ≤ 0,009, P99 ≤ 0,411).
    - **Chỉnh nhiều ảnh một lượt (2027-01-02):** chọn nhóm ảnh ở dải ảnh, áp chỉnh sửa của ảnh đang mở cho cả nhóm hoặc chỉnh cùng lúc; chọn được phần mang theo, hoàn tác được cả lượt. Ô ở dải ảnh hiện đúng chỉnh sửa của từng ảnh. Dán và áp preset ở Thư viện dùng chung quy tắc này, nên không còn bỏ sót phơi sáng và cân bằng trắng. Quy tắc ở [05 §3.1](./05-pipeline-spec.md#31-mang-chỉnh-sửa-sang-ảnh-khác).
    - **Thư viện hiện đúng chỉnh sửa (2027-01-02):** lưới, ảnh xem lớn và màn Soát lỗi vẽ theo recipe của từng ảnh, giữ `\` để xem ảnh gốc. Ảnh đã chỉnh có dấu riêng, lọc được Đã chỉnh / Chưa chỉnh để không sót ảnh trước khi xuất (migration 0013). Vẽ từ JPEG của máy nên màu gần đúng; màn duyệt nhóm chụp liên tiếp và hộp thoại tìm ảnh khách gửi vẫn hiện ảnh gốc. Xem [05 §3.2](./05-pipeline-spec.md#32-ảnh-đã-chỉnh-ở-ngoài-màn-chỉnh-màu).
  - Preset: tạo từ ảnh hiện tại, nhập `.cube`, áp hàng loạt.
    - **Preset trực quan (2027-01-02):** mỗi preset là một ô ảnh nhỏ của ảnh đang mở, rê chuột để xem thử trên ảnh lớn. Kèm 10 ô có sẵn (Gốc và 9 bộ màu, `crates/pa-color/src/looks.rs`); màu chỉnh bằng mắt trên vài ảnh mẫu, chưa hiệu chỉnh với photographer.
    - **Đổi phím tắt (2027-01-02):** bảng phím tắt (`?`) có thêm tìm kiếm và chế độ đổi phím: gỡ, thêm, báo trùng, về mặc định. Mặc định giữ nguyên bộ phím cũ; chỉ lưu phần đã đổi, trên máy (`localStorage`). Lệnh khai báo một lần ở `lib/shortcuts.ts` của module, xem [hotkeys](../../apps/desktop/src/core/hotkeys/README.md). Chưa có xuất/nhập bộ phím.
    - **Độ đậm của preset (2027-01-02):** kéo 0–100% để giảm bớt preset đang dùng mà không mất các thanh đã tự chỉnh; mỗi ảnh nhớ preset và độ đậm của nó (`recipe.preset_ref`). Công thức ở [05 §3](./05-pipeline-spec.md#3-editrecipe--schema).
    - **Đọc preset Lightroom đủ hơn (2027-01-02):** thêm Color Grading, Split Toning, đường cong từng kênh, tỉ lệ đen trắng; đường cong được đổi sang trục của app và khớp cách Adobe nối điểm trong khoảng một mức sáng. Phần chưa làm được (Calibration, Dehaze, profile màu…) được báo tên; nhập lại thì cập nhật preset cũ. Chưa đối chiếu với preset thật và ảnh xuất từ Lightroom. Xem [05 §3](./05-pipeline-spec.md#3-editrecipe--schema).
  - `.pa.json` sidecar (tuỳ chọn), golden-image test trong CI.
    - **Sidecar xong (2026-12-20):** công tắc "Tự ghi .pa.json" theo dự án ở Cài đặt (bảng `project_setting`, migration 0004); khi bật, lưu recipe và áp preset hàng loạt đều ghi lại sidecar. Nhập xong, Thư viện hỏi khôi phục cho ảnh chưa có recipe mà có sidecar; catalog luôn thắng (ADR-04).
    - **Golden-image test xong (2026-12-14):** `pnpm test:golden` (`crates/pa-color/examples/golden.rs` + `packages/gl-pipeline/golden/run-gpu.mjs`), job `golden` trong CI (Chrome headless + SwiftShader). Ảnh test 384×256 sinh bằng thuật toán, 11 recipe (WB, EV, contrast, curve, HSL, vibrance/sat, LUT sáng tạo, tổ hợp cực đoan). Máy dev (i5-10300H, Intel UHD qua ANGLE D3D11, và SwiftShader): mọi ca đạt, ΔE2000 mean ≤ 0,003, P99 = 0, max ≤ 1,14 (ngưỡng ADR-03: mean ≤ 0,5, P99 ≤ 1,5).
    - **Highlights / Shadows / Whites / Blacks và khôi phục vùng cháy xong (2026-12-22):** bước 4 và phần còn thiếu của bước 0, công thức ở [05 §2](./05-pipeline-spec.md#2-pipeline-màu-color-pipeline). Mask tính một lần ở Rust, dùng chung cho preview và file xuất. Golden nay 15 recipe, đều đạt (mean ≤ 0,004, P99 = 0, max ≤ 1,18). Máy dev: kéo thanh trượt trên ảnh 3012×2012 mất 15,7 ms/khung trên Intel UHD, có hay không có bước 4 như nhau; chi phí khi xuất ở [báo cáo đo xuất](../reports/phase-2-export-bench.md). Preset `.xmp` đã nhập trước đây có sẵn bốn giá trị này, nay bắt đầu có tác dụng. Hằng số chưa hiệu chỉnh với photographer.
- **Ngoài phạm vi:** AI, xuất file, license.
- **Sản phẩm bàn giao:** bản build nội bộ (alpha) cho 2–3 photographer quen dùng thử phần duyệt/chỉnh.
- **Tiêu chí xong:** nhập 3.000 RAW 24–45 MP không treo UI; đạt ngân sách hiệu năng develop; ΔE preview so với CPU trong ngưỡng ADR-03; không crash trong phiên 2 giờ.
- **Phụ thuộc:** Phase 0.

### Phase 2 — Render & Batch Export (3–4 tuần)
- **Mục tiêu:** xuất file ra đúng màu như preview, nhanh và an toàn.
- **Trong phạm vi:** `pa-render` (full-size CPU, demosaic tự viết theo ADR-12, gồm Markesteijn cho X-Trans), libvips (resize Lanczos, sharpen đầu ra, ICC, mozjpeg/TIFF 16-bit, EXIF/XMP), ExportProfile, mẫu tên file, xử lý trùng tên, hàng đợi xuất (tạm dừng/huỷ/chạy tiếp), báo cáo lỗi.
- **Ngoài phạm vi:** watermark (TBD), xuất lên dịch vụ ngoài.
- **Sản phẩm bàn giao:** alpha 2. Người dùng làm được trọn job "nhập → áp preset → xuất".
- **Tiêu chí xong:** 1.000 ảnh xuất không lỗi; ΔE file xuất so với preview trong ngưỡng; tốc độ ≥ 1 ảnh/giây (45 MP, 8 nhân).
- **Rủi ro đã biết (D3):** pipeline màu v0 trên CPU (f32 vô hướng) chỉ đạt ~17 MP/s, tức ~2,6 s cho phần màu của một ảnh 45 MP trên máy 4 nhân. Cần SIMD (`wide`/`std::simd`), xấp xỉ nhanh cho `pow`/`log2`/`exp2`, và LUT 1D cho các hàm truyền; nếu vẫn thiếu thì dùng wgpu compute.
- **Đo trước tối ưu (2026-12-14, máy dev i5-10300H):** 0,13 ảnh/s @45 MP khi chạy 3 ảnh đồng thời, thiếu khoảng 4× so với mục tiêu tương đương trên máy dev (~0,5 ảnh/s). Màu chiếm 53% (11 MP/s), encode JPEG 26%, demosaic 13% (45 MP/s), unpack 8%. Chi tiết: [báo cáo đo xuất](../reports/phase-2-export-bench.md).
- **Tối ưu bước 1–2 (2026-12-14, máy dev):** khâu màu dùng bảng tra 1D + ma trận gộp + nội suy tứ diện nhanh (11 → 44 MP/s), encode JPEG chuyển sang `jpeg-encoder` SIMD (nhanh 2,6×). Tuần tự 6,5 s → 2,46 s/ảnh 37 MP; 3 ảnh đồng thời đạt ~0,46 ảnh/s @45 MP (mục tiêu ~0,5). Golden test ADR-03 vẫn ĐẠT. Còn lại: demosaic, chạy chồng ảnh.
- **Tối ưu bước 3 (2026-12-14, máy dev):** demosaic nhánh nhanh vùng trong (45 → 343 MP/s), sửa lỗi lệch màu ở viền ảnh (Bayer kẹp sai kênh, góc X-Trans thiếu R/B). Tuần tự 2,14 s/ảnh 37 MP; **3 ảnh đồng thời ~0,57 ảnh/s @45 MP, đạt mục tiêu máy dev**. Còn lại: chạy chồng ảnh, LUT sáng tạo khi xuất, đo máy tham chiếu.
- **LUT sáng tạo khi xuất (2026-12-19):** kho LUT theo nội dung `<dự án>/luts/<sha256>.cube`, `lut_ref.hash` = `sha256:<hex>` (05 §3). Job xuất tra LUT theo hash (đọc một lần mỗi lô); ảnh tham chiếu LUT không có trong dự án được báo lỗi thay vì xuất sai màu. Preview Develop nạp LUT theo `lut_ref` khi mở ảnh, áp preset, hoàn tác hay dán recipe. Recipe cũ dạng `local:<tên>` cần chọn lại file `.cube`.
- **Hàng đợi xuất (2026-12-19):** mỗi lô là một nhóm job (`job_group`, migration 0003), mỗi ảnh một job `export.photo`, tối đa 3 ảnh cùng lúc (giới hạn theo loại trong `pa-jobs`). Tên file đích lập cho cả lô lúc xếp (`plan_output_paths`): job song song không tranh tên, chạy lại sau crash ghi đè đúng file thay vì sinh `_1`. Tạm dừng / tiếp tục / huỷ / thử lại ảnh lỗi theo lô, bền qua lần mở app; báo cáo và lỗi từng ảnh đọc từ DB. Chưa kiểm thử trên app thật với lô lớn (tiêu chí 1.000 ảnh).
- **Chạy chồng ảnh (2026-12-19, máy dev):** đo lại, không cần pipeline chồng khâu riêng. 3 job xuất đồng thời đã chồng các khâu đơn luồng lên nhau; K=3 → 4 không tăng (0,64 ảnh/s @45 MP), CPU 84–88% (gần bão hoà). Nút cổ chai còn lại: khâu màu theo điểm ảnh (~160 ns/điểm/luồng, nghi thiếu cache do LUT 65³ f32 3,3 MB). Còn lại: tối ưu khâu màu, đo máy tham chiếu.
- **Tối ưu khâu màu (2026-12-19, máy dev):** đường AVX2 trong `pa-color` (8 điểm ảnh một lần, gather, trùng bit bản vô hướng), nội suy tứ diện không rẽ nhánh, ảnh xoay xử lý theo dải (ảnh dọc trước chậm hơn 35%), lượng tử ngay trong vòng lặp (bỏ bộ đệm f32 ~444 MB/ảnh). Khâu màu 864 → 341 ms/ảnh 37 MP; **3 ảnh đồng thời 0,91 ảnh/s @45 MP** (trước 0,57–0,64). Golden test ADR-03 vẫn ĐẠT, ΔE không đổi. Nút cổ chai mới: unpack (33%) và encode JPEG (39%), đều đơn luồng. Còn lại: encode JPEG song song, đo máy tham chiếu.
- **Encode JPEG song song (2026-12-19, máy dev):** cắt dải 256 hàng, encode song song, ghép bằng restart marker (trùng từng byte với encode một luồng cùng interval). Encode 599 → 156 ms/ảnh; xuất tuần tự 1,54 → 1,05 s/ảnh; **3–4 ảnh đồng thời ≈ 1,0–1,07 ảnh/s @45 MP** (+8%, CPU 83–88%, gần bão hoà). Còn lại: đo máy tham chiếu, tiêu chí 1 000 ảnh.
- **EXIF, XMP và ICC khi xuất (2026-12-19):** mọi file xuất (JPEG, TIFF 16-bit) nhúng profile ICC sRGB v2 tự sinh (kiểm bằng `moxcms` và LittleCMS: chuyển sang sRGB chuẩn lệch ≤ 1 mức 8-bit). EXIF: máy, ống kính, ISO, tốc độ, khẩu, tiêu cự, giờ chụp (giờ đồng hồ máy ảnh + múi giờ, khớp EXIF gốc của D850), ColorSpace sRGB, Orientation = 1. Tác giả, bản quyền nhập ở form xuất, ghi vào EXIF và XMP (Unicode, giữ dấu tiếng Việt); có tuỳ chọn không ghi thông tin chụp. `Software` lấy từ `package_info` (ADR-11). TIFF tự ghi (thay `TiffEncoder` của `image`, không ghi được EXIF). Nguồn JPEG (`PreviewOnly`) giữ nguyên EXIF gốc. Chưa có: GPS (LibRaw chưa trả qua `pa-raw`), AdobeRGB/P3, sharpen đầu ra.
- **Làm nét đầu ra (2026-12-20, máy dev):** `pa-render/src/sharpen.rs`, unsharp mask trên luma sau resize, chọn nơi xem (Màn hình / Giấy bóng / Giấy mờ) và mức (Nhẹ / Chuẩn / Cao) trong form xuất; preset "Xem online" và "Mạng xã hội" bật sẵn Màn hình · Chuẩn. Chi phí ~2 ns/điểm ảnh (69 ms/ảnh 34,6 MP khi chạy tuần tự); thông lượng full-size K=3 giảm ~7% (0,95 → 0,88 ảnh/s @45 MP, CPU ~88%); ở cạnh dài 3000 px không đo được khác biệt. Còn lại: AdobeRGB/P3, GPS, đo máy tham chiếu, tiêu chí 1 000 ảnh.
- **Phụ thuộc:** Phase 1.

### Phase 3 — AI Culling (4–5 tuần)
- **Mục tiêu:** tự gom burst và đề xuất Pick/Reject đủ tốt để người dùng chỉ còn duyệt lại.
- **Trong phạm vi:** `pa-ai-worker` + giao thức RPC, chọn EP và fallback, model pack culling (phát hiện mặt, landmark, embedding), chấm nét (toàn ảnh + trên mặt), mắt nhắm, gom burst, màn so sánh, thanh "độ nghiêm", bộ lọc theo điểm.
- **Ngoài phạm vi:** điểm thẩm mỹ/biểu cảm, gom theo người.
- **Sản phẩm bàn giao:** alpha 3, bộ dữ liệu đánh giá nội bộ (≥ 5 job thật đã được photographer gắn nhãn Pick).
- **Tiêu chí xong:** trên bộ đánh giá: recall của tấm "photographer chọn" trong tập AI-Pick ≥ 90%; tỉ lệ Reject sai ≤ 2%; phân tích ≥ 10 ảnh/giây trên máy tham chiếu.
- **Phụ thuộc:** Phase 1 (catalog, jobs). Spike `ort` ở Phase 0.
- **Tiến độ:**
  - **2026-12-20, bước 1, worker + RPC:** `crates/pa-ai` (giao thức, kế hoạch EP, supervisor) và `crates/pa-ai-worker` (`ort` 2.0.0-rc.15). Trên máy dev, kế hoạch tự động là DirectML #1 (GTX 1650 Ti) → CPU, bỏ Intel UHD và Basic Render. YuNet mở trên DirectML trong 2,1 s (bản debug). Giả lập sập worker → hạ về CPU, nạp lại model, chạy lại yêu cầu; kết quả lệch tối đa 4,3e-6 so với DirectML.
  - **2026-12-20, bước 2, phân tích ảnh trong app:** `pa-ai` có registry model (kiểm SHA-256), tiền/hậu xử lý YuNet và CLIP, số đo độ nét/mờ/phơi sáng. Catalog có bảng `analysis` (migration 0005). App có nút "Phân tích AI", khung mặt ở chế độ xem lớn, khối AI trong Cài đặt; GPU bị chặn được lưu giữa các lần mở app. Máy dev, 349 preview: 16,4 ảnh/s trên GTX 1650 Ti (đạt ngân sách ≥ 10), 7,3 ảnh/s khi chỉ có CPU (**chưa đạt**). Trên app thật: 349 ảnh trong ~26 s kể cả khởi động; giết worker giữa chừng thì chạy tiếp trên CPU, không mất ảnh.
  - **Gom nhóm và đề xuất (2026-12-20):** crate `pa-culling`, bảng `burst_group`/`quality_score`, thanh lọc tự động với "độ nghiêm", màn duyệt nhóm, lọc theo điểm và thu gọn nhóm. Thử trên 349 ảnh cưới **photographer đã chọn sẵn**: 29 nhóm (73 ảnh, xem tận mắt một phần: gom đúng); độ nghiêm 0,5 Pick 297 ảnh, Reject 0 (loại nhầm 0%); mỗi lần lọc ~0,1 s. Bộ này không có ảnh hỏng nên **chưa đo được** recall của Pick trên job thô; ảnh hỏng mới chỉ kiểm bằng làm mờ nhân tạo (ảnh giữ thấp nhất 36, ảnh mờ sigma 4 px cao nhất 8, ngưỡng 14).
  - **Mắt nhắm (2026-12-20):** `tools/model-export` (uv) chuyển MediaPipe sang ONNX, file ra trùng từng byte giữa các lần chạy. Face Mesh v1 + EAR **bị bỏ**: mắt nhắm rõ cho EAR ngang mắt mở. Thay bằng Face Landmarker v2 + blendshape (`eyeBlink`). Trên ảnh tĩnh, mắt nhắm, nhìn xuống và cười híp cho `eyeBlink` gần như nhau, nên `pa-culling@2` chỉ chấm mắt **trong burst** (so với chính người đó ở tấm khác) và không loại ảnh vì mắt. Máy dev, 349 preview, 2 luồng: 15,7 ảnh/s trên GTX 1650 Ti (trước 16,2), 8,5 ảnh/s CPU. **Chưa hiệu chỉnh** ngưỡng trên burst có chớp mắt thật (bộ ảnh hiện có là ảnh đã chọn).
  - Còn lại: bộ dữ liệu đánh giá (cần burst thô có chớp mắt); đóng gói model kèm bộ cài; probe so golden lúc chạy lần đầu; tăng tốc khi chỉ có CPU.

### Phase 4 — Smart Normalize (4–5 tuần)
- **Mục tiêu:** áp một preset lên cả job mà sáng và màu đồng đều theo cảnh.
- **Trong phạm vi:** gom cụm cảnh, ước lượng EV/WB (thống kê + vùng da), lớp `normalize` tách riêng trong recipe, màn duyệt theo cụm, "áp cho cả cụm", độ mạnh chuẩn hoá. *Tuỳ chọn:* model học (3D-LUT predictor / Tiny-CNN) nếu có dữ liệu phù hợp license.
- **Ngoài phạm vi:** học phong cách cá nhân.
- **Sản phẩm bàn giao:** **Closed beta** cho 10–20 photographer (Windows + Mac). Có kênh thu thập phản hồi và crash report.
- **Tiêu chí xong:** trên bộ đánh giá: độ lệch EV giữa các ảnh trong cùng cụm sau chuẩn hoá ≤ 0,15 EV (trung vị); ≥ 70% ảnh không cần chỉnh lại EV/WB theo đánh giá của người dùng beta.
- **Phụ thuộc:** Phase 2, Phase 3 (dùng chung Analysis mặt).
- **Tiến độ:**
  - **2026-12-22, bản đầu chạy trọn trong app:** crate `pa-normalize` (đo, chia cảnh, giải EV/WB, độ tin kèm lý do), bảng `scene`/`scene_photo` (migration 0007), job đo ảnh, lệnh `normalize_*`, màn **Cảnh** (`/normalize`): duyệt theo cảnh, chỉnh cả cảnh, khoá, tách, gộp, trước/sau, mục tiêu chung; mục "Cân theo cảnh" và "áp cho cả cảnh" ở Chỉnh màu. Đặc tả: [05 §5](./05-pipeline-spec.md#5-smart-normalize).
  - **Số đo trên máy dev, một job cưới 349 ảnh** ([báo cáo](../reports/phase-4-normalize.md)): 31 cảnh; độ lệch sáng da trong cảnh 0,27 → **0,13 EV** (tiêu chí ≤ 0,15); cân lần đầu 314 ảnh mất 40 s, cân lại ~0,1 s; kéo thanh trượt cả cảnh giữ 60 fps trên Intel UHD.
  - **Kèm theo:** đọc RAW nay phát hiện file bị cụt (chép dở từ thẻ nhớ) và báo tên file cùng số MB thiếu, thay vì cho ra ảnh hỏng.
  - **2026-12-24, nền phơi sáng theo ảnh (engine màu 2):** ảnh vừa mở sáng như JPEG của máy; dự án cũ giữ nguyên hình tới khi người dùng chuyển. Kèm theo ở Chỉnh màu: ảnh lên ngay từ JPEG rồi đổi êm sang RAW, tải sẵn ảnh kề, giữ mức phóng khi chuyển ảnh, gõ số vào thanh trượt, dải ảnh ảo hoá. Đặc tả: [05 §2](./05-pipeline-spec.md#2-pipeline-màu-color-pipeline).
  - **2026-12-24, thay CLIP bằng MobileNetV3** cho embedding ảnh: gói model culling ~359 → ~19 MB, gom thêm 7 nhóm CLIP bỏ sót trên job thử, phân tích nhanh hơn; dự án cũ chỉ cập nhật phần embedding ([báo cáo](../reports/embedding-model.md)).
  - **2026-12-24, màu da chuẩn theo dự án:** chọn một ảnh có da ưng ý, mọi cảnh chưa khoá được cân cho giống; thêm thanh tông lục / hồng chung. Đặc tả: [05 §5.2](./05-pipeline-spec.md#52-ước-lượng-cho-mỗi-cụm); số đo: [báo cáo](../reports/phase-4-normalize.md).
  - Còn lại: hiệu chỉnh trên nhiều job và nhiều máy ảnh; tiêu chí ≥ 70% cần photographer dùng thử; closed beta, kênh phản hồi, crash report. Bộ cài Windows chưa ký số đã có, kèm đủ model và log ra file ([hướng dẫn](../guides/windows-installer.md)).

### Phase 5 — Thương mại hoá (3–4 tuần)
- **Mục tiêu:** bán được, cài được, tự cập nhật.
- **Trong phạm vi:** Cloud API (license, thiết bị, manifest cập nhật, model pack) **hoặc** tích hợp dịch vụ license có sẵn; tích hợp thanh toán; `pa-license` (token, ân hạn offline); Tauri updater (kênh stable/beta); ký số Windows (OV/EV, hoặc Azure Trusted Signing) và macOS (Developer ID + notarize); trang tải/landing; điều khoản, chính sách quyền riêng tư, màn thông báo license bên thứ ba.
- **Ngoài phạm vi:** preset studio đồng bộ, Admin web đầy đủ.
- **Sản phẩm bàn giao:** **v1.0**.
- **Tiêu chí xong:** cài sạch trên Windows 10/11 và macOS 13+ không có cảnh báo chặn; kích hoạt/huỷ kích hoạt/đổi máy hoạt động; cập nhật tự động từ 1.0.0 lên 1.0.1 thành công.
- **Phụ thuộc:** Phase 4 (có thể làm song song từ cuối Phase 4).

### Phase 6 — Retouch: làm mịn da & xoá vật thể (6–7 tuần)
- **Mục tiêu:** bỏ bớt các thao tác Photoshop phổ biến nhất.
- **Trong phạm vi:** model pack retouch; phân vùng da (mặt + cơ thể) bằng model license thương mại; làm mịn da kiểu frequency separation (shader preview + CPU export); cọ mask; LaMa inpainting theo tile (crop quanh mask, ghép lại); kiểm thử tương đương cho các thao tác cục bộ.
- **Ngoài phạm vi:** Generative Fill.
- **Sản phẩm bàn giao:** v1.1 (tính năng trả phí `retouch`).
- **Tiêu chí xong:** inpainting mask ≤ 5% diện tích ảnh trong < 3 s trên máy tham chiếu; người dùng beta đánh giá ≥ 4/5 về độ giữ kết cấu da.
- **Phụ thuộc:** v1.0.
- **Tiến độ:**
  - **2026-12-24, làm mịn da:** hai thanh Làm mịn và Đều màu trong màn Chỉnh màu, có trong bản xuất. Đặc tả: [05 §6.1](./05-pipeline-spec.md#61-làm-mịn-da); số đo: [báo cáo](../reports/phase-6-skin.md).
  - **2026-12-25, xoá vật thể:** cọ tô hoặc khoanh trong màn Chỉnh màu (`Q`), thử cách khác, khôi phục từng vùng, có trong bản xuất. Khoảng 1 giây mỗi vật trên máy dev. Đặc tả: [05 §6.2](./05-pipeline-spec.md#62-xoá-vật-thể); số đo: [báo cáo](../reports/phase-6-object-removal.md).
  - **2026-12-26, chỉnh da từng người:** trong một ảnh, bấm vào khuôn mặt để đặt mức riêng cho người đó; người khác theo mức chung. Đặc tả: [05 §6.1](./05-pipeline-spec.md#61-làm-mịn-da).
  - **2026-12-26, chỉnh da hàng loạt:** áp mức da của một ảnh cho cả cảnh, cho ảnh đã Giữ hoặc cả dự án, và cho vùng chọn ở Thư viện; hoàn tác được cả lượt. Đặc tả: [05 §6.1](./05-pipeline-spec.md#61-làm-mịn-da).
  - **2026-12-26, thử nhận diện khuôn mặt:** AuraFace (Apache-2.0) xếp đúng bốn người chính của một đám cưới, 2 mặt sai trên 385; khách ít ảnh còn lẫn. Số đo: [spike](../../spikes/face-identity/results/face-identity-2026-12-26-i5-10300H.md).
  - **2026-12-26, một người ở mọi ảnh:** chọn một người ở mục Da, app tìm người đó trong cả dự án để xem lại rồi áp cùng mức da; nhớ lựa chọn, hoàn tác được, xoá được dữ liệu khuôn mặt. Đặc tả: [05 §6.1](./05-pipeline-spec.md#61-làm-mịn-da).
  - Còn lại: đóng gói model retouch, photographer đánh giá, kiểm trên máy tham chiếu.

### Phase 7 — Body reshape hàng loạt (6–8 tuần)
- **Mục tiêu:** bóp eo/kéo chân theo mức cài đặt mà không làm cong hậu cảnh.
- **Trong phạm vi:** pose (model license thương mại, vd. RTMPose), matting chủ thể, chọn người mục tiêu (embedding khuôn mặt), trường biến dạng TPS/MLS chỉ trên chủ thể, lấp phần nền bị lộ bằng inpainting, hàng "cần duyệt" theo độ tin cậy.
- **Ngoài phạm vi:** chỉnh mặt (mắt to, gọt cằm), đây là quyết định sản phẩm/đạo đức cần bàn riêng.
- **Sản phẩm bàn giao:** v1.2.
- **Tiêu chí xong:** ≤ 5% ảnh có artefact nhìn thấy được ở mức 30% trên bộ đánh giá; xử lý ≤ 4 s/ảnh trên máy tham chiếu.
- **Phụ thuộc:** Phase 6 (inpainting, hạ tầng mask).
- **Tiến độ 2026-12-26, bóp eo:** công cụ có người chỉ dẫn (`W`) đã xong, có trong bản xuất ([báo cáo](../reports/phase-7-waist.md)). Còn lại: thử trên ảnh cưới thật, kéo chân, gợi ý vị trí bằng pose, chạy hàng loạt.

### Phase 8+ — Mở rộng (chưa lên lịch)
- Generative Fill qua cloud proxy có tính credit.
- Nhập preset Lightroom `.xmp`: đã có từ Phase 1; còn thiếu Calibration, Dehaze, Texture, Point Color và profile màu.
- Đẩy ảnh đã xuất lên **Framory** (section theo thư mục/cụm cảnh).
- Gom theo người (face clustering), điểm biểu cảm.
- Preset studio đồng bộ, chợ preset.
- Xuất bằng wgpu compute để tăng tốc.

## Milestones

| Mốc | Mục tiêu (từ lúc bắt đầu) | Gắn với phase |
|---|---|---|
| Go/no-go kiến trúc | Tuần 3 | P0 |
| Alpha nội bộ (duyệt + chỉnh) | ~Tháng 2,5 | P1 |
| Trọn luồng nhập → preset → xuất | ~Tháng 3 | P2 |
| Closed beta (Culling + Normalize) | ~Tháng 5 | P3–P4 |
| **v1.0 phát hành thương mại** | ~Tháng 6,5–7 | P5 |
| v1.1 Retouch (da + xoá vật thể) | ~Tháng 8,5 | P6 |
| v1.2 Body reshape | ~Tháng 10 | P7 |

## Risks & mitigations

| Rủi ro | Tác động | Khả năng | Giảm thiểu |
|---|---|---|---|
| Model dùng license không cho thương mại (YOLOv8 AGPL, RMBG-1.4, dataset CelebAMask-HQ, model InsightFace) | Cao | Cao (nếu giữ nguyên bản gốc) | Bảng license ở P0; chỉ dùng Apache/MIT/BSD có nguồn dữ liệu rõ; lưu `license_notice` trong ModelPack; nhờ tư vấn pháp lý trước v1.0 |
| Màu preview ≠ màu xuất | Cao | Trung bình | ADR-03: một spec, golden test chạy trong CI ở mọi PR |
| Màu khởi điểm khác Lightroom ("Adobe Standard") khiến người dùng chê | Cao | Cao | Profile màu camera riêng (DCP-like) cho 10 dòng máy phổ biến nhất ở VN; preset "LR-like base"; thu phản hồi từ beta |
| GPU/driver đa dạng trên Windows làm AI lỗi hoặc chậm | Trung bình | Cao | Worker tách tiến trình, fallback CPU, danh sách GPU đã test, gói chẩn đoán |
| Hiệu năng không đạt với RAW 45–60 MP | Trung bình | Trung bình | Đo ở P0; giải mã half-size cho develop; xuất song song có giới hạn RAM |
| Phạm vi quá rộng với 1 dev | Cao | Cao | Cắt retouch khỏi v1.0; tiêu chí xong rõ ràng; không thêm tính năng giữa phase |
| Camera mới (format RAW mới) chưa được LibRaw hỗ trợ | Trung bình | Trung bình | Fallback embedded JPEG; theo dõi bản phát hành LibRaw; cân nhắc DNG Converter |
| Antivirus/SmartScreen chặn bộ cài | Trung bình | Trung bình | Ký số ngay từ beta; không dùng packer/obfuscator; nộp mẫu cho các hãng AV |
| Chất lượng body reshape gây artefact, ảnh hưởng uy tín | Cao | Trung bình | Mặc định tắt; hàng "cần duyệt"; giới hạn mức tối đa; phát hành dạng beta |
| Crack/chia sẻ key | Thấp–TB | Cao | Ràng buộc thiết bị mềm + giá hợp lý; tính năng cloud (preset, model pack mới) là lợi ích của bản chính hãng |
| Cạnh tranh (Aftershoot, Imagen, Evoto, Excire…) | Trung bình | Cao | Khác biệt bằng: chạy local, giá theo thị trường VN, preset/phong cách cưới Việt, tích hợp Framory, hỗ trợ tiếng Việt |
| DirectML ngừng phát triển tích cực | Trung bình | Trung bình | Trừu tượng hoá EP; đánh giá Windows ML / OpenVINO / CUDA EP |

## Open planning questions (TBD)

- ~~Full-time hay part-time?~~ → **full-time** (chốt 2026-12-12).
- Bộ dữ liệu đánh giá (job thật có nhãn Pick của photographer) lấy từ đâu, có thoả thuận dùng dữ liệu chưa?
- Ngân sách mua thiết bị test (GPU AMD/Intel, máy Mac) và chứng chỉ ký số.
- Beta tester: danh sách 10–20 photographer, kênh liên lạc (Zalo group/Discord)?
- Tự xây license server (Phase 5) hay dùng dịch vụ có sẵn (giảm 1–2 tuần)?
- Phát hành Windows trước, macOS sau, hay cùng lúc?
