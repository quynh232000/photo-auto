# Phase 2: đo tốc độ xuất full-size

Ngày đo: 2026-12-14. Máy: dev box (laptop i5-10300H 4 nhân / 8 luồng, 16 GB, Windows). Máy tham chiếu (8 nhân) chưa đo.

Công cụ: `crates/pa-render/examples/export_bench.rs` (`render_raw_to_file_timed`). Recipe kiểu preset cưới (WB, EV, contrast, curve, HSL, vibrance), JPEG q92 full-size, không resize. Bộ ảnh `D:\dev\raw-samples\pixls`: 24 file, 16 dòng máy, 20–61 MP (trung bình 36,9 MP). Số liệu từng file: [data/export-bench-2026-12-14-dev-pixls.csv](data/export-bench-2026-12-14-dev-pixls.csv).

## Kết quả trước tối ưu (baseline)

Mục tiêu (01-architecture): ≥ 1 ảnh/s @45 MP trên máy 8 nhân, tương đương khoảng 0,5 ảnh/s trên máy dev.

| Lượt | Kết quả | So với mục tiêu máy dev |
| --- | --- | --- |
| Tuần tự | 0,15 ảnh/s (6,5 s/ảnh, trung bình 36,9 MP) | |
| 1 ảnh đồng thời | 0,09 ảnh/s @45 MP (4,2 MP/s) | |
| 2 ảnh đồng thời | 0,11 ảnh/s @45 MP (4,9 MP/s) | |
| 3 ảnh đồng thời | **0,13 ảnh/s @45 MP** (6,0 MP/s) | **thiếu ~4×** |

Lượt "1 ảnh đồng thời" chậm hơn lượt tuần tự (cùng cách chạy) vì laptop hạ xung khi nóng sau vài phút chạy liên tục. Số đo trên máy này nên coi là cận dưới.

## Thời gian từng khâu (lượt tuần tự, trung bình mỗi ảnh)

| Khâu | Thời gian | Tỉ trọng | Tốc độ | Ghi chú |
| --- | --- | --- | --- | --- |
| Unpack (LibRaw) | 548 ms | 8% | | đơn luồng; RAF/NEF/CR2/ORF nén chậm nhất (0,6–1,0 s) |
| Demosaic | 812 ms | 13% | 45 MP/s | MHC 5×5; mỗi mẫu đều kẹp biên + `match` mẫu CFA |
| **Màu (`pa-color` CPU)** | **3 433 ms** | **53%** | **11 MP/s** | 9 `powf` + 3 `log2`/`exp2` mỗi điểm ảnh, f32 vô hướng; gồm cả nướng LUT 65³ |
| Resize | 40 ms | 1% | | không resize trong lượt này (chỉ lượng tử hoá 8-bit) |
| **Encode JPEG + ghi** | **1 657 ms** | **26%** | ~22 MP/s | encoder của crate `image`, đơn luồng |

## Kết luận baseline và hướng tối ưu

Nút cổ chai là khâu màu (53%) và encode JPEG (26%), đúng như rủi ro đã ghi ở Phase 2 (D3: ~17 MP/s phần màu). Thứ tự tối ưu đề xuất:

1. **Màu:** thay hàm truyền (`powf`, `log2`/`exp2`) bằng bảng tra 1D có nội suy, gộp contrast + Reinhard thành một hàm theo kênh, tách xoay ảnh khỏi vòng lặp điểm ảnh. Kiểm chứng bằng golden test (sai lệch với GPU vẫn phải trong ngưỡng ADR-03). Mục tiêu ≥ 60 MP/s trên máy dev.
2. **Encode:** encoder JPEG nhanh hơn (SIMD) hoặc libjpeg-turbo. Mục tiêu nhanh gấp 2–3×.
3. **Demosaic:** nhánh nhanh cho vùng trong (không kẹp biên, không `match` mỗi mẫu). Mục tiêu ≥ 150 MP/s.
4. **Chạy chồng ảnh:** cho unpack (đơn luồng) của ảnh sau chạy song song với màu/encode của ảnh trước.

Ước tính sau bước 1–3: khoảng 2 s/ảnh 37 MP trên máy dev, tức khoảng 0,4 ảnh/s @45 MP tuần tự, và có thể đạt 0,5 ảnh/s khi chạy chồng ảnh. Cần đo lại sau mỗi bước.

## Sau tối ưu bước 1–3 (2026-12-14, cùng máy, cùng bộ ảnh)

| Bước | Thay đổi | CSV |
| --- | --- | --- |
| 1a | Màu: hàm truyền (contrast + Reinhard, gamma, sRGB OETF) thành bảng tra 1D có nội suy (`TransferLut`, 1024 mẫu mỗi quãng tám); gộp ma trận camera→Rec.2020 với WB/EV thành một ma trận | [color-lut](data/export-bench-2026-12-14-dev-pixls-color-lut.csv) |
| 1b | Màu: nội suy tứ diện LUT 65³ miền `[0,1]` (`Lut3D::sample_tetrahedral_unit`) không chia, không `floor`, chỉ số phẳng: 15,4 → 27,9 MP/s mỗi luồng | [color-tetra](data/export-bench-2026-12-14-dev-pixls-color-tetra.csv) |
| 2 | Encode: crate `jpeg-encoder` (SIMD AVX2) thay encoder của `image` | [jpeg-encoder](data/export-bench-2026-12-14-dev-pixls-jpeg-encoder.csv) |
| 3 | Demosaic: nhánh nhanh cho vùng trong (đọc hàng dạng slice, WB tra theo vị trí trong mẫu, X-Trans dùng bảng hệ số 36 vị trí); sửa lỗi biên (xem dưới) | [demosaic](data/export-bench-2026-12-14-dev-pixls-demosaic.csv) |

Thời gian trung bình mỗi ảnh (lượt tuần tự, 36,9 MP):

| Khâu | Baseline | Sau 1a | Sau 1b | Sau 2 | Sau 3 |
| --- | --- | --- | --- | --- | --- |
| Unpack | 548 ms | | 522 ms | 531 ms | 533 ms |
| Demosaic | 812 ms (45 MP/s) | | 792 ms | 416 ms* | **107 ms** (343 MP/s) |
| Màu | 3 433 ms (11 MP/s) | 999 ms (37 MP/s) | 855 ms (43 MP/s) | 840 ms (44 MP/s) | 836 ms |
| Resize | 40 ms | | 40 ms | 40 ms | 41 ms |
| Encode JPEG | 1 657 ms | | 1 647 ms | **628 ms** | 626 ms |
| **Tổng** | 6,5 s | 3,98 s | 3,86 s | 2,46 s | **2,14 s** |

\* Demosaic không đổi code giữa lượt 1b và 2; chênh lệch do máy hạ xung khi nóng (lượt 2 chạy khi máy nguội hơn). Số demosaic trước bước 3 dao động ±50%.

Thông lượng (ước tính @45 MP):

| Số ảnh đồng thời | Baseline | Sau 1b | Sau 2 | Sau 3 |
| --- | --- | --- | --- | --- |
| 1 | 0,09 | 0,16 | 0,33 | 0,38 |
| 2 | 0,11 | 0,30 | 0,43 | 0,52 |
| 3 | 0,13 | 0,34 | 0,46 | **0,57** |

**Đạt mục tiêu máy dev (~0,5 ảnh/s @45 MP) khi chạy 2–3 ảnh đồng thời.** Nhanh hơn baseline 4,4×. Tỉ trọng hiện tại: màu 39%, encode 29%, unpack 25% (đơn luồng), demosaic 5%. Mục tiêu gốc ≥ 1 ảnh/s trên máy tham chiếu 8 nhân cần đo trên máy đó.

Kiểm chứng:

- Demosaic (`pa-render`): test ảnh một màu cho cả 4 kiểu mẫu Bayer và X-Trans, gồm cả viền ảnh; test nhánh nhanh trùng nhánh biên trên ảnh ngẫu nhiên (sai số ≤ 1e-5).
- Golden test ADR-03 (`pnpm test:golden`, Intel UHD): 11/11 ca ĐẠT, số ΔE không đổi so với trước tối ưu (mean ≤ 0,003, max ≤ 1,14).
- `pa-color`: test `fast_path_matches_exact_within_16bit` (200k mẫu: sai số ≤ 4e-6 trong dải thường, ≤ 1e-4 với HDR rất gắt) và `unit_fast_path_matches_general_sampler` (50k mẫu, ≤ 1e-5).
- Chất lượng JPEG (một ảnh ILCE-7M4 33 MP, PSNR so với ảnh 8-bit gốc):

| Quality | `image` (cũ) | `jpeg-encoder` (mới) |
| --- | --- | --- |
| 85 | 6,68 MB · 39,0 dB · 1,46 s | 5,26 MB · 37,0 dB · 0,33 s |
| 92 | 9,92 MB · 40,7 dB · 1,58 s | 10,16 MB · 40,8 dB · 0,57 s |
| 95 | 13,47 MB · 42,2 dB · 1,66 s | 13,88 MB · 42,2 dB · 0,61 s |

Ở q92/q95 (preset giao khách) chất lượng tương đương, file lớn hơn 2–3%. Ở q85 bảng lượng tử của `jpeg-encoder` mạnh hơn: file nhỏ hơn 21%, PSNR thấp hơn 2 dB. Nếu cần, chỉnh lại thang quality cho preset mạng xã hội.

## Lỗi biên demosaic (đã sửa ở bước 3)

- Bayer: điểm ngoài ảnh trước đây được kẹp về điểm biên, mang sai kênh màu, nên 2 px sát mép bị lệch màu (test `bayer_mhc_preserves_uniform_color` trượt). Nay phản chiếu kiểu reflect-101 (`-1 → 1`), giữ đúng kênh.
- X-Trans: ở góc ảnh cửa sổ 3×3 có thể chỉ toàn G, nên R/B bằng 0 (điểm tối ở góc). Nay mở rộng ra 5×5 cho kênh bị thiếu.

## Bước 4: chạy chồng ảnh (2026-12-19, cùng máy, cùng bộ ảnh)

Ý tưởng ban đầu: cho unpack (đơn luồng) của ảnh sau chạy song song với màu/encode của ảnh trước. Từ khi hàng đợi xuất chạy mỗi ảnh một job, tối đa 3 job cùng lúc (`EXPORT_CONCURRENCY`), các khâu đơn luồng (unpack, encode) của ảnh này đã tự chồng lên khâu song song (demosaic, màu) của ảnh khác. Đo lại để xem còn dư địa không. `export_bench --no-seq` in thêm mức dùng CPU = thời gian CPU của tiến trình / (thời gian thực × 8 luồng):

| Ảnh đồng thời | ảnh/s (37 MP TB) | ≈ ảnh/s @45 MP | CPU |
| --- | --- | --- | --- |
| 2 | 0,65 | 0,54 | 68% |
| 3 | 0,78 | 0,64 | 84% |
| 4 | 0,78 | 0,64 | 88% |

(Số lượt này cao hơn bảng "Sau 3" ở trên, 0,57 → 0,64 @45 MP, dù code render không đổi: máy nguội hơn. Dao động do hạ xung cỡ ±10%.)

**Kết luận:** từ 3 lên 4 ảnh thông lượng không tăng, CPU 84–88% (4 nhân vật lý / 8 luồng HT gần như bão hoà). Chồng khâu chỉ có ích khi CPU còn rảnh, nên trên máy dev **không làm pipeline chồng khâu riêng**: 3 job đồng thời đã đạt mục đích đó. Muốn nhanh hơn phải giảm khối lượng tính.

**CPU đi đâu** (lượt tuần tự 6 ảnh, 28,6 MP TB): dựng pipeline (nướng LUT 65³) chỉ 34 ms/ảnh; phần tính theo điểm ảnh 50 MP/s trên 8 luồng, tức khoảng 160 ns cho mỗi điểm ảnh mỗi luồng, quá chậm so với số phép tính (2 phép nhân ma trận, 9 lần tra bảng 1D, 1 lần nội suy tứ diện). Ước tính từ lượt K=3, khâu màu chiếm khoảng 3/4 thời gian CPU mỗi ảnh. Giả thuyết cần kiểm chứng: thiếu cache, vì LUT 65³ f32 nặng 3,3 MB mỗi ảnh, 3 ảnh đồng thời gần 10 MB, vượt L3 8 MB của máy dev. Hướng thử: lưu LUT nướng dạng u16 (1,6 MB), đo bằng profiler trước khi sửa.

Mục tiêu máy 8 nhân (≥ 1 ảnh/s @45 MP) vẫn cần đo trên máy tham chiếu; ở đó khâu đơn luồng chiếm tỉ trọng lớn hơn nên số ảnh đồng thời tối ưu có thể khác 3.

## Lỗi phát hiện khi đọc code (đã sửa)

`apps/desktop/src-tauri/src/export.rs` từng luôn truyền `None` cho LUT sáng tạo, nên file xuất bỏ qua LUT `.cube` dù preview có LUT. Đã sửa (2026-12-19): kho LUT theo nội dung, job xuất tra LUT theo `lut_ref.hash`.
